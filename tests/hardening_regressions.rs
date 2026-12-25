//! Regresi pengerasan rilis: tombol tempel/DevTools, host khusus,
//! pin aplikasi, pembekuan sidik suara, identitas root sandbox,
//! dan jalur darurat server saat kuota koneksi penuh.

use std::collections::{BTreeMap, BTreeSet};
use std::io::{Read, Write};
use std::net::TcpStream;
use std::path::{Path, PathBuf};
use std::sync::Arc;

use semar::command::{classify_command, Classification};
use semar::engine::{validate_allow_app, AllowApp, Engine, Launcher};
use semar::sandbox::Sandbox;
use semar::server::Server;

fn temp_dir(label: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!(
        "semar-hardening-{label}-{}-{}",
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

fn blocked(command: &str) -> bool {
    matches!(
        classify_command(command, &BTreeSet::new()).0,
        Classification::Blocked(_)
    )
}

#[test]
fn tombol_tempel_devtools_dan_pindah_jendela_ditolak() {
    for command in [
        "tekan ctrl+v",
        "tekan shift+ctrl+v",
        "tekan ctrl+shift+v",
        "tekan f12",
        "tekan shift+f12",
        "tekan ctrl+shift+i",
        "tekan ctrl+shift+j",
        "tekan ctrl+shift+c",
        "tekan ctrl+shift+k",
        "tekan ctrl+shift+p",
        "tekan shift+f5",
        "tekan shift+f7",
        "tekan shift+f9",
        "tekan ctrl+shift+e",
        "tekan ctrl+shift+m",
        "tekan ctrl+shift+z",
        "tekan ctrl+shift+f7",
        "tekan alt+shift+f9",
        "tekan shift+f10",
        "tekan f10",
        "tekan alt+tab",
        "tekan alt+esc",
        "kursor +5 5",
        "gulir bawah +3",
        "klik kiri +5 5",
    ] {
        assert!(blocked(command), "seharusnya ditolak: {command}");
    }
    for command in ["tekan ctrl+c", "tekan ctrl+s", "tekan f5", "kursor 5 5"] {
        assert!(!blocked(command), "seharusnya lolos: {command}");
    }
    // ctrl+y adalah redo pengganti ctrl+shift+z: tidak ditolak,
    // tetapi tetap berisiko sehingga wajib persetujuan.
    assert!(matches!(
        classify_command("tekan ctrl+y", &BTreeSet::new()).0,
        Classification::Risky
    ));
}

#[test]
fn host_khusus_dan_wildcard_lokal_ditolak() {
    for url in [
        "https://x.onion/",
        "https://a.private/",
        "https://a.alt/",
        "https://svc.default.svc/",
        "https://10-0-0-1.traefik.me/",
        "https://x.1u.ms/",
        "https://a.example/",
    ] {
        assert!(blocked(&format!("buka url {url}")), "lolos: {url}");
    }
}

#[test]
fn nama_launcher_dan_skrip_ditolak_sebagai_aplikasi_izin() {
    for path in [
        "/usr/bin/cmd.exe.bin",
        "/usr/bin/cmd.bin.exe",
        "/usr/bin/evil.py.exe",
        "/usr/bin/wsl.exe",
        "/usr/bin/certutil.exe",
        "/usr/bin/rxvt-unicode",
        "/opt/run.pyw",
        "/opt/evil.lnk",
        "/opt/x.command",
    ] {
        let app = AllowApp {
            path: PathBuf::from(path),
            args: vec![],
        };
        assert!(validate_allow_app("uji", &app).is_err(), "lolos: {path}");
    }
    // flatpak hanya bentuk run polos.
    let jahat = AllowApp {
        path: PathBuf::from("/usr/bin/flatpak"),
        args: vec!["run".into(), "--command=sh".into()],
    };
    assert!(validate_allow_app("uji", &jahat).is_err());
    let sah = AllowApp {
        path: PathBuf::from("/usr/bin/flatpak"),
        args: vec!["run".into(), "org.mozilla.firefox".into()],
    };
    assert!(validate_allow_app("uji", &sah).is_ok());
}

#[test]
fn aplikasi_belum_ada_saat_start_ditolak_fail_closed() {
    let dir = temp_dir("unpinned");
    let missing = dir.join("editor-belum-ada");
    let mut apps = BTreeMap::new();
    apps.insert(
        "editor".to_string(),
        AllowApp {
            path: missing.clone(),
            args: vec![],
        },
    );
    let engine = Engine::new(
        Sandbox::open(&dir.join("sandbox")).unwrap(),
        apps,
        Box::new(NullLauncher),
    )
    .unwrap();
    // Mesin tetap hidup untuk status/berhenti.
    assert_eq!(engine.handle_command("status").classification, "SEPELE");
    let out = engine.handle_command("buka editor");
    assert!(
        out.failed,
        "buka app tak ter-pin harus gagal: {}",
        out.message
    );
    // Berkas yang muncul sesudah start tetap ditolak.
    std::fs::copy("/bin/true", &missing).unwrap();
    let out = engine.handle_command("buka editor");
    assert!(out.failed, "app muncul sesudah start harus ditolak");
}

#[test]
fn isi_aplikasi_berubah_in_place_ditolak() {
    let dir = temp_dir("pinchange");
    let editor = dir.join("editor");
    std::fs::copy("/bin/true", &editor).unwrap();
    let mut apps = BTreeMap::new();
    apps.insert(
        "editor".to_string(),
        AllowApp {
            path: editor.clone(),
            args: vec![],
        },
    );
    let engine = Engine::new(
        Sandbox::open(&dir.join("sandbox")).unwrap(),
        apps,
        Box::new(NullLauncher),
    )
    .unwrap();
    assert!(!engine.handle_command("buka editor").failed);
    // Tulis ulang di tempat: path sama, isi beda.
    let mut bytes = std::fs::read(&editor).unwrap();
    bytes.push(0);
    std::fs::write(&editor, bytes).unwrap();
    let out = engine.handle_command("buka editor");
    assert!(out.failed, "isi berubah harus ditolak: {}", out.message);
}

#[test]
fn sidik_suara_beku_saat_berhenti_darurat() {
    let dir = temp_dir("voicefreeze");
    let engine = Engine::new(
        Sandbox::open(&dir).unwrap(),
        BTreeMap::new(),
        Box::new(NullLauncher),
    )
    .unwrap();
    engine.emergency_stop();
    assert!(engine.clear_voice_profile().is_err());
    let samples = vec![vec![0.1; 16], vec![0.1; 16], vec![0.1; 16]];
    assert!(engine.enroll_voice(&samples).is_err());
    engine.reset();
    assert!(engine.clear_voice_profile().is_ok());
}

#[test]
fn urgent_satu_sumber_kebenaran() {
    for text in ["berhenti", "tolong berhenti", "berhenti!", "Semar, stop"] {
        assert!(semar::voice::is_urgent_voice(text), "{text}");
    }
    for text in ["jangan berhenti", "status", "berhenti sebentar lagi"] {
        // "berhenti sebentar lagi" diawali kata berhenti: urgent
        // menurut aturan darurat yang sama dengan mesin.
        if text.starts_with("berhenti ") {
            assert!(semar::voice::is_urgent_voice(text));
        } else {
            assert!(!semar::voice::is_urgent_voice(text), "{text}");
        }
    }
}

#[test]
fn sha256_incremental_sama_dengan_one_shot() {
    let data: Vec<u8> = (0..100_000u32).map(|i| (i % 251) as u8).collect();
    let mut hasher = semar::sha256::Sha256::new();
    for chunk in data.chunks(777) {
        hasher.update(chunk);
    }
    assert_eq!(hasher.finalize(), semar::sha256::sha256(&data));
    for len in [0usize, 55, 56, 57, 63, 64, 65, 119, 120] {
        let data = vec![b'a'; len];
        let mut hasher = semar::sha256::Sha256::new();
        hasher.update(&data);
        assert_eq!(hasher.finalize(), semar::sha256::sha256(&data), "len {len}");
    }
}

#[cfg(unix)]
#[test]
fn root_sandbox_diganti_folder_lain_ditolak() {
    let dir = temp_dir("rootswap");
    let root = dir.join("sandbox");
    let sandbox = Sandbox::open(&root).unwrap();
    sandbox.create_file(Path::new("ada.txt"), "isi").unwrap();
    assert!(sandbox.read_file(Path::new("ada.txt")).is_ok());
    std::fs::rename(&root, dir.join("sandbox-lama")).unwrap();
    std::fs::create_dir_all(&root).unwrap();
    std::fs::write(root.join("ada.txt"), "isi palsu").unwrap();
    assert!(
        sandbox.read_file(Path::new("ada.txt")).is_err(),
        "root yang diganti harus ditolak"
    );
}

#[test]
fn nama_cadangan_dan_karakter_ilegal_ditolak() {
    let dir = temp_dir("names");
    let sandbox = Sandbox::open(&dir).unwrap();
    for name in ["clock$.txt", "com0", "lpt0.txt", "a<b.txt", "a|b.txt"] {
        assert!(
            sandbox.create_file(Path::new(name), "x").is_err(),
            "lolos: {name}"
        );
    }
}

#[test]
fn stop_tetap_masuk_saat_kuota_koneksi_penuh() {
    let dir = temp_dir("overflow");
    let engine = Arc::new(
        Engine::new(
            Sandbox::open(&dir).unwrap(),
            BTreeMap::new(),
            Box::new(NullLauncher),
        )
        .unwrap(),
    );
    let server = Server::bind(Arc::clone(&engine)).unwrap();
    let port = server.port();
    let token = server.token().to_string();
    std::thread::spawn(move || server.serve_forever());
    // Isi 32 slot dengan koneksi diam (header parsial).
    let mut held: Vec<TcpStream> = Vec::new();
    for _ in 0..32 {
        let mut stream = TcpStream::connect(("127.0.0.1", port)).unwrap();
        stream.write_all(b"POST /command HTTP/1.1\r\n").unwrap();
        held.push(stream);
    }
    std::thread::sleep(std::time::Duration::from_millis(300));
    // Koneksi ke-33 bukan stop: 503, koneksi lama tidak diputus.
    let mut extra = TcpStream::connect(("127.0.0.1", port)).unwrap();
    extra
        .set_read_timeout(Some(std::time::Duration::from_secs(3)))
        .unwrap();
    extra
        .write_all(
            format!(
                "POST /command HTTP/1.1\r\nHost: 127.0.0.1:{port}\r\nContent-Type: application/json\r\nX-Semar-Token: {token}\r\nContent-Length: 2\r\n\r\n{{}}"
            )
            .as_bytes(),
        )
        .unwrap();
    let mut response = String::new();
    extra.read_to_string(&mut response).unwrap();
    assert!(response.contains("503"), "bukan 503: {response}");
    // Jalur darurat: /stop bertoken sah tetap dilayani.
    let mut stop = TcpStream::connect(("127.0.0.1", port)).unwrap();
    stop.set_read_timeout(Some(std::time::Duration::from_secs(3)))
        .unwrap();
    stop.write_all(
        format!(
            "POST /stop HTTP/1.1\r\nHost: 127.0.0.1:{port}\r\nContent-Type: application/json\r\nX-Semar-Token: {token}\r\nContent-Length: 2\r\n\r\n{{}}"
        )
        .as_bytes(),
    )
    .unwrap();
    let mut response = String::new();
    stop.read_to_string(&mut response).unwrap();
    assert!(response.contains("200"), "stop gagal: {response}");
    assert!(engine.is_stopped());
    drop(held);
}
