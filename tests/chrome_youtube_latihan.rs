//! Regresi latihan Chrome/ekstensi/YouTube 31 Des 2026.
//!
//! Cacat laptop Bos yang dikunci di sini: buka YouTube mendarat
//! di Microsoft Edge, buka ekstensi dan putar video lari ke
//! guru (Groq 400, payload konteks 6632 > 4096), dan
//! post-condition fokus menggagalkan buka Chrome/YouTube walau
//! jendelanya terbukti ada.

use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};

use semar::apps::{argumen_url_browser, jalur_browser_nyata, temukan_browser};
use semar::desktop::{Desktop, MouseButton, SettingsPage, VolumeAction};
use semar::desktop_state::{Bounds, ElementIdentity, ElementRole, ElementSnapshot, WindowSnapshot};
use semar::engine::{
    daftar_sakelar_ekstensi, nama_ekstensi_dari_sakelar, padatkan_konteks_elemen,
    status_sakelar_ekstensi, AllowApp, Engine, Launcher,
};
use semar::pola::tafsir_pola;
use semar::sandbox::Sandbox;

fn langkah(teks: &str) -> Vec<String> {
    tafsir_pola(teks, &BTreeSet::new())
        .unwrap_or_else(|| panic!("pola tidak mengenali: {teks}"))
        .langkah
}

#[test]
fn pola_situs_dan_cari_youtube() {
    assert_eq!(langkah("buka youtube"), ["buka https://www.youtube.com"]);
    assert_eq!(
        langkah("buka youtube di chrome"),
        ["buka https://www.youtube.com"]
    );
    assert_eq!(
        langkah("buka youtube di edge"),
        ["buka https://www.youtube.com di edge"]
    );
    assert_eq!(langkah("buka google"), ["buka https://www.google.com"]);
    assert_eq!(langkah("buka wikipedia"), ["buka https://id.wikipedia.org"]);
    assert_eq!(langkah("buka gmail"), ["buka https://mail.google.com"]);
    assert_eq!(langkah("buka maps"), ["buka https://www.google.com/maps"]);
    assert_eq!(
        langkah("buka google maps"),
        ["buka https://www.google.com/maps"]
    );
    assert_eq!(
        langkah("buka whatsapp web"),
        ["buka https://web.whatsapp.com"]
    );
    assert_eq!(
        langkah("cari kucing lucu di youtube"),
        ["buka https://www.youtube.com/results?search_query=kucing+lucu"]
    );
    assert_eq!(
        langkah("cari di youtube kucing lucu"),
        ["buka https://www.youtube.com/results?search_query=kucing+lucu"]
    );
    // Negasi dan kueri kosong tidak menjalankan apa pun.
    assert!(tafsir_pola("jangan buka youtube", &BTreeSet::new()).is_none());
    assert_eq!(
        tafsir_pola("cari di youtube", &BTreeSet::new())
            .unwrap()
            .pola,
        "cari_youtube_kosong"
    );
}

#[test]
fn pola_ekstensi_dan_kendali_video() {
    assert_eq!(
        langkah("buka halaman ekstensi chrome"),
        ["buka halaman ekstensi chrome"]
    );
    assert_eq!(
        langkah("buka chrome://extensions"),
        ["buka halaman ekstensi chrome"]
    );
    // URL internal lain tidak lolos dari pola bebas.
    assert!(tafsir_pola("buka chrome://settings", &BTreeSet::new()).is_none());
    assert_eq!(langkah("aktifkan ekstensi"), ["aktifkan ekstensi"]);
    assert_eq!(
        langkah("aktifkan ekstensi AdBlock Plus"),
        ["aktifkan ekstensi AdBlock Plus"]
    );
    assert_eq!(langkah("putar video"), ["tekan k"]);
    assert_eq!(langkah("jeda video"), ["tekan k"]);
    assert_eq!(langkah("layar penuh"), ["tekan f"]);
    assert_eq!(langkah("volume video naik"), ["tekan up"]);
    assert_eq!(langkah("volume video turun"), ["tekan down"]);
    assert_eq!(langkah("video berikutnya"), ["tekan shift+n"]);
    assert_eq!(langkah("kembali"), ["tekan alt+left"]);
    // Pembeda: volume sistem dan lagu tetap jalur lama.
    assert_eq!(langkah("besarkan volume"), ["besarkan volume"]);
    assert_eq!(langkah("lagu berikutnya"), ["lagu berikutnya"]);
    assert_eq!(langkah("pindah tab berikutnya"), ["pindah tab berikutnya"]);
}

