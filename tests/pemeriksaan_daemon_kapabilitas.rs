//! Regresi pilar 5+6 (v0.9.4): daemon peristiwa + anggaran
//! interupsi + persiapan diam, manifest kapabilitas MCP/skill
//! (bawaan tanpa jaringan), remote companion LAN/Tailscale
//! (pairing hash, batas laju, kill-switch), golden eval
//! routing/UIA/CDP/injeksi, dan rute HUD-nya (batas laju +
//! Berhenti Darurat).

use std::collections::BTreeMap;
use std::io::{Read, Write};
use std::net::{IpAddr, SocketAddr, TcpStream};
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;
use std::time::Duration;

use semar::daemon::{
    aksi_dari_clipboard, diff_poll, judul_aman, mode_platform, pindai_direktori, AnggaranInterupsi,
    DaemonHandle, JenisPeristiwa, KeadaanPoll, KeputusanTampil, KonfigDaemon, MesinDaemon,
    ModePantau, PeristiwaDaemon, TokoPersiapan, Urgensi,
};
use semar::engine::{Engine, Launcher};
use semar::kapabilitas::{
    alamat_bind_boleh, cek_domain, cek_path, cek_url, mulai_companion, parse_manifest,
    validasi_bind, JenisKapabilitas, ManifestKapabilitas, PembatasLaju, TokenPairing,
    MAKS_GAGAL_AUTH,
};
use semar::sandbox::Sandbox;
use semar::server::Server;

fn temp_dir(label: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!(
        "semar-pilar56-{label}-{}-{}",
        std::process::id(),
        semar::sha256::random_hex(4)
    ));
    std::fs::create_dir_all(&dir).unwrap();
    dir
}

#[test]
fn anggaran_interupsi_menahan_bos_aktif_jeda_dan_anggaran_habis() {
    let mut anggaran = AnggaranInterupsi::baru(2, 60_000, 20_000);
    // Bos aktif (idle kecil) dan idle tidak diketahui: diam.
    assert_eq!(
        anggaran.putuskan(1_000_000, Urgensi::Normal, Some(1_000)),
        KeputusanTampil::TahanBosAktif
    );
    assert_eq!(
        anggaran.putuskan(1_000_000, Urgensi::Normal, None),
        KeputusanTampil::TahanBosAktif
    );
    // Urgensi rendah tidak pernah mengganggu.
    assert_eq!(
        anggaran.putuskan(1_000_000, Urgensi::Rendah, Some(999_999)),
        KeputusanTampil::SiapkanDiam
    );
    // Mendesak melewati semua.
    assert_eq!(
        anggaran.putuskan(1_000_000, Urgensi::Mendesak, Some(0)),
        KeputusanTampil::Tampil
    );
    // Idle cukup: tampil, lalu jeda menahan yang berikutnya.
    assert_eq!(
        anggaran.putuskan(1_000_000, Urgensi::Normal, Some(60_000)),
        KeputusanTampil::Tampil
    );
    anggaran.catat_tampil(1_000_000);
    assert_eq!(
        anggaran.putuskan(1_030_000, Urgensi::Normal, Some(60_000)),
        KeputusanTampil::TahanJeda
    );
    // Sesudah jeda tampil lagi; anggaran 2/jam kemudian habis.
    assert_eq!(
        anggaran.putuskan(1_120_000, Urgensi::Normal, Some(60_000)),
        KeputusanTampil::Tampil
    );
    anggaran.catat_tampil(1_120_000);
    assert_eq!(anggaran.sisa(1_120_000), 0);
    assert_eq!(
        anggaran.putuskan(1_300_000, Urgensi::Normal, Some(60_000)),
        KeputusanTampil::TahanAnggaran
    );
    // Jam bergeser: anggaran pulih.
    assert_eq!(anggaran.sisa(1_120_000 + 3_700_000), 2);
}

