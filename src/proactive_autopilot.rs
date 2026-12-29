//! SEMAR v0.9.8 — Proactive Autopilot Engine (Win32 `ReadDirectoryChangesW` + Clipboard Monitor).
//!
//! Mengubah SEMAR dari asisten reaktif menjadi agen proaktif berdaya rendah (0% polling CPU):
//! - Memantau folder (mis. `Downloads`, `Screenshots`) memakai Win32 `ReadDirectoryChangesW` asli.
//! - Mendukung shutdown lintas-thread aman (`Send + Sync` dengan `Arc<PengawasFolderWin32>`).
//! - Memantau perubahan clipboard memakai `GetClipboardSequenceNumber` tanpa hook berat dan
//!   tahan terhadap lock sementara aplikasi lain (retry otomatis tanpa kehilangan event).
//! - Filter privasi otomatis: menyaring token API, JWT, Bearer/Basic auth, URL berkredensial,
//!   dan private key agar tidak pernah bocor ke log, HUD, atau notifikasi Termux.
//! - Mesin aturan deterministik dengan debounce/cooldown anti-flood, langsung terhubung ke
//!   `workflow_compiler` (0 token) atau `termux_bridge`.
//!
//! Pure Rust 2021, nol dependensi crate eksternal, nol `.unwrap()` di kode produksi.

use std::collections::BTreeMap;
use std::fmt;
use std::path::Path;
use std::time::{Duration, Instant};

/// Batas maksimum entri debounce di memori agar tidak tumbuh tanpa batas.
pub const MAX_DEBOUNCE_ENTRI: usize = 1024;

/// Batas panjang cuplikan clipboard yang diteruskan ke mesin aturan.
pub const MAX_CUPLIKAN_CLIPBOARD: usize = 512;

/// Kategori isi clipboard hasil klasifikasi lokal yang sadar privasi.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum KategoriClipboard {
    UrlHttp,
    StackTraceError,
    PathFileLokal,
    PotonganJson,
    TeksBiasa,
    /// Kredensial/token/kunci rahasia terdeteksi -> diblokir total agar tidak bocor.
    SensitifDiabaikan,
}

/// Event proaktif yang ditangkap dari sistem operasi.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum EventProaktif {
    FileBaru {
        folder: String,
        nama_file: String,
        ekstensi: String,
    },
    FileDiubah {
        folder: String,
        nama_file: String,
        ekstensi: String,
    },
    FileDihapus {
        folder: String,
        nama_file: String,
    },
    /// Buffer kernel `ReadDirectoryChangesW` meluap (`bytes_returned == 0`); pemanggil perlu rescan folder.
    BufferMeluap {
        folder: String,
    },
    ClipboardBerubah {
        nomor_urutan: u32,
        cuplikan_aman: String,
        kategori: KategoriClipboard,
    },
}

/// Kondisi pemicu untuk satu aturan autopilot.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum KondisiPemicu {
    /// Cocok jika ada file baru dengan salah satu ekstensi (lowercase tanpa titik, mis. `"pdf"`).
    EkstensiFileBaru(Vec<String>),
    /// Cocok jika ada file baru atau diubah yang namanya mengandung substring tertentu (case-insensitive).
    PolaNamaFile(String),
    /// Cocok jika clipboard berubah menjadi kategori tertentu (selain `SensitifDiabaikan`).
    KategoriClipboardCocok(KategoriClipboard),
}

/// Definisi satu aturan proaktif deterministik.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AturanProaktif {
    pub id: String,
    pub aktif: bool,
    pub pemicu: KondisiPemicu,
    pub cooldown_detik: u64,
    pub target_workflow_id: String,
    pub kirim_notif_termux: bool,
}

/// Aksi yang dihasilkan oleh `MesinAutopilot` untuk dieksekusi oleh `workflow_compiler` / `termux_bridge`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AksiTerpicu {
    pub aturan_id: String,
    pub target_workflow_id: String,
    pub kirim_notif_termux: bool,
    pub variabel_konteks: BTreeMap<String, String>,
    pub ringkasan: String,
}

/// Kesalahan modul autopilot.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ErrorAutopilot {
    PathTidakValid(String),
    Dihentikan,
    Win32Gagal { fungsi: &'static str, kode: u32 },
    TidakDidukungDiOsIni(&'static str),
}

impl fmt::Display for ErrorAutopilot {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::PathTidakValid(p) => write!(f, "Path folder tidak valid: {p}"),
            Self::Dihentikan => write!(f, "Pengawas folder dihentikan secara bersih"),
            Self::Win32Gagal { fungsi, kode } => {
                write!(f, "Pemanggilan Win32 {fungsi} gagal (error code {kode})")
            }
            Self::TidakDidukungDiOsIni(fitur) => {
                write!(f, "Fitur '{fitur}' hanya tersedia di Windows native")
            }
        }
    }
}

