//! Capture layar DXGI Desktop Duplication (Windows, v0.9.6)
//! dengan fallback GDI jujur.
//!
//! DXGI memberi sinyal frame berubah beserta dirty rects
//! native dari OS (`GetFrameDirtyRects`), jadi pilot tidak
//! perlu polling salin layar penuh: `AcquireNextFrame`
//! menunggu perubahan, piksel dibaca lewat staging texture
//! D3D11 (`CopyResource` + `Map`), dan hanya wilayah kotor
//! yang diteruskan ke crop VLM. Semua FFI COM terisolasi di
//! berkas ini, per-statement, berkomentar SAFETY, terdaftar
//! di inventaris unsafe SECURITY.md.
//!
//! Fallback ke GDI (`visual2::capture_screen`, BitBlt layar
//! virtual) terjadi jujur saat DXGI tidak tersedia: RDP,
//! lock/secure desktop, driver lama, rotasi layar bukan
//! identitas, atau `DXGI_ERROR_ACCESS_LOST` yang gagal dibuat
//! ulang. Sumber capture selalu dilaporkan apa adanya
//! ("dxgi"/"gdi"), tidak pernah diklaim DXGI bila GDI.
//!
//! Batas jujur: satu output yang diduplikasi — output
//! primer (desktop_coordinates memuat (0,0)) berrotasi
//! identitas dipilih dari semua output terpasang; monitor
//! lain tidak ikut frame DXGI, target di sana memakai jalur
//! pola UIA/DOM atau fallback GDI layar virtual utuh
//! (origin negatif sah). Duplikasi semua output + komposit
//! ditunda sampai terbukti perlu. Belum teruji di laptop
//! pemilik sampai benchmark nyata dijalankan di sana.

use std::time::Instant;

use crate::pilot_runtime::TangkapanPilot;
use crate::visual2::Rect2;

/// Sesi capture pilot: pegangan duplikasi DXGI dipertahankan
/// antar iterasi (membuat ulang tiap frame membuang manfaat
/// dirty-rect), frame terakhir disimpan untuk timeout.
/// Satu output terpasang hasil enumerasi DXGI (diagnostik
/// status multi-monitor; tanpa nama perangkat).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct OutputCapture {
    pub origin_x: i32,
    pub origin_y: i32,
    pub lebar: u32,
    pub tinggi: u32,
    pub rotasi: u32,
    pub primer: bool,
}

/// Pilih output duplikasi dari calon terpasang
/// (left, top, right, bottom, rotasi): HANYA primer
/// (memuat (0,0)) berrotasi identitas. Tanpa primer
/// identitas tidak ada pilihan diam-diam ke monitor lain:
/// pemanggil jatuh ke fallback GDI yang dilabeli apa
/// adanya / di-crop ke primer, bukan frame monitor lain
/// yang mengaku primer.
pub fn pilih_output(calon: &[(i32, i32, i32, i32, u32)]) -> Option<usize> {
    const ROTASI_IDENTITAS: u32 = 1;
    calon.iter().position(|c| {
        c.4 == ROTASI_IDENTITAS && c.0 <= 0 && 0 < c.2 && c.1 <= 0 && 0 < c.3
    })
}

/// Sumber + origin + geometri nyata satu tangkapan, untuk
/// label yang mengikuti sumbernya. `primer` hanya benar
/// bila gambar persis mulai di origin (0,0) monitor primer
/// (frame GDI layar virtual ber-origin negatif memuat
/// monitor lain dan tidak pernah berlabel primer).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct InfoTangkapan {
    pub sumber: String,
    pub origin_x: i32,
    pub origin_y: i32,
    pub lebar: u32,
    pub tinggi: u32,
    pub primer: bool,
}

pub fn info_tangkapan(tangkapan: &TangkapanPilot) -> InfoTangkapan {
    InfoTangkapan {
        sumber: tangkapan.sumber.clone(),
        origin_x: tangkapan.gambar.origin_x,
        origin_y: tangkapan.gambar.origin_y,
        lebar: tangkapan.gambar.width,
        tinggi: tangkapan.gambar.height,
        primer: tangkapan.gambar.origin_x == 0 && tangkapan.gambar.origin_y == 0,
    }
}

/// Crop gambar ke area layar (x, y, lebar, tinggi) dalam
/// koordinat desktop: origin gambar diperhitungkan, area
/// wajib muat utuh di dalam gambar. Dipakai memotong
/// fallback GDI layar virtual menjadi monitor primer saja
/// (area (0,0,lebar_primer,tinggi_primer)).
pub fn crop_ke_area(
    gambar: &crate::visual2::RgbaImage,
    x: i32,
    y: i32,
    lebar: u32,
    tinggi: u32,
) -> Result<crate::visual2::RgbaImage, String> {
    if lebar == 0 || tinggi == 0 {
        return Err("area crop tangkapan berdimensi nol".to_string());
    }
    let dx = i64::from(x) - i64::from(gambar.origin_x);
    let dy = i64::from(y) - i64::from(gambar.origin_y);
    if dx < 0
        || dy < 0
        || dx + i64::from(lebar) > i64::from(gambar.width)
        || dy + i64::from(tinggi) > i64::from(gambar.height)
    {
        return Err(format!(
            "area primer ({x},{y} {lebar}x{tinggi}) tidak muat di tangkapan {}x{} origin ({},{}); label primer tidak diklaim",
            gambar.width, gambar.height, gambar.origin_x, gambar.origin_y
        ));
    }
    let (dx, dy) = (dx as usize, dy as usize);
    let (lebar_usize, tinggi_usize) = (lebar as usize, tinggi as usize);
    let stride = gambar.width as usize * 4;
    let mut pixels = Vec::with_capacity(lebar_usize * tinggi_usize * 4);
    for baris in 0..tinggi_usize {
        let mulai = (dy + baris) * stride + dx * 4;
        pixels.extend_from_slice(&gambar.pixels[mulai..mulai + lebar_usize * 4]);
    }
    let mut hasil = crate::visual2::RgbaImage::new(lebar, tinggi, pixels)
        .map_err(|e| format!("hasil crop tangkapan tidak sah: {e}"))?;
    hasil.origin_x = x;
    hasil.origin_y = y;
    Ok(hasil)
}

