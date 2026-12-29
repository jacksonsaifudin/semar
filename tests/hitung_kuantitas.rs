//! Penjumlahan/pengurangan kuantitas bersatuan sekelompok
//! pada penafsir hitung Bahasa Indonesia: hasil dalam
//! satuan sesudah "berapa" bila disebut, selain itu satuan
//! suku pertama. Kelompok beda tidak dijawab sama sekali,
//! dan bentuk lama (konversi biasa, bilangan campuran,
//! luas, kubik, anti-pecahan-palsu) tetap utuh.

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
fn tambah_kurang_satuan_sekelompok() {
    dekat("dua meter persegi ditambah tiga meter persegi berapa", 5.0);
    dekat("dua jam ditambah tiga puluh menit berapa menit", 150.0);
    dekat("lima kilometer dikurangi dua kilometer berapa", 3.0);
    // Tanpa satuan hasil: satuan suku pertama (jam).
    dekat("satu jam ditambah tiga puluh menit berapa", 1.5);
    dekat(
        "tiga kilogram ditambah lima ratus gram berapa kilogram",
        3.5,
    );
    dekat(
        "dua liter dikurangi lima ratus mililiter berapa mililiter",
        1_500.0,
    );
    dekat("setengah jam ditambah lima belas menit berapa menit", 45.0);
    dekat(
        "satu tiga perempat hektar ditambah dua ribu lima ratus meter persegi berapa hektar",
        2.0,
    );
    dekat("sepuluh menit dikurangi tiga menit berapa detik", 420.0);
    dekat("dua hari ditambah dua belas jam berapa jam", 60.0);
    dekat(
        "empat meter ditambah lima puluh sentimeter berapa meter",
        4.5,
    );
    dekat(
        "sembilan ratus gram ditambah dua ratus gram berapa kilogram",
        1.1,
    );
    dekat("tiga jam dikurangi sembilan puluh menit berapa", 1.5);
}

#[test]
fn kelompok_beda_dan_bukan_satuan_tetap_none() {
    assert_eq!(nilai("dua meter ditambah tiga kilogram berapa"), None);
    assert_eq!(nilai("bentuk persegi berapa"), None);
    assert_eq!(nilai("harga per hari berapa"), None);
    // Satuan hasil beda kelompok juga tidak dijawab, dan
    // tidak boleh bocor jadi konversi yang salah.
    assert_eq!(nilai("dua kilogram ditambah tiga meter berapa gram"), None);
    assert_eq!(
        nilai("dua jam ditambah tiga puluh menit berapa kilogram"),
        None
    );
}

#[test]
fn bentuk_lama_tetap_utuh() {
    dekat("dua jam berapa menit", 120.0);
    dekat("satu tiga perempat berapa", 1.75);
    dekat("dua kilometer persegi berapa hektar", 200.0);
    dekat("lima kubik berapa", 125.0);
}

#[test]
fn varian_operator_dan_digit() {
    dekat("dua jam tambah tiga puluh menit berapa menit", 150.0);
    dekat("dua jam plus tiga puluh menit berapa menit", 150.0);
    dekat("tiga jam kurang tiga puluh menit berapa menit", 150.0);
    dekat("tiga jam minus tiga puluh menit berapa menit", 150.0);
    dekat("3 kilogram dikurang 500 gram berapa gram", 2_500.0);
    dekat(
        "satu hektare ditambah lima are berapa meter persegi",
        10_500.0,
    );
    // Hasil negatif sah, satuan suku pertama.
    dekat("satu jam dikurangi dua jam berapa", -1.0);
}

#[test]
fn jawaban_memuat_nilai_dan_satuan_hasil() {
    let hasil = jawab_hitung("satu jam ditambah tiga puluh menit berapa").unwrap();
    assert!(hasil.jawaban.contains("1,5 jam"), "{}", hasil.jawaban);
    let hasil = jawab_hitung("dua jam ditambah tiga puluh menit berapa menit").unwrap();
    assert!(hasil.jawaban.contains("150 menit"), "{}", hasil.jawaban);
    let hasil = jawab_hitung("dua meter persegi ditambah tiga meter persegi berapa").unwrap();
    assert!(
        hasil.jawaban.contains("5 meter persegi"),
        "{}",
        hasil.jawaban
    );
}
