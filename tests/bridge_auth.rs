//! Kunci penghubung SEMAR-Otak AI dan protokol bridge: HMAC dua
//! arah dipertahankan (kunci mentah tidak pernah dikirim), kunci
//! lemah ditolak, rotasi current+next, fail-closed sesudah tolak
//! autentikasi, versi/id_tugas/anggaran eksplisit, ringkasan
//! kegagalan terstruktur tanpa langkah pengganti. Semua kunci di
//! sini sintetis.

use std::collections::{BTreeMap, BTreeSet};
use std::io::{Read, Write};
use std::net::TcpListener;
use std::path::PathBuf;
use std::sync::{Arc, Mutex};
use std::time::Duration;

use semar::engine::{AllowApp, Engine, Launcher};
use semar::mandor::{
    hmac_sha256_hex, pilih_kunci, validate_bridge_key, AnggaranTugas, HttpPlanner, MandorConfig,
    PlanRequest, Planner, RingkasanKegagalan, KODE_AUTH_DITOLAK, KODE_ISI_DITOLAK,
    KODE_VERSI_TAK_DIKENAL, PROTOCOL_VERSION,
};
use semar::sandbox::Sandbox;

const KUNCI_KUAT: &str =
    "semar_mandor_9f2c41a8b7d305e6f1a94c2d8b6703e5a1f4c9d2b806735e9a3f5c1d7b20486a";
const KUNCI_LAIN: &str =
    "semar_mandor_41d8a0f3c6b9275e1a4d8f0c3b6972e5d1a8f4c0b3e69725d1a8f4c0b3e69725";
const KUNCI_LAMA: &str = "token-bridge-12345678901234567890";

fn config(port: u16, kunci: &str) -> MandorConfig {
    MandorConfig::parse(&format!("http://127.0.0.1:{port}/plan"), Some(kunci.into()))
        .unwrap()
        .with_timeout(Duration::from_secs(5))
}

/// Bridge tiruan: hello dibuktikan dengan `hello_key` (dan
/// `hello_next_key` bila rotasi), permintaan dibalas status/badan
/// yang diberikan dan ditandatangani `resp_key`.
struct MockBridge {
    port: u16,
    seen: Arc<Mutex<Vec<String>>>,
}

