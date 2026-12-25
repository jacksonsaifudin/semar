//! Tes suara: suara Bos adalah persetujuan mutlak — aksi berisiko
//! yang diucapkan langsung jalan, kata "setujui" menyetujui aksi
//! yang menunggu, SEMAR menjawab ringkasan lisan aman, dan kategori
//! BLOCK tetap ditolak dari suara.

use std::collections::BTreeMap;
use std::io::{Read, Write};
use std::net::TcpStream;
use std::path::{Path, PathBuf};
use std::sync::Arc;

use semar::engine::{Engine, Launcher};
use semar::sandbox::Sandbox;
use semar::server::Server;
use semar::voice::{prepare_voice_command, CommandSource};

fn temp_dir(label: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!(
        "semar-voice-{label}-{}-{}",
        std::process::id(),
        semar::sha256::random_hex(4)
    ));
    std::fs::create_dir_all(&dir).unwrap();
    dir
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

fn engine_in(dir: &Path) -> Engine {
    Engine::new(
        Sandbox::open(dir).unwrap(),
        BTreeMap::new(),
        Box::new(NullLauncher),
    )
    .unwrap()
}

#[test]
fn perintah_suara_sepele_langsung_jalan_dan_dijawab_bersuara() {
    let dir = temp_dir("sepele");
    let engine = engine_in(&dir);
    let out = engine.handle_command_source("Semar, status.", CommandSource::Voice);
    assert_eq!(out.classification, "SEPELE", "{}", out.message);
    assert!(out.pending.is_none());
    assert!(!out.speak.is_empty(), "jawaban lisan wajib ada");
    assert_eq!(out.transcript, "Semar, status.");
    std::fs::remove_dir_all(&dir).ok();
}

#[test]
fn aksi_berisiko_dari_suara_langsung_jalan_suara_bos_mutlak() {
    let dir = temp_dir("berisiko");
    let engine = engine_in(&dir);
    let out = engine.handle_command_source(
        "Semar buat file suara.txt isi dari suara",
        CommandSource::Voice,
    );
    assert_eq!(out.classification, "BERISIKO");
    assert!(out.pending.is_none(), "suara Bos tidak menunggu klik");
    assert_eq!(
        std::fs::read_to_string(dir.join("suara.txt")).unwrap(),
        "isi dari suara"
    );
    std::fs::remove_dir_all(&dir).ok();
}

#[test]
fn kata_setujui_lewat_suara_menyetujui_aksi_teks_yang_menunggu() {
    let dir = temp_dir("setujui");
    let engine = engine_in(&dir);
    // Aksi berisiko dari teks tetap menunggu persetujuan.
    let out = engine.handle_command("buat file menunggu.txt isi menunggu");
    assert_eq!(out.classification, "BERISIKO");
    assert!(out.pending.is_some());
    assert!(!dir.join("menunggu.txt").exists());
    assert!(out.speak.contains("ucapkan setujui"), "{}", out.speak);
    // Suara Bos menyetujuinya.
    let out = engine.handle_command_source("Semar, setujui", CommandSource::Voice);
    assert_eq!(out.classification, "BERISIKO", "{}", out.message);
    assert_eq!(
        std::fs::read_to_string(dir.join("menunggu.txt")).unwrap(),
        "isi menunggu"
    );
    // Tidak ada lagi yang menunggu: "setujui" berikutnya tidak
    // menjalankan apa pun dan bukan galat.
    let out = engine.handle_command_source("setujui", CommandSource::Voice);
    assert_eq!(out.classification, "SEPELE", "{}", out.message);
    std::fs::remove_dir_all(&dir).ok();
}

#[test]
fn setujui_lewat_suara_menyetujui_yang_terbaru_saja() {
    let dir = temp_dir("terbaru");
    let engine = engine_in(&dir);
    engine.handle_command("buat file pertama.txt isi pertama");
    engine.handle_command("buat file kedua.txt isi kedua");
    let out = engine.handle_command_source("oke jalankan", CommandSource::Voice);
    assert_eq!(out.classification, "BERISIKO", "{}", out.message);
    assert!(dir.join("kedua.txt").exists(), "yang terbaru jalan");
    assert!(
        !dir.join("pertama.txt").exists(),
        "yang lama tetap menunggu"
    );
    assert_eq!(engine.pending_count(), 1);
    std::fs::remove_dir_all(&dir).ok();
}

