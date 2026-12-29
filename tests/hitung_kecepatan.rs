//! Satuan kecepatan dan suhu Kelvin pada penafsir hitung
//! Bahasa Indonesia. Faktor kecepatan eksak terhadap meter
//! per detik: kilometer per jam 5/18, mil per jam 0,44704,
//! knot 463/900. Satuan di dalam frasa kecepatan ("jam" pada
//! "kilometer per jam", "mil" pada "mil per jam") tidak
//! boleh terbaca satuan waktu/panjang terpisah, dan konversi
//! kecepatan ke kelompok lain tidak dijawab. Kelvin masuk
//! jalur suhu khusus tanpa kata "derajat" di depannya.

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
fn konversi_kecepatan_semua_arah_pokok() {
    dekat("36 kilometer per jam berapa meter per detik", 10.0);
    dekat("10 meter per detik berapa kilometer per jam", 36.0);
    dekat("60 mil per jam berapa meter per detik", 60.0 * 0.44704);
    dekat(
        "60 mil per jam berapa kilometer per jam",
        60.0 * 0.44704 * 18.0 / 5.0,
    );
    dekat(
        "100 kilometer per jam berapa mil per jam",
        100.0 * (5.0 / 18.0) / 0.44704,
    );
    dekat("18 knot berapa meter per detik", 9.26);
    dekat("18 knot berapa kilometer per jam", 33.336);
    dekat("10 meter per detik berapa knot", 10.0 / (463.0 / 900.0));
    dekat(
        "50 kilometer per jam berapa knot",
        50.0 * (5.0 / 18.0) / (463.0 / 900.0),
    );
    dekat(
        "30 knot berapa mil per jam",
        30.0 * (463.0 / 900.0) / 0.44704,
    );
    dekat(
        "60 mph berapa kilometer per jam",
        60.0 * 0.44704 * 18.0 / 5.0,
    );
    dekat("1 mph berapa kilometer per jam", 1.609344);
    // Alias satuannya sendiri: nilai tidak berubah.
    dekat("60 mph berapa mil per jam", 60.0);
    dekat("60 km per jam berapa kilometer per jam", 60.0);
}

#[test]
fn bentuk_kecepatan_lain_dan_kata_indonesia() {
    dekat("72 km per jam berapa meter per detik", 20.0);
    dekat(
        "dua puluh knot berapa meter per detik",
        20.0 * 463.0 / 900.0,
    );
    dekat(
        "tiga puluh enam kilometer per jam berapa meter per detik",
        10.0,
    );
    dekat("sepuluh meter per detik berapa km per jam", 36.0);
    dekat("lima puluh mil per jam berapa mph", 50.0);
    // Garis miring terpecah rapi oleh tokenisasi.
    dekat("36 km/jam berapa m/detik", 10.0);
    dekat("10 m/detik berapa km/jam", 36.0);
    dekat("36 kilometer/jam berapa meter/detik", 10.0);
}

#[test]
fn tambah_kurang_kecepatan_sekelompok() {
    dekat("60 km/jam ditambah 10 m/detik berapa km/jam", 96.0);
    dekat(
        "36 kilometer per jam ditambah 5 meter per detik berapa kilometer per jam",
        54.0,
    );
    dekat(
        "20 meter per detik dikurangi 36 kilometer per jam berapa meter per detik",
        10.0,
    );
    dekat("18 knot ditambah 18 knot berapa meter per detik", 18.52);
    dekat("60 mph dikurangi 30 mil per jam berapa mph", 30.0);
    // Tanpa satuan hasil: satuan suku pertama.
    dekat(
        "36 kilometer per jam ditambah 10 meter per detik berapa",
        72.0,
    );
}

