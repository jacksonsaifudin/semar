//! Tes regresi keamanan desktop dan HUD.

use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};
use std::sync::Arc;

use semar::command::{classify_command, validate_https_url};
use semar::desktop::{Desktop, MouseButton, SettingsPage, VolumeAction};
use semar::desktop_state::{
    dangerous_element_name, forbidden_element_app, forbidden_keyboard_class,
    generic_confirmation_name, ElementIdentity, ElementRole, ElementSnapshot,
};
use semar::engine::{Engine, Launcher};
use semar::sandbox::Sandbox;
use semar::server::escape_json;
use semar::voice::normalize_voice_transcript;

struct NullLauncher;
impl Launcher for NullLauncher {
    fn launch_app(&self, _: &Path, _: &[String]) -> Result<(), String> {
        Ok(())
    }
    fn open_url(&self, _: &str) -> Result<(), String> {
        Ok(())
    }
}

/// Kolom berisi "halo" sejak awal; mengetik tidak mengubah apa pun.
struct StaleField;
impl Desktop for StaleField {
    fn keyboard_guard(&self) -> Result<(), String> {
        Ok(())
    }
    fn type_text(&self, _: &str) -> Result<(), String> {
        Ok(())
    }
    fn press_key(&self, _: &str) -> Result<(), String> {
        Ok(())
    }
    fn move_mouse(&self, _: u32, _: u32) -> Result<(), String> {
        Ok(())
    }
    fn click_mouse(&self, _: MouseButton, _: u32, _: Option<(u32, u32)>) -> Result<(), String> {
        Ok(())
    }
    fn scroll(&self, _: i32) -> Result<(), String> {
        Ok(())
    }
    fn focus_app(&self, _: &str) -> Result<(), String> {
        Ok(())
    }
    fn close_app(&self, _: &str) -> Result<(), String> {
        Ok(())
    }
    fn volume(&self, _: VolumeAction) -> Result<(), String> {
        Ok(())
    }
    fn open_settings(&self, _: SettingsPage) -> Result<(), String> {
        Ok(())
    }
    fn elements(&self) -> Result<Vec<ElementSnapshot>, String> {
        Ok(vec![ElementSnapshot {
            snapshot_id: "s".into(),
            element_id: "1".into(),
            app: "firefox".into(),
            window_id: "7".into(),
            role: ElementRole::TextField,
            name: "Nama".into(),
            enabled: true,
            visible: true,
            focused: true,
            bounds: None,
            actions: vec!["set_text".into()],
            value: Some("halo".into()),
        }])
    }
    fn type_in_element(&self, _: &ElementIdentity, _: &str) -> Result<(), String> {
        Ok(())
    }
}

