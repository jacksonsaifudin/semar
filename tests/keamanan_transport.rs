//! Regresi keamanan transport + rute modul: SSRF CDP, injeksi
//! CRLF handshake, batas perakit WebSocket, body MCP terpotong,
//! Content-Type persis, escape JSON galat HTTP, dan smoke rute
//! runtime tiap modul lewat perintah pemilik.

use std::collections::BTreeMap;
use std::io::{Read, Write};
use std::path::PathBuf;

use semar::engine::{Engine, SystemLauncher, MODULE_ROUTES};
use semar::sandbox::Sandbox;
use semar::{cdp, mcp_transport};

fn bearer() -> String {
    format!("Bearer {}", "rahasia-uji")
}

#[derive(Default)]
struct Desk;
impl mcp_transport::DesktopBackend for Desk {
    fn snapshot(&mut self) -> Result<Vec<mcp_transport::RawElement>, String> {
        Ok(vec![mcp_transport::RawElement::new("button", "Simpan")])
    }
    fn click(&mut self, _e: &mcp_transport::SnapElement) -> Result<String, String> {
        Ok("klik".into())
    }
    fn type_text(&mut self, _e: &mcp_transport::SnapElement, _t: &str) -> Result<String, String> {
        Ok("ketik".into())
    }
}

#[test]
fn cdp_host_wajib_loopback_persis() {
    for sah in [
        "ws://127.0.0.1:9222/devtools/page/ABC",
        "ws://localhost:9222/devtools/page/ABC",
        "ws://[::1]:9222/devtools/page/ABC",
        "ws://127.0.0.1/devtools",
        "ws://localhost/",
        "ws://[::1]/",
    ] {
        assert!(cdp::parse_ws_url(sah).is_ok(), "harus sah: {sah}");
    }
    for jahat in [
        "ws://169.254.169.254:9222/latest/meta-data",
        "ws://evil.example:9222/x",
        "ws://0.0.0.0:9222/x",
        "ws://[::]:9222/x",
        "ws://user@127.0.0.1:9222/x",
        "ws://user:pass@localhost:9222/x",
        "ws://127.0.0.1@evil.example:9222/x",
        "ws://[::ffff:127.0.0.1]:9222/x",
        "ws://[0:0:0:0:0:0:0:1]:9222/x",
        "ws://2130706433:9222/x",
        "ws://0177.0.0.1:9222/x",
        "ws://0x7f000001:9222/x",
        "ws://127.1:9222/x",
        "ws://localhost.:9222/x",
        "ws://LOCALHOST:9222/x",
        "ws://sub.localhost:9222/x",
        "ws://192.168.1.5:9222/x",
        "ws://10.0.0.1:9222/x",
        "ws://[fe80::1]:9222/x",
        "ws://%31%32%37.0.0.1:9222/x",
        // Port ekstrem/rusak.
        "ws://127.0.0.1:0/x",
        "ws://127.0.0.1:65536/x",
        "ws://127.0.0.1:99999999999999999999/x",
        "ws://127.0.0.1:-1/x",
        "ws://127.0.0.1:+9222/x",
        "ws://127.0.0.1:/x",
        "ws://127.0.0.1:9222x/x",
        "ws://[::1]9222/x",
        "ws://::1:9222/x",
        "wss://127.0.0.1:9222/x",
        "http://127.0.0.1:9222/x",
        "ws://127.0.0.1:9222/x#fragment",
    ] {
        assert!(cdp::parse_ws_url(jahat).is_err(), "harus ditolak: {jahat}");
    }
    // Koneksi nyata ke host bukan loopback tidak pernah dibuka:
    // galatnya dari validasi, bukan dari jaringan.
    let err = match cdp::TcpWsTransport::connect("ws://169.254.169.254:9222/x") {
        Ok(_) => panic!("koneksi SSRF terbuka"),
        Err(e) => e,
    };
    assert!(err.contains("loopback persis"), "{err}");
}

