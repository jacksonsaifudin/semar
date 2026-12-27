//! Backend visual/OCR grounding murni Rust, nol dependensi eksternal.
//!
//! Modul ini adalah jalur piksel SEMAR: ia membaca gambar tangkapan
//! layar sederhana (PGM/PPM/PBM/BMP), menemukan wilayah teks dan
//! kontrol dari pikselnya sendiri, membaca label Latin/angka dengan
//! OCR templat 5x7, mencari templat gambar dengan integral image,
//! menggabungkan kandidat visual beserta skornya, dan melakukan
//! crop-zoom rekursif yang benar-benar memotong serta memperbesar
//! piksel sampai target kecil terbaca. Tidak ada model eksternal,
//! tidak ada jaringan, tidak ada `unsafe`.
//!
//! Semua masukan diperlakukan sebagai data tak tepercaya: ukuran
//! berkas, dimensi, jumlah piksel, jumlah komponen, jumlah kandidat,
//! posisi pencarian templat, dan simpul crop-zoom semuanya dibatasi
//! konstanta `MAX_*` di bawah, aritmetika ukuran memakai operasi
//! checked/saturating, dan berkas rusak menghasilkan [`VisualError`]
//! terstruktur — bukan panik dan bukan alokasi raksasa.
//!
//! Skor di seluruh modul memakai skala milli `0..=1000`
//! (1000 = sempurna), konsisten dengan modul grounding lain.
//! Persegi adalah half-open: `[x, x+w) x [y, y+h)`.

use std::fmt;
use std::time::Instant;

/// Ukuran berkas gambar maksimum yang diterima dekoder (64 MiB).
pub const MAX_INPUT_BYTES: usize = 64 * 1024 * 1024;
/// Sisi gambar maksimum (piksel) per sumbu.
pub const MAX_DIMENSION: u32 = 16_384;
/// Jumlah piksel maksimum satu gambar (16 megapiksel). Layar 4K
/// (3840x2160 = 8,3 MP) lolos dengan margin; klaim dimensi raksasa
/// pada header rusak ditolak sebelum alokasi apa pun.
pub const MAX_PIXELS: usize = 16_777_216;
/// Komponen terhubung maksimum yang dienumerasi satu panggilan.
pub const MAX_COMPONENTS: usize = 20_000;
/// Kandidat visual maksimum yang dikembalikan satu deteksi.
pub const MAX_CANDIDATES: usize = 512;
/// Baris OCR maksimum satu gambar.
pub const MAX_OCR_LINES: usize = 256;
/// Karakter OCR maksimum satu gambar.
pub const MAX_OCR_CHARS: usize = 4_096;
/// Panjang teks maksimum untuk render/draw 5x7.
pub const MAX_TEXT_CHARS: usize = 4_096;
/// Skala render teks 5x7 maksimum.
pub const MAX_TEXT_SCALE: u32 = 32;
/// Posisi pencarian templat maksimum sesudah stride adaptif.
pub const MAX_TEMPLATE_POSITIONS: usize = 1_000_000;
/// Kedalaman crop-zoom maksimum yang diizinkan konfigurasi.
pub const MAX_CROP_ZOOM_DEPTH: u8 = 4;
/// Simpul crop-zoom maksimum satu pencarian (anggaran DoS).
pub const MAX_CROP_ZOOM_NODES: usize = 85;
/// Sisi viewport crop-zoom maksimum.
pub const MAX_VIEWPORT_DIMENSION: u32 = 2_048;

/// Persegi half-open dalam koordinat piksel.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct Rect {
    pub x: i32,
    pub y: i32,
    pub w: u32,
    pub h: u32,
}

impl Rect {
    pub fn new(x: i32, y: i32, w: u32, h: u32) -> Option<Self> {
        if w == 0 || h == 0 {
            None
        } else {
            Some(Self { x, y, w, h })
        }
    }

    pub fn full(width: u32, height: u32) -> Self {
        Self {
            x: 0,
            y: 0,
            w: width,
            h: height,
        }
    }

    pub fn right(self) -> i64 {
        i64::from(self.x) + i64::from(self.w)
    }

    pub fn bottom(self) -> i64 {
        i64::from(self.y) + i64::from(self.h)
    }

    pub fn area(self) -> u64 {
        u64::from(self.w) * u64::from(self.h)
    }

    pub fn center(self) -> (i32, i32) {
        (
            (i64::from(self.x) + i64::from(self.w / 2))
                .clamp(i64::from(i32::MIN), i64::from(i32::MAX)) as i32,
            (i64::from(self.y) + i64::from(self.h / 2))
                .clamp(i64::from(i32::MIN), i64::from(i32::MAX)) as i32,
        )
    }

    pub fn contains_point(self, x: i32, y: i32) -> bool {
        i64::from(x) >= i64::from(self.x)
            && i64::from(x) < self.right()
            && i64::from(y) >= i64::from(self.y)
            && i64::from(y) < self.bottom()
    }

    pub fn contains_rect(self, other: Rect) -> bool {
        i64::from(other.x) >= i64::from(self.x)
            && i64::from(other.y) >= i64::from(self.y)
            && other.right() <= self.right()
            && other.bottom() <= self.bottom()
    }

    pub fn intersection(self, other: Rect) -> Option<Rect> {
        let x = i64::from(self.x).max(i64::from(other.x));
        let y = i64::from(self.y).max(i64::from(other.y));
        let right = self.right().min(other.right());
        let bottom = self.bottom().min(other.bottom());
        if right <= x || bottom <= y {
            return None;
        }
        Some(Rect {
            x: x.clamp(i64::from(i32::MIN), i64::from(i32::MAX)) as i32,
            y: y.clamp(i64::from(i32::MIN), i64::from(i32::MAX)) as i32,
            w: (right - x).min(i64::from(u32::MAX)) as u32,
            h: (bottom - y).min(i64::from(u32::MAX)) as u32,
        })
    }

    /// Kotak pembatas terkecil yang memuat kedua persegi.
    pub fn union(self, other: Rect) -> Rect {
        let x = i64::from(self.x).min(i64::from(other.x));
        let y = i64::from(self.y).min(i64::from(other.y));
        let right = self.right().max(other.right());
        let bottom = self.bottom().max(other.bottom());
        Rect {
            x: x.clamp(i64::from(i32::MIN), i64::from(i32::MAX)) as i32,
            y: y.clamp(i64::from(i32::MIN), i64::from(i32::MAX)) as i32,
            w: (right - x).clamp(0, i64::from(u32::MAX)) as u32,
            h: (bottom - y).clamp(0, i64::from(u32::MAX)) as u32,
        }
    }

    /// Persegi diperluas `pad_x`/`pad_y` piksel ke semua sisi,
    /// lalu dijepit ke dalam `bounds` bila diberikan lewat
    /// [`Rect::intersection`] oleh pemanggil.
    pub fn expanded(self, pad_x: u32, pad_y: u32) -> Rect {
        Rect {
            x: self.x.saturating_sub(pad_x.min(i32::MAX as u32) as i32),
            y: self.y.saturating_sub(pad_y.min(i32::MAX as u32) as i32),
            w: self.w.saturating_add(pad_x.saturating_mul(2)),
            h: self.h.saturating_add(pad_y.saturating_mul(2)),
        }
    }

    /// IoU (intersection over union) dalam permille 0..=1000.
    pub fn iou_permille(self, other: Rect) -> u32 {
        let inter = self.intersection(other).map_or(0, Rect::area);
        if inter == 0 {
            return 0;
        }
        let union = self.area() + other.area() - inter;
        if union == 0 {
            return 0;
        }
        ((inter as u128 * 1000) / union as u128).min(1000) as u32
    }

    /// Berapa permille persegi yang lebih kecil tertutup irisan.
    /// 1000 berarti yang kecil utuh di dalam yang besar.
    pub fn overlap_of_smaller_permille(self, other: Rect) -> u32 {
        let inter = self.intersection(other).map_or(0, Rect::area);
        let smaller = self.area().min(other.area());
        if smaller == 0 || inter == 0 {
            return 0;
        }
        ((inter as u128 * 1000) / smaller as u128).min(1000) as u32
    }
}

/// Galat terstruktur backend visual. Masukan rusak selalu berakhir
/// di sini, tidak pernah panik.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum VisualError {
    EmptyInput,
    InputTooLarge { bytes: usize, max: usize },
    UnsupportedFormat,
    Truncated,
    InvalidHeader(&'static str),
    InvalidDimensions { width: u32, height: u32 },
    DimensionsTooLarge { width: u32, height: u32 },
    InvalidPixelCount { expected: usize, actual: usize },
    InvalidRect,
    InvalidScale(u32),
    TextTooLong { chars: usize, max: usize },
    UnsupportedCharacter(char),
}

impl fmt::Display for VisualError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            VisualError::EmptyInput => write!(f, "masukan gambar kosong"),
            VisualError::InputTooLarge { bytes, max } => {
                write!(f, "berkas gambar {bytes} byte melebihi batas {max} byte")
            }
            VisualError::UnsupportedFormat => {
                write!(f, "format gambar tidak didukung (PGM/PPM/PBM/BMP saja)")
            }
            VisualError::Truncated => write!(f, "berkas gambar terpotong"),
            VisualError::InvalidHeader(why) => write!(f, "header gambar tidak sah: {why}"),
            VisualError::InvalidDimensions { width, height } => {
                write!(f, "dimensi gambar tidak sah: {width}x{height}")
            }
            VisualError::DimensionsTooLarge { width, height } => {
                write!(f, "dimensi gambar {width}x{height} melebihi batas")
            }
            VisualError::InvalidPixelCount { expected, actual } => {
                write!(f, "jumlah piksel {actual}, seharusnya {expected}")
            }
            VisualError::InvalidRect => write!(f, "persegi di luar gambar atau degenerat"),
            VisualError::InvalidScale(scale) => write!(f, "skala teks {scale} tidak sah"),
            VisualError::TextTooLong { chars, max } => {
                write!(f, "teks {chars} karakter melebihi batas {max}")
            }
            VisualError::UnsupportedCharacter(ch) => {
                write!(f, "karakter {ch:?} tidak ada di font 5x7")
            }
        }
    }
}

impl std::error::Error for VisualError {}

fn check_dimensions(width: u32, height: u32) -> Result<usize, VisualError> {
    if width == 0 || height == 0 {
        return Err(VisualError::InvalidDimensions { width, height });
    }
    if width > MAX_DIMENSION || height > MAX_DIMENSION {
        return Err(VisualError::DimensionsTooLarge { width, height });
    }
    let pixels = (width as usize)
        .checked_mul(height as usize)
        .ok_or(VisualError::DimensionsTooLarge { width, height })?;
    if pixels > MAX_PIXELS {
        return Err(VisualError::DimensionsTooLarge { width, height });
    }
    Ok(pixels)
}

/// Gambar grayscale 8-bit, baris-mayor, asal di kiri-atas.
/// Field privat: invarian `pixels.len() == width*height` dan batas
/// ukuran selalu terjaga untuk setiap nilai yang bisa dibuat.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct GrayImage {
    width: u32,
    height: u32,
    pixels: Vec<u8>,
}

impl GrayImage {
    pub fn new(width: u32, height: u32, pixels: Vec<u8>) -> Result<Self, VisualError> {
        let expected = check_dimensions(width, height)?;
        if pixels.len() != expected {
            return Err(VisualError::InvalidPixelCount {
                expected,
                actual: pixels.len(),
            });
        }
        Ok(Self {
            width,
            height,
            pixels,
        })
    }

    pub fn filled(width: u32, height: u32, value: u8) -> Result<Self, VisualError> {
        let count = check_dimensions(width, height)?;
        Ok(Self {
            width,
            height,
            pixels: vec![value; count],
        })
    }

    pub fn from_fn<F: FnMut(u32, u32) -> u8>(
        width: u32,
        height: u32,
        mut f: F,
    ) -> Result<Self, VisualError> {
        let count = check_dimensions(width, height)?;
        let mut pixels = Vec::with_capacity(count);
        for y in 0..height {
            for x in 0..width {
                pixels.push(f(x, y));
            }
        }
        Ok(Self {
            width,
            height,
            pixels,
        })
    }

    pub fn width(&self) -> u32 {
        self.width
    }

    pub fn height(&self) -> u32 {
        self.height
    }

    pub fn pixels(&self) -> &[u8] {
        &self.pixels
    }

    pub fn rect(&self) -> Rect {
        Rect::full(self.width, self.height)
    }

    pub fn pixel(&self, x: u32, y: u32) -> Option<u8> {
        if x >= self.width || y >= self.height {
            return None;
        }
        self.pixels
            .get(y as usize * self.width as usize + x as usize)
            .copied()
    }

    pub fn pixel_or(&self, x: i32, y: i32, fallback: u8) -> u8 {
        if x < 0 || y < 0 {
            return fallback;
        }
        self.pixel(x as u32, y as u32).unwrap_or(fallback)
    }

    pub fn set_pixel(&mut self, x: u32, y: u32, value: u8) -> bool {
        if x >= self.width || y >= self.height {
            return false;
        }
        let idx = y as usize * self.width as usize + x as usize;
        match self.pixels.get_mut(idx) {
            Some(slot) => {
                *slot = value;
                true
            }
            None => false,
        }
    }

    pub fn mean(&self) -> u8 {
        if self.pixels.is_empty() {
            return 0;
        }
        let sum: u64 = self.pixels.iter().map(|&p| u64::from(p)).sum();
        (sum / self.pixels.len() as u64) as u8
    }

    pub fn min_max(&self) -> (u8, u8) {
        let mut lo = u8::MAX;
        let mut hi = u8::MIN;
        for &p in &self.pixels {
            lo = lo.min(p);
            hi = hi.max(p);
        }
        if self.pixels.is_empty() {
            (0, 0)
        } else {
            (lo, hi)
        }
    }

    pub fn is_uniform(&self) -> bool {
        let (lo, hi) = self.min_max();
        lo == hi
    }

    /// Potong persegi (dijepit ke batas gambar). Persegi yang sama
    /// sekali di luar gambar adalah galat, bukan potongan kosong.
    pub fn crop(&self, rect: Rect) -> Result<GrayImage, VisualError> {
        let clipped = rect
            .intersection(self.rect())
            .ok_or(VisualError::InvalidRect)?;
        let mut pixels = Vec::with_capacity(clipped.area() as usize);
        for row in 0..clipped.h {
            let y = (clipped.y + row as i32) as usize;
            let start = y * self.width as usize + clipped.x as usize;
            let end = start + clipped.w as usize;
            pixels.extend_from_slice(&self.pixels[start..end]);
        }
        GrayImage::new(clipped.w, clipped.h, pixels)
    }

    /// Ubah ukuran nearest-neighbor dengan pemetaan pusat piksel:
    /// memperbesar teks piksel skala bulat tetap tajam dan terbaca
    /// OCR, memperkecil tidak menggeser tepi secara sistematis.
    pub fn resize_nearest(&self, width: u32, height: u32) -> Result<GrayImage, VisualError> {
        check_dimensions(width, height)?;
        let mut pixels = Vec::with_capacity(width as usize * height as usize);
        for y in 0..height {
            let sy = (((u64::from(y) * 2 + 1) * u64::from(self.height)) / (u64::from(height) * 2))
                .min(u64::from(self.height - 1)) as u32;
            for x in 0..width {
                let sx = (((u64::from(x) * 2 + 1) * u64::from(self.width)) / (u64::from(width) * 2))
                    .min(u64::from(self.width - 1)) as u32;
                pixels.push(self.pixel(sx, sy).unwrap_or(0));
            }
        }
        GrayImage::new(width, height, pixels)
    }

    /// Isi persegi (dijepit ke gambar); mengembalikan persegi yang
    /// benar-benar terisi, bila ada.
    pub fn fill_rect(&mut self, rect: Rect, value: u8) -> Option<Rect> {
        let clipped = rect.intersection(self.rect())?;
        for row in 0..clipped.h {
            let y = (clipped.y + row as i32) as usize;
            let start = y * self.width as usize + clipped.x as usize;
            for slot in &mut self.pixels[start..start + clipped.w as usize] {
                *slot = value;
            }
        }
        Some(clipped)
    }

