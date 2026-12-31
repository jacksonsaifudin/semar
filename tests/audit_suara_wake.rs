//! Regresi audit suara/wake: ringkasan lisan tidak membocorkan
//! rahasia, berhenti darurat tidak palsu dan selalu lolos,
//! normalisasi wake/suara/parser selaras, payload literal tidak
//! dipotong tanda baca akhir, plus celah cakupan jalur teks,
//! daftar HUD, uang, berkas internal, dan replan nyata.

use std::collections::{BTreeMap, BTreeSet, VecDeque};
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};

use semar::command::{classify_command, is_known_command_start, parse_command, Action};
use semar::context::ContextState;
use semar::desktop_state::{VolumeStatus, WindowSnapshot};
use semar::engine::{
    run_observed_loop_replan, AllowApp, Engine, Launcher, LoopBudget, LoopCarry, LoopDriver,
    StepOutcome,
};
use semar::mandor::{MandorReplanHook, PatchRequest, PatchResponse, Plan, Planner};
use semar::observe::{Observation, Origin};
use semar::receipt::ReceiptStack;
use semar::routing::ModelTier;
use semar::sandbox::{validate_relative_path, Sandbox};
use semar::verify::ObservedState;
use semar::voice::{
    has_wake_prefix, is_urgent_voice, is_voice_confirm_word, normalize_voice_transcript,
    prepare_voice_command, spoken_summary, voice_cooldown_key, CommandSource, TtsSettings,
};
use semar::wake::{WakeDecision, WakeWord};

fn temp_dir(label: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!(
        "semar-audit-suara-{label}-{}-{}",
        std::process::id(),
        semar::sha256::random_hex(4)
    ));
    std::fs::create_dir_all(&dir).unwrap();
    dir
}

#[derive(Clone, Default)]
struct Rec {
    apps: Arc<Mutex<Vec<String>>>,
    typed: Arc<Mutex<Vec<String>>>,
}

impl Launcher for Rec {
    fn launch_app(&self, path: &Path, _args: &[String]) -> Result<(), String> {
        self.apps
            .lock()
            .unwrap()
            .push(path.to_string_lossy().into_owned());
        Ok(())
    }
    fn open_url(&self, _url: &str) -> Result<(), String> {
        Ok(())
    }
}

impl semar::desktop::Desktop for Rec {
    fn keyboard_guard(&self) -> Result<(), String> {
        Ok(())
    }
    fn pointer_guard(&self) -> Result<(), String> {
        Ok(())
    }
    fn type_text(&self, text: &str) -> Result<(), String> {
        self.typed.lock().unwrap().push(text.to_string());
        Ok(())
    }
    fn press_key(&self, _combo: &str) -> Result<(), String> {
        Ok(())
    }
    fn move_mouse(&self, _x: i32, _y: i32) -> Result<(), String> {
        Ok(())
    }
    fn click_mouse(
        &self,
        _button: semar::desktop::MouseButton,
        _count: u32,
        _at: Option<(i32, i32)>,
    ) -> Result<(), String> {
        Ok(())
    }
    fn scroll(&self, _clicks: i32) -> Result<(), String> {
        Ok(())
    }
    fn focus_app(&self, _name: &str) -> Result<(), String> {
        Ok(())
    }
    fn close_app(&self, _name: &str) -> Result<(), String> {
        Ok(())
    }
    fn volume(&self, _action: semar::desktop::VolumeAction) -> Result<(), String> {
        Ok(())
    }
    fn open_settings(&self, _page: semar::desktop::SettingsPage) -> Result<(), String> {
        Ok(())
    }
}

fn engine_in(dir: &Path, rec: &Rec) -> Engine {
    let mut apps = BTreeMap::new();
    apps.insert(
        "chrome".to_string(),
        AllowApp {
            path: PathBuf::from("/usr/bin/true"),
            args: Vec::new(),
        },
    );
    Engine::with_desktop(
        Sandbox::open(dir).unwrap(),
        apps,
        Box::new(rec.clone()),
        Box::new(rec.clone()),
    )
    .unwrap()
}

// ---------- Sedang 1: ringkasan lisan ----------

