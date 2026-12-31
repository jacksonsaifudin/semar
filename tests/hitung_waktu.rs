//! Penalaran waktu jam Bahasa Indonesia pada penafsir
//! hitung: selisih dua jam dinding (termasuk lewat tengah
//! malam), jam digeser sekian durasi, perjalanan
//! berangkat--tiba, konversi durasi majemuk, konversi antar
//! zona WIB/WITA/WIT/UTC, dan penolakan jujur atas jam
//! mustahil (25.70, 24.30, menit 60 ke atas; 24.00 dibaca
//! 00.00 hari berikutnya). "Jam berapa sekarang" dijawab
//! lokal dari jam sistem. Kalimat yang bukan pola waktu
//! tidak boleh ditelan: perintah yang memuat jam tetap
//! perintah, dan hitung biasa tidak berubah.

use semar::hitung::{jawab_hitung, tampak_hitung};

fn jawab(teks: &str) -> (f64, String) {
    let hasil =
        jawab_hitung(teks).unwrap_or_else(|| panic!("{teks:?} harus terjawab penafsir waktu"));
    (hasil.nilai, hasil.jawaban)
}

fn nilai(teks: &str, harap: f64) -> String {
    let (dapat, jawaban) = jawab(teks);
    assert!(
        (dapat - harap).abs() < 1e-9,
        "{teks:?} nilai harus {harap}, dapat {dapat} ({jawaban})"
    );
    jawaban
}

#[test]
fn selisih_dua_jam() {
    let j = nilai("selisih waktu antara pukul 07.30 dan pukul 09.15", 105.0);
    assert!(j.contains("1 jam 45 menit"), "{j}");
    assert!(j.contains("105 menit"), "{j}");
    assert!(j.contains("07.30") && j.contains("09.15"), "{j}");

    // Bentuk titik dua dan jam satu digit.
    nilai("selisih antara pukul 07:30 dan pukul 09:15", 105.0);
    nilai("berapa lama dari jam 7.30 sampai jam 9.15", 105.0);
    // Jam dieja dan bentuk lewat.
    nilai(
        "berapa lama dari pukul tujuh lewat 30 sampai pukul 09.15",
        105.0,
    );
    nilai(
        "berapa lama dari pukul tujuh tiga puluh sampai pukul sembilan lima belas",
        105.0,
    );
    // Jam yang sama: nol.
    let j = nilai("selisih antara pukul 08.00 dan pukul 08.00", 0.0);
    assert!(j.contains("0 menit"), "{j}");
}

#[test]
fn selisih_lewat_tengah_malam() {
    let j = nilai("berapa lama dari jam 22.45 sampai jam 01.15", 150.0);
    assert!(j.contains("2 jam 30 menit"), "{j}");
    assert!(j.contains("150 menit"), "{j}");
    assert!(j.contains("lewat tengah malam"), "{j}");

    let j = nilai(
        "kereta berangkat 21.15 tiba 05.45 berapa lama perjalanan",
        510.0,
    );
    assert!(j.contains("8 jam 30 menit"), "{j}");
    assert!(j.contains("510 menit"), "{j}");

    nilai(
        "rapat mulai pukul 09.00 selesai pukul 10.30 berapa lama",
        90.0,
    );
    // Akhiran pagi/sore disambiguasi ke 24 jam.
    nilai("berapa lama dari jam 8 pagi sampai jam 5 sore", 540.0);
}

#[test]
fn jam_digeser_durasi() {
    // Nilai adalah menit hasil sejak tengah malam.
    let j = nilai(
        "pukul 14.20 ditambah 95 menit jam berapa",
        15.0 * 60.0 + 55.0,
    );
    assert!(j.contains("15.55"), "{j}");

    let j = nilai("3 jam 20 menit sebelum pukul 08.10", 4.0 * 60.0 + 50.0);
    assert!(j.contains("04.50"), "{j}");

    // Durasi dieja.
    let j = nilai(
        "dua jam empat puluh lima menit setelah pukul 08.10 jam berapa",
        10.0 * 60.0 + 55.0,
    );
    assert!(j.contains("10.55"), "{j}");

    let j = nilai("setengah jam sebelum pukul 12.00", 11.0 * 60.0 + 30.0);
    assert!(j.contains("11.30"), "{j}");
}

#[test]
fn geser_melewati_tengah_malam() {
    let j = nilai("45 menit setelah pukul 23.40", 25.0);
    assert!(j.contains("00.25"), "{j}");
    assert!(j.contains("hari berikutnya"), "{j}");

    let j = nilai("45 menit sebelum pukul 00.10", 23.0 * 60.0 + 25.0);
    assert!(j.contains("23.25"), "{j}");
    assert!(j.contains("hari sebelumnya"), "{j}");
}

#[test]
fn perjalanan_berangkat_tiba() {
    let j = nilai(
        "berangkat pukul 06.40 perjalanan 2 jam 35 menit tiba jam berapa",
        9.0 * 60.0 + 15.0,
    );
    assert!(j.contains("09.15"), "{j}");

    // Kebalikannya: jam tiba dan lama perjalanan diketahui.
    let j = nilai(
        "tiba pukul 09.15 perjalanan 2 jam 35 menit berangkat jam berapa",
        6.0 * 60.0 + 40.0,
    );
    assert!(j.contains("06.40"), "{j}");
}

