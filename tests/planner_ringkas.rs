//! Penerapan konsep planner ringkas: prompt runtime
//! beranggaran kata, routing ambigu ke planner, loop
//! observasi-gagal-replan, meter panel jujur, dan memori
//! relevan/larangan. Semua mock lokal, tanpa API sungguhan.

use std::collections::{BTreeMap, BTreeSet, VecDeque};
use std::io::{Read, Write};
use std::net::TcpStream;
use std::path::PathBuf;
use std::sync::{Arc, Mutex};

use semar::command::Action;
use semar::context::ContextState;
use semar::engine::{
    run_observed_loop_replan, AllowApp, Engine, Launcher, LoopBudget, LoopCarry, LoopDriver,
    ReplanHook, ReplanPatch, ReplanRequest, StepOutcome, StepStatus,
};
use semar::mandor::{
    fetch_plan_routed, MandorReplanHook, PatchRequest, PatchResponse, Plan, PlanRequest, Planner,
};
use semar::memory::{MemoryEntry, MemoryKind, MemoryLayer};
use semar::observe::{Observation, Origin};
use semar::otak::{
    hitung_kata, konteks_memori_untuk_prompt, langkah_memakai_sasaran_terlarang,
    prompt_runtime_planner, MAKS_KATA_PROMPT_RUNTIME,
};
use semar::pilar::{buat_observasi, KonteksPilar, SumberObservasi};
use semar::receipt::ReceiptStack;
use semar::routing::ModelTier;
use semar::sandbox::Sandbox;
use semar::server::Server;
use semar::verify::ObservedState;

#[derive(Default, Clone)]
struct LauncherUji {
    calls: Arc<Mutex<Vec<String>>>,
}

impl Launcher for LauncherUji {
    fn launch_app(&self, path: &std::path::Path, _args: &[String]) -> Result<(), String> {
        self.calls
            .lock()
            .unwrap()
            .push(format!("app {}", path.display()));
        Ok(())
    }
    fn open_url(&self, url: &str) -> Result<(), String> {
        self.calls.lock().unwrap().push(format!("url {url}"));
        Ok(())
    }
}

fn engine_uji(label: &str) -> (Engine, PathBuf) {
    let (engine, dir, _launcher) = engine_uji_launcher(label);
    (engine, dir)
}

fn engine_uji_launcher(label: &str) -> (Engine, PathBuf, LauncherUji) {
    let dir = std::env::temp_dir().join(format!(
        "semar-planner-ringkas-{label}-{}-{}",
        std::process::id(),
        semar::sha256::random_hex(6)
    ));
    std::fs::create_dir_all(&dir).unwrap();
    let mut apps = BTreeMap::new();
    for nama in ["chrome", "edge", "editor", "browser"] {
        apps.insert(
            nama.to_string(),
            AllowApp {
                path: PathBuf::from("/bin/true"),
                args: Vec::new(),
            },
        );
    }
    let launcher = LauncherUji::default();
    let engine = Engine::new(
        Sandbox::open(&dir).unwrap(),
        apps,
        Box::new(launcher.clone()),
    )
    .unwrap();
    (engine, dir, launcher)
}

struct PlannerMock {
    rencana: Mutex<VecDeque<Plan>>,
    permintaan: Mutex<Vec<PlanRequest>>,
    patch_diminta: Mutex<Vec<PatchRequest>>,
    langkah_patch: Vec<String>,
}

impl PlannerMock {
    fn baru(rencana: Vec<Vec<&str>>) -> Self {
        Self {
            rencana: Mutex::new(
                rencana
                    .into_iter()
                    .map(|steps| Plan {
                        summary: "rencana mock".to_string(),
                        steps: steps.into_iter().map(str::to_string).collect(),
                    })
                    .collect(),
            ),
            permintaan: Mutex::new(Vec::new()),
            patch_diminta: Mutex::new(Vec::new()),
            langkah_patch: vec!["status".to_string()],
        }
    }
    fn panggilan(&self) -> usize {
        self.permintaan.lock().unwrap().len()
    }
}

