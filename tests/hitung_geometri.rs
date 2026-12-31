//! Geometri dasar Bahasa Indonesia pada penafsir hitung:
//! luas dan keliling bangun datar lazim serta volume kubus,
//! balok, dan tabung. Parameternya berlabel lengkap dengan
//! urutan bebas, angkanya digit, desimal koma, atau dieja,
//! satuannya mengikuti yang disebut, dan pi memakai konvensi
//! sekolah. Kalimat yang parameternya kurang/tidak sah dan
//! frasa penalaran lain tidak ditelan.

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

fn jawaban(teks: &str) -> String {
    jawab_hitung(teks)
        .unwrap_or_else(|| panic!("{teks:?} harus terjawab"))
        .jawaban
}

#[test]
fn luas_dan_keliling_persegi() {
    dekat("berapa luas persegi dengan sisi 5 cm", 25.0);
    dekat("luas persegi yang sisinya 9", 81.0);
    dekat("hitung keliling persegi sisi delapan", 32.0);
    dekat("keliling persegi dengan panjang sisi 7,5 cm", 30.0);
    let hasil = jawaban("berapa luas persegi dengan sisi 5 cm");
    assert!(hasil.contains("sisi × sisi"), "{hasil}");
    assert!(hasil.contains("25 cm persegi"), "{hasil}");
    // Tanpa satuan yang disebut, hasil tanpa satuan.
    let hasil = jawaban("hitung keliling persegi sisi delapan");
    assert!(hasil.contains("= 32, Bos."), "{hasil}");
}

#[test]
fn luas_dan_keliling_persegi_panjang() {
    dekat(
        "berapa luas persegi panjang dengan panjang 12 cm dan lebar 8 cm",
        96.0,
    );
    // Urutan parameter bebas.
    dekat(
        "persegi panjang dengan lebar 8 cm dan panjang 12 cm luasnya berapa",
        96.0,
    );
    dekat(
        "hitung keliling persegi panjang panjang dua belas lebar delapan",
        40.0,
    );
    dekat("luas persegi panjang panjang 2,5 m lebar 4 m", 10.0);
    let hasil = jawaban("berapa luas persegi panjang dengan panjang 12 cm dan lebar 8 cm");
    assert!(hasil.contains("panjang × lebar"), "{hasil}");
    assert!(hasil.contains("96 cm persegi"), "{hasil}");
    let hasil = jawaban("hitung keliling persegi panjang panjang 12 cm lebar 8 cm");
    assert!(hasil.contains("40 cm"), "{hasil}");
}

#[test]
fn luas_dan_keliling_segitiga() {
    dekat(
        "berapa luas segitiga dengan alas 10 cm dan tinggi 6 cm",
        30.0,
    );
    dekat("luas segitiga alas delapan tinggi enam", 24.0);
    dekat(
        "hitung keliling segitiga dengan sisi 3, sisi 4, dan sisi 5",
        12.0,
    );
    dekat(
        "keliling segitiga sisi pertama 5 cm, sisi kedua 12 cm, sisi ketiga 13 cm",
        30.0,
    );
    dekat(
        "berapa keliling segitiga yang sisi-sisinya 3, 4, dan 5",
        12.0,
    );
    let hasil = jawaban("berapa luas segitiga dengan alas 10 cm dan tinggi 6 cm");
    assert!(hasil.contains("alas × tinggi ÷ 2"), "{hasil}");
    assert!(hasil.contains("30 cm persegi"), "{hasil}");
}

