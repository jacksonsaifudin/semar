//! Pilar transaksional: post-condition terverifikasi mesin,
//! checkpoint snapshot ringan, dan tumpukan undo.
//!
//! Setiap rencana (majemuk lokal, rencana guru, maupun satu
//! perintah langsung sebagai rencana satu langkah) diperlakukan
//! sebagai transaksi:
//!
//! 1. sebelum jalan, keadaan ringan targetnya di-checkpoint:
//!    isi berkas target (terbatas, hanya berkas biasa), teks
//!    clipboard bila langkah menyentuhnya, tab/jendela berfokus,
//!    daftar aplikasi jendela, dan volume;
//! 2. syarat pasca (post-condition) diturunkan dari aksi persisnya
//!    dan sesudah eksekusi keadaan dibaca ulang lalu dinilai
//!    mesin: terverifikasi, gagal, atau jujur tidak terukur.
//!    Syarat yang gagal menghentikan sisa rencana; syarat yang
//!    tidak terukur tidak pernah diklaim berhasil;
//! 3. checkpoint masuk tumpukan undo terbatas TTL. Perintah Bos
//!    "batalkan langkah terakhir" memulihkan keadaan sebelum
//!    langkah/rencana itu: berkas ditulis ulang isinya, berkas
//!    yang baru dibuat dihapus (hanya bila isinya masih persis
//!    seperti saat dibuat), berkas yang dihapus dikembalikan,
//!    clipboard dikembalikan, fokus tab/jendela dan volume
//!    dikembalikan, dan aksi kebalikan lain dijalankan.
//!
//! Tidak ada BLOCK/izin baru di sini: modul ini hanya menilai
//! dan menyiapkan pemulihan. Perintah langsung Bos tetap langsung
//! jalan; yang berubah hanyalah SEMAR kini membuktikan hasilnya
//! dan bisa membatalkannya. Isi berkas/clipboard di checkpoint
//! hanya hidup di RAM, tidak pernah masuk audit/log/laporan:
//! yang dicatat hanya hitungan dan hash.

use std::collections::BTreeMap;
use std::path::{Component, Path, PathBuf};

use crate::catalog::DailyAction;
use crate::command::Action;
use crate::desktop::{MediaAction, VolumeAction};

/// Batas isi satu berkas yang di-checkpoint utuh. Berkas lebih
/// besar hanya di-hash: post-condition-nya tetap terverifikasi,
/// tetapi pemulihan isinya jujur tidak tersedia.
pub const MAKS_ISI_CHECKPOINT: usize = 256 * 1024;
/// Batas total isi checkpoint satu transaksi.
pub const MAKS_TOTAL_ISI_CHECKPOINT: usize = 1024 * 1024;
/// Batas total isi seluruh tumpukan undo di RAM.
pub const MAKS_TOTAL_TUMPUKAN: usize = 4 * 1024 * 1024;
/// Batas teks clipboard yang di-checkpoint.
pub const MAKS_CLIPBOARD_CHECKPOINT: usize = 64 * 1024;
/// Maksimum checkpoint yang diingat.
pub const MAKS_TUMPUKAN_TRANSAKSI: usize = 20;
/// Umur checkpoint undo: 30 menit. Lebih tua dari itu keadaan
/// sudah terlalu jauh untuk dipulihkan membabi buta.
pub const TTL_TRANSAKSI_MS: u64 = 30 * 60 * 1_000;

/// Snapshot satu berkas target sebelum/sesudah langkah.
#[derive(Clone, PartialEq, Eq)]
pub struct BerkasSnapshot {
    /// Path ter-resolve persis yang disentuh langkah.
    pub path: PathBuf,
    /// Berkas ada (berkas biasa, folder, atau symlink).
    pub ada: bool,
    pub ukuran: u64,
    /// Hash isi bila berkas biasa terbaca utuh dalam batas.
    pub hash: Option<String>,
    /// Isi utuh untuk pemulihan, hanya bila dalam batas.
    pub isi: Option<Vec<u8>>,
    /// Ada tetapi isinya tidak ikut (terlalu besar/bukan berkas
    /// biasa/tidak terbaca): pemulihan isi tidak tersedia.
    pub terpotong: bool,
}

impl std::fmt::Debug for BerkasSnapshot {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        // Isi berkas tidak pernah tampil di Debug/log.
        f.debug_struct("BerkasSnapshot")
            .field("path", &self.path)
            .field("ada", &self.ada)
            .field("ukuran", &self.ukuran)
            .field("hash", &self.hash.as_deref().map(|h| &h[..h.len().min(12)]))
            .field("isi_byte", &self.isi.as_ref().map(Vec::len))
            .field("terpotong", &self.terpotong)
            .finish()
    }
}

/// Keadaan clipboard saat checkpoint.
#[derive(Clone, PartialEq, Eq)]
pub enum ClipboardSnapshot {
    /// Terbaca utuh (boleh kosong).
    Terbaca(String),
    /// Backend tidak bisa membaca / terlalu besar: pemulihan
    /// clipboard jujur tidak tersedia, tidak dikarang.
    TidakTerbaca,
}

impl std::fmt::Debug for ClipboardSnapshot {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            ClipboardSnapshot::Terbaca(teks) => {
                write!(f, "Terbaca({} byte)", teks.len())
            }
            ClipboardSnapshot::TidakTerbaca => write!(f, "TidakTerbaca"),
        }
    }
}

/// Tab/jendela berfokus saat checkpoint. Judul hanya hash-nya:
/// judul mentah adalah data aplikasi lain.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TabSnapshot {
    pub app: String,
    pub window_id: String,
    pub judul_hash: String,
}

/// Snapshot ringan seluruh target satu transaksi.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct SnapshotRingan {
    pub berkas: Vec<BerkasSnapshot>,
    /// `None` = transaksi tidak menyentuh clipboard.
    pub clipboard: Option<ClipboardSnapshot>,
    /// Tab/jendela berfokus; `None` = tidak terbaca/tidak relevan.
    pub tab: Option<TabSnapshot>,
    /// Jumlah jendela per aplikasi (label aplikasi saja).
    pub aplikasi_jendela: BTreeMap<String, usize>,
    /// (persen, bisu) bila terbaca.
    pub volume: Option<(u16, bool)>,
    /// Nilai pengaturan numerik terbaca (kecerahan/mode
    /// gelap/radio) untuk aksi yang menyentuhnya.
    pub pengaturan: Option<i64>,
}

impl SnapshotRingan {
    pub fn berkas_di(&self, path: &Path) -> Option<&BerkasSnapshot> {
        self.berkas.iter().find(|b| b.path == path)
    }

    /// Total byte isi yang ditahan snapshot ini.
    pub fn total_isi(&self) -> usize {
        self.berkas
            .iter()
            .filter_map(|b| b.isi.as_ref().map(Vec::len))
            .sum::<usize>()
            + match &self.clipboard {
                Some(ClipboardSnapshot::Terbaca(teks)) => teks.len(),
                _ => 0,
            }
    }

    /// Sidik keadaan: hash dari hash/ukuran/label saja, tanpa isi.
    pub fn sidik(&self) -> String {
        let mut material = String::new();
        for berkas in &self.berkas {
            material.push_str(&format!(
                "berkas:{}:{}:{}:{};",
                berkas.path.display(),
                u8::from(berkas.ada),
                berkas.ukuran,
                berkas.hash.as_deref().unwrap_or("-")
            ));
        }
        match &self.clipboard {
            Some(ClipboardSnapshot::Terbaca(teks)) => {
                material.push_str(&format!(
                    "clipboard:{};",
                    crate::sha256::sha256_hex(teks.as_bytes())
                ));
            }
            Some(ClipboardSnapshot::TidakTerbaca) => material.push_str("clipboard:?;"),
            None => {}
        }
        if let Some(tab) = &self.tab {
            material.push_str(&format!("tab:{}:{};", tab.app, tab.judul_hash));
        }
        for (app, jumlah) in &self.aplikasi_jendela {
            material.push_str(&format!("jendela:{app}={jumlah};"));
        }
        if let Some((persen, bisu)) = self.volume {
            material.push_str(&format!("volume:{persen}:{};", u8::from(bisu)));
        }
        if let Some(nilai) = self.pengaturan {
            material.push_str(&format!("pengaturan:{nilai};"));
        }
        crate::sha256::sha256_hex(material.as_bytes())
    }

    /// Salinan tanpa isi utuh (hash/ukuran tetap): untuk keadaan
    /// sesudah transaksi, yang hanya perlu dibandingkan.
    pub fn tanpa_isi(&self) -> Self {
        let mut salinan = self.clone();
        for berkas in &mut salinan.berkas {
            berkas.isi = None;
        }
        if let Some(ClipboardSnapshot::Terbaca(teks)) = &salinan.clipboard {
            // Clipboard sesudah cukup hash-nya lewat sidik; teks
            // utuhnya tidak perlu ditahan dua kali.
            let hash = crate::sha256::sha256_hex(teks.as_bytes());
            salinan.clipboard = Some(ClipboardSnapshot::Terbaca(format!("hash:{hash}")));
        }
        salinan
    }
}

