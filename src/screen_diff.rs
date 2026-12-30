//! SEMAR v0.9.9 — Pure Rust Screen-Diff, Perceptual dHash & Dirty-Rect Crop (<1 ms CPU, 0 GPU).
//!
//! Menghemat hingga signifikan (bergantung beban layar; perlu pengukuran lokal) token Vision AI pada Pilot Loop:
//! - Menghitung 64-bit difference hash (`dHash` 9x8 grayscale) dengan aritmetika bebas overflow.
//! - Menghitung *dirty-rect* berbasis grid tile 8x8 dengan sampling 5 titik (tengah + 4 pojok)
//!   serta penjagaan `ambang_hamming == 0` dan `ambang_beda_piksel == 0`.
//! - Menyediakan `crop_frame_dirty_rect` untuk memotong hanya area layar yang berubah
//!   sebelum dikirim ke Vision AI.
//!
//! Pure Rust 2021, nol dependensi crate eksternal, nol `.unwrap()` di kode produksi.

/// Kotak perubahan layar (piksel inklusif-eksklusif).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct DirtyRect {
    pub x: u32,
    pub y: u32,
    pub lebar: u32,
    pub tinggi: u32,
}

/// Hasil perbandingan dua frame layar.
#[derive(Debug, Clone, PartialEq)]
pub struct HasilDiffLayar {
    /// Jarak Hamming antara dHash frame lama dan baru (`0..=64`).
    pub jarak_hamming_dhash: u32,
    /// Rasio tile yang berubah (`0.0..=1.0`).
    pub rasio_tile_berubah: f32,
    /// `true` jika layar dinilai berubah secara bermakna dan layak dikirim ke Vision AI.
    pub layak_panggil_vision: bool,
    /// Bounding-box area yang berubah (`None` jika tidak ada perbedaan signifikan).
    pub bounding_box: Option<DirtyRect>,
}

/// Menghitung luminance BT.601 integer (`0..=255`) dari satu piksel RGB.
#[inline]
fn luminance_rgb(r: u8, g: u8, b: u8) -> u8 {
    let val = (u32::from(r) * 77 + u32::from(g) * 150 + u32::from(b) * 29) >> 8;
    val as u8
}

/// Menghitung 64-bit perceptual difference hash (`dHash`) dari buffer RGBA/RGB/BGRA mentah.
/// `bytes_per_pixel` harus `3` (RGB) atau `4` (RGBA/BGRA).
pub fn hitung_dhash_64(
    frame: &[u8],
    lebar: u32,
    tinggi: u32,
    bytes_per_pixel: usize,
) -> Option<u64> {
    if lebar == 0 || tinggi == 0 || (bytes_per_pixel != 3 && bytes_per_pixel != 4) {
        return None;
    }
    let min_len = (lebar as usize)
        .checked_mul(tinggi as usize)?
        .checked_mul(bytes_per_pixel)?;
    if frame.len() < min_len {
        return None;
    }

    // Downsample ke grid 9x8 grayscale (memakai u64 agar bebas overflow pada target 32-bit)
    let mut grid = [0u8; 9 * 8];
    for gy in 0..8usize {
        let sy = ((gy as u64 * u64::from(tinggi)) / 8) as usize;
        for gx in 0..9usize {
            let sx = ((gx as u64 * u64::from(lebar)) / 9) as usize;
            let idx = (sy * (lebar as usize) + sx) * bytes_per_pixel;
            grid[gy * 9 + gx] = luminance_rgb(frame[idx], frame[idx + 1], frame[idx + 2]);
        }
    }

    let mut hash: u64 = 0;
    let mut bit: u32 = 0;
    for gy in 0..8usize {
        for gx in 0..8usize {
            if grid[gy * 9 + gx] > grid[gy * 9 + gx + 1] {
                hash |= 1u64 << bit;
            }
            bit += 1;
        }
    }
    Some(hash)
}

/// Menghitung jarak Hamming (`0..=64`) antara dua dHash 64-bit.
#[inline]
pub fn jarak_hamming(a: u64, b: u64) -> u32 {
    (a ^ b).count_ones()
}

