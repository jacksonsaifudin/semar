//! Regresi cacat laptop Bos 30 Des 2026: hitungan sederhana
//! di panel lari ke guru/kalkulator, bukan dijawab lokal.

use std::collections::BTreeSet;

use semar::desktop_state::{Bounds, ElementRole, ElementSnapshot};
use semar::distilasi::ContohDistilasi;
use semar::engine::{elemen_profil_picker, judul_picker_profil_chrome};
use semar::hitung::jawab_hitung;
use semar::otak_lokal::{tafsir, BelajarView};

fn apps() -> BTreeSet<String> {
    ["chrome", "calculator", "firefox"]
        .iter()
        .map(|s| s.to_string())
        .collect()
}

#[test]
fn rata_rata_dan_tambah_dijawab_lokal() {
    let rata = jawab_hitung("rata-rata dari 4, 8, 15").expect("rata-rata lokal");
    assert_eq!(rata.nilai, 9.0);
    assert!(rata.jawaban.contains('9'), "{}", rata.jawaban);

    let tambah = jawab_hitung("jawab saja tanpa membuka aplikasi: berapa hasil 12 tambah 7")
        .expect("tambah lokal");
    assert_eq!(tambah.nilai, 19.0);
    assert!(tambah.jawaban.contains("19"), "{}", tambah.jawaban);
}

#[test]
fn hitung_menang_atas_contoh_distilasi_kalkulator() {
    // Contoh distilasi yang mirip kalimat hitung pernah
    // memenangkan rute dan membuka kalkulator di laptop.
    let belajar = BelajarView {
        contoh: vec![ContohDistilasi {
            kunci: "rata-rata dari angka".to_string(),
            langkah: vec!["buka calculator".to_string()],
            nama_skill: "hitung".to_string(),
            app_asal: Some("calculator".to_string()),
            angka_asal: None,
        }],
        ..BelajarView::default()
    };
    let hasil = tafsir("rata-rata dari 4, 8, 15", &apps(), &belajar).expect("tafsir lokal");
    assert!(hasil.langkah.is_empty(), "{:?}", hasil.langkah);
    assert_eq!(hasil.intent.as_deref(), Some("hitung"));
    assert!(
        hasil.jawaban.as_deref().is_some_and(|j| j.contains('9')),
        "{:?}",
        hasil.jawaban
    );

    let hasil = tafsir(
        "jawab saja tanpa membuka aplikasi: berapa hasil 12 tambah 7",
        &apps(),
        &belajar,
    )
    .expect("tafsir lokal");
    assert!(hasil.langkah.is_empty(), "{:?}", hasil.langkah);
    assert!(
        hasil.jawaban.as_deref().is_some_and(|j| j.contains("19")),
        "{:?}",
        hasil.jawaban
    );
}

fn elemen_picker(nama: &str, x: i32) -> ElementSnapshot {
    ElementSnapshot {
        snapshot_id: "snap".to_string(),
        element_id: nama.to_string(),
        app: "chrome".to_string(),
        window_id: "picker".to_string(),
        role: ElementRole::Button,
        name: nama.to_string(),
        enabled: true,
        visible: true,
        focused: false,
        bounds: Bounds::new(x, 100, 200, 200),
        actions: vec!["activate".to_string()],
        value: None,
    }
}

#[test]
fn picker_chrome_terdeteksi_dan_profil_lama_dipilih() {
    assert!(judul_picker_profil_chrome("Who's using Chrome?"));
    assert!(judul_picker_profil_chrome("Siapa yang menggunakan Chrome?"));
    assert!(!judul_picker_profil_chrome("Google Chrome"));
    assert!(!judul_picker_profil_chrome("YouTube - Google Chrome"));

    let elements = vec![
        elemen_picker("black", 100),
        elemen_picker("Your Chrome", 400),
        elemen_picker("Add", 700),
        elemen_picker("Guest mode", 100),
    ];
    let dipilih = elemen_profil_picker(&elements, "picker", Some("Your Chrome"))
        .expect("profil lama terdeteksi");
    assert_eq!(dipilih.name, "Your Chrome");
    // Nama tampil tak dikenal + banyak calon: tidak menebak.
    assert!(elemen_profil_picker(&elements, "picker", None).is_none());
    // Add/tamu tidak pernah jadi pilihan tunggal.
    let hanya_add = vec![elemen_picker("Add", 100), elemen_picker("Guest mode", 400)];
    assert!(elemen_profil_picker(&hanya_add, "picker", None).is_none());
}

#[test]
fn jam_tanggal_sekarang_langkah_kanonik_bukan_jawaban_majemuk() {
    // Jam/hari/tanggal sekarang murni adalah langkah katalog
    // (dijawab mesin dari jam sistem), supaya segmennya sah
    // di perintah majemuk. Jawaban hitung murni sebagai
    // segmen pernah menggagalkan rencana majemuk utuh.
    let kosong = BelajarView::default();
    for (frasa, kanonik) in [
        ("jam berapa sekarang", "jam berapa sekarang"),
        ("sekarang pukul berapa ya", "jam berapa sekarang"),
        ("hari ini hari apa ya", "hari apa ini"),
        ("tanggal berapa hari ini", "hari ini tanggal berapa"),
    ] {
        let hasil = tafsir(frasa, &apps(), &kosong).expect("tafsir lokal");
        assert_eq!(hasil.langkah, vec![kanonik.to_string()], "{frasa}");
    }
    let majemuk = tafsir(
        "bukain firefox dong terus kecilin suaranya habis itu jam berapa sekarang",
        &apps(),
        &kosong,
    )
    .expect("majemuk lokal");
    assert!(
        majemuk.langkah.len() >= 3,
        "langkah majemuk: {:?}",
        majemuk.langkah
    );
    assert!(
        majemuk.langkah.iter().any(|l| l == "jam berapa sekarang"),
        "{:?}",
        majemuk.langkah
    );

    // Geseran relatif bukan hari ini: tetap jawaban hitung
    // tanggal relatif, bukan langkah hari/tanggal sekarang.
    for frasa in ["besok tanggal berapa", "kemarin hari apa"] {
        let hasil = tafsir(frasa, &apps(), &kosong).expect("tafsir lokal");
        assert!(hasil.langkah.is_empty(), "{frasa}: {:?}", hasil.langkah);
        assert!(hasil.jawaban.is_some(), "{frasa}");
    }
}
