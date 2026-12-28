//! Regresi koreksi privasi + berhenti v0.9.4:
//! konteks terisolasi latar menahan egress saat Mode Privasi
//! (kecuali `about:blank` persis), `/stop` dan `/command`
//! yang berakhir berhenti sama-sama mematikan daemon +
//! companion, hapus skill/episode kena batas laju dan 403
//! saat berhenti, toko skill sembuh menulis tmp 0600 dengan
//! nama unik counter atomik, dan ketik tanpa fokus menolak
//! elemen nonaktif/tersembunyi. Semua lokal: server HUD
//! loopback, companion loopback, tanpa Chrome/Windows.

use std::collections::BTreeMap;
use std::io::{Read, Write};
use std::net::TcpStream;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;

use semar::desktop::elemen_siap_tanpa_fokus;
use semar::desktop_state::{ElementRole, ElementSnapshot};
use semar::engine::{Engine, Launcher};
use semar::sandbox::Sandbox;
use semar::sembuh::{Selector, SkillSembuh, TokoSkillSembuh};
use semar::server::Server;

fn temp_dir(label: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!(
        "semar-privasi-berhenti-{label}-{}-{}",
        std::process::id(),
        semar::sha256::random_hex(4)
    ));
    std::fs::create_dir_all(&dir).unwrap();
    dir
}

struct NoopLauncher;
impl Launcher for NoopLauncher {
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
        Box::new(NoopLauncher),
    )
    .unwrap()
}

fn start_server(
    dir: &Path,
) -> (
    Arc<Engine>,
    u16,
    String,
    Arc<AtomicBool>,
    std::thread::JoinHandle<()>,
) {
    let engine = Arc::new(engine_in(dir));
    let server = Server::bind(Arc::clone(&engine)).unwrap();
    let port = server.port();
    let token = server.token().to_string();
    let stop = Arc::new(AtomicBool::new(false));
    let stop_thread = Arc::clone(&stop);
    let pegangan = std::thread::spawn(move || server.serve_until(stop_thread));
    (engine, port, token, stop, pegangan)
}

fn post(port: u16, path: &str, token: &str, body: &str) -> String {
    let mut stream = TcpStream::connect(("127.0.0.1", port)).unwrap();
    stream
        .write_all(
            format!(
                "POST {path} HTTP/1.1\r\nHost: 127.0.0.1:{port}\r\nX-Semar-Token: {token}\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}",
                body.len()
            )
            .as_bytes(),
        )
        .unwrap();
    let mut response = String::new();
    stream.read_to_string(&mut response).unwrap();
    response
}

// ----------------------------------------------------------------
// 1. Konteks terisolasi: gerbang egress privasi
// ----------------------------------------------------------------

