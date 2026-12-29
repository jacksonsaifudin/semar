//! Pilot Loop Diff-Based Hybrid (v0.9.5, dihidupkan v0.9.6).
//!
//! Loop kendali layar hemat: tangkapan layar yang sudah ada
//! dibandingkan per blok (dirty-rect) dan digabung sinyal
//! perubahan pohon UIA/DOM, jadi SEMAR hanya berpikir ulang
//! saat ada yang benar-benar berubah. Keputusan hybrid:
//! kandidat UIA/DOM yang cukup yakin langsung dipakai tanpa
//! VLM (jalur cepat); bila buntu, hanya wilayah berubah yang
//! dipotong (crop + Set-of-Marks teredaksi) dan ditanyakan ke
//! VLM Ollama **loopback lokal saja** — desain ini tidak punya
//! jalur VLM cloud sama sekali, jadi Mode Privasi nyala pun
//! gambar tidak keluar mesin (tetap diredaksi label sensitif).
//!
//! v0.9.6 menyambungkan keputusan ini ke eksekutor nyata
//! (`jalankan_pilot_nyata` + sumber nyata di engine): capture
//! DXGI Desktop Duplication dengan fallback GDI jujur,
//! kandidat UIA/DOM jalur cepat, fallback crop SoM ke VLM
//! Ollama loopback, klik lewat jalur aksi SEMAR yang sudah
//! ada (checkpoint/undo/audit ikut), cooldown input Bos, dan
//! Berhenti Darurat memutus loop + inferensi seketika. Tidak
//! ada BLOCK/izin baru. Latensi VLM nyata hanya diklaim dari
//! runner benchmark berlabel `mock:false` di mesin pemilik;
//! angka golden tetap mock dan dilabeli begitu.

use std::sync::atomic::AtomicBool;
use std::sync::Arc;
use std::time::Instant;

use crate::learn::contains_secret;
use crate::mandor::escape_json;
use crate::otak::{HttpRequestSpec, Transport};
use crate::pilar::{buat_paket_som, PaketSom};
use crate::routing::redact_sensitive;
use crate::visual2::{label_match_milli, Mark, Rect2, RgbaImage, GROUND_THRESHOLD_MILLI};

// ---------------------------------------------------------------------
// Dirty-rect: diff blok dua tangkapan
// ---------------------------------------------------------------------

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct KonfigDiff {
    /// Sisi blok diff (piksel).
    pub blok: u32,
    /// Beda kanal RGB maksimum di atas ini = piksel berubah.
    pub ambang_piksel: u8,
    /// Rasio piksel berubah minimum dalam blok (permille)
    /// supaya blok dianggap kotor; menekan derau anti-alias.
    pub rasio_blok_permille: u32,
    /// Rect kotor yang celahnya <= ini boleh digabung.
    pub jarak_gabung: u32,
    /// Batas jumlah rect hasil; selebihnya digabung terdekat.
    pub maks_rect: usize,
}

