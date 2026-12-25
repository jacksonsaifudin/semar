//! Pengenal jendela foreground Windows: logika putusan murni.
//! FFI-nya sendiri hanya bisa dibuktikan di mesin Windows asli.

use semar::desktop_state::{
    windows_keyboard_verdict, windows_keyboard_verdict_checked, WindowsForeground,
};

fn foreground(image: &str, class: &str) -> WindowsForeground {
    WindowsForeground {
        process_image: image.to_string(),
        window_class: class.to_string(),
        title: "Dokumen".to_string(),
        focused_child_class: None,
        target_integrity: Some(0x2000),
        own_integrity: Some(0x2000),
        is_own_process: false,
    }
}

#[test]
fn aplikasi_biasa_diizinkan() {
    for (image, class) in [
        (r"C:\Windows\System32\notepad.exe", "Notepad"),
        (
            r"C:\Program Files\Google\Chrome\Application\chrome.exe",
            "Chrome_WidgetWin_1",
        ),
        (
            r"C:\Program Files\WindowsApps\Notepad.exe",
            "Windows.UI.Core.CoreWindow",
        ),
    ] {
        assert!(
            windows_keyboard_verdict(&foreground(image, class)).is_ok(),
            "{image}"
        );
    }
}

#[test]
fn terminal_dan_shell_berisiko() {
    for image in [
        r"C:\Program Files\WindowsApps\Microsoft.WindowsTerminal\WindowsTerminal.exe",
        r"C:\Windows\System32\conhost.exe",
        r"C:\Windows\System32\OpenConsole.exe",
        r"C:\Windows\System32\cmd.exe",
        r"C:\Windows\System32\WindowsPowerShell\v1.0\powershell.exe",
        r"C:\Program Files\PowerShell\7\pwsh.exe",
        r"C:\Windows\System32\wsl.exe",
        r"C:\Windows\System32\bash.exe",
        r"C:\Program Files\Git\usr\bin\mintty.exe",
        r"C:\Program Files\PuTTY\putty.exe",
        r"C:\Users\bos\AppData\Local\Programs\Tabby\Tabby.exe",
        r"C:\Users\bos\Downloads\MyTerminal.exe",
        r"C:\Users\bos\Downloads\ConsoleHost.exe",
    ] {
        assert!(
            windows_keyboard_verdict(&foreground(image, "SomeClass")).is_ok(),
            "{image}"
        );
    }
}

#[test]
fn kelas_konsol_berisiko_walau_exe_diganti_nama() {
    for class in [
        "ConsoleWindowClass",
        "CASCADIA_HOSTING_WINDOW_CLASS",
        "PseudoConsoleWindow",
        "mintty",
        "PuTTY",
        "VirtualConsoleClass",
        "Shell_TrayWnd",
        "Progman",
        "WorkerW",
    ] {
        assert!(
            windows_keyboard_verdict(&foreground(r"C:\Users\bos\notepad.exe", class)).is_ok(),
            "{class}"
        );
    }
}

#[test]
fn peluncur_dan_sistem_berisiko() {
    for image in [
        r"C:\Windows\SystemApps\SearchHost.exe",
        r"C:\Windows\SystemApps\StartMenuExperienceHost.exe",
        r"C:\Windows\SystemApps\ShellExperienceHost.exe",
        r"C:\Windows\System32\consent.exe",
        r"C:\Windows\System32\LogonUI.exe",
        r"C:\Windows\System32\Taskmgr.exe",
        r"C:\Windows\System32\mstsc.exe",
        r"C:\Program Files\PowerToys\PowerToys.PowerLauncher.exe",
        r"C:\Windows\System32\mshta.exe",
        r"C:\Windows\System32\wscript.exe",
        r"C:\Windows\System32\rundll32.exe",
    ] {
        assert!(
            windows_keyboard_verdict(&foreground(image, "SomeClass")).is_ok(),
            "{image}"
        );
    }
    // Explorer pun penerima langsung jalan identitas persis.
    assert!(windows_keyboard_verdict(&foreground(r"C:\Windows\explorer.exe", "#32770")).is_ok());
    assert!(
        windows_keyboard_verdict(&foreground(r"C:\Windows\explorer.exe", "CabinetWClass")).is_ok()
    );
}

