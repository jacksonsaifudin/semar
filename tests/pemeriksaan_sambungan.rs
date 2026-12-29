//! Pemeriksaan sambungan: header cariCall HUD,
//! SSRF endpoint kustom + pin localhost + batas respons curl,
//! penanda lokal, rute pencarian terpisah, URL hasil internal,
//! dan validasi isi balasan tes sambungan/pencarian.

use std::collections::BTreeMap;
use std::io::{Read, Write};
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};

use semar::engine::Engine;
use semar::otak::{
    custom_endpoint, endpoint_is_loopback, provider_is_local, test_connection, ApiFormat,
    CurlTransport, HttpRequestSpec, OtakConfig, Provider, Transport, BATAS_RESPONS_CURL_BYTES,
};
#[cfg(unix)]
use semar::pencarian::CurlPengirim;
use semar::pencarian::{
    ambil_halaman_dengan_pengirim, cari_dengan_pengirim, parse_keenable, parse_tinyfish,
    parse_tinyfish_fetch, BalasanHttp, PencarianConfig, Pengirim, PermintaanHttp,
};
use semar::sandbox::Sandbox;
use semar::server::Server;

fn temp_dir(label: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!(
        "semar-koreksi-a-{label}-{}-{}",
        std::process::id(),
        semar::sha256::random_hex(4)
    ));
    std::fs::create_dir_all(&dir).unwrap();
    dir
}

fn engine_di(dir: &Path) -> Arc<Engine> {
    Arc::new(
        Engine::new(
            Sandbox::open(dir).unwrap(),
            BTreeMap::new(),
            Box::new(semar::engine::SystemLauncher),
        )
        .unwrap(),
    )
}

fn http(port: u16, request: &str) -> String {
    let mut stream = std::net::TcpStream::connect(("127.0.0.1", port)).unwrap();
    stream.write_all(request.as_bytes()).unwrap();
    let mut response = String::new();
    stream.read_to_string(&mut response).unwrap();
    response
}

fn post_json(port: u16, token: &str, path: &str, body: &str) -> String {
    http(
        port,
        &format!(
            "POST {path} HTTP/1.1\r\nhost: 127.0.0.1:{port}\r\ncontent-type: application/json\r\nx-semar-token: {token}\r\ncontent-length: {}\r\nconnection: close\r\n\r\n{}",
            body.len(),
            body
        ),
    )
}