    /// Garis tepi persegi setebal `thickness` piksel ke arah dalam.
    pub fn draw_rect_outline(&mut self, rect: Rect, thickness: u32, value: u8) {
        let t = thickness.max(1);
        if let Some(r) = rect.intersection(self.rect()) {
            let top = Rect { h: t.min(r.h), ..r };
            let bottom = Rect {
                y: (r.bottom() - i64::from(t.min(r.h))) as i32,
                h: t.min(r.h),
                ..r
            };
            let left = Rect { w: t.min(r.w), ..r };
            let right = Rect {
                x: (r.right() - i64::from(t.min(r.w))) as i32,
                w: t.min(r.w),
                ..r
            };
            self.fill_rect(top, value);
            self.fill_rect(bottom, value);
            self.fill_rect(left, value);
            self.fill_rect(right, value);
        }
    }

    /// Garis Bresenham 1 piksel, dijepit ke gambar.
    pub fn draw_line(&mut self, x0: i32, y0: i32, x1: i32, y1: i32, value: u8) {
        // Clip segmen ke gambar (Liang-Barsky) supaya garis dari
        // koordinat ekstrem tetap tergambar bagian dalamnya dan
        // jumlah langkah Bresenham terbatas diagonal gambar.
        let (mut cx0, mut cy0, mut cx1, mut cy1) =
            (f64::from(x0), f64::from(y0), f64::from(x1), f64::from(y1));
        let (dxf, dyf) = (cx1 - cx0, cy1 - cy0);
        let mut t0 = 0.0f64;
        let mut t1 = 1.0f64;
        let edges = [
            (-dxf, cx0),
            (dxf, f64::from(self.width - 1) - cx0),
            (-dyf, cy0),
            (dyf, f64::from(self.height - 1) - cy0),
        ];
        for (p, q) in edges {
            if p == 0.0 {
                if q < 0.0 {
                    return;
                }
            } else {
                let t = q / p;
                if p < 0.0 {
                    t0 = t0.max(t);
                } else {
                    t1 = t1.min(t);
                }
                if t0 > t1 {
                    return;
                }
            }
        }
        let (sx, sy) = (cx0 + dxf * t0, cy0 + dyf * t0);
        let (ex, ey) = (cx0 + dxf * t1, cy0 + dyf * t1);
        cx0 = sx;
        cy0 = sy;
        cx1 = ex;
        cy1 = ey;
        let (x0, y0, x1, y1) = (
            cx0.round() as i32,
            cy0.round() as i32,
            cx1.round() as i32,
            cy1.round() as i32,
        );
        let dx = (i64::from(x1) - i64::from(x0)).abs();
        let dy = -(i64::from(y1) - i64::from(y0)).abs();
        let step_x: i64 = if x0 < x1 { 1 } else { -1 };
        let step_y: i64 = if y0 < y1 { 1 } else { -1 };
        let mut err = dx + dy;
        let (mut x, mut y) = (i64::from(x0), i64::from(y0));
        // Batas langkah: garis degenerat/ekstrem tidak boleh berputar
        // selamanya; garis sah di dalam gambar maksimum diagonalnya.
        let max_steps = i64::from(self.width) + i64::from(self.height) + 2;
        for _ in 0..=max_steps {
            if x >= 0 && y >= 0 && x < i64::from(self.width) && y < i64::from(self.height) {
                self.set_pixel(x as u32, y as u32, value);
            }
            if x == i64::from(x1) && y == i64::from(y1) {
                break;
            }
            let e2 = 2 * err;
            if e2 >= dy {
                err += dy;
                x += step_x;
            }
            if e2 <= dx {
                err += dx;
                y += step_y;
            }
        }
    }

    /// Enkode PGM biner (P5).
    pub fn encode_pgm(&self) -> Vec<u8> {
        let mut out = format!("P5\n{} {}\n255\n", self.width, self.height).into_bytes();
        out.extend_from_slice(&self.pixels);
        out
    }

    /// Enkode PPM biner (P6) dengan kanal R=G=B=nilai gray.
    pub fn encode_ppm(&self) -> Vec<u8> {
        let mut out = format!("P6\n{} {}\n255\n", self.width, self.height).into_bytes();
        out.reserve(self.pixels.len() * 3);
        for &p in &self.pixels {
            out.extend_from_slice(&[p, p, p]);
        }
        out
    }

    /// Enkode BMP 24-bit bottom-up (BITMAPINFOHEADER).
    pub fn encode_bmp24(&self) -> Vec<u8> {
        let row_stride = ((self.width as usize * 3) + 3) & !3;
        let image_bytes = row_stride * self.height as usize;
        let file_bytes = 54 + image_bytes;
        let mut out = Vec::with_capacity(file_bytes);
        out.extend_from_slice(b"BM");
        out.extend_from_slice(&(file_bytes as u32).to_le_bytes());
        out.extend_from_slice(&[0, 0, 0, 0]);
        out.extend_from_slice(&54u32.to_le_bytes());
        out.extend_from_slice(&40u32.to_le_bytes());
        out.extend_from_slice(&(self.width as i32).to_le_bytes());
        out.extend_from_slice(&(self.height as i32).to_le_bytes());
        out.extend_from_slice(&1u16.to_le_bytes());
        out.extend_from_slice(&24u16.to_le_bytes());
        out.extend_from_slice(&0u32.to_le_bytes());
        out.extend_from_slice(&(image_bytes as u32).to_le_bytes());
        out.extend_from_slice(&2835i32.to_le_bytes());
        out.extend_from_slice(&2835i32.to_le_bytes());
        out.extend_from_slice(&0u32.to_le_bytes());
        out.extend_from_slice(&0u32.to_le_bytes());
        for row in (0..self.height).rev() {
            let start = row as usize * self.width as usize;
            let mut written = 0usize;
            for &p in &self.pixels[start..start + self.width as usize] {
                out.extend_from_slice(&[p, p, p]);
                written += 3;
            }
            while written < row_stride {
                out.push(0);
                written += 1;
            }
        }
        out
    }
}

fn luminance(r: u32, g: u32, b: u32) -> u8 {
    // Koefisien integer BT.601: 0,299 / 0,587 / 0,114.
    ((299 * r + 587 * g + 114 * b + 500) / 1000).min(255) as u8
}

/// Dekode gambar dari byte: PGM (P2/P5), PPM (P3/P6), PBM (P1/P4),
/// atau BMP tak terkompresi 8/24/32-bit. Hasil selalu grayscale.
pub fn decode_image(bytes: &[u8]) -> Result<GrayImage, VisualError> {
    if bytes.is_empty() {
        return Err(VisualError::EmptyInput);
    }
    if bytes.len() > MAX_INPUT_BYTES {
        return Err(VisualError::InputTooLarge {
            bytes: bytes.len(),
            max: MAX_INPUT_BYTES,
        });
    }
    match bytes.get(0..2) {
        Some(b"P1") | Some(b"P2") | Some(b"P3") | Some(b"P4") | Some(b"P5") | Some(b"P6") => {
            decode_pnm(bytes)
        }
        Some(b"BM") => decode_bmp(bytes),
        _ => Err(VisualError::UnsupportedFormat),
    }
}

/// Dekode khusus PGM (P2/P5); format lain ditolak.
pub fn decode_pgm(bytes: &[u8]) -> Result<GrayImage, VisualError> {
    match bytes.get(0..2) {
        Some(b"P2") | Some(b"P5") => decode_image(bytes),
        _ => Err(VisualError::UnsupportedFormat),
    }
}

/// Dekode khusus PPM (P3/P6); format lain ditolak.
pub fn decode_ppm(bytes: &[u8]) -> Result<GrayImage, VisualError> {
    match bytes.get(0..2) {
        Some(b"P3") | Some(b"P6") => decode_image(bytes),
        _ => Err(VisualError::UnsupportedFormat),
    }
}

/// Dekode khusus BMP; format lain ditolak.
pub fn decode_bmp(bytes: &[u8]) -> Result<GrayImage, VisualError> {
    if bytes.is_empty() {
        return Err(VisualError::EmptyInput);
    }
    if bytes.len() > MAX_INPUT_BYTES {
        return Err(VisualError::InputTooLarge {
            bytes: bytes.len(),
            max: MAX_INPUT_BYTES,
        });
    }
    if bytes.get(0..2) != Some(b"BM".as_slice()) {
        return Err(VisualError::UnsupportedFormat);
    }
    decode_bmp_inner(bytes)
}

struct Tokenizer<'a> {
    bytes: &'a [u8],
    pos: usize,
}

impl<'a> Tokenizer<'a> {
    fn skip_ws_comments(&mut self) {
        loop {
            while self.pos < self.bytes.len() && self.bytes[self.pos].is_ascii_whitespace() {
                self.pos += 1;
            }
            if self.pos < self.bytes.len() && self.bytes[self.pos] == b'#' {
                while self.pos < self.bytes.len() && self.bytes[self.pos] != b'\n' {
                    self.pos += 1;
                }
            } else {
                break;
            }
        }
    }

    fn token(&mut self) -> Result<&'a [u8], VisualError> {
        self.skip_ws_comments();
        if self.pos >= self.bytes.len() {
            return Err(VisualError::Truncated);
        }
        let start = self.pos;
        while self.pos < self.bytes.len()
            && !self.bytes[self.pos].is_ascii_whitespace()
            && self.bytes[self.pos] != b'#'
        {
            self.pos += 1;
            if self.pos - start > 32 {
                return Err(VisualError::InvalidHeader("token terlalu panjang"));
            }
        }
        Ok(&self.bytes[start..self.pos])
    }

    fn number(&mut self) -> Result<u32, VisualError> {
        let token = self.token()?;
        if token.is_empty() || !token.iter().all(|b| b.is_ascii_digit()) {
            return Err(VisualError::InvalidHeader("angka tidak sah"));
        }
        let mut value: u64 = 0;
        for &b in token {
            value = value * 10 + u64::from(b - b'0');
            if value > u64::from(u32::MAX) {
                return Err(VisualError::InvalidHeader("angka terlalu besar"));
            }
        }
        Ok(value as u32)
    }

    /// Sesudah token terakhir header PNM biner ada tepat satu byte
    /// whitespace pemisah data; CRLF dihitung satu pemisah.
    fn consume_single_separator(&mut self) -> Result<(), VisualError> {
        if self.pos >= self.bytes.len() {
            return Err(VisualError::Truncated);
        }
        if self.bytes[self.pos] == b'\r' && self.bytes.get(self.pos + 1) == Some(&b'\n') {
            self.pos += 2;
        } else if self.bytes[self.pos].is_ascii_whitespace() {
            self.pos += 1;
        } else {
            return Err(VisualError::InvalidHeader("pemisah data biner hilang"));
        }
        Ok(())
    }
}

fn decode_pnm(bytes: &[u8]) -> Result<GrayImage, VisualError> {
    let kind = bytes[1];
    let mut tz = Tokenizer { bytes, pos: 2 };
    let width = tz.number()?;
    let height = tz.number()?;
    let pixel_count = check_dimensions(width, height)?;
    let channels: usize = match kind {
        b'3' | b'6' => 3,
        _ => 1,
    };
    let maxval: u32 = match kind {
        b'1' | b'4' => 1,
        _ => {
            let maxval = tz.number()?;
            if maxval == 0 || maxval > 65_535 {
                return Err(VisualError::InvalidHeader("maxval di luar 1..=65535"));
            }
            maxval
        }
    };
    let scale = |value: u32| -> u8 {
        if maxval == 255 {
            value.min(255) as u8
        } else {
            ((u64::from(value) * 255 + u64::from(maxval) / 2) / u64::from(maxval)).min(255) as u8
        }
    };
    let mut pixels = Vec::with_capacity(pixel_count);
    match kind {
        b'1' | b'2' | b'3' => {
            // PBM ASCII: '1' = hitam, '0' = putih (kebalikan gray).
            for _ in 0..pixel_count {
                if channels == 3 {
                    let r = tz.number()?;
                    let g = tz.number()?;
                    let b = tz.number()?;
                    if r > maxval || g > maxval || b > maxval {
                        return Err(VisualError::InvalidHeader("sampel melebihi maxval"));
                    }
                    pixels.push(luminance(
                        u32::from(scale(r)),
                        u32::from(scale(g)),
                        u32::from(scale(b)),
                    ));
                } else {
                    let value = tz.number()?;
                    if value > maxval {
                        return Err(VisualError::InvalidHeader("sampel melebihi maxval"));
                    }
                    if kind == b'1' {
                        pixels.push(if value == 1 { 0 } else { 255 });
                    } else {
                        pixels.push(scale(value));
                    }
                }
            }
        }
        b'4' => {
            tz.consume_single_separator()?;
            let row_bytes = (width as usize).div_ceil(8);
            let needed = row_bytes
                .checked_mul(height as usize)
                .ok_or(VisualError::Truncated)?;
            let data = bytes
                .get(tz.pos..tz.pos + needed)
                .ok_or(VisualError::Truncated)?;
            for y in 0..height as usize {
                for x in 0..width as usize {
                    let byte = data[y * row_bytes + x / 8];
                    let bit = (byte >> (7 - (x % 8))) & 1;
                    pixels.push(if bit == 1 { 0 } else { 255 });
                }
            }
        }
        b'5' | b'6' => {
            tz.consume_single_separator()?;
            let bytes_per_sample = if maxval > 255 { 2usize } else { 1usize };
            let needed = pixel_count
                .checked_mul(channels)
                .and_then(|n| n.checked_mul(bytes_per_sample))
                .ok_or(VisualError::Truncated)?;
            let data = bytes
                .get(tz.pos..tz.pos + needed)
                .ok_or(VisualError::Truncated)?;
            let sample = |index: usize| -> u32 {
                if bytes_per_sample == 2 {
                    u32::from(data[index * 2]) * 256 + u32::from(data[index * 2 + 1])
                } else {
                    u32::from(data[index])
                }
            };
            for i in 0..pixel_count {
                if channels == 3 {
                    let r = sample(i * 3);
                    let g = sample(i * 3 + 1);
                    let b = sample(i * 3 + 2);
                    if r > maxval || g > maxval || b > maxval {
                        return Err(VisualError::InvalidHeader("sampel melebihi maxval"));
                    }
                    pixels.push(luminance(
                        u32::from(scale(r)),
                        u32::from(scale(g)),
                        u32::from(scale(b)),
                    ));
                } else {
                    let value = sample(i);
                    if value > maxval {
                        return Err(VisualError::InvalidHeader("sampel melebihi maxval"));
                    }
                    pixels.push(scale(value));
                }
            }
        }
        _ => return Err(VisualError::UnsupportedFormat),
    }
    GrayImage::new(width, height, pixels)
}

fn le_u16(bytes: &[u8], at: usize) -> Result<u16, VisualError> {
    let raw = bytes.get(at..at + 2).ok_or(VisualError::Truncated)?;
    Ok(u16::from_le_bytes([raw[0], raw[1]]))
}

fn le_u32(bytes: &[u8], at: usize) -> Result<u32, VisualError> {
    let raw = bytes.get(at..at + 4).ok_or(VisualError::Truncated)?;
    Ok(u32::from_le_bytes([raw[0], raw[1], raw[2], raw[3]]))
}

fn le_i32(bytes: &[u8], at: usize) -> Result<i32, VisualError> {
    Ok(le_u32(bytes, at)? as i32)
}

