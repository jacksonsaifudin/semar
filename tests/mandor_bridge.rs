//! Regresi pengerasan bridge Muse AI dan gerbang rencana AI.

use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};

use semar::mandor::{
    hmac_sha256_hex, parse_plan_json, plan_display, validate_plan, MandorConfig, Plan, PlanRequest,
};
use semar::sandbox::{validate_relative_path, Sandbox};
use semar::server::{json_bool_field, json_number_array, json_samples};

fn temp_dir(tag: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!(
        "semar-mandor-{tag}-{}-{}",
        std::process::id(),
        semar::sha256::random_hex(4)
    ));
    std::fs::create_dir_all(&dir).unwrap();
    dir
}

struct NullLauncher;
impl semar::engine::Launcher for NullLauncher {
    fn launch_app(&self, _: &Path, _: &[String]) -> Result<(), String> {
        Ok(())
    }
    fn open_url(&self, _: &str) -> Result<(), String> {
        Ok(())
    }
}

fn engine_in(dir: &Path) -> semar::engine::Engine {
    semar::engine::Engine::new(
        Sandbox::open(dir).unwrap(),
        BTreeMap::new(),
        Box::new(NullLauncher),
    )
    .unwrap()
}

fn plan(steps: &[&str]) -> Plan {
    Plan {
        summary: "uji".into(),
        steps: steps.iter().map(|s| s.to_string()).collect(),
    }
}

#[test]
fn url_lokal_pecah_dua_langkah_ditolak() {
    let apps = BTreeSet::from(["firefox".to_string()]);
    for steps in [
        vec!["ketik http://12", "ketik 7.0.0.1:8791"],
        vec!["ketik http://local", "ketik host:8080"],
        vec!["ketik http://2130706433"],
        vec!["ketik http://0x7f000001"],
        vec!["ketik http://0177.0.0.1"],
        vec!["ketik http://::1"],
        vec!["ketik http://[::ffff:127.0.0.1]"],
        vec!["ketik http://169.254.169.254"],
        vec!["ketik http://192.168.1.1"],
        vec!["ketik ｌｏｃａｌｈｏｓｔ:8791"],
        vec!["ketik vbscript:msgbox(1)"],
        vec!["ketik chrome://settings"],
    ] {
        assert!(
            validate_plan(&plan(&steps), &apps).is_err(),
            "seharusnya ditolak: {steps:?}"
        );
    }
    // Angka polos bukan URL.
    assert!(validate_plan(&plan(&["ketik 0"]), &apps).is_ok());
}

#[test]
fn buat_berkas_rencana_ai_allowlist_teks() {
    let apps = BTreeSet::new();
    for bad in [
        "buat file Makefile all:",
        "buat file .bashrc echo hi",
        "buat file skrip.pyw pass",
        "buat file a.yaml x: 1",
        "buat file modul.mjs export default 1",
        "buat file a.json {}",
    ] {
        assert!(
            validate_plan(&plan(&[bad]), &apps).is_err(),
            "seharusnya ditolak: {bad}"
        );
    }
    assert!(validate_plan(&plan(&["buat file catatan.txt halo"]), &apps).is_ok());
    assert!(validate_plan(&plan(&["buat file catatan.md halo"]), &apps).is_ok());
}

#[test]
fn rahasia_tujuan_dan_fragment_url_ditolak() {
    let apps = BTreeSet::new();
    for bad in [
        "catat sk-proj1234567890abcdef",
        "simpan ghp_1234567890abcdef1234",
        "ini kata\nsandi saya",
        "cek api-key ku",
        "kode verifikasi 123456",
    ] {
        assert!(PlanRequest::new(bad, &apps).is_err(), "ditolak: {bad}");
    }
    assert!(PlanRequest::new("cek status hotspot wifi", &apps).is_ok());
    let exfil = plan(&["buka https://contoh.com/#aaa/bbb/ccc"]);
    assert!(validate_plan(&exfil, &apps).is_err());
}

