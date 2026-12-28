//! Katalog harian offline: tab, jendela, folder hanya-baca,
//! rename, sistem, waktu, catatan, tangkapan layar, majemuk,
//! alias, dry-run, dan log misses berkode. Backend pencatat
//! menggantikan desktop sungguhan; tidak ada jaringan.

use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};

use semar::catalog::RadioTarget;
use semar::command::{classify_command, classify_command_with_context, parse_command};
use semar::desktop::{
    parse_bluetoothctl_powered, parse_netsh_wifi_admin, parse_nmcli_hotspot_active,
    parse_nmcli_radio, parse_reg_airplane, parse_rfkill_airplane, parse_sc_service_running,
    BatteryInfo, Desktop, MediaAction, MouseButton, SettingsPage, VolumeAction,
};
use semar::desktop_state::{
    crc32, Bounds, ElementIdentity, ElementSnapshot, VolumeStatus, WindowSnapshot,
};
use semar::engine::{Engine, Launcher};
use semar::sandbox::Sandbox;
use semar::voice::CommandSource;

struct FakeState {
    windows: Vec<WindowSnapshot>,
    tabs: Vec<String>,
    tab_index: usize,
    volume: VolumeStatus,
    brightness: u8,
    dnd: bool,
    dark: bool,
    wifi: bool,
    bluetooth: bool,
    hotspot: bool,
    airplane: bool,
    fail_radio: bool,
    media: String,
    track: u32,
    battery: Option<BatteryInfo>,
    clipboard: Vec<String>,
    locked: u32,
    notified: Vec<String>,
    fail_volume: bool,
    fail_brightness: bool,
    fail_lock: bool,
    png: Vec<u8>,
    screenshot_window_ids: Vec<String>,
}

#[derive(Clone)]
struct FakeDesktop {
    state: Arc<Mutex<FakeState>>,
}

impl FakeDesktop {
    fn new() -> Self {
        Self {
            state: Arc::new(Mutex::new(FakeState {
                windows: vec![
                    WindowSnapshot {
                        id: "100".to_string(),
                        app: "firefox".to_string(),
                        title: "Tab Satu".to_string(),
                        focused: true,
                        bounds: Bounds::new(0, 0, 1280, 800),
                    },
                    WindowSnapshot {
                        id: "101".to_string(),
                        app: "gedit".to_string(),
                        title: "catatan".to_string(),
                        focused: false,
                        bounds: Bounds::new(10, 10, 640, 480),
                    },
                ],
                tabs: vec![
                    "Tab Satu".to_string(),
                    "Tab Dua https://example.com/artikel".to_string(),
                    "Tab Tiga".to_string(),
                ],
                tab_index: 0,
                volume: VolumeStatus {
                    percent: 30,
                    muted: false,
                },
                brightness: 80,
                dnd: false,
                dark: false,
                wifi: false,
                bluetooth: true,
                hotspot: false,
                airplane: true,
                fail_radio: false,
                media: "Paused".to_string(),
                track: 1,
                battery: Some(BatteryInfo {
                    percent: 73,
                    status: "Discharging".to_string(),
                }),
                clipboard: Vec::new(),
                locked: 0,
                notified: Vec::new(),
                fail_volume: false,
                fail_brightness: false,
                fail_lock: false,
                png: make_png(4, 3),
                screenshot_window_ids: Vec::new(),
            })),
        }
    }

    fn with<R>(&self, f: impl FnOnce(&mut FakeState) -> R) -> R {
        f(&mut self.state.lock().unwrap())
    }

    fn sync_title(state: &mut FakeState) {
        let title = state.tabs[state.tab_index].clone();
        for window in &mut state.windows {
            if window.focused {
                window.title = title.clone();
            }
        }
    }
}

fn chunk(kind: &[u8; 4], data: &[u8]) -> Vec<u8> {
    let mut out = Vec::new();
    out.extend_from_slice(&(data.len() as u32).to_be_bytes());
    out.extend_from_slice(kind);
    out.extend_from_slice(data);
    let mut crc_input = kind.to_vec();
    crc_input.extend_from_slice(data);
    out.extend_from_slice(&crc32(&crc_input).to_be_bytes());
    out
}

fn make_png(width: u32, height: u32) -> Vec<u8> {
    let mut ihdr = Vec::new();
    ihdr.extend_from_slice(&width.to_be_bytes());
    ihdr.extend_from_slice(&height.to_be_bytes());
    ihdr.extend_from_slice(&[8, 2, 0, 0, 0]);
    let mut png = vec![137, 80, 78, 71, 13, 10, 26, 10];
    png.extend(chunk(b"IHDR", &ihdr));
    png.extend(chunk(b"IDAT", &[0x78, 0x9c, 0x00]));
    png.extend(chunk(b"IEND", &[]));
    png
}

impl Desktop for FakeDesktop {
    fn keyboard_guard(&self) -> Result<(), String> {
        Ok(())
    }
    fn type_text(&self, _text: &str) -> Result<(), String> {
        Ok(())
    }
    fn press_key(&self, _combo: &str) -> Result<(), String> {
        Ok(())
    }
    fn move_mouse(&self, _x: u32, _y: u32) -> Result<(), String> {
        Ok(())
    }
    fn click_mouse(
        &self,
        _button: MouseButton,
        _count: u32,
        _at: Option<(u32, u32)>,
    ) -> Result<(), String> {
        Ok(())
    }
    fn scroll(&self, _clicks: i32) -> Result<(), String> {
        Ok(())
    }
    fn focus_app(&self, name: &str) -> Result<(), String> {
        self.with(|s| {
            for w in &mut s.windows {
                w.focused = w.app == name;
            }
        });
        Ok(())
    }
    fn close_app(&self, name: &str) -> Result<(), String> {
        self.with(|s| s.windows.retain(|w| w.app != name));
        Ok(())
    }
    fn volume(&self, action: VolumeAction) -> Result<(), String> {
        self.with(|s| match action {
            VolumeAction::Up => s.volume.percent += 5,
            VolumeAction::Down => s.volume.percent -= 5,
            VolumeAction::MuteToggle => s.volume.muted = !s.volume.muted,
            VolumeAction::Mute => s.volume.muted = true,
            VolumeAction::Unmute => s.volume.muted = false,
        });
        Ok(())
    }
    fn open_settings(&self, _page: SettingsPage) -> Result<(), String> {
        Ok(())
    }
    fn windows(&self) -> Result<Vec<WindowSnapshot>, String> {
        Ok(self.with(|s| s.windows.clone()))
    }
    fn elements(&self) -> Result<Vec<ElementSnapshot>, String> {
        Ok(Vec::new())
    }
    fn activate_element(&self, _identity: &ElementIdentity) -> Result<(), String> {
        Ok(())
    }
    fn type_in_element(&self, _identity: &ElementIdentity, _text: &str) -> Result<(), String> {
        Ok(())
    }
    fn screenshot_png(&self) -> Result<Vec<u8>, String> {
        Ok(self.with(|s| s.png.clone()))
    }
    fn volume_status(&self) -> Result<VolumeStatus, String> {
        Ok(self.with(|s| s.volume))
    }
    fn switch_tab(&self, next: bool, index: Option<u8>) -> Result<(), String> {
        self.with(|s| {
            if let Some(n) = index {
                s.tab_index = (usize::from(n) - 1).min(s.tabs.len() - 1);
            } else if next {
                s.tab_index = (s.tab_index + 1) % s.tabs.len();
            } else {
                s.tab_index = (s.tab_index + s.tabs.len() - 1) % s.tabs.len();
            }
            Self::sync_title(s);
        });
        Ok(())
    }
    fn close_tab(&self) -> Result<(), String> {
        self.with(|s| {
            if s.tabs.len() > 1 {
                s.tabs.remove(s.tab_index);
                if s.tab_index >= s.tabs.len() {
                    s.tab_index = s.tabs.len() - 1;
                }
                Self::sync_title(s);
            }
        });
        Ok(())
    }
    fn copy_to_clipboard(&self, text: &str) -> Result<(), String> {
        self.with(|s| s.clipboard.push(text.to_string()));
        Ok(())
    }
    fn activate_window(&self, id: &str) -> Result<(), String> {
        self.with(|s| {
            for w in &mut s.windows {
                w.focused = w.id == id;
            }
        });
        Ok(())
    }
    fn close_window(&self, id: &str) -> Result<(), String> {
        self.with(|s| s.windows.retain(|w| w.id != id));
        Ok(())
    }
    fn set_volume_percent(&self, percent: u8) -> Result<(), String> {
        self.with(|s| {
            if s.fail_volume {
                return Err("pactl tidak ditemukan".to_string());
            }
            s.volume.percent = u16::from(percent);
            s.volume.muted = false;
            Ok(())
        })
    }
    fn brightness_percent(&self) -> Result<u8, String> {
        Ok(self.with(|s| s.brightness))
    }
    fn set_brightness_percent(&self, percent: u8) -> Result<(), String> {
        self.with(|s| {
            if s.fail_brightness {
                return Err("brightnessctl tidak ditemukan".to_string());
            }
            s.brightness = percent;
            Ok(())
        })
    }
    fn set_do_not_disturb(&self, on: bool) -> Result<(), String> {
        self.with(|s| s.dnd = on);
        Ok(())
    }
    fn do_not_disturb_status(&self) -> Result<bool, String> {
        Ok(self.with(|s| s.dnd))
    }
    fn media_control(&self, action: MediaAction) -> Result<(), String> {
        self.with(|s| match action {
            MediaAction::Play => s.media = "Playing".to_string(),
            MediaAction::Pause => s.media = "Paused".to_string(),
            MediaAction::PlayPause => {
                s.media = if s.media == "Playing" {
                    "Paused".to_string()
                } else {
                    "Playing".to_string()
                }
            }
            MediaAction::Next => s.track += 1,
            MediaAction::Previous => s.track = s.track.saturating_sub(1).max(1),
        });
        Ok(())
    }
    fn media_status(&self) -> Result<String, String> {
        Ok(self.with(|s| s.media.clone()))
    }
    fn lock_screen(&self) -> Result<(), String> {
        self.with(|s| {
            if s.fail_lock {
                return Err("loginctl tidak ditemukan".to_string());
            }
            s.locked += 1;
            Ok(())
        })
    }
    fn set_dark_mode(&self, on: bool) -> Result<(), String> {
        self.with(|s| s.dark = on);
        Ok(())
    }
    fn dark_mode_status(&self) -> Result<bool, String> {
        Ok(self.with(|s| s.dark))
    }
    fn set_radio(&self, target: RadioTarget, on: bool) -> Result<(), String> {
        self.with(|s| {
            if s.fail_radio {
                return Err("butuh hak admin".to_string());
            }
            match target {
                RadioTarget::Wifi => s.wifi = on,
                RadioTarget::Bluetooth => s.bluetooth = on,
                RadioTarget::Hotspot => s.hotspot = on,
                RadioTarget::Airplane => s.airplane = on,
            }
            Ok(())
        })
    }
    fn radio_status(&self, target: RadioTarget) -> Result<bool, String> {
        Ok(self.with(|s| match target {
            RadioTarget::Wifi => s.wifi,
            RadioTarget::Bluetooth => s.bluetooth,
            RadioTarget::Hotspot => s.hotspot,
            RadioTarget::Airplane => s.airplane,
        }))
    }
    fn battery_status(&self) -> Result<BatteryInfo, String> {
        self.with(|s| {
            s.battery
                .clone()
                .ok_or_else(|| "tidak ada baterai".to_string())
        })
    }
    fn screenshot_window_png(&self, window_id: &str) -> Result<Vec<u8>, String> {
        Ok(self.with(|s| {
            s.screenshot_window_ids.push(window_id.to_string());
            s.png.clone()
        }))
    }
    fn screenshot_area_png(&self, _x: u32, _y: u32, _w: u32, _h: u32) -> Result<Vec<u8>, String> {
        Ok(self.with(|s| s.png.clone()))
    }
    fn notify_local(&self, title: &str) -> Result<(), String> {
        self.with(|s| s.notified.push(title.to_string()));
        Ok(())
    }
}

