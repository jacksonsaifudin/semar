//! SEMAR v0.9.9 — Tangkapan Mikrofon Windows Native (`winmm.dll`) & VAD Adaptif (Pure Rust).
//!
//! - `WaveFormatEx` memakai `#[repr(C, packed(2))]` dengan compile-time assert 18 byte (ABI Win32).
//! - Batas leak header WinMM (`MAKS_LEAK_HEADER_WINMM = 4`) mencegah OOM pada driver rusak.
//! - Dukungan pembatalan tangkapan (`batal_rekam: &AtomicBool`) agar `/v099/mic/off` dapat
//!   menghentikan tangkapan yang sedang berjalan dalam ~10 ms.
//! - VAD kini melacak lantai derau adaptif (`lantai_derau_rms`) terhadap kebisingan kipas/AC.
//! - Catatan jujur: tangkapan masih berbentuk blok tunggal sinkron (belum thread streaming kontinu); `potong_ke_frame_20ms` menjembatani blok ke pipeline ucapan.

use std::fmt;
use std::sync::atomic::AtomicBool;

pub const SAMPLE_RATE_WHISPER: u32 = 16_000;
pub const MIN_DURASI_REKAM_MS: u32 = 50;
pub const MAKS_DURASI_REKAM_MS: u32 = 5_000;
pub const MAKS_SAMPEL_WAV: usize = 16_000 * 120;
pub const MAKS_LEAK_HEADER_WINMM: usize = 4;