#[derive(Default)]
pub struct SesiCapture {
    #[cfg(windows)]
    dxgi: Option<windows_dxgi::Duplikasi>,
    #[cfg(windows)]
    dxgi_gagal: Option<String>,
    terakhir: Option<crate::visual2::RgbaImage>,
    output: Vec<OutputCapture>,
}

impl SesiCapture {
    pub fn new() -> Self {
        Self::default()
    }

    /// Tangkap satu frame. `timeout_ms` adalah batas tunggu
    /// frame DXGI baru; timeout dengan frame lama mengembalikan
    /// frame lama + dirty kosong (layar tidak berubah), bukan
    /// galat. Tanpa DXGI sama sekali: GDI.
    pub fn tangkap(&mut self, timeout_ms: u32) -> Result<TangkapanPilot, String> {
        let mulai = Instant::now();
        #[cfg(windows)]
        {
            if self.dxgi.is_none() && self.dxgi_gagal.is_none() {
                match windows_dxgi::Duplikasi::buat() {
                    Ok(duplikasi) => {
                        self.output = duplikasi.output.clone();
                        self.dxgi = Some(duplikasi);
                    }
                    Err(alasan) => self.dxgi_gagal = Some(alasan),
                }
            }
            if let Some(duplikasi) = self.dxgi.as_mut() {
                match duplikasi.frame(timeout_ms) {
                    Ok(windows_dxgi::HasilFrame::Baru { gambar, dirty }) => {
                        self.terakhir = Some(gambar.clone());
                        return Ok(TangkapanPilot {
                            gambar,
                            dirty_native: dirty_native_frame_baru(dirty),
                            sumber: "dxgi".to_string(),
                            capture_ms: mulai.elapsed().as_secs_f64() * 1000.0,
                        });
                    }
                    Ok(windows_dxgi::HasilFrame::TidakBerubah) => {
                        if let Some(gambar) = &self.terakhir {
                            return Ok(TangkapanPilot {
                                gambar: gambar.clone(),
                                dirty_native: Some(Vec::new()),
                                sumber: "dxgi".to_string(),
                                capture_ms: mulai.elapsed().as_secs_f64() * 1000.0,
                            });
                        }
                        // Belum punya frame pertama: jatuh ke GDI
                        // untuk gambar awal, sesi DXGI tetap hidup
                        // untuk frame berikutnya.
                    }
                    Err(windows_dxgi::GalatFrame::AksesHilang) => {
                        // Desktop/mode berubah: buat ulang sekali.
                        self.dxgi = None;
                        match windows_dxgi::Duplikasi::buat() {
                            Ok(mut baru) => {
                                self.output = baru.output.clone();
                                match baru.frame(timeout_ms.max(500)) {
                                    Ok(windows_dxgi::HasilFrame::Baru { gambar, dirty }) => {
                                        self.terakhir = Some(gambar.clone());
                                        self.dxgi = Some(baru);
                                        return Ok(TangkapanPilot {
                                            gambar,
                                            dirty_native: dirty_native_frame_baru(dirty),
                                            sumber: "dxgi".to_string(),
                                            capture_ms: mulai.elapsed().as_secs_f64() * 1000.0,
                                        });
                                    }
                                    Ok(windows_dxgi::HasilFrame::TidakBerubah) => {
                                        self.dxgi = Some(baru);
                                    }
                                    Err(_) => {
                                        self.dxgi_gagal = Some(
                                            "DXGI access lost dan buat ulang gagal".to_string(),
                                        );
                                    }
                                }
                            }
                            Err(alasan) => self.dxgi_gagal = Some(alasan),
                        }
                    }
                    Err(windows_dxgi::GalatFrame::Lain(alasan)) => {
                        self.dxgi = None;
                        self.dxgi_gagal = Some(alasan);
                    }
                }
            }
        }
        let _ = timeout_ms;
        // Fallback GDI jujur (juga satu-satunya jalur non-Windows).
        let gambar = crate::visual2::capture_screen().map_err(|e| {
            #[cfg(windows)]
            {
                match &self.dxgi_gagal {
                    Some(dxgi) => format!("DXGI tidak tersedia ({dxgi}); GDI juga gagal: {e}"),
                    None => format!("capture GDI gagal: {e}"),
                }
            }
            #[cfg(not(windows))]
            {
                format!("capture layar tidak tersedia di platform ini: {e}")
            }
        })?;
        self.terakhir = Some(gambar.clone());
        Ok(TangkapanPilot {
            gambar,
            dirty_native: None,
            sumber: "gdi".to_string(),
            capture_ms: mulai.elapsed().as_secs_f64() * 1000.0,
        })
    }

    /// Daftar output terpasang dari enumerasi DXGI terakhir
    /// (kosong sebelum DXGI dicoba / di luar Windows).
    pub fn daftar_output(&self) -> &[OutputCapture] {
        &self.output
    }

    /// Pindah sesi ini ke fallback GDI layar virtual utuh
    /// (target pilot di luar tangkapan DXGI tanpa jalur
    /// pola). Frame terakhir dibuang: geometri berubah,
    /// pengamatan segar wajib.
    pub fn paksa_gdi(&mut self) {
        #[cfg(windows)]
        {
            self.dxgi = None;
            self.dxgi_gagal =
                Some("target di luar tangkapan DXGI; pindah layar virtual GDI".to_string());
        }
        self.terakhir = None;
    }