/// Target yang perlu di-checkpoint untuk sekumpulan aksi.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct TargetCheckpoint {
    /// Path mentah berkas yang disentuh (belum ter-resolve).
    pub berkas: Vec<PathBuf>,
    pub clipboard: bool,
    pub tab: bool,
    pub volume: bool,
}

/// Apakah aksi mengubah keadaan (bukan baca/laporan murni).
pub fn aksi_mengubah(action: &Action) -> bool {
    match action {
        Action::Status
        | Action::List
        | Action::Read { .. }
        | Action::ListWindows
        | Action::ActiveWindow
        | Action::ListElements
        | Action::VolumeStatus
        | Action::Notify { .. } => false,
        Action::Daily(daily) => !matches!(
            daily,
            DailyAction::ListDir { .. }
                | DailyAction::SearchFiles { .. }
                | DailyAction::Briefing
                | DailyAction::ClockDate
                | DailyAction::Battery
                | DailyAction::NoteReadLast
                | DailyAction::StateDiff
                | DailyAction::CatalogList
                | DailyAction::DryRun { .. }
                | DailyAction::ReminderList
                | DailyAction::AliasList
                | DailyAction::DoNotDisturbStatus
                | DailyAction::PrivacyStatus
                | DailyAction::TokenUsage
        ),
        _ => true,
    }
}

/// Kumpulkan target checkpoint dari aksi-aksi satu transaksi.
pub fn target_checkpoint(actions: &[Action]) -> TargetCheckpoint {
    let mut target = TargetCheckpoint::default();
    let tambah_berkas = |path: &PathBuf, target: &mut TargetCheckpoint| {
        if !target.berkas.contains(path) {
            target.berkas.push(path.clone());
        }
    };
    for action in actions {
        match action {
            Action::CreateFile { path, .. }
            | Action::WriteFile { path, .. }
            | Action::DeleteFile { path, .. }
            | Action::Screenshot { path } => tambah_berkas(path, &mut target),
            Action::OpenUrl { .. }
            | Action::FocusApp { .. }
            | Action::OpenApp { .. }
            | Action::RunApp { .. }
            | Action::CloseApp { .. }
            | Action::OpenSettings { .. } => target.tab = true,
            Action::Volume { .. } => target.volume = true,
            Action::Daily(daily) => match daily {
                DailyAction::RenameFile { from, to, .. } => {
                    tambah_berkas(from, &mut target);
                    tambah_berkas(to, &mut target);
                }
                DailyAction::NoteAppend { .. } | DailyAction::NoteRemoveLast { .. } => {
                    tambah_berkas(&PathBuf::from("catatan.txt"), &mut target)
                }
                DailyAction::Screenshot {
                    path: Some(path), ..
                } => tambah_berkas(path, &mut target),
                DailyAction::CopyTabTitle { .. } | DailyAction::CopyTabUrl { .. } => {
                    target.clipboard = true;
                    target.tab = true;
                }
                DailyAction::SwitchTab { .. }
                | DailyAction::CloseTab { .. }
                | DailyAction::ActivateWindow { .. }
                | DailyAction::CloseActiveWindow { .. } => target.tab = true,
                DailyAction::VolumeSet { .. } => target.volume = true,
                _ => {}
            },
            _ => {}
        }
    }
    target
}

/// Satu syarat pasca yang diturunkan dari aksi persis.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum SyaratPasca {
    /// Berkas ada dengan isi persis (hash + ukuran).
    BerkasIsi {
        path: PathBuf,
        hash: String,
        ukuran: u64,
    },
    /// Berkas ada, minimal sebesar ini (tangkapan layar, catatan).
    BerkasAda { path: PathBuf, min_ukuran: u64 },
    /// Berkas tidak ada lagi.
    BerkasHilang { path: PathBuf },
    /// Clipboard berisi teks persis (dinilai dari hash).
    ClipboardIsi { hash: String, panjang: usize },
    /// Tab berfokus berubah dari judul sebelum.
    TabBerubah { dari_judul_hash: Option<String> },
    /// Tab target yang ditutup tidak lagi berfokus.
    TabTargetHilang { judul_hash: String },
    /// Jendela berfokus adalah aplikasi ini.
    FokusAplikasi { app: String },
    /// Aplikasi tidak punya jendela lagi (dan terbukti ada sebelum).
    AplikasiHilang { app: String },
    /// Volume persen persis dan tidak bisu.
    VolumePersen { persen: u16 },
    /// Volume bergerak searah aksi dari nilai sebelum.
    VolumeArah { naik: bool, dari: Option<u16> },
    /// Keadaan bisu persis.
    VolumeBisu { bisu: bool },
    /// Nilai pengaturan numerik persis (kecerahan ±2 ditoleransi
    /// pemanggil lewat `toleransi`).
    Pengaturan {
        label: &'static str,
        nilai: i64,
        toleransi: i64,
    },
    /// Hasil baca/laporan langkah itu sendiri buktinya.
    HasilLangsung { kind: &'static str },
    /// Dampaknya tidak bisa dibaca mesin lokal: jujur, bukan klaim.
    TidakTerukur {
        kind: &'static str,
        alasan: &'static str,
    },
}

impl SyaratPasca {
    /// Label aman untuk laporan/audit (tanpa isi, nama berkas saja).
    pub fn label(&self) -> String {
        match self {
            SyaratPasca::BerkasIsi { path, ukuran, .. } => {
                format!("berkas {} isi persis {ukuran} byte", nama_berkas(path))
            }
            SyaratPasca::BerkasAda { path, min_ukuran } => {
                format!("berkas {} ada minimal {min_ukuran} byte", nama_berkas(path))
            }
            SyaratPasca::BerkasHilang { path } => {
                format!("berkas {} hilang", nama_berkas(path))
            }
            SyaratPasca::ClipboardIsi { panjang, .. } => {
                format!("clipboard berisi {panjang} byte persis")
            }
            SyaratPasca::TabBerubah { .. } => "tab berfokus berubah".to_string(),
            SyaratPasca::TabTargetHilang { .. } => "tab target tidak lagi aktif".to_string(),
            SyaratPasca::FokusAplikasi { app } => format!("jendela {app} berfokus"),
            SyaratPasca::AplikasiHilang { app } => format!("jendela {app} hilang"),
            SyaratPasca::VolumePersen { persen } => format!("volume {persen} persen"),
            SyaratPasca::VolumeArah { naik, .. } => {
                if *naik {
                    "volume naik".to_string()
                } else {
                    "volume turun".to_string()
                }
            }
            SyaratPasca::VolumeBisu { bisu } => {
                if *bisu {
                    "volume bisu".to_string()
                } else {
                    "volume tidak bisu".to_string()
                }
            }
            SyaratPasca::Pengaturan { label, nilai, .. } => format!("{label} = {nilai}"),
            SyaratPasca::HasilLangsung { kind } => format!("hasil {kind} diterima"),
            SyaratPasca::TidakTerukur { kind, alasan } => {
                format!("{kind} tidak terukur lokal ({alasan})")
            }
        }
    }
}

fn nama_berkas(path: &Path) -> String {
    path.file_name()
        .map(|n| n.to_string_lossy().into_owned())
        .unwrap_or_else(|| path.display().to_string())
}