#[test]
fn mesin_daemon_debounce_dan_persiapan_satu_klik_sekali() {
    let mut mesin = MesinDaemon::new();
    let buat = |waktu: u64| {
        let mut p = PeristiwaDaemon::baru(
            JenisPeristiwa::BerkasBerubah,
            "/kerja/laporan.txt",
            "Berkas berubah: /kerja/laporan.txt",
            waktu,
        );
        p.idle_ms = Some(60_000);
        p.aksi_satu_klik = Some("status".to_string());
        p
    };
    let pertama = mesin.terima(&buat(1_000_000));
    assert!(!pertama.tergabung);
    assert_eq!(pertama.keputusan, KeputusanTampil::Tampil);
    // Ledakan sejenis dalam debounce tergabung, tidak mengganggu lagi.
    let kedua = mesin.terima(&buat(1_000_500));
    assert!(kedua.tergabung);
    assert_eq!(kedua.keputusan, KeputusanTampil::SiapkanDiam);
    assert_eq!(pertama.persiapan_id, kedua.persiapan_id);
    assert_eq!(mesin.total_tampil, 1);
    assert_eq!(mesin.total_tergabung, 1);
    // Satu klik mengambil kartu tepat sekali.
    let id = pertama.persiapan_id.unwrap();
    let kartu = mesin.persiapan.ambil(id, 1_001_000).expect("kartu ada");
    assert_eq!(kartu.aksi.as_deref(), Some("status"));
    assert_eq!(kartu.tergabung, 2);
    assert!(mesin.persiapan.ambil(id, 1_001_000).is_none());
}

#[test]
fn toko_persiapan_kedaluwarsa_dan_terbatas() {
    let mut toko = TokoPersiapan::new();
    let id = toko.tambah("k1", "judul".to_string(), None, 0);
    // Kedaluwarsa (30 menit) tidak bisa diambil.
    assert!(toko.ambil(id, 31 * 60 * 1_000).is_none());
    for i in 0..40 {
        toko.tambah(&format!("k{i}"), format!("judul {i}"), None, 1_000);
    }
    assert!(toko.len() <= semar::daemon::MAKS_PERSIAPAN);
    assert_eq!(toko.daftar(1_000).len(), toko.len());
}

#[test]
fn diff_poll_berkas_clipboard_fokus_idle_tanpa_isi_clipboard() {
    let mut lama = KeadaanPoll::default();
    lama.berkas.insert(PathBuf::from("/kerja/a.txt"), (10, 100));
    lama.clipboard_hash = Some("hash-lama".to_string());
    lama.jendela_fokus = Some("Chrome".to_string());
    lama.idle_ms = Some(1_000);

    let mut baru = KeadaanPoll::default();
    baru.berkas.insert(PathBuf::from("/kerja/a.txt"), (12, 200));
    baru.berkas.insert(PathBuf::from("/kerja/b.txt"), (1, 200));
    baru.clipboard_hash = Some("hash-baru".to_string());
    baru.clipboard_panjang = 42;
    baru.clipboard_aksi = aksi_dari_clipboard("https://contoh.com/x");
    baru.jendela_fokus = Some("password: hunter2xyz".to_string());
    baru.idle_ms = Some(400_000);

    let peristiwa = diff_poll(&lama, &baru, 5_000, 300_000);
    let jenis: Vec<JenisPeristiwa> = peristiwa.iter().map(|p| p.jenis).collect();
    assert!(jenis.contains(&JenisPeristiwa::BerkasBerubah), "{jenis:?}");
    assert!(jenis.contains(&JenisPeristiwa::BerkasMuncul), "{jenis:?}");
    assert!(
        jenis.contains(&JenisPeristiwa::ClipboardBerubah),
        "{jenis:?}"
    );
    assert!(jenis.contains(&JenisPeristiwa::FokusJendela), "{jenis:?}");
    assert!(jenis.contains(&JenisPeristiwa::IdleMulai), "{jenis:?}");
    // Isi clipboard tidak ada di ringkasan; judul berahasia diredaksi.
    for p in &peristiwa {
        assert!(!p.ringkasan.contains("hunter2xyz"), "{}", p.ringkasan);
        assert!(!p.ringkasan.contains("contoh.com"), "{}", p.ringkasan);
    }
    let clipboard = peristiwa
        .iter()
        .find(|p| p.jenis == JenisPeristiwa::ClipboardBerubah)
        .unwrap();
    assert_eq!(
        clipboard.aksi_satu_klik.as_deref(),
        Some("buka https://contoh.com/x")
    );
    assert_eq!(judul_aman("password: hunter2xyz"), "(judul diredaksi)");
    // Clipboard bukan URL tunggal: tidak ada aksi karangan.
    assert_eq!(aksi_dari_clipboard("halo dunia"), None);
    assert_eq!(aksi_dari_clipboard("https://a.com https://b.com"), None);
}

