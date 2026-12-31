//! Regresi backend elemen: penguraian perintah bernomor,
//! pengirim balasan D-Bus, keadaan AT-SPI, sidik pohon,
//! pemicu daftar elemen, dan header D-Bus. Jalur platform
//! yang tidak bisa dijalankan di mesin uji (UIA Windows,
//! provider AT-SPI hidup) dijaga pemeriksaan statis atas
//! sumbernya, sama seperti inventaris unsafe.

use std::collections::{BTreeMap, BTreeSet};

use semar::atspi::{dbus_reply_sender_ok, decode_message};
use semar::desktop_state::{Bounds, ElementRole, ElementSnapshot};
use semar::elements::{atspi_states, goal_mentions_elements, tree_fingerprint};
use semar::engine::{Engine, Launcher};
use semar::grounding::parse_grounding_command;
use semar::mandor::{validate_plan, Plan};
use semar::sandbox::Sandbox;

fn element(actions: &[&str]) -> ElementSnapshot {
    ElementSnapshot {
        snapshot_id: "s1".into(),
        element_id: "id-1".into(),
        app: "Aplikasi".into(),
        window_id: "w1".into(),
        role: ElementRole::Button,
        name: "Simpan".into(),
        enabled: true,
        visible: true,
        focused: false,
        bounds: Bounds::new(10, 10, 100, 30),
        actions: actions.iter().map(|a| a.to_string()).collect(),
        value: None,
    }
}

#[test]
fn isi_bernomor_teks_mengandung_penanda_utuh() {
    // Penanda pertama sesudah nomor yang memisahkan; teks isi
    // yang sendiri mengandung "dengan"/"with" tidak terpotong.
    let desc = parse_grounding_command(
        "isi elemen nomor 3 snapshot abcdef0123456789 dengan kopi dengan susu",
    )
    .unwrap()
    .unwrap();
    assert_eq!(desc.text.as_deref(), Some("kopi dengan susu"));

    let desc = parse_grounding_command(
        "fill element number 3 snapshot abcdef0123456789 with tea with milk",
    )
    .unwrap()
    .unwrap();
    assert_eq!(desc.text.as_deref(), Some("tea with milk"));

    // Tanpa token snapshot bentuk pemilik langsung tetap sah.
    let desc = parse_grounding_command("isi elemen nomor 3 dengan kopi dengan susu")
        .unwrap()
        .unwrap();
    assert_eq!(desc.text.as_deref(), Some("kopi dengan susu"));
}

#[test]
fn rencana_bridge_bernomor_wajib_token_snapshot() {
    let apps = BTreeSet::new();
    let tanpa_token = Plan {
        summary: "uji".into(),
        steps: vec!["aktifkan elemen nomor 3".into()],
    };
    assert!(
        validate_plan(&tanpa_token, &apps).is_err(),
        "langkah bridge bernomor tanpa token wajib ditolak"
    );
    let tanpa_token_isi = Plan {
        summary: "uji".into(),
        steps: vec!["isi elemen nomor 3 dengan halo".into()],
    };
    assert!(validate_plan(&tanpa_token_isi, &apps).is_err());
    let dengan_token = Plan {
        summary: "uji".into(),
        steps: vec!["aktifkan elemen nomor 3 snapshot abcdef0123456789".into()],
    };
    assert!(validate_plan(&dengan_token, &apps).is_ok());
}

#[test]
fn pengirim_balasan_dbus_ketat() {
    // Pengirim/tujuan balasan hilang tidak pernah diterima.
    assert!(!dbus_reply_sender_ok(
        ":1.42",
        None,
        Some(":1.7"),
        Some(":1.7"),
        None
    ));
    assert!(!dbus_reply_sender_ok(
        ":1.42",
        Some(":1.42"),
        Some(":1.7"),
        None,
        None
    ));
    // Daemon bus hanya sah untuk tujuan daemon itu sendiri.
    assert!(!dbus_reply_sender_ok(
        ":1.42",
        Some("org.freedesktop.DBus"),
        Some(":1.7"),
        Some(":1.7"),
        None
    ));
    assert!(dbus_reply_sender_ok(
        "org.freedesktop.DBus",
        Some("org.freedesktop.DBus"),
        Some(":1.7"),
        Some(":1.7"),
        None
    ));
    // Tujuan well-known: nama unik sembarang tidak cukup;
    // hanya pemilik teresolusi yang sah.
    assert!(!dbus_reply_sender_ok(
        "org.a11y.atspi.Registry",
        Some(":1.99"),
        Some(":1.7"),
        Some(":1.7"),
        None
    ));
    assert!(!dbus_reply_sender_ok(
        "org.a11y.atspi.Registry",
        Some(":1.99"),
        Some(":1.7"),
        Some(":1.7"),
        Some(":1.3")
    ));
    assert!(dbus_reply_sender_ok(
        "org.a11y.atspi.Registry",
        Some(":1.3"),
        Some(":1.7"),
        Some(":1.7"),
        Some(":1.3")
    ));
}

