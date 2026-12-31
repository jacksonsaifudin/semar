//! UI Automation Windows lewat COM FFI manual, nol dependensi.
//!
//! Tidak ada crate `windows`: antarmuka COM dideklarasikan
//! sebagai vtable `repr(C)` dengan urutan metode persis
//! header SDK `UIAutomationClient.h` (diverifikasi dari
//! header, bukan blog): IUIAutomation ElementFromHandle=6,
//! CreateTrueCondition=21, get_ControlViewWalker=14;
//! IUIAutomationElement SetFocus=3, GetRuntimeId=4,
//! FindAll=6, GetCurrentPattern=16, CurrentProcessId=20,
//! CurrentControlType=21, CurrentName=23,
//! CurrentHasKeyboardFocus=26, CurrentIsEnabled=28,
//! CurrentAutomationId=29, CurrentClassName=30,
//! CurrentIsPassword=35, CurrentIsOffscreen=38,
//! CurrentBoundingRectangle=43; TreeWalker
//! GetFirstChildElement=4, GetNextSiblingElement=6;
//! pattern Invoke/Select/Toggle/SetValue semuanya slot 3.
//!
//! Semua panggilan COM berjalan di thread pekerja khusus
//! yang menginisialisasi apartment-nya sendiri
//! (CoInitializeEx COINIT_MULTITHREADED). Pemanggil
//! menunggu dengan batas waktu; panggilan COM yang macet
//! di RPC provider tidak bisa dibunuh aman, jadi timeout
//! adalah batas tunggu pemanggil dan worker macet menjadi
//! residu terisolasi yang dihitung — sesudah batas residu,
//! backend menolak jujur daripada menumpuk thread.
//!
//! Pointer COM tidak pernah disimpan antar operasi:
//! aktivasi/ketik meng-enumerasi ulang jendela aktif,
//! mencocokkan identitas + sidik jari tepat satu, baru
//! memanggil pattern pada elemen segar itu. Elemen
//! hilang/berubah/ambigu gagal jujur; tidak ada klik
//! koordinat pengganti dan tidak ada elemen bernama sama
//! yang dipakai diam-diam.
//!
//! `unsafe` hanya di berkas ini untuk FFI COM/OS,
//! per-statement, berkomentar SAFETY, terinventaris di
//! SECURITY.md dan tes statis.

use crate::desktop_state::{ElementIdentity, ElementSnapshot, WindowSnapshot};
use crate::elements::ElementBackendError;

#[cfg(windows)]
pub use windows_impl::{
    activate, elements, elements_with_truncation, grounding, grounding_with_truncation, type_in,
    windows,
};

#[cfg(not(windows))]
pub fn elements() -> Result<Vec<ElementSnapshot>, ElementBackendError> {
    Err(ElementBackendError::unavailable(
        "UI Automation",
        "UI Automation hanya ada di Windows",
    ))
}

#[cfg(not(windows))]
pub fn elements_with_truncation() -> Result<(Vec<ElementSnapshot>, bool), ElementBackendError> {
    Err(ElementBackendError::unavailable(
        "UI Automation",
        "UI Automation hanya ada di Windows",
    ))
}

#[cfg(not(windows))]
pub fn windows() -> Result<Vec<WindowSnapshot>, ElementBackendError> {
    Err(ElementBackendError::unavailable(
        "UI Automation",
        "UI Automation hanya ada di Windows",
    ))
}

#[cfg(not(windows))]
pub fn grounding() -> Result<Vec<crate::grounding::GroundingElement>, ElementBackendError> {
    Err(ElementBackendError::unavailable(
        "UI Automation",
        "UI Automation hanya ada di Windows",
    ))
}

#[cfg(not(windows))]
pub fn grounding_with_truncation(
) -> Result<(Vec<crate::grounding::GroundingElement>, bool), ElementBackendError> {
    Err(ElementBackendError::unavailable(
        "UI Automation",
        "UI Automation hanya ada di Windows",
    ))
}

#[cfg(not(windows))]
pub fn activate(_identity: &ElementIdentity) -> Result<(), ElementBackendError> {
    Err(ElementBackendError::unavailable(
        "UI Automation",
        "UI Automation hanya ada di Windows",
    ))
}

#[cfg(not(windows))]
pub fn type_in(_identity: &ElementIdentity, _text: &str) -> Result<(), ElementBackendError> {
    Err(ElementBackendError::unavailable(
        "UI Automation",
        "UI Automation hanya ada di Windows",
    ))
}

#[cfg(windows)]
mod windows_impl {
    use super::*;
    use crate::desktop_state::{Bounds, ElementRole};
    use crate::elements::{
        bounds_from_edges, exact_value_matches, role_from_uia_control_type, truncate_element_name,
        uia_actions, ELEMENT_BACKEND_TIMEOUT_MS, MAX_ELEMENT_CHILDREN, MAX_ELEMENT_DEPTH,
        MAX_ELEMENT_NODES_VISITED,
    };
    use crate::grounding::GroundingElement;
    use std::ffi::c_void;
    use std::sync::atomic::{AtomicUsize, Ordering};
    use std::sync::mpsc;
    use std::time::Duration;

    type HResult = i32;
    const S_OK: HResult = 0;
    const S_FALSE: HResult = 1;
    const RPC_E_CHANGED_MODE: HResult = 0x8001_0106u32 as i32;
    const COINIT_MULTITHREADED: u32 = 0x0;
    const CLSCTX_INPROC_SERVER: u32 = 0x1;
    // VARTYPE VT_I4: elemen SAFEARRAY RuntimeId wajib i32.
    const VT_I4: u16 = 3;

    const PATTERN_INVOKE: i32 = 10_000;
    const PATTERN_VALUE: i32 = 10_002;
    const PATTERN_SELECTION_ITEM: i32 = 10_010;
    const PATTERN_TOGGLE: i32 = 10_015;

    #[repr(C)]
    #[derive(Clone, Copy, PartialEq, Eq)]
    struct Guid {
        data1: u32,
        data2: u16,
        data3: u16,
        data4: [u8; 8],
    }

    // CLSID_CUIAutomation {FF48DBA4-60EF-4201-AA87-54103EEF594E}
    const CLSID_CUIAUTOMATION: Guid = Guid {
        data1: 0xFF48_DBA4,
        data2: 0x60EF,
        data3: 0x4201,
        data4: [0xAA, 0x87, 0x54, 0x10, 0x3E, 0xEF, 0x59, 0x4E],
    };
    // IID_IUIAutomation {30CBE57D-D9D0-452A-AB13-7AC5AC4825EE}
    const IID_IUIAUTOMATION: Guid = Guid {
        data1: 0x30CB_E57D,
        data2: 0xD9D0,
        data3: 0x452A,
        data4: [0xAB, 0x13, 0x7A, 0xC5, 0xAC, 0x48, 0x25, 0xEE],
    };

    const _: () = assert!(std::mem::size_of::<Guid>() == 16);
    const _: () = assert!(std::mem::align_of::<Guid>() == 4);

    #[repr(C)]
    #[derive(Clone, Copy, Default)]
    struct Rect {
        left: i32,
        top: i32,
        right: i32,
        bottom: i32,
    }

    const _: () = assert!(std::mem::size_of::<Rect>() == 16);

    // Vtable sebagai array slot fungsi generik: indeks slot
    // adalah kontraknya, tanda tangan persis dinyatakan di
    // tiap titik panggil dengan transmute bertipe. Slot
    // yang tidak dipakai tidak pernah dibaca.
    #[repr(C)]
    #[allow(dead_code)]
    struct VTable {
        slots: [*const c_void; 96],
    }

