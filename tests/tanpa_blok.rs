//! Corpus keputusan pemilik: tidak ada izin sama sekali.
//! Aksi berbahaya yang persis berlabel BERISIKO dan langsung
//! jalan nyata. Yang belum persis adalah KLARIFIKASI, yang gagal
//! teknis adalah GAGAL. Kata panggil Semar terlepas di semua
//! bentuk perintah, dan salah dengar "smart"/"semart" hanya
//! panggilan bila diikuti perintah katalog dikenal.

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};

use semar::command::{classify_command, is_known_command_start};
use semar::desktop::{Desktop, MouseButton, SettingsPage, VolumeAction};
use semar::engine::{AllowApp, Engine, Launcher};
use semar::sandbox::Sandbox;
use semar::voice::{has_wake_prefix, prepare_voice_command, CommandSource};
use semar::wake::WakeWord;

fn temp_dir(label: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!(
        "semar-tanpa-blok-{label}-{}-{}",
        std::process::id(),
        semar::sha256::random_hex(4)
    ));
    std::fs::create_dir_all(&dir).unwrap();
    dir
}

#[derive(Clone, Default)]
struct Rec {
    urls: Arc<Mutex<Vec<String>>>,
    apps: Arc<Mutex<Vec<String>>>,
    typed: Arc<Mutex<Vec<String>>>,
    keys: Arc<Mutex<Vec<String>>>,
    clicks: Arc<Mutex<Vec<String>>>,
}

impl Launcher for Rec {
    fn launch_app(&self, path: &Path, _args: &[String]) -> Result<(), String> {
        self.apps
            .lock()
            .unwrap()
            .push(path.to_string_lossy().into_owned());
        Ok(())
    }
    fn open_url(&self, url: &str) -> Result<(), String> {
        self.urls.lock().unwrap().push(url.to_string());
        Ok(())
    }
}

