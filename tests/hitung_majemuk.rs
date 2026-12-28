//! Regresi penafsir hitung majemuk Bahasa Indonesia: akar
//! sebagai awalan unari, pecahan kata, postfiks kuadrat, dan
//! konversi satuan berpecahan. Perilaku lama (persen-dari,
//! diskon, konversi, pangkat, kurung) wajib tetap utuh.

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
fn akar_mengikat_faktor_berikutnya_saja() {
    // Sisa ekspresi sesudah akar tidak boleh dibuang.
    dekat("akar kuadrat 144 ditambah 7 kali 3 berapa", 33.0);
    dekat("akar kuadrat dari 81 kali 2 berapa", 18.0);
    dekat("akar 144 berapa", 12.0);
    dekat("berapa akar 144", 12.0);
    dekat("akar kuadrat dari seratus empat puluh empat", 12.0);
    dekat("akar (9 tambah 16) berapa", 5.0);
    dekat("akar akar 81 berapa", 3.0);
    dekat("dua kali akar 49 ditambah satu berapa", 15.0);
    let hasil = jawab_hitung("akar kuadrat dari 81").unwrap();
    assert!(hasil.jawaban.contains("= 9"), "{}", hasil.jawaban);
}

#[test]
fn akar_pangkat_tiga_dan_derajat_lain() {
    dekat("akar pangkat tiga dari 27 berapa", 3.0);
    dekat("akar pangkat tiga dari 27 ditambah 1 berapa", 4.0);
    dekat("akar pangkat tiga dari minus 27 berapa", -3.0);
    dekat("akar pangkat 3 dari 125 berapa", 5.0);
    dekat("akar pangkat empat dari 81 berapa", 3.0);
    dekat("akar pangkat dua dari 16 berapa", 4.0);
}

#[test]
fn akar_negatif_derajat_genap_jujur_none() {
    assert_eq!(nilai("akar kuadrat dari minus 9 berapa"), None);
    assert_eq!(nilai("akar -9 berapa"), None);
    assert_eq!(nilai("akar pangkat empat dari minus 81 berapa"), None);
    // Ekspresi tak utuh sesudah akar juga None, bukan tebakan.
    assert_eq!(nilai("akar kuadrat dari berapa"), None);
    assert_eq!(nilai("akar pangkat dari 27 berapa"), None);
    assert_eq!(nilai("akar berapa"), None);
}

#[test]
fn pecahan_kata_menyatu_dan_terpisah() {
    dekat("tiga perempat dari 100 berapa", 75.0);
    dekat("tiga per empat tambah seperempat berapa", 1.0);
    dekat("dua pertiga dari 90 berapa", 60.0);
    dekat("dua per tiga dari 90 berapa", 60.0);
    dekat("tiga perlima dari 50 berapa", 30.0);
    dekat("sembilan per sepuluh dari 100 berapa", 90.0);
    dekat("tiga perempat tambah tiga perempat berapa", 1.5);
    dekat("3 perempat dari 100 berapa", 75.0);
    dekat("tiga per 4 dari 100 berapa", 75.0);
    // Pecahan lama tetap jalan.
    dekat("setengah dari delapan puluh berapa", 40.0);
    dekat("seperempat dari 100 berapa", 25.0);
    dekat("sepertiga dari 90 dikurang 5 berapa", 25.0);
}

#[test]
fn per_bukan_pecahan_tidak_jadi_hitungan_palsu() {
    assert_eq!(nilai("tiga per hari berapa"), None);
    assert_eq!(nilai("gaji dua juta per bulan berapa"), None);
    // Harga per orang bukan pecahan.
    assert_eq!(nilai("seratus ribu per dua orang berapa"), None);
    assert_eq!(nilai("dua juta per dua orang berapa"), None);
    assert!(!tampak_hitung("tiga per hari"));
    assert!(!tampak_hitung("buka chrome"));
}

#[test]
fn kuadrat_postfiks_mengikat_rapat() {
    dekat("lima kuadrat ditambah satu berapa", 26.0);
    dekat("empat kuadrat kali dua berapa", 32.0);
    dekat("lima kuadrat berapa", 25.0);
    dekat("(dua tambah tiga) kuadrat berapa", 25.0);
    dekat("minus lima kuadrat berapa", -25.0);
    dekat("akar lima kuadrat berapa", 5.0);
    assert_eq!(nilai("kuadrat lima berapa"), None);
    assert_eq!(nilai("lima kuadrat ditambah berapa"), None);
    assert!(tampak_hitung("lima kuadrat"));
}

#[test]
fn konversi_satuan_menerima_pecahan() {
    dekat("tiga perempat jam berapa menit", 45.0);
    dekat("tiga per empat jam berapa menit", 45.0);
    dekat("tiga perempat jam berapa detik", 2700.0);
    dekat("setengah dari tiga perempat jam berapa menit", 22.5);
    dekat("setengah jam berapa menit", 30.0);
    dekat("2 jam berapa menit", 120.0);
    dekat("lima kilometer berapa meter", 5000.0);
}

#[test]
fn perilaku_lama_tetap_utuh() {
    dekat("15 persen dari 2 juta ditambah 500 ribu berapa", 800_000.0);
    dekat("dua pangkat tiga ditambah satu berapa", 9.0);
    dekat("(3 tambah 4) kali 5 berapa", 35.0);
    dekat(
        "harga sejuta diskon dua puluh persen bayar berapa",
        800_000.0,
    );
    dekat("seratus dibagi empat hasilnya", 25.0);
    assert_eq!(nilai("tiga tambah berapa"), None);
    assert_eq!(nilai("buka chrome"), None);
}

#[test]
fn batas_panjang_dan_kedalaman_tetap() {
    // Akar bersarang melewati batas kedalaman parser: None.
    let dalam = format!("{}81 berapa", "akar ".repeat(40));
    assert_eq!(nilai(&dalam), None);
    // Ekspresi sangat panjang ditolak tokenisasi.
    let panjang = format!("1{}", " tambah 1".repeat(200));
    assert_eq!(evaluasi(&panjang), None);
    assert_eq!(evaluasi(""), None);
    assert_eq!(evaluasi("tiga perempat"), Some(0.75));
}

#[test]
fn tanda_depan_lebih_longgar_dari_pangkat() {
    // Konvensi baku: -2^2 = -4; kurung mengubahnya jadi 4.
    dekat("minus dua pangkat dua berapa", -4.0);
    dekat("(minus dua) pangkat dua berapa", 4.0);
    dekat("dua pangkat minus dua berapa", 0.25);
    dekat("tiga kurang minus dua berapa", 5.0);
    dekat("tiga kali minus dua berapa", -6.0);
}