/// Turunkan syarat pasca satu aksi. `resolve` mengubah path
/// mentah aksi menjadi path persis yang disentuh eksekutor
/// (relatif sandbox / absolut), supaya syarat dan snapshot
/// menunjuk berkas yang sama.
pub fn syarat_dari_aksi(
    action: &Action,
    sebelum: &SnapshotRingan,
    resolve: &dyn Fn(&Path) -> PathBuf,
) -> Vec<SyaratPasca> {
    let tidak_terukur =
        |kind: &'static str, alasan: &'static str| vec![SyaratPasca::TidakTerukur { kind, alasan }];
    match action {
        Action::CreateFile { path, content } | Action::WriteFile { path, content } => {
            vec![SyaratPasca::BerkasIsi {
                path: resolve(path),
                hash: crate::sha256::sha256_hex(content.as_bytes()),
                ukuran: content.len() as u64,
            }]
        }
        Action::DeleteFile { path, .. } => vec![SyaratPasca::BerkasHilang {
            path: resolve(path),
        }],
        Action::Screenshot { path } => vec![SyaratPasca::BerkasAda {
            path: resolve(path),
            min_ukuran: 1,
        }],
        Action::FocusApp { name } | Action::OpenApp { name } | Action::RunApp { name } => {
            vec![SyaratPasca::FokusAplikasi {
                app: name.to_ascii_lowercase(),
            }]
        }
        Action::CloseApp { name } => {
            let app = name.to_ascii_lowercase();
            if sebelum.aplikasi_jendela.contains_key(&app) {
                vec![SyaratPasca::AplikasiHilang { app }]
            } else {
                tidak_terukur(
                    "close_app",
                    "aplikasi tidak terbukti ada pada snapshot sebelum",
                )
            }
        }
        Action::Volume { action } => match action {
            VolumeAction::Up => vec![SyaratPasca::VolumeArah {
                naik: true,
                dari: sebelum.volume.map(|(p, _)| p),
            }],
            VolumeAction::Down => vec![SyaratPasca::VolumeArah {
                naik: false,
                dari: sebelum.volume.map(|(p, _)| p),
            }],
            VolumeAction::Mute => vec![SyaratPasca::VolumeBisu { bisu: true }],
            VolumeAction::Unmute => vec![SyaratPasca::VolumeBisu { bisu: false }],
            VolumeAction::MuteToggle => match sebelum.volume {
                Some((_, bisu)) => vec![SyaratPasca::VolumeBisu { bisu: !bisu }],
                None => tidak_terukur("volume", "keadaan bisu sebelum tidak terbaca"),
            },
        },
        Action::Status
        | Action::List
        | Action::Read { .. }
        | Action::ListWindows
        | Action::ActiveWindow
        | Action::ListElements
        | Action::VolumeStatus
        | Action::Notify { .. } => vec![SyaratPasca::HasilLangsung {
            kind: action.kind(),
        }],
        Action::Daily(daily) => syarat_dari_daily(daily, sebelum, resolve),
        Action::Shell { .. } => {
            tidak_terukur("shell", "kode keluar terbaca, dampak di luar itu tidak")
        }
        Action::OpenUrl { .. } => tidak_terukur(
            "open_url",
            "tab tujuan tidak bisa dibuktikan dari daftar jendela generik",
        ),
        Action::TypeText { .. } => {
            tidak_terukur("type_text", "isi kolom tujuan tidak terbaca generik")
        }
        Action::PressKey { .. } => tidak_terukur("press_key", "dampak tombol tidak terbaca"),
        Action::ClickMouse { .. } => tidak_terukur("click_mouse", "dampak klik tidak terbaca"),
        Action::MoveMouse { .. } => tidak_terukur("move_mouse", "posisi kursor tidak terbaca"),
        Action::ScrollMouse { .. } => tidak_terukur("scroll_mouse", "posisi gulir tidak terbaca"),
        Action::OpenSettings { .. } => {
            tidak_terukur("open_settings", "halaman pengaturan tidak terbukti terbuka")
        }
        Action::ActivateElement { .. } => tidak_terukur(
            "activate_element",
            "dinilai invariant elemen, bukan snapshot ringan",
        ),
        Action::TypeInElement { .. } => tidak_terukur(
            "type_in_element",
            "dinilai invariant elemen, bukan snapshot ringan",
        ),
        Action::GroundElement { .. } => {
            tidak_terukur("ground_element", "belum ter-resolve ke elemen persis")
        }
        Action::MoneyAction { .. } => {
            tidak_terukur("money_action", "tidak ada kanal pembayaran terhubung")
        }
        Action::Stop | Action::Reset => vec![SyaratPasca::HasilLangsung {
            kind: action.kind(),
        }],
    }
}

fn syarat_dari_daily(
    daily: &DailyAction,
    sebelum: &SnapshotRingan,
    resolve: &dyn Fn(&Path) -> PathBuf,
) -> Vec<SyaratPasca> {
    match daily {
        DailyAction::VolumeSet { percent } => vec![SyaratPasca::VolumePersen {
            persen: u16::from(*percent),
        }],
        DailyAction::BrightnessSet { percent } => vec![SyaratPasca::Pengaturan {
            label: "kecerahan",
            nilai: i64::from((*percent).max(crate::catalog::BRIGHTNESS_FLOOR)),
            toleransi: 2,
        }],
        DailyAction::DarkMode { on } => vec![SyaratPasca::Pengaturan {
            label: "mode gelap",
            nilai: i64::from(*on),
            toleransi: 0,
        }],
        DailyAction::Radio { on, .. } => vec![SyaratPasca::Pengaturan {
            label: "radio",
            nilai: i64::from(*on),
            toleransi: 0,
        }],
        DailyAction::RenameFile { from, to, .. } => {
            let mut syarat = vec![
                SyaratPasca::BerkasHilang {
                    path: resolve(from),
                },
                SyaratPasca::BerkasAda {
                    path: resolve(to),
                    min_ukuran: 0,
                },
            ];
            // Isi yang berpindah wajib sama dengan isi sebelum.
            if let Some(awal) = sebelum.berkas_di(&resolve(from)) {
                if let Some(hash) = &awal.hash {
                    syarat[1] = SyaratPasca::BerkasIsi {
                        path: resolve(to),
                        hash: hash.clone(),
                        ukuran: awal.ukuran,
                    };
                }
            }
            syarat
        }
        DailyAction::NoteAppend { text } => {
            let path = resolve(Path::new("catatan.txt"));
            let awal = sebelum.berkas_di(&path).map_or(0, |b| b.ukuran);
            vec![SyaratPasca::BerkasAda {
                path,
                min_ukuran: awal.saturating_add(text.len() as u64),
            }]
        }
        DailyAction::Screenshot { path, .. } => match path {
            Some(path) => vec![SyaratPasca::BerkasAda {
                path: resolve(path),
                min_ukuran: 1,
            }],
            None => vec![SyaratPasca::TidakTerukur {
                kind: "screenshot",
                alasan: "path tangkapan tidak disebut",
            }],
        },
        DailyAction::CopyTabTitle { bound } => match bound {
            Some(bound) => vec![SyaratPasca::ClipboardIsi {
                hash: crate::sha256::sha256_hex(bound.title.as_bytes()),
                panjang: bound.title.len(),
            }],
            None => vec![SyaratPasca::TidakTerukur {
                kind: "copy_tab_title",
                alasan: "judul tab target belum terikat",
            }],
        },
        DailyAction::CopyTabUrl { url, .. } => match url {
            Some(url) => vec![SyaratPasca::ClipboardIsi {
                hash: crate::sha256::sha256_hex(url.as_bytes()),
                panjang: url.len(),
            }],
            None => vec![SyaratPasca::TidakTerukur {
                kind: "copy_tab_url",
                alasan: "url tab target belum terikat",
            }],
        },
        DailyAction::SwitchTab { index, .. } => {
            if index.is_some() {
                vec![SyaratPasca::TidakTerukur {
                    kind: "switch_tab",
                    alasan: "tab tujuan bisa saja sudah aktif",
                }]
            } else {
                vec![SyaratPasca::TabBerubah {
                    dari_judul_hash: sebelum.tab.as_ref().map(|t| t.judul_hash.clone()),
                }]
            }
        }
        DailyAction::CloseTab { bound } => match bound {
            Some(bound) => vec![SyaratPasca::TabTargetHilang {
                judul_hash: bound.title_hash.clone(),
            }],
            None => vec![SyaratPasca::TabBerubah {
                dari_judul_hash: sebelum.tab.as_ref().map(|t| t.judul_hash.clone()),
            }],
        },
        DailyAction::ActivateWindow { name } => vec![SyaratPasca::FokusAplikasi {
            app: name.to_ascii_lowercase(),
        }],
        DailyAction::CloseActiveWindow { bound } => match bound {
            Some(bound) => vec![SyaratPasca::TabTargetHilang {
                judul_hash: bound.title_hash.clone(),
            }],
            None => vec![SyaratPasca::TidakTerukur {
                kind: "close_active_window",
                alasan: "jendela target belum terikat",
            }],
        },
        DailyAction::ListDir { .. }
        | DailyAction::SearchFiles { .. }
        | DailyAction::Briefing
        | DailyAction::ClockDate
        | DailyAction::Battery
        | DailyAction::NoteReadLast
        | DailyAction::StateDiff
        | DailyAction::CatalogList
        | DailyAction::DryRun { .. }
        | DailyAction::ReminderList
        | DailyAction::AliasList
        | DailyAction::DoNotDisturbStatus
        | DailyAction::PrivacyStatus
        | DailyAction::TokenUsage => vec![SyaratPasca::HasilLangsung { kind: daily.kind() }],
        DailyAction::Media { action } => vec![SyaratPasca::TidakTerukur {
            kind: "media",
            alasan: match action {
                MediaAction::Play | MediaAction::Pause | MediaAction::PlayPause => {
                    "keadaan putar tidak terbaca generik"
                }
                MediaAction::Next | MediaAction::Previous => "trek media tidak terbaca generik",
            },
        }],
        _ => vec![SyaratPasca::TidakTerukur {
            kind: daily.kind(),
            alasan: "belum ada pembacaan pasca untuk jenis ini",
        }],
    }
}

