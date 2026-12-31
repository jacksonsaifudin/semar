//! Regresi audit dobel wilayah server:
//! 1. Penyaring label token/baris berkursor maju — kemunculan
//!    tak cocok tidak boleh menyembunyikan nilai asli sesudahnya
//!    dan semua kemunculan asli dalam satu baris tersaring.
//! 2. Konfirmasi cloud hanya dari klik Bos: izin mikrofon
//!    browser yang sudah granted bukan konfirmasi, kunci
//!    localStorage lama diabaikan/dihapus, dan startListening
//!    bergerbang sebelum recognition.start().
//! 3. Notifikasi panel digabung newline sungguhan, bukan
//!    teks literal backslash-n.

use std::collections::BTreeMap;
use std::io::{Read, Write};
use std::net::TcpStream;
use std::path::Path;
use std::sync::Arc;

use semar::engine::{Engine, Launcher};
use semar::sandbox::Sandbox;
use semar::server::{saring_alasan_aman, saring_label_token, Server};

// ----------------------------------------------------------------
// 1. Helper saring_label_token
// ----------------------------------------------------------------

#[test]
fn label_token_dua_dan_tiga_kemunculan_semua_tersaring() {
    assert_eq!(
        saring_label_token("account_id=AAA111 account_id=BBB222 selesai", "account_id"),
        "account_id=[disaring] account_id=[disaring] selesai"
    );
    assert_eq!(
        saring_label_token(
            "password=satu1 password=dua22 password=tiga333 akhir",
            "password"
        ),
        "password=[disaring] password=[disaring] password=[disaring] akhir"
    );
    // Bentuk spasi tanpa tanda sama dengan, berulang.
    assert_eq!(
        saring_label_token("token abc123 token def456", "token"),
        "token [disaring] token [disaring]"
    );
}

#[test]
fn label_token_awalan_palsu_tidak_menghentikan_pindai() {
    // account_id_info bukan label bernilai; nilai asli sesudahnya
    // tetap wajib tersaring dan isi info publik tidak dirusak.
    assert_eq!(
        saring_label_token("account_id_info=publik account_id=RAHASIA9", "account_id"),
        "account_id_info=publik account_id=[disaring]"
    );
    assert_eq!(
        saring_label_token("passwords=publik password=rahasia1", "password"),
        "passwords=publik password=[disaring]"
    );
    // Dua awalan palsu berturut-turut sebelum yang asli.
    assert_eq!(
        saring_label_token("tokenize tokennya token=asli123", "token"),
        "tokenize tokennya token=[disaring]"
    );
}

#[test]
fn label_token_nilai_kosong_tidak_menghentikan_pindai() {
    assert_eq!(
        saring_label_token("password: , password: hunter2x", "password"),
        "password: , password: [disaring]"
    );
    assert_eq!(
        saring_label_token("token=; token=asli123", "token"),
        "token=; token=[disaring]"
    );
    // Nilai kosong di akhir baris: tidak panik, tidak berubah.
    assert_eq!(saring_label_token("password:", "password"), "password:");
    assert_eq!(saring_label_token("password: ", "password"), "password: ");
}

#[test]
fn label_token_penanda_lama_lalu_nilai_asli() {
    assert_eq!(
        saring_label_token("token=[disaring] token=ASLI123", "token"),
        "token=[disaring] token=[disaring]"
    );
    assert_eq!(
        saring_label_token("token [disaring] token ASLI123 akhir", "token"),
        "token [disaring] token [disaring] akhir"
    );
    // Penanda lama di antara dua nilai asli.
    assert_eq!(
        saring_label_token("secret=satu secret=[disaring] secret=dua", "secret"),
        "secret=[disaring] secret=[disaring] secret=[disaring]"
    );
}

#[test]
fn label_token_kapital_campuran() {
    assert_eq!(
        saring_label_token("PaSsWoRd=Hunter2 PASSWORD=Kedua2", "password"),
        "PaSsWoRd=[disaring] PASSWORD=[disaring]"
    );
    assert_eq!(
        saring_label_token("ACCOUNT_ID=XYZ9 Account_Id=ABC8", "account_id"),
        "ACCOUNT_ID=[disaring] Account_Id=[disaring]"
    );
    // Label argumen kapital pun cocok.
    assert_eq!(
        saring_label_token("password=abc123", "PASSWORD"),
        "password=[disaring]"
    );
}

