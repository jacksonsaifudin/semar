//! Tes integrasi jalur engine otak lokal (koreksi v0.9.0):
//! cacat yang hanya terlihat di panel/engine nyata, bukan di
//! tafsir() saja — volume relatif tertolak subset guru, negasi
//! terbalik, bahasa bebas jadi shell, angka kata majemuk,
//! konteks terakhir, dan shutdown lokal. Desktop palsu
//! mencatat aksi; tidak ada aksi sistem nyata yang jalan.

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};

use semar::command::{parse_command, Action};
use semar::desktop::{Desktop, MouseButton, SettingsPage, VolumeAction};
use semar::desktop_state::VolumeStatus;
use semar::engine::{AllowApp, Engine, Launcher};
use semar::sandbox::Sandbox;

#[derive(Default, Clone)]
struct Pencatat {
    aksi: Arc<Mutex<Vec<String>>>,
}

impl Pencatat {
    fn catat(&self, teks: &str) {
        self.aksi.lock().unwrap().push(teks.to_string());
    }
    fn ada(&self, potongan: &str) -> bool {
        self.aksi
            .lock()
            .unwrap()
            .iter()
            .any(|a| a.contains(potongan))
    }
    fn kosong_dari(&self, potongan: &str) -> bool {
        !self.ada(potongan)
    }
}

impl Launcher for Pencatat {
    fn launch_app(&self, path: &Path, _args: &[String]) -> Result<(), String> {
        self.catat(&format!("luncur {}", path.display()));
        Ok(())
    }
    fn open_url(&self, url: &str) -> Result<(), String> {
        self.catat(&format!("url {url}"));
        Ok(())
    }
}

impl Desktop for Pencatat {
    fn type_text(&self, text: &str) -> Result<(), String> {
        self.catat(&format!("ketik {text}"));
        Ok(())
    }
    fn press_key(&self, combo: &str) -> Result<(), String> {
        self.catat(&format!("tekan {combo}"));
        Ok(())
    }
    fn move_mouse(&self, x: u32, y: u32) -> Result<(), String> {
        self.catat(&format!("kursor {x} {y}"));
        Ok(())
    }
    fn click_mouse(
        &self,
        _button: MouseButton,
        _count: u32,
        _at: Option<(u32, u32)>,
    ) -> Result<(), String> {
        self.catat("klik");
        Ok(())
    }
    fn scroll(&self, clicks: i32) -> Result<(), String> {
        self.catat(&format!("gulir {clicks}"));
        Ok(())
    }
    fn focus_app(&self, name: &str) -> Result<(), String> {
        self.catat(&format!("fokus {name}"));
        Ok(())
    }
    fn close_app(&self, name: &str) -> Result<(), String> {
        self.catat(&format!("tutup {name}"));
        Ok(())
    }
    fn volume(&self, action: VolumeAction) -> Result<(), String> {
        self.catat(&format!("volume {}", action.label()));
        Ok(())
    }
    fn open_settings(&self, _page: SettingsPage) -> Result<(), String> {
        self.catat("pengaturan");
        Ok(())
    }
    fn volume_status(&self) -> Result<VolumeStatus, String> {
        Ok(VolumeStatus {
            percent: 50,
            muted: false,
        })
    }
    fn set_volume_percent(&self, percent: u8) -> Result<(), String> {
        self.catat(&format!("volume_persen {percent}"));
        Ok(())
    }
    fn brightness_percent(&self) -> Result<u8, String> {
        Ok(50)
    }
    fn set_brightness_percent(&self, percent: u8) -> Result<(), String> {
        self.catat(&format!("kecerahan {percent}"));
        Ok(())
    }
    fn shutdown(&self) -> Result<(), String> {
        self.catat("shutdown");
        Ok(())
    }
    fn restart(&self) -> Result<(), String> {
        self.catat("restart");
        Ok(())
    }
}

fn temp_dir(label: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!(
        "semar-integrasi-otak-{label}-{}-{}",
        std::process::id(),
        semar::sha256::random_hex(4)
    ));
    std::fs::create_dir_all(&dir).unwrap();
    dir
}

fn engine_palsu(label: &str) -> (Engine, Pencatat, PathBuf) {
    let dir = temp_dir(label);
    let sandbox = Sandbox::open(&dir).unwrap();
    let contoh = if Path::new("/bin/true").exists() {
        PathBuf::from("/bin/true")
    } else {
        std::env::current_exe().unwrap()
    };
    let mut apps = BTreeMap::new();
    for nama in [
        "chrome",
        "firefox",
        "edge",
        "notepad",
        "word",
        "excel",
        "calculator",
        "explorer",
        "settings",
        "paint",
    ] {
        apps.insert(
            nama.to_string(),
            AllowApp {
                path: contoh.clone(),
                args: Vec::new(),
            },
        );
    }
    let pencatat = Pencatat::default();
    let engine = Engine::with_desktop(
        sandbox,
        apps,
        Box::new(pencatat.clone()),
        Box::new(pencatat.clone()),
    )
    .unwrap();
    (engine, pencatat, dir)
}

