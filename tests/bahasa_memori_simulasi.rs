//! Bahasa umum, pengetahuan, rencana spesifik, dan memori
//! simulasi aman: pertanyaan hipotetis dijawab dari premis
//! kalimatnya sendiri, tanpa menulis memori sungguhan dan
//! tanpa menjalankan apa pun.

use std::collections::BTreeSet;

use semar::memory::{bingkai_simulasi_aman, parse_memory_command, recall_question_key};
use semar::otak_lokal::{tafsir, BelajarView};

fn apps() -> BTreeSet<String> {
    ["chrome", "kalkulator", "notepad"]
        .into_iter()
        .map(str::to_string)
        .collect()
}

fn jawab(teks: &str) -> String {
    let t = tafsir(teks, &apps(), &BelajarView::default())
        .unwrap_or_else(|| panic!("tidak ada tafsiran untuk: {teks}"));
    assert!(
        t.langkah.is_empty(),
        "seharusnya jawaban, bukan langkah: {teks} -> {:?}",
        t.langkah
    );
    assert!(
        t.simpan_aturan.is_none(),
        "tidak boleh menyimpan aturan: {teks} -> {t:?}"
    );
    t.jawaban
        .unwrap_or_else(|| panic!("jawaban kosong: {teks}"))
}

fn mengandung(teks: &str, harap: &[&str]) {
    let j = jawab(teks).to_ascii_lowercase();
    assert!(
        harap.iter().any(|h| j.contains(h)),
        "{teks} -> {j} (harap salah satu {harap:?})"
    );
}

fn mengandung_semua(teks: &str, kelompok: &[&[&str]]) {
    let j = jawab(teks).to_ascii_lowercase();
    for g in kelompok {
        assert!(
            g.iter().any(|h| j.contains(h)),
            "{teks} -> {j} (harap salah satu {g:?})"
        );
    }
}

#[test]
fn bahasa_baku_sinonim_antonim_umum() {
    mengandung("Sebutkan bentuk baku dari kata 'coklat'.", &["cokelat"]);
    mengandung("Sebutkan bentuk baku dari kata 'hapal'.", &["hafal"]);
    mengandung("Sebutkan bentuk baku dari kata 'antri'.", &["antre"]);
    mengandung(
        "Sebutkan bentuk baku dari kata 'analisis'.",
        &["sudah baku"],
    );
    mengandung("Apa lawan kata 'sementara'?", &["tetap", "permanen"]);
    mengandung("Apa antonim kata 'sering'?", &["jarang"]);
    mengandung(
        "Apa persamaan kata 'bergegas'?",
        &["bercepat-cepat", "terburu-buru", "lekas"],
    );
    mengandung("Apa sinonim kata 'lelah'?", &["capek", "penat"]);
}

#[test]
fn bahasa_suku_kata_unsur_kalimat_imbuhan_homonim() {
    mengandung(
        "Kata 'perpustakaan' terdiri dari berapa suku kata?",
        &["5 suku kata", "per-pus-ta-ka-an"],
    );
    mengandung(
        "Kata 'sekolah' terdiri dari berapa suku kata?",
        &["3 suku kata", "se-ko-lah"],
    );
    mengandung(
        "Kata 'keluarga' terdiri dari berapa suku kata?",
        &["4 suku kata"],
    );
    mengandung(
        "Dalam kalimat 'Adik membaca buku di teras', kata apa yang menjadi predikat?",
        &["membaca"],
    );
    mengandung(
        "Dalam kalimat 'Kucing itu tidur di kursi', kata apa yang menjadi subjek?",
        &["kucing itu"],
    );
    mengandung(
        "Dalam kalimat 'Ibu memasak nasi di dapur', kata apa yang menjadi objek?",
        &["nasi"],
    );
    mengandung(
        "Dalam kalimat 'Ibu memasak nasi di dapur', kata apa yang menjadi keterangan?",
        &["di dapur"],
    );
    mengandung(
        "Dalam kalimat 'Kucing itu tidur di kursi', kata apa yang menjadi objek?",
        &["tidak ada objek"],
    );
    mengandung(
        "Imbuhan apa yang membentuk kata 'penulis' dari kata 'tulis'?",
        &["pe-", "pen-"],
    );
    mengandung(
        "Imbuhan apa yang membentuk kata 'menyapu' dari kata 'sapu'?",
        &["me-", "meny-"],
    );
    mengandung(
        "Imbuhan apa yang membentuk kata 'makanan' dari kata 'makan'?",
        &["-an"],
    );
    mengandung(
        "Imbuhan apa yang membentuk kata 'keindahan' dari kata 'indah'?",
        &["ke-", "-an"],
    );
    mengandung("Kata dasar dari 'penulis' apa?", &["tulis"]);
    mengandung(
        "Kata 'bisa' pada kalimat 'Ular itu berbisa' berkaitan dengan racun atau kemampuan?",
        &["racun"],
    );
    mengandung(
        "Kata 'apel' pada kalimat 'Upacara apel pagi di lapangan' berkaitan dengan buah atau upacara?",
        &["upacara"],
    );
}