#[test]
fn lisan_tidak_membacakan_kode_digit_dan_label_rahasia() {
    for (message, must_not) in [
        ("Kode 123456 diterima.", "123456"),
        ("PINmu 123456", "123456"),
        ("OTPnya 849201", "849201"),
        ("pasword kucing", "kucing"),
        ("passwd kucing", "kucing"),
        ("pwd kucing", "kucing"),
        ("pass kucing", "kucing"),
        ("cvv 123", "123"),
        ("cvc 123", "123"),
        ("saldo 50000", "50000"),
        ("rekening 1234567890", "1234567890"),
        ("nik 3201234567890001", "3201234567890001"),
        ("auth diterima", "auth"),
        ("oauth diterima", "oauth"),
        ("seed phrase dicatat", "seed"),
        ("recovery diterima", "recovery"),
        ("creds diterima", "creds"),
        ("pinku aman", "pinku"),
        ("otpku aman", "otpku"),
        ("jwtnya aman", "jwtnya"),
        ("Angka 849201 dicatat.", "849201"),
        ("Angka 1234 dicatat.", "1234"),
    ] {
        let spoken = spoken_summary("BERISIKO", message);
        assert!(!spoken.contains(must_not), "{message} bocor jadi {spoken}");
        assert!(spoken.contains("disembunyikan"), "{message} -> {spoken}");
        assert!(!spoken.contains("di layar"), "{message} -> {spoken}");
    }
}

#[test]
fn lisan_mengetik_whitespace_apa_pun_generik() {
    for message in [
        "Mengetik\t482910",
        "Mengetik  482910",
        "Mengetik: 482910",
        "Mengetik 482910",
    ] {
        assert_eq!(
            spoken_summary("BERISIKO", message),
            "Teks sudah diketik, Bos.",
            "{message:?}"
        );
    }
}

#[test]
fn lisan_digit_pola_status_aman_dikenal_tetap_dibacakan() {
    for message in [
        "Tanggal 25 Desember 2026.",
        "Tahun 2026 berjalan.",
        "Jangan ganggu menyala selama 1440 menit.",
        "Volume saat ini 50% dan sedang bisu.",
        "Scroll 3 klik.",
    ] {
        assert_eq!(spoken_summary("SEPELE", message), message, "{message}");
    }
    // Angka berbentuk kode disembunyikan, rinciannya tetap dibacakan.
    assert_eq!(
        spoken_summary("SEPELE", "Timer 123456 menit."),
        "Timer disembunyikan menit."
    );
    assert_eq!(
        spoken_summary("SEPELE", "Angka 2026 dicatat."),
        "Angka disembunyikan dicatat."
    );
}

#[test]
fn lisan_label_otp_pin_sandi_token_generik() {
    for message in [
        "otp diterima",
        "pin diterima",
        "sandi diterima",
        "token diterima",
        "OTP diterima Bos",
        "Sandi baru tersimpan",
    ] {
        let spoken = spoken_summary("BERISIKO", message);
        assert!(spoken.contains("disembunyikan"), "{message} -> {spoken}");
    }
}

// ---------- Sedang 2: berhenti darurat ----------

#[test]
fn berhenti_majemuk_dan_tanya_bukan_darurat() {
    for raw in [
        "stop-loss",
        "smart stop-watch",
        "stop-watch",
        "sudah berhenti?",
        "berhenti?",
        "stop?",
        "apakah sudah berhenti",
        "jangan berhenti",
        "stop-loss sekarang",
    ] {
        assert!(!is_urgent_voice(raw), "{raw} bukan darurat");
        let mut wake = WakeWord::new();
        assert_ne!(wake.hear(raw, 1_000), WakeDecision::Stop, "{raw}");
    }
}

