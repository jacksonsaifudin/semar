//! Runtime Pilot Loop nyata (v0.9.6): menyambungkan
//! `MesinPilot` + `KlienVlm` ke eksekutor sungguhan.
//!
//! Satu tugas pilot = menemukan target berlabel di layar dan
//! mengkliknya sekali, terverifikasi dari perubahan layar di
//! sekitar titik klik (atau target yang hilang/berubah).
//! Jalur cepat UIA/DOM yang cukup yakin tidak menyentuh VLM;
//! bila buntu, crop wilayah berubah + Set-of-Marks teredaksi
//! ditanyakan ke VLM Ollama loopback saja. Cooldown input Bos
//! (`GetLastInputInfo` lewat daemon) menunda loop, Berhenti
//! Darurat memutus loop dan inferensi seketika, dan klik
//! dieksekusi sumber nyata lewat jalur aksi SEMAR yang sudah
//! ada sehingga checkpoint/undo/audit ikut tercatat.
//!
//! Sumber nyata (capture DXGI/GDI, kandidat UIA/DOM, klik
//! ber-checkpoint) hidup di engine; modul ini hanya orkestrasi
//! yang bisa dites dengan sumber palsu deterministik.

use std::sync::atomic::{AtomicBool, Ordering};
use std::time::{Duration, Instant};

use crate::mandor::escape_json;
use crate::pilar::FaseKerja;
use crate::pilot::{
    buat_crop, diff_dirty, hash_keadaan, paket_som_lokal, titik_ke_asal, HasilVlm, KandidatUia,
    KeputusanPilot, KlienVlm, KonfigDiff, KonfigPilot, KonfigVlm, LaporanLatensiPilot, MesinPilot,
    PengamatanPilot, SampelLatensi, SinyalUia,
};
use crate::visual2::{Mark, Rect2, RgbaImage};

/// Satu tangkapan layar untuk pilot: gambar + dirty rects
/// native DXGI bila ada (`None` = hitung diff blok sendiri).
#[derive(Debug, Clone)]
pub struct TangkapanPilot {
    pub gambar: RgbaImage,
    pub dirty_native: Option<Vec<Rect2>>,
    /// "dxgi" / "gdi" / sumber lain, untuk audit/laporan.
    pub sumber: String,
    pub capture_ms: f64,
}

/// Kandidat jalur cepat beserta identitas aksinya: indeks DOM
/// CDP bila kandidat berasal dari DOM (klik lewat sesi CDP
/// terverifikasi identitas, bukan koordinat viewport).
#[derive(Debug, Clone)]
pub struct KandidatPilot {
    pub kandidat: KandidatUia,
    pub dom_index: Option<usize>,
}

/// Sumber nyata pilot. Implementasi engine memakai capture
/// DXGI/GDI, pohon UIA + DOM CDP, dan klik perintah SEMAR
/// ber-checkpoint; tes memakai sumber palsu.
pub trait SumberPilot {
    fn tangkap(&mut self, timeout_ms: u32) -> Result<TangkapanPilot, String>;
    /// Kandidat terbaik untuk target + sidik pohon UIA/DOM.
    fn kandidat(&mut self, target_label: &str) -> (Option<KandidatPilot>, Option<SinyalUia>);
    /// Tanda Set-of-Marks dari gambar (UIA/OCR/blob).
    fn marks(&mut self, gambar: &RgbaImage) -> Vec<Mark>;
    /// Klik koordinat layar absolut lewat jalur aksi SEMAR
    /// (checkpoint/undo/audit). Mengembalikan ringkasan.
    fn klik_koordinat(&mut self, x: i32, y: i32, label: &str) -> Result<String, String>;
    /// Klik kandidat jalur cepat (UIA pola/koordinat atau DOM
    /// CDP terverifikasi), juga ber-checkpoint.
    fn klik_kandidat(&mut self, kandidat: &KandidatPilot) -> Result<String, String>;
    /// Ms sejak input terakhir Bos; None = tidak diketahui.
    fn idle_ms(&self) -> Option<u64>;
}

/// Status pilot yang bisa dibaca `/pilot/status` selagi loop
/// jalan. Tanpa isi layar/tujuan mentah selain label target
/// yang disebut Bos sendiri.
#[derive(Debug, Clone, Default)]
pub struct StatusPilot {
    pub jalan: bool,
    pub fase: String,
    pub iterasi: u32,
    pub jalur: String,
    pub pesan: String,
    pub selesai: bool,
}

impl StatusPilot {
    pub fn json(&self, berhenti_darurat: bool) -> String {
        format!(
            "{{\"ok\":true,\"jalan\":{},\"fase\":{},\"iterasi\":{},\"jalur\":{},\"pesan\":{},\"selesai\":{},\"berhenti_darurat\":{}}}",
            self.jalan,
            escape_json(if self.fase.is_empty() { "selesai" } else { &self.fase }),
            self.iterasi,
            escape_json(&self.jalur),
            escape_json(&self.pesan),
            self.selesai,
            berhenti_darurat,
        )
    }
}

/// Laporan akhir satu tugas pilot nyata.
#[derive(Debug, Clone)]
pub struct LaporanPilotNyata {
    pub selesai: bool,
    pub alasan: String,
    pub iterasi: u32,
    pub jalur_cepat: u32,
    pub vlm: u32,
    pub klik: u32,
    pub sumber_capture: String,
    pub latensi: LaporanLatensiPilot,
    /// Id checkpoint transaksi klik terakhir, diisi engine
    /// dari tumpukan undo sesudah loop (None bila tidak ada).
    pub checkpoint_id: Option<u64>,
}

impl LaporanPilotNyata {
    pub fn json(&self) -> String {
        format!(
            "{{\"mock\":false,\"selesai\":{},\"alasan\":{},\"iterasi\":{},\"jalur_cepat\":{},\"vlm\":{},\"klik\":{},\"sumber_capture\":{},\"checkpoint_id\":{},\"latensi\":{}}}",
            self.selesai,
            escape_json(&self.alasan),
            self.iterasi,
            self.jalur_cepat,
            self.vlm,
            self.klik,
            escape_json(&self.sumber_capture),
            self.checkpoint_id
                .map(|id| id.to_string())
                .unwrap_or_else(|| "null".to_string()),
            self.latensi.json(),
        )
    }

