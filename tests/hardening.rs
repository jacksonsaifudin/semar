//! Tes regresi penyempurnaan: klasifikasi URL/reset/desktop,
//! path gaya Windows, karakter tak terlihat, HTTP ketat, JSON ketat,
//! audit symlink, dan aplikasi izin serbaguna.

use std::collections::{BTreeMap, BTreeSet};
use std::io::{Read, Write};
use std::net::TcpStream;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};

use semar::approval::ApprovalStore;
use semar::command::{classify_command, validate_https_url, Action};
use semar::desktop::{Desktop, MouseButton, SettingsPage, VolumeAction};
use semar::engine::{validate_allow_app, AllowApp, Engine, Launcher};
use semar::sandbox::{validate_relative_path, Sandbox};
use semar::server::{json_string_field, Server};

fn temp_dir(label: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!(
        "semar-hardening-{label}-{}-{}",
        std::process::id(),
        semar::sha256::random_hex(4)
    ));
    std::fs::create_dir_all(&dir).unwrap();
    dir
}

#[derive(Default, Clone)]
struct RecordingLauncher {
    calls: Arc<Mutex<Vec<String>>>,
}

impl Launcher for RecordingLauncher {
    fn launch_app(&self, path: &Path, args: &[String]) -> Result<(), String> {
        self.calls
            .lock()
            .unwrap()
            .push(format!("app {} {:?}", path.display(), args));
        Ok(())
    }
    fn open_url(&self, url: &str) -> Result<(), String> {
        self.calls.lock().unwrap().push(format!("url {url}"));
        Ok(())
    }
}

#[derive(Default, Clone)]
struct RecordingDesktop {
    calls: Arc<Mutex<Vec<String>>>,
}

impl RecordingDesktop {
    fn record(&self, call: String) {
        self.calls.lock().unwrap().push(call);
    }
    fn calls(&self) -> Vec<String> {
        self.calls.lock().unwrap().clone()
    }
}

impl Desktop for RecordingDesktop {
    fn keyboard_guard(&self) -> Result<(), String> {
        Ok(())
    }
    fn pointer_guard(&self) -> Result<(), String> {
        Ok(())
    }
    fn type_text(&self, text: &str) -> Result<(), String> {
        self.record(format!("type {text}"));
        Ok(())
    }
    fn press_key(&self, combo: &str) -> Result<(), String> {
        self.record(format!("key {combo}"));
        Ok(())
    }
    fn move_mouse(&self, x: u32, y: u32) -> Result<(), String> {
        self.record(format!("move {x} {y}"));
        Ok(())
    }
    fn click_mouse(
        &self,
        button: MouseButton,
        count: u32,
        at: Option<(u32, u32)>,
    ) -> Result<(), String> {
        self.record(format!("click {} {count} {at:?}", button.label()));
        Ok(())
    }
    fn scroll(&self, clicks: i32) -> Result<(), String> {
        self.record(format!("scroll {clicks}"));
        Ok(())
    }
    fn focus_app(&self, name: &str) -> Result<(), String> {
        self.record(format!("focus {name}"));
        Ok(())
    }
    fn close_app(&self, name: &str) -> Result<(), String> {
        self.record(format!("close {name}"));
        Ok(())
    }
    fn volume(&self, action: VolumeAction) -> Result<(), String> {
        self.record(format!("volume {}", action.label()));
        Ok(())
    }
    fn open_settings(&self, page: SettingsPage) -> Result<(), String> {
        self.record(format!("settings {}", page.label()));
        Ok(())
    }
}

fn engine_in(dir: &Path) -> (Engine, RecordingLauncher, RecordingDesktop) {
    let launcher = RecordingLauncher::default();
    let desktop = RecordingDesktop::default();
    let mut apps = BTreeMap::new();
    apps.insert(
        "contoh".to_string(),
        AllowApp {
            path: PathBuf::from("/bin/true"),
            args: Vec::new(),
        },
    );
    let engine = Engine::with_desktop(
        Sandbox::open(dir).unwrap(),
        apps,
        Box::new(launcher.clone()),
        Box::new(desktop.clone()),
        120,
    )
    .unwrap();
    (engine, launcher, desktop)
}

fn allow_names() -> BTreeSet<String> {
    ["contoh".to_string()].into_iter().collect()
}

