//! Kasus batas tambahan: wake, suara, tray, push-to-talk,
//! verifikasi postcondition, sidik suara, dan hash. Setiap baris
//! tabel menjadi satu tes sendiri dengan harapan perilaku nyata.

use semar::desktop::VolumeAction;
use semar::desktop_state::{PngInfo, VolumeStatus, WindowSnapshot};
use semar::push_to_talk::{PttEffect, PttEvent, PttState, PushToTalk, StopReason};
use semar::sha256::{constant_time_eq, random_hex, sha256_hex};
use semar::tray::{tray_menu, tray_summary, TrayAction, TrayState};
use semar::verify::{
    check_freshness, verify_close, verify_focus, verify_screenshot, verify_volume, with_freshness,
    Verification,
};
use semar::voice::{has_wake_prefix, is_voice_confirm_word, normalize_voice_transcript};
use semar::voiceprint::{normalize_features, similarity};
use semar::wake::{WakeDecision, WakeState, WakeWord};

macro_rules! wake_split_cases {
    ($($name:ident: $input:expr => $expected:expr;)*) => {
        $(#[test]
        fn $name() {
            assert_eq!(
                WakeWord::split_wake($input).as_deref(),
                $expected,
                "ucapan: {}",
                $input
            );
        })*
    };
}

wake_split_cases! {
    wake_split_persis: "semar status" => Some("status");
    wake_split_koma: "Semar, buka firefox" => Some("buka firefox");
    wake_split_sapaan: "hei semar volume naik" => Some("volume naik");
    wake_split_sapaan_halo: "halo semar daftar file" => Some("daftar file");
    wake_split_varian_semmar: "semmar status" => Some("status");
    wake_split_varian_semahr: "semahr status" => Some("status");
    wake_split_saja: "semar" => Some("");
    wake_split_saja_tanda: "semar!" => Some("");
    wake_split_titik_akhir: "semar status." => Some("status");
    wake_split_tanya_akhir: "semar status?" => Some("status");
    wake_split_semarang_ditolak: "semarang status" => None;
    wake_split_semangat_ditolak: "semangat status" => None;
    wake_split_semua_ditolak: "semua status" => None;
    wake_split_di_tengah_ditolak: "tolong semar status" => None;
    wake_split_kosong: "" => None;
    wake_split_spasi_saja: "   " => None;
    wake_split_sapaan_saja: "hei" => None;
    wake_split_dua_sapaan: "hei halo semar status" => Some("status");
    wake_split_tiga_sapaan: "eh hei halo semar status" => Some("status");
    wake_split_empat_sapaan_ditolak: "eh hei halo woi semar status" => None;
    wake_split_kapital: "SEMAR STATUS" => Some("STATUS");
    wake_split_titik_dua: "semar: status" => Some("status");
}

macro_rules! wake_hear_cases {
    ($($name:ident: $input:expr => $stop:expr;)*) => {
        $(#[test]
        fn $name() {
            let mut wake = WakeWord::new();
            let decision = wake.hear($input, 1_000);
            assert_eq!(decision == WakeDecision::Stop, $stop, "ucapan: {}", $input);
        })*
    };
}

wake_hear_cases! {
    wake_stop_persis: "berhenti" => true;
    wake_stop_tolong: "tolong berhenti" => true;
    wake_stop_eh: "eh berhenti" => true;
    wake_stop_semar: "semar berhenti" => true;
    wake_stop_inggris: "stop" => true;
    wake_stop_setop: "setop" => true;
    wake_stop_bukan_di_awal: "jangan berhenti" => false;
    wake_stop_status_bukan: "semar status" => false;
}

#[test]
fn wake_jendela_tepat_batas_masih_terbuka() {
    let mut wake = WakeWord::new();
    assert_eq!(wake.hear("semar", 0), WakeDecision::WakeOnly);
    assert_eq!(wake.state(), WakeState::Window);
    assert_eq!(
        wake.hear("status", 8_000),
        WakeDecision::Command("status".to_string())
    );
}

#[test]
fn wake_jendela_lewat_batas_tertutup() {
    let mut wake = WakeWord::new();
    assert_eq!(wake.hear("semar", 0), WakeDecision::WakeOnly);
    assert_eq!(wake.hear("status", 8_001), WakeDecision::Ignore);
    assert_eq!(wake.state(), WakeState::Armed);
}

