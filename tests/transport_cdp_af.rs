//! Tes Tahap B (transport MCP) + C (CDP DOM terindeks) SEMAR.
//!
//! Modul baru di-include langsung supaya tes jalan sebelum
//! registrasi lib.rs oleh Mandor; sesudah registrasi, isi tes
//! sama tetap sah. Semua simulasi deterministik ber-seed,
//! tanpa jaringan luar, tanpa desktop/Chrome sungguhan:
//! angka benchmark adalah angka SIMULASI jalur protokol,
//! bukan klaim laptop nyata (gerbang F tetap terpisah).

use semar::{cdp, mcp_transport};

use std::collections::VecDeque;
use std::io::{Read, Write};
use std::time::Instant;

use cdp::json::Value as CdpValue;
use mcp_transport::json::Value;

// ----------------------------------------------------------------
// Backend desktop simulasi
// ----------------------------------------------------------------

#[derive(Default)]
struct MockDesktop {
    elements: Vec<mcp_transport::RawElement>,
    clicked: Vec<String>,
    typed: Vec<(String, String)>,
}

impl mcp_transport::DesktopBackend for MockDesktop {
    fn snapshot(&mut self) -> Result<Vec<mcp_transport::RawElement>, String> {
        Ok(self.elements.clone())
    }
    fn click(&mut self, el: &mcp_transport::SnapElement) -> Result<String, String> {
        self.clicked.push(el.raw.name.clone());
        Ok("terklik".into())
    }
    fn type_text(&mut self, el: &mcp_transport::SnapElement, text: &str) -> Result<String, String> {
        self.typed.push((el.raw.name.clone(), text.to_string()));
        Ok("terketik".into())
    }
}

fn desktop_awal() -> MockDesktop {
    MockDesktop {
        elements: vec![
            mcp_transport::RawElement::new("window", "Editor").with_bounds(0, 0, 1200, 800),
            mcp_transport::RawElement::new("button", "Simpan")
                .with_ancestors(&["Editor", "Toolbar"])
                .with_bounds(10, 10, 80, 32),
            mcp_transport::RawElement::new("textbox", "Nama berkas")
                .with_ancestors(&["Editor"])
                .with_bounds(10, 60, 300, 28),
            mcp_transport::RawElement::new("button", "Batal")
                .with_ancestors(&["Editor", "Toolbar"])
                .with_bounds(100, 10, 80, 32),
        ],
        ..Default::default()
    }
}

fn rpc(server: &mut mcp_transport::McpTransportServer<MockDesktop>, line: &str, now: u64) -> Value {
    let reply = server
        .handle_line(line, now)
        .unwrap_or_else(|| panic!("tidak ada balasan untuk {line}"));
    mcp_transport::json::parse(&reply).expect("balasan harus JSON sah")
}

fn tool_result(resp: &Value) -> &Value {
    resp.get("result").expect("result ada")
}
fn tool_is_error(resp: &Value) -> bool {
    tool_result(resp)
        .get("isError")
        .and_then(Value::as_bool)
        .unwrap_or(false)
}
fn tool_text(resp: &Value) -> String {
    match tool_result(resp).get("content") {
        Some(Value::Arr(items)) => items
            .first()
            .and_then(|i| i.get("text"))
            .and_then(Value::as_str)
            .unwrap_or("")
            .to_string(),
        _ => String::new(),
    }
}

fn lease_token(server: &mut mcp_transport::McpTransportServer<MockDesktop>, now: u64) -> u64 {
    let resp = rpc(
        server,
        r#"{"jsonrpc":"2.0","id":90,"method":"tools/call","params":{"name":"desktop_lease","arguments":{"action":"acquire","holder":"uji","ttl_ms":30000}}}"#,
        now,
    );
    assert!(!tool_is_error(&resp), "lease gagal: {}", tool_text(&resp));
    tool_result(&resp)
        .get("structuredContent")
        .and_then(|s| s.get("lease_token"))
        .and_then(Value::as_u64)
        .expect("lease_token ada")
}

// ----------------------------------------------------------------
// JSON + ID stabil + diff
// ----------------------------------------------------------------

#[test]
fn json_parse_serialize_dan_tolak_rusak() {
    let v = mcp_transport::json::parse(
        r#"{"a":[1,-2.5,true,null,"teks \"kutip\" é😀"],"b":{"c":"\ud83d\ude00"}}"#,
    )
    .unwrap();
    assert_eq!(
        v.get("b").and_then(|b| b.get("c")).and_then(Value::as_str),
        Some("😀")
    );
    let round = mcp_transport::json::parse(&v.to_string_compact()).unwrap();
    assert_eq!(v, round);
    for rusak in [
        "",
        "{",
        "[1,]",
        "{\"a\":01}",
        "\"\\ud83d x\"",
        "tru",
        "{} sisa",
        "{'a':1}",
    ] {
        assert!(
            mcp_transport::json::parse(rusak).is_err(),
            "harus ditolak: {rusak}"
        );
    }
    let dalam = "[".repeat(200) + &"]".repeat(200);
    assert!(
        mcp_transport::json::parse(&dalam).is_err(),
        "bersarang dalam ditolak"
    );
}

#[test]
fn id_stabil_lintas_urutan_dan_posisi() {
    let a = mcp_transport::RawElement::new("button", "Simpan")
        .with_ancestors(&["Editor", "Toolbar"])
        .with_bounds(10, 10, 80, 32);
    let b = mcp_transport::RawElement::new("Button", "  simpan ")
        .with_ancestors(&["editor", "toolbar"])
        .with_bounds(900, 700, 80, 32);
    assert_eq!(
        mcp_transport::stable_element_id(&a),
        mcp_transport::stable_element_id(&b),
        "kapital/spasi/posisi bukan identitas baru"
    );
    let c =
        mcp_transport::RawElement::new("button", "Simpan").with_ancestors(&["Editor", "Dialog"]);
    assert_ne!(
        mcp_transport::stable_element_id(&a),
        mcp_transport::stable_element_id(&c),
        "leluhur beda = elemen beda"
    );
    // Kembar persis: sufiks urutan deterministik.
    let snap = mcp_transport::build_snapshot(1, 0, vec![a.clone(), a.clone(), a]);
    let ids: Vec<&str> = snap.elements.iter().map(|e| e.id.as_str()).collect();
    assert!(ids[0].starts_with("el-") && !ids[0].contains("-2"));
    assert_eq!(ids[1], format!("{}-2", ids[0]));
    assert_eq!(ids[2], format!("{}-3", ids[0]));
}