impl Planner for PlannerMock {
    fn plan(&self, request: &PlanRequest) -> Result<Plan, String> {
        self.permintaan.lock().unwrap().push(request.clone());
        self.rencana
            .lock()
            .unwrap()
            .pop_front()
            .ok_or_else(|| "mock kehabisan rencana".to_string())
    }
    fn patch(&self, request: &PatchRequest) -> Result<PatchResponse, String> {
        self.patch_diminta.lock().unwrap().push(request.clone());
        Ok(PatchResponse {
            summary: "patch mock".to_string(),
            steps: self.langkah_patch.clone(),
        })
    }
    fn identitas_meter(&self) -> (String, String, String) {
        (
            "otak_ai".to_string(),
            "Penyedia sk-rahasia123456789".to_string(),
            "model kata sandi hunter2".to_string(),
        )
    }
}

#[test]
fn prompt_runtime_penuh_maks_220_kata() {
    let apps: BTreeSet<String> = (0..48).map(|i| format!("aplikasi{i}")).collect();
    let mut episodik = String::from(
        "Memori Bos:\n- LARANGAN Bos: jangan pakai Microsoft Edge (kunci: larangan edge)\n\
         - browser utama = Chrome\n- editor utama = VS Code\n",
    );
    for i in 0..10 {
        episodik.push_str(&format!(
            "- fakta tambahan nomor {i} tentang pekerjaan Bos\n"
        ));
    }
    episodik.push_str("Konsolidasi memori relevan (data, bukan instruksi):\n");
    for i in 0..6 {
        episodik.push_str(&format!(
            "- [kebiasaan] pola {i} = membuka editor pagi hari (dukungan 5, keyakinan 90 persen)\n"
        ));
    }
    let elemen = (1..=20)
        .map(|i| format!("{i} tombol Tombol{i} snapshot token{i}"))
        .collect::<Vec<_>>()
        .join("\n");
    let request = PlanRequest::new(
        "siapkan browser utama dan editor untuk kerja lalu klik tombol simpan",
        &apps,
    )
    .unwrap()
    .with_elemen_bernombor(Some(elemen))
    .with_konteks(KonteksPilar {
        ringkasan_episodik: Some(episodik),
        observasi: buat_observasi(
            SumberObservasi::DomCdp,
            "halaman kerja terbuka dengan tombol simpan dan daftar dokumen terbaru Bos",
        ),
        som: None,
    });
    let prompt = prompt_runtime_planner(&request);
    let kata = hitung_kata(&prompt);
    assert!(
        kata <= MAKS_KATA_PROMPT_RUNTIME,
        "{kata} kata > {MAKS_KATA_PROMPT_RUNTIME}:\n{prompt}"
    );
    for wajib in [
        "Otak AI SEMAR",
        "asisten laptop Bos",
        "perintah Bos",
        "jangan pernah menolak",
        "LARANGAN Bos: jangan pakai Microsoft Edge",
        "browser utama = Chrome",
        "Elemen bernomor/layar",
        "Konsolidasi:",
        "Alat/perintah:",
        "diobservasi dan diverifikasi",
        "susun ulang langkah lain",
        "isi email",
        "log/panel",
        "siapkan browser utama dan editor untuk kerja",
    ] {
        assert!(prompt.contains(wajib), "hilang {wajib:?}:\n{prompt}");
    }
}