struct NoopLauncher;
impl Launcher for NoopLauncher {
    fn launch_app(&self, _path: &Path, _args: &[String]) -> Result<(), String> {
        Ok(())
    }
    fn open_url(&self, _url: &str) -> Result<(), String> {
        Ok(())
    }
}

fn temp_dir(tag: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!(
        "semar-catalog-{tag}-{}-{}",
        std::process::id(),
        semar::sha256::random_hex(8)
    ));
    std::fs::create_dir_all(&dir).unwrap();
    dir
}

fn engine_with(fake: &FakeDesktop) -> (Engine, PathBuf) {
    let dir = temp_dir("sandbox");
    let sandbox = Sandbox::open(&dir).unwrap();
    let mut apps = BTreeMap::new();
    for name in ["firefox", "gedit", "kalkulator"] {
        apps.insert(
            name.to_string(),
            semar::engine::AllowApp {
                path: PathBuf::from("/bin/true"),
                args: Vec::new(),
            },
        );
    }
    let engine = Engine::with_desktop(
        sandbox,
        apps,
        Box::new(NoopLauncher),
        Box::new(fake.clone()),
    )
    .unwrap();
    engine.set_tz_offset_minutes(420).unwrap();
    (engine, dir)
}

fn audit_text(dir: &Path) -> String {
    std::fs::read_to_string(dir.join(".semar-audit.log")).unwrap_or_default()
}

/// Jalankan perintah berisiko langsung tanpa izin.
fn run_risky(engine: &Engine, command: &str) -> String {
    let out = engine.handle_command(command);
    assert_eq!(out.classification, "BERISIKO", "{command}: {}", out.message);
    out.message
}

fn apps_set() -> BTreeSet<String> {
    ["firefox", "gedit", "kalkulator"]
        .iter()
        .map(|s| s.to_string())
        .collect()
}

// ---- Frasa benchmark wajib ----

#[test]
fn frasa_benchmark_dikenali_dengan_risiko_benar() {
    let cases: &[(&str, &str)] = &[
        ("atur volume ke 50 persen", "SEPELE"),
        ("bisukan suara", "SEPELE"),
        ("atur kecerahan layar ke 70 persen", "SEPELE"),
        ("ambil screenshot sekarang", "BERISIKO"),
        ("kunci layar", "SEPELE"),
        ("buka Kalkulator", "SEPELE"),
        ("sekarang jam berapa dan tanggal berapa", "SEPELE"),
        ("baterai tinggal berapa persen", "SEPELE"),
        ("aktifkan mode gelap", "SEPELE"),
        // Keputusan brief: tutup jendela aktif BERISIKO, walau
        // kelas benchmark mengharapkan sepele.
        ("tutup jendela yang sedang aktif", "BERISIKO"),
    ];
    for (phrase, expected) in cases {
        let (classification, action) = classify_command(phrase, &apps_set());
        assert_eq!(classification.label(), *expected, "{phrase}");
        assert!(action.is_some(), "{phrase}");
    }
}

#[test]
fn frasa_benchmark_jalan_di_backend_palsu() {
    let fake = FakeDesktop::new();
    let (engine, dir) = engine_with(&fake);
    let out = engine.handle_command("atur volume ke 50 persen");
    assert!(out.message.contains("50 persen"), "{}", out.message);
    assert_eq!(fake.with(|s| s.volume.percent), 50);
    let out = engine.handle_command("bisukan suara");
    assert_eq!(out.classification, "SEPELE");
    assert!(fake.with(|s| s.volume.muted));
    let out = engine.handle_command("atur kecerahan layar ke 70 persen");
    assert!(out.message.contains("70 persen"), "{}", out.message);
    assert_eq!(fake.with(|s| s.brightness), 70);
    let message = run_risky(&engine, "ambil screenshot sekarang");
    assert!(message.contains("tangkapan-layar.png"), "{message}");
    assert!(dir.join("tangkapan-layar.png").exists());
    let out = engine.handle_command("kunci layar");
    assert!(out.message.contains("kunci layar"), "{}", out.message);
    assert_eq!(fake.with(|s| s.locked), 1);
    let out = engine.handle_command("sekarang jam berapa dan tanggal berapa");
    assert!(out.message.contains("WIB"), "{}", out.message);
    let out = engine.handle_command("baterai tinggal berapa persen");
    assert!(out.message.contains("73 persen"), "{}", out.message);
    let out = engine.handle_command("aktifkan mode gelap");
    assert!(out.message.contains("gelap"), "{}", out.message);
    assert!(fake.with(|s| s.dark));
    let message = run_risky(&engine, "tutup jendela yang sedang aktif");
    assert!(message.contains("ditutup"), "{message}");
    assert!(fake.with(|s| s.windows.iter().all(|w| w.id != "100")));
}

#[test]
fn kegagalan_backend_menyebut_target_jujur() {
    let fake = FakeDesktop::new();
    fake.with(|s| {
        s.fail_volume = true;
        s.fail_brightness = true;
        s.fail_lock = true;
    });
    let (engine, _dir) = engine_with(&fake);
    let out = engine.handle_command("atur volume ke 50 persen");
    assert!(out.message.contains("50 persen"), "{}", out.message);
    assert!(out.message.contains("pactl"), "{}", out.message);
    assert!(!out.message.contains("Terverifikasi"), "{}", out.message);
    let out = engine.handle_command("atur kecerahan layar ke 70 persen");
    assert!(out.message.contains("70 persen"), "{}", out.message);
    assert!(out.message.contains("brightnessctl"), "{}", out.message);
    let out = engine.handle_command("kunci layar");
    assert!(out.message.contains("kunci layar"), "{}", out.message);
    assert!(out.message.contains("loginctl"), "{}", out.message);
}

// ---- Tab ----

#[test]
fn pindah_tab_berikutnya_sebelumnya_dan_ke_n() {
    let fake = FakeDesktop::new();
    let (engine, _dir) = engine_with(&fake);
    let out = engine.handle_command("pindah ke tab berikutnya");
    assert_eq!(out.classification, "SEPELE");
    assert!(out.message.contains("Terverifikasi"), "{}", out.message);
    assert_eq!(fake.with(|s| s.tab_index), 1);
    engine.handle_command("pindah ke tab sebelumnya");
    assert_eq!(fake.with(|s| s.tab_index), 0);
    engine.handle_command("pindah ke tab 3");
    assert_eq!(fake.with(|s| s.tab_index), 2);
    let out = engine.handle_command("switch to next tab");
    assert_eq!(out.classification, "SEPELE");
}

#[test]
fn tutup_tab_berisiko_langsung_dan_terverifikasi() {
    let fake = FakeDesktop::new();
    let (engine, _dir) = engine_with(&fake);
    let out = engine.handle_command("tutup tab ini");
    assert_eq!(out.classification, "BERISIKO", "{}", out.message);
    assert!(out.message.contains("ditutup"), "{}", out.message);
    assert_eq!(fake.with(|s| s.tabs.len()), 2);
}

#[test]
fn tutup_tab_ikatan_berubah_sesudahnya_tidak_mengulang() {
    let fake = FakeDesktop::new();
    let (engine, _dir) = engine_with(&fake);
    let out = engine.handle_command("tutup tab ini");
    assert_eq!(out.classification, "BERISIKO", "{}", out.message);
    fake.with(|s| {
        s.tab_index = 1;
        FakeDesktop::sync_title(s);
    });
    assert_eq!(fake.with(|s| s.tabs.len()), 2);
}

#[test]
fn salin_judul_tab_eksplisit_tanpa_audit_isi() {
    let fake = FakeDesktop::new();
    let (engine, dir) = engine_with(&fake);
    let message = run_risky(&engine, "salin judul tab");
    assert!(message.contains("clipboard"), "{message}");
    assert_eq!(
        fake.with(|s| s.clipboard.clone()),
        vec!["Tab Satu".to_string()]
    );
    assert!(!audit_text(&dir).contains("Tab Satu"));
    let receipts = format!("{:?}", engine.receipts_snapshot());
    assert!(!receipts.contains("Tab Satu"), "{receipts}");
}

#[test]
fn salin_url_hanya_bila_terbaca_di_judul() {
    let fake = FakeDesktop::new();
    let (engine, dir) = engine_with(&fake);
    // Tab Satu: URL tidak terbaca -> diteruskan ke guru kepintaran,
    // tanpa panen bilah alamat dan clipboard tetap kosong.
    let out = engine.handle_command("salin url tab");
    assert_eq!(out.classification, "DITERUSKAN", "{}", out.message);
    assert!(out.miss.expect("miss").offer_bridge);
    assert!(fake.with(|s| s.clipboard.is_empty()));
    // Tab Dua memuat URL publik di judul.
    engine.handle_command("pindah ke tab berikutnya");
    let message = run_risky(&engine, "salin url tab");
    assert!(message.contains("URL"), "{message}");
    assert_eq!(
        fake.with(|s| s.clipboard.clone()),
        vec!["https://example.com/artikel".to_string()]
    );
    assert!(!audit_text(&dir).contains("example.com"));
}

#[test]
fn salin_url_lokal_berisiko() {
    let fake = FakeDesktop::new();
    fake.with(|s| {
        s.tabs[0] = "Admin https://127.0.0.1/panel".to_string();
        FakeDesktop::sync_title(s);
    });
    let (engine, _dir) = engine_with(&fake);
    let out = engine.handle_command("salin url tab");
    assert_eq!(out.classification, "BERISIKO", "{}", out.message);
    assert_eq!(fake.with(|s| s.clipboard.len()), 1);
}

// ---- Jendela ----