#[test]
fn url_lokal_privat_dan_nonkanonik_block() {
    for url in [
        "https://127.0.0.1/admin",
        "https://127.0.0.1:8443/admin",
        "https://localhost/admin",
        "https://sub.localhost/admin",
        "https://printer.local/",
        "https://nas.internal/",
        "https://2130706433/admin",
        "https://0x7f000001/admin",
        "https://0177.0.0.1/admin",
        "https://169.254.169.254/latest/meta-data/",
        "https://10.0.0.5/",
        "https://172.16.0.5/",
        "https://192.168.1.1/",
        "https://100.64.0.1/",
        "https://0.0.0.0/",
        "https://[::1]/",
        "https://intranet/",
        "https://example.123/",
    ] {
        assert!(validate_https_url(url).is_err(), "{url} harus ditolak");
        let (classification, _) = classify_command(&format!("buka {url}"), &allow_names());
        assert_eq!(classification.label(), "BLOCK", "{url}");
    }
    for url in [
        "https://example.com/",
        "https://8.8.8.8/",
        "https://sub.domain.co.id/x",
    ] {
        assert!(validate_https_url(url).is_ok(), "{url} harus sah");
    }
}

#[test]
fn buka_url_publik_berisiko_dan_tidak_jalan_sebelum_izin() {
    let dir = temp_dir("url-izin");
    let (mut engine, launcher, _) = engine_in(&dir);
    // Tujuan publik dinyatakan eksplisit: tes tidak boleh bergantung
    // pada DNS mesin (mesin fake-IP memetakan semua nama ke lokal).
    engine.set_url_local_check(|_| false);
    let out = engine.handle_command("buka https://example.com/jalur?d=rahasia");
    assert_eq!(out.classification, "BERISIKO");
    let pending = out.pending.expect("URL menunggu izin");
    assert!(pending.action_display.contains("example.com"));
    assert!(launcher.calls.lock().unwrap().is_empty());
    engine.approve(&pending.hash).unwrap();
    assert_eq!(launcher.calls.lock().unwrap().len(), 1);
    assert!(engine.approve(&pending.hash).is_err(), "replay ditolak");
    std::fs::remove_dir_all(&dir).ok();
}

#[test]
fn reset_via_perintah_berisiko_tombol_hud_tetap_langsung() {
    let dir = temp_dir("reset-izin");
    let (engine, _, _) = engine_in(&dir);
    engine.emergency_stop();
    let out = engine.handle_command("reset");
    assert_eq!(out.classification, "BERISIKO");
    let pending = out.pending.expect("reset menunggu izin");
    // Belum aktif sebelum persetujuan.
    assert_eq!(engine.handle_command("daftar file").classification, "BLOCK");
    engine.approve(&pending.hash).unwrap();
    assert_eq!(
        engine.handle_command("daftar file").classification,
        "SEPELE"
    );
    std::fs::remove_dir_all(&dir).ok();
}

#[test]
fn karakter_tak_terlihat_ditolak() {
    for command in [
        "buat file laporan\u{202e}fdp.exe halo",
        "notifikasi halo\u{202e}dunia",
        "baca \u{2066}rahasia.txt",
        "ketik halo\u{200b}dunia",
        "status\u{feff}",
    ] {
        let (classification, _) = classify_command(command, &allow_names());
        assert_eq!(classification.label(), "BLOCK", "{command:?}");
    }
}

#[test]
fn path_gaya_windows_ditolak() {
    for path in [
        ".SEMAR-AUDIT.LOG",
        ".semar-audit.log.",
        "catatan.txt:tersembunyi",
        "con",
        "CON.txt",
        "nul.txt",
        "aux",
        "com1",
        "lpt9.log",
        "x.txt.",
        "folder /x.txt",
        "sub/.SEMAR-AUDIT.LOG",
    ] {
        assert!(
            validate_relative_path(path).is_err(),
            "{path} harus ditolak"
        );
    }
    for path in [
        "catatan.txt",
        "sub/berkas-1.md",
        ".hidden",
        "console.txt",
        "auxiliary.txt",
    ] {
        assert!(validate_relative_path(path).is_ok(), "{path} harus sah");
    }
}

#[test]
fn aplikasi_serbaguna_ditolak() {
    for path in [
        "/usr/bin/pythonw",
        "/usr/bin/py",
        "/usr/bin/wscript.exe",
        "/usr/bin/cscript.exe",
        "/usr/bin/mshta.exe",
        "/usr/bin/rundll32.exe",
        "/bin/env",
        "/usr/bin/xargs",
        "/usr/bin/curl",
        "/usr/bin/git",
        "/opt/alat/jalan.bat",
        "/opt/alat/skrip.ps1",
        "/opt/alat/skrip.sh",
        "/usr/bin/java",
        "/usr/bin/awk",
    ] {
        let app = AllowApp {
            path: PathBuf::from(path),
            args: Vec::new(),
        };
        assert!(validate_allow_app("contoh", &app).is_err(), "{path}");
    }
    let app = AllowApp {
        path: PathBuf::from("/usr/bin/firefox"),
        args: vec!["--private-window".to_string()],
    };
    assert!(validate_allow_app("firefox", &app).is_ok());
}

