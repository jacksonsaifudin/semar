//! Self-Debugging Code Execution Loop v0.9.8 (Write -> Run -> Catch stderr -> Auto-Fix -> Verify).
//! Perbaikan v0.9.8: ekstraksi otomatis blok kode markdown (```lang ... ```),
//! batas ukuran stdout/stderr, dan validasi ekstensi artefak keluaran.

use std::sync::atomic::{AtomicBool, Ordering};
use std::time::Instant;

pub const MAX_STDERR_BYTES: usize = 8192;
pub const MAX_STDOUT_BYTES: usize = 16384;

#[derive(Debug, Clone)]
pub struct HasilEksekusi {
    pub exit_code: i32,
    pub stdout: String,
    pub stderr: String,
    pub artefak_terbentuk: Option<String>,
}

#[derive(Debug, Clone)]
pub struct CatatanIterasi {
    pub percobaan: u32,
    pub exit_code: i32,
    pub stdout_ringkas: String,
    pub stderr_ringkas: String,
    pub durasi_ms: u128,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum VonisLoopKode {
    Berhasil {
        percobaan: u32,
        artefak: Option<String>,
    },
    GagalBatasIterasi {
        total_percobaan: u32,
        galat_terakhir: String,
    },
    DibatalkanDarurat,
}

#[derive(Debug, Clone)]
pub struct LaporanLoopKode {
    pub vonis: VonisLoopKode,
    pub kode_final: String,
    pub riwayat: Vec<CatatanIterasi>,
}

pub trait PelaksanaSandbox {
    fn jalankan(&mut self, kode: &str) -> Result<HasilEksekusi, String>;
}

pub trait PembuatPatchKode {
    fn perbaiki_kode(
        &mut self,
        tujuan: &str,
        kode_lama: &str,
        stderr: &str,
    ) -> Result<String, String>;
}

/// Membuang pagar markdown (```js ... ```) yang sering dikembalikan LLM lokal/cloud.
pub fn ekstrak_kode_dari_markdown(mentah: &str) -> String {
    let trimmed = mentah.trim();
    if let Some(start_idx) = trimmed.find("```") {
        let after_open = &trimmed[start_idx + 3..];
        let body_start = after_open.find('\n').map(|i| i + 1).unwrap_or(0);
        let body = &after_open[body_start..];
        if let Some(end_idx) = body.rfind("```") {
            return body[..end_idx].trim().to_string();
        }
    }
    trimmed.to_string()
}

fn potong_teks(s: &str, maks: usize) -> String {
    if s.len() <= maks {
        return s.to_string();
    }
    let mut batas = maks;
    while batas > 0 && !s.is_char_boundary(batas) {
        batas -= 1;
    }
    format!("{}...[terpotong]", &s[..batas])
}

pub fn jalankan_self_debug_loop<P, M>(
    tujuan: &str,
    kode_awal: String,
    maks_iterasi: u32,
    ekstensi_wajib: Option<&str>,
    berhenti_darurat: &AtomicBool,
    pelaksana: &mut P,
    perbaiki: &mut M,
) -> LaporanLoopKode
where
    P: PelaksanaSandbox,
    M: PembuatPatchKode,
{
    let batas = maks_iterasi.clamp(1, 5);
    let mut kode_aktif = ekstrak_kode_dari_markdown(&kode_awal);
    let mut riwayat = Vec::new();
    let mut galat_terakhir = String::new();

    for percobaan in 1..=batas {
        if berhenti_darurat.load(Ordering::SeqCst) {
            return LaporanLoopKode {
                vonis: VonisLoopKode::DibatalkanDarurat,
                kode_final: kode_aktif,
                riwayat,
            };
        }

        let t0 = Instant::now();
        let hasil = match pelaksana.jalankan(&kode_aktif) {
            Ok(h) => h,
            Err(e) => HasilEksekusi {
                exit_code: -1,
                stdout: String::new(),
                stderr: e,
                artefak_terbentuk: None,
            },
        };
        let durasi_ms = t0.elapsed().as_millis();
        let stdout_ringkas = potong_teks(&hasil.stdout, MAX_STDOUT_BYTES);
        let mut stderr_ringkas = potong_teks(&hasil.stderr, MAX_STDERR_BYTES);

        let artefak_valid = match (ekstensi_wajib, &hasil.artefak_terbentuk) {
            (None, _) => true,
            (Some(ext), Some(path)) => path
                .to_ascii_lowercase()
                .ends_with(&format!(".{}", ext.to_ascii_lowercase())),
            (Some(_), None) => false,
        };

        if hasil.exit_code == 0 && !artefak_valid {
            stderr_ringkas = format!(
                "exit 0 tetapi artefak berekstensi .{} tidak terbentuk",
                ekstensi_wajib.unwrap_or("")
            );
        }

        riwayat.push(CatatanIterasi {
            percobaan,
            exit_code: if artefak_valid { hasil.exit_code } else { 2 },
            stdout_ringkas,
            stderr_ringkas: stderr_ringkas.clone(),
            durasi_ms,
        });

        if hasil.exit_code == 0 && artefak_valid {
            return LaporanLoopKode {
                vonis: VonisLoopKode::Berhasil {
                    percobaan,
                    artefak: hasil.artefak_terbentuk,
                },
                kode_final: kode_aktif,
                riwayat,
            };
        }

        galat_terakhir = stderr_ringkas.clone();
        if percobaan < batas {
            if berhenti_darurat.load(Ordering::SeqCst) {
                return LaporanLoopKode {
                    vonis: VonisLoopKode::DibatalkanDarurat,
                    kode_final: kode_aktif,
                    riwayat,
                };
            }
            match perbaiki.perbaiki_kode(tujuan, &kode_aktif, &stderr_ringkas) {
                Ok(kode_baru) => {
                    let bersih = ekstrak_kode_dari_markdown(&kode_baru);
                    if bersih.is_empty() {
                        break;
                    }
                    kode_aktif = bersih;
                }
                Err(e) => {
                    galat_terakhir = format!("{galat_terakhir} | patch gagal: {e}");
                    break;
                }
            }
        }
    }

    LaporanLoopKode {
        vonis: VonisLoopKode::GagalBatasIterasi {
            total_percobaan: riwayat.len() as u32,
            galat_terakhir,
        },
        kode_final: kode_aktif,
        riwayat,
    }
}
