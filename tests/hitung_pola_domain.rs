//! Regresi pola domain bukan digit (huruf, hari, bangun,
//! kata bilangan), cerita laju produksi tiga langkah, dan
//! premis tahun kabisat yang ditanya jumlah hari Februari.
//! Varian angka/redaksi dipakai supaya penalarannya umum,
//! bukan hafalan soal tertentu.

use semar::hitung::{jawab_hitung, tampak_hitung};

fn jawaban(teks: &str) -> String {
    jawab_hitung(teks)
        .unwrap_or_else(|| panic!("{teks:?} harus terjawab lokal"))
        .jawaban
}

fn mengandung(teks: &str, potongan: &str) {
    let dapat = jawaban(teks);
    assert!(
        dapat.to_lowercase().contains(&potongan.to_lowercase()),
        "{teks:?} harus mengandung {potongan:?}, dapat {dapat:?}"
    );
    assert!(tampak_hitung(teks), "{teks:?} harus tampak hitung");
}

fn nilai(teks: &str, harap: f64) {
    let dapat = jawab_hitung(teks).map(|h| h.nilai);
    assert!(
        dapat.is_some_and(|v| (v - harap).abs() < 1e-9),
        "{teks:?} harus {harap}, dapat {dapat:?}"
    );
}

#[test]
fn pola_huruf_selisih_tetap_dan_berubah() {
    // Selisih +2, +3, +4, +5: berikutnya U.
    mengandung(
        "Pola huruf A, C, F, J, O, ... Huruf berikutnya apa?",
        "berikutnya U",
    );
    // Selisih -2, -3, -4, -5: berikutnya L.
    mengandung(
        "Pola huruf Z, X, U, Q, ... Huruf berikutnya apa?",
        "berikutnya L",
    );
    mengandung(
        "Pola huruf B, D, F, H, ... Huruf berikutnya apa?",
        "berikutnya J",
    );
    mengandung(
        "Pola huruf A, C, F, ... Huruf berikutnya apa?",
        "berikutnya J",
    );
    mengandung(
        "Pola huruf Y, W, U, S, ... Huruf berikutnya apa?",
        "berikutnya Q",
    );
    // Melingkar sesudah Z kembali ke awal alfabet.
    mengandung(
        "Urutan huruf T, V, X, Z, ... berikutnya apa?",
        "berikutnya B",
    );
    mengandung(
        "Pola huruf X, Z, B, D, ... Huruf berikutnya apa?",
        "berikutnya F",
    );
    // Posisi dikali dua dan suku ke-N.
    mengandung(
        "Pola huruf A, B, D, H, ... Huruf berikutnya apa?",
        "berikutnya P",
    );
    mengandung(
        "Pola huruf A, C, F, J, O, huruf ke-7 apa?",
        "ke-7 pola itu B",
    );
}

#[test]
fn pola_kata_bilangan_dijawab_kata() {
    // Wajib kata "lima", bukan hanya angka 5.
    mengandung(
        "Pola kata bilangan satu, dua, tiga, empat, ... Kata berikutnya apa?",
        "berikutnya lima",
    );
    mengandung(
        "Pola kata bilangan dua, empat, enam, delapan, ... Kata berikutnya apa?",
        "berikutnya sepuluh",
    );
    mengandung(
        "Urutan kata dua, empat, delapan, enam belas, ... kata berikutnya apa?",
        "berikutnya tiga puluh dua",
    );
    mengandung(
        "Pola kata bilangan sepuluh, sembilan, delapan, tujuh, ... Kata berikutnya apa?",
        "berikutnya enam",
    );
    mengandung(
        "Pola kata bilangan delapan, sembilan, sepuluh, sebelas, ... Kata berikutnya apa?",
        "berikutnya dua belas",
    );
    mengandung(
        "Pola kata bilangan satu, tiga, enam, sepuluh, ... Kata berikutnya apa?",
        "berikutnya lima belas",
    );
    mengandung(
        "Pola kata bilangan dua, tiga, lima, tujuh, ... Kata berikutnya apa?",
        "berikutnya sebelas",
    );
}

#[test]
fn pola_hari_dan_bangun() {
    mengandung(
        "Pola hari Senin, Rabu, Jumat, ... Hari berikutnya apa?",
        "berikutnya Minggu",
    );
    mengandung(
        "Pola hari Selasa, Kamis, Sabtu, ... Hari berikutnya apa?",
        "berikutnya Senin",
    );
    // Melintasi akhir pekan: Jumat, Minggu, Selasa, Kamis.
    mengandung(
        "Pola hari Jumat, Minggu, Selasa, ... Hari berikutnya apa?",
        "berikutnya Kamis",
    );
    mengandung(
        "Pola hari Jumat, Rabu, Senin, ... Hari berikutnya apa?",
        "berikutnya Sabtu",
    );
    mengandung(
        "Pola bangun segitiga, segiempat, segilima, ... Bangun berikutnya apa?",
        "berikutnya segienam",
    );
    mengandung(
        "Pola bangun segitiga, segilima, segitujuh, ... Bangun berikutnya apa?",
        "berikutnya segisembilan",
    );
    mengandung(
        "Pola bangun segienam, segilima, segiempat, ... Bangun berikutnya apa?",
        "berikutnya segitiga",
    );
    mengandung(
        "Pola segi tiga, segi empat, segi lima, ... berikutnya apa?",
        "berikutnya segienam",
    );
}

