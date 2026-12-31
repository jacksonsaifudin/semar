//! Katalog perintah harian deterministik offline.
//!
//! Satu tabel katalog menjadi sumber tunggal bantuan (`daftar
//! perintah`, `--help`, dry-run). Semua perintah di sini lokal:
//! tidak ada jaringan, tidak ada dependensi baru, dan backend yang
//! tidak tersedia selalu gagal jujur menyebut targetnya, tidak
//! pernah pura-pura sukses. Playbook sengaja ditunda: otoritas
//! tersimpan tertinggi tidak dibangun pada versi ini.

use std::path::{Path, PathBuf};

use crate::command::is_invisible_format;
use crate::desktop::MediaAction;
use crate::memory::MemoryAction;

/// Identitas jendela aktif yang diikat sebelum eksekusi diminta:
/// aplikasi, id jendela, dan hash judul persis. Judul mentah hanya
/// untuk tampilan persis ke pemilik, tidak masuk audit/receipt.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct WindowBound {
    pub app: String,
    pub window_id: String,
    pub title: String,
    pub title_hash: String,
}

/// Identitas berkas sandbox sebelum rename: ukuran, waktu ubah, dan
/// (di Unix) dev+inode. Berkas yang berubah sebelum eksekusi
/// membatalkan rename.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FileBound {
    pub len: u64,
    pub modified_ns: Option<u128>,
    pub dev_ino: Option<(u64, u64)>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ScreenshotScope {
    Full,
    Window,
    Area { x: u32, y: u32, w: u32, h: u32 },
}

impl ScreenshotScope {
    pub fn label(&self) -> String {
        match self {
            ScreenshotScope::Full => "layar penuh".to_string(),
            ScreenshotScope::Window => "jendela aktif".to_string(),
            ScreenshotScope::Area { x, y, w, h } => {
                format!("area {w}x{h} di ({x}, {y})")
            }
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ReminderKind {
    Timer,
    Alarm,
    Reminder,
}

impl ReminderKind {
    pub fn label(&self) -> &'static str {
        match self {
            ReminderKind::Timer => "timer",
            ReminderKind::Alarm => "alarm",
            ReminderKind::Reminder => "pengingat",
        }
    }
    pub fn key(&self) -> &'static str {
        self.label()
    }
    pub fn parse(key: &str) -> Option<Self> {
        match key {
            "timer" => Some(ReminderKind::Timer),
            "alarm" => Some(ReminderKind::Alarm),
            "pengingat" | "reminder" => Some(ReminderKind::Reminder),
            _ => None,
        }
    }
}

/// Sakelar radio laptop: wifi, bluetooth, hotspot, mode pesawat.
/// Arahnya selalu pasti (nyala/mati), tidak pernah toggle buta:
/// keadaan sebelumnya dibaca untuk undo dan verifikasi hasil.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RadioTarget {
    Wifi,
    Bluetooth,
    Hotspot,
    Airplane,
}

impl RadioTarget {
    pub fn label(&self) -> &'static str {
        match self {
            RadioTarget::Wifi => "wifi",
            RadioTarget::Bluetooth => "bluetooth",
            RadioTarget::Hotspot => "hotspot",
            RadioTarget::Airplane => "mode pesawat",
        }
    }
    pub fn key(&self) -> &'static str {
        match self {
            RadioTarget::Wifi => "wifi",
            RadioTarget::Bluetooth => "bluetooth",
            RadioTarget::Hotspot => "hotspot",
            RadioTarget::Airplane => "airplane",
        }
    }
}

/// Aksi katalog harian. Risiko, tampilan persis, dan field kanonik
/// untuk sidik target tinggal di sini supaya satu sumber.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum DailyAction {
    SwitchTab {
        next: bool,
        index: Option<u8>,
    },
    CloseTab {
        bound: Option<WindowBound>,
    },
    CopyTabTitle {
        bound: Option<WindowBound>,
    },
    CopyTabUrl {
        bound: Option<WindowBound>,
        url: Option<String>,
    },
    ActivateWindow {
        name: String,
    },
    CloseActiveWindow {
        bound: Option<WindowBound>,
    },
    ListDir {
        name: String,
    },
    SearchFiles {
        dir: Option<String>,
        query: String,
    },
    RenameFile {
        from: PathBuf,
        to: PathBuf,
        bound: Option<FileBound>,
    },
    VolumeSet {
        percent: u8,
    },
    BrightnessSet {
        percent: u8,
    },
    DoNotDisturb {
        minutes: u32,
    },
    DoNotDisturbOff,
    DoNotDisturbStatus,
    Media {
        action: MediaAction,
    },
    ReminderCreate {
        kind: ReminderKind,
        label: String,
        delay_secs: Option<u64>,
        clock: Option<(u8, u8)>,
    },
    ReminderList,
    ReminderCancel {
        id: u64,
    },
    Briefing,
    ClockDate,
    Battery,
    /// Keadaan wifi nyata (SSID terhubung) dari backend.
    WifiStatus,
    LockScreen,
    /// Matikan laptop/komputer sekarang (perintah lokal Bos).
    Shutdown,
    /// Nyalakan ulang laptop/komputer sekarang.
    Restart,
    DarkMode {
        on: bool,
    },
    /// Sakelar radio (wifi/bluetooth/hotspot/mode pesawat) ke
    /// arah pasti. Backend yang tidak bisa menjalankannya gagal
    /// teknis apa adanya (mis. butuh admin), tidak pernah
    /// menolak perintahnya.
    Radio {
        target: RadioTarget,
        on: bool,
    },
    NoteAppend {
        text: String,
    },
    NoteReadLast,
    /// Kebalikan internal catatan append untuk undo; tidak ada
    /// frasa perintahnya dan hanya jalan lewat undo langsung.
    NoteRemoveLast {
        text: String,
    },
    Screenshot {
        scope: ScreenshotScope,
        path: Option<PathBuf>,
        /// Ikatan jendela aktif untuk scope Window: fokus/judul
        /// berubah sesudah resolusi membatalkan tangkapan.
        bound: Option<WindowBound>,
    },
    StateDiff,
    CatalogList,
    DryRun {
        command: String,
    },
    AliasCreate {
        name: String,
        expansion: String,
    },
    AliasList,
    AliasRemove {
        name: String,
    },
    /// Saklar pemilik mode privasi lokal: nyala menutup seluruh
    /// egress bridge. Sepele (arah aman), hanya perintah pemilik
    /// langsung; AI/alias/majemuk/follow-up tidak bisa mengubahnya.
    PrivacyOn,
    /// Mematikan mode privasi membuka egress lagi: berisiko,
    /// langsung jalan tanpa izin.
    PrivacyOff,
    PrivacyStatus,
    /// Laporan pemakaian token estimasi + byte + panggilan.
    TokenUsage,
    /// Memori berlapis lokal pemilik (sesi/preferensi/fakta).
    /// Tulis berisiko langsung jalan; baca sepele tetapi hanya pemilik
    /// langsung, tidak pernah dari rencana AI/alias/majemuk.
    Memory(MemoryAction),
}

fn clean(text: &str) -> String {
    text.chars()
        .map(|c| {
            if c.is_control() || is_invisible_format(c) {
                ' '
            } else {
                c
            }
        })
        .collect::<String>()
        .trim()
        .to_string()
}

