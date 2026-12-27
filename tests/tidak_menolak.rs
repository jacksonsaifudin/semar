//! Keputusan pemilik: SEMAR tidak pernah menolak permintaannya.
//! Perintah asing, ambigu, sensitif, majemuk yang katalognya
//! gagal, dan elemen yang belum persis diteruskan ke guru kepintaran
//! bridge untuk ditafsirkan dan dijalankan — bukan dijawab
//! penolakan. Usaha lokal terakhir (fuzzy katalog/alias/elemen,
//! kata sopan) jalan dulu; bridge belum dipasang dijawab pesan
//! teknis cara memasangnya.

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::sync::Mutex;

use semar::engine::{AllowApp, Engine, Launcher};
use semar::mandor::{fetch_plan_routed, PatchRequest, PatchResponse, Plan, PlanRequest, Planner};
use semar::routing::{classify, LocalMatch, ModelTier, Route};
use semar::sandbox::Sandbox;
use semar::voice::CommandSource;

struct NoopLauncher;
impl Launcher for NoopLauncher {
    fn launch_app(&self, _path: &Path, _args: &[String]) -> Result<(), String> {
        Ok(())
    }
    fn open_url(&self, _url: &str) -> Result<(), String> {
        Ok(())
    }
}

fn temp_engine(name: &str) -> (Engine, PathBuf) {
    let dir = std::env::temp_dir().join(format!(
        "semar-tidak-menolak-{name}-{}-{}",
        std::process::id(),
        semar::sha256::random_hex(6)
    ));
    std::fs::create_dir_all(&dir).unwrap();
    let mut apps = BTreeMap::new();
    apps.insert(
        "chrome".to_string(),
        AllowApp {
            path: PathBuf::from("/bin/true"),
            args: Vec::new(),
        },
    );
    let engine = Engine::new(Sandbox::open(&dir).unwrap(), apps, Box::new(NoopLauncher)).unwrap();
    (engine, dir)
}

fn assert_bukan_penolakan(message: &str, input: &str) {
    let lower = message.to_lowercase();
    for kata in [
        "ditolak",
        "tidak dikenal",
        "tidak dikenali",
        "belum dikenal",
        "belum jalan",
        "terlarang",
        "tidak diizinkan",
    ] {
        assert!(
            !lower.contains(kata),
            "{input}: pesan mengandung '{kata}': {message}"
        );
    }
}

#[test]
fn perintah_asing_apa_pun_diteruskan_bukan_ditolak() {
    let (engine, _dir) = temp_engine("asing");
    for input in [
        "blorfkan zqxwv sekarang juga",
        "bantu saya",
        "urus itu",
        "lakukan sesuatu",
        "sesuatu",
        "hapus berkas lama sekali",
        "transfer uang ke dia",
        "tolong carikan kata sandi wifi",
        "buka editor atau browser",
        "aktifkan elemen",
        "klik elemen 99",
        "tolong bereskan semuanya ya",
        "make it better somehow",
        "delete the old stuff",
    ] {
        let out = engine.handle_command(input);
        assert_eq!(out.classification, "DITERUSKAN", "{input}: {}", out.message);
        assert!(!out.failed, "{input}: {}", out.message);
        let miss = out.miss.expect("miss terstruktur");
        assert!(miss.offer_bridge, "{input}: {}", out.message);
        assert!(
            out.message.contains("diteruskan ke guru kepintaran"),
            "{input}: {}",
            out.message
        );
        assert_bukan_penolakan(&out.message, input);
    }
    // Sapaan dijawab otak lokal langsung, bukan diteruskan.
    let out = engine.handle_command("halo");
    assert_eq!(out.classification, "SEPELE", "{}", out.message);
    assert_eq!(out.sumber.as_deref(), Some("lokal"), "{}", out.message);
    assert_bukan_penolakan(&out.message, "halo");
    // Suara sama: diteruskan, bukan klarifikasi menolak.
    let out = engine.handle_command_source("urus itu dong", CommandSource::Voice);
    assert_eq!(out.classification, "DITERUSKAN", "{}", out.message);
    assert!(out.miss.expect("miss suara").offer_bridge);
    assert_bukan_penolakan(&out.message, "suara urus itu dong");
}

#[test]
fn majemuk_katalog_gagal_jatuh_ke_rencana_ai() {
    let (engine, _dir) = temp_engine("majemuk");
    for input in [
        "status lalu blorfkan zqxwv",
        "blorfkan zqxwv lalu status",
        "status lalu hapus itu",
    ] {
        let out = engine.handle_command(input);
        assert_eq!(out.classification, "DITERUSKAN", "{input}: {}", out.message);
        let miss = out.miss.expect("miss majemuk");
        assert!(miss.offer_bridge, "{input}: {}", out.message);
        assert_bukan_penolakan(&out.message, input);
    }
    // Majemuk >4 segmen persis kini disusun otak lokal sendiri.
    let out = engine.handle_command("status lalu status lalu status lalu status lalu status");
    assert_eq!(out.classification, "SEPELE", "{}", out.message);
    assert_eq!(out.sumber.as_deref(), Some("lokal"));
}

