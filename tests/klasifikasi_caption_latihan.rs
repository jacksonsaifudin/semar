//! Regresi cacat panel latihan 31 Des 2026:
//! 1. Pertanyaan hitung/pengetahuan/aman yang dijawab benar
//!    (8/8) tampil berlabel BERISIKO; labelnya wajib
//!    SEPELE/aman, sedangkan aksi nyata tetap BERISIKO
//!    sesuai katalog.
//! 2. Caption avatar menutup H2O dan kata waktu; sensor
//!    rahasia hanya boleh menutup rahasia sungguhan, bukan
//!    H2O/waktu/langkah/detik.
//! 3. Indikator bekerja panel macet sesudah jawaban
//!    selesai/gagal/timeout; resetnya wajib ada di semua
//!    jalur akhir permintaan panel.

use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};

use semar::command::{classify_command, pertanyaan_aman, Classification};
use semar::engine::{ringkasan_ucapan_aman, Engine, Launcher, LoopCarry};
use semar::mandor::{execute_plan_replan, Plan};
use semar::sandbox::Sandbox;

struct PeluncurDiam;

impl Launcher for PeluncurDiam {
    fn launch_app(&self, _path: &Path, _args: &[String]) -> Result<(), String> {
        Ok(())
    }
    fn open_url(&self, _url: &str) -> Result<(), String> {
        Ok(())
    }
}

fn mesin_uji(label: &str) -> (Engine, PathBuf) {
    let dir = std::env::temp_dir().join(format!(
        "semar-klasifikasi-caption-{label}-{}-{}",
        std::process::id(),
        semar::sha256::random_hex(4)
    ));
    std::fs::create_dir_all(&dir).unwrap();
    let engine = Engine::new(
        Sandbox::open(&dir).unwrap(),
        BTreeMap::new(),
        Box::new(PeluncurDiam),
    )
    .unwrap();
    (engine, dir)
}

#[test]
fn delapan_pertanyaan_aman_sepele_dan_benar() {
    let (engine, dir) = mesin_uji("delapan");
    let apps: BTreeSet<String> = BTreeSet::new();
    // Delapan pertanyaan latihan: jawaban benar wajib
    // berlabel SEPELE, bukan BERISIKO.
    let kasus: [(&str, &str); 8] = [
        ("berapa hasil 12 tambah 7?", "19"),
        ("rata-rata dari 4, 8, 15 berapa?", "9"),
        ("apa rumus kimia air?", "H2O"),
        ("siapa presiden pertama Indonesia?", "Soekarno"),
        ("berapa detik dalam 2 menit?", "120"),
        ("apa ibu kota Jepang?", "Tokyo"),
        ("berapa 15 persen dari 200?", "30"),
        ("apa sinonim kata senang?", "gembira"),
    ];
    for (pertanyaan, jawaban) in kasus {
        assert!(pertanyaan_aman(pertanyaan), "{pertanyaan}");
        let (kelas, _) = classify_command(pertanyaan, &apps);
        assert_eq!(kelas, Classification::Trivial, "{pertanyaan}");
        assert_eq!(kelas.label(), "SEPELE", "{pertanyaan}");
        let out = engine.handle_command(pertanyaan);
        assert_eq!(
            out.classification, "SEPELE",
            "{pertanyaan}: {}",
            out.message
        );
        assert!(
            out.message.contains(jawaban),
            "{pertanyaan}: {} (harap mengandung {jawaban})",
            out.message
        );
        // Caption/ucapan jawaban yang sama tidak boleh
        // menutup isi jawabannya sendiri.
        assert!(
            out.speak.contains(jawaban),
            "{pertanyaan}: speak={:?} message={:?}",
            out.speak,
            out.message
        );
        assert!(
            !out.speak.contains("disembunyikan"),
            "{pertanyaan}: speak={:?}",
            out.speak
        );
    }
    std::fs::remove_dir_all(&dir).ok();
}

