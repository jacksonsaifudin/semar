//! SSE panel HUD: tiket sekali pakai, event panel pertama,
//! tiket dipakai ulang/tanpa tiket ditolak, token sesi tidak
//! pernah masuk URL, dan HUD memakai EventSource dengan
//! polling hanya sebagai cadangan.

use std::collections::BTreeMap;
use std::io::{Read, Write};
use std::net::TcpStream;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::Duration;

use semar::engine::{Engine, Launcher};
use semar::sandbox::Sandbox;
use semar::server::Server;

struct LauncherDiam;

impl Launcher for LauncherDiam {
    fn launch_app(&self, _path: &Path, _args: &[String]) -> Result<(), String> {
        Ok(())
    }
    fn open_url(&self, _url: &str) -> Result<(), String> {
        Ok(())
    }
}

fn mulai_server() -> (u16, String, PathBuf) {
    let dir = std::env::temp_dir().join(format!(
        "semar-sse-{}-{}",
        std::process::id(),
        semar::sha256::random_hex(4)
    ));
    std::fs::create_dir_all(&dir).unwrap();
    let engine = Engine::new(
        Sandbox::open(&dir).unwrap(),
        BTreeMap::new(),
        Box::new(LauncherDiam),
    )
    .unwrap();
    let server = Server::bind(Arc::new(engine)).unwrap();
    let port = server.port();
    let token = server.token().to_string();
    std::thread::spawn(move || server.serve_forever());
    (port, token, dir)
}

fn minta(port: u16, permintaan: &str) -> String {
    let mut stream = TcpStream::connect(("127.0.0.1", port)).unwrap();
    stream
        .set_read_timeout(Some(Duration::from_secs(5)))
        .unwrap();
    stream.write_all(permintaan.as_bytes()).unwrap();
    let mut respons = String::new();
    let _ = stream.read_to_string(&mut respons);
    respons
}

fn post_tiket(port: u16, token: &str) -> String {
    let body = "{}";
    let respons = minta(
        port,
        &format!(
            "POST /events/ticket HTTP/1.1\r\nHost: 127.0.0.1:{port}\r\n\
             X-Semar-Token: {token}\r\nContent-Type: application/json\r\n\
             Content-Length: {}\r\nConnection: close\r\n\r\n{body}",
            body.len()
        ),
    );
    assert!(respons.starts_with("HTTP/1.1 200"), "{respons:.300}");
    let mulai = respons.find("\"ticket\":\"").unwrap() + "\"ticket\":\"".len();
    let akhir = respons[mulai..].find('"').unwrap() + mulai;
    respons[mulai..akhir].to_string()
}

