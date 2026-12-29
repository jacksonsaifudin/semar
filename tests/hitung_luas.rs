//! Regresi satuan luas dua kata "X persegi" pada konversi
//! satuan Bahasa Indonesia. Satuan dua kata menang atas
//! satuan panjang satu kata di depannya ("meter persegi"
//! adalah luas, bukan panjang), faktornya ke meter persegi
//! sejajar hektar/are, dan "persegi" tanpa dasar panjang
//! ("bentuk persegi", "lima persegi") bukan satuan.

use semar::hitung::jawab_hitung;

fn nilai(teks: &str) -> Option<f64> {
    jawab_hitung(teks).map(|h| h.nilai)
}

fn dekat(teks: &str, harap: f64) {
    let dapat = nilai(teks);
    let toleransi = 1e-9 * harap.abs().max(1.0);
    assert!(
        dapat.is_some_and(|v| (v - harap).abs() < toleransi),
        "{teks:?} harus {harap}, dapat {dapat:?}"
    );
}

#[test]
fn luas_persegi_ke_hektar_dan_are() {
    dekat("satu hektar berapa meter persegi", 10_000.0);
    dekat("satu hektare berapa meter persegi", 10_000.0);
    dekat("dua kilometer persegi berapa hektar", 200.0);
    dekat("tiga are berapa meter persegi", 300.0);
    dekat("setengah hektar berapa meter persegi", 5_000.0);
    dekat("satu tiga perempat hektar berapa meter persegi", 17_500.0);
    dekat("25000 meter persegi berapa hektar", 2.5);
    dekat("satu kilometer persegi berapa meter persegi", 1_000_000.0);
}

#[test]
fn luas_persegi_antar_skala() {
    dekat("lima meter persegi berapa sentimeter persegi", 50_000.0);
    dekat("empat desimeter persegi berapa sentimeter persegi", 400.0);
    dekat("satu meter persegi berapa desimeter persegi", 100.0);
    dekat("satu sentimeter persegi berapa milimeter persegi", 100.0);
    dekat("dua meter persegi berapa kilometer persegi", 0.000_002);
    let hasil = jawab_hitung("lima meter persegi berapa sentimeter persegi").unwrap();
    assert!(hasil.jawaban.contains("meter persegi"), "{}", hasil.jawaban);
    assert!(
        hasil.jawaban.contains("sentimeter persegi"),
        "{}",
        hasil.jawaban
    );
}

#[test]
fn persegi_tanpa_dasar_bukan_satuan() {
    assert_eq!(nilai("bentuk persegi berapa"), None);
    assert_eq!(nilai("lima persegi berapa"), None);
    // Penjumlahan satuan luas sekelompok dijawab sebagai
    // kuantitas bersatuan, bukan konversi.
    dekat("dua meter persegi ditambah tiga meter persegi berapa", 5.0);
}

#[test]
fn panjang_dan_kubik_tetap_utuh() {
    dekat("lima meter berapa sentimeter", 500.0);
    dekat("lima meter kubik berapa liter", 5_000.0);
    dekat("lima kubik berapa", 125.0);
    dekat("dua jam berapa menit", 120.0);
    assert_eq!(nilai("harga per hari berapa"), None);
}