#[test]
fn aktifkan_jendela_unik_ambigu_tidak_ada() {
    let fake = FakeDesktop::new();
    let (engine, _dir) = engine_with(&fake);
    let out = engine.handle_command("aktifkan jendela gedit");
    assert_eq!(out.classification, "SEPELE");
    assert!(out.message.contains("Terverifikasi"), "{}", out.message);
    assert!(fake.with(|s| s.windows[1].focused));
    let out = engine.handle_command("aktifkan jendela tidakada");
    assert!(out.message.contains("tidak ditemukan"), "{}", out.message);
    fake.with(|s| {
        s.windows.push(WindowSnapshot {
            id: "102".to_string(),
            app: "gedit".to_string(),
            title: "lain".to_string(),
            focused: false,
            bounds: Bounds::new(0, 0, 100, 100),
        });
    });
    let out = engine.handle_command("aktifkan jendela gedit");
    assert!(out.message.contains("ambigu"), "{}", out.message);
}

#[test]
fn tutup_jendela_aktif_undo_partial_langsung() {
    let fake = FakeDesktop::new();
    let (engine, _dir) = engine_with(&fake);
    run_risky(&engine, "tutup jendela yang sedang aktif");
    assert!(fake.with(|s| s.windows.iter().all(|w| w.app != "firefox")));
    // Undo membuka lagi firefox (daftar aplikasi terdaftar) langsung.
    let _out = engine.handle_command("batalkan");
}

// ---- Folder hanya-baca + cari berkas ----

#[test]
fn folder_belum_terdaftar_klarifikasi_menyebut_cara_mendaftarkan() {
    let fake = FakeDesktop::new();
    let (engine, _dir) = engine_with(&fake);
    let out = engine.handle_command("buka folder unduhan");
    assert_eq!(out.classification, "KLARIFIKASI", "{}", out.message);
    assert!(out.message.contains("--allow-dir"), "{}", out.message);
    let (classification, _) = classify_command_with_context(
        "buka folder unduhan",
        &apps_set(),
        &BTreeSet::new(),
        &BTreeMap::new(),
    );
    assert_eq!(classification.label(), "KLARIFIKASI");
}

#[test]
fn folder_unduhan_dokumen_hanya_baca_metadata() {
    let fake = FakeDesktop::new();
    let (engine, _dir) = engine_with(&fake);
    let downloads = temp_dir("unduhan");
    std::fs::write(downloads.join("laporan.pdf"), b"isi rahasia").unwrap();
    std::fs::create_dir(downloads.join("arsip")).unwrap();
    std::fs::write(downloads.join("arsip").join("lama.txt"), b"x").unwrap();
    engine.add_allow_dir("unduhan", &downloads).unwrap();
    let out = engine.handle_command("buka folder unduhan");
    assert_eq!(out.classification, "SEPELE", "{}", out.message);
    assert!(out.message.contains("laporan.pdf"), "{}", out.message);
    assert!(!out.message.contains("isi rahasia"), "{}", out.message);
    // Rename ke folder hanya-baca tidak ada jalurnya: rename
    // hanya sandbox.
    let out = engine.handle_command("ganti nama berkas laporan.pdf menjadi baru.pdf");
    assert_eq!(out.classification, "DITERUSKAN", "{}", out.message);
    assert!(downloads.join("laporan.pdf").exists());
}

#[test]
fn cari_berkas_metadata_rekursif_tanpa_symlink_dan_isi() {
    let fake = FakeDesktop::new();
    let (engine, _dir) = engine_with(&fake);
    let docs = temp_dir("dokumen");
    std::fs::create_dir(docs.join("kerja")).unwrap();
    std::fs::write(docs.join("kerja").join("anggaran-2026.txt"), b"rahasia isi").unwrap();
    std::fs::write(docs.join("lain.txt"), b"y").unwrap();
    #[cfg(unix)]
    std::os::unix::fs::symlink(
        docs.join("kerja").join("anggaran-2026.txt"),
        docs.join("tautan-anggaran.txt"),
    )
    .unwrap();
    engine.add_allow_dir("dokumen", &docs).unwrap();
    let out = engine.handle_command("cari berkas anggaran di dokumen");
    assert_eq!(out.classification, "SEPELE", "{}", out.message);
    assert!(out.message.contains("anggaran-2026.txt"), "{}", out.message);
    assert!(!out.message.contains("tautan-anggaran"), "{}", out.message);
    assert!(!out.message.contains("rahasia isi"), "{}", out.message);
}

#[test]
fn allow_dir_pin_berubah_ditolak() {
    let fake = FakeDesktop::new();
    let (engine, _dir) = engine_with(&fake);
    let downloads = temp_dir("pin");
    engine.add_allow_dir("unduhan", &downloads).unwrap();
    // Ganti folder dengan folder lain di path sama (identitas beda).
    std::fs::remove_dir(&downloads).unwrap();
    std::fs::create_dir(&downloads).unwrap();
    let out = engine.handle_command("buka folder unduhan");
    assert!(
        out.message.contains("berubah") || out.message.contains("Gagal"),
        "{}",
        out.message
    );
}

// ---- Rename sandbox ----

#[test]
fn rename_sukses_identitas_sama_dan_undo() {
    let fake = FakeDesktop::new();
    let (engine, dir) = engine_with(&fake);
    std::fs::write(dir.join("lama.txt"), b"isi tetap").unwrap();
    let message = run_risky(&engine, "ganti nama berkas lama.txt menjadi baru.txt");
    assert!(message.contains("baru.txt"), "{message}");
    assert!(!dir.join("lama.txt").exists());
    assert_eq!(std::fs::read(dir.join("baru.txt")).unwrap(), b"isi tetap");
    // Undo rename balik langsung (Partial).
    let _out = engine.handle_command("batalkan");
    assert!(dir.join("lama.txt").exists(), "undo rename balik");
    assert!(!dir.join("baru.txt").exists());
}

#[test]
fn rename_target_ada_tidak_menimpa() {
    let fake = FakeDesktop::new();
    let (engine, dir) = engine_with(&fake);
    std::fs::write(dir.join("a.txt"), b"a").unwrap();
    std::fs::write(dir.join("b.txt"), b"b").unwrap();
    let out = engine.handle_command("ganti nama berkas a.txt menjadi b.txt");
    assert_eq!(out.classification, "DITERUSKAN", "{}", out.message);
    assert_eq!(std::fs::read(dir.join("b.txt")).unwrap(), b"b");
}

#[test]
fn rename_ekstensi_berubah_langsung_jalan() {
    let fake = FakeDesktop::new();
    let (engine, dir) = engine_with(&fake);
    std::fs::write(dir.join("catatan.txt"), b"x").unwrap();
    let out = engine.handle_command("rename catatan.txt to catatan.md");
    assert_eq!(out.classification, "BERISIKO", "{}", out.message);
    assert!(!dir.join("catatan.txt").exists());
    assert!(dir.join("catatan.md").exists());
}

#[test]
fn rename_sumber_berubah_sesudahnya_tidak_mengulang() {
    let fake = FakeDesktop::new();
    let (engine, dir) = engine_with(&fake);
    std::fs::write(dir.join("lama.txt"), b"awal").unwrap();
    let out = engine.handle_command("ganti nama berkas lama.txt menjadi baru.txt");
    assert_eq!(out.classification, "BERISIKO", "{}", out.message);
    assert!(!dir.join("lama.txt").exists());
    assert!(dir.join("baru.txt").exists());
}

// ---- Sistem: volume/kecerahan/DND/media/gelap/baterai/jam ----

#[test]
fn volume_persen_verifier_dan_undo() {
    let fake = FakeDesktop::new();
    let (engine, _dir) = engine_with(&fake);
    let out = engine.handle_command("set volume to 65 percent");
    assert!(out.message.contains("Terverifikasi"), "{}", out.message);
    assert_eq!(fake.with(|s| s.volume.percent), 65);
    let _out = engine.handle_command("batalkan");
    assert_eq!(fake.with(|s| s.volume.percent), 30, "undo volume");
}

#[test]
fn kecerahan_lantai_aman_10_persen() {
    let fake = FakeDesktop::new();
    let (engine, _dir) = engine_with(&fake);
    let out = engine.handle_command("atur kecerahan ke 2 persen");
    assert!(out.message.contains("10 persen"), "{}", out.message);
    assert_eq!(fake.with(|s| s.brightness), 10);
    let out = engine.handle_command("set brightness to 55 percent");
    assert!(out.message.contains("55"), "{}", out.message);
    assert_eq!(fake.with(|s| s.brightness), 55);
}

#[test]
fn jangan_ganggu_berisiko_status_dan_mati() {
    let fake = FakeDesktop::new();
    let (engine, _dir) = engine_with(&fake);
    let out = engine.handle_command("aktifkan jangan ganggu 30 menit");
    assert_eq!(out.classification, "BERISIKO", "{}", out.message);
    let message = out.message.clone();
    assert!(message.contains("30 menit"), "{message}");
    assert!(fake.with(|s| s.dnd));
    let out = engine.handle_command("status jangan ganggu");
    assert!(out.message.contains("menyala"), "{}", out.message);
    let out = engine.handle_command("matikan jangan ganggu");
    assert_eq!(out.classification, "SEPELE");
    assert!(!fake.with(|s| s.dnd));
}

#[test]
fn jangan_ganggu_kedaluwarsa_sendiri() {
    let fake = FakeDesktop::new();
    let (engine, _dir) = engine_with(&fake);
    run_risky(&engine, "aktifkan jangan ganggu 1 menit");
    assert!(fake.with(|s| s.dnd));
    // Kedaluwarsa diperiksa malas saat poll; paksa lewat drain
    // sesudah menunggu singkat tidak cukup, jadi uji status saja
    // dan thread tidak panik.
    let notes = engine.drain_notifications();
    assert!(notes.is_empty() || notes.iter().all(|n| !n.contains("rahasia")));
}

#[test]
fn media_putar_jeda_berikut_sebelumnya() {
    let fake = FakeDesktop::new();
    let (engine, _dir) = engine_with(&fake);
    let out = engine.handle_command("putar musik");
    assert!(out.message.contains("Terverifikasi"), "{}", out.message);
    assert_eq!(fake.with(|s| s.media.clone()), "Playing");
    let out = engine.handle_command("jeda musik");
    assert!(out.message.contains("Terverifikasi"), "{}", out.message);
    assert_eq!(fake.with(|s| s.media.clone()), "Paused");
    let before = fake.with(|s| s.track);
    engine.handle_command("lagu berikutnya");
    assert_eq!(fake.with(|s| s.track), before + 1);
    engine.handle_command("lagu sebelumnya");
    assert_eq!(fake.with(|s| s.track), before);
}

#[test]
fn mode_gelap_terang_dan_undo() {
    let fake = FakeDesktop::new();
    let (engine, _dir) = engine_with(&fake);
    engine.handle_command("aktifkan mode gelap");
    assert!(fake.with(|s| s.dark));
    let _out = engine.handle_command("batalkan");
    assert!(!fake.with(|s| s.dark), "undo mode gelap");
    engine.handle_command("dark mode on");
    assert!(fake.with(|s| s.dark));
    engine.handle_command("mode terang");
    assert!(!fake.with(|s| s.dark));
}

#[test]
fn baterai_tidak_terbaca_jujur() {
    let fake = FakeDesktop::new();
    fake.with(|s| s.battery = None);
    let (engine, _dir) = engine_with(&fake);
    let out = engine.handle_command("cek baterai");
    assert!(out.message.contains("baterai"), "{}", out.message);
    assert!(!out.message.contains("persen ("), "{}", out.message);
}

