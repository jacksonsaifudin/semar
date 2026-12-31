//! Regresi cacat lapangan panel laptop Bos 31 Des 2026.
//! Setiap frasa di sini persis frasa yang gagal di panel:
//! router kata kunci, memori terputus, kontrol tanpa
//! verifikasi, batas planner, pengingat jam dinding,
//! failover model mati, dan default panel.

use std::collections::BTreeSet;

use semar::command::{parse_command, Action};
use semar::desktop::{parse_netsh_wifi_ssid, parse_nmcli_wifi_ssid};
use semar::memory::{parse_memory_command, MemoryAction, MemoryKind};
use semar::otak::Provider;
use semar::otak_lokal::{tafsir, BelajarView};

fn apps() -> BTreeSet<String> {
    [
        "chrome",
        "calculator",
        "explorer",
        "notepad",
        "firefox",
        "edge",
    ]
    .iter()
    .map(|s| s.to_string())
    .collect()
}

fn jawaban(frasa: &str) -> String {
    let t = tafsir(frasa, &apps(), &BelajarView::default())
        .unwrap_or_else(|| panic!("{frasa:?} tidak ditafsir lokal"));
    assert!(
        t.langkah.is_empty(),
        "{frasa:?} jadi langkah {:?}",
        t.langkah
    );
    t.jawaban
        .unwrap_or_else(|| panic!("{frasa:?} tanpa jawaban"))
}

fn langkah(frasa: &str) -> Vec<String> {
    let t = tafsir(frasa, &apps(), &BelajarView::default())
        .unwrap_or_else(|| panic!("{frasa:?} tidak ditafsir lokal"));
    t.langkah
}

#[test]
fn router_tidak_menelan_pertanyaan_pengetahuan() {
    // "tanggal" tidak boleh memicu tanggal hari ini.
    assert!(jawaban("hari kemerdekaan Indonesia tanggal berapa?").contains("17 Agustus"));
    assert!(jawaban("pancasila ada berapa sila?").contains('5'));
    assert!(jawaban("sebutkan sila pertama pancasila").contains("Ketuhanan Yang Maha Esa"));
    // Ibu kota per entitas, bukan cache Jepang.
    assert!(jawaban("ibu kota Thailand apa?").contains("Bangkok"));
    assert!(jawaban("ibu kota Jawa Tengah apa?").contains("Semarang"));
    assert!(jawaban("ibu kota Korea Selatan apa?").contains("Seoul"));
    assert!(jawaban("ibu kota Jepang apa?").contains("Tokyo"));
    assert!(jawaban("mata uang Jepang apa?").contains("yen"));
    assert!(jawaban("apa lawan kata besar?").contains("kecil"));
    assert!(jawaban("presiden pertama Indonesia siapa?").contains("Soekarno"));
}

#[test]
fn hitungan_frasa_lapangan() {
    // Kata "dengan" bukan FPB; "sama dengan berapa" bukan nilai x.
    assert!(jawaban("kalikan 6 dengan 7").contains("42"));
    assert!(jawaban("bagi 84 dengan 2").contains("42"));
    assert!(jawaban("13 tambah 29 sama dengan berapa?").contains("42"));
    // Kata "berapa" tidak merusak operator.
    assert!(jawaban("berapa 7 kali 8").contains("56"));
    assert!(jawaban("berapa 100 dibagi 4").contains("25"));
    assert!(jawaban("berapa 15 persen dari 200").contains("30"));
    // Rata-rata seluruh angka.
    assert!(jawaban("hitung rata-rata 10, 20, 30").contains("20"));
    assert!(jawaban("rata-rata 4, 8, 15 berapa?").contains('9'));
    // Konversi Celsius menjawab, tidak membuat file.
    assert!(jawaban("ubah 30 Celsius ke Fahrenheit").contains("86"));
    assert!(jawaban("ubah 100 Celsius ke Fahrenheit").contains("212"));
    assert!(jawaban("1 tahun berapa bulan?").contains("12 bulan"));
}

