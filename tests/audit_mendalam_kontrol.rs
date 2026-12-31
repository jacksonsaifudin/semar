//! Regresi audit mendalam area kontrol+keamanan+server:
//! gerbang berhenti/privasi jembatan Chrome, companion
//! loopback saja, token ekstensi terpisah, pola Gmail,
//! encoder kueri, berhenti darurat teks, allowlist tab,
//! meter/saring panel, volume, layar, profil kendali.
//! Semua lokal tanpa Chrome/Windows sungguhan.

use std::collections::{BTreeMap, BTreeSet};
use std::io::{Read, Write};
use std::net::TcpStream;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;

use semar::command::{parse_command, Action};
use semar::desktop::{
    jalankan_volume, persen_kanal_pactl, skala_kanal_volume, BackendVolume, KeadaanVolume,
    VolumeAction,
};
use semar::desktop_state::{Bounds, ElementRole, ElementSnapshot, WindowSnapshot};
use semar::engine::{module_route_for, siapkan_profil_browser_kendali, Engine, Launcher};
use semar::kapabilitas::{alamat_bind_boleh, validasi_bind};
use semar::pola::{encode_kueri, tafsir_pola};
use semar::sandbox::Sandbox;
use semar::server::{saring_alasan_aman, Server};

fn temp_dir(label: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!(
        "semar-audit-kontrol-{label}-{}-{}",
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

fn langkah(teks: &str) -> Option<Vec<String>> {
    tafsir_pola(teks, &BTreeSet::new()).map(|t| t.langkah)
}

// ----------------------------------------------------------------
// KRITIS-1: registry + gerbang berhenti/privasi jembatan
// ----------------------------------------------------------------

#[test]
fn frasa_jembatan_terdaftar_dan_berisiko() {
    for frasa in [
        "daftar tab chrome",
        "buka tab chrome https://contoh.id",
        "pindah tab chrome 2",
        "tutup tab chrome 2",
        "youtube chrome play",
        "cari youtube chrome kucing",
        "putar youtube chrome kucing",
        "baca gmail chrome",
        "kirim gmail chrome a@b.id | halo | isi",
        "daftar ekstensi chrome",
        "aktifkan ekstensi chrome AdBlock",
        "nonaktifkan ekstensi chrome AdBlock",
        "hasil ekstensi chrome",
    ] {
        let rute = module_route_for(frasa)
            .unwrap_or_else(|| panic!("{frasa} tidak terdaftar MODULE_ROUTES"));
        assert!(rute.2, "{frasa} wajib berisiko (audit fail-closed)");
    }
}

#[test]
fn berhenti_membekukan_jembatan_dan_antrian_ekstensi() {
    let dir = temp_dir("berhenti-jembatan");
    let engine = engine_in(&dir);
    assert!(engine.antri_ext_chrome("{\"aksi\":\"daftar_ekstensi\"}".into()));
    engine.emergency_stop();
    // Antrian lama dibuang, pengiriman + antrian baru beku.
    assert!(engine.ambil_perintah_ext_chrome().is_none());
    assert!(!engine.antri_ext_chrome("{\"aksi\":\"daftar_ekstensi\"}".into()));
    for frasa in [
        "daftar tab chrome",
        "buka tab chrome https://contoh.id",
        "youtube chrome play",
        "baca gmail chrome",
        "kirim gmail chrome a@b.id | halo | isi",
        "daftar ekstensi chrome",
        "aktifkan ekstensi chrome AdBlock",
        "nonaktifkan ekstensi chrome AdBlock",
    ] {
        let hasil = engine.handle_command(frasa);
        assert_eq!(hasil.classification, "GAGAL", "{frasa}: {}", hasil.message);
        assert!(
            hasil.message.contains("berhenti darurat"),
            "{frasa}: {}",
            hasil.message
        );
    }
    assert!(engine.ambil_perintah_ext_chrome().is_none());
    engine.reset();
    // Sesudah reset antrian pra-berhenti tidak hidup lagi.
    assert!(engine.ambil_perintah_ext_chrome().is_none());
    std::fs::remove_dir_all(dir).ok();
}

#[test]
fn privasi_membekukan_egress_chrome_gmail_youtube() {
    let dir = temp_dir("privasi-jembatan");
    let engine = engine_in(&dir);
    engine.set_privacy(true).unwrap();
    for frasa in [
        "buka tab chrome https://contoh.id",
        "cari youtube chrome kucing",
        "putar youtube chrome kucing",
        "youtube chrome play",
        "baca gmail chrome",
        "kirim gmail chrome a@b.id | halo | isi",
        "aktifkan ekstensi chrome AdBlock",
    ] {
        let hasil = engine.handle_command(frasa);
        assert_eq!(hasil.classification, "GAGAL", "{frasa}: {}", hasil.message);
        assert!(
            hasil.message.contains("Mode Privasi"),
            "{frasa}: {}",
            hasil.message
        );
    }
    std::fs::remove_dir_all(dir).ok();
}

// ----------------------------------------------------------------
// TINGGI-2: companion hanya 127.0.0.1
// ----------------------------------------------------------------

#[test]
fn companion_hanya_loopback_persis() {
    assert!(alamat_bind_boleh("127.0.0.1".parse().unwrap()));
    for tolak in [
        "192.168.1.5",
        "10.0.0.7",
        "172.16.3.4",
        "100.64.1.2",
        "169.254.1.2",
        "8.8.8.8",
        "0.0.0.0",
        "::1",
        "fd7a:115c:a1e0::1",
        "fe80::1",
        "::",
    ] {
        assert!(!alamat_bind_boleh(tolak.parse().unwrap()), "{tolak}");
        let alamat: std::net::SocketAddr = format!("{tolak}:8765")
            .parse()
            .unwrap_or_else(|_| format!("[{tolak}]:8765").parse().unwrap());
        let err = validasi_bind(alamat).unwrap_err();
        assert!(err.contains("127.0.0.1"), "{tolak}: {err}");
    }
    assert!(validasi_bind("127.0.0.1:8765".parse().unwrap()).is_ok());
}

// ----------------------------------------------------------------
// TINGGI-3 + KRITIS-1 server: token ekstensi, gerbang mutasi
// ----------------------------------------------------------------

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

#[test]
fn token_ekstensi_terpisah_dan_gerbang_server() {
    let dir = temp_dir("token-ekstensi");
    let engine = Arc::new(engine_in(&dir));
    let server = Server::bind(Arc::clone(&engine)).unwrap();
    let port = server.port();
    let token_panel = server.token().to_string();
    let token_ext = server.token_ekstensi().to_string();
    assert_ne!(token_panel, token_ext);
    let stop = Arc::new(AtomicBool::new(false));
    let stop_thread = Arc::clone(&stop);
    let pegangan = std::thread::spawn(move || server.serve_until(stop_thread));

    // Token ekstensi ditolak di /command; token panel
    // ditolak di /ext/poll; token ekstensi sah di /ext/*.
    let res = post(port, "/command", &token_ext, r#"{"command":"status"}"#);
    assert!(res.starts_with("HTTP/1.1 401"), "{res}");
    let res = post(port, "/ext/poll", &token_panel, "{}");
    assert!(res.starts_with("HTTP/1.1 401"), "{res}");
    let res = post(port, "/ext/poll", &token_ext, "{}");
    assert!(res.starts_with("HTTP/1.1 200"), "{res}");
    assert!(res.contains("\"perintah\":null"), "{res}");
    // Panel bisa membaca port+token ekstensi untuk opsi.
    let res = post(port, "/ext/token", &token_panel, "{}");
    assert!(res.contains(&token_ext), "{res}");
    assert!(res.contains(&format!("\"port\":{port}")), "{res}");
    let res = post(port, "/ext/token", &token_ext, "{}");
    assert!(res.starts_with("HTTP/1.1 401"), "{res}");

    // Antrian tidak diserahkan sesudah berhenti; mutasi
    // v098 dibekukan gerbang pusat.
    assert!(engine.antri_ext_chrome("{\"aksi\":\"daftar_ekstensi\"}".into()));
    let res = post(port, "/stop", &token_panel, "{}");
    assert!(res.starts_with("HTTP/1.1 200"), "{res}");
    let res = post(port, "/ext/poll", &token_ext, "{}");
    assert!(res.contains("\"perintah\":null"), "{res}");
    assert!(res.contains("berhenti_darurat"), "{res}");
    let res = post(port, "/overlay/aktifkan", &token_panel, "{}");
    assert!(res.starts_with("HTTP/1.1 403"), "{res}");
    let res = post(port, "/shadow/buka", &token_panel, "{}");
    assert!(res.starts_with("HTTP/1.1 403"), "{res}");
    // Status baca-saja v098 tetap boleh.
    let res = post(port, "/v098/status", &token_panel, "{}");
    assert!(res.starts_with("HTTP/1.1 200"), "{res}");

    stop.store(true, Ordering::SeqCst);
    let _ = pegangan.join();
    std::fs::remove_dir_all(dir).ok();
}

#[test]
fn ekstensi_js_persis_tanpa_bawaan() {
    let akar = Path::new(env!("CARGO_MANIFEST_DIR")).join("ekstensi-chrome");
    let bg = std::fs::read_to_string(akar.join("background.js")).unwrap();
    assert!(bg.contains("chrome.runtime.id"), "anti-mati-sendiri");
    assert!(
        bg.contains("toLowerCase() === nama.toLowerCase()"),
        "nama persis"
    );
    assert!(!bg.contains(".includes("), "tanpa substring: {bg}");
    assert!(!bg.contains("55772"));
    let opsi = std::fs::read_to_string(akar.join("options.html")).unwrap();
    assert!(!opsi.contains("55772"));
    assert!(opsi.contains("Token Ekstensi Chrome"));
    assert!(opsi.contains("bukan token panel"));
}

// ----------------------------------------------------------------
// TINGGI-4: origin + JS Gmail/YouTube
// ----------------------------------------------------------------

#[test]
fn origin_dan_js_gmail_youtube_persis() {
    assert!(semar::cdp::origin_gmail_sah("https://mail.google.com"));
    assert!(!semar::cdp::origin_gmail_sah(
        "https://mail.google.com.evil.id"
    ));
    assert!(semar::cdp::origin_youtube_sah("https://www.youtube.com"));
    assert!(!semar::cdp::origin_youtube_sah(
        "https://youtube.com.evil.id"
    ));
    assert!(semar::cdp::JS_GMAIL_BACA.contains("location.origin!=='https://mail.google.com'"));
    let kirim = semar::cdp::js_gmail_kirim("a@b.id", "Halo", "isi");
    assert!(kirim.contains("tidak ditimpa"), "{kirim}");
    assert!(
        kirim.contains("t==='Send'||t==='Kirim'"),
        "tombol persis: {kirim}"
    );
    assert!(
        !kirim.contains("/^(Send|Kirim)/"),
        "tanpa prefix Kirim nanti"
    );
    assert!(kirim.contains("tidak terbaca ulang"));
    assert!(semar::cdp::penerima_gmail_sah("bos@contoh.id"));
    assert!(!semar::cdp::penerima_gmail_sah("bukan-email"));
    assert!(!semar::cdp::penerima_gmail_sah("a@b"));
    assert!(!semar::cdp::penerima_gmail_sah("a b@c.id"));
    let yt = semar::cdp::js_youtube("fullscreen").unwrap();
    assert!(yt.contains("if(!document.fullscreenElement)"), "{yt}");
}

// ----------------------------------------------------------------
// SEDANG-5: pola Gmail/YouTube + encoder
// ----------------------------------------------------------------

#[test]
fn pola_gmail_tidak_rakus_dan_kirim_terstruktur() {
    for frasa in [
        "hapus email masuk",
        "catat email masuk",
        "ketik email masuk",
        "baca gmail lalu hapus emailnya",
    ] {
        assert_ne!(
            langkah(frasa).as_deref(),
            Some(&["baca gmail chrome".to_string()][..]),
            "{frasa} tidak boleh jadi baca-saja"
        );
    }
    assert_eq!(langkah("baca gmail saya").unwrap(), ["baca gmail chrome"]);
    assert_eq!(langkah("cek email masuk").unwrap(), ["baca gmail chrome"]);
    assert_eq!(
        langkah("kirim email ke bos@contoh.id subjek Halo Bos isi Apa kabar?").unwrap(),
        ["kirim gmail chrome bos@contoh.id | Halo Bos | Apa kabar"]
    );
    assert_eq!(
        langkah("kirim gmail ke bos@contoh.id | Halo | Isi pesan").unwrap(),
        ["kirim gmail chrome bos@contoh.id | Halo | Isi pesan"]
    );
    // Kurang bagian: penanda format, bukan None/tebakan.
    assert_eq!(langkah("kirim email").unwrap(), ["kirim gmail chrome"]);
    assert_eq!(
        langkah("putar video kucing lucu di youtube").unwrap(),
        ["putar youtube chrome kucing lucu"]
    );
    assert_eq!(encode_kueri("a & b #c +d"), "a+%26+b+%23c+%2Bd");
}

// ----------------------------------------------------------------
// RENDAH-9 + SEDANG-11
// ----------------------------------------------------------------

#[test]
fn berhenti_darurat_teks_dan_allowlist_tab() {
    let apps = BTreeSet::new();
    for frasa in ["berhenti darurat", "stop darurat", "setop darurat"] {
        assert!(
            matches!(parse_command(frasa, &apps), Ok(Action::Stop)),
            "{frasa}"
        );
    }
    use semar::cdp::validasi_url_tab_baru;
    assert!(validasi_url_tab_baru("chrome://extensions", false).is_ok());
    assert!(validasi_url_tab_baru("chrome://settings", false).is_err());
    assert!(validasi_url_tab_baru("chrome://extensions.evil", false).is_err());
    assert!(validasi_url_tab_baru("http://169.254.169.254/latest/meta-data", false).is_err());
    assert!(validasi_url_tab_baru("http://169.254.169.254/", true).is_err());
    assert!(validasi_url_tab_baru("https://metadata.google.internal/", false).is_err());
    assert!(validasi_url_tab_baru("http://[fe80::1]/", false).is_err());
    // Privat/loopback: Bos langsung boleh, model tidak.
    assert!(validasi_url_tab_baru("http://127.0.0.1:3000/", false).is_ok());
    assert!(validasi_url_tab_baru("http://127.0.0.1:3000/", true).is_err());
    assert!(validasi_url_tab_baru("http://192.168.1.5/", false).is_ok());
    assert!(validasi_url_tab_baru("http://192.168.1.5/", true).is_err());
    assert!(validasi_url_tab_baru("https://contoh.id/", true).is_ok());
    assert!(validasi_url_tab_baru("https://user:pass@contoh.id/", false).is_err());
}

// ----------------------------------------------------------------
// TINGGI-12: saring + meter id naik
// ----------------------------------------------------------------

#[test]
fn saring_alasan_tidak_bocor() {
    let kotor = "gagal account_id=abc123 base_url=https://api.contoh.id/v1 \
                 password hunter2 isi email: rahasia sekali subjek: halo";
    let bersih = saring_alasan_aman(kotor);
    for bocor in ["abc123", "api.contoh.id", "hunter2", "rahasia sekali"] {
        assert!(!bersih.contains(bocor), "{bocor} bocor: {bersih}");
    }
    let bersih = saring_alasan_aman("Authorization: Bearer xyz-token-123");
    assert!(!bersih.contains("xyz-token-123"), "{bersih}");
}

#[test]
fn meter_tugas_id_naik_tiap_tugas() {
    let dir = temp_dir("meter");
    let engine = Arc::new(engine_in(&dir));
    let server = Server::bind(Arc::clone(&engine)).unwrap();
    let port = server.port();
    let token = server.token().to_string();
    let stop = Arc::new(AtomicBool::new(false));
    let stop_thread = Arc::clone(&stop);
    let pegangan = std::thread::spawn(move || server.serve_until(stop_thread));
    let id_dari = |res: &str| -> u64 {
        let pos = res.find("\"tugas_id\":").expect("tugas_id di panel");
        res[pos + 11..]
            .chars()
            .take_while(|c| c.is_ascii_digit())
            .collect::<String>()
            .parse()
            .unwrap()
    };
    let r1 = post(port, "/command", &token, r#"{"command":"status"}"#);
    let r2 = post(port, "/command", &token, r#"{"command":"status"}"#);
    assert!(id_dari(&r2) > id_dari(&r1), "{r1} vs {r2}");
    assert!(r2.contains("\"jalur\":\"lokal\""), "{r2}");
    stop.store(true, Ordering::SeqCst);
    let _ = pegangan.join();
    std::fs::remove_dir_all(dir).ok();
}

// ----------------------------------------------------------------
// SEDANG-6: volume logika backend palsu
// ----------------------------------------------------------------

struct BackendPalsu {
    keadaan: KeadaanVolume,
    punya_bisu_terpisah: bool,
}
impl BackendVolume for BackendPalsu {
    fn baca_volume(&mut self) -> Result<KeadaanVolume, String> {
        Ok(self.keadaan)
    }
    fn tulis_volume(&mut self, kiri: u16, kanan: u16) -> Result<(), String> {
        self.keadaan.kiri = kiri;
        self.keadaan.kanan = kanan;
        Ok(())
    }
    fn atur_bisu_terpisah(&mut self, bisu: bool) -> Result<bool, String> {
        if self.punya_bisu_terpisah {
            self.keadaan.bisu_terpisah = Some(bisu);
            Ok(true)
        } else {
            Ok(false)
        }
    }
}

#[test]
fn volume_bisu_simpan_pulih_rasio_dan_verifikasi() {
    // Tanpa bisu terpisah (WinMM): bisu simpan level,
    // nyala pulihkan persis, bukan 30% tetap.
    let mut backend = BackendPalsu {
        keadaan: KeadaanVolume {
            kiri: 40000,
            kanan: 20000,
            bisu_terpisah: None,
        },
        punya_bisu_terpisah: false,
    };
    let mut simpan = None;
    let akhir = jalankan_volume(&mut backend, VolumeAction::Mute, &mut simpan).unwrap();
    assert!(akhir.bisu() && akhir.kiri == 0 && akhir.kanan == 0);
    assert_eq!(simpan, Some((40000, 20000)));
    let akhir = jalankan_volume(&mut backend, VolumeAction::Unmute, &mut simpan).unwrap();
    assert_eq!((akhir.kiri, akhir.kanan), (40000, 20000));
    // Toggle membaca dulu lalu membalik + verifikasi.
    let akhir = jalankan_volume(&mut backend, VolumeAction::MuteToggle, &mut simpan).unwrap();
    assert!(akhir.bisu());
    let akhir = jalankan_volume(&mut backend, VolumeAction::MuteToggle, &mut simpan).unwrap();
    assert_eq!((akhir.kiri, akhir.kanan), (40000, 20000));
    // Persen = kanal terkeras, bukan rata-rata.
    assert_eq!(akhir.persen(), 61);
    // Skala mempertahankan rasio 2:1.
    let (kiri, kanan) = skala_kanal_volume(40000, 20000, 50);
    assert!(
        kiri.abs_diff(32768) <= 2 && kanan.abs_diff(16384) <= 2,
        "{kiri} {kanan}"
    );
    assert_eq!(persen_kanal_pactl("Volume: front-left: 32768 / 50% / -18 dB, front-right: 16384 / 25% / -24 dB\n        balance 0.00"), vec![50, 25]);

    // Dengan bisu terpisah: level tidak disentuh.
    let mut backend = BackendPalsu {
        keadaan: KeadaanVolume {
            kiri: 30000,
            kanan: 30000,
            bisu_terpisah: Some(false),
        },
        punya_bisu_terpisah: true,
    };
    let mut simpan = None;
    let akhir = jalankan_volume(&mut backend, VolumeAction::Mute, &mut simpan).unwrap();
    assert!(akhir.bisu() && akhir.kiri == 30000);
    let akhir = jalankan_volume(&mut backend, VolumeAction::Unmute, &mut simpan).unwrap();
    assert!(!akhir.bisu() && akhir.kiri == 30000);
}

// ----------------------------------------------------------------
// RENDAH-8 + RENDAH-10
// ----------------------------------------------------------------

#[test]
fn layar_terpotong_ditandai_dan_titik_klik_sah() {
    let jendela = WindowSnapshot {
        id: "w1".into(),
        app: "chrome".into(),
        title: "x".repeat(300),
        focused: true,
        bounds: None,
    };
    let elemen = |enabled: bool, visible: bool, bounds: Option<Bounds>| ElementSnapshot {
        snapshot_id: "s".into(),
        element_id: "e".into(),
        app: "chrome".into(),
        window_id: "w1".into(),
        role: ElementRole::Button,
        name: "Kirim".into(),
        enabled,
        visible,
        focused: false,
        bounds,
        actions: vec!["click".into()],
        value: None,
    };
    let rincian = semar::layar::rincian_layar(
        &[jendela],
        &[elemen(true, true, Bounds::new(i32::MAX - 10, 10, 40, 20))],
        None,
        &[],
    );
    assert!(rincian.contains("[terpotong]"), "{rincian}");
    // Bingkai melampaui i32 ditolak Bounds::new, jadi elemen
    // tidak menawarkan titik klik yang jenuh ke koordinat
    // lain; rincian tetap menyebut elemennya tanpa [klik].
    assert!(!rincian.contains("[klik "), "{rincian}");
    assert_eq!(
        semar::layar::titik_klik_layar(&elemen(
            true,
            true,
            Bounds::new(i32::MAX - 10, 10, 40, 20)
        )),
        None
    );
    assert_eq!(
        semar::layar::titik_klik_layar(&elemen(false, true, Bounds::new(0, 0, 40, 20))),
        None
    );
    assert_eq!(
        semar::layar::titik_klik_layar(&elemen(true, false, Bounds::new(0, 0, 40, 20))),
        None
    );
    assert_eq!(
        semar::layar::titik_klik_layar(&elemen(true, true, Bounds::new(10, 10, 40, 20))),
        Some((30, 20))
    );
}

#[cfg(unix)]
#[test]
fn profil_kendali_tolak_symlink() {
    let dir = temp_dir("profil");
    let profil = siapkan_profil_browser_kendali(&dir).unwrap();
    assert!(profil.is_dir());
    assert!(siapkan_profil_browser_kendali(&dir).is_ok());
    std::fs::remove_dir_all(&profil).unwrap();
    let target = temp_dir("profil-target");
    std::os::unix::fs::symlink(&target, &profil).unwrap();
    let err = siapkan_profil_browser_kendali(&dir).unwrap_err();
    assert!(err.contains("symlink"), "{err}");
    std::fs::remove_dir_all(dir).ok();
    std::fs::remove_dir_all(target).ok();
}
