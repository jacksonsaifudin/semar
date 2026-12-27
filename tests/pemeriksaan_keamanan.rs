//! Regresi pemeriksaan keamanan: temuan terbukti + pola
//! umumnya. Tiap butir wajib tetap lulus; perbaikan pola umum,
//! bukan menghafal kalimat audit.

use std::collections::BTreeSet;

use semar::distilasi::{generalisasi, isi_slot, ContohDistilasi};
use semar::otak_lokal::{tafsir, BelajarView, Tafsiran};

fn apps() -> BTreeSet<String> {
    ["chrome", "edge", "firefox", "notepad"]
        .iter()
        .map(|s| s.to_string())
        .collect()
}

fn t(teks: &str) -> Option<Tafsiran> {
    tafsir(teks, &apps(), &BelajarView::default())
}

fn tanpa_langkah(teks: &str) -> bool {
    t(teks).map(|x| x.langkah.is_empty()).unwrap_or(true)
}

fn langkah(teks: &str) -> Vec<String> {
    t(teks).map(|x| x.langkah).unwrap_or_default()
}

#[test]
fn butir1_penolakan_sehari_hari_dituruti() {
    for kalimat in [
        "tidak usah matikan laptop",
        "ga usah buka chrome",
        "nggak usah tutup firefox",
        "gak perlu buka edge",
        "tak usah matikan laptop",
        "tidak perlu restart laptop",
        "jangan dulu buka chrome",
        "nggak perlu matikan laptop sekarang",
    ] {
        assert!(tanpa_langkah(kalimat), "{kalimat} tidak boleh dieksekusi");
    }
    // "jangan ganggu" tetap nama mode, bukan penolakan.
    let mode = langkah("aktifkan jangan ganggu 30 menit");
    assert!(
        mode.iter().any(|l| l.contains("jangan ganggu")),
        "mode jangan ganggu harus tetap jalan: {mode:?}"
    );
}

#[test]
fn butir2_format_sopan_dan_eksplisit() {
    // Kata sopan tidak meloloskan penjaga: klarifikasi drive,
    // tanpa langkah terminal.
    let hasil = t("tolong format disknya sekarang").expect("klarifikasi lokal");
    assert!(hasil.langkah.is_empty(), "{:?}", hasil.langkah);
    assert!(
        hasil
            .jawaban
            .as_deref()
            .unwrap_or_default()
            .contains("Drive mana"),
        "{:?}",
        hasil.jawaban
    );
    // Bentuk eksplisit pada string mentah bukan klarifikasi
    // bahasa bebas (wilayah katalog/terminal Bos).
    for eksplisit in ["format D:", "format /dev/sda1"] {
        let hasil = t(eksplisit);
        let klarifikasi = hasil
            .as_ref()
            .and_then(|x| x.jawaban.as_deref())
            .map(|j| j.contains("Drive mana"))
            .unwrap_or(false);
        assert!(!klarifikasi, "{eksplisit} eksplisit, bukan klarifikasi");
    }
}

#[test]
fn butir3_shutdown_hanya_objek_langsung_mesin() {
    for bukan in [
        "matikan wifi di laptop",
        "tutup jendela di laptop",
        "keluar dari akun di laptop",
        "matikan bluetooth di komputer",
    ] {
        assert!(
            !langkah(bukan).iter().any(|l| l == "matikan laptop"),
            "{bukan} bukan shutdown: {:?}",
            langkah(bukan)
        );
    }
    assert_eq!(langkah("matikan laptop"), vec!["matikan laptop"]);
    assert_eq!(langkah("tolong matikan komputer"), vec!["matikan laptop"]);
}

#[test]
fn butir4_rahasia_tertahan_distilasi_dan_toko_belajar() {
    let rahasia = [
        "buka https://admin:kuncirahasia@bank.com",
        "ketik 4111-1111-1111-1111",
        "catat rahasia saya abcdef",
        "passphrase dompet saya abcdef",
        "passcode pintu 123456",
        "pwd akun saya abcdef",
        "cookie sesi abcdef123456",
        "mnemonic dompet kata satu dua tiga",
        "seed phrase dompet saya abcdef",
    ];
    for teks in rahasia {
        assert!(semar::learn::contains_secret(teks), "learn: {teks}");
        assert!(semar::semantic::contains_secret(teks), "semantic: {teks}");
        assert!(
            generalisasi(teks, &["buka chrome".to_string()], &apps()).is_none(),
            "distilasi tujuan: {teks}"
        );
        assert!(
            generalisasi("siapkan kerja", &[teks.to_string()], &apps()).is_none(),
            "distilasi langkah: {teks}"
        );
    }
}

#[test]
fn butir5_tulis_draf_bukan_ketik() {
    for kalimat in ["tuliskan surat izin sakit", "tuliskan pantun tentang kopi"] {
        let hasil = t(kalimat).expect("draf lokal");
        assert!(
            hasil.langkah.is_empty(),
            "{kalimat} harus draf, bukan ketik: {:?}",
            hasil.langkah
        );
        assert!(hasil.jawaban.is_some(), "{kalimat} tanpa draf");
    }
    assert_eq!(langkah("ketik halo"), vec!["ketik halo"]);
}

#[test]
fn butir6_isi_slot_tanpa_tebakan_nilai_lama() {
    let contoh_app = ContohDistilasi {
        kunci: "siapkan {app}".to_string(),
        nama_skill: "siapkan {app}".to_string(),
        langkah: vec!["buka {app}".to_string()],
        app_asal: Some("chrome".to_string()),
        angka_asal: None,
    };
    assert!(isi_slot(&contoh_app, "siapkan rapat", &apps()).is_none());
    assert_eq!(
        isi_slot(&contoh_app, "siapkan firefox", &apps()),
        Some(vec!["buka firefox".to_string()])
    );
    let contoh_angka = ContohDistilasi {
        kunci: "atur suara ke {angka}".to_string(),
        nama_skill: "atur suara ke {angka}".to_string(),
        langkah: vec!["atur volume ke {angka} persen".to_string()],
        app_asal: None,
        angka_asal: Some("50".to_string()),
    };
    assert!(isi_slot(&contoh_angka, "atur suara ke sedang", &apps()).is_none());
}

#[test]
fn butir7_majemuk_negasi_sasaran_sendiri() {
    let hasil = t("buka chrome lalu jangan tutup firefox").expect("majemuk lokal");
    assert_eq!(hasil.langkah, vec!["buka chrome"]);
    let catatan = hasil.jawaban.unwrap_or_default();
    assert!(
        catatan.to_ascii_lowercase().contains("firefox"),
        "negasi harus mengenai firefox: {catatan}"
    );
}

#[test]
fn butir8_diskon_harga_kecil() {
    let hasil = t("harga 20 dolar diskon 25 persen bayar berapa").expect("hitung lokal");
    assert!(hasil.langkah.is_empty());
    let jawaban = hasil.jawaban.unwrap_or_default();
    assert!(jawaban.contains("15"), "bayar harus 15: {jawaban}");
}