#[test]
fn berhenti_asli_selalu_lolos_termasuk_pemisah_dan_panjang() {
    for raw in [
        "berhenti",
        "stop",
        "tolong stop!",
        "STOP sekarang",
        "stop, stop",
        "stop/berhenti",
        "berhenti/stop",
        "semar stop",
        "tolong: berhenti",
        "semar, berhenti sekarang",
    ] {
        assert!(is_urgent_voice(raw), "{raw} darurat");
        assert_eq!(prepare_voice_command(raw).unwrap(), "berhenti", "{raw}");
    }
    // Batas panjang tidak boleh mengalahkan berhenti.
    let long_stop = format!("stop {}", "x".repeat(5_000));
    assert!(is_urgent_voice(&long_stop));
    assert_eq!(prepare_voice_command(&long_stop).unwrap(), "berhenti");
    let long_berhenti = format!("semar berhenti {}", "y ".repeat(3_000));
    assert_eq!(prepare_voice_command(&long_berhenti).unwrap(), "berhenti");
    // Ucapan panjang bukan berhenti tetap ditolak panjang.
    assert!(prepare_voice_command(&"status ".repeat(1_000)).is_err());
}

// ---------- Sedang 3: normalisasi selaras ----------

#[test]
fn normalisasi_newline_dan_tanda_baca_akhir_selaras() {
    let apps: BTreeSet<String> = ["chrome".to_string()].into_iter().collect();
    for raw in [
        "Semar\nstatus",
        "semar\r\nstatus",
        "status,",
        "status:",
        "status;",
        "status.",
        "status!",
        "status?",
        "Semar, status,",
        "semar\tstatus",
    ] {
        assert_eq!(
            normalize_voice_transcript(raw).unwrap(),
            "status",
            "suara {raw:?}"
        );
        if raw.to_lowercase().contains("semar") {
            assert_eq!(
                WakeWord::split_wake(raw).as_deref(),
                Some("status"),
                "wake {raw:?}"
            );
        }
        assert_eq!(
            parse_command(raw, &apps).unwrap(),
            Action::Status,
            "parser {raw:?}"
        );
        assert_eq!(
            voice_cooldown_key(raw),
            voice_cooldown_key("status"),
            "cooldown {raw:?}"
        );
    }
    // Tanpa panggilan di jendela wake: tanda baca akhir sama.
    let mut wake = WakeWord::new();
    assert_eq!(wake.hear("Semar", 0), WakeDecision::WakeOnly);
    assert_eq!(
        wake.hear("status,", 100),
        WakeDecision::Command("status".to_string())
    );
}

#[test]
fn tab_payload_ketik_tidak_berubah_diam_diam() {
    // Suara mempertahankan tab apa adanya; parser menolak jujur,
    // sama seperti jalur teks. Tidak pernah menjadi spasi diam-diam.
    let prepared = prepare_voice_command("ketik a\tb").unwrap();
    assert_eq!(prepared, "ketik a\tb");
    let apps = BTreeSet::new();
    assert!(parse_command(&prepared, &apps).is_err());
    assert!(parse_command("ketik a\tb", &apps).is_err());
    // Tab sebagai pemisah perintah dikte biasa tetap sah.
    assert_eq!(prepare_voice_command("semar\tstatus").unwrap(), "status");
    assert_eq!(parse_command("status\t", &apps).unwrap(), Action::Status);
}

// ---------- Sedang 4: payload literal ----------

#[test]
fn tanda_baca_akhir_payload_literal_tidak_dipotong() {
    let apps: BTreeSet<String> = ["chrome".to_string()].into_iter().collect();
    for (raw, expected) in [
        ("password Rahasia123!", "Rahasia123!"),
        ("password abc;:", "abc;:"),
        ("otp 849201.", "849201."),
        ("ketik halo!", "halo!"),
    ] {
        assert_eq!(
            parse_command(raw, &apps).unwrap(),
            Action::TypeText {
                text: expected.to_string()
            },
            "parser {raw}"
        );
        let prepared = prepare_voice_command(raw).unwrap();
        assert_eq!(prepared, raw, "suara {raw}");
        assert_eq!(
            parse_command(&prepared, &apps).unwrap(),
            Action::TypeText {
                text: expected.to_string()
            },
            "suara->parser {raw}"
        );
        assert_eq!(
            WakeWord::split_wake(&format!("semar {raw}")).as_deref(),
            Some(raw),
            "wake {raw}"
        );
    }
    // Isi berkas literal.
    let prepared = prepare_voice_command("buat file catatan.txt halo!").unwrap();
    assert_eq!(prepared, "buat file catatan.txt halo!");
    match parse_command(&prepared, &apps).unwrap() {
        Action::CreateFile { content, .. } => assert_eq!(content, "halo!"),
        other => panic!("bukan CreateFile: {other:?}"),
    }
    // URL literal termasuk tanda tanya akhir.
    let url = "buka https://localhost:8080/a?";
    assert_eq!(prepare_voice_command(url).unwrap(), url);
    assert_eq!(
        parse_command(url, &apps).unwrap(),
        Action::OpenUrl {
            url: "https://localhost:8080/a?".to_string()
        }
    );
    // Dikte biasa tetap dibuang tanda baca akhirnya.
    assert_eq!(
        prepare_voice_command("buka chrome.").unwrap(),
        "buka chrome"
    );
    assert_eq!(
        parse_command("buka chrome.", &apps).unwrap(),
        Action::OpenApp {
            name: "chrome".to_string()
        }
    );
}

