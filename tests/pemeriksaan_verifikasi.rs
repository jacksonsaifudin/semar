//! Regresi residu verifikasi ulang Gemini v0.9.0: bypass
//! hapus rekursif berkas internal, regresi WakeGate/echo,
//! margin grounding di bawah ambang, dan cacat minor.

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};

use semar::command::parse_command;
use semar::engine::{Engine, Launcher};
use semar::interrupt::{
    InterruptController, InterruptDecision, WakeContext, WakeGate, WakeVerdict,
};
use semar::sandbox::Sandbox;
use semar::visual2::{ground_query, label_match_milli, Mark, Rect2};

fn temp_dir(label: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!(
        "semar-verifikasi-{label}-{}-{}",
        std::process::id(),
        semar::sha256::random_hex(4)
    ));
    std::fs::create_dir_all(&dir).unwrap();
    dir
}

#[derive(Default, Clone)]
struct Pencatat {
    aksi: Arc<Mutex<Vec<String>>>,
}

impl Launcher for Pencatat {
    fn launch_app(&self, path: &Path, _args: &[String]) -> Result<(), String> {
        self.aksi
            .lock()
            .unwrap()
            .push(format!("luncur {}", path.display()));
        Ok(())
    }
    fn open_url(&self, url: &str) -> Result<(), String> {
        self.aksi.lock().unwrap().push(format!("url {url}"));
        Ok(())
    }
}

fn engine_di(dir: &Path) -> Engine {
    Engine::new(
        Sandbox::open(dir).unwrap(),
        BTreeMap::new(),
        Box::new(Pencatat::default()),
    )
    .unwrap()
}

#[test]
fn kritis_hapus_rekursif_root_dan_leluhur_sandbox_ditolak() {
    let dir = temp_dir("rekursif");
    let sandbox_dir = dir.join("semar-sandbox");
    std::fs::create_dir_all(&sandbox_dir).unwrap();
    let engine = engine_di(&sandbox_dir);
    // Berkas internal yang lahir saat engine start harus utuh.
    for perintah in [
        format!("hapus folder rekursif {}", sandbox_dir.display()),
        "hapus folder rekursif ../semar-sandbox".to_string(),
        format!("hapus folder rekursif {}", dir.display()),
    ] {
        let out = engine.handle_command(&perintah);
        assert!(
            out.failed || out.classification == "GAGAL",
            "{perintah}: {} {}",
            out.classification,
            out.message
        );
        assert!(sandbox_dir.exists(), "sandbox musnah oleh {perintah}");
    }
    // Folder induk otak.json (dan leluhurnya) tidak bisa dihapus
    // rekursif; jangan benar-benar menghapus apa pun di sini,
    // cukup buktikan perintahnya gagal dan foldernya utuh.
    let otak = semar::otak::OtakStore::default_path();
    if let Some(induk) = otak.parent() {
        let out = engine.handle_command(&format!("hapus folder rekursif {}", induk.display()));
        assert!(
            out.failed || out.classification == "GAGAL",
            "induk otak.json: {} {}",
            out.classification,
            out.message
        );
    }
    // Huruf besar .SEMAR-* di dalam sandbox ditolak di semua FS.
    let out = engine.handle_command("tulis berkas ../semar-sandbox/.SEMAR-PRIVASI mati 999");
    assert!(
        out.failed || out.classification == "GAGAL",
        ".SEMAR-PRIVASI: {} {}",
        out.classification,
        out.message
    );
    assert!(!sandbox_dir.join(".SEMAR-PRIVASI").exists());
    // Folder biasa Bos di luar sandbox tetap bisa dihapus rekursif.
    let biasa = dir.join("arsip-bos");
    std::fs::create_dir_all(biasa.join("sub")).unwrap();
    std::fs::write(biasa.join("sub/catatan.txt"), "halo").unwrap();
    let out = engine.handle_command(&format!("hapus folder rekursif {}", biasa.display()));
    assert!(!out.failed, "folder biasa: {}", out.message);
    assert!(!biasa.exists());
    std::fs::remove_dir_all(dir).ok();
}

#[test]
fn sedang_wakegate_tiga_sapaan_dan_echo_perintah() {
    // Tiga sapaan di depan sah: stage1 position 3 lolos stage2.
    let verdict = WakeGate::new().evaluate("hei halo ok semar buka chrome", WakeContext::default());
    assert!(
        matches!(verdict, WakeVerdict::Confirmed { .. }),
        "tiga sapaan ditolak: {verdict:?}"
    );
    // Perintah 3 kata berawalan kata kerja bukan echo walau
    // kata-katanya sama dengan ucapan SEMAR.
    let mut ctl = InterruptController::new();
    ctl.start_speaking("Chrome sudah terbuka, silakan buka halaman baru di Chrome");
    let decision = ctl.on_user_speech("buka halaman baru", 0.9, 1_000);
    assert!(
        matches!(decision, InterruptDecision::RealInterruption { .. }),
        "perintah 3 kata tertelan: {decision:?}"
    );
    // "tunggu sebentar" kendali bicara: ucapan berhenti.
    let mut ctl = InterruptController::new();
    ctl.start_speaking("Saya sedang menjelaskan panjang lebar sekali");
    let decision = ctl.on_user_speech("tunggu sebentar", 0.9, 1_000);
    assert!(
        matches!(decision, InterruptDecision::RealInterruption { .. }),
        "tunggu sebentar: {decision:?}"
    );
}

fn mark(id: u32, x: i32, label: &str) -> Mark {
    Mark {
        id,
        rect: Rect2::new(x, 10, 200, 48).unwrap(),
        normalized: (0, 0, 0, 0),
        label: label.to_string(),
        label_rect: None,
        score_milli: 900,
        sources: 1,
    }
}

#[test]
fn sedang_margin_kandidat_kedua_di_bawah_ambang_tetap_dihitung() {
    let query = "simpan berkas penting";
    let best = label_match_milli(query, "Ximpan berkas pentinh");
    let second = label_match_milli(query, "Ximpax berkax pentinh");
    assert!(best >= 620, "best {best}");
    assert!(second < 620, "second {second} harus di bawah ambang");
    assert!(best - second < 120, "selisih {} harus < 120", best - second);
    let marks = vec![
        mark(1, 10, "Ximpan berkas pentinh"),
        mark(2, 300, "Ximpax berkax pentinh"),
    ];
    assert!(
        ground_query(&marks, query).is_none(),
        "margin di bawah ambang tidak dihitung"
    );
    // Tanpa pesaing dekat, kandidat terbaik tetap dipilih.
    let marks = vec![mark(1, 10, "Ximpan berkas pentinh"), mark(2, 300, "Batal")];
    assert_eq!(ground_query(&marks, query).map(|m| m.id), Some(1));
}

#[test]
fn rendah_alat_mcp_dan_format_drive_sopan() {
    let dir = temp_dir("minor");
    let engine = engine_di(&dir);
    let out = engine.handle_command("alat mcp");
    assert!(
        !out.message.contains("Alat MCP SEMAR (0)"),
        "alat mcp selalu 0: {}",
        out.message
    );
    assert!(out.message.contains("desktop_snapshot"), "{}", out.message);
    std::fs::remove_dir_all(dir).ok();

    // "tolong format D:" eksplisit: colon drive tidak terpotong
    // normalisasi, perintahnya perintah terminal persis.
    let action = parse_command("tolong format D:", &std::collections::BTreeSet::new())
        .expect("format D: eksplisit");
    let debug = format!("{action:?}");
    assert!(debug.contains("format D:"), "{debug}");
}
