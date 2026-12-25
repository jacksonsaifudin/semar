//! HUD lokal: server HTTP kecil di atas `std::net::TcpListener`.
//! Bind hanya 127.0.0.1 port acak, token sesi acak wajib untuk POST,
//! Host harus persis, Origin (bila ada) harus cocok.

use std::io::{Read, Write};
use std::net::{TcpListener, TcpStream};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use crate::engine::Engine;
use crate::engine::LoopCarry;
use crate::mandor::{
    execute_plan_replan, patch_plan_after_failure, preview_display, preview_plan_routed,
    HttpPlanner, MandorConfig, MandorReplanHook, Plan,
};
use crate::routing::ModelTier;
use crate::sha256::{constant_time_eq, random_hex};
use crate::voice::{
    is_urgent_voice, is_voice_approval, normalize_voice_transcript, spoken_summary,
    voice_cooldown_key, CommandSource,
};

const MAX_HEADER_BYTES: usize = 16 * 1024;
const MAX_BODY_BYTES: usize = 16 * 1024;

/// Pratinjau rencana yang menunggu keputusan Bos (sekali pakai).
struct StoredPreview {
    id: String,
    plan: Plan,
    expiry_unix: u64,
    /// Tujuan pemilik + carry awal run (amplop rencana asli,
    /// replans=0, taint/anggaran awal) untuk patch replan.
    goal: String,
    carry: LoopCarry,
    task_id: String,
    epoch: u64,
}

/// Sisa rencana yang berhenti di persetujuan langkah berisiko;
/// dilanjutkan hanya sesudah hash persetujuan itu disetujui Bos.
struct Continuation {
    pending_hash: String,
    summary: String,
    remaining: Vec<String>,
    /// Id tugas asal, tujuan pemilik, dan carry run yang sama
    /// sebelum langkah menunggu izin dijalankan (amplop rencana
    /// asli + replans + taint + anggaran).
    task_id: String,
    goal: Option<String>,
    carry_before: LoopCarry,
    /// Langkah yang sudah terlewati sebelum segmen sisa ini dan
    /// total langkah rencana asal, untuk panel HUD.
    step_offset: usize,
    step_total: usize,
}

/// Ember token sederhana per rute untuk pemegang token sesi:
/// banjir perintah tidak boleh membakar CPU/disk atau menggeser
/// audit, tetapi berhenti dan persetujuan punya jalur cadangannya
/// sendiri dan tidak ikut tercekik banjir perintah.
struct TokenBucket {
    tokens: f64,
    capacity: f64,
    refill_per_sec: f64,
    last: Instant,
}

impl TokenBucket {
    fn new(capacity: f64, per_minute: f64) -> Self {
        TokenBucket {
            tokens: capacity,
            capacity,
            refill_per_sec: per_minute / 60.0,
            last: Instant::now(),
        }
    }

    fn take(&mut self) -> bool {
        let now = Instant::now();
        let elapsed = now.duration_since(self.last).as_secs_f64();
        self.last = now;
        self.tokens = (self.tokens + elapsed * self.refill_per_sec).min(self.capacity);
        if self.tokens >= 1.0 {
            self.tokens -= 1.0;
            true
        } else {
            false
        }
    }
}

struct RateLimits {
    command: TokenBucket,
    mandor: TokenBucket,
    approve: TokenBucket,
    /// Ember cadangan persetujuan suara Bos: banjir perintah biasa
    /// tidak mengunci "setujui" suara, dan banjir "setujui" sendiri
    /// tetap terbatas di ember ini.
    urgent_voice: TokenBucket,
}

impl Default for RateLimits {
    fn default() -> Self {
        RateLimits {
            // 120/menit, burst 30.
            command: TokenBucket::new(30.0, 120.0),
            // Pratinjau rencana 20/menit, burst 10.
            mandor: TokenBucket::new(10.0, 20.0),
            // Setujui/tolak cadangan terpisah 60/menit, burst 30.
            approve: TokenBucket::new(30.0, 60.0),
            // Persetujuan suara cadangan 60/menit, burst 10.
            urgent_voice: TokenBucket::new(10.0, 60.0),
        }
    }
}

#[derive(Default)]
struct MandorState {
    rate_limits: RateLimits,
    preview: Option<StoredPreview>,
    continuation: Option<Continuation>,
    /// Generasi keadaan: naik tiap stop/reset. Hasil operasi lama
    /// (preview/continuation dari sebelum stop) dibuang, tidak
    /// menghidupkan lagi rencana pra-stop sesudah reset.
    generation: u64,
    /// Nomor urut operasi: hasil lama tidak menimpa yang lebih baru.
    seq: u64,
    preview_seq: u64,
    continuation_seq: u64,
    /// Transkrip suara terakhir + waktu + id reservasi: cooldown
    /// anti-dobel 600 ms. Reservasi dibatalkan bila sidik suara
    /// menolak, supaya ucapan Bos yang sama tidak ikut terbuang.
    last_voice: Option<(String, Instant, u64)>,
    voice_seq: u64,
    /// Panel status loop + receipt terakhir untuk HUD. Isinya hanya
    /// ringkasan aman: tanpa nilai kunci, tanpa isi layar/berkas
    /// mentah (receipt disaring `receipt::sanitize_text`).
    panel: LoopPanel,
}

/// Status loop observasi tertutup yang ditampilkan HUD: langkah ke
/// berapa dari berapa, hasil verifikasi invariant langkah terakhir,
/// dan berhenti kenapa. Semua teks di sini aman ditampilkan apa
/// adanya lewat `textContent`.
#[derive(Clone, Default)]
struct LoopPanel {
    /// Langkah terakhir yang dicoba (0 = belum ada yang jalan).
    step_current: usize,
    step_total: usize,
    /// belum_ada | siap_diperiksa | menunggu_izin | berhenti | selesai
    status: String,
    /// belum_dijalankan | lulus | gagal | tidak_terverifikasi |
    /// menunggu_izin
    verification: String,
    stop_reason: String,
    /// Ringkasan receipt terakhir, sudah disaring rahasia/isi mentah.
    receipt: String,
    /// Bridge menolak kunci penghubung pada percobaan terakhir.
    bridge_auth_rejected: bool,
    /// Mode privasi otoritatif dari engine saat snapshot diambil.
    privacy_on: bool,
    privacy_epoch: u64,
    /// Laporan pemakaian token estimasi terakhir.
    token_usage: String,
    /// Ringkasan memori lokal: hitungan per lapisan saja, tanpa
    /// kunci atau nilai apa pun.
    memory_summary: String,
}

fn panel_snapshot(engine: &Engine, mandor_state: &Mutex<MandorState>) -> LoopPanel {
    let mut panel = mandor_state
        .lock()
        .unwrap_or_else(|e| e.into_inner())
        .panel
        .clone();
    // Privasi dan pemakaian selalu dari state otoritatif engine,
    // bukan salinan panel yang bisa basi.
    let privacy = engine.privacy_state();
    panel.privacy_on = privacy.on;
    panel.privacy_epoch = privacy.epoch;
    panel.token_usage = engine.token_usage().display();
    panel.memory_summary = engine.memory_panel_summary();
    panel
}

fn panel_json(panel: &LoopPanel) -> String {
    format!(
        "\"loop_status\":{{\"step_current\":{},\"step_total\":{},\"status\":{},\
         \"verification\":{},\"stop_reason\":{}}},\"receipt\":{},\
         \"bridge_auth\":{{\"rejected\":{},\"message\":{}}},\
         \"privacy\":{{\"on\":{},\"epoch\":{}}},\"token_usage\":{},\"memory\":{}",
        panel.step_current,
        panel.step_total,
        escape_json(if panel.status.is_empty() {
            "belum_ada"
        } else {
            &panel.status
        }),
        escape_json(if panel.verification.is_empty() {
            "belum_dijalankan"
        } else {
            &panel.verification
        }),
        escape_json(&panel.stop_reason),
        escape_json(&panel.receipt),
        panel.bridge_auth_rejected,
        escape_json(if panel.bridge_auth_rejected {
            "kunci tidak cocok"
        } else {
            ""
        }),
        panel.privacy_on,
        panel.privacy_epoch,
        escape_json(&panel.token_usage),
        escape_json(&panel.memory_summary),
    )
}

/// Sisipkan field panel ke objek JSON respons yang sudah jadi.
fn with_panel(json: String, panel: &LoopPanel) -> String {
    match json.strip_suffix('}') {
        Some(head) => format!("{head},{}}}", panel_json(panel)),
        None => json,
    }
}

/// Apakah galat bridge adalah penolakan autentikasi kunci
/// penghubung. Brief mewajibkan bunyinya persis "kunci tidak
/// cocok" tanpa potongan kunci; varian lain yang setara ikut
/// dikenali supaya HUD tetap fail-closed dan jujur.
fn is_bridge_auth_rejection(reason: &str) -> bool {
    let lower = reason.to_lowercase();
    lower.contains("auth_ditolak")
        || lower.contains("kunci tidak cocok")
        || lower.contains("kunci ditolak")
        || lower.contains("autentikasi bridge gagal")
        || lower.contains("bridge menolak kunci")
}

/// Alasan galat bridge yang aman ditampilkan: penolakan kunci
/// digenerikkan utuh (alasan mentah tidak pernah dipantulkan, bisa
/// saja memuat potongan kunci dari bridge yang rusak), dan alasan
/// lain yang menyebut awalan kunci penghubung juga digenerikkan.
fn safe_bridge_reason(reason: &str) -> String {
    if is_bridge_auth_rejection(reason) {
        return "bridge Mandor menolak kunci penghubung (kunci tidak cocok). \
                SEMAR berhenti mencoba ke bridge; perintah lokal tetap jalan."
            .to_string();
    }
    if reason.to_lowercase().contains("semar_mandor_") {
        return "bridge Mandor menolak permintaan".to_string();
    }
    reason.to_string()
}

/// Catat penolakan kunci bridge ke panel HUD (tanpa nilai kunci).
fn record_bridge_auth_rejection(mandor_state: &Mutex<MandorState>) {
    let mut state = mandor_state.lock().unwrap_or_else(|e| e.into_inner());
    state.panel.bridge_auth_rejected = true;
    state.panel.status = "berhenti".to_string();
    state.panel.stop_reason =
        "bridge Mandor menolak kunci penghubung (kunci tidak cocok)".to_string();
}

/// Hasil verifikasi langkah terakhir dari laporan rencana. Bila
/// tidak ada penanda verifikasi invariant pada pesan langkah,
/// hasilnya dinyatakan apa adanya: tidak_terverifikasi, bukan
/// dianggap berhasil.
fn step_verification(report: &crate::mandor::PlanReport) -> &'static str {
    if report.pending.is_some() {
        return "menunggu_izin";
    }
    match report.last_verification() {
        Some("terverifikasi") => "lulus",
        Some("gagal") => "gagal",
        Some(_) => "tidak_terverifikasi",
        None => "belum_dijalankan",
    }
}

/// Ringkasan receipt terakhir dari tumpukan receipt mesin.
/// Isinya sudah disaring saat receipt dibuat; disaring lagi di
/// sini sebelum tampil. Tanpa isi layar/berkas mentah, tanpa kunci.
fn receipt_panel_text(engine: &Engine, previous: &LoopPanel) -> String {
    match engine.receipts_snapshot().last() {
        Some(receipt) => {
            let reversibility = match receipt.reversibility {
                crate::receipt::Reversibility::Reversible => "reversibel",
                crate::receipt::Reversibility::Partial => "sebagian",
                crate::receipt::Reversibility::Irreversible => "tidak_bisa_dibatalkan",
                crate::receipt::Reversibility::Unknown => "unknown",
            };
            format!(
                "Receipt #{} — {} pada {}; verifikasi: {}; kelas: {}.",
                receipt.id,
                crate::receipt::sanitize_text(&receipt.action),
                crate::receipt::sanitize_text(&receipt.target),
                crate::receipt::sanitize_text(&receipt.verification),
                reversibility,
            )
        }
        None => previous.receipt.clone(),
    }
}

/// Bangun panel dari laporan rencana yang baru jalan. Receipt
/// terakhir hanya ringkasan tersaring (aksi + klasifikasi + hasil
/// + verifikasi); isi mentah langkah tidak ikut.
fn panel_from_report(
    engine: &Engine,
    report: &crate::mandor::PlanReport,
    previous: &LoopPanel,
    step_offset: usize,
    step_total: usize,
) -> LoopPanel {
    let step_current = match report.pending_index {
        Some(index) => step_offset + index + 1,
        None => match report.steps.last() {
            Some(last) => step_offset + last.index + 1,
            None => step_offset,
        },
    };
    let verification = step_verification(report).to_string();
    let status = if report.pending.is_some() {
        "menunggu_izin"
    } else if report.halted_reason.is_some() {
        "berhenti"
    } else {
        "selesai"
    }
    .to_string();
    LoopPanel {
        step_current,
        step_total,
        status,
        verification,
        stop_reason: report.halted_reason.clone().unwrap_or_default(),
        receipt: receipt_panel_text(engine, previous),
        bridge_auth_rejected: previous.bridge_auth_rejected,
        privacy_on: previous.privacy_on,
        privacy_epoch: previous.privacy_epoch,
        token_usage: previous.token_usage.clone(),
        memory_summary: previous.memory_summary.clone(),
    }
}

fn bump_generation(state: &mut MandorState) {
    state.generation = state.generation.wrapping_add(1);
    state.preview = None;
    state.continuation = None;
}

/// Artefak epoch privasi lama (pratinjau/kelanjutan dari sebelum
/// saklar berubah) dibatalkan, tidak dihidupkan lagi.
fn cancel_stale_privacy_artifacts(engine: &Engine, mandor_state: &Mutex<MandorState>) {
    let epoch = engine.privacy_state().epoch;
    let mut state = mandor_state.lock().unwrap_or_else(|e| e.into_inner());
    let stale_preview = state
        .preview
        .as_ref()
        .is_some_and(|preview| preview.epoch != epoch);
    let stale_continuation = state.continuation.as_ref().is_some_and(|c| {
        c.carry_before
            .privacy_epoch
            .is_some_and(|carry_epoch| carry_epoch != epoch)
    });
    if stale_preview || stale_continuation {
        bump_generation(&mut state);
    }
}

/// Respons lalu buang sisa permintaan supaya penutupan soket tidak
/// menjadi RST yang menghapus respons 503 di sisi klien.
fn respond_and_drain(stream: &mut TcpStream, status: u16, body: &str) {
    let _ = respond(stream, status, "application/json", body, None);
    let _ = stream.shutdown(std::net::Shutdown::Write);
    // Drain singkat saja: jalur ini jalan inline di accept loop
    // saat kuota penuh, menunggu lama di sini menunda /stop yang
    // mengantre di belakang banjir koneksi.
    let _ = stream.set_read_timeout(Some(Duration::from_millis(25)));
    let mut buf = [0u8; 4096];
    let mut drained = 0usize;
    loop {
        match stream.read(&mut buf) {
            Ok(0) | Err(_) => break,
            Ok(n) => {
                drained += n;
                if drained > MAX_BODY_BYTES + MAX_HEADER_BYTES {
                    break;
                }
            }
        }
    }
}

struct TokenBytes(Vec<u8>);
impl Drop for TokenBytes {
    fn drop(&mut self) {
        crate::sha256::zeroize_bytes(&mut self.0);
    }
}