    #[repr(C)]
    struct ComObject {
        vtable: *const VTable,
    }

    /// Pemilik satu referensi COM: Release tepat sekali
    /// saat jatuh dari cakupan, di thread pekerja yang
    /// sama dengan yang memperolehnya.
    struct ComPtr(*mut ComObject);

    impl ComPtr {
        fn as_ptr(&self) -> *mut ComObject {
            self.0
        }
    }

    impl Drop for ComPtr {
        fn drop(&mut self) {
            release_raw(self.0);
        }
    }

    /// Release satu referensi COM mentah tepat sekali;
    /// null diabaikan. Dipakai ComPtr dan pembersihan
    /// out-parameter yang terisi pada panggilan gagal.
    fn release_raw(object: *mut ComObject) {
        if object.is_null() {
            return;
        }
        // SAFETY: pemanggil menjamin object adalah referensi
        // COM milik kita yang belum di-Release; slot 2 adalah
        // IUnknown::Release di semua antarmuka COM. Dipanggil
        // di thread pekerja apartment yang sama.
        #[allow(unsafe_code)]
        unsafe {
            let release: extern "system" fn(*mut ComObject) -> u32 =
                std::mem::transmute(slot(object, 2));
            release(object);
        }
    }

    /// Baca slot vtable ke-`index` sebagai penunjuk fungsi
    /// mentah. Pemanggil wajib menyatakan tanda tangan
    /// persis header SDK saat transmute.
    ///
    /// # Safety (internal)
    /// `object` wajib antarmuka COM hidup milik pemanggil
    /// dan `index` di dalam vtable antarmuka itu.
    fn slot(object: *mut ComObject, index: usize) -> *const c_void {
        // SAFETY: pemanggil menjamin object antarmuka COM
        // hidup dan index slot sah untuk antarmukanya.
        // Aritmetika penunjuk membaca tepat slot itu tanpa
        // membentuk referensi ke vtable 96 slot utuh, karena
        // vtable pattern sungguhan jauh lebih kecil.
        #[allow(unsafe_code)]
        unsafe {
            (*object).vtable.cast::<*const c_void>().add(index).read()
        }
    }

    #[link(name = "ole32")]
    extern "system" {
        fn CoInitializeEx(reserved: *mut c_void, coinit: u32) -> HResult;
        fn CoUninitialize();
        fn CoCreateInstance(
            clsid: *const Guid,
            outer: *mut c_void,
            clsctx: u32,
            iid: *const Guid,
            object: *mut *mut c_void,
        ) -> HResult;
    }

    #[link(name = "oleaut32")]
    extern "system" {
        fn SysFreeString(bstr: *mut u16);
        fn SysAllocStringLen(text: *const u16, len: u32) -> *mut u16;
        fn SysStringLen(bstr: *mut u16) -> u32;
        fn SafeArrayDestroy(array: *mut c_void) -> HResult;
        fn SafeArrayGetDim(array: *mut c_void) -> u32;
        fn SafeArrayGetVartype(array: *mut c_void, vartype: *mut u16) -> HResult;
        fn SafeArrayGetElemsize(array: *mut c_void) -> u32;
        fn SafeArrayGetLBound(array: *mut c_void, dim: u32, bound: *mut i32) -> HResult;
        fn SafeArrayGetUBound(array: *mut c_void, dim: u32, bound: *mut i32) -> HResult;
        fn SafeArrayAccessData(array: *mut c_void, data: *mut *mut c_void) -> HResult;
        fn SafeArrayUnaccessData(array: *mut c_void) -> HResult;
    }

    #[link(name = "user32")]
    extern "system" {
        fn GetForegroundWindow() -> *mut c_void;
        fn IsWindow(window: *mut c_void) -> i32;
        fn GetWindowThreadProcessId(window: *mut c_void, process_id: *mut u32) -> u32;
        fn GetWindowTextW(window: *mut c_void, text: *mut u16, max_count: i32) -> i32;
        fn GetClassNameW(window: *mut c_void, class_name: *mut u16, max_count: i32) -> i32;
        fn GetWindowRect(window: *mut c_void, rect: *mut Rect) -> i32;
    }

    /// Bebaskan BSTR milik kita tepat sekali; null diabaikan.
    fn free_bstr(bstr: *mut u16) {
        if bstr.is_null() {
            return;
        }
        // SAFETY: pemanggil menjamin bstr dialokasi COM/
        // SysAllocStringLen, dimiliki kita, belum dibebaskan.
        #[allow(unsafe_code)]
        unsafe {
            SysFreeString(bstr);
        }
    }

    /// Hancurkan SAFEARRAY milik kita tepat sekali.
    fn destroy_safearray(array: *mut c_void) {
        if array.is_null() {
            return;
        }
        // SAFETY: pemanggil menjamin array SAFEARRAY milik
        // kita, akses data sudah ditutup, belum dihancurkan.
        #[allow(unsafe_code)]
        unsafe {
            SafeArrayDestroy(array);
        }
    }

    fn hr_error(what: &str, hr: HResult) -> ElementBackendError {
        ElementBackendError::new(
            "uia_galat",
            format!(
                "{what} gagal di UI Automation (HRESULT 0x{:08X})",
                hr as u32
            ),
        )
    }

    fn check(what: &str, hr: HResult) -> Result<(), ElementBackendError> {
        if hr >= 0 {
            Ok(())
        } else {
            Err(hr_error(what, hr))
        }
    }

    /// BSTR hasil getter COM menjadi String berbatas, lalu
    /// dibebaskan tepat sekali. BSTR null = string kosong
    /// sah di UIA. Panjang dari SysStringLen (bukan pindai
    /// NUL), dipotong batas nama elemen.
    fn take_bstr(bstr: *mut u16) -> String {
        if bstr.is_null() {
            return String::new();
        }
        // SAFETY: bstr bukan null dari getter COM dan masih
        // dimiliki kita; SysStringLen hanya membaca awalan
        // panjang BSTR itu.
        #[allow(unsafe_code)]
        let len = unsafe { SysStringLen(bstr) } as usize;
        let capped = len.min(4096);
        // SAFETY: BSTR memuat len unit UTF-16; capped <= len
        // dan irisan hanya dibaca selama BSTR belum bebas.
        #[allow(unsafe_code)]
        let units = unsafe { std::slice::from_raw_parts(bstr, capped) };
        let text = String::from_utf16_lossy(units);
        free_bstr(bstr);
        truncate_element_name(&text)
    }

    fn make_bstr(text: &str) -> Result<*mut u16, ElementBackendError> {
        let mut units: Vec<u16> = text.encode_utf16().collect();
        if units.len() > u32::MAX as usize {
            return Err(ElementBackendError::new(
                "uia_galat",
                "teks terlalu panjang untuk BSTR",
            ));
        }
        let unit_count = units.len() as u32;
        if units.is_empty() {
            // Penunjuk sah ke unit NUL: BSTR kosong tetap
            // BSTR sungguhan, bukan null yang bisa ditolak
            // provider SetValue.
            units.push(0);
        }
        // SAFETY: units hidup selama panggilan dan panjang
        // dinyatakan apa adanya; hasil BSTR dimiliki kita
        // dan dibebaskan pemanggil sesudah SetValue.
        #[allow(unsafe_code)]
        let bstr = unsafe { SysAllocStringLen(units.as_ptr(), unit_count) };
        if bstr.is_null() {
            return Err(ElementBackendError::new(
                "uia_galat",
                "SysAllocStringLen gagal mengalokasi BSTR teks",
            ));
        }
        Ok(bstr)
    }