    /// Alasan DXGI tidak dipakai (untuk status/diagnostik),
    /// None bila DXGI jalan atau belum dicoba.
    pub fn alasan_fallback(&self) -> Option<&str> {
        #[cfg(windows)]
        {
            self.dxgi_gagal.as_deref()
        }
        #[cfg(not(windows))]
        {
            Some("DXGI hanya Windows")
        }
    }
}

/// Capture satu kali (benchmark): sesi baru, satu frame.
pub fn tangkap_layar(timeout_ms: u32) -> Result<TangkapanPilot, String> {
    SesiCapture::new().tangkap(timeout_ms)
}

/// Capture monitor primer saja berukuran persis
/// (lebar_primer x tinggi_primer di origin (0,0)): frame
/// DXGI primer dipakai apa adanya bila geometrinya persis,
/// fallback GDI layar virtual di-crop ke area primer.
/// Hasil yang tidak bisa dibuktikan persis primer adalah
/// galat jujur, bukan gambar monitor lain berlabel primer.
/// Sumber nyata tetap tercatat di `sumber` hasil.
pub fn tangkap_layar_primer(
    timeout_ms: u32,
    lebar_primer: u32,
    tinggi_primer: u32,
) -> Result<TangkapanPilot, String> {
    let tangkapan = tangkap_layar(timeout_ms)?;
    let info = info_tangkapan(&tangkapan);
    if info.primer && info.lebar == lebar_primer && info.tinggi == tinggi_primer {
        return Ok(tangkapan);
    }
    let gambar = crop_ke_area(&tangkapan.gambar, 0, 0, lebar_primer, tinggi_primer)?;
    Ok(TangkapanPilot {
        gambar,
        // Dirty rect frame asal tidak berlaku sesudah crop.
        dirty_native: None,
        sumber: tangkapan.sumber,
        capture_ms: tangkapan.capture_ms,
    })
}

/// Dirty native untuk frame BARU: kosong berarti OS tidak
/// memberi rect (mis. frame pertama/move rect saja), BUKAN
/// layar diam — kembalikan None supaya pemanggil menghitung
/// diff piksel nyata. `Some(vec![])` hanya sah untuk
/// `TidakBerubah` (timeout tanpa frame baru).
pub fn dirty_native_frame_baru(dirty: Vec<Rect2>) -> Option<Vec<Rect2>> {
    if dirty.is_empty() {
        None
    } else {
        Some(dirty)
    }
}

/// Konversi RECT native (left, top, right, bottom) ke Rect2
/// terjepit batas gambar; rect kosong/terbalik dibuang.
pub fn rect_native_ke_rect2(
    left: i32,
    top: i32,
    right: i32,
    bottom: i32,
    lebar: u32,
    tinggi: u32,
) -> Option<Rect2> {
    let bounds = Rect2 {
        x: 0,
        y: 0,
        w: lebar,
        h: tinggi,
    };
    let w = i64::from(right) - i64::from(left);
    let h = i64::from(bottom) - i64::from(top);
    if w <= 0 || h <= 0 {
        return None;
    }
    Rect2 {
        x: left,
        y: top,
        w: u32::try_from(w).ok()?,
        h: u32::try_from(h).ok()?,
    }
    .intersection(bounds)
}

#[cfg(windows)]
mod windows_dxgi {
    use super::{pilih_output, rect_native_ke_rect2, OutputCapture};
    use crate::visual2::{bgra_to_rgba, Rect2, RgbaImage};
    use std::ffi::c_void;

    const DXGI_ERROR_NOT_FOUND: i32 = 0x887A_0002_u32 as i32;
    const DXGI_ERROR_MORE_DATA: i32 = 0x887A_0003_u32 as i32;
    const DXGI_ERROR_ACCESS_LOST: i32 = 0x887A_0026_u32 as i32;
    const DXGI_ERROR_WAIT_TIMEOUT: i32 = 0x887A_0027_u32 as i32;
    const DXGI_FORMAT_B8G8R8A8_UNORM: u32 = 87;
    const D3D_DRIVER_TYPE_UNKNOWN: u32 = 0;
    const D3D11_SDK_VERSION: u32 = 7;
    const D3D11_USAGE_STAGING: u32 = 3;
    const D3D11_CPU_ACCESS_READ: u32 = 0x0002_0000;
    const D3D11_MAP_READ: u32 = 1;

    #[repr(C)]
    #[derive(Clone, Copy)]
    struct Guid {
        d1: u32,
        d2: u16,
        d3: u16,
        d4: [u8; 8],
    }
    const IID_IDXGI_FACTORY1: Guid = Guid {
        d1: 0x770a_ae78,
        d2: 0xf26f,
        d3: 0x4dba,
        d4: [0xa8, 0x29, 0x25, 0x3c, 0x83, 0xd1, 0xb3, 0x87],
    };
    const IID_IDXGI_OUTPUT1: Guid = Guid {
        d1: 0x00cd_dea8,
        d2: 0x939b,
        d3: 0x4b83,
        d4: [0xa3, 0x40, 0xa6, 0x85, 0x22, 0x66, 0x66, 0xcc],
    };
    const IID_ID3D11_TEXTURE2D: Guid = Guid {
        d1: 0x6f15_aaf2,
        d2: 0xd208,
        d3: 0x4e89,
        d4: [0x9a, 0xb4, 0x48, 0x95, 0x35, 0xd3, 0x4f, 0x9c],
    };

