//! SEMAR v0.9.9 — Label Spektral Suara Lokal (Opt-In Non-Blocking, Pure Rust).
//!
//! - Default `ModeVoiceId::Bebas` (tidak memblokir Bos; `diizinkan` selalu `true`).
//! - `kemiripan` bertipe `Option<f32>`: bernilai `None` saat mode `Bebas` atau belum terdaftar
//!   (tidak pernah mengarang nilai `1.0`).
//! - `min_sampel` dihitung proporsional terhadap `sample_rate` (minimal 50 ms) agar 192 kHz
//!   tetap menghasilkan frame Goertzel valid.
//! - Catatan jujur: ini adalah **label spektral ringan** (bukan autentikasi biometrik
//!   tahan-replay) dan profil dapat disimpan ke berkas terbungkus DPAPI di Windows (izin 0600 di Unix) lewat `simpan_ke_berkas`; rute HUD belum memasangnya, jadi bawaan sesi tetap di RAM.

use std::f64::consts::PI;
use std::fmt;

pub const JUMLAH_PITA_SPEKTRAL: usize = 16;
pub const AMBANG_AUDIT_DEFAULT: f32 = 0.82;

const FREKUENSI_PITA_HZ: [f64; JUMLAH_PITA_SPEKTRAL] = [
    110.0, 150.0, 200.0, 260.0, 340.0, 440.0, 560.0, 720.0, 920.0, 1180.0, 1500.0, 1900.0, 2400.0,
    3000.0, 3700.0, 4500.0,
];

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ModeVoiceId {
    Bebas,
    AuditLabel,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum LabelSuara {
    ModeBebasTidakDiperiksa,
    BelumTerdaftar,
    CocokPemilik,
    BedaSpektral,
    /// Audio terlalu pendek/hening/sample-rate tidak sah untuk dinilai.
    /// Label jujur, bukan galat yang memblokir: perintah tetap jalan.
    AudioTidakCukup,
}

#[derive(Debug, Clone, PartialEq)]
pub struct HasilAuditSuara {
    pub diizinkan: bool,
    pub label: LabelSuara,
    pub kemiripan: Option<f32>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ErrorVoiceId {
    AudioTerlaluPendek { sampel: usize, min: usize },
    SampleRateTidakValid(u32),
    AudioHening,
}

impl fmt::Display for ErrorVoiceId {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::AudioTerlaluPendek { sampel, min } => {
                write!(f, "Audio terlalu pendek ({sampel} sampel, min {min})")
            }
            Self::SampleRateTidakValid(sr) => write!(f, "Sample rate {sr} Hz tidak valid"),
            Self::AudioHening => write!(f, "Audio terlalu hening untuk ekstraksi spektral"),
        }
    }
}

fn energi_goertzel_hamming(frame: &[i16], freq_hz: f64, sample_rate: f64) -> f64 {
    let n = frame.len();
    if n < 8 {
        return 0.0;
    }
    let omega = 2.0 * PI * freq_hz / sample_rate;
    let coeff = 2.0 * omega.cos();
    let mut s_prev = 0.0f64;
    let mut s_prev2 = 0.0f64;
    let denom = (n - 1) as f64;
    for (i, &x) in frame.iter().enumerate() {
        let w = 0.54 - 0.46 * (2.0 * PI * (i as f64) / denom).cos();
        let sample = (f64::from(x) / 32768.0) * w;
        let s = sample + coeff * s_prev - s_prev2;
        s_prev2 = s_prev;
        s_prev = s;
    }
    let power = s_prev2 * s_prev2 + s_prev * s_prev - coeff * s_prev * s_prev2;
    power.max(0.0)
}

