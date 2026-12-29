//! Runtime Pilot Loop nyata: menyambungkan `MesinPilot` +
//! `KlienVlm` ke eksekutor sungguhan.
//!
//! Satu langkah pilot = menemukan target berlabel di layar
//! dan mengkliknya, terverifikasi perubahan wilayah dan
//! harapan semantik langkah itu (label muncul / target
//! hilang / sinyal pohon berubah, dikonfirmasi tangkapan
//! kedua). Satu tugas pilot (v0.9.7) = rencana 1..=8 langkah
//! klik berantai Plan -> Act -> Verify -> Replan: replan
//! deterministik maks 2 (ulangi sekali, lalu label
//! alternatif), hanya label amplop rencana asli, maks 12
//! klik, deadline tugas. Jalur cepat UIA/DOM yang cukup
//! yakin tidak menyentuh VLM; bila buntu, crop wilayah
//! berubah + Set-of-Marks teredaksi ditanyakan ke VLM Ollama
//! loopback saja. Cooldown input Bos menunda loop, Berhenti
//! Darurat dan kill-switch batal-tugas memutus loop dan
//! inferensi, dan klik dieksekusi sumber nyata lewat jalur
//! aksi SEMAR yang sudah ada sehingga checkpoint bergrup
//! tugas/undo/audit ikut tercatat.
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

/// Maks langkah satu rencana tugas pilot.
pub const MAKS_LANGKAH_PILOT: usize = 8;
/// Maks replan deterministik satu tugas.
pub const MAKS_REPLAN_PILOT: u32 = 2;
/// Maks total klik satu tugas (semua langkah + replan).
pub const MAKS_KLIK_TUGAS_PILOT: u32 = 12;
/// Deadline total tugas termasuk warm-up VLM (ms); angka
/// awal untuk dikalibrasi benchmark laptop, bukan hasil ukur.
pub const DEADLINE_TUGAS_PILOT_MS: u64 = 180_000;

/// Harapan (post-condition) satu langkah sesudah klik
/// terverifikasi wilayahnya.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum HarapanLangkah {
    /// Perilaku lama: perubahan di sekitar wilayah klik
    /// cukup (default rencana satu langkah).
    WilayahBerubah,
    /// Label target tidak lagi jadi kandidat.
    TargetHilang,
    /// Label ini muncul sebagai kandidat/marks.
    LabelMuncul(String),
    /// Hash pohon UIA/DOM berubah dari sebelum klik.
    SinyalBerubah,
}

impl HarapanLangkah {
    pub fn label(&self) -> String {
        match self {
            HarapanLangkah::WilayahBerubah => "wilayah_berubah".to_string(),
            HarapanLangkah::TargetHilang => "target_hilang".to_string(),
            HarapanLangkah::LabelMuncul(label) => format!("label_muncul:{label}"),
            HarapanLangkah::SinyalBerubah => "sinyal_berubah".to_string(),
        }
    }

    /// Harapan semantik wajib tetap berlaku pada tangkapan
    /// konfirmasi kedua (menolak kedip animasi).
    fn semantik(&self) -> bool {
        !matches!(self, HarapanLangkah::WilayahBerubah)
    }
}

/// Satu langkah rencana pilot: klik target berlabel.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LangkahPilot {
    /// Konteks VLM langkah ini.
    pub tujuan: String,
    /// Label yang diklik.
    pub target_label: String,
    pub harapan: HarapanLangkah,
    /// Label kebalikan kompensasi untuk undo tugas
    /// (mis. "Batal"/"Kembali"); None = dampak klik jujur
    /// tidak terpulihkan mesin.
    pub kebalikan_label: Option<String>,
    /// Label alternatif replan langkah ini (amplop rencana).
    pub alternatif_label: Option<String>,
}

impl LangkahPilot {
    pub fn satu(tujuan: &str, target_label: &str) -> Self {
        Self {
            tujuan: tujuan.to_string(),
            target_label: target_label.to_string(),
            harapan: HarapanLangkah::WilayahBerubah,
            kebalikan_label: None,
            alternatif_label: None,
        }
    }
}

/// Rencana tugas pilot 1..=8 langkah klik saja. Langkah
/// ketik/tekan/shell tidak dicampur ke rantai pilot.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RencanaPilot {
    pub langkah: Vec<LangkahPilot>,
}

impl RencanaPilot {
    pub fn validasi(&self) -> Result<(), String> {
        if self.langkah.is_empty() || self.langkah.len() > MAKS_LANGKAH_PILOT {
            return Err(format!(
                "rencana pilot wajib 1..={MAKS_LANGKAH_PILOT} langkah"
            ));
        }
        for (indeks, langkah) in self.langkah.iter().enumerate() {
            let nomor = indeks + 1;
            // Kode kontrol/format tak terlihat di tujuan/label
            // tidak pernah cocok dengan label layar dan hanya
            // bisa menyamarkan teks di log/status.
            let teks = std::iter::once(&langkah.tujuan)
                .chain(std::iter::once(&langkah.target_label))
                .chain(langkah.kebalikan_label.iter())
                .chain(langkah.alternatif_label.iter())
                .chain(match &langkah.harapan {
                    HarapanLangkah::LabelMuncul(label) => Some(label),
                    _ => None,
                });
            if teks
                .flat_map(|t| t.chars())
                .any(|c| c.is_control() || crate::command::is_invisible_format(c))
            {
                return Err(format!(
                    "langkah {nomor}: tujuan/label tidak boleh memuat kode kontrol"
                ));
            }
            if langkah.tujuan.trim().is_empty() || langkah.tujuan.chars().count() > 500 {
                return Err(format!("langkah {nomor}: tujuan wajib 1..=500 karakter"));
            }
            if langkah.target_label.trim().is_empty() || langkah.target_label.chars().count() > 200
            {
                return Err(format!(
                    "langkah {nomor}: label target wajib 1..=200 karakter"
                ));
            }
            for (nama, nilai) in [
                ("kebalikan", &langkah.kebalikan_label),
                ("alternatif", &langkah.alternatif_label),
            ] {
                if let Some(label) = nilai {
                    if label.trim().is_empty() || label.chars().count() > 200 {
                        return Err(format!(
                            "langkah {nomor}: label {nama} wajib 1..=200 karakter"
                        ));
                    }
                }
            }
            if let HarapanLangkah::LabelMuncul(label) = &langkah.harapan {
                if label.trim().is_empty() || label.chars().count() > 200 {
                    return Err(format!(
                        "langkah {nomor}: label harapan wajib 1..=200 karakter"
                    ));
                }
            }
        }
        Ok(())
    }