/// Membandingkan dua frame layar dan menghasilkan keputusan apakah Vision AI perlu dipanggil.
pub fn bandingkan_frame_layar(
    lama: &[u8],
    baru: &[u8],
    lebar: u32,
    tinggi: u32,
    bytes_per_pixel: usize,
    ambang_hamming: u32,
    ambang_beda_piksel: u8,
) -> Option<HasilDiffLayar> {
    let hash_lama = hitung_dhash_64(lama, lebar, tinggi, bytes_per_pixel)?;
    let hash_baru = hitung_dhash_64(baru, lebar, tinggi, bytes_per_pixel)?;
    let hamming = jarak_hamming(hash_lama, hash_baru);

    // Guard agar ambang_beda_piksel == 0 tidak menandai piksel identik sebagai berubah.
    let ambang_piksel = ambang_beda_piksel.max(1);

    let grid_n = 8u32;
    let tile_w = (lebar / grid_n).max(1);
    let tile_h = (tinggi / grid_n).max(1);
    let mut tile_berubah = 0u32;
    let mut total_tile = 0u32;

    let mut min_x = u32::MAX;
    let mut min_y = u32::MAX;
    let mut max_x = 0u32;
    let mut max_y = 0u32;

    for ty in 0..grid_n {
        let y0 = ty.saturating_mul(tile_h);
        if y0 >= tinggi {
            break;
        }
        let y1 = if ty == grid_n - 1 {
            tinggi
        } else {
            y0.saturating_add(tile_h).min(tinggi)
        };
        for tx in 0..grid_n {
            let x0 = tx.saturating_mul(tile_w);
            if x0 >= lebar {
                break;
            }
            let x1 = if tx == grid_n - 1 {
                lebar
            } else {
                x0.saturating_add(tile_w).min(lebar)
            };
            total_tile += 1;

            // Sampling 5 titik per tile (tengah + 4 pojok), titik tengah bebas overflow u32.
            let x_mid = x0 + (x1 - x0) / 2;
            let y_mid = y0 + (y1 - y0) / 2;
            let x_end = x1.saturating_sub(1);
            let y_end = y1.saturating_sub(1);
            let sampel_coords = [
                (x_mid, y_mid),
                (x0, y0),
                (x_end, y0),
                (x0, y_end),
                (x_end, y_end),
            ];
            let mut beda = false;
            for (sx, sy) in sampel_coords {
                let idx = ((sy as usize) * (lebar as usize) + (sx as usize)) * bytes_per_pixel;
                let dr = lama[idx].abs_diff(baru[idx]);
                let dg = lama[idx + 1].abs_diff(baru[idx + 1]);
                let db = lama[idx + 2].abs_diff(baru[idx + 2]);
                if dr.max(dg).max(db) >= ambang_piksel {
                    beda = true;
                    break;
                }
            }

            if beda {
                tile_berubah += 1;
                min_x = min_x.min(x0);
                min_y = min_y.min(y0);
                max_x = max_x.max(x1);
                max_y = max_y.max(y1);
            }
        }
    }

    let rasio = if total_tile == 0 {
        0.0
    } else {
        (tile_berubah as f32) / (total_tile as f32)
    };
    let bounding_box = if tile_berubah > 0 {
        Some(DirtyRect {
            x: min_x,
            y: min_y,
            lebar: max_x.saturating_sub(min_x),
            tinggi: max_y.saturating_sub(min_y),
        })
    } else {
        None
    };

    // Guard `ambang_hamming > 0` agar frame identik tidak memicu Vision AI saat ambang disetel 0.
    // Satu tile berubah pun layak: dialog kecil (konfirmasi, menu)
    // sering hanya menyentuh satu tile dan tidak boleh dilewati.
    let layak_panggil_vision =
        (ambang_hamming > 0 && hamming >= ambang_hamming) || tile_berubah >= 1;
    Some(HasilDiffLayar {
        jarak_hamming_dhash: hamming,
        rasio_tile_berubah: rasio,
        layak_panggil_vision,
        bounding_box,
    })
}

/// Memotong sub-buffer piksel sesuai `DirtyRect` agar Pilot Loop hanya mengirim area yang berubah.
pub fn crop_frame_dirty_rect(
    frame: &[u8],
    lebar: u32,
    tinggi: u32,
    bytes_per_pixel: usize,
    rect: DirtyRect,
) -> Option<Vec<u8>> {
    if rect.lebar == 0 || rect.tinggi == 0 || (bytes_per_pixel != 3 && bytes_per_pixel != 4) {
        return None;
    }
    let end_x = rect.x.checked_add(rect.lebar)?;
    let end_y = rect.y.checked_add(rect.tinggi)?;
    if end_x > lebar || end_y > tinggi {
        return None;
    }
    let min_len = (lebar as usize)
        .checked_mul(tinggi as usize)?
        .checked_mul(bytes_per_pixel)?;
    if frame.len() < min_len {
        return None;
    }

    let row_bytes = (rect.lebar as usize).checked_mul(bytes_per_pixel)?;
    let total_out = row_bytes.checked_mul(rect.tinggi as usize)?;
    let mut out = Vec::with_capacity(total_out);
    let stride = (lebar as usize).checked_mul(bytes_per_pixel)?;
    let x_off = (rect.x as usize).checked_mul(bytes_per_pixel)?;

    for row in rect.y..end_y {
        let start = (row as usize) * stride + x_off;
        out.extend_from_slice(&frame[start..start + row_bytes]);
    }
    Some(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn uji_frame_identik_ambang_nol_dan_crop_dirty_rect() {
        let lebar = 32u32;
        let tinggi = 32u32;
        let lama = vec![30u8; (lebar * tinggi * 4) as usize];
        let mut baru = lama.clone();

        // Identik -> tidak perlu panggil Vision AI, bahkan jika kedua ambang == 0
        let diff_sama = bandingkan_frame_layar(&lama, &baru, lebar, tinggi, 4, 4, 16)
            .expect("diff harus valid");
        assert_eq!(diff_sama.jarak_hamming_dhash, 0);
        assert!(!diff_sama.layak_panggil_vision);
        assert!(diff_sama.bounding_box.is_none());

        let diff_ambang_nol = bandingkan_frame_layar(&lama, &baru, lebar, tinggi, 4, 0, 0)
            .expect("diff ambang 0 harus valid");
        assert!(!diff_ambang_nol.layak_panggil_vision);
        assert!(diff_ambang_nol.bounding_box.is_none());

        // Ubah kuadran kanan bawah menjadi putih terang lalu uji auto-crop
        for y in 16..32u32 {
            for x in 16..32u32 {
                let idx = ((y * lebar + x) * 4) as usize;
                baru[idx] = 240;
                baru[idx + 1] = 240;
                baru[idx + 2] = 240;
            }
        }
        let diff_beda = bandingkan_frame_layar(&lama, &baru, lebar, tinggi, 4, 4, 16)
            .expect("diff beda harus valid");
        assert!(diff_beda.layak_panggil_vision);
        let bbox = diff_beda.bounding_box.expect("bounding_box harus ada");
        let cropped = crop_frame_dirty_rect(&baru, lebar, tinggi, 4, bbox)
            .expect("crop dirty rect harus valid");
        assert_eq!(cropped.len(), (bbox.lebar * bbox.tinggi * 4) as usize);
        assert_eq!(cropped[0], 240);
    }
}
