//! Shadow Worker Desktop SEMAR v0.9.8 (Hardened Pure Rust 2021, nol dependensi crate).
//! Perbaikan audit mendalam:
//! - `STARTUPINFOW.lpDesktop` memakai format Win32 penuh `WinSta0\SEMAR_Shadow_<nama>`
//! - Hak akses `GENERIC_ALL` pada `CreateDesktopW` agar UIA/COM tidak terkena `ERROR_ACCESS_DENIED`
//! - Guard RAII `ShadowThreadGuard` yang memulihkan `GetThreadDesktop` asal secara otomatis saat `Drop`
//! - `WaitForSingleObject` (3.000 ms) pada `ProsesShadow::hentikan` agar `CloseDesktop` tidak bocor
//! - `enum_cb` aman dari FFI unwind (`try_reserve` + `catch_unwind`)

use std::path::Path;

/// Memvalidasi nama desktop bayangan agar aman (hanya ASCII `[A-Za-z0-9_-]`, 1..=32 char).
pub fn validasi_nama_desktop(nama: &str) -> Result<String, String> {
    if nama.is_empty() || nama.len() > 32 {
        return Err("nama desktop bayangan wajib 1..=32 karakter".to_string());
    }
    if !nama
        .bytes()
        .all(|b| b.is_ascii_alphanumeric() || b == b'_' || b == b'-')
    {
        return Err("nama desktop bayangan hanya boleh berisi [A-Za-z0-9_-]".to_string());
    }
    Ok(format!("SEMAR_Shadow_{nama}"))
}

/// Format `lpDesktop` resmi Win32 untuk `CreateProcessW`: `WinSta0\SEMAR_Shadow_<nama>`.
pub fn format_lp_desktop_winsta0(nama_desktop: &str) -> String {
    format!("WinSta0\\{nama_desktop}")
}

/// Mengutip satu argumen Windows sesuai aturan `CommandLineToArgvW` (anti-injeksi argumen).
pub fn quote_arg_windows(arg: &str) -> String {
    if !arg.is_empty()
        && !arg
            .chars()
            .any(|c| matches!(c, ' ' | '\t' | '\n' | '\x0b' | '"'))
    {
        return arg.to_string();
    }
    let mut out = String::with_capacity(arg.len() + 2);
    out.push('"');
    let mut backslashes = 0usize;
    for ch in arg.chars() {
        match ch {
            '\\' => backslashes += 1,
            '"' => {
                for _ in 0..(backslashes * 2 + 1) {
                    out.push('\\');
                }
                out.push('"');
                backslashes = 0;
            }
            _ => {
                for _ in 0..backslashes {
                    out.push('\\');
                }
                backslashes = 0;
                out.push(ch);
            }
        }
    }
    for _ in 0..(backslashes * 2) {
        out.push('\\');
    }
    out.push('"');
    out
}