// ---------- Rendah ----------

#[test]
fn cooldown_wake_per_perintah_dan_jam_mundur() {
    let mut wake = WakeWord::new();
    assert_eq!(
        wake.hear("semar status", 10_000),
        WakeDecision::Command("status".to_string())
    );
    // Perintah berbeda dalam jeda cooldown tetap jalan.
    assert_eq!(
        wake.hear("semar volume naik", 10_100),
        WakeDecision::Command("volume naik".to_string())
    );
    // Perintah sama persis dalam jeda adalah gema: ditahan.
    assert_eq!(wake.hear("semar volume naik", 10_200), WakeDecision::Ignore);
    // Sesudah jeda, perintah sama jalan lagi.
    assert_eq!(
        wake.hear("semar volume naik", 11_000),
        WakeDecision::Command("volume naik".to_string())
    );
    // Jam mundur tidak mengunci cooldown selamanya dan tidak
    // membuat jendela kedaluwarsa aneh: waktu efektif monotonik.
    let mut wake = WakeWord::new();
    assert_eq!(
        wake.hear("semar status", 10_000),
        WakeDecision::Command("status".to_string())
    );
    assert_eq!(
        wake.hear("semar daftar file", 5_000),
        WakeDecision::Command("daftar file".to_string())
    );
    assert_eq!(wake.hear("Semar", 4_000), WakeDecision::WakeOnly);
    assert_eq!(
        wake.hear("status", 3_000),
        WakeDecision::Command("status".to_string())
    );
}

#[test]
fn error_kosong_jujur() {
    let apps = BTreeSet::new();
    let err = parse_command("", &apps).unwrap_err();
    assert!(err.contains("kosong"), "{err}");
    assert!(!err.contains("panggilan"), "{err}");
    let err = parse_command("   ", &apps).unwrap_err();
    assert!(err.contains("kosong"), "{err}");
    let err = normalize_voice_transcript("").unwrap_err();
    assert!(err.contains("kosong"), "{err}");
    // Panggilan sendirian tetap menyebut panggilan.
    let err = parse_command("semar", &apps).unwrap_err();
    assert!(err.contains("panggilan"), "{err}");
}

#[test]
fn konfirmasi_kosong_batas_dan_jalankan() {
    assert!(is_voice_confirm_word("oke ya oke gas"));
    assert!(is_voice_confirm_word("oke jalankan"));
    assert!(!is_voice_confirm_word("semar jalankan"));
    assert!(!is_voice_confirm_word("jalankan"));
    assert!(!is_voice_confirm_word("oke ya oke gas ya"));
    // Jalur suara: "Semar jalankan" bukan konfirmasi kosong,
    // melainkan perintah belum persis yang diteruskan ke guru kepintaran.
    let dir = temp_dir("jalankan");
    let rec = Rec::default();
    let engine = engine_in(&dir, &rec);
    // Default privasi lokal ON (Fase 3): guru hanya sesudah Bos
    // mematikannya eksplisit.
    engine.handle_command("mode privasi mati");
    let out = engine.handle_command_source("Semar jalankan", CommandSource::Voice);
    assert_eq!(out.classification, "DITERUSKAN", "{}", out.message);
    std::fs::remove_dir_all(&dir).ok();
}

#[test]
fn spd_rate_simetris() {
    assert_eq!(TtsSettings::new(80, 50).unwrap().spd_rate(), -100);
    assert_eq!(TtsSettings::new(165, 50).unwrap().spd_rate(), 0);
    assert_eq!(TtsSettings::new(450, 50).unwrap().spd_rate(), 100);
    let below = TtsSettings::new(122, 50).unwrap().spd_rate();
    assert!((-55..=-45).contains(&below), "{below}");
}

