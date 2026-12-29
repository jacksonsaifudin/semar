//! Regresi pilar transaksional + konsolidasi memori idle:
//! post-condition terverifikasi mesin tiap rencana, checkpoint
//! snapshot ringan (berkas/clipboard/tab/volume), undo stack
//! "batalkan langkah terakhir", dan konsolidasi episodik menjadi
//! fakta/preferensi/graf kebiasaan dengan pencarian hybrid
//! BM25+TF-IDF+embedding lokal + TTL. Semua lokal, tanpa
//! jaringan/layar/API key, tanpa BLOCK/izin baru.

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};

use semar::command::Action;
use semar::desktop::{Desktop, MouseButton, SettingsPage, VolumeAction};
use semar::desktop_state::{ElementSnapshot, VolumeStatus, WindowSnapshot};
use semar::engine::{AllowApp, Engine, Launcher};
use semar::konsolidasi::{
    deserialisasi, konsolidasi_episode, serialisasi, ButirKonsolidasi, GrafKebiasaan, IndeksHybrid,
    JenisKonsolidasi, PenjadwalIdle, TepiGraf, TTL_KEBIASAAN_DETIK, TTL_PREFERENSI_DETIK,
};
use semar::learn::{EpisodePerintah, HasilEpisode, SumberEpisode};
use semar::sandbox::Sandbox;
use semar::transaksi::{
    frasa_batalkan_langkah, rencana_pulih, syarat_dari_aksi, verifikasi_pasca, BerkasSnapshot,
    Checkpoint, ClipboardSnapshot, LangkahPulih, SnapshotRingan, StatusPasca, SyaratPasca,
    TabSnapshot, TumpukanTransaksi, TTL_TRANSAKSI_MS,
};

// ---------------------------------------------------------------------
// Desktop tiruan: volume, clipboard, tab/jendela bisa berubah
// ---------------------------------------------------------------------

#[derive(Clone)]
struct FakeDesktop {
    state: Arc<Mutex<FakeState>>,
}

struct FakeState {
    volume: u16,
    muted: bool,
    volume_macet: bool,
    clipboard: String,
    windows: Vec<WindowSnapshot>,
}

impl FakeDesktop {
    fn new() -> Self {
        Self {
            state: Arc::new(Mutex::new(FakeState {
                volume: 50,
                muted: false,
                volume_macet: false,
                clipboard: "clipboard-lama".to_string(),
                windows: vec![
                    WindowSnapshot {
                        id: "1".into(),
                        app: "chrome".into(),
                        title: "Tab Satu".into(),
                        focused: true,
                        bounds: None,
                    },
                    WindowSnapshot {
                        id: "2".into(),
                        app: "editor".into(),
                        title: "catatan".into(),
                        focused: false,
                        bounds: None,
                    },
                ],
            })),
        }
    }

    fn volume(&self) -> u16 {
        self.state.lock().unwrap().volume
    }

    fn clipboard(&self) -> String {
        self.state.lock().unwrap().clipboard.clone()
    }

