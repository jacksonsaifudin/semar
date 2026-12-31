//! Soal cerita berawalan kata kerja uang, konversi
//! jam-menit angka spesifik, konversi majemuk jam+menit,
//! dan ekspresi santai "kira-kira berapa ... minus ...".
//!
//! Pertanyaan hitung ("beli ... totalnya berapa") wajib
//! dijawab hitung lokal, bukan ditolak kanal pembayaran;
//! transaksi nyata tanpa pertanyaan hitung tetap ditolak
//! jujur. Konversi spesifik tidak boleh dijawab canned
//! "satu jam ada 60 menit".

use std::collections::{BTreeMap, BTreeSet};

use semar::engine::{Engine, SystemLauncher};
use semar::hitung::jawab_hitung;
use semar::otak_lokal::{tafsir, BelajarView};
use semar::sandbox::Sandbox;

fn apps() -> BTreeSet<String> {
    BTreeSet::from(["chrome".to_string()])
}

fn jawaban_tafsir(teks: &str) -> String {
    let hasil = tafsir(teks, &apps(), &BelajarView::default())
        .unwrap_or_else(|| panic!("otak lokal tidak menjawab: {teks}"));
    assert!(
        hasil.langkah.is_empty(),
        "{teks} jadi langkah aksi {:?}, bukan jawaban hitung",
        hasil.langkah
    );
    hasil
        .jawaban
        .unwrap_or_else(|| panic!("{teks} tanpa jawaban"))
}

fn mesin() -> (Engine, std::path::PathBuf) {
    let dir = std::env::temp_dir().join(format!(
        "semar-soal-cerita-{}-{}",
        std::process::id(),
        semar::sha256::random_hex(4)
    ));
    std::fs::create_dir_all(&dir).unwrap();
    let sandbox = Sandbox::open(&dir.join("sandbox")).unwrap();
    let engine = Engine::new(sandbox, BTreeMap::new(), Box::new(SystemLauncher)).unwrap();
    (engine, dir)
}