#[test]
fn pindai_dan_daemon_polling_melihat_berkas_baru() {
    let dir = temp_dir("pantau");
    std::fs::write(dir.join("awal.txt"), "awal").unwrap();
    let pindai = pindai_direktori(std::slice::from_ref(&dir));
    assert_eq!(pindai.len(), 1);

    let konfig = KonfigDaemon {
        direktori: vec![dir.clone()],
        interval_poll_ms: 500,
        pantau_clipboard: false,
        pantau_fokus: false,
        ..KonfigDaemon::default()
    };
    let (handle, rx) = DaemonHandle::mulai(konfig).expect("daemon mulai");
    assert!(handle.berjalan());
    // Mode jujur per platform.
    if cfg!(windows) {
        assert_eq!(mode_platform(500), ModePantau::WindowsNative);
    } else {
        assert_eq!(
            mode_platform(500),
            ModePantau::PollingFallback { interval_ms: 500 }
        );
    }
    std::thread::sleep(Duration::from_millis(700));
    std::fs::write(dir.join("baru.txt"), "baru").unwrap();
    let batas = std::time::Instant::now() + Duration::from_secs(8);
    let mut ketemu = false;
    while std::time::Instant::now() < batas {
        match rx.recv_timeout(Duration::from_millis(500)) {
            Ok(p) if p.ringkasan.contains("baru.txt") => {
                ketemu = true;
                break;
            }
            Ok(_) => continue,
            Err(_) => continue,
        }
    }
    handle.berhenti();
    assert!(ketemu, "daemon tidak melihat berkas baru");
    std::fs::remove_dir_all(dir).ok();
}

#[test]
fn manifest_bawaan_tanpa_jaringan_dan_parse_ketat() {
    let bawaan = ManifestKapabilitas::tanpa_apa_apa("x", JenisKapabilitas::Mcp);
    assert!(!bawaan.jaringan);
    assert!(!cek_domain(&bawaan, "contoh.com").boleh());
    assert!(!cek_url(&bawaan, "https://contoh.com/").boleh());
    assert!(!cek_path(&bawaan, &std::env::temp_dir()).boleh());

    // Domain terisi tetapi jaringan mati = galat eksplisit.
    assert!(parse_manifest("a|mcp||contoh.com|jaringan:tidak").is_err());
    // Direktori relatif dan .. ditolak.
    assert!(parse_manifest("a|mcp|relatif/dir||jaringan:tidak").is_err());
    assert!(parse_manifest("a|mcp|/kerja/../etc||jaringan:tidak").is_err());
    // Domain metadata ditolak sejak parse.
    assert!(parse_manifest("a|mcp||169.254.169.254|jaringan:ya").is_err());
    // Nama dobel ditolak.
    assert!(parse_manifest("a|mcp|||\na|skill|||").is_err());

    let manifest = parse_manifest(
        "# komentar\nkonektor|mcp|/kerja/data|*.contoh.com;api.lain.id|jaringan:ya\nskill-saya|skill|/kerja||jaringan:tidak",
    )
    .unwrap();
    assert_eq!(manifest.len(), 2);
    assert!(manifest[0].jaringan);
    assert!(!manifest[1].jaringan);
}

#[test]
fn cek_domain_wildcard_satu_label_dan_metadata_selalu_tolak() {
    let manifest = parse_manifest("k|mcp||*.contoh.com;api.lain.id|jaringan:ya").unwrap();
    let m = &manifest[0];
    assert!(cek_domain(m, "app.contoh.com").boleh());
    assert!(!cek_domain(m, "contoh.com").boleh());
    assert!(!cek_domain(m, "a.b.contoh.com").boleh());
    assert!(!cek_domain(m, "appcontoh.com").boleh());
    assert!(cek_domain(m, "api.lain.id").boleh());
    assert!(!cek_domain(m, "metadata.google.internal").boleh());
    assert!(cek_url(m, "https://app.contoh.com/x?y=1").boleh());
    assert!(!cek_url(m, "https://user:pass@app.contoh.com/").boleh());
    assert!(!cek_url(m, "file:///etc/passwd").boleh());
    assert!(!cek_url(m, "https://169.254.169.254/").boleh());
}