    pub fn ringkasan(&self) -> String {
        format!(
            "Pilot {}: {} (iterasi {}, jalur cepat {}, VLM {}, klik {}, capture {}); {}",
            if self.selesai { "selesai" } else { "berhenti" },
            self.alasan,
            self.iterasi,
            self.jalur_cepat,
            self.vlm,
            self.klik,
            self.sumber_capture,
            self.latensi.ringkasan(),
        )
    }
}

fn tidur_abortable(ms: u64, abort: &AtomicBool) -> bool {
    // True bila terputus Berhenti Darurat di tengah tidur.
    let mut sisa = ms;
    while sisa > 0 {
        if abort.load(Ordering::SeqCst) {
            return true;
        }
        let potong = sisa.min(10);
        std::thread::sleep(Duration::from_millis(potong));
        sisa -= potong;
    }
    abort.load(Ordering::SeqCst)
}

fn rect_beririsan(a: Rect2, b: Rect2) -> bool {
    a.intersection(b).is_some()
}

/// Jalankan satu tugas pilot nyata sampai target terklik
/// terverifikasi, circuit breaker membuka, batas iterasi,
/// atau Berhenti Darurat. `status` dipanggil tiap ganti fase
/// untuk HUD/`/pilot/status`.
#[allow(clippy::too_many_arguments)]
pub fn jalankan_pilot_nyata(
    sumber: &mut dyn SumberPilot,
    klien: &KlienVlm,
    tujuan: &str,
    target_label: &str,
    konfig: KonfigPilot,
    abort: &AtomicBool,
    privasi_nyala: bool,
    status: &mut dyn FnMut(&StatusPilot),
) -> LaporanPilotNyata {
    let mut mesin = MesinPilot::new(konfig);
    let mut laporan = LaporanPilotNyata {
        selesai: false,
        alasan: "belum jalan".to_string(),
        iterasi: 0,
        jalur_cepat: 0,
        vlm: 0,
        klik: 0,
        sumber_capture: "belum".to_string(),
        latensi: LaporanLatensiPilot {
            sampel: Vec::new(),
            mock: false,
        },
        checkpoint_id: None,
    };
    let mut laporkan = |fase: FaseKerja, jalur: &str, pesan: &str, selesai: bool, iterasi: u32| {
        status(&StatusPilot {
            jalan: !selesai,
            fase: fase.label().to_string(),
            iterasi,
            jalur: jalur.to_string(),
            pesan: pesan.to_string(),
            selesai,
        });
    };

    let mut gambar_sebelum: Option<RgbaImage> = None;
    let mut sinyal_sebelum: Option<SinyalUia> = None;
    let mut menunggu_verifikasi = false;
    let mut wilayah_klik: Option<Rect2> = None;
    // Kandidat UIA/DOM benar-benar ada sebelum klik terakhir?
    // Hanya klik jalur cepat yang boleh memakai "target
    // hilang" sebagai bukti: target non-UIA memang tidak
    // pernah punya kandidat, jadi kandidat kosong sesudah
    // klik VLM yang meleset bukan bukti apa-apa.
    let mut kandidat_ada_sebelum_klik = false;
    // Klik DOM: rect kandidat adalah koordinat viewport,
    // bukan layar, jadi wilayah klik layar tidak diketahui;
    // verifikasinya lewat perubahan sinyal DOM/UIA.
    let mut verifikasi_sinyal_dom = false;
    let mut aksi_terakhir = String::new();
    let mut vlm_dihangatkan = false;
    // Pagar keras di luar MesinPilot: verifikasi + tunda tidak
    // boleh membuat loop tak berujung.
    let batas_putaran = konfig.maks_iterasi.saturating_mul(3).max(12);

    for _putaran in 0..batas_putaran {
        if abort.load(Ordering::SeqCst) {
            laporan.alasan = "berhenti darurat aktif".to_string();
            break;
        }
        let mulai_total = Instant::now();
        laporkan(
            FaseKerja::Berpikir,
            "mengamati",
            "mengamati layar",
            false,
            mesin.iterasi(),
        );
        let tangkapan = match sumber.tangkap(250) {
            Ok(t) => t,
            Err(alasan) => {
                laporan.alasan = format!("capture gagal: {alasan}");
                break;
            }
        };
        laporan.sumber_capture = tangkapan.sumber.clone();
        let t_diff = Instant::now();
        let diff = match (&gambar_sebelum, &tangkapan.dirty_native) {
            (Some(sebelum), None) => diff_dirty(sebelum, &tangkapan.gambar, &KonfigDiff::default()),
            _ => crate::pilot::HasilDiff {
                rects: tangkapan.dirty_native.clone().unwrap_or_default(),
                piksel_berubah: 0,
                rasio_berubah_permille: 0,
                layar_penuh: gambar_sebelum.is_none(),
            },
        };
        let capture_diff_ms = tangkapan.capture_ms + t_diff.elapsed().as_secs_f64() * 1000.0;
        let (kandidat_pilot, sinyal) = sumber.kandidat(target_label);
        let sinyal_berubah = match (&sinyal, &sinyal_sebelum) {
            (Some(baru), lama) => baru.berubah_dari(lama.as_ref()),
            _ => false,
        };
        let hash = hash_keadaan(&tangkapan.gambar, sinyal.as_ref());
        let berubah = gambar_sebelum.is_none() || diff.berubah() || sinyal_berubah;

        // Verifikasi klik sebelumnya: perubahan di sekitar
        // wilayah klik atau target hilang = terverifikasi.
        if menunggu_verifikasi {
            laporkan(
                FaseKerja::Verifikasi,
                "verifikasi",
                "memverifikasi hasil klik",
                false,
                mesin.iterasi(),
            );
            let berubah_di_wilayah = wilayah_klik.is_some_and(|wilayah| {
                let diperluas = wilayah.expanded(64, 64);
                diff.rects.iter().any(|r| rect_beririsan(*r, diperluas))
                    || (diff.layar_penuh && gambar_sebelum.is_some())
            });
            let target_hilang = kandidat_ada_sebelum_klik && kandidat_pilot.is_none();
            let sinyal_dom_berubah = verifikasi_sinyal_dom && sinyal_berubah;
            menunggu_verifikasi = false;
            if berubah_di_wilayah || target_hilang || sinyal_dom_berubah {
                mesin.catat_hasil_aksi(&aksi_terakhir, true);
                laporan.selesai = true;
                laporan.alasan = format!("target {target_label:?} terklik dan terverifikasi");
                laporan.latensi.sampel.push(SampelLatensi {
                    capture_diff_ms,
                    som_ms: 0.0,
                    vlm_ms: 0.0,
                    aksi_ms: 0.0,
                    total_ms: mulai_total.elapsed().as_secs_f64() * 1000.0,
                });
                break;
            }
            mesin.catat_hasil_aksi(&aksi_terakhir, false);
            laporan.alasan = "klik belum mengubah layar di sekitar target".to_string();
            // Beri layar kesempatan berubah sebelum menilai lagi.
            if tidur_abortable(konfig.tunggu_awal_ms, abort) {
                laporan.alasan = "berhenti darurat aktif".to_string();
                break;
            }
            gambar_sebelum = Some(tangkapan.gambar);
            sinyal_sebelum = sinyal;
            continue;
        }

        let obs = PengamatanPilot {
            hash_keadaan: hash,
            berubah,
            kandidat: kandidat_pilot.as_ref().map(|k| k.kandidat.clone()),
            target_label: target_label.to_string(),
            privasi_nyala,
            berhenti_darurat: abort.load(Ordering::SeqCst),
            ms_sejak_input_pengguna: sumber.idle_ms(),
            tujuan_tercapai: false,
        };
        let (mut som_ms, mut vlm_ms, mut aksi_ms) = (0.0, 0.0, 0.0);
        let keputusan = mesin.langkah(&obs);
        laporan.iterasi = mesin.iterasi();
        match keputusan {
            KeputusanPilot::Tunggu { ms, alasan } | KeputusanPilot::Tunda { ms, alasan } => {
                laporkan(
                    FaseKerja::Berpikir,
                    "menunggu",
                    &alasan,
                    false,
                    mesin.iterasi(),
                );
                laporan.latensi.sampel.push(SampelLatensi {
                    capture_diff_ms,
                    som_ms,
                    vlm_ms,
                    aksi_ms,
                    total_ms: mulai_total.elapsed().as_secs_f64() * 1000.0,
                });
                gambar_sebelum = Some(tangkapan.gambar);
                sinyal_sebelum = sinyal;
                if tidur_abortable(ms, abort) {
                    laporan.alasan = "berhenti darurat aktif".to_string();
                    break;
                }
                continue;
            }
            KeputusanPilot::Berhenti { alasan } => {
                laporan.alasan = alasan;
                break;
            }
            KeputusanPilot::Selesai { alasan } => {
                laporan.selesai = true;
                laporan.alasan = alasan;
                break;
            }
            KeputusanPilot::JalurCepat { kandidat } => {
                laporkan(
                    FaseKerja::Bertindak,
                    "uia_dom",
                    &format!("klik jalur cepat {:?}", kandidat.label),
                    false,
                    mesin.iterasi(),
                );
                let t = Instant::now();
                let hasil = match &kandidat_pilot {
                    Some(kp) => sumber.klik_kandidat(kp),
                    None => {
                        let (cx, cy) = kandidat.rect.center();
                        sumber.klik_koordinat(
                            cx + tangkapan.gambar.origin_x,
                            cy + tangkapan.gambar.origin_y,
                            &kandidat.label,
                        )
                    }
                };
                aksi_ms = t.elapsed().as_secs_f64() * 1000.0;
                match hasil {
                    Ok(_) => {
                        laporan.jalur_cepat += 1;
                        laporan.klik += 1;
                        aksi_terakhir = format!("klik_uia:{}", kandidat.label);
                        kandidat_ada_sebelum_klik = true;
                        verifikasi_sinyal_dom = kandidat_pilot
                            .as_ref()
                            .is_some_and(|k| k.dom_index.is_some());
                        // Rect DOM = viewport, bukan layar:
                        // jangan pakai sebagai wilayah klik
                        // layar (verifikasi sinyal DOM di atas).
                        wilayah_klik = if verifikasi_sinyal_dom {
                            None
                        } else {
                            Some(kandidat.rect)
                        };
                        menunggu_verifikasi = true;
                    }
                    Err(alasan) => {
                        mesin.catat_hasil_aksi("klik_uia", false);
                        laporan.alasan = format!("klik jalur cepat gagal: {alasan}");
                    }
                }
            }
            KeputusanPilot::VlmCrop { alasan } => {
                laporkan(
                    FaseKerja::Berpikir,
                    "vlm_lokal",
                    &format!("UIA/DOM buntu ({alasan}); tanya VLM lokal"),
                    false,
                    mesin.iterasi(),
                );
                if !vlm_dihangatkan {
                    vlm_dihangatkan = true;
                    // Warm-up gagal tidak membatalkan percobaan:
                    // tanya() sendiri memberi fallback jujur.
                    let _ = klien.hangatkan(abort);
                    if abort.load(Ordering::SeqCst) {
                        laporan.alasan = "berhenti darurat aktif".to_string();
                        break;
                    }
                }
                let t_som = Instant::now();
                let marks = sumber.marks(&tangkapan.gambar);
                // Crop maks 512 px: tuas latensi VLM lokal.
                let crop = buat_crop(&tangkapan.gambar, &diff.rects, &marks, 48, 512);
                let paket = crop.as_ref().and_then(paket_som_lokal);
                som_ms = t_som.elapsed().as_secs_f64() * 1000.0;
                match (crop, paket) {
                    (Some(crop), Some(paket)) => {
                        let t_vlm = Instant::now();
                        let hasil = klien.tanya(&paket, &crop, tujuan, abort);
                        vlm_ms = t_vlm.elapsed().as_secs_f64() * 1000.0;
                        match hasil {
                            HasilVlm::Titik(jawaban) => {
                                laporan.vlm += 1;
                                let (x, y) = titik_ke_asal(&crop, jawaban.x, jawaban.y);
                                laporkan(
                                    FaseKerja::Bertindak,
                                    "vlm_lokal",
                                    &format!("klik mark {} dari VLM lokal", jawaban.mark_id),
                                    false,
                                    mesin.iterasi(),
                                );
                                let t = Instant::now();
                                let klik = sumber.klik_koordinat(
                                    x + tangkapan.gambar.origin_x,
                                    y + tangkapan.gambar.origin_y,
                                    target_label,
                                );
                                aksi_ms = t.elapsed().as_secs_f64() * 1000.0;
                                match klik {
                                    Ok(_) => {
                                        laporan.klik += 1;
                                        kandidat_ada_sebelum_klik = false;
                                        verifikasi_sinyal_dom = false;
                                        aksi_terakhir = format!("klik_vlm:{}", jawaban.mark_id);
                                        wilayah_klik = Some(Rect2 {
                                            x: x.saturating_sub(16),
                                            y: y.saturating_sub(16),
                                            w: 32,
                                            h: 32,
                                        });
                                        menunggu_verifikasi = true;
                                    }
                                    Err(alasan) => {
                                        mesin.catat_hasil_aksi("klik_vlm", false);
                                        laporan.alasan = format!("klik VLM gagal: {alasan}");
                                    }
                                }
                            }
                            HasilVlm::Dibatalkan => {
                                laporan.alasan = "berhenti darurat aktif".to_string();
                                break;
                            }
                            HasilVlm::TidakYakin => {
                                mesin.catat_hasil_aksi("vlm_tidak_yakin", false);
                                laporan.alasan =
                                    "VLM lokal tidak yakin; tidak ada klik tebakan".to_string();
                            }
                            HasilVlm::Fallback(alasan) => {
                                mesin.catat_hasil_aksi("vlm_fallback", false);
                                laporan.alasan = format!("VLM lokal fallback: {alasan}");
                            }
                        }
                    }
                    _ => {
                        mesin.catat_hasil_aksi("som_kosong", false);
                        laporan.alasan =
                            "paket Set-of-Marks kosong; target tidak terlihat".to_string();
                    }
                }
            }
        }
        laporan.latensi.sampel.push(SampelLatensi {
            capture_diff_ms,
            som_ms,
            vlm_ms,
            aksi_ms,
            total_ms: mulai_total.elapsed().as_secs_f64() * 1000.0,
        });
        gambar_sebelum = Some(tangkapan.gambar);
        sinyal_sebelum = sinyal;
        if menunggu_verifikasi {
            // Beri aplikasi waktu merespons klik.
            if tidur_abortable(150, abort) {
                laporan.alasan = "berhenti darurat aktif".to_string();
                break;
            }
        }
    }
    if laporan.alasan == "belum jalan" {
        laporan.alasan = "batas putaran pilot tercapai".to_string();
    }
    laporan.iterasi = mesin.iterasi();
    laporkan(
        FaseKerja::Selesai,
        if laporan.vlm > 0 {
            "vlm_lokal"
        } else {
            "uia_dom"
        },
        &laporan.alasan.clone(),
        true,
        laporan.iterasi,
    );
    laporan
}

