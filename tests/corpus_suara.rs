//! Corpus suara: panggilan bangun, berhenti darurat, persetujuan
//! suara mutlak, normalisasi transkrip, cooldown anti-dobel,
//! ringkasan ucapan, pengaturan TTS, sanitasi teks suara.

use semar::voice::{
    has_wake_prefix, is_urgent_voice, is_voice_confirm_word, normalize_voice_transcript,
    prepare_voice_command, sanitize_speech_text, spoken_summary, validate_speech_text,
    voice_cooldown_key, CommandSource, TtsSettings,
};

#[test]
fn panggilan_bangun_0() {
    assert!(has_wake_prefix("semar status"), "semar status");
    assert_eq!(prepare_voice_command("semar status").unwrap(), "status");
}

#[test]
fn panggilan_bangun_1() {
    assert!(has_wake_prefix("halo semar status"), "halo semar status");
    assert_eq!(
        prepare_voice_command("halo semar status").unwrap(),
        "status"
    );
}

#[test]
fn panggilan_bangun_2() {
    assert!(has_wake_prefix("Semar, volume naik"), "Semar, volume naik");
    assert_eq!(
        prepare_voice_command("Semar, volume naik").unwrap(),
        "volume naik"
    );
}

#[test]
fn panggilan_bangun_3() {
    assert!(
        has_wake_prefix("ok semar buka firefox"),
        "ok semar buka firefox"
    );
    assert_eq!(
        prepare_voice_command("ok semar buka firefox").unwrap(),
        "buka firefox"
    );
}

#[test]
fn panggilan_bangun_4() {
    assert!(has_wake_prefix("hey semar status"), "hey semar status");
    assert_eq!(prepare_voice_command("hey semar status").unwrap(), "status");
}

#[test]
fn panggilan_bangun_5() {
    assert!(has_wake_prefix("semar daftar file"), "semar daftar file");
    assert_eq!(
        prepare_voice_command("semar daftar file").unwrap(),
        "daftar file"
    );
}

#[test]
fn panggilan_bangun_6() {
    assert!(
        has_wake_prefix("halo semar, cek baterai"),
        "halo semar, cek baterai"
    );
    assert_eq!(
        prepare_voice_command("halo semar, cek baterai").unwrap(),
        "cek baterai"
    );
}

#[test]
fn tanpa_panggilan_0() {
    assert!(!has_wake_prefix("status"), "status");
}

#[test]
fn tanpa_panggilan_1() {
    assert!(!has_wake_prefix("volume naik"), "volume naik");
}

#[test]
fn tanpa_panggilan_2() {
    assert!(!has_wake_prefix("buka firefox"), "buka firefox");
}

#[test]
fn tanpa_panggilan_3() {
    assert!(!has_wake_prefix("semarx status"), "semarx status");
}

#[test]
fn tanpa_panggilan_4() {
    assert!(!has_wake_prefix("semarang status"), "semarang status");
}

#[test]
fn berhenti_darurat_0() {
    assert!(is_urgent_voice("berhenti"), "berhenti");
    assert_eq!(prepare_voice_command("berhenti").unwrap(), "berhenti");
}

#[test]
fn berhenti_darurat_1() {
    assert!(is_urgent_voice("stop"), "stop");
    assert_eq!(prepare_voice_command("stop").unwrap(), "berhenti");
}

#[test]
fn berhenti_darurat_2() {
    assert!(is_urgent_voice("semar berhenti"), "semar berhenti");
    assert_eq!(prepare_voice_command("semar berhenti").unwrap(), "berhenti");
}

#[test]
fn berhenti_darurat_3() {
    assert!(
        is_urgent_voice("semar stop sekarang"),
        "semar stop sekarang"
    );
    assert_eq!(
        prepare_voice_command("semar stop sekarang").unwrap(),
        "berhenti"
    );
}

#[test]
fn berhenti_darurat_4() {
    assert!(is_urgent_voice("BERHENTI"), "BERHENTI");
    assert_eq!(prepare_voice_command("BERHENTI").unwrap(), "berhenti");
}