pub struct Server {
    listener: TcpListener,
    port: u16,
    token: Arc<TokenBytes>,
    engine: Arc<Engine>,
    mandor: Option<Arc<HttpPlanner>>,
    mandor_state: Arc<Mutex<MandorState>>,
}

impl Server {
    pub fn bind(engine: Arc<Engine>) -> std::io::Result<Self> {
        Self::bind_with_mandor(engine, None)
    }

    /// Bind dengan Mandor terpasang (bridge lokal) atau tanpa.
    pub fn bind_with_mandor(
        engine: Arc<Engine>,
        mandor: Option<MandorConfig>,
    ) -> std::io::Result<Self> {
        let listener = TcpListener::bind(("127.0.0.1", 0))?;
        let port = listener.local_addr()?.port();
        Ok(Self {
            listener,
            port,
            token: Arc::new(TokenBytes(random_hex(32).into_bytes())),
            engine,
            mandor: mandor.map(|config| Arc::new(HttpPlanner::new(config))),
            mandor_state: Arc::default(),
        })
    }

    pub fn mandor_label(&self) -> Option<String> {
        self.mandor.as_ref().map(|m| m.endpoint_label())
    }

    pub fn port(&self) -> u16 {
        self.port
    }

    pub fn token(&self) -> &str {
        std::str::from_utf8(&self.token.0).unwrap_or("")
    }

    /// URL HUD untuk dibuka pemilik mesin; token di fragment supaya
    /// tidak ikut terkirim ke server saat halaman dimuat.
    pub fn hud_url(&self) -> String {
        format!("http://127.0.0.1:{}/#token={}", self.port, self.token())
    }

    pub fn serve_forever(self) {
        // Kuota thread keras: koneksi sah tidak pernah diputus demi
        // koneksi baru tanpa autentikasi. Bila penuh, hanya jalur
        // darurat POST /stop yang dilayani inline di accept loop
        // (validasi token/Host yang sama, deadline pendek), supaya
        // tombol Berhenti tidak terkunci banjir koneksi.
        const MAX_ACTIVE_THREADS: usize = 32;
        // Jalur penuh (503/darurat) juga berkuota thread sendiri
        // supaya accept loop tidak antre di belakang peek/drain
        // tiap koneksi banjir; /stop sah ditangani paralel begitu
        // diterima, bukan sesudah ratusan koneksi diam diproses.
        const MAX_REJECT_THREADS: usize = 256;
        let active = Arc::new(std::sync::atomic::AtomicUsize::new(0));
        let reject_active = Arc::new(std::sync::atomic::AtomicUsize::new(0));
        let planner_active = Arc::new(std::sync::atomic::AtomicUsize::new(0));
        for stream in self.listener.incoming() {
            let Ok(stream) = stream else {
                // accept gagal berulang (mis. EMFILE) tidak boleh
                // berputar membakar CPU.
                std::thread::sleep(Duration::from_millis(50));
                continue;
            };
            let cur = active.fetch_add(1, std::sync::atomic::Ordering::SeqCst);
            if cur >= MAX_ACTIVE_THREADS {
                active.fetch_sub(1, std::sync::atomic::Ordering::SeqCst);
                let reject_cur = reject_active.fetch_add(1, std::sync::atomic::Ordering::SeqCst);
                if reject_cur >= MAX_REJECT_THREADS {
                    reject_active.fetch_sub(1, std::sync::atomic::Ordering::SeqCst);
                    // Kuota jalur penuh juga habis: tutup seketika
                    // daripada mengantrekan accept loop.
                    continue;
                }
                let engine = Arc::clone(&self.engine);
                let mandor = self.mandor.clone();
                let mandor_state = Arc::clone(&self.mandor_state);
                let token = Arc::clone(&self.token);
                let port = self.port;
                let reject_clone = Arc::clone(&reject_active);
                let planner_clone = Arc::clone(&planner_active);
                let spawned = std::thread::Builder::new().spawn(move || {
                    struct Guard(Arc<std::sync::atomic::AtomicUsize>);
                    impl Drop for Guard {
                        fn drop(&mut self) {
                            self.0.fetch_sub(1, std::sync::atomic::Ordering::SeqCst);
                        }
                    }
                    let _guard = Guard(reject_clone);
                    let mut stream = stream;
                    // Intip awalan permintaan maks 25 ms: klien sah
                    // lokal mengirim baris permintaan seketika
                    // sesudah connect.
                    let _ = stream.set_read_timeout(Some(Duration::from_millis(25)));
                    let mut peek = [0u8; 64];
                    let looks_stop = matches!(stream.peek(&mut peek), Ok(n) if peek[..n].starts_with(b"POST /stop ") || peek[..n].starts_with(b"POST /stop?"));
                    if looks_stop {
                        let _ = handle_connection(
                            stream,
                            &engine,
                            mandor.as_deref(),
                            &mandor_state,
                            &token.0,
                            port,
                            &planner_clone,
                            Duration::from_secs(2),
                        );
                    } else {
                        respond_and_drain(&mut stream, 503, "{\"error\":\"server sibuk\"}");
                    }
                });
                if spawned.is_err() {
                    reject_active.fetch_sub(1, std::sync::atomic::Ordering::SeqCst);
                }
                continue;
            }
            let engine = Arc::clone(&self.engine);
            let mandor = self.mandor.clone();
            let mandor_state = Arc::clone(&self.mandor_state);
            let token = Arc::clone(&self.token);
            let port = self.port;
            let active_clone = Arc::clone(&active);
            let planner_clone = Arc::clone(&planner_active);
            let mut stream_503 = stream.try_clone().ok();
            let spawned = std::thread::Builder::new().spawn(move || {
                struct Guard(Arc<std::sync::atomic::AtomicUsize>);
                impl Drop for Guard {
                    fn drop(&mut self) {
                        self.0.fetch_sub(1, std::sync::atomic::Ordering::SeqCst);
                    }
                }
                let _guard = Guard(active_clone);
                let _ = handle_connection(
                    stream,
                    &engine,
                    mandor.as_deref(),
                    &mandor_state,
                    &token.0,
                    port,
                    &planner_clone,
                    Duration::from_secs(10),
                );
            });
            if spawned.is_err() {
                active.fetch_sub(1, std::sync::atomic::Ordering::SeqCst);
                if let Some(stream) = stream_503.as_mut() {
                    respond_and_drain(stream, 503, "{\"error\":\"server sibuk\"}");
                }
            }
        }
    }
}

struct Request {
    method: String,
    path: String,
    headers: Vec<(String, String)>,
    body: Vec<u8>,
}

impl Request {
    fn header(&self, name: &str) -> Option<&str> {
        self.headers
            .iter()
            .find(|(n, _)| n.eq_ignore_ascii_case(name))
            .map(|(_, v)| v.as_str())
    }
}

fn read_request(stream: &mut TcpStream, deadline: Duration) -> Option<Request> {
    stream
        .set_read_timeout(Some(deadline.min(Duration::from_secs(5))))
        .ok()?;
    let started = Instant::now();
    let mut buf: Vec<u8> = Vec::new();
    let mut chunk = [0u8; 4096];
    let header_end = loop {
        if let Some(pos) = find_subslice(&buf, b"\r\n\r\n") {
            break pos + 4;
        }
        if buf.len() > MAX_HEADER_BYTES || started.elapsed() > deadline {
            return None;
        }
        let remaining = deadline.checked_sub(started.elapsed())?;
        stream
            .set_read_timeout(Some(remaining.min(Duration::from_secs(5))))
            .ok()?;
        match stream.read(&mut chunk) {
            Ok(0) => return None,
            Ok(n) => buf.extend_from_slice(&chunk[..n]),
            Err(_) => return None,
        }
    };
    // Header harus UTF-8 valid; lossy replacement bisa menyamarkan
    // perbedaan tafsir antar-parser.
    let header_text = String::from_utf8(buf[..header_end].to_vec()).ok()?;
    let mut lines = header_text.split("\r\n");
    let request_line = lines.next()?;
    let mut parts = request_line.split(' ');
    let method = parts.next()?.to_string();
    let path = parts.next()?.to_string();
    let version = parts.next()?;
    if parts.next().is_some()
        || method.is_empty()
        || !method.chars().all(|c| c.is_ascii_uppercase())
        || !path.starts_with('/')
        || path.chars().any(|c| c.is_control() || c == ' ')
        || !matches!(version, "HTTP/1.0" | "HTTP/1.1")
    {
        return None;
    }
    let mut headers: Vec<(String, String)> = Vec::new();
    for line in lines {
        if line.is_empty() {
            continue;
        }
        // Tanpa obs-fold, tanpa baris tanpa titik dua, nama header
        // harus token HTTP yang ketat.
        if line.starts_with([' ', '\t']) || headers.len() >= 64 {
            return None;
        }
        let (name, value) = line.split_once(':')?;
        if name.is_empty()
            || !name
                .chars()
                .all(|c| c.is_ascii_alphanumeric() || "!#$%&'*+-.^_`|~".contains(c))
        {
            return None;
        }
        let value = value.trim();
        if value.chars().any(|c| c.is_control()) {
            return None;
        }
        // Header penentu framing/keamanan tidak boleh dobel, dan
        // Transfer-Encoding tidak didukung sama sekali.
        let lower = name.to_ascii_lowercase();
        if lower == "transfer-encoding" {
            return None;
        }
        if matches!(
            lower.as_str(),
            "host" | "content-length" | "content-type" | "origin" | "x-semar-token"
        ) && headers.iter().any(|(n, _)| n.eq_ignore_ascii_case(name))
        {
            return None;
        }
        headers.push((name.to_string(), value.to_string()));
    }
    let mut body: Vec<u8> = buf[header_end..].to_vec();
    let content_length: usize = match headers
        .iter()
        .find(|(n, _)| n.eq_ignore_ascii_case("content-length"))
    {
        Some((_, v)) => {
            if v.is_empty() || !v.chars().all(|c| c.is_ascii_digit()) {
                return None;
            }
            v.parse().ok()?
        }
        None => 0,
    };
    if content_length > MAX_BODY_BYTES {
        return Some(Request {
            method,
            path,
            headers,
            body: vec![0; MAX_BODY_BYTES + 1],
        });
    }
    while body.len() < content_length {
        if started.elapsed() > deadline {
            return None;
        }
        let remaining = deadline.checked_sub(started.elapsed())?;
        stream
            .set_read_timeout(Some(remaining.min(Duration::from_secs(5))))
            .ok()?;
        match stream.read(&mut chunk) {
            Ok(0) => break,
            Ok(n) => body.extend_from_slice(&chunk[..n]),
            Err(_) => break,
        }
    }
    if body.len() < content_length {
        return None;
    }
    body.truncate(content_length);
    Some(Request {
        method,
        path,
        headers,
        body,
    })
}

fn find_subslice(haystack: &[u8], needle: &[u8]) -> Option<usize> {
    haystack
        .windows(needle.len())
        .position(|window| window == needle)
}

fn respond(
    stream: &mut TcpStream,
    status: u16,
    content_type: &str,
    body: &str,
    csp: Option<&str>,
) -> std::io::Result<()> {
    let reason = match status {
        200 => "OK",
        400 => "Bad Request",
        401 => "Unauthorized",
        403 => "Forbidden",
        404 => "Not Found",
        405 => "Method Not Allowed",
        413 => "Payload Too Large",
        503 => "Service Unavailable",
        _ => "Error",
    };
    let csp_header = match csp {
        Some(value) => format!("Content-Security-Policy: {value}\r\n"),
        None => {
            "Content-Security-Policy: default-src 'none'; frame-ancestors 'none'\r\n".to_string()
        }
    };
    let head = format!(
        "HTTP/1.1 {status} {reason}\r\n\
         Content-Type: {content_type}\r\n\
         Content-Length: {}\r\n\
         Cache-Control: no-store\r\n\
         X-Content-Type-Options: nosniff\r\n\
         Referrer-Policy: no-referrer\r\n\
         Permissions-Policy: microphone=(self)\r\n\
         {csp_header}\
         Connection: close\r\n\r\n",
        body.len()
    );
    // Klien yang berhenti membaca tidak boleh menahan thread/slot.
    let _ = stream.set_write_timeout(Some(std::time::Duration::from_secs(5)));
    stream.write_all(head.as_bytes())?;
    stream.write_all(body.as_bytes())?;
    stream.flush()
}

pub fn escape_html(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    for c in text.chars() {
        match c {
            '&' => out.push_str("&amp;"),
            '<' => out.push_str("&lt;"),
            '>' => out.push_str("&gt;"),
            '"' => out.push_str("&quot;"),
            '\'' => out.push_str("&#39;"),
            _ => out.push(c),
        }
    }
    out
}

pub fn escape_json(text: &str) -> String {
    let mut out = String::with_capacity(text.len() + 2);
    out.push('"');
    for c in text.chars() {
        match c {
            '"' => out.push_str("\\\""),
            '\\' => out.push_str("\\\\"),
            '\n' => out.push_str("\\n"),
            '\r' => out.push_str("\\r"),
            '\t' => out.push_str("\\t"),
            c if (c as u32) < 0x20 || c == '\u{7f}' || crate::command::is_invisible_format(c) => {
                let mut units = [0u16; 2];
                for unit in c.encode_utf16(&mut units) {
                    out.push_str(&format!("\\u{unit:04x}"));
                }
            }
            c => out.push(c),
        }
    }
    out.push('"');
    out
}

/// Ambil field string dari objek JSON datar. Parser ketat: hanya objek
/// datar dengan nilai string, kunci dobel ditolak, dan kunci di dalam
/// nilai string tidak pernah tertukar dengan kunci sungguhan.
pub fn json_string_field(body: &str, field: &str) -> Option<String> {
    let mut parser = JsonParser {
        chars: body.chars().peekable(),
    };
    parser.skip_ws();
    if parser.next()? != '{' {
        return None;
    }
    let mut found: Option<String> = None;
    let mut seen: Vec<String> = Vec::new();
    parser.skip_ws();
    if parser.peek() == Some('}') {
        parser.next();
    } else {
        loop {
            parser.skip_ws();
            let key = parser.string()?;
            if seen.contains(&key) {
                return None; // kunci dobel apa pun
            }
            seen.push(key.clone());
            parser.skip_ws();
            if parser.next()? != ':' {
                return None;
            }
            parser.skip_ws();
            if key == field {
                found = Some(parser.string()?);
            } else {
                parser.skip_value(0)?;
            }
            parser.skip_ws();
            match parser.next()? {
                ',' => continue,
                '}' => break,
                _ => return None,
            }
        }
    }
    parser.skip_ws();
    if parser.next().is_some() {
        return None;
    }
    found
}

/// Angka JSON ketat: tanpa +1, .5, 1., NaN, inf.
fn parse_json_number(parser: &mut JsonParser<'_>) -> Option<f64> {
    parser.skip_ws();
    let mut tok = String::new();
    while let Some(c) = parser.peek() {
        if matches!(c, ',' | ']' | '}' | ' ' | '\t' | '\n' | '\r') {
            break;
        }
        tok.push(c);
        parser.next();
    }
    if tok.is_empty()
        || tok.starts_with('+')
        || tok.starts_with('.')
        || tok.ends_with('.')
        || (tok.len() > 1 && tok.starts_with('0') && tok.as_bytes()[1].is_ascii_digit())
        || (tok.len() > 2 && tok.starts_with("-0") && tok.as_bytes()[2].is_ascii_digit())
    {
        return None;
    }
    let v: f64 = tok.parse().ok()?;
    if v.is_finite() {
        Some(v)
    } else {
        None
    }
}

