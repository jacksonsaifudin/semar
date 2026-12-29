//! Mata visual tahap A SEMAR: screenshot + PNG manual + fusi
//! kandidat Set-of-Marks + klik visual terverifikasi + OCR
//! Indonesia diperkuat. Nol dependensi eksternal, tanpa BLOCK,
//! tanpa izin: modul ini hanya melihat, menandai, merencanakan
//! titik klik pusat kotak, dan memverifikasi perubahan piksel;
//! eksekusi klik tetap jalur desktop koordinator.
//!
//! Isi:
//! - Encoder PNG manual (zlib DEFLATE *stored*, CRC32/Adler32
//!   tangan) dan decoder PNG manual (inflate stored + fixed
//!   Huffman + dynamic Huffman, unfilter None/Sub/Up/Average/
//!   Paeth, warna gray/RGB/palette/gray+alpha/RGBA, bit depth
//!   1/2/4/8/16, non-interlaced; Adam7 ditolak jujur).
//! - Screenshot Windows FFI BitBlt/GetDIBits (`cfg(windows)`,
//!   `unsafe` terisolasi per panggilan dengan komentar SAFETY),
//!   termasuk origin layar virtual yang bisa negatif.
//! - Fusi kandidat struktural (UIA/AT-SPI dari koordinator) +
//!   kotak OCR + blob ikon connected-components, NMS IoU +
//!   containment yang mempertahankan anak valid, penomoran
//!   Set-of-Marks `[n]` koordinat ternormalisasi 0..=1000, dan
//!   penggambaran tanda bernomor di atas salinan gambar.
//! - Rencana klik pusat kotak (atau pusat label OCR di dalamnya)
//!   + verifikasi diff piksel sebelum/sesudah pada ROI.
//! - OCR templat 5x9 huruf besar + huruf kecil berbeda bentuk +
//!   angka + tanda baca, koreksi leksikon Indonesia terbatas,
//!   dan parser TSV Tesseract + sidecar subprocess opsional
//!   (`tesseract stdin stdout -l ind tsv`) yang boleh tidak ada
//!   tanpa menjatuhkan jalur Rust murni.
//!
//! Semua masukan diperlakukan tak tepercaya: dimensi, piksel,
//! chunk, output inflate, kandidat, dan komponen dibatasi
//! konstanta `MAX_*`; aritmetika ukuran checked/saturating;
//! masukan rusak menghasilkan [`Visual2Error`], bukan panik.
//! Skor memakai skala milli 0..=1000. Persegi half-open.

use std::collections::HashMap;
use std::fmt;

/// Sisi gambar maksimum per sumbu.
pub const MAX_DIMENSION: u32 = 16_384;
/// Piksel maksimum satu gambar (16 MP; layar 4K lolos).
pub const MAX_PIXELS: usize = 16_777_216;
/// Byte berkas PNG maksimum yang diterima decoder.
pub const MAX_PNG_BYTES: usize = 64 * 1024 * 1024;
/// Chunk PNG maksimum.
pub const MAX_PNG_CHUNKS: usize = 4_096;
/// Kandidat maksimum yang difusi satu panggilan.
pub const MAX_CANDIDATES: usize = 2_048;
/// Tanda Set-of-Marks maksimum yang dikembalikan.
pub const MAX_MARKS: usize = 256;
/// Komponen terhubung maksimum yang dienumerasi.
pub const MAX_COMPONENTS: usize = 20_000;
/// Baris TSV Tesseract maksimum yang diparse.
pub const MAX_TSV_ROWS: usize = 20_000;
/// Karakter teks render/OCR maksimum.
pub const MAX_TEXT_CHARS: usize = 8_192;

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Visual2Error {
    EmptyInput,
    InputTooLarge { bytes: usize, max: usize },
    InvalidDimensions { width: u32, height: u32 },
    DimensionsTooLarge { width: u32, height: u32 },
    InvalidPixelCount { expected: usize, actual: usize },
    NotPng,
    Truncated,
    BadChunkCrc { chunk: [u8; 4] },
    InvalidHeader(&'static str),
    Unsupported(&'static str),
    Inflate(&'static str),
    AdlerMismatch,
    InvalidRect,
    CaptureUnavailable(String),
    SidecarUnavailable(String),
}

impl fmt::Display for Visual2Error {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Visual2Error::EmptyInput => write!(f, "masukan kosong"),
            Visual2Error::InputTooLarge { bytes, max } => {
                write!(f, "masukan {bytes} byte melebihi batas {max} byte")
            }
            Visual2Error::InvalidDimensions { width, height } => {
                write!(f, "dimensi tidak sah: {width}x{height}")
            }
            Visual2Error::DimensionsTooLarge { width, height } => {
                write!(f, "dimensi {width}x{height} melebihi batas")
            }
            Visual2Error::InvalidPixelCount { expected, actual } => {
                write!(f, "jumlah byte piksel {actual}, seharusnya {expected}")
            }
            Visual2Error::NotPng => write!(f, "bukan berkas PNG (signature salah)"),
            Visual2Error::Truncated => write!(f, "data terpotong"),
            Visual2Error::BadChunkCrc { chunk } => {
                write!(
                    f,
                    "CRC chunk {} tidak cocok",
                    String::from_utf8_lossy(chunk)
                )
            }
            Visual2Error::InvalidHeader(why) => write!(f, "header tidak sah: {why}"),
            Visual2Error::Unsupported(why) => write!(f, "tidak didukung: {why}"),
            Visual2Error::Inflate(why) => write!(f, "inflate gagal: {why}"),
            Visual2Error::AdlerMismatch => write!(f, "checksum Adler32 zlib tidak cocok"),
            Visual2Error::InvalidRect => write!(f, "persegi degenerat atau di luar gambar"),
            Visual2Error::CaptureUnavailable(why) => {
                write!(f, "screenshot tidak tersedia: {why}")
            }
            Visual2Error::SidecarUnavailable(why) => {
                write!(f, "sidecar OCR tidak tersedia: {why}")
            }
        }
    }
}
impl std::error::Error for Visual2Error {}

fn check_dimensions(width: u32, height: u32) -> Result<usize, Visual2Error> {
    if width == 0 || height == 0 {
        return Err(Visual2Error::InvalidDimensions { width, height });
    }
    if width > MAX_DIMENSION || height > MAX_DIMENSION {
        return Err(Visual2Error::DimensionsTooLarge { width, height });
    }
    let pixels = (width as usize)
        .checked_mul(height as usize)
        .ok_or(Visual2Error::DimensionsTooLarge { width, height })?;
    if pixels > MAX_PIXELS {
        return Err(Visual2Error::DimensionsTooLarge { width, height });
    }
    Ok(pixels)
}

/// Persegi half-open `[x,x+w) x [y,y+h)` koordinat piksel gambar.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct Rect2 {
    pub x: i32,
    pub y: i32,
    pub w: u32,
    pub h: u32,
}

impl Rect2 {
    pub fn new(x: i32, y: i32, w: u32, h: u32) -> Option<Self> {
        if w == 0 || h == 0 {
            None
        } else {
            Some(Self { x, y, w, h })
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
    pub fn intersection(self, other: Rect2) -> Option<Rect2> {
        let x = i64::from(self.x).max(i64::from(other.x));
        let y = i64::from(self.y).max(i64::from(other.y));
        let right = self.right().min(other.right());
        let bottom = self.bottom().min(other.bottom());
        if right <= x || bottom <= y {
            return None;
        }
        Some(Rect2 {
            x: x as i32,
            y: y as i32,
            w: (right - x).min(i64::from(u32::MAX)) as u32,
            h: (bottom - y).min(i64::from(u32::MAX)) as u32,
        })
    }
    pub fn union(self, other: Rect2) -> Rect2 {
        let x = i64::from(self.x).min(i64::from(other.x));
        let y = i64::from(self.y).min(i64::from(other.y));
        let right = self.right().max(other.right());
        let bottom = self.bottom().max(other.bottom());
        Rect2 {
            x: x.clamp(i64::from(i32::MIN), i64::from(i32::MAX)) as i32,
            y: y.clamp(i64::from(i32::MIN), i64::from(i32::MAX)) as i32,
            w: (right - x).clamp(0, i64::from(u32::MAX)) as u32,
            h: (bottom - y).clamp(0, i64::from(u32::MAX)) as u32,
        }
    }
    pub fn expanded(self, pad_x: u32, pad_y: u32) -> Rect2 {
        Rect2 {
            x: self.x.saturating_sub(pad_x.min(i32::MAX as u32) as i32),
            y: self.y.saturating_sub(pad_y.min(i32::MAX as u32) as i32),
            w: self.w.saturating_add(pad_x.saturating_mul(2)),
            h: self.h.saturating_add(pad_y.saturating_mul(2)),
        }
    }
    /// IoU permille 0..=1000.
    pub fn iou_permille(self, other: Rect2) -> u32 {
        let inter = self.intersection(other).map_or(0, Rect2::area);
        if inter == 0 {
            return 0;
        }
        let union = self.area() + other.area() - inter;
        if union == 0 {
            return 0;
        }
        ((inter as u128 * 1000) / union as u128).min(1000) as u32
    }
    /// Irisan sebagai permille persegi yang lebih kecil.
    pub fn containment_permille(self, other: Rect2) -> u32 {
        let inter = self.intersection(other).map_or(0, Rect2::area);
        let smaller = self.area().min(other.area());
        if smaller == 0 || inter == 0 {
            return 0;
        }
        ((inter as u128 * 1000) / smaller as u128).min(1000) as u32
    }
    /// Koordinat ternormalisasi 0..=1000 terhadap ukuran gambar.
    pub fn normalized_1000(self, img_w: u32, img_h: u32) -> (u32, u32, u32, u32) {
        let nx = |v: i64, total: u32| -> u32 {
            if total == 0 {
                return 0;
            }
            ((v.max(0) as u128 * 1000) / u128::from(total)).min(1000) as u32
        };
        (
            nx(i64::from(self.x), img_w),
            nx(i64::from(self.y), img_h),
            nx(self.right(), img_w),
            nx(self.bottom(), img_h),
        )
    }
}

/// Gambar RGBA8 top-down. `origin_x/y` adalah koordinat layar
/// piksel (0,0) gambar — untuk layar virtual Windows bisa
/// negatif; klik layar = origin + titik gambar.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RgbaImage {
    pub width: u32,
    pub height: u32,
    pub pixels: Vec<u8>,
    pub origin_x: i32,
    pub origin_y: i32,
}

impl RgbaImage {
    pub fn new(width: u32, height: u32, pixels: Vec<u8>) -> Result<Self, Visual2Error> {
        let count = check_dimensions(width, height)?;
        let expected = count
            .checked_mul(4)
            .ok_or(Visual2Error::DimensionsTooLarge { width, height })?;
        if pixels.len() != expected {
            return Err(Visual2Error::InvalidPixelCount {
                expected,
                actual: pixels.len(),
            });
        }
        Ok(Self {
            width,
            height,
            pixels,
            origin_x: 0,
            origin_y: 0,
        })
    }
    pub fn filled(width: u32, height: u32, rgba: [u8; 4]) -> Result<Self, Visual2Error> {
        let count = check_dimensions(width, height)?;
        let mut pixels = Vec::with_capacity(count * 4);
        for _ in 0..count {
            pixels.extend_from_slice(&rgba);
        }
        Ok(Self {
            width,
            height,
            pixels,
            origin_x: 0,
            origin_y: 0,
        })
    }
    pub fn pixel(&self, x: u32, y: u32) -> Option<[u8; 4]> {
        if x >= self.width || y >= self.height {
            return None;
        }
        let i = ((y as usize * self.width as usize) + x as usize) * 4;
        self.pixels.get(i..i + 4).map(|s| [s[0], s[1], s[2], s[3]])
    }
    pub fn set_pixel(&mut self, x: i32, y: i32, rgba: [u8; 4]) {
        if x < 0 || y < 0 || x >= self.width as i32 || y >= self.height as i32 {
            return;
        }
        let i = ((y as usize * self.width as usize) + x as usize) * 4;
        if let Some(slot) = self.pixels.get_mut(i..i + 4) {
            slot.copy_from_slice(&rgba);
        }
    }
    pub fn fill_rect(&mut self, rect: Rect2, rgba: [u8; 4]) {
        let bounds = Rect2 {
            x: 0,
            y: 0,
            w: self.width,
            h: self.height,
        };
        if let Some(r) = rect.intersection(bounds) {
            for y in r.y..r.y + r.h as i32 {
                for x in r.x..r.x + r.w as i32 {
                    self.set_pixel(x, y, rgba);
                }
            }
        }
    }
    pub fn draw_rect_border(&mut self, rect: Rect2, thickness: u32, rgba: [u8; 4]) {
        let t = thickness.max(1) as i32;
        for k in 0..t {
            self.fill_rect(
                Rect2 {
                    x: rect.x,
                    y: rect.y + k,
                    w: rect.w,
                    h: 1,
                },
                rgba,
            );
            self.fill_rect(
                Rect2 {
                    x: rect.x,
                    y: rect.y + rect.h as i32 - 1 - k,
                    w: rect.w,
                    h: 1,
                },
                rgba,
            );
            self.fill_rect(
                Rect2 {
                    x: rect.x + k,
                    y: rect.y,
                    w: 1,
                    h: rect.h,
                },
                rgba,
            );
            self.fill_rect(
                Rect2 {
                    x: rect.x + rect.w as i32 - 1 - k,
                    y: rect.y,
                    w: 1,
                    h: rect.h,
                },
                rgba,
            );
        }
    }
    /// Potong wilayah; origin layar ikut bergeser.
    pub fn crop(&self, rect: Rect2) -> Result<RgbaImage, Visual2Error> {
        let bounds = Rect2 {
            x: 0,
            y: 0,
            w: self.width,
            h: self.height,
        };
        let r = rect.intersection(bounds).ok_or(Visual2Error::InvalidRect)?;
        let mut pixels = Vec::with_capacity(r.w as usize * r.h as usize * 4);
        for y in r.y..r.y + r.h as i32 {
            let start = ((y as usize * self.width as usize) + r.x as usize) * 4;
            let end = start + r.w as usize * 4;
            pixels.extend_from_slice(&self.pixels[start..end]);
        }
        Ok(RgbaImage {
            width: r.w,
            height: r.h,
            pixels,
            origin_x: self.origin_x.saturating_add(r.x),
            origin_y: self.origin_y.saturating_add(r.y),
        })
    }
    pub fn to_gray(&self) -> Vec<u8> {
        self.pixels
            .chunks_exact(4)
            .map(|p| {
                ((u32::from(p[0]) * 299 + u32::from(p[1]) * 587 + u32::from(p[2]) * 114) / 1000)
                    as u8
            })
            .collect()
    }
}

// ---------------------------------------------------------------------
// CRC32 (IEEE) + Adler32
// ---------------------------------------------------------------------

const fn make_crc_table() -> [u32; 256] {
    let mut table = [0u32; 256];
    let mut i = 0usize;
    while i < 256 {
        let mut c = i as u32;
        let mut k = 0;
        while k < 8 {
            c = if c & 1 != 0 {
                0xEDB8_8320 ^ (c >> 1)
            } else {
                c >> 1
            };
            k += 1;
        }
        table[i] = c;
        i += 1;
    }
    table
}
const CRC_TABLE: [u32; 256] = make_crc_table();

pub fn crc32(data: &[u8]) -> u32 {
    let mut crc = 0xFFFF_FFFFu32;
    for &b in data {
        crc = CRC_TABLE[((crc ^ u32::from(b)) & 0xFF) as usize] ^ (crc >> 8);
    }
    crc ^ 0xFFFF_FFFF
}

pub fn adler32(data: &[u8]) -> u32 {
    const MOD: u32 = 65_521;
    let mut a = 1u32;
    let mut b = 0u32;
    for chunk in data.chunks(5_552) {
        for &byte in chunk {
            a += u32::from(byte);
            b += a;
        }
        a %= MOD;
        b %= MOD;
    }
    (b << 16) | a
}

// ---------------------------------------------------------------------
// zlib + DEFLATE: encoder stored, decoder stored/fixed/dynamic
// ---------------------------------------------------------------------

/// Bungkus data sebagai stream zlib dengan blok DEFLATE stored
/// (tanpa kompresi; sah untuk semua decoder PNG/zlib).
pub fn zlib_store(data: &[u8]) -> Vec<u8> {
    let mut out = Vec::with_capacity(data.len() + data.len() / 65_535 * 5 + 11);
    out.extend_from_slice(&[0x78, 0x01]);
    if data.is_empty() {
        out.extend_from_slice(&[1, 0, 0, 0xFF, 0xFF]);
    } else {
        let mut chunks = data.chunks(65_535).peekable();
        while let Some(chunk) = chunks.next() {
            let last = chunks.peek().is_none();
            out.push(if last { 1 } else { 0 });
            let len = chunk.len() as u16;
            out.extend_from_slice(&len.to_le_bytes());
            out.extend_from_slice(&(!len).to_le_bytes());
            out.extend_from_slice(chunk);
        }
    }
    out.extend_from_slice(&adler32(data).to_be_bytes());
    out
}

struct BitReader<'a> {
    data: &'a [u8],
    pos: usize,
    bit: u32,
}
impl<'a> BitReader<'a> {
    fn new(data: &'a [u8]) -> Self {
        Self {
            data,
            pos: 0,
            bit: 0,
        }
    }
    fn bits(&mut self, count: u32) -> Result<u32, Visual2Error> {
        let mut value = 0u32;
        for i in 0..count {
            let byte = *self
                .data
                .get(self.pos)
                .ok_or(Visual2Error::Inflate("bitstream terpotong"))?;
            value |= u32::from((byte >> self.bit) & 1) << i;
            self.bit += 1;
            if self.bit == 8 {
                self.bit = 0;
                self.pos += 1;
            }
        }
        Ok(value)
    }
    fn align_byte(&mut self) {
        if self.bit != 0 {
            self.bit = 0;
            self.pos += 1;
        }
    }
}