#[test]
fn label_token_batas_nilai_dan_tanpa_label() {
    // Tanda baca pembatas dipertahankan, nilai sesudahnya lanjut.
    assert_eq!(
        saring_label_token("password=\"hunter2\", password=kedua;", "password"),
        "password=\"[disaring]\", password=[disaring];"
    );
    // Unicode sebelum label tidak menggeser indeks byte.
    assert_eq!(
        saring_label_token("catatan é password=hunter2 password=kedua", "password"),
        "catatan é password=[disaring] password=[disaring]"
    );
    assert_eq!(
        saring_label_token("tidak ada label di sini", "password"),
        "tidak ada label di sini"
    );
    assert_eq!(saring_label_token("password=abc", ""), "password=abc");
    assert_eq!(saring_label_token("", "password"), "");
}

#[test]
fn saring_alasan_aman_poc_publik() {
    // PoC publik: beberapa rahasia sebaris, awalan palsu di
    // depan, dan label baris palsu sebelum label baris asli.
    let kotor = "account_id_info=publik account_id=AAA111 account_id=BBB222 \
                 password=hunter2x password=kedua99 token=[disaring] token=ASLI123";
    let bersih = saring_alasan_aman(kotor);
    for bocor in ["AAA111", "BBB222", "hunter2x", "kedua99", "ASLI123"] {
        assert!(!bersih.contains(bocor), "{bocor} bocor: {bersih}");
    }
    let bersih = saring_alasan_aman("subjective report subject: rahasia-subjek-1");
    assert!(
        !bersih.contains("rahasia-subjek-1"),
        "label baris asli sesudah awalan palsu bocor: {bersih}"
    );
    let bersih = saring_alasan_aman("isi emailnya bagus isi email: rahasia-isi-2");
    assert!(
        !bersih.contains("rahasia-isi-2"),
        "isi email asli sesudah awalan palsu bocor: {bersih}"
    );
    let bersih = saring_alasan_aman("Authorization: Bearer xyz-token-123");
    assert!(!bersih.contains("xyz-token-123"), "{bersih}");
}

// ----------------------------------------------------------------
// 2 + 3. Halaman HUD sungguhan lewat HTTP
// ----------------------------------------------------------------

struct NullLauncher;

impl Launcher for NullLauncher {
    fn launch_app(&self, _path: &Path, _args: &[String]) -> Result<(), String> {
        Ok(())
    }
    fn open_url(&self, _url: &str) -> Result<(), String> {
        Ok(())
    }
}

fn halaman_hud() -> String {
    let dir = std::env::temp_dir().join(format!(
        "semar-audit-dobel-{}-{}",
        std::process::id(),
        semar::sha256::random_hex(4)
    ));
    std::fs::create_dir_all(&dir).unwrap();
    let engine = Engine::new(
        Sandbox::open(&dir).unwrap(),
        BTreeMap::new(),
        Box::new(NullLauncher),
    )
    .unwrap();
    let server = Server::bind(Arc::new(engine)).unwrap();
    let port = server.port();
    std::thread::spawn(move || server.serve_forever());
    let mut stream = TcpStream::connect(("127.0.0.1", port)).unwrap();
    stream
        .write_all(
            format!("GET / HTTP/1.1\r\nHost: 127.0.0.1:{port}\r\nConnection: close\r\n\r\n")
                .as_bytes(),
        )
        .unwrap();
    let mut response = String::new();
    stream.read_to_string(&mut response).unwrap();
    let _ = std::fs::remove_dir_all(&dir);
    assert!(response.contains("200"), "HUD wajib 200");
    let body = response
        .split_once("\r\n\r\n")
        .map(|(_, body)| body.to_string())
        .expect("badan halaman HUD");
    assert!(body.contains("function askCloud"), "halaman HUD utuh");
    body
}

fn irisan<'a>(page: &'a str, mulai: &str, akhir: &str) -> &'a str {
    let start = page.find(mulai).unwrap_or_else(|| panic!("{mulai} ada"));
    let end = page[start..]
        .find(akhir)
        .map(|i| start + i)
        .unwrap_or_else(|| panic!("{akhir} ada sesudah {mulai}"));
    &page[start..end]
}

fn hitung(page: &str, needle: &str) -> usize {
    page.matches(needle).count()
}

