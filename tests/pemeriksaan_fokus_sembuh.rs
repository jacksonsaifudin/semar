//! Pemeriksaan pilar fokus-bebas + penyembuhan diri v0.9.4:
//! pattern-first tanpa fallback ambigu, repair SoM+UIA
//! berambang/bermargin, patch skill berversi, peluruhan
//! keyakinan + promosi/demosi otomatis, konteks CDP
//! terisolasi latar berpagar URL, dan probe desktop virtual
//! yang jujur. Semua deterministik, tanpa Chrome/Windows.

use semar::cdp::json::{parse, Value};
use semar::cdp::{url_latar_boleh, CdpClient, KonteksTerisolasi, WsTransport};
use semar::desktop::{Desktop, MouseButton, SettingsPage, VolumeAction};
use semar::desktop_state::{Bounds, ElementIdentity, ElementRole, ElementSnapshot};
use semar::sembuh::{
    hwnd_dari_id_jendela, jalankan_pattern_dulu, keputusan_worker, keyakinan_menurun,
    rencana_jalur, repair_pass, AlasanTidakSembuh, HasilPola, JalurAksi, KemampuanDesktopVirtual,
    KeputusanWorker, MaksudAksi, PatchSelector, PerubahanStatus, PolaTersedia, Selector,
    SkillSembuh,
};
use semar::visual2::{Mark, Rect2};
use std::cell::Cell;
use std::collections::VecDeque;
use std::rc::Rc;

fn elemen(id: &str, name: &str, role: ElementRole, bounds: Option<Bounds>) -> ElementSnapshot {
    ElementSnapshot {
        snapshot_id: "snap-1".to_string(),
        element_id: id.to_string(),
        app: "notepad.exe".to_string(),
        window_id: "hwnd:42".to_string(),
        role,
        name: name.to_string(),
        enabled: true,
        visible: true,
        focused: false,
        bounds,
        actions: vec!["invoke".to_string()],
        value: None,
    }
}

fn batas(x: i32, y: i32) -> Bounds {
    Bounds::new(x, y, 120, 32).unwrap()
}

fn tanda(id: u32, label: &str, x: i32, y: i32) -> Mark {
    Mark {
        id,
        rect: Rect2::new(x, y, 120, 32).unwrap(),
        normalized: (0, 0, 0, 0),
        label: label.to_string(),
        label_rect: None,
        score_milli: 900,
        sources: 1,
    }
}

// ----------------------------------------------------------------
// Pattern-first
// ----------------------------------------------------------------

#[test]
fn rencana_pattern_dulu_send_input_terakhir_atau_tidak_sama_sekali() {
    let pola = PolaTersedia {
        invoke: true,
        selection_item: true,
        toggle: true,
        value: true,
    };
    assert_eq!(
        rencana_jalur(pola, MaksudAksi::Aktivasi, true),
        vec![
            JalurAksi::Invoke,
            JalurAksi::SelectionItem,
            JalurAksi::Toggle,
            JalurAksi::SendInput
        ]
    );
    assert_eq!(
        rencana_jalur(pola, MaksudAksi::Aktivasi, false),
        vec![
            JalurAksi::Invoke,
            JalurAksi::SelectionItem,
            JalurAksi::Toggle
        ]
    );
    assert_eq!(
        rencana_jalur(pola, MaksudAksi::Ketik, false),
        vec![JalurAksi::Value]
    );
    // Kosakata aksi snapshot: activate=SelectionItem,
    // set_text=Value, type=bukan pola (hanya fokus+ketik).
    let dari_snapshot = PolaTersedia::dari_aksi(&[
        "activate".to_string(),
        "set_text".to_string(),
        "type".to_string(),
    ]);
    assert_eq!(
        rencana_jalur(dari_snapshot, MaksudAksi::Aktivasi, false),
        vec![JalurAksi::SelectionItem]
    );
    assert_eq!(
        rencana_jalur(PolaTersedia::default(), MaksudAksi::Aktivasi, false),
        Vec::<JalurAksi>::new()
    );
}

