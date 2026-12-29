//! Orkestrator VRAM & Memori Sidecar Lokal SEMAR v0.9.8.
//! Kini mendukung 3 profil perangkat keras:
//! - `profil_gpu_8gb()`: GPU diskrit 8 GB (anggaran aman 7.400 MiB)
//! - `profil_igpu_16gb()`: Laptop iGPU bawaan prosesor + RAM 16 GB (anggaran aman 3.600 MiB)
//! - `profil_igpu_8gb_hybrid()`: Laptop iGPU + RAM 8 GB (anggaran 1.400 MiB, Whisper lokal + Cloud-first)

use std::time::{Duration, Instant};

pub const BUDGET_GPU_8GB_MB: u32 = 7400;
pub const BUDGET_IGPU_16GB_MB: u32 = 3600;
pub const BUDGET_IGPU_8GB_MB: u32 = 1400;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum PeranModel {
    LlmOtak,
    VlmPilot,
    WhisperStt,
    ImageGen,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum StatusSlot {
    Mati,
    Aktif,
}

#[derive(Debug, Clone)]
pub struct SlotModel {
    pub peran: PeranModel,
    pub nama_model: String,
    pub vram_mb: u32,
    pub prioritas: u8,
    pub keep_alive_detik: u64,
    pub status: StatusSlot,
    pub terakhir_dipakai: Option<Instant>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum AksiOrkestrator {
    TurunkanModel {
        peran: PeranModel,
        alasan: &'static str,
    },
    NyalakanModel {
        peran: PeranModel,
        vram_mb: u32,
    },
}

pub struct OrkestratorVram {
    pub anggaran_mb: u32,
    pub slot: Vec<SlotModel>,
}

impl OrkestratorVram {
    pub fn dari_env_atau_default(mut self) -> Self {
        if let Ok(raw) = std::env::var("SEMAR_VRAM_BUDGET_MB") {
            if let Ok(mb) = raw.trim().parse::<u32>() {
                if mb >= 512 {
                    self.anggaran_mb = mb;
                }
            }
        }
        self
    }

    pub fn profil_gpu_8gb() -> Self {
        Self {
            anggaran_mb: BUDGET_GPU_8GB_MB,
            slot: vec![
                SlotModel {
                    peran: PeranModel::WhisperStt,
                    nama_model: "whisper-small-id".into(),
                    vram_mb: 900,
                    prioritas: 9,
                    keep_alive_detik: 1800,
                    status: StatusSlot::Mati,
                    terakhir_dipakai: None,
                },
                SlotModel {
                    peran: PeranModel::LlmOtak,
                    nama_model: "qwen2.5-7b-instruct-q4".into(),
                    vram_mb: 4800,
                    prioritas: 7,
                    keep_alive_detik: 600,
                    status: StatusSlot::Mati,
                    terakhir_dipakai: None,
                },
                SlotModel {
                    peran: PeranModel::VlmPilot,
                    nama_model: "qwen2.5vl:3b".into(),
                    vram_mb: 2600,
                    prioritas: 5,
                    keep_alive_detik: 300,
                    status: StatusSlot::Mati,
                    terakhir_dipakai: None,
                },
                SlotModel {
                    peran: PeranModel::ImageGen,
                    nama_model: "stable-diffusion-3.5-medium-q4".into(),
                    vram_mb: 5500,
                    prioritas: 3,
                    keep_alive_detik: 120,
                    status: StatusSlot::Mati,
                    terakhir_dipakai: None,
                },
            ],
        }
    }

    /// Profil optimal untuk laptop iGPU (Intel Iris Xe / AMD Radeon) dengan RAM sistem 16 GB.
    pub fn profil_igpu_16gb() -> Self {
        Self {
            anggaran_mb: BUDGET_IGPU_16GB_MB,
            slot: vec![
                SlotModel {
                    peran: PeranModel::WhisperStt,
                    nama_model: "whisper-base-id".into(),
                    vram_mb: 350,
                    prioritas: 9,
                    keep_alive_detik: 1800,
                    status: StatusSlot::Mati,
                    terakhir_dipakai: None,
                },
                SlotModel {
                    peran: PeranModel::LlmOtak,
                    nama_model: "qwen2.5-3b-instruct-q4".into(),
                    vram_mb: 2200,
                    prioritas: 7,
                    keep_alive_detik: 300,
                    status: StatusSlot::Mati,
                    terakhir_dipakai: None,
                },
                SlotModel {
                    peran: PeranModel::VlmPilot,
                    nama_model: "qwen2.5vl:3b".into(),
                    vram_mb: 2600,
                    prioritas: 5,
                    keep_alive_detik: 120,
                    status: StatusSlot::Mati,
                    terakhir_dipakai: None,
                },
            ],
        }
    }

    /// Profil ringan untuk laptop iGPU RAM 8 GB: suara offline lokal + Guru AI cloud gratis.
    pub fn profil_igpu_8gb_hybrid() -> Self {
        Self {
            anggaran_mb: BUDGET_IGPU_8GB_MB,
            slot: vec![
                SlotModel {
                    peran: PeranModel::WhisperStt,
                    nama_model: "whisper-base-id".into(),
                    vram_mb: 350,
                    prioritas: 9,
                    keep_alive_detik: 1800,
                    status: StatusSlot::Mati,
                    terakhir_dipakai: None,
                },
                SlotModel {
                    peran: PeranModel::LlmOtak,
                    nama_model: "qwen2.5-1.5b-q4".into(),
                    vram_mb: 1000,
                    prioritas: 6,
                    keep_alive_detik: 180,
                    status: StatusSlot::Mati,
                    terakhir_dipakai: None,
                },
            ],
        }
    }

    pub fn vram_terpakai_mb(&self) -> u32 {
        self.slot
            .iter()
            .filter(|s| s.status == StatusSlot::Aktif)
            .map(|s| s.vram_mb)
            .sum()
    }

    pub fn siapkan_model(
        &mut self,
        target: PeranModel,
        sekarang: Instant,
    ) -> Result<Vec<AksiOrkestrator>, String> {
        let idx = self
            .slot
            .iter()
            .position(|s| s.peran == target)
            .ok_or_else(|| "peran model tidak tersedia pada profil perangkat ini".to_string())?;
        let butuh_mb = self.slot[idx].vram_mb;
        if butuh_mb > self.anggaran_mb {
            return Err(format!(
                "model butuh {butuh_mb} MiB, melebihi anggaran {} MiB",
                self.anggaran_mb
            ));
        }
        if self.slot[idx].status == StatusSlot::Aktif {
            self.slot[idx].terakhir_dipakai = Some(sekarang);
            return Ok(Vec::new());
        }

        let mut aksi = Vec::new();
        while self.vram_terpakai_mb().saturating_add(butuh_mb) > self.anggaran_mb {
            let korban = self
                .slot
                .iter()
                .enumerate()
                .filter(|(i, s)| *i != idx && s.status == StatusSlot::Aktif)
                .min_by_key(|(_, s)| (s.prioritas, s.terakhir_dipakai))
                .map(|(i, _)| i);
            match korban {
                Some(k) => {
                    self.slot[k].status = StatusSlot::Mati;
                    aksi.push(AksiOrkestrator::TurunkanModel {
                        peran: self.slot[k].peran,
                        alasan: "eviksi anggaran memori",
                    });
                }
                None => return Err("tidak cukup memori setelah eviksi penuh".to_string()),
            }
        }
        self.slot[idx].status = StatusSlot::Aktif;
        self.slot[idx].terakhir_dipakai = Some(sekarang);
        aksi.push(AksiOrkestrator::NyalakanModel {
            peran: target,
            vram_mb: butuh_mb,
        });
        Ok(aksi)
    }

    pub fn sapu_idle(&mut self, sekarang: Instant) -> Vec<AksiOrkestrator> {
        let mut aksi = Vec::new();
        for s in &mut self.slot {
            if s.status == StatusSlot::Aktif {
                if let Some(last) = s.terakhir_dipakai {
                    if sekarang.saturating_duration_since(last)
                        >= Duration::from_secs(s.keep_alive_detik)
                    {
                        s.status = StatusSlot::Mati;
                        aksi.push(AksiOrkestrator::TurunkanModel {
                            peran: s.peran,
                            alasan: "keep_alive kedaluwarsa",
                        });
                    }
                }
            }
        }
        aksi
    }
}