    /// Amplop label rencana asli: label target, alternatif,
    /// dan kebalikan semua langkah. Kebalikan ikut amplop
    /// supaya patch replan yang mempertahankan kebalikan
    /// asli (diklik undo nanti) tidak ditolak; replan tetap
    /// tidak boleh memperkenalkan label di luar amplop ini.
    pub fn amplop_label(&self) -> Vec<String> {
        let mut amplop: Vec<String> = Vec::new();
        for langkah in &self.langkah {
            for label in std::iter::once(&langkah.target_label)
                .chain(langkah.alternatif_label.iter())
                .chain(langkah.kebalikan_label.iter())
            {
                if !amplop.contains(label) {
                    amplop.push(label.clone());
                }
            }
        }
        amplop
    }
}

/// Patch sufiks replan hanya sah bila setiap label targetnya
/// sudah ada di amplop rencana asli dan ukurannya terbatas;
/// patch di luar amplop ditolak utuh, tidak ada klik tambahan.
pub fn validasi_patch_replan(patch: &[LangkahPilot], amplop: &[String]) -> Result<(), String> {
    if patch.is_empty() || patch.len() > MAKS_LANGKAH_PILOT {
        return Err("patch replan di luar batas langkah".to_string());
    }
    for langkah in patch {
        // Target, alternatif (diklik replan berikutnya), dan
        // kebalikan (diklik undo) semuanya wajib di amplop:
        // label asing di field mana pun adalah klik di luar
        // rencana asli.
        for label in std::iter::once(&langkah.target_label)
            .chain(langkah.alternatif_label.iter())
            .chain(langkah.kebalikan_label.iter())
        {
            if !amplop.contains(label) {
                return Err(format!(
                    "patch replan memperkenalkan label {label:?} di luar amplop rencana asli; ditolak utuh"
                ));
            }
        }
    }
    RencanaPilot {
        langkah: patch.to_vec(),
    }
    .validasi()
}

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

impl TangkapanPilot {
    /// Geometri eksplisit tangkapan: (origin_x, origin_y,
    /// lebar, tinggi, sumber). Perubahan geometri antar
    /// tangkapan (pindah output, DXGI->GDI, resolusi ganti)
    /// membatalkan verifikasi yang sedang menunggu.
    pub fn geometri(&self) -> (i32, i32, u32, u32, &str) {
        (
            self.gambar.origin_x,
            self.gambar.origin_y,
            self.gambar.width,
            self.gambar.height,
            self.sumber.as_str(),
        )
    }
}

/// Kandidat jalur cepat beserta identitas aksinya: indeks DOM
/// CDP bila kandidat berasal dari DOM (klik lewat sesi CDP
/// terverifikasi identitas, bukan koordinat viewport), dan
/// apakah jalur pola aksesibilitas tersedia untuknya.
#[derive(Debug, Clone)]
pub struct KandidatPilot {
    pub kandidat: KandidatUia,
    pub dom_index: Option<usize>,
    pub pola_tersedia: bool,
}

/// Hasil satu klik pilot: ringkasan + id checkpoint
/// transaksi yang tercatat untuk klik itu.
#[derive(Debug, Clone)]
pub struct HasilKlikPilot {
    pub ringkasan: String,
    pub checkpoint_id: Option<u64>,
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
    /// Klik koordinat layar absolut (origin negatif sah)
    /// lewat jalur aksi SEMAR (checkpoint/undo/audit).
    fn klik_koordinat(&mut self, x: i32, y: i32, label: &str) -> Result<HasilKlikPilot, String>;
    /// Klik kandidat jalur cepat (UIA pola/koordinat atau DOM
    /// CDP terverifikasi), juga ber-checkpoint.
    fn klik_kandidat(&mut self, kandidat: &KandidatPilot) -> Result<HasilKlikPilot, String>;
    /// Ms sejak input terakhir Bos; None = tidak diketahui
    /// (termasuk tick klik sintetis SEMAR sendiri).
    fn idle_ms(&self) -> Option<u64>;
    /// Label ini ada sebagai kandidat cukup yakin sekarang?
    /// Bawaan: kandidat terbaik label itu skor >= 600 permil.
    fn ada_label(&mut self, label: &str) -> bool {
        self.kandidat(label)
            .0
            .is_some_and(|k| k.kandidat.skor_milli >= 600)
    }
    /// Info checkpoint klik berikutnya: grup tugas, label
    /// kebalikan kompensasi, label langkah asal.
    fn atur_info_klik(
        &mut self,
        _grup: Option<u64>,
        _kebalikan_label: Option<&str>,
        _label_langkah: Option<&str>,
    ) {
    }
    /// Klik berikutnya tanpa checkpoint (kompensasi undo
    /// tugas, sama seperti aksi kebalikan pemulihan).
    fn atur_tanpa_checkpoint(&mut self, _tanpa: bool) {}
    /// Penanda sela (epoch berhenti, urutan commit non-pilot,
    /// id checkpoint non-grup terakhir): hanya berubah oleh
    /// aksi di luar tugas, tidak oleh klik tugas sendiri.
    /// Berubah di antara/di tengah langkah = tugas disela,
    /// berhenti melapor.
    fn penanda_sela(&self) -> (u64, u64, u64) {
        (0, 0, 0)
    }
    /// Tumpukan checkpoint masih punya ruang tanpa membuang
    /// separuh grup tugas aktif?
    fn boleh_klik_bergrup(&self) -> bool {
        true
    }
    /// Pindah capture tugas ini ke layar virtual GDI (target
    /// di luar tangkapan DXGI tanpa jalur pola). True bila
    /// pindah; pengamatan segar wajib sesudahnya.
    fn pindah_capture_layar_virtual(&mut self) -> bool {
        false
    }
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
    /// Langkah berjalan (1-based), total langkah, id tugas.
    pub langkah: u32,
    pub total_langkah: u32,
    pub tugas_id: u64,
    /// Hook kill-switch Esc/mouse benar-benar terpasang.
    pub kill_switch_tersedia: bool,
}

