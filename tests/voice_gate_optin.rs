//! Gerbang suara opt-in pemilik: bawaan Bebas (suara siapa pun
//! jalan, aturan mutlak tanpa izin), hanya
//! SEMAR_VOICE_GATE=terkunci yang menggerbang suara ke sidik
//! suara terdaftar; teks dan berhenti darurat tidak digerbang.
//!
//! Satu-satunya tes di berkas ini karena ia mengubah variabel
//! lingkungan proses; biner tes lain proses terpisah.

use std::collections::BTreeMap;
use std::path::Path;

use semar::engine::{Engine, Launcher};
use semar::sandbox::Sandbox;
use semar::voice::CommandSource;
use semar::voiceprint::FEATURE_DIMS;

struct LauncherDiam;

impl Launcher for LauncherDiam {
    fn launch_app(&self, _path: &Path, _args: &[String]) -> Result<(), String> {
        Ok(())
    }
    fn open_url(&self, _url: &str) -> Result<(), String> {
        Ok(())
    }
}

fn contoh_bos(seed: f64) -> Vec<f64> {
    (0..FEATURE_DIMS)
        .map(|i| ((i as f64) * 0.35 + seed).sin().abs() + 0.2)
        .collect()
}

fn contoh_asing() -> Vec<f64> {
    (0..FEATURE_DIMS)
        .map(|i| ((FEATURE_DIMS - i) as f64 * 0.5).cos().abs() + 0.1)
        .collect()
}

#[test]
fn gerbang_suara_bawaan_bebas_opt_in_terkunci() {
    let dir = std::env::temp_dir().join(format!(
        "semar-voice-gate-{}-{}",
        std::process::id(),
        semar::sha256::random_hex(4)
    ));
    std::fs::create_dir_all(&dir).unwrap();
    let engine = Engine::new(
        Sandbox::open(&dir).unwrap(),
        BTreeMap::new(),
        Box::new(LauncherDiam),
    )
    .unwrap();
    engine
        .enroll_voice(&[contoh_bos(0.0), contoh_bos(0.02), contoh_bos(-0.02)])
        .unwrap();

    // Bawaan tanpa env: suara asing tetap jalan persis seperti
    // sebelumnya, walau sidik suara sudah terdaftar.
    std::env::remove_var("SEMAR_VOICE_GATE");
    let asing = contoh_asing();
    let out = engine.handle_command_features("status", CommandSource::Voice, Some(&asing));
    assert_ne!(out.classification, "GAGAL", "bawaan bebas: {}", out.message);
    assert!(!out.message.contains("tidak cocok"), "{}", out.message);

    // Opt-in terkunci: suara asing ditolak jujur, suara Bos
    // cocok jalan, teks tidak digerbang, berhenti tidak digerbang.
    std::env::set_var("SEMAR_VOICE_GATE", "terkunci");
    let out = engine.handle_command_features("status", CommandSource::Voice, Some(&asing));
    assert_eq!(
        out.classification, "GAGAL",
        "terkunci asing: {}",
        out.message
    );
    assert!(out.message.contains("tidak cocok"), "{}", out.message);

    let bos = contoh_bos(0.01);
    let out = engine.handle_command_features("status", CommandSource::Voice, Some(&bos));
    assert_ne!(out.classification, "GAGAL", "terkunci bos: {}", out.message);

    let out = engine.handle_command_features("status", CommandSource::Text, None);
    assert_ne!(out.classification, "GAGAL", "teks bebas: {}", out.message);

    // Berhenti darurat suara tidak pernah digerbang, walau asing.
    let out = engine.handle_command_features("berhenti", CommandSource::Voice, Some(&asing));
    assert!(
        engine.is_stopped(),
        "berhenti asing tetap jalan: {}",
        out.message
    );
    let out = engine.handle_command_features("reset", CommandSource::Text, None);
    assert!(!engine.is_stopped(), "reset teks: {}", out.message);

    std::env::remove_var("SEMAR_VOICE_GATE");
    let _ = std::fs::remove_dir_all(&dir);
}