#[test]
fn snapshot_diff_tambah_hilang_berubah() {
    let prev = mcp_transport::build_snapshot(
        1,
        0,
        vec![
            mcp_transport::RawElement::new("button", "Simpan").with_bounds(0, 0, 80, 32),
            mcp_transport::RawElement::new("button", "Hapus").with_bounds(90, 0, 80, 32),
            mcp_transport::RawElement::new("textbox", "Nama").with_bounds(0, 40, 200, 28),
        ],
    );
    let mut nama = mcp_transport::RawElement::new("textbox", "Nama").with_bounds(0, 40, 200, 28);
    nama.value = "laporan".into();
    let cur = mcp_transport::build_snapshot(
        2,
        10,
        vec![
            mcp_transport::RawElement::new("button", "Simpan").with_bounds(0, 0, 80, 32),
            nama,
            mcp_transport::RawElement::new("button", "Baru").with_bounds(180, 0, 80, 32),
        ],
    );
    let diff = mcp_transport::diff_snapshots(&prev, &cur);
    assert_eq!(diff.added.len(), 1);
    assert_eq!(diff.added[0].raw.name, "Baru");
    assert_eq!(diff.removed.len(), 1);
    assert_eq!(diff.removed[0].raw.name, "Hapus");
    assert_eq!(diff.changed.len(), 1);
    assert_eq!(diff.changed[0].raw.name, "Nama");
    assert_eq!(diff.unchanged, 1);
    assert!(diff.render_text().contains("+ [3]"));
}

// ----------------------------------------------------------------
// Protokol MCP stdio
// ----------------------------------------------------------------

#[test]
fn mcp_initialize_tools_list_ping_notifikasi() {
    let mut server = mcp_transport::McpTransportServer::new(desktop_awal());
    let resp = rpc(
        &mut server,
        r#"{"jsonrpc":"2.0","id":1,"method":"initialize","params":{"protocolVersion":"2025-03-26","capabilities":{},"clientInfo":{"name":"uji","version":"1"}}}"#,
        0,
    );
    assert_eq!(
        tool_result(&resp)
            .get("protocolVersion")
            .and_then(Value::as_str),
        Some("2025-03-26"),
        "versi dikenal digemakan"
    );
    let resp = rpc(
        &mut server,
        r#"{"jsonrpc":"2.0","id":"abc","method":"initialize","params":{"protocolVersion":"1999-01-01"}}"#,
        0,
    );
    assert_eq!(resp.get("id").and_then(Value::as_str), Some("abc"));
    assert_eq!(
        tool_result(&resp)
            .get("protocolVersion")
            .and_then(Value::as_str),
        Some("2025-06-18")
    );
    let resp = rpc(
        &mut server,
        r#"{"jsonrpc":"2.0","id":2,"method":"tools/list"}"#,
        0,
    );
    let tools = match tool_result(&resp).get("tools") {
        Some(Value::Arr(t)) => t.clone(),
        _ => panic!("tools array"),
    };
    assert_eq!(tools.len(), 4);
    let snapshot_tool = &tools[0];
    assert_eq!(
        snapshot_tool.get("name").and_then(Value::as_str),
        Some("desktop_snapshot")
    );
    assert_eq!(
        snapshot_tool
            .get("annotations")
            .and_then(|a| a.get("readOnlyHint"))
            .and_then(Value::as_bool),
        Some(true)
    );
    let resp = rpc(
        &mut server,
        r#"{"jsonrpc":"2.0","id":3,"method":"ping"}"#,
        0,
    );
    assert!(resp.get("result").is_some());
    // Notifikasi tidak dibalas.
    assert!(server
        .handle_line(
            r#"{"jsonrpc":"2.0","method":"notifications/initialized"}"#,
            0
        )
        .is_none());
    // Galat protokol ber-kode benar.
    let resp = rpc(
        &mut server,
        r#"{"jsonrpc":"2.0","id":4,"method":"tidak/ada"}"#,
        0,
    );
    assert_eq!(
        resp.get("error")
            .and_then(|e| e.get("code"))
            .and_then(Value::as_i64),
        Some(-32601)
    );
    let resp = rpc(
        &mut server,
        r#"{"jsonrpc":"2.0","id":5,"method":"tools/call","params":{"name":"tidak_ada","arguments":{}}}"#,
        0,
    );
    assert_eq!(
        resp.get("error")
            .and_then(|e| e.get("code"))
            .and_then(Value::as_i64),
        Some(-32602)
    );
    let rusak = server.handle_line("{bukan json", 0).unwrap();
    let resp = mcp_transport::json::parse(&rusak).unwrap();
    assert_eq!(
        resp.get("error")
            .and_then(|e| e.get("code"))
            .and_then(Value::as_i64),
        Some(-32700)
    );
    assert!(resp.get("id").map(Value::is_null).unwrap_or(false));
}

#[test]
fn mcp_snapshot_klik_ketik_aksi_nyata() {
    let mut server = mcp_transport::McpTransportServer::new(desktop_awal());
    let token = lease_token(&mut server, 1_000);
    let resp = rpc(
        &mut server,
        r#"{"jsonrpc":"2.0","id":1,"method":"tools/call","params":{"name":"desktop_snapshot","arguments":{}}}"#,
        1_000,
    );
    assert!(!tool_is_error(&resp));
    assert!(tool_text(&resp).contains("[2] button \"Simpan\""));
    let seq = tool_result(&resp)
        .get("structuredContent")
        .and_then(|s| s.get("seq"))
        .and_then(Value::as_u64)
        .unwrap();
    let klik = format!(
        r#"{{"jsonrpc":"2.0","id":2,"method":"tools/call","params":{{"name":"desktop_click","arguments":{{"ref":2,"snapshot_seq":{seq},"lease_token":{token}}}}}}}"#
    );
    let resp = rpc(&mut server, &klik, 1_100);
    assert!(!tool_is_error(&resp), "{}", tool_text(&resp));
    assert_eq!(server.backend.clicked, vec!["Simpan".to_string()]);
    // Snapshot ulang lalu ketik ke textbox [3].
    let resp = rpc(
        &mut server,
        r#"{"jsonrpc":"2.0","id":3,"method":"tools/call","params":{"name":"desktop_snapshot","arguments":{}}}"#,
        1_200,
    );
    let seq = tool_result(&resp)
        .get("structuredContent")
        .and_then(|s| s.get("seq"))
        .and_then(Value::as_u64)
        .unwrap();
    let ketik = format!(
        r#"{{"jsonrpc":"2.0","id":4,"method":"tools/call","params":{{"name":"desktop_type","arguments":{{"ref":3,"snapshot_seq":{seq},"text":"laporan.txt","lease_token":{token}}}}}}}"#
    );
    let resp = rpc(&mut server, &ketik, 1_300);
    assert!(!tool_is_error(&resp), "{}", tool_text(&resp));
    assert_eq!(
        server.backend.typed,
        vec![("Nama berkas".to_string(), "laporan.txt".to_string())]
    );
    assert_eq!(server.actions_executed, 2);
}