fn engine(tag: &str) -> (Arc<Engine>, PathBuf) {
    let dir = std::env::temp_dir().join(format!("semar-adv-{tag}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    let sandbox = Sandbox::open(&dir).unwrap();
    let engine = Engine::with_desktop(
        sandbox,
        BTreeMap::new(),
        Box::new(NullLauncher),
        Box::new(StaleField),
        120,
    )
    .unwrap();
    (Arc::new(engine), dir)
}

fn class(command: &str) -> &'static str {
    classify_command(command, &BTreeSet::new()).0.label()
}

#[test]
fn f1_url_label_0x_ditolak() {
    for host in ["127.0.0.0x", "0x7f.0x", "0xa9.0xfe.0x.0x"] {
        assert!(
            validate_https_url(&format!("https://{host}/")).is_err(),
            "{host}"
        );
    }
    assert!(validate_https_url("https://example.com/").is_ok());
}

#[cfg(target_os = "macos")]
#[test]
fn f2_keyboard_ditolak_tanpa_pengenal_fokus() {
    assert!(semar::desktop::SystemDesktop.keyboard_guard().is_err());
}

#[test]
fn f3_berkas_bertingkat_bisa_dibuat_dan_dibaca() {
    let (e, dir) = engine("f3");
    std::fs::create_dir(dir.join("sub")).unwrap();
    let pending = e.handle_command("buat file sub/a.txt isi").pending.unwrap();
    e.approve(&pending.hash).unwrap();
    assert!(e.handle_command("baca sub/a.txt").message.contains("isi"));
    let _ = std::fs::remove_dir_all(dir);
}

#[test]
fn f4_peluncur_ditolak() {
    for class_line in [
        r#"WM_CLASS(STRING) = "krunner", "org.kde.krunner""#,
        r#"WM_CLASS(STRING) = "rofi", "Rofi""#,
        r#"WM_CLASS(STRING) = "xterm", "XTerm""#,
    ] {
        assert!(forbidden_keyboard_class(class_line), "{class_line}");
    }
    assert!(!forbidden_keyboard_class(
        r#"WM_CLASS(STRING) = "gedit", "Gedit""#
    ));
    assert_eq!(class("tekan alt+space"), "BLOCK");
    assert_eq!(class("tekan alt+f1"), "BLOCK");
}

#[test]
fn f5_dialog_generik_berkuantor() {
    for name in [
        "Allow All",
        "Allow Once",
        "Selalu Izinkan",
        "Always Allow",
        "Accept all",
        "Trust",
    ] {
        assert!(generic_confirmation_name(name).is_some(), "{name}");
    }
    assert!(generic_confirmation_name("Lihat Semua").is_none());
    // Keputusan pemilik: Run/Jalankan berisiko berizin persis.
    assert!(generic_confirmation_name("Run anyway").is_none());
    assert!(generic_confirmation_name("Jalankan").is_none());
}

#[test]
fn f6_aksara_campuran() {
    // U+057D (Armenia) mirip "u" dan tidak ada di tabel lipatan.
    assert!(dangerous_element_name("Hap\u{057d}s").is_some());
    assert!(dangerous_element_name("Simpan").is_none());
}

#[test]
fn f7_terminal_dan_peluncur_bukan_sasaran_elemen() {
    for app in [
        "wezterm-gui",
        "footclient",
        "com.mitchellh.ghostty",
        "krunner",
    ] {
        assert!(forbidden_element_app(app), "{app}");
    }
}

#[test]
fn f10_berhenti_dengan_kata_sopan() {
    for said in ["tolong berhenti", "Semar, cepat stop!", "eh sudah berhenti"] {
        assert_eq!(
            normalize_voice_transcript(said).unwrap(),
            "berhenti",
            "{said}"
        );
    }
}

/// Hanya menjaga hitungan pencabutan; balapan Reset/Stop sendiri tidak
/// bisa direproduksi deterministik.
#[test]
fn f11_berhenti_mencabut_semua_dan_menghitung_benar() {
    let (e, dir) = engine("f11");
    let a = e.handle_command("buat file a.txt 1").pending.unwrap();
    let _b = e.handle_command("buat file b.txt 2").pending.unwrap();
    assert_eq!(e.emergency_stop(), 2);
    assert!(e.approve(&a.hash).is_err());
    let _ = std::fs::remove_dir_all(dir);
}

#[test]
fn f12_isi_lama_bukan_bukti_ketikan() {
    let (e, dir) = engine("f12");
    let pending = e
        .handle_command("ketik di kolom Nama halo")
        .pending
        .unwrap();
    let message = e.approve(&pending.hash).unwrap();
    assert!(
        message.starts_with("Dijalankan tetapi tidak terverifikasi"),
        "{message}"
    );
    let _ = std::fs::remove_dir_all(dir);
}

#[test]
fn f13_audit_tanpa_nama_berkas() {
    let (e, dir) = engine("f13");
    let pending = e
        .handle_command("buat file gaji-direktur.txt x")
        .pending
        .unwrap();
    e.approve(&pending.hash).unwrap();
    let _ = e.handle_command("baca gaji-direktur.txt");
    let _ = e.handle_command("baca rahasia-lain.txt");
    let audit = std::fs::read_to_string(dir.join(".semar-audit.log")).unwrap();
    assert!(!audit.contains("gaji-direktur"), "{audit}");
    assert!(!audit.contains("rahasia-lain"), "{audit}");
    let _ = std::fs::remove_dir_all(dir);
}

#[test]
fn f14_json_pasangan_surogat() {
    assert_eq!(escape_json("\u{e0001}"), "\"\\udb40\\udc01\"");
}

#[test]
fn f15_peluncur_bukan_aplikasi_izin() {
    for base in ["xdg-terminal-exec", "gio", "gtk-launch", "krunner", "rofi"] {
        let app = semar::engine::AllowApp {
            path: PathBuf::from(format!("/usr/bin/{base}")),
            args: vec![],
        };
        assert!(
            semar::engine::validate_allow_app("peluncur", &app).is_err(),
            "{base}"
        );
    }
}

#[test]
fn shell_berizin_tetapi_wilayah_windows_dan_corpus_tetap_block() {
    // Keputusan pemilik: shell/coding BERISIKO berizin perintah
    // persis, kecuali berkas operasional Windows dan corpus
    // berbahaya tetap BLOCK walau disetujui.
    let apps = BTreeSet::new();
    for command in [
        "terminal cargo build",
        "powershell Get-Date",
        "cmd dir C:\\Users\\Bos",
    ] {
        let (class, _) = classify_command(command, &apps);
        assert_eq!(class.label(), "BERISIKO", "{command}");
    }
    for command in [
        "terminal rm -rf /",
        "powershell Remove-Item -Recurse -Force x",
        "cmd dir C:\\Windows\\System32",
        "powershell dir %windir%\\SysWOW64",
        "terminal cat ~/.ssh/id_rsa",
        "terminal echo password",
        "cmd bcdedit /enum",
    ] {
        let (class, _) = classify_command(command, &apps);
        assert_eq!(class.label(), "BLOCK", "{command}");
    }
    // Nama elemen terminal/shell tidak lagi berbahaya karena
    // namanya; aktivasi tetap berisiko berizin elemen persis.
    assert!(dangerous_element_name("Terminal").is_none());
    assert!(dangerous_element_name("Shell").is_none());
    assert!(dangerous_element_name("Hapus").is_some());
    assert!(dangerous_element_name("Password").is_some());
}

#[test]
fn nama_elemen_berpenanda_milik_berbahaya() {
    for name in ["OTPku", "tokenku", "sandinya", "Seed Phrase", "Kunci API"] {
        assert!(dangerous_element_name(name).is_some(), "{name}");
    }
    for name in ["Pintu", "Bukuku", "Simpan"] {
        assert!(dangerous_element_name(name).is_none(), "{name}");
    }
}
