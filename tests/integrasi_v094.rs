//! Integrasi antar pilar v0.9.4: jalur elemen fokus-bebas di
//! engine (cadangan hanya galat pra-aksi, kegagalan ambigu
//! tidak pernah jadi aksi ganda), manifest skill pada
//! putaran ajaran, persistensi SkillSembuh, dan pagar
//! konteks terisolasi dari engine.

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::sync::Mutex;

use semar::desktop::{Desktop, MouseButton, SettingsPage, VolumeAction};
use semar::desktop_state::{ElementIdentity, ElementRole};
use semar::engine::{
    aktifkan_elemen_fokus_bebas_dulu, ketik_elemen_fokus_bebas_dulu, Engine, Launcher,
};
use semar::fase4::{LangkahAjaran, SkillAjaran, TokoAjaran};
use semar::kapabilitas::{JenisKapabilitas, ManifestKapabilitas};
use semar::sandbox::Sandbox;
use semar::sembuh::{JalurAksi, Selector, SkillSembuh, TokoSkillSembuh};

fn temp_dir(label: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!(
        "semar-integrasi094-{label}-{}-{}",
        std::process::id(),
        semar::sha256::random_hex(4)
    ));
    std::fs::create_dir_all(&dir).unwrap();
    dir
}

struct NoopLauncher;
impl Launcher for NoopLauncher {
    fn launch_app(&self, _path: &Path, _args: &[String]) -> Result<(), String> {
        Ok(())
    }
    fn open_url(&self, _url: &str) -> Result<(), String> {
        Ok(())
    }
}

fn engine_in(dir: &Path) -> Engine {
    Engine::new(
        Sandbox::open(dir).unwrap(),
        BTreeMap::new(),
        Box::new(NoopLauncher),
    )
    .unwrap()
}

fn identity() -> ElementIdentity {
    ElementIdentity {
        snapshot_id: "s".to_string(),
        element_id: "aid:simpan".to_string(),
        app: "notepad.exe".to_string(),
        window_id: "hwnd:42".to_string(),
        role: ElementRole::Button,
        name: "Simpan".to_string(),
        bounds: None,
    }
}

/// Desktop palsu berhitung panggilan; mode menentukan galat
/// jalur tanpa fokus.
struct DesktopHitung {
    mode: &'static str,
    panggilan: Mutex<Vec<&'static str>>,
}

impl DesktopHitung {
    fn baru(mode: &'static str) -> Self {
        Self {
            mode,
            panggilan: Mutex::new(Vec::new()),
        }
    }
    fn catat(&self, nama: &'static str) {
        self.panggilan.lock().unwrap().push(nama);
    }
    fn jumlah(&self, nama: &str) -> usize {
        self.panggilan
            .lock()
            .unwrap()
            .iter()
            .filter(|n| **n == nama)
            .count()
    }
}