#[test]
fn jebakan_kelompok_lain_tetap_none() {
    // "jam" di dalam frasa kecepatan bukan satuan waktu,
    // "mil" di dalamnya bukan satuan panjang.
    assert_eq!(nilai("5 kilometer per jam berapa meter"), None);
    assert_eq!(nilai("5 kilometer per jam berapa detik"), None);
    assert_eq!(nilai("5 kilometer per jam berapa jam"), None);
    assert_eq!(nilai("10 knot berapa kilogram"), None);
    assert_eq!(nilai("60 mil per jam berapa kilometer"), None);
    assert_eq!(nilai("60 mil per jam berapa jam"), None);
    assert_eq!(nilai("10 meter per detik berapa meter"), None);
    assert_eq!(nilai("36 km/jam berapa meter"), None);
    // Penjumlahan beda kelompok juga tidak dijawab.
    assert_eq!(
        nilai("36 kilometer per jam ditambah 3 meter berapa kilometer per jam"),
        None
    );
    assert_eq!(
        nilai("36 kilometer per jam ditambah 3 jam berapa kilometer per jam"),
        None
    );
    assert_eq!(
        nilai("10 meter per detik ditambah 2 kilogram berapa meter per detik"),
        None
    );
}

#[test]
fn kelvin_semua_arah() {
    dekat("0 celsius berapa kelvin", 273.15);
    dekat("100 celsius berapa kelvin", 373.15);
    dekat("273,15 kelvin berapa celsius", 0.0);
    dekat("300 kelvin berapa celsius", 26.85);
    dekat("0 kelvin berapa celsius", -273.15);
    dekat("32 fahrenheit berapa kelvin", 273.15);
    dekat("212 fahrenheit berapa kelvin", 373.15);
    dekat("273,15 kelvin berapa fahrenheit", 32.0);
    dekat("373,15 kelvin berapa fahrenheit", 212.0);
    dekat("suhu tiga puluh derajat celsius berapa kelvin", 303.15);
    dekat("dua ratus kelvin berapa celsius", -73.15);
}

#[test]
fn kelvin_negatif_dan_celsius_fahrenheit_tidak_regresi() {
    dekat("minus empat puluh celsius berapa kelvin", 233.15);
    dekat("-40 celsius berapa kelvin", 233.15);
    dekat("minus sepuluh derajat celsius berapa fahrenheit", 14.0);
    dekat("100 celsius ke fahrenheit", 212.0);
    dekat("212 fahrenheit ke celsius", 100.0);
    dekat("-40 celsius berapa fahrenheit", -40.0);
    dekat("-40 fahrenheit berapa celsius", -40.0);
}

#[test]
fn suhu_ke_bukan_suhu_tetap_none() {
    assert_eq!(nilai("300 kelvin berapa meter"), None);
    assert_eq!(nilai("300 kelvin berapa kilogram"), None);
    assert_eq!(nilai("100 celsius berapa meter"), None);
    assert_eq!(nilai("100 fahrenheit berapa detik"), None);
    assert_eq!(nilai("300 kelvin berapa kilometer per jam"), None);
}

#[test]
fn jawaban_kelvin_tanpa_derajat() {
    let hasil = jawab_hitung("0 celsius berapa kelvin").unwrap();
    assert!(hasil.jawaban.contains("273,15 kelvin"), "{}", hasil.jawaban);
    assert!(
        !hasil
            .jawaban
            .to_ascii_lowercase()
            .contains("derajat kelvin"),
        "{}",
        hasil.jawaban
    );
    let hasil = jawab_hitung("300 kelvin berapa celsius").unwrap();
    assert!(hasil.jawaban.contains("300 kelvin"), "{}", hasil.jawaban);
    assert!(
        hasil.jawaban.contains("26,85 derajat Celsius"),
        "{}",
        hasil.jawaban
    );
}

#[test]
fn jawaban_kecepatan_memuat_satuan_hasil() {
    let hasil = jawab_hitung("36 kilometer per jam berapa meter per detik").unwrap();
    assert!(
        hasil.jawaban.contains("10 meter per detik"),
        "{}",
        hasil.jawaban
    );
    let hasil = jawab_hitung("60 km/jam ditambah 10 m/detik berapa km/jam").unwrap();
    assert!(hasil.jawaban.contains("96 km/jam"), "{}", hasil.jawaban);
}
