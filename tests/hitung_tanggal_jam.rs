//! Penalaran gabungan tanggal dan jam Bahasa Indonesia
//! pada penafsir hitung: selisih dua titik tanggal-jam
//! (berarah dan simetris, lintas tengah malam, akhir
//! bulan, akhir tahun, Februari kabisat, beda zona) dan
//! satu titik digeser sekian durasi menit/jam/hari/minggu
//! majemuk, digit maupun dieja. Tanggal dan jam mustahil
//! dinyatakan tidak ada beserta alasannya. Kalimat yang
//! bukan pola gabungan tidak boleh ditelan: perintah yang
//! memuat tanggal-jam tetap perintah, pernyataan tanpa
//! tanya tetap pernyataan, dan pertanyaan tanggal saja
//! maupun jam saja tetap dijawab penalaran lamanya.

use semar::hitung::{jawab_hitung, tampak_hitung};

fn jawab(teks: &str) -> (f64, String) {
    let hasil = jawab_hitung(teks)
        .unwrap_or_else(|| panic!("{teks:?} harus terjawab penafsir tanggal-jam"));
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
fn selisih_dua_titik_berarah() {
    let j = nilai(
        "berapa lama dari 30 Desember 2026 pukul 08.00 sampai 1 Januari 2027 pukul 10.30",
        3030.0,
    );
    assert!(j.contains("2 hari 2 jam 30 menit"), "{j}");
    assert!(j.contains("total 50,5 jam atau 3.030 menit"), "{j}");
    assert!(
        j.contains("30 Desember 2026 pukul 08.00") && j.contains("1 Januari 2027 pukul 10.30"),
        "{j}"
    );

    // Lintas tengah malam dalam satu malam.
    let j = nilai(
        "berapa lama dari 30 Desember 2026 pukul 22.45 sampai 31 Desember 2026 pukul 01.15",
        150.0,
    );
    assert!(j.contains("0 hari 2 jam 30 menit"), "{j}");
    assert!(j.contains("total 2,5 jam atau 150 menit"), "{j}");

    // Jam dieja di kedua titik.
    nilai(
        "berapa lama dari 30 Desember 2026 pukul delapan sampai 30 Desember 2026 pukul sepuluh",
        120.0,
    );

    // Titik yang sama: nol, bukan error.
    let j = nilai(
        "berapa lama dari 30 Desember 2026 pukul 08.00 sampai 30 Desember 2026 pukul 08.00",
        0.0,
    );
    assert!(j.contains("saat yang sama"), "{j}");
    assert!(j.contains("0 hari 0 jam 0 menit"), "{j}");
}

#[test]
fn selisih_antara_simetris_dan_mundur_terang() {
    // "antara" simetris: urutan dibalik hasilnya sama.
    nilai(
        "selisih waktu antara 30 Desember 2026 pukul 08.00 dan 1 Januari 2027 pukul 10.30",
        3030.0,
    );
    let j = nilai(
        "selisih waktu antara 1 Januari 2027 pukul 10.30 dan 30 Desember 2026 pukul 08.00",
        3030.0,
    );
    assert!(j.contains("2 hari 2 jam 30 menit"), "{j}");

    // Bentuk arah yang mundur dinyatakan terang-terangan.
    let j = nilai(
        "berapa lama dari 1 Januari 2027 pukul 10.30 sampai 30 Desember 2026 pukul 08.00",
        -3030.0,
    );
    assert!(j.contains("mundur"), "{j}");
    assert!(j.contains("lebih awal 2 hari 2 jam 30 menit"), "{j}");
}

#[test]
fn selisih_kabisat_dan_bentuk_angka() {
    // 2028 kabisat: 28 Februari 23.00 ke 1 Maret 01.00
    // melewati 29 Februari, jadi 26 jam; 2027 hanya 2 jam.
    nilai(
        "berapa lama dari 28 Februari 2028 pukul 23.00 sampai 1 Maret 2028 pukul 01.00",
        1560.0,
    );
    nilai(
        "berapa lama dari 28 Februari 2027 pukul 23.00 sampai 1 Maret 2027 pukul 01.00",
        120.0,
    );

    // Tanggal bentuk angka garis miring dan titik.
    let j = nilai(
        "berapa lama dari 30/12/2026 pukul 08.00 sampai 31/12/2026 pukul 08.00",
        1440.0,
    );
    assert!(j.contains("1 hari 0 jam 0 menit"), "{j}");
    assert!(j.contains("30 Desember 2026 pukul 08.00"), "{j}");
    nilai(
        "selisih antara 30.12.2026 pukul 08.00 dan 30.12.2026 pukul 20.00",
        720.0,
    );
}

#[test]
fn selisih_zona_dan_perjalanan() {
    // 08.00 WIB sama dengan 10.00 WIT, jadi ke 12.00 WIT
    // selisihnya 2 jam, dan konversinya dinyatakan.
    let j = nilai(
        "berapa lama dari 30 Desember 2026 pukul 08.00 WIB sampai 30 Desember 2026 pukul 12.00 WIT",
        120.0,
    );
    assert!(j.contains("sama dengan"), "{j}");
    assert!(j.contains("0 hari 2 jam 0 menit"), "{j}");

    let j = nilai(
        "berangkat 30 Desember 2026 pukul 22.00 tiba 31 Desember 2026 pukul 06.00 berapa lama",
        480.0,
    );
    assert!(j.contains("lama perjalanannya 0 hari 8 jam 0 menit"), "{j}");
}

#[test]
fn geser_titik_ditambah_dikurangi() {
    // Lintas tengah malam sekaligus akhir tahun dekat.
    let j = nilai(
        "30 Desember 2026 pukul 22.00 ditambah 5 jam jadi kapan",
        29_978_100.0,
    );
    assert!(j.contains("Kamis, 31 Desember 2026 pukul 03.00"), "{j}");

    // Mundur melintasi pergantian tahun.
    let j = jawab("1 Januari 2027 pukul 00.15 dikurangi 30 menit").1;
    assert!(j.contains("Kamis, 31 Desember 2026 pukul 23.45"), "{j}");

    // Durasi majemuk hari+jam dan jam+menit dieja.
    let j = jawab("30 Desember 2026 pukul 08.00 ditambah 2 hari 3 jam").1;
    assert!(j.contains("Jumat, 1 Januari 2027 pukul 11.00"), "{j}");
    let j = jawab("30 Desember 2026 pukul 08.00 ditambah dua jam empat puluh lima menit").1;
    assert!(j.contains("Rabu, 30 Desember 2026 pukul 10.45"), "{j}");

    // Angka durasi dieja dan pecahan kata.
    let j = jawab("30 Desember 2026 pukul 08.00 ditambah lima jam").1;
    assert!(j.contains("Rabu, 30 Desember 2026 pukul 13.00"), "{j}");
    let j = jawab("30 Desember 2026 pukul 08.00 ditambah setengah jam").1;
    assert!(j.contains("pukul 08.30"), "{j}");

    // Pukul 24.00 bergeser ke hari berikutnya.
    let j = jawab("30 Desember 2026 pukul 24.00 ditambah 2 jam").1;
    assert!(j.contains("Kamis, 31 Desember 2026 pukul 02.00"), "{j}");
}

#[test]
fn geser_titik_akhir_bulan_kabisat_minggu() {
    // Akhir bulan Januari ke Februari.
    let j = jawab("31 Januari 2026 pukul 23.30 ditambah 1 jam").1;
    assert!(j.contains("Minggu, 1 Februari 2026 pukul 00.30"), "{j}");

    // Masuk dan keluar 29 Februari kabisat.
    let j = jawab("28 Februari 2028 pukul 23.00 ditambah 2 jam").1;
    assert!(j.contains("Selasa, 29 Februari 2028 pukul 01.00"), "{j}");
    let j = jawab("29 Februari 2028 pukul 23.00 ditambah 2 jam").1;
    assert!(j.contains("Rabu, 1 Maret 2028 pukul 01.00"), "{j}");

    // Durasi minggu, digit dan menyatu.
    let j = jawab("31 Januari 2026 pukul 12.00 ditambah 1 minggu").1;
    assert!(j.contains("Sabtu, 7 Februari 2026 pukul 12.00"), "{j}");
    let j = jawab("seminggu sebelum 7 Februari 2026 pukul 12.00").1;
    assert!(j.contains("Sabtu, 31 Januari 2026 pukul 12.00"), "{j}");
    let j = jawab("30 Desember 2026 pukul 08.00 ditambah 1 minggu 2 hari").1;
    assert!(j.contains("Jumat, 8 Januari 2027 pukul 08.00"), "{j}");
}

#[test]
fn geser_titik_urutan_kata_lain() {
    // Durasi di depan dengan setelah/sebelum.
    let j = jawab("5 jam setelah 30 Desember 2026 pukul 22.00 jadi kapan").1;
    assert!(j.contains("Kamis, 31 Desember 2026 pukul 03.00"), "{j}");
    let j = jawab("1 hari 2 jam sebelum 1 Januari 2027 pukul 10.00").1;
    assert!(j.contains("Kamis, 31 Desember 2026 pukul 08.00"), "{j}");

    // Setelah durasi dari titik.
    let j = jawab("setelah 2 hari 3 jam dari 30 Desember 2026 pukul 08.00 jadi kapan").1;
    assert!(j.contains("Jumat, 1 Januari 2027 pukul 11.00"), "{j}");

    // Titik lalu durasi kemudian.
    let j = jawab("30 Desember 2026 pukul 22.00, 5 jam kemudian jadi kapan").1;
    assert!(j.contains("Kamis, 31 Desember 2026 pukul 03.00"), "{j}");

    // Jam disebut sebelum tanggalnya.
    let j = jawab("pukul 22.00 30 Desember 2026 ditambah 5 jam").1;
    assert!(j.contains("Kamis, 31 Desember 2026 pukul 03.00"), "{j}");

    // Tanggal bentuk angka dan zona yang dipertahankan.
    let j = jawab("30/12/2026 pukul 22.00 ditambah 5 jam").1;
    assert!(j.contains("Kamis, 31 Desember 2026 pukul 03.00"), "{j}");
    let j = jawab("30 Desember 2026 pukul 22.00 WIB ditambah 5 jam").1;
    assert!(j.contains("Kamis, 31 Desember 2026 pukul 03.00 WIB"), "{j}");

    // Perjalanan berangkat dan kebalikannya.
    let j = jawab("berangkat 30 Desember 2026 pukul 22.00 perjalanan 5 jam tiba kapan").1;
    assert!(
        j.contains("tiba Kamis, 31 Desember 2026 pukul 03.00"),
        "{j}"
    );
    let j = jawab("tiba 31 Desember 2026 pukul 03.00 perjalanan 5 jam berangkat kapan").1;
    assert!(
        j.contains("berangkat Rabu, 30 Desember 2026 pukul 22.00"),
        "{j}"
    );
}

#[test]
fn titik_mustahil_dinyatakan_tidak_ada() {
    let j = jawab("31 April 2026 pukul 08.00 ditambah 2 jam").1;
    assert!(j.contains("31 April 2026 tidak ada"), "{j}");
    assert!(j.contains("April 2026 hanya 30 hari"), "{j}");

    let j = jawab("29 Februari 2027 pukul 08.00 ditambah 2 jam").1;
    assert!(j.contains("29 Februari 2027 tidak ada"), "{j}");
    assert!(j.contains("bukan tahun kabisat"), "{j}");

    let j =
        jawab("berapa lama dari 29 Februari 2027 pukul 08.00 sampai 1 Maret 2027 pukul 08.00").1;
    assert!(j.contains("tidak ada"), "{j}");

    let j = jawab("29/02/2027 pukul 08.00 ditambah 2 jam").1;
    assert!(j.contains("tidak ada"), "{j}");

    let j = jawab("30 Desember 2026 pukul 25.00 ditambah 2 jam").1;
    assert!(j.contains("tidak ada"), "{j}");
}

#[test]
fn tidak_ditelan_perintah_dan_pernyataan() {
    // Perintah yang memuat tanggal-jam tetap perintah.
    assert!(jawab_hitung("jadwalkan rapat 30 Desember 2026 pukul 08.00").is_none());
    assert!(jawab_hitung("ingatkan aku 30 Desember 2026 pukul 08.00").is_none());
    assert!(jawab_hitung("catat rapat 30 Desember 2026 pukul 08.00 sampai pukul 10.30").is_none());

    // Pernyataan tanpa tanya dan tanpa kata arah.
    assert!(jawab_hitung("rapat 30 Desember 2026 pukul 08.00").is_none());
    assert!(jawab_hitung("30 Desember 2026 pukul 08.00").is_none());
    assert!(jawab_hitung(
        "perjalanan dari 30 Desember 2026 pukul 08.00 sampai 31 Desember 2026 pukul 08.00"
    )
    .is_none());

    // Sisa kata di luar daftar izin.
    assert!(jawab_hitung("30 Desember 2026 pukul 08.00 ditambah 2 jam di kantor").is_none());
    assert!(jawab_hitung("berapa harga tiket 30 Desember 2026 pukul 08.00").is_none());

    // Kata arah bertentangan.
    assert!(jawab_hitung("setelah 2 jam sebelum 30 Desember 2026 pukul 08.00").is_none());

    // Tanggal pertama tanpa jam: bukan dua titik.
    assert!(
        jawab_hitung("berapa lama dari 30 Desember 2026 sampai 31 Desember 2026 pukul 08.00")
            .is_none()
    );
}

#[test]
fn regresi_tanggal_saja_dan_jam_saja() {
    // Tanggal saja tetap penalaran tanggal.
    let j = nilai("berapa hari dari 1 Januari 2027 sampai 15 Maret 2027", 73.0);
    assert!(j.contains("73 hari"), "{j}");
    let j = jawab("45 hari setelah 30 Desember 2026").1;
    assert!(j.contains("Sabtu, 13 Februari 2027"), "{j}");
    let j = jawab("17 Agustus 2027 hari apa").1;
    assert!(j.contains("hari Selasa"), "{j}");
    // Hari ini dijawab lokal dari jam sistem.
    assert!(jawab("hari ini tanggal berapa").1.starts_with("Hari ini "));
    assert!(jawab_hitung("jadwalkan rapat 17 Agustus 2027").is_none());

    // Jam saja tetap penalaran waktu.
    let j = nilai("selisih waktu antara pukul 07.30 dan pukul 09.15", 105.0);
    assert!(j.contains("1 jam 45 menit"), "{j}");
    let j = jawab("pukul 14.20 ditambah 95 menit").1;
    assert!(j.contains("pukul 15.55"), "{j}");
    // Jam sekarang dijawab lokal dari jam sistem.
    assert!(jawab("jam berapa sekarang")
        .1
        .starts_with("Sekarang pukul "));
    assert!(jawab_hitung("jadwalkan rapat pukul 09.00").is_none());

    // Hitung biasa tidak berubah, dan rute hitung
    // mengenali pertanyaan gabungan.
    nilai("tujuh kali delapan berapa", 56.0);
    assert!(tampak_hitung(
        "berapa lama dari 30 Desember 2026 pukul 08.00 sampai 31 Desember 2026 pukul 08.00"
    ));
    assert!(tampak_hitung(
        "30 Desember 2026 pukul 22.00 ditambah 5 jam jadi kapan"
    ));
}