fn spawn_mock(
    connections: usize,
    hello_key: &'static str,
    hello_next_key: Option<&'static str>,
    plan_status: u16,
    plan_body: &'static str,
    resp_key: &'static str,
) -> MockBridge {
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let port = listener.local_addr().unwrap().port();
    let seen = Arc::new(Mutex::new(Vec::new()));
    let seen_clone = Arc::clone(&seen);
    std::thread::spawn(move || {
        for _ in 0..connections {
            let (mut stream, _) = match listener.accept() {
                Ok(pair) => pair,
                Err(_) => return,
            };
            let read_request = |stream: &mut std::net::TcpStream| -> Option<String> {
                let mut raw = Vec::new();
                let mut chunk = [0u8; 4096];
                let header_end = loop {
                    if let Some(pos) = raw.windows(4).position(|w| w == b"\r\n\r\n") {
                        break pos + 4;
                    }
                    match stream.read(&mut chunk) {
                        Ok(0) | Err(_) => return None,
                        Ok(n) => raw.extend_from_slice(&chunk[..n]),
                    }
                };
                let head = String::from_utf8_lossy(&raw[..header_end]).to_string();
                let length: usize = head
                    .lines()
                    .find_map(|line| {
                        line.to_ascii_lowercase()
                            .strip_prefix("content-length:")
                            .map(|v| v.trim().parse().unwrap())
                    })
                    .unwrap();
                while raw.len() < header_end + length {
                    match stream.read(&mut chunk) {
                        Ok(0) | Err(_) => return None,
                        Ok(n) => raw.extend_from_slice(&chunk[..n]),
                    }
                }
                Some(String::from_utf8_lossy(&raw[..header_end + length]).to_string())
            };
            let Some(hello) = read_request(&mut stream) else {
                continue;
            };
            seen_clone.lock().unwrap().push(hello.clone());
            let nonce = hello
                .split("\"nonce\":\"")
                .nth(1)
                .and_then(|rest| rest.split('"').next())
                .unwrap()
                .to_string();
            let bridge_nonce = "0123456789abcdef0123456789abcdef";
            let proof = hmac_sha256_hex(
                hello_key,
                &format!("hello:127.0.0.1:{port}/plan:{nonce}:{bridge_nonce}"),
            );
            let proof_next = hello_next_key
                .map(|key| {
                    format!(
                        "X-Mandor-Proof-Next: {}\r\n",
                        hmac_sha256_hex(
                            key,
                            &format!("hello:127.0.0.1:{port}/plan:{nonce}:{bridge_nonce}"),
                        )
                    )
                })
                .unwrap_or_default();
            let body = format!("{{\"ok\":true,\"bridge_nonce\":\"{bridge_nonce}\"}}");
            let response = format!(
                "HTTP/1.1 200 OK\r\nContent-Type: application/json\r\n\
                 X-Mandor-Proof: {proof}\r\n{proof_next}Content-Length: {}\r\n\
                 Connection: keep-alive\r\n\r\n{}",
                body.len(),
                body
            );
            if stream.write_all(response.as_bytes()).is_err() {
                continue;
            }
            let Some(request) = read_request(&mut stream) else {
                continue;
            };
            seen_clone.lock().unwrap().push(request.clone());
            let req_body = request.split("\r\n\r\n").nth(1).unwrap_or("");
            let req_hash = semar::sha256::sha256_hex(req_body.as_bytes());
            let resp_hash = semar::sha256::sha256_hex(plan_body.as_bytes());
            let proof = hmac_sha256_hex(
                resp_key,
                &format!(
                    "resp:127.0.0.1:{port}/plan:{nonce}:{bridge_nonce}:{req_hash}:{resp_hash}"
                ),
            );
            let response = format!(
                "HTTP/1.1 {plan_status} X\r\nContent-Type: application/json\r\n\
                 X-Mandor-Proof: {proof}\r\nContent-Length: {}\r\n\
                 Connection: close\r\n\r\n{}",
                plan_body.len(),
                plan_body
            );
            let _ = stream.write_all(response.as_bytes());
        }
    });
    MockBridge { port, seen }
}

fn request() -> PlanRequest {
    PlanRequest::new("cek status", &BTreeSet::new())
        .unwrap()
        .with_id_tugas("tugas-uji-1")
        .unwrap()
}

#[test]
fn kunci_format_baru_kuat_diterima() {
    assert!(validate_bridge_key(KUNCI_KUAT).is_ok());
    assert!(MandorConfig::parse("http://127.0.0.1:8791/plan", Some(KUNCI_KUAT.into())).is_ok());
}

#[test]
fn token_lama_acak_kuat_tetap_diterima() {
    // Kompatibilitas: token lama yang sudah sah tidak mengunci Bos.
    assert!(validate_bridge_key(KUNCI_LAMA).is_ok());
    assert!(validate_bridge_key("A1b2C3d4E5f6G7h8I9j0K1l2M3n4O5p6").is_ok());
}

#[test]
fn kunci_format_baru_salah_ditolak() {
    for buruk in [
        "semar_mandor_9f2c41a8",
        "semar_mandor_9f2c41a8b7d305e6f1a94c2d8b6703e5a1f4c9d2b806735e9a3f5c1d7b20486",
        "semar_mandor_zzzz41a8b7d305e6f1a94c2d8b6703e5a1f4c9d2b806735e9a3f5c1d7b20486a",
    ] {
        let err = validate_bridge_key(buruk).unwrap_err();
        assert!(!err.contains(buruk), "nilai kunci tidak di error");
    }
}

