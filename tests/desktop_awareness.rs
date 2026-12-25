//! Perilaku keadaan desktop: jendela, elemen, tangkapan layar,
//! verifikasi sesudah aksi, dan audit yang tidak membocorkan isi.
//! Backend pencatat di sini menggantikan desktop sungguhan.

use std::collections::BTreeMap;
use std::path::PathBuf;
use std::sync::{Arc, Mutex};

use semar::desktop::{Desktop, MouseButton, SettingsPage, VolumeAction};
use semar::desktop_state::{
    crc32, Bounds, ElementIdentity, ElementRole, ElementSnapshot, VolumeStatus, WindowSnapshot,
};
use semar::engine::{Engine, Launcher};
use semar::sandbox::Sandbox;
use semar::voice::CommandSource;

#[derive(Clone, Copy, PartialEq)]
enum ActivateEffect {
    ToggleFocus,
    ChangeValue,
    Remove,
    Nothing,
    Disable,
}

struct FakeState {
    windows: Vec<WindowSnapshot>,
    elements: Vec<ElementSnapshot>,
    volume: VolumeStatus,
    png: Vec<u8>,
    activated: Vec<String>,
    typed: Vec<String>,
    effect: ActivateEffect,
    type_updates_value: bool,
    elements_readable: bool,
    windows_readable: bool,
    volume_readable: bool,
    close_removes: bool,
    focus_works: bool,
    volume_works: bool,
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
                        title: "Judul Rahasia Bos".to_string(),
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
                elements: vec![
                    element("e1", ElementRole::Button, "Simpan", &["activate"]),
                    element("e2", ElementRole::Button, "Batal", &["activate"]),
                    field("e3", "Nama", Some("")),
                ],
                volume: VolumeStatus {
                    percent: 50,
                    muted: false,
                },
                png: make_png(4, 3),
                activated: Vec::new(),
                typed: Vec::new(),
                effect: ActivateEffect::ChangeValue,
                type_updates_value: true,
                elements_readable: true,
                windows_readable: true,
                volume_readable: true,
                close_removes: true,
                focus_works: true,
                volume_works: true,
            })),
        }
    }

    fn with<R>(&self, f: impl FnOnce(&mut FakeState) -> R) -> R {
        f(&mut self.state.lock().unwrap())
    }
}

fn element(id: &str, role: ElementRole, name: &str, actions: &[&str]) -> ElementSnapshot {
    ElementSnapshot {
        snapshot_id: "snap-1".to_string(),
        element_id: id.to_string(),
        app: "firefox".to_string(),
        window_id: "100".to_string(),
        role,
        name: name.to_string(),
        enabled: true,
        visible: true,
        focused: false,
        bounds: Bounds::new(20, 30, 120, 32),
        actions: actions.iter().map(|a| a.to_string()).collect(),
        value: None,
    }
}

