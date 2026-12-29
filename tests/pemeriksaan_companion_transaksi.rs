//! Regresi koreksi v0.9.4 (temuan 3, 4, 6, 7):
//! companion anti-CSRF + framing ketat, host metadata
//! kanonik, layout MSG Win32, dan kebalikan rename
//! checkpoint ter-resolve penuh tanpa fallback nama berkas.

use std::io::{Read, Write};
use std::net::{Shutdown, SocketAddr, TcpStream};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::Arc;
use std::time::Duration;

use semar::catalog::DailyAction;
use semar::command::Action;
use semar::kapabilitas::{
    cek_domain, cek_url, domain_manifest_sah, host_metadata, mulai_companion, JenisKapabilitas,
    ManifestKapabilitas, PERINGATAN_COMPANION_HTTP,
};
use semar::transaksi::{
    rencana_pulih, BerkasSnapshot, Checkpoint, LangkahPulih, SnapshotRingan, StatusPasca,
    TumpukanTransaksi,
};

// ---------------------------------------------------------------------
// Temuan 3: companion CSRF + framing
// ---------------------------------------------------------------------

fn kirim_mentah(alamat: SocketAddr, permintaan: &str, tutup_tulis: bool) -> String {
    let mut stream =
        TcpStream::connect_timeout(&alamat, Duration::from_secs(3)).expect("sambung companion");
    stream
        .set_read_timeout(Some(Duration::from_secs(3)))
        .unwrap();
    stream.write_all(permintaan.as_bytes()).unwrap();
    if tutup_tulis {
        stream.shutdown(Shutdown::Write).unwrap();
    }
    let mut respons = String::new();
    let _ = stream.read_to_string(&mut respons);
    respons
}

fn post(alamat: SocketAddr, path: &str, header_tambahan: &str, badan: &str) -> String {
    kirim_mentah(
        alamat,
        &format!(
            "POST {path} HTTP/1.1\r\nhost: {alamat}\r\ncontent-type: application/json\r\n{header_tambahan}content-length: {}\r\nconnection: close\r\n\r\n{badan}",
            badan.len()
        ),
        false,
    )
}