fn decode_bmp_inner(bytes: &[u8]) -> Result<GrayImage, VisualError> {
    if bytes.len() < 54 {
        return Err(VisualError::Truncated);
    }
    let data_offset = le_u32(bytes, 10)? as usize;
    let dib_size = le_u32(bytes, 14)? as usize;
    if dib_size < 40 {
        return Err(VisualError::InvalidHeader("DIB header BMP terlalu kecil"));
    }
    let width_signed = le_i32(bytes, 18)?;
    let height_signed = le_i32(bytes, 22)?;
    if width_signed <= 0 || height_signed == 0 {
        return Err(VisualError::InvalidHeader("dimensi BMP tidak sah"));
    }
    let width = width_signed as u32;
    let height = height_signed.unsigned_abs();
    let top_down = height_signed < 0;
    let pixel_count = check_dimensions(width, height)?;
    if le_u16(bytes, 26)? != 1 {
        return Err(VisualError::InvalidHeader("planes BMP harus 1"));
    }
    let bpp = le_u16(bytes, 28)?;
    if !matches!(bpp, 8 | 24 | 32) {
        return Err(VisualError::InvalidHeader(
            "BMP hanya 8/24/32-bit yang didukung",
        ));
    }
    if le_u32(bytes, 30)? != 0 {
        return Err(VisualError::InvalidHeader("BMP terkompresi tidak didukung"));
    }
    let colors_used = le_u32(bytes, 46)?;
    let palette_entries: usize = if bpp == 8 {
        if colors_used == 0 {
            256
        } else if colors_used > 256 {
            return Err(VisualError::InvalidHeader("palet BMP terlalu besar"));
        } else {
            colors_used as usize
        }
    } else {
        0
    };
    let palette_start = 14usize
        .checked_add(dib_size)
        .ok_or(VisualError::InvalidHeader("offset palet BMP meluap"))?;
    if palette_entries > 0 {
        let palette_end = palette_start
            .checked_add(palette_entries * 4)
            .ok_or(VisualError::Truncated)?;
        if palette_end > bytes.len() || palette_end > data_offset {
            return Err(VisualError::Truncated);
        }
    }
    let row_stride = ((u64::from(bpp) * u64::from(width)).div_ceil(32) * 4) as usize;
    let needed = row_stride
        .checked_mul(height as usize)
        .ok_or(VisualError::Truncated)?;
    let data_end = data_offset
        .checked_add(needed)
        .ok_or(VisualError::Truncated)?;
    if data_offset < palette_start || data_end > bytes.len() {
        return Err(VisualError::Truncated);
    }
    let mut pixels = vec![0u8; pixel_count];
    for row in 0..height as usize {
        let source_row = if top_down {
            row
        } else {
            height as usize - 1 - row
        };
        let row_start = data_offset + source_row * row_stride;
        for x in 0..width as usize {
            let value = match bpp {
                8 => {
                    let index = bytes[row_start + x] as usize;
                    if index >= palette_entries {
                        return Err(VisualError::InvalidHeader("indeks palet BMP di luar palet"));
                    }
                    let at = palette_start + index * 4;
                    luminance(
                        u32::from(bytes[at + 2]),
                        u32::from(bytes[at + 1]),
                        u32::from(bytes[at]),
                    )
                }
                24 => {
                    let at = row_start + x * 3;
                    luminance(
                        u32::from(bytes[at + 2]),
                        u32::from(bytes[at + 1]),
                        u32::from(bytes[at]),
                    )
                }
                _ => {
                    // 32-bit BGRA; alfa diabaikan (tangkapan layar
                    // umumnya alfa 255 atau 0 yang tak bermakna).
                    let at = row_start + x * 4;
                    luminance(
                        u32::from(bytes[at + 2]),
                        u32::from(bytes[at + 1]),
                        u32::from(bytes[at]),
                    )
                }
            };
            pixels[row * width as usize + x] = value;
        }
    }
    GrayImage::new(width, height, pixels)
}

// ---------------------------------------------------------------------
// Binarisasi, proyeksi, komponen terhubung
// ---------------------------------------------------------------------

/// Polaritas tinta terhadap latar.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Polarity {
    /// Tinta gelap di latar terang (teks UI biasa).
    DarkOnLight,
    /// Tinta terang di latar gelap (tombol gelap, mode malam).
    LightOnDark,
    /// Diputuskan dari piksel tepi gambar: tepi adalah latar.
    Auto,
}

/// Mask biner tinta (`true` = tinta), baris-mayor.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Mask {
    width: u32,
    height: u32,
    bits: Vec<bool>,
}

impl Mask {
    pub fn new(width: u32, height: u32, bits: Vec<bool>) -> Result<Self, VisualError> {
        let expected = check_dimensions(width, height)?;
        if bits.len() != expected {
            return Err(VisualError::InvalidPixelCount {
                expected,
                actual: bits.len(),
            });
        }
        Ok(Self {
            width,
            height,
            bits,
        })
    }

    pub fn empty(width: u32, height: u32) -> Result<Self, VisualError> {
        let count = check_dimensions(width, height)?;
        Ok(Self {
            width,
            height,
            bits: vec![false; count],
        })
    }

    pub fn width(&self) -> u32 {
        self.width
    }

    pub fn height(&self) -> u32 {
        self.height
    }

    pub fn get(&self, x: u32, y: u32) -> bool {
        if x >= self.width || y >= self.height {
            return false;
        }
        self.bits
            .get(y as usize * self.width as usize + x as usize)
            .copied()
            .unwrap_or(false)
    }

    pub fn set(&mut self, x: u32, y: u32, value: bool) {
        if x < self.width && y < self.height {
            let idx = y as usize * self.width as usize + x as usize;
            if let Some(slot) = self.bits.get_mut(idx) {
                *slot = value;
            }
        }
    }

    pub fn ink_count(&self) -> usize {
        self.bits.iter().filter(|&&b| b).count()
    }

    pub fn density_permille(&self) -> u32 {
        if self.bits.is_empty() {
            return 0;
        }
        (self.ink_count() as u64 * 1000 / self.bits.len() as u64) as u32
    }
}

/// Ambang Otsu: memaksimalkan varians antar-kelas histogram.
/// Gambar seragam mengembalikan nilai pikselnya sendiri.
pub fn otsu_threshold(image: &GrayImage) -> u8 {
    let mut histogram = [0u64; 256];
    for &p in image.pixels() {
        histogram[p as usize] += 1;
    }
    let total = image.pixels().len() as f64;
    if total == 0.0 {
        return 0;
    }
    let sum_total: f64 = histogram
        .iter()
        .enumerate()
        .map(|(i, &count)| i as f64 * count as f64)
        .sum();
    let mut sum_background = 0.0f64;
    let mut weight_background = 0.0f64;
    let mut best_variance = -1.0f64;
    let mut best_threshold = image.mean();
    for (level, &count) in histogram.iter().enumerate() {
        weight_background += count as f64;
        if weight_background == 0.0 {
            continue;
        }
        let weight_foreground = total - weight_background;
        if weight_foreground == 0.0 {
            break;
        }
        sum_background += level as f64 * count as f64;
        let mean_background = sum_background / weight_background;
        let mean_foreground = (sum_total - sum_background) / weight_foreground;
        let variance = weight_background
            * weight_foreground
            * (mean_background - mean_foreground)
            * (mean_background - mean_foreground);
        if variance > best_variance {
            best_variance = variance;
            best_threshold = level as u8;
        }
    }
    best_threshold
}

/// Putuskan polaritas nyata dari tepi gambar: piksel tepi adalah
/// latar pada tangkapan layar/krop kontrol yang wajar.
pub fn resolve_polarity(image: &GrayImage, threshold: u8) -> Polarity {
    let (w, h) = (image.width(), image.height());
    if w == 0 || h == 0 {
        return Polarity::DarkOnLight;
    }
    let mut sum: u64 = 0;
    let mut count: u64 = 0;
    for x in 0..w {
        sum += u64::from(image.pixel_or(x as i32, 0, 255));
        sum += u64::from(image.pixel_or(x as i32, h as i32 - 1, 255));
        count += 2;
    }
    for y in 1..h.saturating_sub(1) {
        sum += u64::from(image.pixel_or(0, y as i32, 255));
        sum += u64::from(image.pixel_or(w as i32 - 1, y as i32, 255));
        count += 2;
    }
    let border_mean = (sum / count.max(1)) as u8;
    if border_mean <= threshold {
        Polarity::LightOnDark
    } else {
        Polarity::DarkOnLight
    }
}

/// Binarisasi dengan ambang eksplisit.
pub fn binarize_threshold(image: &GrayImage, threshold: u8, polarity: Polarity) -> Mask {
    let resolved = match polarity {
        Polarity::Auto => resolve_polarity(image, threshold),
        other => other,
    };
    let bits: Vec<bool> = image
        .pixels()
        .iter()
        .map(|&p| match resolved {
            Polarity::DarkOnLight => p <= threshold,
            Polarity::LightOnDark => p > threshold,
            Polarity::Auto => unreachable!("polaritas Auto sudah diputuskan"),
        })
        .collect();
    Mask {
        width: image.width(),
        height: image.height(),
        bits,
    }
}

/// Binarisasi Otsu + polaritas. Gambar seragam menghasilkan mask
/// kosong (tidak ada tinta yang bisa dibedakan dari latar).
pub fn binarize(image: &GrayImage, polarity: Polarity) -> Mask {
    if image.is_uniform() {
        return Mask {
            width: image.width(),
            height: image.height(),
            bits: vec![false; image.pixels().len()],
        };
    }
    binarize_threshold(image, otsu_threshold(image), polarity)
}

/// Proyeksi tinta per baris: `hasil[y]` = jumlah piksel tinta baris y.
pub fn row_projection(mask: &Mask) -> Vec<u32> {
    let mut projection = vec![0u32; mask.height() as usize];
    for y in 0..mask.height() {
        let start = y as usize * mask.width() as usize;
        let mut count = 0u32;
        for &bit in &mask.bits[start..start + mask.width() as usize] {
            count += u32::from(bit);
        }
        projection[y as usize] = count;
    }
    projection
}

/// Proyeksi tinta per kolom: `hasil[x]` = jumlah piksel tinta kolom x.
pub fn col_projection(mask: &Mask) -> Vec<u32> {
    let mut projection = vec![0u32; mask.width() as usize];
    for y in 0..mask.height() {
        let start = y as usize * mask.width() as usize;
        for (x, &bit) in mask.bits[start..start + mask.width() as usize]
            .iter()
            .enumerate()
        {
            projection[x] += u32::from(bit);
        }
    }
    projection
}

/// Pita-pita half-open `(awal, akhir)` pada proyeksi tempat nilai
/// mencapai `min_count`, dengan celah kosong sampai `max_gap`
/// digabungkan (mis. celah antar-baris huruf bertitik). Pita lebih
/// pendek dari `min_len` dibuang.
pub fn projection_bands(
    projection: &[u32],
    min_count: u32,
    max_gap: u32,
    min_len: u32,
) -> Vec<(u32, u32)> {
    let mut bands: Vec<(u32, u32)> = Vec::new();
    let mut start: Option<usize> = None;
    let mut last_filled = 0usize;
    for (index, &count) in projection.iter().enumerate() {
        if count >= min_count.max(1) {
            if start.is_none() {
                start = Some(index);
            }
            last_filled = index;
        } else if let Some(band_start) = start {
            let gap = index - last_filled;
            if gap as u32 > max_gap {
                bands.push((band_start as u32, last_filled as u32 + 1));
                start = None;
            }
        }
    }
    if let Some(band_start) = start {
        bands.push((band_start as u32, last_filled as u32 + 1));
    }
    bands.retain(|(a, b)| b.saturating_sub(*a) >= min_len.max(1));
    bands
}

/// Konektivitas komponen terhubung.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Connectivity {
    Four,
    Eight,
}

/// Satu komponen tinta terhubung beserta statistik bentuknya.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Component {
    pub rect: Rect,
    /// Jumlah piksel tinta komponen.
    pub area: u32,
    /// Pusat massa x * 1000 (koordinat gambar).
    pub centroid_x_milli: i64,
    /// Pusat massa y * 1000 (koordinat gambar).
    pub centroid_y_milli: i64,
    /// area / luas rect, permille. Bingkai tombol kosong rendah,
    /// blok solid mendekati 1000, huruf di tengah.
    pub density_permille: u32,
    pub touches_border: bool,
    /// Satu piksel tinta milik komponen ini (titik awal flood-fill
    /// saat enumerasi). Penghapusan komponen mulai dari sini,
    /// bukan memindai bbox yang bisa memuat tinta komponen lain.
    pub seed_x: u32,
    pub seed_y: u32,
}

impl Component {
    /// Bentuk kasar seperti bingkai kontrol: cukup besar, berongga.
    /// Ini saringan awal saja; glyph besar (mis. `Y` skala 8,
    /// densitas 257) juga lolos saringan ini, jadi keputusan akhir
    /// memakai okupansi tepi rect pada mask (lihat
    /// `looks_like_frame` internal).
    pub fn is_frame_like(&self) -> bool {
        self.rect.w >= 24 && self.rect.h >= 14 && self.density_permille <= 350
    }

    /// Garis pemisah panjang tipis (horizontal atau vertikal).
    pub fn is_rule_like(&self) -> bool {
        (self.rect.w >= 24 && self.rect.h <= 8 && self.rect.w >= self.rect.h * 6)
            || (self.rect.h >= 24 && self.rect.w <= 8 && self.rect.h >= self.rect.w * 6)
    }
}

/// Hasil enumerasi komponen; `truncated` jujur bila batas
/// [`MAX_COMPONENTS`] tercapai (gambar noise ekstrem).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ComponentSet {
    pub components: Vec<Component>,
    pub truncated: bool,
}

/// Enumerasi komponen terhubung secara iteratif (tanpa rekursi,
/// jadi komponen sebesar layar tidak meledakkan stack).
pub fn connected_components(mask: &Mask, connectivity: Connectivity) -> ComponentSet {
    let width = mask.width() as usize;
    let height = mask.height() as usize;
    let mut visited = vec![false; mask.bits.len()];
    let mut components: Vec<Component> = Vec::new();
    let mut truncated = false;
    let neighbors: &[(i64, i64)] = match connectivity {
        Connectivity::Four => &[(1, 0), (-1, 0), (0, 1), (0, -1)],
        Connectivity::Eight => &[
            (1, 0),
            (-1, 0),
            (0, 1),
            (0, -1),
            (1, 1),
            (1, -1),
            (-1, 1),
            (-1, -1),
        ],
    };
    let mut stack: Vec<usize> = Vec::new();
    for start in 0..mask.bits.len() {
        if !mask.bits[start] || visited[start] {
            continue;
        }
        if components.len() >= MAX_COMPONENTS {
            truncated = true;
            break;
        }
        stack.clear();
        stack.push(start);
        visited[start] = true;
        let mut area: u64 = 0;
        let mut sum_x: u64 = 0;
        let mut sum_y: u64 = 0;
        let (mut min_x, mut min_y) = (usize::MAX, usize::MAX);
        let (mut max_x, mut max_y) = (0usize, 0usize);
        while let Some(index) = stack.pop() {
            let x = index % width;
            let y = index / width;
            area += 1;
            sum_x += x as u64;
            sum_y += y as u64;
            min_x = min_x.min(x);
            min_y = min_y.min(y);
            max_x = max_x.max(x);
            max_y = max_y.max(y);
            for &(dx, dy) in neighbors {
                let nx = x as i64 + dx;
                let ny = y as i64 + dy;
                if nx < 0 || ny < 0 || nx >= width as i64 || ny >= height as i64 {
                    continue;
                }
                let neighbor = ny as usize * width + nx as usize;
                if mask.bits[neighbor] && !visited[neighbor] {
                    visited[neighbor] = true;
                    stack.push(neighbor);
                }
            }
        }
        let rect = Rect {
            x: min_x as i32,
            y: min_y as i32,
            w: (max_x - min_x + 1) as u32,
            h: (max_y - min_y + 1) as u32,
        };
        components.push(Component {
            rect,
            area: area.min(u64::from(u32::MAX)) as u32,
            centroid_x_milli: (sum_x as i64 * 1000) / area.max(1) as i64,
            centroid_y_milli: (sum_y as i64 * 1000) / area.max(1) as i64,
            density_permille: (area * 1000 / rect.area().max(1)).min(1000) as u32,
            touches_border: min_x == 0 || min_y == 0 || max_x + 1 == width || max_y + 1 == height,
            seed_x: (start % width) as u32,
            seed_y: (start / width) as u32,
        });
    }
    ComponentSet {
        components,
        truncated,
    }
}