#[test]
fn kunci_pendek_dan_tidak_ada_ditolak() {
    assert!(validate_bridge_key("pendek").is_err());
    assert!(validate_bridge_key("").is_err());
    assert!(MandorConfig::parse("http://127.0.0.1:8791/plan", None).is_err());
}

#[test]
fn kunci_pola_berulang_ditolak() {
    for buruk in [
        "abababababababababababababababab",
        "aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa",
        "semar_mandor_deadbeefdeadbeefdeadbeefdeadbeefdeadbeefdeadbeefdeadbeefdeadbeef",
    ] {
        assert!(validate_bridge_key(buruk).is_err(), "berulang: {buruk}");
    }
}

#[test]
fn kunci_pola_berurutan_ditolak() {
    for buruk in [
        "abcdefghijklmnopqrstuvwxyzabcdef",
        "semar_mandor_0123456789abcdef0123456789abcdef0123456789abcdef0123456789abcdef",
    ] {
        assert!(validate_bridge_key(buruk).is_err(), "berurutan: {buruk}");
    }
}

#[test]
fn kunci_contoh_dokumentasi_ditolak() {
    for buruk in [
        "semar_mandor_0000000000000000000000000000000000000000000000000000000000000000",
        "example-token-1234567890abcdefghij",
        "changeme-changeme-changeme-123456",
    ] {
        let err = validate_bridge_key(buruk).unwrap_err();
        assert!(!err.contains(buruk));
    }
}

#[test]
fn berkas_token_menang_atas_env() {
    assert_eq!(
        pilih_kunci(Some(KUNCI_KUAT.into()), Some(KUNCI_LAMA.into())).as_deref(),
        Some(KUNCI_KUAT)
    );
    assert_eq!(
        pilih_kunci(None, Some(KUNCI_LAMA.into())).as_deref(),
        Some(KUNCI_LAMA)
    );
    // Berkas kosong tidak jatuh kembali ke env: fail-closed.
    assert_eq!(
        pilih_kunci(Some("  \n".into()), Some(KUNCI_LAMA.into())).as_deref(),
        Some("")
    );
    assert!(validate_bridge_key("").is_err());
}

#[test]
fn permintaan_memuat_versi_id_dan_anggaran_tanpa_kunci() {
    let req = request().with_anggaran(AnggaranTugas::baru(5, 1, 30).unwrap());
    let json = req.to_json();
    assert!(json.contains(&format!("\"versi_protokol\":{PROTOCOL_VERSION}")));
    assert!(json.contains("\"id_tugas\":\"tugas-uji-1\""));
    assert!(json.contains("\"sisa_langkah\":5"));
    assert!(json.contains("\"sisa_berisiko\":1"));
    assert!(json.contains("\"sisa_waktu_detik\":30"));
    assert!(json.contains("\"max_steps\":5"));
    assert!(!json.contains(KUNCI_KUAT));
    assert!(!json.contains("semar_mandor_"));
}

#[test]
fn anggaran_dan_id_tugas_di_luar_batas_ditolak() {
    // Batas perintah Bos 31 Des: maks 8 langkah dan maks 8
    // langkah berisiko (sebelumnya berisiko maks 2, jadi
    // baru(8, 3, 60) dulu ditolak; sekarang sah). Di atas 8
    // tetap ditolak untuk keduanya.
    assert!(AnggaranTugas::baru(0, 0, 60).is_err());
    assert!(AnggaranTugas::baru(9, 0, 60).is_err());
    assert!(AnggaranTugas::baru(8, 9, 60).is_err());
    assert!(AnggaranTugas::baru(8, 8, 0).is_err());
    assert!(AnggaranTugas::baru(8, 8, 61).is_err());
    assert!(AnggaranTugas::baru(8, 8, 60).is_ok());
    assert!(AnggaranTugas::baru(8, 3, 60).is_ok());
    assert!(request().with_id_tugas("id dengan spasi").is_err());
    assert!(request().with_id_tugas("").is_err());
}