pub fn ekstrak_sidik_spektral(
    pcm: &[i16],
    sample_rate: u32,
) -> Result<[f32; JUMLAH_PITA_SPEKTRAL], ErrorVoiceId> {
    if !(8_000..=192_000).contains(&sample_rate) {
        return Err(ErrorVoiceId::SampleRateTidakValid(sample_rate));
    }
    let min_sampel = ((sample_rate as usize) * 50 / 1000).max(400);
    if pcm.len() < min_sampel {
        return Err(ErrorVoiceId::AudioTerlaluPendek {
            sampel: pcm.len(),
            min: min_sampel,
        });
    }

    let maks_sampel = (sample_rate as usize).saturating_mul(3);
    let irisan = &pcm[..pcm.len().min(maks_sampel)];
    let frame_len = ((sample_rate as usize) / 50).max(160);
    let sr_f = f64::from(sample_rate);

    let mut akm = [0.0f64; JUMLAH_PITA_SPEKTRAL];
    let mut jumlah_frame = 0usize;

    for frame in irisan.chunks_exact(frame_len) {
        let mut energi_frame = 0.0f64;
        for &s in frame {
            let v = f64::from(s) / 32768.0;
            energi_frame += v * v;
        }
        if (energi_frame / frame.len() as f64).sqrt() < 0.005 {
            continue;
        }
        for (i, &freq) in FREKUENSI_PITA_HZ.iter().enumerate() {
            if freq < sr_f * 0.45 {
                akm[i] += energi_goertzel_hamming(frame, freq, sr_f);
            }
        }
        jumlah_frame += 1;
    }

    if jumlah_frame == 0 {
        return Err(ErrorVoiceId::AudioHening);
    }

    let mut log_v = [0.0f64; JUMLAH_PITA_SPEKTRAL];
    let mut mean = 0.0f64;
    for i in 0..JUMLAH_PITA_SPEKTRAL {
        log_v[i] = (akm[i] / jumlah_frame as f64 + 1e-12).ln();
        mean += log_v[i];
    }
    mean /= JUMLAH_PITA_SPEKTRAL as f64;

    let mut norm_sq = 0.0f64;
    for v in &mut log_v {
        *v -= mean;
        norm_sq += *v * *v;
    }
    let norm = norm_sq.sqrt();
    if norm < 1e-9 {
        return Err(ErrorVoiceId::AudioHening);
    }

    let mut out = [0.0f32; JUMLAH_PITA_SPEKTRAL];
    for i in 0..JUMLAH_PITA_SPEKTRAL {
        out[i] = (log_v[i] / norm) as f32;
    }
    Ok(out)
}

fn kosinus_spektral(a: &[f32; JUMLAH_PITA_SPEKTRAL], b: &[f32; JUMLAH_PITA_SPEKTRAL]) -> f32 {
    let mut dot = 0.0f32;
    for i in 0..JUMLAH_PITA_SPEKTRAL {
        dot += a[i] * b[i];
    }
    dot.clamp(-1.0, 1.0)
}

#[derive(Debug, Clone)]
pub struct ProfilPemilikSuara {
    mode: ModeVoiceId,
    ambang: f32,
    vektor_pemilik: Option<[f32; JUMLAH_PITA_SPEKTRAL]>,
    jumlah_sampel_enroll: u32,
}

impl Default for ProfilPemilikSuara {
    fn default() -> Self {
        Self {
            mode: ModeVoiceId::Bebas,
            ambang: AMBANG_AUDIT_DEFAULT,
            vektor_pemilik: None,
            jumlah_sampel_enroll: 0,
        }
    }
}

impl ProfilPemilikSuara {
    pub fn new(mode: ModeVoiceId) -> Self {
        Self {
            mode,
            ..Self::default()
        }
    }

    pub fn mode(&self) -> ModeVoiceId {
        self.mode
    }

    pub fn atur_mode(&mut self, mode: ModeVoiceId) {
        self.mode = mode;
    }

    pub fn terdaftar(&self) -> bool {
        self.vektor_pemilik.is_some()
    }

    pub fn jumlah_sampel_enroll(&self) -> u32 {
        self.jumlah_sampel_enroll
    }

    pub fn daftar_pemilik(&mut self, pcm: &[i16], sample_rate: u32) -> Result<(), ErrorVoiceId> {
        let v = ekstrak_sidik_spektral(pcm, sample_rate)?;
        self.vektor_pemilik = Some(v);
        self.jumlah_sampel_enroll = 1;
        Ok(())
    }

    /// Menambah sampel enroll untuk merata-ratakan centroid pemilik (multi-sampel).
    pub fn tambah_sampel_enroll(
        &mut self,
        pcm: &[i16],
        sample_rate: u32,
    ) -> Result<(), ErrorVoiceId> {
        let baru = ekstrak_sidik_spektral(pcm, sample_rate)?;
        if let Some(lama) = self.vektor_pemilik {
            let n = self.jumlah_sampel_enroll.max(1) as f32;
            let mut gabung = [0.0f32; JUMLAH_PITA_SPEKTRAL];
            let mut norm_sq = 0.0f32;
            for i in 0..JUMLAH_PITA_SPEKTRAL {
                gabung[i] = (lama[i] * n + baru[i]) / (n + 1.0);
                norm_sq += gabung[i] * gabung[i];
            }
            let norm = norm_sq.sqrt().max(1e-9);
            for x in &mut gabung {
                *x /= norm;
            }
            self.vektor_pemilik = Some(gabung);
            self.jumlah_sampel_enroll = self.jumlah_sampel_enroll.saturating_add(1);
        } else {
            self.vektor_pemilik = Some(baru);
            self.jumlah_sampel_enroll = 1;
        }
        Ok(())
    }

