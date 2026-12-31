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
    execute_plan_replan_progres, fetch_plan_routed, plan_display, HttpPlanner, MandorConfig,
    MandorReplanHook, Plan, Planner,
};
use crate::otak::{
    test_connection_abortable, CurlTransport, OtakConfig, OtakPlanner, OtakStore, Provider,
};
use crate::routing::ModelTier;
use crate::sha256::{constant_time_eq, random_hex};
use crate::voice::{is_urgent_voice, voice_cooldown_key, CommandSource};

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
    /// Id tugas meter berikutnya (naik tiap tugas mulai).
    tugas_berikut: u64,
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
    /// Pilar 6: remote companion loopback 127.0.0.1 berjalan.
    companion: Option<crate::kapabilitas::CompanionHandle>,
    /// Tiket SSE sekali pakai (EventSource tidak bisa mengirim
    /// header token; tiket pendek ini diterbitkan lewat POST
    /// bertoken supaya token sesi tidak masuk URL).
    sse_tickets: Vec<(String, Instant)>,
    /// Koneksi SSE aktif (dibatasi supaya tidak menghabiskan
    /// kuota thread server).
    sse_active: usize,
    /// Jembatan subsistem v0.9.8 (workflow/autopilot/overlay/
    /// shadow/swarm/termux/pembaruan) untuk rute wiring HUD.
    jembatan_v098: Arc<crate::v098_wiring::JembatanV098>,
    /// Jembatan subsistem v0.9.9 (suara/vision/memori/rutinitas)
    /// untuk rute wiring HUD `/v099/*`.
    jembatan_v099: Arc<crate::v099_wiring::JembatanV099>,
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
    /// Meter jujur tugas ini: jalur lokal/otak_ai/bridge/
    /// pilot, provider, model snapshot yang benar-benar
    /// menjawab, waktu mulai server (unix ms), replans.
    /// Tanpa kunci, isi email, isi layar mentah,
    /// account_id, atau base_url.
    jalur: String,
    provider: String,
    model_dipakai: String,
    mulai_unix_ms: u64,
    replans: usize,
    /// Id tugas pemilik meter ini; pembaruan tugas lama
    /// tidak boleh menimpa meter tugas yang lebih baru.
    tugas_id: u64,
}

/// Waktu server sekarang dalam unix milidetik.
fn sekarang_unix_ms() -> u64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_millis() as u64)
        .unwrap_or(0)
}

/// Mulai meter tugas baru di panel: id tugas naik,
/// jalur/provider/model tugas ini, dan sisa error/status
/// tugas sebelumnya dibersihkan supaya tidak basi lulus.
/// Mengembalikan id tugas untuk pembaruan berikutnya.
fn mulai_meter(mandor_state: &Mutex<MandorState>, jalur: &str, provider: &str, model: &str) -> u64 {
    let mut state = mandor_state.lock().unwrap_or_else(|e| e.into_inner());
    state.tugas_berikut = state.tugas_berikut.wrapping_add(1).max(1);
    let id = state.tugas_berikut;
    state.panel.tugas_id = id;
    state.panel.jalur = saring_alasan_aman(jalur);
    state.panel.provider = saring_alasan_aman(provider);
    state.panel.model_dipakai = saring_alasan_aman(model);
    state.panel.mulai_unix_ms = sekarang_unix_ms();
    state.panel.replans = 0;
    state.panel.stop_reason = String::new();
    state.panel.status = "berjalan".to_string();
    state.panel.verification = "belum_dijalankan".to_string();
    state.panel.bridge_auth_rejected = false;
    id
}

/// Perbarui meter HANYA bila panel masih milik tugas ini
/// (tugas bersamaan yang lebih baru tidak tertimpa).
fn perbarui_meter_tugas(
    mandor_state: &Mutex<MandorState>,
    tugas_id: u64,
    jalur: &str,
    provider: &str,
    model: &str,
) {
    let mut state = mandor_state.lock().unwrap_or_else(|e| e.into_inner());
    if state.panel.tugas_id != tugas_id {
        return;
    }
    state.panel.jalur = saring_alasan_aman(jalur);
    if !provider.is_empty() {
        state.panel.provider = saring_alasan_aman(provider);
    }
    if !model.is_empty() {
        state.panel.model_dipakai = saring_alasan_aman(model);
    }
}

/// Catat error tugas ini ke meter (tersaring), hanya bila
/// panel masih milik tugas ini.
fn catat_error_meter(mandor_state: &Mutex<MandorState>, tugas_id: u64, alasan: &str) {
    let mut state = mandor_state.lock().unwrap_or_else(|e| e.into_inner());
    if state.panel.tugas_id != tugas_id {
        return;
    }
    state.panel.status = "berhenti".to_string();
    state.panel.stop_reason = saring_alasan_aman(alasan);
    state.panel.fase = crate::pilar::FaseKerja::Selesai.label().to_string();
}

