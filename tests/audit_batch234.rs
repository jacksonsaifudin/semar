//! Regresi audit batch 2-4: receipt JWT/label/kutip tunggal,
//! prompt bridge tanpa izin, daftar kata wake JS satu sumber,
//! bukakan/bukain, pesan eksekusi langsung, sapaan ganda,
//! 429, dan URL/prefiks case-insensitive. Kebijakan pemilik:
//! tanpa BLOCK, tanpa izin; BERISIKO hanya label audit.

use std::collections::BTreeSet;

use semar::command::{
    is_known_command_start, parse_command, strip_wake_call, validate_url, wake_call_rest, Action,
};
use semar::mandor::PlanRequest;
use semar::memory::reference_request;
use semar::receipt::sanitize_text;
use semar::routing::{classify, LocalMatch, PrivacyState, Route};

fn apps() -> BTreeSet<String> {
    ["chrome".to_string()].into_iter().collect()
}

#[test]
fn receipt_jwt_utuh_tidak_bocor() {
    // JWT sintetis dirakit dari potongan supaya literalnya
    // tidak memicu pemindai rahasia; isinya bukan kredensial.
    let jwt = [
        "eyJhbGciOiJIUzI1NiIsInR5cCI6IkpXVCJ9",
        "eyJzdWIiOiIxMjM0NTY3ODkwIn0",
        "SflKxwRJSMeKKF2QT4fwpMeJf36POk6yJVadQssw5c",
    ]
    .join(".");
    let out = sanitize_text(&format!("login {jwt} selesai"));
    assert!(!out.contains(&jwt), "{out}");
    assert!(!out.contains("eyJhbGci"), "{out}");
    // JWT pendek bertitik pun tidak lolos utuh.
    let short = sanitize_text("sesi abc12345.def67890.ghi12345 aktif");
    assert!(!short.contains("abc12345.def67890"), "{short}");
}

#[test]
fn receipt_nama_berkas_versi_ip_tetap_terbaca() {
    // Penjaga over-redaction: titik saja bukan rahasia.
    let out = sanitize_text("buka file.v1.txt versi 1.2.3 host 192.168.1.10 don't");
    assert!(out.contains("file.v1.txt"), "{out}");
    assert!(out.contains("1.2.3"), "{out}");
    assert!(out.contains("192.168.1.10"), "{out}");
    assert!(out.contains("don't"), "{out}");
}

#[test]
fn receipt_label_pwd_pass_cookie_basic() {
    for raw in [
        "pwd hunter2x",
        "pass hunter2x",
        "pwd=hunter2x",
        "cookie sesiabc123xyz",
        "cookie: sesiabc123xyz",
        "Authorization: Basic dXNlcjpwYXNz",
        "authorization basic dXNlcjpwYXNz",
    ] {
        let out = sanitize_text(raw);
        assert!(!out.contains("hunter2x"), "{raw} -> {out}");
        assert!(!out.contains("sesiabc123xyz"), "{raw} -> {out}");
        assert!(!out.contains("dXNlcjpwYXNz"), "{raw} -> {out}");
    }
    // Kata biasa yang memuat label sebagai subkata tidak ikut.
    let out = sanitize_text("compass passwordless basic");
    assert!(out.contains("compass"), "{out}");
}

#[test]
fn receipt_kutip_tunggal_panjang_digenerikkan() {
    let out = sanitize_text(
        "isi 'layar rahasia yang sangat panjang sekali melebihi empat puluh karakter' selesai",
    );
    assert!(!out.contains("layar rahasia"), "{out}");
    assert!(out.contains("[kutipan]"), "{out}");
    // Kutip tunggal pendek (nama tombol) tetap terbaca.
    let short = sanitize_text("klik 'Simpan' sekarang");
    assert!(short.contains("Simpan"), "{short}");
}

#[test]
fn bridge_prompt_tanpa_izin_tanpa_larangan_usang() {
    let bridge = include_str!("../examples/mandor-bridge.py");
    for stale in [
        "menunggu persetujuan",
        "Jangan hapus, kata sandi, uang",
        "SEMAR menolak seluruh rencana",
    ] {
        assert!(!bridge.contains(stale), "bridge masih memuat: {stale}");
    }
    assert!(
        bridge.contains("langsung"),
        "prompt menyebut eksekusi langsung"
    );
    assert!(bridge.contains("BERISIKO"), "label audit disebut");
}

#[test]
fn daftar_kata_wake_js_satu_sumber_dengan_rust() {
    // Kata yang dulu hilang dari JS: perintah suara "smart rm ..."
    // tidak boleh dibuang HUD.
    for word in [
        "rm", "del", "bash", "rename", "kill", "remember", "forget", "gas", "beli", "alarm",
        "timer", "catatan", "tambah", "unlink", "format", "chmod", "pwsh", "zsh", "sh",
    ] {
        assert!(is_known_command_start(word), "Rust kenal {word}");
    }
    let server = include_str!("../src/server.rs");
    // JS tidak boleh daftar literal tangan yang bisa tertinggal:
    // daftar digenerate dari sumber Rust yang sama.
    assert!(
        !server.contains("var WAKE_COMMAND_WORDS = ['"),
        "WAKE_COMMAND_WORDS JS masih literal tangan"
    );
    assert!(
        server.contains("WAKE_COMMAND_WORDS"),
        "server mengenerate WAKE_COMMAND_WORDS"
    );
    let command = include_str!("../src/command.rs");
    assert!(
        command.contains("pub const WAKE_COMMAND_WORDS"),
        "satu sumber kebenaran di command.rs"
    );
}