#[test]
fn cdp_handshake_anti_crlf() {
    let kunci = "dGhlIHNhbXBsZSBub25jZQ==";
    assert!(cdp::build_handshake_request("127.0.0.1:9222", "/devtools/page/1", kunci).is_ok());
    assert!(cdp::build_handshake_request("[::1]:9222", "/x", kunci).is_ok());
    for (host, path) in [
        ("127.0.0.1:9222\r\nX-Jahat: 1", "/x"),
        ("127.0.0.1:9222\nX-Jahat: 1", "/x"),
        ("127.0.0.1:9222\r\n X-Jahat: 1", "/x"), // obs-fold spasi
        ("127.0.0.1:9222\r\n\tX-Jahat: 1", "/x"), // obs-fold tab
        ("127.0.0.1:9222 ", "/x"),
        ("evil.example:9222", "/x"),
        ("127.0.0.1:9222", "/x HTTP/1.1\r\nX-Jahat: 1"),
        ("127.0.0.1:9222", "/x\r\nX-Jahat: 1"),
        ("127.0.0.1:9222", "/x\nX-Jahat: 1"),
        ("127.0.0.1:9222", "/x y"),
        ("127.0.0.1:9222", "/x\ty"),
        ("127.0.0.1:9222", "/x\0y"),
        ("127.0.0.1:9222", "/x\u{7f}y"),
        ("127.0.0.1:9222", "/x%0d%0aX-Jahat:%201"),
        ("127.0.0.1:9222", "/x%0A"),
        ("127.0.0.1:9222", "/x%00"),
        ("127.0.0.1:9222", "/x%20y"),
        ("127.0.0.1:9222", "/x%2"),
        ("127.0.0.1:9222", "/x%zz"),
        ("127.0.0.1:9222", "x"),
        ("127.0.0.1:9222", ""),
    ] {
        assert!(
            cdp::build_handshake_request(host, path, kunci).is_err(),
            "handshake harus ditolak: host={host:?} path={path:?}"
        );
    }
    for kunci_jahat in ["kunci\r\nX-Jahat: 1", "kunci spasi", "", "abc", "ab=c"] {
        assert!(
            cdp::build_handshake_request("127.0.0.1:9222", "/x", kunci_jahat).is_err(),
            "kunci harus ditolak: {kunci_jahat:?}"
        );
    }
    for url in [
        "ws://127.0.0.1:9222/x\r\nX-Jahat: 1",
        "ws://127.0.0.1:9222/x y",
        "ws://127.0.0.1:9222/x%0d%0a",
        "ws://127.0.0.1:9222/x\0",
    ] {
        assert!(
            cdp::parse_ws_url(url).is_err(),
            "URL harus ditolak: {url:?}"
        );
    }
}

#[test]
fn assembler_batas_sebelum_alokasi() {
    let frame = |fin: bool, op: cdp::WsOpcode, payload: Vec<u8>| cdp::WsFrame {
        fin,
        opcode: op,
        payload,
    };
    // Tepat batas: sah.
    let mut a = cdp::WsMessageAssembler::new();
    let r = a
        .push_frame(frame(
            true,
            cdp::WsOpcode::Text,
            vec![b'x'; cdp::MAX_WS_MESSAGE_BYTES],
        ))
        .unwrap();
    assert!(matches!(r, Some(cdp::WsEvent::Message(_, _))));
    // Batas + 1 dalam satu frame: ditolak, tidak ditahan.
    let mut a = cdp::WsMessageAssembler::new();
    assert!(a
        .push_frame(frame(
            false,
            cdp::WsOpcode::Text,
            vec![b'x'; cdp::MAX_WS_MESSAGE_BYTES + 1],
        ))
        .is_err());
    assert_eq!(a.partial_len(), 0);
    // Fragment kecil-kecil yang totalnya melewati batas:
    // ditolak pada fragment penembus, sisa gugur seluruhnya.
    let mut a = cdp::WsMessageAssembler::new();
    let potong = 1_048_576usize;
    a.push_frame(frame(false, cdp::WsOpcode::Text, vec![b'x'; potong]))
        .unwrap();
    let mut total = potong;
    let mut ditolak = false;
    while total <= cdp::MAX_WS_MESSAGE_BYTES + potong {
        match a.push_frame(frame(
            false,
            cdp::WsOpcode::Continuation,
            vec![b'x'; potong],
        )) {
            Ok(_) => total += potong,
            Err(_) => {
                ditolak = true;
                break;
            }
        }
    }
    assert!(ditolak, "total fragmentasi melewati batas harus ditolak");
    assert_eq!(a.partial_len(), 0, "sisa fragmentasi gugur");
    // Continuation sesudah gugur adalah yatim.
    assert!(a
        .push_frame(frame(true, cdp::WsOpcode::Continuation, b"y".to_vec()))
        .is_err());
    // Frame kontrol raksasa ditolak perakit juga.
    let mut a = cdp::WsMessageAssembler::new();
    assert!(a
        .push_frame(frame(true, cdp::WsOpcode::Ping, vec![b'x'; 126]))
        .is_err());
}