// ---------------------------------------------------------------------
// Benchmark VLM lokal nyata (mock:false)
// ---------------------------------------------------------------------

/// Hasil benchmark satu model Ollama lokal.
#[derive(Debug, Clone)]
pub struct LaporanBenchModel {
    pub model: String,
    pub warmup_ms: Option<f64>,
    pub galat: Option<String>,
    pub berhasil: u32,
    pub gagal: u32,
    pub latensi: LaporanLatensiPilot,
}

impl LaporanBenchModel {
    pub fn json(&self) -> String {
        format!(
            "{{\"model\":{},\"warmup_ms\":{},\"galat\":{},\"berhasil\":{},\"gagal\":{},\"latensi\":{}}}",
            escape_json(&self.model),
            self.warmup_ms
                .map(|v| format!("{v:.3}"))
                .unwrap_or_else(|| "null".to_string()),
            self.galat
                .as_ref()
                .map(|g| escape_json(g))
                .unwrap_or_else(|| "null".to_string()),
            self.berhasil,
            self.gagal,
            self.latensi.json(),
        )
    }
}

/// Laporan benchmark pilot nyata: selalu `mock:false`, angka
/// hanya dari Ollama lokal di mesin ini. Tanpa Ollama/model/
/// layar, `galat` jujur dan tidak ada klaim <2 detik.
#[derive(Debug, Clone)]
pub struct LaporanBenchPilot {
    pub sumber_capture: String,
    pub galat: Option<String>,
    pub model: Vec<LaporanBenchModel>,
}