    struct Automation {
        // Objek IUIAutomation yang sama dipakai connect dan
        // enumerasi (TreeWalker): satu CoCreateInstance per
        // operasi, di thread/apartment pekerja yang sama.
        automation: ComPtr,
        root: ComPtr,
        window: WindowSnapshot,
        app: String,
        hwnd: usize,
        process_id: u32,
    }

    impl Automation {
        fn connect() -> Result<Self, ElementBackendError> {
            // SAFETY: GetForegroundWindow tanpa argumen;
            // hasilnya handle jendela atau null.
            #[allow(unsafe_code)]
            let foreground = unsafe { GetForegroundWindow() };
            if foreground.is_null() {
                return Err(ElementBackendError::unavailable(
                    "UI Automation Windows",
                    "tidak ada jendela foreground; elemen jendela aktif tidak bisa dibaca",
                ));
            }
            // SAFETY: foreground bukan null; IsWindow hanya
            // menilai handle itu.
            #[allow(unsafe_code)]
            let is_window = unsafe { IsWindow(foreground) };
            if is_window == 0 {
                return Err(ElementBackendError::unavailable(
                    "UI Automation Windows",
                    "jendela foreground bukan jendela sah",
                ));
            }
            let mut process_id = 0u32;
            // SAFETY: foreground jendela sah dan process_id
            // tempat tulis yang hidup selama panggilan.
            #[allow(unsafe_code)]
            let thread_id = unsafe { GetWindowThreadProcessId(foreground, &mut process_id) };
            if thread_id == 0 || process_id == 0 {
                return Err(ElementBackendError::unavailable(
                    "UI Automation Windows",
                    "pemilik jendela foreground tidak terbaca",
                ));
            }
            let title = window_text(foreground);
            let class = window_class(foreground);
            let bounds = window_bounds(foreground);
            let app = if class.is_empty() {
                format!("pid:{process_id}")
            } else {
                class.clone()
            };
            let window = WindowSnapshot {
                id: format!("hwnd:{}", foreground as usize),
                app: app.clone(),
                title,
                focused: true,
                bounds,
            };

            let mut raw: *mut c_void = std::ptr::null_mut();
            // SAFETY: CLSID/IID konstanta GUID 16 byte yang
            // hidup selamanya, outer null (tanpa agregasi),
            // raw tempat tulis penunjuk antarmuka.
            #[allow(unsafe_code)]
            let hr = unsafe {
                CoCreateInstance(
                    &CLSID_CUIAUTOMATION,
                    std::ptr::null_mut(),
                    CLSCTX_INPROC_SERVER,
                    &IID_IUIAUTOMATION,
                    &mut raw,
                )
            };
            if hr < 0 {
                release_raw(raw as *mut ComObject);
                return Err(hr_error("CoCreateInstance(CUIAutomation)", hr));
            }
            if raw.is_null() {
                return Err(hr_error("CoCreateInstance(CUIAutomation) kosong", hr));
            }
            let automation = ComPtr(raw as *mut ComObject);
            // ElementFromHandle slot 6:
            // HRESULT (UIA_HWND, IUIAutomationElement**)
            let mut element_raw: *mut ComObject = std::ptr::null_mut();
            // SAFETY: automation antarmuka IUIAutomation
            // hidup milik kita, foreground HWND sah, slot 6
            // ElementFromHandle per header SDK, element_raw
            // tempat tulis antarmuka elemen.
            #[allow(unsafe_code)]
            let hr = unsafe {
                let function: extern "system" fn(
                    *mut ComObject,
                    *mut c_void,
                    *mut *mut ComObject,
                ) -> HResult = std::mem::transmute(slot(automation.as_ptr(), 6));
                function(automation.as_ptr(), foreground, &mut element_raw)
            };
            if hr < 0 {
                release_raw(element_raw);
                return Err(hr_error("IUIAutomation::ElementFromHandle", hr));
            }
            if element_raw.is_null() {
                return Err(ElementBackendError::unavailable(
                    "UI Automation Windows",
                    "jendela foreground tidak punya elemen UIA",
                ));
            }
            Ok(Self {
                automation,
                root: ComPtr(element_raw),
                window,
                app,
                hwnd: foreground as usize,
                process_id,
            })
        }
    }

    fn window_text(window: *mut c_void) -> String {
        let mut buffer = vec![0u16; 1024];
        // SAFETY: window handle jendela, buffer u16 hidup
        // selama panggilan, panjang dinyatakan apa adanya.
        #[allow(unsafe_code)]
        let len = unsafe { GetWindowTextW(window, buffer.as_mut_ptr(), buffer.len() as i32) };
        if len <= 0 {
            return String::new();
        }
        String::from_utf16_lossy(&buffer[..(len as usize).min(buffer.len())])
    }

    fn window_class(window: *mut c_void) -> String {
        let mut buffer = vec![0u16; 512];
        // SAFETY: sama seperti window_text untuk kelas.
        #[allow(unsafe_code)]
        let len = unsafe { GetClassNameW(window, buffer.as_mut_ptr(), buffer.len() as i32) };
        if len <= 0 {
            return String::new();
        }
        String::from_utf16_lossy(&buffer[..(len as usize).min(buffer.len())])
    }

    fn window_bounds(window: *mut c_void) -> Option<Bounds> {
        let mut rect = Rect::default();
        // SAFETY: window handle jendela dan rect repr(C)
        // seukuran RECT yang hidup selama panggilan.
        #[allow(unsafe_code)]
        let ok = unsafe { GetWindowRect(window, &mut rect) };
        if ok == 0 {
            return None;
        }
        bounds_from_edges(rect.left, rect.top, rect.right, rect.bottom)
    }

    // ---- Getter elemen (slot per header SDK) ----

    fn get_i32(element: &ComPtr, slot_index: usize) -> Option<i32> {
        let mut value = 0i32;
        // SAFETY: element antarmuka IUIAutomationElement
        // hidup; slot getter i32 (ProcessId=20,
        // ControlType=21) per header; value tempat tulis.
        #[allow(unsafe_code)]
        let hr = unsafe {
            let function: extern "system" fn(*mut ComObject, *mut i32) -> HResult =
                std::mem::transmute(slot(element.as_ptr(), slot_index));
            function(element.as_ptr(), &mut value)
        };
        (hr >= 0).then_some(value)
    }

    fn get_bool(element: &ComPtr, slot_index: usize) -> Option<bool> {
        let mut value = 0i32;
        // SAFETY: sama seperti get_i32 untuk getter BOOL
        // (HasKeyboardFocus=26, IsEnabled=28,
        // IsPassword=35, IsOffscreen=38).
        #[allow(unsafe_code)]
        let hr = unsafe {
            let function: extern "system" fn(*mut ComObject, *mut i32) -> HResult =
                std::mem::transmute(slot(element.as_ptr(), slot_index));
            function(element.as_ptr(), &mut value)
        };
        (hr >= 0).then_some(value != 0)
    }

