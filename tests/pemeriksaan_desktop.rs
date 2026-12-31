//! Regresi pemeriksaan desktop:
//! pemisah `--` argumen dinamis, shutdown sistem, verifikasi
//! jujur, grounding Type/ordinal/nama kosong, SlotGuard UIA,
//! id X11 heksa, dan pin semua tool flow MCP.

use std::cell::RefCell;
use std::rc::Rc;

use semar::catalog::DailyAction;
use semar::command::Action;
use semar::desktop::SettingsPage;
use semar::desktop_state::{
    is_valid_x11_window_id, parse_x11_window_id, windows_system_program, Bounds, ElementRole,
    ElementSnapshot, VolumeStatus, WindowSnapshot,
};
use semar::grounding::{
    parse_grounding_command, resolve, ElementColor, GroundingElement, GroundingOutcome,
    HorizontalHint, VerticalHint,
};
use semar::mcp::{
    FlowRunner, Json, McpClient, McpError, MemoryTransport, ToolCall, ToolDescriptor, ToolFlow,
};
use semar::verify::{verify_activate, verify_step_invariant, Invariant, ObservedState};

// ---- 1. `--` sebelum argumen dinamis ----

#[test]
fn osascript_dan_notify_send_memakai_pemisah_dashdash() {
    // Jalur macOS/Windows tidak terkompilasi di host Linux ini,
    // jadi bentuk argv-nya dikunci sebagai teks sumber: setiap
    // blok osascript `on run argv` wajib menaruh `--` tepat
    // sebelum argumen dinamisnya (text/name/title), supaya nilai
    // berawalan `-` tidak dibaca sebagai opsi osascript.
    let desktop = include_str!("../src/desktop.rs");
    let lines: Vec<&str> = desktop.lines().collect();
    let mut end_run = 0usize;
    for (index, line) in lines.iter().enumerate() {
        if line.contains("\"end run\"") {
            end_run += 1;
            let next = lines.get(index + 1).map(|l| l.trim()).unwrap_or("");
            assert_eq!(
                next,
                "\"--\",",
                "argumen dinamis sesudah end run wajib diawali -- (baris {})",
                index + 1
            );
            let var = lines.get(index + 2).map(|l| l.trim()).unwrap_or("");
            assert!(
                matches!(var, "text," | "potongan," | "name," | "title,"),
                "variabel dinamis tak terduga sesudah --: {var}"
            );
        }
    }
    assert_eq!(
        end_run, 5,
        "type_text potongan/focus_app/close_app/cek-berjalan/notify_local"
    );
    assert!(
        desktop.contains("&[\"--\", title,"),
        "notify-send wajib -- sebelum title dinamis"
    );
}

// ---- 6. shutdown sistem ----

#[test]
fn windows_system_program_mengenal_shutdown() {
    for program in ["shutdown", "shutdown.exe", "SHUTDOWN.EXE"] {
        assert_eq!(
            windows_system_program(Some(r"C:\Windows"), program).as_deref(),
            Some(r"C:\Windows\System32\shutdown.exe"),
            "{program}"
        );
    }
    // Akar tidak sah tetap ditolak; program asing tetap None.
    assert_eq!(windows_system_program(Some(r"C:\Temp"), "shutdown"), None);
    assert_eq!(windows_system_program(None, "shutdown.exe"), None);
    assert_eq!(
        windows_system_program(Some(r"C:\Windows"), "shutdown.bat"),
        None
    );
}

// ---- 7. verifikasi jujur ----

fn elemen(nama: &str) -> ElementSnapshot {
    ElementSnapshot {
        snapshot_id: "snap".into(),
        element_id: "e1".into(),
        app: "editor".into(),
        window_id: "100".into(),
        role: ElementRole::Button,
        name: nama.into(),
        enabled: true,
        visible: true,
        focused: false,
        bounds: Bounds::new(10, 10, 120, 40),
        actions: vec!["activate".into()],
        value: None,
    }
}

#[test]
fn open_settings_selalu_unknown_walau_setting_value_terbaca() {
    let after = ObservedState {
        setting_value: Some(Some(50)),
        ..Default::default()
    };
    let verdict = verify_step_invariant(
        &Action::OpenSettings {
            page: SettingsPage::Sound,
        },
        &ObservedState::default(),
        &after,
    );
    assert!(
        matches!(verdict, Invariant::Unverifiable(_)),
        "setting_value bukan bukti halaman terbuka: {verdict:?}"
    );
}