/// Fase hanya untuk tugas pemilik panel saat ini.
fn set_fase_tugas(mandor_state: &Mutex<MandorState>, tugas_id: u64, fase: crate::pilar::FaseKerja) {
    let mut state = mandor_state.lock().unwrap_or_else(|e| e.into_inner());
    if state.panel.tugas_id == tugas_id {
        state.panel.fase = fase.label().to_string();
    }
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
         \"verification\":{},\"fase\":{},\"stop_reason\":{},\"jalur\":{},\
         \"provider\":{},\"model_dipakai\":{},\"mulai_unix_ms\":{},\"replans\":{},\"tugas_id\":{}}},\
         \"receipt\":{},\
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
        // stop_reason disaring di batas panel: alasan
        // berhenti bisa memuat judul/kunci/isi mentah.
        escape_json(&saring_alasan_aman(&panel.stop_reason)),
        escape_json(&saring_alasan_aman(&panel.jalur)),
        escape_json(&saring_alasan_aman(&panel.provider)),
        escape_json(&saring_alasan_aman(&panel.model_dipakai)),
        panel.mulai_unix_ms,
        panel.replans,
        panel.tugas_id,
        escape_json(&saring_alasan_aman(&panel.receipt)),
        panel.bridge_auth_rejected,
        escape_json(if panel.bridge_auth_rejected {
            "kunci tidak cocok"
        } else {
            ""
        }),
        panel.privacy_on,
        panel.privacy_epoch,
        escape_json(&saring_alasan_aman(&panel.token_usage)),
        escape_json(&saring_alasan_aman(&panel.memory_summary)),
        escape_json(&saring_alasan_aman(&panel.wave_summary)),
        escape_json(&saring_alasan_aman(&panel.wave_summary)),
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

/// Saring nilai satu token sesudah setiap kemunculan `label`
/// pada satu baris. Kursor selalu maju melewati kemunculan yang
/// tidak cocok (awalan palsu seperti `account_id_info`, nilai
/// kosong, atau penanda `[disaring]` lama) alih-alih berhenti:
/// kemunculan asli sesudahnya tetap wajib tersaring, dan dua
/// kemunculan asli dalam satu baris dua-duanya tersaring.
pub fn saring_label_token(baris: &str, label: &str) -> String {
    if label.is_empty() {
        return baris.to_string();
    }
    let rendah = baris.to_ascii_lowercase();
    let label_rendah = label.to_ascii_lowercase();
    let mut keluar = String::with_capacity(baris.len());
    let mut kursor = 0usize;
    while let Some(rel) = rendah[kursor..].find(&label_rendah) {
        let pos = kursor + rel;
        let sesudah_label = pos + label.len();
        let sisa = &baris[sesudah_label..];
        let pemisah = sisa.len() - sisa.trim_start_matches([' ', ':', '=', '"', '\'']).len();
        if pemisah == 0 {
            // Bukan label bernilai (mis. account_id_info):
            // salin apa adanya dan lanjut sesudah label ini.
            keluar.push_str(&baris[kursor..sesudah_label]);
            kursor = sesudah_label;
            continue;
        }
        let nilai_awal = sesudah_label + pemisah;
        let nilai = &baris[nilai_awal..];
        let nilai_len = nilai
            .find(|c: char| c.is_whitespace() || matches!(c, ',' | ';' | '"' | '\''))
            .unwrap_or(nilai.len());
        if nilai_len == 0 || nilai[..nilai_len].starts_with("[disaring") {
            // Nilai kosong / penanda kita sendiri: lewati
            // kemunculan ini saja, jangan berhenti memindai.
            keluar.push_str(&baris[kursor..nilai_awal]);
            kursor = nilai_awal;
            continue;
        }
        keluar.push_str(&baris[kursor..nilai_awal]);
        keluar.push_str("[disaring]");
        kursor = nilai_awal + nilai_len;
    }
    keluar.push_str(&baris[kursor..]);
    keluar
}

/// Posisi kemunculan pertama `label` yang benar-benar diikuti
/// pemisah nilai (`:`, `=`, atau spasi). Pola kursor maju yang
/// sama dengan `saring_label_token`: kemunculan tak cocok
/// (mis. "subject" di dalam "subjective") tidak boleh
/// menyembunyikan label asli sesudahnya.
fn posisi_label_baris(rendah: &str, label: &str) -> Option<usize> {
    let mut kursor = 0usize;
    while let Some(rel) = rendah[kursor..].find(label) {
        let pos = kursor + rel;
        let sesudah = &rendah[pos + label.len()..];
        if sesudah.starts_with([':', '=', ' ']) {
            return Some(pos);
        }
        kursor = pos + label.len();
    }
    None
}

/// Saring teks alasan/ringkasan sebelum panel, ucapan, atau
/// log: account_id, base_url, URL, label isi email/subjek,
/// kata sandi/password (termasuk bentuk "password hunter2"
/// tanpa tanda sama dengan), token/kunci, dan bearer tidak
/// pernah tampil apa adanya. Ini lapisan server di atas
/// `receipt::sanitize_text` yang belum meredaksi semuanya.
pub fn saring_alasan_aman(teks: &str) -> String {
    let dasar = crate::receipt::sanitize_text(teks);
    // Label yang nilainya wajib disaring sampai akhir baris
    // (isi email/subjek) atau satu token (sandi/kunci/id).
    const LABEL_BARIS: &[&str] = &[
        "isi email",
        "email body",
        "body email",
        "isi pesan email",
        "subjek email",
        "subject",
        "subjek",
    ];
    const LABEL_TOKEN: &[&str] = &[
        "account_id",
        "accountid",
        "account id",
        "base_url",
        "baseurl",
        "base url",
        "kata sandi",
        "password",
        "passwd",
        "api_key",
        "api key",
        "apikey",
        "access_token",
        "token",
        "secret",
        "kunci",
        "bearer",
        "authorization",
    ];
    let mut hasil = String::with_capacity(dasar.len());
    for baris in dasar.lines() {
        let rendah = baris.to_ascii_lowercase();
        let mut potong: Option<usize> = None;
        for label in LABEL_BARIS {
            // Hanya kemunculan yang diikuti pemisah nilai;
            // kemunculan tak cocok dilewati berkursor maju.
            if let Some(pos) = posisi_label_baris(&rendah, label) {
                potong = Some(match potong {
                    Some(p) => p.min(pos),
                    None => pos,
                });
            }
        }
        if let Some(pos) = potong {
            hasil.push_str(&baris[..pos]);
            hasil.push_str("[isi disaring]");
            hasil.push('\n');
            continue;
        }
        // Label token: ganti nilai sesudah label+pemisah,
        // semua kemunculan (kursor maju di saring_label_token).
        let mut keluar = baris.to_string();
        for label in LABEL_TOKEN {
            keluar = saring_label_token(&keluar, label);
        }
        // URL apa pun: host/path bisa memuat account_id/kunci.
        let mut bersih = String::with_capacity(keluar.len());
        let mut sisa = keluar.as_str();
        loop {
            let rendah3 = sisa.to_ascii_lowercase();
            let pos = ["https://", "http://"]
                .iter()
                .filter_map(|skema| rendah3.find(skema))
                .min();
            let Some(pos) = pos else {
                bersih.push_str(sisa);
                break;
            };
            bersih.push_str(&sisa[..pos]);
            bersih.push_str("[url disaring]");
            let ekor = &sisa[pos..];
            let len = ekor
                .find(|c: char| c.is_whitespace() || matches!(c, '"' | '\'' | ')'))
                .unwrap_or(ekor.len());
            sisa = &ekor[len..];
        }
        hasil.push_str(&bersih);
        hasil.push('\n');
    }
    hasil.trim_end_matches('\n').to_string()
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
    if reason.to_lowercase().contains("semar_bridge_")
        || reason.to_lowercase().contains("semar_muse_")
        || reason.to_lowercase().contains("semar_mandor_")
    {
        return "bridge lama tidak menerima permintaan (kunci/format tidak cocok)".to_string();
    }
    saring_alasan_aman(reason)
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
                saring_alasan_aman(&receipt.action),
                saring_alasan_aman(&receipt.target),
                saring_alasan_aman(&receipt.verification),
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
        stop_reason: saring_alasan_aman(report.halted_reason.as_deref().unwrap_or_default()),
        receipt: receipt_panel_text(engine, previous),
        bridge_auth_rejected: previous.bridge_auth_rejected,
        privacy_on: previous.privacy_on,
        privacy_epoch: previous.privacy_epoch,
        token_usage: previous.token_usage.clone(),
        memory_summary: previous.memory_summary.clone(),
        wave_summary: previous.wave_summary.clone(),
        jalur: previous.jalur.clone(),
        // Meter per tugas: patch terakhir yang menjawab
        // mengganti provider/model rencana awal tugas ini;
        // tanpa patch, meter rencana awal tetap tampil.
        provider: if report.provider_patch_terakhir.is_empty() {
            previous.provider.clone()
        } else {
            saring_alasan_aman(&report.provider_patch_terakhir)
        },
        model_dipakai: if report.model_patch_terakhir.is_empty() {
            previous.model_dipakai.clone()
        } else {
            saring_alasan_aman(&report.model_patch_terakhir)
        },
        mulai_unix_ms: previous.mulai_unix_ms,
        replans: report.replans,
        tugas_id: previous.tugas_id,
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

/// Rute v0.9.8 yang mengubah keadaan (overlay/shadow/
/// workflow): dibekukan Berhenti Darurat seperti mutasi
/// lain. Rute status baca-saja tetap boleh.
fn v098_mutasi(path: &str) -> bool {
    matches!(
        path,
        "/overlay/aktifkan" | "/shadow/buka" | "/shadow/jendela" | "/workflow/cocok"
    )
}

/// Rute POST mutasi yang dibekukan Berhenti Darurat di
/// gerbang pusat server (sebelum handler mana pun).
/// /stop, /reset, berhenti daemon/companion, dan status
/// baca-saja tidak dibekukan; /command ditangani engine
/// (frasa berhenti sendiri harus lolos).
fn rute_mutasi_dibekukan(path: &str) -> bool {
    v098_mutasi(path)
        || fase4_mutasi(path)
        || pilar56_mutasi(path)
        || matches!(
            path,
            "/skill/hapus"
                | "/episode/hapus"
                | "/mcp"
                | "/ext/poll"
                | "/ext/lapor"
                | "/pilot/mulai"
                | "/eval/pilot-nyata"
                | "/otak/simpan"
                | "/otak/hapus"
                | "/otak/tes"
                | "/pencarian/simpan"
                | "/voiceprint/enroll"
                | "/voiceprint/clear"
        )
}

/// Ember batas laju per rute POST: `None` = tidak dibatasi
/// (`/stop`, `/reset`, dan frasa berhenti suara yang persis
/// tidak pernah tercekik banjir). Mutasi hapus skill/episode
/// masuk ember perintah yang sama dengan mutasi lain.
fn rate_route(path: &str, urgent_stop: bool) -> Option<&'static str> {
    match path {
        "/command" if urgent_stop => None,
        "/command" | "/mcp" | "/skill/hapus" | "/episode/hapus" | "/events/ticket"
        | "/ext/poll" | "/ext/lapor" | "/ext/token" | "/shadow/buka" | "/shadow/jendela"
        | "/overlay/aktifkan" => Some("command"),
        "/muse" | "/mandor" | "/otak/tes" | "/otak/simpan" | "/pencarian/simpan" => Some("mandor"),
        "/pilot/mulai" | "/eval/pilot-nyata" => Some("mandor"),
        // /pilot/status baca-saja dipolling HUD: bebas ember command.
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

    /// Jalur/provider/model untuk meter SEBELUM fetch
    /// mulai, supaya selama berpikir panel tidak mengaku
    /// lokal. Tanpa account_id/base_url/kunci.
    fn meter_awal(&self) -> (String, String, String) {
        if let Some(store) = self.otak.as_ref() {
            let status = store.status();
            if let Some(provider) = status.provider {
                return (
                    "otak_ai".to_string(),
                    provider.id().to_string(),
                    status.model.clone(),
                );
            }
        }
        let label = self
            .label
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .clone()
            .unwrap_or_default();
        ("otak_ai".to_string(), label, String::new())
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
    /// Token ekstensi pendamping Chrome: terpisah dari
    /// token panel, berlingkup hanya /ext/poll + /ext/lapor.
    token_ekstensi: Arc<TokenBytes>,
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
            token_ekstensi: Arc::new(TokenBytes(random_hex(32).into_bytes())),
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

    /// Token ekstensi pendamping (hanya /ext/*; ditolak
    /// di /command dan rute panel lain).
    pub fn token_ekstensi(&self) -> &str {
        std::str::from_utf8(&self.token_ekstensi.0).unwrap_or("")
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
                let token_ekstensi = Arc::clone(&self.token_ekstensi);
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
                            &token_ekstensi.0,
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
            let token_ekstensi = Arc::clone(&self.token_ekstensi);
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
                    &token_ekstensi.0,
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

/// Ada kunci ini di tingkat atas objek JSON? Struktural:
/// kunci di dalam string/objek bersarang tidak dihitung.
fn ada_kunci_tingkat_atas(body: &str, field: &str) -> bool {
    let mut parser = JsonParser {
        chars: body.chars().peekable(),
    };
    parser.skip_ws();
    if parser.next() != Some('{') {
        return false;
    }
    parser.skip_ws();
    if parser.peek() == Some('}') {
        return false;
    }
    loop {
        parser.skip_ws();
        let Some(key) = parser.string() else {
            return false;
        };
        if key == field {
            return true;
        }
        parser.skip_ws();
        if parser.next() != Some(':') || parser.skip_value(0).is_none() {
            return false;
        }
        parser.skip_ws();
        match parser.next() {
            Some(',') => continue,
            _ => return false,
        }
    }
}

/// Parser ketat field `langkah` pilot: array maks 8 objek
/// string-saja {tujuan,target|label,harapan,harapan_label,
/// kebalikan,alternatif}; field asing/kunci dobel/nilai
/// bukan string ditolak. `None` = field tidak ada (rencana
/// satu langkah lama dari tujuan/target).
pub fn parse_langkah_pilot(
    body: &str,
) -> Option<Result<crate::pilot_runtime::RencanaPilot, String>> {
    use crate::pilot_runtime::{HarapanLangkah, LangkahPilot, RencanaPilot};
    let hasil = scan_object(body, "langkah", |parser| {
        let parse_array = |parser: &mut JsonParser<'_>| -> Result<RencanaPilot, String> {
            parser.skip_ws();
            if parser.next() != Some('[') {
                return Err("field langkah wajib array objek".to_string());
            }
            let mut langkah: Vec<LangkahPilot> = Vec::new();
            parser.skip_ws();
            if parser.peek() == Some(']') {
                parser.next();
                let rencana = RencanaPilot { langkah };
                rencana.validasi()?;
                return Ok(rencana);
            }
            loop {
                if langkah.len() >= crate::pilot_runtime::MAKS_LANGKAH_PILOT {
                    return Err("langkah pilot maks 8".to_string());
                }
                parser.skip_ws();
                if parser.next() != Some('{') {
                    return Err("tiap langkah pilot wajib objek".to_string());
                }
                let mut tujuan = String::new();
                let mut target = String::new();
                let mut harapan_nama = String::new();
                let mut harapan_label = String::new();
                let mut kebalikan: Option<String> = None;
                let mut alternatif: Option<String> = None;
                let mut tujuan_seen = false;
                let mut target_seen = false;
                let mut harapan_label_seen = false;
                let mut seen: Vec<String> = Vec::new();
                parser.skip_ws();
                if parser.peek() == Some('}') {
                    parser.next();
                } else {
                    loop {
                        parser.skip_ws();
                        let key = parser.string().ok_or("kunci langkah pilot tidak sah")?;
                        if seen.contains(&key) {
                            return Err("kunci langkah pilot dobel".to_string());
                        }
                        seen.push(key.clone());
                        parser.skip_ws();
                        if parser.next() != Some(':') {
                            return Err("objek langkah pilot tidak sah".to_string());
                        }
                        parser.skip_ws();
                        let nilai = parser.string().ok_or("nilai langkah pilot wajib string")?;
                        match key.as_str() {
                            // Alias tidak boleh hadir berpasangan:
                            // yang kedua menimpa yang pertama
                            // diam-diam adalah kunci dobel semantik.
                            "tujuan" | "goal" => {
                                if tujuan_seen {
                                    return Err("kunci langkah pilot dobel".to_string());
                                }
                                tujuan_seen = true;
                                tujuan = nilai;
                            }
                            "target" | "label" => {
                                if target_seen {
                                    return Err("kunci langkah pilot dobel".to_string());
                                }
                                target_seen = true;
                                target = nilai;
                            }
                            "harapan" => harapan_nama = nilai,
                            "harapan_label" => {
                                harapan_label_seen = true;
                                harapan_label = nilai;
                            }
                            "kebalikan" => kebalikan = Some(nilai),
                            "alternatif" => alternatif = Some(nilai),
                            _ => return Err(format!("field langkah pilot tidak dikenal: {key}")),
                        }
                        parser.skip_ws();
                        match parser.next() {
                            Some(',') => continue,
                            Some('}') => break,
                            _ => return Err("objek langkah pilot tidak sah".to_string()),
                        }
                    }
                }
                if target.trim().is_empty() {
                    return Err("tiap langkah pilot wajib target/label".to_string());
                }
                if tujuan.trim().is_empty() {
                    tujuan = target.clone();
                }
                if harapan_label_seen && harapan_nama != "label_muncul" {
                    return Err("harapan_label hanya sah bersama harapan label_muncul".to_string());
                }
                let harapan = match harapan_nama.as_str() {
                    "" | "wilayah_berubah" => HarapanLangkah::WilayahBerubah,
                    "target_hilang" => HarapanLangkah::TargetHilang,
                    "sinyal_berubah" => HarapanLangkah::SinyalBerubah,
                    "label_muncul" => {
                        if harapan_label.trim().is_empty() {
                            return Err("harapan label_muncul wajib harapan_label".to_string());
                        }
                        HarapanLangkah::LabelMuncul(harapan_label)
                    }
                    lain => return Err(format!("harapan langkah tidak dikenal: {lain}")),
                };
                langkah.push(LangkahPilot {
                    tujuan,
                    target_label: target,
                    harapan,
                    kebalikan_label: kebalikan,
                    alternatif_label: alternatif,
                });
                parser.skip_ws();
                match parser.next() {
                    Some(',') => continue,
                    Some(']') => break,
                    _ => return Err("array langkah pilot tidak sah".to_string()),
                }
            }
            let rencana = RencanaPilot { langkah };
            rencana.validasi()?;
            Ok(rencana)
        };
        Some(parse_array(parser))
    });
    match hasil {
        Some(hasil) => Some(hasil),
        // Bedakan field langkah yang rusak dari kata langkah
        // di dalam nilai/objek bersarang: hanya kunci tingkat
        // atas yang dihitung, secara struktural.
        None if ada_kunci_tingkat_atas(body, "langkah") => {
            Some(Err("field langkah pilot tidak sah".to_string()))
        }
        None => None,
    }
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

/// Rencana guru yang hanya menjawab pertanyaan
/// hitung/pengetahuan/aman lewat aksi jawaban aman
/// (notifikasi/status/jam/baterai/volume/katalog/cek):
/// label panelnya SEPELE, bukan BERISIKO hanya karena
/// langkahnya susunan guru. Satu saja langkah aksi nyata
/// (baca/daftar, ketik, hapus, buka URL, shell, berhenti,
/// reset, dan seterusnya) membatalkan keringanan label ini;
/// aksi itu tetap BERISIKO sesuai katalog/asainya.
fn rencana_jawaban_pertanyaan_aman(
    goal: &str,
    commands: &[String],
    apps: &std::collections::BTreeSet<String>,
) -> bool {
    crate::command::pertanyaan_aman(goal)
        && !commands.is_empty()
        && commands.iter().all(|command| {
            crate::command::parse_command(command, apps)
                .is_ok_and(|action| crate::command::aksi_jawaban_aman(&action))
        })
}

/// Tampilan rencana untuk panel: sama seperti `plan_display`,
/// tetapi label langkah jawaban pertanyaan aman ditampilkan
/// SEPELE dan hitungan langkah berisikonya mengikuti label
/// yang tampil, supaya panel tidak mengaku BERISIKO untuk
/// pertanyaan sepele yang dijawab benar.
fn plan_text_panel(
    goal: &str,
    plan: &Plan,
    validated: &[crate::mandor::ValidatedStep],
    apps: &std::collections::BTreeSet<String>,
) -> String {
    let commands: Vec<String> = validated.iter().map(|v| v.command.clone()).collect();
    if !rencana_jawaban_pertanyaan_aman(goal, &commands, apps) {
        return plan_display(plan, validated);
    }
    let satu_baris =
        |text: &str| crate::engine::sanitize_display(text.trim()).replace(['\n', '\t'], " ");
    let mut out = String::new();
    if !plan.summary.trim().is_empty() {
        out.push_str(&format!(
            "Usulan guru kepintaran: {}\n",
            satu_baris(&plan.summary)
        ));
    }
    out.push_str("Rencana persisnya:\n");
    for (index, step) in validated.iter().enumerate() {
        out.push_str(&format!(
            "{}. [SEPELE] {}\n",
            index + 1,
            satu_baris(&step.action_display)
        ));
    }
    out.push_str("0 langkah berlabel berisiko; pertanyaan aman dijawab tanpa aksi nyata.");
    out
}

fn outcome_json(transcript: &str, classification: &str, message: &str) -> String {
    outcome_json_speak(transcript, classification, message, None)
}

/// Seperti `outcome_json`, ucapan bisa dipaksa dari luar.
/// Bawaan tanpa paksaan: rincian jawaban dibacakan utuh lewat
/// `ringkasan_ucapan_aman` (rahasia sungguhan saja yang
/// disembunyikan; H2O, waktu, langkah, dan detik tetap tampil
/// di caption avatar).
/// Tidak ada field pending: tidak ada yang menunggu izin.
fn outcome_json_speak(
    transcript: &str,
    classification: &str,
    message: &str,
    speak_override: Option<&str>,
) -> String {
    let speak = saring_alasan_aman(&match speak_override {
        Some(text) => text.to_string(),
        None => crate::engine::ringkasan_ucapan_aman(classification, message),
    });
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
    meter: Option<(&str, &str, &str)>,
) -> Result<crate::mandor::PlanReport, String> {
    let (generation, seq) = {
        let mut state = mandor_state.lock().unwrap_or_else(|e| e.into_inner());
        state.seq = state.seq.wrapping_add(1);
        // Meter tugas ini: jalur/provider/model snapshot dari
        // rencana yang diambil; mulai server dipertahankan
        // dari awal tugas bila sudah dicatat.
        if let Some((jalur, provider, model)) = meter {
            state.panel.jalur = saring_alasan_aman(jalur);
            state.panel.provider = saring_alasan_aman(provider);
            state.panel.model_dipakai = saring_alasan_aman(model);
        }
        // Run ini pemilik panel sekarang; progres run lama
        // (seq lebih kecil) tidak menimpa.
        state.panel_seq = state.seq;
        if state.panel.mulai_unix_ms == 0 {
            state.panel.mulai_unix_ms = sekarang_unix_ms();
        }
        state.panel.replans = 0;
        state.panel.step_current = step_offset;
        state.panel.step_total = step_total.unwrap_or(plan.steps.len());
        state.panel.status = "berjalan".to_string();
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
    // Progres live per langkah ke meter panel; callback
    // hanya menulis panel generasi/seq tugas ini.
    let progres =
        |step_current: usize, step_total_live: usize, verification: &str, replans: usize| {
            let mut state = mandor_state.lock().unwrap_or_else(|e| e.into_inner());
            if state.generation != generation || seq != state.panel_seq {
                return;
            }
            state.panel.step_current = step_offset + step_current;
            state.panel.step_total = step_total.unwrap_or(step_total_live);
            state.panel.verification = match verification {
                "terverifikasi" => "lulus",
                "gagal" => "gagal",
                _ => "tidak_terverifikasi",
            }
            .to_string();
            state.panel.replans = replans;
            state.panel.status = "berjalan".to_string();
        };
    let report = match execute_plan_replan_progres(
        engine,
        plan,
        carry,
        task_id,
        goal,
        hook.as_ref()
            .map(|hook| hook as &dyn crate::engine::ReplanHook),
        Some(&progres as &crate::engine::ProgresLoop<'_>),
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
    if state.generation == generation && seq == state.panel_seq && !engine.is_stopped() {
        state.panel_seq = state.seq;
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
    // JSON status panel: `model`/`provider` adalah yang
    // tersimpan, kecuali respons tes yang menyebut penyedia/
    // model yang benar-benar dites; `model_tersimpan`
    // selalu model tersimpan, dan `model_dicoba`/
    // `model_dipakai` adalah percobaan terakhir yang
    // benar-benar terjadi (failover tidak diklaim
    // tersimpan).
    let status_json_penuh = |ok: bool, message: &str, dites: Option<&OtakConfig>| -> String {
        let status = store.status();
        let percobaan = dites.and_then(|c| crate::otak::percobaan_model_terakhir(c.provider));
        let (
            provider_tampil,
            model_tampil,
            eksplisit_tampil,
            has_key,
            is_local,
            base_tampil,
            account_tampil,
        ) = match dites {
            Some(c) => (
                c.provider.id().to_string(),
                c.model_efektif().to_string(),
                c.model_eksplisit,
                c.has_key(),
                c.is_local_provider(),
                c.base_url
                    .clone()
                    .unwrap_or_else(|| c.provider.preset_base_url().to_string()),
                c.account_id.clone().unwrap_or_default(),
            ),
            None => (
                status.provider.map(|p| p.id()).unwrap_or("").to_string(),
                status.model.clone(),
                status.model_eksplisit,
                status.has_key,
                status.is_local,
                status.base_url.clone(),
                status.account_id.clone(),
            ),
        };
        let (dicoba, dipakai) = match (&percobaan, dites) {
            (Some(p), Some(_)) => (p.dicoba.clone(), p.dipakai.clone()),
            _ => (status.model_dicoba.clone(), status.model_dipakai.clone()),
        };
        let dicoba_json: Vec<String> = dicoba.iter().map(|m| escape_json(m)).collect();
        let providers: Vec<String> = Provider::all_with_custom()
            .iter()
            .map(|p| {
                // base_url preset + daftar model gratis dari
                // sumber yang sama dengan panggilan nyata
                // (otak.rs), supaya panel tidak menampilkan
                // base URL/model basi hasil salinan JS:
                // Gemini tampil
                // generativelanguage.googleapis.com/v1beta/openai
                // dengan model gemini-3.5-flash-lite saja.
                let free_models: Vec<String> =
                    p.free_models().iter().map(|m| escape_json(m)).collect();
                format!(
                    "{{\"id\":{},\"label\":{},\"model\":{},\"local\":{},\"requires_key\":{},\"custom\":{},\"needs_account_id\":{},\"format\":{},\"base_url\":{},\"free_models\":[{}]}}",
                    escape_json(p.id()),
                    escape_json(p.label()),
                    escape_json(p.default_model()),
                    p.is_local(),
                    p.requires_api_key(),
                    p.is_custom(),
                    p.needs_account_id(),
                    escape_json(p.format().id()),
                    escape_json(p.preset_base_url()),
                    free_models.join(",")
                )
            })
            .collect();
        format!(
            "{{\"ok\":{},\"message\":{},\"provider\":{},\"model\":{},\"model_tersimpan\":{},\"model_eksplisit\":{},\"model_dicoba\":[{}],\"model_dipakai\":{},\"has_key\":{},\"is_local\":{},\"base_url\":{},\"account_id\":{},\"bridge_locked\":{},\"providers\":[{}]}}",
            ok,
            escape_json(message),
            escape_json(&provider_tampil),
            escape_json(&model_tampil),
            escape_json(&status.model),
            eksplisit_tampil,
            dicoba_json.join(","),
            escape_json(dipakai.as_deref().unwrap_or("")),
            has_key,
            is_local,
            escape_json(&base_tampil),
            escape_json(&account_tampil),
            brain.bridge_locked,
            providers.join(",")
        )
    };
    let status_json = |ok: bool, message: &str| status_json_penuh(ok, message, None);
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
            // Combobox "otomatis" eksplisit dari panel;
            // payload lama tanpa field ini: model kosong
            // berarti pertahankan model tersimpan, bukan
            // reset ke bawaan diam-diam.
            let model_otomatis = json_bool_field(body, "model_otomatis").unwrap_or(false);
            let model_tersimpan = store
                .config()
                .filter(|existing| existing.provider == provider)
                .map(|existing| existing.model_efektif().to_string());
            let model_efektif_payload = if model.trim().is_empty() && !model_otomatis {
                model_tersimpan.clone().unwrap_or_default()
            } else {
                model.clone()
            };
            let model_opt = if model_efektif_payload.trim().is_empty() {
                None
            } else {
                Some(model_efektif_payload.as_str())
            };
            let base_url = json_string_field(body, "base_url").unwrap_or_default();
            let base_opt = if base_url.trim().is_empty() {
                None
            } else {
                Some(base_url.as_str())
            };
            let account_id = json_string_field(body, "account_id").unwrap_or_default();
            let account_opt = if account_id.trim().is_empty() {
                None
            } else {
                Some(account_id.as_str())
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
                        existing.retarget_lengkap(provider, model_opt, base_opt, account_opt)
                    }
                    _ => Err(format!(
                        "Tempel API key {} dulu, Bos, lalu tekan Tes sambungan.",
                        provider.label()
                    )),
                }
            } else {
                OtakConfig::new_lengkap(provider, model_opt, &key, base_opt, account_opt)
            };
            let mut config = match config {
                Ok(config) => config,
                Err(reason) => return (200, status_json(false, &reason)),
            };
            if model_otomatis && !provider.is_custom() {
                // Pilihan otomatis yang disengaja: bawaan
                // penyedia, bukan eksplisit, walau retarget
                // sempat mempertahankan model tersimpan.
                config.model = provider.default_model().to_string();
                config.model_eksplisit = false;
            } else if model.trim().is_empty() && !model_otomatis {
                if let Some(existing) = store.config().filter(|e| e.provider == provider) {
                    config.model_eksplisit = existing.model_eksplisit;
                }
            }
            if path == "/otak/tes" {
                return match test_connection_abortable(
                    &config,
                    &(std::sync::Arc::new(CurlTransport::default())
                        as std::sync::Arc<dyn crate::otak::Transport>),
                    Some(&engine.bendera_berhenti()),
                ) {
                    Ok(message) => (200, status_json_penuh(true, &message, Some(&config))),
                    Err(reason) => (200, status_json_penuh(false, &reason, Some(&config))),
                };
            }
            // Beberapa API sekaligus: penyedia lama yang
            // berbeda menjadi cadangan, cadangan lama tetap
            // dipertahankan. Bos tempel kunci sekali per
            // penyedia; failover antar-penyedia otomatis.
            if path == "/otak/simpan" {
                if let Some(lama) = store.config() {
                    let mut daftar = lama.cadangan.clone();
                    if lama.provider != config.provider
                        && !daftar.iter().any(|c| c.provider == lama.provider)
                    {
                        let mut bekas = lama.clone();
                        bekas.cadangan = Vec::new();
                        daftar.push(bekas);
                    }
                    daftar.retain(|c| c.provider != config.provider);
                    config.cadangan = daftar;
                }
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

/// Rute Pilot Loop nyata (v0.9.6): mulai tugas pilot
/// end-to-end, baca statusnya selagi jalan, dan benchmark
/// VLM lokal nyata berlabel mock:false. Mutasi dibekukan
/// Berhenti Darurat; status tetap terbaca. FaseKerja HUD
/// mengikuti fase pilot lewat panel.
fn handle_pilot_route(
    engine: &Arc<Engine>,
    mandor_state: &Mutex<MandorState>,
    path: &str,
    body: &str,
) -> (u16, String) {
    match path {
        "/pilot/status" => (200, engine.pilot_status().json(engine.is_stopped())),
        "/pilot/mulai" => {
            if engine.is_stopped() {
                return (
                    403,
                    "{\"ok\":false,\"message\":\"Berhenti darurat aktif; pilot dibekukan sampai reset.\"}"
                        .to_string(),
                );
            }
            let tujuan = json_string_field(body, "tujuan")
                .or_else(|| json_string_field(body, "goal"))
                .unwrap_or_default();
            let target = json_string_field(body, "target")
                .or_else(|| json_string_field(body, "label"))
                .unwrap_or_default();
            // Rencana multi-langkah field `langkah` (array
            // objek ketat maks 8); tanpa itu kompatibilitas
            // lama tujuan/target = rencana satu langkah.
            let rencana = match parse_langkah_pilot(body) {
                Some(Ok(rencana)) => Some(rencana),
                Some(Err(alasan)) => {
                    return (
                        400,
                        format!("{{\"ok\":false,\"message\":{}}}", escape_json(&alasan)),
                    );
                }
                None => None,
            };
            if rencana.is_none() && tujuan.trim().is_empty() {
                return (
                    400,
                    "{\"ok\":false,\"message\":\"tujuan pilot wajib diisi (field tujuan/goal atau langkah).\"}"
                        .to_string(),
                );
            }
            if engine.pilot_sedang_berjalan() || engine.bench_sedang_berjalan() {
                return (
                    409,
                    "{\"ok\":false,\"message\":\"pilot lain sedang berjalan; tunggu selesai atau Berhenti Darurat.\"}"
                        .to_string(),
                );
            }
            let tugas_id = mulai_meter(mandor_state, "pilot", "", "");
            set_fase_tugas(mandor_state, tugas_id, crate::pilar::FaseKerja::Berpikir);
            // FaseKerja HUD mengikuti fase pilot per iterasi:
            // pemantau memetakan status pilot engine ke panel
            // selagi loop jalan di utas ini.
            let selesai_pantau = std::sync::atomic::AtomicBool::new(false);
            let hasil = std::thread::scope(|scope| {
                scope.spawn(|| {
                    while !selesai_pantau.load(std::sync::atomic::Ordering::SeqCst) {
                        let fase = match engine.pilot_status().fase.as_str() {
                            "bertindak" => crate::pilar::FaseKerja::Bertindak,
                            "verifikasi" => crate::pilar::FaseKerja::Verifikasi,
                            "selesai" => crate::pilar::FaseKerja::Selesai,
                            _ => crate::pilar::FaseKerja::Berpikir,
                        };
                        set_fase_tugas(mandor_state, tugas_id, fase);
                        std::thread::sleep(std::time::Duration::from_millis(100));
                    }
                });
                let hasil = match &rencana {
                    Some(rencana) => engine.jalankan_rencana_pilot(rencana),
                    None => engine.jalankan_pilot(&tujuan, &target),
                };
                selesai_pantau.store(true, std::sync::atomic::Ordering::SeqCst);
                hasil
            });
            set_fase_tugas(mandor_state, tugas_id, crate::pilar::FaseKerja::Selesai);
            match hasil {
                Ok(laporan) => (
                    200,
                    format!(
                        "{{\"ok\":{},\"message\":{},\"pilot\":{}}}",
                        laporan.selesai,
                        escape_json(&laporan.ringkasan()),
                        laporan.json()
                    ),
                ),
                Err(alasan) => {
                    let kode = if alasan.contains("sedang berjalan") {
                        409
                    } else if alasan.contains("wajib diisi") {
                        400
                    } else {
                        200
                    };
                    (
                        kode,
                        format!("{{\"ok\":false,\"message\":{}}}", escape_json(&alasan)),
                    )
                }
            }
        }
        "/eval/pilot-nyata" => {
            if engine.is_stopped() {
                return (
                    403,
                    "{\"ok\":false,\"mock\":false,\"message\":\"Berhenti darurat aktif; benchmark pilot dibekukan sampai reset.\"}"
                        .to_string(),
                );
            }
            let model: Vec<String> = json_string_field(body, "model")
                .unwrap_or_default()
                .split(',')
                .map(|m| m.trim().to_string())
                .filter(|m| !m.is_empty())
                .take(4)
                .collect();
            let sampel = json_number_field(body, "sampel").unwrap_or(5.0);
            let sampel = if sampel.is_finite() && sampel > 0.0 {
                (sampel as usize).clamp(1, 50)
            } else {
                5
            };
            let tujuan = json_string_field(body, "tujuan").unwrap_or_default();
            // Permintaan kedua yang ditolak tidak boleh membalik
            // label fase HUD benchmark pertama yang masih jalan.
            if engine.bench_sedang_berjalan() || engine.pilot_sedang_berjalan() {
                return (
                    409,
                    "{\"ok\":false,\"mock\":false,\"message\":\"benchmark/pilot lain sedang berjalan; tunggu selesai\"}"
                        .to_string(),
                );
            }
            set_fase(mandor_state, crate::pilar::FaseKerja::Berpikir);
            let laporan = engine.bench_pilot_nyata(&model, sampel, &tujuan);
            set_fase(mandor_state, crate::pilar::FaseKerja::Selesai);
            let kode = if laporan
                .galat
                .as_deref()
                .is_some_and(|g| g.contains("sedang berjalan"))
            {
                409
            } else {
                200
            };
            (
                kode,
                format!(
                    "{{\"ok\":{},\"mock\":false,\"message\":{},\"bench\":{}}}",
                    laporan.galat.is_none(),
                    escape_json(&laporan.ringkasan()),
                    laporan.json()
                ),
            )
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
                        "Alamat companion wajib 127.0.0.1:port persis, contoh 127.0.0.1:8765 (bind LAN ditolak; akses jauh lewat terowongan SSH)."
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

/// Payload status panel yang sama untuk POST /poll (cadangan)
/// dan SSE GET /events: notifikasi jatuh tempo, watcher,
/// peristiwa daemon, panel loop otoritatif, dan status pilot.
/// Menguras notifikasi: hanya satu jalur yang boleh menguras
/// pada satu waktu (HUD memakai SSE, polling hanya cadangan
/// saat SSE putus).
fn kumpulkan_status_panel(engine: &Engine, mandor_state: &Mutex<MandorState>) -> String {
    let mut notes = engine.drain_notifications();
    let fase_sebelum = fase_sekarang(mandor_state);
    if !engine.watcher_daftar().is_empty() {
        set_fase(mandor_state, crate::pilar::FaseKerja::Bertindak);
    }
    notes.extend(engine.watcher_poll());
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
    let pilot = engine.pilot_status().json(engine.is_stopped());
    with_panel(
        format!(
            "{{\"notifications\":[{}],\"pilot\":{}}}",
            items.join(","),
            pilot
        ),
        &panel_snapshot(engine, mandor_state),
    )
}

/// Penjaga hitungan koneksi SSE aktif.
struct SseGuard<'a>(&'a Mutex<MandorState>);

impl Drop for SseGuard<'_> {
    fn drop(&mut self) {
        let mut state = self.0.lock().unwrap_or_else(|e| e.into_inner());
        state.sse_active = state.sse_active.saturating_sub(1);
    }
}

/// Layani satu koneksi SSE `GET /events` bertiket sekali pakai:
/// kirim payload panel segera, lalu tiap perubahan (cek 1 detik)
/// sebagai `event: panel`, heartbeat komentar tiap 15 detik
/// tanpa perubahan. Berakhir jujur saat klien putus (tulis
/// gagal); HUD menyambung ulang dengan tiket baru dan memakai
/// polling cadangan selama SSE putus.
fn layani_sse(
    stream: &mut TcpStream,
    engine: &Arc<Engine>,
    mandor_state: &Mutex<MandorState>,
) -> std::io::Result<()> {
    let head = "HTTP/1.1 200 OK\r\n\
         Content-Type: text/event-stream; charset=utf-8\r\n\
         Cache-Control: no-store\r\n\
         X-Content-Type-Options: nosniff\r\n\
         Referrer-Policy: no-referrer\r\n\
         Content-Security-Policy: default-src 'none'; frame-ancestors 'none'\r\n\
         Connection: close\r\n\r\n";
    let _ = stream.set_write_timeout(Some(Duration::from_secs(5)));
    stream.write_all(head.as_bytes())?;
    stream.flush()?;
    let mut terakhir = String::new();
    let mut diam_detik: u32 = 0;
    // Klien yang putus harus membebaskan slot SSE + thread
    // secepatnya, bukan menunggu ping 15 detik atau payload
    // berubah: slot yang tertahan membuat sambungan ulang HUD
    // ditolak 401 (sse_active penuh) dan thread menumpuk di
    // mesin terbebani. Peek nonblocking: Ok(0) = FIN klien,
    // WouldBlock = masih hidup, data tak terduga diabaikan
    // (permintaan sudah habis dibaca; klien SSE tidak mengirim
    // apa pun lagi). Soket dikembalikan blocking untuk tulis.
    let klien_putus = |stream: &TcpStream| -> bool {
        if stream.set_nonblocking(true).is_err() {
            return false;
        }
        let mut intip = [0u8; 1];
        let putus = matches!(stream.peek(&mut intip), Ok(0));
        let _ = stream.set_nonblocking(false);
        putus
    };
    loop {
        if klien_putus(stream) {
            return Ok(());
        }
        let payload = kumpulkan_status_panel(engine, mandor_state);
        if payload != terakhir {
            // Data SSE satu baris JSON (escape_json tidak pernah
            // menghasilkan newline mentah di dalam string).
            let bingkai = format!("event: panel\ndata: {payload}\n\n");
            if stream.write_all(bingkai.as_bytes()).is_err() || stream.flush().is_err() {
                return Ok(());
            }
            terakhir = payload;
            diam_detik = 0;
        } else {
            diam_detik += 1;
            if diam_detik >= 15 {
                if stream.write_all(b": ping\n\n").is_err() || stream.flush().is_err() {
                    return Ok(());
                }
                diam_detik = 0;
            }
        }
        // Tidur sepotong-sepotong supaya putusnya klien terdeteksi
        // dalam ±250 ms, bukan sesudah tidur 1 detik penuh;
        // payload tetap dikumpulkan sekali per detik.
        for _ in 0..4 {
            std::thread::sleep(Duration::from_millis(250));
            if klien_putus(stream) {
                return Ok(());
            }
        }
    }
}

#[allow(clippy::too_many_arguments)]
fn handle_connection(
    mut stream: TcpStream,
    engine: &Arc<Engine>,
    brain: &Brain,
    mandor_state: &Mutex<MandorState>,
    token: &[u8],
    token_ekstensi: &[u8],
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
    let path_only = request.path.split('?').next().unwrap_or("/");
    // Origin, bila dikirim browser, harus persis asal HUD
    // ini — kecuali ekstensi pendamping Chrome pada rute
    // /ext/* saja (origin chrome-extension://<id 32 huruf
    // a-p>), yang tetap wajib token ekstensi terpisah.
    if let Some(origin) = request.header("origin") {
        let expected_origin = format!("http://127.0.0.1:{port}");
        let origin_ekstensi = matches!(path_only, "/ext/poll" | "/ext/lapor")
            && origin
                .strip_prefix("chrome-extension://")
                .is_some_and(|id| id.len() == 32 && id.bytes().all(|b| (b'a'..=b'p').contains(&b)));
        if origin != expected_origin && !origin_ekstensi {
            return respond(
                &mut stream,
                403,
                "application/json",
                "{\"error\":\"origin tidak cocok\"}",
                None,
            );
        }
    }

    if request.method == "GET" {
        if path_only == "/" || path_only == "/hud/ringkas" {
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
        // Ornamen foto Bos (mega mendung, gunungan+bunga, atap
        // joglo genteng, logo) latar transparan WebP tertanam di
        // binary: panel self-contained offline, tanpa CDN.
        let hud_asset: Option<&[u8]> = match path_only {
            "/hud/logo-semar.webp" => Some(include_bytes!("../assets/hud/logo-semar.webp")),
            "/hud/awan-mega-mendung.webp" => {
                Some(include_bytes!("../assets/hud/awan-mega-mendung.webp"))
            }
            "/hud/gunungan-bunga.webp" => Some(include_bytes!("../assets/hud/gunungan-bunga.webp")),
            "/hud/joglo-genteng.webp" => Some(include_bytes!("../assets/hud/joglo-genteng.webp")),
            _ => None,
        };
        if let Some(bytes) = hud_asset {
            return respond_bytes(&mut stream, 200, "image/webp", bytes);
        }
        if path_only == "/events" {
            // SSE panel: tiket sekali pakai dari POST
            // /events/ticket (bertoken sesi). Token sesi sendiri
            // tidak pernah masuk URL.
            let tiket = request
                .path
                .split_once('?')
                .and_then(|(_, query)| {
                    query.split('&').find_map(|pasangan| {
                        pasangan.strip_prefix("ticket=").map(|v| v.to_string())
                    })
                })
                .unwrap_or_default();
            let sah = {
                let mut state = mandor_state.lock().unwrap_or_else(|e| e.into_inner());
                state
                    .sse_tickets
                    .retain(|(_, dibuat)| dibuat.elapsed() < Duration::from_secs(30));
                let posisi = state
                    .sse_tickets
                    .iter()
                    .position(|(t, _)| constant_time_eq(t.as_bytes(), tiket.as_bytes()));
                match posisi {
                    Some(i) => {
                        state.sse_tickets.remove(i);
                        if state.sse_active >= 4 {
                            false
                        } else {
                            state.sse_active += 1;
                            true
                        }
                    }
                    None => false,
                }
            };
            if !sah {
                return respond(
                    &mut stream,
                    401,
                    "application/json",
                    "{\"error\":\"tiket events tidak sah atau kedaluwarsa\"}",
                    None,
                );
            }
            let _guard = SseGuard(mandor_state);
            return layani_sse(&mut stream, engine, mandor_state);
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

    // Semua POST wajib token + JSON. Token ekstensi
    // terpisah berlingkup HANYA /ext/poll + /ext/lapor:
    // token ekstensi ditolak di /command/rute panel, dan
    // token panel ditolak di rute ekstensi (ekstensi tidak
    // lagi memegang kendali penuh panel).
    let given_token = request.header("x-semar-token").unwrap_or("");
    let rute_ekstensi = matches!(path_only, "/ext/poll" | "/ext/lapor");
    let token_sah = if rute_ekstensi {
        constant_time_eq(given_token.as_bytes(), token_ekstensi)
    } else {
        constant_time_eq(given_token.as_bytes(), token)
    };
    if !token_sah {
        return respond(
            &mut stream,
            401,
            "application/json",
            "{\"error\":\"token salah atau tidak ada untuk rute ini\"}",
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

    // Gerbang pusat Berhenti Darurat: mutasi (termasuk
    // v0.9.8 dan antrian ekstensi) dibekukan sebelum
    // handler mana pun; pengiriman antrian ekstensi ikut
    // berhenti, bukan hanya perintah barunya.
    if engine.is_stopped() && rute_mutasi_dibekukan(path_only) {
        if path_only == "/ext/poll" {
            return respond(
                &mut stream,
                200,
                "application/json",
                "{\"perintah\":null,\"berhenti_darurat\":true}",
                None,
            );
        }
        return respond(
            &mut stream,
            403,
            "application/json",
            "{\"error\":\"Berhenti darurat aktif; mutasi dibekukan sampai reset\"}",
            None,
        );
    }

    // Rute wiring v0.9.8: token sesi + JSON sudah diverifikasi
    // di atas, pola yang sama dengan rute HUD lain. Tanpa
    // gerbang konfirmasi baru untuk pemegang token.
    if v098_mutasi(path_only) {
        if let Err(alasan) = engine.audit_mutasi_server(path_only) {
            return respond(
                &mut stream,
                500,
                "application/json",
                &format!(
                    "{{\"error\":{}}}",
                    escape_json(&format!(
                        "audit aksi berisiko tidak bisa ditulis ({alasan}); mutasi tidak dijalankan"
                    ))
                ),
                None,
            );
        }
        if engine.is_stopped() {
            return respond(
                &mut stream,
                403,
                "application/json",
                "{\"error\":\"Berhenti darurat aktif; mutasi dibekukan sampai reset\"}",
                None,
            );
        }
    }
    let jembatan_v098 = {
        let state = mandor_state.lock().unwrap_or_else(|e| e.into_inner());
        Arc::clone(&state.jembatan_v098)
    };
    if let Some(resp) = jembatan_v098.tangani_rute_http(path_only, &body) {
        return respond(
            &mut stream,
            resp.status_code,
            "application/json",
            &resp.body,
            None,
        );
    }

    // Rute wiring v0.9.9: pola yang sama persis (token sesi + JSON
    // sudah diverifikasi di atas, batas body yang sama). Keadaan
    // darurat diambil dari engine, bukan dari body permintaan.
    let jembatan_v099 = {
        let state = mandor_state.lock().unwrap_or_else(|e| e.into_inner());
        Arc::clone(&state.jembatan_v099)
    };
    if let Some(resp) = jembatan_v099.tangani_rute_post_json(path_only, &body, engine.is_stopped())
    {
        return respond(
            &mut stream,
            resp.status,
            "application/json",
            &resp.body_json,
            None,
        );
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
            engine.set_planner_tersedia(brain.guru_siap());
            let tugas_id = mulai_meter(mandor_state, "lokal", "", "");
            set_fase_tugas(mandor_state, tugas_id, crate::pilar::FaseKerja::Bertindak);
            let outcome = engine.handle_command_features(&command, source, features.as_deref());
            set_fase_tugas(mandor_state, tugas_id, crate::pilar::FaseKerja::Selesai);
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
            let tugas_id = {
                engine.set_planner_tersedia(brain.guru_siap());
                let tugas_id = mulai_meter(mandor_state, "lokal", "", "");
                set_fase_tugas(mandor_state, tugas_id, crate::pilar::FaseKerja::Bertindak);
                let outcome = engine.handle_command(&goal);
                set_fase_tugas(mandor_state, tugas_id, crate::pilar::FaseKerja::Selesai);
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
                tugas_id
            };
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
            // Fetch mulai: meter langsung mengaku Otak AI
            // dengan provider/model awal, bukan lokal.
            let (jalur_awal, provider_awal, model_awal) = brain.meter_awal();
            perbarui_meter_tugas(
                mandor_state,
                tugas_id,
                &jalur_awal,
                &provider_awal,
                &model_awal,
            );
            set_fase_tugas(mandor_state, tugas_id, crate::pilar::FaseKerja::Berpikir);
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
                        catat_error_meter(
                            mandor_state,
                            tugas_id,
                            "keadaan berubah selama Otak AI merencanakan",
                        );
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
                    perbarui_meter_tugas(
                        mandor_state,
                        tugas_id,
                        &fetched.jalur,
                        &fetched.provider,
                        &fetched.model_dipakai,
                    );
                    let plan_text = format!(
                        "{}\nTingkat model: {} (routing {}, jalur {}: {}); payload {} byte.",
                        plan_text_panel(
                            &goal,
                            &fetched.plan,
                            &fetched.validated,
                            &engine.app_names(),
                        ),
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
                        Some((
                            fetched.jalur.as_str(),
                            fetched.provider.as_str(),
                            fetched.model_dipakai.as_str(),
                        )),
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
                            // Pertanyaan aman yang dijawab guru
                            // lewat aksi jawaban aman berlabel
                            // SEPELE di panel; aksi nyata tetap
                            // BERISIKO sesuai katalog/asainya.
                            let langkah_jawaban_aman = {
                                let commands: Vec<String> = report
                                    .steps
                                    .iter()
                                    .map(|step| step.command.clone())
                                    .collect();
                                rencana_jawaban_pertanyaan_aman(
                                    &goal,
                                    &commands,
                                    &engine.app_names(),
                                )
                            };
                            let classification = if report.halted_reason.is_some() {
                                "GAGAL"
                            } else if !langkah_jawaban_aman
                                && report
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
                                None,
                            );
                            let base =
                                format!("{},\"sumber\":\"guru\"}}", base.trim_end_matches('}'));
                            let json = with_panel(base, &panel_snapshot(engine, mandor_state));
                            respond(&mut stream, 200, "application/json", &json, None)
                        }
                        Err(reason) => {
                            catat_error_meter(mandor_state, tugas_id, &safe_bridge_reason(&reason));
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
                    // guru gagal merencanakan; meter error
                    // tugas ini tercatat tersaring.
                    catat_error_meter(mandor_state, tugas_id, &safe_bridge_reason(&reason));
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
        "/pilot/mulai" | "/pilot/status" | "/eval/pilot-nyata" => {
            let (code, json) = handle_pilot_route(engine, mandor_state, path_only, &body);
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
        "/events/ticket" => {
            // Tiket SSE sekali pakai berumur 30 detik. EventSource
            // tidak bisa mengirim header token sesi, jadi tiket
            // pendek ini yang masuk URL /events, bukan tokennya.
            let tiket = random_hex(16);
            {
                let mut state = mandor_state.lock().unwrap_or_else(|e| e.into_inner());
                state
                    .sse_tickets
                    .retain(|(_, dibuat)| dibuat.elapsed() < Duration::from_secs(30));
                while state.sse_tickets.len() >= 16 {
                    state.sse_tickets.remove(0);
                }
                state.sse_tickets.push((tiket.clone(), Instant::now()));
            }
            let json = format!("{{\"ticket\":{}}}", escape_json(&tiket));
            respond(&mut stream, 200, "application/json", &json, None)
        }
        "/ext/token" => {
            // Hanya pemegang token PANEL yang bisa membaca
            // port + token ekstensi untuk diisi ke opsi
            // ekstensi. Token ekstensi sendiri berlingkup
            // /ext/poll + /ext/lapor saja.
            let json = format!(
                "{{\"ok\":true,\"port\":{},\"token_ekstensi\":{},\"message\":\"Isi port dan token ekstensi ini di halaman opsi ekstensi SEMAR Jembatan Chrome. Token ini bukan token panel dan hanya bisa poll/lapor ekstensi.\"}}",
                port,
                escape_json(std::str::from_utf8(token_ekstensi).unwrap_or(""))
            );
            respond(&mut stream, 200, "application/json", &json, None)
        }
        "/ext/poll" => {
            // Ekstensi pendamping Chrome (token ekstensi
            // terpisah terverifikasi di atas, hanya
            // loopback, gerbang berhenti di atas): ambil
            // satu perintah antrian.
            let json = match engine.ambil_perintah_ext_chrome() {
                Some(perintah) => format!("{{\"perintah\":{perintah}}}"),
                None => "{\"perintah\":null}".to_string(),
            };
            respond(&mut stream, 200, "application/json", &json, None)
        }
        "/ext/lapor" => {
            let hasil = json_string_field(&body, "hasil").unwrap_or_default();
            engine.lapor_ext_chrome(hasil);
            respond(&mut stream, 200, "application/json", "{\"ok\":true}", None)
        }

        "/poll" => {
            // Cadangan polling bila SSE putus: payload yang sama
            // persis dengan event SSE. Label pemilik hanya tampil
            // di sini, tidak masuk audit.
            let json = kumpulkan_status_panel(engine, mandor_state);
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
                        &format!("Sidik suara tersimpan dari {count} contoh. Catatan jujur: secara bawaan sidik suara tidak menahan perintah siapa pun; suara yang terdengar langsung bisa memerintah. Gerbang suara hanya aktif bila Bos sendiri menyalakan SEMAR_VOICE_GATE=terkunci sebelum SEMAR dimulai."));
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
  @font-face {{
    font-family: 'AksaraJawa';
    src: url('/avatar/aksara.woff2') format('woff2');
    font-display: swap;
  }}
  :root {{
    --bg: #050609;
    --bg-panel: rgba(12, 16, 23, 0.90);
    --bg-panel-solid: #0d1119;
    --bg-btn: rgba(20, 25, 34, 0.92);
    --border-gold: rgba(214, 170, 74, 0.34);
    --border-gold-hi: rgba(242, 203, 108, 0.72);
    --gold: #f0c259;
    --gold-hi: #ffe6a3;
    --gold-dim: #b48a3e;
    --cyan: #54d8ff;
    --cyan-soft: rgba(84, 216, 255, 0.35);
    --text: #ece5d5;
    --muted: #9b9382;
    --danger: #d6453d;
    --danger-bg: rgba(122, 22, 20, 0.62);
  }}
  *, *::before, *::after {{ box-sizing: border-box; }}
  html, body {{
    margin: 0;
    padding: 0;
    min-height: 100%;
    background:
      radial-gradient(ellipse 68% 42% at 50% 6%, rgba(168, 114, 34, 0.20), transparent 62%),
      radial-gradient(ellipse 46% 38% at 50% 52%, rgba(212, 162, 54, 0.08), transparent 68%),
      linear-gradient(180deg, #06070b 0%, #090b11 55%, #050609 100%);
    color: var(--text);
    font-family: 'Segoe UI', system-ui, -apple-system, Roboto, sans-serif;
    -webkit-font-smoothing: antialiased;
    overflow-x: hidden;
  }}
  main {{
    width: min(1520px, 100%);
    margin: 0 auto;
    padding: 6px 14px 36px;
  }}

  /* ===== Topbar (Tanggal live kiri, User & Versi nyata kanan) ===== */
  .topbar {{
    display: flex;
    justify-content: space-between;
    align-items: center;
    gap: 12px;
    padding: 2px 10px 6px;
    font-size: 11px;
    font-weight: 600;
    letter-spacing: 0.14em;
    text-transform: uppercase;
    color: #c8ad72;
  }}
  .topbar span {{ white-space: nowrap; }}

  /* ===== Bingkai Utama 16:9 Satu Layar Penuh ===== */
  .bingkai {{
    position: relative;
    display: flex;
    flex-direction: column;
    justify-content: space-between;
    min-height: calc(100svh - 38px);
    padding: 8px 20px 14px;
    border-radius: 16px;
    border: 1px solid rgba(214, 170, 74, 0.42);
    background:
      radial-gradient(ellipse 56% 42% at 50% 4%, rgba(164, 112, 34, 0.18), transparent 62%),
      radial-gradient(ellipse 42% 46% at 50% 50%, rgba(28, 34, 48, 0.34), transparent 72%),
      rgba(7, 9, 14, 0.94);
    box-shadow:
      0 0 0 1px rgba(242, 203, 108, 0.08) inset,
      0 22px 60px rgba(0, 0, 0, 0.78);
    overflow: hidden;
  }}
  .bingkai::before {{
    content: '';
    position: absolute;
    inset: 6px;
    border-radius: 12px;
    border: 1px solid rgba(214, 170, 74, 0.14);
    pointer-events: none;
    z-index: 0;
  }}

  /* ===== Awan Mega Mendung Panjang Simetris Sudut Atas ===== */
  .awan {{
    position: absolute;
    top: 6px;
    width: clamp(260px, 42%, 625px);
    height: clamp(70px, 8.6vw, 112px);
    object-fit: contain;
    object-position: left top;
    pointer-events: none;
    user-select: none;
    z-index: 1;
    opacity: 0.96;
    filter: drop-shadow(0 6px 14px rgba(0, 0, 0, 0.72));
  }}
  .awan.kiri {{ left: 8px; }}
  .awan.kanan {{ right: 8px; transform: scaleX(-1); }}

  /* ===== Header: Joglo + Logo Baru + SEMAR + Pil Status ===== */
  header {{
    position: relative;
    z-index: 4;
    text-align: center;
    padding: 0 0 6px;
    flex-shrink: 0;
  }}
  #gunungan {{ display: none; }}
  .joglo-bungkus {{
    position: relative;
    width: clamp(200px, 20.5vw, 280px);
    height: clamp(64px, 6.8vw, 94px);
    margin: -4px auto 0;
    display: flex;
    align-items: flex-end;
    justify-content: center;
  }}
  #joglo {{
    width: 100%;
    height: 100%;
    object-fit: contain;
    object-position: center bottom;
    display: block;
    filter: drop-shadow(0 4px 12px rgba(0, 0, 0, 0.78));
  }}
  #logo-semar {{
    position: absolute;
    left: 50%;
    top: 6%;
    transform: translateX(-50%);
    height: 78%;
    width: auto;
    object-fit: contain;
    pointer-events: none;
    filter:
      drop-shadow(0 2px 6px rgba(0, 0, 0, 0.9))
      drop-shadow(0 0 10px rgba(84, 216, 255, 0.32));
    animation: logo-melayang 5.6s ease-in-out infinite;
  }}
  .judul-baris {{
    display: grid;
    grid-template-columns: 1fr auto 1fr;
    align-items: center;
    gap: clamp(12px, 2.2vw, 34px);
    max-width: 780px;
    margin: -2px auto 0;
  }}
  .judul-besar {{
    margin: 0;
    font-family: Georgia, 'Times New Roman', serif;
    font-size: clamp(30px, 3.6vw, 48px);
    font-weight: 700;
    letter-spacing: 0.14em;
    line-height: 1;
    padding-left: 0.14em;
    background: linear-gradient(180deg, #fff1be 0%, #f0c259 48%, #b98229 100%);
    -webkit-background-clip: text;
    background-clip: text;
    color: transparent;
    filter: drop-shadow(0 3px 10px rgba(240, 194, 89, 0.24));
    background-size: 220% 100%;
    animation: judul-shimmer 7s ease-in-out infinite;
    user-select: none;
  }}
  .aksara-judul {{
    font-family: 'AksaraJawa', Georgia, serif;
    font-size: clamp(13px, 1.3vw, 17px);
    line-height: 1.15;
    color: #d6b26a;
    letter-spacing: 0.08em;
    margin-top: 2px;
    opacity: 0.92;
  }}
  .pil {{
    display: inline-flex;
    align-items: center;
    gap: 8px;
    padding: 6px 14px;
    border-radius: 999px;
    border: 1px solid rgba(214, 170, 74, 0.42);
    background: linear-gradient(180deg, rgba(22, 26, 35, 0.92), rgba(10, 13, 19, 0.95));
    font-size: 11px;
    font-weight: 600;
    letter-spacing: 0.1em;
    color: #e9dec8;
    white-space: nowrap;
    box-shadow: 0 4px 14px rgba(0, 0, 0, 0.45);
  }}
  #pil-sistem {{ justify-self: end; }}
  #pil-ai {{ justify-self: start; }}
  .pil .titik {{
    width: 9px;
    height: 9px;
    border-radius: 50%;
    background: radial-gradient(circle, #d6f8ff 0%, #54d8ff 60%, #1d7ca6 100%);
    box-shadow: 0 0 8px rgba(84, 216, 255, 0.85);
    flex-shrink: 0;
    animation: titik-denyut 2.4s ease-in-out infinite;
  }}
  .pil.mati {{
    border-color: rgba(214, 69, 61, 0.72);
    background: rgba(68, 16, 16, 0.86);
  }}
  .pil.mati .titik {{
    background: #ff6b63;
    box-shadow: 0 0 10px rgba(255, 107, 99, 0.9);
  }}
  .pil .cincin {{
    width: 11px;
    height: 11px;
    border-radius: 50%;
    border: 1.8px solid rgba(240, 194, 89, 0.28);
    border-top-color: #ffe394;
    border-right-color: #f0c259;
    animation: putar-cincin 3.2s linear infinite;
    flex-shrink: 0;
  }}
  @keyframes putar-cincin {{ to {{ transform: rotate(360deg); }} }}

  /* ===== Grid 3 Kolom Utama ===== */
  .tata {{
    position: relative;
    z-index: 3;
    display: grid;
    grid-template-columns: minmax(226px, 24.5%) minmax(0, 1fr) minmax(226px, 24.5%);
    gap: clamp(12px, 1.4vw, 20px);
    align-items: stretch;
    flex: 1 1 auto;
    min-height: 0;
    margin-top: 6px;
  }}
  .kolom {{
    display: flex;
    flex-direction: column;
    gap: clamp(10px, 1.1vw, 14px);
    min-height: 0;
  }}
  .panel-kotak {{
    position: relative;
    background: var(--bg-panel);
    border: 1px solid var(--border-gold);
    border-radius: 12px;
    padding: 12px 13px;
    box-shadow:
      0 1px 0 rgba(255, 230, 163, 0.08) inset,
      0 10px 26px rgba(0, 0, 0, 0.52);
    display: flex;
    flex-direction: column;
    min-height: 0;
    transition: border-color 0.22s, box-shadow 0.22s;
  }}
  .panel-kotak::before {{
    content: '';
    position: absolute;
    top: -1px;
    left: 14px;
    right: 14px;
    height: 1.5px;
    background: linear-gradient(90deg, rgba(240, 194, 89, 0.65) 0%, rgba(240, 194, 89, 0.15) 55%, rgba(84, 216, 255, 0.72) 100%);
    border-radius: 2px;
    pointer-events: none;
  }}
  .panel-kotak.tumbuh {{ flex: 1 1 auto; min-height: 0; }}
  .panel-judul {{
    display: flex;
    align-items: center;
    gap: 7px;
    margin: 0 0 10px;
    font-size: 11.5px;
    font-weight: 700;
    letter-spacing: 0.13em;
    color: var(--gold-hi);
    text-transform: uppercase;
    flex-shrink: 0;
  }}
  .panel-judul svg {{
    width: 15px;
    height: 15px;
    stroke: var(--gold);
    fill: none;
    stroke-width: 1.8;
    stroke-linecap: round;
    stroke-linejoin: round;
    flex-shrink: 0;
  }}

  /* ===== Mode Asisten (2 Tombol Saja: Suara Aktif + Respon Cepat) ===== */
  .mode-baris {{
    display: grid;
    grid-template-columns: 1fr 1fr;
    gap: 8px;
  }}
  .mode-baris button {{
    padding: 8px 10px;
    border-radius: 8px;
    border: 1px solid rgba(214, 170, 74, 0.34);
    background: var(--bg-btn);
    color: #ddd5c3;
    font-size: 12px;
    font-weight: 600;
    cursor: pointer;
    transition: background 0.18s, border-color 0.18s, color 0.18s, box-shadow 0.18s;
  }}
  .mode-baris button:hover {{
    border-color: var(--border-gold-hi);
    color: #fff;
  }}
  .mode-baris button.aktif {{
    background: linear-gradient(180deg, #ffe395 0%, #e5af42 100%);
    border-color: #ffe8aa;
    color: #161006;
    box-shadow: 0 0 14px rgba(240, 194, 89, 0.38);
  }}

  /* ===== Riwayat Percakapan ===== */
  #riwayat {{
    flex: 1 1 auto;
    min-height: 130px;
    max-height: clamp(190px, 34vh, 360px);
    overflow-y: auto;
    display: flex;
    flex-direction: column;
    gap: 9px;
    padding-right: 4px;
    font-size: 12.5px;
    line-height: 1.42;
    scrollbar-width: thin;
    scrollbar-color: rgba(214, 170, 74, 0.4) transparent;
  }}
  #riwayat .kosong {{
    color: var(--muted);
    font-size: 12px;
    line-height: 1.5;
    padding: 6px 2px;
  }}
  .entri {{ display: flex; flex-direction: column; gap: 2px; animation: entri-masuk 0.28s ease-out; }}
  @keyframes entri-masuk {{ from {{ opacity: 0; transform: translateY(4px); }} to {{ opacity: 1; transform: none; }} }}
  .entri .siapa {{
    font-size: 11px;
    font-weight: 700;
    letter-spacing: 0.04em;
    color: var(--gold);
  }}
  .entri.user .siapa {{ color: #a7d8ee; }}
  .entri .isi {{ color: #ece5d5; word-break: break-word; white-space: pre-wrap; }}

  /* ===== Kolom Tengah: Panggung Avatar SEMAR ===== */
  .tengah {{
    display: flex;
    flex-direction: column;
    align-items: center;
    justify-content: center;
    min-height: 0;
    gap: 8px;
  }}
  #avatar-stage {{
    position: relative;
    width: 100%;
    flex: 0 1 auto;
    aspect-ratio: 16 / 10;
    max-height: 54vh;
    border-radius: 16px;
    overflow: hidden;
    background: radial-gradient(circle at 50% 46%, #131822 0%, #07090e 72%, #040508 100%);
    border: 1px solid rgba(240, 194, 89, 0.56);
    box-shadow:
      0 0 28px rgba(240, 194, 89, 0.14) inset,
      0 14px 36px rgba(0, 0, 0, 0.72);
    isolation: isolate;
    animation: panggung-napas 6.4s ease-in-out infinite;
    transform-origin: center;
  }}
  #avatar-stage.kecil {{
    max-width: 360px;
    min-height: 220px;
    max-height: 250px;
  }}
  #avatar-stage.sembunyi {{ display: none; }}
  .avatar-layer {{
    position: absolute;
    inset: 0;
    pointer-events: none;
  }}
  #layer-far {{ z-index: 1; }}
  #layer-glow {{ z-index: 2; pointer-events: none; position: absolute; inset: 0; }}
  #layer-mid {{ z-index: 3; }}
  #avatar-vignette {{
    position: absolute;
    inset: 0;
    z-index: 4;
    pointer-events: none;
    background: radial-gradient(ellipse 76% 78% at 50% 48%, transparent 52%, rgba(4, 5, 9, 0.72) 100%);
  }}
  #layer-avatar {{ z-index: 5; }}
  #layer-front {{ z-index: 7; }}

  /* Hilangkan aura/sinar kuning di atas rambut Semar + ring lama yang bentrok */
  #avatar-halo, #avatar-rays, #avatar-gunungan, #avatar-ring {{ display: none !important; }}

  #avatar-bg {{ width: 100%; height: 100%; opacity: 0.35; }}
  .avatar-rim {{
    position: absolute;
    top: 12%;
    bottom: 8%;
    width: 14%;
    pointer-events: none;
    opacity: 0.32;
  }}
  #rim-l {{ left: 0; background: radial-gradient(ellipse at left, rgba(84, 216, 255, 0.22), transparent 72%); }}
  #rim-r {{ right: 0; background: radial-gradient(ellipse at right, rgba(240, 194, 89, 0.22), transparent 72%); }}
  #avatar-floor {{
    position: absolute;
    left: 16%;
    right: 16%;
    bottom: 0;
    height: 16%;
    background: radial-gradient(ellipse at 50% 100%, rgba(84, 216, 255, 0.16), transparent 72%);
  }}

  /* Avatar body + aksara + mandala hologram + kepala */
  #avatar-body {{
    position: absolute;
    inset: 0;
    width: 100%;
    height: 100%;
    object-fit: fill;
    z-index: 1;
  }}
  #avatar-aksara {{
    position: absolute;
    inset: 0;
    width: 100%;
    height: 100%;
    z-index: 2;
    opacity: 0.92;
  }}
  #avatar-hologram {{
    position: absolute;
    inset: 0;
    width: 100%;
    height: 100%;
    z-index: 3;
    pointer-events: none;
    filter: drop-shadow(0 0 5px rgba(240, 194, 89, 0.32));
    animation: holo-denyut 5.2s ease-in-out infinite;
  }}
  @keyframes holo-denyut {{
    0%, 100% {{ opacity: 0.88; filter: drop-shadow(0 0 4px rgba(240, 194, 89, 0.26)); }}
    50% {{ opacity: 1; filter: drop-shadow(0 0 9px rgba(84, 216, 255, 0.34)); }}
  }}
  #holo-putar {{
    transform-origin: 280px 175px;
    animation: holo-spin 46s linear infinite;
  }}
  #holo-putar-lawan {{
    transform-origin: 280px 175px;
    animation: holo-spin-rev 64s linear infinite;
  }}
  @keyframes holo-spin {{ to {{ transform: rotate(360deg); }} }}
  @keyframes holo-spin-rev {{ to {{ transform: rotate(-360deg); }} }}

  #avatar-headwrap {{
    position: absolute;
    inset: 0;
    z-index: 5;
    transform-origin: 50% 42%;
  }}
  #avatar-head {{
    position: absolute;
    inset: 0;
    width: 100%;
    height: 100%;
    object-fit: fill;
  }}
  #avatar-jaw {{
    position: absolute;
    left: 37.5%;
    top: 47.5%;
    width: 25%;
    height: auto;
  }}
  #avatar-mouth {{
    position: absolute;
    left: 42%;
    top: 47.5%;
    width: 16%;
    height: 4.9%;
    opacity: 0;
    transform-origin: 50% 25%;
  }}
  .avatar-iris {{
    position: absolute;
    top: 35.7%;
    width: 4.5%;
    aspect-ratio: 1;
    transform: translate(-50%, -50%);
    height: auto;
    pointer-events: none;
    mix-blend-mode: screen;
    opacity: 0.92;
  }}
  #iris-l {{ left: 44.75%; }}
  #iris-r {{ left: 55.3%; }}
  .avatar-lid {{
    position: absolute;
    top: 30.8%;
    width: 6.2%;
    height: 4.8%;
    border-radius: 50%;
    background: #8c5a18;
    opacity: 0;
    transform-origin: top center;
    transform: scaleY(0);
  }}
  #lid-l {{ left: 42.3%; }}
  #lid-r {{ left: 51.5%; }}

  .avatar-lamp {{
    position: absolute;
    width: 10px;
    height: 10px;
    border-radius: 50%;
    z-index: 6;
    pointer-events: none;
    filter: blur(2.5px);
  }}
  .lamp-oranye {{ background: #ff7b29; box-shadow: 0 0 12px #ff7b29; }}
  .lamp-biru {{ background: #54d8ff; box-shadow: 0 0 12px #54d8ff; }}
  .lamp-pos-1 {{ left: 37%; top: 72%; }}
  .lamp-pos-2 {{ left: 42%; top: 67%; }}
  .lamp-pos-3 {{ left: 61%; top: 72%; }}
  .lamp-pos-4 {{ left: 57%; top: 67%; }}
  .lamp-pos-5 {{ left: 49.5%; top: 82%; }}

  #avatar-tech {{
    position: absolute;
    inset: 0;
    width: 100%;
    height: 100%;
    opacity: 0.55;
  }}
  #avatar-frame {{
    position: absolute;
    inset: 0;
    width: 100%;
    height: 100%;
    z-index: 8;
    pointer-events: none;
  }}
  #avatar-scrim {{
    position: absolute;
    left: 0;
    right: 0;
    bottom: 0;
    height: 22%;
    z-index: 8;
    pointer-events: none;
    background: linear-gradient(180deg, transparent 0%, rgba(5, 7, 11, 0.72) 100%);
  }}

  /* Lencana Mikrofon kiri-atas panggung */
  #mic-indicator {{
    position: absolute;
    top: 12px;
    left: 14px;
    z-index: 9;
    display: inline-flex;
    align-items: center;
    gap: 7px;
    padding: 5px 12px;
    border-radius: 999px;
    border: 1px solid rgba(214, 170, 74, 0.45);
    background: rgba(11, 14, 21, 0.86);
    backdrop-filter: blur(6px);
    font-size: 11.5px;
    font-weight: 600;
    color: #efe4cc;
    letter-spacing: 0.03em;
  }}
  #mic-indicator.on {{
    border-color: rgba(240, 194, 89, 0.85);
    box-shadow: 0 0 14px rgba(240, 194, 89, 0.25);
  }}
  #mic-dot {{
    width: 8px;
    height: 8px;
    border-radius: 50%;
    background: #6f7787;
    flex-shrink: 0;
  }}
  #mic-indicator.on #mic-dot {{
    background: #ffe394;
    box-shadow: 0 0 8px #f0c259;
  }}
  #mic-pulse {{
    position: absolute;
    inset: -2px;
    border-radius: 999px;
    border: 1px solid rgba(240, 194, 89, 0.65);
    opacity: 0;
    pointer-events: none;
  }}
  #avatar-subtitle {{
    position: absolute;
    left: 50%;
    bottom: 12px;
    transform: translate(-50%, 8px);
    z-index: 9;
    max-width: 88%;
    padding: 6px 14px;
    border-radius: 999px;
    border: 1px solid rgba(240, 194, 89, 0.36);
    background: rgba(8, 11, 18, 0.84);
    color: #fff2ce;
    font-size: 12.5px;
    line-height: 1.35;
    overflow-wrap: break-word;
    text-align: center;
    opacity: 0;
    transition: opacity 0.24s, transform 0.24s;
    pointer-events: none;
  }}
  #avatar-subtitle.tampil {{
    opacity: 1;
    transform: translate(-50%, 0);
  }}

  /* Tombol AVATAR: PENUH tepat di bawah panggung */
  #avatar-mode {{
    padding: 5px 18px;
    border-radius: 999px;
    border: 1px solid rgba(214, 170, 74, 0.48);
    background: linear-gradient(180deg, rgba(24, 29, 39, 0.94), rgba(11, 14, 20, 0.96));
    color: #ebdcb8;
    font-size: 11px;
    font-weight: 700;
    letter-spacing: 0.14em;
    text-transform: uppercase;
    cursor: pointer;
    transition: border-color 0.18s, box-shadow 0.18s, color 0.18s;
  }}
  #avatar-mode:hover {{
    border-color: var(--gold-hi);
    color: #fff;
    box-shadow: 0 0 12px rgba(240, 194, 89, 0.24);
  }}

  /* ===== Kanan: Analisis Suara + Aksi Cepat ===== */
  #waveform {{
    width: 100%;
    height: clamp(92px, 13.5vh, 134px);
    display: block;
    border-radius: 8px;
    border: 1px solid rgba(214, 170, 74, 0.22);
    background: #070a10;
  }}
  .suara-meta {{
    margin-top: 8px;
    font-size: 10.5px;
    font-weight: 600;
    letter-spacing: 0.08em;
    color: #c8beaa;
    text-align: center;
    white-space: nowrap;
    overflow: hidden;
    text-overflow: ellipsis;
  }}
  .aksi-grid {{
    display: grid;
    grid-template-columns: repeat(3, minmax(0, 1fr));
    gap: 8px;
    flex: 1 1 auto;
    align-content: stretch;
  }}
  .aksi-grid button {{
    display: flex;
    flex-direction: column;
    align-items: center;
    justify-content: center;
    gap: 6px;
    padding: 10px 6px;
    min-height: 68px;
    border-radius: 10px;
    border: 1px solid rgba(214, 170, 74, 0.30);
    background:
      radial-gradient(ellipse 90% 62% at 50% 38%, rgba(240, 194, 89, 0.10), transparent 70%),
      linear-gradient(180deg, rgba(22, 27, 37, 0.94), rgba(12, 16, 23, 0.96));
    color: #e6dcc7;
    font-size: 11px;
    font-weight: 600;
    cursor: pointer;
    transition: border-color 0.18s, transform 0.14s, box-shadow 0.18s, background 0.18s;
  }}
  .aksi-grid button:hover {{
    border-color: var(--gold-hi);
    background: linear-gradient(180deg, rgba(35, 39, 48, 0.96), rgba(18, 22, 31, 0.98));
    box-shadow: 0 0 14px rgba(240, 194, 89, 0.18);
    transform: translateY(-1px);
  }}
  .aksi-grid button svg {{
    width: 25px;
    height: 25px;
    transition: transform 0.18s, filter 0.18s;
    stroke: var(--gold);
    fill: none;
    stroke-width: 1.7;
    stroke-linecap: round;
    stroke-linejoin: round;
  }}

  /* ===== Bar Perintah Bawah + Gunungan Bunga Sudut ===== */
  .perintah-bar {{
    position: relative;
    z-index: 4;
    margin: 10px 112px 2px;
    padding: 8px 10px;
    border-radius: 14px;
    border: 1px solid rgba(214, 170, 74, 0.38);
    background: rgba(11, 15, 22, 0.94);
    box-shadow: 0 10px 26px rgba(0, 0, 0, 0.62);
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    gap: 8px;
    flex-shrink: 0;
  }}
  .perintah-bar input[type="text"] {{
    flex: 1 1 240px;
    min-width: 160px;
    padding: 9px 14px;
    border-radius: 9px;
    border: 1px solid rgba(214, 170, 74, 0.32);
    background: rgba(6, 9, 14, 0.94);
    color: var(--text);
    font-size: 13.5px;
    outline: none;
    transition: border-color 0.18s, box-shadow 0.18s;
  }}
  .perintah-bar input[type="text"]:focus {{
    border-color: var(--gold-hi);
    box-shadow: 0 0 0 2px rgba(240, 194, 89, 0.18);
  }}
  .perintah-bar .row {{
    display: flex;
    flex-wrap: wrap;
    gap: 7px;
    margin: 0;
  }}
  .perintah-bar button {{
    padding: 9px 14px;
    border-radius: 9px;
    border: 1px solid rgba(214, 170, 74, 0.44);
    background: var(--bg-btn);
    color: #efe5cf;
    font-size: 12.5px;
    font-weight: 600;
    cursor: pointer;
    white-space: nowrap;
    transition: border-color 0.18s, background 0.18s, box-shadow 0.18s;
  }}
  .perintah-bar button:hover {{ border-color: var(--gold-hi); color: #fff; }}
  #send {{
    background: linear-gradient(180deg, #ffe395 0%, #e1a839 100%);
    border-color: #ffeaad;
    color: #161006;
    font-weight: 700;
    padding: 9px 20px;
  }}
  #send:hover {{ box-shadow: 0 0 14px rgba(240, 194, 89, 0.45); color: #161006; }}
  #mic.listening {{
    border-color: var(--cyan);
    background: rgba(18, 56, 74, 0.88);
    color: #dff8ff;
    box-shadow: 0 0 12px rgba(84, 216, 255, 0.35);
  }}
  .perintah-bar button.danger {{
    border-color: rgba(235, 87, 80, 0.82);
    background: var(--danger-bg);
    color: #ffd9d6;
  }}
  .perintah-bar button.danger:hover {{
    background: rgba(162, 28, 24, 0.84);
    box-shadow: 0 0 14px rgba(214, 69, 61, 0.42);
  }}
  .perintah-bar .hint {{
    width: 100%;
    margin: 0;
    font-size: 11px;
    color: var(--muted);
    line-height: 1.35;
  }}
  #voice-status:empty {{ display: none; }}

  /* Gunungan + bunga kamboja putih sudut bawah — kecil, rapi, tidak menutup teks */
  .gunungan-sudut {{
    position: absolute;
    bottom: 4px;
    width: clamp(64px, 5.8vw, 86px);
    height: auto;
    pointer-events: none;
    user-select: none;
    z-index: 2;
    opacity: 0.96;
    filter: drop-shadow(0 4px 12px rgba(0, 0, 0, 0.78));
  }}
  .gunungan-sudut.kiri {{ left: 6px; }}
  .gunungan-sudut.kanan {{ right: 6px; transform: scaleX(-1); }}

  /* ===== Modal Aksi Cepat In-Panel (pengganti window.prompt) ===== */
  .modal-latar {{
    position: fixed;
    inset: 0;
    z-index: 100;
    background: rgba(3, 5, 9, 0.76);
    backdrop-filter: blur(5px);
    display: none;
    align-items: center;
    justify-content: center;
    padding: 16px;
  }}
  .modal-latar.terbuka {{ display: flex; }}
  .modal-kotak {{
    width: min(440px, 100%);
    border-radius: 14px;
    border: 1px solid rgba(240, 194, 89, 0.56);
    background: #0d121b;
    padding: 18px;
    box-shadow: 0 20px 56px rgba(0, 0, 0, 0.85);
    display: flex;
    flex-direction: column;
    gap: 12px;
  }}
  .modal-kotak h3 {{
    margin: 0;
    font-size: 14px;
    letter-spacing: 0.1em;
    text-transform: uppercase;
    color: var(--gold-hi);
  }}
  .modal-kotak p {{
    margin: 0;
    font-size: 12.5px;
    color: var(--muted);
    line-height: 1.45;
  }}
  .modal-pilihan {{
    display: flex;
    flex-wrap: wrap;
    gap: 8px;
  }}
  .modal-pilihan button {{
    padding: 7px 12px;
    border-radius: 8px;
    border: 1px solid rgba(214, 170, 74, 0.36);
    background: var(--bg-btn);
    color: var(--text);
    font-size: 12px;
    font-weight: 600;
    cursor: pointer;
  }}
  .modal-pilihan button:hover, .modal-pilihan button.terpilih {{
    border-color: var(--gold-hi);
    background: rgba(240, 194, 89, 0.18);
    color: #fff;
  }}
  .modal-input {{
    width: 100%;
    padding: 10px 12px;
    border-radius: 8px;
    border: 1px solid rgba(214, 170, 74, 0.4);
    background: #070a10;
    color: var(--text);
    font-size: 13.5px;
    outline: none;
  }}
  .modal-input:focus {{ border-color: var(--gold-hi); }}
  .modal-input.tersembunyi {{ display: none; }}
  .modal-aksi {{
    display: flex;
    justify-content: flex-end;
    gap: 8px;
  }}
  .modal-aksi button {{
    padding: 8px 16px;
    border-radius: 8px;
    border: 1px solid rgba(214, 170, 74, 0.42);
    background: var(--bg-btn);
    color: var(--text);
    font-size: 12.5px;
    font-weight: 600;
    cursor: pointer;
  }}
  .modal-aksi button.utama {{
    background: linear-gradient(180deg, #ffe395 0%, #e1a839 100%);
    border-color: #ffeaad;
    color: #161006;
    font-weight: 700;
  }}

  /* ===== Kartu Pengaturan & Kontrol Lanjutan (di bawah lipatan) ===== */
  .pengaturan-judul {{
    margin: 26px 4px 10px;
    font-size: 12px;
    font-weight: 700;
    letter-spacing: 0.18em;
    color: var(--gold);
    text-transform: uppercase;
  }}
  .card {{
    background: var(--bg-panel-solid);
    border: 1px solid var(--border-gold);
    border-radius: 12px;
    padding: 16px;
    margin-top: 12px;
    box-shadow: 0 10px 26px rgba(0, 0, 0, 0.48);
  }}
  .card label {{
    display: block;
    margin: 12px 0 6px;
    font-size: 12.5px;
    font-weight: 600;
    color: var(--gold-hi);
  }}
  .card label:first-child {{ margin-top: 0; }}
  .card input[type="text"],
  .card input[type="password"],
  .card select {{
    width: 100%;
    padding: 9px 12px;
    margin-bottom: 8px;
    border-radius: 8px;
    border: 1px solid rgba(214, 170, 74, 0.32);
    background: #070a10;
    color: var(--text);
    font-size: 13.5px;
  }}
  .card .row {{
    display: flex;
    flex-wrap: wrap;
    gap: 8px;
    margin: 6px 0 10px;
  }}
  .card button {{
    padding: 8px 14px;
    border-radius: 8px;
    border: 1px solid rgba(214, 170, 74, 0.45);
    background: var(--bg-btn);
    color: var(--text);
    font-size: 12.5px;
    font-weight: 600;
    cursor: pointer;
  }}
  .card button:hover {{ border-color: var(--gold-hi); color: #fff; }}
  .card pre {{
    margin: 0;
    padding: 12px;
    border-radius: 8px;
    border: 1px solid rgba(214, 170, 74, 0.24);
    background: #070a10;
    color: #efe5cf;
    white-space: pre-wrap;
    word-break: break-word;
    font-size: 13px;
    line-height: 1.5;
  }}
  .hint {{
    margin: 6px 0 0;
    font-size: 12px;
    color: var(--muted);
    line-height: 1.4;
  }}

  /* ===== Mode Ringkas (/hud/ringkas) ===== */
  body.ringkas .kolom,
  body.ringkas .pengaturan-judul,
  body.ringkas .card {{ display: none; }}
  body.ringkas .tata {{ grid-template-columns: minmax(0, 1fr); }}
  body.ringkas main {{ max-width: 760px; }}
  body.ringkas .perintah-bar {{ margin: 10px 0 0; }}

  /* ===== Responsif Laptop Pendek (1366x768) ===== */
  @media (max-height: 820px) and (min-width: 1081px) {{
    .bingkai {{ padding: 6px 16px 10px; }}
    .joglo-bungkus {{ height: 64px; width: 210px; }}
    .judul-besar {{ font-size: 32px; }}
    .aksara-judul {{ font-size: 13px; }}
    .panel-kotak {{ padding: 9px 11px; }}
    .panel-judul {{ margin-bottom: 7px; font-size: 11px; }}
    .aksi-grid button {{ min-height: 54px; padding: 7px 4px; }}
    #waveform {{ height: 84px; }}
    #avatar-stage {{ min-height: 240px; max-height: 46vh; }}
    .perintah-bar {{ margin: 8px 116px 0; padding: 6px 8px; }}
    .gunungan-sudut {{ width: 92px; }}
  }}

  /* ===== Responsif HP / Tablet (<= 1080px): tidak terpotong ===== */
  @media (max-width: 1080px) {{
    main {{ padding: 6px 8px 28px; }}
    .topbar {{
      flex-direction: column;
      align-items: flex-start;
      gap: 2px;
      font-size: 10px;
      padding: 2px 4px 6px;
    }}
    .bingkai {{
      min-height: auto;
      padding: 8px 10px 66px;
    }}
    .awan {{
      width: 38%;
      max-width: 170px;
      height: 48px;
      top: 4px;
      opacity: 0.72;
    }}
    .joglo-bungkus {{ width: 175px; height: 58px; }}
    .judul-baris {{
      grid-template-columns: 1fr;
      gap: 6px;
      justify-items: center;
      margin-top: 2px;
    }}
    #pil-sistem, #pil-ai {{ justify-self: center; }}
    .judul-besar {{ font-size: 30px; order: -1; }}
    .tata {{
      grid-template-columns: minmax(0, 1fr);
      gap: 10px;
    }}
    .tengah {{ order: -1; }}
    #avatar-stage {{
      min-height: 260px;
      max-height: 360px;
      aspect-ratio: 16 / 10;
    }}
    #riwayat {{ max-height: 220px; }}
    .perintah-bar {{
      margin: 10px 0 0;
      padding: 8px;
    }}
    .perintah-bar .row {{ width: 100%; }}
    .perintah-bar button {{ flex: 1 1 auto; text-align: center; }}
    .gunungan-sudut {{ width: 52px; opacity: 0.85; }}
  }}

  /* ===== Efek hidup: shimmer, glow bernapas, hover & fokus ===== */
  @keyframes judul-shimmer {{
    0%, 100% {{ background-position: 0% 50%; }}
    50% {{ background-position: 100% 50%; }}
  }}
  @keyframes logo-melayang {{
    0%, 100% {{ transform: translateX(-50%) translateY(0); }}
    50% {{ transform: translateX(-50%) translateY(-2.5px); }}
  }}
  @keyframes titik-denyut {{
    0%, 100% {{ box-shadow: 0 0 5px rgba(84, 216, 255, 0.55); }}
    50% {{ box-shadow: 0 0 12px rgba(84, 216, 255, 0.95); }}
  }}
  @keyframes panggung-napas {{
    0%, 100% {{ box-shadow: 0 0 28px rgba(240, 194, 89, 0.13) inset, 0 14px 36px rgba(0, 0, 0, 0.72); }}
    50% {{ box-shadow: 0 0 38px rgba(84, 216, 255, 0.16) inset, 0 14px 40px rgba(0, 0, 0, 0.76); }}
  }}
  .panel-kotak:hover {{
    border-color: rgba(242, 203, 108, 0.58);
    box-shadow: 0 1px 0 rgba(255, 230, 163, 0.10) inset, 0 12px 30px rgba(0, 0, 0, 0.56), 0 0 18px rgba(240, 194, 89, 0.10);
  }}
  .aksi-grid button:hover svg {{ transform: translateY(-2px) scale(1.08); filter: drop-shadow(0 0 6px rgba(240, 194, 89, 0.65)); }}
  button:active {{ transform: scale(0.975); }}
  button:focus-visible, input:focus-visible, select:focus-visible {{
    outline: 2px solid var(--cyan);
    outline-offset: 2px;
  }}
  .modal-latar.terbuka .modal-kotak {{ animation: modal-masuk 0.24s ease-out; }}
  @keyframes modal-masuk {{
    from {{ opacity: 0; transform: translateY(10px) scale(0.975); }}
    to {{ opacity: 1; transform: none; }}
  }}
  #mic-indicator.on #mic-pulse {{ animation: mic-denyut 1.8s ease-out infinite; }}
  @keyframes mic-denyut {{
    0% {{ opacity: 0.75; transform: scale(1); }}
    100% {{ opacity: 0; transform: scale(1.14); }}
  }}
  ::selection {{ background: rgba(240, 194, 89, 0.38); color: #fff8e2; }}
  .card input[type="range"] {{ width: 100%; accent-color: var(--gold); margin: 2px 0 10px; }}
  .card .saklar {{ display: flex; align-items: center; gap: 8px; font-size: 13px; color: var(--text); margin: 8px 0; cursor: pointer; }}
  .card .saklar input {{ width: 17px; height: 17px; accent-color: var(--gold); }}
  .status-grid {{ display: grid; grid-template-columns: repeat(auto-fit, minmax(240px, 1fr)); gap: 8px; margin-top: 10px; }}
  .status-grid p {{
    margin: 0; padding: 9px 11px; border-radius: 8px; font-size: 12px; line-height: 1.45;
    border: 1px solid rgba(214, 170, 74, 0.22); background: #070a10; color: #ddd3ba;
    white-space: pre-wrap; word-break: break-word;
  }}
  .status-grid p:empty {{ display: none; }}

  @media (prefers-reduced-motion: reduce) {{
    .pil .cincin, .pil .titik, #holo-putar, #holo-putar-lawan, #avatar-hologram,
    .judul-besar, #logo-semar, #avatar-stage, #mic-indicator.on #mic-pulse,
    .entri, .modal-latar.terbuka .modal-kotak {{ animation: none; }}
    button, input, select, #avatar-mode, .panel-kotak {{ transition: none; }}
  }}
</style>
</head>
<body>
<main>
  <div class="topbar">
    <span id="tanggal-panel">—</span>
    <span>USER: ADMIN &nbsp;•&nbsp; SEMAR ASSISTANT v{versi}</span>
  </div>
  <div class="bingkai">
    <img class="awan kiri" src="/hud/awan-mega-mendung.webp" alt="">
    <img class="awan kanan" src="/hud/awan-mega-mendung.webp" alt="">
    <header>
      <svg id="gunungan" class="idle" width="90" height="120" viewBox="0 0 90 120" aria-hidden="true"></svg>
      <div class="joglo-bungkus">
        <img id="joglo" src="/hud/joglo-genteng.webp" alt="Atap joglo genteng cokelat">
        <img id="logo-semar" src="/hud/logo-semar.webp" alt="Logo SEMAR gunungan emas bermata bintang biru">
      </div>
      <div class="judul-baris">
        <div class="pil" id="pil-sistem"><span class="titik"></span><span id="pil-sistem-teks">SISTEM: AKTIF</span></div>
        <h1 class="judul-besar">SEMAR</h1>
        <div class="pil" id="pil-ai"><span class="cincin"></span><span id="pil-ai-teks">AI CORE: OPTIMAL</span></div>
      </div>
      <div class="aksara-judul" aria-hidden="true">ꦱꦼꦩꦂ</div>
    </header>

    <div class="tata">
      <div class="kolom">
        <section class="panel-kotak" aria-label="Mode asisten">
          <h2 class="panel-judul">
            <svg viewBox="0 0 24 24" aria-hidden="true"><circle cx="12" cy="12" r="4"/><path d="M12 2v3M12 19v3M4.9 4.9l2.1 2.1M17 17l2.1 2.1M2 12h3M19 12h3M4.9 19.1L7 17M17 7l2.1-2.1"/></svg>
            MODE ASISTEN
          </h2>
          <div class="mode-baris">
            <button id="mode-suara" type="button" class="aktif" aria-pressed="true">Suara Aktif</button>
            <button id="mode-cepat" type="button" aria-pressed="false">Respon Cepat</button>
          </div>
        </section>
        <section class="panel-kotak tumbuh" aria-label="Riwayat percakapan">
          <h2 class="panel-judul">
            <svg viewBox="0 0 24 24" aria-hidden="true"><path d="M21 12a8.5 8.5 0 0 1-8.5 8.5 8.4 8.4 0 0 1-3.8-.9L3 21l1.4-5.2A8.5 8.5 0 1 1 21 12z"/></svg>
            RIWAYAT PERCAKAPAN
          </h2>
          <div id="riwayat" aria-live="polite"><div class="kosong">Belum ada percakapan. Perintah Bos dan jawaban SEMAR tampil di sini.</div></div>
        </section>
      </div>

      <div class="tengah">
        <div id="avatar-stage" data-state="idle" role="img" aria-label="Avatar SEMAR cyborg beranimasi">
          <div class="avatar-layer" id="layer-far">
            <svg id="avatar-bg" viewBox="0 0 560 350" preserveAspectRatio="none" aria-hidden="true">
              <g fill="none" stroke="#8a6420" stroke-width="0.9" opacity=".36">
                <path d="M0 52 H108 L140 84 H210 M560 44 H452 L420 76 H350"/>
                <path d="M0 132 H72 L106 164 H164 M560 138 H488 L454 170 H396"/>
                <path d="M0 240 H94 L128 210 H180 M560 232 H466 L432 202 H380"/>
                <circle cx="108" cy="52" r="2.5"/><circle cx="452" cy="44" r="2.5"/>
                <circle cx="72" cy="132" r="2.5"/><circle cx="488" cy="138" r="2.5"/>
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
            <svg id="avatar-ring" viewBox="0 0 560 350" aria-hidden="true">
              <g id="ring-spin"></g>
              <path id="arc-mic" d="M0 0"/>
              <path id="arc-mouth" d="M0 0"/>
            </svg>
          </div>
          <div id="avatar-vignette"></div>
          <div class="avatar-layer" id="layer-avatar">
            <img id="avatar-body" src="/avatar/badan.webp" alt="">
            <canvas id="avatar-aksara" aria-hidden="true"></canvas>
            <svg id="avatar-hologram" viewBox="0 0 560 350" aria-hidden="true">
              <defs>
                <mask id="holo-siluet" maskUnits="userSpaceOnUse" x="0" y="0" width="560" height="350">
                  <rect x="0" y="0" width="560" height="350" fill="#fff"/>
                  <ellipse cx="280" cy="122" rx="92" ry="96" fill="#000"/>
                  <path d="M122 350 L152 262 Q166 224 214 208 L346 208 Q394 224 408 262 L438 350 Z" fill="#000"/>
                </mask>
                <radialGradient id="holo-glow" cx="50%" cy="50%" r="50%">
                  <stop offset="0%" stop-color="#f0c259" stop-opacity="0.14"/>
                  <stop offset="68%" stop-color="#f0c259" stop-opacity="0.04"/>
                  <stop offset="100%" stop-color="#f0c259" stop-opacity="0"/>
                </radialGradient>
              </defs>
              <g mask="url(#holo-siluet)">
                <circle cx="280" cy="175" r="168" fill="url(#holo-glow)"/>
                <g fill="none" stroke="#e8ba54">
                  <circle cx="280" cy="175" r="166" stroke-width="1.35" opacity=".78"/>
                  <circle cx="280" cy="175" r="158" stroke-width="0.7" opacity=".48"/>
                  <circle cx="280" cy="175" r="144" stroke-width="1.25" opacity=".72"/>
                  <circle cx="280" cy="175" r="120" stroke-width="0.8" stroke-dasharray="2 6" opacity=".62"/>
                  <circle cx="280" cy="175" r="102" stroke-width="1.15" opacity=".68"/>
                  <circle cx="280" cy="175" r="84" stroke-width="0.75" stroke-dasharray="4 6" opacity=".52"/>
                </g>
                <g id="holo-putar" fill="none" stroke="#f5d37d">
                  <polygon points="280.0,9.0 323.2,70.6 397.4,57.6 384.4,131.8 446.0,175.0 384.4,218.2 397.4,292.4 323.2,279.4 280.0,341.0 236.8,279.4 162.6,292.4 175.6,218.2 114.0,175.0 175.6,131.8 162.6,57.6 236.8,70.6" stroke-width="1.45" opacity=".78"/>
                  <circle cx="280" cy="175" r="131" stroke-width="2.6" stroke-dasharray="1.5 8.5" opacity=".74"/>
                  <g stroke-width="1.1" opacity=".68">
                    <line x1="436.0" y1="175.0" x2="444.0" y2="175.0"/><line x1="433.6" y1="202.1" x2="441.5" y2="203.5"/>
                    <line x1="426.6" y1="228.4" x2="434.1" y2="231.1"/><line x1="415.1" y1="253.0" x2="422.0" y2="257.0"/>
                    <line x1="399.5" y1="275.3" x2="405.6" y2="280.4"/><line x1="380.3" y1="294.5" x2="385.4" y2="300.6"/>
                    <line x1="358.0" y1="310.1" x2="362.0" y2="317.0"/><line x1="333.4" y1="321.6" x2="336.1" y2="329.1"/>
                    <line x1="307.1" y1="328.6" x2="308.5" y2="336.5"/><line x1="280.0" y1="331.0" x2="280.0" y2="339.0"/>
                    <line x1="252.9" y1="328.6" x2="251.5" y2="336.5"/><line x1="226.6" y1="321.6" x2="223.9" y2="329.1"/>
                    <line x1="202.0" y1="310.1" x2="198.0" y2="317.0"/><line x1="179.7" y1="294.5" x2="174.6" y2="300.6"/>
                    <line x1="160.5" y1="275.3" x2="154.4" y2="280.4"/><line x1="144.9" y1="253.0" x2="138.0" y2="257.0"/>
                    <line x1="133.4" y1="228.4" x2="125.9" y2="231.1"/><line x1="126.4" y1="202.1" x2="118.5" y2="203.5"/>
                    <line x1="124.0" y1="175.0" x2="116.0" y2="175.0"/><line x1="126.4" y1="147.9" x2="118.5" y2="146.5"/>
                    <line x1="133.4" y1="121.6" x2="125.9" y2="118.9"/><line x1="144.9" y1="97.0" x2="138.0" y2="93.0"/>
                    <line x1="160.5" y1="74.7" x2="154.4" y2="69.6"/><line x1="179.7" y1="55.5" x2="174.6" y2="49.4"/>
                    <line x1="202.0" y1="39.9" x2="198.0" y2="33.0"/><line x1="226.6" y1="28.4" x2="223.9" y2="20.9"/>
                    <line x1="252.9" y1="21.4" x2="251.5" y2="13.5"/><line x1="280.0" y1="19.0" x2="280.0" y2="11.0"/>
                    <line x1="307.1" y1="21.4" x2="308.5" y2="13.5"/><line x1="333.4" y1="28.4" x2="336.1" y2="20.9"/>
                    <line x1="358.0" y1="39.9" x2="362.0" y2="33.0"/><line x1="380.3" y1="55.5" x2="385.4" y2="49.4"/>
                    <line x1="399.5" y1="74.7" x2="405.6" y2="69.6"/><line x1="415.1" y1="97.0" x2="422.0" y2="93.0"/>
                    <line x1="426.6" y1="121.6" x2="434.1" y2="118.9"/><line x1="433.6" y1="147.9" x2="441.5" y2="146.5"/>
                  </g>
                  <g fill="#54d8ff" stroke="none" opacity=".88">
                    <circle cx="406.5" cy="216.1" r="2.8"/><circle cx="361.9" cy="279.8" r="2.6"/>
                    <circle cx="266.1" cy="307.3" r="2.6"/><circle cx="181.2" cy="264.0" r="2.8"/>
                    <circle cx="147.7" cy="188.9" r="2.6"/><circle cx="162.6" cy="112.6" r="2.8"/>
                    <circle cx="221.7" cy="55.5" r="2.6"/><circle cx="316.7" cy="47.2" r="2.6"/>
                    <circle cx="384.8" cy="93.1" r="2.8"/><circle cx="410.1" cy="147.3" r="2.6"/>
                  </g>
                </g>
                <g id="holo-putar-lawan" fill="none" stroke="#e4b34a">
                  <polygon points="335.9,40.1 353.5,101.5 414.9,119.1 384.0,175.0 414.9,230.9 353.5,248.5 335.9,309.9 280.0,279.0 224.1,309.9 206.5,248.5 145.1,230.9 176.0,175.0 145.1,119.1 206.5,101.5 224.1,40.1 280.0,71.0" stroke-width="1.15" opacity=".72"/>
                  <polygon points="280.0,51.0 367.7,87.3 404.0,175.0 367.7,262.7 280.0,299.0 192.3,262.7 156.0,175.0 192.3,87.3" stroke-width="1.05" opacity=".64"/>
                  <circle cx="280" cy="175" r="92" stroke-width="1.5" stroke-dasharray="22 12" opacity=".7"/>
                </g>
                <g fill="#ffe8aa" opacity=".82">
                  <path d="M280.0 3.0 l4 5 l-4 5 l-4 -5 Z"/>
                  <path d="M446.0 170.0 l4 5 l-4 5 l-4 -5 Z"/>
                  <path d="M280.0 337.0 l4 5 l-4 5 l-4 -5 Z"/>
                  <path d="M114.0 170.0 l4 5 l-4 5 l-4 -5 Z"/>
                </g>
              </g>
            </svg>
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
            <svg id="avatar-rays" viewBox="0 0 560 350" aria-hidden="true"></svg>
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
                <path d="M5 46 C5 22 22 5 46 5" fill="none" stroke="#ffd98a" stroke-width="1.6" opacity=".82"/>
                <path d="M12 46 C12 29 29 12 46 12" fill="none" stroke="#f5c451" stroke-width=".8" opacity=".52"/>
                <path d="M46 5 q11 0 11 9 q0 8-8 8 q-6 0-6-6" fill="none" stroke="#ffd98a" stroke-width="1.2" opacity=".78"/>
                <path d="M5 46 q0 11 9 11 q8 0 8-8 q0-6-6-6" fill="none" stroke="#ffd98a" stroke-width="1.2" opacity=".78"/>
                <path d="M17 17 l8 0 l-8 8 Z" fill="#f5c451" opacity=".7"/>
                <circle cx="46" cy="46" r="1.6" fill="#ffe9a8" opacity=".75"/>
              </g>
            </defs>
            <rect x="2" y="2" width="556" height="346" rx="16" fill="none" stroke="#f5c451" stroke-opacity=".22" stroke-width="1"/>
            <rect id="frame-beam-glow" x="2" y="2" width="556" height="346" rx="16" fill="none" stroke="#f5c451" stroke-width="4" stroke-linecap="round" pathLength="100" stroke-dasharray="12 88" opacity=".14"/>
            <rect id="frame-beam" x="2" y="2" width="556" height="346" rx="16" fill="none" stroke="#ffe9a8" stroke-width="1.6" stroke-linecap="round" pathLength="100" stroke-dasharray="12 88" opacity=".78"/>
            <use href="#sulur"/>
            <use href="#sulur" transform="translate(560 0) scale(-1 1)"/>
            <use href="#sulur" transform="translate(0 350) scale(1 -1)"/>
            <use href="#sulur" transform="translate(560 350) scale(-1 -1)"/>
          </svg>
          <div id="avatar-scrim"></div>
          <div id="mic-indicator" class="off"><span id="mic-pulse"></span><span id="mic-dot"></span><span id="mic-label">Mikrofon: OFF</span></div>
          <div id="avatar-subtitle"></div>
        </div>
        <button id="avatar-mode" type="button">AVATAR: PENUH</button>
      </div>

      <div class="kolom">
        <section class="panel-kotak" aria-label="Analisis suara">
          <h2 class="panel-judul">
            <svg viewBox="0 0 24 24" aria-hidden="true"><path d="M4 14v-4M8 18V6M12 21V3M16 17V7M20 14v-4"/></svg>
            ANALISIS SUARA
          </h2>
          <canvas id="waveform" width="560" height="220" role="img" aria-label="Gelombang suara mikrofon"></canvas>
          <div class="suara-meta" id="suara-meta">SIAGA • MIKROFON OFF</div>
        </section>
        <section class="panel-kotak tumbuh" aria-label="Aksi cepat">
          <h2 class="panel-judul">
            <svg viewBox="0 0 24 24" aria-hidden="true"><path d="M13 2L4 14h7l-1 8 9-12h-7z"/></svg>
            AKSI CEPAT
          </h2>
          <div class="aksi-grid">
            <button id="aksi-jadwal" type="button"><svg viewBox="0 0 24 24"><rect x="3" y="5" width="18" height="16" rx="2"/><path d="M3 10h18M8 3v4M16 3v4"/></svg>Jadwal</button>
            <button id="aksi-catatan" type="button"><svg viewBox="0 0 24 24"><rect x="5" y="3" width="14" height="18" rx="2"/><path d="M9 8h6M9 12h6M9 16h4"/></svg>Catatan</button>
            <button id="aksi-cari" type="button" title="Pencarian web; mode privasi membatasi egress"><svg viewBox="0 0 24 24"><circle cx="11" cy="11" r="7"/><path d="M20 20l-3.8-3.8"/></svg>Cari Info</button>
            <button id="aksi-terjemah" type="button"><svg viewBox="0 0 24 24"><path d="M4 5h9M8.5 3v2c0 4-2.5 7.5-5 9M6 8c1.5 3 4 5.5 7 7M13 21l4.5-10L22 21M14.8 17h5.4"/></svg>Terjemahan</button>
            <button id="aksi-kontrol" type="button"><svg viewBox="0 0 24 24"><path d="M5 7h9M18 7h1M5 12h3M12 12h7M5 17h11M20 17h-1"/><circle cx="16" cy="7" r="2"/><circle cx="10" cy="12" r="2"/><circle cx="18" cy="17" r="2"/></svg>Kontrol</button>
            <button id="aksi-pengaturan" type="button"><svg viewBox="0 0 24 24"><circle cx="12" cy="12" r="3.2"/><path d="M12 2.8v3M12 18.2v3M2.8 12h3M18.2 12h3M5.5 5.5l2.1 2.1M16.4 16.4l2.1 2.1M18.5 5.5l-2.1 2.1M7.6 16.4l-2.1 2.1"/></svg>Pengaturan</button>
          </div>
        </section>
      </div>
    </div>

    <section class="perintah-bar" aria-label="Bar perintah SEMAR">
      <input type="hidden" id="token">
      <input type="text" id="command" autocomplete="off" aria-label="Perintah untuk SEMAR" placeholder="Perintah untuk SEMAR...">
      <div class="row">
        <button id="send" type="button">Kirim</button>
        <button id="mic" type="button">Mulai Dengar</button>
        <button id="stop" type="button" class="danger">Berhenti Darurat</button>
        <button id="reset" type="button">Reset</button>
      </div>
      <p class="hint lebar-penuh" id="voice-status"></p>
    </section>

    <img class="gunungan-sudut kiri" src="/hud/gunungan-bunga.webp" alt="">
    <img class="gunungan-sudut kanan" src="/hud/gunungan-bunga.webp" alt="">
  </div>

  <div class="modal-latar" id="semar-modal" role="dialog" aria-modal="true" aria-labelledby="semar-modal-judul">
    <div class="modal-kotak">
      <h3 id="semar-modal-judul">Aksi Cepat</h3>
      <p id="semar-modal-ket"></p>
      <div class="modal-pilihan" id="semar-modal-pilihan"></div>
      <input type="text" class="modal-input" id="semar-modal-input" autocomplete="off">
      <div class="modal-aksi">
        <button type="button" id="semar-modal-batal">Batal</button>
        <button type="button" class="utama" id="semar-modal-ok">Jalankan</button>
      </div>
    </div>
  </div>

  <h2 class="pengaturan-judul" id="pengaturan-judul">PENGATURAN &amp; KONTROL LANJUTAN</h2>
  <section class="card" id="suara-card">
    <label for="goal">Tanya guru kepintaran (rencana langsung dijalankan)</label>
    <input type="text" id="goal" autocomplete="off"
      placeholder="Tujuan besar, contoh: rapikan folder unduhan">
    <div class="row">
      <button id="ask-otak" type="button">Tanya + jalankan</button>
      <button id="follow-repeat" type="button">Ulangi</button>
      <button id="follow-cancel" type="button">Batalkan</button>
      <button id="follow-last" type="button">Yang tadi</button>
    </div>
    <label>Suara &amp; mikrofon</label>
    <div class="row">
      <button id="ptt" type="button">Tahan untuk bicara</button>
      <button id="hush" type="button">Diam (hentikan suara SEMAR)</button>
      <button id="enroll" type="button">Daftarkan suara Bos</button>
      <button id="enroll-clear" type="button">Hapus sidik suara</button>
    </div>
    <label class="saklar"><input type="checkbox" id="speak-toggle" checked> Jawaban SEMAR dibacakan (TTS)</label>
    <label class="saklar"><input type="checkbox" id="wake-toggle"> Mode panggilan &quot;Semar&quot; saja (wake word)</label>
    <p class="hint">Suara SEMAR: robot pria wayang Semar (satu-satunya suara).</p>
    <p class="hint" id="voice-privacy">Mikrofon: mode cloud mengirim audio ke layanan pengenalan suara browser. Mode privasi nyala mematikan mikrofon cloud seketika.</p>
    <label>Tampilan avatar</label>
    <label for="av-sat">Saturasi <span id="av-sat-val">100%</span></label>
    <input type="range" id="av-sat" min="50" max="200" value="100">
    <label for="av-shadow">Bayangan <span id="av-shadow-val">100%</span></label>
    <input type="range" id="av-shadow" min="0" max="200" value="100">
    <label for="av-contrast">Kontras <span id="av-contrast-val">100%</span></label>
    <input type="range" id="av-contrast" min="50" max="200" value="100">
    <label>Status live dari server</label>
    <div class="status-grid">
      <p id="visual-state">Semar diam, siap mendengar.</p>
      <p id="privacy-status"></p>
      <p id="receipt-last"></p>
      <p id="memory-status"></p>
      <p id="token-usage"></p>
      <p id="wave-status"></p>
      <p id="wave-suggestion"></p>
      <p id="status-v098"></p>
      <p id="status-v099"></p>
    </div>
    <div class="row">
      <button id="cek-pembaruan" type="button">Cek Pembaruan</button>
      <button id="status-v098-tombol" type="button">Status Subsistem</button>
      <button id="status-v099-tombol" type="button">Status Subsistem</button>
      <button id="token-ekstensi-tombol" type="button">Token Ekstensi Chrome</button>
    </div>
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
      <option value="cloudflare">Cloudflare Workers AI</option>
      <option value="lokal">Lokal (Ollama, tanpa kunci)</option>
      <option value="kustom-openai">Kustom (OpenAI-compatible)</option>
      <option value="kustom-anthropic">Kustom (Anthropic-compatible)</option>
    </select>
    <input type="text" id="otak-base-url" autocomplete="off"
      placeholder="Base URL (khusus Kustom, contoh https://api.contoh.com/v1)">
    <input type="text" id="otak-account-id" autocomplete="off"
      placeholder="Account ID (khusus Cloudflare Workers AI)">
    <input type="password" id="otak-key" autocomplete="off"
      placeholder="Tempel API key (Lokal: kosongkan)">
    <select id="otak-model-gratis">
      <option value="">Model gratis bawaan (otomatis failover)</option>
    </select>
    <input type="text" id="otak-model" autocomplete="off"
      placeholder="Model (kosong = bawaan gratis; atau ketik manual)">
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
    <label for="companion-alamat">Remote companion loopback saja (127.0.0.1:port, akses jauh via terowongan SSH)</label>
    <input type="text" id="companion-alamat" autocomplete="off"
      placeholder="127.0.0.1:8765">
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
  dummy.value = (id === 'av-sat' || id === 'av-contrast' || id === 'av-shadow') ? '100' : '';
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
// Caption di bawah avatar: redaksi langkah + waktu kerja yang
// sedang berjalan wajib tampil terbaca selama pekerjaan jalan,
// bukan disembunyikan sesudah pengakuan awal. Sensor hanya
// menutupi nilai rahasia (token/API key/kata sandi); kata
// langkah, fase, dan angka detik tidak pernah ikut terhapus.
var avatarCaptionText = '';
var avatarCaptionUntil = 0;
var avatarStepText = '';
var avatarAckText = '';
var avatarWorkStartedAt = 0;
// Nilai aman yang tidak boleh ikut tertutup sensor hanya
// karena menempel pada label seperti "kunci:" — rumus kimia
// (H2O), waktu (01.02), angka, dan kata waktu/langkah/detik
// adalah isi jawaban biasa, bukan rahasia.
function nilaiAmanCaption(nilai) {{
  var v = String(nilai || '').replace(/[.,;:!?)]+$/, '');
  return /^(H2O|CO2|O2|H2|N2|NaCl|HCl|KOH|NaOH|\d{{1,2}}[.:]\d{{2}}(:\d{{2}})?|\d+([.,]\d+)?|detik|menit|jam|waktu|langkah|hari|persen|UTC[+-]\d{{1,2}}(:\d{{2}})?)$/i.test(v);
}}
function sensorRahasiaCaption(text) {{
  return String(text || '')
    .replace(/\bBearer\s+\S+/gi, 'Bearer [rahasia]')
    .replace(/\bsk-[A-Za-z0-9_-]{{8,}}/g, '[rahasia]')
    .replace(/\b(api[_ -]?key|token|password|kata sandi|secret|kunci)\s*[:=]\s*(\S+)/gi,
      function (cocok, label, nilai) {{
        return nilaiAmanCaption(nilai) ? cocok : label + '=[rahasia]';
      }})
    .replace(/\b[A-Za-z0-9_-]{{40,}}\b/g, '[rahasia]');
}}
// Reset indikator bekerja: dipanggil saat jawaban selesai,
// gagal, timeout/abort, dan berhenti darurat. Baris status
// "SEMAR bekerja… N detik" dan caption pengakuan/kerja tidak
// boleh menggantung sesudah pekerjaan berakhir; caption
// langkah akhir yang bukan teks bekerja tetap tampil sesaat.
function resetIndikatorBekerja() {{
  avatarWorkStartedAt = 0;
  avatarStepText = '';
  avatarAckText = '';
  var vs = document.getElementById('voice-status');
  if (vs && /bekerja|menunggu|dikerjakan|kerjakan|diterima|menyusun rencana/.test(vs.textContent)) {{
    vs.textContent = '';
  }}
  if (/bekerja|menunggu|kerjakan|diterima|menyusun rencana/.test(avatarCaptionText)) {{
    avatarCaptionText = '';
    avatarCaptionUntil = 0;
    var sub = document.getElementById('avatar-subtitle');
    var sedangBicara = (typeof speaking !== 'undefined' && speaking) ||
      performance.now() < avatarFallbackUntil;
    if (sub && !sedangBicara) {{
      sub.textContent = '';
      sub.classList.remove('tampil');
    }}
  }} else if (avatarCaptionText) {{
    avatarCaptionUntil = performance.now() + 6000;
  }}
  avatarWake();
}}
function setAvatarCaption(text, holdMs) {{
  avatarCaptionText = sensorRahasiaCaption(text);
  avatarCaptionUntil = holdMs ? performance.now() + holdMs : 0;
  var sub = document.getElementById('avatar-subtitle');
  // Saat bicara, frame avatar yang menulis subtitle ucapan;
  // caption langkah/waktu kembali tampil sesudahnya.
  var sedangBicara = (typeof speaking !== 'undefined' && speaking) ||
    performance.now() < avatarFallbackUntil;
  if (sub && avatarCaptionText && !sedangBicara) {{
    sub.textContent = avatarCaptionText;
    sub.classList.add('tampil');
  }}
  avatarWake();
}}
function refreshAvatarWorkCaption() {{
  if (!avatarWorkStartedAt) return 0;
  var secs = Math.max(0, Math.round((Date.now() - avatarWorkStartedAt) / 1000));
  var head = avatarStepText || avatarAckText || 'SEMAR bekerja…';
  setAvatarCaption(head + ' · ' + secs + ' detik' +
    (secs >= 10 ? ' · masih menunggu (batas server 85 detik)' : ''));
  return secs;
}}
var micLocked = false;
function cancelDelayed() {{
  if (sendTimer !== null) {{ clearTimeout(sendTimer); sendTimer = null; return true; }}
  return false;
}}

if (location.hash.indexOf('#token=') === 0) {{
  try {{ tokenInput.value = decodeURIComponent(location.hash.slice(7)); }} catch (e) {{}}
  history.replaceState(null, '', location.pathname);
}}

var riwayatTerakhir = '';
function catatRiwayat(siapa, teks) {{
  teks = String(teks || '').trim();
  if (!teks) return;
  var kunci = siapa + '|' + teks;
  if (kunci === riwayatTerakhir) return;
  riwayatTerakhir = kunci;
  var wadah = document.getElementById('riwayat');
  if (!wadah) return;
  var kosong = wadah.querySelector('.kosong');
  if (kosong) kosong.remove();
  var blok = document.createElement('div'); blok.className = 'entri' + (siapa === 'Bos' ? ' user' : '');
  var nama = document.createElement('div'); nama.className = 'siapa';
  nama.textContent = siapa + ':';
  var isi = document.createElement('div'); isi.className = 'isi';
  isi.textContent = teks;
  blok.appendChild(nama); blok.appendChild(isi);
  wadah.appendChild(blok);
  while (wadah.children.length > 30) wadah.removeChild(wadah.firstChild);
  wadah.scrollTop = wadah.scrollHeight;
}}
function show(text) {{ output.textContent = text; catatRiwayat('SEMAR', text); }}

function ackStatus(text) {{
  show(text);
  var vs = document.getElementById('voice-status');
  if (vs) vs.textContent = text;
  avatarAckText = text;
  if (avatarWorkStartedAt) refreshAvatarWorkCaption();
  else setAvatarCaption(text, 6000);
}}
var activeControllers = [];
function abortInFlight() {{
  while (activeControllers.length) {{
    var c = activeControllers.pop();
    c._manualAbort = true;
    try {{ c.abort(); }} catch (e) {{}}
  }}
}}
function post(path, payload) {{
  var epoch = stopEpoch;
  var thinking = (path === '/command' || path === '/mandor' || path === '/pilot/mulai');
  if (thinking) {{ thinkCount++; avatarWake(); }}
  var startedAt = Date.now();
  var settled = false;
  var controller = (typeof AbortController !== 'undefined') ? new AbortController() : null;
  if (controller && path !== '/stop') activeControllers.push(controller);
  // Batas keras panel selaras deadline server: rencana guru kepintaran
  // maks 25 detik + eksekusi loop maks 60 detik = 85 detik.
  // Panel menunggu sampai 100 detik supaya tidak mengaku
  // membatalkan padahal server masih menjalankan tugasnya.
  var limitMs = thinking ? 100000 : 20000;
  var abortTimer = controller ? setTimeout(function () {{ controller.abort(); }}, limitMs) : null;
  var ackTimer = null;
  var tickTimer = null;
  if (thinking) {{
    if (!avatarWorkStartedAt) avatarWorkStartedAt = startedAt;
    // Pengakuan seketika berupa status+subtitle; suara menyusul
    // bila pekerjaan melewati 700 ms (perintah lokal cepat tidak
    // jadi bicara dua kali).
    ackStatus(path === '/mandor'
      ? 'Siap, Bos. guru kepintaran menyusun rencana…'
      : 'Siap, Bos. Perintah diterima, saya kerjakan…');
    ackTimer = setTimeout(function () {{
      if (!settled && !window.__responCepat && typeof speakAloud === 'function') {{
        speakAloud('Siap, Bos, saya kerjakan.');
      }}
    }}, 700);
    var tickCaption = function () {{
      if (settled) return;
      // Waktu berjalan tampil di caption avatar juga, bukan
      // hanya di baris status suara.
      var secs = refreshAvatarWorkCaption();
      var vs = document.getElementById('voice-status');
      if (vs) vs.textContent = secs < 10
        ? 'SEMAR bekerja… ' + secs + ' detik'
        : 'guru kepintaran lambat, masih menunggu… ' + secs + ' detik (batas server 85 detik; jangan ulangi perintah yang sama, tugas dobel ditolak server)';
    }};
    tickCaption();
    tickTimer = setInterval(tickCaption, 1000);
  }}
  var doneThinking = function () {{
    // Idempoten: selesai, gagal, dan timeout/abort semuanya
    // lewat sini tepat sekali; panggilan kedua tidak boleh
    // mengurangi thinkCount pekerjaan lain.
    if (settled) return;
    settled = true;
    if (controller) {{
      var idx = activeControllers.indexOf(controller);
      if (idx !== -1) activeControllers.splice(idx, 1);
    }}
    if (abortTimer !== null) clearTimeout(abortTimer);
    if (ackTimer !== null) clearTimeout(ackTimer);
    if (tickTimer !== null) clearInterval(tickTimer);
    if (thinking) {{
      thinkCount = Math.max(0, thinkCount - 1);
      if (!thinkCount) resetIndikatorBekerja();
      avatarWake();
    }}
  }};
  var janjiFetch;
  try {{
    janjiFetch = fetch(path, {{
      method: 'POST',
      headers: {{
        'Content-Type': 'application/json',
        'X-Semar-Token': tokenInput.value.trim()
      }},
      body: JSON.stringify(payload),
      signal: controller ? controller.signal : undefined
    }});
  }} catch (errFetch) {{
    doneThinking();
    return Promise.reject(errFetch);
  }}
  return janjiFetch.then(function (res) {{
    return res.json().catch(function () {{ return {{}}; }}).then(function (data) {{
      data = data || {{}};
      if (!res.ok && !data.message && !data.error) data.error = 'HTTP ' + res.status;
      return data;
    }});
  }}).then(function (data) {{
    doneThinking();
    data._epoch = epoch;
    return data;
  }}, function (err) {{
    doneThinking();
    if (err && err.name === 'AbortError' &&
        ((controller && controller._manualAbort) || epoch !== stopEpoch)) {{
      var diam = new Error('Dibatalkan oleh Berhenti Darurat.');
      diam._diam = true; diam._epoch = epoch;
      throw diam;
    }}
    if (err && err.name === 'AbortError') {{
      throw new Error('SEMAR belum menjawab dalam 100 detik. Tugasnya mungkin masih berjalan di server, jadi jangan ulangi perintah yang sama dulu; server menolak tugas dobel yang sama. Tunggu sebentar lalu tanya statusnya, Bos.');
    }}
    throw err;
  }});
}}


// Panel upgrade kepintaran: pilih penyedia, tempel kunci sekali, tes, simpan.
// Kunci tidak pernah diminta balik dari server.
var otakDefaults = {{ nvidia: 'meta/llama-3.3-70b-instruct', gemini: 'gemini-3.5-flash-lite', openai: 'gpt-4o-mini (berbayar)', claude: 'claude-3-5-sonnet-latest (berbayar)', openrouter: 'openrouter/free', groq: 'openai/gpt-oss-120b', cerebras: 'gpt-oss-120b (trial)', together: 'meta-llama/Llama-3.3-70B-Instruct-Turbo (berbayar)', deepseek: 'deepseek-chat (berbayar)', mistral: 'mistral-small-latest', xai: 'grok-4 (berbayar)', cloudflare: '@cf/meta/llama-3.3-70b-instruct-fp8-fast', lokal: 'llama3.2', 'kustom-openai': 'nama model dari penyedia', 'kustom-anthropic': 'nama model dari penyedia' }};
var otakFreeModels = {{ nvidia: ['meta/llama-3.3-70b-instruct','meta/llama-3.1-8b-instruct','nvidia/llama-3.1-nemotron-70b-instruct'], gemini: ['gemini-3.5-flash-lite'], openai: [], claude: [], openrouter: ['openrouter/free'], groq: ['openai/gpt-oss-120b','openai/gpt-oss-20b'], cerebras: ['gpt-oss-120b'], together: [], deepseek: [], mistral: ['mistral-small-latest'], xai: [], cloudflare: ['@cf/meta/llama-3.3-70b-instruct-fp8-fast','@cf/meta/llama-3.1-8b-instruct'], lokal: ['llama3.2','qwen2.5:3b','llama3.2:1b'], 'kustom-openai': [], 'kustom-anthropic': [] }};
// Base URL preset tampil apa adanya di panel (Gemini:
// generativelanguage.googleapis.com/v1beta/openai) dan
// terkunci, karena panggilan preset memang ke sana; hanya
// Kustom yang base URL-nya diisi Bos. Peta ini disegarkan
// dari respons status server (providers[].base_url) supaya
// tidak basi terhadap otak.rs.
var otakPresetBaseUrls = {{ nvidia: 'https://integrate.api.nvidia.com/v1', gemini: 'https://generativelanguage.googleapis.com/v1beta/openai', openai: 'https://api.openai.com/v1', claude: 'https://api.anthropic.com/v1', openrouter: 'https://openrouter.ai/api/v1', groq: 'https://api.groq.com/openai/v1', cerebras: 'https://api.cerebras.ai/v1', together: 'https://api.together.xyz/v1', deepseek: 'https://api.deepseek.com/v1', mistral: 'https://api.mistral.ai/v1', xai: 'https://api.x.ai/v1', cloudflare: '', lokal: 'http://127.0.0.1:11434/v1', 'kustom-openai': '', 'kustom-anthropic': '' }};
var otakBaseUrlKustom = '';
function otakTampilBaseUrl(provider, tersimpan) {{
  var el = document.getElementById('otak-base-url');
  if (!el) return;
  var nilaiPreset = Object.keys(otakPresetBaseUrls).some(function (id) {{
    return otakPresetBaseUrls[id] && otakPresetBaseUrls[id] === el.value;
  }});
  if (provider.indexOf('kustom') === 0) {{
    el.readOnly = false;
    if (typeof tersimpan === 'string') {{
      el.value = tersimpan;
      otakBaseUrlKustom = tersimpan;
    }} else if (nilaiPreset) {{
      // Base URL preset penyedia sebelumnya tidak boleh
      // ikut terkirim sebagai base URL kustom.
      el.value = otakBaseUrlKustom;
    }}
    el.placeholder = 'Base URL wajib, contoh https://api.contoh.com/v1';
  }} else {{
    if (!el.readOnly && el.value && !nilaiPreset) otakBaseUrlKustom = el.value;
    el.readOnly = true;
    el.value = otakPresetBaseUrls[provider] || '';
    el.placeholder = el.value || 'Base URL preset (hanya Kustom yang diisi sendiri)';
  }}
}}
function otakIsiModelGratis(provider) {{
  var sel = document.getElementById('otak-model-gratis');
  if (!sel) return;
  sel.innerHTML = '';
  var daftar = (otakFreeModels[provider] || []).slice();
  // Dropdown Gemini wajib selalu memuat pengganti yang
  // masih tersedia, walau daftar dari respons status basi/
  // kosong; model usang gemini-2.5-* tidak pernah ditawarkan.
  if (provider === 'gemini') {{
    daftar = daftar.filter(function (m) {{ return !/^gemini-2\.5-/i.test(m); }});
    if (daftar.indexOf('gemini-3.5-flash-lite') === -1) {{
      daftar.unshift('gemini-3.5-flash-lite');
    }}
  }}
  var awal = document.createElement('option');
  awal.value = '';
  awal.textContent = daftar.length
    ? 'Model gratis bawaan (otomatis failover: ' + daftar.join(' -> ') + ')'
    : 'Penyedia ini tidak punya model gratis permanen';
  sel.appendChild(awal);
  daftar.forEach(function (model) {{
    var opt = document.createElement('option');
    opt.value = model;
    opt.textContent = 'Gratis: ' + model;
    sel.appendChild(opt);
  }});
}}
function otakShow(text) {{
  var el = document.getElementById('otak-status');
  if (el) el.textContent = text;
}}
function otakPayload() {{
  var model = document.getElementById('otak-model').value;
  return {{
    provider: document.getElementById('otak-provider').value,
    key: document.getElementById('otak-key').value,
    model: model,
    // Otomatis hanya bila combobox memang di posisi
    // otomatis DAN textbox kosong; textbox terisi adalah
    // model eksplisit yang wajib dihormati semua jalur.
    model_otomatis: !model.trim() &&
      !document.getElementById('otak-model-gratis').value,
    base_url: document.getElementById('otak-base-url').value,
    account_id: document.getElementById('otak-account-id').value
  }};
}}
var otakTersimpan = {{ provider: '', model: '' }};
function otakCall(path, payload, busyText) {{
  if (busyText) otakShow(busyText);
  return post(path, payload).then(function (data) {{
    if (data.message) otakShow(data.message);
    if (data.providers) {{
      data.providers.forEach(function (p) {{
        if (!p.id) return;
        otakPresetBaseUrls[p.id] = p.base_url || '';
        if (p.free_models) otakFreeModels[p.id] = p.free_models;
      }});
    }}
    if (data.model_tersimpan) {{
      otakTersimpan = {{ provider: data.provider || otakTersimpan.provider,
        model: data.model_tersimpan }};
    }}
    if (data.provider) {{
      var selGratis = document.getElementById('otak-model-gratis');
      var pilihanSebelumnya = selGratis ? selGratis.value : '';
      document.getElementById('otak-provider').value = data.provider;
      otakIsiModelGratis(data.provider);
      document.getElementById('otak-key').placeholder = data.is_local
        ? 'Tanpa API key (Ollama di komputer ini)'
        : 'Tempel API key (Lokal: kosongkan)';
      otakTampilBaseUrl(data.provider, data.base_url || '');
      if (data.account_id) document.getElementById('otak-account-id').value = data.account_id;
      // Textbox wajib tetap terisi model yang benar-benar
      // tersimpan (status/simpan) atau yang dites (tes),
      // bukan kosong dengan placeholder saja; model usang
      // gemini-2.5-* apa pun diganti nama efektif server.
      var modelTampil = (path === '/otak/tes')
        ? data.model
        : (data.model_tersimpan || data.model);
      if (modelTampil) {{
        var modelEl = document.getElementById('otak-model');
        modelEl.placeholder = modelTampil;
        modelEl.value = modelTampil;
      }}
      // Combobox sinkron: status/simpan menunjuk model
      // tersimpan bila ada di daftar gratis (failover yang
      // dipakai tidak mengubah pilihan tersimpan); tes
      // mempertahankan pilihan Bos apa adanya.
      if (selGratis) {{
        var target = (path === '/otak/tes')
          ? pilihanSebelumnya
          : (data.model_tersimpan || '');
        selGratis.value = Array.prototype.some.call(selGratis.options, function (o) {{
          return o.value === target;
        }}) ? target : '';
      }}
    }} else if (path === '/otak/hapus') {{
      document.getElementById('otak-model').value = '';
      var selHapus = document.getElementById('otak-model-gratis');
      if (selHapus) selHapus.value = '';
    }}
    return data;
  }}).catch(function (err) {{ otakShow('Gagal menghubungi SEMAR: ' + err); }});
}}
document.getElementById('otak-provider').addEventListener('change', function () {{
  var provider = document.getElementById('otak-provider').value;
  // Kembali ke penyedia tersimpan: textbox + combobox
  // kembali ke model tersimpan, bukan kosong/otomatis.
  var kembaliTersimpan = provider === otakTersimpan.provider && otakTersimpan.model;
  document.getElementById('otak-model').value = kembaliTersimpan ? otakTersimpan.model : '';
  otakIsiModelGratis(provider);
  if (kembaliTersimpan) {{
    var selKembali = document.getElementById('otak-model-gratis');
    selKembali.value = Array.prototype.some.call(selKembali.options, function (o) {{
      return o.value === otakTersimpan.model;
    }}) ? otakTersimpan.model : '';
  }}
  document.getElementById('otak-model').placeholder = otakDefaults[provider] || 'model bawaan';
  document.getElementById('otak-key').placeholder = provider === 'lokal'
    ? 'Tanpa API key (Ollama di komputer ini)'
    : 'Tempel API key (Lokal: kosongkan)';
  otakTampilBaseUrl(provider);
  document.getElementById('otak-account-id').placeholder =
    provider === 'cloudflare'
      ? 'Account ID Cloudflare wajib (dashboard Cloudflare, Workers & Pages)'
      : 'Account ID (khusus Cloudflare Workers AI)';
}});
document.getElementById('otak-model-gratis').addEventListener('change', function () {{
  document.getElementById('otak-model').value =
    document.getElementById('otak-model-gratis').value;
}});
otakIsiModelGratis(document.getElementById('otak-provider').value);
otakTampilBaseUrl(document.getElementById('otak-provider').value);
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
// Wiring v0.9.8: tombol Cek Pembaruan + status subsistem,
// lewat post() bertoken sesi yang sama dengan rute lain.
function tampilV098(teks) {{
  var el = document.getElementById('status-v098');
  if (el) el.textContent = teks;
}}
document.getElementById('cek-pembaruan').addEventListener('click', function () {{
  tampilV098('Mengecek kesiapan pembaruan…');
  post('/perbarui/lepas', {{}}).then(function (d) {{
    if (d && d.ok) {{
      tampilV098('SEMAR v' + d.versi_saat_ini + ' (' + d.saluran + ') · verifikasi SHA-256 ' +
        (d.verifikasi_sha256 ? 'aktif' : 'nonaktif') + '. ' + (d.catatan || ''));
    }} else {{
      tampilV098('Cek pembaruan gagal: ' + ((d && d.error) || 'respons tidak dikenal'));
    }}
  }}).catch(function (err) {{ tampilV098('Cek pembaruan gagal: ' + err); }});
}});
document.getElementById('status-v098-tombol').addEventListener('click', function () {{
  tampilV098('Membaca status subsistem…');
  post('/v098/status', {{}}).then(function (d) {{
    if (d && d.ok) {{
      tampilV098('Subsistem v' + d.versi + ' · RAM ' + d.ram_mb + ' MB · pekerja swarm ' +
        d.pekerja_swarm + ' · shadow ' + (d.shadow_aktif ? 'aktif' : 'siaga') +
        ' · overlay ' + (d.overlay_aktif ? 'aktif' : 'siaga') + '.');
    }} else {{
      tampilV098('Status subsistem gagal: ' + ((d && d.error) || 'respons tidak dikenal'));
    }}
  }}).catch(function (err) {{ tampilV098('Status subsistem gagal: ' + err); }});
}});
document.getElementById('token-ekstensi-tombol').addEventListener('click', function () {{
  post('/ext/token', {{}}).then(function (d) {{
    if (d && d.ok) {{
      tampilV098('Ekstensi Chrome: isi port ' + d.port + ' dan token ekstensi ' + d.token_ekstensi + ' di halaman opsi ekstensi (bukan token panel).');
    }} else {{
      tampilV098('Token ekstensi gagal dibaca.');
    }}
  }}).catch(function (err) {{ tampilV098('Token ekstensi gagal: ' + err); }});
}});
function tampilV099(teks) {{
  var el = document.getElementById('status-v099');
  if (el) el.textContent = teks;
}}
document.getElementById('status-v099-tombol').addEventListener('click', function () {{
  tampilV099('Membaca status subsistem…');
  post('/v099/status', {{}}).then(function (d) {{
    if (d && d.ok) {{
      tampilV099('Subsistem v' + d.versi + ' · mic ' +
        (d.mic_handle_terbuka ? 'terbuka' : 'tertutup') +
        ' · memori ' + d.jumlah_memori + ' · rutinitas ' + d.jumlah_rutinitas +
        ' · skill ' + d.jumlah_skill + '. ' + (d.catatan_state || ''));
    }} else {{
      tampilV099('Status subsistem gagal: ' + ((d && d.error) || 'respons tidak dikenal'));
    }}
  }}).catch(function (err) {{ tampilV099('Status subsistem gagal: ' + err); }});
}});
function ringkasDaftar(data) {{
  if (!data) return '';
  if (data.message) return data.message;
  if (data.error) return 'Galat: ' + data.error;
  var kunci = ['skills', 'watchers', 'manifest', 'persiapan'];
  for (var i = 0; i < kunci.length; i++) {{
    var daftar = data[kunci[i]];
    if (Array.isArray(daftar)) {{
      if (!daftar.length) return 'Daftar ' + kunci[i] + ': kosong.';
      return 'Daftar ' + kunci[i] + ' (' + daftar.length + '):\n' + daftar.map(function (item) {{
        return typeof item === 'string' ? '- ' + item
          : '- ' + (item.nama || item.judul || item.id || JSON.stringify(item));
      }}).join('\n');
    }}
  }}
  return data.ok ? 'Selesai, Bos.' : 'Tidak ada rincian dari server.';
}}
function fase4Call(path, payload) {{
  var statusEl = document.getElementById('fase4-status');
  return post(path, payload).then(function (data) {{
    statusEl.textContent = ringkasDaftar(data);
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
    statusEl.textContent = ringkasDaftar(data);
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
  if (err && (err._diam || (err._epoch !== undefined && err._epoch !== stopEpoch))) return;
  var text = 'Maaf, Bos. ' + err;
  ackStatus(text);
  if (typeof speakAloud === 'function') speakAloud(text);
}}
// Status panel real-time lewat SSE (EventSource /events):
// notifikasi timer/alarm/pengingat, panel loop, privasi, dan
// status pilot tiba sebagai event, tanpa polling interval.
// Tiket sekali pakai diambil lewat POST bertoken supaya token
// sesi tidak masuk URL. Bila SSE gagal/putus, polling /poll
// 3 detik menjadi cadangan sampai SSE tersambung lagi. Teks
// masuk lewat textContent saja.
function terimaStatusPanel(data) {{
  renderLoopPanel(data);
  if (data && data.pilot && typeof window.__semarPilStatus === 'function') {{
    window.__semarPilStatus(data.pilot);
  }}
  if (data && data.notifications && data.notifications.length) {{
    show(data.notifications.join('\n'));
    speakAloud('Pengingat jatuh tempo, Bos. ' + data.notifications.join('. '));
  }}
}}
function pollPanel() {{
  if (!tokenInput.value.trim()) return;
  post('/poll', {{}}).then(terimaStatusPanel).catch(function () {{}});
}}
var pollCadanganTimer = null;
function mulaiPollingCadangan() {{
  if (pollCadanganTimer) return;
  pollPanel();
  pollCadanganTimer = setInterval(pollPanel, 3000);
}}
function hentikanPollingCadangan() {{
  if (pollCadanganTimer) {{
    clearInterval(pollCadanganTimer);
    pollCadanganTimer = null;
  }}
}}
var sseSumber = null;
var sseSambungUlangTimer = null;
function jadwalkanSambungUlangSse() {{
  if (sseSambungUlangTimer) return;
  sseSambungUlangTimer = setTimeout(function () {{
    sseSambungUlangTimer = null;
    mulaiSse();
  }}, 5000);
}}
function mulaiSse() {{
  if (!tokenInput.value.trim() || typeof EventSource === 'undefined') {{
    mulaiPollingCadangan();
    jadwalkanSambungUlangSse();
    return;
  }}
  post('/events/ticket', {{}}).then(function (data) {{
    if (!data || !data.ticket) throw new Error('tiket events kosong');
    if (sseSumber) sseSumber.close();
    sseSumber = new EventSource('/events?ticket=' + encodeURIComponent(data.ticket));
    sseSumber.addEventListener('panel', function (ev) {{
      hentikanPollingCadangan();
      try {{ terimaStatusPanel(JSON.parse(ev.data)); }} catch (e) {{}}
    }});
    sseSumber.onerror = function () {{
      if (sseSumber) sseSumber.close();
      sseSumber = null;
      mulaiPollingCadangan();
      jadwalkanSambungUlangSse();
    }};
  }}).catch(function () {{
    mulaiPollingCadangan();
    jadwalkanSambungUlangSse();
  }});
}}
// Poll pertama langsung saat HUD dibuka supaya panel otoritatif
// (termasuk keadaan privasi) tiba sebelum Bos menekan mikrofon,
// lalu SSE mengambil alih.
pollPanel();
mulaiSse();

document.getElementById('send').addEventListener('click', function () {{
  cancelDelayed();
  catatRiwayat('Bos', commandInput.value);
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
  // Status live server wajib terlihat, bukan hanya diterima:
  // privasi, receipt, memori, token, gelombang.
  if (data.privacy && typeof data.privacy.on === 'boolean') {{
    privacyStatusEl.textContent = data.privacy.on
      ? 'Mode privasi lokal: NYALA (egress dibatasi).'
      : 'Mode privasi lokal: mati.';
  }}
  if (typeof data.receipt === 'string') {{
    receiptEl.textContent = data.receipt ? 'Receipt: ' + data.receipt : '';
  }}
  if (typeof data.memory === 'string') memoryStatusEl.textContent = data.memory;
  if (typeof data.token_usage === 'string') {{
    var tu = document.getElementById('token-usage');
    if (tu) tu.textContent = data.token_usage;
  }}
  renderWavePanel(data);
  if (!el || !data.loop_status) return;
  var ls = data.loop_status;
  var parts = [];
  if (ls.step_total) parts.push('Langkah ' + ls.step_current + '/' + ls.step_total);
  if (ls.fase) parts.push('Fase: ' + ls.fase);
  if (ls.status && ls.status !== 'belum_ada') parts.push(ls.status);
  if (ls.verification && ls.verification !== 'belum_dijalankan') parts.push('verifikasi: ' + ls.verification);
  // Satu baris meter jujur tugas ini.
  if (ls.jalur) {{
    var meter = 'Jalur: ' + ls.jalur;
    if (ls.provider) meter += ' · ' + ls.provider;
    if (ls.model_dipakai) meter += ' · ' + ls.model_dipakai;
    if (ls.replans) meter += ' · replan ' + ls.replans;
    if (ls.mulai_unix_ms) meter += ' · mulai ' + new Date(ls.mulai_unix_ms).toLocaleTimeString();
    parts.push(meter);
  }}
  if (ls.stop_reason) parts.push(ls.stop_reason);
  if (data.receipt) parts.push(data.receipt);
  el.textContent = parts.join(' · ');
  // Redaksi langkah yang sama wajib tampil di caption avatar,
  // digabung waktu berjalan oleh refreshAvatarWorkCaption.
  // Alasan berhenti/receipt tidak masuk caption (bisa panjang);
  // langkah/fase/status/verifikasi saja, tetap lewat sensor.
  var stepParts = [];
  if (ls.step_total) stepParts.push('Langkah ' + ls.step_current + '/' + ls.step_total);
  if (ls.fase) stepParts.push('Fase: ' + ls.fase);
  if (ls.status && ls.status !== 'belum_ada') stepParts.push(ls.status);
  if (ls.verification && ls.verification !== 'belum_dijalankan') {{
    stepParts.push('verifikasi: ' + ls.verification);
  }}
  var stepText = sensorRahasiaCaption(stepParts.join(' · '));
  if (stepText && stepText !== avatarStepText) {{
    avatarStepText = stepText;
    if (avatarWorkStartedAt) refreshAvatarWorkCaption();
    else setAvatarCaption(stepText, 6000);
  }} else if (stepText && avatarWorkStartedAt) {{
    refreshAvatarWorkCaption();
  }}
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
  }}).then(function (res) {{
    return res.json().catch(function () {{ return {{}}; }}).then(function (data) {{
      data = data || {{}};
      if (!res.ok && !data.message && !data.error) data.error = 'HTTP ' + res.status;
      return data;
    }});
  }}).then(function (data) {{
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
  resetIndikatorBekerja();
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
  abortInFlight();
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
  var pilSistem = document.getElementById('pil-sistem');
  var pilSistemTeks = document.getElementById('pil-sistem-teks');
  if (pilSistem && pilSistemTeks) {{
    pilSistem.classList.toggle('mati', state === 'berhenti');
    pilSistemTeks.textContent = state === 'berhenti' ? 'SISTEM: BERHENTI' : 'SISTEM: AKTIF';
  }}
}}
var hushBtn = mustEl('hush');
var speakToggle = mustEl('speak-toggle');
// Suara normal dihapus total: SEMAR hanya robot pria wayang.
function robotVoice() {{ return true; }}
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
try {{ window.localStorage.removeItem('semar.voice.cloud'); cloudConfirmed = window.localStorage.getItem('semar.voice.cloud.v2') === '1'; }} catch (e) {{}}
function syncMicButton() {{
  // Tombol mengaku ON hanya sesudah onaudiostart benar-benar
  // mengonfirmasi audio masuk (micConfirmed), bukan saat
  // start() baru dipanggil.
  var on = listening && micConfirmed;
  micBtn.classList.toggle('listening', on);
  micBtn.textContent = on ? 'Berhenti Dengar'
    : listening ? 'Mikrofon menyala… — matikan'
    : 'Mulai Dengar';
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

// SEMAR adalah pria wayang: profil robot WAJIB suara pria.
// Suara Indonesia pertama di Windows/Chrome umumnya perempuan
// (Microsoft Gadis / Google Bahasa Indonesia) dan pitch sering
// diabaikan suara jarak jauh, jadi dulu SEMAR terdengar cewek.
// Skor: bahasa Indonesia paling berat (pelafalan benar), lalu
// pria diutamakan dan perempuan dihindari pada profil robot,
// suara lokal diutamakan karena pitch-nya benar-benar diterapkan
// mesin SAPI, bukan diabaikan seperti sebagian suara online.
var SUARA_PRIA = ['andika', 'ardi', 'male', 'pria', 'laki-laki',
  'david', 'daniel', 'james', 'ryan', 'christopher', 'eric',
  'guy', 'brian', 'roger', 'steffan', 'yunxi', 'yunjian'];
var SUARA_WANITA = ['gadis', 'siti', 'female', 'wanita',
  'perempuan', 'zira', 'aria', 'jenny', 'michelle', 'ana',
  'sari', 'damayanti', 'kartika', 'putri', 'dewi', 'google bahasa indonesia'];
function skorSuaraSemar(v) {{
  var nama = String(v.name || '').toLowerCase();
  var skor = 0;
  if (v.lang && v.lang.toLowerCase().indexOf('id') === 0) skor += 120;
  if (v.localService) skor += 30;
  if (v.default) skor += 5;
  {{
    for (var i = 0; i < SUARA_PRIA.length; i++) {{
      if (nama.indexOf(SUARA_PRIA[i]) >= 0) {{ skor += 50; break; }}
    }}
    for (var j = 0; j < SUARA_WANITA.length; j++) {{
      if (nama.indexOf(SUARA_WANITA[j]) >= 0) {{ skor -= 50; break; }}
    }}
  }}
  return skor;
}}
function suaraWanita(v) {{
  var nama = String(v.name || '').toLowerCase();
  for (var i = 0; i < SUARA_WANITA.length; i++) {{
    if (nama.indexOf(SUARA_WANITA[i]) >= 0) return true;
  }}
  return false;
}}
function pickIndonesianVoice() {{
  if (!('speechSynthesis' in window)) return null;
  var voices = window.speechSynthesis.getVoices();
  // Saring keras suara wanita (Gadis/Google Bahasa Indonesia/
  // female/wanita/perempuan dan sejenisnya): SEMAR robot pria
  // wayang tidak pernah bersuara wanita, walau itu satu-satunya
  // suara Indonesia di mesin ini. Bila tidak ada suara lain,
  // hasilnya null dan speakAloud jatuh ke subtitle + status
  // jujur, bukan memakai suara wanita.
  voices = voices.filter(function (v) {{ return !suaraWanita(v); }});
  // Mode privasi nyala: hanya suara lokal; suara jarak jauh
  // browser bisa mengirim teks ke layanan vendor.
  if (privacyOn) voices = voices.filter(function (v) {{ return v.localService; }});
  if (!voices.length) return null;
  var terbaik = voices[0];
  var skorTerbaik = skorSuaraSemar(terbaik);
  for (var i = 1; i < voices.length; i++) {{
    var skor = skorSuaraSemar(voices[i]);
    if (skor > skorTerbaik) {{ terbaik = voices[i]; skorTerbaik = skor; }}
  }}
  return terbaik;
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
  // Tanpa suara yang boleh dipakai (privasi nyala tanpa suara
  // lokal, atau hanya ada suara wanita): subtitle+mulut avatar
  // tetap jalan dan status jujur, bukan diam tanpa jejak dan
  // bukan suara wanita. Dicek sebelum cancel supaya ucapan lama
  // tidak ikut mati sia-sia.
  if (!voice) {{
    avatarFallbackText = text;
    avatarFallbackStart = performance.now();
    avatarFallbackUntil = avatarFallbackStart +
      Math.min(30000, text.length / 12 * 1000);
    avatarChunks = allChunks;
    avatarChunkAt = 0;
    avatarChunkStart = performance.now();
    ackStatus(text + (privacyOn
      ? ' (suara tidak bunyi: mode privasi nyala dan tidak ada suara lokal pria)'
      : ' (suara tidak bunyi: tidak ada suara pria; SEMAR tidak memakai suara wanita)'));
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
  servoBlip();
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
      var cps = 13.5 * 0.72;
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
    utter.rate = 0.72;
    utter.pitch = 0.1;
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
  var el = document.getElementById('tray-status');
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
  // Gerbang cloud di titik terakhir sebelum mikrofon dibuka:
  // jalur restart/wake yang melewati prepareVoice tidak boleh
  // memulai recognition cloud sebelum Bos mengklik konfirmasi.
  // Mode lokal selalu lolos gerbang ini.
  if (!localMode && !cloudConfirmed) {{
    voiceWanted = true;
    askCloud(function () {{ startListening(fromWake); }});
    return;
  }}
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
    // Mode dengar-terus/siaga (wakeMode atau micAlways) tidak
    // pernah dimatikan timer ini: mikrofon siaga mati sendiri
    // adalah cacat lapangan 31 Des 2026.
    if (!wakeMode && !micAlways) {{
      listenTimer = setTimeout(function () {{
        listenTimer = null;
        if (recognition === rec && listening && !wakeMode && !micAlways) {{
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
    try {{ window.localStorage.setItem('semar.voice.cloud.v2', '1'); }} catch (e) {{}}
    micBtn.onclick = null;
    voicePrivacy.textContent = 'Mode cloud aktif: audio dikirim ke layanan pengenalan suara browser.';
    callback();
  }};
  // Izin mikrofon browser yang sudah granted BUKAN
  // konfirmasi cloud: hanya klik Bos pada tombol di bawah
  // yang mengonfirmasi audio dikirim ke layanan browser.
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
    var rate = 0.72;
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
    document.fonts.load('700 16px "AksaraJawa", "Noto Sans Javanese", serif').then(function () {{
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
  var DEPTH_PX = [15, 19, 25], DEPTH_A = [0.62, 0.86, 1];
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
          c2.font = '700 44px "AksaraJawa", "Noto Sans Javanese", serif';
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
      ctx.font = '700 ' + glyphPx.toFixed(1) + 'px "AksaraJawa", "Noto Sans Javanese", serif';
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

  // Filter tampilan: bawaan netral saturasi 100%, bayangan 100%
  // (basis 100% = blur box-shadow 30px), kontras 100%.
  var satSlider = mustEl('av-sat');
  var shadowSlider = mustEl('av-shadow');
  var contrastSlider = mustEl('av-contrast');
  // Nilai slider tampilan dipersistensi; tanpa simpanan yang
  // sah, bawaan HTML tetap 100/100/100.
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
    var sat = (satSlider && satSlider.tagName === 'INPUT') ? Number(satSlider.value) : 100;
    var shadow = (shadowSlider && shadowSlider.tagName === 'INPUT') ? Number(shadowSlider.value) : 100;
    var con = (contrastSlider && contrastSlider.tagName === 'INPUT') ? Number(contrastSlider.value) : 100;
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
    stageSet('mic', micLabel, micOn ? 'Mikrofon: AKTIF' : 'Mikrofon: OFF');
    if (micPulse) {{
      if (micOn && !reduced) {{
        var phase = (now % 1600) / 1600;
        micPulse.style.opacity = (0.55 * (1 - phase)).toFixed(3);
        micPulse.style.transform = 'scale(' + (1 + phase * 0.16).toFixed(3) +
          ',' + (1 + phase * 0.55).toFixed(3) + ')';
      }} else micPulse.style.opacity = '0';
    }}
    // Subtitle pill kaca: ucapan tampil saat bicara; di luar itu
    // caption langkah/waktu tetap tampil selama pekerjaan jalan
    // atau masa tahannya belum habis, lalu bertahan 900ms untuk
    // dibaca sebelum fade hilang. Sensor rahasia tetap jalan,
    // redaksi langkah/detik tidak ikut disembunyikan.
    var spoken = state !== 'bicara' ? '' :
      avatarChunkAt >= 0 ? (avatarChunks[avatarChunkAt] || '') :
      now < avatarFallbackUntil ? avatarFallbackText : '';
    var caption = (thinkCount > 0 || now < avatarCaptionUntil)
      ? avatarCaptionText : '';
    var subtitle = sensorRahasiaCaption(spoken || caption);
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
      if (avatarCaptionUntil > now) {{
        wakeAt = wakeAt ? Math.min(wakeAt, avatarCaptionUntil)
          : avatarCaptionUntil;
      }}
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

// ===== Kontrol terpadu panel SEMAR (waktu, status nyata, mode, waveform, aksi cepat, pilot) =====
(function () {{
  if (location.pathname === '/hud/ringkas') {{
    document.body.classList.add('ringkas');
    var st = document.getElementById('avatar-stage');
    if (st) st.classList.add('kecil');
  }}

  // 1. Jam & tanggal Indonesia live dengan zona waktu nyata (WIB/WITA/WIT)
  var hari = ['MINGGU', 'SENIN', 'SELASA', 'RABU', 'KAMIS', 'JUMAT', 'SABTU'];
  var bulan = ['JANUARI', 'FEBRUARI', 'MARET', 'APRIL', 'MEI', 'JUNI', 'JULI',
    'AGUSTUS', 'SEPTEMBER', 'OKTOBER', 'NOVEMBER', 'DESEMBER'];
  function pad(n) {{ return (n < 10 ? '0' : '') + n; }}
  function zonaWib(d) {{
    var off = -d.getTimezoneOffset();
    if (off === 420) return ' WIB';
    if (off === 480) return ' WITA';
    if (off === 540) return ' WIT';
    var jam = Math.floor(Math.abs(off) / 60), menit = Math.abs(off) % 60;
    return ' UTC' + (off < 0 ? '-' : '+') + pad(jam) + ':' + pad(menit);
  }}
  function segarkanTanggal() {{
    var d = new Date();
    var el = document.getElementById('tanggal-panel');
    if (el) {{
      el.textContent = hari[d.getDay()] + ', ' + d.getDate() + ' ' +
        bulan[d.getMonth()] + ' ' + d.getFullYear() + ' • ' +
        pad(d.getHours()) + ':' + pad(d.getMinutes()) + ':' + pad(d.getSeconds()) + zonaWib(d);
    }}
  }}
  segarkanTanggal();
  setInterval(segarkanTanggal, 1000);

  // 2. Mode Asisten: Suara Aktif (TTS on/off) + Respon Cepat (tanpa tombol ID/Jawa)
  var modeSuara = document.getElementById('mode-suara');
  var modeCepat = document.getElementById('mode-cepat');
  function sinkronSuara() {{
    var on = (typeof speakToggle === 'undefined') ? true : !!speakToggle.checked;
    modeSuara.classList.toggle('aktif', on);
    modeSuara.setAttribute('aria-pressed', on ? 'true' : 'false');
    modeSuara.textContent = on ? 'Suara Aktif' : 'Suara Mati';
  }}
  if (typeof speakToggle !== 'undefined' && speakToggle.addEventListener) {{
    speakToggle.addEventListener('change', sinkronSuara);
  }}
  modeSuara.addEventListener('click', function () {{
    if (typeof speakToggle !== 'undefined') {{
      speakToggle.checked = !speakToggle.checked;
      if (!speakToggle.checked && 'speechSynthesis' in window) {{
        window.speechSynthesis.cancel();
      }}
    }}
    sinkronSuara();
    ackStatus(modeSuara.classList.contains('aktif')
      ? 'Suara balasan SEMAR aktif.'
      : 'Suara balasan SEMAR mati; jawaban tetap tampil di riwayat.');
  }});
  sinkronSuara();

  modeCepat.addEventListener('click', function () {{
    window.__responCepat = !window.__responCepat;
    modeCepat.classList.toggle('aktif', !!window.__responCepat);
    modeCepat.setAttribute('aria-pressed', window.__responCepat ? 'true' : 'false');
    ackStatus(window.__responCepat
      ? 'Respon cepat nyala: langsung eksekusi tanpa jeda suara pengakuan.'
      : 'Respon cepat mati.');
  }});

  // 3. Pil status tunggal & jujur dari /pilot/status + status otak + status loop
  var otakUpgradeAktif = false;
  function cekOtak() {{
    if (document.hidden) return;
    post('/otak/status', {{}}).then(function (d) {{
      otakUpgradeAktif = Boolean(d && (d.has_key || d.aktif));
    }}).catch(function () {{}});
  }}
  function renderPilStatus(d) {{
      var pil = document.getElementById('pil-sistem');
      var teks = document.getElementById('pil-sistem-teks');
      var berhenti = !!(d && (d.berhenti_darurat || d.stopped)) ||
        (typeof avatarStopped !== 'undefined' && avatarStopped);
      pil.classList.toggle('mati', berhenti);
      if (berhenti) {{
        teks.textContent = 'SISTEM: BERHENTI';
      }} else if (d && d.jalan && d.fase) {{
        teks.textContent = 'SISTEM: PILOT ' + String(d.fase).toUpperCase();
      }} else {{
        teks.textContent = 'SISTEM: AKTIF';
      }}
      var ai = document.getElementById('pil-ai-teks');
      var loop = document.getElementById('loop-status');
      var otakEl = document.getElementById('otak-status');
      var fase = loop && /Fase: ([^·]+)/.exec(loop.textContent || '');
      var faseTeks = fase ? fase[1].trim().toUpperCase() : '';
      var adaKunci = otakUpgradeAktif || (otakEl && /tersimpan|terhubung|aktif/i.test(otakEl.textContent || ''));
      if (faseTeks && faseTeks !== 'SELESAI' && faseTeks !== 'SIAGA') {{
        ai.textContent = 'AI CORE: ' + faseTeks;
      }} else {{
        ai.textContent = adaKunci ? 'AI CORE: OPTIMAL' : 'AI CORE: LOKAL';
      }}
  }}
  // SSE panel mendorong status pilot yang sama; polling
  // /pilot/status hanya untuk muat pertama.
  window.__semarPilStatus = renderPilStatus;
  function segarkanStatus() {{
    if (document.hidden) return;
    post('/pilot/status', {{}}).then(renderPilStatus).catch(function (err) {{
      if (err && err._diam) return;
      var pil = document.getElementById('pil-sistem');
      var teks = document.getElementById('pil-sistem-teks');
      if (pil) pil.classList.add('mati');
      if (teks) teks.textContent = 'SISTEM: TERPUTUS';
    }});
  }}
  cekOtak();
  segarkanStatus();
  setInterval(cekOtak, 15000);

  // 4. Waveform Analisis Suara nyata (Web Audio API: garis datar + SIAGA saat mic mati)
  var kanvas = document.getElementById('waveform');
  var ctx = kanvas ? kanvas.getContext('2d') : null;
  var riwayatLevel = new Array(64).fill(0);
  var lastMetaAt = 0;
  function gambarWaveform() {{
    if (!ctx) return;
    var micAktif = !!(document.getElementById('mic') &&
      document.getElementById('mic').classList.contains('listening'));
    var level = micAktif ? Math.min(1, Math.max(0, micLevel || 0)) : 0;
    riwayatLevel.push(level);
    riwayatLevel.shift();

    var w = kanvas.width, h = kanvas.height, mid = h / 2;
    ctx.clearRect(0, 0, w, h);

    // Grid halus seperti referensi
    ctx.strokeStyle = 'rgba(214, 170, 74, 0.20)';
    ctx.lineWidth = 1;
    for (var gy = 1; gy < 4; gy++) {{
      ctx.beginPath(); ctx.moveTo(0, h * gy / 4); ctx.lineTo(w, h * gy / 4); ctx.stroke();
    }}
    for (var gx = 1; gx < 8; gx++) {{
      ctx.beginPath(); ctx.moveTo(w * gx / 8, 0); ctx.lineTo(w * gx / 8, h); ctx.stroke();
    }}
    // Garis tengah baseline
    ctx.strokeStyle = micAktif ? 'rgba(240, 194, 89, 0.28)' : 'rgba(214, 170, 74, 0.34)';
    ctx.beginPath(); ctx.moveTo(0, mid); ctx.lineTo(w, mid); ctx.stroke();

    {{
      var bw = w / riwayatLevel.length;
      for (var i = 0; i < riwayatLevel.length; i++) {{
        var v = riwayatLevel[i];
        var amp = Math.max(2, v * (h / 2 - 12));
        var rasio = i / riwayatLevel.length;
        ctx.fillStyle = !micAktif ? 'rgba(214, 170, 74, 0.34)'
          : (rasio > 0.72 ? '#54d8ff' : (rasio > 0.56 ? '#9dd4b8' : '#f0c259'));
        ctx.fillRect(i * bw + 1.5, mid - amp, Math.max(2.5, bw - 3.5), amp * 2);
      }}
    }}

    var now = Date.now();
    if (now - lastMetaAt >= 250) {{
      lastMetaAt = now;
      var meta = document.getElementById('suara-meta');
      if (!meta) return;
      if (!micAktif) {{
        meta.textContent = 'SIAGA • MIKROFON OFF';
      }} else {{
        var lat = (typeof featCtx !== 'undefined' && featCtx && typeof featCtx.baseLatency === 'number' && featCtx.baseLatency > 0)
          ? Math.round(featCtx.baseLatency * 1000) + 'ms' : '—';
        var khz = (typeof featCtx !== 'undefined' && featCtx && featCtx.sampleRate)
          ? (Math.round(featCtx.sampleRate / 100) / 10) + ' kHz' : '—';
        var db = level > 0.0005 ? (Math.round(20 * Math.log10(level) * 10) / 10) + ' dB' : '—';
        meta.textContent = 'LATENSI: ' + lat + ' • ' + khz + ' • AMP: ' + db;
      }}
    }}
  }}
  // Waveform digambar per frame layar (requestAnimationFrame),
  // bukan interval: halus mengikuti refresh monitor dan berhenti
  // sendiri saat tab disembunyikan browser.
  function putaranWaveform() {{
    gambarWaveform();
    requestAnimationFrame(putaranWaveform);
  }}
  requestAnimationFrame(putaranWaveform);

  // 5. Modal In-Panel untuk Aksi Cepat (menggantikan window.prompt)
  var modal = document.getElementById('semar-modal');
  var modalJudul = document.getElementById('semar-modal-judul');
  var modalKet = document.getElementById('semar-modal-ket');
  var modalPilihan = document.getElementById('semar-modal-pilihan');
  var modalInput = document.getElementById('semar-modal-input');
  var modalOk = document.getElementById('semar-modal-ok');
  var modalBatal = document.getElementById('semar-modal-batal');
  var modalCallback = null;
  var modalPilihanAktif = '';

  var modalPemicu = null;
  function tutupModal() {{
    modal.classList.remove('terbuka');
    modalCallback = null;
    if (modalPemicu && modalPemicu.focus) modalPemicu.focus();
    modalPemicu = null;
  }}
  document.addEventListener('keydown', function (ev) {{
    if (!modal.classList.contains('terbuka')) return;
    if (ev.key === 'Escape') {{
      ev.preventDefault(); tutupModal();
    }} else if (ev.key === 'Tab') {{
      var fokus = modal.querySelectorAll(
        'button:not([disabled]), input:not([disabled]), select:not([disabled]), [tabindex]:not([tabindex="-1"])');
      var terlihat = [];
      for (var i = 0; i < fokus.length; i++) {{
        if (!fokus[i].classList.contains('tersembunyi') &&
            fokus[i].offsetParent !== null) terlihat.push(fokus[i]);
      }}
      if (!terlihat.length) {{ ev.preventDefault(); return; }}
      var pertama = terlihat[0], terakhir = terlihat[terlihat.length - 1];
      if (ev.shiftKey && document.activeElement === pertama) {{
        ev.preventDefault(); terakhir.focus();
      }} else if (!ev.shiftKey && document.activeElement === terakhir) {{
        ev.preventDefault(); pertama.focus();
      }} else if (!modal.contains(document.activeElement)) {{
        ev.preventDefault(); pertama.focus();
      }}
    }}
  }});
  function bukaModal(opsi) {{
    modalPemicu = document.activeElement;
    modalJudul.textContent = opsi.judul || 'Aksi Cepat';
    modalKet.textContent = opsi.ket || '';
    modalPilihan.innerHTML = '';
    modalPilihanAktif = opsi.bawaan || '';
    if (opsi.pilihan && opsi.pilihan.length) {{
      opsi.pilihan.forEach(function (item) {{
        var b = document.createElement('button');
        b.type = 'button';
        b.textContent = item.label;
        b.setAttribute('aria-pressed', item.nilai === modalPilihanAktif ? 'true' : 'false');
        if (item.nilai === modalPilihanAktif) b.classList.add('terpilih');
        b.addEventListener('click', function () {{
          modalPilihanAktif = item.nilai;
          var semua = modalPilihan.querySelectorAll('button');
          for (var j = 0; j < semua.length; j++) {{
            semua[j].classList.remove('terpilih');
            semua[j].setAttribute('aria-pressed', 'false');
          }}
          b.classList.add('terpilih');
          b.setAttribute('aria-pressed', 'true');
          if (item.placeholder) modalInput.placeholder = item.placeholder;
          if (typeof item.butuhInput === 'boolean') {{
            modalInput.classList.toggle('tersembunyi', !item.butuhInput);
            if (item.butuhInput) modalInput.focus();
          }}
        }});
        modalPilihan.appendChild(b);
      }});
    }}
    modalInput.value = opsi.nilaiAwal || '';
    modalInput.placeholder = opsi.placeholder || '';
    modalInput.classList.toggle('tersembunyi', opsi.tampilInput === false);
    modalOk.textContent = opsi.labelOk || 'Jalankan';
    modalCallback = opsi.onSubmit || null;
    modal.classList.add('terbuka');
    setTimeout(function () {{
      if (opsi.tampilInput !== false) modalInput.focus();
      else {{
        var terpilih = modalPilihan.querySelector('button.terpilih') || modalOk;
        if (terpilih) terpilih.focus();
      }}
    }}, 30);
  }}
  function kirimModal() {{
    var cb = modalCallback;
    var nilai = modalInput.value.trim();
    var pilihan = modalPilihanAktif;
    tutupModal();
    if (cb) cb(nilai, pilihan);
  }}
  modalBatal.addEventListener('click', tutupModal);
  modalOk.addEventListener('click', kirimModal);
  modal.addEventListener('click', function (ev) {{
    if (ev.target === modal) tutupModal();
  }});
  modalInput.addEventListener('keydown', function (ev) {{
    if (ev.key === 'Enter') {{ ev.preventDefault(); kirimModal(); }}
    else if (ev.key === 'Escape') {{ ev.preventDefault(); tutupModal(); }}
  }});

  function kirimPerintah(teks) {{
    commandInput.value = teks;
    document.getElementById('send').click();
  }}
  function keKartu(id) {{
    var el = document.getElementById(id);
    if (el) el.scrollIntoView({{ behavior: 'smooth', block: 'start' }});
  }}

  // 6. Wiring 6 Tombol Aksi Cepat (tunggal, tanpa listener duplikat)
  document.getElementById('aksi-jadwal').addEventListener('click', function () {{
    kirimPerintah('daftar pengingat');
  }});

  document.getElementById('aksi-catatan').addEventListener('click', function () {{
    bukaModal({{
      judul: 'Catatan SEMAR',
      ket: 'Isi teks untuk mencatat baru, atau kosongkan lalu klik Jalankan untuk membaca catatan terakhir.',
      placeholder: 'Contoh: Beli kabel USB-C sore ini…',
      labelOk: 'Simpan / Baca',
      onSubmit: function (isi) {{
        if (isi) {{
          try {{
            if (typeof privacyOn !== 'undefined' && privacyOn) throw new Error('privasi');
            var daftar = JSON.parse(window.localStorage.getItem('semar.catatan') || '[]');
            daftar.push({{ t: new Date().toISOString(), isi: isi }});
            window.localStorage.setItem('semar.catatan', JSON.stringify(daftar.slice(-50)));
          }} catch (e) {{}}
          kirimPerintah('catat ' + isi);
        }} else {{
          kirimPerintah('baca catatan terakhir');
        }}
      }}
    }});
  }});

  document.getElementById('aksi-cari').addEventListener('click', function () {{
    var catatanPrivasi = (typeof privacyOn !== 'undefined' && privacyOn)
      ? 'Mode privasi NYALA: pencarian hanya lewat sumber yang diizinkan.'
      : 'Masukkan topik yang ingin dicari SEMAR.';
    bukaModal({{
      judul: 'Cari Info',
      ket: catatanPrivasi,
      placeholder: 'Contoh: cuaca Semarang hari ini',
      labelOk: 'Cari',
      onSubmit: function (q) {{
        if (q) kirimPerintah('cari ' + q);
        else ackStatus('Cari Info dibatalkan: topiknya kosong, Bos.');
      }}
    }});
  }});

  document.getElementById('aksi-terjemah').addEventListener('click', function () {{
    bukaModal({{
      judul: 'Terjemahan',
      ket: 'Pilih bahasa tujuan dan masukkan teks yang ingin diterjemahkan.',
      bawaan: 'bahasa Inggris',
      pilihan: [
        {{ label: 'Ke Inggris', nilai: 'bahasa Inggris', butuhInput: true }},
        {{ label: 'Ke Indonesia', nilai: 'bahasa Indonesia', butuhInput: true }},
        {{ label: 'Ke Jawa Krama', nilai: 'bahasa Jawa Krama', butuhInput: true }}
      ],
      placeholder: 'Tulis teks yang akan diterjemahkan…',
      labelOk: 'Terjemahkan',
      onSubmit: function (teks, bahasa) {{
        if (teks) kirimPerintah('terjemahkan ke ' + (bahasa || 'bahasa Inggris') + ': ' + teks);
        else ackStatus('Terjemahan dibatalkan: teksnya kosong, Bos.');
      }}
    }});
  }});

  document.getElementById('aksi-kontrol').addEventListener('click', function () {{
    bukaModal({{
      judul: 'Kontrol Sistem & Pilot',
      ket: 'Pilih tindakan kontrol nyata untuk desktop atau pilot layar.',
      bawaan: 'pilot',
      pilihan: [
        {{ label: 'Pilot Layar', nilai: 'pilot', butuhInput: true, placeholder: 'Tujuan pilot (target yang diklik/dikerjakan)…' }},
        {{ label: 'Baca Layar', nilai: 'capture', butuhInput: false }},
        {{ label: 'Undo Langkah', nilai: 'undo', butuhInput: false }},
        {{ label: 'Status Privasi', nilai: 'privasi', butuhInput: false }},
        {{ label: 'Panel Daemon', nilai: 'daemon', butuhInput: false }}
      ],
      placeholder: 'Tujuan pilot (target yang diklik/dikerjakan)…',
      labelOk: 'Eksekusi',
      onSubmit: function (teks, pilih) {{
        if (pilih === 'undo') kirimPerintah('batalkan langkah terakhir');
        else if (pilih === 'capture') kirimPerintah('baca layar');
        else if (pilih === 'privasi') kirimPerintah('status mode privasi');
        else if (pilih === 'daemon') keKartu('pilar56-card');
        else if (pilih === 'pilot' && teks) {{
          catatRiwayat('Bos', 'pilot: ' + teks);
          post('/pilot/mulai', {{ tujuan: teks, target: teks }}).then(render).catch(fail);
        }} else if (pilih === 'pilot') {{
          ackStatus('Pilot dibatalkan: tujuannya kosong, Bos. Isi target yang diklik/dikerjakan.');
        }}
      }}
    }});
  }});

  document.getElementById('aksi-pengaturan').addEventListener('click', function () {{
    bukaModal({{
      judul: 'Pengaturan & Evaluasi',
      ket: 'Pilih bagian pengaturan atau jalankan benchmark nyata.',
      bawaan: 'provider',
      tampilInput: false,
      pilihan: [
        {{ label: 'Provider AI / Kunci', nilai: 'provider', butuhInput: false }},
        {{ label: 'Lokal (Ollama)', nilai: 'ollama', butuhInput: false }},
        {{ label: 'Bench Pilot Nyata', nilai: 'bench', butuhInput: false }},
        {{ label: 'Golden Eval', nilai: 'golden', butuhInput: false }}
      ],
      labelOk: 'Buka',
      onSubmit: function (_teks, pilih) {{
        if (pilih === 'ollama') {{
          var sel = document.getElementById('otak-provider');
          if (sel) {{ sel.value = 'lokal'; sel.dispatchEvent(new Event('change')); }}
          keKartu('otak-card');
          ackStatus('Provider Lokal (Ollama) dipilih; klik Tes sambungan lalu Simpan.');
        }} else if (pilih === 'bench') {{
          post('/eval/pilot-nyata', {{}}).then(render).catch(fail);
        }} else if (pilih === 'golden') {{
          post('/eval/golden', {{}}).then(render).catch(fail);
        }} else {{
          keKartu('otak-card');
        }}
      }}
    }});
  }});

  // 7. Awalan "pilot: ..." di bar perintah langsung menuju POST /pilot/mulai
  document.getElementById('send').addEventListener('click', function (ev) {{
    var v = commandInput.value.trim();
    if (/^pilot\s*:/i.test(v)) {{
      ev.stopImmediatePropagation();
      var tujuan = v.replace(/^pilot\s*:\s*/i, '');
      if (!tujuan) {{ ackStatus('Pilot dibatalkan: tujuannya kosong, Bos.'); return; }}
      commandInput.value = '';
      catatRiwayat('Bos', v);
      post('/pilot/mulai', {{ tujuan: tujuan, target: tujuan }})
        .then(render).catch(fail);
    }}
  }}, true);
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
        assert_eq!(rate_route("/pilot/status", false), None);
        // Rute v099 tidak masuk ember server dan tidak punya
        // batas laju internal: pemilik bertoken tidak diblokir.
        assert_eq!(rate_route("/v099/status", false), None);
        assert_eq!(rate_route("/v099/suara/stop", false), None);
        assert_eq!(rate_route("/v099/mic/off", false), None);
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
            "id=\"avatar-frame\"",
            "id=\"frame-beam\"",
            "id=\"mic-pulse\"",
            "id=\"mic-indicator\"",
            "id=\"avatar-subtitle\"",
            "Mikrofon: OFF",
            "Mikrofon: AKTIF",
            "/avatar/aksara.woff2",
            "@font-face",
            "id=\"arc-mic\"",
            "id=\"arc-mouth\"",
            "ꦲꦤꦕꦫꦏ",
            "aspect-ratio: 16 / 10;",
            "#avatar-halo, #avatar-rays, #avatar-gunungan, #avatar-ring { display: none !important; }",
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
        // Panel referensi Bos: tiga kolom, aksi cepat, waveform,
        // wiring nyata, tanpa CDN/angka palsu.
        for needle in [
            "MODE ASISTEN",
            "RIWAYAT PERCAKAPAN",
            "ANALISIS SUARA",
            "AKSI CEPAT",
            "id=\"joglo\"",
            "/hud/joglo-genteng.webp",
            "/hud/awan-mega-mendung.webp",
            "awan kiri",
            "gunungan-sudut",
            "/hud/gunungan-bunga.webp",
            "id=\"aksi-jadwal\"",
            "id=\"aksi-catatan\"",
            "id=\"aksi-cari\"",
            "id=\"aksi-terjemah\"",
            "id=\"aksi-kontrol\"",
            "id=\"aksi-pengaturan\"",
            "id=\"waveform\"",
            "id=\"riwayat\"",
            "Mulai Dengar",
            "Berhenti Darurat",
            "/pilot/status",
            "/pilot/mulai",
            "/hud/ringkas",
            "daftar pengingat",
            "SEMAR ASSISTANT v",
            "id=\"logo-semar\"",
            "/hud/logo-semar.webp",
            "id=\"avatar-hologram\"",
            "holo-putar",
            "id=\"semar-modal\"",
            "activeControllers",
            "id=\"goal\"",
            "id=\"ask-otak\"",
            "id=\"follow-repeat\"",
            "id=\"ptt\"",
            "id=\"hush\"",
            "id=\"speak-toggle\"",
            "id=\"wake-toggle\"",
            "id=\"enroll\"",
            "id=\"privacy-status\"",
            "id=\"receipt-last\"",
            "id=\"memory-status\"",
            "id=\"wave-status\"",
            "id=\"av-sat\"",
            "renderWavePanel(data);",
            "ringkasDaftar",
            "_manualAbort",
            "diam._diam = true",
            "err._diam",
            "\"AksaraJawa\", \"Noto Sans Javanese\", serif",
            "Boolean(d && (d.has_key || d.aktif))",
            "document.hidden",
            "document.getElementById('tray-status')",
            "ev.key === 'Tab'",
            "privacyOn) throw new Error('privasi')",
            "id=\"av-sat\" min=\"50\" max=\"200\" value=\"100\"",
            "id=\"av-shadow\" min=\"0\" max=\"200\" value=\"100\"",
            "id=\"av-contrast\" min=\"50\" max=\"200\" value=\"100\"",
        ] {
            assert!(page.contains(needle), "panel referensi kehilangan {needle}");
        }
        for palsu in [
            "99.8%",
            "99,8%",
            "cdn.",
            "fonts.googleapis",
            "mode-bahasa",
            "ID / Jawa",
            "v3.2",
            "mustEl('tray-status')",
            "d.provider",
            "value=\"150\"",
            "value=\"130\"",
        ] {
            assert!(!page.contains(palsu), "angka/CDN palsu di panel: {palsu}");
        }
    }

    #[test]
    fn caption_avatar_tampilkan_langkah_dan_waktu_tetap_sensor_rahasia() {
        let page = hud_page("nonce-uji");
        for needle in [
            "function sensorRahasiaCaption(text)",
            "function setAvatarCaption(text, holdMs)",
            "function refreshAvatarWorkCaption()",
            "avatarStepText",
            "avatarWorkStartedAt",
            "'Langkah ' + ls.step_current + '/' + ls.step_total",
            "head + ' · ' + secs + ' detik'",
            "tickCaption();",
            "thinkCount > 0 || now < avatarCaptionUntil",
            "sensorRahasiaCaption(spoken || caption)",
            "Bearer [rahasia]",
            "label + '=[rahasia]'",
            "function nilaiAmanCaption(nilai)",
            "function resetIndikatorBekerja()",
            "if (!thinkCount) resetIndikatorBekerja();",
            "if (settled) return;",
        ] {
            assert!(page.contains(needle), "caption avatar kehilangan {needle}");
        }
        // Pola lama yang menyembunyikan caption di luar keadaan
        // bicara (langkah/waktu ikut hilang) tidak boleh kembali.
        assert!(
            !page.contains("var subtitle = state !== 'bicara' ? '' :"),
            "caption langkah/waktu disembunyikan lagi"
        );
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
            jalur: "otak_ai".to_string(),
            provider: "Uji".to_string(),
            model_dipakai: "model-uji".to_string(),
            mulai_unix_ms: 1_700_000_000_000,
            replans: 1,
            tugas_id: 7,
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

    #[test]
    fn rute_pilot_kosong_400_konflik_409_bench_single_flight() {
        let dir = std::env::temp_dir().join(format!(
            "semar-server-pilot-{}-{}",
            std::process::id(),
            random_hex(4)
        ));
        std::fs::create_dir_all(&dir).unwrap();
        let engine = Arc::new(
            Engine::new(
                crate::sandbox::Sandbox::open(&dir).unwrap(),
                std::collections::BTreeMap::new(),
                Box::new(crate::engine::SystemLauncher),
            )
            .unwrap(),
        );
        let state = Mutex::new(MandorState::default());
        // Input kosong -> 400, bukan 200 ok:false.
        let (code, json) = handle_pilot_route(&engine, &state, "/pilot/mulai", "{}");
        assert_eq!(code, 400, "{json}");
        let (code, json) = handle_pilot_route(
            &engine,
            &state,
            "/pilot/mulai",
            r#"{"tujuan":"  ","target":"Simpan"}"#,
        );
        assert_eq!(code, 400, "{json}");
        // Pilot lain berjalan -> 409.
        engine.tandai_pilot_berjalan_untuk_uji(true, false);
        let (code, json) = handle_pilot_route(
            &engine,
            &state,
            "/pilot/mulai",
            r#"{"tujuan":"klik Simpan","target":"Simpan"}"#,
        );
        assert_eq!(code, 409, "{json}");
        // Benchmark single-flight: yang kedua -> 409.
        engine.tandai_pilot_berjalan_untuk_uji(false, true);
        set_fase(&state, crate::pilar::FaseKerja::Bertindak);
        let (code, json) = handle_pilot_route(&engine, &state, "/eval/pilot-nyata", "{}");
        assert_eq!(code, 409, "{json}");
        assert!(json.contains("sedang berjalan"), "{json}");
        // Penolakan 409 tidak membalik fase HUD benchmark pertama.
        assert_eq!(
            fase_sekarang(&state),
            crate::pilar::FaseKerja::Bertindak.label()
        );
        engine.tandai_pilot_berjalan_untuk_uji(false, false);
        std::fs::remove_dir_all(dir).ok();
    }
}
