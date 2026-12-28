//! Tes regresi auto-attach CDP: parser daftar target
//! `/json/list` memilih tab benar, menolak URL WebSocket
//! non-loopback, dan gagal jujur pada daftar kosong.
//! Semua murni tanpa jaringan/Chrome sungguhan.

use semar::cdp::{
    choose_active_tab_ws_url, parse_target_list, parse_target_list_http_response,
    validate_debug_ws_url, MAX_TARGET_LIST_BYTES,
};

fn target(kind: &str, url: &str, ws: &str) -> String {
    format!(
        r#"{{"id":"ABC123","type":"{kind}","title":"Judul","url":"{url}","webSocketDebuggerUrl":"{ws}"}}"#
    )
}

const GOOD_WS: &str = "ws://127.0.0.1:9222/devtools/page/ABC123";

#[test]
fn pilih_tab_nyata_bukan_blank_devtools_atau_worker() {
    let body = format!(
        "[{},{},{},{}]",
        target(
            "service_worker",
            "https://contoh.id/sw.js",
            "ws://127.0.0.1:9222/devtools/page/SW1"
        ),
        target(
            "page",
            "about:blank",
            "ws://127.0.0.1:9222/devtools/page/BLANK1"
        ),
        target(
            "page",
            "devtools://devtools/bundled/inspector.html",
            "ws://127.0.0.1:9222/devtools/page/DEV1"
        ),
        target("page", "https://contoh.id/artikel", GOOD_WS),
    );
    // about:blank pertama di antara page = tab aktif; tab http
    // latar tidak boleh mendahuluinya (koreksi audit v0.9.2).
    assert!(choose_active_tab_ws_url(&body).unwrap().ends_with("BLANK1"));
    let targets = parse_target_list(&body).unwrap();
    assert_eq!(targets.len(), 3, "service_worker tidak ikut");
    assert_eq!(targets[0].url, "about:blank");
    assert_eq!(targets[1].url, "https://contoh.id/artikel");
    assert!(targets[2].url.starts_with("devtools://"));
}

#[test]
fn blank_saja_tetap_dipilih_daripada_gagal() {
    let body = format!("[{}]", target("page", "about:blank", GOOD_WS));
    assert_eq!(choose_active_tab_ws_url(&body).unwrap(), GOOD_WS);
}

#[test]
fn tolak_ws_non_loopback_port_lain_dan_skema_lain() {
    for ws in [
        "ws://192.168.1.5:9222/devtools/page/ABC123",
        "ws://evil.example:9222/devtools/page/ABC123",
        "ws://localhost:9222/devtools/page/ABC123",
        "ws://[::1]:9222/devtools/page/ABC123",
        "ws://127.0.0.1:9333/devtools/page/ABC123",
        "wss://127.0.0.1:9222/devtools/page/ABC123",
        "ws://127.0.0.1@evil.example:9222/devtools/page/ABC123",
        "ws://127.0.0.1:9222/devtools/browser/ABC123",
        "ws://127.0.0.1:9222/devtools/page/",
        "ws://127.0.0.1:9222/devtools/page/ABC/DEF",
    ] {
        assert!(validate_debug_ws_url(ws).is_err(), "harus ditolak: {ws}");
        let body = format!("[{}]", target("page", "https://contoh.id/", ws));
        assert!(
            choose_active_tab_ws_url(&body).is_err(),
            "daftar berisi ws jahat saja harus gagal: {ws}"
        );
    }
    // Pesan galat menyebut loopback supaya kegagalan terbaca.
    let body = format!(
        "[{}]",
        target(
            "page",
            "https://contoh.id/",
            "ws://192.168.1.5:9222/devtools/page/ABC123"
        )
    );
    let err = choose_active_tab_ws_url(&body).unwrap_err();
    assert!(
        err.contains("loopback"),
        "galat harus menyebut loopback: {err}"
    );
}

#[test]
fn ws_jahat_dilewati_bila_ada_tab_sah() {
    let body = format!(
        "[{},{}]",
        target(
            "page",
            "https://jahat.example/",
            "ws://192.168.1.5:9222/devtools/page/JAHAT1"
        ),
        target("page", "https://contoh.id/", GOOD_WS),
    );
    assert_eq!(choose_active_tab_ws_url(&body).unwrap(), GOOD_WS);
}

#[test]
fn daftar_kosong_dan_tanpa_page_gagal_jujur() {
    let err = choose_active_tab_ws_url("[]").unwrap_err();
    assert!(err.contains("kosong"), "{err}");

    let body = format!(
        "[{}]",
        target(
            "service_worker",
            "https://contoh.id/sw.js",
            "ws://127.0.0.1:9222/devtools/page/SW1"
        )
    );
    let err = choose_active_tab_ws_url(&body).unwrap_err();
    assert!(err.contains("type=page"), "{err}");

    assert!(choose_active_tab_ws_url("bukan json").is_err());
    assert!(choose_active_tab_ws_url("{}").is_err());
    assert!(choose_active_tab_ws_url("").is_err());

    // Page tanpa webSocketDebuggerUrl: jujur, bukan panik.
    let body = r#"[{"id":"X","type":"page","url":"https://contoh.id/"}]"#;
    let err = choose_active_tab_ws_url(body).unwrap_err();
    assert!(err.contains("webSocketDebuggerUrl"), "{err}");
}

#[test]
fn balasan_http_content_length_chunked_dan_batas() {
    let json = format!("[{}]", target("page", "https://contoh.id/", GOOD_WS));
    let resp = format!(
        "HTTP/1.1 200 OK\r\nContent-Type: application/json\r\nContent-Length: {}\r\n\r\n{json}",
        json.len()
    );
    assert_eq!(
        parse_target_list_http_response(resp.as_bytes()).unwrap(),
        json
    );

    let half = json.len() / 2;
    let resp = format!(
        "HTTP/1.1 200 OK\r\nTransfer-Encoding: chunked\r\n\r\n{:x}\r\n{}\r\n{:x}\r\n{}\r\n0\r\n\r\n",
        half,
        &json[..half],
        json.len() - half,
        &json[half..]
    );
    assert_eq!(
        parse_target_list_http_response(resp.as_bytes()).unwrap(),
        json
    );

    // Status bukan 200 dan Content-Length raksasa ditolak.
    let resp = "HTTP/1.1 500 Internal Server Error\r\nContent-Length: 2\r\n\r\n[]";
    assert!(parse_target_list_http_response(resp.as_bytes()).is_err());
    let resp = format!(
        "HTTP/1.1 200 OK\r\nContent-Length: {}\r\n\r\n[]",
        MAX_TARGET_LIST_BYTES + 1
    );
    assert!(parse_target_list_http_response(resp.as_bytes()).is_err());
    // Badan terpotong sebelum Content-Length: jujur.
    let resp = "HTTP/1.1 200 OK\r\nContent-Length: 99\r\n\r\n[]";
    assert!(parse_target_list_http_response(resp.as_bytes()).is_err());
}
