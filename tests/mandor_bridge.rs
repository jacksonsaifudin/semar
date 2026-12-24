//! Regresi pengerasan bridge Mandor dan gerbang rencana AI.

use std::collections::BTreeSet;

use semar::approval::ApprovalStore;
use semar::command::Action;
use semar::mandor::{hmac_sha256_hex, validate_plan, MandorConfig, Plan, PlanRequest};
use semar::sandbox::{validate_relative_path, Sandbox};
use semar::server::{json_bool_field, json_number_array, json_samples};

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
fn persetujuan_blocked_tidak_bisa_didaftarkan() {
    let store = ApprovalStore::new(120);
    let blocked = Action::Read {
        path: std::path::PathBuf::from(".semar-audit.log"),
    };
    assert!(store.request_origin_risky(blocked, 1_000).is_err());
}

#[test]
fn hmac_vektor_resmi_dan_path_trailing_slash() {
    assert_eq!(
        hmac_sha256_hex("Jefe", "what do ya want for nothing?"),
        "5bdcc146bf60754e6a042426089575c75a003f089d2739839dec58b964ec3843"
    );
    assert!(MandorConfig::parse(
        "http://127.0.0.1:8791/plan/",
        Some("token-bridge-123456".to_string())
    )
    .is_err());
}