impl StatusPilot {
    pub fn json(&self, berhenti_darurat: bool) -> String {
        format!(
            "{{\"ok\":true,\"jalan\":{},\"fase\":{},\"iterasi\":{},\"jalur\":{},\"pesan\":{},\"selesai\":{},\"berhenti_darurat\":{},\"langkah\":{},\"total_langkah\":{},\"tugas_id\":{},\"kill_switch_tersedia\":{}}}",
            self.jalan,
            escape_json(if self.fase.is_empty() { "selesai" } else { &self.fase }),
            self.iterasi,
            escape_json(&self.jalur),
            escape_json(&self.pesan),
            self.selesai,
            berhenti_darurat,
            self.langkah,
            self.total_langkah,
            self.tugas_id,
            self.kill_switch_tersedia,
        )
    }
}

/// Laporan akhir satu langkah pilot nyata.
#[derive(Debug, Clone)]
pub struct LaporanPilotNyata {
    pub selesai: bool,
    pub alasan: String,
    /// Kode alasan terstruktur: selesai | gagal_verifikasi |
    /// dibatalkan_pengguna | berhenti_darurat | disela |
    /// deadline | batas_klik | checkpoint_penuh | gagal.
    pub kode_alasan: String,
    pub iterasi: u32,
    pub jalur_cepat: u32,
    pub vlm: u32,
    pub klik: u32,
    pub sumber_capture: String,
    pub latensi: LaporanLatensiPilot,
    /// Id checkpoint transaksi klik terakhir langkah ini.
    pub checkpoint_id: Option<u64>,
    /// Semua id checkpoint klik langkah ini.
    pub checkpoint_ids: Vec<u64>,
}