impl std::error::Error for ErrorAutopilot {}

/// Mengekstrak ekstensi file dalam huruf kecil tanpa titik.
pub fn ekstrak_ekstensi_kecil(nama_file: &str) -> String {
    Path::new(nama_file)
        .extension()
        .and_then(|e| e.to_str())
        .map(|s| s.to_ascii_lowercase())
        .unwrap_or_default()
}

/// Mendeteksi URL yang menyematkan kredensial `scheme://user:pass@host`.
fn mengandung_url_berkredensial(teks: &str) -> bool {
    let Some(idx_scheme) = teks.find("://") else {
        return false;
    };
    let setelah = &teks[idx_scheme + 3..];
    let otoritas = setelah.split(['/', '?', '#']).next().unwrap_or("");
    if let Some((userinfo, _host)) = otoritas.split_once('@') {
        return userinfo.contains(':');
    }
    false
}

/// Mendeteksi apakah teks clipboard mengandung rahasia/kredensial sensitif.
fn mengandung_rahasia_sensitif(teks: &str) -> bool {
    let trimmed = teks.trim();
    if trimmed.is_empty() {
        return false;
    }

    // Pola prefix token populer (kunci API, token akses, JWT, kunci privat)
    const PREFIX_RAHASIA: &[&str] = &[
        "sk-",
        "sk_live_",
        "sk_test_",
        "ghp_",
        "gho_",
        "ghs_",
        "github_pat_",
        "AIza",
        "AKIA",
        "ASIA",
        "xoxb-",
        "xoxp-",
        "eyJ",
        "-----BEGIN PRIVATE KEY",
        "-----BEGIN RSA PRIVATE KEY",
        "-----BEGIN OPENSSH PRIVATE KEY",
        "-----BEGIN EC PRIVATE KEY",
    ];

    for p in PREFIX_RAHASIA {
        if trimmed.contains(p) {
            return true;
        }
    }

    if mengandung_url_berkredensial(trimmed) {
        return true;
    }

    let lower = trimmed.to_ascii_lowercase();
    const KUNCI_SENSITIF: &[&str] = &[
        "password=",
        "passwd=",
        "api_key=",
        "apikey=",
        "access_token=",
        "secret=",
        "token=",
        "authorization: bearer ",
        "authorization: basic ",
        "bearer ",
    ];

    for kunci in KUNCI_SENSITIF {
        if lower.contains(kunci) && trimmed.len() >= 12 {
            return true;
        }
    }

    false
}

/// Mengklasifikasikan teks clipboard secara lokal dan menyensor otomatis jika sensitif.
/// Mengembalikan `(KategoriClipboard, cuplikan_aman)`.
pub fn klasifikasi_clipboard(teks: &str) -> (KategoriClipboard, String) {
    let trimmed = teks.trim();
    if trimmed.is_empty() || mengandung_rahasia_sensitif(trimmed) {
        return (KategoriClipboard::SensitifDiabaikan, String::new());
    }

    let cuplikan: String = trimmed.chars().take(MAX_CUPLIKAN_CLIPBOARD).collect();

    if trimmed.starts_with("https://") || trimmed.starts_with("http://") {
        return (KategoriClipboard::UrlHttp, cuplikan);
    }

    if (trimmed.starts_with('{') && trimmed.ends_with('}'))
        || (trimmed.starts_with('[') && trimmed.ends_with(']'))
    {
        return (KategoriClipboard::PotonganJson, cuplikan);
    }

    let lower = trimmed.to_ascii_lowercase();
    if lower.contains("traceback (most recent call last)")
        || (lower.contains("thread '") && lower.contains("panicked at"))
        || lower.contains("error[e0")
        || lower.contains("exception in thread")
    {
        return (KategoriClipboard::StackTraceError, cuplikan);
    }

    let cek_win_path = trimmed.len() >= 3
        && trimmed.as_bytes()[0].is_ascii_alphabetic()
        && trimmed.as_bytes()[1] == b':'
        && (trimmed.as_bytes()[2] == b'\\' || trimmed.as_bytes()[2] == b'/');
    if cek_win_path || trimmed.starts_with('/') {
        return (KategoriClipboard::PathFileLokal, cuplikan);
    }

    (KategoriClipboard::TeksBiasa, cuplikan)
}

/// Mesin aturan proaktif deterministik dengan debounce/cooldown anti-flood.
#[derive(Debug, Default)]
pub struct MesinAutopilot {
    aturan: Vec<AturanProaktif>,
    riwayat_debounce: BTreeMap<String, Instant>,
}

