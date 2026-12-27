//! Crop-zoom rekursif untuk target kecil (pola ScreenSeekeR).
//!
//! Masalah: ikon/tombol 12-24 px di layar 1920x1080 menyusut jadi
//! beberapa piksel sesudah gambar diperkecil ke ukuran masukan model
//! visual, sehingga lokalisasi sekali lihat sering meleset. Pola
//! ScreenSeekeR menyelesaikannya bertahap: model menunjuk daerah
//! perkiraan, daerah itu dipotong (crop) lalu diperbesar (zoom) ke
//! ukuran viewport model, dan proses diulang sampai target cukup
//! besar relatif terhadap daerahnya. Koordinat hasil akhir dipetakan
//! balik melewati jejak crop ke koordinat layar penuh.
//!
//! Modul ini murni geometri + keputusan berhenti: tanpa dependensi,
//! tanpa alokasi heap (jejak ukuran tetap di stack), aritmetika
//! integer permille (0..=1000) supaya deterministik dan bebas
//! floating-point. Pemanggilan model visual/OCR ada di lapisan lain;
//! di sini cukup diberi kotak perkiraan target pada gambar saat ini.
//!
//! Konvensi: persegi half-open `[x, x+w) x [y, y+h)`. Titik hasil
//! pemetaan balik dibulatkan ke piksel terdekat; kotak hasil pemetaan
//! balik memakai floor untuk sisi kiri/atas dan ceil untuk sisi
//! kanan/bawah supaya kotak tidak menyusut. Perkalian perantara
//! memakai i128 sehingga tidak overflow untuk ukuran layar nyata.

/// Kedalaman crop-zoom maksimum. Tiga tingkat dengan penyusutan
/// maksimum 4x per tingkat memberi perbesaran efektif sampai 64x,
/// cukup untuk target 8 px sekalipun; lebih dalam dari itu detail
/// sumber memang sudah habis (zoom digital tidak menambah informasi).
pub const MAX_DEPTH: u8 = 3;
/// Ukuran crop terkecil (piksel gambar induk). Di bawah ini konteks
/// sekitar target hilang dan perkiraan model makin tidak stabil.
pub const MIN_CROP_PX: u32 = 64;
/// Berhenti zoom bila sisi terkecil target sudah >= 150 permille
/// (15%) dari sisi daerahnya: pada viewport 1280 px target tampil
/// >= 192 px, jauh di atas kebutuhan lokalisasi.
pub const STOP_RATIO_PERMILLE: u32 = 150;
/// Target dianggap kecil (perlu crop-zoom) bila rasio terkecilnya
/// di bawah ambang berhenti di atas.
pub const SMALL_TARGET_PERMILLE: u32 = STOP_RATIO_PERMILLE;
/// Penyusutan daerah maksimum per tingkat (4x). Lebih agresif dari
/// ini berisiko membuang target bila perkiraan awal meleset.
pub const MAX_SHRINK_PER_LEVEL: u32 = 4;
/// Crop direncanakan agar target mengisi kira-kira 1/4 daerah
/// (padding konteks +-37,5% per sisi di sekitar target).
pub const TARGET_FILL_DIVISOR: u32 = 4;
/// Skor keyakinan (permille) untuk berhenti lebih awal...
pub const EARLY_EXIT_SCORE_MILLI: u16 = 900;
/// ...bila margin atas kandidat kedua juga selebar ini.
pub const EARLY_EXIT_MARGIN_MILLI: u16 = 150;
/// Crop yang hampir sama dengan bingkai penuh (IoU >= 950 permille)
/// dianggap stagnan: zoom berikutnya tidak menambah apa-apa.
pub const STAGNATION_IOU_PERMILLE: u32 = 950;

/// Ukuran gambar dalam piksel.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Size {
    pub w: u32,
    pub h: u32,
}

impl Size {
    pub fn new(w: u32, h: u32) -> Option<Self> {
        if w == 0 || h == 0 {
            None
        } else {
            Some(Self { w, h })
        }
    }

    pub fn area(self) -> u64 {
        u64::from(self.w) * u64::from(self.h)
    }
}

/// Titik piksel.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Point {
    pub x: i32,
    pub y: i32,
}

/// Persegi half-open: `[x, x+w) x [y, y+h)`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Region {
    pub x: i32,
    pub y: i32,
    pub w: u32,
    pub h: u32,
}

impl Region {
    /// Persegi degenerat (sisi nol) ditolak.
    pub fn new(x: i32, y: i32, w: u32, h: u32) -> Option<Self> {
        if w == 0 || h == 0 {
            None
        } else {
            Some(Self { x, y, w, h })
        }
    }