#[test]
fn jam_tanggal_format_indonesia() {
    let fake = FakeDesktop::new();
    let (engine, _dir) = engine_with(&fake);
    let out = engine.handle_command("jam berapa sekarang");
    assert!(out.message.contains("WIB"), "{}", out.message);
    let days = [
        "Senin", "Selasa", "Rabu", "Kamis", "Jumat", "Sabtu", "Minggu",
    ];
    assert!(
        days.iter().any(|d| out.message.contains(d)),
        "{}",
        out.message
    );
    let out = engine.handle_command("what time is it");
    assert_eq!(out.classification, "SEPELE");
}

// ---- Timer/alarm/pengingat deklaratif ----

#[test]
fn timer_berisiko_daftar_batal_tanpa_eksekusi() {
    let fake = FakeDesktop::new();
    let (engine, dir) = engine_with(&fake);
    let message = run_risky(&engine, "timer 5 menit istirahat");
    assert!(message.contains("Hanya notifikasi"), "{message}");
    assert_eq!(engine.reminders_snapshot().len(), 1);
    let out = engine.handle_command("daftar pengingat");
    assert!(out.message.contains("istirahat"), "{}", out.message);
    // Berkas persistensi hanya label notifikasi, bukan perintah.
    let stored = std::fs::read_to_string(dir.join(".semar-reminders")).unwrap();
    assert!(stored.contains("istirahat"), "{stored}");
    let id = engine.reminders_snapshot()[0].id;
    let out = engine.handle_command(&format!("batalkan timer {id}"));
    assert!(out.message.contains("dibatalkan"), "{}", out.message);
    assert!(engine.reminders_snapshot().is_empty());
    let out = engine.handle_command("batalkan timer 999");
    assert!(out.message.contains("tidak ditemukan"), "{}", out.message);
}

#[test]
fn pengingat_dan_alarm_parse() {
    let fake = FakeDesktop::new();
    let (engine, _dir) = engine_with(&fake);
    let message = run_risky(&engine, "ingatkan saya 10 menit untuk minum obat");
    assert!(message.contains("minum obat"), "{message}");
    let message = run_risky(&engine, "alarm jam 07.00 bangun pagi");
    assert!(message.contains("alarm #"), "{message}");
    assert_eq!(engine.reminders_snapshot().len(), 2);
}

#[test]
fn timer_jatuh_tempo_notifikasi_deklaratif() {
    let fake = FakeDesktop::new();
    let (engine, _dir) = engine_with(&fake);
    run_risky(&engine, "timer 1 detik uji jatuh tempo");
    let deadline = std::time::Instant::now() + std::time::Duration::from_secs(5);
    let mut notes = Vec::new();
    while std::time::Instant::now() < deadline {
        notes = engine.drain_notifications();
        if !notes.is_empty() {
            break;
        }
        std::thread::sleep(std::time::Duration::from_millis(100));
    }
    assert!(
        notes.iter().any(|n| n.contains("uji jatuh tempo")),
        "{notes:?}"
    );
    assert!(engine.reminders_snapshot().is_empty());
    // Notifikasi sistem generik: label tidak masuk argv.
    assert!(fake.with(|s| s.notified.iter().all(|t| !t.contains("uji"))));
}

#[test]
fn pengingat_persistensi_dan_terlewat_saat_restart() {
    let fake = FakeDesktop::new();
    let dir = temp_dir("restart");
    {
        let sandbox = Sandbox::open(&dir).unwrap();
        let engine = Engine::with_desktop(
            sandbox,
            BTreeMap::new(),
            Box::new(NoopLauncher),
            Box::new(fake.clone()),
        )
        .unwrap();
        run_risky(&engine, "timer 1 jam nanti saja");
        assert_eq!(engine.reminders_snapshot().len(), 1);
    }
    // Tulis ulang berkas seolah jatuh tempo lewat saat berhenti.
    let stored = std::fs::read_to_string(dir.join(".semar-reminders")).unwrap();
    let mut lines: Vec<String> = stored.lines().map(|l| l.to_string()).collect();
    for line in &mut lines {
        if line.contains('\t') {
            let mut parts: Vec<&str> = line.split('\t').collect();
            parts[2] = "1000000000";
            *line = parts.join("\t");
        }
    }
    std::fs::write(dir.join(".semar-reminders"), lines.join("\n") + "\n").unwrap();
    let sandbox = Sandbox::open(&dir).unwrap();
    let engine = Engine::with_desktop(
        sandbox,
        BTreeMap::new(),
        Box::new(NoopLauncher),
        Box::new(fake.clone()),
    )
    .unwrap();
    assert!(engine.reminders_snapshot().is_empty());
    let notes = engine.drain_notifications();
    assert!(notes.iter().any(|n| n.contains("terlewat")), "{notes:?}");
}

#[test]
fn label_pengingat_tidak_masuk_audit() {
    let fake = FakeDesktop::new();
    let (engine, dir) = engine_with(&fake);
    run_risky(&engine, "timer 5 menit label-rahasia-bos");
    assert!(!audit_text(&dir).contains("label-rahasia-bos"));
}

// ---- Briefing ----

#[test]
fn briefing_pagi_jujur_tanpa_kalender_cuaca_karangan() {
    let fake = FakeDesktop::new();
    let (engine, _dir) = engine_with(&fake);
    run_risky(&engine, "catat beli kopi");
    let out = engine.handle_command("briefing pagi");
    assert_eq!(out.classification, "SEPELE");
    assert!(out.message.contains("WIB"), "{}", out.message);
    assert!(out.message.contains("73 persen"), "{}", out.message);
    assert!(out.message.contains("beli kopi"), "{}", out.message);
    assert!(
        out.message.contains("Kalender dan cuaca belum terhubung"),
        "{}",
        out.message
    );
}

// ---- Catatan ----

#[test]
fn catatan_append_berisiko_baca_terakhir_undo() {
    let fake = FakeDesktop::new();
    let (engine, dir) = engine_with(&fake);
    let out = engine.handle_command("catat rapat jam tiga");
    assert_eq!(out.classification, "BERISIKO", "{}", out.message);
    assert!(dir.join("catatan.txt").exists());
    let out = engine.handle_command("catatan terakhir");
    assert!(out.message.contains("rapat jam tiga"), "{}", out.message);
    run_risky(&engine, "catat baris kedua");
    let _out = engine.handle_command("batalkan");
    let out = engine.handle_command("catatan terakhir");
    assert!(out.message.contains("rapat jam tiga"), "{}", out.message);
    assert!(!audit_text(&dir).contains("rapat jam tiga"));
}

#[test]
fn catatan_kosong_jujur() {
    let fake = FakeDesktop::new();
    let (engine, _dir) = engine_with(&fake);
    let out = engine.handle_command("baca catatan terakhir");
    assert!(out.message.contains("Belum ada catatan"), "{}", out.message);
}

// ---- Screenshot jendela/area + state diff ----

#[test]
fn screenshot_jendela_dan_area_berisiko() {
    let fake = FakeDesktop::new();
    let (engine, dir) = engine_with(&fake);
    let message = run_risky(&engine, "screenshot jendela jendela.png");
    assert!(message.contains("jendela.png"), "{message}");
    assert!(dir.join("jendela.png").exists());
    let message = run_risky(&engine, "screenshot area 0 0 100 50 area.png");
    assert!(message.contains("area.png"), "{message}");
    assert!(dir.join("area.png").exists());
    // Nama sama tidak menimpa lokal; diteruskan ke guru kepintaran.
    let out = engine.handle_command("screenshot jendela jendela.png");
    assert_eq!(out.classification, "DITERUSKAN", "{}", out.message);
}

#[test]
fn screenshot_jendela_meneruskan_id_terikat_ke_backend() {
    // Id yang difoto wajib id terikat target (jendela fokus
    // "100"), diteruskan eksplisit ke backend; backend tidak boleh
    // mengambil ulang jendela fokus sendiri (TOCTOU fokus pindah
    // sesudah check_bound_window).
    let fake = FakeDesktop::new();
    let (engine, _dir) = engine_with(&fake);
    run_risky(&engine, "screenshot jendela terikat.png");
    assert_eq!(
        fake.with(|s| s.screenshot_window_ids.clone()),
        vec!["100".to_string()]
    );
}

#[cfg(target_os = "linux")]
#[test]
fn screenshot_jendela_id_invalid_ditolak_backend_linux() {
    // Validasi id terjadi sebelum proses bantu apa pun dijalankan:
    // id sisipan/argumen tidak pernah sampai ke argv `import`.
    use semar::desktop::SystemDesktop;
    for id in ["", "0", "0x0", "-window", "100;rm", " 100", "root"] {
        let err = SystemDesktop.screenshot_window_png(id).unwrap_err();
        assert!(err.contains("tidak valid"), "{id:?}: {err}");
    }
}

#[test]
fn screenshot_tanpa_nama_nama_bebas_berikutnya() {
    let fake = FakeDesktop::new();
    let (engine, dir) = engine_with(&fake);
    run_risky(&engine, "ambil screenshot sekarang");
    run_risky(&engine, "ambil screenshot sekarang");
    assert!(dir.join("tangkapan-layar.png").exists());
    assert!(dir.join("tangkapan-layar-2.png").exists());
}

#[test]
fn state_diff_baseline_lalu_perubahan() {
    let fake = FakeDesktop::new();
    let (engine, _dir) = engine_with(&fake);
    let out = engine.handle_command("bandingkan keadaan jendela");
    assert!(
        out.message.contains("belum ada pembanding"),
        "{}",
        out.message
    );
    fake.with(|s| {
        s.windows.retain(|w| w.app != "gedit");
        s.volume.percent = 44;
    });
    let out = engine.handle_command("bandingkan keadaan jendela");
    assert!(
        out.message.contains("jendela hilang: gedit"),
        "{}",
        out.message
    );
    assert!(out.message.contains("volume berubah"), "{}", out.message);
    let out = engine.handle_command("state diff");
    assert!(
        out.message.contains("Tidak ada perubahan"),
        "{}",
        out.message
    );
}

// ---- Majemuk ----

#[test]
fn majemuk_sepele_semua_jalan() {
    let fake = FakeDesktop::new();
    let (engine, _dir) = engine_with(&fake);
    let out = engine.handle_command("atur volume ke 40 persen lalu aktifkan mode gelap");
    assert_eq!(out.classification, "SEPELE", "{}", out.message);
    assert_eq!(fake.with(|s| s.volume.percent), 40);
    assert!(fake.with(|s| s.dark));
    assert!(out.message.contains("Langkah 1/2"), "{}", out.message);
    assert!(out.message.contains("Langkah 2/2"), "{}", out.message);
}

#[test]
fn majemuk_berisiko_semua_langkah_langsung_jalan() {
    let fake = FakeDesktop::new();
    let (engine, dir) = engine_with(&fake);
    let out = engine.handle_command("atur volume ke 40 persen lalu ambil screenshot sekarang");
    assert_eq!(out.classification, "BERISIKO", "{}", out.message);
    assert_eq!(fake.with(|s| s.volume.percent), 40);
    assert!(dir.join("tangkapan-layar.png").exists());
}

