//! Pemeriksaan perintah: ketik Chrome tidak bocor
//! saat fokus tak terverifikasi/bukan proses Chrome, alarm
//! Indonesia, peringkat tab CDP, Mode Privasi untuk URL/
//! navigasi, redaksi OCR layar, dan kupas "di chrome".

use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};

use semar::cdp::{choose_active_tab_ws_url, parse_target_list};
use semar::desktop::{Desktop, MouseButton, SettingsPage, VolumeAction};
use semar::desktop_state::WindowSnapshot;
use semar::engine::{
    format_hasil_ocr_layar, skor_proses_chrome, url_boleh_mode_privasi, AllowApp, Engine, Launcher,
};
use semar::pola::tafsir_pola;
use semar::sandbox::Sandbox;

// ------------------------------------------------------------
// Pola: alarm + ketik Chrome
// ------------------------------------------------------------

fn langkah(teks: &str) -> Vec<String> {
    tafsir_pola(teks, &BTreeSet::new())
        .unwrap_or_else(|| panic!("tidak tertafsir: {teks}"))
        .langkah
}

#[test]
fn alarm_malam_sore_siang_persis() {
    for (teks, jam) in [
        ("pasang alarm jam 12 malam", "00"),
        ("pasang alarm jam 6 malam", "18"),
        ("pasang alarm jam 11 malam", "23"),
        ("pasang alarm jam 5 malam", "05"),
        ("pasang alarm jam 1 malam", "01"),
        ("pasang alarm jam 1 sore", "13"),
        ("pasang alarm jam 11 sore", "23"),
        ("pasang alarm jam 12 sore", "12"),
        ("pasang alarm jam 1 siang", "13"),
        ("pasang alarm jam 4 siang", "16"),
        ("pasang alarm jam 5 siang", "05"),
        ("pasang alarm jam 9 siang", "09"),
        ("pasang alarm jam 10 siang", "10"),
        ("pasang alarm jam 12 siang", "12"),
    ] {
        assert_eq!(
            langkah(teks),
            vec![format!("alarm jam {jam}.00 alarm")],
            "{teks}"
        );
    }
}

#[test]
fn alarm_setengah_sore_siang_malam() {
    assert_eq!(
        langkah("pasang alarm setengah 1 sore"),
        vec!["alarm jam 12.30 alarm"]
    );
    assert_eq!(
        langkah("pasang alarm setengah 1 siang"),
        vec!["alarm jam 12.30 alarm"]
    );
    assert_eq!(
        langkah("pasang alarm setengah 1 malam"),
        vec!["alarm jam 00.30 alarm"]
    );
    assert_eq!(
        langkah("pasang alarm setengah 12 malam"),
        vec!["alarm jam 23.30 alarm"]
    );
}

#[test]
fn ketik_chrome_kupas_di_chrome_awal_akhir() {
    for teks in [
        "ketik halo di Chrome",
        "ketik di chrome halo",
        "ketik di Chrome halo di chrome",
        "ketikkan halo di CHROME",
    ] {
        assert_eq!(langkah(teks), vec!["fokus chrome", "ketik halo"], "{teks}");
    }
    // Isi di tengah dan huruf aslinya dipertahankan.
    assert_eq!(
        langkah("ketik Halo Dunia di chrome"),
        vec!["fokus chrome", "ketik Halo Dunia"]
    );
    // Teks berkutip adalah isi persis, tidak dikupas.
    assert_eq!(
        langkah("ketik \"halo di chrome\" di chrome"),
        vec!["fokus chrome", "ketik halo di chrome"]
    );
}

// ------------------------------------------------------------
// CDP: peringkat tab
// ------------------------------------------------------------

fn target(judul: &str, url: &str, ws_id: &str) -> String {
    format!(
        r#"{{"id":"{ws_id}","type":"page","title":"{judul}","url":"{url}","webSocketDebuggerUrl":"ws://127.0.0.1:9222/devtools/page/{ws_id}"}}"#
    )
}

fn ws(id: &str) -> String {
    format!("ws://127.0.0.1:9222/devtools/page/{id}")
}

#[test]
fn cdp_hud_semar_tidak_pernah_dipilih() {
    let body = format!(
        "[{},{}]",
        target("SEMAR", "http://127.0.0.1:8791/#token=x", "HUD1"),
        target("Artikel", "https://contoh.id/artikel", "WEB1"),
    );
    assert_eq!(choose_active_tab_ws_url(&body).unwrap(), ws("WEB1"));
    let targets = parse_target_list(&body).unwrap();
    assert_eq!(targets.len(), 1, "HUD tidak ikut daftar kendali");

    // HUD satu-satunya tab: galat jujur, bukan mengendalikan HUD.
    let body = format!("[{}]", target("SEMAR", "http://localhost:8791/", "HUD1"));
    let err = choose_active_tab_ws_url(&body).unwrap_err();
    assert!(err.contains("HUD SEMAR"), "{err}");
}