#[test]
fn cek_path_di_dalam_akar_dan_symlink_kabur_ditolak() {
    let dir = temp_dir("manifest");
    let akar = dir.join("data");
    std::fs::create_dir_all(akar.join("sub")).unwrap();
    std::fs::write(akar.join("sub/berkas.txt"), "isi").unwrap();
    let manifest = parse_manifest(&format!("k|skill|{}||jaringan:tidak", akar.display())).unwrap();
    let m = &manifest[0];
    assert!(cek_path(m, &akar.join("sub/berkas.txt")).boleh());
    // Berkas belum ada di dalam akar tetap dinilai dari leluhurnya.
    assert!(cek_path(m, &akar.join("sub/baru.txt")).boleh());
    assert!(!cek_path(m, &dir.join("di-luar.txt")).boleh());
    assert!(!cek_path(m, PathBuf::from("relatif.txt").as_path()).boleh());
    #[cfg(unix)]
    {
        let luar = dir.join("rahasia.txt");
        std::fs::write(&luar, "rahasia").unwrap();
        let tautan = akar.join("tautan.txt");
        std::os::unix::fs::symlink(&luar, &tautan).unwrap();
        assert!(
            !cek_path(m, &tautan).boleh(),
            "symlink kabur dari akar harus ditolak"
        );
    }
    std::fs::remove_dir_all(dir).ok();
}

#[test]
fn argumen_mcp_dan_langkah_skill_dinilai_manifest() {
    use semar::fase4::{cek_argumen_manifest, cek_langkah_skill_manifest};
    use semar::mcp::Json;
    let bawaan = ManifestKapabilitas::tanpa_apa_apa("k", JenisKapabilitas::Mcp);
    // Teks biasa boleh; URL/path di luar manifest ditolak.
    assert!(cek_argumen_manifest(
        &bawaan,
        &Json::obj(vec![("teks", Json::Str("halo dunia".to_string()))])
    )
    .boleh());
    assert!(!cek_argumen_manifest(
        &bawaan,
        &Json::obj(vec![("url", Json::Str("https://contoh.com/x".to_string()))])
    )
    .boleh());
    assert!(!cek_argumen_manifest(
        &bawaan,
        &Json::obj(vec![("path", Json::Str("/etc/passwd".to_string()))])
    )
    .boleh());
    assert!(!cek_argumen_manifest(
        &bawaan,
        &Json::obj(vec![("path", Json::Str("../kabur.txt".to_string()))])
    )
    .boleh());
    assert!(!cek_langkah_skill_manifest(&bawaan, &["buka https://contoh.com".to_string()]).boleh());
    assert!(cek_langkah_skill_manifest(&bawaan, &["buka chrome".to_string()]).boleh());
}

#[test]
fn bind_companion_hanya_loopback_lan_tailscale() {
    // Companion HTTP teks terang berkendali penuh: hanya
    // 127.0.0.1 persis yang boleh; LAN privat, Tailscale/
    // CGNAT, link-local, ULA, dan ::1 semuanya ditolak
    // (akses jauh hanya lewat terowongan SSH ke loopback).
    assert!(alamat_bind_boleh("127.0.0.1".parse().unwrap()));
    assert!(validasi_bind("127.0.0.1:8765".parse().unwrap()).is_ok());
    for tolak in [
        "192.168.1.5",
        "10.0.0.7",
        "172.16.3.4",
        "100.64.1.2",
        "100.127.255.1",
        "::1",
        "fd7a:115c:a1e0::1",
        "fe80::1",
        "8.8.8.8",
        "1.1.1.1",
        "100.128.0.1",
        "0.0.0.0",
        "::",
        "2606:4700::1",
    ] {
        assert!(!alamat_bind_boleh(tolak.parse().unwrap()), "{tolak}");
        assert!(validasi_bind(
            format!("{tolak}:8765")
                .parse::<SocketAddr>()
                .unwrap_or_else(|_| { format!("[{tolak}]:8765").parse().unwrap() })
        )
        .is_err());
    }
}

