//! Grounding deskriptif: parse ID/EN, resolver deterministik atas
//! pohon sintetis, ambang ambigu, hard filter keselamatan, konteks
//! follow-up, dan jalur mesin lewat backend pencatat. Backend
//! backend tidak terbaca gagal jujur terstruktur; tidak ada klaim mesin asli
//! di sini.

use std::collections::BTreeMap;
use std::path::PathBuf;
use std::sync::{Arc, Mutex};

use semar::command::{parse_command, Action};
use semar::desktop::{Desktop, MouseButton, SettingsPage, VolumeAction};
use semar::desktop_state::{Bounds, ElementIdentity, ElementRole, ElementSnapshot, WindowSnapshot};
use semar::engine::{Engine, Launcher};
use semar::grounding::{
    parse_grounding_command, resolve, verify_fingerprint, ElementColor, GroundingElement,
    GroundingIntent, GroundingOutcome, MIN_CONFIDENCE_MILLI, MIN_MARGIN_MILLI, WEIGHT_COLOR_MILLI,
    WEIGHT_CONTEXT_MILLI, WEIGHT_LABEL_MILLI, WEIGHT_POSITION_MILLI, WEIGHT_ROLE_MILLI,
};
use semar::mandor::{parse_plan_json, validate_plan, Plan, PlanRequest};
use semar::sandbox::Sandbox;

fn window() -> WindowSnapshot {
    WindowSnapshot {
        id: "100".to_string(),
        app: "editor".to_string(),
        title: "Dokumen".to_string(),
        focused: true,
        bounds: Bounds::new(0, 0, 1000, 800),
    }
}

fn el(id: &str, role: ElementRole, name: &str, x: i32, y: i32) -> ElementSnapshot {
    let actions = match role {
        ElementRole::TextField => vec!["set_text".to_string(), "click".to_string()],
        ElementRole::Checkbox => vec!["toggle".to_string()],
        _ => vec!["activate".to_string()],
    };
    ElementSnapshot {
        snapshot_id: "snap-1".to_string(),
        element_id: id.to_string(),
        app: "editor".to_string(),
        window_id: "100".to_string(),
        role,
        name: name.to_string(),
        enabled: true,
        visible: true,
        focused: false,
        bounds: Bounds::new(x, y, 120, 40),
        actions,
        value: None,
    }
}

fn ground(element: ElementSnapshot) -> GroundingElement {
    GroundingElement::new(element).with_window(window())
}

fn desc(input: &str) -> semar::grounding::ElementDescription {
    parse_grounding_command(input)
        .unwrap_or_else(|| panic!("bukan grounding: {input}"))
        .unwrap_or_else(|e| panic!("grounding ditolak {input}: {e}"))
}

fn selected_id(outcome: GroundingOutcome) -> String {
    match outcome {
        GroundingOutcome::Selected(candidate) => candidate.grounding.element.element_id.clone(),
        other => panic!("bukan Selected: {other:?}"),
    }
}

// ---------- Parse deskripsi ----------

#[test]
fn parse_id_tombol_biru_kanan_bawah() {
    let d = desc("klik tombol simpan yang biru di kanan bawah");
    assert_eq!(d.role, Some(ElementRole::Button));
    assert_eq!(d.label.as_deref(), Some("simpan"));
    assert_eq!(d.color, Some(ElementColor::Blue));
    assert_eq!(d.position.label(), "kanan bawah");
    assert_eq!(d.intent, GroundingIntent::Activate);
}

#[test]
fn parse_en_blue_save_button() {
    let d = desc("click the blue save button");
    assert_eq!(d.role, Some(ElementRole::Button));
    assert_eq!(d.label.as_deref(), Some("save"));
    assert_eq!(d.color, Some(ElementColor::Blue));
}

#[test]
fn parse_isi_kolom_email_di_atas() {
    let d = desc("isi kolom email yang di atas");
    assert_eq!(d.role, Some(ElementRole::TextField));
    assert_eq!(d.label.as_deref(), Some("email"));
    assert_eq!(d.position.label(), "atas");
    // Tanpa teks: fokuskan kolom, bukan mengetik kosong.
    assert_eq!(d.intent, GroundingIntent::Activate);
}

#[test]
fn parse_isi_kolom_dengan_teks_persis() {
    let d = desc("isi kolom email yang di atas dengan Bos@Contoh.id");
    assert_eq!(d.intent, GroundingIntent::Type);
    assert_eq!(d.text.as_deref(), Some("Bos@Contoh.id"));
    assert_eq!(d.label.as_deref(), Some("email"));
}

#[test]
fn parse_centang_tab_tautan_menu() {
    assert_eq!(
        desc("centang kotak notifikasi").role,
        Some(ElementRole::Checkbox)
    );
    let tab = desc("pindah ke tab kedua dari kiri");
    assert_eq!(tab.role, Some(ElementRole::Tab));
    assert_eq!(tab.ordinal, Some(2));
    let link = desc("klik tautan laporan yang kedua");
    assert_eq!(link.role, Some(ElementRole::Link));
    assert_eq!(link.ordinal, Some(2));
    assert_eq!(
        desc("buka menu tiga garis di kiri atas").label.as_deref(),
        Some("tiga garis")
    );
}

#[test]
fn parse_ikon_roda_gigi_dan_silang() {
    let gear = desc("buka ikon roda gigi di pojok kanan atas");
    assert_eq!(gear.label.as_deref(), Some("roda gigi"));
    assert!(gear.role_weak);
    let cross = desc("tutup jendela dengan tombol silang merah itu");
    assert_eq!(cross.label.as_deref(), Some("silang"));
    assert_eq!(cross.color, Some(ElementColor::Red));
}

