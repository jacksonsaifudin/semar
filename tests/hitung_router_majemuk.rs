//! Regresi router soal hitung yang bentuknya mirip perintah
//! majemuk: "N hari kemudian" sesudah hari bernama adalah arah
//! maju (bukan "N hari lalu"), daftar desimal bertitik koma dan
//! aljabar "a=... dan b=..." dijawab lokal walau mode privasi
//! nyala, dan jumlah daftar angka bernilai berulang tidak
//! menjadikan angka berikutnya sebagai satuan.

use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};

use semar::engine::{AllowApp, Engine, Launcher};
use semar::hitung::jawab_hitung;
use semar::otak_lokal::{tafsir, BelajarView};
use semar::sandbox::Sandbox;

#[derive(Clone, Default)]
struct RecordingLauncher {
    calls: Arc<Mutex<Vec<String>>>,
}

impl Launcher for RecordingLauncher {
    fn launch_app(&self, path: &Path, _args: &[String]) -> Result<(), String> {
        self.calls
            .lock()
            .unwrap()
            .push(format!("app {}", path.display()));
        Ok(())
    }
    fn open_url(&self, url: &str) -> Result<(), String> {
        self.calls.lock().unwrap().push(format!("url {url}"));
        Ok(())
    }
}

fn engine_privasi(label: &str) -> (Engine, PathBuf, RecordingLauncher) {
    let dir = std::env::temp_dir().join(format!(
        "semar-router-majemuk-{label}-{}-{}",
        std::process::id(),
        semar::sha256::random_hex(6)
    ));
    std::fs::create_dir_all(&dir).unwrap();
    let launcher = RecordingLauncher::default();
    let mut apps = BTreeMap::new();
    for nama in ["chrome", "firefox"] {
        apps.insert(
            nama.to_string(),
            AllowApp {
                path: PathBuf::from("/bin/true"),
                args: Vec::new(),
            },
        );
    }
    let engine = Engine::new(
        Sandbox::open(&dir).unwrap(),
        apps,
        Box::new(launcher.clone()),
    )
    .unwrap();
    let on = engine.handle_command("mode privasi nyala");
    assert_eq!(on.classification, "SEPELE", "{}", on.message);
    (engine, dir, launcher)
}

fn jawaban_hitung(teks: &str) -> (f64, String) {
    let hasil = jawab_hitung(teks).unwrap_or_else(|| panic!("tidak terjawab lokal: {teks}"));
    (hasil.nilai, hasil.jawaban)
}

#[test]
fn hari_kemudian_sesudah_hari_bernama_selalu_maju() {
    const HARI: [&str; 7] = [
        "Senin", "Selasa", "Rabu", "Kamis", "Jumat", "Sabtu", "Minggu",
    ];
    for (i, awal) in HARI.iter().enumerate() {
        for n in [1i64, 3, 6, 7, 10, 17, 100] {
            let tujuan = HARI[(i as i64 + n).rem_euclid(7) as usize];
            let soal = format!("jika hari ini hari {awal}, {n} hari kemudian hari apa");
            let (_, jawaban) = jawaban_hitung(&soal);
            assert!(
                jawaban.contains(&format!("sesudah hari {awal} adalah hari {tujuan}")),
                "{soal} -> {jawaban}"
            );
        }
    }
    // Arah mundur yang disebut terang tetap mundur.
    let (_, jawaban) = jawaban_hitung("10 hari sebelum hari Selasa hari apa");
    assert!(
        jawaban.contains("sebelum hari Selasa adalah hari Sabtu"),
        "{jawaban}"
    );
    let (_, jawaban) =
        jawaban_hitung("jika 5 Januari 2027 hari Selasa, 10 hari sebelumnya hari apa");
    assert!(
        jawaban.contains("sebelum hari Selasa adalah hari Sabtu"),
        "{jawaban}"
    );
}