/// Tabel Huffman kanonik: dekode bit demi bit (maks 15 bit),
/// cukup cepat untuk screenshot dan sederhana untuk diaudit.
struct Huffman {
    counts: [u16; 16],
    symbols: Vec<u16>,
}
impl Huffman {
    fn new(lengths: &[u8]) -> Result<Self, Visual2Error> {
        let mut counts = [0u16; 16];
        for &len in lengths {
            if len > 15 {
                return Err(Visual2Error::Inflate("panjang kode Huffman > 15"));
            }
            counts[len as usize] += 1;
        }
        if counts[0] as usize == lengths.len() {
            return Err(Visual2Error::Inflate("tabel Huffman kosong"));
        }
        // Cek oversubscribed / incomplete (RFC 1951). Satu kode
        // tunggal adalah pengecualian sah (mis. satu distance).
        let mut left: i32 = 1;
        for &count in &counts[1..16] {
            left <<= 1;
            left -= i32::from(count);
            if left < 0 {
                return Err(Visual2Error::Inflate("tabel Huffman oversubscribed"));
            }
        }
        let total: usize = counts[1..].iter().map(|&c| c as usize).sum();
        if left > 0 && total != 1 {
            return Err(Visual2Error::Inflate("tabel Huffman incomplete"));
        }
        let mut offsets = [0u16; 16];
        for len in 1..15 {
            offsets[len + 1] = offsets[len] + counts[len];
        }
        let mut symbols = vec![0u16; total];
        for (symbol, &len) in lengths.iter().enumerate() {
            if len != 0 {
                symbols[offsets[len as usize] as usize] = symbol as u16;
                offsets[len as usize] += 1;
            }
        }
        Ok(Self { counts, symbols })
    }
    fn decode(&self, reader: &mut BitReader<'_>) -> Result<u16, Visual2Error> {
        let mut code: i32 = 0;
        let mut first: i32 = 0;
        let mut index: i32 = 0;
        for len in 1..16 {
            code |= reader.bits(1)? as i32;
            let count = i32::from(self.counts[len]);
            if code - first < count {
                let at = (index + (code - first)) as usize;
                return self
                    .symbols
                    .get(at)
                    .copied()
                    .ok_or(Visual2Error::Inflate("simbol Huffman di luar tabel"));
            }
            index += count;
            first = (first + count) << 1;
            code <<= 1;
        }
        Err(Visual2Error::Inflate("kode Huffman tidak dikenal"))
    }
}

const LENGTH_BASE: [u16; 29] = [
    3, 4, 5, 6, 7, 8, 9, 10, 11, 13, 15, 17, 19, 23, 27, 31, 35, 43, 51, 59, 67, 83, 99, 115, 131,
    163, 195, 227, 258,
];
const LENGTH_EXTRA: [u32; 29] = [
    0, 0, 0, 0, 0, 0, 0, 0, 1, 1, 1, 1, 2, 2, 2, 2, 3, 3, 3, 3, 4, 4, 4, 4, 5, 5, 5, 5, 0,
];
const DIST_BASE: [u16; 30] = [
    1, 2, 3, 4, 5, 7, 9, 13, 17, 25, 33, 49, 65, 97, 129, 193, 257, 385, 513, 769, 1025, 1537,
    2049, 3073, 4097, 6145, 8193, 12_289, 16_385, 24_577,
];
const DIST_EXTRA: [u32; 30] = [
    0, 0, 0, 0, 1, 1, 2, 2, 3, 3, 4, 4, 5, 5, 6, 6, 7, 7, 8, 8, 9, 9, 10, 10, 11, 11, 12, 12, 13,
    13,
];

fn inflate_block(
    reader: &mut BitReader<'_>,
    lit: &Huffman,
    dist: &Huffman,
    out: &mut Vec<u8>,
    max_output: usize,
) -> Result<(), Visual2Error> {
    loop {
        let symbol = lit.decode(reader)?;
        match symbol {
            0..=255 => {
                if out.len() >= max_output {
                    return Err(Visual2Error::Inflate("output melebihi batas"));
                }
                out.push(symbol as u8);
            }
            256 => return Ok(()),
            257..=285 => {
                let idx = (symbol - 257) as usize;
                let length =
                    usize::from(LENGTH_BASE[idx]) + reader.bits(LENGTH_EXTRA[idx])? as usize;
                let dist_symbol = dist.decode(reader)?;
                if dist_symbol > 29 {
                    return Err(Visual2Error::Inflate("simbol distance tidak sah"));
                }
                let distance = usize::from(DIST_BASE[dist_symbol as usize])
                    + reader.bits(DIST_EXTRA[dist_symbol as usize])? as usize;
                if distance == 0 || distance > out.len() {
                    return Err(Visual2Error::Inflate("distance melebihi output tersedia"));
                }
                if out.len().saturating_add(length) > max_output {
                    return Err(Visual2Error::Inflate("output melebihi batas"));
                }
                let start = out.len() - distance;
                for i in 0..length {
                    let byte = out[start + i];
                    out.push(byte);
                }
            }
            _ => return Err(Visual2Error::Inflate("simbol literal/length tidak sah")),
        }
    }
}

/// Inflate DEFLATE mentah (stored, fixed, dynamic) dengan batas
/// output keras anti zip-bomb.
pub fn inflate(data: &[u8], max_output: usize) -> Result<Vec<u8>, Visual2Error> {
    let mut reader = BitReader::new(data);
    let mut out: Vec<u8> = Vec::new();
    loop {
        let bfinal = reader.bits(1)?;
        let btype = reader.bits(2)?;
        match btype {
            0 => {
                reader.align_byte();
                let header = data
                    .get(reader.pos..reader.pos + 4)
                    .ok_or(Visual2Error::Inflate("blok stored terpotong"))?;
                let len = usize::from(u16::from_le_bytes([header[0], header[1]]));
                let nlen = u16::from_le_bytes([header[2], header[3]]);
                if (len as u16) != !nlen {
                    return Err(Visual2Error::Inflate("LEN/NLEN blok stored tidak cocok"));
                }
                reader.pos += 4;
                let chunk = data
                    .get(reader.pos..reader.pos + len)
                    .ok_or(Visual2Error::Inflate("isi blok stored terpotong"))?;
                if out.len().saturating_add(len) > max_output {
                    return Err(Visual2Error::Inflate("output melebihi batas"));
                }
                out.extend_from_slice(chunk);
                reader.pos += len;
            }
            1 => {
                let mut lit_lengths = [0u8; 288];
                lit_lengths[0..144].fill(8);
                lit_lengths[144..256].fill(9);
                lit_lengths[256..280].fill(7);
                lit_lengths[280..288].fill(8);
                let lit = Huffman::new(&lit_lengths)?;
                // RFC 1951: 32 kode distance 5-bit (30 terpakai +
                // 2 tidak sah yang ditolak di inflate_block).
                let dist = Huffman::new(&[5u8; 32])?;
                inflate_block(&mut reader, &lit, &dist, &mut out, max_output)?;
            }
            2 => {
                let hlit = reader.bits(5)? as usize + 257;
                let hdist = reader.bits(5)? as usize + 1;
                let hclen = reader.bits(4)? as usize + 4;
                if hlit > 288 || hdist > 32 {
                    return Err(Visual2Error::Inflate("HLIT/HDIST di luar batas"));
                }
                const ORDER: [usize; 19] = [
                    16, 17, 18, 0, 8, 7, 9, 6, 10, 5, 11, 4, 12, 3, 13, 2, 14, 1, 15,
                ];
                let mut code_lengths = [0u8; 19];
                for &at in ORDER.iter().take(hclen) {
                    code_lengths[at] = reader.bits(3)? as u8;
                }
                let code_huff = Huffman::new(&code_lengths)?;
                let total = hlit + hdist;
                let mut lengths = vec![0u8; total];
                let mut i = 0usize;
                while i < total {
                    let symbol = code_huff.decode(&mut reader)?;
                    match symbol {
                        0..=15 => {
                            lengths[i] = symbol as u8;
                            i += 1;
                        }
                        16 => {
                            if i == 0 {
                                return Err(Visual2Error::Inflate("repeat 16 tanpa pendahulu"));
                            }
                            let prev = lengths[i - 1];
                            let repeat = 3 + reader.bits(2)? as usize;
                            if i + repeat > total {
                                return Err(Visual2Error::Inflate("repeat 16 meluber"));
                            }
                            for _ in 0..repeat {
                                lengths[i] = prev;
                                i += 1;
                            }
                        }
                        17 => {
                            let repeat = 3 + reader.bits(3)? as usize;
                            if i + repeat > total {
                                return Err(Visual2Error::Inflate("repeat 17 meluber"));
                            }
                            i += repeat;
                        }
                        18 => {
                            let repeat = 11 + reader.bits(7)? as usize;
                            if i + repeat > total {
                                return Err(Visual2Error::Inflate("repeat 18 meluber"));
                            }
                            i += repeat;
                        }
                        _ => return Err(Visual2Error::Inflate("simbol code-length tidak sah")),
                    }
                }
                if lengths.get(256).copied().unwrap_or(0) == 0 {
                    return Err(Visual2Error::Inflate("kode end-of-block hilang"));
                }
                let lit = Huffman::new(&lengths[..hlit])?;
                // Distance boleh satu kode nol-panjang pada blok
                // tanpa back-reference; Huffman::new menolak tabel
                // kosong, jadi beri satu kode dummy bila semua nol.
                let dist_lengths = &lengths[hlit..];
                let dist = if dist_lengths.iter().all(|&l| l == 0) {
                    Huffman::new(&[1u8])?
                } else {
                    Huffman::new(dist_lengths)?
                };
                inflate_block(&mut reader, &lit, &dist, &mut out, max_output)?;
            }
            _ => return Err(Visual2Error::Inflate("BTYPE 3 dicadangkan")),
        }
        if bfinal == 1 {
            break;
        }
    }
    Ok(out)
}

/// Dekode stream zlib (header CMF/FLG + DEFLATE + Adler32).
pub fn zlib_decompress(data: &[u8], max_output: usize) -> Result<Vec<u8>, Visual2Error> {
    if data.len() < 6 {
        return Err(Visual2Error::Truncated);
    }
    let cmf = data[0];
    let flg = data[1];
    if cmf & 0x0F != 8 || (u32::from(cmf) * 256 + u32::from(flg)) % 31 != 0 {
        return Err(Visual2Error::Inflate("header zlib tidak sah"));
    }
    if flg & 0x20 != 0 {
        return Err(Visual2Error::Unsupported("zlib preset dictionary"));
    }
    let body = &data[2..data.len() - 4];
    let expected_adler = u32::from_be_bytes([
        data[data.len() - 4],
        data[data.len() - 3],
        data[data.len() - 2],
        data[data.len() - 1],
    ]);
    let out = inflate(body, max_output)?;
    if adler32(&out) != expected_adler {
        return Err(Visual2Error::AdlerMismatch);
    }
    Ok(out)
}

// ---------------------------------------------------------------------
// PNG manual
// ---------------------------------------------------------------------

const PNG_SIGNATURE: [u8; 8] = [137, 80, 78, 71, 13, 10, 26, 10];

fn write_chunk(out: &mut Vec<u8>, kind: &[u8; 4], data: &[u8]) {
    out.extend_from_slice(&(data.len() as u32).to_be_bytes());
    out.extend_from_slice(kind);
    out.extend_from_slice(data);
    let mut crc_data = Vec::with_capacity(4 + data.len());
    crc_data.extend_from_slice(kind);
    crc_data.extend_from_slice(data);
    out.extend_from_slice(&crc32(&crc_data).to_be_bytes());
}

/// Encode RGBA8 menjadi PNG (filter None, DEFLATE stored).
/// Ukuran lebih besar dari PNG terkompresi, tetapi sah di semua
/// pembaca dan deterministik; cukup untuk screenshot ke bridge.
pub fn encode_png(image: &RgbaImage) -> Result<Vec<u8>, Visual2Error> {
    check_dimensions(image.width, image.height)?;
    if image.pixels.len() != image.width as usize * image.height as usize * 4 {
        return Err(Visual2Error::InvalidPixelCount {
            expected: image.width as usize * image.height as usize * 4,
            actual: image.pixels.len(),
        });
    }
    let row = image.width as usize * 4;
    let mut raw = Vec::with_capacity((row + 1) * image.height as usize);
    for y in 0..image.height as usize {
        raw.push(0u8);
        raw.extend_from_slice(&image.pixels[y * row..(y + 1) * row]);
    }
    let compressed = zlib_store(&raw);
    let mut out = Vec::with_capacity(compressed.len() + 64);
    out.extend_from_slice(&PNG_SIGNATURE);
    let mut ihdr = Vec::with_capacity(13);
    ihdr.extend_from_slice(&image.width.to_be_bytes());
    ihdr.extend_from_slice(&image.height.to_be_bytes());
    ihdr.extend_from_slice(&[8, 6, 0, 0, 0]);
    write_chunk(&mut out, b"IHDR", &ihdr);
    for part in compressed.chunks(65_536) {
        write_chunk(&mut out, b"IDAT", part);
    }
    write_chunk(&mut out, b"IEND", &[]);
    Ok(out)
}

struct BitWriter {
    out: Vec<u8>,
    acc: u32,
    bits: u32,
}

impl BitWriter {
    fn new() -> Self {
        Self {
            out: Vec::new(),
            acc: 0,
            bits: 0,
        }
    }
    /// Tulis `count` bit LSB-first (header blok + extra bits).
    fn write_bits(&mut self, value: u32, count: u32) {
        self.acc |= value << self.bits;
        self.bits += count;
        while self.bits >= 8 {
            self.out.push((self.acc & 0xff) as u8);
            self.acc >>= 8;
            self.bits -= 8;
        }
    }
    /// Tulis kode Huffman (bit paling signifikan duluan).
    fn write_huffman(&mut self, code: u32, count: u32) {
        let mut reversed = 0u32;
        for i in 0..count {
            reversed |= ((code >> (count - 1 - i)) & 1) << i;
        }
        self.write_bits(reversed, count);
    }
    fn finish(mut self) -> Vec<u8> {
        if self.bits > 0 {
            self.out.push((self.acc & 0xff) as u8);
        }
        self.out
    }
}

fn fixed_literal_code(symbol: u16) -> (u32, u32) {
    match symbol {
        0..=143 => (0x30 + u32::from(symbol), 8),
        144..=255 => (0x190 + u32::from(symbol - 144), 9),
        256..=279 => (u32::from(symbol - 256), 7),
        _ => (0xc0 + u32::from(symbol - 280), 8),
    }
}

/// DEFLATE satu blok fixed-Huffman dengan LZ77 rakus (rantai
/// hash 3-byte, jendela 32 KiB). Deterministik, tanpa tabel
/// dinamis: cukup untuk screenshot UI yang banyak berulangnya,
/// dan decoder PNG mana pun membacanya.
pub fn deflate_fixed(data: &[u8]) -> Vec<u8> {
    let mut writer = BitWriter::new();
    writer.write_bits(1, 1); // BFINAL
    writer.write_bits(1, 2); // BTYPE=fixed
    const HASH_BITS: u32 = 15;
    const HASH_SIZE: usize = 1 << HASH_BITS;
    let hash3 = |i: usize| -> usize {
        let v = (u32::from(data[i]) << 16) | (u32::from(data[i + 1]) << 8) | u32::from(data[i + 2]);
        ((v.wrapping_mul(0x9e37_79b1)) >> (32 - HASH_BITS)) as usize & (HASH_SIZE - 1)
    };
    let mut head = vec![usize::MAX; HASH_SIZE];
    let mut prev = vec![usize::MAX; data.len()];
    let mut i = 0usize;
    while i < data.len() {
        let mut best_len = 0usize;
        let mut best_dist = 0usize;
        if i + 3 <= data.len() {
            let mut candidate = head[hash3(i)];
            let mut chain = 0;
            while candidate != usize::MAX && chain < 32 && i - candidate <= 32_768 {
                let max_len = (data.len() - i).min(258);
                let mut len = 0;
                while len < max_len && data[candidate + len] == data[i + len] {
                    len += 1;
                }
                if len >= 3 && len > best_len {
                    best_len = len;
                    best_dist = i - candidate;
                    if len >= 258 {
                        break;
                    }
                }
                candidate = prev[candidate];
                chain += 1;
            }
        }
        if best_len >= 3 {
            // Simbol panjang + extra bits (RFC 1951 3.2.5).
            let (symbol, extra_bits, extra_value) = if best_len == 258 {
                (285u16, 0u32, 0u32)
            } else {
                let mut idx = 0usize;
                for (j, base) in LENGTH_BASE.iter().enumerate() {
                    if best_len >= usize::from(*base) {
                        idx = j;
                    }
                }
                (
                    257 + idx as u16,
                    LENGTH_EXTRA[idx],
                    (best_len - usize::from(LENGTH_BASE[idx])) as u32,
                )
            };
            let (code, count) = fixed_literal_code(symbol);
            writer.write_huffman(code, count);
            if extra_bits > 0 {
                writer.write_bits(extra_value, extra_bits);
            }
            let mut dist_idx = 0usize;
            for (j, base) in DIST_BASE.iter().enumerate() {
                if best_dist >= usize::from(*base) {
                    dist_idx = j;
                }
            }
            writer.write_huffman(dist_idx as u32, 5);
            if DIST_EXTRA[dist_idx] > 0 {
                writer.write_bits(
                    (best_dist - usize::from(DIST_BASE[dist_idx])) as u32,
                    DIST_EXTRA[dist_idx],
                );
            }
            // Indeks posisi yang dilewati match supaya rantai
            // berikutnya tetap menemukan pola di dalamnya.
            let end = i + best_len;
            while i < end {
                if i + 3 <= data.len() {
                    let h = hash3(i);
                    prev[i] = head[h];
                    head[h] = i;
                }
                i += 1;
            }
        } else {
            let (code, count) = fixed_literal_code(u16::from(data[i]));
            writer.write_huffman(code, count);
            if i + 3 <= data.len() {
                let h = hash3(i);
                prev[i] = head[h];
                head[h] = i;
            }
            i += 1;
        }
    }
    let (code, count) = fixed_literal_code(256);
    writer.write_huffman(code, count);
    writer.finish()
}