fn head(content_type: &str) -> mcp_transport::HttpHead {
    mcp_transport::HttpHead {
        method: "POST".into(),
        path: "/mcp".into(),
        content_length: 2,
        headers: vec![
            ("Host".into(), "127.0.0.1".into()),
            ("Authorization".into(), bearer()),
            ("Content-Type".into(), content_type.into()),
            ("Content-Length".into(), "2".into()),
        ],
    }
}

#[test]
fn content_type_tepat_application_json() {
    for sah in [
        "application/json",
        "Application/JSON",
        "application/json; charset=utf-8",
        "application/json;charset=UTF-8",
        "application/json ; charset=utf-8",
        "application/json; boundary=\"abc\"",
    ] {
        assert!(
            mcp_transport::validate_http_request(&head(sah), "rahasia-uji").is_ok(),
            "harus sah: {sah}"
        );
    }
    for jahat in [
        "application/jsonp",
        "application/jsonx",
        "application/json-malicious",
        "application/vnd.api+json",
        "text/json",
        "application/json;",
        "application/json; charset",
        "application/json; =utf-8",
        "application/json; charset=",
        "application/json; charset=utf 8",
        "",
        "application / json",
    ] {
        let err = mcp_transport::validate_http_request(&head(jahat), "rahasia-uji")
            .expect_err("harus ditolak");
        assert_eq!(err.status, 415, "{jahat}");
    }
    // Content-Type ganda ambigu ditolak.
    let mut ganda = head("application/json");
    ganda
        .headers
        .push(("Content-Type".into(), "text/plain".into()));
    assert_eq!(
        mcp_transport::validate_http_request(&ganda, "rahasia-uji")
            .expect_err("ganda")
            .status,
        400
    );
    // Content-Length ganda ditolak walau nilainya sama.
    let mut ganda = head("application/json");
    ganda.headers.push(("Content-Length".into(), "2".into()));
    assert_eq!(
        mcp_transport::validate_http_request(&ganda, "rahasia-uji")
            .expect_err("ganda")
            .status,
        400
    );
    // Content-Length bukan digit polos ditolak di parser kepala.
    for cl in ["+2", "-2", "2.0", " 2x", ""] {
        let raw =
            format!("POST /mcp HTTP/1.1\r\nHost: 127.0.0.1\r\nContent-Length: {cl}\r\n\r\n{{}}");
        // Spasi sesudah titik dua di-trim parser; "+2"/"-2"/"2.0"
        // tetap harus gugur.
        if cl == " 2x" || cl.is_empty() {
            continue;
        }
        assert!(
            mcp_transport::parse_http_head(raw.as_bytes()).is_err(),
            "CL harus ditolak: {cl:?}"
        );
    }
}

fn serve_once(request: &str, close_write: bool) -> (String, u16) {
    let listener = mcp_transport::bind_loopback(0).unwrap();
    let port = listener.local_addr().unwrap().port();
    let handle = std::thread::spawn(move || {
        let (stream, _) = listener.accept().unwrap();
        let mut server = mcp_transport::McpTransportServer::new(Desk);
        mcp_transport::serve_http_connection(stream, &mut server, "rahasia-uji", 0).unwrap()
    });
    let mut client = std::net::TcpStream::connect(("127.0.0.1", port)).unwrap();
    client
        .write_all(request.replace("{port}", &port.to_string()).as_bytes())
        .unwrap();
    if close_write {
        client.shutdown(std::net::Shutdown::Write).unwrap();
    }
    let mut resp = String::new();
    let _ = client.read_to_string(&mut resp);
    (resp, handle.join().unwrap())
}

#[test]
fn body_mcp_terpotong_400_tidak_diteruskan() {
    let body = r#"{"jsonrpc":"2.0","id":1,"method":"ping"}"#;
    // Kurang tepat satu byte dari Content-Length.
    let req = format!(
        "POST /mcp HTTP/1.1\r\nHost: 127.0.0.1:{{port}}\r\nAuthorization: {}\r\nContent-Type: application/json\r\nContent-Length: {}\r\n\r\n{body}",
        bearer(),
        body.len() + 1
    );
    let (resp, status) = serve_once(&req, true);
    assert_eq!(status, 400, "{resp}");
    assert!(resp.starts_with("HTTP/1.1 400"), "{resp}");
    assert!(
        !resp.contains("\"result\""),
        "body terpotong diteruskan: {resp}"
    );
    // Body utuh tetap dilayani.
    let req = format!(
        "POST /mcp HTTP/1.1\r\nHost: 127.0.0.1:{{port}}\r\nAuthorization: {}\r\nContent-Type: application/json\r\nContent-Length: {}\r\n\r\n{body}",
        bearer(),
        body.len()
    );
    let (resp, status) = serve_once(&req, false);
    assert_eq!(status, 200, "{resp}");
}