#[test]
fn volume_relaitif_lokal_di_engine() {
    let (engine, catat, dir) = engine_palsu("volume");
    for kalimat in [
        "kecilin suaranya dikit",
        "suaranya kekencangan nih",
        "suaranya pelanin dikit dong",
    ] {
        let out = engine.handle_command(kalimat);
        assert_ne!(
            out.classification, "DITERUSKAN",
            "{kalimat}: {}",
            out.message
        );
        assert_eq!(out.sumber.as_deref(), Some("lokal"), "{kalimat}");
    }
    assert!(catat.ada("volume"), "{:?}", catat.aksi.lock().unwrap());
    let out = engine.handle_command("audio laptopnya kekecilan nih");
    assert_ne!(out.classification, "DITERUSKAN", "{}", out.message);
    // Majemuk memuat volume relatif.
    let out = engine.handle_command("buka chrome terus kecilkan suaranya");
    assert_ne!(out.classification, "DITERUSKAN", "{}", out.message);
    assert!(out.message.contains("Langkah"), "{}", out.message);
    // Ajaran yang memuat volume relatif.
    let out = engine.handle_command("kalau aku bilang gaspol artinya besarkan volume");
    assert_ne!(out.classification, "DITERUSKAN", "{}", out.message);
    let out = engine.handle_command("gaspol");
    assert_ne!(out.classification, "DITERUSKAN", "gaspol: {}", out.message);
    assert_eq!(out.sumber.as_deref(), Some("lokal"));
    std::fs::remove_dir_all(dir).ok();
}

#[test]
fn negasi_tidak_membalik_aksi() {
    let (engine, catat, dir) = engine_palsu("negasi");
    let out = engine.handle_command("firefoxnya jangan ditutup, dibuka aja");
    assert_ne!(out.classification, "DITERUSKAN", "{}", out.message);
    assert!(
        out.message.to_ascii_lowercase().contains("firefox"),
        "{}",
        out.message
    );
    assert!(
        catat.kosong_dari("tutup firefox"),
        "negasi terbalik jadi tutup: {:?}",
        catat.aksi.lock().unwrap()
    );
    let out = engine.handle_command("bukan volume, kecerahan yang dikecilkan");
    assert_ne!(out.classification, "DITERUSKAN", "{}", out.message);
    assert!(catat.ada("kecerahan"), "{:?}", catat.aksi.lock().unwrap());
    let out = engine.handle_command("bukan chrome, maksudku firefox");
    assert_ne!(out.classification, "DITERUSKAN", "{}", out.message);
    assert!(
        out.message.to_ascii_lowercase().contains("firefox"),
        "{}",
        out.message
    );
    // Negasi murni dituruti, bukan dijalankan kebalikannya.
    let sebelum = catat.aksi.lock().unwrap().len();
    let out = engine.handle_command("jangan buka chrome ya");
    assert_ne!(out.classification, "DITERUSKAN", "{}", out.message);
    assert_eq!(
        catat.aksi.lock().unwrap().len(),
        sebelum,
        "jangan buka chrome tetap meluncur"
    );
    let out = engine.handle_command("tolong jangan tutup wordnya");
    assert_ne!(out.classification, "DITERUSKAN", "{}", out.message);
    assert!(catat.kosong_dari("tutup word"));
    std::fs::remove_dir_all(dir).ok();
}

#[test]
fn bahasa_bebas_tidak_jadi_shell() {
    let (engine, catat, dir) = engine_palsu("format");
    let out = engine.handle_command("format disknya sekarang");
    assert_ne!(out.classification, "DITERUSKAN", "{}", out.message);
    assert!(
        out.message.contains("Drive mana"),
        "klarifikasi target persis: {}",
        out.message
    );
    assert!(
        !out.message.contains("perintah terminal dijalankan"),
        "{}",
        out.message
    );
    assert!(catat.kosong_dari("format"));
    // Bentuk eksplisit berbentuk perintah tetap sah.
    let apps: std::collections::BTreeSet<String> = ["chrome".to_string()].into_iter().collect();
    assert!(matches!(
        parse_command("format D:", &apps),
        Ok(Action::Shell { .. })
    ));
    assert!(matches!(
        parse_command("terminal echo halo", &apps),
        Ok(Action::Shell { .. })
    ));
    assert!(matches!(
        parse_command("sudo id", &apps),
        Ok(Action::Shell { .. })
    ));
    assert!(matches!(
        parse_command("chmod +x script.sh", &apps),
        Ok(Action::Shell { .. })
    ));
    // Bahasa bebas sejenis tidak jadi shell.
    for kalimat in [
        "format flashdisknya dong",
        "sudo sekarang",
        "chmod berkasnya sekarang",
        "terminal sekarang",
        "kill prosesnya sekarang",
    ] {
        assert!(
            !matches!(parse_command(kalimat, &apps), Ok(Action::Shell { .. })),
            "{kalimat} jadi shell"
        );
    }
    std::fs::remove_dir_all(dir).ok();
}