/// Status vonis post-condition.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum StatusPasca {
    Terverifikasi,
    Gagal,
    TidakTerukur,
}

impl StatusPasca {
    pub fn label(self) -> &'static str {
        match self {
            StatusPasca::Terverifikasi => "terverifikasi",
            StatusPasca::Gagal => "gagal",
            StatusPasca::TidakTerukur => "tidak_terukur",
        }
    }
}

/// Vonis gabungan satu transaksi/langkah.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct VonisPasca {
    pub status: StatusPasca,
    pub terverifikasi: usize,
    pub gagal: usize,
    pub tidak_terukur: usize,
    /// Rincian per syarat yang gagal/tidak terukur (label aman).
    pub rincian: Vec<String>,
}

impl VonisPasca {
    pub fn gabung(vonis: &[VonisPasca]) -> VonisPasca {
        let mut hasil = VonisPasca {
            status: StatusPasca::Terverifikasi,
            terverifikasi: 0,
            gagal: 0,
            tidak_terukur: 0,
            rincian: Vec::new(),
        };
        for satu in vonis {
            hasil.terverifikasi += satu.terverifikasi;
            hasil.gagal += satu.gagal;
            hasil.tidak_terukur += satu.tidak_terukur;
            hasil.rincian.extend(satu.rincian.iter().cloned());
        }
        hasil.status = if hasil.gagal > 0 {
            StatusPasca::Gagal
        } else if hasil.tidak_terukur > 0 || vonis.is_empty() {
            StatusPasca::TidakTerukur
        } else {
            StatusPasca::Terverifikasi
        };
        hasil
    }

    /// Satu baris laporan untuk Bos.
    pub fn ringkasan(&self) -> String {
        let total = self.terverifikasi + self.gagal + self.tidak_terukur;
        let mut teks = format!(
            "Post-condition: {}/{} terverifikasi mesin",
            self.terverifikasi, total
        );
        if self.gagal > 0 {
            teks.push_str(&format!(", {} GAGAL", self.gagal));
        }
        if self.tidak_terukur > 0 {
            teks.push_str(&format!(", {} tidak terukur lokal", self.tidak_terukur));
        }
        if !self.rincian.is_empty() {
            teks.push_str(&format!(" ({})", self.rincian.join("; ")));
        }
        teks.push('.');
        teks
    }
}

/// Nilai syarat pasca terhadap snapshot sesudah yang dibaca ulang.
/// Keadaan tidak terbaca = tidak terukur, terbaca tetapi tidak
/// cocok = gagal. Tidak ada syarat = tidak terukur, bukan sukses.
pub fn verifikasi_pasca(syarat: &[SyaratPasca], sesudah: &SnapshotRingan) -> VonisPasca {
    let mut vonis = VonisPasca {
        status: StatusPasca::Terverifikasi,
        terverifikasi: 0,
        gagal: 0,
        tidak_terukur: 0,
        rincian: Vec::new(),
    };
    for satu in syarat {
        let status = nilai_syarat(satu, sesudah);
        match status {
            StatusPasca::Terverifikasi => vonis.terverifikasi += 1,
            StatusPasca::Gagal => {
                vonis.gagal += 1;
                vonis.rincian.push(format!("gagal: {}", satu.label()));
            }
            StatusPasca::TidakTerukur => {
                vonis.tidak_terukur += 1;
                vonis.rincian.push(satu.label());
            }
        }
    }
    vonis.status = if vonis.gagal > 0 {
        StatusPasca::Gagal
    } else if vonis.tidak_terukur > 0 || syarat.is_empty() {
        StatusPasca::TidakTerukur
    } else {
        StatusPasca::Terverifikasi
    };
    vonis
}

fn nilai_syarat(syarat: &SyaratPasca, sesudah: &SnapshotRingan) -> StatusPasca {
    match syarat {
        SyaratPasca::BerkasIsi { path, hash, ukuran } => match sesudah.berkas_di(path) {
            None => StatusPasca::TidakTerukur,
            Some(berkas) if !berkas.ada => StatusPasca::Gagal,
            Some(berkas) => match &berkas.hash {
                Some(terbaca) => {
                    if terbaca == hash && berkas.ukuran == *ukuran {
                        StatusPasca::Terverifikasi
                    } else {
                        StatusPasca::Gagal
                    }
                }
                // Ada tetapi isi tidak terbaca utuh: ukuran cocok
                // saja belum bukti isi persis.
                None => {
                    if berkas.ukuran == *ukuran {
                        StatusPasca::TidakTerukur
                    } else {
                        StatusPasca::Gagal
                    }
                }
            },
        },
        SyaratPasca::BerkasAda { path, min_ukuran } => match sesudah.berkas_di(path) {
            None => StatusPasca::TidakTerukur,
            Some(berkas) if berkas.ada && berkas.ukuran >= *min_ukuran => {
                StatusPasca::Terverifikasi
            }
            Some(_) => StatusPasca::Gagal,
        },
        SyaratPasca::BerkasHilang { path } => match sesudah.berkas_di(path) {
            None => StatusPasca::TidakTerukur,
            Some(berkas) if !berkas.ada => StatusPasca::Terverifikasi,
            Some(_) => StatusPasca::Gagal,
        },
        SyaratPasca::ClipboardIsi { hash, panjang } => match &sesudah.clipboard {
            Some(ClipboardSnapshot::Terbaca(teks)) => {
                if teks.len() == *panjang && crate::sha256::sha256_hex(teks.as_bytes()) == *hash {
                    StatusPasca::Terverifikasi
                } else {
                    StatusPasca::Gagal
                }
            }
            _ => StatusPasca::TidakTerukur,
        },
        SyaratPasca::TabBerubah { dari_judul_hash } => match (&sesudah.tab, dari_judul_hash) {
            (Some(tab), Some(dari)) if tab.judul_hash != *dari => StatusPasca::Terverifikasi,
            // Judul sama bisa berarti satu tab saja / judul kembar:
            // tidak terbukti berubah, tetapi juga bukan bukti gagal.
            (Some(_), Some(_)) => StatusPasca::TidakTerukur,
            _ => StatusPasca::TidakTerukur,
        },
        SyaratPasca::TabTargetHilang { judul_hash } => match &sesudah.tab {
            Some(tab) if tab.judul_hash == *judul_hash => StatusPasca::Gagal,
            Some(_) => StatusPasca::Terverifikasi,
            None => StatusPasca::TidakTerukur,
        },
        SyaratPasca::FokusAplikasi { app } => match &sesudah.tab {
            Some(tab) if tab.app.eq_ignore_ascii_case(app) => StatusPasca::Terverifikasi,
            Some(_) => StatusPasca::Gagal,
            None => StatusPasca::TidakTerukur,
        },
        SyaratPasca::AplikasiHilang { app } => {
            if sesudah.aplikasi_jendela.is_empty() && sesudah.tab.is_none() {
                StatusPasca::TidakTerukur
            } else if sesudah.aplikasi_jendela.contains_key(app) {
                StatusPasca::Gagal
            } else {
                StatusPasca::Terverifikasi
            }
        }
        SyaratPasca::VolumePersen { persen } => match sesudah.volume {
            Some((terbaca, bisu)) => {
                if terbaca == *persen && !bisu {
                    StatusPasca::Terverifikasi
                } else {
                    StatusPasca::Gagal
                }
            }
            None => StatusPasca::TidakTerukur,
        },
        SyaratPasca::VolumeArah { naik, dari } => match (sesudah.volume, dari) {
            (Some((terbaca, _)), Some(dari)) => {
                if (*naik && (terbaca > *dari || terbaca >= 100))
                    || (!*naik && (terbaca < *dari || terbaca == 0))
                {
                    // Mentok di batas: arah tidak terlihat, jujur
                    // tidak terukur kecuali benar-benar bergerak.
                    if terbaca == *dari {
                        StatusPasca::TidakTerukur
                    } else {
                        StatusPasca::Terverifikasi
                    }
                } else {
                    StatusPasca::Gagal
                }
            }
            _ => StatusPasca::TidakTerukur,
        },
        SyaratPasca::VolumeBisu { bisu } => match sesudah.volume {
            Some((_, terbaca)) => {
                if terbaca == *bisu {
                    StatusPasca::Terverifikasi
                } else {
                    StatusPasca::Gagal
                }
            }
            None => StatusPasca::TidakTerukur,
        },
        SyaratPasca::Pengaturan {
            nilai, toleransi, ..
        } => match sesudah.pengaturan {
            Some(terbaca) => {
                if (terbaca - nilai).abs() <= *toleransi {
                    StatusPasca::Terverifikasi
                } else {
                    StatusPasca::Gagal
                }
            }
            None => StatusPasca::TidakTerukur,
        },
        SyaratPasca::HasilLangsung { .. } => StatusPasca::Terverifikasi,
        SyaratPasca::TidakTerukur { .. } => StatusPasca::TidakTerukur,
    }
}