#[test]
fn pairing_sekali_pakai_hash_saja_dan_sesi_bisa_dicabut() {
    let (teks, mut pairing) = TokenPairing::buat(1_000);
    // Yang disimpan hash, bukan teks polos.
    assert_ne!(pairing.hash_tersimpan(), teks);
    assert_eq!(pairing.hash_tersimpan().len(), 64);
    // Token salah gagal dan tidak menghabiskan pairing.
    assert!(pairing.tukar("salah", 2_000).is_none());
    let (teks_sesi, mut sesi) = pairing.tukar(&teks, 2_000).expect("pairing sah");
    assert_ne!(sesi.hash_tersimpan(), teks_sesi);
    // Sekali pakai: tukar kedua gagal.
    assert!(pairing.tukar(&teks, 3_000).is_none());
    assert!(sesi.sah(&teks_sesi, 3_000));
    assert!(!sesi.sah("salah", 3_000));
    sesi.cabut();
    assert!(!sesi.sah(&teks_sesi, 3_000));
    // Kedaluwarsa pairing.
    let (teks2, mut pairing2) = TokenPairing::buat(0);
    assert!(pairing2
        .tukar(&teks2, semar::kapabilitas::UMUR_PAIRING_MS + 1)
        .is_none());
}

#[test]
fn pembatas_laju_dan_kunci_gagal_auth() {
    let ip: IpAddr = "192.168.1.9".parse().unwrap();
    let mut pembatas = PembatasLaju::new();
    for i in 0..semar::kapabilitas::MAKS_PERMINTAAN_PER_MENIT {
        assert!(pembatas.izinkan(ip, 1_000 + i as u64));
    }
    assert!(!pembatas.izinkan(ip, 2_000));
    // Menit berikutnya pulih.
    assert!(pembatas.izinkan(ip, 70_000));

    let ip2: IpAddr = "192.168.1.10".parse().unwrap();
    for _ in 0..MAKS_GAGAL_AUTH {
        pembatas.catat_gagal_auth(ip2, 1_000);
    }
    assert!(pembatas.terkunci(ip2, 2_000));
    assert!(!pembatas.izinkan(ip2, 2_000));
    assert!(!pembatas.terkunci(ip2, 1_000 + semar::kapabilitas::KUNCI_AUTH_MS + 1));
}

fn http_companion(alamat: SocketAddr, permintaan: &str) -> String {
    let mut stream =
        TcpStream::connect_timeout(&alamat, Duration::from_secs(3)).expect("sambung companion");
    stream
        .set_read_timeout(Some(Duration::from_secs(3)))
        .unwrap();
    stream.write_all(permintaan.as_bytes()).unwrap();
    let mut respons = String::new();
    let _ = stream.read_to_string(&mut respons);
    respons
}

fn post_companion(alamat: SocketAddr, path: &str, sesi: Option<&str>, badan: &str) -> String {
    let header_sesi = sesi
        .map(|s| format!("x-semar-sesi: {s}\r\n"))
        .unwrap_or_default();
    http_companion(
        alamat,
        &format!(
            "POST {path} HTTP/1.1\r\nhost: {alamat}\r\ncontent-type: application/json\r\n{header_sesi}content-length: {}\r\nconnection: close\r\n\r\n{badan}",
            badan.len()
        ),
    )
}

