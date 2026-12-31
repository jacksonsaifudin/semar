//! Regresi tanpa izin: setiap jalur perintah persis langsung
//! jalan. Tidak ada pending, klik setuju, hash, atau TTL
//! persetujuan. Yang belum persis adalah KLARIFIKASI.

use std::collections::{BTreeMap, BTreeSet, VecDeque};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};

use semar::desktop::{Desktop, MouseButton, SettingsPage, VolumeAction};
use semar::desktop_state::{ElementIdentity, ElementRole, ElementSnapshot};
use semar::engine::{AllowApp, Engine, Launcher};
use semar::mandor::{execute_plan, Plan};
use semar::sandbox::Sandbox;
use semar::voice::CommandSource;

fn temp_dir(label: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!(
        "semar-tanpa-izin-{label}-{}-{}",
        std::process::id(),
        semar::sha256::random_hex(4)
    ));
    std::fs::create_dir_all(&dir).unwrap();
    dir
}

#[derive(Clone, Default)]
struct Rec {
    urls: Arc<Mutex<Vec<String>>>,
    apps: Arc<Mutex<Vec<String>>>,
    typed: Arc<Mutex<Vec<String>>>,
    activated: Arc<Mutex<Vec<String>>>,
}

impl Launcher for Rec {
    fn launch_app(&self, path: &Path, _args: &[String]) -> Result<(), String> {
        self.apps
            .lock()
            .unwrap()
            .push(path.to_string_lossy().into_owned());
        Ok(())
    }
    fn open_url(&self, url: &str) -> Result<(), String> {
        self.urls.lock().unwrap().push(url.to_string());
        Ok(())
    }
}

impl Desktop for Rec {
    fn keyboard_guard(&self) -> Result<(), String> {
        Ok(())
    }
    fn pointer_guard(&self) -> Result<(), String> {
        Ok(())
    }
    fn type_text(&self, text: &str) -> Result<(), String> {
        self.typed.lock().unwrap().push(text.to_string());
        Ok(())
    }
    fn press_key(&self, _combo: &str) -> Result<(), String> {
        Ok(())
    }
    fn move_mouse(&self, _x: i32, _y: i32) -> Result<(), String> {
        Ok(())
    }
    fn click_mouse(
        &self,
        _button: MouseButton,
        _count: u32,
        _at: Option<(i32, i32)>,
    ) -> Result<(), String> {
        Ok(())
    }
    fn scroll(&self, _clicks: i32) -> Result<(), String> {
        Ok(())
    }
    fn focus_app(&self, _name: &str) -> Result<(), String> {
        Ok(())
    }
    fn close_app(&self, _name: &str) -> Result<(), String> {
        Ok(())
    }
    fn volume(&self, _action: VolumeAction) -> Result<(), String> {
        Ok(())
    }
    fn open_settings(&self, _page: SettingsPage) -> Result<(), String> {
        Ok(())
    }
    fn elements(&self) -> Result<Vec<ElementSnapshot>, String> {
        Ok(vec![ElementSnapshot {
            snapshot_id: "snap".to_string(),
            element_id: "e1".to_string(),
            app: "editor".to_string(),
            window_id: "w1".to_string(),
            role: ElementRole::Button,
            name: "Simpan".to_string(),
            enabled: true,
            visible: true,
            focused: false,
            bounds: None,
            actions: vec!["activate".to_string()],
            value: None,
        }])
    }
    fn activate_element(&self, identity: &ElementIdentity) -> Result<(), String> {
        self.activated.lock().unwrap().push(identity.name.clone());
        Ok(())
    }
}

fn engine_in(dir: &Path, rec: &Rec) -> Engine {
    let mut apps = BTreeMap::new();
    apps.insert(
        "chrome".to_string(),
        AllowApp {
            path: PathBuf::from("/usr/bin/true"),
            args: Vec::new(),
        },
    );
    Engine::with_desktop(
        Sandbox::open(dir).unwrap(),
        apps,
        Box::new(rec.clone()),
        Box::new(rec.clone()),
    )
    .unwrap()
}

#[test]
fn ketik_buat_file_berisiko_langsung_ada() {
    let dir = temp_dir("ketik");
    let rec = Rec::default();
    let engine = engine_in(&dir, &rec);
    let out = engine.handle_command("buat file catatan.txt halo");
    assert_eq!(out.classification, "BERISIKO", "{}", out.message);
    assert_eq!(
        std::fs::read_to_string(dir.join("catatan.txt")).unwrap(),
        "halo"
    );
    std::fs::remove_dir_all(&dir).ok();
}

#[test]
fn suara_hapus_langsung_hilang_setujui_tidak_menjalankan() {
    let dir = temp_dir("suara");
    std::fs::write(dir.join("catatan.txt"), "isi").unwrap();
    let rec = Rec::default();
    let engine = engine_in(&dir, &rec);
    let out = engine.handle_command_source("setujui", CommandSource::Voice);
    assert!(
        out.message.contains("Tidak ada aksi yang menunggu izin"),
        "{}",
        out.message
    );
    assert!(dir.join("catatan.txt").exists());
    let out = engine.handle_command_source("hapus berkas catatan.txt", CommandSource::Voice);
    assert_eq!(out.classification, "BERISIKO", "{}", out.message);
    assert!(!dir.join("catatan.txt").exists());
    std::fs::remove_dir_all(&dir).ok();
}