impl LaporanBenchPilot {
    pub fn json(&self) -> String {
        let model: Vec<String> = self.model.iter().map(|m| m.json()).collect();
        format!(
            "{{\"mock\":false,\"sumber_capture\":{},\"galat\":{},\"model\":[{}]}}",
            escape_json(&self.sumber_capture),
            self.galat
                .as_ref()
                .map(|g| escape_json(g))
                .unwrap_or_else(|| "null".to_string()),
            model.join(","),
        )
    }

    pub fn ringkasan(&self) -> String {
        if let Some(galat) = &self.galat {
            return format!("benchmark pilot nyata (mock:false) gagal: {galat}");
        }
        let bagian: Vec<String> = self
            .model
            .iter()
            .map(|m| match &m.galat {
                Some(g) => format!("{}: gagal ({g})", m.model),
                None => format!(
                    "{}: warm-up {:.0}ms, berhasil {}/{}, {}",
                    m.model,
                    m.warmup_ms.unwrap_or(0.0),
                    m.berhasil,
                    m.berhasil + m.gagal,
                    m.latensi.ringkasan(),
                ),
            })
            .collect();
        format!(
            "benchmark pilot nyata (mock:false, capture {}): {}",
            self.sumber_capture,
            bagian.join("; ")
        )
    }
}