impl MesinAutopilot {
    pub fn baru() -> Self {
        Self::default()
    }

    /// Menambahkan atau mengganti aturan berdasarkan `id`.
    pub fn tambah_aturan(&mut self, aturan_baru: AturanProaktif) {
        self.aturan.retain(|a| a.id != aturan_baru.id);
        self.aturan.push(aturan_baru);
    }

    /// Memproses satu event OS dan menghasilkan daftar aksi terpicu yang lolos debounce.
    pub fn proses_event(&mut self, event: &EventProaktif, sekarang: Instant) -> Vec<AksiTerpicu> {
        let mut hasil = Vec::new();

        for aturan in &self.aturan {
            if !aturan.aktif {
                continue;
            }

            let cocok = match (&aturan.pemicu, event) {
                (
                    KondisiPemicu::EkstensiFileBaru(daftar_ext),
                    EventProaktif::FileBaru {
                        folder,
                        nama_file,
                        ekstensi,
                    },
                ) => {
                    if daftar_ext.iter().any(|e| e.eq_ignore_ascii_case(ekstensi)) {
                        let mut vars = BTreeMap::new();
                        vars.insert("folder".to_string(), folder.clone());
                        vars.insert("nama_file".to_string(), nama_file.clone());
                        vars.insert("ekstensi".to_string(), ekstensi.clone());
                        Some((
                            format!("{}::{}", aturan.id, nama_file),
                            vars,
                            format!("File baru terdeteksi: {nama_file} di {folder}"),
                        ))
                    } else {
                        None
                    }
                }
                (
                    KondisiPemicu::PolaNamaFile(pola),
                    EventProaktif::FileBaru {
                        folder, nama_file, ..
                    }
                    | EventProaktif::FileDiubah {
                        folder, nama_file, ..
                    },
                ) => {
                    if !pola.is_empty()
                        && nama_file
                            .to_ascii_lowercase()
                            .contains(&pola.to_ascii_lowercase())
                    {
                        let mut vars = BTreeMap::new();
                        vars.insert("folder".to_string(), folder.clone());
                        vars.insert("nama_file".to_string(), nama_file.clone());
                        Some((
                            format!("{}::{}", aturan.id, nama_file),
                            vars,
                            format!("Pola '{pola}' cocok pada file {nama_file}"),
                        ))
                    } else {
                        None
                    }
                }
                (
                    KondisiPemicu::KategoriClipboardCocok(target_kat),
                    EventProaktif::ClipboardBerubah {
                        nomor_urutan,
                        cuplikan_aman,
                        kategori,
                    },
                ) => {
                    if *kategori != KategoriClipboard::SensitifDiabaikan && kategori == target_kat {
                        let mut vars = BTreeMap::new();
                        vars.insert("clipboard_seq".to_string(), nomor_urutan.to_string());
                        vars.insert("clipboard_teks".to_string(), cuplikan_aman.clone());
                        Some((
                            format!("{}::clip::{:?}", aturan.id, kategori),
                            vars,
                            format!("Clipboard {:?} terdeteksi (#{nomor_urutan})", kategori),
                        ))
                    } else {
                        None
                    }
                }
                _ => None,
            };

            if let Some((kunci_debounce, variabel_konteks, ringkasan)) = cocok {
                let cooldown = Duration::from_secs(aturan.cooldown_detik);
                if let Some(&terakhir) = self.riwayat_debounce.get(&kunci_debounce) {
                    if sekarang.saturating_duration_since(terakhir) < cooldown {
                        continue;
                    }
                }

                if self.riwayat_debounce.len() >= MAX_DEBOUNCE_ENTRI {
                    if let Some(kunci_lama) = self
                        .riwayat_debounce
                        .iter()
                        .min_by_key(|(_, &t)| t)
                        .map(|(k, _)| k.clone())
                    {
                        self.riwayat_debounce.remove(&kunci_lama);
                    }
                }

                self.riwayat_debounce.insert(kunci_debounce, sekarang);
                hasil.push(AksiTerpicu {
                    aturan_id: aturan.id.clone(),
                    target_workflow_id: aturan.target_workflow_id.clone(),
                    kirim_notif_termux: aturan.kirim_notif_termux,
                    variabel_konteks,
                    ringkasan,
                });
            }
        }

        hasil
    }
}

