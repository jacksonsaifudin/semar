//! Regresi audit keamanan: nilai berkutip label sensitif, cermin
//! gelombang saat lupakan/hapus menyeluruh, rantai HUD/grounding,
//! dan otoritas URL agen. Tiap tes adalah PoC yang gagal sebelum
//! perbaikan lalu menjadi penjaga.

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

use semar::cropzoom::{Region, Size};
use semar::engine::{Engine, SystemLauncher};
use semar::ground_router::{Candidate, CandidateRect, GroundRoute};
use semar::mcp::AgentCard;
use semar::receipt::sanitize_text;
use semar::sandbox::Sandbox;
use semar::wave::WaveState;

fn temp_dir(label: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!(
        "semar-gemini-{label}-{}-{}",
        std::process::id(),
        semar::sha256::random_hex(4)
    ));
    std::fs::create_dir_all(&dir).unwrap();
    dir
}

fn engine_in(dir: &Path) -> Engine {
    let sandbox = Sandbox::open(&dir.join("sandbox")).unwrap();
    Engine::new(sandbox, BTreeMap::new(), Box::new(SystemLauncher)).unwrap()
}

// ---------- Temuan 2: nilai berkutip label sensitif ----------

#[test]
fn receipt_nilai_berkutip_label_sensitif_diredaksi_utuh() {
    // Bentuk inti temuan + varian kutip/separator/label/escape/
    // multiline/tab-CRLF. Kata nilai unik tidak boleh muncul sama
    // sekali; placeholder tetap, tanpa membocorkan panjang nilai.
    let cases: &[(&str, &[&str])] = &[
        (
            "password=\"my secret pass\" selesai",
            &["my secret", "secret pass"],
        ),
        (
            "password='kata sandi rahasia' selesai",
            &["kata", "sandi rahasia"],
        ),
        ("token: \"abc def ghi\" selesai", &["abc", "def", "ghi"]),
        ("token = 'abc def ghi' selesai", &["abc", "def", "ghi"]),
        ("api_key=`kunci rahasia sekali` selesai", &["kunci rahasia"]),
        (
            "\"password\": \"nilai rahasia json\" selesai",
            &["nilai", "rahasia json"],
        ),
        (
            "password=\"baris satu\nbaris dua\" selesai",
            &["baris satu", "baris dua"],
        ),
        (
            "password =\t\"tab dan\r\ncrlf rahasia\" selesai",
            &["tab dan", "crlf"],
        ),
        (
            "password=\"ada \\\"kutip\\\" di dalam\" selesai",
            &["kutip", "di dalam"],
        ),
        (
            "password='ada \\'kutip\\' di dalam' selesai",
            &["kutip", "di dalam"],
        ),
        (
            "secret=\u{201c}kutip lengkung rahasia\u{201d} selesai",
            &["lengkung"],
        ),
        (
            "kunci: \u{2018}kutip tunggal lengkung\u{2019} selesai",
            &["lengkung"],
        ),
        (
            "authorization: \"Bearer abc def\" selesai",
            &["Bearer abc", "def"],
        ),
        (
            "cookie=\"sesi=abc; tema=gelap\" selesai",
            &["sesi=abc", "tema"],
        ),
        (
            "password=\"tidak tertutup rahasia selamanya",
            &["tidak tertutup", "selamanya"],
        ),
        (
            "user_password=\"nilai milik pengguna\" selesai",
            &["milik pengguna"],
        ),
        (
            "x-api-key: \"kunci header rahasia\" selesai",
            &["header rahasia"],
        ),
        (
            "password \"tanpa separator rahasia\" selesai",
            &["tanpa separator"],
        ),
        (
            "api key = \"dua kata label rahasia\" selesai",
            &["dua kata label"],
        ),
        ("PASSWORD=\"alpha beta\" x", &["alpha beta"]),
        ("PassWord: 'alpha beta' x", &["alpha beta"]),
        ("password:=\"alpha beta\" x", &["alpha beta"]),
        ("password=>\"alpha beta\" x", &["alpha beta"]),
        ("'password'='alpha beta' x", &["alpha beta"]),
        ("sandi saya \"alpha beta\" x", &["alpha beta"]),
        ("password adalah \"alpha beta\" x", &["alpha beta"]),
        ("authorization Bearer \"alpha beta\" x", &["alpha beta"]),
        ("passwordku=\"alpha beta\" x", &["alpha beta"]),
        ("secret-key=\"alpha beta\" x", &["alpha beta"]),
        ("kata sandi: 'alpha beta' x", &["alpha beta"]),
        ("password='don't tell anyone' x", &["tell anyone"]),
        ("otp: \"123 456\" x", &["123 456"]),
    ];
    for (input, leaked) in cases {
        let out = sanitize_text(input);
        for word in *leaked {
            assert!(
                !out.contains(word),
                "bocor {word:?} dari {input:?} -> {out:?}"
            );
        }
        assert!(out.contains("[rahasia]"), "tanpa placeholder: {out:?}");
    }
    // Placeholder tidak membocorkan panjang: nilai pendek dan
    // panjang menghasilkan placeholder yang sama persis.
    let short = sanitize_text("password=\"ab cd\"");
    let long = sanitize_text("password=\"abcdefghijklmnopqrstuvwxyz0123456789 panjang sekali\"");
    assert_eq!(short, long, "panjang nilai bocor: {short:?} vs {long:?}");
    // Kutipan biasa tanpa label sensitif tetap terbaca.
    let plain = sanitize_text("klik \"Simpan Dokumen\" sekarang");
    assert!(plain.contains("Simpan Dokumen"), "{plain:?}");
    // Label sensitif tanpa kutip tetap seperti sebelumnya.
    let bare = sanitize_text("password hunter2 selesai");
    assert!(!bare.contains("hunter2"), "{bare:?}");
}