#[cfg(unix)]
#[test]
fn aplikasi_symlink_ke_interpreter_ditolak() {
    let dir = temp_dir("app-symlink");
    let link = dir.join("editor");
    std::os::unix::fs::symlink("/usr/bin/python3", &link).unwrap();
    // Bila python3 tidak ada di mesin uji, canonicalize gagal dan
    // pemeriksaan target dilewati; tes hanya menegaskan bila ada.
    if Path::new("/usr/bin/python3").exists() {
        let app = AllowApp {
            path: link,
            args: Vec::new(),
        };
        assert!(validate_allow_app("editor", &app).is_err());
    }
    std::fs::remove_dir_all(&dir).ok();
}

#[test]
fn approval_store_menolak_aksi_sepele() {
    let store = ApprovalStore::new(120);
    assert!(store.request(Action::Status, 1_000).is_err());
    assert!(store
        .request(Action::MoveMouse { x: 1, y: 2 }, 1_000)
        .is_err());
    assert!(store.request(Action::Reset, 1_000).is_ok());
}

#[test]
fn desktop_sepele_langsung_berisiko_wajib_izin() {
    let dir = temp_dir("desktop");
    let (engine, _, desktop) = engine_in(&dir);

    for command in [
        "kursor 100 200",
        "gulir bawah 3",
        "scroll up",
        "fokus contoh",
        "volume naik",
        "volume bisu",
        "pengaturan wifi",
        "settings",
    ] {
        let out = engine.handle_command(command);
        assert_eq!(out.classification, "SEPELE", "{command}: {}", out.message);
        assert!(out.pending.is_none(), "{command}");
    }
    assert_eq!(desktop.calls().len(), 8, "{:?}", desktop.calls());

    for command in [
        "ketik halo dunia",
        "tekan enter",
        "tekan ctrl+c",
        "klik 300 400",
        "klik kanan",
        "klik ganda 10 10",
        "tutup contoh",
    ] {
        let before = desktop.calls().len();
        let out = engine.handle_command(command);
        assert_eq!(out.classification, "BERISIKO", "{command}: {}", out.message);
        let pending = out.pending.expect("desktop berisiko menunggu izin");
        assert_eq!(
            desktop.calls().len(),
            before,
            "{command} tidak boleh jalan sebelum izin"
        );
        engine.approve(&pending.hash).unwrap();
        assert_eq!(desktop.calls().len(), before + 1, "{command}");
        assert!(engine.approve(&pending.hash).is_err(), "replay {command}");
    }
    std::fs::remove_dir_all(&dir).ok();
}

#[test]
fn desktop_perintah_jahat_block() {
    for command in [
        "ketik",
        "tekan ctrl+alt+delete",
        "tekan tombol-asing",
        "tekan ctrl+ctrl+c",
        "kursor -1 5",
        "kursor 99999 5",
        "kursor 1",
        "klik 1 2 3",
        "gulir samping",
        "gulir bawah 99",
        "fokus aplikasi-asing",
        "tutup aplikasi-asing",
        "volume keras",
        "pengaturan halaman-asing",
        "pengaturan wifi bluetooth",
    ] {
        let (classification, _) = classify_command(command, &allow_names());
        assert_eq!(classification.label(), "BLOCK", "{command}");
    }
}

#[test]
fn shift_esc_block_esc_dan_ctrl_c_tetap_berisiko() {
    // shift+esc membuka pengelola tugas browser: BLOCK, urutan
    // modifier apa pun dan gabungan dengan modifier lain yang
    // belum terblokir karena alasan lain.
    for command in ["tekan shift+esc", "tekan alt+shift+esc"] {
        let (classification, _) = classify_command(command, &allow_names());
        assert_eq!(classification.label(), "BLOCK", "{command}");
    }
    // Tanpa over-blocking: esc polos dan ctrl+c tetap berisiko
    // biasa, begitu juga pindah tab dan bilah alamat.
    for command in [
        "tekan esc",
        "tekan ctrl+c",
        "tekan ctrl+tab",
        "tekan ctrl+shift+tab",
        "tekan alt+d",
    ] {
        let (classification, _) = classify_command(command, &allow_names());
        assert_eq!(classification.label(), "BERISIKO", "{command}");
    }
}