/// Mengurai buffer mentah struktur Win32 `FILE_NOTIFY_INFORMATION` (UTF-16LE) secara aman
/// dengan pemeriksaan batas ketat terhadap offset dan panjang nama file (bebas out-of-bounds).
///
/// Layout Win32 `FILE_NOTIFY_INFORMATION`:
/// - `0..4`: `NextEntryOffset` (`u32`, little-endian)
/// - `4..8`: `Action` (`u32`: 1=Added, 2=Removed, 3=Modified, 4=RenamedOld, 5=RenamedNew)
/// - `8..12`: `FileNameLength` (`u32`, dalam byte, wajib genap / kelipatan 2)
/// - `12..12+FileNameLength`: `FileName` (`[u16]` UTF-16LE tanpa null-terminator)
pub fn parse_file_notify_buffer(buffer: &[u8], folder: &str) -> Vec<EventProaktif> {
    const HEADER_SIZE: usize = 12;
    const FILE_ACTION_ADDED: u32 = 1;
    const FILE_ACTION_REMOVED: u32 = 2;
    const FILE_ACTION_MODIFIED: u32 = 3;
    const FILE_ACTION_RENAMED_NEW_NAME: u32 = 5;

    let mut hasil = Vec::new();
    let mut offset: usize = 0;

    while offset.saturating_add(HEADER_SIZE) <= buffer.len() {
        let slice = &buffer[offset..];
        let next_offset = u32::from_le_bytes([slice[0], slice[1], slice[2], slice[3]]) as usize;
        let action = u32::from_le_bytes([slice[4], slice[5], slice[6], slice[7]]);
        let name_len_bytes =
            u32::from_le_bytes([slice[8], slice[9], slice[10], slice[11]]) as usize;

        if name_len_bytes % 2 != 0 || HEADER_SIZE.saturating_add(name_len_bytes) > slice.len() {
            // Buffer korup atau terpotong -> berhenti aman
            break;
        }

        let name_bytes = &slice[HEADER_SIZE..HEADER_SIZE + name_len_bytes];
        let mut utf16 = Vec::with_capacity(name_len_bytes / 2);
        for chunk in name_bytes.chunks_exact(2) {
            utf16.push(u16::from_le_bytes([chunk[0], chunk[1]]));
        }
        let nama_file = String::from_utf16_lossy(&utf16);

        if !nama_file.is_empty() {
            match action {
                FILE_ACTION_ADDED | FILE_ACTION_RENAMED_NEW_NAME => {
                    let ekstensi = ekstrak_ekstensi_kecil(&nama_file);
                    hasil.push(EventProaktif::FileBaru {
                        folder: folder.to_string(),
                        nama_file,
                        ekstensi,
                    });
                }
                FILE_ACTION_MODIFIED => {
                    let ekstensi = ekstrak_ekstensi_kecil(&nama_file);
                    hasil.push(EventProaktif::FileDiubah {
                        folder: folder.to_string(),
                        nama_file,
                        ekstensi,
                    });
                }
                FILE_ACTION_REMOVED => {
                    hasil.push(EventProaktif::FileDihapus {
                        folder: folder.to_string(),
                        nama_file,
                    });
                }
                _ => {}
            }
        }

        if next_offset == 0 || next_offset < HEADER_SIZE {
            break;
        }
        offset = match offset.checked_add(next_offset) {
            Some(baru) => baru,
            None => break,
        };
    }

    hasil
}

// ============================================================================
// Implementasi Native Windows (Win32 ReadDirectoryChangesW + Clipboard)
// ============================================================================

#[cfg(windows)]
mod win32_watcher {
    use super::*;
    use std::ffi::c_void;
    use std::os::windows::ffi::OsStrExt;
    use std::ptr;
    use std::sync::atomic::{AtomicBool, Ordering};

    type Handle = *mut c_void;
    type Bool = i32;
    type Dword = u32;

    const INVALID_HANDLE_VALUE: Handle = -1isize as Handle;
    const FILE_LIST_DIRECTORY: Dword = 0x0001;
    const FILE_SHARE_ALL: Dword = 0x0001 | 0x0002 | 0x0004;
    const OPEN_EXISTING: Dword = 3;
    const FILE_FLAG_BACKUP_SEMANTICS: Dword = 0x0200_0000;
    const FILE_NOTIFY_CHANGE_FILE_NAME: Dword = 0x0001;
    const FILE_NOTIFY_CHANGE_SIZE: Dword = 0x0008;
    const FILE_NOTIFY_CHANGE_LAST_WRITE: Dword = 0x0010;
    const ERROR_OPERATION_ABORTED: Dword = 995;
    const CF_UNICODETEXT: u32 = 13;

