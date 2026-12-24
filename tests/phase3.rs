//! Tes Fase 3: panggilan "Semar", sidik suara, tray.

use semar::tray::{tray_menu, tray_summary, TrayAction, TrayState};
use semar::voiceprint::{
    normalize_features, similarity, VoiceDecision, VoiceGuard, VoiceProfile, FEATURE_DIMS,
};
use semar::wake::{WakeDecision, WakeState, WakeWord};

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

// ---- wake ----

#[test]
fn wake_command_extracted() {
    let mut w = WakeWord::new();
    assert_eq!(
        w.hear("Semar, status", 0),
        WakeDecision::Command("status".into())
    );
}

#[test]
fn wake_only_opens_window() {
    let mut w = WakeWord::new();
    assert_eq!(w.hear("Semar", 0), WakeDecision::WakeOnly);
    assert_eq!(w.state(), WakeState::Window);
    assert_eq!(
        w.hear("daftar file", 3_000),
        WakeDecision::Command("daftar file".into())
    );
}

#[test]
fn window_expires() {
    let mut w = WakeWord::new();
    w.hear("hei semar", 0);
    assert_eq!(w.hear("status", 9_000), WakeDecision::Ignore);
    assert_eq!(w.state(), WakeState::Armed);
}

#[test]
fn no_wake_no_command() {
    let mut w = WakeWord::new();
    assert_eq!(w.hear("status", 0), WakeDecision::Ignore);
    assert_eq!(w.hear("semarang status", 0), WakeDecision::Ignore);
    assert_eq!(w.hear("semangat pagi", 0), WakeDecision::Ignore);
    assert_eq!(w.hear("semua file", 0), WakeDecision::Ignore);
}

#[test]
fn stop_always_passes() {
    let mut w = WakeWord::new();
    w.set_speaking(true);
    assert_eq!(w.hear("berhenti", 0), WakeDecision::Stop);
    let mut w = WakeWord::new();
    assert_eq!(w.hear("tolong stop", 0), WakeDecision::Stop);
    assert_eq!(w.state(), WakeState::Stopped);
    assert_eq!(w.hear("Semar, status", 1_000), WakeDecision::Ignore);
    w.reset();
    assert_eq!(
        w.hear("Semar, status", 2_000),
        WakeDecision::Command("status".into())
    );
}

#[test]
fn speaking_ignores_self() {
    let mut w = WakeWord::new();
    w.set_speaking(true);
    assert_eq!(w.hear("Semar, status", 0), WakeDecision::Ignore);
    w.set_speaking(false);
    assert_eq!(
        w.hear("Semar, status", 1_000),
        WakeDecision::Command("status".into())
    );
}

#[test]
fn one_command_per_window_and_cooldown() {
    let mut w = WakeWord::new();
    w.hear("Semar", 0);
    assert_eq!(
        w.hear("status", 1_000),
        WakeDecision::Command("status".into())
    );
    assert_eq!(w.hear("daftar file", 2_000), WakeDecision::Ignore);
}

#[test]
fn greeting_and_variant() {
    let mut w = WakeWord::new();
    assert_eq!(
        w.hear("halo semmar, volume naik", 0),
        WakeDecision::Command("volume naik".into())
    );
}

// ---- voiceprint ----

#[test]
fn enroll_and_accept_bos() {
    let profile =
        VoiceProfile::enroll(&[bos_sample(0.0), bos_sample(0.02), bos_sample(-0.02)]).unwrap();
    assert_eq!(profile.samples(), 3);
    let score = profile.score(&bos_sample(0.01)).unwrap();
    assert!(score > 0.95, "score={score}");
}

#[test]
fn enroll_rejects_mixed_voices() {
    let err =
        VoiceProfile::enroll(&[bos_sample(0.0), bos_sample(0.01), stranger_sample()]).unwrap_err();
    assert!(err.contains("tidak saling mirip"), "{err}");
}

#[test]
fn enroll_needs_three() {
    assert!(VoiceProfile::enroll(&[bos_sample(0.0), bos_sample(0.0)]).is_err());
}

#[test]
fn features_validated() {
    assert!(normalize_features(&[0.0; FEATURE_DIMS]).is_err());
    assert!(normalize_features(&[f64::NAN; FEATURE_DIMS]).is_err());
    assert!(normalize_features(&[1.0; 3]).is_err());
    assert!(normalize_features(&[99.0; FEATURE_DIMS]).is_err());
    let a = normalize_features(&bos_sample(0.0)).unwrap();
    assert!((similarity(&a, &a) - 1.0).abs() < 1e-9);
}

#[test]
fn profile_roundtrip_and_tamper() {
    let profile =
        VoiceProfile::enroll(&[bos_sample(0.0), bos_sample(0.02), bos_sample(-0.02)]).unwrap();
    let text = profile.serialize();
    let back = VoiceProfile::deserialize(&text).unwrap();
    assert_eq!(back.samples(), 3);
    let tampered = text.replacen("0.", "9.", 1);
    assert!(VoiceProfile::deserialize(&tampered).is_err());
    assert!(VoiceProfile::deserialize("sampah").is_err());
}

#[test]
fn guard_no_profile_passes() {
    let mut g = VoiceGuard::default();
    assert_eq!(g.check(None, 0).0, VoiceDecision::NoProfile);
}

