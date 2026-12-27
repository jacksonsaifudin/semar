//! Regresi pemeriksaan: parser JSON linear +
//! tolak tak-hingga/kontrol/kunci dobel, deadline total CDP +
//! batas event + verifikasi identitas DOM, lease acak +
//! perpanjangan wajib token lama, deadline HTTP + body
//! non-UTF8, elemen nonaktif, dan kunci instans cmd_mcp.

use semar::{cdp, mcp_transport};

use std::collections::VecDeque;
use std::io::{BufRead, BufReader, Read, Write};
use std::time::{Duration, Instant};

use cdp::json::Value as CdpValue;
use cdp::WsTransport as _;
use mcp_transport::json::Value;

// ----------------------------------------------------------------
// Butir 4: parser JSON kedua modul
// ----------------------------------------------------------------

fn cek_parser<F>(nama: &str, parse: F)
where
    F: Fn(&str) -> Result<usize, String>,
{
    // String besar ASCII + multibyte: lintasan linear selesai
    // wajar (parser kuadratik lama memvalidasi ulang sisa
    // buffer per karakter).
    let besar_ascii = format!("\"{}\"", "a".repeat(600_000));
    let started = Instant::now();
    assert_eq!(parse(&besar_ascii).unwrap(), 600_000, "{nama} ascii besar");
    assert!(
        started.elapsed() < Duration::from_secs(5),
        "{nama} string 600KB terlalu lambat: {:?}",
        started.elapsed()
    );
    let besar_multi = format!("\"{}\"", "é😀".repeat(100_000));
    let started = Instant::now();
    assert_eq!(parse(&besar_multi).unwrap(), 200_000, "{nama} multibyte");
    assert!(
        started.elapsed() < Duration::from_secs(5),
        "{nama} string multibyte terlalu lambat: {:?}",
        started.elapsed()
    );

    // Karakter kontrol mentah <0x20 di string ditolak; bentuk
    // escape-nya sah.
    for rusak in [
        "\"a\u{0}b\"",
        "\"a\u{1f}b\"",
        "\"a\nb\"",
        "\"a\tb\"",
        "\"a\rb\"",
    ] {
        assert!(parse(rusak).is_err(), "{nama} kontrol mentah harus ditolak");
    }
    assert!(parse(r#""a\u0001b""#).is_ok(), "{nama} escape kontrol sah");

    // Angka meluap jadi tak-hingga ditolak di mana pun.
    for rusak in ["1e500", "-1e500", "[1e999]", r#"{"a":1e500}"#] {
        assert!(parse(rusak).is_err(), "{nama} {rusak} harus ditolak");
    }
    assert!(parse("1e308").is_ok(), "{nama} 1e308 berhingga sah");
    assert!(parse("1e-500").is_ok(), "{nama} underflow ke nol sah");

    // Kunci objek dobel ditolak, termasuk lewat escape yang
    // terdekode sama dan di objek bersarang.
    for rusak in [
        r#"{"a":1,"a":2}"#,
        r#"{"a":1,"\u0061":2}"#,
        r#"{"x":{"b":1,"b":2}}"#,
    ] {
        assert!(
            parse(rusak).is_err(),
            "{nama} kunci dobel harus ditolak: {rusak}"
        );
    }
    assert!(parse(r#"{"a":1,"b":2}"#).is_ok(), "{nama} kunci beda sah");
}

#[test]
fn parser_json_cdp_linear_dan_ketat() {
    cek_parser("cdp", |text| {
        cdp::json::parse(text).map(|v| match v {
            CdpValue::Str(s) => s.chars().count(),
            _ => 0,
        })
    });
}

#[test]
fn parser_json_mcp_linear_dan_ketat() {
    cek_parser("mcp", |text| {
        mcp_transport::json::parse(text).map(|v| match v {
            Value::Str(s) => s.chars().count(),
            _ => 0,
        })
    });
}

// ----------------------------------------------------------------
// Butir 11a: deadline CDP, batas event, identitas DOM
// ----------------------------------------------------------------

struct BanjirEvent;
impl cdp::WsTransport for BanjirEvent {
    fn send_text(&mut self, _text: &str) -> Result<(), String> {
        Ok(())
    }
    fn recv_text(&mut self) -> Result<String, String> {
        std::thread::sleep(Duration::from_millis(2));
        Ok(r#"{"method":"Page.loadEventFired","params":{"n":1}}"#.into())
    }
}

#[test]
fn cdp_call_deadline_total_tidak_direset_event() {
    let mut client = cdp::CdpClient::new(BanjirEvent);
    let started = Instant::now();
    let err = client
        .call_with_deadline(
            "Page.navigate",
            CdpValue::obj(vec![]),
            Duration::from_millis(150),
        )
        .unwrap_err();
    assert!(err.contains("deadline"), "{err}");
    assert!(
        started.elapsed() < Duration::from_secs(3),
        "banjir event menahan call melewati deadline: {:?}",
        started.elapsed()
    );
    assert!(client.events.len() <= cdp::MAX_CDP_EVENTS);
}

struct Antrean(VecDeque<String>);
impl cdp::WsTransport for Antrean {
    fn send_text(&mut self, _text: &str) -> Result<(), String> {
        Ok(())
    }
    fn recv_text(&mut self) -> Result<String, String> {
        self.0
            .pop_front()
            .ok_or_else(|| "antrean kosong".to_string())
    }
}

#[test]
fn cdp_events_maks_256_buang_tertua() {
    let mut queue = VecDeque::new();
    for n in 0..300 {
        queue.push_back(format!(r#"{{"method":"Page.x","params":{{"n":{n}}}}}"#));
    }
    queue.push_back(r#"{"id":1,"result":{"ok":true}}"#.into());
    let mut client = cdp::CdpClient::new(Antrean(queue));
    let result = client.call("Page.enable", CdpValue::obj(vec![])).unwrap();
    assert_eq!(result.get("ok").and_then(CdpValue::as_bool), Some(true));
    assert_eq!(client.events.len(), 256);
    let n_of = |v: &CdpValue| {
        v.get("params")
            .and_then(|p| p.get("n"))
            .and_then(CdpValue::as_u64)
            .unwrap()
    };
    assert_eq!(n_of(&client.events[0]), 44, "44 event tertua dibuang");
    assert_eq!(n_of(client.events.last().unwrap()), 299);
}

/// Server WebSocket palsu: handshake sah lalu banjir ping.
fn spawn_banjir_ping() -> (u16, std::thread::JoinHandle<()>) {
    let listener = std::net::TcpListener::bind(("127.0.0.1", 0)).unwrap();
    let port = listener.local_addr().unwrap().port();
    let handle = std::thread::spawn(move || {
        let (mut stream, _) = listener.accept().unwrap();
        let mut buf = Vec::new();
        let mut chunk = [0u8; 1024];
        while !buf.windows(4).any(|w| w == b"\r\n\r\n") {
            match stream.read(&mut chunk) {
                Ok(0) | Err(_) => return,
                Ok(n) => buf.extend_from_slice(&chunk[..n]),
            }
        }
        let request = String::from_utf8_lossy(&buf).into_owned();
        let key = request
            .lines()
            .find_map(|l| l.strip_prefix("Sec-WebSocket-Key: "))
            .unwrap_or("")
            .trim()
            .to_string();
        let accept = cdp::websocket_accept(&key);
        let _ = write!(
            stream,
            "HTTP/1.1 101 Switching Protocols\r\nUpgrade: websocket\r\nConnection: Upgrade\r\nSec-WebSocket-Accept: {accept}\r\n\r\n"
        );
        // Frame ping server (tanpa mask) tiap 50 ms selama 2 dtk.
        for _ in 0..40 {
            if stream.write_all(&[0x89, 0x01, b'x']).is_err() {
                return;
            }
            std::thread::sleep(Duration::from_millis(50));
        }
    });
    (port, handle)
}

#[test]
fn cdp_recv_text_deadline_total_tidak_direset_ping() {
    let (port, server) = spawn_banjir_ping();
    let mut transport =
        cdp::TcpWsTransport::connect(&format!("ws://127.0.0.1:{port}/devtools/page/uji")).unwrap();
    transport.set_recv_deadline(Some(Instant::now() + Duration::from_millis(300)));
    let started = Instant::now();
    let err = transport.recv_text().unwrap_err();
    assert!(err.contains("deadline"), "{err}");
    assert!(
        started.elapsed() < Duration::from_millis(1500),
        "ping mereset deadline recv_text: {:?}",
        started.elapsed()
    );
    drop(transport);
    let _ = server.join();
}

/// Halaman simulasi satu elemen; identitas hidup bisa diganti
/// sesudah snapshot untuk membuktikan verifikasi bekerja.
struct Halaman {
    live_tag: String,
    live_name: String,
    live_text: String,
    queue: VecDeque<String>,
    mouse_clicks: usize,
    inserted: Vec<String>,
    sent: usize,
}

impl Halaman {
    fn new() -> Self {
        Self {
            live_tag: "button".into(),
            live_name: "Kirim".into(),
            live_text: "Kirim".into(),
            queue: VecDeque::new(),
            mouse_clicks: 0,
            inserted: Vec::new(),
            sent: 0,
        }
    }
    fn dom_json() -> String {
        CdpValue::obj(vec![
            ("url", CdpValue::Str("https://contoh.id/".into())),
            ("title", CdpValue::Str("Uji".into())),
            (
                "elements",
                CdpValue::Arr(vec![CdpValue::obj(vec![
                    ("index", CdpValue::Num(1.0)),
                    ("tag", CdpValue::Str("button".into())),
                    ("role", CdpValue::Str(String::new())),
                    ("name", CdpValue::Str("Kirim".into())),
                    ("text", CdpValue::Str("Kirim".into())),
                    ("href", CdpValue::Str(String::new())),
                    ("input_type", CdpValue::Str("submit".into())),
                    ("placeholder", CdpValue::Str(String::new())),
                    ("x", CdpValue::Num(10.0)),
                    ("y", CdpValue::Num(10.0)),
                    ("w", CdpValue::Num(100.0)),
                    ("h", CdpValue::Num(32.0)),
                ])]),
            ),
        ])
        .to_string_compact()
    }
    fn info_json(&self) -> String {
        CdpValue::obj(vec![
            ("found", CdpValue::Bool(true)),
            ("tag", CdpValue::Str(self.live_tag.clone())),
            ("name", CdpValue::Str(self.live_name.clone())),
            ("text", CdpValue::Str(self.live_text.clone())),
            ("href", CdpValue::Str(String::new())),
            ("input_type", CdpValue::Str("submit".into())),
            ("placeholder", CdpValue::Str(String::new())),
            ("x", CdpValue::Num(60.0)),
            ("y", CdpValue::Num(26.0)),
            ("w", CdpValue::Num(100.0)),
            ("h", CdpValue::Num(32.0)),
        ])
        .to_string_compact()
    }
}

impl cdp::WsTransport for Halaman {
    fn send_text(&mut self, text: &str) -> Result<(), String> {
        self.sent += 1;
        let msg = cdp::json::parse(text)?;
        let id = msg.get("id").and_then(CdpValue::as_u64).unwrap_or(0);
        let method = msg.get("method").and_then(CdpValue::as_str).unwrap_or("");
        let params = msg.get("params").cloned().unwrap_or(CdpValue::Null);
        let result = match method {
            "Runtime.evaluate" => {
                let expr = params
                    .get("expression")
                    .and_then(CdpValue::as_str)
                    .unwrap_or("");
                let value = if expr.contains("querySelectorAll") {
                    CdpValue::Str(Self::dom_json())
                } else if expr.contains("el.focus()") || expr.contains(".click()") {
                    CdpValue::Bool(true)
                } else if expr.contains("getBoundingClientRect") {
                    CdpValue::Str(self.info_json())
                } else {
                    CdpValue::Null
                };
                CdpValue::obj(vec![(
                    "result",
                    CdpValue::obj(vec![
                        ("type", CdpValue::Str("string".into())),
                        ("value", value),
                    ]),
                )])
            }
            "Input.dispatchMouseEvent" => {
                if params.get("type").and_then(CdpValue::as_str) == Some("mousePressed") {
                    self.mouse_clicks += 1;
                }
                CdpValue::obj(vec![])
            }
            "Input.insertText" => {
                self.inserted.push(
                    params
                        .get("text")
                        .and_then(CdpValue::as_str)
                        .unwrap_or("")
                        .to_string(),
                );
                CdpValue::obj(vec![])
            }
            _ => CdpValue::obj(vec![]),
        };
        self.queue.push_back(
            CdpValue::obj(vec![("id", CdpValue::Num(id as f64)), ("result", result)])
                .to_string_compact(),
        );
        Ok(())
    }
    fn recv_text(&mut self) -> Result<String, String> {
        self.queue
            .pop_front()
            .ok_or_else(|| "antrean kosong".to_string())
    }
}

#[test]
fn cdp_klik_ketik_verifikasi_tag_dan_label_snapshot() {
    // Identitas sama: klik + ketik jalan.
    let mut sesi = cdp::BrowserSession::new(Halaman::new());
    sesi.snapshot_dom().unwrap();
    sesi.click_index(1).unwrap();
    assert_eq!(sesi.client.transport.mouse_clicks, 1);
    sesi.type_index(1, "halo", false).unwrap();
    assert_eq!(sesi.client.transport.inserted, vec!["halo".to_string()]);

    // Label berubah (indeks ditempati tombol lain): klik ditolak.
    let mut sesi = cdp::BrowserSession::new(Halaman::new());
    sesi.snapshot_dom().unwrap();
    sesi.client.transport.live_name = "Hapus".into();
    sesi.client.transport.live_text = "Hapus".into();
    let err = sesi.click_index(1).unwrap_err();
    assert!(err.contains("tidak ada klik"), "{err}");
    assert_eq!(sesi.client.transport.mouse_clicks, 0);
    assert_eq!(sesi.stale_rejected, 1);

    // Tag berubah: ketik ditolak sebelum teks terkirim.
    let mut sesi = cdp::BrowserSession::new(Halaman::new());
    sesi.snapshot_dom().unwrap();
    sesi.client.transport.live_tag = "a".into();
    let err = sesi.type_index(1, "halo", false).unwrap_err();
    assert!(err.contains("tidak ada teks"), "{err}");
    assert!(sesi.client.transport.inserted.is_empty());

    // Tanpa snapshot: tidak ada identitas, nol pesan terkirim.
    let mut sesi = cdp::BrowserSession::new(Halaman::new());
    let err = sesi.click_index(1).unwrap_err();
    assert!(err.contains("snapshot"), "{err}");
    assert_eq!(sesi.client.transport.sent, 0);
}

// ----------------------------------------------------------------
// Butir 11b: lease, elemen nonaktif, HTTP
// ----------------------------------------------------------------

#[derive(Default)]
struct Desktop {
    elements: Vec<mcp_transport::RawElement>,
    clicked: Vec<String>,
    typed: Vec<String>,
}

impl mcp_transport::DesktopBackend for Desktop {
    fn snapshot(&mut self) -> Result<Vec<mcp_transport::RawElement>, String> {
        Ok(self.elements.clone())
    }
    fn click(&mut self, el: &mcp_transport::SnapElement) -> Result<String, String> {
        self.clicked.push(el.raw.name.clone());
        Ok("terklik".into())
    }
    fn type_text(
        &mut self,
        _el: &mcp_transport::SnapElement,
        text: &str,
    ) -> Result<String, String> {
        self.typed.push(text.to_string());
        Ok("terketik".into())
    }
}

#[test]
fn lease_token_acak_dan_perpanjangan_wajib_token_lama() {
    let mut lease = mcp_transport::DesktopLease::new();
    let token = lease.acquire("pemegang-rahasia", 0, 30_000, None).unwrap();
    // Acak 53-bit eksak f64, bukan counter kecil tertebak.
    assert!(
        ((1u64 << 52)..(1u64 << 53)).contains(&token),
        "token {token}"
    );
    assert_eq!(token as f64 as u64, token, "token eksak di f64/JSON");

    // Nama holder sama tanpa token TIDAK mengembalikan token lama,
    // dan galat tidak membocorkan holder maupun token.
    let err = lease
        .acquire("pemegang-rahasia", 1_000, 30_000, None)
        .unwrap_err();
    assert!(
        !err.contains("pemegang-rahasia"),
        "galat bocor holder: {err}"
    );
    assert!(
        !err.contains(&token.to_string()),
        "galat bocor token: {err}"
    );
    // Klien lain + token salah juga ditolak tanpa bocor.
    let err = lease
        .acquire("penyusup", 1_000, 30_000, Some(token ^ 1))
        .unwrap_err();
    assert!(!err.contains("pemegang-rahasia"), "{err}");
    // Perpanjangan sah: holder sama + token lama benar.
    let renewed = lease
        .acquire("pemegang-rahasia", 1_000, 30_000, Some(token))
        .unwrap();
    assert_eq!(renewed, token);
    assert_eq!(lease.expires_ms(), 31_000);

    // Sesudah kedaluwarsa token baru acak segar, beda dari lama.
    let token2 = lease.acquire("penyusup", 31_000, 30_000, None).unwrap();
    assert_ne!(token2, token);
    assert!(((1u64 << 52)..(1u64 << 53)).contains(&token2));

    let a = mcp_transport::random_lease_token().unwrap();
    let b = mcp_transport::random_lease_token().unwrap();
    assert_ne!(a, b, "token acak berurutan tidak boleh sama");
}

#[test]
fn lease_lewat_tool_tidak_mengembalikan_token_ke_penebak_nama() {
    let mut server = mcp_transport::McpTransportServer::new(Desktop::default());
    let acquire = |server: &mut mcp_transport::McpTransportServer<Desktop>, extra: &str| {
        let line = format!(
            r#"{{"jsonrpc":"2.0","id":1,"method":"tools/call","params":{{"name":"desktop_lease","arguments":{{"action":"acquire","holder":"pemegang-rahasia","ttl_ms":30000{extra}}}}}}}"#
        );
        let reply = server.handle_line(&line, 0).unwrap();
        mcp_transport::json::parse(&reply).unwrap()
    };
    let resp = acquire(&mut server, "");
    let token = resp
        .get("result")
        .and_then(|r| r.get("structuredContent"))
        .and_then(|s| s.get("lease_token"))
        .and_then(Value::as_u64)
        .expect("token pertama ada");
    // Penebak nama yang sama tanpa token: galat, tanpa token/holder.
    let resp = acquire(&mut server, "");
    let result = resp.get("result").unwrap();
    assert_eq!(result.get("isError").and_then(Value::as_bool), Some(true));
    let text = result
        .get("content")
        .and_then(|c| match c {
            Value::Arr(items) => items
                .first()
                .and_then(|i| i.get("text"))
                .and_then(Value::as_str),
            _ => None,
        })
        .unwrap_or("")
        .to_string();
    assert!(!text.contains("pemegang-rahasia"), "{text}");
    assert!(!text.contains(&token.to_string()), "{text}");
    // Perpanjangan dengan token lama lewat tool: sah, token sama.
    let resp = acquire(&mut server, &format!(r#","lease_token":{token}"#));
    let renewed = resp
        .get("result")
        .and_then(|r| r.get("structuredContent"))
        .and_then(|s| s.get("lease_token"))
        .and_then(Value::as_u64)
        .expect("perpanjangan sah");
    assert_eq!(renewed, token);
}

fn server_dengan_tombol(enabled: bool) -> mcp_transport::McpTransportServer<Desktop> {
    let mut el = mcp_transport::RawElement::new("button", "Simpan").with_bounds(10, 10, 80, 32);
    el.enabled = enabled;
    mcp_transport::McpTransportServer::new(Desktop {
        elements: vec![el],
        ..Default::default()
    })
}

fn rpc(server: &mut mcp_transport::McpTransportServer<Desktop>, line: &str, now: u64) -> Value {
    let reply = server.handle_line(line, now).expect("ada balasan");
    mcp_transport::json::parse(&reply).unwrap()
}

fn tool_error_text(resp: &Value) -> (bool, String) {
    let result = resp.get("result").expect("result");
    let is_error = result
        .get("isError")
        .and_then(Value::as_bool)
        .unwrap_or(false);
    let text = result
        .get("content")
        .and_then(|c| match c {
            Value::Arr(items) => items
                .first()
                .and_then(|i| i.get("text"))
                .and_then(Value::as_str),
            _ => None,
        })
        .unwrap_or("")
        .to_string();
    (is_error, text)
}

#[test]
fn resolve_fresh_menolak_elemen_nonaktif() {
    // Nonaktif sejak snapshot.
    let mut server = server_dengan_tombol(false);
    rpc(
        &mut server,
        r#"{"jsonrpc":"2.0","id":1,"method":"tools/call","params":{"name":"desktop_snapshot","arguments":{}}}"#,
        0,
    );
    let resp = rpc(
        &mut server,
        r#"{"jsonrpc":"2.0","id":2,"method":"tools/call","params":{"name":"desktop_lease","arguments":{"action":"acquire","holder":"uji","ttl_ms":30000}}}"#,
        0,
    );
    let token = resp
        .get("result")
        .and_then(|r| r.get("structuredContent"))
        .and_then(|s| s.get("lease_token"))
        .and_then(Value::as_u64)
        .unwrap();
    let resp = rpc(
        &mut server,
        &format!(
            r#"{{"jsonrpc":"2.0","id":3,"method":"tools/call","params":{{"name":"desktop_click","arguments":{{"ref":1,"lease_token":{token}}}}}}}"#
        ),
        0,
    );
    let (is_error, text) = tool_error_text(&resp);
    assert!(is_error && text.contains("nonaktif"), "{text}");
    assert!(server.backend.clicked.is_empty(), "klik nonaktif terkirim");

    // Aktif saat snapshot, mati sebelum aksi: keadaan segar menang.
    let mut server = server_dengan_tombol(true);
    rpc(
        &mut server,
        r#"{"jsonrpc":"2.0","id":1,"method":"tools/call","params":{"name":"desktop_snapshot","arguments":{}}}"#,
        0,
    );
    server.backend.elements[0].enabled = false;
    let resp = rpc(
        &mut server,
        r#"{"jsonrpc":"2.0","id":2,"method":"tools/call","params":{"name":"desktop_type","arguments":{"ref":1,"text":"halo"}}}"#,
        0,
    );
    // Tanpa lease memang ditolak lease dulu; jalur pemilik
    // membuktikan gerbang nonaktifnya sendiri.
    assert!(tool_error_text(&resp).0);
    let args = mcp_transport::json::parse(r#"{"ref":1,"text":"halo"}"#).unwrap();
    let result = server.call_as_owner("desktop_type", &args, 0).unwrap();
    let (is_error, text) = tool_error_text(&Value::obj(vec![("result", result)]));
    assert!(is_error && text.contains("nonaktif"), "{text}");
    assert!(server.backend.typed.is_empty(), "ketik nonaktif terkirim");
}

fn http_roundtrip(
    budget: Duration,
    write_client: impl FnOnce(&mut std::net::TcpStream) + Send + 'static,
) -> (u16, String, Duration) {
    let listener = mcp_transport::bind_loopback(0).unwrap();
    let port = listener.local_addr().unwrap().port();
    let server_thread = std::thread::spawn(move || {
        let (stream, _) = listener.accept().unwrap();
        let mut server = mcp_transport::McpTransportServer::new(Desktop::default());
        let status = mcp_transport::serve_http_connection_with_deadline(
            stream,
            &mut server,
            "rahasia-uji",
            0,
            budget,
        )
        .unwrap();
        (status, server.actions_executed)
    });
    let started = Instant::now();
    let mut client = std::net::TcpStream::connect(("127.0.0.1", port)).unwrap();
    client
        .set_read_timeout(Some(Duration::from_secs(5)))
        .unwrap();
    write_client(&mut client);
    let mut resp = String::new();
    let _ = client.read_to_string(&mut resp);
    let (status, _actions) = server_thread.join().unwrap();
    (status, resp, started.elapsed())
}

#[test]
fn http_body_non_utf8_ditolak_400() {
    let (status, resp, _) = http_roundtrip(Duration::from_secs(5), |client| {
        let body: &[u8] = b"{\"jsonrpc\":\"2.0\",\"id\":1,\"method\":\"ping\",\"x\":\"\xff\xfe\"}";
        let head = format!(
            "POST /mcp HTTP/1.1\r\nHost: 127.0.0.1\r\nAuthorization: Bearer rahasia-uji\r\nContent-Type: application/json\r\nContent-Length: {}\r\n\r\n",
            body.len()
        );
        client.write_all(head.as_bytes()).unwrap();
        client.write_all(body).unwrap();
    });
    assert_eq!(status, 400, "{resp}");
    assert!(resp.starts_with("HTTP/1.1 400"), "{resp}");
    assert!(resp.contains("UTF-8"), "{resp}");
}

#[test]
fn http_deadline_total_tidak_direset_tetes_byte() {
    let (status, resp, elapsed) = http_roundtrip(Duration::from_millis(400), |client| {
        // Kepala tak pernah lengkap; tetes 1 byte tiap 80 ms
        // dari utas terpisah supaya pembacaan respons jalan.
        let mut drip = client.try_clone().unwrap();
        std::thread::spawn(move || {
            let _ = drip.write_all(b"POST /mcp HTTP/1.1\r\nHost: 127.0.0.");
            for _ in 0..30 {
                std::thread::sleep(Duration::from_millis(80));
                if drip.write_all(b"1").is_err() {
                    break;
                }
            }
        });
    });
    assert_eq!(status, 408, "{resp}");
    assert!(resp.starts_with("HTTP/1.1 408"), "{resp}");
    assert!(
        elapsed < Duration::from_secs(2),
        "tetes byte menahan koneksi melewati deadline total: {elapsed:?}"
    );
}

// ----------------------------------------------------------------
// Butir 11c: cmd_mcp kunci instans + urutan ACL/session-token
// ----------------------------------------------------------------

fn temp_dir(label: &str) -> std::path::PathBuf {
    let dir = std::env::temp_dir().join(format!(
        "semar-audit3c-{label}-{}-{}",
        std::process::id(),
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap()
            .as_nanos()
    ));
    std::fs::create_dir_all(&dir).unwrap();
    dir
}

#[test]
fn cmd_mcp_memegang_kunci_instans_sandbox() {
    let dir = temp_dir("mcp-lock");
    let mut first = std::process::Command::new(env!("CARGO_BIN_EXE_semar"))
        .args(["mcp", "--sandbox"])
        .arg(&dir)
        .stdin(std::process::Stdio::piped())
        .stdout(std::process::Stdio::piped())
        .stderr(std::process::Stdio::piped())
        .spawn()
        .unwrap();
    // Tunggu kunci instans benar-benar terpasang.
    let lock_dir = dir.join(".semar-instance.lock");
    let deadline = Instant::now() + Duration::from_secs(10);
    while !lock_dir.join("pid").is_file() {
        assert!(
            Instant::now() < deadline,
            "kunci instans mcp tidak terpasang"
        );
        std::thread::sleep(Duration::from_millis(25));
    }

    // Instans MCP kedua di sandbox sama ditolak.
    let second = std::process::Command::new(env!("CARGO_BIN_EXE_semar"))
        .args(["mcp", "--sandbox"])
        .arg(&dir)
        .stdin(std::process::Stdio::null())
        .output()
        .unwrap();
    assert!(!second.status.success(), "mcp kedua harus ditolak kunci");
    let stderr = String::from_utf8_lossy(&second.stderr).into_owned();
    assert!(stderr.contains("sudah berjalan"), "{stderr}");

    // Instans pertama tetap melayani, lalu berhenti bersih dan
    // kunci ikut terhapus.
    let mut stdin = first.stdin.take().unwrap();
    stdin
        .write_all(b"{\"jsonrpc\":\"2.0\",\"id\":7,\"method\":\"ping\"}\n")
        .unwrap();
    stdin.flush().unwrap();
    let stdout = first.stdout.take().unwrap();
    let mut lines = BufReader::new(stdout).lines();
    let reply = lines.next().expect("balasan ping").unwrap();
    assert!(reply.contains("\"id\":7"), "{reply}");
    drop(stdin);
    drop(lines);
    let status = first.wait().unwrap();
    assert!(status.success(), "mcp pertama keluar {status}");
    assert!(
        !lock_dir.exists(),
        "kunci instans tertinggal sesudah mcp berhenti"
    );
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn main_acl_sebelum_isi_dan_session_token_terbatas() {
    // Urutan ACL-sebelum-isi dan flag baca session-token adalah
    // sifat kode Windows/Unix yang tidak semua bisa dieksekusi
    // di mesin tes ini; kunci urutannya di sumber, perilaku
    // session-token + prinsipal diuji unit di src/main.rs.
    let main = std::fs::read_to_string(
        std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("src/main.rs"),
    )
    .unwrap();
    let redirect = &main[main.find("fn write_panel_redirect").unwrap()
        ..main.find("fn windows_acl_principal").unwrap()];
    let acl_at = redirect
        .find("restrict_redirect_acl(&path)")
        .expect("ACL dipanggil");
    let write_at = redirect.find("file.write_all").expect("isi ditulis");
    assert!(
        acl_at < write_at,
        "ACL Windows harus sebelum isi bertoken ditulis"
    );
    assert!(
        main.contains("USERDOMAIN"),
        "prinsipal ACL memakai USERDOMAIN"
    );
    let reader = &main
        [main.find("fn read_session_token").unwrap()..main.find("fn existing_panel_url").unwrap()];
    assert!(reader.contains("NOFOLLOW | oflags::NONBLOCK"), "{reader}");
    assert!(reader.contains("256"), "batas 256 byte session-token");
    let cmd_mcp = &main[main.find("fn cmd_mcp").unwrap()..main.find("fn cmd_ocr_layar").unwrap()];
    assert!(
        cmd_mcp.contains("acquire_instance_lock"),
        "cmd_mcp memegang kunci"
    );
}
