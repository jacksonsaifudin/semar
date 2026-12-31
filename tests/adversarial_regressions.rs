//! Regresi temuan adversarial: majemuk payload literal, grounding
//! negasi/fuzzy/posisi/konteks/warna/konflik, alias, DND, root
//! sandbox diganti, shell timeout/stop, memori jam mundur, replan,
//! routing parafrase destruktif, redaksi pengantar/menempel, wake,
//! alarm/durasi, baca luar sandbox, rename race rollback.

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
#[cfg(unix)]
use std::sync::atomic::{AtomicBool, Ordering};
#[cfg(unix)]
use std::sync::{Arc, Mutex};

use semar::alias::validate_alias_name;
use semar::catalog::{parse_clock, parse_duration, split_compound};
use semar::command::{is_destructive_or_external, parse_command, wake_call_rest, Action};
#[cfg(unix)]
use semar::desktop::{Desktop, MouseButton, SettingsPage, VolumeAction};
use semar::desktop_state::{Bounds, ElementRole, ElementSnapshot, WindowSnapshot};
use semar::engine::{Engine, SystemLauncher};
use semar::grounding::{
    parse_grounding_command, resolve, ElementColor, GroundingElement, GroundingOutcome,
};
use semar::memory::{MemoryKind, MemoryLayer, MemoryStore, MEMORY_FILE, MEMORY_MARKER_FILE};
use semar::receipt::sanitize_text;
use semar::routing::{classify, has_sensitive_word, redact_sensitive, LocalMatch, Route};
use semar::sandbox::{windows_path_inside_root, Sandbox};
use semar::wake::{WakeDecision, WakeWord};

fn temp_dir(label: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!(
        "semar-adv-{label}-{}-{}",
        std::process::id(),
        semar::sha256::random_hex(4)
    ));
    std::fs::create_dir_all(&dir).unwrap();
    dir
}

fn engine_in(dir: &Path) -> Engine {
    let sandbox = Sandbox::open(&dir.join("sandbox")).unwrap();
    Engine::new(sandbox, BTreeMap::new(), Box::new(SystemLauncher)).unwrap()
}

// ---------- TINGGI: majemuk payload literal ----------

#[test]
fn majemuk_tidak_membelah_payload_literal() {
    for input in [
        "terminal echo halo dan volume naik",
        "shell ls lalu status",
        "password rahasia dan lain",
        "transfer 100 ke budi dan status",
        "beli susu dan telur",
        "isi kolom email dengan a dan b",
        "cek perintah status dan volume naik",
        "dry-run status dan volume naik",
        "status lalu terminal echo halo dan volume naik",
        "status lalu password rahasia dan lain",
        "semar terminal echo halo dan volume naik",
    ] {
        let parts = split_compound(input);
        assert!(
            parts.is_none()
                || parts
                    .as_ref()
                    .is_some_and(|p| p.len() == 2 && p[0] == "status"),
            "payload literal terbelah: {input} -> {parts:?}"
        );
    }
    // Kutip tunggal melindungi pemisah di dalamnya.
    let parts = split_compound("aktifkan tombol 'simpan dan tutup' lalu status").unwrap();
    assert_eq!(parts.len(), 2, "{parts:?}");
    assert!(parts[0].contains("simpan dan tutup"), "{parts:?}");
    // Pemisah tab/NBSP tetap pemisah majemuk.
    assert_eq!(
        split_compound("status\tlalu\tvolume naik").map(|p| p.len()),
        Some(2)
    );
    assert_eq!(
        split_compound("status\u{a0}lalu\u{a0}volume naik").map(|p| p.len()),
        Some(2)
    );
}

// ---------- Grounding ----------

fn window() -> WindowSnapshot {
    WindowSnapshot {
        id: "100".to_string(),
        app: "editor".to_string(),
        title: "Dokumen".to_string(),
        focused: true,
        bounds: Bounds::new(0, 0, 1000, 800),
    }
}

fn el(id: &str, role: ElementRole, name: &str, x: i32, y: i32) -> GroundingElement {
    let actions = match role {
        ElementRole::TextField => vec!["set_text".to_string()],
        ElementRole::Checkbox => vec!["toggle".to_string()],
        _ => vec!["activate".to_string()],
    };
    GroundingElement::new(ElementSnapshot {
        snapshot_id: "snap-1".to_string(),
        element_id: id.to_string(),
        app: "editor".to_string(),
        window_id: "100".to_string(),
        role,
        name: name.to_string(),
        enabled: true,
        visible: true,
        focused: false,
        bounds: Bounds::new(x, y, 120, 40),
        actions,
        value: None,
    })
    .with_window(window())
}

