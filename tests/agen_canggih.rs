//! Tahap agen canggih: bahasa alami kendali nyata, baca
//! layar terstruktur, failover banyak API Otak AI.
use semar::command::parse_command;
use semar::otak_lokal::{tafsir, BelajarView};
use std::collections::BTreeSet;

fn apps() -> BTreeSet<String> {
    ["chrome", "notepad", "calculator", "explorer"]
        .iter()
        .map(|s| s.to_string())
        .collect()
}
fn langkah(f: &str) -> Vec<String> {
    tafsir(f, &apps(), &BelajarView::default())
        .unwrap_or_else(|| panic!("{f} tidak ditafsir"))
        .langkah
}

#[test]
fn bahasa_alami_kendali_nyata() {
    assert_eq!(langkah("baca layar"), ["rincian layar"]);
    assert_eq!(langkah("tolong baca layar saya"), ["rincian layar"]);
    assert_eq!(langkah("apa isi layar saya"), ["rincian layar"]);
    // Langkah putar YouTube terverifikasi di Chrome (bukan
    // sekadar membuka halaman hasil pencarian).
    assert_eq!(
        langkah("putar video kucing lucu di youtube"),
        ["putar youtube chrome kucing lucu"]
    );
    assert_eq!(langkah("baca gmail saya"), ["baca gmail chrome"]);
    assert_eq!(langkah("cek email masuk"), ["baca gmail chrome"]);
    let aksi =
        parse_command("ingatkan aku jam 7 malam untuk istirahat", &apps()).expect("ingatkan aku");
    assert!(format!("{aksi:?}").contains("clock: Some"), "{aksi:?}");
}

use semar::otak::{call_ai_deadline, HttpRequestSpec, OtakConfig, Provider, Transport};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

struct AntreTransport {
    balasan: Mutex<Vec<Result<(u16, String), String>>>,
}
impl Transport for AntreTransport {
    fn send(&self, _spec: &HttpRequestSpec) -> Result<(u16, String), String> {
        let mut q = self.balasan.lock().unwrap();
        if q.is_empty() {
            return Err("antre habis".into());
        }
        q.remove(0)
    }
}
fn ok_teks(teks: &str) -> Result<(u16, String), String> {
    Ok((
        200,
        format!(r#"{{"choices":[{{"message":{{"content":"{teks}"}}}}]}}"#),
    ))
}

#[test]
fn failover_banyak_api_tanpa_penolakan_ke_bos() {
    // Utama menolak (403 policy), model berikutnya 404,
    // cadangan kuota 429, cadangan berikutnya menjawab.
    let mut config = OtakConfig::new(Provider::Gemini, None, "kunci-utama").unwrap();
    config.cadangan = vec![
        OtakConfig::new(Provider::Groq, None, "kunci-groq").unwrap(),
        OtakConfig::new(Provider::OpenRouter, None, "kunci-or").unwrap(),
    ];
    let transport: Arc<dyn Transport> = Arc::new(AntreTransport {
        balasan: Mutex::new(vec![
            Ok((403, r#"{"error":"policy refusal"}"#.into())),
            Ok((429, r#"{"error":"quota"}"#.into())),
            Ok((404, r#"{"error":"model not found"}"#.into())),
            ok_teks("siap Bos"),
        ]),
    });
    let hasil = call_ai_deadline(
        &config,
        &transport,
        "sistem",
        "halo",
        64,
        Duration::from_millis(1),
        Duration::from_secs(5),
        Instant::now() + Duration::from_secs(30),
    )
    .expect("failover harus menjawab");
    assert!(hasil.contains("siap Bos"), "{hasil}");
}

#[test]
fn failover_timeout_pindah_penyedia() {
    let mut config = OtakConfig::new(Provider::Gemini, None, "kunci-utama").unwrap();
    config.cadangan = vec![OtakConfig::new(Provider::Groq, None, "kunci-groq").unwrap()];
    let transport: Arc<dyn Transport> = Arc::new(AntreTransport {
        balasan: Mutex::new(vec![
            Err("penyedia tidak menjawab dalam batas waktu".into()),
            ok_teks("dari cadangan"),
        ]),
    });
    let hasil = call_ai_deadline(
        &config,
        &transport,
        "sistem",
        "halo",
        64,
        Duration::from_millis(1),
        Duration::from_secs(5),
        Instant::now() + Duration::from_secs(30),
    )
    .expect("timeout harus pindah");
    assert!(hasil.contains("dari cadangan"), "{hasil}");
}