#[test]
fn pola_gagal_sesudah_terpanggil_tidak_jatuh_ke_send_input() {
    let terkirim = Rc::new(Cell::new(false));
    let penanda = terkirim.clone();
    let hasil = jalankan_pattern_dulu(
        &[JalurAksi::Invoke, JalurAksi::SendInput],
        |_| HasilPola::Gagal("provider menolak".to_string()),
        move || {
            penanda.set(true);
            Ok(())
        },
    );
    assert!(hasil.is_err(), "gagal ambigu wajib berhenti: {hasil:?}");
    assert!(
        !terkirim.get(),
        "SendInput tidak boleh terkirim sesudah pola gagal"
    );
}

#[test]
fn pola_tidak_ada_boleh_jatuh_berurutan_sampai_send_input() {
    let mut dicoba = Vec::new();
    let hasil = jalankan_pattern_dulu(
        &[
            JalurAksi::Invoke,
            JalurAksi::SelectionItem,
            JalurAksi::SendInput,
        ],
        |jalur| {
            dicoba.push(jalur);
            HasilPola::TidakAda
        },
        || Ok(()),
    )
    .unwrap();
    assert_eq!(hasil, JalurAksi::SendInput);
    assert_eq!(dicoba, vec![JalurAksi::Invoke, JalurAksi::SelectionItem]);

    // Pola kedua berhasil: SendInput tidak disentuh.
    let terkirim = Rc::new(Cell::new(false));
    let penanda = terkirim.clone();
    let hasil = jalankan_pattern_dulu(
        &[JalurAksi::Invoke, JalurAksi::Toggle, JalurAksi::SendInput],
        |jalur| match jalur {
            JalurAksi::Invoke => HasilPola::TidakAda,
            _ => HasilPola::Selesai,
        },
        move || {
            penanda.set(true);
            Ok(())
        },
    )
    .unwrap();
    assert_eq!(hasil, JalurAksi::Toggle);
    assert!(!terkirim.get());

    // Tanpa izin SendInput dan tanpa pola: gagal jujur.
    let hasil = jalankan_pattern_dulu(&[], |_| HasilPola::Selesai, || Ok(()));
    assert!(hasil.is_err());
}

// ----------------------------------------------------------------
// Repair pass SoM + UIA
// ----------------------------------------------------------------

#[test]
fn repair_id_persis_bergeser_menghasilkan_patch() {
    let gagal = Selector {
        app: "notepad.exe".to_string(),
        element_id: "aid:simpan".to_string(),
        role: ElementRole::Button,
        name: "Simpan".to_string(),
        bounds: Some(batas(10, 10)),
    };
    let elements = vec![
        elemen(
            "aid:simpan",
            "Simpan",
            ElementRole::Button,
            Some(batas(400, 300)),
        ),
        elemen(
            "aid:batal",
            "Batal",
            ElementRole::Button,
            Some(batas(10, 60)),
        ),
    ];
    let patch = repair_pass(0, &gagal, &elements, &[]).unwrap();
    assert_eq!(patch.baru.element_id, "aid:simpan");
    assert_eq!(patch.baru.bounds, Some(batas(400, 300)));
    assert!(patch.skor_milli >= 600, "skor {}", patch.skor_milli);
    assert!(patch.margin_milli >= 120);
}

#[test]
fn repair_nama_berubah_dengan_kesepakatan_som() {
    // Id hilang (aplikasi diperbarui), nama mirip, tanda SoM
    // sepakat di tempat yang sama: bukti struktur + mata.
    let gagal = Selector {
        app: "notepad.exe".to_string(),
        element_id: "aid:lama".to_string(),
        role: ElementRole::Button,
        name: "Simpan berkas".to_string(),
        bounds: Some(batas(100, 100)),
    };
    let elements = vec![elemen(
        "aid:baru-9",
        "Simpan berkas sekarang",
        ElementRole::Button,
        Some(batas(104, 102)),
    )];
    let patch = repair_pass(2, &gagal, &elements, &[tanda(7, "Simpan berkas", 104, 102)])
        .expect("bukti nama+batas+SoM wajib cukup");
    assert_eq!(patch.indeks_langkah, 2);
    assert_eq!(patch.baru.element_id, "aid:baru-9");
    assert_eq!(patch.tanda_som, Some(7));
}

