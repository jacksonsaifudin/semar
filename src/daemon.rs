//! Pilar 5 (v0.9.4): daemon peristiwa lokal SEMAR.
//!
//! SEMAR memperhatikan perubahan di sekitar Bos tanpa
//! mengganggu: berkas berubah, clipboard berubah, fokus
//! jendela berpindah, dan Bos mulai diam (idle). Peristiwa
//! tidak langsung jadi interupsi — anggaran interupsi
//! (interruptibility budget) memutuskan tampil sekarang atau
//! cukup disiapkan diam-diam sebagai kartu HUD satu klik
//! (silent prep). Bos yang sedang aktif mengetik tidak
//! diganggu peristiwa biasa; yang mendesak tetap lewat.
//!
//! Jalur native Windows: `ReadDirectoryChangesW` (overlapped)
//! untuk direktori, `AddClipboardFormatListener` +
//! `WM_CLIPBOARDUPDATE` untuk clipboard, `SetWinEventHook`
//! (`EVENT_SYSTEM_FOREGROUND`) untuk fokus jendela, dan
//! `GetLastInputInfo` untuk idle. Di luar Windows fallback-nya
//! polling jujur berinterval (pindai direktori + hash
//! clipboard + jendela fokus dari backend desktop); idle di
//! luar Windows tidak dikarang — dilaporkan tidak diketahui
//! dan anggaran memperlakukannya sebagai Bos aktif (siapkan
//! diam, jangan interupsi).
//!
//! Privasi: isi clipboard tidak pernah disimpan/ditampilkan —
//! hanya hash + panjang (polling) atau nomor urutan sistem
//! (Windows). Judul jendela yang tampak memuat rahasia
//! diredaksi sebelum jadi peristiwa. Daemon ini hanya
//! mengamati dan menyiapkan; eksekusi tetap lewat perintah
//! SEMAR biasa sesudah satu klik Bos di HUD.

use std::collections::{BTreeMap, HashMap, VecDeque};
#[cfg(windows)]
use std::path::Path;
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{Receiver, SyncSender};
use std::sync::Arc;
use std::time::{Duration, SystemTime, UNIX_EPOCH};

/// Batas direktori yang dipantau sekaligus.
pub const MAKS_DIREKTORI_PANTAU: usize = 8;
/// Batas entri pindaian polling per direktori (rekursif).
pub const MAKS_ENTRI_PINDAI: usize = 2_000;
/// Kedalaman rekursi pindaian polling.
pub const MAKS_KEDALAMAN_PINDAI: usize = 4;
/// Batas kartu persiapan diam yang disimpan.
pub const MAKS_PERSIAPAN: usize = 32;
/// Umur kartu persiapan diam sebelum kedaluwarsa (30 menit).
pub const UMUR_PERSIAPAN_MS: u64 = 30 * 60 * 1_000;
/// Jendela penggabungan peristiwa sejenis (debounce).
pub const DEBOUNCE_MS: u64 = 1_500;
/// Kapasitas kanal peristiwa daemon ke HUD.
pub const KAPASITAS_KANAL: usize = 256;

pub fn sekarang_ms() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_millis() as u64)
        .unwrap_or(0)
}

/// Jenis peristiwa yang diamati daemon.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum JenisPeristiwa {
    BerkasBerubah,
    BerkasMuncul,
    BerkasHilang,
    ClipboardBerubah,
    FokusJendela,
    IdleMulai,
    IdleBerakhir,
}

impl JenisPeristiwa {
    pub fn label(self) -> &'static str {
        match self {
            JenisPeristiwa::BerkasBerubah => "berkas_berubah",
            JenisPeristiwa::BerkasMuncul => "berkas_muncul",
            JenisPeristiwa::BerkasHilang => "berkas_hilang",
            JenisPeristiwa::ClipboardBerubah => "clipboard_berubah",
            JenisPeristiwa::FokusJendela => "fokus_jendela",
            JenisPeristiwa::IdleMulai => "idle_mulai",
            JenisPeristiwa::IdleBerakhir => "idle_berakhir",
        }
    }
}

/// Tingkat kepentingan peristiwa untuk anggaran interupsi.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum Urgensi {
    Rendah,
    Normal,
    /// Melewati anggaran dan keadaan aktif Bos (tetap tercatat).
    Mendesak,
}

/// Satu peristiwa daemon. `ringkasan` aman ditampilkan di HUD:
/// tanpa isi clipboard, tanpa judul jendela berahasia.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PeristiwaDaemon {
    pub jenis: JenisPeristiwa,
    /// Kunci penggabungan, mis. path berkas atau "clipboard".
    pub kunci: String,
    pub ringkasan: String,
    pub urgensi: Urgensi,
    pub waktu_ms: u64,
    /// Idle Bos saat peristiwa terjadi; None = tidak diketahui
    /// di platform ini (tidak dikarang).
    pub idle_ms: Option<u64>,
    /// Aksi satu klik yang disarankan (perintah SEMAR), bila ada.
    pub aksi_satu_klik: Option<String>,
}

impl PeristiwaDaemon {
    pub fn baru(
        jenis: JenisPeristiwa,
        kunci: impl Into<String>,
        ringkasan: impl Into<String>,
        waktu_ms: u64,
    ) -> Self {
        PeristiwaDaemon {
            jenis,
            kunci: kunci.into(),
            ringkasan: ringkasan.into(),
            urgensi: Urgensi::Normal,
            waktu_ms,
            idle_ms: None,
            aksi_satu_klik: None,
        }
    }
}

/// Keputusan anggaran interupsi untuk satu peristiwa.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum KeputusanTampil {
    /// Tampilkan sekarang (mengonsumsi anggaran).
    Tampil,
    /// Jangan ganggu: siapkan diam-diam sebagai kartu HUD.
    SiapkanDiam,
    /// Anggaran interupsi jam ini habis: siapkan diam.
    TahanAnggaran,
    /// Bos sedang aktif (idle kecil/tidak diketahui): siapkan diam.
    TahanBosAktif,
    /// Terlalu rapat dengan interupsi sebelumnya: siapkan diam.
    TahanJeda,
}

impl KeputusanTampil {
    pub fn label(self) -> &'static str {
        match self {
            KeputusanTampil::Tampil => "tampil",
            KeputusanTampil::SiapkanDiam => "siapkan_diam",
            KeputusanTampil::TahanAnggaran => "tahan_anggaran",
            KeputusanTampil::TahanBosAktif => "tahan_bos_aktif",
            KeputusanTampil::TahanJeda => "tahan_jeda",
        }
    }

    pub fn mengganggu(self) -> bool {
        self == KeputusanTampil::Tampil
    }
}

/// Anggaran interupsi: berapa kali SEMAR boleh mengganggu Bos
/// per jam, jeda minimum antarinterupsi, dan idle minimum
/// sebelum interupsi biasa dianggap sopan.
#[derive(Debug, Clone)]
pub struct AnggaranInterupsi {
    pub maks_per_jam: usize,
    pub jeda_min_ms: u64,
    pub idle_min_ms: u64,
    tampil_pada: VecDeque<u64>,
}

impl Default for AnggaranInterupsi {
    fn default() -> Self {
        AnggaranInterupsi {
            maks_per_jam: 6,
            jeda_min_ms: 5 * 60 * 1_000,
            idle_min_ms: 20 * 1_000,
            tampil_pada: VecDeque::new(),
        }
    }
}

impl AnggaranInterupsi {
    pub fn baru(maks_per_jam: usize, jeda_min_ms: u64, idle_min_ms: u64) -> Self {
        AnggaranInterupsi {
            maks_per_jam: maks_per_jam.min(120),
            jeda_min_ms,
            idle_min_ms,
            tampil_pada: VecDeque::new(),
        }
    }

    fn pangkas(&mut self, sekarang: u64) {
        let batas = sekarang.saturating_sub(60 * 60 * 1_000);
        while self.tampil_pada.front().is_some_and(|t| *t <= batas) {
            self.tampil_pada.pop_front();
        }
    }

    /// Sisa anggaran interupsi jam berjalan.
    pub fn sisa(&mut self, sekarang: u64) -> usize {
        self.pangkas(sekarang);
        self.maks_per_jam.saturating_sub(self.tampil_pada.len())
    }

    /// Putuskan tanpa mencatat; catat lewat `catat_tampil`
    /// hanya bila benar-benar ditampilkan.
    pub fn putuskan(
        &mut self,
        sekarang: u64,
        urgensi: Urgensi,
        idle_ms: Option<u64>,
    ) -> KeputusanTampil {
        if urgensi == Urgensi::Mendesak {
            return KeputusanTampil::Tampil;
        }
        if urgensi == Urgensi::Rendah {
            return KeputusanTampil::SiapkanDiam;
        }
        // Idle tidak diketahui diperlakukan Bos aktif: lebih
        // baik menyiapkan diam daripada mengganggu buta.
        match idle_ms {
            Some(idle) if idle >= self.idle_min_ms => {}
            _ => return KeputusanTampil::TahanBosAktif,
        }
        self.pangkas(sekarang);
        if let Some(terakhir) = self.tampil_pada.back() {
            if sekarang.saturating_sub(*terakhir) < self.jeda_min_ms {
                return KeputusanTampil::TahanJeda;
            }
        }
        if self.tampil_pada.len() >= self.maks_per_jam {
            return KeputusanTampil::TahanAnggaran;
        }
        KeputusanTampil::Tampil
    }

    pub fn catat_tampil(&mut self, sekarang: u64) {
        self.pangkas(sekarang);
        self.tampil_pada.push_back(sekarang);
    }
}

/// Kartu persiapan diam di HUD: satu klik menjalankan `aksi`
/// (perintah SEMAR) atau, tanpa aksi, mengakui ringkasannya.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PersiapanDiam {
    pub id: u64,
    pub kunci: String,
    pub judul: String,
    pub aksi: Option<String>,
    pub dibuat_ms: u64,
    pub kedaluwarsa_ms: u64,
    /// Berapa peristiwa sejenis tergabung ke kartu ini.
    pub tergabung: u32,
}

/// Toko kartu persiapan diam: terbatas, dedup per kunci,
/// kedaluwarsa, ambil = konsumsi (satu klik sekali jalan).
#[derive(Debug, Default)]
pub struct TokoPersiapan {
    kartu: Vec<PersiapanDiam>,
    berikut_id: u64,
}

impl TokoPersiapan {
    pub fn new() -> Self {
        TokoPersiapan::default()
    }

