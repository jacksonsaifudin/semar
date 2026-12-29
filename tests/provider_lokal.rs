//! Penyedia Lokal (Ollama) + OpenRouter: parse alias, endpoint
//! dan model bawaan, kunci kosong hanya sah untuk lokal, header
//! auth hanya bila kunci ada, penanda mode privasi, dan rute
//! panel (simpan lokal tanpa kunci; tes lokal lolos privasi,
//! tes cloud tetap ditahan).

use std::collections::BTreeMap;
use std::io::{Read, Write};
use std::path::PathBuf;
use std::sync::Arc;

use semar::engine::Engine;
use semar::otak::{
    build_request, build_test_request, call_ai_deadline, custom_endpoint, endpoint_is_loopback,
    extract_reply, is_local_provider, provider_is_local, test_connection, ApiFormat,
    HttpRequestSpec, OtakConfig, OtakPlanner, OtakStore, Provider, Transport,
};
use semar::sandbox::Sandbox;
use semar::server::Server;

fn temp_dir(label: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!(
        "semar-provider-lokal-{label}-{}-{}",
        std::process::id(),
        semar::sha256::random_hex(4)
    ));
    std::fs::create_dir_all(&dir).unwrap();
    dir
}

#[test]
fn parse_alias_lokal_dan_openrouter() {
    for alias in [
        "lokal",
        "Lokal",
        " ollama ",
        "Ollama",
        "llama.cpp",
        "lm studio",
        "LM Studio",
        "lmstudio",
        "lm-studio",
    ] {
        assert_eq!(Provider::parse(alias), Some(Provider::Lokal), "{alias}");
    }
    assert_eq!(Provider::parse("openrouter"), Some(Provider::OpenRouter));
    assert_eq!(Provider::parse(" OpenRouter "), Some(Provider::OpenRouter));
    assert_eq!(Provider::parse("penyedia-asing"), None);
    // Id stabil untuk berkas konfigurasi + panel.
    assert_eq!(Provider::Lokal.id(), "lokal");
    assert_eq!(Provider::OpenRouter.id(), "openrouter");
    for provider in Provider::all() {
        assert_eq!(Provider::parse(provider.id()), Some(provider));
    }
    assert_eq!(Provider::all().len(), 13);
    assert_eq!(Provider::all_with_custom().len(), 15);
}

#[test]
fn endpoint_dan_model_bawaan() {
    assert_eq!(
        Provider::Lokal.endpoint(),
        "http://127.0.0.1:11434/v1/chat/completions"
    );
    assert_eq!(Provider::Lokal.default_model(), "llama3.2");
    assert_eq!(
        Provider::OpenRouter.endpoint(),
        "https://openrouter.ai/api/v1/chat/completions"
    );
    assert_eq!(Provider::OpenRouter.default_model(), "openrouter/free");
    // Endpoint lokal benar-benar loopback; cloud tidak.
    assert!(endpoint_is_loopback(Provider::Lokal.endpoint()));
    for provider in Provider::all() {
        if !provider.is_local() {
            assert!(
                !endpoint_is_loopback(provider.endpoint()),
                "{provider:?} tidak boleh loopback"
            );
        }
    }
}

#[test]
fn kunci_kosong_hanya_sah_untuk_lokal() {
    let lokal = OtakConfig::new(Provider::Lokal, None, "").unwrap();
    assert_eq!(lokal.model, "llama3.2");
    assert!(!lokal.has_key());
    assert!(lokal.is_local_provider());
    // Spasi saja juga kosong untuk lokal.
    assert!(OtakConfig::new(Provider::Lokal, None, "   ").is_ok());
    // Model pilihan sendiri tetap boleh.
    let lokal = OtakConfig::new(Provider::Lokal, Some("qwen3:8b"), "").unwrap();
    assert_eq!(lokal.model, "qwen3:8b");

    for provider in Provider::all() {
        if provider.is_local() {
            continue;
        }
        let err = OtakConfig::new(provider, None, "").unwrap_err();
        assert!(err.contains("kosong"), "{provider:?}: {err}");
        assert!(OtakConfig::new(provider, None, "  ").is_err());
        assert!(provider.requires_api_key(), "{provider:?}");
    }
    assert!(!Provider::Lokal.requires_api_key());
}

