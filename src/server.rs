//! HUD lokal: server HTTP kecil di atas `std::net::TcpListener`.
//! Bind hanya 127.0.0.1 port acak, token sesi acak wajib untuk POST,
//! Host harus persis, Origin (bila ada) harus cocok.
//!
//! Keputusan pemilik: tidak ada izin apa pun di HUD — tidak ada
//! panel persetujuan, klik setujui, atau pratinjau rencana yang
//! menunggu. Token HUD adalah kendali penuh: siapa pun yang
//! memegangnya bisa memerintah apa pun. Jangan bagikan token.

use std::io::{Read, Write};
use std::net::{TcpListener, TcpStream};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use crate::avatar_data::{avatar_asset, avatar_font};
use crate::engine::Engine;
use crate::engine::LoopCarry;
use crate::mandor::{
    execute_plan_replan, fetch_plan_routed, plan_display, HttpPlanner, MandorConfig,
    MandorReplanHook, Plan, Planner,
};
use crate::otak::{
    test_connection_abortable, CurlTransport, OtakConfig, OtakPlanner, OtakStore, Provider,
};
use crate::routing::ModelTier;
use crate::sha256::{constant_time_eq, random_hex};
use crate::voice::{is_urgent_voice, spoken_summary, voice_cooldown_key, CommandSource};

const MAX_HEADER_BYTES: usize = 16 * 1024;
const MAX_BODY_BYTES: usize = 16 * 1024;

/// Ember token sederhana per rute untuk pemegang token sesi:
/// banjir perintah tidak boleh membakar CPU/disk atau menggeser
/// audit, tetapi berhenti darurat tidak ikut tercekik banjir.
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
}

impl Default for RateLimits {
    fn default() -> Self {
        RateLimits {
            // 120/menit, burst 30.
            command: TokenBucket::new(30.0, 120.0),
            // Tujuan guru kepintaran 20/menit, burst 10.
            mandor: TokenBucket::new(10.0, 20.0),
        }
    }
}

#[derive(Default)]
struct MandorState {
    rate_limits: RateLimits,
    /// Generasi keadaan: naik tiap stop/reset. Hasil operasi lama
    /// dari sebelum stop tidak menimpa panel sesudah reset.
    generation: u64,
    /// Nomor urut operasi: hasil lama tidak menimpa yang lebih baru.
    seq: u64,
    panel_seq: u64,
    /// Transkrip suara terakhir + waktu + id reservasi: cooldown
    /// anti-dobel 600 ms.
    last_voice: Option<(String, Instant, u64)>,
    voice_seq: u64,
    /// Tugas yang sedang berjalan (kunci ternormalisasi):
    /// perintah/tujuan yang sama persis tidak dijalankan dobel
    /// saat Bos mengulang karena panel terasa lambat.
    active_tasks: std::collections::HashSet<String>,
    /// Panel status loop + receipt terakhir untuk HUD. Isinya hanya
    /// ringkasan aman: tanpa nilai kunci, tanpa isi layar/berkas
    /// mentah (receipt disaring `receipt::sanitize_text`).
    panel: LoopPanel,
    /// Pilar 5: daemon peristiwa + mesin anggaran/persiapan.
    daemon: Option<crate::daemon::DaemonHandle>,
    daemon_rx: Option<std::sync::mpsc::Receiver<crate::daemon::PeristiwaDaemon>>,
    mesin_daemon: crate::daemon::MesinDaemon,
    /// Pilar 6: manifest kapabilitas tersimpan sesi ini.
    manifest: Vec<crate::kapabilitas::ManifestKapabilitas>,
    /// Pilar 6: remote companion LAN/Tailscale berjalan.
    companion: Option<crate::kapabilitas::CompanionHandle>,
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
    /// belum_ada | berhenti | selesai
    status: String,
    /// belum_dijalankan | lulus | gagal | tidak_terverifikasi
    verification: String,
    /// Fase kerja streaming: berpikir | bertindak |
    /// verifikasi | selesai. Teks status saja; wajah avatar
    /// tidak diubah fase ini.
    fase: String,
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
    /// Ringkasan gelombang besar + saran proaktif tampilan-saja.
    wave_summary: String,
}

/// Penjaga tugas aktif: terdaftar saat dibuat, terhapus saat
/// drop di semua jalur keluar handler.
struct ActiveTaskGuard<'a> {
    state: &'a Mutex<MandorState>,
    key: String,
}

impl Drop for ActiveTaskGuard<'_> {
    fn drop(&mut self) {
        self.state
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .active_tasks
            .remove(&self.key);
    }
}

fn try_register_active<'a>(
    state: &'a Mutex<MandorState>,
    route: &str,
    text: &str,
) -> Option<ActiveTaskGuard<'a>> {
    let normalized = text
        .to_ascii_lowercase()
        .split_whitespace()
        .collect::<Vec<_>>()
        .join(" ");
    let key = format!("{route}:{normalized}");
    let mut guard = state.lock().unwrap_or_else(|e| e.into_inner());
    if !guard.active_tasks.insert(key.clone()) {
        return None;
    }
    drop(guard);
    Some(ActiveTaskGuard { state, key })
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
    panel.wave_summary = engine.wave_panel_summary();
    panel
}

/// Perbarui fase kerja HUD (streaming lewat /poll).
fn set_fase(mandor_state: &Mutex<MandorState>, fase: crate::pilar::FaseKerja) {
    mandor_state
        .lock()
        .unwrap_or_else(|e| e.into_inner())
        .panel
        .fase = fase.label().to_string();
}

/// Fase kerja HUD saat ini (label mentah panel).
fn fase_sekarang(mandor_state: &Mutex<MandorState>) -> String {
    mandor_state
        .lock()
        .unwrap_or_else(|e| e.into_inner())
        .panel
        .fase
        .clone()
}

/// Rute fase 4 yang mengubah keadaan (menulis skill/watcher,
/// menjalankan ajaran, mengunduh SLM, barge-in yang bisa
/// menghentikan/replan). Rute baca fase 4 (daftar/status/
/// katalog) bukan mutasi. Mutasi dibekukan Berhenti Darurat
/// dan wajib masuk batas laju, sama seperti rute mutasi lain.
fn fase4_mutasi(path: &str) -> bool {
    matches!(
        path,
        "/ajari/mulai"
            | "/ajari/catat"
            | "/ajari/selesai"
            | "/ajari/putar"
            | "/ajari/hapus"
            | "/watcher/tambah"
            | "/watcher/hapus"
            | "/slm/unduh"
            | "/barge"
    )
}

/// Ember batas laju rute fase 4: unduhan SLM dan putar ajaran
/// (kerja berat/eksekusi) memakai ember mandor yang lebih
/// ketat, mutasi lain ember perintah, eval ringkas (hitung
/// berat) ember mandor. Rute baca ringan tidak dibatasi.
fn fase4_rate_route(path: &str) -> Option<&'static str> {
    match path {
        "/slm/unduh" | "/ajari/putar" | "/eval/ringkas" => Some("mandor"),
        _ if fase4_mutasi(path) => Some("command"),
        _ => None,
    }
}

/// Rute pilar 5+6 yang mengubah keadaan. Berhenti daemon/
/// companion adalah saklar keselamatan: tetap boleh saat
/// Berhenti Darurat aktif (mematikan tidak pernah dibekukan),
/// tetapi tetap kena batas laju seperti rute baru lain.
fn pilar56_mutasi(path: &str) -> bool {
    matches!(
        path,
        "/daemon/mulai"
            | "/daemon/persiapan/klik"
            | "/daemon/persiapan/hapus"
            | "/kapabilitas/manifest/simpan"
            | "/companion/mulai"
            | "/companion/pairing"
    )
}

fn pilar56_rute(path: &str) -> bool {
    pilar56_mutasi(path)
        || matches!(
            path,
            "/daemon/berhenti"
                | "/daemon/status"
                | "/daemon/persiapan/daftar"
                | "/kapabilitas/manifest/daftar"
                | "/kapabilitas/cek"
                | "/companion/berhenti"
                | "/companion/status"
                | "/eval/golden"
        )
}

/// Semua rute baru pilar 5+6 kena batas laju: eval golden
/// (hitung) ember mandor, sisanya ember perintah.
fn pilar56_rate_route(path: &str) -> Option<&'static str> {
    match path {
        "/eval/golden" => Some("mandor"),
        _ if pilar56_rute(path) => Some("command"),
        _ => None,
    }
}

/// Kuras peristiwa daemon yang antre ke mesin anggaran/
/// persiapan. Mengembalikan ringkasan yang lolos anggaran
/// interupsi untuk ditampilkan HUD; sisanya jadi kartu diam.
fn kuras_daemon(state: &mut MandorState) -> Vec<String> {
    let mut tampil = Vec::new();
    let mut antre = Vec::new();
    if let Some(rx) = &state.daemon_rx {
        while let Ok(peristiwa) = rx.try_recv() {
            antre.push(peristiwa);
            if antre.len() >= 256 {
                break;
            }
        }
    }
    for peristiwa in antre {
        let hasil = state.mesin_daemon.terima(&peristiwa);
        if hasil.keputusan.mengganggu() {
            tampil.push(peristiwa.ringkasan.clone());
        }
    }
    tampil
}