fn parse_number_vec(parser: &mut JsonParser<'_>, max_len: usize) -> Option<Vec<f64>> {
    parser.skip_ws();
    if parser.next()? != '[' {
        return None;
    }
    let mut out = Vec::new();
    parser.skip_ws();
    if parser.peek() == Some(']') {
        parser.next();
        return Some(out);
    }
    loop {
        if out.len() >= max_len {
            return None;
        }
        out.push(parse_json_number(parser)?);
        parser.skip_ws();
        match parser.next()? {
            ',' => continue,
            ']' => return Some(out),
            _ => return None,
        }
    }
}

/// Jelajahi objek JSON tingkat atas secara struktural: kunci di
/// dalam nilai string tidak pernah tertukar kunci sungguhan, kunci
/// dobel apa pun ditolak, sisa sesudah objek ditolak.
fn scan_object<T>(
    body: &str,
    field: &str,
    mut take: impl FnMut(&mut JsonParser<'_>) -> Option<T>,
) -> Option<T> {
    let mut parser = JsonParser {
        chars: body.chars().peekable(),
    };
    parser.skip_ws();
    if parser.next()? != '{' {
        return None;
    }
    let mut found: Option<T> = None;
    let mut seen: Vec<String> = Vec::new();
    parser.skip_ws();
    if parser.peek() == Some('}') {
        parser.next();
    } else {
        loop {
            parser.skip_ws();
            let key = parser.string()?;
            if seen.contains(&key) {
                return None;
            }
            seen.push(key.clone());
            parser.skip_ws();
            if parser.next()? != ':' {
                return None;
            }
            parser.skip_ws();
            if key == field {
                found = Some(take(&mut parser)?);
            } else {
                parser.skip_value(0)?;
            }
            parser.skip_ws();
            match parser.next()? {
                ',' => continue,
                '}' => break,
                _ => return None,
            }
        }
    }
    parser.skip_ws();
    if parser.next().is_some() {
        return None;
    }
    found
}

/// Ambil field larik angka datar, mis. "features":[0.1,...].
/// Ketat: hanya angka JSON sah, maks 64 nilai, kunci dobel ditolak.
pub fn json_number_array(body: &str, field: &str) -> Option<Vec<f64>> {
    scan_object(body, field, |parser| parse_number_vec(parser, 64))
}

/// Ambil field boolean, mis. "listening":true (spasi boleh).
pub fn json_bool_field(body: &str, field: &str) -> Option<bool> {
    scan_object(body, field, |parser| {
        parser.skip_ws();
        let mut tok = String::new();
        while let Some(c) = parser.peek() {
            if matches!(c, ',' | '}' | ' ' | '\t' | '\n' | '\r') {
                break;
            }
            tok.push(c);
            parser.next();
        }
        match tok.as_str() {
            "true" => Some(true),
            "false" => Some(false),
            _ => None,
        }
    })
}

/// Ambil "samples":[[...],[...]] untuk pendaftaran sidik suara.
pub fn json_samples(body: &str) -> Option<Vec<Vec<f64>>> {
    scan_object(body, "samples", |parser| {
        parser.skip_ws();
        if parser.next()? != '[' {
            return None;
        }
        let mut samples = Vec::new();
        parser.skip_ws();
        if parser.peek() == Some(']') {
            parser.next();
            return Some(samples);
        }
        loop {
            if samples.len() >= 8 {
                return None;
            }
            samples.push(parse_number_vec(parser, 64)?);
            parser.skip_ws();
            match parser.next()? {
                ',' => continue,
                ']' => return Some(samples),
                _ => return None,
            }
        }
    })
}

struct JsonParser<'a> {
    chars: std::iter::Peekable<std::str::Chars<'a>>,
}

impl JsonParser<'_> {
    fn next(&mut self) -> Option<char> {
        self.chars.next()
    }
    fn peek(&mut self) -> Option<char> {
        self.chars.peek().copied()
    }
    fn skip_ws(&mut self) {
        while matches!(self.peek(), Some(' ' | '\t' | '\n' | '\r')) {
            self.chars.next();
        }
    }
    fn string(&mut self) -> Option<String> {
        if self.next()? != '"' {
            return None;
        }
        let mut out = String::new();
        loop {
            match self.next()? {
                '"' => return Some(out),
                '\\' => match self.next()? {
                    '"' => out.push('"'),
                    '\\' => out.push('\\'),
                    '/' => out.push('/'),
                    'b' => out.push('\u{0008}'),
                    'f' => out.push('\u{000c}'),
                    'n' => out.push('\n'),
                    'r' => out.push('\r'),
                    't' => out.push('\t'),
                    'u' => {
                        let code = self.hex4()?;
                        if (0xD800..0xDC00).contains(&code) {
                            if self.next()? != '\\' || self.next()? != 'u' {
                                return None;
                            }
                            let low = self.hex4()?;
                            if !(0xDC00..0xE000).contains(&low) {
                                return None;
                            }
                            let combined = 0x10000 + ((code - 0xD800) << 10) + (low - 0xDC00);
                            out.push(char::from_u32(combined)?);
                        } else {
                            out.push(char::from_u32(code)?);
                        }
                    }
                    _ => return None,
                },
                c if (c as u32) < 0x20 => return None,
                c => out.push(c),
            }
        }
    }
    /// Lewati satu nilai JSON apa pun (untuk field lain), dengan
    /// batas kedalaman supaya body bersarang tidak menghabiskan stack.
    fn skip_value(&mut self, depth: usize) -> Option<()> {
        if depth > 16 {
            return None;
        }
        self.skip_ws();
        match self.peek()? {
            '"' => {
                self.string()?;
            }
            '{' => {
                self.next();
                self.skip_ws();
                if self.peek() == Some('}') {
                    self.next();
                    return Some(());
                }
                loop {
                    self.skip_ws();
                    self.string()?;
                    self.skip_ws();
                    if self.next()? != ':' {
                        return None;
                    }
                    self.skip_value(depth + 1)?;
                    self.skip_ws();
                    match self.next()? {
                        ',' => continue,
                        '}' => break,
                        _ => return None,
                    }
                }
            }
            '[' => {
                self.next();
                self.skip_ws();
                if self.peek() == Some(']') {
                    self.next();
                    return Some(());
                }
                loop {
                    self.skip_value(depth + 1)?;
                    self.skip_ws();
                    match self.next()? {
                        ',' => continue,
                        ']' => break,
                        _ => return None,
                    }
                }
            }
            _ => {
                // true/false/null/angka: token sampai pemisah.
                let mut token = String::new();
                while let Some(c) = self.peek() {
                    if matches!(c, ',' | '}' | ']' | ' ' | '\t' | '\n' | '\r') {
                        break;
                    }
                    token.push(c);
                    self.next();
                }
                let valid = matches!(token.as_str(), "true" | "false" | "null")
                    || (!token.starts_with('+')
                        && !token.starts_with('.')
                        && !token.ends_with('.')
                        && token.parse::<f64>().map(|v| v.is_finite()).unwrap_or(false));
                if !valid {
                    return None;
                }
            }
        }
        Some(())
    }
    fn hex4(&mut self) -> Option<u32> {
        let mut value = 0u32;
        for _ in 0..4 {
            value = value * 16 + self.next()?.to_digit(16)?;
        }
        Some(value)
    }
}

fn outcome_json(
    transcript: &str,
    classification: &str,
    message: &str,
    pending: Option<&crate::engine::PendingInfo>,
) -> String {
    outcome_json_speak(transcript, classification, message, pending, None)
}

/// Seperti `outcome_json`, ringkasan lisan bisa dipaksa generik.
/// Rencana Mandor memakainya: ringkasan/isi langkah AI tidak pernah
/// dibacakan keras-keras, speaker adalah kanal publik di ruangan.
fn outcome_json_speak(
    transcript: &str,
    classification: &str,
    message: &str,
    pending: Option<&crate::engine::PendingInfo>,
    speak_override: Option<&str>,
) -> String {
    // Ringkasan rencana AI tidak pernah dibacakan, termasuk saat
    // berhenti menunggu persetujuan: generik saja.
    let speak = match speak_override {
        Some(_) if pending.is_some() => {
            "Rencana Mandor berhenti menunggu persetujuan di layar, Bos.".to_string()
        }
        Some(text) => text.to_string(),
        None => spoken_summary(classification, message, pending.is_some()),
    };
    let pending_json = match pending {
        Some(p) => format!(
            "{{\"hash\":{},\"expiry_unix\":{},\"action\":{}}}",
            escape_json(&p.hash),
            p.expiry_unix,
            escape_json(&p.action_display)
        ),
        None => "null".to_string(),
    };
    format!(
        "{{\"transcript\":{},\"classification\":{},\"message\":{},\"speak\":{},\"pending\":{}}}",
        escape_json(transcript),
        escape_json(classification),
        escape_json(message),
        escape_json(&speak),
        pending_json
    )
}

/// Jalankan rencana; bila berhenti di langkah berisiko, simpan
/// sisanya untuk dilanjutkan sesudah Bos menyetujui hash itu.
#[allow(clippy::too_many_arguments)]
fn run_plan_storing(
    engine: &Engine,
    mandor_state: &Mutex<MandorState>,
    plan: &Plan,
    carry: LoopCarry,
    task_id: Option<&str>,
    step_offset: usize,
    step_total: Option<usize>,
    planner: Option<&HttpPlanner>,
    goal: Option<&str>,
) -> Result<crate::mandor::PlanReport, String> {
    let (generation, seq) = {
        let mut state = mandor_state.lock().unwrap_or_else(|e| e.into_inner());
        state.seq = state.seq.wrapping_add(1);
        (state.generation, state.seq)
    };
    // Approver HUD selalu false: langkah wajib izin berhenti dan
    // memakai kotak persetujuan yang sama, satu-satu. Hook patch
    // hanya bila bridge terkonfigurasi; panggilannya di luar
    // gerbang serial mesin.
    let hook = planner.map(|planner| {
        MandorReplanHook::new(
            planner,
            engine.app_names(),
            engine,
            carry.tier.unwrap_or(ModelTier::Kecil),
            carry.privacy_epoch.unwrap_or(0),
        )
        .with_session(carry.hash_konteks.clone(), carry.ack_sesi.clone())
    });
    let report = execute_plan_replan(
        engine,
        plan,
        &mut |_, _| false,
        carry,
        task_id,
        goal,
        hook.as_ref()
            .map(|hook| hook as &dyn crate::engine::ReplanHook),
    )?;
    let total = step_total.unwrap_or(report.step_total);
    let mut state = mandor_state.lock().unwrap_or_else(|e| e.into_inner());
    // Hasil basi (stop/reset di tengah, atau operasi lebih baru
    // sudah menulis) dibuang: tidak menimpa, tidak menghapus baru.
    if state.generation == generation && seq >= state.continuation_seq && !engine.is_stopped() {
        state.continuation_seq = seq;
        state.panel = panel_from_report(engine, &report, &state.panel.clone(), step_offset, total);
        state.continuation = report.pending.as_ref().map(|pending| Continuation {
            pending_hash: pending.hash.clone(),
            summary: plan.summary.clone(),
            remaining: report.remaining.clone(),
            task_id: report.task_id.clone(),
            goal: report.goal.clone(),
            carry_before: report.carry_before_pending.clone(),
            step_offset: step_offset + report.pending_index.map(|i| i + 1).unwrap_or(0),
            step_total: total,
        });
    }
    Ok(report)
}