#[test]
fn companion_tolak_csrf_dan_framing_ambigu() {
    let dijalankan = Arc::new(AtomicUsize::new(0));
    let penghitung = Arc::clone(&dijalankan);
    let perintah: Arc<dyn Fn(String) -> String + Send + Sync> = Arc::new(move |teks: String| {
        penghitung.fetch_add(1, Ordering::SeqCst);
        format!("dijalankan: {teks}")
    });
    let (handle, token_pairing) =
        mulai_companion("127.0.0.1:0".parse().unwrap(), perintah, Arc::new(|| false))
            .expect("companion mulai");
    let alamat = handle.alamat;

    // Pairing sah dengan parameter charset pada Content-Type.
    let badan = format!("{{\"token\":\"{token_pairing}\"}}");
    let respons = kirim_mentah(
        alamat,
        &format!(
            "POST /pair HTTP/1.1\r\nhost: {alamat}\r\ncontent-type: application/json; charset=utf-8\r\ncontent-length: {}\r\nconnection: close\r\n\r\n{badan}",
            badan.len()
        ),
        false,
    );
    assert!(respons.contains("200"), "{respons}");
    let sesi =
        semar::server::json_string_field(respons.split("\r\n\r\n").nth(1).unwrap_or(""), "sesi")
            .expect("token sesi");
    let header_sesi = format!("x-semar-sesi: {sesi}\r\n");
    let badan_perintah = "{\"perintah\":\"status\"}";

    // Origin apa pun ditolak, walau sesi sah: CSRF peramban.
    for origin in [
        "origin: http://jahat.example\r\n",
        "origin: http://127.0.0.1\r\n",
        "Origin: null\r\n",
    ] {
        let respons = post(
            alamat,
            "/perintah",
            &format!("{header_sesi}{origin}"),
            badan_perintah,
        );
        assert!(respons.contains("403"), "{origin} -> {respons}");
    }
    // Sec-Fetch-Site cross-site ditolak; same-origin tanpa
    // Origin tetap jalan (klien companion bukan peramban).
    let respons = post(
        alamat,
        "/perintah",
        &format!("{header_sesi}sec-fetch-site: cross-site\r\n"),
        badan_perintah,
    );
    assert!(respons.contains("403"), "{respons}");
    assert_eq!(dijalankan.load(Ordering::SeqCst), 0);
    let respons = post(
        alamat,
        "/perintah",
        &format!("{header_sesi}sec-fetch-site: same-origin\r\n"),
        badan_perintah,
    );
    assert!(respons.contains("200"), "{respons}");
    assert_eq!(dijalankan.load(Ordering::SeqCst), 1);

    // POST tanpa Content-Type JSON ditolak 415 (formulir
    // sederhana peramban tidak bisa mengirim JSON).
    for ct in [
        "",
        "content-type: text/plain\r\n",
        "content-type: application/x-www-form-urlencoded\r\n",
    ] {
        let respons = kirim_mentah(
            alamat,
            &format!(
                "POST /perintah HTTP/1.1\r\nhost: {alamat}\r\n{ct}{header_sesi}content-length: {}\r\nconnection: close\r\n\r\n{badan_perintah}",
                badan_perintah.len()
            ),
            false,
        );
        assert!(respons.contains("415"), "{ct:?} -> {respons}");
    }

    // Transfer-Encoding apa pun ditolak 400.
    for te in [
        "transfer-encoding: chunked\r\n",
        "transfer-encoding: identity\r\n",
    ] {
        let respons = post(
            alamat,
            "/perintah",
            &format!("{header_sesi}{te}"),
            badan_perintah,
        );
        assert!(respons.contains("400"), "{te} -> {respons}");
    }
    // Content-Length ganda (sama maupun beda) dan bukan
    // angka murni ditolak 400.
    let n = badan_perintah.len();
    for cl in [
        format!("content-length: {n}\r\ncontent-length: {n}\r\n"),
        format!("content-length: {n}\r\ncontent-length: {}\r\n", n + 5),
        "content-length: 5, 5\r\n".to_string(),
        "content-length: +5\r\n".to_string(),
    ] {
        let respons = kirim_mentah(
            alamat,
            &format!(
                "POST /perintah HTTP/1.1\r\nhost: {alamat}\r\ncontent-type: application/json\r\n{header_sesi}{cl}connection: close\r\n\r\n{badan_perintah}"
            ),
            false,
        );
        assert!(respons.contains("400"), "{cl:?} -> {respons}");
    }

    // Body terpotong: Content-Length lebih besar dari yang
    // dikirim lalu koneksi ditutup -> 400, tidak diproses.
    let respons = kirim_mentah(
        alamat,
        &format!(
            "POST /perintah HTTP/1.1\r\nhost: {alamat}\r\ncontent-type: application/json\r\n{header_sesi}content-length: 200\r\nconnection: close\r\n\r\n{badan_perintah}"
        ),
        true,
    );
    assert!(respons.contains("400"), "{respons}");
    assert!(respons.contains("terpotong"), "{respons}");

    // Byte berlebih sesudah body ditolak 400.
    let respons = kirim_mentah(
        alamat,
        &format!(
            "POST /perintah HTTP/1.1\r\nhost: {alamat}\r\ncontent-type: application/json\r\n{header_sesi}content-length: {n}\r\nconnection: close\r\n\r\n{badan_perintah}X"
        ),
        false,
    );
    assert!(respons.contains("400"), "{respons}");

    // GET ber-Origin tetap 403; GET polos 405.
    let respons = kirim_mentah(
        alamat,
        &format!("GET /status HTTP/1.1\r\nhost: {alamat}\r\norigin: http://jahat.example\r\nconnection: close\r\n\r\n"),
        false,
    );
    assert!(respons.contains("403"), "{respons}");
    let respons = kirim_mentah(
        alamat,
        &format!("GET /status HTTP/1.1\r\nhost: {alamat}\r\nconnection: close\r\n\r\n"),
        false,
    );
    assert!(respons.contains("405"), "{respons}");

    // Hanya perintah sah satu-satunya yang pernah jalan.
    assert_eq!(dijalankan.load(Ordering::SeqCst), 1);
    handle.berhenti();
}

#[test]
fn peringatan_companion_http_teks_terang() {
    for wajib in ["HTTP", "teks terang", "loopback", "Tailscale", "SSH"] {
        assert!(
            PERINGATAN_COMPANION_HTTP.contains(wajib),
            "peringatan wajib menyebut {wajib}: {PERINGATAN_COMPANION_HTTP}"
        );
    }
}

