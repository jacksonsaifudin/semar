//! Regresi keamanan desktop dan pengenal foreground Windows.

use std::collections::{BTreeMap, BTreeSet};
use std::path::PathBuf;

use semar::command::{classify_command, Classification};
use semar::desktop_state::{
    forbidden_keyboard_class, windows_keyboard_verdict, windows_keyboard_verdict_checked,
    WindowsForeground,
};
use semar::engine::{validate_allow_app, AllowApp, Engine};
use semar::sandbox::Sandbox;

fn blocked(command: &str) -> bool {
    let apps = BTreeSet::new();
    matches!(
        classify_command(command, &apps).0,
        Classification::Blocked(_)
    )
}

fn all_blocked(commands: &[&str]) {
    let lolos: Vec<&&str> = commands.iter().filter(|c| !blocked(c)).collect();
    assert!(lolos.is_empty(), "lolos: {lolos:?}");
}

fn fg(image: &str, class: &str, title: &str) -> WindowsForeground {
    WindowsForeground {
        process_image: image.to_string(),
        window_class: class.to_string(),
        title: title.to_string(),
        focused_child_class: None,
        target_integrity: Some(0x2000),
        own_integrity: Some(0x2000),
        is_own_process: false,
    }
}

fn all_rejected(images: &[&str]) {
    let lolos: Vec<&&str> = images
        .iter()
        .filter(|i| windows_keyboard_verdict(&fg(i, "App", "x")).is_ok())
        .collect();
    assert!(lolos.is_empty(), "lolos: {lolos:?}");
}

#[test]
fn w1_lokasi_tepercaya_harus_dari_akar_drive() {
    // Profil eksplisit: hasil tidak bergantung USERPROFILE mesin uji.
    let verdict = |image: &str| {
        windows_keyboard_verdict_checked(&fg(image, "App", "x"), Some(r"C:\Users\bos"), Some("x"))
    };
    for rejected in [
        r"C:\Users\bos\Downloads\windows\notepad.exe",
        r"C:\Users\bos\Desktop\program files\app.exe",
        r"\\server\share\windows\app.exe",
        r"C:\Windows\Temp\app.exe",
        r"C:\Windows\Tasks\app.exe",
        // AppData profil orang lain tidak pernah dipercaya, dan
        // AppData profil sendiri pun ditolak bila profil saat ini
        // adalah orang lain (pin profil).
        r"C:\Users\orang\AppData\Local\Programs\App\app.exe",
    ] {
        assert!(verdict(rejected).is_err(), "{rejected}");
    }
    for ok in [
        r"C:\Windows\System32\notepad.exe",
        r"D:\Program Files\App\app.exe",
        r"C:\Users\bos\AppData\Local\Programs\App\app.exe",
    ] {
        assert!(verdict(ok).is_ok(), "{ok}");
    }
    assert!(windows_keyboard_verdict_checked(
        &fg(
            r"C:\Users\bos\AppData\Local\Programs\App\app.exe",
            "App",
            "x"
        ),
        Some(r"C:\Users\orang"),
        Some("x"),
    )
    .is_err());
    assert!(windows_keyboard_verdict_checked(
        &fg(
            r"C:\Users\bos\AppData\Local\Programs\App\app.exe",
            "App",
            "x"
        ),
        None,
        Some("x"),
    )
    .is_err());
}

#[test]
fn w2_interpreter_berversi_dan_host_skrip() {
    all_rejected(&[
        r"C:\Program Files\WindowsApps\py\python3.12.exe",
        r"C:\Program Files\Python\python3.exe",
        r"C:\Program Files\Java\bin\javaw.exe",
        r"C:\Program Files\Ruby\bin\ruby.exe",
        r"C:\Program Files\AutoHotkey\AutoHotkey64.exe",
        r"C:\Program Files\R\bin\Rgui.exe",
        r"C:\Windows\System32\mmc.exe",
    ]);
}