#[test]
fn bukakan_bukain_reference_request() {
    for raw in ["bukakan folder proyekku", "bukain folder proyekku"] {
        let req = reference_request(raw).unwrap_or_else(|| panic!("{raw}"));
        assert_eq!(req.reference, "folder proyekku", "{raw}");
    }
    for raw in ["bukakan browserku", "bukain browserku", "buka browserku"] {
        let req = reference_request(raw).unwrap_or_else(|| panic!("{raw}"));
        assert_eq!(req.reference, "browserku", "{raw}");
    }
}

#[test]
fn bukain_dihitung_kata_aksi_routing() {
    // Tiga aksi tanpa penghubung urutan naik ke model kuat;
    // bukain harus terhitung seperti bukakan/buka.
    let decision = classify("bukain editor tutup editor buka browser", LocalMatch::Miss);
    assert_eq!(decision.route, Route::ModelKuat, "{decision:?}");
    let decision = classify("bukakan editor tutup editor buka browser", LocalMatch::Miss);
    assert_eq!(decision.route, Route::ModelKuat, "{decision:?}");
}

#[test]
fn pesan_plan_request_eksekusi_langsung() {
    // Tujuan sensitif belum persis diterima bridge untuk
    // ditafsirkan dan langsung dijalankan, tanpa persetujuan.
    let req = PlanRequest::new("hapus berkas lama", &BTreeSet::new()).unwrap();
    let json = req.to_json();
    assert!(!json.contains("setuju"), "{json}");
    assert!(json.contains("langsung"), "{json}");
}

#[test]
fn pesan_privasi_eksekusi_langsung() {
    let text = PrivacyState::default().status_text();
    assert!(!text.contains("pratinjau"), "{text}");
    assert!(!text.contains("klik"), "{text}");
    assert!(text.contains("langsung"), "{text}");
}

#[test]
fn sapaan_ganda_sampai_tiga_rust() {
    assert_eq!(strip_wake_call("eh hei semar buka chrome"), "buka chrome");
    assert_eq!(strip_wake_call("eh hei halo semar status"), "status");
    assert_eq!(
        wake_call_rest("eh hei smart buka chrome"),
        Some(("buka chrome", false))
    );
    // Lebih dari tiga sapaan bukan panggilan.
    assert_eq!(wake_call_rest("eh hei halo woi semar status"), None);
}

#[test]
fn sapaan_ganda_js_loop_maks_tiga() {
    let server = include_str!("../src/server.rs");
    // Kedua fungsi JS meloop sapaan, bukan slice(1) sekali.
    assert!(
        server.matches("greetCount").count() >= 2,
        "JS isWakeCall/isWakeOnly meloop sapaan maks 3"
    );
}

#[test]
fn http_429_reason_too_many_requests() {
    let server = include_str!("../src/server.rs");
    assert!(
        server.contains("429 => \"Too Many Requests\""),
        "reason 429"
    );
}

#[test]
fn validate_url_skema_case_insensitive() {
    for url in [
        "HTTPS://example.com",
        "Http://127.0.0.1:8080/x",
        "FILE:///tmp/catatan.txt",
        "HtTpS://contoh.id/path?q=1",
    ] {
        assert!(validate_url(url).is_ok(), "{url}");
    }
    assert!(validate_url("FTP://example.com").is_err());
}

#[test]
fn prefiks_aplikasi_app_url_case_insensitive() {
    assert_eq!(
        parse_command("buka URL https://example.com", &apps()).unwrap(),
        Action::OpenUrl {
            url: "https://example.com".to_string()
        }
    );
    assert_eq!(
        parse_command("buka Aplikasi chrome", &apps()).unwrap(),
        Action::OpenApp {
            name: "chrome".to_string()
        }
    );
    assert_eq!(
        parse_command("jalankan APP chrome", &apps()).unwrap(),
        Action::RunApp {
            name: "chrome".to_string()
        }
    );
    assert_eq!(
        parse_command("bukain URL HTTPS://example.com", &apps()).unwrap(),
        Action::OpenUrl {
            url: "HTTPS://example.com".to_string()
        }
    );
}

#[test]
fn frasa_persetujuan_usang_bersih_di_sumber() {
    for (name, source) in [
        ("mandor.rs", include_str!("../src/mandor.rs")),
        ("routing.rs", include_str!("../src/routing.rs")),
        ("engine.rs", include_str!("../src/engine.rs")),
        ("catalog.rs", include_str!("../src/catalog.rs")),
        ("bridge", include_str!("../examples/mandor-bridge.py")),
    ] {
        for stale in [
            "menunggu persetujuan",
            "sesudah Bos setujui",
            "klik pemilik",
            "memeriksa pratinjau dan klik",
            "sesudah disetujui",
            "wajib persetujuan",
            "menunggu setuju",
        ] {
            assert!(!source.contains(stale), "{name} masih memuat: {stale}");
        }
    }
}