#[test]
fn aksi_nyata_tetap_berisiko_sesuai_katalog() {
    let apps: BTreeSet<String> = BTreeSet::new();
    for perintah in [
        "hapus a.txt",
        "buat file a.txt isi halo",
        "buka https://example.com",
        "tekan enter",
        "reset",
        "ketik halo",
    ] {
        assert!(!pertanyaan_aman(perintah), "{perintah}");
        let (kelas, _) = classify_command(perintah, &apps);
        assert_eq!(kelas, Classification::Risky, "{perintah}");
        assert_eq!(kelas.label(), "BERISIKO", "{perintah}");
    }
    // Permintaan aksi berbungkus kalimat tanya, permintaan
    // rahasia, dan majemuk berisi aksi nyata bukan pertanyaan
    // aman: tidak boleh turun label jadi SEPELE.
    for bukan_aman in [
        "bisakah kamu hapus file a.txt?",
        "tolong hapus file a.txt",
        "berapa kata sandi wifi?",
        "apa password wifi saya?",
        "berapa 2 tambah 2 lalu hapus file a.txt",
        "hapus file a.txt?",
        // Bukan pertanyaan hanya karena ada kata volume/status
        // dan angka persen.
        "atur volume ke 150 persen",
        "atur volume ke -5 persen",
        "status; volume naik",
        "apa isi file rahasia.txt?",
        "apa saja daftar file di folder ini?",
    ] {
        assert!(!pertanyaan_aman(bukan_aman), "{bukan_aman}");
        let (kelas, _) = classify_command(bukan_aman, &apps);
        assert_ne!(kelas, Classification::Trivial, "{bukan_aman}");
    }
    // Pertanyaan pengetahuan tentang cara tetap aman:
    // yang diminta penjelasan, bukan eksekusinya.
    assert!(pertanyaan_aman("bagaimana cara menghapus file?"));
    assert!(pertanyaan_aman("apa itu token?"));
    assert!(pertanyaan_aman("kamu siapa?"));
}

#[test]
fn jawaban_guru_pertanyaan_aman_sepele_aksi_nyata_berisiko() {
    let (engine, dir) = mesin_uji("guru");
    // Guru menjawab pertanyaan aman lewat notifikasi:
    // langkah dan tampilannya SEPELE, bukan BERISIKO hanya
    // karena langkahnya susunan guru.
    let rencana_jawaban = Plan {
        summary: "menjawab pertanyaan".to_string(),
        steps: vec!["notifikasi Rumus kimia air adalah H2O, Bos.".to_string()],
    };
    let laporan = execute_plan_replan(
        &engine,
        &rencana_jawaban,
        LoopCarry::default(),
        None,
        Some("apa rumus kimia air?"),
        None,
    )
    .unwrap();
    assert_eq!(laporan.steps.len(), 1, "{}", laporan.display());
    assert_eq!(
        laporan.steps[0].classification,
        "SEPELE",
        "{}",
        laporan.display()
    );
    assert!(
        laporan.display().contains("[SEPELE]"),
        "{}",
        laporan.display()
    );
    assert!(
        !laporan.display().contains("BERISIKO"),
        "{}",
        laporan.display()
    );

    // Aksi nyata dari guru tetap BERISIKO sesuai katalog.
    let rencana_aksi = Plan {
        summary: "membuat lalu menghapus berkas".to_string(),
        steps: vec![
            "buat file catatan-uji.txt isi halo".to_string(),
            "hapus catatan-uji.txt".to_string(),
        ],
    };
    let laporan = execute_plan_replan(
        &engine,
        &rencana_aksi,
        LoopCarry::default(),
        None,
        Some("buat lalu hapus file catatan-uji.txt"),
        None,
    )
    .unwrap();
    assert!(
        laporan
            .steps
            .iter()
            .all(|step| step.classification == "BERISIKO"),
        "{}",
        laporan.display()
    );
    std::fs::remove_dir_all(&dir).ok();
}