/// Bungkus DEFLATE fixed sebagai stream zlib.
pub fn zlib_deflate_fixed(data: &[u8]) -> Vec<u8> {
    let mut out = vec![0x78, 0x9c];
    out.extend_from_slice(&deflate_fixed(data));
    out.extend_from_slice(&adler32(data).to_be_bytes());
    out
}

/// Encode RGBA8 menjadi PNG terkompresi nyata: filter per
/// baris dipilih dari skor residu terkecil (None/Sub/Up/Avg/
/// Paeth), lalu DEFLATE fixed-Huffman LZ77. Untuk lampiran
/// vision ke guru; `encode_png` stored tetap untuk jalur lama.
pub fn encode_png_terkompresi(image: &RgbaImage) -> Result<Vec<u8>, Visual2Error> {
    check_dimensions(image.width, image.height)?;
    if image.pixels.len() != image.width as usize * image.height as usize * 4 {
        return Err(Visual2Error::InvalidPixelCount {
            expected: image.width as usize * image.height as usize * 4,
            actual: image.pixels.len(),
        });
    }
    let row = image.width as usize * 4;
    let mut raw = Vec::with_capacity((row + 1) * image.height as usize);
    for y in 0..image.height as usize {
        let cur = &image.pixels[y * row..(y + 1) * row];
        let up: &[u8] = if y == 0 {
            &[]
        } else {
            &image.pixels[(y - 1) * row..y * row]
        };
        let mut best: Option<(u64, u8, Vec<u8>)> = None;
        for filter in 0u8..=4 {
            let mut filtered = Vec::with_capacity(row);
            let mut score = 0u64;
            for x in 0..row {
                let left = if x >= 4 { cur[x - 4] } else { 0 };
                let above = if up.is_empty() { 0 } else { up[x] };
                let upper_left = if up.is_empty() || x < 4 { 0 } else { up[x - 4] };
                let predictor = match filter {
                    0 => 0,
                    1 => left,
                    2 => above,
                    3 => ((u16::from(left) + u16::from(above)) / 2) as u8,
                    _ => paeth(i32::from(left), i32::from(above), i32::from(upper_left)),
                };
                let value = cur[x].wrapping_sub(predictor);
                score += u64::from((value as i8).unsigned_abs());
                filtered.push(value);
            }
            if best.as_ref().is_none_or(|(s, _, _)| score < *s) {
                best = Some((score, filter, filtered));
            }
        }
        let (_, filter, filtered) = best.expect("filter selalu ada");
        raw.push(filter);
        raw.extend_from_slice(&filtered);
    }
    let compressed = zlib_deflate_fixed(&raw);
    let mut out = Vec::with_capacity(compressed.len() + 64);
    out.extend_from_slice(&PNG_SIGNATURE);
    let mut ihdr = Vec::with_capacity(13);
    ihdr.extend_from_slice(&image.width.to_be_bytes());
    ihdr.extend_from_slice(&image.height.to_be_bytes());
    ihdr.extend_from_slice(&[8, 6, 0, 0, 0]);
    write_chunk(&mut out, b"IHDR", &ihdr);
    for part in compressed.chunks(65_536) {
        write_chunk(&mut out, b"IDAT", part);
    }
    write_chunk(&mut out, b"IEND", &[]);
    Ok(out)
}

fn paeth(a: i32, b: i32, c: i32) -> u8 {
    let p = a + b - c;
    let pa = (p - a).abs();
    let pb = (p - b).abs();
    let pc = (p - c).abs();
    if pa <= pb && pa <= pc {
        a as u8
    } else if pb <= pc {
        b as u8
    } else {
        c as u8
    }
}

/// Dekode PNG non-interlaced menjadi RGBA8. Mendukung color
/// type 0/2/3/4/6, bit depth 1/2/4 (gray/palette), 8, dan 16
/// (byte tinggi). CRC setiap chunk diverifikasi.
pub fn decode_png(bytes: &[u8]) -> Result<RgbaImage, Visual2Error> {
    if bytes.is_empty() {
        return Err(Visual2Error::EmptyInput);
    }
    if bytes.len() > MAX_PNG_BYTES {
        return Err(Visual2Error::InputTooLarge {
            bytes: bytes.len(),
            max: MAX_PNG_BYTES,
        });
    }
    if bytes.len() < 8 || bytes[..8] != PNG_SIGNATURE {
        return Err(Visual2Error::NotPng);
    }
    let mut pos = 8usize;
    let mut ihdr: Option<(u32, u32, u8, u8)> = None;
    let mut palette: Vec<[u8; 3]> = Vec::new();
    let mut trns: Vec<u8> = Vec::new();
    let mut idat: Vec<u8> = Vec::new();
    let mut seen_iend = false;
    let mut chunks = 0usize;
    while pos < bytes.len() {
        chunks += 1;
        if chunks > MAX_PNG_CHUNKS {
            return Err(Visual2Error::InvalidHeader("terlalu banyak chunk"));
        }
        let header = bytes.get(pos..pos + 8).ok_or(Visual2Error::Truncated)?;
        let length = u32::from_be_bytes([header[0], header[1], header[2], header[3]]) as usize;
        let kind = [header[4], header[5], header[6], header[7]];
        if length > MAX_PNG_BYTES {
            return Err(Visual2Error::InvalidHeader("panjang chunk raksasa"));
        }
        let data_start = pos + 8;
        let data_end = data_start
            .checked_add(length)
            .ok_or(Visual2Error::Truncated)?;
        let data = bytes
            .get(data_start..data_end)
            .ok_or(Visual2Error::Truncated)?;
        let crc_bytes = bytes
            .get(data_end..data_end + 4)
            .ok_or(Visual2Error::Truncated)?;
        let stored_crc =
            u32::from_be_bytes([crc_bytes[0], crc_bytes[1], crc_bytes[2], crc_bytes[3]]);
        let mut crc_data = Vec::with_capacity(4 + length);
        crc_data.extend_from_slice(&kind);
        crc_data.extend_from_slice(data);
        if crc32(&crc_data) != stored_crc {
            return Err(Visual2Error::BadChunkCrc { chunk: kind });
        }
        match &kind {
            b"IHDR" => {
                if ihdr.is_some() || chunks != 1 || length != 13 {
                    return Err(Visual2Error::InvalidHeader("IHDR ganda/posisi salah"));
                }
                let width = u32::from_be_bytes([data[0], data[1], data[2], data[3]]);
                let height = u32::from_be_bytes([data[4], data[5], data[6], data[7]]);
                check_dimensions(width, height)?;
                let bit_depth = data[8];
                let color_type = data[9];
                if data[10] != 0 || data[11] != 0 {
                    return Err(Visual2Error::Unsupported("metode kompresi/filter PNG"));
                }
                if data[12] != 0 {
                    return Err(Visual2Error::Unsupported("PNG interlaced Adam7"));
                }
                let valid = match color_type {
                    0 => matches!(bit_depth, 1 | 2 | 4 | 8 | 16),
                    2 | 4 | 6 => matches!(bit_depth, 8 | 16),
                    3 => matches!(bit_depth, 1 | 2 | 4 | 8),
                    _ => false,
                };
                if !valid {
                    return Err(Visual2Error::Unsupported("kombinasi color type/bit depth"));
                }
                ihdr = Some((width, height, bit_depth, color_type));
            }
            b"PLTE" => {
                if length % 3 != 0 || length / 3 > 256 {
                    return Err(Visual2Error::InvalidHeader("PLTE tidak sah"));
                }
                palette = data.chunks_exact(3).map(|c| [c[0], c[1], c[2]]).collect();
            }
            b"tRNS" => trns = data.to_vec(),
            b"IDAT" => {
                if ihdr.is_none() {
                    return Err(Visual2Error::InvalidHeader("IDAT sebelum IHDR"));
                }
                if idat.len().saturating_add(length) > MAX_PNG_BYTES {
                    return Err(Visual2Error::InputTooLarge {
                        bytes: idat.len() + length,
                        max: MAX_PNG_BYTES,
                    });
                }
                idat.extend_from_slice(data);
            }
            b"IEND" => {
                seen_iend = true;
                break;
            }
            _ => {}
        }
        pos = data_end + 4;
    }
    let (width, height, bit_depth, color_type) =
        ihdr.ok_or(Visual2Error::InvalidHeader("IHDR hilang"))?;
    if !seen_iend {
        return Err(Visual2Error::Truncated);
    }
    if color_type == 3 && palette.is_empty() {
        return Err(Visual2Error::InvalidHeader("palette hilang"));
    }
    let channels: usize = match color_type {
        0 | 3 => 1,
        2 => 3,
        4 => 2,
        6 => 4,
        _ => unreachable!(),
    };
    let bits_per_pixel = channels * usize::from(bit_depth);
    let row_bytes = (width as usize * bits_per_pixel).div_ceil(8);
    let expected_raw = (row_bytes + 1)
        .checked_mul(height as usize)
        .ok_or(Visual2Error::DimensionsTooLarge { width, height })?;
    let raw = zlib_decompress(&idat, expected_raw)?;
    if raw.len() != expected_raw {
        return Err(Visual2Error::InvalidHeader(
            "ukuran data piksel mentah salah",
        ));
    }
    // Unfilter.
    let bpp = bits_per_pixel.div_ceil(8).max(1);
    let mut rows: Vec<u8> = Vec::with_capacity(row_bytes * height as usize);
    for y in 0..height as usize {
        let start = y * (row_bytes + 1);
        let filter = raw[start];
        let line = &raw[start + 1..start + 1 + row_bytes];
        let prev_start = rows.len().saturating_sub(row_bytes);
        let mut recon = vec![0u8; row_bytes];
        for i in 0..row_bytes {
            let a = if i >= bpp { recon[i - bpp] } else { 0 };
            let b = if y > 0 { rows[prev_start + i] } else { 0 };
            let c = if y > 0 && i >= bpp {
                rows[prev_start + i - bpp]
            } else {
                0
            };
            let predictor = match filter {
                0 => 0,
                1 => a,
                2 => b,
                3 => ((u16::from(a) + u16::from(b)) / 2) as u8,
                4 => paeth(i32::from(a), i32::from(b), i32::from(c)),
                _ => return Err(Visual2Error::InvalidHeader("filter scanline tidak sah")),
            };
            recon[i] = line[i].wrapping_add(predictor);
        }
        rows.extend_from_slice(&recon);
    }
    // Ekstrak sampel -> RGBA8.
    let sample = |row: &[u8], index: usize| -> u32 {
        match bit_depth {
            16 => {
                let at = index * 2;
                u32::from(row.get(at).copied().unwrap_or(0)) * 257
            }
            8 => u32::from(row.get(index).copied().unwrap_or(0)),
            depth => {
                let per_byte = 8 / usize::from(depth);
                let byte = row.get(index / per_byte).copied().unwrap_or(0);
                let shift = 8 - usize::from(depth) * (index % per_byte + 1);
                u32::from((byte >> shift) & ((1u8 << depth) - 1))
            }
        }
    };
    let scale_gray = |v: u32| -> u8 {
        match bit_depth {
            1 => (v * 255) as u8,
            2 => (v * 85) as u8,
            4 => (v * 17) as u8,
            16 => (v / 257) as u8,
            _ => v as u8,
        }
    };
    let trns_gray: Option<u32> = if color_type == 0 && trns.len() >= 2 {
        Some(u32::from(u16::from_be_bytes([trns[0], trns[1]])))
    } else {
        None
    };
    let trns_rgb: Option<[u32; 3]> = if color_type == 2 && trns.len() >= 6 {
        Some([
            u32::from(u16::from_be_bytes([trns[0], trns[1]])),
            u32::from(u16::from_be_bytes([trns[2], trns[3]])),
            u32::from(u16::from_be_bytes([trns[4], trns[5]])),
        ])
    } else {
        None
    };
    let mut pixels = Vec::with_capacity(width as usize * height as usize * 4);
    for y in 0..height as usize {
        let row = &rows[y * row_bytes..(y + 1) * row_bytes];
        for x in 0..width as usize {
            let base = x * channels;
            let rgba: [u8; 4] = match color_type {
                0 => {
                    let v = sample(row, base);
                    let g = scale_gray(v);
                    let alpha = if trns_gray == Some(v) { 0 } else { 255 };
                    [g, g, g, alpha]
                }
                2 => {
                    let r = sample(row, base);
                    let g = sample(row, base + 1);
                    let b = sample(row, base + 2);
                    let alpha = if trns_rgb == Some([r, g, b]) { 0 } else { 255 };
                    [scale_gray(r), scale_gray(g), scale_gray(b), alpha]
                }
                3 => {
                    let idx = sample(row, base) as usize;
                    let rgb = palette
                        .get(idx)
                        .copied()
                        .ok_or(Visual2Error::InvalidHeader("indeks palette di luar PLTE"))?;
                    let alpha = trns.get(idx).copied().unwrap_or(255);
                    [rgb[0], rgb[1], rgb[2], alpha]
                }
                4 => {
                    let g = scale_gray(sample(row, base));
                    let a = scale_gray(sample(row, base + 1));
                    [g, g, g, a]
                }
                6 => [
                    scale_gray(sample(row, base)),
                    scale_gray(sample(row, base + 1)),
                    scale_gray(sample(row, base + 2)),
                    scale_gray(sample(row, base + 3)),
                ],
                _ => unreachable!(),
            };
            pixels.extend_from_slice(&rgba);
        }
    }
    RgbaImage::new(width, height, pixels)
}

// ---------------------------------------------------------------------
// Screenshot: konversi BGRA murni + FFI Windows
// ---------------------------------------------------------------------

/// Konversi buffer DIB 32bpp BGRA (stride bisa > width*4,
/// bottom-up bila `bottom_up`) menjadi RGBA top-down. Alpha DIB
/// layar tidak tepercaya, jadi dipaksa 255.
pub fn bgra_to_rgba(
    bytes: &[u8],
    width: u32,
    height: u32,
    stride: usize,
    bottom_up: bool,
) -> Result<Vec<u8>, Visual2Error> {
    check_dimensions(width, height)?;
    let row = width as usize * 4;
    if stride < row {
        return Err(Visual2Error::InvalidHeader(
            "stride BGRA lebih kecil dari baris",
        ));
    }
    let needed = stride
        .checked_mul(height as usize)
        .ok_or(Visual2Error::DimensionsTooLarge { width, height })?;
    if bytes.len() < needed {
        return Err(Visual2Error::Truncated);
    }
    let mut out = Vec::with_capacity(row * height as usize);
    for y in 0..height as usize {
        let src_y = if bottom_up {
            height as usize - 1 - y
        } else {
            y
        };
        let line = &bytes[src_y * stride..src_y * stride + row];
        for px in line.chunks_exact(4) {
            out.extend_from_slice(&[px[2], px[1], px[0], 255]);
        }
    }
    Ok(out)
}

/// Ambil screenshot seluruh layar virtual. Windows: BitBlt +
/// GetDIBits. Platform lain: galat jujur (koordinator memakai
/// jalur capture platformnya lalu memberi [`RgbaImage`]).
/// Persegi layar virtual (origin bisa negatif, lebar, tinggi)
/// dari metrik OS; `None` di luar Windows / metrik tidak sah
/// (validasi titik lalu dilewati jujur, bukan ditebak).
#[cfg(windows)]
pub fn layar_virtual() -> Option<(i32, i32, u32, u32)> {
    windows_capture::layar_virtual()
}

#[cfg(not(windows))]
pub fn layar_virtual() -> Option<(i32, i32, u32, u32)> {
    None
}