#[test]
fn berhenti_darurat_5() {
    assert!(is_urgent_voice("berhenti!"), "berhenti!");
    assert_eq!(prepare_voice_command("berhenti!").unwrap(), "berhenti");
}

#[test]
fn berhenti_darurat_6() {
    assert!(is_urgent_voice("stop now"), "stop now");
    assert_eq!(prepare_voice_command("stop now").unwrap(), "berhenti");
}

#[test]
fn bukan_darurat_0() {
    assert!(!is_urgent_voice("jangan berhenti"), "jangan berhenti");
}

#[test]
fn bukan_darurat_1() {
    assert!(!is_urgent_voice("status"), "status");
}

#[test]
fn bukan_darurat_2() {
    assert!(!is_urgent_voice("lanjutkan"), "lanjutkan");
}

#[test]
fn bukan_darurat_3() {
    assert!(
        !is_urgent_voice("status lalu berhenti"),
        "status lalu berhenti"
    );
}

#[test]
fn persetujuan_suara_0() {
    assert!(is_voice_confirm_word("ya"), "ya");
}

#[test]
fn persetujuan_suara_1() {
    assert!(is_voice_confirm_word("iya"), "iya");
}

#[test]
fn persetujuan_suara_2() {
    assert!(is_voice_confirm_word("oke"), "oke");
}

#[test]
fn persetujuan_suara_3() {
    assert!(is_voice_confirm_word("ok"), "ok");
}

#[test]
fn persetujuan_suara_4() {
    assert!(is_voice_confirm_word("yes"), "yes");
}

#[test]
fn persetujuan_suara_5() {
    assert!(is_voice_confirm_word("approve"), "approve");
}

#[test]
fn persetujuan_suara_6() {
    assert!(is_voice_confirm_word("setujui"), "setujui");
}

#[test]
fn persetujuan_suara_7() {
    assert!(is_voice_confirm_word("gas"), "gas");
}

#[test]
fn persetujuan_suara_8() {
    assert!(is_voice_confirm_word("ya oke"), "ya oke");
}

#[test]
fn persetujuan_suara_9() {
    assert!(is_voice_confirm_word("oke jalankan"), "oke jalankan");
}

#[test]
fn persetujuan_suara_10() {
    assert!(is_voice_confirm_word("ya, oke"), "ya, oke");
}

#[test]
fn bukan_persetujuan_0() {
    assert!(!is_voice_confirm_word("tidak"), "tidak");
}

#[test]
fn bukan_persetujuan_1() {
    assert!(!is_voice_confirm_word("batal"), "batal");
}

#[test]
fn bukan_persetujuan_2() {
    assert!(!is_voice_confirm_word("jangan"), "jangan");
}

#[test]
fn bukan_persetujuan_3() {
    assert!(!is_voice_confirm_word("lanjutkan"), "lanjutkan");
}

#[test]
fn bukan_persetujuan_4() {
    assert!(!is_voice_confirm_word("ya hapus berkas"), "ya hapus berkas");
}

#[test]
fn bukan_persetujuan_5() {
    assert!(
        !is_voice_confirm_word("oke transfer uang"),
        "oke transfer uang"
    );
}

#[test]
fn bukan_persetujuan_6() {
    assert!(
        !is_voice_confirm_word("setuju sekali dong ya"),
        "setuju sekali dong ya"
    );
}

#[test]
fn bukan_persetujuan_7() {
    assert!(!is_voice_confirm_word(""), "");
}

#[test]
fn normalisasi_transkrip_0() {
    assert_eq!(normalize_voice_transcript("  status  ").unwrap(), "status");
}

#[test]
fn normalisasi_transkrip_1() {
    assert_eq!(normalize_voice_transcript("status.").unwrap(), "status");
}

#[test]
fn normalisasi_transkrip_2() {
    assert_eq!(
        normalize_voice_transcript("volume   naik").unwrap(),
        "volume naik"
    );
}

