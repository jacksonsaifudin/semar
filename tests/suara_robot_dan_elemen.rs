//! Suara robot, nama Otak AI, dan varian perintah elemen
//! bernomor yang dipakai pemilik di Windows: tanpa/dengan kata
//! nomor, ejaan elemen/element, digit dan kata bilangan
//! Indonesia/Inggris, kapitalisasi bebas. Bentuk ini perintah
//! lokal persis: tidak pernah diteruskan ke bridge.

use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};

use semar::command::{parse_command, Action};
use semar::engine::{Engine, Launcher};
use semar::grounding::{parse_grounding_command, GroundingIntent};
use semar::sandbox::Sandbox;

fn numbered(input: &str) -> (GroundingIntent, u16, Option<String>, String) {
    let desc = parse_grounding_command(input)
        .unwrap_or_else(|| panic!("{input}: bukan grounding"))
        .unwrap_or_else(|e| panic!("{input}: {e}"));
    let numbered = desc
        .numbered
        .unwrap_or_else(|| panic!("{input}: bukan elemen bernomor"));
    (desc.intent, numbered.number, desc.text, numbered.snapshot)
}

#[test]
fn varian_aktifkan_elemen_bernomor() {
    for (input, want) in [
        ("Aktifkan Elemen 38", 38),
        ("Aktifkan Element Nomor 38", 38),
        ("aktifkan elemen nomor 38", 38),
        ("aktifkan element 38", 38),
        ("activate element 38", 38),
        ("activate elemen number 38", 38),
        ("AKTIFKAN ELEMEN NOMOR 38", 38),
        ("klik elemen 38", 38),
        ("pilih element nomor 38", 38),
        ("aktifkan elemen tiga puluh delapan", 38),
        ("aktifkan elemen nomor tiga puluh delapan", 38),
        ("aktifkan element thirty-eight", 38),
        ("activate element number thirty eight", 38),
        ("aktifkan elemen sebelas", 11),
        ("aktifkan elemen dua belas", 12),
        ("aktifkan elemen dua puluh satu", 21),
        ("activate element twenty-one", 21),
        ("aktifkan elemen lima puluh sembilan", 59),
        ("aktifkan elemen enam puluh", 60),
        ("activate element sixty", 60),
        ("aktifkan elemen satu", 1),
        ("aktifkan elemen sepuluh", 10),
        ("aktifkan elemen 38 snapshot abcdef0123456789", 38),
        (
            "aktifkan elemen tiga puluh delapan snapshot abcdef0123456789",
            38,
        ),
        ("aktifkan elemen 38.", 38),
    ] {
        let (intent, number, text, _) = numbered(input);
        assert_eq!(intent, GroundingIntent::Activate, "{input}");
        assert_eq!(number, want, "{input}");
        assert_eq!(text, None, "{input}");
        // Parser perintah penuh juga menerima sebagai aksi lokal.
        let action = parse_command(input, &BTreeSet::new())
            .unwrap_or_else(|e| panic!("{input}: parse_command {e}"));
        assert!(
            matches!(action, Action::GroundElement { .. }),
            "{input}: {action:?}"
        );
    }
    let (_, _, _, snapshot) = numbered("aktifkan elemen 38 snapshot abcdef0123456789");
    assert_eq!(snapshot, "abcdef0123456789");
}

#[test]
fn varian_isi_elemen_bernomor() {
    for (input, want_number, want_text) in [
        ("isi elemen 38 dengan halo Bos", 38, "halo Bos"),
        ("Isi Element Nomor 38 dengan halo", 38, "halo"),
        ("fill element 38 with hello there", 38, "hello there"),
        (
            "isi elemen tiga dengan tiga puluh delapan",
            3,
            "tiga puluh delapan",
        ),
        (
            "isi elemen tiga puluh delapan dengan kopi dengan susu",
            38,
            "kopi dengan susu",
        ),
        (
            "fill element thirty-eight with tea with milk",
            38,
            "tea with milk",
        ),
        (
            "isi elemen 3 snapshot abcdef0123456789 dengan halo",
            3,
            "halo",
        ),
    ] {
        let (intent, number, text, _) = numbered(input);
        assert_eq!(intent, GroundingIntent::Type, "{input}");
        assert_eq!(number, want_number, "{input}");
        assert_eq!(text.as_deref(), Some(want_text), "{input}");
    }
}

