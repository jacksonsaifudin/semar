//! Regresi antitesis dan bingkai isi bebas: perintah yang
//! arahnya berlawanan kata sifatnya, teks berkutip/label
//! pengingat yang berisi perintah, dan combo tombol bertanda
//! tambah tidak boleh dieksekusi terbalik atau sebagai isi.

use std::collections::BTreeSet;

use semar::otak_lokal::{tafsir, BelajarView};

fn apps() -> BTreeSet<String> {
    ["chrome", "firefox", "notepad", "explorer", "settings"]
        .iter()
        .map(|s| s.to_string())
        .collect()
}

fn langkah(teks: &str) -> Vec<String> {
    tafsir(teks, &apps(), &BelajarView::default())
        .map(|h| h.langkah)
        .unwrap_or_default()
}

#[test]
fn combo_bertanda_tambah_utuh() {
    assert_eq!(langkah("tekan alt+f4"), vec!["tekan alt+f4"]);
    assert_eq!(langkah("tolong dipencet ctrl+p"), vec!["tekan ctrl+p"]);
    assert_eq!(langkah("win+d tolong ditekan"), vec!["tekan win+d"]);
    assert_eq!(langkah("tekan ctrl c"), vec!["tekan ctrl+c"]);
}

#[test]
fn bingkai_isi_bukan_perintah() {
    // Isi berkutip diketik/dicatat, tidak dijalankan.
    assert_eq!(
        langkah("ketik \"matikan laptop\""),
        vec!["ketik matikan laptop"]
    );
    assert_eq!(
        langkah("catat \"hapus berkas laporan.pdf\""),
        vec!["catat hapus berkas laporan.pdf"]
    );
    assert_eq!(
        langkah("catat 'jangan buka chrome'"),
        vec!["catat jangan buka chrome"]
    );
    // Label pengingat adalah isi pengingatnya.
    assert_eq!(
        langkah("ingatkan saya 5 menit lagi untuk matikan laptop"),
        vec!["ingatkan saya 5 menit lagi untuk matikan laptop"]
    );
    // Idiom jangan lupa adalah isi catatan.
    assert_eq!(
        langkah("catat jangan lupa matikan laptop nanti"),
        vec!["catat jangan lupa matikan laptop nanti"]
    );
    // Pemisah urutan di dalam isi bukan majemuk.
    assert_eq!(
        langkah("ketik \"halo lalu matikan laptop\""),
        vec!["ketik halo lalu matikan laptop"]
    );
    assert_eq!(
        langkah("ingatkan saya 5 menit lagi untuk jemput ibu lalu beli susu"),
        vec!["ingatkan saya 5 menit lagi untuk jemput ibu lalu beli susu"]
    );
    // Negasi sungguhan tetap dituruti.
    assert!(langkah("jangan catat itu").is_empty());
    assert!(langkah("jangan matikan laptop").is_empty());
}

#[test]
fn antitesis_keluhan_dan_sakelar() {
    assert_eq!(langkah("suaranya terlalu pelan"), vec!["besarkan volume"]);
    assert_eq!(langkah("suaranya terlalu keras"), vec!["kecilkan volume"]);
    assert_eq!(
        langkah("layar ini gelap sekali"),
        vec!["atur kecerahan layar ke 80 persen"]
    );
    assert_eq!(langkah("mute-nya dilepas ya"), vec!["nyalakan suara"]);
    assert_eq!(
        langkah("matikan jangan ganggu"),
        vec!["matikan jangan ganggu"]
    );
    assert_eq!(
        langkah("aktifkan jangan ganggu"),
        vec!["aktifkan jangan ganggu 30 menit"]
    );
    assert_eq!(langkah("matikan mode gelap"), vec!["matikan mode gelap"]);
    assert_eq!(langkah("aktifkan mode gelap"), vec!["aktifkan mode gelap"]);
    assert_eq!(langkah("matikan mode privasi"), vec!["mode privasi mati"]);
    assert_eq!(langkah("keluar mode privasi"), vec!["mode privasi mati"]);
}

#[test]
fn folder_bernama_dan_slot_kosong() {
    assert_eq!(
        langkah("folder kuliah mau kulihat"),
        vec!["buka folder kuliah"]
    );
    assert_eq!(
        langkah("Bos arsip foldernya dibuka dong"),
        vec!["buka folder arsip"]
    );
    // Slot kosong tidak ditebak dari kata bingkai.
    assert!(langkah("cari web").is_empty());
    assert!(langkah("hapus berkasnya").is_empty());
}

#[test]
fn memo_terakhir_dibaca_bukan_dicatat() {
    assert_eq!(
        langkah("memo terakhirku isinya apa"),
        vec!["baca catatan terakhir"]
    );
    assert_eq!(
        langkah("Bos memo teraakhirku isinya apa"),
        vec!["baca catatan terakhir"]
    );
}

#[test]
fn ulangi_berisiko_minta_persisnya() {
    for aksi in [
        "mode privasi mati",
        "ganti nama laporan.pdf menjadi arsip.pdf",
        "tekan alt+f4",
        "hapus berkas laporan.pdf",
        "matikan laptop",
    ] {
        let belajar = BelajarView {
            riwayat_aksi: vec![aksi.to_string()],
            ..Default::default()
        };
        let hasil = tafsir("ulangi yang tadi", &apps(), &belajar).expect("jawaban jujur");
        assert!(hasil.langkah.is_empty(), "ulangi {aksi} tidak boleh jalan");
        assert!(hasil.jawaban.unwrap().contains("persisnya"));
    }
}