// ---------- Temuan 3: cermin gelombang ikut dilupakan ----------

#[test]
fn lupakan_dan_hapus_semua_membersihkan_cermin_gelombang() {
    let dir = temp_dir("forget");
    let engine = engine_in(&dir);
    let remember = engine.handle_command("ingat alamat kantor adalah Semarang");
    assert!(!remember.failed, "{}", remember.message);
    // Koreksi nilai menumbuhkan cermin learn juga.
    let update = engine.handle_command("ubah memori alamat kantor menjadi Jakarta");
    assert!(!update.failed, "{}", update.message);
    let summary = engine.wave_panel_summary();
    assert!(summary.contains("semantik 1 entri"), "{summary}");

    let forget = engine.handle_command("lupakan alamat kantor");
    assert!(!forget.failed, "{}", forget.message);
    // Recall persis hilang DAN saran kunci mirip tidak memunculkan
    // kunci yang sudah dilupakan.
    let recall = engine.handle_command("apa yang kamu ingat tentang alamat kantor");
    assert!(
        !recall.message.contains("Jakarta"),
        "nilai lama masih terbaca: {}",
        recall.message
    );
    assert!(
        !recall.message.contains("Kunci mirip"),
        "saran similar masih memunculkan cermin: {}",
        recall.message
    );
    let summary = engine.wave_panel_summary();
    assert!(summary.contains("semantik 0 entri"), "{summary}");
    assert!(summary.contains("belajar 0 aturan/0 episode"), "{summary}");
    // Idempoten: lupakan lagi tidak panik dan tidak menghidupkan.
    let again = engine.handle_command("lupakan alamat kantor");
    let _ = again;
    assert!(engine.wave_panel_summary().contains("semantik 0 entri"));

    // Hapus menyeluruh membersihkan semua cermin + indeks saran.
    engine.handle_command("ingat warna favorit adalah biru");
    engine.handle_command("ingat nama kucing adalah Mochi");
    engine.handle_command("ubah memori nama kucing menjadi Piko");
    assert!(engine.wave_panel_summary().contains("semantik 2 entri"));
    let wipe = engine.handle_command("hapus semua memori");
    assert!(!wipe.failed, "{}", wipe.message);
    let summary = engine.wave_panel_summary();
    assert!(summary.contains("semantik 0 entri"), "{summary}");
    assert!(summary.contains("belajar 0 aturan/0 episode"), "{summary}");
    let recall = engine.handle_command("apa yang kamu ingat tentang nama kucing");
    assert!(
        !recall.message.contains("Kunci mirip") && !recall.message.contains("Piko"),
        "cermin sesudah wipe: {}",
        recall.message
    );
    // Sesudah wipe, ingat lagi kunci yang sama tetap jalan.
    engine.handle_command("ingat nama kucing adalah Mochi");
    let recall = engine.handle_command("apa yang kamu ingat tentang nama kucing");
    assert!(recall.message.contains("Mochi"), "{}", recall.message);
    engine.handle_command("hapus semua memori");
    // Wipe kedua idempoten.
    let wipe2 = engine.handle_command("hapus semua memori");
    assert!(!wipe2.failed, "{}", wipe2.message);
    std::fs::remove_dir_all(&dir).ok();
}

