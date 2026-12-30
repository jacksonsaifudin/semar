//! SEMAR v0.9.9 — Penguat Kelantangan PCM16/WAV & Pemutaran WinMM (`waveOutOpen`).
//!
//! - Hanya mengolah audio PCM16/WAV (suara tetap wajib **Robot Pria Wayang** dari jalur TTS
//!   utama SEMAR; modul ini tidak membuat TTS perempuan maupun mengubah volume mixer global).
//! - `WaveFormatEx` memakai `#[repr(C, packed(2))]` dengan compile-time assert 18 byte (ABI Win32).
//! - Iterasi 16-bit tanpa `chunks_exact(2)` agar lolos `clippy --all-targets -- -D warnings`.
//! - Membedakan `StatusPutar::SelesaiAlami` vs `StatusPutar::Dihentikan`, selalu menghormati
//!   `sinyal_darurat` meski `barge_in_aktif == false`, dan membatasi `Box::leak` agar anti-OOM.

use std::fmt;
use std::sync::atomic::AtomicBool;

pub const MAKS_SAMPEL_KELUAR: usize = 16_000 * 180;
pub const MAKS_UKURAN_WAV_BYTES: usize = 16 * 1024 * 1024;
pub const MAKS_LEAK_HEADER_WINMM: usize = 4;

#[derive(Debug, Clone, Copy)]
pub struct KonfigSuaraKeras {
    pub gain_db: f32,
    pub target_rms: f32,
    pub batas_puncak: f32,
    pub barge_in_aktif: bool,
}

impl Default for KonfigSuaraKeras {
    fn default() -> Self {
        Self {
            gain_db: 7.5,
            target_rms: 0.24,
            batas_puncak: 0.94,
            barge_in_aktif: true,
        }
    }
}