    fn buang_kedaluwarsa(&mut self, sekarang: u64) {
        self.kartu.retain(|k| k.kedaluwarsa_ms > sekarang);
    }

    /// Tambah/perbarui kartu per kunci. Kartu sejenis yang
    /// masih hidup diperbarui judul/aksinya dan hitungan
    /// gabungannya naik, bukan menumpuk kartu baru.
    pub fn tambah(
        &mut self,
        kunci: &str,
        judul: String,
        aksi: Option<String>,
        sekarang: u64,
    ) -> u64 {
        self.buang_kedaluwarsa(sekarang);
        if let Some(k) = self.kartu.iter_mut().find(|k| k.kunci == kunci) {
            k.judul = judul;
            if aksi.is_some() {
                k.aksi = aksi;
            }
            k.tergabung = k.tergabung.saturating_add(1);
            k.kedaluwarsa_ms = sekarang.saturating_add(UMUR_PERSIAPAN_MS);
            return k.id;
        }
        self.berikut_id = self.berikut_id.wrapping_add(1).max(1);
        let id = self.berikut_id;
        self.kartu.push(PersiapanDiam {
            id,
            kunci: kunci.to_string(),
            judul,
            aksi,
            dibuat_ms: sekarang,
            kedaluwarsa_ms: sekarang.saturating_add(UMUR_PERSIAPAN_MS),
            tergabung: 1,
        });
        // Penuh: buang yang paling tua, bukan yang baru.
        while self.kartu.len() > MAKS_PERSIAPAN {
            self.kartu.remove(0);
        }
        id
    }

    pub fn daftar(&mut self, sekarang: u64) -> Vec<PersiapanDiam> {
        self.buang_kedaluwarsa(sekarang);
        self.kartu.clone()
    }

    /// Ambil kartu untuk dijalankan satu klik; kartu hilang
    /// sesudah diambil (tidak bisa diklik dobel) dan kartu
    /// kedaluwarsa tidak bisa diambil.
    pub fn ambil(&mut self, id: u64, sekarang: u64) -> Option<PersiapanDiam> {
        self.buang_kedaluwarsa(sekarang);
        let pos = self.kartu.iter().position(|k| k.id == id)?;
        Some(self.kartu.remove(pos))
    }

    pub fn hapus(&mut self, id: u64) -> bool {
        let sebelum = self.kartu.len();
        self.kartu.retain(|k| k.id != id);
        self.kartu.len() != sebelum
    }

    pub fn len(&self) -> usize {
        self.kartu.len()
    }

    pub fn is_empty(&self) -> bool {
        self.kartu.is_empty()
    }
}

/// Hasil mesin daemon untuk satu peristiwa masuk.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct HasilDaemon {
    pub keputusan: KeputusanTampil,
    pub persiapan_id: Option<u64>,
    /// Peristiwa tergabung ke peristiwa sejenis sebelumnya
    /// dalam jendela debounce (tidak membuat kartu baru).
    pub tergabung: bool,
}

/// Mesin daemon murni: debounce + anggaran + persiapan diam.
/// Kolektor platform (Windows native / polling) hanya
/// mengirim `PeristiwaDaemon` ke sini lewat kanal.
#[derive(Debug, Default)]
pub struct MesinDaemon {
    pub anggaran: AnggaranInterupsi,
    pub persiapan: TokoPersiapan,
    terakhir: HashMap<String, u64>,
    pub total_peristiwa: u64,
    pub total_tampil: u64,
    pub total_tergabung: u64,
}

impl MesinDaemon {
    pub fn new() -> Self {
        MesinDaemon::default()
    }

    pub fn terima(&mut self, peristiwa: &PeristiwaDaemon) -> HasilDaemon {
        self.total_peristiwa = self.total_peristiwa.saturating_add(1);
        let kunci_gabung = format!("{}:{}", peristiwa.jenis.label(), peristiwa.kunci);
        // Debounce: ledakan peristiwa sejenis (simpan berkas
        // memicu belasan notifikasi) jadi satu kartu.
        let tergabung = self
            .terakhir
            .get(&kunci_gabung)
            .is_some_and(|t| peristiwa.waktu_ms.saturating_sub(*t) < DEBOUNCE_MS);
        self.terakhir.insert(kunci_gabung, peristiwa.waktu_ms);
        // Peta debounce tidak tumbuh tanpa batas.
        if self.terakhir.len() > 512 {
            let batas = peristiwa.waktu_ms.saturating_sub(DEBOUNCE_MS * 4);
            self.terakhir.retain(|_, t| *t > batas);
        }
        let persiapan_id = self.persiapan.tambah(
            &format!("{}:{}", peristiwa.jenis.label(), peristiwa.kunci),
            peristiwa.ringkasan.clone(),
            peristiwa.aksi_satu_klik.clone(),
            peristiwa.waktu_ms,
        );
        if tergabung {
            self.total_tergabung = self.total_tergabung.saturating_add(1);
            return HasilDaemon {
                keputusan: KeputusanTampil::SiapkanDiam,
                persiapan_id: Some(persiapan_id),
                tergabung: true,
            };
        }
        let keputusan =
            self.anggaran
                .putuskan(peristiwa.waktu_ms, peristiwa.urgensi, peristiwa.idle_ms);
        if keputusan.mengganggu() {
            self.anggaran.catat_tampil(peristiwa.waktu_ms);
            self.total_tampil = self.total_tampil.saturating_add(1);
        }
        HasilDaemon {
            keputusan,
            persiapan_id: Some(persiapan_id),
            tergabung: false,
        }
    }
}

/// Cara daemon mengamati platform ini, dinyatakan jujur.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ModePantau {
    /// Peristiwa native Windows (ReadDirectoryChangesW,
    /// clipboard listener, WinEvent hook, GetLastInputInfo).
    WindowsNative,
    /// Fallback polling berinterval di luar Windows.
    PollingFallback { interval_ms: u64 },
}

impl ModePantau {
    pub fn label(&self) -> String {
        match self {
            ModePantau::WindowsNative => "windows-native".to_string(),
            ModePantau::PollingFallback { interval_ms } => {
                format!("polling-fallback:{interval_ms}ms")
            }
        }
    }
}

pub fn mode_platform(interval_poll_ms: u64) -> ModePantau {
    if cfg!(windows) {
        ModePantau::WindowsNative
    } else {
        ModePantau::PollingFallback {
            interval_ms: interval_poll_ms.clamp(500, 60_000),
        }
    }
}

/// Konfigurasi daemon.
#[derive(Debug, Clone)]
pub struct KonfigDaemon {
    pub direktori: Vec<PathBuf>,
    pub interval_poll_ms: u64,
    pub pantau_clipboard: bool,
    pub pantau_fokus: bool,
    /// Ambang idle untuk peristiwa IdleMulai.
    pub ambang_idle_ms: u64,
}

impl Default for KonfigDaemon {
    fn default() -> Self {
        KonfigDaemon {
            direktori: Vec::new(),
            interval_poll_ms: 2_000,
            pantau_clipboard: true,
            pantau_fokus: true,
            ambang_idle_ms: 5 * 60 * 1_000,
        }
    }
}

impl KonfigDaemon {
    /// Normalisasi: direktori unik, terbatas, hanya yang ada
    /// dan benar direktori; interval dijepit wajar.
    pub fn normalisasi(mut self) -> Result<Self, String> {
        let mut unik: Vec<PathBuf> = Vec::new();
        for dir in self.direktori.drain(..) {
            if !dir.is_dir() {
                return Err(format!(
                    "direktori pantau tidak ada/bukan direktori: {}",
                    dir.display()
                ));
            }
            if !unik.contains(&dir) {
                unik.push(dir);
            }
        }
        if unik.len() > MAKS_DIREKTORI_PANTAU {
            return Err(format!(
                "direktori pantau maks {MAKS_DIREKTORI_PANTAU}, diberikan {}",
                unik.len()
            ));
        }
        self.direktori = unik;
        self.interval_poll_ms = self.interval_poll_ms.clamp(500, 60_000);
        self.ambang_idle_ms = self.ambang_idle_ms.clamp(10_000, 24 * 60 * 60 * 1_000);
        Ok(self)
    }
}

/// Keadaan teramati satu putaran polling. Isi clipboard tidak
/// pernah ada di sini: hanya hash + panjang + (bila isinya
/// satu URL http/https) aksi satu klik membuka URL itu.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct KeadaanPoll {
    pub berkas: BTreeMap<PathBuf, (u64, i64)>,
    pub clipboard_hash: Option<String>,
    pub clipboard_panjang: usize,
    pub clipboard_aksi: Option<String>,
    pub jendela_fokus: Option<String>,
    pub idle_ms: Option<u64>,
}

/// Pindai direktori rekursif terbatas: path -> (ukuran, mtime
/// detik). Symlink tidak diikuti (tidak keluar pohon pantau).
pub fn pindai_direktori(direktori: &[PathBuf]) -> BTreeMap<PathBuf, (u64, i64)> {
    let mut out = BTreeMap::new();
    let mut tumpukan: Vec<(PathBuf, usize)> = direktori.iter().map(|d| (d.clone(), 0)).collect();
    while let Some((dir, kedalaman)) = tumpukan.pop() {
        if out.len() >= MAKS_ENTRI_PINDAI {
            break;
        }
        let Ok(entri) = std::fs::read_dir(&dir) else {
            continue;
        };
        for entri in entri.flatten() {
            if out.len() >= MAKS_ENTRI_PINDAI {
                break;
            }
            let Ok(tipe) = entri.file_type() else {
                continue;
            };
            if tipe.is_symlink() {
                continue;
            }
            let path = entri.path();
            if tipe.is_dir() {
                if kedalaman < MAKS_KEDALAMAN_PINDAI {
                    tumpukan.push((path, kedalaman + 1));
                }
            } else if tipe.is_file() {
                if let Ok(meta) = entri.metadata() {
                    let mtime = meta
                        .modified()
                        .ok()
                        .and_then(|t| t.duration_since(UNIX_EPOCH).ok())
                        .map(|d| d.as_secs() as i64)
                        .unwrap_or(0);
                    out.insert(path, (meta.len(), mtime));
                }
            }
        }
    }
    out
}

/// Judul jendela aman tampil: dipotong, dan diredaksi utuh
/// bila tampak memuat rahasia.
pub fn judul_aman(judul: &str) -> String {
    let judul = judul.trim();
    if judul.is_empty() {
        return "(tanpa judul)".to_string();
    }
    if crate::persist::contains_secret(judul) {
        return "(judul diredaksi)".to_string();
    }
    judul.chars().take(120).collect()
}