    fn get_bstr(element: &ComPtr, slot_index: usize) -> String {
        let mut bstr: *mut u16 = std::ptr::null_mut();
        // SAFETY: element hidup; slot getter BSTR (Name=23,
        // AutomationId=29, ClassName=30) per header; bstr
        // tempat tulis BSTR yang dimiliki kita bila sukses.
        #[allow(unsafe_code)]
        let hr = unsafe {
            let function: extern "system" fn(*mut ComObject, *mut *mut u16) -> HResult =
                std::mem::transmute(slot(element.as_ptr(), slot_index));
            function(element.as_ptr(), &mut bstr)
        };
        if hr < 0 {
            // Getter gagal tetapi mengisi BSTR: tetap milik
            // kita dan dibebaskan tepat sekali.
            free_bstr(bstr);
            return String::new();
        }
        take_bstr(bstr)
    }

    fn get_bounds(element: &ComPtr) -> Option<Bounds> {
        let mut rect = Rect::default();
        // SAFETY: element hidup; slot 43
        // get_CurrentBoundingRectangle(RECT*) per header;
        // rect repr(C) seukuran RECT.
        #[allow(unsafe_code)]
        let hr = unsafe {
            let function: extern "system" fn(*mut ComObject, *mut Rect) -> HResult =
                std::mem::transmute(slot(element.as_ptr(), 43));
            function(element.as_ptr(), &mut rect)
        };
        if hr < 0 {
            return None;
        }
        bounds_from_edges(rect.left, rect.top, rect.right, rect.bottom)
    }

    /// RuntimeId sebagai teks stabil sesi ini:
    /// GetRuntimeId slot 4 mengembalikan SAFEARRAY int.
    /// Array dibaca berbatas lalu dihancurkan tepat sekali.
    fn get_runtime_id(element: &ComPtr) -> String {
        let mut array: *mut c_void = std::ptr::null_mut();
        // SAFETY: element hidup; slot 4
        // GetRuntimeId(SAFEARRAY**) per header; array
        // tempat tulis SAFEARRAY milik kita bila sukses.
        #[allow(unsafe_code)]
        let hr = unsafe {
            let function: extern "system" fn(*mut ComObject, *mut *mut c_void) -> HResult =
                std::mem::transmute(slot(element.as_ptr(), 4));
            function(element.as_ptr(), &mut array)
        };
        if hr < 0 || array.is_null() {
            destroy_safearray(array);
            return String::new();
        }
        // Bentuk SAFEARRAY divalidasi sebelum elemennya
        // dibaca sebagai i32: provider yang mengembalikan
        // dimensi/tipe/ukuran elemen lain tidak boleh
        // ditafsirkan ulang sebagai RuntimeId.
        // SAFETY: array SAFEARRAY milik kita yang belum
        // dihancurkan; SafeArrayGetDim hanya membaca
        // deskriptor array itu.
        #[allow(unsafe_code)]
        let dimensions = unsafe { SafeArrayGetDim(array) };
        let mut vartype = 0u16;
        // SAFETY: array SAFEARRAY milik kita dan vartype
        // tempat tulis u16 yang hidup selama panggilan.
        #[allow(unsafe_code)]
        let hr_vartype = unsafe { SafeArrayGetVartype(array, &mut vartype) };
        // SAFETY: array SAFEARRAY milik kita yang belum
        // dihancurkan; SafeArrayGetElemsize hanya membaca
        // deskriptor array itu.
        #[allow(unsafe_code)]
        let element_size = unsafe { SafeArrayGetElemsize(array) };
        if dimensions != 1 || hr_vartype < 0 || vartype != VT_I4 || element_size != 4 {
            destroy_safearray(array);
            return String::new();
        }
        let mut lower = 0i32;
        let mut upper = -1i32;
        // SAFETY: array SAFEARRAY milik kita; bound tempat
        // tulis i32 yang hidup selama panggilan.
        #[allow(unsafe_code)]
        let hr_lower = unsafe { SafeArrayGetLBound(array, 1, &mut lower) };
        // SAFETY: sama seperti di atas untuk batas atas.
        #[allow(unsafe_code)]
        let hr_upper = unsafe { SafeArrayGetUBound(array, 1, &mut upper) };
        let mut parts = Vec::new();
        if hr_lower >= 0 && hr_upper >= 0 && upper >= lower {
            let count = (i64::from(upper) - i64::from(lower) + 1).clamp(0, 64) as usize;
            let mut data: *mut c_void = std::ptr::null_mut();
            // SAFETY: array milik kita dan data tempat tulis
            // penunjuk elemen SAFEARRAY int.
            #[allow(unsafe_code)]
            let hr_access = unsafe { SafeArrayAccessData(array, &mut data) };
            if hr_access >= 0 {
                if !data.is_null() {
                    // SAFETY: data menunjuk count int pertama
                    // SAFEARRAY (count dibatasi batas array
                    // sebenarnya di atas); hanya dibaca.
                    #[allow(unsafe_code)]
                    let values = unsafe { std::slice::from_raw_parts(data as *const i32, count) };
                    parts = values.iter().map(i32::to_string).collect();
                }
                // Akses yang berhasil wajib ditutup tepat
                // sekali sebelum destroy, termasuk bila
                // provider mengembalikan data null.
                // SAFETY: SafeArrayAccessData baru saja
                // berhasil atas array milik kita.
                #[allow(unsafe_code)]
                unsafe {
                    SafeArrayUnaccessData(array);
                }
            }
        }
        destroy_safearray(array);
        parts.join(".")
    }

    fn get_pattern(element: &ComPtr, pattern_id: i32) -> Option<ComPtr> {
        let mut raw: *mut ComObject = std::ptr::null_mut();
        // SAFETY: element hidup; slot 16
        // GetCurrentPattern(PATTERNID, IUnknown**) per
        // header; raw tempat tulis antarmuka pattern.
        #[allow(unsafe_code)]
        let hr = unsafe {
            let function: extern "system" fn(*mut ComObject, i32, *mut *mut ComObject) -> HResult =
                std::mem::transmute(slot(element.as_ptr(), 16));
            function(element.as_ptr(), pattern_id, &mut raw)
        };
        if hr < 0 || raw.is_null() {
            release_raw(raw);
            None
        } else {
            Some(ComPtr(raw))
        }
    }

    fn pattern_call(
        pattern: &ComPtr,
        what: &str,
        token: u64,
    ) -> Result<(), ElementBackendError> {
        // Berhenti darurat dicek pekerja tepat sebelum
        // Invoke/Select/Toggle: token generasi yang berubah
        // sesudah pekerjaan dimulai membatalkan aksi ini
        // walau resume() sudah menekan flag abort lagi.
        crate::desktop::cek_token_berhenti_darurat(token).map_err(|reason| {
            ElementBackendError::new("dihentikan_darurat", reason)
        })?;
        // SAFETY: pattern antarmuka Invoke/SelectionItem/
        // Toggle hidup; slot 3 masing-masing Invoke/Select/
        // Toggle tanpa argumen per header SDK.
        #[allow(unsafe_code)]
        let hr = unsafe {
            let function: extern "system" fn(*mut ComObject) -> HResult =
                std::mem::transmute(slot(pattern.as_ptr(), 3));
            function(pattern.as_ptr())
        };
        check(what, hr)
    }

    fn set_focus(element: &ComPtr) -> Result<(), ElementBackendError> {
        // SAFETY: element hidup; slot 3 SetFocus() per
        // header SDK.
        #[allow(unsafe_code)]
        let hr = unsafe {
            let function: extern "system" fn(*mut ComObject) -> HResult =
                std::mem::transmute(slot(element.as_ptr(), 3));
            function(element.as_ptr())
        };
        check("IUIAutomationElement::SetFocus", hr)
    }