#[test]
fn ringkasan_kegagalan_tertutup_dan_berlabel() {
    let ringkasan = RingkasanKegagalan::baru(2, "verifikasi_gagal", &["dialog_terbuka"]).unwrap();
    let req = request().with_ringkasan_kegagalan(ringkasan);
    let json = req.to_json_laporan_kegagalan().unwrap();
    assert!(json.contains("\"jenis\":\"laporan_kegagalan\""));
    assert!(json.contains("\"sumber\":\"observasi_tak_tepercaya\""));
    assert!(json.contains("\"untuk\":\"laporan_kegagalan_bukan_replan\""));
    assert!(!json.contains("cek status"), "tujuan tidak dikirim ulang");
    // Teks bebas tidak bisa masuk: bukan isi layar mentah.
    assert!(RingkasanKegagalan::baru(1, "isi layar: rahasia", &[]).is_err());
    assert!(RingkasanKegagalan::baru(1, "timeout", &["judul jendela bebas"]).is_err());
    assert!(RingkasanKegagalan::baru(0, "timeout", &[]).is_err());
    assert!(request().to_json_laporan_kegagalan().is_err());
}

#[test]
fn tujuan_memuat_kunci_penghubung_ditolak_tanpa_menggemakan() {
    let tujuan = format!("pakai kunci {KUNCI_KUAT} untuk login");
    let err = PlanRequest::new(&tujuan, &BTreeSet::new()).unwrap_err();
    assert!(!err.contains(KUNCI_KUAT));
    assert!(!err.contains("9f2c41a8"));
}

#[test]
fn kunci_cocok_diterima_dan_kunci_mentah_tidak_dikirim() {
    let mock = spawn_mock(
        1,
        KUNCI_KUAT,
        None,
        200,
        r#"{"summary":"siap","steps":["status"]}"#,
        KUNCI_KUAT,
    );
    let planner = HttpPlanner::new(config(mock.port, KUNCI_KUAT));
    let plan = planner.plan(&request()).unwrap();
    assert_eq!(plan.steps, vec!["status".to_string()]);
    let seen = mock.seen.lock().unwrap().join("\n");
    assert!(seen.contains("X-Mandor-Auth:"), "header HMAC ada");
    assert!(!seen.contains(KUNCI_KUAT), "kunci mentah tidak dikirim");
    assert!(seen.contains("\"versi_protokol\":3"), "{seen}");
    assert!(seen.contains("\"tingkat_model\":\"kecil\""), "{seen}");
    assert!(seen.contains("\"id_tugas\":\"tugas-uji-1\""));
    assert!(!planner.auth_terkunci());
}

#[test]
fn kunci_salah_fail_closed_tanpa_mencoba_lagi() {
    // Bridge membuktikan kunci lain: SEMAR menolak sebelum tujuan
    // dikirim, lalu berhenti mencoba sama sekali.
    let mock = spawn_mock(1, KUNCI_LAIN, None, 200, "{}", KUNCI_LAIN);
    let planner = HttpPlanner::new(config(mock.port, KUNCI_KUAT));
    let err = planner.plan(&request()).unwrap_err();
    assert!(err.contains(KODE_AUTH_DITOLAK), "{err}");
    assert!(err.contains("kunci tidak cocok"), "{err}");
    assert!(!err.contains(KUNCI_KUAT));
    assert!(planner.auth_terkunci());
    let sebelum = mock.seen.lock().unwrap().len();
    let err2 = planner.plan(&request()).unwrap_err();
    assert!(err2.contains(KODE_AUTH_DITOLAK), "{err2}");
    assert_eq!(
        mock.seen.lock().unwrap().len(),
        sebelum,
        "percobaan kedua tidak menghubungi bridge"
    );
    // Tujuan tidak pernah terkirim: hanya hello yang terlihat.
    let seen = mock.seen.lock().unwrap().join("\n");
    assert!(!seen.contains("cek status"));
}

