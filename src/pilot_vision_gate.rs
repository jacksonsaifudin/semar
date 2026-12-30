//! SEMAR v0.9.9 — Stateful Pilot Vision Gate (Frame Memory + Auto-Crop `DirtyRect`).
//!
//! Menjembatani `screen_diff` langsung ke Pilot Loop agar pemanggilan Vision AI sehemat mungkin:
//! - Menyimpan frame acuan terakhir (`baseline`) di RAM secara efisien.
//! - Jika layar tidak berubah bermakna -> `KeputusanVision::Lewati` (0 token Vision AI).
//! - Jika hanya sebagian layar berubah -> memperluas `DirtyRect` dengan padding aman lalu
//!   memotong piksel memakai `crop_frame_dirty_rect` (`KeputusanVision::KirimCrop`).
//! - Jika frame pertama, resolusi berubah, atau >65% layar berubah -> `KeputusanVision::KirimLayarPenuh`.
//!
//! Pure Rust 2021, nol dependensi crate eksternal, nol `.unwrap()` di kode produksi.

use crate::screen_diff::{bandingkan_frame_layar, crop_frame_dirty_rect, DirtyRect};

/// Konfigurasi gerbang Vision AI untuk Pilot Loop.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct KonfigGerbangVision {
    pub ambang_hamming: u32,
    pub ambang_beda_piksel: u8,
    /// Padding piksel di sekitar `DirtyRect` agar batas tombol/label UI tidak terpotong ketat.
    pub padding_crop_px: u32,
    /// Jika rasio tile berubah >= nilai ini, kirim layar penuh saja (default `0.65`).
    pub rasio_fallback_layar_penuh: f32,
    /// Sesudah sekian frame Lewati berturut, kirim layar penuh sekali
    /// sebagai heartbeat supaya perubahan yang terlewat sampling
    /// akhirnya terlihat. 0 = heartbeat mati.
    pub maks_frame_lewat_sebelum_heartbeat: u64,
}

impl Default for KonfigGerbangVision {
    fn default() -> Self {
        Self {
            ambang_hamming: 4,
            ambang_beda_piksel: 16,
            padding_crop_px: 16,
            rasio_fallback_layar_penuh: 0.65,
            maks_frame_lewat_sebelum_heartbeat: 600,
        }
    }
}

/// Keputusan terstruktur bagi Pilot Loop sebelum memanggil model Vision AI.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum KeputusanVision {
    /// Layar tidak berubah bermakna; lewati pemanggilan Vision AI (hemat 100% token).
    Lewati { jarak_hamming: u32 },
    /// Kirim frame layar penuh (frame perdana, resolusi berubah, atau perubahan massal).
    KirimLayarPenuh {
        lebar: u32,
        tinggi: u32,
        alasan: &'static str,
    },
    /// Kirim hanya potongan area yang berubah untuk menghemat bandwidth & token Vision AI.
    KirimCrop {
        rect: DirtyRect,
        buffer_crop: Vec<u8>,
        hemat_piksel_persen: u8,
    },
}

/// Pengendali stateful pemanggilan Vision AI untuk Pilot Loop SEMAR v0.9.9.
#[derive(Debug, Clone)]
pub struct GerbangVisionPilot {
    konfig: KonfigGerbangVision,
    frame_terakhir: Vec<u8>,
    /// Frame calon acuan dari keputusan Kirim* terakhir. Acuan resmi
    /// hanya berpindah sesudah pemanggil mengakui (ack) bahwa frame
    /// itu benar-benar sudah diproses Vision; sebelum ack, frame yang
    /// sama dievaluasi ulang terhadap acuan lama dan dikirim lagi.
    calon_acuan: Option<(Vec<u8>, u32, u32, usize)>,
    lewat_berturut: u64,
    lebar_terakhir: u32,
    tinggi_terakhir: u32,
    bpp_terakhir: usize,
    total_frame: u64,
    frame_dilewati: u64,
    frame_dicrop: u64,
    frame_penuh: u64,
}

impl Default for GerbangVisionPilot {
    fn default() -> Self {
        Self::baru(KonfigGerbangVision::default())
    }
}

impl GerbangVisionPilot {
    pub fn baru(mut konfig: KonfigGerbangVision) -> Self {
        if !konfig.rasio_fallback_layar_penuh.is_finite() {
            konfig.rasio_fallback_layar_penuh = 0.65;
        }
        konfig.rasio_fallback_layar_penuh = konfig.rasio_fallback_layar_penuh.clamp(0.1, 1.0);
        Self {
            konfig,
            frame_terakhir: Vec::new(),
            calon_acuan: None,
            lewat_berturut: 0,
            lebar_terakhir: 0,
            tinggi_terakhir: 0,
            bpp_terakhir: 0,
            total_frame: 0,
            frame_dilewati: 0,
            frame_dicrop: 0,
            frame_penuh: 0,
        }
    }