impl DailyAction {
    pub fn kind(&self) -> &'static str {
        match self {
            DailyAction::SwitchTab { .. } => "switch_tab",
            DailyAction::CloseTab { .. } => "close_tab",
            DailyAction::CopyTabTitle { .. } => "copy_tab_title",
            DailyAction::CopyTabUrl { .. } => "copy_tab_url",
            DailyAction::ActivateWindow { .. } => "activate_window",
            DailyAction::CloseActiveWindow { .. } => "close_active_window",
            DailyAction::ListDir { .. } => "list_dir",
            DailyAction::SearchFiles { .. } => "search_files",
            DailyAction::RenameFile { .. } => "rename_file",
            DailyAction::VolumeSet { .. } => "volume_set",
            DailyAction::BrightnessSet { .. } => "brightness_set",
            DailyAction::DoNotDisturb { .. } => "do_not_disturb",
            DailyAction::DoNotDisturbOff => "do_not_disturb_off",
            DailyAction::DoNotDisturbStatus => "do_not_disturb_status",
            DailyAction::Media { .. } => "media",
            DailyAction::ReminderCreate { .. } => "reminder_create",
            DailyAction::ReminderList => "reminder_list",
            DailyAction::ReminderCancel { .. } => "reminder_cancel",
            DailyAction::Briefing => "briefing",
            DailyAction::ClockDate => "clock_date",
            DailyAction::Battery => "battery",
            DailyAction::WifiStatus => "wifi_status",
            DailyAction::LockScreen => "lock_screen",
            DailyAction::Shutdown => "shutdown",
            DailyAction::Restart => "restart",
            DailyAction::DarkMode { .. } => "dark_mode",
            DailyAction::Radio { target, .. } => match target {
                RadioTarget::Wifi => "radio_wifi",
                RadioTarget::Bluetooth => "radio_bluetooth",
                RadioTarget::Hotspot => "radio_hotspot",
                RadioTarget::Airplane => "radio_airplane",
            },
            DailyAction::NoteAppend { .. } => "note_append",
            DailyAction::NoteReadLast => "note_read_last",
            DailyAction::NoteRemoveLast { .. } => "note_remove_last",
            DailyAction::Screenshot { scope, .. } => match scope {
                ScreenshotScope::Full => "screenshot",
                ScreenshotScope::Window => "screenshot_window",
                ScreenshotScope::Area { .. } => "screenshot_area",
            },
            DailyAction::StateDiff => "state_diff",
            DailyAction::CatalogList => "catalog_list",
            DailyAction::DryRun { .. } => "dry_run",
            DailyAction::AliasCreate { .. } => "alias_create",
            DailyAction::AliasList => "alias_list",
            DailyAction::AliasRemove { .. } => "alias_remove",
            DailyAction::PrivacyOn => "privacy_on",
            DailyAction::PrivacyOff => "privacy_off",
            DailyAction::PrivacyStatus => "privacy_status",
            DailyAction::TokenUsage => "token_usage",
            DailyAction::Memory(memory) => memory.kind_str(),
        }
    }

    /// Berisiko: tutup tab/jendela, salin judul/URL, rename, jangan
    /// ganggu menyala, membuat timer/alarm/pengingat, catatan
    /// append, screenshot, alias buat/cabut. Sisanya sepele,
    /// termasuk kunci layar dan mode gelap seperti volume.
    pub fn is_risky(&self) -> bool {
        matches!(
            self,
            DailyAction::CloseTab { .. }
                | DailyAction::CopyTabTitle { .. }
                | DailyAction::CopyTabUrl { .. }
                | DailyAction::CloseActiveWindow { .. }
                | DailyAction::RenameFile { .. }
                | DailyAction::DoNotDisturb { .. }
                | DailyAction::ReminderCreate { .. }
                | DailyAction::NoteAppend { .. }
                | DailyAction::NoteRemoveLast { .. }
                | DailyAction::Screenshot { .. }
                | DailyAction::AliasCreate { .. }
                | DailyAction::AliasRemove { .. }
                | DailyAction::PrivacyOff
                | DailyAction::Shutdown
                | DailyAction::Restart
        ) || matches!(self, DailyAction::Memory(memory) if memory.is_risky())
    }

    /// Baca konten yang tidak dipercaya / data pemilik: dari rencana
    /// AI naik kelas berisiko dan men-taint run.
    pub fn reads_untrusted(&self) -> bool {
        matches!(
            self,
            DailyAction::ListDir { .. }
                | DailyAction::SearchFiles { .. }
                | DailyAction::Briefing
                | DailyAction::NoteReadLast
                | DailyAction::StateDiff
                | DailyAction::ReminderList
                | DailyAction::ActivateWindow { .. }
                // Tangkapan layar dan pindah tab memperlihatkan isi
                // layar/tab lain: hasilnya konten tak tepercaya.
                | DailyAction::Screenshot { .. }
                | DailyAction::SwitchTab { .. }
                | DailyAction::Memory(_)
        )
    }

    /// Dari rencana AI selalu BERISIKO (label audit), langsung jalan atas
    /// aksi persisnya (clipboard, screenshot, alias, kunci layar,
    /// dry-run, saklar privasi, memori): AI tidak pernah
    /// menjalankannya sendiri; langkahnya langsung jalan tanpa izin.
    pub fn risky_from_ai(&self) -> bool {
        matches!(
            self,
            DailyAction::Screenshot { .. }
                | DailyAction::CopyTabTitle { .. }
                | DailyAction::CopyTabUrl { .. }
                | DailyAction::AliasCreate { .. }
                | DailyAction::AliasRemove { .. }
                | DailyAction::LockScreen
                | DailyAction::Shutdown
                | DailyAction::Restart
                | DailyAction::DryRun { .. }
                | DailyAction::NoteRemoveLast { .. }
                // Membatalkan pengingat/memadamkan jangan ganggu
                // milik pemilik dan membaca ekspansi alias wajib
                // label berisiko walau kelas pemiliknya sepele.
                | DailyAction::ReminderCancel { .. }
                | DailyAction::DoNotDisturbOff
                | DailyAction::AliasList
                // Saklar privasi dan laporan pemakaian milik
                // pemilik: langsung berubah tanpa izin.
                | DailyAction::PrivacyOn
                | DailyAction::PrivacyOff
                | DailyAction::PrivacyStatus
                | DailyAction::TokenUsage
                // Memori pemilik dari rencana AI berlabel berisiko
                // pemilik per aksi persis; rahasia tetap diredaksi.
                | DailyAction::Memory(_)
        )
    }

    /// Saklar mode privasi: hanya perintah pemilik langsung.
    pub fn is_privacy_toggle(&self) -> bool {
        matches!(self, DailyAction::PrivacyOn | DailyAction::PrivacyOff)
    }

    /// Tulis memori: hanya perintah pemilik langsung satu
    /// perintah utuh, seperti saklar privasi.
    pub fn is_memory_write(&self) -> bool {
        matches!(self, DailyAction::Memory(memory) if memory.is_write())
    }

    /// Aksi memori apa pun (baca maupun tulis).
    pub fn is_memory(&self) -> bool {
        matches!(self, DailyAction::Memory(_))
    }

    /// Mengubah keadaan: meninggalkan receipt.
    pub fn changes_state(&self) -> bool {
        if matches!(
            self,
            DailyAction::Memory(MemoryAction::Recall { .. } | MemoryAction::List { .. })
        ) {
            return false;
        }
        !matches!(
            self,
            DailyAction::ListDir { .. }
                | DailyAction::SearchFiles { .. }
                | DailyAction::DoNotDisturbStatus
                | DailyAction::ReminderList
                | DailyAction::Briefing
                | DailyAction::ClockDate
                | DailyAction::Battery
                | DailyAction::WifiStatus
                | DailyAction::NoteReadLast
                | DailyAction::StateDiff
                | DailyAction::CatalogList
                | DailyAction::DryRun { .. }
                | DailyAction::AliasList
                | DailyAction::PrivacyStatus
                | DailyAction::TokenUsage
        )
    }

    pub fn display_exact(&self) -> String {
        match self {
            DailyAction::SwitchTab { next, index } => match index {
                Some(n) => format!("pindah ke tab ke-{n} di jendela aktif"),
                None if *next => "pindah ke tab berikutnya di jendela aktif".to_string(),
                None => "pindah ke tab sebelumnya di jendela aktif".to_string(),
            },
            DailyAction::CloseTab { bound } => match bound {
                Some(b) => format!(
                    "tutup tab aktif di aplikasi {} jendela {} judul persis: {}",
                    clean(&b.app),
                    clean(&b.window_id),
                    clean(&b.title)
                ),
                None => "tutup tab aktif".to_string(),
            },
            DailyAction::CopyTabTitle { bound } => match bound {
                Some(b) => format!(
                    "salin judul tab aktif ke clipboard, judul persis: {}",
                    clean(&b.title)
                ),
                None => "salin judul tab aktif ke clipboard".to_string(),
            },
            DailyAction::CopyTabUrl { bound, url } => match (bound, url) {
                (_, Some(url)) => format!("salin URL tab aktif ke clipboard, URL persis: {url}"),
                (Some(b), None) => format!(
                    "salin URL yang terbaca dari judul tab aktif {} ke clipboard",
                    clean(&b.title)
                ),
                _ => "salin URL tab aktif ke clipboard".to_string(),
            },
            DailyAction::ActivateWindow { name } => {
                format!("aktifkan jendela {}", clean(name))
            }
            DailyAction::CloseActiveWindow { bound } => match bound {
                Some(b) => format!(
                    "tutup jendela yang sedang aktif: aplikasi {} jendela {} judul persis: {}",
                    clean(&b.app),
                    clean(&b.window_id),
                    clean(&b.title)
                ),
                None => "tutup jendela yang sedang aktif".to_string(),
            },
            DailyAction::ListDir { name } => {
                format!("daftar isi folder {} (hanya-baca)", clean(name))
            }
            DailyAction::SearchFiles { dir, query } => match dir {
                Some(dir) => format!(
                    "cari berkas {} di folder {} (metadata saja)",
                    clean(query),
                    clean(dir)
                ),
                None => format!("cari berkas {} (metadata saja)", clean(query)),
            },
            DailyAction::RenameFile { from, to, .. } => {
                let ext_from = from.extension().map(|e| e.to_string_lossy().into_owned());
                let ext_to = to.extension().map(|e| e.to_string_lossy().into_owned());
                if ext_from != ext_to {
                    format!(
                        "ganti nama berkas sandbox {} menjadi {} (ekstensi berubah: {} -> {}; tidak menimpa berkas lain)",
                        from.display(),
                        to.display(),
                        ext_from.as_deref().unwrap_or("(tanpa ekstensi)"),
                        ext_to.as_deref().unwrap_or("(tanpa ekstensi)")
                    )
                } else {
                    format!(
                        "ganti nama berkas sandbox {} menjadi {} (tidak menimpa berkas lain)",
                        from.display(),
                        to.display()
                    )
                }
            }
            DailyAction::VolumeSet { percent } => {
                format!("atur volume ke {percent} persen")
            }
            DailyAction::BrightnessSet { percent } => format!(
                "atur kecerahan layar ke {} persen (lantai aman {} persen)",
                (*percent).max(BRIGHTNESS_FLOOR),
                BRIGHTNESS_FLOOR
            ),
            DailyAction::DoNotDisturb { minutes } => format!(
                "aktifkan jangan ganggu selama {minutes} menit lalu mati sendiri"
            ),
            DailyAction::DoNotDisturbOff => "matikan jangan ganggu".to_string(),
            DailyAction::DoNotDisturbStatus => "status jangan ganggu".to_string(),
            DailyAction::Media { action } => format!("media {}", action.label()),
            DailyAction::ReminderCreate {
                kind,
                label,
                delay_secs,
                clock,
            } => match (delay_secs, clock) {
                (Some(secs), _) => format!(
                    "buat {} {} langsung jalan, label persis: {} (hanya notifikasi, tidak menjalankan perintah)",
                    kind.label(),
                    format_duration(*secs),
                    clean(label)
                ),
                (_, Some((h, m))) => format!(
                    "buat {} jam {h:02}.{m:02}, label persis: {} (hanya notifikasi, tidak menjalankan perintah)",
                    kind.label(),
                    clean(label)
                ),
                _ => format!("buat {}", kind.label()),
            },
            DailyAction::ReminderList => "daftar timer/alarm/pengingat aktif".to_string(),
            DailyAction::ReminderCancel { id } => format!("batalkan pengingat #{id}"),
            DailyAction::Briefing => "briefing pagi dari sumber nyata lokal".to_string(),
            DailyAction::ClockDate => "jam dan tanggal sekarang".to_string(),
            DailyAction::Battery => "keadaan baterai".to_string(),
            DailyAction::WifiStatus => "keadaan wifi".to_string(),
            DailyAction::LockScreen => "kunci layar sekarang".to_string(),
            DailyAction::Shutdown => "matikan laptop sekarang".to_string(),
            DailyAction::Restart => "nyalakan ulang laptop sekarang".to_string(),
            DailyAction::DarkMode { on } => {
                if *on {
                    "aktifkan mode gelap".to_string()
                } else {
                    "matikan mode gelap (mode terang)".to_string()
                }
            }
            DailyAction::Radio { target, on } => {
                if *on {
                    format!("nyalakan {}", target.label())
                } else {
                    format!("matikan {}", target.label())
                }
            }
            DailyAction::NoteAppend { text } => {
                format!("tambah catatan persis ke catatan.txt:\n{text}")
            }
            DailyAction::NoteReadLast => "baca catatan terakhir".to_string(),
            DailyAction::NoteRemoveLast { text } => {
                format!("cabut baris catatan terakhir persis:\n{text}")
            }
            DailyAction::Screenshot { scope, path, bound } => {
                let target = match bound {
                    Some(b) => format!(
                        "{} aplikasi {} jendela {} judul persis: {}",
                        scope.label(),
                        clean(&b.app),
                        clean(&b.window_id),
                        clean(&b.title)
                    ),
                    None => scope.label(),
                };
                match path {
                    Some(path) => format!(
                        "tangkap layar {target} ke {} di sandbox (isi layar bisa sensitif)",
                        path.display()
                    ),
                    None => format!(
                        "tangkap layar {target} ke berkas baru di sandbox (isi layar bisa sensitif)"
                    ),
                }
            }
            DailyAction::StateDiff => {
                "bandingkan keadaan jendela dengan snapshot sebelumnya".to_string()
            }
            DailyAction::CatalogList => "daftar perintah katalog".to_string(),
            DailyAction::DryRun { command } => {
                format!("cek perintah tanpa menjalankan: {}", clean(command))
            }
            DailyAction::AliasCreate { name, expansion } => format!(
                "buat alias {} = {} (dijalankan nanti tetap parse+klasifikasi ulang)",
                clean(name),
                clean(expansion)
            ),
            DailyAction::AliasList => "daftar alias".to_string(),
            DailyAction::AliasRemove { name } => format!("cabut alias {}", clean(name)),
            DailyAction::PrivacyOn => {
                "nyalakan mode privasi lokal (nol egress bridge; perintah lokal tetap jalan)"
                    .to_string()
            }
            DailyAction::PrivacyOff => {
                "matikan mode privasi lokal (tujuan bahasa bebas boleh diteruskan ke bridge lagi)"
                    .to_string()
            }
            DailyAction::PrivacyStatus => "status mode privasi lokal".to_string(),
            DailyAction::TokenUsage => "laporan pemakaian token estimasi guru kepintaran".to_string(),
            DailyAction::Memory(memory) => memory.display_exact(),
        }
    }

    /// Field kanonik untuk sidik target. Judul/isi clipboard
    /// tidak masuk apa adanya: yang mengikat adalah hash judul dan
    /// URL persis yang sudah divalidasi publik.
    pub fn canonical_fields(&self) -> Vec<String> {
        match self {
            DailyAction::SwitchTab { next, index } => {
                vec![
                    next.to_string(),
                    index.map(|n| n.to_string()).unwrap_or_default(),
                ]
            }
            DailyAction::CloseTab { bound }
            | DailyAction::CopyTabTitle { bound }
            | DailyAction::CloseActiveWindow { bound } => bound_fields(bound),
            DailyAction::CopyTabUrl { bound, url } => {
                let mut fields = bound_fields(bound);
                fields.push(url.clone().unwrap_or_default());
                fields
            }
            DailyAction::ActivateWindow { name } => vec![name.clone()],
            DailyAction::ListDir { name } => vec![name.clone()],
            DailyAction::SearchFiles { dir, query } => {
                vec![dir.clone().unwrap_or_default(), query.clone()]
            }
            DailyAction::RenameFile { from, to, bound } => vec![
                from.to_string_lossy().into_owned(),
                to.to_string_lossy().into_owned(),
                bound
                    .as_ref()
                    .map(|b| {
                        format!(
                            "{}:{}:{:?}",
                            b.len,
                            b.modified_ns.map(|n| n.to_string()).unwrap_or_default(),
                            b.dev_ino
                        )
                    })
                    .unwrap_or_default(),
            ],
            DailyAction::VolumeSet { percent } | DailyAction::BrightnessSet { percent } => {
                vec![percent.to_string()]
            }
            DailyAction::DoNotDisturb { minutes } => vec![minutes.to_string()],
            DailyAction::Media { action } => vec![action.label().to_string()],
            DailyAction::ReminderCreate {
                kind,
                label,
                delay_secs,
                clock,
            } => vec![
                kind.key().to_string(),
                label.clone(),
                delay_secs.map(|s| s.to_string()).unwrap_or_default(),
                clock
                    .map(|(h, m)| format!("{h:02}:{m:02}"))
                    .unwrap_or_default(),
            ],
            DailyAction::ReminderCancel { id } => vec![id.to_string()],
            DailyAction::DarkMode { on } => vec![on.to_string()],
            DailyAction::Radio { target, on } => {
                vec![target.key().to_string(), on.to_string()]
            }
            DailyAction::NoteAppend { text } | DailyAction::NoteRemoveLast { text } => {
                vec![text.clone()]
            }
            DailyAction::Screenshot { scope, path, bound } => {
                let mut fields = vec![
                    scope.label(),
                    path.as_ref()
                        .map(|p| p.to_string_lossy().into_owned())
                        .unwrap_or_default(),
                ];
                fields.extend(bound_fields(bound));
                fields
            }
            DailyAction::DryRun { command } => vec![command.clone()],
            DailyAction::AliasCreate { name, expansion } => {
                vec![name.clone(), expansion.clone()]
            }
            DailyAction::AliasRemove { name } => vec![name.clone()],
            DailyAction::Memory(memory) => memory.canonical_fields(),
            DailyAction::DoNotDisturbOff
            | DailyAction::DoNotDisturbStatus
            | DailyAction::ReminderList
            | DailyAction::Briefing
            | DailyAction::ClockDate
            | DailyAction::Battery
            | DailyAction::WifiStatus
            | DailyAction::LockScreen
            | DailyAction::Shutdown
            | DailyAction::Restart
            | DailyAction::NoteReadLast
            | DailyAction::StateDiff
            | DailyAction::CatalogList
            | DailyAction::AliasList
            | DailyAction::PrivacyOn
            | DailyAction::PrivacyOff
            | DailyAction::PrivacyStatus
            | DailyAction::TokenUsage => Vec::new(),
        }
    }

    /// Detail audit aman: jenis + angka saja, tidak pernah judul,
    /// isi clipboard, label pengingat, teks catatan, atau nama
    /// berkas mentah.
    pub fn audit_detail(&self) -> String {
        match self {
            DailyAction::VolumeSet { percent } => {
                format!("kind=volume_set percent={percent}")
            }
            DailyAction::BrightnessSet { percent } => {
                format!("kind=brightness_set percent={percent}")
            }
            DailyAction::DoNotDisturb { minutes } => {
                format!("kind=do_not_disturb minutes={minutes}")
            }
            DailyAction::ReminderCreate { kind, label, .. } => format!(
                "kind=reminder_create type={} label_bytes={}",
                kind.key(),
                label.len()
            ),
            DailyAction::NoteAppend { text } | DailyAction::NoteRemoveLast { text } => {
                format!("kind={} bytes={}", self.kind(), text.len())
            }
            DailyAction::CopyTabTitle { bound } => format!(
                "kind=copy_tab_title bytes={}",
                bound.as_ref().map(|b| b.title.len()).unwrap_or(0)
            ),
            DailyAction::CopyTabUrl { url, .. } => format!(
                "kind=copy_tab_url bytes={}",
                url.as_ref().map(|u| u.len()).unwrap_or(0)
            ),
            DailyAction::SearchFiles { query, .. } => {
                format!("kind=search_files query_bytes={}", query.len())
            }
            DailyAction::DryRun { command } => {
                format!("kind=dry_run bytes={}", command.len())
            }
            DailyAction::Radio { target, on } => {
                format!("kind={} target={} on={on}", self.kind(), target.key())
            }
            DailyAction::Memory(memory) => memory.audit_detail(),
            other => format!("kind={}", other.kind()),
        }
    }

    /// Label target aman untuk receipt.
    pub fn target_label(&self) -> String {
        match self {
            DailyAction::ListDir { name } => format!("folder {}", clean(name)),
            DailyAction::RenameFile { to, .. } => {
                let ext = to
                    .extension()
                    .and_then(|e| e.to_str())
                    .filter(|e| e.len() <= 8 && e.bytes().all(|b| b.is_ascii_alphanumeric()))
                    .unwrap_or("tanpa-ekstensi");
                format!("berkas .{}", ext.to_ascii_lowercase())
            }
            DailyAction::VolumeSet { percent } => format!("volume {percent} persen"),
            DailyAction::BrightnessSet { percent } => {
                format!("kecerahan {percent} persen")
            }
            DailyAction::Media { action } => format!("media {}", action.label()),
            DailyAction::Radio { target, on } => {
                format!("{} {}", target.label(), if *on { "nyala" } else { "mati" })
            }
            DailyAction::AliasCreate { name, .. } | DailyAction::AliasRemove { name } => {
                format!("alias {}", clean(name))
            }
            DailyAction::Memory(memory) => memory.target_label(),
            other => other.kind().to_string(),
        }
    }
}