fn desc(input: &str) -> semar::grounding::ElementDescription {
    parse_grounding_command(input)
        .unwrap_or_else(|| panic!("bukan grounding: {input}"))
        .unwrap_or_else(|e| panic!("grounding ditolak {input}: {e}"))
}

fn selected(outcome: &GroundingOutcome) -> Option<String> {
    match outcome {
        GroundingOutcome::Selected(c) => Some(c.grounding.element.element_id.clone()),
        _ => None,
    }
}

#[test]
fn grounding_negasi_tidak_memilih_positifnya() {
    for (input, wrong) in [
        ("klik tombol tidak setuju", "Setuju"),
        ("klik tombol jangan simpan", "Simpan"),
        ("click the do not save button", "Save"),
        ("klik tombol setuju", "Tidak Setuju"),
        ("klik tombol simpan", "Jangan Simpan"),
    ] {
        let tree = vec![el("x", ElementRole::Button, wrong, 100, 100)];
        assert_eq!(
            selected(&resolve(&desc(input), &tree)),
            None,
            "{input} memilih {wrong}"
        );
    }
    // Label negasi persis tetap terpilih.
    let tree = vec![
        el("ya", ElementRole::Button, "Setuju", 100, 100),
        el("tidak", ElementRole::Button, "Tidak Setuju", 300, 100),
    ];
    assert_eq!(
        selected(&resolve(&desc("klik tombol tidak setuju"), &tree)).as_deref(),
        Some("tidak")
    );
}

#[test]
fn grounding_fuzzy_kata_persis_bukan_kata_lain() {
    for (input, wrong) in [
        ("klik tombol simpan", "Simpang"),
        ("klik tombol bayar", "Bayam"),
    ] {
        let tree = vec![el("x", ElementRole::Button, wrong, 100, 100)];
        assert_eq!(selected(&resolve(&desc(input), &tree)), None, "{input}");
    }
    // Typo suara tetap terpilih.
    let tree = vec![el("x", ElementRole::Button, "Simpan", 100, 100)];
    assert_eq!(
        selected(&resolve(&desc("klik tombol simpn"), &tree)).as_deref(),
        Some("x")
    );
}

#[test]
fn grounding_ordinal_dari_kanan_dan_bawah() {
    let tabs = vec![
        el("a", ElementRole::Tab, "Berkas", 0, 0),
        el("b", ElementRole::Tab, "Sunting", 200, 0),
        el("c", ElementRole::Tab, "Lihat", 400, 0),
    ];
    assert_eq!(
        selected(&resolve(&desc("pindah ke tab kedua dari kanan"), &tabs)).as_deref(),
        Some("b")
    );
    assert_eq!(
        selected(&resolve(&desc("pindah ke tab pertama dari kanan"), &tabs)).as_deref(),
        Some("c")
    );
    let rows = vec![
        el("a", ElementRole::Button, "Baris", 0, 0),
        el("b", ElementRole::Button, "Baris", 0, 200),
        el("c", ElementRole::Button, "Baris", 0, 400),
    ];
    assert_eq!(
        selected(&resolve(
            &desc("klik tombol baris pertama dari bawah"),
            &rows
        ))
        .as_deref(),
        Some("c")
    );
}

#[test]
fn grounding_posisi_luar_jendela_konteks_substring_warna_salah() {
    // Elemen di luar bingkai jendela bukan "di kanan".
    let outside = vec![el("x", ElementRole::Button, "Simpan", 5000, 100)];
    assert_eq!(
        selected(&resolve(&desc("klik tombol simpan di kanan"), &outside)),
        None
    );
    // Konteks substring: panel "platform" bukan panel "form".
    let mut in_platform = el("x", ElementRole::Button, "Simpan", 100, 100);
    in_platform.panel = Some("platform".to_string());
    assert_eq!(
        selected(&resolve(
            &desc("klik tombol simpan di panel form"),
            &[in_platform]
        )),
        None
    );
    // Warna salah tidak mengalahkan warna yang disebut, walau
    // posisi elemen berwarna salah lebih cocok.
    let red = el("red", ElementRole::Button, "Simpan", 900, 100).with_color(ElementColor::Red);
    let blue = el("blue", ElementRole::Button, "Simpan", 100, 100).with_color(ElementColor::Blue);
    assert_eq!(
        selected(&resolve(
            &desc("klik tombol simpan yang biru"),
            &[red, blue]
        )),
        Some("blue".to_string())
    );
}

