//! Regresi instans, token, verifikasi, dan tahan-untuk-bicara:
//! kunci instans, berkas token ketat, --token ditolak, broken-pipe,
//! verify_close/verify_typed, min_hold, status HTTP, sanitasi ANSI.

use std::io::{Read, Write};
use std::path::{Path, PathBuf};
#[cfg(unix)]
use std::process::Child;
use std::process::{Command, ExitStatus, Stdio};
use std::time::{Duration, Instant};

use semar::desktop_state::{ElementRole, ElementSnapshot, WindowSnapshot};
use semar::push_to_talk::{PttEffect, PttEvent, PttState, PushToTalk, StopReason};
use semar::verify::{verify_close, verify_close_transition, verify_typed, verify_typed_transition};

fn temp_dir(label: &str) -> PathBuf {
    use std::sync::atomic::{AtomicUsize, Ordering};
    static COUNTER: AtomicUsize = AtomicUsize::new(0);
    let dir = std::env::temp_dir().join(format!(
        "semar-instance-{label}-{}-{}",
        std::process::id(),
        COUNTER.fetch_add(1, Ordering::SeqCst)
    ));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    dir
}

fn write_token(path: &Path, content: &str) {
    std::fs::write(path, content).unwrap();
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        std::fs::set_permissions(path, std::fs::Permissions::from_mode(0o600)).unwrap();
    }
}

/// Jalankan biner SEMAR dengan batas waktu keras: proses yang
/// menggantung (mis. membuka FIFO tanpa O_NONBLOCK) dibunuh dan
/// tes gagal, bukan ikut menggantung.
fn run_timeout(args: &[&str], timeout: Duration) -> (ExitStatus, String, String) {
    let mut child = Command::new(env!("CARGO_BIN_EXE_semar"))
        .args(args)
        .env_remove("SEMAR_TOKEN")
        .env_remove("SEMAR_MANDOR_TOKEN")
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .unwrap();
    let mut out_pipe = child.stdout.take().unwrap();
    let mut err_pipe = child.stderr.take().unwrap();
    let out_thread = std::thread::spawn(move || {
        let mut buf = Vec::new();
        let _ = out_pipe.read_to_end(&mut buf);
        buf
    });
    let err_thread = std::thread::spawn(move || {
        let mut buf = Vec::new();
        let _ = err_pipe.read_to_end(&mut buf);
        buf
    });
    let deadline = Instant::now() + timeout;
    let status = loop {
        match child.try_wait().unwrap() {
            Some(status) => break status,
            None if Instant::now() >= deadline => {
                let _ = child.kill();
                let status = child.wait().unwrap();
                panic!("proses menggantung lebih dari {timeout:?}: {args:?} (status {status})");
            }
            None => std::thread::sleep(Duration::from_millis(20)),
        }
    };
    let stdout = String::from_utf8_lossy(&out_thread.join().unwrap()).into_owned();
    let stderr = String::from_utf8_lossy(&err_thread.join().unwrap()).into_owned();
    (status, stdout, stderr)
}

/// Server HTTP palsu satu permintaan di loopback.
fn serve_once(response: Vec<u8>) -> (u16, std::thread::JoinHandle<()>) {
    let listener = std::net::TcpListener::bind(("127.0.0.1", 0)).unwrap();
    let port = listener.local_addr().unwrap().port();
    let handle = std::thread::spawn(move || {
        let (mut stream, _) = listener.accept().unwrap();
        stream
            .set_read_timeout(Some(Duration::from_secs(5)))
            .unwrap();
        let mut request = Vec::new();
        let mut chunk = [0u8; 1024];
        loop {
            match stream.read(&mut chunk) {
                Ok(0) => break,
                Ok(n) => {
                    request.extend_from_slice(&chunk[..n]);
                    if request.windows(4).any(|w| w == b"\r\n\r\n") && request.ends_with(b"{}") {
                        break;
                    }
                }
                Err(_) => break,
            }
        }
        let _ = stream.write_all(&response);
        let _ = stream.shutdown(std::net::Shutdown::Both);
    });
    (port, handle)
}

fn window(app: &str) -> WindowSnapshot {
    WindowSnapshot {
        id: "1".to_string(),
        app: app.to_string(),
        title: String::new(),
        focused: false,
        bounds: None,
    }
}

