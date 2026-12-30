//! SEMAR v0.9.9 — Pembaca Pohon Kontrol Jendela Windows (Fallback HWND `user32.dll`).
//!
//! Catatan arsitektur:
//! - Modul ini adalah **fallback HWND ringan** (zero-COM, Pure Rust) di bawah COM UI Automation
//!   penuh. Cocok untuk kontrol Win32 klasik; untuk aplikasi Electron/Chromium/UWP yang tidak
//!   mengekspose anak HWND, gunakan jalur COM UIA atau fallback Vision.
//! - Ringkasan teks UI selalu diredaksi lewat `redaksi_rahasia_teks` agar judul jendela yang
//!   memuat OTP/token/kata sandi tidak bocor ke prompt LLM.

use std::fmt;

use crate::skill_memory_engine::redaksi_rahasia_teks;

pub const MAKS_ELEMEN_UI_DEFAULT: usize = 128;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct KotakLayar {
    pub kiri: i32,
    pub atas: i32,
    pub kanan: i32,
    pub bawah: i32,
}

impl KotakLayar {
    pub fn lebar(&self) -> i32 {
        self.kanan.saturating_sub(self.kiri).max(0)
    }

    pub fn tinggi(&self) -> i32 {
        self.bawah.saturating_sub(self.atas).max(0)
    }

    pub fn titik_tengah(&self) -> (i32, i32) {
        (
            self.kiri.saturating_add(self.lebar() / 2),
            self.atas.saturating_add(self.tinggi() / 2),
        )
    }
}

#[derive(Debug, Clone)]
pub struct ElemenUi {
    pub nama: String,
    pub kelas: String,
    pub kotak: KotakLayar,
    pub terlihat: bool,
    pub aktif: bool,
}

#[derive(Debug, Clone)]
pub struct PohonUiJendela {
    pub judul_jendela: String,
    pub kelas_jendela: String,
    pub kotak_jendela: KotakLayar,
    pub anak: Vec<ElemenUi>,
    pub terpotong: bool,
    pub parsial: bool,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ErrorUia {
    TidakAdaJendelaAktif,
    TidakDidukungDiOsIni(&'static str),
}

impl fmt::Display for ErrorUia {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::TidakAdaJendelaAktif => write!(f, "Tidak ada jendela aktif (foreground)"),
            Self::TidakDidukungDiOsIni(fitur) => {
                write!(f, "Fitur '{fitur}' hanya tersedia di Windows native")
            }
        }
    }
}

fn sanitasi_label_ui(s: &str) -> String {
    let bersih: String = s
        .chars()
        .map(|c| if c.is_control() { ' ' } else { c })
        .take(120)
        .collect();
    redaksi_rahasia_teks(bersih.trim())
}

pub fn cari_elemen_terbaik<'a>(pohon: &'a PohonUiJendela, target: &str) -> Option<&'a ElemenUi> {
    let target_low = target.trim().to_lowercase();
    if target_low.is_empty() {
        return None;
    }
    let mut terbaik: Option<(u32, usize, &'a ElemenUi)> = None;
    for (idx, el) in pohon.anak.iter().enumerate() {
        if !el.terlihat || !el.aktif || el.kotak.lebar() <= 0 || el.kotak.tinggi() <= 0 {
            continue;
        }
        let nama_low = el.nama.to_lowercase();
        let kelas_low = el.kelas.to_lowercase();
        let skor = if nama_low == target_low {
            100
        } else if nama_low.contains(&target_low) {
            70
        } else if kelas_low.contains(&target_low) {
            35
        } else {
            0
        };
        if skor > 0 {
            let ganti = match terbaik {
                None => true,
                Some((s_lama, i_lama, _)) => skor > s_lama || (skor == s_lama && idx < i_lama),
            };
            if ganti {
                terbaik = Some((skor, idx, el));
            }
        }
    }
    terbaik.map(|(_, _, el)| el)
}