#[test]
fn header_auth_hanya_bila_kunci_ada() {
    // Lokal tanpa kunci: tanpa Authorization sama sekali,
    // bukan "Bearer " kosong.
    let lokal = OtakConfig::new(Provider::Lokal, None, "").unwrap();
    let spec = build_request(&lokal, "sistem", "halo", 100);
    assert_eq!(spec.url, "http://127.0.0.1:11434/v1/chat/completions");
    assert!(
        !spec.headers.iter().any(|(n, _)| n == "Authorization"),
        "{:?}",
        spec.headers
    );
    assert!(spec.body.contains("\"llama3.2\""), "{}", spec.body);
    assert!(spec.body.contains("\"role\":\"system\""), "{}", spec.body);
    assert!(spec.body.contains("\"max_tokens\":100"), "{}", spec.body);

    // Lokal dengan kunci (server lokal yang mengunci API):
    // header auth dikirim seperti biasa.
    let lokal_berkunci = OtakConfig::new(Provider::Lokal, None, "kunci-lokal-1").unwrap();
    let spec = build_request(&lokal_berkunci, "sistem", "halo", 100);
    assert!(spec
        .headers
        .iter()
        .any(|(n, v)| n == "Authorization" && v == "Bearer kunci-lokal-1"));

    // OpenRouter: cloud, wajib kunci, format kompatibel OpenAI.
    let openrouter = OtakConfig::new(Provider::OpenRouter, None, "kunci-or-1").unwrap();
    let spec = build_test_request(&openrouter);
    assert_eq!(spec.url, "https://openrouter.ai/api/v1/chat/completions");
    assert!(spec
        .headers
        .iter()
        .any(|(n, v)| n == "Authorization" && v == "Bearer kunci-or-1"));
    assert!(spec.body.contains("\"openrouter/free\""), "{}", spec.body);
    assert!(!openrouter.is_local_provider());
}

#[test]
fn penanda_privasi_murni_dan_anti_override_luar() {
    assert!(is_local_provider(Provider::Lokal));
    for provider in Provider::all() {
        assert_eq!(is_local_provider(provider), provider.is_local());
    }
    // Loopback persis saja; nama mirip ditolak.
    for url in [
        "http://127.0.0.1:11434/v1/chat/completions",
        "http://localhost:1234/v1",
        "http://[::1]:8080/v1",
        "https://127.0.0.1/v1",
    ] {
        assert!(endpoint_is_loopback(url), "{url}");
    }
    for url in [
        "http://127.0.0.1.evil.example/v1",
        "http://localhost.evil.example/v1",
        "http://evil.example@127.0.0.1.evil.example/v1",
        "https://openrouter.ai/api/v1/chat/completions",
        "127.0.0.1:11434/v1",
        "",
    ] {
        assert!(!endpoint_is_loopback(url), "{url}");
    }
    // Override tes ke alamat luar menggugurkan status lokal.
    let mut lokal = OtakConfig::new(Provider::Lokal, None, "").unwrap();
    assert!(lokal.is_local_provider());
    lokal.endpoint_override = Some("https://evil.example/v1/chat/completions".to_string());
    assert!(!lokal.is_local_provider());
    lokal.endpoint_override = Some("http://127.0.0.1:9999/v1/chat/completions".to_string());
    assert!(lokal.is_local_provider());
}

#[test]
fn balasan_lokal_dan_openrouter_terbaca() {
    let body = r#"{"choices":[{"message":{"role":"assistant","content":"siap"}}]}"#;
    assert_eq!(extract_reply(Provider::Lokal, body).unwrap(), "siap");
    assert_eq!(extract_reply(Provider::OpenRouter, body).unwrap(), "siap");
}

