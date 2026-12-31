//! Regresi audit dobel wilayah hitung+pengetahuan.
//!
//! Prinsip: kualifikasi spesifik yang tidak tercakup naik
//! ke guru (None), bukan jawaban salah yang meyakinkan;
//! perbaikan per kelas, bukan tambal satu soal. Semua angka
//! dan redaksi di sini diganti dari laporan (held-out).

use semar::hitung::{evaluasi, jawab_hitung};
use semar::pengetahuan;

fn nilai(soal: &str) -> f64 {
    jawab_hitung(soal)
        .unwrap_or_else(|| panic!("tidak dijawab lokal: {soal}"))
        .nilai
}

fn dekat(soal: &str, harap: f64) {
    let dapat = nilai(soal);
    assert!(
        (dapat - harap).abs() < 0.01,
        "{soal} -> {dapat}, harap {harap}"
    );
}

fn jawaban_hitung(soal: &str) -> String {
    jawab_hitung(soal)
        .unwrap_or_else(|| panic!("tidak dijawab lokal: {soal}"))
        .jawaban
}

/// Pengetahuan boleh menjawab benar atau menolak (None =
/// naik guru); tidak boleh menjawab entri tetangga yang
/// kualifikasinya dibuang.
fn benar_atau_none(soal: &str, benar: &[&str], salah: &[&str]) {
    let jawab = pengetahuan::jawab_bahasa_rencana(soal).or_else(|| pengetahuan::jawab(soal));
    if let Some(j) = jawab {
        let rendah = j.to_ascii_lowercase();
        assert!(
            benar
                .iter()
                .any(|b| rendah.contains(&b.to_ascii_lowercase())),
            "{soal} -> {j}, harap memuat salah satu {benar:?} atau None"
        );
        for s in salah {
            assert!(
                !rendah.contains(&s.to_ascii_lowercase()),
                "{soal} -> {j}, tidak boleh memuat {s}"
            );
        }
    }
}

#[test]
fn a_pengetahuan_tidak_membuang_kualifikasi() {
    benar_atau_none(
        "Siapa presiden Indonesia tahun 1971?",
        &["soeharto"],
        &["prabowo"],
    );
    benar_atau_none(
        "Siapa presiden Indonesia ke-5?",
        &["megawati"],
        &["prabowo", "soekarno"],
    );
    benar_atau_none(
        "Berapa jumlah provinsi Indonesia tahun 2005?",
        &["33"],
        &["38 provinsi"],
    );
    benar_atau_none(
        "Siapa wakil presiden pertama Indonesia?",
        &["hatta"],
        &["soekarno", "gibran"],
    );
    benar_atau_none(
        "Apa ibu kota Indonesia pada tahun 1950?",
        &["jakarta", "yogyakarta"],
        &[],
    );
    benar_atau_none(
        "Planet terbesar selain Saturnus apa?",
        &["jupiter"],
        &[],
    );
    // Jawaban dasar yang dikecualikan tidak boleh muncul
    // sebagai jawaban.
    let j = pengetahuan::jawab("Planet terbesar selain Jupiter apa?")
        .unwrap_or_default()
        .to_ascii_lowercase();
    assert!(
        j.is_empty() || j.contains("saturnus"),
        "selain Jupiter -> {j}"
    );
    benar_atau_none(
        "Organ apa selain jantung yang memompa darah?",
        &["tidak ada", "hanya jantung"],
        &[],
    );
    benar_atau_none(
        "Apa saja warna primer tinta cetak?",
        &["cyan", "sian", "magenta"],
        &["hijau"],
    );
    benar_atau_none(
        "Berapa kecepatan cahaya di dalam intan?",
        &["124", "125"],
        &["300.000"],
    );
    benar_atau_none(
        "Siapa pencipta lagu kebangsaan Indonesia?",
        &["supratman"],
        &["adalah indonesia raya"],
    );
    benar_atau_none(
        "Berapa pH air murni pada suhu 50 derajat?",
        &["6,6", "6.6"],
        &["adalah 7"],
    );
    // Tahun kabisat disebut entri spesifiknya: 366.
    let j = pengetahuan::jawab("Berapa hari dalam tahun kabisat?")
        .unwrap_or_default();
    assert!(j.is_empty() || j.contains("366"), "kabisat -> {j}");
    assert!(!j.contains("365 hari, Bos"), "kabisat -> {j}");
    // Kontrol tanpa kualifikasi tetap dijawab.
    benar_atau_none("Siapa presiden Indonesia sekarang?", &["prabowo"], &[]);
    benar_atau_none("Siapa presiden pertama Indonesia?", &["soekarno"], &[]);
    benar_atau_none(
        "Siapa wakil presiden Indonesia sekarang?",
        &["gibran"],
        &[],
    );
    benar_atau_none("Planet terbesar di tata surya apa?", &["jupiter"], &[]);
    benar_atau_none(
        "Apa saja warna primer cahaya?",
        &["merah, hijau, dan biru"],
        &[],
    );
    benar_atau_none("Berapa kecepatan cahaya?", &["300.000"], &[]);
}