#[test]
fn konteks_terisolasi_privasi_menahan_egress_kecuali_about_blank_persis() {
    let dir = temp_dir("konteks-privasi");
    let engine = engine_in(&dir);
    engine.set_privacy(true).unwrap();
    assert!(engine.privacy_state().on);

    // Buka URL publik ditahan sebelum CDP disentuh: galatnya
    // galat privasi, bukan galat sambungan Chrome.
    let err = engine
        .konteks_terisolasi_buka("https://contoh.id/")
        .unwrap_err();
    assert!(err.contains("mode privasi"), "{err}");

    // Pengecualian hanya `about:blank` persis: spasi/kapital
    // tambahan tetap kena gerbang egress.
    for bukan_persis in [
        "about:blank ",
        " about:blank",
        "ABOUT:BLANK",
        "about:blank#x",
    ] {
        let err = engine.konteks_terisolasi_buka(bukan_persis).unwrap_err();
        assert!(err.contains("mode privasi"), "{bukan_persis:?}: {err}");
        let err = engine
            .konteks_terisolasi_navigasi(bukan_persis)
            .unwrap_err();
        assert!(err.contains("mode privasi"), "{bukan_persis:?}: {err}");
    }

    // Navigasi publik ditahan sebelum navigasi apa pun —
    // bahkan sebelum pemeriksaan konteks terbuka.
    let err = engine
        .konteks_terisolasi_navigasi("https://contoh.id/lain")
        .unwrap_err();
    assert!(err.contains("mode privasi"), "{err}");
    assert!(!err.contains("belum dibuka"), "{err}");

    // `about:blank` persis lolos gerbang: navigasi gagal
    // hanya karena konteks memang belum dibuka.
    let err = engine
        .konteks_terisolasi_navigasi("about:blank")
        .unwrap_err();
    assert!(err.contains("belum dibuka"), "{err}");
    assert!(!err.contains("mode privasi"), "{err}");

    // Buka `about:blank` persis juga lolos gerbang privasi;
    // hasilnya bergantung Chrome debug setempat (sukses
    // dibuka lalu ditutup, atau galat sambungan CDP jujur),
    // tetapi tidak pernah galat privasi.
    match engine.konteks_terisolasi_buka("about:blank") {
        Ok(_) => {
            engine.konteks_terisolasi_tutup().unwrap();
        }
        Err(err) => assert!(!err.contains("mode privasi"), "{err}"),
    }

    // Privasi mati: gerbang terbuka lagi, navigasi publik
    // gagal hanya karena konteks belum dibuka.
    engine.set_privacy(false).unwrap();
    let err = engine
        .konteks_terisolasi_navigasi("https://contoh.id/")
        .unwrap_err();
    assert!(err.contains("belum dibuka"), "{err}");
    std::fs::remove_dir_all(dir).ok();
}

// ----------------------------------------------------------------
// 2. /stop dan /command berhenti: layanan latar sama-sama mati
// ----------------------------------------------------------------

#[test]
fn stop_dan_command_berhenti_mematikan_daemon_dan_companion() {
    for jalur in ["stop", "command"] {
        let dir = temp_dir(&format!("layanan-{jalur}"));
        let (engine, port, token, stop, pegangan) = start_server(&dir);

        let res = post(
            port,
            "/daemon/mulai",
            &token,
            r#"{"direktori":"","clipboard":false,"fokus":false}"#,
        );
        assert!(res.contains("\"ok\":true"), "{jalur}: {res}");
        let res = post(
            port,
            "/companion/mulai",
            &token,
            r#"{"alamat":"127.0.0.1:0"}"#,
        );
        assert!(res.contains("\"ok\":true"), "{jalur}: {res}");
        let res = post(port, "/daemon/status", &token, "{}");
        assert!(res.contains("\"jalan\":true"), "{jalur}: {res}");
        let res = post(port, "/companion/status", &token, "{}");
        assert!(res.contains("\"jalan\":true"), "{jalur}: {res}");

        let res = if jalur == "stop" {
            post(port, "/stop", &token, "{}")
        } else {
            // Frasa suara darurat lewat /command: jalur yang
            // dulu hanya menaikkan generasi dan meninggalkan
            // daemon/companion tetap jalan.
            post(
                port,
                "/command",
                &token,
                r#"{"command":"berhenti","source":"voice"}"#,
            )
        };
        assert!(res.starts_with("HTTP/1.1 200"), "{jalur}: {res}");
        assert!(engine.is_stopped(), "{jalur}: engine wajib berhenti");

        let res = post(port, "/daemon/status", &token, "{}");
        assert!(res.contains("\"jalan\":false"), "{jalur}: {res}");
        let res = post(port, "/companion/status", &token, "{}");
        assert!(res.contains("\"jalan\":false"), "{jalur}: {res}");

        stop.store(true, Ordering::SeqCst);
        let _ = pegangan.join();
        std::fs::remove_dir_all(dir).ok();
    }
}

// ----------------------------------------------------------------
// Rendah: hapus skill/episode — 403 saat berhenti + batas laju
// ----------------------------------------------------------------