#[test]
fn repair_ambigu_negasi_dan_di_bawah_ambang_ditolak() {
    let gagal = Selector {
        app: "notepad.exe".to_string(),
        element_id: String::new(),
        role: ElementRole::Button,
        name: "Simpan".to_string(),
        bounds: Some(batas(10, 10)),
    };
    // Dua kandidat sama kuat: ambigu, tidak ada patch.
    let elements = vec![
        elemen("aid:a", "Simpan", ElementRole::Button, Some(batas(10, 10))),
        elemen("aid:b", "Simpan", ElementRole::Button, Some(batas(10, 10))),
    ];
    assert!(matches!(
        repair_pass(0, &gagal, &elements, &[]),
        Err(AlasanTidakSembuh::Ambigu { .. })
    ));
    // Negasi berlawanan ditolak keras walau id-nya sama.
    let mut gagal_id = gagal.clone();
    gagal_id.element_id = "aid:simpan".to_string();
    let elements = vec![elemen(
        "aid:simpan",
        "Jangan simpan",
        ElementRole::Button,
        Some(batas(10, 10)),
    )];
    assert!(matches!(
        repair_pass(0, &gagal_id, &elements, &[]),
        Err(AlasanTidakSembuh::TanpaKandidat)
    ));
    // Nama jauh berbeda: di bawah ambang.
    let elements = vec![elemen(
        "aid:x",
        "Hapus semua",
        ElementRole::Button,
        Some(batas(900, 900)),
    )];
    assert!(matches!(
        repair_pass(0, &gagal, &elements, &[]),
        Err(AlasanTidakSembuh::DiBawahAmbang { .. })
    ));
    // Kandidat nonaktif/aplikasi lain tidak dihitung.
    let mut nonaktif = elemen(
        "aid:simpan",
        "Simpan",
        ElementRole::Button,
        Some(batas(10, 10)),
    );
    nonaktif.enabled = false;
    let mut aplikasi_lain = elemen(
        "aid:simpan",
        "Simpan",
        ElementRole::Button,
        Some(batas(10, 10)),
    );
    aplikasi_lain.app = "lain.exe".to_string();
    assert!(matches!(
        repair_pass(0, &gagal_id, &[nonaktif, aplikasi_lain], &[]),
        Err(AlasanTidakSembuh::TanpaKandidat)
    ));
}

#[test]
fn repair_selector_masih_cocok_tidak_di_patch() {
    let gagal = Selector {
        app: "notepad.exe".to_string(),
        element_id: "aid:simpan".to_string(),
        role: ElementRole::Button,
        name: "Simpan".to_string(),
        bounds: Some(batas(10, 10)),
    };
    let elements = vec![elemen(
        "aid:simpan",
        "Simpan",
        ElementRole::Button,
        Some(batas(10, 10)),
    )];
    assert_eq!(
        repair_pass(0, &gagal, &elements, &[]),
        Err(AlasanTidakSembuh::MasihCocok)
    );
}

// ----------------------------------------------------------------
// Skill: versi, keyakinan, promosi/demosi
// ----------------------------------------------------------------

fn skill_dasar() -> SkillSembuh {
    SkillSembuh::baru(
        "simpan berkas",
        vec![Selector {
            app: "notepad.exe".to_string(),
            element_id: "aid:simpan".to_string(),
            role: ElementRole::Button,
            name: "Simpan".to_string(),
            bounds: Some(batas(10, 10)),
        }],
        1_000_000,
    )
    .unwrap()
}