#[test]
fn b_hitung_tidak_membuang_kualifikasi_dan_langkah() {
    // Rata-rata terpotong: buang 40 dan 2.
    dekat(
        "Berapa rata-rata dari 2, 7, 11, 15, 40 tanpa nilai tertinggi dan terendah?",
        11.0,
    );
    dekat("Berapa rata-rata 10, 20, 30?", 20.0);
    // Sisa pembagian/modulo.
    dekat("Berapa sisa pembagian 257 dibagi 16?", 1.0);
    dekat("Berapa 100 mod 9?", 1.0);
    // Skala peta dua arah.
    dekat(
        "Pada peta skala 1:75000, jarak dua kota 8 cm. Berapa jarak sebenarnya dalam km?",
        6.0,
    );
    dekat(
        "Skala peta 1 banding 50000, jarak sebenarnya 3 km, berapa jarak di peta dalam cm?",
        6.0,
    );
    // Bunga tunggal vs majemuk, durasi bulan.
    dekat(
        "Modal 2500000 bunga tunggal 8 persen per tahun selama 9 bulan, berapa bunganya?",
        150_000.0,
    );
    dekat(
        "Modal 5000000 bunga majemuk 6 persen per tahun selama 3 tahun, berapa totalnya?",
        5_955_080.0,
    );
    // Jenis bunga tak disebut + durasi bulan: naik guru,
    // bukan ditebak tunggal/majemuk.
    assert!(
        jawab_hitung("Modal 1000000 bunga 10 persen per tahun selama 6 bulan, berapa totalnya?")
            .is_none()
    );
    // Syarat minimal diskon dua sisi ambang.
    dekat(
        "Harga 750000 diskon 15 persen jika belanja minimal 1000000, berapa yang dibayar?",
        750_000.0,
    );
    dekat(
        "Harga 1200000 diskon 15 persen jika belanja minimal 1000000, berapa yang dibayar?",
        1_020_000.0,
    );
    // Selisih suhu dua nilai: faktor skala saja.
    dekat(
        "Selisih suhu 45 derajat Celsius dan 20 derajat Celsius berapa derajat Fahrenheit?",
        45.0,
    );
    // Persen naik/turun dari nilai awal.
    dekat(
        "Harga naik dari 120000 menjadi 150000, berapa persen kenaikannya?",
        25.0,
    );
    dekat(
        "Harga turun dari 200000 menjadi 150000, berapa persen penurunannya?",
        25.0,
    );
    // Prima rentang: banyak dan jumlah.
    dekat("Berapa banyak bilangan prima antara 40 dan 60?", 5.0);
    dekat("Berapa jumlah bilangan prima di bawah 15?", 41.0);
    let j = jawaban_hitung("Sebutkan bilangan prima antara 40 dan 60");
    for p in ["41", "43", "47", "53", "59"] {
        assert!(j.contains(p), "prima -> {j}");
    }
    // Peluang dua bola: hipergeometrik vs binomial.
    dekat(
        "Dalam kantong ada 4 bola merah dan 6 bola biru. Diambil 2 bola tanpa pengembalian. Berapa peluang keduanya merah?",
        2.0 / 15.0,
    );
    dekat(
        "Dalam kantong ada 4 bola merah dan 6 bola biru. Diambil 2 bola dengan pengembalian. Berapa peluang keduanya merah?",
        4.0 / 25.0,
    );
    dekat(
        "Dalam kantong ada 4 bola merah dan 6 bola biru. Diambil 2 bola tanpa pengembalian. Berapa peluang tepat satu bola merah?",
        8.0 / 15.0,
    );
}

#[test]
fn c_multi_tanya_dijawab_semua_atau_none() {
    let j = jawaban_hitung("Berapa 31 tambah 14 dan berapa 8 kali 9?");
    assert!(j.contains("45") && j.contains("72"), "multi -> {j}");
    let j = jawaban_hitung("Persegi sisinya 9, berapa luasnya dan berapa kelilingnya?");
    assert!(j.contains("81") && j.contains("36"), "persegi -> {j}");
    let j = jawaban_hitung(
        "Balok panjang 5 lebar 3 tinggi 2, berapa volumenya dan berapa luas permukaannya?",
    );
    assert!(j.contains("30") && j.contains("62"), "balok -> {j}");
    let j = jawaban_hitung("5 kg berapa gram dan berapa mg?");
    assert!(
        j.contains("5.000 gram") && j.contains("5.000.000 mg"),
        "konversi -> {j}"
    );
    dekat(
        "Harga 500000 diskon 20 persen lalu kena pajak 10 persen, berapa total bayar?",
        440_000.0,
    );
    // Akar milik jawab_hitung: negatif genap ditolak di
    // kedua pintu, berlangkah dihitung utuh.
    assert!(jawab_hitung("Berapa akar dari -36?").is_none());
    assert!(pengetahuan::jawab_bahasa_rencana("Berapa akar dari -36?").is_none());
    dekat("Berapa akar 196 ditambah 5?", 19.0);
    assert!(pengetahuan::jawab_bahasa_rencana("Berapa akar 196 ditambah 5?").is_none());
}