#[test]
fn companion_pairing_perintah_darurat_dan_kill_switch() {
    let darurat = Arc::new(AtomicBool::new(false));
    let darurat_cb = Arc::clone(&darurat);
    let perintah: Arc<dyn Fn(String) -> String + Send + Sync> =
        Arc::new(|teks: String| format!("dijalankan: {teks}"));
    let (handle, token_pairing) = mulai_companion(
        "127.0.0.1:0".parse().unwrap(),
        perintah,
        Arc::new(move || darurat_cb.load(Ordering::SeqCst)),
    )
    .expect("companion mulai");
    let alamat = handle.alamat;

    // Bind publik ditolak sebelum apa pun.
    assert!(mulai_companion(
        "8.8.8.8:8765".parse().unwrap(),
        Arc::new(|t: String| t),
        Arc::new(|| false),
    )
    .is_err());

    // Tanpa sesi: perintah ditolak.
    let respons = post_companion(alamat, "/perintah", None, "{\"perintah\":\"status\"}");
    assert!(respons.contains("401"), "{respons}");
    // Pairing salah ditolak, benar memberi sesi.
    let respons = post_companion(alamat, "/pair", None, "{\"token\":\"salah\"}");
    assert!(respons.contains("401"), "{respons}");
    let respons = post_companion(
        alamat,
        "/pair",
        None,
        &format!("{{\"token\":\"{token_pairing}\"}}"),
    );
    assert!(respons.contains("200"), "{respons}");
    let sesi =
        semar::server::json_string_field(respons.split("\r\n\r\n").nth(1).unwrap_or(""), "sesi")
            .expect("token sesi");
    // Pairing yang sama tidak bisa dipakai lagi.
    let respons = post_companion(
        alamat,
        "/pair",
        None,
        &format!("{{\"token\":\"{token_pairing}\"}}"),
    );
    assert!(respons.contains("401"), "{respons}");
    // Perintah dengan sesi jalan.
    let respons = post_companion(
        alamat,
        "/perintah",
        Some(&sesi),
        "{\"perintah\":\"buka chrome\"}",
    );
    assert!(respons.contains("dijalankan: buka chrome"), "{respons}");
    // Berhenti darurat membekukan companion.
    darurat.store(true, Ordering::SeqCst);
    let respons = post_companion(
        alamat,
        "/perintah",
        Some(&sesi),
        "{\"perintah\":\"status\"}",
    );
    assert!(respons.contains("403"), "{respons}");
    darurat.store(false, Ordering::SeqCst);
    // Kill-switch: companion mati, sambungan baru gagal/ditolak.
    handle.berhenti();
    let hasil = TcpStream::connect_timeout(&alamat, Duration::from_millis(500));
    assert!(hasil.is_err(), "companion harus mati sesudah kill-switch");
}

#[test]
fn golden_eval_semua_kategori_lulus() {
    let laporan = semar::fase4::jalankan_golden_semar();
    assert!(laporan.semua_lulus(), "{}", laporan.ringkasan());
    for kategori in ["routing", "uia", "cdp", "injeksi"] {
        let (lulus, total) = laporan.per_kategori[kategori];
        assert!(total >= 2, "{kategori} hanya {total} skenario");
        assert_eq!(lulus, total, "{kategori}");
    }
    let _ = BTreeMap::<String, String>::new();
}

#[derive(Default)]
struct Pencatat;
impl Launcher for Pencatat {
    fn launch_app(&self, _path: &std::path::Path, _args: &[String]) -> Result<(), String> {
        Ok(())
    }
    fn open_url(&self, _url: &str) -> Result<(), String> {
        Ok(())
    }
}

fn post_hud(port: u16, token: &str, path: &str, badan: &str) -> String {
    let mut stream = TcpStream::connect(("127.0.0.1", port)).expect("sambung HUD");
    stream
        .set_read_timeout(Some(Duration::from_secs(10)))
        .unwrap();
    let permintaan = format!(
        "POST {path} HTTP/1.1\r\nhost: 127.0.0.1:{port}\r\ncontent-type: application/json\r\nx-semar-token: {token}\r\ncontent-length: {}\r\nconnection: close\r\n\r\n{badan}",
        badan.len()
    );
    stream.write_all(permintaan.as_bytes()).unwrap();
    let mut respons = String::new();
    let _ = stream.read_to_string(&mut respons);
    respons
}