// ---------------------------------------------------------------------
// Font 5x7 + OCR templat
// ---------------------------------------------------------------------

/// Lebar sel glyph font 5x7 (piksel pada skala 1).
pub const GLYPH_WIDTH: u32 = 5;
/// Tinggi sel glyph font 5x7 (piksel pada skala 1).
pub const GLYPH_HEIGHT: u32 = 7;
/// Jarak antar-sel karakter (lebar glyph + 1 kolom kosong).
pub const GLYPH_ADVANCE: u32 = 6;

/// Tabel glyph: 7 baris string 5 karakter, `#` = tinta.
/// Huruf kecil dirender/dibaca sebagai huruf besar (font piksel
/// 5x7 tidak bisa membedakan banyak pasangan kecil/besar secara
/// andal; label UI dibaca kapital, konsisten dan jujur).
const GLYPHS: &[(char, [&str; 7])] = &[
    (
        'A',
        [
            ".###.", "#...#", "#...#", "#####", "#...#", "#...#", "#...#",
        ],
    ),
    (
        'B',
        [
            "####.", "#...#", "#...#", "####.", "#...#", "#...#", "####.",
        ],
    ),
    (
        'C',
        [
            ".###.", "#...#", "#....", "#....", "#....", "#...#", ".###.",
        ],
    ),
    (
        'D',
        [
            "###..", "#..#.", "#...#", "#...#", "#...#", "#..#.", "###..",
        ],
    ),
    (
        'E',
        [
            "#####", "#....", "#....", "####.", "#....", "#....", "#####",
        ],
    ),
    (
        'F',
        [
            "#####", "#....", "#....", "####.", "#....", "#....", "#....",
        ],
    ),
    (
        'G',
        [
            ".###.", "#...#", "#....", "#.###", "#...#", "#...#", ".####",
        ],
    ),
    (
        'H',
        [
            "#...#", "#...#", "#...#", "#####", "#...#", "#...#", "#...#",
        ],
    ),
    (
        'I',
        [
            ".###.", "..#..", "..#..", "..#..", "..#..", "..#..", ".###.",
        ],
    ),
    (
        'J',
        [
            "..###", "...#.", "...#.", "...#.", "...#.", "#..#.", ".##..",
        ],
    ),
    (
        'K',
        [
            "#...#", "#..#.", "#.#..", "##...", "#.#..", "#..#.", "#...#",
        ],
    ),
    (
        'L',
        [
            "#....", "#....", "#....", "#....", "#....", "#....", "#####",
        ],
    ),
    (
        'M',
        [
            "#...#", "##.##", "#.#.#", "#.#.#", "#...#", "#...#", "#...#",
        ],
    ),
    (
        'N',
        [
            "#...#", "##..#", "#.#.#", "#..##", "#...#", "#...#", "#...#",
        ],
    ),
    (
        'O',
        [
            ".###.", "#...#", "#...#", "#...#", "#...#", "#...#", ".###.",
        ],
    ),
    (
        'P',
        [
            "####.", "#...#", "#...#", "####.", "#....", "#....", "#....",
        ],
    ),
    (
        'Q',
        [
            ".###.", "#...#", "#...#", "#...#", "#.#.#", "#..#.", ".##.#",
        ],
    ),
    (
        'R',
        [
            "####.", "#...#", "#...#", "####.", "#.#..", "#..#.", "#...#",
        ],
    ),
    (
        'S',
        [
            ".####", "#....", "#....", ".###.", "....#", "....#", "####.",
        ],
    ),
    (
        'T',
        [
            "#####", "..#..", "..#..", "..#..", "..#..", "..#..", "..#..",
        ],
    ),
    (
        'U',
        [
            "#...#", "#...#", "#...#", "#...#", "#...#", "#...#", ".###.",
        ],
    ),
    (
        'V',
        [
            "#...#", "#...#", "#...#", "#...#", "#...#", ".#.#.", "..#..",
        ],
    ),
    (
        'W',
        [
            "#...#", "#...#", "#...#", "#.#.#", "#.#.#", "#.#.#", ".#.#.",
        ],
    ),
    (
        'X',
        [
            "#...#", ".#.#.", "..#..", "..#..", "..#..", ".#.#.", "#...#",
        ],
    ),
    (
        'Y',
        [
            "#...#", ".#.#.", "..#..", "..#..", "..#..", "..#..", "..#..",
        ],
    ),
    (
        'Z',
        [
            "#####", "....#", "...#.", "..#..", ".#...", "#....", "#####",
        ],
    ),
    (
        '0',
        [
            ".###.", "#...#", "#..##", "#.#.#", "##..#", "#...#", ".###.",
        ],
    ),
    (
        '1',
        [
            "..#..", ".##..", "..#..", "..#..", "..#..", "..#..", ".###.",
        ],
    ),
    (
        '2',
        [
            ".###.", "#...#", "....#", "...#.", "..#..", ".#...", "#####",
        ],
    ),
    (
        '3',
        [
            "####.", "....#", "....#", ".###.", "....#", "....#", "####.",
        ],
    ),
    (
        '4',
        [
            "...#.", "..##.", ".#.#.", "#..#.", "#####", "...#.", "...#.",
        ],
    ),
    (
        '5',
        [
            "#####", "#....", "####.", "....#", "....#", "#...#", ".###.",
        ],
    ),
    (
        '6',
        [
            "..##.", ".#...", "#....", "####.", "#...#", "#...#", ".###.",
        ],
    ),
    (
        '7',
        [
            "#####", "....#", "...#.", "..#..", ".#...", ".#...", ".#...",
        ],
    ),
    (
        '8',
        [
            ".###.", "#...#", "#...#", ".###.", "#...#", "#...#", ".###.",
        ],
    ),
    (
        '9',
        [
            ".###.", "#...#", "#...#", ".####", "....#", "...#.", ".##..",
        ],
    ),
    (
        ' ',
        [
            ".....", ".....", ".....", ".....", ".....", ".....", ".....",
        ],
    ),
    (
        '.',
        [
            ".....", ".....", ".....", ".....", ".....", ".##..", ".##..",
        ],
    ),
    (
        ',',
        [
            ".....", ".....", ".....", ".....", ".##..", ".##..", ".#...",
        ],
    ),
    (
        '-',
        [
            ".....", ".....", ".....", "#####", ".....", ".....", ".....",
        ],
    ),
    (
        '_',
        [
            ".....", ".....", ".....", ".....", ".....", ".....", "#####",
        ],
    ),
    (
        ':',
        [
            ".....", ".##..", ".##..", ".....", ".##..", ".##..", ".....",
        ],
    ),
    (
        ';',
        [
            ".....", ".##..", ".##..", ".....", ".##..", ".##..", ".#...",
        ],
    ),
    (
        '/',
        [
            "....#", "...#.", "...#.", "..#..", ".#...", ".#...", "#....",
        ],
    ),
    (
        '\\',
        [
            "#....", ".#...", ".#...", "..#..", "...#.", "...#.", "....#",
        ],
    ),
    (
        '+',
        [
            ".....", "..#..", "..#..", "#####", "..#..", "..#..", ".....",
        ],
    ),
    (
        '(',
        [
            "...#.", "..#..", ".#...", ".#...", ".#...", "..#..", "...#.",
        ],
    ),
    (
        ')',
        [
            ".#...", "..#..", "...#.", "...#.", "...#.", "..#..", ".#...",
        ],
    ),
    (
        '[',
        [
            ".###.", ".#...", ".#...", ".#...", ".#...", ".#...", ".###.",
        ],
    ),
    (
        ']',
        [
            ".###.", "...#.", "...#.", "...#.", "...#.", "...#.", ".###.",
        ],
    ),
    (
        '!',
        [
            "..#..", "..#..", "..#..", "..#..", "..#..", ".....", "..#..",
        ],
    ),
    (
        '?',
        [
            ".###.", "#...#", "....#", "..##.", "..#..", ".....", "..#..",
        ],
    ),
    (
        '%',
        [
            "##..#", "##.#.", "...#.", "..#..", ".#...", ".#.##", "#..##",
        ],
    ),
    (
        '&',
        [
            ".##..", "#..#.", "#.#..", ".#...", "#.#.#", "#..#.", ".##.#",
        ],
    ),
    (
        '@',
        [
            ".###.", "#...#", "#.###", "#.#.#", "#.##.", "#....", ".###.",
        ],
    ),
    (
        '#',
        [
            ".#.#.", ".#.#.", "#####", ".#.#.", "#####", ".#.#.", ".#.#.",
        ],
    ),
    (
        '*',
        [
            ".....", "#.#.#", ".###.", "#####", ".###.", "#.#.#", ".....",
        ],
    ),
    (
        '=',
        [
            ".....", ".....", "#####", ".....", "#####", ".....", ".....",
        ],
    ),
    (
        '\'',
        [
            "..#..", "..#..", ".#...", ".....", ".....", ".....", ".....",
        ],
    ),
    (
        '<',
        [
            "...#.", "..#..", ".#...", "#....", ".#...", "..#..", "...#.",
        ],
    ),
    (
        '>',
        [
            "#....", ".#...", "..#..", "...#.", "..#..", ".#...", "#....",
        ],
    ),
];

/// Bitmap glyph 5x7: 7 baris, bit `(1 << (4 - kolom))` = tinta.
/// Huruf kecil memakai glyph huruf besarnya.
pub fn glyph_5x7(ch: char) -> Option<[u8; 7]> {
    let wanted = ch.to_ascii_uppercase();
    GLYPHS.iter().find(|(c, _)| *c == wanted).map(|(_, rows)| {
        let mut bitmap = [0u8; 7];
        for (row, text) in rows.iter().enumerate() {
            let mut bits = 0u8;
            for (col, byte) in text.bytes().enumerate() {
                if byte == b'#' {
                    bits |= 1 << (4 - col);
                }
            }
            bitmap[row] = bits;
        }
        bitmap
    })
}

/// Semua karakter yang bisa dirender/dibaca OCR 5x7.
pub fn supported_ocr_chars() -> String {
    GLYPHS.iter().map(|(c, _)| *c).collect()
}

fn validate_text(text: &str, scale: u32) -> Result<usize, VisualError> {
    if scale == 0 || scale > MAX_TEXT_SCALE {
        return Err(VisualError::InvalidScale(scale));
    }
    let chars = text.chars().count();
    if chars > MAX_TEXT_CHARS {
        return Err(VisualError::TextTooLong {
            chars,
            max: MAX_TEXT_CHARS,
        });
    }
    for ch in text.chars() {
        if glyph_5x7(ch).is_none() {
            return Err(VisualError::UnsupportedCharacter(ch));
        }
    }
    Ok(chars)
}

/// Lebar piksel teks 5x7 pada skala tertentu (tanpa padding).
pub fn text_width_px(text: &str, scale: u32) -> Result<u32, VisualError> {
    let chars = validate_text(text, scale)?;
    if chars == 0 {
        return Ok(0);
    }
    let cells = (chars as u64) * u64::from(GLYPH_ADVANCE) - 1;
    Ok((cells * u64::from(scale)).min(u64::from(u32::MAX)) as u32)
}

/// Gambar teks 5x7 ke gambar yang sudah ada pada posisi (x, y),
/// dijepit ke tepi. Mengembalikan persegi teks yang diminta
/// (sebelum penjepitan) supaya pemanggil tahu wilayah labelnya.
pub fn draw_text_5x7(
    image: &mut GrayImage,
    x: i32,
    y: i32,
    text: &str,
    scale: u32,
    ink: u8,
) -> Result<Rect, VisualError> {
    let width = text_width_px(text, scale)?;
    let height = GLYPH_HEIGHT * scale;
    let mut cursor_x = i64::from(x);
    for ch in text.chars() {
        let bitmap = glyph_5x7(ch).unwrap_or([0; 7]);
        for (row, bits) in bitmap.iter().enumerate() {
            for col in 0..5u32 {
                if bits & (1 << (4 - col)) != 0 {
                    let block = Rect {
                        x: (cursor_x + i64::from(col * scale))
                            .clamp(i64::from(i32::MIN), i64::from(i32::MAX))
                            as i32,
                        y: y.saturating_add((row as u32 * scale) as i32),
                        w: scale,
                        h: scale,
                    };
                    image.fill_rect(block, ink);
                }
            }
        }
        cursor_x += i64::from(GLYPH_ADVANCE * scale);
    }
    Ok(Rect {
        x,
        y,
        w: width,
        h: height,
    })
}

/// Render teks 5x7 menjadi gambar baru dengan padding seragam.
pub fn render_text_5x7(
    text: &str,
    scale: u32,
    ink: u8,
    background: u8,
    padding: u32,
) -> Result<GrayImage, VisualError> {
    let text_w = text_width_px(text, scale)?;
    let width = text_w.saturating_add(padding.saturating_mul(2)).max(1);
    let height = (GLYPH_HEIGHT * scale)
        .saturating_add(padding.saturating_mul(2))
        .max(1);
    let mut image = GrayImage::filled(width, height, background)?;
    draw_text_5x7(&mut image, padding as i32, padding as i32, text, scale, ink)?;
    Ok(image)
}

/// Konfigurasi OCR templat.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct OcrConfig {
    pub polarity: Polarity,
    /// Skor karakter minimum agar diterima; di bawahnya `'?'`.
    pub min_char_score_milli: u16,
    /// Celah baris kosong maksimum yang masih satu baris teks.
    /// `None` = adaptif dari skala glyph terestimasi.
    pub line_gap_px: Option<u32>,
}

impl Default for OcrConfig {
    fn default() -> Self {
        Self {
            polarity: Polarity::Auto,
            min_char_score_milli: 550,
            line_gap_px: None,
        }
    }
}

/// Satu karakter hasil OCR beserta wilayah dan skornya.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct OcrChar {
    /// Karakter diterima, atau `'?'` bila skor di bawah ambang.
    pub ch: char,
    /// Kandidat templat terdekat walau ditolak ambang.
    pub best_char: char,
    pub rect: Rect,
    pub score_milli: u16,
    /// Jarak Hamming ke templat terbaik (0..=35).
    pub distance: u8,
}

/// Satu baris teks hasil OCR.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct OcrLine {
    pub text: String,
    pub rect: Rect,
    pub score_milli: u16,
    pub chars: Vec<OcrChar>,
}

/// Hasil OCR satu gambar: teks gabungan baris (`\n` antar-baris),
/// skor rata-rata tertimbang karakter, dan rincian per baris.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct OcrResult {
    pub text: String,
    pub score_milli: u16,
    pub lines: Vec<OcrLine>,
}

impl OcrResult {
    fn empty() -> Self {
        Self {
            text: String::new(),
            score_milli: 0,
            lines: Vec::new(),
        }
    }
}

/// Bersihkan mask untuk OCR: buang bingkai kontrol, garis pemisah,
/// dan blok raksasa supaya proyeksi baris hanya melihat glyph.
/// Tinta glyph tidak disentuh.
/// Keputusan bingkai yang presisi: keempat tepi rect hampir penuh
/// tinta. Bingkai tombol memenuhi ini; glyph besar tidak (tepi
/// atas `Y` hanya 40%, tepi kanan `E` hanya 43%, tepi atas `O`
/// hanya 60%).
fn looks_like_frame(mask: &Mask, component: &Component) -> bool {
    let rect = component.rect;
    if rect.w < 24 || rect.h < 14 {
        return false;
    }
    let edge_permille = |count: u32, length: u32| count * 1000 / length.max(1);
    let top = (rect.x..rect.right() as i32)
        .filter(|&x| mask.get(x as u32, rect.y as u32))
        .count() as u32;
    let bottom = (rect.x..rect.right() as i32)
        .filter(|&x| mask.get(x as u32, (rect.bottom() - 1) as u32))
        .count() as u32;
    let left = (rect.y..rect.bottom() as i32)
        .filter(|&y| mask.get(rect.x as u32, y as u32))
        .count() as u32;
    let right = (rect.y..rect.bottom() as i32)
        .filter(|&y| mask.get((rect.right() - 1) as u32, y as u32))
        .count() as u32;
    edge_permille(top, rect.w) >= 700
        && edge_permille(bottom, rect.w) >= 700
        && edge_permille(left, rect.h) >= 700
        && edge_permille(right, rect.h) >= 700
}