#[test]
fn cdp_loopback_dan_ekstensi_peringkat_terendah() {
    let body = format!(
        "[{},{},{},{}]",
        target("Dev lokal", "http://localhost:5173/", "DEV1"),
        target("Ekstensi", "chrome-extension://abc/popup.html", "EXT1"),
        target("Artikel", "https://contoh.id/", "WEB1"),
        target("Dev lain", "http://127.0.0.1:3000/", "DEV2"),
    );
    assert_eq!(choose_active_tab_ws_url(&body).unwrap(), ws("WEB1"));

    // Loopback saja tetap dipilih daripada gagal (dev lokal sah).
    let body = format!(
        "[{}]",
        target("Dev lokal", "http://127.0.0.1:5173/", "DEV1")
    );
    assert_eq!(choose_active_tab_ws_url(&body).unwrap(), ws("DEV1"));

    // Nama mirip loopback bukan loopback.
    let body = format!(
        "[{},{}]",
        target("Dev lokal", "http://localhost:5173/", "DEV1"),
        target("Mirip", "https://127.0.0.1.evil.example/", "WEB1"),
    );
    assert_eq!(choose_active_tab_ws_url(&body).unwrap(), ws("WEB1"));
}

#[test]
fn cdp_tab_aktif_newtab_blank_tidak_kalah_dari_latar() {
    // Pertama di /json/list = aktif: newtab/about:blank aktif
    // menang atas tab http latar.
    for aktif in ["chrome://newtab/", "about:blank"] {
        let body = format!(
            "[{},{}]",
            target("Tab baru", aktif, "AKTIF1"),
            target("Artikel", "https://contoh.id/", "WEB1"),
        );
        assert_eq!(
            choose_active_tab_ws_url(&body).unwrap(),
            ws("AKTIF1"),
            "{aktif} aktif harus menang"
        );
    }
    // Sebaliknya http aktif menang atas newtab latar, dan urutan
    // dipertahankan untuk peringkat setara.
    let body = format!(
        "[{},{}]",
        target("Artikel", "https://contoh.id/", "WEB1"),
        target("Tab baru", "chrome://newtab/", "AKTIF1"),
    );
    assert_eq!(choose_active_tab_ws_url(&body).unwrap(), ws("WEB1"));
    let body = format!(
        "[{},{}]",
        target("Satu", "https://satu.example/", "WEB1"),
        target("Dua", "https://dua.example/", "WEB2"),
    );
    assert_eq!(choose_active_tab_ws_url(&body).unwrap(), ws("WEB1"));
}

// ------------------------------------------------------------
// Mode Privasi + OCR + skor proses (helper murni)
// ------------------------------------------------------------

#[test]
fn url_mode_privasi_hanya_loopback_lokal() {
    for url in [
        "http://127.0.0.1:8791/",
        "https://127.5.0.9/x",
        "http://localhost:5173/",
        "http://app.localhost:3000/",
        "http://[::1]:8080/",
        "file:///tmp/catatan.txt",
        "file://localhost/tmp/catatan.txt",
        "about:blank",
        "localhost:3000",
    ] {
        assert!(url_boleh_mode_privasi(url), "harus boleh: {url}");
    }
    for url in [
        "https://contoh.id/",
        "http://192.168.1.5/",
        "http://127.0.0.1@jahat.example/",
        "https://127.0.0.1.evil.example/",
        "https://localhost.evil.example/",
        "file://server-jauh/share",
        "javascript:alert(1)",
        "contoh.id/artikel",
    ] {
        assert!(!url_boleh_mode_privasi(url), "harus ditolak: {url}");
    }
}

#[test]
fn ocr_layar_diredaksi_sebelum_kembali() {
    let hasil = format_hasil_ocr_layar(1920, 1080, 900, 4, "halo password hunter2secret dunia");
    assert!(!hasil.contains("hunter2secret"), "rahasia bocor: {hasil}");
    assert!(hasil.contains("halo"), "{hasil}");
    let kosong = format_hasil_ocr_layar(1920, 1080, 0, 0, "  ");
    assert!(kosong.contains("Tidak ada teks terbaca"), "{kosong}");
}

