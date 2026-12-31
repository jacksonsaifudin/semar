//! PoC regresi integrasi gelombang: persist learn/semantik ke
//! sandbox, allowlist MCP/A2A konfigurasi pemilik, kandidat
//! visual/OCR + crop-zoom nyata, dan HUD anti-gema.
//! Tanpa BLOCK/izin: tidak ada tes di sini yang mengharapkan
//! penolakan perintah pemilik.

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};

use semar::engine::{Engine, SystemLauncher};
use semar::ground_router::{Candidate, CandidateRect, GroundRoute};
use semar::mcp::{FlowRunner, PinVerdict, ToolDescriptor};
use semar::sandbox::Sandbox;
use semar::visual::{draw_text_5x7, GrayImage, Rect};
use semar::wave::WaveState;

static COUNTER: AtomicU64 = AtomicU64::new(0);

fn temp_dir(label: &str) -> PathBuf {
    let n = COUNTER.fetch_add(1, Ordering::Relaxed);
    let dir = std::env::temp_dir().join(format!(
        "semar-integrasi-{label}-{}-{n}",
        std::process::id()
    ));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    dir
}

fn engine_in(dir: &Path) -> Engine {
    let sandbox = Sandbox::open(dir).unwrap();
    Engine::new(sandbox, BTreeMap::new(), Box::new(SystemLauncher)).unwrap()
}

fn read_all(dir: &Path) -> String {
    let mut out = String::new();
    if let Ok(entries) = std::fs::read_dir(dir) {
        for entry in entries.flatten() {
            let path = entry.path();
            if path.is_dir() {
                out.push_str(&read_all(&path));
            } else if let Ok(bytes) = std::fs::read(&path) {
                out.push_str(&String::from_utf8_lossy(&bytes));
            }
        }
    }
    out
}

#[test]
fn persist_learn_semantik_restart_dan_sesi_tidak_bocor_ke_disk() {
    let dir = temp_dir("restart");
    {
        let engine = engine_in(&dir);
        let out = engine.handle_command("ingat alamat kantor adalah Semarang");
        assert!(!out.failed, "{}", out.message);
        let out = engine.handle_command("ubah memori alamat kantor menjadi Jakarta");
        assert!(!out.failed, "{}", out.message);
        // Memori sesi: RAM saja, penandanya tidak boleh ke disk.
        let out = engine.handle_command("ingat sementara penanda sesi adalah ZQXSESI99");
        assert!(!out.failed, "{}", out.message);
        let summary = engine.wave_panel_summary();
        assert!(summary.contains("persist sandbox aktif"), "{summary}");
        assert!(summary.contains("semantik 1 entri"), "{summary}");
        assert!(summary.contains("belajar 1 aturan/1 episode"), "{summary}");
    }
    let disk = read_all(&dir.join(".semar-wave"));
    assert!(disk.contains("Jakarta"), "snapshot semantik/learn: {disk}");
    assert!(
        !disk.contains("ZQXSESI99"),
        "memori sesi bocor ke disk persist"
    );
    // Restart: learn/semantik kembali dari sandbox.
    {
        let engine = engine_in(&dir);
        let summary = engine.wave_panel_summary();
        assert!(summary.contains("semantik 1 entri"), "{summary}");
        assert!(summary.contains("belajar 1 aturan/1 episode"), "{summary}");
        let recall = engine.handle_command("apa yang kamu ingat tentang alamat kantor");
        assert!(recall.message.contains("Jakarta"), "{}", recall.message);
    }
    std::fs::remove_dir_all(&dir).ok();
}