/// Komponen yang harus dibuang sebelum OCR: bingkai kontrol,
/// garis pemisah, blok raksasa latar terbalik.
fn is_bad_for_ocr(mask: &Mask, component: &Component) -> bool {
    let image_area = u64::from(mask.width()) * u64::from(mask.height());
    let huge = u64::from(component.area) * 100 > image_area * 35;
    looks_like_frame(mask, component) || component.is_rule_like() || huge
}

/// Hapus piksel satu komponen secara eksak lewat flood-fill dari
/// seed yang disimpan saat enumerasi: glyph terpisah di interior
/// bingkai tidak ikut terhapus karena tidak terhubung 8-arah
/// dengan bingkainya, dan tinta komponen lain yang kebetulan
/// berada di dalam bbox (mis. di sudut atasnya) tidak pernah
/// dijadikan titik awal. Seed yang sudah terhapus = tidak ada
/// yang dilakukan, bukan memindai bbox mencari tinta lain.
fn erase_component(cleaned: &mut Mask, component: &Component) {
    let seed = (component.seed_x, component.seed_y);
    if seed.0 >= cleaned.width() || seed.1 >= cleaned.height() || !cleaned.get(seed.0, seed.1) {
        return;
    }
    let mut stack = vec![seed];
    cleaned.set(seed.0, seed.1, false);
    while let Some((x, y)) = stack.pop() {
        for dy in -1i64..=1 {
            for dx in -1i64..=1 {
                let nx = i64::from(x) + dx;
                let ny = i64::from(y) + dy;
                if nx < 0
                    || ny < 0
                    || nx >= i64::from(cleaned.width())
                    || ny >= i64::from(cleaned.height())
                {
                    continue;
                }
                if !component.rect.contains_point(nx as i32, ny as i32) {
                    continue;
                }
                if cleaned.get(nx as u32, ny as u32) {
                    cleaned.set(nx as u32, ny as u32, false);
                    stack.push((nx as u32, ny as u32));
                }
            }
        }
    }
}

/// Estimasi skala glyph dari tinggi komponen: persentil-75 tinggi
/// komponen mirip glyph dibagi 7, dijepit 1..=16.
fn estimate_scale_from_components(components: &[Component]) -> u32 {
    let mut heights: Vec<u32> = components
        .iter()
        .filter(|c| c.area >= 2 && c.rect.h >= 3 && c.rect.w <= c.rect.h.saturating_mul(2))
        .map(|c| c.rect.h)
        .collect();
    if heights.is_empty() {
        return 1;
    }
    heights.sort_unstable();
    let p75 = heights[(heights.len() * 3 / 4).min(heights.len() - 1)];
    ((p75 + 3) / GLYPH_HEIGHT).clamp(1, 16)
}

/// Normalisasi segmen kolom menjadi bitmap 5x7 untuk pencocokan
/// templat. Posisi vertikal relatif pita baris dipertahankan
/// (membedakan `.` dari `'`, `-` dari `_`); glyph sempit
/// dipusatkan horizontal (membedakan `I`/`1`/`!` dari glyph lebar).
fn segment_bitmap(
    mask: &Mask,
    seg_x: u32,
    seg_w: u32,
    band_y: u32,
    band_h: u32,
    scale: u32,
) -> [u8; 7] {
    let width_cells = ((seg_w + scale / 2) / scale).clamp(1, GLYPH_WIDTH);
    let x_offset_cells = (GLYPH_WIDTH - width_cells) / 2;
    let mut bitmap = [0u8; 7];
    for row in 0..7u32 {
        // Rentang sumber baris sel ini: proporsional terhadap pita
        // bila pita lebih tinggi dari 7 skala, kalau tidak tepat
        // `scale` piksel per sel dari atas pita.
        let (src_y0, src_y1) = if band_h > GLYPH_HEIGHT * scale {
            (
                band_y + row * band_h / GLYPH_HEIGHT,
                band_y + (row + 1) * band_h / GLYPH_HEIGHT,
            )
        } else {
            (band_y + row * scale, band_y + (row + 1) * scale)
        };
        for col in 0..width_cells {
            let src_x0 = seg_x + col * seg_w / width_cells;
            let src_x1 = seg_x + (col + 1) * seg_w / width_cells;
            let mut ink = 0u32;
            let mut total = 0u32;
            for y in src_y0..src_y1.max(src_y0 + 1) {
                for x in src_x0..src_x1.max(src_x0 + 1) {
                    total += 1;
                    if mask.get(x, y) {
                        ink += 1;
                    }
                }
            }
            // Ambang 35%: sel templat yang terisi sebagian karena
            // penskalaan non-bulat tetap terbaca, noise tipis tidak.
            if total > 0 && ink * 1000 >= total * 350 {
                bitmap[row as usize] |= 1 << (4 - (x_offset_cells + col));
            }
        }
    }
    bitmap
}

fn match_glyph(bitmap: [u8; 7]) -> (char, u8, u16) {
    let mut best_char = '?';
    let mut best_distance = u8::MAX;
    for (ch, _) in GLYPHS {
        if *ch == ' ' {
            continue;
        }
        let template = glyph_5x7(*ch).unwrap_or([0; 7]);
        let distance: u8 = bitmap
            .iter()
            .zip(template.iter())
            .map(|(a, b)| (a ^ b).count_ones() as u8)
            .sum();
        if distance < best_distance {
            best_distance = distance;
            best_char = *ch;
        }
    }
    let score = 1000u32.saturating_sub(u32::from(best_distance) * 1000 / 35) as u16;
    (best_char, best_distance, score)
}

/// OCR satu gambar (boleh banyak baris). Bingkai kontrol dan garis
/// pemisah dibersihkan dulu, jadi krop tombol berbingkai maupun
/// tangkapan layar utuh sama-sama bisa dibaca labelnya.
pub fn recognize_text(image: &GrayImage) -> OcrResult {
    recognize_text_with_config(image, &OcrConfig::default())
}

pub fn recognize_text_with_config(image: &GrayImage, config: &OcrConfig) -> OcrResult {
    if image.is_uniform() {
        return OcrResult::empty();
    }
    let raw_mask = binarize(image, config.polarity);
    let set = connected_components(&raw_mask, Connectivity::Eight);
    let mut mask = raw_mask.clone();
    let mut remaining: Vec<Component> = Vec::new();
    for component in &set.components {
        if is_bad_for_ocr(&raw_mask, component) {
            erase_component(&mut mask, component);
        } else {
            remaining.push(*component);
        }
    }
    if mask.ink_count() == 0 {
        return OcrResult::empty();
    }
    let scale = estimate_scale_from_components(&remaining);
    // Noise piksel tunggal/kecil relatif skala glyph dibuang:
    // pada skala 1 ambangnya 0 (titik `!` selamat), skala 3
    // komponen <= 4 piksel dianggap noise, bukan tanda baca
    // (titik pada skala 3 luasnya 36).
    let noise_max_area = scale * scale / 2;
    if noise_max_area > 0 {
        for component in &remaining {
            if component.area <= noise_max_area {
                erase_component(&mut mask, component);
            }
        }
        if mask.ink_count() == 0 {
            return OcrResult::empty();
        }
    }
    let line_gap = config.line_gap_px.unwrap_or_else(|| (scale * 2).max(2));
    let rows = row_projection(&mask);
    let bands = projection_bands(&rows, 1, line_gap, 1);
    let mut lines: Vec<OcrLine> = Vec::new();
    let mut total_chars = 0usize;
    for (band_y, band_end) in bands.into_iter().take(MAX_OCR_LINES) {
        let band_h = band_end - band_y;
        if band_h == 0 {
            continue;
        }
        // Proyeksi kolom khusus pita ini.
        let mut col_counts = vec![0u32; mask.width() as usize];
        for y in band_y..band_end {
            for x in 0..mask.width() {
                if mask.get(x, y) {
                    col_counts[x as usize] += 1;
                }
            }
        }
        let segments = projection_bands(&col_counts, 1, 0, 1);
        // Pecah segmen yang terlalu lebar (karakter bersentuhan /
        // garis bawah menyatu) menjadi sel-sel selebar glyph.
        let mut cells: Vec<(u32, u32)> = Vec::new();
        for (seg_x, seg_end) in segments {
            let seg_w = seg_end - seg_x;
            let max_cell_w = GLYPH_ADVANCE * scale;
            if seg_w <= max_cell_w {
                cells.push((seg_x, seg_w));
            } else {
                let count = seg_w.div_ceil(GLYPH_ADVANCE * scale);
                for i in 0..count {
                    let cell_x = seg_x + i * GLYPH_ADVANCE * scale;
                    if cell_x >= seg_end {
                        break;
                    }
                    let cell_w = (GLYPH_WIDTH * scale).min(seg_end - cell_x);
                    cells.push((cell_x, cell_w));
                }
            }
        }
        let mut text = String::new();
        let mut chars: Vec<OcrChar> = Vec::new();
        let mut previous_end: Option<u32> = None;
        for (seg_x, seg_w) in cells {
            if total_chars >= MAX_OCR_CHARS {
                break;
            }
            if let Some(prev_end) = previous_end {
                let gap = seg_x.saturating_sub(prev_end);
                // Celah antar-glyph biasa <= 4 skala; spasi membuat
                // celah >= 7 skala. Ambang 4,5 skala di tengahnya.
                if gap * 2 > scale * 9 {
                    let spaces = ((gap + scale * 2) / (GLYPH_ADVANCE * scale)).max(1);
                    for _ in 0..spaces.min(16) {
                        text.push(' ');
                    }
                }
            }
            previous_end = Some(seg_x + seg_w);
            // Kotak tinta segmen untuk rect karakter.
            let (mut ink_top, mut ink_bottom) = (band_end, band_y);
            for y in band_y..band_end {
                let mut any = false;
                for x in seg_x..seg_x + seg_w {
                    if mask.get(x, y) {
                        any = true;
                        break;
                    }
                }
                if any {
                    ink_top = ink_top.min(y);
                    ink_bottom = ink_bottom.max(y + 1);
                }
            }
            if ink_bottom <= ink_top {
                continue;
            }
            let bitmap = segment_bitmap(&mask, seg_x, seg_w, band_y, band_h, scale);
            let (best_char, distance, score) = match_glyph(bitmap);
            let ch = if score >= config.min_char_score_milli {
                best_char
            } else {
                '?'
            };
            text.push(ch);
            chars.push(OcrChar {
                ch,
                best_char,
                rect: Rect {
                    x: seg_x as i32,
                    y: ink_top as i32,
                    w: seg_w,
                    h: ink_bottom - ink_top,
                },
                score_milli: score,
                distance,
            });
            total_chars += 1;
        }
        let trimmed = text.trim().to_string();
        if trimmed.is_empty() || chars.is_empty() {
            continue;
        }
        let line_rect = chars
            .iter()
            .map(|c| c.rect)
            .reduce(|a, b| a.union(b))
            .unwrap_or(Rect::full(image.width(), image.height()));
        let line_score = (chars.iter().map(|c| u32::from(c.score_milli)).sum::<u32>()
            / chars.len() as u32) as u16;
        lines.push(OcrLine {
            text: trimmed,
            rect: line_rect,
            score_milli: line_score,
            chars,
        });
    }
    if lines.is_empty() {
        return OcrResult::empty();
    }
    let char_total: usize = lines.iter().map(|l| l.chars.len()).sum();
    let score = if char_total == 0 {
        0
    } else {
        (lines
            .iter()
            .flat_map(|l| l.chars.iter())
            .map(|c| u32::from(c.score_milli))
            .sum::<u32>()
            / char_total as u32) as u16
    };
    OcrResult {
        text: lines
            .iter()
            .map(|l| l.text.as_str())
            .collect::<Vec<_>>()
            .join("\n"),
        score_milli: score,
        lines,
    }
}

/// Token negasi: jumlahnya di query dan label wajib sama persis.
/// "Simpan" tidak boleh cocok dengan "Jangan simpan", dan query
/// "tidak simpan" tidak boleh cocok dengan label "Simpan" —
/// beda jumlah negasi berarti beda maksud, skor 0.
const NEGATION_TOKENS: &[&str] = &[
    "tidak", "bukan", "jangan", "tanpa", "not", "no", "never", "non",
];

/// Token kata utuh huruf kecil: tanda baca adalah pemisah, jadi
/// "non-aktif" menjadi ["non", "aktif"] dan negasinya terhitung.
fn label_tokens(text: &str) -> Vec<String> {
    text.split(|c: char| !c.is_alphanumeric())
        .filter(|token| !token.is_empty())
        .map(|token| token.to_lowercase())
        .collect()
}

fn negation_count(tokens: &[String]) -> usize {
    tokens
        .iter()
        .filter(|token| NEGATION_TOKENS.contains(&token.as_str()))
        .count()
}

/// Apakah `short` muncul di dalam `long` sebagai potongan kata
/// (bukan token utuh) yang bukan sekadar huruf ganda salah ketik
/// di ujung ("pengaturan"/"pengaturann" tetap toleransi OCR,
/// tetapi "ya" di dalam "bayar", "ok" di dalam "blokir", dan
/// "simpan" di dalam "simpang" adalah kata lain).
fn is_word_fragment(short: &str, long: &str) -> bool {
    if short == long || !long.contains(short) {
        return false;
    }
    // Huruf terakhir terduplikasi sekali: salah ketik/OCR wajar.
    let mut chars = long.chars();
    let duplicated_tail = long.len()
        == short.len() + short.chars().last().map_or(0, char::len_utf8)
        && long.starts_with(short)
        && chars.nth_back(0) == short.chars().last();
    !duplicated_tail
}

/// Ada pasangan token query/label yang satu adalah potongan kata
/// dari yang lain tanpa pernah sama persis: kecocokan semacam itu
/// tidak boleh menaikkan skor melewati ambang grounding.
fn has_fragment_token(query_tokens: &[String], candidate_tokens: &[String]) -> bool {
    query_tokens.iter().any(|q| {
        !candidate_tokens.contains(q)
            && candidate_tokens
                .iter()
                .any(|c| is_word_fragment(q, c) || is_word_fragment(c, q))
    })
}

/// Skor kemiripan teks label 0..=1000: persis 1000, memuat token
/// utuh tinggi, selain itu jarak sunting ternormalisasi. Huruf
/// besar/kecil, tanda baca, dan spasi berlebih diabaikan. Beda
/// jumlah negasi = 0; potongan tengah kata tidak pernah cocok.
pub fn text_match_score_milli(query: &str, candidate: &str) -> u16 {
    let query_tokens = label_tokens(query);
    let candidate_tokens = label_tokens(candidate);
    if query_tokens.is_empty() || candidate_tokens.is_empty() {
        return 0;
    }
    if negation_count(&query_tokens) != negation_count(&candidate_tokens) {
        return 0;
    }
    let query = query_tokens.join(" ");
    let candidate = candidate_tokens.join(" ");
    if query == candidate {
        return 1000;
    }
    let query_in_candidate = query_tokens.iter().all(|t| candidate_tokens.contains(t));
    let candidate_in_query = candidate_tokens.iter().all(|t| query_tokens.contains(t));
    if query_in_candidate || candidate_in_query {
        let shorter = query.chars().count().min(candidate.chars().count());
        let longer = query.chars().count().max(candidate.chars().count());
        return (700 + 300 * shorter / longer.max(1)) as u16;
    }
    let a: Vec<char> = query.chars().collect();
    let b: Vec<char> = candidate.chars().collect();
    if a.len().abs_diff(b.len()) > a.len().max(b.len()) / 2 + 2 {
        return 0;
    }
    let mut previous: Vec<usize> = (0..=b.len()).collect();
    for (i, ca) in a.iter().enumerate() {
        let mut current = vec![i + 1];
        for (j, cb) in b.iter().enumerate() {
            let cost = usize::from(ca != cb);
            current.push(
                (previous[j + 1] + 1)
                    .min(current[j] + 1)
                    .min(previous[j] + cost),
            );
        }
        previous = current;
    }
    let distance = previous[b.len()];
    let longer = a.len().max(b.len());
    let score = 1000usize.saturating_sub(distance * 1000 / longer.max(1));
    // Jarak sunting kecil tidak menyelamatkan potongan kata:
    // "simpan" vs "simpang" berjarak 1 tetapi kata yang berbeda,
    // jadi skornya dijepit di bawah ambang grounding mana pun.
    if has_fragment_token(&query_tokens, &candidate_tokens) {
        score.min(400) as u16
    } else {
        score as u16
    }
}

