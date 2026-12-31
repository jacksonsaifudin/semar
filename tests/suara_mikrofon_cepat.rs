//! Regresi uji laptop v0.8.0: suara SEMAR hilang, mikrofon
//! always-on hilang, NVIDIA lama, dan SEMAR sempat tidak
//! merespons sama sekali. Akar suara/mikrofon: perampingan
//! panel membuang penugasan privacyOn dari data server sehingga
//! macet true. Tes ini mengunci perbaikan ketiganya plus
//! anti-menggantung dengan penyedia tiruan menggantung total.

use std::collections::BTreeSet;
use std::path::PathBuf;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::Arc;
use std::time::{Duration, Instant};

use semar::mandor::{PlanRequest, Planner};
use semar::otak::{
    build_request, compact_plan_prompt, CurlTransport, HttpRequestSpec, OtakConfig, OtakPlanner,
    OtakStore, Provider, Transport, ATTEMPT_TIMEOUT, PATCH_MAX_TOKENS, PLAN_DEADLINE,
    PLAN_MAX_TOKENS,
};

fn panel() -> &'static str {
    include_str!("../src/server.rs")
}

#[test]
fn panel_privasi_dari_server_sebelum_early_return() {
    let src = panel();
    let assign = src
        .find("privacyOn = !!data.privacy.on;")
        .expect("privacyOn wajib diisi dari data.privacy server");
    let render = src.find("function renderLoopPanel").unwrap();
    let early = src[render..]
        .find("if (!el || !data.loop_status) return;")
        .map(|i| render + i)
        .unwrap();
    assert!(
        assign > render && assign < early,
        "penugasan privacyOn wajib di renderLoopPanel sebelum early-return"
    );
    assert!(src.contains("privacyKnown = true;"));
    // Id panel yang dipakai JS wajib ada di HTML.
    for id in [
        "id=\"mic\"",
        "id=\"mic-indicator\"",
        "id=\"mic-label\"",
        "id=\"avatar-subtitle\"",
        "id=\"voice-status\"",
        "id=\"command\"",
        "id=\"send\"",
        "id=\"otak-provider\"",
        "id=\"otak-key\"",
    ] {
        assert!(src.contains(id), "panel wajib memuat {id}");
    }
}

#[test]
fn panel_suara_tidak_pernah_diam() {
    let src = panel();
    // Pemilih suara berskor: selalu ada suara terpilih selama
    // browser punya suara, pria Indonesia diutamakan.
    assert!(src.contains("function pickIndonesianVoice()"));
    assert!(src.contains("skorSuaraSemar"));
    assert!(src.contains("return terbaik;"));
    // Privasi tanpa suara lokal: subtitle + status jujur.
    assert!(src.contains("suara tidak bunyi: mode privasi nyala"));
    // Cek privasi sebelum cancel ucapan lama.
    let speak = src.find("function speakAloud").unwrap();
    let check = src[speak..].find("if (!voice)").unwrap() + speak;
    let cancel = src[speak..]
        .find("window.speechSynthesis.cancel();")
        .unwrap()
        + speak;
    assert!(check < cancel, "cek privasi wajib sebelum cancel");
    // Galat jaringan bersuara, bukan diam.
    assert!(src.contains("Maaf, Bos. "));
}

#[test]
fn panel_mikrofon_always_on_restart_sendiri() {
    let src = panel();
    for needle in [
        "var micAlways = true;",
        "semar.mic.always",
        "semar.voice.cloud.v2",
        "function maybeAutoMic()",
        "function scheduleMicRestart(delay)",
        "window.addEventListener('focus'",
        "visibilitychange",
        "Berhenti Dengar",
        "Mulai Dengar",
        "Izinkan mikrofon sekali",
        "scheduleMicRestart(SPEAK_GUARD_MS)", // sesudah jeda pengaman gema
        "micBackoff = Math.min(5000",         // sesudah galat, backoff
    ] {
        assert!(src.contains(needle), "panel wajib memuat {needle}");
    }
    // Tombol bukan lagi gerbang tiap kali bicara.
    assert!(src.contains(">Mulai Dengar<"));
    // Izin mikrofon granted bukan konfirmasi cloud: tidak ada
    // auto-konfirmasi lewat permissions.query; hanya klik Bos.
    assert!(
        !src.contains("navigator.permissions.query"),
        "permissions.query tidak boleh mengonfirmasi cloud diam-diam"
    );
}

