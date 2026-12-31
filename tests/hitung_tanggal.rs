//! Penalaran tanggal Bahasa Indonesia pada penafsir hitung:
//! selisih hari dua tanggal eksplisit (termasuk arah
//! mundur), tanggal digeser sekian hari, hari apa suatu
//! tanggal, umur dari tanggal lahir ke tanggal acuan, dan
//! penolakan jujur atas tanggal mustahil (29 Februari tahun
//! bukan kabisat, 31 April, 32 Januari). "Hari ini tanggal
//! berapa" dijawab lokal dari jam sistem. Kalimat yang bukan
//! pola tanggal tidak boleh ditelan: perintah yang kebetulan
//! memuat tanggal tetap perintah, dan hitung biasa tidak
//! berubah.

use semar::hitung::{jawab_hitung, tampak_hitung};

fn jawab(teks: &str) -> (f64, String) {
    let hasil =
        jawab_hitung(teks).unwrap_or_else(|| panic!("{teks:?} harus terjawab penafsir tanggal"));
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
fn selisih_hari_dua_tanggal() {
    let j = nilai("berapa hari dari 1 Januari 2027 sampai 15 Maret 2027", 73.0);
    assert!(j.contains("73 hari"), "{j}");
    assert!(
        j.contains("1 Januari 2027") && j.contains("15 Maret 2027"),
        "{j}"
    );

    nilai("selisih hari antara 1 Januari 2027 dan 15 Maret 2027", 73.0);
    nilai(
        "berapa hari antara 30 Desember 2026 dan 1 Januari 2027",
        2.0,
    );
    // Melintasi Februari kabisat: 2028 kabisat, 2027 tidak.
    nilai("berapa hari dari 1 Februari 2028 sampai 1 Maret 2028", 29.0);
    nilai("berapa hari dari 1 Februari 2027 sampai 1 Maret 2027", 28.0);
    // Tanggal sama: nol, bukan error.
    let j = nilai(
        "berapa hari dari 17 Agustus 2027 sampai 17 Agustus 2027",
        0.0,
    );
    assert!(j.contains("0 hari"), "{j}");
}

#[test]
fn selisih_mundur_dinyatakan_terang() {
    let j = nilai(
        "berapa hari dari 15 Maret 2027 sampai 1 Januari 2027",
        -73.0,
    );
    assert!(j.contains("mundur"), "{j}");
    assert!(j.contains("lebih awal"), "{j}");
    assert!(j.contains("-73"), "{j}");
}

#[test]
fn tanggal_digeser_sekian_hari() {
    let j = nilai("45 hari setelah 30 Desember 2026 tanggal berapa", 45.0);
    assert!(j.contains("Sabtu, 13 Februari 2027"), "{j}");
    assert!(j.contains("30 Desember 2026"), "{j}");

    let j = nilai("10 hari sebelum 1 Januari 2027 tanggal berapa", -10.0);
    assert!(j.contains("Selasa, 22 Desember 2026"), "{j}");

    // Jumlah hari dieja.
    let j = nilai("tujuh hari setelah 1 Januari 2027 tanggal berapa", 7.0);
    assert!(j.contains("Jumat, 8 Januari 2027"), "{j}");
    let j = nilai(
        "lima belas hari setelah 30 Desember 2026 tanggal berapa",
        15.0,
    );
    assert!(j.contains("Kamis, 14 Januari 2027"), "{j}");

    // Bentuk tanggal di depan.
    let j = nilai("30 Desember 2026 ditambah 45 hari tanggal berapa", 45.0);
    assert!(j.contains("Sabtu, 13 Februari 2027"), "{j}");
    let j = nilai("1 Januari 2027 dikurang 10 hari tanggal berapa", -10.0);
    assert!(j.contains("Selasa, 22 Desember 2026"), "{j}");

    // Melintasi pergantian tahun dan Februari kabisat.
    let j = nilai("1 hari setelah 31 Desember 2026 tanggal berapa", 1.0);
    assert!(j.contains("Jumat, 1 Januari 2027"), "{j}");
    let j = nilai("1 hari setelah 28 Februari 2028 tanggal berapa", 1.0);
    assert!(j.contains("29 Februari 2028"), "{j}");
    let j = nilai("1 hari setelah 28 Februari 2027 tanggal berapa", 1.0);
    assert!(j.contains("1 Maret 2027"), "{j}");
}

#[test]
fn hari_apa_suatu_tanggal() {
    let j = nilai("17 Agustus 2027 hari apa", 0.0);
    assert!(j.contains("Selasa"), "{j}");
    assert!(j.contains("17 Agustus 2027"), "{j}");

    let j = nilai("hari apa 17 Agustus 2027", 0.0);
    assert!(j.contains("Selasa"), "{j}");

    // Hari dieja.
    let j = nilai("tujuh belas Mei 2027 hari apa", 0.0);
    assert!(j.contains("Senin"), "{j}");
    assert!(j.contains("17 Mei 2027"), "{j}");

    // Jangkar yang diketahui: 30 Desember 2026 hari Rabu.
    let j = nilai("30 Desember 2026 hari apa", 0.0);
    assert!(j.contains("Rabu"), "{j}");
}

#[test]
fn umur_dari_tanggal_lahir() {
    let j = nilai(
        "lahir 21 April 2000 umur pada 30 Desember 2026 berapa",
        26.0,
    );
    assert!(j.contains("26 tahun 8 bulan 9 hari"), "{j}");
    assert!(
        j.contains("21 April 2000") && j.contains("30 Desember 2026"),
        "{j}"
    );

    // Belum ulang tahun pada tahun acuan: belum genap 26.
    let j = nilai("lahir 21 April 2000 umur pada 20 April 2026 berapa", 25.0);
    assert!(j.contains("25 tahun 11 bulan 30 hari"), "{j}");

    // Tepat hari ulang tahun.
    let j = nilai("lahir 21 April 2000 umur pada 21 April 2026 berapa", 26.0);
    assert!(j.contains("26 tahun"), "{j}");
    assert!(!j.contains("bulan"), "{j}");

    // Urutan acuan di depan tetap terbaca.
    nilai(
        "umur pada 30 Desember 2026 bila lahir 21 April 2000 berapa",
        26.0,
    );

    // Lahir 29 Februari: pada 28 Februari tahun bukan
    // kabisat belum genap tahun berikutnya.
    nilai(
        "lahir 29 Februari 2000 umur pada 28 Februari 2027 berapa",
        26.0,
    );
    nilai("lahir 29 Februari 2000 umur pada 1 Maret 2027 berapa", 27.0);
}

#[test]
fn tanggal_mustahil_dinyatakan_tidak_ada() {
    // 2027 bukan kabisat.
    let j = nilai("29 Februari 2027 hari apa", 0.0);
    assert!(j.contains("tidak ada"), "{j}");
    assert!(j.contains("bukan tahun kabisat"), "{j}");
    assert!(j.contains("28 hari"), "{j}");

    // 2028 kabisat: 29 Februari sah.
    let j = nilai("29 Februari 2028 hari apa", 0.0);
    assert!(j.contains("Selasa"), "{j}");
    assert!(!j.contains("tidak ada"), "{j}");

    // Tanggal mustahil lain.
    let j = nilai("31 April 2027 hari apa", 0.0);
    assert!(j.contains("tidak ada") && j.contains("30 hari"), "{j}");
    let j = nilai("32 Januari 2027 hari apa", 0.0);
    assert!(j.contains("tidak ada") && j.contains("31 hari"), "{j}");

    // Tanggal mustahil di dalam pola lain juga dijelaskan,
    // bukan dihitung seolah sah.
    let j = nilai(
        "berapa hari dari 29 Februari 2027 sampai 15 Maret 2027",
        0.0,
    );
    assert!(j.contains("tidak ada"), "{j}");
    let j = nilai("10 hari setelah 31 April 2027 tanggal berapa", 0.0);
    assert!(j.contains("tidak ada"), "{j}");
    let j = nilai(
        "lahir 29 Februari 2027 umur pada 30 Desember 2027 berapa",
        0.0,
    );
    assert!(j.contains("tidak ada"), "{j}");
}

#[test]
fn bukan_pola_tanggal_tidak_ditelan() {
    // Hari ini dijawab lokal dari jam sistem: label "Hari
    // ini" terang, ada nama hari dan nama bulan. Tanggal
    // persisnya tidak diasersikan supaya tes tidak balapan
    // dengan pergantian tengah malam.
    let j = jawab("hari ini tanggal berapa").1;
    assert!(j.starts_with("Hari ini "), "{j}");
    assert!(
        ["Senin", "Selasa", "Rabu", "Kamis", "Jumat", "Sabtu", "Minggu"]
            .iter()
            .any(|h| j.contains(h)),
        "{j}"
    );
    assert!(
        [
            "Januari",
            "Februari",
            "Maret",
            "April",
            "Mei",
            "Juni",
            "Juli",
            "Agustus",
            "September",
            "Oktober",
            "November",
            "Desember"
        ]
        .iter()
        .any(|b| j.contains(b)),
        "{j}"
    );
    assert!(tampak_hitung("hari ini tanggal berapa"));
    // Tanpa penanda hari ini/sekarang tidak ditebak.
    assert!(jawab_hitung("hari apa ini").is_none());
    assert!(!tampak_hitung("hari apa ini"));

    // Perintah dan pertanyaan lain yang memuat tanggal.
    assert!(jawab_hitung("jadwalkan rapat 17 Agustus 2027").is_none());
    assert!(jawab_hitung("ingatkan saya 7 hari setelah 1 Januari 2027").is_none());
    assert!(jawab_hitung("berapa harga tiket 17 Agustus 2027").is_none());
    assert!(jawab_hitung("catat ulang tahun 21 April 2000").is_none());

    // Satu tanggal tanpa pola tanya tanggal.
    assert!(jawab_hitung("17 Agustus 2027").is_none());
    // Umur tanpa tanggal acuan eksplisit tidak ditebak.
    assert!(jawab_hitung("lahir 21 April 2000 umur saya berapa").is_none());
}

#[test]
fn tampak_hitung_menjangkau_pertanyaan_tanggal() {
    assert!(tampak_hitung("17 Agustus 2027 hari apa"));
    assert!(tampak_hitung(
        "berapa hari dari 1 Januari 2027 sampai 15 Maret 2027"
    ));
    assert!(tampak_hitung(
        "45 hari setelah 30 Desember 2026 tanggal berapa"
    ));
    assert!(tampak_hitung(
        "lahir 21 April 2000 umur pada 30 Desember 2026 berapa"
    ));
    assert!(tampak_hitung("29 Februari 2027 hari apa"));
}

#[test]
fn hitung_biasa_tidak_berubah() {
    nilai("tujuh kali delapan berapa", 56.0);
    nilai("15 persen dari 2.000.000 berapa", 300_000.0);
    nilai("45 hari berapa jam", 1080.0);
    nilai("2 jam berapa menit", 120.0);
    nilai("akar 144 berapa", 12.0);
}