#[test]
fn wake_reset_membuka_kunci_berhenti() {
    let mut wake = WakeWord::new();
    wake.emergency_stop();
    assert_eq!(wake.hear("semar status", 0), WakeDecision::Ignore);
    wake.reset();
    assert_eq!(
        wake.hear("semar status", 0),
        WakeDecision::Command("status".to_string())
    );
}

#[test]
fn wake_berhenti_saat_bicara_tetap_lolos() {
    let mut wake = WakeWord::new();
    wake.set_speaking(true);
    assert_eq!(wake.hear("semar status", 0), WakeDecision::Ignore);
    assert_eq!(wake.hear("berhenti", 0), WakeDecision::Stop);
    assert_eq!(wake.state(), WakeState::Stopped);
}

macro_rules! approval_word_cases {
    ($($name:ident: $input:expr => $expected:expr;)*) => {
        $(#[test]
        fn $name() {
            assert_eq!(is_voice_confirm_word($input), $expected, "ucapan: {}", $input);
        })*
    };
}

approval_word_cases! {
    suara_setujui: "setujui" => true;
    suara_ya: "ya" => true;
    suara_oke_jalankan: "oke jalankan" => true;
    suara_gas: "gas" => true;
    suara_approve: "approve" => true;
    suara_kosong: "" => false;
    suara_perintah_lain: "ya buka firefox" => false;
    suara_empat_kata: "ya oke gas jalankan" => false;
    suara_tidak: "tidak" => false;
    suara_batal: "batalkan" => false;
}

macro_rules! normalize_cases {
    ($($name:ident: $input:expr => $expected:expr;)*) => {
        $(#[test]
        fn $name() {
            assert_eq!(
                normalize_voice_transcript($input).ok().as_deref(),
                $expected,
                "transkrip: {}",
                $input
            );
        })*
    };
}

normalize_cases! {
    norm_biasa: "status" => Some("status");
    norm_panggilan: "semar status" => Some("status");
    norm_spasi_berlebih: "semar   volume   naik" => Some("volume naik");
    norm_titik_akhir: "semar status." => Some("status");
    norm_berhenti_sopan: "tolong berhenti" => Some("berhenti");
    norm_berhenti_eh: "eh berhenti" => Some("berhenti");
    norm_panggilan_saja_ditolak: "semar" => None;
    norm_kosong_ditolak: "" => None;
    norm_kontrol_ditolak: "status\u{0007}" => None;
    norm_zero_width_ditolak: "sta\u{200b}tus" => None;
}

macro_rules! wake_prefix_cases {
    ($($name:ident: $input:expr => $expected:expr;)*) => {
        $(#[test]
        fn $name() {
            assert_eq!(has_wake_prefix($input), $expected, "ucapan: {}", $input);
        })*
    };
}

wake_prefix_cases! {
    awalan_semar: "semar status" => true;
    awalan_semar_koma: "semar, status" => true;
    awalan_hei_semar: "hei semar status" => true;
    awalan_semarang: "semarang status" => false;
    awalan_tanpa: "status" => false;
    awalan_semar_saja: "semar" => true;
}

macro_rules! tray_derive_cases {
    ($($name:ident: $stopped:expr, $listening:expr => $expected:expr;)*) => {
        $(#[test]
        fn $name() {
            assert_eq!(TrayState::derive($stopped, $listening), $expected);
        })*
    };
}

tray_derive_cases! {
    tray_diam: false, false => TrayState::Idle;
    tray_mendengar: false, true => TrayState::Listening;
    tray_berhenti_menang_semua: true, true => TrayState::Stopped;
    tray_berhenti_saja: true, false => TrayState::Stopped;
}

#[test]
fn tray_menu_berhenti_tanpa_bicara_ada_reset() {
    let menu = tray_menu(TrayState::Stopped);
    assert!(!menu.contains(&TrayAction::Talk));
    assert!(menu.contains(&TrayAction::Reset));
    assert!(!menu.contains(&TrayAction::EmergencyStop));
}

#[test]
fn tray_menu_aktif_ada_bicara_dan_berhenti() {
    let menu = tray_menu(TrayState::Idle);
    assert!(menu.contains(&TrayAction::Talk));
    assert!(menu.contains(&TrayAction::EmergencyStop));
    assert!(!menu.contains(&TrayAction::Reset));
}

macro_rules! tray_parse_cases {
    ($($name:ident: $input:expr => $expected:expr;)*) => {
        $(#[test]
        fn $name() {
            assert_eq!(TrayAction::parse($input), $expected);
        })*
    };
}