#[test]
fn normalisasi_transkrip_3() {
    assert_eq!(
        normalize_voice_transcript("semar status!").unwrap(),
        "status"
    );
}

#[test]
fn normalisasi_transkrip_4() {
    assert_eq!(
        normalize_voice_transcript("daftar file?").unwrap(),
        "daftar file"
    );
}

#[test]
fn transkrip_kosong_0() {
    assert!(normalize_voice_transcript("").is_err());
}

#[test]
fn transkrip_kosong_1() {
    assert!(normalize_voice_transcript("semar").is_err());
}

#[test]
fn transkrip_kosong_2() {
    assert!(normalize_voice_transcript("   ").is_err());
}

#[test]
fn transkrip_tak_terlihat_ditolak() {
    assert!(normalize_voice_transcript("status\u{200b}").is_err());
}

#[test]
fn transkrip_terlalu_panjang() {
    assert!(normalize_voice_transcript(&"a".repeat(5000)).is_err());
}

#[test]
fn cooldown_sama_0() {
    assert_eq!(
        voice_cooldown_key("Semar, STATUS."),
        voice_cooldown_key("status")
    );
    assert_ne!(
        voice_cooldown_key("status"),
        voice_cooldown_key("volume naik")
    );
    assert_eq!(
        voice_cooldown_key("semar volume naik 0"),
        voice_cooldown_key("volume naik 0")
    );
}

#[test]
fn cooldown_sama_1() {
    assert_eq!(
        voice_cooldown_key("Semar, STATUS."),
        voice_cooldown_key("status")
    );
    assert_ne!(
        voice_cooldown_key("status"),
        voice_cooldown_key("volume naik")
    );
    assert_eq!(
        voice_cooldown_key("semar volume naik 1"),
        voice_cooldown_key("volume naik 1")
    );
}

#[test]
fn cooldown_sama_2() {
    assert_eq!(
        voice_cooldown_key("Semar, STATUS."),
        voice_cooldown_key("status")
    );
    assert_ne!(
        voice_cooldown_key("status"),
        voice_cooldown_key("volume naik")
    );
    assert_eq!(
        voice_cooldown_key("semar volume naik 2"),
        voice_cooldown_key("volume naik 2")
    );
}

#[test]
fn cooldown_sama_3() {
    assert_eq!(
        voice_cooldown_key("Semar, STATUS."),
        voice_cooldown_key("status")
    );
    assert_ne!(
        voice_cooldown_key("status"),
        voice_cooldown_key("volume naik")
    );
    assert_eq!(
        voice_cooldown_key("semar volume naik 3"),
        voice_cooldown_key("volume naik 3")
    );
}

#[test]
fn cooldown_sama_4() {
    assert_eq!(
        voice_cooldown_key("Semar, STATUS."),
        voice_cooldown_key("status")
    );
    assert_ne!(
        voice_cooldown_key("status"),
        voice_cooldown_key("volume naik")
    );
    assert_eq!(
        voice_cooldown_key("semar volume naik 4"),
        voice_cooldown_key("volume naik 4")
    );
}

#[test]
fn cooldown_sama_5() {
    assert_eq!(
        voice_cooldown_key("Semar, STATUS."),
        voice_cooldown_key("status")
    );
    assert_ne!(
        voice_cooldown_key("status"),
        voice_cooldown_key("volume naik")
    );
    assert_eq!(
        voice_cooldown_key("semar volume naik 5"),
        voice_cooldown_key("volume naik 5")
    );
}

#[test]
fn ringkasan_ucapan_0() {
    let summary = spoken_summary("SEPELE", "Status baik.");
    assert!(summary.contains("Status baik"), "{summary}");
    assert!(summary.chars().count() <= 240);
}

#[test]
fn ringkasan_ucapan_1() {
    let summary = spoken_summary("BERISIKO", "Status baik.");
    assert!(summary.contains("Status baik"), "{summary}");
    assert!(!summary.contains("setujui"), "{summary}");
    assert!(summary.chars().count() <= 240);
}