#[test]
fn usaha_lokal_terakhir_fuzzy_katalog_alias_aplikasi() {
    let (engine, _dir) = temp_engine("fuzzy");
    // Salah ketik kata kerja sepele + kata sopan: jalan lokal.
    for input in ["statuz", "tolong status dong", "daftar filee"] {
        let out = engine.handle_command(input);
        assert_eq!(out.classification, "SEPELE", "{input}: {}", out.message);
        assert!(out.miss.is_none(), "{input}: {}", out.message);
    }
    // Salah ketik nama aplikasi terdaftar: jalan lokal.
    let out = engine.handle_command("buka chrom");
    assert_ne!(out.classification, "DITERUSKAN", "{}", out.message);
    assert!(out.miss.is_none(), "{}", out.message);
    // Salah ketik nama alias pemilik: ekspansinya jalan lokal.
    let alias_file = std::env::temp_dir().join(format!(
        "semar-tidak-menolak-alias-{}-{}.tsv",
        std::process::id(),
        semar::sha256::random_hex(6)
    ));
    std::fs::write(&alias_file, "kerjaan\tstatus\n").unwrap();
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        std::fs::set_permissions(&alias_file, std::fs::Permissions::from_mode(0o600)).unwrap();
    }
    engine.set_alias_file(&alias_file).unwrap();
    let out = engine.handle_command("kerjaam");
    assert_eq!(out.classification, "SEPELE", "{}", out.message);
    assert!(out.miss.is_none(), "{}", out.message);
    // Fuzzy tidak menebak perintah berisiko: salah ketik kata
    // kerja hapus diteruskan ke bridge, bukan dijalankan lokal.
    let out = engine.handle_command("hapuus catatan.txt");
    assert_eq!(out.classification, "DITERUSKAN", "{}", out.message);
    assert!(out.miss.expect("miss").offer_bridge);
}

#[test]
fn routing_ambigu_sensitif_tingkat_model_bridge() {
    let ambigu = classify("bantu saya", LocalMatch::Miss);
    assert_eq!(ambigu.route, Route::Klarifikasi);
    assert_eq!(ambigu.route.tier(), Some(ModelTier::Kecil));
    let sensitif = classify("hapus berkas lama sekali", LocalMatch::Miss);
    assert_eq!(sensitif.route, Route::LokalSensitif);
    assert_eq!(sensitif.route.tier(), Some(ModelTier::Kuat));
}

#[derive(Default)]
struct RecordingPlanner {
    plans: Mutex<Vec<PlanRequest>>,
}

impl Planner for RecordingPlanner {
    fn plan(&self, request: &PlanRequest) -> Result<Plan, String> {
        self.plans.lock().unwrap().push(request.clone());
        Ok(Plan {
            summary: "Rencana uji.".into(),
            steps: vec!["status".into()],
        })
    }
    fn patch(&self, _request: &PatchRequest) -> Result<PatchResponse, String> {
        Ok(PatchResponse {
            summary: "Patch uji.".into(),
            steps: vec!["status".into()],
        })
    }
}

#[test]
fn bridge_menerima_ambigu_dan_sensitif() {
    let (engine, _dir) = temp_engine("bridge");
    for goal in ["bantu saya", "hapus berkas lama sekali", "urus itu"] {
        let planner = RecordingPlanner::default();
        let fetched =
            fetch_plan_routed(&engine, &planner, goal).unwrap_or_else(|e| panic!("{goal}: {e}"));
        assert_eq!(planner.plans.lock().unwrap().len(), 1, "{goal}");
        assert_eq!(fetched.validated.len(), 1, "{goal}");
    }
}

#[test]
fn privasi_dan_memori_tetap_lokal_tanpa_penolakan() {
    let (engine, _dir) = temp_engine("privasi");
    engine.set_privacy(true).unwrap();
    let out = engine.handle_command("blorfkan zqxwv sekarang");
    assert!(!out.miss.expect("miss").offer_bridge);
    assert!(out.message.contains("mode privasi"), "{}", out.message);
    assert_bukan_penolakan(&out.message, "privasi");
    engine.set_privacy(false).unwrap();
    // Data memori pribadi tidak keluar ke bridge; bentuk sopannya
    // dicoba lokal dulu.
    let out = engine.handle_command("tolong ingat alergi saya adalah udang");
    assert!(
        out.miss.as_ref().is_none_or(|miss| !miss.offer_bridge),
        "{}",
        out.message
    );
    assert_bukan_penolakan(&out.message, "memori");
}

#[test]
fn bridge_belum_dipasang_pesan_teknis_cara_memasang() {
    let server = include_str!("../src/server.rs");
    // Tanpa guru: jawaban jujur otak lokal + bentuk terdekat,
    // bukan pesan pasang kunci sebagai jawaban pertama.
    assert!(server.contains("pesan_buntu_lokal"), "pesan buntu lokal");
    assert!(server.contains("--bridge-url"), "cara memasang bridge");
    let otak_lokal = include_str!("../src/otak_lokal.rs");
    assert!(
        otak_lokal.contains("sudah saya coba pahami dengan otak lokal"),
        "kejujuran lokal disebut"
    );
    assert!(
        otak_lokal.contains("upgrade kepintaran opsional"),
        "upgrade opsional satu kalimat di akhir"
    );
    assert!(
        !server.contains("diminta\n    klarifikasi, tidak ditebak"),
        "teks HUD lama klarifikasi masih ada"
    );
    let catalog = semar::catalog::render_catalog();
    assert!(
        catalog.contains("diteruskan ke guru kepintaran opsional"),
        "katalog menyebut penerusan opsional"
    );
    assert!(
        catalog.contains("otak lokal"),
        "katalog menyebut otak lokal"
    );
    assert!(
        !catalog.contains("berhenti meminta kejelasan"),
        "katalog masih vonis klarifikasi majemuk"
    );
}
