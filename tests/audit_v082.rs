//! Regresi audit v0.8.1 (dua laporan digabung): suara gagal
//! tanpa status, privasi tidak memutus mikrofon cloud, model
//! bawaan kedaluwarsa, panel mengaku batal, sinonim lokal,
//! keamanan curl/token/backoff/sesi, dan permukaan nama lama.

use std::collections::BTreeSet;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};

use semar::catalog::DailyAction;
use semar::command::{parse_command, parse_follow_up, Action, FollowUpPhrase};
use semar::desktop::VolumeAction;
use semar::otak::{
    build_request, build_test_request, test_connection, CurlTransport, HttpRequestSpec, OtakConfig,
    OtakStore, Provider, Transport,
};

fn apps() -> BTreeSet<String> {
    ["chrome".to_string()].into_iter().collect()
}

#[test]
fn t5_sinonim_perintah_lokal_jadi_lokal() {
    let a = apps();
    assert_eq!(parse_command("status laptop", &a).unwrap(), Action::Status);
    assert_eq!(
        parse_command("jam", &a).unwrap(),
        Action::Daily(DailyAction::ClockDate)
    );
    assert_eq!(
        parse_command("hari apa ini", &a).unwrap(),
        Action::Daily(DailyAction::ClockDate)
    );
    for cmd in ["volume", "berapa volume"] {
        assert_eq!(
            parse_command(cmd, &a).unwrap(),
            Action::VolumeStatus,
            "{cmd}"
        );
    }
    for cmd in ["kecilkan volume", "kecilkan suara"] {
        assert_eq!(
            parse_command(cmd, &a).unwrap(),
            Action::Volume {
                action: VolumeAction::Down
            },
            "{cmd}"
        );
    }
    for cmd in ["besarkan suara", "naikkan suara"] {
        assert_eq!(
            parse_command(cmd, &a).unwrap(),
            Action::Volume {
                action: VolumeAction::Up
            },
            "{cmd}"
        );
    }
    assert_eq!(
        parse_command("matikan suara", &a).unwrap(),
        Action::Volume {
            action: VolumeAction::Mute
        }
    );
    for cmd in ["baterai", "berapa baterai", "sisa baterai"] {
        assert_eq!(
            parse_command(cmd, &a).unwrap(),
            Action::Daily(DailyAction::Battery),
            "{cmd}"
        );
    }
    assert_eq!(parse_follow_up("ulang"), Some(FollowUpPhrase::Repeat));
    assert_eq!(parse_follow_up("coba ulangi"), Some(FollowUpPhrase::Repeat));
    for cmd in ["bisa buka chrome", "nyalakan chrome"] {
        assert_eq!(
            parse_command(cmd, &a).unwrap(),
            Action::OpenApp {
                name: "chrome".to_string()
            },
            "{cmd}"
        );
    }
}

#[test]
fn partikel_sih_nih_sekarang_pada_perintah_lokal() {
    let a = apps();
    for cmd in [
        "status laptop sih",
        "status laptop nih",
        "status laptop sekarang",
        "jam berapa sih",
        "berapa volume sekarang",
        "kecilkan suara nih",
        "sisa baterai sekarang",
        "bisa buka chrome sekarang",
        "nyalakan chrome sih",
    ] {
        assert!(parse_command(cmd, &a).is_ok(), "{cmd} wajib lokal");
    }
    assert_eq!(parse_follow_up("ulangi sih"), Some(FollowUpPhrase::Repeat));
    assert_eq!(
        parse_follow_up("ulang sekarang"),
        Some(FollowUpPhrase::Repeat)
    );
}