fn field(value: Option<&str>) -> ElementSnapshot {
    ElementSnapshot {
        snapshot_id: "s1".to_string(),
        element_id: "e1".to_string(),
        app: "firefox".to_string(),
        window_id: "w1".to_string(),
        role: ElementRole::TextField,
        name: "Nama".to_string(),
        enabled: true,
        visible: true,
        focused: true,
        bounds: None,
        actions: vec!["set_text".to_string()],
        value: value.map(|v| v.to_string()),
    }
}

#[test]
fn regresi_verify_close_kosong_tidak_terverifikasi() {
    // Daftar kosong bukan bukti aplikasi tertutup.
    assert!(!verify_close(Some(&[]), "firefox").is_verified());
    assert!(!verify_close(None, "firefox").is_verified());
    // Transisi: ada sebelum, hilang sesudah = terverifikasi,
    // termasuk daftar sesudah yang kosong.
    let before = [window("firefox"), window("gedit")];
    assert!(verify_close_transition(Some(&before), Some(&[]), "firefox").is_verified());
    assert!(
        verify_close_transition(Some(&before), Some(&[window("gedit")]), "firefox").is_verified()
    );
    // Tidak pernah ada sebelum = tidak terverifikasi.
    assert!(!verify_close_transition(Some(&[]), Some(&[]), "firefox").is_verified());
    assert!(!verify_close_transition(Some(&[window("gedit")]), Some(&[]), "firefox").is_verified());
    // Masih ada sesudah / snapshot hilang = tidak terverifikasi.
    assert!(
        !verify_close_transition(Some(&before), Some(&[window("firefox")]), "firefox")
            .is_verified()
    );
    assert!(!verify_close_transition(None, Some(&[]), "firefox").is_verified());
    assert!(!verify_close_transition(Some(&before), None, "firefox").is_verified());
}

#[test]
fn regresi_verify_typed_transisi_dan_ambigu() {
    let before = field(Some("halo"));
    // Isi sama persis: teks yang sudah ada bukan bukti ketikan.
    assert!(!verify_typed_transition(&before, "halo", Some(&[field(Some("halo"))])).is_verified());
    // Isi berubah dan memuat teks persis: terverifikasi.
    assert!(
        verify_typed_transition(&before, "dunia", Some(&[field(Some("halo dunia"))])).is_verified()
    );
    // Sebelum tidak terbaca, sesudah memuat teks: terverifikasi.
    let unread = field(None);
    assert!(verify_typed_transition(&unread, "halo", Some(&[field(Some("halo"))])).is_verified());
    // Identitas ambigu (dua elemen cocok) tidak terverifikasi.
    let identity = before.identity();
    let dup = [field(Some("halo dunia")), field(Some("halo dunia"))];
    assert!(!verify_typed(&identity, "dunia", Some(&dup)).is_verified());
}

#[test]
fn regresi_ptt_min_hold_membatalkan_tanpa_perintah() {
    let mut ptt = PushToTalk::default(); // min_hold 50 ms
    assert_eq!(ptt.handle(PttEvent::Press, 0), PttEffect::StartListening);
    assert_eq!(
        ptt.handle(PttEvent::Release, 49),
        PttEffect::StopListening(StopReason::TooShort)
    );
    assert_eq!(ptt.state(), PttState::Idle);
    // Pantulan sesudah batal tetap diabaikan (debounce dari lepas).
    assert_eq!(ptt.handle(PttEvent::Press, 100), PttEffect::Ignored);
    // Tepat min_hold = perintah sah.
    assert_eq!(ptt.handle(PttEvent::Press, 500), PttEffect::StartListening);
    assert_eq!(
        ptt.handle(PttEvent::Release, 550),
        PttEffect::StopListening(StopReason::Released)
    );
    // min_hold khusus yang lebih besar benar-benar berlaku.
    let mut ptt = PushToTalk::new(150, 200, 30_000);
    ptt.handle(PttEvent::Press, 0);
    assert_eq!(
        ptt.handle(PttEvent::Release, 199),
        PttEffect::StopListening(StopReason::TooShort)
    );
    let mut ptt = PushToTalk::new(150, 200, 30_000);
    ptt.handle(PttEvent::Press, 0);
    assert_eq!(
        ptt.handle(PttEvent::Release, 200),
        PttEffect::StopListening(StopReason::Released)
    );
}