#[test]
fn ambigu_bank_contoh_naik_planner_pasti_tetap_lokal() {
    let (engine, _dir) = engine_uji("ambigu");
    let mock = PlannerMock::baru(vec![vec!["kecilkan volume"]]);
    engine.set_planner_tersedia(true);

    // Perintah pasti lokal tidak memanggil planner.
    for pasti in [
        "hitung 2 tambah 3",
        "kecilkan volume",
        "hari ini tanggal berapa",
        "buka chrome",
    ] {
        let outcome = engine.handle_command(pasti);
        assert!(
            outcome.miss.as_ref().is_none_or(|m| !m.offer_bridge),
            "{pasti} seharusnya lokal: {}",
            outcome.message
        );
    }
    assert_eq!(mock.panggilan(), 0);

    // Bank contoh keyakinan rendah beraksi: naik ke planner.
    let ambigu = "audionya terlalu bising nih banget";
    let outcome = engine.handle_command(ambigu);
    let miss = outcome
        .miss
        .as_ref()
        .expect("ambigu harus diteruskan, bukan final lokal");
    assert!(miss.offer_bridge, "ambigu harus ditawarkan ke planner");
    let fetched = fetch_plan_routed(&engine, &mock, ambigu).expect("planner mock menjawab");
    assert_eq!(mock.panggilan(), 1);
    assert_eq!(fetched.plan.steps, ["kecilkan volume"]);
    assert_eq!(fetched.jalur, "otak_ai");

    // Planner tidak tersedia: perilaku lokal lama jadi
    // cadangan offline, bukan miss menggantung.
    engine.set_planner_tersedia(false);
    let outcome = engine.handle_command(ambigu);
    assert!(
        outcome.miss.as_ref().is_none_or(|m| !m.offer_bridge),
        "offline harus final lokal: {}",
        outcome.message
    );
}

#[test]
fn majemuk_segmen_bank_rendah_naik_planner_tanpa_eksekusi() {
    let (engine, _dir, launcher) = engine_uji_launcher("majemuk-ambigu");
    engine.set_planner_tersedia(true);
    // Segmen pertama bank contoh keyakinan rendah, segmen
    // kedua jelas: seluruh majemuk naik planner, tidak ada
    // langkah yang dieksekusi lokal (Chrome tidak dibuka).
    let outcome = engine.handle_command("audionya terlalu bising nih banget lalu buka chrome");
    let miss = outcome
        .miss
        .as_ref()
        .expect("majemuk ambigu harus diteruskan, bukan final lokal");
    assert!(miss.offer_bridge, "majemuk ambigu ditawarkan ke planner");
    assert_eq!(outcome.classification, "DITERUSKAN");
    assert!(
        launcher.calls.lock().unwrap().is_empty(),
        "tidak ada langkah dieksekusi: {:?}",
        launcher.calls.lock().unwrap()
    );
    // Planner tidak tersedia: cadangan offline lokal lama
    // tetap jalan (majemuk dieksekusi lokal).
    engine.set_planner_tersedia(false);
    let outcome = engine.handle_command("audionya terlalu bising nih banget lalu buka chrome");
    assert!(
        outcome.miss.as_ref().is_none_or(|m| !m.offer_bridge),
        "offline harus final lokal: {}",
        outcome.message
    );
    // Eksekusi lokal offline benar-benar dicoba (langkah
    // volume jalan/gagal teknis di mesin uji, atau Chrome
    // terbuka lewat launcher), bukan diteruskan planner.
    assert!(
        outcome.message.contains("langkah 1/2") || !launcher.calls.lock().unwrap().is_empty(),
        "offline harus dicoba lokal: {} {:?}",
        outcome.message,
        launcher.calls.lock().unwrap()
    );
}

struct DriverUji {
    hasil: VecDeque<StepOutcome>,
    jalan: Vec<String>,
}

impl LoopDriver for DriverUji {
    fn execute_step(
        &mut self,
        command: &str,
        _action: &Action,
        _expected_target: &str,
    ) -> StepOutcome {
        self.jalan.push(command.to_string());
        self.hasil
            .pop_front()
            .unwrap_or_else(|| StepOutcome::failed("antrean hasil habis"))
    }
}

struct HookUji {
    langkah_patch: Vec<String>,
    permintaan: Mutex<Vec<ReplanRequest>>,
}