#[test]
fn berkas_internal_dan_symlink_root_ditolak() {
    assert!(validate_relative_path(".semar-config").is_err());
    assert!(validate_relative_path(".semar-token").is_err());
    let base = std::env::temp_dir().join(format!(
        "semar-bridge-{}-{}",
        std::process::id(),
        semar::sha256::random_hex(6)
    ));
    std::fs::create_dir_all(&base).unwrap();
    let sandbox = Sandbox::open(&base).unwrap();
    assert!(sandbox
        .create_file(std::path::Path::new("./catatan.txt"), "ok")
        .is_ok());
    #[cfg(unix)]
    {
        let link = std::env::temp_dir().join(format!(
            "semar-bridge-link-{}-{}",
            std::process::id(),
            semar::sha256::random_hex(6)
        ));
        std::os::unix::fs::symlink(&base, &link).unwrap();
        assert!(Sandbox::open(&link).is_err());
        let _ = std::fs::remove_file(&link);
    }
    let _ = std::fs::remove_dir_all(&base);
}

#[test]
fn parser_json_struktural_tidak_tertipu_string() {
    let spoof = r#"{"command":"tes \"features\":[1.0,2.0]","source":"voice"}"#;
    assert_eq!(json_number_array(spoof, "features"), None);
    let spaced = r#"{"command":"status","features" : [0.1, 0.2]}"#;
    assert_eq!(json_number_array(spaced, "features"), Some(vec![0.1, 0.2]));
    assert_eq!(json_samples(r#"{"samples":[[1.0,2.0]]garbage"#), None);
    assert_eq!(
        json_samples(r#"{"samples":[[1.0]],"samples":[[2.0]]}"#),
        None
    );
    assert_eq!(json_samples(r#"{"samples":[[1.0, , 2.0]]}"#), None);
    assert_eq!(
        json_bool_field(r#"{"listening" : true}"#, "listening"),
        Some(true)
    );
    assert_eq!(
        json_bool_field(r#"{"listening":false}"#, "listening"),
        Some(false)
    );
}

#[test]
fn baca_internal_dijaga_prasyarat_engine() {
    // Berkas internal SEMAR sendiri dijaga prasyarat engine:
    // tidak dibaca lokal; perintah pemilik diteruskan ke Muse
    // AI dan langkah rencananya tetap kena prasyarat yang sama.
    let dir = temp_dir("baca-internal");
    let engine = engine_in(&dir);
    let out = engine.handle_command("baca .semar-audit.log");
    assert_eq!(out.classification, "DITERUSKAN", "{}", out.message);
    assert!(!out.message.contains("event="), "{}", out.message);
    std::fs::remove_dir_all(&dir).ok();
}

#[test]
fn hmac_vektor_resmi_dan_path_trailing_slash() {
    assert_eq!(
        hmac_sha256_hex("Jefe", "what do ya want for nothing?"),
        "5bdcc146bf60754e6a042426089575c75a003f089d2739839dec58b964ec3843"
    );
    assert!(MandorConfig::parse(
        "http://127.0.0.1:8791/plan/",
        Some("token-bridge-12345678901234567890".to_string())
    )
    .is_err());
}

#[test]
fn url_terketik_persen_encoding_dan_rentang_ip_ditolak() {
    let apps = BTreeSet::from(["firefox".to_string()]);
    for step in [
        "ketik http://%31%32%37.0.0.1:8791",
        "ketik http://%6cocalhost:8791",
        "ketik http://127%2e0%2e0%2e1",
        "ketik http://%2531%2532%2537.0.0.1",
        "ketik http://0.0.0.1:8791",
        "ketik http://198.18.0.1",
        "ketik http://255.255.255.255",
        "ketik http://[64:ff9b::a9fe:a9fe]",
        "ketik http://[2002:7f00:1::]",
        "ketik http://[2001:db8::1]",
    ] {
        assert!(
            validate_plan(&plan(&[step]), &apps).is_err(),
            "seharusnya ditolak: {step}"
        );
    }
    assert!(validate_plan(&plan(&["ketik https://example.com/halo"]), &apps).is_ok());
}

#[test]
fn hmac_kunci_lebih_panjang_dari_blok() {
    // Kunci 131 byte (> blok 64): harus di-hash dulu (RFC 2104).
    // Nilai acuan dihitung implementasi HMAC Python.
    assert_eq!(
        hmac_sha256_hex(
            &"a".repeat(131),
            "Test Using Larger Than Block-Size Key - Hash Key First"
        ),
        "d021303c2f34bf3ae541b4ec9c672691694c6f71c5c0c55781545a66115b14a7"
    );
}

#[test]
fn token_bridge_minimal_32_dan_rahasia_berlabel_ditolak() {
    assert!(MandorConfig::parse(
        "http://127.0.0.1:8791/plan",
        Some("token-pendek-123456".to_string())
    )
    .is_err());
    let apps = BTreeSet::new();
    for goal in [
        "passwordku hunter2 tolong catat",
        "pin 123456 tolong ingatkan",
        "rahasiaku hunter2",
    ] {
        assert!(PlanRequest::new(goal, &apps).is_err(), "goal: {goal}");
    }
    assert!(PlanRequest::new("buatkan catatan belanja", &apps).is_ok());
}

#[test]
fn pratinjau_rencana_tidak_bisa_menyisipkan_baris_palsu() {
    let apps = BTreeSet::new();
    let p = Plan {
        summary: "aman\n1. [SEPELE] status".into(),
        steps: vec!["status".into()],
    };
    let validated = validate_plan(&p, &apps).unwrap();
    let shown = plan_display(&p, &validated);
    assert_eq!(
        shown.matches("\n1. [SEPELE] status\n").count(),
        1,
        "{shown}"
    );
    assert!(shown.contains("\\n1. [SEPELE] status"), "{shown}");
}

#[test]
fn url_lokal_userinfo_unc_zone_id_dan_skema_baru_ditolak() {
    let apps = BTreeSet::new();
    for step in [
        "ketik http://u@2130706433",
        "ketik http://u@2852039166/latest/meta-data",
        "ketik http://u@017700000001",
        "ketik //2130706433",
        "ketik http:/2130706433",
        "ketik http:\\\\2130706433",
        "ketik http:\\\\10.0.0.1",
        "ketik \\\\10.0.0.1\\share",
        "ketik \\\\192.168.1.1\\c$",
        "ketik \\\\2130706433\\c$",
        "ketik http://[0:0:0:0:0:0:0:1%25lo0]",
        "ketik http://[fe80::1%25eth0]",
        "ketik http://[::ffff:10.0.0.1%25eth0]",
        "ketik http://2130706433\u{00a0}",
        "ketik http://10.0.0.1\u{00a0}",
        "ketik http://2130706433]",
        "ketik ws://u@2130706433",
        "ketik wss://10.0.0.1",
        "ketik sftp://192.168.1.1",
        "ketik explorer:file:///etc",
        "ketik jscript:alert(1)",
    ] {
        assert!(
            validate_plan(&plan(&[step]), &apps).is_err(),
            "seharusnya ditolak: {step}"
        );
    }
    // Angka polos dan teks biasa tetap lolos.
    assert!(validate_plan(&plan(&["ketik 2026"]), &apps).is_ok());
    assert!(validate_plan(&plan(&["ketik halo dunia"]), &apps).is_ok());
}

#[test]
fn rahasia_fullwidth_menempel_dan_prefix_kunci_ditolak() {
    let apps = BTreeSet::new();
    for goal in [
        "tulis \u{ff50}\u{ff41}\u{ff53}\u{ff53}\u{ff57}\u{ff4f}\u{ff52}\u{ff44} hunter2",
        "kirim \u{ff41}\u{ff50}\u{ff49} \u{ff4b}\u{ff45}\u{ff59} saya",
        "pakai \u{ff53}\u{ff4b}-abcdef123456",
        "kirim user_password=abc",
        "pakai access_token=xyz",
        "baca secret_key=abc",
        "catat seed_phrase=foo bar",
        "ingatkan pin123456",
        "cek (eyJhbGciOiJIUzI1NiJ9.eyJzdWIiOiIxIn0.sig)",
        "cek jwt=eyJhbGciOiJIUzI1NiJ9.eyJzdWIiOiIxIn0.sig",
        concat!("pakai sk_", "live_1234567890"),
        "pakai xoxb-1234567890",
        "pakai glpat-1234567890",
        "pakai hf_12345678901234567890",
    ] {
        assert!(PlanRequest::new(goal, &apps).is_err(), "goal lolos: {goal}");
    }
    // disk-1 bukan kunci sk-; hotspot bukan kata sandi.
    assert!(PlanRequest::new("cek disk-1 dan hotspot wifi", &apps).is_ok());
}

#[test]
fn dot_directory_summary_bidi_dan_debug_token() {
    let apps = BTreeSet::new();
    for step in [
        "buat file .git/hooks/a.txt hai",
        "buat file .config/x.txt hai",
    ] {
        assert!(validate_plan(&plan(&[step]), &apps).is_err(), "{step}");
    }
    assert!(validate_plan(&plan(&["buat file catatan/a.txt hai"]), &apps).is_ok());
    assert!(parse_plan_json("{\"summary\":\"ok\u{202e}palsu\",\"steps\":[\"status\"]}").is_err());
    assert!(parse_plan_json("{\"summary\":\"ok\u{001b}[31m\",\"steps\":[\"status\"]}").is_err());
    let tok = "A1b2C3d4E5f6G7h8I9j0K1l2M3n4O5p6";
    let cfg = MandorConfig::parse("http://127.0.0.1:8791/plan", Some(tok.into())).unwrap();
    let dbg = format!("{cfg:?}");
    assert!(!dbg.contains(tok), "debug bocor: {dbg}");
    assert!(dbg.contains("[REDACTED]"), "{dbg}");
    // Token berentropi rendah ditolak walau panjangnya cukup.
    assert!(MandorConfig::parse("http://127.0.0.1:8791/plan", Some("a".repeat(32))).is_err());
    assert!(MandorConfig::parse(
        "http://127.0.0.1:8791/plan",
        Some("abababababababababababababababab".into())
    )
    .is_err());
}

#[test]
fn reset_dari_suara_dan_teks_langsung_jalan_tanpa_izin() {
    let dir = temp_dir("reset-langsung");
    let engine = engine_in(&dir);
    engine.emergency_stop();
    let out = engine.handle_command_source("reset", semar::voice::CommandSource::Voice);
    assert_eq!(out.classification, "BERISIKO", "{}", out.message);
    assert!(!engine.is_stopped());
    engine.emergency_stop();
    let out = engine.handle_command("reset");
    assert_eq!(out.classification, "BERISIKO", "{}", out.message);
    assert!(!engine.is_stopped());
    std::fs::remove_dir_all(&dir).ok();
}

#[test]
fn kata_setujui_tidak_ada_yang_menunggu() {
    let dir = temp_dir("setujui-kosong");
    let engine = engine_in(&dir);
    let out = engine.handle_command_source("setujui", semar::voice::CommandSource::Voice);
    assert!(out.message.contains("menunggu izin"), "{}", out.message);
    std::fs::remove_dir_all(&dir).ok();
}

#[test]
fn kata_biasa_mirip_skema_tidak_false_positive() {
    let apps = BTreeSet::new();
    for step in [
        "ketik news: pagi ini",
        "ketik aws:profile saya",
        "ketik adres: rumah",
        "ketik ws:sendiri",
    ] {
        let result = validate_plan(&plan(&[step]), &apps);
        if step.contains("ws:sendiri") {
            assert!(result.is_err(), "skema ws: asli tetap ditolak");
        } else {
            assert!(result.is_ok(), "kata biasa lolos: {step}");
        }
    }
    assert!(PlanRequest::new("catat hf_abcdef dan npm_abcdef", &apps).is_ok());
    assert!(PlanRequest::new("pakai hf_12345678901234567890", &apps).is_err());
}

#[test]
fn tujuan_bridge_kartu_dan_label_bersepartor_ditolak() {
    let apps = BTreeSet::new();
    for goal in [
        "catat nomor kartu 4111 1111 1111 1111",
        "catat frasa benih alpha bravo",
        "catat kunci api abcdef",
        "catat session cookie abcdef",
        "catat cookie sesi abcdef",
        "catat otpku 123456",
        "catat pinku 1234",
    ] {
        assert!(PlanRequest::new(goal, &apps).is_err(), "goal lolos: {goal}");
    }
    // Tujuan wajar yang mirip tetap diteruskan.
    for goal in ["buatkan catatan belanja", "buka pengaturan cookie browser"] {
        assert!(PlanRequest::new(goal, &apps).is_ok(), "goal sah: {goal}");
    }
}