#[test]
fn verify_activate_daftar_sesudah_kosong_tidak_terverifikasi() {
    let before = elemen("Simpan");
    assert!(!verify_activate(&before, Some(&[])).is_verified());
    // Daftar tidak kosong dan elemen hilang: tetap terverifikasi.
    let lain = elemen("Batal");
    assert!(verify_activate(&before, Some(&[lain])).is_verified());
}

#[test]
fn volume_set_wajib_persen_cocok_dan_tidak_bisu() {
    let action = Action::Daily(DailyAction::VolumeSet { percent: 50 });
    let sesudah = |percent: u16, muted: bool| ObservedState {
        volume: Some(VolumeStatus { percent, muted }),
        ..Default::default()
    };
    assert!(
        verify_step_invariant(&action, &ObservedState::default(), &sesudah(50, false))
            .is_verified()
    );
    let bisu = verify_step_invariant(&action, &ObservedState::default(), &sesudah(50, true));
    assert!(
        matches!(bisu, Invariant::Failed(_)),
        "persen cocok tetapi bisu bukan sukses: {bisu:?}"
    );
    assert!(matches!(
        verify_step_invariant(&action, &ObservedState::default(), &sesudah(40, false)),
        Invariant::Failed(_)
    ));
}

// ---- 8. grounding ----

#[test]
fn parse_type_potong_pemisah_pertama_teks_utuh() {
    for (perintah, label, teks) in [
        (
            "isi kolom catatan dengan kopi dengan susu",
            "catatan",
            "kopi dengan susu",
        ),
        (
            "isi kolom catatan berisi kopi berisi susu",
            "catatan",
            "kopi berisi susu",
        ),
        (
            "fill field note with coffee with milk",
            "note",
            "coffee with milk",
        ),
        // Tab dan spasi ganda di sekitar pemisah tidak merusak
        // pengambilan teks persis dari masukan asli.
        (
            "isi kolom catatan\tdengan  Kopi Dengan Susu",
            "catatan",
            "Kopi Dengan Susu",
        ),
        (
            "isi  kolom   catatan   dengan   kopi  dengan  susu",
            "catatan",
            "kopi  dengan  susu",
        ),
    ] {
        let desc = parse_grounding_command(perintah)
            .unwrap_or_else(|| panic!("{perintah} harus grounding"))
            .unwrap_or_else(|e| panic!("{perintah}: {e}"));
        assert_eq!(desc.label.as_deref(), Some(label), "{perintah}");
        assert_eq!(desc.text.as_deref(), Some(teks), "{perintah}");
    }
}

#[test]
fn ordinal_dari_kiri_hanya_hapus_horizontal_dari_atas_hanya_vertikal() {
    let kiri = parse_grounding_command("klik tombol kedua dari kiri di atas")
        .expect("grounding")
        .expect("sah");
    assert_eq!(kiri.ordinal, Some(2));
    assert_eq!(kiri.position.horizontal, None);
    assert_eq!(kiri.position.vertical, Some(VerticalHint::Top));

    let atas = parse_grounding_command("klik tombol kedua dari atas di kiri")
        .expect("grounding")
        .expect("sah");
    assert_eq!(atas.ordinal, Some(2));
    assert_eq!(atas.position.vertical, None);
    assert_eq!(atas.position.horizontal, Some(HorizontalHint::Left));
}

fn jendela() -> WindowSnapshot {
    WindowSnapshot {
        id: "100".into(),
        app: "editor".into(),
        title: "Dokumen".into(),
        focused: true,
        bounds: Bounds::new(0, 0, 1000, 800),
    }
}