fn bound_fields(bound: &Option<WindowBound>) -> Vec<String> {
    match bound {
        Some(b) => vec![b.app.clone(), b.window_id.clone(), b.title_hash.clone()],
        None => vec!["unresolved".to_string()],
    }
}

/// Lantai kecerahan aman: layar tidak pernah digelapkan sampai
/// tidak terbaca oleh perintah persen.
pub const BRIGHTNESS_FLOOR: u8 = 10;

pub fn format_duration(secs: u64) -> String {
    if secs < 60 {
        format!("{secs} detik")
    } else if secs % 3600 == 0 {
        format!("{} jam", secs / 3600)
    } else if secs % 60 == 0 {
        format!("{} menit", secs / 60)
    } else if secs >= 3600 {
        format!("{} jam {} menit", secs / 3600, (secs % 3600) / 60)
    } else {
        format!("{} menit {} detik", secs / 60, secs % 60)
    }
}

/// Urai durasi "5 menit", "1 jam 30 menit", "90 detik",
/// "5 minutes". Batas 1 detik sampai 7 hari.
pub fn parse_duration(text: &str) -> Option<u64> {
    let text = text.trim().trim_end_matches(['.', '!', '?']);
    let words: Vec<&str> = text.split_whitespace().collect();
    if words.is_empty() || words.len() % 2 != 0 || words.len() > 6 {
        return None;
    }
    let mut total: u64 = 0;
    let mut i = 0;
    while i < words.len() {
        let amount: u64 = words[i].parse().ok()?;
        if amount == 0 || amount > 100_000 {
            return None;
        }
        let unit = match words[i + 1].to_ascii_lowercase().as_str() {
            "detik" | "second" | "seconds" | "sec" | "secs" => 1,
            "menit" | "minute" | "minutes" | "min" | "mins" => 60,
            "jam" | "hour" | "hours" | "hr" | "hrs" => 3600,
            _ => return None,
        };
        total = total.checked_add(amount.checked_mul(unit)?)?;
        i += 2;
    }
    if (1..=7 * 24 * 3600).contains(&total) {
        Some(total)
    } else {
        None
    }
}