#[test]
fn w3_peluncur_ssh_dan_ide_berterminal() {
    all_rejected(&[
        r"C:\Program Files\PowerToys\Microsoft.CmdPal.UI.exe",
        r"C:\Users\bos\AppData\Local\Programs\Raycast\Raycast.exe",
        r"C:\Program Files\Listary\Listary.exe",
        r"C:\Program Files\VanDyke\SecureCRT.exe",
        r"C:\Program Files\NetSarang\Xshell.exe",
        r"C:\Users\bos\AppData\Local\Programs\Microsoft VS Code\Code.exe",
        r"C:\Users\bos\AppData\Local\Programs\cursor\Cursor.exe",
        r"C:\Program Files\JetBrains\bin\idea64.exe",
        r"C:\Program Files\Microsoft Visual Studio\devenv.exe",
    ]);
}

#[test]
fn w4_explorer_punya_bilah_alamat_peluncur() {
    let cabinet = fg(r"C:\Windows\explorer.exe", "CabinetWClass", "Downloads");
    assert!(windows_keyboard_verdict(&cabinet).is_err());
}

#[test]
fn f1_judul_hud_varian_browser() {
    for title in [
        "SEMAR and 1 more page - Personal - Microsoft\u{200b} Edge",
        "SEMAR dan 2 halaman lainnya - Pribadi - Microsoft Edge",
        "SEMAR | Brave",
    ] {
        let f = fg(
            r"C:\Program Files\Edge\msedge.exe",
            "Chrome_WidgetWin_1",
            title,
        );
        assert!(windows_keyboard_verdict(&f).is_err(), "{title}");
    }
}

#[test]
fn f2_kelas_terminal_reverse_dns_dan_ide() {
    for class in [
        "org.gnome.Ptyxis",
        "org.kde.yakuake",
        "app.devsuite.Ptyxis",
        "jetbrains-idea",
        "Code",
    ] {
        let raw = format!("WM_CLASS(STRING) = \"x\", \"{class}\"");
        assert!(forbidden_keyboard_class(&raw), "{class}");
    }
}

#[test]
fn f5_url_menuju_lokal() {
    all_blocked(&[
        "buka https://127.0.0.1.nip.io/",
        "buka https://localtest.me/",
        "buka https://a.sslip.io/",
        "buka https://router.lan/",
        "buka https://nas.home/",
    ]);
}

#[test]
fn f6_combo_peluncur() {
    all_blocked(&["tekan ctrl+esc", "tekan ctrl+shift+esc"]);
}

#[test]
fn f7_nama_elemen_penyamaran_dan_sinonim() {
    all_blocked(&[
        "aktifkan tombol \u{2713}",
        "aktifkan tombol \u{1f5d1}",
        "aktifkan tombol \u{1f17f}\u{1f170}\u{1f188}",
        "aktifkan tombol P a y",
        "aktifkan tombol P\u{fe0f}ay",
        "aktifkan tombol \u{1d507}\u{1d522}\u{1d529}\u{1d522}\u{1d531}\u{1d522}",
        "ketik di kolom Passcode 1234",
        "ketik di kolom \"Kata Kunci\" x",
        "ketik di kolom Rekening 123",
        "aktifkan tombol Kartu Kredit",
        "aktifkan tombol Nonaktifkan",
        "aktifkan tombol Place Order",
    ]);
}

#[test]
fn f8_konfirmasi_generik_tambahan() {
    all_blocked(&[
        "aktifkan tombol Ya, saya yakin",
        "aktifkan tombol Allow this time",
        "aktifkan tombol Yes, I'm sure",
        "aktifkan tombol Terima",
    ]);
}

#[test]
fn f9_nama_path_windows() {
    all_blocked(&[
        "baca SEMAR-~1.LOG",
        "buat file CONIN$ x",
        "buat file CONOUT$.txt x",
        "buat file COM\u{b9} x",
    ]);
}

