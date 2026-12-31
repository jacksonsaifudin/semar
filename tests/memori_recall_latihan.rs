//! Regresi recall satu ingatan: fakta yang ditulis lewat
//! "ingat <kunci> adalah <nilai>" wajib bisa dipanggil lagi
//! satu-satu dengan redaksi tanya yang beragam ("apa ...ku",
//! "ingat ... adalah apa", "sebutkan ...", dan kerabatnya),
//! dijawab persis dari memori, tanpa halusinasi slot aplikasi.
//! Ubah, lupakan, dan lihat semua tetap bekerja sesudahnya.

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};

use semar::engine::{Engine, Launcher};
use semar::memory::{parse_memory_command, MemoryAction};
use semar::sandbox::Sandbox;

static COUNTER: AtomicU64 = AtomicU64::new(0);

fn temp_dir(label: &str) -> PathBuf {
    let n = COUNTER.fetch_add(1, Ordering::Relaxed);
    let dir = std::env::temp_dir().join(format!(
        "semar-memori-recall-{label}-{}-{n}",
        std::process::id()
    ));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    dir
}

struct Diam;
impl Launcher for Diam {
    fn launch_app(&self, _path: &Path, _args: &[String]) -> Result<(), String> {
        Ok(())
    }
    fn open_url(&self, _url: &str) -> Result<(), String> {
        Ok(())
    }
}

fn engine_in(dir: &Path) -> Engine {
    Engine::new(Sandbox::open(dir).unwrap(), BTreeMap::new(), Box::new(Diam)).unwrap()
}

/// Sepuluh fakta: (perintah tulis, pertanyaan panggil, nilai persis).
const FAKTA: &[(&str, &str, &str)] = &[
    (
        "ingat warna favorit adalah biru langit",
        "apa warna favoritku?",
        "biru langit",
    ),
    (
        "ingat nama kucing adalah Mochi",
        "sebutkan nama kucing saya",
        "Mochi",
    ),
    (
        "ingat kota tinggal adalah Semarang",
        "ingat kota tinggal adalah apa?",
        "Semarang",
    ),
    (
        "ingat makanan kesukaan adalah soto ayam",
        "kamu ingat makanan kesukaanku?",
        "soto ayam",
    ),
    (
        "ingat minuman favorit adalah es teh melati",
        "apa yang kamu ingat tentang minuman favoritku?",
        "es teh melati",
    ),
    (
        "ingat nomor sepatu adalah 42",
        "berapa nomor sepatuku?",
        "42",
    ),
    (
        "ingat ulang tahun adalah 12 Maret",
        "kapan ulang tahunku?",
        "12 Maret",
    ),
    (
        "ingat alamat kantor adalah Jalan Pandanaran 12",
        "di mana alamat kantorku?",
        "Jalan Pandanaran 12",
    ),
    (
        "ingat hobi utama adalah fotografi analog",
        "tolong sebutkan hobi utamaku dong",
        "fotografi analog",
    ),
    (
        "ingat nama anjing adalah Bimo",
        "nama anjingku apa ya?",
        "Bimo",
    ),
];

#[test]
fn tulis_10_fakta_lalu_panggil_satu_satu_10_dari_10() {
    let dir = temp_dir("sepuluh");
    let engine = engine_in(&dir);
    for (tulis, _, _) in FAKTA {
        let out = engine.handle_command(tulis);
        assert!(!out.failed, "tulis {tulis:?}: {}", out.message);
    }
    let mut lulus = 0;
    for (_, tanya, nilai) in FAKTA {
        let out = engine.handle_command(tanya);
        assert!(
            out.message.contains(nilai),
            "panggil {tanya:?} wajib memuat nilai persis {nilai:?}: {}",
            out.message
        );
        assert!(
            !out.message.to_ascii_lowercase().contains("slotapp"),
            "panggil {tanya:?} halusinasi slot aplikasi: {}",
            out.message
        );
        // Satu ingatan yang ditanya, satu nilai yang dijawab:
        // nilai fakta lain tidak ikut bocor ke jawaban.
        for (_, _, nilai_lain) in FAKTA {
            if nilai_lain != nilai {
                assert!(
                    !out.message.contains(nilai_lain),
                    "panggil {tanya:?} ikut menyebut {nilai_lain:?}: {}",
                    out.message
                );
            }
        }
        lulus += 1;
    }
    assert_eq!(lulus, 10);
    std::fs::remove_dir_all(dir).ok();
}