/// Beda dua keadaan polling menjadi peristiwa. Putaran
/// pertama (lama kosong total) tidak meledakkan peristiwa
/// untuk semua berkas yang sudah ada: pemanggil memakai
/// keadaan pertama sebagai garis dasar.
pub fn diff_poll(
    lama: &KeadaanPoll,
    baru: &KeadaanPoll,
    waktu_ms: u64,
    ambang_idle_ms: u64,
) -> Vec<PeristiwaDaemon> {
    let mut out = Vec::new();
    for (path, keadaan) in &baru.berkas {
        match lama.berkas.get(path) {
            None => out.push(PeristiwaDaemon::baru(
                JenisPeristiwa::BerkasMuncul,
                path.display().to_string(),
                format!("Berkas baru: {}", path.display()),
                waktu_ms,
            )),
            Some(sebelum) if sebelum != keadaan => out.push(PeristiwaDaemon::baru(
                JenisPeristiwa::BerkasBerubah,
                path.display().to_string(),
                format!("Berkas berubah: {}", path.display()),
                waktu_ms,
            )),
            _ => {}
        }
    }
    for path in lama.berkas.keys() {
        if !baru.berkas.contains_key(path) {
            out.push(PeristiwaDaemon::baru(
                JenisPeristiwa::BerkasHilang,
                path.display().to_string(),
                format!("Berkas hilang: {}", path.display()),
                waktu_ms,
            ));
        }
    }
    if lama.clipboard_hash != baru.clipboard_hash && baru.clipboard_hash.is_some() {
        let mut p = PeristiwaDaemon::baru(
            JenisPeristiwa::ClipboardBerubah,
            "clipboard",
            format!(
                "Clipboard berubah ({} karakter, isi tidak disimpan)",
                baru.clipboard_panjang
            ),
            waktu_ms,
        );
        p.aksi_satu_klik = baru.clipboard_aksi.clone();
        out.push(p);
    }
    if lama.jendela_fokus != baru.jendela_fokus {
        if let Some(judul) = &baru.jendela_fokus {
            let mut p = PeristiwaDaemon::baru(
                JenisPeristiwa::FokusJendela,
                "fokus",
                format!("Fokus jendela: {}", judul_aman(judul)),
                waktu_ms,
            );
            p.urgensi = Urgensi::Rendah;
            out.push(p);
        }
    }
    match (lama.idle_ms, baru.idle_ms) {
        (Some(sebelum), Some(kini)) if sebelum < ambang_idle_ms && kini >= ambang_idle_ms => {
            let mut p = PeristiwaDaemon::baru(
                JenisPeristiwa::IdleMulai,
                "idle",
                format!("Bos diam {} menit", kini / 60_000),
                waktu_ms,
            );
            p.urgensi = Urgensi::Rendah;
            out.push(p);
        }
        (Some(sebelum), Some(kini)) if sebelum >= ambang_idle_ms && kini < ambang_idle_ms => {
            let mut p = PeristiwaDaemon::baru(
                JenisPeristiwa::IdleBerakhir,
                "idle",
                "Bos aktif lagi",
                waktu_ms,
            );
            p.urgensi = Urgensi::Rendah;
            out.push(p);
        }
        _ => {}
    }
    for p in &mut out {
        p.idle_ms = baru.idle_ms;
    }
    out
}

/// Aksi satu klik dari isi clipboard bila isinya persis satu
/// URL http/https tanpa spasi; selain itu None. URL utuh
/// hanya masuk aksi (dijalankan atas klik Bos), ringkasan
/// peristiwa tidak memuatnya.
pub fn aksi_dari_clipboard(isi: &str) -> Option<String> {
    let isi = isi.trim();
    if isi.len() > 2_048 || isi.chars().any(|c| c.is_whitespace() || c.is_control()) {
        return None;
    }
    if isi.starts_with("https://") || isi.starts_with("http://") {
        Some(format!("buka {isi}"))
    } else {
        None
    }
}

/// Ambil keadaan polling nyata sekarang. Clipboard dibaca
/// hanya untuk di-hash lalu dibuang; kegagalan baca = None
/// jujur, bukan isi karangan.
pub fn ambil_keadaan_poll(konfig: &KonfigDaemon) -> KeadaanPoll {
    let mut keadaan = KeadaanPoll {
        berkas: pindai_direktori(&konfig.direktori),
        idle_ms: idle_ms_sekarang(),
        ..KeadaanPoll::default()
    };
    if konfig.pantau_clipboard {
        use crate::desktop::Desktop;
        if let Ok(isi) = crate::desktop::SystemDesktop.read_clipboard() {
            keadaan.clipboard_hash = Some(crate::sha256::sha256_hex(isi.as_bytes()));
            keadaan.clipboard_panjang = isi.chars().count();
            keadaan.clipboard_aksi = aksi_dari_clipboard(&isi);
        }
    }
    if konfig.pantau_fokus {
        keadaan.jendela_fokus = jendela_fokus_sekarang();
    }
    keadaan
}

/// Idle Bos sekarang; None di luar Windows (tidak dikarang).
pub fn idle_ms_sekarang() -> Option<u64> {
    #[cfg(windows)]
    {
        windows_impl::idle_ms()
    }
    #[cfg(not(windows))]
    {
        None
    }
}

/// Tick mentah input terakhir OS (`dwTime` GetLastInputInfo,
/// modulo 2^32); None di luar Windows/gagal. Pilot memakainya
/// membedakan klik sintetisnya sendiri dari input Bos.
pub fn last_input_tick() -> Option<u32> {
    #[cfg(windows)]
    {
        windows_impl::last_input_tick()
    }
    #[cfg(not(windows))]
    {
        None
    }
}

/// Idle dari tick mentah, dengan penanda klik sendiri: selama
/// tick OS masih sama dengan tick sesudah klik sintetis SEMAR,
/// idle dianggap tidak diketahui (None = tidak ada cooldown
/// palsu 1,5 dtk). Tick berubah lagi = input sungguhan
/// sesudah klik kita, cooldown berlaku normal. Input Bos pada
/// milidetik yang persis sama dengan klik sendiri tidak bisa
/// dibedakan dari tick saja — batas jujur mekanisme ini.
pub fn idle_dari_tick(
    tick_kini_os: u32,
    tick_input_terakhir: u32,
    tick_klik_sendiri: Option<u32>,
) -> Option<u64> {
    if tick_klik_sendiri == Some(tick_input_terakhir) {
        return None;
    }
    Some(tick_kini_os.wrapping_sub(tick_input_terakhir) as u64)
}

// ---------------------------------------------------------------------
// Kill-switch tugas pilot (v0.9.7): Esc 2x fisik / klik mouse
// fisik / gerakan mouse besar membatalkan TUGAS pilot saja,
// bukan Berhenti Darurat penuh — checkpoint undo tugas tetap
// hidup sesudahnya. Hook observasi WH_KEYBOARD_LL +
// WH_MOUSE_LL hanya selama tugas berjalan, selalu meneruskan
// kejadian (Esc tidak pernah ditelan), tidak mencatat tombol
// lain, tidak menyimpan apa pun selain pemicunya.
// ---------------------------------------------------------------------

/// Jendela Esc kedua sesudah Esc pertama (ms).
pub const JENDELA_ESC_DUA_KALI_MS: u64 = 600;
/// Jendela akumulasi gerakan mouse ambil-alih (ms).
pub const JENDELA_GERAK_MOUSE_MS: u64 = 600;
/// Jarak gerak mouse fisik dalam jendela yang dianggap
/// mengambil alih (px). Gerakan kecil = cooldown biasa.
pub const AMBANG_GERAK_MOUSE_PX: f64 = 350.0;
/// Toleransi posisi kursor yang diharapkan dari gerakan
/// sintetis SEMAR sendiri (px per sumbu).
pub const TOLERANSI_KURSOR_SENDIRI_PX: i32 = 24;

/// Pemicu pembatalan tugas pilot oleh Bos.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PemicuBatalPilot {
    EscDuaKali,
    MouseTombol,
    MouseGerak,
}

/// Catat pemicu kill-switch pertama saja: gerak mouse
/// sesudah Esc 2x tidak menimpa pemicu di audit log.
pub fn catat_pemicu_pertama(
    slot: &std::sync::Mutex<Option<PemicuBatalPilot>>,
    pemicu: PemicuBatalPilot,
) {
    slot.lock()
        .unwrap_or_else(|e| e.into_inner())
        .get_or_insert(pemicu);
}

impl PemicuBatalPilot {
    pub fn label(&self) -> &'static str {
        match self {
            PemicuBatalPilot::EscDuaKali => "esc2x",
            PemicuBatalPilot::MouseTombol => "mouse_tombol",
            PemicuBatalPilot::MouseGerak => "mouse_gerak",
        }
    }
}

/// Penilai kill-switch murni (teruji di semua platform):
/// hook Windows hanya meneruskan kejadian mentah ke sini.
/// `injected` = flag OS untuk input sintetis; `penanda_semar`
/// = dwExtraInfo milik SEMAR sendiri. Keduanya tidak pernah
/// dihitung sebagai ambil-alih Bos.
#[derive(Debug, Default)]
pub struct PenilaiKillSwitch {
    esc_pertama_ms: Option<u64>,
    esc_sedang_ditekan: bool,
    posisi_mouse_terakhir: Option<(i32, i32)>,
    gerak: VecDeque<(u64, f64)>,
}

impl PenilaiKillSwitch {
    pub fn new() -> Self {
        Self::default()
    }

    /// Esc ditekan. Dua kali fisik dengan lepas di antaranya
    /// (anti auto-repeat) dalam jendela = batalkan tugas.
    pub fn esc_tekan(
        &mut self,
        sekarang: u64,
        injected: bool,
        penanda_semar: bool,
    ) -> Option<PemicuBatalPilot> {
        if injected || penanda_semar || self.esc_sedang_ditekan {
            return None;
        }
        self.esc_sedang_ditekan = true;
        match self.esc_pertama_ms {
            Some(pertama) if sekarang.saturating_sub(pertama) <= JENDELA_ESC_DUA_KALI_MS => {
                self.esc_pertama_ms = None;
                Some(PemicuBatalPilot::EscDuaKali)
            }
            _ => {
                self.esc_pertama_ms = Some(sekarang);
                None
            }
        }
    }

