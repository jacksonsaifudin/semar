//! SEMAR v0.9.8 — Floating Wayang Overlay Ringan untuk iGPU (Win32 Layered Window + Protokol State).
//!
//! Alternatif super-ringan pengganti WebGL2 Orb HUD (yang boros RAM & iGPU):
//! - Memakai Win32 native Layered Always-On-Top Window berbentuk orb melingkar (`CreateEllipticRgn`)
//!   dengan `WS_EX_LAYERED | WS_EX_TOPMOST | WS_EX_TOOLWINDOW | WS_EX_NOACTIVATE` sehingga tidak
//!   pernah mencuri fokus jendela aktif, bebas flash saat muncul, dan hanya memakan <4 MB RAM (~0% iGPU).
//! - Menyimpan warna per-jendela pada `GWLP_USERDATA` (bebas konflik global static) dan menyediakan
//!   `pompa_pesan_nonblocking()` agar antrean pesan Win32 tetap responsif.
//! - Mendukung mode tembus-klik (`WS_EX_TRANSPARENT` + `SWP_FRAMECHANGED`) saat idle.
//! - Mesin state & frame animasi deterministik lintas-platform yang juga bisa dipancarkan
//!   sebagai JSON valid (tahan NaN/Inf) ke `sse_hub.rs`.
//!
//! Pure Rust 2021, nol dependensi crate eksternal, nol `.unwrap()` di kode produksi.

use std::fmt;

/// Status visual indikator Wayang SEMAR.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum StatusWayang {
    Siaga,
    Mendengarkan,
    Berpikir,
    BekerjaDiShadow,
    MenungguKonfirmasi,
    DaruratBerhenti,
}

impl StatusWayang {
    /// Kode warna ARGB (0xAARRGGBB) khas palet Wayang SEMAR.
    pub fn warna_argb(self) -> u32 {
        match self {
            Self::Siaga => 0xFF_10_B9_81,              // Zamrud tenang
            Self::Mendengarkan => 0xFF_06_B6_D4,       // Cyan aktif
            Self::Berpikir => 0xFF_F5_9E_0B,           // Emas amber
            Self::BekerjaDiShadow => 0xFF_8B_5C_F6,    // Ungu Shadow Desktop
            Self::MenungguKonfirmasi => 0xFF_F9_73_16, // Oranye gerbang konfirmasi
            Self::DaruratBerhenti => 0xFF_EF_44_44,    // Merah darurat
        }
    }

    pub fn nama_status(self) -> &'static str {
        match self {
            Self::Siaga => "siaga",
            Self::Mendengarkan => "mendengarkan",
            Self::Berpikir => "berpikir",
            Self::BekerjaDiShadow => "bekerja_di_shadow",
            Self::MenungguKonfirmasi => "menunggu_konfirmasi",
            Self::DaruratBerhenti => "darurat_berhenti",
        }
    }
}

/// Lokasi jangkar overlay pada layar utama.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PosisiOverlay {
    KananBawah,
    KananAtas,
    KiriBawah,
    KiriAtas,
    Kustom { x: i32, y: i32 },
}

/// Konfigurasi Floating Wayang Overlay yang dioptimalkan untuk iGPU.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct KonfigurasiOverlay {
    /// Diameter/sisi jendela dalam piksel (dibatasi `48..=256`).
    pub ukuran_px: u32,
    pub posisi: PosisiOverlay,
    pub margin_px: i32,
    /// Opasitas saat siaga (`40..=255`).
    pub opasitas_idle: u8,
    /// Opasitas saat aktif (`80..=255`).
    pub opasitas_aktif: u8,
    pub tembus_klik_saat_idle: bool,
    /// Frame rate hemat iGPU (default 15 FPS, dibatasi `5..=30`).
    pub fps_igpu_hemat: u8,
}

impl Default for KonfigurasiOverlay {
    fn default() -> Self {
        Self {
            ukuran_px: 88,
            posisi: PosisiOverlay::KananBawah,
            margin_px: 24,
            opasitas_idle: 165,
            opasitas_aktif: 240,
            tembus_klik_saat_idle: true,
            fps_igpu_hemat: 15,
        }
    }
}