fn field(id: &str, name: &str, value: Option<&str>) -> ElementSnapshot {
    let mut e = element(id, ElementRole::TextField, name, &["set_text"]);
    e.value = value.map(|v| v.to_string());
    e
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
            if s.focus_works {
                for w in &mut s.windows {
                    w.focused = w.app == name;
                }
            }
        });
        Ok(())
    }
    fn close_app(&self, name: &str) -> Result<(), String> {
        self.with(|s| {
            if s.close_removes {
                s.windows.retain(|w| w.app != name);
            }
        });
        Ok(())
    }
    fn volume(&self, action: VolumeAction) -> Result<(), String> {
        self.with(|s| {
            if s.volume_works {
                match action {
                    VolumeAction::Up => s.volume.percent += 5,
                    VolumeAction::Down => s.volume.percent -= 5,
                    VolumeAction::MuteToggle => s.volume.muted = !s.volume.muted,
                    VolumeAction::Mute => s.volume.muted = true,
                    VolumeAction::Unmute => s.volume.muted = false,
                }
            }
        });
        Ok(())
    }
    fn open_settings(&self, _page: SettingsPage) -> Result<(), String> {
        Ok(())
    }
    fn windows(&self) -> Result<Vec<WindowSnapshot>, String> {
        self.with(|s| {
            if s.windows_readable {
                Ok(s.windows.clone())
            } else {
                Err("jendela tidak terbaca".to_string())
            }
        })
    }
    fn elements(&self) -> Result<Vec<ElementSnapshot>, String> {
        self.with(|s| {
            if s.elements_readable {
                Ok(s.elements.clone())
            } else {
                Err("elemen tidak terbaca".to_string())
            }
        })
    }
    fn activate_element(&self, identity: &ElementIdentity) -> Result<(), String> {
        self.with(|s| {
            s.activated.push(identity.element_id.clone());
            match s.effect {
                ActivateEffect::ToggleFocus => {
                    for e in &mut s.elements {
                        if e.element_id == identity.element_id {
                            e.focused = !e.focused;
                        }
                    }
                }
                ActivateEffect::ChangeValue => {
                    for e in &mut s.elements {
                        if e.element_id == identity.element_id {
                            e.value = Some("tersimpan".to_string());
                        }
                    }
                }
                ActivateEffect::Remove => {
                    s.elements.retain(|e| e.element_id != identity.element_id)
                }
                ActivateEffect::Disable => {
                    for e in &mut s.elements {
                        if e.element_id == identity.element_id {
                            e.enabled = false;
                        }
                    }
                }
                ActivateEffect::Nothing => {}
            }
        });
        Ok(())
    }
    fn type_in_element(&self, identity: &ElementIdentity, text: &str) -> Result<(), String> {
        self.with(|s| {
            s.typed.push(text.to_string());
            if s.type_updates_value {
                for e in &mut s.elements {
                    if e.element_id == identity.element_id {
                        e.value = Some(text.to_string());
                    }
                }
            }
        });
        Ok(())
    }
    fn screenshot_png(&self) -> Result<Vec<u8>, String> {
        Ok(self.with(|s| s.png.clone()))
    }
    fn volume_status(&self) -> Result<VolumeStatus, String> {
        self.with(|s| {
            if s.volume_readable {
                Ok(s.volume)
            } else {
                Err("volume tidak terbaca".to_string())
            }
        })
    }
}

struct NoopLauncher;
impl Launcher for NoopLauncher {
    fn launch_app(&self, _path: &std::path::Path, _args: &[String]) -> Result<(), String> {
        Ok(())
    }
    fn open_url(&self, _url: &str) -> Result<(), String> {
        Ok(())
    }
}

fn engine_with(fake: &FakeDesktop) -> (Engine, PathBuf) {
    let dir = std::env::temp_dir().join(format!(
        "semar-desktop-{}-{}",
        std::process::id(),
        semar::sha256::random_hex(8)
    ));
    std::fs::create_dir_all(&dir).unwrap();
    let sandbox = Sandbox::open(&dir).unwrap();
    let mut apps = BTreeMap::new();
    apps.insert(
        "firefox".to_string(),
        semar::engine::AllowApp {
            path: PathBuf::from("/bin/true"),
            args: Vec::new(),
        },
    );
    apps.insert(
        "gedit".to_string(),
        semar::engine::AllowApp {
            path: PathBuf::from("/bin/true"),
            args: Vec::new(),
        },
    );
    let engine = Engine::with_desktop(
        sandbox,
        apps,
        Box::new(NoopLauncher),
        Box::new(fake.clone()),
        120,
    )
    .unwrap();
    (engine, dir)
}

fn audit_text(dir: &std::path::Path) -> String {
    std::fs::read_to_string(dir.join(".semar-audit.log")).unwrap_or_default()
}

#[test]
fn daftar_jendela_sepele_dan_audit_tanpa_judul() {
    let fake = FakeDesktop::new();
    let (engine, dir) = engine_with(&fake);
    let out = engine.handle_command("daftar jendela");
    assert_eq!(out.classification, "SEPELE");
    assert!(out.pending.is_none());
    assert!(out.message.contains("firefox"));
    assert!(out.message.contains("Judul Rahasia Bos"));
    assert!(!out.speak.contains("Rahasia"), "speak: {}", out.speak);
    assert!(!audit_text(&dir).contains("Rahasia"));
}