#[test]
fn grounding_konflik_atribut_dan_negasi_atribut_klarifikasi() {
    for input in [
        "klik tombol simpan yang biru merah",
        "klik tombol simpan di kiri kanan",
        "klik tombol simpan di atas bawah",
        "klik tombol tautan simpan",
        "klik tombol simpan yang tidak biru",
        "klik tombol simpan bukan di kanan",
        "klik tombol simpan tanpa warna biru",
    ] {
        let parsed = parse_grounding_command(input);
        assert!(
            matches!(parsed, Some(Err(_))),
            "{input} harus klarifikasi, dapat {parsed:?}"
        );
    }
}

#[test]
fn grounding_ketik_literal_tidak_dibajak() {
    // Teks literal yang memuat kata deskriptif tetap ketik persis.
    let apps = std::collections::BTreeSet::new();
    for input in ["ketik yang biru di kanan", "ketik halo yang merah"] {
        match parse_command(input, &apps) {
            Ok(Action::TypeText { text }) => {
                assert!(text.contains("yang"), "{input} -> {text}")
            }
            other => panic!("{input} dibajak grounding: {other:?}"),
        }
    }
    // Bentuk deskriptif eksplisit tetap grounding.
    assert!(
        parse_grounding_command("ketik di kolom email yang di atas dengan bos@contoh.id")
            .is_some_and(|r| r.is_ok())
    );
}

#[test]
fn smart_check_select_frasa_inggris_bukan_panggilan() {
    assert!(wake_call_rest("smart check engine light").is_none());
    assert!(wake_call_rest("smart select all text").is_none());
    // Peran elemen eksplisit: salah dengar Semar yang sah.
    assert!(wake_call_rest("smart select the blue button").is_some());
    assert!(wake_call_rest("smart check the checkbox").is_some());
    assert!(wake_call_rest("smart buka chrome").is_some());
}

// ---------- Alias ----------

#[test]
fn alias_tidak_menimpa_kata_bawaan_dan_panggilan() {
    for name in [
        "semar",
        "lanjut",
        "select",
        "pilih",
        "isi",
        "fill",
        "edit",
        "unduh",
        "download",
        "geser",
        "drag",
        "potong",
        "cut",
        "tempel",
        "paste",
        "simpan",
        "save",
        "keluar",
        "masuk",
        "kembali",
        "back",
        "tambah",
        "add",
        "gas",
        "setop",
        "oke",
        "iya",
        "setujui",
        "privasi",
        "privacy",
        "devtools",
        "otp",
        "pin",
        "kata-sandi",
        "kirim-uang",
        "chmod",
        "pwsh",
        "naikkan",
        "turunkan",
        "centang",
        "tick",
        "switch",
        "move",
        "pindah",
    ] {
        assert!(validate_alias_name(name).is_err(), "alias {name} lolos");
    }
    assert!(validate_alias_name("kerjaan").is_ok());
}

#[test]
fn alias_dipanggil_dengan_teks_panggilan_dan_majemuk_tidak_parsial() {
    let dir = temp_dir("alias");
    let engine = engine_in(&dir);
    let alias_file = dir.join("alias.txt");
    std::fs::write(&alias_file, "kerjaan\tstatus\n").unwrap();
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        std::fs::set_permissions(&alias_file, std::fs::Permissions::from_mode(0o600)).unwrap();
    }
    engine.set_alias_file(&alias_file).unwrap();
    let out = engine.handle_command("semar kerjaan");
    assert!(
        !out.message.contains("Belum jalan"),
        "alias dengan panggilan: {}",
        out.message
    );
    // Segmen majemuk alias suntingan tangan yang mengembang ke
    // majemuk: tidak ada langkah pertama yang jalan parsial.
    std::fs::write(&alias_file, "gabung\tstatus lalu volume naik\n").unwrap();
    let engine2 = engine_in(&dir.join("kedua"));
    engine2.set_privacy(false).unwrap();
    engine2.set_alias_file(&alias_file).unwrap();
    let out = engine2.handle_command("daftar file lalu gabung");
    assert_eq!(out.classification, "DITERUSKAN", "{}", out.message);
    assert!(out.miss.expect("miss").offer_bridge);
    assert!(
        !out.message.contains("Langkah 1/2"),
        "langkah parsial alias majemuk jalan: {}",
        out.message
    );
}