// ---------------------------------------------------------------------
// Deteksi wilayah teks/kontrol + penggabungan kandidat
// ---------------------------------------------------------------------

/// Jenis kandidat visual.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CandidateKind {
    /// Baris teks (glyph-glyph segaris).
    TextLine,
    /// Kontrol berbingkai/terisi (tombol, kolom, kartu).
    Control,
    /// Blok tinta tunggal (ikon, glyph tunggal, gambar kecil).
    Blob,
}

impl CandidateKind {
    pub fn label(&self) -> &'static str {
        match self {
            CandidateKind::TextLine => "teks",
            CandidateKind::Control => "kontrol",
            CandidateKind::Blob => "blok",
        }
    }

    fn priority(&self) -> u8 {
        match self {
            CandidateKind::Control => 3,
            CandidateKind::TextLine => 2,
            CandidateKind::Blob => 1,
        }
    }
}

/// Asal kandidat: jalur mana yang menemukannya.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CandidateSource {
    Components,
    Projection,
    Ocr,
    Template,
    Merged,
    CropZoom,
}

/// Satu kandidat wilayah visual beserta skor keyakinan 0..=1000.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct VisualCandidate {
    pub rect: Rect,
    pub kind: CandidateKind,
    pub score_milli: u16,
    /// Label terbaca OCR di wilayah ini, bila ada.
    pub text: Option<String>,
    /// Jumlah komponen tinta penyusunnya.
    pub component_count: u32,
    /// Kepadatan tinta wilayah, permille.
    pub density_permille: u32,
    pub source: CandidateSource,
}

impl VisualCandidate {
    pub fn center(&self) -> (i32, i32) {
        self.rect.center()
    }

    pub fn display_line(&self) -> String {
        match &self.text {
            Some(text) => format!(
                "{} '{}' di ({},{}) {}x{} skor {}.{:03}",
                self.kind.label(),
                text,
                self.rect.x,
                self.rect.y,
                self.rect.w,
                self.rect.h,
                self.score_milli / 1000,
                self.score_milli % 1000
            ),
            None => format!(
                "{} di ({},{}) {}x{} skor {}.{:03}",
                self.kind.label(),
                self.rect.x,
                self.rect.y,
                self.rect.w,
                self.rect.h,
                self.score_milli / 1000,
                self.score_milli % 1000
            ),
        }
    }
}

/// Konfigurasi deteksi wilayah.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct DetectConfig {
    pub polarity: Polarity,
    /// Luas tinta minimum komponen agar tidak dianggap noise.
    pub min_component_area: u32,
    /// Kandidat maksimum yang dikembalikan (terbaik dulu).
    pub max_candidates: usize,
    /// Skor minimum kandidat yang dikembalikan.
    pub min_score_milli: u16,
}

impl Default for DetectConfig {
    fn default() -> Self {
        Self {
            polarity: Polarity::Auto,
            min_component_area: 2,
            max_candidates: 128,
            min_score_milli: 300,
        }
    }
}

fn clamp_score(value: i64) -> u16 {
    value.clamp(0, 1000) as u16
}

/// Deteksi wilayah teks dan kontrol dari piksel:
///
/// 1. Binarisasi Otsu + polaritas tepi.
/// 2. Komponen terhubung 8-arah; bingkai berongga besar dan blok
///    terisi besar menjadi kandidat kontrol, garis pemisah dibuang,
///    noise kecil dibuang.
/// 3. Proyeksi baris membentuk pita teks; komponen mirip glyph di
///    dalam pita dikelompokkan segaris, dipisah celah x besar dan
///    batas kontrol pemiliknya (label dua tombol bersebelahan tidak
///    menyatu jadi satu baris).
/// 4. Kandidat digabung ([`merge_candidates`]) dan diurut skor.
pub fn detect_regions(image: &GrayImage, config: &DetectConfig) -> Vec<VisualCandidate> {
    if image.is_uniform() {
        return Vec::new();
    }
    let mask = binarize(image, config.polarity);
    if mask.ink_count() == 0 {
        return Vec::new();
    }
    let set = connected_components(&mask, Connectivity::Eight);
    let image_area = u64::from(image.width()) * u64::from(image.height());
    let mut controls: Vec<&Component> = Vec::new();
    let mut glyphs: Vec<&Component> = Vec::new();
    let mut blobs: Vec<&Component> = Vec::new();
    for component in &set.components {
        if component.area < config.min_component_area.max(1) {
            continue;
        }
        // Komponen sebesar hampir seluruh gambar adalah latar yang
        // terbalik polaritasnya, bukan kontrol.
        if u64::from(component.area) * 100 > image_area * 85 {
            continue;
        }
        if component.is_rule_like() {
            continue;
        }
        // Blok terisi kontrol (tombol gelap) selebar atau lebih
        // lebar dari tingginya; glyph besar lebih tinggi dari
        // lebarnya dan tidak boleh jadi kontrol.
        let filled_block = component.rect.w >= 24
            && component.rect.h >= 14
            && component.rect.w >= component.rect.h
            && component.density_permille > 500;
        if looks_like_frame(&mask, component) || filled_block {
            controls.push(component);
        } else if component.rect.h >= 3
            && component.rect.h <= 160
            && component.rect.w <= component.rect.h.saturating_mul(3).max(24)
        {
            glyphs.push(component);
        } else if component.rect.w >= 6 && component.rect.h >= 6 {
            blobs.push(component);
        }
    }

    let mut candidates: Vec<VisualCandidate> = Vec::new();

    // Kandidat kontrol + hitung glyph yang dimuatnya.
    for control in &controls {
        let contained = glyphs
            .iter()
            .filter(|g| {
                let (cx, cy) = g.rect.center();
                control.rect.contains_point(cx, cy)
            })
            .count() as u32;
        let mut score: i64 = 700;
        if contained > 0 {
            score += 120;
        }
        // Aspek tombol/kolom yang wajar menaikkan skor; bingkai
        // sangat memanjang vertikal lebih mirip panel.
        let aspect_milli = u64::from(control.rect.w) * 1000 / u64::from(control.rect.h.max(1));
        if (800..=12_000).contains(&aspect_milli) {
            score += 60;
        }
        if control.touches_border && contained == 0 {
            score -= 150;
        }
        candidates.push(VisualCandidate {
            rect: control.rect,
            kind: CandidateKind::Control,
            score_milli: clamp_score(score),
            text: None,
            component_count: contained + 1,
            density_permille: control.density_permille,
            source: CandidateSource::Components,
        });
    }

    // Pita baris dari proyeksi mask bersih (tanpa bingkai/garis),
    // lalu kelompokkan glyph per pita.
    let mut clean = mask.clone();
    for component in &set.components {
        if is_bad_for_ocr(&mask, component) {
            erase_component(&mut clean, component);
        }
    }
    let glyph_components: Vec<Component> = glyphs.iter().map(|g| **g).collect();
    let scale = estimate_scale_from_components(&glyph_components);
    let rows = row_projection(&clean);
    let bands = projection_bands(&rows, 1, (scale * 2).max(2), 1);

    // Pemilik kontrol tiap glyph: kontrol terkecil yang memuat
    // pusatnya. Glyph tanpa pemilik berkelompok bebas.
    let owner_of = |glyph: &Component| -> Option<usize> {
        let (cx, cy) = glyph.rect.center();
        controls
            .iter()
            .enumerate()
            .filter(|(_, control)| control.rect.contains_point(cx, cy))
            .min_by_key(|(_, control)| control.rect.area())
            .map(|(index, _)| index)
    };

    struct LineGroup<'a> {
        rect: Rect,
        members: Vec<&'a Component>,
        owner: Option<usize>,
        band: usize,
    }
    let mut groups: Vec<LineGroup> = Vec::new();
    let mut sorted_glyphs = glyphs.clone();
    sorted_glyphs.sort_by_key(|g| (g.rect.y, g.rect.x));
    for glyph in sorted_glyphs {
        let (cx, cy) = glyph.rect.center();
        let band = bands
            .iter()
            .position(|(top, bottom)| cy >= *top as i32 && cy < *bottom as i32)
            .unwrap_or(usize::MAX);
        let owner = owner_of(glyph);
        // Cari kelompok segaris: pita sama, pemilik sama, tumpang
        // tindih vertikal cukup, celah x tidak terlalu besar.
        let mut best: Option<usize> = None;
        for (index, group) in groups.iter().enumerate().rev() {
            // Glyph terurut y: kelompok yang jauh di atas dan beda
            // pita tidak akan cocok lagi; berhenti memindai agar
            // adegan noise ribuan komponen tidak kuadratik.
            if group.band != band && group.rect.bottom() < i64::from(glyph.rect.y) - 128 {
                break;
            }
            if group.band != band || group.owner != owner {
                continue;
            }
            let overlap_top = group.rect.y.max(glyph.rect.y);
            let overlap_bottom = group.rect.bottom().min(glyph.rect.bottom());
            let overlap = (overlap_bottom - i64::from(overlap_top)).max(0) as u32;
            let min_h = group.rect.h.min(glyph.rect.h).max(1);
            if overlap * 100 < min_h * 35 {
                continue;
            }
            let gap = if cx >= group.rect.center().0 {
                i64::from(glyph.rect.x) - group.rect.right()
            } else {
                i64::from(group.rect.x) - glyph.rect.right()
            };
            let max_gap = i64::from((group.rect.h.max(glyph.rect.h) * 3).max(18));
            if gap > max_gap {
                continue;
            }
            best = Some(index);
            break;
        }
        match best {
            Some(index) => {
                groups[index].rect = groups[index].rect.union(glyph.rect);
                groups[index].members.push(glyph);
            }
            None => groups.push(LineGroup {
                rect: glyph.rect,
                members: vec![glyph],
                owner,
                band,
            }),
        }
    }

    for group in groups {
        let count = group.members.len() as u32;
        let ink_area: u64 = group.members.iter().map(|m| u64::from(m.area)).sum();
        let density = (ink_area * 1000 / group.rect.area().max(1)).min(1000) as u32;
        let (kind, mut score): (CandidateKind, i64) = if count >= 2 {
            (CandidateKind::TextLine, 560 + i64::from(count.min(12)) * 22)
        } else if group.rect.w > group.rect.h {
            (CandidateKind::TextLine, 480)
        } else {
            (CandidateKind::Blob, 430)
        };
        // Kepadatan teks wajar 80..=650 permille.
        if (80..=650).contains(&density) {
            score += 70;
        } else {
            score -= 80;
        }
        if group.owner.is_some() {
            score += 50;
        }
        candidates.push(VisualCandidate {
            rect: group.rect,
            kind,
            score_milli: clamp_score(score),
            text: None,
            component_count: count,
            density_permille: density,
            source: CandidateSource::Projection,
        });
    }

    for blob in blobs {
        candidates.push(VisualCandidate {
            rect: blob.rect,
            kind: CandidateKind::Blob,
            score_milli: 420,
            text: None,
            component_count: 1,
            density_permille: blob.density_permille,
            source: CandidateSource::Components,
        });
    }

    let mut merged = merge_candidates(candidates, 500);
    merged.retain(|c| c.score_milli >= config.min_score_milli);
    merged.truncate(config.max_candidates.clamp(1, MAX_CANDIDATES));
    merged
}

/// Deteksi wilayah lalu OCR tiap kandidat: label terbaca menempel
/// pada kandidatnya dan menaikkan skornya. Krop kontrol dibaca
/// interiornya (bingkai tidak ikut), krop teks diberi padding 2 px.
pub fn detect_regions_with_ocr(image: &GrayImage, config: &DetectConfig) -> Vec<VisualCandidate> {
    let mut candidates = detect_regions(image, config);
    for candidate in &mut candidates {
        let crop_rect = match candidate.kind {
            CandidateKind::Control => {
                let inset_x = (candidate.rect.w / 16).clamp(1, 8);
                let inset_y = (candidate.rect.h / 8).clamp(1, 6);
                Rect {
                    x: candidate.rect.x.saturating_add(inset_x as i32),
                    y: candidate.rect.y.saturating_add(inset_y as i32),
                    w: candidate.rect.w.saturating_sub(inset_x * 2).max(1),
                    h: candidate.rect.h.saturating_sub(inset_y * 2).max(1),
                }
            }
            _ => candidate.rect.expanded(2, 2),
        };
        if let Ok(crop) = image.crop(crop_rect) {
            let ocr = recognize_text(&crop);
            if !ocr.text.is_empty() && ocr.score_milli >= 500 {
                candidate.text = Some(ocr.text.replace('\n', " "));
                candidate.score_milli =
                    clamp_score(i64::from(candidate.score_milli) + i64::from(ocr.score_milli) / 12);
            }
        }
    }
    candidates.sort_by(|a, b| {
        b.score_milli
            .cmp(&a.score_milli)
            .then(a.rect.y.cmp(&b.rect.y))
            .then(a.rect.x.cmp(&b.rect.x))
    });
    candidates
}

/// Gabungkan kandidat yang tumpang tindih kuat: IoU mencapai
/// `iou_threshold_permille`, atau yang kecil hampir utuh di dalam
/// yang besar dengan rasio luas wajar (duplikat jalur berbeda atas
/// wilayah yang sama). Kandidat teks di dalam kontrol besar TIDAK
/// ditelan kontrolnya: keduanya tetap hidup sebagai pilihan.
/// Skor gabungan = skor terbaik + bonus kecil dari skor pasangan;
/// teks terpanjang yang menang; jenis berprioritas tertinggi menang.
pub fn merge_candidates(
    mut candidates: Vec<VisualCandidate>,
    iou_threshold_permille: u32,
) -> Vec<VisualCandidate> {
    candidates.sort_by(|a, b| {
        b.score_milli
            .cmp(&a.score_milli)
            .then(a.rect.y.cmp(&b.rect.y))
            .then(a.rect.x.cmp(&b.rect.x))
    });
    candidates.truncate(MAX_CANDIDATES * 4);
    let threshold = iou_threshold_permille.min(1000);
    let mut merged: Vec<VisualCandidate> = Vec::new();
    for mut candidate in candidates {
        let mut absorbed = false;
        for existing in &mut merged {
            let iou = existing.rect.iou_permille(candidate.rect);
            let containment = existing.rect.overlap_of_smaller_permille(candidate.rect);
            let area_ratio_milli = {
                let big = existing.rect.area().max(candidate.rect.area());
                let small = existing.rect.area().min(candidate.rect.area()).max(1);
                big * 1000 / small
            };
            let same_region = iou >= threshold || (containment >= 900 && area_ratio_milli <= 3000);
            if !same_region {
                continue;
            }
            let bonus =
                (1000 - u32::from(existing.score_milli)) * u32::from(candidate.score_milli) / 4000;
            existing.score_milli = clamp_score(i64::from(existing.score_milli) + i64::from(bonus));
            existing.rect = existing.rect.union(candidate.rect);
            if candidate.kind.priority() > existing.kind.priority() {
                existing.kind = candidate.kind;
            }
            existing.component_count = existing.component_count.max(candidate.component_count);
            existing.density_permille =
                (existing.density_permille + candidate.density_permille) / 2;
            existing.text = match (existing.text.take(), candidate.text.take()) {
                (Some(a), Some(b)) => {
                    if a.contains(&b) {
                        Some(a)
                    } else if b.contains(&a) || b.len() > a.len() {
                        Some(b)
                    } else {
                        Some(a)
                    }
                }
                (Some(a), None) => Some(a),
                (None, other) => other,
            };
            existing.source = CandidateSource::Merged;
            absorbed = true;
            break;
        }
        if !absorbed && merged.len() < MAX_CANDIDATES {
            merged.push(candidate);
        }
    }
    merged.sort_by(|a, b| {
        b.score_milli
            .cmp(&a.score_milli)
            .then(a.rect.y.cmp(&b.rect.y))
            .then(a.rect.x.cmp(&b.rect.x))
    });
    merged
}