    pub fn full(size: Size) -> Self {
        Self {
            x: 0,
            y: 0,
            w: size.w,
            h: size.h,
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

    pub fn center(self) -> Point {
        // i64 dulu: w/2 bisa melewati i32 untuk persegi degenerat
        // berfield pub (w mendekati u32::MAX).
        Point {
            x: (i64::from(self.x) + i64::from(self.w / 2))
                .clamp(i64::from(i32::MIN), i64::from(i32::MAX)) as i32,
            y: (i64::from(self.y) + i64::from(self.h / 2))
                .clamp(i64::from(i32::MIN), i64::from(i32::MAX)) as i32,
        }
    }

    pub fn contains(self, p: Point) -> bool {
        i64::from(p.x) >= i64::from(self.x)
            && i64::from(p.x) < self.right()
            && i64::from(p.y) >= i64::from(self.y)
            && i64::from(p.y) < self.bottom()
    }

    /// Geser persegi agar utuh di dalam `bounds` tanpa mengubah
    /// ukuran bila memungkinkan (geser dulu, baru potong). Bila
    /// persegi lebih besar dari bounds, ukurannya dipotong ke bounds.
    pub fn shifted_inside(self, bounds: Region) -> Region {
        let w = self.w.min(bounds.w);
        let h = self.h.min(bounds.h);
        let max_x = bounds.right() - i64::from(w);
        let max_y = bounds.bottom() - i64::from(h);
        // Bounds degenerat (sisi nol): max bisa < bounds.x; clamp
        // dengan min>max panik, jadi jepit manual.
        let x = if max_x < i64::from(bounds.x) {
            i64::from(bounds.x)
        } else {
            i64::from(self.x).clamp(i64::from(bounds.x), max_x)
        };
        let y = if max_y < i64::from(bounds.y) {
            i64::from(bounds.y)
        } else {
            i64::from(self.y).clamp(i64::from(bounds.y), max_y)
        };
        Region {
            x: x as i32,
            y: y as i32,
            w,
            h,
        }
    }

    /// Irisan dua persegi, `None` bila tidak tumpang tindih.
    pub fn intersection(self, other: Region) -> Option<Region> {
        let x = i64::from(self.x).max(i64::from(other.x));
        let y = i64::from(self.y).max(i64::from(other.y));
        let right = self.right().min(other.right());
        let bottom = self.bottom().min(other.bottom());
        if right <= x || bottom <= y {
            return None;
        }
        Some(Region {
            x: x.clamp(i64::from(i32::MIN), i64::from(i32::MAX)) as i32,
            y: y.clamp(i64::from(i32::MIN), i64::from(i32::MAX)) as i32,
            w: (right - x).clamp(0, i64::from(u32::MAX)) as u32,
            h: (bottom - y).clamp(0, i64::from(u32::MAX)) as u32,
        })
    }
}

/// IoU (intersection over union) dalam permille 0..=1000.
pub fn iou_permille(a: Region, b: Region) -> u32 {
    let inter = a.intersection(b).map_or(0, Region::area);
    if inter == 0 {
        return 0;
    }
    let union = a.area() + b.area() - inter;
    ((inter as u128 * 1000) / union as u128) as u32
}

/// Rasio sisi terkecil target terhadap daerahnya, permille.
/// Sisi terkecil yang menentukan: target memanjang (textbox) tetap
/// kecil secara vertikal walau lebarnya mengisi daerah.
pub fn min_ratio_permille(target: Region, region: Region) -> u32 {
    let rw = u64::from(target.w) * 1000 / u64::from(region.w.max(1));
    let rh = u64::from(target.h) * 1000 / u64::from(region.h.max(1));
    rw.min(rh).min(1000) as u32
}

/// Apakah target terlalu kecil di daerah ini sehingga crop-zoom
/// layak dijalankan.
pub fn is_small_target(target: Region, region: Region) -> bool {
    min_ratio_permille(target, region) < SMALL_TARGET_PERMILLE
}

/// Ukuran tampak target sesudah gambar `image` diskalakan ke
/// `viewport` (yang benar-benar dilihat model). Ini angka yang
/// menentukan keberhasilan lokalisasi sekali lihat.
pub fn apparent_size(target: Region, image: Size, viewport: Size) -> Size {
    Size {
        w: ((u64::from(target.w) * u64::from(viewport.w)) / u64::from(image.w.max(1)))
            .min(u64::from(u32::MAX)) as u32,
        h: ((u64::from(target.h) * u64::from(viewport.h)) / u64::from(image.h.max(1)))
            .min(u64::from(u32::MAX)) as u32,
    }
}

/// Satu langkah crop: `crop` dalam koordinat gambar induk, lalu
/// hasil crop diperbesar menjadi `zoomed` (viewport model).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct CropStep {
    pub crop: Region,
    pub zoomed: Size,
}

/// Jejak crop ukuran tetap (maks [`MAX_DEPTH`]), tanpa alokasi.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct CropTrace {
    steps: [Option<CropStep>; MAX_DEPTH as usize],
    len: u8,
}