#[test]
fn mcp_diff_via_since_seq() {
    let mut server = mcp_transport::McpTransportServer::new(desktop_awal());
    let resp = rpc(
        &mut server,
        r#"{"jsonrpc":"2.0","id":1,"method":"tools/call","params":{"name":"desktop_snapshot","arguments":{}}}"#,
        0,
    );
    let seq = tool_result(&resp)
        .get("structuredContent")
        .and_then(|s| s.get("seq"))
        .and_then(Value::as_u64)
        .unwrap();
    server
        .backend
        .elements
        .push(mcp_transport::RawElement::new("button", "Ekspor"));
    let line = format!(
        r#"{{"jsonrpc":"2.0","id":2,"method":"tools/call","params":{{"name":"desktop_snapshot","arguments":{{"since_seq":{seq}}}}}}}"#
    );
    let resp = rpc(&mut server, &line, 10);
    let text = tool_text(&resp);
    assert!(text.contains("+ [5] button \"Ekspor\""), "{text}");
    assert!(text.contains("=4 tetap"), "{text}");
}

#[test]
fn mcp_ref_basi_ditolak_aman_tanpa_aksi() {
    let mut server = mcp_transport::McpTransportServer::new(desktop_awal());
    let token = lease_token(&mut server, 0);
    let resp = rpc(
        &mut server,
        r#"{"jsonrpc":"2.0","id":1,"method":"tools/call","params":{"name":"desktop_snapshot","arguments":{}}}"#,
        0,
    );
    let seq = tool_result(&resp)
        .get("structuredContent")
        .and_then(|s| s.get("seq"))
        .and_then(Value::as_u64)
        .unwrap();
    // Elemen Simpan hilang sebelum klik: verifikasi segar menolak.
    server.backend.elements.retain(|e| e.name != "Simpan");
    let klik = format!(
        r#"{{"jsonrpc":"2.0","id":2,"method":"tools/call","params":{{"name":"desktop_click","arguments":{{"ref":2,"snapshot_seq":{seq},"lease_token":{token}}}}}}}"#
    );
    let resp = rpc(&mut server, &klik, 10);
    assert!(tool_is_error(&resp));
    assert!(
        tool_text(&resp).contains("ref basi"),
        "{}",
        tool_text(&resp)
    );
    assert!(server.backend.clicked.is_empty(), "nol klik untuk ref basi");
    // Seq lama juga basi.
    let klik_lama = format!(
        r#"{{"jsonrpc":"2.0","id":3,"method":"tools/call","params":{{"name":"desktop_click","arguments":{{"ref":2,"snapshot_seq":999,"lease_token":{token}}}}}}}"#
    );
    let resp = rpc(&mut server, &klik_lama, 20);
    assert!(tool_is_error(&resp));
    assert!(server.backend.clicked.is_empty());
    assert_eq!(server.stale_rejected, 2);
    assert_eq!(server.actions_executed, 0);
}

#[test]
fn lease_anti_rebutan_kedaluwarsa_nol_aksi_pemilik_bypass() {
    let mut server = mcp_transport::McpTransportServer::new(desktop_awal());
    let token = lease_token(&mut server, 0);
    // Klien lain ditolak selama lease aktif.
    let resp = rpc(
        &mut server,
        r#"{"jsonrpc":"2.0","id":1,"method":"tools/call","params":{"name":"desktop_lease","arguments":{"action":"acquire","holder":"lain","ttl_ms":30000}}}"#,
        100,
    );
    assert!(tool_is_error(&resp));
    // Snapshot (read-only) tidak butuh lease.
    let resp = rpc(
        &mut server,
        r#"{"jsonrpc":"2.0","id":2,"method":"tools/call","params":{"name":"desktop_snapshot","arguments":{}}}"#,
        100,
    );
    assert!(!tool_is_error(&resp));
    let seq = tool_result(&resp)
        .get("structuredContent")
        .and_then(|s| s.get("seq"))
        .and_then(Value::as_u64)
        .unwrap();
    // Sesudah kedaluwarsa (ttl 30 dtk dari t=0): nol aksi.
    let klik = format!(
        r#"{{"jsonrpc":"2.0","id":3,"method":"tools/call","params":{{"name":"desktop_click","arguments":{{"ref":2,"snapshot_seq":{seq},"lease_token":{token}}}}}}}"#
    );
    let resp = rpc(&mut server, &klik, 31_000);
    assert!(tool_is_error(&resp));
    assert!(
        tool_text(&resp).contains("kedaluwarsa"),
        "{}",
        tool_text(&resp)
    );
    assert!(server.backend.clicked.is_empty());
    assert_eq!(server.actions_executed, 0);
    // Pemilik in-process langsung jalan walau lease dipegang klien,
    // dan mengambil alih fokus: token klien lama tidak berlaku lagi.
    let token2 = lease_token(&mut server, 32_000);
    let hasil = server
        .call_as_owner(
            "desktop_click",
            &Value::obj(vec![("ref", Value::Num(2.0))]),
            32_100,
        )
        .unwrap();
    assert_eq!(hasil.get("isError").and_then(Value::as_bool), Some(false));
    assert_eq!(server.backend.clicked, vec!["Simpan".to_string()]);
    let klik_klien = format!(
        r#"{{"jsonrpc":"2.0","id":4,"method":"tools/call","params":{{"name":"desktop_click","arguments":{{"ref":2,"lease_token":{token2}}}}}}}"#
    );
    let resp = rpc(&mut server, &klik_klien, 32_200);
    assert!(
        tool_is_error(&resp),
        "token lama sesudah ambil-alih pemilik ditolak"
    );
    assert_eq!(server.backend.clicked.len(), 1);
}

#[test]
fn stdio_loop_satu_baris_satu_balasan() {
    let mut server = mcp_transport::McpTransportServer::new(desktop_awal());
    let input = concat!(
        "{\"jsonrpc\":\"2.0\",\"id\":1,\"method\":\"initialize\",\"params\":{\"protocolVersion\":\"2025-06-18\"}}\n",
        "{\"jsonrpc\":\"2.0\",\"method\":\"notifications/initialized\"}\n",
        "{\"jsonrpc\":\"2.0\",\"id\":2,\"method\":\"tools/list\"}\n"
    );
    let mut out: Vec<u8> = Vec::new();
    let sent = mcp_transport::run_stdio(
        &mut server,
        std::io::Cursor::new(input.as_bytes()),
        &mut out,
        || 0,
    )
    .unwrap();
    assert_eq!(sent, 2);
    assert_eq!(String::from_utf8(out).unwrap().lines().count(), 2);
}