    fn value_is_read_only(pattern: &ComPtr) -> Option<bool> {
        let mut value = 0i32;
        // SAFETY: pattern Value hidup; slot 5
        // get_CurrentIsReadOnly(BOOL*) per header.
        #[allow(unsafe_code)]
        let hr = unsafe {
            let function: extern "system" fn(*mut ComObject, *mut i32) -> HResult =
                std::mem::transmute(slot(pattern.as_ptr(), 5));
            function(pattern.as_ptr(), &mut value)
        };
        (hr >= 0).then_some(value != 0)
    }

    fn value_set(
        pattern: &ComPtr,
        text: &str,
        token: u64,
    ) -> Result<(), ElementBackendError> {
        let bstr = make_bstr(text)?;
        // Token darurat dicek tepat sebelum SetValue;
        // BSTR yang sudah dialokasi dibebaskan pada batal.
        if let Err(reason) = crate::desktop::cek_token_berhenti_darurat(token) {
            free_bstr(bstr);
            return Err(ElementBackendError::new("dihentikan_darurat", reason));
        }
        // SAFETY: pattern Value hidup; slot 3
        // SetValue(BSTR) per header; bstr milik kita dan
        // hidup selama panggilan (provider menyalinnya).
        #[allow(unsafe_code)]
        let hr = unsafe {
            let function: extern "system" fn(*mut ComObject, *mut u16) -> HResult =
                std::mem::transmute(slot(pattern.as_ptr(), 3));
            function(pattern.as_ptr(), bstr)
        };
        free_bstr(bstr);
        check("IUIAutomationValuePattern::SetValue", hr)
    }

    /// Apakah isi kolom persis sama dengan teks, dibaca
    /// tanpa pemotongan nama elemen: panjang BSTR wajib
    /// sama persis dan unitnya sama. Awalan terpotong
    /// bukan keberhasilan. `None` = nilai tidak terbaca.
    fn value_matches(pattern: &ComPtr, text: &str) -> Option<bool> {
        let mut bstr: *mut u16 = std::ptr::null_mut();
        // SAFETY: pattern Value hidup; slot 4
        // get_CurrentValue(BSTR*) per header.
        #[allow(unsafe_code)]
        let hr = unsafe {
            let function: extern "system" fn(*mut ComObject, *mut *mut u16) -> HResult =
                std::mem::transmute(slot(pattern.as_ptr(), 4));
            function(pattern.as_ptr(), &mut bstr)
        };
        if hr < 0 {
            free_bstr(bstr);
            return None;
        }
        if bstr.is_null() {
            return Some(text.is_empty());
        }
        // SAFETY: bstr bukan null dari getter COM dan masih
        // dimiliki kita; SysStringLen membaca awalan panjang.
        #[allow(unsafe_code)]
        let len = unsafe { SysStringLen(bstr) } as usize;
        let matches = if len == text.encode_utf16().count() {
            // SAFETY: BSTR memuat len unit UTF-16 dan irisan
            // hanya dibaca selama BSTR belum bebas; isi kolom
            // tidak disalin ke String/audit/bridge.
            #[allow(unsafe_code)]
            let units = unsafe { std::slice::from_raw_parts(bstr, len) };
            exact_value_matches(units, text)
        } else {
            false
        };
        free_bstr(bstr);
        Some(matches)
    }

    struct Enumerated {
        window: WindowSnapshot,
        elements: Vec<ElementSnapshot>,
        // Elemen COM segar sejajar elements, hanya hidup
        // di thread pekerja untuk aksi yang sama.
        live: Vec<ComPtr>,
        truncated: bool,
        hwnd: usize,
        process_id: u32,
    }

    fn read_snapshot(
        automation: &Automation,
        element: &ComPtr,
        snapshot_id: &str,
        runtime_id: &str,
    ) -> Option<ElementSnapshot> {
        let control_type = get_i32(element, 21)?;
        let role = role_from_uia_control_type(control_type)?;
        let name = get_bstr(element, 23);
        let automation_id = get_bstr(element, 29);
        // Identitas platform: AutomationId bila ada (stabil
        // antar snapshot), selain itu RuntimeId sesi ini.
        // Keduanya hanya lokal; bridge melihat nomor saja.
        let element_id = if !automation_id.trim().is_empty() {
            format!("aid:{automation_id}")
        } else if !runtime_id.is_empty() {
            format!("rid:{runtime_id}")
        } else {
            String::new()
        };
        let enabled = get_bool(element, 28).unwrap_or(false);
        let offscreen = get_bool(element, 38).unwrap_or(false);
        let focused = get_bool(element, 26).unwrap_or(false);
        let bounds = get_bounds(element);
        // Batch hemat panggilan COM: properti dibaca sekali
        // per elemen dalam satu telusur, dan pattern hanya
        // ditanya yang relevan perannya (kolom: Value saja;
        // kontrol aktivasi: Invoke/SelectionItem/Toggle).
        // Ini setara tujuan CacheRequest — mengurangi RPC
        // provider per elemen — tanpa menyimpan cache COM
        // basi antar snapshot.
        let is_field = role == ElementRole::TextField;
        let invoke = !is_field && get_pattern(element, PATTERN_INVOKE).is_some();
        let selection = !is_field && get_pattern(element, PATTERN_SELECTION_ITEM).is_some();
        let toggle = !is_field && get_pattern(element, PATTERN_TOGGLE).is_some();
        let value_writable = is_field
            && get_pattern(element, PATTERN_VALUE)
                .is_some_and(|pattern| value_is_read_only(&pattern) != Some(true));
        let actions: Vec<String> = uia_actions(invoke, selection, toggle, value_writable, is_field)
            .iter()
            .map(|action| (*action).to_string())
            .collect();
        Some(ElementSnapshot {
            snapshot_id: snapshot_id.to_string(),
            element_id,
            app: automation.app.clone(),
            window_id: automation.window.id.clone(),
            role,
            name,
            enabled,
            visible: !offscreen,
            focused,
            bounds,
            actions,
            // Isi kolom tidak dibaca ke snapshot (termasuk
            // kolom sandi): verifikasi ketik membaca nilai
            // sesaat di thread pekerja saja.
            value: None,
        })
    }

