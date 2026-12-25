//! Regresi penjaga suara:
//! voiceprint, grammar darurat bersama, strip panggilan Unicode,
//! ringkasan lisan allowlist, dan saringan wake.

use semar::sha256::sha256_hex;
use semar::voice::{
    has_wake_prefix, is_urgent_voice, is_voice_confirm_word, normalize_voice_transcript,
    spoken_summary,
};
use semar::voiceprint::{VoiceDecision, VoiceGuard, VoiceProfile, FEATURE_DIMS};
use semar::wake::{WakeDecision, WakeWord};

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

// ---- voiceprint: centroid rata-rata, bukan jumlah ----

#[test]
fn enroll_contoh_identik_dominan_negatif_lolos() {
    // [0, 1, 1, ...]: satu dimensi dominan negatif sesudah
    // normalisasi. Jumlah 5-8 contoh identik menabrak batas -4;
    // rata-ratanya tidak.
    let mut sample = vec![1.0; FEATURE_DIMS];
    sample[0] = 0.0;
    for count in [5usize, 8] {
        let samples = vec![sample.clone(); count];
        let profile = VoiceProfile::enroll(&samples)
            .unwrap_or_else(|e| panic!("{count} contoh identik ditolak: {e}"));
        assert_eq!(profile.samples(), count);
        let score = profile.score(&sample).unwrap();
        assert!(score > 0.99, "count={count} score={score}");
    }
}

#[test]
fn enroll_contoh_sah_lain_tetap_lolos_dan_rusak_ditolak() {
    let profile =
        VoiceProfile::enroll(&[bos_sample(0.0), bos_sample(0.02), bos_sample(-0.02)]).unwrap();
    assert!(profile.score(&bos_sample(0.01)).unwrap() > 0.95);

    // Suara orang lain ikut terekam.
    assert!(VoiceProfile::enroll(&[bos_sample(0.0), bos_sample(0.01), stranger_sample()]).is_err());
    // Hening, NaN, di luar rentang, dimensi salah, jumlah salah.
    assert!(VoiceProfile::enroll(&vec![vec![0.5; FEATURE_DIMS]; 3]).is_err());
    let mut nan = bos_sample(0.0);
    nan[3] = f64::NAN;
    assert!(VoiceProfile::enroll(&[nan.clone(), nan.clone(), nan]).is_err());
    let mut big = bos_sample(0.0);
    big[0] = 99.0;
    assert!(VoiceProfile::enroll(&[big.clone(), big.clone(), big]).is_err());
    assert!(VoiceProfile::enroll(&vec![vec![0.1, 0.9]; 3]).is_err());
    assert!(VoiceProfile::enroll(&vec![bos_sample(0.0); 2]).is_err());
    assert!(VoiceProfile::enroll(&vec![bos_sample(0.0); 9]).is_err());
}

#[test]
fn guard_tanpa_ciri_ditolak_tanpa_mengunci() {
    let profile =
        VoiceProfile::enroll(&[bos_sample(0.0), bos_sample(0.02), bos_sample(-0.02)]).unwrap();
    let mut guard = VoiceGuard::new(Some(profile));
    // Klien tanpa features mengulang request kosong: selalu
    // ditolak, tidak pernah mengunci Bos.
    for i in 0..20 {
        assert_eq!(
            guard.check(None, i * 1_000).0,
            VoiceDecision::Rejected,
            "request kosong ke-{i}"
        );
    }
    assert_eq!(
        guard.check(Some(&bos_sample(0.0)), 100_000).0,
        VoiceDecision::Accepted
    );
}

#[test]
fn guard_ciri_salah_tetap_mengunci_dan_kosong_tidak_mereset() {
    let profile =
        VoiceProfile::enroll(&[bos_sample(0.0), bos_sample(0.02), bos_sample(-0.02)]).unwrap();
    let mut guard = VoiceGuard::new(Some(profile));
    for i in 0..4 {
        assert_eq!(
            guard.check(Some(&stranger_sample()), i * 1_000).0,
            VoiceDecision::Rejected
        );
    }
    // Request kosong di tengah tidak menambah dan tidak mereset
    // hitungan kegagalan ciri salah.
    for i in 0..10 {
        assert_eq!(guard.check(None, 10_000 + i).0, VoiceDecision::Rejected);
    }
    assert_eq!(
        guard.check(Some(&stranger_sample()), 20_000).0,
        VoiceDecision::LockedOut
    );
    assert_eq!(
        guard.check(Some(&bos_sample(0.0)), 30_000).0,
        VoiceDecision::LockedOut
    );
    assert_eq!(
        guard.check(Some(&bos_sample(0.0)), 200_000).0,
        VoiceDecision::Accepted
    );
}