#[test]
fn argumen_launcher_browser_murni() {
    let args = argumen_url_browser(
        &["--profile-directory=Profile 1".to_string()],
        "https://www.youtube.com",
    );
    assert_eq!(
        args,
        ["--profile-directory=Profile 1", "https://www.youtube.com"]
    );
    assert!(jalur_browser_nyata(Path::new(
        "C:\\Program Files\\Google\\Chrome\\Application\\chrome.exe"
    )));
    assert!(!jalur_browser_nyata(Path::new("C:\\Windows\\explorer.exe")));
    assert!(temukan_browser("browser-asing").is_none());
}

fn sakelar(id: &str, nama: &str) -> ElementSnapshot {
    ElementSnapshot {
        snapshot_id: "snap".to_string(),
        element_id: id.to_string(),
        app: "chrome".to_string(),
        window_id: "ext".to_string(),
        role: ElementRole::Checkbox,
        name: nama.to_string(),
        enabled: true,
        visible: true,
        focused: false,
        bounds: Bounds::new(10, 10, 40, 20),
        actions: vec!["toggle".to_string()],
        value: None,
    }
}

#[test]
fn sakelar_ekstensi_status_dan_larangan() {
    assert_eq!(status_sakelar_ekstensi("AdBlock: off", None), Some(false));
    assert_eq!(status_sakelar_ekstensi("AdBlock: on", None), Some(true));
    assert_eq!(status_sakelar_ekstensi("Enable AdBlock", None), Some(false));
    assert_eq!(status_sakelar_ekstensi("AdBlock", None), None);
    assert_eq!(
        nama_ekstensi_dari_sakelar("AdBlock Plus: off"),
        "AdBlock Plus"
    );
    assert_eq!(nama_ekstensi_dari_sakelar("Enable AdBlock"), "AdBlock");

    let elements = vec![
        sakelar("dev", "Developer mode: off"),
        sakelar("ad", "AdBlock Plus: off"),
        sakelar("on", "Sudah Nyala: on"),
        sakelar("buta", "Tanpa Status"),
    ];
    let daftar = daftar_sakelar_ekstensi(&elements, "ext");
    let nama: Vec<&str> = daftar.iter().map(|s| s.nama.as_str()).collect();
    // Mode pengembang tidak pernah masuk daftar klik, status
    // tak terbaca tidak diklik buta.
    assert_eq!(nama, ["AdBlock Plus", "Sudah Nyala"]);
    assert!(!daftar[0].aktif && daftar[1].aktif);
}

#[test]
fn konteks_elemen_dipadatkan_agar_payload_muat() {
    let besar = (0..300)
        .map(|i| format!("elemen {i} tombol dengan nama yang cukup panjang sekali"))
        .collect::<Vec<_>>()
        .join("\n");
    assert!(besar.len() > 4096);
    let padat = padatkan_konteks_elemen(&besar, 2400);
    assert!(padat.len() <= 2400, "len={}", padat.len());
    assert!(padat.contains("dipadatkan"), "{padat}");
    assert_eq!(padatkan_konteks_elemen("kecil", 2400), "kecil");
}

// ---------- Mesin dengan peluncur + desktop pencatat ----------

#[derive(Clone, Default)]
struct FakeLauncher {
    calls: Arc<Mutex<Vec<String>>>,
}

impl Launcher for FakeLauncher {
    fn launch_app(&self, path: &Path, args: &[String]) -> Result<(), String> {
        self.calls
            .lock()
            .unwrap()
            .push(format!("app {} {:?}", path.display(), args));
        Ok(())
    }
    fn open_url(&self, url: &str) -> Result<(), String> {
        self.calls.lock().unwrap().push(format!("chrome {url}"));
        Ok(())
    }
    fn open_url_di_browser(&self, browser: &str, url: &str) -> Result<(), String> {
        self.calls.lock().unwrap().push(format!("{browser} {url}"));
        Ok(())
    }
}

struct FakeState {
    windows: Vec<WindowSnapshot>,
    elements: Vec<ElementSnapshot>,
    pressed: Vec<String>,
    activated: Vec<String>,
    volume_calls: usize,
    focus_works: bool,
    elements_err: bool,
}

#[derive(Clone)]
struct FakeDesktop {
    state: Arc<Mutex<FakeState>>,
}