#[test]
fn promosi_butuh_bukti_dan_demosi_otomatis_saat_gagal_beruntun() {
    let mut skill = skill_dasar();
    assert!(!skill.boleh_dipakai(1_000_000));
    assert_eq!(skill.catat_hasil(true, 1_000_100), PerubahanStatus::Tetap);
    assert_eq!(skill.catat_hasil(true, 1_000_200), PerubahanStatus::Tetap);
    assert_eq!(
        skill.catat_hasil(true, 1_000_300),
        PerubahanStatus::Terpromosi
    );
    assert!(skill.boleh_dipakai(1_000_300));
    assert_eq!(skill.catat_hasil(false, 1_000_400), PerubahanStatus::Tetap);
    assert_eq!(
        skill.catat_hasil(false, 1_000_500),
        PerubahanStatus::Terdemosi
    );
    assert!(!skill.boleh_dipakai(1_000_500));
}

#[test]
fn keyakinan_meluruh_paruh_waktu_dan_mendemosi() {
    assert_eq!(keyakinan_menurun(800, 0), 800);
    assert_eq!(
        keyakinan_menurun(800, -9999),
        800,
        "jam mundur tidak menaikkan"
    );
    let paruh = semar::sembuh::PARUH_WAKTU_KEYAKINAN_DETIK;
    assert_eq!(keyakinan_menurun(800, paruh), 400);
    assert_eq!(keyakinan_menurun(800, paruh * 2), 200);
    assert_eq!(keyakinan_menurun(800, paruh * 40), 0);

    let mut skill = skill_dasar();
    for i in 0..3 {
        skill.catat_hasil(true, 1_000_000 + i * 100);
    }
    assert!(skill.promoted);
    // Sebulan tanpa dipakai: keyakinan meluruh di bawah
    // ambang demosi dan segarkan menuliskannya.
    let sebulan = 1_000_300 + 30 * 24 * 3600;
    assert!(!skill.boleh_dipakai(sebulan));
    assert_eq!(skill.segarkan(sebulan), PerubahanStatus::Terdemosi);
    assert!(!skill.promoted);
}

#[test]
fn patch_menaikkan_versi_membatasi_keyakinan_dan_menolak_basi() {
    let mut skill = skill_dasar();
    for i in 0..3 {
        skill.catat_hasil(true, 1_000_000 + i * 100);
    }
    assert!(skill.promoted);
    let patch = PatchSelector {
        indeks_langkah: 0,
        lama: skill.langkah[0].clone(),
        baru: Selector {
            element_id: "aid:simpan-baru".to_string(),
            bounds: Some(batas(50, 50)),
            ..skill.langkah[0].clone()
        },
        skor_milli: 880,
        margin_milli: 300,
        tanda_som: Some(3),
    };
    // Versi diharapkan salah: patch basi ditolak utuh.
    assert!(skill.terapkan_patch(&patch, 99, 1_001_000).is_err());
    assert_eq!(skill.version, 1);
    let versi = skill.terapkan_patch(&patch, 1, 1_001_000).unwrap();
    assert_eq!(versi, 2);
    assert_eq!(skill.langkah[0].element_id, "aid:simpan-baru");
    assert!(!skill.promoted, "selector baru belum terbukti");
    assert!(skill.keyakinan_milli <= 600);
    assert_eq!(skill.riwayat_patch.len(), 1);
    assert_eq!(skill.riwayat_patch[0].versi_baru, 2);
    // Patch yang sama tidak bisa diterapkan dua kali.
    assert!(skill.terapkan_patch(&patch, 1, 1_002_000).is_err());
    // Patch di bawah ambang ditolak walau versinya cocok.
    let patch_lemah = PatchSelector {
        skor_milli: 500,
        lama: skill.langkah[0].clone(),
        ..patch.clone()
    };
    assert!(skill.terapkan_patch(&patch_lemah, 2, 1_002_000).is_err());
}