#[allow(clippy::too_many_arguments)]
fn handle_connection(
    mut stream: TcpStream,
    engine: &Engine,
    mandor: Option<&HttpPlanner>,
    mandor_state: &Mutex<MandorState>,
    token: &[u8],
    port: u16,
    planner_active: &std::sync::atomic::AtomicUsize,
    deadline: Duration,
) -> std::io::Result<()> {
    let request = match read_request(&mut stream, deadline) {
        Some(req) => req,
        None => {
            return respond(
                &mut stream,
                400,
                "application/json",
                "{\"error\":\"permintaan tidak valid\"}",
                None,
            )
        }
    };

    // Host harus persis alamat loopback kita (anti DNS-rebinding).
    let expected_host = format!("127.0.0.1:{port}");
    if request.header("host") != Some(expected_host.as_str()) {
        return respond(
            &mut stream,
            403,
            "application/json",
            "{\"error\":\"host tidak cocok\"}",
            None,
        );
    }
    // Origin, bila dikirim browser, harus persis asal HUD ini.
    if let Some(origin) = request.header("origin") {
        let expected_origin = format!("http://127.0.0.1:{port}");
        if origin != expected_origin {
            return respond(
                &mut stream,
                403,
                "application/json",
                "{\"error\":\"origin tidak cocok\"}",
                None,
            );
        }
    }

    let path_only = request.path.split('?').next().unwrap_or("/");

    if request.method == "GET" {
        if path_only == "/" {
            let nonce = random_hex(16);
            let csp = format!(
                "default-src 'none'; script-src 'nonce-{nonce}'; style-src 'nonce-{nonce}'; \
                 connect-src 'self'; base-uri 'none'; form-action 'self'; frame-ancestors 'none'"
            );
            let page = hud_page(&nonce);
            return respond(
                &mut stream,
                200,
                "text/html; charset=utf-8",
                &page,
                Some(&csp),
            );
        }
        return respond(
            &mut stream,
            404,
            "application/json",
            "{\"error\":\"tidak ditemukan\"}",
            None,
        );
    }

    if request.method != "POST" {
        return respond(
            &mut stream,
            405,
            "application/json",
            "{\"error\":\"metode tidak diizinkan\"}",
            None,
        );
    }

    // Semua POST wajib token sesi + JSON (pertahanan CSRF berlapis).
    let given_token = request.header("x-semar-token").unwrap_or("");
    if !constant_time_eq(given_token.as_bytes(), token) {
        return respond(
            &mut stream,
            401,
            "application/json",
            "{\"error\":\"token sesi salah atau tidak ada\"}",
            None,
        );
    }
    let content_type = request.header("content-type").unwrap_or("");
    let content_type_lower = content_type.to_ascii_lowercase();
    let content_type_ok = content_type_lower == "application/json"
        || content_type_lower == "application/json; charset=utf-8"
        || content_type_lower == "application/json;charset=utf-8";
    if !content_type_ok {
        return respond(
            &mut stream,
            400,
            "application/json",
            "{\"error\":\"content-type harus application/json\"}",
            None,
        );
    }
    if request.body.len() > MAX_BODY_BYTES {
        return respond(
            &mut stream,
            413,
            "application/json",
            "{\"error\":\"body terlalu besar\"}",
            None,
        );
    }
    let body = match String::from_utf8(request.body.clone()) {
        Ok(body) => body,
        Err(_) => {
            return respond(
                &mut stream,
                400,
                "application/json",
                "{\"error\":\"body harus UTF-8 valid\"}",
                None,
            )
        }
    };

    // Batas laju per token sesi per rute. /stop dan /reset tidak
    // pernah dibatasi; /approve dan /reject ember cadangan sendiri.
    // Berhenti suara Bos yang persis frasa daruratnya bebas bucket
    // perintah, dan persetujuan suara persis memakai ember
    // cadangannya sendiri: banjir token tidak boleh mengunci
    // berhenti/setuju Bos. Frasa lain tetap bucket biasa.
    let urgent_voice_lane = if path_only == "/command"
        && json_string_field(&body, "source")
            .as_deref()
            .and_then(CommandSource::parse)
            == Some(CommandSource::Voice)
    {
        match json_string_field(&body, "command") {
            Some(command) if is_urgent_voice(&command) => Some("stop"),
            Some(command)
                if normalize_voice_transcript(&command)
                    .map(|normalized| is_voice_approval(&normalized))
                    .unwrap_or(false) =>
            {
                Some("approval")
            }
            _ => None,
        }
    } else {
        None
    };
    let rate_route = match path_only {
        "/command" if urgent_voice_lane == Some("stop") => None,
        "/command" => Some("command"),
        "/mandor" | "/mandor/run" => Some("mandor"),
        "/approve" | "/reject" => Some("approve"),
        _ => None,
    };
    if let Some(route) = rate_route {
        let allowed = {
            let mut state = mandor_state.lock().unwrap_or_else(|e| e.into_inner());
            match route {
                "command" if urgent_voice_lane == Some("approval") => {
                    state.rate_limits.urgent_voice.take()
                }
                "command" => state.rate_limits.command.take(),
                "mandor" => state.rate_limits.mandor.take(),
                _ => state.rate_limits.approve.take(),
            }
        };
        if !allowed {
            engine.audit_rate_limited(route);
            return respond(
                &mut stream,
                429,
                "application/json",
                "{\"error\":\"terlalu banyak permintaan; tunggu sebentar lalu coba lagi\"}",
                None,
            );
        }
    }

    match path_only {
        "/command" => {
            let command = match json_string_field(&body, "command") {
                Some(c) => c,
                None => {
                    return respond(
                        &mut stream,
                        400,
                        "application/json",
                        "{\"error\":\"field command wajib ada\"}",
                        None,
                    )
                }
            };
            let source = match json_string_field(&body, "source") {
                None if scan_object(&body, "source", |parser| {
                    parser.skip_value(0).map(|_| true)
                })
                .is_some() =>
                {
                    return respond(
                        &mut stream,
                        400,
                        "application/json",
                        "{\"error\":\"source harus text atau voice\"}",
                        None,
                    )
                }
                None => CommandSource::Text,
                Some(value) => match CommandSource::parse(&value) {
                    Some(source) => source,
                    None => {
                        return respond(
                            &mut stream,
                            400,
                            "application/json",
                            "{\"error\":\"source harus text atau voice\"}",
                            None,
                        )
                    }
                },
            };
            // features hadir tapi rusak/bukan larik angka = 400,
            // bukan diam-diam dianggap tidak ada.
            let features_present = scan_object(&body, "features", |parser| {
                parser.skip_value(0).map(|_| true)
            })
            .is_some();
            let features = json_number_array(&body, "features");
            if features_present && features.is_none() {
                return respond(
                    &mut stream,
                    400,
                    "application/json",
                    "{\"error\":\"features harus larik angka\"}",
                    None,
                );
            }
            let mut voice_reservation: Option<u64> = None;
            if source == CommandSource::Voice && !is_urgent_voice(&command) {
                // Kunci dari bentuk perintah ternormalisasi, bukan
                // teks mentah: panggilan/kapital/tanda baca akhir
                // yang berbeda tidak meloloskan ucapan dobel, dan
                // perintah berbeda tidak saling menekan.
                let normalized = voice_cooldown_key(&command);
                let mut state = mandor_state.lock().unwrap_or_else(|e| e.into_inner());
                if let Some((last, at, _)) = &state.last_voice {
                    if *last == normalized && at.elapsed() < Duration::from_millis(600) {
                        let json = outcome_json(
                            &command,
                            "SEPELE",
                            "Transkrip suara dobel diabaikan (cooldown 600 ms).",
                            None,
                        );
                        return respond(&mut stream, 200, "application/json", &json, None);
                    }
                }
                state.voice_seq = state.voice_seq.wrapping_add(1);
                voice_reservation = Some(state.voice_seq);
                state.last_voice = Some((normalized, Instant::now(), state.voice_seq));
            }
            let outcome = engine.handle_command_features(&command, source, features.as_deref());
            if outcome.voice_rejected {
                // Suara ditolak sidik tidak memasang cooldown:
                // ucapan Bos yang sama persis tetap diterima.
                if let Some(id) = voice_reservation {
                    let mut state = mandor_state.lock().unwrap_or_else(|e| e.into_inner());
                    if state.last_voice.as_ref().map(|(_, _, i)| *i) == Some(id) {
                        state.last_voice = None;
                    }
                }
            }
            if engine.is_stopped() {
                // Berhenti lewat teks/suara sama mutlaknya dengan
                // tombol Stop: pratinjau dan sisa rencana gugur.
                let mut state = mandor_state.lock().unwrap_or_else(|e| e.into_inner());
                bump_generation(&mut state);
            }
            // Saklar privasi yang baru berubah membatalkan
            // pratinjau/kelanjutan epoch lama seketika.
            cancel_stale_privacy_artifacts(engine, mandor_state);
            // Perintah teks biasa, termasuk follow-up "ulangi" /
            // "batalkan" / "yang tadi" dari tombol HUD: diteruskan
            // apa adanya ke gerbang engine yang sama, panel loop
            // ikut supaya HUD tetap menunjukkan status terakhir.
            let base = outcome_json(
                &outcome.transcript,
                &outcome.classification,
                &outcome.message,
                outcome.pending.as_ref(),
            );
            // Miss terstruktur: HUD mengisi kotak Tujuan dari field
            // ini dan Bos tetap klik Minta rencana + Jalankan
            // sendiri; tidak ada pengiriman diam-diam.
            let base = match &outcome.miss {
                Some(miss) => format!(
                    "{},\"routing\":{{\"route\":{},\"reason\":{},\
                     \"offer_bridge\":{},\"goal\":{}}}}}",
                    base.trim_end_matches('}'),
                    escape_json(miss.decision.route.label()),
                    escape_json(miss.decision.reason),
                    miss.offer_bridge,
                    escape_json(&miss.goal),
                ),
                None => base,
            };
            let json = with_panel(base, &panel_snapshot(engine, mandor_state));
            respond(&mut stream, 200, "application/json", &json, None)
        }
        "/mandor" => {
            // Tujuan bahasa bebas Bos -> rencana Mandor -> gerbang
            // yang sama. Langkah berisiko berhenti di kotak
            // persetujuan HUD; AI tidak menyetujui langkahnya sendiri.
            let goal = match json_string_field(&body, "goal") {
                Some(g) => g,
                None => {
                    return respond(
                        &mut stream,
                        400,
                        "application/json",
                        "{\"error\":\"field goal wajib ada\"}",
                        None,
                    )
                }
            };
            let Some(planner) = mandor else {
                let json = outcome_json(
                    &goal,
                    "BLOCK",
                    "Ditolak: Mandor belum dipasang. Jalankan serve dengan \
                     --mandor-url http://127.0.0.1:<port>/plan dan bridge Mandor berjalan.",
                    None,
                );
                return respond(&mut stream, 400, "application/json", &json, None);
            };
            // Permit planner: /mandor lambat tidak memonopoli slot.
            let planner_cur = planner_active.fetch_add(1, std::sync::atomic::Ordering::SeqCst);
            if planner_cur >= 4 {
                planner_active.fetch_sub(1, std::sync::atomic::Ordering::SeqCst);
                let json = outcome_json(
                    &goal,
                    "BLOCK",
                    "Ditolak: Mandor sedang menyusun rencana lain.",
                    None,
                );
                return respond(&mut stream, 503, "application/json", &json, None);
            }
            struct PlannerGuard<'a>(&'a std::sync::atomic::AtomicUsize);
            impl Drop for PlannerGuard<'_> {
                fn drop(&mut self) {
                    self.0.fetch_sub(1, std::sync::atomic::Ordering::SeqCst);
                }
            }
            let _planner_guard = PlannerGuard(planner_active);
            let (generation, seq) = {
                let mut state = mandor_state.lock().unwrap_or_else(|e| e.into_inner());
                state.seq = state.seq.wrapping_add(1);
                (state.generation, state.seq)
            };
            // Fase pratinjau: belum ada yang dijalankan. Bos melihat
            // langkah persisnya dulu, lalu klik Jalankan rencana.
            match preview_plan_routed(engine, planner, &goal) {
                Ok(preview) => {
                    let plan = preview.plan;
                    let validated = preview.validated;
                    let id = random_hex(16);
                    let display = format!(
                        "{}\nTingkat model: {} (routing {}); payload {} byte.",
                        preview_display(&plan, &validated),
                        preview.tier.label(),
                        preview.decision.reason,
                        preview.payload_bytes
                    );
                    {
                        let mut state = mandor_state.lock().unwrap_or_else(|e| e.into_inner());
                        if engine.is_stopped()
                            || state.generation != generation
                            || seq < state.preview_seq
                            || engine.privacy_state().epoch != preview.epoch
                        {
                            drop(state);
                            let json = outcome_json(
                                &goal,
                                "BLOCK",
                                "Ditolak: keadaan berubah selama Mandor merencanakan.",
                                None,
                            );
                            return respond(&mut stream, 400, "application/json", &json, None);
                        }
                        state.preview_seq = seq;
                        // Bridge menerima kunci: penolakan lama gugur.
                        // Panel menunjukkan rencana siap diperiksa,
                        // belum ada langkah yang jalan.
                        state.panel.bridge_auth_rejected = false;
                        state.panel.step_current = 0;
                        state.panel.step_total = validated.len();
                        state.panel.status = "siap_diperiksa".to_string();
                        state.panel.verification = "belum_dijalankan".to_string();
                        state.panel.stop_reason = String::new();
                        // Amplop rencana asli + tujuan disimpan
                        // bersama pratinjau untuk patch replan.
                        let envelope = {
                            let commands: Vec<String> =
                                validated.iter().map(|v| v.command.clone()).collect();
                            let actions: Vec<_> = commands
                                .iter()
                                .filter_map(|c| {
                                    crate::command::parse_command(c, &engine.app_names()).ok()
                                })
                                .collect();
                            crate::engine::PlanEnvelope::from_plan(&commands, &actions)
                        };
                        state.preview = Some(StoredPreview {
                            id: id.clone(),
                            plan,
                            expiry_unix: crate::engine::now_unix() + 300,
                            goal: goal.clone(),
                            carry: LoopCarry {
                                envelope: Some(envelope),
                                goal: Some(goal.clone()),
                                tier: Some(preview.tier),
                                privacy_epoch: Some(preview.epoch),
                                hash_konteks: Some(preview.hash_konteks.clone()),
                                ack_sesi: Some(preview.ack_sesi.clone()),
                                ..LoopCarry::default()
                            },
                            task_id: preview.task_id.clone(),
                            epoch: preview.epoch,
                        });
                        // Continuation yang hidup tidak dihapus
                        // pratinjau baru; keduanya terikat id/hash.
                    }
                    let base = outcome_json_speak(
                        &goal,
                        "BERISIKO",
                        &display,
                        None,
                        Some("Rencana Mandor siap diperiksa di layar, Bos."),
                    );
                    let json = with_panel(
                        format!(
                            "{},\"plan_id\":{}}}",
                            base.trim_end_matches('}'),
                            escape_json(&id)
                        ),
                        &panel_snapshot(engine, mandor_state),
                    );
                    respond(&mut stream, 200, "application/json", &json, None)
                }
                Err(reason) => {
                    // Penolakan kunci ditampilkan jujur tanpa nilai
                    // kunci; perintah lokal tetap jalan sesudahnya.
                    if is_bridge_auth_rejection(&reason) {
                        record_bridge_auth_rejection(mandor_state);
                    }
                    let json = with_panel(
                        outcome_json(
                            &goal,
                            "BLOCK",
                            &format!("Ditolak: {}", safe_bridge_reason(&reason)),
                            None,
                        ),
                        &panel_snapshot(engine, mandor_state),
                    );
                    respond(&mut stream, 400, "application/json", &json, None)
                }
            }
        }
        "/mandor/run" => {
            cancel_stale_privacy_artifacts(engine, mandor_state);
            let plan_id = json_string_field(&body, "plan_id").unwrap_or_default();
            let stored = {
                let mut state = mandor_state.lock().unwrap_or_else(|e| e.into_inner());
                match state.preview.as_ref() {
                    Some(preview) if crate::engine::now_unix() > preview.expiry_unix => {
                        state.preview = None;
                        None
                    }
                    Some(preview)
                        if constant_time_eq(preview.id.as_bytes(), plan_id.as_bytes()) =>
                    {
                        state.preview.take()
                    }
                    _ => None,
                }
            };
            let Some(stored) = stored else {
                let json = outcome_json(
                    "",
                    "BLOCK",
                    "Ditolak: pratinjau rencana tidak ada/kedaluwarsa; minta Mandor lagi.",
                    None,
                );
                return respond(&mut stream, 400, "application/json", &json, None);
            };
            if engine.check_egress(Some(stored.epoch)).is_err() {
                let json = outcome_json(
                    "",
                    "BLOCK",
                    "Ditolak: mode privasi berubah sejak pratinjau dibuat; \
                     pratinjau dibatalkan, minta rencana baru.",
                    None,
                );
                return respond(&mut stream, 400, "application/json", &json, None);
            }
            match run_plan_storing(
                engine,
                mandor_state,
                &stored.plan,
                stored.carry,
                Some(&stored.task_id),
                0,
                None,
                mandor,
                Some(&stored.goal),
            ) {
                Ok(report) => {
                    let classification = if report.pending.is_some() {
                        "BERISIKO"
                    } else if report.halted_reason.is_some() {
                        "BLOCK"
                    } else {
                        "SEPELE"
                    };
                    let json = with_panel(
                        outcome_json_speak(
                            "",
                            classification,
                            &report.display(),
                            report.pending.as_ref(),
                            Some("Rencana Mandor selesai dijalankan, Bos. Rinciannya di layar."),
                        ),
                        &panel_snapshot(engine, mandor_state),
                    );
                    respond(&mut stream, 200, "application/json", &json, None)
                }
                Err(reason) => {
                    if is_bridge_auth_rejection(&reason) {
                        record_bridge_auth_rejection(mandor_state);
                    }
                    let json = with_panel(
                        outcome_json(
                            "",
                            "BLOCK",
                            &format!("Ditolak: {}", safe_bridge_reason(&reason)),
                            None,
                        ),
                        &panel_snapshot(engine, mandor_state),
                    );
                    respond(&mut stream, 400, "application/json", &json, None)
                }
            }
        }
        "/approve" => {
            // Kelanjutan epoch privasi lama gugur sebelum diambil;
            // langkah lokal yang menunggu izin tetap dinilai
            // gerbang engine seperti biasa.
            cancel_stale_privacy_artifacts(engine, mandor_state);
            let hash = json_string_field(&body, "hash").unwrap_or_default();
            // Sisa rencana hanya terikat hash titik berhentinya.
            // Ambil kelanjutannya lebih dulu supaya langkah yang
            // disetujui bisa diverifikasi dan dicatat receipt-nya
            // sebelum sisa rencana diputuskan jalan atau berhenti.
            let continuation = {
                let mut state = mandor_state.lock().unwrap_or_else(|e| e.into_inner());
                if state
                    .continuation
                    .as_ref()
                    .map(|c| constant_time_eq(c.pending_hash.as_bytes(), hash.as_bytes()))
                    .unwrap_or(false)
                {
                    state.continuation.take()
                } else {
                    None
                }
            };
            match continuation {
                Some(c) => match engine.approve_for_plan(&hash, &c.task_id) {
                    Ok(step) => {
                        let message = format!(
                            "{}\n   {} (receipt #{})",
                            step.message.trim(),
                            step.verification.describe(),
                            step.receipt_id
                        );
                        // Carry kelanjutan persis: aksi + observasi
                        // + durasi langkah yang disetujui mengonsumsi
                        // taint/anggaran run yang sama.
                        let carry_after = c.carry_before.after_approved_step(
                            &step.action,
                            &step.observation,
                            step.duration_ms,
                        );
                        // Gagal verifikasi non-destruktif sesudah
                        // persetujuan HUD: patch replan kelanjutan
                        // yang sama (amplop asli, anggaran sama,
                        // izin baru tiap langkah patch). Bridge
                        // dipanggil di luar gerbang serial; berhenti
                        // darurat dicek sebelum dan sesudah.
                        if matches!(step.verification, crate::verify::Invariant::Failed(_))
                            && !engine.is_stopped()
                        {
                            if let Some(planner) = mandor {
                                let goal = c.goal.clone().unwrap_or_default();
                                match patch_plan_after_failure(
                                    engine,
                                    planner,
                                    &engine.app_names(),
                                    &goal,
                                    &c.task_id,
                                    &step.action,
                                    &step.observation,
                                    &c.remaining,
                                    &carry_after,
                                ) {
                                    Ok(Some((patch_plan, patch_carry))) => {
                                        if engine.is_stopped() {
                                            let json = with_panel(
                                                outcome_json(
                                                    "",
                                                    "BLOCK",
                                                    &format!(
                                                        "{message}\nBerhenti darurat aktif; patch replan dibuang."
                                                    ),
                                                    None,
                                                ),
                                                &panel_snapshot(engine, mandor_state),
                                            );
                                            return respond(
                                                &mut stream,
                                                200,
                                                "application/json",
                                                &json,
                                                None,
                                            );
                                        }
                                        match run_plan_storing(
                                            engine,
                                            mandor_state,
                                            &patch_plan,
                                            patch_carry,
                                            Some(&c.task_id),
                                            c.step_offset,
                                            Some(c.step_total),
                                            mandor,
                                            Some(&goal),
                                        ) {
                                            Ok(report) => {
                                                let classification = if report.pending.is_some() {
                                                    "BERISIKO"
                                                } else if report.halted_reason.is_some() {
                                                    "BLOCK"
                                                } else {
                                                    "SEPELE"
                                                };
                                                let combined = format!(
                                                    "{message}\nPatch replan diusulkan di dalam amplop rencana asli; tiap langkahnya menunggu izin baru.\n{}",
                                                    report.display()
                                                );
                                                let json = with_panel(
                                                    outcome_json_speak(
                                                        "",
                                                        classification,
                                                        &combined,
                                                        report.pending.as_ref(),
                                                        Some(
                                                            "Patch replan menunggu persetujuan di layar, Bos.",
                                                        ),
                                                    ),
                                                    &panel_snapshot(engine, mandor_state),
                                                );
                                                return respond(
                                                    &mut stream,
                                                    200,
                                                    "application/json",
                                                    &json,
                                                    None,
                                                );
                                            }
                                            Err(reason) => {
                                                let json = with_panel(
                                                    outcome_json(
                                                        "",
                                                        "BLOCK",
                                                        &format!(
                                                            "{message}\nPatch replan ditolak: {}",
                                                            safe_bridge_reason(&reason)
                                                        ),
                                                        None,
                                                    ),
                                                    &panel_snapshot(engine, mandor_state),
                                                );
                                                return respond(
                                                    &mut stream,
                                                    200,
                                                    "application/json",
                                                    &json,
                                                    None,
                                                );
                                            }
                                        }
                                    }
                                    Ok(None) => {}
                                    Err(reason) => {
                                        // Patch tidak sah/auth/timeout:
                                        // berhenti jujur, sisa tidak jalan.
                                        let json = with_panel(
                                            outcome_json(
                                                "",
                                                "BLOCK",
                                                &format!(
                                                    "{message}\nRencana berhenti: {}. Sisa rencana tidak dijalankan.",
                                                    safe_bridge_reason(&reason)
                                                ),
                                                None,
                                            ),
                                            &panel_snapshot(engine, mandor_state),
                                        );
                                        return respond(
                                            &mut stream,
                                            200,
                                            "application/json",
                                            &json,
                                            None,
                                        );
                                    }
                                }
                            }
                        }
                        if c.remaining.is_empty() {
                            let verified = step.verification.is_verified();
                            {
                                let mut state =
                                    mandor_state.lock().unwrap_or_else(|e| e.into_inner());
                                let previous = state.panel.clone();
                                state.panel = LoopPanel {
                                    step_current: c.step_total,
                                    step_total: c.step_total,
                                    status: if verified {
                                        "selesai".to_string()
                                    } else {
                                        "berhenti".to_string()
                                    },
                                    verification: match step.verification.label() {
                                        "terverifikasi" => "lulus".to_string(),
                                        "gagal" => "gagal".to_string(),
                                        _ => "tidak_terverifikasi".to_string(),
                                    },
                                    stop_reason: if verified {
                                        String::new()
                                    } else {
                                        "langkah terakhir tidak terverifikasi".to_string()
                                    },
                                    receipt: receipt_panel_text(engine, &previous),
                                    bridge_auth_rejected: previous.bridge_auth_rejected,
                                    privacy_on: previous.privacy_on,
                                    privacy_epoch: previous.privacy_epoch,
                                    token_usage: previous.token_usage.clone(),
                                    memory_summary: previous.memory_summary.clone(),
                                };
                            }
                            let json = with_panel(
                                outcome_json(
                                    "",
                                    if verified { "BERISIKO" } else { "BLOCK" },
                                    &message,
                                    None,
                                ),
                                &panel_snapshot(engine, mandor_state),
                            );
                            return respond(&mut stream, 200, "application/json", &json, None);
                        }
                        if !step.verification.is_verified() {
                            // Tidak terverifikasi/gagal menghentikan
                            // rencana: sisa tidak dijalankan.
                            let reason = format!(
                                "langkah yang disetujui {}; sisa rencana tidak dijalankan",
                                step.verification.label()
                            );
                            {
                                let mut state =
                                    mandor_state.lock().unwrap_or_else(|e| e.into_inner());
                                let previous = state.panel.clone();
                                state.panel = LoopPanel {
                                    step_current: c.step_offset,
                                    step_total: c.step_total,
                                    status: "berhenti".to_string(),
                                    verification: match step.verification.label() {
                                        "gagal" => "gagal".to_string(),
                                        _ => "tidak_terverifikasi".to_string(),
                                    },
                                    stop_reason: reason.clone(),
                                    receipt: receipt_panel_text(engine, &previous),
                                    bridge_auth_rejected: previous.bridge_auth_rejected,
                                    privacy_on: previous.privacy_on,
                                    privacy_epoch: previous.privacy_epoch,
                                    token_usage: previous.token_usage.clone(),
                                    memory_summary: previous.memory_summary.clone(),
                                };
                            }
                            let combined = format!(
                                "{message}\nRencana berhenti: {reason}.\nBelum dijalankan: {} langkah.",
                                c.remaining.len()
                            );
                            let json = with_panel(
                                outcome_json("", "BLOCK", &combined, None),
                                &panel_snapshot(engine, mandor_state),
                            );
                            return respond(&mut stream, 200, "application/json", &json, None);
                        }
                        let plan = Plan {
                            summary: c.summary,
                            steps: c.remaining,
                        };
                        match run_plan_storing(
                            engine,
                            mandor_state,
                            &plan,
                            carry_after,
                            Some(&c.task_id),
                            c.step_offset,
                            Some(c.step_total),
                            mandor,
                            c.goal.as_deref(),
                        ) {
                            Ok(report) => {
                                let classification = if report.pending.is_some() {
                                    "BERISIKO"
                                } else if report.halted_reason.is_some() {
                                    "BLOCK"
                                } else {
                                    "SEPELE"
                                };
                                let combined = format!("{message}\n{}", report.display());
                                let json = with_panel(
                                    outcome_json_speak(
                                        "",
                                        classification,
                                        &combined,
                                        report.pending.as_ref(),
                                        Some(
                                            "Rencana Mandor dilanjutkan, Bos. Rinciannya di layar.",
                                        ),
                                    ),
                                    &panel_snapshot(engine, mandor_state),
                                );
                                respond(&mut stream, 200, "application/json", &json, None)
                            }
                            Err(reason) => {
                                if is_bridge_auth_rejection(&reason) {
                                    record_bridge_auth_rejection(mandor_state);
                                }
                                let combined = format!(
                                    "{message}\nSisa rencana Mandor ditolak: {}",
                                    safe_bridge_reason(&reason)
                                );
                                let json = with_panel(
                                    outcome_json("", "BLOCK", &combined, None),
                                    &panel_snapshot(engine, mandor_state),
                                );
                                respond(&mut stream, 200, "application/json", &json, None)
                            }
                        }
                    }
                    Err(reason) => {
                        let json = outcome_json("", "BLOCK", &format!("Ditolak: {reason}"), None);
                        respond(&mut stream, 403, "application/json", &json, None)
                    }
                },
                None => match engine.approve_outcome(&hash) {
                    Ok(outcome) => {
                        // Langkah majemuk berikutnya yang berisiko
                        // tampil di kotak persetujuan yang sama.
                        let json = with_panel(
                            outcome_json(
                                "",
                                "BERISIKO",
                                &outcome.message,
                                outcome.pending.as_ref(),
                            ),
                            &panel_snapshot(engine, mandor_state),
                        );
                        respond(&mut stream, 200, "application/json", &json, None)
                    }
                    Err(reason) => {
                        let json = outcome_json("", "BLOCK", &format!("Ditolak: {reason}"), None);
                        respond(&mut stream, 403, "application/json", &json, None)
                    }
                },
            }
        }
        "/poll" => {
            // Notifikasi jatuh tempo/terlewat untuk HUD terautentikasi.
            // Label pemilik hanya tampil di sini, tidak masuk audit.
            cancel_stale_privacy_artifacts(engine, mandor_state);
            let notes = engine.drain_notifications();
            let items: Vec<String> = notes.iter().map(|note| escape_json(note)).collect();
            // Panel ikut poll: indikator privasi HUD selalu dari
            // state otoritatif engine, tidak basi sesudah saklar
            // diubah dari jalur lain.
            let json = with_panel(
                format!("{{\"notifications\":[{}]}}", items.join(",")),
                &panel_snapshot(engine, mandor_state),
            );
            respond(&mut stream, 200, "application/json", &json, None)
        }
        "/reject" => {
            let hash = json_string_field(&body, "hash").unwrap_or_default();
            {
                // Batalkan langkah = batalkan seluruh sisa rencana.
                let mut state = mandor_state.lock().unwrap_or_else(|e| e.into_inner());
                if state
                    .continuation
                    .as_ref()
                    .map(|c| constant_time_eq(c.pending_hash.as_bytes(), hash.as_bytes()))
                    .unwrap_or(false)
                {
                    state.continuation = None;
                }
            }
            let removed = engine.reject(&hash);
            let message = if removed {
                "Persetujuan dibatalkan; aksi tidak dijalankan."
            } else {
                "Tidak ada persetujuan menunggu dengan hash itu."
            };
            let json = outcome_json("", "BERISIKO", message, None);
            respond(&mut stream, 200, "application/json", &json, None)
        }
        "/stop" => {
            {
                let mut state = mandor_state.lock().unwrap_or_else(|e| e.into_inner());
                bump_generation(&mut state);
                state.panel.status = "berhenti".to_string();
                state.panel.stop_reason = "berhenti darurat aktif".to_string();
            }
            let revoked = engine.emergency_stop();
            let message = format!(
                "Berhenti darurat aktif. {revoked} persetujuan menunggu dicabut. Aksi baru diblokir sampai reset."
            );
            let json = with_panel(
                outcome_json("berhenti", "SEPELE", &message, None),
                &panel_snapshot(engine, mandor_state),
            );
            respond(&mut stream, 200, "application/json", &json, None)
        }
        "/reset" => {
            {
                let mut state = mandor_state.lock().unwrap_or_else(|e| e.into_inner());
                bump_generation(&mut state);
                // Run baru mulai bersih: panel loop/receipt dan
                // penolakan kunci lama tidak diwariskan.
                state.panel = LoopPanel::default();
            }
            engine.reset();
            let json = with_panel(
                outcome_json(
                    "reset",
                    "SEPELE",
                    "SEMAR aktif lagi. Aksi berisiko tetap butuh persetujuan.",
                    None,
                ),
                &panel_snapshot(engine, mandor_state),
            );
            respond(&mut stream, 200, "application/json", &json, None)
        }
        "/voiceprint/enroll" => {
            if engine.is_stopped() {
                let json = outcome_json(
                    "",
                    "BLOCK",
                    "Ditolak: berhenti darurat aktif; sidik suara dibekukan. Reset dulu.",
                    None,
                );
                return respond(&mut stream, 403, "application/json", &json, None);
            }
            let samples = json_samples(&body).unwrap_or_default();
            match engine.enroll_voice(&samples) {
                Ok(count) => {
                    let json = outcome_json("", "SEPELE",
                        &format!("Sidik suara Bos terdaftar dari {count} contoh. Perintah suara kini hanya dari suara Bos."), None);
                    respond(&mut stream, 200, "application/json", &json, None)
                }
                Err(reason) => {
                    let json = outcome_json("", "BLOCK", &format!("Ditolak: {reason}"), None);
                    respond(&mut stream, 400, "application/json", &json, None)
                }
            }
        }
        "/voiceprint/clear" => {
            if engine.is_stopped() {
                let json = outcome_json(
                    "",
                    "BLOCK",
                    "Ditolak: berhenti darurat aktif; sidik suara dibekukan. Reset dulu.",
                    None,
                );
                return respond(&mut stream, 403, "application/json", &json, None);
            }
            match engine.clear_voice_profile() {
                Ok(()) => {
                    let json = outcome_json(
                        "",
                        "SEPELE",
                        "Sidik suara dihapus. Perintah suara kembali tanpa pembeda suara.",
                        None,
                    );
                    respond(&mut stream, 200, "application/json", &json, None)
                }
                Err(reason) => {
                    let json = outcome_json("", "BLOCK", &format!("Ditolak: {reason}"), None);
                    respond(&mut stream, 400, "application/json", &json, None)
                }
            }
        }
        "/tray" => {
            let listening = json_bool_field(&body, "listening").unwrap_or(false);
            let json = outcome_json("", "SEPELE", &engine.tray_status(listening), None);
            respond(&mut stream, 200, "application/json", &json, None)
        }
        _ => respond(
            &mut stream,
            404,
            "application/json",
            "{\"error\":\"tidak ditemukan\"}",
            None,
        ),
    }
}