#[test]
fn temuan1_dan8_caricall_header_token_dan_rute_pencarian_tanpa_otak() {
    let dir = temp_dir("hud");
    let engine = engine_di(&dir);
    // Server tanpa otak (mode bridge): rute pencarian tetap jalan.
    let server = Server::bind(Arc::clone(&engine)).unwrap();
    let port = server.port();
    let token = server.token().to_string();
    let stop = Arc::new(std::sync::atomic::AtomicBool::new(false));
    let stop_thread = Arc::clone(&stop);
    let handle = std::thread::spawn(move || server.serve_until(stop_thread));

    // Temuan 1: cariCall memakai X-Semar-Token, cek !r.ok, dan
    // menampilkan message/error/HTTP status.
    let page = http(
        port,
        &format!("GET / HTTP/1.1\r\nhost: 127.0.0.1:{port}\r\nconnection: close\r\n\r\n"),
    );
    let mulai = page.find("function cariCall").expect("cariCall ada di HUD");
    let akhir = page[mulai..]
        .find("cari-simpan")
        .map(|i| mulai + i)
        .unwrap_or(page.len());
    let cari_call = &page[mulai..akhir];
    assert!(cari_call.contains("'X-Semar-Token'"), "{cari_call}");
    assert!(!cari_call.contains("Authorization"), "{cari_call}");
    assert!(!cari_call.contains("Bearer"), "{cari_call}");
    assert!(cari_call.contains("if (!r.ok)"), "{cari_call}");
    assert!(
        cari_call.contains("data.message || data.error || ('HTTP ' + r.status)"),
        "{cari_call}"
    );

    // Temuan 8: status pencarian bekerja tanpa brain.otak,
    // sedangkan rute otak tetap menjawab mode bridge.
    let status = post_json(port, &token, "/pencarian/status", "{}");
    assert!(status.contains("200"), "{status}");
    assert!(status.contains("\"ok\":true"), "{status}");
    assert!(status.contains("Pencarian web"), "{status}");
    let otak = post_json(port, &token, "/otak/status", "{}");
    assert!(otak.contains("\"ok\":false"), "{otak}");
    assert!(otak.contains("bridge lama"), "{otak}");

    // Berhenti Darurat: status read-only boleh, simpan diblokir.
    engine.emergency_stop();
    let status = post_json(port, &token, "/pencarian/status", "{}");
    assert!(status.contains("200"), "{status}");
    assert!(status.contains("\"ok\":true"), "{status}");
    let simpan = post_json(
        port,
        &token,
        "/pencarian/simpan",
        "{\"tinyfish_key\":\"tf-uji\",\"keenable_key\":\"\"}",
    );
    assert!(simpan.contains("403"), "{simpan}");
    assert!(simpan.contains("Berhenti darurat"), "{simpan}");

    stop.store(true, std::sync::atomic::Ordering::SeqCst);
    let _ = handle.join();
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn temuan3_custom_endpoint_menolak_ssrf_http_dan_https() {
    let host_terlarang = [
        "10.0.0.5",
        "172.16.0.5",
        "172.31.255.1",
        "192.168.1.10",
        "169.254.169.254",
        "0.0.0.0",
        "0.1.2.3",
        "100.64.1.1",
        "198.18.0.1",
        "224.0.0.1",
        "255.255.255.255",
        "127.0.0.2",
        "0x7f000001",
        "2130706433",
        "127.1",
        "0177.0.0.1",
        "sub.localhost",
        "[::]",
        "[fe80::1]",
        "[febf::1]",
        "[fc00::1]",
        "[fd12::1]",
        "[ff02::1]",
        "[::ffff:127.0.0.1]",
        "[::ffff:7f00:1]",
        "[::ffff:10.0.0.1]",
        "[::127.0.0.1]",
        "[2001:db8::1]",
    ];
    for host in host_terlarang {
        for skema in ["http", "https"] {
            let url = format!("{skema}://{host}:8080/v1");
            assert!(
                custom_endpoint(ApiFormat::OpenAi, &url).is_err(),
                "{url} harus ditolak"
            );
            assert!(
                custom_endpoint(ApiFormat::Anthropic, &url).is_err(),
                "{url} harus ditolak (anthropic)"
            );
        }
    }
    // Yang sah tetap sah: https publik, IP publik, loopback
    // persis di port server model.
    for url in [
        "https://api.contoh.com/v1",
        "https://8.8.8.8/v1",
        "https://[2606:4700:4700::1111]/v1",
        "http://127.0.0.1:8080/v1",
        "http://localhost:1234/v1",
        "http://LOCALHOST:1234/v1",
        "http://[::1]:8080/v1",
        "https://localhost:8443/v1",
    ] {
        assert!(
            custom_endpoint(ApiFormat::OpenAi, url).is_ok(),
            "{url} harus sah"
        );
    }
    // http ke nama publik tetap ditolak.
    assert!(custom_endpoint(ApiFormat::OpenAi, "http://api.contoh.com/v1").is_err());
}

#[test]
fn temuan3_loopback_port_debug_chrome_dan_hud_ditolak() {
    for url in [
        "http://127.0.0.1:9222/v1",
        "https://localhost:9222/v1",
        "http://[::1]:9222/v1",
    ] {
        assert!(
            custom_endpoint(ApiFormat::OpenAi, url).is_err(),
            "{url} harus ditolak"
        );
    }
    // Port HUD nyata (acak) yang sedang hidup ikut ditolak.
    let dir = temp_dir("hud-port");
    let engine = engine_di(&dir);
    let server = Server::bind(engine).unwrap();
    let port_hud = server.port();
    for host in ["127.0.0.1", "localhost", "[::1]"] {
        let url = format!("http://{host}:{port_hud}/v1");
        assert!(
            custom_endpoint(ApiFormat::OpenAi, &url).is_err(),
            "{url} menunjuk HUD sendiri, harus ditolak"
        );
    }
    drop(server);
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn temuan3_pin_localhost_dan_batas_respons_curl() {
    assert_eq!(BATAS_RESPONS_CURL_BYTES, 2_097_152);
    let args = CurlTransport::args();
    let posisi = args
        .iter()
        .position(|a| *a == "--max-filesize")
        .expect("--max-filesize ada");
    assert_eq!(args[posisi + 1], "2097152");

    let spec = |url: &str| HttpRequestSpec {
        max_time_detik: None,
        method: "POST",
        url: url.to_string(),
        headers: Vec::new(),
        body: "{}".to_string(),
    };
    assert_eq!(
        CurlTransport::pin_localhost("http://localhost:1234/v1/chat/completions").as_deref(),
        Some("localhost:1234:127.0.0.1")
    );
    assert_eq!(
        CurlTransport::pin_localhost("https://localhost/v1/chat/completions").as_deref(),
        Some("localhost:443:127.0.0.1")
    );
    let args = CurlTransport::args_untuk(&spec("http://localhost:1234/v1/chat/completions"));
    let posisi = args
        .iter()
        .position(|a| a == "--resolve")
        .expect("--resolve ada untuk localhost");
    assert_eq!(args[posisi + 1], "localhost:1234:127.0.0.1");
    assert_eq!(args[0], "-q");
    for url in [
        "http://127.0.0.1:1234/v1/chat/completions",
        "https://api.contoh.com/v1/chat/completions",
    ] {
        assert_eq!(CurlTransport::pin_localhost(url), None, "{url}");
        let args = CurlTransport::args_untuk(&spec(url));
        assert!(!args.iter().any(|a| a == "--resolve"), "{url}: {args:?}");
    }
}

#[cfg(unix)]
fn curl_palsu(dir: &Path, nama: &str, skrip: &str) -> String {
    use std::os::unix::fs::PermissionsExt;
    let path = dir.join(nama);
    std::fs::write(&path, skrip).unwrap();
    std::fs::set_permissions(&path, std::fs::Permissions::from_mode(0o755)).unwrap();
    path.to_string_lossy().into_owned()
}

#[cfg(unix)]
#[test]
fn temuan3_dan13_curl_keluar63_dan_stderr_teredaksi() {
    let dir = temp_dir("curl");
    let spec = HttpRequestSpec {
        max_time_detik: None,
        method: "POST",
        url: "https://api.contoh.example/v1/chat/completions".to_string(),
        headers: vec![(
            "Authorization".to_string(),
            "Bearer kunci-rahasia-uji-999".to_string(),
        )],
        body: "{}".to_string(),
    };
    // Keluar 63: jujur soal respons terlalu besar, kunci tidak bocor.
    let program = curl_palsu(
        &dir,
        "curl-63",
        "#!/bin/sh\ncat >/dev/null\necho 'curl: (63) terlalu besar kunci-rahasia-uji-999' >&2\nprintf 'sebagian\\n200'\nexit 63\n",
    );
    let err = CurlTransport::with_program(program)
        .send(&spec)
        .unwrap_err();
    assert!(err.contains("terlalu besar"), "{err}");
    assert!(err.contains("2097152"), "{err}");
    assert!(!err.contains("kunci-rahasia-uji-999"), "{err}");

    // Status 0 (curl keluar 7): cuplikan stderr tampil teredaksi.
    let program = curl_palsu(
        &dir,
        "curl-7",
        "#!/bin/sh\ncat >/dev/null\necho 'curl: (7) gagal kunci-rahasia-uji-999 password=hunter2xyz' >&2\nprintf '\\n000'\nexit 7\n",
    );
    let err = CurlTransport::with_program(program)
        .send(&spec)
        .unwrap_err();
    assert!(err.contains("Rincian curl:"), "{err}");
    assert!(err.contains("curl: (7)"), "{err}");
    assert!(!err.contains("kunci-rahasia-uji-999"), "{err}");
    assert!(!err.contains("hunter2xyz"), "{err}");

    // Tujuan terlarang tertahan sebelum curl jalan, walau
    // program curl-nya akan berhasil.
    let program = curl_palsu(
        &dir,
        "curl-sukses",
        "#!/bin/sh\ncat >/dev/null\nprintf '{}\\n200'\nexit 0\n",
    );
    for url in [
        "https://169.254.169.254/latest/meta-data/",
        "http://127.0.0.1:9222/json/list",
        "https://192.168.1.1/v1/chat/completions",
    ] {
        let jahat = HttpRequestSpec {
            max_time_detik: None,
            url: url.to_string(),
            ..spec.clone()
        };
        let err = CurlTransport::with_program(program.clone())
            .send(&jahat)
            .unwrap_err();
        assert!(err.contains("tidak dikirim"), "{url} harus tertahan: {err}");
    }
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn temuan7b_provider_is_local_hanya_loopback_persis() {
    for base in [
        "http://127.0.0.1:8080/v1",
        "http://[::1]:8080/v1",
        "http://localhost:8080/v1",
        "http://LOCALHOST:8080/v1",
        "https://localhost/v1",
    ] {
        assert!(
            provider_is_local(Provider::KustomOpenAi, Some(base)),
            "{base} harus lokal"
        );
        assert!(endpoint_is_loopback(base), "{base}");
    }
    for base in [
        "http://127.0.0.2:8080/v1",
        "http://0x7f000001:8080/v1",
        "http://127.1:8080/v1",
        "http://sub.localhost:8080/v1",
        "http://localhost.evil.example/v1",
        "http://127.0.0.1.evil.example/v1",
        "http://[::ffff:127.0.0.1]:8080/v1",
        "http://pengguna@127.0.0.1:8080/v1",
        "https://api.contoh.com/v1",
        "http://127.0.0.1:99999/v1",
    ] {
        assert!(
            !provider_is_local(Provider::KustomOpenAi, Some(base)),
            "{base} tidak boleh lokal"
        );
        assert!(!endpoint_is_loopback(base), "{base}");
    }
    assert!(provider_is_local(Provider::Lokal, None));
    assert!(!provider_is_local(
        Provider::Groq,
        Some("http://127.0.0.1:8080/v1")
    ));
}

#[test]
fn temuan12_url_hasil_internal_dibuang_dan_fetch_ditolak() {
    let badan = r#"{"query":"uji","results":[
      {"title":"Publik","url":"https://contoh.id/a","snippet":"ok"},
      {"title":"Metadata","url":"https://169.254.169.254/latest/","snippet":"x"},
      {"title":"LAN","url":"https://192.168.1.1/admin","snippet":"x"},
      {"title":"Loopback","url":"http://localhost:8080/","snippet":"x"},
      {"title":"Mapped","url":"https://[::ffff:127.0.0.1]/","snippet":"x"}
    ]}"#;
    let hasil = parse_tinyfish(badan).unwrap();
    assert_eq!(hasil.len(), 1, "{hasil:?}");
    assert_eq!(hasil[0].url, "https://contoh.id/a");

    struct PengirimHitung {
        panggilan: Mutex<usize>,
    }
    impl Pengirim for PengirimHitung {
        fn kirim(&self, _permintaan: &PermintaanHttp) -> Result<BalasanHttp, String> {
            *self.panggilan.lock().unwrap() += 1;
            Err("tidak boleh dipanggil".to_string())
        }
    }
    let config = PencarianConfig::new(Some("tf-uji"), None).unwrap();
    for url in [
        "https://10.0.0.5/rahasia",
        "http://127.0.0.1:9222/json",
        "https://[fe80::1]/",
        "https://0x7f000001/",
    ] {
        let pengirim = PengirimHitung {
            panggilan: Mutex::new(0),
        };
        let err = ambil_halaman_dengan_pengirim(&config, &[url], &pengirim).unwrap_err();
        assert!(err.contains("tidak sah"), "{url}: {err}");
        assert_eq!(*pengirim.panggilan.lock().unwrap(), 0, "{url}");
    }
}

struct TransportTetap {
    balasan: (u16, String),
}

impl Transport for TransportTetap {
    fn send(&self, _spec: &HttpRequestSpec) -> Result<(u16, String), String> {
        Ok(self.balasan.clone())
    }
}

#[test]
fn temuan13_test_connection_memvalidasi_isi_balasan() {
    let config = OtakConfig::new(Provider::OpenAi, None, "kunci-uji-123").unwrap();
    for badan in [
        "{}",
        "",
        "bukan json",
        r#"{"choices":[{"message":{"content":""}}],"finish_reason":"length"}"#,
        r#"{"error":{"message":"gateway salah alamat"}}"#,
    ] {
        let transport: Arc<dyn Transport> = Arc::new(TransportTetap {
            balasan: (200, badan.to_string()),
        });
        let err = test_connection(&config, &transport).unwrap_err();
        assert!(
            err.contains("isi balasannya kosong/tidak sah"),
            "{badan:?}: {err}"
        );
        assert!(!err.contains("berhasil"), "{err}");
        assert!(!err.contains("kunci-uji-123"), "{err}");
    }
    let transport: Arc<dyn Transport> = Arc::new(TransportTetap {
        balasan: (
            200,
            r#"{"choices":[{"message":{"content":"siap"}}]}"#.to_string(),
        ),
    });
    let pesan = test_connection(&config, &transport).unwrap();
    assert!(pesan.contains("berhasil"), "{pesan}");
}

#[test]
fn temuan13_pencarian_memvalidasi_isi_balasan() {
    // Keenable: result tanpa isi bukan sukses kosong.
    let err = parse_keenable(r#"{"jsonrpc":"2.0","id":2,"result":{"content":[]}}"#).unwrap_err();
    assert!(err.contains("isi balasan kosong"), "{err}");
    // Daftar kosong yang sah tetap terbaca sebagai kosong.
    let kosong = parse_keenable(
        r#"{"jsonrpc":"2.0","id":2,"result":{"content":[{"type":"text","text":"[]"}]}}"#,
    )
    .unwrap();
    assert!(kosong.is_empty());
    // TinyFish Fetch: halaman tanpa teks bukan keberhasilan.
    let err = parse_tinyfish_fetch(
        r#"{"results":[{"url":"https://contoh.id/a","final_url":"https://contoh.id/a","title":"A","text":"  "}],"errors":[]}"#,
    )
    .unwrap_err();
    assert!(!err.is_empty(), "{err}");

    // Jabat tangan Keenable HTTP 200 berbadan asing: galat jujur,
    // bukan lanjut seolah berhasil.
    struct PengirimTetap {
        panggilan: Mutex<usize>,
    }
    impl Pengirim for PengirimTetap {
        fn kirim(&self, _permintaan: &PermintaanHttp) -> Result<BalasanHttp, String> {
            *self.panggilan.lock().unwrap() += 1;
            Ok(BalasanHttp {
                status: 200,
                header: Vec::new(),
                badan: "<html>bukan mcp</html>".to_string(),
            })
        }
    }
    let config = PencarianConfig::new(None, Some("kn-uji")).unwrap();
    let pengirim = PengirimTetap {
        panggilan: Mutex::new(0),
    };
    let err = cari_dengan_pengirim(&config, "harga beras", &pengirim).unwrap_err();
    assert!(err.contains("isi balasan tidak sah"), "{err}");
    assert_eq!(*pengirim.panggilan.lock().unwrap(), 1);
}

#[cfg(unix)]
#[test]
fn temuan13_pencarian_stderr_curl_teredaksi_saat_status_nol() {
    let dir = temp_dir("cari-curl");
    let program = curl_palsu(
        &dir,
        "curl-cari-7",
        "#!/bin/sh\ncat >/dev/null\necho 'curl: (7) gagal tf-kunci-rahasia-777 password=hunter2xyz' >&2\nprintf '\\n000'\nexit 7\n",
    );
    let permintaan = PermintaanHttp {
        metode: "GET",
        url: "https://api.search.tinyfish.ai?query=uji&language=id".to_string(),
        header: vec![("X-API-Key".to_string(), "tf-kunci-rahasia-777".to_string())],
        badan: String::new(),
    };
    let err = CurlPengirim::dengan_program(program)
        .kirim(&permintaan)
        .unwrap_err();
    assert!(err.contains("Rincian curl:"), "{err}");
    assert!(err.contains("curl: (7)"), "{err}");
    assert!(!err.contains("tf-kunci-rahasia-777"), "{err}");
    assert!(!err.contains("hunter2xyz"), "{err}");
    let _ = std::fs::remove_dir_all(&dir);
}