#[test]
fn pola_empat_suku_tanpa_kata_pola() {
    // Deret telanjang empat suku: kata urutan di akhir
    // ("berikutnya/selanjutnya/sebelumnya apa") adalah
    // penanda polanya, bukan penanda milik ingatan.
    mengandung(
        "segitiga, segiempat, segilima, segienam berikutnya apa",
        "berikutnya segitujuh",
    );
    mengandung(
        "segitiga, segiempat, segilima, segienam, ... berikutnya apa",
        "berikutnya segitujuh",
    );
    mengandung("B, D, F, H berikutnya apa", "berikutnya J");
    mengandung("Z, X, U, Q berikutnya apa", "berikutnya L");
    mengandung(
        "Senin, Rabu, Jumat, Minggu berikutnya apa",
        "berikutnya Selasa",
    );
    mengandung(
        "Jumat, Minggu, Selasa, Kamis selanjutnya apa",
        "berikutnya Sabtu",
    );
    mengandung(
        "segienam, segitujuh, segidelapan, segisembilan sebelumnya apa",
        "sebelumnya segilima",
    );
    mengandung("C, E, G, I sebelumnya apa", "sebelumnya A");
    mengandung(
        "Rabu, Kamis, Jumat, Sabtu sebelumnya apa",
        "sebelumnya Selasa",
    );
}

#[test]
fn cerita_laju_produksi_urutan_operasi_benar() {
    // (180 x 6 - 120) : 24 = 40, bukan urutan lain.
    nilai(
        "Sebuah pabrik membuat 180 botol per jam selama 6 jam. Sebanyak 120 botol rusak dan dibuang, lalu sisanya dikemas ke dalam kotak berisi 24 botol. Berapa kotak yang terbentuk?",
        40.0,
    );
    nilai(
        "Sebuah pabrik membuat 180 botol tiap jam selama 6 jam. Sebanyak 120 botol rusak, lalu sisanya dikemas lagi ke dalam kotak berisi 24 botol. Berapa kotak yang terbentuk?",
        40.0,
    );
    nilai(
        "Mesin membuat 250 kemasan per jam selama 4 jam. Sebanyak 200 kemasan dibuang, lalu sisanya dikemas ke dalam dus berisi 25 kemasan. Berapa dus yang terbentuk?",
        32.0,
    );
    nilai(
        "Sebuah pabrik memproduksi 90 botol/jam dalam 8 jam. Sebanyak 120 botol cacat dibuang, kemudian sisanya dibungkus dalam pak berisi 20 botol. Berapa pak yang terbentuk?",
        30.0,
    );
    // Langkah ketiga tambah eksplisit, bukan warisan tanda buang.
    nilai(
        "Pabrik membuat 180 botol per jam selama 6 jam, lalu membuang 120 botol rusak dan menambah 40 botol bagus. Berapa botol sekarang?",
        1000.0,
    );
}

#[test]
fn premis_kabisat_ditanya_hari_februari() {
    // Premis kabisat + pertanyaan berapa hari: jawab 29,
    // bukan "ya, tahun kabisat".
    nilai(
        "Tahun 2024 adalah tahun kabisat. Berapa hari bulan Februari pada tahun itu?",
        29.0,
    );
    nilai(
        "Suatu tahun adalah tahun kabisat. Berapa hari bulan Februari pada tahun itu?",
        29.0,
    );
    nilai(
        "Tahun 2023 bukan tahun kabisat. Berapa hari bulan Februari pada tahun itu?",
        28.0,
    );
    nilai(
        "Suatu tahun bukan tahun kabisat. Berapa hari bulan Februari pada tahun itu?",
        28.0,
    );
    nilai(
        "Tahun 2024 adalah tahun kabisat. Berapa hari bulan Maret pada tahun itu?",
        31.0,
    );
    nilai("Berapa hari bulan Februari tahun 2028?", 29.0);
    nilai("Berapa hari bulan September?", 30.0);
    nilai("Tahun kabisat ada berapa hari?", 366.0);
    // Pertanyaan ya/tidak kabisat tetap dijawab ya/tidak.
    mengandung(
        "Apakah tahun 2028 adalah tahun kabisat? Jawab ya atau tidak.",
        "Ya",
    );
    mengandung(
        "Apakah tahun 2100 adalah tahun kabisat? Jawab ya atau tidak.",
        "Tidak",
    );
}

#[test]
fn bukan_pola_domain_tidak_ditelan() {
    for soal in [
        "buka chrome",
        "jadwal rapat Senin dan Rabu, berikutnya kapan?",
        "naikkan volume suara 20 persen",
    ] {
        assert!(jawab_hitung(soal).is_none(), "{soal:?} tidak boleh ditelan");
    }
}