#[test]
fn json_ketat_dan_surrogate() {
    assert_eq!(
        json_string_field("{\"command\":\"status\"}", "command").as_deref(),
        Some("status")
    );
    // Kunci di dalam nilai string tidak tertukar.
    assert_eq!(
        json_string_field(
            "{\"x\":\"\\\"command\\\":\\\"hapus x\\\"\",\"command\":\"status\"}",
            "command"
        )
        .as_deref(),
        Some("status")
    );
    // Kunci dobel ditolak.
    assert_eq!(
        json_string_field(
            "{\"command\":\"status\",\"command\":\"berhenti\"}",
            "command"
        ),
        None
    );
    // Surrogate tidak valid tidak panic, ditolak.
    assert_eq!(
        json_string_field("{\"command\":\"\\ud800\\u0041\"}", "command"),
        None
    );
    assert_eq!(
        json_string_field("{\"command\":\"\\udc00\"}", "command"),
        None
    );
    // Nilai bukan string untuk field target ditolak.
    assert_eq!(json_string_field("{\"command\":123}", "command"), None);
    // Sampah sesudah objek ditolak.
    assert_eq!(
        json_string_field("{\"command\":\"status\"} sampah", "command"),
        None
    );
}

fn start_server(dir: &Path) -> (u16, String) {
    let (engine, _, _) = engine_in(dir);
    let server = Server::bind(Arc::new(engine)).unwrap();
    let port = server.port();
    let token = server.token().to_string();
    std::thread::spawn(move || server.serve_forever());
    (port, token)
}

fn raw_request(port: u16, request: &str) -> String {
    let mut stream = TcpStream::connect(("127.0.0.1", port)).unwrap();
    stream.write_all(request.as_bytes()).unwrap();
    let mut response = String::new();
    stream.read_to_string(&mut response).unwrap();
    response
}

#[test]
fn hud_http_ketat() {
    let dir = temp_dir("hud-ketat");
    let (port, token) = start_server(&dir);
    let body = "{\"command\":\"status\"}";

    // Host dobel ditolak.
    let res = raw_request(
        port,
        &format!("GET / HTTP/1.1\r\nHost: 127.0.0.1:{port}\r\nHost: jahat.example\r\n\r\n"),
    );
    assert!(res.starts_with("HTTP/1.1 400"), "{res:.200}");

    // Content-Length dobel ditolak.
    let res = raw_request(
        port,
        &format!(
            "POST /command HTTP/1.1\r\nHost: 127.0.0.1:{port}\r\n\
             Content-Type: application/json\r\nX-Semar-Token: {token}\r\n\
             Content-Length: {}\r\nContent-Length: 99999\r\n\r\n{body}",
            body.len()
        ),
    );
    assert!(res.starts_with("HTTP/1.1 400"), "{res:.200}");

    // Transfer-Encoding ditolak.
    let res = raw_request(
        port,
        &format!(
            "POST /command HTTP/1.1\r\nHost: 127.0.0.1:{port}\r\n\
             Content-Type: application/json\r\nX-Semar-Token: {token}\r\n\
             Transfer-Encoding: chunked\r\nContent-Length: {}\r\n\r\n{body}",
            body.len()
        ),
    );
    assert!(res.starts_with("HTTP/1.1 400"), "{res:.200}");

    // Header tanpa titik dua ditolak.
    let res = raw_request(
        port,
        &format!("GET / HTTP/1.1\r\nHost: 127.0.0.1:{port}\r\nHeaderRusak\r\n\r\n"),
    );
    assert!(res.starts_with("HTTP/1.1 400"), "{res:.200}");

    // Content-Type mirip tapi bukan JSON ditolak.
    let res = raw_request(
        port,
        &format!(
            "POST /command HTTP/1.1\r\nHost: 127.0.0.1:{port}\r\n\
             Content-Type: application/jsonx\r\nX-Semar-Token: {token}\r\n\
             Content-Length: {}\r\n\r\n{body}",
            body.len()
        ),
    );
    assert!(res.starts_with("HTTP/1.1 400"), "{res:.200}");

    // Surrogate JSON tidak valid: 400, server tetap hidup.
    let bad = "{\"command\":\"\\ud800\\u0041\"}";
    let res = raw_request(
        port,
        &format!(
            "POST /command HTTP/1.1\r\nHost: 127.0.0.1:{port}\r\n\
             Content-Type: application/json\r\nX-Semar-Token: {token}\r\n\
             Content-Length: {}\r\n\r\n{bad}",
            bad.len()
        ),
    );
    assert!(res.starts_with("HTTP/1.1 400"), "{res:.200}");
    let res = raw_request(
        port,
        &format!(
            "POST /command HTTP/1.1\r\nHost: 127.0.0.1:{port}\r\n\
             Content-Type: application/json\r\nX-Semar-Token: {token}\r\n\
             Content-Length: {}\r\n\r\n{body}",
            body.len()
        ),
    );
    assert!(res.starts_with("HTTP/1.1 200"), "{res:.200}");
    std::fs::remove_dir_all(&dir).ok();
}