impl Default for CropTrace {
    fn default() -> Self {
        Self::new()
    }
}

impl CropTrace {
    pub fn new() -> Self {
        Self {
            steps: [None; MAX_DEPTH as usize],
            len: 0,
        }
    }

    pub fn depth(&self) -> u8 {
        self.len
    }

    pub fn is_empty(&self) -> bool {
        self.len == 0
    }

    pub fn steps(&self) -> &[Option<CropStep>] {
        &self.steps[..usize::from(self.len)]
    }

    /// Tambah langkah; `false` bila jejak sudah penuh (kedalaman
    /// maksimum) — pemanggil harus berhenti, bukan memaksa.
    pub fn push(&mut self, step: CropStep) -> bool {
        if self.len >= MAX_DEPTH {
            return false;
        }
        self.steps[usize::from(self.len)] = Some(step);
        self.len += 1;
        true
    }

    /// Petakan titik dari gambar hasil zoom terakhir balik ke
    /// koordinat gambar asal (layar penuh). Jejak kosong = identitas.
    /// Transformasi tiap tingkat dikomposisi sebagai pecahan eksak
    /// (i128) dan dibulatkan sekali di akhir: membulatkan tiap
    /// tingkat membuat galat terakumulasi dan teramplifikasi zoom
    /// berikutnya (terbukti meleset >10 px pada corpus grid).
    /// Titik di dalam gambar zoom terakhir selalu mendarat di dalam
    /// daerah layar tercakup (piksel tepi tidak keluar daerah).
    pub fn map_point_back(&self, point: Point) -> Point {
        let (mut px, mut qx) = (i128::from(point.x), 1i128);
        let (mut py, mut qy) = (i128::from(point.y), 1i128);
        for step in self.steps[..usize::from(self.len)].iter().rev() {
            let step = step.expect("langkah di bawah len selalu terisi");
            // x_baru = crop.x + x * crop.w / zoomed.w
            px = i128::from(step.crop.x) * qx * i128::from(step.zoomed.w.max(1))
                + px * i128::from(step.crop.w);
            qx *= i128::from(step.zoomed.w.max(1));
            py = i128::from(step.crop.y) * qy * i128::from(step.zoomed.h.max(1))
                + py * i128::from(step.crop.h);
            qy *= i128::from(step.zoomed.h.max(1));
        }
        let mut hasil = Point {
            x: clamp_i32(div_round_nearest(px, qx)),
            y: clamp_i32(div_round_nearest(py, qy)),
        };
        if self.len > 0 {
            let last = self.steps[usize::from(self.len) - 1].expect("terisi");
            if point.x >= 0
                && point.y >= 0
                && point.x < last.zoomed.w as i32
                && point.y < last.zoomed.h as i32
            {
                let daerah = self.map_rect_back(Region::full(last.zoomed));
                hasil.x = hasil.x.clamp(
                    daerah.x,
                    (daerah.right() - 1).max(i64::from(daerah.x)) as i32,
                );
                hasil.y = hasil.y.clamp(
                    daerah.y,
                    (daerah.bottom() - 1).max(i64::from(daerah.y)) as i32,
                );
            }
        }
        hasil
    }