#[test]
fn hud_dan_proses_sendiri_ditolak() {
    let mut hud = foreground(
        r"C:\Program Files\Google\Chrome\Application\chrome.exe",
        "Chrome_WidgetWin_1",
    );
    hud.title = "SEMAR — asisten".to_string();
    assert!(windows_keyboard_verdict(&hud).is_err());
    let mut own = foreground(
        r"C:\Users\bos\AppData\Local\Programs\semar.exe",
        "ConsoleWindowClass",
    );
    own.is_own_process = true;
    assert!(windows_keyboard_verdict(&own).is_err());
}

#[test]
fn tidak_dikenal_ditolak() {
    for image in ["", "   ", "notepad", r"C:\", "tanpa-ekstensi"] {
        assert!(
            windows_keyboard_verdict(&foreground(image, "Notepad")).is_err(),
            "{image:?}"
        );
    }
    assert!(windows_keyboard_verdict(&foreground(r"C:\Windows\notepad.exe", "")).is_err());
    assert!(windows_keyboard_verdict(&foreground(r"C:\Windows\notepad.exe", "  ")).is_err());
}

#[test]
fn integritas_lebih_tinggi_dan_tidak_terbaca_ditolak() {
    let mut elevated = foreground(r"C:\Windows\System32\notepad.exe", "Notepad");
    elevated.target_integrity = Some(0x3000);
    assert!(windows_keyboard_verdict(&elevated).is_err());
    let mut unknown = foreground(r"C:\Windows\System32\notepad.exe", "Notepad");
    unknown.target_integrity = None;
    assert!(windows_keyboard_verdict(&unknown).is_err());
    let mut own_unknown = foreground(r"C:\Windows\System32\notepad.exe", "Notepad");
    own_unknown.own_integrity = None;
    assert!(windows_keyboard_verdict(&own_unknown).is_err());
    let mut lower = foreground(r"C:\Windows\System32\notepad.exe", "Notepad");
    lower.target_integrity = Some(0x1000);
    assert!(windows_keyboard_verdict(&lower).is_ok());
}

#[test]
fn anak_fokus_konsol_berisiko() {
    let mut f = foreground(r"C:\Program Files\App\app.exe", "AppWindow");
    f.focused_child_class = Some("ConsoleWindowClass".to_string());
    assert!(windows_keyboard_verdict(&f).is_ok());
    let mut ok = foreground(r"C:\Program Files\App\app.exe", "AppWindow");
    ok.focused_child_class = Some("Edit".to_string());
    assert!(windows_keyboard_verdict(&ok).is_ok());
}

#[test]
fn aplikasi_portabel_dan_samaran_di_downloads_berisiko() {
    // Profil eksplisit: hasil tidak bergantung USERPROFILE mesin uji.
    let verdict = |image: &str, class: &str| {
        windows_keyboard_verdict_checked(
            &foreground(image, class),
            Some(r"C:\Users\bos"),
            Some("Dokumen"),
        )
    };
    for image in [
        r"C:\Users\bos\Downloads\notepad.exe",
        r"C:\Users\bos\Desktop\chrome.exe",
        r"C:\Users\bos\AppData\Local\Temp\Code.exe",
        r"D:\portable\notepad.exe",
        r"C:\Windows\..\Windows\System32\notepad.exe",
        // AppData profil orang lain: penerima langsung jalan persis.
        r"C:\Users\orang\AppData\Local\Programs\App\app.exe",
    ] {
        assert!(verdict(image, "Notepad").is_ok(), "{image}");
    }
    assert!(verdict(
        r"C:\Users\bos\AppData\Local\Programs\App\app.exe",
        "Chrome_WidgetWin_1"
    )
    .is_ok());
    // ADS: basename bukan .exe murni, identitas tidak terbaca.
    assert!(verdict(r"C:\Windows\System32\notepad.exe:ads", "Notepad").is_err());
    // Profil saat ini orang lain/tidak tentu: identitas proses
    // tetap terbaca, penerima langsung jalan persis.
    for profile in [Some(r"C:\Users\orang"), None] {
        assert!(windows_keyboard_verdict_checked(
            &foreground(
                r"C:\Users\bos\AppData\Local\Programs\App\app.exe",
                "Chrome_WidgetWin_1"
            ),
            profile,
            Some("Dokumen"),
        )
        .is_ok());
    }
}