#[test]
fn teks_skill_bolak_balik_dan_rusak_ditolak() {
    let mut skill = skill_dasar();
    skill.langkah[0].name = "Simpan: berkas\npenting".to_string();
    skill.catat_hasil(true, 1_000_100);
    let teks = skill.ke_teks();
    let pulih = SkillSembuh::dari_teks(&teks).unwrap();
    assert_eq!(pulih, skill);
    assert!(SkillSembuh::dari_teks(&format!("{teks}sisa")).is_err());
    assert!(SkillSembuh::dari_teks("semar-skill-sembuh-v1").is_err());
    assert!(SkillSembuh::dari_teks(&teks.replace("semar-skill-sembuh-v1", "lain")).is_err());
    // Nama memuat pola rahasia tidak disimpan.
    assert!(SkillSembuh::baru("api_key=rahasia", vec![skill.langkah[0].clone()], 0).is_err());
}

// ----------------------------------------------------------------
// Desktop virtual: putusan jujur
// ----------------------------------------------------------------

#[test]
fn keputusan_worker_desktop_virtual() {
    let aktif = KemampuanDesktopVirtual {
        tersedia: true,
        di_desktop_aktif: Some(true),
        id_desktop: Some("{X}".to_string()),
        catatan: String::new(),
    };
    assert_eq!(keputusan_worker(&aktif), KeputusanWorker::DesktopAktif);
    assert!(keputusan_worker(&aktif).send_input_boleh());
    let lain = KemampuanDesktopVirtual {
        di_desktop_aktif: Some(false),
        ..aktif.clone()
    };
    assert_eq!(
        keputusan_worker(&lain),
        KeputusanWorker::DesktopLainPolaSaja
    );
    assert!(!keputusan_worker(&lain).send_input_boleh());
    let tidak_tahu = KemampuanDesktopVirtual {
        tersedia: false,
        di_desktop_aktif: None,
        id_desktop: None,
        catatan: String::new(),
    };
    assert_eq!(
        keputusan_worker(&tidak_tahu),
        KeputusanWorker::TidakDiketahuiPolaSaja
    );
    assert_eq!(hwnd_dari_id_jendela("hwnd:42").unwrap(), 42);
    for jahat in ["hwnd:0", "hwnd:", "hwnd:-1", "hwnd:4a", "42", "hwnd: 42"] {
        assert!(hwnd_dari_id_jendela(jahat).is_err(), "{jahat}");
    }
    #[cfg(not(windows))]
    assert!(semar::sembuh::periksa_desktop_virtual(42).is_err());
}

// ----------------------------------------------------------------
// Trait desktop: bawaan jujur + sembuhkan_selector
// ----------------------------------------------------------------

struct DesktopDummy {
    elements: Vec<ElementSnapshot>,
}

impl Desktop for DesktopDummy {
    fn type_text(&self, _text: &str) -> Result<(), String> {
        Ok(())
    }
    fn press_key(&self, _combo: &str) -> Result<(), String> {
        Ok(())
    }
    fn move_mouse(&self, _x: i32, _y: i32) -> Result<(), String> {
        Ok(())
    }
    fn click_mouse(&self, _b: MouseButton, _c: u32, _at: Option<(i32, i32)>) -> Result<(), String> {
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
        Ok(self.elements.clone())
    }
}

#[test]
fn trait_tanpa_fokus_bawaan_gagal_jujur_dan_sembuhkan_bekerja() {
    let desktop = DesktopDummy {
        elements: vec![elemen(
            "aid:simpan",
            "Simpan",
            ElementRole::Button,
            Some(batas(400, 300)),
        )],
    };
    let identity = ElementIdentity {
        snapshot_id: "s".to_string(),
        element_id: "aid:simpan".to_string(),
        app: "notepad.exe".to_string(),
        window_id: "hwnd:42".to_string(),
        role: ElementRole::Button,
        name: "Simpan".to_string(),
        bounds: Some(batas(10, 10)),
    };
    assert!(desktop.activate_element_tanpa_fokus(&identity).is_err());
    assert!(desktop
        .type_in_element_tanpa_fokus(&identity, "halo")
        .is_err());
    assert!(desktop.periksa_desktop_virtual("hwnd:42").is_err());
    let gagal = Selector {
        app: "notepad.exe".to_string(),
        element_id: "aid:simpan".to_string(),
        role: ElementRole::Button,
        name: "Simpan".to_string(),
        bounds: Some(batas(10, 10)),
    };
    let patch = desktop.sembuhkan_selector(0, &gagal, &[]).unwrap();
    assert_eq!(patch.baru.bounds, Some(batas(400, 300)));
}