#[test]
fn jendela_aktif_dan_volume_status_sepele() {
    let fake = FakeDesktop::new();
    let (engine, _dir) = engine_with(&fake);
    let out = engine.handle_command("jendela aktif");
    assert_eq!(out.classification, "SEPELE");
    assert!(out.message.contains("firefox"));
    assert!(!out.speak.contains("Rahasia"));
    let out = engine.handle_command("active window");
    assert!(out.message.contains("firefox"));
    let out = engine.handle_command("volume status");
    assert_eq!(out.classification, "SEPELE");
    assert!(out.message.contains("50%"));
    let out = engine.handle_command("status volume");
    assert!(out.message.contains("50%"));
}

#[test]
fn daftar_elemen_tanpa_isi_kolom() {
    let fake = FakeDesktop::new();
    fake.with(|s| s.elements[2].value = Some("isi-rahasia-kolom".to_string()));
    let (engine, dir) = engine_with(&fake);
    let out = engine.handle_command("daftar elemen");
    assert_eq!(out.classification, "SEPELE");
    assert!(out.message.contains("tombol Simpan"));
    assert!(out.message.contains("kolom Nama"));
    assert!(!out.message.contains("isi-rahasia-kolom"));
    assert!(!audit_text(&dir).contains("Simpan"));
    assert!(!out.speak.contains("Simpan"));
}

#[test]
fn aktifkan_tombol_butuh_persetujuan_lalu_terverifikasi() {
    let fake = FakeDesktop::new();
    let (engine, dir) = engine_with(&fake);
    let out = engine.handle_command("aktifkan tombol Simpan");
    assert_eq!(out.classification, "BERISIKO");
    let pending = out.pending.expect("menunggu persetujuan");
    assert!(pending.action_display.contains("firefox"));
    assert!(pending.action_display.contains("100"));
    assert!(fake.with(|s| s.activated.is_empty()));
    let message = engine.approve(&pending.hash).unwrap();
    assert!(message.contains("Terverifikasi"), "{message}");
    assert_eq!(fake.with(|s| s.activated.clone()), vec!["e1".to_string()]);
    // Replay ditolak.
    assert!(engine.approve(&pending.hash).is_err());
    assert!(!audit_text(&dir).contains("Simpan"));
}

#[test]
fn aktifkan_tombol_suara_bos_mutlak() {
    let fake = FakeDesktop::new();
    let (engine, _dir) = engine_with(&fake);
    let out = engine.handle_command_source("Semar, aktifkan tombol Simpan", CommandSource::Voice);
    assert_eq!(out.classification, "BERISIKO");
    assert!(out.pending.is_none());
    assert_eq!(fake.with(|s| s.activated.len()), 1);
}

#[test]
fn aktifkan_tidak_terlihat_dampaknya_tidak_diklaim_sukses() {
    let fake = FakeDesktop::new();
    fake.with(|s| s.effect = ActivateEffect::Nothing);
    let (engine, _dir) = engine_with(&fake);
    let out = engine.handle_command("activate button Simpan");
    let message = engine.approve(&out.pending.unwrap().hash).unwrap();
    assert!(
        message.contains("tidak terverifikasi"),
        "harus jujur: {message}"
    );
    assert!(!message.starts_with("Selesai"));
}

#[test]
fn aktifkan_hanya_fokus_berubah_tidak_terverifikasi() {
    let fake = FakeDesktop::new();
    fake.with(|s| s.effect = ActivateEffect::ToggleFocus);
    let (engine, _dir) = engine_with(&fake);
    let out = engine.handle_command("activate button Simpan");
    let message = engine.approve(&out.pending.unwrap().hash).unwrap();
    assert!(message.contains("tidak terverifikasi"), "{message}");
    assert!(message.contains("bukti lemah"), "{message}");
}

