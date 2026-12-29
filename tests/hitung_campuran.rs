//! Regresi bilangan campuran pecahan kata, "perempat"
//! mandiri, dan postfiks "kubik" pada penafsir hitung
//! Bahasa Indonesia. Bilangan bulat di depan pecahan kata
//! adalah bagian bilangan campuran ("satu tiga perempat"
//! = 1,75), bukan dibuang dan bukan pembilangnya; bentuk
//! lama ("tiga perempat" = 0,75, "satu setengah" = 1,5)
//! dan anti-pecahan-palsu ("harga per hari") tetap utuh.

use semar::hitung::{evaluasi, jawab_hitung, tampak_hitung};

fn nilai(teks: &str) -> Option<f64> {
    jawab_hitung(teks).map(|h| h.nilai)
}

fn dekat(teks: &str, harap: f64) {
    let dapat = nilai(teks);
    assert!(
        dapat.is_some_and(|v| (v - harap).abs() < 1e-9),
        "{teks:?} harus {harap}, dapat {dapat:?}"
    );
}

#[test]
fn bilangan_campuran_pecahan_kata() {
    dekat("satu tiga perempat berapa", 1.75);
    dekat("satu dua pertiga berapa", 1.0 + 2.0 / 3.0);
    dekat("satu tiga per empat berapa", 1.75);
    dekat("tiga satu perempat berapa", 3.25);
    dekat("satu tiga perempat juta berapa", 1_750_000.0);
    dekat("satu tiga perempat ditambah seperempat berapa", 2.0);
    dekat("1 tiga perempat berapa", 1.75);
    // Bilangan bulat depan tidak boleh dibuang pada konversi.
    dekat("dua tiga perempat jam berapa menit", 165.0);
    dekat("satu tiga perempat jam berapa menit", 105.0);
}

#[test]
fn perempat_mandiri_dan_sesudah_satu() {
    dekat("perempat jam berapa menit", 15.0);
    dekat("perempat dari seratus berapa", 25.0);
    dekat("satu perempat jam berapa menit", 75.0);
    dekat("satu perempat berapa", 1.25);
    // Pembilang biasa tetap pembilang, bukan bilangan bulat.
    dekat("tiga perempat jam berapa menit", 45.0);
    dekat("dua perempat berapa", 0.5);
    dekat("satu per empat berapa", 0.25);
    dekat("satu setengah berapa", 1.5);
}

#[test]
fn kubik_postfiks_mengikat_rapat() {
    dekat("lima kubik berapa", 125.0);
    dekat("empat kubik berapa", 64.0);
    dekat("dua kubik ditambah satu berapa", 9.0);
    dekat("minus dua kubik berapa", -8.0);
    dekat("tiga perempat kubik berapa", 0.421875);
    dekat("setengah kubik berapa", 0.125);
    dekat("dua setengah kubik berapa", 15.625);
    dekat("(dua tambah tiga) kubik berapa", 125.0);
    dekat("akar kubik dari 27 berapa", 3.0);
    assert!(tampak_hitung("lima kubik"));
    assert_eq!(nilai("kubik lima berapa"), None);
    assert_eq!(nilai("lima kubik ditambah berapa"), None);
    let hasil = jawab_hitung("lima kubik berapa").unwrap();
    assert!(hasil.jawaban.contains("= 125"), "{}", hasil.jawaban);
}

#[test]
fn meter_kubik_satuan_volume_bukan_pangkat() {
    dekat("lima meter kubik berapa liter", 5_000.0);
    dekat("dua ribu liter berapa meter kubik", 2.0);
    dekat("seribu sentimeter kubik berapa liter", 1.0);
    // Tanpa satuan tujuan, "meter kubik" tidak dijawab
    // sebagai pangkat tiga dari bilangannya.
    assert_ne!(nilai("lima meter kubik berapa"), Some(125.0));
}

#[test]
fn per_bukan_pecahan_tetap_none() {
    assert_eq!(nilai("harga per hari berapa"), None);
    assert_eq!(nilai("tiga per hari berapa"), None);
    assert_eq!(nilai("satu tiga per hari berapa"), None);
    assert_eq!(evaluasi("satu tiga perempat"), Some(1.75));
    assert_eq!(evaluasi("perempat"), Some(0.25));
}