#[test]
fn soal_majemuk_dan_titik_koma_dijawab_lokal_saat_privasi() {
    let (engine, dir, _launcher) = engine_privasi("soal");
    for (soal, diharapkan) in [
        (
            "Jika 5 Januari 2027 hari Selasa, 10 hari kemudian hari apa",
            "10 hari sesudah hari Selasa adalah hari Jumat, Bos.",
        ),
        (
            "Urutkan desimal 2,5; 2,05; 2,55; 2,15",
            "Urutan naiknya: 2,05, 2,15, 2,5, 2,55, Bos.",
        ),
        ("Jika a=7 dan b=4 berapa 3a-2b", "Nilainya 13, Bos."),
        ("Jika a=7; b=4 berapa 3a-2b", "Nilainya 13, Bos."),
        ("jumlah semua bilangan 8, 30, 43, 30, 46 berapa", "157"),
    ] {
        let out = engine.handle_command(soal);
        assert_eq!(out.classification, "SEPELE", "{soal} -> {}", out.message);
        assert!(out.miss.is_none(), "{soal} lari ke guru: {}", out.message);
        assert!(
            out.message.contains(diharapkan),
            "{soal} -> {} (diharapkan memuat {diharapkan})",
            out.message
        );
        assert!(
            !out.message.contains("mode privasi"),
            "{soal} tertahan privasi: {}",
            out.message
        );
    }
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn pola_empat_suku_telanjang_dijawab_lokal_saat_privasi() {
    // "berikutnya/selanjutnya/sebelumnya" bukan penanda
    // milik -nya: deret bangun/huruf/hari empat suku tanpa
    // kata "pola" tidak boleh dibajak recall memori
    // ("Memori '... berikutnya' belum ada") dan wajib
    // terjawab lokal walau mode privasi nyala.
    let (engine, dir, _launcher) = engine_privasi("pola4");
    for (soal, diharapkan) in [
        (
            "segitiga, segiempat, segilima, segienam berikutnya apa",
            "Bangun berikutnya segitujuh",
        ),
        (
            "segitiga, segiempat, segilima, segienam, ... berikutnya apa",
            "Bangun berikutnya segitujuh",
        ),
        ("B, D, F, H berikutnya apa", "Huruf berikutnya J"),
        ("Z, X, U, Q selanjutnya apa", "Huruf berikutnya L"),
        (
            "Senin, Rabu, Jumat, Minggu berikutnya apa",
            "Hari berikutnya Selasa",
        ),
        (
            "Jumat, Minggu, Selasa, Kamis selanjutnya apa",
            "Hari berikutnya Sabtu",
        ),
        (
            "segienam, segitujuh, segidelapan, segisembilan sebelumnya apa",
            "Bangun sebelumnya segilima",
        ),
        ("C, E, G, I sebelumnya apa", "Huruf sebelumnya A"),
        (
            "Rabu, Kamis, Jumat, Sabtu sebelumnya apa",
            "Hari sebelumnya Selasa",
        ),
        (
            "satu, dua, tiga, empat berikutnya apa",
            "Kata berikutnya lima",
        ),
    ] {
        let out = engine.handle_command(soal);
        assert_eq!(out.classification, "SEPELE", "{soal} -> {}", out.message);
        assert!(out.miss.is_none(), "{soal} lari ke guru: {}", out.message);
        assert!(
            out.message.contains(diharapkan),
            "{soal} -> {} (diharapkan memuat {diharapkan})",
            out.message
        );
        assert!(
            !out.message.contains("Memori") && !out.message.contains("mode privasi"),
            "{soal} tertahan: {}",
            out.message
        );
    }
    // Pertanyaan ingatan berpenanda milik sungguhan tetap
    // recall memori, bukan tertelan pola/hitung.
    let out = engine.handle_command("apa warna favoritku");
    assert!(
        out.message.contains("Memori 'warna favoritku' belum ada"),
        "{}",
        out.message
    );
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn urutkan_desimal_dan_aljabar_bentuk_lain() {
    let (_, jawaban) =
        jawaban_hitung("urutkan bilangan desimal 2,5; 2,05; 2,55; 2,15 dari yang terbesar");
    assert!(jawaban.contains("2,55"), "{jawaban}");
    assert!(
        jawaban.find("2,55").unwrap() < jawaban.find("2,05").unwrap(),
        "{jawaban}"
    );
    let (nilai, _) = jawaban_hitung("jika a=3 dan b=5 berapa 2a+3b");
    assert_eq!(nilai, 21.0);
    let (nilai, _) = jawaban_hitung("jika a=3; b=5 berapa 2a+3b");
    assert_eq!(nilai, 21.0);
}

#[test]
fn jumlah_daftar_angka_berulang_tanpa_satuan_palsu() {
    for (soal, diharapkan) in [
        ("jumlah semua bilangan 8, 30, 43, 30, 46 berapa", 157.0),
        ("Jumlah semua bilangan 8, 30, 43, 30, 46", 157.0),
        ("jumlah semua bilangan 8; 30; 43; 30; 46 berapa", 157.0),
        ("berapa jumlah 8 dan 30 dan 43", 81.0),
        ("total semua angka 8, 30, 43 berapa", 81.0),
        ("berapa total seluruh bilangan 8, 30, 43", 81.0),
        ("jumlah semua bilangan 2, 4, 8, 16 berapa", 30.0),
    ] {
        let (nilai, jawaban) = jawaban_hitung(soal);
        assert_eq!(nilai, diharapkan, "{soal} -> {jawaban}");
    }
    // Daftar bersatuan sungguhan tetap menyebut satuannya.
    let (nilai, jawaban) = jawaban_hitung("terjual 10 buah, 20 buah, 30 buah berapa totalnya");
    assert_eq!(nilai, 60.0);
    assert!(jawaban.contains("60 buah"), "{jawaban}");
}

#[test]
fn titik_koma_perintah_tidak_ditafsir_sebagian() {
    let apps: BTreeSet<String> = ["chrome", "firefox"]
        .iter()
        .map(|s| s.to_string())
        .collect();
    let kosong = BelajarView::default();
    for teks in [
        "urutkan 3; 1; 2 lalu buka chrome",
        "catat susu; telur; roti",
        "ketik 2,5; 2,05",
        "jalankan perintah ini; rm berkas",
        "berapa 2 tambah 3; hapus berkas penting",
    ] {
        assert!(
            tafsir(teks, &apps, &kosong).is_none(),
            "perintah bertitik koma tertelan hitung: {teks}"
        );
    }
}

#[test]
fn perintah_majemuk_nyata_tetap_jalan_saat_privasi() {
    let (engine, dir, launcher) = engine_privasi("perintah");
    let out = engine.handle_command("buka chrome kemudian buka firefox");
    assert_eq!(out.classification, "SEPELE", "{}", out.message);
    assert!(out.miss.is_none(), "{}", out.message);
    assert_eq!(launcher.calls.lock().unwrap().len(), 2, "{}", out.message);
    let _ = std::fs::remove_dir_all(&dir);
}