    #[repr(C)]
    #[derive(Clone, Copy, Default)]
    struct RectNative {
        left: i32,
        top: i32,
        right: i32,
        bottom: i32,
    }
    #[repr(C)]
    struct OutputDesc {
        device_name: [u16; 32],
        desktop_coordinates: RectNative,
        attached_to_desktop: i32,
        rotation: u32,
        monitor: *mut c_void,
    }
    #[repr(C)]
    #[derive(Clone, Copy, Default)]
    struct ModeDesc {
        width: u32,
        height: u32,
        refresh_numerator: u32,
        refresh_denominator: u32,
        format: u32,
        scanline_ordering: u32,
        scaling: u32,
    }
    #[repr(C)]
    #[derive(Clone, Copy, Default)]
    struct OutduplDesc {
        mode_desc: ModeDesc,
        rotation: u32,
        desktop_image_in_system_memory: i32,
    }
    #[repr(C)]
    #[derive(Clone, Copy, Default)]
    struct PointNative {
        x: i32,
        y: i32,
    }
    #[repr(C)]
    #[derive(Clone, Copy, Default)]
    struct PointerPosition {
        position: PointNative,
        visible: i32,
    }
    #[repr(C)]
    #[derive(Clone, Copy, Default)]
    struct OutduplFrameInfo {
        last_present_time: i64,
        last_mouse_update_time: i64,
        accumulated_frames: u32,
        rects_coalesced: i32,
        protected_content_masked_out: i32,
        pointer_position: PointerPosition,
        total_metadata_buffer_size: u32,
        pointer_shape_buffer_size: u32,
    }
    #[repr(C)]
    #[derive(Clone, Copy, Default)]
    struct MoveRect {
        source_point: PointNative,
        destination_rect: RectNative,
    }
    #[repr(C)]
    #[derive(Clone, Copy, Default)]
    struct Texture2dDesc {
        width: u32,
        height: u32,
        mip_levels: u32,
        array_size: u32,
        format: u32,
        sample_count: u32,
        sample_quality: u32,
        usage: u32,
        bind_flags: u32,
        cpu_access_flags: u32,
        misc_flags: u32,
    }
    #[repr(C)]
    struct MappedSubresource {
        data: *mut c_void,
        row_pitch: u32,
        depth_pitch: u32,
    }
    const _: () = assert!(std::mem::size_of::<OutduplDesc>() == 36);
    const _: () = assert!(std::mem::size_of::<OutduplFrameInfo>() == 48);
    const _: () = assert!(std::mem::size_of::<Texture2dDesc>() == 44);

    #[link(name = "dxgi")]
    extern "system" {
        fn CreateDXGIFactory1(riid: *const Guid, factory: *mut *mut c_void) -> i32;
    }
    #[link(name = "d3d11")]
    extern "system" {
        fn D3D11CreateDevice(
            adapter: *mut c_void,
            driver_type: u32,
            software: *mut c_void,
            flags: u32,
            feature_levels: *const u32,
            feature_levels_count: u32,
            sdk_version: u32,
            device: *mut *mut c_void,
            feature_level: *mut u32,
            immediate_context: *mut *mut c_void,
        ) -> i32;
    }

    /// Pegangan COM: Release slot 2 saat drop, tepat sekali.
    struct ComPtr(*mut c_void);
    impl ComPtr {
        fn kosong() -> Self {
            ComPtr(std::ptr::null_mut())
        }
        fn ada(&self) -> bool {
            !self.0.is_null()
        }
    }
    impl Drop for ComPtr {
        fn drop(&mut self) {
            if self.ada() {
                // SAFETY: pointer COM dimiliki struct ini dari
                // panggilan DXGI/D3D11 yang sukses, belum
                // di-Release, dan tidak dipakai sesudah drop.
                #[allow(unsafe_code)]
                unsafe {
                    panggil::<unsafe extern "system" fn(*mut c_void) -> u32>(self.0, 2)(self.0);
                }
            }
        }
    }

    /// Ambil fungsi vtable slot `slot` sebagai tipe `F`.
    /// Pemanggil wajib menyatakan signature persis method COM
    /// itu (this sebagai argumen pertama).
    fn panggil<F: Copy>(objek: *mut c_void, slot: usize) -> F {
        // SAFETY: objek adalah pointer interface COM hidup
        // milik pemanggil; field pertama interface COM adalah
        // pointer vtable, dan slot yang diminta adalah method
        // interface itu menurut header DXGI/D3D11.
        #[allow(unsafe_code)]
        let vtable = unsafe { *(objek as *const *const usize) };
        // SAFETY: vtable interface COM berisi pointer fungsi
        // per method; slot di dalam rentang interface ini dan
        // F dinyatakan pemanggil sebagai signature method itu.
        #[allow(unsafe_code)]
        let alamat = unsafe { *vtable.add(slot) };
        // SAFETY: alamat adalah pointer fungsi method COM
        // berkonvensi system; F adalah tipe fungsi yang sama
        // ukurannya dengan pointer.
        #[allow(unsafe_code)]
        unsafe {
            std::mem::transmute_copy(&alamat)
        }
    }

    fn galat(tahap: &str, hr: i32) -> String {
        format!("{tahap} gagal HRESULT {:#010x}", hr as u32)
    }

    pub enum HasilFrame {
        Baru {
            gambar: RgbaImage,
            dirty: Vec<Rect2>,
        },
        TidakBerubah,
    }

    pub enum GalatFrame {
        AksesHilang,
        Lain(String),
    }

    pub struct Duplikasi {
        // Urutan drop: duplikasi dulu, lalu staging/context/
        // device/output/adapter/factory (field drop berurutan).
        duplikasi: ComPtr,
        staging: ComPtr,
        staging_desc: Option<Texture2dDesc>,
        context: ComPtr,
        device: ComPtr,
        // Pegangan hidup selama duplikasi dipakai (drop = Release).
        #[allow(dead_code)]
        output1: ComPtr,
        // Pegangan hidup selama duplikasi dipakai (drop = Release).
        #[allow(dead_code)]
        adapter: ComPtr,
        // Pegangan hidup selama duplikasi dipakai (drop = Release).
        #[allow(dead_code)]
        factory: ComPtr,
        origin_x: i32,
        origin_y: i32,
        lebar: u32,
        tinggi: u32,
        /// Semua output terpasang saat enumerasi (diagnostik).
        pub output: Vec<OutputCapture>,
    }