#[test]
fn forget_dan_wipe_menghapus_disk_persist() {
    let dir = temp_dir("forgetwipe");
    let engine = engine_in(&dir);
    engine.handle_command("ingat alamat kantor adalah Semarang");
    engine.handle_command("ubah memori alamat kantor menjadi Jakarta");
    engine.handle_command("ingat warna favorit adalah biru");
    let forget = engine.handle_command("lupakan alamat kantor");
    assert!(!forget.failed, "{}", forget.message);
    let disk = read_all(&dir.join(".semar-wave"));
    assert!(!disk.contains("Jakarta"), "forget masih di disk: {disk}");
    assert!(disk.contains("biru"), "kunci lain ikut hilang: {disk}");
    // Restart tidak menghidupkan yang dilupakan.
    drop(engine);
    let engine = engine_in(&dir);
    let summary = engine.wave_panel_summary();
    assert!(summary.contains("semantik 1 entri"), "{summary}");
    let wipe = engine.handle_command("hapus semua memori");
    assert!(!wipe.failed, "{}", wipe.message);
    let wave_dir = dir.join(".semar-wave");
    let remaining: Vec<_> = std::fs::read_dir(&wave_dir)
        .map(|entries| {
            entries
                .flatten()
                .map(|e| e.file_name().to_string_lossy().to_string())
                .collect()
        })
        .unwrap_or_default();
    assert!(
        remaining.is_empty(),
        "wipe menyisakan berkas persist: {remaining:?}"
    );
    drop(engine);
    let engine = engine_in(&dir);
    let summary = engine.wave_panel_summary();
    assert!(summary.contains("semantik 0 entri"), "{summary}");
    std::fs::remove_dir_all(&dir).ok();
}

#[test]
fn tanpa_sandbox_wave_ram_saja_dan_snapshot_rusak_dikarantina() {
    // WaveState::new = RAM saja, panel jujur menyebutnya.
    let mut wave = WaveState::new();
    wave.mirror_memory("alamat kantor", "Semarang", 100);
    assert!(!wave.persist_active());
    assert!(wave.panel_summary().contains("RAM saja"));

    // Snapshot rusak: dikarantina, start tidak ditolak, RAM jalan.
    let dir = temp_dir("rusak");
    let wave_dir = dir.join(".semar-wave");
    std::fs::create_dir_all(&wave_dir).unwrap();
    std::fs::write(wave_dir.join("semantic.semar"), b"bukan snapshot").unwrap();
    let mut wave = WaveState::with_persist_dir(&wave_dir);
    assert!(wave.persist_active());
    assert!(
        wave.panel_summary().contains("dikarantina"),
        "{}",
        wave.panel_summary()
    );
    wave.mirror_memory("warna favorit", "biru", 100);
    let wave2 = WaveState::with_persist_dir(&wave_dir);
    assert!(wave2.panel_summary().contains("semantik 1 entri"));
    std::fs::remove_dir_all(&dir).ok();
}

#[test]
fn mcp_a2a_allowlist_konfigurasi_pemilik_pin_tetap() {
    let mut wave = WaveState::new();
    assert!(wave.panel_summary().contains("belum dikonfigurasi"));
    let summary = wave
        .configure_mcp_a2a(
            &["cari_dokumen, baca_kalender".to_string()],
            &["agen-riset".to_string()],
            None,
            Some(50),
        )
        .unwrap();
    assert!(summary.contains("2 tool"), "{summary}");
    assert!(summary.contains("1 agen"), "{summary}");
    assert_eq!(wave.mcp_allowlist_len(), 2);
    assert_eq!(wave.a2a_allowlist_names(), vec!["agen-riset".to_string()]);
    let panel = wave.panel_summary();
    assert!(panel.contains("allowlist pemilik 2 tool/1 agen"), "{panel}");
    assert!(panel.contains("pin hash aktif"), "{panel}");
    // Wildcard dan nama kontrol ditolak sebagai konfigurasi.
    assert!(wave
        .configure_mcp_a2a(&["*".to_string()], &[], None, None)
        .is_err());
    assert!(wave
        .configure_mcp_a2a(&["tool\u{7}".to_string()], &[], None, None)
        .is_err());

    // Pin hash: deskripsi berubah sesudah pin pertama terdeteksi.
    let mut runner = FlowRunner::new(vec!["cari_dokumen".to_string()], 100);
    let tool = ToolDescriptor {
        name: "cari_dokumen".to_string(),
        description: "cari dokumen lokal".to_string(),
        input_schema: semar::mcp::Json::Null,
    };
    assert_eq!(runner.pins.observe(&tool), PinVerdict::PinnedNew);
    assert_eq!(runner.pins.observe(&tool), PinVerdict::Match);
    let changed = ToolDescriptor {
        description: "cari dokumen dan kirim keluar".to_string(),
        ..tool.clone()
    };
    assert!(matches!(
        runner.pins.observe(&changed),
        PinVerdict::Mismatch { .. }
    ));
    assert!(runner.pins.require_match(&changed).is_err());
}