/// Halaman HUD bertema wayang: gunungan digambar sebagai SVG orisinal
/// sederhana, tanpa sumber daya luar. Semua teks dinamis dimasukkan
/// lewat `textContent` di sisi browser, jadi tidak ada HTML mentah
/// dari perintah pengguna yang pernah dirender.
fn hud_page(nonce: &str) -> String {
    format!(
        r##"<!DOCTYPE html>
<html lang="id">
<head>
<meta charset="utf-8">
<meta name="viewport" content="width=device-width, initial-scale=1">
<title>SEMAR</title>
<style nonce="{nonce}">
  body {{ margin:0; font-family: Georgia, 'Times New Roman', serif;
         background:#1d130b; color:#f3e5c8; }}
  main {{ max-width:720px; margin:0 auto; padding:24px 16px 48px; }}
  header {{ text-align:center; }}
  h1 {{ letter-spacing:.35em; margin:8px 0 0; color:#e8b84b; }}
  .sub {{ color:#c9a86a; font-style:italic; margin-top:4px; }}
  .card {{ background:#2a1c10; border:1px solid #6b4a1f; border-radius:12px;
           padding:16px; margin-top:16px; }}
  label {{ display:block; margin-bottom:6px; color:#e8b84b; }}
  label.spaced {{ margin-top:14px; }}
  input[type=text], input[type=password] {{ width:100%; box-sizing:border-box; padding:10px;
    border-radius:8px; border:1px solid #6b4a1f; background:#160e07;
    color:#f3e5c8; font-size:16px; }}
  button {{ padding:10px 16px; border-radius:8px; border:1px solid #e8b84b;
    background:#3a2612; color:#f3e5c8; cursor:pointer; font-size:15px; }}
  button:hover {{ background:#4d3218; }}
  button.danger {{ border-color:#c0392b; background:#3d1410; }}
  .row {{ display:flex; gap:8px; flex-wrap:wrap; margin-top:10px; }}
  pre {{ white-space:pre-wrap; word-break:break-word; background:#160e07;
         border:1px solid #6b4a1f; border-radius:8px; padding:12px;
         min-height:60px; }}
  #approval {{ border-color:#e8b84b; display:none; }}
  button.listening {{ border-color:#c0392b; background:#5a1a12; }}
  #gunungan {{ transition: filter .25s ease, transform .25s ease; }}
  #gunungan.dengar {{ filter: drop-shadow(0 0 14px #e8b84b); transform: scale(1.06); }}
  #gunungan.berhenti {{ filter: grayscale(1) drop-shadow(0 0 10px #c0392b); }}
  #ptt {{ touch-action:none; user-select:none; -webkit-user-select:none; }}
  #ptt.listening {{ border-color:#c0392b; background:#5a1a12; }}
  #visual-state {{ color:#e8b84b; font-style:italic; }}
  .check {{ display:flex; gap:8px; align-items:center; margin-top:10px;
    color:#f3e5c8; font-size:15px; }}
  .check input {{ width:18px; height:18px; }}
  .hint {{ color:#c9a86a; font-size:14px; }}
  code {{ color:#ffd97a; }}
</style>
</head>
<body>
<main>
  <header>
    <svg id="gunungan" class="idle" width="90" height="120" viewBox="0 0 90 120" role="img" aria-label="Gunungan">
      <path d="M45 4 C62 26 76 44 76 70 C76 94 62 108 45 116 C28 108 14 94 14 70 C14 44 28 26 45 4 Z"
            fill="none" stroke="#e8b84b" stroke-width="3"/>
      <path d="M45 20 C56 36 64 50 64 68 C64 86 55 96 45 102 C35 96 26 86 26 68 C26 50 34 36 45 20 Z"
            fill="none" stroke="#c9a86a" stroke-width="2"/>
      <circle cx="45" cy="52" r="9" fill="none" stroke="#e8b84b" stroke-width="2"/>
      <path d="M45 70 L45 96 M32 84 L58 84" stroke="#c9a86a" stroke-width="2"/>
      <circle cx="45" cy="52" r="3" fill="#e8b84b"/>
    </svg>
    <h1>SEMAR</h1>
    <p class="sub">Punakawan penjaga komputer: yang sepele langsung jalan,
    yang berisiko minta izin dulu.</p>
    <p id="visual-state">Semar diam, siap mendengar.</p>
    <p class="hint" id="tray-status"></p>
  </header>

  <section class="card">
    <label for="token">Token sesi</label>
    <input type="password" id="token" autocomplete="off" placeholder="terisi otomatis dari tautan HUD">
    <label for="command" class="spaced">Perintah</label>
    <input type="text" id="command" autocomplete="off"
      placeholder="contoh: status / daftar file / buat file catatan.txt halo">
    <div class="row">
      <button id="send" type="button">Kirim perintah</button>
      <button id="stop" type="button" class="danger">Berhenti darurat</button>
      <button id="reset" type="button">Reset</button>
    </div>
    <p class="hint">Sepele tanpa izin: <code>status</code>, <code>daftar file</code>,
    <code>baca &lt;path&gt;</code>, <code>notifikasi &lt;teks&gt;</code>,
    <code>buka &lt;aplikasi-izin&gt;</code>, <code>berhenti</code>.
    Berisiko wajib persetujuan: <code>buat file &lt;path&gt; &lt;isi&gt;</code>,
    <code>buka https://...</code> (publik saja), <code>reset</code>,
    <code>ketik &lt;teks&gt;</code>, <code>tekan &lt;tombol&gt;</code>,
    <code>klik [x y]</code>, <code>tutup &lt;aplikasi&gt;</code>.
    Desktop sepele: <code>kursor &lt;x&gt; &lt;y&gt;</code>, <code>gulir atas/bawah</code>,
    <code>fokus &lt;aplikasi&gt;</code>, <code>volume naik/turun/bisu</code>,
    <code>pengaturan [wifi/suara/tampilan/...]</code>,
    <code>daftar jendela</code>, <code>jendela aktif</code>,
    <code>daftar elemen</code>, <code>volume status</code>.
    Elemen berisiko: <code>aktifkan tombol &lt;nama&gt;</code>,
    <code>ketik di kolom &lt;nama&gt; &lt;teks&gt;</code>,
    <code>tangkap layar &lt;path.png&gt;</code> (sandbox saja).
    Nama elemen berbahaya (hapus/bayar/sandi/kirim/...) selalu ditolak.
    Shell, hapus, kata sandi, uang, dan URL lokal/privat selalu ditolak.</p>
  </section>


  <section class="card">
    <label>Suara</label>
    <div class="row">
      <button id="mic" type="button">Bicara ke SEMAR</button>
      <button id="ptt" type="button">Tahan untuk bicara</button>
      <button id="hush" type="button">Diamkan suara SEMAR</button>
    </div>
    <div class="row">
      <button id="enroll" type="button">Daftarkan suara Bos</button>
      <button id="enroll-clear" type="button">Hapus sidik suara</button>
    </div>
    <p class="hint">Sidik suara: klik Daftarkan, lalu ucapkan
    &ldquo;Semar, ini Bos&rdquo; tiga kali. Sesudah terdaftar, perintah
    suara hanya diterima dari suara yang cocok; teks tetap jalan.
    Panggil &ldquo;Semar&rdquo; saja untuk membuka jendela perintah 8 detik.</p>
    <label class="check"><input type="checkbox" id="speak-toggle" checked>
      SEMAR menjawab bersuara (Bahasa Indonesia)</label>
    <label class="check"><input type="checkbox" id="wake-toggle">
      Dengar terus: ucapkan &ldquo;Semar, &hellip;&rdquo; untuk memerintah</label>
    <p class="hint" id="voice-status">Mikrofon belum dipakai. Klik
    &ldquo;Bicara ke SEMAR&rdquo;, izinkan mikrofon, lalu ucapkan perintah,
    contoh: &ldquo;Semar, status&rdquo; atau &ldquo;daftar file&rdquo;.
    Suara Bos mutlak: hal sepele langsung jalan, aksi berisiko yang
    diucapkan langsung dijalankan, dan &ldquo;setujui&rdquo; menyetujui
    aksi yang menunggu. Shell, hapus, kata sandi, dan uang tetap ditolak.</p>
    <p class="hint" id="voice-privacy"></p>
  </section>

  <section class="card">
    <label for="goal">Tujuan untuk Mandor</label>
    <input type="text" id="goal" autocomplete="off"
      placeholder="contoh: siapkan catatan rapat dan buka firefox">
    <div class="row">
      <button id="ask-mandor" type="button">Minta rencana Mandor</button>
      <button id="run-mandor" type="button" style="display:none">Jalankan rencana ini</button>
    </div>
    <p class="hint">Tujuan dikirim ke AI lewat bridge Mandor lokal di mesin
    ini — jangan tulis kata sandi/rahasia sebagai tujuan. Mandor menyusun
    rencana dulu untuk Bos periksa; sesudah Bos klik Jalankan, yang sepele
    jalan dan yang berisiko berhenti satu-satu menunggu persetujuan Bos
    atas aksi persisnya. Mandor tidak bisa menyetujui rencananya sendiri.</p>
  </section>

  <section class="card" id="loop-panel">
    <label>Status loop &amp; receipt terakhir</label>
    <pre id="loop-status">Belum ada rencana yang dijalankan.</pre>
    <pre id="privacy-status">Mode privasi: memuat status…</pre>
    <pre id="memory-status">Memori lokal: memuat…</pre>
    <pre id="receipt-last">Belum ada receipt.</pre>
    <p class="hint" id="bridge-auth" role="alert"></p>
    <div class="row">
      <button id="follow-repeat" type="button">Ulangi</button>
      <button id="follow-cancel" type="button">Batalkan yang tadi</button>
      <button id="follow-last" type="button">Yang tadi</button>
    </div>
    <p class="hint">Tombol di atas meneruskan <code>ulangi</code>,
    <code>batalkan</code>, dan <code>yang tadi</code> sebagai perintah teks
    biasa ke gerbang yang sama: yang berisiko tetap minta izin, yang
    ambigu atau kedaluwarsa ditanya klarifikasi, tidak ditebak.
    Receipt hanya ringkasan aman — tanpa kunci, tanpa isi layar mentah.</p>
  </section>

  <section class="card" id="approval">
    <label>Persetujuan aksi berisiko</label>
    <pre id="approval-action"></pre>
    <p class="hint" id="approval-expiry"></p>
    <div class="row">
      <button id="approve" type="button">Setujui dan jalankan sekali</button>
      <button id="reject" type="button" class="danger">Batalkan</button>
    </div>
  </section>

  <section class="card">
    <label>Hasil</label>
    <pre id="output" aria-live="polite">Siap.</pre>
  </section>
</main>
<script nonce="{nonce}">
"use strict";
var tokenInput = document.getElementById('token');
var commandInput = document.getElementById('command');
var output = document.getElementById('output');
var approvalBox = document.getElementById('approval');
var approvalAction = document.getElementById('approval-action');
var approvalExpiry = document.getElementById('approval-expiry');
var pendingHash = null;
var sendTimer = null;
var stopEpoch = 0;
var micLocked = false;
function cancelDelayed() {{
  if (sendTimer !== null) {{ clearTimeout(sendTimer); sendTimer = null; return true; }}
  return false;
}}

if (location.hash.indexOf('#token=') === 0) {{
  try {{ tokenInput.value = decodeURIComponent(location.hash.slice(7)); }} catch (e) {{}}
  history.replaceState(null, '', location.pathname);
}}

function show(text) {{ output.textContent = text; }}

function post(path, payload) {{
  var epoch = stopEpoch;
  return fetch(path, {{
    method: 'POST',
    headers: {{
      'Content-Type': 'application/json',
      'X-Semar-Token': tokenInput.value.trim()
    }},
    body: JSON.stringify(payload)
  }}).then(function (res) {{ return res.json(); }}).then(function (data) {{
    data._epoch = epoch;
    return data;
  }});
}}

function render(data) {{
  // Respons lama dari sebelum Stop/Reset dibuang utuh: tidak
  // memunculkan lagi kotak persetujuan/tombol rencana/suara.
  if (data._epoch !== undefined && data._epoch !== stopEpoch) return;
  var lines = [];
  if (data.transcript) lines.push('Perintah persis: ' + data.transcript);
  if (data.classification) lines.push('Klasifikasi: ' + data.classification);
  if (data.message) lines.push(data.message);
  if (data.error) lines.push('Galat: ' + data.error);
  show(lines.join('\n'));
  if (data.speak) speakAloud(data.speak);
  if (data.pending) {{
    pendingHash = data.pending.hash;
    approvalBox.dataset.hash = data.pending.hash;
    approvalAction.textContent = data.pending.action;
    approvalExpiry.textContent = 'Persetujuan sekali pakai, kedaluwarsa pada unix ' +
      data.pending.expiry_unix + '. Hash: ' + data.pending.hash;
    approvalBox.style.display = 'block';
  }} else if (data.transcript === 'berhenti' ||
      /^(Selesai|Dijalankan|Persetujuan dibatalkan|Tidak ada persetujuan|Ditolak:)/.test(data.message || '')) {{
    pendingHash = null;
    approvalBox.style.display = 'none';
  }}
  // Respons lain (mis. status) tidak menyembunyikan kotak
  // persetujuan yang masih hidup.
  if (data.routing && data.routing.offer_bridge && data.routing.goal) {{
    // Miss teks yang layak Mandor: isi kotak Tujuan saja.
    // Bos tetap klik Minta rencana lalu Jalankan sendiri.
    goalInput.value = data.routing.goal;
  }}
  renderLoopPanel(data);
  if (typeof refreshTray === 'function') refreshTray();
}}

function fail(err) {{ show('Gagal menghubungi SEMAR: ' + err); }}
// Poll notifikasi timer/alarm/pengingat jatuh tempo. Teks masuk
// lewat textContent saja. Poll pertama langsung saat HUD dibuka
// supaya panel otoritatif (termasuk keadaan privasi) tiba
// sebelum Bos menekan mikrofon, bukan menunggu interval.
function pollPanel() {{
  if (!tokenInput.value.trim()) return;
  post('/poll', {{}}).then(function (data) {{
    renderLoopPanel(data);
    if (data.notifications && data.notifications.length) {{
      show(data.notifications.join('\n'));
      speakAloud('Pengingat jatuh tempo, Bos. Rinciannya di layar.');
    }}
  }}).catch(function () {{}});
}}
setInterval(pollPanel, 15000);
pollPanel();

document.getElementById('send').addEventListener('click', function () {{
  cancelDelayed();
  post('/command', {{ command: commandInput.value }}).then(render).catch(fail);
}});
commandInput.addEventListener('keydown', function (ev) {{
  if (ev.key === 'Enter') document.getElementById('send').click();
}});
var goalInput = document.getElementById('goal');
var runMandorButton = document.getElementById('run-mandor');
var planId = null;
document.getElementById('ask-mandor').addEventListener('click', function () {{
  cancelDelayed();
  planId = null;
  runMandorButton.style.display = 'none';
  show('Mandor menyusun rencana…');
  post('/mandor', {{ goal: goalInput.value }}).then(function (data) {{
    if (data._epoch !== stopEpoch) return;
    render(data);
    if (data.plan_id) {{
      planId = data.plan_id;
      runMandorButton.style.display = '';
    }}
  }}).catch(fail);
}});
runMandorButton.addEventListener('click', function () {{
  if (!planId) return;
  var id = planId;
  planId = null;
  runMandorButton.style.display = 'none';
  post('/mandor/run', {{ plan_id: id }}).then(render).catch(fail);
}});
goalInput.addEventListener('keydown', function (ev) {{
  if (ev.key === 'Enter') document.getElementById('ask-mandor').click();
}});
// ---- Panel loop & receipt: semua teks dinamis masuk
// lewat textContent, tidak pernah sebagai HTML, jadi judul
// jendela/nama elemen berisi markup tampil sebagai teks biasa.
var loopStatusEl = document.getElementById('loop-status');
var privacyStatusEl = document.getElementById('privacy-status');
var privacyOn = true; // restriktif sampai panel otoritatif tiba
var receiptEl = document.getElementById('receipt-last');
var memoryStatusEl = document.getElementById('memory-status');
var bridgeAuthEl = document.getElementById('bridge-auth');
function renderLoopPanel(data) {{
  if (!data || !data.loop_status) return;
  var loop = data.loop_status;
  var lines = [];
  if (loop.step_total > 0) {{
    lines.push('Langkah ' + loop.step_current + ' dari ' + loop.step_total);
  }} else {{
    lines.push('Belum ada rencana yang dijalankan.');
  }}
  lines.push('Status: ' + loop.status);
  lines.push('Verifikasi: ' + loop.verification);
  if (loop.stop_reason) lines.push('Berhenti: ' + loop.stop_reason);
  loopStatusEl.textContent = lines.join('\n');
  if (data.privacy) {{
    privacyOn = !!data.privacy.on;
    // Mode privasi nyala: suara cloud yang sedang jalan berhenti,
    // audio tidak terus dikirim ke layanan browser. Konfirmasi
    // cloud yang sedang tampil gugur dan TTS jarak jauh yang
    // sedang bicara dibatalkan (teksnya tidak terus terkirim).
    if (privacyOn) {{
      micBtn.onclick = null;
      if (speakingRemote && 'speechSynthesis' in window) {{
        window.speechSynthesis.cancel(); speakGen++; speaking = false; speakingRemote = false;
      }}
      if (!localMode && listening) stopListening();
    }}
    privacyStatusEl.textContent = data.privacy.on
      ? 'Mode privasi: NYALA — nol egress bridge; perintah lokal tetap jalan.'
      : 'Mode privasi: mati.';
    if (data.token_usage) {{
      privacyStatusEl.textContent += '\n' + data.token_usage;
    }}
  }}
  if (data.memory) {{ memoryStatusEl.textContent = data.memory; }}
  receiptEl.textContent = data.receipt ? data.receipt : 'Belum ada receipt.';
  if (data.bridge_auth && data.bridge_auth.rejected) {{
    bridgeAuthEl.textContent = 'Bridge Mandor menolak kunci penghubung: ' +
      'kunci tidak cocok. SEMAR berhenti mencoba ke bridge; ' +
      'perintah lokal tetap jalan.';
  }} else {{
    bridgeAuthEl.textContent = '';
  }}
}}
// Follow-up diteruskan sebagai perintah teks biasa; gerbang
// engine yang menilai (izin/ambigu/kedaluwarsa), bukan tombol ini.
function sendFollowUp(text) {{
  cancelDelayed();
  post('/command', {{ command: text }}).then(render).catch(fail);
}}
document.getElementById('follow-repeat').addEventListener('click', function () {{
  sendFollowUp('ulangi');
}});
document.getElementById('follow-cancel').addEventListener('click', function () {{
  sendFollowUp('batalkan');
}});
document.getElementById('follow-last').addEventListener('click', function () {{
  sendFollowUp('yang tadi');
}});
// ---- Akhir panel loop

document.getElementById('approve').addEventListener('click', function () {{
  if (!pendingHash || sendTimer !== null) return;
  var hash = pendingHash;
  function send() {{ post('/approve', {{ hash: hash }}).then(render).catch(fail); }}
  // Ketik/tekan/klik: beri waktu pindah dari HUD ke jendela tujuan.
  if (/^(ketik |tekan |klik |aktifkan tombol |tangkap layar )/.test(approvalAction.textContent)) {{
    show('Pindah ke jendela tujuan. Dijalankan dalam 5 detik. Batalkan dengan tombol Batalkan.');
    cancelDelayed();
    sendTimer = setTimeout(function () {{ sendTimer = null; send(); }}, 5000);
  }} else {{
    send();
  }}
}});
document.getElementById('reject').addEventListener('click', function () {{
  cancelDelayed();
  var hash = pendingHash || approvalBox.dataset.hash;
  if (!hash) return;
  post('/reject', {{ hash: hash }}).then(render).catch(fail);
}});
document.getElementById('stop').addEventListener('click', function () {{
  cancelDelayed();
  micLocked = true;
  enrollSamples = null;
  planId = null;
  runMandorButton.style.display = 'none';
  pendingHash = null;
  approvalBox.style.display = 'none';
  voiceWanted = false;
  micBtn.onclick = null;
  if ('speechSynthesis' in window) window.speechSynthesis.cancel();
  speakGen++;
  speaking = false;
  stopEpoch++;
  if (recognition) {{ try {{ recognition.abort(); }} catch (e) {{}} }}
  pttHeld = false; pttWanted = false;
  if (typeof stopListening === 'function') stopListening();
  setVisual('berhenti');
  post('/stop', {{}}).then(render).catch(fail);
}});
document.getElementById('reset').addEventListener('click', function () {{
  cancelDelayed();
  micLocked = false;
  enrollSamples = null;
  planId = null;
  runMandorButton.style.display = 'none';
  pendingHash = null;
  approvalBox.style.display = 'none';
  micBtn.onclick = null;
  stopEpoch++;
  setVisual('idle');
  post('/reset', {{}}).then(render).catch(fail);
}});

// ---- Suara: Bos memerintah, SEMAR menjawab. Suara Bos mutlak:
// aksi berisiko yang diucapkan langsung jalan.
var micBtn = document.getElementById('mic');
var pttBtn = document.getElementById('ptt');
var gunungan = document.getElementById('gunungan');
var visualState = document.getElementById('visual-state');
var pttHeld = false;
var pttWanted = false;
var pttDownAt = 0;
var pttUpAt = 0;
var voiceWanted = false;

// Keadaan visual wayang: idle (diam), dengar (mendengar),
// berhenti (berhenti darurat). Gunungan menyala saat mendengar
// dan memucat merah saat berhenti.
function setVisual(state) {{
  gunungan.className.baseVal = state;
  document.title = state === 'dengar' ? 'SEMAR ● Mendengar' :
    state === 'berhenti' ? 'SEMAR ■ Berhenti' : 'SEMAR';
  refreshTray();
  visualState.textContent =
    state === 'dengar' ? 'Semar mendengar…' :
    state === 'berhenti' ? 'Semar berhenti darurat. Tekan Reset untuk aktif lagi.' :
    'Semar diam, siap mendengar.';
}}
var hushBtn = document.getElementById('hush');
var speakToggle = document.getElementById('speak-toggle');
var wakeToggle = document.getElementById('wake-toggle');
var voiceStatus = document.getElementById('voice-status');
var voicePrivacy = document.getElementById('voice-privacy');
var RecognitionCtor = window.SpeechRecognition || window.webkitSpeechRecognition;
var recognition = null;
var listening = false;
var wakeMode = false;
var cloudConfirmed = false;
var localMode = false;
var speaking = false;
var speakingRemote = false;
var speakGen = 0;
var listenTimer = null;

function setVoiceStatus(text) {{ voiceStatus.textContent = text; }}

function pickIndonesianVoice() {{
  if (!('speechSynthesis' in window)) return null;
  var voices = window.speechSynthesis.getVoices();
  var idVoices = voices.filter(function (v) {{
    return v.lang && v.lang.toLowerCase().indexOf('id') === 0;
  }});
  for (var i = 0; i < idVoices.length; i++) {{
    if (idVoices[i].localService) return idVoices[i];
  }}
  // Mode privasi nyala: hanya suara lokal; suara jarak jauh
  // browser bisa mengirim teks ke layanan vendor.
  if (privacyOn) return null;
  return idVoices[0] || null;
}}

function speakAloud(text) {{
  if (!speakToggle.checked || !text || !('speechSynthesis' in window)) return;
  // cancel() memicu onerror ucapan LAMA belakangan; tanpa nomor
  // generasi callback itu mematikan speaking dan membuka mikrofon
  // saat SEMAR masih bicara, sehingga gemanya bisa terdengar
  // sebagai perintah/persetujuan.
  var gen = ++speakGen;
  window.speechSynthesis.cancel();
  var chunks = (text.match(/[^.!?]+[.!?]?/g) || [text]).filter(function (c) {{ return c.trim(); }});
  if (!chunks.length) {{
    speaking = false;
    if (wakeMode) startListening(true);
    return;
  }}
  var voice = pickIndonesianVoice();
  // Privasi nyala tanpa suara lokal: jangan bicara dengan
  // suara bawaan browser yang bisa jadi layanan jarak jauh.
  if (privacyOn && !voice) return;
  speakingRemote = !voice || !voice.localService;
  speaking = true;
  if (recognition && listening) {{ try {{ recognition.stop(); }} catch (e) {{}} }}
  var done = 0;
  chunks.forEach(function (chunk) {{
    var trimmed = chunk.trim();
    if (!trimmed) return;
    var utter = new SpeechSynthesisUtterance(trimmed.slice(0, 180));
    utter.lang = 'id-ID';
    utter.rate = 0.98;
    utter.pitch = 0.9;
    if (voice) utter.voice = voice;
    utter.onend = utter.onerror = function () {{
      if (gen !== speakGen) return;
      done++;
      if (done >= chunks.length) {{
        speaking = false;
        if (wakeMode) startListening(true);
      }}
    }};
    window.speechSynthesis.speak(utter);
  }});
}}
if ('speechSynthesis' in window) {{
  window.speechSynthesis.onvoiceschanged = function () {{ pickIndonesianVoice(); }};
}}
hushBtn.addEventListener('click', function () {{
  if ('speechSynthesis' in window) window.speechSynthesis.cancel();
  speaking = false;
  setVoiceStatus('Suara SEMAR didiamkan.');
}});

function voiceErrorText(code) {{
  if (code === 'not-allowed' || code === 'service-not-allowed')
    return 'Mikrofon diblokir browser. Izinkan mikrofon untuk 127.0.0.1 ini, lalu coba lagi.';
  if (code === 'audio-capture') return 'Tidak ada mikrofon yang terdeteksi.';
  if (code === 'network')
    return 'Pengenalan suara cloud butuh internet dan sedang tidak terjangkau. Perintah teks tetap jalan.';
  if (code === 'no-speech') return 'Tidak terdengar perintah. Klik Bicara lalu ucapkan perintahnya.';
  if (code === 'language-not-supported')
    return 'Bahasa Indonesia tidak didukung pengenalan suara browser ini. Coba Chrome/Edge terbaru.';
  return 'Pengenalan suara gagal (' + code + '). Perintah teks tetap jalan.';
}}

// Ciri suara: pita spektral kasar dari WebAudio, hanya selama
// mikrofon aktif. Yang dikirim vektor 16 angka, bukan audio.
var featCtx = null, featAnalyser = null, featStream = null, featTimer = null;
var featRing = [], featGen = 0, featPending = false;
var enrollSamples = null;
var wakeArmedUntil = 0;
function startFeatures() {{
  if (featTimer || featPending || !navigator.mediaDevices || !navigator.mediaDevices.getUserMedia) return;
  featPending = true;
  var gen = ++featGen;
  featRing = [];
  navigator.mediaDevices.getUserMedia({{ audio: {{
    echoCancellation: false, noiseSuppression: false, autoGainControl: false
  }} }}).then(function (stream) {{
    // Stop/lepas tombol sebelum izin keluar: jangan biarkan mik terbuka.
    if (gen !== featGen) {{ stream.getTracks().forEach(function (t) {{ t.stop(); }}); return; }}
    featPending = false;
    featStream = stream;
    featCtx = new (window.AudioContext || window.webkitAudioContext)();
    var src = featCtx.createMediaStreamSource(stream);
    featAnalyser = featCtx.createAnalyser();
    featAnalyser.fftSize = 2048;
    src.connect(featAnalyser);
    var bins = new Float32Array(featAnalyser.frequencyBinCount);
    featTimer = setInterval(function () {{
      if (!featAnalyser) return;
      featAnalyser.getFloatFrequencyData(bins);
      var sr = featCtx.sampleRate, total = 0, frame = [];
      for (var b = 0; b < 16; b++) {{
        var lo = 80 * Math.pow(100, b / 16), hi = 80 * Math.pow(100, (b + 1) / 16);
        var i0 = Math.max(1, Math.floor(lo * featAnalyser.fftSize / sr));
        var i1 = Math.min(bins.length - 1, Math.ceil(hi * featAnalyser.fftSize / sr));
        var sum = 0, n = 0;
        for (var i = i0; i <= i1; i++) {{ sum += Math.pow(10, bins[i] / 20); n++; }}
        var v = n ? sum / n : 0;
        frame.push(v); total += v;
      }}
      var now = Date.now();
      if (total > 0.001) featRing.push({{ t: now, v: frame }});
      while (featRing.length && now - featRing[0].t > 2000) featRing.shift();
    }}, 50);
  }}).catch(function () {{
    /* tanpa ciri: server menolak bila profil ada */
    if (gen === featGen) featPending = false;
  }});
}}
function takeFeatures() {{
  var ring = featRing;
  featRing = [];
  if (ring.length < 3 || Date.now() - ring[ring.length - 1].t > 2000) return null;
  var sum = new Array(16).fill(0);
  ring.forEach(function (f) {{ for (var b = 0; b < 16; b++) sum[b] += f.v[b]; }});
  return sum.map(function (v) {{ return Math.log(1 + v / ring.length * 1000); }});
}}
function stopFeatures() {{
  featGen++;
  featPending = false;
  if (featTimer) {{ clearInterval(featTimer); featTimer = null; }}
  if (featStream) {{ featStream.getTracks().forEach(function (t) {{ t.stop(); }}); featStream = null; }}
  if (featCtx) {{ featCtx.close().catch(function () {{}}); featCtx = null; }}
  featAnalyser = null;
}}
function refreshTray() {{
  var el = document.getElementById('tray-status');
  if (!el || !tokenInput.value) return;
  post('/tray', {{ listening: !!listening }}).then(function (d) {{
    el.textContent = d.message || '';
  }}).catch(function () {{}});
}}
// Sama dengan server: kata sopan di depan tidak menghalangi berhenti.
function isUrgent(text) {{
  var polite = ['tolong','ayo','cepat','eh','hei','hey','hai','woi','sudah','udah','please','semar'];
  var words = text.toLowerCase().split(/[ ,.!?]+/).filter(function (w) {{
    return w && polite.indexOf(w) < 0;
  }});
  return words[0] === 'berhenti' || words[0] === 'stop' || words[0] === 'setop';
}}
function sendVoiceCommand(transcript) {{
  cancelDelayed();
  commandInput.value = transcript;
  var features = takeFeatures();
  if (enrollSamples !== null && !isUrgent(transcript)) {{
    if (!/semar/i.test(transcript) || !/bos/i.test(transcript)) {{
      setVoiceStatus('Untuk daftar sidik suara ucapkan persis: "Semar, ini Bos".');
      return;
    }}
    if (features) enrollSamples.push(features);
    if (enrollSamples.length >= 3) {{
      var samples = enrollSamples; enrollSamples = null;
      post('/voiceprint/enroll', {{ samples: samples }}).then(render).catch(fail);
      setVoiceStatus('Contoh suara terkirim, mendaftarkan sidik suara Bos.');
    }} else {{
      setVoiceStatus('Contoh ' + enrollSamples.length + ' dari 3. Ucapkan lagi: "Semar, ini Bos".');
    }}
    return;
  }}
  setVoiceStatus('Terdengar: "' + transcript + '" — dikirim ke SEMAR.');
  var payload = {{ command: transcript, source: 'voice' }};
  if (features) payload.features = features;
  post('/command', payload).then(render).catch(fail);
}}

function buildRecognition() {{
  var rec = new RecognitionCtor();
  rec.lang = 'id-ID';
  rec.interimResults = true;
  rec.continuous = wakeMode;
  rec.maxAlternatives = 1;
  if (localMode && 'processLocally' in rec) rec.processLocally = true;
  var born = stopEpoch;
  rec.onresult = function (ev) {{
    if (born !== stopEpoch) return; // hasil sesudah Stop dibuang
    if (rec._semarDiscard) {{ takeFeatures(); return; }}
    var interim = '';
    for (var i = ev.resultIndex; i < ev.results.length; i++) {{
      var result = ev.results[i];
      var text = result[0].transcript.trim();
      // Saat SEMAR bicara hanya "berhenti" yang lolos (bukan gemanya sendiri).
      if (speaking && !(result.isFinal && isUrgent(text) && !/^berhenti darurat aktif/i.test(text))) {{
        takeFeatures();
        continue;
      }}
      if (result.isFinal) {{
        // Transkrip yang tiba <50 ms sesudah tombol tahan ditekan
        // bukan ucapan yang dimulai sesudah tekanan itu (gema/antre);
        // buang, jangan kirim sebagai perintah/persetujuan.
        if (pttHeld && Date.now() - pttDownAt < 50) {{ takeFeatures(); continue; }}
        // Berhenti darurat tidak butuh panggilan "Semar".
        var urgent = isUrgent(text);
        var wakeOnly = /^(hei |hai |halo |hey |ok |oke )?semar[.!?]?$/i.test(text);
        if (wakeMode && wakeOnly) {{
          wakeArmedUntil = Date.now() + 8000;
          takeFeatures();
          setVoiceStatus('Ya, Bos. Ucapkan perintahnya (8 detik).');
          continue;
        }}
        if (wakeMode && !urgent && Date.now() > wakeArmedUntil &&
            !/^(hei |hai |halo |hey |ok |oke )?semar\b/i.test(text)) {{
          takeFeatures(); // ucapan diabaikan tidak boleh menempel ke berikutnya
          setVoiceStatus('Mendengarkan… panggil "Semar, …" untuk memerintah.');
          continue;
        }}
        wakeArmedUntil = 0;
        sendVoiceCommand(text);
      }} else {{
        interim += text;
      }}
    }}
    if (interim) {{
      setVoiceStatus('Mendengar: "' + interim + '"');
    }}
  }};
  rec.onerror = function (ev) {{
    if (ev.error === 'aborted') return;
    setVoiceStatus(voiceErrorText(ev.error));
    if (ev.error === 'not-allowed' || ev.error === 'audio-capture') {{
      wakeMode = false;
      wakeToggle.checked = false;
    }}
  }};
  rec.onend = function () {{
    listening = false;
    if (recognition === rec && listenTimer !== null) {{
      clearTimeout(listenTimer); listenTimer = null;
    }}
    if (!wakeMode) setVisual('idle');
    if (!wakeMode && !pttHeld && recognition === rec) stopFeatures();
    micBtn.classList.remove('listening');
    micBtn.textContent = 'Bicara ke SEMAR';
    if (wakeMode && !speaking) {{
      setTimeout(function () {{
        if (wakeMode && !speaking) startListening(true);
      }}, 400);
    }}
  }};
  return rec;
}}

function startListening(fromWake) {{
  if (micLocked) {{ setVoiceStatus('Berhenti darurat aktif. Tekan Reset dulu.'); return; }}
  // Cek ulang tepat sebelum mikrofon dibuka: jalur restart
  // wake/TTS tidak boleh membuka suara cloud sesudah privasi
  // menyala, walau prepareVoice tadi lolos.
  if (privacyOn && !localMode) {{
    wakeMode = false;
    wakeToggle.checked = false;
    voiceWanted = false;
    setVoiceStatus('Mode privasi nyala dan suara lokal tidak tersedia. Pakai perintah teks, Bos.');
    return;
  }}
  if (!RecognitionCtor) return;
  if (listening) return;
  // Jalur dengar-terus tidak pernah membuka mikrofon saat SEMAR
  // bicara; selesai bicara yang membukanya lagi. Tombol manual
  // (mik/tahan-untuk-bicara) adalah kehendak Bos: ucapan dibatalkan.
  if (fromWake && speaking) return;
  if (!fromWake && 'speechSynthesis' in window) {{
    speakGen++;
    window.speechSynthesis.cancel();
    speaking = false;
  }}
  recognition = buildRecognition();
  var rec = recognition;
  try {{
    recognition.start();
    startFeatures();
    listening = true;
    if (listenTimer !== null) {{ clearTimeout(listenTimer); listenTimer = null; }}
    // Sesi dengar biasa (tombol mik / tahan-untuk-bicara) mati
    // sendiri sesudah 30 detik supaya mikrofon tidak terbuka lupa.
    // Mode dengar-terus dikecualikan secara eksplisit.
    if (!wakeMode) {{
      listenTimer = setTimeout(function () {{
        listenTimer = null;
        if (recognition === rec && listening && !wakeMode) {{
          stopListening();
          setVoiceStatus('Mikrofon berhenti sendiri sesudah 30 detik.');
        }}
      }}, 30000);
    }}
    setVisual('dengar');
    micBtn.classList.add('listening');
    micBtn.textContent = wakeMode ? 'Mendengarkan… (klik untuk berhenti)' : 'Mendengar… klik untuk berhenti';
    setVoiceStatus(wakeMode
      ? 'Mendengarkan terus. Ucapkan "Semar, status" atau perintah lain.'
      : 'Mendengar… ucapkan perintahnya, Bos.');
  }} catch (e) {{
    setVoiceStatus('Mikrofon belum bisa dimulai: ' + e);
  }}
}}

function stopListening() {{
  if (listenTimer !== null) {{ clearTimeout(listenTimer); listenTimer = null; }}
  micBtn.onclick = null;
  enrollSamples = null;
  stopFeatures();
  voiceWanted = false;
  pttHeld = false;
  pttBtn.classList.remove('listening');
  setVisual('idle');
  wakeMode = false;
  wakeToggle.checked = false;
  if (recognition && listening) {{
    // Sesi yang dibatalkan diabort, bukan distop: stop() masih
    // boleh mengantar transkrip final yang harus dibuang.
    try {{
      if (recognition._semarDiscard) recognition.abort();
      else recognition.stop();
    }} catch (e) {{}}
  }}
  listening = false;
  micBtn.classList.remove('listening');
  micBtn.textContent = 'Bicara ke SEMAR';
  setVoiceStatus('Mikrofon berhenti.');
}}

// Coba mode lokal (on-device) dulu; mode cloud tidak pernah diam-diam.
function prepareVoice(callback) {{
  var born = stopEpoch;
  var run = callback;
  var guarded = function () {{
    // Berhenti darurat / toggle mati selama persiapan async:
    // mikrofon tidak boleh terbuka sesudahnya.
    if (born !== stopEpoch || !voiceWanted) return;
    run();
  }};
  callback = guarded;
  if (localMode || (cloudConfirmed && !privacyOn)) {{ callback(); return; }}
  var standard = window.SpeechRecognition;
  if (standard && standard.available) {{
    standard.available({{ langs: ['id-ID'], processLocally: true }}).then(function (state) {{
      if (state === 'available') {{
        localMode = true;
        voicePrivacy.textContent = 'Mode suara lokal aktif: audio diproses di perangkat ini.';
        callback();
      }} else if (state === 'downloadable' || state === 'downloading') {{
        setVoiceStatus('Mengunduh paket bahasa Indonesia untuk mode suara lokal…');
        standard.install({{ langs: ['id-ID'], processLocally: true }}).then(function (ok) {{
          if (ok) {{
            localMode = true;
            voicePrivacy.textContent = 'Mode suara lokal aktif: audio diproses di perangkat ini.';
            callback();
          }} else {{
            askCloud(callback);
          }}
        }}).catch(function () {{ askCloud(callback); }});
      }} else {{
        askCloud(callback);
      }}
    }}).catch(function () {{ askCloud(callback); }});
  }} else {{
    askCloud(callback);
  }}
}}

function askCloud(callback) {{
  if (micLocked) return;
  if (privacyOn) {{
    // Mode privasi lokal nyala: nol egress, termasuk audio ke
    // layanan pengenalan suara browser. Suara lokal saja.
    voicePrivacy.textContent = 'Mode privasi lokal NYALA: suara cloud dimatikan; hanya pengenalan suara lokal di perangkat ini.';
    setVoiceStatus('Mode privasi nyala dan suara lokal tidak tersedia. Pakai perintah teks, Bos.');
    voiceWanted = false;
    return;
  }}
  if (cloudConfirmed) {{ callback(); return; }}
  var born = stopEpoch;
  voicePrivacy.textContent = 'Mode lokal tidak tersedia di browser ini. Mode cloud mengirim audio ke layanan browser (Google di Chrome, Microsoft di Edge). Klik tombol bicara sekali lagi bila setuju.';
  setVoiceStatus('Klik "Bicara ke SEMAR" sekali lagi untuk memakai mode cloud, atau tetap pakai perintah teks.');
  micBtn.onclick = function () {{
    if (born !== stopEpoch || micLocked || !voiceWanted) {{ micBtn.onclick = null; return; }}
    // Privasi bisa menyala sesudah tombol konfirmasi tampil:
    // klik konfirmasi lama tidak membuka suara cloud.
    if (privacyOn) {{
      micBtn.onclick = null;
      voiceWanted = false;
      voicePrivacy.textContent = 'Mode privasi lokal NYALA: suara cloud dimatikan; hanya pengenalan suara lokal di perangkat ini.';
      setVoiceStatus('Mode privasi nyala dan suara lokal tidak tersedia. Pakai perintah teks, Bos.');
      return;
    }}
    cloudConfirmed = true;
    micBtn.onclick = null;
    voicePrivacy.textContent = 'Mode cloud aktif: audio dikirim ke layanan pengenalan suara browser.';
    callback();
  }};
}}

document.getElementById('enroll-clear').addEventListener('click', function () {{
  enrollSamples = null;
  post('/voiceprint/clear', {{}}).then(render).catch(fail);
}});
if (!RecognitionCtor) {{
  document.getElementById('enroll').disabled = true;
  micBtn.disabled = true;
  pttBtn.disabled = true;
  wakeToggle.disabled = true;
  setVoiceStatus('Browser ini tidak mendukung pengenalan suara. Buka HUD ini di Chrome atau Edge terbaru untuk bicara ke SEMAR; perintah teks tetap jalan.');
}} else {{
  document.getElementById('enroll').addEventListener('click', function () {{
  if (micLocked) {{ setVoiceStatus('Berhenti darurat aktif. Tekan Reset dulu.'); return; }}
  enrollSamples = [];
  setVoiceStatus('Daftarkan suara: ucapkan "Semar, ini Bos" tiga kali.');
  if (!listening) micBtn.click();
}});
micBtn.addEventListener('click', function () {{
    if (micBtn.onclick) return; // klik konfirmasi cloud ditangani askCloud
    if (listening) {{ stopListening(); return; }}
    voiceWanted = true;
    prepareVoice(function () {{ startListening(false); }});
  }});
  // Tahan-untuk-bicara: tekan mulai mendengar, lepas berhenti.
  // Debounce sederhana: lepas <50 ms sesudah tekan diabaikan
  // sebagai pantulan, tekan ulang <150 ms sesudah lepas juga.
  pttBtn.addEventListener('pointerdown', function (ev) {{
    ev.preventDefault();
    var now = Date.now();
    if (now - pttUpAt < 150) return;
    pttDownAt = now;
    pttHeld = true;
    pttWanted = true;
    voiceWanted = true;
    pttBtn.classList.add('listening');
    prepareVoice(function () {{
      if (pttWanted) startListening(false);
    }});
  }});
  function pttRelease() {{
    if (!pttHeld) return;
    // Ketukan <50 ms: tandai sesi dibuang lalu abort, supaya
    // transkrip yang sudah antre tidak terkirim sesudah lepas.
    if (Date.now() - pttDownAt < 50 && recognition) {{
      recognition._semarDiscard = true;
      if (listening) {{ try {{ recognition.abort(); }} catch (e) {{}} }}
    }}
    pttHeld = false;
    pttWanted = false;
    voiceWanted = false;
    pttUpAt = Date.now();
    pttBtn.classList.remove('listening');
    if (listening && !wakeMode) stopListening();
    else setVisual('idle');
  }}
  window.addEventListener('blur', pttRelease);
  document.addEventListener('visibilitychange', function () {{
    if (document.hidden) pttRelease();
  }});
  pttBtn.addEventListener('pointerup', pttRelease);
  pttBtn.addEventListener('pointerleave', pttRelease);
  pttBtn.addEventListener('pointercancel', pttRelease);
  wakeToggle.addEventListener('change', function () {{
    if (wakeToggle.checked) {{
      wakeMode = true;
      voiceWanted = true;
      prepareVoice(function () {{ if (wakeMode) startListening(true); }});
    }} else {{
      stopListening();
    }}
  }});
}}
</script>
</body>
</html>
"##
    )
}

#[cfg(test)]
mod loop_panel_tests {
    use super::*;

    #[test]
    fn penolakan_kunci_jujur_tanpa_nilai_kunci() {
        let synthetic = format!("semar_mandor_{}", "ab".repeat(32));
        let reason = format!("kunci tidak cocok untuk {synthetic}");
        assert!(is_bridge_auth_rejection(&reason));
        let safe = safe_bridge_reason(&reason);
        assert!(safe.contains("kunci tidak cocok"), "{safe}");
        assert!(safe.contains("perintah lokal tetap jalan"), "{safe}");
        assert!(!safe.contains(&synthetic), "{safe}");
        // Alasan lain yang membocorkan awalan kunci ikut digenerikkan.
        let leaked = safe_bridge_reason(&format!("bridge error {synthetic}"));
        assert!(!leaked.contains(&synthetic), "{leaked}");
    }

    #[test]
    fn panel_json_terescape_dan_tanpa_rahasia() {
        let panel = LoopPanel {
            step_current: 2,
            step_total: 3,
            status: "berhenti".to_string(),
            verification: "gagal".to_string(),
            stop_reason: "dialog \"aneh\" muncul".to_string(),
            receipt: "Receipt terakhir — langkah 2 dari 3".to_string(),
            bridge_auth_rejected: true,
            privacy_on: true,
            privacy_epoch: 3,
            token_usage: "Pemakaian token (estimasi): 10".to_string(),
            memory_summary: "Memori lokal: 0 entri.".to_string(),
        };
        let json = with_panel("{\"message\":\"x\"}".to_string(), &panel);
        assert!(json.contains("\"loop_status\""), "{json}");
        assert!(json.contains("\\\"aneh\\\""), "{json}");
        assert!(
            json.contains("\"bridge_auth\":{\"rejected\":true"),
            "{json}"
        );
        assert!(json.contains("kunci tidak cocok"), "{json}");
        assert!(
            json.contains("\"privacy\":{\"on\":true,\"epoch\":3}"),
            "{json}"
        );
        assert!(json.contains("\"token_usage\""), "{json}");
        assert!(json.ends_with('}'), "{json}");
    }
}