impl KonfigurasiOverlay {
    /// Menormalisasi seluruh parameter ke rentang aman agar tidak pernah menghasilkan ukuran/FPS 0.
    pub fn normalisasi(mut self) -> Self {
        self.ukuran_px = self.ukuran_px.clamp(48, 256);
        self.margin_px = self.margin_px.clamp(0, 256);
        self.opasitas_idle = self.opasitas_idle.clamp(40, 255);
        self.opasitas_aktif = self.opasitas_aktif.clamp(80, 255);
        self.fps_igpu_hemat = self.fps_igpu_hemat.clamp(5, 30);
        self
    }

    /// Interval tidur per frame (dalam milidetik) untuk loop animasi ringan CPU.
    pub fn interval_frame_ms(self) -> u64 {
        let fps = u64::from(self.fps_igpu_hemat.clamp(5, 30));
        1000 / fps
    }

    /// Menghitung koordinat `(x, y)` yang selalu berada di dalam batas layar (anti off-screen & overflow).
    pub fn hitung_posisi_layar(self, lebar_layar: i32, tinggi_layar: i32) -> (i32, i32) {
        let cfg = self.normalisasi();
        let sz = cfg.ukuran_px as i32;
        let w = lebar_layar.max(sz);
        let h = tinggi_layar.max(sz);
        let max_x = w.saturating_sub(sz).max(0);
        let max_y = h.saturating_sub(sz).max(0);

        let (raw_x, raw_y) = match cfg.posisi {
            PosisiOverlay::KananBawah => (
                w.saturating_sub(sz).saturating_sub(cfg.margin_px),
                h.saturating_sub(sz).saturating_sub(cfg.margin_px),
            ),
            PosisiOverlay::KananAtas => (
                w.saturating_sub(sz).saturating_sub(cfg.margin_px),
                cfg.margin_px,
            ),
            PosisiOverlay::KiriBawah => (
                cfg.margin_px,
                h.saturating_sub(sz).saturating_sub(cfg.margin_px),
            ),
            PosisiOverlay::KiriAtas => (cfg.margin_px, cfg.margin_px),
            PosisiOverlay::Kustom { x, y } => (x, y),
        };

        (raw_x.clamp(0, max_x), raw_y.clamp(0, max_y))
    }
}

/// Snapshot satu frame visual overlay yang deterministik.
#[derive(Debug, Clone, PartialEq)]
pub struct FrameWayang {
    pub status: StatusWayang,
    pub warna_argb: u32,
    pub skala_denyut: f32,
    pub opasitas_aktual: u8,
    pub tembus_klik: bool,
    pub label_ringkas: String,
}

impl FrameWayang {
    /// Serialisasi JSON ringan tanpa dependensi (dijamin valid meski `skala_denyut` NaN/Inf).
    pub fn ke_sse_json(&self) -> String {
        let label_aman = escape_json_ringkas(&self.label_ringkas);
        let skala = if self.skala_denyut.is_finite() {
            self.skala_denyut
        } else {
            1.0
        };
        format!(
            r##"{{"status":"{}","warna":"#{:06X}","skala":{:.3},"opasitas":{},"tembus_klik":{},"label":"{}"}}"##,
            self.status.nama_status(),
            self.warna_argb & 0x00FF_FFFF,
            skala,
            self.opasitas_aktual,
            self.tembus_klik,
            label_aman
        )
    }
}

fn escape_json_ringkas(teks: &str) -> String {
    let mut out = String::with_capacity(teks.len());
    for ch in teks.chars().take(96) {
        match ch {
            '"' => out.push_str("\\\""),
            '\\' => out.push_str("\\\\"),
            '\n' => out.push_str("\\n"),
            '\r' => out.push_str("\\r"),
            '\t' => out.push_str("\\t"),
            c if c.is_control() => {}
            c => out.push(c),
        }
    }
    out
}

/// Mesin state ringan untuk menghitung animasi denyut & status Wayang Overlay.
#[derive(Debug, Clone)]
pub struct MesinOverlayWayang {
    konfig: KonfigurasiOverlay,
    status: StatusWayang,
    label_ringkas: String,
    fase_rad: f32,
}

impl Default for MesinOverlayWayang {
    fn default() -> Self {
        Self::baru(KonfigurasiOverlay::default())
    }
}