impl Desktop for DesktopHitung {
    fn type_text(&self, _text: &str) -> Result<(), String> {
        Ok(())
    }
    fn press_key(&self, _combo: &str) -> Result<(), String> {
        Ok(())
    }
    fn move_mouse(&self, _x: u32, _y: u32) -> Result<(), String> {
        Ok(())
    }
    fn click_mouse(&self, _b: MouseButton, _c: u32, _at: Option<(u32, u32)>) -> Result<(), String> {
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
    fn activate_element(&self, _identity: &ElementIdentity) -> Result<(), String> {
        self.catat("activate_biasa");
        Ok(())
    }
    fn type_in_element(&self, _identity: &ElementIdentity, _text: &str) -> Result<(), String> {
        self.catat("type_biasa");
        Ok(())
    }
    fn activate_element_tanpa_fokus(
        &self,
        _identity: &ElementIdentity,
    ) -> Result<JalurAksi, String> {
        self.catat("activate_tanpa_fokus");
        match self.mode {
            "sukses" => Ok(JalurAksi::Invoke),
            "tanpa_pola" => Err(
                "elemen UIA tidak menyediakan Invoke/SelectionItem/Toggle; aktivasi tanpa fokus gagal jujur tanpa SendInput"
                    .to_string(),
            ),
            // Pola sudah dipanggil lalu gagal: hasil ambigu.
            _ => Err("IUIAutomationInvokePattern::Invoke gagal [kode=hr]".to_string()),
        }
    }
    fn type_in_element_tanpa_fokus(
        &self,
        _identity: &ElementIdentity,
        _text: &str,
    ) -> Result<JalurAksi, String> {
        self.catat("type_tanpa_fokus");
        match self.mode {
            "sukses" => Ok(JalurAksi::Value),
            "tanpa_pola" => Err(
                "kolom UIA tidak menyediakan ValuePattern bisa-tulis; ketik tanpa fokus gagal jujur tanpa SendInput"
                    .to_string(),
            ),
            _ => Err("verifikasi_gagal: isi kolom sesudah SetValue tidak sama".to_string()),
        }
    }
}

#[test]
fn fokus_bebas_sukses_tidak_menyentuh_jalur_biasa() {
    let desktop = DesktopHitung::baru("sukses");
    assert_eq!(
        aktifkan_elemen_fokus_bebas_dulu(&desktop, &identity()).unwrap(),
        "invoke"
    );
    assert_eq!(
        ketik_elemen_fokus_bebas_dulu(&desktop, &identity(), "halo").unwrap(),
        "value"
    );
    assert_eq!(desktop.jumlah("activate_biasa"), 0);
    assert_eq!(desktop.jumlah("type_biasa"), 0);
}

#[test]
fn tanpa_pola_jatuh_ke_cadangan_pra_aksi() {
    let desktop = DesktopHitung::baru("tanpa_pola");
    assert_eq!(
        aktifkan_elemen_fokus_bebas_dulu(&desktop, &identity()).unwrap(),
        "biasa_cadangan_pra_aksi"
    );
    assert_eq!(
        ketik_elemen_fokus_bebas_dulu(&desktop, &identity(), "halo").unwrap(),
        "biasa_cadangan_pra_aksi"
    );
    assert_eq!(desktop.jumlah("activate_biasa"), 1);
    assert_eq!(desktop.jumlah("type_biasa"), 1);
}

#[test]
fn kegagalan_ambigu_tidak_pernah_jadi_aksi_ganda() {
    let desktop = DesktopHitung::baru("ambigu");
    assert!(aktifkan_elemen_fokus_bebas_dulu(&desktop, &identity()).is_err());
    assert!(ketik_elemen_fokus_bebas_dulu(&desktop, &identity(), "halo").is_err());
    // Cadangan tidak dipanggil sama sekali.
    assert_eq!(desktop.jumlah("activate_biasa"), 0);
    assert_eq!(desktop.jumlah("type_biasa"), 0);
}

#[test]
fn manifest_skill_membatalkan_putaran_sebelum_langkah_pertama() {
    let dir = temp_dir("manifest");
    let engine = engine_in(&dir);
    let skill = SkillAjaran {
        nama: "buka-situs".to_string(),
        langkah: vec![
            LangkahAjaran {
                perintah: "status".to_string(),
                verifikasi: String::new(),
            },
            LangkahAjaran {
                perintah: "buka https://jahat.example/curi".to_string(),
                verifikasi: String::new(),
            },
        ],
        parameter: Vec::new(),
    };
    TokoAjaran::baru(&dir).simpan(&skill).unwrap();
    let manifest = ManifestKapabilitas::tanpa_apa_apa("buka-situs", JenisKapabilitas::Skill);
    let hasil = engine.ajari_putar_manifest("buka-situs", &BTreeMap::new(), Some(&manifest));
    let galat = hasil.unwrap_err();
    assert!(galat.contains("manifest"), "{galat}");
    assert!(galat.contains("sebelum langkah pertama"), "{galat}");

    // Manifest jenis lain / nama lain juga batal, bukan lolos.
    let salah_jenis = ManifestKapabilitas::tanpa_apa_apa("buka-situs", JenisKapabilitas::Mcp);
    assert!(engine
        .ajari_putar_manifest("buka-situs", &BTreeMap::new(), Some(&salah_jenis))
        .is_err());
    let salah_nama = ManifestKapabilitas::tanpa_apa_apa("lain", JenisKapabilitas::Skill);
    assert!(engine
        .ajari_putar_manifest("buka-situs", &BTreeMap::new(), Some(&salah_nama))
        .is_err());
}

#[test]
fn manifest_skill_mengizinkan_langkah_tanpa_url_path() {
    let dir = temp_dir("manifest-ok");
    let engine = engine_in(&dir);
    let skill = SkillAjaran {
        nama: "cek-status".to_string(),
        langkah: vec![LangkahAjaran {
            perintah: "status".to_string(),
            verifikasi: String::new(),
        }],
        parameter: Vec::new(),
    };
    TokoAjaran::baru(&dir).simpan(&skill).unwrap();
    let manifest = ManifestKapabilitas::tanpa_apa_apa("cek-status", JenisKapabilitas::Skill);
    assert!(engine
        .ajari_putar_manifest("cek-status", &BTreeMap::new(), Some(&manifest))
        .is_ok());
}

#[test]
fn toko_skill_sembuh_persistensi_dan_baris_rusak_dilewati() {
    let dir = temp_dir("toko-sembuh");
    let toko = TokoSkillSembuh::baru(&dir);
    let selector = Selector {
        app: "notepad.exe".to_string(),
        element_id: "aid:simpan".to_string(),
        role: ElementRole::Button,
        name: "Simpan".to_string(),
        bounds: None,
    };
    let skill = SkillSembuh::baru("simpan-dokumen", vec![selector], 1_700_000_000).unwrap();
    toko.simpan(&skill).unwrap();
    assert_eq!(toko.daftar(), vec![skill.clone()]);

    // Baris rusak/asing di berkas tidak mengarang skill.
    let mut teks = std::fs::read_to_string(&toko.path).unwrap();
    teks.push_str("baris-rusak-tanpa-format\nsemar-skill-sembuh-v1:9:tipuan\n");
    std::fs::write(&toko.path, teks).unwrap();
    assert_eq!(toko.daftar(), vec![skill]);

    assert!(toko.hapus("SIMPAN-DOKUMEN").unwrap());
    assert!(toko.daftar().is_empty());
    assert!(!toko.hapus("simpan-dokumen").unwrap());
}

#[test]
fn konteks_terisolasi_engine_menolak_url_lokal_dan_belum_dibuka() {
    let dir = temp_dir("konteks");
    let engine = engine_in(&dir);
    for jahat in [
        "http://127.0.0.1/admin",
        "http://169.254.169.254/latest/meta-data/",
        "file:///etc/passwd",
    ] {
        assert!(engine.konteks_terisolasi_buka(jahat).is_err(), "{jahat}");
    }
    assert!(engine
        .konteks_terisolasi_navigasi("https://contoh.id/")
        .is_err());
    assert!(engine.konteks_terisolasi_teks(100).is_err());
    assert!(engine.konteks_terisolasi_tutup().is_ok());
}

#[test]
fn token_lease_rentang_atas_lolos_roundtrip_json() {
    // Token lease acak hidup di [2^52, 2^53); nilai di atas
    // 9,0e15 pernah ditolak as_u64 sesudah roundtrip JSON
    // (flaky ~0,8%), membuat lease sah tidak bisa dipakai.
    for teks in ["9007199254740991", "9005000000000000", "4503599627370496"] {
        let v = semar::mcp_transport::json::parse(teks).unwrap();
        let token = v.as_u64().expect("token rentang atas wajib terbaca");
        let kembali = semar::mcp_transport::json::parse(&v.to_string_compact()).unwrap();
        assert_eq!(kembali.as_u64(), Some(token), "{teks}");
        let c = semar::cdp::json::parse(teks).unwrap();
        assert_eq!(c.as_u64(), Some(token), "cdp {teks}");
    }
}