#[test]
fn wave_forget_dan_wipe_idempoten_tanpa_menyentuh_kunci_lain() {
    let mut wave = WaveState::new();
    wave.mirror_memory("alamat kantor", "Semarang", 100);
    wave.record_memory_correction("alamat kantor", "Semarang", "Jakarta", 200);
    wave.mirror_memory("warna favorit", "biru", 100);
    assert_eq!(
        wave.similar_memory_keys("alamat kantor pusat", 300).len(),
        1
    );
    let (semantic, learn) = wave.forget_memory("Alamat Kantor");
    assert_eq!((semantic, learn), (1, 2), "cermin yang dicabut");
    assert!(wave
        .similar_memory_keys("alamat kantor pusat", 300)
        .is_empty());
    // Kunci lain utuh; forget ulang nol, bukan panik.
    assert_eq!(wave.similar_memory_keys("warna favoritku", 300).len(), 1);
    assert_eq!(wave.forget_memory("alamat kantor"), (0, 0));
    wave.wipe_memory_mirrors();
    assert!(wave.similar_memory_keys("warna favoritku", 300).is_empty());
    wave.wipe_memory_mirrors();
    let summary = wave.panel_summary();
    assert!(summary.contains("semantik 0 entri"), "{summary}");
    assert!(summary.contains("belajar 0 aturan/0 episode"), "{summary}");
}

// ---------- Temuan 4: rantai HUD + grounding nyata ----------

#[test]
fn grounding_kecil_dan_merge_kandidat_nyata() {
    // small_target dihitung dari ukuran elemen nyata terhadap
    // layar/jendela: elemen 16x16 di 1920x1080 kecil, 800x600 tidak.
    let screen = Size { w: 1920, h: 1080 };
    let small = Region {
        x: 10,
        y: 10,
        w: 16,
        h: 16,
    };
    let big = Region {
        x: 10,
        y: 10,
        w: 800,
        h: 600,
    };
    let (is_small, crop, _depth) = WaveState::crop_zoom_hint(screen, small).unwrap();
    assert!(is_small && crop.is_some());
    let (is_small_big, _, _) = WaveState::crop_zoom_hint(screen, big).unwrap();
    assert!(!is_small_big);
    // Boundary: tepat di ambang permille bukan kecil, satu piksel
    // di bawahnya kecil (layar 1000x1000, ambang 150 permille).
    let square = Size { w: 1000, h: 1000 };
    let at = Region {
        x: 0,
        y: 0,
        w: 150,
        h: 150,
    };
    let below = Region {
        x: 0,
        y: 0,
        w: 149,
        h: 149,
    };
    assert!(!WaveState::crop_zoom_hint(square, at).unwrap().0);
    assert!(WaveState::crop_zoom_hint(square, below).unwrap().0);
    // DPI: elemen sama di layar 2x (skala 200%) menjadi kecil.
    let hidpi = Size { w: 3840, h: 2160 };
    let mid = Region {
        x: 0,
        y: 0,
        w: 300,
        h: 300,
    };
    assert!(!WaveState::crop_zoom_hint(screen, mid).unwrap().0);
    assert!(WaveState::crop_zoom_hint(hidpi, mid).unwrap().0);

    // Merge: ID semantik sama + rect sama dari dua jalur dilebur
    // jadi satu; ID beda tetap dua kandidat.
    let rect = CandidateRect {
        x: 10,
        y: 10,
        w: 16,
        h: 16,
    };
    let dup = [
        Candidate {
            route: GroundRoute::Structural,
            semantic: 42,
            score_milli: 900,
            rect,
        },
        Candidate {
            route: GroundRoute::VisualCropZoom,
            semantic: 42,
            score_milli: 850,
            rect,
        },
    ];
    assert_eq!(WaveState::merge_ground_candidates(&dup).len(), 1);
    let distinct = [
        dup[0],
        Candidate {
            semantic: 43,
            ..dup[1]
        },
    ];
    assert_eq!(WaveState::merge_ground_candidates(&distinct).len(), 2);

    // Jalur note_grounding_candidates memakai merge + crop hint +
    // small_target nyata, dan hasilnya masuk ringkasan panel.
    let mut wave = WaveState::new();
    let text = wave.note_grounding_candidates(&dup, screen, small);
    assert!(text.contains("crop-zoom"), "{text}");
    assert!(text.contains("kandidat gabungan 1"), "{text}");
    assert!(wave.panel_summary().contains("Grounding terakhir"));
    let text_big = wave.note_grounding_candidates(
        &[Candidate {
            route: GroundRoute::Structural,
            semantic: 7,
            score_milli: 950,
            rect: CandidateRect {
                x: 10,
                y: 10,
                w: 800,
                h: 600,
            },
        }],
        screen,
        big,
    );
    assert!(!text_big.contains("target kecil"), "{text_big}");
}