// ----------------------------------------------------------------
// CDP konteks terisolasi
// ----------------------------------------------------------------

#[test]
fn url_latar_menolak_loopback_privat_metadata() {
    for boleh in [
        "about:blank",
        "https://contoh.id/artikel",
        "http://8.8.8.8/",
        "https://sub.contoh.co.id:8443/x?y=1",
    ] {
        assert!(url_latar_boleh(boleh), "{boleh} wajib boleh");
    }
    for jahat in [
        "http://127.0.0.1/",
        "http://127.0.0.2:8080/",
        "http://localhost/",
        "http://app.localhost/",
        "http://[::1]/",
        "http://[::ffff:127.0.0.1]/",
        "http://10.0.0.5/",
        "http://192.168.1.1/",
        "http://172.16.0.1/",
        "http://169.254.169.254/latest/meta-data/",
        "http://metadata.google.internal/",
        "http://metadata/",
        "http://0.0.0.0/",
        "http://2130706433/",
        "http://0x7f000001/",
        "http://0177.0.0.1/",
        "http://127.1/",
        "https://contoh.id:9222/",
        "https://pengguna:sandi@contoh.id/",
        "file:///etc/passwd",
        "javascript:alert(1)",
        "chrome://settings",
        "https://contoh.id\\@127.0.0.1/",
    ] {
        assert!(!url_latar_boleh(jahat), "{jahat} wajib ditolak");
    }
}

/// Transport simulasi: mencatat (method, params) dan
/// menjawab menurut skrip per method; method di daftar
/// `gagal` dijawab galat CDP.
#[derive(Default)]
struct MockCdp {
    terkirim: Vec<(String, Value)>,
    antrean: VecDeque<String>,
    gagal: Vec<String>,
}

impl WsTransport for MockCdp {
    fn send_text(&mut self, text: &str) -> Result<(), String> {
        let pesan = parse(text)?;
        let id = pesan.get("id").and_then(Value::as_u64).unwrap_or(0);
        let method = pesan
            .get("method")
            .and_then(Value::as_str)
            .unwrap_or("")
            .to_string();
        let params = pesan.get("params").cloned().unwrap_or(Value::Null);
        self.terkirim.push((method.clone(), params));
        let jawaban = if self.gagal.iter().any(|m| m == &method) {
            format!("{{\"id\":{id},\"error\":{{\"message\":\"gagal simulasi {method}\"}}}}")
        } else {
            let result = match method.as_str() {
                "Target.createBrowserContext" => "{\"browserContextId\":\"ctx-1\"}",
                "Target.createTarget" => "{\"targetId\":\"target-1\"}",
                "Target.attachToTarget" => "{\"sessionId\":\"sesi-1\"}",
                "Page.navigate" => "{\"frameId\":\"frame-1\"}",
                "Runtime.evaluate" => "{\"result\":{\"value\":\"isi halaman\"}}",
                _ => "{}",
            };
            format!("{{\"id\":{id},\"result\":{result}}}")
        };
        self.antrean.push_back(jawaban);
        Ok(())
    }

    fn recv_text(&mut self) -> Result<String, String> {
        self.antrean
            .pop_front()
            .ok_or_else(|| "antrean mock kosong".to_string())
    }
}

fn methods(mock: &MockCdp) -> Vec<&str> {
    mock.terkirim.iter().map(|(m, _)| m.as_str()).collect()
}