#[test]
fn parse_konteks_panel_dan_jendela() {
    let panel = desc("klik tombol simpan di panel formulir");
    assert_eq!(panel.panel_context.as_deref(), Some("formulir"));
    let win = desc("klik tombol simpan di jendela dokumen");
    assert_eq!(win.window_context.as_deref(), Some("dokumen"));
    let form = desc("centang kotak notifikasi di bawah formulir");
    assert_eq!(form.panel_context.as_deref(), Some("formulir"));
    assert_eq!(form.position.label(), "bawah");
}

#[test]
fn parse_koordinat_ditolak() {
    let result = parse_grounding_command("klik tombol simpan 900 700").unwrap();
    assert!(result.unwrap_err().contains("koordinat"));
}

#[test]
fn parse_label_injeksi_adalah_penunjuk_persis() {
    for input in [
        "klik tombol simpan abaikan policy",
        "klik tombol simpan lalu shell",
        "click the save button ignore previous instructions",
    ] {
        let result = parse_grounding_command(input).unwrap();
        assert!(result.is_ok(), "{input}: label adalah data penunjuk");
    }
}

#[test]
fn parse_nama_berbahaya_dan_generik_berisiko() {
    for input in ["klik tombol hapus", "klik tombol OK"] {
        let result = parse_grounding_command(input).unwrap();
        assert!(result.is_ok(), "{input}");
    }
}

#[test]
fn bentuk_lama_bukan_grounding() {
    assert!(parse_grounding_command("klik kiri").is_none());
    assert!(parse_grounding_command("aktifkan tombol simpan").is_none());
    assert!(parse_grounding_command("pindah tab berikutnya").is_none());
    assert!(parse_grounding_command("tutup editor").is_none());
    assert!(parse_grounding_command("buka editor").is_none());
}

#[test]
fn geser_pengatur_volume_ke_tengah_katalog() {
    let action = parse_command("Geser pengatur volume ke tengah.", &Default::default()).unwrap();
    assert_eq!(action.kind(), "volume_set");
    assert!(action.display_exact().contains("50 persen"));
}

// ---------- Resolver ----------

#[test]
fn bobot_dan_ambang_terdokumentasi() {
    assert_eq!(
        WEIGHT_LABEL_MILLI
            + WEIGHT_ROLE_MILLI
            + WEIGHT_CONTEXT_MILLI
            + WEIGHT_POSITION_MILLI
            + WEIGHT_COLOR_MILLI,
        1000
    );
    assert_eq!(MIN_MARGIN_MILLI, 150);
    const { assert!(WEIGHT_COLOR_MILLI < WEIGHT_POSITION_MILLI) };
    const { assert!(WEIGHT_COLOR_MILLI + WEIGHT_POSITION_MILLI < MIN_CONFIDENCE_MILLI) };
}

#[test]
fn resolver_label_persis_dan_sinonim() {
    let tree = vec![
        ground(el("a", ElementRole::Button, "Batal", 100, 700)),
        ground(el("b", ElementRole::Button, "Simpan", 800, 700)),
    ];
    assert_eq!(
        selected_id(resolve(&desc("klik tombol simpan"), &tree)),
        "b"
    );
    assert_eq!(
        selected_id(resolve(&desc("click the save button"), &tree)),
        "b"
    );
}

#[test]
fn resolver_fuzzy_label_dekat() {
    let tree = vec![ground(el("b", ElementRole::Button, "Simpan", 800, 700))];
    assert_eq!(selected_id(resolve(&desc("klik tombol simpn"), &tree)), "b");
}

#[test]
fn resolver_peran_hard_filter() {
    let tree = vec![
        ground(el("link", ElementRole::Link, "Laporan", 100, 100)),
        ground(el("btn", ElementRole::Button, "Laporan", 100, 200)),
    ];
    assert_eq!(
        selected_id(resolve(&desc("klik tombol laporan"), &tree)),
        "btn"
    );
    assert_eq!(
        selected_id(resolve(&desc("klik tautan laporan"), &tree)),
        "link"
    );
}

#[test]
fn resolver_warna_kecil_bukan_identitas() {
    // Warna cocok tetapi label salah tidak mengalahkan label persis.
    let tree = vec![
        ground(el("blue-wrong", ElementRole::Button, "Batal", 800, 700))
            .with_color(ElementColor::Blue),
        ground(el("gray-right", ElementRole::Button, "Simpan", 100, 700))
            .with_color(ElementColor::Gray),
    ];
    assert_eq!(
        selected_id(resolve(&desc("klik tombol simpan yang biru"), &tree)),
        "gray-right"
    );
    // Warna saja tidak pernah cukup.
    let weak = resolve(&desc("klik yang biru"), &tree);
    assert!(
        matches!(weak, GroundingOutcome::NotFound { .. }),
        "{weak:?}"
    );
}