/// Info pengelompokan checkpoint klik pilot satu tugas:
/// id tugas, label kebalikan kompensasi yang dinyatakan
/// langkah itu (mis. "Batal"), dan label langkah asalnya.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct InfoGrupCheckpoint {
    pub grup: u64,
    pub kebalikan_label: Option<String>,
    pub label_langkah: Option<String>,
}

/// Satu checkpoint transaksi yang bisa dibatalkan.
#[derive(Debug, Clone)]
pub struct Checkpoint {
    pub id: u64,
    /// Label jenis langkah saja, tanpa isi/teks perintah.
    pub label: String,
    pub at_ms: u64,
    pub epoch: u64,
    /// Aksi persis yang dijalankan (untuk snapshot ulang target).
    pub aksi: Vec<Action>,
    pub sebelum: SnapshotRingan,
    /// Keadaan sesudah tanpa isi utuh (perbandingan pemulihan).
    pub sesudah: SnapshotRingan,
    pub syarat: Vec<SyaratPasca>,
    pub vonis: StatusPasca,
    /// Aksi kebalikan per langkah, urutan asal.
    pub kebalikan: Vec<Action>,
    /// Grup tugas pilot pemilik checkpoint ini (None =
    /// transaksi biasa). Checkpoint bergrup di-undo bersama
    /// lewat "batalkan tugas terakhir".
    pub grup: Option<u64>,
    /// Label kebalikan kompensasi langkah pilot ini, bila
    /// dinyatakan rencana; None = dampak kliknya jujur
    /// tidak terpulihkan mesin.
    pub kebalikan_label: Option<String>,
    /// Kompensasi kebalikan langkah ini sudah berhasil pada
    /// percobaan undo sebelumnya: kebalikan_label dikosongkan
    /// agar tidak diklik lagi, tetapi langkahnya bukan
    /// "tanpa kebalikan terdeklarasi" pada retry.
    pub kompensasi_selesai: bool,
    /// Label target langkah pilot ini (disebut Bos sendiri).
    pub label_langkah: Option<String>,
}

/// Langkah ini benar-benar tanpa kebalikan terdeklarasi?
/// Yang kompensasinya sudah berhasil pada retry undo
/// sebelumnya bukan termasuk: pesannya tidak boleh
/// menyesatkan seolah tidak pernah ada kebalikan.
pub fn langkah_tanpa_kebalikan(checkpoint: &Checkpoint) -> bool {
    checkpoint.kebalikan_label.is_none() && !checkpoint.kompensasi_selesai
}

/// Fase snapshot undo grup: pulihkan checkpoint urutan
/// terbalik, memeriksa abort SEBELUM tiap pemulihan.
/// Abort yang sudah aktif sebelum fase mulai berarti nol
/// pemulihan (fokus/clipboard tidak disentuh sama sekali);
/// abort di tengah menghentikan sisanya. Mengembalikan
/// hasil yang sempat jalan + apakah dihentikan abort.
pub fn pulihkan_snapshot_grup<T>(
    grup: &[Checkpoint],
    abort: &dyn Fn() -> bool,
    mut pulih: impl FnMut(&Checkpoint) -> T,
) -> (Vec<T>, bool) {
    let mut hasil = Vec::new();
    for checkpoint in grup.iter().rev() {
        if abort() {
            return (hasil, true);
        }
        hasil.push(pulih(checkpoint));
    }
    (hasil, false)
}

impl Checkpoint {
    pub fn total_isi(&self) -> usize {
        self.sebelum.total_isi()
    }

    pub fn kedaluwarsa(&self, sekarang_ms: u64, epoch: u64) -> bool {
        self.epoch != epoch
            || sekarang_ms < self.at_ms
            || sekarang_ms - self.at_ms > TTL_TRANSAKSI_MS
    }
}

/// Path penuh ter-resolve untuk perbandingan: absolut,
/// `.`/`..` dilipat leksikal, leluhur terdekat yang ada
/// dikanonikkan (symlink akar terurai), sisa komponen
/// ditempel apa adanya. Path relatif tidak bisa di-resolve
/// tanpa akar: `None`, bukan ditebak dari nama berkasnya.
fn path_penuh_ter_resolve(path: &Path) -> Option<PathBuf> {
    if !path.is_absolute() {
        return None;
    }
    let mut leksikal = PathBuf::new();
    for komponen in path.components() {
        match komponen {
            Component::CurDir => {}
            Component::ParentDir => {
                leksikal.pop();
            }
            lain => leksikal.push(lain.as_os_str()),
        }
    }
    let mut sisa: Vec<std::ffi::OsString> = Vec::new();
    let mut kini = leksikal.as_path();
    loop {
        if let Ok(kanonik) = kini.canonicalize() {
            let mut hasil = kanonik;
            for komponen in sisa.iter().rev() {
                hasil.push(komponen);
            }
            return Some(hasil);
        }
        sisa.push(kini.file_name()?.to_os_string());
        kini = kini.parent()?;
    }
}

/// Akar sandbox checkpoint diturunkan dari snapshot: path
/// snapshot yang berakhir persis dengan komponen relatif
/// `from`/`to` rename memberi kandidat akar; hanya akar
/// tunggal yang disepakati kedua sisi yang dipakai.
/// Ambigu (nama sama di folder lain) = `None`, tidak ditebak.
fn akar_dari_snapshot(checkpoint: &Checkpoint, from: &Path, to: &Path) -> Option<PathBuf> {
    fn kandidat(checkpoint: &Checkpoint, relatif: &Path) -> Vec<PathBuf> {
        if relatif.is_absolute()
            || relatif.as_os_str().is_empty()
            || relatif.components().any(|c| {
                matches!(
                    c,
                    Component::ParentDir | Component::RootDir | Component::Prefix(_)
                )
            })
        {
            return Vec::new();
        }
        let jumlah = relatif.components().count();
        let mut akar: Vec<PathBuf> = Vec::new();
        for berkas in checkpoint
            .sebelum
            .berkas
            .iter()
            .chain(checkpoint.sesudah.berkas.iter())
        {
            if berkas.path.ends_with(relatif) {
                let total = berkas.path.components().count();
                if total > jumlah {
                    let calon: PathBuf = berkas.path.components().take(total - jumlah).collect();
                    if !akar.contains(&calon) {
                        akar.push(calon);
                    }
                }
            }
        }
        akar
    }
    let akar_from = kandidat(checkpoint, from);
    let akar_to = kandidat(checkpoint, to);
    let sepakat: Vec<&PathBuf> = akar_from.iter().filter(|a| akar_to.contains(a)).collect();
    let akar = match sepakat.as_slice() {
        [satu] => (*satu).clone(),
        [] if akar_from.len() == 1 && akar_to.is_empty() => akar_from[0].clone(),
        [] if akar_to.len() == 1 && akar_from.is_empty() => akar_to[0].clone(),
        _ => return None,
    };
    Some(akar.canonicalize().unwrap_or(akar))
}

/// Akar untuk satu kebalikan rename relatif: hanya bila
/// ada aksi asal rename yang persis tertukar dengannya
/// (`aksi.from == kebalikan.to && aksi.to == kebalikan.from`).
/// Kebalikan nama-berkas-saja atau tanpa aksi asal tidak
/// di-resolve dengan menebak folder dari snapshot.
fn akar_untuk_kebalikan(checkpoint: &Checkpoint, from: &Path, to: &Path) -> Option<PathBuf> {
    checkpoint.aksi.iter().find_map(|asal| match asal {
        Action::Daily(DailyAction::RenameFile {
            from: asal_from,
            to: asal_to,
            ..
        }) if asal_from == to && asal_to == from => {
            akar_dari_snapshot(checkpoint, asal_from, asal_to)
        }
        _ => None,
    })
}

/// Normalisasi kebalikan rename checkpoint: `from`/`to`
/// relatif disimpan sebagai path penuh ter-resolve terhadap
/// akar kanonik snapshot, bukan nama berkas mentah yang
/// bisa menunjuk berkas senama di folder lain. Yang sudah
/// absolut dikanonikkan leluhurnya. Bila akar tidak bisa
/// diturunkan tanpa menebak, path dibiarkan apa adanya dan
/// `rencana_pulih` tidak akan mencocokkannya lewat nama
/// berkas.
pub fn normalisasi_kebalikan_checkpoint(checkpoint: &mut Checkpoint) {
    // Akar diturunkan dulu dari snapshot + aksi asal, sebelum
    // kebalikan diubah, supaya tidak membaca hasil sendiri.
    let mut rencana: Vec<Option<(PathBuf, PathBuf)>> = Vec::new();
    for kebalikan in &checkpoint.kebalikan {
        let hasil = match kebalikan {
            Action::Daily(DailyAction::RenameFile { from, to, .. }) => {
                if from.is_absolute() && to.is_absolute() {
                    match (path_penuh_ter_resolve(from), path_penuh_ter_resolve(to)) {
                        (Some(f), Some(t)) => Some((f, t)),
                        _ => None,
                    }
                } else if !from.is_absolute() && !to.is_absolute() {
                    akar_untuk_kebalikan(checkpoint, from, to).and_then(|akar| {
                        match (
                            path_penuh_ter_resolve(&akar.join(from)),
                            path_penuh_ter_resolve(&akar.join(to)),
                        ) {
                            (Some(f), Some(t)) => Some((f, t)),
                            _ => None,
                        }
                    })
                } else {
                    None
                }
            }
            _ => None,
        };
        rencana.push(hasil);
    }
    for (kebalikan, hasil) in checkpoint.kebalikan.iter_mut().zip(rencana) {
        if let (
            Action::Daily(DailyAction::RenameFile { from, to, .. }),
            Some((from_baru, to_baru)),
        ) = (kebalikan, hasil)
        {
            *from = from_baru;
            *to = to_baru;
        }
    }
}