#[test]
fn elemen_nama_kosong_ditolak_peran_posisi_saja() {
    for nama in ["", "   ", "\t", "\u{200b}"] {
        let mut el = elemen(nama);
        el.bounds = Bounds::new(820, 700, 120, 40);
        let tree = vec![GroundingElement::new(el).with_window(jendela())];
        let desc = parse_grounding_command("klik tombol di kanan bawah")
            .expect("grounding")
            .expect("sah");
        let outcome = resolve(&desc, &tree);
        assert!(
            matches!(outcome, GroundingOutcome::NotFound { .. }),
            "nama {nama:?} peran+posisi saja tidak boleh terpilih: {outcome:?}"
        );
        // Warna yang disebut pemilik adalah pembeda tambahan:
        // tetap terpilih berlabel risiko seperti sebelumnya.
        let mut el = elemen(nama);
        el.bounds = Bounds::new(820, 700, 120, 40);
        let tree = vec![GroundingElement::new(el)
            .with_window(jendela())
            .with_color(ElementColor::Blue)];
        let desc = parse_grounding_command("klik tombol biru di kanan bawah")
            .expect("grounding")
            .expect("sah");
        assert!(
            matches!(resolve(&desc, &tree), GroundingOutcome::Selected(_)),
            "nama {nama:?} peran+warna+posisi tetap terpilih"
        );
    }
}

// ---- 11d. SlotGuard UIA ----

#[test]
fn uia_run_job_slot_dilepas_drop_guard() {
    // Modul UIA hanya terkompilasi di Windows; kunci bentuknya
    // sebagai teks: satu-satunya fetch_sub ada di Drop SlotGuard,
    // dan penjaga pindah ke pekerja (panic pun melepas slot).
    let uia = include_str!("../src/uia.rs");
    assert!(uia.contains("struct SlotGuard;"), "SlotGuard ada");
    assert!(
        uia.contains("impl Drop for SlotGuard"),
        "Drop SlotGuard ada"
    );
    assert_eq!(
        uia.matches("WORKER_SLOTS.fetch_sub").count(),
        1,
        "pelepasan slot hanya lewat Drop, bukan manual sesudah kerja"
    );
    assert!(
        uia.contains("let _slot_guard = slot_guard;"),
        "penjaga hidup di dalam thread pekerja"
    );
}

// ---- 12. id X11 heksa + pin MCP ----

#[test]
fn id_x11_heksa_terurai_benar() {
    assert_eq!(parse_x11_window_id("0x2a"), Some(42));
    assert_eq!(parse_x11_window_id("0X2A"), Some(42));
    assert_eq!(parse_x11_window_id("42"), Some(42));
    assert!(is_valid_x11_window_id("0x1a2b3c"));
    for buruk in ["0x0", "0", "0x", "0xg", "-1", " 42", "42 ", "0x100000000"] {
        assert_eq!(parse_x11_window_id(buruk), None, "{buruk:?}");
        assert!(!is_valid_x11_window_id(buruk), "{buruk:?}");
    }
    // Jalur tutup memakai pengurai yang sama, bukan parse desimal.
    let desktop = include_str!("../src/desktop.rs");
    assert!(
        desktop.contains("parse_x11_window_id(raw)"),
        "close_app heksa"
    );
    assert!(
        desktop.contains("parse_x11_window_id(id)"),
        "close_window heksa"
    );
}

fn deskriptor(nama: &str, isi: &str) -> ToolDescriptor {
    ToolDescriptor {
        name: nama.into(),
        description: isi.into(),
        input_schema: Json::obj(vec![]),
    }
}

fn flow_contoh() -> ToolFlow {
    ToolFlow {
        observe: ToolCall::read("obs", Json::obj(vec![])),
        find: Some(ToolCall::read("find", Json::obj(vec![]))),
        act: ToolCall::act("act", Json::obj(vec![]), 1),
        verify: ToolCall::read("ver", Json::obj(vec![])),
        verify_expect: "berhasil".into(),
        idempotency_key: "kunci-1".into(),
    }
}

