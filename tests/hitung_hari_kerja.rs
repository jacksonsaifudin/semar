//! Penalaran hari kerja Bahasa Indonesia pada penafsir
//! hitung: jumlah hari kerja (Senin sampai Jumat) dua
//! tanggal termasuk kedua ujungnya, tanggal digeser sekian
//! hari kerja, hari kerja berikutnya/sebelumnya, jumlah
//! serta hari kerja pertama/terakhir suatu bulan, dan
//! penolakan jujur atas tanggal mustahil. Hari libur
//! nasional tidak dihitung dan itu dinyatakan. Kalimat
//! yang bukan pola hari kerja tidak boleh ditelan: perintah
//! tetap perintah, pernyataan jadwal tetap pernyataan, dan
//! selisih/geseran hari kalender biasa tetap milik
//! penalaran tanggal lama.

use semar::hitung::{jawab_hitung, tampak_hitung};

fn jawab(teks: &str) -> (f64, String) {
    let hasil =
        jawab_hitung(teks).unwrap_or_else(|| panic!("{teks:?} harus terjawab penafsir hari kerja"));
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
fn jumlah_hari_kerja_dua_tanggal_inklusif() {
    let j = nilai(
        "berapa hari kerja dari 30 Desember 2026 sampai 15 Januari 2027",
        13.0,
    );
    assert!(j.contains("13 hari kerja"), "{j}");
    assert!(j.contains("termasuk kedua tanggal ujungnya"), "{j}");
    assert!(j.contains("tanpa hari libur"), "{j}");

    // Bentuk antara-dan memakai konvensi inklusif yang sama
    // dan tetap menyebutkannya.
    let j = nilai(
        "berapa hari kerja antara 30 Desember 2026 dan 15 Januari 2027",
        13.0,
    );
    assert!(j.contains("termasuk kedua tanggal ujungnya"), "{j}");

    // Contoh yang dikenal luas: 1 Oktober 2012 (Senin)
    // sampai 1 Maret 2013 (Jumat) inklusif = 110.
    nilai(
        "berapa hari kerja dari 1 Oktober 2012 sampai 1 Maret 2013",
        110.0,
    );

    // Tanggal yang sama: hari kerja dihitung satu, akhir
    // pekan nol.
    nilai(
        "berapa hari kerja dari 30 Desember 2026 sampai 30 Desember 2026",
        1.0,
    );
    nilai(
        "berapa hari kerja dari 2 Januari 2027 sampai 2 Januari 2027",
        0.0,
    );

    // Bentuk tanggal angka ikut terbaca.
    nilai("berapa hari kerja dari 30/12/2026 sampai 31/12/2026", 2.0);

    // Rentang seabad tetap sekejap: pekan penuh kali lima,
    // bukan iterasi per hari.
    nilai(
        "berapa hari kerja dari 1 Januari 2000 sampai 31 Desember 2099",
        26089.0,
    );
}

#[test]
fn jumlah_rentang_mundur_dinyatakan_terang() {
    let j = nilai(
        "berapa hari kerja dari 15 Januari 2027 sampai 30 Desember 2026",
        -13.0,
    );
    assert!(j.contains("mundur"), "{j}");
    assert!(j.contains("-13"), "{j}");
    assert!(j.contains("termasuk kedua tanggal ujungnya"), "{j}");
}

#[test]
fn geser_hari_kerja_maju_dan_mundur() {
    let j = nilai(
        "10 hari kerja setelah 30 Desember 2026 tanggal berapa",
        10.0,
    );
    assert!(j.contains("Rabu, 13 Januari 2027"), "{j}");
    assert!(j.contains("30 Desember 2026"), "{j}");

    // Jumlah dieja Bahasa Indonesia.
    let j = nilai("sepuluh hari kerja setelah 30 Desember 2026", 10.0);
    assert!(j.contains("Rabu, 13 Januari 2027"), "{j}");
    let j = nilai("satu hari kerja sesudah 1 Januari 2027", 1.0);
    assert!(j.contains("Senin, 4 Januari 2027"), "{j}");

    // Jumat ditambah satu hari kerja adalah Senin; mulai
    // dari Sabtu atau Minggu pun Senin yang sama.
    let j = nilai("tambah 1 hari kerja dari 1 Januari 2027", 1.0);
    assert!(j.contains("Senin, 4 Januari 2027"), "{j}");
    let j = nilai("tambah 1 hari kerja dari 2 Januari 2027", 1.0);
    assert!(j.contains("Senin, 4 Januari 2027"), "{j}");
    let j = nilai("tambah 1 hari kerja dari 3 Januari 2027", 1.0);
    assert!(j.contains("Senin, 4 Januari 2027"), "{j}");

    // Arah mundur: Senin dikurang satu adalah Jumat
    // sebelumnya; Sabtu dikurang satu juga Jumat itu.
    let j = nilai("1 hari kerja sebelum 4 Januari 2027", -1.0);
    assert!(j.contains("Jumat, 1 Januari 2027"), "{j}");
    let j = nilai("kurangi 1 hari kerja dari 2 Januari 2027", -1.0);
    assert!(j.contains("Jumat, 1 Januari 2027"), "{j}");
    let j = nilai("kurangi lima hari kerja dari 15 Januari 2027", -5.0);
    assert!(j.contains("Jumat, 8 Januari 2027"), "{j}");

    // Melintasi akhir tahun dan akhir pekan sekaligus.
    let j = nilai("3 hari kerja setelah 30 Desember 2026", 3.0);
    assert!(j.contains("Senin, 4 Januari 2027"), "{j}");

    // Geseran besar tetap tepat.
    let j = nilai("1000 hari kerja setelah 30 Desember 2026", 1000.0);
    assert!(j.contains("Rabu, 30 Oktober 2030"), "{j}");
}

#[test]
fn geser_nol_hari_kerja_tidak_menggeser() {
    // Nol dari akhir pekan: Sabtu itu sendiri, dinyatakan
    // tidak digeser ke hari kerja.
    let j = nilai("tambah 0 hari kerja dari 2 Januari 2027", 0.0);
    assert!(j.contains("Sabtu, 2 Januari 2027"), "{j}");
    assert!(j.contains("akhir pekan"), "{j}");
    assert!(j.contains("tidak digeser"), "{j}");

    let j = nilai("0 hari kerja setelah 30 Desember 2026", 0.0);
    assert!(j.contains("Rabu, 30 Desember 2026"), "{j}");
    assert!(j.contains("tidak digeser"), "{j}");
}

#[test]
fn hari_kerja_berikutnya_dan_sebelumnya() {
    let j = nilai("hari kerja berikutnya setelah 1 Januari 2027", 1.0);
    assert!(j.contains("Senin, 4 Januari 2027"), "{j}");
    let j = nilai("hari kerja berikutnya setelah 2 Januari 2027", 1.0);
    assert!(j.contains("Senin, 4 Januari 2027"), "{j}");
    let j = nilai("hari kerja sebelumnya sebelum 4 Januari 2027", -1.0);
    assert!(j.contains("Jumat, 1 Januari 2027"), "{j}");
}

#[test]
fn hari_kerja_sebulan() {
    let j = nilai("berapa hari kerja dalam bulan Desember 2026", 23.0);
    assert!(j.contains("23 hari kerja"), "{j}");
    assert!(j.contains("tanpa hari libur"), "{j}");

    nilai("hari kerja bulan Februari 2026 ada berapa", 20.0);
    nilai("berapa hari kerja dalam bulan Januari 2027", 21.0);
    // Februari kabisat: 29 hari, 21 di antaranya hari kerja.
    nilai("berapa hari kerja dalam bulan Februari 2024", 21.0);
}

#[test]
fn hari_kerja_pertama_dan_terakhir_sebulan() {
    let j = nilai("hari kerja pertama bulan Februari 2026 tanggal berapa", 2.0);
    assert!(j.contains("Senin, 2 Februari 2026"), "{j}");

    let j = nilai(
        "hari kerja terakhir bulan Februari 2026 tanggal berapa",
        27.0,
    );
    assert!(j.contains("Jumat, 27 Februari 2026"), "{j}");

    let j = nilai("hari kerja pertama bulan Desember 2026 tanggal berapa", 1.0);
    assert!(j.contains("Selasa, 1 Desember 2026"), "{j}");
    let j = nilai(
        "hari kerja terakhir bulan Desember 2026 tanggal berapa",
        31.0,
    );
    assert!(j.contains("Kamis, 31 Desember 2026"), "{j}");

    // Hari kerja terakhir Februari kabisat adalah 29
    // Februari sendiri; Januari 2027 berakhir di akhir
    // pekan sehingga terakhirnya Jumat 29 Januari.
    let j = nilai(
        "hari kerja terakhir bulan Februari 2024 tanggal berapa",
        29.0,
    );
    assert!(j.contains("Kamis, 29 Februari 2024"), "{j}");
    let j = nilai(
        "hari kerja terakhir bulan Januari 2027 tanggal berapa",
        29.0,
    );
    assert!(j.contains("Jumat, 29 Januari 2027"), "{j}");
}

#[test]
fn kabisat_dalam_geseran() {
    let j = nilai("1 hari kerja setelah 28 Februari 2024", 1.0);
    assert!(j.contains("Kamis, 29 Februari 2024"), "{j}");
    let j = nilai("1 hari kerja setelah 29 Februari 2024", 1.0);
    assert!(j.contains("Jumat, 1 Maret 2024"), "{j}");
}

#[test]
fn tanggal_mustahil_dinyatakan_tidak_ada() {
    let j = jawab("berapa hari kerja dari 31 April 2026 sampai 5 Mei 2026").1;
    assert!(j.contains("31 April 2026 tidak ada"), "{j}");
    assert!(j.contains("30 hari"), "{j}");

    let j = jawab("tambah 3 hari kerja dari 29 Februari 2026").1;
    assert!(j.contains("29 Februari 2026 tidak ada"), "{j}");
    assert!(j.contains("bukan tahun kabisat"), "{j}");

    let j = jawab("hari kerja berikutnya setelah 31 April 2026").1;
    assert!(j.contains("31 April 2026 tidak ada"), "{j}");
}

#[test]
fn bukan_pola_hari_kerja_tidak_ditelan() {
    // Perintah dan pernyataan jadwal tetap bukan hitungan.
    assert!(jawab_hitung("buka chrome").is_none());
    assert!(jawab_hitung("jadwal kerja saya besok apa").is_none());
    assert!(jawab_hitung("jadwalkan rapat hari kerja berikutnya").is_none());

    // Selisih hari biasa tanpa kata "kerja" tetap dijawab
    // penalaran tanggal lama sebagai hari kalender.
    let j = nilai(
        "berapa hari dari 30 Desember 2026 sampai 15 Januari 2027",
        16.0,
    );
    assert!(j.contains("16 hari"), "{j}");
    assert!(!j.contains("hari kerja"), "{j}");

    // Geseran hari kalender biasa juga tidak berubah.
    let j = nilai("45 hari setelah 30 Desember 2026 tanggal berapa", 45.0);
    assert!(j.contains("Sabtu, 13 Februari 2027"), "{j}");
}

#[test]
fn tampak_hitung_mengenali_pertanyaan_hari_kerja() {
    assert!(tampak_hitung(
        "hari kerja berikutnya setelah 1 Januari 2027"
    ));
    assert!(tampak_hitung(
        "hari kerja pertama bulan Februari 2026 tanggal berapa"
    ));
    assert!(tampak_hitung("5 hari kerja setelah 30 Desember 2026"));
}