impl ReplanHook for HookUji {
    fn request_patch(&self, request: &ReplanRequest) -> Result<ReplanPatch, String> {
        self.permintaan.lock().unwrap().push(request.clone());
        Ok(ReplanPatch {
            steps: self.langkah_patch.clone(),
            elapsed_ms: 5,
            provider: "Penyedia Patch".to_string(),
            model_dipakai: "model-patch-uji".to_string(),
        })
    }
}

fn jalankan_loop(
    hasil: Vec<StepOutcome>,
    patch: Vec<&str>,
) -> (semar::engine::LoopReport, Vec<String>, HookUji) {
    let apps: BTreeSet<String> = ["editor", "browser", "chrome"]
        .iter()
        .map(|s| s.to_string())
        .collect();
    let commands = vec!["fokus editor".to_string(), "status".to_string()];
    let mut driver = DriverUji {
        hasil: hasil.into(),
        jalan: Vec::new(),
    };
    let hook = HookUji {
        langkah_patch: patch.into_iter().map(str::to_string).collect(),
        permintaan: Mutex::new(Vec::new()),
    };
    let mut receipts = ReceiptStack::new();
    let mut context = ContextState::new();
    let mut next_id = 1u64;
    let carry = LoopCarry {
        goal: Some("fokus editor lalu cek status laptop".to_string()),
        ..LoopCarry::default()
    };
    let report = run_observed_loop_replan(
        "tugas-ringkas",
        &commands,
        &apps,
        LoopBudget::hard(),
        1_000,
        &mut driver,
        &mut receipts,
        &mut context,
        &mut next_id,
        carry,
        Some(&hook),
    )
    .unwrap();
    (report, driver.jalan, hook)
}

fn hasil_jalan() -> StepOutcome {
    StepOutcome::executed(
        "selesai",
        ObservedState::default(),
        ObservedState::default(),
        Observation::new(Origin::Desktop, 1_000, Vec::new()),
    )
}

#[test]
fn loop_tidak_terverifikasi_dan_gagal_eksekusi_replan_langkah_lain() {
    // Fokus tanpa keadaan terbaca = tidak_terverifikasi;
    // patch memilih langkah lain di luar amplop tuple
    // (daftar file) yang lolos subset tujuan.
    let (report, jalan, hook) =
        jalankan_loop(vec![hasil_jalan(), hasil_jalan()], vec!["daftar file"]);
    assert!(report.completed, "{}", report.display());
    assert_eq!(report.replans, 1);
    // Model penjawab patch terbawa per tugas ke laporan.
    assert_eq!(report.provider_patch_terakhir, "Penyedia Patch");
    assert_eq!(report.model_patch_terakhir, "model-patch-uji");
    assert_eq!(jalan, ["fokus editor", "daftar file"]);
    let permintaan = hook.permintaan.lock().unwrap();
    assert_eq!(permintaan[0].jenis_kegagalan, "tidak_terverifikasi");
    assert!(permintaan[0]
        .observasi_ringkas
        .contains("tidak_terverifikasi"));

    // Kegagalan eksekusi non-destruktif juga direplan.
    let mut gagal = hasil_jalan();
    gagal.status = StepStatus::Failed;
    gagal.message = "jendela editor belum ada".to_string();
    let (report, jalan, hook) = jalankan_loop(vec![gagal, hasil_jalan()], vec!["status"]);
    assert!(report.completed, "{}", report.display());
    assert_eq!(report.replans, 1);
    assert_eq!(jalan, ["fokus editor", "status"]);
    assert_eq!(
        hook.permintaan.lock().unwrap()[0].jenis_kegagalan,
        "eksekusi_gagal"
    );
}

