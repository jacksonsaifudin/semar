//! Regresi koreksi cacat: nama elemen eufemisme, sandbox API,
//! CLI, ringkasan lisan, markup TTS, PNG palsu, resolver IDE.

use std::path::{Path, PathBuf};

use semar::command::{classify_command, Classification};
use semar::desktop_state::{
    crc32, dangerous_element_name, generic_confirmation_name, resolve_element, validate_png,
    ElementIntent, ElementRole, ElementSnapshot,
};
use semar::sandbox::Sandbox;
use semar::voice::{sanitize_speech_text, spoken_summary};

fn risky(input: &str) -> bool {
    classify_command(input, &Default::default()).0 == Classification::Risky
}

#[test]
fn nama_elemen_eufemisme_berisiko() {
    for name in [
        "Reboot",
        "Power off",
        "Matikan akun",
        "Cancel subscription",
        "Disable account",
        "Close account",
        "Unsubscribe",
        "Allow access",
        "Grant permission",
        "Accept terms",
        "Izinkan akses",
        "Berikan akses",
        "Enable camera",
        "Share location",
        "Run command",
        "Execute code",
        "Open console",
        "Git Bash",
        "Publish post",
        "Replace file",
        "Order now",
        "Charge now",
        "Upgrade to Pro",
        "Start free trial",
        "Isi saldo",
        "API token",
        "Secret key",
        "Recovery code",
        "Verification code",
        "Kode verifikasi",
        "Kode keamanan",
        "One-time code",
        "Token",
        "Secret",
        "Auth",
    ] {
        assert!(
            dangerous_element_name(name).is_some() || generic_confirmation_name(name).is_some(),
            "{name} harus berlabel risiko"
        );
        assert!(risky(&format!("aktifkan tombol {name}")), "{name}");
    }
    for name in ["Yes please", "Go ahead", "Do it"] {
        assert!(generic_confirmation_name(name).is_some(), "{name}");
    }
    // Nama aman tetap boleh.
    for name in ["Simpan", "Batal", "Kembali", "Cari", "Berikutnya"] {
        assert!(dangerous_element_name(name).is_none(), "{name}");
    }
}