    /// Enumerasi keturunan jendela foreground dengan
    /// TreeWalker kontrol: telusur manual berbatas
    /// node/kedalaman/anak, bukan FindAll tanpa batas
    /// yang mengembalikan array raksasa sekaligus.
    fn enumerate(automation: Automation) -> Result<Enumerated, ElementBackendError> {
        // Walker diperoleh dari objek IUIAutomation yang sama
        // dengan yang dipakai connect: satu aktivasi COM per
        // operasi, di apartment pekerja yang sama.
        let mut walker_raw: *mut ComObject = std::ptr::null_mut();
        // SAFETY: automation.automation IUIAutomation hidup;
        // slot 14 get_ControlViewWalker(IUIAutomationTreeWalker**)
        // per header; walker_raw tempat tulis antarmuka.
        #[allow(unsafe_code)]
        let hr = unsafe {
            let function: extern "system" fn(*mut ComObject, *mut *mut ComObject) -> HResult =
                std::mem::transmute(slot(automation.automation.as_ptr(), 14));
            function(automation.automation.as_ptr(), &mut walker_raw)
        };
        if hr < 0 {
            release_raw(walker_raw);
            return Err(hr_error("IUIAutomation::ControlViewWalker", hr));
        }
        if walker_raw.is_null() {
            return Err(ElementBackendError::unavailable(
                "UI Automation Windows",
                "ControlViewWalker kosong",
            ));
        }
        let walker = ComPtr(walker_raw);
        let snapshot_id = crate::sha256::random_hex(8);
        let mut out = Enumerated {
            window: automation.window.clone(),
            elements: Vec::new(),
            live: Vec::new(),
            truncated: false,
            hwnd: automation.hwnd,
            process_id: automation.process_id,
        };
        let mut visited = 0usize;
        // Anggaran anak yang diperoleh dari provider: rantai
        // sibling tiap node tidak boleh mengubah batas 4.000
        // node menjadi jutaan panggilan COM/tumpukan raksasa.
        let mut obtained = 0usize;
        // Tumpukan telusur eksplisit: (elemen, kedalaman).
        // Anak didorong terbalik supaya urutan = urutan
        // pohon. Setiap elemen di tumpukan dimiliki kita.
        // RuntimeId yang sudah ditelusuri: provider yang
        // mengembalikan leluhur sebagai anak (siklus) atau
        // node yang sama berulang tidak ditelusuri lagi dan
        // tidak menggandakan elemen.
        let mut seen_runtime_ids = std::collections::HashSet::new();
        let root_runtime_id = get_runtime_id(&automation.root);
        if !root_runtime_id.is_empty() {
            seen_runtime_ids.insert(root_runtime_id);
        }
        let mut stack: Vec<(ComPtr, usize)> = Vec::with_capacity(256);
        let mut scratch: Vec<ComPtr> = Vec::with_capacity(64);
        push_children(
            &walker,
            &automation.root,
            1,
            &mut stack,
            &mut scratch,
            &mut obtained,
            &mut out.truncated,
        );
        while let Some((element, depth)) = stack.pop() {
            if visited >= MAX_ELEMENT_NODES_VISITED
                || depth > crate::elements::adaptive_budget(visited).max_depth
            {
                out.truncated = true;
                continue;
            }
            visited += 1;
            let runtime_id = get_runtime_id(&element);
            if !runtime_id.is_empty() && !seen_runtime_ids.insert(runtime_id.clone()) {
                // Siklus/duplikat RuntimeId: berhenti di node
                // ini, mengaku terpotong, jangan telusuri
                // anaknya lagi.
                out.truncated = true;
                continue;
            }
            if let Some(snapshot) = read_snapshot(&automation, &element, &snapshot_id, &runtime_id)
            {
                if out.elements.len() >= crate::elements::adaptive_budget(visited).max_results {
                    // Daftar penuh menurut anggaran adaptif:
                    // berhenti membaca provider, mengaku
                    // terpotong, bukan menelusuri sisa pohon.
                    out.truncated = true;
                    break;
                } else {
                    out.elements.push(snapshot);
                    // Simpan elemen hidup sejajar hanya bila
                    // snapshotnya masuk daftar; AddRef lewat
                    // slot 1 supaya kepemilikan tumpukan dan
                    // daftar terpisah.
                    // SAFETY: element antarmuka hidup; slot 1
                    // IUnknown::AddRef menaikkan refcount
                    // untuk ComPtr kedua di daftar live.
                    #[allow(unsafe_code)]
                    unsafe {
                        let add_ref: extern "system" fn(*mut ComObject) -> u32 =
                            std::mem::transmute(slot(element.as_ptr(), 1));
                        add_ref(element.as_ptr());
                    }
                    out.live.push(ComPtr(element.as_ptr()));
                }
            }
            if depth < MAX_ELEMENT_DEPTH {
                push_children(
                    &walker,
                    &element,
                    depth + 1,
                    &mut stack,
                    &mut scratch,
                    &mut obtained,
                    &mut out.truncated,
                );
            } else if has_child(&walker, &element) {
                out.truncated = true;
            }
        }
        drop(walker);
        drop(automation);
        Ok(out)
    }

    fn has_child(walker: &ComPtr, element: &ComPtr) -> bool {
        first_child(walker, element).is_some()
    }

    fn first_child(walker: &ComPtr, element: &ComPtr) -> Option<ComPtr> {
        let mut raw: *mut ComObject = std::ptr::null_mut();
        // SAFETY: walker TreeWalker dan element hidup;
        // slot 4 GetFirstChildElement(element, out**)
        // per header; raw tempat tulis antarmuka anak.
        #[allow(unsafe_code)]
        let hr = unsafe {
            let function: extern "system" fn(
                *mut ComObject,
                *mut ComObject,
                *mut *mut ComObject,
            ) -> HResult = std::mem::transmute(slot(walker.as_ptr(), 4));
            function(walker.as_ptr(), element.as_ptr(), &mut raw)
        };
        if hr < 0 || raw.is_null() {
            release_raw(raw);
            None
        } else {
            Some(ComPtr(raw))
        }
    }

    fn next_sibling(walker: &ComPtr, element: &ComPtr) -> Option<ComPtr> {
        let mut raw: *mut ComObject = std::ptr::null_mut();
        // SAFETY: sama seperti first_child untuk slot 6
        // GetNextSiblingElement(element, out**).
        #[allow(unsafe_code)]
        let hr = unsafe {
            let function: extern "system" fn(
                *mut ComObject,
                *mut ComObject,
                *mut *mut ComObject,
            ) -> HResult = std::mem::transmute(slot(walker.as_ptr(), 6));
            function(walker.as_ptr(), element.as_ptr(), &mut raw)
        };
        if hr < 0 || raw.is_null() {
            release_raw(raw);
            None
        } else {
            Some(ComPtr(raw))
        }
    }

    fn push_children(
        walker: &ComPtr,
        parent: &ComPtr,
        depth: usize,
        stack: &mut Vec<(ComPtr, usize)>,
        scratch: &mut Vec<ComPtr>,
        obtained: &mut usize,
        truncated: &mut bool,
    ) {
        // Buffer anak dipakai ulang antar node (scratch),
        // bukan alokasi Vec baru per elemen pohon. Total anak
        // yang diperoleh dan ukuran tumpukan berbatas keras:
        // pohon bercabang raksasa/siklus sibling provider
        // tidak menumbuhkan memori atau panggilan tanpa batas.
        scratch.clear();
        let children = scratch;
        let mut current = first_child(walker, parent);
        while let Some(child) = current {
            if children.len() >= MAX_ELEMENT_CHILDREN
                || *obtained >= MAX_ELEMENT_NODES_VISITED * 2
                || stack.len() + children.len() >= MAX_ELEMENT_NODES_VISITED
            {
                *truncated = true;
                break;
            }
            *obtained += 1;
            current = next_sibling(walker, &child);
            children.push(child);
        }
        while let Some(child) = children.pop() {
            stack.push((child, depth));
        }
    }

    // ---- Thread pekerja + timeout pemanggil ----

    /// Slot pekerja yang sedang berjalan atau macet di
    /// provider. Slot diklaim atomik sebelum thread dibuat
    /// dan dilepas tepat sekali oleh pekerja saat ia benar-
    /// benar kembali — termasuk sesudah pemanggil timeout —
    /// jadi batasnya tidak bisa dilampaui balapan antar
    /// pemanggil dan stall sesaat tidak mematikan backend
    /// selamanya.
    static WORKER_SLOTS: AtomicUsize = AtomicUsize::new(0);
    const MAX_WORKER_SLOTS: usize = 4;

    /// Penjaga satu slot pekerja terklaim: dilepas tepat sekali
    /// saat penjaga jatuh, termasuk panic pekerja (unwind) dan
    /// kegagalan spawn (closure yang memuat penjaga jatuh).
    /// Pelepasan manual sesudah pekerjaan selesai akan bocor
    /// selamanya bila pekerja panic sebelum baris itu.
    struct SlotGuard;