#[test]
fn d_cerita_umur_relasi() {
    dekat(
        "Umur ayah 5 kali umur anak. Jumlah umur mereka 72 tahun. Berapa umur anak?",
        12.0,
    );
    let j = jawaban_hitung(
        "Selisih umur kakak dan adik 8 tahun, jumlah umur mereka 44 tahun. Berapa umur kakak dan adik?",
    );
    assert!(j.contains("26") && j.contains("18"), "umur -> {j}");
    dekat(
        "Jumlah umur ibu dan anak 63 tahun, selisihnya 27 tahun. Berapa umur ibu?",
        45.0,
    );
}

#[test]
fn e_prosedur_dan_bahasa() {
    // Frasa terpanjang: nasi goreng bukan nasi polos.
    let j = pengetahuan::jawab_bahasa_rencana("Bagaimana cara membuat nasi goreng?")
        .unwrap_or_default()
        .to_ascii_lowercase();
    assert!(
        j.is_empty() || (j.contains("tumis") && !j.contains("penanak nasi")),
        "nasi goreng -> {j}"
    );
    benar_atau_none(
        "Bagaimana cara membuat nasi uduk?",
        &["santan"],
        &["penanak nasi"],
    );
    // Terjemahan frasa sifat majemuk disusun ulang.
    let j = pengetahuan::jawab_bahasa_rencana("Apa bahasa Inggrisnya rumah kecil?")
        .unwrap_or_default();
    assert!(j.is_empty() || j.contains("small house"), "rumah kecil -> {j}");
    let j = pengetahuan::jawab_bahasa_rencana("Apa bahasa Inggrisnya anjing putih besar?")
        .unwrap_or_default();
    assert!(
        j.is_empty() || j.contains("big white dog"),
        "anjing -> {j}"
    );
    // Suku kata: kata sesudah "kata" terakhir.
    let j = pengetahuan::jawab_bahasa_rencana("Berapa suku kata kata perpustakaan?")
        .unwrap_or_default();
    assert!(
        j.contains("perpustakaan") && j.contains("5 suku kata"),
        "suku kata -> {j}"
    );
    // Imbuhan konfiks ke-...-an.
    let j = pengetahuan::jawab_bahasa_rencana("Apa imbuhan kata keindahan?")
        .unwrap_or_default();
    assert!(
        j.contains("ke-...-an") && j.contains("indah"),
        "imbuhan -> {j}"
    );
    // Arti kata bukan tautologi.
    let j = pengetahuan::jawab_bahasa_rencana("Apa arti kata bank?").unwrap_or_default();
    assert!(
        j.is_empty() || !j.to_ascii_lowercase().contains("adalah bank"),
        "bank -> {j}"
    );
}

#[test]
fn f_bulat_besar_eksak() {
    let j = jawaban_hitung("Berapa 111111111 kali 111111111?");
    assert!(
        j.contains("12.345.678.987.654.321"),
        "kali besar -> {j}"
    );
    let j = jawaban_hitung("Berapa 3 pangkat 40?");
    assert!(j.contains("12.157.665.459.056.928.801"), "pangkat -> {j}");
    let j = jawaban_hitung("Berapa 9007199254740993 tambah 2?");
    assert!(j.contains("9.007.199.254.740.995"), "tambah besar -> {j}");
    // Melampaui i128: "sekitar" atau None, bukan digit karangan.
    if let Some(h) = jawab_hitung("Berapa 9999999999999999999999999999999999999999 tambah 1?") {
        assert!(
            h.jawaban.contains("sekitar"),
            "luar i128 -> {}",
            h.jawaban
        );
    }
}

#[test]
fn g_belum_tahu_naik_guru() {
    // Unsur yang memang tidak ada dijawab benar; yang
    // belum tahu (imbuhan/suku kata tak dikenal) None,
    // bukan kalimat belum-tahu yang memblokir guru.
    let j = pengetahuan::jawab_bahasa_rencana(
        "Dalam kalimat 'Kucing itu tidur di kursi', kata apa yang menjadi objek?",
    )
    .unwrap_or_default()
    .to_ascii_lowercase();
    assert!(j.contains("tidak ada objek"), "objek -> {j}");
    assert!(pengetahuan::jawab_bahasa_rencana("Apa imbuhan kata xyzabc?").is_none());
    assert!(pengetahuan::jawab_bahasa_rencana("Berapa suku kata kata bcd?").is_none());
}

#[test]
fn h_evaluasi_faktorial_simbol() {
    assert_eq!(evaluasi("6!"), Some(720.0));
    assert_eq!(evaluasi("0!"), Some(1.0));
    assert_eq!(evaluasi("5! tambah 3"), Some(123.0));
    assert_eq!(evaluasi("(-3)!"), None);
    // Seruan biasa tetap bukan faktorial di jawab_hitung.
    dekat("berapa 5 tambah 3!", 8.0);
}

#[test]
fn kontrol_anti_telan() {
    assert!(jawab_hitung("buka chrome").is_none());
    assert!(jawab_hitung("naikkan volume suara 20 persen").is_none());
}