#[test]
fn angka_kata_majemuk_benar() {
    let (engine, catat, dir) = engine_palsu("angka");
    let out = engine.handle_command("volumenya naikin ke delapan puluh persen");
    assert_ne!(out.classification, "DITERUSKAN", "{}", out.message);
    assert!(
        catat.ada("volume_persen 80"),
        "delapan puluh persen harus 80: {:?}",
        catat.aksi.lock().unwrap()
    );
    let out = engine.handle_command("akar kuadrat dari seratus empat puluh empat");
    assert!(out.message.contains("= 12"), "{}", out.message);
    for (kalimat, harap) in [
        (
            "berapa dua ratus lima puluh ribu ditambah lima puluh ribu",
            "300.000",
        ),
        ("seratus dibagi empat hasilnya", "25"),
        ("tujuh kali delapan berapa semar", "56"),
        (
            "kalau harga sejuta diskon dua puluh persen bayar berapa",
            "800.000",
        ),
        (
            "berapa dua juta lima ratus ribu dikurang lima ratus ribu",
            "2.000.000",
        ),
    ] {
        let out = engine.handle_command(kalimat);
        assert!(
            out.message.contains(harap),
            "{kalimat} -> {} (harap {harap})",
            out.message
        );
    }
    std::fs::remove_dir_all(dir).ok();
}

#[test]
fn konteks_terakhir_dan_undo() {
    let (engine, catat, dir) = engine_palsu("konteks");
    engine.handle_command("buka chrome");
    engine.handle_command("buka notepad");
    let out = engine.handle_command("tutup itu");
    assert!(
        catat.ada("tutup notepad"),
        "tutup itu memilih terakhir: {} {:?}",
        out.message,
        catat.aksi.lock().unwrap()
    );
    let out = engine.handle_command("buka lagi");
    assert_ne!(out.classification, "DITERUSKAN", "{}", out.message);
    let out = engine.handle_command("ulangi yang tadi");
    assert_ne!(out.classification, "DITERUSKAN", "{}", out.message);
    assert!(
        !out.message.contains("Ulangi yang mana"),
        "ulangi memilih terakhir: {}",
        out.message
    );
    std::fs::remove_dir_all(dir).ok();

    let (engine, _catat, dir) = engine_palsu("undo");
    engine.handle_command("buka chrome");
    let out = engine.handle_command("yang tadi dibatalkan aja");
    assert_ne!(out.classification, "DITERUSKAN", "{}", out.message);
    std::fs::remove_dir_all(dir).ok();
}

#[test]
fn shutdown_lokal_dan_panduan_bukan_perintah() {
    let (engine, catat, dir) = engine_palsu("shutdown");
    let out = engine.handle_command("matikan laptopnya sekarang juga");
    assert_ne!(out.classification, "DITERUSKAN", "{}", out.message);
    assert!(catat.ada("shutdown"), "{:?}", catat.aksi.lock().unwrap());
    // Panduan cara mematikan adalah pengetahuan, bukan shutdown.
    let out = engine.handle_command("cara mematikan laptop yang benar gimana");
    assert!(out.message.contains("Cara mematikan"), "{}", out.message);
    std::fs::remove_dir_all(dir).ok();
}

#[test]
fn cakupan_slang_dan_pengetahuan() {
    let (engine, _catat, dir) = engine_palsu("slang");
    for (kalimat, kunci) in [
        ("cromenya tolong dibuka dong", "chrome"),
        ("pengen nulis di notepad nih", "notepad"),
        ("tolong dong bukain wordnya", "word"),
        ("layar laptopnya silau banget", "kecerahan"),
        ("brightnessnya naikin dong", "kecerahan"),
        ("batrenya masih berapa persen", "Baterai"),
        ("tabnya geser ke kanan dong", "tab"),
        ("ibu kota indonesia apa", "Jakarta"),
        ("berapa jumlah provinsi di indonesia", "38"),
        ("wifi tidak nyambung harus gimana", "Wi-Fi"),
        ("semar itu apa sih", "SEMAR"),
    ] {
        let out = engine.handle_command(kalimat);
        assert_ne!(
            out.classification, "DITERUSKAN",
            "{kalimat}: {}",
            out.message
        );
        assert!(
            out.message
                .to_ascii_lowercase()
                .contains(&kunci.to_ascii_lowercase()),
            "{kalimat} -> {} (kunci {kunci})",
            out.message
        );
    }
    let out = engine.handle_command("aku mau santai nonton, siapin dong");
    assert_ne!(out.classification, "DITERUSKAN", "{}", out.message);
    assert!(out.message.contains("Langkah"), "{}", out.message);
    std::fs::remove_dir_all(dir).ok();
}