#[test]
fn t3_model_bawaan_dan_parameter_per_penyedia() {
    assert_eq!(Provider::Claude.default_model(), "claude-3-5-sonnet-latest");
    assert_eq!(Provider::Gemini.default_model(), "gemini-2.5-flash-lite");
    assert_eq!(Provider::OpenAi.default_model(), "gpt-4o-mini");
    assert_eq!(
        Provider::Nvidia.default_model(),
        "meta/llama-3.3-70b-instruct"
    );

    let claude = build_request(
        &OtakConfig::new(Provider::Claude, None, "kunci-tiruan").unwrap(),
        "s",
        "u",
        500,
    );
    assert!(
        claude
            .body
            .contains("\"output_config\":{\"effort\":\"low\"}"),
        "{}",
        claude.body
    );
    for bad in ["temperature", "top_p", "top_k", "\"thinking\""] {
        assert!(
            !claude.body.contains(bad),
            "claude tidak boleh {bad}: {}",
            claude.body
        );
    }
    // Token thinking memakan max_tokens: ruang ekstra wajib ada.
    assert!(
        claude.body.contains("\"max_tokens\":2000"),
        "{}",
        claude.body
    );

    let gemini = build_request(
        &OtakConfig::new(Provider::Gemini, None, "kunci-tiruan").unwrap(),
        "s",
        "u",
        500,
    );
    assert!(
        gemini.body.contains("\"reasoning_effort\":\"low\""),
        "{}",
        gemini.body
    );
    for bad in ["temperature", "top_p", "top_k", "thinking_budget"] {
        assert!(!gemini.body.contains(bad), "gemini tidak boleh {bad}");
    }

    let openai = build_request(
        &OtakConfig::new(Provider::OpenAi, None, "kunci-tiruan").unwrap(),
        "s",
        "u",
        500,
    );
    // gpt-4o-mini bukan model reasoning: tanpa reasoning_effort.
    assert!(!openai.body.contains("reasoning_effort"), "{}", openai.body);
    assert!(
        openai.body.contains("\"max_completion_tokens\":500"),
        "{}",
        openai.body
    );
    assert!(!openai.body.contains("\"stop\""), "{}", openai.body);
}

struct RecordingTransport {
    specs: Mutex<Vec<HttpRequestSpec>>,
    code: u16,
    calls: AtomicUsize,
}

impl Transport for RecordingTransport {
    fn send(&self, spec: &HttpRequestSpec) -> Result<(u16, String), String> {
        self.calls.fetch_add(1, Ordering::SeqCst);
        self.specs.lock().unwrap().push(spec.clone());
        Ok((
            self.code,
            "{\"error\":{\"message\":\"model tidak ada\"}}".to_string(),
        ))
    }
}

#[test]
fn t3_tes_sambungan_memanggil_model_terpilih_404_jujur() {
    let config =
        OtakConfig::new(Provider::Claude, Some("model-pilihan-bos"), "kunci-tiruan").unwrap();
    let spec = build_test_request(&config);
    assert_eq!(spec.method, "POST");
    assert!(spec.body.contains("model-pilihan-bos"), "{}", spec.body);
    assert!(
        !spec.url.contains("/models"),
        "tes bukan GET models: {}",
        spec.url
    );

    let fake = Arc::new(RecordingTransport {
        specs: Mutex::new(Vec::new()),
        code: 404,
        calls: AtomicUsize::new(0),
    });
    let transport: Arc<dyn Transport> = fake.clone();
    let err = test_connection(&config, &transport).unwrap_err();
    assert!(err.contains("HTTP 404"), "{err}");
    assert!(err.contains("model-pilihan-bos"), "{err}");
    assert_eq!(fake.calls.load(Ordering::SeqCst), 1);
    let sent = fake.specs.lock().unwrap();
    assert_eq!(sent[0].method, "POST");
    assert!(sent[0].body.contains("model-pilihan-bos"));
}

#[test]
fn s1_curl_q_argumen_pertama() {
    let args = CurlTransport::args();
    assert_eq!(args.first(), Some(&"-q"), "curl -q wajib pertama: {args:?}");
}

#[test]
fn otak_json_anti_symlink_create_new() {
    let dir = std::env::temp_dir().join(format!(
        "semar-otak-symlink-{}-{}",
        std::process::id(),
        semar::sha256::random_hex(6)
    ));
    std::fs::create_dir_all(&dir).unwrap();
    let victim = dir.join("korban.txt");
    std::fs::write(&victim, "isi korban utuh").unwrap();
    let path = dir.join("otak.json");
    #[cfg(unix)]
    std::os::unix::fs::symlink(&victim, &path).unwrap();
    let store = OtakStore::new(path.clone());
    store
        .save(OtakConfig::new(Provider::Nvidia, None, "kunci-tiruan").unwrap())
        .unwrap();
    // Target symlink tidak tertimpa; otak.json jadi berkas biasa.
    assert_eq!(std::fs::read_to_string(&victim).unwrap(), "isi korban utuh");
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        let meta = std::fs::symlink_metadata(&path).unwrap();
        assert!(!meta.file_type().is_symlink());
        assert_eq!(meta.permissions().mode() & 0o777, 0o600);
    }
    let _ = std::fs::remove_dir_all(&dir);
}

fn panel() -> &'static str {
    include_str!("../src/server.rs")
}