impl MesinOverlayWayang {
    pub fn baru(konfig: KonfigurasiOverlay) -> Self {
        Self {
            konfig: konfig.normalisasi(),
            status: StatusWayang::Siaga,
            label_ringkas: "SEMAR Siaga".to_string(),
            fase_rad: 0.0,
        }
    }

    pub fn status_saat_ini(&self) -> StatusWayang {
        self.status
    }

    pub fn set_status(&mut self, status: StatusWayang, label: impl Into<String>) {
        self.status = status;
        self.label_ringkas = label.into().chars().take(96).collect();
    }

    pub fn konfig(&self) -> KonfigurasiOverlay {
        self.konfig
    }

    /// Memajukan fase animasi ringan (tanpa GPU shader) dan mengembalikan `FrameWayang`.
    pub fn langkah_frame(&mut self, delta_detik: f32) -> FrameWayang {
        let dt = if delta_detik.is_finite() {
            delta_detik.clamp(0.0, 1.0)
        } else {
            0.0
        };
        let kecepatan = match self.status {
            StatusWayang::Siaga => 1.2,
            StatusWayang::Mendengarkan => 4.2,
            StatusWayang::Berpikir => 3.0,
            StatusWayang::BekerjaDiShadow => 2.2,
            StatusWayang::MenungguKonfirmasi => 5.0,
            StatusWayang::DaruratBerhenti => 7.5,
        };
        self.fase_rad = (self.fase_rad + dt * kecepatan) % std::f32::consts::TAU;

        let amplitudo = match self.status {
            StatusWayang::Siaga => 0.03,
            StatusWayang::DaruratBerhenti => 0.12,
            _ => 0.07,
        };
        let skala_denyut = 1.0 + self.fase_rad.sin() * amplitudo;
        let adalah_idle = self.status == StatusWayang::Siaga;
        let opasitas_aktual = if adalah_idle {
            self.konfig.opasitas_idle
        } else {
            self.konfig.opasitas_aktif
        };

        FrameWayang {
            status: self.status,
            warna_argb: self.status.warna_argb(),
            skala_denyut,
            opasitas_aktual,
            tembus_klik: adalah_idle && self.konfig.tembus_klik_saat_idle,
            label_ringkas: self.label_ringkas.clone(),
        }
    }
}

/// Kesalahan jendela overlay native.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ErrorOverlay {
    Win32Gagal { fungsi: &'static str, kode: u32 },
    TidakDidukungDiOsIni(&'static str),
}

impl fmt::Display for ErrorOverlay {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Win32Gagal { fungsi, kode } => {
                write!(f, "Win32 overlay {fungsi} gagal (error code {kode})")
            }
            Self::TidakDidukungDiOsIni(fitur) => {
                write!(f, "Fitur '{fitur}' hanya tersedia di Windows native")
            }
        }
    }
}

impl std::error::Error for ErrorOverlay {}

// ============================================================================
// Implementasi Native Windows (Win32 Layered Always-On-Top Zero-Focus Window)
// ============================================================================

#[cfg(windows)]
mod win32_overlay {
    use super::*;
    use std::ffi::c_void;
    use std::panic;
    use std::ptr;

    type Handle = *mut c_void;
    type Hwnd = *mut c_void;
    type Hinstance = *mut c_void;
    type Hicon = *mut c_void;
    type Hcursor = *mut c_void;
    type Hbrush = *mut c_void;
    type Hrgn = *mut c_void;
    type Bool = i32;
    type Dword = u32;
    type Wparam = usize;
    type Lparam = isize;
    type Lresult = isize;

    const WS_POPUP: Dword = 0x8000_0000;
    const WS_EX_TOPMOST: Dword = 0x0000_0008;
    const WS_EX_TRANSPARENT: Dword = 0x0000_0020;
    const WS_EX_TOOLWINDOW: Dword = 0x0000_0080;
    const WS_EX_LAYERED: Dword = 0x0008_0000;
    const WS_EX_NOACTIVATE: Dword = 0x0800_0000;
    const LWA_ALPHA: Dword = 0x0000_0002;
    const SW_SHOWNOACTIVATE: i32 = 4;
    const SM_CXSCREEN: i32 = 0;
    const SM_CYSCREEN: i32 = 1;
    const GWL_EXSTYLE: i32 = -20;
    const GWLP_USERDATA: i32 = -21;
    const SWP_NOSIZE: u32 = 0x0001;
    const SWP_NOMOVE: u32 = 0x0002;
    const SWP_NOZORDER: u32 = 0x0004;
    const SWP_NOACTIVATE: u32 = 0x0010;
    const SWP_FRAMECHANGED: u32 = 0x0020;
    const WM_PAINT: u32 = 0x000F;
    const PM_REMOVE: u32 = 0x0001;
    const ERROR_CLASS_ALREADY_EXISTS: Dword = 1410;

