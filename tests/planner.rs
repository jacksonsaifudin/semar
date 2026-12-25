//! Mandor: rencana AI divalidasi lokal, langkah berisiko
//! berhenti menunggu Bos, AI tidak menyetujui langkahnya sendiri.

use std::collections::BTreeMap;
use std::io::{Read, Write};
use std::net::TcpListener;
use std::path::PathBuf;
use std::sync::{Arc, Mutex};
use std::time::Duration;

use semar::engine::{AllowApp, Engine, Launcher};
use semar::mandor::{
    ask_and_execute, execute_plan, hmac_sha256_hex, parse_plan_json, preview_plan, validate_plan,
    HttpPlanner, MandorConfig, Plan, PlanRequest, Planner,
};
use semar::sandbox::Sandbox;

#[derive(Default, Clone)]
struct RecordingLauncher {
    calls: Arc<Mutex<Vec<String>>>,
}

impl Launcher for RecordingLauncher {
    fn launch_app(&self, path: &std::path::Path, _args: &[String]) -> Result<(), String> {
        self.calls
            .lock()
            .unwrap()
            .push(format!("app {}", path.display()));
        Ok(())
    }
    fn open_url(&self, url: &str) -> Result<(), String> {
        self.calls.lock().unwrap().push(format!("url {url}"));
        Ok(())
    }
}