/// Titik di dalam persegi layar virtual (tepi kanan/bawah
/// eksklusif, sama seperti piksel layar).
pub fn titik_dalam_layar_virtual(x: i32, y: i32, layar: (i32, i32, u32, u32)) -> bool {
    let (origin_x, origin_y, lebar, tinggi) = layar;
    x >= origin_x
        && y >= origin_y
        && i64::from(x) < i64::from(origin_x) + i64::from(lebar)
        && i64::from(y) < i64::from(origin_y) + i64::from(tinggi)
}

#[cfg(windows)]
pub fn capture_screen() -> Result<RgbaImage, Visual2Error> {
    windows_capture::capture_virtual_screen()
}

#[cfg(not(windows))]
pub fn capture_screen() -> Result<RgbaImage, Visual2Error> {
    Err(Visual2Error::CaptureUnavailable(
        "screenshot FFI hanya Windows; beri RgbaImage dari jalur capture platform".into(),
    ))
}

#[cfg(windows)]
mod windows_capture {
    use super::{bgra_to_rgba, check_dimensions, RgbaImage, Visual2Error};
    use std::ffi::c_void;

    const SM_XVIRTUALSCREEN: i32 = 76;
    const SM_YVIRTUALSCREEN: i32 = 77;
    const SM_CXVIRTUALSCREEN: i32 = 78;
    const SM_CYVIRTUALSCREEN: i32 = 79;
    const SRCCOPY: u32 = 0x00CC_0020;
    const CAPTUREBLT: u32 = 0x4000_0000;
    const DIB_RGB_COLORS: u32 = 0;
    const BI_RGB: u32 = 0;

    #[repr(C)]
    #[derive(Clone, Copy, Default)]
    struct BitmapInfoHeader {
        size: u32,
        width: i32,
        height: i32,
        planes: u16,
        bit_count: u16,
        compression: u32,
        size_image: u32,
        x_pels_per_meter: i32,
        y_pels_per_meter: i32,
        clr_used: u32,
        clr_important: u32,
    }
    #[repr(C)]
    #[derive(Clone, Copy, Default)]
    struct RgbQuad {
        blue: u8,
        green: u8,
        red: u8,
        reserved: u8,
    }
    #[repr(C)]
    struct BitmapInfo {
        header: BitmapInfoHeader,
        colors: [RgbQuad; 1],
    }
    const _: () = assert!(std::mem::size_of::<BitmapInfoHeader>() == 40);

    #[link(name = "user32")]
    extern "system" {
        fn GetDC(window: *mut c_void) -> *mut c_void;
        fn ReleaseDC(window: *mut c_void, dc: *mut c_void) -> i32;
        fn GetSystemMetrics(index: i32) -> i32;
    }
    #[link(name = "gdi32")]
    extern "system" {
        fn CreateCompatibleDC(dc: *mut c_void) -> *mut c_void;
        fn CreateCompatibleBitmap(dc: *mut c_void, width: i32, height: i32) -> *mut c_void;
        fn SelectObject(dc: *mut c_void, object: *mut c_void) -> *mut c_void;
        fn BitBlt(
            dest: *mut c_void,
            x: i32,
            y: i32,
            width: i32,
            height: i32,
            src: *mut c_void,
            src_x: i32,
            src_y: i32,
            rop: u32,
        ) -> i32;
        fn GetDIBits(
            dc: *mut c_void,
            bitmap: *mut c_void,
            start_scan: u32,
            scan_lines: u32,
            bits: *mut c_void,
            info: *mut BitmapInfo,
            usage: u32,
        ) -> i32;
        fn DeleteObject(object: *mut c_void) -> i32;
        fn DeleteDC(dc: *mut c_void) -> i32;
    }

    /// DC layar yang dilepas saat drop.
    struct ScreenDc(*mut c_void);
    impl Drop for ScreenDc {
        fn drop(&mut self) {
            if !self.0.is_null() {
                // SAFETY: DC diperoleh dari GetDC(null) oleh struct
                // ini, belum dilepas, tidak dipakai sesudah drop.
                #[allow(unsafe_code)]
                unsafe {
                    ReleaseDC(std::ptr::null_mut(), self.0);
                }
            }
        }
    }
    /// DC memori yang dihapus saat drop.
    struct MemoryDc(*mut c_void);
    impl Drop for MemoryDc {
        fn drop(&mut self) {
            if !self.0.is_null() {
                // SAFETY: DC dibuat CreateCompatibleDC oleh struct
                // ini; bitmap lama sudah dipilih kembali sebelum
                // drop pada jalur sukses maupun gagal sesudah
                // SelectObject, dan tidak dipakai sesudah drop.
                #[allow(unsafe_code)]
                unsafe {
                    DeleteDC(self.0);
                }
            }
        }
    }
    /// Bitmap GDI yang dihapus saat drop.
    struct Bitmap(*mut c_void);
    impl Drop for Bitmap {
        fn drop(&mut self) {
            if !self.0.is_null() {
                // SAFETY: bitmap dibuat CreateCompatibleBitmap oleh
                // struct ini dan sudah tidak terpilih di DC mana
                // pun saat drop (objek lama dipilih kembali dulu).
                #[allow(unsafe_code)]
                unsafe {
                    DeleteObject(self.0);
                }
            }
        }
    }

    pub fn layar_virtual() -> Option<(i32, i32, u32, u32)> {
        // SAFETY: GetSystemMetrics hanya membaca metrik sistem
        // untuk indeks konstanta SM_*VIRTUALSCREEN yang sah.
        #[allow(unsafe_code)]
        let (origin_x, origin_y, width_i, height_i) = unsafe {
            (
                GetSystemMetrics(SM_XVIRTUALSCREEN),
                GetSystemMetrics(SM_YVIRTUALSCREEN),
                GetSystemMetrics(SM_CXVIRTUALSCREEN),
                GetSystemMetrics(SM_CYVIRTUALSCREEN),
            )
        };
        if width_i <= 0 || height_i <= 0 {
            return None;
        }
        Some((origin_x, origin_y, width_i as u32, height_i as u32))
    }

    pub fn capture_virtual_screen() -> Result<RgbaImage, Visual2Error> {
        let (origin_x, origin_y, width_i, height_i) = match layar_virtual() {
            Some((ox, oy, w, h)) => (ox, oy, w as i32, h as i32),
            None => {
                return Err(Visual2Error::CaptureUnavailable(
                    "metrik layar virtual tidak sah".into(),
                ))
            }
        };
        if width_i <= 0 || height_i <= 0 {
            return Err(Visual2Error::CaptureUnavailable(
                "metrik layar virtual tidak sah".into(),
            ));
        }
        let width = width_i as u32;
        let height = height_i as u32;
        check_dimensions(width, height)?;

        // SAFETY: GetDC(null) meminta DC seluruh layar; hasil
        // null diperiksa sebelum dipakai dan dimiliki ScreenDc.
        #[allow(unsafe_code)]
        let screen_dc = ScreenDc(unsafe { GetDC(std::ptr::null_mut()) });
        if screen_dc.0.is_null() {
            return Err(Visual2Error::CaptureUnavailable("GetDC gagal".into()));
        }
        // SAFETY: screen_dc hidup selama panggilan; hasil null
        // diperiksa dan dimiliki MemoryDc.
        #[allow(unsafe_code)]
        let memory_dc = MemoryDc(unsafe { CreateCompatibleDC(screen_dc.0) });
        if memory_dc.0.is_null() {
            return Err(Visual2Error::CaptureUnavailable(
                "CreateCompatibleDC gagal".into(),
            ));
        }
        // SAFETY: screen_dc hidup, dimensi positif sudah
        // divalidasi check_dimensions; hasil dimiliki Bitmap.
        #[allow(unsafe_code)]
        let bitmap = Bitmap(unsafe { CreateCompatibleBitmap(screen_dc.0, width_i, height_i) });
        if bitmap.0.is_null() {
            return Err(Visual2Error::CaptureUnavailable(
                "CreateCompatibleBitmap gagal".into(),
            ));
        }
        // SAFETY: kedua handle hidup dan dimiliki guard di atas;
        // objek lama disimpan untuk dipilih kembali sebelum
        // bitmap/DC dihapus.
        #[allow(unsafe_code)]
        let old_object = unsafe { SelectObject(memory_dc.0, bitmap.0) };
        if old_object.is_null() {
            return Err(Visual2Error::CaptureUnavailable(
                "SelectObject gagal".into(),
            ));
        }
        // SAFETY: DC tujuan memori dengan bitmap terpilih
        // sebesar layar virtual, DC sumber layar; origin bisa
        // negatif pada multi-monitor dan memang diteruskan apa
        // adanya. CAPTUREBLT ikut menangkap jendela berlapis.
        #[allow(unsafe_code)]
        let blit_ok = unsafe {
            BitBlt(
                memory_dc.0,
                0,
                0,
                width_i,
                height_i,
                screen_dc.0,
                origin_x,
                origin_y,
                SRCCOPY | CAPTUREBLT,
            )
        };
        let mut info = BitmapInfo {
            header: BitmapInfoHeader {
                size: std::mem::size_of::<BitmapInfoHeader>() as u32,
                width: width_i,
                // Negatif = top-down, baris pertama = baris atas.
                height: -height_i,
                planes: 1,
                bit_count: 32,
                compression: BI_RGB,
                size_image: 0,
                x_pels_per_meter: 0,
                y_pels_per_meter: 0,
                clr_used: 0,
                clr_important: 0,
            },
            colors: [RgbQuad::default()],
        };
        let stride = width as usize * 4;
        let mut bgra = vec![0u8; stride * height as usize];
        // SAFETY: memilih kembali objek lama melepaskan bitmap
        // kami dari DC. GetDIBits wajib dipanggil sesudah bitmap
        // tidak lagi terpilih di DC mana pun (syarat dokumentasi
        // GDI), dan pelepasan ini juga yang membuat guard aman
        // menghapus bitmap lalu DC.
        #[allow(unsafe_code)]
        unsafe {
            SelectObject(memory_dc.0, old_object);
        }
        let lines = if blit_ok != 0 {
            // SAFETY: bitmap sudah tidak terpilih di memory_dc
            // (objek lama dipilih kembali di atas), buffer bgra
            // berukuran stride*height persis untuk DIB 32bpp
            // top-down yang dinyatakan di `info`, dan `info`
            // hidup selama panggilan.
            #[allow(unsafe_code)]
            unsafe {
                GetDIBits(
                    memory_dc.0,
                    bitmap.0,
                    0,
                    height,
                    bgra.as_mut_ptr().cast::<c_void>(),
                    &mut info,
                    DIB_RGB_COLORS,
                )
            }
        } else {
            0
        };
        if blit_ok == 0 {
            return Err(Visual2Error::CaptureUnavailable("BitBlt gagal".into()));
        }
        if lines != height_i {
            return Err(Visual2Error::CaptureUnavailable(format!(
                "GetDIBits mengembalikan {lines} baris, seharusnya {height_i}"
            )));
        }
        let pixels = bgra_to_rgba(&bgra, width, height, stride, false)?;
        let mut image = RgbaImage::new(width, height, pixels)?;
        image.origin_x = origin_x;
        image.origin_y = origin_y;
        Ok(image)
    }
}

// ---------------------------------------------------------------------
// Font 5x9 + render teks + OCR templat diperkuat
// ---------------------------------------------------------------------

/// Lebar sel glyph 5x9.
pub const GLYPH_W: u32 = 5;
/// Tinggi sel glyph 5x9: kapital/angka baris 0..=6, huruf kecil
/// x-height baris 2..=6, ascender 0..=6, descender 2..=8.
/// Huruf kecil punya bentuk sendiri, bukan kapital diperkecil.
pub const GLYPH_H: u32 = 9;
/// Jarak antar sel (lebar glyph + 1 kolom kosong).
pub const GLYPH_ADVANCE: u32 = 6;