#[test]
fn soal_cerita_beli_dijawab_hitung_bukan_transaksi() {
    let (engine, dir) = mesin();
    for (kalimat, harap) in [
        (
            "Beli barang pertama Rp34.000 dan 6 barang kedua masing-masing Rp50.000. Total belanjanya berapa?",
            "Rp334.000",
        ),
        (
            "Beli kopi Rp83.500, bayar pakai uang Rp200.000. Kembaliannya berapa?",
            "Rp116.500",
        ),
        (
            "Beli 4 buku masing-masing Rp12.500. Totalnya berapa?",
            "Rp50.000",
        ),
        (
            "Beli 3 pensil seharga Rp2.000 per pensil. Totalnya berapa?",
            "Rp6.000",
        ),
        (
            "Beli baju Rp150.000 dibayar Rp200.000, kembaliannya berapa?",
            "Rp50.000",
        ),
        (
            "Beli kopi Rp20.000 dan roti Rp35.500 bayar Rp100.000 kembaliannya berapa?",
            "Rp44.500",
        ),
        (
            "Bayar pakai uang Rp200.000 untuk kopi Rp83.500, kembaliannya berapa?",
            "Rp116.500",
        ),
        (
            "tolong beli 4 buku masing-masing Rp12.500 totalnya berapa",
            "Rp50.000",
        ),
    ] {
        let hasil = engine.handle_command(kalimat);
        assert!(!hasil.failed, "{kalimat} gagal: {}", hasil.message);
        assert!(
            hasil.message.contains(harap),
            "{kalimat} harus {harap}: {}",
            hasil.message
        );
        assert!(
            !hasil.message.contains("kanal pembayaran"),
            "{kalimat} ditolak transaksi: {}",
            hasil.message
        );
    }
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn transaksi_nyata_tetap_ditolak_jujur() {
    let (engine, dir) = mesin();
    for kalimat in [
        "Beli kopi Rp50.000",
        "beli saham 100 lembar",
        "bayar Rp50.000 ke Budi",
        "transfer Rp100.000 ke Budi",
        "jual saham 100 lembar",
        // Ada kata berapa tetapi bukan soal hitung yang
        // bisa dijawab lokal: tetap bukan jawaban karangan.
        "beli kopi berapa harganya?",
    ] {
        let hasil = engine.handle_command(kalimat);
        assert!(
            hasil.failed,
            "{kalimat} harus gagal jujur: {}",
            hasil.message
        );
        assert!(
            hasil.message.contains("kanal pembayaran"),
            "{kalimat}: {}",
            hasil.message
        );
    }
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn konversi_jam_menit_spesifik_dihitung() {
    for (kalimat, harap) in [
        ("Berapa menit dalam 3 jam?", "180"),
        ("3 jam berapa menit?", "180"),
        ("dua jam berapa menit", "120"),
        ("setengah jam berapa menit", "30"),
        ("2,5 jam berapa menit?", "150"),
        ("90 menit berapa jam?", "1 jam 30 menit"),
        ("berapa jam dalam 180 menit?", "3 jam"),
        ("1 jam 30 menit berapa menit?", "90"),
        ("1 jam berapa menit?", "60"),
    ] {
        let jawaban = jawaban_tafsir(kalimat);
        assert!(jawaban.contains(harap), "{kalimat}: {jawaban}");
        assert!(
            !jawaban.starts_with("Satu jam ada"),
            "{kalimat} dijawab canned: {jawaban}"
        );
    }
    // Pertanyaan generik satu jam tetap fakta canned.
    assert!(jawaban_tafsir("satu jam berapa menit?").contains("60"));
    assert!(jawaban_tafsir("berapa menit dalam satu jam?").contains("60"));
}

#[test]
fn konversi_majemuk_jam_dan_menit() {
    let (engine, dir) = mesin();
    for (kalimat, harap) in [
        (
            "190 menit sama dengan berapa jam dan berapa menit?",
            "3 jam 10 menit",
        ),
        (
            "190 menit itu sama dengan berapa jam dan berapa menit?",
            "3 jam 10 menit",
        ),
        (
            "75 menit sama dengan berapa jam dan berapa menit?",
            "1 jam 15 menit",
        ),
    ] {
        assert!(jawaban_tafsir(kalimat).contains(harap), "{kalimat}");
        let hasil = engine.handle_command(kalimat);
        assert!(!hasil.failed, "{kalimat} gagal: {}", hasil.message);
        assert_eq!(hasil.classification, "SEPELE", "{}", hasil.message);
        assert!(
            hasil.message.contains(harap),
            "{kalimat}: {}",
            hasil.message
        );
    }
    // Bingkai isi bebas tidak direbut konversi majemuk.
    let catat = tafsir(
        "catat beli kopi Rp83.500 bayar pakai uang Rp200.000 kembaliannya berapa",
        &apps(),
        &BelajarView::default(),
    )
    .unwrap();
    assert_eq!(catat.langkah.len(), 1, "{catat:?}");
    assert!(catat.langkah[0].starts_with("catat "), "{catat:?}");
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn kira_kira_minus_dan_plus() {
    for (kalimat, harap) in [
        ("Kira-kira berapa 941 minus 778?", 163.0),
        ("kira-kira 941 minus 778 berapa?", 163.0),
        ("Kira-kira berapa 941 plus 778?", 1719.0),
        ("Kira-kira berapa 941 dikurangi 778?", 163.0),
        ("Kira-kira berapa minus 56 ditambah 51.", -5.0),
        ("Kira-kira berapa 24 - 90?", -66.0),
    ] {
        let hasil =
            jawab_hitung(kalimat).unwrap_or_else(|| panic!("{kalimat} harus terjawab lokal"));
        assert!(
            (hasil.nilai - harap).abs() < 1e-9,
            "{kalimat} harus {harap}: {}",
            hasil.jawaban
        );
    }
    assert!(jawaban_tafsir("Kira-kira berapa 941 minus 778?").contains("163"));
}

#[test]
fn mata_uang_negara_tidak_tertukar_soal_cerita() {
    assert!(jawaban_tafsir("Jepang pakai uang apa").contains("yen"));
    assert!(jawaban_tafsir("mata uang Jepang apa").contains("yen"));
    // "pakai uang" pada soal kembalian bukan mata uang.
    let jawaban =
        jawaban_tafsir("Beli kopi Rp83.500, bayar pakai uang Rp200.000. Kembaliannya berapa?");
    assert!(jawaban.contains("Rp116.500"), "{jawaban}");
    assert!(!jawaban.contains("Mata uang"), "{jawaban}");
}
