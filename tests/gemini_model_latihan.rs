//! Regresi cacat panel Gemini: model lama
//! gemini-2.5-flash-lite yang fallback ke gemini-2.5-flash
//! ditolak penyedia HTTP 404 "no longer available to new
//! users". Bawaan, dropdown model gratis, failover, dan
//! simpanan lama semuanya wajib memakai pengganti yang
//! disarankan penyedia, gemini-3.5-flash-lite, dan base URL
//! preset Gemini tampil benar di panel.

use std::path::PathBuf;
use std::sync::{Arc, Mutex};

use semar::mandor::{AnggaranTugas, PatchRequest, PlanRequest, Planner, RingkasanKegagalan};
use semar::otak::{
    build_request, build_structured_request, call_ai, config_untuk_tier, normalisasi_model_gemini,
    normalisasi_model_mati, test_connection, HttpRequestSpec, OtakConfig, OtakPlanner, OtakStore,
    Provider, SkemaKeluaran, Transport, BASE_URL_GEMINI_PRESET, MODEL_GEMINI_BAWAAN,
};
use semar::pilar::KonteksPilar;
use semar::routing::ModelTier;

const MODEL_BARU: &str = "gemini-3.5-flash-lite";
const BASE_GEMINI: &str = "https://generativelanguage.googleapis.com/v1beta/openai";

fn temp_dir(label: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!(
        "semar-gemini-model-{label}-{}-{}",
        std::process::id(),
        semar::sha256::random_hex(4)
    ));
    std::fs::create_dir_all(&dir).unwrap();
    dir
}

#[test]
fn bawaan_dan_daftar_gratis_gemini_hanya_model_tersedia() {
    assert_eq!(MODEL_GEMINI_BAWAAN, MODEL_BARU);
    assert_eq!(Provider::Gemini.default_model(), MODEL_BARU);
    // Dropdown sumbernya daftar ini: 3.5-flash-lite utama dan
    // satu-satunya; 2.5-flash tidak ditawarkan lagi.
    assert_eq!(Provider::Gemini.free_models(), [MODEL_BARU].as_slice());
    for model in Provider::Gemini.free_models() {
        assert!(!model.starts_with("gemini-2.5-"), "{model}");
    }
    let config = OtakConfig::new(Provider::Gemini, None, "kunci-uji").unwrap();
    assert_eq!(config.model, MODEL_BARU);
}

#[test]
fn simpanan_lama_25_dimigrasikan_otomatis() {
    for lama in [
        "gemini-2.5-flash-lite",
        "gemini-2.5-flash",
        "models/gemini-2.5-flash-lite",
        "models/gemini-2.5-flash",
        " gemini-2.5-flash-lite ",
    ] {
        assert_eq!(normalisasi_model_gemini(lama), MODEL_BARU, "{lama}");
        assert_eq!(
            normalisasi_model_mati(Provider::Gemini, lama),
            MODEL_BARU,
            "{lama}"
        );
        let config = OtakConfig::new(Provider::Gemini, Some(lama), "kunci-uji").unwrap();
        assert_eq!(config.model, MODEL_BARU, "{lama}");
    }
    // Nama lain tidak diubah selain prefix models/ dikupas.
    assert_eq!(normalisasi_model_gemini("models/gemini-uji"), "gemini-uji");
    assert_eq!(normalisasi_model_gemini(MODEL_BARU), MODEL_BARU);

    // Berkas simpanan lama di disk: dimuat langsung termigrasi,
    // tanpa Bos menempel ulang kunci atau memilih ulang model.
    for lama in ["gemini-2.5-flash-lite", "gemini-2.5-flash"] {
        let dir = temp_dir("simpanan-lama");
        let path = dir.join("otak.json");
        std::fs::write(
            &path,
            format!(
                "{{\"provider\":\"gemini\",\"model\":\"{lama}\",\"key\":\"kunci-uji\",\"base_url\":\"\",\"account_id\":\"\"}}\n"
            ),
        )
        .unwrap();
        let store = OtakStore::new(path);
        assert_eq!(store.status().provider, Some(Provider::Gemini), "{lama}");
        assert_eq!(store.status().model, MODEL_BARU, "{lama}");
        assert_eq!(store.status().base_url, BASE_GEMINI, "{lama}");
        assert_eq!(
            store.config().unwrap().endpoint(),
            format!("{BASE_GEMINI}/chat/completions"),
            "{lama}"
        );
        let _ = std::fs::remove_dir_all(&dir);
    }

    // Model env per jalur yang basi ikut termigrasi.
    let dasar = OtakConfig::new(Provider::Gemini, None, "kunci-uji").unwrap();
    let cepat = config_untuk_tier(
        &dasar,
        ModelTier::Kecil,
        Some("gemini-2.5-flash-lite"),
        Some("models/gemini-2.5-flash"),
    );
    assert_eq!(cepat.model, MODEL_BARU);
    let dalam = config_untuk_tier(
        &dasar,
        ModelTier::Kuat,
        Some("gemini-2.5-flash-lite"),
        Some("models/gemini-2.5-flash"),
    );
    assert_eq!(dalam.model, MODEL_BARU);
}