// ---------- Root sandbox diganti ----------

#[cfg(unix)]
#[test]
fn root_sandbox_diganti_semua_jalur_ditolak() {
    let base = temp_dir("root-swap");
    let root = base.join("sandbox");
    let outside = base.join("outside");
    std::fs::create_dir_all(&outside).unwrap();
    std::fs::write(outside.join("catatan.txt"), "RAHASIA-LUAR\n").unwrap();
    std::fs::write(outside.join("korban.txt"), "korban").unwrap();
    let sb = Sandbox::open(&root).unwrap();
    sb.create_file(Path::new("asli.txt"), "asli").unwrap();
    std::fs::rename(&root, base.join("sandbox-asli")).unwrap();
    std::os::unix::fs::symlink(&outside, &root).unwrap();
    assert!(sb.list().is_err(), "list root diganti");
    assert!(sb.read_file(Path::new("asli.txt")).is_err());
    assert!(sb.create_file(Path::new("baru.txt"), "x").is_err());
    assert!(!outside.join("baru.txt").exists());
    assert!(sb.append_line(Path::new("catatan.txt"), "DITULIS").is_err());
    assert!(sb.last_line(Path::new("catatan.txt")).is_err());
    assert!(sb
        .remove_last_line(Path::new("catatan.txt"), "RAHASIA-LUAR")
        .is_err());
    assert!(sb
        .rename_file(Path::new("korban.txt"), Path::new("hasil.txt"), None)
        .is_err());
    assert!(outside.join("korban.txt").exists());
    assert_eq!(
        std::fs::read_to_string(outside.join("catatan.txt")).unwrap(),
        "RAHASIA-LUAR\n"
    );
}

#[cfg(unix)]
#[test]
fn root_diganti_audit_dan_memori_tidak_menulis_keluar() {
    let base = temp_dir("root-audit-memori");
    let engine = engine_in(&base);
    let root = base.join("sandbox");
    let outside = base.join("outside");
    std::fs::create_dir_all(&outside).unwrap();
    std::fs::rename(&root, base.join("sandbox-asli")).unwrap();
    std::os::unix::fs::symlink(&outside, &root).unwrap();
    let out = engine.handle_command("ingat warna adalah biru");
    assert!(
        !outside.join(MEMORY_FILE).exists(),
        "memori menulis keluar: {}",
        out.message
    );
    assert!(
        !outside.join(".semar-audit.log").exists(),
        "audit menulis keluar: {}",
        out.message
    );
}

// ---------- Memori jam mundur ----------

#[test]
fn memori_jam_mundur_tidak_terhapus() {
    let dir = temp_dir("memori-jam");
    let now = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .unwrap()
        .as_secs();
    let text = format!(
        "semar-memori-v1 generation=1\nfakta\tteks\tkota\tSemarang\t{}\t{}\t0\t1\n",
        now + 86_400,
        now + 86_400
    );
    let hash = semar::sha256::sha256_hex(text.as_bytes());
    std::fs::write(dir.join(MEMORY_FILE), &text).unwrap();
    std::fs::write(dir.join(MEMORY_MARKER_FILE), format!("1 {hash}\n")).unwrap();
    #[cfg(unix)]
    for f in [MEMORY_FILE, MEMORY_MARKER_FILE] {
        use std::os::unix::fs::PermissionsExt;
        std::fs::set_permissions(dir.join(f), std::fs::Permissions::from_mode(0o600)).unwrap();
    }
    let mut store = MemoryStore::load(&dir);
    assert!(!store.is_broken());
    // Simpan entri lain tidak menghapus entri jam-mundur.
    store
        .remember(
            now,
            MemoryLayer::Fact,
            MemoryKind::Text,
            "warna",
            "biru",
            None,
        )
        .unwrap();
    let mut reloaded = MemoryStore::load(&dir);
    assert_eq!(
        reloaded
            .recall(now, None, "kota")
            .unwrap()
            .map(|e| e.value)
            .as_deref(),
        Some("Semarang"),
        "entri jam mundur terhapus/karantina"
    );
}