#[test]
fn geometri_teori_bilangan_nyata() {
    assert!(jawaban("hitung luas persegi sisi 5").contains("25"));
    assert!(jawaban("hitung keliling persegi panjang panjang 6 lebar 4").contains("20"));
    assert!(jawaban("hitung luas segitiga alas 10 tinggi 6").contains("30"));
    assert!(jawaban("hitung volume kubus sisi 3").contains("27"));
    assert!(jawaban("FPB dari 12 dan 18").contains('6'));
    assert!(jawaban("KPK dari 4 dan 6").contains("12"));
    assert!(jawaban("apakah 17 bilangan prima?").contains("Ya"));
    let bukan = jawaban("apakah 15 bilangan prima?");
    assert!(bukan.contains("Bukan") && bukan.contains('3'), "{bukan}");
    assert!(jawaban("faktorial 5").contains("120"));
    assert!(jawaban("sederhanakan pecahan 6 per 8").contains("3/4"));
}

#[test]
fn tanggal_relatif_nyata() {
    let kemarin = jawaban("kemarin tanggal berapa?");
    let besok = jawaban("besok tanggal berapa?");
    let minggu = jawaban("minggu depan tanggal berapa?");
    assert!(kemarin.starts_with("Kemarin"), "{kemarin}");
    assert!(besok.starts_with("Besok"), "{besok}");
    assert!(minggu.starts_with("Minggu depan"), "{minggu}");
    assert_ne!(kemarin, besok);
}

#[test]
fn perintah_kendali_frasa_lapangan() {
    assert_eq!(langkah("wifi terhubung ke apa?"), ["cek wifi"]);
    assert_eq!(
        langkah("aplikasi apa yang sedang terbuka?"),
        ["daftar jendela"]
    );
    assert_eq!(
        langkah("buka youtube.com"),
        ["buka https://www.youtube.com"]
    );
    assert_eq!(
        langkah("buka Gmail di Chrome"),
        ["buka https://mail.google.com"]
    );
    assert_eq!(
        langkah("cari kucing lucu di YouTube"),
        ["buka https://www.youtube.com/results?search_query=kucing+lucu"]
    );
    assert_eq!(langkah("tab baru"), ["tekan ctrl+t"]);
    assert_eq!(langkah("tutup tab"), ["tutup tab"]);
    assert_eq!(
        langkah("buka chrome://extensions"),
        ["buka halaman ekstensi chrome"]
    );
    assert_eq!(langkah("aktifkan ekstensi chrome"), ["aktifkan ekstensi"]);
    assert_eq!(langkah("volume sekarang berapa?"), ["cek volume"]);
    assert_eq!(langkah("ambil tangkapan layar"), ["screenshot"]);
    // Pengaturan Windows dikenali katalog persis.
    let aksi = parse_command("buka pengaturan windows", &apps()).expect("pengaturan windows");
    assert!(matches!(aksi, Action::OpenSettings { .. }), "{aksi:?}");
    let aksi = parse_command("cek wifi", &apps()).expect("cek wifi");
    assert!(format!("{aksi:?}").contains("WifiStatus"), "{aksi:?}");
}

#[test]
fn pengingat_jam_dinding_dan_durasi() {
    for frasa in [
        "ingatkan saya jam 19.00 untuk buka laptop",
        "ingatkan saya jam 7 malam untuk istirahat",
        "ingatkan saya besok jam 08.00 untuk rapat",
        "ingatkan saya buka laptop jam 19.00",
    ] {
        let aksi = parse_command(frasa, &apps()).unwrap_or_else(|e| panic!("{frasa}: {e}"));
        let teks = format!("{aksi:?}");
        assert!(
            teks.contains("ReminderCreate") && teks.contains("clock: Some"),
            "{frasa}: {teks}"
        );
    }
    // Durasi relatif tetap jalan seperti sebelumnya.
    let aksi = parse_command("ingatkan saya 10 menit lagi untuk minum", &apps())
        .expect("pengingat durasi");
    assert!(format!("{aksi:?}").contains("delay_secs: Some(600)"));
}