/// Menyusun baris perintah lengkap Windows dari jalur biner dan daftar argumen.
pub fn susun_cmdline_windows(exe: &Path, args: &[String]) -> Result<String, String> {
    let exe_str = exe
        .to_str()
        .ok_or_else(|| "jalur executable mengandung karakter non-UTF-8".to_string())?;
    if exe_str.trim().is_empty() {
        return Err("jalur executable tidak boleh kosong".to_string());
    }
    let mut bagian = Vec::with_capacity(1 + args.len());
    bagian.push(quote_arg_windows(exe_str));
    for a in args {
        bagian.push(quote_arg_windows(a));
    }
    Ok(bagian.join(" "))
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct InfoJendelaShadow {
    pub hwnd: usize,
    pub pid: u32,
}

#[derive(Debug, Clone)]
pub struct KonfigProsesShadow {
    pub exe: String,
    pub args: Vec<String>,
    pub cwd: Option<String>,
}

/// Guard RAII yang otomatis mengembalikan desktop asal thread saat keluar scope.
pub struct ShadowThreadGuard {
    #[cfg(target_os = "windows")]
    desktop_asal: *mut core::ffi::c_void,
}

impl Drop for ShadowThreadGuard {
    fn drop(&mut self) {
        #[cfg(target_os = "windows")]
        if !self.desktop_asal.is_null() {
            // SAFETY: Memulihkan `HDESK` asal thread sebelum `ShadowThreadGuard` selesai.
            #[allow(unsafe_code)]
            unsafe {
                let _ = win::SetThreadDesktop(self.desktop_asal);
            }
            self.desktop_asal = core::ptr::null_mut();
        }
    }
}

pub struct ProsesShadow {
    pid: u32,
    // Handle disimpan sebagai `usize` (0 = kosong) supaya tipe ini
    // `Send` secara alami.
    #[cfg(target_os = "windows")]
    h_process: usize,
}

impl ProsesShadow {
    pub fn pid(&self) -> u32 {
        self.pid
    }

    #[cfg(target_os = "windows")]
    pub fn masih_hidup(&self) -> bool {
        if self.h_process == 0 {
            return false;
        }
        let mut exit_code: u32 = 0;
        // SAFETY: `h_process` valid selama instance hidup.
        #[allow(unsafe_code)]
        let ok = unsafe {
            win::GetExitCodeProcess(self.h_process as *mut core::ffi::c_void, &mut exit_code)
        };
        ok != 0 && exit_code == win::STILL_ACTIVE
    }

    #[cfg(not(target_os = "windows"))]
    pub fn masih_hidup(&self) -> bool {
        false
    }

    /// Menunggu proses pekerja selesai hingga `timeout_ms` (mengembalikan `true` jika sudah berhenti).
    #[cfg(target_os = "windows")]
    pub fn tunggu_selesai(&self, timeout_ms: u32) -> bool {
        if self.h_process == 0 {
            return true;
        }
        // SAFETY: `h_process` adalah handle proses valid.
        #[allow(unsafe_code)]
        let selesai = unsafe {
            win::WaitForSingleObject(self.h_process as *mut core::ffi::c_void, timeout_ms)
                == win::WAIT_OBJECT_0
        };
        selesai
    }

    #[cfg(not(target_os = "windows"))]
    pub fn tunggu_selesai(&self, _timeout_ms: u32) -> bool {
        true
    }

    #[cfg(target_os = "windows")]
    pub fn hentikan(&mut self) {
        if self.h_process != 0 {
            // SAFETY: Menghentikan proses, menunggu maksimal 3 detik agar handle desktop lepas bersih, lalu menutup handle.
            #[allow(unsafe_code)]
            unsafe {
                let _ = win::TerminateProcess(self.h_process as *mut core::ffi::c_void, 1);
                let _ = win::WaitForSingleObject(self.h_process as *mut core::ffi::c_void, 3000);
                let _ = win::CloseHandle(self.h_process as *mut core::ffi::c_void);
            }
            self.h_process = 0;
        }
    }

    #[cfg(not(target_os = "windows"))]
    pub fn hentikan(&mut self) {}
}

impl Drop for ProsesShadow {
    fn drop(&mut self) {
        self.hentikan();
    }
}

pub struct ShadowDesktop {
    nama_penuh: String,
    // Handle disimpan sebagai `usize` (0 = kosong) supaya tipe ini
    // `Send` secara alami.
    #[cfg(target_os = "windows")]
    hdesk: usize,
}

impl ShadowDesktop {
    pub fn nama(&self) -> &str {
        &self.nama_penuh
    }

    #[cfg(target_os = "windows")]
    pub fn buat(nama_pendek: &str) -> Result<Self, String> {
        let nama_penuh = validasi_nama_desktop(nama_pendek)?;
        let nama_w = win::to_utf16_nul(&nama_penuh);
        // SAFETY: `GENERIC_ALL` memberi hak penuh desktop pada `WinSta0` milik user aktif.
        #[allow(unsafe_code)]
        let hdesk = unsafe {
            win::CreateDesktopW(
                nama_w.as_ptr(),
                core::ptr::null(),
                core::ptr::null(),
                0,
                win::GENERIC_ALL,
                core::ptr::null(),
            )
        };
        if hdesk.is_null() {
            return Err(format!("CreateDesktopW gagal untuk {nama_penuh}"));
        }
        Ok(Self {
            nama_penuh,
            hdesk: hdesk as usize,
        })
    }

    #[cfg(not(target_os = "windows"))]
    pub fn buat(nama_pendek: &str) -> Result<Self, String> {
        let nama_penuh = validasi_nama_desktop(nama_pendek)?;
        Ok(Self { nama_penuh })
    }

    #[cfg(target_os = "windows")]
    pub fn jalankan_proses(&self, konfig: &KonfigProsesShadow) -> Result<ProsesShadow, String> {
        let exe_path = Path::new(&konfig.exe);
        if !exe_path.is_file() {
            return Err(format!("berkas executable tidak ditemukan: {}", konfig.exe));
        }
        let cmdline = susun_cmdline_windows(exe_path, &konfig.args)?;
        let mut cmdline_w = win::to_utf16_nul(&cmdline);
        let lp_desk_str = format_lp_desktop_winsta0(&self.nama_penuh);
        let mut desktop_w = win::to_utf16_nul(&lp_desk_str);
        let cwd_w = konfig.cwd.as_deref().map(win::to_utf16_nul);
        let cwd_ptr = cwd_w
            .as_ref()
            .map(|v| v.as_ptr())
            .unwrap_or(core::ptr::null());

        // SAFETY: FFI Windows; handle/buffer milik pemanggil dan hidup sepanjang panggilan sinkron ini.
        #[allow(unsafe_code)]
        let mut si: win::StartupInfoW = unsafe { core::mem::zeroed() };
        si.cb = core::mem::size_of::<win::StartupInfoW>() as u32;
        si.lp_desktop = desktop_w.as_mut_ptr();
        si.dw_flags = win::STARTF_USESHOWWINDOW;
        si.w_show_window = win::SW_SHOWNOACTIVATE;

        // SAFETY: FFI Windows; handle/buffer milik pemanggil dan hidup sepanjang panggilan sinkron ini.
        #[allow(unsafe_code)]
        let mut pi: win::ProcessInformation = unsafe { core::mem::zeroed() };

        // SAFETY: Seluruh buffer UTF-16 hidup penuh sepanjang panggilan sinkron `CreateProcessW`.
        #[allow(unsafe_code)]
        let ok = unsafe {
            win::CreateProcessW(
                core::ptr::null(),
                cmdline_w.as_mut_ptr(),
                core::ptr::null(),
                core::ptr::null(),
                0,
                win::CREATE_NEW_PROCESS_GROUP,
                core::ptr::null(),
                cwd_ptr,
                &si,
                &mut pi,
            )
        };
        if ok == 0 {
            return Err(format!(
                "CreateProcessW di shadow desktop gagal untuk {}",
                konfig.exe
            ));
        }

        if !pi.h_thread.is_null() {
            // SAFETY: FFI Windows; handle/buffer milik pemanggil dan hidup sepanjang panggilan sinkron ini.
            #[allow(unsafe_code)]
            unsafe {
                let _ = win::CloseHandle(pi.h_thread);
            }
        }
        Ok(ProsesShadow {
            pid: pi.dw_process_id,
            h_process: pi.h_process as usize,
        })
    }

    #[cfg(not(target_os = "windows"))]
    pub fn jalankan_proses(&self, konfig: &KonfigProsesShadow) -> Result<ProsesShadow, String> {
        let _ = susun_cmdline_windows(Path::new(&konfig.exe), &konfig.args)?;
        Err("Shadow Desktop Win32 hanya berjalan pada sistem operasi Windows".to_string())
    }

    /// Menautkan thread saat ini ke Shadow Desktop dan mengembalikan `ShadowThreadGuard`
    /// yang otomatis memulihkan desktop asal ketika guard di-`Drop`.
    #[cfg(target_os = "windows")]
    pub fn kaitkan_thread_sementara(&self) -> Result<ShadowThreadGuard, String> {
        // SAFETY: Mengambil desktop asal thread sebelum berpindah.
        #[allow(unsafe_code)]
        let asal = unsafe { win::GetThreadDesktop(win::GetCurrentThreadId()) };
        if asal.is_null() {
            return Err("GetThreadDesktop gagal membaca desktop asal".to_string());
        }
        // SAFETY: FFI Windows; handle/buffer milik pemanggil dan hidup sepanjang panggilan sinkron ini.
        #[allow(unsafe_code)]
        let ok = unsafe { win::SetThreadDesktop(self.hdesk as *mut core::ffi::c_void) };
        if ok == 0 {
            return Err(
                "SetThreadDesktop gagal (pastikan thread belum memiliki jendela/hook)".to_string(),
            );
        }
        Ok(ShadowThreadGuard { desktop_asal: asal })
    }

    #[cfg(not(target_os = "windows"))]
    pub fn kaitkan_thread_sementara(&self) -> Result<ShadowThreadGuard, String> {
        Err("SetThreadDesktop hanya tersedia di Windows".to_string())
    }

    #[cfg(target_os = "windows")]
    pub fn daftar_jendela(&self) -> Result<Vec<InfoJendelaShadow>, String> {
        let mut hasil: Vec<InfoJendelaShadow> = Vec::new();
        let ptr_vec = (&mut hasil as *mut Vec<InfoJendelaShadow>) as isize;
        // SAFETY: `enum_cb` tidak pernah unwind lintas FFI dan hanya meminjam `hasil` selama panggilan sinkron.
        #[allow(unsafe_code)]
        let ok = unsafe {
            win::EnumDesktopWindows(self.hdesk as *mut core::ffi::c_void, win::enum_cb, ptr_vec)
        };
        if ok == 0 {
            return Err("EnumDesktopWindows gagal membaca jendela shadow desktop".to_string());
        }
        Ok(hasil)
    }

    #[cfg(not(target_os = "windows"))]
    pub fn daftar_jendela(&self) -> Result<Vec<InfoJendelaShadow>, String> {
        Ok(Vec::new())
    }
}

impl Drop for ShadowDesktop {
    fn drop(&mut self) {
        #[cfg(target_os = "windows")]
        if self.hdesk != 0 {
            // SAFETY: Menutup handle desktop bayangan saat `ShadowDesktop` selesai dipakai.
            #[allow(unsafe_code)]
            unsafe {
                let _ = win::CloseDesktop(self.hdesk as *mut core::ffi::c_void);
            }
            self.hdesk = 0;
        }
    }
}

#[cfg(target_os = "windows")]
mod win {
    use super::InfoJendelaShadow;
    use core::ffi::c_void;

    pub const STILL_ACTIVE: u32 = 259;
    pub const WAIT_OBJECT_0: u32 = 0x0000_0000;
    pub const STARTF_USESHOWWINDOW: u32 = 0x0000_0001;
    pub const SW_SHOWNOACTIVATE: u16 = 4;
    pub const CREATE_NEW_PROCESS_GROUP: u32 = 0x0000_0200;
    pub const GENERIC_ALL: u32 = 0x1000_0000;

    #[repr(C)]
    pub struct StartupInfoW {
        pub cb: u32,
        pub lp_reserved: *mut u16,
        pub lp_desktop: *mut u16,
        pub lp_title: *mut u16,
        pub dw_x: u32,
        pub dw_y: u32,
        pub dw_x_size: u32,
        pub dw_y_size: u32,
        pub dw_x_count_chars: u32,
        pub dw_y_count_chars: u32,
        pub dw_fill_attribute: u32,
        pub dw_flags: u32,
        pub w_show_window: u16,
        pub cb_reserved2: u16,
        pub lp_reserved2: *mut u8,
        pub h_std_input: *mut c_void,
        pub h_std_output: *mut c_void,
        pub h_std_error: *mut c_void,
    }

    #[repr(C)]
    pub struct ProcessInformation {
        pub h_process: *mut c_void,
        pub h_thread: *mut c_void,
        pub dw_process_id: u32,
        pub dw_thread_id: u32,
    }

    pub type WndEnumProc = extern "system" fn(hwnd: *mut c_void, lparam: isize) -> i32;

    #[link(name = "user32")]
    #[allow(clashing_extern_declarations)]
    extern "system" {
        pub fn CreateDesktopW(
            lpsz_desktop: *const u16,
            lpsz_device: *const u16,
            p_devmode: *const c_void,
            dw_flags: u32,
            dw_desired_access: u32,
            lpsa: *const c_void,
        ) -> *mut c_void;
        pub fn GetThreadDesktop(dw_thread_id: u32) -> *mut c_void;
        pub fn SetThreadDesktop(h_desktop: *mut c_void) -> i32;
        pub fn EnumDesktopWindows(h_desktop: *mut c_void, lpfn: WndEnumProc, l_param: isize)
            -> i32;
        pub fn GetWindowThreadProcessId(hwnd: *mut c_void, lpdw_process_id: *mut u32) -> u32;
        pub fn CloseDesktop(h_desktop: *mut c_void) -> i32;
    }

    #[link(name = "kernel32")]
    #[allow(clashing_extern_declarations)]
    extern "system" {
        pub fn GetCurrentThreadId() -> u32;
        pub fn CreateProcessW(
            lp_application_name: *const u16,
            lp_command_line: *mut u16,
            lp_process_attributes: *const c_void,
            lp_thread_attributes: *const c_void,
            b_inherit_handles: i32,
            dw_creation_flags: u32,
            lp_environment: *const c_void,
            lp_current_directory: *const u16,
            lp_startup_info: *const StartupInfoW,
            lp_process_information: *mut ProcessInformation,
        ) -> i32;
        pub fn WaitForSingleObject(h_handle: *mut c_void, dw_milliseconds: u32) -> u32;
        pub fn GetExitCodeProcess(h_process: *mut c_void, lp_exit_code: *mut u32) -> i32;
        pub fn TerminateProcess(h_process: *mut c_void, u_exit_code: u32) -> i32;
        pub fn CloseHandle(h_object: *mut c_void) -> i32;
    }

    pub fn to_utf16_nul(s: &str) -> Vec<u16> {
        let mut out: Vec<u16> = s.encode_utf16().collect();
        out.push(0);
        out
    }

    pub extern "system" fn enum_cb(hwnd: *mut c_void, lparam: isize) -> i32 {
        let res = std::panic::catch_unwind(|| {
            if lparam == 0 {
                return 0;
            }
            let mut pid: u32 = 0;
            // SAFETY: `hwnd` dari EnumDesktopWindows; `pid` penunjuk keluar lokal.
            #[allow(unsafe_code)]
            unsafe {
                let _ = GetWindowThreadProcessId(hwnd, &mut pid);
            }
            // SAFETY: `lparam` menunjuk Vec milik pemanggil yang hidup
            // sepanjang panggilan sinkron EnumDesktopWindows.
            #[allow(unsafe_code)]
            let list = unsafe { &mut *(lparam as *mut Vec<InfoJendelaShadow>) };
            if list.try_reserve(1).is_err() {
                return 0;
            }
            list.push(InfoJendelaShadow {
                hwnd: hwnd as usize,
                pid,
            });
            1
        });
        res.unwrap_or(0)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn validasi_nama_desktop_dan_format_winsta0() {
        let nama = validasi_nama_desktop("worker1").expect("nama valid");
        assert_eq!(nama, "SEMAR_Shadow_worker1");
        assert_eq!(
            format_lp_desktop_winsta0(&nama),
            r#"WinSta0\SEMAR_Shadow_worker1"#
        );
        assert!(validasi_nama_desktop("").is_err());
        assert!(validasi_nama_desktop(r#"a\b"#).is_err());
        assert!(validasi_nama_desktop("spasi tidak boleh").is_err());
    }

    #[test]
    fn quoting_cmdline_windows_sesuai_aturan_argv() {
        assert_eq!(quote_arg_windows("plain.exe"), "plain.exe");
        assert_eq!(quote_arg_windows(""), "\"\"");
        assert_eq!(
            quote_arg_windows(r#"C:\Program Files\App\app.exe"#),
            r#""C:\Program Files\App\app.exe""#
        );
        assert_eq!(quote_arg_windows(r#"a"b"#), r#""a\"b""#);
        let cmd = susun_cmdline_windows(
            Path::new(r#"C:\Program Files\app.exe"#),
            &["--flag".into(), "halo dunia".into()],
        )
        .expect("cmdline valid");
        assert_eq!(cmd, r#""C:\Program Files\app.exe" --flag "halo dunia""#);
    }

    #[test]
    fn buat_shadow_desktop_lintas_platform_aman() {
        let desk = ShadowDesktop::buat("pilot01").expect("buat stub/handle sukses");
        assert_eq!(desk.nama(), "SEMAR_Shadow_pilot01");
    }
}
