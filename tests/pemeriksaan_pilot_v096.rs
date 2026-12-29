//! Regresi v0.9.6: Pilot Loop nyata terwiring (rute server,
//! status engine, benchmark mock:false jujur tanpa layar/
//! Ollama), DXGI terisolasi, dan 3 minor v0.9.5 tetap tertutup.

use std::collections::BTreeMap;

use semar::engine::{Engine, SystemLauncher};
use semar::sandbox::Sandbox;

#[test]
fn tiga_minor_v095_tetap_tertutup() {
    let otak = include_str!("../src/otak.rs");
    assert!(otak.contains("jeda.saturating_sub(mulai_jeda.elapsed())"));
    let pilot = include_str!("../src/pilot.rs");
    assert!(pilot.contains("marks[..marks.len().min(64)]"));
    assert!(pilot.contains("keep_alive"));
    assert!(pilot.contains("num_predict"));
    let server = include_str!("../src/server.rs");
    assert!(server.contains("pilot.selesai && pilot.latensi.p95_total() < 2000.0"));
}

#[test]
fn rute_pilot_dan_bench_nyata_terdaftar() {
    let server = include_str!("../src/server.rs");
    for rute in ["/pilot/mulai", "/pilot/status", "/eval/pilot-nyata"] {
        assert!(server.contains(rute), "rute {rute} terdaftar");
    }
    assert!(server.contains("handle_pilot_route"));
    assert!(server.contains("jalankan_pilot"));
    assert!(server.contains("bench_pilot_nyata"));
    let main = include_str!("../src/main.rs");
    assert!(main.contains("--bench-pilot-nyata"));
    let engine = include_str!("../src/engine.rs");
    assert!(engine.contains("SumberPilotEngine"));
    assert!(engine.contains("idle_ms_sekarang"));
    assert!(engine.contains("bendera_berhenti()"));
    let dxgi = include_str!("../src/dxgi.rs");
    for penanda in [
        "CreateDXGIFactory1",
        "DuplicateOutput",
        "AcquireNextFrame",
        "GetFrameDirtyRects",
        "ACCESS_LOST",
        "fallback GDI",
    ] {
        assert!(dxgi.contains(penanda), "dxgi memuat {penanda}");
    }
}

#[test]
fn status_pilot_awal_dan_bench_tanpa_layar_jujur() {
    let dir =
        std::env::temp_dir().join(format!("semar-pilot-v096-{}", semar::sha256::random_hex(6)));
    let sandbox = Sandbox::open(&dir).unwrap();
    let engine = Engine::new(sandbox, BTreeMap::new(), Box::new(SystemLauncher)).unwrap();
    let status = engine.pilot_status();
    assert!(!status.jalan);
    assert!(status.json(false).contains("\"jalan\":false"));
    // Di mesin tanpa layar/Ollama benchmark nyata gagal jujur
    // berlabel mock:false, tidak mengarang angka <2 detik.
    #[cfg(not(windows))]
    {
        let laporan = engine.bench_pilot_nyata(&[], 1, "klik Simpan");
        assert!(laporan.galat.is_some(), "{}", laporan.ringkasan());
        assert!(laporan.json().contains("\"mock\":false"));
        assert!(!laporan.ringkasan().contains("lulus"));
    }
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn label_kembar_dua_hapus_skor_1000_tidak_jalur_cepat() {
    // Regresi ambiguitas: dua tombol "Hapus" sama persis
    // (skor 1000 dua-duanya) tidak boleh diklik jalur cepat
    // diam-diam; skor didemosi di bawah ambang jalur cepat
    // sehingga pilot jatuh ke VLM crop.
    let skor = semar::visual2::label_match_milli("Hapus", "Hapus");
    assert_eq!(skor, 1000);
    let ambang = semar::pilot::KonfigPilot::default().ambang_yakin_uia_milli;
    let aman = semar::engine::skor_kandidat_tidak_ambigu(skor, skor);
    assert!(aman < ambang, "skor kembar {aman} harus < ambang {ambang}");
    // Margin dekat di atas ambang juga ambigu.
    assert!(semar::engine::skor_kandidat_tidak_ambigu(1000, 950) < ambang);
    // Pemenang jelas / runner-up lemah tetap jalur cepat.
    assert_eq!(semar::engine::skor_kandidat_tidak_ambigu(1000, 850), 1000);
    assert_eq!(semar::engine::skor_kandidat_tidak_ambigu(1000, 0), 1000);
    assert_eq!(semar::engine::skor_kandidat_tidak_ambigu(900, 700), 900);
    // Runner-up dilacak di kandidat() engine, bukan hanya helper.
    let engine = include_str!("../src/engine.rs");
    assert!(engine.contains("skor_runner_up"));
    assert!(engine.contains("skor_kandidat_tidak_ambigu(t.kandidat.skor_milli, skor_runner_up)"));
}

#[test]
fn koreksi_audit_v096_terpasang_di_kode() {
    let runtime = include_str!("../src/pilot_runtime.rs");
    assert!(runtime
        .contains("let target_hilang = kandidat_ada_sebelum_klik && kandidat_pilot.is_none();"));
    assert!(runtime.contains("verifikasi_sinyal_dom"));
    let dxgi = include_str!("../src/dxgi.rs");
    assert!(dxgi.contains("dirty_native: dirty_native_frame_baru(dirty)"));
    let pilot = include_str!("../src/pilot.rs");
    assert!(pilot.contains("MAX_TIME_HANGATKAN_VLM_DETIK: u64 = 130"));
    let server = include_str!("../src/server.rs");
    assert!(server.contains("pilot_sedang_berjalan()"));
}