#[test]
fn memori_negatif_dan_recall() {
    // Fakta negatif dua kata tersimpan sebagai teks.
    for frasa in [
        "ingat browser terlarang adalah Microsoft Edge",
        "ingat browser yang dilarang adalah Microsoft Edge",
    ] {
        let aksi = parse_memory_command(frasa)
            .unwrap_or_else(|| panic!("{frasa} bukan perintah memori"))
            .unwrap_or_else(|e| panic!("{frasa}: {e}"));
        match aksi {
            MemoryAction::Remember { kind, value, .. } => {
                assert_eq!(kind, MemoryKind::Text, "{frasa}");
                assert_eq!(value, "Microsoft Edge");
            }
            lain => panic!("{frasa}: {lain:?}"),
        }
    }
    // Bentuk larangan eksplisit.
    let aksi = parse_memory_command("ingat jangan pakai Microsoft Edge")
        .expect("perintah memori")
        .expect("larangan tersimpan");
    match aksi {
        MemoryAction::Remember { key, value, .. } => {
            assert!(key.contains("larangan"), "{key}");
            assert_eq!(value, "Microsoft Edge");
        }
        lain => panic!("{lain:?}"),
    }
    // Recall satu kunci, termasuk sufiks "dari memorimu".
    for (frasa, kunci) in [
        ("apa browser utama saya?", "browser utama saya"),
        ("sebutkan browser utama dari memorimu", "browser utama"),
        ("apa kota saya?", "kota saya"),
    ] {
        let aksi = parse_memory_command(frasa)
            .unwrap_or_else(|| panic!("{frasa} bukan recall"))
            .unwrap_or_else(|e| panic!("{frasa}: {e}"));
        match aksi {
            MemoryAction::Recall { key, .. } => assert_eq!(key, kunci, "{frasa}"),
            lain => panic!("{frasa}: {lain:?}"),
        }
    }
}

#[test]
fn aksi_dari_memori_dan_rutinitas() {
    let belajar = BelajarView {
        memori: vec![
            ("browser utama".to_string(), "chrome".to_string()),
            (
                "situs favorit".to_string(),
                "https://www.youtube.com".to_string(),
            ),
            (
                "rutinitas mulai kerja".to_string(),
                "buka Chrome lalu buka YouTube".to_string(),
            ),
        ],
        ..BelajarView::default()
    };
    let t = tafsir("buka browser utama saya", &apps(), &belajar).expect("aksi memori");
    assert_eq!(t.langkah, ["buka chrome"]);
    let t = tafsir("buka situs favorit saya", &apps(), &belajar).expect("aksi memori");
    assert_eq!(t.langkah, ["buka https://www.youtube.com"]);
    let t = tafsir("mulai kerja", &apps(), &belajar).expect("rutinitas");
    assert_eq!(t.langkah, ["buka chrome", "buka https://www.youtube.com"]);
}

#[test]
fn konteks_memori_planner_memuat_larangan() {
    let entri = vec![
        semar::memory::MemoryEntry {
            layer: semar::memory::MemoryLayer::Fact,
            kind: MemoryKind::Text,
            key: "browser utama".to_string(),
            value: "Chrome".to_string(),
            created_unix: 0,
            updated_unix: 0,
            expires_unix: None,
            revision: 1,
        },
        semar::memory::MemoryEntry {
            layer: semar::memory::MemoryLayer::Fact,
            kind: MemoryKind::Text,
            key: "larangan microsoft edge".to_string(),
            value: "Microsoft Edge".to_string(),
            created_unix: 0,
            updated_unix: 0,
            expires_unix: None,
            revision: 1,
        },
    ];
    let konteks = semar::otak::konteks_memori_untuk_prompt(&entri, "buka browser utama saya")
        .expect("konteks memori");
    assert!(konteks.contains("browser utama = Chrome"), "{konteks}");
    assert!(konteks.contains("LARANGAN"), "{konteks}");
    assert!(konteks.contains("Microsoft Edge"), "{konteks}");
}