#[test]
fn keadaan_atspi_bitmask_rendah_bukan_enum() {
    // Bentuk kanonik GetState adalah dua kata bitmask. Kata
    // rendah kecil (hanya bit 3) bukan enum "enabled=8".
    let states = atspi_states(&[1 << 3, 0]);
    assert!(!states.enabled, "bit 3 bukan enabled");
    assert!(!states.editable && !states.visible && !states.showing);
    // Bit editable(7)+enabled(8) saja: mask 384 di kata pertama.
    let states = atspi_states(&[(1 << 7) | (1 << 8), 0]);
    assert!(states.editable && states.enabled);
    assert!(!states.sensitive && !states.visible);
    // Mask yang kebetulan bernilai enum keadaan lain:
    // bit 1+2+3 = 14, bukan focused(12)/focusable(11).
    let states = atspi_states(&[(1 << 1) | (1 << 2) | (1 << 3), 0]);
    assert!(!states.focused && !states.focusable && !states.enabled);
    // Daftar enum panjang provider lama tetap dibaca.
    let states = atspi_states(&[8, 24, 25, 30, 12]);
    assert!(states.enabled && states.sensitive && states.showing && states.visible);
    assert!(states.focused);
}

#[test]
fn sidik_pohon_mengikat_aksi() {
    let a = vec![element(&["invoke"])];
    let b = vec![element(&["toggle"])];
    assert_ne!(
        tree_fingerprint(&a),
        tree_fingerprint(&b),
        "pohon yang hanya beda aksi wajib beda sidik"
    );
    // Urutan enumerasi aksi tidak mengubah sidik.
    let c = vec![element(&["invoke", "toggle"])];
    let d = vec![element(&["toggle", "invoke"])];
    assert_eq!(tree_fingerprint(&c), tree_fingerprint(&d));
}

#[test]
fn kata_umum_tidak_memicu_daftar_elemen() {
    assert!(!goal_mentions_elements("type the report for tomorrow"));
    assert!(!goal_mentions_elements("baca link berita hari ini"));
    assert!(!goal_mentions_elements("tulis kolom opini untuk koran"));
    assert!(!goal_mentions_elements("what type of file is this"));
    // Frasa elemen yang spesifik tetap memicu.
    assert!(goal_mentions_elements("isi kolom email"));
    assert!(goal_mentions_elements("klik tombol simpan"));
    assert!(goal_mentions_elements("aktifkan elemen nomor 3"));
}

fn align(buf: &mut Vec<u8>, boundary: usize) {
    while buf.len() % boundary != 0 {
        buf.push(0);
    }
}

fn write_string(buf: &mut Vec<u8>, value: &str) {
    align(buf, 4);
    buf.extend_from_slice(&(value.len() as u32).to_le_bytes());
    buf.extend_from_slice(value.as_bytes());
    buf.push(0);
}

/// Pesan balasan dengan satu field header tambahan berkode 9
/// (unix_fds) bertipe sesuai argumen, tanpa badan.
fn message_with_header_field(signature: u8, write_value: &dyn Fn(&mut Vec<u8>)) -> Vec<u8> {
    let mut fields = Vec::new();
    align(&mut fields, 8);
    fields.push(9);
    fields.push(1);
    fields.push(signature);
    fields.push(0);
    write_value(&mut fields);
    let mut message = vec![b'l', 2, 0, 1];
    message.extend_from_slice(&0u32.to_le_bytes());
    message.extend_from_slice(&7u32.to_le_bytes());
    align(&mut message, 4);
    message.extend_from_slice(&(fields.len() as u32).to_le_bytes());
    align(&mut message, 8);
    message.extend_from_slice(&fields);
    align(&mut message, 8);
    message
}