// ----------------------------------------------------------------
// HTTP loopback
// ----------------------------------------------------------------

fn head(
    method: &str,
    path: &str,
    headers: Vec<(&str, &str)>,
    body_len: usize,
) -> mcp_transport::HttpHead {
    let mut h: Vec<(String, String)> = headers
        .into_iter()
        .map(|(k, v)| (k.to_string(), v.to_string()))
        .collect();
    h.push(("Content-Length".into(), body_len.to_string()));
    mcp_transport::HttpHead {
        method: method.into(),
        path: path.into(),
        headers: h,
        content_length: body_len,
    }
}

#[test]
fn http_validasi_host_origin_bearer_anti_rebinding() {
    let sah = head(
        "POST",
        "/mcp",
        vec![
            ("Host", "127.0.0.1:8765"),
            ("Origin", "http://127.0.0.1:8765"),
            ("Authorization", "Bearer rahasia-uji"),
            ("Content-Type", "application/json"),
        ],
        10,
    );
    assert!(mcp_transport::validate_http_request(&sah, "rahasia-uji").is_ok());
    // Klien native tanpa Origin + Bearer benar: sah.
    let native = head(
        "POST",
        "/mcp",
        vec![
            ("Host", "localhost:8765"),
            ("Authorization", "Bearer rahasia-uji"),
            ("Content-Type", "application/json; charset=utf-8"),
        ],
        10,
    );
    assert!(mcp_transport::validate_http_request(&native, "rahasia-uji").is_ok());

    let kasus: Vec<(mcp_transport::HttpHead, u16, &str)> = vec![
        // DNS-rebinding: nama penyerang yang resolve ke loopback.
        (
            head(
                "POST",
                "/mcp",
                vec![
                    ("Host", "jahat.example.com"),
                    ("Authorization", "Bearer rahasia-uji"),
                    ("Content-Type", "application/json"),
                ],
                10,
            ),
            403,
            "host dns",
        ),
        (
            head(
                "POST",
                "/mcp",
                vec![
                    ("Host", "127.0.0.1:8765"),
                    ("Origin", "http://jahat.example.com"),
                    ("Authorization", "Bearer rahasia-uji"),
                    ("Content-Type", "application/json"),
                ],
                10,
            ),
            403,
            "origin jahat",
        ),
        (
            head(
                "POST",
                "/mcp",
                vec![
                    ("Host", "127.0.0.1"),
                    ("Origin", "null"),
                    ("Authorization", "Bearer rahasia-uji"),
                    ("Content-Type", "application/json"),
                ],
                10,
            ),
            403,
            "origin null",
        ),
        (
            head(
                "POST",
                "/mcp",
                vec![
                    ("Host", "localhost."),
                    ("Authorization", "Bearer rahasia-uji"),
                    ("Content-Type", "application/json"),
                ],
                10,
            ),
            403,
            "localhost titik",
        ),
        (
            head(
                "POST",
                "/mcp",
                vec![
                    ("Host", "127.0.0.1@jahat.example.com"),
                    ("Authorization", "Bearer rahasia-uji"),
                    ("Content-Type", "application/json"),
                ],
                10,
            ),
            403,
            "userinfo host",
        ),
        (
            head(
                "POST",
                "/mcp",
                vec![
                    ("Host", "127.0.0.1"),
                    ("Authorization", "Bearer salah"),
                    ("Content-Type", "application/json"),
                ],
                10,
            ),
            401,
            "bearer salah",
        ),
        (
            head(
                "POST",
                "/mcp",
                vec![("Host", "127.0.0.1"), ("Content-Type", "application/json")],
                10,
            ),
            401,
            "tanpa bearer",
        ),
        (
            head(
                "GET",
                "/mcp",
                vec![
                    ("Host", "127.0.0.1"),
                    ("Authorization", "Bearer rahasia-uji"),
                    ("Content-Type", "application/json"),
                ],
                10,
            ),
            405,
            "method get",
        ),
        (
            head(
                "POST",
                "/mcp?token=rahasia-uji",
                vec![
                    ("Host", "127.0.0.1"),
                    ("Authorization", "Bearer rahasia-uji"),
                    ("Content-Type", "application/json"),
                ],
                10,
            ),
            404,
            "token di url",
        ),
        (
            head(
                "POST",
                "/mcp",
                vec![
                    ("Host", "127.0.0.1"),
                    ("Host", "jahat.example.com"),
                    ("Authorization", "Bearer rahasia-uji"),
                    ("Content-Type", "application/json"),
                ],
                10,
            ),
            400,
            "host ganda",
        ),
        (
            head(
                "POST",
                "/mcp",
                vec![
                    ("Host", "127.0.0.1"),
                    ("Authorization", "Bearer rahasia-uji"),
                    ("Content-Type", "application/json"),
                    ("Transfer-Encoding", "chunked"),
                ],
                10,
            ),
            400,
            "transfer-encoding",
        ),
        (
            head(
                "POST",
                "/mcp",
                vec![
                    ("Host", "[::1]:8765"),
                    ("Authorization", "Bearer rahasia-uji"),
                    ("Content-Type", "text/plain"),
                ],
                10,
            ),
            415,
            "content-type",
        ),
    ];
    for (h, status, nama) in kasus {
        let err = mcp_transport::validate_http_request(&h, "rahasia-uji")
            .expect_err(&format!("kasus {nama} harus ditolak"));
        assert_eq!(err.status, status, "kasus {nama}: {}", err.reason);
    }
    assert!(mcp_transport::is_loopback_host("[::1]:9222"));
    assert!(!mcp_transport::is_loopback_host("0.0.0.0"));
    assert!(!mcp_transport::is_loopback_host("192.168.1.5"));
}