tray_parse_cases! {
    tray_parse_open: "open" => Some(TrayAction::OpenHud);
    tray_parse_talk: "talk" => Some(TrayAction::Talk);
    tray_parse_stop: "stop" => Some(TrayAction::EmergencyStop);
    tray_parse_quit: "quit" => Some(TrayAction::Quit);
    tray_parse_asing: "shell" => None;
    tray_parse_kosong: "" => None;
    tray_parse_kapital: "STOP" => None;
}

#[test]
fn tray_ringkasan_tanpa_data_sensitif() {
    let text = tray_summary(TrayState::Idle, true);
    assert!(text.contains("tanpa izin"));
    assert!(text.contains("sidik suara: terdaftar"));
}

#[test]
fn ptt_tekan_lepas_normal() {
    let mut ptt = PushToTalk::default();
    assert_eq!(ptt.handle(PttEvent::Press, 0), PttEffect::StartListening);
    assert!(ptt.is_listening());
    assert_eq!(
        ptt.handle(PttEvent::Release, 500),
        PttEffect::StopListening(StopReason::Released)
    );
    assert_eq!(ptt.state(), PttState::Idle);
}

#[test]
fn ptt_tekan_berulang_diabaikan() {
    let mut ptt = PushToTalk::default();
    ptt.handle(PttEvent::Press, 0);
    assert_eq!(ptt.handle(PttEvent::Press, 100), PttEffect::Ignored);
    assert!(ptt.is_listening());
}

#[test]
fn ptt_pantulan_sesudah_lepas_diabaikan() {
    let mut ptt = PushToTalk::default();
    ptt.handle(PttEvent::Press, 0);
    ptt.handle(PttEvent::Release, 500);
    assert_eq!(ptt.handle(PttEvent::Press, 550), PttEffect::Ignored);
    assert_eq!(ptt.handle(PttEvent::Press, 700), PttEffect::StartListening);
}

#[test]
fn ptt_batas_maksimum_berhenti_sendiri() {
    let mut ptt = PushToTalk::default();
    ptt.handle(PttEvent::Press, 0);
    assert_eq!(ptt.handle(PttEvent::Tick, 29_999), PttEffect::None);
    assert_eq!(
        ptt.handle(PttEvent::Tick, 30_000),
        PttEffect::StopListening(StopReason::Timeout)
    );
}

#[test]
fn ptt_berhenti_darurat_mengunci_sampai_reset() {
    let mut ptt = PushToTalk::default();
    ptt.handle(PttEvent::Press, 0);
    assert_eq!(
        ptt.handle(PttEvent::Stop, 100),
        PttEffect::StopListening(StopReason::Emergency)
    );
    assert_eq!(ptt.handle(PttEvent::Press, 200), PttEffect::Ignored);
    assert_eq!(ptt.handle(PttEvent::Reset, 300), PttEffect::ResetDone);
    assert_eq!(ptt.handle(PttEvent::Press, 400), PttEffect::StartListening);
}

#[test]
fn ptt_reset_saat_diam_diabaikan() {
    let mut ptt = PushToTalk::default();
    assert_eq!(ptt.handle(PttEvent::Reset, 0), PttEffect::Ignored);
}

#[test]
fn ptt_lepas_saat_diam_diabaikan() {
    let mut ptt = PushToTalk::default();
    assert_eq!(ptt.handle(PttEvent::Release, 0), PttEffect::Ignored);
}

#[test]
fn ptt_lama_mendengar() {
    let mut ptt = PushToTalk::default();
    assert_eq!(ptt.listening_for_ms(1_000), 0);
    ptt.handle(PttEvent::Press, 1_000);
    assert_eq!(ptt.listening_for_ms(1_750), 750);
    assert_eq!(ptt.listening_for_ms(500), 0);
}

fn window(app: &str, focused: bool) -> WindowSnapshot {
    WindowSnapshot {
        id: "1".to_string(),
        app: app.to_string(),
        title: "judul".to_string(),
        focused,
        bounds: None,
    }
}

macro_rules! freshness_cases {
    ($($name:ident: $taken:expr, $now:expr, $max:expr => $verified:expr;)*) => {
        $(#[test]
        fn $name() {
            assert_eq!(check_freshness($taken, $now, $max).is_verified(), $verified);
        })*
    };
}