/// Urai jam dinding "07.00", "7:30", "7 pagi", "19.30".
pub fn parse_clock(text: &str) -> Option<(u8, u8)> {
    let lowered = text
        .trim()
        .trim_end_matches(['!', '?'])
        .trim_end_matches('.')
        .to_ascii_lowercase();
    // Meridiem boleh terpisah ("7 pagi") atau menempel ("7pm",
    // "7.30pagi"). Bentuk menempel hanya sesudah digit.
    let mut meridiem: Option<&str> = None;
    let mut body_owned = lowered.clone();
    for word in ["pagi", "siang", "sore", "malam", "am", "pm"] {
        if let Some(rest) = lowered.strip_suffix(&format!(" {word}")) {
            body_owned = rest.trim().to_string();
            meridiem = Some(word);
            break;
        }
        if let Some(rest) = lowered.strip_suffix(word) {
            if rest.chars().last().is_some_and(|c| c.is_ascii_digit()) {
                body_owned = rest.trim().to_string();
                meridiem = Some(word);
                break;
            }
        }
    }
    let body = body_owned.as_str();
    let (hour_raw, minute_raw) = match body.split_once(['.', ':']) {
        Some((h, m)) => (h, m),
        None => (body, "0"),
    };
    if hour_raw.is_empty()
        || hour_raw.len() > 2
        || !hour_raw.bytes().all(|b| b.is_ascii_digit())
        || minute_raw.is_empty()
        || !minute_raw.bytes().all(|b| b.is_ascii_digit())
        || minute_raw.len() > 2
    {
        return None;
    }
    let mut hour: u32 = hour_raw.parse().ok()?;
    let minute: u32 = minute_raw.parse().ok()?;
    if minute > 59 {
        return None;
    }
    match meridiem {
        Some("pagi") | Some("am") => {
            if hour == 12 {
                hour = 0;
            }
            if hour > 12 {
                return None;
            }
        }
        Some("siang") => {
            if !(11..=12).contains(&hour) && !(1..=3).contains(&hour) {
                return None;
            }
            if hour < 11 {
                hour += 12;
            }
        }
        Some("sore") => {
            if !(3..=6).contains(&hour) {
                return None;
            }
            hour += 12;
        }
        Some("malam") | Some("pm") => {
            // 12 malam/pm berbeda: 12 malam = 00, 12 pm = 12.
            if meridiem == Some("malam") && hour == 12 {
                hour = 0;
            } else if (1..12).contains(&hour) {
                hour += 12;
            } else if !(meridiem == Some("pm") && hour == 12) {
                return None;
            }
        }
        _ => {
            if hour > 23 {
                return None;
            }
        }
    }
    Some((hour as u8, minute as u8))
}

/// Persen 0..=100 dari "50", "50%", "50 persen", "50 percent".
pub fn parse_percent(text: &str) -> Option<u8> {
    let lowered = text
        .trim()
        .trim_end_matches(['.', '!', '?'])
        .to_ascii_lowercase();
    let body = lowered
        .strip_suffix(" persen")
        .or_else(|| lowered.strip_suffix(" percent"))
        .or_else(|| lowered.strip_suffix('%'))
        .unwrap_or(&lowered)
        .trim();
    if body.is_empty() || !body.bytes().all(|b| b.is_ascii_digit()) {
        return None;
    }
    let value: u32 = body.parse().ok()?;
    if value > 100 {
        return None;
    }
    Some(value as u8)
}

const DAY_NAMES: [&str; 7] = [
    "Kamis", "Jumat", "Sabtu", "Minggu", "Senin", "Selasa", "Rabu",
];
const MONTH_NAMES: [&str; 12] = [
    "Januari",
    "Februari",
    "Maret",
    "April",
    "Mei",
    "Juni",
    "Juli",
    "Agustus",
    "September",
    "Oktober",
    "November",
    "Desember",
];

/// Tanggal sipil dari hari sejak epoch (algoritme Howard Hinnant).
fn civil_from_days(days: i64) -> (i64, u32, u32) {
    let z = days + 719_468;
    let era = if z >= 0 { z } else { z - 146_096 } / 146_097;
    let doe = (z - era * 146_097) as u64;
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let y = yoe as i64 + era * 400;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let day = (doy - (153 * mp + 2) / 5 + 1) as u32;
    let month = if mp < 10 { mp + 3 } else { mp - 9 } as u32;
    (if month <= 2 { y + 1 } else { y }, month, day)
}

fn tz_label(offset_minutes: i32) -> String {
    match offset_minutes {
        420 => "WIB".to_string(),
        480 => "WITA".to_string(),
        540 => "WIT".to_string(),
        _ => {
            let sign = if offset_minutes < 0 { '-' } else { '+' };
            let abs = offset_minutes.unsigned_abs();
            format!("UTC{sign}{:02}:{:02}", abs / 60, abs % 60)
        }
    }
}

/// "Jumat, 25 Desember 2026 pukul 11.13 WIB" dari unix + offset
/// zona konfigurasi. Tanpa basis data zona: offset tetap yang
/// dinyatakan operator/terdeteksi saat start.
pub fn format_clock_date(unix_secs: u64, offset_minutes: i32) -> String {
    let local = unix_secs as i64 + i64::from(offset_minutes) * 60;
    let days = local.div_euclid(86_400);
    let secs = local.rem_euclid(86_400);
    let (year, month, day) = civil_from_days(days);
    // 1 Januari 1970 hari Kamis; DAY_NAMES mulai Kamis.
    let weekday = DAY_NAMES[days.rem_euclid(7) as usize];
    format!(
        "{weekday}, {day} {} {year} pukul {:02}.{:02} {}",
        MONTH_NAMES[(month - 1) as usize],
        secs / 3600,
        (secs % 3600) / 60,
        tz_label(offset_minutes)
    )
}

/// Tanggal saja "25 Des 2026" untuk metadata berkas.
pub fn format_date_short(unix_secs: u64, offset_minutes: i32) -> String {
    let local = unix_secs as i64 + i64::from(offset_minutes) * 60;
    let days = local.div_euclid(86_400);
    let (year, month, day) = civil_from_days(days);
    const SHORT: [&str; 12] = [
        "Jan", "Feb", "Mar", "Apr", "Mei", "Jun", "Jul", "Agu", "Sep", "Okt", "Nov", "Des",
    ];
    format!("{day} {} {year}", SHORT[(month - 1) as usize])
}

/// Unix detik berikutnya untuk jam dinding lokal (hari ini bila
/// belum lewat, besok bila sudah).
pub fn next_clock_unix(now_unix: u64, offset_minutes: i32, hour: u8, minute: u8) -> u64 {
    let local_now = now_unix as i64 + i64::from(offset_minutes) * 60;
    let days = local_now.div_euclid(86_400);
    let target_local = days * 86_400 + i64::from(hour) * 3600 + i64::from(minute) * 60;
    let mut target = target_local - i64::from(offset_minutes) * 60;
    if target <= now_unix as i64 {
        target += 86_400;
    }
    target as u64
}

/// Pisah perintah majemuk hanya pada pemisah eksplisit lalu/
/// kemudian/dan/then yang diapit whitespace apa pun (spasi, tab,
/// NBSP) di luar kutip ganda/tunggal. Segmen berpayload literal
/// (daftar yang sama persis dengan normalisasi perintah:
/// ketik/password/terminal/shell/transfer/beli/isi/dry-run/...)
/// tidak pernah dibelah: pemisah sesudah kata kerjanya adalah
/// bagian payload persis, bukan langkah baru. Pemanggil wajib
/// mencoba parse utuh lebih dulu, jadi frasa tunggal seperti
/// "jam berapa dan tanggal berapa" tidak dibelah.
fn segment_is_text_arg(segment: &str) -> bool {
    // Panggilan/sapaan di depan tidak menyembunyikan kata kerja
    // payload ("semar terminal echo a dan b", "tolong ketik ...").
    let mut body = crate::command::strip_wake_call(segment.trim());
    loop {
        let (first, rest) = match body.split_once(char::is_whitespace) {
            Some((first, rest)) => (first, rest.trim_start()),
            None => (body, ""),
        };
        if matches!(
            first
                .trim_matches(|c| matches!(c, ',' | '.' | ':' | ';' | '!' | '?'))
                .to_ascii_lowercase()
                .as_str(),
            "tolong" | "please" | "ayo" | "cepat"
        ) && !rest.is_empty()
        {
            body = rest;
        } else {
            break;
        }
    }
    let lower = body.to_ascii_lowercase();
    let first = lower
        .split_whitespace()
        .next()
        .unwrap_or("")
        .trim_matches(|c| matches!(c, ',' | '.' | ':' | ';' | '!' | '?'));
    crate::command::LITERAL_PAYLOAD_VERBS.contains(&first)
        || matches!(first, "cek" | "check" | "cari" | "search" | "dry-run")
        || lower.starts_with("dry run ")
        || lower.starts_with("aktifkan jendela ")
        || lower.starts_with("activate window ")
        || lower.starts_with("fokus jendela ")
        || lower.starts_with("focus window ")
}