    impl Duplikasi {
        pub fn buat() -> Result<Self, String> {
            let mut factory = ComPtr::kosong();
            // SAFETY: IID factory1 statis hidup selamanya;
            // factory menerima pointer interface baru atau
            // tetap null saat gagal (diperiksa di bawah).
            #[allow(unsafe_code)]
            let hr = unsafe { CreateDXGIFactory1(&IID_IDXGI_FACTORY1, &mut factory.0) };
            if hr < 0 || !factory.ada() {
                return Err(galat("CreateDXGIFactory1", hr));
            }
            // Enumerasi SEMUA adapter+output terpasang, lalu
            // pilih output primer berrotasi identitas (urutan
            // enumerasi DXGI tidak menjamin primer pertama).
            let mut calon: Vec<(ComPtr, ComPtr, RectNative, u32)> = Vec::new();
            for indeks_adapter in 0..16u32 {
                // Option + take(): kepemilikan pegangan adapter
                // berpindah ke calon pertama tanpa mem::forget,
                // dan panic di tengah loop tetap Release tepat
                // sekali lewat Drop.
                let mut adapter = Some(ComPtr::kosong());
                // SAFETY: factory hidup; EnumAdapters1 slot 12
                // IDXGIFactory1 menulis pointer adapter baru
                // atau DXGI_ERROR_NOT_FOUND di akhir enumerasi.
                #[allow(unsafe_code)]
                let hr = unsafe {
                    panggil::<unsafe extern "system" fn(*mut c_void, u32, *mut *mut c_void) -> i32>(
                        factory.0, 12,
                    )(
                        factory.0,
                        indeks_adapter,
                        &mut adapter.as_mut().expect("adapter baru").0,
                    )
                };
                if hr == DXGI_ERROR_NOT_FOUND {
                    break;
                }
                let Some(adapter_ptr) = adapter.as_ref().filter(|a| a.ada()).map(|a| a.0) else {
                    continue;
                };
                if hr < 0 {
                    continue;
                }
                // Adapter yang sama bisa memiliki beberapa
                // output: tiap calon butuh pegangan adapter
                // sendiri, jadi adapter di-AddRef per output
                // tambahan (slot 1 IUnknown); pegangan asli
                // berpindah (take) ke calon pertama.
                let mut adapter_terpakai = false;
                for indeks_output in 0..16u32 {
                    let mut output = ComPtr::kosong();
                    // SAFETY: adapter hidup; EnumOutputs slot 7
                    // IDXGIAdapter menulis pointer output baru
                    // atau NOT_FOUND di akhir enumerasi.
                    #[allow(unsafe_code)]
                    let hr = unsafe {
                        panggil::<
                            unsafe extern "system" fn(*mut c_void, u32, *mut *mut c_void) -> i32,
                        >(adapter_ptr, 7)(
                            adapter_ptr, indeks_output, &mut output.0
                        )
                    };
                    if hr == DXGI_ERROR_NOT_FOUND {
                        break;
                    }
                    if hr < 0 || !output.ada() {
                        continue;
                    }
                    let mut desc = OutputDesc {
                        device_name: [0; 32],
                        desktop_coordinates: RectNative::default(),
                        attached_to_desktop: 0,
                        rotation: 0,
                        monitor: std::ptr::null_mut(),
                    };
                    // SAFETY: output hidup; GetDesc slot 7
                    // IDXGIOutput mengisi DXGI_OUTPUT_DESC yang
                    // dialokasikan di stack ini.
                    #[allow(unsafe_code)]
                    let hr = unsafe {
                        panggil::<unsafe extern "system" fn(*mut c_void, *mut OutputDesc) -> i32>(
                            output.0, 7,
                        )(output.0, &mut desc)
                    };
                    if hr < 0 || desc.attached_to_desktop == 0 {
                        continue;
                    }
                    let pegangan_adapter = if adapter_terpakai {
                        // SAFETY: adapter hidup; AddRef slot 1
                        // IUnknown menaikkan hitungan referensi
                        // untuk pegangan calon tambahan ini,
                        // dilepas Drop ComPtr-nya tepat sekali.
                        #[allow(unsafe_code)]
                        unsafe {
                            panggil::<unsafe extern "system" fn(*mut c_void) -> u32>(
                                adapter_ptr,
                                1,
                            )(adapter_ptr);
                        }
                        ComPtr(adapter_ptr)
                    } else {
                        adapter_terpakai = true;
                        adapter.take().expect("pegangan adapter asli")
                    };
                    calon.push((
                        pegangan_adapter,
                        output,
                        desc.desktop_coordinates,
                        desc.rotation,
                    ));
                }
                // Adapter tanpa output terpasang: pegangan
                // asli masih di Option dan dilepas drop di
                // sini. Bila terpakai, Option sudah kosong
                // (take ke calon pertama): tidak ada Release
                // dobel, dan panic pun tetap aman.
                drop(adapter);
            }
            if calon.is_empty() {
                return Err("tidak ada output DXGI terpasang desktop (RDP/lock?)".to_string());
            }
            let ringkasan: Vec<(i32, i32, i32, i32, u32)> = calon
                .iter()
                .map(|(_, _, k, rotasi)| (k.left, k.top, k.right, k.bottom, *rotasi))
                .collect();
            let daftar_output: Vec<OutputCapture> = ringkasan
                .iter()
                .map(|&(left, top, right, bottom, rotasi)| OutputCapture {
                    origin_x: left,
                    origin_y: top,
                    lebar: u32::try_from(i64::from(right) - i64::from(left)).unwrap_or(0),
                    tinggi: u32::try_from(i64::from(bottom) - i64::from(top)).unwrap_or(0),
                    rotasi,
                    primer: left <= 0 && 0 < right && top <= 0 && 0 < bottom,
                })
                .collect();
            let Some(indeks_terpilih) = pilih_output(&ringkasan) else {
                return Err("tidak ada output DXGI primer berrotasi identitas; fallback GDI".to_string());
            };
            let (adapter, output, koordinat, _rotasi) = calon.swap_remove(indeks_terpilih);
            // Calon lain dilepas drop (Release) di sini.
            drop(calon);
            let mut output1 = ComPtr::kosong();
            // SAFETY: output hidup; QueryInterface slot 0
            // IUnknown dengan IID IDXGIOutput1 statis menulis
            // pointer interface baru atau gagal jujur.
            #[allow(unsafe_code)]
            let hr = unsafe {
                panggil::<
                    unsafe extern "system" fn(*mut c_void, *const Guid, *mut *mut c_void) -> i32,
                >(output.0, 0)(output.0, &IID_IDXGI_OUTPUT1, &mut output1.0)
            };
            if hr < 0 || !output1.ada() {
                return Err(galat("QueryInterface IDXGIOutput1", hr));
            }
            let mut device = ComPtr::kosong();
            let mut context = ComPtr::kosong();
            let mut level: u32 = 0;
            // SAFETY: adapter hidup dan dari enumerasi yang sama
            // dengan output; adapter non-null mewajibkan
            // DriverType UNKNOWN. Device/context menerima
            // pointer baru atau tetap null saat gagal.
            #[allow(unsafe_code)]
            let hr = unsafe {
                D3D11CreateDevice(
                    adapter.0,
                    D3D_DRIVER_TYPE_UNKNOWN,
                    std::ptr::null_mut(),
                    0,
                    std::ptr::null(),
                    0,
                    D3D11_SDK_VERSION,
                    &mut device.0,
                    &mut level,
                    &mut context.0,
                )
            };
            if hr < 0 || !device.ada() || !context.ada() {
                return Err(galat("D3D11CreateDevice", hr));
            }
            let mut duplikasi = ComPtr::kosong();
            // SAFETY: output1 dan device hidup dari adapter yang
            // sama; DuplicateOutput slot 22 IDXGIOutput1 menulis
            // IDXGIOutputDuplication baru atau gagal (secure
            // desktop/RDP/driver) yang dilaporkan apa adanya.
            #[allow(unsafe_code)]
            let hr = unsafe {
                panggil::<
                    unsafe extern "system" fn(*mut c_void, *mut c_void, *mut *mut c_void) -> i32,
                >(output1.0, 22)(output1.0, device.0, &mut duplikasi.0)
            };
            if hr < 0 || !duplikasi.ada() {
                return Err(galat("DuplicateOutput", hr));
            }
            let mut desc = OutduplDesc::default();
            // SAFETY: duplikasi hidup; GetDesc slot 7
            // IDXGIOutputDuplication (void) mengisi desc stack.
            #[allow(unsafe_code)]
            unsafe {
                panggil::<unsafe extern "system" fn(*mut c_void, *mut OutduplDesc)>(duplikasi.0, 7)(
                    duplikasi.0,
                    &mut desc,
                );
            }
            if desc.mode_desc.width == 0 || desc.mode_desc.height == 0 {
                return Err("desc duplikasi DXGI berdimensi nol".to_string());
            }
            Ok(Duplikasi {
                duplikasi,
                staging: ComPtr::kosong(),
                staging_desc: None,
                context,
                device,
                output1,
                adapter,
                factory,
                origin_x: koordinat.left,
                origin_y: koordinat.top,
                lebar: desc.mode_desc.width,
                tinggi: desc.mode_desc.height,
                output: daftar_output,
            })
        }