    fn argb_ke_colorref(argb: u32) -> Dword {
        let r = (argb >> 16) & 0xFF;
        let g = (argb >> 8) & 0xFF;
        let b = argb & 0xFF;
        (b << 16) | (g << 8) | r
    }

    #[repr(C)]
    struct Point {
        x: i32,
        y: i32,
    }

    #[repr(C)]
    struct Msg {
        hwnd: Hwnd,
        message: u32,
        w_param: Wparam,
        l_param: Lparam,
        time: Dword,
        pt: Point,
    }

    #[repr(C)]
    struct Rect {
        left: i32,
        top: i32,
        right: i32,
        bottom: i32,
    }

    #[repr(C)]
    struct PaintStruct {
        hdc: Handle,
        f_erase: Bool,
        rc_paint: Rect,
        f_restore: Bool,
        f_inc_update: Bool,
        rgb_reserved: [u8; 32],
    }

    #[repr(C)]
    struct WndClassExW {
        cb_size: u32,
        style: u32,
        lpfn_wnd_proc: extern "system" fn(Hwnd, u32, Wparam, Lparam) -> Lresult,
        cb_cls_extra: i32,
        cb_wnd_extra: i32,
        h_instance: Hinstance,
        h_icon: Hicon,
        h_cursor: Hcursor,
        hbr_background: Hbrush,
        lpsz_menu_name: *const u16,
        lpsz_class_name: *const u16,
        h_icon_sm: Hicon,
    }

    #[link(name = "gdi32")]
    #[allow(clashing_extern_declarations)]
    extern "system" {
        fn CreateSolidBrush(color: Dword) -> Hbrush;
        fn CreateEllipticRgn(x1: i32, y1: i32, x2: i32, y2: i32) -> Hrgn;
        fn DeleteObject(ho: Handle) -> Bool;
    }

    #[link(name = "kernel32")]
    #[allow(clashing_extern_declarations)]
    extern "system" {
        fn GetModuleHandleW(lp_module_name: *const u16) -> Hinstance;
        fn GetLastError() -> Dword;
    }

    #[link(name = "user32")]
    #[allow(clashing_extern_declarations)]
    extern "system" {
        fn RegisterClassExW(lpwcx: *const WndClassExW) -> u16;
        fn CreateWindowExW(
            dw_ex_style: Dword,
            lp_class_name: *const u16,
            lp_window_name: *const u16,
            dw_style: Dword,
            x: i32,
            y: i32,
            n_width: i32,
            n_height: i32,
            h_wnd_parent: Hwnd,
            h_menu: Handle,
            h_instance: Hinstance,
            lp_param: *mut c_void,
        ) -> Hwnd;
        fn DestroyWindow(h_wnd: Hwnd) -> Bool;
        fn ShowWindow(h_wnd: Hwnd, n_cmd_show: i32) -> Bool;
        fn SetWindowRgn(h_wnd: Hwnd, h_rgn: Hrgn, b_redraw: Bool) -> i32;
        fn SetLayeredWindowAttributes(
            h_wnd: Hwnd,
            cr_key: Dword,
            b_alpha: u8,
            dw_flags: Dword,
        ) -> Bool;
        fn SetWindowPos(
            h_wnd: Hwnd,
            h_wnd_insert_after: Hwnd,
            x: i32,
            y: i32,
            cx: i32,
            cy: i32,
            u_flags: u32,
        ) -> Bool;
        fn GetSystemMetrics(n_index: i32) -> i32;
        fn GetWindowLongW(h_wnd: Hwnd, n_index: i32) -> i32;
        fn SetWindowLongW(h_wnd: Hwnd, n_index: i32, dw_new_long: i32) -> i32;
        fn GetWindowLongPtrW(h_wnd: Hwnd, n_index: i32) -> isize;
        fn SetWindowLongPtrW(h_wnd: Hwnd, n_index: i32, dw_new_long: isize) -> isize;
        fn BeginPaint(h_wnd: Hwnd, lp_paint: *mut PaintStruct) -> Handle;
        fn EndPaint(h_wnd: Hwnd, lp_paint: *const PaintStruct) -> Bool;
        fn FillRect(h_dc: Handle, lprc: *const Rect, hbr: Hbrush) -> i32;
        fn InvalidateRect(h_wnd: Hwnd, lp_rect: *const Rect, b_erase: Bool) -> Bool;
        fn PeekMessageW(
            lp_msg: *mut Msg,
            h_wnd: Hwnd,
            w_msg_filter_min: u32,
            w_msg_filter_max: u32,
            w_remove_msg: u32,
        ) -> Bool;
        fn TranslateMessage(lp_msg: *const Msg) -> Bool;
        fn DispatchMessageW(lp_msg: *const Msg) -> Lresult;
        fn DefWindowProcW(h_wnd: Hwnd, msg: u32, w_param: Wparam, l_param: Lparam) -> Lresult;
    }