impl FakeDesktop {
    fn new(windows: Vec<WindowSnapshot>, elements: Vec<ElementSnapshot>) -> Self {
        Self {
            state: Arc::new(Mutex::new(FakeState {
                windows,
                elements,
                pressed: Vec::new(),
                activated: Vec::new(),
                volume_calls: 0,
                focus_works: true,
                elements_err: false,
            })),
        }
    }
}

impl Desktop for FakeDesktop {
    fn keyboard_guard(&self) -> Result<(), String> {
        Ok(())
    }
    fn type_text(&self, _text: &str) -> Result<(), String> {
        Ok(())
    }
    fn press_key(&self, combo: &str) -> Result<(), String> {
        self.state.lock().unwrap().pressed.push(combo.to_string());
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
        let mut state = self.state.lock().unwrap();
        if state.focus_works {
            for window in &mut state.windows {
                window.focused = window.app.eq_ignore_ascii_case(name);
            }
        }
        Ok(())
    }
    fn close_app(&self, _name: &str) -> Result<(), String> {
        Ok(())
    }
    fn volume(&self, _action: VolumeAction) -> Result<(), String> {
        self.state.lock().unwrap().volume_calls += 1;
        Ok(())
    }
    fn open_settings(&self, _page: SettingsPage) -> Result<(), String> {
        Ok(())
    }
    fn windows(&self) -> Result<Vec<WindowSnapshot>, String> {
        Ok(self.state.lock().unwrap().windows.clone())
    }
    fn elements(&self) -> Result<Vec<ElementSnapshot>, String> {
        let state = self.state.lock().unwrap();
        if state.elements_err {
            Err("daftar elemen tidak tersedia di backend ini".to_string())
        } else {
            Ok(state.elements.clone())
        }
    }
    fn activate_element(&self, identity: &ElementIdentity) -> Result<(), String> {
        let mut state = self.state.lock().unwrap();
        state.activated.push(identity.element_id.clone());
        for element in &mut state.elements {
            if element.element_id == identity.element_id {
                element.name = element
                    .name
                    .replace(": off", ": on")
                    .replace("Enable ", "Disable ");
            }
        }
        Ok(())
    }
    fn activate_window(&self, id: &str) -> Result<(), String> {
        let mut state = self.state.lock().unwrap();
        if state.focus_works {
            for window in &mut state.windows {
                window.focused = window.id == id;
            }
        }
        Ok(())
    }
}

fn jendela(id: &str, app: &str, title: &str, focused: bool) -> WindowSnapshot {
    WindowSnapshot {
        id: id.to_string(),
        app: app.to_string(),
        title: title.to_string(),
        focused,
        bounds: Bounds::new(0, 0, 1280, 800),
    }
}

static NOMOR: AtomicUsize = AtomicUsize::new(0);

fn mesin(desktop: FakeDesktop, launcher: FakeLauncher) -> (Engine, PathBuf) {
    let dir = std::env::temp_dir().join(format!(
        "semar-chrome-youtube-{}-{}",
        std::process::id(),
        NOMOR.fetch_add(1, Ordering::SeqCst)
    ));
    std::fs::create_dir_all(&dir).unwrap();
    let sandbox = Sandbox::open(&dir).unwrap();
    let mut apps = BTreeMap::new();
    apps.insert(
        "chrome".to_string(),
        AllowApp {
            path: PathBuf::from("/bin/true"),
            args: vec!["--profile-directory=Profile 1".to_string()],
        },
    );
    let engine =
        Engine::with_desktop_discover(sandbox, apps, Box::new(launcher), Box::new(desktop), false)
            .unwrap();
    (engine, dir)
}

#[test]
fn buka_youtube_di_chrome_bukan_edge_dan_lokal() {
    let launcher = FakeLauncher::default();
    // Jendela YouTube ada tetapi belum berfokus: post-condition
    // tidak boleh gagal hanya karena fokus tak sempurna.
    let desktop = FakeDesktop::new(
        vec![jendela("1", "chrome", "YouTube - Google Chrome", false)],
        vec![],
    );
    let (engine, _dir) = mesin(desktop, launcher.clone());
    let out = engine.handle_command("buka youtube");
    assert!(!out.failed, "{}", out.message);
    assert!(
        out.message.contains("di Chrome profil terakhir"),
        "{}",
        out.message
    );
    assert!(out.message.contains("terverifikasi"), "{}", out.message);
    assert_eq!(out.sumber.as_deref(), Some("lokal"));
    assert!(out.miss.is_none());
    assert_eq!(
        *launcher.calls.lock().unwrap(),
        ["chrome https://www.youtube.com"]
    );
}

