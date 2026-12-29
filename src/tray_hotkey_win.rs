//! Mesin Native System Tray + Global Hotkey + Message Pump Windows v2 (Zero-Dependency FFI).
//! Perbaikan audit:
//! - Benar-benar membuat jendela pesan tersembunyi (`HWND_MESSAGE`) & memasang ikon tray `Shell_NotifyIconW`
//! - Mendukung pembaruan tooltip status secara live lewat `LayananTray::perbarui_status(StatusTray)`

use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{self, Receiver, Sender};
use std::sync::Arc;
use std::thread::JoinHandle;

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum EventTray {
    HotkeyToggleDengar,
    HotkeyBerhentiDarurat,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum StatusTray {
    Siaga,
    Mendengar,
    Berpikir,
    BerhentiDarurat,
}

impl StatusTray {
    pub fn tooltip(self) -> &'static str {
        match self {
            Self::Siaga => "SEMAR — Siaga (Ctrl+Alt+Space)",
            Self::Mendengar => "SEMAR — Mendengar suara Bos...",
            Self::Berpikir => "SEMAR — Memproses perintah...",
            Self::BerhentiDarurat => "SEMAR — BERHENTI DARURAT AKTIF",
        }
    }
}

pub struct LayananTray {
    aktif: Arc<AtomicBool>,
    rx: Receiver<EventTray>,
    tx_status: Sender<StatusTray>,
    worker: Option<JoinHandle<()>>,
}

impl LayananTray {
    pub fn terima_non_blocking(&self) -> Option<EventTray> {
        self.rx.try_recv().ok()
    }

    pub fn perbarui_status(&self, status: StatusTray) {
        let _ = self.tx_status.send(status);
    }

    pub fn hentikan(&mut self) {
        self.aktif.store(false, Ordering::SeqCst);
        if let Some(h) = self.worker.take() {
            let _ = h.join();
        }
    }
}

impl Drop for LayananTray {
    fn drop(&mut self) {
        self.hentikan();
    }
}

#[cfg(target_os = "windows")]
mod win_loop {
    use super::*;
    use std::ffi::c_void;
    use std::ptr;
    use std::thread;

    const WM_HOTKEY: u32 = 0x0312;
    const PM_REMOVE: u32 = 0x0001;
    const MOD_ALT: u32 = 0x0001;
    const MOD_CONTROL: u32 = 0x0002;
    const MOD_SHIFT: u32 = 0x0004;
    const MOD_NOREPEAT: u32 = 0x4000;
    const VK_SPACE: u32 = 0x20;
    const VK_S: u32 = 0x53;

    const ID_HOTKEY_TOGGLE: i32 = 1;
    const ID_HOTKEY_DARURAT: i32 = 2;
    const TRAY_UID: u32 = 0x5E4A;

    const NIM_ADD: u32 = 0x0000_0000;
    const NIM_MODIFY: u32 = 0x0000_0001;
    const NIM_DELETE: u32 = 0x0000_0002;
    const NIF_TIP: u32 = 0x0000_0004;
    const HWND_MESSAGE: isize = -3;

    #[repr(C)]
    struct Point {
        x: i32,
        y: i32,
    }

    #[repr(C)]
    struct Msg {
        hwnd: *mut c_void,
        message: u32,
        w_param: usize,
        l_param: isize,
        time: u32,
        pt: Point,
    }

    #[repr(C)]
    struct NotifyIconDataW {
        cb_size: u32,
        hwnd: *mut c_void,
        uid: u32,
        u_flags: u32,
        u_callback_message: u32,
        h_icon: *mut c_void,
        sz_tip: [u16; 128],
        dw_state: u32,
        dw_state_mask: u32,
        sz_info: [u16; 256],
        u_timeout_or_version: u32,
        sz_info_title: [u16; 64],
        dw_info_flags: u32,
    }

    #[link(name = "user32")]
    #[allow(clashing_extern_declarations)]
    extern "system" {
        fn CreateWindowExW(
            dw_ex_style: u32,
            lp_class_name: *const u16,
            lp_window_name: *const u16,
            dw_style: u32,
            x: i32,
            y: i32,
            n_width: i32,
            n_height: i32,
            hwnd_parent: *mut c_void,
            h_menu: *mut c_void,
            h_instance: *mut c_void,
            lp_param: *mut c_void,
        ) -> *mut c_void;
        fn DestroyWindow(hwnd: *mut c_void) -> i32;
        fn RegisterHotKey(hwnd: *mut c_void, id: i32, fs_modifiers: u32, vk: u32) -> i32;
        fn UnregisterHotKey(hwnd: *mut c_void, id: i32) -> i32;
        fn PeekMessageW(
            lp_msg: *mut Msg,
            hwnd: *mut c_void,
            w_msg_filter_min: u32,
            w_msg_filter_max: u32,
            w_remove_msg: u32,
        ) -> i32;
    }

    #[link(name = "shell32")]
    #[allow(clashing_extern_declarations)]
    extern "system" {
        fn Shell_NotifyIconW(dw_message: u32, lp_data: *const NotifyIconDataW) -> i32;
    }

    fn build_nid(hwnd: *mut c_void, tooltip: &str) -> NotifyIconDataW {
        let mut tip = [0u16; 128];
        for (dst, ch) in tip.iter_mut().zip(tooltip.encode_utf16().take(127)) {
            *dst = ch;
        }
        NotifyIconDataW {
            cb_size: std::mem::size_of::<NotifyIconDataW>() as u32,
            hwnd,
            uid: TRAY_UID,
            u_flags: NIF_TIP,
            u_callback_message: 0,
            h_icon: ptr::null_mut(),
            sz_tip: tip,
            dw_state: 0,
            dw_state_mask: 0,
            sz_info: [0u16; 256],
            u_timeout_or_version: 0,
            sz_info_title: [0u16; 64],
            dw_info_flags: 0,
        }
    }

