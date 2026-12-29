//! SEMAR v0.9.8 — Zero-Token DAG Workflow Compiler & Local Semantic Intent Cache.
//!
//! Mengubah alur kerja berulang menjadi grafik berarah asiklik (DAG) deterministik yang
//! diindeks oleh cache kemiripan semantik lokal (unigram + character trigram cosine).
//! Hasilnya: eksekusi ulang perintah serupa berjalan dalam <5 ms, 0 token LLM, 0 beban GPU,
//! dan 100% offline — sangat ideal untuk laptop berbasis iGPU.
//!
//! Pure Rust 2021, nol dependensi crate eksternal, nol `.unwrap()` di kode produksi.

use std::cmp::Ordering;
use std::collections::{BTreeMap, BTreeSet};
use std::ffi::OsString;
use std::fmt;
use std::fs;
use std::path::{Path, PathBuf};
use std::time::Instant;

/// Batas maksimum entri cache semantik agar penggunaan RAM tetap ringan di iGPU/8 GB RAM.
pub const MAX_ENTRI_CACHE: usize = 512;

/// Ambang default skor cosine similarity (0.0..=1.0) untuk menganggap perintah cocok.
pub const AMBANG_KEMIRIPAN_DEFAULT: f64 = 0.68;

/// Estimasi rata-rata token LLM yang dihemat tiap satu kali eksekusi workflow zero-token.
pub const ESTIMASI_TOKEN_PER_EKSEKUSI: u64 = 850;

/// Kesalahan kompilasi atau eksekusi DAG workflow.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ErrorWorkflow {
    NamaKosong,
    IdWorkflowTidakValid(String),
    LangkahKosong,
    IdLangkahDuplikat(String),
    IdLangkahTidakValid(String),
    KetergantunganTidakDitemukan { langkah: String, target: String },
    KetergantunganDiriSendiri(String),
    SiklusTerdeteksi(Vec<String>),
    VariabelTidakAman { nama: String, alasan: String },
    WorkflowTidakDitemukan(String),
    IoGagal(String),
    ChecksumTidakCocok { diharapkan: u64, ditemukan: u64 },
    FormatFileRusak(String),
}

impl fmt::Display for ErrorWorkflow {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::NamaKosong => write!(f, "ID atau nama workflow tidak boleh kosong"),
            Self::IdWorkflowTidakValid(id) => {
                write!(f, "ID workflow tidak valid (hanya alfanumerik, '_', '-'): {id}")
            }
            Self::LangkahKosong => write!(f, "Workflow harus memiliki minimal satu langkah"),
            Self::IdLangkahDuplikat(id) => write!(f, "ID langkah duplikat: {id}"),
            Self::IdLangkahTidakValid(id) => {
                write!(f, "ID langkah tidak valid (hanya alfanumerik, '_', '-'): {id}")
            }
            Self::KetergantunganTidakDitemukan { langkah, target } => {
                write!(f, "Langkah '{langkah}' bergantung pada '{target}' yang tidak ada")
            }
            Self::KetergantunganDiriSendiri(id) => {
                write!(f, "Langkah '{id}' tidak boleh bergantung pada dirinya sendiri")
            }
            Self::SiklusTerdeteksi(sisa) => {
                write!(f, "Siklus terdeteksi pada DAG workflow, simpul tersisa: {}", sisa.join(", "))
            }
            Self::VariabelTidakAman { nama, alasan } => {
                write!(f, "Nilai variabel '{nama}' ditolak mode ketat: {alasan}")
            }
            Self::WorkflowTidakDitemukan(id) => write!(f, "Workflow '{id}' tidak ditemukan"),
            Self::IoGagal(e) => write!(f, "Kesalahan I/O workflow: {e}"),
            Self::ChecksumTidakCocok { diharapkan, ditemukan } => write!(
                f,
                "Checksum file workflow tidak cocok (diharapkan {diharapkan:016x}, ditemukan {ditemukan:016x})"
            ),
            Self::FormatFileRusak(msg) => write!(f, "Format file workflow rusak: {msg}"),
        }
    }
}

impl std::error::Error for ErrorWorkflow {}

/// Jenis aksi deterministik yang didukung oleh DAG workflow SEMAR v0.9.8.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum AksiWorkflow {
    /// Menjalankan program lokal tanpa melalui shell (mencegah shell injection).
    JalankanProgram {
        program: String,
        argumen: Vec<String>,
        direktori_kerja: Option<String>,
    },
    /// Menjalankan perintah di Shadow Desktop terisolasi (terintegrasi dengan `shadow_desktop`).
    JalankanDiShadowDesktop {
        nama_sesi: String,
        perintah: String,
        timeout_detik: u64,
    },
    /// Menyalin berkas lokal.
    SalinFile { sumber: String, tujuan: String },
    /// Memindahkan/mengganti nama berkas lokal.
    PindahFile { sumber: String, tujuan: String },
    /// Membuat direktori (termasuk parent).
    BuatDirektori { path: String },
    /// Mengirim notifikasi ke HP Android melalui Termux Bridge.
    KirimNotifTermux { judul: String, isi: String },
    /// Memancarkan event ke HUD melalui SSE Hub.
    EmitSseEvent { tipe: String, payload: String },
    /// Langkah penanda / catatan tanpa efek samping sistem.
    NoOp { catatan: String },
}