    impl Drop for SlotGuard {
        fn drop(&mut self) {
            WORKER_SLOTS.fetch_sub(1, Ordering::SeqCst);
        }
    }

    enum Job {
        Elements,
        Windows,
        Grounding,
        Activate(ElementIdentity),
        TypeIn(ElementIdentity, String),
    }

    enum JobResult {
        Elements(Vec<ElementSnapshot>, bool),
        Windows(Vec<WindowSnapshot>),
        Grounding(Vec<GroundingElement>, bool),
        Unit,
    }

    fn run_job(job: Job) -> Result<JobResult, ElementBackendError> {
        // Token generasi darurat ditangkap di pemanggil
        // sebelum pekerja jalan; pekerja mengeceknya tepat
        // sebelum aksi yang tidak bisa ditarik.
        let token = crate::desktop::token_berhenti_darurat();
        let aksi = matches!(job, Job::Activate(_) | Job::TypeIn(_, _));
        // Klaim slot satu operasi atomik: tidak ada jendela
        // cek-lalu-tambah yang bisa dilampaui pemanggil lain.
        let mut slots = WORKER_SLOTS.load(Ordering::SeqCst);
        let claimed = loop {
            if slots >= MAX_WORKER_SLOTS {
                break false;
            }
            match WORKER_SLOTS.compare_exchange_weak(
                slots,
                slots + 1,
                Ordering::SeqCst,
                Ordering::SeqCst,
            ) {
                Ok(_) => break true,
                Err(actual) => slots = actual,
            }
        };
        if !claimed {
            return Err(ElementBackendError::new(
                "worker_macet",
                "terlalu banyak thread pekerja UIA yang berjalan/macet di provider; backend elemen menolak jujur sampai pekerja kembali",
            ));
        }
        // Penjaga dibuat sesudah klaim berhasil dan pindah ke
        // pekerja: slot dilepas Drop-nya tepat sekali apa pun
        // hasil/timeout pemanggil/panic pekerja.
        let slot_guard = SlotGuard;
        let (sender, receiver) = mpsc::channel();
        std::thread::spawn(move || {
            let _slot_guard = slot_guard;
            let result = run_job_in_apartment(job, token);
            let _ = sender.send(result);
        });
        match receiver.recv_timeout(Duration::from_millis(ELEMENT_BACKEND_TIMEOUT_MS)) {
            Ok(result) => result,
            Err(mpsc::RecvTimeoutError::Timeout) if aksi => {
                // Timeout aksi bukan kegagalan bersih:
                // pekerja mungkin sudah memanggil pattern/
                // SetValue/SendInput sesudah batas tunggu.
                // Hasil dinyatakan tidak pasti jujur.
                Err(ElementBackendError::new(
                    "timeout_tidak_pasti",
                    "aksi UI Automation melewati batas tunggu; hasil tidak pasti, aksi mungkin sudah berjalan di provider, periksa keadaan elemen sebelum mengulang",
                ))
            }
            Err(mpsc::RecvTimeoutError::Timeout) => {
                Err(ElementBackendError::timeout("UI Automation Windows"))
            }
            Err(mpsc::RecvTimeoutError::Disconnected) => Err(ElementBackendError::new(
                "worker_putus",
                "thread pekerja UIA berhenti tanpa hasil",
            )),
        }
    }

    fn run_job_in_apartment(job: Job, token: u64) -> Result<JobResult, ElementBackendError> {
        // SAFETY: thread pekerja baru ini belum
        // menginisialisasi COM; reserved null dan model
        // multithreaded adalah pemakaian CoInitializeEx
        // yang sah. CoUninitialize dipanggil berpasangan
        // di bawah hanya bila inisialisasi milik kita.
        #[allow(unsafe_code)]
        let hr = unsafe { CoInitializeEx(std::ptr::null_mut(), COINIT_MULTITHREADED) };
        if hr == RPC_E_CHANGED_MODE {
            // Thread sudah berapartment lain: pakai apa
            // adanya, jangan CoUninitialize milik orang.
            return run_job_connected(job, token);
        }
        if hr != S_OK && hr != S_FALSE {
            return Err(hr_error("CoInitializeEx", hr));
        }
        let result = run_job_connected(job, token);
        // SAFETY: berpasangan dengan CoInitializeEx sukses
        // di thread ini; semua ComPtr pekerjaan sudah
        // jatuh dari cakupan di dalam run_job_connected.
        #[allow(unsafe_code)]
        unsafe {
            CoUninitialize();
        }
        result
    }

    fn run_job_connected(job: Job, token: u64) -> Result<JobResult, ElementBackendError> {
        match job {
            Job::Windows => {
                let automation = Automation::connect()?;
                Ok(JobResult::Windows(vec![automation.window.clone()]))
            }
            Job::Elements => {
                let enumerated = enumerate(Automation::connect()?)?;
                Ok(JobResult::Elements(
                    enumerated.elements,
                    enumerated.truncated,
                ))
            }
            Job::Grounding => {
                let enumerated = enumerate(Automation::connect()?)?;
                let window = enumerated.window.clone();
                let truncated = enumerated.truncated;
                let grounding = enumerated
                    .elements
                    .into_iter()
                    .map(|element| {
                        let mut item = GroundingElement::new(element);
                        item.window = Some(window.clone());
                        item
                    })
                    .collect();
                Ok(JobResult::Grounding(grounding, truncated))
            }
            Job::Activate(identity) => activate_connected(&identity, token).map(|()| JobResult::Unit),
            Job::TypeIn(identity, text) => {
                type_connected(&identity, &text, token).map(|()| JobResult::Unit)
            }
        }
    }