#[test]
fn ringkasan_ucapan_2() {
    let summary = spoken_summary("KLARIFIKASI", "Status baik.");
    assert!(summary.contains("Belum jalan"), "{summary}");
    assert!(summary.chars().count() <= 240);
}

#[test]
fn tts_valid_0() {
    let settings = TtsSettings::new(80, 0).unwrap();
    assert_eq!(settings.rate_wpm, 80);
    assert_eq!(settings.pitch, 0);
}

#[test]
fn tts_valid_1() {
    let settings = TtsSettings::new(165, 50).unwrap();
    assert_eq!(settings.rate_wpm, 165);
    assert_eq!(settings.pitch, 50);
}

#[test]
fn tts_valid_2() {
    let settings = TtsSettings::new(450, 99).unwrap();
    assert_eq!(settings.rate_wpm, 450);
    assert_eq!(settings.pitch, 99);
}

#[test]
fn tts_valid_3() {
    let settings = TtsSettings::new(200, 60).unwrap();
    assert_eq!(settings.rate_wpm, 200);
    assert_eq!(settings.pitch, 60);
}

#[test]
fn tts_ditolak_0() {
    assert!(TtsSettings::new(79, 50).is_err());
}

#[test]
fn tts_ditolak_1() {
    assert!(TtsSettings::new(451, 50).is_err());
}

#[test]
fn tts_ditolak_2() {
    assert!(TtsSettings::new(165, 100).is_err());
}

#[test]
fn tts_ditolak_3() {
    assert!(TtsSettings::new(0, 0).is_err());
}

#[test]
fn sanitasi_suara_0() {
    assert_eq!(sanitize_speech_text("halo dunia").unwrap(), "halo dunia");
}

#[test]
fn sanitasi_suara_1() {
    assert_eq!(
        sanitize_speech_text("rapat jam sembilan").unwrap(),
        "rapat jam sembilan"
    );
}

#[test]
fn sanitasi_suara_2() {
    assert_eq!(
        sanitize_speech_text("status baik semua").unwrap(),
        "status baik semua"
    );
}

#[test]
fn sanitasi_suara_markup_dibuang() {
    let cleaned = sanitize_speech_text("halo [[slnc 5000]] dunia").unwrap();
    assert!(!cleaned.contains("slnc"), "{cleaned}");
    assert!(cleaned.contains("halo") && cleaned.contains("dunia"));
}

#[test]
fn sanitasi_suara_kosong() {
    assert!(sanitize_speech_text("   ").is_err());
}

#[test]
fn sanitasi_suara_panjang() {
    assert!(sanitize_speech_text(&"a ".repeat(600)).is_err());
}

#[test]
fn validasi_suara_0() {
    assert!(validate_speech_text("halo 0").is_ok());
}

#[test]
fn validasi_suara_1() {
    assert!(validate_speech_text("halo 1").is_ok());
}

#[test]
fn validasi_suara_2() {
    assert!(validate_speech_text("halo 2").is_ok());
}

#[test]
fn validasi_suara_3() {
    assert!(validate_speech_text("halo 3").is_ok());
}

#[test]
fn sumber_perintah_text() {
    assert_eq!(CommandSource::Text.label(), "text");
}

#[test]
fn sumber_perintah_voice() {
    assert_eq!(CommandSource::Voice.label(), "voice");
}

#[test]
fn sumber_perintah_ai_plan() {
    assert_eq!(CommandSource::AiPlan.label(), "ai_plan");
}

// ---- Tambahan perintah/persetujuan/cooldown/TTS ----
#[test]
fn suara_perintah_0() {
    assert_eq!(prepare_voice_command("semar status").unwrap(), "status");
}

#[test]
fn suara_perintah_kapital_0() {
    assert_eq!(prepare_voice_command("Semar, status.").unwrap(), "status");
}

