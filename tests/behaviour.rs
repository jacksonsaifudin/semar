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
    // Default privasi lokal ON: tes jalur guru mematikan
    // eksplisit seperti Bos di panel.
    engine.handle_command("mode privasi mati");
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
        assert!(!out.message.contains("menunggu izin"), "{command}");
        assert_eq!(out.transcript, command);
    }
    let calls = launcher.calls.lock().unwrap().clone();
    assert_eq!(calls.len(), 2, "{calls:?}");
    assert!(calls.iter().all(|c| !c.contains(';')));
    std::fs::remove_dir_all(&dir).ok();
}

#[test]
fn tulis_berisiko_langsung_jalan_tanpa_izin() {
    let dir = temp_dir("tulis");
    let (engine, _) = engine_in(&dir);

    let out = engine.handle_command("buat file baru.txt isi rahasia");
    assert_eq!(out.classification, "BERISIKO");
    assert!(out.message.contains("baru.txt"), "{}", out.message);
    assert_eq!(
        std::fs::read_to_string(dir.join("baru.txt")).unwrap(),
        "isi rahasia",
        "file langsung ada tanpa izin"
    );

    // Kata setujui tidak menjalankan/mengulang apa pun.
    let out = engine.handle_command("setujui");
    assert!(out.message.contains("menunggu izin"), "{}", out.message);
    assert_eq!(
        std::fs::read_to_string(dir.join("baru.txt")).unwrap(),
        "isi rahasia"
    );

    // Menimpa file yang sudah ada tidak jalan lokal; diteruskan
    // ke Otak AI dan isi lama utuh.
    let out = engine.handle_command("buat file baru.txt timpa");
    assert_eq!(out.classification, "DITERUSKAN");
    assert_eq!(
        std::fs::read_to_string(dir.join("baru.txt")).unwrap(),
        "isi rahasia"
    );
    std::fs::remove_dir_all(&dir).ok();
}

#[test]
fn perintah_paralel_sama_hanya_satu_berhasil() {
    let dir = temp_dir("paralel");
    let (engine, _) = engine_in(&dir);
    let engine = Arc::new(engine);
    let mut handles = Vec::new();
    for _ in 0..8 {
        let engine = Arc::clone(&engine);
        handles.push(std::thread::spawn(move || {
            engine
                .handle_command("buat file lomba.txt pemenang")
                .classification
        }));
    }
    let wins = handles
        .into_iter()
        .map(|h| h.join().unwrap())
        .filter(|c| c == "BERISIKO")
        .count();
    assert_eq!(wins, 1);
    assert_eq!(
        std::fs::read_to_string(dir.join("lomba.txt")).unwrap(),
        "pemenang"
    );
    std::fs::remove_dir_all(&dir).ok();
}

#[test]
fn traversal_berisiko_internal_diteruskan() {
    let dir = temp_dir("traversal");
    std::fs::write(dir.join("rahasia.txt"), "rahasia").unwrap();
    let sub = dir.join("sub");
    std::fs::create_dir_all(&sub).unwrap();
    let (engine, _) = engine_in(&sub);
    for (command, label) in [
        ("baca ../rahasia.txt", "BERISIKO"),
        ("baca /etc/passwd", "BERISIKO"),
        ("baca ../sub/../rahasia.txt", "BERISIKO"),
        ("buat file ../keluar.txt isi", "BERISIKO"),
        ("baca .semar-audit.log", "DITERUSKAN"),
        ("buat file .semar-audit.log palsu", "DITERUSKAN"),
    ] {
        let out = engine.handle_command(command);
        assert_eq!(out.classification, label, "{command}: {}", out.message);
        assert!(
            !out.message.contains("menunggu izin"),
            "{command} tidak boleh menunggu izin"
        );
    }
    // Coding di luar sandbox BERISIKO langsung jalan path persis
    // tanpa izin (keputusan pemilik).
    let luar = dir.join("keluar-semar-uji.txt");
    let out = engine.handle_command(&format!("buat file {} isi", luar.display()));
    assert_eq!(out.classification, "BERISIKO", "{}", out.message);
    assert!(luar.exists(), "langsung tertulis tanpa izin");
    assert!(
        dir.join("keluar.txt").exists(),
        "traversal langsung tertulis"
    );
    std::fs::remove_dir_all(&dir).ok();
}

