//! Tes regresi keamanan desktop dan HUD.

use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};
use std::sync::Arc;

use semar::command::{classify_command, validate_url};
use semar::desktop::{Desktop, MouseButton, SettingsPage, VolumeAction};
use semar::desktop_state::{
    dangerous_element_name, generic_confirmation_name, sensitive_element_app, wm_class_unreadable,
    ElementIdentity, ElementRole, ElementSnapshot,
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
    )
    .unwrap();
    (Arc::new(engine), dir)
}

fn class(command: &str) -> &'static str {
    classify_command(command, &BTreeSet::new()).0.label()
}

#[test]
fn f1_url_label_0x_berisiko() {
    for host in ["127.0.0.0x", "0x7f.0x", "0xa9.0xfe.0x.0x"] {
        assert!(validate_url(&format!("https://{host}/")).is_ok(), "{host}");
    }
    assert!(validate_url("https://example.com/").is_ok());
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
    let out = e.handle_command("buat file sub/a.txt isi");
    assert_eq!(out.classification, "BERISIKO", "{}", out.message);
    assert!(e.handle_command("baca sub/a.txt").message.contains("isi"));
    let _ = std::fs::remove_dir_all(dir);
}

#[test]
fn f4_peluncur_terbaca_berisiko() {
    for class_line in [
        r#"WM_CLASS(STRING) = "krunner", "org.kde.krunner""#,
        r#"WM_CLASS(STRING) = "rofi", "Rofi""#,
        r#"WM_CLASS(STRING) = "xterm", "XTerm""#,
    ] {
        assert!(!wm_class_unreadable(class_line), "{class_line}");
    }
    assert!(!wm_class_unreadable(
        r#"WM_CLASS(STRING) = "gedit", "Gedit""#
    ));
    assert_eq!(class("tekan alt+space"), "BERISIKO");
    assert_eq!(class("tekan alt+f1"), "BERISIKO");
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
    // Keputusan pemilik: Run/Jalankan berisiko langsung jalan persis.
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
        assert!(sensitive_element_app(app), "{app}");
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

#[test]
fn f11_berhenti_memblokir_aksi_baru() {
    let (e, dir) = engine("f11");
    e.handle_command("buat file a.txt 1");
    e.handle_command("buat file b.txt 2");
    assert!(dir.join("a.txt").exists(), "langsung jalan tanpa izin");
    assert!(dir.join("b.txt").exists(), "langsung jalan tanpa izin");
    e.emergency_stop();
    let out = e.handle_command("buat file c.txt 3");
    assert_eq!(out.classification, "GAGAL", "{}", out.message);
    assert!(!dir.join("c.txt").exists());
    let _ = std::fs::remove_dir_all(dir);
}

#[test]
fn f12_isi_lama_bukan_bukti_ketikan() {
    let (e, dir) = engine("f12");
    let out = e.handle_command("ketik di kolom Nama halo");
    let message = out.message;
    assert!(
        message.starts_with("Dijalankan tetapi tidak terverifikasi"),
        "{message}"
    );
    let _ = std::fs::remove_dir_all(dir);
}

#[test]
fn f13_audit_tanpa_nama_berkas() {
    let (e, dir) = engine("f13");
    let out = e.handle_command("buat file gaji-direktur.txt x");
    assert_eq!(out.classification, "BERISIKO", "{}", out.message);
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
fn f15_peluncur_boleh_aplikasi_izin() {
    for base in ["xdg-terminal-exec", "gio", "gtk-launch", "krunner", "rofi"] {
        let app = semar::engine::AllowApp {
            path: PathBuf::from(format!("/usr/bin/{base}")),
            args: vec![],
        };
        assert!(
            semar::engine::validate_allow_app("peluncur", &app).is_ok(),
            "{base}"
        );
    }
}

#[test]
fn shell_langsung_jalan_tetapi_wilayah_windows_dan_corpus_tetap_berisiko() {
    // Keputusan pemilik: shell/coding BERISIKO langsung jalan perintah
    // persis, kecuali berkas operasional Windows dan corpus
    // berbahaya berlabel risiko di layar izin.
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
        assert_eq!(class.label(), "BERISIKO", "{command}");
    }
    // Nama elemen terminal/shell tidak lagi berbahaya karena
    // namanya; aktivasi tetap berisiko langsung jalan elemen persis.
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