#[test]
fn rotasi_proof_next_diterima_semar_kunci_baru() {
    // Jendela rotasi: proof current kunci lama, proof-next kunci
    // baru yang dipegang SEMAR.
    let mock = spawn_mock(
        1,
        KUNCI_LAMA,
        Some(KUNCI_KUAT),
        200,
        r#"{"summary":"siap","steps":["status"]}"#,
        KUNCI_KUAT,
    );
    let planner = HttpPlanner::new(config(mock.port, KUNCI_KUAT));
    assert!(planner.plan(&request()).is_ok());
}

#[test]
fn tolak_401_bridge_fail_closed() {
    let mock = spawn_mock(
        1,
        KUNCI_KUAT,
        None,
        401,
        r#"{"error":"kunci tidak cocok","kode":"auth_ditolak"}"#,
        KUNCI_KUAT,
    );
    let planner = HttpPlanner::new(config(mock.port, KUNCI_KUAT));
    let err = planner.plan(&request()).unwrap_err();
    assert!(err.contains(KODE_AUTH_DITOLAK), "{err}");
    assert!(planner.auth_terkunci());
}

#[test]
fn versi_tak_dikenal_dibedakan_dan_tidak_mengunci() {
    let mock = spawn_mock(
        2,
        KUNCI_KUAT,
        None,
        426,
        r#"{"error":"versi","kode":"versi_tak_dikenal"}"#,
        KUNCI_KUAT,
    );
    let planner = HttpPlanner::new(config(mock.port, KUNCI_KUAT));
    let err = planner.plan(&request()).unwrap_err();
    assert!(err.contains(KODE_VERSI_TAK_DIKENAL), "{err}");
    assert!(!planner.auth_terkunci());
    // Tidak terkunci: percobaan berikutnya benar-benar menghubungi.
    let sebelum = mock.seen.lock().unwrap().len();
    assert!(planner.plan(&request()).is_err());
    assert!(mock.seen.lock().unwrap().len() > sebelum);
}

#[test]
fn tolak_isi_dibedakan_dari_auth_dan_tidak_mengunci() {
    let mock = spawn_mock(
        1,
        KUNCI_KUAT,
        None,
        400,
        r#"{"error":"anggaran","kode":"isi_ditolak"}"#,
        KUNCI_KUAT,
    );
    let planner = HttpPlanner::new(config(mock.port, KUNCI_KUAT));
    let err = planner.plan(&request()).unwrap_err();
    assert!(err.contains(KODE_ISI_DITOLAK), "{err}");
    assert!(!err.contains(KODE_AUTH_DITOLAK));
    assert!(!planner.auth_terkunci());
}

#[test]
fn laporan_kegagalan_tanda_terima_saja() {
    let mock = spawn_mock(
        1,
        KUNCI_KUAT,
        None,
        200,
        r#"{"ok":true,"diterima":true,"id_tugas":"tugas-uji-1"}"#,
        KUNCI_KUAT,
    );
    let planner = HttpPlanner::new(config(mock.port, KUNCI_KUAT));
    let req = request().with_ringkasan_kegagalan(
        RingkasanKegagalan::baru(1, "elemen_hilang", &["tidak_ada_perubahan"]).unwrap(),
    );
    let pesan = planner.laporkan_kegagalan(&temp_engine(), &req).unwrap();
    assert!(pesan.contains("tidak ada langkah pengganti"));
    let seen = mock.seen.lock().unwrap().join("\n");
    assert!(seen.contains("observasi_tak_tepercaya"));
    assert!(!seen.contains(KUNCI_KUAT));
}

#[test]
fn laporan_kegagalan_balasan_langkah_pengganti_ditolak() {
    let mock = spawn_mock(
        1,
        KUNCI_KUAT,
        None,
        200,
        r#"{"ok":true,"diterima":true,"id_tugas":"tugas-uji-1","steps":["status"]}"#,
        KUNCI_KUAT,
    );
    let planner = HttpPlanner::new(config(mock.port, KUNCI_KUAT));
    let req =
        request().with_ringkasan_kegagalan(RingkasanKegagalan::baru(1, "timeout", &[]).unwrap());
    let err = planner
        .laporkan_kegagalan(&temp_engine(), &req)
        .unwrap_err();
    assert!(err.contains(KODE_ISI_DITOLAK), "{err}");
}