#[test]
fn guard_ciri_rusak_yang_ada_tetap_kegagalan() {
    let profile =
        VoiceProfile::enroll(&[bos_sample(0.0), bos_sample(0.02), bos_sample(-0.02)]).unwrap();
    let mut guard = VoiceGuard::new(Some(profile));
    let mut last = VoiceDecision::Rejected;
    for i in 0..5 {
        last = guard.check(Some(&[f64::NAN; FEATURE_DIMS]), i * 1_000).0;
    }
    assert_eq!(last, VoiceDecision::LockedOut);
}

#[test]
fn deserialize_whitespace_wajar_boleh_sampah_ditolak() {
    let profile =
        VoiceProfile::enroll(&[bos_sample(0.0), bos_sample(0.02), bos_sample(-0.02)]).unwrap();
    let text = profile.serialize();
    // Profil lama persis format serialize() tetap sah.
    assert_eq!(VoiceProfile::deserialize(&text).unwrap().samples(), 3);
    // CRLF, baris kosong, spasi sekitar = dan koma, spasi akhir.
    let relaxed = text
        .replace("samples=", "  samples = ")
        .replace("centroid=", "centroid = ")
        .replace(',', ", ")
        .replace("sha256=", "sha256 = ")
        .replace('\n', "\r\n");
    let relaxed = format!("\r\n{relaxed}\r\n\r\n");
    assert_eq!(VoiceProfile::deserialize(&relaxed).unwrap().samples(), 3);

    // Baris sampah di mana pun ditolak.
    assert!(VoiceProfile::deserialize(&format!("{text}sampah\n")).is_err());
    assert!(VoiceProfile::deserialize(&format!("sampah\n{text}")).is_err());
    assert!(VoiceProfile::deserialize(&text.replace("samples=", "sampah=1\nsamples=")).is_err());
    assert!(VoiceProfile::deserialize(&format!("{text}{}", text.lines().last().unwrap())).is_err());
    // Nilai diubah tanpa checksum baru.
    assert!(VoiceProfile::deserialize(&text.replacen("0.", "9.", 1)).is_err());
    // Checksum huruf besar bukan format serialize().
    let upper = text
        .lines()
        .map(|line| match line.strip_prefix("sha256=") {
            Some(hex) => format!("sha256={}", hex.to_uppercase()),
            None => line.to_string(),
        })
        .collect::<Vec<_>>()
        .join("\n");
    assert!(VoiceProfile::deserialize(&upper).is_err());
    // Angka non-kanonik walau nilainya sama.
    assert!(VoiceProfile::deserialize(&text.replacen("samples=3", "samples=03", 1)).is_err());
}

#[test]
fn deserialize_centroid_bukan_satuan_ditolak_walau_checksum_cocok() {
    // Checksum bukan MAC: siapa pun bisa menghitungnya. Vektor
    // yang tidak pernah dihasilkan enroll tetap harus ditolak.
    for centroid in [
        vec!["0.100000"; FEATURE_DIMS].join(","),
        vec!["0.000000"; FEATURE_DIMS].join(","),
        {
            let mut values = vec!["0.000000"; FEATURE_DIMS];
            values[0] = "2.000000";
            values.join(",")
        },
    ] {
        let body = format!("semar-voiceprint-v1\nsamples=3\ncentroid={centroid}\n");
        let text = format!("{body}sha256={}\n", sha256_hex(body.as_bytes()));
        assert!(VoiceProfile::deserialize(&text).is_err(), "{centroid}");
    }
}

// ---- grammar darurat bersama voice + wake ----

#[test]
fn darurat_sopan_sama_di_dua_jalur() {
    for said in [
        "berhenti",
        "halo berhenti",
        "ok berhenti",
        "oke berhenti",
        "ayo berhenti",
        "cepat berhenti",
        "sudah berhenti",
        "udah berhenti",
        "please berhenti",
        "tolong berhenti",
        "tolong: berhenti",
        "tolong; berhenti",
        "hei berhenti",
        "hai berhenti",
        "hey berhenti",
        "eh berhenti",
        "woi berhenti",
        "semar berhenti",
        "halo semar tolong berhenti",
        "stop",
        "tolong stop",
    ] {
        assert!(is_urgent_voice(said), "voice: {said}");
        assert_eq!(
            normalize_voice_transcript(said).unwrap(),
            "berhenti",
            "voice: {said}"
        );
        let mut wake = WakeWord::new();
        assert_eq!(wake.hear(said, 0), WakeDecision::Stop, "wake: {said}");
    }
}