#[test]
fn header_dbus_boolean_dan_path_divalidasi() {
    // Boolean header bukan 0/1 ditolak, bukan dibuang diam-diam.
    let bad_bool = message_with_header_field(b'b', &|buf| {
        align(buf, 4);
        buf.extend_from_slice(&2u32.to_le_bytes());
    });
    assert!(decode_message(&bad_bool).is_err(), "boolean header 2");
    let good_bool = message_with_header_field(b'b', &|buf| {
        align(buf, 4);
        buf.extend_from_slice(&1u32.to_le_bytes());
    });
    assert!(decode_message(&good_bool).is_ok(), "boolean header 1");

    // Object path header wajib format path yang sah.
    let bad_path = message_with_header_field(b'o', &|buf| write_string(buf, "/a-b"));
    assert!(decode_message(&bad_path).is_err(), "path header /a-b");
    let bad_path = message_with_header_field(b'o', &|buf| write_string(buf, "/a//b"));
    assert!(decode_message(&bad_path).is_err(), "path header /a//b");
    let good_path = message_with_header_field(b'o', &|buf| write_string(buf, "/a/b_2"));
    assert!(decode_message(&good_path).is_ok(), "path header /a/b_2");
}

struct NoopLauncher;
impl Launcher for NoopLauncher {
    fn launch_app(&self, _path: &std::path::Path, _args: &[String]) -> Result<(), String> {
        Ok(())
    }
    fn open_url(&self, _url: &str) -> Result<(), String> {
        Ok(())
    }
}

#[test]
fn daftar_bernomor_bridge_menolak_saat_privasi_nyala() {
    let dir = std::env::temp_dir().join(format!(
        "semar-elemen-privasi-{}-{}",
        std::process::id(),
        semar::sha256::random_hex(6)
    ));
    std::fs::create_dir_all(&dir).unwrap();
    let engine = Engine::new(
        Sandbox::open(&dir).unwrap(),
        BTreeMap::new(),
        Box::new(NoopLauncher),
    )
    .unwrap();
    engine.set_privacy(true).unwrap();
    assert_eq!(
        engine.numbered_elements_for_bridge("klik tombol simpan"),
        None,
        "privasi nyala: daftar elemen tidak keluar ke bridge"
    );
}

#[test]
fn jalur_platform_tertutup_rapat_secara_statis() {
    let uia = include_str!("../src/uia.rs");
    // SAFEARRAY RuntimeId divalidasi bentuknya sebelum dibaca.
    for needle in [
        "SafeArrayGetDim",
        "SafeArrayGetVartype",
        "SafeArrayGetElemsize",
        "VT_I4",
    ] {
        assert!(uia.contains(needle), "uia.rs wajib memuat {needle}");
    }
    // Nilai tak terbaca bukan keberhasilan verifikasi.
    assert!(
        !uia.contains("value_matches(&pattern, text) == Some(false)"),
        "value_matches None tidak boleh dianggap sukses"
    );
    // Fallback SendInput terikat token berhenti + pemeriksa
    // fokus elemen persis, dan memeriksa foreground tepat
    // sebelumnya.
    let fallback = uia
        .rfind("windows_type_text_terikat(text, token, &pemeriksa_fokus)")
        .expect("fallback SendInput terikat ada");
    let before = &uia[..fallback];
    let last_check = before
        .rfind("ensure_foreground(&enumerated)?")
        .expect("ensure_foreground ada");
    assert!(
        fallback - last_check < 400,
        "ensure_foreground wajib tepat sebelum windows_type_text_terikat"
    );
    // Siklus RuntimeId TreeWalker terdeteksi.
    assert!(uia.contains("seen_runtime_ids"), "deteksi siklus RuntimeId");
    // Satu CoCreateInstance per operasi enumerasi.
    // Satu deklarasi FFI + satu titik panggil.
    assert_eq!(
        uia.matches("CoCreateInstance(\n").count(),
        2,
        "CoCreateInstance ganda per operasi dikurangi"
    );
    // STUCK_WORKERS diklaim atomik, bukan load-cek terpisah.
    assert!(
        uia.contains("WORKER_SLOTS.compare_exchange_weak"),
        "klaim slot pekerja wajib atomik"
    );

    let atspi = include_str!("../src/atspi.rs");
    // Verifikasi aplikasi/jendela gagal-tertutup dan mencocokkan
    // path objek, bukan nama jendela.
    let verify_start = atspi
        .find("fn verify_app_and_window")
        .expect("verify_app_and_window ada");
    let verify_end = atspi[verify_start..]
        .find("fn verify_live")
        .map(|offset| verify_start + offset)
        .expect("verify_live ada");
    let verify = &atspi[verify_start..verify_end];
    assert!(
        !verify.contains("return Ok(())"),
        "verify_app_and_window tidak boleh fail-open"
    );
    assert!(
        !verify.contains("identity.name"),
        "jendela dicocokkan dari path objek, bukan nama"
    );
    // GetText kosong/gagal bukan sukses kecuali kolom sandi.
    assert!(
        atspi.contains("PASSWORD_TEXT"),
        "peran kolom sandi diperiksa eksplisit"
    );
}