    /// Mengevaluasi frame layar baru terhadap frame acuan terakhir.
    pub fn evaluasi_frame(
        &mut self,
        frame: &[u8],
        lebar: u32,
        tinggi: u32,
        bpp: usize,
    ) -> Option<KeputusanVision> {
        if lebar == 0 || tinggi == 0 || (bpp != 3 && bpp != 4) {
            return None;
        }
        let min_len = (lebar as usize)
            .checked_mul(tinggi as usize)?
            .checked_mul(bpp)?;
        if frame.len() < min_len {
            return None;
        }

        self.total_frame = self.total_frame.saturating_add(1);
        let slice_valid = &frame[..min_len];

        // Frame perdana atau perubahan resolusi/format piksel
        if self.frame_terakhir.is_empty()
            || self.lebar_terakhir != lebar
            || self.tinggi_terakhir != tinggi
            || self.bpp_terakhir != bpp
        {
            let alasan = if self.frame_terakhir.is_empty() {
                "frame_perdana"
            } else {
                "resolusi_berubah"
            };
            // Frame perdana langsung jadi acuan (belum ada acuan lama
            // yang bisa hilang); perubahan berikutnya baru resmi
            // sesudah ack supaya kegagalan Vision tidak menelan ubahan.
            if self.frame_terakhir.is_empty() {
                self.simpan_acuan(slice_valid, lebar, tinggi, bpp);
            }
            self.calon_acuan = Some((slice_valid.to_vec(), lebar, tinggi, bpp));
            self.lewat_berturut = 0;
            self.frame_penuh = self.frame_penuh.saturating_add(1);
            return Some(KeputusanVision::KirimLayarPenuh {
                lebar,
                tinggi,
                alasan,
            });
        }

        let diff = bandingkan_frame_layar(
            &self.frame_terakhir,
            slice_valid,
            lebar,
            tinggi,
            bpp,
            self.konfig.ambang_hamming,
            self.konfig.ambang_beda_piksel,
        )?;

        if !diff.layak_panggil_vision {
            self.lewat_berturut = self.lewat_berturut.saturating_add(1);
            let maks = self.konfig.maks_frame_lewat_sebelum_heartbeat;
            if maks > 0 && self.lewat_berturut >= maks {
                self.lewat_berturut = 0;
                self.calon_acuan = Some((slice_valid.to_vec(), lebar, tinggi, bpp));
                self.frame_penuh = self.frame_penuh.saturating_add(1);
                return Some(KeputusanVision::KirimLayarPenuh {
                    lebar,
                    tinggi,
                    alasan: "heartbeat",
                });
            }
            self.frame_dilewati = self.frame_dilewati.saturating_add(1);
            return Some(KeputusanVision::Lewati {
                jarak_hamming: diff.jarak_hamming_dhash,
            });
        }

        // Layar berubah bermakna -> calon acuan, resmi sesudah ack.
        self.lewat_berturut = 0;
        self.calon_acuan = Some((slice_valid.to_vec(), lebar, tinggi, bpp));

        if diff.rasio_tile_berubah < self.konfig.rasio_fallback_layar_penuh {
            if let Some(bbox) = diff.bounding_box {
                let padded = perluas_dirty_rect(bbox, self.konfig.padding_crop_px, lebar, tinggi);
                let total_px = u64::from(lebar).saturating_mul(u64::from(tinggi));
                let crop_px = u64::from(padded.lebar).saturating_mul(u64::from(padded.tinggi));
                if total_px > 0 && crop_px < total_px {
                    if let Some(buf) =
                        crop_frame_dirty_rect(slice_valid, lebar, tinggi, bpp, padded)
                    {
                        let hemat = (((total_px - crop_px) * 100) / total_px).min(100) as u8;
                        self.frame_dicrop = self.frame_dicrop.saturating_add(1);
                        return Some(KeputusanVision::KirimCrop {
                            rect: padded,
                            buffer_crop: buf,
                            hemat_piksel_persen: hemat,
                        });
                    }
                }
            }
        }

        self.frame_penuh = self.frame_penuh.saturating_add(1);
        Some(KeputusanVision::KirimLayarPenuh {
            lebar,
            tinggi,
            alasan: "perubahan_luas",
        })
    }

    /// Mereset frame acuan sehingga frame berikutnya selalu dikirim penuh.
    /// Akui frame Kirim* terakhir sudah diproses: calon acuan menjadi
    /// acuan resmi. Mengembalikan false bila tidak ada calon menunggu.
    pub fn ack_terakhir(&mut self) -> bool {
        let Some((data, lebar, tinggi, bpp)) = self.calon_acuan.take() else {
            return false;
        };
        self.simpan_acuan(&data, lebar, tinggi, bpp);
        true
    }

    pub fn menunggu_ack(&self) -> bool {
        self.calon_acuan.is_some()
    }

