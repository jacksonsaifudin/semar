//! Mudah & anti-gagal: aplikasi umum tanpa daftar manual, Otak AI
//! empat penyedia lewat penyedia tiruan lokal, rute panel Otak AI,
//! dan siklus hidup binary (tanpa argumen, kunci yatim, Ctrl+C).

use std::collections::BTreeMap;
use std::io::{Read, Write};
use std::net::TcpListener;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};
use std::time::Duration;

use semar::command::{parse_command, Action};
use semar::engine::{AllowApp, Engine, Launcher};
use semar::mandor::{PlanRequest, Planner};
use semar::otak::{test_connection, CurlTransport, OtakConfig, OtakPlanner, OtakStore, Provider};
use semar::sandbox::Sandbox;
use semar::server::Server;

fn temp_dir(label: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!(
        "semar-mudah-{label}-{}-{}",
        std::process::id(),
        semar::sha256::random_hex(4)
    ));
    std::fs::create_dir_all(&dir).unwrap();
    dir
}

#[derive(Default, Clone)]
struct RecordingLauncher {
    calls: Arc<Mutex<Vec<String>>>,
}

impl Launcher for RecordingLauncher {
    fn launch_app(&self, path: &Path, args: &[String]) -> Result<(), String> {
        self.calls
            .lock()
            .unwrap()
            .push(format!("app {} {:?}", path.display(), args));
        Ok(())
    }
    fn open_url(&self, url: &str) -> Result<(), String> {
        self.calls.lock().unwrap().push(format!("url {url}"));
        Ok(())
    }
}

#[test]
fn aplikasi_umum_dikenali_tanpa_daftar_manual() {
    let kosong: std::collections::BTreeSet<String> = [
        "chrome",
        "edge",
        "notepad",
        "calculator",
        "explorer",
        "word",
        "excel",
        "powerpoint",
        "paint",
        "cmd",
        "powershell",
        "firefox",
    ]
    .iter()
    .map(|s| s.to_string())
    .collect();
    for (command, canonical) in [
        ("buka chrome", "chrome"),
        ("buka google chrome", "chrome"),
        ("buka edge", "edge"),
        ("buka microsoft", "edge"),
        ("buka microsoft edge", "edge"),
        ("buka notepad", "notepad"),
        ("buka kalkulator", "calculator"),
        ("buka calculator", "calculator"),
        ("buka explorer", "explorer"),
        ("buka file explorer", "explorer"),
        ("buka word", "word"),
        ("buka microsoft word", "word"),
        ("buka excel", "excel"),
        ("buka powerpoint", "powerpoint"),
        ("buka paint", "paint"),
        ("buka cmd", "cmd"),
        ("buka powershell", "powershell"),
        ("jalankan kalkulator", "calculator"),
        ("buka aplikasi file explorer", "explorer"),
    ] {
        assert_eq!(
            parse_command(command, &kosong).unwrap(),
            Action::OpenApp {
                name: canonical.to_string()
            }
            .into_run_if_jalankan(command),
            "{command}"
        );
    }
    // Pengaturan masuk akal sebagai halaman pengaturan umum.
    assert!(matches!(
        parse_command("buka pengaturan", &kosong).unwrap(),
        Action::OpenSettings { .. }
    ));
    assert!(matches!(
        parse_command("buka settings", &kosong).unwrap(),
        Action::OpenSettings { .. }
    ));
    assert_eq!(parse_command("status", &kosong).unwrap(), Action::Status);
}

trait IntoRun {
    fn into_run_if_jalankan(self, command: &str) -> Action;
}

impl IntoRun for Action {
    fn into_run_if_jalankan(self, command: &str) -> Action {
        if command.starts_with("jalankan") {
            if let Action::OpenApp { name } = self {
                return Action::RunApp { name };
            }
        }
        self
    }
}