#[test]
fn failover_tidak_pernah_memilih_model_usang_25() {
    for terkonfigurasi in [
        "gemini-2.5-flash-lite",
        "gemini-2.5-flash",
        "models/gemini-2.5-flash",
        "gemini-2.5-pro",
        "models/gemini-2.5-pro",
        MODEL_BARU,
        "",
    ] {
        let kandidat = Provider::Gemini.kandidat_model(terkonfigurasi);
        assert_eq!(kandidat, [MODEL_BARU.to_string()], "{terkonfigurasi}");
        assert!(
            kandidat.iter().all(|m| !m.starts_with("gemini-2.5-")),
            "{terkonfigurasi}: {kandidat:?}"
        );
    }
    // Model pilihan Bos yang masih sah tetap kandidat pertama,
    // failover sesudahnya ke model gratis yang tersedia.
    assert_eq!(
        Provider::Gemini.kandidat_model("gemini-uji-lain"),
        ["gemini-uji-lain".to_string(), MODEL_BARU.to_string()]
    );
    // Gateway kustom Bos tidak disaring: nama yang sama di
    // penyedia kustom bisa saja masih dilayani gateway-nya.
    assert_eq!(
        Provider::KustomOpenAi.kandidat_model("gemini-2.5-flash"),
        ["gemini-2.5-flash".to_string()]
    );
}

#[test]
fn permintaan_memakai_model_baru_dan_base_url_preset_benar() {
    assert_eq!(BASE_URL_GEMINI_PRESET, BASE_GEMINI);
    assert_eq!(Provider::Gemini.preset_base_url(), BASE_GEMINI);
    assert_eq!(
        Provider::Gemini.endpoint(),
        format!("{BASE_GEMINI}/chat/completions")
    );

    let config = OtakConfig::new(Provider::Gemini, None, "kunci-uji").unwrap();
    let spec = build_request(&config, "sistem", "halo", 16);
    assert_eq!(spec.url, format!("{BASE_GEMINI}/chat/completions"));
    assert!(spec.body.contains(MODEL_BARU), "{}", spec.body);
    assert!(!spec.body.contains("gemini-2.5-"), "{}", spec.body);

    let structured =
        build_structured_request(&config, "sistem", "halo", 16, SkemaKeluaran::Rencana, None);
    assert_eq!(
        structured.url,
        format!(
            "https://generativelanguage.googleapis.com/v1beta/models/{MODEL_BARU}:generateContent"
        )
    );

    // Konfigurasi yang modelnya terlanjur nama lama (mis. dari
    // jalur lama) tetap tidak mengirim nama usang itu.
    let mut basi = config.clone();
    basi.model = "gemini-2.5-flash".to_string();
    let spec = build_request(&basi, "sistem", "halo", 16);
    assert!(spec.body.contains(MODEL_BARU), "{}", spec.body);
    assert!(!spec.body.contains("gemini-2.5-"), "{}", spec.body);
}