    /// Esc dilepas (fisik saja yang membuka anti-repeat).
    pub fn esc_lepas(&mut self, injected: bool, penanda_semar: bool) {
        if !injected && !penanda_semar {
            self.esc_sedang_ditekan = false;
        }
    }

    /// Tombol mouse fisik turun = ambil alih seketika.
    pub fn mouse_tombol(
        &mut self,
        injected: bool,
        penanda_semar: bool,
    ) -> Option<PemicuBatalPilot> {
        if injected || penanda_semar {
            None
        } else {
            Some(PemicuBatalPilot::MouseTombol)
        }
    }

    /// Gerakan mouse: akumulasi jarak fisik dalam jendela;
    /// gerak menuju/berada dalam toleransi posisi kursor
    /// sintetis SEMAR yang diharapkan tidak dihitung (gerakan
    /// SetCursorPos bertahap belum tentu terflag injected).
    pub fn mouse_gerak(
        &mut self,
        sekarang: u64,
        x: i32,
        y: i32,
        injected: bool,
        penanda_semar: bool,
        diharapkan: Option<(i32, i32)>,
    ) -> Option<PemicuBatalPilot> {
        if injected || penanda_semar {
            self.posisi_mouse_terakhir = Some((x, y));
            return None;
        }
        if let Some((hx, hy)) = diharapkan {
            if (i64::from(x) - i64::from(hx)).abs() <= i64::from(TOLERANSI_KURSOR_SENDIRI_PX)
                && (i64::from(y) - i64::from(hy)).abs() <= i64::from(TOLERANSI_KURSOR_SENDIRI_PX)
            {
                self.posisi_mouse_terakhir = Some((x, y));
                self.gerak.clear();
                return None;
            }
        }
        let jarak = match self.posisi_mouse_terakhir {
            Some((lx, ly)) => {
                let dx = (i64::from(x) - i64::from(lx)) as f64;
                let dy = (i64::from(y) - i64::from(ly)) as f64;
                (dx * dx + dy * dy).sqrt()
            }
            None => 0.0,
        };
        self.posisi_mouse_terakhir = Some((x, y));
        while let Some(&(waktu, _)) = self.gerak.front() {
            if sekarang.saturating_sub(waktu) > JENDELA_GERAK_MOUSE_MS {
                self.gerak.pop_front();
            } else {
                break;
            }
        }
        if jarak > 0.0 {
            self.gerak.push_back((sekarang, jarak));
        }
        let total: f64 = self.gerak.iter().map(|(_, j)| *j).sum();
        if total >= AMBANG_GERAK_MOUSE_PX {
            self.gerak.clear();
            Some(PemicuBatalPilot::MouseGerak)
        } else {
            None
        }
    }
}

/// Pegangan pengawas kill-switch satu tugas pilot. Drop =
/// hook dilepas dan thread pengawas berhenti; di luar tugas
/// Esc/mouse Bos tidak diawasi sama sekali.
pub struct PengawasKillSwitch {
    pemicu: Arc<std::sync::Mutex<Option<PemicuBatalPilot>>>,
    tersedia: bool,
    alasan_tidak_tersedia: Option<String>,
    #[cfg(windows)]
    thread_id: Arc<std::sync::atomic::AtomicU32>,
    thread: Option<std::thread::JoinHandle<()>>,
}

impl PengawasKillSwitch {
    /// Hook benar-benar terpasang (Windows). Di platform lain
    /// jujur false, bukan pura-pura ada.
    pub fn tersedia(&self) -> bool {
        self.tersedia
    }

    pub fn alasan_tidak_tersedia(&self) -> Option<&str> {
        self.alasan_tidak_tersedia.as_deref()
    }

    /// Pemicu yang membatalkan tugas, bila ada.
    pub fn pemicu(&self) -> Option<PemicuBatalPilot> {
        *self.pemicu.lock().unwrap_or_else(|e| e.into_inner())
    }
}

impl Drop for PengawasKillSwitch {
    fn drop(&mut self) {
        #[cfg(windows)]
        {
            let id = self.thread_id.load(Ordering::SeqCst);
            if id != 0 {
                windows_impl::bangunkan_loop_pesan(&self.thread_id);
            }
        }
        if let Some(thread) = self.thread.take() {
            let _ = thread.join();
        }
    }
}

/// Mulai pengawas kill-switch untuk satu tugas pilot:
/// pemicu menyetel `abort_tugas` (bukan Berhenti Darurat).
pub fn mulai_pengawas_kill_switch(abort_tugas: Arc<AtomicBool>) -> PengawasKillSwitch {
    let pemicu: Arc<std::sync::Mutex<Option<PemicuBatalPilot>>> =
        Arc::new(std::sync::Mutex::new(None));
    #[cfg(windows)]
    {
        let thread_id = Arc::new(std::sync::atomic::AtomicU32::new(0));
        let (siap_tx, siap_rx) = std::sync::mpsc::channel::<Result<(), String>>();
        let pemicu_thread = Arc::clone(&pemicu);
        let thread_id_thread = Arc::clone(&thread_id);
        let thread = std::thread::spawn(move || {
            windows_impl::loop_hook_kill_switch(
                abort_tugas,
                pemicu_thread,
                thread_id_thread,
                siap_tx,
            );
        });
        match siap_rx.recv_timeout(Duration::from_secs(2)) {
            Ok(Ok(())) => PengawasKillSwitch {
                pemicu,
                tersedia: true,
                alasan_tidak_tersedia: None,
                thread_id,
                thread: Some(thread),
            },
            Ok(Err(alasan)) => {
                let _ = thread.join();
                PengawasKillSwitch {
                    pemicu,
                    tersedia: false,
                    alasan_tidak_tersedia: Some(alasan),
                    thread_id,
                    thread: None,
                }
            }
            Err(_) => PengawasKillSwitch {
                pemicu,
                tersedia: false,
                alasan_tidak_tersedia: Some(
                    "hook kill-switch tidak siap dalam 2 detik".to_string(),
                ),
                thread_id,
                thread: Some(thread),
            },
        }
    }
    #[cfg(not(windows))]
    {
        let _ = abort_tugas;
        PengawasKillSwitch {
            pemicu,
            tersedia: false,
            alasan_tidak_tersedia: Some(
                "kill-switch Esc/mouse hanya Windows; di platform ini tidak tersedia".to_string(),
            ),
            thread: None,
        }
    }
}

/// Judul jendela fokus sekarang, bila terbaca.
pub fn jendela_fokus_sekarang() -> Option<String> {
    #[cfg(windows)]
    {
        windows_impl::judul_fokus()
    }
    #[cfg(not(windows))]
    {
        use crate::desktop::Desktop;
        crate::desktop::SystemDesktop
            .windows()
            .ok()?
            .into_iter()
            .find(|w| w.focused)
            .map(|w| {
                if w.title.trim().is_empty() {
                    w.app
                } else {
                    w.title
                }
            })
    }
}

/// Pegangan daemon berjalan. `berhenti` (atau drop)
/// menghentikan semua thread kolektor dan menunggu mereka.
pub struct DaemonHandle {
    berhenti_flag: Arc<AtomicBool>,
    thread: Vec<std::thread::JoinHandle<()>>,
    pub mode: ModePantau,
    #[cfg(windows)]
    thread_pesan: Arc<std::sync::atomic::AtomicU32>,
}

impl DaemonHandle {
    /// Mulai daemon: kolektor platform mengirim peristiwa ke
    /// kanal terbatas; kanal penuh membuang peristiwa baru
    /// (dihitung di ringkasan status pemanggil lewat selisih
    /// total), tidak pernah memblokir kolektor.
    pub fn mulai(konfig: KonfigDaemon) -> Result<(Self, Receiver<PeristiwaDaemon>), String> {
        let konfig = konfig.normalisasi()?;
        let mode = mode_platform(konfig.interval_poll_ms);
        let (kirim, terima) = std::sync::mpsc::sync_channel(KAPASITAS_KANAL);
        let berhenti_flag = Arc::new(AtomicBool::new(false));
        #[cfg(windows)]
        let thread_pesan = Arc::new(std::sync::atomic::AtomicU32::new(0));
        let mut thread = Vec::new();
        #[cfg(windows)]
        {
            windows_impl::mulai_kolektor(
                &konfig,
                &kirim,
                &berhenti_flag,
                &thread_pesan,
                &mut thread,
            )?;
        }
        #[cfg(not(windows))]
        {
            let flag = Arc::clone(&berhenti_flag);
            let kirim_poll = kirim.clone();
            let pegangan = std::thread::Builder::new()
                .name("semar-daemon-poll".to_string())
                .spawn(move || putaran_polling(konfig, kirim_poll, flag))
                .map_err(|e| format!("thread daemon gagal dimulai: {e}"))?;
            thread.push(pegangan);
        }
        Ok((
            DaemonHandle {
                berhenti_flag,
                thread,
                mode,
                #[cfg(windows)]
                thread_pesan,
            },
            terima,
        ))
    }

    pub fn berjalan(&self) -> bool {
        !self.berhenti_flag.load(Ordering::SeqCst)
    }

    pub fn berhenti(mut self) {
        self.hentikan();
    }

    fn hentikan(&mut self) {
        self.berhenti_flag.store(true, Ordering::SeqCst);
        #[cfg(windows)]
        windows_impl::bangunkan_loop_pesan(&self.thread_pesan);
        for pegangan in self.thread.drain(..) {
            let _ = pegangan.join();
        }
    }
}

impl Drop for DaemonHandle {
    fn drop(&mut self) {
        self.hentikan();
    }
}

fn kirim_peristiwa(kirim: &SyncSender<PeristiwaDaemon>, peristiwa: PeristiwaDaemon) {
    // Kanal penuh: buang yang baru, kolektor tidak boleh macet.
    let _ = kirim.try_send(peristiwa);
}

#[cfg(not(windows))]
fn putaran_polling(
    konfig: KonfigDaemon,
    kirim: SyncSender<PeristiwaDaemon>,
    berhenti: Arc<AtomicBool>,
) {
    // Keadaan pertama = garis dasar, bukan ledakan peristiwa.
    let mut lama = ambil_keadaan_poll(&konfig);
    while !berhenti.load(Ordering::SeqCst) {
        // Tidur terpotong supaya berhenti terasa seketika.
        let mut sisa = konfig.interval_poll_ms;
        while sisa > 0 && !berhenti.load(Ordering::SeqCst) {
            let potong = sisa.min(100);
            std::thread::sleep(Duration::from_millis(potong));
            sisa -= potong;
        }
        if berhenti.load(Ordering::SeqCst) {
            break;
        }
        let baru = ambil_keadaan_poll(&konfig);
        for peristiwa in diff_poll(&lama, &baru, sekarang_ms(), konfig.ambang_idle_ms) {
            kirim_peristiwa(&kirim, peristiwa);
        }
        lama = baru;
    }
}

