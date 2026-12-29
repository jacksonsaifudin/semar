//! Tray sistem Windows native (`Shell_NotifyIconW`) + hotkey
//! global (`RegisterHotKey`, Ctrl+Alt+S membuka panel) di
//! thread terpisah dengan loop pesannya sendiri. Klik ikon
//! tray, menu klik-kanan "Buka panel SEMAR", dan hotkey semuanya
//! memanggil callback yang sama dari pemanggil (membuka panel).
//!
//! Kegagalan jujur, tidak pernah crash: platform non-Windows,
//! kelas/jendela/ikon yang gagal dibuat, dan hotkey yang sudah
//! dipakai aplikasi lain dilaporkan apa adanya; SEMAR tetap
//! jalan tanpa tray. Kill-switch Esc 2x pilot tidak berubah.
//!
//! FFI terisolasi di berkas ini, per-statement, berkomentar
//! SAFETY, terdaftar di inventaris unsafe SECURITY.md.

use std::sync::Arc;

/// Label hotkey global pembuka panel.
pub const HOTKEY_LABEL: &str = "Ctrl+Alt+S";

/// Pegangan tray yang sedang jalan. Drop menutup jendela tray,
/// menghapus ikon, melepas hotkey, dan menunggu thread-nya.
pub struct TrayHandle {
    #[cfg(windows)]
    hwnd: usize,
    #[cfg(windows)]
    thread: Option<std::thread::JoinHandle<()>>,
    /// Hotkey global berhasil didaftarkan (false = sudah dipakai
    /// aplikasi lain; tray tetap jalan).
    pub hotkey_ok: bool,
}

impl Drop for TrayHandle {
    fn drop(&mut self) {
        #[cfg(windows)]
        {
            imp::tutup(self.hwnd);
            if let Some(thread) = self.thread.take() {
                let _ = thread.join();
            }
        }
    }
}

/// Mulai tray Windows di thread terpisah. `callback` dipanggil
/// tiap ikon diklik, menu dipilih, atau hotkey ditekan.
#[cfg(windows)]
pub fn mulai_tray(callback: Arc<dyn Fn() + Send + Sync>) -> Result<TrayHandle, String> {
    imp::mulai(callback)
}

/// Di luar Windows tray native tidak ada: gagal jujur.
#[cfg(not(windows))]
pub fn mulai_tray(_callback: Arc<dyn Fn() + Send + Sync>) -> Result<TrayHandle, String> {
    Err("tray native hanya tersedia di Windows".to_string())
}

#[cfg(windows)]
mod imp {
    use super::TrayHandle;
    use std::ffi::c_void;
    use std::sync::{Arc, Mutex, OnceLock};

    type Handle = *mut c_void;
    type WndProc =
        Option<extern "system" fn(hwnd: Handle, msg: u32, w_param: usize, l_param: isize) -> isize>;

    const WM_DESTROY: u32 = 0x0002;
    const WM_CLOSE: u32 = 0x0010;
    const WM_HOTKEY: u32 = 0x0312;
    const WM_COMMAND: u32 = 0x0111;
    const WM_APP: u32 = 0x8000;
    const WM_TRAYICON: u32 = WM_APP + 1;
    const WM_LBUTTONUP: u32 = 0x0202;
    const WM_LBUTTONDBLCLK: u32 = 0x0203;
    const WM_RBUTTONUP: u32 = 0x0205;
    const WS_POPUP: u32 = 0x8000_0000;
    const NIM_ADD: u32 = 0x0000;
    const NIM_DELETE: u32 = 0x0002;
    const NIF_MESSAGE: u32 = 0x0001;
    const NIF_ICON: u32 = 0x0002;
    const NIF_TIP: u32 = 0x0004;
    const MOD_ALT: u32 = 0x0001;
    const MOD_CONTROL: u32 = 0x0002;
    const MOD_NOREPEAT: u32 = 0x4000;
    const VK_S: u32 = 0x53;
    const HOTKEY_ID: i32 = 1;
    const MENU_BUKA_PANEL: usize = 1;
    const MF_STRING: u32 = 0x0000;
    const TPM_RIGHTBUTTON: u32 = 0x0002;
    const TPM_RETURNCMD: u32 = 0x0100;
    /// IDI_APPLICATION (MAKEINTRESOURCE).
    const IDI_APPLICATION: usize = 32512;