#[test]
fn tes_sambungan_dari_simpanan_lama_langsung_model_baru() {
    struct TangkapTransport {
        badan: Mutex<Vec<String>>,
    }
    impl Transport for TangkapTransport {
        fn send(&self, spec: &HttpRequestSpec) -> Result<(u16, String), String> {
            self.badan.lock().unwrap().push(spec.body.clone());
            Ok((
                200,
                "{\"choices\":[{\"message\":{\"content\":\"siap\"}}]}".to_string(),
            ))
        }
    }
    let fake = Arc::new(TangkapTransport {
        badan: Mutex::new(Vec::new()),
    });
    let transport: Arc<dyn Transport> = fake.clone();
    // Persis cacat panel Bos: konfigurasi tersimpan masih
    // gemini-2.5-flash-lite; tes tidak boleh mencobanya lalu
    // fallback ke gemini-2.5-flash yang sama-sama 404.
    let mut config = OtakConfig::new(Provider::Gemini, None, "kunci-uji").unwrap();
    config.model = "gemini-2.5-flash-lite".to_string();
    let pesan = test_connection(&config, &transport).unwrap();
    assert!(pesan.contains(MODEL_BARU), "{pesan}");
    let badan = fake.badan.lock().unwrap();
    assert_eq!(badan.len(), 1, "{badan:?}");
    assert!(badan[0].contains(MODEL_BARU), "{}", badan[0]);
    assert!(!badan[0].contains("gemini-2.5-"), "{}", badan[0]);
}

#[test]
fn panel_menampilkan_model_dan_base_url_gemini_yang_benar() {
    let server = include_str!("../src/server.rs");
    // Bawaan + dropdown panel: hanya 3.5-flash-lite.
    assert!(server.contains("gemini: 'gemini-3.5-flash-lite'"));
    assert!(server.contains("gemini: ['gemini-3.5-flash-lite']"));
    assert!(!server.contains("gemini: 'gemini-2.5-flash-lite'"));
    assert!(!server.contains("gemini: ['gemini-2.5-flash-lite'"));
    assert!(!server.contains("'gemini-2.5-flash']"));
    // Base URL preset Gemini tampil apa adanya dan terkunci
    // untuk preset; status server membawa base_url +
    // free_models otoritatif dari otak.rs.
    assert!(server.contains("gemini: 'https://generativelanguage.googleapis.com/v1beta/openai'"));
    assert!(server.contains("otakTampilBaseUrl"));
    assert!(server.contains("el.readOnly = true"));
    assert!(server.contains("escape_json(p.preset_base_url())"));
    assert!(server.contains("\\\"free_models\\\":[{}]"));
    // Status jujur: tersimpan vs dicoba vs dipakai terpisah.
    assert!(server.contains("\\\"model_tersimpan\\\":{}"));
    assert!(server.contains("\\\"model_dicoba\\\":[{}]"));
    assert!(server.contains("\\\"model_dipakai\\\":{}"));
    assert!(server.contains("\\\"model_eksplisit\\\":{}"));
    // Dropdown Gemini dijamin memuat 3.5-flash-lite dan
    // tidak menawarkan gemini-2.5-*; label otomatis
    // menyebut model yang benar-benar dicoba.
    assert!(server.contains("daftar.unshift('gemini-3.5-flash-lite')"));
    assert!(server.contains("otomatis failover: ' + daftar.join(' -> ')"));
    // Textbox tetap terisi sesudah status/simpan, bukan
    // placeholder saja; combobox sinkron model tersimpan.
    assert!(server.contains("modelEl.value = modelTampil;"));
    assert!(server.contains("data.model_tersimpan || data.model"));
    assert!(server.contains("model_otomatis:"));
}