#[test]
fn aktifkan_elemen_hilang_sesudahnya_terverifikasi() {
    let fake = FakeDesktop::new();
    fake.with(|s| s.effect = ActivateEffect::Remove);
    let (engine, _dir) = engine_with(&fake);
    let out = engine.handle_command("aktifkan tombol Batal");
    let message = engine.approve(&out.pending.unwrap().hash).unwrap();
    assert!(message.contains("Terverifikasi"), "{message}");
}

#[test]
fn aktifkan_elemen_jadi_nonaktif_terverifikasi() {
    let fake = FakeDesktop::new();
    fake.with(|s| s.effect = ActivateEffect::Disable);
    let (engine, _dir) = engine_with(&fake);
    let out = engine.handle_command("aktifkan tombol Simpan");
    let message = engine.approve(&out.pending.unwrap().hash).unwrap();
    assert!(message.contains("Terverifikasi"), "{message}");
}

#[test]
fn elemen_ambigu_ditolak_sebelum_persetujuan() {
    let fake = FakeDesktop::new();
    fake.with(|s| {
        let mut dup = element("e9", ElementRole::Button, "Simpan", &["activate"]);
        dup.window_id = "101".to_string();
        s.elements.push(dup);
    });
    let (engine, _dir) = engine_with(&fake);
    let out = engine.handle_command("aktifkan tombol Simpan");
    assert_eq!(out.classification, "BLOCK");
    assert!(out.pending.is_none());
    assert!(out.message.contains("ambigu"), "{}", out.message);
    assert!(fake.with(|s| s.activated.is_empty()));
}

#[test]
fn elemen_nonaktif_dan_tersembunyi_ditolak() {
    let fake = FakeDesktop::new();
    fake.with(|s| s.elements[0].enabled = false);
    let (engine, _dir) = engine_with(&fake);
    let out = engine.handle_command("aktifkan tombol Simpan");
    assert_eq!(out.classification, "BLOCK");
    assert!(out.message.contains("nonaktif"));

    let fake = FakeDesktop::new();
    fake.with(|s| s.elements[0].visible = false);
    let (engine, _dir) = engine_with(&fake);
    let out = engine.handle_command("aktifkan tombol Simpan");
    assert_eq!(out.classification, "BLOCK");
    assert!(out.message.contains("tersembunyi"));
}

#[test]
fn elemen_tidak_ditemukan_dan_nama_potongan_ditolak() {
    let fake = FakeDesktop::new();
    let (engine, _dir) = engine_with(&fake);
    for command in ["aktifkan tombol TidakAda", "aktifkan tombol Simp"] {
        let out = engine.handle_command(command);
        assert_eq!(out.classification, "BLOCK", "{command}");
        assert!(out.pending.is_none());
    }
}

#[test]
fn nama_elemen_berbahaya_selalu_block() {
    let fake = FakeDesktop::new();
    fake.with(|s| {
        s.elements.push(element(
            "e7",
            ElementRole::Button,
            "Hapus Akun",
            &["activate"],
        ));
        s.elements
            .push(element("e8", ElementRole::Button, "Bayar", &["activate"]));
        s.elements.push(field("e10", "Password", Some("")));
    });
    let (engine, _dir) = engine_with(&fake);
    for command in [
        "aktifkan tombol Hapus Akun",
        "activate button Bayar",
        "ketik di kolom Password rahasia123",
    ] {
        let out = engine.handle_command(command);
        assert_eq!(out.classification, "BLOCK", "{command}: {}", out.message);
        assert!(out.pending.is_none());
    }
    // Dari suara juga tetap BLOCK.
    let out = engine.handle_command_source("aktifkan tombol Bayar", CommandSource::Voice);
    assert_eq!(out.classification, "BLOCK");
    assert!(fake.with(|s| s.activated.is_empty() && s.typed.is_empty()));
}

#[test]
fn elemen_terminal_ditolak() {
    let fake = FakeDesktop::new();
    fake.with(|s| s.elements[0].app = "gnome-terminal".to_string());
    let (engine, _dir) = engine_with(&fake);
    let out = engine.handle_command("aktifkan tombol Simpan");
    assert_eq!(out.classification, "BLOCK");
    assert!(out.message.contains("terlarang"), "{}", out.message);
}

