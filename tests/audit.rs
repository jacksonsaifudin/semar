//! Tes regresi keamanan.
use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};

use semar::command::{classify_command, Classification};
use semar::desktop::{Desktop, MouseButton, SettingsPage, VolumeAction};
use semar::engine::{validate_allow_app, AllowApp, Engine, Launcher};
use semar::sandbox::Sandbox;
use semar::voice::CommandSource::Voice;

struct Null;
impl Launcher for Null {
    fn launch_app(&self, _: &Path, _: &[String]) -> Result<(), String> {
        Ok(())
    }
    fn open_url(&self, _: &str) -> Result<(), String> {
        Ok(())
    }
}

#[derive(Clone, Default)]
struct Rec {
    log: Arc<Mutex<Vec<&'static str>>>,
    terminal: bool,
}
impl Rec {
    fn push(&self, s: &'static str) -> Result<(), String> {
        self.log.lock().unwrap().push(s);
        Ok(())
    }
}
impl Desktop for Rec {
    fn keyboard_guard(&self) -> Result<(), String> {
        if self.terminal {
            Err("terminal".into())
        } else {
            Ok(())
        }
    }
    fn type_text(&self, _: &str) -> Result<(), String> {
        self.push("type")
    }
    fn press_key(&self, _: &str) -> Result<(), String> {
        self.push("key")
    }
    fn move_mouse(&self, _: u32, _: u32) -> Result<(), String> {
        self.push("move")
    }
    fn click_mouse(&self, _: MouseButton, _: u32, _: Option<(u32, u32)>) -> Result<(), String> {
        self.push("click")
    }
    fn scroll(&self, _: i32) -> Result<(), String> {
        self.push("scroll")
    }
    fn focus_app(&self, _: &str) -> Result<(), String> {
        self.push("focus")
    }
    fn close_app(&self, _: &str) -> Result<(), String> {
        self.push("close")
    }
    fn volume(&self, _: VolumeAction) -> Result<(), String> {
        self.push("volume")
    }
    fn open_settings(&self, _: SettingsPage) -> Result<(), String> {
        self.push("settings")
    }
}

fn setup(tag: &str, desk: Rec) -> (Engine, PathBuf) {
    let dir = std::env::temp_dir().join(format!("semar-audit-{tag}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    let sb = Sandbox::open(&dir).unwrap();
    let e = Engine::with_desktop(sb, BTreeMap::new(), Box::new(Null), Box::new(desk));
    (e.unwrap(), dir)
}

#[test]
fn kata_ya_tidak_mengulang_aksi_yang_sudah_jalan() {
    let (e, dir) = setup("batal", Rec::default());
    e.handle_command("buat file lama.txt a");
    e.handle_command("buat file baru.txt b");
    assert!(dir.join("lama.txt").exists(), "langsung jalan tanpa izin");
    assert!(dir.join("baru.txt").exists(), "langsung jalan tanpa izin");
    let out = e.handle_command_source("ya", Voice);
    assert!(out.message.contains("menunggu izin"), "{}", out.message);
}

#[test]
fn klik_langsung_jalan_tanpa_izin() {
    let desk = Rec::default();
    let (e, _) = setup("klik", desk.clone());
    let out = e.handle_command("klik 300 400");
    assert_eq!(out.classification, "BERISIKO", "{}", out.message);
    assert!(desk.log.lock().unwrap().contains(&"click"));
}

#[test]
fn keyboard_di_terminal_berisiko_langsung_jalan() {
    let desk = Rec::default();
    let (e, _) = setup("term", desk.clone());
    let out = e.handle_command_source("ketik rm catatan", Voice);
    assert_eq!(out.classification, "BERISIKO", "{}", out.message);
    let out = e.handle_command("tekan enter");
    assert_eq!(out.classification, "BERISIKO", "{}", out.message);
    assert_eq!(*desk.log.lock().unwrap(), vec!["type", "key"]);
}

#[test]
fn combo_berbahaya_berisiko_karakter_tak_terlihat_klarifikasi() {
    for c in [
        "tekan win+super+l",
        "tekan win+r",
        "tekan shift+alt+f4",
        "tekan alt+f2",
        "tekan ctrl+alt+t",
        "tekan shift+delete",
    ] {
        let (class, _) = classify_command(c, &BTreeSet::new());
        assert_eq!(class, Classification::Risky, "{c:?}");
    }
    for c in [
        "ketik aman\u{e0072}",
        "ketik a\u{3164}b",
        "baca .semar-audit.log.1",
    ] {
        let (class, _) = classify_command(c, &BTreeSet::new());
        assert!(matches!(class, Classification::Clarify(_)), "{c:?}");
    }
}

#[test]
fn terminal_dan_nodejs_boleh_aplikasi_izin_berisiko() {
    for bin in ["xterm", "gnome-terminal", "konsole", "nodejs", "wt.exe"] {
        let app = AllowApp {
            path: PathBuf::from(format!("/nonexistent/{bin}")),
            args: vec![],
        };
        assert!(validate_allow_app("x", &app).is_ok(), "{bin}");
    }
}

#[test]
fn ucapan_ditolak_melucuti_persetujuan_suara() {
    let (e, dir) = setup("voice-gagal", Rec::default());
    e.handle_command("buat file lama.txt a");
    let out = e.handle_command_source("Semar", Voice);
    assert_eq!(out.classification, "KLARIFIKASI");
    e.handle_command_source("ya", Voice);
    assert!(dir.join("lama.txt").exists(), "sudah langsung jalan");
}

#[test]
fn reset_melucuti_persetujuan_suara() {
    let (e, dir) = setup("reset-disarm", Rec::default());
    e.handle_command("buat file lama.txt a");
    e.reset();
    e.handle_command_source("ya", Voice);
    assert!(dir.join("lama.txt").exists(), "sudah langsung jalan");
}

#[test]
fn terminal_lain_boleh_aplikasi_izin() {
    for bin in [
        "iterm2",
        "wezterm-gui",
        "footclient",
        "gnome-terminal-server",
        "terminology",
        "guake",
        "yakuake",
        "tilda",
        "blackbox",
        "contour",
        "rio",
        "warp",
        "sakura",
        "hyper",
        "tabby",
        "cool-retro-term",
        "st-256color",
        "xterm-256color",
        "org.gnome.Console",
    ] {
        let app = AllowApp {
            path: PathBuf::from(format!("/nonexistent/{bin}")),
            args: vec![],
        };
        assert!(validate_allow_app("x", &app).is_ok(), "{bin}");
    }
}

#[test]
fn berhenti_lisan_longgar() {
    let (e, _) = setup("stop", Rec::default());
    e.handle_command_source("Semar berhenti sekarang", Voice);
    assert!(e.is_stopped());
}

#[test]
fn kata_tak_dikenal_tidak_masuk_audit() {
    let (e, dir) = setup("audit", Rec::default());
    e.handle_command("RahasiaBos123");
    let log = std::fs::read_to_string(dir.join(".semar-audit.log")).unwrap();
    assert!(!log.to_lowercase().contains("rahasia"), "{log}");
}

#[test]
fn klik_tengah_dan_peninggi_hak_berisiko() {
    let (class, _) = classify_command("klik tengah", &BTreeSet::new());
    assert_eq!(class, Classification::Risky);
    for bin in ["sudo", "su", "pkexec", "doas", "systemd-run"] {
        let app = AllowApp {
            path: PathBuf::from(format!("/nonexistent/{bin}")),
            args: vec![],
        };
        assert!(validate_allow_app("x", &app).is_ok(), "{bin}");
    }
}