#[test]
fn buka_youtube_fokus_awal_dan_fokus_ulang_gagal_tetap_lulus() {
    // Cacat panel persis: post-condition fokus gagal padahal
    // jendela Chrome YouTube terbukti ada. Fokus dicoba ulang,
    // dan hasil tetap lulus selama jendelanya terbukti.
    let launcher = FakeLauncher::default();
    let desktop = FakeDesktop::new(
        vec![jendela("1", "chrome", "YouTube - Google Chrome", false)],
        vec![],
    );
    desktop.state.lock().unwrap().focus_works = false;
    let (engine, _dir) = mesin(desktop, launcher.clone());
    let out = engine.handle_command("buka youtube di chrome");
    assert!(!out.failed, "{}", out.message);
    assert!(
        out.message.contains("terverifikasi terbuka"),
        "{}",
        out.message
    );
    assert_eq!(out.sumber.as_deref(), Some("lokal"));
    assert_eq!(
        *launcher.calls.lock().unwrap(),
        ["chrome https://www.youtube.com"]
    );
}

#[test]
fn buka_youtube_di_edge_eksplisit() {
    let launcher = FakeLauncher::default();
    let desktop = FakeDesktop::new(
        vec![jendela("1", "msedge", "YouTube - Microsoft Edge", true)],
        vec![],
    );
    let (engine, _dir) = mesin(desktop, launcher.clone());
    let out = engine.handle_command("buka youtube di edge");
    assert!(!out.failed, "{}", out.message);
    assert!(out.message.contains("Microsoft Edge"), "{}", out.message);
    assert_eq!(
        *launcher.calls.lock().unwrap(),
        ["edge https://www.youtube.com"]
    );
}

#[test]
fn situs_umum_dibuka_di_chrome_tanpa_aksi_akun() {
    let launcher = FakeLauncher::default();
    let desktop = FakeDesktop::new(vec![jendela("1", "chrome", "Google Chrome", true)], vec![]);
    let (engine, _dir) = mesin(desktop.clone(), launcher.clone());
    for perintah in [
        "buka google",
        "buka wikipedia",
        "buka gmail",
        "buka maps",
        "buka whatsapp web",
        "cari kucing lucu di youtube",
    ] {
        let out = engine.handle_command(perintah);
        assert!(!out.failed, "{perintah}: {}", out.message);
        assert_eq!(out.sumber.as_deref(), Some("lokal"), "{perintah}");
    }
    let calls = launcher.calls.lock().unwrap().clone();
    assert!(
        calls.iter().all(|c| c.starts_with("chrome https://")),
        "{calls:?}"
    );
    assert!(
        calls.iter().any(|c| c.contains("search_query=kucing+lucu")),
        "{calls:?}"
    );
    // Tidak ada ketik/klik sesudah situs akun dibuka.
    assert!(desktop.state.lock().unwrap().pressed.is_empty());
    assert!(desktop.state.lock().unwrap().activated.is_empty());
}

#[test]
fn kendali_video_youtube_lokal_dengan_fokus_ulang() {
    let launcher = FakeLauncher::default();
    let desktop = FakeDesktop::new(
        vec![jendela("1", "chrome", "Video - YouTube", false)],
        vec![],
    );
    let (engine, _dir) = mesin(desktop.clone(), launcher);
    for perintah in [
        "putar video",
        "jeda video",
        "layar penuh",
        "volume video naik",
        "volume video turun",
        "video berikutnya",
        "kembali",
    ] {
        let out = engine.handle_command(perintah);
        assert!(!out.failed, "{perintah}: {}", out.message);
        assert_eq!(out.sumber.as_deref(), Some("lokal"), "{perintah}");
        assert!(out.miss.is_none(), "{perintah} lari ke guru");
    }
    let state = desktop.state.lock().unwrap();
    assert_eq!(
        state.pressed,
        ["k", "k", "f", "up", "down", "shift+n", "alt+left"]
    );
    // Volume video bukan volume sistem.
    assert_eq!(state.volume_calls, 0);
}

#[test]
fn putar_video_tanpa_youtube_gagal_lokal_bukan_guru() {
    let launcher = FakeLauncher::default();
    let desktop = FakeDesktop::new(vec![jendela("1", "chrome", "Google Chrome", true)], vec![]);
    let (engine, _dir) = mesin(desktop.clone(), launcher);
    let out = engine.handle_command("putar video");
    assert!(out.failed, "{}", out.message);
    assert_eq!(out.sumber.as_deref(), Some("lokal"));
    assert!(out.miss.is_none());
    assert!(desktop.state.lock().unwrap().pressed.is_empty());
}