/// Sample rate sah untuk jalur suara: 8.000..=192.000 Hz.
/// Di luar rentang itu galat jujur, bukan dijepit diam-diam.
pub fn validasi_sample_rate(sr: u32) -> Result<u32, ErrorMic> {
    if (8_000..=192_000).contains(&sr) {
        Ok(sr)
    } else {
        Err(ErrorMic::SampleRateTidakValid(sr))
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ErrorMic {
    WinMmGagal { fungsi: &'static str, kode: u32 },
    DurasiTidakValid { durasi_ms: u32, min: u32, maks: u32 },
    DriverTidakStabil { jumlah_leak: usize },
    Dibatalkan,
    Timeout,
    AudioTerlaluPanjang { sampel: usize, maks: usize },
    SampleRateTidakValid(u32),
    TidakDidukungDiOsIni(&'static str),
}

impl fmt::Display for ErrorMic {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::WinMmGagal { fungsi, kode } => {
                write!(f, "WinMM {fungsi} gagal (MMRESULT={kode})")
            }
            Self::DurasiTidakValid {
                durasi_ms,
                min,
                maks,
            } => write!(
                f,
                "Durasi rekam {durasi_ms} ms di luar rentang {min}..={maks} ms"
            ),
            Self::DriverTidakStabil { jumlah_leak } => {
                write!(
                    f,
                    "Driver mic WinMM tidak stabil (leak header mencapai {jumlah_leak})"
                )
            }
            Self::Dibatalkan => write!(f, "Perekaman mikrofon dibatalkan"),
            Self::Timeout => write!(f, "Timeout menunggu buffer mikrofon WinMM selesai"),
            Self::AudioTerlaluPanjang { sampel, maks } => {
                write!(f, "Sampel audio ({sampel}) melebihi batas ({maks})")
            }
            Self::SampleRateTidakValid(sr) => {
                write!(
                    f,
                    "Sample rate {sr} Hz di luar rentang sah 8000..=192000 Hz"
                )
            }
            Self::TidakDidukungDiOsIni(fitur) => {
                write!(f, "Fitur '{fitur}' hanya tersedia di Windows native")
            }
        }
    }
}

pub fn hitung_rms_pcm16(sampel: &[i16]) -> f32 {
    if sampel.is_empty() {
        return 0.0;
    }
    let mut sum_sq = 0.0f64;
    for &s in sampel {
        let f = f64::from(s) / 32768.0;
        sum_sq += f * f;
    }
    (sum_sq / sampel.len() as f64).sqrt() as f32
}

/// Memecah blok PCM16 menjadi frame-frame 20 ms agar dapat disuapkan langsung ke
/// `KolektorUcapanSuara` tanpa membuang sebagian besar audio.
pub fn potong_ke_frame_20ms(pcm: &[i16], sample_rate: u32) -> Result<Vec<Vec<i16>>, ErrorMic> {
    let sr = validasi_sample_rate(sample_rate)? as usize;
    let frame_len = (sr / 50).max(160);
    let mut hasil = Vec::new();
    let mut pos = 0usize;
    while pos < pcm.len() {
        let akhir = (pos + frame_len).min(pcm.len());
        hasil.push(pcm[pos..akhir].to_vec());
        pos = akhir;
    }
    Ok(hasil)
}

/// Encoder WAV PCM16 mono ketat (tanpa pemotongan diam-diam dan memvalidasi sample rate).
pub fn encode_wav_pcm16_mono_strict(sampel: &[i16], sample_rate: u32) -> Result<Vec<u8>, ErrorMic> {
    if !(8_000..=192_000).contains(&sample_rate) {
        return Err(ErrorMic::SampleRateTidakValid(sample_rate));
    }
    if sampel.len() > MAKS_SAMPEL_WAV {
        return Err(ErrorMic::AudioTerlaluPanjang {
            sampel: sampel.len(),
            maks: MAKS_SAMPEL_WAV,
        });
    }
    let data_bytes = (sampel.len() * 2) as u32;
    let riff_size = 36u32.saturating_add(data_bytes);
    let byte_rate = sample_rate.saturating_mul(2);

    let mut out = Vec::with_capacity(44 + sampel.len() * 2);
    out.extend_from_slice(b"RIFF");
    out.extend_from_slice(&riff_size.to_le_bytes());
    out.extend_from_slice(b"WAVE");
    out.extend_from_slice(b"fmt ");
    out.extend_from_slice(&16u32.to_le_bytes());
    out.extend_from_slice(&1u16.to_le_bytes());
    out.extend_from_slice(&1u16.to_le_bytes());
    out.extend_from_slice(&sample_rate.to_le_bytes());
    out.extend_from_slice(&byte_rate.to_le_bytes());
    out.extend_from_slice(&2u16.to_le_bytes());
    out.extend_from_slice(&16u16.to_le_bytes());
    out.extend_from_slice(b"data");
    out.extend_from_slice(&data_bytes.to_le_bytes());
    for &s in sampel {
        out.extend_from_slice(&s.to_le_bytes());
    }
    Ok(out)
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum StatusVad {
    Hening,
    Bicara,
}

/// Detektor aktivitas suara (VAD) berbasis RMS + lantai derau adaptif (EMA).
#[derive(Debug, Clone)]
pub struct DetektorVadRms {
    ambang_dasar: f32,
    lantai_derau_rms: f32,
    pengali_derau: f32,
    frame_bicara_berturut: u32,
    min_frame_bicara: u32,
}

impl DetektorVadRms {
    pub fn new(ambang_rms: f32) -> Self {
        let ambang = if ambang_rms.is_finite() {
            ambang_rms.clamp(0.002, 0.5)
        } else {
            0.018
        };
        Self {
            ambang_dasar: ambang,
            lantai_derau_rms: ambang * 0.35,
            pengali_derau: 2.2,
            frame_bicara_berturut: 0,
            min_frame_bicara: 2,
        }
    }

    pub fn lantai_derau(&self) -> f32 {
        self.lantai_derau_rms
    }

    pub fn ambang_efektif(&self) -> f32 {
        self.ambang_dasar
            .max(self.lantai_derau_rms * self.pengali_derau)
            .min(0.45)
    }

    pub fn reset(&mut self) {
        self.frame_bicara_berturut = 0;
    }

    pub fn evaluasi_frame(&mut self, frame: &[i16]) -> (StatusVad, f32) {
        let rms = hitung_rms_pcm16(frame);
        let ambang = self.ambang_efektif();
        if rms >= ambang {
            self.frame_bicara_berturut = self.frame_bicara_berturut.saturating_add(1);
            // Derau keras menetap (kipas/AC yang baru menyala) menaikkan
            // lantai derau perlahan sesudah ~5 detik frame keras berturut,
            // supaya VAD tidak menganggap derau itu bicara selamanya.
            if self.frame_bicara_berturut > 250 {
                let target = (rms * 0.45).clamp(0.0005, 0.15);
                self.lantai_derau_rms =
                    (self.lantai_derau_rms * 0.99 + target * 0.01).clamp(0.0005, 0.15);
            }
            if self.frame_bicara_berturut >= self.min_frame_bicara {
                return (StatusVad::Bicara, rms);
            }
        } else {
            self.frame_bicara_berturut = 0;
            // Perbarui lantai derau adaptif perlahan saat hening (EMA alpha = 0.08)
            self.lantai_derau_rms = (self.lantai_derau_rms * 0.92 + rms * 0.08).clamp(0.0005, 0.15);
        }
        (StatusVad::Hening, rms)
    }
}

#[cfg(windows)]
mod win_impl {
    use super::*;
    use std::ffi::c_void;
    use std::ptr;
    use std::sync::atomic::{fence, AtomicUsize, Ordering};

    type Hwavein = *mut c_void;
    type Mmresult = u32;

    const MMSYSERR_NOERROR: Mmresult = 0;
    const WAVE_MAPPER: u32 = 0xFFFF_FFFF;
    const WAVE_FORMAT_PCM: u16 = 1;
    const CALLBACK_NULL: u32 = 0;
    const WHDR_DONE: u32 = 0x0000_0001;

    static LEAK_HEADER_WAVEIN: AtomicUsize = AtomicUsize::new(0);

    /// Klaim satu slot leak secara CAS: penghitung tidak pernah
    /// melewati cap walau banyak thread gagal bersamaan. Buffer tetap
    /// di-leak demi keselamatan (driver mungkin masih memegangnya);
    /// cap hanya membatasi penghitung dan memicu penolakan rekam
    /// berikutnya sampai pemilik mengakui dan mereset penghitung.
    fn klaim_slot_leak() {
        let mut kini = LEAK_HEADER_WAVEIN.load(Ordering::SeqCst);
        loop {
            if kini >= MAKS_LEAK_HEADER_WINMM {
                return;
            }
            match LEAK_HEADER_WAVEIN.compare_exchange_weak(
                kini,
                kini + 1,
                Ordering::SeqCst,
                Ordering::SeqCst,
            ) {
                Ok(_) => return,
                Err(sebenarnya) => kini = sebenarnya,
            }
        }
    }

    pub fn reset_penghitung_leak() {
        LEAK_HEADER_WAVEIN.store(0, Ordering::SeqCst);
    }

    #[repr(C, packed(2))]
    struct WaveFormatEx {
        w_format_tag: u16,
        n_channels: u16,
        n_samples_per_sec: u32,
        n_avg_bytes_per_sec: u32,
        n_block_align: u16,
        w_bits_per_sample: u16,
        cb_size: u16,
    }

    const _: () = assert!(std::mem::size_of::<WaveFormatEx>() == 18);

    #[repr(C)]
    struct WaveHdr {
        lp_data: *mut u8,
        dw_buffer_length: u32,
        dw_bytes_recorded: u32,
        dw_user: usize,
        dw_flags: u32,
        dw_loops: u32,
        lp_next: *mut WaveHdr,
        reserved: usize,
    }

    const _: () = assert!(std::mem::size_of::<WaveHdr>() >= 32);

    #[link(name = "winmm")]
    extern "system" {
        fn waveInOpen(
            phwi: *mut Hwavein,
            u_device_id: u32,
            pwfx: *const WaveFormatEx,
            dw_callback: usize,
            dw_instance: usize,
            fdw_open: u32,
        ) -> Mmresult;
        fn waveInPrepareHeader(hwi: Hwavein, pwh: *mut WaveHdr, cbwh: u32) -> Mmresult;
        fn waveInUnprepareHeader(hwi: Hwavein, pwh: *mut WaveHdr, cbwh: u32) -> Mmresult;
        fn waveInAddBuffer(hwi: Hwavein, pwh: *mut WaveHdr, cbwh: u32) -> Mmresult;
        fn waveInStart(hwi: Hwavein) -> Mmresult;
        fn waveInReset(hwi: Hwavein) -> Mmresult;
        fn waveInClose(hwi: Hwavein) -> Mmresult;
    }

    /// Handle `HWAVEIN` disimpan sebagai `usize` (bukan pointer)
    /// supaya struct ini `Send` tanpa impl unsafe manual; penanda
    /// `Cell<()>` membuatnya tidak `Sync`, jadi handle hanya
    /// diakses eksklusif lewat `&mut self` (atau `Mutex`).
    pub struct PerekamMicWin32 {
        handle: usize,
        sample_rate: u32,
        _tidak_sync: std::marker::PhantomData<std::cell::Cell<()>>,
    }

    impl PerekamMicWin32 {
        fn handle_ptr(&self) -> Hwavein {
            self.handle as Hwavein
        }
    }

    impl PerekamMicWin32 {
        pub fn buka(sample_rate: u32) -> Result<Self, ErrorMic> {
            let sr = validasi_sample_rate(sample_rate)?;
            let wfx = WaveFormatEx {
                w_format_tag: WAVE_FORMAT_PCM,
                n_channels: 1,
                n_samples_per_sec: sr,
                n_avg_bytes_per_sec: sr.saturating_mul(2),
                n_block_align: 2,
                w_bits_per_sample: 16,
                cb_size: 0,
            };
            let mut handle: Hwavein = ptr::null_mut();
            // SAFETY: `&mut handle` dan `&wfx` (18 byte packed ABI) valid selama `waveInOpen`.
            #[allow(unsafe_code)]
            let res = unsafe { waveInOpen(&mut handle, WAVE_MAPPER, &wfx, 0, 0, CALLBACK_NULL) };
            if res != MMSYSERR_NOERROR || handle.is_null() {
                return Err(ErrorMic::WinMmGagal {
                    fungsi: "waveInOpen",
                    kode: res,
                });
            }
            Ok(Self {
                handle: handle as usize,
                sample_rate: sr,
                _tidak_sync: std::marker::PhantomData,
            })
        }

        pub fn sample_rate(&self) -> u32 {
            self.sample_rate
        }

        pub fn rekam_blok_ms(&mut self, durasi_ms: u32) -> Result<Vec<i16>, ErrorMic> {
            let batal = AtomicBool::new(false);
            self.rekam_blok_ms_dengan_batal(durasi_ms, &batal)
        }

        pub fn rekam_blok_ms_dengan_batal(
            &mut self,
            durasi_ms: u32,
            batal_rekam: &AtomicBool,
        ) -> Result<Vec<i16>, ErrorMic> {
            let leak_kini = LEAK_HEADER_WAVEIN.load(Ordering::Relaxed);
            if leak_kini >= MAKS_LEAK_HEADER_WINMM {
                return Err(ErrorMic::DriverTidakStabil {
                    jumlah_leak: leak_kini,
                });
            }
            if !(MIN_DURASI_REKAM_MS..=MAKS_DURASI_REKAM_MS).contains(&durasi_ms) {
                return Err(ErrorMic::DurasiTidakValid {
                    durasi_ms,
                    min: MIN_DURASI_REKAM_MS,
                    maks: MAKS_DURASI_REKAM_MS,
                });
            }
            if batal_rekam.load(Ordering::Relaxed) {
                return Err(ErrorMic::Dibatalkan);
            }

            let jumlah_sampel =
                ((u64::from(self.sample_rate) * u64::from(durasi_ms)) / 1000).max(160) as usize;
            let mut buffer: Box<[u8]> = vec![0u8; jumlah_sampel * 2].into_boxed_slice();
            let mut hdr = Box::new(WaveHdr {
                lp_data: buffer.as_mut_ptr(),
                dw_buffer_length: buffer.len() as u32,
                dw_bytes_recorded: 0,
                dw_user: 0,
                dw_flags: 0,
                dw_loops: 0,
                lp_next: ptr::null_mut(),
                reserved: 0,
            });
            let hdr_size = std::mem::size_of::<WaveHdr>() as u32;

            // SAFETY: `hdr` dan `buffer` dialokasikan di heap dengan alamat stabil.
            #[allow(unsafe_code)]
            let r1 = unsafe { waveInPrepareHeader(self.handle_ptr(), &mut *hdr, hdr_size) };
            if r1 != MMSYSERR_NOERROR {
                return Err(ErrorMic::WinMmGagal {
                    fungsi: "waveInPrepareHeader",
                    kode: r1,
                });
            }

            // SAFETY: `hdr` baru saja disiapkan oleh `waveInPrepareHeader`.
            #[allow(unsafe_code)]
            let r2 = unsafe { waveInAddBuffer(self.handle_ptr(), &mut *hdr, hdr_size) };
            if r2 != MMSYSERR_NOERROR {
                // SAFETY: Melepas header pada jalur galat `waveInAddBuffer`.
                #[allow(unsafe_code)]
                let ru = unsafe { waveInUnprepareHeader(self.handle_ptr(), &mut *hdr, hdr_size) };
                if ru != MMSYSERR_NOERROR {
                    klaim_slot_leak();
                    let _ = Box::leak(hdr);
                    let _ = Box::leak(buffer);
                }
                return Err(ErrorMic::WinMmGagal {
                    fungsi: "waveInAddBuffer",
                    kode: r2,
                });
            }

            fence(Ordering::SeqCst);
            // SAFETY: Handle valid dan buffer sudah masuk antrean driver.
            #[allow(unsafe_code)]
            let r3 = unsafe { waveInStart(self.handle_ptr()) };
            if r3 != MMSYSERR_NOERROR {
                // SAFETY: Menghentikan driver pada jalur galat `waveInStart`.
                #[allow(unsafe_code)]
                let _ = unsafe { waveInReset(self.handle_ptr()) };
                // SAFETY: Melepas header setelah reset pada jalur galat `waveInStart`.
                #[allow(unsafe_code)]
                let ru = unsafe { waveInUnprepareHeader(self.handle_ptr(), &mut *hdr, hdr_size) };
                if ru != MMSYSERR_NOERROR {
                    klaim_slot_leak();
                    let _ = Box::leak(hdr);
                    let _ = Box::leak(buffer);
                }
                return Err(ErrorMic::WinMmGagal {
                    fungsi: "waveInStart",
                    kode: r3,
                });
            }

            let maks_poll = ((u64::from(durasi_ms) + 1500) / 10).max(20);
            let mut selesai = false;
            let mut dibatalkan = false;

            for _ in 0..maks_poll {
                if batal_rekam.load(Ordering::Relaxed) {
                    dibatalkan = true;
                    break;
                }
                // SAFETY: Membaca field `dw_flags` yang dimutasi driver audio WinMM.
                #[allow(unsafe_code)]
                let flags = unsafe { ptr::read_volatile(&hdr.dw_flags) };
                if (flags & WHDR_DONE) != 0 {
                    selesai = true;
                    break;
                }
                std::thread::sleep(std::time::Duration::from_millis(10));
            }

            // SAFETY: Menghentikan perekaman sebelum melepas header.
            #[allow(unsafe_code)]
            let r_reset = unsafe { waveInReset(self.handle_ptr()) };
            // SAFETY: Melepas header yang sebelumnya didaftarkan oleh `waveInPrepareHeader`.
            #[allow(unsafe_code)]
            let r_unprep = unsafe { waveInUnprepareHeader(self.handle_ptr(), &mut *hdr, hdr_size) };
            if r_unprep != MMSYSERR_NOERROR {
                klaim_slot_leak();
                let _ = Box::leak(hdr);
                let _ = Box::leak(buffer);
                return Err(ErrorMic::WinMmGagal {
                    fungsi: "waveInUnprepareHeader",
                    kode: r_unprep,
                });
            }
            if r_reset != MMSYSERR_NOERROR && !selesai {
                return Err(ErrorMic::WinMmGagal {
                    fungsi: "waveInReset",
                    kode: r_reset,
                });
            }
            // Reset gagal sesudah unprepare sukses dan buffer selesai:
            // audio yang sudah terekam tetap dikembalikan, tidak dibuang.
            if dibatalkan {
                return Err(ErrorMic::Dibatalkan);
            }
            if !selesai {
                return Err(ErrorMic::Timeout);
            }

            fence(Ordering::Acquire);
            // SAFETY: Header sudah di-unprepare sukses; membaca jumlah byte terekam.
            #[allow(unsafe_code)]
            let raw_recorded = unsafe { ptr::read_volatile(&hdr.dw_bytes_recorded) } as usize;
            let recorded_bytes = raw_recorded.min(buffer.len());

            let mut hasil = Vec::with_capacity(recorded_bytes / 2);
            let mut i = 0usize;
            while i + 1 < recorded_bytes {
                hasil.push(i16::from_le_bytes([buffer[i], buffer[i + 1]]));
                i += 2;
            }
            Ok(hasil)
        }
    }

    impl Drop for PerekamMicWin32 {
        fn drop(&mut self) {
            if self.handle != 0 {
                // SAFETY: Handle valid; reset dan close best-effort (header yang gagal unprepare
                // sebelumnya sudah di-leak agar tidak pernah terjadi UAF).
                #[allow(unsafe_code)]
                unsafe {
                    let _ = waveInReset(self.handle_ptr());
                    let _ = waveInClose(self.handle_ptr());
                }
                self.handle = 0;
            }
        }
    }
}

#[cfg(not(windows))]
mod win_impl {
    use super::*;

    pub struct PerekamMicWin32 {
        sample_rate: u32,
    }

    impl PerekamMicWin32 {
        pub fn buka(sample_rate: u32) -> Result<Self, ErrorMic> {
            validasi_sample_rate(sample_rate)?;
            Err(ErrorMic::TidakDidukungDiOsIni("waveInOpen (WinMM)"))
        }

        pub fn sample_rate(&self) -> u32 {
            self.sample_rate
        }

        pub fn rekam_blok_ms(&mut self, _durasi_ms: u32) -> Result<Vec<i16>, ErrorMic> {
            Err(ErrorMic::TidakDidukungDiOsIni("waveInOpen (WinMM)"))
        }

        pub fn rekam_blok_ms_dengan_batal(
            &mut self,
            _durasi_ms: u32,
            _batal_rekam: &AtomicBool,
        ) -> Result<Vec<i16>, ErrorMic> {
            Err(ErrorMic::TidakDidukungDiOsIni("waveInOpen (WinMM)"))
        }
    }
}

pub use win_impl::PerekamMicWin32;

/// Pemilik mengakui leak header WinMM yang tercatat dan mereset
/// penghitungnya supaya perekaman boleh dicoba lagi. Buffer yang
/// sudah di-leak tetap tidak dibebaskan (driver mungkin masih
/// memegangnya); ini hanya membuka kembali gerbang jumlah leak.
pub fn akui_leak_mic_dan_reset_penghitung() {
    #[cfg(windows)]
    win_impl::reset_penghitung_leak();
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn uji_wav_strict_dan_vad_adaptif() {
        let pcm = vec![1500i16; 640];
        let wav = encode_wav_pcm16_mono_strict(&pcm, SAMPLE_RATE_WHISPER).expect("wav sah");
        assert_eq!(&wav[0..4], b"RIFF");
        assert_eq!(&wav[8..12], b"WAVE");
        assert_eq!(wav.len(), 44 + pcm.len() * 2);
        assert!(encode_wav_pcm16_mono_strict(&pcm, 100).is_err());

        let frames = potong_ke_frame_20ms(&pcm, SAMPLE_RATE_WHISPER).expect("frame sah");
        assert_eq!(frames.len(), 2);
        assert!(potong_ke_frame_20ms(&pcm, 100).is_err());
        assert!(PerekamMicWin32::buka(100).is_err());

        let mut vad = DetektorVadRms::new(0.015);
        let hening = vec![30i16; 320];
        let (st0, _) = vad.evaluasi_frame(&hening);
        assert_eq!(st0, StatusVad::Hening);
        let bicara = vec![4000i16; 320];
        let _ = vad.evaluasi_frame(&bicara);
        let (st2, _) = vad.evaluasi_frame(&bicara);
        assert_eq!(st2, StatusVad::Bicara);

        // Derau keras menetap menaikkan lantai derau.
        let lantai_awal = vad.lantai_derau();
        for _ in 0..600 {
            let _ = vad.evaluasi_frame(&bicara);
        }
        assert!(
            vad.lantai_derau() > lantai_awal,
            "{} vs {}",
            vad.lantai_derau(),
            lantai_awal
        );
    }
}