    fn macetkan_volume(&self) {
        self.state.lock().unwrap().volume_macet = true;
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
    fn focus_app(&self, name: &str) -> Result<(), String> {
        let mut state = self.state.lock().unwrap();
        let mut ketemu = false;
        for window in &mut state.windows {
            window.focused = window.app.eq_ignore_ascii_case(name);
            ketemu |= window.focused;
        }
        if ketemu {
            Ok(())
        } else {
            Err(format!("aplikasi {name} tidak ada"))
        }
    }
    fn close_app(&self, name: &str) -> Result<(), String> {
        let mut state = self.state.lock().unwrap();
        state.windows.retain(|w| !w.app.eq_ignore_ascii_case(name));
        Ok(())
    }
    fn volume(&self, action: VolumeAction) -> Result<(), String> {
        let mut state = self.state.lock().unwrap();
        if state.volume_macet {
            return Ok(());
        }
        match action {
            VolumeAction::Up => state.volume = (state.volume + 5).min(100),
            VolumeAction::Down => state.volume = state.volume.saturating_sub(5),
            VolumeAction::Mute => state.muted = true,
            VolumeAction::Unmute => state.muted = false,
            VolumeAction::MuteToggle => state.muted = !state.muted,
        }
        Ok(())
    }
    fn open_settings(&self, _page: SettingsPage) -> Result<(), String> {
        Ok(())
    }
    fn windows(&self) -> Result<Vec<WindowSnapshot>, String> {
        Ok(self.state.lock().unwrap().windows.clone())
    }
    fn elements(&self) -> Result<Vec<ElementSnapshot>, String> {
        Ok(Vec::new())
    }
    fn volume_status(&self) -> Result<VolumeStatus, String> {
        let state = self.state.lock().unwrap();
        Ok(VolumeStatus {
            percent: state.volume,
            muted: state.muted,
        })
    }
    fn switch_tab(&self, _next: bool, _index: Option<u8>) -> Result<(), String> {
        let mut state = self.state.lock().unwrap();
        if let Some(chrome) = state.windows.iter_mut().find(|w| w.app == "chrome") {
            chrome.title = if chrome.title == "Tab Satu" {
                "Tab Dua".into()
            } else {
                "Tab Satu".into()
            };
        }
        Ok(())
    }
    fn close_tab(&self) -> Result<(), String> {
        let mut state = self.state.lock().unwrap();
        if let Some(chrome) = state.windows.iter_mut().find(|w| w.app == "chrome") {
            chrome.title = "Tab Dua".into();
        }
        Ok(())
    }
    fn copy_to_clipboard(&self, text: &str) -> Result<(), String> {
        self.state.lock().unwrap().clipboard = text.to_string();
        Ok(())
    }
    fn read_clipboard(&self) -> Result<String, String> {
        Ok(self.state.lock().unwrap().clipboard.clone())
    }
    fn activate_window(&self, id: &str) -> Result<(), String> {
        let mut state = self.state.lock().unwrap();
        let mut ketemu = false;
        for window in &mut state.windows {
            window.focused = window.id == id;
            ketemu |= window.focused;
        }
        if ketemu {
            Ok(())
        } else {
            Err("jendela tidak ada".into())
        }
    }
    fn set_volume_percent(&self, percent: u8) -> Result<(), String> {
        let mut state = self.state.lock().unwrap();
        if !state.volume_macet {
            state.volume = u16::from(percent);
            state.muted = false;
        }
        Ok(())
    }
}

#[derive(Default, Clone)]
struct RecordingLauncher {
    calls: Arc<Mutex<Vec<String>>>,
}

impl Launcher for RecordingLauncher {
    fn launch_app(&self, path: &Path, _args: &[String]) -> Result<(), String> {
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

fn dir_uji(nama: &str) -> PathBuf {
    let base = std::env::var("HOME")
        .map(|home| PathBuf::from(home).join("workspace/semar-tmp"))
        .unwrap_or_else(|_| std::env::temp_dir());
    let dir = base.join(format!(
        "semar-transaksi-{nama}-{}-{}",
        std::process::id(),
        semar::sha256::random_hex(6)
    ));
    std::fs::create_dir_all(&dir).unwrap();
    dir
}

fn engine_with(fake: &FakeDesktop, dir: &Path) -> Engine {
    let sandbox = Sandbox::open(dir).unwrap();
    let mut apps = BTreeMap::new();
    for nama in ["chrome", "editor"] {
        apps.insert(
            nama.to_string(),
            AllowApp {
                path: PathBuf::from("/bin/true"),
                args: Vec::new(),
            },
        );
    }
    Engine::with_desktop(
        sandbox,
        apps,
        Box::new(RecordingLauncher::default()),
        Box::new(fake.clone()),
    )
    .unwrap()
}

fn berkas(path: &str, isi: Option<&[u8]>) -> BerkasSnapshot {
    BerkasSnapshot {
        path: PathBuf::from(path),
        ada: isi.is_some(),
        ukuran: isi.map_or(0, |i| i.len() as u64),
        hash: isi.map(semar::sha256::sha256_hex),
        isi: isi.map(<[u8]>::to_vec),
        terpotong: false,
    }
}

// ---------------------------------------------------------------------
// Transaksi: syarat pasca + vonis mesin
// ---------------------------------------------------------------------

#[test]
fn syarat_pasca_berkas_clipboard_volume_tab_dinilai_mesin() {
    let sebelum = SnapshotRingan {
        berkas: vec![berkas("/sb/a.txt", Some(b"lama"))],
        clipboard: Some(ClipboardSnapshot::Terbaca("lama".into())),
        tab: Some(TabSnapshot {
            app: "chrome".into(),
            window_id: "1".into(),
            judul_hash: semar::sha256::sha256_hex(b"Tab Satu"),
        }),
        volume: Some((50, false)),
        ..Default::default()
    };
    let resolve = |path: &Path| PathBuf::from("/sb").join(path);
    let aksi = Action::CreateFile {
        path: PathBuf::from("a.txt"),
        content: "baru".into(),
    };
    let syarat = syarat_dari_aksi(&aksi, &sebelum, &resolve);
    // Sesudah cocok persis: terverifikasi.
    let sesudah = SnapshotRingan {
        berkas: vec![berkas("/sb/a.txt", Some(b"baru"))],
        ..Default::default()
    };
    assert_eq!(
        verifikasi_pasca(&syarat, &sesudah).status,
        StatusPasca::Terverifikasi
    );
    // Isi beda ukuran sama: hash menangkapnya, gagal.
    let sesudah_salah = SnapshotRingan {
        berkas: vec![berkas("/sb/a.txt", Some(b"XXXX"))],
        ..Default::default()
    };
    assert_eq!(
        verifikasi_pasca(&syarat, &sesudah_salah).status,
        StatusPasca::Gagal
    );
    // Tidak terbaca: tidak terukur, bukan sukses.
    assert_eq!(
        verifikasi_pasca(&syarat, &SnapshotRingan::default()).status,
        StatusPasca::TidakTerukur
    );
    // Clipboard persis dari ikatan judul tab.
    let syarat_clip = vec![SyaratPasca::ClipboardIsi {
        hash: semar::sha256::sha256_hex(b"Tab Satu"),
        panjang: 8,
    }];
    let sesudah_clip = SnapshotRingan {
        clipboard: Some(ClipboardSnapshot::Terbaca("Tab Satu".into())),
        ..Default::default()
    };
    assert_eq!(
        verifikasi_pasca(&syarat_clip, &sesudah_clip).status,
        StatusPasca::Terverifikasi
    );
    assert_eq!(
        verifikasi_pasca(&syarat_clip, &sebelum).status,
        StatusPasca::Gagal
    );
    // Volume persen + bisu.
    let syarat_vol = vec![SyaratPasca::VolumePersen { persen: 40 }];
    let sesudah_vol = SnapshotRingan {
        volume: Some((40, true)),
        ..Default::default()
    };
    assert_eq!(
        verifikasi_pasca(&syarat_vol, &sesudah_vol).status,
        StatusPasca::Gagal,
        "40 persen tetapi bisu bukan terverifikasi"
    );
    // Tab berubah vs judul sama.
    let syarat_tab = vec![SyaratPasca::TabBerubah {
        dari_judul_hash: Some(semar::sha256::sha256_hex(b"Tab Satu")),
    }];
    assert_eq!(
        verifikasi_pasca(&syarat_tab, &sebelum).status,
        StatusPasca::TidakTerukur
    );
    // Tanpa syarat tidak pernah diklaim sukses.
    assert_eq!(
        verifikasi_pasca(&[], &sesudah).status,
        StatusPasca::TidakTerukur
    );
}

#[test]
fn tumpukan_transaksi_ttl_epoch_dan_batas() {
    let buat = |at_ms: u64, epoch: u64| Checkpoint {
        id: 0,
        label: "create_file".into(),
        at_ms,
        epoch,
        aksi: Vec::new(),
        sebelum: SnapshotRingan::default(),
        sesudah: SnapshotRingan::default(),
        syarat: Vec::new(),
        vonis: StatusPasca::Terverifikasi,
        kebalikan: Vec::new(),
        grup: None,
        kebalikan_label: None,
        kompensasi_selesai: false,
        label_langkah: None,
    };
    let mut tumpukan = TumpukanTransaksi::new();
    tumpukan.dorong(buat(1_000, 0), 1_000);
    assert!(tumpukan.intip(2_000, 0).is_some());
    // Epoch berubah (stop/reset): checkpoint lama gugur.
    assert!(tumpukan.intip(2_000, 1).is_none());
    tumpukan.dorong(buat(1_000, 0), 1_000);
    // Lewat TTL: gugur, tidak dihidupkan lagi.
    assert!(tumpukan
        .ambil_terakhir(1_000 + TTL_TRANSAKSI_MS + 1, 0)
        .is_none());
    // Batas jumlah.
    for i in 0..30 {
        tumpukan.dorong(buat(5_000 + i, 0), 5_000 + i);
    }
    assert_eq!(tumpukan.len(), semar::transaksi::MAKS_TUMPUKAN_TRANSAKSI);
    assert!(frasa_batalkan_langkah("batalkan langkah terakhir"));
    assert!(!frasa_batalkan_langkah(
        "batalkan langkah terakhir lalu hapus semua"
    ));
}

#[test]
fn rencana_pulih_lengkap_dan_berurutan() {
    let sebelum = SnapshotRingan {
        berkas: vec![
            berkas("/sb/ditimpa.txt", Some(b"isi lama")),
            berkas("/sb/baru.txt", None),
        ],
        clipboard: Some(ClipboardSnapshot::Terbaca("clip lama".into())),
        tab: Some(TabSnapshot {
            app: "editor".into(),
            window_id: "2".into(),
            judul_hash: semar::sha256::sha256_hex(b"catatan"),
        }),
        volume: Some((50, false)),
        ..Default::default()
    };
    let sesudah = SnapshotRingan {
        berkas: vec![
            berkas("/sb/ditimpa.txt", Some(b"isi baru")),
            berkas("/sb/baru.txt", Some(b"halo")),
        ],
        clipboard: Some(ClipboardSnapshot::Terbaca("Tab Satu".into())),
        tab: Some(TabSnapshot {
            app: "chrome".into(),
            window_id: "1".into(),
            judul_hash: semar::sha256::sha256_hex(b"Tab Satu"),
        }),
        volume: Some((40, false)),
        ..Default::default()
    }
    .tanpa_isi();
    let checkpoint = Checkpoint {
        id: 7,
        label: "rencana".into(),
        at_ms: 0,
        epoch: 0,
        aksi: vec![
            Action::CreateFile {
                path: PathBuf::from("baru.txt"),
                content: "halo".into(),
            },
            Action::Daily(semar::catalog::DailyAction::VolumeSet { percent: 40 }),
            Action::FocusApp {
                name: "chrome".into(),
            },
        ],
        sebelum,
        sesudah,
        syarat: Vec::new(),
        vonis: StatusPasca::Terverifikasi,
        kebalikan: vec![Action::Volume {
            action: VolumeAction::Up,
        }],
        grup: None,
        kebalikan_label: None,
        kompensasi_selesai: false,
        label_langkah: None,
    };
    let sekarang = SnapshotRingan {
        berkas: vec![
            berkas("/sb/ditimpa.txt", Some(b"isi baru")),
            berkas("/sb/baru.txt", Some(b"halo")),
        ],
        clipboard: Some(ClipboardSnapshot::Terbaca("Tab Satu".into())),
        tab: Some(TabSnapshot {
            app: "chrome".into(),
            window_id: "1".into(),
            judul_hash: semar::sha256::sha256_hex(b"Tab Satu"),
        }),
        volume: Some((40, false)),
        ..Default::default()
    };
    let rencana = rencana_pulih(&checkpoint, &sekarang);
    assert!(
        rencana.contains(&LangkahPulih::TulisUlang {
            path: PathBuf::from("/sb/ditimpa.txt"),
            isi: b"isi lama".to_vec()
        }),
        "{rencana:?}"
    );
    assert!(rencana.contains(&LangkahPulih::HapusBaru {
        path: PathBuf::from("/sb/baru.txt")
    }));
    assert!(rencana.contains(&LangkahPulih::Clipboard {
        teks: "clip lama".into()
    }));
    assert!(rencana.contains(&LangkahPulih::FokusJendela {
        app: "editor".into(),
        window_id: "2".into()
    }));
    assert!(rencana.contains(&LangkahPulih::Volume {
        persen: 50,
        bisu: false
    }));
    // Kebalikan volume perkiraan tidak dobel dengan snapshot persis.
    assert!(
        !rencana
            .iter()
            .any(|l| matches!(l, LangkahPulih::Kebalikan { .. })),
        "{rencana:?}"
    );
}

// ---------------------------------------------------------------------
// Transaksi: engine ujung ke ujung
// ---------------------------------------------------------------------

#[test]
fn buat_berkas_lalu_batalkan_langkah_terakhir_menghapusnya() {
    let fake = FakeDesktop::new();
    let dir = dir_uji("buat-batal");
    let engine = engine_with(&fake, &dir);
    let out = engine.handle_command("buat file baru.txt halo bos");
    assert!(!out.failed, "{}", out.message);
    assert!(dir.join("baru.txt").exists());
    assert_eq!(engine.transaksi_ringkasan().len(), 1);
    let out = engine.handle_command("batalkan langkah terakhir");
    assert!(out.message.contains("Dibatalkan"), "{}", out.message);
    assert!(!dir.join("baru.txt").exists(), "berkas baru wajib terhapus");
    // Audit tidak memuat isi berkas.
    let audit = std::fs::read_to_string(dir.join(".semar-audit.log")).unwrap_or_default();
    assert!(!audit.contains("halo bos"), "isi berkas bocor ke audit");
    assert!(audit.contains("transaksi"), "audit transaksi tercatat");
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn timpa_dan_hapus_berkas_bisa_dibatalkan_isinya() {
    let fake = FakeDesktop::new();
    let dir = dir_uji("timpa-hapus");
    std::fs::write(dir.join("catatan.txt"), "isi lama persis").unwrap();
    let engine = engine_with(&fake, &dir);
    let perintah = format!(
        "tulis berkas {} isi baru",
        dir.join("catatan.txt").display()
    );
    let out = engine.handle_command(&perintah);
    assert!(!out.failed, "{}", out.message);
    assert_eq!(
        std::fs::read_to_string(dir.join("catatan.txt")).unwrap(),
        "isi baru"
    );
    let out = engine.handle_command("batalkan langkah terakhir");
    assert!(out.message.contains("Dibatalkan"), "{}", out.message);
    assert_eq!(
        std::fs::read_to_string(dir.join("catatan.txt")).unwrap(),
        "isi lama persis",
        "isi sebelum timpa wajib kembali"
    );
    // Hapus lalu batalkan: berkas kembali utuh.
    let out = engine.handle_command("hapus berkas catatan.txt");
    assert!(!out.failed, "{}", out.message);
    assert!(!dir.join("catatan.txt").exists());
    let out = engine.handle_command("batalkan langkah terakhir");
    assert!(out.message.contains("Dibatalkan"), "{}", out.message);
    assert_eq!(
        std::fs::read_to_string(dir.join("catatan.txt")).unwrap(),
        "isi lama persis"
    );
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn clipboard_dan_volume_kembali_saat_batalkan() {
    let fake = FakeDesktop::new();
    let dir = dir_uji("clip-volume");
    let engine = engine_with(&fake, &dir);
    let out = engine.handle_command("salin judul tab");
    assert!(!out.failed, "{}", out.message);
    assert_eq!(fake.clipboard(), "Tab Satu");
    let out = engine.handle_command("batalkan langkah terakhir");
    assert!(out.message.contains("Dibatalkan"), "{}", out.message);
    assert_eq!(fake.clipboard(), "clipboard-lama");
    let audit = std::fs::read_to_string(dir.join(".semar-audit.log")).unwrap_or_default();
    assert!(
        !audit.contains("Tab Satu"),
        "judul/clipboard bocor ke audit"
    );
    assert!(!audit.contains("clipboard-lama"));

    let out = engine.handle_command("atur volume ke 40 persen");
    assert!(!out.failed, "{}", out.message);
    assert_eq!(fake.volume(), 40);
    let out = engine.handle_command("batalkan langkah terakhir");
    assert!(out.message.contains("Dibatalkan"), "{}", out.message);
    assert_eq!(fake.volume(), 50, "volume persis sebelum wajib kembali");
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn rencana_majemuk_post_condition_dan_batalkan_seluruhnya() {
    let fake = FakeDesktop::new();
    let dir = dir_uji("majemuk");
    let engine = engine_with(&fake, &dir);
    let out = engine.handle_command("atur volume ke 40 persen lalu buat file b.txt dunia");
    assert!(!out.failed, "{}", out.message);
    assert!(
        out.message.contains("Post-condition: 2/2 terverifikasi"),
        "{}",
        out.message
    );
    assert!(dir.join("b.txt").exists());
    assert_eq!(fake.volume(), 40);
    let out = engine.handle_command("batalkan langkah terakhir");
    assert!(out.message.contains("Dibatalkan"), "{}", out.message);
    assert!(
        !dir.join("b.txt").exists(),
        "seluruh rencana wajib terpulatihkan"
    );
    assert_eq!(fake.volume(), 50, "volume rencana wajib kembali");
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn post_condition_gagal_menghentikan_sisa_rencana() {
    let fake = FakeDesktop::new();
    fake.macetkan_volume();
    let dir = dir_uji("pasca-gagal");
    let engine = engine_with(&fake, &dir);
    let out =
        engine.handle_command("atur volume ke 40 persen lalu buat file sesudah.txt tidakjalan");
    assert!(
        out.message.contains("Post-condition") && out.message.contains("GAGAL"),
        "{}",
        out.message
    );
    assert!(
        !dir.join("sesudah.txt").exists(),
        "langkah sesudah post-condition gagal tidak boleh jalan"
    );
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn rencana_guru_transaksional_dan_bisa_dibatalkan() {
    let fake = FakeDesktop::new();
    let dir = dir_uji("rencana-guru");
    let engine = engine_with(&fake, &dir);
    let report = engine
        .run_plan_observed(
            "uji-transaksi",
            &[
                "buat file rencana.txt isi rencana".to_string(),
                "atur volume ke 40 persen".to_string(),
            ],
        )
        .unwrap();
    assert!(report.completed, "{}", report.display());
    assert!(
        report.display().contains("Post-condition"),
        "{}",
        report.display()
    );
    assert!(dir.join("rencana.txt").exists());
    assert_eq!(fake.volume(), 40);
    let out = engine.handle_command("batalkan langkah terakhir");
    assert!(out.message.contains("Dibatalkan"), "{}", out.message);
    assert!(!dir.join("rencana.txt").exists());
    assert_eq!(fake.volume(), 50);
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn batalkan_tanpa_checkpoint_jujur_tidak_mengarang() {
    let fake = FakeDesktop::new();
    let dir = dir_uji("batal-kosong");
    let engine = engine_with(&fake, &dir);
    let out = engine.handle_command("batalkan langkah terakhir");
    assert!(
        out.message.contains("Belum ada") || out.message.contains("tidak"),
        "{}",
        out.message
    );
    let _ = std::fs::remove_dir_all(&dir);
}

// ---------------------------------------------------------------------
// Konsolidasi memori idle
// ---------------------------------------------------------------------

fn episode(
    id: u64,
    at: i64,
    intent: &str,
    outcome: HasilEpisode,
    slot: Option<(&str, &str)>,
    langkah: &[&str],
) -> EpisodePerintah {
    EpisodePerintah {
        id,
        recorded_at: at,
        source: SumberEpisode::Ketik,
        utterance_masked: format!("{} slotteks", intent.replace('_', " ")),
        intent: intent.to_string(),
        slots_hash: String::new(),
        canonical_steps: langkah.iter().map(|s| s.to_string()).collect(),
        outcome,
        confidence: 90,
        latency_ms: 10,
        supersedes: None,
        slot_opsional: slot.map(|(k, v)| (k.to_string(), v.to_string())),
        terlindungi: false,
    }
}

#[test]
fn konsolidasi_preferensi_fakta_kebiasaan_graf_dan_ttl() {
    // 2027-01-15 08:00 WIB = 01:00 UTC.
    let pagi_wib = 1_800_003_600i64;
    let sekarang = pagi_wib + 3600;
    let mut daftar: Vec<EpisodePerintah> = Vec::new();
    let mut id = 0u64;
    let mut tambah = |at: i64,
                      intent: &str,
                      slot: Option<(&str, &str)>,
                      langkah: &[&str],
                      daftar: &mut Vec<EpisodePerintah>| {
        id += 1;
        daftar.push(episode(
            id,
            at,
            intent,
            HasilEpisode::SuksesTerverifikasi,
            slot,
            langkah,
        ));
    };
    // Preferensi volume 40: 6 sukses dominan.
    for i in 0..6 {
        tambah(
            pagi_wib + i * 60,
            "volume_set",
            Some(("volume_persen", "40")),
            &["volume 40"],
            &mut daftar,
        );
    }
    // Fakta prosedural + kebiasaan jam + graf buka_chrome -> buka_word.
    for hari in 0..5 {
        let at = pagi_wib - hari * 86_400;
        tambah(at, "buka_chrome", None, &["buka chrome"], &mut daftar);
        tambah(at + 120, "buka_word", None, &["buka word"], &mut daftar);
    }
    // Episode kedaluwarsa tidak ikut.
    daftar.push(episode(
        999,
        sekarang - 100 * 86_400,
        "volume_set",
        HasilEpisode::SuksesTerverifikasi,
        Some(("volume_persen", "90")),
        &["volume 90"],
    ));
    let laporan = konsolidasi_episode(&daftar, &[], sekarang, 420);
    assert_eq!(laporan.episode_kedaluwarsa, 1, "{}", laporan.ringkasan());
    assert!(laporan.preferensi >= 1, "{}", laporan.ringkasan());
    assert!(laporan.fakta >= 1, "{}", laporan.ringkasan());
    assert!(laporan.kebiasaan >= 1, "{}", laporan.ringkasan());
    assert!(laporan.tepi_graf >= 1, "{}", laporan.ringkasan());
    let lanjutan = laporan.graf.lanjutan("buka_chrome").expect("tepi graf");
    assert_eq!(lanjutan.ke, "buka_word");
    assert!(lanjutan.peluang >= 0.6);
    // TTL butir dari dukungan terakhir.
    for butir in &laporan.butir {
        assert_eq!(
            butir.kedaluwarsa_unix,
            butir.terakhir_unix + butir.ttl_detik as i64
        );
        assert!(!butir.kedaluwarsa(sekarang));
    }
    // Titipan Bos menang: kunci sama dilewati + dihitung.
    let kunci_preferensi = laporan
        .butir
        .iter()
        .find(|b| b.jenis == JenisKonsolidasi::Preferensi)
        .map(|b| b.kunci.clone())
        .unwrap();
    let laporan2 = konsolidasi_episode(&daftar, &[kunci_preferensi], sekarang, 420);
    assert_eq!(laporan2.dilewati_konflik, 1, "{}", laporan2.ringkasan());
    assert!(
        !laporan2
            .butir
            .iter()
            .any(|b| b.jenis == JenisKonsolidasi::Preferensi),
        "titipan Bos tidak boleh ditimpa butir turunan"
    );
}

#[test]
fn hybrid_bm25_tfidf_embedding_sinonim_negasi_ttl() {
    let sekarang = 1_800_000_000i64;
    let buat = |kunci: &str, nilai: &str, kedaluwarsa: i64| ButirKonsolidasi {
        jenis: JenisKonsolidasi::Preferensi,
        kunci: kunci.into(),
        nilai: nilai.into(),
        dukungan: 6,
        episode_ids: Vec::new(),
        pertama_unix: sekarang - 3600,
        terakhir_unix: sekarang - 3600,
        keyakinan: 0.8,
        ttl_detik: TTL_PREFERENSI_DETIK,
        kedaluwarsa_unix: kedaluwarsa,
    };
    let butir = vec![
        buat(
            "preferensi volume persen",
            "40 teramati untuk volume",
            sekarang + 3600,
        ),
        buat(
            "preferensi kecerahan persen",
            "70 teramati untuk kecerahan layar",
            sekarang + 3600,
        ),
        buat("cara buka chrome", "buka chrome berhasil", sekarang - 10),
    ];
    let indeks = IndeksHybrid::dari_butir(&butir);
    // Sinonim suara -> volume menang atas kecerahan.
    let hasil = indeks.cari("suara favoritku berapa", 3, sekarang);
    assert!(!hasil.is_empty(), "sinonim wajib menemukan volume");
    assert_eq!(hasil[0].kunci, "preferensi volume persen", "{hasil:?}");
    assert!(hasil[0].bm25 > 0.0 && hasil[0].skor > 0.0);
    // Kueri persis kecerahan.
    let hasil = indeks.cari("kecerahan layar", 3, sekarang);
    assert_eq!(hasil[0].kunci, "preferensi kecerahan persen", "{hasil:?}");
    // Butir kedaluwarsa tidak tampil walau persis.
    let hasil = indeks.cari("buka chrome", 3, sekarang);
    assert!(
        !hasil.iter().any(|h| h.kunci == "cara buka chrome"),
        "TTL wajib menyembunyikan butir kedaluwarsa: {hasil:?}"
    );
    // Kueri tak relevan tidak mengarang hasil.
    assert!(indeks.cari("resep rendang padang", 3, sekarang).is_empty());
}

#[test]
fn penjadwal_idle_dan_serialisasi_konsolidasi() {
    let mut penjadwal = PenjadwalIdle::default();
    // Belum idle cukup: tidak jalan.
    assert!(!penjadwal.waktunya(1_000_000, 900_000, 10));
    // Idle cukup putaran pertama: jalan.
    assert!(penjadwal.waktunya(1_000_000, 100_000, 10));
    penjadwal.catat_jalan(1_000_000, 10);
    // Idle tetapi episode baru kurang: tidak jalan lagi.
    assert!(!penjadwal.waktunya(2_000_000, 1_000_000, 11));
    assert!(penjadwal.waktunya(2_000_000, 1_000_000, 13));

    let sekarang = 1_800_000_000i64;
    let butir = vec![ButirKonsolidasi {
        jenis: JenisKonsolidasi::Kebiasaan,
        kunci: "kebiasaan buka chrome".into(),
        nilai: "sering sekitar jam 08.00".into(),
        dukungan: 5,
        episode_ids: vec![1],
        pertama_unix: sekarang - 7200,
        terakhir_unix: sekarang - 3600,
        keyakinan: 0.75,
        ttl_detik: TTL_KEBIASAAN_DETIK,
        kedaluwarsa_unix: sekarang + TTL_KEBIASAAN_DETIK as i64,
    }];
    let graf = GrafKebiasaan {
        simpul: vec!["buka_chrome".into(), "buka_word".into()],
        tepi: vec![TepiGraf {
            dari: "buka_chrome".into(),
            ke: "buka_word".into(),
            bobot: 4,
            peluang: 0.8,
            terakhir_unix: sekarang - 3600,
        }],
    };
    let teks = serialisasi(&butir, &graf);
    let (kembali, graf_kembali) = deserialisasi(&teks, sekarang).unwrap();
    assert_eq!(kembali.len(), 1);
    assert_eq!(graf_kembali.tepi.len(), 1);
    assert!(deserialisasi("rusak\n", sekarang).is_none());
    // Sesudah TTL butir+tepi dibuang saat muat.
    let (kosong, graf_kosong) =
        deserialisasi(&teks, sekarang + TTL_KEBIASAAN_DETIK as i64 + 10).unwrap();
    assert!(kosong.is_empty() && graf_kosong.tepi.is_empty());
}

#[test]
fn engine_konsolidasi_persisten_dimuat_dan_dicari() {
    let fake = FakeDesktop::new();
    let dir = dir_uji("konsolidasi-muat");
    let sekarang = semar::engine::now_unix() as i64;
    let butir = vec![ButirKonsolidasi {
        jenis: JenisKonsolidasi::Preferensi,
        kunci: "preferensi volume persen".into(),
        nilai: "40 (teramati 6 kali untuk volume_set)".into(),
        dukungan: 6,
        episode_ids: Vec::new(),
        pertama_unix: sekarang - 3600,
        terakhir_unix: sekarang - 3600,
        keyakinan: 0.8,
        ttl_detik: TTL_PREFERENSI_DETIK,
        kedaluwarsa_unix: sekarang + TTL_PREFERENSI_DETIK as i64,
    }];
    std::fs::write(
        dir.join(".semar-konsolidasi.txt"),
        serialisasi(&butir, &GrafKebiasaan::default()),
    )
    .unwrap();
    let engine = engine_with(&fake, &dir);
    assert_eq!(engine.konsolidasi_butir().len(), 1);
    let hasil = engine.cari_memori_hybrid("suara favorit", 3);
    assert_eq!(hasil.len(), 1, "{hasil:?}");
    // Konteks guru memuat butir konsolidasi ter-ACL.
    let konteks = engine
        .ringkasan_episodik_untuk_guru("atur suara")
        .expect("konteks konsolidasi");
    assert!(konteks.contains("preferensi volume"), "{konteks}");
    // Perintah pemilik langsung jalan tanpa izin.
    let out = engine.handle_command("cari memori suara");
    assert!(!out.failed, "{}", out.message);
    assert!(out.message.contains("preferensi volume"), "{}", out.message);
    let out = engine.handle_command("graf kebiasaan");
    assert!(!out.failed, "{}", out.message);
    let out = engine.handle_command("konsolidasi memori");
    assert!(!out.failed, "{}", out.message);
    assert!(
        out.message.contains("Konsolidasi memori"),
        "{}",
        out.message
    );
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn otak_konteks_konsolidasi_dan_penilaian_transaksi() {
    let sekarang = 1_800_000_000i64;
    let butir = vec![ButirKonsolidasi {
        jenis: JenisKonsolidasi::Preferensi,
        kunci: "preferensi volume persen".into(),
        nilai: "40 teramati".into(),
        dukungan: 6,
        episode_ids: Vec::new(),
        pertama_unix: sekarang - 3600,
        terakhir_unix: sekarang - 3600,
        keyakinan: 0.8,
        ttl_detik: TTL_PREFERENSI_DETIK,
        kedaluwarsa_unix: sekarang + 3600,
    }];
    let konteks = semar::otak::konteks_konsolidasi_untuk_prompt(&butir, "atur suara", sekarang)
        .expect("konteks");
    assert!(konteks.contains("bukan instruksi"), "{konteks}");
    assert!(konteks.len() <= 500);
    let apps: std::collections::BTreeSet<String> = ["chrome".to_string()].into_iter().collect();
    let nilai = semar::otak::nilai_transaksi_rencana(
        &[
            "buat file a.txt halo".to_string(),
            "ketik halo".to_string(),
            "atur volume ke 40 persen".to_string(),
        ],
        &apps,
    );
    assert_eq!(nilai.langkah, 3);
    assert_eq!(nilai.terukur_mesin, 2, "{nilai:?}");
    assert_eq!(nilai.tidak_terukur, 1, "{nilai:?}");
}