#[test]
fn ekstensi_halaman_dan_aktifkan_terverifikasi() {
    let launcher = FakeLauncher::default();
    let desktop = FakeDesktop::new(
        vec![jendela("ext", "chrome", "Extensions", true)],
        vec![
            sakelar("dev", "Developer mode: off"),
            sakelar("ad", "AdBlock Plus: off"),
            sakelar("on", "Sudah Nyala: on"),
        ],
    );
    let (engine, _dir) = mesin(desktop.clone(), launcher.clone());

    let out = engine.handle_command("buka halaman ekstensi chrome");
    assert!(!out.failed, "{}", out.message);
    assert_eq!(out.sumber.as_deref(), Some("lokal"));

    let out = engine.handle_command("aktifkan ekstensi");
    assert!(!out.failed, "{}", out.message);
    assert!(out.message.contains("AdBlock Plus"), "{}", out.message);
    assert!(out.message.contains("terverifikasi"), "{}", out.message);
    // Hanya sakelar nonaktif yang diklik; mode pengembang dan
    // yang sudah menyala tidak disentuh.
    assert_eq!(desktop.state.lock().unwrap().activated, ["ad"]);

    // Ulangi: sudah aktif, tidak diklik lagi (anti toggle buta).
    let out = engine.handle_command("aktifkan ekstensi AdBlock Plus");
    assert!(!out.failed, "{}", out.message);
    assert!(out.message.contains("sudah aktif"), "{}", out.message);
    assert_eq!(desktop.state.lock().unwrap().activated, ["ad"]);

    // Nama tak ditemukan: gagal jujur, halaman disebut terbuka.
    let out = engine.handle_command("aktifkan ekstensi Tidak Ada");
    assert!(out.failed, "{}", out.message);
    assert!(
        out.message.contains("halaman ekstensi sudah dibuka"),
        "{}",
        out.message
    );
    assert_eq!(out.sumber.as_deref(), Some("lokal"));
    assert!(out.miss.is_none());
}

#[test]
fn aktifkan_ekstensi_elemen_tak_terbaca_gagal_jujur() {
    let launcher = FakeLauncher::default();
    let desktop = FakeDesktop::new(vec![jendela("ext", "chrome", "Extensions", true)], vec![]);
    desktop.state.lock().unwrap().elements_err = true;
    let (engine, _dir) = mesin(desktop.clone(), launcher);
    let out = engine.handle_command("aktifkan ekstensi");
    assert!(out.failed, "{}", out.message);
    assert!(
        out.message.contains("halaman ekstensi sudah dibuka"),
        "{}",
        out.message
    );
    assert!(
        out.message.contains("tidak ada sakelar yang diklik"),
        "{}",
        out.message
    );
    assert_eq!(out.sumber.as_deref(), Some("lokal"));
    assert!(out.miss.is_none());
    assert!(desktop.state.lock().unwrap().activated.is_empty());
}

#[test]
fn buka_chrome_jendela_ada_fokus_tak_sempurna_tidak_gagal() {
    let launcher = FakeLauncher::default();
    let desktop = FakeDesktop::new(vec![jendela("1", "chrome", "Google Chrome", false)], vec![]);
    // Fokus ulang pun tidak berhasil di backend ini.
    desktop.state.lock().unwrap().focus_works = false;
    let (engine, _dir) = mesin(desktop, launcher.clone());
    let out = engine.handle_command("buka chrome");
    assert!(!out.failed, "{}", out.message);
    assert!(
        out.message.contains("terverifikasi terbuka"),
        "{}",
        out.message
    );
    assert!(out.message.contains("terbukti ada"), "{}", out.message);
    let calls = launcher.calls.lock().unwrap().clone();
    assert!(
        calls[0].contains("--profile-directory=Profile 1"),
        "{calls:?}"
    );
}

#[test]
fn buka_url_https_langsung_di_chrome_terverifikasi() {
    let launcher = FakeLauncher::default();
    let desktop = FakeDesktop::new(
        vec![jendela("1", "chrome", "Example - Google Chrome", true)],
        vec![],
    );
    let (engine, _dir) = mesin(desktop, launcher.clone());
    let out = engine.handle_command("buka https://example.com");
    assert!(!out.failed, "{}", out.message);
    assert!(
        out.message.contains("di Chrome profil terakhir"),
        "{}",
        out.message
    );
    assert_eq!(
        *launcher.calls.lock().unwrap(),
        ["chrome https://example.com"]
    );
}
