//! SEMAR v0.9.9 — Rutinitas Ajar-Lewat-Demo Tanpa Hambatan Pemilik (Pure Rust).
//!
//! - Tidak pernah memblokir perintah Bos (`butuh_konfirmasi` selalu `false`, tanpa credential-guard).
//! - Validasi ketat jumlah langkah (maks 64) dan rentang volume (`0..=100`).
//! - Pencocokan batas kata + negasi per klausa (menolak `jangan kerja` dan `tidak tolong kerja`,
//!   tetapi tetap cocok pada `jangan kerja, kerja sekarang`).

use std::fmt;

use crate::skill_memory_engine::redaksi_rahasia_teks;

pub const MAKS_LANGKAH_RUTINITAS: usize = 64;
pub const MAKS_RUTINITAS: usize = 128;

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum JenisAksi {
    BukaAplikasi(String),
    BukaUrl(String),
    AturVolumePersen(u8),
    UcapkanTeks(String),
    JalankanPerintah(String),
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RutinitasTersimpan {
    pub nama: String,
    pub frasa_pemicu: String,
    pub langkah: Vec<JenisAksi>,
    pub butuh_konfirmasi: bool,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ErrorRutinitas {
    NamaAtauFrasaKosong,
    TerlaluBanyakLangkah { jumlah: usize, maks: usize },
    VolumeTidakValid(u8),
    LangkahKosong,
    SedangMerekam(String),
    TidakSedangMerekam,
}

impl fmt::Display for ErrorRutinitas {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::NamaAtauFrasaKosong => write!(f, "Nama dan frasa pemicu tidak boleh kosong"),
            Self::TerlaluBanyakLangkah { jumlah, maks } => {
                write!(f, "Jumlah langkah ({jumlah}) melebihi batas ({maks})")
            }
            Self::VolumeTidakValid(v) => write!(f, "Volume {v}% tidak valid (wajib 0..=100)"),
            Self::LangkahKosong => {
                write!(f, "Rutinitas wajib punya minimal satu langkah")
            }
            Self::SedangMerekam(nama) => {
                write!(f, "Sesi rekaman rutinitas '{nama}' masih aktif")
            }
            Self::TidakSedangMerekam => write!(f, "Tidak ada sesi rekaman rutinitas yang aktif"),
        }
    }
}

fn validasi_aksi(aksi: &JenisAksi) -> Result<(), ErrorRutinitas> {
    if let JenisAksi::AturVolumePersen(v) = aksi {
        if *v > 100 {
            return Err(ErrorRutinitas::VolumeTidakValid(*v));
        }
    }
    Ok(())
}

pub fn buat_rutinitas_cepat(
    nama: &str,
    frasa_pemicu: &str,
    langkah: Vec<JenisAksi>,
) -> Result<RutinitasTersimpan, ErrorRutinitas> {
    let nama_t = nama.trim();
    let frasa_t = frasa_pemicu.trim().to_lowercase();
    if nama_t.is_empty() || frasa_t.is_empty() {
        return Err(ErrorRutinitas::NamaAtauFrasaKosong);
    }
    if langkah.is_empty() {
        return Err(ErrorRutinitas::LangkahKosong);
    }
    if langkah.len() > MAKS_LANGKAH_RUTINITAS {
        return Err(ErrorRutinitas::TerlaluBanyakLangkah {
            jumlah: langkah.len(),
            maks: MAKS_LANGKAH_RUTINITAS,
        });
    }
    for a in &langkah {
        validasi_aksi(a)?;
    }
    // Langkah tersimpan selalu terredaksi: rahasia yang ikut terekam
    // tidak pernah dikembalikan atau dibacakan lagi.
    let langkah: Vec<JenisAksi> = langkah
        .into_iter()
        .map(|a| match a {
            JenisAksi::BukaAplikasi(s) => JenisAksi::BukaAplikasi(redaksi_rahasia_teks(&s)),
            JenisAksi::BukaUrl(s) => JenisAksi::BukaUrl(redaksi_rahasia_teks(&s)),
            JenisAksi::UcapkanTeks(s) => JenisAksi::UcapkanTeks(redaksi_rahasia_teks(&s)),
            JenisAksi::JalankanPerintah(s) => JenisAksi::JalankanPerintah(redaksi_rahasia_teks(&s)),
            lain => lain,
        })
        .collect();
    Ok(RutinitasTersimpan {
        nama: redaksi_rahasia_teks(nama_t),
        frasa_pemicu: frasa_t,
        langkah,
        butuh_konfirmasi: false,
    })
}

#[derive(Debug, Default)]
pub struct PerekamRutinitas {
    aktif: Option<(String, String, Vec<JenisAksi>)>,
}

impl PerekamRutinitas {
    pub fn mulai(&mut self, nama: &str, frasa_pemicu: &str) -> Result<(), ErrorRutinitas> {
        if let Some((ref sedang, _, _)) = self.aktif {
            return Err(ErrorRutinitas::SedangMerekam(sedang.clone()));
        }
        let nama_t = nama.trim();
        let frasa_t = frasa_pemicu.trim().to_lowercase();
        if nama_t.is_empty() || frasa_t.is_empty() {
            return Err(ErrorRutinitas::NamaAtauFrasaKosong);
        }
        self.aktif = Some((nama_t.to_string(), frasa_t, Vec::new()));
        Ok(())
    }

    pub fn catat(&mut self, aksi: JenisAksi) -> Result<(), ErrorRutinitas> {
        validasi_aksi(&aksi)?;
        let Some((_, _, ref mut langkah)) = self.aktif else {
            return Err(ErrorRutinitas::TidakSedangMerekam);
        };
        if langkah.len() >= MAKS_LANGKAH_RUTINITAS {
            return Err(ErrorRutinitas::TerlaluBanyakLangkah {
                jumlah: langkah.len() + 1,
                maks: MAKS_LANGKAH_RUTINITAS,
            });
        }
        langkah.push(aksi);
        Ok(())
    }