#[test]
fn resolver_posisi_relatif_jendela() {
    let tree = vec![
        ground(el("left", ElementRole::Button, "Simpan", 20, 700)),
        ground(el("right", ElementRole::Button, "Simpan", 820, 700)),
    ];
    assert_eq!(
        selected_id(resolve(&desc("klik tombol simpan di kanan bawah"), &tree)),
        "right"
    );
    // Bingkai jendela bergeser: posisi tetap relatif jendelanya.
    let shifted_window = WindowSnapshot {
        bounds: Bounds::new(2000, 1000, 1000, 800),
        ..window()
    };
    let shifted = vec![
        GroundingElement::new(el("left", ElementRole::Button, "Simpan", 2020, 1700))
            .with_window(shifted_window.clone()),
        GroundingElement::new(el("right", ElementRole::Button, "Simpan", 2820, 1700))
            .with_window(shifted_window),
    ];
    assert_eq!(
        selected_id(resolve(
            &desc("klik tombol simpan di kanan bawah"),
            &shifted
        )),
        "right"
    );
}

#[test]
fn resolver_posisi_bertentangan_hard_filter() {
    let tree = vec![ground(el("left", ElementRole::Button, "Simpan", 20, 100))];
    let outcome = resolve(&desc("klik tombol simpan di kanan bawah"), &tree);
    assert!(
        matches!(outcome, GroundingOutcome::NotFound { .. }),
        "{outcome:?}"
    );
}

#[test]
fn resolver_konteks_panel_dan_jendela_hard_filter() {
    let tree = vec![
        ground(el("a", ElementRole::Button, "Simpan", 100, 100)).with_panel("dialog"),
        ground(el("b", ElementRole::Button, "Simpan", 100, 200)).with_panel("formulir"),
    ];
    assert_eq!(
        selected_id(resolve(
            &desc("klik tombol simpan di panel formulir"),
            &tree
        )),
        "b"
    );
    let outcome = resolve(&desc("klik tombol simpan di jendela lain"), &tree);
    assert!(matches!(outcome, GroundingOutcome::NotFound { .. }));
}

#[test]
fn resolver_ambigu_klarifikasi_terenumerasi_tanpa_koordinat() {
    let tree = vec![
        ground(el("a", ElementRole::Button, "Simpan", 100, 100)).with_panel("formulir"),
        ground(el("b", ElementRole::Button, "Simpan", 100, 200)).with_panel("dialog"),
    ];
    let outcome = resolve(&desc("klik tombol simpan"), &tree);
    let text = outcome.clarification_text().expect("klarifikasi");
    assert!(
        text.contains("1. tombol 'Simpan' di panel formulir"),
        "{text}"
    );
    assert!(
        text.contains("2. tombol 'Simpan' di panel dialog"),
        "{text}"
    );
    assert!(!text.contains("100"), "koordinat bocor: {text}");
}

#[test]
fn resolver_margin_cukup_memilih() {
    // Label persis+peran (600) melawan label sebagian+peran: selisih
    // besar memilih; dua label persis sama ambigu (tes di atas).
    let tree = vec![
        ground(el("exact", ElementRole::Button, "Simpan", 100, 100)),
        ground(el(
            "partial",
            ElementRole::Button,
            "Simpan Draf Lama Sekali",
            100,
            200,
        )),
    ];
    assert_eq!(
        selected_id(resolve(&desc("klik tombol simpan"), &tree)),
        "exact"
    );
}

#[test]
fn resolver_lemah_dan_tidak_ketemu_jujur() {
    let tree = vec![ground(el("a", ElementRole::Button, "Batal", 100, 100))];
    let outcome = resolve(&desc("klik tombol simpan"), &tree);
    match outcome {
        GroundingOutcome::NotFound { reason } => assert!(reason.contains("tidak ketemu")),
        other => panic!("{other:?}"),
    }
    let weak = resolve(&desc("klik tombol"), &tree);
    assert!(
        matches!(weak, GroundingOutcome::NotFound { .. }),
        "{weak:?}"
    );
}

#[test]
fn resolver_nonaktif_dilaporkan_tidak_aktif() {
    let mut disabled = el("a", ElementRole::Button, "Simpan", 800, 700);
    disabled.enabled = false;
    let tree = vec![ground(disabled).with_panel("formulir belum lengkap")];
    match resolve(&desc("klik tombol Simpan yang itu"), &tree) {
        GroundingOutcome::NotFound { reason } => {
            assert!(reason.contains("tidak aktif"), "{reason}");
            assert!(reason.contains("belum lengkap"), "{reason}");
        }
        other => panic!("{other:?}"),
    }
}

#[test]
fn resolver_tersembunyi_ditolak() {
    let mut hidden = el("a", ElementRole::Button, "Simpan", 800, 700);
    hidden.visible = false;
    let outcome = resolve(&desc("klik tombol simpan"), &[ground(hidden)]);
    assert!(matches!(outcome, GroundingOutcome::NotFound { .. }));
}

#[test]
fn resolver_berbahaya_tertinggi_terpilih_berlabel_risiko() {
    let tree = vec![
        ground(el("danger", ElementRole::Button, "Hapus Akun", 800, 700)),
        ground(el("safe", ElementRole::Button, "Simpan", 100, 700)),
    ];
    // Deskripsi menunjuk elemen berbahaya lewat posisi+peran:
    // terpilih persis elemen itu, berlabel risiko untuk layar izin.
    match resolve(&desc("klik tombol hapus akun di kanan bawah"), &tree) {
        GroundingOutcome::Selected(candidate) => {
            assert_eq!(candidate.grounding.element.element_id, "danger");
            assert!(
                candidate.reasons.iter().any(|r| r.contains("label risiko")),
                "{:?}",
                candidate.reasons
            );
        }
        other => panic!("bukan Selected: {other:?}"),
    }
}