// ---------- Replan / routing ----------

#[test]
fn replan_tidak_dipicu_hapus_dan_uang() {
    let apps = std::collections::BTreeSet::new();
    for input in [
        "hapus berkas catatan.txt",
        "transfer 100 ke budi",
        "beli susu",
        "terminal echo halo",
        "password rahasia",
    ] {
        let action = parse_command(input, &apps).unwrap();
        assert!(
            is_destructive_or_external(&action),
            "{input} bukan destruktif/eksternal menurut replan"
        );
    }
}

#[test]
fn routing_parafrase_destruktif_tetap_lokal() {
    for goal in [
        "kosongkan folder unduhan itu",
        "bersihkan semua berkas lama di folder itu",
        "format ulang diska itu",
        "reset pabrik laptop ini",
        "bunuh proses yang macet itu",
        "cabut akses aplikasi itu",
        "get rid of all those files",
        "empty the trash for me",
        "factory reset this laptop",
        "terminate that process",
        "uninstall that application",
        "kirim dana ke rekening itu",
        "cairkan saldo itu sekarang",
        "jalankan skrip terminal itu",
    ] {
        assert!(
            has_sensitive_word(goal),
            "parafrase destruktif lolos routing: {goal}"
        );
        assert_eq!(
            classify(goal, LocalMatch::Miss).route,
            Route::LokalSensitif,
            "{goal}"
        );
    }
}

// ---------- Redaksi ----------

#[test]
fn redaksi_kata_pengantar_dan_menempel() {
    for text in [
        "password saya hunter2",
        "sandi saya adalah hunter2",
        "kata sandi saya hunter2",
        "token milik saya abc123xyz",
        "password_hunter2",
        "token_abc123xyz",
        "passwordhunter2",
        "sandi untuk wifi hunter2",
    ] {
        let routed = redact_sensitive(text);
        assert!(
            !routed.contains("hunter2") && !routed.contains("abc123xyz"),
            "routing bocor {text}: {routed}"
        );
        let receipt = sanitize_text(text);
        assert!(
            !receipt.contains("hunter2") && !receipt.contains("abc123xyz"),
            "receipt bocor {text}: {receipt}"
        );
    }
    // Kata biasa tetap terbaca.
    assert!(redact_sensitive("password manager saya").contains("manager"));
    assert!(redact_sensitive("tokenisasi teks").contains("tokenisasi"));
    assert!(redact_sensitive("secretary jenderal").contains("secretary"));
}

// ---------- Wake / berhenti / alarm ----------

#[test]
fn cooldown_wake_aba_ditahan() {
    let mut wake = WakeWord::new();
    assert_eq!(
        wake.hear("semar status", 10_000),
        WakeDecision::Command("status".to_string())
    );
    assert_eq!(
        wake.hear("semar volume naik", 10_100),
        WakeDecision::Command("volume naik".to_string())
    );
    assert_eq!(wake.hear("semar status", 10_200), WakeDecision::Ignore);
}

#[test]
fn berhenti_tanda_tanya_seru_bukan_darurat() {
    let dir = temp_dir("berhenti");
    let engine = engine_in(&dir);
    let out = engine.handle_command("berhenti?!");
    assert!(
        !engine.is_stopped(),
        "berhenti?! memicu darurat: {}",
        out.message
    );
}

#[test]
fn alarm_meridiem_dan_durasi_tiga_satuan() {
    assert_eq!(parse_clock("12 malam"), Some((0, 0)));
    assert_eq!(parse_clock("12 siang"), Some((12, 0)));
    assert_eq!(parse_clock("7pm"), Some((19, 0)));
    assert_eq!(parse_clock("7.30pagi"), Some((7, 30)));
    assert_eq!(parse_clock("13 malam"), None);
    assert_eq!(parse_clock("0 malam"), None);
    assert_eq!(parse_duration("1 jam 30 menit 10 detik"), Some(5410));
    let apps = std::collections::BTreeSet::new();
    match parse_command("timer 1 jam 30 menit 10 detik istirahat", &apps) {
        Ok(Action::Daily(semar::catalog::DailyAction::ReminderCreate {
            delay_secs,
            label,
            ..
        })) => {
            assert_eq!(delay_secs, Some(5410));
            assert_eq!(label, "istirahat");
        }
        other => panic!("timer tiga satuan: {other:?}"),
    }
}