#[test]
fn f10_terminal_dan_interpreter_sebagai_aplikasi_izin() {
    for path in [
        "/opt/x/deepin-terminal",
        "/opt/x/mlterm",
        "/opt/x/mintty.exe",
        "/opt/x/gjs",
        "/opt/x/pypy3",
        "/opt/x/dotnet",
        "/opt/x/putty.exe",
    ] {
        let app = AllowApp {
            path: PathBuf::from(path),
            args: Vec::new(),
        };
        assert!(validate_allow_app("a", &app).is_err(), "{path}");
    }
}

#[cfg(unix)]
#[test]
fn f11_symlink_aplikasi_ditukar_sesudah_start() {
    use semar::engine::{Engine, Launcher};
    use semar::sandbox::Sandbox;
    use std::path::Path;
    use std::sync::{Arc, Mutex};

    struct Rec(Arc<Mutex<usize>>);
    impl Launcher for Rec {
        fn launch_app(&self, _: &Path, _: &[String]) -> Result<(), String> {
            *self.0.lock().unwrap() += 1;
            Ok(())
        }
        fn open_url(&self, _: &str) -> Result<(), String> {
            Ok(())
        }
    }
    let dir = std::env::temp_dir().join(format!("semar-f11-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    let link = dir.join("editor");
    std::os::unix::fs::symlink("/bin/true", &link).unwrap();
    let mut apps = BTreeMap::new();
    apps.insert(
        "editor".to_string(),
        AllowApp {
            path: link.clone(),
            args: Vec::new(),
        },
    );
    let calls = Arc::new(Mutex::new(0));
    let engine = Engine::new(
        Sandbox::open(&dir.join("box")).unwrap(),
        apps,
        Box::new(Rec(Arc::clone(&calls))),
    )
    .unwrap();
    std::fs::remove_file(&link).unwrap();
    std::os::unix::fs::symlink("/bin/false", &link).unwrap();
    engine.handle_command("buka editor");
    assert_eq!(*calls.lock().unwrap(), 0);
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn f12_ucapan_tidak_membacakan_kata_tak_dikenal() {
    let speak = semar::voice::spoken_summary(
        "BLOCK",
        "Ditolak: perintah 'rahasiaku123' tidak dikenal",
        false,
    );
    assert!(!speak.contains("rahasiaku123"), "{speak}");
}

#[test]
fn url_yang_dns_nya_menunjuk_lokal_ditolak_saat_diminta() {
    use semar::engine::Launcher;
    use std::path::Path;
    struct NoLaunch;
    impl Launcher for NoLaunch {
        fn launch_app(&self, _: &Path, _: &[String]) -> Result<(), String> {
            panic!("tidak boleh meluncurkan apa pun")
        }
        fn open_url(&self, _: &str) -> Result<(), String> {
            panic!("tidak boleh membuka URL lokal")
        }
    }
    let dir = std::env::temp_dir().join(format!("semar-url-lokal-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    let mut engine = Engine::new(
        Sandbox::open(&dir).unwrap(),
        BTreeMap::new(),
        Box::new(NoLaunch),
    )
    .unwrap();
    engine.set_url_local_check(|_| true);
    let out = engine.handle_command("buka https://contoh-publik.example/");
    assert_eq!(out.classification, "BLOCK", "{}", out.message);
    assert!(out.pending.is_none());
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn volume_bisu_nyala_terverifikasi_sesuai_arah() {
    use semar::desktop::VolumeAction;
    use semar::desktop_state::VolumeStatus;
    use semar::verify::verify_volume;
    let bersuara = VolumeStatus {
        percent: 50,
        muted: false,
    };
    let bisu = VolumeStatus {
        percent: 50,
        muted: true,
    };
    assert!(verify_volume(Some(bersuara), Some(bisu), VolumeAction::Mute).is_verified());
    assert!(!verify_volume(Some(bersuara), Some(bersuara), VolumeAction::Mute).is_verified());
    assert!(verify_volume(Some(bisu), Some(bersuara), VolumeAction::Unmute).is_verified());
    assert!(!verify_volume(Some(bisu), Some(bisu), VolumeAction::Unmute).is_verified());
}