    /// Petakan kotak dari gambar hasil zoom terakhir balik ke layar
    /// penuh. Sisi kiri/atas floor, kanan/bawah ceil pada hasil
    /// komposisi eksak: kotak hasil tidak pernah menyusut karena
    /// pembulatan.
    pub fn map_rect_back(&self, rect: Region) -> Region {
        let (mut left, mut ql) = (i128::from(rect.x), 1i128);
        let (mut top, mut qt) = (i128::from(rect.y), 1i128);
        let (mut right, mut qr) = (i128::from(rect.right()), 1i128);
        let (mut bottom, mut qb) = (i128::from(rect.bottom()), 1i128);
        for step in self.steps[..usize::from(self.len)].iter().rev() {
            let step = step.expect("langkah di bawah len selalu terisi");
            left = i128::from(step.crop.x) * ql * i128::from(step.zoomed.w.max(1))
                + left * i128::from(step.crop.w);
            ql *= i128::from(step.zoomed.w.max(1));
            right = i128::from(step.crop.x) * qr * i128::from(step.zoomed.w.max(1))
                + right * i128::from(step.crop.w);
            qr *= i128::from(step.zoomed.w.max(1));
            top = i128::from(step.crop.y) * qt * i128::from(step.zoomed.h.max(1))
                + top * i128::from(step.crop.h);
            qt *= i128::from(step.zoomed.h.max(1));
            bottom = i128::from(step.crop.y) * qb * i128::from(step.zoomed.h.max(1))
                + bottom * i128::from(step.crop.h);
            qb *= i128::from(step.zoomed.h.max(1));
        }
        let left = div_floor(left, ql);
        let top = div_floor(top, qt);
        let right = div_ceil(right, qr);
        let bottom = div_ceil(bottom, qb);
        let w = (right - left).clamp(1, i128::from(u32::MAX));
        let h = (bottom - top).clamp(1, i128::from(u32::MAX));
        Region {
            x: clamp_i32(left),
            y: clamp_i32(top),
            w: w as u32,
            h: h as u32,
        }
    }

    /// Kebalikan [`Self::map_point_back`]: titik layar penuh ke
    /// koordinat gambar hasil zoom terakhir. Berguna untuk
    /// memproyeksikan kandidat jalur lain ke gambar saat ini dan
    /// untuk pengujian bolak-balik. Komposisi eksak, bulat sekali.
    pub fn map_point_forward(&self, point: Point) -> Point {
        let (mut px, mut qx) = (i128::from(point.x), 1i128);
        let (mut py, mut qy) = (i128::from(point.y), 1i128);
        for step in self.steps[..usize::from(self.len)].iter() {
            let step = step.expect("langkah di bawah len selalu terisi");
            // x_baru = (x - crop.x) * zoomed.w / crop.w
            px = (px - i128::from(step.crop.x) * qx) * i128::from(step.zoomed.w.max(1));
            qx *= i128::from(step.crop.w.max(1));
            py = (py - i128::from(step.crop.y) * qy) * i128::from(step.zoomed.h.max(1));
            qy *= i128::from(step.crop.h.max(1));
        }
        let mut hasil = Point {
            x: clamp_i32(div_round_nearest(px, qx)),
            y: clamp_i32(div_round_nearest(py, qy)),
        };
        if self.len > 0 {
            let last = self.steps[usize::from(self.len) - 1].expect("terisi");
            let daerah = self.map_rect_back(Region::full(last.zoomed));
            if daerah.contains(point) {
                hasil.x = hasil.x.clamp(0, last.zoomed.w.saturating_sub(1) as i32);
                hasil.y = hasil.y.clamp(0, last.zoomed.h.saturating_sub(1) as i32);
            }
        }
        hasil
    }

    /// Perbesaran efektif total (permille) dari layar ke gambar
    /// terakhir: 1000 = sama besar, 16000 = 16x. Dihitung dari
    /// sumbu x; sumbu y mengikuti bila viewport menjaga aspek.
    pub fn effective_zoom_permille(&self, screen_w: u32) -> u32 {
        if self.len == 0 || screen_w == 0 {
            return 1000;
        }
        // Lebar daerah layar yang kini mengisi viewport terakhir.
        let last = self.steps[usize::from(self.len) - 1].expect("terisi");
        let region = self.map_rect_back(Region::full(last.zoomed));
        if region.w == 0 {
            return 1000;
        }
        ((u64::from(screen_w) * 1000) / u64::from(region.w)).min(u64::from(u32::MAX)) as u32
    }
}

fn clamp_i32(v: i128) -> i32 {
    v.clamp(i128::from(i32::MIN), i128::from(i32::MAX)) as i32
}

/// Pembagian dibulatkan ke terdekat (penyebut selalu positif).
fn div_round_nearest(num: i128, den: i128) -> i128 {
    debug_assert!(den > 0);
    if num >= 0 {
        (num + den / 2) / den
    } else {
        -((-num + den / 2) / den)
    }
}

fn div_floor(num: i128, den: i128) -> i128 {
    debug_assert!(den > 0);
    num.div_euclid(den)
}

