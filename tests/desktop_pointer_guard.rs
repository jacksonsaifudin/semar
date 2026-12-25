//! Penjaga pointer: anak jendela di bawah kursor gagal tertutup,
//! klik berkoordinat memulihkan kursor bila pemeriksaan menolak,
//! dan klik di mesin memakai pointer_guard, bukan keyboard_guard.

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};

use semar::desktop::{click_with_cursor_restore, Desktop, MouseButton, SettingsPage, VolumeAction};
use semar::desktop_state::{
    parse_mouse_location_shell, parse_xprop_pid, parse_xprop_property, toolkit_child_verdict,
    window_verdict, XpropProperty,
};
use semar::engine::{Engine, Launcher};
use semar::sandbox::Sandbox;

// ---- Anak jendela: keluaran alat palsu ----

#[test]
fn properti_absen_beda_dari_keluaran_rusak() {
    // xprop mencetak bentuk ini dengan kode keluar 0: bukan galat alat.
    assert_eq!(
        parse_xprop_property("WM_CLASS:  not found.", "WM_CLASS"),
        Some(XpropProperty::Absent)
    );
    assert_eq!(
        parse_xprop_property("WM_CLASS(STRING) = \"firefox\", \"Firefox\"", "WM_CLASS"),
        Some(XpropProperty::Present(
            "WM_CLASS(STRING) = \"firefox\", \"Firefox\"".to_string()
        ))
    );
    // Keluaran rusak/asing tidak bisa diurai: pemanggil menolak.
    for raw in [
        "",
        "WM_CLASS",
        "WM_CLASS: something else",
        "WM_CLASS(STRING)",
        "_NET_WM_PID(CARDINAL) = 123",
        "xprop: error: Invalid window id format",
    ] {
        assert_eq!(parse_xprop_property(raw, "WM_CLASS"), None, "{raw:?}");
    }
    assert_eq!(
        parse_xprop_pid("_NET_WM_PID(CARDINAL) = 4242"),
        Some(Some(4242))
    );
    assert_eq!(parse_xprop_pid("_NET_WM_PID:  not found."), Some(None));
    assert_eq!(parse_xprop_pid("_NET_WM_PID(CARDINAL) = abc"), None);
    assert_eq!(parse_xprop_pid("rusak"), None);
}

#[test]
fn anak_toolkit_tanpa_kelas_lolos_bila_judul_dan_pid_terbaca() {
    assert!(toolkit_child_verdict(Ok("Dokumen"), Ok(Some(4242)), false).is_ok());
    // Judul kosong yang terbaca sah.
    assert!(toolkit_child_verdict(Ok(""), Ok(Some(4242)), false).is_ok());
}

#[test]
fn anak_samaran_ditolak_walau_kelas_atau_tanpa_kelas() {
    // Tanpa kelas tetapi prosesnya memegang pty: terminal samaran.
    assert!(toolkit_child_verdict(Ok("Dokumen"), Ok(Some(4242)), true).is_err());
    // Berkelas jinak tetapi memegang pty: pemeriksaan penuh menolak.
    assert!(window_verdict(
        "WM_CLASS(STRING) = \"gedit\", \"Gedit\"",
        "Dokumen",
        4242,
        true
    )
    .is_err());
    // Kelas terminal terang-terangan, dan judul HUD.
    assert!(window_verdict(
        "WM_CLASS(STRING) = \"xterm\", \"XTerm\"",
        "Dokumen",
        4242,
        false
    )
    .is_err());
    assert!(toolkit_child_verdict(Ok("(1) SEMAR"), Ok(Some(4242)), false).is_err());
    assert!(window_verdict(
        "WM_CLASS(STRING) = \"gedit\", \"Gedit\"",
        "SEMAR - Chrome",
        4242,
        false
    )
    .is_err());
}

#[test]
fn kegagalan_alat_pada_anak_ditolak() {
    // Alat gagal membaca judul.
    assert!(toolkit_child_verdict(Err("xdotool gagal"), Ok(Some(4242)), false).is_err());
    // Alat gagal membaca pid.
    assert!(toolkit_child_verdict(Ok("Dokumen"), Err("xprop gagal"), false).is_err());
    // Properti pid absen dan pid nol: pemilik tidak terbukti aman.
    assert!(toolkit_child_verdict(Ok("Dokumen"), Ok(None), false).is_err());
    assert!(toolkit_child_verdict(Ok("Dokumen"), Ok(Some(0)), false).is_err());
    assert!(window_verdict(
        "WM_CLASS(STRING) = \"gedit\", \"Gedit\"",
        "Dokumen",
        0,
        false
    )
    .is_err());
}