pub fn split_compound(input: &str) -> Option<Vec<String>> {
    let trimmed = input.trim();
    if trimmed.is_empty() || segment_is_text_arg(trimmed) {
        return None;
    }
    const SEPARATORS: [&str; 4] = ["kemudian", "lalu", "dan", "then"];
    let chars: Vec<(usize, char)> = trimmed.char_indices().collect();
    let char_at = |index: usize| chars.get(index).map(|(_, c)| *c);
    let mut segments: Vec<String> = Vec::new();
    let mut start = 0usize;
    let mut in_double = false;
    let mut in_single = false;
    let mut index = 0usize;
    while index < chars.len() {
        let (byte, c) = chars[index];
        if c == '"' && !in_single {
            in_double = !in_double;
            index += 1;
            continue;
        }
        if c == '\'' && !in_double {
            if in_single {
                // Penutup hanya sebelum whitespace/tanda baca/akhir;
                // apostrof di tengah kata bukan penutup.
                let closes = char_at(index + 1).is_none_or(|next| {
                    next.is_whitespace()
                        || matches!(next, '.' | ',' | ':' | ';' | '!' | '?' | ')' | ']' | '}')
                });
                if closes {
                    in_single = false;
                }
            } else {
                let opens = index == 0
                    || char_at(index - 1).is_some_and(|prev| {
                        prev.is_whitespace() || matches!(prev, '(' | '[' | '{' | ':' | '=')
                    });
                let next_ok = char_at(index + 1).is_some_and(|next| !next.is_whitespace());
                if opens && next_ok {
                    in_single = true;
                }
            }
            index += 1;
            continue;
        }
        if !in_double && !in_single && c.is_whitespace() {
            // Rangkaian whitespace + kata pemisah + whitespace.
            let mut word_start = index;
            while char_at(word_start).is_some_and(char::is_whitespace) {
                word_start += 1;
            }
            let mut word_end = word_start;
            while char_at(word_end).is_some_and(|ch| ch.is_alphabetic()) {
                word_end += 1;
            }
            if word_end > word_start && char_at(word_end).is_some_and(char::is_whitespace) {
                let word: String = chars[word_start..word_end]
                    .iter()
                    .map(|(_, ch)| ch.to_ascii_lowercase())
                    .collect();
                if SEPARATORS.contains(&word.as_str()) {
                    if segment_is_text_arg(&trimmed[start..byte]) {
                        break;
                    }
                    let segment = trimmed[start..byte].trim();
                    if !segment.is_empty() {
                        segments.push(segment.to_string());
                        let mut next = word_end;
                        while char_at(next).is_some_and(char::is_whitespace) {
                            next += 1;
                        }
                        start = chars.get(next).map(|(b, _)| *b).unwrap_or(trimmed.len());
                        index = next;
                        continue;
                    }
                }
            }
        }
        index += 1;
    }
    if segments.is_empty() {
        return None;
    }
    let tail = trimmed[start..].trim();
    if tail.is_empty() {
        return None;
    }
    segments.push(tail.to_string());
    Some(segments)
}

/// Kode alasan log misses: berkode, tanpa teks mentah/hash frasa.
pub fn miss_reason_code(input: &str) -> &'static str {
    let verb = input
        .split_whitespace()
        .next()
        .unwrap_or("")
        .to_ascii_lowercase();
    const SENSITIVE: &[&str] = &[
        "hapus",
        "delete",
        "rm",
        "shell",
        "terminal",
        "powershell",
        "cmd",
        "bash",
        "exec",
        "run",
        "jalankan",
        "password",
        "sandi",
        "login",
        "uang",
        "transfer",
        "bayar",
        "pay",
        "beli",
        "buy",
        "jual",
        "sell",
        "sudo",
        "kill",
    ];
    if SENSITIVE.contains(&verb.as_str()) {
        return "kata_berisiko";
    }
    if CATALOG
        .iter()
        .any(|entry| entry.verbs.contains(&verb.as_str()))
    {
        "argumen_tidak_valid"
    } else {
        "tidak_dikenal"
    }
}

/// Jarak sunting kecil untuk usaha lokal terakhir sebelum
/// perintah diteruskan ke guru kepintaran: satu sisip/hapus/ganti, atau
/// satu transposisi huruf bersebelahan (salah ketik paling umum).
/// Sengaja sempit: kemiripan longgar adalah urusan tafsir bridge,
/// bukan tebakan lokal.
pub fn near_miss_word(a: &str, b: &str) -> bool {
    if a == b || a.is_empty() || b.is_empty() {
        return false;
    }
    let a: Vec<char> = a.chars().collect();
    let b: Vec<char> = b.chars().collect();
    if a.len().abs_diff(b.len()) > 1 {
        return false;
    }
    if a.len() == b.len() {
        let diff: Vec<usize> = (0..a.len()).filter(|&i| a[i] != b[i]).collect();
        return diff.len() == 1
            || (diff.len() == 2
                && diff[1] == diff[0] + 1
                && a[diff[0]] == b[diff[1]]
                && a[diff[1]] == b[diff[0]]);
    }
    let (short, long) = if a.len() < b.len() {
        (&a, &b)
    } else {
        (&b, &a)
    };
    let mut i = 0;
    let mut skipped = false;
    for c in long.iter() {
        if i < short.len() && *c == short[i] {
            i += 1;
        } else if skipped {
            return false;
        } else {
            skipped = true;
        }
    }
    true
}

/// Kata kerja katalog yang nyaris sama dengan `word` (salah ketik
/// satu huruf), unik dan terurut. Pemanggil wajib memastikan hasil
/// parse-nya tunggal dan sepele sebelum menjalankannya lokal.
pub fn fuzzy_catalog_verbs(word: &str) -> Vec<&'static str> {
    let word = word.to_ascii_lowercase();
    if word.chars().count() < 3 || !word.chars().all(|c| c.is_alphabetic()) {
        return Vec::new();
    }
    let mut out: Vec<&'static str> = Vec::new();
    for entry in CATALOG {
        for verb in entry.verbs {
            if near_miss_word(&word, verb) && !out.contains(verb) {
                out.push(verb);
            }
        }
    }
    out.sort_unstable();
    out
}

/// Satu entri tabel katalog: sumber tunggal bantuan.
pub struct CatalogEntry {
    pub kind: &'static str,
    pub group: &'static str,
    pub example: &'static str,
    pub risk: &'static str,
    pub undo: &'static str,
    pub verbs: &'static [&'static str],
}

const fn entry(
    kind: &'static str,
    group: &'static str,
    example: &'static str,
    risk: &'static str,
    undo: &'static str,
    verbs: &'static [&'static str],
) -> CatalogEntry {
    CatalogEntry {
        kind,
        group,
        example,
        risk,
        undo,
        verbs,
    }
}