/// Non-maximum suppression: pertahankan kandidat terbaik, buang
/// yang IoU-nya terhadap yang dipertahankan mencapai ambang.
pub fn non_max_suppression(
    mut candidates: Vec<VisualCandidate>,
    iou_threshold_permille: u32,
) -> Vec<VisualCandidate> {
    candidates.sort_by_key(|c| std::cmp::Reverse(c.score_milli));
    candidates.truncate(MAX_CANDIDATES * 8);
    let mut kept: Vec<VisualCandidate> = Vec::new();
    for candidate in candidates {
        if kept
            .iter()
            .all(|k| k.rect.iou_permille(candidate.rect) < iou_threshold_permille.min(1000))
        {
            kept.push(candidate);
        }
        if kept.len() >= MAX_CANDIDATES {
            break;
        }
    }
    kept
}

/// Margin minimum kandidat terbaik atas pesaing terkuatnya agar
/// grounding dianggap tidak ambigu (selaras ambang router).
pub const GROUND_MARGIN_MILLI: u16 = 120;

/// Grounding teks visual: cari wilayah yang label OCR-nya cocok
/// dengan `query`. Skor akhir = 70% kemiripan teks + 30% skor
/// kandidat. Hanya kecocokan teks >= 500 yang dikembalikan;
/// tidak ada tebakan wilayah tanpa label yang cocok. Bila
/// pesaing terkuat yang tidak tumpang tindih dengan kandidat
/// terbaik berjarak < [`GROUND_MARGIN_MILLI`], hasilnya kosong:
/// dua tombol berlabel sama tidak boleh ditebak salah satu.
/// Kandidat yang menempel pada elemen yang sama (baris teks di
/// dalam kontrolnya) bukan pesaing.
pub fn ground_text(image: &GrayImage, query: &str, config: &DetectConfig) -> Vec<VisualCandidate> {
    let mut results: Vec<VisualCandidate> = Vec::new();
    for mut candidate in detect_regions_with_ocr(image, config) {
        let Some(text) = candidate.text.clone() else {
            continue;
        };
        let text_score = text_match_score_milli(query, &text);
        if text_score < 380 {
            continue;
        }
        candidate.score_milli =
            clamp_score((i64::from(text_score) * 7 + i64::from(candidate.score_milli) * 3) / 10);
        candidate.source = CandidateSource::Ocr;
        results.push(candidate);
    }
    let has_viable = results.iter().any(|c| {
        c.text
            .as_deref()
            .is_some_and(|t| text_match_score_milli(query, t) >= 500)
    });
    if !has_viable {
        // Jalur cadangan: baris OCR gambar utuh (teks tanpa bingkai
        // yang tidak terkelompok sebagai kandidat).
        let ocr = recognize_text(image);
        for line in ocr.lines {
            let text_score = text_match_score_milli(query, &line.text);
            if text_score >= 380 {
                results.push(VisualCandidate {
                    rect: line.rect,
                    kind: CandidateKind::TextLine,
                    score_milli: clamp_score(
                        (i64::from(text_score) * 7 + i64::from(line.score_milli) * 3) / 10,
                    ),
                    text: Some(line.text),
                    component_count: line.chars.len() as u32,
                    density_permille: 0,
                    source: CandidateSource::Ocr,
                });
            }
        }
    }
    let mut merged = merge_candidates(results, 500);
    // Kandidat 380..500 hanya pesaing margin; hasil akhir
    // wajib text_score >= 500 (dicek ulang dari teksnya).
    let best_text_ok = merged.first().is_some_and(|best| {
        best.text
            .as_deref()
            .is_some_and(|t| text_match_score_milli(query, t) >= 500)
    });
    if !best_text_ok {
        return Vec::new();
    }
    if let Some(best) = merged.first() {
        let rival = merged[1..]
            .iter()
            .filter(|c| {
                c.rect.iou_permille(best.rect) < 500
                    && c.rect.overlap_of_smaller_permille(best.rect) < 900
            })
            .map(|c| c.score_milli)
            .max();
        if let Some(rival_score) = rival {
            if best.score_milli.saturating_sub(rival_score) < GROUND_MARGIN_MILLI {
                return Vec::new();
            }
        }
    }
    merged.retain(|c| {
        c.text
            .as_deref()
            .is_some_and(|t| text_match_score_milli(query, t) >= 500)
    });
    merged.truncate(config.max_candidates.clamp(1, MAX_CANDIDATES));
    merged
}

// ---------------------------------------------------------------------
// Integral image + template matching
// ---------------------------------------------------------------------

/// Integral image (summed-area table) beserta tabel kuadratnya:
/// jumlah/mean/varians persegi mana pun dalam O(1). Inilah yang
/// membuat penyaringan template matching murah: mean dan simpangan
/// baku jendela kandidat tidak perlu memindai pikselnya.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct IntegralImage {
    width: u32,
    height: u32,
    sums: Vec<u64>,
    square_sums: Vec<u64>,
}

impl IntegralImage {
    pub fn new(image: &GrayImage) -> Self {
        let stride = image.width() as usize + 1;
        let mut sums = vec![0u64; stride * (image.height() as usize + 1)];
        let mut square_sums = vec![0u64; stride * (image.height() as usize + 1)];
        for y in 0..image.height() as usize {
            let mut row_sum: u64 = 0;
            let mut row_square_sum: u64 = 0;
            for x in 0..image.width() as usize {
                let value = u64::from(image.pixels()[y * image.width() as usize + x]);
                row_sum += value;
                row_square_sum += value * value;
                let at = (y + 1) * stride + (x + 1);
                sums[at] = sums[at - stride] + row_sum;
                square_sums[at] = square_sums[at - stride] + row_square_sum;
            }
        }
        Self {
            width: image.width(),
            height: image.height(),
            sums,
            square_sums,
        }
    }

    pub fn width(&self) -> u32 {
        self.width
    }

    pub fn height(&self) -> u32 {
        self.height
    }

    fn table_sum(&self, table: &[u64], rect: Rect) -> u64 {
        let Some(clipped) = rect.intersection(Rect::full(self.width, self.height)) else {
            return 0;
        };
        let stride = self.width as usize + 1;
        let x0 = clipped.x as usize;
        let y0 = clipped.y as usize;
        let x1 = x0 + clipped.w as usize;
        let y1 = y0 + clipped.h as usize;
        let a = table[y0 * stride + x0];
        let b = table[y0 * stride + x1];
        let c = table[y1 * stride + x0];
        let d = table[y1 * stride + x1];
        d + a - b - c
    }

    /// Jumlah nilai piksel persegi (dijepit ke gambar).
    pub fn rect_sum(&self, rect: Rect) -> u64 {
        self.table_sum(&self.sums, rect)
    }

    /// Jumlah kuadrat nilai piksel persegi (dijepit ke gambar).
    pub fn rect_square_sum(&self, rect: Rect) -> u64 {
        self.table_sum(&self.square_sums, rect)
    }

    /// Mean piksel persegi * 1000.
    pub fn rect_mean_milli(&self, rect: Rect) -> u32 {
        let Some(clipped) = rect.intersection(Rect::full(self.width, self.height)) else {
            return 0;
        };
        let area = clipped.area().max(1);
        (self.rect_sum(clipped) * 1000 / area).min(u64::from(u32::MAX)) as u32
    }

    /// Simpangan baku piksel persegi * 1000 (integer sqrt).
    pub fn rect_stddev_milli(&self, rect: Rect) -> u32 {
        let Some(clipped) = rect.intersection(Rect::full(self.width, self.height)) else {
            return 0;
        };
        let area = clipped.area().max(1) as u128;
        let sum = self.rect_sum(clipped) as u128;
        let square_sum = self.rect_square_sum(clipped) as u128;
        // Var = E[x^2] - E[x]^2, diskalakan 10^6 untuk milli^2.
        let variance_milli2 =
            (square_sum * 1_000_000 / area).saturating_sub(sum * sum * 1_000_000 / (area * area));
        integer_sqrt(variance_milli2).min(u128::from(u32::MAX)) as u32
    }
}

fn integer_sqrt(value: u128) -> u128 {
    if value == 0 {
        return 0;
    }
    let mut root = (value as f64).sqrt() as u128;
    while (root + 1) * (root + 1) <= value {
        root += 1;
    }
    while root * root > value {
        root -= 1;
    }
    root
}

/// Konfigurasi template matching.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct TemplateMatchConfig {
    pub max_results: usize,
    pub min_score_milli: u16,
    /// Sel grid penyaringan per sumbu (1..=8): mean tiap sel
    /// templat dibandingkan dengan mean sel jendela lewat integral
    /// image, O(sel) per posisi, bukan O(piksel templat).
    pub grid_cells: u32,
    /// Kandidat penyaringan teratas yang diverifikasi eksak.
    pub refine_top: usize,
    /// Cocokkan juga terhadap templat terbalik (inversi).
    pub allow_invert: bool,
}

impl Default for TemplateMatchConfig {
    fn default() -> Self {
        Self {
            max_results: 16,
            min_score_milli: 700,
            grid_cells: 4,
            refine_top: 256,
            allow_invert: false,
        }
    }
}

/// Satu hasil template matching.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct TemplateMatch {
    pub rect: Rect,
    /// Skor eksak 0..=1000 dari mean absolute difference piksel.
    pub score_milli: u16,
    /// Skor penyaringan integral-image sebelum verifikasi eksak.
    pub screen_score_milli: u16,
    /// Mean absolute difference per piksel * 1000.
    pub mean_abs_diff_milli: u32,
    /// `true` bila kecocokan terbaik adalah templat terbalik.
    pub inverted: bool,
}

/// Skor eksak templat pada satu posisi: `None` bila templat tidak
/// muat utuh di posisi itu. 1000 = identik piksel demi piksel.
pub fn template_score_at(
    image: &GrayImage,
    template: &GrayImage,
    x: u32,
    y: u32,
    invert: bool,
) -> Option<TemplateMatch> {
    if x.checked_add(template.width())? > image.width()
        || y.checked_add(template.height())? > image.height()
    {
        return None;
    }
    let mut total_diff: u64 = 0;
    for row in 0..template.height() {
        let image_start = (y + row) as usize * image.width() as usize + x as usize;
        let template_start = row as usize * template.width() as usize;
        for col in 0..template.width() as usize {
            let image_value = i32::from(image.pixels()[image_start + col]);
            let template_value = i32::from(template.pixels()[template_start + col]);
            let template_value = if invert {
                255 - template_value
            } else {
                template_value
            };
            total_diff += u64::from((image_value - template_value).unsigned_abs());
        }
    }
    let area = u64::from(template.width()) * u64::from(template.height());
    let mean_abs_diff_milli = (total_diff * 1000 / area.max(1)) as u32;
    let score = 1000u32.saturating_sub(mean_abs_diff_milli / 255) as u16;
    Some(TemplateMatch {
        rect: Rect {
            x: x as i32,
            y: y as i32,
            w: template.width(),
            h: template.height(),
        },
        score_milli: score,
        screen_score_milli: score,
        mean_abs_diff_milli,
        inverted: invert,
    })
}

/// Cari templat di gambar secara efisien:
///
/// 1. **Penyaringan integral-image**: untuk tiap posisi (stride
///    adaptif agar posisi <= [`MAX_TEMPLATE_POSITIONS`]), mean sel
///    grid jendela dibandingkan dengan mean sel templat — O(sel)
///    per posisi lewat summed-area table, bukan O(piksel templat).
/// 2. **Verifikasi eksak**: kandidat penyaringan teratas dinilai
///    piksel demi piksel (mean absolute difference), termasuk
///    penyempurnaan lokal di sekitar posisi stride.
/// 3. Hasil di-NMS dan diurut skor.
pub fn template_match(
    image: &GrayImage,
    template: &GrayImage,
    config: &TemplateMatchConfig,
) -> Vec<TemplateMatch> {
    if template.width() > image.width() || template.height() > image.height() {
        return Vec::new();
    }
    let positions_x = image.width() - template.width() + 1;
    let positions_y = image.height() - template.height() + 1;
    let total_positions = u64::from(positions_x) * u64::from(positions_y);
    let mut stride: u32 = 1;
    while total_positions / u64::from(stride).pow(2) > MAX_TEMPLATE_POSITIONS as u64 {
        stride += 1;
    }

    let integral = IntegralImage::new(image);
    let template_integral = IntegralImage::new(template);
    let grid = config.grid_cells.clamp(1, 8);
    // Sel grid pada templat beserta jumlah piksel harapannya.
    // Penyaringan membandingkan JUMLAH sel jendela (dari integral
    // image, 4 lookup tabel) dengan jumlah harapan: selisih total
    // terbobot luas sel, tanpa divisi/intersection per sel.
    // Skor saring monoton terhadap selisih total ini, jadi
    // peringkat cukup dari selisih totalnya.
    struct Cell {
        x0: usize,
        y0: usize,
        x1: usize,
        y1: usize,
        expected_sum: u64,
        expected_sum_inverted: u64,
    }
    let mut cells: Vec<Cell> = Vec::with_capacity((grid * grid) as usize);
    for row in 0..grid {
        let y0 = row * template.height() / grid;
        let y1 = ((row + 1) * template.height() / grid)
            .max(y0 + 1)
            .min(template.height());
        for col in 0..grid {
            let x0 = col * template.width() / grid;
            let x1 = ((col + 1) * template.width() / grid)
                .max(x0 + 1)
                .min(template.width());
            let expected_sum = template_integral.rect_sum(Rect {
                x: x0 as i32,
                y: y0 as i32,
                w: x1 - x0,
                h: y1 - y0,
            });
            let cell_area = u64::from(x1 - x0) * u64::from(y1 - y0);
            cells.push(Cell {
                x0: x0 as usize,
                y0: y0 as usize,
                x1: x1 as usize,
                y1: y1 as usize,
                expected_sum,
                expected_sum_inverted: 255 * cell_area - expected_sum,
            });
        }
    }
    let template_area = u64::from(template.width()) * u64::from(template.height());
    let stride_table = image.width() as usize + 1;
    let sums = &integral.sums;
    // `limit`: berhenti lebih awal begitu selisih melewati ambang
    // kandidat terburuk yang masih dipertahankan (pruning).
    let screen_diff_at = |x: u32, y: u32, invert: bool, limit: u64| -> u64 {
        let mut total_diff: u64 = 0;
        for cell in &cells {
            let x0 = x as usize + cell.x0;
            let y0 = y as usize + cell.y0;
            let x1 = x as usize + cell.x1;
            let y1 = y as usize + cell.y1;
            let window_sum = sums[y1 * stride_table + x1] + sums[y0 * stride_table + x0]
                - sums[y0 * stride_table + x1]
                - sums[y1 * stride_table + x0];
            let expected = if invert {
                cell.expected_sum_inverted
            } else {
                cell.expected_sum
            };
            total_diff += window_sum.abs_diff(expected);
            if total_diff > limit {
                return total_diff;
            }
        }
        total_diff
    };

    let variants: &[bool] = if config.allow_invert {
        &[false, true]
    } else {
        &[false]
    };
    // (selisih total saring, x, y, invert); kecil = mirip.
    // Heap terbatas refine_top: hanya kandidat saring terbaik
    // yang disimpan, dan ambangnya memangkas perhitungan posisi
    // yang jelas buruk di tengah jalan.
    let refine_top = config.refine_top.clamp(1, 4096);
    let mut heap: std::collections::BinaryHeap<(u64, u32, u32, bool)> =
        std::collections::BinaryHeap::with_capacity(refine_top + 1);
    for &invert in variants {
        let mut y = 0u32;
        while y < positions_y {
            let mut x = 0u32;
            while x < positions_x {
                let limit = if heap.len() >= refine_top {
                    heap.peek().map_or(u64::MAX, |worst| worst.0)
                } else {
                    u64::MAX
                };
                let diff = screen_diff_at(x, y, invert, limit);
                if heap.len() < refine_top || diff < limit {
                    heap.push((diff, x, y, invert));
                    if heap.len() > refine_top {
                        heap.pop();
                    }
                }
                x = x.saturating_add(stride);
            }
            y = y.saturating_add(stride);
        }
    }
    let mut screened: Vec<(u64, u32, u32, bool)> = heap.into_vec();
    screened.sort_by_key(|entry| entry.0);

    let mut results: Vec<TemplateMatch> = Vec::new();
    for (screen_diff, x, y, invert) in screened {
        // Selisih total / luas templat = beda mean sel per piksel.
        let screen_score =
            1000u32.saturating_sub((screen_diff * 1000 / template_area.max(1) / 255) as u32) as u16;
        // Penyempurnaan lokal: posisi eksak terbaik di sekitar
        // titik stride (stride 1 = titik itu sendiri).
        let radius = stride.saturating_sub(1);
        let mut best: Option<TemplateMatch> = None;
        let y_from = y.saturating_sub(radius);
        let y_to = (y + radius).min(positions_y - 1);
        let x_from = x.saturating_sub(radius);
        let x_to = (x + radius).min(positions_x - 1);
        for candidate_y in y_from..=y_to {
            for candidate_x in x_from..=x_to {
                if let Some(mut found) =
                    template_score_at(image, template, candidate_x, candidate_y, invert)
                {
                    found.screen_score_milli = screen_score;
                    if best.is_none_or(|b| found.score_milli > b.score_milli) {
                        best = Some(found);
                    }
                }
            }
        }
        if let Some(found) = best {
            if found.score_milli >= config.min_score_milli {
                results.push(found);
            }
        }
    }
    results.sort_by(|a, b| {
        b.score_milli
            .cmp(&a.score_milli)
            .then(a.rect.y.cmp(&b.rect.y))
            .then(a.rect.x.cmp(&b.rect.x))
    });
    let mut kept: Vec<TemplateMatch> = Vec::new();
    for found in results {
        if kept
            .iter()
            .all(|k: &TemplateMatch| k.rect.iou_permille(found.rect) < 300)
        {
            kept.push(found);
        }
        if kept.len() >= config.max_results.clamp(1, MAX_CANDIDATES) {
            break;
        }
    }
    kept
}