#[test]
fn rantai_hud_dan_grounding_tersambung_statis() {
    let server = include_str!("../src/server.rs");
    let engine = include_str!("../src/engine.rs");
    // JSON panel membawa wave_summary dengan nama itu juga.
    assert!(
        server.contains("\\\"wave_summary\\\""),
        "field wave_summary"
    );
    // DOM HUD: elemen gelombang + saran proaktif terpisah.
    assert!(server.contains("id=\"wave-status\""));
    assert!(server.contains("id=\"wave-suggestion\""));
    // JS merender wave_summary dengan cek tipe (null/salah tipe aman).
    assert!(server.contains("data.wave_summary"), "JS baca wave_summary");
    assert!(
        server.contains("typeof waveText === 'string'"),
        "cek tipe wave"
    );
    assert!(server.contains("waveSuggestionEl.textContent"));
    // JS memanggil POST /interrupt (selaan suara + tombol diam).
    assert!(
        server.contains("fetch('/interrupt'"),
        "JS panggil /interrupt"
    );
    assert!(server.contains("function reportInterrupt("));
    assert!(server.contains("interruptInFlight"), "dedupe selaan");
    assert!(server.contains("AbortController"), "timeout selaan");
    // Grounding engine: crop hint + merge dipanggil, small_target
    // tidak lagi konstanta false.
    assert!(engine.contains("crop_zoom_hint("), "engine crop_zoom_hint");
    assert!(
        engine.contains("merge_ground_candidates(")
            || engine.contains("note_grounding_candidates("),
        "engine merge kandidat"
    );
    assert!(
        !engine.contains("note_grounding(&[candidate.score_milli], false)"),
        "small_target masih konstanta false (selected)"
    );
    assert!(
        !engine.contains("note_grounding(&scores, false)"),
        "small_target masih konstanta false (ambiguous)"
    );
}

// ---------- Temuan 5: otoritas URL agen ----------

fn card(url: &str) -> AgentCard {
    AgentCard {
        name: "agen uji".to_string(),
        description: "uji".to_string(),
        url: url.to_string(),
        version: "1".to_string(),
        skills: Vec::new(),
    }
}

#[test]
fn url_agen_port_dan_otoritas_ketat() {
    for bad in [
        "http://[::1]:notaport/agent",
        "http://127.0.0.1:80:90/agent",
        "https://example.com:80:90/agent",
        "https://example.com:/agent",
        "https://example.com:0/agent",
        "https://example.com:65536/agent",
        "https://example.com:99999999999999999999/agent",
        "https://user@example.com/agent",
        "https://user:pass@example.com/agent",
        "https://example.com%2eattacker.example/agent",
        "https://%65xample.com/agent",
        "http://[::1]extra/agent",
        "http://[::1]:/agent",
        "http://[::1]:0/agent",
        "http://[::1]:65536/agent",
        "https://example.com:443x/agent",
        "https://example.com:-1/agent",
        "https://example.com:+443/agent",
        "https://exa mple.com/agent",
        "https://example.com./agent",
        "http://192.168.1.10/agent",
        "https://example.com/a b",
        "http://127.1/agent",
        "https://exam_ple.com/agent",
        "https://1.2.3/agent",
        "https://999.1.1.1/agent",
        "https://-example.com/agent",
        "https://example..com/agent",
        "http://LOCALHOST/agent",
        "http://[0:0:0:0:0:0:0:1]/agent",
        "https://example.com:443./agent",
        "http://localhost.evil.example/agent",
    ] {
        assert!(card(bad).validate().is_err(), "lolos padahal buruk: {bad}");
    }
    for good in [
        "https://example.com/agent",
        "https://example.com:443/agent",
        "https://example.com:0443/agent",
        "http://127.0.0.1:8080/agent",
        "http://127.0.0.1/agent",
        "http://localhost:3000/agent",
        "http://[::1]:3000/agent",
        "http://[::1]/agent",
        "https://sub.example.co.id:8443/a2a?x=1",
    ] {
        assert!(card(good).validate().is_ok(), "ditolak padahal sah: {good}");
    }
}