#[test]
fn semua_gemini_25_dimigrasikan_dan_tidak_pernah_dikirim() {
    // Bukan hanya flash/flash-lite persis: seluruh generasi
    // gemini-2.5-* (pro, varian bertanggal/preview, huruf
    // besar, prefix models/) dimigrasikan ke 3.5-flash-lite
    // di konfigurasi, kandidat, dan badan/URL permintaan.
    for lama in [
        "gemini-2.5-pro",
        "models/gemini-2.5-flash-001",
        "GEMINI-2.5-FLASH",
        "gemini-2.5-flash-lite-preview-09-2025",
        " models/models/gemini-2.5-pro ",
    ] {
        assert_eq!(normalisasi_model_gemini(lama), MODEL_BARU, "{lama}");
        let config = OtakConfig::new(Provider::Gemini, Some(lama), "kunci-uji").unwrap();
        assert_eq!(config.model, MODEL_BARU, "{lama}");
        assert_eq!(
            Provider::Gemini.kandidat_model(lama),
            [MODEL_BARU.to_string()],
            "{lama}"
        );
        let spec = build_request(&config, "sistem", "halo", 16);
        assert!(spec.body.contains(MODEL_BARU), "{lama}: {}", spec.body);
        assert!(!spec.body.contains("gemini-2.5-"), "{lama}: {}", spec.body);
        let structured =
            build_structured_request(&config, "sistem", "halo", 16, SkemaKeluaran::Rencana, None);
        assert!(
            structured
                .url
                .contains(&format!("/models/{MODEL_BARU}:generateContent")),
            "{lama}: {}",
            structured.url
        );
        assert!(!structured.url.contains("gemini-2.5-"), "{lama}");
    }
    // Konfigurasi yang modelnya diganti langsung ke nama
    // usang pun tidak mengirimnya: model efektif yang dipakai.
    let mut basi = OtakConfig::new(Provider::Gemini, Some(MODEL_BARU), "kunci-uji").unwrap();
    basi.model = "gemini-2.5-flash".to_string();
    assert_eq!(basi.model_efektif(), MODEL_BARU);
    let spec = build_request(&basi, "sistem", "halo", 16);
    assert!(spec.body.contains(MODEL_BARU), "{}", spec.body);
    assert!(!spec.body.contains("gemini-2.5-"), "{}", spec.body);
}