impl KonfigSuaraKeras {
    pub fn sanitasi(mut self) -> Self {
        if !self.gain_db.is_finite() {
            self.gain_db = 0.0;
        }
        self.gain_db = self.gain_db.clamp(-12.0, 14.0);
        if !self.target_rms.is_finite() {
            self.target_rms = 0.22;
        }
        self.target_rms = self.target_rms.clamp(0.05, 0.38);
        if !self.batas_puncak.is_finite() {
            self.batas_puncak = 0.94;
        }
        self.batas_puncak = self.batas_puncak.clamp(0.50, 0.98);
        self
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum StatusPutar {
    SelesaiAlami,
    Dihentikan,
}

fn soft_clip_tanh(x: f32, puncak: f32) -> f32 {
    if puncak <= 0.0 {
        return 0.0;
    }
    puncak * (x / puncak).tanh()
}

pub fn perkeras_pcm16_in_place(sampel: &mut [i16], konfig: KonfigSuaraKeras) {
    if sampel.is_empty() {
        return;
    }
    let cfg = konfig.sanitasi();

    let mut sum_sq = 0.0f64;
    for &s in sampel.iter() {
        let f = f64::from(s) / 32768.0;
        sum_sq += f * f;
    }
    let rms_awal = (sum_sq / sampel.len() as f64).sqrt() as f32;

    let gain_manual = 10.0f32.powf(cfg.gain_db / 20.0);
    let gain_agc = if rms_awal > 0.004 {
        (cfg.target_rms / rms_awal).clamp(0.5, 4.0)
    } else {
        1.0
    };
    let gain_total = (gain_manual * gain_agc).clamp(0.25, 6.0);

    for s in sampel.iter_mut() {
        let x = (f32::from(*s) / 32768.0) * gain_total;
        let y = soft_clip_tanh(x, cfg.batas_puncak);
        *s = (y * 32767.0).round().clamp(-32768.0, 32767.0) as i16;
    }
}

/// Memperkeras audio WAV PCM16 mono secara ketat (validasi `sample_rate`, `block_align`,
/// ukuran chunk, dan batas 16 MiB). Menolak stereo/format non-PCM16 alih-alih mendistorsi.
pub fn perkeras_wav_pcm16(wav: &[u8], konfig: KonfigSuaraKeras) -> Option<Vec<u8>> {
    if wav.len() < 44 || wav.len() > MAKS_UKURAN_WAV_BYTES {
        return None;
    }
    if &wav[0..4] != b"RIFF" || &wav[8..12] != b"WAVE" {
        return None;
    }

    let mut pos = 12usize;
    let mut audio_format = 0u16;
    let mut num_channels = 0u16;
    let mut sample_rate = 0u32;
    let mut block_align = 0u16;
    let mut bits_per_sample = 0u16;
    let mut data_range: Option<(usize, usize)> = None;

    while pos.saturating_add(8) <= wav.len() {
        let chunk_id = &wav[pos..pos + 4];
        let chunk_size =
            u32::from_le_bytes([wav[pos + 4], wav[pos + 5], wav[pos + 6], wav[pos + 7]]) as usize;
        let payload_start = pos + 8;
        let payload_end = payload_start.checked_add(chunk_size)?;
        if payload_end > wav.len() {
            return None;
        }

        if chunk_id == b"fmt " && chunk_size >= 16 {
            audio_format = u16::from_le_bytes([wav[payload_start], wav[payload_start + 1]]);
            num_channels = u16::from_le_bytes([wav[payload_start + 2], wav[payload_start + 3]]);
            sample_rate = u32::from_le_bytes([
                wav[payload_start + 4],
                wav[payload_start + 5],
                wav[payload_start + 6],
                wav[payload_start + 7],
            ]);
            block_align = u16::from_le_bytes([wav[payload_start + 12], wav[payload_start + 13]]);
            bits_per_sample =
                u16::from_le_bytes([wav[payload_start + 14], wav[payload_start + 15]]);
        } else if chunk_id == b"data" {
            if data_range.is_some() {
                // Tolak WAV multi-data chunk agar tidak ada segmen yang terlewat diam-diam
                return None;
            }
            data_range = Some((payload_start, payload_end));
        }

        let padded = chunk_size.saturating_add(chunk_size & 1);
        let next_pos = payload_start.checked_add(padded)?;
        if next_pos <= pos {
            break;
        }
        pos = next_pos;
    }

    if audio_format != 1
        || num_channels != 1
        || bits_per_sample != 16
        || block_align != 2
        || !(8_000..=192_000).contains(&sample_rate)
    {
        return None;
    }

    let (start, end) = data_range?;
    let panjang_byte = end.saturating_sub(start);
    if panjang_byte == 0 || (panjang_byte % 2) != 0 {
        return None;
    }

    let mut sampel: Vec<i16> = Vec::with_capacity(panjang_byte / 2);
    let mut i = start;
    while i + 1 < end {
        sampel.push(i16::from_le_bytes([wav[i], wav[i + 1]]));
        i += 2;
    }
    perkeras_pcm16_in_place(&mut sampel, konfig);

    let mut out = wav.to_vec();
    let mut idx_sampel = 0usize;
    let mut j = start;
    while j + 1 < end && idx_sampel < sampel.len() {
        let b = sampel[idx_sampel].to_le_bytes();
        out[j] = b[0];
        out[j + 1] = b[1];
        idx_sampel += 1;
        j += 2;
    }
    Some(out)
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ErrorAudioKeluar {
    WinMmGagal { fungsi: &'static str, kode: u32 },
    AudioKosong,
    AudioTerlaluPanjang { sampel: usize, maks: usize },
    DriverTidakStabil { jumlah_leak: usize },
    SampleRateTidakValid(u32),
    Timeout,
    TidakDidukungDiOsIni(&'static str),
}

impl fmt::Display for ErrorAudioKeluar {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::WinMmGagal { fungsi, kode } => {
                write!(f, "WinMM {fungsi} gagal (MMRESULT={kode})")
            }
            Self::AudioKosong => write!(f, "Buffer audio keluaran kosong"),
            Self::AudioTerlaluPanjang { sampel, maks } => {
                write!(f, "Audio keluaran ({sampel}) melebihi batas ({maks})")
            }
            Self::DriverTidakStabil { jumlah_leak } => {
                write!(
                    f,
                    "Driver audio WinMM tidak stabil (leak header mencapai {jumlah_leak})"
                )
            }
            Self::SampleRateTidakValid(sr) => {
                write!(
                    f,
                    "Sample rate {sr} Hz di luar rentang sah 8000..=192000 Hz"
                )
            }
            Self::Timeout => write!(f, "Timeout menunggu pemutaran WinMM selesai"),
            Self::TidakDidukungDiOsIni(fitur) => {
                write!(f, "Fitur '{fitur}' hanya tersedia di Windows native")
            }
        }
    }
}

#[cfg(windows)]
mod win_impl {
    use super::*;
    use std::ffi::c_void;
    use std::ptr;
    use std::sync::atomic::{fence, AtomicUsize, Ordering};

    type Hwaveout = *mut c_void;
    type Mmresult = u32;

    const MMSYSERR_NOERROR: Mmresult = 0;
    const WAVE_MAPPER: u32 = 0xFFFF_FFFF;
    const WAVE_FORMAT_PCM: u16 = 1;
    const CALLBACK_NULL: u32 = 0;
    const WHDR_DONE: u32 = 0x0000_0001;

    static LEAK_HEADER_WAVEOUT: AtomicUsize = AtomicUsize::new(0);

    /// Klaim slot leak secara CAS (penghitung tidak melewati cap);
    /// buffer tetap di-leak demi keselamatan dari driver.
    fn klaim_slot_leak() {
        let mut kini = LEAK_HEADER_WAVEOUT.load(Ordering::SeqCst);
        loop {
            if kini >= MAKS_LEAK_HEADER_WINMM {
                return;
            }
            match LEAK_HEADER_WAVEOUT.compare_exchange_weak(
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
        LEAK_HEADER_WAVEOUT.store(0, Ordering::SeqCst);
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
        fn waveOutOpen(
            phwo: *mut Hwaveout,
            u_device_id: u32,
            pwfx: *const WaveFormatEx,
            dw_callback: usize,
            dw_instance: usize,
            fdw_open: u32,
        ) -> Mmresult;
        fn waveOutPrepareHeader(hwo: Hwaveout, pwh: *mut WaveHdr, cbwh: u32) -> Mmresult;
        fn waveOutUnprepareHeader(hwo: Hwaveout, pwh: *mut WaveHdr, cbwh: u32) -> Mmresult;
        fn waveOutWrite(hwo: Hwaveout, pwh: *mut WaveHdr, cbwh: u32) -> Mmresult;
        fn waveOutReset(hwo: Hwaveout) -> Mmresult;
        fn waveOutClose(hwo: Hwaveout) -> Mmresult;
    }

    pub fn putar_pcm16_keras_windows(
        sampel_asli: &[i16],
        sample_rate: u32,
        konfig: KonfigSuaraKeras,
        sinyal_berhenti: &AtomicBool,
        sinyal_darurat: &AtomicBool,
    ) -> Result<StatusPutar, ErrorAudioKeluar> {
        let leak_kini = LEAK_HEADER_WAVEOUT.load(Ordering::Relaxed);
        if leak_kini >= MAKS_LEAK_HEADER_WINMM {
            return Err(ErrorAudioKeluar::DriverTidakStabil {
                jumlah_leak: leak_kini,
            });
        }
        if sampel_asli.is_empty() {
            return Err(ErrorAudioKeluar::AudioKosong);
        }
        if sampel_asli.len() > MAKS_SAMPEL_KELUAR {
            return Err(ErrorAudioKeluar::AudioTerlaluPanjang {
                sampel: sampel_asli.len(),
                maks: MAKS_SAMPEL_KELUAR,
            });
        }
        if sinyal_darurat.load(Ordering::Relaxed) {
            return Ok(StatusPutar::Dihentikan);
        }

        if !(8_000..=192_000).contains(&sample_rate) {
            return Err(ErrorAudioKeluar::SampleRateTidakValid(sample_rate));
        }
        let sr = sample_rate;
        let cfg = konfig.sanitasi();
        let mut sampel = sampel_asli.to_vec();
        perkeras_pcm16_in_place(&mut sampel, cfg);

        let mut bytes_vec = Vec::with_capacity(sampel.len() * 2);
        for s in sampel {
            bytes_vec.extend_from_slice(&s.to_le_bytes());
        }
        let mut bytes: Box<[u8]> = bytes_vec.into_boxed_slice();

        let wfx = WaveFormatEx {
            w_format_tag: WAVE_FORMAT_PCM,
            n_channels: 1,
            n_samples_per_sec: sr,
            n_avg_bytes_per_sec: sr.saturating_mul(2),
            n_block_align: 2,
            w_bits_per_sample: 16,
            cb_size: 0,
        };

        let mut handle: Hwaveout = ptr::null_mut();
        // SAFETY: `&mut handle` dan `&wfx` (18 byte packed ABI) valid selama `waveOutOpen`.
        #[allow(unsafe_code)]
        let r_open = unsafe { waveOutOpen(&mut handle, WAVE_MAPPER, &wfx, 0, 0, CALLBACK_NULL) };
        if r_open != MMSYSERR_NOERROR || handle.is_null() {
            return Err(ErrorAudioKeluar::WinMmGagal {
                fungsi: "waveOutOpen",
                kode: r_open,
            });
        }

        let mut hdr = Box::new(WaveHdr {
            lp_data: bytes.as_mut_ptr(),
            dw_buffer_length: bytes.len() as u32,
            dw_bytes_recorded: 0,
            dw_user: 0,
            dw_flags: 0,
            dw_loops: 0,
            lp_next: ptr::null_mut(),
            reserved: 0,
        });
        let hdr_size = std::mem::size_of::<WaveHdr>() as u32;

        // SAFETY: `hdr` dan `bytes` berada di heap dengan alamat stabil.
        #[allow(unsafe_code)]
        let r_prep = unsafe { waveOutPrepareHeader(handle, &mut *hdr, hdr_size) };
        if r_prep != MMSYSERR_NOERROR {
            // SAFETY: Menutup handle valid setelah `waveOutPrepareHeader` gagal.
            #[allow(unsafe_code)]
            let _ = unsafe { waveOutClose(handle) };
            return Err(ErrorAudioKeluar::WinMmGagal {
                fungsi: "waveOutPrepareHeader",
                kode: r_prep,
            });
        }

        fence(Ordering::SeqCst);
        // SAFETY: `hdr` telah disiapkan oleh `waveOutPrepareHeader`.
        #[allow(unsafe_code)]
        let r_write = unsafe { waveOutWrite(handle, &mut *hdr, hdr_size) };
        if r_write != MMSYSERR_NOERROR {
            // SAFETY: Melepas header sebelum menutup handle pada jalur galat.
            #[allow(unsafe_code)]
            let ru = unsafe { waveOutUnprepareHeader(handle, &mut *hdr, hdr_size) };
            if ru != MMSYSERR_NOERROR {
                klaim_slot_leak();
                let _ = Box::leak(hdr);
                let _ = Box::leak(bytes);
            }
            // SAFETY: Menutup handle valid pada jalur galat `waveOutWrite`.
            #[allow(unsafe_code)]
            let _ = unsafe { waveOutClose(handle) };
            return Err(ErrorAudioKeluar::WinMmGagal {
                fungsi: "waveOutWrite",
                kode: r_write,
            });
        }

        let durasi_ms = ((sampel_asli.len() as u64) * 1000) / u64::from(sr);
        let maks_poll = ((durasi_ms + 3000) / 10).max(20);
        let mut selesai = false;
        let mut dihentikan = false;

        for _ in 0..maks_poll {
            if sinyal_darurat.load(Ordering::Relaxed)
                || (cfg.barge_in_aktif && sinyal_berhenti.load(Ordering::Relaxed))
            {
                dihentikan = true;
                break;
            }
            // SAFETY: Membaca flag status yang dimutasi driver audio WinMM.
            #[allow(unsafe_code)]
            let flags = unsafe { ptr::read_volatile(&hdr.dw_flags) };
            if (flags & WHDR_DONE) != 0 {
                selesai = true;
                break;
            }
            std::thread::sleep(std::time::Duration::from_millis(10));
        }

        // SAFETY: Menghentikan pemutaran sebelum unprepare dan close.
        #[allow(unsafe_code)]
        let r_reset = unsafe { waveOutReset(handle) };
        // SAFETY: Melepas header yang sebelumnya didaftarkan lewat `waveOutPrepareHeader`.
        #[allow(unsafe_code)]
        let r_unprep = unsafe { waveOutUnprepareHeader(handle, &mut *hdr, hdr_size) };
        if r_unprep != MMSYSERR_NOERROR {
            klaim_slot_leak();
            let _ = Box::leak(hdr);
            let _ = Box::leak(bytes);
            // SAFETY: Menutup handle setelah membekukan buffer leak demi mencegah UAF.
            #[allow(unsafe_code)]
            let _ = unsafe { waveOutClose(handle) };
            return Err(ErrorAudioKeluar::WinMmGagal {
                fungsi: "waveOutUnprepareHeader",
                kode: r_unprep,
            });
        }
        // SAFETY: Handle valid dan header sudah di-unprepare sukses.
        #[allow(unsafe_code)]
        let r_close = unsafe { waveOutClose(handle) };

        if r_reset != MMSYSERR_NOERROR && !selesai && !dihentikan {
            return Err(ErrorAudioKeluar::WinMmGagal {
                fungsi: "waveOutReset",
                kode: r_reset,
            });
        }
        // Reset gagal sesudah unprepare sukses dan pemutaran selesai/
        // dihentikan tidak mengubah hasil yang sudah terjadi.
        if r_close != MMSYSERR_NOERROR {
            return Err(ErrorAudioKeluar::WinMmGagal {
                fungsi: "waveOutClose",
                kode: r_close,
            });
        }
        if dihentikan {
            return Ok(StatusPutar::Dihentikan);
        }
        if !selesai {
            return Err(ErrorAudioKeluar::Timeout);
        }
        Ok(StatusPutar::SelesaiAlami)
    }
}

#[cfg(not(windows))]
mod win_impl {
    use super::*;

    pub fn putar_pcm16_keras_windows(
        _sampel_asli: &[i16],
        sample_rate: u32,
        _konfig: KonfigSuaraKeras,
        _sinyal_berhenti: &AtomicBool,
        _sinyal_darurat: &AtomicBool,
    ) -> Result<StatusPutar, ErrorAudioKeluar> {
        if !(8_000..=192_000).contains(&sample_rate) {
            return Err(ErrorAudioKeluar::SampleRateTidakValid(sample_rate));
        }
        Err(ErrorAudioKeluar::TidakDidukungDiOsIni(
            "waveOutOpen (WinMM)",
        ))
    }
}

pub use win_impl::putar_pcm16_keras_windows;

/// Pemilik mengakui leak header WinMM keluaran dan mereset
/// penghitungnya; buffer ter-leak tetap tidak dibebaskan.
pub fn akui_leak_suara_dan_reset_penghitung() {
    #[cfg(windows)]
    win_impl::reset_penghitung_leak();
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::native_mic_win::{
        encode_wav_pcm16_mono_strict, hitung_rms_pcm16, SAMPLE_RATE_WHISPER,
    };

    #[test]
    fn uji_perkeras_pcm16_naikkan_rms_tanpa_clipping_dan_validasi_wav() {
        let mut pelan = vec![1200i16; 1600];
        let rms_sebelum = hitung_rms_pcm16(&pelan);
        perkeras_pcm16_in_place(&mut pelan, KonfigSuaraKeras::default());
        let rms_sesudah = hitung_rms_pcm16(&pelan);
        assert!(rms_sesudah > rms_sebelum * 2.0);
        assert!(pelan.iter().all(|&s| s.unsigned_abs() < 32700));

        let wav = encode_wav_pcm16_mono_strict(&vec![1000i16; 800], SAMPLE_RATE_WHISPER)
            .expect("wav sah");
        let wav_keras = perkeras_wav_pcm16(&wav, KonfigSuaraKeras::default()).expect("boost sah");
        assert_eq!(wav_keras.len(), wav.len());

        // WAV terpotong wajib ditolak
        assert!(perkeras_wav_pcm16(&wav[..wav.len() - 4], KonfigSuaraKeras::default()).is_none());
    }
}