    #[repr(C)]
    struct WndClassExW {
        cb_size: u32,
        style: u32,
        wnd_proc: WndProc,
        cls_extra: i32,
        wnd_extra: i32,
        instance: Handle,
        icon: Handle,
        cursor: Handle,
        background: Handle,
        menu_name: *const u16,
        class_name: *const u16,
        icon_sm: Handle,
    }

    #[repr(C)]
    struct Msg {
        hwnd: Handle,
        message: u32,
        w_param: usize,
        l_param: isize,
        time: u32,
        pt_x: i32,
        pt_y: i32,
        _private: u32,
    }

    #[repr(C)]
    struct Point {
        x: i32,
        y: i32,
    }

    /// NOTIFYICONDATAW (Windows 10/11, cbSize = ukuran struct).
    #[repr(C)]
    struct NotifyIconDataW {
        cb_size: u32,
        hwnd: Handle,
        id: u32,
        flags: u32,
        callback_message: u32,
        icon: Handle,
        tip: [u16; 128],
        state: u32,
        state_mask: u32,
        info: [u16; 256],
        version_or_timeout: u32,
        info_title: [u16; 64],
        info_flags: u32,
        guid_item: [u8; 16],
        balloon_icon: Handle,
    }

    #[link(name = "user32")]
    extern "system" {
        fn RegisterClassExW(class: *const WndClassExW) -> u16;
        fn UnregisterClassW(class_name: *const u16, instance: Handle) -> i32;
        fn CreateWindowExW(
            ex_style: u32,
            class_name: *const u16,
            window_name: *const u16,
            style: u32,
            x: i32,
            y: i32,
            width: i32,
            height: i32,
            parent: Handle,
            menu: Handle,
            instance: Handle,
            param: *mut c_void,
        ) -> Handle;
        fn DestroyWindow(hwnd: Handle) -> i32;
        fn IsWindow(hwnd: Handle) -> i32;
        fn DefWindowProcW(hwnd: Handle, msg: u32, w_param: usize, l_param: isize) -> isize;
        fn GetMessageW(msg: *mut Msg, hwnd: Handle, min: u32, max: u32) -> i32;
        fn TranslateMessage(msg: *const Msg) -> i32;
        fn DispatchMessageW(msg: *const Msg) -> isize;
        fn PostMessageW(hwnd: Handle, msg: u32, w_param: usize, l_param: isize) -> i32;
        fn PostQuitMessage(exit_code: i32);
        fn LoadIconW(instance: Handle, icon_name: *const u16) -> Handle;
        fn RegisterHotKey(hwnd: Handle, id: i32, modifiers: u32, vk: u32) -> i32;
        fn UnregisterHotKey(hwnd: Handle, id: i32) -> i32;
        fn CreatePopupMenu() -> Handle;
        fn AppendMenuW(menu: Handle, flags: u32, id: usize, text: *const u16) -> i32;
        fn TrackPopupMenu(
            menu: Handle,
            flags: u32,
            x: i32,
            y: i32,
            reserved: i32,
            hwnd: Handle,
            rect: *const c_void,
        ) -> i32;
        fn DestroyMenu(menu: Handle) -> i32;
        fn GetCursorPos(point: *mut Point) -> i32;
        fn SetForegroundWindow(hwnd: Handle) -> i32;
    }

    #[link(name = "shell32")]
    extern "system" {
        fn Shell_NotifyIconW(message: u32, data: *mut NotifyIconDataW) -> i32;
    }

    #[link(name = "kernel32")]
    extern "system" {
        fn GetModuleHandleW(module_name: *const u16) -> Handle;
    }

    static CALLBACK: OnceLock<Mutex<Option<Arc<dyn Fn() + Send + Sync>>>> = OnceLock::new();