impl Desktop for Rec {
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
    fn press_key(&self, combo: &str) -> Result<(), String> {
        self.keys.lock().unwrap().push(combo.to_string());
        Ok(())
    }
    fn move_mouse(&self, _x: u32, _y: u32) -> Result<(), String> {
        Ok(())
    }
    fn click_mouse(
        &self,
        button: MouseButton,
        count: u32,
        _at: Option<(u32, u32)>,
    ) -> Result<(), String> {
        self.clicks
            .lock()
            .unwrap()
            .push(format!("{}x{count}", button.label()));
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
    fn volume(&self, _action: VolumeAction) -> Result<(), String> {
        Ok(())
    }
    fn open_settings(&self, _page: SettingsPage) -> Result<(), String> {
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

// ---------- Kata panggil Semar vs Smart ----------

#[test]
fn panggilan_persis_terlepas_semua_bentuk() {
    for raw in [
        "Semar bukakan chrome",
        "semar bukain chrome",
        "SEMAR, jalankan chrome",
        "hei semar status",
        "halo semmar status",
        "semahr naikkan volume",
        "semarrr daftar file",
        "oke semar hapus catatan.txt",
    ] {
        assert!(has_wake_prefix(raw), "{raw}");
        let prepared = prepare_voice_command(raw).unwrap();
        assert!(
            !prepared.to_lowercase().starts_with("semar"),
            "{raw} -> {prepared}"
        );
    }
    // Panggilan sendirian tetap panggilan.
    assert!(has_wake_prefix("Semar"));
    assert_eq!(WakeWord::split_wake("Semar").as_deref(), Some(""));
    assert_eq!(
        WakeWord::split_wake("Semar bukakan chrome").as_deref(),
        Some("bukakan chrome")
    );
}

#[test]
fn smart_kontekstual_hanya_bila_perintah_dikenal() {
    for raw in [
        "smart buka chrome",
        "smart bukakan chrome",
        "smart status",
        "smart naikkan volume",
        "semart hapus catatan.txt",
        "hei smart terminal echo halo",
        "smart devtools",
    ] {
        assert!(has_wake_prefix(raw), "{raw} salah dengar Semar");
    }
    for raw in [
        "smart tv",
        "smart home",
        "be smart",
        "smart",
        "semart",
        "smartphone saya",
        "smart watch baru",
        "semarang kota",
    ] {
        assert!(!has_wake_prefix(raw), "{raw} bukan panggilan");
        assert_eq!(WakeWord::split_wake(raw), None, "{raw}");
    }
}

#[test]
fn semar_bukakan_chrome_jalan_dari_suara_dan_ketik() {
    let dir = temp_dir("bukakan");
    let rec = Rec::default();
    let engine = engine_in(&dir, &rec);
    for raw in ["Semar bukakan chrome", "bukain chrome", "smart buka chrome"] {
        let out = engine.handle_command_source(raw, CommandSource::Voice);
        assert_eq!(out.classification, "SEPELE", "{raw}: {}", out.message);
    }
    assert_eq!(rec.apps.lock().unwrap().len(), 3);
    std::fs::remove_dir_all(&dir).ok();
}

#[test]
fn hud_js_selaras_daftar_perintah_rust() {
    // Daftar kata perintah HUD JS harus subset kata perintah yang
    // dikenal Rust, supaya "smart <kata>" dinilai sama di HUD dan
    // server. Server tetap otoritas pemeriksa ulang.
    let server = include_str!("../src/server.rs");
    // Daftar JS digenerate dari satu sumber Rust, bukan literal
    // tangan: kata yang digenerate persis WAKE_COMMAND_WORDS +
    // kata kerja katalog, dan semuanya dikenal Rust.
    assert!(
        !server.contains("var WAKE_COMMAND_WORDS = ['"),
        "daftar HUD JS kembali literal tangan"
    );
    assert!(server.contains("crate::command::WAKE_COMMAND_WORDS"));
    assert!(server.contains("crate::catalog::CATALOG"));
    let mut words: Vec<&str> = semar::command::WAKE_COMMAND_WORDS.to_vec();
    for entry in semar::catalog::CATALOG {
        for verb in entry.verbs {
            if !words.contains(verb) {
                words.push(verb);
            }
        }
    }
    for word in &words {
        assert!(
            is_known_command_start(word),
            "kata HUD '{word}' tidak dikenal Rust"
        );
    }
    assert!(
        words.len() >= 50,
        "daftar HUD terlalu kecil: {}",
        words.len()
    );
    // Kata yang dulu hilang dari JS tidak boleh hilang lagi.
    for word in [
        "rm", "del", "bash", "rename", "kill", "gas", "alarm", "timer",
    ] {
        assert!(words.contains(&word), "kata '{word}' hilang dari HUD JS");
    }
    // Wake-only HUD hanya panggilan persis, bukan smart/semart.
    assert!(server.contains("isWakeOnly"), "HUD punya wake-only");
    assert!(server.contains("isWakeCall"), "HUD punya wake kontekstual");
}

// ---------- Eksekusi nyata langsung tanpa izin ----------

#[test]
fn hapus_berkas_dan_folder_langsung_jalan() {
    let dir = temp_dir("hapus");
    std::fs::write(dir.join("catatan.txt"), "isi").unwrap();
    std::fs::create_dir_all(dir.join("arsip")).unwrap();
    std::fs::write(dir.join("arsip").join("lama.txt"), "lama").unwrap();
    let rec = Rec::default();
    let engine = engine_in(&dir, &rec);

    let out = engine.handle_command("hapus berkas catatan.txt");
    assert_eq!(out.classification, "BERISIKO", "{}", out.message);
    assert!(
        !dir.join("catatan.txt").exists(),
        "langsung terhapus tanpa izin"
    );

    let out = engine.handle_command("hapus folder rekursif arsip");
    assert_eq!(out.classification, "BERISIKO", "{}", out.message);
    assert!(!dir.join("arsip").exists());
    std::fs::remove_dir_all(&dir).ok();
}

#[test]
fn shell_destruktif_langsung_jalan_pada_target_aman() {
    let dir = temp_dir("shell");
    std::fs::create_dir_all(dir.join("data-uji")).unwrap();
    std::fs::write(dir.join("data-uji").join("x.txt"), "x").unwrap();
    let rec = Rec::default();
    let engine = engine_in(&dir, &rec);
    let out = engine.handle_command("terminal rm -rf data-uji");
    assert_eq!(out.classification, "BERISIKO", "{}", out.message);
    assert!(
        !dir.join("data-uji").exists(),
        "shell langsung jalan tanpa izin"
    );
    std::fs::remove_dir_all(&dir).ok();
}

#[test]
fn url_lokal_langsung_dibuka() {
    let dir = temp_dir("url-lokal");
    let rec = Rec::default();
    let engine = engine_in(&dir, &rec);
    let out = engine.handle_command("buka https://localhost:8080/admin");
    assert_eq!(out.classification, "BERISIKO", "{}", out.message);
    assert_eq!(
        rec.urls.lock().unwrap().as_slice(),
        ["https://localhost:8080/admin"]
    );
    std::fs::remove_dir_all(&dir).ok();
}

#[test]
fn sandi_otp_diketik_persis_audit_tanpa_isi() {
    let dir = temp_dir("sandi");
    let rec = Rec::default();
    let engine = engine_in(&dir, &rec);
    let out = engine.handle_command("password rahasia-contoh-123");
    assert_eq!(out.classification, "BERISIKO", "{}", out.message);
    assert_eq!(rec.typed.lock().unwrap().as_slice(), ["rahasia-contoh-123"]);
    let audit = std::fs::read_to_string(dir.join(".semar-audit.log")).unwrap();
    assert!(!audit.contains("rahasia-contoh-123"), "{audit}");
    std::fs::remove_dir_all(&dir).ok();
}

#[test]
fn uang_berisiko_gagal_jujur_tanpa_kanal() {
    let dir = temp_dir("uang");
    let rec = Rec::default();
    let engine = engine_in(&dir, &rec);
    let out = engine.handle_command("transfer 100000 ke budi");
    assert!(
        out.message.contains("kanal"),
        "{} {}",
        out.classification,
        out.message
    );
    std::fs::remove_dir_all(&dir).ok();
}

#[test]
fn devtools_terminal_combo_klik_tengah_berisiko_langsung_jalan() {
    let dir = temp_dir("combo");
    let rec = Rec::default();
    let engine = engine_in(&dir, &rec);
    for (command, key) in [
        ("devtools", "ctrl+shift+i"),
        ("tekan ctrl+alt+t", "ctrl+alt+t"),
        ("tekan win+r", "win+r"),
    ] {
        let out = engine.handle_command(command);
        assert_eq!(out.classification, "BERISIKO", "{command}: {}", out.message);
        assert!(
            rec.keys.lock().unwrap().contains(&key.to_string()),
            "{command}"
        );
    }
    let out = engine.handle_command("klik tengah");
    assert_eq!(out.classification, "BERISIKO", "{}", out.message);
    assert_eq!(rec.clicks.lock().unwrap().len(), 1);
    std::fs::remove_dir_all(&dir).ok();
}

#[test]
fn tulis_path_windows_operasional_berisiko() {
    // Di mesin non-Windows path ini relatif terhadap sandbox;
    // yang dibuktikan: parser/eksekutor tidak menolak karena
    // wilayah operasionalnya, dan tampilan persis memuat path-nya.
    let (class, action) = classify_command(
        r"tulis berkas C:\Windows\System32\catatan.txt isi",
        &Default::default(),
    );
    assert_eq!(class.label(), "BERISIKO");
    let action = action.expect("aksi tulis");
    assert_eq!(action.kind(), "write_file");
    assert!(action.display_exact().contains(r"C:\Windows\System32"));
}

#[test]
fn baca_absolut_luar_sandbox_langsung_jalan() {
    let dir = temp_dir("baca-luar");
    let outside = temp_dir("baca-luar-target");
    std::fs::write(outside.join("data.txt"), "ISI-LUAR").unwrap();
    let rec = Rec::default();
    let engine = engine_in(&dir, &rec);
    let command = format!("baca {}", outside.join("data.txt").display());
    let out = engine.handle_command(&command);
    assert_eq!(out.classification, "BERISIKO", "{}", out.message);
    assert!(out.message.contains("ISI-LUAR"), "{}", out.message);
    std::fs::remove_dir_all(&dir).ok();
    std::fs::remove_dir_all(&outside).ok();
}

// ---------- Tanpa izin: AI pun langsung jalan ----------

#[test]
fn perintah_persis_hanya_menjalankan_targetnya() {
    let dir = temp_dir("target-persis");
    std::fs::write(dir.join("a.txt"), "a").unwrap();
    std::fs::write(dir.join("b.txt"), "b").unwrap();
    let rec = Rec::default();
    let engine = engine_in(&dir, &rec);
    let out = engine.handle_command("hapus berkas a.txt");
    assert_eq!(out.classification, "BERISIKO", "{}", out.message);
    assert!(!dir.join("a.txt").exists());
    assert!(dir.join("b.txt").exists(), "target lain tidak ikut");
    std::fs::remove_dir_all(&dir).ok();
}

#[test]
fn ai_langkah_berisiko_langsung_jalan() {
    let dir = temp_dir("ai-langsung");
    std::fs::write(dir.join("catatan.txt"), "isi").unwrap();
    let rec = Rec::default();
    let engine = engine_in(&dir, &rec);
    let out = engine.handle_command_source("hapus berkas catatan.txt", CommandSource::AiPlan);
    assert_eq!(out.classification, "BERISIKO", "{}", out.message);
    assert!(
        !dir.join("catatan.txt").exists(),
        "AI langsung jalan tanpa izin"
    );
    std::fs::remove_dir_all(&dir).ok();
}

#[test]
fn tidak_dikenal_diteruskan_bukan_penolakan() {
    let dir = temp_dir("tidak-dikenal");
    let rec = Rec::default();
    let engine = engine_in(&dir, &rec);
    let out = engine.handle_command("perintahngawur xyz");
    assert_eq!(out.classification, "DITERUSKAN", "{}", out.message);
    assert!(out.miss.expect("miss").offer_bridge);
    assert!(!out.message.contains("menunggu izin"));
    std::fs::remove_dir_all(&dir).ok();
}

#[test]
fn terminal_terdaftar_berisiko_di_dispatch_dan_dry_run() {
    let dir = temp_dir("terminal-izin");
    let rec = Rec::default();
    let mut apps = BTreeMap::new();
    apps.insert(
        "terminal".to_string(),
        AllowApp {
            path: PathBuf::from("/bin/sh"),
            args: Vec::new(),
        },
    );
    let engine = Engine::with_desktop(
        Sandbox::open(&dir).unwrap(),
        apps,
        Box::new(rec.clone()),
        Box::new(rec.clone()),
    )
    .unwrap();
    // Dry-run menyebut label yang sama dengan dispatch.
    let cek = engine.handle_command("cek perintah buka terminal");
    assert!(cek.message.contains("BERISIKO"), "{}", cek.message);
    // Ketik: langsung dibuka nyata tanpa izin.
    let out = engine.handle_command("buka terminal");
    assert_eq!(out.classification, "BERISIKO", "{}", out.message);
    assert_eq!(rec.apps.lock().unwrap().len(), 1);
    std::fs::remove_dir_all(&dir).ok();
}