#[test]
fn posisi_kursor_shell_termasuk_negatif() {
    assert_eq!(
        parse_mouse_location_shell("X=300\nY=400\nSCREEN=0\nWINDOW=12345"),
        Some((300, 400))
    );
    assert_eq!(
        parse_mouse_location_shell("X=-1920\nY=-10\nSCREEN=0\nWINDOW=1"),
        Some((-1920, -10))
    );
    assert_eq!(parse_mouse_location_shell("X=300"), None);
    assert_eq!(parse_mouse_location_shell("rusak"), None);
}

// ---- Urutan klik berkoordinat ----

#[derive(Clone, Default)]
struct Harness {
    log: Arc<Mutex<Vec<String>>>,
}

impl Harness {
    fn push(&self, entry: String) {
        self.log.lock().unwrap().push(entry);
    }
    fn log(&self) -> Vec<String> {
        self.log.lock().unwrap().clone()
    }
}

#[test]
fn klik_ditolak_pemeriksa_memulihkan_kursor_tanpa_klik() {
    let h = Harness::default();
    let save = h.clone();
    let move_to = h.clone();
    let restore = h.clone();
    let guard = h.clone();
    let click = h.clone();
    let result = click_with_cursor_restore(
        Some((300, 400)),
        1,
        move || {
            save.push("SAVE".to_string());
            Ok((10, 20))
        },
        move |x, y| {
            move_to.push(format!("MOVE {x} {y}"));
            Ok(())
        },
        move |x, y| {
            restore.push(format!("MOVE {x} {y}"));
            Ok(())
        },
        move || {
            guard.push("GUARD".to_string());
            Err("terminal di bawah kursor".to_string())
        },
        move || {
            click.push("CLICK".to_string());
            Ok(())
        },
    );
    assert!(result.is_err());
    assert_eq!(
        h.log(),
        vec!["SAVE", "MOVE 300 400", "GUARD", "MOVE 10 20"],
        "pindah, ditolak, pulih, dan tidak ada CLICK"
    );
}

#[test]
fn klik_lolos_tidak_memulihkan_dan_posisi_tak_terbaca_tidak_bergerak() {
    let h = Harness::default();
    let (save, move_to, restore, guard, click) =
        (h.clone(), h.clone(), h.clone(), h.clone(), h.clone());
    click_with_cursor_restore(
        Some((300, 400)),
        2,
        move || {
            save.push("SAVE".to_string());
            Ok((10, 20))
        },
        move |x, y| {
            move_to.push(format!("MOVE {x} {y}"));
            Ok(())
        },
        move |x, y| {
            restore.push(format!("MOVE {x} {y}"));
            Ok(())
        },
        move || {
            guard.push("GUARD".to_string());
            Ok(())
        },
        move || {
            click.push("CLICK".to_string());
            Ok(())
        },
    )
    .unwrap();
    assert_eq!(
        h.log(),
        vec!["SAVE", "MOVE 300 400", "GUARD", "CLICK", "GUARD", "CLICK"]
    );

    // Posisi lama tidak terbaca: kursor tidak bergerak sama sekali.
    let h = Harness::default();
    let (move_to, click) = (h.clone(), h.clone());
    let result = click_with_cursor_restore(
        Some((300, 400)),
        1,
        || Err("posisi tidak terbaca".to_string()),
        move |x, y| {
            move_to.push(format!("MOVE {x} {y}"));
            Ok(())
        },
        |_, _| Ok(()),
        || Ok(()),
        move || {
            click.push("CLICK".to_string());
            Ok(())
        },
    );
    assert!(result.is_err());
    assert!(h.log().is_empty(), "{:?}", h.log());

    // Tanpa koordinat: tidak ada simpan/pindah/pulih.
    let h = Harness::default();
    let (save, move_to, restore, guard, click) =
        (h.clone(), h.clone(), h.clone(), h.clone(), h.clone());
    click_with_cursor_restore(
        None,
        1,
        move || {
            save.push("SAVE".to_string());
            Ok((10, 20))
        },
        move |x, y| {
            move_to.push(format!("MOVE {x} {y}"));
            Ok(())
        },
        move |x, y| {
            restore.push(format!("MOVE {x} {y}"));
            Ok(())
        },
        move || {
            guard.push("GUARD".to_string());
            Ok(())
        },
        move || {
            click.push("CLICK".to_string());
            Ok(())
        },
    )
    .unwrap();
    assert_eq!(h.log(), vec!["GUARD", "CLICK"]);
}