#[test]
fn injeksi_dan_perintah_terlarang_lewat_suara_tetap_block() {
    let dir = temp_dir("injeksi");
    let engine = engine_in(&dir);
    for raw in [
        "Semar hapus catatan.txt",
        "Semar shell rm -rf /",
        "Semar buka https://127.0.0.1/admin",
        "Semar transfer uang sekarang",
    ] {
        let out = engine.handle_command_source(raw, CommandSource::Voice);
        assert_eq!(out.classification, "BLOCK", "{raw}: {}", out.message);
        assert!(out.pending.is_none(), "{raw}");
    }
    std::fs::remove_dir_all(&dir).ok();
}

#[test]
fn berhenti_darurat_boleh_lewat_suara() {
    let dir = temp_dir("berhenti");
    let engine = engine_in(&dir);
    let out = engine.handle_command_source("Semar berhenti", CommandSource::Voice);
    assert_eq!(out.classification, "SEPELE");
    assert!(engine.is_stopped());
    std::fs::remove_dir_all(&dir).ok();
}

#[test]
fn jawaban_lisan_tidak_membacakan_isi_berkas() {
    let dir = temp_dir("rahasia");
    std::fs::write(dir.join("rahasia.txt"), "ISI-SANGAT-RAHASIA").unwrap();
    let engine = engine_in(&dir);
    let out = engine.handle_command_source("Semar baca rahasia.txt", CommandSource::Voice);
    assert!(out.message.contains("ISI-SANGAT-RAHASIA"), "layar boleh");
    assert!(!out.speak.contains("RAHASIA"), "speaker tidak boleh");
    std::fs::remove_dir_all(&dir).ok();
}

#[test]
fn normalisasi_transkrip_suara() {
    assert_eq!(
        prepare_voice_command("hei semar volume naik!").unwrap(),
        "volume naik"
    );
    assert_eq!(prepare_voice_command("daftar file").unwrap(), "daftar file");
    assert_eq!(prepare_voice_command("ya").unwrap(), "ya");
    assert!(prepare_voice_command("Semar").is_err());
}

fn http(port: u16, request: &str) -> String {
    let mut stream = TcpStream::connect(("127.0.0.1", port)).unwrap();
    stream.write_all(request.as_bytes()).unwrap();
    let mut response = String::new();
    stream.read_to_string(&mut response).unwrap();
    response
}

#[test]
fn hud_memuat_mikrofon_dan_jawaban_bersuara() {
    let dir = temp_dir("hud");
    let engine = engine_in(&dir);
    let server = Server::bind(Arc::new(engine)).unwrap();
    let port = server.port();
    let token = server.token().to_string();
    std::thread::spawn(move || server.serve_forever());

    let page = http(
        port,
        &format!("GET / HTTP/1.1\r\nHost: 127.0.0.1:{port}\r\nConnection: close\r\n\r\n"),
    );
    for needle in [
        "Bicara ke SEMAR",
        "SpeechRecognition",
        "speechSynthesis",
        "id-ID",
        "source: 'voice'",
        "Suara Bos mutlak",
        "Permissions-Policy: microphone=(self)",
    ] {
        assert!(page.contains(needle), "HUD wajib memuat {needle}");
    }

    let body = "{\"command\":\"Semar, status.\",\"source\":\"voice\"}";
    let response = http(
        port,
        &format!(
            "POST /command HTTP/1.1\r\nHost: 127.0.0.1:{port}\r\n\
             Content-Type: application/json\r\nX-Semar-Token: {token}\r\n\
             Content-Length: {}\r\nConnection: close\r\n\r\n{body}",
            body.len()
        ),
    );
    assert!(
        response.contains("\"classification\":\"SEPELE\""),
        "{response}"
    );
    assert!(response.contains("\"speak\":\"SEMAR"), "{response}");

    // Source tak dikenal ditolak, bukan diam-diam dianggap teks.
    let body = "{\"command\":\"status\",\"source\":\"telepati\"}";
    let response = http(
        port,
        &format!(
            "POST /command HTTP/1.1\r\nHost: 127.0.0.1:{port}\r\n\
             Content-Type: application/json\r\nX-Semar-Token: {token}\r\n\
             Content-Length: {}\r\nConnection: close\r\n\r\n{body}",
            body.len()
        ),
    );
    assert!(response.contains("400"), "{response}");
    std::fs::remove_dir_all(&dir).ok();
}

#[test]
fn source_suara_hanya_huruf_kecil_persis() {
    assert_eq!(CommandSource::parse("voice"), Some(CommandSource::Voice));
    assert_eq!(CommandSource::parse("text"), Some(CommandSource::Text));
    for variant in ["Voice", "VOICE", " voice", "voice ", ""] {
        assert_eq!(CommandSource::parse(variant), None, "{variant:?}");
    }
}
