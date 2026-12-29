//! Detektor Perangkat Keras Otomatis SEMAR v0.9.8 (Pure Rust, nol dependensi crate).
//! Mendeteksi total RAM sistem dan jenis GPU (iGPU vs GPU diskrit 8 GB+) lalu memilih
//! profil `OrkestratorVram` & konfigurasi model paling lancar tanpa membuat laptop lag/OOM.

use crate::vram_orchestrator::OrkestratorVram;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ProfilHardware {
    GpuDiskrit8GbPlus,
    IgpuRam16Gb,
    IgpuRam8GbHybrid,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RekomendasiHardware {
    pub profil: ProfilHardware,
    pub total_ram_mb: u64,
    pub vram_diskrit_mb: Option<u32>,
    pub model_llm_disarankan: &'static str,
    pub model_whisper_disarankan: &'static str,
    pub pakai_cloud_guru_utama: bool,
    pub ringkasan_id: &'static str,
}

impl RekomendasiHardware {
    pub fn buat_orkestrator(&self) -> OrkestratorVram {
        match self.profil {
            ProfilHardware::GpuDiskrit8GbPlus => {
                OrkestratorVram::profil_gpu_8gb().dari_env_atau_default()
            }
            ProfilHardware::IgpuRam16Gb => {
                OrkestratorVram::profil_igpu_16gb().dari_env_atau_default()
            }
            ProfilHardware::IgpuRam8GbHybrid => {
                OrkestratorVram::profil_igpu_8gb_hybrid().dari_env_atau_default()
            }
        }
    }
}

#[cfg(target_os = "windows")]
pub fn deteksi_ram_sistem_mb() -> u64 {
    #[repr(C)]
    struct MemoryStatusEx {
        dw_length: u32,
        dw_memory_load: u32,
        ull_total_phys: u64,
        ull_avail_phys: u64,
        ull_total_page_file: u64,
        ull_avail_page_file: u64,
        ull_total_virtual: u64,
        ull_avail_virtual: u64,
        ull_avail_extended_virtual: u64,
    }

    #[link(name = "kernel32")]
    #[allow(clashing_extern_declarations)]
    extern "system" {
        fn GlobalMemoryStatusEx(lp_buffer: *mut MemoryStatusEx) -> i32;
    }

    let mut st = MemoryStatusEx {
        dw_length: std::mem::size_of::<MemoryStatusEx>() as u32,
        dw_memory_load: 0,
        ull_total_phys: 0,
        ull_avail_phys: 0,
        ull_total_page_file: 0,
        ull_avail_page_file: 0,
        ull_total_virtual: 0,
        ull_avail_virtual: 0,
        ull_avail_extended_virtual: 0,
    };
    // SAFETY: `st.dw_length` diisi tepat sesuai ukuran `MemoryStatusEx`.
    #[allow(unsafe_code)]
    let ok = unsafe { GlobalMemoryStatusEx(&mut st) };
    if ok != 0 {
        st.ull_total_phys / (1024 * 1024)
    } else {
        8192
    }
}

#[cfg(not(target_os = "windows"))]
pub fn deteksi_ram_sistem_mb() -> u64 {
    if let Ok(raw) = std::fs::read_to_string("/proc/meminfo") {
        for line in raw.lines() {
            if let Some(rest) = line.strip_prefix("MemTotal:") {
                if let Some(kb_str) = rest.split_whitespace().next() {
                    if let Ok(kb) = kb_str.parse::<u64>() {
                        return kb / 1024;
                    }
                }
            }
        }
    }
    8192
}

/// Menentukan profil paling optimal berdasarkan RAM sistem, VRAM diskrit, dan nama GPU.
pub fn klasifikasi_hardware(
    total_ram_mb: u64,
    vram_diskrit_mb: Option<u32>,
    nama_gpu: &str,
) -> RekomendasiHardware {
    let gpu_lower = nama_gpu.to_ascii_lowercase();
    let adalah_igpu = gpu_lower.contains("uhd")
        || gpu_lower.contains("iris")
        || gpu_lower.contains("radeon(tm) graphics")
        || gpu_lower.contains("vega")
        || gpu_lower.contains("680m")
        || gpu_lower.contains("780m")
        || gpu_lower.is_empty();

    let vram_efektif = if adalah_igpu { None } else { vram_diskrit_mb };

    if vram_efektif.unwrap_or(0) >= 7500 {
        return RekomendasiHardware {
            profil: ProfilHardware::GpuDiskrit8GbPlus,
            total_ram_mb,
            vram_diskrit_mb: vram_efektif,
            model_llm_disarankan: "qwen2.5-7b-instruct-q4",
            model_whisper_disarankan: "whisper-small-id",
            pakai_cloud_guru_utama: false,
            ringkasan_id:
                "GPU diskrit >=8 GB terdeteksi: mode lokal penuh (Qwen2.5 7B + Whisper + VLM)",
        };
    }

    if total_ram_mb >= 14_000 {
        return RekomendasiHardware {
            profil: ProfilHardware::IgpuRam16Gb,
            total_ram_mb,
            vram_diskrit_mb: None,
            model_llm_disarankan: "qwen2.5-3b-instruct-q4",
            model_whisper_disarankan: "whisper-base-id",
            pakai_cloud_guru_utama: true,
            ringkasan_id: "iGPU + RAM >=16 GB: mode Hybrid (Whisper lokal + Skill-File 0-token + fallback Qwen 3B)",
        };
    }

    RekomendasiHardware {
        profil: ProfilHardware::IgpuRam8GbHybrid,
        total_ram_mb,
        vram_diskrit_mb: None,
        model_llm_disarankan: "qwen2.5-1.5b-q4",
        model_whisper_disarankan: "whisper-base-id",
        pakai_cloud_guru_utama: true,
        ringkasan_id:
            "iGPU + RAM 8 GB: mode Ringan Hybrid (Whisper lokal + guru kepintaran + fallback 1.5B)",
    }
}

pub fn deteksi_otomatis() -> RekomendasiHardware {
    let ram = deteksi_ram_sistem_mb();
    let vram_env = std::env::var("SEMAR_GPU_VRAM_MB")
        .ok()
        .and_then(|s| s.trim().parse::<u32>().ok());
    let gpu_env = std::env::var("SEMAR_GPU_NAME").unwrap_or_default();
    klasifikasi_hardware(ram, vram_env, &gpu_env)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn klasifikasi_igpu_8gb_16gb_dan_rtx_tepat() {
        let r1 = klasifikasi_hardware(8192, Some(1024), "Intel(R) UHD Graphics");
        assert_eq!(r1.profil, ProfilHardware::IgpuRam8GbHybrid);
        assert!(r1.pakai_cloud_guru_utama);

        let r2 = klasifikasi_hardware(16384, Some(2048), "Intel(R) Iris(R) Xe Graphics");
        assert_eq!(r2.profil, ProfilHardware::IgpuRam16Gb);

        let r3 = klasifikasi_hardware(16384, Some(8192), "NVIDIA GeForce RTX 3060");
        assert_eq!(r3.profil, ProfilHardware::GpuDiskrit8GbPlus);
        assert!(!r3.pakai_cloud_guru_utama);
    }
}