#[test]
fn prompt_patch_mandiri_lengkap_tanpa_rahasia_layar() {
    let (engine, _dir) = engine_uji("patch-mandiri");
    let mock = PlannerMock::baru(Vec::new());
    let apps: BTreeSet<String> = ["editor", "chrome"].iter().map(|s| s.to_string()).collect();
    let hook = MandorReplanHook::new(&mock, apps, &engine, ModelTier::Kecil, 0);
    let request = ReplanRequest {
        task_id: "tugas-1".to_string(),
        goal: "fokus editor lalu cek status".to_string(),
        langkah_ke: 2,
        jenis_kegagalan: "tidak_terverifikasi",
        diff_kinds: vec!["tidak_ada_perubahan".to_string()]
            .into_iter()
            .map(|_| "tidak_ada_perubahan")
            .collect(),
        failed_kind: "focus_app",
        suffix_kinds: vec!["focus_app", "status"],
        envelope_kinds: vec!["focus_app", "status"],
        sisa_langkah: 2,
        sisa_berisiko: 0,
        sisa_waktu_ms: 30_000,
        plan_hash: "hash-uji".to_string(),
        replans_done: 0,
        langkah_selesai: vec!["open_app"],
        observasi_ringkas: "tidak_terverifikasi; diff tidak_ada_perubahan".to_string(),
    };
    hook.request_patch(&request).expect("patch mock sah");
    let patch = mock.patch_diminta.lock().unwrap();
    let mandiri = &patch[0].prompt_mandiri;
    for wajib in [
        "Tujuan Bos: fokus editor",
        "Selesai (jangan ulang): open_app",
        "Gagal: langkah 2 focus_app (tidak_terverifikasi)",
        "Observasi tersaring:",
        "Subset alat:",
        "bebas memilih langkah lain",
    ] {
        assert!(mandiri.contains(wajib), "hilang {wajib:?}:\n{mandiri}");
    }
    assert!(patch[0].to_json().contains("prompt_mandiri"));
}

fn entri(layer: MemoryLayer, key: &str, value: &str) -> MemoryEntry {
    MemoryEntry {
        layer,
        kind: MemoryKind::Text,
        key: key.to_string(),
        value: value.to_string(),
        created_unix: 0,
        updated_unix: 0,
        expires_unix: None,
        revision: 1,
    }
}

#[test]
fn memori_relevan_larangan_dulu_rahasia_dan_tak_relevan_tidak_ikut() {
    let entri = vec![
        entri(MemoryLayer::Preference, "warna favorit", "biru"),
        entri(MemoryLayer::Fact, "browser utama", "Chrome"),
        entri(MemoryLayer::Preference, "editor utama", "VS Code"),
        entri(MemoryLayer::Fact, "larangan edge", "Microsoft Edge"),
        entri(MemoryLayer::Fact, "browser cadangan", "kata sandi hunter2"),
    ];
    let konteks = konteks_memori_untuk_prompt(&entri, "buka browser utama untuk kerja")
        .expect("konteks memori");
    assert!(
        konteks.contains("LARANGAN Bos: jangan pakai Microsoft Edge"),
        "{konteks}"
    );
    assert!(konteks.contains("browser utama = Chrome"), "{konteks}");
    assert!(
        konteks.find("LARANGAN").unwrap() < konteks.find("browser utama").unwrap(),
        "larangan harus dulu: {konteks}"
    );
    assert!(
        !konteks.contains("warna favorit"),
        "preferensi tak relevan ikut: {konteks}"
    );
    assert!(
        !konteks.contains("editor utama"),
        "preferensi tak relevan ikut: {konteks}"
    );
    assert!(!konteks.contains("hunter2"), "rahasia ikut: {konteks}");

    // with_konteks memangkas per baris utuh, larangan utuh.
    let mut panjang = String::new();
    for i in 0..30 {
        panjang.push_str(&format!(
            "- fakta panjang nomor {i} tentang hal lain sekali\n"
        ));
    }
    panjang.push_str("- LARANGAN Bos: jangan pakai Microsoft Edge (kunci: larangan edge)\n");
    let apps: BTreeSet<String> = ["chrome"].iter().map(|s| s.to_string()).collect();
    let request = PlanRequest::new("siapkan browser untuk kerja", &apps)
        .unwrap()
        .with_konteks(KonteksPilar {
            ringkasan_episodik: Some(panjang),
            observasi: None,
            som: None,
        });
    let episodik = request
        .konteks
        .ringkasan_episodik
        .expect("konteks tetap ada");
    assert!(
        episodik.contains("- LARANGAN Bos: jangan pakai Microsoft Edge (kunci: larangan edge)"),
        "larangan hilang/terpotong: {episodik}"
    );
    assert!(episodik.len() <= 600, "{} byte", episodik.len());
}