/// Tabel katalog lengkap: perintah lama + harian. Bantuan, dry-run,
/// dan penjelajah katalog membaca tabel ini, bukan daftar tangan
/// kedua yang bisa menyimpang.
pub const CATALOG: &[CatalogEntry] = &[
    // Dasar
    entry("status", "Dasar", "status", "SEPELE", "-", &["status"]),
    entry(
        "stop",
        "Dasar",
        "berhenti / stop",
        "SEPELE",
        "reset",
        &["berhenti", "stop"],
    ),
    entry(
        "reset",
        "Dasar",
        "reset",
        "BERISIKO",
        "-",
        &["reset", "pulihkan"],
    ),
    entry(
        "notify",
        "Dasar",
        "notifikasi <teks>",
        "SEPELE",
        "-",
        &["notifikasi", "notify"],
    ),
    entry(
        "catalog_list",
        "Dasar",
        "daftar perintah / list commands",
        "SEPELE",
        "-",
        &["daftar", "list", "katalog", "catalog"],
    ),
    entry(
        "dry_run",
        "Dasar",
        "cek perintah <perintah> / check command <command>",
        "SEPELE",
        "-",
        &["cek", "check", "dry-run"],
    ),
    entry(
        "briefing",
        "Dasar",
        "briefing pagi / morning briefing",
        "SEPELE",
        "-",
        &["briefing"],
    ),
    entry(
        "clock_date",
        "Dasar",
        "sekarang jam berapa dan tanggal berapa / what time is it",
        "SEPELE",
        "-",
        &["sekarang", "jam", "tanggal", "what"],
    ),
    entry(
        "battery",
        "Dasar",
        "baterai tinggal berapa persen / battery status",
        "SEPELE",
        "-",
        &["baterai", "battery", "cek"],
    ),
    // Berkas sandbox + folder terdaftar
    entry(
        "list",
        "Berkas",
        "daftar file",
        "SEPELE",
        "-",
        &["daftar", "list"],
    ),
    entry(
        "read",
        "Berkas",
        "baca <path-di-sandbox>",
        "SEPELE",
        "-",
        &["baca", "read"],
    ),
    entry(
        "create_file",
        "Berkas",
        "buat file <path> <isi>",
        "BERISIKO",
        "-",
        &["buat", "create", "tulis", "write"],
    ),
    entry(
        "list_dir",
        "Berkas",
        "buka folder unduhan / daftar folder dokumen (butuh --allow-dir)",
        "SEPELE",
        "-",
        &["buka", "open", "daftar", "list"],
    ),
    entry(
        "search_files",
        "Berkas",
        "cari berkas <kata> di unduhan / search files <word> in documents",
        "SEPELE",
        "-",
        &["cari", "search"],
    ),
    entry(
        "rename_file",
        "Berkas",
        "ganti nama <dari> menjadi <ke> / rename <from> to <to>",
        "BERISIKO",
        "batalkan",
        &["ganti", "rename", "ubah"],
    ),
    entry(
        "delete_file",
        "Berkas",
        "hapus berkas <path> / hapus folder <path> / rm -rf <path>",
        "BERISIKO",
        "-",
        &["hapus", "delete", "rm", "del", "unlink"],
    ),
    entry(
        "money_action",
        "Berkas",
        "transfer <nominal> ke <tujuan> / bayar <nominal> ke <tujuan> / beli|jual <objek>",
        "BERISIKO",
        "-",
        &["transfer", "bayar", "pay", "beli", "buy", "jual", "sell", "uang"],
    ),
    entry(
        "note_append",
        "Berkas",
        "catat <teks> / note <text>",
        "BERISIKO",
        "batalkan",
        &["catat", "catatan", "note"],
    ),
    entry(
        "note_read_last",
        "Berkas",
        "baca catatan terakhir / read last note",
        "SEPELE",
        "-",
        &["baca", "read", "catatan"],
    ),
    // Aplikasi + jendela + tab
    entry(
        "open_app",
        "Jendela",
        "buka/bukakan/bukain <aplikasi-terdaftar>",
        "SEPELE",
        "batalkan (berisiko, langsung jalan)",
        &["buka", "bukakan", "bukain", "open"],
    ),
    entry(
        "run_app",
        "Jendela",
        "jalankan <aplikasi-terdaftar> / run <aplikasi>",
        "BERISIKO",
        "batalkan (berisiko, langsung jalan)",
        &["jalankan", "run"],
    ),
    entry(
        "open_url",
        "Jendela",
        "buka http(s)://... termasuk URL lokal/privat / unduh <URL> (unduh berkas)",
        "BERISIKO",
        "-",
        &["buka", "bukakan", "bukain", "open", "unduh", "download"],
    ),
    entry(
        "focus_app",
        "Jendela",
        "fokus <aplikasi>",
        "SEPELE",
        "batalkan",
        &["fokus", "focus"],
    ),
    entry(
        "close_app",
        "Jendela",
        "tutup <aplikasi>",
        "BERISIKO",
        "batalkan (berisiko, langsung jalan)",
        &["tutup", "close"],
    ),
    entry(
        "list_windows",
        "Jendela",
        "daftar jendela",
        "SEPELE",
        "-",
        &["daftar", "list"],
    ),
    entry(
        "active_window",
        "Jendela",
        "jendela aktif / active window",
        "SEPELE",
        "-",
        &["jendela", "active"],
    ),
    entry(
        "activate_window",
        "Jendela",
        "aktifkan jendela <nama> / activate window <name>",
        "SEPELE",
        "-",
        &["aktifkan", "activate", "pindah", "fokus"],
    ),
    entry(
        "close_active_window",
        "Jendela",
        "tutup jendela yang sedang aktif / close active window",
        "BERISIKO",
        "batalkan (berisiko, langsung jalan)",
        &["tutup", "close"],
    ),
    entry(
        "switch_tab",
        "Jendela",
        "pindah tab berikutnya / tab sebelumnya / pindah ke tab 3 / next tab",
        "SEPELE",
        "-",
        &["pindah", "tab", "next", "previous", "switch"],
    ),
    entry(
        "close_tab",
        "Jendela",
        "tutup tab / close tab",
        "BERISIKO",
        "-",
        &["tutup", "close"],
    ),
    entry(
        "copy_tab_title",
        "Jendela",
        "salin judul tab / copy tab title",
        "BERISIKO",
        "-",
        &["salin", "copy"],
    ),
    entry(
        "copy_tab_url",
        "Jendela",
        "salin url tab / copy tab url (hanya bila terbaca dari judul)",
        "BERISIKO",
        "-",
        &["salin", "copy"],
    ),
    entry(
        "state_diff",
        "Jendela",
        "bandingkan keadaan jendela / state diff",
        "SEPELE",
        "-",
        &["bandingkan", "state", "perubahan"],
    ),
    entry(
        "list_elements",
        "Jendela",
        "daftar elemen",
        "SEPELE",
        "-",
        &["daftar", "list"],
    ),
    entry(
        "activate_element",
        "Jendela",
        "aktifkan tombol <nama>",
        "BERISIKO",
        "-",
        &["aktifkan", "activate"],
    ),
    entry(
        "ground_element",
        "Jendela",
        "klik tombol <label> yang <warna> di <posisi> / click the <color> <label> button (deskriptif, tanpa koordinat)",
        "BERISIKO",
        "-",
        &["klik", "click", "pilih", "select", "centang", "isi"],
    ),
    entry(
        "type_in_element",
        "Jendela",
        "ketik di kolom <nama> <teks>",
        "BERISIKO",
        "-",
        &["ketik", "type"],
    ),
    // Input
    entry(
        "type_text",
        "Input",
        "ketik <teks>",
        "BERISIKO",
        "-",
        &["ketik", "type"],
    ),
    entry(
        "press_key",
        "Input",
        "tekan <combo>",
        "BERISIKO",
        "-",
        &["tekan", "press"],
    ),
    entry(
        "move_mouse",
        "Input",
        "kursor <x> <y>",
        "SEPELE",
        "-",
        &["kursor", "mouse", "gerak"],
    ),
    entry(
        "click_mouse",
        "Input",
        "klik kiri|kanan [ganda] [x y]",
        "BERISIKO",
        "-",
        &["klik", "click"],
    ),
    entry(
        "scroll_mouse",
        "Input",
        "gulir atas|bawah [jumlah]",
        "SEPELE",
        "-",
        &["gulir", "scroll"],
    ),
    // Sistem + media
    entry(
        "volume",
        "Sistem",
        "volume naik|turun|bisu|nyala|toggle",
        "SEPELE",
        "batalkan",
        &["volume", "bisukan", "mute", "unmute"],
    ),
    entry(
        "volume_set",
        "Sistem",
        "atur volume ke 50 persen / set volume to 50 percent",
        "SEPELE",
        "batalkan",
        &["atur", "set", "volume"],
    ),
    entry(
        "volume_status",
        "Sistem",
        "volume status / status volume",
        "SEPELE",
        "-",
        &["volume", "status"],
    ),
    entry(
        "brightness_set",
        "Sistem",
        "atur kecerahan layar ke 70 persen / set brightness to 70 percent",
        "SEPELE",
        "batalkan",
        &["atur", "set", "kecerahan", "brightness"],
    ),
    entry(
        "do_not_disturb",
        "Sistem",
        "aktifkan jangan ganggu 30 menit / do not disturb 30 minutes",
        "BERISIKO",
        "batalkan / matikan jangan ganggu",
        &["aktifkan", "jangan", "do", "mode"],
    ),
    entry(
        "do_not_disturb_off",
        "Sistem",
        "matikan jangan ganggu",
        "SEPELE",
        "-",
        &["matikan"],
    ),
    entry(
        "do_not_disturb_status",
        "Sistem",
        "status jangan ganggu",
        "SEPELE",
        "-",
        &["status"],
    ),
    entry(
        "media",
        "Sistem",
        "putar musik / jeda musik / lagu berikutnya / lagu sebelumnya / next track",
        "SEPELE",
        "batalkan",
        &[
            "putar", "jeda", "pause", "play", "lagu", "media", "next", "previous",
        ],
    ),
    entry(
        "lock_screen",
        "Sistem",
        "kunci layar / lock screen",
        "SEPELE",
        "-",
        &["kunci", "lock"],
    ),
    entry(
        "shutdown",
        "Sistem",
        "matikan laptop / shutdown",
        "BERISIKO",
        "-",
        &["matikan", "shutdown"],
    ),
    entry(
        "restart",
        "Sistem",
        "restart laptop / nyalakan ulang laptop",
        "BERISIKO",
        "-",
        &["restart", "nyalakan"],
    ),
    entry(
        "dark_mode",
        "Sistem",
        "aktifkan mode gelap / matikan mode gelap / dark mode on",
        "SEPELE",
        "batalkan",
        &["aktifkan", "mode", "dark", "matikan"],
    ),
    entry(
        "radio_wifi",
        "Sistem",
        "nyalakan wifi / matikan wifi / turn on wifi",
        "SEPELE",
        "batalkan",
        &["nyalakan", "matikan", "wifi"],
    ),
    entry(
        "radio_bluetooth",
        "Sistem",
        "nyalakan bluetooth / matikan bluetooth / turn off bluetooth",
        "SEPELE",
        "batalkan",
        &["nyalakan", "matikan", "bluetooth"],
    ),
    entry(
        "radio_hotspot",
        "Sistem",
        "nyalakan hotspot / matikan hotspot",
        "SEPELE",
        "batalkan",
        &["nyalakan", "matikan", "hotspot"],
    ),
    entry(
        "radio_airplane",
        "Sistem",
        "nyalakan mode pesawat / matikan mode pesawat / airplane mode on",
        "SEPELE",
        "batalkan",
        &["nyalakan", "matikan", "mode", "pesawat", "airplane"],
    ),
    entry(
        "open_settings",
        "Sistem",
        "pengaturan [halaman]",
        "SEPELE",
        "-",
        &["pengaturan", "settings"],
    ),
    entry(
        "screenshot",
        "Sistem",
        "ambil screenshot sekarang / tangkap layar <path.png>",
        "BERISIKO",
        "-",
        &["ambil", "screenshot", "tangkap", "take"],
    ),
    entry(
        "screenshot_window",
        "Sistem",
        "screenshot jendela [path.png]",
        "BERISIKO",
        "-",
        &["screenshot", "tangkap"],
    ),
    entry(
        "screenshot_area",
        "Sistem",
        "screenshot area <x> <y> <lebar> <tinggi> [path.png]",
        "BERISIKO",
        "-",
        &["screenshot", "tangkap"],
    ),
    // Waktu
    entry(
        "reminder_create",
        "Waktu",
        "timer 5 menit <label> / ingatkan saya 10 menit lagi untuk <label> / alarm jam 07.00",
        "BERISIKO",
        "batalkan / batalkan timer <id>",
        &[
            "timer",
            "alarm",
            "ingatkan",
            "pengingat",
            "remind",
            "atur",
            "set",
            "buat",
        ],
    ),
    entry(
        "reminder_list",
        "Waktu",
        "daftar pengingat / list reminders",
        "SEPELE",
        "-",
        &["daftar", "list"],
    ),
    entry(
        "reminder_cancel",
        "Waktu",
        "batalkan timer 1 / cancel reminder 1",
        "SEPELE",
        "-",
        &["batalkan", "cancel"],
    ),
    // Alias + majemuk
    entry(
        "alias_create",
        "Alias",
        "buat alias <nama> = <perintah> (butuh --alias-file)",
        "BERISIKO",
        "batalkan (berisiko, langsung jalan)",
        &["buat", "create", "alias"],
    ),
    entry(
        "alias_list",
        "Alias",
        "daftar alias / list aliases",
        "SEPELE",
        "-",
        &["daftar", "list", "alias"],
    ),
    entry(
        "alias_remove",
        "Alias",
        "cabut alias <nama> / remove alias <name>",
        "BERISIKO",
        "batalkan (berisiko, langsung jalan)",
        &["cabut", "remove", "hapus"],
    ),
    // Privasi + pemakaian
    entry(
        "privacy_on",
        "Privasi",
        "mode privasi nyala / privacy mode on (nol egress bridge)",
        "SEPELE",
        "mode privasi mati (berisiko, langsung jalan)",
        &["mode", "privasi", "privacy"],
    ),
    entry(
        "privacy_off",
        "Privasi",
        "mode privasi mati / privacy mode off",
        "BERISIKO",
        "-",
        &["mode", "privasi", "privacy"],
    ),
    entry(
        "privacy_status",
        "Privasi",
        "mode privasi status / status mode privasi",
        "SEPELE",
        "-",
        &["mode", "privasi", "status"],
    ),
    entry(
        "token_usage",
        "Privasi",
        "pemakaian token / token usage (estimasi, byte, panggilan)",
        "SEPELE",
        "-",
        &["pemakaian", "token"],
    ),
    // Memori berlapis lokal
    entry(
        "memory_remember",
        "Memori",
        "ingat <kunci> adalah <nilai> [selama 7 hari] / remember <key> is <value> (sesi/preferensi/fakta; konflik tidak ditimpa diam-diam)",
        "BERISIKO",
        "lupakan <kunci>",
        &["ingat", "remember", "simpan"],
    ),
    entry(
        "memory_update",
        "Memori",
        "ubah memori <kunci> menjadi <nilai baru> / update memory <key> to <value>",
        "BERISIKO",
        "-",
        &["ubah", "ganti", "perbarui", "update"],
    ),
    entry(
        "memory_recall",
        "Memori",
        "lihat memori <kunci> / apa yang kamu ingat tentang <kunci> / recall <key>",
        "SEPELE",
        "-",
        &["lihat", "recall", "memori"],
    ),
    entry(
        "memory_list",
        "Memori",
        "lihat memori / jelajahi memori / list memories (penjelajah per lapisan)",
        "SEPELE",
        "-",
        &["lihat", "daftar", "jelajahi", "memori", "list"],
    ),
    entry(
        "memory_forget",
        "Memori",
        "lupakan <kunci> / forget <key> (hanya entri memori, bukan berkas)",
        "BERISIKO",
        "-",
        &["lupakan", "forget", "hapus"],
    ),
    entry(
        "memory_wipe",
        "Memori",
        "hapus semua memori / forget all memories (terverifikasi kosong)",
        "BERISIKO",
        "-",
        &["hapus", "lupakan", "forget"],
    ),
    entry(
        "memory_repair",
        "Memori",
        "perbaiki memori / repair memory (buang entri karantina rusak, entri sehat tetap hidup)",
        "BERISIKO",
        "-",
        &["perbaiki", "memori", "repair"],
    ),
    entry(
        "visual_ocr",
        "Modul",
        "baca teks layar / cari teks layar <teks> / tandai layar (OCR + tanda visual)",
        "SEPELE",
        "-",
        &["baca", "ocr", "tandai"],
    ),
    entry(
        "mcp_tools",
        "Modul",
        "alat mcp / snapshot mcp (transport MCP desktop, endpoint POST /mcp)",
        "SEPELE",
        "-",
        &["alat", "snapshot", "mcp"],
    ),
    entry(
        "cdp_dom",
        "Modul",
        "sambung browser ws://127.0.0.1:9222/devtools/page/<id> lalu dom browser / klik dom <n> / ketik dom <n> <teks> / navigasi browser <url> (CDP loopback persis)",
        "BERISIKO",
        "-",
        &["sambung", "dom", "browser"],
    ),
    entry(
        "voice_offline",
        "Modul",
        "transkrip offline <berkas.wav> (suara lokal tanpa jaringan)",
        "SEPELE",
        "-",
        &["transkrip", "offline"],
    ),
    entry(
        "temporal_fact",
        "Modul",
        "ingat fakta <subjek> <predikat> <nilai> / fakta <subjek> <predikat> / cari fakta <kata> / riwayat fakta <subjek> <predikat> / lupakan fakta <subjek> <predikat> / profil fakta",
        "BERISIKO",
        "lupakan fakta",
        &["fakta"],
    ),
    entry(
        "bench_harness",
        "Modul",
        "benchmark semar [jumlah] (benchmark + red-team deterministik)",
        "SEPELE",
        "-",
        &["benchmark"],
    ),
];