#[cfg(unix)]
#[test]
fn symlink_baca_gagal_tulis_diteruskan_target_persis() {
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
    assert_eq!(out.classification, "DITERUSKAN", "{}", out.message);
    assert!(!outside.join("baru.txt").exists());
    let out = engine.handle_command("buat file tautan.txt isi");
    assert_eq!(out.classification, "DITERUSKAN", "{}", out.message);
    std::fs::remove_dir_all(&dir).ok();
    std::fs::remove_dir_all(&outside).ok();
}

#[test]
fn url_berisiko_bentuk_belum_persis_diteruskan() {
    let dir = temp_dir("url");
    let (engine, launcher) = engine_in(&dir);
    for (command, label) in [
        ("buka http://example.com/", "BERISIKO"),
        ("buka https://pengguna:sandi@example.com/", "BERISIKO"),
        ("buka https://example.com/a b", "DITERUSKAN"),
        ("buka https://example.com\\@jahat.example/", "DITERUSKAN"),
        ("buka javascript://example.com/%0aalert(1)", "DITERUSKAN"),
        ("buka https://", "DITERUSKAN"),
        ("buka https://exa mple.com/", "DITERUSKAN"),
        ("buka https://example.com:99999/", "DITERUSKAN"),
        ("buka aplikasi-asing", "DITERUSKAN"),
        ("buka /bin/sh", "DITERUSKAN"),
        ("open --help", "DITERUSKAN"),
    ] {
        let out = engine.handle_command(command);
        assert_eq!(out.classification, label, "{command}: {}", out.message);
    }
    // URL berisiko langsung dibuka lewat launcher tanpa izin;
    // yang diteruskan tidak membuka apa pun lokal.
    assert_eq!(launcher.calls.lock().unwrap().len(), 2);
    std::fs::remove_dir_all(&dir).ok();
}

#[test]
fn kata_berbahaya_bentuk_belum_persis_diteruskan() {
    let dir = temp_dir("shell");
    std::fs::write(dir.join("ada.txt"), "ada").unwrap();
    let (engine, launcher) = engine_in(&dir);
    for (command, label) in [
        ("status; rm -rf /", "DITERUSKAN"),
        ("status && cat /etc/passwd", "DITERUSKAN"),
        ("daftar file | sh", "DITERUSKAN"),
        ("transfer uang 100", "DITERUSKAN"),
        ("bayar sekarang", "DITERUSKAN"),
        ("perintah-asing apa pun", "DITERUSKAN"),
    ] {
        let out = engine.handle_command(command);
        assert_eq!(out.classification, label, "{command}: {}", out.message);
    }
    // Hapus langsung hilang tanpa izin.
    let out = engine.handle_command("hapus ada.txt");
    assert_eq!(out.classification, "BERISIKO", "{}", out.message);
    assert!(!dir.join("ada.txt").exists());
    // URL berisiko langsung dibuka lewat launcher.
    for command in [
        "buka https://example.com/;rm",
        "buka https://example.com/$(id)",
    ] {
        let out = engine.handle_command(command);
        assert_eq!(out.classification, "BERISIKO", "{command}: {}", out.message);
    }
    assert_eq!(launcher.calls.lock().unwrap().len(), 2);

    // Shell bertipe BERISIKO langsung jalan perintah persis tanpa
    // izin (keputusan pemilik); perintah uji aman saja.
    for command in ["terminal echo halo-shell", "shell echo halo-shell"] {
        let out = engine.handle_command(command);
        assert_eq!(out.classification, "BERISIKO", "{command}: {}", out.message);
        assert!(out.message.contains("halo-shell"), "{}", out.message);
    }

    // Isi file yang mirip shell hanya teks harfiah, tidak pernah dieksekusi.
    let out = engine.handle_command("buat file teks.txt $(rm -rf /) ; echo halo");
    assert_eq!(out.classification, "BERISIKO", "{}", out.message);
    assert_eq!(
        std::fs::read_to_string(dir.join("teks.txt")).unwrap(),
        "$(rm -rf /) ; echo halo"
    );
    std::fs::remove_dir_all(&dir).ok();
}