/// Ringkasan status daemon untuk HUD/audit: mode jujur,
/// hitungan, sisa anggaran. Tanpa isi clipboard/judul mentah.
pub fn ringkasan_status(mode: &ModePantau, mesin: &mut MesinDaemon, sekarang: u64) -> String {
    format!(
        "daemon {} | peristiwa {} (tampil {}, tergabung {}) | persiapan diam {} | sisa anggaran interupsi {}/jam",
        mode.label(),
        mesin.total_peristiwa,
        mesin.total_tampil,
        mesin.total_tergabung,
        mesin.persiapan.len(),
        mesin.anggaran.sisa(sekarang),
    )
}

// =====================================================================
// Kolektor native Windows. unsafe hanya FFI OS di modul ini,
// per-statement, berkomentar SAFETY (inventaris SECURITY.md
// diperbarui korektor bersama tes inventaris).
// =====================================================================

#[cfg(windows)]
mod windows_impl {
    use super::*;
    use std::ffi::c_void;
    use std::sync::atomic::{AtomicU32, AtomicUsize};

    type Handle = *mut c_void;
    const INVALID_HANDLE: isize = -1;
    const FILE_LIST_DIRECTORY: u32 = 0x0001;
    const FILE_SHARE_READ: u32 = 0x1;
    const FILE_SHARE_WRITE: u32 = 0x2;
    const FILE_SHARE_DELETE: u32 = 0x4;
    const OPEN_EXISTING: u32 = 3;
    const FILE_FLAG_BACKUP_SEMANTICS: u32 = 0x0200_0000;
    const FILE_FLAG_OVERLAPPED: u32 = 0x4000_0000;
    const FILE_NOTIFY_CHANGE_FILE_NAME: u32 = 0x1;
    const FILE_NOTIFY_CHANGE_DIR_NAME: u32 = 0x2;
    const FILE_NOTIFY_CHANGE_SIZE: u32 = 0x8;
    const FILE_NOTIFY_CHANGE_LAST_WRITE: u32 = 0x10;
    const WAIT_OBJECT_0: u32 = 0;
    const WAIT_TIMEOUT: u32 = 258;
    const ERROR_IO_PENDING: u32 = 997;
    const WM_CLIPBOARDUPDATE: u32 = 0x031D;
    const WM_QUIT: u32 = 0x0012;
    const EVENT_SYSTEM_FOREGROUND: u32 = 0x0003;
    const WINEVENT_OUTOFCONTEXT: u32 = 0x0000;
    const HWND_MESSAGE: isize = -3;

    #[repr(C)]
    struct Overlapped {
        internal: usize,
        internal_high: usize,
        offset: u32,
        offset_high: u32,
        event: Handle,
    }

    #[repr(C)]
    struct LastInputInfo {
        cb_size: u32,
        dw_time: u32,
    }

    type WndProc = extern "system" fn(Handle, u32, usize, isize) -> isize;
    type WinEventProc = extern "system" fn(Handle, u32, Handle, i32, i32, u32, u32);

    #[repr(C)]
    struct WndClassExW {
        cb_size: u32,
        style: u32,
        wnd_proc: Option<WndProc>,
        cls_extra: i32,
        wnd_extra: i32,
        instance: Handle,
        icon: Handle,
        cursor: Handle,
        background: Handle,
        menu_name: *const u16,
        class_name: *const u16,
        icon_sm: Handle,
    }

    /// MSG Win32 persis: HWND, UINT, WPARAM, LPARAM, DWORD
    /// time, POINT pt, DWORD lPrivate. Padding penyelarasan
    /// disisipkan `repr(C)` sendiri — jangan tambah field
    /// `_pad` manual: di 32-bit itu menggeser semua field
    /// sesudahnya. Ukuran sah: 48 byte di 64-bit
    /// (8+4+pad4+8+8+4+8+4+pad4), 32 byte di 32-bit
    /// (4+4+4+4+4+8+4, tanpa padding).
    #[repr(C)]
    struct Msg {
        hwnd: Handle,
        message: u32,
        w_param: usize,
        l_param: isize,
        time: u32,
        pt_x: i32,
        pt_y: i32,
        _private: u32,
    }

    const _: () = {
        #[cfg(target_pointer_width = "64")]
        {
            assert!(std::mem::size_of::<Msg>() == 48);
            assert!(std::mem::offset_of!(Msg, w_param) == 16);
            assert!(std::mem::offset_of!(Msg, l_param) == 24);
            assert!(std::mem::offset_of!(Msg, time) == 32);
            assert!(std::mem::offset_of!(Msg, pt_x) == 36);
            assert!(std::mem::offset_of!(Msg, _private) == 44);
        }
        #[cfg(target_pointer_width = "32")]
        {
            assert!(std::mem::size_of::<Msg>() == 32);
            assert!(std::mem::offset_of!(Msg, w_param) == 8);
            assert!(std::mem::offset_of!(Msg, l_param) == 12);
            assert!(std::mem::offset_of!(Msg, time) == 16);
            assert!(std::mem::offset_of!(Msg, pt_x) == 20);
            assert!(std::mem::offset_of!(Msg, _private) == 28);
        }
    };

    #[link(name = "kernel32")]
    extern "system" {
        fn CreateFileW(
            name: *const u16,
            access: u32,
            share: u32,
            security: *mut c_void,
            disposition: u32,
            flags: u32,
            template: Handle,
        ) -> Handle;
        fn ReadDirectoryChangesW(
            dir: Handle,
            buffer: *mut c_void,
            buffer_len: u32,
            watch_subtree: i32,
            filter: u32,
            bytes_returned: *mut u32,
            overlapped: *mut Overlapped,
            completion: *mut c_void,
        ) -> i32;
        fn CreateEventW(
            security: *mut c_void,
            manual_reset: i32,
            initial: i32,
            name: *const u16,
        ) -> Handle;
        fn WaitForSingleObject(handle: Handle, ms: u32) -> u32;
        fn GetOverlappedResult(
            file: Handle,
            overlapped: *mut Overlapped,
            transferred: *mut u32,
            wait: i32,
        ) -> i32;
        fn CancelIoEx(file: Handle, overlapped: *mut Overlapped) -> i32;
        fn CloseHandle(handle: Handle) -> i32;
        fn GetLastError() -> u32;
        fn GetTickCount64() -> u64;
        fn GetCurrentThreadId() -> u32;
        fn GetModuleHandleW(name: *const u16) -> Handle;
    }

    #[link(name = "user32")]
    extern "system" {
        fn GetForegroundWindow() -> Handle;
        fn GetWindowTextW(hwnd: Handle, text: *mut u16, max: i32) -> i32;
        fn GetLastInputInfo(info: *mut LastInputInfo) -> i32;
        fn AddClipboardFormatListener(hwnd: Handle) -> i32;
        fn RemoveClipboardFormatListener(hwnd: Handle) -> i32;
        fn GetClipboardSequenceNumber() -> u32;
        fn RegisterClassExW(class: *const WndClassExW) -> u16;
        fn UnregisterClassW(name: *const u16, instance: Handle) -> i32;
        fn CreateWindowExW(
            ex_style: u32,
            class_name: *const u16,
            window_name: *const u16,
            style: u32,
            x: i32,
            y: i32,
            width: i32,
            height: i32,
            parent: Handle,
            menu: Handle,
            instance: Handle,
            param: *mut c_void,
        ) -> Handle;
        fn DestroyWindow(hwnd: Handle) -> i32;
        fn GetMessageW(msg: *mut Msg, hwnd: Handle, min: u32, max: u32) -> i32;
        fn PeekMessageW(msg: *mut Msg, hwnd: Handle, min: u32, max: u32, remove: u32) -> i32;
        fn TranslateMessage(msg: *const Msg) -> i32;
        fn DispatchMessageW(msg: *const Msg) -> isize;
        fn DefWindowProcW(hwnd: Handle, msg: u32, w: usize, l: isize) -> isize;
        fn SetWinEventHook(
            min: u32,
            max: u32,
            module: Handle,
            proc: WinEventProc,
            process: u32,
            thread: u32,
            flags: u32,
        ) -> Handle;
        fn UnhookWinEvent(hook: Handle) -> i32;
        fn PostThreadMessageW(thread: u32, msg: u32, w: usize, l: isize) -> i32;
        fn SetWindowsHookExW(id: i32, proc: HookProc, instance: Handle, thread: u32) -> Handle;
        fn UnhookWindowsHookEx(hook: Handle) -> i32;
        fn CallNextHookEx(hook: Handle, code: i32, w: usize, l: isize) -> isize;
    }

    static URUTAN_CLIPBOARD: AtomicU32 = AtomicU32::new(0);
    static URUTAN_FOKUS: AtomicU32 = AtomicU32::new(0);
    static HWND_FOKUS: AtomicUsize = AtomicUsize::new(0);

    extern "system" fn wnd_proc(hwnd: Handle, msg: u32, w: usize, l: isize) -> isize {
        if msg == WM_CLIPBOARDUPDATE {
            URUTAN_CLIPBOARD.fetch_add(1, Ordering::SeqCst);
            return 0;
        }
        // SAFETY: hwnd/msg/w/l persis dari sistem untuk jendela
        // pesan-saja milik thread loop pesan ini.
        #[allow(unsafe_code)]
        unsafe {
            DefWindowProcW(hwnd, msg, w, l)
        }
    }

    extern "system" fn win_event_proc(
        _hook: Handle,
        event: u32,
        hwnd: Handle,
        _id_object: i32,
        _id_child: i32,
        _thread: u32,
        _time: u32,
    ) {
        if event == EVENT_SYSTEM_FOREGROUND && !hwnd.is_null() {
            HWND_FOKUS.store(hwnd as usize, Ordering::SeqCst);
            URUTAN_FOKUS.fetch_add(1, Ordering::SeqCst);
        }
    }

    fn lebar_nol(teks: &str) -> Vec<u16> {
        teks.encode_utf16().chain(std::iter::once(0)).collect()
    }

