//! Gerbang suara opsional (opt-in pemilik).
//!
//! Aturan mutlak pemilik: SEMAR tidak pernah menolak pemiliknya
//! dan tidak ada BLOCK/izin secara bawaan. Karena itu mode
//! bawaan gerbang ini adalah `Bebas`: suara siapa pun yang
//! terdengar langsung bisa memerintah, persis perilaku lama.
//! Gerbang hanya aktif bila pemilik sendiri menyalakannya lewat
//! variabel lingkungan `SEMAR_VOICE_GATE=terkunci` sebelum
//! SEMAR dimulai; saat itu perintah suara wajib cocok dengan
//! sidik suara terdaftar (`voiceprint`), sedangkan teks panel/
//! CLI dan frasa berhenti darurat tidak pernah digerbang.
//!

/// Mode gerbang suara.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum ModeKeamanan {
    /// Bawaan mutlak: tanpa gerbang, suara siapa pun jalan.
    #[default]
    Bebas,
    /// Opt-in pemilik: suara wajib cocok sidik suara terdaftar.
    TerkunciSuaraBos,
}

/// Tingkat risiko aksi (label kebijakan, bukan izin).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TingkatRisiko {
    Sepele,
    Berisiko,
    Destruktif,
}

/// Keputusan gerbang untuk satu perintah.
#[derive(Debug, Clone, PartialEq)]
pub enum KeputusanGerbang {
    Jalankan,
    TolakSuaraAsing { skor: f32, ambang: f32 },
}

/// Nama variabel lingkungan opt-in gerbang suara.
pub const ENV_VOICE_GATE: &str = "SEMAR_VOICE_GATE";

/// Mode dari nilai env mentah. Hanya `terkunci` persis
/// (huruf besar/kecil bebas) yang menyalakan gerbang; nilai
/// lain/kosong/tidak ada = `Bebas`, supaya salah ketik tidak
/// pernah mengunci pemilik dari SEMAR-nya sendiri.
pub fn mode_dari_nilai_env(nilai: Option<&str>) -> ModeKeamanan {
    match nilai.map(|v| v.trim().to_ascii_lowercase()).as_deref() {
        Some("terkunci") => ModeKeamanan::TerkunciSuaraBos,
        _ => ModeKeamanan::Bebas,
    }
}

/// Mode gerbang aktif proses ini dari lingkungan.
pub fn mode_dari_env() -> ModeKeamanan {
    mode_dari_nilai_env(std::env::var(ENV_VOICE_GATE).ok().as_deref())
}

/// Kemiripan kosinus dua vektor sama panjang (0 bila tak sah).
pub fn cosine_similarity(a: &[f32], b: &[f32]) -> f32 {
    if a.len() != b.len() || a.is_empty() {
        return 0.0;
    }
    let mut dot = 0.0_f32;
    let mut na = 0.0_f32;
    let mut nb = 0.0_f32;
    for (x, y) in a.iter().zip(b.iter()) {
        dot += x * y;
        na += x * x;
        nb += y * y;
    }
    let denom = na.sqrt() * nb.sqrt();
    if denom <= 1e-6 {
        0.0
    } else {
        dot / denom
    }
}