#[test]
fn skor_proses_chrome_judul_saja_tidak_cukup() {
    assert_eq!(skor_proses_chrome("notepad", "catatan chrome"), Some(50));
    assert!(skor_proses_chrome("notepad", "chrome").unwrap() < 90);
    assert_eq!(skor_proses_chrome("chrome", "Beranda"), Some(90));
    assert_eq!(
        skor_proses_chrome("Chrome_WidgetWin_1", "Beranda - Google Chrome"),
        Some(90)
    );
    assert_eq!(skor_proses_chrome("google-chrome", "Beranda"), Some(90));
    assert_eq!(
        skor_proses_chrome(r"C:\Program Files\Google\Chrome\chrome.exe", "Beranda"),
        Some(90)
    );
}

// ------------------------------------------------------------
// Mesin: fokus/ketik majemuk + privasi ujung ke ujung
// ------------------------------------------------------------

#[derive(Default)]
struct State {
    windows: Vec<WindowSnapshot>,
    typed: Vec<String>,
    focus_calls: Vec<String>,
    focus_noop: bool,
    activate_noop: bool,
}

#[derive(Clone, Default)]
struct FakeDesktop {
    state: Arc<Mutex<State>>,
}

impl FakeDesktop {
    fn with<R>(&self, f: impl FnOnce(&mut State) -> R) -> R {
        f(&mut self.state.lock().unwrap())
    }
}

impl Desktop for FakeDesktop {
    fn keyboard_guard(&self) -> Result<(), String> {
        Ok(())
    }
    fn type_text(&self, text: &str) -> Result<(), String> {
        self.with(|s| s.typed.push(text.to_string()));
        Ok(())
    }
    fn press_key(&self, _combo: &str) -> Result<(), String> {
        Ok(())
    }
    fn move_mouse(&self, _x: i32, _y: i32) -> Result<(), String> {
        Ok(())
    }
    fn click_mouse(
        &self,
        _button: MouseButton,
        _count: u32,
        _at: Option<(i32, i32)>,
    ) -> Result<(), String> {
        Ok(())
    }
    fn scroll(&self, _clicks: i32) -> Result<(), String> {
        Ok(())
    }
    fn focus_app(&self, name: &str) -> Result<(), String> {
        self.with(|s| {
            s.focus_calls.push(name.to_string());
            if !s.focus_noop {
                for w in &mut s.windows {
                    w.focused = w.app == name;
                }
            }
        });
        Ok(())
    }
    fn close_app(&self, _name: &str) -> Result<(), String> {
        Ok(())
    }
    fn volume(&self, _action: VolumeAction) -> Result<(), String> {
        Ok(())
    }
    fn open_settings(&self, _page: SettingsPage) -> Result<(), String> {
        Ok(())
    }
    fn windows(&self) -> Result<Vec<WindowSnapshot>, String> {
        Ok(self.with(|s| s.windows.clone()))
    }
    fn activate_window(&self, id: &str) -> Result<(), String> {
        self.with(|s| {
            if !s.activate_noop {
                for w in &mut s.windows {
                    w.focused = w.id == id;
                }
            }
        });
        Ok(())
    }
}

#[derive(Clone, Default)]
struct RecordingLauncher {
    urls: Arc<Mutex<Vec<String>>>,
}

impl Launcher for RecordingLauncher {
    fn launch_app(&self, _path: &Path, _args: &[String]) -> Result<(), String> {
        Ok(())
    }
    fn open_url(&self, url: &str) -> Result<(), String> {
        self.urls.lock().unwrap().push(url.to_string());
        Ok(())
    }
}

fn jendela(id: &str, app: &str, judul: &str, fokus: bool) -> WindowSnapshot {
    WindowSnapshot {
        id: id.to_string(),
        app: app.to_string(),
        title: judul.to_string(),
        focused: fokus,
        bounds: None,
    }
}

fn mesin(fake: &FakeDesktop, launcher: &RecordingLauncher) -> (Engine, PathBuf) {
    let dir = std::env::temp_dir().join(format!(
        "semar-koreksi-b-{}-{}",
        std::process::id(),
        semar::sha256::random_hex(8)
    ));
    std::fs::create_dir_all(&dir).unwrap();
    let mut apps = BTreeMap::new();
    for name in ["chrome", "firefox", "gedit"] {
        apps.insert(
            name.to_string(),
            AllowApp {
                path: PathBuf::from("/bin/true"),
                args: Vec::new(),
            },
        );
    }
    let engine = Engine::with_desktop(
        Sandbox::open(&dir).unwrap(),
        apps,
        Box::new(launcher.clone()),
        Box::new(fake.clone()),
    )
    .unwrap();
    (engine, dir)
}