    #[link(name = "kernel32")]
    #[allow(clashing_extern_declarations)]
    extern "system" {
        fn CreateFileW(
            lp_file_name: *const u16,
            dw_desired_access: Dword,
            dw_share_mode: Dword,
            lp_security_attributes: *mut c_void,
            dw_creation_disposition: Dword,
            dw_flags_and_attributes: Dword,
            h_template_file: Handle,
        ) -> Handle;

        fn ReadDirectoryChangesW(
            h_directory: Handle,
            lp_buffer: *mut c_void,
            n_buffer_length: Dword,
            b_watch_subtree: Bool,
            dw_notify_filter: Dword,
            lp_bytes_returned: *mut Dword,
            lp_overlapped: *mut c_void,
            lp_completion_routine: *mut c_void,
        ) -> Bool;

        fn CancelIoEx(h_file: Handle, lp_overlapped: *mut c_void) -> Bool;
        fn CloseHandle(h_object: Handle) -> Bool;
        fn GetLastError() -> Dword;
        fn GlobalLock(h_mem: Handle) -> *const u16;
        fn GlobalUnlock(h_mem: Handle) -> Bool;
        fn GlobalSize(h_mem: Handle) -> usize;
    }

    #[link(name = "user32")]
    #[allow(clashing_extern_declarations)]
    extern "system" {
        fn GetClipboardSequenceNumber() -> Dword;
        fn OpenClipboard(h_wnd_new_owner: Handle) -> Bool;
        fn CloseClipboard() -> Bool;
        fn GetClipboardData(u_format: u32) -> Handle;
    }

    /// Pengawas direktori Windows native dengan RAII `Drop` serta aman lintas-thread (`Send + Sync`)
    /// sehingga `Arc<PengawasFolderWin32>::batalkan()` dapat menghentikan thread watcher dengan bersih.
    pub struct PengawasFolderWin32 {
        // Handle sebagai `usize` (0 = kosong): `Send + Sync` alami.
        handle: usize,
        folder_path: String,
        pantau_subdirektori: bool,
        dihentikan: AtomicBool,
    }

    impl PengawasFolderWin32 {
        pub fn buka(folder: &Path, pantau_subdirektori: bool) -> Result<Self, ErrorAutopilot> {
            let folder_str = folder
                .to_str()
                .ok_or_else(|| ErrorAutopilot::PathTidakValid(folder.display().to_string()))?
                .to_string();

            let mut wide: Vec<u16> = folder.as_os_str().encode_wide().collect();
            wide.push(0);

            // SAFETY: FFI Windows; handle/buffer milik pemanggil, hasil diperiksa sebelum dipakai dan dilepas berpasangan.
            #[allow(unsafe_code)]
            let handle = unsafe {
                CreateFileW(
                    wide.as_ptr(),
                    FILE_LIST_DIRECTORY,
                    FILE_SHARE_ALL,
                    ptr::null_mut(),
                    OPEN_EXISTING,
                    FILE_FLAG_BACKUP_SEMANTICS,
                    ptr::null_mut(),
                )
            };

            if handle.is_null() || handle == INVALID_HANDLE_VALUE {
                // SAFETY: FFI Windows; handle/buffer milik pemanggil, hasil diperiksa sebelum dipakai dan dilepas berpasangan.
                #[allow(unsafe_code)]
                let kode = unsafe { GetLastError() };
                return Err(ErrorAutopilot::Win32Gagal {
                    fungsi: "CreateFileW",
                    kode,
                });
            }

            Ok(Self {
                handle: handle as usize,
                folder_path: folder_str,
                pantau_subdirektori,
                dihentikan: AtomicBool::new(false),
            })
        }