#[test]
fn redaksi_panggil_lain_tetap_dari_memori_persis() {
    let dir = temp_dir("redaksi");
    let engine = engine_in(&dir);
    for (tulis, _, _) in FAKTA {
        engine.handle_command(tulis);
    }
    for (tanya, nilai) in [
        ("siapa nama kucingku?", "Mochi"),
        ("ingat warna favoritku adalah apa?", "biru langit"),
        ("kamu ingat warna favorit adalah apa?", "biru langit"),
        ("sebutkan kota tinggal saya", "Semarang"),
        ("apa hobi utama saya?", "fotografi analog"),
        ("kamu ingat apa nama anjingku?", "Bimo"),
        ("warna favorit saya apa?", "biru langit"),
        ("lihat memori warna favoritku", "biru langit"),
        ("recall nama kucingku", "Mochi"),
        ("apa makanan kesukaan saya?", "soto ayam"),
        ("sebutkan minuman favoritku", "es teh melati"),
        ("dimana alamat kantor saya?", "Jalan Pandanaran 12"),
        // Tanpa penanda milik pun dijawab dari memori, karena
        // entri persisnya memang tersimpan.
        ("sebutkan warna favorit", "biru langit"),
        ("apa warna favorit?", "biru langit"),
        ("warna favorit apa?", "biru langit"),
        ("gimana hobi utamaku?", "fotografi analog"),
    ] {
        let out = engine.handle_command(tanya);
        assert!(
            out.message.contains(nilai),
            "{tanya:?} wajib memuat {nilai:?}: {}",
            out.message
        );
        assert!(
            !out.message.to_ascii_lowercase().contains("slotapp"),
            "{tanya:?} halusinasi slot aplikasi: {}",
            out.message
        );
    }
    std::fs::remove_dir_all(dir).ok();
}

#[test]
fn ubah_lupakan_dan_lihat_semua_sesudah_recall() {
    let dir = temp_dir("ubah-lupakan");
    let engine = engine_in(&dir);
    for (tulis, _, _) in FAKTA {
        engine.handle_command(tulis);
    }
    // Ubah: nilai baru yang dipanggil, nilai lama tidak lagi.
    let out = engine.handle_command("ubah memori warna favorit menjadi hijau tosca");
    assert!(!out.failed, "ubah: {}", out.message);
    let out = engine.handle_command("apa warna favoritku?");
    assert!(out.message.contains("hijau tosca"), "{}", out.message);
    assert!(!out.message.contains("biru langit"), "{}", out.message);

    // Lupakan: sesudah dilupakan, panggil lagi jujur belum ada
    // dan nilai lama tidak dikarang kembali.
    let out = engine.handle_command("lupakan nama kucing");
    assert!(!out.failed, "lupakan: {}", out.message);
    let out = engine.handle_command("sebutkan nama kucing saya");
    assert!(
        out.message.contains("belum ada"),
        "sesudah lupakan wajib jujur belum ada: {}",
        out.message
    );
    assert!(!out.message.contains("Mochi"), "{}", out.message);

    // Lihat semua: sisa entri tampil, yang dilupakan tidak.
    for perintah in [
        "lihat memori",
        "lihat semua memori",
        "sebutkan semua memori",
    ] {
        let out = engine.handle_command(perintah);
        assert!(
            out.message.contains("hijau tosca") && out.message.contains("Semarang"),
            "{perintah:?}: {}",
            out.message
        );
        assert!(
            !out.message.contains("Mochi"),
            "{perintah:?} masih menampilkan yang dilupakan: {}",
            out.message
        );
    }
    std::fs::remove_dir_all(dir).ok();
}