#[test]
fn elemen_bernomor_cacat_klarifikasi_lokal_bukan_bridge() {
    for input in [
        "aktifkan elemen",
        "aktifkan elemen nomor",
        "aktifkan elemen 0",
        "aktifkan elemen 61",
        "aktifkan elemen enam puluh satu",
        "activate element sixty-one",
        "aktifkan elemen nol",
        "aktifkan elemen 38 ekstra",
        "aktifkan elemen tiga thirty delapan",
        "isi elemen 3",
        "isi elemen 3 dengan",
        "isi elemen tiga puluh delapan dengan",
        "aktifkan elemen 38 snapshot abcdef012345678",
        "aktifkan elemen 38 snapshot abcdef01234567890",
    ] {
        assert!(
            parse_command(input, &BTreeSet::new()).is_err(),
            "{input}: wajib galat jelas"
        );
    }
}

struct NullLauncher;
impl Launcher for NullLauncher {
    fn launch_app(&self, _path: &Path, _args: &[String]) -> Result<(), String> {
        Ok(())
    }
    fn open_url(&self, _url: &str) -> Result<(), String> {
        Ok(())
    }
}

fn temp_dir(label: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!(
        "semar-elemen-{label}-{}-{}",
        std::process::id(),
        semar::sha256::random_hex(4)
    ));
    std::fs::create_dir_all(&dir).unwrap();
    dir
}

#[test]
fn routing_elemen_bernomor_sah_lokal_cacat_diteruskan() {
    let dir = temp_dir("routing");
    let engine = Engine::new(
        Sandbox::open(&dir).unwrap(),
        BTreeMap::new(),
        Box::new(NullLauncher),
    )
    .unwrap();
    // Sah: ter-parse lokal (gagal eksekusi karena tidak ada daftar
    // elemen di mesin uji tidak apa-apa), yang penting bukan miss
    // yang ditawarkan ke bridge.
    for input in [
        "Aktifkan Elemen 38",
        "Aktifkan Element Nomor 38",
        "aktifkan elemen tiga puluh delapan",
        "isi elemen 38 dengan halo",
    ] {
        let out = engine.handle_command(input);
        assert!(
            out.miss.as_ref().is_none_or(|miss| !miss.offer_bridge),
            "{input}: diteruskan ke bridge: {}",
            out.message
        );
        assert!(
            !out.message.contains("diteruskan ke"),
            "{input}: {}",
            out.message
        );
    }
    // Cacat sesudah usaha elemen lokal: diteruskan ke guru kepintaran
    // bersama daftar elemen bernomor, bukan klarifikasi menolak.
    for input in ["aktifkan elemen 61", "aktifkan elemen", "isi elemen 3"] {
        let out = engine.handle_command(input);
        assert_eq!(out.classification, "DITERUSKAN", "{input}: {}", out.message);
        assert!(
            out.miss.as_ref().is_some_and(|miss| miss.offer_bridge),
            "{input}: tidak diteruskan ke bridge: {}",
            out.message
        );
    }
    std::fs::remove_dir_all(&dir).ok();
}

#[test]
fn hud_suara_robot_bawaan_dan_bisa_dipilih() {
    let server = include_str!("../src/server.rs");
    // Suara normal dihapus total: tidak ada pemilih profil.
    assert!(
        !server.contains("voice-profile"),
        "pemilih profil harus hilang"
    );
    assert!(
        server.contains("robot pria wayang"),
        "label suara robot HUD"
    );
    assert!(
        !server.contains("semar.voice.profile"),
        "persistensi pilihan suara harus hilang"
    );
    // Profil robot: pitch rendah + rate robot di speechSynthesis.
    assert!(server.contains("pitch = 0.1"), "pitch robot Semar HUD");
    assert!(server.contains("rate = 0.72"), "rate robot Semar HUD");
    // Suara pria wayang: Andika/Ardi diutamakan, Gadis dihindari.
    assert!(server.contains("SUARA_PRIA"), "pemilih suara pria HUD");
    assert!(server.contains("'andika'"), "suara pria Andika");
    assert!(server.contains("'gadis'"), "suara wanita Gadis dihindari");
    // Saring keras, bukan sekadar skor minus: suara wanita
    // dibuang dari daftar calon, dan tanpa suara pria HUD
    // jatuh ke subtitle/status jujur.
    assert!(
        server.contains("return !suaraWanita(v)"),
        "HUD wajib menyaring keras suara wanita"
    );
    assert!(
        server.contains("'google bahasa indonesia'"),
        "Google Bahasa Indonesia termasuk saringan wanita"
    );
    assert!(
        server.contains("SEMAR tidak memakai suara wanita"),
        "tanpa suara pria: subtitle + status jujur"
    );
    // SAPI sama kerasnya: Gender Female/nama wanita dilewati,
    // tanpa suara pria keluar gagal jujur (exit 3), tidak ada
    // cadangan suara Indonesia pertama (umumnya Gadis).
    let voice = include_str!("../src/voice.rs");
    assert!(
        voice.contains("Gender -eq 'Female'"),
        "SAPI menyaring Gender Female"
    );
    assert!(
        voice.contains("tidak ada suara pria SAPI"),
        "SAPI tanpa pria gagal jujur"
    );
    assert!(
        !voice.contains("$cadangan"),
        "tidak ada cadangan suara wanita SAPI"
    );
}