        /// Memblokir efisien di kernel Windows sampai ada perubahan file (0% CPU idle).
        pub fn tunggu_perubahan(&self) -> Result<Vec<EventProaktif>, ErrorAutopilot> {
            if self.dihentikan.load(Ordering::Acquire) {
                return Err(ErrorAutopilot::Dihentikan);
            }

            // Buffer 16 KB ter-align 4-byte (u32) sesuai syarat ReadDirectoryChangesW
            let mut buf_u32 = vec![0u32; 4096];
            let mut bytes_returned: Dword = 0;

            // SAFETY: FFI Windows; handle/buffer milik pemanggil, hasil diperiksa sebelum dipakai dan dilepas berpasangan.
            #[allow(unsafe_code)]
            let ok = unsafe {
                ReadDirectoryChangesW(
                    self.handle as Handle,
                    buf_u32.as_mut_ptr().cast::<c_void>(),
                    (buf_u32.len() * 4) as Dword,
                    i32::from(self.pantau_subdirektori),
                    FILE_NOTIFY_CHANGE_FILE_NAME
                        | FILE_NOTIFY_CHANGE_LAST_WRITE
                        | FILE_NOTIFY_CHANGE_SIZE,
                    &mut bytes_returned,
                    ptr::null_mut(),
                    ptr::null_mut(),
                )
            };

            if ok == 0 {
                // SAFETY: FFI Windows; handle/buffer milik pemanggil, hasil diperiksa sebelum dipakai dan dilepas berpasangan.
                #[allow(unsafe_code)]
                let kode = unsafe { GetLastError() };
                if kode == ERROR_OPERATION_ABORTED || self.dihentikan.load(Ordering::Acquire) {
                    return Err(ErrorAutopilot::Dihentikan);
                }
                return Err(ErrorAutopilot::Win32Gagal {
                    fungsi: "ReadDirectoryChangesW",
                    kode,
                });
            }

            // Sesuai dokumentasi Win32: ok != 0 dengan bytes_returned == 0 berarti buffer meluap
            if bytes_returned == 0 {
                return Ok(vec![EventProaktif::BufferMeluap {
                    folder: self.folder_path.clone(),
                }]);
            }

            let n = (bytes_returned as usize).min(buf_u32.len() * 4);
            // SAFETY: FFI Windows; handle/buffer milik pemanggil, hasil diperiksa sebelum dipakai dan dilepas berpasangan.
            #[allow(unsafe_code)]
            let bytes = unsafe { std::slice::from_raw_parts(buf_u32.as_ptr().cast::<u8>(), n) };
            Ok(parse_file_notify_buffer(bytes, &self.folder_path))
        }

        /// Membatalkan I/O yang sedang menunggu agar thread watcher berhenti bersih.
        pub fn batalkan(&self) {
            self.dihentikan.store(true, Ordering::Release);
            // SAFETY: FFI Windows; handle/buffer milik pemanggil, hasil diperiksa sebelum dipakai dan dilepas berpasangan.
            #[allow(unsafe_code)]
            unsafe {
                let _ = CancelIoEx(self.handle as Handle, ptr::null_mut());
            }
        }
    }

    impl Drop for PengawasFolderWin32 {
        fn drop(&mut self) {
            self.dihentikan.store(true, Ordering::Release);
            if self.handle != 0 && self.handle != INVALID_HANDLE_VALUE as usize {
                // SAFETY: FFI Windows; handle/buffer milik pemanggil, hasil diperiksa sebelum dipakai dan dilepas berpasangan.
                #[allow(unsafe_code)]
                unsafe {
                    let _ = CancelIoEx(self.handle as Handle, ptr::null_mut());
                    let _ = CloseHandle(self.handle as Handle);
                }
            }
        }
    }

    /// Guard RAII untuk memastikan `CloseClipboard` selalu terpanggil.
    struct GuardClipboard;
    impl Drop for GuardClipboard {
        fn drop(&mut self) {
            // SAFETY: FFI Windows; handle/buffer milik pemanggil, hasil diperiksa sebelum dipakai dan dilepas berpasangan.
            #[allow(unsafe_code)]
            unsafe {
                let _ = CloseClipboard();
            }
        }
    }

    enum HasilBacaClipboard {
        Teks(String),
        BukanTeks,
        SedangTerkunci,
    }

    /// Pengawas clipboard hemat daya memakai `GetClipboardSequenceNumber`.
    /// Tahan terhadap lock sementara aplikasi lain: tidak memajukan `urutan_terakhir` bila
    /// `OpenClipboard` gagal sementara sehingga event tidak hilang.
    pub struct PengawasClipboardWin32 {
        urutan_terakhir: u32,
    }

    impl Default for PengawasClipboardWin32 {
        fn default() -> Self {
            Self::baru()
        }
    }

    impl PengawasClipboardWin32 {
        pub fn baru() -> Self {
            // SAFETY: FFI Windows; handle/buffer milik pemanggil, hasil diperiksa sebelum dipakai dan dilepas berpasangan.
            #[allow(unsafe_code)]
            let awal = unsafe { GetClipboardSequenceNumber() };
            Self {
                urutan_terakhir: awal,
            }
        }

        /// Mengecek perubahan clipboard; mengembalikan `Some(EventProaktif)` hanya saat berubah.
        pub fn cek_perubahan(&mut self) -> Option<EventProaktif> {
            // SAFETY: FFI Windows; handle/buffer milik pemanggil, hasil diperiksa sebelum dipakai dan dilepas berpasangan.
            #[allow(unsafe_code)]
            let sekarang = unsafe { GetClipboardSequenceNumber() };
            if sekarang == 0 || sekarang == self.urutan_terakhir {
                return None;
            }

            match baca_teks_clipboard_aman() {
                HasilBacaClipboard::SedangTerkunci => {
                    // Jangan majukan urutan_terakhir; coba lagi pada tick berikutnya
                    None
                }
                HasilBacaClipboard::BukanTeks => {
                    self.urutan_terakhir = sekarang;
                    None
                }
                HasilBacaClipboard::Teks(teks) => {
                    self.urutan_terakhir = sekarang;
                    let (kategori, cuplikan_aman) = klasifikasi_clipboard(&teks);
                    Some(EventProaktif::ClipboardBerubah {
                        nomor_urutan: sekarang,
                        cuplikan_aman,
                        kategori,
                    })
                }
            }
        }
    }