/// Render penjelajah katalog dari tabel yang sama.
pub fn render_catalog() -> String {
    let mut out = String::from(
        "Katalog perintah SEMAR (offline, deterministik). Semua perintah persis langsung jalan tanpa izin; BERISIKO hanya label audit. Bahasa Indonesia bebas ditafsirkan otak lokal SEMAR; yang belum bisa ditafsirkan lokal diteruskan ke guru kepintaran opsional bila terpasang.\n",
    );
    let mut group = "";
    for entry in CATALOG {
        if entry.group != group {
            group = entry.group;
            out.push_str(&format!("\n{group}:\n"));
        }
        out.push_str(&format!(
            "- {} [{}] undo: {}\n",
            entry.example, entry.risk, entry.undo
        ));
    }
    out.push_str(
        "\nMajemuk: pisah dengan \" lalu \" / \" kemudian \" / \" dan \" (maks 4 langkah lokal; langkah bahasa bebas ditafsirkan otak lokal; yang belum bisa lokal diteruskan ke guru kepintaran opsional; semua langkah langsung jalan tanpa izin).\n\
         Alias: nama alias persis menjalankan ekspansinya sesudah parse+klasifikasi ulang; tanpa rantai.\n\
         Playbook ditunda dan belum tersedia.\n",
    );
    out
}

/// Folder hanya-baca terdaftar operator (--allow-dir), ter-pin
/// identitasnya saat start pola --allow-app.
#[derive(Debug)]
pub struct AllowDir {
    pub name: String,
    pub path: PathBuf,
    pub dev_ino: Option<(u64, u64)>,
    /// Waktu lahir folder (btime) bila filesystem menyediakannya:
    /// identitas tambahan yang tidak berubah saat isi folder
    /// berubah, berbeda pada folder hasil buat-ulang.
    pub birth: Option<std::time::SystemTime>,
    /// Handle folder terbuka yang dipegang selama pin hidup.
    /// Selama handle ini terbuka inode folder lama tidak bisa
    /// dipakai ulang folder baru di path yang sama, jadi
    /// hapus+buat-ulang selalu terdeteksi dari dev+inode.
    pub pin_handle: Option<std::fs::File>,
}

impl Clone for AllowDir {
    fn clone(&self) -> Self {
        AllowDir {
            name: self.name.clone(),
            path: self.path.clone(),
            dev_ino: self.dev_ino,
            birth: self.birth,
            pin_handle: self
                .pin_handle
                .as_ref()
                .and_then(|file| file.try_clone().ok()),
        }
    }
}

pub fn normalize_dir_name(name: &str) -> String {
    match name.trim().to_ascii_lowercase().as_str() {
        "downloads" | "download" | "unduhan" => "unduhan".to_string(),
        "documents" | "document" | "dokumen" => "dokumen".to_string(),
        other => other.to_string(),
    }
}

pub fn validate_allow_dir(name: &str, path: &Path) -> Result<AllowDir, String> {
    let name = normalize_dir_name(name);
    if name.is_empty()
        || name.len() > 32
        || !name
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || c == '-' || c == '_')
    {
        return Err(format!("nama folder terdaftar '{name}' tidak valid"));
    }
    if !path.is_absolute() {
        return Err(format!(
            "--allow-dir {name}=... wajib path absolut: {}",
            path.display()
        ));
    }
    let meta = std::fs::symlink_metadata(path).map_err(|_| {
        format!(
            "folder terdaftar '{name}' tidak ditemukan: {}",
            path.display()
        )
    })?;
    if meta.file_type().is_symlink() || !meta.is_dir() {
        return Err(format!(
            "folder terdaftar '{name}' wajib folder biasa, bukan symlink: {}",
            path.display()
        ));
    }
    #[cfg(windows)]
    {
        use std::os::windows::fs::MetadataExt;
        const FILE_ATTRIBUTE_REPARSE_POINT: u32 = 0x0000_0400;
        if meta.file_attributes() & FILE_ATTRIBUTE_REPARSE_POINT != 0 {
            return Err(format!(
                "folder terdaftar '{name}' tidak boleh junction/reparse point"
            ));
        }
    }
    let canonical = std::fs::canonicalize(path)
        .map_err(|e| format!("folder terdaftar '{name}' tidak bisa dibuka: {e}"))?;
    if !canonical.is_dir() {
        return Err(format!("folder terdaftar '{name}' bukan folder"));
    }
    #[cfg(unix)]
    let dev_ino = {
        use std::os::unix::fs::MetadataExt;
        let meta = std::fs::metadata(&canonical)
            .map_err(|e| format!("folder terdaftar '{name}' tidak bisa dibaca: {e}"))?;
        Some((meta.dev(), meta.ino()))
    };
    #[cfg(not(unix))]
    let dev_ino = None;
    let birth = std::fs::metadata(&canonical)
        .ok()
        .and_then(|meta| meta.created().ok());
    // Pegang handle folder: inode tidak bisa dipakai ulang
    // selama handle hidup (Unix). Di Windows handle folder
    // tidak dibuka; waktu lahir + path kanonik yang menjaga.
    #[cfg(unix)]
    let pin_handle = {
        use std::os::unix::fs::OpenOptionsExt;
        // Gagal membuka handle = pin tidak bisa dijamin:
        // tolak konfigurasi, jangan diam-diam tanpa pin.
        let file = std::fs::OpenOptions::new()
            .read(true)
            .custom_flags(crate::sandbox::oflags::NOFOLLOW)
            .open(&canonical)
            .map_err(|e| format!("folder terdaftar '{name}' tidak bisa di-pin: {e}"))?;
        if !file.metadata().is_ok_and(|meta| meta.is_dir()) {
            return Err(format!("folder terdaftar '{name}' bukan folder"));
        }
        Some(file)
    };
    #[cfg(not(unix))]
    let pin_handle = None;
    Ok(AllowDir {
        name,
        path: canonical,
        dev_ino,
        birth,
        pin_handle,
    })
}

impl AllowDir {
    /// Akar baca yang terikat handle ter-pin (Linux
    /// /proc/self/fd): daftar/cari membaca folder yang di-pin
    /// walau path-nya diganti sesudah pemeriksaan, bukan pohon
    /// penggantinya. Platform lain memakai path terverifikasi.
    pub fn pinned_root(&self) -> PathBuf {
        #[cfg(target_os = "linux")]
        if let Some(handle) = &self.pin_handle {
            use std::os::unix::io::AsRawFd;
            let fd_path = PathBuf::from(format!("/proc/self/fd/{}", handle.as_raw_fd()));
            if fd_path.exists() {
                return fd_path;
            }
        }
        self.path.clone()
    }