#[test]
fn hapus_skill_episode_403_saat_berhenti_lewat_http() {
    let dir = temp_dir("hapus-403");
    let (engine, port, token, stop, pegangan) = start_server(&dir);
    engine.emergency_stop();
    for (path, body) in [
        ("/skill/hapus", r#"{"nama":"apa-pun"}"#),
        ("/episode/hapus", r#"{"id":1}"#),
    ] {
        let res = post(port, path, &token, body);
        assert!(res.starts_with("HTTP/1.1 403"), "{path}: {res}");
        assert!(res.contains("Berhenti darurat"), "{path}: {res}");
    }
    for path in ["/skill/daftar", "/episode/daftar"] {
        let res = post(port, path, &token, "{}");
        assert!(res.starts_with("HTTP/1.1 200"), "{path}: {res}");
    }
    stop.store(true, Ordering::SeqCst);
    let _ = pegangan.join();
    std::fs::remove_dir_all(dir).ok();
}

#[test]
fn hapus_skill_episode_kena_batas_laju() {
    for (path, body) in [
        ("/skill/hapus", r#"{"nama":"tidak-ada"}"#),
        ("/episode/hapus", r#"{"id":999999}"#),
    ] {
        let dir = temp_dir("hapus-rate");
        let (_engine, port, token, stop, pegangan) = start_server(&dir);
        let mut kena_429 = false;
        for _ in 0..60 {
            let res = post(port, path, &token, body);
            if res.starts_with("HTTP/1.1 429") {
                kena_429 = true;
                break;
            }
            assert!(res.starts_with("HTTP/1.1 200"), "{path}: {res}");
        }
        assert!(kena_429, "{path} tidak masuk rate_route");
        stop.store(true, Ordering::SeqCst);
        let _ = pegangan.join();
        std::fs::remove_dir_all(dir).ok();
    }
}

// ----------------------------------------------------------------
// Rendah: toko skill sembuh — tmp 0600 + counter atomik
// ----------------------------------------------------------------

fn skill_uji() -> SkillSembuh {
    SkillSembuh::baru(
        "simpan-dokumen",
        vec![Selector {
            app: "notepad.exe".to_string(),
            element_id: "aid:simpan".to_string(),
            role: ElementRole::Button,
            name: "Simpan".to_string(),
            bounds: None,
        }],
        1_700_000_000,
    )
    .unwrap()
}

#[test]
fn toko_skill_sembuh_berkas_0600_dan_tulis_bersamaan_tanpa_tabrakan_tmp() {
    let dir = temp_dir("toko-sembuh");
    let toko = TokoSkillSembuh::baru(&dir);
    toko.simpan(&skill_uji()).unwrap();
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        let mode = std::fs::metadata(&toko.path).unwrap().permissions().mode();
        assert_eq!(mode & 0o777, 0o600, "berkas skill sembuh wajib 0600");
    }

    // Tulis bersamaan dari banyak thread: nama tmp counter
    // atomik tidak pernah bertabrakan (create_new tidak
    // gagal karena nama sama) dan tidak ada tmp tertinggal.
    let mut pegangan = Vec::new();
    for _ in 0..8 {
        let dir_thread = dir.clone();
        pegangan.push(std::thread::spawn(move || {
            let toko = TokoSkillSembuh::baru(&dir_thread);
            for _ in 0..10 {
                toko.simpan(&skill_uji()).unwrap();
            }
        }));
    }
    for pegangan in pegangan {
        pegangan.join().unwrap();
    }
    assert_eq!(toko.daftar().len(), 1);
    let sisa_tmp: Vec<String> = std::fs::read_dir(&dir)
        .unwrap()
        .filter_map(|e| e.ok())
        .map(|e| e.file_name().to_string_lossy().to_string())
        .filter(|nama| nama.contains(".tmp-"))
        .collect();
    assert!(sisa_tmp.is_empty(), "tmp tertinggal: {sisa_tmp:?}");
    std::fs::remove_dir_all(dir).ok();
}

// ----------------------------------------------------------------
// Rendah: ketik tanpa fokus — enabled && visible
// ----------------------------------------------------------------

fn elemen(enabled: bool, visible: bool) -> ElementSnapshot {
    ElementSnapshot {
        snapshot_id: "snap-1".to_string(),
        element_id: "aid:kolom".to_string(),
        app: "notepad.exe".to_string(),
        window_id: "hwnd:42".to_string(),
        role: ElementRole::TextField,
        name: "Kolom".to_string(),
        enabled,
        visible,
        focused: false,
        bounds: None,
        actions: vec!["set_text".to_string()],
        value: None,
    }
}

#[test]
fn elemen_tanpa_fokus_wajib_aktif_dan_terlihat() {
    assert!(elemen_siap_tanpa_fokus(&elemen(true, true)));
    assert!(!elemen_siap_tanpa_fokus(&elemen(false, true)));
    assert!(!elemen_siap_tanpa_fokus(&elemen(true, false)));
    assert!(!elemen_siap_tanpa_fokus(&elemen(false, false)));
}

/// Penjaga kabel yang tidak bisa dijalankan di Linux:
/// implementasi Windows `type_in_element_tanpa_fokus` wajib
/// memeriksa kesiapan elemen sebelum `uia::type_in`, gerbang
/// egress konteks wajib sebelum CDP/navigasi, dan kedua
/// jalur berhenti wajib lewat helper tunggal yang sama.
#[test]
fn urutan_gerbang_dan_helper_tunggal_di_sumber() {
    let desktop = std::fs::read_to_string("src/desktop.rs").unwrap();
    let mulai = desktop
        .rfind("fn type_in_element_tanpa_fokus")
        .expect("implementasi type_in_element_tanpa_fokus");
    let badan = &desktop[mulai..];
    let cek = badan
        .find("elemen_siap_tanpa_fokus(element)")
        .expect("cek enabled&&visible di ketik tanpa fokus");
    let ketik = badan
        .find("crate::uia::type_in")
        .expect("panggilan uia::type_in");
    assert!(cek < ketik, "cek kesiapan wajib sebelum SetValue");

    let engine = std::fs::read_to_string("src/engine.rs").unwrap();
    let buka = engine
        .find("pub fn konteks_terisolasi_buka")
        .expect("konteks_terisolasi_buka");
    let badan_buka = &engine[buka..];
    assert!(
        badan_buka.find("cek_egress_konteks_latar(url)?").unwrap()
            < badan_buka.find("connect_active_tab()").unwrap(),
        "gerbang egress buka wajib sebelum CDP"
    );
    let navigasi = engine
        .find("pub fn konteks_terisolasi_navigasi")
        .expect("konteks_terisolasi_navigasi");
    let badan_navigasi = &engine[navigasi..];
    assert!(
        badan_navigasi
            .find("cek_egress_konteks_latar(url)?")
            .unwrap()
            < badan_navigasi.find("konteks.navigasi(url)").unwrap(),
        "gerbang egress navigasi wajib sebelum navigasi"
    );

    let server = std::fs::read_to_string("src/server.rs").unwrap();
    // Definisi helper + panggilan /command + panggilan /stop
    // (+ tes unitnya): tidak ada salinan logika berhenti lain
    // yang mematikan companion di luar helper/rute companion.
    assert!(
        server
            .matches("hentikan_layanan_latar(mandor_state)")
            .count()
            >= 2,
        "/stop dan /command wajib memanggil helper yang sama"
    );

    let sembuh = std::fs::read_to_string("src/sembuh.rs").unwrap();
    let tulis = sembuh.find("fn tulis_semua").expect("tulis_semua");
    let badan_tulis = &sembuh[tulis..];
    assert!(
        badan_tulis.contains("AtomicU64") && badan_tulis.contains("fetch_add(1"),
        "nama tmp wajib dari counter atomik monotonik"
    );
    assert!(
        badan_tulis.contains("mode(0o600)"),
        "tmp skill sembuh wajib lahir 0600 di Unix"
    );
}