#[test]
fn sse_tiket_sekali_pakai_dan_event_panel() {
    let (port, token, dir) = mulai_server();

    // Tanpa tiket: ditolak, tidak ada aliran event.
    let respons = minta(
        port,
        &format!("GET /events HTTP/1.1\r\nHost: 127.0.0.1:{port}\r\nConnection: close\r\n\r\n"),
    );
    assert!(respons.starts_with("HTTP/1.1 401"), "{respons:.300}");

    // Tiket tanpa token sesi tidak diterbitkan.
    let respons = minta(
        port,
        &format!(
            "POST /events/ticket HTTP/1.1\r\nHost: 127.0.0.1:{port}\r\n\
             Content-Type: application/json\r\nContent-Length: 2\r\n\
             Connection: close\r\n\r\n{{}}"
        ),
    );
    assert!(respons.starts_with("HTTP/1.1 401"), "{respons:.300}");

    // Tiket sah: aliran SSE text/event-stream + event panel
    // pertama berisi notifikasi/pilot/privasi.
    let tiket = post_tiket(port, &token);
    assert_ne!(tiket, token, "tiket bukan token sesi");
    let mut stream = TcpStream::connect(("127.0.0.1", port)).unwrap();
    stream
        .set_read_timeout(Some(Duration::from_secs(5)))
        .unwrap();
    stream
        .write_all(
            format!(
                "GET /events?ticket={tiket} HTTP/1.1\r\nHost: 127.0.0.1:{port}\r\n\
                 Connection: close\r\n\r\n"
            )
            .as_bytes(),
        )
        .unwrap();
    let mut diterima = String::new();
    let mut buf = [0u8; 4096];
    while !diterima.contains("event: panel") || !diterima.contains("\"notifications\"") {
        let n = stream.read(&mut buf).unwrap();
        assert!(
            n > 0,
            "aliran SSE tertutup sebelum event panel: {diterima:.300}"
        );
        diterima.push_str(&String::from_utf8_lossy(&buf[..n]));
    }
    assert!(diterima.starts_with("HTTP/1.1 200"), "{diterima:.300}");
    assert!(
        diterima.contains("Content-Type: text/event-stream"),
        "{diterima:.400}"
    );
    assert!(diterima.contains("\"pilot\""), "{diterima:.600}");
    assert!(diterima.contains("\"privacy\""), "{diterima:.600}");
    assert!(!diterima.contains(&token), "token sesi tidak di aliran");
    drop(stream);

    // Tiket yang sama tidak bisa dipakai ulang.
    let respons = minta(
        port,
        &format!(
            "GET /events?ticket={tiket} HTTP/1.1\r\nHost: 127.0.0.1:{port}\r\n\
             Connection: close\r\n\r\n"
        ),
    );
    assert!(respons.starts_with("HTTP/1.1 401"), "{respons:.300}");

    // Polling cadangan tetap hidup dengan payload yang sama.
    let body = "{}";
    let respons = minta(
        port,
        &format!(
            "POST /poll HTTP/1.1\r\nHost: 127.0.0.1:{port}\r\n\
             X-Semar-Token: {token}\r\nContent-Type: application/json\r\n\
             Content-Length: {}\r\nConnection: close\r\n\r\n{body}",
            body.len()
        ),
    );
    assert!(respons.starts_with("HTTP/1.1 200"), "{respons:.300}");
    assert!(respons.contains("\"notifications\""), "{respons:.400}");
    assert!(respons.contains("\"pilot\""), "{respons:.400}");

    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn hud_memakai_eventsource_dan_waveform_raf() {
    let (port, _token, dir) = mulai_server();
    let halaman = minta(
        port,
        &format!("GET / HTTP/1.1\r\nHost: 127.0.0.1:{port}\r\nConnection: close\r\n\r\n"),
    );
    assert!(
        halaman.contains("new EventSource('/events?ticket='"),
        "HUD SSE"
    );
    assert!(
        halaman.contains("mulaiPollingCadangan"),
        "fallback polling ada"
    );
    assert!(
        !halaman.contains("setInterval(segarkanStatus"),
        "segarkanStatus tidak lagi interval"
    );
    assert!(
        !halaman.contains("setInterval(gambarWaveform"),
        "waveform tidak lagi interval"
    );
    assert!(
        halaman.contains("requestAnimationFrame(putaranWaveform)"),
        "waveform requestAnimationFrame"
    );
    let _ = std::fs::remove_dir_all(&dir);
}

/// Regresi loop putaran 38-40: tanpa watcher, payload panel
/// SSE/poll tidak boleh menyentuh enumerasi jendela desktop.
/// Di Linux windows() menelurkan xdotool+xprop per jendela,
/// sehingga event panel pertama bisa melewati timeout klien
/// di mesin ber-X11 terbebani.
#[test]
fn sse_tanpa_watcher_tidak_menyentuh_jendela_desktop() {
    use semar::desktop::{Desktop, MouseButton, SettingsPage, VolumeAction};
    use std::sync::atomic::{AtomicUsize, Ordering};

    struct DesktopLambat(Arc<AtomicUsize>);
    impl Desktop for DesktopLambat {
        fn type_text(&self, _t: &str) -> Result<(), String> {
            Ok(())
        }
        fn press_key(&self, _c: &str) -> Result<(), String> {
            Ok(())
        }
        fn move_mouse(&self, _x: i32, _y: i32) -> Result<(), String> {
            Ok(())
        }
        fn click_mouse(
            &self,
            _b: MouseButton,
            _c: u32,
            _a: Option<(i32, i32)>,
        ) -> Result<(), String> {
            Ok(())
        }
        fn scroll(&self, _c: i32) -> Result<(), String> {
            Ok(())
        }
        fn focus_app(&self, _n: &str) -> Result<(), String> {
            Ok(())
        }
        fn close_app(&self, _n: &str) -> Result<(), String> {
            Ok(())
        }
        fn volume(&self, _a: VolumeAction) -> Result<(), String> {
            Ok(())
        }
        fn open_settings(&self, _p: SettingsPage) -> Result<(), String> {
            Ok(())
        }
        fn windows(&self) -> Result<Vec<semar::desktop_state::WindowSnapshot>, String> {
            self.0.fetch_add(1, Ordering::SeqCst);
            std::thread::sleep(Duration::from_secs(3));
            Ok(Vec::new())
        }
    }

    let dir = std::env::temp_dir().join(format!(
        "semar-sse-lambat-{}-{}",
        std::process::id(),
        semar::sha256::random_hex(4)
    ));
    std::fs::create_dir_all(&dir).unwrap();
    let panggilan = Arc::new(AtomicUsize::new(0));
    let engine = Engine::with_desktop_discover(
        Sandbox::open(&dir).unwrap(),
        BTreeMap::new(),
        Box::new(LauncherDiam),
        Box::new(DesktopLambat(Arc::clone(&panggilan))),
        false,
    )
    .unwrap();
    let server = Server::bind(Arc::new(engine)).unwrap();
    let port = server.port();
    let token = server.token().to_string();
    std::thread::spawn(move || server.serve_forever());

    let mulai = std::time::Instant::now();
    let tiket = post_tiket(port, &token);
    let mut stream = TcpStream::connect(("127.0.0.1", port)).unwrap();
    stream
        .set_read_timeout(Some(Duration::from_secs(5)))
        .unwrap();
    stream
        .write_all(
            format!(
                "GET /events?ticket={tiket} HTTP/1.1\r\nHost: 127.0.0.1:{port}\r\n\
                 Connection: close\r\n\r\n"
            )
            .as_bytes(),
        )
        .unwrap();
    let mut diterima = String::new();
    let mut buf = [0u8; 4096];
    while !diterima.contains("event: panel") {
        let n = stream.read(&mut buf).unwrap();
        assert!(n > 0, "aliran SSE tertutup dini: {diterima:.300}");
        diterima.push_str(&String::from_utf8_lossy(&buf[..n]));
    }
    assert!(
        mulai.elapsed() < Duration::from_secs(2),
        "event panel pertama lambat: {:?}",
        mulai.elapsed()
    );
    assert_eq!(
        panggilan.load(Ordering::SeqCst),
        0,
        "windows() dipanggil tanpa watcher"
    );
    drop(stream);
    let _ = std::fs::remove_dir_all(&dir);
}