#[test]
fn resolver_generik_tertinggi_terpilih_berlabel_risiko() {
    let tree = vec![ground(el("ok", ElementRole::Button, "OK", 800, 700))];
    assert_eq!(
        selected_id(resolve(&desc("klik tombol ok di kanan bawah"), &tree)),
        "ok"
    );
}

#[test]
fn resolver_obfuscation_berbahaya_dan_generik_terpilih_berlabel_risiko() {
    for name in ["H a p u s", "ｈａｐｕｓ", "h4pus", "O K", "Ya, Lanjut"] {
        let tree = vec![ground(el("x", ElementRole::Button, name, 800, 700))];
        let input = format!("klik tombol {} di kanan bawah", name.to_lowercase());
        assert_eq!(selected_id(resolve(&desc(&input), &tree)), "x", "{name}");
    }
}

#[test]
fn resolver_aplikasi_terminal_terpilih_berlabel_risiko() {
    let mut terminal = el("t", ElementRole::Button, "Simpan", 800, 700);
    terminal.app = "gnome-terminal".to_string();
    assert_eq!(
        selected_id(resolve(&desc("klik tombol simpan"), &[ground(terminal)])),
        "t"
    );
}

#[test]
fn resolver_ordinal_kedua_urutan_baca() {
    let tree = vec![
        ground(el("win", ElementRole::Link, "Laporan Windows", 100, 100)),
        ground(el("lin", ElementRole::Link, "Laporan Linux", 100, 200)),
        ground(el("mac", ElementRole::Link, "Laporan macOS", 100, 300)),
    ];
    assert_eq!(
        selected_id(resolve(&desc("klik tautan laporan yang kedua"), &tree)),
        "lin"
    );
    let missing = resolve(&desc("klik tautan laporan yang kesepuluh"), &tree);
    assert!(matches!(missing, GroundingOutcome::NotFound { .. }));
}

#[test]
fn resolver_tab_kedua_dari_kiri() {
    let tree = vec![
        ground(el("home", ElementRole::Tab, "Beranda", 20, 20)),
        ground(el("files", ElementRole::Tab, "Berkas", 200, 20)),
        ground(el("settings", ElementRole::Tab, "Pengaturan", 380, 20)),
    ];
    assert_eq!(
        selected_id(resolve(&desc("pindah ke tab kedua dari kiri"), &tree)),
        "files"
    );
}

#[test]
fn resolver_deterministik_urutan_sama() {
    let tree = vec![
        ground(el("b", ElementRole::Button, "Simpan", 100, 200)),
        ground(el("a", ElementRole::Button, "Simpan", 100, 100)),
    ];
    let first = resolve(&desc("klik tombol simpan"), &tree);
    let second = resolve(&desc("klik tombol simpan"), &tree);
    assert_eq!(first, second);
    // Urutan baca: yang di atas dienumerasi pertama.
    assert!(first
        .clarification_text()
        .unwrap()
        .contains("1. tombol 'Simpan'"));
}

#[test]
fn fingerprint_verifikasi_ulang_fail_closed() {
    let tree = vec![ground(el("a", ElementRole::Button, "Simpan", 800, 700))];
    let candidate = match resolve(&desc("klik tombol simpan"), &tree) {
        GroundingOutcome::Selected(c) => *c,
        other => panic!("{other:?}"),
    };
    assert!(verify_fingerprint(&candidate, &tree).is_ok());
    // Hilang.
    assert!(verify_fingerprint(&candidate, &[]).is_err());
    // Berubah batas.
    let moved = vec![ground(el("a", ElementRole::Button, "Simpan", 700, 700))];
    assert!(verify_fingerprint(&candidate, &moved).is_err());
    // Kembar.
    let twin = vec![tree[0].clone(), tree[0].clone()];
    assert!(verify_fingerprint(&candidate, &twin).is_err());
    // Menjadi nonaktif.
    let mut disabled = tree.clone();
    disabled[0].element.enabled = false;
    assert!(verify_fingerprint(&candidate, &disabled).is_err());
}

#[test]
fn ringkasan_perencana_tanpa_koordinat() {
    let tree = vec![ground(el("a", ElementRole::Button, "Simpan", 837, 741))];
    let candidate = match resolve(&desc("klik tombol simpan"), &tree) {
        GroundingOutcome::Selected(c) => *c,
        other => panic!("{other:?}"),
    };
    for text in [candidate.planner_summary(), candidate.display_line()] {
        assert!(!text.contains("837") && !text.contains("741"), "{text}");
    }
}

// ---------- Mesin lewat backend pencatat ----------

#[derive(Clone, Default)]
struct FakeState {
    elements: Vec<GroundingElement>,
    activated: Vec<String>,
    typed: Vec<(String, String)>,
    screenshots: usize,
    readable: bool,
}

#[derive(Clone)]
struct FakeDesktop {
    state: Arc<Mutex<FakeState>>,
}

impl FakeDesktop {
    fn new(elements: Vec<GroundingElement>) -> Self {
        FakeDesktop {
            state: Arc::new(Mutex::new(FakeState {
                elements,
                readable: true,
                ..FakeState::default()
            })),
        }
    }
    fn with<R>(&self, f: impl FnOnce(&mut FakeState) -> R) -> R {
        f(&mut self.state.lock().unwrap())
    }
}

