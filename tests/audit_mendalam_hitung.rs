//! Regresi audit mendalam: penafsir wajib mengonsumsi
//! seluruh masukan bermakna atau menolak (None) supaya
//! penafsir umum/Otak AI yang menjawab. Angka diganti dari
//! laporan auditor (anti hafalan), soal wajib persis dan
//! kontrol anti-telan tetap disertakan.

use std::collections::BTreeSet;

use semar::hitung::jawab_hitung;
use semar::otak_lokal::{tafsir, BelajarView};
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

fn apps() -> BTreeSet<String> {
    ["chrome", "calculator", "explorer", "notepad"]
        .iter()
        .map(|s| s.to_string())
        .collect()
}

/// Pengetahuan lokal boleh menjawab benar atau menolak
/// (None = naik ke Otak AI), tidak boleh menjawab separuh
/// atau entri tetangga yang salah.
fn pengetahuan_benar_atau_none(soal: &str, benar: &[&str], salah: &[&str]) {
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
fn soal_wajib_dan_kontrol_anti_telan() {
    // Soal wajib persis dari laporan.
    dekat(
        "Di perpustakaan keliling ada 11 rak, tiap rak 48 majalah. Sebanyak 88 majalah dipinjam, lalu sisanya dipindah sama banyak ke 22 kotak. Berapa majalah tiap kotak?",
        20.0,
    );
    // Kontrol: tanpa langkah bagi, tersisa tetap 440.
    dekat(
        "Di perpustakaan ada 11 rak, tiap rak 48 majalah. Sebanyak 88 majalah dipinjam. Berapa majalah yang tersisa?",
        440.0,
    );
    // Perintah aplikasi dan kurang data tidak ditelan hitung.
    assert!(jawab_hitung("buka chrome").is_none());
    assert!(jawab_hitung("naikkan volume suara").is_none());
    assert!(jawab_hitung("naikkan volume suara 20 persen").is_none());
    assert!(
        jawab_hitung("Ada beberapa rak berisi majalah, sebagian dipinjam. Berapa sisanya?")
            .is_none()
    );
}

#[test]
fn aturan_pendek_tidak_membuang_langkah_ekstra() {
    // Kelompok x isi - perubahan, lalu dibagi.
    dekat("Ada 16 kelas, tiap kelas 30 siswa. Sebanyak 64 siswa pindah keluar, lalu sisanya dibagi sama banyak ke 8 aula. Berapa siswa tiap aula?", 52.0);
    dekat("Ada 14 kantong, tiap kantong 30 kelereng. Sebanyak 60 kelereng diambil, lalu sisanya dibagikan sama rata kepada 8 anak. Berapa kelereng tiap anak?", 45.0);
    dekat("Perpustakaan punya 800 buku. Sebanyak 200 buku dipinjam, lalu 80 buku dikembalikan, kemudian sisanya ditata sama banyak di 17 rak. Berapa buku tiap rak?", 40.0);
    dekat("Tabungan Rp1.200.000 diambil Rp300.000, lalu sisanya dibagi sama banyak untuk 9 bulan. Berapa rupiah tiap bulan?", 100_000.0);
    dekat("Di kelas ada 48 siswa, 18 siswa perempuan. Siswa laki-laki dibagi sama rata ke 6 kelompok. Berapa laki-laki tiap kelompok?", 5.0);
    dekat(
        "Ibu membagi 7 kotak kue, tiap kotak 24 kue, sama rata ke 8 anak. Berapa kue tiap anak?",
        21.0,
    );
    dekat("Pabrik membuat 140 botol per hari selama 5 hari. Sebanyak 100 botol rusak, lalu sisanya dikemas berisi 24 botol. Berapa kemasan yang terbentuk?", 25.0);
    // Pembagi tidak ikut dijumlah sebagai belanja.
    dekat("Uang Rp800.000 dibelanjakan Rp150.000 dan Rp50.000, lalu sisanya dibagi sama banyak ke 6 orang. Berapa rupiah tiap orang?", 100_000.0);
    dekat("Harga barang Rp210.000 ditambah ongkir Rp30.000 dikurangi potongan Rp60.000, lalu dibayar bersama oleh 6 orang sama besar. Berapa rupiah tiap orang?", 30_000.0);
    dekat("Harga motor Rp30.000.000, uang muka Rp6.000.000, sisanya cicilan per bulan selama 12 bulan. Berapa rupiah cicilan per bulan?", 2_000_000.0);
    dekat(
        "Gaji Rp10.000.000 dipotong pajak 10% dan iuran Rp500.000. Berapa rupiah gaji bersihnya?",
        8_500_000.0,
    );
    dekat("Toko membuat 50 roti pada pagi hari dan 40 roti pada sore hari. Sebanyak 35 roti terjual. Berapa roti yang belum terjual?", 55.0);
    dekat("Toko membuat 120 roti. Pada pagi hari terjual 45 roti dan sore hari 35 roti. Berapa roti yang belum terjual?", 40.0);
    dekat("Harga beras Rp16.000 per kg. Ibu membeli 5 kg dan membayar dengan uang Rp100.000. Berapa rupiah kembaliannya?", 20_000.0);
    dekat("Andi membaca 25 halaman per hari. Buku itu 350 halaman dan sudah dibaca 100 halaman. Berapa hari lagi sampai selesai?", 10.0);
    dekat("Pita 480 cm dipotong sama panjang untuk 8 anak, lalu tiap anak memotong pitanya menjadi 4 bagian sama panjang. Berapa cm tiap bagian?", 15.0);
}

#[test]
fn rantai_umum_berbasis_peran() {
    // Dua perubahan sebelum bagi.
    dekat("Ada 10 peti, tiap peti 30 apel. Sebanyak 60 apel busuk dan 40 apel terjual, lalu sisanya dibagi sama banyak ke 8 keranjang. Berapa apel tiap keranjang?", 25.0);
    // Urutan dibalik: perubahan disebut sebelum kelompok.
    dekat("Sebanyak 60 apel busuk dari 10 peti yang tiap peti berisi 30 apel, lalu sisanya dibagi sama banyak ke 8 keranjang. Berapa apel tiap keranjang?", 30.0);
    // Tahun pengecoh bukan operand.
    dekat("Pada tahun 2021 sebuah koperasi mempunyai 12 kotak, tiap kotak 25 buku. Pada tahun 2022 sebanyak 40 buku dipinjam, lalu sisanya dibagi sama banyak ke 13 rak. Berapa buku tiap rak?", 20.0);
    // Total tambah lalu bagi.
    dekat("Sebanyak 420 kelereng ditambah 180 kelereng, lalu seluruhnya dibagi sama rata ke 20 anak. Berapa kelereng tiap anak?", 30.0);
    dekat("Ada 720 botol dan 280 botol lagi, seluruhnya dibagi sama banyak ke 25 kotak. Berapa botol tiap kotak?", 40.0);
    dekat("Sebuah tali 7,5 meter ditambah 2,5 meter, lalu dipotong menjadi 4 bagian sama panjang. Berapa meter tiap bagian?", 2.5);
    dekat("Ada 1.800 kursi dikurangi 300 kursi, lalu sisanya ditata sama banyak di 25 ruangan. Berapa kursi tiap ruangan?", 60.0);
    // Tambah sesudah bagi.
    dekat("Sebanyak 840 buku dibagi sama banyak ke 24 kotak, lalu tiap kotak ditambah 5 buku. Berapa buku tiap kotak sekarang?", 40.0);
    dekat("Sebanyak 960 pensil dibagi sama rata ke 32 anak, lalu tiap anak memberikan 4 pensil kepada temannya. Berapa pensil tiap anak sekarang?", 26.0);
    // Laju konsumsi lalu perjalanan tambahan: total bensin.
    dekat("Mobil menempuh 300 km dengan 25 liter bensin. Berapa liter total bensin untuk perjalanan itu ditambah 90 km lagi dengan laju yang sama?", 32.5);
    // Harga satuan proporsi lalu beli lagi: total belanja.
    dekat("Ibu membeli 5 kg gula seharga Rp90.000. Lalu ia membeli 4 kg lagi dengan harga sama. Berapa rupiah total belanjanya?", 162_000.0);
}

#[test]
fn pengetahuan_kualifikasi_tidak_dibuang() {
    pengetahuan_benar_atau_none(
        "Siapa presiden Indonesia sebelum Prabowo?",
        &["joko", "jokowi"],
        &["prabowo subianto, bos", "saat ini prabowo"],
    );
    pengetahuan_benar_atau_none(
        "Siapa presiden ketujuh Indonesia?",
        &["joko", "jokowi"],
        &["prabowo"],
    );
    pengetahuan_benar_atau_none(
        "Siapa wakil presiden Indonesia sebelum Gibran?",
        &["ma'ruf", "maruf"],
        &["gibran rakabuming"],
    );
    pengetahuan_benar_atau_none(
        "Apa ibu kota lama Indonesia sebelum Jakarta?",
        &["yogyakarta", "bukittinggi"],
        &["adalah jakarta"],
    );
    pengetahuan_benar_atau_none(
        "Apa mata uang Jepang sebelum yen?",
        &["mon", "ryo", "shu"],
        &["adalah yen"],
    );
    pengetahuan_benar_atau_none("Benua terbesar kedua di dunia apa?", &["afrika"], &["asia"]);
    pengetahuan_benar_atau_none(
        "Planet terbesar kedua di tata surya apa?",
        &["saturnus"],
        &["jupiter"],
    );
    pengetahuan_benar_atau_none(
        "Negara terbesar kedua di dunia apa?",
        &["kanada"],
        &["rusia"],
    );
    pengetahuan_benar_atau_none(
        "Gunung tertinggi kedua di dunia apa?",
        &["k2", "godwin"],
        &["everest"],
    );
    pengetahuan_benar_atau_none(
        "Planet apa yang bukan planet terbesar di tata surya?",
        &[
            "saturnus",
            "uranus",
            "neptunus",
            "bumi",
            "mars",
            "venus",
            "merkurius",
        ],
        &["adalah jupiter"],
    );
    pengetahuan_benar_atau_none(
        "Planet terbesar yang bercincin apa?",
        &["saturnus"],
        &["jupiter"],
    );
    pengetahuan_benar_atau_none("Hewan darat terbesar di dunia apa?", &["gajah"], &["paus"]);
    pengetahuan_benar_atau_none(
        "Gunung tertinggi di dunia berapa meter?",
        &["8.848", "8848", "8.849", "8849"],
        &[],
    );
    // Kontrol tanpa kualifikasi tetap dijawab lokal.
    let j = pengetahuan::jawab("Planet terbesar di tata surya apa?").unwrap_or_default();
    assert!(j.contains("Jupiter"), "{j}");
    let j = pengetahuan::jawab("Hewan terbesar di dunia apa?").unwrap_or_default();
    assert!(j.contains("paus biru"), "{j}");
}

#[test]
fn ibu_kota_provinsi_nama_terpanjang_dan_baru() {
    for (soal, kota) in [
        ("Ibu kota Papua Barat Daya apa?", "Sorong"),
        ("Ibu kota Papua Pegunungan apa?", "Wamena"),
        ("Ibu kota Papua Selatan apa?", "Merauke"),
        ("Ibu kota Papua Tengah apa?", "Nabire"),
        ("Ibu kota Kalimantan Utara apa?", "Tanjung Selor"),
        ("Ibu kota Papua Barat apa?", "Manokwari"),
        ("Ibu kota Papua apa?", "Jayapura"),
    ] {
        let j = pengetahuan::jawab_bahasa_rencana(soal)
            .or_else(|| pengetahuan::jawab(soal))
            .unwrap_or_else(|| panic!("tidak dijawab: {soal}"));
        assert!(j.contains(kota), "{soal} -> {j}, harap {kota}");
    }
}

#[test]
fn mata_uang_tidak_basi() {
    let j = pengetahuan::jawab_bahasa_rencana("Mata uang Bulgaria apa?")
        .or_else(|| pengetahuan::jawab("Mata uang Bulgaria apa?"))
        .unwrap_or_default();
    assert!(j.to_ascii_lowercase().contains("euro"), "{j}");
    assert!(!j.to_ascii_lowercase().contains("lev"), "{j}");
    let j = pengetahuan::jawab_bahasa_rencana("Mata uang Zimbabwe apa?")
        .or_else(|| pengetahuan::jawab("Mata uang Zimbabwe apa?"))
        .unwrap_or_default();
    assert!(j.contains("ZiG"), "{j}");
}

#[test]
fn terjemahan_utuh_atau_none() {
    // Banyak target berkutip: jawab semua atau None.
    let soal = "Terjemahkan 'terima kasih banyak' dan 'sampai jumpa besok' ke bahasa Inggris";
    if let Some(j) = pengetahuan::jawab_bahasa_rencana(soal) {
        let rendah = j.to_ascii_lowercase();
        assert!(rendah.contains("thank you"), "{j}");
        assert!(rendah.contains("see you"), "{j}");
        assert!(rendah.contains("tomorrow"), "{j}");
    }
    // Target berkutip panjang yang tidak dikenal: None,
    // bukan potongan kata di dalamnya (besok -> tomorrow).
    let soal = "Terjemahkan 'saya akan pergi ke pasar besok pagi bersama ibu' ke bahasa Inggris";
    assert!(
        pengetahuan::jawab_bahasa_rencana(soal).is_none(),
        "kalimat tak dikenal wajib None"
    );
    // Frasa relatif hanya bila memang targetnya.
    let j = pengetahuan::jawab_bahasa_rencana("Terjemahkan 'besok' ke bahasa Inggris")
        .unwrap_or_default();
    assert!(j.contains("tomorrow"), "{j}");
    // Banyak target tanpa kutip: semua atau None.
    let soal = "Terjemahkan kucing dan anjing ke bahasa Inggris";
    if let Some(j) = pengetahuan::jawab_bahasa_rencana(soal) {
        assert!(j.contains("cat") && j.contains("dog"), "{j}");
    }
}

#[test]
fn belum_ada_di_basis_naik_ke_otak_ai() {
    // None dari otak lokal = eskalasi ke Otak AI/guru;
    // jawaban jujur hanya bila guru tidak terpasang
    // (ditangani mesin pemanggil, bukan Some final di sini).
    for soal in [
        "Siapa presiden Amerika Serikat sekarang?",
        "Siapa presiden Prancis sekarang?",
        "Ibu kota Burundi apa?",
        "Ibu kota Benin apa?",
        "Apa sinonim kata melankolis?",
        "Terjemahkan 'keberlanjutan' ke bahasa Inggris",
        "Tanggal merah Februari 2027 kapan saja?",
    ] {
        let t = tafsir(soal, &apps(), &BelajarView::default());
        assert!(t.is_none(), "{soal} wajib None (eskalasi), dapat {t:?}");
    }
}