#[test]
fn panel_pengakuan_seketika_dan_watchdog() {
    let src = panel();
    for needle in [
        "Siap, Bos. Perintah diterima, saya kerjakan…",
        "Siap, Bos, saya kerjakan.",
        "SEMAR bekerja… ",
        "guru kepintaran lambat, masih menunggu… ",
        "AbortController",
        "100000",
        "belum menjawab dalam 100 detik",
        "jangan ulangi perintah yang sama",
    ] {
        assert!(src.contains(needle), "panel wajib memuat {needle}");
    }
}

struct HangingTransport {
    calls: AtomicUsize,
}

impl Transport for HangingTransport {
    fn send(&self, _spec: &HttpRequestSpec) -> Result<(u16, String), String> {
        self.calls.fetch_add(1, Ordering::SeqCst);
        std::thread::sleep(Duration::from_secs(60));
        Ok((200, "{}".to_string()))
    }
}

struct SlowTransport {
    delay: Duration,
}

impl Transport for SlowTransport {
    fn send(&self, _spec: &HttpRequestSpec) -> Result<(u16, String), String> {
        std::thread::sleep(self.delay);
        Ok((
            200,
            "{\"choices\":[{\"message\":{\"content\":\"{\\\"summary\\\":\\\"siap\\\",\\\"steps\\\":[\\\"status\\\"]}\"}}]}"
                .to_string(),
        ))
    }
}

fn temp_dir(label: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!(
        "semar-cepat-{label}-{}-{}",
        std::process::id(),
        semar::sha256::random_hex(4)
    ));
    std::fs::create_dir_all(&dir).unwrap();
    dir
}

fn planner_with(transport: Arc<dyn Transport>) -> (OtakPlanner, PathBuf) {
    let dir = temp_dir("otak");
    let store = Arc::new(OtakStore::new(dir.join("otak.json")));
    store
        .save(OtakConfig::new(Provider::Nvidia, None, "kunci-tiruan-999").unwrap())
        .unwrap();
    (
        OtakPlanner::with_transport(store, transport)
            .with_timeouts(Duration::from_millis(300), Duration::from_millis(600)),
        dir,
    )
}