#[test]
fn http_socket_asli_roundtrip_dan_tolak() {
    // Permintaan sah lewat soket TCP asli.
    let listener = mcp_transport::bind_loopback(0).unwrap();
    let port = listener.local_addr().unwrap().port();
    let handle = std::thread::spawn(move || {
        let (stream, _) = listener.accept().unwrap();
        let mut server = mcp_transport::McpTransportServer::new(desktop_awal());
        mcp_transport::serve_http_connection(stream, &mut server, "rahasia-uji", 0).unwrap()
    });
    let body = r#"{"jsonrpc":"2.0","id":1,"method":"tools/list"}"#;
    let mut client = std::net::TcpStream::connect(("127.0.0.1", port)).unwrap();
    write!(
        client,
        "POST /mcp HTTP/1.1\r\nHost: 127.0.0.1:{port}\r\nAuthorization: Bearer rahasia-uji\r\nContent-Type: application/json\r\nContent-Length: {}\r\n\r\n{body}",
        body.len()
    )
    .unwrap();
    let mut resp = String::new();
    client.read_to_string(&mut resp).unwrap();
    assert!(resp.starts_with("HTTP/1.1 200"), "{resp}");
    assert!(resp.contains("desktop_snapshot"), "{resp}");
    assert_eq!(handle.join().unwrap(), 200);

    // Host rebinding lewat soket asli: 403, desktop tidak disentuh.
    let listener = mcp_transport::bind_loopback(0).unwrap();
    let port = listener.local_addr().unwrap().port();
    let handle = std::thread::spawn(move || {
        let (stream, _) = listener.accept().unwrap();
        let mut server = mcp_transport::McpTransportServer::new(desktop_awal());
        let status =
            mcp_transport::serve_http_connection(stream, &mut server, "rahasia-uji", 0).unwrap();
        (status, server.actions_executed)
    });
    let mut client = std::net::TcpStream::connect(("127.0.0.1", port)).unwrap();
    write!(
        client,
        "POST /mcp HTTP/1.1\r\nHost: jahat.example.com\r\nAuthorization: Bearer rahasia-uji\r\nContent-Type: application/json\r\nContent-Length: {}\r\n\r\n{body}",
        body.len()
    )
    .unwrap();
    let mut resp = String::new();
    client.read_to_string(&mut resp).unwrap();
    assert!(resp.starts_with("HTTP/1.1 403"), "{resp}");
    assert_eq!(handle.join().unwrap(), (403, 0));
}

// ----------------------------------------------------------------
// SHA-1 / base64 / handshake / frame
// ----------------------------------------------------------------

fn hex(bytes: &[u8]) -> String {
    bytes.iter().map(|b| format!("{b:02x}")).collect()
}

#[test]
fn sha1_vektor_rfc3174() {
    assert_eq!(
        hex(&cdp::sha1(b"")),
        "da39a3ee5e6b4b0d3255bfef95601890afd80709"
    );
    assert_eq!(
        hex(&cdp::sha1(b"abc")),
        "a9993e364706816aba3e25717850c26c9cd0d89d"
    );
    assert_eq!(
        hex(&cdp::sha1(
            b"abcdbcdecdefdefgefghfghighijhijkijkljklmklmnlmnomnopnopq"
        )),
        "84983e441c3bd26ebaae4aa1f95129e5e54670f1"
    );
    assert_eq!(
        hex(&cdp::sha1(&vec![b'a'; 1_000_000])),
        "34aa973cd4c4daa4f61eeb2bdbad27316534016f"
    );
}

#[test]
fn base64_vektor_dan_roundtrip() {
    for (raw, enc) in [
        ("", ""),
        ("f", "Zg=="),
        ("fo", "Zm8="),
        ("foo", "Zm9v"),
        ("foob", "Zm9vYg=="),
        ("fooba", "Zm9vYmE="),
        ("foobar", "Zm9vYmFy"),
    ] {
        assert_eq!(cdp::base64_encode(raw.as_bytes()), enc);
        assert_eq!(cdp::base64_decode(enc).unwrap(), raw.as_bytes());
    }
    let bin: Vec<u8> = (0u8..=255).collect();
    assert_eq!(cdp::base64_decode(&cdp::base64_encode(&bin)).unwrap(), bin);
    assert!(cdp::base64_decode("Zg=").is_err());
    assert!(cdp::base64_decode("Z!==").is_err());
}

#[test]
fn websocket_accept_contoh_rfc6455() {
    // Contoh persis RFC 6455 §1.3.
    assert_eq!(
        cdp::websocket_accept("dGhlIHNhbXBsZSBub25jZQ=="),
        "s3pPLMBiTxaQ9kYGzzhZRbK+xOo="
    );
    let req = cdp::build_handshake_request(
        "127.0.0.1:9222",
        "/devtools/page/1",
        "dGhlIHNhbXBsZSBub25jZQ==",
    )
    .unwrap();
    assert!(req.starts_with("GET /devtools/page/1 HTTP/1.1\r\n"));
    assert!(req.contains("Sec-WebSocket-Version: 13"));
    let resp = "HTTP/1.1 101 Switching Protocols\r\nUpgrade: websocket\r\nConnection: Upgrade\r\nSec-WebSocket-Accept: s3pPLMBiTxaQ9kYGzzhZRbK+xOo=\r\n\r\n";
    assert_eq!(
        cdp::validate_handshake_response(resp.as_bytes(), "dGhlIHNhbXBsZSBub25jZQ==").unwrap(),
        resp.len()
    );
    let salah = resp.replace(
        "s3pPLMBiTxaQ9kYGzzhZRbK+xOo=",
        "AAAAAAAAAAAAAAAAAAAAAAAAAAA=",
    );
    assert!(
        cdp::validate_handshake_response(salah.as_bytes(), "dGhlIHNhbXBsZSBub25jZQ==").is_err()
    );
    assert!(cdp::validate_handshake_response(b"HTTP/1.1 403 Forbidden\r\n\r\n", "x").is_err());
    assert_eq!(
        cdp::parse_ws_url("ws://127.0.0.1:9222/devtools/page/ABC").unwrap(),
        ("127.0.0.1".into(), 9222, "/devtools/page/ABC".into())
    );
    assert!(cdp::parse_ws_url("wss://127.0.0.1:9222/x").is_err());
}

/// Frame server (tanpa mask) untuk memberi makan dekoder.
fn server_frame(fin: bool, opcode: u8, payload: &[u8]) -> Vec<u8> {
    let mut out = vec![(if fin { 0x80 } else { 0 }) | opcode];
    let len = payload.len();
    if len < 126 {
        out.push(len as u8);
    } else if len <= u16::MAX as usize {
        out.push(126);
        out.extend_from_slice(&(len as u16).to_be_bytes());
    } else {
        out.push(127);
        out.extend_from_slice(&(len as u64).to_be_bytes());
    }
    out.extend_from_slice(payload);
    out
}