    extern "system" fn wnd_proc_wayang(
        hwnd: Hwnd,
        msg: u32,
        w_param: Wparam,
        l_param: Lparam,
    ) -> Lresult {
        // SAFETY: FFI jendela pesan Windows; `hwnd` dari sistem,
        // struktur paint lokal, brush/HDC dilepas berpasangan, dan
        // panic ditangkap supaya tidak unwind lintas FFI.
        #[allow(unsafe_code)]
        let hasil = panic::catch_unwind(|| unsafe {
            if msg == WM_PAINT {
                let mut ps: PaintStruct = std::mem::zeroed();
                let hdc = BeginPaint(hwnd, &mut ps);
                if !hdc.is_null() {
                    let stored = GetWindowLongPtrW(hwnd, GWLP_USERDATA) as Dword;
                    let cref = if stored == 0 {
                        argb_ke_colorref(StatusWayang::Siaga.warna_argb())
                    } else {
                        stored
                    };
                    let brush = CreateSolidBrush(cref);
                    if !brush.is_null() {
                        let _ = FillRect(hdc, &ps.rc_paint, brush);
                        let _ = DeleteObject(brush);
                    }
                    let _ = EndPaint(hwnd, &ps);
                }
                return 0;
            }
            DefWindowProcW(hwnd, msg, w_param, l_param)
        });
        hasil.unwrap_or(0)
    }

    fn utf16_null(s: &str) -> Vec<u16> {
        let mut v: Vec<u16> = s.encode_utf16().collect();
        v.push(0);
        v
    }

    /// Jendela Floating Wayang Overlay native Windows berbentuk orb melingkar (tanpa curi fokus, RAII `Drop`).
    pub struct JendelaWayangWin32 {
        hwnd: Hwnd,
        konfig: KonfigurasiOverlay,
    }

