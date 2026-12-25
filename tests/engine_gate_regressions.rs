//! Regresi gerbang serial mesin: persetujuan rencana dan langkah
//! loop memegang gerbang melintasi observasi sebelum/sesudah,
//! sidik suara diperiksa ulang otoritatif sesudah gerbang,
//! alamat bridge tepat 127.0.0.1, kunci cooldown dari bentuk
//! ternormalisasi, dan audit penolakan tanpa ciri yang
//! di-rate-limit tanpa menyentuh kunci suara.
//!
//! Tes concurrency memakai desktop palsu yang memblokir di kanal:
//! thread yang seharusnya menunggu gerbang dibuktikan belum
//! selesai selama pemblokir ditahan, lalu dilepas. Semua tunggu
//! ber-timeout supaya kegagalan tidak menggantung suite.

use std::collections::BTreeMap;
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::sync::{mpsc, Arc, Mutex};
use std::time::{Duration, Instant};

use semar::desktop::{Desktop, MouseButton, SettingsPage, VolumeAction};
use semar::desktop_state::{VolumeStatus, WindowSnapshot};
use semar::engine::{AllowApp, Engine, Launcher};
use semar::mandor::MandorConfig;
use semar::sandbox::Sandbox;
use semar::voice::{voice_cooldown_key, CommandSource};
use semar::voiceprint::{VoiceDecision, VoiceGuard, VoiceProfile, FEATURE_DIMS};

const TIMEOUT: Duration = Duration::from_secs(10);
/// Jendela membuktikan thread lain masih menunggu gerbang. Cukup
/// panjang untuk penjadwalan normal; thread yang ditahan gerbang
/// tidak akan selesai berapa pun lamanya, jadi ini tidak flaky
/// untuk kode yang benar.
const STILL_WAITING: Duration = Duration::from_millis(300);

#[derive(Clone)]
struct BlockingDesktop {
    windows_calls: Arc<AtomicUsize>,
    block_windows_on: Arc<Mutex<Option<usize>>>,
    block_type: Arc<AtomicBool>,
    typed: Arc<AtomicUsize>,
    volume: Arc<Mutex<u16>>,
    entered: mpsc::Sender<&'static str>,
    release: Arc<Mutex<mpsc::Receiver<()>>>,
}

impl BlockingDesktop {
    fn new() -> (Self, mpsc::Receiver<&'static str>, mpsc::Sender<()>) {
        let (entered_tx, entered_rx) = mpsc::channel();
        let (release_tx, release_rx) = mpsc::channel();
        (
            Self {
                windows_calls: Arc::new(AtomicUsize::new(0)),
                block_windows_on: Arc::new(Mutex::new(None)),
                block_type: Arc::new(AtomicBool::new(false)),
                typed: Arc::new(AtomicUsize::new(0)),
                volume: Arc::new(Mutex::new(50)),
                entered: entered_tx,
                release: Arc::new(Mutex::new(release_rx)),
            },
            entered_rx,
            release_tx,
        )
    }

    fn wait_release(&self, label: &'static str) {
        let _ = self.entered.send(label);
        // Timeout: tes yang gagal melepas tidak menggantung suite;
        // aksi lanjut dan asersi sesudahnya yang melaporkan gagal.
        let _ = self.release.lock().unwrap().recv_timeout(TIMEOUT);
    }
}