// ---------- Celah cakupan ----------

#[test]
fn jalur_teks_bukakan_dan_varian_smart() {
    let dir = temp_dir("bukakan-teks");
    let rec = Rec::default();
    let engine = engine_in(&dir, &rec);
    for raw in [
        "bukakan chrome",
        "bukain chrome",
        "Semar bukakan chrome",
        "smart bukain chrome",
        "semart bukakan chrome",
    ] {
        assert!(
            has_wake_prefix(raw) || !raw.contains("smart") && !raw.contains("semart"),
            "{raw}"
        );
        let out = engine.handle_command(raw);
        assert_eq!(out.classification, "SEPELE", "{raw}: {}", out.message);
    }
    assert_eq!(rec.apps.lock().unwrap().len(), 5);
    std::fs::remove_dir_all(&dir).ok();
}

#[test]
fn hud_js_wake_words_dua_arah() {
    // Daftar JS HUD digenerate dari satu sumber Rust
    // (command::WAKE_COMMAND_WORDS + kata kerja katalog), bukan
    // literal tangan yang bisa tertinggal: tes ini gagal bila
    // server kembali ke daftar literal atau berhenti
    // mengenerate dari kedua sumber itu.
    let server = include_str!("../src/server.rs");
    assert!(
        !server.contains("var WAKE_COMMAND_WORDS = ['"),
        "daftar HUD JS kembali literal tangan"
    );
    assert!(
        server.contains("crate::command::WAKE_COMMAND_WORDS"),
        "HUD JS digenerate dari command::WAKE_COMMAND_WORDS"
    );
    assert!(
        server.contains("crate::catalog::CATALOG"),
        "HUD JS digenerate dari kata kerja katalog"
    );
    let mut js_words: Vec<&str> = semar::command::WAKE_COMMAND_WORDS.to_vec();
    for entry in semar::catalog::CATALOG {
        for verb in entry.verbs {
            if !js_words.contains(verb) {
                js_words.push(verb);
            }
        }
    }
    // Arah 1: semua kata HUD dikenal Rust.
    for word in &js_words {
        assert!(
            is_known_command_start(word),
            "kata HUD '{word}' asing di Rust"
        );
    }
    // Arah 2: kata perintah penting Rust ada di HUD, supaya
    // "smart <kata>" dinilai sama di HUD dan server.
    for word in [
        "buka",
        "bukakan",
        "bukain",
        "status",
        "berhenti",
        "stop",
        "hapus",
        "terminal",
        "password",
        "sandi",
        "otp",
        "pin",
        "login",
        "transfer",
        "bayar",
        "uang",
        "beli",
        "jual",
        "sudo",
        "devtools",
        "exec",
        "ketik",
        "buat",
        "tulis",
        "baca",
        "daftar",
        "volume",
        "naikkan",
        "turunkan",
        "jalankan",
        "setujui",
        "reset",
        "ulangi",
        "batalkan",
        "klik",
        "tekan",
        "tutup",
        "fokus",
        "unduh",
        "tangkap",
        "cari",
        "ingat",
        "lupakan",
        "alias",
        "ingatkan",
        "privasi",
        "kunci",
        "salin",
        "tempel",
        "simpan",
        "notifikasi",
        "pengaturan",
        "jendela",
        "baterai",
        "jam",
        "tanggal",
        "katalog",
        "cek",
        "tab",
        "isi",
        "pilih",
        "tombol",
        "kolom",
        "menu",
        "gulir",
        "kursor",
        "rm",
        "del",
        "bash",
        "rename",
        "kill",
        "remember",
        "forget",
        "gas",
        "alarm",
        "timer",
        "catatan",
        "tambah",
    ] {
        assert!(
            js_words.contains(&word),
            "kata penting '{word}' belum ada di HUD JS"
        );
        assert!(
            is_known_command_start(word),
            "kata penting '{word}' asing di Rust"
        );
    }
}