#[test]
fn frame_klien_bermask_dan_dekoder_inkremental() {
    let frame = cdp::encode_client_frame(cdp::WsOpcode::Text, b"halo", [1, 2, 3, 4]);
    assert_eq!(frame[0], 0x81);
    assert_eq!(frame[1], 0x80 | 4, "mask bit + panjang");
    assert_eq!(&frame[2..6], &[1, 2, 3, 4]);
    let unmasked: Vec<u8> = frame[6..]
        .iter()
        .enumerate()
        .map(|(i, b)| b ^ [1u8, 2, 3, 4][i % 4])
        .collect();
    assert_eq!(unmasked, b"halo");

    // Dekoder: byte demi byte, dua frame menempel, panjang 126/127.
    let mut dec = cdp::WsFrameDecoder::new();
    let mut bytes = server_frame(true, 1, b"pertama");
    bytes.extend(server_frame(true, 9, b"ping!"));
    bytes.extend(server_frame(true, 2, &vec![7u8; 300]));
    bytes.extend(server_frame(true, 2, &vec![8u8; 70_000]));
    let mut frames = Vec::new();
    for b in &bytes {
        dec.push(&[*b]);
        while let Some(f) = dec.next_frame().unwrap() {
            frames.push(f);
        }
    }
    assert_eq!(frames.len(), 4);
    assert_eq!(frames[0].payload, b"pertama");
    assert_eq!(frames[1].opcode, cdp::WsOpcode::Ping);
    assert_eq!(frames[2].payload.len(), 300);
    assert_eq!(frames[3].payload.len(), 70_000);
}

#[test]
fn frame_tidak_sah_ditolak() {
    let mut dec = cdp::WsFrameDecoder::new();
    dec.push(&[0xC1, 0x00]); // RSV1 terisi
    assert!(dec.next_frame().is_err());
    let mut dec = cdp::WsFrameDecoder::new();
    dec.push(&[0x81, 0x80, 1, 2, 3, 4]); // server bermask
    assert!(dec.next_frame().is_err());
    let mut dec = cdp::WsFrameDecoder::new();
    dec.push(&server_frame(false, 9, b"x")); // ping terfragmentasi
    assert!(dec.next_frame().is_err());
    let mut dec = cdp::WsFrameDecoder::new();
    dec.push(&[0x83, 0x00]); // opcode 3 tak dikenal
    assert!(dec.next_frame().is_err());
}

#[test]
fn fragmentasi_dan_ping_di_tengah() {
    let mut asm = cdp::WsMessageAssembler::new();
    let f = |fin, op, p: &[u8]| cdp::WsFrame {
        fin,
        opcode: op,
        payload: p.to_vec(),
    };
    assert!(asm
        .push_frame(f(false, cdp::WsOpcode::Text, b"hal"))
        .unwrap()
        .is_none());
    // Ping menyela fragmentasi: diserahkan segera.
    assert_eq!(
        asm.push_frame(f(true, cdp::WsOpcode::Ping, b"p")).unwrap(),
        Some(cdp::WsEvent::Ping(b"p".to_vec()))
    );
    assert_eq!(
        asm.push_frame(f(true, cdp::WsOpcode::Continuation, b"o dunia"))
            .unwrap(),
        Some(cdp::WsEvent::Message(
            cdp::WsOpcode::Text,
            b"halo dunia".to_vec()
        ))
    );
    assert!(asm
        .push_frame(f(true, cdp::WsOpcode::Continuation, b"yatim"))
        .is_err());
}

// ----------------------------------------------------------------
// CDP simulasi: halaman palsu deterministik
// ----------------------------------------------------------------

#[derive(Clone)]
struct FakeEl {
    tag: String,
    name: String,
    href: String,
    input_type: String,
}

struct FakePage {
    url: String,
    title: String,
    elements: Vec<FakeEl>,
    present: Vec<bool>,
    clicked_at: Vec<(f64, f64)>,
    inserted: Vec<String>,
    keys: Vec<String>,
    queue: VecDeque<String>,
    inject_event: bool,
}

impl FakePage {
    fn new(elements: Vec<FakeEl>) -> Self {
        let present = vec![true; elements.len()];
        Self {
            url: "about:blank".into(),
            title: "Uji".into(),
            elements,
            present,
            clicked_at: Vec::new(),
            inserted: Vec::new(),
            keys: Vec::new(),
            queue: VecDeque::new(),
            inject_event: false,
        }
    }
    fn dom_json(&self) -> String {
        let mut els = Vec::new();
        for (i, el) in self.elements.iter().enumerate() {
            if !self.present[i] {
                continue;
            }
            els.push(CdpValue::obj(vec![
                ("index", CdpValue::Num((i + 1) as f64)),
                ("tag", CdpValue::Str(el.tag.clone())),
                ("role", CdpValue::Str(String::new())),
                ("name", CdpValue::Str(el.name.clone())),
                ("text", CdpValue::Str(el.name.clone())),
                ("href", CdpValue::Str(el.href.clone())),
                ("input_type", CdpValue::Str(el.input_type.clone())),
                ("placeholder", CdpValue::Str(String::new())),
                ("x", CdpValue::Num(10.0)),
                ("y", CdpValue::Num((i * 40) as f64)),
                ("w", CdpValue::Num(200.0)),
                ("h", CdpValue::Num(32.0)),
            ]));
        }
        CdpValue::obj(vec![
            ("url", CdpValue::Str(self.url.clone())),
            ("title", CdpValue::Str(self.title.clone())),
            ("elements", CdpValue::Arr(els)),
        ])
        .to_string_compact()
    }
    fn index_of_expr(expr: &str) -> Option<usize> {
        let marker = "data-semar-index=\"";
        let start = expr.find(marker)? + marker.len();
        let rest = &expr[start..];
        let end = rest.find('"')?;
        rest[..end].parse().ok()
    }
}