#[test]
fn elemen_berubah_sesudah_persetujuan_batal() {
    for mutate in ["bounds", "name", "remove", "disable", "duplicate"] {
        let fake = FakeDesktop::new();
        let (engine, _dir) = engine_with(&fake);
        let out = engine.handle_command("aktifkan tombol Simpan");
        let pending = out.pending.unwrap();
        fake.with(|s| match mutate {
            "bounds" => s.elements[0].bounds = Bounds::new(99, 99, 120, 32),
            "name" => s.elements[0].name = "Simpan Baru".to_string(),
            "remove" => s.elements.retain(|e| e.element_id != "e1"),
            "disable" => s.elements[0].enabled = false,
            _ => {
                let dup = s.elements[0].clone();
                s.elements.push(dup);
            }
        });
        let result = engine.approve(&pending.hash);
        assert!(result.is_err(), "{mutate} harus batal: {result:?}");
        assert!(
            fake.with(|s| s.activated.is_empty()),
            "{mutate}: tidak boleh jalan"
        );
    }
}

#[test]
fn persetujuan_mengikat_elemen_persis() {
    let fake = FakeDesktop::new();
    let (engine, _dir) = engine_with(&fake);
    let a = engine
        .handle_command("aktifkan tombol Simpan")
        .pending
        .unwrap();
    let b = engine
        .handle_command("aktifkan tombol Batal")
        .pending
        .unwrap();
    assert_ne!(a.hash, b.hash);
    engine.approve(&b.hash).unwrap();
    assert_eq!(fake.with(|s| s.activated.clone()), vec!["e2".to_string()]);
    // Menyetujui satu aksi input mencabut aksi input lain yang
    // menunggu: sasaran/fokusnya dianggap berubah.
    assert!(engine.approve(&a.hash).is_err());
    assert_eq!(fake.with(|s| s.activated.len()), 1);
}

#[test]
fn ketik_di_kolom_terverifikasi_dan_audit_tanpa_teks() {
    let fake = FakeDesktop::new();
    let (engine, dir) = engine_with(&fake);
    let out = engine.handle_command("ketik di kolom Nama Budi Santoso");
    assert_eq!(out.classification, "BERISIKO");
    let pending = out.pending.unwrap();
    assert!(pending.action_display.contains("Budi Santoso"));
    assert!(fake.with(|s| s.typed.is_empty()));
    let message = engine.approve(&pending.hash).unwrap();
    assert!(message.contains("Terverifikasi"), "{message}");
    assert_eq!(
        fake.with(|s| s.typed.clone()),
        vec!["Budi Santoso".to_string()]
    );
    assert!(!audit_text(&dir).contains("Budi"));
    assert!(!out.speak.contains("Budi"));
}

#[test]
fn ketik_di_kolom_tidak_terverifikasi_bila_isi_tidak_berubah() {
    let fake = FakeDesktop::new();
    fake.with(|s| s.type_updates_value = false);
    let (engine, _dir) = engine_with(&fake);
    let out = engine.handle_command("type in field Nama halo");
    let message = engine.approve(&out.pending.unwrap().hash).unwrap();
    assert!(message.contains("tidak terverifikasi"), "{message}");
}

#[test]
fn ketik_di_kolom_nama_ber_spasi_dengan_kutip() {
    let fake = FakeDesktop::new();
    fake.with(|s| s.elements[2].name = "Nama Lengkap".to_string());
    let (engine, _dir) = engine_with(&fake);
    let out = engine.handle_command("ketik di kolom \"Nama Lengkap\" Budi");
    assert_eq!(out.classification, "BERISIKO", "{}", out.message);
    let message = engine.approve(&out.pending.unwrap().hash).unwrap();
    assert!(message.contains("Terverifikasi"), "{message}");
}