/// Tabel glyph: 9 baris string 5 karakter, `#` = tinta.
const GLYPHS: &[(char, [&str; 9])] = &[
    (
        'A',
        [
            ".###.", "#...#", "#...#", "#####", "#...#", "#...#", "#...#", ".....", ".....",
        ],
    ),
    (
        'B',
        [
            "####.", "#...#", "#...#", "####.", "#...#", "#...#", "####.", ".....", ".....",
        ],
    ),
    (
        'C',
        [
            ".###.", "#...#", "#....", "#....", "#....", "#...#", ".###.", ".....", ".....",
        ],
    ),
    (
        'D',
        [
            "###..", "#..#.", "#...#", "#...#", "#...#", "#..#.", "###..", ".....", ".....",
        ],
    ),
    (
        'E',
        [
            "#####", "#....", "#....", "####.", "#....", "#....", "#####", ".....", ".....",
        ],
    ),
    (
        'F',
        [
            "#####", "#....", "#....", "####.", "#....", "#....", "#....", ".....", ".....",
        ],
    ),
    (
        'G',
        [
            ".###.", "#...#", "#....", "#.###", "#...#", "#...#", ".####", ".....", ".....",
        ],
    ),
    (
        'H',
        [
            "#...#", "#...#", "#...#", "#####", "#...#", "#...#", "#...#", ".....", ".....",
        ],
    ),
    (
        'I',
        [
            ".###.", "..#..", "..#..", "..#..", "..#..", "..#..", ".###.", ".....", ".....",
        ],
    ),
    (
        'J',
        [
            "..###", "...#.", "...#.", "...#.", "...#.", "#..#.", ".##..", ".....", ".....",
        ],
    ),
    (
        'K',
        [
            "#...#", "#..#.", "#.#..", "##...", "#.#..", "#..#.", "#...#", ".....", ".....",
        ],
    ),
    (
        'L',
        [
            "#....", "#....", "#....", "#....", "#....", "#....", "#####", ".....", ".....",
        ],
    ),
    (
        'M',
        [
            "#...#", "##.##", "#.#.#", "#.#.#", "#...#", "#...#", "#...#", ".....", ".....",
        ],
    ),
    (
        'N',
        [
            "#...#", "##..#", "#.#.#", "#..##", "#...#", "#...#", "#...#", ".....", ".....",
        ],
    ),
    (
        'O',
        [
            ".###.", "#...#", "#...#", "#...#", "#...#", "#...#", ".###.", ".....", ".....",
        ],
    ),
    (
        'P',
        [
            "####.", "#...#", "#...#", "####.", "#....", "#....", "#....", ".....", ".....",
        ],
    ),
    (
        'Q',
        [
            ".###.", "#...#", "#...#", "#...#", "#.#.#", "#..#.", ".##.#", ".....", ".....",
        ],
    ),
    (
        'R',
        [
            "####.", "#...#", "#...#", "####.", "#.#..", "#..#.", "#...#", ".....", ".....",
        ],
    ),
    (
        'S',
        [
            ".####", "#....", "#....", ".###.", "....#", "....#", "####.", ".....", ".....",
        ],
    ),
    (
        'T',
        [
            "#####", "..#..", "..#..", "..#..", "..#..", "..#..", "..#..", ".....", ".....",
        ],
    ),
    (
        'U',
        [
            "#...#", "#...#", "#...#", "#...#", "#...#", "#...#", ".###.", ".....", ".....",
        ],
    ),
    (
        'V',
        [
            "#...#", "#...#", "#...#", "#...#", "#...#", ".#.#.", "..#..", ".....", ".....",
        ],
    ),
    (
        'W',
        [
            "#...#", "#...#", "#...#", "#.#.#", "#.#.#", "#.#.#", ".#.#.", ".....", ".....",
        ],
    ),
    (
        'X',
        [
            "#...#", ".#.#.", "..#..", "..#..", "..#..", ".#.#.", "#...#", ".....", ".....",
        ],
    ),
    (
        'Y',
        [
            "#...#", ".#.#.", "..#..", "..#..", "..#..", "..#..", "..#..", ".....", ".....",
        ],
    ),
    (
        'Z',
        [
            "#####", "....#", "...#.", "..#..", ".#...", "#....", "#####", ".....", ".....",
        ],
    ),
    (
        'a',
        [
            ".....", ".....", ".###.", "....#", ".####", "#...#", ".####", ".....", ".....",
        ],
    ),
    (
        'b',
        [
            "#....", "#....", "####.", "#...#", "#...#", "#...#", "####.", ".....", ".....",
        ],
    ),
    (
        'c',
        [
            ".....", ".....", ".###.", "#....", "#....", "#....", ".###.", ".....", ".....",
        ],
    ),
    (
        'd',
        [
            "....#", "....#", ".####", "#...#", "#...#", "#...#", ".####", ".....", ".....",
        ],
    ),
    (
        'e',
        [
            ".....", ".....", ".###.", "#...#", "#####", "#....", ".###.", ".....", ".....",
        ],
    ),
    (
        'f',
        [
            "..##.", ".#...", "#####", ".#...", ".#...", ".#...", ".#...", ".....", ".....",
        ],
    ),
    (
        'g',
        [
            ".....", ".....", ".####", "#...#", "#...#", ".####", "....#", ".###.", ".....",
        ],
    ),
    (
        'h',
        [
            "#....", "#....", "####.", "#...#", "#...#", "#...#", "#...#", ".....", ".....",
        ],
    ),
    (
        'i',
        [
            "..#..", ".....", ".##..", "..#..", "..#..", "..#..", ".###.", ".....", ".....",
        ],
    ),
    (
        'j',
        [
            "...#.", ".....", "..##.", "...#.", "...#.", "...#.", "#..#.", ".##..", ".....",
        ],
    ),
    (
        'k',
        [
            "#....", "#....", "#..#.", "#.#..", "##...", "#.#..", "#..#.", ".....", ".....",
        ],
    ),
    (
        'l',
        [
            ".##..", "..#..", "..#..", "..#..", "..#..", "..#..", ".###.", ".....", ".....",
        ],
    ),
    (
        'm',
        [
            ".....", ".....", "##.#.", "#.#.#", "#.#.#", "#...#", "#...#", ".....", ".....",
        ],
    ),
    (
        'n',
        [
            ".....", ".....", "####.", "#...#", "#...#", "#...#", "#...#", ".....", ".....",
        ],
    ),
    (
        'o',
        [
            ".....", ".....", ".###.", "#...#", "#...#", "#...#", ".###.", ".....", ".....",
        ],
    ),
    (
        'p',
        [
            ".....", ".....", "####.", "#...#", "#...#", "####.", "#....", "#....", ".....",
        ],
    ),
    (
        'q',
        [
            ".....", ".....", ".####", "#...#", "#...#", ".####", "....#", "....#", ".....",
        ],
    ),
    (
        'r',
        [
            ".....", ".....", "#.##.", "##..#", "#....", "#....", "#....", ".....", ".....",
        ],
    ),
    (
        's',
        [
            ".....", ".....", ".####", "#....", ".###.", "....#", "####.", ".....", ".....",
        ],
    ),
    (
        't',
        [
            ".#...", ".#...", "#####", ".#...", ".#...", ".#...", "..##.", ".....", ".....",
        ],
    ),
    (
        'u',
        [
            ".....", ".....", "#...#", "#...#", "#...#", "#..##", ".##.#", ".....", ".....",
        ],
    ),
    (
        'v',
        [
            ".....", ".....", "#...#", "#...#", "#...#", ".#.#.", "..#..", ".....", ".....",
        ],
    ),
    (
        'w',
        [
            ".....", ".....", "#...#", "#...#", "#.#.#", "#.#.#", ".#.#.", ".....", ".....",
        ],
    ),
    (
        'x',
        [
            ".....", ".....", "#...#", ".#.#.", "..#..", ".#.#.", "#...#", ".....", ".....",
        ],
    ),
    (
        'y',
        [
            ".....", ".....", "#...#", "#...#", ".####", "....#", "....#", ".###.", ".....",
        ],
    ),
    (
        'z',
        [
            ".....", ".....", "#####", "...#.", "..#..", ".#...", "#####", ".....", ".....",
        ],
    ),
    (
        '0',
        [
            ".###.", "#...#", "#..##", "#.#.#", "##..#", "#...#", ".###.", ".....", ".....",
        ],
    ),
    (
        '1',
        [
            "..#..", ".##..", "..#..", "..#..", "..#..", "..#..", ".###.", ".....", ".....",
        ],
    ),
    (
        '2',
        [
            ".###.", "#...#", "....#", "...#.", "..#..", ".#...", "#####", ".....", ".....",
        ],
    ),
    (
        '3',
        [
            "####.", "....#", "....#", ".###.", "....#", "....#", "####.", ".....", ".....",
        ],
    ),
    (
        '4',
        [
            "...#.", "..##.", ".#.#.", "#..#.", "#####", "...#.", "...#.", ".....", ".....",
        ],
    ),
    (
        '5',
        [
            "#####", "#....", "####.", "....#", "....#", "#...#", ".###.", ".....", ".....",
        ],
    ),
    (
        '6',
        [
            "..##.", ".#...", "#....", "####.", "#...#", "#...#", ".###.", ".....", ".....",
        ],
    ),
    (
        '7',
        [
            "#####", "....#", "...#.", "..#..", ".#...", ".#...", ".#...", ".....", ".....",
        ],
    ),
    (
        '8',
        [
            ".###.", "#...#", "#...#", ".###.", "#...#", "#...#", ".###.", ".....", ".....",
        ],
    ),
    (
        '9',
        [
            ".###.", "#...#", "#...#", ".####", "....#", "...#.", ".##..", ".....", ".....",
        ],
    ),
    (
        ' ',
        [
            ".....", ".....", ".....", ".....", ".....", ".....", ".....", ".....", ".....",
        ],
    ),
    (
        '.',
        [
            ".....", ".....", ".....", ".....", ".....", ".##..", ".##..", ".....", ".....",
        ],
    ),
    (
        ',',
        [
            ".....", ".....", ".....", ".....", ".##..", ".##..", ".#...", ".....", ".....",
        ],
    ),
    (
        '-',
        [
            ".....", ".....", ".....", ".....", "#####", ".....", ".....", ".....", ".....",
        ],
    ),
    (
        '_',
        [
            ".....", ".....", ".....", ".....", ".....", ".....", "#####", ".....", ".....",
        ],
    ),
    (
        ':',
        [
            ".....", ".....", ".##..", ".##..", ".....", ".##..", ".##..", ".....", ".....",
        ],
    ),
    (
        ';',
        [
            ".....", ".....", ".##..", ".##..", ".....", ".##..", ".##..", ".#...", ".....",
        ],
    ),
    (
        '/',
        [
            "....#", "....#", "...#.", "..#..", ".#...", "#....", "#....", ".....", ".....",
        ],
    ),
    (
        '\\',
        [
            "#....", "#....", ".#...", "..#..", "...#.", "....#", "....#", ".....", ".....",
        ],
    ),
    (
        '+',
        [
            ".....", "..#..", "..#..", "#####", "..#..", "..#..", ".....", ".....", ".....",
        ],
    ),
    (
        '(',
        [
            "...#.", "..#..", ".#...", ".#...", ".#...", "..#..", "...#.", ".....", ".....",
        ],
    ),
    (
        ')',
        [
            ".#...", "..#..", "...#.", "...#.", "...#.", "..#..", ".#...", ".....", ".....",
        ],
    ),
    (
        '[',
        [
            ".###.", ".#...", ".#...", ".#...", ".#...", ".#...", ".###.", ".....", ".....",
        ],
    ),
    (
        ']',
        [
            ".###.", "...#.", "...#.", "...#.", "...#.", "...#.", ".###.", ".....", ".....",
        ],
    ),
    (
        '{',
        [
            "...##", "..#..", "..#..", ".##..", "..#..", "..#..", "...##", ".....", ".....",
        ],
    ),
    (
        '}',
        [
            "##...", "..#..", "..#..", "..##.", "..#..", "..#..", "##...", ".....", ".....",
        ],
    ),
    (
        '!',
        [
            "..#..", "..#..", "..#..", "..#..", "..#..", ".....", "..#..", ".....", ".....",
        ],
    ),
    (
        '?',
        [
            ".###.", "#...#", "....#", "..##.", "..#..", ".....", "..#..", ".....", ".....",
        ],
    ),
    (
        '%',
        [
            "##..#", "##.#.", "....#", "...#.", "..#..", ".#.##", "#..##", ".....", ".....",
        ],
    ),
    (
        '&',
        [
            ".##..", "#..#.", "#.#..", ".#...", "#.#.#", "#..#.", ".##.#", ".....", ".....",
        ],
    ),
    (
        '@',
        [
            ".###.", "#...#", "#.###", "#.#.#", "#.##.", "#....", ".###.", ".....", ".....",
        ],
    ),
    (
        '#',
        [
            ".#.#.", ".#.#.", "#####", ".#.#.", "#####", ".#.#.", ".#.#.", ".....", ".....",
        ],
    ),
    (
        '*',
        [
            ".....", "#.#.#", ".###.", "#####", ".###.", "#.#.#", ".....", ".....", ".....",
        ],
    ),
    (
        '=',
        [
            ".....", ".....", "#####", ".....", "#####", ".....", ".....", ".....", ".....",
        ],
    ),
    (
        '\'',
        [
            "..#..", "..#..", ".#...", ".....", ".....", ".....", ".....", ".....", ".....",
        ],
    ),
    (
        '"',
        [
            ".#.#.", ".#.#.", ".#.#.", ".....", ".....", ".....", ".....", ".....", ".....",
        ],
    ),
    (
        '<',
        [
            "...#.", "..#..", ".#...", "#....", ".#...", "..#..", "...#.", ".....", ".....",
        ],
    ),
    (
        '>',
        [
            "#....", ".#...", "..#..", "...#.", "..#..", ".#...", "#....", ".....", ".....",
        ],
    ),
    (
        '|',
        [
            "..#..", "..#..", "..#..", "..#..", "..#..", "..#..", "..#..", ".....", ".....",
        ],
    ),
    (
        '~',
        [
            ".....", ".....", ".##.#", "#.##.", ".....", ".....", ".....", ".....", ".....",
        ],
    ),
    (
        '^',
        [
            "..#..", ".#.#.", "#...#", ".....", ".....", ".....", ".....", ".....", ".....",
        ],
    ),
    (
        '`',
        [
            ".#...", ".#...", "..#..", ".....", ".....", ".....", ".....", ".....", ".....",
        ],
    ),
    (
        '$',
        [
            "..#..", ".####", "#.#..", ".###.", "..#.#", "####.", "..#..", ".....", ".....",
        ],
    ),
];