#[test]
fn suara_perintah_1() {
    assert_eq!(
        prepare_voice_command("semar volume naik").unwrap(),
        "volume naik"
    );
}

#[test]
fn suara_perintah_kapital_1() {
    assert_eq!(
        prepare_voice_command("Semar, volume naik.").unwrap(),
        "volume naik"
    );
}

#[test]
fn suara_perintah_2() {
    assert_eq!(
        prepare_voice_command("semar daftar file").unwrap(),
        "daftar file"
    );
}

#[test]
fn suara_perintah_kapital_2() {
    assert_eq!(
        prepare_voice_command("Semar, daftar file.").unwrap(),
        "daftar file"
    );
}

#[test]
fn suara_perintah_3() {
    assert_eq!(
        prepare_voice_command("semar cek baterai").unwrap(),
        "cek baterai"
    );
}

#[test]
fn suara_perintah_kapital_3() {
    assert_eq!(
        prepare_voice_command("Semar, cek baterai.").unwrap(),
        "cek baterai"
    );
}

#[test]
fn suara_perintah_4() {
    assert_eq!(
        prepare_voice_command("semar buka firefox").unwrap(),
        "buka firefox"
    );
}

#[test]
fn suara_perintah_kapital_4() {
    assert_eq!(
        prepare_voice_command("Semar, buka firefox.").unwrap(),
        "buka firefox"
    );
}

#[test]
fn suara_perintah_5() {
    assert_eq!(
        prepare_voice_command("semar tab berikutnya").unwrap(),
        "tab berikutnya"
    );
}

#[test]
fn suara_perintah_kapital_5() {
    assert_eq!(
        prepare_voice_command("Semar, tab berikutnya.").unwrap(),
        "tab berikutnya"
    );
}

#[test]
fn suara_perintah_6() {
    assert_eq!(
        prepare_voice_command("semar kunci layar").unwrap(),
        "kunci layar"
    );
}

#[test]
fn suara_perintah_kapital_6() {
    assert_eq!(
        prepare_voice_command("Semar, kunci layar.").unwrap(),
        "kunci layar"
    );
}

#[test]
fn suara_perintah_7() {
    assert_eq!(
        prepare_voice_command("semar daftar jendela").unwrap(),
        "daftar jendela"
    );
}

#[test]
fn suara_perintah_kapital_7() {
    assert_eq!(
        prepare_voice_command("Semar, daftar jendela.").unwrap(),
        "daftar jendela"
    );
}

#[test]
fn suara_setuju_0() {
    assert!(is_voice_confirm_word("ya"));
    assert!(!is_voice_confirm_word("ya hapus berkas"));
}

#[test]
fn suara_setuju_1() {
    assert!(is_voice_confirm_word("iya"));
    assert!(!is_voice_confirm_word("iya hapus berkas"));
}

#[test]
fn suara_setuju_2() {
    assert!(is_voice_confirm_word("oke"));
    assert!(!is_voice_confirm_word("oke hapus berkas"));
}

#[test]
fn suara_setuju_3() {
    assert!(is_voice_confirm_word("ok"));
    assert!(!is_voice_confirm_word("ok hapus berkas"));
}

#[test]
fn suara_setuju_4() {
    assert!(is_voice_confirm_word("yes"));
    assert!(!is_voice_confirm_word("yes hapus berkas"));
}

#[test]
fn suara_setuju_5() {
    assert!(is_voice_confirm_word("setujui"));
    assert!(!is_voice_confirm_word("setujui hapus berkas"));
}

#[test]
fn suara_setuju_6() {
    assert!(is_voice_confirm_word("gas"));
    assert!(!is_voice_confirm_word("gas hapus berkas"));
}

#[test]
fn suara_setuju_7() {
    assert!(is_voice_confirm_word("approve"));
    assert!(!is_voice_confirm_word("approve hapus berkas"));
}

#[test]
fn suara_cooldown_0() {
    assert_eq!(
        voice_cooldown_key("semar perintah 0"),
        voice_cooldown_key("perintah 0.")
    );
}