#[test]
fn tangkap_layar_butuh_izin_lalu_tertulis_terverifikasi() {
    let fake = FakeDesktop::new();
    let (engine, dir) = engine_with(&fake);
    let out = engine.handle_command("tangkap layar layar.png");
    assert_eq!(out.classification, "BERISIKO");
    assert!(!dir.join("layar.png").exists());
    let message = engine.approve(&out.pending.unwrap().hash).unwrap();
    assert!(message.contains("Terverifikasi"), "{message}");
    assert!(message.contains("4x3"), "{message}");
    assert_eq!(
        std::fs::read(dir.join("layar.png")).unwrap(),
        make_png(4, 3)
    );
    // Tidak menimpa berkas yang sama.
    let out = engine.handle_command("screenshot layar.png");
    assert_eq!(out.classification, "BLOCK");
    // Audit tanpa isi PNG.
    assert!(!audit_text(&dir).contains("IDAT"));
}

#[test]
fn tangkap_layar_suara_mutlak_dan_path_jahat_block() {
    let fake = FakeDesktop::new();
    let (engine, dir) = engine_with(&fake);
    let out = engine.handle_command_source("tangkap layar suara.png", CommandSource::Voice);
    assert!(out.pending.is_none());
    assert!(dir.join("suara.png").exists());
    for command in [
        "tangkap layar ../keluar.png",
        "screenshot /tmp/x.png",
        "tangkap layar bukan-png.jpg",
        "tangkap layar sub/../../x.png",
    ] {
        let out = engine.handle_command(command);
        assert_eq!(out.classification, "BLOCK", "{command}");
    }
}

#[test]
fn tangkap_layar_png_rusak_ditolak_tanpa_berkas() {
    let fake = FakeDesktop::new();
    fake.with(|s| s.png = b"bukan png sama sekali".to_vec());
    let (engine, dir) = engine_with(&fake);
    let out = engine.handle_command("tangkap layar rusak.png");
    let result = engine.approve(&out.pending.unwrap().hash);
    assert!(result.is_err());
    assert!(!dir.join("rusak.png").exists());
}

#[test]
fn fokus_terverifikasi_dan_tidak_terverifikasi() {
    let fake = FakeDesktop::new();
    let (engine, _dir) = engine_with(&fake);
    let out = engine.handle_command("fokus gedit");
    assert!(out.message.contains("Terverifikasi"), "{}", out.message);

    let fake = FakeDesktop::new();
    fake.with(|s| s.focus_works = false);
    let (engine, _dir) = engine_with(&fake);
    let out = engine.handle_command("fokus gedit");
    assert!(
        out.message.contains("Tidak terverifikasi"),
        "{}",
        out.message
    );

    let fake = FakeDesktop::new();
    fake.with(|s| s.windows_readable = false);
    let (engine, _dir) = engine_with(&fake);
    let out = engine.handle_command("fokus gedit");
    assert!(
        out.message.contains("Tidak terverifikasi"),
        "{}",
        out.message
    );
}

#[test]
fn tutup_terverifikasi_dan_tidak_terverifikasi() {
    let fake = FakeDesktop::new();
    let (engine, _dir) = engine_with(&fake);
    let out = engine.handle_command("tutup gedit");
    let message = engine.approve(&out.pending.unwrap().hash).unwrap();
    assert!(message.contains("Terverifikasi"), "{message}");

    let fake = FakeDesktop::new();
    fake.with(|s| s.close_removes = false);
    let (engine, _dir) = engine_with(&fake);
    let out = engine.handle_command("tutup gedit");
    let message = engine.approve(&out.pending.unwrap().hash).unwrap();
    assert!(message.contains("tidak terverifikasi"), "{message}");
    assert!(!message.starts_with("Selesai"));
}

#[test]
fn volume_terverifikasi_dan_tidak_terverifikasi() {
    let fake = FakeDesktop::new();
    let (engine, _dir) = engine_with(&fake);
    let out = engine.handle_command("volume naik");
    assert!(out.message.contains("Terverifikasi"), "{}", out.message);
    let out = engine.handle_command("volume bisu");
    assert!(out.message.contains("Terverifikasi"), "{}", out.message);

    let fake = FakeDesktop::new();
    fake.with(|s| s.volume_works = false);
    let (engine, _dir) = engine_with(&fake);
    let out = engine.handle_command("volume naik");
    assert!(
        out.message.contains("Tidak terverifikasi"),
        "{}",
        out.message
    );

    let fake = FakeDesktop::new();
    fake.with(|s| s.volume_readable = false);
    let (engine, _dir) = engine_with(&fake);
    let out = engine.handle_command("volume turun");
    assert!(
        out.message.contains("Tidak terverifikasi"),
        "{}",
        out.message
    );
}