#[test]
fn t1_watchdog_suara_dan_onerror_jujur() {
    let src = panel();
    for needle in [
        "function splitSpeechChunks(text)",
        "armWatchdog",
        "}, 2000);",
        "Suara tidak bunyi: mesin suara browser tidak mulai dalam 2 detik",
        "utter.onerror = function (ev)",
        "Suara tidak bunyi",
        "speaking = false;",
    ] {
        assert!(src.contains(needle), "panel wajib {needle}");
    }
    // Potongan 180 lama yang membuang ekor sudah tidak ada.
    assert!(
        !src.contains("slice(0, 180)"),
        "slice 180 membuang ekor ucapan"
    );
    assert!(
        !src.contains("speakCalledAt < 800"),
        "fallback <800ms lama wajib hilang"
    );
}

#[test]
fn t2_privasi_abort_mikrofon_cloud_dan_s5_elemen_nyata() {
    let src = panel();
    assert!(
        src.contains("id=\"voice-privacy\""),
        "elemen voice-privacy wajib nyata di HTML"
    );
    assert!(src.contains("audio dikirim ke layanan pengenalan suara browser"));
    let render = src.find("function renderLoopPanel").unwrap();
    let abort = src[render..]
        .find("recognition.abort()")
        .map(|i| render + i);
    assert!(
        abort.is_some(),
        "privasi nyala wajib abort mikrofon cloud seketika"
    );
    assert!(src.contains("Mode privasi NYALA: mikrofon cloud dimatikan seketika"));
}

#[test]
fn t4_panel_deadline_selaras_dan_anti_dobel_server() {
    let src = panel();
    assert!(
        src.contains("100000"),
        "panel menunggu di atas deadline server 85 dtk"
    );
    assert!(!src.contains("45000"));
    assert!(src.contains("tidak saya jalankan dobel"));
    assert!(src.contains("fn try_register_active"));
    assert!(src.contains("active_tasks"));
}

#[test]
fn s3_s4_backoff_sesi_dan_onaudiostart() {
    let src = panel();
    for needle in [
        "rec.onaudiostart = function ()",
        "micConfirmed = true;",
        "if (recognition !== rec) return;",
        "scheduleMicRestart(micErrorDelay || 400)",
        "micErrorDelay = micBackoff;",
        // reset backoff hanya di onresult (hasil nyata)
        "Hasil nyata: satu-satunya yang mereset backoff",
    ] {
        assert!(src.contains(needle), "panel wajib {needle}");
    }
    // startListening tidak mereset backoff dan tidak mengaku dengar.
    let start = src.find("function startListening").unwrap();
    let end = src[start..]
        .find("function stopListening")
        .map(|i| start + i)
        .unwrap();
    let body = &src[start..end];
    assert!(
        !body.contains("micBackoff = 400"),
        "start tidak boleh reset backoff"
    );
    assert!(
        !body.contains("setVisual('dengar')"),
        "dengar hanya sesudah onaudiostart"
    );
    // stopListening mereset micConfirmed.
    let stop = src.find("function stopListening").unwrap();
    assert!(src[stop..stop + 400].contains("micConfirmed = false;"));
    // Tombol/avatar dengar hanya sesudah konfirmasi audio.
    assert!(src.contains("var on = listening && micConfirmed;"));
    assert!(src.contains("(listening && micConfirmed) ? 'dengar'"));
}

#[test]
fn r2_berhenti_suara_panel_berhenti_mikrofon_mati() {
    let src = panel();
    assert!(src.contains("function applyStoppedPanel()"));
    assert!(src.contains("applyStoppedPanel();\n          stopEpoch++;"));
    let apply = src.find("function applyStoppedPanel").unwrap();
    let body = &src[apply..apply + 900];
    assert!(body.contains("recognition.abort()"), "{body}");
    assert!(body.contains("setVisual('berhenti')"), "{body}");
    assert!(body.contains("micConfirmed = false;"), "{body}");
}

#[test]
fn r3_permukaan_nama_lama_bersih() {
    let src = panel();
    // Panel tidak lagi memanggil kata lama sebagai panggilan/rute.
    assert!(!src.contains("post('/muse'"));
    assert!(!src.contains("'semar','semmar','semahr','semarrr','muse'"));
    assert!(!src.contains("--muse-url"));
    let main = include_str!("../src/main.rs");
    assert!(
        main.contains("--bridge-url"),
        "bantuan memakai --bridge-url"
    );
    assert!(main.contains("semar otak <tujuan...>"));
    // Bantuan (sebelum parse_allow_app) bersih dari nama lama.
    let help_end = main.find("fn parse_allow_app").unwrap();
    assert!(!main[..help_end].contains("--muse"), "bantuan bersih");
    assert!(!main[..help_end].contains("semar muse"), "bantuan bersih");
    // S2: token tidak di argumen browser; berkas pengalih 0600.
    assert!(main.contains("fn write_panel_redirect"));
    assert!(main.contains("options.mode(0o600)"));
    assert!(main.contains("semar-panel-"));
}