#[test]
fn ketik_chrome_proses_nyata_berhasil() {
    let fake = FakeDesktop::default();
    fake.with(|s| {
        s.windows = vec![
            jendela("1", "gedit", "catatan", true),
            jendela("2", "chrome", "Beranda - Google Chrome", false),
        ];
    });
    let launcher = RecordingLauncher::default();
    let (engine, _dir) = mesin(&fake, &launcher);
    let out = engine.handle_command("ketik halo di Chrome");
    assert_ne!(out.classification, "GAGAL", "{}", out.message);
    assert_eq!(fake.with(|s| s.typed.clone()), vec!["halo"]);
}

#[test]
fn ketik_chrome_judul_saja_tidak_jatuh_dan_tidak_mengetik() {
    let fake = FakeDesktop::default();
    fake.with(|s| {
        s.windows = vec![jendela("1", "notepad", "catatan chrome", true)];
    });
    let launcher = RecordingLauncher::default();
    let (engine, _dir) = mesin(&fake, &launcher);
    let out = engine.handle_command("ketik halo di chrome");
    assert_eq!(out.classification, "GAGAL", "{}", out.message);
    assert!(out.message.contains("skor proses"), "{}", out.message);
    assert!(
        fake.with(|s| s.typed.is_empty()),
        "teks bocor ke jendela lain"
    );
    assert!(
        fake.with(|s| s.focus_calls.is_empty()),
        "fokus tidak boleh digerakkan ke jendela judul chrome"
    );
}

#[test]
fn ketik_di_chrome_tanpa_isi_tidak_mengetik_frasa_tujuan() {
    let fake = FakeDesktop::default();
    fake.with(|s| {
        s.windows = vec![jendela("1", "chrome", "Beranda", true)];
    });
    let launcher = RecordingLauncher::default();
    let (engine, _dir) = mesin(&fake, &launcher);
    let out = engine.handle_command("ketik di chrome");
    assert_eq!(out.classification, "GAGAL", "{}", out.message);
    assert!(fake.with(|s| s.typed.is_empty()));
}

#[test]
fn fokus_biasa_tidak_diblokir_pra_cek_proses() {
    // "fokus chrome" tunggal tetap jalur biasa (dicoba), hanya
    // konteks ketik majemuk yang memakai syarat proses.
    let fake = FakeDesktop::default();
    fake.with(|s| {
        s.windows = vec![jendela("1", "notepad", "catatan chrome", true)];
    });
    let launcher = RecordingLauncher::default();
    let (engine, _dir) = mesin(&fake, &launcher);
    let _out = engine.handle_command("fokus chrome");
    assert_eq!(fake.with(|s| s.focus_calls.clone()), vec!["chrome"]);
}

#[test]
fn fokus_tak_terverifikasi_menghentikan_majemuk_sebelum_ketik() {
    let fake = FakeDesktop::default();
    fake.with(|s| {
        s.windows = vec![
            jendela("1", "gedit", "catatan", true),
            jendela("2", "firefox", "Beranda", false),
        ];
        s.focus_noop = true;
    });
    let launcher = RecordingLauncher::default();
    let (engine, _dir) = mesin(&fake, &launcher);

    let out = engine.handle_command("fokus firefox");
    assert!(
        out.message.starts_with("Gagal:"),
        "fokus tak terverifikasi harus Gagal: {}",
        out.message
    );

    let out = engine.handle_command("fokus firefox lalu ketik halo");
    assert_eq!(out.classification, "GAGAL", "{}", out.message);
    assert!(
        fake.with(|s| s.typed.is_empty()),
        "ketik bocor sesudah fokus gagal"
    );
}

#[test]
fn aktifkan_jendela_tak_terverifikasi_menghentikan_majemuk() {
    let fake = FakeDesktop::default();
    fake.with(|s| {
        s.windows = vec![
            jendela("1", "gedit", "catatan", true),
            jendela("2", "firefox", "Beranda", false),
        ];
        s.activate_noop = true;
    });
    let launcher = RecordingLauncher::default();
    let (engine, _dir) = mesin(&fake, &launcher);
    // Aktivasi tak terverifikasi adalah kegagalan ("Gagal: ..."),
    // jadi run_compound_segments berhenti sebelum langkah ketik
    // bila langkah ini dipakai dalam majemuk otak lokal.
    let out = engine.handle_command("aktifkan jendela firefox");
    assert!(
        out.message.starts_with("Gagal:"),
        "aktivasi tak terverifikasi harus Gagal: {}",
        out.message
    );
    assert!(fake.with(|s| s.typed.is_empty()));
}