#[test]
fn konversi_durasi_majemuk() {
    let j = nilai("150 menit berapa jam", 2.5);
    assert!(j.contains("2 jam 30 menit"), "{j}");

    nilai("satu setengah jam berapa menit", 90.0);
    let j = nilai("dua jam empat puluh lima menit berapa menit", 165.0);
    assert!(j.contains("165 menit"), "{j}");
    nilai("1 jam 30 menit berapa menit", 90.0);
    nilai("90 menit berapa jam", 1.5);
    // Bentuk sederhana yang sudah ada tidak berubah.
    nilai("2 jam berapa menit", 120.0);
    nilai("setengah jam berapa menit", 30.0);
    nilai("45 hari berapa jam", 1080.0);
}

#[test]
fn zona_waktu() {
    let j = nilai("jam 19.00 WIB sama dengan jam berapa WIT", 21.0 * 60.0);
    assert!(j.contains("21.00 WIT"), "{j}");

    let j = nilai("pukul 10.00 WITA dalam WIB jam berapa", 9.0 * 60.0);
    assert!(j.contains("09.00 WIB"), "{j}");

    let j = nilai("jam 08.15 UTC berapa WIB", 15.0 * 60.0 + 15.0);
    assert!(j.contains("15.15 WIB"), "{j}");

    // Lewat tengah malam saat konversi zona.
    let j = nilai("jam 23.30 WIB sama dengan jam berapa WIT", 90.0);
    assert!(j.contains("01.30 WIT"), "{j}");
    assert!(j.contains("hari berikutnya"), "{j}");

    // Selisih dua zona tanpa jam.
    nilai("selisih WIB dan WIT berapa jam", 120.0);
}

#[test]
fn selisih_lintas_zona() {
    let j = nilai("selisih dari pukul 08.00 WIB sampai pukul 12.30 WIT", 150.0);
    assert!(j.contains("2 jam 30 menit"), "{j}");
    assert!(j.contains("150 menit"), "{j}");

    // Saat yang sama dalam dua zona berbeda.
    nilai("selisih antara pukul 08.00 WIB dan pukul 10.00 WIT", 0.0);
}

#[test]
fn jam_mustahil_dinyatakan_tidak_ada() {
    let j = nilai("selisih antara pukul 25.70 dan pukul 09.15", 0.0);
    assert!(j.contains("tidak ada"), "{j}");
    assert!(j.contains("25"), "{j}");
    assert!(j.contains("70"), "{j}");

    let j = nilai("45 menit setelah pukul 24.30", 0.0);
    assert!(j.contains("tidak ada"), "{j}");
    assert!(j.contains("00.30"), "{j}");

    let j = nilai("berapa lama dari pukul 07.60 sampai pukul 09.15", 0.0);
    assert!(j.contains("tidak ada"), "{j}");
    assert!(j.contains("59"), "{j}");

    // 24.00 sah: 00.00 hari berikutnya.
    let j = nilai("berapa lama dari pukul 22.00 sampai pukul 24.00", 120.0);
    assert!(j.contains("24.00"), "{j}");
    assert!(j.contains("hari berikutnya"), "{j}");
}

#[test]
fn bukan_pola_waktu_tidak_ditelan() {
    // Jam sekarang dijawab lokal dari jam sistem. Jam
    // persisnya tidak diasersikan; bentuk jawabannya dan
    // rentang nilainya (menit sejak tengah malam) yang
    // dikunci.
    let (nilai_jam, j) = jawab("jam berapa sekarang");
    assert!(j.starts_with("Sekarang pukul "), "{j}");
    assert!(j.ends_with(", Bos."), "{j}");
    assert!((0.0..1440.0).contains(&nilai_jam), "{nilai_jam}");
    assert!(tampak_hitung("jam berapa sekarang"));

    // Perintah dan pertanyaan lain yang memuat jam.
    assert!(jawab_hitung("jadwalkan rapat pukul 09.00").is_none());
    assert!(jawab_hitung("ingatkan saya pukul 07.30").is_none());
    assert!(jawab_hitung("berapa harga tiket kereta pukul 09.00").is_none());
    assert!(jawab_hitung("catat rapat pukul 09.00 sampai pukul 10.30").is_none());

    // Satu jam tanpa pola tanya waktu.
    assert!(jawab_hitung("pukul 09.00").is_none());
    assert!(jawab_hitung("rapat pukul 09.00").is_none());
}

#[test]
fn tampak_hitung_menjangkau_pertanyaan_waktu() {
    assert!(tampak_hitung(
        "selisih waktu antara pukul 07.30 dan pukul 09.15"
    ));
    assert!(tampak_hitung("45 menit setelah pukul 23.40"));
    assert!(tampak_hitung("jam 19.00 WIB sama dengan jam berapa WIT"));
    assert!(tampak_hitung(
        "berangkat pukul 06.40 perjalanan 2 jam 35 menit tiba jam berapa"
    ));
}

#[test]
fn hitung_biasa_tidak_berubah() {
    nilai("tujuh kali delapan berapa", 56.0);
    nilai("15 persen dari 2.000.000 berapa", 300_000.0);
    nilai("akar 144 berapa", 12.0);
    nilai("17 Agustus 2027 hari apa", 0.0);
}

#[test]
fn geser_dengan_dikurangi_dan_ditambahkan() {
    // Bentuk pasif penuh: "dikurangi" + durasi majemuk tidak
    // boleh jatuh ke konversi satuan generik.
    assert!(nilai("pukul 16.45 dikurangi 1 jam 50 menit", 895.0).contains("14.55"));
    assert!(nilai("pukul 16.45 dikurangkan 50 menit", 955.0).contains("15.55"));
    assert!(nilai("pukul 09.10 ditambahkan 1 jam 5 menit", 615.0).contains("10.15"));
}