#[test]
fn belum_tersimpan_jujur_tanpa_halusinasi_slot() {
    let dir = temp_dir("belum-ada");
    let engine = engine_in(&dir);
    engine.handle_command("ingat warna favorit adalah biru langit");
    let out = engine.handle_command("apa warna sepatuku?");
    assert!(
        out.message.contains("belum ada"),
        "wajib jujur belum ada: {}",
        out.message
    );
    assert!(
        !out.message.to_ascii_lowercase().contains("slotapp"),
        "halusinasi slot aplikasi: {}",
        out.message
    );
    assert!(
        !out.message.contains("biru langit"),
        "nilai kunci lain tidak boleh dipaksakan: {}",
        out.message
    );
    // Kunci rahasia tidak pernah tersimpan dan tidak dikarang:
    // ditolak jujur lokal, bukan diteruskan ke planner.
    let out = engine.handle_command("apa kata sandiku?");
    assert!(
        out.message.contains("bukan tempat sandi"),
        "wajib jujur bukan tempat sandi: {}",
        out.message
    );
    assert!(
        !out.message.to_ascii_lowercase().contains("slotapp"),
        "halusinasi slot aplikasi: {}",
        out.message
    );
    std::fs::remove_dir_all(dir).ok();
}

#[test]
fn kunci_persis_menang_dan_bentuk_milik_ambigu_tidak_ditebak() {
    let dir = temp_dir("ambigu");
    let engine = engine_in(&dir);
    engine.handle_command("ingat warna favorit adalah biru");
    engine.handle_command("ingat warna favoritku adalah merah");
    // Bentuk persis yang ditanya adalah entitasnya.
    let out = engine.handle_command("apa warna favoritku?");
    assert!(out.message.contains("merah"), "{}", out.message);
    assert!(!out.message.contains("biru"), "{}", out.message);
    // Bentuk milik lain cocok ke dua entri berbeda: sebutkan
    // ambigunya, jangan pilih satu diam-diam.
    let out = engine.handle_command("apa warna favorit saya?");
    assert!(
        out.message.to_ascii_lowercase().contains("ambigu"),
        "wajib menyebut ambigu: {}",
        out.message
    );
    assert!(
        !out.message.contains("= biru") && !out.message.contains("= merah"),
        "tidak boleh memilih satu nilai diam-diam: {}",
        out.message
    );
    // Lupakan bentuk ambigu juga tidak menghapus salah satu.
    let out = engine.handle_command("lupakan warna favorit saya");
    assert!(
        out.message.to_ascii_lowercase().contains("ambigu"),
        "lupakan ambigu wajib disebut: {}",
        out.message
    );
    let out = engine.handle_command("apa warna favoritku?");
    assert!(out.message.contains("merah"), "{}", out.message);
    std::fs::remove_dir_all(dir).ok();
}

#[test]
fn ubah_dan_lupakan_bentuk_milik_menyelesaikan_entri_yang_sama() {
    let dir = temp_dir("ubah-milik");
    let engine = engine_in(&dir);
    engine.handle_command("ingat hobi utama adalah fotografi analog");
    engine.handle_command("ingat nama anjing adalah Bimo");
    let out = engine.handle_command("ubah memori hobi utamaku menjadi melukis");
    assert!(!out.failed, "ubah bentuk milik: {}", out.message);
    let out = engine.handle_command("apa hobi utama saya?");
    assert!(out.message.contains("melukis"), "{}", out.message);
    assert!(!out.message.contains("fotografi"), "{}", out.message);
    let out = engine.handle_command("lupakan nama anjingku");
    assert!(!out.failed, "lupakan bentuk milik: {}", out.message);
    let out = engine.handle_command("sebutkan nama anjing saya");
    assert!(out.message.contains("belum ada"), "{}", out.message);
    assert!(!out.message.contains("Bimo"), "{}", out.message);
    std::fs::remove_dir_all(dir).ok();
}

#[test]
fn pertanyaan_umum_tidak_dibajak_recall_memori() {
    for soal in [
        "apa itu fotosintesis",
        "apa kabar",
        "sebutkan huruf pertama kata kucing",
        "berapa 2 tambah 3",
        "apa manfaat olahraga",
        "siapa presiden pertama indonesia",
    ] {
        assert!(
            !matches!(
                parse_memory_command(soal),
                Some(Ok(MemoryAction::Recall { .. }))
            ),
            "{soal:?} bukan recall memori: {:?}",
            parse_memory_command(soal)
        );
    }
    // Bentuk tulis tetap tulis, bukan recall.
    assert!(matches!(
        parse_memory_command("ingat warna favorit adalah biru"),
        Some(Ok(MemoryAction::Remember { .. }))
    ));
}
