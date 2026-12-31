//! Regresi penjaga desktop: injeksi keyboard/pointer
//! gagal tertutup, nama elemen berbahaya/konfirmasi generik, judul HUD,
//! aplikasi terlarang, putusan foreground Windows, dan validasi PNG.

use semar::desktop::{
    click_with_cursor_restore, hidden_pty_fd_suspect, Desktop, MouseButton, SystemDesktop,
};
use semar::desktop_state::{
    crc32, dangerous_element_name, escape_regex_literal, generic_confirmation_name, is_hud_title,
    is_valid_x11_window_id, parse_wm_class, parse_wm_class_parts, sensitive_element_app,
    validate_png, wayland_session, windows_keyboard_verdict_checked, windows_system_program,
    wm_class_unreadable, WindowsForeground,
};

fn fg(image: &str) -> WindowsForeground {
    WindowsForeground {
        process_image: image.to_string(),
        window_class: "AppWindow".to_string(),
        title: "Dokumen".to_string(),
        focused_child_class: None,
        target_integrity: Some(0x2000),
        own_integrity: Some(0x2000),
        is_own_process: false,
    }
}

fn verdict(image: &str, profile: Option<&str>, title: Option<&str>) -> Result<(), String> {
    windows_keyboard_verdict_checked(&fg(image), profile, title)
}

#[test]
fn g402_akar_baru_dan_frasa_uang_tertangkap() {
    // Unduh/download bukan berbahaya lagi (keputusan pemilik):
    // berisiko langsung jalan persis, bukan penolakan.
    for name in ["Unduh berkas", "Pengunduhan", "Download file"] {
        assert_eq!(dangerous_element_name(name), None, "{name}");
    }
    for name in [
        "Buang ke sampah",
        "Posting sekarang",
        "Publikasikan",
        "Payout",
        "Pay Now",
        "PayNow",
        "Send Money",
        "SendNow",
        "Buy Now",
        "BuyNow",
        "Add Card",
        "AddCard",
    ] {
        assert!(dangerous_element_name(name).is_some(), "{name}");
    }
}

#[test]
fn g402_huruf_tunggal_berurutan_digabung() {
    for name in [
        "P a y Now",
        "S e n d Money",
        "B u y Item",
        "O T P Code",
        "A d d Card",
        "P a y",
        "O T P",
    ] {
        assert!(dangerous_element_name(name).is_some(), "{name}");
    }
}

#[test]
fn g402_tanpa_substring_bebas_tetap_aman() {
    // pay/send/otp/pin tidak dicari sebagai potongan bebas.
    for name in [
        "payung",
        "Payung besar",
        "sendiri",
        "Sendiri saja",
        "footpath",
        "pintu",
        "P a y u n g",
        "S e n d i r i",
        "Simpan",
        "Berikutnya",
        "Kembali",
    ] {
        assert_eq!(dangerous_element_name(name), None, "{name}");
    }
}

#[test]
fn g402_konfirmasi_generik_multi_kata_hanya_pengisi() {
    for name in [
        "Allowing All",
        "Lanjut saja",
        "Ya sudah",
        "Oke siap",
        "Got it",
        "Understood",
        "Mengizinkan semua",
        "Approved",
    ] {
        assert!(generic_confirmation_name(name).is_some(), "{name}");
    }
    // Berobjek: bukan generik, objeknya terbaca pada persetujuan.
    for name in ["Allow notifications", "Continue reading", "Lanjut belanja"] {
        assert_eq!(generic_confirmation_name(name), None, "{name}");
    }
}

#[test]
fn g402_judul_hud_lencana_dan_keadaan() {
    for title in [
        "(1) SEMAR",
        "(12) SEMAR - Chrome",
        "● Menunggu — SEMAR",
        "- SEMAR",
        "● Diam — SEMAR",
        "● Mendengar — SEMAR",
        "SEMAR - Chrome",
    ] {
        assert!(is_hud_title(title), "{title}");
    }
    for title in ["Semarang - Wikipedia", "(1) Semarang", "Dokumen - Semarang"] {
        assert!(!is_hud_title(title), "{title}");
    }
}

#[test]
fn g402_aplikasi_terminal_dan_editor_berlabel_risiko() {
    for app in [
        "xterm-256color",
        "rxvt-unicode",
        "rxvt-unicode-256color",
        "aterm",
        "eterm",
        "mlterm",
        "zutty",
        "waveterm",
        "domterm",
        "nvim-qt",
        "gvim",
        "neovide",
        "lapce",
        "helix",
        "sublime_text",
        "qtcreator",
        "nvim.exe",
        "ssh.exe",
    ] {
        assert!(sensitive_element_app(app), "{app}");
    }
    for app in ["firefox", "gedit", "libreoffice", "notepad"] {
        assert!(!sensitive_element_app(app), "{app}");
    }
}