        fn dirty_rects(&self) -> Vec<Rect2> {
            let mut hasil: Vec<Rect2> = Vec::new();
            // Move rects diproses sebelum dirty rects.
            let mut kapasitas = 4096u32;
            for _ in 0..4 {
                let mut buffer = vec![MoveRect::default(); (kapasitas as usize) / 24 + 1];
                let mut perlu = 0u32;
                // SAFETY: duplikasi sedang memegang frame hasil
                // AcquireNextFrame; GetFrameMoveRects slot 10
                // menulis paling banyak kapasitas byte ke buffer
                // dan melaporkan byte yang diperlukan.
                #[allow(unsafe_code)]
                let hr = unsafe {
                    panggil::<
                        unsafe extern "system" fn(*mut c_void, u32, *mut MoveRect, *mut u32) -> i32,
                    >(self.duplikasi.0, 10)(
                        self.duplikasi.0,
                        kapasitas,
                        buffer.as_mut_ptr(),
                        &mut perlu,
                    )
                };
                if hr == DXGI_ERROR_MORE_DATA && perlu > kapasitas && perlu <= 1_048_576 {
                    kapasitas = perlu;
                    continue;
                }
                if hr >= 0 {
                    let jumlah = ((perlu as usize) / 24).min(buffer.len());
                    for gerak in &buffer[..jumlah] {
                        if let Some(r) = rect_native_ke_rect2(
                            gerak.destination_rect.left,
                            gerak.destination_rect.top,
                            gerak.destination_rect.right,
                            gerak.destination_rect.bottom,
                            self.lebar,
                            self.tinggi,
                        ) {
                            hasil.push(r);
                        }
                    }
                }
                break;
            }
            let mut kapasitas = 4096u32;
            for _ in 0..4 {
                let mut buffer = vec![RectNative::default(); (kapasitas as usize) / 16 + 1];
                let mut perlu = 0u32;
                // SAFETY: frame masih dipegang; GetFrameDirtyRects
                // slot 9 menulis paling banyak kapasitas byte
                // RECT native dan melaporkan kebutuhan sebenarnya.
                #[allow(unsafe_code)]
                let hr = unsafe {
                    panggil::<
                        unsafe extern "system" fn(
                            *mut c_void,
                            u32,
                            *mut RectNative,
                            *mut u32,
                        ) -> i32,
                    >(self.duplikasi.0, 9)(
                        self.duplikasi.0,
                        kapasitas,
                        buffer.as_mut_ptr(),
                        &mut perlu,
                    )
                };
                if hr == DXGI_ERROR_MORE_DATA && perlu > kapasitas && perlu <= 1_048_576 {
                    kapasitas = perlu;
                    continue;
                }
                if hr >= 0 {
                    let jumlah = ((perlu as usize) / 16).min(buffer.len());
                    for rect in &buffer[..jumlah] {
                        if let Some(r) = rect_native_ke_rect2(
                            rect.left,
                            rect.top,
                            rect.right,
                            rect.bottom,
                            self.lebar,
                            self.tinggi,
                        ) {
                            hasil.push(r);
                        }
                    }
                }
                break;
            }
            hasil
        }