/// Bitmap glyph 5x9: 9 baris, bit `(1 << (4-kolom))` = tinta.
pub fn glyph_5x9(ch: char) -> Option<[u8; 9]> {
    GLYPHS.iter().find(|(c, _)| *c == ch).map(|(_, rows)| {
        let mut bitmap = [0u8; 9];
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

pub fn supported_chars() -> String {
    GLYPHS.iter().map(|(c, _)| *c).collect()
}

/// Gambar teks 5x9 ke gambar yang sudah ada. Karakter tak
/// dikenal digambar sebagai `?` (render tidak pernah gagal
/// karena satu karakter asing); skala dijepit 1..=16.
pub fn draw_text(image: &mut RgbaImage, x: i32, y: i32, text: &str, scale: u32, ink: [u8; 4]) {
    let scale = scale.clamp(1, 16) as i32;
    let mut cx = x;
    let mut cy = y;
    for ch in text.chars().take(MAX_TEXT_CHARS) {
        if ch == '\n' {
            cx = x;
            cy += (GLYPH_H as i32 + 2) * scale;
            continue;
        }
        let bitmap = glyph_5x9(ch).unwrap_or_else(|| glyph_5x9('?').unwrap_or([0; 9]));
        for (row, bits) in bitmap.iter().enumerate() {
            for col in 0..5 {
                if bits & (1 << (4 - col)) != 0 {
                    image.fill_rect(
                        Rect2 {
                            x: cx + col * scale,
                            y: cy + row as i32 * scale,
                            w: scale as u32,
                            h: scale as u32,
                        },
                        ink,
                    );
                }
            }
        }
        cx += GLYPH_ADVANCE as i32 * scale;
    }
}

/// Render teks menjadi gambar baru dengan padding.
pub fn render_text(
    text: &str,
    scale: u32,
    ink: [u8; 4],
    background: [u8; 4],
    padding: u32,
) -> Result<RgbaImage, Visual2Error> {
    let scale = scale.clamp(1, 16);
    let lines: Vec<&str> = text.split('\n').collect();
    let max_chars = lines.iter().map(|l| l.chars().count()).max().unwrap_or(0);
    if max_chars > MAX_TEXT_CHARS {
        return Err(Visual2Error::Unsupported("teks render terlalu panjang"));
    }
    let width = padding * 2 + (max_chars as u32 * GLYPH_ADVANCE).saturating_sub(1) * scale;
    let height = padding * 2 + (lines.len() as u32 * (GLYPH_H + 2) - 2) * scale;
    let mut image = RgbaImage::filled(width.max(1), height.max(1), background)?;
    draw_text(&mut image, padding as i32, padding as i32, text, scale, ink);
    Ok(image)
}

/// Ambang Otsu atas histogram abu-abu.
pub fn otsu_threshold(gray: &[u8]) -> u8 {
    if gray.is_empty() {
        return 128;
    }
    let mut hist = [0u64; 256];
    for &v in gray {
        hist[v as usize] += 1;
    }
    let total = gray.len() as u64;
    let sum: u64 = hist.iter().enumerate().map(|(i, &c)| i as u64 * c).sum();
    let mut sum_bg = 0u64;
    let mut weight_bg = 0u64;
    let mut best = 0f64;
    let mut threshold = 128u8;
    for (i, &count) in hist.iter().enumerate() {
        weight_bg += count;
        if weight_bg == 0 {
            continue;
        }
        let weight_fg = total - weight_bg;
        if weight_fg == 0 {
            break;
        }
        sum_bg += i as u64 * count;
        let mean_bg = sum_bg as f64 / weight_bg as f64;
        let mean_fg = (sum - sum_bg) as f64 / weight_fg as f64;
        let between = weight_bg as f64 * weight_fg as f64 * (mean_bg - mean_fg).powi(2);
        if between > best {
            best = between;
            threshold = i as u8;
        }
    }
    threshold
}

/// Masker tinta: sisi minoritas dari ambang Otsu (teks gelap di
/// terang maupun teks terang di gelap sama-sama terbaca).
pub fn ink_mask(image: &RgbaImage) -> Vec<bool> {
    let gray = image.to_gray();
    if gray.is_empty() {
        return Vec::new();
    }
    let threshold = otsu_threshold(&gray);
    let dark = gray.iter().filter(|&&v| v <= threshold).count();
    let ink_is_dark = dark * 2 <= gray.len();
    gray.iter()
        .map(|&v| {
            if ink_is_dark {
                v <= threshold
            } else {
                v > threshold
            }
        })
        .collect()
}

#[derive(Debug, Clone)]
pub struct Component2 {
    pub rect: Rect2,
    pub area: u32,
    /// Piksel tinta relatif terhadap rect (row-major w*h).
    pub mask: Vec<bool>,
}

/// Connected components 8-arah atas masker (goresan diagonal
/// glyph/ikon tetap satu komponen), dibatasi jumlah.
pub fn connected_components(mask: &[bool], width: u32, height: u32) -> Vec<Component2> {
    let w = width as usize;
    let h = height as usize;
    if mask.len() != w * h || w == 0 || h == 0 {
        return Vec::new();
    }
    let mut visited = vec![false; mask.len()];
    let mut components = Vec::new();
    let mut stack: Vec<usize> = Vec::new();
    for start in 0..mask.len() {
        if !mask[start] || visited[start] {
            continue;
        }
        if components.len() >= MAX_COMPONENTS {
            break;
        }
        let mut points: Vec<(u32, u32)> = Vec::new();
        stack.clear();
        stack.push(start);
        visited[start] = true;
        let (mut min_x, mut min_y) = (u32::MAX, u32::MAX);
        let (mut max_x, mut max_y) = (0u32, 0u32);
        while let Some(at) = stack.pop() {
            let x = (at % w) as u32;
            let y = (at / w) as u32;
            points.push((x, y));
            min_x = min_x.min(x);
            min_y = min_y.min(y);
            max_x = max_x.max(x);
            max_y = max_y.max(y);
            let neighbors = [
                (x.wrapping_sub(1), y, x > 0),
                (x + 1, y, (x as usize) + 1 < w),
                (x, y.wrapping_sub(1), y > 0),
                (x, y + 1, (y as usize) + 1 < h),
                (x.wrapping_sub(1), y.wrapping_sub(1), x > 0 && y > 0),
                (x + 1, y.wrapping_sub(1), (x as usize) + 1 < w && y > 0),
                (x.wrapping_sub(1), y + 1, x > 0 && (y as usize) + 1 < h),
                (x + 1, y + 1, (x as usize) + 1 < w && (y as usize) + 1 < h),
            ];
            for (nx, ny, inside) in neighbors {
                if !inside {
                    continue;
                }
                let idx = ny as usize * w + nx as usize;
                if mask[idx] && !visited[idx] {
                    visited[idx] = true;
                    stack.push(idx);
                }
            }
        }
        let rect = Rect2 {
            x: min_x as i32,
            y: min_y as i32,
            w: max_x - min_x + 1,
            h: max_y - min_y + 1,
        };
        let mut comp_mask = vec![false; rect.w as usize * rect.h as usize];
        for (x, y) in &points {
            let lx = (x - min_x) as usize;
            let ly = (y - min_y) as usize;
            comp_mask[ly * rect.w as usize + lx] = true;
        }
        components.push(Component2 {
            rect,
            area: points.len() as u32,
            mask: comp_mask,
        });
    }
    components
}

#[derive(Debug, Clone, PartialEq)]
pub struct OcrWord {
    pub text: String,
    pub rect: Rect2,
    pub score_milli: u16,
}

#[derive(Debug, Clone, PartialEq)]
pub struct OcrResult2 {
    pub text: String,
    pub words: Vec<OcrWord>,
    pub score_milli: u16,
}

/// Leksikon UI Indonesia untuk koreksi jarak-sunting-1 yang
/// unik saat keyakinan OCR rendah. Sengaja kecil dan umum.
const LEXICON_ID: &[&str] = &[
    "buka",
    "tutup",
    "simpan",
    "batal",
    "hapus",
    "kirim",
    "masuk",
    "keluar",
    "daftar",
    "cari",
    "pengaturan",
    "beranda",
    "profil",
    "akun",
    "sandi",
    "pengguna",
    "berkas",
    "folder",
    "unduh",
    "unggah",
    "salin",
    "tempel",
    "potong",
    "pilih",
    "semua",
    "lanjut",
    "kembali",
    "selesai",
    "mulai",
    "berhenti",
    "jeda",
    "putar",
    "suara",
    "gambar",
    "video",
    "pesan",
    "teman",
    "grup",
    "saluran",
    "notifikasi",
    "bantuan",
    "tentang",
    "versi",
    "perbarui",
    "pasang",
    "lepas",
    "jaringan",
    "sambung",
    "putus",
    "layar",
    "jendela",
    "tombol",
    "menu",
    "riwayat",
    "favorit",
    "arsip",
    "sampah",
    "pulihkan",
    "bagikan",
    "teruskan",
    "balas",
    "tulis",
    "baca",
    "dengar",
    "lihat",
    "atur",
    "ubah",
    "tambah",
    "kurang",
    "besar",
    "kecil",
    "terang",
    "gelap",
    "bahasa",
    "indonesia",
    "inggris",
    "waktu",
    "tanggal",
    "jadwal",
    "pengingat",
    "catatan",
    "tugas",
    "kerja",
    "rumah",
    "kantor",
    "sekolah",
    "belajar",
    "main",
    "belanja",
    "bayar",
    "harga",
    "gratis",
    "diskon",
    "keranjang",
    "pesanan",
    "alamat",
    "telepon",
    "surel",
    "nama",
    "umur",
    "kota",
    "negara",
    "jalan",
    "nomor",
    "kode",
    "aman",
    "privasi",
    "izin",
    "akses",
    "kamera",
    "mikrofon",
    "lokasi",
    "baterai",
    "memori",
    "penyimpanan",
    "aplikasi",
    "sistem",
    "perangkat",
    "layanan",
    "dukungan",
    "masalah",
    "laporan",
    "terima",
    "tolak",
    "setuju",
    "yakin",
    "lanjutkan",
    "ulangi",
    "coba",
    "lagi",
    "sekarang",
    "nanti",
    "besok",
    "kemarin",
    "hari",
    "minggu",
    "bulan",
    "tahun",
    "pagi",
    "siang",
    "malam",
];

/// Jarak Levenshtein per karakter.
pub fn levenshtein(a: &str, b: &str) -> usize {
    let a: Vec<char> = a.chars().collect();
    let b: Vec<char> = b.chars().collect();
    if a.is_empty() {
        return b.len();
    }
    if b.is_empty() {
        return a.len();
    }
    let mut prev: Vec<usize> = (0..=b.len()).collect();
    let mut curr = vec![0usize; b.len() + 1];
    for i in 1..=a.len() {
        curr[0] = i;
        for j in 1..=b.len() {
            let cost = if a[i - 1] == b[j - 1] { 0 } else { 1 };
            curr[j] = (prev[j] + 1).min(curr[j - 1] + 1).min(prev[j - 1] + cost);
        }
        std::mem::swap(&mut prev, &mut curr);
    }
    prev[b.len()]
}

/// Character Error Rate permille: Levenshtein / panjang acuan.
pub fn cer_permille(reference: &str, hypothesis: &str) -> u32 {
    let ref_len = reference.chars().count().max(1);
    ((levenshtein(reference, hypothesis) as u128 * 1000) / ref_len as u128) as u32
}

/// Koreksi satu kata OCR ke leksikon Indonesia bila tepat satu
/// kandidat berjarak sunting 1 dan keyakinan OCR rendah. Kata
/// yang sudah ada di leksikon, berkeyakinan tinggi, atau ambigu
/// (lebih dari satu kandidat) dibiarkan apa adanya.
pub fn correct_word_id(word: &str, score_milli: u16) -> String {
    if score_milli >= 900 || word.chars().count() < 4 {
        return word.to_string();
    }
    if !word.chars().all(|c| c.is_ascii_alphabetic()) {
        return word.to_string();
    }
    let lower = word.to_lowercase();
    if LEXICON_ID.contains(&lower.as_str()) {
        return word.to_string();
    }
    let mut found: Option<&str> = None;
    for candidate in LEXICON_ID {
        if levenshtein(&lower, candidate) == 1 {
            if found.is_some() {
                return word.to_string();
            }
            found = Some(candidate);
        }
    }
    match found {
        Some(fixed) => {
            if word.chars().next().is_some_and(|c| c.is_ascii_uppercase()) {
                let mut chars = fixed.chars();
                match chars.next() {
                    Some(first) => first.to_ascii_uppercase().to_string() + chars.as_str(),
                    None => fixed.to_string(),
                }
            } else {
                fixed.to_string()
            }
        }
        None => word.to_string(),
    }
}

/// Normalisasi bitmap tinta (bbox) ke grid 10x14 nearest.
fn normalize_bitmap(mask: &[bool], w: u32, h: u32) -> [bool; 140] {
    let mut out = [false; 140];
    if w == 0 || h == 0 || mask.len() != w as usize * h as usize {
        return out;
    }
    for oy in 0..14usize {
        let sy = ((oy * 2 + 1) * h as usize) / 28;
        for ox in 0..10usize {
            let sx = ((ox * 2 + 1) * w as usize) / 20;
            out[oy * 10 + ox] = mask[sy.min(h as usize - 1) * w as usize + sx.min(w as usize - 1)];
        }
    }
    out
}

struct TemplateGlyph {
    ch: char,
    bitmap: [bool; 140],
    aspect_milli: u32,
    ink_top: u32,
    ink_bottom: u32,
}

fn templates() -> Vec<TemplateGlyph> {
    let mut out = Vec::new();
    for (ch, rows) in GLYPHS {
        if *ch == ' ' {
            continue;
        }
        let mut min_x = 5u32;
        let mut min_y = 9u32;
        let mut max_x = 0u32;
        let mut max_y = 0u32;
        let mut any = false;
        for (y, row) in rows.iter().enumerate() {
            for (x, byte) in row.bytes().enumerate() {
                if byte == b'#' {
                    any = true;
                    min_x = min_x.min(x as u32);
                    min_y = min_y.min(y as u32);
                    max_x = max_x.max(x as u32);
                    max_y = max_y.max(y as u32);
                }
            }
        }
        if !any {
            continue;
        }
        let w = max_x - min_x + 1;
        let h = max_y - min_y + 1;
        let mut mask = vec![false; (w * h) as usize];
        for y in min_y..=max_y {
            for x in min_x..=max_x {
                if rows[y as usize].as_bytes()[x as usize] == b'#' {
                    mask[((y - min_y) * w + (x - min_x)) as usize] = true;
                }
            }
        }
        out.push(TemplateGlyph {
            ch: *ch,
            bitmap: normalize_bitmap(&mask, w, h),
            aspect_milli: w * 1000 / h,
            ink_top: min_y,
            ink_bottom: max_y + 1,
        });
    }
    out
}

/// Satu gugus tinta yang dianggap satu karakter (komponen yang
/// bertumpuk sumbu-x digabung: titik i/j, :, ;, !, ?, =, %).
#[derive(Clone)]
struct CharCluster {
    rect: Rect2,
    mask: Vec<bool>,
    area: u32,
}

fn merge_clusters(mut clusters: Vec<CharCluster>) -> Vec<CharCluster> {
    clusters.sort_by_key(|c| (c.rect.x, c.rect.y));
    let mut merged: Vec<CharCluster> = Vec::new();
    for cluster in clusters {
        let mut placed = false;
        for existing in merged.iter_mut() {
            let x_overlap = existing
                .rect
                .intersection(Rect2 {
                    x: cluster.rect.x,
                    y: existing.rect.y,
                    w: cluster.rect.w,
                    h: existing.rect.h,
                })
                .is_some();
            let y_gap = if cluster.rect.y >= existing.rect.bottom() as i32 {
                cluster.rect.y - existing.rect.bottom() as i32
            } else if existing.rect.y >= cluster.rect.bottom() as i32 {
                existing.rect.y - cluster.rect.bottom() as i32
            } else {
                0
            };
            let combined_w = existing.rect.union(cluster.rect).w;
            let max_w = existing.rect.w.max(cluster.rect.w);
            if x_overlap
                && y_gap <= existing.rect.h.max(cluster.rect.h) as i32
                && combined_w <= max_w + max_w / 2
            {
                let union = existing.rect.union(cluster.rect);
                let mut mask = vec![false; union.w as usize * union.h as usize];
                for (src_rect, src_mask) in [
                    (&existing.rect, &existing.mask),
                    (&cluster.rect, &cluster.mask),
                ] {
                    for y in 0..src_rect.h {
                        for x in 0..src_rect.w {
                            if src_mask[(y * src_rect.w + x) as usize] {
                                let lx = (src_rect.x + x as i32 - union.x) as usize;
                                let ly = (src_rect.y + y as i32 - union.y) as usize;
                                mask[ly * union.w as usize + lx] = true;
                            }
                        }
                    }
                }
                existing.area += cluster.area;
                existing.rect = union;
                existing.mask = mask;
                placed = true;
                break;
            }
        }
        if !placed {
            merged.push(cluster);
        }
    }
    merged
}

/// OCR templat 5x9 atas gambar: segmentasi komponen, baris,
/// kata, pencocokan bitmap ternormalisasi + aspek + posisi
/// vertikal relatif baris (membedakan . , : ; ' - _ dan
/// huruf kecil dari kapital).
pub fn recognize_text2(image: &RgbaImage) -> OcrResult2 {
    let empty = OcrResult2 {
        text: String::new(),
        words: Vec::new(),
        score_milli: 0,
    };
    if image.width == 0 || image.height == 0 {
        return empty;
    }
    let mask = ink_mask(image);
    let ink_count = mask.iter().filter(|&&v| v).count();
    if ink_count == 0 || ink_count * 2 > mask.len() {
        return empty;
    }
    let components = connected_components(&mask, image.width, image.height);
    // Buang bintik derau 1-2 piksel dan komponen raksasa
    // (bingkai jendela/panel bukan karakter).
    let clusters: Vec<CharCluster> = components
        .into_iter()
        .filter(|c| {
            let fill_permille = u64::from(c.area) * 1000 / c.rect.area().max(1);
            // Bingkai tombol/panel berongga bukan karakter dan
            // tidak boleh menelan teks di dalamnya saat merge.
            let is_frame = c.rect.w > 40 && c.rect.h > 24 && fill_permille < 150;
            !(c.area <= 2 && c.rect.w <= 2 && c.rect.h <= 2)
                && !is_frame
                && c.rect.w <= 80
                && c.rect.h <= 128
                && c.rect.w <= image.width / 2 + 8
                && c.rect.h <= image.height / 2 + 8
        })
        .map(|c| CharCluster {
            rect: c.rect,
            mask: c.mask,
            area: c.area,
        })
        .collect();
    if clusters.is_empty() {
        return empty;
    }
    let clusters = merge_clusters(clusters);
    // Kelompokkan ke baris berdasarkan tumpang-tindih vertikal.
    let mut sorted = clusters;
    sorted.sort_by_key(|c| (c.rect.y, c.rect.x));
    let mut lines: Vec<Vec<CharCluster>> = Vec::new();
    for cluster in sorted {
        let mut placed = false;
        for line in lines.iter_mut() {
            let top = line.iter().map(|c| c.rect.y).min().unwrap_or(0);
            let bottom = line
                .iter()
                .map(|c| c.rect.bottom() as i32)
                .max()
                .unwrap_or(0);
            let overlap = (cluster.rect.bottom() as i32).min(bottom) - cluster.rect.y.max(top);
            let min_h = cluster.rect.h.min((bottom - top).max(1) as u32) as i32;
            if overlap * 3 >= min_h {
                line.push(cluster.clone());
                placed = true;
                break;
            }
        }
        if !placed {
            lines.push(vec![cluster]);
        }
    }
    lines.sort_by_key(|line| line.iter().map(|c| c.rect.y).min().unwrap_or(0));
    let templates = templates();
    let mut words: Vec<OcrWord> = Vec::new();
    let mut score_sum = 0u64;
    let mut char_count = 0usize;
    for line in &mut lines {
        line.sort_by_key(|c| c.rect.x);
        let line_top = line.iter().map(|c| c.rect.y).min().unwrap_or(0);
        let line_bottom = line
            .iter()
            .map(|c| c.rect.bottom() as i32)
            .max()
            .unwrap_or(0);
        let line_h = (line_bottom - line_top).max(1) as u32;
        let mut widths: Vec<u32> = line.iter().map(|c| c.rect.w).collect();
        widths.sort_unstable();
        let median_w = widths[widths.len() / 2].max(1);
        let space_gap = ((line_h / 3).max(median_w * 4 / 5)).max(3) as i32;
        // Skala dari jarak antar-klaster (advance 6 sel): bila
        // baris teramati setinggi kapital (7 dari 9 baris sel,
        // tanpa descender), posisi template dipetakan 9/7 agar
        // '-' (tengah) tidak terbaca '_' (dasar) dan sebaliknya.
        let pos_factor: f64 = {
            let mut diffs: Vec<i32> = line
                .windows(2)
                .map(|pair| pair[1].rect.x - pair[0].rect.x)
                .filter(|d| *d > 0)
                .collect();
            diffs.sort_unstable();
            let scale_est = diffs
                .get(diffs.len() / 2)
                .map(|d| f64::from(*d) / 6.0)
                .filter(|v| *v >= 0.5)
                .unwrap_or(f64::from(line_h) / 7.0);
            let rows_est = f64::from(line_h) / scale_est;
            if (6.5..=7.5).contains(&rows_est) {
                9.0 / 7.0
            } else {
                1.0
            }
        };
        let mut current = String::new();
        let mut current_rect: Option<Rect2> = None;
        let mut current_score = 0u64;
        let mut current_chars = 0usize;
        let mut prev_right: Option<i32> = None;
        let flush = |words: &mut Vec<OcrWord>,
                     text: &mut String,
                     rect: &mut Option<Rect2>,
                     score: &mut u64,
                     chars: &mut usize| {
            if !text.is_empty() {
                let avg = if *chars > 0 {
                    (*score / *chars as u64).min(1000) as u16
                } else {
                    0
                };
                let fixed = correct_word_id(text, avg);
                words.push(OcrWord {
                    text: fixed,
                    rect: rect.unwrap_or(Rect2 {
                        x: 0,
                        y: 0,
                        w: 1,
                        h: 1,
                    }),
                    score_milli: avg,
                });
                text.clear();
                *rect = None;
                *score = 0;
                *chars = 0;
            }
        };
        for cluster in line.iter() {
            if let Some(right) = prev_right {
                if cluster.rect.x - right > space_gap {
                    flush(
                        &mut words,
                        &mut current,
                        &mut current_rect,
                        &mut current_score,
                        &mut current_chars,
                    );
                }
            }
            let bitmap = normalize_bitmap(&cluster.mask, cluster.rect.w, cluster.rect.h);
            let aspect = cluster.rect.w * 1000 / cluster.rect.h.max(1);
            let rel_top = ((cluster.rect.y - line_top).max(0) as u32 * 1000) / line_h;
            let rel_bottom =
                ((cluster.rect.bottom() as i32 - line_top).max(0) as u32 * 1000) / line_h;
            let mut best: Option<(char, u32)> = None;
            for template in &templates {
                let hamming = bitmap
                    .iter()
                    .zip(template.bitmap.iter())
                    .filter(|(a, b)| a != b)
                    .count() as u32;
                let hamming_permille = hamming * 1000 / 140;
                let aspect_diff = aspect.abs_diff(template.aspect_milli).min(1000);
                // Posisi template dalam sel 9 baris dipetakan ke
                // baris teramati; baris kapital murni (7/9 sel)
                // digeser agar dasar sejajar.
                let t_top =
                    ((template.ink_top * 1000 / GLYPH_H) as f64 * pos_factor).min(1000.0) as u32;
                let t_bottom =
                    ((template.ink_bottom * 1000 / GLYPH_H) as f64 * pos_factor).min(1000.0) as u32;
                let pos_diff = (rel_top.abs_diff(t_top) + rel_bottom.abs_diff(t_bottom)) / 2;
                let penalty = hamming_permille * 55 / 100
                    + aspect_diff * 15 / 100
                    + pos_diff.min(1000) * 30 / 100;
                let score = 1000u32.saturating_sub(penalty);
                if best.is_none_or(|(_, s)| score > s) {
                    best = Some((template.ch, score));
                }
            }
            let (ch, score) = best.unwrap_or(('?', 0));
            current.push(ch);
            current_rect = Some(match current_rect {
                Some(r) => r.union(cluster.rect),
                None => cluster.rect,
            });
            current_score += u64::from(score);
            current_chars += 1;
            score_sum += u64::from(score);
            char_count += 1;
            prev_right = Some(cluster.rect.right() as i32);
        }
        flush(
            &mut words,
            &mut current,
            &mut current_rect,
            &mut current_score,
            &mut current_chars,
        );
    }
    // Susun teks dari kata per baris (kata sudah urut baris).
    let mut text = String::new();
    let mut last_bottom: Option<i32> = None;
    for word in &words {
        if let Some(bottom) = last_bottom {
            if word.rect.y >= bottom {
                text.push('\n');
            } else {
                text.push(' ');
            }
        }
        text.push_str(&word.text);
        last_bottom = Some(word.rect.bottom() as i32);
    }
    OcrResult2 {
        text,
        words,
        score_milli: if char_count > 0 {
            (score_sum / char_count as u64).min(1000) as u16
        } else {
            0
        },
    }
}

// ---------------------------------------------------------------------
// Tesseract TSV: parser + sidecar opsional
// ---------------------------------------------------------------------

#[derive(Debug, Clone, PartialEq)]
pub struct TsvWord {
    pub text: String,
    pub rect: Rect2,
    pub conf_milli: u16,
    pub block: u32,
    pub paragraph: u32,
    pub line: u32,
}

/// Parse output `tesseract ... tsv`: kolom dicari dari header,
/// hanya baris level 5 (kata) dengan conf >= 0 dan teks tak
/// kosong. Baris rusak dilewati, bukan panik.
pub fn parse_tesseract_tsv(tsv: &str) -> Vec<TsvWord> {
    let mut lines = tsv.lines();
    let Some(header) = lines.next() else {
        return Vec::new();
    };
    let columns: Vec<&str> = header.split('\t').map(|c| c.trim()).collect();
    let find = |name: &str| columns.iter().position(|c| *c == name);
    let (
        Some(level_i),
        Some(left_i),
        Some(top_i),
        Some(width_i),
        Some(height_i),
        Some(conf_i),
        Some(text_i),
    ) = (
        find("level"),
        find("left"),
        find("top"),
        find("width"),
        find("height"),
        find("conf"),
        find("text"),
    )
    else {
        return Vec::new();
    };
    let block_i = find("block_num");
    let par_i = find("par_num");
    let line_i = find("line_num");
    let parse_u32 = |fields: &[&str], at: Option<usize>| -> u32 {
        at.and_then(|i| fields.get(i))
            .and_then(|v| v.trim().parse::<u32>().ok())
            .unwrap_or(0)
    };
    let mut words = Vec::new();
    for line in lines.take(MAX_TSV_ROWS) {
        if line.trim().is_empty() {
            continue;
        }
        let fields: Vec<&str> = line.split('\t').collect();
        let get = |at: usize| fields.get(at).copied().unwrap_or("").trim();
        if get(level_i) != "5" {
            continue;
        }
        let text = if text_i + 1 < fields.len() {
            fields[text_i..].join("\t").trim().to_string()
        } else {
            get(text_i).to_string()
        };
        if text.is_empty() {
            continue;
        }
        let conf: f32 = match get(conf_i).parse() {
            Ok(v) => v,
            Err(_) => continue,
        };
        if !(0.0..=100.0).contains(&conf) {
            continue;
        }
        let (Ok(left), Ok(top), Ok(width), Ok(height)) = (
            get(left_i).parse::<i32>(),
            get(top_i).parse::<i32>(),
            get(width_i).parse::<u32>(),
            get(height_i).parse::<u32>(),
        ) else {
            continue;
        };
        let Some(rect) = Rect2::new(left, top, width, height) else {
            continue;
        };
        words.push(TsvWord {
            text: text.chars().take(256).collect(),
            rect,
            conf_milli: (conf * 10.0).round().clamp(0.0, 1000.0) as u16,
            block: parse_u32(&fields, block_i),
            paragraph: parse_u32(&fields, par_i),
            line: parse_u32(&fields, line_i),
        });
    }
    words
}

/// Batas byte stdout Tesseract yang dibaca ke memori.
pub const MAX_TESSERACT_STDOUT_BYTES: usize = 8 * 1024 * 1024;

/// Apakah path program sidecar boleh dijalankan: wajib absolut,
/// berkas biasa yang bisa dieksekusi, dan (Unix) folder induknya
/// tidak world-writable. PATH mentah tidak pernah dipercaya
/// begitu saja: direktori relatif atau yang bisa ditulis siapa
/// pun bisa menyisipkan binary palsu.
pub fn validated_program_path(path: &std::path::Path) -> bool {
    if !path.is_absolute() || !path.is_file() {
        return false;
    }
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        let executable = std::fs::metadata(path)
            .map(|meta| meta.permissions().mode() & 0o111 != 0)
            .unwrap_or(false);
        if !executable {
            return false;
        }
        if let Some(parent) = path.parent() {
            let world_writable = std::fs::metadata(parent)
                .map(|meta| meta.permissions().mode() & 0o002 != 0)
                .unwrap_or(true);
            if world_writable {
                return false;
            }
        }
    }
    true
}

/// Cari binary Tesseract yang tervalidasi: override terdaftar
/// `SEMAR_TESSERACT_PATH` (wajib absolut dan lolos
/// [`validated_program_path`]), lokasi baku sistem, lalu entri
/// PATH yang absolut dan tidak world-writable. `None` bila tidak
/// ada yang lolos — pemanggil melaporkan sidecar tidak tersedia,
/// bukan menjalankan nama mentah dari PATH.
pub fn resolve_tesseract_program() -> Option<std::path::PathBuf> {
    if let Some(registered) = std::env::var_os("SEMAR_TESSERACT_PATH") {
        let path = std::path::PathBuf::from(registered);
        return validated_program_path(&path).then_some(path);
    }
    #[cfg(windows)]
    let (file_name, standard): (&str, &[&str]) = (
        "tesseract.exe",
        &[
            "C:\\Program Files\\Tesseract-OCR\\tesseract.exe",
            "C:\\Program Files (x86)\\Tesseract-OCR\\tesseract.exe",
        ],
    );
    #[cfg(not(windows))]
    let (file_name, standard): (&str, &[&str]) = (
        "tesseract",
        &[
            "/usr/bin/tesseract",
            "/usr/local/bin/tesseract",
            "/opt/homebrew/bin/tesseract",
        ],
    );
    for candidate in standard {
        let path = std::path::PathBuf::from(candidate);
        if validated_program_path(&path) {
            return Some(path);
        }
    }
    let path_var = std::env::var_os("PATH")?;
    for dir in std::env::split_paths(&path_var) {
        if !dir.is_absolute() {
            continue;
        }
        let candidate = dir.join(file_name);
        if validated_program_path(&candidate) {
            return Some(candidate);
        }
    }
    None
}

/// Jalankan sidecar Tesseract tervalidasi (lihat
/// [`resolve_tesseract_program`]): PNG lewat stdin, TSV lewat
/// stdout yang dibatasi [`MAX_TESSERACT_STDOUT_BYTES`], bahasa
/// `ind` (jatuh ke `eng` tidak dilakukan diam-diam; galat
/// diteruskan jujur). Timeout keras dengan kill; tidak ada
/// binary tervalidasi = [`Visual2Error::SidecarUnavailable`].
pub fn run_tesseract_tsv(
    png_bytes: &[u8],
    language: &str,
    timeout_ms: u64,
) -> Result<Vec<TsvWord>, Visual2Error> {
    use std::io::{Read, Write};
    use std::process::{Command, Stdio};
    use std::time::{Duration, Instant};
    if language.is_empty()
        || language.len() > 16
        || !language
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || c == '+' || c == '_')
    {
        return Err(Visual2Error::SidecarUnavailable(
            "kode bahasa tidak sah".into(),
        ));
    }
    let Some(program) = resolve_tesseract_program() else {
        return Err(Visual2Error::SidecarUnavailable(
            "tesseract tervalidasi tidak ditemukan".into(),
        ));
    };
    let mut child = Command::new(&program)
        .args(["stdin", "stdout", "-l", language, "tsv"])
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .spawn()
        .map_err(|e| Visual2Error::SidecarUnavailable(format!("tesseract tidak jalan: {e}")))?;
    let mut stdin = child.stdin.take();
    let input = png_bytes.to_vec();
    let writer = std::thread::spawn(move || {
        if let Some(mut pipe) = stdin.take() {
            let _ = pipe.write_all(&input);
        }
    });
    let mut stdout = child.stdout.take();
    let reader = std::thread::spawn(move || {
        let mut buf = Vec::new();
        if let Some(mut pipe) = stdout.take() {
            // Memori dibatasi take 8 MiB; sisanya dibuang ke sink
            // agar anak tidak macet di pipa penuh sebelum timeout.
            let _ = pipe
                .by_ref()
                .take(MAX_TESSERACT_STDOUT_BYTES as u64)
                .read_to_end(&mut buf);
            let _ = std::io::copy(&mut pipe, &mut std::io::sink());
        }
        buf
    });
    let deadline = Instant::now() + Duration::from_millis(timeout_ms.max(1));
    let status = loop {
        match child.try_wait() {
            Ok(Some(status)) => break status,
            Ok(None) => {
                if Instant::now() >= deadline {
                    let _ = child.kill();
                    let _ = child.wait();
                    let _ = writer.join();
                    let _ = reader.join();
                    return Err(Visual2Error::SidecarUnavailable(format!(
                        "tesseract melewati timeout {timeout_ms} ms"
                    )));
                }
                std::thread::sleep(Duration::from_millis(5));
            }
            Err(e) => {
                return Err(Visual2Error::SidecarUnavailable(format!(
                    "menunggu tesseract gagal: {e}"
                )))
            }
        }
    };
    let _ = writer.join();
    let output = reader.join().unwrap_or_default();
    if !status.success() {
        return Err(Visual2Error::SidecarUnavailable(format!(
            "tesseract keluar dengan status {status}"
        )));
    }
    Ok(parse_tesseract_tsv(&String::from_utf8_lossy(&output)))
}

// ---------------------------------------------------------------------
// Kandidat, blob ikon, fusi NMS, Set-of-Marks
// ---------------------------------------------------------------------

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CandidateSource {
    /// Pohon aksesibilitas (UIA/AT-SPI) dari koordinator.
    Structural,
    /// Kotak kata OCR (templat lokal atau Tesseract TSV).
    Ocr,
    /// Blob ikon connected-components dari piksel.
    Blob,
}

impl CandidateSource {
    pub fn bit(self) -> u8 {
        match self {
            CandidateSource::Structural => 1,
            CandidateSource::Ocr => 2,
            CandidateSource::Blob => 4,
        }
    }
    fn priority(self) -> u32 {
        match self {
            CandidateSource::Structural => 30,
            CandidateSource::Ocr => 20,
            CandidateSource::Blob => 10,
        }
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct Candidate2 {
    pub rect: Rect2,
    pub label: String,
    pub score_milli: u16,
    pub source: CandidateSource,
}

impl Candidate2 {
    pub fn structural(rect: Rect2, label: impl Into<String>, score_milli: u16) -> Self {
        Self {
            rect,
            label: label.into(),
            score_milli: score_milli.min(1000),
            source: CandidateSource::Structural,
        }
    }
    pub fn ocr(rect: Rect2, label: impl Into<String>, score_milli: u16) -> Self {
        Self {
            rect,
            label: label.into(),
            score_milli: score_milli.min(1000),
            source: CandidateSource::Ocr,
        }
    }
    pub fn blob(rect: Rect2, score_milli: u16) -> Self {
        Self {
            rect,
            label: String::new(),
            score_milli: score_milli.min(1000),
            source: CandidateSource::Blob,
        }
    }
}

/// Kandidat dari kata OCR templat lokal; kata sebaris yang
/// berdekatan digabung menjadi frasa label (tombol dua kata),
/// kata berjauhan (kolom/tombol lain) tetap terpisah.
pub fn candidates_from_ocr(words: &[OcrWord]) -> Vec<Candidate2> {
    let mut sorted: Vec<&OcrWord> = words.iter().collect();
    sorted.sort_by_key(|w| (w.rect.y, w.rect.x));
    let mut out: Vec<Candidate2> = Vec::new();
    for word in sorted {
        let merge = out.last().is_some_and(|prev: &Candidate2| {
            let gap = word.rect.x - prev.rect.right() as i32;
            let same_line =
                word.rect.y < prev.rect.bottom() as i32 && prev.rect.y < word.rect.bottom() as i32;
            same_line && gap >= 0 && gap <= (prev.rect.h.max(word.rect.h) as i32) * 3 / 2
        });
        if merge {
            let prev = out.last_mut().expect("last ada");
            prev.label.push(' ');
            prev.label.push_str(&word.text);
            prev.rect = prev.rect.union(word.rect);
            prev.score_milli = prev.score_milli.min(word.score_milli);
        } else {
            out.push(Candidate2::ocr(
                word.rect,
                word.text.clone(),
                word.score_milli,
            ));
        }
    }
    out
}

/// Kandidat dari kata TSV Tesseract; kata sebaris yang
/// berdekatan digabung menjadi frasa label (tombol dua kata).
pub fn candidates_from_tsv(words: &[TsvWord]) -> Vec<Candidate2> {
    let mut sorted: Vec<&TsvWord> = words.iter().collect();
    sorted.sort_by_key(|w| (w.block, w.paragraph, w.line, w.rect.x));
    let mut out: Vec<Candidate2> = Vec::new();
    for word in sorted {
        let merge = out.last().is_some_and(|prev: &Candidate2| {
            let gap = word.rect.x - prev.rect.right() as i32;
            let same_line =
                word.rect.y < prev.rect.bottom() as i32 && prev.rect.y < word.rect.bottom() as i32;
            same_line && gap >= 0 && gap <= (prev.rect.h.max(word.rect.h) as i32)
        });
        if merge {
            let prev = out.last_mut().expect("last ada");
            prev.label.push(' ');
            prev.label.push_str(&word.text);
            prev.rect = prev.rect.union(word.rect);
            prev.score_milli = prev.score_milli.min(word.conf_milli);
        } else {
            out.push(Candidate2::ocr(
                word.rect,
                word.text.clone(),
                word.conf_milli,
            ));
        }
    }
    out
}

/// Deteksi blob ikon/kontrol visual-saja: komponen tinta
/// minoritas berukuran ikon (bukan glyph teks, bukan panel
/// raksasa), komponen berdekatan digabung. Bingkai tombol
/// (cincin persegi) ikut tertangkap sebagai rect-nya.
pub fn detect_blobs(image: &RgbaImage) -> Vec<Candidate2> {
    if image.width == 0 || image.height == 0 {
        return Vec::new();
    }
    let mask = ink_mask(image);
    let ink = mask.iter().filter(|&&v| v).count();
    if ink == 0 || ink * 2 > mask.len() {
        return Vec::new();
    }
    let components = connected_components(&mask, image.width, image.height);
    let image_area = u64::from(image.width) * u64::from(image.height);
    let mut rects: Vec<(Rect2, u32)> = components
        .into_iter()
        .filter(|c| {
            let (w, h) = (c.rect.w, c.rect.h);
            let fill_permille = u64::from(c.area) * 1000 / c.rect.area().max(1);
            w >= 12
                && h >= 12
                && w <= 384
                && h <= 384
                && c.area >= 40
                && fill_permille >= 60
                && c.rect.area() * 5 <= image_area * 3
        })
        .map(|c| (c.rect, c.area))
        .collect();
    // Gabung komponen ikon yang berdekatan (jarak <= 4 piksel).
    let mut merged: Vec<(Rect2, u32)> = Vec::new();
    rects.sort_by_key(|(r, _)| (r.y, r.x));
    for (rect, area) in rects {
        let mut placed = false;
        for (existing, existing_area) in merged.iter_mut() {
            if existing.expanded(4, 4).intersection(rect).is_some() {
                *existing = existing.union(rect);
                *existing_area += area;
                placed = true;
                break;
            }
        }
        if !placed {
            merged.push((rect, area));
        }
    }
    merged
        .into_iter()
        .take(MAX_CANDIDATES)
        .map(|(rect, area)| {
            let fill = (u64::from(area) * 1000 / rect.area().max(1)).min(1000) as u32;
            // Blob padat sedang paling mirip ikon; cincin bingkai
            // (fill rendah) tetap kandidat tetapi skor lebih kecil.
            let score = if fill >= 250 {
                780
            } else if fill >= 120 {
                680
            } else {
                580
            };
            Candidate2::blob(rect, score)
        })
        .collect()
}

#[derive(Debug, Clone, Copy)]
pub struct FuseConfig {
    /// Ambang IoU permille untuk menekan duplikat.
    pub iou_threshold_permille: u32,
    /// Ambang containment permille untuk menekan duplikat.
    pub containment_threshold_permille: u32,
    pub max_marks: usize,
}
impl Default for FuseConfig {
    fn default() -> Self {
        Self {
            iou_threshold_permille: 550,
            containment_threshold_permille: 850,
            max_marks: MAX_MARKS,
        }
    }
}

/// Tanda Set-of-Marks bernomor hasil fusi.
#[derive(Debug, Clone, PartialEq)]
pub struct Mark {
    /// Nomor 1-based yang digambar dan dijawab bridge.
    pub id: u32,
    pub rect: Rect2,
    /// Koordinat ternormalisasi 0..=1000 (x0,y0,x1,y1).
    pub normalized: (u32, u32, u32, u32),
    pub label: String,
    /// Rect label OCR di dalam rect (titik klik aman), bila ada.
    pub label_rect: Option<Rect2>,
    pub score_milli: u16,
    /// Bitmask sumber yang menyumbang (lihat CandidateSource::bit).
    pub sources: u8,
}

fn normalize_label(label: &str) -> String {
    label
        .chars()
        .map(|c| {
            if c.is_alphanumeric() {
                c.to_lowercase().next().unwrap_or(c)
            } else {
                ' '
            }
        })
        .collect::<String>()
        .split_whitespace()
        .collect::<Vec<_>>()
        .join(" ")
}

/// Fusi struktural ∪ OCR ∪ blob dengan NMS IoU+containment.
/// Duplikat ditekan dan menyumbang label/sumber/skor ke
/// pemenang; anak valid di dalam induk (label berbeda, rasio
/// luas kecil) dipertahankan. Hasil diurutkan urutan baca lalu
/// dinomori 1.. — nomor stabil untuk satu snapshot gambar.
pub fn fuse_candidates(
    candidates: Vec<Candidate2>,
    image_width: u32,
    image_height: u32,
    config: &FuseConfig,
) -> Vec<Mark> {
    let bounds = Rect2 {
        x: 0,
        y: 0,
        w: image_width.max(1),
        h: image_height.max(1),
    };
    let mut pool: Vec<Candidate2> = candidates
        .into_iter()
        .take(MAX_CANDIDATES)
        .filter_map(|mut c| {
            c.rect = c.rect.intersection(bounds)?;
            c.score_milli = c.score_milli.min(1000);
            Some(c)
        })
        .collect();
    // Urut kekuatan: skor + prioritas sumber, label terisi menang.
    pool.sort_by(|a, b| {
        let key = |c: &Candidate2| {
            u32::from(c.score_milli)
                + c.source.priority()
                + if c.label.trim().is_empty() { 0 } else { 15 }
        };
        key(b)
            .cmp(&key(a))
            .then(a.rect.y.cmp(&b.rect.y))
            .then(a.rect.x.cmp(&b.rect.x))
    });
    #[derive(Clone)]
    struct Kept {
        rect: Rect2,
        label: String,
        label_rect: Option<Rect2>,
        score_milli: u16,
        sources: u8,
    }
    let mut kept: Vec<Kept> = Vec::new();
    for cand in pool {
        let mut duplicate_of: Option<usize> = None;
        for (i, existing) in kept.iter().enumerate() {
            let iou = cand.rect.iou_permille(existing.rect);
            let containment = cand.rect.containment_permille(existing.rect);
            if iou < config.iou_threshold_permille
                && containment < config.containment_threshold_permille
            {
                continue;
            }
            // Anak valid: jauh lebih kecil dan labelnya berbeda
            // nyata dari induk -> pertahankan sebagai tanda
            // sendiri (tombol di dalam panel, ikon di toolbar).
            let smaller = cand.rect.area().min(existing.rect.area());
            let larger = cand.rect.area().max(existing.rect.area()).max(1);
            let area_ratio_permille = smaller * 1000 / larger;
            let cand_label = normalize_label(&cand.label);
            let kept_label = normalize_label(&existing.label);
            let labels_differ = !cand_label.is_empty()
                && !kept_label.is_empty()
                && cand_label != kept_label
                && !kept_label.contains(&cand_label)
                && !cand_label.contains(&kept_label);
            if containment >= config.containment_threshold_permille
                && iou < config.iou_threshold_permille
                && area_ratio_permille < 450
                && labels_differ
            {
                continue;
            }
            duplicate_of = Some(i);
            break;
        }
        match duplicate_of {
            Some(i) => {
                let existing = &mut kept[i];
                existing.sources |= cand.source.bit();
                existing.score_milli = existing
                    .score_milli
                    .saturating_add(25)
                    .min(1000)
                    .max(cand.score_milli.min(975));
                if existing.label.trim().is_empty() && !cand.label.trim().is_empty() {
                    existing.label = cand.label.clone();
                    if cand.source == CandidateSource::Ocr {
                        existing.label_rect = Some(cand.rect);
                    }
                } else if cand.source == CandidateSource::Ocr
                    && existing.label_rect.is_none()
                    && normalize_label(&cand.label) == normalize_label(&existing.label)
                {
                    existing.label_rect = Some(cand.rect);
                }
                // Rect pemenang diperluas ke union bila duplikat
                // struktural lebih besar (kotak kontrol penuh).
                if cand.source == CandidateSource::Structural
                    && cand.rect.area() > existing.rect.area()
                {
                    existing.rect = cand.rect;
                }
            }
            None => {
                if kept.len() < config.max_marks.max(1) {
                    kept.push(Kept {
                        label_rect: if cand.source == CandidateSource::Ocr
                            && !cand.label.trim().is_empty()
                        {
                            Some(cand.rect)
                        } else {
                            None
                        },
                        rect: cand.rect,
                        label: cand.label,
                        score_milli: cand.score_milli,
                        sources: cand.source.bit(),
                    });
                }
            }
        }
    }
    // Urutan baca: pita baris setinggi median, lalu x.
    let mut heights: Vec<u32> = kept.iter().map(|k| k.rect.h).collect();
    heights.sort_unstable();
    let band = heights.get(heights.len() / 2).copied().unwrap_or(16).max(8) as i32;
    kept.sort_by_key(|k| (k.rect.y.div_euclid(band), k.rect.x, k.rect.y));
    kept.into_iter()
        .enumerate()
        .map(|(i, k)| Mark {
            id: i as u32 + 1,
            normalized: k.rect.normalized_1000(image_width, image_height),
            rect: k.rect,
            label: k.label,
            label_rect: k.label_rect,
            score_milli: k.score_milli,
            sources: k.sources,
        })
        .collect()
}

/// Gambar Set-of-Marks: salinan gambar + bingkai merah dan
/// label nomor `[n]` di pojok kiri atas tiap tanda.
pub fn draw_marks(image: &RgbaImage, marks: &[Mark]) -> RgbaImage {
    let mut out = image.clone();
    let red = [230, 25, 25, 255];
    for mark in marks.iter().take(MAX_MARKS) {
        out.draw_rect_border(mark.rect, 2, red);
        let label = format!("[{}]", mark.id);
        let scale = 2u32;
        let label_w = (label.chars().count() as u32 * GLYPH_ADVANCE) * scale;
        let label_h = GLYPH_H * scale;
        let lx = mark
            .rect
            .x
            .clamp(0, (image.width as i32 - label_w as i32).max(0));
        let ly = (mark.rect.y - label_h as i32).max(0);
        out.fill_rect(
            Rect2 {
                x: lx,
                y: ly,
                w: label_w,
                h: label_h,
            },
            red,
        );
        draw_text(&mut out, lx, ly, &label, scale, [255, 255, 255, 255]);
    }
    out
}

/// Token negasi: jumlahnya di query dan label wajib sama persis.
/// "Simpan" tidak boleh cocok dengan "Jangan simpan", dan query
/// "tidak simpan" tidak boleh cocok dengan label "Simpan" —
/// beda jumlah negasi berarti beda maksud, skor 0.
const NEGATION_TOKENS: &[&str] = &[
    "tidak", "bukan", "jangan", "tanpa", "not", "no", "never", "non",
];

fn negation_count(tokens: &[&str]) -> usize {
    tokens
        .iter()
        .filter(|token| NEGATION_TOKENS.contains(token))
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
    let duplicated_tail = long.len()
        == short.len() + short.chars().last().map_or(0, char::len_utf8)
        && long.starts_with(short)
        && long.chars().nth_back(0) == short.chars().last();
    !duplicated_tail
}

/// Ada pasangan token query/label yang satu adalah potongan kata
/// dari yang lain tanpa pernah sama persis: kecocokan semacam itu
/// tidak boleh menaikkan skor melewati ambang grounding.
fn has_fragment_token(q_tokens: &[&str], l_tokens: &[&str]) -> bool {
    q_tokens.iter().any(|q| {
        !l_tokens.contains(q)
            && l_tokens
                .iter()
                .any(|l| is_word_fragment(q, l) || is_word_fragment(l, q))
    })
}

/// Skor kecocokan query ke label (milli). Persis > token utuh >
/// mirip sunting. Potongan tengah kata tidak pernah cocok dan
/// beda jumlah negasi selalu 0.
pub fn label_match_milli(query: &str, label: &str) -> u16 {
    let q = normalize_label(query);
    let l = normalize_label(label);
    if q.is_empty() || l.is_empty() {
        return 0;
    }
    let q_tokens: Vec<&str> = q.split_whitespace().collect();
    let l_tokens: Vec<&str> = l.split_whitespace().collect();
    if negation_count(&q_tokens) != negation_count(&l_tokens) {
        return 0;
    }
    if q == l {
        return 1000;
    }
    if q_tokens.iter().all(|t| l_tokens.contains(t)) {
        // Label lebih pendek yang tetap memuat semua token
        // query lebih spesifik.
        let extra = l_tokens.len().saturating_sub(q_tokens.len()) as u32;
        return 920u16.saturating_sub((extra * 40).min(200) as u16);
    }
    if l_tokens.iter().all(|t| q_tokens.contains(t)) {
        // Query lebih panjang dari label, tetapi semua token
        // label utuh ada di query.
        return 800;
    }
    let distance = levenshtein(&q, &l);
    let longest = q.chars().count().max(l.chars().count()).max(1);
    let similarity = 1000usize.saturating_sub(distance * 1000 / longest);
    let score = (similarity * 3 / 4).min(1000);
    // Jarak sunting kecil tidak menyelamatkan potongan kata:
    // "simpan" vs "simpang" berjarak 1 tetapi kata yang berbeda.
    if has_fragment_token(&q_tokens, &l_tokens) {
        score.min(400) as u16
    } else {
        score as u16
    }
}

/// Ambang grounding untuk bertindak: di bawah ini query
/// dianggap tidak ditemukan (bukan ditebak) — ini yang menekan
/// false-action pada query tanpa target.
pub const GROUND_THRESHOLD_MILLI: u16 = 620;

/// Margin minimum kandidat terbaik atas kandidat kedua agar
/// grounding dianggap tidak ambigu (selaras ambang router).
pub const GROUND_MARGIN_MILLI: u16 = 120;

/// Pilih tanda terbaik untuk query label; `None` bila semua di
/// bawah ambang, atau bila kandidat kedua berjarak kurang dari
/// [`GROUND_MARGIN_MILLI`] dari yang terbaik (ambigu: dua label
/// nyaris sama cocoknya tidak boleh ditebak salah satu).
pub fn ground_query<'a>(marks: &'a [Mark], query: &str) -> Option<&'a Mark> {
    let mut best: Option<(&Mark, u16)> = None;
    let mut second_score: u16 = 0;
    for mark in marks {
        let score = label_match_milli(query, &mark.label);
        if score == 0 {
            continue;
        }
        let better = match best {
            None => true,
            Some((current, current_score)) => {
                score > current_score
                    || (score == current_score
                        && (mark.label.len() < current.label.len()
                            || (mark.label.len() == current.label.len()
                                && mark.score_milli > current.score_milli)))
            }
        };
        if better {
            if let Some((_, current_score)) = best {
                second_score = second_score.max(current_score);
            }
            best = Some((mark, score));
        } else {
            second_score = second_score.max(score);
        }
    }
    let (mark, score) = best?;
    if score < GROUND_THRESHOLD_MILLI || score.saturating_sub(second_score) < GROUND_MARGIN_MILLI {
        return None;
    }
    Some(mark)
}

// ---------------------------------------------------------------------
// Klik visual + verifikasi diff
// ---------------------------------------------------------------------

#[derive(Debug, Clone, PartialEq)]
pub struct ClickPlan {
    pub mark_id: u32,
    /// Titik klik koordinat gambar.
    pub image_x: i32,
    pub image_y: i32,
    /// Titik klik koordinat layar (origin gambar ditambahkan;
    /// bisa negatif pada monitor kiri/atas layar virtual).
    pub screen_x: i32,
    pub screen_y: i32,
    pub rect: Rect2,
}

/// Rencana klik pusat kotak tanda; bila ada label OCR di
/// dalamnya, pusat label dipakai (menghindari padding kosong).
pub fn plan_click(mark: &Mark, image: &RgbaImage) -> ClickPlan {
    let target = mark
        .label_rect
        .filter(|r| mark.rect.intersection(*r).is_some())
        .unwrap_or(mark.rect);
    let (cx, cy) = target.center();
    let cx = cx.clamp(0, image.width.saturating_sub(1) as i32);
    let cy = cy.clamp(0, image.height.saturating_sub(1) as i32);
    ClickPlan {
        mark_id: mark.id,
        image_x: cx,
        image_y: cy,
        screen_x: image.origin_x.saturating_add(cx),
        screen_y: image.origin_y.saturating_add(cy),
        rect: mark.rect,
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct DiffReport {
    /// Permille piksel ROI yang berubah nyata (>24 per kanal).
    pub changed_permille: u32,
    /// Rata-rata selisih absolut per kanal pada ROI (0..=255).
    pub mean_abs_diff: u32,
    pub changed: bool,
    pub roi: Rect2,
}

/// Bandingkan sebelum/sesudah pada ROI (rect diperluas 50%).
/// Animasi/hover kecil tidak dihitung berubah; perubahan kontrol
/// nyata (dialog terbuka, tombol berubah) lolos ambang
/// (`changed_permille >= 20` atau `mean_abs_diff >= 8`). Rect di
/// luar gambar atau dimensi sebelum/sesudah yang berbeda bukan
/// bukti perubahan: `changed = false` dengan ROI apa adanya,
/// bukan diam-diam membandingkan seluruh layar.
pub fn verify_diff(before: &RgbaImage, after: &RgbaImage, rect: Rect2) -> DiffReport {
    let bounds = Rect2 {
        x: 0,
        y: 0,
        w: before.width,
        h: before.height,
    };
    if before.width != after.width
        || before.height != after.height
        || rect.intersection(bounds).is_none()
    {
        return DiffReport {
            changed_permille: 0,
            mean_abs_diff: 0,
            changed: false,
            roi: rect,
        };
    }
    let roi = rect
        .expanded(rect.w / 2, rect.h / 2)
        .intersection(bounds)
        .unwrap_or(rect);
    let mut changed = 0u64;
    let mut total = 0u64;
    let mut diff_sum = 0u64;
    for y in roi.y..roi.y + roi.h as i32 {
        for x in roi.x..roi.x + roi.w as i32 {
            let (Some(a), Some(b)) = (
                before.pixel(x as u32, y as u32),
                after.pixel(x as u32, y as u32),
            ) else {
                continue;
            };
            total += 1;
            let mut max_diff = 0u32;
            for channel in 0..3 {
                let d = u32::from(a[channel].abs_diff(b[channel]));
                diff_sum += u64::from(d);
                max_diff = max_diff.max(d);
            }
            if max_diff > 24 {
                changed += 1;
            }
        }
    }
    let changed_permille = (changed * 1000).checked_div(total).unwrap_or(0) as u32;
    let mean_abs_diff = if total > 0 {
        (diff_sum / (total * 3)) as u32
    } else {
        0
    };
    DiffReport {
        changed_permille,
        mean_abs_diff,
        changed: changed_permille >= 20 || mean_abs_diff >= 8,
        roi,
    }
}

/// Verifikasi sesudah klik rencana: ROI di sekitar titik klik.
pub fn verify_click(before: &RgbaImage, after: &RgbaImage, plan: &ClickPlan) -> DiffReport {
    verify_diff(before, after, plan.rect)
}

// ---------------------------------------------------------------------
// Benchmark corpus: grounding top-1, CER, false-action
// ---------------------------------------------------------------------

#[derive(Debug, Clone, Default, PartialEq)]
pub struct BenchReport {
    pub grounding_total: usize,
    pub grounding_top1: usize,
    /// Aksi yang dilakukan (query ber-target terpilih + query
    /// tanpa target yang keliru terpilih).
    pub actions: usize,
    /// Aksi salah: target keliru atau bertindak padahal query
    /// tidak punya target.
    pub false_actions: usize,
    pub cer_reference_chars: usize,
    pub cer_edits: usize,
}

impl BenchReport {
    pub fn top1_permille(&self) -> u32 {
        if self.grounding_total == 0 {
            return 0;
        }
        (self.grounding_top1 * 1000 / self.grounding_total) as u32
    }
    pub fn false_action_permille(&self) -> u32 {
        if self.actions == 0 {
            return 0;
        }
        (self.false_actions * 1000 / self.actions) as u32
    }
    pub fn cer_permille(&self) -> u32 {
        if self.cer_reference_chars == 0 {
            return 0;
        }
        (self.cer_edits * 1000 / self.cer_reference_chars) as u32
    }
    pub fn add_cer(&mut self, reference: &str, hypothesis: &str) {
        self.cer_reference_chars += reference.chars().count();
        self.cer_edits += levenshtein(reference, hypothesis);
    }
    /// Catat satu query grounding. `expected` = rect target
    /// benar, atau `None` untuk query tanpa target (bertindak
    /// apa pun = false-action). Benar bila pusat tanda terpilih
    /// jatuh di dalam rect target.
    pub fn add_grounding(&mut self, marks: &[Mark], query: &str, expected: Option<Rect2>) {
        let chosen = ground_query(marks, query);
        match expected {
            Some(target) => {
                self.grounding_total += 1;
                if let Some(mark) = chosen {
                    self.actions += 1;
                    let (cx, cy) = mark.label_rect.unwrap_or(mark.rect).center();
                    if target.contains_point(cx, cy) {
                        self.grounding_top1 += 1;
                    } else {
                        self.false_actions += 1;
                    }
                }
            }
            None => {
                if chosen.is_some() {
                    self.actions += 1;
                    self.false_actions += 1;
                }
            }
        }
    }
}

/// Peta label -> rect untuk korpus benchmark pemanggil.
pub type GroundTruth = HashMap<String, Rect2>;