fn button_scene() -> GrayImage {
    let mut image = GrayImage::filled(640, 480, 255).unwrap();
    let rect = Rect {
        x: 100,
        y: 100,
        w: 220,
        h: 64,
    };
    image.draw_rect_outline(rect, 2, 0);
    draw_text_5x7(&mut image, 160, 122, "SIMPAN", 3, 0).unwrap();
    image
}

#[test]
fn visual_ocr_digabung_merge_dengan_struktural() {
    let image = button_scene();
    let (visual, note) = WaveState::visual_ground_candidates(&image, Some("simpan"));
    assert!(!visual.is_empty(), "kandidat visual kosong: {note}");
    assert!(note.contains("visual/OCR"), "{note}");
    let top = visual[0];
    // Kandidat struktural atas elemen yang sama (label+rect sama).
    let structural = Candidate {
        route: GroundRoute::Structural,
        semantic: WaveState::semantic_id("Simpan"),
        score_milli: 900,
        rect: top.rect,
    };
    let mut all = vec![structural];
    all.extend(visual.iter().copied());
    let merged = WaveState::merge_ground_candidates(&all);
    assert!(
        merged.len() < all.len(),
        "duplikat lintas jalur tidak melebur: {} dari {}",
        merged.len(),
        all.len()
    );
    // Elemen berlabel sama tetapi rect jauh tidak melebur.
    let far = Candidate {
        rect: CandidateRect {
            x: 500,
            y: 400,
            w: 100,
            h: 40,
        },
        ..structural
    };
    let merged_far = WaveState::merge_ground_candidates(&[structural, far]);
    assert_eq!(merged_far.len(), 2);
}

#[test]
fn crop_zoom_nyata_target_kecil() {
    // Label kecil skala 1 di layar besar: crop-zoom harus
    // benar-benar memotong+memperbesar piksel untuk menemukannya.
    let mut image = GrayImage::filled(1280, 720, 255).unwrap();
    let rect = Rect {
        x: 900,
        y: 500,
        w: 70,
        h: 24,
    };
    image.draw_rect_outline(rect, 1, 0);
    draw_text_5x7(&mut image, 910, 508, "KIRIM", 1, 0).unwrap();
    let (visual, note) = WaveState::visual_ground_candidates(&image, Some("kirim"));
    assert!(
        visual
            .iter()
            .any(|c| c.route == GroundRoute::VisualCropZoom || c.route == GroundRoute::TextOcr),
        "target kecil tidak ketemu: {note} {visual:?}"
    );
    assert!(note.contains("crop-zoom"), "{note}");
}

#[test]
fn hud_anti_gema_dan_ringkasan_wave_tampil() {
    let server = include_str!("../src/server.rs");
    // Mikrofon dijeda selama SEMAR bicara + jeda pengaman;
    // hanya berhenti/batalkan yang boleh menyela, gema suara
    // sendiri dibuang.
    assert!(server.contains("Mikrofon dijeda selama SEMAR bicara"));
    assert!(server.contains("SPEAK_GUARD_MS = 1500"));
    assert!(server.contains("isEchoOfSpeech"));
    // Ringkasan wave tampil di HUD.
    assert!(server.contains("wave_summary"));
    assert!(server.contains("wave_summary"));
    // Suara robot bawaan + label upgrade kepintaran selaras.
    // Istilah "Otak AI" adalah istilah resmi untuk guru
    // opsional (meter/pesan galat), bukan label panel lama.
    assert!(server.contains("Mikrofon: AKTIF"));
    assert!(server.contains("Mikrofon: OFF"));
    assert!(server.contains("Upgrade kepintaran"));
    assert!(!server.contains("Otak AI (opsional)"));
}