#[test]
fn buka_aplikasi_umum_jalan_di_mesin() {
    let dir = temp_dir("apps");
    let launcher = RecordingLauncher::default();
    let exe = std::env::current_exe().unwrap();
    let mut apps = BTreeMap::new();
    for name in ["chrome", "calculator", "explorer", "word"] {
        apps.insert(
            name.to_string(),
            AllowApp {
                path: exe.clone(),
                args: Vec::new(),
            },
        );
    }
    let engine = Engine::new(
        Sandbox::open(&dir).unwrap(),
        apps,
        Box::new(launcher.clone()),
    )
    .unwrap();
    for command in [
        "buka chrome",
        "buka kalkulator",
        "buka file explorer",
        "buka microsoft word",
        "status",
    ] {
        let out = engine.handle_command(command);
        assert!(!out.failed, "{command}: {}", out.message);
    }
    assert_eq!(launcher.calls.lock().unwrap().len(), 4);
    let _ = std::fs::remove_dir_all(&dir);
}

/// Penyedia tiruan lokal: menangkap permintaan mentah, membalas
/// bentuk persis penyedia yang diminta.
fn mock_provider(provider: Provider) -> (String, Arc<Mutex<Vec<String>>>) {
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let port = listener.local_addr().unwrap().port();
    let captured = Arc::new(Mutex::new(Vec::new()));
    let captured_thread = Arc::clone(&captured);
    std::thread::spawn(move || {
        for stream in listener.incoming() {
            let Ok(mut stream) = stream else { break };
            let mut buf = Vec::new();
            let mut chunk = [0u8; 4096];
            let _ = stream.set_read_timeout(Some(Duration::from_secs(5)));
            loop {
                match stream.read(&mut chunk) {
                    Ok(0) => break,
                    Ok(n) => {
                        buf.extend_from_slice(&chunk[..n]);
                        let text = String::from_utf8_lossy(&buf);
                        if let Some(pos) = text.find("\r\n\r\n") {
                            let head = &text[..pos];
                            let want: usize = head
                                .lines()
                                .find_map(|line| {
                                    line.to_ascii_lowercase()
                                        .strip_prefix("content-length:")
                                        .map(|v| v.trim().parse().unwrap_or(0))
                                })
                                .unwrap_or(0);
                            if buf.len() >= pos + 4 + want {
                                break;
                            }
                        }
                    }
                    Err(_) => break,
                }
            }
            let request = String::from_utf8_lossy(&buf).into_owned();
            let is_models = request.starts_with("GET ");
            captured_thread.lock().unwrap().push(request);
            let body = if is_models {
                "{\"data\":[{\"id\":\"model-tiruan\"}]}".to_string()
            } else if provider == Provider::Claude {
                "{\"content\":[{\"type\":\"text\",\"text\":\"{\\\"summary\\\":\\\"siap\\\",\\\"steps\\\":[\\\"status\\\"]}\"}]}"
                    .to_string()
            } else {
                "{\"choices\":[{\"message\":{\"role\":\"assistant\",\"content\":\"{\\\"summary\\\":\\\"siap\\\",\\\"steps\\\":[\\\"status\\\"]}\"}}]}"
                    .to_string()
            };
            let response = format!(
                "HTTP/1.1 200 OK\r\ncontent-type: application/json\r\ncontent-length: {}\r\nconnection: close\r\n\r\n{}",
                body.len(),
                body
            );
            let _ = stream.write_all(response.as_bytes());
        }
    });
    (format!("http://127.0.0.1:{port}/v1"), captured)
}