pub fn ringkas_pohon_ui(pohon: &PohonUiJendela, maks_baris: usize) -> String {
    let mut out = format!(
        "Jendela: {} [{}] ({}x{})",
        sanitasi_label_ui(&pohon.judul_jendela),
        sanitasi_label_ui(&pohon.kelas_jendela),
        pohon.kotak_jendela.lebar(),
        pohon.kotak_jendela.tinggi(),
    );
    if pohon.terpotong || pohon.parsial {
        out.push_str(" [parsial]");
    }
    for el in pohon.anak.iter().take(maks_baris) {
        if !el.terlihat || !el.aktif {
            continue;
        }
        let (cx, cy) = el.kotak.titik_tengah();
        out.push_str(&format!(
            "\n- {} [{}] @({},{})",
            sanitasi_label_ui(&el.nama),
            sanitasi_label_ui(&el.kelas),
            cx,
            cy
        ));
    }
    out
}

#[cfg(windows)]
mod win_impl {
    use super::*;
    use std::ffi::c_void;
    use std::panic::{catch_unwind, AssertUnwindSafe};

    type Hwnd = *mut c_void;
    type BoolWin = i32;

    #[repr(C)]
    #[derive(Default)]
    struct Rect {
        left: i32,
        top: i32,
        right: i32,
        bottom: i32,
    }

    #[link(name = "user32")]
    extern "system" {
        fn GetForegroundWindow() -> Hwnd;
        fn GetWindowTextW(hwnd: Hwnd, lp_string: *mut u16, n_max_count: i32) -> i32;
        fn GetClassNameW(hwnd: Hwnd, lp_class_name: *mut u16, n_max_count: i32) -> i32;
        fn GetWindowRect(hwnd: Hwnd, lp_rect: *mut Rect) -> BoolWin;
        fn IsWindowVisible(hwnd: Hwnd) -> BoolWin;
        fn IsWindowEnabled(hwnd: Hwnd) -> BoolWin;
        fn EnumChildWindows(
            hwnd_parent: Hwnd,
            lp_enum_func: unsafe extern "system" fn(Hwnd, isize) -> BoolWin,
            l_param: isize,
        ) -> BoolWin;
    }

    fn baca_teks_hwnd(hwnd: Hwnd) -> String {
        let mut buf = [0u16; 256];
        // SAFETY: `buf` adalah buffer UTF-16 valid berukuran 256 elemen.
        #[allow(unsafe_code)]
        let len = unsafe { GetWindowTextW(hwnd, buf.as_mut_ptr(), buf.len() as i32) };
        if len <= 0 {
            return String::new();
        }
        String::from_utf16_lossy(&buf[..(len as usize).min(buf.len())])
    }

    fn baca_kelas_hwnd(hwnd: Hwnd) -> String {
        let mut buf = [0u16; 128];
        // SAFETY: `buf` adalah buffer UTF-16 valid berukuran 128 elemen.
        #[allow(unsafe_code)]
        let len = unsafe { GetClassNameW(hwnd, buf.as_mut_ptr(), buf.len() as i32) };
        if len <= 0 {
            return String::new();
        }
        String::from_utf16_lossy(&buf[..(len as usize).min(buf.len())])
    }

    fn baca_kotak_hwnd(hwnd: Hwnd) -> KotakLayar {
        let mut rc = Rect::default();
        // SAFETY: `&mut rc` adalah pointer `Rect` valid.
        #[allow(unsafe_code)]
        let ok = unsafe { GetWindowRect(hwnd, &mut rc) };
        if ok == 0 {
            return KotakLayar {
                kiri: 0,
                atas: 0,
                kanan: 0,
                bawah: 0,
            };
        }
        KotakLayar {
            kiri: rc.left,
            atas: rc.top,
            kanan: rc.right,
            bawah: rc.bottom,
        }
    }

    struct KonteksEnum {
        anak: Vec<ElemenUi>,
        maks: usize,
        terpotong: bool,
    }