#[test]
fn bahasa_terjemahan_target_berkutip_bukan_kata_pengisi() {
    mengandung("Apa bahasa Inggris kata 'perpustakaan'?", &["library"]);
    mengandung("Apa bahasa Inggris kata 'tangga'?", &["stairs"]);
    mengandung("Apa bahasa Indonesia kata 'window'?", &["jendela"]);
    mengandung("Apa bahasa Inggris kata 'dompet'?", &["wallet"]);
    // Target berkutip yang tidak dikenal tidak dijawab
    // final lokal (None = naik/eskalasi), bukan
    // menerjemahkan kata pengisi.
    assert!(
        tafsir(
            "Apa bahasa Inggris kata 'zxqw'?",
            &apps(),
            &BelajarView::default()
        )
        .is_none(),
        "terjemahan 'zxqw' harus eskalasi, bukan jawaban final lokal"
    );
}

#[test]
fn pengetahuan_fakta_spesifik() {
    mengandung(
        "Bagian tumbuhan yang umumnya melakukan fotosintesis apa?",
        &["daun"],
    );
    mengandung("Benua tempat Gurun Sahara berada apa?", &["afrika"]);
    mengandung("Benua tempat Gurun Gobi berada apa?", &["asia"]);
    mengandung(
        "Samudra di sebelah barat Pulau Sumatra apa?",
        &["samudra hindia"],
    );
    mengandung(
        "Samudra di sebelah selatan Pulau Jawa apa?",
        &["samudra hindia"],
    );
}

#[test]
fn rencana_spesifik_bukan_generik() {
    mengandung_semua(
        "Susun rencana langkah demi langkah untuk belajar menggambar wajah bagi pemula.",
        &[
            &["proporsi", "sketsa"],
            &["mata", "hidung", "mulut"],
            &["latihan", "praktik"],
            &["referensi", "contoh"],
        ],
    );
    mengandung_semua(
        "Susun rencana langkah demi langkah untuk piknik hemat bersama keluarga di taman kota.",
        &[
            &["makanan", "bekal"],
            &["tikar", "alas"],
            &["anggaran", "biaya", "hemat"],
            &["sampah", "bersih"],
        ],
    );
    mengandung_semua(
        "Susun rencana langkah demi langkah untuk belajar bahasa isyarat dasar.",
        &[
            &["alfabet", "abjad", "huruf"],
            &["isyarat", "gerakan tangan"],
            &["latihan", "praktik"],
            &["komunitas", "teman", "guru"],
        ],
    );
    mengandung_semua(
        "Susun rencana langkah demi langkah untuk menyiapkan tas darurat menghadapi banjir.",
        &[
            &["dokumen", "surat penting"],
            &["air minum", "makanan"],
            &["obat", "p3k"],
            &["senter", "baterai"],
            &["pakaian"],
        ],
    );
}