/// Satu simpul (node) dalam DAG workflow.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LangkahDag {
    pub id: String,
    pub deskripsi: String,
    pub aksi: AksiWorkflow,
    pub tergantung_pada: Vec<String>,
    /// Jika `true`, eksekutor wajib berhenti fail-closed (pre-flight) kecuali izin destruktif diberikan.
    pub butuh_konfirmasi: bool,
    pub timeout_detik: u64,
}

/// Definisi workflow terkompilasi dengan urutan topologis yang sudah diverifikasi asiklik.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct WorkflowTerkompilasi {
    pub id: String,
    pub nama: String,
    pub pemicu_frasa: Vec<String>,
    pub langkah: BTreeMap<String, LangkahDag>,
    /// Urutan eksekusi deterministik hasil Kahn's topological sort.
    pub urutan_eksekusi: Vec<String>,
    pub jumlah_eksekusi: u64,
    pub total_token_dihemat: u64,
}

/// Ringkasan metadata workflow yang tersimpan di file indeks ber-checksum.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RingkasanIndeksWorkflow {
    pub id: String,
    pub nama: String,
    pub jumlah_eksekusi: u64,
    pub total_token_dihemat: u64,
    pub pemicu_frasa: Vec<String>,
}

/// Status hasil eksekusi satu DAG workflow.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum StatusEksekusiDag {
    Berhasil,
    MenungguKonfirmasi {
        langkah_id: String,
        deskripsi: String,
    },
    GagalDiLangkah {
        langkah_id: String,
        pesan: String,
    },
}

/// Laporan lengkap eksekusi workflow.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LaporanEksekusiDag {
    pub workflow_id: String,
    pub status: StatusEksekusiDag,
    pub langkah_selesai: Vec<String>,
    pub output_per_langkah: BTreeMap<String, String>,
    pub durasi_ms: u64,
    pub token_dihemat: u64,
}

/// Hasil pencocokan intent semantik lokal.
#[derive(Debug, Clone, PartialEq)]
pub struct HasilCocokIntent {
    pub workflow_id: String,
    pub skor_kemiripan: f64,
    pub frasa_terdekat: String,
}

/// Entri vektor fitur lokal untuk satu frasa pemicu.
#[derive(Debug, Clone)]
struct EntriVektorIntent {
    workflow_id: String,
    frasa_asli: String,
    vektor_normal: BTreeMap<String, f64>,
    hit_count: u64,
}

/// Memvalidasi ID workflow atau langkah (non-kosong, max 64 byte, hanya ASCII alfanumerik, `_`, `-`).
fn validasi_id_aman(id: &str) -> bool {
    !id.is_empty()
        && id.len() <= 64
        && id
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || b == b'_' || b == b'-')
}

/// Memeriksa apakah nilai variabel aman untuk interpolasi mode ketat (Unix + Windows cmd/PowerShell).
fn cek_keamanan_nilai_variabel(nama: &str, nilai: &str) -> Result<(), ErrorWorkflow> {
    const KARAKTER_BERBAHAYA: &[char] = &[
        ';', '&', '|', '`', '$', '\n', '\r', '\0', '>', '<', '^', '%', '!', '"', '\'',
    ];
    for ch in nilai.chars() {
        if ch.is_control() || KARAKTER_BERBAHAYA.contains(&ch) {
            return Err(ErrorWorkflow::VariabelTidakAman {
                nama: nama.to_string(),
                alasan: format!("mengandung karakter kontrol/shell terlarang '{ch:?}'"),
            });
        }
    }
    if nilai == ".."
        || nilai.contains("../")
        || nilai.contains("..\\")
        || nilai.ends_with("/..")
        || nilai.ends_with("\\..")
    {
        return Err(ErrorWorkflow::VariabelTidakAman {
            nama: nama.to_string(),
            alasan: "mengandung pola path traversal ('..')".to_string(),
        });
    }
    Ok(())
}

/// Melakukan interpolasi `{{nama_var}}` pada teks sumber.
pub fn interpolasi_variabel(
    templat: &str,
    variabel: &BTreeMap<String, String>,
    mode_ketat: bool,
) -> Result<String, ErrorWorkflow> {
    let mut hasil = String::with_capacity(templat.len());
    let mut sisa = templat;

    while let Some(mulai) = sisa.find("{{") {
        hasil.push_str(&sisa[..mulai]);
        let setelah_buka = &sisa[mulai + 2..];
        if let Some(tutup) = setelah_buka.find("}}") {
            let kunci = setelah_buka[..tutup].trim();
            if let Some(nilai) = variabel.get(kunci) {
                if mode_ketat {
                    cek_keamanan_nilai_variabel(kunci, nilai)?;
                }
                hasil.push_str(nilai);
            } else {
                // Pertahankan placeholder jika variabel belum tersedia
                hasil.push_str("{{");
                hasil.push_str(&setelah_buka[..tutup]);
                hasil.push_str("}}");
            }
            sisa = &setelah_buka[tutup + 2..];
        } else {
            hasil.push_str(&sisa[mulai..]);
            return Ok(hasil);
        }
    }
    hasil.push_str(sisa);
    Ok(hasil)
}