// ---------------------------------------------------------------------
// Temuan 4: host metadata kanonik
// ---------------------------------------------------------------------

#[test]
fn host_metadata_semua_bentuk_kanonik() {
    for host in [
        "169.254.169.254",
        "169.254.170.2",
        "169.254.0.1",
        "169.254.255.255",
        "[169.254.169.254]",
        "::ffff:169.254.169.254",
        "[::ffff:169.254.169.254]",
        "[::ffff:a9fe:a9fe]",
        "fe80::1",
        "fe90::1",
        "fea0::1",
        "febf::ffff",
        "[fe80::1]",
        "fe80::1%eth0",
        "fd00:ec2::254",
        "FD00:EC2:0:0:0:0:0:254",
        "[fd00:ec2:0000:0000:0000:0000:0000:0254]",
        "0.0.0.0",
        "0.1.2.3",
        "0.255.255.255",
        "::ffff:0.0.0.1",
        "::",
        "[::]",
        "metadata.google.internal",
        "metadata.google.internal.",
        "169.254.43518",
        "2852039166",
    ] {
        assert!(host_metadata(host), "{host} wajib metadata");
        assert!(!domain_manifest_sah(host), "{host} tidak sah di manifest");
    }
    for host in [
        "169.253.1.1",
        "8.8.8.8",
        "127.0.0.1",
        "::1",
        "[::1]",
        "fd00:ec2::255",
        "fd00::1",
        "fec0::1",
        "1.0.0.1",
        "contoh.com",
    ] {
        assert!(!host_metadata(host), "{host} bukan metadata");
    }
    // Bentuk mirip IP bukan domain sah walau bukan metadata.
    for host in ["2130706433", "0xa9fea9fe", "0177.0.0.1", "127.1"] {
        assert!(!domain_manifest_sah(host), "{host} tidak sah di manifest");
    }
    assert!(domain_manifest_sah("[::1]"));
    assert!(domain_manifest_sah("::ffff:8.8.8.8"));
    assert!(domain_manifest_sah("contoh.com"));
}

#[test]
fn cek_domain_dan_url_metadata_terpetakan_ditolak() {
    let mut manifest = ManifestKapabilitas::tanpa_apa_apa("uji", JenisKapabilitas::Mcp);
    manifest.jaringan = true;
    manifest.domain = vec![
        "8.8.8.8".to_string(),
        "[::1]".to_string(),
        "fe80::1".to_string(),
        "169.254.169.254".to_string(),
    ];
    // Kecocokan kanonik: mapped/kurung siku setara pola.
    assert!(cek_domain(&manifest, "::ffff:8.8.8.8").boleh());
    assert!(cek_domain(&manifest, "[::ffff:808:808]").boleh());
    assert!(cek_domain(&manifest, "::1").boleh());
    // Metadata tetap ditolak walau tertulis di manifest.
    assert!(!cek_domain(&manifest, "fe80::1").boleh());
    assert!(!cek_domain(&manifest, "[::ffff:169.254.169.254]").boleh());
    assert!(!cek_url(&manifest, "https://[::ffff:169.254.169.254]/").boleh());
    assert!(!cek_url(&manifest, "https://169.254.43518/").boleh());
    assert!(!cek_url(&manifest, "https://[fd00:ec2:0:0:0:0:0:254]/").boleh());
    assert!(!cek_url(&manifest, "https://0.0.0.1/").boleh());
}

// ---------------------------------------------------------------------
// Temuan 6: layout MSG Win32
// ---------------------------------------------------------------------