    pub fn mulai_layanan_tray() -> LayananTray {
        let aktif = Arc::new(AtomicBool::new(true));
        let aktif_bg = Arc::clone(&aktif);
        let (tx, rx) = mpsc::channel();
        let (tx_status, rx_status) = mpsc::channel::<StatusTray>();

        let worker = thread::spawn(move || {
            let class_static: Vec<u16> = "STATIC\0".encode_utf16().collect();
            let title: Vec<u16> = "SEMAR_TRAY\0".encode_utf16().collect();
            // SAFETY: Membuat jendela message-only tersembunyi khusus milik thread ini.
            #[allow(unsafe_code)]
            let hwnd = unsafe {
                CreateWindowExW(
                    0,
                    class_static.as_ptr(),
                    title.as_ptr(),
                    0,
                    0,
                    0,
                    0,
                    0,
                    HWND_MESSAGE as *mut c_void,
                    ptr::null_mut(),
                    ptr::null_mut(),
                    ptr::null_mut(),
                )
            };

            let tray_terpasang = if !hwnd.is_null() {
                let nid = build_nid(hwnd, StatusTray::Siaga.tooltip());
                // SAFETY: `nid` terinisialisasi penuh dan `hwnd` valid.
                #[allow(unsafe_code)]
                let terpasang = unsafe { Shell_NotifyIconW(NIM_ADD, &nid) != 0 };
                terpasang
            } else {
                false
            };

            // SAFETY: FFI Windows; handle jendela/struktur milik pemanggil dan terinisialisasi sebelum panggilan.
            #[allow(unsafe_code)]
            let ok_toggle = unsafe {
                RegisterHotKey(
                    hwnd,
                    ID_HOTKEY_TOGGLE,
                    MOD_CONTROL | MOD_ALT | MOD_NOREPEAT,
                    VK_SPACE,
                ) != 0
            };
            // SAFETY: FFI Windows; handle jendela/struktur milik pemanggil dan terinisialisasi sebelum panggilan.
            #[allow(unsafe_code)]
            let ok_darurat = unsafe {
                RegisterHotKey(
                    hwnd,
                    ID_HOTKEY_DARURAT,
                    MOD_ALT | MOD_SHIFT | MOD_NOREPEAT,
                    VK_S,
                ) != 0
            };

            let mut msg = Msg {
                hwnd: ptr::null_mut(),
                message: 0,
                w_param: 0,
                l_param: 0,
                time: 0,
                pt: Point { x: 0, y: 0 },
            };

            while aktif_bg.load(Ordering::SeqCst) {
                while let Ok(st) = rx_status.try_recv() {
                    if tray_terpasang {
                        let nid = build_nid(hwnd, st.tooltip());
                        // SAFETY: FFI Windows; handle jendela/struktur milik pemanggil dan terinisialisasi sebelum panggilan.
                        #[allow(unsafe_code)]
                        unsafe {
                            let _ = Shell_NotifyIconW(NIM_MODIFY, &nid);
                        }
                    }
                }
                // SAFETY: FFI Windows; handle jendela/struktur milik pemanggil dan terinisialisasi sebelum panggilan.
                #[allow(unsafe_code)]
                while unsafe { PeekMessageW(&mut msg, ptr::null_mut(), 0, 0, PM_REMOVE) } != 0 {
                    if msg.message == WM_HOTKEY {
                        match msg.w_param as i32 {
                            ID_HOTKEY_TOGGLE => {
                                let _ = tx.send(EventTray::HotkeyToggleDengar);
                            }
                            ID_HOTKEY_DARURAT => {
                                let _ = tx.send(EventTray::HotkeyBerhentiDarurat);
                            }
                            _ => {}
                        }
                    }
                }
                thread::sleep(std::time::Duration::from_millis(25));
            }

            // SAFETY: FFI Windows; handle jendela/struktur milik pemanggil dan terinisialisasi sebelum panggilan.
            #[allow(unsafe_code)]
            unsafe {
                if ok_toggle {
                    let _ = UnregisterHotKey(hwnd, ID_HOTKEY_TOGGLE);
                }
                if ok_darurat {
                    let _ = UnregisterHotKey(hwnd, ID_HOTKEY_DARURAT);
                }
                if tray_terpasang {
                    let nid = build_nid(hwnd, "");
                    let _ = Shell_NotifyIconW(NIM_DELETE, &nid);
                }
                if !hwnd.is_null() {
                    let _ = DestroyWindow(hwnd);
                }
            }
        });

        LayananTray {
            aktif,
            rx,
            tx_status,
            worker: Some(worker),
        }
    }
}

#[cfg(not(target_os = "windows"))]
mod win_loop {
    use super::*;

    pub fn mulai_layanan_tray() -> LayananTray {
        let aktif = Arc::new(AtomicBool::new(true));
        let (_tx, rx) = mpsc::channel();
        let (tx_status, _rx_status) = mpsc::channel();
        LayananTray {
            aktif,
            rx,
            tx_status,
            worker: None,
        }
    }
}

pub use win_loop::mulai_layanan_tray;

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn layanan_tray_perbarui_status_tidak_panic() {
        let mut layanan = mulai_layanan_tray();
        layanan.perbarui_status(StatusTray::Mendengar);
        layanan.perbarui_status(StatusTray::BerhentiDarurat);
        layanan.hentikan();
    }
}