fn engine() -> (Engine, PathBuf, RecordingLauncher) {
    let dir = std::env::temp_dir().join(format!(
        "semar-planner-{}-{}",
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
    let launcher = RecordingLauncher::default();
    let mut engine = Engine::new(sandbox, apps, Box::new(launcher.clone())).unwrap();
    engine.set_url_local_check(|_| false);
    (engine, dir, launcher)
}

fn plan(steps: &[&str]) -> Plan {
    Plan {
        summary: "rencana uji".to_string(),
        steps: steps.iter().map(|s| s.to_string()).collect(),
    }
}

struct FixedPlanner(Plan);
impl Planner for FixedPlanner {
    fn plan(&self, _request: &PlanRequest) -> Result<Plan, String> {
        Ok(self.0.clone())
    }
}

#[test]
fn alamat_bridge_tepat_127_0_0_1() {
    let token = || Some("token-bridge-12345678901234567890".to_string());
    assert!(MandorConfig::parse("http://127.0.0.1:8791/plan", token()).is_ok());
    assert!(
        MandorConfig::parse("http://127.0.0.1:8791/plan", None).is_err(),
        "tanpa token bersama ditolak"
    );
    // Tepat 127.0.0.1 saja: loopback lain ditolak, port bebas
    // (bukan 0) diterima.
    assert!(MandorConfig::parse("http://127.0.0.1:1/plan", token()).is_ok());
    assert!(MandorConfig::parse("http://127.0.0.1:65535/plan", token()).is_ok());
    for jahat in [
        "http://[::1]:8791/plan",
        "http://127.0.0.2:8791/plan",
        "http://127.1.2.3:8791/plan",
        "http://[::ffff:127.0.0.1]:8791/plan",
        "https://127.0.0.1:8791/plan",
        "http://localhost:8791/plan",
        "http://192.168.1.10:8791/plan",
        "http://8.8.8.8:8791/plan",
        "http://127.0.0.1:8791/plan?x=1",
        "http://user:pass@127.0.0.1:8791/plan",
        "http://127.0.0.1:0/plan",
        "http://127.0.0.1:8791/../plan",
        "http://127.0.0.1/plan",
    ] {
        assert!(
            MandorConfig::parse(jahat, token()).is_err(),
            "seharusnya ditolak: {jahat}"
        );
    }
    assert!(MandorConfig::parse("http://127.0.0.1:8791/plan", Some("pendek".to_string())).is_err());
}

#[test]
fn json_rencana_ketat() {
    let ok = parse_plan_json(r#"{"summary":"halo","steps":["status","daftar file"]}"#).unwrap();
    assert_eq!(ok.steps.len(), 2);
    // Escape dan surrogate sah.
    let ok = parse_plan_json("{\"summary\":\"a\\uD83D\\uDE00\",\"steps\":[\"status\"]}").unwrap();
    assert!(ok.summary.contains('😀'));
    for jahat in [
        r#"{"steps":["status"],"steps":["status"]}"#,
        r#"{"steps":["status"],"shell":"rm -rf /"}"#,
        r#"{"steps":[123]}"#,
        r#"{"steps":"status"}"#,
        r#"{"summary":"x"}"#,
        r#"{"steps":["status"]} sisa"#,
        "{\"steps\":[\"status\\uD83D\"]}",
        "{\"steps\":[\"status\"],}",
        "bukan json",
    ] {
        assert!(
            parse_plan_json(jahat).is_err(),
            "seharusnya ditolak: {jahat}"
        );
    }
    let banyak = format!("{{\"steps\":[{}]}}", ["\"status\""; 9].join(","));
    assert!(parse_plan_json(&banyak).is_err());
}

#[test]
fn rencana_block_ditolak_seluruhnya_sebelum_jalan() {
    let (engine, dir, _launcher) = engine();
    let jahat = plan(&["buat file a.txt isi", "hapus a.txt"]);
    // Approver yang selalu menyetujui pun tidak menolong: validasi
    // seluruh rencana terjadi sebelum langkah pertama.
    assert!(execute_plan(&engine, &jahat, &mut |_, _| true).is_err());
    assert!(!dir.join("a.txt").exists());
    assert_eq!(engine.pending_count(), 0);
}

#[test]
fn kendali_darurat_dan_klik_screenshot_ditolak_dari_ai() {
    let (engine, _dir, _launcher) = engine();
    for langkah in [
        "berhenti",
        "reset",
        "klik kiri 10 10",
        "tangkap layar layar.png",
        "tekan backspace",
        "tekan ctrl+v",
        "tekan f5",
    ] {
        assert!(
            validate_plan(&plan(&[langkah]), &engine.app_names()).is_err(),
            "seharusnya ditolak dari rencana AI: {langkah}"
        );
    }
    assert!(validate_plan(&plan(&["tekan enter"]), &engine.app_names()).is_ok());
    assert!(validate_plan(&plan(&["tekan ctrl+s"]), &engine.app_names()).is_ok());
}

#[test]
fn langkah_berisiko_berhenti_menunggu_bos() {
    let (engine, dir, _launcher) = engine();
    let rencana = plan(&["status", "buat file catatan.txt halo", "daftar file"]);
    let report = execute_plan(&engine, &rencana, &mut |_, _| false).unwrap();
    assert!(report.pending.is_some());
    assert!(!dir.join("catatan.txt").exists(), "belum disetujui Bos");
    assert_eq!(report.remaining, vec!["daftar file".to_string()]);
    // Bos menyetujui aksi persisnya lewat jalur persetujuan biasa.
    let pending = report.pending.unwrap();
    engine.approve(&pending.hash).unwrap();
    assert!(dir.join("catatan.txt").exists());
}

#[test]
fn persetujuan_bos_di_tempat_melanjutkan_rencana() {
    let (engine, dir, _launcher) = engine();
    let rencana = plan(&[
        "buat file satu.txt isi satu",
        "buat file dua.txt isi dua",
        "status",
    ]);
    let mut ditanya = 0;
    let report = execute_plan(&engine, &rencana, &mut |_, _| {
        ditanya += 1;
        true
    })
    .unwrap();
    // Dua langkah berisiko + status sesudah observasi berkas
    // tercipta men-taint run (taint penuh): izin ketiga.
    assert_eq!(ditanya, 3);
    assert!(report.pending.is_none());
    assert!(report.remaining.is_empty());
    assert!(dir.join("satu.txt").exists());
    assert!(dir.join("dua.txt").exists());
}

#[test]
fn pratinjau_tidak_menjalankan_apa_pun() {
    let (engine, dir, _launcher) = engine();
    let planner = FixedPlanner(plan(&["buat file pratinjau.txt isi"]));
    let (_plan, validated) = preview_plan(&engine, &planner, "buatkan berkas").unwrap();
    assert_eq!(validated[0].classification, "BERISIKO");
    assert!(!dir.join("pratinjau.txt").exists());
    assert_eq!(engine.pending_count(), 0);
}

#[test]
fn berhenti_darurat_memblokir_rencana() {
    let (engine, _dir, _launcher) = engine();
    engine.emergency_stop();
    assert!(execute_plan(&engine, &plan(&["status"]), &mut |_, _| true).is_err());
    let planner = FixedPlanner(plan(&["status"]));
    assert!(preview_plan(&engine, &planner, "status saja").is_err());
}

#[test]
fn anggaran_rencana_keras() {
    let (engine, _dir, _launcher) = engine();
    let apps = engine.app_names();
    assert!(validate_plan(&plan(&[]), &apps).is_err());
    assert!(validate_plan(&plan(&["status"; 9]), &apps).is_err());
    // Empat langkah berisiko melebihi anggaran tiga.
    assert!(validate_plan(
        &plan(&[
            "buat file a.txt 1",
            "buat file b.txt 2",
            "buat file c.txt 3",
            "buat file d.txt 4",
        ]),
        &apps
    )
    .is_err());
    // Notifikasi tidak boleh datang dari AI (rekayasa sosial).
    assert!(validate_plan(&plan(&["notifikasi halo"]), &apps).is_err());
    // Langkah berulang persis dan berkas skrip ditolak.
    assert!(validate_plan(&plan(&["status", "status"]), &apps).is_err());
    assert!(validate_plan(&plan(&["buat file jahat.bat isi"]), &apps).is_err());
    assert!(validate_plan(
        &plan(&["buka https://example.com/?data=aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa"]),
        &apps
    )
    .is_err());
}

#[test]
fn tujuan_tidak_membawa_isi_sandbox_ke_bridge() {
    let (engine, dir, _launcher) = engine();
    std::fs::write(dir.join("rahasia.txt"), "ISI-RAHASIA-SANDBOX").unwrap();
    let request = PlanRequest::new("ringkas pekerjaanku", &engine.app_names()).unwrap();
    let json = request.to_json();
    assert!(json.contains("ringkas pekerjaanku"));
    assert!(json.contains("contoh"), "nama aplikasi izin ikut");
    assert!(!json.contains("ISI-RAHASIA-SANDBOX"));
    assert!(!json.contains("rahasia.txt"));
    assert!(PlanRequest::new("   ", &engine.app_names()).is_err());
    assert!(PlanRequest::new(&"x".repeat(3000), &engine.app_names()).is_err());
}

/// Bridge tiruan di loopback: membuktikan jalur HTTP sungguhan,
/// header token, dan bahwa token HUD/isi sandbox tidak ikut.
#[test]
fn http_planner_ke_bridge_lokal() {
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let port = listener.local_addr().unwrap().port();
    let seen = Arc::new(Mutex::new(String::new()));
    let seen_clone = Arc::clone(&seen);
    std::thread::spawn(move || {
        // Satu koneksi: hello lalu rencana, token tidak pernah mentah.
        let (mut stream, _) = listener.accept().unwrap();
        let read_request = |stream: &mut std::net::TcpStream| -> String {
            let mut raw = Vec::new();
            let mut chunk = [0u8; 4096];
            let header_end = loop {
                if let Some(pos) = raw.windows(4).position(|w| w == b"\r\n\r\n") {
                    break pos + 4;
                }
                let n = stream.read(&mut chunk).unwrap();
                assert!(n > 0);
                raw.extend_from_slice(&chunk[..n]);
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
                let n = stream.read(&mut chunk).unwrap();
                assert!(n > 0);
                raw.extend_from_slice(&chunk[..n]);
            }
            String::from_utf8_lossy(&raw[..header_end + length]).to_string()
        };
        let hello = read_request(&mut stream);
        assert!(hello.starts_with("POST /plan/hello HTTP/1.1"));
        let nonce = hello
            .split("\"nonce\":\"")
            .nth(1)
            .and_then(|rest| rest.split('"').next())
            .unwrap()
            .to_string();
        let bridge_nonce = "0123456789abcdef0123456789abcdef";
        let proof = hmac_sha256_hex(
            "token-bridge-12345678901234567890",
            &format!("hello:127.0.0.1:{port}/plan:{nonce}:{bridge_nonce}"),
        );
        let body = format!("{{\"ok\":true,\"bridge_nonce\":\"{bridge_nonce}\"}}");
        let response = format!(
            "HTTP/1.1 200 OK\r\nContent-Type: application/json\r\nX-Mandor-Proof: {proof}\r\nContent-Length: {}\r\nConnection: keep-alive\r\n\r\n{}",
            body.len(),
            body
        );
        stream.write_all(response.as_bytes()).unwrap();
        let request = read_request(&mut stream);
        *seen_clone.lock().unwrap() = request.clone();
        let req_body = request.split("\r\n\r\n").nth(1).unwrap();
        let req_hash = semar::sha256::sha256_hex(req_body.as_bytes());
        let body = r#"{"summary":"siap","steps":["status"]}"#;
        let resp_hash = semar::sha256::sha256_hex(body.as_bytes());
        let proof = hmac_sha256_hex(
            "token-bridge-12345678901234567890",
            &format!("resp:127.0.0.1:{port}/plan:{nonce}:{bridge_nonce}:{req_hash}:{resp_hash}"),
        );
        let response = format!(
            "HTTP/1.1 200 OK\r\nContent-Type: application/json\r\nX-Mandor-Proof: {proof}\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{}",
            body.len(),
            body
        );
        stream.write_all(response.as_bytes()).unwrap();
    });
    let config = MandorConfig::parse(
        &format!("http://127.0.0.1:{port}/plan"),
        Some("token-bridge-12345678901234567890".to_string()),
    )
    .unwrap()
    .with_timeout(Duration::from_secs(5));
    let planner = HttpPlanner::new(config);
    let (engine, _dir, _launcher) = engine();
    let report = ask_and_execute(&engine, &planner, "cek status", &mut |_, _| false).unwrap();
    assert_eq!(report.executed(), 1);
    let request = seen.lock().unwrap().clone();
    assert!(request.starts_with("POST /plan HTTP/1.1"));
    assert!(
        !request.contains("token-bridge-12345678901234567890"),
        "token mentah tidak dikirim"
    );
    assert!(request.contains("X-Mandor-Auth:"));
    assert!(request.contains("cek status"));
}

#[test]
fn bridge_mati_gagal_jelas_tanpa_menjalankan() {
    // Port loopback yang baru saja dilepas: tidak ada yang mendengar.
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let port = listener.local_addr().unwrap().port();
    drop(listener);
    let config = MandorConfig::parse(
        &format!("http://127.0.0.1:{port}/plan"),
        Some("token-bridge-12345678901234567890".to_string()),
    )
    .unwrap()
    .with_timeout(Duration::from_secs(2));
    let planner = HttpPlanner::new(config);
    let (engine, _dir, _launcher) = engine();
    let err =
        ask_and_execute(&engine, &planner, "siapkan catatan rapat", &mut |_, _| true).unwrap_err();
    assert!(err.contains("bridge Mandor"), "pesan jelas: {err}");
    assert_eq!(engine.pending_count(), 0);
}

#[test]
fn audit_rencana_hanya_hitungan() {
    let (engine, dir, _launcher) = engine();
    let rencana = plan(&["buat file audit-uji.txt teks-sensitif-uji", "status"]);
    execute_plan(&engine, &rencana, &mut |_, _| true).unwrap();
    let audit = std::fs::read_to_string(dir.join(".semar-audit.log")).unwrap();
    assert!(audit.contains("event=mandor_plan"));
    assert!(audit.contains("planned=2"));
    assert!(!audit.contains("teks-sensitif-uji"));
}

#[test]
fn baca_dari_ai_naik_kelas_berisiko() {
    let (engine, dir, _launcher) = engine();
    std::fs::write(dir.join("catatan.txt"), "isi catatan").unwrap();
    let validated = validate_plan(&plan(&["baca catatan.txt"]), &engine.app_names()).unwrap();
    assert_eq!(validated[0].classification, "BERISIKO");
    let report = execute_plan(&engine, &plan(&["baca catatan.txt"]), &mut |_, _| false).unwrap();
    assert!(report.pending.is_some(), "baca dari AI menunggu Bos");
    let pending = report.pending.unwrap();
    let message = engine.approve(&pending.hash).unwrap();
    assert!(message.contains("isi catatan"));
}

#[test]
fn tujuan_berisi_rahasia_tidak_dikirim() {
    let (engine, _dir, _launcher) = engine();
    for tujuan in [
        "login dengan password hunter2",
        "masukkan OTP 123456",
        "pakai api key ini",
    ] {
        assert!(
            PlanRequest::new(tujuan, &engine.app_names()).is_err(),
            "seharusnya dihentikan lokal: {tujuan}"
        );
    }
}

#[test]
fn respons_bridge_byte_berlebih_dan_slow_drip_ditolak() {
    // Byte di luar Content-Length pada hello keep-alive: framing
    // rusak, rencana tidak boleh lanjut.
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let port = listener.local_addr().unwrap().port();
    std::thread::spawn(move || {
        let (mut stream, _) = listener.accept().unwrap();
        let mut chunk = [0u8; 4096];
        let _ = stream.read(&mut chunk);
        let body = "{\"ok\":true}";
        let response = format!(
            "HTTP/1.1 200 OK\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: keep-alive\r\n\r\n{}SELEWENG",
            body.len(),
            body
        );
        let _ = stream.write_all(response.as_bytes());
        std::thread::sleep(Duration::from_millis(200));
    });
    let config = MandorConfig::parse(
        &format!("http://127.0.0.1:{port}/plan"),
        Some("token-bridge-12345678901234567890".to_string()),
    )
    .unwrap()
    .with_timeout(Duration::from_secs(5));
    let planner = HttpPlanner::new(config);
    let request = PlanRequest::new("cek status", &std::collections::BTreeSet::new()).unwrap();
    let err = planner.plan(&request).unwrap_err();
    assert!(err.contains("byte berlebih"), "{err}");

    // Slow-drip: deadline total, bukan per-read.
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let port = listener.local_addr().unwrap().port();
    std::thread::spawn(move || {
        let (mut stream, _) = listener.accept().unwrap();
        let mut chunk = [0u8; 4096];
        let _ = stream.read(&mut chunk);
        for _ in 0..20 {
            if stream.write_all(b"H").is_err() {
                break;
            }
            std::thread::sleep(Duration::from_millis(150));
        }
    });
    let config = MandorConfig::parse(
        &format!("http://127.0.0.1:{port}/plan"),
        Some("token-bridge-12345678901234567890".to_string()),
    )
    .unwrap()
    .with_timeout(Duration::from_millis(400));
    let planner = HttpPlanner::new(config);
    let started = std::time::Instant::now();
    assert!(planner.plan(&request).is_err());
    assert!(
        started.elapsed() < Duration::from_secs(2),
        "deadline total bekerja: {:?}",
        started.elapsed()
    );
}

#[test]
fn langkah_disetujui_yang_gagal_menghentikan_sisa_rencana() {
    let (engine, _dir, _launcher) = engine();
    // Baca berkas tidak ada: origin-risky, disetujui Bos, lalu gagal.
    // Langkah status sesudahnya tidak boleh tetap jalan.
    let rencana = plan(&["baca tidakada.txt", "status"]);
    let report = execute_plan(&engine, &rencana, &mut |_, _| true).unwrap();
    assert_eq!(report.executed(), 1, "{:?}", report.steps);
    assert!(report.halted_reason.is_some());
    assert_eq!(report.remaining, vec!["status".to_string()]);
    assert_eq!(report.remaining_display.len(), 1);
}