#[test]
fn rute_hud_pilar56_jalan_dan_mutasi_dibekukan_berhenti_darurat() {
    let dir = temp_dir("hud");
    let engine = Arc::new(
        Engine::new(
            Sandbox::open(&dir).unwrap(),
            BTreeMap::new(),
            Box::new(Pencatat),
        )
        .unwrap(),
    );
    let server = Server::bind(Arc::clone(&engine)).unwrap();
    let port = server.port();
    let token = server.token().to_string();
    let stop = Arc::new(AtomicBool::new(false));
    let stop_thread = Arc::clone(&stop);
    let pegangan = std::thread::spawn(move || server.serve_until(stop_thread));

    // Manifest simpan + daftar + cek.
    let respons = post_hud(
        port,
        &token,
        "/kapabilitas/manifest/simpan",
        "{\"teks\":\"konektor|mcp||contoh.com|jaringan:ya\"}",
    );
    assert!(respons.contains("\"ok\":true"), "{respons}");
    let respons = post_hud(
        port,
        &token,
        "/kapabilitas/cek",
        "{\"nama\":\"konektor\",\"url\":\"https://contoh.com/x\"}",
    );
    assert!(respons.contains("Diizinkan"), "{respons}");
    let respons = post_hud(
        port,
        &token,
        "/kapabilitas/cek",
        "{\"nama\":\"konektor\",\"url\":\"https://lain.com/x\"}",
    );
    assert!(respons.contains("Ditolak"), "{respons}");

    // Daemon mulai/status/persiapan/berhenti.
    let badan = format!(
        "{{\"direktori\":{},\"clipboard\":false,\"fokus\":false}}",
        semar::server::escape_json(&dir.display().to_string())
    );
    let respons = post_hud(port, &token, "/daemon/mulai", &badan);
    assert!(respons.contains("\"ok\":true"), "{respons}");
    let respons = post_hud(port, &token, "/daemon/status", "{}");
    assert!(respons.contains("\"jalan\":true"), "{respons}");
    let respons = post_hud(port, &token, "/daemon/persiapan/daftar", "{}");
    assert!(respons.contains("\"persiapan\""), "{respons}");

    // Golden eval lewat HUD.
    let respons = post_hud(port, &token, "/eval/golden", "{}");
    assert!(respons.contains("Golden eval:"), "{respons}");
    assert!(respons.contains("\"ok\":true"), "{respons}");

    // Companion lewat HUD di loopback.
    let respons = post_hud(
        port,
        &token,
        "/companion/mulai",
        "{\"alamat\":\"127.0.0.1:0\"}",
    );
    assert!(respons.contains("token_pairing"), "{respons}");
    let respons = post_hud(port, &token, "/companion/status", "{}");
    assert!(respons.contains("\"jalan\":true"), "{respons}");
    // Bind publik lewat HUD ditolak.
    let respons = post_hud(
        port,
        &token,
        "/companion/mulai",
        "{\"alamat\":\"8.8.8.8:8765\"}",
    );
    assert!(respons.contains("\"ok\":false"), "{respons}");

    // Berhenti darurat: mutasi dibekukan, status + kill tetap jalan.
    engine.emergency_stop();
    let respons = post_hud(port, &token, "/daemon/mulai", &badan);
    assert!(respons.contains("403"), "{respons}");
    let respons = post_hud(
        port,
        &token,
        "/companion/mulai",
        "{\"alamat\":\"127.0.0.1:0\"}",
    );
    assert!(respons.contains("403"), "{respons}");
    let respons = post_hud(port, &token, "/daemon/status", "{}");
    assert!(respons.contains("\"berhenti_darurat\":true"), "{respons}");
    let respons = post_hud(port, &token, "/daemon/berhenti", "{}");
    assert!(respons.contains("\"ok\":true"), "{respons}");
    let respons = post_hud(port, &token, "/companion/berhenti", "{}");
    assert!(respons.contains("\"ok\":true"), "{respons}");

    // Batas laju rute baru: banjir status akhirnya 429.
    let mut kena_429 = false;
    for _ in 0..60 {
        let respons = post_hud(port, &token, "/daemon/status", "{}");
        if respons.contains("429") {
            kena_429 = true;
            break;
        }
    }
    assert!(kena_429, "rute pilar 5+6 wajib kena batas laju");

    stop.store(true, Ordering::SeqCst);
    let _ = pegangan.join();
    std::fs::remove_dir_all(dir).ok();
}