fn bench_satu_model(
    klien: &KlienVlm,
    // Pengambil satu sampel nyata: capture + diff + tanda,
    // beserta capture_diff_ms terukur sampel itu sendiri.
    ambil_sampel: &mut dyn FnMut() -> Result<(RgbaImage, Vec<Mark>, f64), String>,
    tujuan: &str,
    sampel: usize,
    abort: &AtomicBool,
    mock: bool,
) -> LaporanBenchModel {
    let mut hasil = LaporanBenchModel {
        model: klien.konfig().model.clone(),
        warmup_ms: None,
        galat: None,
        berhasil: 0,
        gagal: 0,
        latensi: LaporanLatensiPilot {
            sampel: Vec::new(),
            mock,
        },
    };
    match klien.hangatkan(abort) {
        Ok(ms) => hasil.warmup_ms = Some(ms),
        Err(alasan) => {
            hasil.galat = Some(alasan);
            return hasil;
        }
    }
    for _ in 0..sampel.max(1) {
        if abort.load(Ordering::SeqCst) {
            hasil.galat = Some("berhenti darurat aktif".to_string());
            break;
        }
        let mulai_total = Instant::now();
        // Capture+diff diukur ulang tiap sampel (bukan angka
        // sampel pertama yang ditempel ke semua sampel).
        let (gambar, marks, capture_diff_ms) = match ambil_sampel() {
            Ok(sampel_nyata) => sampel_nyata,
            Err(alasan) => {
                hasil.gagal += 1;
                hasil.galat = Some(alasan);
                break;
            }
        };
        let t_som = Instant::now();
        let crop = buat_crop(&gambar, &[], &marks, 0, 512);
        let paket = crop.as_ref().and_then(paket_som_lokal);
        let som_ms = t_som.elapsed().as_secs_f64() * 1000.0;
        let (Some(crop), Some(paket)) = (crop, paket) else {
            hasil.gagal += 1;
            hasil.galat = Some("paket Set-of-Marks kosong".to_string());
            break;
        };
        let t_vlm = Instant::now();
        let jawaban = klien.tanya(&paket, &crop, tujuan, abort);
        let vlm_ms = t_vlm.elapsed().as_secs_f64() * 1000.0;
        let t_aksi = Instant::now();
        match &jawaban {
            HasilVlm::Titik(j) => {
                let _titik = titik_ke_asal(&crop, j.x, j.y);
                hasil.berhasil += 1;
            }
            HasilVlm::Dibatalkan => {
                hasil.gagal += 1;
                hasil.galat = Some("berhenti darurat aktif".to_string());
            }
            HasilVlm::TidakYakin => hasil.gagal += 1,
            HasilVlm::Fallback(alasan) => {
                hasil.gagal += 1;
                hasil.galat = Some(alasan.clone());
            }
        }
        let aksi_ms = t_aksi.elapsed().as_secs_f64() * 1000.0;
        hasil.latensi.sampel.push(SampelLatensi {
            capture_diff_ms,
            som_ms,
            vlm_ms,
            aksi_ms,
            total_ms: mulai_total.elapsed().as_secs_f64() * 1000.0,
        });
        if hasil.galat.is_some() {
            break;
        }
    }
    hasil
}

/// Tanda OCR/blob satu gambar benchmark.
fn marks_bench(gambar: &RgbaImage) -> Vec<Mark> {
    let ocr = crate::visual2::recognize_text2(gambar);
    let mut candidates = crate::visual2::candidates_from_ocr(&ocr.words);
    candidates.extend(crate::visual2::detect_blobs(gambar));
    crate::visual2::fuse_candidates(
        candidates,
        gambar.width,
        gambar.height,
        &crate::visual2::FuseConfig::default(),
    )
}

/// Benchmark nyata di mesin ini: capture layar per sampel
/// (sesi DXGI dipertahankan, fallback GDI), diff terhadap
/// frame sebelumnya, tanda OCR/blob, crop maks 512, warm-up
/// keep_alive, lalu `sampel` panggilan VLM per model
/// (num_predict terjepit 48..=64 di payload). p50/p95 per
/// tahap dari angka terukur tiap sampel; target p95 <2.000
/// ms hanya dinyatakan lulus bila benar-benar terukur begitu.
pub fn bench_pilot_nyata(
    konfig_dasar: &KonfigVlm,
    model_banding: &[String],
    sampel: usize,
    tujuan: &str,
    abort: &AtomicBool,
) -> LaporanBenchPilot {
    let mut sesi = crate::dxgi::SesiCapture::new();
    let tangkapan_awal = match sesi.tangkap(1_000) {
        Ok(t) => t,
        Err(alasan) => {
            return LaporanBenchPilot {
                sumber_capture: "tidak_ada".to_string(),
                galat: Some(format!(
                    "capture layar gagal ({alasan}); benchmark nyata butuh layar + Ollama lokal di laptop Bos"
                )),
                model: Vec::new(),
            };
        }
    };
    if marks_bench(&tangkapan_awal.gambar).is_empty() {
        return LaporanBenchPilot {
            sumber_capture: tangkapan_awal.sumber,
            galat: Some(
                "tidak ada tanda elemen terbaca di layar; buka aplikasi bertombol lalu ulangi"
                    .to_string(),
            ),
            model: Vec::new(),
        };
    }
    let mut sumber_capture = tangkapan_awal.sumber.clone();
    let mut gambar_sebelum = Some(tangkapan_awal.gambar);
    let daftar_model: Vec<String> = if model_banding.is_empty() {
        vec![konfig_dasar.model.clone()]
    } else {
        model_banding.to_vec()
    };
    let mut model = Vec::new();
    for nama in daftar_model {
        let mut konfig = konfig_dasar.clone();
        konfig.model = nama;
        let klien = KlienVlm::nyata(konfig);
        let mut ambil_sampel = || {
            let tangkapan = sesi.tangkap(1_000)?;
            sumber_capture = tangkapan.sumber.clone();
            let t_diff = Instant::now();
            let _diff = match (&gambar_sebelum, &tangkapan.dirty_native) {
                (Some(sebelum), None) => {
                    diff_dirty(sebelum, &tangkapan.gambar, &KonfigDiff::default())
                }
                _ => crate::pilot::HasilDiff {
                    rects: tangkapan.dirty_native.clone().unwrap_or_default(),
                    piksel_berubah: 0,
                    rasio_berubah_permille: 0,
                    layar_penuh: gambar_sebelum.is_none(),
                },
            };
            let capture_diff_ms = tangkapan.capture_ms + t_diff.elapsed().as_secs_f64() * 1000.0;
            let marks = marks_bench(&tangkapan.gambar);
            if marks.is_empty() {
                return Err(
                    "tidak ada tanda elemen terbaca di layar; buka aplikasi bertombol lalu ulangi"
                        .to_string(),
                );
            }
            gambar_sebelum = Some(tangkapan.gambar.clone());
            Ok((tangkapan.gambar, marks, capture_diff_ms))
        };
        let satu = bench_satu_model(&klien, &mut ambil_sampel, tujuan, sampel, abort, false);
        model.push(satu);
    }
    LaporanBenchPilot {
        sumber_capture,
        galat: None,
        model,
    }
}