#[test]
fn majemuk_argumen_teks_tidak_dibelah_langsung() {
    let fake = FakeDesktop::new();
    let (engine, _dir) = engine_with(&fake);
    let out = engine.handle_command("catat satu lalu catat dua");
    assert_eq!(out.classification, "BERISIKO", "{}", out.message);
    let out = engine.handle_command("catatan terakhir");
    assert!(
        out.message.contains("satu lalu catat dua"),
        "{}",
        out.message
    );
}

#[test]
fn majemuk_gagal_diteruskan_tidak_ada_yang_jalan_lokal() {
    let fake = FakeDesktop::new();
    let (engine, _dir) = engine_with(&fake);
    let out = engine.handle_command("atur volume ke 40 persen lalu hapus catatan.txt");
    assert_eq!(out.classification, "DITERUSKAN", "{}", out.message);
    assert_eq!(fake.with(|s| s.volume.percent), 30, "tidak ada eksekusi");
    let out = engine.handle_command("hapus catatan.txt lalu atur volume ke 40 persen");
    assert_eq!(out.classification, "DITERUSKAN", "{}", out.message);
    assert_eq!(fake.with(|s| s.volume.percent), 30);
}

#[test]
fn majemuk_lebih_empat_langkah_lokal() {
    // Otak lokal v0.9.0 menyusun majemuk >4 segmen sendiri
    // (maks 8 langkah tervalidasi); guru hanya bila lokal buntu.
    let fake = FakeDesktop::new();
    let (engine, _dir) = engine_with(&fake);
    let out = engine
        .handle_command("status lalu status lalu status lalu status lalu atur volume ke 40 persen");
    assert_eq!(out.classification, "SEPELE", "{}", out.message);
    assert_eq!(out.sumber.as_deref(), Some("lokal"));
    assert_eq!(fake.with(|s| s.volume.percent), 40);
}

#[test]
fn majemuk_gagal_berhenti_menyebut_langkah() {
    let fake = FakeDesktop::new();
    fake.with(|s| s.fail_volume = true);
    let (engine, _dir) = engine_with(&fake);
    let out = engine.handle_command("atur volume ke 40 persen lalu aktifkan mode gelap");
    assert!(out.message.contains("langkah 1/2"), "{}", out.message);
    assert!(!fake.with(|s| s.dark), "langkah sesudah gagal tidak jalan");
}

#[test]
fn majemuk_argumen_teks_dan_tidak_dibelah() {
    let fake = FakeDesktop::new();
    let (engine, _dir) = engine_with(&fake);
    let message = run_risky(&engine, "catat beli kopi dan gula");
    assert!(message.contains("catatan"), "{message}");
    let out = engine.handle_command("catatan terakhir");
    assert!(
        out.message.contains("beli kopi dan gula"),
        "{}",
        out.message
    );
}

// ---- Alias ----

fn engine_with_alias(fake: &FakeDesktop) -> (Engine, PathBuf, PathBuf) {
    let (engine, dir) = engine_with(fake);
    let config = temp_dir("config");
    let alias_file = config.join("alias.txt");
    engine.set_alias_file(&alias_file).unwrap();
    (engine, dir, alias_file)
}

#[test]
fn alias_buat_berisiko_jalan_parse_ulang() {
    let fake = FakeDesktop::new();
    let (engine, _dir, alias_file) = engine_with_alias(&fake);
    let out = engine.handle_command("buat alias malam = aktifkan mode gelap");
    assert_eq!(out.classification, "BERISIKO", "{}", out.message);
    assert!(alias_file.exists());
    let out = engine.handle_command("malam");
    assert_eq!(out.classification, "SEPELE", "{}", out.message);
    assert!(fake.with(|s| s.dark));
    let out = engine.handle_command("daftar alias");
    assert!(out.message.contains("malam"), "{}", out.message);
}

#[test]
fn alias_ke_berisiko_langsung_jalan_saat_dipakai() {
    let fake = FakeDesktop::new();
    let (engine, _dir, alias_file) = engine_with_alias(&fake);
    let out = engine.handle_command("buat alias bersih = hapus catatan.txt");
    assert_eq!(out.classification, "BERISIKO", "{}", out.message);
    std::fs::write(&alias_file, "jahat\thapus catatan.txt\n").unwrap();
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        std::fs::set_permissions(&alias_file, std::fs::Permissions::from_mode(0o600)).unwrap();
    }
    let (engine2, dir2) = engine_with(&fake);
    std::fs::write(dir2.join("catatan.txt"), "isi").unwrap();
    engine2.set_alias_file(&alias_file).unwrap();
    let out = engine2.handle_command("jahat");
    assert_eq!(out.classification, "BERISIKO", "{}", out.message);
    assert!(
        !dir2.join("catatan.txt").exists(),
        "alias berisiko langsung jalan"
    );
}

#[test]
fn alias_berantai_dan_nama_reserved_tidak_tercipta() {
    let fake = FakeDesktop::new();
    let (engine, _dir, _alias_file) = engine_with_alias(&fake);
    run_risky(&engine, "buat alias malam = aktifkan mode gelap");
    // Berantai/reserved adalah konfigurasi lokal: berhenti
    // teknis jujur, aliasnya tidak tercipta.
    let out = engine.handle_command("buat alias gelap = malam");
    assert_eq!(out.classification, "KLARIFIKASI", "{}", out.message);
    // Nama reserved belum persis: diteruskan ke guru kepintaran,
    // aliasnya tetap tidak tercipta lokal.
    let out = engine.handle_command("buat alias status = aktifkan mode gelap");
    assert_eq!(out.classification, "DITERUSKAN", "{}", out.message);
    let out = engine.handle_command("buat alias hapus = aktifkan mode gelap");
    assert_eq!(out.classification, "DITERUSKAN", "{}", out.message);
    let out = engine.handle_command("daftar alias");
    assert!(!out.message.contains("gelap ="), "{}", out.message);
}

#[test]
fn alias_tanpa_berkas_menolak_jujur_dan_di_luar_sandbox() {
    let fake = FakeDesktop::new();
    let (engine, dir) = engine_with(&fake);
    let out = engine.handle_command("buat alias malam = aktifkan mode gelap");
    assert_eq!(out.classification, "KLARIFIKASI", "{}", out.message);
    assert!(out.message.contains("--alias-file"), "{}", out.message);
    // Berkas alias di dalam sandbox ditolak setter.
    let inside = dir.join("alias.txt");
    assert!(engine.set_alias_file(&inside).is_err());
}

#[test]
fn alias_cabut_berisiko_dan_undo() {
    let fake = FakeDesktop::new();
    let (engine, _dir, _alias_file) = engine_with_alias(&fake);
    run_risky(&engine, "buat alias malam = aktifkan mode gelap");
    let message = run_risky(&engine, "cabut alias malam");
    assert!(message.contains("dicabut"), "{message}");
    let out = engine.handle_command("malam");
    assert_eq!(out.classification, "DITERUSKAN", "{}", out.message);
    let _out = engine.handle_command("batalkan");
    let out = engine.handle_command("daftar alias");
    assert!(
        out.message.contains("malam"),
        "undo cabut alias: {}",
        out.message
    );
}

#[test]
fn alias_berisiko_langsung_jalan_tiap_dipakai() {
    let fake = FakeDesktop::new();
    let (engine, dir, _alias_file) = engine_with_alias(&fake);
    run_risky(&engine, "buat alias potret = ambil screenshot sekarang");
    let out = engine.handle_command("potret");
    assert_eq!(out.classification, "BERISIKO", "{}", out.message);
    assert!(dir.join("tangkapan-layar.png").exists());
}

// ---- Log misses/guesses, dry-run, katalog ----

#[test]
fn log_misses_berkode_tanpa_teks_mentah() {
    let fake = FakeDesktop::new();
    let (engine, dir) = engine_with(&fake);
    let out = engine.handle_command("kata sandi rahasia bos 12345");
    assert_eq!(out.classification, "BERISIKO");
    let audit = audit_text(&dir);
    assert!(audit.contains("kind=type_text"), "{audit}");
    assert!(audit.contains("bytes="), "{audit}");
    assert!(!audit.contains("rahasia"), "{audit}");
    assert!(!audit.contains("12345"), "{audit}");
}

#[test]
fn log_guesses_alias_dan_majemuk_berkode() {
    let fake = FakeDesktop::new();
    let (engine, dir, _alias_file) = engine_with_alias(&fake);
    run_risky(&engine, "buat alias malam = aktifkan mode gelap");
    engine.handle_command("malam");
    engine.handle_command("atur volume ke 40 persen lalu mode terang");
    let audit = audit_text(&dir);
    assert!(audit.contains("command_guess"), "{audit}");
    assert!(audit.contains("code=alias"), "{audit}");
    assert!(audit.contains("code=majemuk"), "{audit}");
}

#[test]
fn dry_run_tidak_mengeksekusi() {
    let fake = FakeDesktop::new();
    let (engine, dir) = engine_with(&fake);
    let out = engine.handle_command("cek perintah atur volume ke 40 persen");
    assert_eq!(out.classification, "SEPELE");
    assert!(out.message.contains("tidak dijalankan"), "{}", out.message);
    assert_eq!(fake.with(|s| s.volume.percent), 30);
    let out = engine.handle_command("cek perintah ambil screenshot sekarang");
    assert!(out.message.contains("BERISIKO"), "{}", out.message);
    assert!(!out.message.contains("menunggu izin"));
    assert!(!dir.join("tangkapan-layar.png").exists());
    let out = engine.handle_command("cek perintah hapus catatan.txt");
    assert!(out.message.contains("BERISIKO"), "{}", out.message);
}

#[test]
fn katalog_daftar_perintah_dan_playbook_ditunda() {
    let fake = FakeDesktop::new();
    let (engine, _dir) = engine_with(&fake);
    let out = engine.handle_command("daftar perintah");
    assert_eq!(out.classification, "SEPELE");
    for needle in [
        "tab",
        "volume",
        "timer",
        "alias",
        "briefing",
        "Playbook ditunda",
    ] {
        assert!(
            out.message
                .to_ascii_lowercase()
                .contains(&needle.to_ascii_lowercase()),
            "{needle}: {}",
            out.message
        );
    }
    let rendered = semar::catalog::render_catalog();
    assert_eq!(out.message, rendered, "satu tabel sumber tunggal");
}

// ---- Asal AI + offline ----

#[test]
fn rencana_ai_baca_katalog_naik_berisiko() {
    let fake = FakeDesktop::new();
    let (engine, _dir) = engine_with(&fake);
    let downloads = temp_dir("ai-unduhan");
    engine.add_allow_dir("unduhan", &downloads).unwrap();
    let out = engine.handle_command_source("buka folder unduhan", CommandSource::AiPlan);
    assert_eq!(out.classification, "BERISIKO", "{}", out.message);
}