#[cfg(unix)]
#[test]
fn audit_symlink_tidak_diikuti() {
    let dir = temp_dir("audit-symlink");
    let victim = dir.join("korban.txt");
    std::fs::write(&victim, "isi penting\n").unwrap();
    let sandbox_dir = dir.join("sandbox");
    std::fs::create_dir_all(&sandbox_dir).unwrap();
    std::os::unix::fs::symlink(&victim, sandbox_dir.join(".semar-audit.log")).unwrap();
    let (engine, _, _) = engine_in(&sandbox_dir);
    // Aksi berisiko gagal tertutup karena audit tidak bisa ditulis aman.
    let out = engine.handle_command("buat file baru.txt isi");
    assert_eq!(out.classification, "BLOCK", "{}", out.message);
    assert!(!sandbox_dir.join("baru.txt").exists());
    assert_eq!(
        std::fs::read_to_string(&victim).unwrap(),
        "isi penting\n",
        "audit tidak boleh menulis lewat symlink"
    );
    std::fs::remove_dir_all(&dir).ok();
}

#[test]
fn cli_check_memvalidasi_allow_app() {
    let bin = env!("CARGO_BIN_EXE_semar");
    let out = std::process::Command::new(bin)
        .args(["check", "--allow-app", "py=/usr/bin/pythonw", "buka", "py"])
        .output()
        .unwrap();
    assert_eq!(out.status.code(), Some(1));
    let out = std::process::Command::new(bin)
        .args([
            "check",
            "--allow-app",
            "contoh=/bin/true",
            "--allow-app",
            "contoh=/bin/true",
            "buka",
            "contoh",
        ])
        .output()
        .unwrap();
    assert_eq!(out.status.code(), Some(1), "allow-app dobel ditolak");
    let out = std::process::Command::new(bin)
        .args(["check", "ketik", "halo"])
        .output()
        .unwrap();
    assert_eq!(out.status.code(), Some(2), "ketik berisiko");
    let out = std::process::Command::new(bin)
        .args(["check", "kursor", "10", "20"])
        .output()
        .unwrap();
    assert_eq!(out.status.code(), Some(0), "kursor sepele");
}

#[cfg(unix)]
#[test]
fn audit_fifo_tidak_membekukan_dan_hardlink_ditolak() {
    let dir = temp_dir("audit-fifo");
    let sandbox_dir = dir.join("sandbox");
    std::fs::create_dir_all(&sandbox_dir).unwrap();
    let fifo = sandbox_dir.join(".semar-audit.log");
    let status = std::process::Command::new("mkfifo")
        .arg(&fifo)
        .status()
        .unwrap();
    assert!(status.success());
    let (engine, _, _) = engine_in(&sandbox_dir);
    // Tidak menggantung: aksi berisiko gagal tertutup, stop tetap jalan.
    let out = engine.handle_command("buat file baru.txt isi");
    assert_eq!(out.classification, "BLOCK", "{}", out.message);
    engine.emergency_stop();
    assert!(engine.is_stopped());

    // Hardlink ke berkas luar tidak bisa dibaca lewat sandbox.
    let outside = dir.join("rahasia-luar.txt");
    std::fs::write(&outside, "RAHASIA-LUAR").unwrap();
    std::fs::hard_link(&outside, sandbox_dir.join("tautan-keras.txt")).unwrap();
    let (engine, _, _) = engine_in(&sandbox_dir);
    let out = engine.handle_command("baca tautan-keras.txt");
    assert!(
        out.message.contains("hardlink") && !out.message.contains("RAHASIA-LUAR"),
        "{}",
        out.message
    );
    std::fs::remove_dir_all(&dir).ok();
}
