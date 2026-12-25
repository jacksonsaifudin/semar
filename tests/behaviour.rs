//! Tes perilaku + musuh: traversal, symlink, URL jahat, injeksi shell,
//! replay/paralel/kedaluwarsa/substitusi persetujuan, CSRF, berhenti.

use std::collections::BTreeMap;
use std::io::{Read, Write};
use std::net::TcpStream;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};

use semar::command::{classify_command, Classification};
use semar::engine::{AllowApp, Engine, Launcher};
use semar::sandbox::Sandbox;
use semar::server::Server;

fn temp_dir(label: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!(
        "semar-test-{label}-{}-{}",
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

fn engine_in(dir: &Path) -> (Engine, RecordingLauncher) {
    let launcher = RecordingLauncher::default();
    let mut apps = BTreeMap::new();
    apps.insert(
        "contoh".to_string(),
        AllowApp {
            path: PathBuf::from("/bin/true"),
            args: vec!["--tetap".to_string()],
        },
    );
    let engine = Engine::new(
        Sandbox::open(dir).unwrap(),
        apps,
        Box::new(launcher.clone()),
    )
    .unwrap();
    (engine, launcher)
}

#[test]
fn sepele_langsung_jalan_tanpa_izin() {
    let dir = temp_dir("sepele");
    std::fs::write(dir.join("ada.txt"), "isi lama").unwrap();
    let (engine, launcher) = engine_in(&dir);

    for command in [
        "status",
        "notifikasi halo",
        "notify hello",
        "daftar file",
        "list file",
        "baca ada.txt",
        "read ada.txt",
        "buka contoh",
        "open contoh",
    ] {
        let out = engine.handle_command(command);
        assert_eq!(out.classification, "SEPELE", "{command}: {}", out.message);
        assert!(out.pending.is_none(), "{command}");
        assert_eq!(out.transcript, command);
    }
    let calls = launcher.calls.lock().unwrap().clone();
    assert_eq!(calls.len(), 2, "{calls:?}");
    assert!(calls.iter().all(|c| !c.contains(';')));
    std::fs::remove_dir_all(&dir).ok();
}

#[test]
fn tulis_wajib_izin_dan_tidak_terjadi_sebelumnya() {
    let dir = temp_dir("tulis");
    let (engine, _) = engine_in(&dir);

    let out = engine.handle_command("buat file baru.txt isi rahasia");
    assert_eq!(out.classification, "BERISIKO");
    let pending = out.pending.expect("harus menunggu izin");
    assert!(pending.action_display.contains("isi rahasia"));
    assert!(
        !dir.join("baru.txt").exists(),
        "file tidak boleh ada sebelum izin"
    );

    // Hash salah tidak menjalankan apa pun.
    assert!(engine.approve(&"0".repeat(64)).is_err());
    assert!(!dir.join("baru.txt").exists());

    let message = engine.approve(&pending.hash).unwrap();
    assert!(message.contains("baru.txt"));
    assert_eq!(
        std::fs::read_to_string(dir.join("baru.txt")).unwrap(),
        "isi rahasia"
    );

    // Replay ditolak.
    assert!(engine.approve(&pending.hash).is_err());

    // Menimpa file yang sudah ada ditolak sejak awal.
    let out = engine.handle_command("buat file baru.txt timpa");
    assert_eq!(out.classification, "BLOCK");
    assert_eq!(
        std::fs::read_to_string(dir.join("baru.txt")).unwrap(),
        "isi rahasia"
    );
    std::fs::remove_dir_all(&dir).ok();
}

#[test]
fn persetujuan_paralel_hanya_satu_menang() {
    let dir = temp_dir("paralel");
    let (engine, _) = engine_in(&dir);
    let engine = Arc::new(engine);
    let out = engine.handle_command("buat file lomba.txt pemenang");
    let hash = out.pending.unwrap().hash;

    let mut handles = Vec::new();
    for _ in 0..8 {
        let engine = Arc::clone(&engine);
        let hash = hash.clone();
        handles.push(std::thread::spawn(move || engine.approve(&hash).is_ok()));
    }
    let wins = handles
        .into_iter()
        .map(|h| h.join().unwrap())
        .filter(|ok| *ok)
        .count();
    assert_eq!(wins, 1);
    assert_eq!(
        std::fs::read_to_string(dir.join("lomba.txt")).unwrap(),
        "pemenang"
    );
    std::fs::remove_dir_all(&dir).ok();
}

#[test]
fn traversal_dan_path_jahat_ditolak() {
    let dir = temp_dir("traversal");
    let (engine, _) = engine_in(&dir);
    for command in [
        "baca ../rahasia.txt",
        "baca /etc/passwd",
        "baca ..\\rahasia.txt",
        "baca sub/../../rahasia.txt",
        "buat file ../keluar.txt isi",
        "baca .semar-audit.log",
        "buat file .semar-audit.log palsu",
    ] {
        let out = engine.handle_command(command);
        assert_eq!(out.classification, "BLOCK", "{command}: {}", out.message);
        assert!(out.pending.is_none());
    }
    // Coding di luar sandbox kini BERISIKO berizin path persis,
    // bukan BLOCK (keputusan pemilik); belum jalan tanpa izin.
    let out = engine.handle_command("buat file /tmp/keluar-semar-uji.txt isi");
    assert_eq!(out.classification, "BERISIKO", "{}", out.message);
    assert!(out.pending.is_some());
    assert!(!std::path::Path::new("/tmp/keluar-semar-uji.txt").exists());
    std::fs::remove_dir_all(&dir).ok();
}

#[cfg(unix)]
#[test]
fn symlink_ditolak_untuk_baca_dan_tulis() {
    let dir = temp_dir("symlink");
    let outside = temp_dir("symlink-luar");
    std::fs::write(outside.join("rahasia.txt"), "di luar").unwrap();
    std::os::unix::fs::symlink(outside.join("rahasia.txt"), dir.join("tautan.txt")).unwrap();
    std::os::unix::fs::symlink(&outside, dir.join("folder-tautan")).unwrap();
    let (engine, _) = engine_in(&dir);

    let out = engine.handle_command("baca tautan.txt");
    assert!(
        out.message.starts_with("Gagal") && out.message.contains("symlink"),
        "{}",
        out.message
    );
    let out = engine.handle_command("buat file folder-tautan/baru.txt isi");
    assert_eq!(out.classification, "BLOCK", "{}", out.message);
    assert!(!outside.join("baru.txt").exists());
    let out = engine.handle_command("buat file tautan.txt isi");
    assert_eq!(out.classification, "BLOCK", "{}", out.message);
    std::fs::remove_dir_all(&dir).ok();
    std::fs::remove_dir_all(&outside).ok();
}

#[test]
fn url_jahat_dan_aplikasi_di_luar_izin_ditolak() {
    let dir = temp_dir("url");
    let (engine, launcher) = engine_in(&dir);
    for command in [
        "buka http://example.com/",
        "buka https://pengguna:sandi@example.com/",
        "buka https://example.com/a b",
        "buka https://example.com\\@jahat.example/",
        "buka javascript://example.com/%0aalert(1)",
        "buka https://",
        "buka https://exa mple.com/",
        "buka https://example.com:99999/",
        "buka aplikasi-asing",
        "buka /bin/sh",
        "open --help",
    ] {
        let out = engine.handle_command(command);
        assert_eq!(out.classification, "BLOCK", "{command}: {}", out.message);
    }
    assert!(launcher.calls.lock().unwrap().is_empty());
    std::fs::remove_dir_all(&dir).ok();
}

#[test]
fn injeksi_shell_dan_kata_terlarang_ditolak() {
    let dir = temp_dir("shell");
    let (engine, launcher) = engine_in(&dir);
    for command in [
        "status; rm -rf /",
        "status && cat /etc/passwd",
        "daftar file | sh",
        "hapus ada.txt",
        "rm -rf /",
        "password bank",
        "transfer uang 100",
        "bayar sekarang",
        "perintah-asing apa pun",
        "buka https://example.com/;rm",
        "buka https://example.com/$(id)",
    ] {
        let out = engine.handle_command(command);
        assert_eq!(out.classification, "BLOCK", "{command}: {}", out.message);
    }
    assert!(launcher.calls.lock().unwrap().is_empty());

    // Shell bertipe kini BERISIKO berizin perintah persis, bukan
    // BLOCK (keputusan pemilik); belum jalan tanpa izin.
    for command in ["shell ls", "bash -c id", "powershell Get-Date", "cmd dir"] {
        let out = engine.handle_command(command);
        assert_eq!(out.classification, "BERISIKO", "{command}: {}", out.message);
        let pending = out.pending.expect("shell wajib izin");
        assert!(
            pending
                .action_display
                .contains(command.split_once(' ').unwrap().1),
            "{}",
            pending.action_display
        );
        engine.reject(&pending.hash);
    }

    // Isi file yang mirip shell hanya teks harfiah, tidak pernah dieksekusi.
    let out = engine.handle_command("buat file teks.txt $(rm -rf /) ; echo halo");
    let pending = out.pending.expect("tulis tetap butuh izin");
    engine.approve(&pending.hash).unwrap();
    assert_eq!(
        std::fs::read_to_string(dir.join("teks.txt")).unwrap(),
        "$(rm -rf /) ; echo halo"
    );
    std::fs::remove_dir_all(&dir).ok();
}

#[test]
fn berhenti_mencabut_pending_dan_reset_mengaktifkan() {
    let dir = temp_dir("stop");
    let (engine, _) = engine_in(&dir);
    let out = engine.handle_command("buat file menunggu.txt isi");
    let hash = out.pending.unwrap().hash;

    let revoked = engine.emergency_stop();
    assert_eq!(revoked, 1);
    assert!(engine.approve(&hash).is_err());
    assert!(!dir.join("menunggu.txt").exists());

    for command in ["daftar file", "notifikasi halo", "buat file x.txt y"] {
        let out = engine.handle_command(command);
        assert_eq!(out.classification, "BLOCK", "{command}");
    }
    let out = engine.handle_command("status");
    assert_eq!(out.classification, "SEPELE");
    assert!(out.message.contains("berhenti"));

    engine.reset();
    let out = engine.handle_command("daftar file");
    assert_eq!(out.classification, "SEPELE");
    std::fs::remove_dir_all(&dir).ok();
}

#[test]
fn konfigurasi_aplikasi_interpreter_dan_relatif_ditolak() {
    let dir = temp_dir("konfig");
    for (name, path) in [
        ("py", "/usr/bin/python3"),
        ("kulit", "/bin/bash"),
        ("ps", "/usr/bin/powershell"),
        ("relatif", "bin/contoh"),
        ("node", "/usr/local/bin/node"),
    ] {
        let mut apps = BTreeMap::new();
        apps.insert(
            name.to_string(),
            AllowApp {
                path: PathBuf::from(path),
                args: Vec::new(),
            },
        );
        let result = Engine::new(
            Sandbox::open(&dir).unwrap(),
            apps,
            Box::new(RecordingLauncher::default()),
        );
        assert!(result.is_err(), "{name} {path} harus ditolak");
    }
    std::fs::remove_dir_all(&dir).ok();
}

#[test]
fn audit_tanpa_isi_file() {
    let dir = temp_dir("audit");
    let (engine, _) = engine_in(&dir);
    let out = engine.handle_command("buat file catatan.txt ISI-SANGAT-RAHASIA");
    let hash = out.pending.unwrap().hash;
    engine.approve(&hash).unwrap();
    engine.handle_command("notifikasi TEKS-NOTIFIKASI-RAHASIA");
    let audit = std::fs::read_to_string(dir.join(".semar-audit.log")).unwrap();
    assert!(audit.contains("event=executed"), "{audit}");
    assert!(!audit.contains("ISI-SANGAT-RAHASIA"), "{audit}");
    assert!(!audit.contains("TEKS-NOTIFIKASI-RAHASIA"), "{audit}");
    assert!(
        !audit.contains(&hash),
        "hash persetujuan tidak boleh di audit"
    );
    std::fs::remove_dir_all(&dir).ok();
}

#[test]
fn batas_ukuran_ditegakkan() {
    let dir = temp_dir("batas");
    std::fs::write(dir.join("besar.txt"), "a".repeat(70 * 1024)).unwrap();
    let (engine, _) = engine_in(&dir);
    let out = engine.handle_command("baca besar.txt");
    assert!(out.message.contains("terlalu besar"), "{}", out.message);

    let long_command = format!("notifikasi {}", "a".repeat(5000));
    let out = engine.handle_command(&long_command);
    assert_eq!(out.classification, "BLOCK");
    std::fs::remove_dir_all(&dir).ok();
}

#[test]
fn klasifikasi_check_tanpa_eksekusi() {
    let names = ["contoh".to_string()].into_iter().collect();
    let cases = [
        ("status", "SEPELE"),
        ("berhenti", "SEPELE"),
        ("daftar file", "SEPELE"),
        ("baca a.txt", "SEPELE"),
        ("buka contoh", "SEPELE"),
        ("buka https://example.com/", "BERISIKO"),
        ("buka https://127.0.0.1/admin", "BLOCK"),
        ("reset", "BERISIKO"),
        ("buat file a.txt isi", "BERISIKO"),
        ("hapus a.txt", "BLOCK"),
        ("baca ../a.txt", "BLOCK"),
        ("buka asing", "BLOCK"),
    ];
    for (input, label) in cases {
        let (classification, _) = classify_command(input, &names);
        assert_eq!(classification.label(), label, "{input}");
        if label == "BLOCK" {
            assert!(matches!(classification, Classification::Blocked(_)));
        }
    }
}

// ---- HUD HTTP ----

fn start_server(dir: &Path) -> (u16, String) {
    let (engine, _) = engine_in(dir);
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

fn extract_hash(response: &str) -> Option<String> {
    let start = response.find("\"hash\":\"")? + 8;
    let rest = &response[start..];
    let end = rest.find('"')?;
    Some(rest[..end].to_string())
}

fn post(port: u16, path: &str, token: Option<&str>, origin: Option<&str>, body: &str) -> String {
    let token_header = token
        .map(|t| format!("X-Semar-Token: {t}\r\n"))
        .unwrap_or_default();
    let origin_header = origin
        .map(|o| format!("Origin: {o}\r\n"))
        .unwrap_or_default();
    raw_request(
        port,
        &format!(
            "POST {path} HTTP/1.1\r\nHost: 127.0.0.1:{port}\r\n{origin_header}{token_header}\
             Content-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}",
            body.len()
        ),
    )
}

#[test]
fn hud_csrf_host_origin_token() {
    let dir = temp_dir("hud");
    let (port, token) = start_server(&dir);

    // Halaman HUD: tema gunungan + CSP ketat.
    let page = raw_request(
        port,
        &format!("GET / HTTP/1.1\r\nHost: 127.0.0.1:{port}\r\nConnection: close\r\n\r\n"),
    );
    assert!(page.starts_with("HTTP/1.1 200"), "{page:.200}");
    assert!(
        page.contains("Content-Security-Policy: default-src 'none'"),
        "{page:.400}"
    );
    assert!(page.contains("Gunungan"));
    assert!(page.contains("SEMAR"));
    assert!(
        !page.contains(&token),
        "token tidak boleh tertanam di halaman"
    );

    // Host salah (DNS rebinding) ditolak.
    let res = raw_request(
        port,
        "GET / HTTP/1.1\r\nHost: jahat.example\r\nConnection: close\r\n\r\n",
    );
    assert!(res.starts_with("HTTP/1.1 403"), "{res:.200}");

    // POST tanpa token / token salah ditolak.
    let res = post(port, "/command", None, None, "{\"command\":\"status\"}");
    assert!(res.starts_with("HTTP/1.1 401"), "{res:.200}");
    let res = post(
        port,
        "/command",
        Some("token-salah"),
        None,
        "{\"command\":\"status\"}",
    );
    assert!(res.starts_with("HTTP/1.1 401"), "{res:.200}");

    // Origin asing ditolak walau token benar (CSRF dari situs lain).
    let res = post(
        port,
        "/command",
        Some(&token),
        Some("https://jahat.example"),
        "{\"command\":\"status\"}",
    );
    assert!(res.starts_with("HTTP/1.1 403"), "{res:.200}");

    // Origin yang cocok + token benar: jalan.
    let origin = format!("http://127.0.0.1:{port}");
    let res = post(
        port,
        "/command",
        Some(&token),
        Some(&origin),
        "{\"command\":\"status\"}",
    );
    assert!(res.starts_with("HTTP/1.1 200"), "{res:.300}");
    assert!(res.contains("\"classification\":\"SEPELE\""), "{res}");
    std::fs::remove_dir_all(&dir).ok();
}

#[test]
fn hud_alur_persetujuan_dan_stop() {
    let dir = temp_dir("hud-alur");
    let (port, token) = start_server(&dir);

    // Teks berbahaya di perintah dikembalikan sebagai JSON teks, bukan HTML.
    let res = post(
        port,
        "/command",
        Some(&token),
        None,
        "{\"command\":\"notifikasi <script>alert(1)</script>\"}",
    );
    assert!(res.contains("application/json"), "{res:.300}");
    assert!(res.contains("nosniff"), "{res:.300}");

    let res = post(
        port,
        "/command",
        Some(&token),
        None,
        "{\"command\":\"buat file lewat-hud.txt isi hud\"}",
    );
    assert!(res.contains("\"classification\":\"BERISIKO\""), "{res}");
    assert!(!dir.join("lewat-hud.txt").exists());
    let hash = extract_hash(&res).expect("hash persetujuan di jawaban");

    // Stop mencabut persetujuan itu.
    let res = post(port, "/stop", Some(&token), None, "{}");
    assert!(res.starts_with("HTTP/1.1 200"), "{res:.200}");
    let res = post(
        port,
        "/approve",
        Some(&token),
        None,
        &format!("{{\"hash\":\"{hash}\"}}"),
    );
    assert!(res.starts_with("HTTP/1.1 403"), "{res:.300}");
    assert!(!dir.join("lewat-hud.txt").exists());

    // Reset lalu alur penuh berhasil sekali, replay ditolak.
    let res = post(port, "/reset", Some(&token), None, "{}");
    assert!(res.starts_with("HTTP/1.1 200"), "{res:.200}");
    let res = post(
        port,
        "/command",
        Some(&token),
        None,
        "{\"command\":\"buat file lewat-hud.txt isi hud\"}",
    );
    let hash = extract_hash(&res).unwrap();
    let res = post(
        port,
        "/approve",
        Some(&token),
        None,
        &format!("{{\"hash\":\"{hash}\"}}"),
    );
    assert!(res.starts_with("HTTP/1.1 200"), "{res:.300}");
    assert_eq!(
        std::fs::read_to_string(dir.join("lewat-hud.txt")).unwrap(),
        "isi hud"
    );
    let res = post(
        port,
        "/approve",
        Some(&token),
        None,
        &format!("{{\"hash\":\"{hash}\"}}"),
    );
    assert!(res.starts_with("HTTP/1.1 403"), "replay: {res:.300}");

    // Audit tidak memuat token sesi.
    let audit = std::fs::read_to_string(dir.join(".semar-audit.log")).unwrap();
    assert!(!audit.contains(&token));
    std::fs::remove_dir_all(&dir).ok();
}

#[test]
fn cli_check_dan_demo() {
    let bin = env!("CARGO_BIN_EXE_semar");

    let out = std::process::Command::new(bin)
        .args(["check", "status"])
        .output()
        .unwrap();
    assert_eq!(out.status.code(), Some(0));
    assert!(String::from_utf8_lossy(&out.stdout).contains("SEPELE"));

    let out = std::process::Command::new(bin)
        .args(["check", "buat", "file", "a.txt", "isi"])
        .output()
        .unwrap();
    assert_eq!(out.status.code(), Some(2));
    assert!(String::from_utf8_lossy(&out.stdout).contains("BERISIKO"));

    let out = std::process::Command::new(bin)
        .args(["check", "hapus", "a.txt"])
        .output()
        .unwrap();
    assert_eq!(out.status.code(), Some(3));
    assert!(String::from_utf8_lossy(&out.stdout).contains("BLOCK"));

    let out = std::process::Command::new(bin)
        .arg("demo")
        .output()
        .unwrap();
    assert!(
        out.status.success(),
        "{}",
        String::from_utf8_lossy(&out.stderr)
    );
    let stdout = String::from_utf8_lossy(&out.stdout);
    assert!(stdout.contains("sepele tanpa izin"), "{stdout}");
    assert!(stdout.contains("replay persetujuan ditolak"), "{stdout}");
}