#[test]
fn penyedia_menggantung_total_dijawab_dalam_batas_waktu() {
    let hanging = Arc::new(HangingTransport {
        calls: AtomicUsize::new(0),
    });
    let (planner, dir) = planner_with(hanging.clone());
    let apps: BTreeSet<String> = ["chrome".to_string()].into_iter().collect();
    let request = PlanRequest::new("cek keadaan komputer", &apps).unwrap();
    let started = Instant::now();
    let err = planner.plan(&request).unwrap_err();
    let elapsed = started.elapsed();
    assert!(
        elapsed < Duration::from_secs(2),
        "wajib menjawab dalam batas waktu, bukan diam: {elapsed:?}"
    );
    assert!(err.contains("tidak menjawab"), "{err}");
    assert!(err.contains("coba lagi"), "{err}");
    assert!(
        hanging.calls.load(Ordering::SeqCst) >= 1,
        "timeout failover berbatas deadline"
    );
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn penyedia_lambat_tetapi_menjawab_tetap_jalan() {
    let (planner, dir) = planner_with(Arc::new(SlowTransport {
        delay: Duration::from_millis(150),
    }));
    let apps: BTreeSet<String> = ["chrome".to_string()].into_iter().collect();
    let request = PlanRequest::new("cek keadaan komputer", &apps).unwrap();
    let started = Instant::now();
    let plan = planner.plan(&request).unwrap();
    assert_eq!(plan.steps, vec!["status".to_string()]);
    assert!(started.elapsed() < Duration::from_secs(2));
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn batas_waktu_dan_token_rencana_padat() {
    assert_eq!(ATTEMPT_TIMEOUT, Duration::from_secs(15));
    assert!(PLAN_DEADLINE <= Duration::from_secs(30));
    assert_eq!(PLAN_MAX_TOKENS, 500);
    assert_eq!(PATCH_MAX_TOKENS, 400);
    let args = CurlTransport::args().join(" ");
    assert!(args.contains("--connect-timeout 10"), "{args}");
    assert!(args.contains("--max-time 16"), "{args}");
    assert!(!args.contains("90"), "{args}");
    // Thinking panjang dimatikan per penyedia yang mendukung.
    let nvidia = build_request(
        &OtakConfig::new(Provider::Nvidia, None, "kunci-tiruan-999").unwrap(),
        "s",
        "u",
        PLAN_MAX_TOKENS,
    );
    assert!(
        nvidia
            .body
            .contains("\"model\":\"meta/llama-3.3-70b-instruct\""),
        "{}",
        nvidia.body
    );
    // Bawaan NVIDIA sekarang Llama (bukan model thinking):
    // tanpa enable_thinking tebakan.
    assert!(!nvidia.body.contains("enable_thinking"), "{}", nvidia.body);
    assert!(nvidia.body.contains("\"max_tokens\":500"));
    let gemini = build_request(
        &OtakConfig::new(Provider::Gemini, None, "kunci-tiruan-999").unwrap(),
        "s",
        "u",
        PLAN_MAX_TOKENS,
    );
    assert!(gemini.body.contains("\"reasoning_effort\":\"low\""));
    let openai = build_request(
        &OtakConfig::new(Provider::OpenAi, None, "kunci-tiruan-999").unwrap(),
        "s",
        "u",
        PLAN_MAX_TOKENS,
    );
    assert!(!openai.body.contains("enable_thinking"));
    assert!(!openai.body.contains("reasoning_effort"), "{}", openai.body);
    assert!(openai.body.contains("\"max_completion_tokens\":500"));
    assert!(!gemini.body.contains("temperature"), "{}", gemini.body);
}

#[test]
fn prompt_rencana_padat_terukur_lebih_kecil() {
    let apps: BTreeSet<String> = (0..80).map(|i| format!("aplikasi-{i:02}")).collect();
    let request = PlanRequest::new("tolong buka chrome lalu cek baterai", &apps).unwrap();
    let compact = compact_plan_prompt(&request);
    let full = request.to_json();
    assert!(compact.contains("tolong buka chrome"), "{compact}");
    assert!(!compact.contains("hash_konteks"), "{compact}");
    assert!(!compact.contains("ack_sesi"), "{compact}");
    assert!(
        compact.len() * 5 < full.len() * 3,
        "prompt padat {} byte wajib <60% prompt lama {} byte",
        compact.len(),
        full.len()
    );
    eprintln!(
        "prompt rencana: lama {} byte -> padat {} byte",
        full.len(),
        compact.len()
    );
}

#[test]
fn favicon_200_dan_indikator_mikrofon_jujur() {
    let src = panel();
    assert!(src.contains("<link rel=\"icon\" href=\"/favicon.ico\">"));
    assert!(src.contains("path_only == \"/favicon.ico\""));
    // ON hanya sesudah recognition benar-benar mulai (onstart),
    // bukan saat tombol/niat always-on saja.
    assert!(src.contains("micConfirmed = true;"));
    assert!(src.contains("var micOn = micConfirmed && listening"));

    use std::collections::BTreeMap;
    use std::io::{Read, Write};
    use std::net::TcpStream;
    use std::path::Path;
    use std::sync::Arc as StdArc;

    use semar::engine::{Engine, Launcher};
    use semar::sandbox::Sandbox;
    use semar::server::Server;

    struct NullLauncher;
    impl Launcher for NullLauncher {
        fn launch_app(&self, _path: &Path, _args: &[String]) -> Result<(), String> {
            Ok(())
        }
        fn open_url(&self, _url: &str) -> Result<(), String> {
            Ok(())
        }
    }
    let dir = temp_dir("favicon");
    let engine = Engine::new(
        Sandbox::open(&dir).unwrap(),
        BTreeMap::new(),
        Box::new(NullLauncher),
    )
    .unwrap();
    let server = Server::bind(StdArc::new(engine)).unwrap();
    let port = server.port();
    std::thread::spawn(move || server.serve_forever());
    let mut stream = TcpStream::connect(("127.0.0.1", port)).unwrap();
    stream
        .write_all(
            format!(
                "GET /favicon.ico HTTP/1.1\r\nHost: 127.0.0.1:{port}\r\nConnection: close\r\n\r\n"
            )
            .as_bytes(),
        )
        .unwrap();
    let mut response = Vec::new();
    stream.read_to_end(&mut response).unwrap();
    let head = String::from_utf8_lossy(&response[..response.len().min(200)]).into_owned();
    assert!(head.contains("200"), "{head}");
    assert!(head.to_ascii_lowercase().contains("image/webp"), "{head}");
    assert!(response.len() > 500, "favicon berisi ikon avatar asli");
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn perintah_lokal_sederhana_tanpa_otak_ai() {
    use semar::command::{parse_command, parse_follow_up, Action, FollowUpPhrase};
    let apps: BTreeSet<String> = ["chrome", "calculator", "explorer", "notepad"]
        .iter()
        .map(|s| s.to_string())
        .collect();
    for command in [
        "Cek Status",
        "cek status",
        "tolong cek status dong",
        "semar cek status",
        "status semar",
        "status komputer",
        "gimana statusnya",
        "cek kondisi",
    ] {
        assert_eq!(
            parse_command(command, &apps).unwrap(),
            Action::Status,
            "{command} wajib lokal, bukan Otak AI"
        );
    }
    for command in [
        "jam berapa",
        "pukul berapa",
        "hari apa sekarang",
        "tanggal berapa",
    ] {
        assert!(
            parse_command(command, &apps).is_ok(),
            "{command} wajib lokal"
        );
    }
    for command in [
        "cek baterai",
        "baterai berapa",
        "cek volume",
        "volume berapa",
    ] {
        assert!(
            parse_command(command, &apps).is_ok(),
            "{command} wajib lokal"
        );
    }
    assert_eq!(parse_command("berhenti dong", &apps).unwrap(), Action::Stop);
    assert_eq!(parse_command("setop", &apps).unwrap(), Action::Stop);
    assert_eq!(parse_command("reset dong", &apps).unwrap(), Action::Reset);
    assert_eq!(parse_follow_up("ulangi dong"), Some(FollowUpPhrase::Repeat));
    assert_eq!(parse_follow_up("batalkan dong"), Some(FollowUpPhrase::Undo));
    // Typo ringan aplikasi dikenal tetap lokal.
    assert!(matches!(
        parse_command("buka chrom", &apps).unwrap(),
        Action::OpenApp { .. }
    ));
    assert!(matches!(
        parse_command("bukain kalkulator dong", &apps).unwrap(),
        Action::OpenApp { .. }
    ));
}

#[test]
fn status_tanpa_kunci_dan_internet_tetap_berhasil_cepat() {
    use std::collections::BTreeMap;
    use std::path::Path;

    use semar::engine::{Engine, Launcher};
    use semar::sandbox::Sandbox;

    struct NullLauncher;
    impl Launcher for NullLauncher {
        fn launch_app(&self, _path: &Path, _args: &[String]) -> Result<(), String> {
            Ok(())
        }
        fn open_url(&self, _url: &str) -> Result<(), String> {
            Ok(())
        }
    }
    let dir = temp_dir("status-lokal");
    let engine = Engine::new(
        Sandbox::open(&dir).unwrap(),
        BTreeMap::new(),
        Box::new(NullLauncher),
    )
    .unwrap();
    for command in ["Cek Status", "jam berapa"] {
        let started = Instant::now();
        let out = engine.handle_command(command);
        assert!(!out.failed, "{command}: {}", out.message);
        assert!(
            out.miss.is_none(),
            "{command} tidak boleh diteruskan ke guru kepintaran"
        );
        assert!(!out.speak.is_empty(), "{command} wajib bersuara");
        assert!(
            started.elapsed() < Duration::from_secs(2),
            "{command} wajib seketika: {:?}",
            started.elapsed()
        );
    }
    // Volume tetap lokal (boleh gagal jujur tanpa pactl di
    // mesin headless), yang penting tidak ke Otak AI.
    let out = engine.handle_command("cek volume");
    assert!(out.miss.is_none(), "cek volume tidak boleh ke Otak AI");
    let _ = std::fs::remove_dir_all(&dir);
}

struct PostFailsTransport {
    code: u16,
    body: String,
    post_calls: AtomicUsize,
}

impl Transport for PostFailsTransport {
    fn send(&self, spec: &HttpRequestSpec) -> Result<(u16, String), String> {
        if spec.method == "GET" {
            // Tes sambungan /models berhasil...
            return Ok((
                200,
                "{\"data\":[{\"id\":\"meta/llama-3.3-70b-instruct\"}]}".to_string(),
            ));
        }
        // ...tetapi POST rencana gagal.
        self.post_calls.fetch_add(1, Ordering::SeqCst);
        Ok((self.code, self.body.clone()))
    }
}

#[test]
fn models_200_tapi_post_gagal_pesan_jujur_spesifik() {
    // 400/404 pesannya memuat "kosongkan kolom model": itu
    // BUKAN balasan kosong, jadi POST wajib tepat 1x (dulu
    // plan() mengulang karena substring "kosong" -> 2x).
    // 429/500 kegagalan cepat: diulang 3x di lapisan panggilan,
    // bukan digandakan lagi oleh plan().
    for (code, body, needle, expected_post_calls) in [
        (
            400,
            "{\"error\":{\"message\":\"bad model\"}}",
            "HTTP 400",
            1,
        ),
        (
            401,
            "{\"error\":{\"message\":\"Invalid API key\"}}",
            "HTTP 401",
            1,
        ),
        (
            429,
            "{\"error\":{\"message\":\"rate limited\"}}",
            "HTTP 429",
            3,
        ),
        (
            404,
            "{\"error\":{\"message\":\"model not found\"}}",
            "HTTP 404",
            3,
        ),
        (500, "{\"error\":{\"message\":\"internal\"}}", "HTTP 500", 3),
    ] {
        let transport = Arc::new(PostFailsTransport {
            code,
            body: body.to_string(),
            post_calls: AtomicUsize::new(0),
        });
        let (planner, dir) = planner_with(transport.clone());
        let apps: BTreeSet<String> = ["chrome".to_string()].into_iter().collect();
        let request = PlanRequest::new("siapkan sesuatu yang rumit", &apps).unwrap();
        let started = Instant::now();
        let err = planner.plan(&request).unwrap_err();
        assert!(err.contains(needle), "{code}: {err}");
        assert!(
            !err.to_ascii_lowercase()
                .contains("periksa sambungan internet"),
            "pesan tidak boleh membabi buta: {err}"
        );
        assert!(started.elapsed() < Duration::from_secs(5), "{code}");
        assert_eq!(
            transport.post_calls.load(Ordering::SeqCst),
            expected_post_calls,
            "{code}: jumlah POST rencana"
        );
        assert!(!err.contains("BALASAN_KOSONG"), "{code}: {err}");
        let _ = std::fs::remove_dir_all(&dir);
    }
}

struct EmptyThenPlanTransport {
    calls: AtomicUsize,
    always_empty: bool,
}

impl Transport for EmptyThenPlanTransport {
    fn send(&self, _spec: &HttpRequestSpec) -> Result<(u16, String), String> {
        let n = self.calls.fetch_add(1, Ordering::SeqCst);
        if self.always_empty || n == 0 {
            return Ok((
                200,
                "{\"choices\":[{\"finish_reason\":\"length\",\"message\":{\"content\":\"\"}}]}"
                    .to_string(),
            ));
        }
        Ok((
            200,
            "{\"choices\":[{\"message\":{\"content\":\"{\\\"summary\\\":\\\"siap\\\",\\\"steps\\\":[\\\"status\\\"]}\"}}]}"
                .to_string(),
        ))
    }
}

#[test]
fn balasan_kosong_sungguhan_diulang_sekali_penanda_tidak_bocor() {
    let apps: BTreeSet<String> = ["chrome".to_string()].into_iter().collect();
    let request = PlanRequest::new("cek keadaan komputer", &apps).unwrap();
    // Kosong lalu berisi: diulang tepat sekali dan berhasil.
    let transport = Arc::new(EmptyThenPlanTransport {
        calls: AtomicUsize::new(0),
        always_empty: false,
    });
    let (planner, dir) = planner_with(transport.clone());
    let plan = planner.plan(&request).unwrap();
    assert_eq!(plan.steps, vec!["status".to_string()]);
    assert_eq!(transport.calls.load(Ordering::SeqCst), 2);
    let _ = std::fs::remove_dir_all(&dir);
    // Kosong terus: balasan kosong adalah kegagalan
    // kandidat, failover mencoba tiap kandidat model
    // gratis tepat sekali (bukan mengulang model sama),
    // lalu berhenti dengan pesan bersih.
    let transport = Arc::new(EmptyThenPlanTransport {
        calls: AtomicUsize::new(0),
        always_empty: true,
    });
    let (planner, dir) = planner_with(transport.clone());
    let err = planner.plan(&request).unwrap_err();
    assert!(err.contains("kosong"), "{err}");
    assert!(!err.contains("BALASAN_KOSONG"), "penanda bocor: {err}");
    let kandidat = Provider::Nvidia.kandidat_model(Provider::Nvidia.default_model());
    assert!(kandidat.len() >= 2, "{kandidat:?}");
    assert_eq!(transport.calls.load(Ordering::SeqCst), kandidat.len());
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn reasoning_kosong_dan_reasoning_berisi_json() {
    use semar::otak::extract_reply;
    // content kosong, reasoning berisi JSON rencana: dipakai.
    let body = "{\"choices\":[{\"finish_reason\":\"stop\",\"message\":{\"content\":\"\",\"reasoning_content\":\"{\\\"summary\\\":\\\"siap\\\",\\\"steps\\\":[\\\"status\\\"]}\"}}]}";
    let text = extract_reply(Provider::Nvidia, body).unwrap();
    assert!(text.contains("\"steps\""), "{text}");
    // Keduanya kosong: sebab sebenarnya disebut.
    let body = "{\"choices\":[{\"finish_reason\":\"length\",\"message\":{\"content\":\"\"}}]}";
    let err = extract_reply(Provider::Nvidia, body).unwrap_err();
    assert!(err.contains("finish_reason=length"), "{err}");
}
