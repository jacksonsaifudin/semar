//! FFI Windows nol-dependensi untuk kesadaran DPI per-monitor,
//! identitas jendela foreground (focus-lock), dan keberadaan
//! proses. Terisolasi di berkas ini, per-statement, berkomentar
//! SAFETY, terdaftar di inventaris unsafe SECURITY.md.
//!
//! DPI: manifest tertanam (`semar.manifest`, PerMonitorV2)
//! adalah jalur utama; `enable_per_monitor_v2_dpi` dipanggil di
//! awal `main` sebagai lapis kedua supaya koordinat DXGI/UIA/
//! SendInput tetap 1:1 pada scaling 125%/150%/200% walau
//! manifest suatu saat hilang dari biner.

#[cfg(windows)]
mod win {
    use std::ffi::c_void;

    /// DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2.
    const DPI_PER_MONITOR_V2: isize = -4;
    const PROCESS_QUERY_LIMITED_INFORMATION: u32 = 0x1000;
    const STILL_ACTIVE: u32 = 259;
    const ERROR_ACCESS_DENIED: u32 = 5;

    #[link(name = "user32")]
    extern "system" {
        fn SetProcessDpiAwarenessContext(value: isize) -> i32;
        fn GetForegroundWindow() -> *mut c_void;
        fn GetWindowThreadProcessId(hwnd: *mut c_void, lpdw_process_id: *mut u32) -> u32;
    }

    #[link(name = "kernel32")]
    extern "system" {
        fn OpenProcess(
            dw_desired_access: u32,
            b_inherit_handle: i32,
            dw_process_id: u32,
        ) -> *mut c_void;
        fn GetExitCodeProcess(h_process: *mut c_void, lp_exit_code: *mut u32) -> i32;
        fn CloseHandle(h_object: *mut c_void) -> i32;
        fn GetLastError() -> u32;
    }

    /// Nyalakan Per-Monitor V2 DPI awareness untuk proses ini.
    /// `false` jujur bila Windows menolak (mis. sudah ditetapkan
    /// manifest lebih dulu — itu bukan kegagalan berbahaya).
    pub fn enable_per_monitor_v2_dpi() -> bool {
        // SAFETY: nilai konstanta konteks DPI sah; tanpa penunjuk.
        #[allow(unsafe_code)]
        let ok = unsafe { SetProcessDpiAwarenessContext(DPI_PER_MONITOR_V2) };
        ok != 0
    }

    /// Apakah PID Windows masih aktif? Akses ditolak berarti
    /// proses ada (milik pengguna lain/integritas lebih tinggi).
    pub fn is_pid_alive(pid: u32) -> bool {
        if pid == 0 {
            return false;
        }
        // SAFETY: pid bukan nol; handle hasil diperiksa null dan
        // selalu ditutup di semua jalur di bawah.
        #[allow(unsafe_code)]
        let handle = unsafe { OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, 0, pid) };
        if handle.is_null() {
            // SAFETY: membaca kode galat utas ini sesudah
            // OpenProcess gagal.
            #[allow(unsafe_code)]
            let error = unsafe { GetLastError() };
            return error == ERROR_ACCESS_DENIED;
        }
        let mut exit_code: u32 = 0;
        // SAFETY: handle sah dari OpenProcess; penunjuk keluar lokal.
        #[allow(unsafe_code)]
        let ok = unsafe { GetExitCodeProcess(handle, &mut exit_code) };
        // SAFETY: menutup handle sah tepat sekali.
        #[allow(unsafe_code)]
        unsafe {
            CloseHandle(handle);
        }
        ok != 0 && exit_code == STILL_ACTIVE
    }

    /// `(hwnd, pid)` jendela foreground saat ini, untuk
    /// verifikasi focus-lock tepat sebelum injeksi input.
    pub fn foreground_identity() -> Option<(usize, u32)> {
        // SAFETY: tanpa argumen; hasil diperiksa null.
        #[allow(unsafe_code)]
        let hwnd = unsafe { GetForegroundWindow() };
        if hwnd.is_null() {
            return None;
        }
        let mut pid: u32 = 0;
        // SAFETY: hwnd dari GetForegroundWindow; penunjuk keluar lokal.
        #[allow(unsafe_code)]
        unsafe {
            GetWindowThreadProcessId(hwnd, &mut pid);
        }
        if pid == 0 {
            return None;
        }
        Some((hwnd as usize, pid))
    }
}

#[cfg(not(windows))]
mod win {
    pub fn enable_per_monitor_v2_dpi() -> bool {
        true
    }
    pub fn is_pid_alive(_pid: u32) -> bool {
        false
    }
    pub fn foreground_identity() -> Option<(usize, u32)> {
        None
    }
}

pub use win::{enable_per_monitor_v2_dpi, foreground_identity, is_pid_alive};

/// Pastikan fokus tidak berpindah sejak identitas dicatat
/// (popup mencuri fokus di antara resolusi target dan injeksi).
/// Di luar Windows identitas tidak terbaca: gagal jujur.
pub fn verify_focus_unchanged(expected_hwnd: usize, expected_pid: u32) -> Result<(), String> {
    match foreground_identity() {
        Some((hwnd, pid)) if hwnd == expected_hwnd && pid == expected_pid => Ok(()),
        Some((_, pid)) => Err(format!(
            "fokus berpindah ke PID {pid} (diharapkan PID {expected_pid}); input dibatalkan"
        )),
        None => Err("identitas jendela foreground tidak terbaca".to_string()),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn pid_nol_tidak_hidup() {
        assert!(!is_pid_alive(0));
    }

    #[cfg(windows)]
    #[test]
    fn pid_sendiri_hidup_di_windows() {
        assert!(is_pid_alive(std::process::id()));
    }

    #[cfg(not(windows))]
    #[test]
    fn luar_windows_jujur() {
        assert!(enable_per_monitor_v2_dpi());
        assert!(foreground_identity().is_none());
        assert!(verify_focus_unchanged(1, 1).is_err());
    }
}