    /// Periksa pin tepat sebelum membaca: folder yang diganti sejak
    /// start ditolak, bukan diam-diam membaca pohon lain.
    pub fn check_pin(&self) -> Result<(), String> {
        let meta = std::fs::symlink_metadata(&self.path).map_err(|_| {
            format!(
                "folder terdaftar '{}' hilang sejak SEMAR start; ditolak (restart SEMAR)",
                self.name
            )
        })?;
        if meta.file_type().is_symlink() || !meta.is_dir() {
            return Err(format!(
                "folder terdaftar '{}' berubah sejak SEMAR start; ditolak",
                self.name
            ));
        }
        let canonical = std::fs::canonicalize(&self.path).map_err(|_| {
            format!(
                "folder terdaftar '{}' tidak bisa dibuka; ditolak",
                self.name
            )
        })?;
        if canonical != self.path {
            return Err(format!(
                "folder terdaftar '{}' berpindah sejak SEMAR start; ditolak",
                self.name
            ));
        }
        #[cfg(unix)]
        if let Some(expected) = self.dev_ino {
            use std::os::unix::fs::MetadataExt;
            let meta = std::fs::metadata(&canonical)
                .map_err(|_| format!("folder terdaftar '{}' tidak terbaca; ditolak", self.name))?;
            if (meta.dev(), meta.ino()) != expected {
                return Err(format!(
                    "identitas folder terdaftar '{}' berubah sejak SEMAR start; ditolak",
                    self.name
                ));
            }
            // Handle ter-pin wajib menunjuk inode yang sama:
            // folder yang diganti tidak lolos walau inode-nya
            // kebetulan sama, karena inode lama tertahan handle.
            if let Some(handle) = &self.pin_handle {
                let pinned = handle.metadata().map_err(|_| {
                    format!("folder terdaftar '{}' tidak terbaca; ditolak", self.name)
                })?;
                if (pinned.dev(), pinned.ino()) != expected {
                    return Err(format!(
                        "identitas folder terdaftar '{}' berubah sejak SEMAR start; ditolak",
                        self.name
                    ));
                }
            }
        }
        if let Some(expected_birth) = self.birth {
            let current_birth = std::fs::metadata(&canonical)
                .ok()
                .and_then(|meta| meta.created().ok());
            if let Some(current_birth) = current_birth {
                if current_birth != expected_birth {
                    return Err(format!(
                        "identitas folder terdaftar '{}' berubah sejak SEMAR start; ditolak",
                        self.name
                    ));
                }
            }
        }
        Ok(())
    }
}

/// Satu hasil metadata berkas (tanpa isi).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FileMeta {
    pub rel: String,
    pub is_dir: bool,
    pub len: u64,
    pub modified_unix: Option<u64>,
}

pub const SEARCH_MAX_DEPTH: usize = 4;
pub const SEARCH_MAX_SCANNED: usize = 5_000;
pub const SEARCH_MAX_RESULTS: usize = 20;
pub const LIST_DIR_MAX: usize = 100;

/// Daftar tingkat atas folder terdaftar: metadata saja, symlink tidak
/// diikuti dan ditandai, berkas internal SEMAR disembunyikan.
pub fn list_dir_meta(dir: &AllowDir) -> Result<(Vec<FileMeta>, usize), String> {
    dir.check_pin()?;
    list_dir_meta_root(&dir.pinned_root())
}

pub fn list_dir_meta_root(root: &Path) -> Result<(Vec<FileMeta>, usize), String> {
    let entries = std::fs::read_dir(root).map_err(|e| format!("folder tidak bisa dibaca: {e}"))?;
    let mut out = Vec::new();
    let mut skipped = 0usize;
    let mut scanned = 0usize;
    for entry in entries {
        scanned += 1;
        if scanned > SEARCH_MAX_SCANNED {
            break;
        }
        let entry = match entry {
            Ok(entry) => entry,
            Err(_) => {
                skipped += 1;
                continue;
            }
        };
        let name = entry.file_name().to_string_lossy().into_owned();
        if name.to_ascii_lowercase().starts_with(".semar-") {
            continue;
        }
        let meta = match entry.metadata() {
            Ok(meta) => meta,
            Err(_) => {
                skipped += 1;
                continue;
            }
        };
        // entry.metadata() tidak mengikuti symlink pada komponen
        // terakhir di Rust std (setara symlink_metadata).
        if meta.file_type().is_symlink() {
            skipped += 1;
            continue;
        }
        out.push(FileMeta {
            rel: name,
            is_dir: meta.is_dir(),
            len: meta.len(),
            modified_unix: meta
                .modified()
                .ok()
                .and_then(|t| t.duration_since(std::time::UNIX_EPOCH).ok())
                .map(|d| d.as_secs()),
        });
        if out.len() >= LIST_DIR_MAX {
            break;
        }
    }
    out.sort_by_key(|a| a.rel.to_ascii_lowercase());
    Ok((out, skipped))
}

/// Cari berkas berdasarkan nama (substring, tidak peka kapital) di
/// folder terdaftar: rekursif terbatas, metadata saja, tanpa symlink,
/// tanpa membaca isi.
pub fn search_files_meta(
    dir: &AllowDir,
    query: &str,
) -> Result<(Vec<FileMeta>, usize, bool), String> {
    dir.check_pin()?;
    search_files_root(&dir.pinned_root(), query)
}

pub fn search_files_root(root: &Path, query: &str) -> Result<(Vec<FileMeta>, usize, bool), String> {
    let needle = query.trim().to_ascii_lowercase();
    let mut out: Vec<FileMeta> = Vec::new();
    let mut skipped = 0usize;
    let mut scanned = 0usize;
    let mut truncated = false;
    // Tumpukan (path, rel, kedalaman); urutan deterministik.
    let mut stack: Vec<(PathBuf, String, usize)> = vec![(root.to_path_buf(), String::new(), 0)];
    while let Some((path, rel, depth)) = stack.pop() {
        let entries = match std::fs::read_dir(&path) {
            Ok(entries) => entries,
            Err(_) => {
                skipped += 1;
                continue;
            }
        };
        let mut children: Vec<(PathBuf, String, std::fs::Metadata)> = Vec::new();
        for entry in entries {
            scanned += 1;
            if scanned > SEARCH_MAX_SCANNED {
                truncated = true;
                break;
            }
            let entry = match entry {
                Ok(entry) => entry,
                Err(_) => {
                    skipped += 1;
                    continue;
                }
            };
            let name = entry.file_name().to_string_lossy().into_owned();
            if name.to_ascii_lowercase().starts_with(".semar-") {
                continue;
            }
            let meta = match entry.metadata() {
                Ok(meta) => meta,
                Err(_) => {
                    skipped += 1;
                    continue;
                }
            };
            if meta.file_type().is_symlink() {
                skipped += 1;
                continue;
            }
            let child_rel = if rel.is_empty() {
                name
            } else {
                format!("{rel}/{name}")
            };
            children.push((entry.path(), child_rel, meta));
        }
        children.sort_by_key(|a| a.1.to_ascii_lowercase());
        for (child_path, child_rel, meta) in children.into_iter().rev() {
            let name_lower = child_rel
                .rsplit('/')
                .next()
                .unwrap_or(&child_rel)
                .to_ascii_lowercase();
            if !meta.is_dir() && name_lower.contains(&needle) {
                out.push(FileMeta {
                    rel: child_rel.clone(),
                    is_dir: false,
                    len: meta.len(),
                    modified_unix: meta
                        .modified()
                        .ok()
                        .and_then(|t| t.duration_since(std::time::UNIX_EPOCH).ok())
                        .map(|d| d.as_secs()),
                });
                if out.len() >= SEARCH_MAX_RESULTS {
                    truncated = true;
                }
            }
            if meta.is_dir() && depth < SEARCH_MAX_DEPTH {
                stack.push((child_path, child_rel, depth + 1));
            }
        }
        if out.len() >= SEARCH_MAX_RESULTS {
            break;
        }
    }
    out.sort_by_key(|a| a.rel.to_ascii_lowercase());
    Ok((out, skipped, truncated))
}

pub fn format_size(len: u64) -> String {
    if len < 1024 {
        format!("{len} byte")
    } else if len < 1024 * 1024 {
        format!("{:.1} KB", len as f64 / 1024.0)
    } else if len < 1024 * 1024 * 1024 {
        format!("{:.1} MB", len as f64 / (1024.0 * 1024.0))
    } else {
        format!("{:.1} GB", len as f64 / (1024.0 * 1024.0 * 1024.0))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn jam_tanggal_indonesia() {
        // 25 Des 2026 04.13 UTC = 11.13 WIB hari Jumat.
        let unix = 1_798_171_980; // dihitung dari 2026-12-25T04:13:00Z
        let text = format_clock_date(unix, 420);
        assert!(text.contains("25 Desember 2026"), "{text}");
        assert!(text.contains("11.13 WIB"), "{text}");
        assert!(text.contains("Jumat"), "{text}");
    }

    #[test]
    fn durasi_dan_jam_dinding() {
        assert_eq!(parse_duration("5 menit"), Some(300));
        assert_eq!(parse_duration("1 jam 30 menit"), Some(5400));
        assert_eq!(parse_duration("0 menit"), None);
        assert_eq!(parse_duration("5"), None);
        assert_eq!(parse_clock("07.00"), Some((7, 0)));
        assert_eq!(parse_clock("7 pagi"), Some((7, 0)));
        assert_eq!(parse_clock("7 malam"), Some((19, 0)));
        assert_eq!(parse_clock("25.00"), None);
        assert_eq!(parse_percent("50 persen"), Some(50));
        assert_eq!(parse_percent("101"), None);
    }

    #[test]
    fn majemuk_tidak_membelah_argumen_teks() {
        assert_eq!(split_compound("ketik halo dan volume naik"), None);
        assert_eq!(split_compound("catat susu dan telur"), None);
        let parts = split_compound("status lalu volume naik dan daftar file").unwrap();
        assert_eq!(parts.len(), 3);
        let quoted = split_compound("aktifkan tombol \"simpan dan tutup\" lalu status").unwrap();
        assert_eq!(quoted.len(), 2);
        assert!(quoted[0].contains("simpan dan tutup"));
    }

    #[test]
    fn katalog_memuat_semua_jenis_harian() {
        for kind in [
            "switch_tab",
            "close_tab",
            "copy_tab_title",
            "copy_tab_url",
            "activate_window",
            "close_active_window",
            "list_dir",
            "search_files",
            "rename_file",
            "volume_set",
            "brightness_set",
            "do_not_disturb",
            "media",
            "reminder_create",
            "briefing",
            "clock_date",
            "battery",
            "lock_screen",
            "dark_mode",
            "radio_wifi",
            "radio_bluetooth",
            "radio_hotspot",
            "radio_airplane",
            "note_append",
            "screenshot_window",
            "screenshot_area",
            "state_diff",
            "catalog_list",
            "dry_run",
            "alias_create",
        ] {
            assert!(
                CATALOG.iter().any(|e| e.kind == kind),
                "katalog kehilangan {kind}"
            );
        }
        assert!(render_catalog().contains("Playbook ditunda"));
    }
}