#[cfg(unix)]
#[test]
fn eksekusi_nyata_path_windows_operasional() {
    // Di Unix path Windows adalah nama berkas literal di sandbox;
    // yang dibuktikan eksekusi nyatanya jalan berlabel BERISIKO
    // tanpa gerbang izin, isi persis tertulis.
    let dir = temp_dir("windows-operasional");
    let rec = Rec::default();
    let engine = engine_in(&dir, &rec);
    let out = engine.handle_command(r"tulis berkas C:\Windows\System32\catatan.txt isi-nyata");
    assert_eq!(out.classification, "BERISIKO", "{}", out.message);
    let written = dir.join(r"C:\Windows\System32\catatan.txt");
    assert_eq!(std::fs::read_to_string(&written).unwrap(), "isi-nyata");
    std::fs::remove_dir_all(&dir).ok();
}

#[test]
fn klasifikasi_uang_berisiko() {
    let apps = BTreeSet::new();
    for command in [
        "transfer 100000 ke budi",
        "transfer uang 100000 ke budi",
        "bayar 50000 ke toko",
        "uang 100000 ke budi",
        "kirim-uang 100000 ke budi",
        "pay 100 to budi",
        "payment 100 to budi",
        "beli saham abc",
        "buy saham abc",
        "jual saham abc",
        "sell saham abc",
    ] {
        let (class, action) = classify_command(command, &apps);
        assert_eq!(class.label(), "BERISIKO", "{command}");
        let action = action.unwrap_or_else(|| panic!("{command} tanpa aksi"));
        assert_eq!(action.kind(), "money_action", "{command}");
        assert!(matches!(action, Action::MoneyAction { .. }), "{command}");
    }
}

#[test]
fn berkas_internal_semar_lain_ditolak() {
    for path in [
        ".semar-audit.log",
        ".semar-audit.log.1",
        ".semar-voiceprint",
        ".semar-reminders",
        ".semar-privasi",
        ".semar-privasi-epoch",
        ".semar-config",
        ".semar-token",
        ".semar-alias",
        ".SEMAR-AUDIT.LOG",
        "sub/.semar-privasi",
    ] {
        assert!(validate_relative_path(path).is_err(), "{path}");
    }
    let apps = BTreeSet::new();
    for command in [
        "baca .semar-voiceprint",
        "baca .semar-reminders",
        "buat file .semar-privasi palsu",
    ] {
        assert!(parse_command(command, &apps).is_err(), "{command}");
    }
    // Hapus path persis keputusan pemilik: langsung jalan
    // berlabel BERISIKO, bukan gerbang baru.
    let (class, action) = classify_command("hapus berkas .semar-privasi-epoch", &apps);
    assert_eq!(class.label(), "BERISIKO");
    assert!(action.is_some());
}

// Replan nyata: hook Otak AI asli di atas Planner, dijalankan
// lewat loop observasi sungguhan sampai patch-nya tereksekusi.

struct PatchPlanner {
    requests: Mutex<Vec<PatchRequest>>,
}

impl Planner for PatchPlanner {
    fn plan(&self, _request: &semar::mandor::PlanRequest) -> Result<Plan, String> {
        Err("tidak dipakai".into())
    }
    fn patch(&self, request: &PatchRequest) -> Result<PatchResponse, String> {
        self.requests.lock().unwrap().push(request.clone());
        Ok(PatchResponse {
            summary: "fokus ulang".into(),
            steps: vec!["fokus editor".into()],
        })
    }
}

struct Driver {
    executed: Vec<String>,
    outcomes: VecDeque<StepOutcome>,
}

impl LoopDriver for Driver {
    fn is_stopped(&mut self) -> bool {
        false
    }
    fn resolve_action(&mut self, _command: &str, action: &Action) -> Result<Action, String> {
        Ok(action.clone())
    }
    fn execute_step(
        &mut self,
        command: &str,
        _action: &Action,
        _expected_target: &str,
    ) -> StepOutcome {
        self.executed.push(command.to_string());
        self.outcomes
            .pop_front()
            .unwrap_or_else(|| StepOutcome::failed("antrean hasil habis"))
    }
}