fn div_ceil(num: i128, den: i128) -> i128 {
    debug_assert!(den > 0);
    -((-num).div_euclid(den))
}

/// Rencanakan crop berikutnya di dalam `image` (gambar saat ini)
/// berpusat pada kotak perkiraan `approx`.
///
/// Ukuran crop: target mengisi +-1/4 daerah, dibatasi penyusutan
/// maksimum 4x per tingkat dan minimum [`MIN_CROP_PX`], tidak
/// melebihi gambar. Crop digeser agar utuh di dalam gambar —
/// target di tepi layar tetap dapat konteks, bukan terpotong.
/// `None` bila crop tidak menyusutkan daerah sama sekali.
pub fn plan_crop(image: Size, approx: Region) -> Option<Region> {
    // Perkiraan yang sama sekali di luar gambar tidak boleh
    // menghasilkan crop di tempat lain secara diam-diam.
    approx.intersection(Region::full(image))?;
    let desired_w = desired_crop_side(approx.w, image.w);
    let desired_h = desired_crop_side(approx.h, image.h);
    if desired_w >= image.w && desired_h >= image.h {
        return None;
    }
    let center = approx.center();
    let crop = Region {
        x: center
            .x
            .saturating_sub((desired_w / 2).min(i32::MAX as u32) as i32),
        y: center
            .y
            .saturating_sub((desired_h / 2).min(i32::MAX as u32) as i32),
        w: desired_w,
        h: desired_h,
    };
    Some(crop.shifted_inside(Region::full(image)))
}

fn desired_crop_side(target_side: u32, image_side: u32) -> u32 {
    let fill = target_side.saturating_mul(TARGET_FILL_DIVISOR);
    let shrink_floor = image_side.div_ceil(MAX_SHRINK_PER_LEVEL);
    fill.max(shrink_floor)
        .max(MIN_CROP_PX.min(image_side))
        .min(image_side)
}

/// Bagi gambar menjadi 4 ubin tumpang tindih (2x2, tumpang tindih
/// 25% tiap sumbu) untuk pencarian buta tanpa perkiraan awal:
/// target di garis tengah tetap utuh di minimal satu ubin.
/// Tanpa alokasi: array tetap.
pub fn tiles(image: Size) -> [Region; 4] {
    let tile_w = ((u64::from(image.w) * 5 / 8) as u32).max(1).min(image.w);
    let tile_h = ((u64::from(image.h) * 5 / 8) as u32).max(1).min(image.h);
    let step_x = image.w - tile_w;
    let step_y = image.h - tile_h;
    [
        Region {
            x: 0,
            y: 0,
            w: tile_w,
            h: tile_h,
        },
        Region {
            x: step_x.min(i32::MAX as u32) as i32,
            y: 0,
            w: tile_w,
            h: tile_h,
        },
        Region {
            x: 0,
            y: step_y.min(i32::MAX as u32) as i32,
            w: tile_w,
            h: tile_h,
        },
        Region {
            x: step_x.min(i32::MAX as u32) as i32,
            y: step_y.min(i32::MAX as u32) as i32,
            w: tile_w,
            h: tile_h,
        },
    ]
}

/// Ubin yang paling memuat `approx` (IoU terbesar); seri dimenangkan
/// ubin pertama supaya deterministik. Perbandingan IoU dilakukan
/// eksak dengan perkalian silang, bukan permille: IoU target 16 px
/// terhadap ubin 1200x675 adalah 0 permille sesudah pembulatan,
/// sehingga semua ubin terlihat seri dan ubin pertama selalu
/// menang walau tidak memuat target (terbukti pada corpus grid).
pub fn best_tile(image: Size, approx: Region) -> Region {
    let all = tiles(image);
    let mut best = all[0];
    for tile in &all[1..] {
        let inter_tile = tile.intersection(approx).map_or(0, Region::area);
        let inter_best = best.intersection(approx).map_or(0, Region::area);
        let union_tile = tile.area() + approx.area() - inter_tile;
        let union_best = best.area() + approx.area() - inter_best;
        // inter_tile/union_tile > inter_best/union_best ?
        if u128::from(inter_tile) * u128::from(union_best)
            > u128::from(inter_best) * u128::from(union_tile)
        {
            best = *tile;
        }
    }
    best
}

/// Alasan sesi crop-zoom berhenti.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum StopReason {
    /// Target sudah cukup besar relatif daerahnya.
    Sufficient,
    /// Kedalaman maksimum tercapai.
    MaxDepth,
    /// Keyakinan + margin sudah sangat tinggi.
    Confident,
    /// Crop berikutnya nyaris sama dengan bingkai saat ini.
    Stagnant,
    /// Crop tidak menyusutkan daerah (target memenuhi gambar).
    NoBenefit,
}