#[test]
fn empat_penyedia_format_permintaan_ke_tiruan_lokal() {
    for provider in Provider::all() {
        let (endpoint, captured) = mock_provider(provider);
        let dir = temp_dir("otak");
        let store = Arc::new(OtakStore::new(dir.join("otak.json")));
        let mut config = if provider.needs_account_id() {
            OtakConfig::new_lengkap(
                provider,
                None,
                "kunci-tiruan-999",
                None,
                Some("0123456789abcdef0123456789abcdef"),
            )
            .unwrap()
        } else {
            OtakConfig::new(provider, None, "kunci-tiruan-999").unwrap()
        };
        config.endpoint_override = Some(endpoint.clone());
        // Tes sambungan = POST memanggil model terpilih (bukan GET models).
        let message = test_connection(
            &config,
            &(Arc::new(CurlTransport::default()) as Arc<dyn semar::otak::Transport>),
        )
        .unwrap();
        assert!(message.contains("berhasil"), "{provider:?}: {message}");
        store.save(config).unwrap();
        // Rencana bahasa bebas lewat otak tertanam (curl asli ke
        // tiruan lokal).
        let planner = OtakPlanner::with_transport(
            Arc::clone(&store),
            Arc::new(MockEndpointTransport {
                endpoint: endpoint.clone(),
            }),
        );
        let apps: std::collections::BTreeSet<String> = ["chrome".to_string()].into_iter().collect();
        let request = PlanRequest::new("cek keadaan komputer", &apps).unwrap();
        let plan = planner.plan(&request).unwrap();
        assert_eq!(plan.steps, vec!["status".to_string()], "{provider:?}");

        let requests = captured.lock().unwrap();
        assert_eq!(requests.len(), 2, "{provider:?}: {requests:?}");
        let tes_req = requests[0].to_ascii_lowercase();
        assert!(
            tes_req.starts_with("post "),
            "{provider:?}: tes wajib POST model"
        );
        assert!(
            requests[0].contains(provider.default_model()),
            "{provider:?}: tes wajib memanggil model terpilih"
        );
        let plan_req = &requests[1];
        let plan_lower = plan_req.to_ascii_lowercase();
        match provider {
            Provider::Claude => {
                assert!(
                    plan_lower.contains("x-api-key: kunci-tiruan-999"),
                    "{plan_req}"
                );
                assert!(
                    plan_lower.contains("anthropic-version: 2023-06-01"),
                    "{plan_req}"
                );
                assert!(plan_req.contains("\"system\""), "{plan_req}");
                assert!(plan_req.contains("\"max_tokens\""), "{plan_req}");
                assert!(!plan_lower.contains("authorization:"), "{plan_req}");
            }
            Provider::Gemini => {
                // endpoint_override bukan URL native generateContent,
                // jadi payload wajib OpenAI-compat, bukan native Gemini.
                assert!(
                    plan_lower.contains("authorization: bearer kunci-tiruan-999"),
                    "{plan_req}"
                );
                assert!(plan_req.contains("\"response_format\""), "{plan_req}");
                assert!(plan_req.contains("\"json_schema\""), "{plan_req}");
                assert!(!plan_lower.contains("x-goog-api-key:"), "{plan_req}");
                assert!(!plan_req.contains("systemInstruction"), "{plan_req}");
            }
            Provider::Lokal => {
                // Structured native Ollama /api/chat (pilar 4).
                assert!(plan_req.contains("\"format\":{"), "{plan_req}");
                assert!(plan_req.contains(provider.default_model()), "{plan_req}");
            }
            _ => {
                assert!(
                    plan_lower.contains("authorization: bearer kunci-tiruan-999"),
                    "{plan_req}"
                );
                assert!(plan_req.contains("\"role\":\"system\""), "{plan_req}");
                assert!(plan_req.contains(provider.default_model()), "{plan_req}");
            }
        }
        let _ = std::fs::remove_dir_all(&dir);
    }
}

/// Transport tes yang mengarahkan endpoint ke tiruan lokal tetapi
/// tetap memakai curl asli (kunci lewat stdin).
struct MockEndpointTransport {
    endpoint: String,
}

impl semar::otak::Transport for MockEndpointTransport {
    fn send(&self, spec: &semar::otak::HttpRequestSpec) -> Result<(u16, String), String> {
        let mut redirected = spec.clone();
        redirected.url = self.endpoint.clone();
        CurlTransport::default().send(&redirected)
    }
}