#[test]
fn msg_win32_tanpa_pad_manual_dan_ukuran_benar() {
    // Cermin layout MSG: 64-bit 48 byte, 32-bit 32 byte
    // (4+4+4+4+4+8+4; bukan 28).
    #[repr(C)]
    struct Msg64 {
        hwnd: *mut std::ffi::c_void,
        message: u32,
        w_param: usize,
        l_param: isize,
        time: u32,
        pt_x: i32,
        pt_y: i32,
        _private: u32,
    }
    #[repr(C)]
    struct Msg32 {
        hwnd: u32,
        message: u32,
        w_param: u32,
        l_param: i32,
        time: u32,
        pt_x: i32,
        pt_y: i32,
        _private: u32,
    }
    if cfg!(target_pointer_width = "64") {
        assert_eq!(std::mem::size_of::<Msg64>(), 48);
        assert_eq!(std::mem::offset_of!(Msg64, w_param), 16);
        assert_eq!(std::mem::offset_of!(Msg64, _private), 44);
    }
    assert_eq!(std::mem::size_of::<Msg32>(), 32);
    assert_eq!(std::mem::offset_of!(Msg32, w_param), 8);
    assert_eq!(std::mem::offset_of!(Msg32, _private), 28);

    // Sumber daemon: struct Msg tanpa _pad manual, dengan
    // assert ukuran per arsitektur (modulnya cfg(windows),
    // jadi di Linux dijaga lewat teks sumber; di Windows
    // assert-nya sendiri yang menjaga saat kompilasi).
    let sumber =
        std::fs::read_to_string(PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("src/daemon.rs"))
            .expect("baca daemon.rs");
    let mulai = sumber.find("struct Msg {").expect("struct Msg ada");
    let blok = &sumber[mulai..sumber[mulai..].find("\n    }").unwrap() + mulai];
    assert!(
        !blok.contains("_pad"),
        "Msg tidak boleh _pad manual:\n{blok}"
    );
    assert!(
        sumber.contains("size_of::<Msg>() == 48"),
        "assert 64-bit 48"
    );
    assert!(
        sumber.contains("size_of::<Msg>() == 32"),
        "assert 32-bit 32"
    );
}

// ---------------------------------------------------------------------
// Temuan 7: kebalikan rename ter-resolve penuh
// ---------------------------------------------------------------------

fn berkas(path: PathBuf, isi: Option<&[u8]>) -> BerkasSnapshot {
    BerkasSnapshot {
        path,
        ada: isi.is_some(),
        ukuran: isi.map_or(0, |i| i.len() as u64),
        hash: isi.map(semar::sha256::sha256_hex),
        isi: isi.map(<[u8]>::to_vec),
        terpotong: false,
    }
}