#[test]
fn guard_rejects_stranger_and_missing() {
    let profile =
        VoiceProfile::enroll(&[bos_sample(0.0), bos_sample(0.02), bos_sample(-0.02)]).unwrap();
    let mut g = VoiceGuard::new(Some(profile));
    assert_eq!(
        g.check(Some(&bos_sample(0.01)), 0).0,
        VoiceDecision::Accepted
    );
    assert_eq!(
        g.check(Some(&stranger_sample()), 1_000).0,
        VoiceDecision::Rejected
    );
    assert_eq!(g.check(None, 2_000).0, VoiceDecision::Rejected);
}

#[test]
fn guard_lockout_after_failures() {
    let profile =
        VoiceProfile::enroll(&[bos_sample(0.0), bos_sample(0.02), bos_sample(-0.02)]).unwrap();
    let mut g = VoiceGuard::new(Some(profile));
    let mut last = VoiceDecision::Rejected;
    for i in 0..5 {
        last = g.check(Some(&stranger_sample()), i * 1_000).0;
    }
    assert_eq!(last, VoiceDecision::LockedOut);
    // Bahkan suara Bos ditahan selama kunci, lalu bebas lagi.
    assert_eq!(
        g.check(Some(&bos_sample(0.0)), 10_000).0,
        VoiceDecision::LockedOut
    );
    assert_eq!(
        g.check(Some(&bos_sample(0.0)), 200_000).0,
        VoiceDecision::Accepted
    );
}

// ---- tray ----

#[test]
fn tray_state_priority() {
    assert_eq!(TrayState::derive(true, 2, true), TrayState::Stopped);
    assert_eq!(
        TrayState::derive(false, 1, true),
        TrayState::PendingApproval
    );
    assert_eq!(TrayState::derive(false, 0, true), TrayState::Listening);
    assert_eq!(TrayState::derive(false, 0, false), TrayState::Idle);
}

#[test]
fn tray_menu_by_state() {
    let idle = tray_menu(TrayState::Idle);
    assert!(idle.contains(&TrayAction::Talk));
    assert!(idle.contains(&TrayAction::EmergencyStop));
    assert!(!idle.contains(&TrayAction::Reset));
    let stopped = tray_menu(TrayState::Stopped);
    assert!(!stopped.contains(&TrayAction::Talk));
    assert!(stopped.contains(&TrayAction::Reset));
    assert_eq!(TrayAction::EmergencyStop.command(), Some("berhenti"));
    assert_eq!(TrayAction::parse("quit"), Some(TrayAction::Quit));
    assert_eq!(TrayAction::parse("shell"), None);
    assert!(tray_summary(TrayState::Idle, 0, true).contains("terdaftar"));
}

// ---- engine integration ----

#[test]
fn engine_voiceprint_gates_voice_not_text_not_stop() {
    use semar::engine::{AllowApp, Engine, Launcher};
    use semar::sandbox::Sandbox;
    use semar::voice::CommandSource;
    use std::collections::BTreeMap;
    use std::path::Path;

    struct NoLaunch;
    impl Launcher for NoLaunch {
        fn launch_app(&self, _p: &Path, _a: &[String]) -> Result<(), String> {
            Ok(())
        }
        fn open_url(&self, _u: &str) -> Result<(), String> {
            Ok(())
        }
    }
    let dir = std::env::temp_dir().join(format!(
        "semar-phase3-{}-{}",
        std::process::id(),
        semar::sha256::random_hex(6)
    ));
    std::fs::create_dir_all(&dir).unwrap();
    let engine = Engine::new(
        Sandbox::open(&dir).unwrap(),
        BTreeMap::<String, AllowApp>::new(),
        Box::new(NoLaunch),
    )
    .unwrap();
    // Tanpa profil: suara jalan.
    let out = engine.handle_command_features("status", CommandSource::Voice, None);
    assert_eq!(out.classification, "SEPELE");
    engine
        .enroll_voice(&[bos_sample(0.0), bos_sample(0.02), bos_sample(-0.02)])
        .unwrap();
    assert!(engine.has_voice_profile());
    // Orang asing / tanpa ciri: ditolak.
    let out =
        engine.handle_command_features("status", CommandSource::Voice, Some(&stranger_sample()));
    assert_eq!(out.classification, "BLOCK");
    let out = engine.handle_command_features("status", CommandSource::Voice, None);
    assert_eq!(out.classification, "BLOCK");
    // Bos: jalan.
    let out =
        engine.handle_command_features("status", CommandSource::Voice, Some(&bos_sample(0.01)));
    assert_eq!(out.classification, "SEPELE");
    // Teks tetap jalan, berhenti selalu jalan.
    let out = engine.handle_command_features("status", CommandSource::Text, None);
    assert_eq!(out.classification, "SEPELE");
    let out = engine.handle_command_features("berhenti", CommandSource::Voice, None);
    assert_eq!(out.classification, "SEPELE");
    engine.reset();
    // Profil bertahan di sandbox, hapus bersih.
    assert!(dir.join(".semar-voiceprint").exists());
    engine.clear_voice_profile().unwrap();
    assert!(!engine.has_voice_profile());
    assert!(!dir.join(".semar-voiceprint").exists());
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn wake_command_closes_window() {
    let mut w = WakeWord::new();
    assert_eq!(
        w.hear("Semar, status", 0),
        WakeDecision::Command("status".into())
    );
    // Ucapan berikutnya tanpa panggilan tidak ikut terproses.
    assert_eq!(w.hear("tutup firefox", 2_000), WakeDecision::Ignore);
}

#[test]
fn voiceprint_file_not_readable_via_command() {
    assert!(semar::sandbox::validate_relative_path(".semar-voiceprint").is_err());
    assert!(semar::sandbox::validate_relative_path(".SEMAR-VOICEPRINT.TMP").is_err());
}
