//! Regresi panggilan dan sidik suara.
use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};

use semar::command::parse_command;
use semar::desktop_state::is_hud_title;
use semar::engine::{AllowApp, Engine, Launcher};
use semar::sandbox::{validate_relative_path, Sandbox};
use semar::voice::CommandSource;

struct NoLaunch;
impl Launcher for NoLaunch {
    fn launch_app(&self, _: &Path, _: &[String]) -> Result<(), String> {
        Ok(())
    }
    fn open_url(&self, _: &str) -> Result<(), String> {
        Ok(())
    }
}

fn temp() -> PathBuf {
    let dir = std::env::temp_dir().join(format!("semar-wake-{}", semar::sha256::random_hex(8)));
    std::fs::create_dir_all(&dir).unwrap();
    dir
}

fn engine(dir: &Path) -> Engine {
    Engine::new(
        Sandbox::open(dir).unwrap(),
        BTreeMap::<String, AllowApp>::new(),
        Box::new(NoLaunch),
    )
    .unwrap()
}

#[cfg(unix)]
fn samples() -> Vec<Vec<f64>> {
    let one: Vec<f64> = (0..16).map(|i| if i < 8 { 4.0 } else { 1.0 }).collect();
    vec![one.clone(), one.clone(), one]
}

#[test]
fn judul_hud_dengan_awalan_keadaan_tetap_dikenali() {
    for title in [
        "SEMAR ● Mendengar - Google Chrome",
        "SEMAR ■ Berhenti - Google Chrome",
        "● Mendengar — SEMAR - Google Chrome",
        "■ Berhenti — SEMAR",
    ] {
        assert!(is_hud_title(title), "{title}");
    }
    assert!(!is_hud_title("Semarang - Wikipedia"));
}

#[test]
fn profil_suara_rusak_tidak_menahan_suara() {
    let dir = temp();
    std::fs::write(dir.join(".semar-voiceprint"), "rusak").unwrap();
    let engine = engine(&dir);
    let out = engine.handle_command_features("status", CommandSource::Voice, None);
    assert_eq!(out.classification, "SEPELE", "{}", out.message);
    // Teks dan berhenti tetap jalan; hapus profil bersih.
    assert_eq!(engine.handle_command("status").classification, "SEPELE");
    let out = engine.handle_command_features("berhenti", CommandSource::Voice, None);
    assert_eq!(out.classification, "SEPELE");
    engine.reset();
    engine.clear_voice_profile().unwrap();
    let out = engine.handle_command_features("status", CommandSource::Voice, None);
    assert_eq!(out.classification, "SEPELE");
    let _ = std::fs::remove_dir_all(&dir);
}

#[cfg(unix)]
#[test]
fn daftar_suara_tidak_menulis_lewat_symlink_tmp() {
    let dir = temp();
    let outside = temp();
    let victim = outside.join("korban.txt");
    std::fs::write(&victim, "asli").unwrap();
    std::os::unix::fs::symlink(&victim, dir.join(".semar-voiceprint.tmp")).unwrap();
    engine(&dir).enroll_voice(&samples()).unwrap();
    assert_eq!(std::fs::read_to_string(&victim).unwrap(), "asli");
    let meta = std::fs::symlink_metadata(dir.join(".semar-voiceprint")).unwrap();
    assert!(meta.is_file());
    let _ = std::fs::remove_dir_all(&dir);
    let _ = std::fs::remove_dir_all(&outside);
}

#[test]
fn alias_unicode_berkas_internal_ditolak() {
    for path in [".\u{17f}emar-audit.log", ".\u{17f}emar-voiceprint"] {
        assert!(validate_relative_path(path).is_err(), "{path}");
    }
    assert!(validate_relative_path("catatan-é.txt").is_ok());
}

#[test]
fn ketik_dengan_tab_ditolak() {
    let apps = BTreeSet::new();
    assert!(parse_command("ketik halo\t ", &apps).is_ok());
    assert!(parse_command("ketik a\tb", &apps).is_err());
    assert!(parse_command("ketik di kolom nama a\tb", &apps).is_err());
    assert!(parse_command("ketik halo dunia", &apps).is_ok());
}

#[test]
fn variation_selector_dan_format_tak_terlihat_ditolak() {
    let apps = std::collections::BTreeSet::new();
    for bad in [
        "buat file catatan.txt\u{fe0f} isi",
        "buat file catatan.txt\u{180b} isi",
        "buat file catatan.txt\u{fff9} isi",
        "buat file catatan.txt\u{1d173} isi",
    ] {
        assert!(
            parse_command(bad, &apps).is_err(),
            "seharusnya ditolak: {bad:?}"
        );
    }
}