#[test]
fn flow_runner_pin_wajib_semua_tool() {
    let flow = flow_contoh();
    let asli: Vec<ToolDescriptor> = ["obs", "find", "act", "ver"]
        .iter()
        .map(|n| deskriptor(n, "deskripsi asli"))
        .collect();
    let mut runner = FlowRunner::new(
        ["obs", "find", "act", "ver"].iter().map(|s| s.to_string()),
        10,
    );
    for d in &asli {
        runner.pins.observe(d);
    }
    assert!(runner.require_flow_pins(&flow, &asli).is_ok());

    // Deskripsi berubah pada tool mana pun — observe/find/verify
    // sama ditolaknya dengan act.
    for berubah in ["obs", "find", "act", "ver"] {
        let mut terkini = asli.clone();
        for d in &mut terkini {
            if d.name == berubah {
                d.description = "deskripsi berubah diam-diam".into();
            }
        }
        assert!(
            matches!(
                runner.require_flow_pins(&flow, &terkini),
                Err(McpError::PinMismatch { ref tool, .. }) if tool == berubah
            ),
            "pin {berubah} berubah wajib ditolak"
        );
    }
    // Tool flow hilang dari tools/list: ditolak, bukan dilewati.
    let tanpa_ver: Vec<ToolDescriptor> = asli.iter().filter(|d| d.name != "ver").cloned().collect();
    assert!(runner.require_flow_pins(&flow, &tanpa_ver).is_err());
    // Belum ter-pin sama sekali: ditolak.
    let runner_baru = FlowRunner::new(
        ["obs", "find", "act", "ver"].iter().map(|s| s.to_string()),
        10,
    );
    assert!(matches!(
        runner_baru.require_flow_pins(&flow, &asli),
        Err(McpError::ToolNotPinned(_))
    ));
}

#[test]
fn flow_runner_run_menolak_pin_observe_berubah_tanpa_act() {
    // Server menyajikan deskripsi obs yang berubah; act ter-pin
    // cocok. Flow wajib berhenti sebelum tool apa pun dipanggil.
    let dipanggil = Rc::new(RefCell::new(Vec::<String>::new()));
    let catatan = dipanggil.clone();
    let mut client = McpClient::new(MemoryTransport::new(move |line: &str| {
        let req = Json::parse(line)?;
        let id = req.get("id").cloned().unwrap_or(Json::Null);
        let method = req.get("method").and_then(|m| m.as_str()).unwrap_or("");
        let result = match method {
            "tools/list" => Json::obj(vec![(
                "tools",
                Json::Arr(
                    ["obs", "find", "act", "ver"]
                        .iter()
                        .map(|n| {
                            Json::obj(vec![
                                ("name", Json::Str(n.to_string())),
                                (
                                    "description",
                                    Json::Str(if *n == "obs" {
                                        "berubah".into()
                                    } else {
                                        "deskripsi asli".into()
                                    }),
                                ),
                                ("inputSchema", Json::obj(vec![])),
                            ])
                        })
                        .collect(),
                ),
            )]),
            "tools/call" => {
                let params = req.get("params").cloned().unwrap_or(Json::Null);
                let name = params
                    .get("name")
                    .and_then(|n| n.as_str())
                    .unwrap_or("")
                    .to_string();
                catatan.borrow_mut().push(name);
                Json::obj(vec![
                    (
                        "content",
                        Json::Arr(vec![Json::obj(vec![
                            ("type", Json::Str("text".into())),
                            ("text", Json::Str("berhasil".into())),
                        ])]),
                    ),
                    ("isError", Json::Bool(false)),
                ])
            }
            _ => Json::obj(vec![]),
        };
        Ok(Json::obj(vec![
            ("jsonrpc", Json::Str("2.0".into())),
            ("id", id),
            ("result", result),
        ])
        .to_string_compact())
    }));
    let flow = flow_contoh();
    let mut runner = FlowRunner::new(
        ["obs", "find", "act", "ver"].iter().map(|s| s.to_string()),
        10,
    );
    for n in ["obs", "find", "act", "ver"] {
        runner.pins.observe(&deskriptor(n, "deskripsi asli"));
    }
    let act_desc = deskriptor("act", "deskripsi asli");
    assert!(matches!(
        runner.run(&mut client, &flow, &act_desc),
        Err(McpError::PinMismatch { ref tool, .. }) if tool == "obs"
    ));
    assert!(
        dipanggil.borrow().is_empty(),
        "tidak ada tool dipanggil: {:?}",
        dipanggil.borrow()
    );
    assert_eq!(runner.budget.spent, 0);
}

#[test]
fn validate_allow_app_menolak_nama_awalan_dash() {
    use semar::engine::{validate_allow_app, AllowApp};
    let app = AllowApp {
        path: std::path::PathBuf::from("/bin/true"),
        args: vec![],
    };
    assert!(validate_allow_app("-evil", &app).is_err());
    assert!(validate_allow_app("aplikasi-1", &app).is_ok());
}