#[test]
fn bukan_darurat_tetap_bukan_darurat() {
    for said in [
        "jangan berhenti",
        "tolong jangan berhenti",
        "semar jangan berhenti",
        "status",
        "reset",
    ] {
        assert!(!is_urgent_voice(said), "voice: {said}");
        let mut wake = WakeWord::new();
        assert_ne!(wake.hear(said, 0), WakeDecision::Stop, "wake: {said}");
    }
    // Reset tidak pernah menjadi berhenti dan tidak lolos wake
    // tanpa panggilan; penolakan reset lewat suara di mesin.
    assert_eq!(normalize_voice_transcript("reset").unwrap(), "reset");
    let mut wake = WakeWord::new();
    assert_eq!(wake.hear("reset", 0), WakeDecision::Ignore);
}

#[test]
fn darurat_lolos_karakter_tak_terlihat_yang_lain_disaring() {
    for said in [
        "berhenti\u{200b}",
        "ber\u{200b}henti",
        "tolong berhenti\u{7}",
    ] {
        assert!(is_urgent_voice(said), "voice: {said:?}");
        let mut wake = WakeWord::new();
        wake.set_speaking(true);
        assert_eq!(wake.hear(said, 0), WakeDecision::Stop, "wake: {said:?}");
    }
    // Bukan darurat + karakter tak terlihat: ditolak/disaring.
    assert!(normalize_voice_transcript("status\u{200b}").is_err());
    assert!(normalize_voice_transcript("jangan\u{200b} berhenti").is_err());
    let mut wake = WakeWord::new();
    assert_eq!(wake.hear("semar status\u{200b}", 0), WakeDecision::Ignore);
    assert_eq!(wake.hear("semar\u{7} status", 0), WakeDecision::Ignore);
    assert_eq!(WakeWord::split_wake("semar status\u{200b}"), None);
}

// ---- strip panggilan Unicode + sapaan konsisten ----

#[test]
fn strip_panggilan_unicode_aman() {
    assert_eq!(
        normalize_voice_transcript("o\u{212a} semar status").unwrap(),
        "status"
    );
    assert!(has_wake_prefix("o\u{212a} semar status"));
    assert_eq!(
        WakeWord::split_wake("o\u{212a} semar status").as_deref(),
        Some("status")
    );
    for said in [
        "he\u{130} semar status",
        "ok \u{df}emar status",
        "se\u{301}mar status",
        "semar e\u{301} status",
        "SEMAR STATUS",
    ] {
        // Tidak panic; hasil apa pun selain potongan tengah kata.
        let normalized = normalize_voice_transcript(said).unwrap();
        assert!(!normalized.starts_with("ar "), "{said} -> {normalized}");
        let _ = WakeWord::split_wake(said);
    }
}

#[test]
fn sapaan_panggilan_sama_di_dua_jalur() {
    for greeting in ["hei", "hai", "halo", "hey", "ok", "oke", "woi", "eh"] {
        let said = format!("{greeting} semar status");
        assert!(has_wake_prefix(&said), "{said}");
        assert_eq!(
            normalize_voice_transcript(&said).unwrap(),
            "status",
            "{said}"
        );
        assert_eq!(
            WakeWord::split_wake(&said).as_deref(),
            Some("status"),
            "{said}"
        );
    }
    // "tolong semar" bukan panggilan di kedua jalur.
    assert!(!has_wake_prefix("tolong semar status"));
    assert_eq!(WakeWord::split_wake("tolong semar status"), None);
}

#[test]
fn split_wake_koma_awal_dan_menempel() {
    for said in [
        ", semar status",
        ",semar status",
        ",, semar, status",
        "Semar,status",
        "semar:status",
        "hei,semar status",
        "hei semar,status",
    ] {
        assert_eq!(
            WakeWord::split_wake(said).as_deref(),
            Some("status"),
            "{said}"
        );
    }
    assert_eq!(WakeWord::split_wake("semarang status"), None);
    // Sapaan beruntun sampai tiga sah; empat bukan panggilan.
    assert_eq!(
        WakeWord::split_wake("hei halo semar status").as_deref(),
        Some("status")
    );
    assert_eq!(
        WakeWord::split_wake("eh hei halo semar status").as_deref(),
        Some("status")
    );
    assert_eq!(WakeWord::split_wake("eh hei halo woi semar status"), None);
}