    /// Serialisasi profil (mode, jumlah sampel, vektor spektral) ke
    /// teks sederhana untuk disimpan berkas. Bukan rahasia kata sandi,
    /// tetapi tetap data biometrik ringan: simpan lewat
    /// `simpan_ke_berkas` yang membungkus DPAPI di Windows.
    pub fn serialisasi(&self) -> String {
        let mode = match self.mode {
            ModeVoiceId::Bebas => "bebas",
            ModeVoiceId::AuditLabel => "audit_label",
        };
        let vektor = match &self.vektor_pemilik {
            Some(v) => v
                .iter()
                .map(|x| format!("{x:.6}"))
                .collect::<Vec<_>>()
                .join(","),
            None => String::new(),
        };
        format!(
            "semar-voice-id-v1\nmode={mode}\nsampel={}\nvektor={vektor}\n",
            self.jumlah_sampel_enroll
        )
    }

    pub fn deserialisasi(teks: &str) -> Result<Self, String> {
        let mut profil = Self::default();
        let mut kepala = false;
        for baris in teks.lines() {
            let baris = baris.trim();
            if baris == "semar-voice-id-v1" {
                kepala = true;
            } else if let Some(m) = baris.strip_prefix("mode=") {
                profil.mode = match m {
                    "bebas" => ModeVoiceId::Bebas,
                    "audit_label" => ModeVoiceId::AuditLabel,
                    _ => return Err(format!("mode voice id tidak dikenal: {m}")),
                };
            } else if let Some(s) = baris.strip_prefix("sampel=") {
                profil.jumlah_sampel_enroll =
                    s.parse().map_err(|_| "jumlah sampel rusak".to_string())?;
            } else if let Some(v) = baris.strip_prefix("vektor=") {
                if v.is_empty() {
                    profil.vektor_pemilik = None;
                } else {
                    let mut vektor = [0.0f32; JUMLAH_PITA_SPEKTRAL];
                    let bagian: Vec<&str> = v.split(',').collect();
                    if bagian.len() != JUMLAH_PITA_SPEKTRAL {
                        return Err("panjang vektor voice id rusak".to_string());
                    }
                    for (i, b) in bagian.iter().enumerate() {
                        let x: f32 = b.parse().map_err(|_| "vektor rusak".to_string())?;
                        if !x.is_finite() {
                            return Err("vektor tidak hingga".to_string());
                        }
                        vektor[i] = x;
                    }
                    profil.vektor_pemilik = Some(vektor);
                }
            }
        }
        if !kepala {
            return Err("format profil voice id tidak dikenal".to_string());
        }
        Ok(profil)
    }