/// Tumpukan undo transaksi: terbatas jumlah, byte, dan TTL.
#[derive(Debug, Default)]
pub struct TumpukanTransaksi {
    entri: Vec<Checkpoint>,
    berikut_id: u64,
}

impl TumpukanTransaksi {
    pub fn new() -> Self {
        Self {
            entri: Vec::new(),
            berikut_id: 1,
        }
    }

    pub fn len(&self) -> usize {
        self.entri.len()
    }

    pub fn is_empty(&self) -> bool {
        self.entri.is_empty()
    }

    pub fn clear(&mut self) {
        self.entri.clear();
    }

    pub fn total_isi(&self) -> usize {
        self.entri.iter().map(Checkpoint::total_isi).sum()
    }

    /// Dorong checkpoint; yang kedaluwarsa/tertua dibuang sampai
    /// batas jumlah dan byte terpenuhi. Mengembalikan id-nya.
    pub fn dorong(&mut self, mut checkpoint: Checkpoint, sekarang_ms: u64) -> u64 {
        // Kebalikan rename disimpan ter-resolve penuh
        // terhadap akar kanonik, bukan relatif/nama berkas.
        normalisasi_kebalikan_checkpoint(&mut checkpoint);
        checkpoint.id = self.berikut_id;
        self.berikut_id = self.berikut_id.saturating_add(1);
        let id = checkpoint.id;
        let epoch = checkpoint.epoch;
        self.bersihkan_kedaluwarsa(sekarang_ms, epoch);
        let grup_baru = checkpoint.grup;
        self.entri.push(checkpoint);
        self.eviksi_sampai_batas(grup_baru, true);
        id
    }

    /// Buang entri kedaluwarsa. Grup yang sebagian entrinya
    /// kedaluwarsa dibuang utuh: sisa separuh grup tidak boleh
    /// nanti diklaim sebagai undo tugas yang utuh.
    fn bersihkan_kedaluwarsa(&mut self, sekarang_ms: u64, epoch: u64) {
        let grup_rusak: Vec<u64> = self
            .entri
            .iter()
            .filter(|lama| lama.kedaluwarsa(sekarang_ms, epoch))
            .filter_map(|lama| lama.grup)
            .collect();
        self.entri.retain(|lama| {
            !lama.kedaluwarsa(sekarang_ms, epoch)
                && lama.grup.is_none_or(|grup| !grup_rusak.contains(&grup))
        });
    }

    /// Eviksi sampai batas jumlah (dan byte bila diminta).
    /// Grup lama dibuang utuh, tidak pernah separuh; grup
    /// terlindung (tugas aktif / grup yang sedang didorong
    /// kembali) tidak disentuh. Bila semua terlindung,
    /// biarkan melebihi batas daripada kehilangan undo
    /// diam-diam.
    fn eviksi_sampai_batas(&mut self, grup_terlindung: Option<u64>, batas_byte: bool) {
        while self.entri.len() > MAKS_TUMPUKAN_TRANSAKSI
            || (batas_byte && self.total_isi() > MAKS_TOTAL_TUMPUKAN && self.entri.len() > 1)
        {
            let Some(indeks) = self
                .entri
                .iter()
                .position(|lama| grup_terlindung.is_none() || lama.grup != grup_terlindung)
            else {
                break;
            };
            // Entri terakhir adalah yang baru didorong; jangan
            // membuangnya sendiri demi batas byte.
            if indeks + 1 >= self.entri.len() && self.entri.len() <= MAKS_TUMPUKAN_TRANSAKSI {
                break;
            }
            match self.entri[indeks].grup {
                Some(grup) => self.entri.retain(|lama| lama.grup != Some(grup)),
                None => {
                    self.entri.remove(indeks);
                }
            }
        }
    }

    /// Intip checkpoint terakhir yang masih sah.
    pub fn intip(&mut self, sekarang_ms: u64, epoch: u64) -> Option<&Checkpoint> {
        self.bersihkan_kedaluwarsa(sekarang_ms, epoch);
        self.entri.last()
    }

    /// Ambil (pop) checkpoint terakhir yang masih sah. Yang
    /// kedaluwarsa/epoch lama dibuang, tidak dihidupkan lagi.
    pub fn ambil_terakhir(&mut self, sekarang_ms: u64, epoch: u64) -> Option<Checkpoint> {
        self.bersihkan_kedaluwarsa(sekarang_ms, epoch);
        self.entri.pop()
    }

    /// Dorong kembali checkpoint yang sama (pemulihan gagal
    /// sebagian: Bos bisa mengulang perintah batalnya).
    pub fn dorong_kembali(&mut self, mut checkpoint: Checkpoint) {
        normalisasi_kebalikan_checkpoint(&mut checkpoint);
        let grup = checkpoint.grup;
        self.entri.push(checkpoint);
        self.eviksi_sampai_batas(grup, false);
    }

    /// Grup checkpoint tertua (untuk pagar eviksi grup aktif).
    pub fn grup_tertua(&self) -> Option<u64> {
        self.entri.first().and_then(|c| c.grup)
    }

    /// Ambil checkpoint grup tugas teratas yang berurutan
    /// tanpa selingan aksi lain. Menolak jujur bila teratas
    /// bukan grup pilot atau grup yang sama muncul lagi di
    /// bawah selingan (undo tugas tidak boleh melompati aksi
    /// Bos yang menyela). Hasil urutan kronologis.
    pub fn ambil_grup_teratas(
        &mut self,
        sekarang_ms: u64,
        epoch: u64,
    ) -> Result<Vec<Checkpoint>, String> {
        let grup_rusak: Vec<u64> = self
            .entri
            .iter()
            .filter(|lama| lama.kedaluwarsa(sekarang_ms, epoch))
            .filter_map(|lama| lama.grup)
            .collect();
        self.entri
            .retain(|lama| !lama.kedaluwarsa(sekarang_ms, epoch));
        // Grup teratas yang sebagian entrinya kedaluwarsa
        // tidak utuh lagi: tolak jujur, jangan mengembalikan
        // separuh grup atau melompat ke tugas yang lebih lama.
        let teratas_rusak = self
            .entri
            .last()
            .and_then(|teratas| teratas.grup)
            .is_some_and(|grup| grup_rusak.contains(&grup));
        // Semua sisa grup rusak dibuang utuh sekarang juga,
        // termasuk yang di bawah grup teratas: kalau hanya
        // entri kedaluwarsanya yang dibuang, sisa separuh grup
        // di bawah akan bocor dan ter-undo seolah utuh pada
        // panggilan berikutnya.
        self.entri
            .retain(|lama| lama.grup.is_none_or(|grup| !grup_rusak.contains(&grup)));
        if teratas_rusak {
            return Err(
                "sebagian checkpoint tugas pilot sudah kedaluwarsa; undo tugas ditolak \
                 karena grupnya tidak utuh lagi"
                    .to_string(),
            );
        }
        let Some(teratas) = self.entri.last() else {
            return Err("belum ada tugas pilot yang bisa dibatalkan".to_string());
        };
        let Some(grup) = teratas.grup else {
            return Err(
                "checkpoint teratas bukan tugas pilot; ada aksi lain sesudah tugas itu,                  batalkan satu-satu dengan 'batalkan langkah terakhir'"
                    .to_string(),
            );
        };
        let mut jumlah = 0usize;
        for entri in self.entri.iter().rev() {
            if entri.grup == Some(grup) {
                jumlah += 1;
            } else {
                break;
            }
        }
        if self.entri[..self.entri.len() - jumlah]
            .iter()
            .any(|entri| entri.grup == Some(grup))
        {
            return Err(
                "checkpoint tugas pilot terselingi aksi lain; undo tugas ditolak,                  batalkan satu-satu dengan 'batalkan langkah terakhir'"
                    .to_string(),
            );
        }
        Ok(self.entri.split_off(self.entri.len() - jumlah))
    }