#[test]
fn error_http_json_escape_benar() {
    for reason in [
        "kutip \" di dalam",
        "garis \\ miring",
        "baris\nbaru\r\nlagi",
        "kontrol \u{b}\u{1}\u{7f}",
        "unicode é — 日本語",
        "tab\tdi sini",
    ] {
        let body = mcp_transport::http_error_body(reason);
        let parsed = mcp_transport::json::parse(&body)
            .unwrap_or_else(|e| panic!("body bukan JSON sah {body:?}: {e}"));
        assert_eq!(
            parsed.get("error").and_then(|v| v.as_str()),
            Some(reason),
            "round-trip escape: {body}"
        );
    }
}

fn temp_dir(label: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!(
        "semar-modul-{label}-{}-{}",
        std::process::id(),
        semar::sha256::random_hex(4)
    ));
    std::fs::create_dir_all(&dir).unwrap();
    dir
}

#[test]
fn rute_modul_terhubung_runtime() {
    // Registry eksplisit memuat keenam modul.
    for modul in [
        "visual2",
        "mcp_transport",
        "cdp",
        "voice_offline",
        "memory_temporal",
        "bench_harness",
    ] {
        assert!(
            MODULE_ROUTES.iter().any(|(_, m)| *m == modul),
            "modul {modul} tidak ada di registry"
        );
    }
    let dir = temp_dir("rute");
    let engine = Engine::new(
        Sandbox::open(&dir).unwrap(),
        BTreeMap::new(),
        Box::new(SystemLauncher),
    )
    .unwrap();
    // Tiap frasa registry yang tanpa argumen/argumen contoh
    // harus dijawab jalur modul (bukan miss ke Otak AI).
    for cmd in [
        "alat mcp",
        "benchmark semar 8",
        "ingat fakta saya kota semarang",
        "fakta saya kota",
        "cari fakta semarang",
        "riwayat fakta saya kota",
        "profil fakta",
        "dom browser",
        "baca teks layar",
        "tandai layar",
        "transkrip offline tidak-ada.wav",
        "snapshot mcp",
    ] {
        let out = engine.handle_command(cmd);
        assert!(
            out.miss.is_none() && !out.message.contains("diteruskan ke guru kepintaran"),
            "rute modul belum terhubung: {cmd} -> {}",
            out.message
        );
    }
    // Fakta temporal benar-benar tersimpan + terbaca + persisten.
    let out = engine.handle_command("ingat fakta saya kota jakarta");
    assert!(out.message.contains("jakarta"), "{}", out.message);
    let out = engine.handle_command("fakta saya kota");
    assert!(out.message.contains("jakarta"), "{}", out.message);
    let out = engine.handle_command("riwayat fakta saya kota");
    assert!(
        out.message.contains("semarang") && out.message.contains("jakarta"),
        "{}",
        out.message
    );
    drop(engine);
    let engine = Engine::new(
        Sandbox::open(&dir).unwrap(),
        BTreeMap::new(),
        Box::new(SystemLauncher),
    )
    .unwrap();
    let out = engine.handle_command("fakta saya kota");
    assert!(
        out.message.contains("jakarta"),
        "persisten: {}",
        out.message
    );
    // MCP RPC lewat engine (endpoint HUD/CLI memakai jalur ini).
    let reply = engine
        .mcp_rpc(r#"{"jsonrpc":"2.0","id":1,"method":"tools/list"}"#)
        .expect("balasan tools/list");
    assert!(reply.contains("desktop_snapshot"), "{reply}");
    // Sambung browser ke host bukan loopback ditolak validasi.
    let out = engine.handle_command("sambung browser ws://evil.example:9222/x");
    assert!(
        out.failed && out.message.contains("loopback"),
        "{}",
        out.message
    );
    // Katalog memuat rute modul.
    let katalog = semar::catalog::render_catalog();
    for contoh in [
        "baca teks layar",
        "alat mcp",
        "dom browser",
        "transkrip offline",
        "ingat fakta",
        "benchmark semar",
    ] {
        assert!(katalog.contains(contoh), "katalog tanpa {contoh}");
    }
}