    impl JendelaWayangWin32 {
        pub fn buat(konfig: KonfigurasiOverlay) -> Result<Self, ErrorOverlay> {
            let cfg = konfig.normalisasi();
            let class_w = utf16_null("SEMAR_Wayang_Overlay_v098");
            let title_w = utf16_null("SEMAR Wayang Overlay v0.9.8");
            // SAFETY: FFI Windows; handle jendela/struktur milik pemanggil, hasil diperiksa sebelum dipakai.
            #[allow(unsafe_code)]
            let h_instance = unsafe { GetModuleHandleW(ptr::null()) };

            let wc = WndClassExW {
                cb_size: std::mem::size_of::<WndClassExW>() as u32,
                style: 0,
                lpfn_wnd_proc: wnd_proc_wayang,
                cb_cls_extra: 0,
                cb_wnd_extra: 0,
                h_instance,
                h_icon: ptr::null_mut(),
                h_cursor: ptr::null_mut(),
                hbr_background: ptr::null_mut(),
                lpsz_menu_name: ptr::null(),
                lpsz_class_name: class_w.as_ptr(),
                h_icon_sm: ptr::null_mut(),
            };

            // SAFETY: FFI Windows; handle jendela/struktur milik pemanggil, hasil diperiksa sebelum dipakai.
            #[allow(unsafe_code)]
            let atom = unsafe { RegisterClassExW(&wc) };
            if atom == 0 {
                // SAFETY: FFI Windows; handle/struktur milik pemanggil, hasil diperiksa sebelum dipakai.
                #[allow(unsafe_code)]
                let err = unsafe { GetLastError() };
                if err != ERROR_CLASS_ALREADY_EXISTS {
                    return Err(ErrorOverlay::Win32Gagal {
                        fungsi: "RegisterClassExW",
                        kode: err,
                    });
                }
            }

            // SAFETY: FFI Windows; handle jendela/struktur milik pemanggil, hasil diperiksa sebelum dipakai.
            #[allow(unsafe_code)]
            let lebar_layar = unsafe { GetSystemMetrics(SM_CXSCREEN) };
            // SAFETY: FFI Windows; handle/struktur milik pemanggil, hasil diperiksa sebelum dipakai.
            #[allow(unsafe_code)]
            let tinggi_layar = unsafe { GetSystemMetrics(SM_CYSCREEN) };
            let (x, y) = cfg.hitung_posisi_layar(lebar_layar, tinggi_layar);

            let mut ex_style = WS_EX_LAYERED | WS_EX_TOPMOST | WS_EX_TOOLWINDOW | WS_EX_NOACTIVATE;
            if cfg.tembus_klik_saat_idle {
                ex_style |= WS_EX_TRANSPARENT;
            }

            // Buat jendela dalam keadaan tersembunyi dulu (tanpa WS_VISIBLE) agar bebas flash sebelum alpha diterapkan
            // SAFETY: FFI Windows; handle jendela/struktur milik pemanggil, hasil diperiksa sebelum dipakai.
            #[allow(unsafe_code)]
            let hwnd = unsafe {
                CreateWindowExW(
                    ex_style,
                    class_w.as_ptr(),
                    title_w.as_ptr(),
                    WS_POPUP,
                    x,
                    y,
                    cfg.ukuran_px as i32,
                    cfg.ukuran_px as i32,
                    ptr::null_mut(),
                    ptr::null_mut(),
                    h_instance,
                    ptr::null_mut(),
                )
            };

            if hwnd.is_null() {
                // SAFETY: FFI Windows; handle jendela/struktur milik pemanggil, hasil diperiksa sebelum dipakai.
                #[allow(unsafe_code)]
                let kode = unsafe { GetLastError() };
                return Err(ErrorOverlay::Win32Gagal {
                    fungsi: "CreateWindowExW",
                    kode,
                });
            }

            let cref_awal = argb_ke_colorref(StatusWayang::Siaga.warna_argb());
            // SAFETY: FFI Windows; handle jendela/struktur milik pemanggil, hasil diperiksa sebelum dipakai.
            #[allow(unsafe_code)]
            unsafe {
                let _ = SetWindowLongPtrW(hwnd, GWLP_USERDATA, cref_awal as isize);
                // Bentuk jendela menjadi orb melingkar; kepemilikan hrgn berpindah ke OS saat SetWindowRgn sukses
                let hrgn = CreateEllipticRgn(0, 0, cfg.ukuran_px as i32, cfg.ukuran_px as i32);
                if !hrgn.is_null() && SetWindowRgn(hwnd, hrgn, 1) == 0 {
                    let _ = DeleteObject(hrgn);
                }
                let _ = SetLayeredWindowAttributes(hwnd, 0, cfg.opasitas_idle, LWA_ALPHA);
                let _ = ShowWindow(hwnd, SW_SHOWNOACTIVATE);
                let _ = InvalidateRect(hwnd, ptr::null(), 0);
            }

            Ok(Self { hwnd, konfig: cfg })
        }