impl Default for KonfigDiff {
    fn default() -> Self {
        Self {
            blok: 32,
            ambang_piksel: 16,
            rasio_blok_permille: 10,
            jarak_gabung: 32,
            maks_rect: 24,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct HasilDiff {
    pub rects: Vec<Rect2>,
    pub piksel_berubah: u64,
    /// Piksel berubah / total piksel, permille 0..=1000.
    pub rasio_berubah_permille: u32,
    /// Dimensi beda (resolusi/orientasi ganti) = layar penuh.
    pub layar_penuh: bool,
}

impl HasilDiff {
    pub fn berubah(&self) -> bool {
        !self.rects.is_empty()
    }
}

/// Diff blok `sebelum` -> `sesudah`. Dimensi beda selalu
/// layar penuh (tidak ada perbandingan piksel yang sah).
/// Rect blok kotor digabung bila berdekatan, dengan union
/// berbatas: union tidak boleh melebihi 4x luas gabungan
/// kedua rect, supaya dua perubahan jauh tidak menyeret
/// separuh layar jadi satu crop raksasa.
pub fn diff_dirty(sebelum: &RgbaImage, sesudah: &RgbaImage, konfig: &KonfigDiff) -> HasilDiff {
    if sebelum.width != sesudah.width || sebelum.height != sesudah.height {
        let total = u64::from(sesudah.width) * u64::from(sesudah.height);
        return HasilDiff {
            rects: vec![Rect2 {
                x: 0,
                y: 0,
                w: sesudah.width.max(1),
                h: sesudah.height.max(1),
            }],
            piksel_berubah: total,
            rasio_berubah_permille: 1000,
            layar_penuh: true,
        };
    }
    let (w, h) = (sesudah.width, sesudah.height);
    let blok = konfig.blok.max(1);
    let mut kotor: Vec<Rect2> = Vec::new();
    let mut piksel_berubah: u64 = 0;
    let mut by = 0;
    while by < h {
        let bh = blok.min(h - by);
        let mut bx = 0;
        while bx < w {
            let bw = blok.min(w - bx);
            let mut berubah_blok: u64 = 0;
            for y in by..by + bh {
                let baris = (y as usize * w as usize) * 4;
                for x in bx..bx + bw {
                    let i = baris + x as usize * 4;
                    let (a, b) = (&sebelum.pixels[i..i + 4], &sesudah.pixels[i..i + 4]);
                    let beda = (0..3).map(|c| a[c].abs_diff(b[c])).max().unwrap_or(0);
                    if beda > konfig.ambang_piksel {
                        berubah_blok += 1;
                    }
                }
            }
            piksel_berubah += berubah_blok;
            let total_blok = u64::from(bw) * u64::from(bh);
            if berubah_blok > 0
                && berubah_blok * 1000 >= total_blok * u64::from(konfig.rasio_blok_permille)
            {
                kotor.push(Rect2 {
                    x: bx as i32,
                    y: by as i32,
                    w: bw,
                    h: bh,
                });
            }
            bx += bw;
        }
        by += bh;
    }
    let total = (u64::from(w) * u64::from(h)).max(1);
    HasilDiff {
        rects: gabung_rect(kotor, konfig.jarak_gabung, konfig.maks_rect.max(1)),
        piksel_berubah,
        rasio_berubah_permille: ((piksel_berubah * 1000) / total).min(1000) as u32,
        layar_penuh: false,
    }
}

fn celah(a: Rect2, b: Rect2) -> i64 {
    let dx = (i64::from(a.x) - b.right())
        .max(i64::from(b.x) - a.right())
        .max(0);
    let dy = (i64::from(a.y) - b.bottom())
        .max(i64::from(b.y) - a.bottom())
        .max(0);
    dx.max(dy)
}

fn gabung_rect(mut rects: Vec<Rect2>, jarak: u32, maks: usize) -> Vec<Rect2> {
    // Gabung berdekatan berulang sampai stabil (union berbatas).
    loop {
        let mut digabung = false;
        'luar: for i in 0..rects.len() {
            for j in i + 1..rects.len() {
                let union = rects[i].union(rects[j]);
                let berbatas = union.area() <= (rects[i].area() + rects[j].area()) * 4;
                if celah(rects[i], rects[j]) <= i64::from(jarak) && berbatas {
                    rects[i] = union;
                    rects.remove(j);
                    digabung = true;
                    break 'luar;
                }
            }
        }
        if !digabung {
            break;
        }
    }
    // Masih kebanyakan: gabung pasangan union terkecil.
    while rects.len() > maks {
        let mut terbaik: Option<(u64, usize, usize)> = None;
        for i in 0..rects.len() {
            for j in i + 1..rects.len() {
                let luas = rects[i].union(rects[j]).area();
                if terbaik.is_none_or(|(t, _, _)| luas < t) {
                    terbaik = Some((luas, i, j));
                }
            }
        }
        let Some((_, i, j)) = terbaik else { break };
        rects[i] = rects[i].union(rects[j]);
        rects.remove(j);
    }
    rects.sort_by_key(|r| (r.y, r.x));
    rects
}

// ---------------------------------------------------------------------
// Sinyal perubahan UIA/DOM + pemicu gabungan
// ---------------------------------------------------------------------

/// Sidik pohon elemen: hash struktur pohon + hash elemen
/// (label/rect/enabled). Pemanggil menghitungnya dari pohon
/// UIA/DOM yang sudah dibaca; pilot hanya membandingkan.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SinyalUia {
    pub hash_pohon: String,
    pub hash_elemen: String,
    pub jumlah_elemen: usize,
}

impl SinyalUia {
    pub fn berubah_dari(&self, lama: Option<&SinyalUia>) -> bool {
        match lama {
            None => true,
            Some(lama) => {
                self.hash_pohon != lama.hash_pohon
                    || self.hash_elemen != lama.hash_elemen
                    || self.jumlah_elemen != lama.jumlah_elemen
            }
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Pemicu {
    TidakAda,
    Layar,
    Uia,
    Keduanya,
}

impl Pemicu {
    pub fn perlu_berpikir(&self) -> bool {
        !matches!(self, Pemicu::TidakAda)
    }
}

pub fn gabung_pemicu(diff: &HasilDiff, uia_berubah: bool) -> Pemicu {
    match (diff.berubah(), uia_berubah) {
        (true, true) => Pemicu::Keduanya,
        (true, false) => Pemicu::Layar,
        (false, true) => Pemicu::Uia,
        (false, false) => Pemicu::TidakAda,
    }
}

/// Hash keadaan untuk deteksi progres: piksel tangkapan +
/// sidik UIA. Sama persis = keadaan tidak bergerak.
pub fn hash_keadaan(image: &RgbaImage, sinyal: Option<&SinyalUia>) -> String {
    let mut bahan = Vec::with_capacity(image.pixels.len() + 64);
    bahan.extend_from_slice(&image.width.to_le_bytes());
    bahan.extend_from_slice(&image.height.to_le_bytes());
    bahan.extend_from_slice(&image.pixels);
    if let Some(s) = sinyal {
        bahan.extend_from_slice(s.hash_pohon.as_bytes());
        bahan.extend_from_slice(s.hash_elemen.as_bytes());
    }
    crate::sha256::sha256_hex(&bahan)
}

// ---------------------------------------------------------------------
// Mesin loop: state machine murni
// ---------------------------------------------------------------------

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct KonfigPilot {
    pub maks_iterasi: u32,
    /// Circuit breaker: iterasi berturut tanpa progres.
    pub maks_tanpa_progres: u32,
    /// Input pengguna lebih baru dari ini = pengguna aktif.
    pub ambang_input_pengguna_ms: u64,
    pub tunggu_awal_ms: u64,
    pub tunggu_maks_ms: u64,
    pub ambang_yakin_uia_milli: u16,
    pub ambang_yakin_vlm_milli: u16,
}

impl Default for KonfigPilot {
    fn default() -> Self {
        Self {
            maks_iterasi: 40,
            maks_tanpa_progres: 5,
            ambang_input_pengguna_ms: 1500,
            tunggu_awal_ms: 120,
            tunggu_maks_ms: 2000,
            ambang_yakin_uia_milli: 800,
            ambang_yakin_vlm_milli: 600,
        }
    }
}

/// Kandidat elemen dari UIA/DOM (jalur cepat tanpa VLM).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct KandidatUia {
    pub label: String,
    pub rect: Rect2,
    pub skor_milli: u16,
    /// "uia" / "dom" — asal kandidat, untuk audit pemanggil.
    pub sumber: String,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PengamatanPilot {
    pub hash_keadaan: String,
    /// Ada perubahan layar/UIA sejak pengamatan terakhir.
    pub berubah: bool,
    pub kandidat: Option<KandidatUia>,
    pub target_label: String,
    pub privasi_nyala: bool,
    pub berhenti_darurat: bool,
    /// Ms sejak input terakhir Bos; None = tidak diketahui.
    pub ms_sejak_input_pengguna: Option<u64>,
    pub tujuan_tercapai: bool,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum KeputusanPilot {
    /// Layar masih loading/tidak berubah: tunggu backoff.
    Tunggu {
        ms: u64,
        alasan: String,
    },
    /// Bos sedang aktif memakai komputer: jangan ganggu.
    Tunda {
        ms: u64,
        alasan: String,
    },
    /// Kandidat UIA/DOM cukup yakin: tanpa VLM.
    JalurCepat {
        kandidat: KandidatUia,
    },
    /// Buntu di jalur cepat: tanya VLM loopback atas crop.
    VlmCrop {
        alasan: String,
    },
    Berhenti {
        alasan: String,
    },
    Selesai {
        alasan: String,
    },
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum JalurPilot {
    Cepat,
    VlmLokal,
    /// Tidak ada jalur sah (mis. VLM bukan loopback).
    TidakAda,
}

/// Kecocokan label jalur cepat memakai penilai grounding yang
/// sama dengan visual2: beda negasi ("Jangan simpan" vs
/// "Simpan") skor 0 dan potongan kata ("Simpang", "Blokir"
/// untuk "OK", label 1 huruf) di bawah ambang — tidak pernah
/// lolos contains mentah jadi salah target tanpa VLM.
fn label_cocok(label: &str, target: &str) -> bool {
    label_match_milli(target, label) >= GROUND_THRESHOLD_MILLI
}

/// Keputusan hybrid murni. VLM hanya sah loopback lokal —
/// privasi nyala tidak menutupnya (gambar tidak keluar
/// mesin), tetapi VLM non-loopback tidak pernah dipakai,
/// privasi nyala atau mati.
pub fn pilih_jalur(
    kandidat: Option<&KandidatUia>,
    target_label: &str,
    privasi_nyala: bool,
    vlm_loopback: bool,
    ambang_yakin_uia_milli: u16,
) -> JalurPilot {
    if let Some(k) = kandidat {
        if k.skor_milli >= ambang_yakin_uia_milli && label_cocok(&k.label, target_label) {
            return JalurPilot::Cepat;
        }
    }
    let _ = privasi_nyala; // loopback tetap boleh saat privasi
    if vlm_loopback {
        JalurPilot::VlmLokal
    } else {
        JalurPilot::TidakAda
    }
}

#[derive(Debug, Clone)]
pub struct MesinPilot {
    konfig: KonfigPilot,
    iterasi: u32,
    tanpa_progres: u32,
    hash_terakhir: Option<String>,
    aksi_terakhir: Option<String>,
    gagal_aksi_sama: u32,
    /// Kegagalan beruntun tanpa progres apa pun nama aksinya:
    /// aksi gagal bergantian (A->B->A) tetap membuka circuit.
    gagal_beruntun: u32,
    circuit_terbuka: bool,
    tunggu_ms: u64,
}

impl MesinPilot {
    pub fn new(konfig: KonfigPilot) -> Self {
        Self {
            tunggu_ms: konfig.tunggu_awal_ms.max(1),
            konfig,
            iterasi: 0,
            tanpa_progres: 0,
            hash_terakhir: None,
            aksi_terakhir: None,
            gagal_aksi_sama: 0,
            gagal_beruntun: 0,
            circuit_terbuka: false,
        }
    }

    pub fn iterasi(&self) -> u32 {
        self.iterasi
    }

    /// Catat hasil aksi yang dieksekusi pemanggil. Aksi sama
    /// gagal berulang membuka circuit breaker.
    pub fn catat_hasil_aksi(&mut self, aksi: &str, berhasil: bool) {
        if berhasil {
            self.gagal_aksi_sama = 0;
            self.gagal_beruntun = 0;
            self.tanpa_progres = 0;
            self.aksi_terakhir = Some(aksi.to_string());
            return;
        }
        if self.aksi_terakhir.as_deref() == Some(aksi) {
            self.gagal_aksi_sama += 1;
        } else {
            self.gagal_aksi_sama = 1;
            self.aksi_terakhir = Some(aksi.to_string());
        }
        self.gagal_beruntun += 1;
        if self.gagal_aksi_sama >= self.konfig.maks_tanpa_progres.max(1)
            || self.gagal_beruntun >= self.konfig.maks_tanpa_progres.max(1)
        {
            self.circuit_terbuka = true;
        }
    }

    pub fn langkah(&mut self, obs: &PengamatanPilot) -> KeputusanPilot {
        if obs.berhenti_darurat {
            return KeputusanPilot::Berhenti {
                alasan: "berhenti darurat aktif".to_string(),
            };
        }
        if obs.tujuan_tercapai {
            return KeputusanPilot::Selesai {
                alasan: "tujuan tercapai".to_string(),
            };
        }
        if self.circuit_terbuka {
            return KeputusanPilot::Berhenti {
                alasan: "circuit breaker: aksi sama gagal berulang tanpa progres".to_string(),
            };
        }
        if self.iterasi >= self.konfig.maks_iterasi {
            return KeputusanPilot::Berhenti {
                alasan: format!("batas iterasi total {} tercapai", self.konfig.maks_iterasi),
            };
        }
        self.iterasi += 1;

        if let Some(ms) = obs.ms_sejak_input_pengguna {
            if ms < self.konfig.ambang_input_pengguna_ms {
                return KeputusanPilot::Tunda {
                    ms: self.konfig.ambang_input_pengguna_ms - ms,
                    alasan: "pengguna sedang aktif".to_string(),
                };
            }
        }

        let hash_sama = self.hash_terakhir.as_deref() == Some(obs.hash_keadaan.as_str());
        if !obs.berubah || hash_sama {
            self.tanpa_progres += 1;
            self.hash_terakhir = Some(obs.hash_keadaan.clone());
            if self.tanpa_progres >= self.konfig.maks_tanpa_progres.max(1) {
                self.circuit_terbuka = true;
                return KeputusanPilot::Berhenti {
                    alasan: "circuit breaker: keadaan tidak berubah tanpa progres".to_string(),
                };
            }
            let ms = self.tunggu_ms.min(self.konfig.tunggu_maks_ms.max(1));
            self.tunggu_ms = self
                .tunggu_ms
                .saturating_mul(2)
                .min(self.konfig.tunggu_maks_ms.max(1));
            return KeputusanPilot::Tunggu {
                ms,
                alasan: "layar belum berubah (loading)".to_string(),
            };
        }
        self.tanpa_progres = 0;
        self.tunggu_ms = self.konfig.tunggu_awal_ms.max(1);
        self.hash_terakhir = Some(obs.hash_keadaan.clone());

        match pilih_jalur(
            obs.kandidat.as_ref(),
            &obs.target_label,
            obs.privasi_nyala,
            true, // klien VLM pilot hanya loopback (divalidasi)
            self.konfig.ambang_yakin_uia_milli,
        ) {
            JalurPilot::Cepat => KeputusanPilot::JalurCepat {
                kandidat: obs.kandidat.clone().expect("jalur cepat ada kandidat"),
            },
            JalurPilot::VlmLokal => KeputusanPilot::VlmCrop {
                alasan: "kandidat UIA/DOM tidak cukup yakin".to_string(),
            },
            JalurPilot::TidakAda => KeputusanPilot::Berhenti {
                alasan: "tidak ada jalur sah: VLM wajib loopback lokal".to_string(),
            },
        }
    }
}

// ---------------------------------------------------------------------
// Crop wilayah berubah + paket SoM lokal
// ---------------------------------------------------------------------

#[derive(Debug, Clone, PartialEq)]
pub struct CropPilot {
    pub gambar: RgbaImage,
    /// Wilayah crop pada koordinat gambar asal.
    pub wilayah: Rect2,
    /// Skala gambar crop terhadap wilayah (permille, <=1000).
    pub skala_milli: u32,
    /// Marks di dalam crop, koordinat sudah digeser+diskala.
    pub marks: Vec<Mark>,
}

/// Potong union dirty rect + margin, perkecil sisi terpanjang
/// ke `sisi_maks` (dijepit 512..=672, tidak pernah upscale).
/// Dirty kosong = seluruh gambar (VLM buntu tanpa perubahan
/// tetap melihat konteks utuh, tetap dibatasi sisi maks).
pub fn buat_crop(
    image: &RgbaImage,
    dirty: &[Rect2],
    marks: &[Mark],
    margin: u32,
    sisi_maks: u32,
) -> Option<CropPilot> {
    if image.width == 0 || image.height == 0 {
        return None;
    }
    let sisi_maks = sisi_maks.clamp(512, 672);
    let bounds = Rect2 {
        x: 0,
        y: 0,
        w: image.width,
        h: image.height,
    };
    let union = dirty
        .iter()
        .copied()
        .reduce(|a, b| a.union(b))
        .unwrap_or(bounds);
    let wilayah = union.expanded(margin, margin).intersection(bounds)?;
    let potong = image.crop(wilayah).ok()?;
    let terpanjang = potong.width.max(potong.height);
    let (gambar, skala_milli) = if terpanjang > sisi_maks {
        let skala = f64::from(sisi_maks) / f64::from(terpanjang);
        let w = ((f64::from(potong.width) * skala).round() as u32).max(1);
        let h = ((f64::from(potong.height) * skala).round() as u32).max(1);
        let mut pixels = Vec::with_capacity(w as usize * h as usize * 4);
        for y in 0..h {
            let sy = (u64::from(y) * u64::from(potong.height) / u64::from(h)) as u32;
            for x in 0..w {
                let sx = (u64::from(x) * u64::from(potong.width) / u64::from(w)) as u32;
                pixels.extend_from_slice(&potong.pixel(sx, sy).unwrap_or([0, 0, 0, 255]));
            }
        }
        (
            RgbaImage {
                width: w,
                height: h,
                pixels,
                origin_x: potong.origin_x,
                origin_y: potong.origin_y,
            },
            (skala * 1000.0).round() as u32,
        )
    } else {
        (potong, 1000)
    };
    let skala_rect = |r: Rect2| -> Option<Rect2> {
        let iris = r.intersection(wilayah)?;
        let x = ((i64::from(iris.x) - i64::from(wilayah.x)) * i64::from(skala_milli) / 1000) as i32;
        let y = ((i64::from(iris.y) - i64::from(wilayah.y)) * i64::from(skala_milli) / 1000) as i32;
        let w = ((u64::from(iris.w) * u64::from(skala_milli)) / 1000).max(1) as u32;
        let h = ((u64::from(iris.h) * u64::from(skala_milli)) / 1000).max(1) as u32;
        Rect2::new(
            x.clamp(0, gambar.width.saturating_sub(1) as i32),
            y.clamp(0, gambar.height.saturating_sub(1) as i32),
            w.min(gambar.width),
            h.min(gambar.height),
        )
    };
    let marks_crop: Vec<Mark> = marks
        .iter()
        .filter_map(|m| {
            let rect = skala_rect(m.rect)?;
            Some(Mark {
                id: m.id,
                rect,
                normalized: rect.normalized_1000(gambar.width, gambar.height),
                label: m.label.clone(),
                label_rect: m.label_rect.and_then(skala_rect),
                score_milli: m.score_milli,
                sources: m.sources,
            })
        })
        .collect();
    Some(CropPilot {
        gambar,
        wilayah,
        skala_milli,
        marks: marks_crop,
    })
}

/// Paket SoM crop untuk VLM **loopback lokal saja**. Berbeda
/// dari `buat_paket_som` untuk guru cloud (yang menolak saat
/// Mode Privasi nyala), jalur ini boleh saat privasi karena
/// gambar tidak keluar mesin — pemanggil wajib melewati
/// `KlienVlm` yang memvalidasi URL loopback. Redaksi wilayah
/// label sensitif tetap berlaku penuh di dalam paket.
pub fn paket_som_lokal(crop: &CropPilot) -> Option<PaketSom> {
    buat_paket_som(&crop.gambar, &crop.marks, false)
}

/// Titik crop (koordinat gambar crop) -> titik gambar asal.
pub fn titik_ke_asal(crop: &CropPilot, x: u32, y: u32) -> (i32, i32) {
    let skala = i64::from(crop.skala_milli.max(1));
    // Clamp ke dalam wilayah asal: skala bulat tidak boleh
    // mendorong titik tepi kanan/bawah keluar wilayah.
    let maks_x = (crop.wilayah.right() - 1).max(i64::from(crop.wilayah.x));
    let maks_y = (crop.wilayah.bottom() - 1).max(i64::from(crop.wilayah.y));
    (
        (i64::from(crop.wilayah.x) + i64::from(x) * 1000 / skala)
            .clamp(i64::from(crop.wilayah.x), maks_x) as i32,
        (i64::from(crop.wilayah.y) + i64::from(y) * 1000 / skala)
            .clamp(i64::from(crop.wilayah.y), maks_y) as i32,
    )
}

// ---------------------------------------------------------------------
// Klien VLM Ollama loopback saja
// ---------------------------------------------------------------------

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct KonfigVlm {
    pub url: String,
    pub model: String,
    /// keep_alive Ollama (detik): model tetap di memori antar
    /// iterasi supaya cold start 5-10 detik tidak berulang.
    pub keep_alive_detik: i64,
    /// Plafon token jawaban VLM (dijepit 48..=64 saat kirim):
    /// cukup untuk JSON mark, tanpa celoteh.
    pub num_predict: u32,
}

impl Default for KonfigVlm {
    fn default() -> Self {
        Self {
            url: "http://127.0.0.1:11434".to_string(),
            model: "qwen2.5vl:7b".to_string(),
            keep_alive_detik: 300,
            num_predict: 64,
        }
    }
}

impl KonfigVlm {
    /// Dari env `SEMAR_VLM_URL` / `SEMAR_VLM_MODEL` (opsional).
    pub fn dari_env() -> Self {
        let bawaan = Self::default();
        Self {
            url: std::env::var("SEMAR_VLM_URL")
                .ok()
                .filter(|v| !v.trim().is_empty())
                .unwrap_or(bawaan.url),
            model: std::env::var("SEMAR_VLM_MODEL")
                .ok()
                .filter(|v| !v.trim().is_empty())
                .unwrap_or(bawaan.model),
            keep_alive_detik: std::env::var("SEMAR_VLM_KEEP_ALIVE")
                .ok()
                .and_then(|v| v.trim().parse::<i64>().ok())
                .unwrap_or(bawaan.keep_alive_detik),
            num_predict: std::env::var("SEMAR_VLM_NUM_PREDICT")
                .ok()
                .and_then(|v| v.trim().parse::<u32>().ok())
                .unwrap_or(bawaan.num_predict),
        }
    }
}

/// Validasi URL VLM: hanya http loopback persis
/// (127.0.0.1 / localhost / [::1]), port bukan HUD/CDP,
/// tanpa kredensial/query/fragment. Mengembalikan endpoint
/// `/api/chat` ternormalisasi. Cloud tidak pernah lolos.
pub fn validasi_url_vlm(url: &str) -> Result<String, String> {
    let url = url.trim().trim_end_matches('/');
    if url.is_empty()
        || url
            .chars()
            .any(|c| c.is_whitespace() || c.is_control() || c == '\\' || c == '"')
        || url.contains('?')
        || url.contains('#')
    {
        return Err(
            "URL VLM tidak sah; wajib http loopback lokal, contoh http://127.0.0.1:11434"
                .to_string(),
        );
    }
    let Some((skema, host, port)) = crate::otak::urai_url(url) else {
        return Err(
            "URL VLM tidak sah; wajib http loopback lokal, contoh http://127.0.0.1:11434"
                .to_string(),
        );
    };
    if skema != "http" || crate::otak::kelas_host(&host) != crate::otak::KelasHost::Loopback {
        return Err(
            "VLM pilot hanya loopback lokal (127.0.0.1/localhost/[::1]); alamat cloud/luar ditolak"
                .to_string(),
        );
    }
    if port == crate::otak::PORT_DEBUG_CHROME || crate::otak::port_hud_hidup(port) {
        return Err("Port VLM menunjuk panel SEMAR/debug Chrome; ditolak".to_string());
    }
    // Jalur hanya boleh kosong atau /api/chat persis.
    let sesudah_otoritas = url
        .split_once("://")
        .map(|(_, sisa)| sisa)
        .unwrap_or("")
        .split_once('/')
        .map(|(_, jalur)| jalur)
        .unwrap_or("");
    if !sesudah_otoritas.is_empty() && sesudah_otoritas != "api/chat" {
        return Err("Jalur URL VLM hanya boleh kosong atau /api/chat".to_string());
    }
    let host_tampil = if host.contains(':') {
        format!("[{host}]")
    } else {
        host
    };
    Ok(format!("http://{host_tampil}:{port}/api/chat"))
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct JawabanVlm {
    pub mark_id: u32,
    /// Koordinat piksel di dalam gambar crop.
    pub x: u32,
    pub y: u32,
    pub yakin_milli: u16,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum HasilVlm {
    Titik(JawabanVlm),
    TidakYakin,
    /// Dibatalkan Berhenti Darurat di tengah panggilan —
    /// terbedakan dari fallback biasa, tidak di-retry.
    Dibatalkan,
    /// Fallback jujur: alasan kenapa jawaban tidak dipakai.
    Fallback(String),
}

/// Parser JSON datar ketat untuk jawaban VLM: hanya objek
/// satu lapis, kunci dikenal, tanpa duplikat/sisa teks.
fn parse_objek_datar(teks: &str) -> Option<Vec<(String, String)>> {
    let t = teks.trim();
    let dalam = t.strip_prefix('{')?.strip_suffix('}')?;
    let mut hasil: Vec<(String, String)> = Vec::new();
    let mut sisa = dalam.trim();
    if sisa.is_empty() {
        return Some(hasil);
    }
    loop {
        let sisa2 = sisa.strip_prefix('"')?;
        let akhir_kunci = sisa2.find('"')?;
        let kunci = &sisa2[..akhir_kunci];
        if kunci.is_empty() || hasil.iter().any(|(k, _)| k == kunci) {
            return None;
        }
        let sesudah = sisa2[akhir_kunci + 1..]
            .trim_start()
            .strip_prefix(':')?
            .trim_start();
        // Nilai: string / angka / true / false, tanpa sarang.
        let (nilai, ekor) = if let Some(isi) = sesudah.strip_prefix('"') {
            let akhir = isi.find('"')?;
            (format!("\"{}\"", &isi[..akhir]), &isi[akhir + 1..])
        } else {
            let akhir = sesudah
                .find(|c: char| c == ',' || c.is_whitespace())
                .unwrap_or(sesudah.len());
            let token = &sesudah[..akhir];
            if token.is_empty()
                || !token
                    .chars()
                    .all(|c| c.is_ascii_alphanumeric() || matches!(c, '-' | '+' | '.'))
            {
                return None;
            }
            (token.to_string(), &sesudah[akhir..])
        };
        hasil.push((kunci.to_string(), nilai));
        let ekor = ekor.trim_start();
        if ekor.is_empty() {
            return Some(hasil);
        }
        sisa = ekor.strip_prefix(',')?.trim_start();
        if sisa.is_empty() {
            return None;
        }
    }
}

/// Parse + validasi ketat jawaban VLM terhadap marks crop.
/// Mark tak dikenal, koordinat di luar crop, yakin di bawah
/// ambang, atau bentuk meleset = Fallback/TidakYakin jujur,
/// tidak pernah ditebak jadi titik klik.
pub fn parse_jawaban_vlm(
    teks: &str,
    marks: &[Mark],
    lebar_crop: u32,
    tinggi_crop: u32,
    ambang_yakin_milli: u16,
) -> HasilVlm {
    let Some(pasangan) = parse_objek_datar(teks) else {
        return HasilVlm::Fallback("jawaban VLM bukan JSON datar yang sah".to_string());
    };
    let ambil = |kunci: &str| {
        pasangan
            .iter()
            .find(|(k, _)| k == kunci)
            .map(|(_, v)| v.as_str())
    };
    if pasangan
        .iter()
        .any(|(k, _)| !matches!(k.as_str(), "mark_id" | "x" | "y" | "yakin" | "tidak_yakin"))
    {
        return HasilVlm::Fallback("jawaban VLM memuat kunci tak dikenal".to_string());
    }
    if ambil("tidak_yakin") == Some("true") {
        return HasilVlm::TidakYakin;
    }
    if ambil("tidak_yakin").is_some_and(|v| v != "false") {
        return HasilVlm::Fallback("field tidak_yakin VLM tidak sah".to_string());
    }
    let (Some(mark_id), Some(x), Some(y), Some(yakin)) = (
        ambil("mark_id").and_then(|v| v.parse::<u32>().ok()),
        ambil("x").and_then(|v| v.parse::<u32>().ok()),
        ambil("y").and_then(|v| v.parse::<u32>().ok()),
        ambil("yakin").and_then(|v| v.parse::<f64>().ok()),
    ) else {
        return HasilVlm::Fallback("jawaban VLM kehilangan mark_id/x/y/yakin yang sah".to_string());
    };
    if !yakin.is_finite() || !(0.0..=1.0).contains(&yakin) {
        return HasilVlm::Fallback("nilai yakin VLM di luar 0..=1".to_string());
    }
    let yakin_milli = (yakin * 1000.0).round() as u16;
    if yakin_milli < ambang_yakin_milli {
        return HasilVlm::TidakYakin;
    }
    // Paket SoM hanya menggambar/mendaftar 64 mark pertama,
    // jadi pencarian dibatasi ke situ agar konsisten: mark
    // ke-65+ tidak pernah terlihat VLM dan tidak boleh dipilih.
    let Some(mark) = marks[..marks.len().min(64)]
        .iter()
        .find(|m| m.id == mark_id)
    else {
        return HasilVlm::Fallback(format!("VLM menyebut mark {mark_id} yang tidak ada"));
    };
    if x >= lebar_crop || y >= tinggi_crop {
        return HasilVlm::Fallback("koordinat VLM di luar crop".to_string());
    }
    // Mark sensitif sudah dihitamkan/diredaksi di paket SoM:
    // VLM tidak boleh memilihnya jadi target klik.
    if contains_secret(&mark.label) || redact_sensitive(&mark.label) != mark.label {
        return HasilVlm::Fallback(format!(
            "VLM memilih mark {mark_id} yang teredaksi; ditolak"
        ));
    }
    // Koordinat mentah VLM tidak dipercaya (halusinasi/injeksi
    // teks layar bisa menunjuk tombol lain di crop yang sama):
    // titik klik diturunkan deterministik dari rect mark yang
    // dipilih — pusat label OCR bila ada, selain itu pusat
    // rect — terjepit di dalam crop. VLM hanya memilih mark.
    let target = mark
        .label_rect
        .filter(|r| mark.rect.intersection(*r).is_some())
        .unwrap_or(mark.rect);
    let (cx, cy) = target.center();
    HasilVlm::Titik(JawabanVlm {
        mark_id,
        x: cx.clamp(0, lebar_crop.saturating_sub(1) as i32) as u32,
        y: cy.clamp(0, tinggi_crop.saturating_sub(1) as i32) as u32,
        yakin_milli,
    })
}

/// Watchdog panggilan VLM pilot: jauh di bawah --max-time
/// curl bawaan supaya Ollama lambat tidak menggantung loop.
pub const TIMEOUT_VLM_PILOT: std::time::Duration = std::time::Duration::from_secs(5);

/// Watchdog warm-up VLM lokal: cold start memuat model bisa
/// puluhan detik di laptop kecil.
pub const TIMEOUT_HANGATKAN_VLM: std::time::Duration = std::time::Duration::from_secs(120);

/// --max-time curl warm-up: wajib di atas watchdog 120 detik
/// (margin 10 detik), kalau tidak curl bawaan 16 detik
/// memotong cold start sebelum watchdog-nya sendiri habis.
pub const MAX_TIME_HANGATKAN_VLM_DETIK: u64 = 130;

pub struct KlienVlm {
    konfig: KonfigVlm,
    transport: Arc<dyn Transport>,
    ambang_yakin_milli: u16,
    timeout: std::time::Duration,
}

impl KlienVlm {
    pub fn new(konfig: KonfigVlm, transport: Arc<dyn Transport>) -> Self {
        Self {
            konfig,
            transport,
            ambang_yakin_milli: KonfigPilot::default().ambang_yakin_vlm_milli,
            timeout: TIMEOUT_VLM_PILOT,
        }
    }

    /// Klien nyata: CurlTransport abortable bawaan.
    pub fn nyata(konfig: KonfigVlm) -> Self {
        Self::new(
            konfig,
            Arc::new(crate::otak::CurlTransport::default()) as Arc<dyn Transport>,
        )
    }

    pub fn dengan_ambang_yakin(mut self, ambang_yakin_milli: u16) -> Self {
        self.ambang_yakin_milli = ambang_yakin_milli;
        self
    }

    pub fn dengan_timeout(mut self, timeout: std::time::Duration) -> Self {
        self.timeout = timeout;
        self
    }

    pub fn konfig(&self) -> &KonfigVlm {
        &self.konfig
    }

    /// Panaskan model di memori Ollama (keep_alive) supaya
    /// iterasi pilot pertama tidak membayar cold start.
    /// Mengembalikan latensi warm-up ms. Gagal jujur bila
    /// Ollama/model tidak ada; pemanggil boleh tetap mencoba
    /// jalur cepat UIA/DOM tanpa VLM.
    pub fn hangatkan(&self, abort: &AtomicBool) -> Result<f64, String> {
        self.hangatkan_cek(&|| abort.load(std::sync::atomic::Ordering::SeqCst))
    }

    /// Warm-up dengan predikat abort gabungan (darurat/batal tugas).
    pub fn hangatkan_cek(&self, abort: &dyn Fn() -> bool) -> Result<f64, String> {
        let endpoint = validasi_url_vlm(&self.konfig.url)?;
        if self.konfig.model.trim().is_empty() {
            return Err("model VLM kosong (SEMAR_VLM_MODEL)".to_string());
        }
        let body = format!(
            "{{\"model\":{},\"messages\":[{{\"role\":\"user\",\"content\":\"ok\"}}],\"stream\":false,\"keep_alive\":{},\"options\":{{\"temperature\":0,\"num_predict\":1}}}}",
            escape_json(&self.konfig.model),
            self.konfig.keep_alive_detik,
        );
        let spec = HttpRequestSpec {
            method: "POST",
            url: endpoint,
            headers: vec![("Content-Type".to_string(), "application/json".to_string())],
            body,
            max_time_detik: Some(MAX_TIME_HANGATKAN_VLM_DETIK),
        };
        let mulai = Instant::now();
        // Cold start memuat model bisa puluhan detik di laptop
        // kecil: watchdog warm-up jauh lebih longgar dari
        // watchdog iterasi, tetap abortable Berhenti Darurat.
        match crate::otak::send_watchdog_cek(
            &self.transport,
            &spec,
            TIMEOUT_HANGATKAN_VLM,
            "VLM lokal (warm-up)",
            abort,
        ) {
            Ok((200..=299, _)) => Ok(mulai.elapsed().as_secs_f64() * 1000.0),
            Ok((kode, _)) => Err(format!(
                "warm-up VLM lokal HTTP {kode}; periksa Ollama/model {} di komputer ini",
                self.konfig.model
            )),
            Err(alasan) => Err(alasan
                .strip_prefix("TIMEOUT:")
                .unwrap_or(&alasan)
                .to_string()),
        }
    }

    /// Tanya VLM lokal atas paket SoM crop. URL divalidasi
    /// loopback sebelum apa pun dikirim; abort Berhenti
    /// Darurat membatalkan panggilan di tengah jalan.
    pub fn tanya(
        &self,
        paket: &PaketSom,
        crop: &CropPilot,
        tujuan: &str,
        abort: &AtomicBool,
    ) -> HasilVlm {
        self.tanya_cek(paket, crop, tujuan, &|| {
            abort.load(std::sync::atomic::Ordering::SeqCst)
        })
    }

    /// Tanya dengan predikat abort gabungan (darurat/batal tugas).
    pub fn tanya_cek(
        &self,
        paket: &PaketSom,
        crop: &CropPilot,
        tujuan: &str,
        abort: &dyn Fn() -> bool,
    ) -> HasilVlm {
        let endpoint = match validasi_url_vlm(&self.konfig.url) {
            Ok(e) => e,
            Err(alasan) => return HasilVlm::Fallback(alasan),
        };
        if self.konfig.model.trim().is_empty() {
            return HasilVlm::Fallback("model VLM kosong (SEMAR_VLM_MODEL)".to_string());
        }
        let skema = "{\"anyOf\":[{\"type\":\"object\",\"properties\":{\"mark_id\":{\"type\":\"integer\"},\"x\":{\"type\":\"integer\"},\"y\":{\"type\":\"integer\"},\"yakin\":{\"type\":\"number\"}},\"required\":[\"mark_id\",\"x\",\"y\",\"yakin\"],\"additionalProperties\":false},{\"type\":\"object\",\"properties\":{\"tidak_yakin\":{\"type\":\"boolean\"}},\"required\":[\"tidak_yakin\"],\"additionalProperties\":false}]}";
        let tujuan_aman = redact_sensitive(tujuan);
        let user = format!(
            "Tujuan: {tujuan_aman}\nGambar crop {}x{} piksel dengan tanda bernomor:\n{}\nBalas HANYA JSON {{\"mark_id\":N,\"x\":X,\"y\":Y,\"yakin\":0.0-1.0}} dengan koordinat piksel di dalam crop, atau {{\"tidak_yakin\":true}} bila ragu.",
            crop.gambar.width, crop.gambar.height, paket.daftar_tanda
        );
        let body = format!(
            "{{\"model\":{},\"messages\":[{{\"role\":\"system\",\"content\":{}}},{{\"role\":\"user\",\"content\":{},\"images\":[{}]}}],\"stream\":false,\"keep_alive\":{},\"format\":{},\"options\":{{\"temperature\":0,\"num_predict\":{}}}}}",
            escape_json(&self.konfig.model),
            escape_json("VLM penunjuk elemen SEMAR. Jawab hanya JSON sesuai skema."),
            escape_json(&user),
            escape_json(&paket.png_base64),
            self.konfig.keep_alive_detik,
            skema,
            self.konfig.num_predict.clamp(48, 64),
        );
        let spec = HttpRequestSpec {
            method: "POST",
            url: endpoint,
            headers: vec![("Content-Type".to_string(), "application/json".to_string())],
            body,
            // --max-time tidak boleh di bawah watchdog klien
            // (dengan_timeout bisa menaikkannya melewati 16).
            max_time_detik: Some(self.timeout.as_secs().saturating_add(5).max(16)),
        };
        match crate::otak::send_watchdog_cek(
            &self.transport,
            &spec,
            self.timeout,
            "VLM lokal",
            abort,
        ) {
            Ok((200..=299, badan)) => {
                match crate::otak::extract_reply(crate::otak::Provider::Lokal, &badan) {
                    Ok(teks) => parse_jawaban_vlm(
                        &teks,
                        &crop.marks,
                        crop.gambar.width,
                        crop.gambar.height,
                        self.ambang_yakin_milli,
                    ),
                    Err(alasan) => HasilVlm::Fallback(alasan),
                }
            }
            Ok((kode, _)) => HasilVlm::Fallback(format!(
                "VLM lokal menjawab HTTP {kode}; periksa Ollama/model {} di komputer ini",
                self.konfig.model
            )),
            Err(alasan) if crate::otak::is_abort(&alasan) => HasilVlm::Dibatalkan,
            Err(alasan) => HasilVlm::Fallback(
                alasan
                    .strip_prefix("TIMEOUT:")
                    .unwrap_or(&alasan)
                    .to_string(),
            ),
        }
    }
}

// ---------------------------------------------------------------------
// Latensi per tahap + golden pilot mock
// ---------------------------------------------------------------------

#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub struct SampelLatensi {
    pub capture_diff_ms: f64,
    pub som_ms: f64,
    pub vlm_ms: f64,
    pub aksi_ms: f64,
    pub total_ms: f64,
}

#[derive(Debug, Clone, Default)]
pub struct LaporanLatensiPilot {
    pub sampel: Vec<SampelLatensi>,
    /// True bila angka dari mock/sintetis, bukan laptop nyata.
    pub mock: bool,
}

fn persentil(mut nilai: Vec<f64>, p: f64) -> f64 {
    if nilai.is_empty() {
        return 0.0;
    }
    nilai.sort_by(|a, b| a.partial_cmp(b).unwrap_or(std::cmp::Ordering::Equal));
    let peringkat = ((p / 100.0) * nilai.len() as f64).ceil() as usize;
    nilai[peringkat.saturating_sub(1).min(nilai.len() - 1)]
}

impl LaporanLatensiPilot {
    pub fn p50_total(&self) -> f64 {
        persentil(self.sampel.iter().map(|s| s.total_ms).collect(), 50.0)
    }
    pub fn p95_total(&self) -> f64 {
        persentil(self.sampel.iter().map(|s| s.total_ms).collect(), 95.0)
    }

    fn tahap_json(&self, nama: &str, ambil: fn(&SampelLatensi) -> f64) -> String {
        let nilai: Vec<f64> = self.sampel.iter().map(ambil).collect();
        format!(
            "\"{nama}\":{{\"p50_ms\":{:.3},\"p95_ms\":{:.3}}}",
            persentil(nilai.clone(), 50.0),
            persentil(nilai, 95.0)
        )
    }

    pub fn json(&self) -> String {
        format!(
            "{{\"mock\":{},\"sampel\":{},\"target_p95_ms\":2000,\"p95_total_ms\":{:.3},\"lulus_target\":{},{},{},{},{},\"total\":{{\"p50_ms\":{:.3},\"p95_ms\":{:.3}}}}}",
            self.mock,
            self.sampel.len(),
            self.p95_total(),
            self.p95_total() < 2000.0,
            self.tahap_json("capture_diff", |s| s.capture_diff_ms),
            self.tahap_json("som", |s| s.som_ms),
            self.tahap_json("vlm", |s| s.vlm_ms),
            self.tahap_json("aksi", |s| s.aksi_ms),
            self.p50_total(),
            self.p95_total(),
        )
    }

    pub fn ringkasan(&self) -> String {
        format!(
            "pilot {} sampel={} p50={:.1}ms p95={:.1}ms target<2000ms {}",
            if self.mock { "mock" } else { "nyata" },
            self.sampel.len(),
            self.p50_total(),
            self.p95_total(),
            if self.p95_total() < 2000.0 {
                "lulus"
            } else {
                "belum lulus"
            }
        )
    }
}

#[derive(Debug, Clone)]
pub struct LaporanGoldenPilot {
    pub latensi: LaporanLatensiPilot,
    pub iterasi: u32,
    pub jalur_cepat: u32,
    pub vlm_mock: u32,
    pub selesai: bool,
}

impl LaporanGoldenPilot {
    pub fn json(&self) -> String {
        format!(
            "{{\"mock\":true,\"iterasi\":{},\"jalur_cepat\":{},\"vlm_mock\":{},\"selesai\":{},\"latensi\":{}}}",
            self.iterasi,
            self.jalur_cepat,
            self.vlm_mock,
            self.selesai,
            self.latensi.json()
        )
    }
    pub fn ringkasan(&self) -> String {
        format!(
            "golden pilot mock: iterasi={} jalur_cepat={} vlm_mock={} selesai={}; {}",
            self.iterasi,
            self.jalur_cepat,
            self.vlm_mock,
            self.selesai,
            self.latensi.ringkasan()
        )
    }
}

struct TransportMockVlm;
impl Transport for TransportMockVlm {
    fn send(&self, _spec: &HttpRequestSpec) -> Result<(u16, String), String> {
        Ok((
            200,
            "{\"message\":{\"role\":\"assistant\",\"content\":\"{\\\"mark_id\\\":1,\\\"x\\\":10,\\\"y\\\":10,\\\"yakin\\\":0.9}\"}}"
                .to_string(),
        ))
    }
}

/// Golden pilot deterministik: gambar sintetis berubah,
/// separuh iterasi jalur cepat UIA, separuh VLM mock.
/// Angka latensi terukur nyata di mesin ini tetapi seluruh
/// bebannya mock/sintetis — dilabeli mock, bukan klaim
/// latensi laptop/VLM nyata.
pub fn golden_pilot_mock() -> LaporanGoldenPilot {
    let konfig = KonfigPilot::default();
    let mut mesin = MesinPilot::new(konfig);
    let klien = KlienVlm::new(
        KonfigVlm::default(),
        Arc::new(TransportMockVlm) as Arc<dyn Transport>,
    );
    let abort = AtomicBool::new(false);
    let mut latensi = LaporanLatensiPilot {
        sampel: Vec::new(),
        mock: true,
    };
    let (mut jalur_cepat, mut vlm_mock, mut selesai) = (0u32, 0u32, false);
    let mut sebelum = RgbaImage::filled(480, 300, [24, 24, 32, 255]).expect("gambar sintetis");
    for i in 0..24u32 {
        let mulai_total = Instant::now();
        // Tombol sintetis berpindah tiap iterasi.
        let mut sesudah = RgbaImage::filled(480, 300, [24, 24, 32, 255]).expect("gambar sintetis");
        let tombol = Rect2 {
            x: 32 + (i as i32 * 13) % 340,
            y: 44 + (i as i32 * 9) % 190,
            w: 80,
            h: 36,
        };
        sesudah.fill_rect(tombol, [220, 120, 40, 255]);

        let t = Instant::now();
        let diff = diff_dirty(&sebelum, &sesudah, &KonfigDiff::default());
        let hash = hash_keadaan(&sesudah, None);
        let capture_diff_ms = t.elapsed().as_secs_f64() * 1000.0;

        let kandidat = if i % 2 == 0 {
            Some(KandidatUia {
                label: "Simpan".to_string(),
                rect: tombol,
                skor_milli: 920,
                sumber: "uia".to_string(),
            })
        } else {
            Some(KandidatUia {
                label: "Lainnya".to_string(),
                rect: tombol,
                skor_milli: 300,
                sumber: "uia".to_string(),
            })
        };
        let obs = PengamatanPilot {
            hash_keadaan: hash,
            berubah: diff.berubah(),
            kandidat,
            target_label: "Simpan".to_string(),
            privasi_nyala: true,
            berhenti_darurat: false,
            ms_sejak_input_pengguna: Some(10_000),
            tujuan_tercapai: i == 23,
        };
        let (mut som_ms, mut vlm_ms) = (0.0, 0.0);
        let t_aksi = Instant::now();
        match mesin.langkah(&obs) {
            KeputusanPilot::JalurCepat { kandidat } => {
                jalur_cepat += 1;
                let _titik = kandidat.rect.center();
                mesin.catat_hasil_aksi("klik_uia", true);
            }
            KeputusanPilot::VlmCrop { .. } => {
                let marks = vec![Mark {
                    id: 1,
                    rect: tombol,
                    normalized: tombol.normalized_1000(480, 300),
                    label: "Simpan".to_string(),
                    label_rect: None,
                    score_milli: 700,
                    sources: 1,
                }];
                let t_som = Instant::now();
                let crop = buat_crop(&sesudah, &diff.rects, &marks, 24, 672);
                let paket = crop.as_ref().and_then(paket_som_lokal);
                som_ms = t_som.elapsed().as_secs_f64() * 1000.0;
                if let (Some(crop), Some(paket)) = (crop, paket) {
                    let t_vlm = Instant::now();
                    if let HasilVlm::Titik(jawaban) =
                        klien.tanya(&paket, &crop, "klik Simpan", &abort)
                    {
                        vlm_mock += 1;
                        let _titik = titik_ke_asal(&crop, jawaban.x, jawaban.y);
                        mesin.catat_hasil_aksi("klik_vlm", true);
                    }
                    vlm_ms = t_vlm.elapsed().as_secs_f64() * 1000.0;
                }
            }
            KeputusanPilot::Selesai { .. } => selesai = true,
            _ => {}
        }
        let aksi_ms = t_aksi.elapsed().as_secs_f64() * 1000.0;
        latensi.sampel.push(SampelLatensi {
            capture_diff_ms,
            som_ms,
            vlm_ms,
            aksi_ms,
            total_ms: mulai_total.elapsed().as_secs_f64() * 1000.0,
        });
        sebelum = sesudah;
    }
    LaporanGoldenPilot {
        iterasi: mesin.iterasi(),
        latensi,
        jalur_cepat,
        vlm_mock,
        selesai,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn gambar(w: u32, h: u32) -> RgbaImage {
        RgbaImage::filled(w, h, [10, 10, 10, 255]).unwrap()
    }

    #[test]
    fn hangatkan_max_time_curl_di_atas_watchdog_120() {
        // Regresi: watchdog warm-up 120 detik dulu terpotong
        // --max-time curl bawaan 16 detik. Spec warm-up kini
        // membawa max_time sendiri dan argumen curl membuktikannya.
        use std::sync::Mutex;
        struct Perekam(Mutex<Option<HttpRequestSpec>>);
        impl crate::otak::Transport for Perekam {
            fn send(&self, spec: &HttpRequestSpec) -> Result<(u16, String), String> {
                *self.0.lock().unwrap() = Some(spec.clone());
                Ok((200, "{}".to_string()))
            }
        }
        let perekam = Arc::new(Perekam(Mutex::new(None)));
        let klien = KlienVlm::new(
            KonfigVlm::default(),
            Arc::clone(&perekam) as Arc<dyn crate::otak::Transport>,
        );
        klien.hangatkan(&AtomicBool::new(false)).unwrap();
        let spec = perekam.0.lock().unwrap().clone().expect("spec terkirim");
        assert_eq!(spec.max_time_detik, Some(MAX_TIME_HANGATKAN_VLM_DETIK));
        const { assert!(MAX_TIME_HANGATKAN_VLM_DETIK >= 120) };
        let args = crate::otak::CurlTransport::args_untuk(&spec);
        let posisi = args.iter().position(|a| a == "--max-time").unwrap();
        assert_eq!(args[posisi + 1], MAX_TIME_HANGATKAN_VLM_DETIK.to_string());
        // Panggilan biasa tanpa max_time khusus tetap 16 detik.
        let biasa = HttpRequestSpec {
            max_time_detik: None,
            ..spec
        };
        let args = crate::otak::CurlTransport::args_untuk(&biasa);
        let posisi = args.iter().position(|a| a == "--max-time").unwrap();
        assert_eq!(args[posisi + 1], "16");
    }

    #[test]
    fn diff_sama_kosong_berubah_terlokalisir() {
        let a = gambar(256, 192);
        let sama = diff_dirty(&a, &a.clone(), &KonfigDiff::default());
        assert!(!sama.berubah() && sama.rasio_berubah_permille == 0);
        let mut b = a.clone();
        b.fill_rect(
            Rect2 {
                x: 64,
                y: 64,
                w: 64,
                h: 32,
            },
            [250, 250, 250, 255],
        );
        let diff = diff_dirty(&a, &b, &KonfigDiff::default());
        assert!(diff.berubah() && !diff.layar_penuh);
        assert!(diff.rects.iter().all(|r| r.x >= 32 && r.right() <= 160));
        assert!(diff.rasio_berubah_permille > 0 && diff.rasio_berubah_permille < 100);
    }

    #[test]
    fn diff_dimensi_beda_layar_penuh_dan_derau_ditekan() {
        let a = gambar(100, 100);
        let b = gambar(120, 100);
        let diff = diff_dirty(&a, &b, &KonfigDiff::default());
        assert!(diff.layar_penuh && diff.rasio_berubah_permille == 1000);
        // Satu piksel berubah di blok 32x32 di bawah rasio blok.
        let mut c = a.clone();
        c.set_pixel(5, 5, [255, 255, 255, 255]);
        assert!(!diff_dirty(&a, &c, &KonfigDiff::default()).berubah());
    }

    #[test]
    fn pemicu_gabungan_layar_uia() {
        let a = gambar(64, 64);
        let mut b = a.clone();
        b.fill_rect(
            Rect2 {
                x: 0,
                y: 0,
                w: 64,
                h: 64,
            },
            [200, 0, 0, 255],
        );
        let diff = diff_dirty(&a, &b, &KonfigDiff::default());
        assert_eq!(gabung_pemicu(&diff, true), Pemicu::Keduanya);
        assert_eq!(gabung_pemicu(&diff, false), Pemicu::Layar);
        let kosong = diff_dirty(&a, &a.clone(), &KonfigDiff::default());
        assert_eq!(gabung_pemicu(&kosong, true), Pemicu::Uia);
        assert_eq!(gabung_pemicu(&kosong, false), Pemicu::TidakAda);
        let s1 = SinyalUia {
            hash_pohon: "a".into(),
            hash_elemen: "b".into(),
            jumlah_elemen: 3,
        };
        let s2 = SinyalUia {
            hash_elemen: "c".into(),
            ..s1.clone()
        };
        assert!(s2.berubah_dari(Some(&s1)) && !s1.berubah_dari(Some(&s1.clone())));
    }

    fn obs(hash: &str, berubah: bool) -> PengamatanPilot {
        PengamatanPilot {
            hash_keadaan: hash.to_string(),
            berubah,
            kandidat: Some(KandidatUia {
                label: "Simpan".into(),
                rect: Rect2 {
                    x: 0,
                    y: 0,
                    w: 10,
                    h: 10,
                },
                skor_milli: 900,
                sumber: "uia".into(),
            }),
            target_label: "Simpan".into(),
            privasi_nyala: false,
            berhenti_darurat: false,
            ms_sejak_input_pengguna: Some(99_999),
            tujuan_tercapai: false,
        }
    }

    #[test]
    fn loop_tunggu_backoff_lalu_circuit() {
        let mut mesin = MesinPilot::new(KonfigPilot {
            maks_tanpa_progres: 3,
            ..KonfigPilot::default()
        });
        assert!(matches!(
            mesin.langkah(&obs("h", false)),
            KeputusanPilot::Tunggu { ms: 120, .. }
        ));
        assert!(matches!(
            mesin.langkah(&obs("h", false)),
            KeputusanPilot::Tunggu { ms: 240, .. }
        ));
        assert!(matches!(
            mesin.langkah(&obs("h", false)),
            KeputusanPilot::Berhenti { .. }
        ));
    }

    #[test]
    fn loop_pengguna_aktif_tunda_dan_berhenti_darurat_menang() {
        let mut mesin = MesinPilot::new(KonfigPilot::default());
        let mut o = obs("h1", true);
        o.ms_sejak_input_pengguna = Some(100);
        assert!(matches!(mesin.langkah(&o), KeputusanPilot::Tunda { .. }));
        o.ms_sejak_input_pengguna = Some(99_999);
        o.berhenti_darurat = true;
        assert!(matches!(mesin.langkah(&o), KeputusanPilot::Berhenti { .. }));
    }

    #[test]
    fn loop_jalur_cepat_vs_vlm_dan_batas_iterasi() {
        let mut mesin = MesinPilot::new(KonfigPilot {
            maks_iterasi: 2,
            ..KonfigPilot::default()
        });
        assert!(matches!(
            mesin.langkah(&obs("a", true)),
            KeputusanPilot::JalurCepat { .. }
        ));
        let mut o = obs("b", true);
        o.kandidat.as_mut().unwrap().skor_milli = 100;
        o.privasi_nyala = true; // VLM loopback tetap boleh
        assert!(matches!(mesin.langkah(&o), KeputusanPilot::VlmCrop { .. }));
        assert!(matches!(
            mesin.langkah(&obs("c", true)),
            KeputusanPilot::Berhenti { .. }
        ));
    }

    #[test]
    fn circuit_aksi_sama_gagal_berulang() {
        let mut mesin = MesinPilot::new(KonfigPilot {
            maks_tanpa_progres: 2,
            ..KonfigPilot::default()
        });
        mesin.catat_hasil_aksi("klik", false);
        mesin.catat_hasil_aksi("klik", false);
        assert!(matches!(
            mesin.langkah(&obs("x", true)),
            KeputusanPilot::Berhenti { .. }
        ));
    }

    #[test]
    fn hybrid_privasi_cloud_tidak_pernah() {
        let lemah = KandidatUia {
            label: "Lain".into(),
            rect: Rect2 {
                x: 0,
                y: 0,
                w: 5,
                h: 5,
            },
            skor_milli: 100,
            sumber: "dom".into(),
        };
        assert_eq!(
            pilih_jalur(Some(&lemah), "Simpan", true, true, 800),
            JalurPilot::VlmLokal
        );
        assert_eq!(
            pilih_jalur(Some(&lemah), "Simpan", true, false, 800),
            JalurPilot::TidakAda
        );
        assert_eq!(
            pilih_jalur(Some(&lemah), "Simpan", false, false, 800),
            JalurPilot::TidakAda
        );
    }

    #[test]
    fn crop_union_margin_skala_dan_marks_bergeser() {
        let mut img = gambar(1600, 900);
        img.fill_rect(
            Rect2 {
                x: 800,
                y: 400,
                w: 200,
                h: 80,
            },
            [255, 0, 0, 255],
        );
        let marks = vec![
            Mark {
                id: 7,
                rect: Rect2 {
                    x: 820,
                    y: 420,
                    w: 100,
                    h: 40,
                },
                normalized: (0, 0, 0, 0),
                label: "Simpan".into(),
                label_rect: None,
                score_milli: 900,
                sources: 1,
            },
            Mark {
                id: 8,
                rect: Rect2 {
                    x: 0,
                    y: 0,
                    w: 50,
                    h: 50,
                },
                normalized: (0, 0, 0, 0),
                label: "Jauh".into(),
                label_rect: None,
                score_milli: 900,
                sources: 1,
            },
        ];
        let crop = buat_crop(
            &img,
            &[Rect2 {
                x: 800,
                y: 400,
                w: 200,
                h: 80,
            }],
            &marks,
            50,
            672,
        )
        .unwrap();
        assert_eq!(
            crop.wilayah,
            Rect2 {
                x: 750,
                y: 350,
                w: 300,
                h: 180
            }
        );
        assert!(crop.gambar.width <= 672 && crop.skala_milli == 1000); // tanpa upscale
        assert_eq!(crop.marks.len(), 1);
        assert_eq!(crop.marks[0].rect.x, 70);
        assert_eq!(titik_ke_asal(&crop, 70, 70), (820, 420));
        // Wilayah besar diperkecil ke sisi maks terjepit.
        let besar = buat_crop(&img, &[], &marks, 0, 9999).unwrap();
        assert_eq!(besar.gambar.width, 672);
        assert!(besar.skala_milli < 1000);
    }

    #[test]
    fn paket_som_lokal_tetap_redaksi_sensitif() {
        let img = gambar(320, 200);
        let marks = vec![Mark {
            id: 1,
            rect: Rect2 {
                x: 10,
                y: 10,
                w: 80,
                h: 30,
            },
            normalized: (0, 0, 0, 0),
            label: "password: rahasia123".into(),
            label_rect: None,
            score_milli: 900,
            sources: 1,
        }];
        let crop = buat_crop(&img, &[marks[0].rect], &marks, 10, 672).unwrap();
        let paket = paket_som_lokal(&crop).expect("paket lokal");
        assert!(paket.daftar_tanda.contains("teredaksi"));
        assert!(!paket.daftar_tanda.contains("rahasia123"));
    }

    #[test]
    fn url_vlm_hanya_loopback() {
        assert_eq!(
            validasi_url_vlm("http://127.0.0.1:11434").unwrap(),
            "http://127.0.0.1:11434/api/chat"
        );
        assert!(validasi_url_vlm("http://localhost:11434/api/chat").is_ok());
        assert!(validasi_url_vlm("http://[::1]:11434").is_ok());
        for buruk in [
            "https://api.contoh.com:11434",
            "http://192.168.1.5:11434",
            "http://127.0.0.2:11434",
            "http://0x7f000001:11434",
            "http://127.0.0.1:9222",
            "http://user:pass@127.0.0.1:11434",
            "http://127.0.0.1:11434/lain",
            "http://127.0.0.1:11434?x=1",
        ] {
            assert!(validasi_url_vlm(buruk).is_err(), "{buruk}");
        }
    }

    #[test]
    fn parse_vlm_ketat() {
        let marks = vec![Mark {
            id: 2,
            rect: Rect2 {
                x: 0,
                y: 0,
                w: 10,
                h: 10,
            },
            normalized: (0, 0, 0, 0),
            label: "Simpan".into(),
            label_rect: None,
            score_milli: 900,
            sources: 1,
        }];
        assert!(matches!(
            parse_jawaban_vlm(r#"{"mark_id":2,"x":5,"y":6,"yakin":0.9}"#, &marks, 100, 100, 600),
            HasilVlm::Titik(j) if j.mark_id == 2
        ));
        assert_eq!(
            parse_jawaban_vlm(r#"{"tidak_yakin":true}"#, &marks, 100, 100, 600),
            HasilVlm::TidakYakin
        );
        assert_eq!(
            parse_jawaban_vlm(
                r#"{"mark_id":2,"x":5,"y":6,"yakin":0.2}"#,
                &marks,
                100,
                100,
                600
            ),
            HasilVlm::TidakYakin
        );
        for buruk in [
            r#"{"mark_id":9,"x":5,"y":6,"yakin":0.9}"#,   // mark asing
            r#"{"mark_id":2,"x":100,"y":6,"yakin":0.9}"#, // luar crop
            r#"{"mark_id":2,"x":5,"y":6,"yakin":1.5}"#,
            r#"{"mark_id":2,"x":5,"y":6,"yakin":0.9,"ekstra":1}"#,
            r#"{"mark_id":2,"mark_id":2,"x":5,"y":6,"yakin":0.9}"#,
            "bukan json",
        ] {
            assert!(
                matches!(
                    parse_jawaban_vlm(buruk, &marks, 100, 100, 600),
                    HasilVlm::Fallback(_)
                ),
                "{buruk}"
            );
        }
    }

    #[test]
    fn label_jalur_cepat_tolak_negasi_dan_potongan() {
        assert!(label_cocok("Simpan", "Simpan"));
        assert!(!label_cocok("Jangan simpan", "Simpan"));
        assert!(!label_cocok("Simpang", "Simpan"));
        assert!(!label_cocok("Blokir", "OK"));
        assert!(!label_cocok("s", "Simpan"));
        assert!(!label_cocok("a", "Simpan"));
        // Kandidat negasi skor tinggi pun tidak jalur cepat.
        let negasi = KandidatUia {
            label: "Jangan simpan".into(),
            rect: Rect2 {
                x: 0,
                y: 0,
                w: 5,
                h: 5,
            },
            skor_milli: 990,
            sumber: "uia".into(),
        };
        assert_eq!(
            pilih_jalur(Some(&negasi), "Simpan", false, true, 800),
            JalurPilot::VlmLokal
        );
    }

    #[test]
    fn parse_vlm_titik_deterministik_dan_tolak_teredaksi() {
        let marks = vec![
            Mark {
                id: 1,
                rect: Rect2 {
                    x: 0,
                    y: 0,
                    w: 50,
                    h: 50,
                },
                normalized: (0, 0, 0, 0),
                label: "Batal".into(),
                label_rect: None,
                score_milli: 900,
                sources: 1,
            },
            Mark {
                id: 2,
                rect: Rect2 {
                    x: 400,
                    y: 240,
                    w: 90,
                    h: 60,
                },
                normalized: (0, 0, 0, 0),
                label: "password: rahasia123".into(),
                label_rect: None,
                score_milli: 900,
                sources: 1,
            },
        ];
        // VLM menyebut mark 1 tetapi koordinat di atas mark 2:
        // titik hasil pusat mark 1, bukan koordinat mentah.
        match parse_jawaban_vlm(
            r#"{"mark_id":1,"x":450,"y":280,"yakin":0.95}"#,
            &marks,
            500,
            320,
            600,
        ) {
            HasilVlm::Titik(j) => assert_eq!((j.mark_id, j.x, j.y), (1, 25, 25)),
            lain => panic!("{lain:?}"),
        }
        // Mark teredaksi tidak boleh dipilih.
        assert!(matches!(
            parse_jawaban_vlm(
                r#"{"mark_id":2,"x":450,"y":280,"yakin":0.95}"#,
                &marks,
                500,
                320,
                600
            ),
            HasilVlm::Fallback(_)
        ));
        // Mark ke-65 tidak pernah digambar paket SoM (batas 64),
        // jadi tidak boleh dipilih walau ada di daftar.
        let banyak: Vec<Mark> = (1..=65u32)
            .map(|id| Mark {
                id,
                rect: Rect2 {
                    x: 0,
                    y: 0,
                    w: 10,
                    h: 10,
                },
                normalized: (0, 0, 0, 0),
                label: format!("tombol {id}"),
                label_rect: None,
                score_milli: 900,
                sources: 1,
            })
            .collect();
        assert!(matches!(
            parse_jawaban_vlm(
                r#"{"mark_id":65,"x":5,"y":5,"yakin":0.95}"#,
                &banyak,
                500,
                320,
                600
            ),
            HasilVlm::Fallback(_)
        ));
        assert!(matches!(
            parse_jawaban_vlm(
                r#"{"mark_id":64,"x":5,"y":5,"yakin":0.95}"#,
                &banyak,
                500,
                320,
                600
            ),
            HasilVlm::Titik(_)
        ));
    }

    #[test]
    fn circuit_aksi_gagal_bergantian_dan_titik_clamp() {
        let mut mesin = MesinPilot::new(KonfigPilot {
            maks_tanpa_progres: 3,
            ..KonfigPilot::default()
        });
        mesin.catat_hasil_aksi("klik_a", false);
        mesin.catat_hasil_aksi("klik_b", false);
        mesin.catat_hasil_aksi("klik_a", false);
        assert!(matches!(
            mesin.langkah(&obs("x", true)),
            KeputusanPilot::Berhenti { .. }
        ));
        let img = gambar(1600, 900);
        let crop = buat_crop(&img, &[], &[], 0, 672).unwrap();
        let (x, y) = titik_ke_asal(&crop, crop.gambar.width - 1, crop.gambar.height - 1);
        assert!(x < crop.wilayah.right() as i32 && y < crop.wilayah.bottom() as i32);
        assert_eq!(titik_ke_asal(&crop, 99999, 99999), (1599, 899));
    }

    #[test]
    fn golden_mock_deterministik_dan_di_bawah_target() {
        let laporan = golden_pilot_mock();
        assert_eq!(laporan.jalur_cepat + laporan.vlm_mock + 1, 24);
        assert!(laporan.selesai);
        assert!(laporan.latensi.mock);
        assert!(
            laporan.latensi.p95_total() < 2000.0,
            "{}",
            laporan.ringkasan()
        );
        assert!(laporan.json().contains("\"mock\":true"));
    }
}