#[test]
fn hud_tanpa_permissions_query_dan_kunci_cloud_baru() {
    let page = halaman_hud();
    assert!(
        !page.contains("navigator.permissions.query"),
        "granted izin mikrofon tidak boleh jadi auto-konfirmasi cloud"
    );
    assert!(!page.contains("permissions.query"));
    // Kunci naik versi: lama dihapus dan tidak pernah dibaca
    // atau ditulis lagi; hanya kunci baru yang dibaca.
    assert_eq!(
        hitung(&page, "removeItem('semar.voice.cloud')"),
        1,
        "kunci lama wajib dihapus"
    );
    assert_eq!(hitung(&page, "getItem('semar.voice.cloud')"), 0);
    assert_eq!(hitung(&page, "setItem('semar.voice.cloud'"), 0);
    assert_eq!(
        hitung(&page, "getItem('semar.voice.cloud.v2')"),
        1,
        "hanya kunci baru yang dibaca"
    );
    assert_eq!(
        hitung(&page, "setItem('semar.voice.cloud.v2'"),
        1,
        "hanya satu penulis kunci baru (klik konfirmasi)"
    );
}

#[test]
fn hud_confirm_cloud_hanya_dari_klik() {
    let page = halaman_hud();
    let ask = irisan(
        &page,
        "function askCloud(callback)",
        "mustEl('enroll-clear')",
    );
    // Satu-satunya panggilan confirmCloud ada di dalam handler
    // klik tombol konfirmasi, sesudah penugasan onclick.
    assert_eq!(hitung(&page, "confirmCloud();"), 1);
    let onclick = ask.find("micBtn.onclick = function ()").expect("onclick");
    let call = ask.find("confirmCloud();").expect("panggilan confirmCloud");
    assert!(call > onclick, "confirmCloud hanya dari klik");
    // cloudConfirmed hanya dinyalakan di dalam confirmCloud,
    // dan kunci baru hanya ditulis di sana juga.
    assert_eq!(hitung(&page, "cloudConfirmed = true;"), 1);
    let definisi = irisan(
        ask,
        "var confirmCloud = function ()",
        "micBtn.textContent = 'Izinkan mikrofon sekali';",
    );
    assert!(definisi.contains("cloudConfirmed = true;"));
    assert!(definisi.contains("setItem('semar.voice.cloud.v2', '1')"));
    // Tombol konfirmasi tetap tampil untuk klik Bos.
    assert!(ask.contains("Izinkan mikrofon sekali"));
}

#[test]
fn hud_gerbang_start_listening_sebelum_recognition_start() {
    let page = halaman_hud();
    let start = irisan(
        &page,
        "function startListening(fromWake)",
        "function stopListening()",
    );
    let gate = start
        .find("if (!localMode && !cloudConfirmed)")
        .expect("gerbang cloud di startListening");
    let rec_start = start
        .find("recognition.start();")
        .expect("recognition.start ada");
    assert!(
        gate < rec_start,
        "gerbang wajib sebelum recognition.start()"
    );
    let blok = &start[gate..rec_start];
    assert!(
        blok.contains("askCloud(function () { startListening(fromWake); });"),
        "belum terkonfirmasi wajib ke askCloud: {blok}"
    );
    assert!(blok.contains("return;"), "gerbang wajib menghentikan start");
    // Cek privasi tetap sebelum gerbang cloud.
    let privacy = start
        .find("if (privacyOn && !localMode)")
        .expect("cek privasi");
    assert!(privacy < gate);
}

#[test]
fn hud_always_on_dan_lokal_tetap() {
    let page = halaman_hud();
    for needle in [
        "var micAlways = true;",
        "semar.mic.always",
        "function maybeAutoMic()",
        "function scheduleMicRestart(delay)",
        "Berhenti Dengar",
        "Mulai Dengar",
        // Jalur lokal prepareVoice tidak ikut tergerbang cloud.
        "if (localMode || (cloudConfirmed && !privacyOn))",
        "rec.processLocally = true;",
        "Mode suara lokal aktif",
    ] {
        assert!(page.contains(needle), "HUD wajib memuat {needle}");
    }
}

#[test]
fn hud_terima_status_panel_join_newline_benar() {
    let page = halaman_hud();
    let terima = irisan(
        &page,
        "function terimaStatusPanel(data)",
        "function pollPanel()",
    );
    // Satu backslash di halaman: JS membaca '\n' sebagai newline.
    assert!(
        terima.contains(r"data.notifications.join('\n')"),
        "join newline satu backslash: {terima}"
    );
    assert!(
        !terima.contains(r"join('\\n')"),
        "join literal dobel backslash tidak boleh ada: {terima}"
    );
    assert!(
        !page.contains(r"join('\\n')"),
        "tidak ada join literal dobel backslash di HUD"
    );
}