fn akar_uji(nama: &str) -> PathBuf {
    let dir =
        std::env::temp_dir().join(format!("semar-uji-transaksi-{}-{nama}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(dir.join("sub")).unwrap();
    std::fs::create_dir_all(dir.join("lain")).unwrap();
    dir.canonicalize().unwrap()
}

fn checkpoint_rename(akar: &Path, kebalikan: Action) -> Checkpoint {
    let lama_sub = akar.join("sub").join("lama.txt");
    let baru_sub = akar.join("sub").join("baru.txt");
    let lama_lain = akar.join("lain").join("lama.txt");
    Checkpoint {
        id: 0,
        label: "rename_file".to_string(),
        at_ms: 1_000,
        epoch: 0,
        aksi: vec![Action::Daily(DailyAction::RenameFile {
            from: PathBuf::from("sub/lama.txt"),
            to: PathBuf::from("sub/baru.txt"),
            bound: None,
        })],
        sebelum: SnapshotRingan {
            berkas: vec![
                berkas(lama_sub.clone(), Some(b"isi A")),
                berkas(baru_sub.clone(), None),
                berkas(lama_lain.clone(), Some(b"isi B")),
            ],
            ..Default::default()
        },
        sesudah: SnapshotRingan {
            berkas: vec![
                berkas(lama_sub, None),
                berkas(baru_sub, Some(b"isi A")),
                berkas(lama_lain, Some(b"isi B")),
            ],
            ..Default::default()
        }
        .tanpa_isi(),
        syarat: Vec::new(),
        vonis: StatusPasca::Terverifikasi,
        kebalikan: vec![kebalikan],
        grup: None,
        kebalikan_label: None,
        kompensasi_selesai: false,
        label_langkah: None,
    }
}

#[test]
fn kebalikan_rename_disimpan_ter_resolve_dan_senama_lain_tidak_dilewati() {
    let akar = akar_uji("resolve");
    let checkpoint = checkpoint_rename(
        &akar,
        Action::Daily(DailyAction::RenameFile {
            from: PathBuf::from("sub/baru.txt"),
            to: PathBuf::from("sub/lama.txt"),
            bound: None,
        }),
    );
    let mut tumpukan = TumpukanTransaksi::new();
    tumpukan.dorong(checkpoint, 1_000);
    let tersimpan = tumpukan.intip(1_000, 0).expect("checkpoint tersimpan");

    // Tersimpan sebagai path penuh ter-resolve terhadap akar
    // kanonik, bukan relatif/nama berkas.
    match &tersimpan.kebalikan[0] {
        Action::Daily(DailyAction::RenameFile { from, to, .. }) => {
            assert_eq!(from, &akar.join("sub").join("baru.txt"));
            assert_eq!(to, &akar.join("sub").join("lama.txt"));
        }
        lain => panic!("kebalikan bukan rename: {lain:?}"),
    }

    // Keadaan sekarang: rename sudah jalan, berkas senama di
    // folder lain berubah sesudah transaksi.
    let sekarang = SnapshotRingan {
        berkas: vec![
            berkas(akar.join("sub").join("lama.txt"), None),
            berkas(akar.join("sub").join("baru.txt"), Some(b"isi A")),
            berkas(akar.join("lain").join("lama.txt"), Some(b"isi B diubah")),
        ],
        ..Default::default()
    };
    let rencana = rencana_pulih(tersimpan, &sekarang);

    // Berkas senama di folder lain tetap dipulihkan dari
    // snapshot (tidak dilewati gara-gara nama berkas sama).
    assert!(
        rencana.contains(&LangkahPulih::TulisUlang {
            path: akar.join("lain").join("lama.txt"),
            isi: b"isi B".to_vec(),
        }),
        "{rencana:?}"
    );
    // Target rename sendiri tidak dobel dipulihkan snapshot.
    assert!(
        !rencana.iter().any(|l| matches!(
            l,
            LangkahPulih::TulisUlang { path, .. } | LangkahPulih::HapusBaru { path }
                if path.starts_with(akar.join("sub"))
        )),
        "{rencana:?}"
    );
    // Langkah kebalikan dikeluarkan relatif terhadap akar
    // (kontrak eksekutor sandbox), perbandingan tetap penuh.
    assert!(
        rencana.contains(&LangkahPulih::Kebalikan {
            aksi: Action::Daily(DailyAction::RenameFile {
                from: PathBuf::from("sub/baru.txt"),
                to: PathBuf::from("sub/lama.txt"),
                bound: None,
            }),
        }),
        "{rencana:?}"
    );
    let _ = std::fs::remove_dir_all(&akar);
}

#[test]
fn kebalikan_rename_nama_berkas_saja_tidak_mencocokkan_folder_lain() {
    let akar = akar_uji("nama-saja");
    // Kebalikan warisan yang hanya nama berkas: tidak boleh
    // dianggap menunjuk sub/lama.txt + sub/baru.txt.
    let checkpoint = checkpoint_rename(
        &akar,
        Action::Daily(DailyAction::RenameFile {
            from: PathBuf::from("baru.txt"),
            to: PathBuf::from("lama.txt"),
            bound: None,
        }),
    );
    let sekarang = SnapshotRingan {
        berkas: vec![
            berkas(akar.join("sub").join("lama.txt"), None),
            berkas(akar.join("sub").join("baru.txt"), Some(b"isi A")),
            berkas(akar.join("lain").join("lama.txt"), Some(b"isi B")),
        ],
        ..Default::default()
    };
    let rencana = rencana_pulih(&checkpoint, &sekarang);
    // Snapshot target rename tetap dipulihkan (tidak dilewati
    // oleh kecocokan nama berkas)...
    assert!(
        rencana.contains(&LangkahPulih::TulisUlang {
            path: akar.join("sub").join("lama.txt"),
            isi: b"isi A".to_vec(),
        }),
        "{rencana:?}"
    );
    assert!(
        rencana.contains(&LangkahPulih::HapusBaru {
            path: akar.join("sub").join("baru.txt"),
        }),
        "{rencana:?}"
    );
    // ...dan kebalikan tak ter-resolve tidak dijalankan
    // (bisa me-rename berkas senama di folder lain).
    assert!(
        !rencana
            .iter()
            .any(|l| matches!(l, LangkahPulih::Kebalikan { .. })),
        "{rencana:?}"
    );
    assert!(
        rencana
            .iter()
            .any(|l| matches!(l, LangkahPulih::TidakBisa { .. })),
        "{rencana:?}"
    );
    let _ = std::fs::remove_dir_all(&akar);
}