#[test]
fn request_hanya_ke_35_flash_lite_walau_404() {
    struct Selalu404 {
        dilihat: Mutex<Vec<HttpRequestSpec>>,
    }
    impl Transport for Selalu404 {
        fn send(&self, spec: &HttpRequestSpec) -> Result<(u16, String), String> {
            self.dilihat.lock().unwrap().push(spec.clone());
            Ok((
                404,
                "{\"error\":{\"message\":\"model no longer available\"}}".to_string(),
            ))
        }
    }
    // Status tersimpan 3.5-flash-lite: tes sambungan dan
    // panggilan guru hanya boleh mengirim satu permintaan,
    // ke 3.5-flash-lite, tanpa failover ke gemini-2.5-flash.
    let dir = temp_dir("hanya-35");
    let store = OtakStore::new(dir.join("otak.json"));
    store
        .save(OtakConfig::new(Provider::Gemini, Some(MODEL_BARU), "kunci-uji").unwrap())
        .unwrap();
    assert_eq!(store.status().model, MODEL_BARU);
    let config = store.config().unwrap();

    let fake = Arc::new(Selalu404 {
        dilihat: Mutex::new(Vec::new()),
    });
    let transport: Arc<dyn Transport> = fake.clone();
    let err = test_connection(&config, &transport).unwrap_err();
    assert!(err.contains(MODEL_BARU), "{err}");
    assert!(
        err.contains("Model yang dicoba: gemini-3.5-flash-lite"),
        "{err}"
    );
    {
        let dilihat = fake.dilihat.lock().unwrap();
        assert_eq!(dilihat.len(), 1, "{dilihat:?}");
        assert!(dilihat[0].body.contains(MODEL_BARU), "{}", dilihat[0].body);
        assert!(
            !dilihat[0].body.contains("gemini-2.5-"),
            "{}",
            dilihat[0].body
        );
    }
    let err = call_ai(
        &config,
        &transport,
        "sistem",
        "halo",
        16,
        std::time::Duration::ZERO,
    )
    .unwrap_err();
    assert!(err.contains(MODEL_BARU), "{err}");
    let dilihat = fake.dilihat.lock().unwrap();
    assert_eq!(dilihat.len(), 2, "{dilihat:?}");
    for spec in dilihat.iter() {
        assert!(spec.body.contains(MODEL_BARU), "{}", spec.body);
        assert!(!spec.body.contains("gemini-2.5-"), "{}", spec.body);
    }
    // Status jujur sesudah gagal: dicoba 3.5, belum ada yang
    // menjawab, tidak diklaim berhasil/tersimpan lain.
    let status = store.status();
    assert_eq!(status.model, MODEL_BARU);
    assert_eq!(status.model_dicoba, [MODEL_BARU.to_string()]);
    assert_eq!(status.model_dipakai, None);
    assert!(status.describe().contains("Belum ada model yang menjawab"));
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn status_jujur_bila_failover_lain_yang_menjawab() {
    struct FailoverGroq {
        calls: Mutex<usize>,
    }
    impl Transport for FailoverGroq {
        fn send(&self, _spec: &HttpRequestSpec) -> Result<(u16, String), String> {
            let mut calls = self.calls.lock().unwrap();
            *calls += 1;
            Ok(if *calls == 1 {
                (
                    404,
                    "{\"error\":{\"message\":\"model not found\"}}".to_string(),
                )
            } else {
                (
                    200,
                    "{\"choices\":[{\"message\":{\"content\":\"siap\"}}]}".to_string(),
                )
            })
        }
    }
    let dir = temp_dir("failover-jujur");
    let store = OtakStore::new(dir.join("otak.json"));
    let config = OtakConfig::new(Provider::Groq, None, "kunci-uji").unwrap();
    assert_eq!(config.model, "openai/gpt-oss-120b");
    store.save(config.clone()).unwrap();
    let transport: Arc<dyn Transport> = Arc::new(FailoverGroq {
        calls: Mutex::new(0),
    });
    let pesan = test_connection(&config, &transport).unwrap();
    assert!(pesan.contains("openai/gpt-oss-20b"), "{pesan}");
    assert!(pesan.contains("bukan model tersimpan"), "{pesan}");
    let status = store.status();
    assert_eq!(status.model, "openai/gpt-oss-120b");
    assert_eq!(
        status.model_dicoba,
        [
            "openai/gpt-oss-120b".to_string(),
            "openai/gpt-oss-20b".to_string()
        ]
    );
    assert_eq!(status.model_dipakai.as_deref(), Some("openai/gpt-oss-20b"));
    let describe = status.describe();
    assert!(
        describe.contains("model tersimpan openai/gpt-oss-120b"),
        "{describe}"
    );
    assert!(
        describe
            .contains("benar-benar dipakai: openai/gpt-oss-20b (failover; bukan model tersimpan)"),
        "{describe}"
    );
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn model_eksplisit_gemini_persisten_dan_menang_di_planner() {
    // Simpan eksplisit 3.5-flash-lite: flag eksplisit ikut
    // persisten sesudah muat ulang, env tier basi
    // gemini-2.5-flash tidak menimpanya di jalur Cepat
    // maupun Dalam, dan retarget model kosong (textbox
    // kosong sesudah simpan) mempertahankan model tersimpan.
    let dir = temp_dir("eksplisit-persisten");
    let path = dir.join("otak.json");
    let store = OtakStore::new(path.clone());
    let eksplisit = OtakConfig::new(Provider::Gemini, Some(MODEL_BARU), "kunci-uji").unwrap();
    assert!(eksplisit.model_eksplisit);
    store.save(eksplisit).unwrap();
    let dimuat = OtakStore::new(path);
    let config = dimuat.config().unwrap();
    assert_eq!(config.model, MODEL_BARU);
    assert!(config.model_eksplisit, "flag eksplisit wajib persisten");
    assert!(dimuat.status().model_eksplisit);
    for tier in [ModelTier::Kecil, ModelTier::Kuat] {
        let turun = config_untuk_tier(
            &config,
            tier,
            Some("gemini-2.5-flash"),
            Some("gemini-2.5-flash-lite"),
        );
        assert_eq!(turun.model, MODEL_BARU, "{tier:?}");
    }
    let retarget = config.retarget(Provider::Gemini, None).unwrap();
    assert_eq!(retarget.model, MODEL_BARU);
    assert!(retarget.model_eksplisit);

    // Model eksplisit lain pun dihormati planner: env tier
    // tidak menggantinya, kandidat pertamanya model itu.
    let lain =
        OtakConfig::new(Provider::Gemini, Some("gemini-uji-eksplisit"), "kunci-uji").unwrap();
    let turun = config_untuk_tier(
        &lain,
        ModelTier::Kuat,
        Some("gemini-2.5-flash"),
        Some("gemini-2.5-flash"),
    );
    assert_eq!(turun.model, "gemini-uji-eksplisit");
    assert_eq!(
        Provider::Gemini.kandidat_model(&turun.model)[0],
        "gemini-uji-eksplisit"
    );
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn planner_plan_dan_patch_hanya_model_eksplisit_tersimpan() {
    struct TangkapGemini {
        dilihat: Mutex<Vec<HttpRequestSpec>>,
    }
    impl Transport for TangkapGemini {
        fn send(&self, spec: &HttpRequestSpec) -> Result<(u16, String), String> {
            self.dilihat.lock().unwrap().push(spec.clone());
            let teks = if spec.body.contains("tugas-uji") {
                "{\\\"id_tugas\\\":\\\"tugas-uji\\\",\\\"nonce\\\":\\\"nonce-uji\\\",\\\"hash_rencana\\\":\\\"hash-uji\\\",\\\"summary\\\":\\\"ok\\\",\\\"steps\\\":[\\\"buka chrome\\\"]}"
            } else {
                "{\\\"summary\\\":\\\"ok\\\",\\\"steps\\\":[\\\"buka chrome\\\"]}"
            };
            Ok((
                200,
                format!(
                    "{{\"candidates\":[{{\"content\":{{\"parts\":[{{\"text\":\"{teks}\"}}]}}}}]}}"
                ),
            ))
        }
    }
    let dir = temp_dir("planner-eksplisit");
    let store = Arc::new(OtakStore::new(dir.join("otak.json")));
    store
        .save(OtakConfig::new(Provider::Gemini, Some(MODEL_BARU), "kunci-uji").unwrap())
        .unwrap();
    let fake = Arc::new(TangkapGemini {
        dilihat: Mutex::new(Vec::new()),
    });
    let planner =
        OtakPlanner::with_transport(Arc::clone(&store), fake.clone() as Arc<dyn Transport>);
    let apps: std::collections::BTreeSet<String> = ["chrome".to_string()].into_iter().collect();
    for tier in [ModelTier::Kecil, ModelTier::Kuat] {
        let request = PlanRequest::new("buka chrome", &apps)
            .unwrap()
            .with_tier(tier);
        planner.plan(&request).unwrap();
    }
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
    let dilihat = fake.dilihat.lock().unwrap();
    assert_eq!(dilihat.len(), 3, "{dilihat:?}");
    for spec in dilihat.iter() {
        assert!(
            spec.url
                .contains(&format!("/models/{MODEL_BARU}:generateContent")),
            "{}",
            spec.url
        );
        assert!(!spec.url.contains("gemini-2.5-"), "{}", spec.url);
        assert!(!spec.body.contains("gemini-2.5-"), "{}", spec.body);
    }
    let status = store.status();
    assert_eq!(status.model, MODEL_BARU);
    assert_eq!(status.model_dicoba, [MODEL_BARU.to_string()]);
    assert_eq!(status.model_dipakai.as_deref(), Some(MODEL_BARU));
    let _ = std::fs::remove_dir_all(&dir);
}