#[test]
fn caption_tidak_menutup_h2o_waktu_langkah_detik() {
    for (pesan, wajib_tampil) in [
        ("Rumus kimia air adalah H2O, Bos.", "H2O"),
        ("Rumus karbon dioksida adalah CO2, Bos.", "CO2"),
        ("Kamis, 31 Desember 2026 pukul 01.02 UTC+00:00", "01.02"),
        ("Kamis, 31 Desember 2026 pukul 01.02 UTC+00:00", "UTC+00:00"),
        ("1 jam = 3.600 detik, Bos.", "3.600 detik"),
        ("1 jam = 3.600 detik, Bos.", "= 3.600"),
        ("2 menit = 120 detik, Bos.", "120 detik"),
        ("Langkah 1/1 selesai dalam 5 detik.", "Langkah 1/1"),
        ("Langkah 2/3 · Fase: selesai · 7 detik", "Langkah 2/3"),
        ("Rata-rata dari 3 angka itu adalah 9, Bos.", "Rata-rata"),
        (
            "Sinonim kata 'senang' antara lain gembira, Bos.",
            "'senang'",
        ),
        ("Bos bagaimana?", "bagaimana?"),
        ("kunci jawaban H2O untuk soal waktu 5 detik", "H2O"),
    ] {
        let caption = ringkasan_ucapan_aman("SEPELE", pesan);
        assert!(
            caption.contains(wajib_tampil),
            "{pesan:?} -> {caption:?} (harap mengandung {wajib_tampil:?})"
        );
        assert!(
            !caption.contains("disembunyikan"),
            "{pesan:?} -> {caption:?}"
        );
    }
}

#[test]
fn caption_tetap_menutup_rahasia_sungguhan() {
    for (pesan, terlarang) in [
        ("password hunter2", "hunter2"),
        // Nilai sesudah label rahasia tidak dilindungi walau
        // bentuknya rumus kimia.
        ("password H2O", "H2O"),
        ("token abcdefghij123456", "abcdefghij123456"),
        ("kode 123456", "123456"),
        ("OTP 123 456", "123"),
        ("buka https://example.com/rahasia", "example.com"),
        ("file a.txt dibuat", "a.txt"),
        ("api key sk-abcdefghij123456", "sk-abcdefghij123456"),
    ] {
        let caption = ringkasan_ucapan_aman("SEPELE", pesan);
        assert!(
            !caption.contains(terlarang),
            "{pesan:?} -> {caption:?} (tidak boleh mengandung {terlarang:?})"
        );
        assert!(
            caption.contains("disembunyikan"),
            "{pesan:?} -> {caption:?}"
        );
    }
}

#[test]
fn panel_reset_indikator_dan_sensor_caption_aman() {
    // Regresi JS panel: indikator bekerja wajib reset saat
    // jawaban selesai, gagal, timeout/abort, fetch sinkron
    // melempar, dan berhenti darurat; sensor caption wajib
    // membiarkan nilai aman (H2O/waktu/detik) tampil.
    let server = include_str!("../src/server.rs");
    for wajib in [
        "function resetIndikatorBekerja()",
        "if (!thinkCount) resetIndikatorBekerja();",
        "if (settled) return;",
        "doneThinking();\n    return Promise.reject(errFetch);",
        "function nilaiAmanCaption(nilai)",
        "nilaiAmanCaption(nilai) ? cocok : label + '=[rahasia]'",
        "avatarWorkStartedAt = 0;",
        "avatarStepText = '';",
        "avatarAckText = '';",
    ] {
        assert!(server.contains(wajib), "panel kehilangan: {wajib}");
    }
    // Jalur selesai dan jalur gagal/timeout sama-sama lewat
    // doneThinking sebelum render/fail dipanggil pemanggil.
    assert!(
        server.matches("doneThinking();").count() >= 3,
        "doneThinking wajib dipanggil jalur selesai, gagal, dan fetch melempar"
    );
    // Teks bekerja lama tidak boleh dihidupkan lagi sesudah
    // reset oleh caption yang menggantung.
    assert!(
        server.contains(
            "/bekerja|menunggu|kerjakan|diterima|menyusun rencana/.test(avatarCaptionText)"
        ),
        "caption bekerja wajib dibersihkan saat reset indikator"
    );
}