    /// Simpan profil ke berkas: Windows dibungkus DPAPI per-pengguna
    /// (mekanisme yang sama dengan berkas kunci), Unix izin 0600.
    pub fn simpan_ke_berkas(&self, path: &std::path::Path) -> Result<(), String> {
        let isi = self.serialisasi();
        #[cfg(windows)]
        let isi = crate::win_security::bungkus_dpapi(isi.as_bytes())?;
        std::fs::write(path, &isi).map_err(|e| format!("simpan profil suara gagal: {e}"))?;
        #[cfg(windows)]
        let _ = crate::win_security::batasi_acl_berkas_pemilik(path);
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            let _ = std::fs::set_permissions(path, std::fs::Permissions::from_mode(0o600));
        }
        Ok(())
    }

    pub fn muat_dari_berkas(path: &std::path::Path) -> Result<Self, String> {
        let isi =
            std::fs::read_to_string(path).map_err(|e| format!("muat profil suara gagal: {e}"))?;
        let teks = match crate::win_security::buka_bungkus_dpapi(&isi) {
            Some(Ok(bytes)) => {
                String::from_utf8(bytes).map_err(|_| "profil suara bukan UTF-8".to_string())?
            }
            Some(Err(e)) => return Err(e),
            None => isi,
        };
        Self::deserialisasi(&teks)
    }

    /// Memberi label audit non-blocking (`diizinkan` selalu `true`).
    pub fn audit_suara(
        &self,
        pcm: &[i16],
        sample_rate: u32,
    ) -> Result<HasilAuditSuara, ErrorVoiceId> {
        if self.mode == ModeVoiceId::Bebas {
            return Ok(HasilAuditSuara {
                diizinkan: true,
                label: LabelSuara::ModeBebasTidakDiperiksa,
                kemiripan: None,
            });
        }
        let Some(ref ref_v) = self.vektor_pemilik else {
            return Ok(HasilAuditSuara {
                diizinkan: true,
                label: LabelSuara::BelumTerdaftar,
                kemiripan: None,
            });
        };
        let uji_v = match ekstrak_sidik_spektral(pcm, sample_rate) {
            Ok(v) => v,
            Err(_) => {
                return Ok(HasilAuditSuara {
                    diizinkan: true,
                    label: LabelSuara::AudioTidakCukup,
                    kemiripan: None,
                })
            }
        };
        let skor = kosinus_spektral(ref_v, &uji_v);
        let label = if skor >= self.ambang {
            LabelSuara::CocokPemilik
        } else {
            LabelSuara::BedaSpektral
        };
        Ok(HasilAuditSuara {
            diizinkan: true,
            label,
            kemiripan: Some(skor),
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn buat_nada(freqs: &[f64], sr: u32, durasi_ms: usize) -> Vec<i16> {
        let n = (sr as usize * durasi_ms) / 1000;
        let mut out = Vec::with_capacity(n);
        for i in 0..n {
            let t = i as f64 / f64::from(sr);
            let mut v = 0.0;
            for (k, &f) in freqs.iter().enumerate() {
                v += (2.0 * PI * f * t).sin() / (k as f64 + 1.0);
            }
            out.push((v * 8000.0).clamp(-32000.0, 32000.0) as i16);
        }
        out
    }

    #[test]
    fn uji_voice_id_pemilik_cocok_dan_mode_bebas_jujur() {
        let sr = 16_000;
        let pemilik_a = buat_nada(&[150.0, 440.0, 1180.0], sr, 600);
        let pemilik_b = buat_nada(&[155.0, 448.0, 1190.0], sr, 600);
        let lain = buat_nada(&[920.0, 2400.0, 3700.0], sr, 600);

        let mut prof = ProfilPemilikSuara::default();
        let bebas = prof.audit_suara(&lain, sr).expect("bebas");
        assert!(bebas.diizinkan);
        assert_eq!(bebas.kemiripan, None);

        prof.atur_mode(ModeVoiceId::AuditLabel);
        prof.daftar_pemilik(&pemilik_a, sr).expect("enroll");
        let h_ok = prof.audit_suara(&pemilik_b, sr).expect("ok");
        assert!(h_ok.diizinkan);
        assert_eq!(h_ok.label, LabelSuara::CocokPemilik);
        assert!(h_ok.kemiripan.unwrap_or(0.0) > 0.90);

        // Audio pendek: label jujur, bukan Err yang memblokir.
        let pendek = prof.audit_suara(&[100i16; 10], sr).expect("label");
        assert!(pendek.diizinkan);
        assert_eq!(pendek.label, LabelSuara::AudioTidakCukup);
        assert_eq!(pendek.kemiripan, None);

        // Serialisasi bolak-balik + berkas.
        let pulih = ProfilPemilikSuara::deserialisasi(&prof.serialisasi()).expect("pulih");
        assert!(pulih.terdaftar());
        assert_eq!(pulih.mode(), ModeVoiceId::AuditLabel);
        let path =
            std::env::temp_dir().join(format!("semar-voice-id-uji-{}.txt", std::process::id()));
        prof.simpan_ke_berkas(&path).expect("simpan");
        let dari_berkas = ProfilPemilikSuara::muat_dari_berkas(&path).expect("muat");
        assert!(dari_berkas.terdaftar());
        let _ = std::fs::remove_file(&path);

        let h_lain = prof.audit_suara(&lain, sr).expect("lain");
        assert!(h_lain.diizinkan);
        assert_eq!(h_lain.label, LabelSuara::BedaSpektral);
        assert!(h_lain.kemiripan.unwrap_or(1.0) < 0.50);
    }
}