fn panel_json(panel: &LoopPanel) -> String {
    format!(
        "\"loop_status\":{{\"step_current\":{},\"step_total\":{},\"status\":{},\
         \"verification\":{},\"fase\":{},\"stop_reason\":{}}},\"receipt\":{},\
         \"bridge_auth\":{{\"rejected\":{},\"message\":{}}},\
         \"privacy\":{{\"on\":{},\"epoch\":{}}},\"token_usage\":{},\"memory\":{},\"wave\":{},\"wave_summary\":{}",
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
        escape_json(if panel.fase.is_empty() {
            "selesai"
        } else {
            &panel.fase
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
        escape_json(&panel.wave_summary),
        escape_json(&panel.wave_summary),
    )
}

/// Sisipkan field panel ke objek JSON respons yang sudah jadi.
fn with_panel(json: String, panel: &LoopPanel) -> String {
    match json.strip_suffix('}') {
        Some(head) => format!("{head},{}}}", panel_json(panel)),
        None => json,
    }
}

/// Jawaban jujur lokal bila otak lokal buntu dan guru upgrade
/// kepintaran opsional belum terpasang: usaha lokal disebut,
/// bentuk terdekat ditawarkan, info upgrade satu kalimat di
/// akhir. Bukan pesan pasang kunci sebagai jawaban pertama.
fn pesan_buntu_lokal(goal: &str) -> String {
    // Pertanyaan pengetahuan murni di luar basis dijawab
    // belum-tahu final lokal, bukan diteruskan ke guru.
    if crate::pengetahuan::tampak_pertanyaan(goal) {
        crate::otak_lokal::jawaban_belum_tahu(goal)
    } else {
        crate::otak_lokal::jawaban_buntu(goal)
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
        return "kunci tidak cocok: kunci penghubung bridge lama tidak sama. \
                SEMAR berhenti mencoba ke bridge; perintah lokal tetap jalan."
            .to_string();
    }
    if reason.to_lowercase().contains("semar_muse_")
        || reason.to_lowercase().contains("semar_mandor_")
    {
        return "bridge lama tidak menerima permintaan (kunci/format tidak cocok)".to_string();
    }
    reason.to_string()
}

/// Catat penolakan kunci bridge ke panel HUD (tanpa nilai kunci).
fn record_bridge_auth_rejection(mandor_state: &Mutex<MandorState>) {
    let mut state = mandor_state.lock().unwrap_or_else(|e| e.into_inner());
    state.panel.bridge_auth_rejected = true;
    state.panel.status = "berhenti".to_string();
    state.panel.stop_reason = "kunci penghubung bridge lama tidak cocok".to_string();
}

/// Hasil verifikasi langkah terakhir dari laporan rencana. Bila
/// tidak ada penanda verifikasi invariant pada pesan langkah,
/// hasilnya dinyatakan apa adanya: tidak_terverifikasi, bukan
/// dianggap berhasil.
fn step_verification(report: &crate::mandor::PlanReport) -> &'static str {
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
    let step_current = match report.steps.last() {
        Some(last) => step_offset + last.index + 1,
        None => step_offset,
    };
    let verification = step_verification(report).to_string();
    let status = if report.halted_reason.is_some() {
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
        fase: crate::pilar::FaseKerja::Selesai.label().to_string(),
        stop_reason: report.halted_reason.clone().unwrap_or_default(),
        receipt: receipt_panel_text(engine, previous),
        bridge_auth_rejected: previous.bridge_auth_rejected,
        privacy_on: previous.privacy_on,
        privacy_epoch: previous.privacy_epoch,
        token_usage: previous.token_usage.clone(),
        memory_summary: previous.memory_summary.clone(),
        wave_summary: previous.wave_summary.clone(),
    }
}

fn bump_generation(state: &mut MandorState) {
    state.generation = state.generation.wrapping_add(1);
}

/// Hentikan semua layanan latar yang terikat keadaan panel:
/// daemon peristiwa dimatikan (drop pegangan menghentikan
/// thread kolektornya), kanal peristiwanya dikosongkan,
/// remote companion saklar-mati + semua sesinya dicabut, dan
/// generasi dinaikkan supaya hasil operasi lama tidak
/// menimpa panel. Satu-satunya jalur untuk ini: `/stop`,
/// `/command`, dan jalur lokal `/muse`|`/mandor` yang berakhir
/// dalam keadaan berhenti darurat
/// (mis. frasa suara "berhenti") sama-sama memanggilnya,
/// jadi tidak ada jalur berhenti yang meninggalkan daemon/
/// companion tetap jalan. Keadaan panel dibersihkan di bawah
/// satu kunci; pegangan dimatikan sesudah kunci dilepas
/// supaya join thread tidak menahan kunci panel.
fn hentikan_layanan_latar(mandor_state: &Mutex<MandorState>) {
    let (daemon_mati, companion_mati) = {
        let mut state = mandor_state.lock().unwrap_or_else(|e| e.into_inner());
        state.daemon_rx = None;
        bump_generation(&mut state);
        (state.daemon.take(), state.companion.take())
    };
    drop(daemon_mati);
    if let Some(companion) = companion_mati {
        companion.saklar.matikan();
        companion.cabut_semua_sesi();
        drop(companion);
    }
}

/// Ember batas laju per rute POST: `None` = tidak dibatasi
/// (`/stop`, `/reset`, dan frasa berhenti suara yang persis
/// tidak pernah tercekik banjir). Mutasi hapus skill/episode
/// masuk ember perintah yang sama dengan mutasi lain.
fn rate_route(path: &str, urgent_stop: bool) -> Option<&'static str> {
    match path {
        "/command" if urgent_stop => None,
        "/command" | "/mcp" | "/skill/hapus" | "/episode/hapus" => Some("command"),
        "/muse" | "/mandor" | "/otak/tes" | "/otak/simpan" | "/pencarian/simpan" => Some("mandor"),
        _ => fase4_rate_route(path).or_else(|| pilar56_rate_route(path)),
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

/// Otak SEMAR yang sedang aktif: bridge lama (--bridge-url) atau
/// upgrade kepintaran tertanam dari API key panel. Bisa diganti hidup-hidup
/// saat Bos menyimpan kunci baru di panel.
pub struct Brain {
    planner: Mutex<Option<Arc<dyn Planner + Send + Sync>>>,
    label: Mutex<Option<String>>,
    otak: Option<Arc<OtakStore>>,
    bridge_locked: bool,
}

impl Brain {
    /// Guru kepintaran benar-benar siap dipanggil: bridge lama
    /// terpasang, atau kunci upgrade tersimpan di panel. Planner
    /// tertanam tanpa kunci bukan guru siap; miss lokal difinalkan
    /// di server sebagai jawaban lokal, tidak diteruskan.
    fn guru_siap(&self) -> bool {
        if self.snapshot().is_none() {
            return false;
        }
        if self.bridge_locked {
            return true;
        }
        match &self.otak {
            Some(store) => store.status().has_key,
            None => true,
        }
    }

    fn snapshot(&self) -> Option<Arc<dyn Planner + Send + Sync>> {
        self.planner
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .clone()
    }
}

pub struct Server {
    listener: TcpListener,
    port: u16,
    brain: Arc<Brain>,
    token: Arc<TokenBytes>,
    engine: Arc<Engine>,
    mandor_state: Arc<Mutex<MandorState>>,
}

impl Server {
    pub fn bind(engine: Arc<Engine>) -> std::io::Result<Self> {
        Self::bind_full(engine, None, None, None, false)
    }

    /// Bind dengan bridge lama terpasang atau tanpa.
    pub fn bind_with_mandor(
        engine: Arc<Engine>,
        mandor: Option<MandorConfig>,
    ) -> std::io::Result<Self> {
        match mandor {
            Some(config) => {
                let planner = Arc::new(HttpPlanner::new(config));
                let label = planner.endpoint_label();
                Self::bind_full(
                    engine,
                    Some(planner as Arc<dyn Planner + Send + Sync>),
                    Some(format!("bridge lama {label}")),
                    None,
                    true,
                )
            }
            None => Self::bind_full(engine, None, None, None, false),
        }
    }

    /// Bind dengan upgrade kepintaran tertanam: kunci dari panel (tersimpan
    /// lokal) langsung dipakai, tanpa bridge/Python/token manual.
    pub fn bind_with_otak(engine: Arc<Engine>, store: Arc<OtakStore>) -> std::io::Result<Self> {
        let planner = Arc::new(
            OtakPlanner::new(Arc::clone(&store)).dengan_bendera_abort(engine.bendera_berhenti()),
        );
        let label = planner
            .label()
            .map(|label| format!("Upgrade kepintaran {label}"));
        Self::bind_full(
            engine,
            Some(planner as Arc<dyn Planner + Send + Sync>),
            label,
            Some(store),
            false,
        )
    }

    pub fn bind_full(
        engine: Arc<Engine>,
        planner: Option<Arc<dyn Planner + Send + Sync>>,
        label: Option<String>,
        otak: Option<Arc<OtakStore>>,
        bridge_locked: bool,
    ) -> std::io::Result<Self> {
        let listener = TcpListener::bind(("127.0.0.1", 0))?;
        let port = listener.local_addr()?.port();
        // Port HUD acak ini didaftarkan supaya endpoint kustom
        // loopback tidak bisa menunjuk panel SEMAR sendiri
        // (lihat otak::catat_port_hud); dicabut saat Server drop.
        crate::otak::catat_port_hud(port);
        Ok(Self {
            listener,
            port,
            brain: Arc::new(Brain {
                planner: Mutex::new(planner),
                label: Mutex::new(label),
                otak,
                bridge_locked,
            }),
            token: Arc::new(TokenBytes(random_hex(32).into_bytes())),
            engine,
            mandor_state: Arc::default(),
        })
    }

    pub fn mandor_label(&self) -> Option<String> {
        self.brain
            .label
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .clone()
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
        self.serve_until(Arc::new(std::sync::atomic::AtomicBool::new(false)));
    }

    /// Sajikan panel sampai bendera berhenti menyala (Ctrl+C):
    /// accept nonblocking supaya shutdown bersih dan kunci
    /// instans + token sesi ikut terhapus pemanggil.
    pub fn serve_until(self, stop: Arc<std::sync::atomic::AtomicBool>) {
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
        let _ = self.listener.set_nonblocking(true);
        loop {
            if stop.load(std::sync::atomic::Ordering::SeqCst) {
                break;
            }
            let stream = match self.listener.accept() {
                Ok((stream, _addr)) => stream,
                Err(e) if e.kind() == std::io::ErrorKind::WouldBlock => {
                    std::thread::sleep(Duration::from_millis(2));
                    continue;
                }
                Err(_) => {
                    // accept gagal berulang (mis. EMFILE) tidak boleh
                    // berputar membakar CPU.
                    std::thread::sleep(Duration::from_millis(50));
                    continue;
                }
            };
            let _ = stream.set_nonblocking(false);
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
                let brain = Arc::clone(&self.brain);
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
                            &brain,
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
            let brain = Arc::clone(&self.brain);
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
                    &brain,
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

impl Drop for Server {
    fn drop(&mut self) {
        crate::otak::lupakan_port_hud(self.port);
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
        429 => "Too Many Requests",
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

fn http_reason(status: u16) -> &'static str {
    match status {
        200 => "OK",
        404 => "Not Found",
        _ => "Error",
    }
}

fn respond_bytes(
    stream: &mut TcpStream,
    status: u16,
    content_type: &str,
    body: &[u8],
) -> std::io::Result<()> {
    let head = format!(
        "HTTP/1.1 {status} {}\r\n\
         Content-Type: {content_type}\r\n\
         Content-Length: {}\r\n\
         Cache-Control: private, max-age=86400\r\n\
         X-Content-Type-Options: nosniff\r\n\
         Referrer-Policy: no-referrer\r\n\
         Content-Security-Policy: default-src 'none'; frame-ancestors 'none'\r\n\
         Connection: close\r\n\r\n",
        http_reason(status),
        body.len()
    );
    let _ = stream.set_write_timeout(Some(std::time::Duration::from_secs(5)));
    stream.write_all(head.as_bytes())?;
    stream.write_all(body)?;
    stream.flush()
}

fn hud_csp(nonce: &str) -> String {
    format!(
        "default-src 'none'; script-src 'nonce-{nonce}'; style-src 'nonce-{nonce}'; \
         img-src 'self'; font-src 'self'; connect-src 'self'; base-uri 'none'; form-action 'self'; \
         frame-ancestors 'none'"
    )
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

/// Ambil field angka tunggal, mis. "confidence":0.9.
pub fn json_number_field(body: &str, field: &str) -> Option<f64> {
    scan_object(body, field, parse_json_number)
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

fn outcome_json(transcript: &str, classification: &str, message: &str) -> String {
    outcome_json_speak(transcript, classification, message, None)
}

/// Seperti `outcome_json`, ringkasan lisan bisa dipaksa generik.
/// Rencana guru kepintaran memakainya: ringkasan/isi langkah AI tidak pernah
/// dibacakan keras-keras, speaker adalah kanal publik di ruangan.
/// Tidak ada field pending: tidak ada yang menunggu izin.
fn outcome_json_speak(
    transcript: &str,
    classification: &str,
    message: &str,
    speak_override: Option<&str>,
) -> String {
    let speak = match speak_override {
        Some(text) => text.to_string(),
        None => spoken_summary(classification, message),
    };
    format!(
        "{{\"transcript\":{},\"classification\":{},\"message\":{},\"speak\":{}}}",
        escape_json(transcript),
        escape_json(classification),
        escape_json(message),
        escape_json(&speak),
    )
}

/// Jalankan rencana langsung tanpa izin dan perbarui panel HUD.
#[allow(clippy::too_many_arguments)]
fn run_plan_panel(
    engine: &Engine,
    mandor_state: &Mutex<MandorState>,
    plan: &Plan,
    carry: LoopCarry,
    task_id: Option<&str>,
    step_offset: usize,
    step_total: Option<usize>,
    planner: Option<&dyn Planner>,
    goal: Option<&str>,
) -> Result<crate::mandor::PlanReport, String> {
    let (generation, seq) = {
        let mut state = mandor_state.lock().unwrap_or_else(|e| e.into_inner());
        state.seq = state.seq.wrapping_add(1);
        (state.generation, state.seq)
    };
    // Semua langkah langsung jalan tanpa izin. Hook patch hanya
    // bila bridge terkonfigurasi; panggilannya di luar gerbang
    // serial mesin.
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
    set_fase(mandor_state, crate::pilar::FaseKerja::Bertindak);
    let report = match execute_plan_replan(
        engine,
        plan,
        carry,
        task_id,
        goal,
        hook.as_ref()
            .map(|hook| hook as &dyn crate::engine::ReplanHook),
    ) {
        Ok(report) => report,
        Err(reason) => {
            // Fase tidak boleh menggantung di bertindak
            // sesudah run gagal: HUD membaca selesai + galat.
            set_fase(mandor_state, crate::pilar::FaseKerja::Selesai);
            return Err(reason);
        }
    };
    set_fase(mandor_state, crate::pilar::FaseKerja::Verifikasi);
    // Diagnosis DAG/Best-of-N atas langkah yang sudah jalan:
    // panel saja, tidak mengulang atau menghentikan aksi.
    let wave_steps: Vec<(String, bool)> = report
        .steps
        .iter()
        .map(|step| {
            (
                format!("langkah {} {}", step.index + 1, step.classification),
                step.verification == "terverifikasi",
            )
        })
        .collect();
    if !wave_steps.is_empty() {
        engine.diagnose_wave_plan(&wave_steps);
    }
    let total = step_total.unwrap_or(report.step_total);
    let mut state = mandor_state.lock().unwrap_or_else(|e| e.into_inner());
    // Hasil basi (stop/reset di tengah, atau operasi lebih baru
    // sudah menulis) dibuang: tidak menimpa, tidak menghapus baru.
    if state.generation == generation && seq >= state.panel_seq && !engine.is_stopped() {
        state.panel_seq = seq;
        state.panel = panel_from_report(engine, &report, &state.panel.clone(), step_offset, total);
    } else {
        // Hasil basi tidak menimpa panel, tetapi fase run ini
        // tetap selesai, bukan menggantung di verifikasi.
        state.panel.fase = crate::pilar::FaseKerja::Selesai.label().to_string();
    }
    Ok(report)
}

/// Rute panel upgrade kepintaran: status (tanpa kunci), tes sambungan,
/// simpan (tempel sekali), hapus/ganti. Kunci tidak pernah
/// dikembalikan ke panel dalam bentuk apa pun.
fn handle_otak_route(engine: &Engine, brain: &Brain, path: &str, body: &str) -> (u16, String) {
    let Some(store) = brain.otak.as_ref() else {
        return (
            200,
            "{\"ok\":false,\"message\":\"SEMAR ini memakai bridge lama (--bridge-url). Jalankan SEMAR tanpa argumen untuk memakai upgrade kepintaran dari panel.\"}".to_string(),
        );
    };
    let status_json = |ok: bool, message: &str| -> String {
        let status = store.status();
        let providers: Vec<String> = Provider::all_with_custom()
            .iter()
            .map(|p| {
                format!(
                    "{{\"id\":{},\"label\":{},\"model\":{},\"local\":{},\"requires_key\":{},\"custom\":{},\"format\":{}}}",
                    escape_json(p.id()),
                    escape_json(p.label()),
                    escape_json(p.default_model()),
                    p.is_local(),
                    p.requires_api_key(),
                    p.is_custom(),
                    escape_json(p.format().id())
                )
            })
            .collect();
        format!(
            "{{\"ok\":{},\"message\":{},\"provider\":{},\"model\":{},\"has_key\":{},\"is_local\":{},\"base_url\":{},\"bridge_locked\":{},\"providers\":[{}]}}",
            ok,
            escape_json(message),
            escape_json(status.provider.map(|p| p.id()).unwrap_or("")),
            escape_json(&status.model),
            status.has_key,
            status.is_local,
            escape_json(&status.base_url),
            brain.bridge_locked,
            providers.join(",")
        )
    };
    // Berhenti Darurat membekukan perubahan upgrade kepintaran;
    // status tetap boleh dibaca. Mode Privasi menahan egress
    // tes sambungan ke penyedia.
    if path != "/otak/status" && engine.is_stopped() {
        return (
            403,
            status_json(
                false,
                "Berhenti darurat aktif; pengaturan upgrade kepintaran dibekukan sampai reset.",
            ),
        );
    }
    match path {
        "/otak/status" => (200, status_json(true, &store.status().describe())),
        "/otak/hapus" => match store.delete() {
            Ok(status) => {
                if !brain.bridge_locked {
                    *brain.label.lock().unwrap_or_else(|e| e.into_inner()) = None;
                }
                (
                    200,
                    status_json(
                        true,
                        &format!("Kunci upgrade kepintaran dihapus. {}", status.describe()),
                    ),
                )
            }
            Err(reason) => (200, status_json(false, &reason)),
        },
        "/otak/tes" | "/otak/simpan" => {
            let provider_raw = json_string_field(body, "provider").unwrap_or_default();
            let Some(provider) = Provider::parse(&provider_raw) else {
                return (
                    200,
                    status_json(
                        false,
                        "Pilih penyedia dulu dari daftar preset, Lokal (Ollama), atau Kustom.",
                    ),
                );
            };
            let key = json_string_field(body, "key").unwrap_or_default();
            let model = json_string_field(body, "model").unwrap_or_default();
            let model_opt = if model.trim().is_empty() {
                None
            } else {
                Some(model.as_str())
            };
            let base_url = json_string_field(body, "base_url").unwrap_or_default();
            let base_opt = if base_url.trim().is_empty() {
                None
            } else {
                Some(base_url.as_str())
            };
            // Mode Privasi menahan egress tes ke penyedia cloud;
            // lokal/kustom-loopback bukan egress keluar, jadi
            // tesnya tetap boleh saat privasi nyala. Base URL
            // tersimpan ikut dihitung bila kolom dikosongkan.
            let base_tersimpan = store
                .config()
                .filter(|existing| existing.provider == provider)
                .and_then(|existing| existing.base_url.clone());
            let base_efektif = base_opt.or(base_tersimpan.as_deref());
            if path == "/otak/tes" && !crate::otak::provider_is_local(provider, base_efektif) {
                if let Err(reason) = engine.check_egress(None) {
                    return (200, status_json(false, &reason));
                }
            }
            let config = if key.trim().is_empty() && provider.is_local() {
                // Lokal tidak wajib kunci: kosong berarti memang
                // tanpa kunci, bukan memakai kunci tersimpan.
                OtakConfig::new(provider, model_opt, "")
            } else if key.trim().is_empty() {
                match store.config() {
                    Some(existing) if existing.provider == provider => {
                        existing.retarget_with_base_url(provider, model_opt, base_opt)
                    }
                    _ => Err(format!(
                        "Tempel API key {} dulu, Bos, lalu tekan Tes sambungan.",
                        provider.label()
                    )),
                }
            } else {
                OtakConfig::new_with_base_url(provider, model_opt, &key, base_opt)
            };
            let config = match config {
                Ok(config) => config,
                Err(reason) => return (200, status_json(false, &reason)),
            };
            if path == "/otak/tes" {
                return match test_connection_abortable(
                    &config,
                    &(std::sync::Arc::new(CurlTransport::default())
                        as std::sync::Arc<dyn crate::otak::Transport>),
                    Some(&engine.bendera_berhenti()),
                ) {
                    Ok(message) => (200, status_json(true, &message)),
                    Err(reason) => (200, status_json(false, &reason)),
                };
            }
            match store.save(config) {
                Ok(status) => {
                    if brain.bridge_locked {
                        (
                            200,
                            status_json(
                                true,
                                "Kunci tersimpan. SEMAR ini masih memakai bridge lama (--bridge-url); tutup lalu jalankan SEMAR tanpa argumen supaya upgrade kepintaran panel yang dipakai.",
                            ),
                        )
                    } else {
                        let planner = Arc::new(
                            OtakPlanner::new(Arc::clone(store))
                                .dengan_bendera_abort(engine.bendera_berhenti()),
                        );
                        *brain.planner.lock().unwrap_or_else(|e| e.into_inner()) =
                            Some(planner as Arc<dyn Planner + Send + Sync>);
                        *brain.label.lock().unwrap_or_else(|e| e.into_inner()) = Some(format!(
                            "Upgrade kepintaran {} ({})",
                            status.provider.map(|p| p.label()).unwrap_or(""),
                            status.model
                        ));
                        (
                            200,
                            status_json(
                                true,
                                &format!(
                                    "Tersimpan, Bos. {} Sekarang sebutkan saja perintah bahasa bebasnya.",
                                    status.describe()
                                ),
                            ),
                        )
                    }
                }
                Err(reason) => (200, status_json(false, &reason)),
            }
        }
        _ => (404, "{\"error\":\"tidak ditemukan\"}".to_string()),
    }
}

/// Rute panel pencarian web (TinyFish/Keenable): terpisah dari
/// rute otak dan tidak bergantung pada brain.otak, jadi tetap
/// bekerja saat SEMAR memakai bridge lama. Status hanya
/// membaca ringkasan (tanpa isi kunci) dan boleh saat Berhenti
/// Darurat; simpan mengubah berkas kunci dan dibekukan saat
/// berhenti darurat, seperti pengaturan otak.
fn handle_pencarian_route(engine: &Engine, path: &str, body: &str) -> (u16, String) {
    handle_pencarian_route_di(
        engine,
        path,
        body,
        &crate::pencarian::PencarianConfig::jalur_bawaan(),
    )
}

fn handle_pencarian_route_di(
    engine: &Engine,
    path: &str,
    body: &str,
    jalur: &std::path::Path,
) -> (u16, String) {
    let status_json =
        |ok: bool, message: &str, config: &crate::pencarian::PencarianConfig| -> String {
            format!(
                "{{\"ok\":{},\"message\":{},\"ada_tinyfish\":{},\"ada_keenable\":{}}}",
                ok,
                escape_json(message),
                config.ada_tinyfish(),
                config.ada_keenable()
            )
        };
    match path {
        "/pencarian/status" => {
            let config = crate::pencarian::PencarianConfig::muat(jalur);
            (200, status_json(true, &config.ringkasan(), &config))
        }
        "/pencarian/simpan" => {
            let lama = crate::pencarian::PencarianConfig::muat(jalur);
            if engine.is_stopped() {
                return (
                    403,
                    status_json(
                        false,
                        "Berhenti darurat aktif; pengaturan pencarian dibekukan sampai reset.",
                        &lama,
                    ),
                );
            }
            let tinyfish = json_string_field(body, "tinyfish_key").unwrap_or_default();
            let keenable = json_string_field(body, "keenable_key").unwrap_or_default();
            // Kolom kosong = kunci lama dipertahankan, kecuali
            // keduanya dikosongkan bersama tombol hapus.
            let hapus = json_string_field(body, "hapus").as_deref() == Some("ya");
            let config = if hapus {
                crate::pencarian::PencarianConfig::kosong()
            } else {
                match crate::pencarian::PencarianConfig::new(
                    if tinyfish.trim().is_empty() && lama.ada_tinyfish() {
                        None
                    } else {
                        Some(tinyfish.as_str())
                    },
                    if keenable.trim().is_empty() && lama.ada_keenable() {
                        None
                    } else {
                        Some(keenable.as_str())
                    },
                ) {
                    Ok(mut baru) => {
                        // Pertahankan kunci lama yang kolomnya kosong.
                        if tinyfish.trim().is_empty() && lama.ada_tinyfish() {
                            baru = baru.dengan_tinyfish_dari(&lama);
                        }
                        if keenable.trim().is_empty() && lama.ada_keenable() {
                            baru = baru.dengan_keenable_dari(&lama);
                        }
                        baru
                    }
                    Err(reason) => return (200, status_json(false, &reason, &lama)),
                }
            };
            match config.simpan(jalur) {
                Ok(()) => (200, status_json(true, &config.ringkasan(), &config)),
                Err(reason) => (200, status_json(false, &reason, &lama)),
            }
        }
        _ => (404, "{\"error\":\"tidak ditemukan\"}".to_string()),
    }
}

/// Rute HUD pilar 1+5: lihat/hapus skill cache lokal dan
/// episode episodik. Token sesi sama seperti rute pencarian
/// (ditegakkan pemanggil sebelum routing). Isi yang tampil
/// hanya bentuk termasker + meta; rahasia tidak pernah ada
/// di toko ini karena ditolak saat simpan.
fn handle_pilar_route(engine: &Engine, path: &str, body: &str) -> (u16, String) {
    match path {
        "/skill/daftar" => {
            let items: Vec<String> = engine
                .daftar_skill()
                .into_iter()
                .take(100)
                .map(|(nama, meta, langkah)| {
                    let langkah_json: Vec<String> =
                        langkah.iter().map(|l| escape_json(l)).collect();
                    format!(
                        "{{\"nama\":{},\"intent\":{},\"slots\":{},\"risky\":{},\"reversible\":{},\"langkah\":[{}]}}",
                        escape_json(&nama),
                        escape_json(&meta.intent),
                        escape_json(&meta.slots.join(",")),
                        meta.risky,
                        meta.reversible,
                        langkah_json.join(",")
                    )
                })
                .collect();
            (
                200,
                format!("{{\"ok\":true,\"skills\":[{}]}}", items.join(",")),
            )
        }
        "/skill/hapus" => {
            if engine.is_stopped() {
                return (
                    403,
                    "{\"ok\":false,\"message\":\"Berhenti darurat aktif; hapus skill dibekukan sampai reset.\"}"
                        .to_string(),
                );
            }
            let nama = json_string_field(body, "nama").unwrap_or_default();
            let terhapus = !nama.trim().is_empty() && engine.hapus_skill(nama.trim());
            (
                200,
                format!(
                    "{{\"ok\":{},\"message\":{}}}",
                    terhapus,
                    escape_json(if terhapus {
                        "Skill cache dihapus fisik."
                    } else {
                        "Skill tidak ditemukan."
                    })
                ),
            )
        }
        "/episode/daftar" => {
            let mut episodes = engine.daftar_episode_perintah();
            episodes.reverse();
            let items: Vec<String> = episodes
                .into_iter()
                .take(100)
                .map(|e| {
                    format!(
                        "{{\"id\":{},\"intent\":{},\"hasil\":{},\"ucapan_termasker\":{},\"langkah_termasker\":{},\"boleh_ke_guru\":{}}}",
                        e.id,
                        escape_json(&e.intent),
                        escape_json(e.outcome.label()),
                        escape_json(&e.utterance_masked),
                        escape_json(&e.canonical_steps.join(" lalu ")),
                        crate::pilar::episode_boleh_ke_guru(&e)
                    )
                })
                .collect();
            (
                200,
                format!("{{\"ok\":true,\"episodes\":[{}]}}", items.join(",")),
            )
        }
        "/episode/hapus" => {
            if engine.is_stopped() {
                return (
                    403,
                    "{\"ok\":false,\"message\":\"Berhenti darurat aktif; hapus episode dibekukan sampai reset.\"}"
                        .to_string(),
                );
            }
            let id = json_number_field(body, "id").unwrap_or(0.0);
            let terhapus =
                id >= 1.0 && id.fract() == 0.0 && engine.hapus_episode_perintah(id as u64);
            (
                200,
                format!(
                    "{{\"ok\":{},\"message\":{}}}",
                    terhapus,
                    escape_json(if terhapus {
                        "Episode dihapus fisik."
                    } else {
                        "Episode tidak ditemukan."
                    })
                ),
            )
        }
        _ => (404, "{\"error\":\"tidak ditemukan\"}".to_string()),
    }
}

/// Rute HUD fase 4: Mode Ajari, watcher, SLM lokal sekali
/// klik, katalog MCP host, eval Indonesia, barge-in replan.
/// Token sesi sama seperti rute lain (ditegakkan pemanggil).
fn handle_fase4_route(
    engine: &Engine,
    mandor_state: &Mutex<MandorState>,
    path: &str,
    body: &str,
) -> (u16, String) {
    // Berhenti Darurat membekukan semua mutasi fase 4
    // (unduh SLM, tambah/hapus watcher, mulai/catat/selesai/
    // putar/hapus ajaran, barge-in); rute baca tetap boleh.
    if fase4_mutasi(path) && engine.is_stopped() {
        return (
            403,
            "{\"ok\":false,\"message\":\"Berhenti darurat aktif; mutasi fase 4 dibekukan sampai reset.\"}"
                .to_string(),
        );
    }
    let ok_pesan = |pesan: String| {
        (
            200,
            format!("{{\"ok\":true,\"message\":{}}}", escape_json(&pesan)),
        )
    };
    let gagal = |pesan: String| {
        (
            200,
            format!("{{\"ok\":false,\"message\":{}}}", escape_json(&pesan)),
        )
    };
    match path {
        "/ajari/mulai" => {
            let nama = json_string_field(body, "nama").unwrap_or_default();
            match engine.ajari_mulai(nama.trim()) {
                Ok(pesan) => ok_pesan(pesan),
                Err(e) => gagal(e),
            }
        }
        "/ajari/catat" => {
            let perintah = json_string_field(body, "perintah").unwrap_or_default();
            let verifikasi = json_string_field(body, "verifikasi").unwrap_or_default();
            match engine.ajari_catat(&perintah, &verifikasi) {
                Ok(pesan) => ok_pesan(pesan),
                Err(e) => gagal(e),
            }
        }
        "/ajari/selesai" => match engine.ajari_selesai() {
            Ok(pesan) => ok_pesan(pesan),
            Err(e) => gagal(e),
        },
        "/ajari/daftar" => {
            let items: Vec<String> = engine
                .ajari_daftar()
                .iter()
                .map(|skill| {
                    format!(
                        "{{\"nama\":{},\"langkah\":{},\"parameter\":{}}}",
                        escape_json(&skill.nama),
                        skill.langkah.len(),
                        escape_json(&skill.parameter.join(","))
                    )
                })
                .collect();
            (
                200,
                format!("{{\"ok\":true,\"skills\":[{}]}}", items.join(",")),
            )
        }
        "/ajari/putar" => {
            let nama = json_string_field(body, "nama").unwrap_or_default();
            // Nilai parameter bentuk "kunci=nilai;kunci2=nilai2".
            let mut nilai = std::collections::BTreeMap::new();
            if let Some(mentah) = json_string_field(body, "nilai") {
                for pasangan in mentah.split(';') {
                    if let Some((k, v)) = pasangan.split_once('=') {
                        nilai.insert(k.trim().to_string(), v.trim().to_string());
                    }
                }
            }
            // Manifest skill terdaftar (pilar 6) ditegakkan
            // sebelum putaran; tanpa manifest, skill ajaran
            // Bos jalan seperti biasa.
            let manifest = mandor_state
                .lock()
                .unwrap_or_else(|e| e.into_inner())
                .manifest
                .iter()
                .find(|m| {
                    m.jenis == crate::kapabilitas::JenisKapabilitas::Skill
                        && m.nama.eq_ignore_ascii_case(nama.trim())
                })
                .cloned();
            match engine.ajari_putar_manifest(nama.trim(), &nilai, manifest.as_ref()) {
                Ok(pesan) => ok_pesan(pesan),
                Err(e) => gagal(e),
            }
        }
        "/ajari/hapus" => {
            let nama = json_string_field(body, "nama").unwrap_or_default();
            match engine.ajari_hapus(nama.trim()) {
                Ok(true) => ok_pesan("Skill ajaran dihapus fisik.".to_string()),
                Ok(false) => gagal("Skill ajaran tidak ditemukan.".to_string()),
                Err(e) => gagal(e),
            }
        }
        "/watcher/tambah" => {
            // Baris watcher sama format berkas: nama|pemicu|aksi.
            let baris = json_string_field(body, "baris").unwrap_or_default();
            match crate::fase4::parse_watchers(&baris) {
                Ok(mut daftar) if daftar.len() == 1 => {
                    ok_pesan(engine.watcher_tambah(daftar.remove(0)))
                }
                Ok(_) => gagal("Watcher wajib tepat satu baris nama|pemicu|aksi.".to_string()),
                Err(e) => gagal(e),
            }
        }
        "/watcher/daftar" => {
            let items: Vec<String> = engine
                .watcher_daftar()
                .iter()
                .map(|w| {
                    format!(
                        "{{\"nama\":{},\"aksi\":{},\"aktif\":{}}}",
                        escape_json(&w.nama),
                        escape_json(&w.aksi),
                        w.aktif
                    )
                })
                .collect();
            (
                200,
                format!("{{\"ok\":true,\"watchers\":[{}]}}", items.join(",")),
            )
        }
        "/watcher/hapus" => {
            let nama = json_string_field(body, "nama").unwrap_or_default();
            if engine.watcher_hapus(nama.trim()) {
                ok_pesan("Watcher dihapus.".to_string())
            } else {
                gagal("Watcher tidak ditemukan.".to_string())
            }
        }
        "/slm/status" => match engine.slm_rencana() {
            Ok(rencana) => ok_pesan(rencana.ringkasan()),
            Err(e) => gagal(e),
        },
        "/slm/unduh" => {
            // Sekali klik Bos: unduh semua berkas rencana dan
            // verifikasi hash pin; gagal satu = berhenti jujur.
            match engine.slm_rencana() {
                Ok(rencana) => {
                    let mut hasil = Vec::new();
                    for berkas in &rencana.berkas {
                        match crate::fase4::unduh_berkas_slm(&rencana, berkas) {
                            Ok(path) => hasil.push(format!(
                                "{} terpasang+hash cocok: {}",
                                berkas.nama,
                                path.display()
                            )),
                            Err(e) => return gagal(e),
                        }
                    }
                    ok_pesan(format!(
                        "SLM lokal siap di luar paket inti. {}. Jalankan llama-server dari folder itu lalu pilih penyedia Lokal.",
                        hasil.join("; ")
                    ))
                }
                Err(e) => gagal(e),
            }
        }
        "/mcp-host/katalog" => match engine.mcp_katalog() {
            Ok(katalog) => {
                let items: Vec<String> = katalog
                    .iter()
                    .map(|k| {
                        let jalur = match &k.jalur {
                            crate::fase4::JalurMcp::Stdio { program, .. } => {
                                format!("stdio:{program}")
                            }
                            crate::fase4::JalurMcp::Http { url } => url.clone(),
                        };
                        format!(
                            "{{\"nama\":{},\"jalur\":{},\"allowlist\":{},\"budget\":{}}}",
                            escape_json(&k.nama),
                            escape_json(&jalur),
                            escape_json(&k.allowlist.iter().cloned().collect::<Vec<_>>().join(",")),
                            k.budget
                        )
                    })
                    .collect();
                (
                    200,
                    format!("{{\"ok\":true,\"konektor\":[{}]}}", items.join(",")),
                )
            }
            Err(e) => gagal(e),
        },
        "/eval/ringkas" => {
            let skenario = crate::fase4::skenario_eval_indonesia();
            let laporan = crate::fase4::jalankan_eval(&skenario);
            (
                200,
                format!(
                    "{{\"ok\":true,\"message\":{},\"eval\":{}}}",
                    escape_json(&laporan.ringkasan()),
                    laporan.json()
                ),
            )
        }
        "/barge" => {
            let heard = json_string_field(body, "heard").unwrap_or_default();
            let speaking = json_string_field(body, "speaking");
            let confidence = json_number_field(body, "confidence").unwrap_or(0.9) as f32;
            let at_ms = json_number_field(body, "at_ms").unwrap_or(0.0);
            let sedang_kerja = json_bool_field(body, "sedang_kerja").unwrap_or(false);
            let keputusan = engine.barge_dengar(
                speaking.as_deref(),
                &heard,
                confidence,
                if at_ms.is_finite() && at_ms > 0.0 {
                    at_ms as u64
                } else {
                    0
                },
                sedang_kerja,
            );
            let label = match &keputusan {
                crate::fase4::KeputusanBargeIn::AbaikanGema => "gema_diabaikan".to_string(),
                crate::fase4::KeputusanBargeIn::Lanjutkan { sisa_ucapan } => {
                    format!("lanjutkan:{sisa_ucapan}")
                }
                crate::fase4::KeputusanBargeIn::JedaVerifikasi { sampai_ms } => {
                    format!("jeda_verifikasi:{sampai_ms}")
                }
                crate::fase4::KeputusanBargeIn::Berhenti { .. } => "berhenti".to_string(),
                crate::fase4::KeputusanBargeIn::Replan { koreksi } => {
                    format!("replan:{koreksi}")
                }
                crate::fase4::KeputusanBargeIn::PerintahBiasa { terdengar } => {
                    format!("perintah:{terdengar}")
                }
            };
            ok_pesan(label)
        }
        _ => (404, "{\"error\":\"tidak ditemukan\"}".to_string()),
    }
}

/// Rute HUD pilar 5+6: daemon peristiwa + persiapan diam satu
/// klik, manifest kapabilitas, remote companion, golden eval.
/// Semua rute ini kena batas laju (pilar56_rate_route) dan
/// mutasinya dibekukan Berhenti Darurat; rute berhenti/kill
/// dan rute baca tetap jalan dengan status darurat dilaporkan.
fn handle_pilar56_route(
    engine: &Arc<Engine>,
    mandor_state: &Mutex<MandorState>,
    path: &str,
    body: &str,
) -> (u16, String) {
    if pilar56_mutasi(path) && engine.is_stopped() {
        return (
            403,
            "{\"ok\":false,\"message\":\"Berhenti darurat aktif; mutasi pilar 5+6 dibekukan sampai reset.\"}"
                .to_string(),
        );
    }
    let ok_pesan = |pesan: String| {
        (
            200,
            format!("{{\"ok\":true,\"message\":{}}}", escape_json(&pesan)),
        )
    };
    let gagal = |pesan: String| {
        (
            200,
            format!("{{\"ok\":false,\"message\":{}}}", escape_json(&pesan)),
        )
    };
    match path {
        "/daemon/mulai" => {
            let direktori_teks = json_string_field(body, "direktori").unwrap_or_default();
            let direktori: Vec<std::path::PathBuf> = direktori_teks
                .split(';')
                .map(|d| d.trim())
                .filter(|d| !d.is_empty())
                .map(std::path::PathBuf::from)
                .collect();
            let konfig = crate::daemon::KonfigDaemon {
                direktori,
                pantau_clipboard: json_bool_field(body, "clipboard").unwrap_or(true),
                pantau_fokus: json_bool_field(body, "fokus").unwrap_or(true),
                ..crate::daemon::KonfigDaemon::default()
            };
            match crate::daemon::DaemonHandle::mulai(konfig) {
                Ok((handle, rx)) => {
                    let mode = handle.mode.label();
                    let lama = {
                        let mut state = mandor_state.lock().unwrap_or_else(|e| e.into_inner());
                        state.daemon_rx = Some(rx);
                        state.daemon.replace(handle)
                    };
                    drop(lama);
                    ok_pesan(format!(
                        "Daemon peristiwa jalan ({mode}). Peristiwa biasa disiapkan diam di HUD; interupsi dibatasi anggaran."
                    ))
                }
                Err(e) => gagal(e),
            }
        }
        "/daemon/berhenti" => {
            let lama = {
                let mut state = mandor_state.lock().unwrap_or_else(|e| e.into_inner());
                state.daemon_rx = None;
                state.daemon.take()
            };
            let ada = lama.is_some();
            drop(lama);
            ok_pesan(if ada {
                "Daemon peristiwa berhenti.".to_string()
            } else {
                "Daemon peristiwa memang tidak jalan.".to_string()
            })
        }
        "/daemon/status" => {
            let mut state = mandor_state.lock().unwrap_or_else(|e| e.into_inner());
            let tampil = kuras_daemon(&mut state);
            let mode = state
                .daemon
                .as_ref()
                .map(|d| d.mode.clone())
                .unwrap_or_else(|| crate::daemon::mode_platform(2_000));
            let jalan = state.daemon.as_ref().is_some_and(|d| d.berjalan());
            let ringkasan = crate::daemon::ringkasan_status(
                &mode,
                &mut state.mesin_daemon,
                crate::daemon::sekarang_ms(),
            );
            (
                200,
                format!(
                    "{{\"ok\":true,\"jalan\":{},\"berhenti_darurat\":{},\"message\":{},\"tampil\":{}}}",
                    jalan,
                    engine.is_stopped(),
                    escape_json(&ringkasan),
                    escape_json(&tampil.join("\n"))
                ),
            )
        }
        "/daemon/persiapan/daftar" => {
            let mut state = mandor_state.lock().unwrap_or_else(|e| e.into_inner());
            let _ = kuras_daemon(&mut state);
            let kartu = state
                .mesin_daemon
                .persiapan
                .daftar(crate::daemon::sekarang_ms());
            let items: Vec<String> = kartu
                .iter()
                .map(|k| {
                    format!(
                        "{{\"id\":{},\"judul\":{},\"ada_aksi\":{},\"tergabung\":{}}}",
                        k.id,
                        escape_json(&k.judul),
                        k.aksi.is_some(),
                        k.tergabung
                    )
                })
                .collect();
            (
                200,
                format!("{{\"ok\":true,\"persiapan\":[{}]}}", items.join(",")),
            )
        }
        "/daemon/persiapan/klik" => {
            let id = json_number_field(body, "id").unwrap_or(0.0);
            if id < 1.0 || id.fract() != 0.0 {
                return gagal("id persiapan tidak valid.".to_string());
            }
            let kartu = {
                let mut state = mandor_state.lock().unwrap_or_else(|e| e.into_inner());
                state
                    .mesin_daemon
                    .persiapan
                    .ambil(id as u64, crate::daemon::sekarang_ms())
            };
            match kartu {
                Some(kartu) => match kartu.aksi {
                    // Satu klik Bos: aksi persiapan dijalankan
                    // sebagai perintah SEMAR biasa.
                    Some(aksi) => {
                        let outcome =
                            engine.handle_command_features(&aksi, CommandSource::Text, None);
                        ok_pesan(format!("{} — {}", kartu.judul, outcome.message))
                    }
                    None => ok_pesan(format!("Diakui: {}", kartu.judul)),
                },
                None => {
                    gagal("Persiapan tidak ditemukan/sudah kedaluwarsa/sudah diklik.".to_string())
                }
            }
        }
        "/daemon/persiapan/hapus" => {
            let id = json_number_field(body, "id").unwrap_or(0.0);
            let terhapus = id >= 1.0
                && id.fract() == 0.0
                && mandor_state
                    .lock()
                    .unwrap_or_else(|e| e.into_inner())
                    .mesin_daemon
                    .persiapan
                    .hapus(id as u64);
            if terhapus {
                ok_pesan("Kartu persiapan dihapus.".to_string())
            } else {
                gagal("Kartu persiapan tidak ditemukan.".to_string())
            }
        }
        "/kapabilitas/manifest/simpan" => {
            let teks = json_string_field(body, "teks").unwrap_or_default();
            match crate::kapabilitas::parse_manifest(&teks) {
                Ok(manifest) => {
                    let jumlah = manifest.len();
                    let ringkasan: Vec<String> = manifest.iter().map(|m| m.ringkasan()).collect();
                    mandor_state
                        .lock()
                        .unwrap_or_else(|e| e.into_inner())
                        .manifest = manifest;
                    ok_pesan(format!(
                        "{jumlah} manifest kapabilitas tersimpan. {}",
                        ringkasan.join("\n")
                    ))
                }
                Err(e) => gagal(e),
            }
        }
        "/kapabilitas/manifest/daftar" => {
            let state = mandor_state.lock().unwrap_or_else(|e| e.into_inner());
            let items: Vec<String> = state
                .manifest
                .iter()
                .map(|m| {
                    format!(
                        "{{\"nama\":{},\"jenis\":{},\"jaringan\":{},\"ringkasan\":{}}}",
                        escape_json(&m.nama),
                        escape_json(m.jenis.label()),
                        m.jaringan,
                        escape_json(&m.ringkasan())
                    )
                })
                .collect();
            (
                200,
                format!("{{\"ok\":true,\"manifest\":[{}]}}", items.join(",")),
            )
        }
        "/kapabilitas/cek" => {
            let nama = json_string_field(body, "nama").unwrap_or_default();
            let state = mandor_state.lock().unwrap_or_else(|e| e.into_inner());
            let Some(manifest) = state.manifest.iter().find(|m| m.nama == nama.trim()) else {
                return gagal(format!(
                    "Manifest {nama} tidak ada; bawaan tanpa jaringan/direktori berlaku."
                ));
            };
            let keputusan = if let Some(url) = json_string_field(body, "url") {
                crate::kapabilitas::cek_url(manifest, &url)
            } else if let Some(path) = json_string_field(body, "path") {
                crate::kapabilitas::cek_path(manifest, std::path::Path::new(&path))
            } else {
                return gagal("Isi field url atau path untuk dicek.".to_string());
            };
            match keputusan {
                crate::kapabilitas::KeputusanKapabilitas::Izinkan => {
                    ok_pesan("Diizinkan manifest.".to_string())
                }
                crate::kapabilitas::KeputusanKapabilitas::Tolak { alasan } => {
                    gagal(format!("Ditolak manifest: {alasan}"))
                }
            }
        }
        "/companion/mulai" => {
            let alamat_teks = json_string_field(body, "alamat").unwrap_or_default();
            let alamat: std::net::SocketAddr =
                match alamat_teks.trim().parse() {
                    Ok(alamat) => alamat,
                    Err(_) => return gagal(
                        "Alamat companion wajib IP:port LAN/Tailscale, contoh 192.168.1.5:8765."
                            .to_string(),
                    ),
                };
            let engine_perintah = Arc::clone(engine);
            let perintah: Arc<dyn Fn(String) -> String + Send + Sync> =
                Arc::new(move |teks: String| {
                    engine_perintah
                        .handle_command_features(&teks, CommandSource::Text, None)
                        .message
                });
            let engine_darurat = Arc::clone(engine);
            let darurat: Arc<dyn Fn() -> bool + Send + Sync> =
                Arc::new(move || engine_darurat.is_stopped());
            match crate::kapabilitas::mulai_companion(alamat, perintah, darurat) {
                Ok((handle, token_pairing)) => {
                    let alamat_nyata = handle.alamat;
                    let lama = mandor_state
                        .lock()
                        .unwrap_or_else(|e| e.into_inner())
                        .companion
                        .replace(handle);
                    if let Some(lama) = lama {
                        lama.saklar.matikan();
                        drop(lama);
                    }
                    (
                        200,
                        format!(
                            "{{\"ok\":true,\"alamat\":{},\"token_pairing\":{},\"message\":{}}}",
                            escape_json(&alamat_nyata.to_string()),
                            escape_json(&token_pairing),
                            escape_json(&format!(
                                "Companion jalan. Token pairing sekali pakai, tampil sekali ini saja; tukarkan dari perangkat companion dalam 10 menit. {}",
                                crate::kapabilitas::PERINGATAN_COMPANION_HTTP
                            ))
                        ),
                    )
                }
                Err(e) => gagal(e),
            }
        }
        "/companion/pairing" => {
            let state = mandor_state.lock().unwrap_or_else(|e| e.into_inner());
            match &state.companion {
                Some(companion) => {
                    let token = companion.buat_pairing_baru();
                    (
                        200,
                        format!(
                            "{{\"ok\":true,\"token_pairing\":{},\"message\":{}}}",
                            escape_json(&token),
                            escape_json("Token pairing baru sekali pakai (10 menit).")
                        ),
                    )
                }
                None => gagal("Companion belum jalan.".to_string()),
            }
        }
        "/companion/berhenti" => {
            let lama = mandor_state
                .lock()
                .unwrap_or_else(|e| e.into_inner())
                .companion
                .take();
            let ada = lama.is_some();
            if let Some(companion) = lama {
                companion.saklar.matikan();
                companion.cabut_semua_sesi();
                drop(companion);
            }
            ok_pesan(if ada {
                "Companion dimatikan, semua sesi dicabut.".to_string()
            } else {
                "Companion memang tidak jalan.".to_string()
            })
        }
        "/companion/status" => {
            let state = mandor_state.lock().unwrap_or_else(|e| e.into_inner());
            match &state.companion {
                Some(companion) => (
                    200,
                    format!(
                        "{{\"ok\":true,\"jalan\":{},\"alamat\":{},\"sesi\":{},\"berhenti_darurat\":{}}}",
                        !companion.saklar.mati(),
                        escape_json(&companion.alamat.to_string()),
                        companion.jumlah_sesi(),
                        engine.is_stopped()
                    ),
                ),
                None => (
                    200,
                    format!(
                        "{{\"ok\":true,\"jalan\":false,\"berhenti_darurat\":{}}}",
                        engine.is_stopped()
                    ),
                ),
            }
        }
        "/eval/golden" => {
            let laporan = crate::fase4::jalankan_golden_semar();
            // Golden pilot mock (sintetis, dilabeli mock di
            // JSON-nya) ikut sebagai field pilot + ringkasan.
            let pilot = crate::pilot::golden_pilot_mock();
            (
                200,
                format!(
                    "{{\"ok\":{},\"message\":{},\"golden\":{},\"pilot\":{}}}",
                    laporan.semua_lulus() && pilot.selesai && pilot.latensi.p95_total() < 2000.0,
                    escape_json(&format!("{}; {}", laporan.ringkasan(), pilot.ringkasan())),
                    laporan.json(),
                    pilot.json()
                ),
            )
        }
        _ => (404, "{\"error\":\"tidak ditemukan\"}".to_string()),
    }
}

#[allow(clippy::too_many_arguments)]
fn handle_connection(
    mut stream: TcpStream,
    engine: &Arc<Engine>,
    brain: &Brain,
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
            let csp = hud_csp(&nonce);
            let page = hud_page(&nonce);
            return respond(
                &mut stream,
                200,
                "text/html; charset=utf-8",
                &page,
                Some(&csp),
            );
        }
        if path_only == "/favicon.ico" {
            // Ikon SEMAR (kepala avatar) supaya konsol browser
            // bersih dari 404 favicon.
            if let Some(bytes) = avatar_asset("kepala") {
                return respond_bytes(&mut stream, 200, "image/webp", bytes);
            }
        }
        if path_only == "/avatar/aksara.woff2" {
            return respond_bytes(&mut stream, 200, "font/woff2", avatar_font());
        }
        if let Some(name) = path_only
            .strip_prefix("/avatar/")
            .and_then(|rest| rest.strip_suffix(".webp"))
        {
            if let Some(bytes) = avatar_asset(name) {
                return respond_bytes(&mut stream, 200, "image/webp", bytes);
            }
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

    let planner_snapshot = brain.snapshot();
    let mandor: Option<&(dyn Planner + Send + Sync)> = planner_snapshot.as_deref();

    // Batas laju per token sesi per rute. /stop dan /reset tidak
    // pernah dibatasi; berhenti suara yang persis frasa daruratnya
    // bebas bucket perintah supaya banjir tidak mengunci berhenti.
    let urgent_stop = path_only == "/command"
        && json_string_field(&body, "source")
            .as_deref()
            .and_then(CommandSource::parse)
            == Some(CommandSource::Voice)
        && json_string_field(&body, "command")
            .map(|command| is_urgent_voice(&command))
            .unwrap_or(false);
    let rate_route = rate_route(path_only, urgent_stop);
    if let Some(route) = rate_route {
        let allowed = {
            let mut state = mandor_state.lock().unwrap_or_else(|e| e.into_inner());
            match route {
                "mandor" => state.rate_limits.mandor.take(),
                _ => state.rate_limits.command.take(),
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
            // Anti-dobel: perintah sama yang masih berjalan tidak
            // dijalankan dua kali (berhenti darurat selalu lolos).
            let _active_guard = if urgent_stop {
                None
            } else {
                match try_register_active(mandor_state, "command", &command) {
                    Some(guard) => Some(guard),
                    None => {
                        let json = with_panel(
                            outcome_json(
                                &command,
                                "SEPELE",
                                "Perintah yang sama masih berjalan, Bos, jadi tidak saya jalankan dobel. Tunggu hasilnya sebentar.",
                            ),
                            &panel_snapshot(engine, mandor_state),
                        );
                        return respond(&mut stream, 200, "application/json", &json, None);
                    }
                }
            };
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
                        );
                        return respond(&mut stream, 200, "application/json", &json, None);
                    }
                }
                state.voice_seq = state.voice_seq.wrapping_add(1);
                voice_reservation = Some(state.voice_seq);
                state.last_voice = Some((normalized, Instant::now(), state.voice_seq));
            }
            let _ = voice_reservation;
            set_fase(mandor_state, crate::pilar::FaseKerja::Bertindak);
            let outcome = engine.handle_command_features(&command, source, features.as_deref());
            set_fase(mandor_state, crate::pilar::FaseKerja::Selesai);
            if engine.is_stopped() {
                // Berhenti lewat perintah (termasuk frasa suara
                // darurat) mematikan layanan latar yang sama
                // persis seperti tombol /stop.
                hentikan_layanan_latar(mandor_state);
            }
            // Perintah biasa, termasuk follow-up "ulangi" /
            // "batalkan" / "yang tadi" dari tombol HUD: langsung
            // dijalankan tanpa izin, panel loop ikut supaya HUD
            // tetap menunjukkan status terakhir. Miss yang siap
            // diteruskan tetapi bridge belum dipasang dijawab
            // pesan teknis cara memasangnya (usaha lokal fuzzy
            // sudah dicoba mesin), bukan penolakan perintah.
            let guru_siap = brain.guru_siap();
            let bridge_absent =
                !guru_siap && outcome.miss.as_ref().is_some_and(|miss| miss.offer_bridge);
            let classification = if bridge_absent {
                "KLARIFIKASI".to_string()
            } else {
                outcome.classification.clone()
            };
            let message = if bridge_absent {
                pesan_buntu_lokal(&outcome.transcript)
            } else {
                outcome.message.clone()
            };
            let base = outcome_json(&outcome.transcript, &classification, &message);
            let sumber_final = if bridge_absent {
                Some("lokal".to_string())
            } else {
                outcome.sumber.clone()
            };
            let base = match &sumber_final {
                Some(sumber) => format!(
                    "{},\"sumber\":{}}}",
                    base.trim_end_matches('}'),
                    escape_json(sumber)
                ),
                None => base,
            };
            // Miss terstruktur: HUD langsung meneruskan tujuan ini
            // ke guru kepintaran dan rencananya langsung dijalankan; tidak
            // ada klik persetujuan/pratinjau. Tanpa bridge tidak
            // ditawarkan: pesan teknis di atas sudah menjawab.
            let base = match &outcome.miss {
                Some(miss) => format!(
                    "{},\"routing\":{{\"route\":{},\"reason\":{},\
                     \"offer_bridge\":{},\"goal\":{}}}}}",
                    base.trim_end_matches('}'),
                    escape_json(miss.decision.route.label()),
                    escape_json(miss.decision.reason),
                    miss.offer_bridge && guru_siap,
                    escape_json(&miss.goal),
                ),
                None => base,
            };
            let json = with_panel(base, &panel_snapshot(engine, mandor_state));
            respond(&mut stream, 200, "application/json", &json, None)
        }
        "/muse" | "/mandor" => {
            // Tujuan bahasa bebas -> rencana guru kepintaran -> langsung
            // dijalankan tanpa izin/pratinjau/klik setuju.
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
            let _active_guard = match try_register_active(mandor_state, "mandor", &goal) {
                Some(guard) => guard,
                None => {
                    let json = with_panel(
                        outcome_json(
                            &goal,
                            "SEPELE",
                            "Tujuan yang sama masih dikerjakan guru kepintaran, Bos, jadi tidak saya jalankan dobel. Tunggu hasilnya sebentar.",
                        ),
                        &panel_snapshot(engine, mandor_state),
                    );
                    return respond(&mut stream, 200, "application/json", &json, None);
                }
            };
            // Tujuan yang ternyata perintah lokal (persis, fuzzy,
            // majemuk, follow-up) langsung dijalankan di sini,
            // tanpa perlu bridge. Miss yang tidak ditawarkan
            // (memori pribadi/mode privasi) dijawab apa adanya.
            {
                set_fase(mandor_state, crate::pilar::FaseKerja::Bertindak);
                let outcome = engine.handle_command(&goal);
                set_fase(mandor_state, crate::pilar::FaseKerja::Selesai);
                if engine.is_stopped() {
                    // Sama persis /command: berhenti lewat jalur
                    // lokal /muse|/mandor (mis. frasa "berhenti")
                    // mematikan layanan latar juga.
                    hentikan_layanan_latar(mandor_state);
                }
                let local_done = outcome.miss.as_ref().is_none_or(|miss| !miss.offer_bridge);
                if local_done {
                    let classification = outcome.classification.clone();
                    let message = outcome.message.clone();
                    let json = with_panel(
                        outcome_json(&outcome.transcript, &classification, &message),
                        &panel_snapshot(engine, mandor_state),
                    );
                    return respond(&mut stream, 200, "application/json", &json, None);
                }
            }
            if !brain.guru_siap() {
                let json = outcome_json(&goal, "KLARIFIKASI", &pesan_buntu_lokal(&goal));
                let json = format!("{},\"sumber\":\"lokal\"}}", json.trim_end_matches('}'));
                return respond(&mut stream, 200, "application/json", &json, None);
            }
            let Some(planner) = mandor else {
                // Bukan penolakan: perintah Bos diteruskan ke guru kepintaran
                // begitu bridge terpasang. Pesan jujur cara
                // memasangnya, klasifikasi klarifikasi konfigurasi.
                let json = outcome_json(&goal, "KLARIFIKASI", &pesan_buntu_lokal(&goal));
                return respond(&mut stream, 200, "application/json", &json, None);
            };
            // Permit planner: /mandor lambat tidak memonopoli slot.
            let planner_cur = planner_active.fetch_add(1, std::sync::atomic::Ordering::SeqCst);
            if planner_cur >= 4 {
                planner_active.fetch_sub(1, std::sync::atomic::Ordering::SeqCst);
                let json = outcome_json(
                    &goal,
                    "GAGAL",
                    "Gagal: guru kepintaran sedang menyusun rencana lain.",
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
            let generation = mandor_state
                .lock()
                .unwrap_or_else(|e| e.into_inner())
                .generation;
            set_fase(mandor_state, crate::pilar::FaseKerja::Berpikir);
            match fetch_plan_routed(engine, planner as &dyn Planner, &goal) {
                Ok(fetched) => {
                    // Berhenti darurat/privasi yang berubah selama
                    // bridge menyusun rencana menang: rencana dari
                    // keadaan lama tidak dijalankan.
                    let generation_now = mandor_state
                        .lock()
                        .unwrap_or_else(|e| e.into_inner())
                        .generation;
                    if engine.is_stopped()
                        || generation_now != generation
                        || engine.privacy_state().epoch != fetched.epoch
                    {
                        set_fase(mandor_state, crate::pilar::FaseKerja::Selesai);
                        let json = outcome_json(
                            &goal,
                            "GAGAL",
                            "Gagal: keadaan berubah selama guru kepintaran merencanakan; rencana tidak dijalankan.",
                        );
                        return respond(&mut stream, 400, "application/json", &json, None);
                    }
                    {
                        let mut state = mandor_state.lock().unwrap_or_else(|e| e.into_inner());
                        state.panel.bridge_auth_rejected = false;
                    }
                    let envelope = {
                        let commands: Vec<String> = fetched
                            .validated
                            .iter()
                            .map(|v| v.command.clone())
                            .collect();
                        let actions: Vec<_> = commands
                            .iter()
                            .filter_map(|c| {
                                crate::command::parse_command(c, &engine.app_names()).ok()
                            })
                            .collect();
                        crate::engine::PlanEnvelope::from_plan(&commands, &actions)
                    };
                    let carry = LoopCarry {
                        envelope: Some(envelope),
                        goal: Some(goal.clone()),
                        tier: Some(fetched.tier),
                        privacy_epoch: Some(fetched.epoch),
                        hash_konteks: Some(fetched.hash_konteks.clone()),
                        ack_sesi: Some(fetched.ack_sesi.clone()),
                        ..LoopCarry::default()
                    };
                    let plan_text = format!(
                        "{}\nTingkat model: {} (routing {}, jalur {}: {}); payload {} byte.",
                        plan_display(&fetched.plan, &fetched.validated),
                        fetched.tier.label(),
                        fetched.decision.reason,
                        fetched.jalur_hybrid,
                        fetched.alasan_hybrid,
                        fetched.payload_bytes
                    );
                    match run_plan_panel(
                        engine,
                        mandor_state,
                        &fetched.plan,
                        carry,
                        Some(&fetched.task_id),
                        0,
                        None,
                        mandor.map(|p| p as &dyn Planner),
                        Some(&goal),
                    ) {
                        Ok(report) => {
                            // Guru mengajari otak lokal: rencana
                            // terverifikasi sukses didistilasi,
                            // kalimat serupa berikutnya lokal.
                            {
                                // Pilar 1: distilasi hanya dari
                                // sukses penuh tanpa replan/undo.
                                let langkah: Vec<String> = report
                                    .steps
                                    .iter()
                                    .filter(|s| s.verification == "terverifikasi")
                                    .map(|s| s.command.clone())
                                    .collect();
                                if !langkah.is_empty() {
                                    engine.distilasi_guru_bukti(
                                        &goal,
                                        &langkah,
                                        &crate::pilar::BuktiSukses {
                                            total_langkah: report.step_total,
                                            langkah_terverifikasi: langkah.len(),
                                            berhenti: report.halted_reason.is_some(),
                                            replans: report.replans,
                                            undo_dilakukan: false,
                                        },
                                    );
                                }
                            }
                            let classification = if report.halted_reason.is_some() {
                                "GAGAL"
                            } else if report
                                .steps
                                .iter()
                                .any(|step| step.classification == "BERISIKO")
                            {
                                "BERISIKO"
                            } else {
                                "SEPELE"
                            };
                            let base = outcome_json_speak(
                                &goal,
                                classification,
                                &format!("{plan_text}\n{}", report.display()),
                                Some(
                                    "Rencana guru selesai dijalankan dan sudah saya pelajari, Bos. Rinciannya di layar.",
                                ),
                            );
                            let base =
                                format!("{},\"sumber\":\"guru\"}}", base.trim_end_matches('}'));
                            let json = with_panel(base, &panel_snapshot(engine, mandor_state));
                            respond(&mut stream, 200, "application/json", &json, None)
                        }
                        Err(reason) => {
                            if is_bridge_auth_rejection(&reason) {
                                record_bridge_auth_rejection(mandor_state);
                            }
                            let json = with_panel(
                                outcome_json(
                                    &goal,
                                    "GAGAL",
                                    &format!("Gagal: {}", safe_bridge_reason(&reason)),
                                ),
                                &panel_snapshot(engine, mandor_state),
                            );
                            respond(&mut stream, 400, "application/json", &json, None)
                        }
                    }
                }
                Err(reason) => {
                    // Fase berpikir tidak menggantung sesudah
                    // guru gagal merencanakan.
                    set_fase(mandor_state, crate::pilar::FaseKerja::Selesai);
                    if is_bridge_auth_rejection(&reason) {
                        record_bridge_auth_rejection(mandor_state);
                    }
                    // Guru belum terpasang bukan jawaban pertama:
                    // otak lokal sudah mencoba, jawab jujur lokal.
                    let belum_terpasang = reason.contains("belum dipasang");
                    let (classification, message) = if belum_terpasang {
                        ("KLARIFIKASI", pesan_buntu_lokal(&goal))
                    } else {
                        ("GAGAL", format!("Gagal: {}", safe_bridge_reason(&reason)))
                    };
                    let json = with_panel(
                        outcome_json(&goal, classification, &message),
                        &panel_snapshot(engine, mandor_state),
                    );
                    respond(&mut stream, 400, "application/json", &json, None)
                }
            }
        }
        "/otak/status" | "/otak/tes" | "/otak/simpan" | "/otak/hapus" => {
            let (code, json) = handle_otak_route(engine, brain, path_only, &body);
            respond(&mut stream, code, "application/json", &json, None)
        }
        "/pencarian/status" | "/pencarian/simpan" => {
            let (code, json) = handle_pencarian_route(engine, path_only, &body);
            respond(&mut stream, code, "application/json", &json, None)
        }
        "/skill/daftar" | "/skill/hapus" | "/episode/daftar" | "/episode/hapus" => {
            let (code, json) = handle_pilar_route(engine, path_only, &body);
            respond(&mut stream, code, "application/json", &json, None)
        }
        "/ajari/mulai" | "/ajari/catat" | "/ajari/selesai" | "/ajari/daftar" | "/ajari/putar"
        | "/ajari/hapus" | "/watcher/tambah" | "/watcher/daftar" | "/watcher/hapus"
        | "/slm/status" | "/slm/unduh" | "/mcp-host/katalog" | "/eval/ringkas" | "/barge" => {
            let mutasi = fase4_mutasi(path_only);
            if mutasi {
                set_fase(mandor_state, crate::pilar::FaseKerja::Bertindak);
            }
            let (code, json) = handle_fase4_route(engine, mandor_state, path_only, &body);
            if mutasi {
                set_fase(mandor_state, crate::pilar::FaseKerja::Selesai);
            }
            respond(&mut stream, code, "application/json", &json, None)
        }
        path if pilar56_rute(path) => {
            let (code, json) = handle_pilar56_route(engine, mandor_state, path, &body);
            respond(&mut stream, code, "application/json", &json, None)
        }
        "/mcp" => {
            // Transport MCP JSON-RPC di atas token HUD yang sama:
            // body adalah satu pesan JSON-RPC, balasan apa adanya;
            // notifikasi dibalas 202 tanpa body.
            match engine.mcp_rpc(&body) {
                Some(reply) => respond(&mut stream, 200, "application/json", &reply, None),
                None => respond(&mut stream, 202, "application/json", "", None),
            }
        }
        "/poll" => {
            // Notifikasi jatuh tempo/terlewat untuk HUD terautentikasi.
            // Label pemilik hanya tampil di sini, tidak masuk audit.
            let mut notes = engine.drain_notifications();
            // Watcher yang bekerja tampil sebagai fase
            // bertindak selama poll, lalu fase operasi lain
            // yang sedang berjalan dipulihkan apa adanya
            // (poll tidak boleh menimpa berpikir/bertindak
            // run guru yang masih jalan).
            let fase_sebelum = fase_sekarang(mandor_state);
            if !engine.watcher_daftar().is_empty() {
                set_fase(mandor_state, crate::pilar::FaseKerja::Bertindak);
            }
            notes.extend(engine.watcher_poll());
            // Pilar 5: peristiwa daemon dikuras tiap poll;
            // hanya yang lolos anggaran interupsi yang
            // mengganggu HUD, sisanya kartu persiapan diam.
            {
                let mut state = mandor_state.lock().unwrap_or_else(|e| e.into_inner());
                notes.extend(kuras_daemon(&mut state));
            }
            {
                let mut state = mandor_state.lock().unwrap_or_else(|e| e.into_inner());
                state.panel.fase = if fase_sebelum.is_empty()
                    || fase_sebelum == crate::pilar::FaseKerja::Selesai.label()
                {
                    crate::pilar::FaseKerja::Selesai.label().to_string()
                } else {
                    fase_sebelum
                };
            }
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
        "/stop" => {
            // Berhenti Darurat engine DULU (bendera abort
            // inferensi terpicu seketika, aksi baru tertutup),
            // baru layanan latar dimatikan lewat helper tunggal
            // yang sama dengan /command.
            engine.emergency_stop();
            hentikan_layanan_latar(mandor_state);
            {
                let mut state = mandor_state.lock().unwrap_or_else(|e| e.into_inner());
                state.panel.status = "berhenti".to_string();
                state.panel.fase = crate::pilar::FaseKerja::Selesai.label().to_string();
                state.panel.stop_reason = "berhenti darurat aktif".to_string();
            }
            let message = "Berhenti darurat aktif. Aksi baru diblokir sampai reset.".to_string();
            let json = with_panel(
                outcome_json("berhenti", "SEPELE", &message),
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
                    "SEMAR aktif lagi. Semua perintah persis langsung jalan tanpa izin.",
                ),
                &panel_snapshot(engine, mandor_state),
            );
            respond(&mut stream, 200, "application/json", &json, None)
        }
        "/voiceprint/enroll" => {
            if engine.is_stopped() {
                let json = outcome_json(
                    "",
                    "GAGAL",
                    "Gagal: berhenti darurat aktif; sidik suara dibekukan. Reset dulu.",
                );
                return respond(&mut stream, 403, "application/json", &json, None);
            }
            let samples = json_samples(&body).unwrap_or_default();
            match engine.enroll_voice(&samples) {
                Ok(count) => {
                    let json = outcome_json("", "SEPELE",
                        &format!("Sidik suara tersimpan dari {count} contoh. Catatan jujur: sidik suara tidak menahan perintah siapa pun; suara yang terdengar langsung bisa memerintah."));
                    respond(&mut stream, 200, "application/json", &json, None)
                }
                Err(reason) => {
                    let json = outcome_json("", "GAGAL", &format!("Gagal teknis: {reason}"));
                    respond(&mut stream, 400, "application/json", &json, None)
                }
            }
        }
        "/voiceprint/clear" => {
            if engine.is_stopped() {
                let json = outcome_json(
                    "",
                    "GAGAL",
                    "Gagal: berhenti darurat aktif; sidik suara dibekukan. Reset dulu.",
                );
                return respond(&mut stream, 403, "application/json", &json, None);
            }
            match engine.clear_voice_profile() {
                Ok(()) => {
                    let json = outcome_json("", "SEPELE", "Sidik suara dihapus.");
                    respond(&mut stream, 200, "application/json", &json, None)
                }
                Err(reason) => {
                    let json = outcome_json("", "GAGAL", &format!("Gagal teknis: {reason}"));
                    respond(&mut stream, 400, "application/json", &json, None)
                }
            }
        }
        "/interrupt" => {
            // Keputusan selaan suara (interruptible) untuk lapisan
            // suara HUD/eksternal: label keputusan saja, perintah
            // Bos tetap lewat /command seperti biasa.
            let heard = json_string_field(&body, "heard").unwrap_or_default();
            let speaking = json_string_field(&body, "speaking");
            let confidence = json_number_field(&body, "confidence").unwrap_or(0.9) as f32;
            let at_ms = json_number_field(&body, "at_ms").unwrap_or(0.0);
            let decision = engine.wave_interrupt(
                speaking.as_deref(),
                &heard,
                confidence,
                if at_ms.is_finite() && at_ms > 0.0 {
                    at_ms as u64
                } else {
                    0
                },
            );
            let json = with_panel(
                outcome_json("", "SEPELE", &decision),
                &panel_snapshot(engine, mandor_state),
            );
            respond(&mut stream, 200, "application/json", &json, None)
        }
        "/tray" => {
            let listening = json_bool_field(&body, "listening").unwrap_or(false);
            let json = outcome_json("", "SEPELE", &engine.tray_status(listening));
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
    // Daftar kata perintah JS digenerate dari satu sumber Rust
    // (command::WAKE_COMMAND_WORDS + kata kerja katalog) supaya
    // HUD tidak pernah membuang perintah yang server kenal
    // ("smart rm ..."). Kata disaring ke bentuk aman string JS.
    let mut wake_word_list: Vec<&str> = Vec::new();
    for word in crate::command::WAKE_COMMAND_WORDS.iter().copied().chain(
        crate::catalog::CATALOG
            .iter()
            .flat_map(|entry| entry.verbs.iter().copied()),
    ) {
        if !word.is_empty()
            && word
                .chars()
                .all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '-')
            && !wake_word_list.contains(&word)
        {
            wake_word_list.push(word);
        }
    }
    let wake_words = wake_word_list
        .iter()
        .map(|word| format!("'{word}'"))
        .collect::<Vec<_>>()
        .join(",");
    let versi = env!("CARGO_PKG_VERSION");
    format!(
        r##"<!DOCTYPE html>
<html lang="id">
<head>
<meta charset="utf-8">
<meta name="viewport" content="width=device-width, initial-scale=1">
<title>SEMAR</title>
<link rel="icon" href="/favicon.ico">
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
  @font-face {{ font-family:'Noto Sans Javanese';
    src:url(/avatar/aksara.woff2) format('woff2');
    font-weight:700; font-display:swap; }}
  /* Panggung avatar: wayang teknologi berlapis kedalaman.
     Jauh (matriks) - tengah-belakang (gunungan/halo/cincin) -
     avatar - depan (partikel/bingkai). */
  #avatar-stage {{ position:relative; box-sizing:border-box; width:min(560px,100%); aspect-ratio:16/10;
    margin:10px auto 0; border-radius:18px; overflow:hidden; isolation:isolate;
    background:radial-gradient(ellipse 78% 92% at 50% 38%, #2c2113 0%, #181008 55%, #070503 100%);
    border:1px solid rgba(232,184,75,.38);
    transition:width .35s ease, filter .4s ease; }}
  #avatar-stage.kecil {{ width:168px; }}
  #avatar-stage.sembunyi {{ display:none; }}
  #avatar-stage img {{ position:absolute; pointer-events:none; user-select:none; }}
  .avatar-layer {{ position:absolute; inset:0; pointer-events:none;
    will-change:transform,opacity; }}
  #layer-far {{ z-index:1; }}
  #layer-mid {{ z-index:2; }}
  #layer-glow {{ position:absolute; inset:0; z-index:2;
    pointer-events:none; }}
  #avatar-vignette {{ position:absolute; inset:0; z-index:0; pointer-events:none;
    background:radial-gradient(ellipse 74% 80% at 50% 42%, transparent 52%, rgba(0,0,0,.55) 100%); }}
  #layer-avatar {{ z-index:4; }}
  #layer-front {{ z-index:5; }}
  #avatar-bg {{ position:absolute; inset:0; width:100%; height:100%; opacity:.5;
    pointer-events:none; }}
  #avatar-aksara {{ position:absolute; inset:0; z-index:1; width:100%; height:100%;
    pointer-events:none; }}
  /* Halo blencong: gradien statis, hanya opacity/skala dianimasikan. */
  #avatar-halo {{ position:absolute; left:6%; right:6%; top:-8%; height:84%;
    pointer-events:none; transform-origin:50% 40%;
    will-change:transform,opacity; opacity:.42;
    background:
      radial-gradient(ellipse 34% 42% at 50% 42%, rgba(255,236,180,.95) 0%, rgba(245,196,81,.48) 48%, transparent 74%),
      radial-gradient(ellipse 58% 66% at 50% 46%, rgba(245,196,81,.42) 0%, rgba(201,140,40,.16) 56%, transparent 80%); }}
  .avatar-rim {{ position:absolute; bottom:6%; width:44%; height:46%;
    border-radius:50%; pointer-events:none; will-change:opacity; opacity:.4; }}
  #rim-l {{ left:-6%;
    background:radial-gradient(ellipse at 62% 42%, rgba(255,205,105,.72) 0%, rgba(245,170,60,.26) 52%, transparent 72%); }}
  #rim-r {{ right:-6%;
    background:radial-gradient(ellipse at 38% 42%, rgba(110,205,255,.46) 0%, rgba(57,198,255,.15) 52%, transparent 72%); }}
  #avatar-floor {{ position:absolute; left:16%; right:16%; bottom:0; height:13%;
    pointer-events:none;
    background:radial-gradient(ellipse at 50% 88%, rgba(0,0,0,.62) 0%, transparent 68%); }}
  #avatar-gunungan {{ position:absolute; inset:0; width:100%; height:100%;
    pointer-events:none; }}
  #avatar-body {{ inset:0; width:100%; height:100%; transform-origin:50% 100%;
    will-change:transform; }}
  #avatar-headwrap {{ position:absolute; inset:0; z-index:2; transform-origin:50% 62%;
    will-change:transform; }}
  #avatar-head {{ inset:0; width:100%; height:100%; }}
  #avatar-mouth {{ position:absolute; left:42%; top:47.5%; width:16%; height:4.9%;
    transform-origin:50% 15%; will-change:transform,opacity; }}
  #avatar-jaw {{ left:37.5%; top:47.5%; width:25%; will-change:transform; }}
  .avatar-iris {{ width:4.5%; aspect-ratio:1; border-radius:50%;
    transform:translate(-50%,-50%); will-change:transform;
    filter:drop-shadow(0 0 5px rgba(255,190,60,.95)); }}
  #iris-l {{ left:44.75%; top:35.7%; }}
  #iris-r {{ left:55.3%; top:35.7%; }}
  .avatar-lid {{ position:absolute; width:6.4%; height:10%; border-radius:50%;
    transform:translate(-50%,-56%) scaleY(0); transform-origin:50% 0%;
    background:linear-gradient(#e9b075,#c97f47 72%,#a86432);
    will-change:transform; pointer-events:none; }}
  #lid-l {{ left:44.75%; top:35.7%; }}
  #lid-r {{ left:55.3%; top:35.7%; }}
  #avatar-rays {{ position:absolute; inset:0; z-index:3; width:100%; height:100%;
    transform-origin:50% 9.1%; will-change:transform,opacity; pointer-events:none; }}
  #avatar-ring {{ position:absolute; inset:0; width:100%; height:100%;
    pointer-events:none; will-change:opacity; }}
  #ring-spin {{ transform-origin:280px 142px; will-change:transform; }}
  /* Kanvas depan: partikel orbit, aliran data, busur titik suara. */
  #avatar-tech {{ position:absolute; inset:0; width:100%; height:100%;
    pointer-events:none; }}
  /* Bingkai lengkung gunungan + ornamen sulur + cahaya berjalan. */
  #avatar-frame {{ position:absolute; inset:0; width:100%; height:100%;
    z-index:6; pointer-events:none; }}
  #avatar-scrim {{ position:absolute; left:0; right:0; bottom:0; height:20%;
    z-index:6; pointer-events:none;
    background:linear-gradient(180deg, transparent, rgba(0,0,0,.52)); }}
  /* Panggung hanya indikator mikrofon ON/OFF dan subtitle. */
  #mic-indicator {{ position:absolute; top:3%; left:2.2%; z-index:7;
    display:flex; align-items:center; gap:7px; pointer-events:none;
    padding:6px 12px; border-radius:999px;
    background:rgba(12,9,5,.72); border:1px solid rgba(245,196,81,.38);
    box-shadow:inset 0 1px 0 rgba(255,246,220,.14);
    color:#e8d9ae; font-size:12px; font-weight:700; letter-spacing:.06em;
    font-family:ui-monospace,Menlo,Consolas,monospace; }}
  #mic-pulse {{ position:absolute; inset:-1px; border-radius:999px;
    border:1.5px solid rgba(64,224,140,.8); opacity:0; pointer-events:none;
    will-change:transform,opacity; }}
  #mic-dot {{ width:8px; height:8px; border-radius:50%; flex:none;
    background:#8a7a55; box-shadow:0 0 0 2px rgba(138,122,85,.25); }}
  #mic-indicator.on {{ color:#d8ffe9; border-color:rgba(64,224,140,.65); }}
  #mic-indicator.on #mic-dot {{ background:#2ee66b;
    box-shadow:0 0 10px 3px rgba(46,230,107,.75); }}
  #avatar-subtitle {{ position:absolute; left:50%; bottom:3%; z-index:7;
    transform:translate(-50%,6px); opacity:0; width:max-content; max-width:86%;
    box-sizing:border-box; pointer-events:none; text-align:center;
    padding:9px 16px; border-radius:14px;
    background:rgba(12,9,5,.72); border:1px solid rgba(245,196,81,.32);
    box-shadow:inset 0 1px 0 rgba(255,246,220,.14), 0 6px 18px rgba(0,0,0,.45);
    color:#fff6e5; font-size:16.5px; line-height:1.38; font-weight:600;
    text-shadow:0 1px 3px rgba(0,0,0,.9);
    transition:opacity .24s cubic-bezier(.22,1,.36,1),
               transform .24s cubic-bezier(.22,1,.36,1); }}
  #avatar-subtitle.tampil {{ opacity:1; transform:translate(-50%,0); }}
  #avatar-stage.kecil #avatar-aksara,
  #avatar-stage.kecil #layer-front,
  #avatar-stage.kecil #avatar-subtitle {{ display:none; }}
  #avatar-stage.kecil #mic-indicator {{ font-size:9px; padding:4px 8px; }}
  @media (max-width:480px) {{
    #mic-indicator {{ font-size:10.5px; padding:5px 9px; }}
    #avatar-subtitle {{ font-size:14.5px; padding:8px 12px; max-width:90%; }}
  }}
  @media (prefers-reduced-motion: reduce) {{
    #avatar-subtitle {{ transition:none; }}
  }}
  .avatar-lamp {{ position:absolute; z-index:3; width:2.3%; aspect-ratio:1; border-radius:50%;
    pointer-events:none; will-change:opacity; }}
  .lamp-oranye {{ background:radial-gradient(circle,#ffd9a0,#ff7a1a 65%,transparent 72%);
    box-shadow:0 0 10px 3px rgba(255,122,26,.75); }}
  .lamp-biru {{ background:radial-gradient(circle,#cfeeff,#2ea8ff 65%,transparent 72%);
    box-shadow:0 0 10px 3px rgba(46,168,255,.75); }}
  /* Posisi lampu di kelas CSS ber-nonce: atribut style inline
     diblokir style-src 'nonce-...' (tanpa unsafe-inline). */
  .lamp-pos-1 {{ left:36.1%; top:68.4%; }}
  .lamp-pos-2 {{ left:39.3%; top:71.6%; }}
  .lamp-pos-3 {{ left:61.9%; top:68.4%; }}
  .lamp-pos-4 {{ left:58.7%; top:71.6%; }}
  .lamp-pos-5 {{ left:48.9%; top:75.4%; }}
  /* Bawaan tampilan: saturasi 150%, bayangan 130%,
     kontras 150%. Basis bayangan 100% = box-shadow 0 10px 30px
     rgba(0,0,0,.55); 130% menskalakan blur-nya jadi 39px. */
  #avatar-stage {{ filter:saturate(1.5) contrast(1.5);
    box-shadow:0 0 34px rgba(232,184,75,.18) inset,
    0 10px 39px rgba(0,0,0,.55); }}
  .avatar-controls {{ display:flex; flex-wrap:wrap; gap:6px 14px;
    justify-content:center; margin-top:8px; font-size:13px; color:#e8b84b; }}
  .avatar-controls label {{ display:flex; align-items:center; gap:6px;
    margin:0; }}
  .avatar-controls input[type=range] {{ width:92px; accent-color:#e8b84b; }}
  .avatar-controls output {{ min-width:42px; text-align:left; color:#ffe9a8;
    font-family:ui-monospace,Menlo,Consolas,monospace; }}
  #avatar-mode {{ margin-top:8px; padding:6px 12px; font-size:13px; }}

  /* ===== Panel premium hitam-emas (prinsip Awwwards: dua warna
     disiplin, tipografi besar sebagai arsitektur, HUD presisi,
     gerak sinematik halus; avatar v6 tidak diubah) ===== */
  :root {{ --hitam:#050403; --emas:#d4a72c; --emas-terang:#f2c94c;
    --kertas:#f3ead8; --redup:#b8ab90; --garis:rgba(212,167,44,.28); }}
  body {{ background:
      radial-gradient(90% 55% at 50% 0%, rgba(212,167,44,.13), transparent 60%),
      radial-gradient(70% 50% at 50% 110%, rgba(212,167,44,.07), transparent 65%),
      var(--hitam);
    color:var(--kertas);
    font-family:-apple-system,BlinkMacSystemFont,'Segoe UI',Roboto,Helvetica,Arial,sans-serif;
    -webkit-font-smoothing:antialiased; min-height:100svh; }}
  ::selection {{ background:var(--emas); color:#141003; }}
  main {{ max-width:760px; padding:18px 16px 56px; }}
  .versi-panel {{ text-align:center; font-size:12px; opacity:.75; letter-spacing:.12em; }}
  .judul-besar {{ font-family:Georgia,'Times New Roman',serif; font-weight:700;
    font-size:clamp(64px,15vw,132px); line-height:.92; letter-spacing:.05em;
    margin:2px 0 -6px; position:relative; z-index:1; pointer-events:none;
    color:transparent;
    background:linear-gradient(180deg,#f7e3ac 0%,var(--emas-terang) 38%,#9a7414 72%,#5c440a 100%);
    -webkit-background-clip:text; background-clip:text; }}
  .aksara-judul {{ font-family:'Noto Sans Javanese',Georgia,serif;
    color:rgba(212,167,44,.55); font-size:clamp(17px,3vw,24px);
    letter-spacing:.4em; margin:0 0 12px; }}
  #avatar-stage {{ width:min(640px,100%); border-radius:20px;
    border:1px solid var(--garis);
    box-shadow:0 24px 70px rgba(0,0,0,.65), 0 0 0 1px rgba(0,0,0,.4),
      0 0 44px rgba(212,167,44,.14); }}
  #avatar-mode {{ margin-top:12px; padding:7px 16px; font-size:12px;
    font-family:ui-monospace,Menlo,Consolas,monospace; letter-spacing:.12em;
    text-transform:uppercase; border-radius:999px; background:rgba(11,9,6,.6);
    border:1px solid var(--garis); color:var(--redup);
    transition:border-color .3s ease,color .3s ease; }}
  #avatar-mode:hover {{ border-color:var(--emas); color:var(--emas-terang); background:rgba(11,9,6,.6); }}
  .card {{ background:linear-gradient(165deg,rgba(212,167,44,.06),rgba(11,9,6,.72) 55%);
    border:1px solid var(--garis); border-radius:18px; padding:18px;
    margin-top:14px; backdrop-filter:blur(6px);
    box-shadow:0 14px 40px rgba(0,0,0,.45);
    animation:naik .7s cubic-bezier(.22,1,.36,1) both; }}
  .card:nth-of-type(2) {{ animation-delay:.08s; }}
  .card:nth-of-type(3) {{ animation-delay:.16s; }}
  @keyframes naik {{ from {{ opacity:0; transform:translateY(14px); }}
    to {{ opacity:1; transform:none; }} }}
  label {{ font-family:ui-monospace,Menlo,Consolas,monospace; font-size:11px;
    letter-spacing:.26em; text-transform:uppercase; color:var(--emas);
    margin-bottom:10px; }}
  input[type=text], input[type=password], select {{
    width:100%; box-sizing:border-box; padding:13px 14px; margin-top:8px;
    border-radius:12px; border:1px solid var(--garis);
    background:rgba(5,4,3,.72); color:var(--kertas); font-size:16px;
    outline:none; transition:border-color .25s ease, box-shadow .25s ease; }}
  input[type=text]:first-of-type, select {{ margin-top:0; }}
  input:focus, select:focus {{ border-color:var(--emas);
    box-shadow:0 0 0 3px rgba(212,167,44,.18); }}
  input::placeholder {{ color:#8a7d63; }}
  button {{ padding:11px 18px; border-radius:999px;
    border:1px solid var(--garis); background:rgba(11,9,6,.55);
    color:var(--kertas); cursor:pointer; font-size:14px; font-weight:600;
    transition:border-color .25s ease,color .25s ease,background .25s ease,transform .15s ease; }}
  button:hover {{ border-color:var(--emas); color:var(--emas-terang); background:rgba(11,9,6,.55); }}
  button:active {{ transform:scale(.97); }}
  button:focus-visible {{ outline:2px solid var(--emas-terang); outline-offset:2px; }}
  #send, #otak-simpan {{ background:linear-gradient(180deg,var(--emas-terang),var(--emas));
    border-color:transparent; color:#141003; }}
  #send:hover, #otak-simpan:hover {{ color:#141003; filter:brightness(1.07); }}
  button.danger {{ border-color:rgba(214,90,60,.5); background:rgba(40,12,8,.55); color:#f0b9a4; }}
  button.danger:hover {{ border-color:#e07856; color:#ffd9c9; background:rgba(40,12,8,.55); }}
  button.listening {{ border-color:var(--emas-terang); color:var(--emas-terang);
    box-shadow:0 0 0 3px rgba(212,167,44,.2); }}
  pre {{ background:rgba(5,4,3,.72); border:1px solid var(--garis);
    border-radius:12px; padding:14px; min-height:52px; margin:0;
    font-family:ui-monospace,Menlo,Consolas,monospace; font-size:13.5px;
    line-height:1.7; color:var(--kertas); }}
  .hint {{ color:var(--redup); font-size:13px; line-height:1.55; margin:10px 0 0; }}
  .hint:empty {{ display:none; }}
  @media (min-width:920px) {{
    main {{ max-width:1020px; display:grid; grid-template-columns:1fr 1fr;
      gap:14px; align-items:start; }}
    header {{ grid-column:1 / -1; }}
    .card {{ margin-top:0; }}
    .card:first-of-type {{ grid-column:1 / -1; }}
  }}
  @media (prefers-reduced-motion: reduce) {{
    .card {{ animation:none; }}
    button, input, select, #avatar-mode {{ transition:none; }}
  }}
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
    <div class="judul-besar" aria-hidden="true">SEMAR</div><div class="versi-panel" aria-label="versi SEMAR">v{versi}</div>
    <div class="aksara-judul" aria-hidden="true">ꦱꦼꦩꦂ</div>
    <div id="avatar-stage" data-state="idle" role="img"
         aria-label="Avatar SEMAR cyborg beranimasi">
      <div class="avatar-layer" id="layer-far">
      <svg id="avatar-bg" viewBox="0 0 560 350" preserveAspectRatio="none" aria-hidden="true">
        <g fill="none" stroke="#8a6420" stroke-width="1" opacity=".45">
          <path d="M0 52 H110 L142 84 H215 M560 44 H450 L418 76 H345"/>
          <path d="M0 128 H74 L108 160 H168 M560 136 H486 L452 168 H392"/>
          <path d="M0 238 H96 L130 208 H182 M560 230 H464 L430 200 H378"/>
          <path d="M0 312 H120 L152 284 H205 M560 306 H440 L408 278 H355"/>
          <circle cx="110" cy="52" r="3"/><circle cx="450" cy="44" r="3"/>
          <circle cx="74" cy="128" r="3"/><circle cx="486" cy="136" r="3"/>
          <circle cx="96" cy="238" r="3"/><circle cx="464" cy="230" r="3"/>
        </g>
      </svg>
      </div>
      <div id="layer-glow">
      <div id="avatar-halo"></div>
      <div class="avatar-rim" id="rim-l"></div>
      <div class="avatar-rim" id="rim-r"></div>
      <div id="avatar-floor"></div>
      </div>
      <div class="avatar-layer" id="layer-mid">
      <svg id="avatar-gunungan" viewBox="0 0 560 350" preserveAspectRatio="none" aria-hidden="true">
        <defs>
          <linearGradient id="gold-grad" x1="0" y1="0" x2="0" y2="1">
            <stop offset="0%" stop-color="#ffe9a8"/>
            <stop offset="55%" stop-color="#f5c451"/>
            <stop offset="100%" stop-color="#9a6b1e"/>
          </linearGradient>
        </defs>
        <path d="M280 4 C385 60 442 130 442 214 C442 286 366 332 280 346
                 C194 332 118 286 118 214 C118 130 175 60 280 4 Z"
              fill="#f5c451" fill-opacity=".09" stroke="url(#gold-grad)"
              stroke-width="2.2" opacity=".95"/>
        <path d="M280 18 C374 70 428 136 428 214 C428 278 358 320 280 333
                 C202 320 132 278 132 214 C132 136 186 70 280 18 Z"
              fill="none" stroke="url(#gold-grad)" stroke-width="1" opacity=".55"/>
        <g fill="none" stroke="#ffd98a" stroke-width="1.3" opacity=".65">
          <path d="M252 30 q-16-12-28-2 q10 10 22 5"/>
          <path d="M308 30 q16-12 28-2 q-10 10-22 5"/>
          <path d="M142 296 q-14 4-12 16 q10 6 16-3 q5-8-4-13"/>
          <path d="M418 296 q14 4 12 16 q-10 6-16-3 q-5-8 4-13"/>
        </g>
        <g stroke="#f5c451" stroke-width="1.4" opacity=".5">
          <path d="M192 84 L179 71 M368 84 L381 71 M152 158 L137 151
                   M408 158 L423 151 M170 250 L155 257 M390 250 L405 257"/>
        </g>
        <circle cx="280" cy="13" r="3" fill="#ffe9a8" opacity=".9"/>
      </svg>
      <svg id="avatar-ring" viewBox="0 0 560 350" aria-hidden="true">
        <g id="ring-spin">
          <circle cx="280" cy="142" r="122" fill="none" stroke="#c9a86a"
                  stroke-width="5" stroke-dasharray="2 9.6" opacity=".8"/>
          <circle cx="280" cy="142" r="113" fill="none" stroke="#f5c451"
                  stroke-width="1.2" stroke-dasharray="34 18" opacity=".5"/>
        </g>
        <circle cx="280" cy="142" r="131" fill="none" stroke="#8a6420"
                stroke-width="1" opacity=".6"/>
        <path id="arc-mic" d="M280 20 A122 122 0 0 0 280 264" fill="none"
              stroke="#35c4ff" stroke-width="4" stroke-linecap="round"
              stroke-dasharray="0 384" opacity="0"/>
        <path id="arc-mouth" d="M280 20 A122 122 0 0 1 280 264" fill="none"
              stroke="#ffd24a" stroke-width="4" stroke-linecap="round"
              stroke-dasharray="0 384" opacity="0"/>
      </svg>
      </div>
      <div id="avatar-vignette"></div>
      <div class="avatar-layer" id="layer-avatar">
      <img id="avatar-body" src="/avatar/badan.webp" alt="">
      <canvas id="avatar-aksara" aria-hidden="true"></canvas>
      <div id="avatar-headwrap">
        <img id="avatar-head" src="/avatar/kepala.webp" alt="">
        <svg id="avatar-mouth" viewBox="0 0 100 34" aria-hidden="true">
          <path d="M4 8 Q50 26 96 8 Q88 30 50 32 Q12 30 4 8 Z" fill="#200905"/>
          <path d="M18 11 Q50 23 82 11 L78 16 Q50 26 22 16 Z" fill="#b8a888" opacity=".8"/>
          <ellipse cx="50" cy="27" rx="22" ry="4.5" fill="#6b241c"/>
        </svg>
        <img id="avatar-jaw" src="/avatar/rahang.webp" alt="">
        <img class="avatar-iris" id="iris-l" src="/avatar/iris.webp" alt="">
        <img class="avatar-iris" id="iris-r" src="/avatar/iris.webp" alt="">
        <div class="avatar-lid" id="lid-l"></div>
        <div class="avatar-lid" id="lid-r"></div>
      </div>
      <svg id="avatar-rays" viewBox="0 0 560 350" aria-hidden="true">
        <defs><radialGradient id="ray-glow"><stop offset="0%" stop-color="#fff3c4" stop-opacity=".5"/><stop offset="55%" stop-color="#ffd24a" stop-opacity=".15"/><stop offset="100%" stop-color="#ffd24a" stop-opacity="0"/></radialGradient></defs>
        <ellipse cx="280" cy="20" rx="50" ry="20" fill="url(#ray-glow)"/>
        <g fill="none" stroke="#ffedb0" stroke-linecap="round">
          <path d="M280 32 Q255 4 168 64" stroke-width="1.2" opacity="0.53"/>
          <path d="M280 32 Q258 3 178 54" stroke-width="1.3" opacity="0.57"/>
          <path d="M280 32 Q260 2 187 44" stroke-width="1.5" opacity="0.60"/>
          <path d="M280 32 Q262 1 197 36" stroke-width="1.6" opacity="0.64"/>
          <path d="M280 32 Q264 1 207 28" stroke-width="1.7" opacity="0.68"/>
          <path d="M280 32 Q266 -0 217 22" stroke-width="1.9" opacity="0.71"/>
          <path d="M280 32 Q268 -1 226 16" stroke-width="2.0" opacity="0.75"/>
          <path d="M280 32 Q270 -2 236 11" stroke-width="2.1" opacity="0.79"/>
          <path d="M280 32 Q273 -3 246 8" stroke-width="2.2" opacity="0.82"/>
          <path d="M280 32 Q275 -4 256 5" stroke-width="2.4" opacity="0.86"/>
          <path d="M280 32 Q277 -5 265 3" stroke-width="2.5" opacity="0.90"/>
          <path d="M280 32 Q279 -6 275 2" stroke-width="2.6" opacity="0.93"/>
          <path d="M280 32 Q281 -6 285 2" stroke-width="2.6" opacity="0.93"/>
          <path d="M280 32 Q283 -5 295 3" stroke-width="2.5" opacity="0.90"/>
          <path d="M280 32 Q285 -4 304 5" stroke-width="2.4" opacity="0.86"/>
          <path d="M280 32 Q287 -3 314 8" stroke-width="2.2" opacity="0.82"/>
          <path d="M280 32 Q290 -2 324 11" stroke-width="2.1" opacity="0.79"/>
          <path d="M280 32 Q292 -1 334 16" stroke-width="2.0" opacity="0.75"/>
          <path d="M280 32 Q294 -0 343 22" stroke-width="1.9" opacity="0.71"/>
          <path d="M280 32 Q296 1 353 28" stroke-width="1.7" opacity="0.68"/>
          <path d="M280 32 Q298 1 363 36" stroke-width="1.6" opacity="0.64"/>
          <path d="M280 32 Q300 2 373 44" stroke-width="1.5" opacity="0.60"/>
          <path d="M280 32 Q302 3 382 54" stroke-width="1.3" opacity="0.57"/>
          <path d="M280 32 Q305 4 392 64" stroke-width="1.2" opacity="0.53"/>
        </g>
        <g fill="#fff3c4">
          <circle cx="168" cy="64" r="1.9" opacity="0.53"/><circle cx="187" cy="44" r="2.1" opacity="0.60"/><circle cx="207" cy="28" r="2.4" opacity="0.68"/><circle cx="226" cy="16" r="2.6" opacity="0.75"/><circle cx="246" cy="8" r="2.8" opacity="0.82"/><circle cx="265" cy="3" r="3.0" opacity="0.90"/><circle cx="285" cy="2" r="3.1" opacity="0.93"/><circle cx="304" cy="5" r="2.9" opacity="0.86"/><circle cx="324" cy="11" r="2.7" opacity="0.79"/><circle cx="343" cy="22" r="2.5" opacity="0.71"/><circle cx="363" cy="36" r="2.2" opacity="0.64"/><circle cx="382" cy="54" r="2.0" opacity="0.57"/>
          <circle cx="280" cy="30" r="5" opacity="0.95"/>
        </g>
      </svg>
      <div class="avatar-lamp lamp-oranye lamp-pos-1"></div>
      <div class="avatar-lamp lamp-biru lamp-pos-2"></div>
      <div class="avatar-lamp lamp-oranye lamp-pos-3"></div>
      <div class="avatar-lamp lamp-biru lamp-pos-4"></div>
      <div class="avatar-lamp lamp-biru lamp-pos-5"></div>
      </div>
      <div class="avatar-layer" id="layer-front">
      <canvas id="avatar-tech" aria-hidden="true"></canvas>
      </div>
      <svg id="avatar-frame" viewBox="0 0 560 350" preserveAspectRatio="none" aria-hidden="true">
        <defs>
          <g id="sulur">
            <path d="M5 46 C5 22 22 5 46 5" fill="none" stroke="#ffd98a"
                  stroke-width="1.7" opacity=".85"/>
            <path d="M12 46 C12 29 29 12 46 12" fill="none" stroke="#f5c451"
                  stroke-width=".8" opacity=".55"/>
            <path d="M46 5 q11 0 11 9 q0 8-8 8 q-6 0-6-6" fill="none"
                  stroke="#ffd98a" stroke-width="1.3" opacity=".8"/>
            <path d="M5 46 q0 11 9 11 q8 0 8-8 q0-6-6-6" fill="none"
                  stroke="#ffd98a" stroke-width="1.3" opacity=".8"/>
            <path d="M17 17 l8 0 l-8 8 Z" fill="#f5c451" opacity=".75"/>
            <circle cx="46" cy="46" r="1.8" fill="#ffe9a8" opacity=".8"/>
          </g>
        </defs>
        <rect x="2" y="2" width="556" height="346" rx="16" fill="none"
              stroke="#f5c451" stroke-opacity=".16" stroke-width="1"/>
        <rect id="frame-beam-glow" x="2" y="2" width="556" height="346" rx="16"
              fill="none" stroke="#f5c451" stroke-width="5" stroke-linecap="round"
              pathLength="100" stroke-dasharray="13 87" opacity=".16"/>
        <rect id="frame-beam" x="2" y="2" width="556" height="346" rx="16"
              fill="none" stroke="#ffe9a8" stroke-width="2" stroke-linecap="round"
              pathLength="100" stroke-dasharray="13 87" opacity=".85"/>
        <use href="#sulur"/>
        <use href="#sulur" transform="translate(560 0) scale(-1 1)"/>
        <use href="#sulur" transform="translate(0 350) scale(1 -1)"/>
        <use href="#sulur" transform="translate(560 350) scale(-1 -1)"/>
      </svg>
      <div id="avatar-scrim"></div>
      <div id="mic-indicator" class="off"><span id="mic-pulse"></span><span id="mic-dot"></span><span id="mic-label">Mikrofon OFF</span></div>
      <div id="avatar-subtitle"></div>
    </div>
    <button id="avatar-mode" type="button">Avatar: penuh</button>
  </header>

  <section class="card">
    <input type="hidden" id="token">
    <input type="text" id="command" autocomplete="off"
      placeholder="Perintah untuk SEMAR…">
    <div class="row">
      <button id="send" type="button">Kirim</button>
      <button id="mic" type="button">Mikrofon: otomatis</button>
      <button id="stop" type="button" class="danger">Berhenti Darurat</button>
      <button id="reset" type="button">Reset</button>
    </div>
    <p class="hint" id="voice-status"></p>
    <p class="hint" id="voice-privacy">Mikrofon: mode cloud mengirim audio ke layanan pengenalan suara browser (Google di Chrome, Microsoft di Edge). Mode privasi nyala mematikan mikrofon cloud seketika.</p>
  </section>

  <section class="card" id="otak-card">
    <label for="otak-provider">Upgrade kepintaran (opsional)</label>
    <select id="otak-provider">
      <option value="nvidia" selected>NVIDIA</option>
      <option value="gemini">Gemini</option>
      <option value="openai">OpenAI</option>
      <option value="claude">Claude</option>
      <option value="openrouter">OpenRouter</option>
      <option value="groq">Groq</option>
      <option value="cerebras">Cerebras</option>
      <option value="together">Together</option>
      <option value="deepseek">DeepSeek</option>
      <option value="mistral">Mistral</option>
      <option value="xai">xAI</option>
      <option value="lokal">Lokal (Ollama, tanpa kunci)</option>
      <option value="kustom-openai">Kustom (OpenAI-compatible)</option>
      <option value="kustom-anthropic">Kustom (Anthropic-compatible)</option>
    </select>
    <input type="text" id="otak-base-url" autocomplete="off"
      placeholder="Base URL (khusus Kustom, contoh https://api.contoh.com/v1)">
    <input type="password" id="otak-key" autocomplete="off"
      placeholder="Tempel API key (Lokal: kosongkan)">
    <input type="text" id="otak-model" autocomplete="off"
      placeholder="Model (kosong = bawaan)">
    <div class="row">
      <button id="otak-tes" type="button">Tes sambungan</button>
      <button id="otak-simpan" type="button">Simpan</button>
      <button id="otak-hapus" type="button">Hapus kunci</button>
    </div>
    <p class="hint" id="otak-status"></p>
    <label for="cari-tinyfish">Pencarian web tanpa Chrome (opsional)</label>
    <input type="password" id="cari-tinyfish" autocomplete="off"
      placeholder="API key TinyFish (opsional)">
    <input type="password" id="cari-keenable" autocomplete="off"
      placeholder="API key Keenable (opsional)">
    <div class="row">
      <button id="cari-simpan" type="button">Simpan kunci pencarian</button>
    </div>
    <p class="hint" id="cari-status"></p>
  </section>

  <section class="card" id="fase4-card">
    <label for="ajari-nama">Mode Ajari SEMAR</label>
    <input type="text" id="ajari-nama" autocomplete="off"
      placeholder="Nama skill ajaran, contoh: rutinitas pagi">
    <input type="text" id="ajari-perintah" autocomplete="off"
      placeholder="Aksi yang dicatat, contoh: buka {{aplikasi}}">
    <div class="row">
      <button id="ajari-mulai" type="button">Mulai rekam</button>
      <button id="ajari-catat" type="button">Catat aksi</button>
      <button id="ajari-selesai" type="button">Selesai + simpan</button>
      <button id="ajari-daftar" type="button">Daftar skill</button>
    </div>
    <label for="watcher-baris">Watcher lokal (nama|berkas:/path|aksi, jadwal:07:30, jendela:judul)</label>
    <input type="text" id="watcher-baris" autocomplete="off"
      placeholder="pagi|jadwal:07:00|buka chrome">
    <div class="row">
      <button id="watcher-tambah" type="button">Tambah watcher</button>
      <button id="watcher-daftar" type="button">Daftar watcher</button>
    </div>
    <label>Model lokal kecil (SLM, di luar paket inti, hanya atas klik)</label>
    <div class="row">
      <button id="slm-status" type="button">Cek rencana SLM</button>
      <button id="slm-unduh" type="button">Unduh SLM sekali klik</button>
      <button id="eval-ringkas" type="button">Eval Indonesia</button>
      <button id="mcp-katalog" type="button">Katalog MCP</button>
    </div>
    <p class="hint" id="fase4-status"></p>
  </section>


  <section class="card" id="pilar56-card">
    <label for="daemon-direktori">Daemon peristiwa (direktori dipantau, pisah ;)</label>
    <input type="text" id="daemon-direktori" autocomplete="off"
      placeholder="Contoh: C:\Users\Bos\Documents;D:\kerja">
    <div class="row">
      <button id="daemon-mulai" type="button">Mulai daemon</button>
      <button id="daemon-berhenti" type="button">Berhenti daemon</button>
      <button id="daemon-status" type="button">Status daemon</button>
      <button id="daemon-persiapan" type="button">Persiapan diam</button>
    </div>
    <div class="row" id="daemon-persiapan-list"></div>
    <label for="manifest-teks">Manifest kapabilitas MCP/skill (nama|mcp|direktori|domain|jaringan:tidak)</label>
    <input type="text" id="manifest-teks" autocomplete="off"
      placeholder="konektor-saya|mcp|C:\kerja||jaringan:tidak">
    <div class="row">
      <button id="manifest-simpan" type="button">Simpan manifest</button>
      <button id="manifest-daftar" type="button">Daftar manifest</button>
      <button id="eval-golden" type="button">Golden eval</button>
    </div>
    <label for="companion-alamat">Remote companion LAN/Tailscale (IP:port)</label>
    <input type="text" id="companion-alamat" autocomplete="off"
      placeholder="192.168.1.5:8765">
    <div class="row">
      <button id="companion-mulai" type="button">Mulai companion</button>
      <button id="companion-pairing" type="button">Token pairing baru</button>
      <button id="companion-berhenti" type="button">Matikan companion</button>
    </div>
    <p class="hint" id="pilar56-status"></p>
  </section>
  <section class="card">
    <pre id="output" aria-live="polite">Siap, Bos.</pre>
    <p class="hint" id="loop-status"></p>
    <p class="hint" id="bridge-auth" role="alert"></p>
  </section>
</main>
<script nonce="{nonce}">
"use strict";
function mustEl(id) {{
  var el = document.getElementById(id);
  if (el) return el;
  var dummy = document.createElement('div');
  dummy.checked = (id === 'speak-toggle');
  dummy.value = (id === 'av-sat' || id === 'av-contrast') ? '150' : (id === 'av-shadow' ? '130' : '');
  return dummy;
}}
var tokenInput = document.getElementById('token');
var commandInput = document.getElementById('command');
var output = document.getElementById('output');
var sendTimer = null;
var stopEpoch = 0;
// Avatar SEMAR cyborg: keadaan diturunkan dari peristiwa nyata
// panel (TTS, mikrofon, permintaan perintah), bukan animasi lepas.
var avatarStopped = false;
var thinkCount = 0;
var micLevel = 0;
var avatarChunks = [];
var avatarChunkAt = -1;
var avatarChunkStart = 0;
// Cadangan visual bila mesin TTS gagal seketika tanpa onstart
// (mis. tidak ada suara terpasang): avatar tetap mengucapkan
// teksnya secara visual selama durasi perkiraan, supaya mulut
// tidak membeku. speaking sendiri TIDAK dipalsukan, jadi logika
// gema/barge-in tetap jujur soal audio yang benar-benar bunyi.
var avatarFallbackText = '';
var avatarFallbackStart = 0;
var avatarFallbackUntil = 0;
// Bangunkan mesin avatar satu frame (dipakai saat reduced-motion:
// loop rAF berhenti, transisi keadaan/suara membangunkan sekali).
function avatarWake() {{ if (window.__avatarWake) window.__avatarWake(); }}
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

function ackStatus(text) {{
  show(text);
  var vs = document.getElementById('voice-status');
  if (vs) vs.textContent = text;
  var sub = document.getElementById('avatar-subtitle');
  if (sub) {{ sub.textContent = text; sub.classList.add('tampil'); }}
  avatarWake();
}}
function post(path, payload) {{
  var epoch = stopEpoch;
  var thinking = (path === '/command' || path === '/mandor');
  if (thinking) {{ thinkCount++; avatarWake(); }}
  var startedAt = Date.now();
  var settled = false;
  var controller = (typeof AbortController !== 'undefined') ? new AbortController() : null;
  // Batas keras panel selaras deadline server: rencana guru kepintaran
  // maks 25 detik + eksekusi loop maks 60 detik = 85 detik.
  // Panel menunggu sampai 100 detik supaya tidak mengaku
  // membatalkan padahal server masih menjalankan tugasnya.
  var limitMs = thinking ? 100000 : 20000;
  var abortTimer = controller ? setTimeout(function () {{ controller.abort(); }}, limitMs) : null;
  var ackTimer = null;
  var tickTimer = null;
  if (thinking) {{
    // Pengakuan seketika berupa status+subtitle; suara menyusul
    // bila pekerjaan melewati 700 ms (perintah lokal cepat tidak
    // jadi bicara dua kali).
    ackStatus(path === '/mandor'
      ? 'Siap, Bos. guru kepintaran menyusun rencana…'
      : 'Siap, Bos. Perintah diterima, saya kerjakan…');
    ackTimer = setTimeout(function () {{
      if (!settled && typeof speakAloud === 'function') {{
        speakAloud('Siap, Bos, saya kerjakan.');
      }}
    }}, 700);
    tickTimer = setInterval(function () {{
      if (settled) return;
      var secs = Math.round((Date.now() - startedAt) / 1000);
      var vs = document.getElementById('voice-status');
      if (vs) vs.textContent = secs < 10
        ? 'SEMAR bekerja… ' + secs + ' detik'
        : 'guru kepintaran lambat, masih menunggu… ' + secs + ' detik (batas server 85 detik; jangan ulangi perintah yang sama, tugas dobel ditolak server)';
    }}, 1000);
  }}
  var doneThinking = function () {{
    settled = true;
    if (abortTimer !== null) clearTimeout(abortTimer);
    if (ackTimer !== null) clearTimeout(ackTimer);
    if (tickTimer !== null) clearInterval(tickTimer);
    if (thinking) {{ thinkCount = Math.max(0, thinkCount - 1); avatarWake(); }}
  }};
  return fetch(path, {{
    method: 'POST',
    headers: {{
      'Content-Type': 'application/json',
      'X-Semar-Token': tokenInput.value.trim()
    }},
    body: JSON.stringify(payload),
    signal: controller ? controller.signal : undefined
  }}).then(function (res) {{ return res.json(); }}).then(function (data) {{
    doneThinking();
    data._epoch = epoch;
    return data;
  }}, function (err) {{
    doneThinking();
    if (err && err.name === 'AbortError') {{
      throw new Error('SEMAR belum menjawab dalam 100 detik. Tugasnya mungkin masih berjalan di server, jadi jangan ulangi perintah yang sama dulu; server menolak tugas dobel yang sama. Tunggu sebentar lalu tanya statusnya, Bos.');
    }}
    throw err;
  }});
}}


// Panel upgrade kepintaran: pilih penyedia, tempel kunci sekali, tes, simpan.
// Kunci tidak pernah diminta balik dari server.
var otakDefaults = {{ nvidia: 'qwen/qwen4-35b-a3b', gemini: 'gemini-3.5-flash-lite', openai: 'gpt-6-luna', claude: 'claude-sonnet-5-6', openrouter: 'openrouter/auto', groq: 'llama-3.3-70b-versatile', cerebras: 'llama-3.3-70b', together: 'meta-llama/Llama-3.3-70B-Instruct-Turbo', deepseek: 'deepseek-chat', mistral: 'mistral-small-latest', xai: 'grok-4', lokal: 'llama3.2', 'kustom-openai': 'nama model dari penyedia', 'kustom-anthropic': 'nama model dari penyedia' }};
function otakShow(text) {{
  var el = document.getElementById('otak-status');
  if (el) el.textContent = text;
}}
function otakPayload() {{
  return {{
    provider: document.getElementById('otak-provider').value,
    key: document.getElementById('otak-key').value,
    model: document.getElementById('otak-model').value,
    base_url: document.getElementById('otak-base-url').value
  }};
}}
function otakCall(path, payload, busyText) {{
  if (busyText) otakShow(busyText);
  return post(path, payload).then(function (data) {{
    if (data.message) otakShow(data.message);
    if (data.provider) {{
      document.getElementById('otak-provider').value = data.provider;
      document.getElementById('otak-key').placeholder = data.is_local
        ? 'Tanpa API key (Ollama di komputer ini)'
        : 'Tempel API key (Lokal: kosongkan)';
      if (data.base_url) document.getElementById('otak-base-url').value = data.base_url;
      if (data.model) document.getElementById('otak-model').placeholder = data.model;
    }}
    if (data.has_key && data.model) {{
      document.getElementById('otak-model').placeholder = data.model;
    }}
    return data;
  }}).catch(function (err) {{ otakShow('Gagal menghubungi SEMAR: ' + err); }});
}}
document.getElementById('otak-provider').addEventListener('change', function () {{
  var provider = document.getElementById('otak-provider').value;
  document.getElementById('otak-model').placeholder = otakDefaults[provider] || 'model bawaan';
  document.getElementById('otak-key').placeholder = provider === 'lokal'
    ? 'Tanpa API key (Ollama di komputer ini)'
    : 'Tempel API key (Lokal: kosongkan)';
  document.getElementById('otak-base-url').placeholder =
    provider.indexOf('kustom') === 0
      ? 'Base URL wajib, contoh https://api.contoh.com/v1'
      : 'Base URL (khusus Kustom, contoh https://api.contoh.com/v1)';
}});
document.getElementById('otak-tes').addEventListener('click', function () {{
  otakCall('/otak/tes', otakPayload(), 'Mengetes sambungan ke penyedia AI…');
}});
document.getElementById('otak-simpan').addEventListener('click', function () {{
  otakCall('/otak/simpan', otakPayload(), 'Menyimpan kunci…').then(function (data) {{
    if (data && data.ok) document.getElementById('otak-key').value = '';
  }});
}});
document.getElementById('otak-hapus').addEventListener('click', function () {{
  otakCall('/otak/hapus', {{}}, 'Menghapus kunci…').then(function () {{
    document.getElementById('otak-key').value = '';
  }});
}});
if (tokenInput.value.trim()) otakCall('/otak/status', {{}}, null);
function cariCall(path, payload) {{
  var statusEl = document.getElementById('cari-status');
  return fetch(path, {{
    method: 'POST',
    headers: {{ 'Content-Type': 'application/json',
      'X-Semar-Token': tokenInput.value.trim() }},
    body: JSON.stringify(payload)
  }}).then(function (r) {{
    return r.json().catch(function () {{ return {{}}; }}).then(function (data) {{
      data = data || {{}};
      if (!r.ok) {{
        statusEl.textContent = data.message || data.error || ('HTTP ' + r.status);
      }} else if (data.message) {{
        statusEl.textContent = data.message;
      }}
      return data;
    }});
  }}).catch(function (err) {{
    statusEl.textContent = 'Gagal menghubungi SEMAR: ' + err;
  }});
}}
document.getElementById('cari-simpan').addEventListener('click', function () {{
  cariCall('/pencarian/simpan', {{
    tinyfish_key: document.getElementById('cari-tinyfish').value,
    keenable_key: document.getElementById('cari-keenable').value
  }}).then(function (data) {{
    if (data && data.ok) {{
      document.getElementById('cari-tinyfish').value = '';
      document.getElementById('cari-keenable').value = '';
    }}
  }});
}});
if (tokenInput.value.trim()) cariCall('/pencarian/status', {{}});
function fase4Call(path, payload) {{
  var statusEl = document.getElementById('fase4-status');
  return post(path, payload).then(function (data) {{
    if (data && data.message) statusEl.textContent = data.message;
    else if (data) statusEl.textContent = JSON.stringify(data);
    return data;
  }}).catch(function (err) {{
    statusEl.textContent = 'Gagal menghubungi SEMAR: ' + err;
  }});
}}
document.getElementById('ajari-mulai').addEventListener('click', function () {{
  fase4Call('/ajari/mulai', {{ nama: document.getElementById('ajari-nama').value }});
}});
document.getElementById('ajari-catat').addEventListener('click', function () {{
  fase4Call('/ajari/catat', {{ perintah: document.getElementById('ajari-perintah').value, verifikasi: '' }});
}});
document.getElementById('ajari-selesai').addEventListener('click', function () {{
  fase4Call('/ajari/selesai', {{}});
}});
document.getElementById('ajari-daftar').addEventListener('click', function () {{
  fase4Call('/ajari/daftar', {{}});
}});
document.getElementById('watcher-tambah').addEventListener('click', function () {{
  fase4Call('/watcher/tambah', {{ baris: document.getElementById('watcher-baris').value }});
}});
document.getElementById('watcher-daftar').addEventListener('click', function () {{
  fase4Call('/watcher/daftar', {{}});
}});
document.getElementById('slm-status').addEventListener('click', function () {{
  fase4Call('/slm/status', {{}});
}});
document.getElementById('slm-unduh').addEventListener('click', function () {{
  fase4Call('/slm/unduh', {{}});
}});
document.getElementById('eval-ringkas').addEventListener('click', function () {{
  fase4Call('/eval/ringkas', {{}});
}});
document.getElementById('mcp-katalog').addEventListener('click', function () {{
  fase4Call('/mcp-host/katalog', {{}});
}});
function pilar56Call(path, payload) {{
  var statusEl = document.getElementById('pilar56-status');
  return post(path, payload).then(function (data) {{
    if (data && data.message) statusEl.textContent = data.message;
    else if (data) statusEl.textContent = JSON.stringify(data);
    if (data && data.token_pairing) {{
      statusEl.textContent = (data.message || '') +
        ' Token pairing: ' + data.token_pairing;
    }}
    return data;
  }}).catch(function (err) {{
    statusEl.textContent = 'Gagal menghubungi SEMAR: ' + err;
  }});
}}
function muatPersiapan() {{
  var list = document.getElementById('daemon-persiapan-list');
  return pilar56Call('/daemon/persiapan/daftar', {{}}).then(function (data) {{
    list.textContent = '';
    if (!data || !data.persiapan || !data.persiapan.length) {{
      list.textContent = 'Tidak ada persiapan diam.';
      return;
    }}
    data.persiapan.forEach(function (kartu) {{
      var btn = document.createElement('button');
      btn.type = 'button';
      btn.textContent = (kartu.ada_aksi ? 'Jalankan: ' : 'Akui: ') + kartu.judul +
        (kartu.tergabung > 1 ? ' (x' + kartu.tergabung + ')' : '');
      btn.addEventListener('click', function () {{
        pilar56Call('/daemon/persiapan/klik', {{ id: kartu.id }}).then(muatPersiapan);
      }});
      list.appendChild(btn);
    }});
  }});
}}
document.getElementById('daemon-mulai').addEventListener('click', function () {{
  pilar56Call('/daemon/mulai', {{
    direktori: document.getElementById('daemon-direktori').value
  }});
}});
document.getElementById('daemon-berhenti').addEventListener('click', function () {{
  pilar56Call('/daemon/berhenti', {{}});
}});
document.getElementById('daemon-status').addEventListener('click', function () {{
  pilar56Call('/daemon/status', {{}});
}});
document.getElementById('daemon-persiapan').addEventListener('click', muatPersiapan);
document.getElementById('manifest-simpan').addEventListener('click', function () {{
  pilar56Call('/kapabilitas/manifest/simpan', {{
    teks: document.getElementById('manifest-teks').value
  }});
}});
document.getElementById('manifest-daftar').addEventListener('click', function () {{
  pilar56Call('/kapabilitas/manifest/daftar', {{}});
}});
document.getElementById('eval-golden').addEventListener('click', function () {{
  pilar56Call('/eval/golden', {{}});
}});
document.getElementById('companion-mulai').addEventListener('click', function () {{
  pilar56Call('/companion/mulai', {{
    alamat: document.getElementById('companion-alamat').value
  }});
}});
document.getElementById('companion-pairing').addEventListener('click', function () {{
  pilar56Call('/companion/pairing', {{}});
}});
document.getElementById('companion-berhenti').addEventListener('click', function () {{
  pilar56Call('/companion/berhenti', {{}});
}});


function render(data) {{
  // Respons lama dari sebelum Stop/Reset dibuang utuh.
  if (data._epoch !== undefined && data._epoch !== stopEpoch) return;
  var lines = [];
  if (data.transcript) lines.push('Perintah persis: ' + data.transcript);
  if (data.classification) lines.push('Klasifikasi: ' + data.classification);
  if (data.sumber) lines.push('Sumber: ' + data.sumber);
  if (data.message) lines.push(data.message);
  if (data.error) lines.push('Galat: ' + data.error);
  show(lines.join('\n'));
  if (data.message && data.message.indexOf('Berhenti darurat aktif') >= 0 &&
      typeof applyStoppedPanel === 'function' && !micLocked) {{
    applyStoppedPanel();
    stopEpoch++;
  }}
  if (data.speak) speakAloud(data.speak);
  if (data.routing && data.routing.offer_bridge && data.routing.goal) {{
    // Miss yang layak guru kepintaran langsung diteruskan dan rencananya
    // langsung dijalankan: tidak ada klik persetujuan/pratinjau.
    goalInput.value = data.routing.goal;
    ackStatus('Siap, Bos. Diteruskan ke guru kepintaran dan langsung dijalankan…');
    speakAloud('Siap, Bos, saya kerjakan.');
    post('/mandor', {{ goal: data.routing.goal }}).then(render).catch(fail);
    return;
  }}
  renderLoopPanel(data);
  if (typeof refreshTray === 'function') refreshTray();
}}

function fail(err) {{
  var text = 'Maaf, Bos. ' + err;
  ackStatus(text);
  if (typeof speakAloud === 'function') speakAloud(text);
}}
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
setInterval(pollPanel, 3000);
pollPanel();
var pollRetry = setInterval(function () {{
  if (typeof privacyKnown !== 'undefined' && privacyKnown) {{
    clearInterval(pollRetry);
    return;
  }}
  pollPanel();
}}, 1000);

document.getElementById('send').addEventListener('click', function () {{
  cancelDelayed();
  post('/command', {{ command: commandInput.value }}).then(render).catch(fail);
}});
commandInput.addEventListener('keydown', function (ev) {{
  if (ev.key === 'Enter') document.getElementById('send').click();
}});
var goalInput = mustEl('goal');
mustEl('ask-otak').addEventListener('click', function () {{
  cancelDelayed();
  show('guru kepintaran menyusun rencana dan langsung menjalankannya…');
  post('/mandor', {{ goal: goalInput.value }}).then(render).catch(fail);
}});
goalInput.addEventListener('keydown', function (ev) {{
  if (ev.key === 'Enter') mustEl('ask-otak').click();
}});
// ---- Panel loop & receipt: semua teks dinamis masuk
// lewat textContent, tidak pernah sebagai HTML, jadi judul
// jendela/nama elemen berisi markup tampil sebagai teks biasa.
var loopStatusEl = document.getElementById('loop-status');
var privacyStatusEl = mustEl('privacy-status');
var privacyOn = true; // restriktif sampai panel otoritatif tiba
var privacyKnown = false;
var receiptEl = mustEl('receipt-last');
var memoryStatusEl = mustEl('memory-status');
var waveStatusEl = mustEl('wave-status');
var waveSuggestionEl = mustEl('wave-suggestion');
var bridgeAuthEl = document.getElementById('bridge-auth');
function renderWavePanel(data) {{
  if (!data || (!('wave_summary' in data) && !('wave' in data))) return;
  var waveText = data.wave_summary !== undefined ? data.wave_summary : data.wave;
  if (typeof waveText === 'string' && waveText) {{
    var waveLines = [];
    var suggestionLines = [];
    waveText.split('\n').forEach(function (line) {{
      if (line.indexOf('Saran proaktif') === 0) suggestionLines.push(line);
      else waveLines.push(line);
    }});
    waveStatusEl.textContent = waveLines.join('\n') || waveText;
    waveSuggestionEl.textContent = suggestionLines.join('\n');
  }} else {{
    // Kontrak rusak (null/salah tipe) dinyatakan jujur, bukan
    // dibiarkan basi dan tidak pernah meledakkan render panel.
    waveStatusEl.textContent = 'Gelombang: status tidak tersedia.';
    waveSuggestionEl.textContent = '';
  }}
}}
function renderLoopPanel(data) {{
  // Akar regresi panel ringkas: penugasan ini sempat terbuang,
  // privacyOn macet true, suara+mikrofon cloud selalu ditolak.
  // Wajib sebelum early-return apa pun.
  if (data && data.privacy && typeof data.privacy.on === 'boolean') {{
    privacyOn = !!data.privacy.on;
    privacyKnown = true;
    if (privacyOn && typeof localMode !== 'undefined' && !localMode &&
        typeof recognition !== 'undefined' && recognition &&
        typeof listening !== 'undefined' && listening) {{
      // Mode privasi nyala: mikrofon cloud diabort SEKETIKA,
      // bukan menunggu sesi berakhir sendiri. Indikator jujur
      // OFF pada frame berikutnya (micConfirmed=false).
      try {{ recognition.abort(); }} catch (e) {{}}
      listening = false;
      micConfirmed = false;
      voiceWanted = false;
      if (typeof stopFeatures === 'function') stopFeatures();
      if (typeof syncMicButton === 'function') syncMicButton();
      var vp = document.getElementById('voice-privacy');
      if (vp) vp.textContent = 'Mode privasi NYALA: mikrofon cloud dimatikan seketika; audio tidak dikirim ke layanan browser.';
      setVoiceStatus('Mode privasi nyala: mikrofon cloud dimatikan. Perintah teks tetap jalan, Bos.');
      if (typeof setVisual === 'function' && !micLocked) setVisual('idle');
      avatarWake();
    }}
    if (typeof maybeAutoMic === 'function') maybeAutoMic();
  }}
  var el = document.getElementById('loop-status');
  var auth = document.getElementById('bridge-auth');
  if (auth) auth.textContent = (data.bridge_auth && data.bridge_auth.rejected) ? 'Kunci bridge lama tidak cocok.' : '';
  if (!el || !data.loop_status) return;
  var ls = data.loop_status;
  var parts = [];
  if (ls.step_total) parts.push('Langkah ' + ls.step_current + '/' + ls.step_total);
  if (ls.fase) parts.push('Fase: ' + ls.fase);
  if (ls.status && ls.status !== 'belum_ada') parts.push(ls.status);
  if (data.receipt) parts.push(data.receipt);
  el.textContent = parts.join(' · ');
}}
// Follow-up diteruskan sebagai perintah teks biasa dan langsung
// jalan; yang ambigu diteruskan ke guru kepintaran.
function sendFollowUp(text) {{
  cancelDelayed();
  post('/command', {{ command: text }}).then(render).catch(fail);
}}
mustEl('follow-repeat').addEventListener('click', function () {{
  sendFollowUp('ulangi');
}});
mustEl('follow-cancel').addEventListener('click', function () {{
  sendFollowUp('batalkan');
}});
mustEl('follow-last').addEventListener('click', function () {{
  sendFollowUp('yang tadi');
}});
// ---- Akhir panel loop

// ---- Selaan suara (interruptible): ucapan Bos saat SEMAR bicara
// dan tombol diam dilaporkan ke POST /interrupt; keputusan server
// menentukan TTS berhenti, lanjut, atau gema diabaikan. Duplikat
// yang sama saat permintaan masih jalan didedupe; timeout abort
// supaya HUD tidak menggantung dan TTS tidak dimatikan paksa oleh
// kegagalan jaringan.
//
// Transkrip sementara (interim) boleh menghentikan ucapan SEMAR
// tetapi tidak pernah dieksekusi sebagai perintah: kalimatnya
// belum selesai. Hanya transkrip final yang diteruskan, tepat
// sekali, dan frasa kendali bicara murni ("stop bicara", "diam")
// menghentikan ucapan tanpa menjadi perintah mesin. Negasi
// ("jangan berhenti dulu") tidak menghentikan ucapan sama sekali.
var speakingText = '';
var interruptInFlight = null;
var interruptKey = '';
var interruptSettledAt = 0;
var SPEECH_PREFIX_WORDS = ['tolong', 'please', 'semar', 'semmar',
  'semahr', 'semarrr', 'hai', 'halo', 'hey', 'hei',
  'eh', 'oke', 'ok', 'sudah', 'udah', 'cepat', 'ayo', 'woi'];
var SPEECH_CONTROL_CORES = ['diam', 'cukup', 'tunggu', 'tunggu dulu',
  'sebentar dulu', 'diam sebentar', 'stop bicara', 'berhenti bicara',
  'setop bicara', 'stop ngomong', 'berhenti ngomong', 'setop ngomong',
  'stop berbicara', 'berhenti berbicara', 'stop bersuara',
  'berhenti bersuara', 'jangan bicara', 'jangan ngomong',
  'jangan berbicara', 'stop talking', 'stop speaking', 'be quiet',
  'quiet', 'shut up', 'hush', 'hold on', 'hang on', 'thats enough',
  'pause dulu'];
var SPEECH_NEGATION_CORES = ['jangan berhenti', 'jangan stop',
  'jangan setop', 'jangan diam', 'jangan berhenti bicara',
  'jangan stop bicara', 'jangan berhenti ngomong', 'dont stop',
  'do not stop', 'dont stop talking', 'do not stop talking',
  'never stop', 'terus bicara', 'teruskan bicara', 'lanjut bicara',
  'lanjutkan bicara', 'terus ngomong', 'lanjut ngomong',
  'keep talking', 'keep speaking'];
var SPEECH_SEPARATORS = ['lalu', 'terus', 'dan', 'kemudian', 'then',
  'and'];
function speechWords(text) {{
  return String(text || '').toLowerCase().replace(/['\u2019]/g, '')
    .split(/[^a-z0-9]+/).filter(function (w) {{ return !!w; }});
}}
// Mikrofon dijeda selama SEMAR bicara + jeda pengaman ini
// sesudahnya: transkrip yang tiba dalam jendela itu dibuang
// kecuali kata berhenti/batalkan. Gema ekor yang tiba lebih
// lambat lagi ditapis kemiripan teks sampai ECHO_WINDOW_MS.
var SPEAK_GUARD_MS = 1500;
var ECHO_WINDOW_MS = 6000;
function speakGuardLeft() {{
  if (typeof speaking !== 'undefined' && speaking) return SPEAK_GUARD_MS;
  if (typeof speakingEndedAt === 'undefined' || !speakingEndedAt) return 0;
  return Math.max(0, SPEAK_GUARD_MS - (Date.now() - speakingEndedAt));
}}
function echoWordMatch(heard, spoken) {{
  if (heard === spoken) return true;
  if (heard.length < 3 || spoken.length < 3) return false;
  if (Math.abs(heard.length - spoken.length) > 1) return false;
  var i = 0, j = 0, edits = 0;
  while (i < heard.length && j < spoken.length) {{
    if (heard[i] === spoken[j]) {{ i++; j++; }}
    else {{
      edits++;
      if (edits > 1) return false;
      if (heard.length === spoken.length) {{ i++; j++; }}
      else if (heard.length > spoken.length) i++;
      else j++;
    }}
  }}
  return edits + (heard.length - i) + (spoken.length - j) <= 1;
}}
function isEchoOfSpeech(text) {{
  var heard = speechWords(text);
  var spoken = speechWords(
    (typeof speakingText !== 'undefined' && speakingText) ||
    (typeof lastSpeakingText !== 'undefined' ? lastSpeakingText : ''));
  if (!heard.length || !spoken.length) return false;
  if (heard.length === 1) {{
    return spoken.some(function (w) {{ return echoWordMatch(heard[0], w); }});
  }}
  var best = 0;
  for (var start = 0; start < spoken.length; start++) {{
    var hit = 0;
    for (var k = 0; k < heard.length; k++) {{
      if (spoken[start + k] && echoWordMatch(heard[k], spoken[start + k])) hit++;
    }}
    if (hit > best) best = hit;
  }}
  var score = best / heard.length;
  return score >= 0.99 || (heard.length >= 3 && score >= 0.66);
}}
// Inti frasa murni sesudah awalan sopan/panggilan dibuang dan
// kata pengisi akhir (dulu/ya/please) ditoleransi. Mengembalikan
// 'kendali', 'negasi', atau null.
function speechPhraseCore(words) {{
  if (words.length > 8) return null;
  var trimmed = words.slice();
  while (trimmed.length > 1 && SPEECH_PREFIX_WORDS.indexOf(trimmed[0]) >= 0) {{
    trimmed = trimmed.slice(1);
  }}
  for (var i = 0; i < 3; i++) {{
    var joined = trimmed.join(' ');
    if (SPEECH_CONTROL_CORES.indexOf(joined) >= 0) return 'kendali';
    if (SPEECH_NEGATION_CORES.indexOf(joined) >= 0) return 'negasi';
    var last = trimmed[trimmed.length - 1];
    if (trimmed.length > 1 &&
        ['dulu', 'ya', 'please', 'sekarang', 'dong', 'lah', 'now',
         'sebentar', 'lalu', 'dan', 'terus', 'kemudian']
          .indexOf(last) >= 0) {{
      trimmed = trimmed.slice(0, trimmed.length - 1);
    }} else {{
      break;
    }}
  }}
  return null;
}}
// Sisa teks asli sesudah n kata pertama (kapital/tanda baca sisa
// perintah dipertahankan apa adanya).
function speechRestAfterWords(text, count) {{
  var re = /[A-Za-z0-9'\u2019]+/g;
  var match = null;
  for (var i = 0; i < count; i++) {{
    match = re.exec(text);
    if (!match) return '';
  }}
  return text.slice(re.lastIndex).replace(/^[\s,.:;!?-]+/, '').trim();
}}
// Klasifikasi frasa kendali bicara / negasi, murni maupun majemuk
// ("stop bicara lalu buka chrome" -> kendali + sisa "buka chrome";
// "jangan berhenti dulu, buka chrome" -> negasi + sisa). Frasa
// lain (termasuk "stop musik" dan "berhenti darurat") null:
// perintah mesin sungguhan.
function classifySpeechPhrase(text) {{
  var words = speechWords(text);
  if (!words.length) return null;
  var pure = speechPhraseCore(words);
  if (pure) return {{ kind: pure, rest: '' }};
  // Majemuk batas koma: "diam, buka chrome".
  var comma = String(text).indexOf(',');
  if (comma > 0) {{
    var leftKind = speechPhraseCore(speechWords(String(text).slice(0, comma)));
    var commaRest = String(text).slice(comma + 1).trim();
    if (leftKind && commaRest) return {{ kind: leftKind, rest: commaRest }};
  }}
  // Majemuk kata pemisah: inti + lalu/terus/dan/... + sisa.
  var start = 0;
  while (words.length - start > 1 && start < 3 &&
         SPEECH_PREFIX_WORDS.indexOf(words[start]) >= 0) {{
    start++;
  }}
  for (var end = start + 1; end < words.length && end <= start + 7; end++) {{
    if (SPEECH_SEPARATORS.indexOf(words[end]) < 0) continue;
    var kind = speechPhraseCore(words.slice(0, end));
    if (!kind) continue;
    var rest = speechRestAfterWords(String(text), end + 1);
    if (rest) return {{ kind: kind, rest: rest }};
  }}
  return null;
}}
function armWakeAfterInterrupt() {{
  // Selaan sungguhan adalah panggilan itu sendiri: final yang
  // tiba sesudah TTS berhenti masuk jalur normal dan tidak boleh
  // ditelan gerbang dengar-terus yang menuntut panggilan nama.
  if (typeof wakeArmedUntil !== 'undefined') {{
    wakeArmedUntil = Date.now() + 8000;
  }}
}}
function cancelSpeakingNow(status) {{
  if (typeof clearSpeakWatchdog === 'function') clearSpeakWatchdog();
  if ('speechSynthesis' in window) window.speechSynthesis.cancel();
  speakGen++;
  speaking = false;
  speakingEndedAt = Date.now();
  avatarWake();
  speakingText = '';
  setVoiceStatus(status);
}}
function reportInterrupt(heard, confidence, source, isFinal, timeoutMs) {{
  var phrase = (source === 'suara') ? classifySpeechPhrase(heard) : null;
  if (phrase && phrase.kind === 'negasi') {{
    // "Jangan berhenti" berarti ucapan lanjut; keadaan server
    // memang tetap bicara, jadi tidak perlu dilaporkan. Sisa
    // perintah majemuk final tetap jalan tanpa menghentikan TTS.
    setVoiceStatus('Baik, Bos, saya lanjut bicara.');
    if (phrase.rest && isFinal === true) sendVoiceCommand(phrase.rest);
    return Promise.resolve(null);
  }}
  if (!speaking && source !== 'tombol') return Promise.resolve(null);
  var capturedText = speakingText;
  var capturedEpoch = (typeof stopEpoch !== 'undefined') ? stopEpoch : 0;
  // Final kendali bicara murni membatalkan TTS seketika, tidak
  // menunggu server; laporan tetap dikirim untuk sinkronisasi
  // dan balasannya tidak menghidupkan ucapan lagi.
  var localCancelled = false;
  if (phrase && phrase.kind === 'kendali' && !phrase.rest &&
      isFinal === true && speaking) {{
    cancelSpeakingNow('Baik, Bos, saya berhenti bicara.');
    armWakeAfterInterrupt();
    localCancelled = true;
  }}
  // Kunci dedupe memuat flag final: final berteks sama dengan
  // interim sebelumnya adalah perintah utuh, bukan duplikat.
  var key = source + '|' + (isFinal === true ? 'final' : 'interim') +
    '|' + heard + '|' + capturedText;
  if (interruptInFlight && interruptKey === key) return interruptInFlight;
  if (interruptKey === key && Date.now() - interruptSettledAt < 250) {{
    return Promise.resolve(null);
  }}
  interruptKey = key;
  var controller = (typeof AbortController !== 'undefined') ? new AbortController() : null;
  var timer = null;
  if (controller) {{
    timer = setTimeout(function () {{ controller.abort(); }},
                       timeoutMs || 3000);
  }}
  var request = fetch('/interrupt', {{
    method: 'POST',
    headers: {{
      'Content-Type': 'application/json',
      'X-Semar-Token': tokenInput.value.trim()
    }},
    body: JSON.stringify({{
      heard: heard,
      speaking: capturedText,
      confidence: (typeof confidence === 'number') ? confidence : 0.9,
      at_ms: Date.now()
    }}),
    signal: controller ? controller.signal : undefined
  }}).then(function (res) {{ return res.json(); }}).then(function (data) {{
    if (timer !== null) clearTimeout(timer);
    // Balasan yang tiba sesudah berhenti darurat manual tidak
    // boleh mengubah keadaan apa pun.
    if ((typeof stopEpoch !== 'undefined' && stopEpoch !== capturedEpoch) ||
        (typeof micLocked !== 'undefined' && micLocked)) {{
      return data;
    }}
    renderLoopPanel(data);
    var decision = (data && typeof data.message === 'string') ? data.message : '';
    if (decision.indexOf('selaan_sungguhan') === 0) {{
      // Hanya ucapan yang sama yang dibatalkan: balasan terlambat
      // tidak membatalkan ucapan baru dan tidak membatalkan dua
      // kali bila interim/final lain sudah menghentikannya.
      if (speaking && speakingText === capturedText) {{
        cancelSpeakingNow('Baik, Bos, saya berhenti bicara.');
        armWakeAfterInterrupt();
      }} else if (!speaking) {{
        armWakeAfterInterrupt();
      }}
      // Interim tidak pernah dieksekusi. Final kendali bicara
      // murni juga tidak; majemuk hanya sisa perintahnya.
      if (source === 'suara' && heard && isFinal === true &&
          !(phrase && phrase.kind === 'kendali' && !phrase.rest)) {{
        sendVoiceCommand(phrase && phrase.rest ? phrase.rest : heard);
      }}
    }} else if (!localCancelled &&
               decision.indexOf('selaan_palsu') === 0) {{
      setVoiceStatus('Selaan palsu; saya lanjutkan, Bos.');
    }} else if (!localCancelled &&
               decision.indexOf('gema_diabaikan') === 0) {{
      setVoiceStatus('Gema suara sendiri diabaikan.');
    }} else if (!localCancelled &&
               decision.indexOf('tahan_verifikasi') === 0) {{
      setVoiceStatus('Mendengar selaan, memverifikasi…');
    }}
    return data;
  }}).catch(function () {{
    if (timer !== null) clearTimeout(timer);
    if (!localCancelled) {{
      setVoiceStatus('Selaan tidak terkonfirmasi; suara SEMAR tidak dimatikan paksa.');
    }}
    return null;
  }});
  interruptInFlight = request.then(function (data) {{
    if (interruptInFlight === tracked) interruptInFlight = null;
    interruptSettledAt = Date.now();
    return data;
  }});
  var tracked = interruptInFlight;
  return interruptInFlight;
}}
// ---- Akhir selaan suara

// Keadaan panel berhenti darurat satu pintu: tombol, suara
// "berhenti", dan respons server semuanya mengubah panel ke
// berhenti dan mematikan mikrofon, bukan hanya servernya.
function applyStoppedPanel() {{
  micLocked = true;
  enrollSamples = null;
  voiceWanted = false;
  if (typeof clearSpeakWatchdog === 'function') clearSpeakWatchdog();
  if ('speechSynthesis' in window) window.speechSynthesis.cancel();
  speakGen++;
  speaking = false;
  speakingText = '';
  if (recognition) {{ try {{ recognition.abort(); }} catch (e) {{}} }}
  listening = false;
  micConfirmed = false;
  pttHeld = false; pttWanted = false;
  if (typeof stopFeatures === 'function') stopFeatures();
  if (typeof syncMicButton === 'function') syncMicButton();
  setVisual('berhenti');
  avatarWake();
}}
document.getElementById('stop').addEventListener('click', function () {{
  cancelDelayed();
  micLocked = true;
  enrollSamples = null;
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
  micBtn.onclick = null;
  stopEpoch++;
  setVisual('idle');
  post('/reset', {{}}).then(render).catch(fail);
  setTimeout(function () {{ maybeAutoMic(); }}, 300);
}});

// ---- Suara: siapa pun yang terdengar bisa memerintah; semua
// aksi yang diucapkan langsung jalan tanpa izin.
var micBtn = document.getElementById('mic');
var pttBtn = mustEl('ptt');
var gunungan = document.getElementById('gunungan');
var visualState = mustEl('visual-state');
var pttHeld = false;
var pttWanted = false;
var pttDownAt = 0;
var pttUpAt = 0;
var voiceWanted = false;

// Keadaan visual wayang: idle (diam), dengar (mendengar),
// berhenti (berhenti darurat). Gunungan menyala saat mendengar
// dan memucat merah saat berhenti.
function setVisual(state) {{
  avatarStopped = state === 'berhenti';
  if (avatarStopped) avatarFallbackUntil = 0;
  avatarWake();
  gunungan.className.baseVal = state;
  document.title = state === 'dengar' ? 'SEMAR ● Mendengar' :
    state === 'berhenti' ? 'SEMAR ■ Berhenti' : 'SEMAR';
  refreshTray();
  visualState.textContent =
    state === 'dengar' ? 'Semar mendengar…' :
    state === 'berhenti' ? 'Semar berhenti darurat. Tekan Reset untuk aktif lagi.' :
    'Semar diam, siap mendengar.';
}}
var hushBtn = mustEl('hush');
var speakToggle = mustEl('speak-toggle');
var voiceProfile = mustEl('voice-profile');
// Pilihan profil suara persisten di browser ini saja (bukan
// token/rahasia): bawaan robot, nilai tak dikenal kembali robot.
try {{
  var savedProfile = window.localStorage.getItem('semar.voice.profile');
  if (savedProfile === 'robot' || savedProfile === 'normal') {{
    voiceProfile.value = savedProfile;
  }}
}} catch (e) {{}}
voiceProfile.addEventListener('change', function () {{
  try {{
    window.localStorage.setItem('semar.voice.profile', voiceProfile.value);
  }} catch (e) {{}}
  speakAloud(voiceProfile.value === 'robot'
    ? 'Suara robot aktif, Bos.' : 'Suara normal aktif, Bos.');
}});
function robotVoice() {{ return voiceProfile.value !== 'normal'; }}
// Bunyi servo WebAudio sangat pendek pendamping suara robot.
// Ini bunyi antarmuka lokal, bukan efek atas audio TTS (audio
// speechSynthesis tidak tersedia sebagai sumber WebAudio).
var servoCtx = null;
function servoBlip() {{
  try {{
    var Ctor = window.AudioContext || window.webkitAudioContext;
    if (!Ctor) return;
    if (!servoCtx) servoCtx = new Ctor();
    if (servoCtx.state === 'suspended') servoCtx.resume();
    var t = servoCtx.currentTime;
    var osc = servoCtx.createOscillator();
    var gain = servoCtx.createGain();
    osc.type = 'square';
    osc.frequency.setValueAtTime(110, t);
    osc.frequency.exponentialRampToValueAtTime(55, t + 0.09);
    gain.gain.setValueAtTime(0.035, t);
    gain.gain.exponentialRampToValueAtTime(0.0001, t + 0.1);
    osc.connect(gain); gain.connect(servoCtx.destination);
    osc.start(t); osc.stop(t + 0.11);
  }} catch (e) {{}}
}}
var wakeToggle = mustEl('wake-toggle');
var voiceStatus = document.getElementById('voice-status');
var voicePrivacy = mustEl('voice-privacy');
var RecognitionCtor = window.SpeechRecognition || window.webkitSpeechRecognition;
var recognition = null;
var listening = false;
var wakeMode = false;
var cloudConfirmed = false;
var localMode = false;
var speaking = false;
var speakingRemote = false;
var speakGen = 0;
var lastSpeakingText = '';
var speakingEndedAt = 0;
var listenTimer = null;
// Mikrofon always-on adalah bawaan: menyala sendiri saat panel
// dibuka sesudah izin sekali, dengar terus kata panggil Semar,
// hidup lagi sendiri sesudah bicara/galat/tab fokus. Tombol
// hanya matikan/nyalakan manual; pilihan manual persisten.
var micAlways = true;
try {{ micAlways = window.localStorage.getItem('semar.mic.always') !== '0'; }} catch (e) {{}}
var micRestartTimer = null;
var micConfirmed = false; // ON hanya sesudah recognition onstart
var micBackoff = 400;
var micErrorDelay = 0; // delay galat terakhir; onend tidak menimpanya
try {{ cloudConfirmed = window.localStorage.getItem('semar.voice.cloud') === '1'; }} catch (e) {{}}
function syncMicButton() {{
  // Tombol mengaku ON hanya sesudah onaudiostart benar-benar
  // mengonfirmasi audio masuk (micConfirmed), bukan saat
  // start() baru dipanggil.
  var on = listening && micConfirmed;
  micBtn.classList.toggle('listening', on);
  micBtn.textContent = on ? 'Mikrofon ON — matikan'
    : listening ? 'Mikrofon menyala… — matikan'
    : micAlways ? 'Mikrofon: otomatis' : 'Mikrofon OFF — nyalakan';
}}
function setMicAlways(on) {{
  micAlways = on;
  wakeMode = on;
  try {{ window.localStorage.setItem('semar.mic.always', on ? '1' : '0'); }} catch (e) {{}}
  syncMicButton();
}}
function maybeAutoMic() {{
  if (!micAlways || micLocked || listening || !privacyKnown) return;
  if (!RecognitionCtor) return;
  wakeMode = true;
  voiceWanted = true;
  prepareVoice(function () {{
    if (micAlways && !micLocked && !listening) startListening(true);
  }});
}}
function scheduleMicRestart(delay) {{
  if (!micAlways || micLocked) return;
  // Jeda pengaman gema: mikrofon tidak dibuka lagi selama
  // SEMAR bicara dan sesaat sesudahnya.
  var guardLeft = speakGuardLeft();
  if (guardLeft > 0) delay = Math.max(delay || 0, guardLeft + 50);
  if (micRestartTimer !== null) clearTimeout(micRestartTimer);
  micRestartTimer = setTimeout(function () {{
    micRestartTimer = null;
    if (micAlways && !listening && !micLocked) maybeAutoMic();
  }}, delay || micBackoff);
}}
window.addEventListener('focus', function () {{ scheduleMicRestart(100); }});
document.addEventListener('visibilitychange', function () {{
  if (!document.hidden) scheduleMicRestart(100);
}});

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
  if (privacyOn) {{
    var local = voices.filter(function (v) {{ return v.localService; }});
    return local[0] || null;
  }}
  // Tanpa suara Indonesia (umum di Windows: suara online saja
  // atau tidak ada): suara bawaan browser tetap bunyi, robot
  // dari pitch/rate. Diam bukan pilihan.
  return idVoices[0] || voices.filter(function (v) {{ return v.default; }})[0] || voices[0] || null;
}}

// Potong teks ucapan jadi potongan <=180 karakter TANPA
// membuang ekornya: kalimat panjang dipecah di batas kata,
// kata superpanjang dipecah keras. Semua potongan dibacakan
// berurutan sampai utuh (dulu slice(0,180) membuang sisanya).
function splitSpeechChunks(text) {{
  var sentences = (String(text).match(/[^.!?]+[.!?]?/g) || [String(text)])
    .map(function (c) {{ return c.trim(); }})
    .filter(function (c) {{ return !!c; }});
  var pieces = [];
  sentences.forEach(function (sentence) {{
    var rest = sentence;
    while (rest.length > 180) {{
      var cut = rest.lastIndexOf(' ', 180);
      if (cut < 40) cut = 180;
      pieces.push(rest.slice(0, cut).trim());
      rest = rest.slice(cut).trim();
    }}
    if (rest) pieces.push(rest);
  }});
  return pieces;
}}
var speakWatchdog = null;
function clearSpeakWatchdog() {{
  if (speakWatchdog !== null) {{ clearTimeout(speakWatchdog); speakWatchdog = null; }}
}}
function speakAloud(text) {{
  if (!text) return;
  var allChunks = splitSpeechChunks(text);
  if (!speakToggle.checked || !('speechSynthesis' in window)) {{
    avatarFallbackText = text;
    avatarFallbackStart = performance.now();
    avatarFallbackUntil = avatarFallbackStart + Math.min(30000, text.length / 12 * 1000);
    avatarChunks = allChunks;
    avatarChunkAt = 0;
    avatarChunkStart = performance.now();
    ackStatus(text);
    avatarWake();
    return;
  }}
  // cancel() memicu onerror ucapan LAMA belakangan; tanpa nomor
  // generasi callback itu mematikan speaking dan membuka mikrofon
  // saat SEMAR masih bicara, sehingga gemanya bisa terdengar
  // sebagai perintah/persetujuan.
  var voice = pickIndonesianVoice();
  // Privasi nyala tanpa suara lokal: subtitle+mulut avatar tetap
  // jalan dan status jujur, bukan diam tanpa jejak. Dicek
  // sebelum cancel supaya ucapan lama tidak ikut mati sia-sia.
  if (privacyOn && !voice) {{
    avatarFallbackText = text;
    avatarFallbackStart = performance.now();
    avatarFallbackUntil = avatarFallbackStart +
      Math.min(30000, text.length / 12 * 1000);
    avatarChunks = allChunks;
    avatarChunkAt = 0;
    avatarChunkStart = performance.now();
    ackStatus(text + ' (suara tidak bunyi: mode privasi nyala dan tidak ada suara lokal)');
    avatarWake();
    return;
  }}
  var gen = ++speakGen;
  clearSpeakWatchdog();
  window.speechSynthesis.cancel();
  var chunks = allChunks;
  if (!chunks.length) {{
    speaking = false;
    avatarWake();
    speakingEndedAt = 0;
    if (wakeMode && !listening) startListening(true);
    return;
  }}
  speakingRemote = !voice || !voice.localService;
  speaking = true;
  avatarWake();
  avatarChunks = chunks;
  avatarChunkAt = -1;
  avatarFallbackUntil = 0;
  var utterStarted = false;
  var ttsFailed = false;
  speakingText = text;
  lastSpeakingText = text;
  // Mikrofon dijeda selama SEMAR bicara: sesi dengar yang
  // sudah hidup tetap hidup hanya sebagai penjaga kata
  // berhenti/batalkan (transkrip lain dibuang di onresult),
  // dan mikrofon yang mati tidak dibuka sampai jeda pengaman
  // sesudah bicara lewat. Suara SEMAR sendiri tidak pernah
  // masuk lagi sebagai perintah.
  if (robotVoice()) servoBlip();
  var done = 0;
  var finishSpeaking = function () {{
    clearSpeakWatchdog();
    speaking = false;
    speakingEndedAt = Date.now();
    avatarWake();
    if (!utterStarted && !avatarStopped) {{
      // Suara tidak pernah bunyi: avatar mengucapkan teksnya
      // secara visual; speaking jujur false supaya perintah
      // Bos berikutnya tidak tertelan jalur selaan.
      avatarFallbackText = avatarChunks.join(' ');
      avatarFallbackStart = performance.now();
      var cps = 13.5 * (robotVoice() ? 0.88 : 0.98);
      avatarFallbackUntil = avatarFallbackStart + Math.min(30000,
        avatarFallbackText.length / cps * 1000);
    }}
    if (!utterStarted) speakingEndedAt = 0;
    if (micAlways && !listening && !micLocked) scheduleMicRestart(SPEAK_GUARD_MS);
    else if (wakeMode && !listening && !micLocked) {{
      setTimeout(function () {{
        if (wakeMode && !listening && !micLocked && !speaking) startListening(true);
      }}, SPEAK_GUARD_MS + 50);
    }}
  }};
  // Watchdog onstart: mesin TTS yang menggantung tanpa event
  // apa pun tidak boleh mengunci speaking=true selamanya
  // (perintah Bos tertelan sebagai selaan). Dua detik tanpa
  // onstart potongan yang ditunggu: cancel, speaking=false,
  // status jujur.
  var armWatchdog = function () {{
    clearSpeakWatchdog();
    speakWatchdog = setTimeout(function () {{
      speakWatchdog = null;
      if (gen !== speakGen || !speaking) return;
      try {{ window.speechSynthesis.cancel(); }} catch (e) {{}}
      speakGen++;
      ttsFailed = true;
      setVoiceStatus('Suara tidak bunyi: mesin suara browser tidak mulai dalam 2 detik. Teksnya tampil di layar, Bos; perintah tetap saya dengar.');
      finishSpeaking();
    }}, 2000);
  }};
  armWatchdog();
  chunks.forEach(function (chunk, chunkIndex) {{
    var utter = new SpeechSynthesisUtterance(chunk);
    utter.lang = 'id-ID';
    if (robotVoice()) {{
      utter.rate = 0.88;
      utter.pitch = 0.3;
    }} else {{
      utter.rate = 0.98;
      utter.pitch = 0.9;
    }}
    if (voice) utter.voice = voice;
    utter.onstart = function () {{
      if (gen !== speakGen) return;
      utterStarted = true;
      clearSpeakWatchdog();
      avatarFallbackUntil = 0;
      avatarChunkAt = chunkIndex;
      avatarChunkStart = performance.now();
      avatarWake();
    }};
    utter.onend = function () {{
      if (gen !== speakGen) return;
      done++;
      if (done >= chunks.length) finishSpeaking();
      else armWatchdog();
    }};
    utter.onerror = function (ev) {{
      if (gen !== speakGen) return;
      // Status jujur di SETIAP onerror, termasuk yang tiba
      // sesudah 800 ms atau sesudah sempat bunyi: Bos tahu
      // suara gagal, bukan diam tanpa jejak.
      ttsFailed = true;
      setVoiceStatus('Suara tidak bunyi' +
        (ev && ev.error ? ' (' + ev.error + ')' : '') +
        '. Teksnya tampil di layar, Bos; perintah tetap saya dengar.');
      done++;
      if (done >= chunks.length) finishSpeaking();
      else armWatchdog();
    }};
    window.speechSynthesis.speak(utter);
  }});
}}
if ('speechSynthesis' in window) {{
  window.speechSynthesis.onvoiceschanged = function () {{ pickIndonesianVoice(); }};
}}
hushBtn.addEventListener('click', function () {{
  if (speaking) reportInterrupt('diam', 1, 'tombol', true);
  if ('speechSynthesis' in window) window.speechSynthesis.cancel();
  speakGen++;
  speaking = false;
  speakingEndedAt = Date.now();
  avatarFallbackUntil = 0;
  speakingText = '';
  avatarWake();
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
      micLevel = Math.min(1, total * 6);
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
  var el = mustEl('tray-status');
  if (!el || !tokenInput.value) return;
  post('/tray', {{ listening: !!listening }}).then(function (d) {{
    el.textContent = d.message || '';
  }}).catch(function () {{}});
}}
// Sama dengan server: kata sopan di depan tidak menghalangi berhenti.
function isUrgent(text) {{
  // Grammar sama dengan server: tanda tanya akhir adalah
  // pertanyaan, majemuk hubung (stop-loss) bukan darurat,
  // garis miring pemisah (stop/berhenti darurat).
  if (/\?[.!?,;:\s]*$/.test(text)) return false;
  text = text.replace(/[\u0000-\u0008\u000e-\u001f\u007f\u00ad\u200b-\u200f\u202a-\u202e\u2060-\u2064\ufeff]/g, '');
  var polite = ['tolong','ayo','cepat','eh','hei','hey','hai','woi','sudah','udah','please','semar','semmar','semahr','semarrr','smart','semart','halo','ok','oke','hai'];
  var words = text.toLowerCase().split(/[\s,.!:;?\/()\[\]{{}}"']+/).filter(function (w) {{
    return w && polite.indexOf(w) < 0;
  }});
  return words[0] === 'berhenti' || words[0] === 'stop' || words[0] === 'setop';
}}
// Panggilan Semar vs kata Inggris smart: panggilan persis
// (semar/semmar/semahr/semarrr, boleh sesudah sapaan) selalu
// panggilan; salah dengar smart/semart hanya panggilan bila
// diikuti perintah katalog dikenal (smart buka chrome), bukan
// smart tv/smart home/be smart. Server memeriksa ulang.
var WAKE_COMMAND_WORDS = [{wake_words}];
function wakeWords(text) {{
  return text.toLowerCase().split(/[^a-z0-9-]+/).filter(function (w) {{ return !!w; }});
}}
function isWakeOnly(text) {{
  var words = wakeWords(text);
  var greetings = ['hei','hai','halo','hey','ok','oke','woi','eh'];
  var greetCount = 0;
  while (greetCount < 3 && greetings.indexOf(words[0]) >= 0) {{
    words = words.slice(1); greetCount++;
  }}
  return words.length === 1 &&
    ['semar','semmar','semahr','semarrr'].indexOf(words[0]) >= 0;
}}
function isWakeCall(text) {{
  var words = wakeWords(text);
  var greetings = ['hei','hai','halo','hey','ok','oke','woi','eh'];
  var greetCount = 0;
  while (greetCount < 3 && greetings.indexOf(words[0]) >= 0) {{
    words = words.slice(1); greetCount++;
  }}
  if (!words.length) return false;
  if (['semar','semmar','semahr','semarrr'].indexOf(words[0]) >= 0) return true;
  if ((words[0] === 'smart' || words[0] === 'semart') && words.length > 1) {{
    if (WAKE_COMMAND_WORDS.indexOf(words[1]) < 0) return false;
    // Sama dengan server: smart check/select frasa Inggris bukan
    // panggilan tanpa peran elemen eksplisit.
    if (words[1] === 'check' || words[1] === 'select') {{
      var roles = ['button','checkbox','box','link','menu','tab','field','icon','tombol','kotak','tautan','kolom','ikon'];
      return words.some(function (w) {{ return roles.indexOf(w) >= 0; }});
    }}
    return true;
  }}
  return false;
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
  rec.onstart = function () {{
    if (recognition !== rec) return; // sesi lama tidak mengubah sesi baru
    avatarWake();
    syncMicButton();
  }};
  rec.onaudiostart = function () {{
    if (recognition !== rec) return;
    // Indikator/tombol/avatar dengar hanya sesudah audio
    // benar-benar masuk, bukan sesudah start() dipanggil.
    micConfirmed = true;
    setVisual('dengar');
    avatarWake();
    syncMicButton();
  }};
  rec.onresult = function (ev) {{
    if (recognition !== rec) return; // sesi lama dibuang
    // Privasi nyala: hasil sesi cloud yang telanjur antre
    // sesudah abort tidak pernah jadi perintah.
    if (privacyOn && !localMode) return;
    // Hasil nyata: satu-satunya yang mereset backoff mikrofon.
    micBackoff = 400;
    micErrorDelay = 0;
    if (born !== stopEpoch) return; // hasil sesudah Stop dibuang
    if (rec._semarDiscard) {{ takeFeatures(); return; }}
    var interim = '';
    for (var i = ev.resultIndex; i < ev.results.length; i++) {{
      var result = ev.results[i];
      var text = result[0].transcript.trim();
      // Selama SEMAR bicara + jeda pengaman sesudahnya
      // mikrofon dijeda: hanya kata berhenti/batalkan dan
      // frasa kendali bicara yang boleh menyela; transkrip
      // lain (termasuk gema suara SEMAR sendiri seperti
      // "belum jalan bos") dibuang, tidak masuk perintah.
      var inSpeakGuard = speaking || speakGuardLeft() > 0;
      if (inSpeakGuard) {{
        var phraseNow = classifySpeechPhrase(text);
        var stopWord = /^(berhenti|batalkan|batal|stop|setop|diam)\b/i
          .test(speechWords(text).join(' '));
        if (result.isFinal && isUrgent(text) && !phraseNow &&
            !/^berhenti darurat aktif/i.test(text)) {{
          // Berhenti darurat final: jatuh ke jalur normal di bawah.
        }} else if (phraseNow || stopWord) {{
          takeFeatures();
          reportInterrupt(text, result[0].confidence, 'suara', result.isFinal);
          continue;
        }} else {{
          takeFeatures();
          continue;
        }}
      }}
      // Gema ekor yang tiba sesudah jeda pengaman tetapi masih
      // dalam jendela gema: potongan/salah dengar dekat teks
      // terakhir SEMAR dibuang (berhenti darurat tetap lolos).
      if (!speaking && speakingEndedAt &&
          Date.now() - speakingEndedAt < ECHO_WINDOW_MS &&
          !isUrgent(text) && isEchoOfSpeech(text)) {{
        takeFeatures();
        continue;
      }}
      if (result.isFinal) {{
        // Transkrip yang tiba <50 ms sesudah tombol tahan ditekan
        // bukan ucapan yang dimulai sesudah tekanan itu (gema/antre);
        // buang, jangan kirim sebagai perintah/persetujuan.
        if (pttHeld && Date.now() - pttDownAt < 50) {{ takeFeatures(); continue; }}
        // Negasi murni dan kendali bicara berbentuk darurat saat
        // SEMAR tidak bicara ditangani lokal: bukan perintah
        // mesin dan bukan berhenti darurat. Majemuknya hanya
        // sisa perintah yang dikirim.
        var phrase = classifySpeechPhrase(text);
        if (phrase && phrase.kind === 'negasi' && !phrase.rest) {{
          takeFeatures();
          setVoiceStatus('Baik, Bos.');
          continue;
        }}
        if (phrase && phrase.kind === 'kendali' && isUrgent(text)) {{
          takeFeatures();
          setVoiceStatus('Baik, Bos, saya berhenti bicara.');
          if (phrase.rest) sendVoiceCommand(phrase.rest);
          continue;
        }}
        // Berhenti darurat tidak butuh panggilan "Semar", dan
        // ucapan SEMAR yang sedang jalan ikut dibatalkan.
        var urgent = isUrgent(text);
        if (urgent) {{
          // Berhenti lewat suara: panel ikut berhenti dan
          // mikrofon mati seketika, perintahnya tetap dikirim
          // ke server sesudah epoch naik supaya responsnya
          // tidak dibuang sebagai respons lama.
          applyStoppedPanel();
          stopEpoch++;
        }}
        var wakeOnly = isWakeOnly(text);
        if (wakeMode && wakeOnly) {{
          wakeArmedUntil = Date.now() + 8000;
          takeFeatures();
          setVoiceStatus('Ya, Bos. Ucapkan perintahnya (8 detik).');
          continue;
        }}
        if (wakeMode && !urgent && Date.now() > wakeArmedUntil &&
            !isWakeCall(text)) {{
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
    if (recognition !== rec) return; // galat sesi lama diabaikan
    micConfirmed = false;
    avatarWake();
    syncMicButton();
    if (ev.error === 'aborted') {{
      // Abort karena privasi/stop/manual tidak dihidupkan lagi.
      if (!privacyOn && !micLocked && micAlways) scheduleMicRestart(micBackoff);
      return;
    }}
    setVoiceStatus(voiceErrorText(ev.error));
    if (ev.error === 'not-allowed' || ev.error === 'audio-capture') {{
      // Izin/perangkat: berhenti mencoba, tombol manual untuk
      // mencoba lagi sesudah Bos mengizinkan. Pilihan always-on
      // tidak dihapus permanen.
      micAlways = false;
      wakeMode = false;
      wakeToggle.checked = false;
      syncMicButton();
    }} else {{
      micBackoff = Math.min(5000, micBackoff * 2);
      micErrorDelay = micBackoff;
      scheduleMicRestart(micBackoff);
    }}
  }};
  rec.onend = function () {{
    // onend sesi LAMA (matikan/nyalakan cepat) tidak boleh
    // mengubah keadaan sesi baru yang sudah berjalan.
    if (recognition !== rec) return;
    listening = false;
    micConfirmed = false;
    avatarWake();
    if (listenTimer !== null) {{
      clearTimeout(listenTimer); listenTimer = null;
    }}
    if (!micLocked) setVisual('idle');
    if (!wakeMode && !pttHeld) stopFeatures();
    syncMicButton();
    if (micAlways && !micLocked && !privacyOn) {{
      // Always-on: sesi yang berakhir dibuka lagi sendiri
      // sesudah jeda pengaman gema, tetapi delay backoff galat
      // TIDAK ditimpa 400 ms oleh onend.
      wakeMode = true;
      scheduleMicRestart(micErrorDelay || 400);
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
    voiceWanted = false;
    setVoiceStatus('Mode privasi nyala dan suara lokal tidak tersedia. Mikrofon otomatis menunggu mode lokal; perintah teks tetap jalan, Bos.');
    syncMicButton();
    return;
  }}
  if (!RecognitionCtor) return;
  if (listening) return;
  // Jalur otomatis tidak membuka mikrofon selama SEMAR bicara
  // + jeda pengaman gema; dibuka lagi sesudahnya.
  if (fromWake && speakGuardLeft() > 0) {{
    scheduleMicRestart(speakGuardLeft() + 50);
    return;
  }}
  // Tombol manual (mik/tahan-untuk-bicara) adalah kehendak
  // Bos: ucapan dibatalkan dan jeda pengaman dilepas.
  if (!fromWake && 'speechSynthesis' in window) {{
    speakGen++;
    window.speechSynthesis.cancel();
    speaking = false;
    speakingEndedAt = 0;
  }}
  if (!localMode) {{
    voicePrivacy.textContent = 'Mode cloud aktif: audio dikirim ke layanan pengenalan suara browser (Google di Chrome, Microsoft di Edge). Mode privasi nyala mematikannya seketika.';
  }}
  recognition = buildRecognition();
  var rec = recognition;
  try {{
    recognition.start();
    startFeatures();
    listening = true;
    avatarWake();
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
    // Backoff TIDAK direset di sini: hanya hasil nyata
    // (onresult) yang meresetnya, supaya galat network
    // berulang tidak jadi putaran start yang rapat.
    syncMicButton();
    setVoiceStatus(wakeMode
      ? 'Mendengarkan terus. Ucapkan "Semar, status" atau perintah lain.'
      : 'Mendengar… ucapkan perintahnya, Bos.');
  }} catch (e) {{
    listening = false;
    setVoiceStatus('Mikrofon belum bisa dimulai: ' + e + ' Mencoba lagi sendiri…');
    syncMicButton();
    scheduleMicRestart(1500);
  }}
}}

function stopListening() {{
  micConfirmed = false;
  if (listenTimer !== null) {{ clearTimeout(listenTimer); listenTimer = null; }}
  micBtn.onclick = null;
  enrollSamples = null;
  stopFeatures();
  voiceWanted = false;
  pttHeld = false;
  pttBtn.classList.remove('listening');
  setVisual('idle');
  wakeMode = micAlways && !micLocked;
  wakeToggle.checked = wakeMode;
  if (recognition && listening) {{
    // Sesi yang dibatalkan diabort, bukan distop: stop() masih
    // boleh mengantar transkrip final yang harus dibuang.
    try {{
      if (recognition._semarDiscard) recognition.abort();
      else recognition.stop();
    }} catch (e) {{}}
  }}
  listening = false;
  avatarWake();
  syncMicButton();
  if (!micAlways) setVoiceStatus('Mikrofon berhenti.');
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
  var settled = false;
  var rawCallback = callback;
  callback = function () {{ if (!settled) {{ settled = true; rawCallback(); }} }};
  var askOnce = function () {{ if (!settled) {{ settled = true; askCloud(rawCallback); }} }};
  setTimeout(askOnce, 2500);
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
            askOnce();
          }}
        }}).catch(function () {{ askOnce(); }});
      }} else {{
        askOnce();
      }}
    }}).catch(function () {{ askOnce(); }});
  }} else {{
    askOnce();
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
  var confirmCloud = function () {{
    cloudConfirmed = true;
    try {{ window.localStorage.setItem('semar.voice.cloud', '1'); }} catch (e) {{}}
    micBtn.onclick = null;
    voicePrivacy.textContent = 'Mode cloud aktif: audio dikirim ke layanan pengenalan suara browser.';
    callback();
  }};
  if (navigator.permissions && navigator.permissions.query) {{
    navigator.permissions.query({{ name: 'microphone' }}).then(function (st) {{
      if (st.state === 'granted' && born === stopEpoch && voiceWanted && !privacyOn) {{
        confirmCloud();
      }}
    }}).catch(function () {{}});
  }}
  voicePrivacy.textContent = 'Mode lokal tidak tersedia. Mode cloud mengirim audio ke layanan browser (Google di Chrome, Microsoft di Edge). Izinkan sekali, sesudah itu mikrofon menyala sendiri.';
  setVoiceStatus('Klik "Izinkan mikrofon sekali" — sesudah itu SEMAR mendengar terus tanpa klik lagi.');
  micBtn.textContent = 'Izinkan mikrofon sekali';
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
    confirmCloud();
  }};
}}

mustEl('enroll-clear').addEventListener('click', function () {{
  enrollSamples = null;
  post('/voiceprint/clear', {{}}).then(render).catch(fail);
}});
if (!RecognitionCtor) {{
  mustEl('enroll').disabled = true;
  micBtn.disabled = true;
  pttBtn.disabled = true;
  wakeToggle.disabled = true;
  setVoiceStatus('Browser ini tidak mendukung pengenalan suara. Buka HUD ini di Chrome atau Edge terbaru untuk bicara ke SEMAR; perintah teks tetap jalan.');
}} else {{
  mustEl('enroll').addEventListener('click', function () {{
  if (micLocked) {{ setVoiceStatus('Berhenti darurat aktif. Tekan Reset dulu.'); return; }}
  enrollSamples = [];
  setVoiceStatus('Daftarkan suara: ucapkan "Semar, ini Bos" tiga kali.');
  if (!listening) micBtn.click();
}});
micBtn.addEventListener('click', function () {{
    if (micBtn.onclick) return; // klik konfirmasi cloud ditangani askCloud
    if (speaking) reportInterrupt('diam', 1, 'tombol', true);
    if (micAlways || listening) {{
      setMicAlways(false);
      stopListening();
      setVoiceStatus('Mikrofon dimatikan manual. Klik tombol mikrofon untuk menyalakan lagi.');
      syncMicButton();
      return;
    }}
    setMicAlways(true);
    maybeAutoMic();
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
syncMicButton();
if (micAlways) setVoiceStatus('Menyalakan mikrofon… ucapkan "Semar, …" untuk memerintah.');
maybeAutoMic();
// ---- Avatar SEMAR cyborg: panggung wayang teknologi berlapis.
// Satu rAF untuk semua; animasi hanya transform/opacity, kanvas
// latar+depan 30fps. Keadaan dari peristiwa nyata panel
// (micLevel, mouthAmp, thinkCount, speaking/listening) dan
// pergantian keadaan ditransisikan lewat cahaya yang dilunakkan,
// bukan lompatan. Wajah dan asetnya tidak disentuh.
(function avatarEngine() {{
  var stage = document.getElementById('avatar-stage');
  if (!stage) return;
  var layerFar = document.getElementById('layer-far');
  var layerMid = document.getElementById('layer-mid');
  var layerAvatar = document.getElementById('layer-avatar');
  var layerFront = document.getElementById('layer-front');
  var halo = document.getElementById('avatar-halo');
  var rimL = document.getElementById('rim-l');
  var rimR = document.getElementById('rim-r');
  var body = document.getElementById('avatar-body');
  var head = document.getElementById('avatar-headwrap');
  var jaw = document.getElementById('avatar-jaw');
  var mouth = document.getElementById('avatar-mouth');
  var irisL = document.getElementById('iris-l');
  var irisR = document.getElementById('iris-r');
  var lidL = document.getElementById('lid-l');
  var lidR = document.getElementById('lid-r');
  var rays = document.getElementById('avatar-rays');
  var ring = document.getElementById('avatar-ring');
  var ringSpin = document.getElementById('ring-spin');
  var arcMic = document.getElementById('arc-mic');
  var arcMouth = document.getElementById('arc-mouth');
  var beam = document.getElementById('frame-beam');
  var beamGlow = document.getElementById('frame-beam-glow');
  var micIndicator = document.getElementById('mic-indicator');
  var micPulse = document.getElementById('mic-pulse');
  var micLabel = document.getElementById('mic-label');
  var subtitleEl = document.getElementById('avatar-subtitle');
  var lamps = stage.querySelectorAll('.avatar-lamp');
  var modeBtn = document.getElementById('avatar-mode');
  var techCanvas = document.getElementById('avatar-tech');
  var techCtx = techCanvas && techCanvas.getContext ?
    techCanvas.getContext('2d') : null;

  var reduced = window.matchMedia &&
    window.matchMedia('(prefers-reduced-motion: reduce)').matches;

  var mode = 'penuh';
  try {{
    var saved = window.localStorage.getItem('semar.avatar.mode');
    if (saved === 'penuh' || saved === 'kecil' || saved === 'sembunyi') mode = saved;
  }} catch (e) {{}}
  function applyMode() {{
    stage.className = mode === 'penuh' ? '' : mode;
    modeBtn.textContent = 'Avatar: ' + mode;
    try {{ window.localStorage.setItem('semar.avatar.mode', mode); }} catch (e) {{}}
    wake();
  }}
  modeBtn.addEventListener('click', function () {{
    mode = mode === 'penuh' ? 'kecil' : mode === 'kecil' ? 'sembunyi' : 'penuh';
    applyMode();
  }});

  var cursorX = 0, cursorY = 0, cursorAt = -1e9;
  document.addEventListener('pointermove', function (ev) {{
    var r = stage.getBoundingClientRect();
    if (!r.width) return;
    cursorX = ((ev.clientX - (r.left + r.width / 2)) / (r.width / 2));
    cursorY = ((ev.clientY - (r.top + r.height / 2)) / (r.height / 2));
    cursorAt = performance.now();
  }}, {{ passive: true }});

  var inView = true;
  if ('IntersectionObserver' in window) {{
    new IntersectionObserver(function (entries) {{
      inView = entries[0].isIntersecting;
      wake();
    }}).observe(stage);
  }}
  document.addEventListener('visibilitychange', wake);

  function clamp(v, lo, hi) {{ return v < lo ? lo : v > hi ? hi : v; }}
  function dead(v) {{ return Math.abs(v) < 0.045 ? 0 : v; }}
  // Amplitudo mulut sintetis dari teks: speechSynthesis tidak
  // bisa dianalisis WebAudio, jadi viseme dijadwalkan dari chunk
  // yang sedang diucapkan dan disinkronkan ulang di onstart.
  var VISEME = {{ a:1, o:.85, e:.62, i:.42, u:.74, m:.05, b:.05, p:.05,
                 s:.3, f:.3, v:.3, ' ':0.08 }};
  function mouthTarget(now) {{
    if (avatarStopped) return 0;
    var text, startAt;
    if (speaking && avatarChunkAt >= 0) {{
      text = (avatarChunks[avatarChunkAt] || '').toLowerCase();
      startAt = avatarChunkStart;
    }} else if (now < avatarFallbackUntil) {{
      text = avatarFallbackText.toLowerCase();
      startAt = avatarFallbackStart;
    }} else return 0;
    if (!text) return 0;
    var rate = robotVoice() ? 0.88 : 0.98;
    var charsPerSec = 13.5 * rate;
    var pos = (now - startAt) / 1000 * charsPerSec;
    var i = Math.floor(pos);
    if (i >= text.length) return 0;
    var ch = text[i];
    if ('.!?'.indexOf(ch) >= 0) return 0;
    if (',;:'.indexOf(ch) >= 0) return 0.04;
    var v = VISEME[ch];
    if (v === undefined) v = 0.5;
    if (i === 0 || text[i - 1] === ' ') v = Math.min(1.3, v * 1.3);
    return v;
  }}

  // ---- Matriks aksara Jawa berlapis kedalaman: kolom jauh kecil
  // redup lambat, kolom dekat hanya di tepi, masker elips wajah
  // memudarkan glyph sampai nol di zona wajah.
  var AKSARA = 'ꦲꦤꦕꦫꦏꦢꦠꦱꦮꦭꦥꦝꦗꦪꦚꦩꦒꦧꦛꦔ';
  var aksaraCanvas = document.getElementById('avatar-aksara');
  var aksaraCtx = aksaraCanvas && aksaraCanvas.getContext ?
    aksaraCanvas.getContext('2d') : null;
  var fontReady = false;
  if (document.fonts && document.fonts.load) {{
    document.fonts.load('700 16px "Noto Sans Javanese"').then(function () {{
      fontReady = true; wake();
    }}, function () {{ fontReady = true; }});
    setTimeout(function () {{ fontReady = true; }}, 1500);
  }} else fontReady = true;
  var columns = [];
  (function buatKolom() {{
    // [posisi x, kedalaman 0 jauh / 1 tengah / 2 dekat tepi]
    var defs = [[.03,2],[.075,1],[.12,1],[.165,0],[.21,0],[.255,0],
                [.30,0],[.345,0],[.655,0],[.70,0],[.745,0],[.79,0],
                [.835,0],[.88,1],[.925,1],[.97,2]];
    for (var i = 0; i < defs.length; i++) {{
      columns.push({{ x: defs[i][0], depth: defs[i][1],
                     y: Math.random() * 350,
                     speed: 20 + Math.random() * 20,
                     seed: Math.floor(Math.random() * 20),
                     seq: Math.floor(Math.random() * 20) }});
    }}
  }})();
  var DEPTH_PX = [13, 17, 23], DEPTH_A = [0.32, 0.54, 0.72];
  var DEPTH_V = [0.55, 0.85, 1.15], DEPTH_TRAIL = [7, 9, 11];
  // Sprite glyph sekali render: drawImage jauh lebih ringan
  // daripada fillText ratusan kali per frame.
  var glyphSprites = null;
  function buatSprite() {{
    var colors = ['#f5c451', '#fff3c4', '#c4785a'];
    glyphSprites = [];
    for (var d = 0; d < 3; d++) {{
      glyphSprites.push([]);
      for (var ci = 0; ci < colors.length; ci++) {{
        var set = [];
        for (var gi = 0; gi < 20; gi++) {{
          var cv = document.createElement('canvas');
          cv.width = 64; cv.height = 64;
          var c2 = cv.getContext('2d');
          c2.font = '700 44px "Noto Sans Javanese"';
          c2.textAlign = 'center'; c2.textBaseline = 'middle';
          c2.fillStyle = colors[ci];
          c2.fillText(AKSARA.charAt(gi), 32, 34);
          set.push(cv);
        }}
        glyphSprites[d].push(set);
      }}
    }}
  }}
  var lastMatrix = 0, matrixDrawnStatic = false;
  function drawMatrix(now, state) {{
    if (!aksaraCtx || mode !== 'penuh' || !fontReady) return;
    if (now - lastMatrix < 33) return;
    var mdt = lastMatrix ? Math.min(120, now - lastMatrix) : 33;
    lastMatrix = now;
    var w = stage.clientWidth, h = stage.clientHeight;
    if (!w || !h) return;
    var dpr = Math.min(w > 480 ? 1.25 : 1.5, window.devicePixelRatio || 1);
    var pw = Math.round(w * dpr), ph = Math.round(h * dpr);
    if (aksaraCanvas.width !== pw || aksaraCanvas.height !== ph) {{
      aksaraCanvas.width = pw; aksaraCanvas.height = ph;
      matrixDrawnStatic = false;
    }}
    if (reduced && matrixDrawnStatic) return;
    var ctx = aksaraCtx;
    ctx.setTransform(dpr, 0, 0, dpr, 0, 0);
    ctx.clearRect(0, 0, w, h);
    ctx.textAlign = 'center';
    var sf = clamp(w / 560, 0.62, 1);
    var hp = w < 480;
    if (!glyphSprites) buatSprite();
    var speedF = reduced ? 0 : cur.matrixSpeed;
    for (var c = 0; c < columns.length; c++) {{
      // HP: 12 kolom, kolom jauh terdalam dilewati.
      if (hp && (c === 5 || c === 6 || c === 9 || c === 10)) continue;
      var col = columns[c], d = col.depth;
      var glyphPx = DEPTH_PX[d] * sf;
      var spacing = glyphPx * 1.25, trail = DEPTH_TRAIL[d];
      if (speedF > 0) {{
        col.y += col.speed * DEPTH_V[d] * speedF * mdt / 1000;
        if (col.y - trail * spacing > h + spacing) {{
          col.y = -Math.random() * 60;
          col.seed = Math.floor(Math.random() * 20);
        }}
        if (state === 'pikir') col.seq = (col.seq + mdt / 90) % 20;
      }}
      var x = col.x * w;
      if (state === 'dengar' && !reduced) {{
        x += (w / 2 - x) * 0.04 * ringAmp;
      }}
      ctx.font = '700 ' + glyphPx.toFixed(1) + 'px "Noto Sans Javanese"';
      for (var i = 0; i < trail; i++) {{
        var y = col.y - i * spacing;
        if (y < -spacing || y > h + spacing) continue;
        // Masker wajah: nol di dalam elips, memudar masuk perlahan.
        var ex = (x / w - 0.5) / 0.20, ey = (y / h - 0.39) / 0.26;
        var dist = Math.sqrt(ex * ex + ey * ey);
        if (dist < 1) continue;
        var mask = clamp((dist - 1) / 0.5, 0, 1);
        var fade = 1 - i / trail;
        var alpha = DEPTH_A[d] * cur.matrixAlpha *
          (0.22 + 0.78 * fade) * mask;
        if (alpha < 0.012) continue;
        var giRaw = state === 'pikir' ? Math.floor(col.seq) - i :
          col.seed + i * 7 + Math.floor(col.y / spacing);
        var gi = ((giRaw % 20) + 20) % 20;
        var colorIdx = state === 'berhenti' ? 2 : i === 0 ? 1 : 0;
        var drawA = i === 0 && state !== 'berhenti' ?
          clamp(alpha * 1.5, 0, 0.95) : alpha;
        ctx.globalAlpha = clamp(drawA, 0, 1);
        var gs = glyphPx * 1.45;
        ctx.drawImage(glyphSprites[d][colorIdx][gi],
          x - gs / 2, y - gs / 2, gs, gs);
      }}
    }}
    ctx.globalAlpha = 1;
    if (reduced) matrixDrawnStatic = true;
  }}

  var stageTextCache = {{}};
  function stageSet(key, el, text) {{
    if (el && stageTextCache[key] !== text) {{
      stageTextCache[key] = text; el.textContent = text;
    }}
  }}

  // Filter tampilan: bawaan Bos saturasi 150%, bayangan 130%
  // (basis 100% = blur box-shadow 30px), kontras 150%.
  var satSlider = mustEl('av-sat');
  var shadowSlider = mustEl('av-shadow');
  var contrastSlider = mustEl('av-contrast');
  // Nilai slider tampilan dipersistensi; tanpa simpanan yang
  // sah, bawaan HTML tetap 150/130/150.
  [[satSlider, 'semar.avatar.sat', 50, 200],
   [shadowSlider, 'semar.avatar.shadow', 0, 200],
   [contrastSlider, 'semar.avatar.contrast', 50, 200]].forEach(function (cfg) {{
    if (!cfg[0]) return;
    try {{
      var savedVal = parseFloat(window.localStorage.getItem(cfg[1]));
      if (isFinite(savedVal)) {{
        cfg[0].value = String(Math.min(cfg[3], Math.max(cfg[2], savedVal)));
      }}
    }} catch (e) {{}}
  }});
  function applyFilter() {{
    var sat = satSlider ? Number(satSlider.value) : 150;
    var shadow = shadowSlider ? Number(shadowSlider.value) : 130;
    var con = contrastSlider ? Number(contrastSlider.value) : 150;
    var berhenti = shownState === 'berhenti';
    stage.style.filter =
      'saturate(' + ((sat / 100) * (berhenti ? 0.55 : 1)).toFixed(3) + ') ' +
      'contrast(' + ((con / 100) * (berhenti ? 0.95 : 1)).toFixed(3) + ') ' +
      'brightness(' + (berhenti ? 0.82 : 1) + ')';
    stage.style.boxShadow =
      '0 0 34px rgba(232,184,75,.18) inset, 0 10px ' +
      (30 * shadow / 100).toFixed(1) + 'px rgba(0,0,0,.55)';
    try {{
      window.localStorage.setItem('semar.avatar.sat', String(sat));
      window.localStorage.setItem('semar.avatar.shadow', String(shadow));
      window.localStorage.setItem('semar.avatar.contrast', String(con));
    }} catch (e) {{}}
    var pairs = [['av-sat-val', sat], ['av-shadow-val', shadow],
                 ['av-contrast-val', con]];
    for (var i = 0; i < pairs.length; i++) {{
      var el = document.getElementById(pairs[i][0]);
      if (el) el.textContent = pairs[i][1] + '%';
    }}
  }}
  [satSlider, shadowSlider, contrastSlider].forEach(function (el) {{
    if (el) el.addEventListener('input', function () {{
      applyFilter(); wake();
    }});
  }});

  // ---- Lapisan depan: cincin orbit beruas, partikel menempel
  // geometri orbit, paket data di jalur sirkuit tepi, busur titik
  // suara di bawah dada, sapuan sheen zirah di bawah dagu.
  // Semua dari keadaan nyata; berhenti = redup diam;
  // reduced-motion = gambar statis sekali per keadaan.
  var particles = [];
  for (var pi0 = 0; pi0 < 38; pi0++) {{
    particles.push({{ ring: pi0 % 2, ang: pi0 * 2.39996,
      size: 1.5 + (pi0 % 4) * 0.5, phase: pi0 * 1.37,
      tw: 1.4 + (pi0 % 5) * 0.35 }});
  }}
  var voiceDots = [];
  for (var vd = 0; vd < 27; vd++) voiceDots.push(0);
  var lastTech = 0, techStaticDrawn = false;
  var orbitAng = 0, dashOff1 = 0, dashOff2 = 0;
  function drawTech(now, state, micAmp, amp) {{
    if (!techCtx || mode !== 'penuh') return;
    if (now - lastTech < 33) return;
    var mdt = lastTech ? Math.min(120, now - lastTech) : 33;
    lastTech = now;
    var w = stage.clientWidth, h = stage.clientHeight;
    if (!w || !h) return;
    var dpr = Math.min(w > 480 ? 1.25 : 1.5, window.devicePixelRatio || 1);
    var pw = Math.round(w * dpr), ph = Math.round(h * dpr);
    if (techCanvas.width !== pw || techCanvas.height !== ph) {{
      techCanvas.width = pw; techCanvas.height = ph;
      techStaticDrawn = false;
    }}
    if (reduced && techStaticDrawn) return;
    var ctx = techCtx;
    ctx.setTransform(dpr, 0, 0, dpr, 0, 0);
    ctx.clearRect(0, 0, w, h);
    var stopped = state === 'berhenti';
    var t = reduced || stopped ? 0 : now / 1000;
    var energy = cur.energy;
    var gold = stopped ? '196,120,90' : '255,210,74';
    var cyan = stopped ? '150,100,88' : '57,198,255';
    var cx = w / 2, cy = h * 0.406, sf = clamp(w / 560, 0.62, 1);
    if (!reduced && !stopped) {{
      orbitAng += mdt / 1000 * 0.055 * cur.orbit;
      dashOff1 += mdt / 1000 * 9 * cur.orbit;
      dashOff2 -= mdt / 1000 * 6 * cur.orbit;
    }}
    // Dua cincin elips beruas berputar berlawanan sangat lambat.
    var rings = [
      {{ rx: 0.315, ry: 0.485, dash: [30, 16], off: dashOff1, col: gold, a: 0.30 }},
      {{ rx: 0.352, ry: 0.528, dash: [3, 11], off: dashOff2, col: cyan, a: 0.34 }}
    ];
    for (var ri = 0; ri < rings.length; ri++) {{
      var rg = rings[ri];
      ctx.save();
      ctx.strokeStyle = 'rgba(' + rg.col + ',' +
        (rg.a * (0.45 + energy * 0.75)).toFixed(3) + ')';
      ctx.lineWidth = ri === 1 ? 1.6 : 1.2;
      ctx.setLineDash(rg.dash);
      ctx.lineDashOffset = rg.off;
      ctx.beginPath();
      ctx.ellipse(cx, cy, rg.rx * w, rg.ry * h, 0, 0, Math.PI * 2);
      ctx.stroke();
      ctx.restore();
    }}
    // Partikel data rapi di orbit, tidak melintasi zona wajah.
    var pCount = w < 480 ? 20 : particles.length;
    for (var qi = 0; qi < pCount; qi++) {{
      var p = particles[qi], pr = rings[p.ring];
      var ang = p.ang + orbitAng * (p.ring ? -1.4 : 1);
      var px = cx + Math.cos(ang) * pr.rx * w;
      var py = cy + Math.sin(ang) * pr.ry * h;
      var ex2 = (px / w - 0.5) / 0.21, ey2 = (py / h - 0.39) / 0.27;
      if (ex2 * ex2 + ey2 * ey2 < 1.1) continue;
      var tw = reduced || stopped ? 0.6 :
        0.5 + 0.5 * Math.sin(t * p.tw + p.phase);
      var pa = (0.14 + tw * 0.6) * (0.3 + energy * 0.85);
      ctx.fillStyle = 'rgba(' + (p.ring ? cyan : gold) + ',' +
        clamp(pa, 0, 0.85).toFixed(3) + ')';
      ctx.beginPath();
      ctx.arc(px, py, p.size * sf * (0.8 + tw * 0.4), 0, Math.PI * 2);
      ctx.fill();
    }}
    // Paket data mengalir di jalur sirkuit tepi kiri/kanan.
    var paths = [
      [[0, .15], [.20, .15], [.25, .24], [.38, .24]],
      [[1, .13], [.80, .13], [.75, .22], [.62, .22]],
      [[0, .68], [.17, .68], [.23, .60], [.33, .60]],
      [[1, .66], [.83, .66], [.77, .58], [.67, .58]],
      [[0, .89], [.21, .89], [.27, .81], [.37, .81]],
      [[1, .88], [.79, .88], [.73, .80], [.63, .80]]
    ];
    var speed = stopped || reduced ? 0 :
      state === 'pikir' ? 0.34 : state === 'bicara' ? 0.27 : 0.17;
    for (var pi = 0; pi < paths.length; pi++) {{
      var pts = paths[pi], segs = [], total = 0;
      for (var si = 1; si < pts.length; si++) {{
        var dx = (pts[si][0] - pts[si-1][0]) * w;
        var dy = (pts[si][1] - pts[si-1][1]) * h;
        var len = Math.sqrt(dx * dx + dy * dy);
        segs.push(len); total += len;
      }}
      for (var pk = 0; pk < 3; pk++) {{
        var frac = ((t * speed + pi * 0.173) % 1) - pk * 0.012;
        if (frac < 0) continue;
        var dist = frac * total, qx = pts[0][0] * w, qy = pts[0][1] * h;
        for (var sj = 0; sj < segs.length; sj++) {{
          if (dist <= segs[sj]) {{
            var f = segs[sj] ? dist / segs[sj] : 0;
            qx = (pts[sj][0] + (pts[sj+1][0] - pts[sj][0]) * f) * w;
            qy = (pts[sj][1] + (pts[sj+1][1] - pts[sj][1]) * f) * h;
            break;
          }}
          dist -= segs[sj];
          qx = pts[sj+1][0] * w; qy = pts[sj+1][1] * h;
        }}
        var fade = Math.sin(frac * Math.PI) * (1 - pk * 0.32);
        ctx.fillStyle = 'rgba(' + (pi % 2 ? cyan : gold) + ',' +
          ((0.12 + energy * 0.7) * fade).toFixed(3) + ')';
        ctx.beginPath();
        ctx.arc(qx, qy, (2.1 - pk * 0.5) * sf, 0, Math.PI * 2);
        ctx.fill();
      }}
    }}
    // Sapuan sheen logam di zirah saja, terpotong di bawah dagu.
    if (!reduced && !stopped) {{
      var sheenCycle = t % 7;
      if (sheenCycle < 0.9) {{
        var sp = sheenCycle / 0.9;
        var sx = w * (0.18 + sp * 0.64);
        ctx.save();
        ctx.beginPath();
        ctx.rect(w * 0.14, h * 0.58, w * 0.72, h * 0.42);
        ctx.clip();
        var grad = ctx.createLinearGradient(sx - w * 0.09, h, sx + w * 0.09, h * 0.55);
        var sa = Math.sin(sp * Math.PI) * 0.10;
        grad.addColorStop(0, 'rgba(255,246,220,0)');
        grad.addColorStop(0.5, 'rgba(255,246,220,' + sa.toFixed(3) + ')');
        grad.addColorStop(1, 'rgba(255,246,220,0)');
        ctx.fillStyle = grad;
        ctx.fillRect(w * 0.14, h * 0.58, w * 0.72, h * 0.42);
        ctx.restore();
      }}
    }}
    // Busur titik suara di bawah dada: naik cepat, turun lambat,
    // dari amplitudo nyata yang sama dengan lip-sync.
    ctx.strokeStyle = 'rgba(' + gold + ',' +
      (0.14 + energy * 0.14).toFixed(3) + ')';
    ctx.lineWidth = 1;
    ctx.beginPath();
    for (var ai = 0; ai < voiceDots.length; ai++) {{
      var af = ai / (voiceDots.length - 1);
      var ax = w * (0.285 + af * 0.43);
      var ay = h * (0.802 + 0.018 * Math.sin(af * Math.PI));
      if (ai === 0) ctx.moveTo(ax, ay); else ctx.lineTo(ax, ay);
    }}
    ctx.stroke();
    for (var vi = 0; vi < voiceDots.length; vi++) {{
      var vf = vi / (voiceDots.length - 1);
      var env = Math.sin(vf * Math.PI);
      var target;
      if (stopped) target = 0.02;
      else if (state === 'bicara') {{
        target = clamp(amp, 0, 1) * (0.35 + 0.65 * env) *
          (0.78 + 0.22 * Math.sin(t * 9 - vi * 0.55));
      }} else if (state === 'dengar') {{
        target = micAmp * (0.35 + 0.65 * env) *
          (0.78 + 0.22 * Math.sin(t * 7 - vi * 0.5));
      }} else if (state === 'pikir') {{
        target = 0.16 + 0.13 * Math.sin(t * 3.2 - vi * 0.42);
      }} else target = reduced ? 0.06 : 0.05 + 0.03 * Math.sin(t * 1.3 + vi * 0.3);
      var coeff = target > voiceDots[vi] ? 0.55 : 0.16;
      voiceDots[vi] += (target - voiceDots[vi]) * coeff;
      var lvl = clamp(voiceDots[vi], 0, 1);
      var vx = w * (0.285 + vf * 0.43);
      var vy = h * (0.802 + 0.018 * Math.sin(vf * Math.PI)) - lvl * h * 0.05;
      var vr = (2.2 + lvl * 3.4) * sf;
      ctx.fillStyle = 'rgba(0,0,0,0.5)';
      ctx.beginPath();
      ctx.arc(vx, vy, vr + 1.3 * sf, 0, Math.PI * 2);
      ctx.fill();
      ctx.fillStyle = 'rgba(' + (state === 'dengar' ? cyan : gold) + ',' +
        (0.45 + lvl * 0.55).toFixed(3) + ')';
      ctx.beginPath();
      ctx.arc(vx, vy, vr, 0, Math.PI * 2);
      ctx.fill();
    }}
    if (reduced) techStaticDrawn = true;
  }}

  var raf = 0, last = 0;
  var eyeX = 0, eyeY = 0, headX = 0, headY = 0, headRot = 0;
  var bodyX = 0, mouthAmp = 0, ringAmp = 0, ringRot = 0;
  var parX = 0, parY = 0, beamOff = 0, lastBeam = 0;
  var nextBlink = performance.now() + 1800, blinkStart = -1;
  var shownState = '';
  var introStart = performance.now();
  var subtitleShown = '', subtitleHideAt = 0;
  // Parameter cahaya keadaan yang dilunakkan (transisi 350-600ms).
  var cur = {{ energy: 0.35, glow: 0.42, rim: 0.5, matrixSpeed: 0.8,
               matrixAlpha: 0.95, beamSpeed: 11, beamAlpha: 0.85, orbit: 1 }};

  function frame(now) {{
    raf = 0;
    if (mode === 'sembunyi' || document.hidden || !inView) {{ last = 0; return; }}
    // Reduced-motion: gambar satu frame statis lalu berhenti;
    // wake() dari transisi keadaan/input/suara membangunkan lagi.
    if (!reduced) raf = requestAnimationFrame(frame);
    var dt = last ? Math.min(80, now - last) : 16.7;
    last = now;
    var t = now / 1000;
    var scale = (stage.clientWidth || 560) / 560;

    var state = avatarStopped ? 'berhenti' :
      (speaking || now < avatarFallbackUntil) ? 'bicara' :
      (listening && micConfirmed) ? 'dengar' : thinkCount > 0 ? 'pikir' : 'idle';
    if (state !== shownState) {{
      shownState = state;
      stage.setAttribute('data-state', state);
      stage.classList.toggle('berhenti', state === 'berhenti');
      matrixDrawnStatic = false;
      techStaticDrawn = false;
      applyFilter();
    }}

    // Tatapan: kursor bila baru bergerak, selain itu mengembara.
    var gx, gy, cursorFresh = now - cursorAt < 6000;
    if (!reduced && state !== 'berhenti' && cursorFresh) {{
      gx = dead(clamp(cursorX, -1, 1));
      gy = dead(clamp(cursorY, -1, 1));
    }} else if (reduced || state === 'berhenti') {{ gx = 0; gy = 0; }}
    else {{
      gx = Math.sin(t * 0.37) * 0.55 + Math.sin(t * 0.13 + 1.7) * 0.3;
      gy = Math.sin(t * 0.29 + 0.6) * 0.4;
      if (state === 'dengar') {{ gx *= 0.35; gy = 0.18; }}
      if (state === 'pikir') {{ gx = Math.sin(t * 0.9) * 0.5; gy = -0.35; }}
    }}
    var aEye = 1 - Math.exp(-dt / 80);
    var aHead = 1 - Math.exp(-dt / 210);
    eyeX += (gx * 2.2 * scale - eyeX) * aEye;
    eyeY += (gy * 1.8 * scale - eyeY) * aEye;
    headX += (gx * 7 * scale - headX) * aHead;
    headY += (gy * 4.5 * scale - headY) * aHead;
    headRot += (gx * 3 - headRot) * aHead;
    bodyX += (headX * 0.35 - bodyX) * (1 - Math.exp(-dt / 320));

    var breath = reduced ? 1 : 1 + 0.0025 * (1 - Math.cos(t * Math.PI * 2 / 4.8));
    body.style.transform = 'translateX(' + bodyX.toFixed(2) + 'px) scaleY(' +
      breath.toFixed(4) + ')';
    head.style.transform = 'translate(' + headX.toFixed(2) + 'px,' +
      headY.toFixed(2) + 'px) rotate(' + headRot.toFixed(2) + 'deg)';
    var irisT = 'translate(calc(-50% + ' + eyeX.toFixed(2) + 'px), calc(-50% + ' +
      eyeY.toFixed(2) + 'px))';
    irisL.style.transform = irisT;
    irisR.style.transform = irisT;

    // Kedip acak 2,8-5,5 detik, kelopak gradien kulit karikatur.
    if (!reduced && blinkStart < 0 && now >= nextBlink && state !== 'berhenti') blinkStart = now;
    var lid = 0;
    if (blinkStart >= 0) {{
      var bp = (now - blinkStart) / 170;
      if (bp >= 1) {{
        blinkStart = -1;
        nextBlink = now + 2800 + Math.random() * 2700;
      }} else lid = Math.sin(bp * Math.PI);
    }}
    var lidT = 'translate(-50%,-56%) scaleY(' + lid.toFixed(3) + ')';
    lidL.style.transform = lidT;
    lidR.style.transform = lidT;

    // Lip-sync: attack cepat, decay lebih lambat. Bukaan rahang
    // maks 8px pada panggung 560px; sudut senyum tetap naik.
    var target = mouthTarget(now);
    var tau = target > mouthAmp ? 32 : 105;
    mouthAmp = reduced ? target :
      mouthAmp + (target - mouthAmp) * (1 - Math.exp(-dt / tau));
    var open = Math.min(8, mouthAmp * 8.4) * scale;
    jaw.style.transform = 'translateY(' + open.toFixed(2) + 'px)';
    mouth.style.opacity = clamp(mouthAmp * 1.9, 0, 1).toFixed(3);
    mouth.style.transform = 'scaleY(' + (0.25 + mouthAmp * 1.05).toFixed(3) + ')';

    // Level mikrofon nyata, meluruh halus.
    micLevel *= Math.exp(-dt / 180);
    var micTarget = listening && state !== 'berhenti' ? clamp(micLevel, 0, 1) : 0;
    ringAmp += (micTarget - ringAmp) * (1 - Math.exp(-dt / 90));

    // Bahasa keadaan: target cahaya/gerak per keadaan, dilunakkan
    // satu kali untuk semua pemakai (halo, rim, matriks, orbit,
    // cahaya bingkai) supaya transisi mulus tanpa lompatan.
    var amp = clamp(mouthAmp, 0, 1);
    var tg;
    if (state === 'berhenti') {{
      tg = {{ energy: 0, glow: 0.16, rim: 0.14, matrixSpeed: 0,
              matrixAlpha: 0.45, beamSpeed: 0, beamAlpha: 0.15, orbit: 0.08 }};
    }} else if (state === 'bicara') {{
      tg = {{ energy: 0.5 + amp * 0.5, glow: 0.55 + amp * 0.22, rim: 0.65 + amp * 0.3,
              matrixSpeed: 1.15, matrixAlpha: 1.05, beamSpeed: 25,
              beamAlpha: 0.95, orbit: 1.4 }};
    }} else if (state === 'dengar') {{
      tg = {{ energy: 0.45 + ringAmp * 0.55, glow: 0.58 + ringAmp * 0.16,
              rim: 0.7 + ringAmp * 0.25, matrixSpeed: 1 + ringAmp * 0.5,
              matrixAlpha: 1 + ringAmp * 0.3, beamSpeed: 16,
              beamAlpha: 0.9, orbit: 1.15 }};
    }} else if (state === 'pikir') {{
      var pulse = reduced ? 0.5 :
        0.5 + 0.5 * Math.sin(t * Math.PI * 2 / 1.8);
      tg = {{ energy: 0.85, glow: 0.46 + pulse * 0.18, rim: 0.72,
              matrixSpeed: 1.6, matrixAlpha: 1.25, beamSpeed: 20,
              beamAlpha: 0.9, orbit: 2.5 }};
    }} else {{
      var napas = reduced ? 0 : Math.sin(t * Math.PI * 2 / 4.8);
      tg = {{ energy: 0.35, glow: 0.42 + napas * 0.07, rim: 0.5 + napas * 0.06,
              matrixSpeed: 0.8, matrixAlpha: 0.95, beamSpeed: 11,
              beamAlpha: 0.8, orbit: 1 }};
    }}
    if (reduced) {{
      tg.matrixSpeed = 0; tg.beamSpeed = 0; tg.orbit = 0;
      tg.beamAlpha = Math.min(tg.beamAlpha, 0.3);
    }}
    var aState = reduced ? 1 : 1 - Math.exp(-dt / 190);
    for (var key in tg) cur[key] += (tg[key] - cur[key]) * aState;

    // Paralaks berlapis mengikuti kursor; tanpa kursor hanyut
    // kamera otomatis sangat lambat (14 detik, 40% amplitudo).
    var parTx, parTy;
    if (reduced) {{ parTx = 0; parTy = 0; }}
    else if (cursorFresh && state !== 'berhenti') {{
      parTx = clamp(cursorX, -1, 1); parTy = clamp(cursorY, -1, 1);
    }} else {{
      var drift = state === 'berhenti' ? 0.1 : 0.4;
      parTx = Math.sin(t * Math.PI * 2 / 14) * drift;
      parTy = Math.cos(t * Math.PI * 2 / 14) * drift * 0.7;
    }}
    var aPar = 1 - Math.exp(-dt / 270);
    parX += (parTx - parX) * aPar;
    parY += (parTy - parY) * aPar;
    layerFar.style.transform = 'translate(' + (-4 * parX * scale).toFixed(2) +
      'px,' + (-2.6 * parY * scale).toFixed(2) + 'px) scale(1.045)';
    layerMid.style.transform = 'translate(' + (-7 * parX * scale).toFixed(2) +
      'px,' + (-4.5 * parY * scale).toFixed(2) + 'px) scale(1.025)';
    layerAvatar.style.transform = 'translate(' + (3 * parX * scale).toFixed(2) +
      'px,' + (2 * parY * scale).toFixed(2) + 'px) scale(1.008)';
    layerFront.style.transform = 'translate(' + (9 * parX * scale).toFixed(2) +
      'px,' + (5.5 * parY * scale).toFixed(2) + 'px) scale(1.03)';

    // Iris masuk sekali saat panel dibuka: lapisan muncul
    // berurutan jauh ke depan selama 900ms.
    var introP = reduced ? 1 : clamp((now - introStart) / 900, 0, 1);
    if (introP < 1) {{
      layerFar.style.opacity = clamp(introP * 1.5, 0, 1).toFixed(3);
      layerMid.style.opacity = clamp(introP * 1.5 - 0.18, 0, 1).toFixed(3);
      layerAvatar.style.opacity = clamp(introP * 1.5 - 0.36, 0, 1).toFixed(3);
      layerFront.style.opacity = clamp(introP * 1.5 - 0.54, 0, 1).toFixed(3);
    }} else if (layerFar.style.opacity !== '1') {{
      layerFar.style.opacity = '1'; layerMid.style.opacity = '1';
      layerAvatar.style.opacity = '1'; layerFront.style.opacity = '1';
    }}

    // Halo blencong + rim light bahu mengikuti keadaan.
    var haloScale = 1 + (state === 'bicara' ? amp * 0.03 :
      state === 'dengar' ? ringAmp * 0.02 : 0);
    halo.style.opacity = clamp(cur.glow, 0, 0.8).toFixed(3);
    halo.style.transform = 'scale(' + haloScale.toFixed(4) + ')';
    rimL.style.opacity = clamp(cur.rim, 0, 1).toFixed(3);
    rimR.style.opacity = clamp(cur.rim * 0.8, 0, 1).toFixed(3);

    // Cahaya berjalan mengelilingi bingkai gunungan.
    if (!reduced) beamOff = (beamOff - cur.beamSpeed * dt / 1000) % 100;
    if (beam && now - lastBeam >= 33) {{
      lastBeam = now;
      beam.setAttribute('stroke-dashoffset', beamOff.toFixed(2));
      beam.setAttribute('opacity', cur.beamAlpha.toFixed(3));
      if (beamGlow) {{
        beamGlow.setAttribute('stroke-dashoffset', beamOff.toFixed(2));
        beamGlow.setAttribute('opacity', (cur.beamAlpha * 0.2).toFixed(3));
      }}
    }}

    // Air mancur sinar kuncung mengikuti keadaan.
    var rayOpacity, raySpread = 1;
    if (state === 'berhenti') rayOpacity = 0;
    else if (state === 'bicara') {{
      rayOpacity = 0.62 + mouthAmp * 0.38;
      raySpread = 1 + mouthAmp * 0.05;
    }} else if (state === 'dengar') {{
      rayOpacity = 0.78 + ringAmp * 0.22;
      raySpread = 1 + ringAmp * 0.08;
    }} else if (state === 'pikir') {{
      rayOpacity = 0.45 + 0.5 * Math.pow(Math.max(0, Math.sin(t * Math.PI * 2 * 0.8)), 3);
      raySpread = 1 + 0.04 * Math.sin(t * Math.PI * 2 * 0.8);
    }} else rayOpacity = reduced ? 0.6 : 0.68 + 0.14 * Math.sin(t * Math.PI * 2 / 4.8);
    var sway = reduced || state === 'berhenti' ? 0 : Math.sin(t * 0.9) * 1.6;
    rays.style.opacity = clamp(rayOpacity, 0, 1).toFixed(3);
    rays.style.transform = 'rotate(' + sway.toFixed(2) + 'deg) scaleX(' +
      raySpread.toFixed(3) + ')';

    // Cincin HUD beruas: berputar lambat selalu, busur kiri level
    // mikrofon nyata, busur kanan amplitudo bicara.
    if (!reduced) ringRot = (ringRot + dt * 0.006 * cur.orbit) % 360;
    ringSpin.style.transform = 'rotate(' + ringRot.toFixed(2) + 'deg)';
    arcMic.setAttribute('stroke-dasharray',
      (ringAmp * 384).toFixed(1) + ' 384');
    arcMic.setAttribute('opacity',
      (listening && state !== 'berhenti' ? 0.35 + ringAmp * 0.65 : 0).toFixed(3));
    arcMouth.setAttribute('stroke-dasharray',
      (amp * 384).toFixed(1) + ' 384');
    arcMouth.setAttribute('opacity',
      (state === 'bicara' ? 0.4 + mouthAmp * 0.6 : 0).toFixed(3));
    ring.style.opacity = (0.55 + cur.energy * 0.45).toFixed(3);

    // Panggung hanya memuat mikrofon ON/OFF dan subtitle.
    // ON hanya saat pengenalan suara benar-benar mendengar.
    var micOn = micConfirmed && listening && state !== 'berhenti';
    if (stageTextCache.micOn !== micOn) {{
      stageTextCache.micOn = micOn;
      micIndicator.className = micOn ? 'on' : 'off';
    }}
    stageSet('mic', micLabel, micOn ? 'Mikrofon ON' : 'Mikrofon OFF');
    if (micPulse) {{
      if (micOn && !reduced) {{
        var phase = (now % 1600) / 1600;
        micPulse.style.opacity = (0.55 * (1 - phase)).toFixed(3);
        micPulse.style.transform = 'scale(' + (1 + phase * 0.16).toFixed(3) +
          ',' + (1 + phase * 0.55).toFixed(3) + ')';
      }} else micPulse.style.opacity = '0';
    }}
    // Subtitle pill kaca: muncul naik+fade, bertahan 900ms sesudah
    // ucapan selesai untuk dibaca, lalu fade hilang.
    var subtitle = state !== 'bicara' ? '' :
      avatarChunkAt >= 0 ? (avatarChunks[avatarChunkAt] || '') :
      now < avatarFallbackUntil ? avatarFallbackText : '';
    if (subtitle) {{
      subtitleHideAt = 0;
      if (subtitle !== subtitleShown) {{
        subtitleShown = subtitle;
        subtitleEl.textContent = subtitle;
      }}
      if (!subtitleEl.classList.contains('tampil')) {{
        subtitleEl.classList.add('tampil');
      }}
    }} else if (subtitleShown) {{
      if (!subtitleHideAt) subtitleHideAt = now + 900;
      if (now >= subtitleHideAt) {{
        subtitleShown = '';
        subtitleHideAt = 0;
        subtitleEl.classList.remove('tampil');
        subtitleEl.textContent = '';
      }}
    }}

    drawMatrix(now, state);
    drawTech(now, state, ringAmp, mouthAmp);

    // Lampu zirah berdenyut halus mengikuti keadaan.
    for (var i = 0; i < lamps.length; i++) {{
      var base = state === 'berhenti' ? 0.12 :
        state === 'bicara' ? 0.68 + mouthAmp * 0.28 :
        state === 'dengar' ? 0.64 + ringAmp * 0.32 : 0.66;
      lamps[i].style.opacity = clamp(
        base + (reduced ? 0 : 0.09 * Math.sin(t * Math.PI * 2 * 0.7 + i * 1.9)),
        0.05, 1).toFixed(3);
    }}
    if (reduced) {{
      last = 0;
      var wakeAt = 0;
      if (subtitleHideAt > now) wakeAt = subtitleHideAt;
      if (avatarFallbackUntil > now) {{
        wakeAt = wakeAt ? Math.min(wakeAt, avatarFallbackUntil)
          : avatarFallbackUntil;
      }}
      if (wakeAt) setTimeout(wake, Math.max(0, wakeAt - now));
    }}
  }}
  function wake() {{
    if (!raf && mode !== 'sembunyi' && !document.hidden && inView) {{
      last = 0;
      raf = requestAnimationFrame(frame);
    }}
  }}
  window.__avatarWake = wake;
  applyMode();
  applyFilter();
}})();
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
    fn hentikan_layanan_latar_mematikan_daemon_companion_dan_generasi() {
        let konfig = crate::daemon::KonfigDaemon {
            pantau_clipboard: false,
            pantau_fokus: false,
            ..crate::daemon::KonfigDaemon::default()
        };
        let (daemon, rx) = crate::daemon::DaemonHandle::mulai(konfig).unwrap();
        let perintah: Arc<dyn Fn(String) -> String + Send + Sync> = Arc::new(|teks: String| teks);
        let darurat: Arc<dyn Fn() -> bool + Send + Sync> = Arc::new(|| false);
        let (companion, _pairing) =
            crate::kapabilitas::mulai_companion("127.0.0.1:0".parse().unwrap(), perintah, darurat)
                .unwrap();
        let saklar = companion.saklar.clone();
        assert!(!saklar.mati());
        let mandor_state = Mutex::new(MandorState {
            generation: 7,
            daemon: Some(daemon),
            daemon_rx: Some(rx),
            companion: Some(companion),
            ..MandorState::default()
        });
        hentikan_layanan_latar(&mandor_state);
        {
            let state = mandor_state.lock().unwrap();
            assert!(state.daemon.is_none(), "daemon wajib mati");
            assert!(state.daemon_rx.is_none(), "daemon_rx wajib kosong");
            assert!(state.companion.is_none(), "companion wajib mati");
            assert_eq!(state.generation, 8, "generasi wajib naik sekali");
        }
        assert!(saklar.mati(), "saklar companion wajib mati");
        // Panggilan kedua (mis. /stop sesudah /command berhenti)
        // aman dan tetap menaikkan generasi.
        hentikan_layanan_latar(&mandor_state);
        assert_eq!(mandor_state.lock().unwrap().generation, 9);
    }

    #[test]
    fn rate_route_hapus_skill_episode_masuk_ember_perintah() {
        assert_eq!(rate_route("/skill/hapus", false), Some("command"));
        assert_eq!(rate_route("/episode/hapus", false), Some("command"));
        assert_eq!(rate_route("/skill/daftar", false), None);
        assert_eq!(rate_route("/episode/daftar", false), None);
        // Jalur darurat lama tidak berubah.
        assert_eq!(rate_route("/command", true), None);
        assert_eq!(rate_route("/command", false), Some("command"));
        assert_eq!(rate_route("/stop", false), None);
        assert_eq!(rate_route("/reset", false), None);
    }

    #[test]
    fn hapus_skill_episode_403_saat_berhenti_daftar_tetap_boleh() {
        let dir = std::env::temp_dir().join(format!(
            "semar-server-hapus-403-{}-{}",
            std::process::id(),
            random_hex(4)
        ));
        std::fs::create_dir_all(&dir).unwrap();
        let engine = Engine::new(
            crate::sandbox::Sandbox::open(&dir).unwrap(),
            std::collections::BTreeMap::new(),
            Box::new(crate::engine::SystemLauncher),
        )
        .unwrap();
        engine.emergency_stop();
        for (path, body) in [
            ("/skill/hapus", r#"{"nama":"apa-pun"}"#),
            ("/episode/hapus", r#"{"id":1}"#),
        ] {
            let (code, json) = handle_pilar_route(&engine, path, body);
            assert_eq!(code, 403, "{path}: {json}");
            assert!(json.contains("Berhenti darurat"), "{path}: {json}");
        }
        for path in ["/skill/daftar", "/episode/daftar"] {
            let (code, _) = handle_pilar_route(&engine, path, "{}");
            assert_eq!(code, 200, "{path}");
        }
        std::fs::remove_dir_all(dir).ok();
    }

    #[test]
    fn rute_otak_hormati_privasi_dan_berhenti_darurat() {
        let dir = std::env::temp_dir().join(format!(
            "semar-server-otak-{}-{}",
            std::process::id(),
            random_hex(4)
        ));
        std::fs::create_dir_all(&dir).unwrap();
        let engine = Engine::new(
            crate::sandbox::Sandbox::open(&dir).unwrap(),
            std::collections::BTreeMap::new(),
            Box::new(crate::engine::SystemLauncher),
        )
        .unwrap();
        let brain = Brain {
            planner: Mutex::new(None),
            label: Mutex::new(None),
            otak: Some(Arc::new(OtakStore::new(dir.join("otak-uji.json")))),
            bridge_locked: false,
        };
        // Mode privasi: tes sambungan tidak egress.
        engine.handle_command("mode privasi nyala");
        let (code, json) = handle_otak_route(
            &engine,
            &brain,
            "/otak/tes",
            r#"{"provider":"openai","key":"sk-test"}"#,
        );
        assert_eq!(code, 200);
        assert!(json.contains("\"ok\":false"), "{json}");
        // Berhenti darurat: tes/simpan/hapus dibekukan, status boleh.
        engine.emergency_stop();
        for path in ["/otak/tes", "/otak/simpan", "/otak/hapus"] {
            let (code, json) = handle_otak_route(&engine, &brain, path, "{}");
            assert_eq!(code, 403, "{path}: {json}");
        }
        let (code, _) = handle_otak_route(&engine, &brain, "/otak/status", "");
        assert_eq!(code, 200);
        std::fs::remove_dir_all(dir).ok();
    }

    #[test]
    fn rute_pencarian_tanpa_otak_status_boleh_saat_berhenti_simpan_beku() {
        let dir = std::env::temp_dir().join(format!(
            "semar-server-pencarian-{}-{}",
            std::process::id(),
            random_hex(4)
        ));
        std::fs::create_dir_all(&dir).unwrap();
        let engine = Engine::new(
            crate::sandbox::Sandbox::open(&dir).unwrap(),
            std::collections::BTreeMap::new(),
            Box::new(crate::engine::SystemLauncher),
        )
        .unwrap();
        let jalur = dir.join("pencarian-uji.json");
        // Simpan + status bekerja tanpa brain.otak sama sekali.
        let (code, json) = handle_pencarian_route_di(
            &engine,
            "/pencarian/simpan",
            r#"{"tinyfish_key":"tf-uji-123","keenable_key":""}"#,
            &jalur,
        );
        assert_eq!(code, 200, "{json}");
        assert!(json.contains("\"ok\":true"), "{json}");
        assert!(json.contains("\"ada_tinyfish\":true"), "{json}");
        assert!(!json.contains("tf-uji-123"), "kunci bocor: {json}");
        // Berhenti Darurat: status read-only tetap boleh,
        // simpan dibekukan dan berkas tidak berubah.
        engine.emergency_stop();
        let (code, json) = handle_pencarian_route_di(&engine, "/pencarian/status", "{}", &jalur);
        assert_eq!(code, 200, "{json}");
        assert!(json.contains("\"ok\":true"), "{json}");
        let (code, json) = handle_pencarian_route_di(
            &engine,
            "/pencarian/simpan",
            r#"{"tinyfish_key":"tf-baru-456","keenable_key":"kn-baru-789"}"#,
            &jalur,
        );
        assert_eq!(code, 403, "{json}");
        assert!(json.contains("Berhenti darurat"), "{json}");
        let tersimpan = std::fs::read_to_string(&jalur).unwrap();
        assert!(tersimpan.contains("tf-uji-123"), "{tersimpan}");
        assert!(!tersimpan.contains("tf-baru-456"), "{tersimpan}");
        std::fs::remove_dir_all(dir).ok();
    }

    #[test]
    fn rute_pilar_skill_episode_dan_fase_panel() {
        let dir = std::env::temp_dir().join(format!(
            "semar-server-pilar-{}-{}",
            std::process::id(),
            random_hex(4)
        ));
        std::fs::create_dir_all(&dir).unwrap();
        let engine = Engine::new(
            crate::sandbox::Sandbox::open(&dir).unwrap(),
            std::collections::BTreeMap::new(),
            Box::new(crate::engine::SystemLauncher),
        )
        .unwrap();
        // Skill cache dari distilasi sukses penuh tampil + hapus.
        assert!(engine.distilasi_guru_bukti(
            "siapkan chrome buat rapat",
            &["buka chrome".to_string()],
            &crate::pilar::BuktiSukses {
                total_langkah: 1,
                langkah_terverifikasi: 1,
                berhenti: false,
                replans: 0,
                undo_dilakukan: false,
            },
        ));
        let (code, json) = handle_pilar_route(&engine, "/skill/daftar", "{}");
        assert_eq!(code, 200, "{json}");
        assert!(json.contains("\"risky\":false"), "{json}");
        assert!(json.contains("buka chrome"), "{json}");
        let nama = engine.daftar_skill()[0].0.clone();
        let (code, json) = handle_pilar_route(
            &engine,
            "/skill/hapus",
            &format!("{{\"nama\":{}}}", escape_json(&nama)),
        );
        assert_eq!(code, 200, "{json}");
        assert!(json.contains("\"ok\":true"), "{json}");
        assert!(engine.daftar_skill().is_empty());
        // Episode tampil termasker + hapus per id.
        engine.handle_command("atur volume 40");
        let (code, json) = handle_pilar_route(&engine, "/episode/daftar", "{}");
        assert_eq!(code, 200, "{json}");
        assert!(json.contains("episodes"), "{json}");
        if let Some(episode) = engine.daftar_episode_perintah().last() {
            let id = episode.id;
            let (code, json) =
                handle_pilar_route(&engine, "/episode/hapus", &format!("{{\"id\":{id}}}"));
            assert_eq!(code, 200, "{json}");
            assert!(json.contains("\"ok\":true"), "{json}");
        }
        // Fase streaming tampil di panel JSON.
        let state = Mutex::new(MandorState::default());
        set_fase(&state, crate::pilar::FaseKerja::Berpikir);
        let json = panel_json(&panel_snapshot(&engine, &state));
        assert!(json.contains("\"fase\":\"berpikir\""), "{json}");
        set_fase(&state, crate::pilar::FaseKerja::Verifikasi);
        let json = panel_json(&panel_snapshot(&engine, &state));
        assert!(json.contains("\"fase\":\"verifikasi\""), "{json}");
        std::fs::remove_dir_all(dir).ok();
    }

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
    fn avatar_aset_dikenal_dan_tak_dikenal() {
        for name in ["badan", "kepala", "rahang", "iris"] {
            let bytes = avatar_asset(name).expect(name);
            assert!(bytes.len() > 1000, "{name} terlalu kecil");
            assert_eq!(&bytes[0..4], b"RIFF", "{name} bukan WebP");
            assert_eq!(&bytes[8..12], b"WEBP", "{name} bukan WebP");
        }
        assert!(avatar_asset("tidak-ada").is_none());
        assert!(avatar_asset("../server").is_none());
        let total: usize = ["badan", "kepala", "rahang", "iris"]
            .iter()
            .map(|n| avatar_asset(n).unwrap().len())
            .sum();
        assert!(total <= 600_000, "aset avatar {total} byte melebihi 600 KB");
        // Font aksara Jawa subset: WOFF2 kecil, 20 nglegena saja.
        let font = avatar_font();
        assert_eq!(&font[0..4], b"wOF2", "aksara bukan WOFF2");
        assert!(font.len() < 8_000, "font aksara {} byte", font.len());
        assert!(total + font.len() <= 600_000);
    }

    #[test]
    fn hud_memuat_avatar_dan_csp_img_self() {
        let page = hud_page("nonce-uji");
        for needle in [
            "id=\"avatar-stage\"",
            "/avatar/badan.webp",
            "/avatar/kepala.webp",
            "/avatar/rahang.webp",
            "/avatar/iris.webp",
            "semar.avatar.mode",
            "semar.avatar.sat",
            "semar.avatar.shadow",
            "semar.avatar.contrast",
            "if (!reduced) raf = requestAnimationFrame(frame);",
            "window.__avatarWake = wake;",
            "function avatarWake()",
            "judul-besar",
            "id=\"otak-provider\"",
            "id=\"otak-key\"",
            "Tes sambungan",
            "avatarStopped",
            "avatarFallbackUntil",
            "thinkCount",
            "micLevel",
            "id=\"avatar-aksara\"",
            "id=\"avatar-tech\"",
            "id=\"layer-far\"",
            "id=\"layer-mid\"",
            "id=\"layer-avatar\"",
            "id=\"layer-front\"",
            "id=\"avatar-halo\"",
            "id=\"avatar-gunungan\"",
            "id=\"avatar-frame\"",
            "id=\"frame-beam\"",
            "id=\"mic-pulse\"",
            "id=\"mic-indicator\"",
            "id=\"avatar-subtitle\"",
            "Mikrofon OFF",
            "Mikrofon ON",
            "/avatar/aksara.woff2",
            "@font-face",
            "id=\"arc-mic\"",
            "id=\"arc-mouth\"",
            "ꦲꦤꦕꦫꦏ",
            "aspect-ratio:16/10",
            "saturate(1.5) contrast(1.5)",
            "0 10px 39px rgba(0,0,0,.55)",
        ] {
            assert!(page.contains(needle), "HUD kehilangan {needle}");
        }
        assert!(hud_csp("n").contains("img-src 'self'"));
        assert!(hud_csp("n").contains("font-src 'self'"));
        // HUD teknologi tanpa angka karangan.
        assert!(!page.contains("CPU"), "angka karangan di HUD");
        // Panggung avatar hanya mikrofon ON/OFF + subtitle:
        // panel teks terlampir lama tidak boleh kembali.
        for gone in [
            "hud-panel",
            "hud-state",
            "hud-think",
            "hud-voice",
            "hud-mic-state",
            "hud-chunk",
            "hud-tech",
            "PROGRAM SEMAR",
            "Suara: ROBOT",
            "Perintah: 0",
            "hud-corner",
            "avatar-scan",
        ] {
            assert!(
                !page.contains(gone),
                "panel teks panggung masih ada: {gone}"
            );
        }
        // Regresi CSP: posisi lampu wajib kelas CSS ber-nonce,
        // bukan atribut style inline yang diblokir style-src.
        assert!(!page.contains(" style=\""), "style inline di HUD");
        for pos in 1..=5 {
            assert!(page.contains(&format!("lamp-pos-{pos}")), "lamp-pos-{pos}");
        }
        assert!(!hud_csp("n").contains("unsafe-inline"));
    }

    #[test]
    fn http_reason_sesuai_status() {
        assert_eq!(http_reason(200), "OK");
        assert_eq!(http_reason(404), "Not Found");
        assert_eq!(http_reason(500), "Error");
        assert_eq!(http_reason(301), "Error");
    }

    #[test]
    fn panel_json_terescape_dan_tanpa_rahasia() {
        let panel = LoopPanel {
            step_current: 2,
            step_total: 3,
            status: "berhenti".to_string(),
            verification: "gagal".to_string(),
            fase: "verifikasi".to_string(),
            stop_reason: "dialog \"aneh\" muncul".to_string(),
            receipt: "Receipt terakhir — langkah 2 dari 3".to_string(),
            bridge_auth_rejected: true,
            privacy_on: true,
            privacy_epoch: 3,
            token_usage: "Pemakaian token (estimasi): 10".to_string(),
            memory_summary: "Memori lokal: 0 entri.".to_string(),
            wave_summary: "Gelombang: uji.".to_string(),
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
