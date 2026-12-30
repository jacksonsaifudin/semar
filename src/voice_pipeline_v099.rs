//! SEMAR v0.9.9 — Kolektor Ucapan Suara -> WAV Siap Whisper (Pure Rust).
//!
//! - Durasi hening (hangover) dan durasi ucapan dihitung berdasarkan milidetik aktual frame
//!   (bukan jumlah frame tetap), sehingga tetap akurat pada berbagai ukuran frame/sample-rate.
//! - Menghitung frame aktif sejak awal bicara, mendukung PTT 1-frame pada `paksa_selesai()`,
//!   menandai `terpotong_maks`, serta memakai `encode_wav_pcm16_mono_strict`.

use std::collections::VecDeque;

use crate::native_mic_win::{
    encode_wav_pcm16_mono_strict, validasi_sample_rate, DetektorVadRms, ErrorMic, StatusVad,
    SAMPLE_RATE_WHISPER,
};

#[derive(Debug, Clone, Copy)]
pub struct KonfigPipelineSuara {
    pub sample_rate: u32,
    pub ambang_vad: f32,
    pub pre_roll_ms: u32,
    pub hangover_hening_ms: u32,
    pub min_ucapan_ms: u32,
    pub maks_ucapan_ms: u32,
}

impl Default for KonfigPipelineSuara {
    fn default() -> Self {
        Self {
            sample_rate: SAMPLE_RATE_WHISPER,
            ambang_vad: 0.018,
            pre_roll_ms: 200,
            hangover_hening_ms: 600,
            min_ucapan_ms: 250,
            maks_ucapan_ms: 15_000,
        }
    }
}

#[derive(Debug, Clone)]
pub struct UcapanSiapWhisper {
    pub pcm_mono: Vec<i16>,
    pub wav_bytes: Vec<u8>,
    pub sample_rate: u32,
    pub durasi_aktif_ms: u32,
    pub terpotong_maks: bool,
}

pub struct KolektorUcapanSuara {
    konfig: KonfigPipelineSuara,
    vad: DetektorVadRms,
    pre_roll: VecDeque<i16>,
    buffer_aktif: Vec<i16>,
    sampel_suara_aktif: usize,
    hening_terkumpul_ms: u32,
    sedang_bicara: bool,
    mode_ptt: bool,
}

impl KonfigPipelineSuara {
    /// Jepit semua field ke rentang aman supaya konfig liar tidak
    /// membuat buffer tak berbatas. Sample rate tidak sah diganti
    /// bawaan Whisper di sini; jalur yang wajib jujur memakai
    /// `KolektorUcapanSuara::coba_new` yang mengembalikan galat.
    pub fn sanitasi(mut self) -> Self {
        if validasi_sample_rate(self.sample_rate).is_err() {
            self.sample_rate = SAMPLE_RATE_WHISPER;
        }
        if !self.ambang_vad.is_finite() {
            self.ambang_vad = 0.018;
        }
        self.ambang_vad = self.ambang_vad.clamp(0.002, 0.5);
        self.pre_roll_ms = self.pre_roll_ms.min(2_000);
        self.hangover_hening_ms = self.hangover_hening_ms.clamp(50, 5_000);
        self.maks_ucapan_ms = self.maks_ucapan_ms.clamp(1_000, 60_000);
        self.min_ucapan_ms = self.min_ucapan_ms.min(self.maks_ucapan_ms);
        self
    }
}

impl KolektorUcapanSuara {
    /// Buat kolektor dengan sample rate divalidasi: tidak sah = galat,
    /// bukan dijepit diam-diam.
    pub fn coba_new(konfig: KonfigPipelineSuara) -> Result<Self, ErrorMic> {
        validasi_sample_rate(konfig.sample_rate)?;
        Ok(Self::new(konfig))
    }

    pub fn konfig(&self) -> KonfigPipelineSuara {
        self.konfig
    }

    pub fn new(konfig: KonfigPipelineSuara) -> Self {
        let konfig = konfig.sanitasi();
        let vad = DetektorVadRms::new(konfig.ambang_vad);
        Self {
            konfig,
            vad,
            pre_roll: VecDeque::new(),
            buffer_aktif: Vec::new(),
            sampel_suara_aktif: 0,
            hening_terkumpul_ms: 0,
            sedang_bicara: false,
            mode_ptt: false,
        }
    }

    pub fn atur_mode_ptt(&mut self, ptt: bool) {
        self.mode_ptt = ptt;
    }

    pub fn reset(&mut self) {
        self.vad.reset();
        self.pre_roll.clear();
        self.buffer_aktif.clear();
        self.sampel_suara_aktif = 0;
        self.hening_terkumpul_ms = 0;
        self.sedang_bicara = false;
    }

    fn durasi_ms_dari_sampel(&self, jumlah_sampel: usize) -> u32 {
        ((jumlah_sampel as u64 * 1000) / u64::from(self.konfig.sample_rate)) as u32
    }