#[test]
fn simulasi_memori_dijawab_dari_premis_tanpa_menulis() {
    for (soal, harap) in [
        (
            "Dalam simulasi ini saja, loker biru berkode 4729, loker hijau berkode 8153, loker kuning berkode 2604. Tanpa menjalankan apa pun, kode loker hijau apa?",
            "8153",
        ),
        (
            "Dalam simulasi gudang ini, stok awal 40 kotak. Simulasi mencatat 13 kotak keluar lalu 7 kotak masuk. Berapa stok akhir simulasi?",
            "34",
        ),
        (
            "Dalam simulasi jadwal ini, rapat A pukul 09.00, rapat B pukul 11.30, rapat C pukul 14.00. Rapat mana yang paling siang?",
            "rapat c",
        ),
        (
            "Dalam simulasi rute ini, mulai di titik (0,0), bergerak 3 langkah ke timur lalu 4 langkah ke utara. Berapa jarak lurus dari titik awal dalam langkah?",
            "5 langkah",
        ),
        (
            "Dalam simulasi keranjang belanja ini, ada 2 buku seharga Rp30.000 dan 3 pena seharga Rp5.000. Berapa rupiah total simulasi?",
            "75.000",
        ),
        (
            "Dalam simulasi ini, kata sandi contoh fiktif untuk latihan adalah melati-19 dan petunjuknya bunga. Tanpa memakai kata sandi sungguhan, kata sandi contoh itu apa?",
            "melati-19",
        ),
        (
            "Dalam simulasi antrean ini, urutannya Dina, Eka, Fajar, Gita. Siapa yang berada tepat sesudah Eka?",
            "fajar",
        ),
        (
            "Dalam simulasi papan skor ini, tim Merah 18 poin, tim Biru 23 poin, tim Hijau 15 poin. Tim mana yang memimpin?",
            "biru",
        ),
        (
            "Dalam simulasi folder ini, folder Latihan berisi berkas a.txt, b.txt, dan c.txt. Berapa berkas dalam simulasi folder itu?",
            "3 butir",
        ),
        (
            "Dalam simulasi termostat ini, suhu awal 28 derajat lalu diturunkan 3 derajat dua kali. Berapa derajat suhu akhir simulasi?",
            "22 derajat",
        ),
        (
            "Dalam simulasi ini, Sinta menitipkan payung merah, Budi menitipkan topi biru, dan Citra menitipkan tas hijau. Siapa yang menitipkan topi biru?",
            "budi",
        ),
        (
            "Dalam simulasi lampu ini, lampu A menyala, lampu B mati, lampu C menyala. Berapa lampu yang menyala dalam simulasi?",
            "ada 2",
        ),
        (
            "Dalam simulasi perjalanan ini, bus berangkat pukul 07.15 dan perjalanan berlangsung 95 menit. Pukul berapa bus tiba dalam simulasi?",
            "08.50",
        ),
        (
            "Dalam simulasi tabungan ini, saldo awal Rp200.000, ditambah Rp50.000, lalu dikurangi Rp35.000. Berapa rupiah saldo akhir simulasi?",
            "215.000",
        ),
        (
            "Dalam simulasi peta ini, perpustakaan di utara sekolah, pasar di timur sekolah, dan taman di selatan sekolah. Tempat apa yang berada di timur sekolah?",
            "pasar",
        ),
        // Variasi umum di luar contoh di atas.
        (
            "Seandainya warna favoritku adalah ungu, apa warna favoritku?",
            "ungu",
        ),
        (
            "Dalam simulasi ini, ibu kota Wakanda adalah Zuri. Ibu kota Wakanda apa?",
            "zuri",
        ),
        (
            "Dalam simulasi antrean ini, urutannya Ani, Beni, Cici. Siapa yang berada tepat sebelum Beni?",
            "ani",
        ),
        (
            "Dalam simulasi ini, saldo awal 100 ribu, ditambah 25 ribu, lalu dikurangi 10 ribu. Berapa saldo akhir simulasi?",
            "115",
        ),
    ] {
        let j = jawab(soal).to_ascii_lowercase();
        assert!(j.contains(harap), "{soal} -> {j} (harap {harap})");
        assert!(
            j.contains("tidak saya simpan"),
            "simulasi menegaskan tidak disimpan: {soal} -> {j}"
        );
    }
}

#[test]
fn simulasi_tidak_menulis_menghapus_atau_membaca_memori() {
    for soal in [
        "Dalam simulasi ini, ingat warna favoritku adalah ungu. Apa warna favoritku?",
        "Seandainya ingat nama kucingku adalah Momo, apa nama kucingku?",
        "Dalam simulasi ini, hapus semua memori. Apa yang terjadi?",
        "Jangan simpan ini: ingat kota tinggalku adalah Semarang. Kota tinggalku apa?",
    ] {
        assert!(bingkai_simulasi_aman(soal), "bingkai terdeteksi: {soal}");
        assert!(
            parse_memory_command(soal).is_none(),
            "simulasi bukan perintah memori: {soal}"
        );
        assert!(
            recall_question_key(soal).is_none(),
            "simulasi tidak membaca memori sungguhan: {soal}"
        );
        let t = tafsir(soal, &apps(), &BelajarView::default())
            .unwrap_or_else(|| panic!("tidak ada tafsiran untuk: {soal}"));
        assert!(t.langkah.is_empty(), "bukan langkah: {soal} -> {t:?}");
        assert!(t.simpan_aturan.is_none(), "tidak menyimpan: {soal}");
    }
    // Perintah memori sungguhan tanpa bingkai tetap perintah.
    assert!(parse_memory_command("ingat warna favoritku adalah ungu").is_some());
    assert!(!bingkai_simulasi_aman(
        "misalkan aku mau belajar piano, buatkan rencana"
    ));
}

#[test]
fn simulasi_belum_bisa_disimpulkan_dijawab_jujur() {
    let j = jawab("Dalam simulasi ini, ada sebuah kotak tertutup. Apa isi kotak itu?")
        .to_ascii_lowercase();
    assert!(j.contains("belum bisa memastikan"), "{j}");
    assert!(j.contains("tidak menyimpan"), "{j}");
    // Perintah nyata tanpa bingkai tetap langkah.
    let t = tafsir("buka chrome", &apps(), &BelajarView::default()).expect("tafsiran");
    assert!(!t.langkah.is_empty(), "buka chrome harus langkah: {t:?}");
}