/// Nilai satu perintah terhadap kebijakan gerbang. Di mesin,
/// jalur suara terkunci memakai `voiceprint::VoiceGuard`
/// (profil + cooldown kegagalan); fungsi murni ini adalah model
/// kebijakannya dan dipakai tes untuk mengunci semantik mode.
pub fn evaluasi_gerbang(
    mode: ModeKeamanan,
    sumber_suara: bool,
    _risiko: TingkatRisiko,
    profil_bos: Option<&[f32]>,
    vektor_masuk: Option<&[f32]>,
    ambang_suara: f32,
) -> KeputusanGerbang {
    if sumber_suara && mode == ModeKeamanan::TerkunciSuaraBos {
        match (profil_bos, vektor_masuk) {
            (Some(bos), Some(masuk)) => {
                let skor = cosine_similarity(bos, masuk);
                if skor < ambang_suara {
                    return KeputusanGerbang::TolakSuaraAsing {
                        skor,
                        ambang: ambang_suara,
                    };
                }
            }
            // Terkunci tetapi tidak ada profil/ciri untuk
            // dibandingkan: tidak bisa membuktikan suara pemilik,
            // jadi suara ditolak jujur (teks tetap jalan).
            _ => {
                return KeputusanGerbang::TolakSuaraAsing {
                    skor: 0.0,
                    ambang: ambang_suara,
                }
            }
        }
    }
    KeputusanGerbang::Jalankan
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn bawaan_bebas_tanpa_env() {
        assert_eq!(ModeKeamanan::default(), ModeKeamanan::Bebas);
        assert_eq!(mode_dari_nilai_env(None), ModeKeamanan::Bebas);
        assert_eq!(mode_dari_nilai_env(Some("")), ModeKeamanan::Bebas);
        assert_eq!(mode_dari_nilai_env(Some("bebas")), ModeKeamanan::Bebas);
        // Salah ketik tidak pernah mengunci pemilik.
        assert_eq!(mode_dari_nilai_env(Some("terkunc")), ModeKeamanan::Bebas);
        assert_eq!(mode_dari_nilai_env(Some("konfirmasi")), ModeKeamanan::Bebas);
    }

    #[test]
    fn opt_in_terkunci_dari_env() {
        assert_eq!(
            mode_dari_nilai_env(Some("terkunci")),
            ModeKeamanan::TerkunciSuaraBos
        );
        assert_eq!(
            mode_dari_nilai_env(Some(" Terkunci ")),
            ModeKeamanan::TerkunciSuaraBos
        );
    }

    #[test]
    fn bebas_suara_asing_tetap_jalan() {
        let bos = [0.9_f32, 0.2, 0.1, 0.0];
        let tv = [0.0_f32, 0.1, 0.9, 0.8];
        let res = evaluasi_gerbang(
            ModeKeamanan::Bebas,
            true,
            TingkatRisiko::Destruktif,
            Some(&bos),
            Some(&tv),
            0.78,
        );
        assert_eq!(res, KeputusanGerbang::Jalankan);
    }

    #[test]
    fn terkunci_menolak_suara_tv_dan_tanpa_profil() {
        let bos = [0.9_f32, 0.2, 0.1, 0.0];
        let tv = [0.0_f32, 0.1, 0.9, 0.8];
        let res = evaluasi_gerbang(
            ModeKeamanan::TerkunciSuaraBos,
            true,
            TingkatRisiko::Destruktif,
            Some(&bos),
            Some(&tv),
            0.78,
        );
        assert!(matches!(res, KeputusanGerbang::TolakSuaraAsing { .. }));
        let tanpa_profil = evaluasi_gerbang(
            ModeKeamanan::TerkunciSuaraBos,
            true,
            TingkatRisiko::Sepele,
            None,
            Some(&tv),
            0.78,
        );
        assert!(matches!(
            tanpa_profil,
            KeputusanGerbang::TolakSuaraAsing { .. }
        ));
        // Teks tidak pernah digerbang walau mode terkunci.
        let teks = evaluasi_gerbang(
            ModeKeamanan::TerkunciSuaraBos,
            false,
            TingkatRisiko::Destruktif,
            None,
            None,
            0.78,
        );
        assert_eq!(teks, KeputusanGerbang::Jalankan);
    }

    #[test]
    fn terkunci_mengizinkan_suara_bos_yang_cocok() {
        let bos = [0.8_f32, 0.4, 0.2, 0.1];
        let masuk = [0.81_f32, 0.39, 0.21, 0.1];
        let res = evaluasi_gerbang(
            ModeKeamanan::TerkunciSuaraBos,
            true,
            TingkatRisiko::Berisiko,
            Some(&bos),
            Some(&masuk),
            0.78,
        );
        assert_eq!(res, KeputusanGerbang::Jalankan);
    }
}