freshness_cases! {
    segar_tepat: 1_000, 1_000, 500 => true;
    segar_di_batas: 1_000, 1_500, 500 => true;
    segar_lewat_batas: 1_000, 1_501, 500 => false;
    segar_waktu_mundur: 2_000, 1_000, 500 => false;
    segar_nol_batas: 5, 5, 0 => true;
    segar_nol_batas_lewat: 5, 6, 0 => false;
}

#[test]
fn basi_mengalahkan_isi_terverifikasi() {
    let result = with_freshness(
        Verification::Unverified("basi".to_string()),
        Verification::Verified("isi".to_string()),
    );
    assert!(!result.is_verified());
}

#[test]
fn segar_meneruskan_isi() {
    let result = with_freshness(
        Verification::Verified("segar".to_string()),
        Verification::Verified("isi".to_string()),
    );
    assert!(result.is_verified());
    assert!(result.describe().starts_with("Terverifikasi:"));
}

#[test]
fn fokus_benar_terverifikasi() {
    let windows = [window("firefox", true), window("gedit", false)];
    assert!(verify_focus(Some(&windows), "firefox").is_verified());
}

#[test]
fn fokus_salah_tidak_terverifikasi() {
    let windows = [window("gedit", true)];
    assert!(!verify_focus(Some(&windows), "firefox").is_verified());
}

#[test]
fn fokus_tidak_ada_tidak_terverifikasi() {
    let windows = [window("firefox", false)];
    assert!(!verify_focus(Some(&windows), "firefox").is_verified());
}

#[test]
fn fokus_ganda_tidak_terverifikasi() {
    let windows = [window("firefox", true), window("firefox", true)];
    assert!(!verify_focus(Some(&windows), "firefox").is_verified());
}

#[test]
fn fokus_snapshot_hilang_tidak_terverifikasi() {
    assert!(!verify_focus(None, "firefox").is_verified());
}

#[test]
fn tutup_hilang_terverifikasi() {
    let windows = [window("gedit", true)];
    assert!(verify_close(Some(&windows), "firefox").is_verified());
}

#[test]
fn tutup_masih_ada_tidak_terverifikasi() {
    let windows = [window("firefox", false)];
    assert!(!verify_close(Some(&windows), "firefox").is_verified());
}

#[test]
fn tutup_snapshot_hilang_tidak_terverifikasi() {
    assert!(!verify_close(None, "firefox").is_verified());
}

fn vol(percent: u16, muted: bool) -> Option<VolumeStatus> {
    Some(VolumeStatus { percent, muted })
}

macro_rules! volume_cases {
    ($($name:ident: $before:expr, $after:expr, $action:expr => $verified:expr;)*) => {
        $(#[test]
        fn $name() {
            assert_eq!(verify_volume($before, $after, $action).is_verified(), $verified);
        })*
    };
}

volume_cases! {
    volume_naik_terlihat: vol(40, false), vol(50, false), VolumeAction::Up => true;
    volume_naik_tidak_terlihat: vol(40, false), vol(40, false), VolumeAction::Up => false;
    volume_naik_malah_turun: vol(40, false), vol(30, false), VolumeAction::Up => false;
    volume_turun_terlihat: vol(40, false), vol(30, false), VolumeAction::Down => true;
    volume_turun_di_nol: vol(0, false), vol(0, false), VolumeAction::Down => false;
    volume_bisu_terlihat: vol(40, false), vol(40, true), VolumeAction::Mute => true;
    volume_bisu_gagal: vol(40, false), vol(40, false), VolumeAction::Mute => false;
    volume_nyala_terlihat: vol(40, true), vol(40, false), VolumeAction::Unmute => true;
    volume_nyala_gagal: vol(40, true), vol(40, true), VolumeAction::Unmute => false;
    volume_toggle_berbalik: vol(40, false), vol(40, true), VolumeAction::MuteToggle => true;
    volume_toggle_tetap: vol(40, false), vol(40, false), VolumeAction::MuteToggle => false;
    volume_snapshot_hilang: None, vol(40, false), VolumeAction::Up => false;
}

#[test]
fn tangkapan_ukuran_persis_terverifikasi() {
    let info = PngInfo {
        width: 800,
        height: 600,
        byte_len: 1234,
    };
    assert!(verify_screenshot(&info, Some(1234)).is_verified());
    assert!(!verify_screenshot(&info, Some(1233)).is_verified());
    assert!(!verify_screenshot(&info, None).is_verified());
}

macro_rules! sha_cases {
    ($($name:ident: $input:expr => $expected:expr;)*) => {
        $(#[test]
        fn $name() {
            assert_eq!(sha256_hex($input), $expected);
        })*
    };
}