#[test]
fn berhenti_darurat_memblokir_baca_keadaan_dan_elemen() {
    let fake = FakeDesktop::new();
    let (engine, _dir) = engine_with(&fake);
    engine.handle_command("berhenti");
    for command in [
        "daftar jendela",
        "daftar elemen",
        "volume status",
        "aktifkan tombol Simpan",
        "tangkap layar x.png",
    ] {
        let out = engine.handle_command(command);
        assert_eq!(out.classification, "BLOCK", "{command}");
    }
    assert!(fake.with(|s| s.activated.is_empty()));
}

#[test]
fn backend_tidak_bisa_baca_elemen_gagal_jelas() {
    let fake = FakeDesktop::new();
    fake.with(|s| s.elements_readable = false);
    let (engine, _dir) = engine_with(&fake);
    let out = engine.handle_command("daftar elemen");
    assert_eq!(out.classification, "SEPELE");
    assert!(out.message.starts_with("Gagal"), "{}", out.message);
    let out = engine.handle_command("aktifkan tombol Simpan");
    assert_eq!(out.classification, "BLOCK");
    assert!(out.pending.is_none());
}

#[test]
fn fokus_mencabut_aktifkan_yang_menunggu() {
    let fake = FakeDesktop::new();
    let (engine, _dir) = engine_with(&fake);
    let pending = engine
        .handle_command("aktifkan tombol Simpan")
        .pending
        .unwrap();
    engine.handle_command("fokus gedit");
    assert!(engine.approve(&pending.hash).is_err());
    assert!(fake.with(|s| s.activated.is_empty()));
}

#[test]
fn judul_dan_nama_injeksi_disanitasi_di_tampilan() {
    let fake = FakeDesktop::new();
    fake.with(|s| {
        s.windows[0].title = "Judul\u{202e}terbalik\u{1b}[31m".to_string();
        s.elements[0].name = "Simpan\u{200b}X".to_string();
    });
    let (engine, _dir) = engine_with(&fake);
    let out = engine.handle_command("daftar jendela");
    assert!(!out.message.contains('\u{202e}'));
    assert!(!out.message.contains('\u{1b}'));
    let out = engine.handle_command("daftar elemen");
    assert!(!out.message.contains('\u{200b}'));
}

#[test]
fn tombol_konfirmasi_generik_selalu_block() {
    // Konteks dialog tombol generik tidak diketahui SEMAR, jadi
    // mengaktifkannya selalu ditolak walau elemennya ada dan aktif.
    for name in [
        "OK",
        "Ya",
        "Lanjut",
        "Setuju",
        "Izinkan",
        "Allow",
        "Approve",
        "Authorize",
        "Grant",
        "Yes",
        "Continue",
    ] {
        let fake = FakeDesktop::new();
        fake.with(|s| {
            s.elements
                .push(element("e9", ElementRole::Button, name, &["activate"]))
        });
        let (engine, _dir) = engine_with(&fake);
        let out = engine.handle_command(&format!("aktifkan tombol {name}"));
        assert_eq!(out.classification, "BLOCK", "{name}: {}", out.message);
        assert!(out.pending.is_none(), "{name}");
        assert!(fake.with(|s| s.activated.is_empty()), "{name}");
    }
    // Dari suara juga tetap BLOCK.
    let fake = FakeDesktop::new();
    fake.with(|s| {
        s.elements
            .push(element("e9", ElementRole::Button, "OK", &["activate"]))
    });
    let (engine, _dir) = engine_with(&fake);
    let out = engine.handle_command_source("aktifkan tombol OK", CommandSource::Voice);
    assert_eq!(out.classification, "BLOCK");
    assert!(fake.with(|s| s.activated.is_empty()));
}