/// Membangun vektor fitur L2-ternormalisasi dari kombinasi word unigram (bobot 2.0)
/// dan character trigram (bobot 1.0) untuk toleransi variasi imbuhan/typo Bahasa Indonesia & Inggris.
pub fn ekstraksi_vektor_fitur(teks: &str) -> BTreeMap<String, f64> {
    let mut bersih = String::with_capacity(teks.len());
    let mut spasi_terakhir = true;

    for ch in teks.chars() {
        if ch.is_alphanumeric() {
            for lower in ch.to_lowercase() {
                bersih.push(lower);
            }
            spasi_terakhir = false;
        } else if !spasi_terakhir {
            bersih.push(' ');
            spasi_terakhir = true;
        }
    }

    let trimmed = bersih.trim();
    if trimmed.is_empty() {
        return BTreeMap::new();
    }

    let mut fitur: BTreeMap<String, f64> = BTreeMap::new();

    for kata in trimmed.split_whitespace() {
        // Kata pengisi perintah tidak membedakan intent.
        if matches!(
            kata,
            "tolong" | "mohon" | "sekarang" | "dong" | "ya" | "please" | "semar"
        ) {
            continue;
        }
        *fitur.entry(format!("w:{kata}")).or_insert(0.0) += 2.0;
        // Bentuk dasar ringan Bahasa Indonesia supaya variasi imbuhan
        // (mis. "merapikan" vs "rapikan") tetap cocok.
        let dasar = bentuk_dasar_ringan(kata);
        if dasar != kata {
            *fitur.entry(format!("w:{dasar}")).or_insert(0.0) += 2.0;
        }

        let chars: Vec<char> = kata.chars().collect();
        if chars.len() >= 3 {
            for jendela in chars.windows(3) {
                let mut tri = String::with_capacity(5);
                tri.push_str("t:");
                for &c in jendela {
                    tri.push(c);
                }
                *fitur.entry(tri).or_insert(0.0) += 1.0;
            }
        }
    }

    let norma_kuadrat: f64 = fitur.values().map(|v| v * v).sum();
    if !norma_kuadrat.is_finite() || norma_kuadrat <= f64::EPSILON {
        return BTreeMap::new();
    }
    let norma = norma_kuadrat.sqrt();
    for nilai in fitur.values_mut() {
        *nilai /= norma;
    }
    fitur
}

/// Bentuk dasar ringan: kupas awalan/akhiran umum Bahasa Indonesia
/// bila sisanya masih cukup panjang. Bukan stemmer penuh; hanya
/// untuk toleransi pencocokan intent lokal.
fn bentuk_dasar_ringan(kata: &str) -> &str {
    let mut dasar = kata;
    for awalan in [
        "meng", "meny", "men", "mem", "me", "ber", "ter", "di", "ke", "se", "pe",
    ] {
        if let Some(sisa) = dasar.strip_prefix(awalan) {
            if sisa.chars().count() >= 4 {
                dasar = sisa;
            }
            break;
        }
    }
    for akhiran in ["kan", "an", "i"] {
        if let Some(sisa) = dasar.strip_suffix(akhiran) {
            if sisa.chars().count() >= 3 {
                dasar = sisa;
            }
            break;
        }
    }
    dasar
}

/// Menghitung cosine similarity antara dua vektor L2-ternormalisasi (hasil dijamin `0.0..=1.0`).
pub fn hitung_cosine_ternormalisasi(a: &BTreeMap<String, f64>, b: &BTreeMap<String, f64>) -> f64 {
    if a.is_empty() || b.is_empty() {
        return 0.0;
    }
    let (kecil, besar) = if a.len() <= b.len() { (a, b) } else { (b, a) };
    let mut dot = 0.0_f64;
    for (k, &va) in kecil {
        if let Some(&vb) = besar.get(k) {
            dot += va * vb;
        }
    }
    if !dot.is_finite() {
        return 0.0;
    }
    dot.clamp(0.0, 1.0)
}

/// Hash FNV-1a 64-bit deterministik untuk integritas file persistensi.
fn fnv1a_64(data: &[u8]) -> u64 {
    const OFFSET_BASIS: u64 = 0xcbf2_9ce4_8422_2325;
    const PRIME: u64 = 0x0100_0000_01b3;
    let mut hash = OFFSET_BASIS;
    for &b in data {
        hash ^= u64::from(b);
        hash = hash.wrapping_mul(PRIME);
    }
    hash
}

/// Membangun path sementara unik per proses (`<file>.<pid>.tmp`) tanpa menimpa ekstensi asli.
fn buat_path_sementara_unik(target: &Path) -> PathBuf {
    let mut os = OsString::from(target.as_os_str());
    os.push(format!(".{}.tmp", std::process::id()));
    PathBuf::from(os)
}