#[test]
fn batas_planner_dan_failover() {
    assert_eq!(semar::engine::LOOP_MAX_STEPS, 8);
    const { assert!(semar::engine::LOOP_MAX_RISKY >= 8) }
    // Model mati 404 tidak pernah jadi kandidat failover.
    let kandidat = Provider::Gemini.kandidat_model("gemini-2.5-flash");
    assert!(kandidat.iter().all(|m| !m.contains("2.5")), "{kandidat:?}");
    assert_eq!(kandidat[0], "gemini-3.5-flash-lite");
    let kandidat = Provider::Gemini.kandidat_model("gemini-3.5-flash-lite");
    assert_eq!(kandidat, ["gemini-3.5-flash-lite"]);
}

#[test]
fn parser_wifi_backend() {
    let netsh = "    Name                   : Wi-Fi\n    State                  : connected\n    SSID                   : RumahBos\n    BSSID                  : aa:bb:cc:dd:ee:ff\n";
    assert_eq!(
        parse_netsh_wifi_ssid(netsh),
        Some(Some("RumahBos".to_string()))
    );
    let putus = "    Name                   : Wi-Fi\n    State                  : disconnected\n";
    assert_eq!(parse_netsh_wifi_ssid(putus), Some(None));
    assert_eq!(parse_netsh_wifi_ssid("sampah"), None);
    assert_eq!(
        parse_nmcli_wifi_ssid("no:Tetangga\nyes:RumahBos\n"),
        Some("RumahBos".to_string())
    );
    assert_eq!(parse_nmcli_wifi_ssid("no:Tetangga\n"), None);
}

#[test]
fn jembatan_chrome_dan_koreksi_aturan() {
    // JS YouTube/Gmail terbentuk dengan bukti url/judul.
    let yt = semar::cdp::js_youtube("pause").unwrap();
    assert!(yt.contains("v.pause()") && yt.contains("location.href"));
    assert!(semar::cdp::js_youtube("loncat").is_none());
    let gmail = semar::cdp::js_gmail_kirim("a@b.id", "Halo \"Bos\"", "isi");
    assert!(gmail.contains("compose Gmail belum terbuka"));
    assert!(gmail.contains("Halo"));
    // Tab URL tidak sah ditolak sebelum jaringan.
    assert!(semar::cdp::buka_tab_chrome("file:///etc/passwd").is_err());
    assert!(semar::cdp::pindah_tab_chrome("../x").is_err());
    // Koreksi Bos jadi aturan/larangan tersimpan.
    match parse_memory_command("mulai sekarang jangan pakai Microsoft Edge") {
        Some(Ok(MemoryAction::Remember { key, value, .. })) => {
            assert_eq!(key, "larangan microsoft edge");
            assert_eq!(value, "Microsoft Edge");
        }
        other => panic!("koreksi larangan: {other:?}"),
    }
    match parse_memory_command("koreksi: buka Chrome dulu sebelum Gmail") {
        Some(Ok(MemoryAction::Remember { key, value, .. })) => {
            assert!(key.starts_with("aturan "), "{key}");
            assert!(value.contains("Chrome"));
        }
        other => panic!("koreksi aturan: {other:?}"),
    }
    // Ekstensi pendamping ada dan hanya loopback+token.
    let manifest = std::fs::read_to_string("ekstensi-chrome/manifest.json").unwrap();
    assert!(manifest.contains("\"manifest_version\": 3"));
    assert!(manifest.contains("http://127.0.0.1/*"));
    assert!(!manifest.contains("<all_urls>"));
    let bg = std::fs::read_to_string("ekstensi-chrome/background.js").unwrap();
    assert!(bg.contains("X-Semar-Token") && bg.contains("chrome.management"));
}