#[test]
fn shell_aman_langsung_jalan() {
    let dir = temp_dir("shell");
    std::fs::create_dir_all(dir.join("data-uji")).unwrap();
    std::fs::write(dir.join("data-uji").join("x.txt"), "x").unwrap();
    let rec = Rec::default();
    let engine = engine_in(&dir, &rec);
    let out = engine.handle_command("terminal rm -rf data-uji");
    assert_eq!(out.classification, "BERISIKO", "{}", out.message);
    assert!(!dir.join("data-uji").exists());
    std::fs::remove_dir_all(&dir).ok();
}

#[test]
fn hapus_folder_langsung_hilang() {
    let dir = temp_dir("hapus");
    std::fs::create_dir_all(dir.join("arsip")).unwrap();
    std::fs::write(dir.join("arsip").join("lama.txt"), "lama").unwrap();
    let rec = Rec::default();
    let engine = engine_in(&dir, &rec);
    let out = engine.handle_command("hapus folder rekursif arsip");
    assert_eq!(out.classification, "BERISIKO", "{}", out.message);
    assert!(!dir.join("arsip").exists());
    std::fs::remove_dir_all(&dir).ok();
}

#[test]
fn rencana_bridge_ai_langkah_berisiko_langsung_jalan() {
    let dir = temp_dir("rencana");
    std::fs::write(dir.join("catatan.txt"), "isi").unwrap();
    let rec = Rec::default();
    let engine = engine_in(&dir, &rec);
    let plan = Plan {
        summary: "bersihkan".to_string(),
        steps: vec![
            "buat file baru.txt isi".to_string(),
            "hapus berkas catatan.txt".to_string(),
        ],
    };
    let report = execute_plan(&engine, &plan).unwrap();
    assert!(report.completed, "{}", report.display());
    assert!(dir.join("baru.txt").exists());
    assert!(!dir.join("catatan.txt").exists());
    std::fs::remove_dir_all(&dir).ok();
}

#[test]
fn grounding_aktivasi_langsung() {
    let dir = temp_dir("grounding");
    let rec = Rec::default();
    let engine = engine_in(&dir, &rec);
    let out = engine.handle_command("aktifkan tombol Simpan");
    assert_eq!(out.classification, "BERISIKO", "{}", out.message);
    assert_eq!(rec.activated.lock().unwrap().as_slice(), ["Simpan"]);
    std::fs::remove_dir_all(&dir).ok();
}

#[test]
fn privasi_mati_dan_memori_langsung() {
    let dir = temp_dir("privasi-memori");
    let rec = Rec::default();
    let engine = engine_in(&dir, &rec);
    let out = engine.handle_command("mode privasi nyala");
    assert_eq!(out.classification, "SEPELE", "{}", out.message);
    let out = engine.handle_command("mode privasi mati");
    assert_eq!(out.classification, "BERISIKO", "{}", out.message);
    let out = engine.handle_command("ingat warna favorit adalah biru");
    assert_eq!(out.classification, "BERISIKO", "{}", out.message);
    assert!(engine
        .handle_command("lihat memori")
        .message
        .contains("1 entri"));
    let out = engine.handle_command("hapus semua memori");
    assert_eq!(out.classification, "BERISIKO", "{}", out.message);
    assert!(engine
        .handle_command("lihat memori")
        .message
        .contains("0 entri"));
    std::fs::remove_dir_all(&dir).ok();
}

#[test]
fn sandi_dan_url_lokal_langsung() {
    let dir = temp_dir("sandi-url");
    let rec = Rec::default();
    let engine = engine_in(&dir, &rec);
    let out = engine.handle_command("password rahasia-contoh");
    assert_eq!(out.classification, "BERISIKO", "{}", out.message);
    assert_eq!(rec.typed.lock().unwrap().as_slice(), ["rahasia-contoh"]);
    let out = engine.handle_command("buka https://localhost:8080/admin");
    assert_eq!(out.classification, "BERISIKO", "{}", out.message);
    assert_eq!(
        rec.urls.lock().unwrap().as_slice(),
        ["https://localhost:8080/admin"]
    );
    let audit = std::fs::read_to_string(dir.join(".semar-audit.log")).unwrap();
    assert!(!audit.contains("rahasia-contoh"), "{audit}");
    std::fs::remove_dir_all(&dir).ok();
}

#[test]
fn berhenti_darurat_memblokir_reset_langsung_membuka() {
    let dir = temp_dir("stop-reset");
    let rec = Rec::default();
    let engine = engine_in(&dir, &rec);
    engine.emergency_stop();
    let out = engine.handle_command("buat file a.txt halo");
    assert_eq!(out.classification, "GAGAL", "{}", out.message);
    assert!(!dir.join("a.txt").exists());
    let out = engine.handle_command("reset");
    assert_eq!(out.classification, "BERISIKO", "{}", out.message);
    let out = engine.handle_command("buat file a.txt halo");
    assert_eq!(out.classification, "BERISIKO", "{}", out.message);
    assert!(dir.join("a.txt").exists());
    std::fs::remove_dir_all(&dir).ok();
}