    /// Dorong kembali grup checkpoint (pemulihan gagal
    /// sebagian) dalam urutan kronologis asalnya.
    pub fn dorong_kembali_banyak(&mut self, grup: Vec<Checkpoint>) {
        for checkpoint in grup {
            self.dorong_kembali(checkpoint);
        }
    }

    /// Id checkpoint non-grup terakhir (0 bila tidak ada):
    /// penanda sela pilot — klik tugas sendiri bergrup tidak
    /// menggesernya, aksi penyela biasa menggesernya.
    pub fn id_checkpoint_non_grup_terakhir(&self) -> u64 {
        self.entri
            .iter()
            .rev()
            .find(|c| c.grup.is_none())
            .map(|c| c.id)
            .unwrap_or(0)
    }

    /// Ringkasan aman untuk panel: id, label, umur, vonis.
    pub fn ringkasan(&self) -> Vec<(u64, String, u64, StatusPasca)> {
        self.entri
            .iter()
            .map(|c| (c.id, c.label.clone(), c.at_ms, c.vonis))
            .collect()
    }
}

/// Satu langkah pemulihan checkpoint.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum LangkahPulih {
    /// Tulis ulang isi berkas sebelum transaksi.
    TulisUlang { path: PathBuf, isi: Vec<u8> },
    /// Hapus berkas yang baru dibuat transaksi (isinya masih
    /// persis seperti saat dibuat).
    HapusBaru { path: PathBuf },
    /// Kembalikan teks clipboard sebelum transaksi.
    Clipboard { teks: String },
    /// Fokuskan lagi jendela/tab sebelum transaksi.
    FokusJendela { app: String, window_id: String },
    /// Kembalikan volume persis sebelum transaksi.
    Volume { persen: u16, bisu: bool },
    /// Jalankan aksi kebalikan langkah asal.
    Kebalikan { aksi: Action },
    /// Bagian ini tidak bisa dipulihkan; alasannya jujur.
    TidakBisa { alasan: String },
}

impl LangkahPulih {
    pub fn label(&self) -> String {
        match self {
            LangkahPulih::TulisUlang { path, isi } => {
                format!("tulis ulang {} ({} byte)", nama_berkas(path), isi.len())
            }
            LangkahPulih::HapusBaru { path } => {
                format!("hapus berkas baru {}", nama_berkas(path))
            }
            LangkahPulih::Clipboard { teks } => {
                format!("kembalikan clipboard ({} byte)", teks.len())
            }
            LangkahPulih::FokusJendela { app, .. } => format!("fokuskan lagi {app}"),
            LangkahPulih::Volume { persen, bisu } => {
                format!(
                    "kembalikan volume {persen} persen{}",
                    if *bisu { " (bisu)" } else { "" }
                )
            }
            LangkahPulih::Kebalikan { aksi } => format!("kebalikan {}", aksi.kind()),
            LangkahPulih::TidakBisa { alasan } => format!("tidak bisa dipulihkan: {alasan}"),
        }
    }
}

/// Susun rencana pemulihan dari checkpoint terhadap keadaan
/// sekarang. Murni: tidak menjalankan apa pun.
///
/// Aturan ketepatan:
/// - berkas yang isinya sudah sama dengan sebelum: dilewati;
/// - berkas baru transaksi hanya dihapus bila isinya masih
///   persis seperti sesudah transaksi; isi yang sudah diubah
///   sesudahnya tidak ikut terhapus;
/// - berkas yang ditimpa/dihapus transaksi ditulis ulang isinya
///   atas perintah eksplisit Bos, walau keadaan berubah sejak itu;
/// - rename dipulihkan lewat aksi kebalikannya (bukan salin+hapus),
///   volume/fokus/clipboard dipulihkan dari snapshot persisnya,
///   bukan kebalikan perkiraan.
pub fn rencana_pulih(checkpoint: &Checkpoint, sekarang: &SnapshotRingan) -> Vec<LangkahPulih> {
    let mut langkah: Vec<LangkahPulih> = Vec::new();
    // Path yang dipulihkan aksi kebalikan rename: jangan
    // dobel. Perbandingan path penuh ter-resolve saja —
    // kebalikan relatif di-resolve terhadap akar snapshot,
    // dan yang tidak bisa di-resolve tanpa menebak tidak
    // dicocokkan lewat nama berkas (berkas senama di folder
    // lain bukan berkas yang sama).
    let mut path_rename: Vec<PathBuf> = Vec::new();
    for kebalikan in &checkpoint.kebalikan {
        if let Action::Daily(DailyAction::RenameFile { from, to, .. }) = kebalikan {
            let ter_resolve = if from.is_absolute() && to.is_absolute() {
                match (path_penuh_ter_resolve(from), path_penuh_ter_resolve(to)) {
                    (Some(f), Some(t)) => Some((f, t)),
                    _ => None,
                }
            } else if !from.is_absolute() && !to.is_absolute() {
                akar_untuk_kebalikan(checkpoint, from, to).and_then(|akar| {
                    match (
                        path_penuh_ter_resolve(&akar.join(from)),
                        path_penuh_ter_resolve(&akar.join(to)),
                    ) {
                        (Some(f), Some(t)) => Some((f, t)),
                        _ => None,
                    }
                })
            } else {
                None
            };
            if let Some((f, t)) = ter_resolve {
                path_rename.push(f);
                path_rename.push(t);
            }
        }
    }

    for awal in &checkpoint.sebelum.berkas {
        let awal_penuh = path_penuh_ter_resolve(&awal.path);
        if awal_penuh
            .as_ref()
            .is_some_and(|penuh| path_rename.contains(penuh))
        {
            continue;
        }
        let kini = sekarang.berkas_di(&awal.path);
        let sesudah = checkpoint.sesudah.berkas_di(&awal.path);
        if awal.ada {
            match (&awal.isi, kini) {
                (Some(isi), Some(kini))
                    if kini.ada && kini.hash.is_some() && kini.hash == awal.hash =>
                {
                    let _ = isi;
                    // Sudah sama dengan sebelum: tidak ada kerja.
                }
                (Some(isi), _) => langkah.push(LangkahPulih::TulisUlang {
                    path: awal.path.clone(),
                    isi: isi.clone(),
                }),
                (None, Some(kini)) if kini.ada && kini.hash == awal.hash && awal.hash.is_some() => {
                    // Sama seperti sebelum walau isinya tidak ditahan.
                }
                (None, _) => langkah.push(LangkahPulih::TidakBisa {
                    alasan: format!(
                        "isi awal {} tidak ikut checkpoint ({} byte, batas {} byte atau bukan berkas biasa)",
                        nama_berkas(&awal.path),
                        awal.ukuran,
                        MAKS_ISI_CHECKPOINT
                    ),
                }),
            }
        } else {
            // Berkas tidak ada sebelum transaksi.
            match kini {
                Some(kini) if kini.ada => {
                    let masih_persis = match (sesudah, &kini.hash) {
                        (Some(sesudah), Some(hash)) => sesudah.hash.as_ref() == Some(hash),
                        _ => false,
                    };
                    if masih_persis {
                        langkah.push(LangkahPulih::HapusBaru {
                            path: awal.path.clone(),
                        });
                    } else {
                        langkah.push(LangkahPulih::TidakBisa {
                            alasan: format!(
                                "{} sudah berubah sejak dibuat transaksi; tidak ikut terhapus",
                                nama_berkas(&awal.path)
                            ),
                        });
                    }
                }
                _ => {}
            }
        }
    }

    if let Some(clipboard) = &checkpoint.sebelum.clipboard {
        match clipboard {
            ClipboardSnapshot::Terbaca(teks) => {
                let kini_sama = matches!(
                    &sekarang.clipboard,
                    Some(ClipboardSnapshot::Terbaca(kini)) if kini == teks
                );
                if !kini_sama {
                    langkah.push(LangkahPulih::Clipboard { teks: teks.clone() });
                }
            }
            ClipboardSnapshot::TidakTerbaca => {
                // Hanya laporkan bila transaksi memang mengubah
                // clipboard (ada syarat clipboard-nya).
                if checkpoint.grup.is_some()
                    || checkpoint
                        .syarat
                        .iter()
                        .any(|s| matches!(s, SyaratPasca::ClipboardIsi { .. }))
                {
                    langkah.push(LangkahPulih::TidakBisa {
                        alasan: "clipboard sebelum transaksi tidak terbaca backend".to_string(),
                    });
                }
            }
        }
    }

    if let Some(tab) = &checkpoint.sebelum.tab {
        let kini_sama = sekarang
            .tab
            .as_ref()
            .is_some_and(|kini| kini.window_id == tab.window_id && kini.app == tab.app);
        // Fokus hanya dipulihkan bila transaksi memang menyentuh
        // tab/fokus (target tab) dan fokus sekarang berbeda.
        // Klik pilot bergrup menyentuh fokus secara nyata
        // walau aksinya ClickMouse: snapshot fokus awal tugas
        // wajib dipulihkan undo tugas.
        let menyentuh_tab = target_checkpoint(&checkpoint.aksi).tab || checkpoint.grup.is_some();
        if menyentuh_tab && !kini_sama {
            langkah.push(LangkahPulih::FokusJendela {
                app: tab.app.clone(),
                window_id: tab.window_id.clone(),
            });
        }
    }

    if let Some((persen, bisu)) = checkpoint.sebelum.volume {
        let menyentuh_volume = target_checkpoint(&checkpoint.aksi).volume;
        if menyentuh_volume && sekarang.volume != Some((persen, bisu)) {
            langkah.push(LangkahPulih::Volume { persen, bisu });
        }
    }

    // Aksi kebalikan urutan terbalik, kecuali yang sudah
    // dipulihkan persis dari snapshot di atas.
    for kebalikan in checkpoint.kebalikan.iter().rev() {
        let sudah_snapshot = match kebalikan {
            Action::Volume { .. } | Action::Daily(DailyAction::VolumeSet { .. }) => {
                checkpoint.sebelum.volume.is_some()
            }
            Action::FocusApp { .. } => checkpoint.sebelum.tab.is_some(),
            Action::Daily(DailyAction::NoteRemoveLast { .. }) => checkpoint
                .sebelum
                .berkas
                .iter()
                .any(|b| b.path.ends_with("catatan.txt") && b.isi.is_some()),
            _ => false,
        };
        if !sudah_snapshot {
            // Checkpoint menyimpan kebalikan rename sebagai
            // path penuh ter-resolve; eksekutor sandbox
            // menerima path relatif terhadap akarnya, jadi
            // langkah yang dikeluarkan dilipat kembali
            // terhadap akar kanonik yang sama. Perbandingan
            // di atas tetap path penuh.
            if let Action::Daily(DailyAction::RenameFile { from, to, .. }) = kebalikan {
                // Campuran absolut/relatif (||, bukan &&) sama
                // tidak ter-resolve-nya dengan relatif tanpa
                // akar: satu sisi menunjuk path penuh, sisi
                // lain nama relatif yang akarnya tidak pasti.
                if (!from.is_absolute() || !to.is_absolute())
                    && (from.is_absolute() != to.is_absolute()
                        || akar_untuk_kebalikan(checkpoint, from, to).is_none())
                {
                    // Path kebalikan tidak ter-resolve penuh:
                    // menjalankannya bisa me-rename berkas
                    // senama di folder lain. Jujur tidak bisa;
                    // pemulihan snapshot di atas tetap jalan.
                    langkah.push(LangkahPulih::TidakBisa {
                        alasan: format!(
                            "kebalikan rename {} -> {} tidak ter-resolve penuh terhadap akar checkpoint",
                            from.display(),
                            to.display()
                        ),
                    });
                    continue;
                }
            }
            let mut aksi = kebalikan.clone();
            if let Action::Daily(DailyAction::RenameFile { from, to, .. }) = &mut aksi {
                if from.is_absolute() && to.is_absolute() {
                    let akar = checkpoint.aksi.iter().find_map(|asal| match asal {
                        Action::Daily(DailyAction::RenameFile {
                            from: asal_from,
                            to: asal_to,
                            ..
                        }) if from.ends_with(asal_to) && to.ends_with(asal_from) => {
                            akar_dari_snapshot(checkpoint, asal_from, asal_to)
                        }
                        _ => None,
                    });
                    if let Some(akar) = akar {
                        if let (Some(f), Some(t)) = (
                            path_penuh_ter_resolve(from)
                                .and_then(|p| p.strip_prefix(&akar).ok().map(Path::to_path_buf)),
                            path_penuh_ter_resolve(to)
                                .and_then(|p| p.strip_prefix(&akar).ok().map(Path::to_path_buf)),
                        ) {
                            if !f.as_os_str().is_empty() && !t.as_os_str().is_empty() {
                                *from = f;
                                *to = t;
                            }
                        }
                    }
                }
            }
            langkah.push(LangkahPulih::Kebalikan { aksi });
        }
    }
    langkah
}