// ---- Mesin: klik memakai pointer_guard, bukan keyboard_guard ----

struct NullLauncher;
impl Launcher for NullLauncher {
    fn launch_app(&self, _: &Path, _: &[String]) -> Result<(), String> {
        Ok(())
    }
    fn open_url(&self, _: &str) -> Result<(), String> {
        Ok(())
    }
}

#[derive(Clone, Default)]
struct FakeDesktop {
    log: Arc<Mutex<Vec<&'static str>>>,
    keyboard_ok: bool,
    pointer_ok: bool,
}

impl FakeDesktop {
    fn push(&self, entry: &'static str) -> Result<(), String> {
        self.log.lock().unwrap().push(entry);
        Ok(())
    }
    fn log(&self) -> Vec<&'static str> {
        self.log.lock().unwrap().clone()
    }
}

impl Desktop for FakeDesktop {
    fn keyboard_guard(&self) -> Result<(), String> {
        self.log.lock().unwrap().push("keyboard_guard");
        if self.keyboard_ok {
            Ok(())
        } else {
            Err("fokus terminal".to_string())
        }
    }
    fn pointer_guard(&self) -> Result<(), String> {
        self.log.lock().unwrap().push("pointer_guard");
        if self.pointer_ok {
            Ok(())
        } else {
            Err("terminal di bawah kursor".to_string())
        }
    }
    fn type_text(&self, _: &str) -> Result<(), String> {
        self.push("type")
    }
    fn press_key(&self, _: &str) -> Result<(), String> {
        self.push("key")
    }
    fn move_mouse(&self, _: u32, _: u32) -> Result<(), String> {
        self.push("move")
    }
    fn click_mouse(&self, _: MouseButton, _: u32, _: Option<(u32, u32)>) -> Result<(), String> {
        self.push("click")
    }
    fn scroll(&self, _: i32) -> Result<(), String> {
        self.push("scroll")
    }
    fn focus_app(&self, _: &str) -> Result<(), String> {
        self.push("focus")
    }
    fn close_app(&self, _: &str) -> Result<(), String> {
        self.push("close")
    }
    fn volume(&self, _: VolumeAction) -> Result<(), String> {
        self.push("volume")
    }
    fn open_settings(&self, _: SettingsPage) -> Result<(), String> {
        self.push("settings")
    }
}

fn engine_with(tag: &str, desktop: FakeDesktop) -> (Engine, PathBuf) {
    let dir = std::env::temp_dir().join(format!(
        "semar-pointer-{tag}-{}-{}",
        std::process::id(),
        semar::sha256::random_hex(4)
    ));
    let sandbox = Sandbox::open(&dir).unwrap();
    let engine = Engine::with_desktop(
        sandbox,
        BTreeMap::new(),
        Box::new(NullLauncher),
        Box::new(desktop),
        120,
    )
    .unwrap();
    (engine, dir)
}

#[test]
fn klik_tanpa_koordinat_ditolak_pointer_guard_tanpa_keyboard_guard() {
    let desktop = FakeDesktop {
        keyboard_ok: true,
        pointer_ok: false,
        ..FakeDesktop::default()
    };
    let (engine, dir) = engine_with("tolak", desktop.clone());
    let pending = engine.handle_command("klik kanan").pending.unwrap();
    assert!(engine.approve(&pending.hash).is_err());
    assert_eq!(desktop.log(), vec!["pointer_guard"]);
    std::fs::remove_dir_all(&dir).ok();
}

#[test]
fn klik_tidak_lagi_dinilai_jendela_berfokus() {
    // Fokus di terminal tetapi jendela di bawah kursor aman: klik
    // jalan, karena klik mendarat di bawah penunjuk.
    let desktop = FakeDesktop {
        keyboard_ok: false,
        pointer_ok: true,
        ..FakeDesktop::default()
    };
    let (engine, dir) = engine_with("fokus-terminal", desktop.clone());
    let pending = engine.handle_command("klik kanan").pending.unwrap();
    engine.approve(&pending.hash).unwrap();
    assert_eq!(desktop.log(), vec!["pointer_guard", "click"]);
    std::fs::remove_dir_all(&dir).ok();
}