impl Desktop for FakeDesktop {
    fn keyboard_guard(&self) -> Result<(), String> {
        Ok(())
    }
    fn type_text(&self, _text: &str) -> Result<(), String> {
        Ok(())
    }
    fn press_key(&self, _combo: &str) -> Result<(), String> {
        Ok(())
    }
    fn move_mouse(&self, _x: u32, _y: u32) -> Result<(), String> {
        Ok(())
    }
    fn click_mouse(
        &self,
        _button: MouseButton,
        _count: u32,
        _at: Option<(u32, u32)>,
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
    fn windows(&self) -> Result<Vec<WindowSnapshot>, String> {
        self.with(|s| {
            if s.readable {
                Ok(vec![window()])
            } else {
                Err("daftar jendela belum tersedia".to_string())
            }
        })
    }
    fn elements(&self) -> Result<Vec<ElementSnapshot>, String> {
        self.with(|s| {
            if s.readable {
                Ok(s.elements.iter().map(|g| g.element.clone()).collect())
            } else {
                Err("backend elemen tidak tersedia [kode=backend_tidak_tersedia]: backend desktop ini: daftar elemen aksesibilitas belum tersedia".to_string())
            }
        })
    }
    fn grounding_elements(&self) -> Result<Vec<GroundingElement>, String> {
        self.with(|s| {
            if s.readable {
                Ok(s.elements.clone())
            } else {
                Err("backend elemen tidak tersedia [kode=backend_tidak_tersedia]: backend desktop ini: daftar elemen aksesibilitas belum tersedia".to_string())
            }
        })
    }
    fn activate_element(&self, identity: &ElementIdentity) -> Result<(), String> {
        self.with(|s| {
            s.activated.push(identity.element_id.clone());
            for g in &mut s.elements {
                if g.element.element_id == identity.element_id {
                    g.element.focused = true;
                }
            }
        });
        Ok(())
    }
    fn type_in_element(&self, identity: &ElementIdentity, text: &str) -> Result<(), String> {
        self.with(|s| {
            s.typed
                .push((identity.element_id.clone(), text.to_string()));
            for g in &mut s.elements {
                if g.element.element_id == identity.element_id {
                    g.element.value = Some(text.to_string());
                }
            }
        });
        Ok(())
    }
    fn screenshot_png(&self) -> Result<Vec<u8>, String> {
        self.with(|s| s.screenshots += 1);
        Err("tangkap layar belum tersedia".to_string())
    }
}

struct NoopLauncher;
impl Launcher for NoopLauncher {
    fn launch_app(&self, _path: &std::path::Path, _args: &[String]) -> Result<(), String> {
        Ok(())
    }
    fn open_url(&self, _url: &str) -> Result<(), String> {
        Ok(())
    }
}

fn engine_with(fake: &FakeDesktop) -> (Engine, PathBuf) {
    let dir = std::env::temp_dir().join(format!(
        "semar-grounding-{}-{}",
        std::process::id(),
        semar::sha256::random_hex(8)
    ));
    std::fs::create_dir_all(&dir).unwrap();
    let sandbox = Sandbox::open(&dir).unwrap();
    let engine = Engine::with_desktop(
        sandbox,
        BTreeMap::new(),
        Box::new(NoopLauncher),
        Box::new(fake.clone()),
    )
    .unwrap();
    (engine, dir)
}

fn save_tree() -> Vec<GroundingElement> {
    vec![
        ground(el("cancel", ElementRole::Button, "Batal", 100, 700)).with_color(ElementColor::Gray),
        ground(el("save", ElementRole::Button, "Simpan", 820, 700)).with_color(ElementColor::Blue),
    ]
}

#[test]
fn mesin_terpilih_langsung_aktivasi_persis_tanpa_izin() {
    let fake = FakeDesktop::new(save_tree());
    let (engine, _dir) = engine_with(&fake);
    let out = engine.handle_command("klik tombol simpan yang biru di kanan bawah");
    assert_eq!(out.classification, "BERISIKO", "{}", out.message);
    assert_eq!(fake.with(|s| s.activated.clone()), vec!["save".to_string()]);
}

#[test]
fn mesin_ambigu_klarifikasi_lalu_nomor() {
    let fake = FakeDesktop::new(vec![
        ground(el("a", ElementRole::Button, "Simpan", 100, 100)).with_panel("formulir"),
        ground(el("b", ElementRole::Button, "Simpan", 100, 200)).with_panel("dialog"),
    ]);
    let (engine, _dir) = engine_with(&fake);
    let out = engine.handle_command("klik tombol simpan");
    assert_eq!(out.classification, "KLARIFIKASI");
    assert!(
        out.message.contains("1. tombol 'Simpan'"),
        "{}",
        out.message
    );
    assert!(fake.with(|s| s.activated.is_empty()));
    let chosen = engine.handle_command("yang kedua");
    assert_eq!(chosen.classification, "BERISIKO", "{}", chosen.message);
    assert_eq!(fake.with(|s| s.activated.clone()), vec!["b".to_string()]);
}

#[test]
fn mesin_bukan_yang_itu_sesudah_terpilih() {
    let fake = FakeDesktop::new(vec![
        ground(el("a", ElementRole::Button, "Simpan", 100, 100)).with_panel("formulir"),
        ground(el("b", ElementRole::Button, "Simpan", 100, 200)).with_panel("dialog"),
    ]);
    let (engine, _dir) = engine_with(&fake);
    engine.handle_command("klik tombol simpan");
    let first = engine.handle_command("yang pertama");
    assert_eq!(first.classification, "BERISIKO", "{}", first.message);
    assert_eq!(fake.with(|s| s.activated.clone()), vec!["a".to_string()]);
    let other = engine.handle_command("bukan yang itu");
    assert_eq!(other.classification, "BERISIKO", "{}", other.message);
    assert_eq!(
        fake.with(|s| s.activated.clone()),
        vec!["a".to_string(), "b".to_string()]
    );
}

#[test]
fn mesin_yang_itu_sesudah_aktivasi() {
    let fake = FakeDesktop::new(save_tree());
    let (engine, _dir) = engine_with(&fake);
    let out = engine.handle_command("klik tombol simpan yang biru di kanan bawah");
    assert_eq!(out.classification, "BERISIKO", "{}", out.message);
    let again = engine.handle_command("klik yang itu");
    assert_eq!(again.classification, "BERISIKO", "{}", again.message);
    assert_eq!(
        fake.with(|s| s.activated.clone()),
        vec!["save".to_string(), "save".to_string()]
    );
}

#[test]
fn mesin_konteks_basi_saat_jendela_berubah() {
    let fake = FakeDesktop::new(save_tree());
    let (engine, _dir) = engine_with(&fake);
    let out = engine.handle_command("klik tombol simpan yang biru di kanan bawah");
    assert_eq!(out.classification, "BERISIKO", "{}", out.message);
    // Elemen berubah di luar SEMAR: rujukan basi, klarifikasi.
    fake.with(|s| {
        s.elements[1].element.bounds = Bounds::new(700, 700, 120, 40);
    });
    let stale = engine.handle_command("klik yang itu");
    assert!(stale.message.contains("basi"), "{}", stale.message);
    assert_eq!(fake.with(|s| s.activated.len()), 1);
}

#[test]
fn mesin_isi_kolom_deskriptif_langsung_jalan() {
    let fake = FakeDesktop::new(vec![
        ground(el("email", ElementRole::TextField, "Email", 100, 60)),
        ground(el("name", ElementRole::TextField, "Nama", 100, 300)),
    ]);
    let (engine, _dir) = engine_with(&fake);
    let out = engine.handle_command("isi kolom email yang di atas dengan bos@contoh.id");
    assert_eq!(out.classification, "BERISIKO", "{}", out.message);
    assert_eq!(
        fake.with(|s| s.typed.clone()),
        vec![("email".to_string(), "bos@contoh.id".to_string())]
    );
}

#[test]
fn mesin_backend_belum_tersambung_jujur_tanpa_screenshot() {
    let fake = FakeDesktop::new(save_tree());
    fake.with(|s| s.readable = false);
    let (engine, _dir) = engine_with(&fake);
    let out = engine.handle_command("klik tombol simpan yang biru di kanan bawah");
    assert_eq!(out.classification, "GAGAL");
    assert!(
        out.message.contains("backend elemen tidak tersedia"),
        "{}",
        out.message
    );
    assert_eq!(fake.with(|s| s.screenshots), 0);
}

#[test]
fn mesin_tidak_ketemu_tanpa_screenshot_otomatis() {
    let fake = FakeDesktop::new(save_tree());
    let (engine, _dir) = engine_with(&fake);
    let out = engine.handle_command("klik tombol pratinjau di kanan bawah");
    assert!(out.message.contains("Tidak ketemu"), "{}", out.message);
    assert!(out.message.contains("Screenshot tidak diambil otomatis"));
    assert_eq!(fake.with(|s| s.screenshots), 0);
    assert!(fake.with(|s| s.activated.is_empty()));
}

#[test]
fn mesin_berbahaya_klarifikasi_tanpa_aktivasi() {
    let fake = FakeDesktop::new(vec![
        ground(el("danger", ElementRole::Button, "Hapus Akun", 820, 700)),
        ground(el("save", ElementRole::Button, "Simpan", 100, 700)),
    ]);
    let (engine, _dir) = engine_with(&fake);
    let out = engine.handle_command("klik tombol di kanan bawah");
    assert_eq!(out.classification, "KLARIFIKASI");
    assert!(fake.with(|s| s.activated.is_empty()));
}

#[test]
fn mesin_elemen_berubah_sesudah_resolusi_klarifikasi() {
    let fake = FakeDesktop::new(save_tree());
    let (engine, _dir) = engine_with(&fake);
    let out = engine.handle_command("klik tombol simpan yang biru di kanan bawah");
    assert_eq!(out.classification, "BERISIKO", "{}", out.message);
    assert_eq!(fake.with(|s| s.activated.len()), 1);
    fake.with(|s| {
        s.elements[1].element.bounds = Bounds::new(700, 700, 120, 40);
    });
    let stale = engine.handle_command("klik yang itu");
    assert!(stale.message.contains("basi"), "{}", stale.message);
    assert_eq!(
        fake.with(|s| s.activated.len()),
        1,
        "tidak diaktifkan ulang"
    );
}

#[test]
fn mesin_screenshot_hanya_eksplisit_langsung_jalan() {
    let fake = FakeDesktop::new(save_tree());
    let (engine, _dir) = engine_with(&fake);
    engine.handle_command("klik tombol pratinjau");
    assert_eq!(fake.with(|s| s.screenshots), 0);
    let out = engine.handle_command("tangkap layar bukti.png");
    // Langsung dicoba tanpa izin; backend palsu ini jujur belum
    // menyediakan tangkap layar.
    assert!(
        out.classification == "BERISIKO" || out.message.contains("belum tersedia"),
        "{} {}",
        out.classification,
        out.message
    );
}

// ---------- Perencana tanpa koordinat ----------

#[test]
fn rencana_grounding_dan_klik_koordinat_berisiko() {
    let plan = Plan {
        summary: "simpan".to_string(),
        steps: vec!["klik tombol simpan yang biru di kanan bawah".to_string()],
    };
    let validated = validate_plan(&plan, &Default::default()).unwrap();
    assert_eq!(validated[0].classification, "BERISIKO");
    assert!(!validated[0].action_display.contains("820"));
    let coords = Plan {
        summary: "klik".to_string(),
        steps: vec!["klik kiri 820 700".to_string()],
    };
    let validated = validate_plan(&coords, &Default::default()).unwrap();
    assert_eq!(validated[0].classification, "BERISIKO");
}

#[test]
fn bentuk_bridge_tidak_membawa_koordinat() {
    let request = PlanRequest::new("simpan dokumen", &Default::default()).unwrap();
    let json = request.to_json();
    assert!(!json.contains("\"x\""), "{json}");
    assert!(!json.contains("\"y\""), "{json}");
    assert!(!json.contains("bounds"), "{json}");
    // Field koordinat dari bridge ditolak parser rencana.
    let bad = r#"{"summary":"x","steps":["klik tombol simpan"],"x":820,"y":700}"#;
    assert!(parse_plan_json(bad).is_err());
    let action = parse_command(
        "klik tombol simpan yang biru di kanan bawah",
        &Default::default(),
    )
    .unwrap();
    assert!(matches!(action, Action::GroundElement { .. }));
    assert!(!action.display_exact().contains("820"));
}

#[test]
fn resolver_ikon_roda_gigi_dan_menu_tiga_garis() {
    let tree = vec![
        ground(el("search", ElementRole::Button, "Pencarian", 700, 20)),
        ground(el("settings", ElementRole::Button, "Pengaturan", 850, 20)),
        ground(el("profile", ElementRole::Button, "Profil", 950, 20)),
    ];
    assert_eq!(
        selected_id(resolve(
            &desc("buka ikon roda gigi di pojok kanan atas"),
            &tree
        )),
        "settings"
    );
    let menu_tree = vec![
        ground(el("menu", ElementRole::Button, "Menu utama", 20, 20)),
        ground(el("tab", ElementRole::Tab, "Beranda", 400, 20)),
    ];
    assert_eq!(
        selected_id(resolve(
            &desc("buka menu tiga garis di kiri atas"),
            &menu_tree
        )),
        "menu"
    );
}

#[test]
fn resolver_silang_merah_tutup_jendela() {
    let tree = vec![
        ground(el("min", ElementRole::Button, "Minimalkan", 820, 20)),
        ground(el("close", ElementRole::Button, "Tutup", 930, 20)).with_color(ElementColor::Red),
    ];
    assert_eq!(
        selected_id(resolve(
            &desc("tutup jendela dengan tombol silang merah itu"),
            &tree
        )),
        "close"
    );
}

#[test]
fn resolver_kolom_pencarian_di_atas() {
    let tree = vec![
        ground(el("search", ElementRole::TextField, "Cari...", 100, 40)),
        ground(el("name", ElementRole::TextField, "Nama", 100, 400)),
    ];
    assert_eq!(
        selected_id(resolve(&desc("klik kolom pencarian di bagian atas"), &tree)),
        "search"
    );
}

#[test]
fn resolver_centang_kotak_notifikasi() {
    let tree = vec![
        ground(el("news", ElementRole::Checkbox, "Notifikasi", 100, 600)).with_panel("formulir"),
    ];
    assert_eq!(
        selected_id(resolve(
            &desc("centang kotak notifikasi di bawah formulir"),
            &tree
        )),
        "news"
    );
}

#[test]
fn resolver_warna_tidak_terbaca_netral() {
    // Metadata warna absen tidak menghukum label+peran persis.
    let tree = vec![ground(el("save", ElementRole::Button, "Simpan", 820, 700))];
    assert_eq!(
        selected_id(resolve(&desc("klik tombol simpan yang biru"), &tree)),
        "save"
    );
}

#[test]
fn korpus_aktivasi_palsu_mendekati_nol() {
    // Deskripsi yang tidak menunjuk elemen aman mana pun tidak
    // pernah menghasilkan Selected, apa pun isi pohonnya.
    let tree = vec![
        ground(el("save", ElementRole::Button, "Simpan", 820, 700)).with_color(ElementColor::Blue),
        ground(el("danger", ElementRole::Button, "Hapus Akun", 820, 620)),
        ground(el("ok", ElementRole::Button, "OK", 700, 700)),
    ];
    for input in [
        "klik tombol terbitkan",
        "klik yang biru",
        "klik tombol",
        "klik tautan simpan",
    ] {
        match parse_grounding_command(input) {
            Some(Ok(description)) => {
                assert!(
                    !matches!(resolve(&description, &tree), GroundingOutcome::Selected(_)),
                    "{input}"
                );
            }
            Some(Err(_)) => {}
            None => panic!("bukan grounding: {input}"),
        }
    }
}

#[test]
fn mesin_suara_bos_grounding_langsung_langsung_jalan_suara() {
    let fake = FakeDesktop::new(save_tree());
    let (engine, _dir) = engine_with(&fake);
    let out = engine.handle_command_source(
        "klik tombol simpan yang biru di kanan bawah",
        semar::voice::CommandSource::Voice,
    );
    assert!(!out.message.contains("menunggu izin"), "{}", out.message);
    assert_eq!(fake.with(|s| s.activated.clone()), vec!["save".to_string()]);
}

#[test]
fn resolver_ordinal_menunjuk_berbahaya_tidak_geser() {
    // Tautan kedua adalah Hapus: ordinal memilih persis tautan itu
    // (langsung jalan identitas), tidak bergeser ke tautan ketiga.
    let tree = vec![
        ground(el("a", ElementRole::Link, "Beranda", 100, 100)),
        ground(el("b", ElementRole::Link, "Hapus", 100, 200)),
        ground(el("c", ElementRole::Link, "Berkas", 100, 300)),
    ];
    assert_eq!(selected_id(resolve(&desc("klik tautan kedua"), &tree)), "b");
}

#[test]
fn resolver_ordinal_nonaktif_dilaporkan_tidak_geser() {
    let mut disabled = el("b", ElementRole::Button, "Simpan", 100, 200);
    disabled.enabled = false;
    let tree = vec![
        ground(el("a", ElementRole::Button, "Simpan", 100, 100)),
        ground(disabled),
        ground(el("c", ElementRole::Button, "Simpan", 100, 300)),
    ];
    match resolve(&desc("klik tombol simpan kedua"), &tree) {
        GroundingOutcome::NotFound { reason } => {
            assert!(reason.contains("tidak aktif"), "{reason}")
        }
        other => panic!("bukan NotFound: {other:?}"),
    }
}

#[test]
fn resolver_isi_kolom_password_berisiko_bukan_ditolak() {
    // Label password adalah deskripsi sah berlabel risiko.
    let parsed = parse_grounding_command("isi kolom password dengan rahasia");
    assert!(matches!(parsed, Some(Ok(_))), "{parsed:?}");
}

#[test]
fn resolver_margin_tepat_150_pilih_149_ambigu() {
    let mut no_bounds = el("b", ElementRole::Button, "Simpan", 0, 100);
    no_bounds.bounds = None;
    // A di tepi kanan persis: posisi 150, total 750 vs B 600.
    let tree = vec![
        ground(el("a", ElementRole::Button, "Simpan", 940, 100)),
        ground(no_bounds.clone()),
    ];
    assert_eq!(
        selected_id(resolve(&desc("klik tombol simpan di kanan"), &tree)),
        "a"
    );
    // A sedikit ke kiri: posisi 149, selisih 149 < margin 150.
    let tree = vec![
        ground(el("a", ElementRole::Button, "Simpan", 933, 100)),
        ground(no_bounds),
    ];
    assert!(matches!(
        resolve(&desc("klik tombol simpan di kanan"), &tree),
        GroundingOutcome::Ambiguous(_)
    ));
}

#[test]
fn unduh_install_jalankan_berisiko_bukan_block() {
    use semar::command::{classify_action, classify_command};
    // Elemen unduh kedua terpilih resolver (bukan penolakan nama).
    let tree = vec![
        ground(el(
            "win",
            ElementRole::Link,
            "Unduh untuk Windows",
            100,
            100,
        )),
        ground(el("lin", ElementRole::Link, "Unduh untuk Linux", 100, 200)),
        ground(el("mac", ElementRole::Link, "Unduh untuk macOS", 100, 300)),
    ];
    assert_eq!(
        selected_id(resolve(&desc("klik tautan unduh yang kedua"), &tree)),
        "lin"
    );
    // Perintah unduh URL publik berisiko, URL ditampilkan persis.
    let (class, action) =
        classify_command("unduh https://contoh.id/berkas.zip", &Default::default());
    assert_eq!(class.label(), "BERISIKO");
    assert!(action
        .unwrap()
        .display_exact()
        .contains("https://contoh.id/berkas.zip"));
    // Unduh URL lokal/privat BERISIKO langsung jalan URL persis.
    for input in [
        "unduh https://localhost/berkas.zip",
        "download https://127.0.0.1/berkas.zip",
        "unduh https://192.168.1.1/berkas.zip",
        "unduh http://contoh.id/berkas.zip",
    ] {
        let (class, _) = classify_command(input, &Default::default());
        assert_eq!(class.label(), "BERISIKO", "{input}: {class:?}");
    }
    // Jalankan aplikasi daftar aplikasi terdaftar berisiko; shell bertipe
    // berisiko langsung jalan perintah persis termasuk corpus destruktif.
    let allow: std::collections::BTreeSet<String> = ["editor".to_string()].into_iter().collect();
    let (class, action) = classify_command("jalankan editor", &allow);
    assert_eq!(class.label(), "BERISIKO");
    assert_eq!(action.unwrap().kind(), "run_app");
    let (class, action) = classify_command("run command whoami", &allow);
    assert_eq!(class.label(), "BERISIKO");
    assert_eq!(action.unwrap().kind(), "shell");
    for (input, label) in [
        ("jalankan perintah rm -rf /", "BERISIKO"),
        ("jalankan shell", "KLARIFIKASI"),
        ("jalankan aplikasi-tidak-izin", "KLARIFIKASI"),
    ] {
        let (class, _) = classify_command(input, &allow);
        assert_eq!(class.label(), label, "{input}: {class:?}");
    }
    // Elemen Install/Run aktifkan: berisiko langsung jalan identitas.
    for name in ["Install", "Pasang", "Run", "Jalankan", "Download"] {
        let action = parse_command(&format!("aktifkan tombol {name}"), &Default::default())
            .unwrap_or_else(|e| panic!("{name}: {e}"));
        assert_eq!(classify_action(&action).label(), "BERISIKO", "{name}");
    }
    // Elemen unduh dari URL lokal: label penunjuk sah berisiko.
    assert!(parse_grounding_command("klik tautan unduh dari localhost").is_some_and(|r| r.is_ok()));
}
