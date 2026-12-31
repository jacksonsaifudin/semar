//! Regresi koreksi v0.9.3 bagian C: structured Gemini
//! override/fallback, kanonikalisasi watcher otonom, gerbang
//! berhenti + batas laju mutasi fase 4, hybrid Cepat/Dalam
//! nyata, fase HUD, dan parser tool_use Anthropic.
//! Semua lokal: tanpa jaringan keluar, layar, atau API key
//! sungguhan (transport tiruan + server loopback HUD).

use std::collections::BTreeMap;
use std::io::{Read, Write};
use std::net::TcpStream;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};

use semar::engine::{AllowApp, Engine, Launcher};
use semar::fase4::{PemicuWatcher, Watcher};
use semar::mandor::{AnggaranTugas, PatchRequest, PlanRequest, Planner, RingkasanKegagalan};
use semar::otak::{
    build_request, build_structured_request, config_untuk_tier, extract_structured_reply,
    max_tokens_rencana, normalisasi_model_gemini, HttpRequestSpec, OtakConfig, OtakPlanner,
    OtakStore, Provider, SkemaKeluaran, Transport, UsahaOtak,
};
use semar::pilar::KonteksPilar;
use semar::routing::ModelTier;
use semar::sandbox::Sandbox;
use semar::server::Server;

fn temp_dir(label: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!(
        "semar-koreksi-c-{label}-{}-{}",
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

fn engine_in(dir: &Path) -> Engine {
    let mut apps = BTreeMap::new();
    apps.insert(
        "contoh".to_string(),
        AllowApp {
            path: PathBuf::from("/bin/true"),
            args: vec!["--tetap".to_string()],
        },
    );
    apps.insert(
        "chrome".to_string(),
        AllowApp {
            path: PathBuf::from("/bin/true"),
            args: Vec::new(),
        },
    );
    Engine::new(
        Sandbox::open(dir).unwrap(),
        apps,
        Box::new(RecordingLauncher::default()),
    )
    .unwrap()
}

fn header<'a>(spec: &'a HttpRequestSpec, nama: &str) -> Option<&'a str> {
    spec.headers
        .iter()
        .find(|(n, _)| n.eq_ignore_ascii_case(nama))
        .map(|(_, v)| v.as_str())
}

// ---------- (6) Gemini structured override/fallback ----------

#[test]
fn gemini_override_openai_compat_pakai_payload_openai_dan_bearer() {
    let mut config =
        OtakConfig::new(Provider::Gemini, Some("models/gemini-uji"), "kunci-uji").unwrap();
    config.endpoint_override = Some("http://127.0.0.1:9/v1/chat/completions".to_string());
    let spec = build_structured_request(
        &config,
        "sistem",
        "tujuan",
        320,
        SkemaKeluaran::Rencana,
        Some("QUJD"),
    );
    assert_eq!(spec.url, "http://127.0.0.1:9/v1/chat/completions");
    assert_eq!(header(&spec, "Authorization"), Some("Bearer kunci-uji"));
    assert_eq!(header(&spec, "x-goog-api-key"), None, "{:?}", spec.headers);
    assert!(spec.body.contains("\"response_format\""), "{}", spec.body);
    assert!(spec.body.contains("\"json_schema\""), "{}", spec.body);
    assert!(spec.body.contains("\"strict\":true"), "{}", spec.body);
    assert!(spec.body.contains("\"messages\""), "{}", spec.body);
    assert!(
        spec.body.contains("\"model\":\"gemini-uji\""),
        "prefix models/ wajib dikupas: {}",
        spec.body
    );
    assert!(!spec.body.contains("systemInstruction"), "{}", spec.body);
    assert!(!spec.body.contains("responseSchema"), "{}", spec.body);
    assert!(
        spec.body.contains("data:image/png;base64,QUJD"),
        "gambar bentuk OpenAI image_url: {}",
        spec.body
    );
}