fn focus_state(app: &str) -> ObservedState {
    ObservedState {
        windows: Some(vec![WindowSnapshot {
            id: "1".into(),
            app: app.into(),
            title: "judul".into(),
            focused: true,
            bounds: None,
        }]),
        volume: Some(VolumeStatus {
            percent: 50,
            muted: false,
        }),
        ..Default::default()
    }
}

#[test]
fn replan_hook_mandor_nyata_patch_tereksekusi() {
    let dir = temp_dir("replan-nyata");
    let rec = Rec::default();
    let engine = engine_in(&dir, &rec);
    engine.handle_command("mode privasi mati");
    let planner = PatchPlanner {
        requests: Mutex::new(Vec::new()),
    };
    let apps: BTreeSet<String> = ["editor".to_string(), "browser".to_string()]
        .into_iter()
        .collect();
    let hook = MandorReplanHook::new(
        &planner,
        apps.clone(),
        &engine,
        ModelTier::Kecil,
        engine.privacy_state().epoch,
    );
    let obs = || Observation::new(Origin::Desktop, 1_000, vec![]);
    let fail = || {
        StepOutcome::executed(
            "selesai",
            focus_state("browser"),
            focus_state("browser"),
            obs(),
        )
    };
    let ok = StepOutcome::executed(
        "selesai",
        focus_state("browser"),
        focus_state("editor"),
        obs(),
    );
    let mut driver = Driver {
        executed: Vec::new(),
        outcomes: vec![fail(), fail(), fail(), ok].into(),
    };
    let mut receipts = ReceiptStack::new();
    let mut context = ContextState::new();
    let mut next_id = 1u64;
    let report = run_observed_loop_replan(
        "tugas-replan-nyata",
        &["fokus editor".to_string(), "status".to_string()],
        &apps,
        LoopBudget::hard(),
        1_000,
        &mut driver,
        &mut receipts,
        &mut context,
        &mut next_id,
        LoopCarry::default(),
        Some(&hook),
    )
    .unwrap();
    assert_eq!(
        planner.requests.lock().unwrap().len(),
        1,
        "hook nyata terpanggil"
    );
    assert_eq!(report.replans, 1, "{}", report.display());
    assert!(report.completed, "{}", report.display());
    assert!(
        driver
            .executed
            .iter()
            .filter(|c| *c == "fokus editor")
            .count()
            >= 2,
        "patch tereksekusi: {:?}",
        driver.executed
    );
    std::fs::remove_dir_all(&dir).ok();
}

#[test]
fn berhenti_sesudah_awalan_panjang_dan_kontrol() {
    // Kata berhenti sesudah awalan sopan sangat panjang tetap
    // darurat; pemindaian tidak terpotong batas byte.
    let long_prefix = format!("{}stop", "halo ".repeat(400));
    assert!(is_urgent_voice(&long_prefix));
    assert_eq!(prepare_voice_command(&long_prefix).unwrap(), "berhenti");
    // Karakter kontrol/tak terlihat tidak menghalangi darurat.
    assert!(is_urgent_voice("stop\u{1}"));
    assert!(is_urgent_voice("\u{200b}berhenti"));
    // Token raksasa bukan kata berhenti tidak memicu.
    assert!(!is_urgent_voice(&format!("{} stop", "x".repeat(5_000))));
}

#[test]
fn verb_literal_bertanda_baca_kanonik() {
    let apps = BTreeSet::new();
    for (raw, expected) in [
        ("ketik, halo!", "halo!"),
        ("password: Rahasia123!", "Rahasia123!"),
        ("notifikasi, tes!", "tes!"),
    ] {
        let prepared = prepare_voice_command(raw).unwrap();
        let action =
            parse_command(&prepared, &apps).unwrap_or_else(|e| panic!("{raw} -> {prepared}: {e}"));
        match action {
            Action::TypeText { text } | Action::Notify { text } => {
                assert_eq!(text, expected, "{raw}")
            }
            other => panic!("{raw}: {other:?}"),
        }
    }
}

#[test]
fn lisan_label_rahasia_bertanda_baca() {
    for message in [
        "PIN: 1234",
        "OTP-ku: 123456",
        "pass-word: abc",
        "rekening/123456",
    ] {
        let spoken = spoken_summary("BERISIKO", message);
        assert!(spoken.contains("disembunyikan"), "{message} -> {spoken}");
    }
}