#[test]
fn mode_privasi_menolak_open_url_dan_navigasi_non_loopback() {
    let fake = FakeDesktop::default();
    let launcher = RecordingLauncher::default();
    let (engine, _dir) = mesin(&fake, &launcher);
    engine.handle_command("mode privasi nyala");

    let out = engine.handle_command("buka url https://contoh.id/artikel");
    assert!(
        out.message.contains("Mode Privasi"),
        "OpenUrl non-loopback harus ditolak jujur: {}",
        out.message
    );
    assert!(
        launcher.urls.lock().unwrap().is_empty(),
        "URL keluar tetap dibuka"
    );

    // Loopback tetap jalan saat privasi nyala.
    let out = engine.handle_command("buka url http://127.0.0.1:8791/");
    assert_ne!(out.classification, "GAGAL", "{}", out.message);
    assert_eq!(launcher.urls.lock().unwrap().len(), 1);

    // Navigasi browser non-loopback ditolak sebelum menyentuh
    // sesi browser; loopback lolos gerbang (gagal hanya karena
    // browser belum tersambung di uji ini).
    let out = engine.handle_command("navigasi browser https://contoh.id/");
    assert!(out.message.contains("Mode Privasi"), "{}", out.message);
    let out = engine.handle_command("navigasi browser http://localhost:5173/");
    assert!(
        out.message.contains("belum tersambung"),
        "loopback harus lolos gerbang privasi: {}",
        out.message
    );
}

#[test]
fn cari_google_eksplisit_dan_sandi_tidak_jadi_cari_web() {
    assert_eq!(
        langkah("cari di google resep rendang"),
        vec!["buka https://www.google.com/search?q=resep+rendang".to_string()]
    );
    assert!(tafsir_pola("tolong carikan kata sandi wifi", &BTreeSet::new()).is_none());
}

#[test]
fn cdp_hud_judul_mendengar_berhenti_tidak_dipilih() {
    for judul in [
        "SEMAR ● Mendengar",
        "SEMAR ■ Berhenti",
        " semar ● mendengar ",
    ] {
        let body = format!(
            "[{},{}]",
            target(judul, "http://127.0.0.1:8791/", "HUD1"),
            target("Artikel", "https://contoh.id/artikel", "WEB1"),
        );
        assert_eq!(
            choose_active_tab_ws_url(&body).unwrap(),
            ws("WEB1"),
            "{judul}"
        );
        assert_eq!(parse_target_list(&body).unwrap().len(), 1, "{judul}");
        // HUD judul status satu-satunya tab: galat jujur.
        let body = format!("[{}]", target(judul, "http://localhost:8791/", "HUD1"));
        assert!(choose_active_tab_ws_url(&body).is_err(), "{judul}");
    }
    // Judul mirip tapi bukan HUD tetap tab dev lokal biasa.
    let body = format!(
        "[{}]",
        target("Semaranku", "http://127.0.0.1:5173/", "DEV1")
    );
    assert_eq!(choose_active_tab_ws_url(&body).unwrap(), ws("DEV1"));
}

#[test]
fn ketik_di_chrome_berkutip_masuk_jalur_terverifikasi() {
    for perintah in [
        "ketik di chrome \"halo\"",
        "ketikkan di chrome \"halo\"",
        "ketik \"halo\" di chrome",
    ] {
        let fake = FakeDesktop::default();
        fake.with(|s| {
            s.windows = vec![
                jendela("1", "gedit", "catatan", true),
                jendela("2", "chrome", "Beranda - Google Chrome", false),
            ];
        });
        let launcher = RecordingLauncher::default();
        let (engine, _dir) = mesin(&fake, &launcher);
        let out = engine.handle_command(perintah);
        assert_ne!(out.classification, "GAGAL", "{perintah}: {}", out.message);
        assert_eq!(fake.with(|s| s.typed.clone()), vec!["halo"], "{perintah}");
    }
    // Tanpa proses Chrome: tidak jatuh ke TypeText biasa.
    let fake = FakeDesktop::default();
    fake.with(|s| {
        s.windows = vec![jendela("1", "notepad", "catatan chrome", true)];
    });
    let launcher = RecordingLauncher::default();
    let (engine, _dir) = mesin(&fake, &launcher);
    let out = engine.handle_command("ketik di chrome \"halo\"");
    assert_eq!(out.classification, "GAGAL", "{}", out.message);
    assert!(
        fake.with(|s| s.typed.is_empty()),
        "teks bocor ke jendela lain"
    );
}