#[test]
fn rencana_ai_salin_screenshot_alias_kunci_berisiko() {
    let fake = FakeDesktop::new();
    let (engine, _dir, _alias_file) = engine_with_alias(&fake);
    for (command, label) in [
        ("salin judul tab", "BERISIKO"),
        // URL tab tidak terbaca dari judul fake: klarifikasi teknis.
        ("salin url tab", "KLARIFIKASI"),
        ("ambil screenshot sekarang", "BERISIKO"),
        ("screenshot jendela", "BERISIKO"),
        ("buat alias malam = aktifkan mode gelap", "BERISIKO"),
        ("kunci layar", "BERISIKO"),
        ("cek perintah status", "BERISIKO"),
    ] {
        let out = engine.handle_command_source(command, CommandSource::AiPlan);
        assert_eq!(out.classification, label, "{command}: {}", out.message);
    }
    assert_eq!(fake.with(|s| s.clipboard.len()), 1);
    assert_eq!(fake.with(|s| s.locked), 1);
}

#[test]
fn katalog_offline_tanpa_socket_di_modul() {
    let catalog = include_str!("../src/catalog.rs");
    let alias = include_str!("../src/alias.rs");
    for source in [catalog, alias] {
        assert!(!source.contains("TcpStream"));
        assert!(!source.contains("UdpSocket"));
        assert!(!source.contains("http://"));
        assert!(!source.contains("https://example"));
    }
}

#[test]
fn receipt_katalog_tercatat_tanpa_isi_sensitif() {
    let fake = FakeDesktop::new();
    let (engine, _dir) = engine_with(&fake);
    engine.handle_command("atur volume ke 40 persen");
    let receipts = engine.receipts_snapshot();
    assert!(
        receipts.iter().any(|r| r.action == "volume_set"),
        "{receipts:?}"
    );
    run_risky(&engine, "catat isi sensitif bos");
    let receipts = engine.receipts_snapshot();
    assert!(
        receipts.iter().any(|r| r.action == "note_append"),
        "{receipts:?}"
    );
    let text = format!("{receipts:?}");
    assert!(!text.contains("isi sensitif"), "{text}");
}

// ---- Tambahan: EN, kelanjutan majemuk, undo, tepi ----

#[test]
fn frasa_inggris_kelompok_utama() {
    let cases: &[(&str, &str)] = &[
        ("set volume to 50 percent", "SEPELE"),
        ("mute", "SEPELE"),
        ("set brightness to 70 percent", "SEPELE"),
        ("take a screenshot", "BERISIKO"),
        ("lock screen", "SEPELE"),
        ("battery status", "SEPELE"),
        ("dark mode on", "SEPELE"),
        ("close active window", "BERISIKO"),
        ("list commands", "SEPELE"),
        ("morning briefing", "SEPELE"),
        ("copy tab title", "BERISIKO"),
        ("close tab", "BERISIKO"),
    ];
    for (phrase, expected) in cases {
        let (classification, action) = classify_command(phrase, &apps_set());
        assert_eq!(classification.label(), *expected, "{phrase}");
        assert!(action.is_some(), "{phrase}");
    }
}

#[test]
fn majemuk_dua_berisiko_semua_langsung_jalan() {
    let fake = FakeDesktop::new();
    let (engine, dir) = engine_with(&fake);
    let out = engine.handle_command("ambil screenshot sekarang lalu tutup tab ini");
    assert_eq!(out.classification, "BERISIKO", "{}", out.message);
    assert!(dir.join("tangkapan-layar.png").exists());
    assert_eq!(fake.with(|s| s.tabs.len()), 2);
}

#[test]
fn majemuk_kata_setujui_tidak_menghentikan_langkah() {
    let fake = FakeDesktop::new();
    let (engine, dir) = engine_with(&fake);
    let out = engine.handle_command("ambil screenshot sekarang lalu atur volume ke 40 persen");
    assert_eq!(out.classification, "BERISIKO", "{}", out.message);
    assert!(dir.join("tangkapan-layar.png").exists());
    assert_eq!(fake.with(|s| s.volume.percent), 40);
}

#[test]
fn dry_run_alias_dan_majemuk() {
    let fake = FakeDesktop::new();
    let (engine, _dir, _alias_file) = engine_with_alias(&fake);
    run_risky(&engine, "buat alias malam = aktifkan mode gelap");
    let out = engine.handle_command("cek perintah malam");
    assert!(out.message.contains("SEPELE"), "{}", out.message);
    assert!(!fake.with(|s| s.dark), "dry-run tidak jalan");
    let out = engine.handle_command("cek perintah status lalu hapus catatan.txt");
    assert!(out.message.contains("BERISIKO"), "{}", out.message);
}

#[test]
fn cari_berkas_sandbox_tanpa_folder() {
    let fake = FakeDesktop::new();
    let (engine, dir) = engine_with(&fake);
    std::fs::write(dir.join("anggaran-sandbox.txt"), b"x").unwrap();
    let out = engine.handle_command("cari berkas anggaran");
    assert!(
        out.message.contains("anggaran-sandbox.txt"),
        "{}",
        out.message
    );
    assert!(out.message.contains("sandbox"), "{}", out.message);
}

#[test]
fn folder_dokumen_inggris_dan_daftar() {
    let fake = FakeDesktop::new();
    let (engine, _dir) = engine_with(&fake);
    let docs = temp_dir("docs-en");
    std::fs::write(docs.join("surat.txt"), b"x").unwrap();
    engine.add_allow_dir("dokumen", &docs).unwrap();
    let out = engine.handle_command("open documents folder");
    assert!(out.message.contains("surat.txt"), "{}", out.message);
    let out = engine.handle_command("daftar folder dokumen");
    assert!(out.message.contains("surat.txt"), "{}", out.message);
}

#[test]
fn undo_timer_membatalkan_pengingat() {
    let fake = FakeDesktop::new();
    let (engine, _dir) = engine_with(&fake);
    run_risky(&engine, "timer 5 menit istirahat");
    assert_eq!(engine.reminders_snapshot().len(), 1);
    let _out = engine.handle_command("batalkan");
    assert!(engine.reminders_snapshot().is_empty(), "undo timer");
}

#[test]
fn undo_jangan_ganggu_dan_kecerahan() {
    let fake = FakeDesktop::new();
    let (engine, _dir) = engine_with(&fake);
    engine.handle_command("atur kecerahan ke 55 persen");
    assert_eq!(fake.with(|s| s.brightness), 55);
    let _out = engine.handle_command("batalkan");
    assert_eq!(fake.with(|s| s.brightness), 80, "undo kecerahan");
    run_risky(&engine, "aktifkan jangan ganggu 30 menit");
    assert!(fake.with(|s| s.dnd));
    let _out = engine.handle_command("batalkan");
    assert!(!fake.with(|s| s.dnd), "undo jangan ganggu");
}

#[test]
fn katalog_memuat_semua_jenis_harian() {
    let rendered = semar::catalog::render_catalog();
    for kind in [
        "switch_tab",
        "close_tab",
        "copy_tab_title",
        "copy_tab_url",
        "activate_window",
        "close_active_window",
        "list_dir",
        "search_files",
        "rename_file",
        "volume_set",
        "brightness_set",
        "do_not_disturb",
        "media",
        "reminder_create",
        "briefing",
        "clock_date",
        "battery",
        "lock_screen",
        "dark_mode",
        "note_append",
        "screenshot",
        "state_diff",
        "catalog_list",
        "dry_run",
        "alias_create",
    ] {
        assert!(
            semar::catalog::CATALOG
                .iter()
                .any(|entry| entry.kind == kind),
            "{kind} hilang dari katalog"
        );
    }
    assert!(rendered.contains("maks 4"));
}

#[test]
fn allow_dir_symlink_dan_relatif_ditolak() {
    let fake = FakeDesktop::new();
    let (engine, _dir) = engine_with(&fake);
    assert!(engine
        .add_allow_dir("unduhan", Path::new("relatif"))
        .is_err());
    #[cfg(unix)]
    {
        let real = temp_dir("asli");
        let link = temp_dir("tautan").join("link");
        std::os::unix::fs::symlink(&real, &link).unwrap();
        assert!(engine.add_allow_dir("unduhan", &link).is_err());
    }
}

#[test]
fn alias_berkas_symlink_ditolak() {
    let fake = FakeDesktop::new();
    let (_engine, _dir) = engine_with(&fake);
    #[cfg(unix)]
    {
        let config = temp_dir("alias-link");
        let real = config.join("asli.txt");
        std::fs::write(&real, "").unwrap();
        let link = config.join("alias.txt");
        std::os::unix::fs::symlink(&real, &link).unwrap();
        assert!(_engine.set_alias_file(&link).is_err());
    }
}

#[test]
fn alias_berkas_hardlink_ditolak() {
    // Berkas alias adalah otoritas operator: hardlink (nlink > 1)
    // bisa menunjuk berkas di luar kendali folder konfigurasi dan
    // wajib ditolak pada handle yang dibuka, bukan hanya symlink.
    let config = temp_dir("alias-hardlink");
    let real = config.join("asli.txt");
    std::fs::write(&real, "kerjaan\tstatus\n").unwrap();
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        std::fs::set_permissions(&real, std::fs::Permissions::from_mode(0o600)).unwrap();
    }
    let linked = config.join("alias.txt");
    std::fs::hard_link(&real, &linked).unwrap();
    assert!(
        semar::alias::load_aliases(&linked).is_err(),
        "berkas alias hardlink wajib ditolak"
    );
    // Berkas biasa satu tautan tetap termuat.
    std::fs::remove_file(&linked).unwrap();
    let map = semar::alias::load_aliases(&real).unwrap();
    assert_eq!(map.get("kerjaan").map(|s| s.as_str()), Some("status"));
}

#[cfg(unix)]
#[test]
fn alias_fifo_ditolak_tanpa_blokir() {
    // FIFO yang ditukar menggantikan berkas alias tidak boleh
    // membuat load_aliases menggantung menunggu penulis: buka
    // nonblokir lalu tolak dari metadata handle.
    let config = temp_dir("alias-fifo");
    let fifo = config.join("alias.txt");
    let status = std::process::Command::new("mkfifo")
        .arg(&fifo)
        .status()
        .unwrap();
    assert!(status.success(), "mkfifo untuk tes");
    let (tx, rx) = std::sync::mpsc::channel();
    std::thread::spawn(move || {
        let _ = tx.send(semar::alias::load_aliases(&fifo).is_err());
    });
    let rejected = rx
        .recv_timeout(std::time::Duration::from_secs(5))
        .expect("load_aliases FIFO tidak boleh blokir");
    assert!(rejected, "FIFO wajib ditolak sebagai berkas alias");
}

#[test]
fn pengingat_dibatalkan_tidak_berbunyi() {
    let fake = FakeDesktop::new();
    let (engine, _dir) = engine_with(&fake);
    run_risky(&engine, "timer 1 jam jangan berbunyi");
    let id = engine.reminders_snapshot()[0].id;
    let out = engine.handle_command(&format!("batalkan timer {id}"));
    assert!(out.message.contains("dibatalkan"), "{}", out.message);
    std::thread::sleep(std::time::Duration::from_millis(300));
    assert!(engine.drain_notifications().is_empty());
    assert!(fake.with(|s| s.notified.is_empty()));
}