#[test]
fn gemini_native_normalisasi_prefix_models() {
    assert_eq!(normalisasi_model_gemini("models/gemini-uji"), "gemini-uji");
    assert_eq!(
        normalisasi_model_gemini("models/models/gemini-uji"),
        "gemini-uji"
    );
    assert_eq!(normalisasi_model_gemini("gemini-uji"), "gemini-uji");

    let config = OtakConfig::new(Provider::Gemini, Some("models/gemini-uji"), "kunci-uji").unwrap();
    let spec = build_structured_request(
        &config,
        "sistem",
        "tujuan",
        320,
        SkemaKeluaran::Rencana,
        Some("QUJD"),
    );
    assert_eq!(
        spec.url,
        "https://generativelanguage.googleapis.com/v1beta/models/gemini-uji:generateContent"
    );
    assert_eq!(header(&spec, "x-goog-api-key"), Some("kunci-uji"));
    assert_eq!(header(&spec, "Authorization"), None);
    assert!(spec.body.contains("\"responseSchema\""), "{}", spec.body);
    assert!(spec.body.contains("\"inlineData\""), "{}", spec.body);
    assert!(!spec.body.contains("response_format"), "{}", spec.body);

    // Jalur generik/tes kompatibel OpenAI juga nama polos.
    let generik = build_request(&config, "sistem", "halo", 16);
    assert!(
        generik.body.contains("\"model\":\"gemini-uji\""),
        "{}",
        generik.body
    );
}

#[test]
fn gemini_fallback_model_tidak_aman_dan_override_native() {
    // Nama model ber-slash tidak aman jadi segmen URL native:
    // jatuh ke endpoint kompatibel OpenAI preset + payload
    // OpenAI + Bearer, bukan URL native rusak berbadan native.
    let config = OtakConfig::new(Provider::Gemini, Some("gemini/uji-pro"), "kunci-uji").unwrap();
    let spec =
        build_structured_request(&config, "sistem", "tujuan", 320, SkemaKeluaran::Patch, None);
    assert!(
        spec.url.contains("/v1beta/openai/chat/completions"),
        "{}",
        spec.url
    );
    assert_eq!(header(&spec, "Authorization"), Some("Bearer kunci-uji"));
    assert_eq!(header(&spec, "x-goog-api-key"), None);
    assert!(spec.body.contains("\"response_format\""), "{}", spec.body);
    assert!(!spec.body.contains("responseSchema"), "{}", spec.body);

    // Override yang memang menunjuk generateContent tetap
    // native: badan native + x-goog-api-key.
    let mut config =
        OtakConfig::new(Provider::Gemini, Some("models/gemini-uji"), "kunci-uji").unwrap();
    config.endpoint_override = Some(
        "https://generativelanguage.googleapis.com/v1beta/models/gemini-uji:generateContent"
            .to_string(),
    );
    let spec = build_structured_request(
        &config,
        "sistem",
        "tujuan",
        320,
        SkemaKeluaran::Rencana,
        None,
    );
    assert!(spec.url.contains(":generateContent"), "{}", spec.url);
    assert_eq!(header(&spec, "x-goog-api-key"), Some("kunci-uji"));
    assert!(spec.body.contains("\"responseSchema\""), "{}", spec.body);
    assert!(!spec.body.contains("response_format"), "{}", spec.body);
}

// ---------- Parser Anthropic tool_use ----------

#[test]
fn anthropic_input_terikat_blok_tool_use() {
    // Input palsu di blok teks + blok thinking sebelum
    // tool_use asli; urutan field tool_use dibalik (input
    // sebelum type) dan string memuat kurung.
    let body = r#"{"content":[{"type":"text","text":"contoh \"input\" {\"summary\":\"palsu\",\"steps\":[\"hapus berkas x\"]}"},{"type":"thinking","thinking":"rencana","input":{"summary":"palsu2","steps":["matikan laptop"]}},{"input":{"summary":"asli } bukan akhir","steps":["buka chrome"],"angka":3,"sah":true},"name":"semar_rencana","type":"tool_use"}]}"#;
    let hasil = extract_structured_reply(Provider::Claude, body).unwrap();
    assert!(hasil.contains("asli"), "{hasil}");
    assert!(hasil.contains("buka chrome"), "{hasil}");
    assert!(hasil.contains("\"angka\":3"), "{hasil}");
    assert!(hasil.contains("\"sah\":true"), "{hasil}");
    assert!(!hasil.contains("palsu"), "{hasil}");

    // Tanpa blok tool_use, objek sesudah kata input di teks
    // bebas tidak diambil sebagai rencana structured.
    let body = r#"{"content":[{"type":"text","text":"halo \"input\" {\"summary\":\"palsu\",\"steps\":[\"hapus berkas x\"]}"}]}"#;
    let hasil = extract_structured_reply(Provider::Claude, body).unwrap();
    assert!(hasil.contains("halo"), "{hasil}");
}