/// Mengompilasi daftar langkah menjadi `WorkflowTerkompilasi` dengan Kahn's Topological Sort.
pub fn kompilasi_dag(
    id: impl Into<String>,
    nama: impl Into<String>,
    pemicu_frasa: Vec<String>,
    daftar_langkah: Vec<LangkahDag>,
) -> Result<WorkflowTerkompilasi, ErrorWorkflow> {
    let id = id.into();
    let nama = nama.into();
    if id.trim().is_empty() || nama.trim().is_empty() {
        return Err(ErrorWorkflow::NamaKosong);
    }
    if !validasi_id_aman(&id) {
        return Err(ErrorWorkflow::IdWorkflowTidakValid(id));
    }
    if daftar_langkah.is_empty() {
        return Err(ErrorWorkflow::LangkahKosong);
    }

    let mut peta_langkah: BTreeMap<String, LangkahDag> = BTreeMap::new();
    for langkah in daftar_langkah {
        if !validasi_id_aman(&langkah.id) {
            return Err(ErrorWorkflow::IdLangkahTidakValid(langkah.id));
        }
        if peta_langkah.contains_key(&langkah.id) {
            return Err(ErrorWorkflow::IdLangkahDuplikat(langkah.id));
        }
        peta_langkah.insert(langkah.id.clone(), langkah);
    }

    // Bangun adjacency list & in-degree secara deterministik
    let mut in_degree: BTreeMap<String, usize> = BTreeMap::new();
    let mut pengikut: BTreeMap<String, Vec<String>> = BTreeMap::new();

    for id_simpul in peta_langkah.keys() {
        in_degree.insert(id_simpul.clone(), 0);
        pengikut.insert(id_simpul.clone(), Vec::new());
    }

    for (id_simpul, langkah) in &peta_langkah {
        let mut unik_dep: BTreeSet<&str> = BTreeSet::new();
        for dep in &langkah.tergantung_pada {
            if dep == id_simpul {
                return Err(ErrorWorkflow::KetergantunganDiriSendiri(id_simpul.clone()));
            }
            if !peta_langkah.contains_key(dep) {
                return Err(ErrorWorkflow::KetergantunganTidakDitemukan {
                    langkah: id_simpul.clone(),
                    target: dep.clone(),
                });
            }
            if unik_dep.insert(dep.as_str()) {
                if let Some(deg) = in_degree.get_mut(id_simpul) {
                    *deg += 1;
                }
                if let Some(list) = pengikut.get_mut(dep) {
                    list.push(id_simpul.clone());
                }
            }
        }
    }

    // Kahn's algorithm dengan BTreeSet agar urutan selalu deterministik (urut abjad)
    let mut siap: BTreeSet<String> = in_degree
        .iter()
        .filter_map(|(k, &deg)| if deg == 0 { Some(k.clone()) } else { None })
        .collect();

    let mut urutan_eksekusi = Vec::with_capacity(peta_langkah.len());
    while let Some(sekarang) = siap.iter().next().cloned() {
        siap.remove(&sekarang);
        urutan_eksekusi.push(sekarang.clone());

        if let Some(anak_list) = pengikut.get(&sekarang) {
            for anak in anak_list {
                if let Some(deg) = in_degree.get_mut(anak) {
                    *deg = deg.saturating_sub(1);
                    if *deg == 0 {
                        siap.insert(anak.clone());
                    }
                }
            }
        }
    }

    if urutan_eksekusi.len() != peta_langkah.len() {
        let selesai: BTreeSet<&str> = urutan_eksekusi.iter().map(String::as_str).collect();
        let sisa: Vec<String> = peta_langkah
            .keys()
            .filter(|k| !selesai.contains(k.as_str()))
            .cloned()
            .collect();
        return Err(ErrorWorkflow::SiklusTerdeteksi(sisa));
    }

    Ok(WorkflowTerkompilasi {
        id,
        nama,
        pemicu_frasa,
        langkah: peta_langkah,
        urutan_eksekusi,
        jumlah_eksekusi: 0,
        total_token_dihemat: 0,
    })
}

/// Registry & Cache Semantik terpadu untuk workflow zero-token SEMAR v0.9.8.
#[derive(Debug, Clone)]
pub struct KompilatorWorkflow {
    workflows: BTreeMap<String, WorkflowTerkompilasi>,
    indeks_intent: Vec<EntriVektorIntent>,
    ambang_kemiripan: f64,
}

impl Default for KompilatorWorkflow {
    fn default() -> Self {
        Self::baru(AMBANG_KEMIRIPAN_DEFAULT)
    }
}

impl KompilatorWorkflow {
    /// Membuat instance baru dengan ambang kemiripan cosine yang aman (`0.1..=1.0`).
    pub fn baru(ambang_kemiripan: f64) -> Self {
        let ambang = if ambang_kemiripan.is_finite() {
            ambang_kemiripan.clamp(0.1, 1.0)
        } else {
            AMBANG_KEMIRIPAN_DEFAULT
        };
        Self {
            workflows: BTreeMap::new(),
            indeks_intent: Vec::new(),
            ambang_kemiripan: ambang,
        }
    }