        fn staging_untuk(&mut self, desc_sumber: &Texture2dDesc) -> Result<(), String> {
            let perlu_baru = match &self.staging_desc {
                Some(lama) => {
                    lama.width != desc_sumber.width
                        || lama.height != desc_sumber.height
                        || lama.format != desc_sumber.format
                }
                None => true,
            };
            if !perlu_baru && self.staging.ada() {
                return Ok(());
            }
            let desc = Texture2dDesc {
                width: desc_sumber.width,
                height: desc_sumber.height,
                mip_levels: 1,
                array_size: 1,
                format: desc_sumber.format,
                sample_count: 1,
                sample_quality: 0,
                usage: D3D11_USAGE_STAGING,
                bind_flags: 0,
                cpu_access_flags: D3D11_CPU_ACCESS_READ,
                misc_flags: 0,
            };
            let mut staging = ComPtr::kosong();
            // SAFETY: device hidup; CreateTexture2D slot 5
            // ID3D11Device membaca desc stack dan menulis
            // texture staging baru (initial data null).
            #[allow(unsafe_code)]
            let hr = unsafe {
                panggil::<
                    unsafe extern "system" fn(
                        *mut c_void,
                        *const Texture2dDesc,
                        *const c_void,
                        *mut *mut c_void,
                    ) -> i32,
                >(self.device.0, 5)(
                    self.device.0, &desc, std::ptr::null(), &mut staging.0
                )
            };
            if hr < 0 || !staging.ada() {
                return Err(galat("CreateTexture2D staging", hr));
            }
            self.staging = staging;
            self.staging_desc = Some(desc);
            Ok(())
        }

        pub fn frame(&mut self, timeout_ms: u32) -> Result<HasilFrame, GalatFrame> {
            let mut info = OutduplFrameInfo::default();
            let mut resource = ComPtr::kosong();
            // SAFETY: duplikasi hidup dan tidak sedang memegang
            // frame; AcquireNextFrame slot 8 menunggu paling
            // lama timeout_ms dan menulis info + resource frame
            // baru, WAIT_TIMEOUT tanpa frame, atau ACCESS_LOST.
            #[allow(unsafe_code)]
            let hr = unsafe {
                panggil::<
                    unsafe extern "system" fn(
                        *mut c_void,
                        u32,
                        *mut OutduplFrameInfo,
                        *mut *mut c_void,
                    ) -> i32,
                >(self.duplikasi.0, 8)(
                    self.duplikasi.0, timeout_ms, &mut info, &mut resource.0
                )
            };
            if hr == DXGI_ERROR_WAIT_TIMEOUT {
                return Ok(HasilFrame::TidakBerubah);
            }
            if hr == DXGI_ERROR_ACCESS_LOST {
                return Err(GalatFrame::AksesHilang);
            }
            if hr < 0 || !resource.ada() {
                return Err(GalatFrame::Lain(galat("AcquireNextFrame", hr)));
            }
            // Mulai sini frame wajib ReleaseFrame di semua jalur.
            let hasil = self.baca_frame(&resource, &info);
            // SAFETY: frame hasil AcquireNextFrame di atas belum
            // dilepas; ReleaseFrame slot 14 melepasnya tepat
            // sekali sesudah piksel/dirty rects selesai dibaca.
            #[allow(unsafe_code)]
            let hr_lepas = unsafe {
                panggil::<unsafe extern "system" fn(*mut c_void) -> i32>(self.duplikasi.0, 14)(
                    self.duplikasi.0,
                )
            };
            match hasil {
                Ok(hasil) => {
                    if hr_lepas == DXGI_ERROR_ACCESS_LOST {
                        Err(GalatFrame::AksesHilang)
                    } else {
                        Ok(hasil)
                    }
                }
                Err(galat_frame) => Err(galat_frame),
            }
        }