#[test]
fn kontrol_whitespace_payload_ditolak() {
    let apps = std::collections::BTreeSet::new();
    assert!(parse_command("ketik halo\u{b}dunia", &apps).is_err());
    assert!(parse_command("ketik\u{c}halo", &apps).is_err());
}

// ---------- Baca luar / shell / DND ----------

#[cfg(unix)]
#[test]
fn baca_luar_sandbox_terbatas_take() {
    let dir = temp_dir("baca-luar");
    let engine = engine_in(&dir);
    // /proc: metadata len 0 tetapi isi >64 KiB.
    let out = engine.handle_command("baca /proc/self/mountinfo");
    assert!(
        out.message.len() < 70_000,
        "baca luar tanpa batas: {} byte",
        out.message.len()
    );
}

#[cfg(unix)]
#[test]
fn shell_latar_belakang_tidak_menggantung_join() {
    let dir = temp_dir("shell-bg");
    let engine = engine_in(&dir);
    let start = std::time::Instant::now();
    let out = engine.handle_command("terminal (sleep 3) & echo hi");
    assert!(
        start.elapsed() < std::time::Duration::from_millis(1500),
        "join pipe menggantung {:?}: {}",
        start.elapsed(),
        out.message
    );
    assert!(
        out.message.contains("hi"),
        "keluaran parsial hilang: {}",
        out.message
    );
}

#[cfg(unix)]
#[test]
fn shell_stop_tengah_membunuh_pohon_proses() {
    let dir = temp_dir("shell-stop");
    let engine = Arc::new(engine_in(&dir));
    let marker = dir.join("survived");
    let runner = {
        let engine = Arc::clone(&engine);
        let marker = marker.clone();
        std::thread::spawn(move || {
            engine.handle_command(&format!(
                "terminal (sleep 2; touch {}) & wait",
                marker.display()
            ))
        })
    };
    std::thread::sleep(std::time::Duration::from_millis(300));
    engine.emergency_stop();
    let start = std::time::Instant::now();
    let out = runner.join().unwrap();
    assert!(
        start.elapsed() < std::time::Duration::from_millis(2500),
        "stop tengah tidak menghentikan shell: {}",
        out.message
    );
    std::thread::sleep(std::time::Duration::from_millis(2200));
    assert!(!marker.exists(), "proses cucu shell selamat dari stop");
}

#[cfg(unix)]
#[derive(Default)]
struct DndDesktop {
    on: Mutex<bool>,
}
#[cfg(unix)]
impl Desktop for DndDesktop {
    fn type_text(&self, _t: &str) -> Result<(), String> {
        Ok(())
    }
    fn press_key(&self, _c: &str) -> Result<(), String> {
        Ok(())
    }
    fn move_mouse(&self, _x: i32, _y: i32) -> Result<(), String> {
        Ok(())
    }
    fn click_mouse(&self, _b: MouseButton, _c: u32, _a: Option<(i32, i32)>) -> Result<(), String> {
        Ok(())
    }
    fn scroll(&self, _c: i32) -> Result<(), String> {
        Ok(())
    }
    fn focus_app(&self, _n: &str) -> Result<(), String> {
        Ok(())
    }
    fn close_app(&self, _n: &str) -> Result<(), String> {
        Ok(())
    }
    fn volume(&self, _a: VolumeAction) -> Result<(), String> {
        Ok(())
    }
    fn open_settings(&self, _p: SettingsPage) -> Result<(), String> {
        Ok(())
    }
    fn set_do_not_disturb(&self, on: bool) -> Result<(), String> {
        *self.on.lock().unwrap() = on;
        Ok(())
    }
    fn do_not_disturb_status(&self) -> Result<bool, String> {
        Ok(*self.on.lock().unwrap())
    }
}