    /// Mendaftarkan workflow yang sudah terkompilasi dan mengindeks seluruh frasa pemicunya.
    pub fn daftarkan(&mut self, wf: WorkflowTerkompilasi) {
        self.indeks_intent.retain(|e| e.workflow_id != wf.id);

        for frasa in &wf.pemicu_frasa {
            let vektor = ekstraksi_vektor_fitur(frasa);
            if vektor.is_empty() {
                continue;
            }
            if self.indeks_intent.len() >= MAX_ENTRI_CACHE {
                if let Some((idx_min, _)) = self
                    .indeks_intent
                    .iter()
                    .enumerate()
                    .min_by_key(|(_, e)| (e.hit_count, e.workflow_id.as_str()))
                {
                    self.indeks_intent.swap_remove(idx_min);
                }
            }
            self.indeks_intent.push(EntriVektorIntent {
                workflow_id: wf.id.clone(),
                frasa_asli: frasa.clone(),
                vektor_normal: vektor,
                hit_count: 0,
            });
        }

        self.workflows.insert(wf.id.clone(), wf);
    }

    /// Menghapus workflow beserta seluruh entri indeks intent-nya secara atomik.
    pub fn hapus_workflow(&mut self, workflow_id: &str) -> bool {
        self.indeks_intent.retain(|e| e.workflow_id != workflow_id);
        self.workflows.remove(workflow_id).is_some()
    }

    /// Mencari workflow yang paling cocok secara semantik lokal dalam <5 ms (0 token LLM).
    /// Tie-breaking dijamin deterministik: skor tertinggi -> hit_count tertinggi -> workflow_id abjad.
    pub fn cari_intent_lokal(&mut self, perintah_pengguna: &str) -> Option<HasilCocokIntent> {
        let vektor_kueri = ekstraksi_vektor_fitur(perintah_pengguna);
        if vektor_kueri.is_empty() {
            return None;
        }

        let mut indeks_terbaik: Option<(usize, f64)> = None;
        for (idx, entri) in self.indeks_intent.iter().enumerate() {
            if !self.workflows.contains_key(&entri.workflow_id) {
                continue;
            }
            let skor = hitung_cosine_ternormalisasi(&vektor_kueri, &entri.vektor_normal);
            if skor < self.ambang_kemiripan {
                continue;
            }
            let lebih_baik = match indeks_terbaik {
                None => true,
                Some((idx_lama, skor_lama)) => {
                    let lama = &self.indeks_intent[idx_lama];
                    match skor.total_cmp(&skor_lama) {
                        Ordering::Greater => true,
                        Ordering::Less => false,
                        Ordering::Equal => {
                            (
                                entri.hit_count,
                                std::cmp::Reverse(entri.workflow_id.as_str()),
                            ) > (lama.hit_count, std::cmp::Reverse(lama.workflow_id.as_str()))
                        }
                    }
                }
            };
            if lebih_baik {
                indeks_terbaik = Some((idx, skor));
            }
        }

        let (idx, skor) = indeks_terbaik?;
        let entri = self.indeks_intent.get_mut(idx)?;
        entri.hit_count = entri.hit_count.saturating_add(1);

        Some(HasilCocokIntent {
            workflow_id: entri.workflow_id.clone(),
            skor_kemiripan: skor,
            frasa_terdekat: entri.frasa_asli.clone(),
        })
    }

    /// Mengambil referensi workflow berdasarkan ID.
    pub fn ambil(&self, workflow_id: &str) -> Option<&WorkflowTerkompilasi> {
        self.workflows.get(workflow_id)
    }

    /// Total estimasi token yang telah dihemat di seluruh workflow terdaftar.
    pub fn total_token_dihemat(&self) -> u64 {
        self.workflows
            .values()
            .fold(0u64, |acc, wf| acc.saturating_add(wf.total_token_dihemat))
    }