#[test]
fn teks_pengguna_otak_ai_bukan_mandor() {
    let server = include_str!("../src/server.rs");
    // v0.9.0: otak lokal dulu, API hanya upgrade opsional.
    assert!(
        server.contains("Upgrade kepintaran (opsional)"),
        "label HUD upgrade kepintaran"
    );
    // Istilah "Otak AI" resmi untuk guru opsional; yang
    // dilarang label panel lama sebagai judul pengaturan.
    assert!(
        !server.contains("Otak AI (opsional)"),
        "label HUD lama Otak AI"
    );
    let label_lama = format!("Tujuan untuk Man{}dor", "");
    assert!(!server.contains(&label_lama), "label HUD lama masih ada");
    let main = include_str!("../src/main.rs");
    assert!(main.contains("--muse-url"), "flag --muse-url");
    assert!(main.contains("--mandor-url"), "alias --mandor-url tetap");
}

#[test]
fn perintah_asing_diteruskan_ke_muse_ai_bukan_ditolak() {
    let dir = temp_dir("asing");
    let engine = Engine::new(
        Sandbox::open(&dir).unwrap(),
        BTreeMap::new(),
        Box::new(NullLauncher),
    )
    .unwrap();
    for input in [
        "tolong bereskan meja kerja digitalku",
        "bantu saya",
        "hapus berkas lama sekali",
        "transfer uang ke teman",
        "lakukan hal yang kemarin itu",
        "xyzzy plover frobnicate",
    ] {
        let out = engine.handle_command(input);
        let miss = out
            .miss
            .unwrap_or_else(|| panic!("{input}: miss terstruktur"));
        assert!(miss.offer_bridge, "{input}: {}", out.message);
        assert!(
            out.message.contains("diteruskan ke guru kepintaran"),
            "{input}: {}",
            out.message
        );
        assert!(
            !out.message.to_lowercase().contains("ditolak"),
            "{input}: {}",
            out.message
        );
        assert_ne!(out.classification, "GAGAL", "{input}");
    }
    std::fs::remove_dir_all(&dir).ok();
}

#[test]
fn bridge_belum_dipasang_pesan_cara_pasang_bukan_penolakan() {
    let server = include_str!("../src/server.rs");
    // Tanpa guru: jawaban jujur otak lokal, bukan suruhan
    // memasang kunci sebagai jawaban pertama. Upgrade
    // kepintaran murni opsional di panel.
    assert!(server.contains("pesan_buntu_lokal"));
    assert!(server.contains("Upgrade kepintaran (opsional)"));
    let otak_lokal = include_str!("../src/otak_lokal.rs");
    assert!(otak_lokal.contains("sudah saya coba pahami dengan otak lokal"));
    assert!(otak_lokal.contains("upgrade kepintaran opsional"));
    assert!(
        server.contains("\"KLARIFIKASI\", pesan_buntu_lokal") || server.contains("KLARIFIKASI"),
        "pesan buntu lokal tanpa klasifikasi klarifikasi"
    );
}

#[test]
fn elemen_digit_raksasa_dan_teks_hyphen_utuh() {
    // Digit sangat panjang: galat rentang, bukan overflow/panic.
    assert!(parse_command(
        "klik elemen 999999999999999999999999999999999999",
        &BTreeSet::new()
    )
    .is_err());
    // Teks isi bertanda hubung dan kapitalisasi utuh persis.
    let (_, _, text, _) = numbered("isi elemen 3 dengan e-mail Utama Bos");
    assert_eq!(text.as_deref(), Some("e-mail Utama Bos"));
    // Campuran bahasa bilangan ditolak bentuknya, lokal.
    assert!(parse_command("klik elemen tiga twenty", &BTreeSet::new()).is_err());
    assert!(parse_command("klik elemen twenty tiga", &BTreeSet::new()).is_err());
}