#[test]
fn suara_cooldown_1() {
    assert_eq!(
        voice_cooldown_key("semar perintah 1"),
        voice_cooldown_key("perintah 1.")
    );
}

#[test]
fn suara_cooldown_2() {
    assert_eq!(
        voice_cooldown_key("semar perintah 2"),
        voice_cooldown_key("perintah 2.")
    );
}

#[test]
fn suara_cooldown_3() {
    assert_eq!(
        voice_cooldown_key("semar perintah 3"),
        voice_cooldown_key("perintah 3.")
    );
}

#[test]
fn suara_cooldown_4() {
    assert_eq!(
        voice_cooldown_key("semar perintah 4"),
        voice_cooldown_key("perintah 4.")
    );
}

#[test]
fn suara_cooldown_5() {
    assert_eq!(
        voice_cooldown_key("semar perintah 5"),
        voice_cooldown_key("perintah 5.")
    );
}

#[test]
fn suara_cooldown_6() {
    assert_eq!(
        voice_cooldown_key("semar perintah 6"),
        voice_cooldown_key("perintah 6.")
    );
}

#[test]
fn suara_cooldown_7() {
    assert_eq!(
        voice_cooldown_key("semar perintah 7"),
        voice_cooldown_key("perintah 7.")
    );
}

#[test]
fn suara_cooldown_8() {
    assert_eq!(
        voice_cooldown_key("semar perintah 8"),
        voice_cooldown_key("perintah 8.")
    );
}

#[test]
fn suara_cooldown_9() {
    assert_eq!(
        voice_cooldown_key("semar perintah 9"),
        voice_cooldown_key("perintah 9.")
    );
}

#[test]
fn tts_kombinasi_0() {
    let s = TtsSettings::new(80, 0).unwrap();
    assert!(s.spd_rate() >= -100 && s.spd_rate() <= 100);
    assert!(s.spd_pitch() >= -100 && s.spd_pitch() <= 98);
}

#[test]
fn tts_kombinasi_1() {
    let s = TtsSettings::new(100, 25).unwrap();
    assert!(s.spd_rate() >= -100 && s.spd_rate() <= 100);
    assert!(s.spd_pitch() >= -100 && s.spd_pitch() <= 98);
}

#[test]
fn tts_kombinasi_2() {
    let s = TtsSettings::new(165, 50).unwrap();
    assert!(s.spd_rate() >= -100 && s.spd_rate() <= 100);
    assert!(s.spd_pitch() >= -100 && s.spd_pitch() <= 98);
}

#[test]
fn tts_kombinasi_3() {
    let s = TtsSettings::new(250, 75).unwrap();
    assert!(s.spd_rate() >= -100 && s.spd_rate() <= 100);
    assert!(s.spd_pitch() >= -100 && s.spd_pitch() <= 98);
}

#[test]
fn tts_kombinasi_4() {
    let s = TtsSettings::new(450, 99).unwrap();
    assert!(s.spd_rate() >= -100 && s.spd_rate() <= 100);
    assert!(s.spd_pitch() >= -100 && s.spd_pitch() <= 98);
}

#[test]
fn tts_kombinasi_5() {
    let s = TtsSettings::new(120, 10).unwrap();
    assert!(s.spd_rate() >= -100 && s.spd_rate() <= 100);
    assert!(s.spd_pitch() >= -100 && s.spd_pitch() <= 98);
}

#[test]
fn tts_kombinasi_6() {
    let s = TtsSettings::new(300, 90).unwrap();
    assert!(s.spd_rate() >= -100 && s.spd_rate() <= 100);
    assert!(s.spd_pitch() >= -100 && s.spd_pitch() <= 98);
}

#[test]
fn tts_kombinasi_7() {
    let s = TtsSettings::new(200, 40).unwrap();
    assert!(s.spd_rate() >= -100 && s.spd_rate() <= 100);
    assert!(s.spd_pitch() >= -100 && s.spd_pitch() <= 98);
}