    fn callback_slot() -> &'static Mutex<Option<Arc<dyn Fn() + Send + Sync>>> {
        CALLBACK.get_or_init(|| Mutex::new(None))
    }

    fn panggil_callback() {
        let callback = callback_slot()
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .clone();
        if let Some(callback) = callback {
            callback();
        }
    }

    fn lebar_nol(text: &str) -> Vec<u16> {
        text.encode_utf16().chain(std::iter::once(0)).collect()
    }

    fn data_ikon(hwnd: Handle, icon: Handle) -> NotifyIconDataW {
        let mut data = NotifyIconDataW {
            cb_size: std::mem::size_of::<NotifyIconDataW>() as u32,
            hwnd,
            id: 1,
            flags: NIF_MESSAGE | NIF_ICON | NIF_TIP,
            callback_message: WM_TRAYICON,
            icon,
            tip: [0; 128],
            state: 0,
            state_mask: 0,
            info: [0; 256],
            version_or_timeout: 0,
            info_title: [0; 64],
            info_flags: 0,
            guid_item: [0; 16],
            balloon_icon: std::ptr::null_mut(),
        };
        let tip = lebar_nol("SEMAR — klik untuk membuka panel (Ctrl+Alt+S)");
        let n = tip.len().min(data.tip.len());
        data.tip[..n].copy_from_slice(&tip[..n]);
        data
    }

    fn tampilkan_menu(hwnd: Handle) {
        // SAFETY: tanpa argumen; hasil diperiksa null.
        #[allow(unsafe_code)]
        let menu = unsafe { CreatePopupMenu() };
        if menu.is_null() {
            return;
        }
        let teks = lebar_nol("Buka panel SEMAR");
        // SAFETY: menu sah dari CreatePopupMenu; teks ber-NUL hidup
        // selama panggilan.
        #[allow(unsafe_code)]
        unsafe {
            AppendMenuW(menu, MF_STRING, MENU_BUKA_PANEL, teks.as_ptr());
        }
        let mut titik = Point { x: 0, y: 0 };
        // SAFETY: penunjuk keluar lokal.
        #[allow(unsafe_code)]
        unsafe {
            GetCursorPos(&mut titik);
        }
        // SAFETY: hwnd jendela tray milik thread ini; perlu supaya
        // menu tertutup benar saat klik di luar menu.
        #[allow(unsafe_code)]
        unsafe {
            SetForegroundWindow(hwnd);
        }
        // SAFETY: menu/hwmd sah; TPM_RETURNCMD mengembalikan id
        // pilihan langsung, tanpa pesan WM_COMMAND terpisah.
        #[allow(unsafe_code)]
        let pilihan = unsafe {
            TrackPopupMenu(
                menu,
                TPM_RIGHTBUTTON | TPM_RETURNCMD,
                titik.x,
                titik.y,
                0,
                hwnd,
                std::ptr::null(),
            )
        };
        // SAFETY: menu dibuat di fungsi ini, dihancurkan sekali.
        #[allow(unsafe_code)]
        unsafe {
            DestroyMenu(menu);
        }
        if pilihan as usize == MENU_BUKA_PANEL {
            panggil_callback();
        }
    }

    extern "system" fn wnd_proc(hwnd: Handle, msg: u32, w_param: usize, l_param: isize) -> isize {
        match msg {
            WM_TRAYICON => {
                match l_param as u32 {
                    WM_LBUTTONUP | WM_LBUTTONDBLCLK => panggil_callback(),
                    WM_RBUTTONUP => tampilkan_menu(hwnd),
                    _ => {}
                }
                0
            }
            WM_HOTKEY if w_param == HOTKEY_ID as usize => {
                panggil_callback();
                0
            }
            WM_COMMAND if (w_param & 0xffff) == MENU_BUKA_PANEL => {
                panggil_callback();
                0
            }
            WM_CLOSE => {
                // SAFETY: hwnd jendela tray milik thread ini.
                #[allow(unsafe_code)]
                unsafe {
                    DestroyWindow(hwnd);
                }
                0
            }
            WM_DESTROY => {
                // SAFETY: tanpa penunjuk; mengakhiri loop pesan
                // thread tray ini saja.
                #[allow(unsafe_code)]
                unsafe {
                    PostQuitMessage(0);
                }
                0
            }
            _ => {
                // SAFETY: argumen persis dari Windows untuk
                // jendela ini; diteruskan ke prosedur bawaan.
                #[allow(unsafe_code)]
                unsafe {
                    DefWindowProcW(hwnd, msg, w_param, l_param)
                }
            }
        }
    }

    pub fn tutup(hwnd: usize) {
        if hwnd == 0 {
            return;
        }
        // SAFETY: hwnd jendela tray yang dibuat thread tray;
        // PostMessage aman dari thread mana pun.
        #[allow(unsafe_code)]
        unsafe {
            PostMessageW(hwnd as Handle, WM_CLOSE, 0, 0);
        }
    }

    pub fn mulai(callback: Arc<dyn Fn() + Send + Sync>) -> Result<TrayHandle, String> {
        {
            let mut slot = callback_slot().lock().unwrap_or_else(|e| e.into_inner());
            if slot.is_some() {
                return Err("tray SEMAR sudah berjalan".to_string());
            }
            *slot = Some(callback);
        }
        let (kirim, terima) = std::sync::mpsc::sync_channel::<Result<(usize, bool), String>>(1);
        let thread = std::thread::Builder::new()
            .name("semar-tray".to_string())
            .spawn(move || loop_tray(kirim))
            .map_err(|e| {
                *callback_slot().lock().unwrap_or_else(|e| e.into_inner()) = None;
                format!("thread tray gagal dimulai: {e}")
            })?;
        match terima.recv() {
            Ok(Ok((hwnd, hotkey_ok))) => Ok(TrayHandle {
                hwnd,
                thread: Some(thread),
                hotkey_ok,
            }),
            Ok(Err(alasan)) => {
                let _ = thread.join();
                Err(alasan)
            }
            Err(_) => {
                let _ = thread.join();
                Err("thread tray berhenti sebelum siap".to_string())
            }
        }
    }

    fn loop_tray(kirim: std::sync::mpsc::SyncSender<Result<(usize, bool), String>>) {
        // SAFETY: nama null = modul proses ini.
        #[allow(unsafe_code)]
        let instance = unsafe { GetModuleHandleW(std::ptr::null()) };
        let nama_kelas = lebar_nol("SemarTrayWindow");
        let kelas = WndClassExW {
            cb_size: std::mem::size_of::<WndClassExW>() as u32,
            style: 0,
            wnd_proc: Some(wnd_proc),
            cls_extra: 0,
            wnd_extra: 0,
            instance,
            icon: std::ptr::null_mut(),
            cursor: std::ptr::null_mut(),
            background: std::ptr::null_mut(),
            menu_name: std::ptr::null(),
            class_name: nama_kelas.as_ptr(),
            icon_sm: std::ptr::null_mut(),
        };
        // SAFETY: kelas hidup selama panggilan, nama ber-NUL,
        // wnd_proc fungsi kita sendiri.
        #[allow(unsafe_code)]
        let terdaftar = unsafe { RegisterClassExW(&kelas) };
        if terdaftar == 0 {
            let _ = kirim.send(Err(
                "kelas jendela tray gagal didaftarkan di Windows".to_string()
            ));
            bersihkan_callback();
            return;
        }
        let nama_jendela = lebar_nol("SEMAR");
        // SAFETY: kelas baru terdaftar di proses ini; jendela
        // popup tersembunyi (tidak pernah ditampilkan).
        #[allow(unsafe_code)]
        let hwnd = unsafe {
            CreateWindowExW(
                0,
                nama_kelas.as_ptr(),
                nama_jendela.as_ptr(),
                WS_POPUP,
                0,
                0,
                0,
                0,
                std::ptr::null_mut(),
                std::ptr::null_mut(),
                instance,
                std::ptr::null_mut(),
            )
        };
        if hwnd.is_null() {
            let _ = kirim.send(Err("jendela tray gagal dibuat di Windows".to_string()));
            // SAFETY: kelas milik proses ini, belum ada jendela.
            #[allow(unsafe_code)]
            unsafe {
                UnregisterClassW(nama_kelas.as_ptr(), instance);
            }
            bersihkan_callback();
            return;
        }
        // SAFETY: ikon stok sistem (IDI_APPLICATION); instance null.
        #[allow(unsafe_code)]
        let icon = unsafe { LoadIconW(std::ptr::null_mut(), IDI_APPLICATION as *const u16) };
        let mut data = data_ikon(hwnd, icon);
        // SAFETY: data terisi penuh dengan hwnd jendela tray ini;
        // NIM_ADD memasang ikon ke area notifikasi.
        #[allow(unsafe_code)]
        let ikon_ok = unsafe { Shell_NotifyIconW(NIM_ADD, &mut data) };
        if ikon_ok == 0 {
            let _ = kirim.send(Err(
                "ikon tray gagal dipasang (Shell_NotifyIconW menolak)".to_string()
            ));
            // SAFETY: hwnd milik thread ini, dihancurkan sekali.
            #[allow(unsafe_code)]
            unsafe {
                DestroyWindow(hwnd);
            }
            // SAFETY: kelas proses ini, jendelanya sudah hancur.
            #[allow(unsafe_code)]
            unsafe {
                UnregisterClassW(nama_kelas.as_ptr(), instance);
            }
            bersihkan_callback();
            return;
        }
        // SAFETY: hwnd jendela tray ini; hotkey Ctrl+Alt+S tanpa
        // pengulangan otomatis. Gagal = sudah dipakai aplikasi
        // lain, dilaporkan lewat hotkey_ok, tray tetap jalan.
        #[allow(unsafe_code)]
        let hotkey_ok =
            unsafe { RegisterHotKey(hwnd, HOTKEY_ID, MOD_CONTROL | MOD_ALT | MOD_NOREPEAT, VK_S) }
                != 0;
        let _ = kirim.send(Ok((hwnd as usize, hotkey_ok)));
        loop {
            let mut msg = Msg {
                hwnd: std::ptr::null_mut(),
                message: 0,
                w_param: 0,
                l_param: 0,
                time: 0,
                pt_x: 0,
                pt_y: 0,
                _private: 0,
            };
            // SAFETY: msg hidup; hwnd null = semua pesan thread ini.
            #[allow(unsafe_code)]
            let hasil = unsafe { GetMessageW(&mut msg, std::ptr::null_mut(), 0, 0) };
            if hasil <= 0 {
                break; // WM_QUIT atau galat: berhenti jujur.
            }
            // SAFETY: msg persis hasil GetMessageW di atas.
            #[allow(unsafe_code)]
            unsafe {
                TranslateMessage(&msg);
            }
            // SAFETY: msg persis hasil GetMessageW di atas.
            #[allow(unsafe_code)]
            unsafe {
                DispatchMessageW(&msg);
            }
        }
        if hotkey_ok {
            // SAFETY: hotkey yang sama yang didaftarkan di atas.
            #[allow(unsafe_code)]
            unsafe {
                UnregisterHotKey(hwnd, HOTKEY_ID);
            }
        }
        let mut data = data_ikon(hwnd, icon);
        // SAFETY: data menunjuk ikon tray yang dipasang di atas;
        // NIM_DELETE menghapusnya dari area notifikasi.
        #[allow(unsafe_code)]
        unsafe {
            Shell_NotifyIconW(NIM_DELETE, &mut data);
        }
        // SAFETY: memeriksa hwnd tray ini masih jendela sah
        // sebelum dihancurkan (jalur WM_CLOSE sudah menghancurkan).
        #[allow(unsafe_code)]
        let masih_jendela = unsafe { IsWindow(hwnd) };
        if masih_jendela != 0 {
            // SAFETY: hwnd milik thread ini dan masih sah.
            #[allow(unsafe_code)]
            unsafe {
                DestroyWindow(hwnd);
            }
        }
        // SAFETY: kelas proses ini, jendelanya sudah hancur.
        #[allow(unsafe_code)]
        unsafe {
            UnregisterClassW(nama_kelas.as_ptr(), instance);
        }
        bersihkan_callback();
    }

    fn bersihkan_callback() {
        *callback_slot().lock().unwrap_or_else(|e| e.into_inner()) = None;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn label_hotkey_jelas() {
        assert_eq!(HOTKEY_LABEL, "Ctrl+Alt+S");
    }

    #[cfg(not(windows))]
    #[test]
    fn luar_windows_gagal_jujur_tidak_crash() {
        let hasil = mulai_tray(Arc::new(|| {}));
        assert!(hasil.is_err());
    }
}