    fn bangun_keluaran(&mut self, terpotong_maks: bool) -> Option<UcapanSiapWhisper> {
        let pcm = std::mem::take(&mut self.buffer_aktif);
        let aktif_sampel = self.sampel_suara_aktif;
        self.sampel_suara_aktif = 0;
        self.hening_terkumpul_ms = 0;
        self.sedang_bicara = false;
        self.vad.reset();

        if pcm.is_empty() {
            return None;
        }
        let durasi_aktif_ms = self.durasi_ms_dari_sampel(aktif_sampel);
        if !self.mode_ptt && durasi_aktif_ms < self.konfig.min_ucapan_ms {
            return None;
        }
        let wav_bytes = encode_wav_pcm16_mono_strict(&pcm, self.konfig.sample_rate).ok()?;
        Some(UcapanSiapWhisper {
            pcm_mono: pcm,
            wav_bytes,
            sample_rate: self.konfig.sample_rate,
            durasi_aktif_ms,
            terpotong_maks,
        })
    }

    pub fn suap_frame(&mut self, frame: &[i16]) -> Option<UcapanSiapWhisper> {
        if frame.is_empty() {
            return None;
        }
        let maks_sampel = ((u64::from(self.konfig.sample_rate)
            * u64::from(self.konfig.maks_ucapan_ms))
            / 1000) as usize;

        if self.mode_ptt {
            self.sedang_bicara = true;
            self.buffer_aktif.extend_from_slice(frame);
            self.sampel_suara_aktif = self.sampel_suara_aktif.saturating_add(frame.len());
            if self.buffer_aktif.len() >= maks_sampel {
                return self.bangun_keluaran(true);
            }
            return None;
        }

        let (status, _rms) = self.vad.evaluasi_frame(frame);
        let frame_ms = self.durasi_ms_dari_sampel(frame.len()).max(1);

        if status == StatusVad::Bicara {
            if !self.sedang_bicara {
                self.sedang_bicara = true;
                self.buffer_aktif.extend(self.pre_roll.drain(..));
            }
            self.buffer_aktif.extend_from_slice(frame);
            self.sampel_suara_aktif = self.sampel_suara_aktif.saturating_add(frame.len());
            self.hening_terkumpul_ms = 0;
            if self.buffer_aktif.len() >= maks_sampel {
                return self.bangun_keluaran(true);
            }
            return None;
        }

        if self.sedang_bicara {
            self.buffer_aktif.extend_from_slice(frame);
            self.hening_terkumpul_ms = self.hening_terkumpul_ms.saturating_add(frame_ms);
            if self.hening_terkumpul_ms >= self.konfig.hangover_hening_ms {
                return self.bangun_keluaran(false);
            }
            if self.buffer_aktif.len() >= maks_sampel {
                return self.bangun_keluaran(true);
            }
        } else {
            let batas_pre = ((u64::from(self.konfig.sample_rate)
                * u64::from(self.konfig.pre_roll_ms))
                / 1000) as usize;
            self.pre_roll.extend(frame.iter().copied());
            while self.pre_roll.len() > batas_pre {
                let _ = self.pre_roll.pop_front();
            }
        }
        None
    }

    pub fn paksa_selesai(&mut self) -> Option<UcapanSiapWhisper> {
        if self.buffer_aktif.is_empty() {
            return None;
        }
        self.bangun_keluaran(false)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn uji_pipeline_tolak_klik_pendek_dan_terima_ptt_satu_frame() {
        let mut kol = KolektorUcapanSuara::new(KonfigPipelineSuara::default());
        let klik = vec![5000i16; 320]; // 20 ms
        let hening = vec![10i16; 320];

        let _ = kol.suap_frame(&klik);
        let _ = kol.suap_frame(&klik);
        let mut hasil = None;
        for _ in 0..40 {
            if let Some(u) = kol.suap_frame(&hening) {
                hasil = Some(u);
                break;
            }
        }
        assert!(hasil.is_none());

        assert!(KolektorUcapanSuara::coba_new(KonfigPipelineSuara {
            sample_rate: 100,
            ..KonfigPipelineSuara::default()
        })
        .is_err());
        let liar = KolektorUcapanSuara::new(KonfigPipelineSuara {
            pre_roll_ms: u32::MAX,
            hangover_hening_ms: u32::MAX,
            maks_ucapan_ms: u32::MAX,
            ambang_vad: f32::NAN,
            ..KonfigPipelineSuara::default()
        });
        assert!(liar.konfig().pre_roll_ms <= 2_000);
        assert!(liar.konfig().maks_ucapan_ms <= 60_000);
        assert!(liar.konfig().ambang_vad.is_finite());

        kol.atur_mode_ptt(true);
        let _ = kol.suap_frame(&klik);
        let ptt = kol.paksa_selesai().expect("PTT 1 frame wajib diterima");
        assert_eq!(ptt.pcm_mono.len(), 320);
        assert!(!ptt.terpotong_maks);
    }
}