    /// Mengeksekusi DAG workflow secara deterministik sesuai urutan topologis.
    ///
    /// - **Pre-flight Fail-Closed**: Sebelum mengeksekusi langkah pertama, seluruh DAG diperiksa.
    ///   Jika `izin_destruktif == false` dan ada langkah `butuh_konfirmasi == true`, eksekusi
    ///   berhenti segera dengan **nol efek samping parsial** (`langkah_selesai` kosong) sehingga
    ///   tidak terjadi eksekusi ganda saat pengguna menyetujui dan menjalankan ulang.
    /// - `konteks_awal`: variabel input untuk interpolasi `{{var}}`.
    /// - `eksekutor`: fungsi eksekusi tiap langkah yang mengembalikan `Ok(output_string)`.
    pub fn eksekusi_dag<F>(
        &mut self,
        workflow_id: &str,
        konteks_awal: BTreeMap<String, String>,
        izin_destruktif: bool,
        mut eksekutor: F,
    ) -> Result<LaporanEksekusiDag, ErrorWorkflow>
    where
        F: FnMut(&LangkahDag, &BTreeMap<String, String>) -> Result<String, String>,
    {
        let mulai = Instant::now();
        let wf = self
            .workflows
            .get_mut(workflow_id)
            .ok_or_else(|| ErrorWorkflow::WorkflowTidakDitemukan(workflow_id.to_string()))?;

        // Pre-flight check fail-closed: cegah efek samping parsial sebelum izin destruktif diberikan
        if !izin_destruktif {
            for id_langkah in &wf.urutan_eksekusi {
                if let Some(langkah) = wf.langkah.get(id_langkah) {
                    if langkah.butuh_konfirmasi {
                        return Ok(LaporanEksekusiDag {
                            workflow_id: wf.id.clone(),
                            status: StatusEksekusiDag::MenungguKonfirmasi {
                                langkah_id: langkah.id.clone(),
                                deskripsi: langkah.deskripsi.clone(),
                            },
                            langkah_selesai: Vec::new(),
                            output_per_langkah: BTreeMap::new(),
                            durasi_ms: u64::try_from(mulai.elapsed().as_millis())
                                .unwrap_or(u64::MAX),
                            token_dihemat: 0,
                        });
                    }
                }
            }
        }

        let mut konteks = konteks_awal;
        let mut langkah_selesai = Vec::with_capacity(wf.urutan_eksekusi.len());
        let mut output_per_langkah = BTreeMap::new();

        for id_langkah in &wf.urutan_eksekusi {
            let Some(langkah) = wf.langkah.get(id_langkah) else {
                continue;
            };

            match eksekutor(langkah, &konteks) {
                Ok(out) => {
                    konteks.insert(format!("output_{}", langkah.id), out.clone());
                    output_per_langkah.insert(langkah.id.clone(), out);
                    langkah_selesai.push(langkah.id.clone());
                }
                Err(pesan) => {
                    return Ok(LaporanEksekusiDag {
                        workflow_id: wf.id.clone(),
                        status: StatusEksekusiDag::GagalDiLangkah {
                            langkah_id: langkah.id.clone(),
                            pesan,
                        },
                        langkah_selesai,
                        output_per_langkah,
                        durasi_ms: u64::try_from(mulai.elapsed().as_millis()).unwrap_or(u64::MAX),
                        token_dihemat: 0,
                    });
                }
            }
        }

        wf.jumlah_eksekusi = wf.jumlah_eksekusi.saturating_add(1);
        wf.total_token_dihemat = wf
            .total_token_dihemat
            .saturating_add(ESTIMASI_TOKEN_PER_EKSEKUSI);

        Ok(LaporanEksekusiDag {
            workflow_id: wf.id.clone(),
            status: StatusEksekusiDag::Berhasil,
            langkah_selesai,
            output_per_langkah,
            durasi_ms: u64::try_from(mulai.elapsed().as_millis()).unwrap_or(u64::MAX),
            token_dihemat: ESTIMASI_TOKEN_PER_EKSEKUSI,
        })
    }

    /// Menyimpan ringkasan indeks intent & metrik penghematan token secara atomik dengan FNV-1a checksum.
    pub fn simpan_indeks_ke_file(&self, path: &Path) -> Result<(), ErrorWorkflow> {
        let mut body = String::new();
        for wf in self.workflows.values() {
            let frasa_gabung = wf
                .pemicu_frasa
                .iter()
                .map(|s| s.replace(['\n', '\r', '|', ';'], " "))
                .collect::<Vec<_>>()
                .join(";");
            let nama_aman = wf.nama.replace(['\n', '\r', '|'], " ");
            body.push_str(&format!(
                "WF|{}|{}|{}|{}|{}\n",
                wf.id, nama_aman, wf.jumlah_eksekusi, wf.total_token_dihemat, frasa_gabung
            ));
        }

        let checksum = fnv1a_64(body.as_bytes());
        let isi_final = format!("SEMAR_WF_IDX_V1|{:016x}\n{}", checksum, body);

        let tmp_path = buat_path_sementara_unik(path);
        fs::write(&tmp_path, isi_final.as_bytes())
            .map_err(|e| ErrorWorkflow::IoGagal(e.to_string()))?;
        if let Err(e) = fs::rename(&tmp_path, path) {
            let _ = fs::remove_file(&tmp_path);
            return Err(ErrorWorkflow::IoGagal(e.to_string()));
        }
        Ok(())
    }