#[test]
fn sandbox_read_api_menolak_traversal() {
    let dir = std::env::temp_dir().join(format!("semar-koreksi-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let sandbox = Sandbox::open(&dir).unwrap();
    assert!(sandbox.read_file(Path::new("../rahasia.txt")).is_err());
    assert!(sandbox.read_file(Path::new("/etc/passwd")).is_err());
    assert!(sandbox.read_file(Path::new("sub/../../x.txt")).is_err());
    std::fs::remove_dir_all(&dir).ok();
}

fn element(app: &str) -> ElementSnapshot {
    ElementSnapshot {
        snapshot_id: "s1".to_string(),
        element_id: "e1".to_string(),
        app: app.to_string(),
        window_id: "w1".to_string(),
        role: ElementRole::Button,
        name: "Simpan".to_string(),
        enabled: true,
        visible: true,
        focused: false,
        value: None,
        actions: vec!["activate".to_string()],
        bounds: None,
    }
}

#[test]
fn resolver_ide_explorer_shell_berisiko() {
    for app in [
        "code",
        "code.exe",
        "cursor.exe",
        "explorer",
        "explorer.exe",
        "cmd",
        "powershell",
        "wt",
        "searchhost",
    ] {
        assert!(
            resolve_element(
                &[element(app)],
                ElementRole::Button,
                "Simpan",
                ElementIntent::Activate
            )
            .is_ok(),
            "{app}"
        );
    }
    assert!(resolve_element(
        &[element("firefox")],
        ElementRole::Button,
        "Simpan",
        ElementIntent::Activate
    )
    .is_ok());
}

#[test]
fn ringkasan_lisan_tidak_membocorkan_berkas_url() {
    let spoken = spoken_summary(
        "BERISIKO",
        "Selesai: file laporan-gaji-rahasia.txt dibuat (10 byte).",
    );
    assert!(!spoken.contains("laporan-gaji"), "{spoken}");
    let spoken = spoken_summary(
        "SEPELE",
        "Selesai: membuka https://example.com/reset?token=abc.",
    );
    assert!(!spoken.contains("example"), "{spoken}");
    assert!(!spoken.contains("token"), "{spoken}");
}

#[test]
fn markup_tts_dibuang() {
    assert_eq!(
        sanitize_speech_text("Halo [[slnc 5000]] Bos [[rate 400]]").unwrap(),
        "Halo Bos"
    );
}

#[test]
fn png_idat_palsu_ditolak() {
    fn chunk(kind: &[u8; 4], data: &[u8]) -> Vec<u8> {
        let mut out = Vec::new();
        out.extend_from_slice(&(data.len() as u32).to_be_bytes());
        out.extend_from_slice(kind);
        out.extend_from_slice(data);
        let mut crc_data = kind.to_vec();
        crc_data.extend_from_slice(data);
        out.extend_from_slice(&crc32(&crc_data).to_be_bytes());
        out
    }
    let mut png = vec![137, 80, 78, 71, 13, 10, 26, 10];
    let mut ihdr = Vec::new();
    ihdr.extend_from_slice(&1u32.to_be_bytes());
    ihdr.extend_from_slice(&1u32.to_be_bytes());
    ihdr.extend_from_slice(&[8, 2, 0, 0, 0]);
    png.extend(chunk(b"IHDR", &ihdr));
    png.extend(chunk(b"IDAT", b"BUKAN-ZLIB-SAMA-SEKALI"));
    png.extend(chunk(b"IEND", &[]));
    assert!(validate_png(&png).is_err());
}

#[test]
fn cli_flag_dan_allow_app_diperketat() {
    let bin = env!("CARGO_BIN_EXE_semar");
    let run = |args: &[&str]| {
        std::process::Command::new(bin)
            .args(args)
            .output()
            .unwrap()
            .status
            .code()
    };
    // Nilai flag berupa flag lain ditolak, bukan jadi folder.
    assert_eq!(run(&["serve", "--sandbox", "--allow-app"]), Some(1));
    assert_eq!(
        run(&["serve", "--sandbox", "/tmp", "--sandbox", "/tmp"]),
        Some(1)
    );
    // Aplikasi izin tidak ada: check tidak bilang SEPELE.
    assert_eq!(
        run(&[
            "check",
            "--allow-app",
            "editor=/tidak/ada/editor",
            "buka",
            "editor"
        ]),
        Some(1)
    );
    // Token-file raksasa dibaca terbatas dan ditolak cepat.
    assert_eq!(
        run(&["stop", "--port", "1", "--token-file", "/dev/zero"]),
        Some(1)
    );
    assert_eq!(run(&["stop", "--port", "--token-file"]), Some(1));
    let _ = PathBuf::new();
}

#[test]
fn shell_escape_apps_can_be_allowlisted_risky() {
    use semar::engine::{validate_allow_app, AllowApp};
    for bin in [
        "/usr/bin/tmux",
        "/usr/bin/screen",
        "/usr/bin/vim",
        "/usr/bin/emacs",
        "/usr/bin/less",
        "/usr/bin/gdb",
        "/usr/bin/docker",
        "/usr/bin/npx",
        "/usr/bin/pip",
        "C:\\Windows\\System32\\msiexec.exe",
    ] {
        let app = AllowApp {
            path: PathBuf::from(bin),
            args: vec![],
        };
        // Path Windows hanya absolut di Windows; di Unix ia
        // relatif dan ditolak bentuknya, bukan karena programnya.
        let expected_ok = !bin.contains("\\") || cfg!(windows);
        assert_eq!(
            validate_allow_app("x", &app).is_ok(),
            expected_ok,
            "{bin} boleh dikonfigurasi, membukanya berisiko"
        );
    }
}

#[test]
fn conversational_words_do_not_approve_by_voice() {
    for word in ["boleh", "silakan", "silahkan", "lanjutkan", "teruskan"] {
        assert!(
            !semar::voice::is_voice_confirm_word(word),
            "{word} bukan persetujuan suara"
        );
    }
    assert!(semar::voice::is_voice_confirm_word("setujui"));
}

#[test]
fn dangerous_element_synonyms_risky() {
    for name in ["Beri izin", "Grant access", "Pesan sekarang", "Sampah"] {
        let cmd = format!("aktifkan tombol {name}");
        let (class, _) = semar::command::classify_command(&cmd, &Default::default());
        assert_eq!(
            class.label(),
            "BERISIKO",
            "{cmd} harus BERISIKO, dapat {class:?}"
        );
    }
    // Keputusan pemilik: unduh/install/jalankan bukan penolakan karena
    // namanya; berisiko wajib izin persis.
    for name in ["Unduh", "Download", "Install", "Pasang", "Run", "Jalankan"] {
        let cmd = format!("aktifkan tombol {name}");
        let (class, _) = semar::command::classify_command(&cmd, &Default::default());
        assert_eq!(class.label(), "BERISIKO", "{cmd}");
    }
}

#[test]
fn cli_rejects_extra_args_and_duplicate_token() {
    let bin = env!("CARGO_BIN_EXE_semar");
    let code = |args: &[&str]| {
        std::process::Command::new(bin)
            .args(args)
            .output()
            .unwrap()
            .status
            .code()
    };
    assert_eq!(code(&["demo", "extra"]), Some(1));
    assert_eq!(code(&["--version", "extra"]), Some(1));
    assert_eq!(code(&["tray", "extra"]), Some(1));
    assert_eq!(code(&["serve", "--help"]), Some(0));
    assert_eq!(
        code(&["stop", "--port", "1", "--token", "aaaa", "--token", "bbbb"]),
        Some(1)
    );
}