#[test]
fn reset_auth_lock_eksplisit_membuka_lagi() {
    let mock = spawn_mock(2, KUNCI_LAIN, None, 200, "{}", KUNCI_LAIN);
    let planner = HttpPlanner::new(config(mock.port, KUNCI_KUAT));
    assert!(planner.plan(&request()).is_err());
    assert!(planner.auth_terkunci());
    planner.reset_auth_lock();
    assert!(!planner.auth_terkunci());
    let sebelum = mock.seen.lock().unwrap().len();
    assert!(planner.plan(&request()).is_err());
    assert!(
        mock.seen.lock().unwrap().len() > sebelum,
        "sesudah reset eksplisit SEMAR mencoba lagi"
    );
}

fn temp_engine() -> Engine {
    let dir = std::env::temp_dir().join(format!(
        "semar-bridge-laporan-{}-{}",
        std::process::id(),
        semar::sha256::random_hex(6)
    ));
    std::fs::create_dir_all(&dir).unwrap();
    Engine::new(
        Sandbox::open(&dir).unwrap(),
        BTreeMap::new(),
        Box::new(NoopLauncher),
    )
    .unwrap()
}

struct NoopLauncher;
impl Launcher for NoopLauncher {
    fn launch_app(&self, _path: &std::path::Path, _args: &[String]) -> Result<(), String> {
        Ok(())
    }
    fn open_url(&self, _url: &str) -> Result<(), String> {
        Ok(())
    }
}

#[test]
fn perintah_lokal_tetap_jalan_sesudah_fail_closed() {
    let mock = spawn_mock(1, KUNCI_LAIN, None, 200, "{}", KUNCI_LAIN);
    let planner = HttpPlanner::new(config(mock.port, KUNCI_KUAT));
    assert!(planner.plan(&request()).is_err());
    assert!(planner.auth_terkunci());

    let dir = std::env::temp_dir().join(format!(
        "semar-bridge-auth-{}-{}",
        std::process::id(),
        semar::sha256::random_hex(6)
    ));
    std::fs::create_dir(&dir).unwrap();
    let sandbox = Sandbox::open(&dir).unwrap();
    let mut apps = BTreeMap::new();
    apps.insert(
        "contoh".to_string(),
        AllowApp {
            path: PathBuf::from("/bin/true"),
            args: Vec::new(),
        },
    );
    let engine = Engine::new(sandbox, apps, Box::new(NoopLauncher)).unwrap();
    let outcome = engine.handle_command("status");
    assert!(!outcome.failed, "perintah lokal jalan: {}", outcome.message);
    assert!(!outcome.message.contains(KUNCI_KUAT));
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn corpus_rahasia_sintetis_tidak_bocor_ke_keluaran() {
    let corpus = [KUNCI_KUAT, KUNCI_LAIN, KUNCI_LAMA];
    let cfg = config(8791, KUNCI_KUAT);
    let debug = format!("{cfg:?}");
    let json = request().to_json();
    let mut keluaran = vec![debug, json];
    for buruk in corpus {
        if let Err(err) = validate_bridge_key(&format!("{buruk}example")) {
            keluaran.push(err);
        }
    }
    let mock = spawn_mock(1, KUNCI_LAIN, None, 200, "{}", KUNCI_LAIN);
    let planner = HttpPlanner::new(config(mock.port, KUNCI_KUAT));
    keluaran.push(planner.plan(&request()).unwrap_err());
    keluaran.push(planner.plan(&request()).unwrap_err());
    for teks in &keluaran {
        for rahasia in corpus {
            assert!(!teks.contains(rahasia), "rahasia bocor ke: {teks}");
        }
    }
}