// ---------- (4) Watcher kanonikalisasi ----------

#[test]
fn watcher_sinonim_berisiko_teresolusi_dan_tidak_boleh_otonom() {
    let dir = temp_dir("watcher-sinonim");
    let engine = engine_in(&dir);
    for (aksi, jenis) in [
        ("tutup laptop", "shutdown"),
        ("nyalakan ulang laptop", "restart"),
        ("matikan pc", "shutdown"),
        ("poweroff", "shutdown"),
        ("reboot", "restart"),
        ("tuliskan halo", "type_text"),
        ("tekan ctrl+w", "press_key"),
        ("matikan laptop", "shutdown"),
        ("restart laptop", "restart"),
        ("kunci layar", "lock_screen"),
    ] {
        let r = engine.resolusi_aksi_watcher(aksi);
        assert!(r.teresolusi, "{aksi}: {r:?}");
        assert!(r.berisiko, "{aksi}: {r:?}");
        assert!(!r.boleh_jalan_otonom(), "{aksi}: {r:?}");
        assert!(r.jenis.contains(&jenis), "{aksi}: {r:?}");
    }
    std::fs::remove_dir_all(&dir).ok();
}

#[test]
fn watcher_aman_boleh_dan_tak_teresolusi_hanya_notifikasi() {
    let dir = temp_dir("watcher-aman");
    let engine = engine_in(&dir);
    for (aksi, jenis) in [
        ("jam berapa", "clock_date"),
        ("notifikasi halo watcher", "notify"),
        ("cek status", "status"),
        ("baterai", "battery"),
    ] {
        let r = engine.resolusi_aksi_watcher(aksi);
        assert!(r.boleh_jalan_otonom(), "{aksi}: {r:?}");
        assert!(r.jenis.contains(&jenis), "{aksi}: {r:?}");
    }

    // Tidak teresolusi: tidak ada langkah eksekusi.
    let r = engine.resolusi_aksi_watcher("xyzzy plugh qwerty zzz");
    assert!(!r.teresolusi, "{r:?}");
    assert!(!r.boleh_jalan_otonom(), "{r:?}");
    assert!(r.langkah.is_empty(), "{r:?}");

    // Majemuk campur aman + berisiko: seluruhnya ditahan,
    // tidak ada eksekusi sebagian.
    let r = engine.resolusi_aksi_watcher("jam berapa lalu matikan laptop");
    assert!(r.berisiko, "{r:?}");
    assert!(!r.boleh_jalan_otonom(), "{r:?}");

    // Alias bernama polos yang ekspansinya shutdown dinilai
    // dari ekspansi hasil resolusinya.
    let config_dir = temp_dir("watcher-alias-config");
    engine
        .set_alias_file(&config_dir.join("alias.txt"))
        .unwrap();
    let out = engine.handle_command("buat alias tidurku = matikan laptop");
    assert!(!out.failed, "{}", out.message);
    let r = engine.resolusi_aksi_watcher("tidurku");
    assert!(r.teresolusi && r.berisiko, "{r:?}");
    assert!(r.jenis.contains(&"shutdown"), "{r:?}");
    assert!(!r.boleh_jalan_otonom(), "{r:?}");
    std::fs::remove_dir_all(&config_dir).ok();
    std::fs::remove_dir_all(&dir).ok();
}

fn watcher_jadwal(nama: &str, aksi: &str) -> Watcher {
    Watcher {
        nama: nama.to_string(),
        pemicu: PemicuWatcher::Jadwal { jam: 0, menit: 0 },
        aksi: aksi.to_string(),
        aktif: true,
    }
}