    /// Memuat dan memverifikasi integritas file indeks workflow (CRLF-safe + FNV-1a checksum).
    pub fn muat_indeks_dari_file(
        path: &Path,
    ) -> Result<Vec<RingkasanIndeksWorkflow>, ErrorWorkflow> {
        let mentah = fs::read_to_string(path).map_err(|e| ErrorWorkflow::IoGagal(e.to_string()))?;
        let normal = mentah.replace("\r\n", "\n");
        let Some((header, body)) = normal.split_once('\n') else {
            return Err(ErrorWorkflow::FormatFileRusak(
                "Header tidak ditemukan".to_string(),
            ));
        };
        let Some(hex_cs) = header.strip_prefix("SEMAR_WF_IDX_V1|") else {
            return Err(ErrorWorkflow::FormatFileRusak(
                "Magic header tidak dikenal".to_string(),
            ));
        };
        let diharapkan = u64::from_str_radix(hex_cs.trim(), 16).map_err(|_| {
            ErrorWorkflow::FormatFileRusak("Format hex checksum tidak valid".to_string())
        })?;
        let ditemukan = fnv1a_64(body.as_bytes());
        if diharapkan != ditemukan {
            return Err(ErrorWorkflow::ChecksumTidakCocok {
                diharapkan,
                ditemukan,
            });
        }

        let mut daftar = Vec::new();
        for baris in body.lines() {
            if baris.trim().is_empty() {
                continue;
            }
            let bagian: Vec<&str> = baris.splitn(6, '|').collect();
            if bagian.len() != 6 || bagian[0] != "WF" {
                return Err(ErrorWorkflow::FormatFileRusak(format!(
                    "Baris tidak valid: {baris}"
                )));
            }
            let id = bagian[1].to_string();
            if !validasi_id_aman(&id) {
                return Err(ErrorWorkflow::IdWorkflowTidakValid(id));
            }
            let nama = bagian[2].to_string();
            let jumlah_eksekusi = bagian[3].parse::<u64>().map_err(|_| {
                ErrorWorkflow::FormatFileRusak("jumlah_eksekusi bukan angka valid".to_string())
            })?;
            let total_token_dihemat = bagian[4].parse::<u64>().map_err(|_| {
                ErrorWorkflow::FormatFileRusak("total_token_dihemat bukan angka valid".to_string())
            })?;
            let pemicu_frasa = if bagian[5].is_empty() {
                Vec::new()
            } else {
                bagian[5]
                    .split(';')
                    .filter(|s| !s.trim().is_empty())
                    .map(String::from)
                    .collect()
            };
            daftar.push(RingkasanIndeksWorkflow {
                id,
                nama,
                jumlah_eksekusi,
                total_token_dihemat,
                pemicu_frasa,
            });
        }

        Ok(daftar)
    }

