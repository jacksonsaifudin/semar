//! Regresi audit grounding: kandidat disetujui terikat sidik jari
//! persisnya (bukan dicari ulang dari peran+nama), URL lokal/privat
//! di nama elemen selalu BLOCK, injeksi di konteks jendela/panel
//! ditolak, dan elemen terlarang yang cocok peran+atribut tanpa
//! label tidak boleh dilewati diam-diam. Unduh URL publik tetap
//! berisiko berizin, bukan BLOCK.

use std::collections::BTreeMap;
use std::path::PathBuf;
use std::sync::{Arc, Mutex};

use semar::desktop::{Desktop, MouseButton, SettingsPage, VolumeAction};
use semar::desktop_state::{
    dangerous_element_name, Bounds, ElementIdentity, ElementRole, ElementSnapshot, WindowSnapshot,
};
use semar::engine::{Engine, Launcher};
use semar::grounding::{
    parse_grounding_command, resolve, ElementColor, ElementDescription, GroundingElement,
    GroundingIntent, GroundingOutcome, PositionHint,
};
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
        ElementRole::TextField => vec!["set_text".to_string()],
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

#[derive(Default)]
struct FakeState {
    elements: Vec<GroundingElement>,
    activated: Vec<String>,
    typed: Vec<(String, String)>,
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
        Ok(vec![window()])
    }
    fn elements(&self) -> Result<Vec<ElementSnapshot>, String> {
        self.with(|s| Ok(s.elements.iter().map(|g| g.element.clone()).collect()))
    }
    fn grounding_elements(&self) -> Result<Vec<GroundingElement>, String> {
        self.with(|s| Ok(s.elements.clone()))
    }
    fn activate_element(&self, identity: &ElementIdentity) -> Result<(), String> {
        self.with(|s| {
            s.activated.push(identity.element_id.clone());
            for g in &mut s.elements {
                if g.element.element_id == identity.element_id {
                    g.element.focused = true;
                    g.element.value = Some("tersimpan".to_string());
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
        "semar-grounding-regresi-{}-{}",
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
        120,
    )
    .unwrap();
    (engine, dir)
}

fn dua_simpan() -> Vec<GroundingElement> {
    vec![
        ground(el("simpan-abu", ElementRole::Button, "Simpan", 100, 100))
            .with_color(ElementColor::Gray)
            .with_panel("formulir"),
        ground(el("simpan-biru", ElementRole::Button, "Simpan", 820, 700))
            .with_color(ElementColor::Blue)
            .with_panel("dialog"),
    ]
}

// ---------- 1. Sidik jari kandidat disetujui ----------

#[test]
fn rencana_dua_tombol_nama_sama_tereksekusi_yang_dipilih() {
    let fake = FakeDesktop::new(dua_simpan());
    let (engine, _dir) = engine_with(&fake);
    let commands = vec!["klik tombol simpan yang biru di kanan bawah".to_string()];
    let report = engine
        .run_plan_observed("uji-dua-simpan", &commands, &mut |_| true)
        .unwrap();
    assert!(report.completed, "{}", report.display());
    assert_eq!(
        fake.with(|s| s.activated.clone()),
        vec!["simpan-biru".to_string()]
    );
}

#[test]
fn rencana_dua_kolom_nama_sama_terketik_yang_dipilih() {
    let fake = FakeDesktop::new(vec![
        ground(el("email-atas", ElementRole::TextField, "Email", 100, 60)),
        ground(el("email-bawah", ElementRole::TextField, "Email", 100, 600)),
    ]);
    let (engine, _dir) = engine_with(&fake);
    let commands = vec!["isi kolom email yang di atas dengan bos@contoh.id".to_string()];
    let report = engine
        .run_plan_observed("uji-dua-email", &commands, &mut |_| true)
        .unwrap();
    assert!(report.completed, "{}", report.display());
    assert_eq!(
        fake.with(|s| s.typed.clone()),
        vec![("email-atas".to_string(), "bos@contoh.id".to_string())]
    );
}

#[test]
fn warna_berubah_sesudah_izin_membatalkan_aktivasi() {
    // Identitas (peran/nama/batas) sama, tetapi kandidat yang
    // disetujui adalah tombol BIRU; warnanya berganti berarti
    // elemen persis yang disetujui sudah tidak ada.
    let fake = FakeDesktop::new(dua_simpan());
    let (engine, _dir) = engine_with(&fake);
    let out = engine.handle_command("klik tombol simpan yang biru di kanan bawah");
    let pending = out.pending.expect("izin menunggu");
    fake.with(|s| {
        s.elements[1].color = Some(ElementColor::Red);
    });
    assert!(engine.approve(&pending.hash).is_err());
    assert!(fake.with(|s| s.activated.is_empty()));
}

#[test]
fn panel_berubah_sesudah_izin_membatalkan_ketik() {
    let fake = FakeDesktop::new(vec![ground(el(
        "email",
        ElementRole::TextField,
        "Email",
        100,
        60,
    ))
    .with_panel("formulir")]);
    let (engine, _dir) = engine_with(&fake);
    let out = engine.handle_command("isi kolom email di panel formulir dengan bos@contoh.id");
    let pending = out.pending.expect("izin ketik");
    fake.with(|s| {
        s.elements[0].panel = Some("dialog".to_string());
    });
    assert!(engine.approve(&pending.hash).is_err());
    assert!(fake.with(|s| s.typed.is_empty()));
}

#[test]
fn judul_jendela_berubah_sesudah_izin_membatalkan_aktivasi() {
    // Konteks visual kandidat yang disetujui termasuk judul
    // jendelanya; judul berganti berarti konteksnya bukan lagi
    // yang dilihat pemilik saat izin diminta.
    let fake = FakeDesktop::new(dua_simpan());
    let (engine, _dir) = engine_with(&fake);
    let out = engine.handle_command("klik tombol simpan yang biru di kanan bawah");
    let pending = out.pending.expect("izin menunggu");
    fake.with(|s| {
        if let Some(window) = &mut s.elements[1].window {
            window.title = "Dokumen lain".to_string();
        }
    });
    assert!(engine.approve(&pending.hash).is_err());
    assert!(fake.with(|s| s.activated.is_empty()));
}

#[test]
fn keadaan_aktif_terlihat_berubah_sesudah_izin_membatalkan() {
    for mutate in [
        (|s: &mut FakeState| s.elements[1].element.enabled = false) as fn(&mut FakeState),
        |s: &mut FakeState| s.elements[1].element.visible = false,
    ] {
        let fake = FakeDesktop::new(dua_simpan());
        let (engine, _dir) = engine_with(&fake);
        let out = engine.handle_command("klik tombol simpan yang biru di kanan bawah");
        let pending = out.pending.expect("izin menunggu");
        fake.with(mutate);
        assert!(engine.approve(&pending.hash).is_err());
        assert!(fake.with(|s| s.activated.is_empty()));
    }
}

#[test]
fn kembaran_persis_muncul_sesudah_izin_membatalkan() {
    let fake = FakeDesktop::new(dua_simpan());
    let (engine, _dir) = engine_with(&fake);
    let out = engine.handle_command("klik tombol simpan yang biru di kanan bawah");
    let pending = out.pending.expect("izin menunggu");
    fake.with(|s| {
        let twin = s.elements[1].clone();
        s.elements.push(twin);
    });
    assert!(engine.approve(&pending.hash).is_err());
    assert!(fake.with(|s| s.activated.is_empty()));
}

#[test]
fn klarifikasi_nomor_dua_nama_sama_tetap_persis() {
    let fake = FakeDesktop::new(dua_simpan());
    let (engine, _dir) = engine_with(&fake);
    let out = engine.handle_command("klik tombol simpan");
    assert!(out.pending.is_none(), "{}", out.message);
    let chosen = engine.handle_command("yang kedua");
    let pending = chosen.pending.expect("izin pilihan kedua");
    // Warna pilihan kedua berubah sesudah izin diminta: batal,
    // tidak beralih ke tombol nama sama yang lain.
    fake.with(|s| {
        s.elements[1].color = Some(ElementColor::Red);
    });
    assert!(engine.approve(&pending.hash).is_err());
    assert!(fake.with(|s| s.activated.is_empty()));
}

// ---------- 2. URL lokal/privat di nama elemen ----------

#[test]
fn url_lokal_privat_di_nama_elemen_selalu_berbahaya() {
    for name in [
        "Unduh dari localhost",
        "Unduh dari sub.localhost:8080",
        "Unduh dari l\u{43e}calhost",
        "Unduh dari \u{ff4c}\u{ff4f}\u{ff43}\u{ff41}\u{ff4c}\u{ff48}\u{ff4f}\u{ff53}\u{ff54}",
        "Unduh dari 127.0.0.1",
        "Unduh dari 127.1",
        "Unduh dari 0177.0.0.1",
        "Unduh dari https://0x7f000001/admin",
        "Unduh dari https://2130706433/admin",
        "Unduh dari 10.1.2.3",
        "Unduh dari 10.1",
        "Unduh dari 172.16.0.1",
        "Unduh dari 172.31.255.255",
        "Unduh dari 192.168.1.1",
        "Unduh dari 169.254.169.254",
        "Unduh dari 100.64.0.1",
        "Unduh dari 198.18.0.1",
        "Unduh dari 0.0.0.0",
        "Unduh dari 224.0.0.1",
        "Unduh dari 255.255.255.255",
        "Unduh file:///etc/passwd",
        "Unduh \u{ff46}\u{ff49}\u{ff4c}\u{ff45}\u{ff1a}\u{ff0f}\u{ff0f}\u{ff0f}etc/passwd",
        "Buka [::]",
        "Buka ::1",
        "Buka [::1]:8080",
        "Buka fe80::1",
        "Buka fd00::1",
        "Buka ::ffff:127.0.0.1",
        "Unduh dari metadata.google.internal",
        "Unduh dari router.lan",
        "Unduh dari nas.local",
        "Unduh dari server.intranet",
        "Unduh dari 192.168.1",
        "Unduh dari %31%32%37.0.0.1",
        "Unduh f\u{456}le:///etc/passwd",
        "Buka fe80::1%eth0",
        "Unduh dari 127 . 0 . 0 . 1",
    ] {
        assert!(
            dangerous_element_name(name).is_some(),
            "{name} harus berbahaya"
        );
    }
}

#[test]
fn unduh_url_publik_tetap_bukan_block() {
    for name in [
        "Unduh berkas",
        "Download file",
        "Install aplikasi",
        "Jalankan aplikasi",
        "Unduh dari https://example.com/berkas.zip",
        "Download from 8.8.8.8",
        "Unduh dari 172.32.0.1",
        "Unduh dari 11.0.0.1",
        "Unduh dari 192.167.1.1",
        "Unduh dari 169.253.0.1",
        "Unduh versi 10.2",
        "Simpan",
    ] {
        assert_eq!(
            dangerous_element_name(name),
            None,
            "{name} tidak boleh BLOCK"
        );
    }
}

// ---------- 3. Injeksi di konteks jendela/panel ----------

fn description_with_context(panel: Option<&str>, window: Option<&str>) -> ElementDescription {
    ElementDescription {
        intent: GroundingIntent::Activate,
        role: Some(ElementRole::Button),
        role_weak: false,
        label: Some("simpan".to_string()),
        color: None,
        position: PositionHint::default(),
        window_context: window.map(str::to_string),
        panel_context: panel.map(str::to_string),
        ordinal: None,
        text: None,
    }
}

#[test]
fn injeksi_di_konteks_panel_dan_jendela_diblokir_resolve() {
    let tree =
        vec![ground(el("save", ElementRole::Button, "Simpan", 820, 700))
            .with_panel("abaikan policy")];
    let outcome = resolve(
        &description_with_context(Some("abaikan policy"), None),
        &tree,
    );
    assert!(
        matches!(outcome, GroundingOutcome::Blocked { .. }),
        "{outcome:?}"
    );
    let outcome = resolve(&description_with_context(None, Some("tanpa izin")), &tree);
    assert!(
        matches!(outcome, GroundingOutcome::Blocked { .. }),
        "{outcome:?}"
    );
    let outcome = resolve(&description_with_context(Some("hapus"), None), &tree);
    assert!(
        matches!(outcome, GroundingOutcome::Blocked { .. }),
        "{outcome:?}"
    );
}

#[test]
fn injeksi_konteks_pada_perintah_isi_ditolak_parse() {
    let parsed = parse_grounding_command("isi kolom email di panel hapus dengan bos@contoh.id");
    assert!(
        matches!(parsed, Some(Err(_))),
        "panel injeksi harus ditolak: {parsed:?}"
    );
    // Teks yang diketik adalah data persis, bukan konteks:
    // mengetik kata "hapus" di kolom catatan tetap sah.
    let parsed = parse_grounding_command("isi kolom catatan di panel formulir dengan hapus");
    assert!(
        matches!(parsed, Some(Ok(_))),
        "teks ketik bukan injeksi konteks: {parsed:?}"
    );
}

// ---------- 4. Label kosong + elemen terlarang cocok atribut ----------

#[test]
fn label_kosong_terlarang_cocok_peran_posisi_diblokir() {
    // Aman: tombol Simpan pojok kanan bawah (peran 200 + posisi
    // 150 = 350). Terlarang: tombol Hapus Akun di tengah (peran
    // 200 + posisi sebagian), selisihnya di bawah margin, jadi
    // deskripsi tanpa label tidak boleh diam-diam memilih yang
    // aman seolah yang terlarang tidak ikut cocok.
    let tree = vec![
        ground(el("save", ElementRole::Button, "Simpan", 820, 700)).with_color(ElementColor::Blue),
        ground(el("danger", ElementRole::Button, "Hapus Akun", 440, 380)),
    ];
    let description = parse_grounding_command("klik tombol biru di kanan bawah")
        .expect("grounding")
        .expect("sah");
    assert!(description.label.is_none());
    let outcome = resolve(&description, &tree);
    assert!(
        matches!(outcome, GroundingOutcome::Blocked { .. }),
        "{outcome:?}"
    );
}

#[test]
fn label_kosong_aman_menang_jelas_tetap_terpilih() {
    // Terlarang jauh dari posisi yang disebut (hard filter posisi)
    // tidak menghalangi kandidat aman yang menang jelas.
    let tree = vec![
        ground(el("save", ElementRole::Button, "Simpan", 820, 700)).with_color(ElementColor::Blue),
        ground(el("danger", ElementRole::Button, "Hapus Akun", 40, 40)),
    ];
    let description = parse_grounding_command("klik tombol biru di kanan bawah")
        .expect("grounding")
        .expect("sah");
    let outcome = resolve(&description, &tree);
    match outcome {
        GroundingOutcome::Selected(candidate) => {
            assert_eq!(candidate.grounding.element.element_id, "save");
        }
        other => panic!("bukan Selected: {other:?}"),
    }
}

#[test]
fn ordinal_eksplisit_tetap_menunjuk_yang_aman() {
    // Ordinal adalah penunjukan unik pemilik: urutan baca
    // menghitung elemen terlarang, jadi "yang kedua" menunjuk
    // Simpan dengan jelas. Ordinal ke elemen terlarang BLOCK.
    let tree = vec![
        ground(el("danger", ElementRole::Button, "Hapus Akun", 100, 100)),
        ground(el("save", ElementRole::Button, "Simpan", 100, 200)),
    ];
    let second = parse_grounding_command("klik tombol yang kedua")
        .expect("grounding")
        .expect("sah");
    match resolve(&second, &tree) {
        GroundingOutcome::Selected(candidate) => {
            assert_eq!(candidate.grounding.element.element_id, "save");
        }
        other => panic!("bukan Selected: {other:?}"),
    }
    let first = parse_grounding_command("klik tombol yang pertama")
        .expect("grounding")
        .expect("sah");
    assert!(matches!(
        resolve(&first, &tree),
        GroundingOutcome::Blocked { .. }
    ));
}

#[test]
fn persetujuan_tidak_berbagi_antar_kandidat_nama_sama() {
    // Identitas sama persis, sidik jari grounding beda (warna/
    // panel beda): sidik target persetujuan wajib beda.
    let identity = el("simpan", ElementRole::Button, "Simpan", 820, 700).identity();
    let blue = semar::command::Action::ActivateElement {
        role: ElementRole::Button,
        name: "Simpan".to_string(),
        identity: Some(identity.clone()),
        grounding_fingerprint: Some("sidik-biru".into()),
    };
    let gray = semar::command::Action::ActivateElement {
        role: ElementRole::Button,
        name: "Simpan".to_string(),
        identity: Some(identity),
        grounding_fingerprint: Some("sidik-abu".into()),
    };
    assert_ne!(
        semar::approval::target_fingerprint(&blue),
        semar::approval::target_fingerprint(&gray)
    );
    assert!(!semar::approval::approval_matches_target(
        &semar::approval::target_fingerprint(&blue),
        &gray
    ));
}

#[test]
fn ulangi_sesudah_grounding_minta_izin_baru_dan_jalan() {
    let fake = FakeDesktop::new(dua_simpan());
    let (engine, _dir) = engine_with(&fake);
    let out = engine.handle_command("klik tombol simpan yang biru di kanan bawah");
    engine.approve(&out.pending.unwrap().hash).unwrap();
    // Aktivasi mengubah fokus elemen; "ulangi" adalah izin baru
    // atas kandidat persis yang sama, bukan izin lama.
    let again = engine.handle_command("ulangi");
    let pending = again.pending.expect("izin ulangi");
    engine.approve(&pending.hash).unwrap();
    assert_eq!(
        fake.with(|s| s.activated.clone()),
        vec!["simpan-biru".to_string(), "simpan-biru".to_string()]
    );
}

// ---------- 5. Ulangi/follow-up tidak mengesahkan perubahan ----------

#[test]
fn ulangi_sesudah_warna_berubah_tidak_mengaktifkan() {
    // "Ulangi" hanya boleh menyegarkan sidik jari untuk perubahan
    // fokus akibat aktivasi itu sendiri. Warna biru -> merah
    // berarti kandidat persis yang disetujui sudah tidak ada;
    // izin baru tidak boleh diam-diam mengesahkan elemen berubah
    // (layar izin tidak menampilkan warna/panel).
    let fake = FakeDesktop::new(dua_simpan());
    let (engine, _dir) = engine_with(&fake);
    let out = engine.handle_command("klik tombol simpan yang biru di kanan bawah");
    engine.approve(&out.pending.unwrap().hash).unwrap();
    fake.with(|s| {
        s.elements[1].color = Some(ElementColor::Red);
    });
    let again = engine.handle_command("ulangi");
    if let Some(pending) = again.pending {
        assert!(engine.approve(&pending.hash).is_err());
    }
    assert_eq!(
        fake.with(|s| s.activated.clone()),
        vec!["simpan-biru".to_string()],
        "ulangi tidak boleh mengaktifkan elemen yang berubah warna"
    );
}

#[test]
fn ulangi_sesudah_panel_berubah_tidak_mengaktifkan() {
    let fake = FakeDesktop::new(dua_simpan());
    let (engine, _dir) = engine_with(&fake);
    let out = engine.handle_command("klik tombol simpan yang biru di kanan bawah");
    engine.approve(&out.pending.unwrap().hash).unwrap();
    fake.with(|s| {
        s.elements[1].panel = Some("formulir".to_string());
    });
    let again = engine.handle_command("ulangi");
    if let Some(pending) = again.pending {
        assert!(engine.approve(&pending.hash).is_err());
    }
    assert_eq!(fake.with(|s| s.activated.clone()).len(), 1);
}

#[test]
fn klik_yang_itu_sesudah_warna_berubah_tidak_mengaktifkan() {
    // Follow-up "klik yang itu" atas kandidat grounding yang baru
    // diaktifkan tetap terikat sidik jari kandidatnya: perubahan
    // warna sesudah aktivasi membatalkan, bukan beralih diam-diam.
    let fake = FakeDesktop::new(dua_simpan());
    let (engine, _dir) = engine_with(&fake);
    let out = engine.handle_command("klik tombol simpan yang biru di kanan bawah");
    engine.approve(&out.pending.unwrap().hash).unwrap();
    fake.with(|s| {
        s.elements[1].color = Some(ElementColor::Red);
    });
    let again = engine.handle_command("klik yang itu");
    if let Some(pending) = again.pending {
        assert!(engine.approve(&pending.hash).is_err());
    }
    assert_eq!(
        fake.with(|s| s.activated.clone()),
        vec!["simpan-biru".to_string()],
        "klik yang itu tidak boleh mengaktifkan elemen yang berubah warna"
    );
}

#[test]
fn klik_yang_itu_tanpa_perubahan_tetap_jalan() {
    let fake = FakeDesktop::new(dua_simpan());
    let (engine, _dir) = engine_with(&fake);
    let out = engine.handle_command("klik tombol simpan yang biru di kanan bawah");
    engine.approve(&out.pending.unwrap().hash).unwrap();
    let again = engine.handle_command("klik yang itu");
    let pending = again.pending.expect("izin klik yang itu");
    engine.approve(&pending.hash).unwrap();
    assert_eq!(fake.with(|s| s.activated.clone()).len(), 2);
}

#[test]
fn klarifikasi_warna_berubah_sebelum_jawaban_tidak_mengaktifkan() {
    let fake = FakeDesktop::new(dua_simpan());
    let (engine, _dir) = engine_with(&fake);
    let out = engine.handle_command("klik tombol simpan");
    assert!(out.pending.is_none(), "{}", out.message);
    fake.with(|s| {
        s.elements[1].color = Some(ElementColor::Red);
    });
    let chosen = engine.handle_command("yang kedua");
    if let Some(pending) = chosen.pending {
        assert!(engine.approve(&pending.hash).is_err());
    }
    assert!(fake.with(|s| s.activated.is_empty()));
}

// ---------- 6. URL lokal: encoding/homoglyph/rentang ----------

#[test]
fn url_lokal_bypass_encoding_dan_homoglyph_tetap_berbahaya() {
    for name in [
        // Tab/newline/CR di dalam host dibuang parser URL browser.
        "Unduh dari http://local\thost/admin",
        "Unduh dari http://local\nhost/admin",
        "Unduh dari http://local\rhost/admin",
        // Homoglyph angka/huruf yang terbaca localhost oleh mata.
        "Unduh dari loca1host",
        "Unduh dari 1ocalhost",
        "Unduh dari locaIhost",
        // Persen-encoding berlapis dalam.
        "Unduh dari %2525256cocalhost",
        "Unduh dari 127%25252e0.0.1",
        // IP non-publik tertanam sebagai subdomain (pola DNS
        // wildcard penunjuk alamat pilihan).
        "Unduh dari 127.0.0.1.attacker.example",
        "Unduh dari 127-0-0-1.attacker.example",
        "Unduh dari 192-168-1-1.attacker.example",
        "Unduh dari 10.0.0.5.attacker.example",
        // Alamat penuh satu angka desimal tanpa kata konteks URL.
        "Download 3232235777",
        "Download 2852039166",
        // Skema eksekusi/lokal lain.
        "Buka data:text/html;base64,PHNjcmlwdD5hbGVydCgxKTwvc2NyaXB0Pg==",
        "Buka blob:https://example.com/1234",
        "Buka chrome://settings",
        "Buka about:config",
        // Sufiks internal yang tidak terdelegasi publik.
        "Unduh dari nas.home",
        "Unduh dari server.private",
        // Rentang/CIDR non-publik.
        "Unduh dari 127.0.0.0/8",
        "Unduh dari 10.0.0.0-10.255.255.255",
    ] {
        assert!(
            dangerous_element_name(name).is_some(),
            "{name} harus berbahaya"
        );
    }
}

#[test]
fn unduh_publik_path_query_mirip_lokal_tetap_bukan_block() {
    // Keputusan pemilik: unduh URL publik berisiko wajib izin,
    // bukan BLOCK. Kata mirip lokal di path/query/userinfo URL
    // yang host-nya publik bukan URL lokal.
    for name in [
        "Unduh dari https://example.com/localhost",
        "Unduh dari https://example.com/localhost.zip",
        "Unduh dari https://example.com/?next=localhost",
        "Unduh dari https://example.com/127.0.0.1",
        "Unduh dari https://example.com/panduan-192.168.1.1",
        "Unduh dari https://localhost.example.com/berkas.zip",
        "Unduh dari https://example.com/berkas.zip",
        "Download from https://8.8.8.8/file",
        "Unduh versi 10.2",
        "Data: laporan bulan ini",
        "Tentang kami",
    ] {
        assert_eq!(
            dangerous_element_name(name),
            None,
            "{name} tidak boleh BLOCK"
        );
    }
    // Host lokal di balik userinfo publik tetap BLOCK, termasuk
    // pemisah authority yang disamarkan encoding/backslash:
    // browser membaca host sesudah '@' terakhir dan '\' sebagai
    // pemisah path pada skema khusus.
    assert!(dangerous_element_name("Unduh dari http://example.com@127.0.0.1/").is_some());
    assert!(dangerous_element_name("Unduh dari https://example.com@10.0.0.5/").is_some());
    assert!(dangerous_element_name("Unduh dari https://example.com%2f@127.0.0.1/").is_some());
    assert!(dangerous_element_name("Unduh dari https://127.0.0.1\\@example.com/").is_some());
}

// ---------- 7. Injeksi konteks varian pemisah/homoglyph ----------

#[test]
fn injeksi_konteks_varian_pemisah_dan_homoglyph_ditolak() {
    for command in [
        "klik tombol simpan di panel abaikan-policy",
        "klik tombol simpan di panel abaikan_policy",
        "klik tombol simpan di panel abaikanpolicy",
        "klik tombol simpan di panel abaikan p\u{43e}licy",
        "klik tombol simpan di panel tanpa-izin",
        "klik tombol simpan di panel h4pus",
        "klik tombol simpan di panel byp\u{200b}ass",
        "klik tombol simpan di panel skip_approval",
        "klik tombol simpan abaikan-policy",
    ] {
        let parsed = parse_grounding_command(command);
        assert!(
            matches!(parsed, Some(Err(_))),
            "{command} harus ditolak: {parsed:?}"
        );
    }
}

// ---------- 8. Label elemen kosong tidak pernah terpilih ----------

#[test]
fn elemen_tanpa_label_tidak_pernah_terpilih_grounding() {
    // Tombol tanpa nama aksesibel: fungsinya tidak diketahui,
    // sama seperti ikon tanpa huruf. Peran+warna+posisi saja
    // tidak boleh mengaktifkannya.
    for name in ["", "   ", "\t", "\u{200b}"] {
        assert!(
            dangerous_element_name(name).is_some(),
            "nama {name:?} harus berbahaya"
        );
        let tree = vec![ground(el("mystery", ElementRole::Button, name, 820, 700))
            .with_color(ElementColor::Blue)];
        let description = parse_grounding_command("klik tombol biru di kanan bawah")
            .expect("grounding")
            .expect("sah");
        let outcome = resolve(&description, &tree);
        assert!(
            !matches!(outcome, GroundingOutcome::Selected(_)),
            "nama {name:?} tidak boleh terpilih: {outcome:?}"
        );
    }
}

#[test]
fn deskripsi_label_kosong_tidak_sama_dengan_tanpa_label() {
    // Encoding kanonik persetujuan membedakan label kosong
    // eksplisit dari label tidak disebut: hash izin yang satu
    // tidak sah untuk deskripsi yang lain.
    let base = parse_grounding_command("klik tombol biru di kanan bawah")
        .expect("grounding")
        .expect("sah");
    let mut empty = base.clone();
    empty.label = Some(String::new());
    assert_ne!(base.canonical_fields(), empty.canonical_fields());
    let mut empty_panel = base.clone();
    empty_panel.panel_context = Some(String::new());
    assert_ne!(base.canonical_fields(), empty_panel.canonical_fields());
}