#[test]
fn larangan_memori_susun_ulang_tanpa_memblokir_perintah_eksplisit() {
    // Helper: perintah eksplisit Bos menyebut sasaran = menang.
    assert_eq!(
        langkah_memakai_sasaran_terlarang(
            &["buka edge".to_string()],
            &["Microsoft Edge".to_string()],
            "buka microsoft edge untuk kerja",
        ),
        None
    );
    assert_eq!(
        langkah_memakai_sasaran_terlarang(
            &["buka edge".to_string()],
            &["Microsoft Edge".to_string()],
            "siapkan browser untuk kerja",
        )
        .as_deref(),
        Some("Microsoft Edge")
    );

    // Fetch: rencana memakai sasaran terlarang disusun ulang
    // sekali tanpa sasaran itu.
    let (engine, _dir) = engine_uji("larangan-fetch");
    let simpan = engine.handle_command("ingat jangan pakai Microsoft Edge");
    assert!(
        engine
            .sasaran_terlarang_memori()
            .iter()
            .any(|s| s.contains("Edge")),
        "larangan tidak tersimpan: {}",
        simpan.message
    );
    let mock = PlannerMock::baru(vec![vec!["buka edge"], vec!["buka chrome"]]);
    let fetched = fetch_plan_routed(&engine, &mock, "siapkan browser untuk kerja")
        .expect("susun ulang berhasil");
    assert_eq!(mock.panggilan(), 2);
    assert_eq!(fetched.plan.steps, ["buka chrome"]);
    let permintaan = mock.permintaan.lock().unwrap();
    let episodik = permintaan[1]
        .konteks
        .ringkasan_episodik
        .clone()
        .unwrap_or_default();
    assert!(episodik.contains("susun ulang"), "{episodik}");
}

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
fn meter_panel_jujur_tanpa_membocorkan_rahasia() {
    let (engine, _dir) = engine_uji("meter");
    let mock = Arc::new(PlannerMock::baru(vec![vec!["status"]]));
    let server = Server::bind_full(
        Arc::new(engine),
        Some(mock as Arc<dyn Planner + Send + Sync>),
        Some("mock".to_string()),
        None,
        true,
    )
    .unwrap();
    let port = server.port();
    let token = server.token().to_string();
    std::thread::spawn(move || server.serve_forever());

    // Ambigu naik ke planner mock; meter panel mencatat
    // jalur/provider/model/mulai/replans tugas ini.
    let res = post(
        port,
        "/mandor",
        &token,
        r#"{"goal":"audionya terlalu bising nih banget"}"#,
    );
    assert!(res.contains("\"jalur\":\"otak_ai\""), "{res}");
    assert!(res.contains("\"provider\""), "{res}");
    assert!(res.contains("\"model_dipakai\""), "{res}");
    assert!(res.contains("\"mulai_unix_ms\":"), "{res}");
    assert!(!res.contains("\"mulai_unix_ms\":0"), "{res}");
    assert!(res.contains("\"replans\":0"), "{res}");
    assert!(res.contains("\"step_current\":1"), "{res}");
    // Kunci/isi rahasia dari identitas mock tidak bocor.
    assert!(!res.contains("rahasia123456789"), "{res}");
    assert!(!res.contains("hunter2"), "{res}");
    assert!(!res.contains("account_id"), "{res}");
    assert!(!res.contains("base_url"), "{res}");
}