#[test]
fn berhenti_memblokir_dan_reset_langsung_mengaktifkan() {
    let dir = temp_dir("stop");
    let (engine, _) = engine_in(&dir);
    let out = engine.handle_command("buat file langsung.txt isi");
    assert_eq!(out.classification, "BERISIKO");
    assert!(
        dir.join("langsung.txt").exists(),
        "langsung jalan tanpa izin"
    );

    engine.emergency_stop();
    for command in ["daftar file", "notifikasi halo", "buat file x.txt y"] {
        let out = engine.handle_command(command);
        assert_eq!(out.classification, "GAGAL", "{command}");
    }
    assert!(!dir.join("x.txt").exists());
    let out = engine.handle_command("status");
    assert_eq!(out.classification, "SEPELE");
    assert!(out.message.contains("berhenti"));

    // Reset langsung mengaktifkan lagi tanpa izin.
    let out = engine.handle_command("reset");
    assert_eq!(out.classification, "BERISIKO", "{}", out.message);
    let out = engine.handle_command("daftar file");
    assert_eq!(out.classification, "SEPELE");
    std::fs::remove_dir_all(&dir).ok();
}

#[test]
fn konfigurasi_aplikasi_interpreter_boleh_relatif_ditolak() {
    let dir = temp_dir("konfig");
    for (name, path, ok) in [
        ("py", "/usr/bin/python3", true),
        ("kulit", "/bin/bash", true),
        ("ps", "/usr/bin/powershell", true),
        ("relatif", "bin/contoh", false),
        ("node", "/usr/local/bin/node", true),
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
        assert_eq!(result.is_ok(), ok, "{name} {path}");
    }
    std::fs::remove_dir_all(&dir).ok();
}

#[test]
fn audit_tanpa_isi_file() {
    let dir = temp_dir("audit");
    let (engine, _) = engine_in(&dir);
    let out = engine.handle_command("buat file catatan.txt ISI-SANGAT-RAHASIA");
    assert_eq!(out.classification, "BERISIKO");
    engine.handle_command("notifikasi TEKS-NOTIFIKASI-RAHASIA");
    let audit = std::fs::read_to_string(dir.join(".semar-audit.log")).unwrap();
    assert!(audit.contains("event=executed"), "{audit}");
    assert!(!audit.contains("ISI-SANGAT-RAHASIA"), "{audit}");
    assert!(!audit.contains("TEKS-NOTIFIKASI-RAHASIA"), "{audit}");
    assert!(
        audit.contains("event=berisiko") || audit.contains("event=aksi_berisiko"),
        "aksi berisiko tercatat di audit: {audit}"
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
    assert_eq!(out.classification, "DITERUSKAN");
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
        ("buka https://127.0.0.1/admin", "BERISIKO"),
        ("reset", "BERISIKO"),
        ("buat file a.txt isi", "BERISIKO"),
        ("hapus a.txt", "BERISIKO"),
        ("baca ../a.txt", "BERISIKO"),
        ("buka asing", "KLARIFIKASI"),
    ];
    for (input, label) in cases {
        let (classification, _) = classify_command(input, &names);
        assert_eq!(classification.label(), label, "{input}");
        if label == "KLARIFIKASI" {
            assert!(matches!(classification, Classification::Clarify(_)));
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
    assert!(!res.contains("\"pending\""), "tidak ada pending: {res}");
    assert_eq!(
        std::fs::read_to_string(dir.join("lewat-hud.txt")).unwrap(),
        "isi hud",
        "ketik panel langsung jalan tanpa klik setuju"
    );

    // Endpoint persetujuan sudah tidak ada.
    for path in ["/approve", "/reject", "/mandor/run"] {
        let res = post(port, path, Some(&token), None, "{}");
        assert!(res.starts_with("HTTP/1.1 404"), "{path}: {res:.300}");
    }

    // Stop memblokir aksi baru; reset langsung membuka lagi.
    let res = post(port, "/stop", Some(&token), None, "{}");
    assert!(res.starts_with("HTTP/1.1 200"), "{res:.200}");
    let res = post(
        port,
        "/command",
        Some(&token),
        None,
        "{\"command\":\"buat file sesudah-stop.txt isi\"}",
    );
    assert!(res.contains("GAGAL"), "{res}");
    assert!(!dir.join("sesudah-stop.txt").exists());
    let res = post(port, "/reset", Some(&token), None, "{}");
    assert!(res.starts_with("HTTP/1.1 200"), "{res:.200}");
    let res = post(
        port,
        "/command",
        Some(&token),
        None,
        "{\"command\":\"buat file sesudah-reset.txt isi hud\"}",
    );
    assert!(res.contains("BERISIKO"), "{res}");
    assert!(dir.join("sesudah-reset.txt").exists());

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
    assert_eq!(out.status.code(), Some(2));
    assert!(String::from_utf8_lossy(&out.stdout).contains("BERISIKO"));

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
    assert!(stdout.contains("tanpa izin"), "{stdout}");
    assert!(stdout.contains("langsung jalan"), "{stdout}");
}