    /// Cari elemen hidup yang identitasnya persis tepat
    /// satu di enumerasi segar. Sidik jari keadaan ikut
    /// diverifikasi lewat snapshot segar: aktif/terlihat
    /// wajib, dan identitas (termasuk batas) wajib sama.
    fn find_live<'a>(
        enumerated: &'a Enumerated,
        identity: &ElementIdentity,
    ) -> Result<&'a ComPtr, ElementBackendError> {
        if !identity.siap_untuk_aksi() {
            return Err(ElementBackendError::new(
                "identitas_tidak_stabil",
                "identitas elemen tidak stabil (tanpa id elemen dan tanpa bounds); aksi batal agar tidak mengenai elemen pengganti",
            ));
        }
        let matches: Vec<usize> = enumerated
            .elements
            .iter()
            .enumerate()
            .filter(|(_, element)| identity.matches(element))
            .map(|(index, _)| index)
            .collect();
        match matches.len() {
            0 => Err(ElementBackendError::gone("elemen UIA")),
            1 => {
                let index = matches[0];
                let element = &enumerated.elements[index];
                if !element.visible {
                    return Err(ElementBackendError::new(
                        "elemen_tersembunyi",
                        "elemen UIA tersembunyi (offscreen) saat diverifikasi ulang; batal",
                    ));
                }
                if !element.enabled {
                    return Err(ElementBackendError::new(
                        "elemen_nonaktif",
                        "elemen UIA nonaktif saat diverifikasi ulang; batal",
                    ));
                }
                enumerated
                    .live
                    .get(index)
                    .ok_or_else(|| ElementBackendError::gone("elemen UIA"))
            }
            n => Err(ElementBackendError::new(
                "elemen_ambigu",
                format!("ada {n} elemen UIA beridentitas sama; batal, sebutkan pembedanya"),
            )),
        }
    }

    /// Jendela yang dienumerasi wajib masih foreground tepat
    /// sebelum aksi: foreground yang berpindah selama
    /// enumerasi membatalkan aksi ke jendela lama.
    fn ensure_foreground(enumerated: &Enumerated) -> Result<(), ElementBackendError> {
        // SAFETY: GetForegroundWindow tanpa argumen; hasilnya
        // handle jendela foreground sekarang atau null.
        #[allow(unsafe_code)]
        let foreground = unsafe { GetForegroundWindow() };
        if foreground as usize != enumerated.hwnd {
            return Err(ElementBackendError::changed(
                "jendela foreground UIA (berpindah selama enumerasi)",
            ));
        }
        let mut process_id = 0u32;
        // SAFETY: foreground sama dengan HWND enumerasi dan
        // process_id tempat tulis yang hidup selama panggilan.
        #[allow(unsafe_code)]
        let thread_id = unsafe { GetWindowThreadProcessId(foreground, &mut process_id) };
        if thread_id == 0 || process_id != enumerated.process_id {
            return Err(ElementBackendError::changed(
                "pemilik jendela foreground UIA",
            ));
        }
        Ok(())
    }

    fn activate_connected(identity: &ElementIdentity, token: u64) -> Result<(), ElementBackendError> {
        let enumerated = enumerate(Automation::connect()?)?;
        let element = find_live(&enumerated, identity)?;
        ensure_foreground(&enumerated)?;
        // Urutan semantik: Invoke, lalu SelectionItem,
        // lalu Toggle. Tidak ada klik koordinat pengganti:
        // elemen tanpa pattern aktivasi gagal jujur.
        if let Some(pattern) = get_pattern(element, PATTERN_INVOKE) {
            return pattern_call(&pattern, "IUIAutomationInvokePattern::Invoke", token);
        }
        if let Some(pattern) = get_pattern(element, PATTERN_SELECTION_ITEM) {
            return pattern_call(&pattern, "IUIAutomationSelectionItemPattern::Select", token);
        }
        if let Some(pattern) = get_pattern(element, PATTERN_TOGGLE) {
            return pattern_call(&pattern, "IUIAutomationTogglePattern::Toggle", token);
        }
        Err(ElementBackendError::new(
            "aksi_tidak_didukung",
            "elemen UIA tidak menyediakan Invoke/SelectionItem/Toggle; aktivasi gagal jujur tanpa klik koordinat pengganti",
        ))
    }

    fn type_connected(identity: &ElementIdentity, text: &str, token: u64) -> Result<(), ElementBackendError> {
        let enumerated = enumerate(Automation::connect()?)?;
        let element = find_live(&enumerated, identity)?;
        ensure_foreground(&enumerated)?;
        if let Some(pattern) = get_pattern(element, PATTERN_VALUE) {
            if value_is_read_only(&pattern) == Some(true) {
                return Err(ElementBackendError::new(
                    "kolom_hanya_baca",
                    "kolom UIA hanya-baca (ValuePattern IsReadOnly); teks tidak diketik",
                ));
            }
            // Semantik "ketik di kolom": isi kolom menjadi
            // teks persis. SetFocus dulu supaya provider
            // yang mensyaratkan fokus menerima nilai, lalu
            // SetValue atomik, lalu baca ulang verifikasi.
            let _ = set_focus(element);
            ensure_foreground(&enumerated)?;
            value_set(&pattern, text, token)?;
            // Kolom sandi (IsPassword slot 35) tidak
            // mengembalikan isi aslinya lewat ValuePattern;
            // verifikasi isi dilewati untuknya, pengakuan
            // SetValue yang dipakai. Kolom lain wajib terbaca
            // persis sama: awalan terpotong dan nilai yang
            // tidak terbaca (None) sama-sama kegagalan.
            if get_bool(element, 35) != Some(true) && value_matches(&pattern, text) != Some(true) {
                return Err(ElementBackendError::new(
                    "verifikasi_gagal",
                    "isi kolom sesudah SetValue tidak sama dengan teks persis; hasil dinyatakan tidak terverifikasi",
                ));
            }
            return Ok(());
        }
        // Tanpa ValuePattern: fokus elemen persis ini, lalu
        // ketik lewat jalur SendInput yang sama dengan
        // perintah ketik biasa (penjaga foregroundnya
        // memeriksa penerima sebelum dan sesudah).
        set_focus(element)?;
        // Fokus elemen persis wajib terbukti (HasKeyboardFocus
        // elemen ini sendiri), bukan sekadar SetFocus mengaku
        // sukses: pindah kolom sekelas terdeteksi di sini dan
        // antar-batch lewat pemeriksa yang sama.
        let pemeriksa_fokus = || -> Result<(), String> {
            if get_bool(element, 26) == Some(true) {
                Ok(())
            } else {
                Err(
                    "fokus keyboard terbaca bukan di kolom target persis; sisa teks dibatalkan"
                        .to_string(),
                )
            }
        };
        pemeriksa_fokus().map_err(|reason| {
            ElementBackendError::new("fokus_tidak_terverifikasi", reason)
        })?;
        // Fokus bisa memindahkan foreground; periksa ulang
        // tepat sebelum SendInput supaya teks tidak masuk ke
        // jendela lain.
        ensure_foreground(&enumerated)?;
        crate::desktop::cek_token_berhenti_darurat(token).map_err(|reason| {
            ElementBackendError::new("dihentikan_darurat", reason)
        })?;
        crate::desktop::windows_type_text_terikat(text, token, &pemeriksa_fokus)
    }

    pub fn elements() -> Result<Vec<ElementSnapshot>, ElementBackendError> {
        Ok(elements_with_truncation()?.0)
    }

    pub fn elements_with_truncation() -> Result<(Vec<ElementSnapshot>, bool), ElementBackendError> {
        match run_job(Job::Elements)? {
            JobResult::Elements(elements, truncated) => Ok((elements, truncated)),
            _ => Err(ElementBackendError::new(
                "worker_putus",
                "hasil pekerja UIA tidak cocok",
            )),
        }
    }

    pub fn windows() -> Result<Vec<WindowSnapshot>, ElementBackendError> {
        match run_job(Job::Windows)? {
            JobResult::Windows(windows) => Ok(windows),
            _ => Err(ElementBackendError::new(
                "worker_putus",
                "hasil pekerja UIA tidak cocok",
            )),
        }
    }

    pub fn grounding() -> Result<Vec<GroundingElement>, ElementBackendError> {
        Ok(grounding_with_truncation()?.0)
    }

    pub fn grounding_with_truncation() -> Result<(Vec<GroundingElement>, bool), ElementBackendError>
    {
        match run_job(Job::Grounding)? {
            JobResult::Grounding(grounding, truncated) => Ok((grounding, truncated)),
            _ => Err(ElementBackendError::new(
                "worker_putus",
                "hasil pekerja UIA tidak cocok",
            )),
        }
    }

    pub fn activate(identity: &ElementIdentity) -> Result<(), ElementBackendError> {
        match run_job(Job::Activate(identity.clone()))? {
            JobResult::Unit => Ok(()),
            _ => Err(ElementBackendError::new(
                "worker_putus",
                "hasil pekerja UIA tidak cocok",
            )),
        }
    }

    pub fn type_in(identity: &ElementIdentity, text: &str) -> Result<(), ElementBackendError> {
        match run_job(Job::TypeIn(identity.clone(), text.to_string()))? {
            JobResult::Unit => Ok(()),
            _ => Err(ElementBackendError::new(
                "worker_putus",
                "hasil pekerja UIA tidak cocok",
            )),
        }
    }
}