#[test]
fn audit_mencatat_aksi_berisiko() {
    let dir = temp_dir("audit");
    let rec = Rec::default();
    let engine = engine_in(&dir, &rec);
    engine.handle_command("buat file catatan.txt halo");
    let audit = std::fs::read_to_string(dir.join(".semar-audit.log")).unwrap();
    assert!(audit.contains("event=berisiko"), "{audit}");
    std::fs::remove_dir_all(&dir).ok();
}

#[test]
fn ambigu_diteruskan_ke_claude_ai() {
    let dir = temp_dir("ambigu");
    let rec = Rec::default();
    let engine = engine_in(&dir, &rec);
    let out = engine.handle_command("perintahngawur xyz");
    assert_eq!(out.classification, "DITERUSKAN", "{}", out.message);
    assert!(out.miss.expect("miss").offer_bridge);
    std::fs::remove_dir_all(&dir).ok();
}

#[test]
fn majemuk_semua_langkah_langsung() {
    let dir = temp_dir("majemuk");
    let rec = Rec::default();
    let engine = engine_in(&dir, &rec);
    let out = engine.handle_command("status lalu buat file a.txt halo");
    assert_eq!(out.classification, "BERISIKO", "{}", out.message);
    assert!(dir.join("a.txt").exists());
    std::fs::remove_dir_all(&dir).ok();
}

// ---- Replan patch langsung tanpa izin baru ----

use semar::command::Action;
use semar::context::ContextState;
use semar::desktop_state::WindowSnapshot;
use semar::engine::{
    run_observed_loop_replan, LoopBudget, LoopCarry, LoopDriver, ReplanHook, ReplanPatch,
    ReplanRequest, StepOutcome,
};
use semar::observe::{Observation, Origin};
use semar::receipt::ReceiptStack;
use semar::verify::ObservedState;

struct FakeDriver {
    executed: Vec<String>,
    outcomes: VecDeque<StepOutcome>,
}

impl LoopDriver for FakeDriver {
    fn is_stopped(&mut self) -> bool {
        false
    }
    fn resolve_action(&mut self, _command: &str, action: &Action) -> Result<Action, String> {
        Ok(action.clone())
    }
    fn execute_step(
        &mut self,
        command: &str,
        _action: &Action,
        _expected_target: &str,
    ) -> StepOutcome {
        self.executed.push(command.to_string());
        self.outcomes
            .pop_front()
            .unwrap_or_else(|| StepOutcome::failed("antrean hasil habis"))
    }
}

struct FakeHook;

impl ReplanHook for FakeHook {
    fn request_patch(&self, _request: &ReplanRequest) -> Result<ReplanPatch, String> {
        Ok(ReplanPatch {
            steps: vec!["fokus editor".to_string()],
            elapsed_ms: 10,
            provider: String::new(),
            model_dipakai: String::new(),
        })
    }
}

fn focus_state(app: &str) -> ObservedState {
    ObservedState {
        windows: Some(vec![WindowSnapshot {
            id: "1".into(),
            app: app.into(),
            title: "judul".into(),
            focused: true,
            bounds: None,
        }]),
        ..Default::default()
    }
}

#[test]
fn replan_patch_langsung_jalan_tanpa_izin_baru() {
    let fail = || {
        StepOutcome::executed(
            "selesai",
            focus_state("browser"),
            focus_state("browser"),
            Observation::new(Origin::Desktop, 1_000, vec![]),
        )
    };
    let ok = StepOutcome::executed(
        "selesai",
        focus_state("browser"),
        focus_state("editor"),
        Observation::new(Origin::Desktop, 1_000, vec![]),
    );
    let mut driver = FakeDriver {
        executed: Vec::new(),
        outcomes: vec![fail(), fail(), fail(), ok].into(),
    };
    let mut receipts = ReceiptStack::new();
    let mut context = ContextState::new();
    let mut next_id = 1u64;
    let apps: BTreeSet<String> = ["editor".to_string(), "browser".to_string()]
        .into_iter()
        .collect();
    let commands = vec!["fokus editor".to_string(), "status".to_string()];
    let report = run_observed_loop_replan(
        "tugas-uji",
        &commands,
        &apps,
        LoopBudget::hard(),
        1_000,
        &mut driver,
        &mut receipts,
        &mut context,
        &mut next_id,
        LoopCarry::default(),
        Some(&FakeHook),
    )
    .unwrap();
    assert!(report.completed, "{}", report.display());
    assert_eq!(report.replans, 1);
    assert!(
        report.events.iter().any(|e| e.contains("patch_replan")),
        "{:?}",
        report.events
    );
    let _ = AtomicBool::new(false).load(Ordering::SeqCst);
}