    /// Memverifikasi integritas file indeks dan mengembalikan jumlah workflow valid.
    pub fn verifikasi_file_indeks(path: &Path) -> Result<usize, ErrorWorkflow> {
        Self::muat_indeks_dari_file(path).map(|v| v.len())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn buat_langkah_noop(id: &str, deps: &[&str], butuh_konfirmasi: bool) -> LangkahDag {
        LangkahDag {
            id: id.to_string(),
            deskripsi: format!("Langkah {id}"),
            aksi: AksiWorkflow::NoOp {
                catatan: format!("Jalankan {id}"),
            },
            tergantung_pada: deps.iter().map(|s| (*s).to_string()).collect(),
            butuh_konfirmasi,
            timeout_detik: 10,
        }
    }

    #[test]
    fn uji_kompilasi_dag_urutan_topologis_dan_validasi_id_workflow() {
        // ID workflow mengandung karakter terlarang '|' wajib ditolak
        let err_id = kompilasi_dag(
            "wf|injeksi",
            "Tidak Valid",
            vec![],
            vec![buat_langkah_noop("a", &[], false)],
        )
        .expect_err("ID workflow tidak aman wajib ditolak");
        assert!(matches!(err_id, ErrorWorkflow::IdWorkflowTidakValid(_)));

        let langkah = vec![
            buat_langkah_noop("kirim_notif", &["salin_hasil"], false),
            buat_langkah_noop("buat_folder", &[], false),
            buat_langkah_noop("salin_hasil", &["buat_folder"], false),
        ];

        let wf = kompilasi_dag(
            "rapikan_downloads",
            "Rapikan Folder Downloads",
            vec!["rapikan folder downloads".to_string()],
            langkah,
        )
        .expect("kompilasi DAG harus sukses");

        assert_eq!(
            wf.urutan_eksekusi,
            vec!["buat_folder", "salin_hasil", "kirim_notif"]
        );
    }

    #[test]
    fn uji_deteksi_siklus_dag() {
        let langkah = vec![
            buat_langkah_noop("a", &["b"], false),
            buat_langkah_noop("b", &["a"], false),
        ];
        let err =
            kompilasi_dag("siklus", "Siklus", vec![], langkah).expect_err("siklus wajib ditolak");
        assert!(matches!(err, ErrorWorkflow::SiklusTerdeteksi(_)));
    }

    #[test]
    fn uji_pencocokan_intent_dan_hapus_workflow() {
        let wf = kompilasi_dag(
            "rapikan_downloads",
            "Rapikan Downloads",
            vec![
                "rapikan folder downloads sekarang".to_string(),
                "bereskan direktori unduhan".to_string(),
            ],
            vec![buat_langkah_noop("s1", &[], false)],
        )
        .expect("kompilasi gagal");

        let mut komp = KompilatorWorkflow::baru(0.55);
        komp.daftarkan(wf);

        let cocok = komp
            .cari_intent_lokal("tolong merapikan folder download")
            .expect("harus cocok dengan variasi imbuhan");
        assert_eq!(cocok.workflow_id, "rapikan_downloads");
        assert!(cocok.skor_kemiripan >= 0.55);

        assert!(komp.hapus_workflow("rapikan_downloads"));
        assert!(
            komp.cari_intent_lokal("rapikan folder downloads sekarang")
                .is_none(),
            "workflow yang dihapus tidak boleh muncul lagi di cache"
        );
    }

    #[test]
    fn uji_interpolasi_blokir_injeksi_unix_dan_windows() {
        let mut vars = BTreeMap::new();
        vars.insert("file".to_string(), "laporan_2026.pdf".to_string());
        let aman = interpolasi_variabel("Proses {{file}} selesai", &vars, true)
            .expect("interpolasi aman harus lolos");
        assert_eq!(aman, "Proses laporan_2026.pdf selesai");

        for berbahaya in [
            "a.pdf; rm -rf /",
            "%USERPROFILE%\\secret",
            "a.pdf > out.txt",
            "..",
            "folder\\..",
        ] {
            vars.insert("file".to_string(), berbahaya.to_string());
            let err = interpolasi_variabel("Proses {{file}}", &vars, true)
                .expect_err("input berbahaya wajib ditolak");
            assert!(matches!(err, ErrorWorkflow::VariabelTidakAman { .. }));
        }
    }

    #[test]
    fn uji_preflight_fail_closed_nol_efek_samping_parsial() {
        let wf = kompilasi_dag(
            "deploy_aman",
            "Deploy Aman",
            vec!["deploy rilis".to_string()],
            vec![
                buat_langkah_noop("build", &[], false),
                buat_langkah_noop("hapus_lama", &["build"], true),
            ],
        )
        .expect("kompilasi gagal");

        let mut komp = KompilatorWorkflow::default();
        komp.daftarkan(wf);

        // Tanpa izin destruktif -> berhenti PRE-FLIGHT sebelum build dijalankan (0 efek samping)
        let mut dipanggil = 0usize;
        let lap1 = komp
            .eksekusi_dag("deploy_aman", BTreeMap::new(), false, |l, _| {
                dipanggil += 1;
                Ok(format!("ok_{}", l.id))
            })
            .expect("eksekusi harus mengembalikan laporan");
        assert_eq!(dipanggil, 0);
        assert!(lap1.langkah_selesai.is_empty());
        assert_eq!(
            lap1.status,
            StatusEksekusiDag::MenungguKonfirmasi {
                langkah_id: "hapus_lama".to_string(),
                deskripsi: "Langkah hapus_lama".to_string(),
            }
        );

        // Dengan izin destruktif -> penuh dan hemat token
        let lap2 = komp
            .eksekusi_dag("deploy_aman", BTreeMap::new(), true, |l, ctx| {
                if l.id == "hapus_lama" {
                    assert_eq!(
                        ctx.get("output_build").map(String::as_str),
                        Some("ok_build")
                    );
                }
                Ok(format!("ok_{}", l.id))
            })
            .expect("eksekusi penuh gagal");
        assert_eq!(lap2.status, StatusEksekusiDag::Berhasil);
        assert_eq!(lap2.token_dihemat, ESTIMASI_TOKEN_PER_EKSEKUSI);
        assert_eq!(komp.total_token_dihemat(), ESTIMASI_TOKEN_PER_EKSEKUSI);
    }

    #[test]
    fn uji_persistensi_roundtrip_dan_checksum_fnv1a() {
        let wf = kompilasi_dag(
            "cek_backup",
            "Cek Backup",
            vec!["backup kode".to_string(), "cadangkan proyek".to_string()],
            vec![buat_langkah_noop("b1", &[], false)],
        )
        .expect("kompilasi gagal");

        let mut komp = KompilatorWorkflow::default();
        komp.daftarkan(wf);

        let path = std::env::temp_dir().join("semar_test_wf_idx_v098_r2.txt");
        komp.simpan_indeks_ke_file(&path)
            .expect("simpan indeks gagal");
        let termuat = KompilatorWorkflow::muat_indeks_dari_file(&path).expect("muat indeks gagal");
        assert_eq!(termuat.len(), 1);
        assert_eq!(termuat[0].id, "cek_backup");
        assert_eq!(termuat[0].pemicu_frasa.len(), 2);

        // Rusak satu karakter -> checksum wajib gagal
        let mut rusak = fs::read_to_string(&path).expect("baca file gagal");
        rusak.push('X');
        fs::write(&path, rusak).expect("tulis rusak gagal");
        let err = KompilatorWorkflow::verifikasi_file_indeks(&path)
            .expect_err("file rusak wajib ditolak");
        assert!(matches!(err, ErrorWorkflow::ChecksumTidakCocok { .. }));

        let _ = fs::remove_file(&path);
    }
}
