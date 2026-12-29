//! Regresi wiring v0.9.8: rute subsistem aktif lewat HTTP HUD
//! dengan token sesi yang sama seperti rute lain, token salah
//! ditolak 401, pencocokan workflow lokal jalan, dan tombol
//! Cek Pembaruan benar-benar ada di HTML HUD serta memanggil
//! `/perbarui/lepas`.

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
        "semar-wiring-v098-{}-{}",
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

fn post(port: u16, token: &str, path: &str, body: &str) -> String {
    minta(
        port,
        &format!(
            "POST {path} HTTP/1.1\r\nHost: 127.0.0.1:{port}\r\n\
             X-Semar-Token: {token}\r\nContent-Type: application/json\r\n\
             Content-Length: {}\r\nConnection: close\r\n\r\n{body}",
            body.len()
        ),
    )
}

#[test]
fn rute_wiring_v098_aktif_bertoken_dan_tombol_hud_ada() {
    let (port, token, _dir) = mulai_server();

    // Semua rute wiring menjawab 200 untuk pemegang token sesi.
    for (path, body, penanda) in [
        ("/v098/status", "{}", "\"konfirmasi\":false"),
        (
            "/workflow/cocok",
            "{\"perintah\":\"tolong rapikan folder downloads\"}",
            "\"cocok\":true",
        ),
        (
            "/autopilot/clipboard",
            "{\"teks\":\"https://contoh.id/artikel\"}",
            "\"disensor\":false",
        ),
        (
            "/overlay/status",
            "{\"status\":\"berpikir\"}",
            "\"status\":\"berpikir\"",
        ),
        ("/shadow/status", "{}", "\"shadow_aktif\":false"),
        ("/swarm/status", "{}", "maks_pekerja_paralel"),
        ("/termux/status", "{}", "\"terhubung\":false"),
        ("/perbarui/lepas", "{}", "versi_saat_ini"),
    ] {
        let respons = post(port, &token, path, body);
        assert!(
            respons.starts_with("HTTP/1.1 200"),
            "{path}: {:.300}",
            respons
        );
        assert!(respons.contains(penanda), "{path}: {:.400}", respons);
    }

    // Desktop bayangan belum dibuka: /shadow/jendela jujur 400.
    let respons = post(port, &token, "/shadow/jendela", "{}");
    assert!(respons.starts_with("HTTP/1.1 400"), "{:.300}", respons);
    assert!(respons.contains("/shadow/buka"), "{:.300}", respons);

    // Rahasia clipboard tidak dikembalikan ke HUD.
    let respons = post(
        port,
        &token,
        "/autopilot/clipboard",
        "{\"teks\":\"sk-secret-key-1234567890\"}",
    );
    assert!(respons.contains("\"disensor\":true"), "{:.300}", respons);
    assert!(!respons.contains("sk-secret"), "{:.300}", respons);

    // Token salah: 401, sama seperti rute POST lain.
    for path in ["/v098/status", "/perbarui/lepas", "/workflow/cocok"] {
        let respons = post(port, "token-salah", path, "{}");
        assert!(
            respons.starts_with("HTTP/1.1 401"),
            "{path} token salah harus 401: {:.300}",
            respons
        );
    }

    // Tombol Cek Pembaruan + pemanggilan rutenya ada di HTML HUD.
    let hud = minta(
        port,
        &format!("GET / HTTP/1.1\r\nHost: 127.0.0.1:{port}\r\nConnection: close\r\n\r\n"),
    );
    assert!(hud.starts_with("HTTP/1.1 200"), "{:.300}", hud);
    assert!(
        hud.contains("id=\"cek-pembaruan\""),
        "tombol Cek Pembaruan hilang"
    );
    assert!(hud.contains("Cek Pembaruan"), "label tombol hilang");
    assert!(
        hud.contains("post('/perbarui/lepas'"),
        "tombol harus memanggil /perbarui/lepas bertoken"
    );
    assert!(
        hud.contains("post('/v098/status'"),
        "tombol status subsistem harus memanggil /v098/status"
    );
}
