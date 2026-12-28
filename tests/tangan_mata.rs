use semar::desktop_state::{ElementRole, ElementSnapshot, WindowSnapshot};
use semar::layar::{diff_elemen, rincian_layar};
use semar::pola::tafsir_pola;
use std::collections::BTreeSet;

fn langkah(teks: &str) -> Vec<String> {
    tafsir_pola(teks, &BTreeSet::new())
        .unwrap_or_else(|| panic!("tidak tertafsir: {teks}"))
        .langkah
}

#[test]
fn pintasan_keyboard_indonesia() {
    assert_eq!(langkah("salin ini"), vec!["tekan ctrl+c"]);
    assert_eq!(langkah("tempel di sini"), vec!["tekan ctrl+v"]);
    assert_eq!(langkah("simpan dokumen ini"), vec!["tekan ctrl+s"]);
    assert_eq!(langkah("pilih semua teks"), vec!["tekan ctrl+a"]);
}

#[test]
fn alarm_format_indonesia() {
    assert_eq!(langkah("pasang alarm jam 7"), vec!["alarm jam 07.00 alarm"]);
    assert_eq!(
        langkah("bangunkan aku jam 7 malam"),
        vec!["alarm jam 19.00 alarm"]
    );
    assert_eq!(langkah("alarm setengah 8"), vec!["alarm jam 07.30 alarm"]);
    assert_eq!(
        langkah("alarm 30 menit lagi"),
        vec!["ingatkan saya 30 menit lagi untuk alarm"]
    );
    assert_eq!(langkah("daftar alarm"), vec!["daftar pengingat"]);
    assert_eq!(langkah("batalkan alarm 3"), vec!["batalkan pengingat 3"]);
}

#[test]
fn chrome_cari_dan_ketik() {
    let cari = langkah("cari resep rendang di chrome");
    assert!(
        cari[0].contains("google.com/search?q=resep+rendang"),
        "{cari:?}"
    );
    assert_eq!(
        langkah("ketik halo dunia di chrome"),
        vec!["fokus chrome", "ketik halo dunia"]
    );
    assert_eq!(langkah("bacakan layar"), vec!["rincian layar"]);
    assert_eq!(
        langkah("sambung browser otomatis"),
        vec!["sambung browser otomatis"]
    );
}

fn jendela(app: &str, judul: &str, fokus: bool) -> WindowSnapshot {
    WindowSnapshot {
        id: "1".into(),
        app: app.into(),
        title: judul.into(),
        focused: fokus,
        bounds: None,
    }
}

fn elemen(nama: &str, role: ElementRole) -> ElementSnapshot {
    ElementSnapshot {
        snapshot_id: "s".into(),
        element_id: "e".into(),
        app: "chrome".into(),
        window_id: "1".into(),
        role,
        name: nama.into(),
        enabled: true,
        visible: true,
        focused: false,
        bounds: None,
        actions: vec!["activate".into()],
        value: None,
    }
}

#[test]
fn rincian_layar_persis_tanpa_mengarang() {
    let hasil = rincian_layar(
        &[jendela("chrome", "Resep Rendang - Google Chrome", true)],
        &[elemen("Simpan", ElementRole::Button)],
        Some("password hunter2secret"),
        &["elemen aksesibilitas: sebagian tidak terbaca".into()],
    );
    assert!(hasil.contains("chrome"), "{hasil}");
    assert!(hasil.contains("Resep Rendang"), "{hasil}");
    assert!(hasil.contains("tombol \"Simpan\""), "{hasil}");
    assert!(!hasil.contains("hunter2secret"), "rahasia bocor: {hasil}");
    assert!(hasil.contains("Tidak terbaca"), "{hasil}");

    let kosong = rincian_layar(&[], &[], None, &[]);
    assert!(kosong.contains("tidak ada jendela berfokus"), "{kosong}");
    assert!(kosong.contains("tidak terbaca"), "{kosong}");
}

#[test]
fn diff_elemen_persis() {
    let (muncul, hilang) = diff_elemen(
        &[elemen("Simpan", ElementRole::Button)],
        &[elemen("Batal", ElementRole::Button)],
    );
    assert_eq!(muncul, vec!["Batal"]);
    assert_eq!(hilang, vec!["Simpan"]);
}