sha_cases! {
    sha_kosong: b"" => "e3b0c44298fc1c149afbf4c8996fb92427ae41e4649b934ca495991b7852b855";
    sha_abc: b"abc" => "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad";
    sha_semar_beda_dari_kosong: b"semar" => "a03146caeaaada43c8759ca9b8c300acbe4e0954428a8457a96c13545c6b7ece";
}

#[test]
fn sha_berbeda_untuk_input_berbeda() {
    assert_ne!(sha256_hex(b"semar"), sha256_hex(b"semar "));
    assert_eq!(sha256_hex(b"semar").len(), 64);
}

#[test]
fn banding_konstan_waktu() {
    assert!(constant_time_eq(b"abc", b"abc"));
    assert!(!constant_time_eq(b"abc", b"abd"));
    assert!(!constant_time_eq(b"abc", b"abcd"));
    assert!(constant_time_eq(b"", b""));
}

#[test]
fn acak_hex_panjang_dan_karakter() {
    let value = random_hex(16);
    assert_eq!(value.len(), 32);
    assert!(value.chars().all(|c| c.is_ascii_hexdigit()));
    assert_ne!(random_hex(16), random_hex(16));
}

#[test]
fn fitur_suara_normalisasi_panjang() {
    let raw: Vec<f64> = (0..16)
        .map(|i| i as f64 / 4.0 + if i == 5 { 0.8 } else { 0.0 })
        .collect();
    let features = normalize_features(&raw).unwrap();
    assert_eq!(features.len(), 16);
    let norm: f64 = features.iter().map(|v| v * v).sum::<f64>().sqrt();
    assert!((norm - 1.0).abs() < 1e-9);
}

#[test]
fn fitur_suara_dimensi_salah_ditolak() {
    assert!(normalize_features(&[1.0; 15]).is_err());
    assert!(normalize_features(&[1.0; 17]).is_err());
    assert!(normalize_features(&[]).is_err());
}

#[test]
fn fitur_suara_nol_dan_nan_ditolak() {
    assert!(normalize_features(&[0.0; 16]).is_err());
    let mut raw = vec![1.0; 16];
    raw[3] = f64::NAN;
    assert!(normalize_features(&raw).is_err());
    raw[3] = f64::INFINITY;
    assert!(normalize_features(&raw).is_err());
}

#[test]
fn kemiripan_suara_identik_satu() {
    let ramp: Vec<f64> = (0..16)
        .map(|i| i as f64 / 4.0 + if i == 5 { 0.8 } else { 0.0 })
        .collect();
    let a = normalize_features(&ramp).unwrap();
    assert!((similarity(&a, &a) - 1.0).abs() < 1e-9);
}

#[test]
fn kemiripan_suara_berbeda_lebih_rendah() {
    let mut first = vec![0.0; 16];
    first[0] = 1.0;
    let mut second = vec![0.0; 16];
    second[1] = 1.0;
    let a = normalize_features(&first).unwrap();
    let b = normalize_features(&second).unwrap();
    assert!(similarity(&a, &b).abs() < 1e-9);
}

macro_rules! classify_extra_cases {
    ($($name:ident: $input:expr => $label:expr;)*) => {
        $(#[test]
        fn $name() {
            let allow: std::collections::BTreeSet<String> =
                ["firefox".to_string(), "gedit".to_string()].into_iter().collect();
            let (classification, action) = semar::command::classify_command($input, &allow);
            assert_eq!(classification.label(), $label, "perintah: {}", $input);
            assert_eq!(action.is_some(), $label != "KLARIFIKASI");
        })*
    };
}