    pub fn idle_ms() -> Option<u64> {
        let mut info = LastInputInfo {
            cb_size: std::mem::size_of::<LastInputInfo>() as u32,
            dw_time: 0,
        };
        // SAFETY: info hidup, cb_size persis ukuran struct-nya.
        #[allow(unsafe_code)]
        let ok = unsafe { GetLastInputInfo(&mut info) };
        if ok == 0 {
            return None;
        }
        // SAFETY: tanpa argumen, hanya membaca tick sistem.
        #[allow(unsafe_code)]
        let kini = unsafe { GetTickCount64() } as u32;
        // Aritmetika modulo 2^32 sama dengan dwTime.
        Some(kini.wrapping_sub(info.dw_time) as u64)
    }

    // ---- Kill-switch tugas pilot: hook observasi LL ----
    const WH_KEYBOARD_LL: i32 = 13;
    const WH_MOUSE_LL: i32 = 14;
    const WM_KEYDOWN: u32 = 0x0100;
    const WM_KEYUP: u32 = 0x0101;
    const WM_SYSKEYUP: u32 = 0x0105;
    const WM_MOUSEMOVE: u32 = 0x0200;
    const VK_ESCAPE: u32 = 0x1B;
    const LLKHF_INJECTED: u32 = 0x10;
    const LLMHF_INJECTED: u32 = 0x01;

    #[repr(C)]
    struct KbdLlHook {
        vk_code: u32,
        _scan_code: u32,
        flags: u32,
        _time: u32,
        extra: usize,
    }

    #[repr(C)]
    struct MouseLlHook {
        pt_x: i32,
        pt_y: i32,
        _mouse_data: u32,
        flags: u32,
        _time: u32,
        extra: usize,
    }

    type HookProc = extern "system" fn(i32, usize, isize) -> isize;

    /// Keadaan hook di thread pengawas sendiri: callback LL
    /// berjalan di thread yang memasang hook (loop pesannya),
    /// jadi thread_local aman tanpa kunci lintas thread.
    struct KeadaanHook {
        penilai: super::PenilaiKillSwitch,
        abort_tugas: Arc<AtomicBool>,
        pemicu: Arc<std::sync::Mutex<Option<super::PemicuBatalPilot>>>,
    }

    thread_local! {
        static KEADAAN_HOOK: std::cell::RefCell<Option<KeadaanHook>> =
            const { std::cell::RefCell::new(None) };
    }

    fn catat_pemicu(pemicu: Option<super::PemicuBatalPilot>) {
        let Some(pemicu) = pemicu else { return };
        KEADAAN_HOOK.with(|sel| {
            if let Some(keadaan) = sel.borrow().as_ref() {
                super::catat_pemicu_pertama(&keadaan.pemicu, pemicu);
                // Batalkan TUGAS saja: Berhenti Darurat penuh
                // tidak disentuh, undo tugas tetap hidup.
                keadaan.abort_tugas.store(true, Ordering::SeqCst);
            }
        });
    }

    extern "system" fn hook_keyboard(code: i32, w: usize, l: isize) -> isize {
        if code >= 0 && l != 0 {
            // SAFETY: l adalah penunjuk KBDLLHOOKSTRUCT dari
            // sistem selama callback ini; hanya dibaca.
            #[allow(unsafe_code)]
            let info = unsafe { &*(l as *const KbdLlHook) };
            if info.vk_code == VK_ESCAPE {
                let injected = info.flags & LLKHF_INJECTED != 0;
                let penanda = info.extra == crate::desktop::PENANDA_INPUT_SEMAR;
                let pesan = w as u32;
                KEADAAN_HOOK.with(|sel| {
                    if let Some(keadaan) = sel.borrow_mut().as_mut() {
                        // Esc biasa saja: Alt+Esc datang
                        // sebagai WM_SYSKEYDOWN dan tidak
                        // membatalkan tugas.
                        if pesan == WM_KEYDOWN {
                            let pemicu =
                                keadaan
                                    .penilai
                                    .esc_tekan(super::sekarang_ms(), injected, penanda);
                            if let Some(pemicu) = pemicu {
                                // Pemicu pertama yang menang di
                                // audit log, tidak ditimpa gerak
                                // mouse sesudahnya.
                                super::catat_pemicu_pertama(&keadaan.pemicu, pemicu);
                                keadaan.abort_tugas.store(true, Ordering::SeqCst);
                            }
                        } else if pesan == WM_KEYUP || pesan == WM_SYSKEYUP {
                            // Lepas Esc saat Alt ikut ditekan
                            // datang sebagai SYSKEYUP: tetap
                            // lepas fisik, kalau tidak status
                            // anti-repeat macet dan Esc ganda
                            // berikutnya tidak membatalkan.
                            keadaan.penilai.esc_lepas(injected, penanda);
                        }
                    }
                });
            }
        }
        // Observasi saja: Esc selalu diteruskan ke aplikasi.
        // SAFETY: argumen persis dari sistem; hook berikutnya
        // dalam rantai menerima kejadian yang sama.
        #[allow(unsafe_code)]
        unsafe {
            CallNextHookEx(std::ptr::null_mut(), code, w, l)
        }
    }

    extern "system" fn hook_mouse(code: i32, w: usize, l: isize) -> isize {
        if code >= 0 && l != 0 {
            // SAFETY: l adalah penunjuk MSLLHOOKSTRUCT dari
            // sistem selama callback ini; hanya dibaca.
            #[allow(unsafe_code)]
            let info = unsafe { &*(l as *const MouseLlHook) };
            let injected = info.flags & LLMHF_INJECTED != 0;
            let penanda = info.extra == crate::desktop::PENANDA_INPUT_SEMAR;
            let pesan = w as u32;
            let pemicu = KEADAAN_HOOK.with(|sel| {
                let mut pinjam = sel.borrow_mut();
                let Some(keadaan) = pinjam.as_mut() else {
                    return None;
                };
                if pesan == WM_MOUSEMOVE {
                    keadaan.penilai.mouse_gerak(
                        super::sekarang_ms(),
                        info.pt_x,
                        info.pt_y,
                        injected,
                        penanda,
                        crate::desktop::posisi_kursor_diharapkan(),
                    )
                } else if matches!(
                    pesan,
                    0x0201 | 0x0204 | 0x0207 | 0x020B | 0x00A1 | 0x00A4 | 0x00A7
                ) {
                    // WM_L/R/M/XBUTTONDOWN + varian non-client.
                    keadaan.penilai.mouse_tombol(injected, penanda)
                } else {
                    None
                }
            });
            catat_pemicu(pemicu);
        }
        // Observasi saja: kejadian mouse selalu diteruskan.
        // SAFETY: argumen persis dari sistem; hook berikutnya
        // dalam rantai menerima kejadian yang sama.
        #[allow(unsafe_code)]
        unsafe {
            CallNextHookEx(std::ptr::null_mut(), code, w, l)
        }
    }

    /// Loop pesan pengawas kill-switch satu tugas: pasang
    /// kedua hook LL, laporkan siap/gagal, tunggu WM_QUIT
    /// dari Drop pegangan, lepas hook. Tidak bergantung
    /// daemon peristiwa sedang jalan.
    pub fn loop_hook_kill_switch(
        abort_tugas: Arc<AtomicBool>,
        pemicu: Arc<std::sync::Mutex<Option<super::PemicuBatalPilot>>>,
        thread_id: Arc<AtomicU32>,
        siap: std::sync::mpsc::Sender<Result<(), String>>,
    ) {
        // SAFETY: tanpa argumen; id thread ini sendiri untuk
        // PostThreadMessageW(WM_QUIT) saat pegangan di-drop.
        #[allow(unsafe_code)]
        let id = unsafe { GetCurrentThreadId() };
        thread_id.store(id, Ordering::SeqCst);
        KEADAAN_HOOK.with(|sel| {
            *sel.borrow_mut() = Some(KeadaanHook {
                penilai: super::PenilaiKillSwitch::new(),
                abort_tugas,
                pemicu,
            });
        });
        // SAFETY: proc ber-ABI system yang cocok; instance
        // null + thread 0 = hook global LL di thread ini,
        // yang menjalankan loop pesan di bawah.
        #[allow(unsafe_code)]
        let hook_keyboard_handle =
            unsafe { SetWindowsHookExW(WH_KEYBOARD_LL, hook_keyboard, std::ptr::null_mut(), 0) };
        if hook_keyboard_handle.is_null() {
            KEADAAN_HOOK.with(|sel| *sel.borrow_mut() = None);
            let _ = siap.send(Err(
                "SetWindowsHookExW WH_KEYBOARD_LL gagal; kill-switch tidak tersedia".to_string(),
            ));
            return;
        }
        // SAFETY: sama seperti hook keyboard di atas, untuk
        // WH_MOUSE_LL dengan proc mouse-nya.
        #[allow(unsafe_code)]
        let hook_mouse_handle =
            unsafe { SetWindowsHookExW(WH_MOUSE_LL, hook_mouse, std::ptr::null_mut(), 0) };
        if hook_mouse_handle.is_null() {
            // SAFETY: handle hook keyboard dari panggilan
            // sukses di atas, dilepas tepat sekali.
            #[allow(unsafe_code)]
            unsafe {
                UnhookWindowsHookEx(hook_keyboard_handle);
            }
            KEADAAN_HOOK.with(|sel| *sel.borrow_mut() = None);
            let _ = siap.send(Err(
                "SetWindowsHookExW WH_MOUSE_LL gagal; kill-switch tidak tersedia".to_string(),
            ));
            return;
        }
        let mut msg = Msg {
            hwnd: std::ptr::null_mut(),
            message: 0,
            w_param: 0,
            l_param: 0,
            time: 0,
            pt_x: 0,
            pt_y: 0,
            _private: 0,
        };
        // Paksa antrean pesan thread ini dibuat sekarang:
        // tanpa ini PostThreadMessageW(WM_QUIT) dari Drop
        // bisa hilang bila loop belum sempat jalan dan
        // join menggantung.
        // SAFETY: msg hidup di stack, PM_NOREMOVE (0) tidak
        // mengambil pesan apa pun.
        #[allow(unsafe_code)]
        unsafe {
            PeekMessageW(&mut msg, std::ptr::null_mut(), 0, 0, 0);
        }
        let _ = siap.send(Ok(()));
        let mut msg = Msg {
            hwnd: std::ptr::null_mut(),
            message: 0,
            w_param: 0,
            l_param: 0,
            time: 0,
            pt_x: 0,
            pt_y: 0,
            _private: 0,
        };
        loop {
            // SAFETY: msg hidup di stack; hwnd null = semua
            // pesan thread ini, termasuk WM_QUIT dari Drop.
            #[allow(unsafe_code)]
            let hasil = unsafe { GetMessageW(&mut msg, std::ptr::null_mut(), 0, 0) };
            if hasil <= 0 {
                break;
            }
        }
        // SAFETY: kedua handle dari SetWindowsHookExW sukses
        // di thread ini, masing-masing dilepas tepat sekali.
        #[allow(unsafe_code)]
        unsafe {
            UnhookWindowsHookEx(hook_keyboard_handle);
        }
        // SAFETY: handle hook mouse yang sama, dilepas sekali.
        #[allow(unsafe_code)]
        unsafe {
            UnhookWindowsHookEx(hook_mouse_handle);
        }
        KEADAAN_HOOK.with(|sel| *sel.borrow_mut() = None);
    }