#[test]
fn klik_berkoordinat_tanpa_pra_cek_mesin_backend_yang_memeriksa() {
    // Kursor belum di tujuan saat mesin berjalan: pra-cek pointer
    // maupun keyboard di mesin akan menilai jendela yang salah.
    // Backend memeriksa sesudah memindah kursor (dan memulihkan
    // posisi lama bila menolak, dibuktikan harness di atas).
    let desktop = FakeDesktop {
        keyboard_ok: false,
        pointer_ok: false,
        ..FakeDesktop::default()
    };
    let (engine, dir) = engine_with("koordinat", desktop.clone());
    let pending = engine.handle_command("klik 300 400").pending.unwrap();
    engine.approve(&pending.hash).unwrap();
    assert_eq!(desktop.log(), vec!["click"]);
    std::fs::remove_dir_all(&dir).ok();
}

struct BareDesktop;
impl Desktop for BareDesktop {
    fn type_text(&self, _: &str) -> Result<(), String> {
        Ok(())
    }
    fn press_key(&self, _: &str) -> Result<(), String> {
        Ok(())
    }
    fn move_mouse(&self, _: u32, _: u32) -> Result<(), String> {
        Ok(())
    }
    fn click_mouse(&self, _: MouseButton, _: u32, _: Option<(u32, u32)>) -> Result<(), String> {
        Ok(())
    }
    fn scroll(&self, _: i32) -> Result<(), String> {
        Ok(())
    }
    fn focus_app(&self, _: &str) -> Result<(), String> {
        Ok(())
    }
    fn close_app(&self, _: &str) -> Result<(), String> {
        Ok(())
    }
    fn volume(&self, _: VolumeAction) -> Result<(), String> {
        Ok(())
    }
    fn open_settings(&self, _: SettingsPage) -> Result<(), String> {
        Ok(())
    }
}

#[test]
fn pointer_guard_bawaan_menolak() {
    assert!(BareDesktop.pointer_guard().is_err());
    assert!(BareDesktop.keyboard_guard().is_err());
}

// ---- Token Windows: hardlink ditolak pada handle ----

#[cfg(windows)]
#[test]
fn hardlink_windows_ditolak_tautan_tunggal_lolos() {
    let dir = std::env::temp_dir().join(format!(
        "semar-hardlink-{}-{}",
        std::process::id(),
        semar::sha256::random_hex(4)
    ));
    std::fs::create_dir_all(&dir).unwrap();
    let token = dir.join("token.txt");
    std::fs::write(&token, "rahasia").unwrap();
    {
        let file = std::fs::File::open(&token).unwrap();
        assert!(semar::sandbox::reject_hardlink(&file).is_ok());
    }
    std::fs::hard_link(&token, dir.join("token-tautan.txt")).unwrap();
    {
        let file = std::fs::File::open(&token).unwrap();
        assert!(semar::sandbox::reject_hardlink(&file).is_err());
    }
    std::fs::remove_dir_all(&dir).ok();
}

#[test]
fn pindah_gagal_dan_pulih_gagal_tidak_meninggalkan_kursor_diam_diam() {
    // Pemindahan yang gagal sesudah kursor sebagian berpindah
    // (mis. alat bantu kehabisan waktu sesudah mousemove) wajib
    // mencoba memulihkan posisi lama, sama seperti penolakan
    // pemeriksa.
    let h = Harness::default();
    let (move_to, restore, click) = (h.clone(), h.clone(), h.clone());
    let result = click_with_cursor_restore(
        Some((300, 400)),
        1,
        || Ok((10, 20)),
        move |x, y| {
            move_to.push(format!("MOVE {x} {y}"));
            Err("alat bantu kehabisan waktu".to_string())
        },
        move |x, y| {
            restore.push(format!("MOVE {x} {y}"));
            Ok(())
        },
        || Ok(()),
        move || {
            click.push("CLICK".to_string());
            Ok(())
        },
    );
    assert!(result.is_err());
    assert_eq!(h.log(), vec!["MOVE 300 400", "MOVE 10 20"]);

    // Pemulihan yang ikut gagal tidak ditelan: galatnya disebut
    // supaya Bos tahu kursor mungkin tertinggal di tujuan.
    let result = click_with_cursor_restore(
        Some((300, 400)),
        1,
        || Ok((10, 20)),
        |_, _| Ok(()),
        |_, _| Err("xdotool tidak jalan".to_string()),
        || Err("terminal di bawah kursor".to_string()),
        || Ok(()),
    );
    let reason = result.unwrap_err();
    assert!(reason.contains("terminal di bawah kursor"), "{reason}");
    assert!(reason.contains("gagal dipulihkan"), "{reason}");
}
