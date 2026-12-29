//! Mesin Wake Word 2-Tahap + Full-Duplex Barge-In & Anti-Gema v2 (Pure Rust).
//! Perbaikan audit: "Semar berhenti" / "Halo Semar stop" kini langsung memicu
//! `HasilWake::BerhentiDarurat` (bukan jatuh ke `SelaanPengguna`).

use std::time::{Duration, Instant};

pub const JENDELA_PERINTAH_DETIK: u64 = 8;

const KATA_DARURAT: &[&str] = &["berhenti", "stop", "setop", "diam", "cukup"];
const KATA_AKSI_KONTEKSTUAL: &[&str] = &[
    "buka", "bukakan", "bukain", "tutup", "status", "volume", "naikkan", "turunkan", "bisukan",
    "cari", "catat", "daftar", "klik", "ketik", "kunci", "timer", "alarm", "baterai", "buat",
    "hapus", "ulangi", "batalkan", "jalankan",
];

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum HasilWake {
    BerhentiDarurat,
    SelaanPengguna { perintah: String },
    BukaJendelaPerintah,
    PerintahSiap { perintah: String },
    AbaikanGemaSendiri,
    AbaikanBukanPanggilan,
}

pub struct MesinWake {
    jendela_sampai: Option<Instant>,
    sedang_bicara: bool,
    teks_tts_terakhir: String,
}

impl Default for MesinWake {
    fn default() -> Self {
        Self::baru()
    }
}

impl MesinWake {
    pub fn baru() -> Self {
        Self {
            jendela_sampai: None,
            sedang_bicara: false,
            teks_tts_terakhir: String::new(),
        }
    }

    pub fn mulai_bicara(&mut self, teks_tts: &str) {
        self.sedang_bicara = true;
        self.teks_tts_terakhir = teks_tts.to_ascii_lowercase();
    }

    pub fn selesai_bicara(&mut self) {
        self.sedang_bicara = false;
    }

    pub fn evaluasi_ucapan(&mut self, transkrip_mentah: &str, sekarang: Instant) -> HasilWake {
        let bersih = bersihkan_teks(transkrip_mentah);
        if bersih.is_empty() {
            return HasilWake::AbaikanBukanPanggilan;
        }

        // 1. Cek kata darurat langsung ATAU setelah panggilan ("Semar berhenti" / "Halo Semar stop").
        let kata_pertama = bersih.split_whitespace().next().unwrap_or("");
        let sisa_panggilan = kupas_panggilan(&bersih);
        let darurat_pasca_panggilan = sisa_panggilan
            .as_deref()
            .and_then(|s| s.split_whitespace().next())
            .map(|w| KATA_DARURAT.contains(&w))
            .unwrap_or(false);

        if KATA_DARURAT.contains(&kata_pertama) || darurat_pasca_panggilan {
            self.jendela_sampai = None;
            self.sedang_bicara = false;
            return HasilWake::BerhentiDarurat;
        }

        // 2. Saat SEMAR sedang bicara: saring gema TTS sendiri, loloskan selaan Bos.
        if self.sedang_bicara {
            if rasio_irisan_token(&bersih, &self.teks_tts_terakhir) >= 0.65 {
                return HasilWake::AbaikanGemaSendiri;
            }
            if let Some(sisa) = sisa_panggilan {
                self.sedang_bicara = false;
                if sisa.is_empty() {
                    self.jendela_sampai =
                        Some(sekarang + Duration::from_secs(JENDELA_PERINTAH_DETIK));
                    return HasilWake::BukaJendelaPerintah;
                }
                return HasilWake::SelaanPengguna { perintah: sisa };
            }
            return HasilWake::AbaikanGemaSendiri;
        }

        // 3. Panggilan eksplisit atau salah dengar kontekstual.
        if let Some(sisa) = sisa_panggilan {
            if sisa.is_empty() {
                self.jendela_sampai = Some(sekarang + Duration::from_secs(JENDELA_PERINTAH_DETIK));
                return HasilWake::BukaJendelaPerintah;
            }
            self.jendela_sampai = None;
            return HasilWake::PerintahSiap { perintah: sisa };
        }

        // 4. Jendela perintah 8 detik.
        if let Some(batas) = self.jendela_sampai {
            if sekarang <= batas {
                self.jendela_sampai = None;
                return HasilWake::PerintahSiap { perintah: bersih };
            }
            self.jendela_sampai = None;
        }

        HasilWake::AbaikanBukanPanggilan
    }
}

fn bersihkan_teks(raw: &str) -> String {
    raw.to_ascii_lowercase()
        .chars()
        .map(|c| {
            if c.is_alphanumeric() || c.is_whitespace() {
                c
            } else {
                ' '
            }
        })
        .collect::<String>()
        .split_whitespace()
        .collect::<Vec<_>>()
        .join(" ")
}

fn kupas_panggilan(bersih: &str) -> Option<String> {
    let toks: Vec<&str> = bersih.split_whitespace().collect();
    if toks.is_empty() {
        return None;
    }

    let idx_semar = if toks[0] == "semar" {
        Some(0)
    } else if toks.len() >= 2
        && matches!(toks[0], "hei" | "hey" | "halo" | "hai" | "ok" | "oke")
        && toks[1] == "semar"
    {
        Some(1)
    } else {
        None
    };

    if let Some(i) = idx_semar {
        return Some(toks[i + 1..].join(" "));
    }

    if toks[0] == "smart" && toks.len() >= 2 && KATA_AKSI_KONTEKSTUAL.contains(&toks[1]) {
        return Some(toks[1..].join(" "));
    }

    None
}

fn rasio_irisan_token(a: &str, b: &str) -> f32 {
    let ta: Vec<&str> = a.split_whitespace().collect();
    let tb: Vec<&str> = b.split_whitespace().collect();
    if ta.is_empty() || tb.is_empty() {
        return 0.0;
    }
    let cocok = ta.iter().filter(|t| tb.contains(t)).count();
    (cocok as f32) / (ta.len() as f32)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn semar_berhenti_selalu_picu_darurat() {
        let mut m = MesinWake::baru();
        let now = Instant::now();
        m.mulai_bicara("Sedang membuka dokumen");
        assert_eq!(
            m.evaluasi_ucapan("Semar, berhenti!", now),
            HasilWake::BerhentiDarurat
        );
        assert_eq!(
            m.evaluasi_ucapan("Halo Semar stop sekarang", now),
            HasilWake::BerhentiDarurat
        );
    }
}