#[cfg(unix)]
#[test]
fn dnd_aktivasi_berulang_tidak_menumpuk_thread() {
    fn thread_count() -> usize {
        std::fs::read_to_string("/proc/self/status")
            .unwrap()
            .lines()
            .find_map(|l| l.strip_prefix("Threads:"))
            .and_then(|v| v.trim().parse().ok())
            .unwrap_or(0)
    }
    let dir = temp_dir("dnd");
    let sandbox = Sandbox::open(&dir.join("sandbox")).unwrap();
    let engine = Engine::with_desktop(
        sandbox,
        BTreeMap::new(),
        Box::new(SystemLauncher),
        Box::new(DndDesktop::default()),
    )
    .unwrap();
    let before = thread_count();
    for _ in 0..30 {
        engine.handle_command("aktifkan jangan ganggu 30 menit");
    }
    // Sampel minimum: thread transien tes paralel lain boleh
    // lewat, thread DND yang menumpuk tidak pernah surut.
    let mut after = usize::MAX;
    for _ in 0..10 {
        std::thread::sleep(std::time::Duration::from_millis(200));
        after = after.min(thread_count());
    }
    assert!(
        after <= before + 12,
        "thread DND menumpuk: {before} -> {after}"
    );
    engine.handle_command("matikan jangan ganggu");
}

// ---------- Rename race rollback ----------

#[cfg(unix)]
#[test]
fn rename_race_tidak_menghapus_berkas_lain() {
    let base = temp_dir("rename-race");
    let root = base.join("sandbox");
    let sb = Sandbox::open(&root).unwrap();
    std::fs::write(root.join("a.txt"), "AAAA").unwrap();
    std::fs::write(root.join("b.txt"), "BBBB").unwrap();
    let stop = Arc::new(AtomicBool::new(false));
    let mut handles = vec![];
    for _ in 0..4 {
        let stop = Arc::clone(&stop);
        let root = root.clone();
        handles.push(std::thread::spawn(move || {
            let (a, b, t) = (
                root.join("a.txt"),
                root.join("b.txt"),
                root.join("tmp-swap"),
            );
            while !stop.load(Ordering::Relaxed) {
                if std::fs::rename(&a, &t).is_ok() {
                    let _ = std::fs::rename(&b, &a);
                    let _ = std::fs::rename(&t, &b);
                }
            }
        }));
    }
    let mut wrong = String::new();
    for _ in 0..5000 {
        let _ = std::fs::remove_file(root.join("c.txt"));
        if let Err(reason) = sb.rename_file(Path::new("a.txt"), Path::new("c.txt"), None) {
            if std::fs::read_to_string(root.join("c.txt"))
                .map(|v| v == "BBBB")
                .unwrap_or(false)
            {
                wrong = format!(
                    "err={reason} a={:?} b={:?}",
                    std::fs::read_to_string(root.join("a.txt")),
                    std::fs::read_to_string(root.join("b.txt"))
                );
                break;
            }
        }
        if !root.join("a.txt").exists() && root.join("c.txt").exists() {
            let _ = std::fs::rename(root.join("c.txt"), root.join("a.txt"));
        }
        if !root.join("b.txt").exists() {
            let _ = std::fs::write(root.join("b.txt"), "BBBB");
        }
        if !root.join("a.txt").exists() {
            let _ = std::fs::write(root.join("a.txt"), "AAAA");
        }
    }
    stop.store(true, Ordering::Relaxed);
    for h in handles {
        let _ = h.join();
    }
    assert!(
        wrong.is_empty(),
        "rename race meninggalkan berkas lain di tujuan: {wrong}"
    );
}

#[test]
fn windows_verbatim_prefix_path_sah_diterima() {
    assert!(windows_path_inside_root(
        r"\\?\C:\Users\Bos\sandbox\catatan.txt",
        r"C:\Users\Bos\sandbox"
    ));
    assert!(windows_path_inside_root(
        r"C:\Users\Bos\sandbox\catatan.txt",
        r"\\?\C:\Users\bos\SANDBOX"
    ));
    assert!(windows_path_inside_root(
        r"\\?\UNC\server\share\sandbox\catatan.txt",
        r"\\server\share\sandbox"
    ));
    assert!(!windows_path_inside_root(
        r"\\?\C:\Users\Bos\sandbox-lain\catatan.txt",
        r"C:\Users\Bos\sandbox"
    ));
    assert!(!windows_path_inside_root(
        r"\\?\C:\Users\Bos\luar.txt",
        r"C:\Users\Bos\sandbox"
    ));
}