#[test]
fn luas_dan_keliling_lingkaran() {
    // Jari-jari kelipatan 7 memakai pi 22/7.
    dekat("berapa luas lingkaran dengan jari-jari 7 cm", 154.0);
    dekat("hitung keliling lingkaran diameter 14 cm", 44.0);
    dekat("luas lingkaran diameter 14", 154.0);
    // Diameter kelipatan 7 juga memakai pi 22/7, termasuk
    // diameter 7 yang jari-jarinya 3,5.
    dekat("berapa keliling lingkaran dengan diameter 7 cm", 22.0);
    dekat("berapa luas lingkaran dengan jari-jari 3,5 cm", 38.5);
    dekat("keliling lingkaran dengan jari-jari 3,5 cm", 22.0);
    dekat("keliling lingkaran dengan jari-jari 10,5 cm", 66.0);
    // Selain itu pi 3,14.
    dekat("berapa luas lingkaran jari-jari 10 cm", 314.0);
    dekat("keliling lingkaran dengan jari-jari 10 cm", 62.8);
    dekat("luas lingkaran dengan diameter 20 cm", 314.0);
    dekat("keliling lingkaran dengan diameter 20 cm", 62.8);
    dekat("berapa luas lingkaran jari-jari 7,5 cm", 176.625);
    dekat("keliling lingkaran berjari-jari tujuh", 44.0);
    let hasil = jawaban("berapa luas lingkaran dengan jari-jari 7 cm");
    assert!(hasil.contains("pi = 22/7"), "{hasil}");
    assert!(hasil.contains("154 cm persegi"), "{hasil}");
    let hasil = jawaban("berapa keliling lingkaran dengan diameter 7 cm");
    assert!(hasil.contains("pi = 22/7"), "{hasil}");
    assert!(hasil.contains("22 cm"), "{hasil}");
    let hasil = jawaban("berapa luas lingkaran dengan jari-jari 3,5 cm");
    assert!(hasil.contains("pi = 22/7"), "{hasil}");
    assert!(hasil.contains("38,5 cm persegi"), "{hasil}");
    let hasil = jawaban("berapa luas lingkaran jari-jari 10 cm");
    assert!(hasil.contains("pi = 3,14"), "{hasil}");
    assert!(hasil.contains("314 cm persegi"), "{hasil}");
    // Diameter disebut, jari-jari turunannya ikut disebut.
    let hasil = jawaban("luas lingkaran dengan diameter 20 cm");
    assert!(hasil.contains("jari-jari = 10 cm"), "{hasil}");
    let hasil = jawaban("hitung keliling lingkaran diameter 14 cm");
    assert!(hasil.contains("pi × diameter"), "{hasil}");
    assert!(hasil.contains("44 cm"), "{hasil}");
}

#[test]
fn luas_trapesium_jajar_genjang_belah_ketupat_layang_layang() {
    dekat(
        "berapa luas trapesium dengan sisi sejajar 8 cm dan 12 cm serta tinggi 5 cm",
        50.0,
    );
    dekat(
        "luas trapesium tinggi 5, sisi atas 8, dan sisi bawah 12",
        50.0,
    );
    dekat(
        "berapa luas jajar genjang dengan alas 9 cm dan tinggi 4 cm",
        36.0,
    );
    dekat(
        "luas belah ketupat dengan diagonal pertama 8 cm dan diagonal kedua 6 cm",
        24.0,
    );
    dekat("berapa luas layang-layang yang diagonalnya 10 dan 6", 30.0);
    dekat("luas layang-layang d1 10 cm d2 6 cm", 30.0);
    let hasil =
        jawaban("berapa luas trapesium dengan sisi sejajar 8 cm dan 12 cm serta tinggi 5 cm");
    assert!(hasil.contains("50 cm persegi"), "{hasil}");
    let hasil = jawaban("luas belah ketupat dengan diagonal pertama 8 cm dan diagonal kedua 6 cm");
    assert!(
        hasil.contains("diagonal pertama × diagonal kedua ÷ 2"),
        "{hasil}"
    );
    assert!(hasil.contains("24 cm persegi"), "{hasil}");
}

#[test]
fn volume_kubus_balok_tabung() {
    dekat("berapa volume kubus dengan rusuk 5 cm", 125.0);
    dekat("volume kubus yang sisinya lima", 125.0);
    dekat(
        "hitung volume balok dengan panjang 5 cm, lebar 4 cm, dan tinggi 3 cm",
        60.0,
    );
    dekat("volume balok tinggi 3, lebar 4, panjang 5", 60.0);
    // Jari-jari kelipatan 7 memakai pi 22/7.
    dekat(
        "berapa volume tabung dengan jari-jari 7 cm dan tinggi 10 cm",
        1540.0,
    );
    // Diameter 7 berarti jari-jari 3,5, tetap pi 22/7.
    dekat("volume tabung diameter 7 cm tinggi 10 cm", 385.0);
    // Diameter 10 berarti jari-jari 5, pi 3,14.
    dekat("volume tabung diameter 10 cm tinggi 10 cm", 785.0);
    dekat(
        "tolong hitungkan volume tabung jari-jari lima tinggi sepuluh",
        785.0,
    );
    let hasil = jawaban("berapa volume kubus dengan rusuk 5 cm");
    assert!(hasil.contains("rusuk × rusuk × rusuk"), "{hasil}");
    assert!(hasil.contains("125 cm kubik"), "{hasil}");
    let hasil = jawaban("berapa volume tabung dengan jari-jari 7 cm dan tinggi 10 cm");
    assert!(hasil.contains("pi = 22/7"), "{hasil}");
    assert!(hasil.contains("1.540 cm kubik"), "{hasil}");
}