impl LaporanPilotNyata {
    pub fn json(&self) -> String {
        let ids: Vec<String> = self.checkpoint_ids.iter().map(u64::to_string).collect();
        format!(
            "{{\"mock\":false,\"selesai\":{},\"alasan\":{},\"kode_alasan\":{},\"iterasi\":{},\"jalur_cepat\":{},\"vlm\":{},\"klik\":{},\"sumber_capture\":{},\"checkpoint_id\":{},\"checkpoint_ids\":[{}],\"latensi\":{}}}",
            self.selesai,
            escape_json(&self.alasan),
            escape_json(&self.kode_alasan),
            self.iterasi,
            self.jalur_cepat,
            self.vlm,
            self.klik,
            escape_json(&self.sumber_capture),
            self.checkpoint_id
                .map(|id| id.to_string())
                .unwrap_or_else(|| "null".to_string()),
            ids.join(","),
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

/// Hasil akhir satu langkah dalam laporan tugas.
#[derive(Debug, Clone)]
pub struct HasilLangkahPilot {
    pub indeks: usize,
    pub label: String,
    pub harapan: String,
    pub selesai: bool,
    pub alasan: String,
    pub kode_alasan: String,
    pub klik: u32,
    pub jalur_cepat: u32,
    pub vlm: u32,
    pub percobaan: u32,
    pub checkpoint_ids: Vec<u64>,
    pub kebalikan_label: Option<String>,
    /// Langkah tanpa kebalikan: dampak kliknya tidak
    /// terpulihkan mesin, dinyatakan apa adanya.
    pub tidak_terpulihkan: bool,
}

/// Laporan akhir satu tugas pilot multi-langkah.
#[derive(Debug, Clone)]
pub struct LaporanTugasPilot {
    pub selesai: bool,
    pub alasan: String,
    /// selesai | gagal_verifikasi | replan_habis |
    /// dibatalkan_pengguna | berhenti_darurat | disela |
    /// deadline | batas_klik | checkpoint_penuh | gagal
    pub kode_alasan: String,
    pub tugas_id: u64,
    pub langkah: Vec<HasilLangkahPilot>,
    pub total_langkah: usize,
    pub klik: u32,
    pub replan: u32,
    pub sumber_capture: String,
    pub kill_switch_tersedia: bool,
}

impl LaporanTugasPilot {
    pub fn json(&self) -> String {
        let langkah: Vec<String> = self
            .langkah
            .iter()
            .map(|l| {
                let ids: Vec<String> =
                    l.checkpoint_ids.iter().map(u64::to_string).collect();
                format!(
                    "{{\"indeks\":{},\"label\":{},\"harapan\":{},\"selesai\":{},\"alasan\":{},\"kode_alasan\":{},\"klik\":{},\"jalur_cepat\":{},\"vlm\":{},\"percobaan\":{},\"checkpoint_ids\":[{}],\"kebalikan_label\":{},\"tidak_terpulihkan\":{}}}",
                    l.indeks,
                    escape_json(&l.label),
                    escape_json(&l.harapan),
                    l.selesai,
                    escape_json(&l.alasan),
                    escape_json(&l.kode_alasan),
                    l.klik,
                    l.jalur_cepat,
                    l.vlm,
                    l.percobaan,
                    ids.join(","),
                    l.kebalikan_label
                        .as_deref()
                        .map(escape_json)
                        .unwrap_or_else(|| "null".to_string()),
                    l.tidak_terpulihkan,
                )
            })
            .collect();
        format!(
            "{{\"mock\":false,\"selesai\":{},\"alasan\":{},\"kode_alasan\":{},\"tugas_id\":{},\"total_langkah\":{},\"klik\":{},\"replan\":{},\"sumber_capture\":{},\"kill_switch_tersedia\":{},\"langkah\":[{}]}}",
            self.selesai,
            escape_json(&self.alasan),
            escape_json(&self.kode_alasan),
            self.tugas_id,
            self.total_langkah,
            self.klik,
            self.replan,
            escape_json(&self.sumber_capture),
            self.kill_switch_tersedia,
            langkah.join(","),
        )
    }

    pub fn ringkasan(&self) -> String {
        let selesai = self.langkah.iter().filter(|l| l.selesai).count();
        format!(
            "Tugas pilot {}: {} (langkah {}/{}, klik {}, replan {}, capture {})",
            if self.selesai { "selesai" } else { "berhenti" },
            self.alasan,
            selesai,
            self.total_langkah,
            self.klik,
            self.replan,
            self.sumber_capture,
        )
    }
}

fn tidur_abortable(ms: u64, abort: &dyn Fn() -> bool) -> bool {
    // True bila terputus abort di tengah tidur.
    let mut sisa = ms;
    while sisa > 0 {
        if abort() {
            return true;
        }
        let potong = sisa.min(10);
        std::thread::sleep(Duration::from_millis(potong));
        sisa -= potong;
    }
    abort()
}

fn rect_beririsan(a: Rect2, b: Rect2) -> bool {
    a.intersection(b).is_some()
}

/// Nilai harapan semantik pada keadaan sekarang. `kandidat`
/// adalah kandidat target tangkapan ini, `sinyal` sidik
/// pohonnya, `sinyal_sebelum_klik` sidik sebelum klik.
fn harapan_berlaku(
    sumber: &mut dyn SumberPilot,
    harapan: &HarapanLangkah,
    kandidat_ada: bool,
    kandidat_ada_sebelum_klik: bool,
    sinyal: &Option<SinyalUia>,
    sinyal_sebelum_klik: &Option<SinyalUia>,
) -> bool {
    match harapan {
        HarapanLangkah::WilayahBerubah => true,
        HarapanLangkah::TargetHilang => kandidat_ada_sebelum_klik && !kandidat_ada,
        HarapanLangkah::LabelMuncul(label) => sumber.ada_label(label),
        HarapanLangkah::SinyalBerubah => match sinyal {
            Some(baru) => baru.berubah_dari(sinyal_sebelum_klik.as_ref()),
            None => false,
        },
    }
}

/// Jalankan satu langkah pilot nyata sampai target terklik
/// terverifikasi + harapan berlaku, circuit breaker membuka,
/// batas iterasi/klik/deadline, atau abort (Berhenti Darurat
/// / kill-switch batal tugas; `kode_saat_abort` membedakan
/// alasannya). `status` dipanggil tiap ganti fase.
#[allow(clippy::too_many_arguments)]
pub fn jalankan_pilot_nyata(
    sumber: &mut dyn SumberPilot,
    klien: &KlienVlm,
    tujuan: &str,
    target_label: &str,
    harapan: &HarapanLangkah,
    konfig: KonfigPilot,
    maks_klik: u32,
    deadline: Option<Instant>,
    abort: &dyn Fn() -> bool,
    kode_saat_abort: &dyn Fn() -> &'static str,
    privasi_nyala: bool,
    status: &mut dyn FnMut(&StatusPilot),
) -> LaporanPilotNyata {
    let mut mesin = MesinPilot::new(konfig);
    let mut laporan = LaporanPilotNyata {
        selesai: false,
        alasan: "belum jalan".to_string(),
        kode_alasan: "gagal".to_string(),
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
        checkpoint_ids: Vec::new(),
    };
    let mut laporkan = |fase: FaseKerja, jalur: &str, pesan: &str, selesai: bool, iterasi: u32| {
        status(&StatusPilot {
            jalan: !selesai,
            fase: fase.label().to_string(),
            iterasi,
            jalur: jalur.to_string(),
            pesan: pesan.to_string(),
            selesai,
            ..StatusPilot::default()
        });
    };
    let alasan_abort = |kode: &str| -> String {
        if kode == "dibatalkan_pengguna" {
            "dibatalkan Bos lewat kill-switch; tugas berhenti, undo tugas tetap bisa".to_string()
        } else {
            "berhenti darurat aktif".to_string()
        }
    };

    let mut gambar_sebelum: Option<RgbaImage> = None;
    let mut geometri_sebelum: Option<(i32, i32, u32, u32, String)> = None;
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
    let mut sinyal_sebelum_klik: Option<SinyalUia> = None;
    let mut aksi_terakhir = String::new();
    let mut vlm_dihangatkan = false;
    let mut sudah_pindah_capture = false;
    // Pagar keras di luar MesinPilot: verifikasi + tunda tidak
    // boleh membuat loop tak berujung.
    let batas_putaran = konfig.maks_iterasi.saturating_mul(3).max(12);

    for _putaran in 0..batas_putaran {
        if abort() {
            laporan.kode_alasan = kode_saat_abort().to_string();
            laporan.alasan = alasan_abort(&laporan.kode_alasan);
            break;
        }
        if deadline.is_some_and(|batas| Instant::now() >= batas) {
            laporan.kode_alasan = "deadline".to_string();
            laporan.alasan = "deadline tugas pilot tercapai".to_string();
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
        // Geometri berubah (pindah output, DXGI->GDI, resolusi
        // ganti): buang gambar sebelum dan batalkan verifikasi
        // menggantung — perubahan geometri bukan bukti klik
        // berhasil. Pengamatan segar dari geometri baru.
        let geometri = {
            let (ox, oy, w, h, sumber_nama) = tangkapan.geometri();
            (ox, oy, w, h, sumber_nama.to_string())
        };
        if geometri_sebelum
            .as_ref()
            .is_some_and(|sebelum| *sebelum != geometri)
        {
            gambar_sebelum = None;
            sinyal_sebelum = None;
            if menunggu_verifikasi {
                mesin.catat_hasil_aksi(&aksi_terakhir, false);
                laporan.kode_alasan = "gagal_verifikasi".to_string();
                laporan.alasan =
                    "geometri tangkapan berubah di tengah verifikasi klik; hasil klik tidak diklaim"
                        .to_string();
                break;
            }
        }
        geometri_sebelum = Some(geometri);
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
        // wilayah klik / target hilang / sinyal DOM, DAN
        // harapan langkah berlaku (+ konfirmasi kedua untuk
        // harapan semantik).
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
            let klik_terverifikasi = berubah_di_wilayah || target_hilang || sinyal_dom_berubah;
            menunggu_verifikasi = false;
            if klik_terverifikasi {
                let harapan_ok = harapan_berlaku(
                    sumber,
                    harapan,
                    kandidat_pilot.is_some(),
                    kandidat_ada_sebelum_klik,
                    &sinyal,
                    &sinyal_sebelum_klik,
                );
                if !harapan_ok {
                    // Klik mengubah layar tetapi harapan tidak
                    // berlaku (mis. dialog salah): langkah
                    // gagal, tidak lanjut membabi buta dan
                    // tidak klik ulang target yang sama.
                    mesin.catat_hasil_aksi(&aksi_terakhir, false);
                    laporan.kode_alasan = "gagal_verifikasi".to_string();
                    laporan.alasan = format!(
                        "klik {target_label:?} terverifikasi wilayah tetapi harapan {} tidak berlaku",
                        harapan.label()
                    );
                    break;
                }
                if harapan.semantik() {
                    // Konfirmasi kedua ±150 ms kemudian:
                    // harapan harus tetap berlaku.
                    if tidur_abortable(150, abort) {
                        laporan.kode_alasan = kode_saat_abort().to_string();
                        laporan.alasan = alasan_abort(&laporan.kode_alasan);
                        break;
                    }
                    let konfirmasi = sumber.tangkap(250);
                    let tetap = match konfirmasi {
                        Ok(tangkapan2) => {
                            let geometri2 = {
                                let (ox, oy, w, h, nama) = tangkapan2.geometri();
                                (ox, oy, w, h, nama.to_string())
                            };
                            if geometri_sebelum.as_ref() != Some(&geometri2) {
                                false
                            } else {
                                let (kandidat2, sinyal2) = sumber.kandidat(target_label);
                                harapan_berlaku(
                                    sumber,
                                    harapan,
                                    kandidat2.is_some(),
                                    kandidat_ada_sebelum_klik,
                                    &sinyal2,
                                    &sinyal_sebelum_klik,
                                )
                            }
                        }
                        Err(_) => false,
                    };
                    if !tetap {
                        mesin.catat_hasil_aksi(&aksi_terakhir, false);
                        laporan.kode_alasan = "gagal_verifikasi".to_string();
                        laporan.alasan = format!(
                            "harapan {} tidak tetap berlaku pada tangkapan konfirmasi kedua",
                            harapan.label()
                        );
                        break;
                    }
                }
                mesin.catat_hasil_aksi(&aksi_terakhir, true);
                laporan.selesai = true;
                laporan.kode_alasan = "selesai".to_string();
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
                laporan.kode_alasan = kode_saat_abort().to_string();
                laporan.alasan = alasan_abort(&laporan.kode_alasan);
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
            berhenti_darurat: abort(),
            ms_sejak_input_pengguna: sumber.idle_ms(),
            tujuan_tercapai: false,
        };
        let (mut som_ms, mut vlm_ms, mut aksi_ms) = (0.0, 0.0, 0.0);
        let keputusan = mesin.langkah(&obs);
        laporan.iterasi = mesin.iterasi();
        // Pagar klik tugas + ruang checkpoint grup, dinilai
        // sebelum klik apa pun dieksekusi.
        let mau_klik = matches!(
            keputusan,
            KeputusanPilot::JalurCepat { .. } | KeputusanPilot::VlmCrop { .. }
        );
        if mau_klik && laporan.klik >= maks_klik {
            laporan.kode_alasan = "batas_klik".to_string();
            laporan.alasan = format!("batas klik tugas ({maks_klik}) tercapai");
            break;
        }
        if mau_klik && !sumber.boleh_klik_bergrup() {
            laporan.kode_alasan = "checkpoint_penuh".to_string();
            laporan.alasan =
                "tumpukan checkpoint penuh oleh grup tugas aktif; berhenti sebelum klik berikutnya agar undo tidak hilang"
                    .to_string();
            break;
        }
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
                    laporan.kode_alasan = kode_saat_abort().to_string();
                    laporan.alasan = alasan_abort(&laporan.kode_alasan);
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
                laporan.kode_alasan = "selesai".to_string();
                laporan.alasan = alasan;
                break;
            }
            KeputusanPilot::JalurCepat { kandidat } => {
                // Kandidat di luar persegi tangkapan tanpa
                // jalur pola: jangan klik koordinat membabi
                // buta dari rect tak terlihat — pindah capture
                // ke layar virtual GDI dan amati ulang, atau
                // gagal jujur bila tidak bisa.
                let batas_gambar = Rect2 {
                    x: 0,
                    y: 0,
                    w: tangkapan.gambar.width,
                    h: tangkapan.gambar.height,
                };
                let di_luar_tangkapan = kandidat.rect.intersection(batas_gambar).is_none();
                let pola = kandidat_pilot
                    .as_ref()
                    .is_some_and(|k| k.pola_tersedia || k.dom_index.is_some());
                if di_luar_tangkapan && !pola {
                    if !sudah_pindah_capture && sumber.pindah_capture_layar_virtual() {
                        sudah_pindah_capture = true;
                        gambar_sebelum = None;
                        geometri_sebelum = None;
                        sinyal_sebelum = None;
                        continue;
                    }
                    laporan.kode_alasan = "gagal_verifikasi".to_string();
                    laporan.alasan = format!(
                        "target {target_label:?} di luar tangkapan {} dan jalur pola tidak tersedia; klik koordinat membabi buta ditolak",
                        tangkapan.sumber
                    );
                    break;
                }
                laporkan(
                    FaseKerja::Bertindak,
                    "uia_dom",
                    &format!("klik jalur cepat {:?}", kandidat.label),
                    false,
                    mesin.iterasi(),
                );
                sinyal_sebelum_klik = sinyal.clone();
                let t = Instant::now();
                let hasil = match &kandidat_pilot {
                    Some(kp) => sumber.klik_kandidat(kp),
                    None => {
                        let (cx, cy) = kandidat.rect.center();
                        sumber.klik_koordinat(
                            cx.saturating_add(tangkapan.gambar.origin_x),
                            cy.saturating_add(tangkapan.gambar.origin_y),
                            &kandidat.label,
                        )
                    }
                };
                aksi_ms = t.elapsed().as_secs_f64() * 1000.0;
                match hasil {
                    Ok(hasil_klik) => {
                        laporan.jalur_cepat += 1;
                        laporan.klik += 1;
                        if let Some(id) = hasil_klik.checkpoint_id {
                            laporan.checkpoint_id = Some(id);
                            laporan.checkpoint_ids.push(id);
                        }
                        aksi_terakhir = format!("klik_uia:{}", kandidat.label);
                        kandidat_ada_sebelum_klik = true;
                        verifikasi_sinyal_dom = kandidat_pilot
                            .as_ref()
                            .is_some_and(|k| k.dom_index.is_some());
                        // Rect DOM = viewport, bukan layar:
                        // jangan pakai sebagai wilayah klik
                        // layar (verifikasi sinyal DOM di atas).
                        // Rect di luar tangkapan (klik pola
                        // monitor lain): wilayah hanya bila
                        // beririsan gambar.
                        wilayah_klik = if verifikasi_sinyal_dom {
                            None
                        } else {
                            kandidat.rect.intersection(batas_gambar)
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
                    let _ = klien.hangatkan_cek(abort);
                    if abort() {
                        laporan.kode_alasan = kode_saat_abort().to_string();
                        laporan.alasan = alasan_abort(&laporan.kode_alasan);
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
                        let hasil = klien.tanya_cek(&paket, &crop, tujuan, abort);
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
                                sinyal_sebelum_klik = sinyal.clone();
                                let t = Instant::now();
                                let klik = sumber.klik_koordinat(
                                    x.saturating_add(tangkapan.gambar.origin_x),
                                    y.saturating_add(tangkapan.gambar.origin_y),
                                    target_label,
                                );
                                aksi_ms = t.elapsed().as_secs_f64() * 1000.0;
                                match klik {
                                    Ok(hasil_klik) => {
                                        laporan.klik += 1;
                                        if let Some(id) = hasil_klik.checkpoint_id {
                                            laporan.checkpoint_id = Some(id);
                                            laporan.checkpoint_ids.push(id);
                                        }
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
                                laporan.kode_alasan = kode_saat_abort().to_string();
                                laporan.alasan = alasan_abort(&laporan.kode_alasan);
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
                laporan.kode_alasan = kode_saat_abort().to_string();
                laporan.alasan = alasan_abort(&laporan.kode_alasan);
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

/// Orkestrator tugas multi-langkah Plan -> Act -> Verify ->
/// Replan. Act/Verify per langkah = `jalankan_pilot_nyata`
/// yang sama (sesi capture + klien VLM diteruskan sumber/
/// klien yang sama, warm-up tidak diulang dari nol oleh
/// orkestrator). Replan deterministik maks 2: (1) ulangi
/// langkah sama sekali dengan pengamatan segar, (2) label
/// alternatif rencana — keduanya di dalam amplop label
/// rencana asli. Patch model di luar amplop ditolak
/// `validasi_patch_replan`; v0.9.7 belum menyambung patch
/// model, replan-nya deterministik saja (residu jujur).
/// Perintah Bos yang menyela di antara langkah (penanda sela
/// berubah di luar klik tugas sendiri) menghentikan tugas.
#[allow(clippy::too_many_arguments)]
pub fn jalankan_rencana_pilot(
    sumber: &mut dyn SumberPilot,
    klien: &KlienVlm,
    rencana: &RencanaPilot,
    tugas_id: u64,
    konfig: KonfigPilot,
    abort: &dyn Fn() -> bool,
    kode_saat_abort: &dyn Fn() -> &'static str,
    privasi_nyala: bool,
    status: &mut dyn FnMut(&StatusPilot),
) -> LaporanTugasPilot {
    let total = rencana.langkah.len();
    let mut laporan = LaporanTugasPilot {
        selesai: false,
        alasan: "belum jalan".to_string(),
        kode_alasan: "gagal".to_string(),
        tugas_id,
        langkah: Vec::new(),
        total_langkah: total,
        klik: 0,
        replan: 0,
        sumber_capture: "belum".to_string(),
        kill_switch_tersedia: false,
    };
    if let Err(alasan) = rencana.validasi() {
        laporan.alasan = alasan;
        return laporan;
    }
    let amplop = rencana.amplop_label();
    let deadline = Instant::now() + Duration::from_millis(DEADLINE_TUGAS_PILOT_MS);
    let mut langkah_kerja = rencana.langkah.clone();
    let mut percobaan = vec![0u32; total];
    let mut kode_awal: Vec<Option<String>> = vec![None; total];
    let mut indeks = 0usize;
    let penanda_terakhir = sumber.penanda_sela();
    while indeks < total {
        if abort() {
            laporan.kode_alasan = kode_saat_abort().to_string();
            laporan.alasan = if laporan.kode_alasan == "dibatalkan_pengguna" {
                "dibatalkan Bos lewat kill-switch; tugas berhenti, undo tugas tetap bisa"
                    .to_string()
            } else {
                "berhenti darurat aktif".to_string()
            };
            break;
        }
        if Instant::now() >= deadline {
            laporan.kode_alasan = "deadline".to_string();
            laporan.alasan = "deadline tugas pilot tercapai".to_string();
            break;
        }
        // Sela: penanda berubah sejak langkah kita terakhir
        // selesai = epoch berhenti naik atau perintah lain
        // menyela. Jangan lanjut dari keadaan yang digeser
        // orang lain.
        let penanda_kini = sumber.penanda_sela();
        if penanda_kini != penanda_terakhir {
            if penanda_kini.0 != penanda_terakhir.0 {
                laporan.kode_alasan = "berhenti_darurat".to_string();
                laporan.alasan = "berhenti darurat aktif".to_string();
            } else {
                laporan.kode_alasan = "disela".to_string();
                laporan.alasan =
                    "disela perintah lain di antara langkah; tugas berhenti melapor".to_string();
            }
            break;
        }
        let langkah = langkah_kerja[indeks].clone();
        percobaan[indeks] += 1;
        sumber.atur_info_klik(
            Some(tugas_id),
            langkah.kebalikan_label.as_deref(),
            Some(&langkah.target_label),
        );
        let sisa_klik = MAKS_KLIK_TUGAS_PILOT.saturating_sub(laporan.klik);
        let nomor = (indeks + 1) as u32;
        let total_u32 = total as u32;
        let mut status_langkah = |s: &StatusPilot| {
            let mut s = s.clone();
            s.langkah = nomor;
            s.total_langkah = total_u32;
            s.tugas_id = tugas_id;
            status(&s);
        };
        let hasil = jalankan_pilot_nyata(
            sumber,
            klien,
            &langkah.tujuan,
            &langkah.target_label,
            &langkah.harapan,
            konfig,
            sisa_klik,
            Some(deadline),
            abort,
            kode_saat_abort,
            privasi_nyala,
            &mut status_langkah,
        );
        laporan.klik += hasil.klik;
        laporan.sumber_capture = hasil.sumber_capture.clone();
        if kode_awal[indeks].is_none() && hasil.kode_alasan != "gagal" {
            kode_awal[indeks] = Some(hasil.kode_alasan.clone());
        }
        // Sela di TENGAH langkah: penanda hanya digeser aksi
        // luar tugas (klik sendiri tidak), jadi perubahan
        // selama langkah berjalan tidak boleh ditimpa jadi
        // baseline baru — itu menelan selaan diam-diam dan
        // langkah berikutnya jalan di keadaan yang digeser
        // perintah lain. Epoch berubah = berhenti darurat;
        // komponen lain berubah = disela. Keduanya terminal
        // sesudah hasil langkah ini dicatat di bawah.
        let penanda_sesudah = sumber.penanda_sela();
        let sela_tengah = if penanda_sesudah.0 != penanda_terakhir.0 {
            Some((
                "berhenti_darurat",
                "berhenti darurat aktif di tengah langkah; tugas berhenti melapor",
            ))
        } else if penanda_sesudah != penanda_terakhir {
            Some((
                "disela",
                "disela perintah lain di tengah langkah; tugas berhenti melapor",
            ))
        } else {
            None
        };
        let hasil_langkah = HasilLangkahPilot {
            indeks,
            label: langkah.target_label.clone(),
            harapan: langkah.harapan.label(),
            selesai: hasil.selesai,
            alasan: hasil.alasan.clone(),
            kode_alasan: hasil.kode_alasan.clone(),
            klik: hasil.klik,
            jalur_cepat: hasil.jalur_cepat,
            vlm: hasil.vlm,
            percobaan: percobaan[indeks],
            checkpoint_ids: hasil.checkpoint_ids.clone(),
            kebalikan_label: langkah.kebalikan_label.clone(),
            tidak_terpulihkan: langkah.kebalikan_label.is_none(),
        };
        if let Some((kode, alasan)) = sela_tengah {
            // Hasil langkah yang sudah terlanjur jalan tetap
            // dicatat jujur; langkah berikutnya tidak jalan.
            // Kode abort langkah sendiri (kill-switch/darurat
            // yang memang menghentikan langkah ini) tidak
            // ditimpa label sela.
            if !matches!(
                hasil.kode_alasan.as_str(),
                "dibatalkan_pengguna" | "berhenti_darurat"
            ) {
                laporan.kode_alasan = kode.to_string();
                laporan.alasan = alasan.to_string();
            } else {
                laporan.kode_alasan = hasil.kode_alasan.clone();
                laporan.alasan = hasil.alasan.clone();
            }
            laporan.langkah.push(hasil_langkah);
            break;
        }
        if hasil.selesai {
            laporan.langkah.push(hasil_langkah);
            indeks += 1;
            continue;
        }
        // Kode terminal tidak di-replan. Gagal verifikasi
        // sesudah klik benar-benar terjadi juga terminal:
        // mengulang/alternatif akan mengklik lagi sesudah
        // klik pertama mengubah layar (toggle/submit ganda),
        // atau sesudah geometri berubah di tengah verifikasi
        // sehingga hasil klik pertama tidak diketahui.
        if (hasil.kode_alasan == "gagal_verifikasi" && hasil.klik > 0)
            || matches!(
                hasil.kode_alasan.as_str(),
                "dibatalkan_pengguna"
                    | "berhenti_darurat"
                    | "deadline"
                    | "batas_klik"
                    | "checkpoint_penuh"
                    | "disela"
            )
        {
            laporan.kode_alasan = hasil.kode_alasan.clone();
            laporan.alasan = hasil.alasan.clone();
            laporan.langkah.push(hasil_langkah);
            break;
        }
        // Replan deterministik terbatas amplop label.
        let mut lanjut_replan = false;
        if laporan.replan < MAKS_REPLAN_PILOT && laporan.klik < MAKS_KLIK_TUGAS_PILOT {
            if percobaan[indeks] == 1 {
                // 1) Ulangi langkah yang sama sekali.
                laporan.replan += 1;
                lanjut_replan = true;
            } else if percobaan[indeks] == 2 {
                // 2) Label alternatif rencana, wajib amplop.
                if let Some(alternatif) = &langkah.alternatif_label {
                    if amplop.contains(alternatif) {
                        langkah_kerja[indeks].target_label = alternatif.clone();
                        laporan.replan += 1;
                        lanjut_replan = true;
                    }
                }
            }
        }
        if lanjut_replan {
            continue;
        }
        laporan.kode_alasan = if laporan.replan >= MAKS_REPLAN_PILOT {
            "replan_habis".to_string()
        } else if hasil.kode_alasan == "gagal" {
            // Sebab akar percobaan pertama (mis. harapan
            // tidak berlaku) tidak tertutup kegagalan
            // percobaan ulang yang generik.
            kode_awal[indeks]
                .clone()
                .unwrap_or_else(|| hasil.kode_alasan.clone())
        } else {
            hasil.kode_alasan.clone()
        };
        laporan.alasan = format!(
            "langkah {} {:?} gagal: {}",
            indeks + 1,
            langkah.target_label,
            hasil.alasan
        );
        laporan.langkah.push(hasil_langkah);
        break;
    }
    if indeks >= total {
        laporan.selesai = true;
        laporan.kode_alasan = "selesai".to_string();
        laporan.alasan = format!("semua {total} langkah terklik dan terverifikasi");
    }
    sumber.atur_info_klik(None, None, None);
    laporan
}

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
    abort: &dyn Fn() -> bool,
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
    match klien.hangatkan_cek(abort) {
        Ok(ms) => hasil.warmup_ms = Some(ms),
        Err(alasan) => {
            hasil.galat = Some(alasan);
            return hasil;
        }
    }
    for _ in 0..sampel.max(1) {
        if abort() {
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
        let jawaban = klien.tanya_cek(&paket, &crop, tujuan, abort);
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
        let satu = bench_satu_model(
            &klien,
            &mut ambil_sampel,
            tujuan,
            sampel,
            &|| abort.load(Ordering::SeqCst),
            false,
        );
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
    bench_satu_model(
        klien,
        &mut ambil_sampel,
        "klik target",
        sampel,
        &|| abort.load(Ordering::SeqCst),
        true,
    )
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
        fn klik_koordinat(
            &mut self,
            x: i32,
            y: i32,
            _label: &str,
        ) -> Result<HasilKlikPilot, String> {
            self.klik.push((x, y));
            Ok(HasilKlikPilot {
                ringkasan: "klik".to_string(),
                checkpoint_id: Some(self.klik.len() as u64),
            })
        }
        fn klik_kandidat(&mut self, kandidat: &KandidatPilot) -> Result<HasilKlikPilot, String> {
            let (x, y) = kandidat.kandidat.rect.center();
            self.klik.push((x, y));
            Ok(HasilKlikPilot {
                ringkasan: "klik kandidat".to_string(),
                checkpoint_id: Some(self.klik.len() as u64),
            })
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

    fn jalankan_uji(
        sumber: &mut SumberPalsu,
        klien: &KlienVlm,
        konfig: KonfigPilot,
        abort: bool,
        status: &mut dyn FnMut(&StatusPilot),
    ) -> LaporanPilotNyata {
        jalankan_pilot_nyata(
            sumber,
            klien,
            "klik Simpan",
            "Simpan",
            &HarapanLangkah::WilayahBerubah,
            konfig,
            MAKS_KLIK_TUGAS_PILOT,
            None,
            &|| abort,
            &|| "berhenti_darurat",
            true,
            status,
        )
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
                pola_tersedia: true,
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
        let laporan = jalankan_uji(
            &mut sumber,
            &klien,
            KonfigPilot::default(),
            false,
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
                pola_tersedia: true,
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
        let laporan = jalankan_uji(
            &mut sumber,
            &klien,
            KonfigPilot::default(),
            false,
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
        let laporan = jalankan_uji(
            &mut sumber,
            &klien,
            KonfigPilot {
                maks_iterasi: 3,
                ambang_input_pengguna_ms: 20,
                ..KonfigPilot::default()
            },
            false,
            &mut |_| {},
        );
        assert!(!laporan.selesai);
        assert!(sumber.klik.is_empty());
        // Berhenti darurat sejak awal: langsung berhenti.
        let laporan = jalankan_uji(
            &mut sumber,
            &klien,
            KonfigPilot::default(),
            true,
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
        let laporan = jalankan_uji(
            &mut sumber,
            &klien_palsu(),
            konfig_cepat_gagal(),
            false,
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
                pola_tersedia: true,
            }),
            kandidat_setelah_klik: Some(None),
            sinyal_tetap: true,
            sinyal_dari_klik: false,
            klik: Vec::new(),
            idle: Some(99_999),
        };
        let laporan = jalankan_uji(
            &mut sumber,
            &klien_palsu(),
            konfig_cepat_gagal(),
            false,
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
                pola_tersedia: true,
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
        let laporan = jalankan_uji(
            &mut sumber,
            &klien_palsu(),
            konfig_cepat_gagal(),
            false,
            &mut |_| {},
        );
        assert!(laporan.selesai, "{}", laporan.ringkasan());
        assert_eq!(laporan.jalur_cepat, 1);
        // Sinyal diam + layar diam = tidak terverifikasi.
        let mut sumber = sumber_dom(false);
        let laporan = jalankan_uji(
            &mut sumber,
            &klien_palsu(),
            konfig_cepat_gagal(),
            false,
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
            &|| false,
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