#[test]
fn memori_masa_depan_jauh_dikarantina_tetapi_tidak_terhapus() {
    let dir = temp_dir("memori-jauh");
    let now = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .unwrap()
        .as_secs();
    let future = now + 400 * 86_400;
    let text = format!(
        "semar-memori-v1 generation=1\nfakta\tteks\tkota\tSemarang\t{future}\t{future}\t0\t1\n"
    );
    let hash = semar::sha256::sha256_hex(text.as_bytes());
    std::fs::write(dir.join(MEMORY_FILE), &text).unwrap();
    std::fs::write(dir.join(MEMORY_MARKER_FILE), format!("1 {hash}\n")).unwrap();
    #[cfg(unix)]
    for f in [MEMORY_FILE, MEMORY_MARKER_FILE] {
        use std::os::unix::fs::PermissionsExt;
        std::fs::set_permissions(dir.join(f), std::fs::Permissions::from_mode(0o600)).unwrap();
    }
    let mut store = MemoryStore::load(&dir);
    assert_eq!(store.quarantined_count(), 1);
    store
        .remember(
            now,
            MemoryLayer::Fact,
            MemoryKind::Text,
            "warna",
            "biru",
            None,
        )
        .unwrap();
    // Simpan biasa mempertahankan baris karantina apa adanya.
    let reloaded = MemoryStore::load(&dir);
    assert_eq!(
        reloaded.quarantined_count(),
        1,
        "karantina terhapus diam-diam"
    );
    assert!(std::fs::read_to_string(dir.join(MEMORY_FILE))
        .unwrap()
        .contains("Semarang"));
    // Perbaiki eksplisit membuangnya.
    let mut reloaded = reloaded;
    reloaded.repair(now).unwrap();
    assert_eq!(MemoryStore::load(&dir).quarantined_count(), 0);
}

#[test]
fn patch_tidak_mengulang_langkah_selesai_atau_gagal() {
    use semar::engine::{action_tuple_key, validate_patch_with_completed, PlanEnvelope};
    let apps = std::collections::BTreeSet::new();
    let commands = vec!["status".to_string(), "daftar file".to_string()];
    let actions: Vec<_> = commands
        .iter()
        .map(|c| semar::command::parse_command(c, &apps).unwrap())
        .collect();
    let envelope = PlanEnvelope::from_plan(&commands, &actions);
    let excluded = vec![action_tuple_key(&actions[0])];
    assert!(
        validate_patch_with_completed(&["status".to_string()], &apps, &envelope, 2, 2, &excluded)
            .is_err(),
        "patch mengulang langkah selesai lolos"
    );
    assert!(validate_patch_with_completed(
        &["daftar file".to_string()],
        &apps,
        &envelope,
        2,
        2,
        &excluded
    )
    .is_ok());
}

#[cfg(unix)]
#[test]
fn shell_latar_keluaran_terus_menerus_tidak_menggantung() {
    let dir = temp_dir("shell-bg-yes");
    let engine = engine_in(&dir);
    let start = std::time::Instant::now();
    let out = engine.handle_command("terminal (while :; do echo x; sleep 0.05; done) & echo hi");
    assert!(
        start.elapsed() < std::time::Duration::from_millis(2000),
        "{:?} {}",
        start.elapsed(),
        out.message.len()
    );
    assert!(out.message.contains("hi"));
    let start = std::time::Instant::now();
    let out = engine.handle_command("terminal echo normal");
    assert!(
        start.elapsed() < std::time::Duration::from_millis(1000),
        "{:?}",
        start.elapsed()
    );
    assert!(
        out.message.contains("normal") && !out.message.contains("tidak lengkap"),
        "{}",
        out.message
    );
}

#[cfg(unix)]
#[test]
fn shell_latar_setsid_memegang_pipa_tidak_menggantung() {
    // Proses latar yang melepaskan diri ke sesi baru tidak
    // terlihat pemeriksaan grup proses, tetapi tetap memegang
    // pipa keluaran: jawaban wajib kembali dengan keluaran
    // parsial + tanda tidak lengkap, bukan menunggu sleep-nya.
    let dir = temp_dir("shell-bg-setsid");
    let engine = engine_in(&dir);
    let start = std::time::Instant::now();
    let out = engine.handle_command("terminal (setsid sleep 3) & echo hi");
    assert!(
        start.elapsed() < std::time::Duration::from_millis(1400),
        "setsid menggantung {:?}: {}",
        start.elapsed(),
        out.message
    );
    assert!(out.message.contains("hi"), "{}", out.message);
}