#[test]
fn angka_desimal_koma_dieja_dan_satuan() {
    dekat("luas persegi sisi 7,5 cm", 56.25);
    dekat(
        "luas persegi panjang panjang dua belas cm lebar delapan cm",
        96.0,
    );
    dekat("berapa luas persegi sisi 2 m", 4.0);
    dekat("keliling persegi sisi 250 mm", 1000.0);
    dekat("volume balok panjang 20 cm lebar 10 cm tinggi 5 cm", 1000.0);
    // Satuan campuran disamakan ke satuan pertama yang disebut.
    dekat("luas persegi panjang panjang 1,5 m lebar 80 cm", 1.2);
    let hasil = jawaban("luas persegi sisi 7,5 cm");
    assert!(hasil.contains("56,25 cm persegi"), "{hasil}");
    let hasil = jawaban("keliling persegi sisi 250 mm");
    assert!(hasil.contains("1.000 mm"), "{hasil}");
    let hasil = jawaban("berapa luas persegi sisi 2 m");
    assert!(hasil.contains("4 m persegi"), "{hasil}");
    let hasil = jawaban("volume balok panjang 20 cm lebar 10 cm tinggi 5 cm");
    assert!(hasil.contains("1.000 cm kubik"), "{hasil}");
}

#[test]
fn parameter_tidak_lengkap_atau_tidak_sah_tidak_dijawab() {
    assert_eq!(nilai("berapa luas rumahmu"), None);
    assert_eq!(nilai("berapa luas persegi"), None);
    assert_eq!(nilai("luas persegi panjang panjang 12 cm"), None);
    assert_eq!(nilai("berapa luas lingkaran"), None);
    assert_eq!(nilai("volume tabung jari-jari 7 cm"), None);
    assert_eq!(nilai("keliling segitiga sisi 3 dan sisi 4"), None);
    assert_eq!(nilai("luas trapesium sisi sejajar 8 tinggi 5"), None);
    assert_eq!(nilai("luas belah ketupat diagonal pertama 8"), None);
    assert_eq!(nilai("luas persegi sisi 0 cm"), None);
    assert_eq!(nilai("luas persegi sisi minus lima"), None);
    assert_eq!(nilai("volume kubus rusuk -5"), None);
    assert_eq!(nilai("volume tabung jari-jari 7 tinggi 0"), None);
    // Jari-jari dan diameter yang tidak konsisten.
    assert_eq!(nilai("luas lingkaran jari-jari 5 diameter 14"), None);
    // Parameter ganda dan parameter yang bukan milik bentuknya.
    assert_eq!(
        nilai("luas persegi panjang panjang 12 panjang 10 lebar 8"),
        None
    );
    assert_eq!(nilai("luas lingkaran jari-jari 7 tinggi 5"), None);
    // Besaran yang tidak didukung untuk bentuk itu.
    assert_eq!(
        nilai("keliling trapesium sisi sejajar 8 dan 12 tinggi 5"),
        None
    );
    assert_eq!(nilai("volume persegi sisi 5"), None);
    assert_eq!(nilai("luas kubus rusuk 5"), None);
    // Pertanyaan geometri tidak lengkap tidak dijawab separuh
    // sebagai konversi satuan.
    assert_eq!(nilai("luas persegi sisi 0 cm berapa meter"), None);
}

#[test]
fn perintah_dan_frasa_penalaran_lain_tidak_ditelan() {
    assert_eq!(nilai("buka kalkulator"), None);
    assert_eq!(
        nilai("buka kalkulator lalu hitung luas persegi sisi 5"),
        None
    );
    // Diskon, statistik, tanggal, waktu, dan konversi satuan
    // tetap dijawab penalarannya masing-masing.
    dekat(
        "harga sejuta diskon dua puluh persen bayar berapa",
        800_000.0,
    );
    dekat("berapa median dari 1, 2, 3", 2.0);
    dekat("selisih waktu antara pukul 07.30 dan pukul 09.15", 105.0);
    dekat("lima meter berapa sentimeter", 500.0);
    dekat("satu hektar berapa meter persegi", 10_000.0);
    let hasil = jawaban("30 Desember 2026 hari apa");
    assert!(hasil.contains("Rabu"), "{hasil}");
}