    pub fn last_input_tick() -> Option<u32> {
        let mut info = LastInputInfo {
            cb_size: std::mem::size_of::<LastInputInfo>() as u32,
            dw_time: 0,
        };
        // SAFETY: info hidup, cb_size persis ukuran struct-nya.
        #[allow(unsafe_code)]
        let ok = unsafe { GetLastInputInfo(&mut info) };
        (ok != 0).then_some(info.dw_time)
    }

    pub fn judul_fokus() -> Option<String> {
        // SAFETY: tanpa argumen; hasilnya handle atau null.
        #[allow(unsafe_code)]
        let hwnd = unsafe { GetForegroundWindow() };
        judul_dari_hwnd(hwnd)
    }

    fn judul_dari_hwnd(hwnd: Handle) -> Option<String> {
        if hwnd.is_null() {
            return None;
        }
        let mut buf = vec![0u16; 512];
        // SAFETY: buf hidup sebesar 512 unit, batas dinyatakan
        // apa adanya; hwnd handle jendela dari sistem/hook.
        #[allow(unsafe_code)]
        let n = unsafe { GetWindowTextW(hwnd, buf.as_mut_ptr(), buf.len() as i32) };
        if n <= 0 {
            return None;
        }
        let n = (n as usize).min(buf.len());
        Some(String::from_utf16_lossy(&buf[..n]))
    }

    pub fn bangunkan_loop_pesan(thread_pesan: &AtomicU32) {
        let id = thread_pesan.load(Ordering::SeqCst);
        if id != 0 {
            // SAFETY: id thread loop pesan kita sendiri; WM_QUIT
            // mengakhiri GetMessageW di thread itu.
            #[allow(unsafe_code)]
            unsafe {
                PostThreadMessageW(id, WM_QUIT, 0, 0);
            }
        }
    }

    pub fn mulai_kolektor(
        konfig: &KonfigDaemon,
        kirim: &SyncSender<PeristiwaDaemon>,
        berhenti: &Arc<AtomicBool>,
        thread_pesan: &Arc<AtomicU32>,
        thread: &mut Vec<std::thread::JoinHandle<()>>,
    ) -> Result<(), String> {
        for dir in &konfig.direktori {
            let dir = dir.clone();
            let kirim_dir = kirim.clone();
            let flag = Arc::clone(berhenti);
            let pegangan = std::thread::Builder::new()
                .name("semar-daemon-dir".to_string())
                .spawn(move || putaran_direktori(dir, kirim_dir, flag))
                .map_err(|e| format!("thread pantau direktori gagal: {e}"))?;
            thread.push(pegangan);
        }
        if konfig.pantau_clipboard || konfig.pantau_fokus {
            let flag = Arc::clone(berhenti);
            let id_pesan = Arc::clone(thread_pesan);
            let pegangan = std::thread::Builder::new()
                .name("semar-daemon-pesan".to_string())
                .spawn(move || loop_pesan(flag, id_pesan))
                .map_err(|e| format!("thread loop pesan gagal: {e}"))?;
            thread.push(pegangan);
        }
        let kirim_tik = kirim.clone();
        let flag = Arc::clone(berhenti);
        let ambang_idle = konfig.ambang_idle_ms;
        let pantau_clipboard = konfig.pantau_clipboard;
        let pantau_fokus = konfig.pantau_fokus;
        let pegangan = std::thread::Builder::new()
            .name("semar-daemon-tik".to_string())
            .spawn(move || {
                putaran_tik(kirim_tik, flag, ambang_idle, pantau_clipboard, pantau_fokus)
            })
            .map_err(|e| format!("thread tik daemon gagal: {e}"))?;
        thread.push(pegangan);
        Ok(())
    }

    /// Loop pesan: jendela pesan-saja untuk clipboard listener
    /// + hook fokus foreground. Keduanya butuh loop pesan di
    /// thread yang memasangnya.
    fn loop_pesan(berhenti: Arc<AtomicBool>, id_pesan: Arc<AtomicU32>) {
        // SAFETY: tanpa argumen, membaca id thread ini.
        #[allow(unsafe_code)]
        let tid = unsafe { GetCurrentThreadId() };
        id_pesan.store(tid, Ordering::SeqCst);
        // SAFETY: nama null = modul proses ini.
        #[allow(unsafe_code)]
        let instance = unsafe { GetModuleHandleW(std::ptr::null()) };
        let nama_kelas = lebar_nol("SemarDaemonPesan");
        let kelas = WndClassExW {
            cb_size: std::mem::size_of::<WndClassExW>() as u32,
            style: 0,
            wnd_proc: Some(wnd_proc),
            cls_extra: 0,
            wnd_extra: 0,
            instance,
            icon: std::ptr::null_mut(),
            cursor: std::ptr::null_mut(),
            background: std::ptr::null_mut(),
            menu_name: std::ptr::null(),
            class_name: nama_kelas.as_ptr(),
            icon_sm: std::ptr::null_mut(),
        };
        // SAFETY: kelas hidup selama panggilan, nama kelas
        // berterminator NUL, wnd_proc fungsi kita sendiri.
        #[allow(unsafe_code)]
        let terdaftar = unsafe { RegisterClassExW(&kelas) };
        if terdaftar == 0 {
            return;
        }
        let nama_jendela = lebar_nol("SEMAR daemon");
        // SAFETY: kelas baru terdaftar di proses ini, parent
        // HWND_MESSAGE membuat jendela pesan-saja tak terlihat.
        #[allow(unsafe_code)]
        let hwnd = unsafe {
            CreateWindowExW(
                0,
                nama_kelas.as_ptr(),
                nama_jendela.as_ptr(),
                0,
                0,
                0,
                0,
                0,
                HWND_MESSAGE as Handle,
                std::ptr::null_mut(),
                instance,
                std::ptr::null_mut(),
            )
        };
        if hwnd.is_null() {
            // SAFETY: kelas milik proses ini, belum ada jendela.
            #[allow(unsafe_code)]
            unsafe {
                UnregisterClassW(nama_kelas.as_ptr(), instance);
            }
            return;
        }
        // SAFETY: hwnd jendela pesan-saja milik thread ini.
        #[allow(unsafe_code)]
        let listener_ok = unsafe { AddClipboardFormatListener(hwnd) };
        // SAFETY: proc fungsi kita, out-of-context, semua proses.
        #[allow(unsafe_code)]
        let hook = unsafe {
            SetWinEventHook(
                EVENT_SYSTEM_FOREGROUND,
                EVENT_SYSTEM_FOREGROUND,
                std::ptr::null_mut(),
                win_event_proc,
                0,
                0,
                WINEVENT_OUTOFCONTEXT,
            )
        };
        while !berhenti.load(Ordering::SeqCst) {
            let mut msg = Msg {
                hwnd: std::ptr::null_mut(),
                message: 0,
                w_param: 0,
                l_param: 0,
                time: 0,
                pt_x: 0,
                pt_y: 0,
                _private: 0,
            };
            // SAFETY: msg hidup, hwnd null = semua pesan thread ini.
            #[allow(unsafe_code)]
            let hasil = unsafe { GetMessageW(&mut msg, std::ptr::null_mut(), 0, 0) };
            if hasil <= 0 {
                break; // WM_QUIT atau galat: berhenti jujur.
            }
            // SAFETY: msg persis hasil GetMessageW di atas.
            #[allow(unsafe_code)]
            unsafe {
                TranslateMessage(&msg);
            }
            // SAFETY: msg persis hasil GetMessageW di atas.
            #[allow(unsafe_code)]
            unsafe {
                DispatchMessageW(&msg);
            }
        }
        if listener_ok != 0 {
            // SAFETY: hwnd yang sama yang didaftarkan di atas.
            #[allow(unsafe_code)]
            unsafe {
                RemoveClipboardFormatListener(hwnd);
            }
        }
        if !hook.is_null() {
            // SAFETY: hook dari SetWinEventHook thread ini.
            #[allow(unsafe_code)]
            unsafe {
                UnhookWinEvent(hook);
            }
        }
        // SAFETY: hwnd milik thread ini, dihancurkan sekali.
        #[allow(unsafe_code)]
        unsafe {
            DestroyWindow(hwnd);
        }
        // SAFETY: kelas proses ini, jendelanya sudah hancur.
        #[allow(unsafe_code)]
        unsafe {
            UnregisterClassW(nama_kelas.as_ptr(), instance);
        }
        id_pesan.store(0, Ordering::SeqCst);
    }