    fn baca_teks_clipboard_aman() -> HasilBacaClipboard {
        // SAFETY: FFI Windows; handle/buffer milik pemanggil, hasil diperiksa sebelum dipakai dan dilepas berpasangan.
        #[allow(unsafe_code)]
        let dibuka = unsafe { OpenClipboard(ptr::null_mut()) };
        if dibuka == 0 {
            return HasilBacaClipboard::SedangTerkunci;
        }
        let _guard = GuardClipboard;

        // SAFETY: FFI Windows; handle/buffer milik pemanggil, hasil diperiksa sebelum dipakai dan dilepas berpasangan.
        #[allow(unsafe_code)]
        let handle = unsafe { GetClipboardData(CF_UNICODETEXT) };
        if handle.is_null() {
            return HasilBacaClipboard::BukanTeks;
        }

        // SAFETY: FFI Windows; handle/buffer milik pemanggil, hasil diperiksa sebelum dipakai dan dilepas berpasangan.
        #[allow(unsafe_code)]
        let ptr_u16 = unsafe { GlobalLock(handle) };
        if ptr_u16.is_null() {
            return HasilBacaClipboard::SedangTerkunci;
        }

        // Batasi pembacaan dengan GlobalSize sekaligus batas aman 4096 UTF-16 code units
        // SAFETY: FFI Windows; handle/buffer milik pemanggil, hasil diperiksa sebelum dipakai dan dilepas berpasangan.
        #[allow(unsafe_code)]
        let ukuran_byte = unsafe { GlobalSize(handle) };
        let batas_unit = if ukuran_byte == 0 {
            4096usize
        } else {
            (ukuran_byte / 2).min(4096usize)
        };
        let mut units = Vec::with_capacity(batas_unit.min(256));
        for i in 0..batas_unit {
            // SAFETY: FFI Windows; handle/buffer milik pemanggil, hasil diperiksa sebelum dipakai dan dilepas berpasangan.
            #[allow(unsafe_code)]
            let val = unsafe { *ptr_u16.add(i) };
            if val == 0 {
                break;
            }
            units.push(val);
        }

        // SAFETY: FFI Windows; handle/buffer milik pemanggil, hasil diperiksa sebelum dipakai dan dilepas berpasangan.
        #[allow(unsafe_code)]
        unsafe {
            let _ = GlobalUnlock(handle);
        }

        HasilBacaClipboard::Teks(String::from_utf16_lossy(&units))
    }
}

#[cfg(not(windows))]
mod win32_watcher {
    use super::*;

    /// Stub lintas-platform saat kompilasi/uji di Linux atau macOS.
    pub struct PengawasFolderWin32;

    impl PengawasFolderWin32 {
        pub fn buka(_folder: &Path, _pantau_subdirektori: bool) -> Result<Self, ErrorAutopilot> {
            Err(ErrorAutopilot::TidakDidukungDiOsIni(
                "ReadDirectoryChangesW",
            ))
        }

        pub fn tunggu_perubahan(&self) -> Result<Vec<EventProaktif>, ErrorAutopilot> {
            Err(ErrorAutopilot::TidakDidukungDiOsIni(
                "ReadDirectoryChangesW",
            ))
        }

        pub fn batalkan(&self) {}
    }

    /// Stub lintas-platform pengawas clipboard.
    #[derive(Default)]
    pub struct PengawasClipboardWin32;

    impl PengawasClipboardWin32 {
        pub fn baru() -> Self {
            Self
        }

        pub fn cek_perubahan(&mut self) -> Option<EventProaktif> {
            None
        }
    }
}