/// Varian uji deterministik benchmark (transport palsu):
/// dilabeli mock di latensinya, tidak pernah dipakai jalur
/// nyata.
pub fn bench_pilot_uji(
    klien: &KlienVlm,
    gambar: &RgbaImage,
    marks: &[Mark],
    sampel: usize,
    abort: &AtomicBool,
) -> LaporanBenchModel {
    let mut ambil_sampel = || Ok((gambar.clone(), marks.to_vec(), 0.0));
    bench_satu_model(klien, &mut ambil_sampel, "klik target", sampel, abort, true)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::otak::{HttpRequestSpec, Transport};
    use std::sync::Arc;

    struct SumberPalsu {
        gambar: Vec<RgbaImage>,
        indeks: usize,
        kandidat: Option<KandidatPilot>,
        /// Some(x) = kandidat berganti jadi x sesudah klik
        /// pertama (None luar = kandidat tetap).
        kandidat_setelah_klik: Option<Option<KandidatPilot>>,
        /// Hash sinyal tetap (layar/pohon diam).
        sinyal_tetap: bool,
        /// Hash sinyal berubah sesudah klik pertama.
        sinyal_dari_klik: bool,
        klik: Vec<(i32, i32)>,
        idle: Option<u64>,
    }

    impl SumberPilot for SumberPalsu {
        fn tangkap(&mut self, _timeout_ms: u32) -> Result<TangkapanPilot, String> {
            let gambar = self.gambar[self.indeks.min(self.gambar.len() - 1)].clone();
            self.indeks += 1;
            Ok(TangkapanPilot {
                gambar,
                dirty_native: None,
                sumber: "palsu".to_string(),
                capture_ms: 1.0,
            })
        }
        fn kandidat(&mut self, _target_label: &str) -> (Option<KandidatPilot>, Option<SinyalUia>) {
            let kandidat = if !self.klik.is_empty() {
                match &self.kandidat_setelah_klik {
                    Some(setelah) => setelah.clone(),
                    None => self.kandidat.clone(),
                }
            } else {
                self.kandidat.clone()
            };
            let hash_pohon = if self.sinyal_dari_klik {
                if self.klik.is_empty() {
                    "sebelum"
                } else {
                    "sesudah"
                }
                .to_string()
            } else if self.sinyal_tetap {
                "tetap".to_string()
            } else {
                format!("p{}", self.indeks)
            };
            (
                kandidat,
                Some(SinyalUia {
                    hash_pohon,
                    hash_elemen: "e".to_string(),
                    jumlah_elemen: 1,
                }),
            )
        }
        fn marks(&mut self, _gambar: &RgbaImage) -> Vec<Mark> {
            vec![Mark {
                id: 1,
                rect: Rect2 {
                    x: 40,
                    y: 40,
                    w: 80,
                    h: 36,
                },
                normalized: (0, 0, 0, 0),
                label: "Simpan".to_string(),
                label_rect: None,
                score_milli: 900,
                sources: 1,
            }]
        }
        fn klik_koordinat(&mut self, x: i32, y: i32, _label: &str) -> Result<String, String> {
            self.klik.push((x, y));
            Ok("klik".to_string())
        }
        fn klik_kandidat(&mut self, kandidat: &KandidatPilot) -> Result<String, String> {
            let (x, y) = kandidat.kandidat.rect.center();
            self.klik.push((x, y));
            Ok("klik kandidat".to_string())
        }
        fn idle_ms(&self) -> Option<u64> {
            self.idle
        }
    }

    fn gambar_dengan_tombol(x: i32) -> RgbaImage {
        let mut img = RgbaImage::filled(320, 200, [20, 20, 28, 255]).unwrap();
        img.fill_rect(
            Rect2 {
                x,
                y: 40,
                w: 80,
                h: 36,
            },
            [220, 120, 40, 255],
        );
        img
    }

    struct TransportVlmPalsu;
    impl Transport for TransportVlmPalsu {
        fn send(&self, spec: &HttpRequestSpec) -> Result<(u16, String), String> {
            // Warm-up tanpa gambar; tanya dengan gambar.
            if spec.body.contains("\"images\"") {
                assert!(spec.body.contains("\"keep_alive\":300"), "{}", spec.body);
                assert!(spec.body.contains("\"num_predict\":64"), "{}", spec.body);
                Ok((
                    200,
                    "{\"message\":{\"content\":\"{\\\"mark_id\\\":1,\\\"x\\\":80,\\\"y\\\":58,\\\"yakin\\\":0.95}\"}}"
                        .to_string(),
                ))
            } else {
                Ok((200, "{\"message\":{\"content\":\"ok\"}}".to_string()))
            }
        }
    }

    #[test]
    fn pilot_jalur_cepat_terverifikasi_tanpa_vlm() {
        let mut sumber = SumberPalsu {
            gambar: vec![gambar_dengan_tombol(40), gambar_dengan_tombol(120)],
            indeks: 0,
            kandidat: Some(KandidatPilot {
                kandidat: KandidatUia {
                    label: "Simpan".to_string(),
                    rect: Rect2 {
                        x: 40,
                        y: 40,
                        w: 80,
                        h: 36,
                    },
                    skor_milli: 950,
                    sumber: "uia".to_string(),
                },
                dom_index: None,
            }),
            kandidat_setelah_klik: None,
            sinyal_tetap: false,
            sinyal_dari_klik: false,
            klik: Vec::new(),
            idle: Some(99_999),
        };
        let klien = KlienVlm::new(
            KonfigVlm::default(),
            Arc::new(TransportVlmPalsu) as Arc<dyn Transport>,
        );
        let mut fase: Vec<String> = Vec::new();
        let laporan = jalankan_pilot_nyata(
            &mut sumber,
            &klien,
            "klik Simpan",
            "Simpan",
            KonfigPilot::default(),
            &AtomicBool::new(false),
            true,
            &mut |s| fase.push(s.fase.clone()),
        );
        assert!(laporan.selesai, "{}", laporan.ringkasan());
        assert_eq!(laporan.jalur_cepat, 1);
        assert_eq!(laporan.vlm, 0);
        assert_eq!(sumber.klik, vec![(80, 58)]);
        assert!(fase.iter().any(|f| f == "bertindak"));
        assert!(fase.iter().any(|f| f == "verifikasi"));
        assert!(laporan.json().contains("\"mock\":false"));
    }

    #[test]
    fn pilot_fallback_vlm_saat_uia_buntu() {
        let mut sumber = SumberPalsu {
            gambar: vec![gambar_dengan_tombol(40), gambar_dengan_tombol(120)],
            indeks: 0,
            kandidat: Some(KandidatPilot {
                kandidat: KandidatUia {
                    label: "Lainnya".to_string(),
                    rect: Rect2 {
                        x: 40,
                        y: 40,
                        w: 80,
                        h: 36,
                    },
                    skor_milli: 200,
                    sumber: "uia".to_string(),
                },
                dom_index: None,
            }),
            kandidat_setelah_klik: None,
            sinyal_tetap: false,
            sinyal_dari_klik: false,
            klik: Vec::new(),
            idle: Some(99_999),
        };
        let klien = KlienVlm::new(
            KonfigVlm::default(),
            Arc::new(TransportVlmPalsu) as Arc<dyn Transport>,
        );
        let laporan = jalankan_pilot_nyata(
            &mut sumber,
            &klien,
            "klik Simpan",
            "Simpan",
            KonfigPilot::default(),
            &AtomicBool::new(false),
            true,
            &mut |_| {},
        );
        assert!(laporan.selesai, "{}", laporan.ringkasan());
        assert_eq!(laporan.vlm, 1);
        assert_eq!(sumber.klik.len(), 1);
    }

    #[test]
    fn pilot_cooldown_input_bos_dan_berhenti_darurat() {
        // Bos aktif terus: loop menunda sampai batas iterasi,
        // tidak pernah klik.
        let mut sumber = SumberPalsu {
            gambar: vec![gambar_dengan_tombol(40)],
            indeks: 0,
            kandidat: None,
            kandidat_setelah_klik: None,
            sinyal_tetap: false,
            sinyal_dari_klik: false,
            klik: Vec::new(),
            idle: Some(0),
        };
        let klien = KlienVlm::new(
            KonfigVlm::default(),
            Arc::new(TransportVlmPalsu) as Arc<dyn Transport>,
        );
        let laporan = jalankan_pilot_nyata(
            &mut sumber,
            &klien,
            "klik Simpan",
            "Simpan",
            KonfigPilot {
                maks_iterasi: 3,
                ambang_input_pengguna_ms: 20,
                ..KonfigPilot::default()
            },
            &AtomicBool::new(false),
            false,
            &mut |_| {},
        );
        assert!(!laporan.selesai);
        assert!(sumber.klik.is_empty());
        // Berhenti darurat sejak awal: langsung berhenti.
        let laporan = jalankan_pilot_nyata(
            &mut sumber,
            &klien,
            "klik Simpan",
            "Simpan",
            KonfigPilot::default(),
            &AtomicBool::new(true),
            false,
            &mut |_| {},
        );
        assert!(!laporan.selesai);
        assert!(laporan.alasan.contains("berhenti darurat"));
    }

    fn klien_palsu() -> KlienVlm {
        KlienVlm::new(
            KonfigVlm::default(),
            Arc::new(TransportVlmPalsu) as Arc<dyn Transport>,
        )
    }

    fn konfig_cepat_gagal() -> KonfigPilot {
        KonfigPilot {
            maks_tanpa_progres: 2,
            tunggu_awal_ms: 1,
            ..KonfigPilot::default()
        }
    }

    #[test]
    fn vlm_meleset_layar_diam_tidak_selesai() {
        // Regresi false-positive: target non-UIA (kandidat
        // selalu kosong), klik VLM meleset, layar diam.
        // Kandidat kosong sesudah klik BUKAN bukti target
        // hilang karena sebelum klik pun tidak ada kandidat.
        let mut sumber = SumberPalsu {
            gambar: vec![gambar_dengan_tombol(40)],
            indeks: 0,
            kandidat: None,
            kandidat_setelah_klik: None,
            sinyal_tetap: false,
            sinyal_dari_klik: false,
            klik: Vec::new(),
            idle: Some(99_999),
        };
        let laporan = jalankan_pilot_nyata(
            &mut sumber,
            &klien_palsu(),
            "klik Simpan",
            "Simpan",
            konfig_cepat_gagal(),
            &AtomicBool::new(false),
            true,
            &mut |_| {},
        );
        assert!(!laporan.selesai, "{}", laporan.ringkasan());
        assert!(laporan.vlm >= 1 && !sumber.klik.is_empty());
    }

    #[test]
    fn jalur_cepat_target_hilang_layar_diam_selesai() {
        // Kontrol positif: kandidat ada sebelum klik jalur
        // cepat lalu hilang sesudahnya = terverifikasi walau
        // piksel layar diam.
        let mut sumber = SumberPalsu {
            gambar: vec![gambar_dengan_tombol(40)],
            indeks: 0,
            kandidat: Some(KandidatPilot {
                kandidat: KandidatUia {
                    label: "Simpan".to_string(),
                    rect: Rect2 {
                        x: 40,
                        y: 40,
                        w: 80,
                        h: 36,
                    },
                    skor_milli: 950,
                    sumber: "uia".to_string(),
                },
                dom_index: None,
            }),
            kandidat_setelah_klik: Some(None),
            sinyal_tetap: true,
            sinyal_dari_klik: false,
            klik: Vec::new(),
            idle: Some(99_999),
        };
        let laporan = jalankan_pilot_nyata(
            &mut sumber,
            &klien_palsu(),
            "klik Simpan",
            "Simpan",
            konfig_cepat_gagal(),
            &AtomicBool::new(false),
            true,
            &mut |_| {},
        );
        assert!(laporan.selesai, "{}", laporan.ringkasan());
        assert_eq!(laporan.jalur_cepat, 1);
    }

    fn sumber_dom(sinyal_dari_klik: bool) -> SumberPalsu {
        SumberPalsu {
            gambar: vec![gambar_dengan_tombol(40)],
            indeks: 0,
            kandidat: Some(KandidatPilot {
                kandidat: KandidatUia {
                    label: "Simpan".to_string(),
                    // Rect viewport jauh dari isi layar:
                    // tidak boleh jadi wilayah klik layar.
                    rect: Rect2 {
                        x: 500,
                        y: 400,
                        w: 80,
                        h: 36,
                    },
                    skor_milli: 1000,
                    sumber: "dom".to_string(),
                },
                dom_index: Some(3),
            }),
            kandidat_setelah_klik: None,
            sinyal_tetap: !sinyal_dari_klik,
            sinyal_dari_klik,
            klik: Vec::new(),
            idle: Some(99_999),
        }
    }

    #[test]
    fn klik_dom_terverifikasi_sinyal_dom_bukan_rect_viewport() {
        // Layar diam + kandidat tetap ada, tetapi sinyal
        // DOM/UIA berubah sesudah klik DOM = terverifikasi.
        let mut sumber = sumber_dom(true);
        let laporan = jalankan_pilot_nyata(
            &mut sumber,
            &klien_palsu(),
            "klik Simpan",
            "Simpan",
            konfig_cepat_gagal(),
            &AtomicBool::new(false),
            true,
            &mut |_| {},
        );
        assert!(laporan.selesai, "{}", laporan.ringkasan());
        assert_eq!(laporan.jalur_cepat, 1);
        // Sinyal diam + layar diam = tidak terverifikasi.
        let mut sumber = sumber_dom(false);
        let laporan = jalankan_pilot_nyata(
            &mut sumber,
            &klien_palsu(),
            "klik Simpan",
            "Simpan",
            konfig_cepat_gagal(),
            &AtomicBool::new(false),
            true,
            &mut |_| {},
        );
        assert!(!laporan.selesai, "{}", laporan.ringkasan());
        assert_eq!(sumber.klik.len(), 1);
    }

    #[test]
    fn bench_capture_diff_diukur_per_sampel() {
        // Regresi minor: capture/diff dulu hanya diukur di
        // sampel pertama lalu ditempel; kini tiap sampel
        // membawa angka capture/diff-nya sendiri.
        let img = gambar_dengan_tombol(40);
        let marks = vec![Mark {
            id: 1,
            rect: Rect2 {
                x: 40,
                y: 40,
                w: 80,
                h: 36,
            },
            normalized: (0, 0, 0, 0),
            label: "Simpan".to_string(),
            label_rect: None,
            score_milli: 900,
            sources: 1,
        }];
        let mut nomor = 0usize;
        let mut ambil_sampel = || {
            nomor += 1;
            Ok((img.clone(), marks.clone(), nomor as f64 * 10.0))
        };
        let hasil = bench_satu_model(
            &klien_palsu(),
            &mut ambil_sampel,
            "klik Simpan",
            3,
            &AtomicBool::new(false),
            true,
        );
        assert_eq!(hasil.berhasil, 3);
        let capture: Vec<f64> = hasil
            .latensi
            .sampel
            .iter()
            .map(|s| s.capture_diff_ms)
            .collect();
        assert_eq!(capture, vec![10.0, 20.0, 30.0]);
    }

    #[test]
    fn bench_uji_warmup_dan_sampel_terlabel_mock() {
        let img = gambar_dengan_tombol(40);
        let marks = vec![Mark {
            id: 1,
            rect: Rect2 {
                x: 40,
                y: 40,
                w: 80,
                h: 36,
            },
            normalized: (0, 0, 0, 0),
            label: "Simpan".to_string(),
            label_rect: None,
            score_milli: 900,
            sources: 1,
        }];
        let klien = KlienVlm::new(
            KonfigVlm::default(),
            Arc::new(TransportVlmPalsu) as Arc<dyn Transport>,
        );
        let hasil = bench_pilot_uji(&klien, &img, &marks, 3, &AtomicBool::new(false));
        assert_eq!(hasil.berhasil, 3);
        assert!(hasil.warmup_ms.is_some());
        assert!(hasil.latensi.mock);
        assert_eq!(hasil.latensi.sampel.len(), 3);
    }
}