// ---------------------------------------------------------------------
// Crop-zoom rekursif atas piksel nyata
// ---------------------------------------------------------------------

/// Konfigurasi crop-zoom rekursif.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct CropZoomConfig {
    /// Kedalaman rekursi maksimum (dijepit ke
    /// [`MAX_CROP_ZOOM_DEPTH`]).
    pub max_depth: u8,
    /// Ukuran viewport tujuan perbesaran krop.
    pub viewport_width: u32,
    pub viewport_height: u32,
    /// Tinggi kandidat minimum (piksel gambar saat ini) agar
    /// diterima tanpa zoom lebih dalam.
    pub min_readable_height_px: u32,
    /// Anggaran simpul total (dijepit ke [`MAX_CROP_ZOOM_NODES`]).
    pub node_budget: usize,
    pub detect: DetectConfig,
}

impl Default for CropZoomConfig {
    fn default() -> Self {
        Self {
            max_depth: 3,
            viewport_width: 640,
            viewport_height: 480,
            min_readable_height_px: 14,
            node_budget: MAX_CROP_ZOOM_NODES,
            detect: DetectConfig::default(),
        }
    }
}

/// Hasil pencarian crop-zoom: kandidat dalam koordinat gambar
/// asal, kedalaman tempat ia diterima, simpul yang dikunjungi,
/// dan jejak persegi krop (koordinat asal) yang dilalui.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CropZoomOutcome {
    pub candidate: Option<VisualCandidate>,
    pub depth: u8,
    pub nodes_visited: usize,
    pub path: Vec<Rect>,
}

/// Potong persegi lalu perbesar/perkecil nearest-neighbor agar
/// muat viewport dengan aspek terjaga. Inilah operasi piksel
/// nyata di jantung crop-zoom.
pub fn zoom_crop(
    image: &GrayImage,
    rect: Rect,
    viewport_width: u32,
    viewport_height: u32,
) -> Result<GrayImage, VisualError> {
    let clipped = rect
        .intersection(image.rect())
        .ok_or(VisualError::InvalidRect)?;
    let viewport_w = viewport_width.clamp(1, MAX_VIEWPORT_DIMENSION);
    let viewport_h = viewport_height.clamp(1, MAX_VIEWPORT_DIMENSION);
    // Skala muat: min(viewport_w / w, viewport_h / h) sebagai
    // pecahan integer; dimensi hasil minimal 1, maksimal viewport.
    let (out_w, out_h) = if u64::from(viewport_w) * u64::from(clipped.h)
        <= u64::from(viewport_h) * u64::from(clipped.w)
    {
        (
            viewport_w,
            ((u64::from(clipped.h) * u64::from(viewport_w) / u64::from(clipped.w.max(1))) as u32)
                .clamp(1, viewport_h),
        )
    } else {
        (
            ((u64::from(clipped.w) * u64::from(viewport_h) / u64::from(clipped.h.max(1))) as u32)
                .clamp(1, viewport_w),
            viewport_h,
        )
    };
    image.crop(clipped)?.resize_nearest(out_w, out_h)
}

/// Petakan persegi dari gambar hasil zoom balik ke koordinat
/// gambar induk: `crop` adalah wilayah induk yang diperbesar
/// menjadi gambar berukuran `zoomed_width`x`zoomed_height`.
/// Sisi kiri/atas floor, kanan/bawah ceil: kotak tidak menyusut.
pub fn map_rect_from_zoom(rect: Rect, crop: Rect, zoomed_width: u32, zoomed_height: u32) -> Rect {
    let zw = i64::from(zoomed_width.max(1));
    let zh = i64::from(zoomed_height.max(1));
    let left = i64::from(crop.x) + i64::from(rect.x) * i64::from(crop.w) / zw;
    let top = i64::from(crop.y) + i64::from(rect.y) * i64::from(crop.h) / zh;
    let right = i64::from(crop.x) + div_ceil_positive(rect.right() * i64::from(crop.w), zw);
    let bottom = i64::from(crop.y) + div_ceil_positive(rect.bottom() * i64::from(crop.h), zh);
    Rect {
        x: left.clamp(i64::from(i32::MIN), i64::from(i32::MAX)) as i32,
        y: top.clamp(i64::from(i32::MIN), i64::from(i32::MAX)) as i32,
        w: (right - left).clamp(1, i64::from(u32::MAX)) as u32,
        h: (bottom - top).clamp(1, i64::from(u32::MAX)) as u32,
    }
}

/// Pembagian ceil untuk penyebut positif (div_ceil bertanda belum
/// stabil di Rust 1.82 target proyek).
fn div_ceil_positive(numerator: i64, denominator: i64) -> i64 {
    if numerator >= 0 {
        (numerator + denominator - 1) / denominator
    } else {
        numerator / denominator
    }
}

enum CropZoomQuery<'a> {
    Text(&'a str),
    Template(&'a GrayImage),
}

struct CropZoomHit {
    candidate: VisualCandidate,
    depth: u8,
    path: Vec<Rect>,
}

fn crop_zoom_search(
    image: &GrayImage,
    query: &CropZoomQuery,
    config: &CropZoomConfig,
    depth: u8,
    budget: &mut usize,
    nodes_visited: &mut usize,
) -> Option<CropZoomHit> {
    if *budget == 0 {
        return None;
    }
    *budget -= 1;
    *nodes_visited += 1;
    let max_depth = config.max_depth.min(MAX_CROP_ZOOM_DEPTH);

    // Nilai gambar saat ini.
    let best: Option<VisualCandidate> = match query {
        CropZoomQuery::Text(text) => ground_text(image, text, &config.detect).into_iter().next(),
        CropZoomQuery::Template(template) => {
            let match_config = TemplateMatchConfig {
                max_results: 1,
                min_score_milli: 600,
                ..TemplateMatchConfig::default()
            };
            template_match(image, template, &match_config)
                .into_iter()
                .next()
                .map(|found| VisualCandidate {
                    rect: found.rect,
                    kind: CandidateKind::Blob,
                    score_milli: found.score_milli,
                    text: None,
                    component_count: 1,
                    density_permille: 0,
                    source: CandidateSource::Template,
                })
        }
    };

    if let Some(candidate) = &best {
        let readable = candidate.rect.h >= config.min_readable_height_px.max(1);
        if candidate.score_milli >= 850 && (readable || depth >= max_depth) {
            let mut accepted = candidate.clone();
            accepted.source = CandidateSource::CropZoom;
            return Some(CropZoomHit {
                candidate: accepted,
                depth,
                path: Vec::new(),
            });
        }
        if depth < max_depth && candidate.score_milli >= 600 {
            // Target terlihat tapi terlalu kecil/ragu: krop rapat
            // di sekitarnya, perbesar pikselnya, nilai ulang.
            let pad_x = (candidate.rect.w / 2).max(16);
            let pad_y = (candidate.rect.h * 2).max(12);
            if let Some(crop) = candidate
                .rect
                .expanded(pad_x, pad_y)
                .intersection(image.rect())
            {
                if crop.w < image.width() || crop.h < image.height() {
                    if let Ok(zoomed) =
                        zoom_crop(image, crop, config.viewport_width, config.viewport_height)
                    {
                        if let Some(mut hit) = crop_zoom_search(
                            &zoomed,
                            query,
                            config,
                            depth + 1,
                            budget,
                            nodes_visited,
                        ) {
                            hit.candidate.rect = map_rect_from_zoom(
                                hit.candidate.rect,
                                crop,
                                zoomed.width(),
                                zoomed.height(),
                            );
                            hit.path.insert(0, crop);
                            return Some(hit);
                        }
                    }
                }
            }
        }
        if depth >= max_depth {
            // Kedalaman habis: kandidat terbaik yang ada adalah
            // jawaban jujurnya, dengan skor apa adanya.
            if candidate.score_milli >= 600 {
                let mut accepted = candidate.clone();
                accepted.source = CandidateSource::CropZoom;
                return Some(CropZoomHit {
                    candidate: accepted,
                    depth,
                    path: Vec::new(),
                });
            }
            return None;
        }
    } else if depth >= max_depth {
        return None;
    }

    // Belum ketemu: bagi menjadi 4 ubin tumpang tindih 25% per
    // sumbu (target di garis tengah utuh di minimal satu ubin),
    // krop+zoom tiap ubin, rekursi. Ubin yang memuat kandidat
    // parsial dicoba lebih dulu.
    let tile_w = ((u64::from(image.width()) * 5 / 8) as u32).max(1);
    let tile_h = ((u64::from(image.height()) * 5 / 8) as u32).max(1);
    if tile_w >= image.width() && tile_h >= image.height() {
        return best.filter(|c| c.score_milli >= 600).map(|candidate| {
            let mut accepted = candidate;
            accepted.source = CandidateSource::CropZoom;
            CropZoomHit {
                candidate: accepted,
                depth,
                path: Vec::new(),
            }
        });
    }
    let step_x = image.width() - tile_w;
    let step_y = image.height() - tile_h;
    let mut tiles = [
        Rect {
            x: 0,
            y: 0,
            w: tile_w,
            h: tile_h,
        },
        Rect {
            x: step_x as i32,
            y: 0,
            w: tile_w,
            h: tile_h,
        },
        Rect {
            x: 0,
            y: step_y as i32,
            w: tile_w,
            h: tile_h,
        },
        Rect {
            x: step_x as i32,
            y: step_y as i32,
            w: tile_w,
            h: tile_h,
        },
    ];
    if let Some(candidate) = &best {
        tiles.sort_by_key(|tile| {
            std::cmp::Reverse(tile.overlap_of_smaller_permille(candidate.rect))
        });
    }
    let mut best_hit: Option<CropZoomHit> = None;
    for tile in tiles {
        if *budget == 0 {
            break;
        }
        let Ok(zoomed) = zoom_crop(image, tile, config.viewport_width, config.viewport_height)
        else {
            continue;
        };
        if let Some(mut hit) =
            crop_zoom_search(&zoomed, query, config, depth + 1, budget, nodes_visited)
        {
            hit.candidate.rect =
                map_rect_from_zoom(hit.candidate.rect, tile, zoomed.width(), zoomed.height());
            hit.path.insert(0, tile);
            let perfect = hit.candidate.score_milli >= 950;
            if best_hit
                .as_ref()
                .is_none_or(|b| hit.candidate.score_milli > b.candidate.score_milli)
            {
                best_hit = Some(hit);
            }
            if perfect {
                break;
            }
        }
    }
    best_hit
}

fn run_crop_zoom(
    image: &GrayImage,
    query: CropZoomQuery,
    config: &CropZoomConfig,
) -> CropZoomOutcome {
    let mut budget = config.node_budget.clamp(1, MAX_CROP_ZOOM_NODES);
    let mut nodes_visited = 0usize;
    match crop_zoom_search(image, &query, config, 0, &mut budget, &mut nodes_visited) {
        Some(hit) => CropZoomOutcome {
            candidate: Some(hit.candidate),
            depth: hit.depth,
            nodes_visited,
            path: hit.path,
        },
        None => CropZoomOutcome {
            candidate: None,
            depth: 0,
            nodes_visited,
            path: Vec::new(),
        },
    }
}

/// Cari label teks dengan crop-zoom rekursif atas piksel nyata:
/// nilai gambar utuh, krop rapat + perbesar target kecil, atau
/// bagi ubin tumpang tindih dan rekursi — sampai label terbaca
/// pada ukuran yang meyakinkan atau anggaran habis. Koordinat
/// hasil selalu koordinat gambar asal.
pub fn find_text_crop_zoom(
    image: &GrayImage,
    query: &str,
    config: &CropZoomConfig,
) -> CropZoomOutcome {
    run_crop_zoom(image, CropZoomQuery::Text(query), config)
}

/// Cari templat gambar dengan crop-zoom rekursif yang sama.
pub fn find_template_crop_zoom(
    image: &GrayImage,
    template: &GrayImage,
    config: &CropZoomConfig,
) -> CropZoomOutcome {
    run_crop_zoom(image, CropZoomQuery::Template(template), config)
}

// ---------------------------------------------------------------------
// Benchmark deteksi
// ---------------------------------------------------------------------

/// Angka benchmark deteksi+OCR satu gambar.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct BenchmarkReport {
    pub iterations: u32,
    pub width: u32,
    pub height: u32,
    pub candidates_per_iteration: u32,
    pub elapsed_millis: u64,
    pub micros_per_iteration: u64,
    pub pixels_per_second: u64,
}

/// Jalankan deteksi+OCR `iterations` kali dan laporkan angkanya.
/// Iterasi dijepit 1..=1000 agar benchmark sendiri tidak jadi DoS.
pub fn benchmark_detection(
    image: &GrayImage,
    iterations: u32,
    config: &DetectConfig,
) -> BenchmarkReport {
    let iterations = iterations.clamp(1, 1000);
    let started = Instant::now();
    let mut candidates_total: u64 = 0;
    for _ in 0..iterations {
        let found = detect_regions_with_ocr(image, config);
        candidates_total += found.len() as u64;
        std::hint::black_box(&found);
    }
    let elapsed = started.elapsed();
    let elapsed_micros = elapsed.as_micros() as u64;
    let pixels_total = u64::from(image.width()) * u64::from(image.height()) * u64::from(iterations);
    BenchmarkReport {
        iterations,
        width: image.width(),
        height: image.height(),
        candidates_per_iteration: (candidates_total / u64::from(iterations)) as u32,
        elapsed_millis: elapsed.as_millis() as u64,
        micros_per_iteration: elapsed_micros / u64::from(iterations),
        pixels_per_second: (pixels_total * 1_000_000)
            .checked_div(elapsed_micros)
            .unwrap_or(0),
    }
}