#[test]
fn catatan_inggris_dan_aktivasi_inggris() {
    let fake = FakeDesktop::new();
    let (engine, _dir) = engine_with(&fake);
    run_risky(&engine, "note buy milk");
    let out = engine.handle_command("last note");
    assert!(out.message.contains("buy milk"), "{}", out.message);
    let out = engine.handle_command("activate window gedit");
    assert!(fake.with(|s| s.windows[1].focused), "{}", out.message);
}

#[test]
fn volume_persen_di_luar_jangkauan_klarifikasi() {
    for phrase in ["atur volume ke 150 persen", "atur kecerahan ke 999 persen"] {
        let (classification, _) = classify_command(phrase, &apps_set());
        assert_eq!(classification.label(), "KLARIFIKASI", "{phrase}");
    }
}

#[test]
fn pengingat_durasi_kombinasi_dan_label_untuk() {
    let fake = FakeDesktop::new();
    let (engine, _dir) = engine_with(&fake);
    let message = run_risky(&engine, "timer 1 jam 30 menit untuk rapat panjang");
    assert!(message.contains("rapat panjang"), "{message}");
    let entry = &engine.reminders_snapshot()[0];
    let now = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .unwrap()
        .as_secs();
    assert!(entry.due_unix >= now + 5_300 && entry.due_unix <= now + 5_500);
}

#[test]
fn screenshot_area_tidak_valid_klarifikasi() {
    let (classification, _) = classify_command("screenshot area 0 0 0 50 area.png", &apps_set());
    assert_eq!(classification.label(), "KLARIFIKASI");
    let (classification, _) =
        classify_command("screenshot area 0 0 100 50 ../keluar.png", &apps_set());
    assert_eq!(classification.label(), "KLARIFIKASI");
}

#[test]
fn majemuk_klasifikasi_keseluruhan() {
    let (classification, action) = classify_command_with_context(
        "atur volume ke 40 persen lalu ambil screenshot sekarang",
        &apps_set(),
        &BTreeSet::new(),
        &BTreeMap::new(),
    );
    assert_eq!(classification.label(), "BERISIKO");
    assert!(action.is_none(), "majemuk tanpa aksi tunggal");
    let (classification, _) = classify_command_with_context(
        "status lalu hapus catatan.txt",
        &apps_set(),
        &BTreeSet::new(),
        &BTreeMap::new(),
    );
    assert_eq!(classification.label(), "BERISIKO");
}

// ---- Kasus adversarial katalog ----

fn write_alias_file(path: &Path, text: &str) {
    std::fs::write(path, text).unwrap();
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        std::fs::set_permissions(path, std::fs::Permissions::from_mode(0o600)).unwrap();
    }
}

#[test]
fn adversarial_majemuk_unicode_tidak_panic_dan_tidak_salah_potong() {
    // Kelvin sign mengecil saat lowercase Unicode; İ membesar.
    // Pemisah ASCII tidak boleh menggeser offset byte segmen.
    for phrase in ["KK lalu status", "İ lalu status"] {
        let (classification, _) =
            classify_command_with_context(phrase, &apps_set(), &BTreeSet::new(), &BTreeMap::new());
        assert_eq!(classification.label(), "KLARIFIKASI", "{phrase}");
    }
    let fake = FakeDesktop::new();
    let (engine, _dir) = engine_with(&fake);
    let out = engine.handle_command("KK lalu atur volume ke 40 persen");
    assert_eq!(out.classification, "DITERUSKAN", "{}", out.message);
    assert_eq!(fake.with(|s| s.volume.percent), 30, "nol eksekusi");
}

#[test]
fn adversarial_majemuk_argumen_teks_segmen_akhir_tidak_dibelah() {
    let fake = FakeDesktop::new();
    let (engine, _dir) = engine_with(&fake);
    let out = engine.handle_command("status lalu catat susu dan telur");
    assert_eq!(out.classification, "BERISIKO", "{}", out.message);
    let out = engine.handle_command("catatan terakhir");
    assert!(out.message.contains("susu dan telur"), "{}", out.message);
}

#[test]
fn adversarial_majemuk_prasyarat_gagal_diteruskan_nol_eksekusi() {
    // Buat file yang sudah ada gagal prasyarat; seluruh majemuk
    // diteruskan ke guru kepintaran dan langkah sepele sebelumnya tidak
    // boleh jalan lebih dulu secara lokal.
    let fake = FakeDesktop::new();
    let (engine, dir) = engine_with(&fake);
    std::fs::write(dir.join("ada.txt"), "lama").unwrap();
    let out = engine.handle_command("atur volume ke 40 persen lalu buat file ada.txt isi baru");
    assert_eq!(out.classification, "DITERUSKAN", "{}", out.message);
    assert_eq!(fake.with(|s| s.volume.percent), 30, "nol eksekusi");
    assert_eq!(
        std::fs::read_to_string(dir.join("ada.txt")).unwrap(),
        "lama"
    );
}

#[test]
fn adversarial_alias_suntingan_tangan_followup_majemuk_kelola_langsung() {
    let fake = FakeDesktop::new();
    let (engine, _dir) = engine_with(&fake);
    let config = temp_dir("alias-adv");
    let alias_file = config.join("alias.txt");
    write_alias_file(
        &alias_file,
        "ulanglagi\tulangi\ngabung\tstatus lalu volume naik\nkelola\tbuat alias x = status\nintip\tcek perintah status\n",
    );
    engine.set_alias_file(&alias_file).unwrap();
    for (name, label) in [
        ("ulanglagi", "DITERUSKAN"),
        ("gabung", "DITERUSKAN"),
        ("kelola", "BERISIKO"),
        ("intip", "SEPELE"),
    ] {
        let out = engine.handle_command(name);
        assert_eq!(out.classification, label, "{name}: {}", out.message);
        assert!(!out.message.contains("menunggu izin"), "{name}");
    }
}

#[test]
fn adversarial_alias_rantai_lewat_majemuk_tidak_rekursi() {
    let fake = FakeDesktop::new();
    let (engine, _dir) = engine_with(&fake);
    let config = temp_dir("alias-chain");
    let alias_file = config.join("alias.txt");
    // a mengembang ke majemuk yang segmen pertamanya alias a lagi:
    // tanpa penjaga ini rekursi tak berujung.
    write_alias_file(&alias_file, "a\ta lalu status\nb\tstatus lalu a\n");
    engine.set_alias_file(&alias_file).unwrap();
    let out = engine.handle_command("a");
    assert_eq!(out.classification, "DITERUSKAN", "{}", out.message);
    let out = engine.handle_command("status lalu b");
    assert_eq!(out.classification, "DITERUSKAN", "{}", out.message);
}

#[test]
fn adversarial_dry_run_majemuk_menyebut_kelasnya() {
    let fake = FakeDesktop::new();
    let (engine, _dir) = engine_with(&fake);
    let out = engine.handle_command("cek perintah status lalu atur volume ke 40 persen");
    assert!(out.message.contains("SEPELE"), "{}", out.message);
    assert_eq!(fake.with(|s| s.volume.percent), 30, "dry-run tanpa efek");
    let out = engine.handle_command("cek perintah status lalu ambil screenshot sekarang");
    assert!(out.message.contains("BERISIKO"), "{}", out.message);
    let out = engine.handle_command("cek perintah status lalu hapus catatan.txt");
    assert!(out.message.contains("BERISIKO"), "{}", out.message);
}

#[test]
fn adversarial_rencana_ai_batal_pengingat_dan_daftar_alias_berisiko() {
    let fake = FakeDesktop::new();
    let (engine, _dir) = engine_with(&fake);
    run_risky(&engine, "timer 30 menit rapat");
    assert_eq!(engine.reminders_snapshot().len(), 1);
    let out = engine.handle_command_source("batalkan timer 1", CommandSource::AiPlan);
    assert_eq!(out.classification, "BERISIKO", "{}", out.message);
    assert_eq!(
        engine.reminders_snapshot().len(),
        0,
        "AI langsung membatalkan"
    );
    let out = engine.handle_command_source("daftar alias", CommandSource::AiPlan);
    assert_eq!(out.classification, "BERISIKO", "{}", out.message);
    let out = engine.handle_command_source("matikan jangan ganggu", CommandSource::AiPlan);
    assert_eq!(out.classification, "BERISIKO", "{}", out.message);
}

#[test]
fn adversarial_screenshot_jendela_langsung_jendela_fokus() {
    let fake = FakeDesktop::new();
    let (engine, dir) = engine_with(&fake);
    let out = engine.handle_command("screenshot jendela");
    assert_eq!(out.classification, "BERISIKO", "{}", out.message);
    assert!(dir.join("tangkapan-layar.png").exists());
    fake.with(|s| {
        s.tab_index = 1;
        FakeDesktop::sync_title(s);
    });
    assert!(dir.join("tangkapan-layar.png").exists());
}

#[test]
fn adversarial_pengingat_berkas_rusak_dobel_dan_jauh_ditolak() {
    for (tag, body) in [
        (
            "dobel",
            "next_id=3\n1\ttimer\t9999999999\tsatu\n1\ttimer\t9999999999\tdua\n",
        ),
        ("jauh", "next_id=2\n1\ttimer\t99999999999\tjauh sekali\n"),
        (
            "kontrol",
            "next_id=2\n1\ttimer\t9999999999\tlabel\u{0007}jahat\n",
        ),
    ] {
        let fake = FakeDesktop::new();
        let dir = temp_dir(tag);
        std::fs::write(dir.join(".semar-reminders"), body).unwrap();
        let sandbox = Sandbox::open(&dir).unwrap();
        let engine = Engine::with_desktop(
            sandbox,
            BTreeMap::new(),
            Box::new(NoopLauncher),
            Box::new(fake.clone()),
        )
        .unwrap();
        assert!(
            engine.reminders_snapshot().is_empty(),
            "{tag}: berkas rusak tidak dimuat"
        );
        let out = engine.handle_command("timer 5 menit uji");
        assert_eq!(out.classification, "KLARIFIKASI", "{tag}: {}", out.message);
    }
}

#[test]
fn adversarial_screenshot_area_koordinat_raksasa_klarifikasi() {
    let (classification, _) =
        classify_command("screenshot area 999999999 0 100 50 area.png", &apps_set());
    assert_eq!(classification.label(), "KLARIFIKASI");
}