    // Callback Win32 `WNDENUMPROC` (fn aman yang memaksa ke
    // pointer callback unsafe) dengan `catch_unwind` agar panic
    // tidak melintasi FFI; blok unsafe di dalamnya per-statement.
    extern "system" fn enum_child_proc(hwnd: Hwnd, l_param: isize) -> BoolWin {
        if hwnd.is_null() || l_param == 0 {
            return 1;
        }
        let hasil = catch_unwind(AssertUnwindSafe(|| {
            // SAFETY: `l_param` menunjuk ke `KonteksEnum` di stack `baca_pohon_jendela_aktif`.
            #[allow(unsafe_code)]
            let ctx = unsafe { &mut *(l_param as *mut KonteksEnum) };
            // SAFETY: `hwnd` adalah handle jendela anak valid dari `EnumChildWindows`.
            #[allow(unsafe_code)]
            let terlihat = unsafe { IsWindowVisible(hwnd) } != 0;
            if !terlihat {
                return 1;
            }
            let kotak = baca_kotak_hwnd(hwnd);
            if kotak.lebar() <= 0 || kotak.tinggi() <= 0 {
                return 1;
            }
            if ctx.anak.len() >= ctx.maks {
                ctx.terpotong = true;
                return 0;
            }
            // SAFETY: `hwnd` valid selama iterasi callback `EnumChildWindows`.
            #[allow(unsafe_code)]
            let aktif = unsafe { IsWindowEnabled(hwnd) } != 0;
            ctx.anak.push(ElemenUi {
                nama: baca_teks_hwnd(hwnd),
                kelas: baca_kelas_hwnd(hwnd),
                kotak,
                terlihat,
                aktif,
            });
            1
        }));
        hasil.unwrap_or(0)
    }

    pub fn baca_pohon_jendela_aktif(maks_anak: usize) -> Result<PohonUiJendela, ErrorUia> {
        // SAFETY: Panggilan Win32 standar tanpa prasyarat pointer.
        #[allow(unsafe_code)]
        let hwnd = unsafe { GetForegroundWindow() };
        if hwnd.is_null() {
            return Err(ErrorUia::TidakAdaJendelaAktif);
        }
        let mut ctx = KonteksEnum {
            anak: Vec::new(),
            maks: maks_anak.clamp(1, 512),
            terpotong: false,
        };
        let ptr_ctx = (&mut ctx as *mut KonteksEnum) as isize;
        // SAFETY: `ctx` hidup penuh selama `EnumChildWindows` berjalan sinkron.
        #[allow(unsafe_code)]
        let ret = unsafe { EnumChildWindows(hwnd, enum_child_proc, ptr_ctx) };
        let parsial = ctx.terpotong || ret == 0;

        Ok(PohonUiJendela {
            judul_jendela: baca_teks_hwnd(hwnd),
            kelas_jendela: baca_kelas_hwnd(hwnd),
            kotak_jendela: baca_kotak_hwnd(hwnd),
            anak: ctx.anak,
            terpotong: ctx.terpotong,
            parsial,
        })
    }
}

#[cfg(not(windows))]
mod win_impl {
    use super::*;

    pub fn baca_pohon_jendela_aktif(_maks_anak: usize) -> Result<PohonUiJendela, ErrorUia> {
        Err(ErrorUia::TidakDidukungDiOsIni("EnumChildWindows (Win32)"))
    }
}

pub use win_impl::baca_pohon_jendela_aktif;

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn uji_cari_elemen_aktif_dan_redaksi_ringkasan_ui() {
        let pohon = PohonUiJendela {
            judul_jendela: "Browser - token=rahasia123".to_string(),
            kelas_jendela: "Chrome_WidgetWin_1".to_string(),
            kotak_jendela: KotakLayar {
                kiri: 0,
                atas: 0,
                kanan: 1280,
                bawah: 720,
            },
            anak: vec![
                ElemenUi {
                    nama: "Kirim".to_string(),
                    kelas: "Button".to_string(),
                    kotak: KotakLayar {
                        kiri: 10,
                        atas: 10,
                        kanan: 90,
                        bawah: 40,
                    },
                    terlihat: true,
                    aktif: false,
                },
                ElemenUi {
                    nama: "Kirim".to_string(),
                    kelas: "Button".to_string(),
                    kotak: KotakLayar {
                        kiri: 100,
                        atas: 10,
                        kanan: 180,
                        bawah: 40,
                    },
                    terlihat: true,
                    aktif: true,
                },
            ],
            terpotong: false,
            parsial: false,
        };

        let el = cari_elemen_terbaik(&pohon, "kirim").expect("elemen aktif ditemukan");
        assert_eq!(el.kotak.kiri, 100);

        let ringkas = ringkas_pohon_ui(&pohon, 10);
        assert!(!ringkas.contains("rahasia123"));
        assert!(ringkas.contains("[TERREDAKSI]"));
    }
}