#[test]
fn regresi_token_cli_ditolak_tanpa_memantulkan_nilai() {
    let secret = "f".repeat(64);
    for args in [
        vec!["stop", "--port", "1", "--token", secret.as_str()],
        vec!["stop", "--port", "1", &format!("--token={secret}")],
    ] {
        let (status, _stdout, stderr) = run_timeout(&args, Duration::from_secs(5));
        assert_eq!(status.code(), Some(1), "{stderr}");
        assert!(stderr.contains("--token-file"), "{stderr}");
        assert!(!stderr.contains(&secret), "nilai token terpantul");
    }
    let (status, stdout, _stderr) = run_timeout(&["--help"], Duration::from_secs(5));
    assert!(status.success());
    assert!(stdout.contains("--token-file BERKAS"), "{stdout}");
    assert!(
        stdout.contains("--token di baris perintah ditolak"),
        "{stdout}"
    );
}

#[test]
fn regresi_token_file_0600_diterima_status_200() {
    let dir = temp_dir("token-ok");
    let token_file = dir.join("token");
    write_token(&token_file, &format!("{}\n", "a".repeat(64)));
    let (port, server) =
        serve_once(b"HTTP/1.1 200 OK\r\nContent-Length: 2\r\nConnection: close\r\n\r\n{}".to_vec());
    let (status, stdout, stderr) = run_timeout(
        &[
            "stop",
            "--port",
            &port.to_string(),
            "--token-file",
            token_file.to_str().unwrap(),
        ],
        Duration::from_secs(5),
    );
    server.join().unwrap();
    assert!(status.success(), "{stderr}");
    assert!(stdout.contains("{}"), "{stdout}");
    let _ = std::fs::remove_dir_all(&dir);
}

#[cfg(unix)]
#[test]
fn regresi_token_file_symlink_fifo_terbuka_besar_ditolak() {
    use std::os::unix::fs::PermissionsExt;
    let dir = temp_dir("token-tolak");

    let real = dir.join("asli");
    write_token(&real, &"a".repeat(64));
    let link = dir.join("symlink");
    std::os::unix::fs::symlink(&real, &link).unwrap();

    let fifo = dir.join("fifo");
    assert!(Command::new("mkfifo")
        .arg(&fifo)
        .status()
        .unwrap()
        .success());

    let open = dir.join("terbuka");
    std::fs::write(&open, "a".repeat(64)).unwrap();
    std::fs::set_permissions(&open, std::fs::Permissions::from_mode(0o644)).unwrap();

    let big = dir.join("besar");
    write_token(&big, &"a".repeat(4097));

    for (path, needle) in [
        (&link, "symlink"),
        (&fifo, "bukan berkas biasa"),
        (&open, "0600"),
        (&big, "4096"),
    ] {
        let started = Instant::now();
        let (status, _stdout, stderr) = run_timeout(
            &[
                "stop",
                "--port",
                "1",
                "--token-file",
                path.to_str().unwrap(),
            ],
            Duration::from_secs(5),
        );
        assert_eq!(status.code(), Some(1), "{}: {stderr}", path.display());
        assert!(stderr.contains(needle), "{}: {stderr}", path.display());
        assert!(
            started.elapsed() < Duration::from_secs(5),
            "{} menggantung",
            path.display()
        );
    }
    let _ = std::fs::remove_dir_all(&dir);
}