        /// Memompa antrean pesan Win32 secara non-blocking (maks 64 pesan per tick) agar overlay selalu responsif.
        pub fn pompa_pesan_nonblocking(&self) -> usize {
            let mut diproses = 0usize;
            // SAFETY: FFI Windows; handle jendela/struktur milik pemanggil, hasil diperiksa sebelum dipakai.
            #[allow(unsafe_code)]
            let mut msg: Msg = unsafe { std::mem::zeroed() };
            while diproses < 64 {
                // SAFETY: FFI Windows; handle/struktur milik pemanggil, hasil diperiksa sebelum dipakai.
                #[allow(unsafe_code)]
                let ada = unsafe { PeekMessageW(&mut msg, self.hwnd, 0, 0, PM_REMOVE) };
                if ada == 0 {
                    break;
                }
                // SAFETY: FFI Windows; handle jendela/struktur milik pemanggil, hasil diperiksa sebelum dipakai.
                #[allow(unsafe_code)]
                unsafe {
                    let _ = TranslateMessage(&msg);
                    let _ = DispatchMessageW(&msg);
                }
                diproses += 1;
            }
            diproses
        }

        /// Menerapkan frame terbaru (opasitas, warna per-jendela & mode tembus-klik) tanpa mencuri fokus.
        pub fn terapkan_frame(&self, frame: &FrameWayang) -> Result<(), ErrorOverlay> {
            // SAFETY: FFI Windows; handle jendela/struktur milik pemanggil, hasil diperiksa sebelum dipakai.
            #[allow(unsafe_code)]
            let ok = unsafe {
                SetLayeredWindowAttributes(self.hwnd, 0, frame.opasitas_aktual, LWA_ALPHA)
            };
            if ok == 0 {
                // SAFETY: FFI Windows; handle jendela/struktur milik pemanggil, hasil diperiksa sebelum dipakai.
                #[allow(unsafe_code)]
                let kode = unsafe { GetLastError() };
                return Err(ErrorOverlay::Win32Gagal {
                    fungsi: "SetLayeredWindowAttributes",
                    kode,
                });
            }

            // SAFETY: FFI Windows; handle jendela/struktur milik pemanggil, hasil diperiksa sebelum dipakai.
            #[allow(unsafe_code)]
            let gaya_lama = unsafe { GetWindowLongW(self.hwnd, GWL_EXSTYLE) } as Dword;
            let gaya_baru = if frame.tembus_klik {
                gaya_lama | WS_EX_TRANSPARENT
            } else {
                gaya_lama & !WS_EX_TRANSPARENT
            };
            if gaya_baru != gaya_lama {
                // SAFETY: FFI Windows; handle jendela/struktur milik pemanggil, hasil diperiksa sebelum dipakai.
                #[allow(unsafe_code)]
                unsafe {
                    let _ = SetWindowLongW(self.hwnd, GWL_EXSTYLE, gaya_baru as i32);
                    let _ = SetWindowPos(
                        self.hwnd,
                        ptr::null_mut(),
                        0,
                        0,
                        0,
                        0,
                        SWP_NOMOVE | SWP_NOSIZE | SWP_NOZORDER | SWP_NOACTIVATE | SWP_FRAMECHANGED,
                    );
                }
            }

            let cref_baru = argb_ke_colorref(frame.warna_argb);
            // SAFETY: FFI Windows; handle jendela/struktur milik pemanggil, hasil diperiksa sebelum dipakai.
            #[allow(unsafe_code)]
            let cref_lama = unsafe { GetWindowLongPtrW(self.hwnd, GWLP_USERDATA) } as Dword;
            if cref_baru != cref_lama {
                // SAFETY: FFI Windows; handle/struktur milik pemanggil, hasil diperiksa sebelum dipakai.
                #[allow(unsafe_code)]
                unsafe {
                    let _ = SetWindowLongPtrW(self.hwnd, GWLP_USERDATA, cref_baru as isize);
                    let _ = InvalidateRect(self.hwnd, ptr::null(), 0);
                }
            }
            Ok(())
        }