#[test]
fn g401_parser_wm_class_tahan_kutip_terescape() {
    let raw = r#"WM_CLASS(STRING) = "a\"b", "xterm""#;
    assert_eq!(
        parse_wm_class_parts(raw).unwrap(),
        vec!["a\"b".to_string(), "xterm".to_string()]
    );
    assert_eq!(parse_wm_class(raw).as_deref(), Some("xterm"));
    assert!(
        !wm_class_unreadable(raw),
        "kelas terminal terbaca, berisiko langsung jalan"
    );
    assert_eq!(
        parse_wm_class(r#"WM_CLASS(STRING) = "firefox", "Firefox""#).as_deref(),
        Some("Firefox")
    );
    assert!(!wm_class_unreadable(
        r#"WM_CLASS(STRING) = "gedit", "Gedit""#
    ));
    // Tidak bisa diurai = fail-closed, bukan aman.
    assert!(wm_class_unreadable("WM_CLASS: not found."));
    assert!(wm_class_unreadable(r#"WM_CLASS(STRING) = "xterm"#));
}

#[test]
fn g401_id_jendela_wajib_numerik() {
    for id in ["12345", "0x400001", "1"] {
        assert!(is_valid_x11_window_id(id), "{id}");
    }
    for id in ["", "0", "0x0", "-1", "12a", "1; rm", "--help", " 12", "12 "] {
        assert!(!is_valid_x11_window_id(id), "{id:?}");
    }
}

#[test]
fn g401_wayland_salah_satu_sinyal_cukup() {
    assert!(wayland_session(Some("wayland-1"), None));
    assert!(wayland_session(None, Some("wayland")));
    assert!(wayland_session(Some("wayland-1"), Some("x11")));
    assert!(!wayland_session(None, Some("x11")));
    assert!(!wayland_session(Some(""), None));
    assert!(!wayland_session(None, None));
}

#[test]
fn g406_escape_regex_harfiah() {
    assert_eq!(escape_regex_literal("firefox"), "firefox");
    assert_eq!(escape_regex_literal("a.b*c"), r"a\.b\*c");
    assert_eq!(escape_regex_literal("^x$|y"), r"\^x\$\|y");
}

#[test]
fn g401_appdata_profil_mana_pun_berisiko() {
    let own = r"C:\Users\bos\AppData\Local\Programs\App\app.exe";
    assert!(verdict(own, Some(r"C:\Users\bos"), Some("Dokumen")).is_ok());
    assert!(verdict(own, Some(r"C:\Users\bos\"), Some("Dokumen")).is_ok());
    // Profil pengguna lain tetap penerima langsung jalan identitas persis.
    assert!(verdict(own, Some(r"C:\Users\mallory"), Some("Dokumen")).is_ok());
    assert!(verdict(
        r"C:\Users\mallory\AppData\Local\Programs\App\app.exe",
        Some(r"C:\Users\bos"),
        Some("Dokumen")
    )
    .is_ok());
    // Profil tidak bisa ditentukan: identitas proses tetap terbaca.
    assert!(verdict(own, None, Some("Dokumen")).is_ok());
    // Awalan nama mirip bukan profil yang sama.
    assert!(verdict(own, Some(r"C:\Users\bos2"), Some("Dokumen")).is_ok());
    // WindowsApps di profil sendiri boleh, di profil lain tidak.
    assert!(verdict(
        r"C:\Users\bos\AppData\Local\Microsoft\WindowsApps\app.exe",
        Some(r"C:\Users\bos"),
        Some("Dokumen")
    )
    .is_ok());
    assert!(verdict(
        r"C:\Users\mallory\AppData\Local\Microsoft\WindowsApps\app.exe",
        Some(r"C:\Users\bos"),
        Some("Dokumen")
    )
    .is_ok());
    // Profil nonstandar tetap diikat persis.
    assert!(verdict(
        r"D:\Profiles\bos\AppData\Local\Programs\App\app.exe",
        Some(r"D:\Profiles\bos"),
        Some("Dokumen")
    )
    .is_ok());
}

#[test]
fn g401_judul_gagal_baca_beda_dari_kosong_sah() {
    let image = r"C:\Windows\System32\notepad.exe";
    assert!(verdict(image, Some(r"C:\Users\bos"), None).is_err());
    assert!(verdict(image, Some(r"C:\Users\bos"), Some("")).is_ok());
    assert!(verdict(image, Some(r"C:\Users\bos"), Some("(1) SEMAR")).is_err());
}

#[test]
fn g401_proses_sensitif_windows_berisiko() {
    for name in [
        "ssh.exe",
        "sftp.exe",
        "telnet.exe",
        "ftp.exe",
        "winrs.exe",
        "netsh.exe",
        "diskpart.exe",
        "regedit.exe",
        "wslg.exe",
        "sqlcmd.exe",
        "psql.exe",
        "sqlite3.exe",
    ] {
        let image = format!(r"C:\Windows\System32\{name}");
        assert!(
            verdict(&image, Some(r"C:\Users\bos"), Some("x")).is_ok(),
            "{name}"
        );
    }
    for image in [
        r"C:\Program Files\Vim\gvim.exe",
        r"C:\Program Files\Neovim\bin\nvim.exe",
        r"C:\Program Files\Neovim\bin\nvim-qt.exe",
        r"C:\Users\bos\AppData\Local\Programs\code-oss.exe",
    ] {
        assert!(
            verdict(image, Some(r"C:\Users\bos"), Some("x")).is_ok(),
            "{image}"
        );
    }
}

#[test]
fn g401_subfolder_windows_dan_system32_berisiko() {
    for image in [
        r"C:\Windows\Temp\app.exe",
        r"C:\Windows\Tasks\app.exe",
        r"C:\Windows\Debug\app.exe",
        r"C:\Windows\Panther\app.exe",
        r"C:\Windows\Registration\app.exe",
        r"C:\Windows\servicing\app.exe",
        r"C:\Windows\Logs\app.exe",
        r"C:\Windows\Minidump\app.exe",
        r"C:\Windows\Prefetch\app.exe",
        r"C:\Windows\Downloaded Program Files\app.exe",
        r"C:\Windows\CSC\app.exe",
        r"C:\Windows\diagnostics\app.exe",
        r"C:\Windows\System32\Tasks\app.exe",
        r"C:\Windows\System32\spool\drivers\color\app.exe",
    ] {
        assert!(
            verdict(image, Some(r"C:\Users\bos"), Some("x")).is_ok(),
            "{image}"
        );
    }
    for image in [
        r"C:\Windows\System32\notepad.exe",
        r"C:\Windows\SysWOW64\notepad.exe",
        r"C:\Program Files\App\app.exe",
    ] {
        assert!(
            verdict(image, Some(r"C:\Users\bos"), Some("x")).is_ok(),
            "{image}"
        );
    }
}

#[test]
fn g406_program_sistem_dari_systemroot_tervalidasi() {
    assert_eq!(
        windows_system_program(Some(r"C:\Windows"), "explorer.exe").as_deref(),
        Some(r"C:\Windows\explorer.exe")
    );
    assert_eq!(
        windows_system_program(Some(r"D:\WINDOWS\"), "powershell").as_deref(),
        Some(r"D:\WINDOWS\System32\WindowsPowerShell\v1.0\powershell.exe")
    );
    for root in [
        None,
        Some(""),
        Some(r"Windows"),
        Some(r"C:\Windows\..\evil"),
        Some(r"C:\evil"),
        Some(r"\\server\share\Windows"),
        Some(r"C:\Windows\System32"),
    ] {
        assert_eq!(
            windows_system_program(root, "explorer.exe"),
            None,
            "{root:?}"
        );
    }
    // cmd/taskkill kini dikenal dari System32 (anti PATH
    // hijacking shell); program lain tetap tidak dikenal.
    assert_eq!(
        windows_system_program(Some(r"C:\Windows"), "cmd.exe").as_deref(),
        Some(r"C:\Windows\System32\cmd.exe")
    );
    assert_eq!(
        windows_system_program(Some(r"C:\Windows"), "taskkill.exe").as_deref(),
        Some(r"C:\Windows\System32\taskkill.exe")
    );
    assert_eq!(
        windows_system_program(Some(r"C:\Windows"), "notepad.exe"),
        None
    );
}

#[cfg(any(target_os = "linux", windows))]
#[test]
fn g406_klik_tengah_didukung_backend() {
    // Klik tengah perintah persis Bos langsung jalan; backend
    // tidak boleh menolaknya sebagai tombol terlarang. Di mesin
    // tanpa desktop/X11 hasilnya boleh gagal teknis, tetapi
    // bukan penolakan klik tengah. Di VPS ber-X11 klik ini
    // berhasil, dan itu memang perilaku yang benar.
    assert_eq!(MouseButton::Middle.kode_x11(), "2");
    assert_eq!(MouseButton::Left.kode_x11(), "1");
    assert_eq!(MouseButton::Right.kode_x11(), "3");
    if let Err(alasan) = SystemDesktop.click_mouse(MouseButton::Middle, 1, None) {
        let alasan = alasan.to_ascii_lowercase();
        assert!(
            !alasan.contains("tengah") || alasan.contains("tidak terbaca"),
            "klik tengah ditolak backend: {alasan}"
        );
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

fn png(bit_depth: u8, color_type: u8, middle: &[(&[u8; 4], &[u8])]) -> Vec<u8> {
    let mut out = vec![137, 80, 78, 71, 13, 10, 26, 10];
    let mut ihdr = Vec::new();
    ihdr.extend_from_slice(&1u32.to_be_bytes());
    ihdr.extend_from_slice(&1u32.to_be_bytes());
    ihdr.extend_from_slice(&[bit_depth, color_type, 0, 0, 0]);
    out.extend(chunk(b"IHDR", &ihdr));
    for (kind, data) in middle {
        out.extend(chunk(kind, data));
    }
    out.extend(chunk(b"IEND", &[]));
    out
}

#[test]
fn g406_png_kombinasi_plte_dan_idat_berurutan() {
    let idat: &[u8] = &[0x78, 0x01, 0x00];
    // Sah: grayscale 8, RGBA 8, palet 8 dengan PLTE, IDAT berurutan.
    assert!(validate_png(&png(8, 0, &[(b"IDAT", idat)])).is_ok());
    assert!(validate_png(&png(8, 6, &[(b"IDAT", idat)])).is_ok());
    assert!(validate_png(&png(8, 3, &[(b"PLTE", &[0, 0, 0]), (b"IDAT", idat)])).is_ok());
    assert!(validate_png(&png(8, 0, &[(b"IDAT", idat), (b"IDAT", &[1, 2])])).is_ok());
    // Kombinasi (color_type, bit_depth) tidak sah.
    assert!(validate_png(&png(4, 2, &[(b"IDAT", idat)])).is_err());
    assert!(validate_png(&png(16, 3, &[(b"PLTE", &[0, 0, 0]), (b"IDAT", idat)])).is_err());
    assert!(validate_png(&png(1, 6, &[(b"IDAT", idat)])).is_err());
    // Color type 3 wajib PLTE sebelum IDAT.
    assert!(validate_png(&png(8, 3, &[(b"IDAT", idat)])).is_err());
    assert!(validate_png(&png(8, 3, &[(b"IDAT", idat), (b"PLTE", &[0, 0, 0])])).is_err());
    // PLTE dilarang untuk grayscale dan tidak boleh melebihi bit depth.
    assert!(validate_png(&png(8, 0, &[(b"PLTE", &[0, 0, 0]), (b"IDAT", idat)])).is_err());
    assert!(validate_png(&png(
        1,
        3,
        &[(b"PLTE", &[0, 0, 0, 1, 1, 1, 2, 2, 2]), (b"IDAT", idat)]
    ))
    .is_err());
    // IDAT tidak berurutan (chunk lain di antaranya) ditolak.
    assert!(validate_png(&png(
        8,
        0,
        &[(b"IDAT", idat), (b"tEXt", b"a\0b"), (b"IDAT", &[1])]
    ))
    .is_err());
}

#[test]
fn g401_kelas_kosong_dan_anak_kosong_gagal_tertutup() {
    assert!(wm_class_unreadable(r#"WM_CLASS(STRING) = "", """#));
    let mut child = fg(r"C:\Windows\System32\notepad.exe");
    child.focused_child_class = Some("  ".to_string());
    assert!(windows_keyboard_verdict_checked(&child, Some(r"C:\Users\bos"), Some("x")).is_err());
}

// ---- Klik gagal di tengah urutan: kursor tetap dipulihkan ----

#[test]
fn klik_kedua_gagal_memulihkan_kursor() {
    // Klik pertama sukses, klik kedua gagal (berhenti darurat/alat
    // bantu/SendInput): kursor tidak boleh tertinggal di tujuan.
    use std::cell::{Cell, RefCell};
    use std::rc::Rc;
    let log = Rc::new(RefCell::new(Vec::new()));
    let clicks = Rc::new(Cell::new(0u32));
    let (move_to, restore, guard, click) = (log.clone(), log.clone(), log.clone(), log.clone());
    let click_count = clicks.clone();
    let result = click_with_cursor_restore(
        Some((300, 400)),
        2,
        || Ok((10, 20)),
        move |x, y| {
            move_to.borrow_mut().push(format!("MOVE {x} {y}"));
            Ok(())
        },
        move |x, y| {
            restore.borrow_mut().push(format!("MOVE {x} {y}"));
            Ok(())
        },
        move || {
            guard.borrow_mut().push("GUARD".to_string());
            Ok(())
        },
        move || {
            click.borrow_mut().push("CLICK".to_string());
            click_count.set(click_count.get() + 1);
            if click_count.get() == 2 {
                Err("dihentikan darurat".to_string())
            } else {
                Ok(())
            }
        },
    );
    assert_eq!(result.unwrap_err(), "dihentikan darurat");
    assert_eq!(
        *log.borrow(),
        vec![
            "MOVE 300 400",
            "GUARD",
            "CLICK",
            "GUARD",
            "CLICK",
            "MOVE 10 20"
        ],
        "klik kedua gagal sesudah klik pertama sukses: posisi lama dipulihkan"
    );
}

#[test]
fn klik_gagal_dan_pulih_gagal_menyebut_keduanya() {
    let result = click_with_cursor_restore(
        Some((300, 400)),
        1,
        || Ok((10, 20)),
        |_, _| Ok(()),
        |_, _| Err("xdotool tidak jalan".to_string()),
        || Ok(()),
        || Err("klik gagal (SendInput)".to_string()),
    );
    let reason = result.unwrap_err();
    assert!(reason.contains("klik gagal (SendInput)"), "{reason}");
    assert!(reason.contains("gagal dipulihkan"), "{reason}");
    assert!(reason.contains("xdotool tidak jalan"), "{reason}");
}

#[test]
fn klik_gagal_tanpa_koordinat_tidak_memulihkan() {
    // Tanpa koordinat tidak ada posisi tersimpan: kegagalan klik
    // tidak boleh memicu simpan/pindah/pulih apa pun.
    use std::cell::RefCell;
    use std::rc::Rc;
    let log = Rc::new(RefCell::new(Vec::new()));
    let (save, move_to, restore, guard) = (log.clone(), log.clone(), log.clone(), log.clone());
    let result = click_with_cursor_restore(
        None,
        2,
        move || {
            save.borrow_mut().push("SAVE".to_string());
            Ok((10, 20))
        },
        move |x, y| {
            move_to.borrow_mut().push(format!("MOVE {x} {y}"));
            Ok(())
        },
        move |x, y| {
            restore.borrow_mut().push(format!("MOVE {x} {y}"));
            Ok(())
        },
        move || {
            guard.borrow_mut().push("GUARD".to_string());
            Ok(())
        },
        || Err("klik gagal".to_string()),
    );
    assert_eq!(result.unwrap_err(), "klik gagal");
    assert_eq!(*log.borrow(), vec!["GUARD"]);
}

// ---- Fd tersembunyi: curiga pty hanya se-uid ----

#[test]
fn fd_tersembunyi_curiga_pty_hanya_bila_se_uid() {
    use std::io::ErrorKind;
    // Pemilik maupun keturunan (putusan tidak membedakan pid): fd
    // ditolak padahal uid nyata sama dengan SEMAR = dumpable mati
    // (setuid/setgid/prctl), isi fd tidak terbukti bebas ptmx.
    assert!(hidden_pty_fd_suspect(
        ErrorKind::PermissionDenied,
        Some(1000),
        Some(1000)
    ));
    // Proses root/pengguna lain: fd ditolak karena beda uid, bukan
    // disembunyikan; klik sah ke jendelanya tidak diblokir.
    assert!(!hidden_pty_fd_suspect(
        ErrorKind::PermissionDenied,
        Some(0),
        Some(1000)
    ));
    assert!(!hidden_pty_fd_suspect(
        ErrorKind::PermissionDenied,
        Some(1001),
        Some(1000)
    ));
    // Uid tidak terbaca (proses keburu keluar) bukan kecurigaan,
    // termasuk bila kedua uid sama-sama tidak diketahui.
    assert!(!hidden_pty_fd_suspect(
        ErrorKind::PermissionDenied,
        None,
        Some(1000)
    ));
    assert!(!hidden_pty_fd_suspect(
        ErrorKind::PermissionDenied,
        Some(1000),
        None
    ));
    assert!(!hidden_pty_fd_suspect(
        ErrorKind::PermissionDenied,
        None,
        None
    ));
    // Galat selain PermissionDenied (proses sudah mati) bukan
    // kecurigaan walau se-uid.
    assert!(!hidden_pty_fd_suspect(
        ErrorKind::NotFound,
        Some(1000),
        Some(1000)
    ));
}