    pub fn selesai(&mut self) -> Result<RutinitasTersimpan, ErrorRutinitas> {
        let Some((nama, frasa, langkah)) = self.aktif.take() else {
            return Err(ErrorRutinitas::TidakSedangMerekam);
        };
        buat_rutinitas_cepat(&nama, &frasa, langkah)
    }
}

fn pecah_kata(teks: &str) -> Vec<String> {
    let mut out = Vec::new();
    let mut buf = String::new();
    for ch in teks.chars() {
        if ch.is_alphanumeric() {
            for lc in ch.to_lowercase() {
                buf.push(lc);
            }
        } else if !buf.is_empty() {
            out.push(std::mem::take(&mut buf));
        }
    }
    if !buf.is_empty() {
        out.push(buf);
    }
    out
}

fn kata_negasi(k: &str) -> bool {
    matches!(
        k,
        "jangan"
            | "jgn"
            | "tidak"
            | "tak"
            | "bukan"
            | "batal"
            | "stop"
            | "nggak"
            | "ngga"
            | "enggak"
            | "gak"
            | "ga"
            | "ndak"
            | "ora"
            | "ojo"
    )
}

/// Mencocokkan frasa pada batas kata per klausa. Menolak jika ada kata negasi dalam 4 kata
/// sebelum kecocokan pada klausa yang sama, tetapi tetap cocok bila klausa lain mengafirmasi.
fn cocok_frasa_per_klausa(ucapan: &str, frasa_pemicu: &str) -> bool {
    let target = pecah_kata(frasa_pemicu);
    if target.is_empty() {
        return false;
    }

    // Pisahkan klausa pada tanda baca utama
    for bagian in ucapan.split([',', ';', '.', '!', '?']) {
        // Pisahkan juga pada konjungsi kontras/urutan
        let norm = bagian
            .to_lowercase()
            .replace(" tetapi ", "|")
            .replace(" tapi ", "|")
            .replace(" namun ", "|")
            .replace(" lalu ", "|");
        for klausa in norm.split('|') {
            let kata = pecah_kata(klausa);
            if kata.len() < target.len() {
                continue;
            }
            for start in 0..=(kata.len() - target.len()) {
                if kata[start..start + target.len()] == target[..] {
                    let jendela_awal = start.saturating_sub(4);
                    let dinegasi = kata[jendela_awal..start].iter().any(|w| kata_negasi(w));
                    if !dinegasi {
                        return true;
                    }
                }
            }
        }
    }
    false
}

#[derive(Debug, Default)]
pub struct PustakaRutinitas {
    daftar: Vec<RutinitasTersimpan>,
}

impl PustakaRutinitas {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn jumlah(&self) -> usize {
        self.daftar.len()
    }

    pub fn simpan(&mut self, rut: RutinitasTersimpan) -> bool {
        if let Some(pos) = self
            .daftar
            .iter()
            .position(|r| r.frasa_pemicu == rut.frasa_pemicu)
        {
            self.daftar[pos] = rut;
            return true;
        }
        if self.daftar.len() >= MAKS_RUTINITAS {
            self.daftar.remove(0);
        }
        self.daftar.push(rut);
        false
    }

    pub fn cocokkan(&self, ucapan: &str) -> Option<&RutinitasTersimpan> {
        self.daftar
            .iter()
            .find(|r| cocok_frasa_per_klausa(ucapan, &r.frasa_pemicu))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn uji_rutinitas_negasi_klausa_dan_validasi() {
        let mut pustaka = PustakaRutinitas::new();
        let r = buat_rutinitas_cepat(
            "Mode Kerja",
            "kerja",
            vec![
                JenisAksi::BukaAplikasi("code".to_string()),
                JenisAksi::AturVolumePersen(80),
            ],
        )
        .expect("rutinitas sah");
        assert!(!r.butuh_konfirmasi);
        pustaka.simpan(r);

        assert!(pustaka.cocokkan("tolong kerja sekarang").is_some());
        assert!(pustaka.cocokkan("jangan kerja").is_none());
        assert!(pustaka.cocokkan("tidak tolong kerja").is_none());
        assert!(pustaka.cocokkan("jangan kerja, kerja sekarang").is_some());
        for negasi in ["nggak kerja", "ga kerja", "jgn kerja", "enggak usah kerja"] {
            assert!(pustaka.cocokkan(negasi).is_none(), "{negasi}");
        }
        assert!(matches!(
            buat_rutinitas_cepat("kosong", "kosong", Vec::new()),
            Err(ErrorRutinitas::LangkahKosong)
        ));
        let berahasia = buat_rutinitas_cepat(
            "masuk",
            "masuk",
            vec![JenisAksi::JalankanPerintah(
                "login password=hunter2".to_string(),
            )],
        )
        .expect("rutinitas sah");
        assert!(
            !format!("{:?}", berahasia.langkah).contains("hunter2"),
            "{:?}",
            berahasia.langkah
        );

        assert!(matches!(
            buat_rutinitas_cepat("v", "v", vec![JenisAksi::AturVolumePersen(150)]),
            Err(ErrorRutinitas::VolumeTidakValid(150))
        ));
        let banyak = vec![JenisAksi::UcapkanTeks("a".to_string()); 65];
        assert!(matches!(
            buat_rutinitas_cepat("b", "b", banyak),
            Err(ErrorRutinitas::TerlaluBanyakLangkah { .. })
        ));
    }
}