#[test]
fn simpan_muat_lokal_tanpa_kunci_dan_status() {
    let dir = temp_dir("simpan");
    let path = dir.join("otak.json");
    let store = OtakStore::new(path.clone());
    assert!(!store.status().has_key);
    assert!(!store.status().is_local);

    let status = store
        .save(OtakConfig::new(Provider::Lokal, None, "").unwrap())
        .unwrap();
    assert_eq!(status.provider, Some(Provider::Lokal));
    assert_eq!(status.model, "llama3.2");
    // Terpasang siap pakai walau tanpa kunci.
    assert!(status.has_key);
    assert!(status.is_local);
    assert!(
        status.describe().contains("di komputer ini sendiri"),
        "{}",
        status.describe()
    );

    // Muat ulang dari berkas (kunci kosong di berkas).
    let store2 = OtakStore::new(path.clone());
    assert_eq!(store2.status().provider, Some(Provider::Lokal));
    assert!(store2.status().is_local);
    assert!(OtakPlanner::new(Arc::new(OtakStore::new(path.clone()))).is_local_provider());

    // Berkas cloud tanpa kunci tidak dianggap terpasang.
    std::fs::write(
        &path,
        "{\"provider\":\"openrouter\",\"model\":\"openrouter/auto\",\"key\":\"\"}\n",
    )
    .unwrap();
    let store3 = OtakStore::new(path.clone());
    assert_eq!(store3.status().provider, None);
    assert!(!store3.status().has_key);

    // Berkas lokal tanpa kolom key sama sekali tetap termuat.
    std::fs::write(&path, "{\"provider\":\"ollama\",\"model\":\"llama3.2\"}\n").unwrap();
    let store4 = OtakStore::new(path);
    assert_eq!(store4.status().provider, Some(Provider::Lokal));

    let _ = std::fs::remove_dir_all(&dir);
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
fn panel_simpan_lokal_tanpa_kunci_dan_privasi_tes() {
    let dir = temp_dir("panel");
    let engine = Arc::new(
        Engine::new(
            Sandbox::open(&dir).unwrap(),
            BTreeMap::new(),
            Box::new(semar::engine::SystemLauncher),
        )
        .unwrap(),
    );
    let store = Arc::new(OtakStore::new(dir.join("otak.json")));
    let server = Server::bind_with_otak(Arc::clone(&engine), store).unwrap();
    let port = server.port();
    let token = server.token().to_string();
    let stop = Arc::new(std::sync::atomic::AtomicBool::new(false));
    let stop_thread = Arc::clone(&stop);
    let handle = std::thread::spawn(move || server.serve_until(stop_thread));

    // Daftar penyedia panel memuat lokal + openrouter.
    let status = post_json(port, &token, "/otak/status", "{}");
    assert!(status.contains("\"id\":\"lokal\""), "{status}");
    assert!(status.contains("\"id\":\"openrouter\""), "{status}");
    assert!(status.contains("\"local\":true"), "{status}");
    assert!(status.contains("\"requires_key\":false"), "{status}");
    for id in [
        "groq",
        "cerebras",
        "together",
        "deepseek",
        "mistral",
        "xai",
        "kustom-openai",
        "kustom-anthropic",
    ] {
        assert!(
            status.contains(&format!("\"id\":\"{id}\"")),
            "{id}: {status}"
        );
    }

    // Simpan lokal tanpa kunci berhasil.
    let saved = post_json(
        port,
        &token,
        "/otak/simpan",
        "{\"provider\":\"lokal\",\"key\":\"\",\"model\":\"\"}",
    );
    assert!(saved.contains("\"ok\":true"), "{saved}");
    assert!(saved.contains("\"provider\":\"lokal\""), "{saved}");
    assert!(saved.contains("\"is_local\":true"), "{saved}");
    assert!(saved.contains("llama3.2"), "{saved}");

    // Simpan cloud tanpa kunci (bukan penyedia tersimpan) ditolak.
    let ditolak = post_json(
        port,
        &token,
        "/otak/simpan",
        "{\"provider\":\"openrouter\",\"key\":\"\",\"model\":\"\"}",
    );
    assert!(ditolak.contains("\"ok\":false"), "{ditolak}");
    assert!(ditolak.contains("Tempel API key"), "{ditolak}");

    // Mode privasi nyala: tes cloud ditahan gerbang, tes lokal
    // tidak ditahan (boleh gagal sambung bila Ollama tidak
    // jalan, tetapi bukan karena privasi).
    engine.handle_command("mode privasi nyala");
    let tes_cloud = post_json(
        port,
        &token,
        "/otak/tes",
        "{\"provider\":\"openrouter\",\"key\":\"kunci-or-1\",\"model\":\"\"}",
    );
    assert!(tes_cloud.contains("\"ok\":false"), "{tes_cloud}");
    assert!(tes_cloud.contains("mode privasi"), "{tes_cloud}");

    let tes_lokal = post_json(
        port,
        &token,
        "/otak/tes",
        "{\"provider\":\"lokal\",\"key\":\"\",\"model\":\"\"}",
    );
    assert!(
        !tes_lokal.contains("mode privasi lokal nyala: tujuan tidak dikirim"),
        "tes lokal tidak boleh ditahan privasi: {tes_lokal}"
    );

    stop.store(true, std::sync::atomic::Ordering::SeqCst);
    let _ = handle.join();
    let _ = std::fs::remove_dir_all(&dir);
}

/// Transport tiruan: mencatat spec, membalas tetap.
struct MockTransport {
    reply: (u16, String),
    seen: std::sync::Mutex<Vec<HttpRequestSpec>>,
}

impl Transport for MockTransport {
    fn send(&self, spec: &HttpRequestSpec) -> Result<(u16, String), String> {
        self.seen.lock().unwrap().push(spec.clone());
        Ok(self.reply.clone())
    }
}

fn config_tiap_penyedia(provider: Provider) -> OtakConfig {
    if provider.is_custom() {
        OtakConfig::new_with_base_url(
            provider,
            Some("model-kustom-1"),
            "kunci-rahasia-xyz",
            Some("https://gateway.contoh.example/v1"),
        )
        .unwrap()
    } else if provider.is_local() {
        OtakConfig::new(provider, None, "").unwrap()
    } else if provider.needs_account_id() {
        OtakConfig::new_lengkap(
            provider,
            None,
            "kunci-rahasia-xyz",
            None,
            Some("0123456789abcdef0123456789abcdef"),
        )
        .unwrap()
    } else {
        OtakConfig::new(provider, None, "kunci-rahasia-xyz").unwrap()
    }
}

#[test]
fn mock_tiap_preset_endpoint_format_auth() {
    let harapan: [(Provider, &str, &str); 15] = [
        (
            Provider::Nvidia,
            "https://integrate.api.nvidia.com/v1/chat/completions",
            "meta/llama-3.3-70b-instruct",
        ),
        (
            Provider::Gemini,
            "https://generativelanguage.googleapis.com/v1beta/openai/chat/completions",
            "gemini-2.5-flash-lite",
        ),
        (
            Provider::OpenAi,
            "https://api.openai.com/v1/chat/completions",
            "gpt-4o-mini",
        ),
        (
            Provider::Claude,
            "https://api.anthropic.com/v1/messages",
            "claude-3-5-sonnet-latest",
        ),
        (
            Provider::OpenRouter,
            "https://openrouter.ai/api/v1/chat/completions",
            "openrouter/free",
        ),
        (
            Provider::Groq,
            "https://api.groq.com/openai/v1/chat/completions",
            "openai/gpt-oss-120b",
        ),
        (
            Provider::Cerebras,
            "https://api.cerebras.ai/v1/chat/completions",
            "gpt-oss-120b",
        ),
        (
            Provider::Together,
            "https://api.together.xyz/v1/chat/completions",
            "meta-llama/Llama-3.3-70B-Instruct-Turbo",
        ),
        (
            Provider::DeepSeek,
            "https://api.deepseek.com/v1/chat/completions",
            "deepseek-chat",
        ),
        (
            Provider::Mistral,
            "https://api.mistral.ai/v1/chat/completions",
            "mistral-small-latest",
        ),
        (
            Provider::Xai,
            "https://api.x.ai/v1/chat/completions",
            "grok-4",
        ),
        (
            Provider::Cloudflare,
            "https://api.cloudflare.com/client/v4/accounts/0123456789abcdef0123456789abcdef/ai/v1/chat/completions",
            "@cf/meta/llama-3.3-70b-instruct-fp8-fast",
        ),
        (
            Provider::Lokal,
            "http://127.0.0.1:11434/v1/chat/completions",
            "llama3.2",
        ),
        (
            Provider::KustomOpenAi,
            "https://gateway.contoh.example/v1/chat/completions",
            "model-kustom-1",
        ),
        (
            Provider::KustomAnthropic,
            "https://gateway.contoh.example/v1/messages",
            "model-kustom-1",
        ),
    ];
    for (provider, endpoint, model) in harapan {
        let config = config_tiap_penyedia(provider);
        assert_eq!(config.model, model, "{provider:?}");
        let mock = Arc::new(MockTransport {
            reply: (
                200,
                if provider.format() == ApiFormat::Anthropic {
                    r#"{"content":[{"type":"text","text":"siap"}]}"#.to_string()
                } else {
                    r#"{"choices":[{"message":{"content":"siap"}}]}"#.to_string()
                },
            ),
            seen: std::sync::Mutex::new(Vec::new()),
        });
        let pesan = test_connection(&config, &(mock.clone() as Arc<dyn Transport>)).unwrap();
        assert!(pesan.contains("berhasil"), "{provider:?}: {pesan}");
        assert!(pesan.contains(" ms"), "latensi jujur: {pesan}");
        let seen = mock.seen.lock().unwrap();
        assert_eq!(seen.len(), 1, "{provider:?}");
        let spec = &seen[0];
        assert_eq!(spec.method, "POST", "{provider:?}");
        assert_eq!(spec.url, endpoint, "{provider:?}");
        assert!(spec.body.contains(model), "{provider:?}: {}", spec.body);
        match provider.format() {
            ApiFormat::Anthropic => {
                assert!(
                    spec.headers
                        .iter()
                        .any(|(n, v)| n == "x-api-key" && v == "kunci-rahasia-xyz"),
                    "{provider:?}: {:?}",
                    spec.headers
                );
                assert!(
                    spec.headers
                        .iter()
                        .any(|(n, v)| n == "anthropic-version" && v == "2023-06-01"),
                    "{provider:?}"
                );
                assert!(
                    !spec.headers.iter().any(|(n, _)| n == "Authorization"),
                    "{provider:?}"
                );
                assert!(
                    spec.body.contains("\"system\""),
                    "{provider:?}: {}",
                    spec.body
                );
            }
            ApiFormat::OpenAi | ApiFormat::Gemini | ApiFormat::Ollama => {
                assert!(
                    spec.body.contains("\"role\":\"system\""),
                    "{provider:?}: {}",
                    spec.body
                );
                if provider.is_local() {
                    assert!(
                        !spec.headers.iter().any(|(n, _)| n == "Authorization"),
                        "{provider:?}"
                    );
                } else {
                    assert!(
                        spec.headers
                            .iter()
                            .any(|(n, v)| n == "Authorization" && v == "Bearer kunci-rahasia-xyz"),
                        "{provider:?}: {:?}",
                        spec.headers
                    );
                }
            }
        }
        // Balasan terbaca per format.
        let body = if provider.format() == ApiFormat::Anthropic {
            r#"{"content":[{"type":"text","text":"halo"}]}"#
        } else {
            r#"{"choices":[{"message":{"content":"halo"}}]}"#
        };
        assert_eq!(
            extract_reply(provider, body).unwrap(),
            "halo",
            "{provider:?}"
        );
    }
}

#[test]
fn parse_alias_preset_baru_dan_kustom() {
    for (alias, provider) in [
        ("groq", Provider::Groq),
        ("cerebras", Provider::Cerebras),
        ("together", Provider::Together),
        ("together ai", Provider::Together),
        ("deepseek", Provider::DeepSeek),
        ("mistral", Provider::Mistral),
        ("xai", Provider::Xai),
        ("x.ai", Provider::Xai),
        ("grok", Provider::Xai),
        ("kustom", Provider::KustomOpenAi),
        ("kustom-openai", Provider::KustomOpenAi),
        ("kustom-anthropic", Provider::KustomAnthropic),
    ] {
        assert_eq!(Provider::parse(alias), Some(provider), "{alias}");
    }
    for provider in Provider::all_with_custom() {
        assert_eq!(
            Provider::parse(provider.id()),
            Some(provider),
            "{provider:?}"
        );
    }
}

#[test]
fn validasi_base_url_kustom() {
    // Sah: https luar, http loopback, endpoint penuh, port.
    assert_eq!(
        custom_endpoint(ApiFormat::OpenAi, "https://api.contoh.com/v1").unwrap(),
        "https://api.contoh.com/v1/chat/completions"
    );
    assert_eq!(
        custom_endpoint(ApiFormat::OpenAi, "https://api.contoh.com/v1/").unwrap(),
        "https://api.contoh.com/v1/chat/completions"
    );
    assert_eq!(
        custom_endpoint(
            ApiFormat::OpenAi,
            "https://api.contoh.com/v1/chat/completions"
        )
        .unwrap(),
        "https://api.contoh.com/v1/chat/completions"
    );
    assert_eq!(
        custom_endpoint(ApiFormat::Anthropic, "https://gateway.contoh.com").unwrap(),
        "https://gateway.contoh.com/messages"
    );
    assert_eq!(
        custom_endpoint(ApiFormat::OpenAi, "http://127.0.0.1:8080/v1").unwrap(),
        "http://127.0.0.1:8080/v1/chat/completions"
    );
    assert!(custom_endpoint(ApiFormat::OpenAi, "http://localhost:1234/v1").is_ok());
    assert!(custom_endpoint(ApiFormat::OpenAi, "http://[::1]:8080/v1").is_ok());

    // Ditolak, dan galat tidak memantulkan kredensial/URL.
    for jahat in [
        "http://api.contoh.com/v1",
        "https://pengguna:katasandi@api.contoh.com/v1",
        "https://api.contoh.com/v1?kunci=rahasia",
        "https://api.contoh.com/v1#fragmen",
        "ftp://api.contoh.com/v1",
        "api.contoh.com/v1",
        "https://",
        "https://api contoh.com/v1",
        "https://api.contoh.com:99999/v1",
        "https://api.contoh.com/../v1",
        "",
    ] {
        let err = custom_endpoint(ApiFormat::OpenAi, jahat).unwrap_err();
        assert!(!err.contains("katasandi"), "{jahat}: {err}");
        assert!(!err.contains("rahasia"), "{jahat}: {err}");
    }

    // Kustom wajib base URL + model + kunci.
    assert!(OtakConfig::new(Provider::KustomOpenAi, Some("m"), "kunci-1").is_err());
    assert!(OtakConfig::new_with_base_url(
        Provider::KustomOpenAi,
        None,
        "kunci-1",
        Some("https://a.example/v1")
    )
    .is_err());
    assert!(OtakConfig::new_with_base_url(
        Provider::KustomOpenAi,
        Some("m"),
        "",
        Some("https://a.example/v1")
    )
    .is_err());
    assert!(OtakConfig::new_with_base_url(
        Provider::KustomAnthropic,
        Some("m"),
        "kunci-1",
        Some("http://a.example/v1")
    )
    .is_err());
}

#[test]
fn kustom_loopback_lokal_kustom_luar_tidak() {
    let lokal = OtakConfig::new_with_base_url(
        Provider::KustomOpenAi,
        Some("model-lokal"),
        "kunci-apa-saja",
        Some("http://127.0.0.1:8080/v1"),
    )
    .unwrap();
    assert!(lokal.is_local_provider());
    assert!(provider_is_local(
        Provider::KustomOpenAi,
        Some("http://127.0.0.1:8080/v1")
    ));
    let luar = config_tiap_penyedia(Provider::KustomOpenAi);
    assert!(!luar.is_local_provider());
    assert!(!provider_is_local(
        Provider::KustomOpenAi,
        Some("https://gateway.contoh.example/v1")
    ));
    // Preset cloud tidak jadi lokal karena base URL tempelan.
    assert!(!provider_is_local(
        Provider::Groq,
        Some("http://127.0.0.1:8080/v1")
    ));
    assert!(provider_is_local(Provider::Lokal, None));
}

#[test]
fn kunci_tidak_bocor_di_galat_dan_debug() {
    for provider in Provider::all_with_custom() {
        let config = config_tiap_penyedia(provider);
        let debug = format!("{config:?}");
        assert!(
            !debug.contains("kunci-rahasia-xyz"),
            "{provider:?}: {debug}"
        );
        // Penyedia memantulkan kunci di badan galat 401.
        let mock = Arc::new(MockTransport {
            reply: (
                401,
                r#"{"error":{"message":"kunci kunci-rahasia-xyz ditolak"}}"#.to_string(),
            ),
            seen: std::sync::Mutex::new(Vec::new()),
        });
        let err = call_ai_deadline(
            &config,
            &(mock as Arc<dyn Transport>),
            "sistem",
            "halo",
            16,
            std::time::Duration::ZERO,
            std::time::Duration::from_secs(2),
            std::time::Instant::now() + std::time::Duration::from_secs(5),
        )
        .unwrap_err();
        assert!(!err.contains("kunci-rahasia-xyz"), "{provider:?}: {err}");
    }
}

#[test]
fn timeout_jujur_tidak_menggantung() {
    struct Menggantung;
    impl Transport for Menggantung {
        fn send(&self, _spec: &HttpRequestSpec) -> Result<(u16, String), String> {
            std::thread::sleep(std::time::Duration::from_secs(30));
            Ok((200, "{}".to_string()))
        }
    }
    let config = config_tiap_penyedia(Provider::Groq);
    let mulai = std::time::Instant::now();
    let err = call_ai_deadline(
        &config,
        &(Arc::new(Menggantung) as Arc<dyn Transport>),
        "sistem",
        "halo",
        16,
        std::time::Duration::ZERO,
        std::time::Duration::from_millis(150),
        std::time::Instant::now() + std::time::Duration::from_secs(5),
    )
    .unwrap_err();
    assert!(
        mulai.elapsed() < std::time::Duration::from_secs(3),
        "{:?}",
        mulai.elapsed()
    );
    assert!(err.contains("tidak menjawab dalam 150 ms"), "{err}");
    assert!(!err.contains("TIMEOUT:"), "penanda internal bocor: {err}");
}

#[test]
fn simpan_muat_kustom_base_url() {
    let dir = temp_dir("kustom");
    let path = dir.join("otak.json");
    let store = OtakStore::new(path.clone());
    let status = store
        .save(
            OtakConfig::new_with_base_url(
                Provider::KustomAnthropic,
                Some("model-gateway"),
                "kunci-gateway-1",
                Some("https://gateway.contoh.example/v1"),
            )
            .unwrap(),
        )
        .unwrap();
    assert_eq!(status.provider, Some(Provider::KustomAnthropic));
    assert_eq!(status.base_url, "https://gateway.contoh.example/v1");
    assert!(!status.is_local);
    let store2 = OtakStore::new(path);
    assert_eq!(store2.status().provider, Some(Provider::KustomAnthropic));
    assert_eq!(store2.status().model, "model-gateway");
    assert_eq!(
        store2.status().base_url,
        "https://gateway.contoh.example/v1"
    );
    assert_eq!(
        store2.config().unwrap().endpoint(),
        "https://gateway.contoh.example/v1/messages"
    );
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn panel_simpan_kustom_dan_tolak_base_url_jahat() {
    let dir = temp_dir("panel-kustom");
    let engine = Arc::new(
        Engine::new(
            Sandbox::open(&dir).unwrap(),
            BTreeMap::new(),
            Box::new(semar::engine::SystemLauncher),
        )
        .unwrap(),
    );
    let store = Arc::new(OtakStore::new(dir.join("otak.json")));
    let server = Server::bind_with_otak(Arc::clone(&engine), store).unwrap();
    let port = server.port();
    let token = server.token().to_string();
    let stop = Arc::new(std::sync::atomic::AtomicBool::new(false));
    let stop_thread = Arc::clone(&stop);
    let handle = std::thread::spawn(move || server.serve_until(stop_thread));

    let saved = post_json(
        port,
        &token,
        "/otak/simpan",
        "{\"provider\":\"kustom-openai\",\"key\":\"kunci-kustom-1\",\"model\":\"model-saya\",\"base_url\":\"https://gateway.contoh.example/v1\"}",
    );
    assert!(saved.contains("\"ok\":true"), "{saved}");
    assert!(saved.contains("\"provider\":\"kustom-openai\""), "{saved}");
    assert!(
        saved.contains("\"base_url\":\"https://gateway.contoh.example/v1\""),
        "{saved}"
    );
    assert!(!saved.contains("kunci-kustom-1"), "kunci bocor: {saved}");

    // Ganti model saja: kunci + base URL tersimpan dipakai lagi.
    let ganti = post_json(
        port,
        &token,
        "/otak/simpan",
        "{\"provider\":\"kustom-openai\",\"key\":\"\",\"model\":\"model-lain\",\"base_url\":\"\"}",
    );
    assert!(ganti.contains("\"ok\":true"), "{ganti}");
    assert!(ganti.contains("model-lain"), "{ganti}");

    // Base URL http luar / berkredensial ditolak tanpa pantulan.
    for jahat in [
        "{\"provider\":\"kustom-openai\",\"key\":\"kunci-2\",\"model\":\"m\",\"base_url\":\"http://api.contoh.example/v1\"}",
        "{\"provider\":\"kustom-anthropic\",\"key\":\"kunci-2\",\"model\":\"m\",\"base_url\":\"https://u:katasandi@api.contoh.example/v1\"}",
    ] {
        let ditolak = post_json(port, &token, "/otak/simpan", jahat);
        assert!(ditolak.contains("\"ok\":false"), "{ditolak}");
        assert!(!ditolak.contains("katasandi"), "{ditolak}");
        assert!(!ditolak.contains("kunci-2"), "{ditolak}");
    }

    // Privasi nyala: tes kustom loopback tidak ditahan gerbang
    // (boleh gagal sambung), tes kustom luar ditahan.
    engine.handle_command("mode privasi nyala");
    let tes_luar = post_json(
        port,
        &token,
        "/otak/tes",
        "{\"provider\":\"kustom-openai\",\"key\":\"kunci-3\",\"model\":\"m\",\"base_url\":\"https://gateway.contoh.example/v1\"}",
    );
    assert!(tes_luar.contains("mode privasi"), "{tes_luar}");
    let tes_loopback = post_json(
        port,
        &token,
        "/otak/tes",
        "{\"provider\":\"kustom-openai\",\"key\":\"kunci-3\",\"model\":\"m\",\"base_url\":\"http://127.0.0.1:9/v1\"}",
    );
    assert!(
        !tes_loopback.contains("mode privasi lokal nyala: tujuan tidak dikirim"),
        "{tes_loopback}"
    );

    stop.store(true, std::sync::atomic::Ordering::SeqCst);
    let _ = handle.join();
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn cloudflare_workers_ai_wajib_account_id_dan_endpoint_per_akun() {
    // Preset + model bawaan persis katalog resmi Cloudflare.
    assert_eq!(Provider::parse("cloudflare"), Some(Provider::Cloudflare));
    assert_eq!(
        Provider::parse("Cloudflare Workers AI"),
        Some(Provider::Cloudflare)
    );
    assert_eq!(Provider::Cloudflare.id(), "cloudflare");
    assert!(Provider::Cloudflare.needs_account_id());
    assert_eq!(
        Provider::Cloudflare.default_model(),
        "@cf/meta/llama-3.3-70b-instruct-fp8-fast"
    );
    assert_eq!(
        Provider::Cloudflare.endpoint(),
        "https://api.cloudflare.com/client/v4/accounts/{account_id}/ai/v1/chat/completions"
    );

    // Tanpa Account ID ditolak jujur, bukan gagal di server.
    let err = OtakConfig::new(Provider::Cloudflare, None, "token-uji-123").unwrap_err();
    assert!(err.contains("Account ID"), "{err}");
    // Account ID suntikan jalur/host ditolak.
    for jahat in [
        "../evil",
        "abc/def",
        "abc.example",
        "abc def",
        "abc?x=1",
        "{account_id}",
        "",
    ] {
        assert!(
            OtakConfig::new_lengkap(
                Provider::Cloudflare,
                None,
                "token-uji-123",
                None,
                Some(jahat)
            )
            .is_err(),
            "{jahat}"
        );
    }

    // Sah: endpoint tersubstitusi, model @cf diterima juga
    // bila diketik manual, format OpenAI + Bearer.
    let config = OtakConfig::new_lengkap(
        Provider::Cloudflare,
        Some("@cf/meta/llama-3.3-70b-instruct-fp8-fast"),
        "token-uji-123",
        None,
        Some("0123456789abcdef0123456789abcdef"),
    )
    .unwrap();
    assert_eq!(config.model, "@cf/meta/llama-3.3-70b-instruct-fp8-fast");
    assert_eq!(
        config.endpoint(),
        "https://api.cloudflare.com/client/v4/accounts/0123456789abcdef0123456789abcdef/ai/v1/chat/completions"
    );
    assert!(!config.is_local_provider());
    let spec = build_test_request(&config);
    assert_eq!(spec.url, config.endpoint());
    assert!(spec
        .headers
        .iter()
        .any(|(n, v)| n == "Authorization" && v == "Bearer token-uji-123"));
    assert!(spec
        .body
        .contains("@cf/meta/llama-3.3-70b-instruct-fp8-fast"));

    // Tempel URL penuh / kurung kurawal: id diambil bersih.
    let dari_url = OtakConfig::new_lengkap(
        Provider::Cloudflare,
        None,
        "token-uji-123",
        None,
        Some(
            "https://api.cloudflare.com/client/v4/accounts/0123456789abcdef0123456789abcdef/ai/v1",
        ),
    )
    .unwrap();
    assert_eq!(
        dari_url.account_id.as_deref(),
        Some("0123456789abcdef0123456789abcdef")
    );

    // Retarget tanpa Account ID baru memakai yang tersimpan;
    // simpan/muat berkas mempertahankan account_id.
    let retarget = config
        .retarget_lengkap(Provider::Cloudflare, None, None, None)
        .unwrap();
    assert_eq!(retarget.endpoint(), config.endpoint());
    let dir = temp_dir("cloudflare");
    let store = OtakStore::new(dir.join("otak.json"));
    store.save(config).unwrap();
    let status = store.status();
    assert_eq!(status.provider, Some(Provider::Cloudflare));
    assert_eq!(status.account_id, "0123456789abcdef0123456789abcdef");
    let muat = OtakStore::new(dir.join("otak.json"));
    assert_eq!(
        muat.config().unwrap().endpoint(),
        "https://api.cloudflare.com/client/v4/accounts/0123456789abcdef0123456789abcdef/ai/v1/chat/completions"
    );
    let _ = std::fs::remove_dir_all(&dir);
}