    pub fn reset_acuan(&mut self) {
        self.calon_acuan = None;
        self.lewat_berturut = 0;
        self.frame_terakhir.clear();
        self.lebar_terakhir = 0;
        self.tinggi_terakhir = 0;
        self.bpp_terakhir = 0;
    }

    pub fn statistik(&self) -> (u64, u64, u64, u64) {
        (
            self.total_frame,
            self.frame_dilewati,
            self.frame_dicrop,
            self.frame_penuh,
        )
    }

    fn simpan_acuan(&mut self, data: &[u8], lebar: u32, tinggi: u32, bpp: usize) {
        self.frame_terakhir.clear();
        self.frame_terakhir.extend_from_slice(data);
        self.lebar_terakhir = lebar;
        self.tinggi_terakhir = tinggi;
        self.bpp_terakhir = bpp;
    }
}

fn perluas_dirty_rect(rect: DirtyRect, pad: u32, lebar: u32, tinggi: u32) -> DirtyRect {
    let x0 = rect.x.saturating_sub(pad);
    let y0 = rect.y.saturating_sub(pad);
    let x1 = rect
        .x
        .saturating_add(rect.lebar)
        .saturating_add(pad)
        .min(lebar);
    let y1 = rect
        .y
        .saturating_add(rect.tinggi)
        .saturating_add(pad)
        .min(tinggi);
    DirtyRect {
        x: x0,
        y: y0,
        lebar: x1.saturating_sub(x0),
        tinggi: y1.saturating_sub(y0),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn uji_siklus_penuh_gerbang_vision_pilot() {
        let mut gate = GerbangVisionPilot::baru(KonfigGerbangVision {
            ambang_hamming: 4,
            ambang_beda_piksel: 16,
            padding_crop_px: 2,
            rasio_fallback_layar_penuh: 0.65,
            maks_frame_lewat_sebelum_heartbeat: 3,
        });

        let lebar = 64u32;
        let tinggi = 64u32;
        let frame1 = vec![20u8; (lebar * tinggi * 4) as usize];

        // 1. Frame perdana -> kirim penuh
        let k1 = gate
            .evaluasi_frame(&frame1, lebar, tinggi, 4)
            .expect("frame 1 valid");
        assert!(matches!(
            k1,
            KeputusanVision::KirimLayarPenuh {
                alasan: "frame_perdana",
                ..
            }
        ));

        // 2. Frame identik -> lewati (hemat 100%)
        let k2 = gate
            .evaluasi_frame(&frame1, lebar, tinggi, 4)
            .expect("frame 2 valid");
        assert!(matches!(k2, KeputusanVision::Lewati { jarak_hamming: 0 }));

        // 3. Ubah area kecil (2 tile) -> auto-crop DirtyRect
        let mut frame3 = frame1.clone();
        for y in 0..16u32 {
            for x in 0..16u32 {
                let idx = ((y * lebar + x) * 4) as usize;
                frame3[idx] = 240;
                frame3[idx + 1] = 240;
                frame3[idx + 2] = 240;
            }
        }
        let k3 = gate
            .evaluasi_frame(&frame3, lebar, tinggi, 4)
            .expect("frame 3 valid");
        match k3 {
            KeputusanVision::KirimCrop {
                rect,
                buffer_crop,
                hemat_piksel_persen,
            } => {
                assert!(hemat_piksel_persen >= 70);
                assert_eq!(buffer_crop.len(), (rect.lebar * rect.tinggi * 4) as usize);
            }
            other => panic!("harus KirimCrop, dapat: {other:?}"),
        }

        // 4. Ubah seluruh layar -> fallback layar penuh
        let frame4 = vec![200u8; (lebar * tinggi * 4) as usize];
        let k4 = gate
            .evaluasi_frame(&frame4, lebar, tinggi, 4)
            .expect("frame 4 valid");
        assert!(matches!(
            k4,
            KeputusanVision::KirimLayarPenuh {
                alasan: "perubahan_luas",
                ..
            }
        ));

        let (tot, skip, crop, full) = gate.statistik();
        assert_eq!((tot, skip, crop, full), (4, 1, 1, 2));

        // Sebelum ack acuan belum berpindah; sesudah ack frame yang
        // sama menjadi Lewati, lalu heartbeat memaksa layar penuh.
        assert!(gate.menunggu_ack());
        assert!(gate.ack_terakhir());
        assert!(!gate.menunggu_ack());
        for _ in 0..2 {
            assert!(matches!(
                gate.evaluasi_frame(&frame4, lebar, tinggi, 4),
                Some(KeputusanVision::Lewati { .. })
            ));
        }
        assert!(matches!(
            gate.evaluasi_frame(&frame4, lebar, tinggi, 4),
            Some(KeputusanVision::KirimLayarPenuh {
                alasan: "heartbeat",
                ..
            })
        ));
    }
}