/// Apakah teks adalah perintah membatalkan langkah terakhir.
/// Bentuk persis saja (dengan kata panggil/sopan di depan):
/// frasa lain tetap jatuh ke parser biasa, tidak ditebak.
fn frasa_bersih(text: &str) -> String {
    let mut bersih = crate::command::strip_wake_call(text.trim())
        .trim()
        .trim_end_matches(['.', '!', '?'])
        .trim()
        .to_ascii_lowercase();
    for awalan in ["tolong ", "please ", "mohon ", "coba "] {
        if let Some(sisa) = bersih.strip_prefix(awalan) {
            bersih = sisa.trim().to_string();
        }
    }
    bersih.split_whitespace().collect::<Vec<_>>().join(" ")
}

pub fn frasa_batalkan_langkah(text: &str) -> bool {
    matches!(
        frasa_bersih(text).as_str(),
        "batalkan langkah terakhir"
            | "batalkan langkah yang terakhir"
            | "batalkan langkah tadi"
            | "batalkan langkah yang tadi"
            | "undo langkah terakhir"
            | "undo last step"
            | "batalkan transaksi terakhir"
    )
}

/// Perintah membatalkan seluruh tugas pilot terakhir
/// (checkpoint bergrup): frasa persis, terpisah dari
/// "batalkan langkah terakhir".
pub fn frasa_batalkan_tugas(text: &str) -> bool {
    matches!(
        frasa_bersih(text).as_str(),
        "batalkan tugas terakhir"
            | "batalkan tugas yang terakhir"
            | "batalkan tugas pilot terakhir"
            | "undo tugas terakhir"
            | "undo last task"
    )
}

/// Label transaksi dari jenis langkahnya (tanpa isi perintah).
pub fn label_transaksi(actions: &[Action]) -> String {
    let mut kinds: Vec<&str> = Vec::new();
    for action in actions {
        if !kinds.contains(&action.kind()) {
            kinds.push(action.kind());
        }
    }
    if actions.len() <= 1 {
        kinds.join("+")
    } else {
        format!("rencana {} langkah ({})", actions.len(), kinds.join("+"))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn berkas(path: &str, isi: Option<&[u8]>) -> BerkasSnapshot {
        BerkasSnapshot {
            path: PathBuf::from(path),
            ada: isi.is_some(),
            ukuran: isi.map_or(0, |i| i.len() as u64),
            hash: isi.map(crate::sha256::sha256_hex),
            isi: isi.map(<[u8]>::to_vec),
            terpotong: false,
        }
    }

    #[test]
    fn vonis_kosong_tidak_diklaim_sukses() {
        let vonis = verifikasi_pasca(&[], &SnapshotRingan::default());
        assert_eq!(vonis.status, StatusPasca::TidakTerukur);
    }

    #[test]
    fn frasa_batalkan_persis_saja() {
        assert!(frasa_batalkan_langkah("batalkan langkah terakhir"));
        assert!(frasa_batalkan_langkah(
            "Semar, tolong batalkan langkah terakhir."
        ));
        assert!(!frasa_batalkan_langkah(
            "batalkan langkah terakhir lalu hapus semua"
        ));
        assert!(!frasa_batalkan_langkah("batalkan timer 3"));
    }

    #[test]
    fn pulih_berkas_baru_hanya_bila_masih_persis() {
        let sebelum = SnapshotRingan {
            berkas: vec![berkas("/sb/baru.txt", None)],
            ..Default::default()
        };
        let sesudah = SnapshotRingan {
            berkas: vec![berkas("/sb/baru.txt", Some(b"halo"))],
            ..Default::default()
        }
        .tanpa_isi();
        let checkpoint = Checkpoint {
            id: 1,
            label: "create_file".into(),
            at_ms: 0,
            epoch: 0,
            aksi: vec![Action::CreateFile {
                path: PathBuf::from("baru.txt"),
                content: "halo".into(),
            }],
            sebelum,
            sesudah,
            syarat: Vec::new(),
            vonis: StatusPasca::Terverifikasi,
            kebalikan: Vec::new(),
            grup: None,
            kebalikan_label: None,
            kompensasi_selesai: false,
            label_langkah: None,
        };
        let kini_persis = SnapshotRingan {
            berkas: vec![berkas("/sb/baru.txt", Some(b"halo"))],
            ..Default::default()
        };
        assert_eq!(
            rencana_pulih(&checkpoint, &kini_persis),
            vec![LangkahPulih::HapusBaru {
                path: PathBuf::from("/sb/baru.txt")
            }]
        );
        let kini_berubah = SnapshotRingan {
            berkas: vec![berkas("/sb/baru.txt", Some(b"halo diubah Bos"))],
            ..Default::default()
        };
        assert!(matches!(
            rencana_pulih(&checkpoint, &kini_berubah).as_slice(),
            [LangkahPulih::TidakBisa { .. }]
        ));
    }
}