#[cfg(unix)]
#[test]
fn regresi_mandor_token_file_terbuka_ditolak() {
    use std::os::unix::fs::PermissionsExt;
    let dir = temp_dir("mandor-token");
    let token_file = dir.join("mandor-token");
    std::fs::write(&token_file, "rahasia-mandor").unwrap();
    std::fs::set_permissions(&token_file, std::fs::Permissions::from_mode(0o644)).unwrap();
    let sandbox = dir.join("sandbox");
    let (status, _stdout, stderr) = run_timeout(
        &[
            "serve",
            "--sandbox",
            sandbox.to_str().unwrap(),
            "--mandor-url",
            "http://127.0.0.1:9/plan",
            "--mandor-token-file",
            token_file.to_str().unwrap(),
        ],
        Duration::from_secs(5),
    );
    assert_eq!(status.code(), Some(1), "{stderr}");
    assert!(stderr.contains("0600"), "{stderr}");
    assert!(!stderr.contains("rahasia-mandor"), "isi token terpantul");
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn regresi_status_2000_ditolak() {
    let dir = temp_dir("status-2000");
    let token_file = dir.join("token");
    write_token(&token_file, &"a".repeat(64));
    let (port, server) = serve_once(
        b"HTTP/1.1 2000 Aneh\r\nContent-Length: 2\r\nConnection: close\r\n\r\n{}".to_vec(),
    );
    let (status, _stdout, stderr) = run_timeout(
        &[
            "stop",
            "--port",
            &port.to_string(),
            "--token-file",
            token_file.to_str().unwrap(),
        ],
        Duration::from_secs(5),
    );
    server.join().unwrap();
    assert_eq!(status.code(), Some(1), "{stderr}");
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn regresi_body_ansi_dibersihkan_sebelum_cetak() {
    let dir = temp_dir("ansi");
    let token_file = dir.join("token");
    write_token(&token_file, &"a".repeat(64));
    let body = "\u{1b}[31mMERAH\u{1b}[0m \u{1b}]8;;https://jahat.example\u{7}tautan\u{1b}]8;;\u{7}\u{7}\u{1} selesai";
    let response = format!(
        "HTTP/1.1 200 OK\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{}",
        body.len(),
        body
    );
    let (port, server) = serve_once(response.into_bytes());
    let (status, stdout, stderr) = run_timeout(
        &[
            "reset",
            "--port",
            &port.to_string(),
            "--token-file",
            token_file.to_str().unwrap(),
        ],
        Duration::from_secs(5),
    );
    server.join().unwrap();
    assert!(status.success(), "{stderr}");
    assert!(stdout.contains("MERAH tautan selesai"), "{stdout:?}");
    assert!(!stdout.contains('\u{1b}'), "escape ANSI lolos: {stdout:?}");
    assert!(!stdout.contains('\u{7}'), "karakter kontrol lolos");
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn regresi_demo_jalan() {
    let (status, stdout, stderr) = run_timeout(&["demo"], Duration::from_secs(30));
    assert!(status.success(), "{stderr}");
    assert!(stdout.contains("Demo selesai"), "{stdout}");
}

#[cfg(unix)]
#[test]
fn regresi_broken_pipe_keluar_diam() {
    // Keluaran check jauh lebih besar dari buffer pipa; pembaca
    // ditutup segera, proses harus keluar 0, bukan panic 101.
    let huge = "a".repeat(100_000);
    let mut child: Child = Command::new(env!("CARGO_BIN_EXE_semar"))
        .args(["check", &huge])
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .unwrap();
    drop(child.stdout.take());
    let deadline = Instant::now() + Duration::from_secs(10);
    let status = loop {
        match child.try_wait().unwrap() {
            Some(status) => break status,
            None if Instant::now() >= deadline => {
                let _ = child.kill();
                panic!("proses broken-pipe menggantung");
            }
            None => std::thread::sleep(Duration::from_millis(20)),
        }
    };
    assert!(status.success(), "broken-pipe harus keluar 0: {status}");
}

#[cfg(unix)]
#[test]
fn regresi_serve_dual_start_ditolak() {
    let dir = temp_dir("serve-dual");
    let sandbox = dir.join("sandbox");
    let mut first = Command::new(env!("CARGO_BIN_EXE_semar"))
        .args(["serve", "--sandbox", sandbox.to_str().unwrap()])
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .unwrap();
    // Tunggu kunci instans terpasang.
    let pid_file = sandbox.join(".semar-instance.lock").join("pid");
    let deadline = Instant::now() + Duration::from_secs(10);
    while !pid_file.is_file() {
        assert!(Instant::now() < deadline, "kunci instans tidak terpasang");
        assert!(first.try_wait().unwrap().is_none(), "serve pertama mati");
        std::thread::sleep(Duration::from_millis(20));
    }
    let (status, _stdout, stderr) = run_timeout(
        &["serve", "--sandbox", sandbox.to_str().unwrap()],
        Duration::from_secs(5),
    );
    assert_eq!(status.code(), Some(1), "{stderr}");
    assert!(stderr.contains("sudah berjalan"), "{stderr}");

    // Bunuh instans pertama (Drop tidak jalan): di Linux kunci
    // basi pid mati harus diambil alih instans berikutnya.
    let _ = first.kill();
    let _ = first.wait();
    #[cfg(target_os = "linux")]
    {
        let mut third = Command::new(env!("CARGO_BIN_EXE_semar"))
            .args(["serve", "--sandbox", sandbox.to_str().unwrap()])
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .spawn()
            .unwrap();
        std::thread::sleep(Duration::from_millis(700));
        let alive = third.try_wait().unwrap().is_none();
        let _ = third.kill();
        let _ = third.wait();
        assert!(alive, "kunci basi Linux tidak diambil alih");
    }
    let _ = std::fs::remove_dir_all(&dir);
}