#[test]
fn watcher_poll_sinonim_dan_tak_teresolusi_tidak_dieksekusi() {
    // Sinonim shutdown lolos saringan kata fase4 ("tutup
    // laptop" tidak ada di daftar katanya) tetapi gerbang
    // resolusi engine menahannya jadi notifikasi.
    let dir = temp_dir("watcher-poll-tutup");
    let engine = engine_in(&dir);
    engine.watcher_tambah(watcher_jadwal("tutup", "tutup laptop"));
    let kabar = engine.watcher_poll();
    assert_eq!(kabar.len(), 1, "{kabar:?}");
    assert!(kabar[0].contains("tidak dijalankan otonom"), "{kabar:?}");
    assert!(kabar[0].contains("shutdown"), "{kabar:?}");
    std::fs::remove_dir_all(&dir).ok();

    let dir = temp_dir("watcher-poll-asing");
    let engine = engine_in(&dir);
    engine.watcher_tambah(watcher_jadwal("asing", "xyzzy plugh qwerty zzz"));
    let kabar = engine.watcher_poll();
    assert_eq!(kabar.len(), 1, "{kabar:?}");
    assert!(kabar[0].contains("tidak dijalankan otonom"), "{kabar:?}");
    std::fs::remove_dir_all(&dir).ok();

    // Aksi aman teresolusi tetap jalan otonom sebagai
    // langkah konkretnya.
    let dir = temp_dir("watcher-poll-aman");
    let engine = engine_in(&dir);
    engine.watcher_tambah(watcher_jadwal("sapa", "notifikasi halo watcher"));
    let kabar = engine.watcher_poll();
    assert_eq!(kabar.len(), 1, "{kabar:?}");
    assert!(kabar[0].contains("halo watcher"), "{kabar:?}");
    assert!(!kabar[0].contains("tidak dijalankan"), "{kabar:?}");
    std::fs::remove_dir_all(&dir).ok();
}

// ---------- Hybrid Cepat/Dalam nyata ----------

#[test]
fn hybrid_env_model_berbeda_dan_tanpa_env_satu_model_jujur() {
    let dasar = OtakConfig::new(Provider::Claude, Some("claude-sonnet-4-5"), "kunci-uji").unwrap();
    let cepat = config_untuk_tier(
        &dasar,
        ModelTier::Kecil,
        Some("model-cepat"),
        Some("model-dalam"),
    );
    let dalam = config_untuk_tier(
        &dasar,
        ModelTier::Kuat,
        Some("model-cepat"),
        Some("model-dalam"),
    );
    assert_eq!(cepat.model, "model-cepat");
    assert_eq!(dalam.model, "model-dalam");
    assert_eq!(cepat.usaha, UsahaOtak::Cepat);
    assert_eq!(dalam.usaha, UsahaOtak::Dalam);

    // Hanya satu model terkonfigurasi: keduanya memakai model
    // panel yang sama, tetapi usaha + batas token berbeda.
    let cepat = config_untuk_tier(&dasar, ModelTier::Kecil, None, None);
    let dalam = config_untuk_tier(&dasar, ModelTier::Kuat, None, None);
    assert_eq!(cepat.model, "claude-sonnet-4-5");
    assert_eq!(dalam.model, "claude-sonnet-4-5");
    assert_ne!(cepat.usaha, dalam.usaha);
    assert!(max_tokens_rencana(ModelTier::Kecil) < max_tokens_rencana(ModelTier::Kuat));

    let spec_cepat = build_structured_request(
        &cepat,
        "sistem",
        "tujuan",
        max_tokens_rencana(ModelTier::Kecil),
        SkemaKeluaran::Rencana,
        None,
    );
    let spec_dalam = build_structured_request(
        &dalam,
        "sistem",
        "tujuan",
        max_tokens_rencana(ModelTier::Kuat),
        SkemaKeluaran::Rencana,
        None,
    );
    assert!(
        spec_cepat.body.contains("\"effort\":\"low\""),
        "{}",
        spec_cepat.body
    );
    assert!(
        spec_dalam.body.contains("\"effort\":\"medium\""),
        "{}",
        spec_dalam.body
    );
    assert_ne!(spec_cepat.body, spec_dalam.body);

    // Model env Gemini ber-prefix dinormalisasi; model env
    // tidak sah diabaikan, model panel tetap dipakai.
    let gemini = OtakConfig::new(Provider::Gemini, None, "kunci-uji").unwrap();
    let dalam = config_untuk_tier(&gemini, ModelTier::Kuat, None, Some("models/gemini-dalam"));
    assert_eq!(dalam.model, "gemini-dalam");
    let cepat = config_untuk_tier(&dasar, ModelTier::Kecil, Some("model tidak sah!"), None);
    assert_eq!(cepat.model, "claude-sonnet-4-5");
}