#[test]
fn persetujuan_suara_bertanda_baca() {
    assert!(is_voice_confirm_word("ya, oke"));
    assert!(is_voice_confirm_word("setujui!"));
    assert!(!is_voice_confirm_word("ya, hapus file"));
}

// ---- ringkasan lisan allowlist ----

#[test]
fn lisan_baris_berisiko_generik_utuh() {
    let cases: &[(&str, &str)] = &[
        (
            "Berkas C:\\Users\\Bos\\catatan-rahasia.txt tersimpan.",
            "catatan",
        ),
        ("Path \\\\server\\share\\rahasia dibuka.", "rahasia"),
        ("Email bos.pribadi@example.id terkirim.", "example"),
        ("Membuka example.id sekarang.", "example"),
        ("Membuka example.co sekarang.", "example"),
        ("Membuka example.app sekarang.", "example"),
        ("Membuka example.dev sekarang.", "example"),
        ("Membuka example.xyz sekarang.", "example"),
        (
            "Token eyJhbGciOiJIUzI1NiIsInR5cCI6IkpXVCJ9.eyJzdWIiOiIxIn0.signaturepart diterima.",
            "eyJ",
        ),
        ("Kode abc123XYZ diterima.", "abc123"),
        ("Kode xK9pQ2 diterima.", "xK9pQ2"),
        ("Kode deadbeefcafe diterima.", "deadbeef"),
        ("Berkas config.env dibaca.", "config"),
        ("Berkas kunci.pem dibaca.", "kunci"),
        ("Berkas kunci.key dibaca.", "kunci"),
        ("Berkas main.rs dibaca.", "main"),
        ("Berkas Cargo.toml dibaca.", "Cargo"),
        ("Perintah 'rahasiaku123' dijalankan.", "rahasiaku"),
        ("Nilai user_secret_value disimpan.", "secret"),
        ("Alamat 192.168.1.10 dibuka.", "192"),
        ("Nomor 081234567890 dicatat.", "0812"),
    ];
    for (message, must_not) in cases {
        let spoken = spoken_summary("SEPELE", message);
        assert!(
            !spoken.contains(must_not),
            "{message} -> {spoken} masih memuat {must_not}"
        );
        assert_eq!(spoken, "Rinciannya di layar, Bos.", "{message}");
    }
}

#[test]
fn lisan_pesan_sukses_wajar_tetap_dibacakan() {
    for message in [
        "Volume dinaikkan.",
        "Firefox dibuka.",
        "Volume naik. Terverifikasi: volume naik 40% menjadi 45%",
        "Volume saat ini 50% dan sedang bisu.",
        "SEMAR berjalan. Aplikasi izin: 3. Persetujuan menunggu: 0.",
        "Membuka aplikasi firefox.",
        "Fokus aplikasi firefox. Terverifikasi: jendela firefox berfokus",
        "Scroll 3 klik.",
        "Berhenti darurat aktif. 0 persetujuan menunggu dicabut. Aksi baru diblokir sampai reset.",
    ] {
        assert_eq!(spoken_summary("SEPELE", message), message, "{message}");
    }
}

#[test]
fn lisan_generik_dikenal_dan_klasifikasi_asing() {
    assert_eq!(
        spoken_summary("SEPELE", "Isi sandbox:\nrahasia.txt"),
        "Daftar berkas sandbox sudah tampil di layar, Bos."
    );
    assert_eq!(
        spoken_summary("BERISIKO", "Selesai: file laporan.txt dibuat (10 byte).",),
        "Berkas sudah dibuat di sandbox, Bos."
    );
    assert_eq!(
        spoken_summary("KLARIFIKASI", "apa pun rahasia"),
        "Belum jalan, Bos. Perlu disebut lebih persis; rinciannya di layar."
    );
    assert_eq!(
        spoken_summary("SEPELE", "Gagal: rahasia backend"),
        "Gagal, Bos. Rinciannya di layar."
    );
    assert_eq!(
        spoken_summary("ANEH", "Volume dinaikkan."),
        "Rinciannya di layar, Bos."
    );
    assert_eq!(spoken_summary("SEPELE", ""), "Rinciannya di layar, Bos.");
    // Label volume sah bergaris miring tetap memberi tahu hasil.
    assert_eq!(
        spoken_summary(
            "SEPELE",
            "Volume bisu/nyala. Terverifikasi: keadaan bisu berubah",
        ),
        "Volume bisu atau nyala diubah, Bos."
    );
}