        fn baca_frame(
            &mut self,
            resource: &ComPtr,
            info: &OutduplFrameInfo,
        ) -> Result<HasilFrame, GalatFrame> {
            let dirty = self.dirty_rects();
            // Frame pointer-saja: gambar desktop tidak berubah.
            if info.last_present_time == 0 && info.accumulated_frames == 0 {
                return Ok(HasilFrame::TidakBerubah);
            }
            let mut texture = ComPtr::kosong();
            // SAFETY: resource frame hidup selama frame dipegang;
            // QueryInterface slot 0 dengan IID ID3D11Texture2D
            // menulis pointer texture yang sama.
            #[allow(unsafe_code)]
            let hr = unsafe {
                panggil::<
                    unsafe extern "system" fn(*mut c_void, *const Guid, *mut *mut c_void) -> i32,
                >(resource.0, 0)(resource.0, &IID_ID3D11_TEXTURE2D, &mut texture.0)
            };
            if hr < 0 || !texture.ada() {
                return Err(GalatFrame::Lain(galat(
                    "QueryInterface ID3D11Texture2D",
                    hr,
                )));
            }
            let mut desc = Texture2dDesc::default();
            // SAFETY: texture hidup; GetDesc slot 10
            // ID3D11Texture2D (void) mengisi desc stack.
            #[allow(unsafe_code)]
            unsafe {
                panggil::<unsafe extern "system" fn(*mut c_void, *mut Texture2dDesc)>(
                    texture.0, 10,
                )(texture.0, &mut desc);
            }
            if desc.format != DXGI_FORMAT_B8G8R8A8_UNORM {
                return Err(GalatFrame::Lain(format!(
                    "format frame DXGI {} bukan B8G8R8A8; fallback GDI",
                    desc.format
                )));
            }
            self.lebar = desc.width;
            self.tinggi = desc.height;
            self.staging_untuk(&desc).map_err(GalatFrame::Lain)?;
            // SAFETY: context, staging, dan texture frame hidup;
            // CopyResource slot 47 ID3D11DeviceContext (void)
            // menyalin seluruh texture desktop ke staging CPU.
            #[allow(unsafe_code)]
            unsafe {
                panggil::<unsafe extern "system" fn(*mut c_void, *mut c_void, *mut c_void)>(
                    self.context.0,
                    47,
                )(self.context.0, self.staging.0, texture.0);
            }
            let mut mapped = MappedSubresource {
                data: std::ptr::null_mut(),
                row_pitch: 0,
                depth_pitch: 0,
            };
            // SAFETY: staging hidup dan baru diisi CopyResource;
            // Map slot 14 context dengan MAP_READ menulis
            // pointer+row_pitch staging untuk dibaca CPU.
            #[allow(unsafe_code)]
            let hr = unsafe {
                panggil::<
                    unsafe extern "system" fn(
                        *mut c_void,
                        *mut c_void,
                        u32,
                        u32,
                        u32,
                        *mut MappedSubresource,
                    ) -> i32,
                >(self.context.0, 14)(
                    self.context.0,
                    self.staging.0,
                    0,
                    D3D11_MAP_READ,
                    0,
                    &mut mapped,
                )
            };
            if hr < 0 || mapped.data.is_null() {
                return Err(GalatFrame::Lain(galat("Map staging", hr)));
            }
            let stride = mapped.row_pitch as usize;
            let perlu = stride.saturating_mul(desc.height as usize);
            // SAFETY: Map sukses memberi baris height x row_pitch
            // byte BGRA yang sah dibaca sampai Unmap di bawah;
            // salinan dibuat sebelum Unmap.
            #[allow(unsafe_code)]
            let bgra =
                unsafe { std::slice::from_raw_parts(mapped.data as *const u8, perlu) }.to_vec();
            // SAFETY: staging masih ter-Map dari panggilan di
            // atas dan salinan piksel sudah dibuat; Unmap slot
            // 15 (void) melepas mapping tepat sekali.
            #[allow(unsafe_code)]
            unsafe {
                panggil::<unsafe extern "system" fn(*mut c_void, *mut c_void, u32)>(
                    self.context.0,
                    15,
                )(self.context.0, self.staging.0, 0);
            }
            let pixels = bgra_to_rgba(&bgra, desc.width, desc.height, stride, false)
                .map_err(|e| GalatFrame::Lain(format!("konversi frame DXGI gagal: {e}")))?;
            let mut gambar = RgbaImage::new(desc.width, desc.height, pixels)
                .map_err(|e| GalatFrame::Lain(format!("frame DXGI tidak sah: {e}")))?;
            gambar.origin_x = self.origin_x;
            gambar.origin_y = self.origin_y;
            Ok(HasilFrame::Baru { gambar, dirty })
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn rect_native_terjepit_dan_kosong_dibuang() {
        assert_eq!(
            rect_native_ke_rect2(-10, 5, 100, 50, 80, 40),
            Some(Rect2 {
                x: 0,
                y: 5,
                w: 80,
                h: 35
            })
        );
        assert_eq!(rect_native_ke_rect2(10, 10, 10, 20, 80, 40), None);
        assert_eq!(rect_native_ke_rect2(50, 10, 40, 20, 80, 40), None);
        assert_eq!(rect_native_ke_rect2(500, 500, 600, 600, 80, 40), None);
    }

    #[test]
    fn dirty_kosong_frame_baru_jatuh_ke_diff_piksel() {
        // Regresi: HasilFrame::Baru ber-dirty kosong dulu
        // diteruskan Some(vec![]) sehingga pilot membaca
        // "tidak berubah" dan melewatkan perubahan nyata.
        assert_eq!(dirty_native_frame_baru(Vec::new()), None);
        let rect = Rect2 {
            x: 1,
            y: 2,
            w: 3,
            h: 4,
        };
        assert_eq!(dirty_native_frame_baru(vec![rect]), Some(vec![rect]));
    }

    #[test]
    fn sesi_capture_non_windows_gagal_jujur() {
        // Di Linux CI tidak ada layar: galat jujur, bukan gambar
        // karangan. Di Windows tes ini tidak menuntut apa pun.
        #[cfg(not(windows))]
        {
            let mut sesi = SesiCapture::new();
            assert!(sesi.tangkap(10).is_err());
            assert_eq!(sesi.alasan_fallback(), Some("DXGI hanya Windows"));
        }
    }
}