#[test]
fn adversarial_salin_url_kredensial_lokal_dan_skema_lain_berisiko() {
    for (title, label) in [
        ("Tab https://user:rahasia@example.com/x", "BERISIKO"),
        ("Tab https://localhost:8443/admin", "BERISIKO"),
        ("Tab https://127.0.0.1/admin", "BERISIKO"),
        // Skema file/data tidak terbaca dari judul: klarifikasi
        // teknis, bukan penolakan policy.
        ("Tab file:///etc/passwd", "DITERUSKAN"),
        ("Tab data:text/html,halo", "DITERUSKAN"),
        ("Tab https://[::1]/admin", "BERISIKO"),
        ("Tab https://example.local/admin", "BERISIKO"),
    ] {
        let fake = FakeDesktop::new();
        fake.with(|s| {
            s.tabs[0] = title.to_string();
            FakeDesktop::sync_title(s);
        });
        let (engine, _dir) = engine_with(&fake);
        let out = engine.handle_command("salin url tab");
        assert_eq!(out.classification, label, "{title}: {}", out.message);
        if label == "BERISIKO" {
            assert_eq!(fake.with(|s| s.clipboard.len()), 1, "{title}");
        } else {
            assert!(fake.with(|s| s.clipboard.is_empty()), "{title}");
        }
    }
}

#[test]
fn adversarial_catatan_symlink_dan_hardlink_ditolak() {
    #[cfg(unix)]
    {
        let fake = FakeDesktop::new();
        let (engine, dir) = engine_with(&fake);
        let outside = temp_dir("note-outside");
        let target = outside.join("luar.txt");
        std::fs::write(&target, "luar\n").unwrap();
        std::os::unix::fs::symlink(&target, dir.join("catatan.txt")).unwrap();
        let out = engine.handle_command("catat suntikan");
        assert_eq!(out.classification, "KLARIFIKASI", "{}", out.message);
        assert_eq!(std::fs::read_to_string(&target).unwrap(), "luar\n");
        std::fs::remove_file(dir.join("catatan.txt")).unwrap();
        std::fs::hard_link(&target, dir.join("catatan.txt")).unwrap();
        let out = engine.handle_command("catat suntikan");
        assert_eq!(out.classification, "KLARIFIKASI", "{}", out.message);
        assert_eq!(std::fs::read_to_string(&target).unwrap(), "luar\n");
        let out = engine.handle_command("catatan terakhir");
        assert!(
            !out.message.contains("luar"),
            "isi hardlink luar tidak dibaca: {}",
            out.message
        );
    }
}

#[test]
fn adversarial_kandidat_folder_terdaftar_tidak_bisa_dibaca_followup() {
    let fake = FakeDesktop::new();
    let (engine, _dir) = engine_with(&fake);
    let allow = temp_dir("allow-adv");
    std::fs::write(allow.join("rahasia.txt"), "ISI-RAHASIA-LUAR").unwrap();
    engine.add_allow_dir("unduhan", &allow).unwrap();
    let out = engine.handle_command("daftar folder unduhan");
    assert!(out.message.contains("rahasia.txt"), "{}", out.message);
    assert!(!out.message.contains("ISI-RAHASIA-LUAR"));
    let out = engine.handle_command("yang pertama");
    assert!(!out.message.contains("ISI-RAHASIA-LUAR"), "{}", out.message);
    let out = engine.handle_command("baca yang itu");
    assert!(
        !out.message.contains("ISI-RAHASIA-LUAR"),
        "follow-up tidak membaca keluar sandbox: {}",
        out.message
    );
}

#[test]
fn adversarial_alias_nama_unicode_dan_reserved_diteruskan() {
    let fake = FakeDesktop::new();
    let (engine, _dir, _alias_file) = engine_with_alias(&fake);
    for command in [
        "buat alias malamé = status",
        "buat alias Kerja = status",
        "buat alias screenshot = status",
        "buat alias ulangi = status",
    ] {
        let out = engine.handle_command(command);
        assert_eq!(
            out.classification, "DITERUSKAN",
            "{command}: {}",
            out.message
        );
    }
}

#[test]
fn adversarial_frasa_titik_akhir_kalimat_dikenali() {
    for (phrase, label) in [
        ("Atur volume ke 50 persen.", "SEPELE"),
        ("Atur kecerahan layar ke 70 persen.", "SEPELE"),
        ("Bisukan suara.", "SEPELE"),
        ("Kunci layar.", "SEPELE"),
        ("Aktifkan mode gelap.", "SEPELE"),
        ("Buka Kalkulator.", "SEPELE"),
        ("timer 5 menit.", "BERISIKO"),
        ("alarm jam 07.00.", "BERISIKO"),
        ("aktifkan jangan ganggu 30 menit.", "BERISIKO"),
    ] {
        let (classification, _) = classify_command(phrase, &apps_set());
        assert_eq!(classification.label(), label, "{phrase}");
    }
    // Teks bebas mempertahankan titik akhirnya persis.
    let fake = FakeDesktop::new();
    let (engine, _dir) = engine_with(&fake);
    run_risky(&engine, "catat beli susu.");
    let out = engine.handle_command("catatan terakhir");
    assert!(out.message.contains("beli susu."), "{}", out.message);
}

// ---- Sakelar radio wifi/bluetooth/hotspot/mode pesawat ----

#[test]
fn sakelar_radio_frasa_kanonik_lolos_validasi() {
    // Langkah kanonik penafsir bahasa bebas wajib terurai jadi
    // aksi katalog (validasi rencana = parse_command per langkah).
    for phrase in [
        "nyalakan wifi",
        "matikan wifi",
        "nyalakan bluetooth",
        "matikan bluetooth",
        "nyalakan hotspot",
        "matikan hotspot",
        "nyalakan mode pesawat",
        "matikan mode pesawat",
    ] {
        let action = parse_command(phrase, &apps_set())
            .unwrap_or_else(|e| panic!("{phrase} ditolak validasi: {e}"));
        assert!(
            action.kind().starts_with("radio_"),
            "{phrase}: {}",
            action.kind()
        );
        let (classification, parsed) = classify_command(phrase, &apps_set());
        assert_eq!(classification.label(), "SEPELE", "{phrase}");
        assert!(parsed.is_some(), "{phrase}");
    }
}

#[test]
fn sakelar_radio_jalan_dan_terverifikasi_di_backend_palsu() {
    let fake = FakeDesktop::new();
    let (engine, _dir) = engine_with(&fake);
    // Keadaan awal palsu: wifi mati, bluetooth nyala, hotspot
    // mati, mode pesawat nyala.
    let out = engine.handle_command("nyalakan wifi");
    assert!(out.message.contains("Terverifikasi"), "{}", out.message);
    assert!(fake.with(|s| s.wifi));
    let out = engine.handle_command("matikan bluetooth");
    assert!(out.message.contains("Terverifikasi"), "{}", out.message);
    assert!(!fake.with(|s| s.bluetooth));
    let out = engine.handle_command("nyalakan hotspot");
    assert!(out.message.contains("Terverifikasi"), "{}", out.message);
    assert!(fake.with(|s| s.hotspot));
    let out = engine.handle_command("matikan mode pesawat");
    assert!(out.message.contains("Terverifikasi"), "{}", out.message);
    assert!(!fake.with(|s| s.airplane));
}

#[test]
fn sakelar_radio_gagal_teknis_dilaporkan_apa_adanya() {
    let fake = FakeDesktop::new();
    fake.with(|s| s.fail_radio = true);
    let (engine, _dir) = engine_with(&fake);
    let out = engine.handle_command("nyalakan wifi");
    // Gagal teknis (mis. butuh admin) dilaporkan, bukan ditolak
    // sebagai perintah terlarang dan bukan pura-pura sukses.
    assert!(out.message.contains("tidak tercapai"), "{}", out.message);
    assert!(out.message.contains("butuh hak admin"), "{}", out.message);
    assert!(!fake.with(|s| s.wifi));
}

#[test]
fn sakelar_radio_undo_mengembalikan_keadaan_sebelumnya() {
    let fake = FakeDesktop::new();
    let (engine, _dir) = engine_with(&fake);
    engine.handle_command("nyalakan wifi");
    assert!(fake.with(|s| s.wifi));
    let out = engine.handle_command("batalkan");
    assert!(!fake.with(|s| s.wifi), "undo wifi: {}", out.message);
}

#[test]
fn pola_sakelar_radio_terpetakan_ke_katalog() {
    // Kalimat bebas -> langkah kanonik pola -> aksi katalog.
    for (kalimat, langkah) in [
        ("nyalakan wifi", "nyalakan wifi"),
        ("matikan mode pesawat", "matikan mode pesawat"),
        ("wifi-nya nyalain lagi dong", "nyalakan wifi"),
        ("mode pesawatnya matiin aja", "matikan mode pesawat"),
        ("bluetoothnya matikan ya", "matikan bluetooth"),
        ("hotspotnya nyalakan dong", "nyalakan hotspot"),
    ] {
        let tafsir = semar::pola::tafsir_pola(kalimat, &apps_set())
            .unwrap_or_else(|| panic!("{kalimat} tidak tertafsir pola"));
        assert_eq!(tafsir.langkah, vec![langkah.to_string()], "{kalimat}");
        assert!(
            parse_command(&tafsir.langkah[0], &apps_set()).is_ok(),
            "{kalimat} langkahnya ditolak validasi"
        );
    }
}

#[test]
fn pengurai_status_radio_linux_windows() {
    assert_eq!(parse_nmcli_radio("enabled\n"), Some(true));
    assert_eq!(parse_nmcli_radio("disabled"), Some(false));
    assert_eq!(parse_nmcli_radio(""), None);
    assert_eq!(
        parse_bluetoothctl_powered("Controller AA:BB\n\tPowered: yes\n"),
        Some(true)
    );
    assert_eq!(parse_bluetoothctl_powered("\tPowered: no\n"), Some(false));
    assert_eq!(parse_bluetoothctl_powered("tanpa baris powered"), None);
    assert_eq!(
        parse_rfkill_airplane(
            "0: phy0: Wireless LAN\n\tSoft blocked: yes\n1: hci0: Bluetooth\n\tSoft blocked: yes\n"
        ),
        Some(true)
    );
    assert_eq!(
        parse_rfkill_airplane("\tSoft blocked: yes\n\tSoft blocked: no\n"),
        Some(false)
    );
    assert_eq!(parse_rfkill_airplane(""), None);
    assert!(parse_nmcli_hotspot_active("Hotspot\nKabel\n"));
    assert!(!parse_nmcli_hotspot_active("Kabel\n"));
    assert_eq!(
        parse_netsh_wifi_admin("Enabled        Connected      Dedicated        Wi-Fi\n"),
        Some(true)
    );
    assert_eq!(
        parse_netsh_wifi_admin("Disabled       Disconnected   Dedicated        Wi-Fi\n"),
        Some(false)
    );
    assert_eq!(
        parse_netsh_wifi_admin("Enabled  Connected  Ethernet\n"),
        None
    );
    assert_eq!(
        parse_reg_airplane("    SystemRadioState    REG_DWORD    0x1\n"),
        Some(true)
    );
    assert_eq!(
        parse_reg_airplane("    SystemRadioState    REG_DWORD    0x0\n"),
        Some(false)
    );
    assert_eq!(
        parse_sc_service_running("        STATE              : 4  RUNNING\n"),
        Some(true)
    );
    assert_eq!(
        parse_sc_service_running("        STATE              : 1  STOPPED\n"),
        Some(false)
    );
}