struct TangkapTransport {
    dilihat: Mutex<Vec<HttpRequestSpec>>,
}

impl Transport for TangkapTransport {
    fn send(&self, spec: &HttpRequestSpec) -> Result<(u16, String), String> {
        self.dilihat.lock().unwrap().push(spec.clone());
        // Balasan tool_use Anthropic yang sah: rencana tanpa
        // echo, patch dengan echo id/nonce/hash permintaan tes.
        let input = if spec.body.contains("semar_patch") {
            r#"{"id_tugas":"tugas-uji","nonce":"nonce-uji","hash_rencana":"hash-uji","summary":"ok","steps":["buka chrome"]}"#
        } else {
            r#"{"summary":"ok","steps":["buka chrome"]}"#
        };
        Ok((
            200,
            format!(r#"{{"content":[{{"type":"tool_use","name":"semar","input":{input}}}]}}"#),
        ))
    }
}

#[test]
fn hybrid_planner_memilih_konfigurasi_per_tier_dan_patch_dalam() {
    let dir = temp_dir("hybrid-planner");
    let store = Arc::new(OtakStore::new(dir.join("otak.json")));
    store
        .save(OtakConfig::new(Provider::Claude, Some("claude-sonnet-4-5"), "kunci-uji").unwrap())
        .unwrap();
    let transport = Arc::new(TangkapTransport {
        dilihat: Mutex::new(Vec::new()),
    });
    let planner =
        OtakPlanner::with_transport(Arc::clone(&store), transport.clone() as Arc<dyn Transport>);
    let apps: std::collections::BTreeSet<String> = ["chrome".to_string()].into_iter().collect();

    let cepat = PlanRequest::new("buka chrome", &apps)
        .unwrap()
        .with_tier(ModelTier::Kecil);
    planner.plan(&cepat).unwrap();
    let dalam = PlanRequest::new("rencanakan buka chrome bertahap", &apps)
        .unwrap()
        .with_tier(ModelTier::Kuat);
    planner.plan(&dalam).unwrap();

    // Patch replan selalu Otak Dalam walau tier protokolnya
    // kecil (sesi rencana asal).
    let patch = PatchRequest {
        id_tugas: "tugas-uji".to_string(),
        nonce: "nonce-uji".to_string(),
        hash_rencana: "hash-uji".to_string(),
        ringkasan: RingkasanKegagalan::baru(1, "verifikasi_gagal", &[]).unwrap(),
        jenis_gagal: "buka_app".to_string(),
        jenis_sufiks: Vec::new(),
        jenis_amplop: Vec::new(),
        anggaran: AnggaranTugas::default(),
        sisa_waktu_ms: 10_000,
        tier: ModelTier::Kecil,
        epoch: 0,
        hash_konteks: "hash-uji".to_string(),
        ack_sesi: "ack-uji".to_string(),
        konteks: KonteksPilar::default(),
        prompt_mandiri: String::new(),
    };
    planner.patch(&patch).unwrap();

    let dilihat = transport.dilihat.lock().unwrap();
    assert_eq!(dilihat.len(), 3);
    assert!(
        dilihat[0].body.contains("\"effort\":\"low\""),
        "cepat: {}",
        dilihat[0].body
    );
    assert!(
        dilihat[1].body.contains("\"effort\":\"medium\""),
        "dalam: {}",
        dilihat[1].body
    );
    assert!(
        dilihat[2].body.contains("\"effort\":\"medium\""),
        "patch replan wajib dalam: {}",
        dilihat[2].body
    );
    // Batas token rencana dalam > cepat (ruang thinking Claude
    // sama, jadi selisihnya persis selisih batas tier).
    assert_ne!(dilihat[0].body, dilihat[1].body);
    std::fs::remove_dir_all(&dir).ok();
}

// ---------- Server: fase4 berhenti/rate + FaseKerja HUD ----------

fn start_server(dir: &Path) -> (Arc<Engine>, u16, String) {
    let engine = Arc::new(engine_in(dir));
    let server = Server::bind(Arc::clone(&engine)).unwrap();
    let port = server.port();
    let token = server.token().to_string();
    std::thread::spawn(move || server.serve_forever());
    (engine, port, token)
}

fn post(port: u16, path: &str, token: &str, body: &str) -> String {
    let mut stream = TcpStream::connect(("127.0.0.1", port)).unwrap();
    stream
        .write_all(
            format!(
                "POST {path} HTTP/1.1\r\nHost: 127.0.0.1:{port}\r\nX-Semar-Token: {token}\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}",
                body.len()
            )
            .as_bytes(),
        )
        .unwrap();
    let mut response = String::new();
    stream.read_to_string(&mut response).unwrap();
    response
}

#[test]
fn server_fase4_mutasi_beku_saat_berhenti_dan_fase_hud_selesai() {
    let dir = temp_dir("server-fase4");
    let (engine, port, token) = start_server(&dir);

    // Mutasi fase 4 jalan saat aktif; fase HUD selesai
    // sesudahnya, bukan menggantung di bertindak.
    let res = post(
        port,
        "/watcher/tambah",
        &token,
        r#"{"baris":"sapa|jadwal:00:00|notifikasi halo"}"#,
    );
    assert!(res.starts_with("HTTP/1.1 200"), "{res}");
    assert!(res.contains("\"ok\":true"), "{res}");
    let res = post(port, "/poll", &token, "{}");
    assert!(res.contains("\"fase\":\"selesai\""), "{res}");

    // Perintah lokal HUD: fase selesai di panel respons.
    let res = post(port, "/command", &token, r#"{"command":"cek status"}"#);
    assert!(res.starts_with("HTTP/1.1 200"), "{res}");
    assert!(res.contains("\"fase\":\"selesai\""), "{res}");

    // Berhenti darurat: semua mutasi fase 4 dibekukan 403,
    // rute baca tetap 200.
    engine.emergency_stop();
    for (path, body) in [
        ("/slm/unduh", "{}"),
        (
            "/watcher/tambah",
            r#"{"baris":"lain|jadwal:01:00|notifikasi halo"}"#,
        ),
        ("/watcher/hapus", r#"{"nama":"sapa"}"#),
        ("/ajari/mulai", r#"{"nama":"uji"}"#),
        ("/ajari/catat", r#"{"perintah":"cek status"}"#),
        ("/ajari/selesai", "{}"),
        ("/ajari/putar", r#"{"nama":"uji"}"#),
        ("/ajari/hapus", r#"{"nama":"uji"}"#),
        ("/barge", r#"{"heard":"halo","confidence":0.9}"#),
    ] {
        let res = post(port, path, &token, body);
        assert!(res.starts_with("HTTP/1.1 403"), "{path}: {res}");
        assert!(res.contains("Berhenti darurat"), "{path}: {res}");
    }
    for path in ["/watcher/daftar", "/ajari/daftar", "/slm/status"] {
        let res = post(port, path, &token, "{}");
        assert!(res.starts_with("HTTP/1.1 200"), "{path}: {res}");
    }
    // Watcher lama tidak terhapus mutasi yang dibekukan.
    assert_eq!(engine.watcher_daftar().len(), 1);
    std::fs::remove_dir_all(&dir).ok();
}

#[test]
fn server_fase4_mutasi_masuk_batas_laju() {
    let dir = temp_dir("server-fase4-rate");
    let (_engine, port, token) = start_server(&dir);
    // /ajari/putar memakai ember mandor (burst 10): banjir
    // mutasi fase 4 wajib kena 429, bukan jalan tanpa batas.
    let mut kena_429 = false;
    for _ in 0..16 {
        let res = post(port, "/ajari/putar", &token, r#"{"nama":"tidak-ada"}"#);
        if res.starts_with("HTTP/1.1 429") {
            kena_429 = true;
            break;
        }
        assert!(res.starts_with("HTTP/1.1 200"), "{res}");
    }
    assert!(kena_429, "mutasi fase 4 tidak masuk rate_route");
    std::fs::remove_dir_all(&dir).ok();
}