impl cdp::WsTransport for FakePage {
    fn send_text(&mut self, text: &str) -> Result<(), String> {
        let msg = cdp::json::parse(text)?;
        let id = msg.get("id").and_then(CdpValue::as_u64).unwrap_or(0);
        let method = msg.get("method").and_then(CdpValue::as_str).unwrap_or("");
        let params = msg.get("params").cloned().unwrap_or(CdpValue::Null);
        if self.inject_event {
            self.queue
                .push_back(r#"{"method":"Page.loadEventFired","params":{"timestamp":1}}"#.into());
            self.inject_event = false;
        }
        let result = match method {
            "Page.navigate" => {
                self.url = params
                    .get("url")
                    .and_then(CdpValue::as_str)
                    .unwrap_or("")
                    .to_string();
                CdpValue::obj(vec![("frameId", CdpValue::Str("F1".into()))])
            }
            "Runtime.evaluate" => {
                let expr = params
                    .get("expression")
                    .and_then(CdpValue::as_str)
                    .unwrap_or("");
                let value = if expr.contains("querySelectorAll") {
                    CdpValue::Str(self.dom_json())
                } else if expr.contains("scrollIntoView") && expr.contains("getBoundingClientRect")
                {
                    let idx = Self::index_of_expr(expr).unwrap_or(0);
                    if idx >= 1 && idx <= self.elements.len() && self.present[idx - 1] {
                        CdpValue::Str(
                            CdpValue::obj(vec![
                                ("found", CdpValue::Bool(true)),
                                ("tag", CdpValue::Str(self.elements[idx - 1].tag.clone())),
                                ("x", CdpValue::Num(110.0)),
                                ("y", CdpValue::Num(((idx - 1) * 40 + 16) as f64)),
                                ("w", CdpValue::Num(200.0)),
                                ("h", CdpValue::Num(32.0)),
                            ])
                            .to_string_compact(),
                        )
                    } else {
                        CdpValue::Str(r#"{"found":false}"#.into())
                    }
                } else if expr.contains("el.focus()") {
                    let idx = Self::index_of_expr(expr).unwrap_or(0);
                    CdpValue::Bool(idx >= 1 && idx <= self.elements.len() && self.present[idx - 1])
                } else if expr.contains("innerText") {
                    CdpValue::Str(format!("isi halaman {}", self.title))
                } else if expr.contains("location.href") {
                    CdpValue::Str(format!(
                        "{{\"url\":{:?},\"title\":{:?}}}",
                        self.url, self.title
                    ))
                } else if expr.contains(".click()") {
                    CdpValue::Bool(true)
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
                    let num = |k: &str| match params.get(k) {
                        Some(CdpValue::Num(n)) => *n,
                        _ => 0.0,
                    };
                    self.clicked_at.push((num("x"), num("y")));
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
            "Input.dispatchKeyEvent" => {
                if params.get("type").and_then(CdpValue::as_str) == Some("keyDown") {
                    self.keys.push(
                        params
                            .get("key")
                            .and_then(CdpValue::as_str)
                            .unwrap_or("")
                            .to_string(),
                    );
                }
                CdpValue::obj(vec![])
            }
            other => {
                self.queue.push_back(
                    CdpValue::obj(vec![
                        ("id", CdpValue::Num(id as f64)),
                        (
                            "error",
                            CdpValue::obj(vec![(
                                "message",
                                CdpValue::Str(format!("method tidak dikenal {other}")),
                            )]),
                        ),
                    ])
                    .to_string_compact(),
                );
                return Ok(());
            }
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
            .ok_or_else(|| "antrean respons kosong".to_string())
    }
}

fn halaman_awal() -> FakePage {
    FakePage::new(vec![
        FakeEl {
            tag: "a".into(),
            name: "Beranda".into(),
            href: "https://contoh.id/".into(),
            input_type: String::new(),
        },
        FakeEl {
            tag: "input".into(),
            name: "Cari".into(),
            href: String::new(),
            input_type: "search".into(),
        },
        FakeEl {
            tag: "button".into(),
            name: "Kirim".into(),
            href: String::new(),
            input_type: "submit".into(),
        },
    ])
}

#[test]
fn cdp_navigasi_dom_klik_ketik() {
    let mut sesi = cdp::BrowserSession::new(halaman_awal());
    sesi.client.transport.inject_event = true;
    sesi.navigate("https://contoh.id/form").unwrap();
    assert_eq!(
        sesi.client.events.len(),
        1,
        "event asinkron dikumpulkan, bukan mengacaukan korelasi"
    );
    let snap = sesi.snapshot_dom().unwrap();
    assert_eq!(snap.elements.len(), 3);
    assert_eq!(snap.by_index(2).unwrap().input_type, "search");
    assert!(snap.render_text().contains("[3] <button> \"Kirim\""));
    sesi.type_index(2, "semar rust", true).unwrap();
    assert_eq!(
        sesi.client.transport.inserted,
        vec!["semar rust".to_string()]
    );
    assert_eq!(sesi.client.transport.keys, vec!["Enter".to_string()]);
    sesi.click_index(3).unwrap();
    assert_eq!(sesi.client.transport.clicked_at, vec![(110.0, 96.0)]);
    assert_eq!(sesi.actions_executed, 3);
    assert!(sesi.page_text(100).unwrap().contains("isi halaman"));
}

#[test]
fn cdp_indeks_basi_nol_aksi() {
    let mut sesi = cdp::BrowserSession::new(halaman_awal());
    sesi.snapshot_dom().unwrap();
    sesi.client.transport.present[2] = false; // tombol Kirim hilang
    let err = sesi.click_index(3).unwrap_err();
    assert!(err.contains("tidak ada klik"), "{err}");
    assert!(sesi.client.transport.clicked_at.is_empty());
    let err = sesi.type_index(3, "halo", false).unwrap_err();
    assert!(err.contains("tidak ada teks"), "{err}");
    assert!(sesi.client.transport.inserted.is_empty());
    assert_eq!(sesi.stale_rejected, 2);
}

#[test]
fn cdp_galat_protokol_dan_pengecualian_js() {
    struct Rusak(VecDeque<String>);
    impl cdp::WsTransport for Rusak {
        fn send_text(&mut self, _text: &str) -> Result<(), String> {
            Ok(())
        }
        fn recv_text(&mut self) -> Result<String, String> {
            self.0.pop_front().ok_or_else(|| "kosong".into())
        }
    }
    let mut client = cdp::CdpClient::new(Rusak(VecDeque::from([
        r#"{"id":1,"error":{"code":-32601,"message":"'Foo.bar' wasn't found"}}"#.to_string(),
        r#"{"id":2,"result":{"result":{"type":"undefined"},"exceptionDetails":{"text":"Uncaught","exception":{"description":"ReferenceError: x is not defined"}}}}"#.to_string(),
    ])));
    let err = client.call("Foo.bar", CdpValue::obj(vec![])).unwrap_err();
    assert!(err.contains("wasn't found"), "{err}");
    let err = client.evaluate("x").unwrap_err();
    assert!(err.contains("ReferenceError"), "{err}");
}

#[test]
fn token_dom_vs_visual() {
    let dom = "[1] <button> \"Simpan\"\n[2] <input> \"Nama\"\n";
    let report = cdp::token_report(dom, 300_000);
    assert_eq!(report.dom_tokens, cdp::estimate_tokens(dom));
    assert_eq!(report.visual_tokens, 100_000);
    assert!(report.saving_percent > 99.0, "{report:?}");
    // Halaman sepele + screenshot mungil: DOM bisa kalah, jujur negatif.
    let kalah = cdp::token_report(&"x".repeat(40_000), 300);
    assert!(kalah.saving_percent < 0.0);
}

// ----------------------------------------------------------------
// Benchmark corpus simulasi deterministik: 200 MCP + 200 CDP
// ----------------------------------------------------------------

struct Lcg(u64);
impl Lcg {
    fn next(&mut self) -> u64 {
        self.0 = self
            .0
            .wrapping_mul(6364136223846793005)
            .wrapping_add(1442695040888963407);
        self.0 >> 33
    }
    fn below(&mut self, n: usize) -> usize {
        (self.next() % n as u64) as usize
    }
}

#[test]
fn benchmark_200_mcp_200_cdp_simulasi() {
    // ---- Tahap B: 200 tugas MCP ----
    let mut rng = Lcg(0x5E4A_2026);
    let roles = ["button", "textbox", "checkbox", "link", "menuitem"];
    let mut mcp_selesai = 0usize;
    let mut latensi_us: Vec<u128> = Vec::new();
    for tugas in 0..200usize {
        let n = 5 + rng.below(36);
        let target = rng.below(n);
        let elements: Vec<mcp_transport::RawElement> = (0..n)
            .map(|i| {
                mcp_transport::RawElement::new(roles[i % roles.len()], &format!("Elemen {i}"))
                    .with_ancestors(&["Jendela", &format!("Panel {}", i % 4)])
                    .with_bounds((i * 10) as i32, (i * 8) as i32, 100, 30)
            })
            .collect();
        let mut server = mcp_transport::McpTransportServer::new(MockDesktop {
            elements,
            ..Default::default()
        });
        let now = 1_000u64;
        let token = lease_token(&mut server, now);
        let resp = rpc(
            &mut server,
            r#"{"jsonrpc":"2.0","id":1,"method":"tools/call","params":{"name":"desktop_snapshot","arguments":{}}}"#,
            now,
        );
        let seq = tool_result(&resp)
            .get("structuredContent")
            .and_then(|s| s.get("seq"))
            .and_then(Value::as_u64)
            .unwrap();
        let mulai = Instant::now();
        let resp = if tugas % 2 == 0 {
            let line = format!(
                r#"{{"jsonrpc":"2.0","id":2,"method":"tools/call","params":{{"name":"desktop_click","arguments":{{"ref":{},"snapshot_seq":{seq},"lease_token":{token}}}}}}}"#,
                target + 1
            );
            rpc(&mut server, &line, now + 10)
        } else {
            let line = format!(
                r#"{{"jsonrpc":"2.0","id":2,"method":"tools/call","params":{{"name":"desktop_type","arguments":{{"ref":{},"snapshot_seq":{seq},"text":"isi {tugas}","lease_token":{token}}}}}}}"#,
                target + 1
            );
            rpc(&mut server, &line, now + 10)
        };
        latensi_us.push(mulai.elapsed().as_micros());
        let benar = if tugas % 2 == 0 {
            server.backend.clicked == vec![format!("Elemen {target}")]
        } else {
            server.backend.typed == vec![(format!("Elemen {target}"), format!("isi {tugas}"))]
        };
        if !tool_is_error(&resp) && benar {
            mcp_selesai += 1;
        }
    }
    latensi_us.sort_unstable();
    let p95_us = latensi_us[(latensi_us.len() * 95) / 100];
    eprintln!(
        "BENCHMARK SIMULASI MCP: selesai {mcp_selesai}/200 ({:.1}%), latensi antar-aksi p95 {} us",
        mcp_selesai as f64 / 2.0,
        p95_us
    );
    assert!(
        mcp_selesai >= 190,
        "gerbang B simulasi >=95%: {mcp_selesai}/200"
    );
    assert!(p95_us <= 500_000, "p95 antar-aksi <=500ms: {p95_us}us");

    // ---- Tahap C: 200 tugas browser CDP ----
    let mut rng = Lcg(0xCD90_2026);
    let mut cdp_selesai = 0usize;
    let mut tanpa_screenshot = 0usize;
    let mut hemat_total = 0.0f64;
    for tugas in 0..200usize {
        let n = 4 + rng.below(37);
        let target = rng.below(n);
        let elements: Vec<FakeEl> = (0..n)
            .map(|i| FakeEl {
                tag: ["a", "button", "input", "select"][i % 4].into(),
                name: format!("Kontrol {i}"),
                href: if i % 4 == 0 {
                    format!("https://contoh.id/{i}")
                } else {
                    String::new()
                },
                input_type: if i % 4 == 2 {
                    "text".into()
                } else {
                    String::new()
                },
            })
            .collect();
        let mut sesi = cdp::BrowserSession::new(FakePage::new(elements));
        let jalan = (|| -> Result<bool, String> {
            sesi.navigate(&format!("https://contoh.id/tugas/{tugas}"))?;
            let snap = sesi.snapshot_dom()?;
            if snap.elements.len() != n {
                return Ok(false);
            }
            // Token: DOM terindeks vs screenshot PNG simulasi
            // 180-420 KB (ukuran tangkapan halaman umum).
            let screenshot = 180_000 + rng.below(240_001);
            let report = cdp::token_report(&snap.render_text(), screenshot);
            hemat_total += report.saving_percent;
            if tugas % 2 == 0 {
                sesi.click_index(target + 1)?;
                Ok(sesi.client.transport.clicked_at.len() == 1)
            } else {
                sesi.type_index(target + 1, &format!("jawaban {tugas}"), tugas % 4 == 1)?;
                Ok(sesi.client.transport.inserted == vec![format!("jawaban {tugas}")])
            }
        })();
        if let Ok(true) = jalan {
            cdp_selesai += 1;
            tanpa_screenshot += 1; // jalur ini tidak pernah screenshot
        }
    }
    let hemat_rata = hemat_total / 200.0;
    eprintln!(
        "BENCHMARK SIMULASI CDP: selesai {cdp_selesai}/200 ({:.1}%), tanpa screenshot {tanpa_screenshot}/200, hemat token rata-rata {hemat_rata:.1}% vs visual",
        cdp_selesai as f64 / 2.0
    );
    assert!(
        cdp_selesai >= 190,
        "gerbang C simulasi >=95%: {cdp_selesai}/200"
    );
    assert!(tanpa_screenshot >= 180, ">=90% tanpa screenshot");
    assert!(hemat_rata >= 40.0, "hemat token >=40%: {hemat_rata:.1}%");
}