fn post_json(port: u16, token: &str, path: &str, body: &str) -> String {
    let mut stream = std::net::TcpStream::connect(("127.0.0.1", port)).unwrap();
    let request = format!(
        "POST {path} HTTP/1.1\r\nhost: 127.0.0.1:{port}\r\ncontent-type: application/json\r\nx-semar-token: {token}\r\ncontent-length: {}\r\nconnection: close\r\n\r\n{}",
        body.len(),
        body
    );
    stream.write_all(request.as_bytes()).unwrap();
    let mut response = String::new();
    stream.read_to_string(&mut response).unwrap();
    response
}

#[test]
fn rute_panel_otak_simpan_status_hapus_tanpa_menampilkan_kunci() {
    let dir = temp_dir("panel-otak");
    let launcher = RecordingLauncher::default();
    let engine = Arc::new(
        Engine::new(
            Sandbox::open(&dir).unwrap(),
            BTreeMap::new(),
            Box::new(launcher),
        )
        .unwrap(),
    );
    let store = Arc::new(OtakStore::new(dir.join("otak.json")));
    let server = Server::bind_with_otak(engine, store).unwrap();
    let port = server.port();
    let token = server.token().to_string();
    let stop = Arc::new(std::sync::atomic::AtomicBool::new(false));
    let stop_thread = Arc::clone(&stop);
    let handle = std::thread::spawn(move || server.serve_until(stop_thread));

    let status = post_json(port, &token, "/otak/status", "{}");
    assert!(status.contains("\"has_key\":false"), "{status}");
    assert!(status.contains("NVIDIA"), "{status}");

    let saved = post_json(
        port,
        &token,
        "/otak/simpan",
        "{\"provider\":\"nvidia\",\"key\":\"kunci-panel-rahasia\",\"model\":\"\"}",
    );
    assert!(saved.contains("\"has_key\":true"), "{saved}");
    assert!(saved.contains("meta/llama-3.3-70b-instruct"), "{saved}");
    assert!(!saved.contains("z-ai/glm-5.3-flash"), "{saved}");
    assert!(
        !saved.contains("kunci-panel-rahasia"),
        "kunci bocor: {saved}"
    );

    let status = post_json(port, &token, "/otak/status", "{}");
    assert!(status.contains("\"provider\":\"nvidia\""), "{status}");
    assert!(
        !status.contains("kunci-panel-rahasia"),
        "kunci bocor: {status}"
    );

    let deleted = post_json(port, &token, "/otak/hapus", "{}");
    assert!(deleted.contains("\"has_key\":false"), "{deleted}");

    stop.store(true, std::sync::atomic::Ordering::SeqCst);
    let _ = handle.join();
    let _ = std::fs::remove_dir_all(&dir);
}