pub use win32_watcher::{PengawasClipboardWin32, PengawasFolderWin32};

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn uji_klasifikasi_clipboard_sadar_privasi_ketat() {
        for rahasia in [
            "sk-proj-abc1234567890rahasia",
            "eyJhbGciOiJIUzI1NiIsInR5cCI6IkpXVCJ9.abc",
            "Authorization: Bearer super_secret_token_123",
            "postgres://admin:rahasia123@db.internal:5432/prod",
            "https://api.example.com/v1?access_token=abcdef123456",
        ] {
            let (kat, cup) = klasifikasi_clipboard(rahasia);
            assert_eq!(kat, KategoriClipboard::SensitifDiabaikan);
            assert!(cup.is_empty());
        }

        // URL publik tanpa kredensial tetap lolos
        let (kat_url, cup_url) = klasifikasi_clipboard("https://github.com/jacksonsaifudin/semar");
        assert_eq!(kat_url, KategoriClipboard::UrlHttp);
        assert!(cup_url.contains("semar"));

        // Stack trace Rust terdeteksi
        let (kat_err, _) = klasifikasi_clipboard(
            "thread 'main' panicked at src/main.rs:42:5:\nindex out of bounds",
        );
        assert_eq!(kat_err, KategoriClipboard::StackTraceError);
    }

    #[test]
    fn uji_debounce_dan_aturan_autopilot() {
        let mut mesin = MesinAutopilot::baru();
        mesin.tambah_aturan(AturanProaktif {
            id: "rapikan_pdf".to_string(),
            aktif: true,
            pemicu: KondisiPemicu::EkstensiFileBaru(vec!["pdf".to_string(), "zip".to_string()]),
            cooldown_detik: 10,
            target_workflow_id: "wf_arsip_downloads".to_string(),
            kirim_notif_termux: true,
        });

        let t0 = Instant::now();
        let ev = EventProaktif::FileBaru {
            folder: "C:\\Users\\User\\Downloads".to_string(),
            nama_file: "invoice.pdf".to_string(),
            ekstensi: "pdf".to_string(),
        };

        let aksi1 = mesin.proses_event(&ev, t0);
        assert_eq!(aksi1.len(), 1);
        assert_eq!(aksi1[0].target_workflow_id, "wf_arsip_downloads");

        let aksi2 = mesin.proses_event(&ev, t0 + Duration::from_secs(2));
        assert!(aksi2.is_empty());

        let aksi3 = mesin.proses_event(&ev, t0 + Duration::from_secs(11));
        assert_eq!(aksi3.len(), 1);
    }

    #[test]
    fn uji_parse_win32_file_notify_buffer_multi_entri_dan_korup() {
        let mut buf: Vec<u8> = Vec::new();

        // Entri 1: FILE_ACTION_ADDED (1) untuk "a.pdf" (5 chars = 10 bytes), padded ke 24 bytes
        let nama1: Vec<u16> = "a.pdf".encode_utf16().collect();
        let nama1_bytes = (nama1.len() * 2) as u32;
        buf.extend_from_slice(&24u32.to_le_bytes());
        buf.extend_from_slice(&1u32.to_le_bytes());
        buf.extend_from_slice(&nama1_bytes.to_le_bytes());
        for u in nama1 {
            buf.extend_from_slice(&u.to_le_bytes());
        }
        buf.extend_from_slice(&[0u8, 0u8]);

        // Entri 2: FILE_ACTION_MODIFIED (3) untuk "catatan.md", NextEntryOffset = 0
        let nama2: Vec<u16> = "catatan.md".encode_utf16().collect();
        let nama2_bytes = (nama2.len() * 2) as u32;
        buf.extend_from_slice(&0u32.to_le_bytes());
        buf.extend_from_slice(&3u32.to_le_bytes());
        buf.extend_from_slice(&nama2_bytes.to_le_bytes());
        for u in nama2 {
            buf.extend_from_slice(&u.to_le_bytes());
        }

        let events = parse_file_notify_buffer(&buf, "C:\\Downloads");
        assert_eq!(events.len(), 2);
        assert_eq!(
            events[0],
            EventProaktif::FileBaru {
                folder: "C:\\Downloads".to_string(),
                nama_file: "a.pdf".to_string(),
                ekstensi: "pdf".to_string(),
            }
        );
        assert_eq!(
            events[1],
            EventProaktif::FileDiubah {
                folder: "C:\\Downloads".to_string(),
                nama_file: "catatan.md".to_string(),
                ekstensi: "md".to_string(),
            }
        );

        // Buffer terpotong & panjang ganjil tidak boleh panik
        let rusak_terpotong = vec![0u8, 0, 0, 0, 1, 0, 0, 0, 255, 0, 0, 0, 65, 0];
        assert!(parse_file_notify_buffer(&rusak_terpotong, "C:\\X").is_empty());

        let rusak_ganjil = vec![0u8, 0, 0, 0, 1, 0, 0, 0, 3, 0, 0, 0, 65, 0, 66];
        assert!(parse_file_notify_buffer(&rusak_ganjil, "C:\\X").is_empty());
    }
}