#[test]
fn konteks_terisolasi_latar_tanpa_mencuri_fokus() {
    let client = CdpClient::new(MockCdp::default());
    let mut konteks = KonteksTerisolasi::buka(client, "https://contoh.id/").unwrap();
    assert_eq!(konteks.browser_context_id, "ctx-1");
    assert_eq!(konteks.target_id, "target-1");
    assert_eq!(konteks.session_id, "sesi-1");
    konteks.navigasi("https://contoh.id/lain").unwrap();
    // Navigasi internal ditolak tanpa mengirim apa pun.
    let sebelum = konteks.transport().terkirim.len();
    assert!(konteks.navigasi("http://127.0.0.1:9222/json").is_err());
    assert_eq!(konteks.transport().terkirim.len(), sebelum);
    assert_eq!(konteks.navigasi_ditolak, 1);
    assert_eq!(konteks.teks_halaman(100).unwrap(), "isi halaman");

    let terkirim = konteks.transport().terkirim.clone();
    assert_eq!(
        terkirim.iter().map(|(m, _)| m.as_str()).collect::<Vec<_>>(),
        vec![
            "Target.createBrowserContext",
            "Target.createTarget",
            "Target.attachToTarget",
            "Page.navigate",
            "Runtime.evaluate",
        ]
    );
    // Konteks dibuang saat detach; target latar di dalam
    // konteks itu, bukan tab pemilik.
    assert_eq!(
        terkirim[0]
            .1
            .get("disposeOnDetach")
            .and_then(Value::as_bool),
        Some(true)
    );
    assert_eq!(
        terkirim[1].1.get("background").and_then(Value::as_bool),
        Some(true)
    );
    assert_eq!(
        terkirim[1]
            .1
            .get("browserContextId")
            .and_then(Value::as_str),
        Some("ctx-1")
    );
    for (method, _) in &terkirim {
        assert!(
            method != "Target.activateTarget" && method != "Page.bringToFront",
            "konteks latar tidak boleh mencuri fokus: {method}"
        );
    }
    konteks.tutup().unwrap();
}

#[test]
fn konteks_terisolasi_membersihkan_saat_gagal_di_tengah() {
    // createTarget gagal: konteks yang sudah dibuat dibuang.
    let mut mock = MockCdp::default();
    mock.gagal.push("Target.createTarget".to_string());
    let hasil = KonteksTerisolasi::buka(CdpClient::new(mock), "https://contoh.id/");
    assert!(hasil.is_err());

    // attach gagal: target ditutup lalu konteks dibuang,
    // urutannya terbaca dari transport yang dikembalikan
    // lewat galat? Transport tertelan klien, jadi buktikan
    // lewat skrip kedua dengan penanda bersama.
    let mut mock = MockCdp::default();
    mock.gagal.push("Target.attachToTarget".to_string());
    let hasil = KonteksTerisolasi::buka(CdpClient::new(mock), "https://contoh.id/");
    assert!(hasil.is_err());

    // URL jahat sejak awal: tidak ada yang dikirim.
    let hasil = KonteksTerisolasi::buka(
        CdpClient::new(MockCdp::default()),
        "http://169.254.169.254/",
    );
    assert!(hasil.is_err());
}

#[test]
fn konteks_terisolasi_pembersihan_tercatat_di_transport() {
    // Versi tercatat: buka gagal di attach, lalu periksa
    // method pembersihan benar-benar terkirim berurutan.
    struct MockBersama(Rc<std::cell::RefCell<MockCdp>>);
    impl WsTransport for MockBersama {
        fn send_text(&mut self, text: &str) -> Result<(), String> {
            self.0.borrow_mut().send_text(text)
        }
        fn recv_text(&mut self) -> Result<String, String> {
            self.0.borrow_mut().recv_text()
        }
    }
    let bersama = Rc::new(std::cell::RefCell::new(MockCdp::default()));
    bersama
        .borrow_mut()
        .gagal
        .push("Target.attachToTarget".to_string());
    let hasil = KonteksTerisolasi::buka(
        CdpClient::new(MockBersama(bersama.clone())),
        "https://contoh.id/",
    );
    assert!(hasil.is_err());
    assert_eq!(
        methods(&bersama.borrow()),
        vec![
            "Target.createBrowserContext",
            "Target.createTarget",
            "Target.attachToTarget",
            "Target.closeTarget",
            "Target.disposeBrowserContext",
        ]
    );
}