classify_extra_cases! {
    kelas_status_volume: "status volume" => "SEPELE";
    kelas_volume_toggle: "volume toggle" => "SEPELE";
    kelas_volume_nyala: "volume nyala" => "SEPELE";
    kelas_pengaturan_umum: "pengaturan" => "SEPELE";
    kelas_pengaturan_privasi: "pengaturan privasi" => "SEPELE";
    kelas_pengaturan_asing: "pengaturan kamera" => "KLARIFIKASI";
    kelas_gulir_batas_atas: "gulir atas 20" => "SEPELE";
    kelas_gulir_nol: "gulir bawah 0" => "KLARIFIKASI";
    kelas_gulir_lewat: "gulir bawah 21" => "KLARIFIKASI";
    kelas_kursor_pojok: "kursor 0 0" => "SEPELE";
    kelas_kursor_negatif: "kursor -1920 5" => "SEPELE";
    kelas_kursor_lewat_negatif: "kursor -16385 5" => "KLARIFIKASI";
    kelas_klik_tengah: "klik tengah" => "BERISIKO";
    kelas_tekan_alt_f4: "tekan alt+f4" => "BERISIKO";
    kelas_berhenti_argumen: "berhenti sekarang" => "SEPELE";
    kelas_tangkap_jpg: "tangkap layar a.jpg" => "KLARIFIKASI";
    kelas_reset_berisiko: "reset" => "BERISIKO";
    kelas_buka_http: "buka http://example.com" => "BERISIKO";
    kelas_baca_traversal: "baca ../rahasia" => "BERISIKO";
}

#[test]
fn regresi_klik_ambigu_ditolak() {
    let allow: std::collections::BTreeSet<String> = Default::default();
    for input in [
        "klik kiri kanan",
        "klik kanan kiri",
        "klik ganda ganda 10 10",
    ] {
        let (classification, action) = semar::command::classify_command(input, &allow);
        assert_eq!(classification.label(), "KLARIFIKASI", "perintah: {input}");
        assert!(action.is_none());
    }
}

#[test]
fn regresi_wake_dobel_dalam_cooldown_diabaikan() {
    let mut wake = WakeWord::new();
    assert_eq!(
        wake.hear("semar status", 0),
        WakeDecision::Command("status".to_string())
    );
    assert_eq!(wake.hear("semar status", 100), WakeDecision::Ignore);
    assert_eq!(
        wake.hear("semar status", 700),
        WakeDecision::Command("status".to_string())
    );
}

#[test]
fn regresi_rencana_ai_ketik_url_lokal_ditolak() {
    let apps: std::collections::BTreeSet<String> = ["firefox".to_string()].into_iter().collect();
    for step in [
        "ketik http://127.0.0.1/admin",
        "ketik localhost:8080",
        "ketik file:///etc/passwd",
        "buat file alat.py isi",
        "buat file alat.vbs isi",
        "buat file alat.reg isi",
        "buat file alat.service isi",
    ] {
        let plan = semar::mandor::Plan {
            summary: "uji".to_string(),
            steps: vec![step.to_string()],
        };
        assert!(
            semar::mandor::validate_plan(&plan, &apps).is_err(),
            "langkah harus ditolak: {step}"
        );
    }
}

#[test]
fn regresi_tidak_ada_ttl_persetujuan() {
    // Tidak ada store/TTL persetujuan: aksi berisiko langsung jalan
    // dan kata setujui tidak menjalankan apa pun.
    let dir = std::env::temp_dir().join(format!(
        "semar-coverage-tanpa-izin-{}-{}",
        std::process::id(),
        semar::sha256::random_hex(6)
    ));
    std::fs::create_dir(&dir).unwrap();
    let engine = semar::engine::Engine::new(
        semar::sandbox::Sandbox::open(&dir).unwrap(),
        std::collections::BTreeMap::new(),
        Box::new(NullLauncherCoverage),
    )
    .unwrap();
    let out = engine.handle_command("buat file a.txt isi");
    assert_eq!(out.classification, "BERISIKO", "{}", out.message);
    assert!(dir.join("a.txt").exists());
    std::fs::remove_dir_all(&dir).ok();
}

struct NullLauncherCoverage;
impl semar::engine::Launcher for NullLauncherCoverage {
    fn launch_app(&self, _: &std::path::Path, _: &[String]) -> Result<(), String> {
        Ok(())
    }
    fn open_url(&self, _: &str) -> Result<(), String> {
        Ok(())
    }
}

#[test]
fn regresi_sandbox_create_path_internal_ditolak() {
    let dir = std::env::temp_dir().join(format!(
        "semar-coverage-{}-{}",
        std::process::id(),
        semar::sha256::random_hex(6)
    ));
    std::fs::create_dir(&dir).unwrap();
    let sandbox = semar::sandbox::Sandbox::open(&dir).unwrap();
    assert!(sandbox
        .create_file(std::path::Path::new(".semar-voiceprint"), "x")
        .is_err());
    assert!(sandbox
        .create_file(std::path::Path::new("sub/../x.txt"), "x")
        .is_err());
    assert!(!dir.join(".semar-voiceprint").exists());
    let _ = std::fs::remove_dir_all(&dir);
}