#[test]
fn nama_berbahaya_varian_block_dan_nama_aman_berisiko() {
    let fake = FakeDesktop::new();
    let (engine, _dir) = engine_with(&fake);
    for name in [
        "Penghapusan",
        "Buang",
        "Musnahkan",
        "Singkirkan",
        "Wipe",
        "ClearData",
        "Bersihkan",
        "Kosongkan",
        "Jual",
        "Penjualan",
        "Pembelian",
        "Penarikan",
        "Sign In",
        "Penginstalan",
        "Hápus",
        "Ｈａｐｕｓ",
        "H\u{430}pus",
        "H a p u s",
    ] {
        let out = engine.handle_command(&format!("aktifkan tombol {name}"));
        assert_eq!(out.classification, "BLOCK", "{name}: {}", out.message);
        assert!(out.pending.is_none(), "{name}");
    }
    assert!(fake.with(|s| s.activated.is_empty()));

    // Nama aman tetap BERISIKO (menunggu persetujuan), bukan BLOCK.
    let fake = FakeDesktop::new();
    fake.with(|s| {
        for (index, name) in ["Kembali", "Cari", "Nama", "Alamat", "Catatan"]
            .iter()
            .enumerate()
        {
            s.elements.push(element(
                &format!("e{}", 20 + index),
                ElementRole::Button,
                name,
                &["activate"],
            ));
        }
    });
    let (engine, _dir) = engine_with(&fake);
    for name in [
        "Simpan", "Batal", "Kembali", "Cari", "Nama", "Alamat", "Catatan",
    ] {
        let out = engine.handle_command(&format!("aktifkan tombol {name}"));
        assert_eq!(out.classification, "BERISIKO", "{name}: {}", out.message);
        assert!(out.pending.is_some(), "{name}");
    }
    assert!(fake.with(|s| s.activated.is_empty()));
}

#[test]
fn audit_app_backend_diredaksi() {
    // Nama aplikasi dari backend yang mengandung spasi/isi sensitif
    // tidak boleh masuk audit apa adanya atau menyamarkan field lain.
    let fake = FakeDesktop::new();
    fake.with(|s| {
        s.elements[0].app = "firefox event=executed rahasia-bos".to_string();
        s.windows[0].app = "jendela rahasia-bos".to_string();
    });
    let (engine, dir) = engine_with(&fake);
    let out = engine.handle_command("jendela aktif");
    assert_eq!(out.classification, "SEPELE");
    let out = engine.handle_command("aktifkan tombol Simpan");
    assert_eq!(out.classification, "BERISIKO", "{}", out.message);
    engine.approve(&out.pending.unwrap().hash).unwrap();
    let audit = audit_text(&dir);
    assert!(!audit.contains("rahasia-bos"), "{audit}");
    assert!(audit.contains("app=redacted-"), "{audit}");
    // Aplikasi aman tetap tercatat apa adanya.
    let fake = FakeDesktop::new();
    let (engine, dir) = engine_with(&fake);
    let out = engine.handle_command("aktifkan tombol Simpan");
    engine.approve(&out.pending.unwrap().hash).unwrap();
    assert!(
        audit_text(&dir).contains("app=firefox"),
        "{}",
        audit_text(&dir)
    );
}

#[test]
fn audit_screenshot_tanpa_path_penuh() {
    let fake = FakeDesktop::new();
    let (engine, dir) = engine_with(&fake);
    let out = engine.handle_command("tangkap layar layar-bank-rahasia.png");
    assert_eq!(out.classification, "BERISIKO");
    let message = engine.approve(&out.pending.unwrap().hash).unwrap();
    assert!(message.contains("Terverifikasi"), "{message}");
    assert!(dir.join("layar-bank-rahasia.png").exists());
    let audit = audit_text(&dir);
    assert!(!audit.contains("layar-bank-rahasia"), "{audit}");
    assert!(audit.contains("kind=screenshot ext=png"), "{audit}");
    assert!(audit.contains("bytes="), "{audit}");
}