impl Desktop for BlockingDesktop {
    fn keyboard_guard(&self) -> Result<(), String> {
        Ok(())
    }
    fn type_text(&self, _text: &str) -> Result<(), String> {
        self.typed.fetch_add(1, Ordering::SeqCst);
        if self.block_type.load(Ordering::SeqCst) {
            self.wait_release("ketik");
        }
        Ok(())
    }
    fn press_key(&self, _combo: &str) -> Result<(), String> {
        Ok(())
    }
    fn move_mouse(&self, _x: u32, _y: u32) -> Result<(), String> {
        Ok(())
    }
    fn click_mouse(
        &self,
        _button: MouseButton,
        _count: u32,
        _at: Option<(u32, u32)>,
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
    fn volume(&self, action: VolumeAction) -> Result<(), String> {
        let mut volume = self.volume.lock().unwrap();
        match action {
            VolumeAction::Up => *volume += 5,
            VolumeAction::Down => *volume -= 5,
            _ => {}
        }
        Ok(())
    }
    fn open_settings(&self, _page: SettingsPage) -> Result<(), String> {
        Ok(())
    }
    fn windows(&self) -> Result<Vec<WindowSnapshot>, String> {
        let call = self.windows_calls.fetch_add(1, Ordering::SeqCst) + 1;
        if *self.block_windows_on.lock().unwrap() == Some(call) {
            self.wait_release("jendela");
        }
        Ok(vec![WindowSnapshot {
            id: "1".into(),
            app: "editor".into(),
            title: "editor".into(),
            focused: true,
            bounds: None,
        }])
    }
    fn volume_status(&self) -> Result<VolumeStatus, String> {
        Ok(VolumeStatus {
            percent: *self.volume.lock().unwrap(),
            muted: false,
        })
    }
}

struct NoLaunch;
impl Launcher for NoLaunch {
    fn launch_app(&self, _path: &std::path::Path, _args: &[String]) -> Result<(), String> {
        Err("tidak ada aplikasi di tes ini".into())
    }
    fn open_url(&self, _url: &str) -> Result<(), String> {
        Err("tidak ada URL di tes ini".into())
    }
}

fn engine_with(desktop: BlockingDesktop) -> (Arc<Engine>, PathBuf) {
    let dir = std::env::temp_dir().join(format!(
        "semar-gate-{}-{}",
        std::process::id(),
        semar::sha256::random_hex(6)
    ));
    std::fs::create_dir_all(&dir).unwrap();
    let engine = Engine::with_desktop(
        Sandbox::open(&dir).unwrap(),
        BTreeMap::<String, AllowApp>::new(),
        Box::new(NoLaunch),
        Box::new(desktop),
        120,
    )
    .unwrap();
    (Arc::new(engine), dir)
}

fn recv<T>(rx: &mpsc::Receiver<T>, what: &str) -> T {
    rx.recv_timeout(TIMEOUT)
        .unwrap_or_else(|_| panic!("timeout menunggu {what}"))
}

fn assert_still_waiting<T>(rx: &mpsc::Receiver<T>, what: &str) {
    assert!(
        rx.recv_timeout(STILL_WAITING).is_err(),
        "{what} selesai padahal gerbang masih dipegang"
    );
}

/// Jalankan `approve_for_plan` yang observasi jendelanya ke-`block_on`
/// ditahan, buktikan perintah status lain menunggu gerbang, lalu
/// lepas dan buktikan urutan selesainya approve dulu, status
/// sesudahnya.
fn approve_for_plan_blocked_at(block_on: usize) {
    let (desktop, entered, release) = BlockingDesktop::new();
    let (engine, dir) = engine_with(desktop.clone());
    let pending = engine
        .handle_command("ketik halo")
        .pending
        .expect("ketik menunggu persetujuan");
    *desktop.block_windows_on.lock().unwrap() = Some(block_on);

    let (done_tx, done_rx) = mpsc::channel::<&'static str>();
    let approve_engine = engine.clone();
    let approve_done = done_tx.clone();
    let hash = pending.hash.clone();
    let approve_thread = std::thread::spawn(move || {
        let result = approve_engine.approve_for_plan(&hash, "tugas-uji");
        let _ = approve_done.send("approve");
        result
    });
    assert_eq!(recv(&entered, "observasi approve_for_plan"), "jendela");

    let status_engine = engine.clone();
    let status_thread = std::thread::spawn(move || {
        let outcome = status_engine.handle_command("status");
        let _ = done_tx.send("status");
        outcome
    });
    assert_still_waiting(&done_rx, "status di celah approve_for_plan");

    release.send(()).unwrap();
    // Sesudah gerbang lepas urutan kirim kanal tidak dijamin:
    // status bisa selesai dan terkirim sebelum thread approve
    // sempat mengirim. Yang dijamin status menunggu selama
    // observasi ditahan (assert_still_waiting di atas).
    let first = recv(&done_rx, "salah satu selesai");
    let second = recv(&done_rx, "keduanya selesai");
    assert_ne!(first, second);
    let step = approve_thread
        .join()
        .unwrap()
        .expect("approve_for_plan berhasil");
    assert_eq!(desktop.typed.load(Ordering::SeqCst), 1);
    assert_eq!(engine.receipt_count(), 1);
    assert_eq!(step.receipt_id, 1);
    let status = status_thread.join().unwrap();
    assert_eq!(status.classification, "SEPELE");
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn approve_for_plan_gate_melintasi_observasi_sebelum_dan_sesudah() {
    // Panggilan jendela ke-1 = observasi sebelum persetujuan,
    // ke-2 = observasi sesudah eksekusi (sebelum receipt/konteks).
    // Keduanya dulu di luar gerbang.
    approve_for_plan_blocked_at(1);
    approve_for_plan_blocked_at(2);
}

fn execute_step_blocked_at(block_on: usize) {
    let (desktop, entered, release) = BlockingDesktop::new();
    let (engine, dir) = engine_with(desktop.clone());
    *desktop.block_windows_on.lock().unwrap() = Some(block_on);

    let (done_tx, done_rx) = mpsc::channel::<&'static str>();
    let plan_engine = engine.clone();
    let plan_done = done_tx.clone();
    let plan_thread = std::thread::spawn(move || {
        let report =
            plan_engine
                .run_plan_observed("tugas-uji", &["volume naik".to_string()], &mut |_| false);
        let _ = plan_done.send("rencana");
        report
    });
    assert_eq!(recv(&entered, "observasi execute_step"), "jendela");

    let status_engine = engine.clone();
    let status_thread = std::thread::spawn(move || {
        let outcome = status_engine.handle_command("status");
        let _ = done_tx.send("status");
        outcome
    });
    assert_still_waiting(&done_rx, "status di celah execute_step");

    release.send(()).unwrap();
    // Gerbang dipegang per langkah; pencatatan receipt runner
    // sesudah langkah kembali berada di luar gerbang, jadi urutan
    // selesai rencana vs status tidak dijamin — yang dijamin
    // status menunggu selama observasi langkah ditahan.
    let first = recv(&done_rx, "salah satu selesai");
    let second = recv(&done_rx, "keduanya selesai");
    assert_ne!(first, second);
    let report = plan_thread.join().unwrap().expect("rencana jalan");
    assert!(report.completed, "{}", report.display());
    assert_eq!(*desktop.volume.lock().unwrap(), 55);
    assert_eq!(status_thread.join().unwrap().classification, "SEPELE");
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn execute_step_loop_gate_melintasi_observasi_sebelum_dan_sesudah() {
    execute_step_blocked_at(1);
    execute_step_blocked_at(2);
}

#[test]
fn berhenti_preempt_tidak_antre_di_belakang_gate() {
    let (desktop, entered, release) = BlockingDesktop::new();
    let (engine, dir) = engine_with(desktop.clone());
    let pending = engine
        .handle_command("ketik halo")
        .pending
        .expect("ketik menunggu persetujuan");
    desktop.block_type.store(true, Ordering::SeqCst);

    let approve_engine = engine.clone();
    let hash = pending.hash.clone();
    let approve_thread =
        std::thread::spawn(move || approve_engine.approve_for_plan(&hash, "tugas-uji"));
    assert_eq!(recv(&entered, "ketik berjalan"), "ketik");

    // Berhenti darurat menandai berhenti dan mencabut persetujuan
    // tanpa menunggu gerbang yang sedang dipegang eksekusi.
    let stop_engine = engine.clone();
    let stop_thread = std::thread::spawn(move || stop_engine.emergency_stop());
    let deadline = Instant::now() + TIMEOUT;
    while !engine.is_stopped() {
        assert!(Instant::now() < deadline, "preempt berhenti tidak tiba");
        std::thread::sleep(Duration::from_millis(5));
    }

    release.send(()).unwrap();
    let _ = approve_thread.join().unwrap();
    let _ = stop_thread.join().unwrap();
    assert!(engine.is_stopped());
    // Persetujuan yang sama tidak bisa dipakai lagi sesudah berhenti.
    assert!(engine.approve_for_plan(&pending.hash, "tugas-uji").is_err());
    let _ = std::fs::remove_dir_all(&dir);
}

fn bos_sample(seed: f64) -> Vec<f64> {
    (0..FEATURE_DIMS)
        .map(|i| ((i as f64) * 0.35 + seed).sin().abs() + 0.2)
        .collect()
}

fn stranger_sample() -> Vec<f64> {
    (0..FEATURE_DIMS)
        .map(|i| ((FEATURE_DIMS - i) as f64 * 0.5).cos().abs() + 0.1)
        .collect()
}

#[test]
fn suara_diperiksa_ulang_otoritatif_sesudah_gate() {
    let (desktop, entered, release) = BlockingDesktop::new();
    let (engine, dir) = engine_with(desktop.clone());
    engine
        .enroll_voice(&[bos_sample(0.0), bos_sample(0.02), bos_sample(-0.02)])
        .unwrap();

    // Eksekusi teks memegang gerbang selama ketiknya ditahan.
    let pending = engine
        .handle_command("ketik halo")
        .pending
        .expect("ketik menunggu persetujuan");
    desktop.block_type.store(true, Ordering::SeqCst);
    let approve_engine = engine.clone();
    let hash = pending.hash.clone();
    let approve_thread =
        std::thread::spawn(move || approve_engine.approve_for_plan(&hash, "tugas-uji"));
    assert_eq!(recv(&entered, "ketik pemblokir berjalan"), "ketik");

    // Perintah suara Bos lolos pra-cek lalu antre di gerbang.
    let voice_engine = engine.clone();
    let voice_thread = std::thread::spawn(move || {
        voice_engine.handle_command_features(
            "ketik dunia",
            CommandSource::Voice,
            Some(&bos_sample(0.0)),
        )
    });
    // Beri thread suara waktu melewati pra-cek (pekerjaan
    // mikrodetik) sampai antre gerbang sebelum kunci terpasang.
    std::thread::sleep(Duration::from_millis(400));

    // Kegagalan orang asing memasang kunci suara selama perintah
    // Bos masih antre: pra-ceknya yang lama tidak boleh cukup.
    for _ in 0..5 {
        let out = engine.handle_command_features(
            "status",
            CommandSource::Voice,
            Some(&stranger_sample()),
        );
        assert_eq!(out.classification, "BLOCK");
        assert!(out.voice_rejected);
    }

    release.send(()).unwrap();
    approve_thread.join().unwrap().expect("pemblokir selesai");
    let voice = voice_thread.join().unwrap();
    assert_eq!(voice.classification, "BLOCK");
    assert!(voice.voice_rejected);
    assert!(
        voice.message.contains("suara tidak cocok"),
        "{}",
        voice.message
    );
    // Hanya ketik pemblokir yang terjadi; ketik suara tidak jalan.
    assert_eq!(desktop.typed.load(Ordering::SeqCst), 1);
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn alamat_bridge_tepat_127_0_0_1_port_bebas() {
    let token = || Some("token-bridge-12345678901234567890".to_string());
    for ok in [
        "http://127.0.0.1:8791/plan",
        "http://127.0.0.1:1/plan",
        "http://127.0.0.1:65535/plan",
    ] {
        assert!(MandorConfig::parse(ok, token()).is_ok(), "ditolak: {ok}");
    }
    for jahat in [
        "http://[::1]:8791/plan",
        "http://127.0.0.2:8791/plan",
        "http://127.1.2.3:8791/plan",
        "http://[::ffff:127.0.0.1]:8791/plan",
        "http://[::]:8791/plan",
        "http://0.0.0.0:8791/plan",
        "http://localhost:8791/plan",
        "http://127.0.0.1:0/plan",
    ] {
        let err = MandorConfig::parse(jahat, token())
            .err()
            .unwrap_or_else(|| panic!("seharusnya ditolak: {jahat}"));
        assert!(
            err.contains("127.0.0.1"),
            "pesan error harus menyebut alamat yang benar: {err}"
        );
    }
}

#[test]
fn kunci_cooldown_dari_bentuk_ternormalisasi() {
    // Ucapan yang sama dalam varian panggilan/kapital/spasi/tanda
    // baca akhir adalah satu kunci.
    let status = voice_cooldown_key("status");
    for sama in [
        "Semar, STATUS.",
        "hei semar status!",
        "  status  ",
        "OK SEMAR Status?",
        // Tanda Kelvin U+212A lowercase Unicode menjadi k.
        "o\u{212a} semar status",
    ] {
        assert_eq!(voice_cooldown_key(sama), status, "varian: {sama:?}");
    }
    assert_eq!(
        voice_cooldown_key("VOLUME NAIK"),
        voice_cooldown_key("volume naik")
    );
    // İ lowercase Unicode mengembang menjadi i + titik gabungan.
    assert_eq!(
        voice_cooldown_key("ketik \u{130}"),
        voice_cooldown_key("ketik i\u{307}")
    );

    // Perintah berbeda tidak pernah berbagi kunci.
    for beda in [
        "volume turun",
        "daftar file",
        "ketik halo",
        "buat file a.txt hai",
        "status volume",
    ] {
        assert_ne!(voice_cooldown_key(beda), status, "tabrakan: {beda}");
    }
    assert_ne!(
        voice_cooldown_key("ketik halo"),
        voice_cooldown_key("ketik dunia")
    );
    assert_ne!(
        voice_cooldown_key("buat file a.txt hai"),
        voice_cooldown_key("buat file b.txt hai")
    );

    // Gagal normalisasi: hanya pengulangan persis sama yang
    // ter-dobel; varian lain dan perintah sah tidak tertabrak,
    // dan teks mentahnya tidak disimpan di kunci.
    let invalid = voice_cooldown_key("rahasia\u{200b}");
    assert_eq!(invalid, voice_cooldown_key("rahasia\u{200b}"));
    assert!(!invalid.contains("rahasia"));
    assert_ne!(invalid, voice_cooldown_key("rahasia \u{200b}"));
    assert_ne!(invalid, voice_cooldown_key("rahasia"));
    assert_ne!(voice_cooldown_key("Semar"), voice_cooldown_key("semar"));
    let panjang = "a".repeat(5000);
    assert_eq!(voice_cooldown_key(&panjang), voice_cooldown_key(&panjang));
    assert_ne!(
        voice_cooldown_key(&panjang),
        voice_cooldown_key(&format!("{panjang}b"))
    );
}

#[test]
fn tanpa_ciri_audit_rate_limited_tanpa_menyentuh_lockout() {
    let profile =
        VoiceProfile::enroll(&[bos_sample(0.0), bos_sample(0.02), bos_sample(-0.02)]).unwrap();

    // Banjir tanpa ciri: audit pertama langsung, berikutnya tiap
    // 100 terkumpul; tidak pernah terkunci.
    let mut guard = VoiceGuard::new(Some(profile.clone()));
    let mut audits = Vec::new();
    for i in 0..250 {
        let check = guard.check_detailed(None, i);
        assert_eq!(check.decision, VoiceDecision::Rejected);
        assert!(check.missing_features);
        if let Some(count) = check.missing_features_audit {
            audits.push(count);
        }
    }
    assert_eq!(audits, vec![1, 100, 100]);
    assert_eq!(guard.missing_features_total(), 250);
    assert_eq!(
        guard.check(Some(&bos_sample(0.0)), 1_000).0,
        VoiceDecision::Accepted
    );

    // Jendela waktu: sesudah 60 detik audit berikutnya menulis
    // jumlah terkumpul walau sedikit.
    let mut guard = VoiceGuard::new(Some(profile.clone()));
    assert_eq!(
        guard.check_detailed(None, 0).missing_features_audit,
        Some(1)
    );
    assert_eq!(
        guard.check_detailed(None, 1_000).missing_features_audit,
        None
    );
    assert_eq!(
        guard.check_detailed(None, 2_000).missing_features_audit,
        None
    );
    assert_eq!(
        guard.check_detailed(None, 61_000).missing_features_audit,
        Some(3)
    );

    // Tanpa ciri tidak menambah dan tidak mereset kegagalan ciri
    // salah, dan tidak membuka kunci yang sudah terpasang.
    let mut guard = VoiceGuard::new(Some(profile));
    for i in 0..4 {
        assert_eq!(
            guard.check(Some(&stranger_sample()), i * 1_000).0,
            VoiceDecision::Rejected
        );
    }
    for i in 0..500 {
        assert_eq!(
            guard.check_detailed(None, 10_000 + i).decision,
            VoiceDecision::Rejected,
            "tanpa ciri ke-{i} tidak boleh mengunci"
        );
    }
    assert_eq!(
        guard.check(Some(&stranger_sample()), 20_000).0,
        VoiceDecision::LockedOut
    );
    let total_before = guard.missing_features_total();
    let locked = guard.check_detailed(None, 21_000);
    assert_eq!(locked.decision, VoiceDecision::LockedOut);
    assert!(!locked.missing_features);
    assert_eq!(guard.missing_features_total(), total_before);
    assert_eq!(
        guard.check(Some(&bos_sample(0.0)), 200_000).0,
        VoiceDecision::Accepted
    );
}

#[test]
fn tanpa_ciri_banjir_audit_terbatas_respons_tetap() {
    let (desktop, _entered, _release) = BlockingDesktop::new();
    let (engine, dir) = engine_with(desktop);
    engine
        .enroll_voice(&[bos_sample(0.0), bos_sample(0.02), bos_sample(-0.02)])
        .unwrap();

    let mut messages = Vec::new();
    for _ in 0..150 {
        let out = engine.handle_command_features("status", CommandSource::Voice, None);
        assert_eq!(out.classification, "BLOCK");
        assert!(out.voice_rejected);
        messages.push(out.message);
    }
    // Respons identik dan tidak membocorkan hitungan audit.
    assert!(messages.iter().all(|m| m == &messages[0]));
    assert!(!messages[0].contains("missing_features"));

    let log = std::fs::read_to_string(dir.join(".semar-audit.log")).unwrap();
    let rejected: Vec<&str> = log
        .lines()
        .filter(|line| line.contains("event=voiceprint_rejected"))
        .collect();
    assert_eq!(rejected.len(), 2, "audit banjir harus terbatas: {log}");
    assert!(
        rejected[0].contains("missing_features=1"),
        "{}",
        rejected[0]
    );
    assert!(
        rejected[1].contains("missing_features=100"),
        "{}",
        rejected[1]
    );

    // Bos tetap bisa memerintah: banjir tanpa ciri tidak mengunci.
    let out =
        engine.handle_command_features("status", CommandSource::Voice, Some(&bos_sample(0.0)));
    assert_eq!(out.classification, "SEPELE");
    let _ = std::fs::remove_dir_all(&dir);
}