/// Keputusan satu langkah sesi.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ZoomDecision {
    /// Lakukan crop ini (koordinat gambar saat ini), perbesar ke
    /// viewport, lalu tanya model lagi. `region_screen` adalah
    /// daerah layar penuh yang kini tercakup.
    Zoom {
        crop: Region,
        depth: u8,
        region_screen: Region,
    },
    /// Berhenti; pakai perkiraan terakhir.
    Stop(StopReason),
}

/// Sesi crop-zoom satu target: layar -> viewport model, bertahap.
#[derive(Debug, Clone, Copy)]
pub struct ZoomSession {
    screen: Size,
    viewport: Size,
    trace: CropTrace,
}

impl ZoomSession {
    pub fn new(screen: Size, viewport: Size) -> Self {
        Self {
            screen,
            viewport,
            trace: CropTrace::new(),
        }
    }

    pub fn depth(&self) -> u8 {
        self.trace.depth()
    }

    pub fn trace(&self) -> &CropTrace {
        &self.trace
    }

    /// Ukuran gambar yang sedang dilihat model: layar penuh sebelum
    /// crop pertama, viewport sesudahnya.
    pub fn current_image(&self) -> Size {
        if self.trace.is_empty() {
            self.screen
        } else {
            self.viewport
        }
    }

    /// Daerah layar penuh yang tercakup gambar saat ini.
    pub fn region_screen(&self) -> Region {
        if self.trace.is_empty() {
            Region::full(self.screen)
        } else {
            self.trace.map_rect_back(Region::full(self.viewport))
        }
    }

    /// Ukuran tampak perkiraan target pada viewport model saat ini.
    #[allow(dead_code)]
    pub fn apparent(&self, approx: Region) -> Size {
        apparent_size(approx, self.current_image(), self.viewport)
    }

    /// Satu langkah: diberi kotak perkiraan target pada gambar saat
    /// ini plus skor keyakinan dan margin kandidat (permille),
    /// putuskan crop lagi atau berhenti. Bila keputusannya Zoom,
    /// langkah sudah tercatat di jejak.
    pub fn advance(&mut self, approx: Region, score_milli: u16, margin_milli: u16) -> ZoomDecision {
        let image = self.current_image();
        // Perkiraan yang seluruhnya di luar gambar saat ini tidak
        // memberi manfaat crop apa pun, seberapa pun skornya:
        // jangan dinyatakan yakin/cukup hanya karena kotaknya
        // besar atau skornya tinggi di tempat yang tidak terlihat.
        if approx.intersection(Region::full(image)).is_none() {
            return ZoomDecision::Stop(StopReason::NoBenefit);
        }
        if score_milli >= EARLY_EXIT_SCORE_MILLI && margin_milli >= EARLY_EXIT_MARGIN_MILLI {
            return ZoomDecision::Stop(StopReason::Confident);
        }
        if min_ratio_permille(approx, Region::full(image)) >= STOP_RATIO_PERMILLE {
            return ZoomDecision::Stop(StopReason::Sufficient);
        }
        if self.trace.depth() >= MAX_DEPTH {
            return ZoomDecision::Stop(StopReason::MaxDepth);
        }
        let Some(crop) = plan_crop(image, approx) else {
            return ZoomDecision::Stop(StopReason::NoBenefit);
        };
        if iou_permille(crop, Region::full(image)) >= STAGNATION_IOU_PERMILLE {
            return ZoomDecision::Stop(StopReason::Stagnant);
        }
        let pushed = self.trace.push(CropStep {
            crop,
            zoomed: self.viewport,
        });
        debug_assert!(pushed);
        ZoomDecision::Zoom {
            crop,
            depth: self.trace.depth(),
            region_screen: self.region_screen(),
        }
    }

    /// Titik pada gambar saat ini -> koordinat layar penuh.
    pub fn map_point_back(&self, point: Point) -> Point {
        self.trace.map_point_back(point)
    }

    /// Kotak pada gambar saat ini -> koordinat layar penuh.
    pub fn map_rect_back(&self, rect: Region) -> Region {
        self.trace.map_rect_back(rect)
    }

    /// Titik layar penuh -> koordinat gambar saat ini.
    pub fn map_point_forward(&self, point: Point) -> Point {
        self.trace.map_point_forward(point)
    }
}