    /// Tik 400 ms: terjemahkan penghitung clipboard/fokus dan
    /// ambang idle menjadi peristiwa. Isi clipboard tidak
    /// pernah dibaca di jalur native.
    fn putaran_tik(
        kirim: SyncSender<PeristiwaDaemon>,
        berhenti: Arc<AtomicBool>,
        ambang_idle_ms: u64,
        pantau_clipboard: bool,
        pantau_fokus: bool,
    ) {
        // SAFETY: tanpa argumen; nomor urutan clipboard sistem.
        #[allow(unsafe_code)]
        let mut urutan_clipboard_sistem = unsafe { GetClipboardSequenceNumber() };
        let mut urutan_clipboard = URUTAN_CLIPBOARD.load(Ordering::SeqCst);
        let mut urutan_fokus = URUTAN_FOKUS.load(Ordering::SeqCst);
        let mut sedang_idle = false;
        while !berhenti.load(Ordering::SeqCst) {
            std::thread::sleep(Duration::from_millis(400));
            if berhenti.load(Ordering::SeqCst) {
                break;
            }
            let idle = idle_ms();
            let kini = sekarang_ms();
            if pantau_clipboard {
                let baru = URUTAN_CLIPBOARD.load(Ordering::SeqCst);
                // SAFETY: tanpa argumen; nomor urutan clipboard sistem.
                #[allow(unsafe_code)]
                let sistem = unsafe { GetClipboardSequenceNumber() };
                if baru != urutan_clipboard || sistem != urutan_clipboard_sistem {
                    urutan_clipboard = baru;
                    urutan_clipboard_sistem = sistem;
                    let mut p = PeristiwaDaemon::baru(
                        JenisPeristiwa::ClipboardBerubah,
                        "clipboard",
                        "Clipboard berubah (isi tidak disimpan)",
                        kini,
                    );
                    p.idle_ms = idle;
                    kirim_peristiwa(&kirim, p);
                }
            }
            if pantau_fokus {
                let baru = URUTAN_FOKUS.load(Ordering::SeqCst);
                if baru != urutan_fokus {
                    urutan_fokus = baru;
                    let hwnd = HWND_FOKUS.load(Ordering::SeqCst) as Handle;
                    if let Some(judul) = judul_dari_hwnd(hwnd) {
                        let mut p = PeristiwaDaemon::baru(
                            JenisPeristiwa::FokusJendela,
                            "fokus",
                            format!("Fokus jendela: {}", judul_aman(&judul)),
                            kini,
                        );
                        p.urgensi = Urgensi::Rendah;
                        p.idle_ms = idle;
                        kirim_peristiwa(&kirim, p);
                    }
                }
            }
            if let Some(idle) = idle {
                if !sedang_idle && idle >= ambang_idle_ms {
                    sedang_idle = true;
                    let mut p = PeristiwaDaemon::baru(
                        JenisPeristiwa::IdleMulai,
                        "idle",
                        format!("Bos diam {} menit", idle / 60_000),
                        kini,
                    );
                    p.urgensi = Urgensi::Rendah;
                    p.idle_ms = Some(idle);
                    kirim_peristiwa(&kirim, p);
                } else if sedang_idle && idle < ambang_idle_ms {
                    sedang_idle = false;
                    let mut p = PeristiwaDaemon::baru(
                        JenisPeristiwa::IdleBerakhir,
                        "idle",
                        "Bos aktif lagi",
                        kini,
                    );
                    p.urgensi = Urgensi::Rendah;
                    p.idle_ms = Some(idle);
                    kirim_peristiwa(&kirim, p);
                }
            }
        }
    }

    /// Satu direktori: ReadDirectoryChangesW overlapped,
    /// menunggu event dengan timeout supaya berhenti bersih.
    fn putaran_direktori(
        dir: PathBuf,
        kirim: SyncSender<PeristiwaDaemon>,
        berhenti: Arc<AtomicBool>,
    ) {
        let nama = lebar_nol(&dir.to_string_lossy());
        // SAFETY: nama berterminator NUL; akses list-directory
        // saja, share penuh, overlapped untuk tunggu berbatas.
        #[allow(unsafe_code)]
        let handle_dir = unsafe {
            CreateFileW(
                nama.as_ptr(),
                FILE_LIST_DIRECTORY,
                FILE_SHARE_READ | FILE_SHARE_WRITE | FILE_SHARE_DELETE,
                std::ptr::null_mut(),
                OPEN_EXISTING,
                FILE_FLAG_BACKUP_SEMANTICS | FILE_FLAG_OVERLAPPED,
                std::ptr::null_mut(),
            )
        };
        if handle_dir as isize == INVALID_HANDLE || handle_dir.is_null() {
            return;
        }
        // SAFETY: event manual-reset tanpa nama milik thread ini.
        #[allow(unsafe_code)]
        let event = unsafe { CreateEventW(std::ptr::null_mut(), 1, 0, std::ptr::null()) };
        if event.is_null() {
            // SAFETY: handle direktori milik thread ini.
            #[allow(unsafe_code)]
            unsafe {
                CloseHandle(handle_dir);
            }
            return;
        }
        let mut buffer = vec![0u8; 64 * 1024];
        while !berhenti.load(Ordering::SeqCst) {
            let mut overlapped = Overlapped {
                internal: 0,
                internal_high: 0,
                offset: 0,
                offset_high: 0,
                event,
            };
            let mut kembali = 0u32;
            // SAFETY: handle direktori overlapped milik thread
            // ini; buffer/overlapped hidup sampai hasil diambil
            // atau operasi dibatalkan di bawah.
            #[allow(unsafe_code)]
            let mulai = unsafe {
                ReadDirectoryChangesW(
                    handle_dir,
                    buffer.as_mut_ptr() as *mut c_void,
                    buffer.len() as u32,
                    1,
                    FILE_NOTIFY_CHANGE_FILE_NAME
                        | FILE_NOTIFY_CHANGE_DIR_NAME
                        | FILE_NOTIFY_CHANGE_SIZE
                        | FILE_NOTIFY_CHANGE_LAST_WRITE,
                    &mut kembali,
                    &mut overlapped,
                    std::ptr::null_mut(),
                )
            };
            if mulai == 0 {
                // SAFETY: membaca galat thread ini sesudah gagal.
                #[allow(unsafe_code)]
                let galat = unsafe { GetLastError() };
                if galat != ERROR_IO_PENDING {
                    break;
                }
            }
            let mut selesai = false;
            while !berhenti.load(Ordering::SeqCst) {
                // SAFETY: event overlapped milik thread ini.
                #[allow(unsafe_code)]
                let tunggu = unsafe { WaitForSingleObject(event, 500) };
                if tunggu == WAIT_OBJECT_0 {
                    selesai = true;
                    break;
                }
                if tunggu != WAIT_TIMEOUT {
                    break;
                }
            }
            if !selesai {
                // SAFETY: membatalkan operasi overlapped yang
                // masih berjalan pada handle thread ini, lalu
                // menunggu penyelesaiannya sebelum buffer bebas.
                #[allow(unsafe_code)]
                unsafe {
                    CancelIoEx(handle_dir, &mut overlapped);
                }
                let mut terbuang = 0u32;
                // SAFETY: overlapped yang sama; tunggu=1 sampai
                // operasi batal benar-benar selesai.
                #[allow(unsafe_code)]
                unsafe {
                    GetOverlappedResult(handle_dir, &mut overlapped, &mut terbuang, 1);
                }
                break;
            }
            let mut tertransfer = 0u32;
            // SAFETY: event menyala; overlapped operasi yang sama.
            #[allow(unsafe_code)]
            let ok =
                unsafe { GetOverlappedResult(handle_dir, &mut overlapped, &mut tertransfer, 0) };
            if ok == 0 {
                break;
            }
            if tertransfer == 0 {
                // Buffer luapan: perubahan ada tapi rinciannya
                // hilang; laporkan jujur sebagai satu peristiwa.
                let mut p = PeristiwaDaemon::baru(
                    JenisPeristiwa::BerkasBerubah,
                    dir.display().to_string(),
                    format!(
                        "Banyak berkas berubah di {} (rincian luapan buffer)",
                        dir.display()
                    ),
                    sekarang_ms(),
                );
                p.idle_ms = idle_ms();
                kirim_peristiwa(&kirim, p);
                continue;
            }
            for peristiwa in urai_notifikasi(&dir, &buffer[..tertransfer as usize]) {
                kirim_peristiwa(&kirim, peristiwa);
            }
        }
        // SAFETY: kedua handle milik thread ini, ditutup sekali.
        #[allow(unsafe_code)]
        unsafe {
            CloseHandle(event);
        }
        // SAFETY: handle direktori milik thread ini.
        #[allow(unsafe_code)]
        unsafe {
            CloseHandle(handle_dir);
        }
    }

    /// Urai rantai FILE_NOTIFY_INFORMATION berbatas ketat:
    /// offset/panjang nama divalidasi terhadap buffer, maks
    /// 512 entri, nama tak sah dilewati bukan ditebak.
    fn urai_notifikasi(dir: &Path, buffer: &[u8]) -> Vec<PeristiwaDaemon> {
        const AKSI_TAMBAH: u32 = 1;
        const AKSI_HAPUS: u32 = 2;
        const AKSI_UBAH: u32 = 3;
        const AKSI_RENAME_LAMA: u32 = 4;
        const AKSI_RENAME_BARU: u32 = 5;
        let mut out = Vec::new();
        let mut pos = 0usize;
        for _ in 0..512 {
            if pos + 12 > buffer.len() {
                break;
            }
            let baca_u32 = |di: usize| -> u32 {
                u32::from_le_bytes([buffer[di], buffer[di + 1], buffer[di + 2], buffer[di + 3]])
            };
            let berikut = baca_u32(pos) as usize;
            let aksi = baca_u32(pos + 4);
            let panjang_nama = baca_u32(pos + 8) as usize;
            let mulai_nama = pos + 12;
            if panjang_nama % 2 != 0 || mulai_nama + panjang_nama > buffer.len() {
                break;
            }
            let unit: Vec<u16> = buffer[mulai_nama..mulai_nama + panjang_nama]
                .chunks_exact(2)
                .map(|c| u16::from_le_bytes([c[0], c[1]]))
                .collect();
            let relatif = String::from_utf16_lossy(&unit);
            if !relatif.is_empty()
                && !relatif
                    .split(['\\', '/'])
                    .any(|seg| seg == ".." || seg.is_empty())
            {
                let path = dir.join(&relatif);
                let (jenis, kata) = match aksi {
                    AKSI_TAMBAH | AKSI_RENAME_BARU => (JenisPeristiwa::BerkasMuncul, "Berkas baru"),
                    AKSI_HAPUS | AKSI_RENAME_LAMA => {
                        (JenisPeristiwa::BerkasHilang, "Berkas hilang")
                    }
                    AKSI_UBAH => (JenisPeristiwa::BerkasBerubah, "Berkas berubah"),
                    _ => (JenisPeristiwa::BerkasBerubah, "Berkas berubah"),
                };
                let mut p = PeristiwaDaemon::baru(
                    jenis,
                    path.display().to_string(),
                    format!("{kata}: {}", path.display()),
                    sekarang_ms(),
                );
                p.idle_ms = idle_ms();
                out.push(p);
            }
            if berikut == 0 {
                break;
            }
            if berikut < 12 || pos + berikut <= pos || pos + berikut > buffer.len() {
                break;
            }
            pos += berikut;
        }
        out
    }
}