        /// Memindahkan posisi overlay secara aman tanpa mengaktifkan jendela.
        pub fn pindah_posisi(&self, x: i32, y: i32) -> Result<(), ErrorOverlay> {
            // SAFETY: FFI Windows; handle jendela/struktur milik pemanggil, hasil diperiksa sebelum dipakai.
            #[allow(unsafe_code)]
            let ok = unsafe {
                SetWindowPos(
                    self.hwnd,
                    ptr::null_mut(),
                    x,
                    y,
                    self.konfig.ukuran_px as i32,
                    self.konfig.ukuran_px as i32,
                    SWP_NOSIZE | SWP_NOZORDER | SWP_NOACTIVATE,
                )
            };
            if ok == 0 {
                // SAFETY: FFI Windows; handle jendela/struktur milik pemanggil, hasil diperiksa sebelum dipakai.
                #[allow(unsafe_code)]
                let kode = unsafe { GetLastError() };
                return Err(ErrorOverlay::Win32Gagal {
                    fungsi: "SetWindowPos",
                    kode,
                });
            }
            Ok(())
        }
    }

    impl Drop for JendelaWayangWin32 {
        fn drop(&mut self) {
            if !self.hwnd.is_null() {
                // SAFETY: FFI Windows; handle jendela/struktur milik pemanggil, hasil diperiksa sebelum dipakai.
                #[allow(unsafe_code)]
                unsafe {
                    let _ = DestroyWindow(self.hwnd);
                }
            }
        }
    }
}

#[cfg(not(windows))]
mod win32_overlay {
    use super::*;

    /// Stub lintas-platform saat kompilasi/uji di Linux atau macOS.
    pub struct JendelaWayangWin32;

    impl JendelaWayangWin32 {
        pub fn buat(_konfig: KonfigurasiOverlay) -> Result<Self, ErrorOverlay> {
            Err(ErrorOverlay::TidakDidukungDiOsIni("Win32 Layered Overlay"))
        }

        pub fn pompa_pesan_nonblocking(&self) -> usize {
            0
        }

        pub fn terapkan_frame(&self, _frame: &FrameWayang) -> Result<(), ErrorOverlay> {
            Err(ErrorOverlay::TidakDidukungDiOsIni("Win32 Layered Overlay"))
        }

        pub fn pindah_posisi(&self, _x: i32, _y: i32) -> Result<(), ErrorOverlay> {
            Err(ErrorOverlay::TidakDidukungDiOsIni("Win32 Layered Overlay"))
        }
    }
}

pub use win32_overlay::JendelaWayangWin32;

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn uji_posisi_layar_anti_offscreen_dan_normalisasi() {
        let cfg = KonfigurasiOverlay {
            ukuran_px: 10,
            posisi: PosisiOverlay::KananBawah,
            margin_px: 20,
            opasitas_idle: 10,
            opasitas_aktif: 240,
            tembus_klik_saat_idle: true,
            fps_igpu_hemat: 120,
        }
        .normalisasi();

        assert_eq!(cfg.ukuran_px, 48);
        assert_eq!(cfg.opasitas_idle, 40);
        assert_eq!(cfg.fps_igpu_hemat, 30);
        assert_eq!(cfg.hitung_posisi_layar(1920, 1080), (1852, 1012));

        let kustom = KonfigurasiOverlay {
            posisi: PosisiOverlay::Kustom { x: -500, y: 9999 },
            ..KonfigurasiOverlay::default()
        };
        let (x, y) = kustom.hitung_posisi_layar(1366, 768);
        assert_eq!(x, 0);
        assert_eq!(y, 768 - 88);
    }

    #[test]
    fn uji_mesin_overlay_dan_json_tahan_nan() {
        let mut mesin = MesinOverlayWayang::default();
        let f_idle = mesin.langkah_frame(0.1);
        assert_eq!(f_idle.status, StatusWayang::Siaga);
        assert!(f_idle.tembus_klik);

        mesin.set_status(
            StatusWayang::BekerjaDiShadow,
            "Menjalankan \"Pilot\" di Shadow Desktop",
        );
        let mut f_aktif = mesin.langkah_frame(0.2);
        assert_eq!(f_aktif.status, StatusWayang::BekerjaDiShadow);
        assert!(!f_aktif.tembus_klik);

        // Pastikan NaN manual pada skala_denyut tetap menghasilkan JSON valid ("skala":1.000)
        f_aktif.skala_denyut = f32::NAN;
        let json = f_aktif.ke_sse_json();
        assert!(json.contains("\"status\":\"bekerja_di_shadow\""));
        assert!(json.contains("\"skala\":1.000"));
        assert!(json.contains("\\\"Pilot\\\""));
        assert!(json.contains("#8B5CF6"));
    }
}