#[cfg(unix)]
#[test]
fn binary_tanpa_argumen_dan_ctrl_c_bersih_lalu_mulai_lagi() {
    let home = temp_dir("home");
    let bin = env!("CARGO_BIN_EXE_semar");
    let spawn = |home: &Path| {
        std::process::Command::new(bin)
            .env("HOME", home)
            .env("XDG_CONFIG_HOME", home.join(".config"))
            .stdout(std::process::Stdio::piped())
            .stderr(std::process::Stdio::piped())
            .spawn()
            .unwrap()
    };
    let wait_lock = |home: &Path| {
        let lock = home.join("semar-sandbox/.semar-instance.lock/session-token");
        for _ in 0..100 {
            if lock.is_file() {
                return true;
            }
            std::thread::sleep(Duration::from_millis(50));
        }
        false
    };

    // Klik dua kali: tanpa argumen langsung jalan + token sesi ada.
    let first = spawn(&home);
    assert!(wait_lock(&home), "panel/token sesi tidak muncul");
    // Instans hidup kedua (serve eksplisit) ditolak sederhana.
    let second = std::process::Command::new(bin)
        .args(["serve", "--sandbox"])
        .arg(home.join("semar-sandbox"))
        .env("HOME", &home)
        .output()
        .unwrap();
    assert!(!second.status.success());
    let stderr = String::from_utf8_lossy(&second.stderr);
    assert!(stderr.contains("sudah berjalan"), "{stderr}");
    // Ctrl+C: berhenti bersih, kunci + token terhapus.
    let _ = std::process::Command::new("kill")
        .args(["-INT", &first.id().to_string()])
        .status();
    let output = first.wait_with_output().unwrap();
    assert!(
        output.status.success(),
        "Ctrl+C tidak bersih: {}",
        output.status
    );
    // URL panel selalu dicetak sebagai alamat cadangan, juga
    // sesudah browser dibuka otomatis.
    let stdout = String::from_utf8_lossy(&output.stdout);
    assert!(
        stdout.contains("http://127.0.0.1:") && stdout.contains("#token="),
        "URL panel tidak dicetak: {stdout}"
    );
    assert!(
        !home.join("semar-sandbox/.semar-instance.lock").exists(),
        "kunci tertinggal sesudah Ctrl+C"
    );
    // Start sesudah Ctrl+C langsung jalan.
    let mut third = spawn(&home);
    assert!(wait_lock(&home), "start sesudah Ctrl+C gagal");
    // Crash (SIGKILL): kunci yatim dibersihkan start berikutnya.
    let _ = third.kill();
    let _ = third.wait();
    assert!(home.join("semar-sandbox/.semar-instance.lock").exists());
    let mut fourth = spawn(&home);
    assert!(wait_lock(&home), "kunci yatim tidak dibersihkan");
    let _ = std::process::Command::new("kill")
        .args(["-INT", &fourth.id().to_string()])
        .status();
    let _ = fourth.wait();
    let _ = std::fs::remove_dir_all(&home);
}

/// Regresi: `check`/`routing` memakai penemuan aplikasi umum yang
/// sama dengan serve. Aplikasi umum yang terpasang di PATH tidak
/// boleh KLARIFIKASI palsu hanya karena --allow-app tidak diketik.
#[cfg(unix)]
#[test]
fn check_dan_routing_menemukan_aplikasi_umum_di_path() {
    use std::os::unix::fs::PermissionsExt;

    let bin_dir = temp_dir("path-apps");
    // Nama biner Linux yang dicari penemuan aplikasi umum:
    // chrome -> google-chrome, notepad -> gnome-text-editor,
    // microsoft (edge) -> microsoft-edge.
    for name in ["google-chrome", "gnome-text-editor", "microsoft-edge"] {
        let path = bin_dir.join(name);
        std::fs::write(&path, "#!/bin/sh\nexit 0\n").unwrap();
        std::fs::set_permissions(&path, std::fs::Permissions::from_mode(0o755)).unwrap();
    }
    let path_var = format!(
        "{}:{}",
        bin_dir.display(),
        std::env::var("PATH").unwrap_or_default()
    );
    let bin = env!("CARGO_BIN_EXE_semar");
    for command in ["buka chrome", "buka notepad", "buka microsoft"] {
        let check = std::process::Command::new(bin)
            .arg("check")
            .args(command.split_whitespace())
            .env("PATH", &path_var)
            .output()
            .unwrap();
        let stdout = String::from_utf8_lossy(&check.stdout);
        assert_eq!(check.status.code(), Some(0), "{command}: {stdout}");
        assert!(stdout.contains("SEPELE"), "{command}: {stdout}");
        assert!(!stdout.contains("KLARIFIKASI"), "{command}: {stdout}");

        let routing = std::process::Command::new(bin)
            .arg("routing")
            .args(command.split_whitespace())
            .env("PATH", &path_var)
            .output()
            .unwrap();
        let stdout = String::from_utf8_lossy(&routing.stdout);
        assert!(routing.status.success(), "{command}: {stdout}");
        assert!(
            stdout.contains("route=lokal_katalog"),
            "{command}: {stdout}"
        );
        assert!(stdout.contains("panggilan_ai=0"), "{command}: {stdout}");
    }
    let _ = std::fs::remove_dir_all(&bin_dir);
}
