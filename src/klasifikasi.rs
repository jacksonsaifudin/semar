//! Klasifikasi intent lokal SEMAR: lapis terakhir otak lokal.
//!
//! Modelnya regresi logistik di atas TF-IDF kata 1-2 gram +
//! char_wb 3-5 gram (sublinear, idf, normalisasi L2 per blok),
//! dilatih dari dataset perintah Indonesia termasker slot dan
//! dikuantisasi i8 per baris kelas, lalu bobot kecil
//! (|q| < 8) dipangkas menjadi format sparse tertanam
//! `model_intent.bin` (sekitar 147 KB). Inferensi di sini
//! meniru semantik vectorizer latihnya persis: huruf kecil,
//! token kata minimal dua karakter kata, char_wb dengan pad
//! spasi di batas kata, tf sublinear 1+ln(tf).
//!
//! Kedudukan lapis ini sengaja paling belakang: pola presisi
//! dan bank contoh tetap penafsir utama. Klasifikasi hanya
//! boleh menghasilkan langkah bila keyakinan >= 0,80 dan
//! margin top1-top2 >= 0,20 (intent berisiko hapus/privasi
//! mati >= 0,90), slot wajibnya terisi
//! ekstraksi simbolik bahasa.rs/pola.rs (model tidak pernah
//! mengarang slot), dan bingkai antitesisnya tidak
//! bertentangan (naik vs turun, ganti nama vs hapus, negasi).
//! Di bawah gerbang hasilnya None: kalimat jatuh ke guru
//! opsional atau jawaban jujur seperti sebelumnya. Ini ambang
//! keyakinan tafsir, bukan BLOCK/izin baru: perintah persis
//! Bos tetap jalan lewat katalog/pola tanpa lapis ini.
//! Langkah hasil klasifikasi tetap melewati validasi rencana
//! + eksekusi + verifikasi mesin yang sama. Setiap keputusan
//!   (diterima maupun ditolak gerbang) dicatat untuk audit log.
//!
//! Dua pagar salah-eksekusi khusus lapis ini:
//! - shutdown/restart TIDAK PERNAH lahir dari TF-IDF, setinggi
//!   apa pun keyakinannya: hanya pola deterministik
//!   (objek langsung mesin di pola.rs, yang berjalan lebih
//!   dulu) yang boleh mematikan/menyalakan ulang laptop.
//!   Parafrase kabur yang kebetulan mirip shutdown jatuh ke
//!   guru/jawaban jujur, bukan mematikan mesin.
//! - intent ketik yang menyebut target jendela/aplikasi
//!   ("ketik halo di chrome/notepad/whatsapp") menghasilkan
//!   None di lapis ini: langkah ketik tunggal tanpa fokus
//!   target akan mengetik ke jendela yang salah. Jalur pola
//!   (fokus target dulu) atau guru yang menangani; isi kutip
//!   yang menyebut nama aplikasi bukan target.

use std::collections::{BTreeMap, BTreeSet};
use std::sync::OnceLock;

use crate::bahasa::{
    cari_aplikasi, cari_durasi_detik, cari_persen, masker_slot_intent, token, token_kanonik,
};

/// Model sparse tertanam (format SMR2, lihat `urai_model`).
const MODEL: &[u8] = include_bytes!("model_intent.bin");

/// Ambang keyakinan umum lapis klasifikasi.
pub const AMBANG_KEYAKINAN: f64 = 0.80;
/// Ambang margin top1-top2.
pub const AMBANG_MARGIN: f64 = 0.20;
/// Ambang keyakinan intent berisiko.
pub const AMBANG_BERISIKO: f64 = 0.90;

/// Intent yang hanya boleh lahir dari klasifikasi pada
/// keyakinan sangat tinggi.
const INTENT_BERISIKO: &[&str] = &["shutdown", "restart", "hapus_berkas", "privasi_mati"];

/// Intent yang tidak pernah lahir dari TF-IDF: shutdown dan
/// restart hanya dari pola deterministik objek langsung mesin
/// (pola.rs), yang berjalan sebelum lapis ini. Ini pagar
/// salah eksekusi, bukan BLOCK atas perintah Bos: "matikan
/// laptop" persis tetap jalan lewat pola seperti biasa.
pub fn intent_hanya_pola_deterministik(intent: &str) -> bool {
    matches!(intent, "shutdown" | "restart")
}

/// Apakah laptop/komputer/pc objek LANGSUNG kata kerja
/// matikan/tutup/keluar/restart/shutdown, tanpa objek lain
/// yang disebut. Salinan pagar pola.rs sebagai pertahanan
/// berlapis di antitesis: seandainya gerbang TF-IDF di atas
/// kelak dilonggarkan, shutdown/restart tetap hanya lolos
/// dengan objek mesin langsung ("matikan wifi di laptop"
/// dan "tutup jendela di laptop" bukan shutdown).
fn objek_langsung_mesin(teks: &str) -> bool {
    const MESIN: &[&str] = &["laptop", "komputer", "pc"];
    const OBJEK_LAIN: &[&str] = &[
        "wifi",
        "bluetooth",
        "jendela",
        "tab",
        "akun",
        "layar",
        "musik",
        "notifikasi",
        "suara",
        "volume",
        "audio",
        "aplikasi",
        "program",
        "berkas",
        "file",
        "folder",
        "kamera",
        "mikrofon",
        "hotspot",
        "internet",
        "jaringan",
        "keyboard",
        "mouse",
        "monitor",
        "speaker",
        "headset",
        "baterai",
        "browser",
        "video",
        "lagu",
        "radio",
        "alarm",
        "timer",
        "pengingat",
        "chat",
        "pesan",
        "email",
        "situs",
        "website",
    ];
    let mentah = token(teks);
    let dasar: Vec<String> = mentah.iter().map(|t| crate::bahasa::stem(t)).collect();
    if dasar.iter().any(|t| OBJEK_LAIN.contains(&t.as_str())) {
        return false;
    }
    const KATA_KERJA: &[&str] = &[
        "matikan",
        "matiin",
        "mati",
        "tutup",
        "tutupin",
        "keluar",
        "shutdown",
        "poweroff",
        "restart",
        "reboot",
        "dimatikan",
        "ditutup",
        "dinyalakan",
    ];
    let langsung = dasar.iter().enumerate().any(|(i, t)| {
        KATA_KERJA.contains(&t.as_str())
            && (dasar
                .get(i + 1)
                .is_some_and(|n| MESIN.contains(&n.as_str()))
                || (i > 0 && MESIN.contains(&dasar[i - 1].as_str())))
    });
    let ulang_mesin = dasar.windows(3).any(|w| {
        (matches!(
            w[0].as_str(),
            "nyala" | "hidup" | "mulai" | "buka" | "dinyalakan"
        ) && w[1] == "ulang"
            && MESIN.contains(&w[2].as_str()))
            || (MESIN.contains(&w[0].as_str())
                && matches!(w[1].as_str(), "nyala" | "hidup" | "dinyalakan")
                && w[2] == "ulang")
    });
    langsung || ulang_mesin
}

/// Nama jendela/aplikasi umum yang jadi target ketik walau
/// belum terdaftar di `apps` Bos.
const TARGET_JENDELA_UMUM: &[&str] = &[
    "chrome",
    "firefox",
    "edge",
    "opera",
    "brave",
    "browser",
    "notepad",
    "whatsapp",
    "telegram",
    "discord",
    "slack",
    "zoom",
    "teams",
    "word",
    "excel",
    "powerpoint",
    "outlook",
    "thunderbird",
    "libreoffice",
    "writer",
    "calc",
    "vscode",
    "spotify",
    "youtube",
    "gmail",
    "explorer",
    "terminal",
    "powershell",
    "paint",
    "kalkulator",
    "calculator",
    "pengaturan",
    "settings",
];

/// Kata benda target jendela: disebut sesudah kata depan
/// (di/ke/pada/dalam) atau berdiri sendiri sebagai jendela/
/// tab/kolom tujuan.
const BENDA_TARGET: &[&str] = &[
    "jendela", "window", "aplikasi", "app", "browser", "tab", "kolom", "kotak", "formulir", "chat",
    "grup", "group", "situs", "website", "halaman", "page", "dokumen", "document", "berkas",
    "file", "catatan", "note",
];

/// Apakah perintah ketik menyebut target jendela/aplikasi di
/// luar isi kutipnya ("ketik halo di chrome", "ketikkan ini
/// ke whatsapp", "tulis halo di notepad"). Isi berkutip yang
/// menyebut nama aplikasi adalah teks yang diketik, bukan
/// target. "di sini" adalah jendela kini, bukan target baru.
pub fn ketik_punya_target_jendela(teks: &str, apps: &BTreeSet<String>) -> bool {
    // Buang isi kutip: yang dinilai hanya bingkai perintahnya.
    let tanpa_kutip = match crate::bahasa::teks_kutip(teks) {
        Some(isi) => teks.replacen(&isi, " ", 1),
        None => teks.to_string(),
    };
    if cari_aplikasi(&tanpa_kutip, apps).is_some() {
        return true;
    }
    let tokens = token(&tanpa_kutip);
    if tokens
        .iter()
        .any(|t| TARGET_JENDELA_UMUM.contains(&t.as_str()))
    {
        return true;
    }
    // Jendela/tab/kolom berdiri sendiri sudah target.
    if tokens.iter().any(|t| {
        matches!(
            t.as_str(),
            "jendela" | "window" | "tab" | "kolom" | "formulir"
        )
    }) {
        return true;
    }
    // Kata depan + benda target ("di chat", "ke dokumen").
    tokens.windows(2).any(|pasangan| {
        matches!(
            pasangan[0].as_str(),
            "di" | "ke" | "pada" | "dalam" | "inside" | "in" | "on"
        ) && BENDA_TARGET.contains(&pasangan[1].as_str())
    })
}

/// Hasil prediksi mentah model.
#[derive(Debug, Clone, PartialEq)]
pub struct Prediksi {
    pub intent: String,
    pub keyakinan: f64,
    pub margin: f64,
    pub kedua: String,
}

/// Keputusan klasifikasi untuk audit log: intent, angka
/// keyakinan/margin (per seribu), dan alasan diterima/ditolak.
/// Tidak memuat teks perintah Bos.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Keputusan {
    pub intent: String,
    pub keyakinan_milli: u16,
    pub margin_milli: u16,
    pub diterima: bool,
    pub alasan: &'static str,
}

impl Keputusan {
    /// Baris audit ringkas tanpa isi perintah.
    pub fn baris_audit(&self) -> String {
        format!(
            "intent={} keyakinan_milli={} margin_milli={} diterima={} alasan={}",
            self.intent, self.keyakinan_milli, self.margin_milli, self.diterima, self.alasan
        )
    }
}

thread_local! {
    /// Keputusan klasifikasi sejak terakhir diambil mesin.
    /// Dibatasi supaya pemanggil yang tidak mengambilnya
    /// (benchmark, tes) tidak menumbuhkannya tanpa batas.
    static KEPUTUSAN: std::cell::RefCell<Vec<Keputusan>> =
        const { std::cell::RefCell::new(Vec::new()) };
}

fn catat_keputusan(keputusan: Keputusan) {
    KEPUTUSAN.with(|antre| {
        let mut antre = antre.borrow_mut();
        if antre.len() >= 16 {
            antre.remove(0);
        }
        antre.push(keputusan);
    });
}

/// Ambil dan kosongkan keputusan klasifikasi yang tercatat di
/// utas ini (mesin menulisnya ke audit log).
pub fn ambil_keputusan() -> Vec<Keputusan> {
    KEPUTUSAN.with(|antre| std::mem::take(&mut *antre.borrow_mut()))
}

struct Model {
    label: Vec<String>,
    vocab_kata: BTreeMap<String, u32>,
    vocab_char: BTreeMap<String, u32>,
    n_kata: usize,
    idf: Vec<f64>,
    skala: Vec<f64>,
    intercept: Vec<f64>,
    /// Bobot sparse per kelas: (indeks fitur, nilai i8).
    bobot: Vec<Vec<(u32, i8)>>,
}

fn baca_u32(data: &[u8], pos: &mut usize) -> Option<u32> {
    let bytes = data.get(*pos..*pos + 4)?;
    *pos += 4;
    Some(u32::from_le_bytes(bytes.try_into().ok()?))
}

fn baca_str(data: &[u8], pos: &mut usize) -> Option<String> {
    let len_bytes = data.get(*pos..*pos + 2)?;
    let len = usize::from(u16::from_le_bytes(len_bytes.try_into().ok()?));
    *pos += 2;
    let bytes = data.get(*pos..*pos + len)?;
    *pos += len;
    String::from_utf8(bytes.to_vec()).ok()
}

/// Urai f16 IEEE 754 menjadi f64 (idf tersimpan sebagai f16).
fn f16_ke_f64(bits: u16) -> f64 {
    let tanda = if bits & 0x8000 != 0 { -1.0 } else { 1.0 };
    let eksponen = i32::from((bits >> 10) & 0x1f);
    let mantisa = f64::from(bits & 0x03ff);
    match eksponen {
        0 => tanda * (mantisa / 1024.0) * 2f64.powi(-14),
        31 => {
            if mantisa == 0.0 {
                tanda * f64::INFINITY
            } else {
                f64::NAN
            }
        }
        _ => tanda * (1.0 + mantisa / 1024.0) * 2f64.powi(eksponen - 15),
    }
}

/// Format SMR2: magic, versi, n_kelas/n_kata/n_char (u32 LE),
/// label kelas, vocab kata lalu char (panjang u16 + UTF-8),
/// idf f16 per fitur, skala f32 + intercept f32 per kelas,
/// lalu bobot sparse per kelas (u32 jumlah, pasangan indeks
/// u16 + nilai i8). Model tertanam adalah aset kita sendiri;
/// urai gagal berarti aset rusak dan lapis ini mati jujur
/// (None), bukan panik.
fn urai_model(data: &[u8]) -> Option<Model> {
    if data.get(..4)? != b"SMR2" {
        return None;
    }
    let mut pos = 4usize;
    let versi = baca_u32(data, &mut pos)?;
    if versi != 1 {
        return None;
    }
    let n_kelas = baca_u32(data, &mut pos)? as usize;
    let n_kata = baca_u32(data, &mut pos)? as usize;
    let n_char = baca_u32(data, &mut pos)? as usize;
    if n_kelas == 0 || n_kelas > 512 || n_kata + n_char == 0 || n_kata + n_char > 65_535 {
        return None;
    }
    let mut label = Vec::with_capacity(n_kelas);
    for _ in 0..n_kelas {
        label.push(baca_str(data, &mut pos)?);
    }
    let mut vocab_kata = BTreeMap::new();
    for i in 0..n_kata {
        vocab_kata.insert(baca_str(data, &mut pos)?, i as u32);
    }
    let mut vocab_char = BTreeMap::new();
    for i in 0..n_char {
        vocab_char.insert(baca_str(data, &mut pos)?, (n_kata + i) as u32);
    }
    let n_fitur = n_kata + n_char;
    let mut idf = Vec::with_capacity(n_fitur);
    for _ in 0..n_fitur {
        let bytes = data.get(pos..pos + 2)?;
        idf.push(f16_ke_f64(u16::from_le_bytes(bytes.try_into().ok()?)));
        pos += 2;
    }
    let mut skala = Vec::with_capacity(n_kelas);
    for _ in 0..n_kelas {
        let bytes = data.get(pos..pos + 4)?;
        skala.push(f64::from(f32::from_le_bytes(bytes.try_into().ok()?)));
        pos += 4;
    }
    let mut intercept = Vec::with_capacity(n_kelas);
    for _ in 0..n_kelas {
        let bytes = data.get(pos..pos + 4)?;
        intercept.push(f64::from(f32::from_le_bytes(bytes.try_into().ok()?)));
        pos += 4;
    }
    let mut bobot = Vec::with_capacity(n_kelas);
    for _ in 0..n_kelas {
        let nnz = baca_u32(data, &mut pos)? as usize;
        if nnz > n_fitur {
            return None;
        }
        let mut baris = Vec::with_capacity(nnz);
        for _ in 0..nnz {
            let idx_bytes = data.get(pos..pos + 2)?;
            let idx = u32::from(u16::from_le_bytes(idx_bytes.try_into().ok()?));
            pos += 2;
            let nilai = *data.get(pos)? as i8;
            pos += 1;
            if idx as usize >= n_fitur {
                return None;
            }
            baris.push((idx, nilai));
        }
        bobot.push(baris);
    }
    if pos != data.len() {
        return None;
    }
    Some(Model {
        label,
        vocab_kata,
        vocab_char,
        n_kata,
        idf,
        skala,
        intercept,
        bobot,
    })
}

fn model() -> Option<&'static Model> {
    static MODEL_TERURAI: OnceLock<Option<Model>> = OnceLock::new();
    MODEL_TERURAI.get_or_init(|| urai_model(MODEL)).as_ref()
}

/// Ukuran model tertanam dalam byte (untuk panel/laporan).
pub fn ukuran_model() -> usize {
    MODEL.len()
}

/// Jumlah kelas intent model.
pub fn jumlah_intent() -> usize {
    model().map_or(0, |m| m.label.len())
}

/// Token kata ala vectorizer latih: huruf kecil, rentetan
/// karakter kata (huruf/angka/garis bawah) minimal dua.
fn token_kata(teks: &str) -> Vec<String> {
    let lower = teks.to_ascii_lowercase();
    let mut out = Vec::new();
    let mut kini = String::new();
    for c in lower.chars() {
        if c.is_alphanumeric() || c == '_' {
            kini.push(c);
        } else {
            if kini.chars().count() >= 2 {
                out.push(std::mem::take(&mut kini));
            } else {
                kini.clear();
            }
        }
    }
    if kini.chars().count() >= 2 {
        out.push(kini);
    }
    out
}

/// Fitur TF-IDF sparse satu teks termasker: blok kata
/// (1-2 gram) dan blok char_wb (3-5 gram, kata dipad spasi),
/// masing-masing tf sublinear x idf lalu normalisasi L2 per
/// blok, persis semantik vectorizer latihnya.
fn fitur(model: &Model, teks_termasker: &str) -> BTreeMap<u32, f64> {
    let lower = teks_termasker.to_ascii_lowercase();
    // Blok kata.
    let kata = token_kata(&lower);
    let mut hitung_kata: BTreeMap<u32, u32> = BTreeMap::new();
    for i in 0..kata.len() {
        if let Some(&idx) = model.vocab_kata.get(&kata[i]) {
            *hitung_kata.entry(idx).or_insert(0) += 1;
        }
        if i + 1 < kata.len() {
            let bigram = format!("{} {}", kata[i], kata[i + 1]);
            if let Some(&idx) = model.vocab_kata.get(&bigram) {
                *hitung_kata.entry(idx).or_insert(0) += 1;
            }
        }
    }
    // Blok char_wb: spasi diringkas, tiap kata dipad spasi.
    let mut hitung_char: BTreeMap<u32, u32> = BTreeMap::new();
    for w in lower.split_whitespace() {
        let dipad: Vec<char> = format!(" {w} ").chars().collect();
        for n in 3..=5usize {
            if dipad.len() < n {
                // Kata pendek dihitung sekali pada n terkecil
                // yang muat, sama seperti vectorizer latihnya.
                break;
            }
            for awal in 0..=dipad.len() - n {
                let gram: String = dipad[awal..awal + n].iter().collect();
                if let Some(&idx) = model.vocab_char.get(&gram) {
                    *hitung_char.entry(idx).or_insert(0) += 1;
                }
            }
        }
    }
    let mut out: BTreeMap<u32, f64> = BTreeMap::new();
    for hitung in [hitung_kata, hitung_char] {
        let mut blok: Vec<(u32, f64)> = hitung
            .into_iter()
            .map(|(idx, tf)| {
                let tf_sublinear = 1.0 + f64::from(tf).ln();
                (idx, tf_sublinear * model.idf[idx as usize])
            })
            .collect();
        let norma: f64 = blok.iter().map(|(_, v)| v * v).sum::<f64>().sqrt();
        if norma > 0.0 {
            for (idx, nilai) in blok.drain(..) {
                out.insert(idx, nilai / norma);
            }
        }
    }
    let _ = model.n_kata;
    out
}

/// Prediksi intent dari teks termasker. None bila model rusak
/// atau tidak ada fitur yang dikenal sama sekali.
pub fn prediksi_teks_termasker(teks_termasker: &str) -> Option<Prediksi> {
    let model = model()?;
    let fitur = fitur(model, teks_termasker);
    if fitur.is_empty() {
        return None;
    }
    let mut skor: Vec<f64> = model.intercept.clone();
    for (kelas, baris) in model.bobot.iter().enumerate() {
        let mut total = skor[kelas];
        for (idx, nilai) in baris {
            if let Some(x) = fitur.get(idx) {
                total += x * f64::from(*nilai) * model.skala[kelas];
            }
        }
        skor[kelas] = total;
    }
    // Softmax stabil untuk keyakinan.
    let maks = skor.iter().copied().fold(f64::NEG_INFINITY, f64::max);
    let exp: Vec<f64> = skor.iter().map(|s| (s - maks).exp()).collect();
    let jumlah: f64 = exp.iter().sum();
    if jumlah <= 0.0 || !jumlah.is_finite() {
        return None;
    }
    let mut peringkat: Vec<(f64, usize)> = exp
        .iter()
        .enumerate()
        .map(|(i, e)| (e / jumlah, i))
        .collect();
    peringkat.sort_by(|a, b| b.0.partial_cmp(&a.0).unwrap_or(std::cmp::Ordering::Equal));
    let (keyakinan, terbaik) = peringkat[0];
    let (kedua_p, kedua) = peringkat.get(1).copied().unwrap_or((0.0, terbaik));
    Some(Prediksi {
        intent: model.label[terbaik].clone(),
        keyakinan,
        margin: keyakinan - kedua_p,
        kedua: model.label[kedua].clone(),
    })
}

/// Gerbang keras klasifikasi: keyakinan + margin, intent
/// berisiko lebih tinggi. Murni supaya bisa diuji persis di
/// batasnya.
pub fn gerbang_lolos(intent: &str, keyakinan: f64, margin: f64) -> bool {
    let ambang = if INTENT_BERISIKO.contains(&intent) {
        AMBANG_BERISIKO
    } else {
        AMBANG_KEYAKINAN
    };
    keyakinan >= ambang && margin >= AMBANG_MARGIN
}

/// Hasil tafsir klasifikasi yang lolos gerbang.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TafsirKlasifikasi {
    pub intent: String,
    pub langkah: Vec<String>,
    /// Jawaban langsung untuk intent yang tidak dieksekusi
    /// sebagai langkah (negasi, hitung, pengetahuan).
    pub jawaban: Option<String>,
    pub keyakinan: u8,
}

/// Path berkas yang disebut persis di teks (token berekstensi).
fn path_disebut(teks: &str) -> Vec<String> {
    // Bukan token(): normalisasi memecah titik nama berkas.
    teks.split_whitespace()
        .map(|t| {
            t.trim_matches(|c: char| matches!(c, '"' | '\'' | ',' | ';' | '(' | ')'))
                .trim_end_matches(['.', '!', '?'])
                .to_ascii_lowercase()
        })
        .filter(|t| t.contains('.') && t.len() > 3)
        .collect()
}

/// Penjaga antitesis simbolik: arah/bingkai yang disebut Bos
/// tidak boleh bertentangan dengan intent prediksi. Ini
/// menangkap mode gagal dominan model (naik vs turun, nyala
/// vs mati, ganti nama vs hapus, sebelum vs berikut) dengan
/// kata perintah eksplisit, bukan keluhan kata sifat
/// ("terlalu keras" memang berarti turunkan).
fn antitesis_bertentangan(intent: &str, teks: &str) -> bool {
    let tokens = token_kanonik(teks);
    let mentah = token(teks);
    let ada = |kata: &str| tokens.iter().any(|t| t == kata);
    let ada_mentah = |kata: &str| mentah.iter().any(|t| t == kata);
    let arah_turun = ada("turunkan") || ada("kecilkan") || ada_mentah("pelankan");
    let arah_naik = ada("naikkan") || ada("besarkan") || ada_mentah("keraskan");
    // Keluhan keadaan berlawanan arah kata sifatnya.
    let keluhan_pelan = ada_mentah("terlalu") && (ada_mentah("pelan") || ada_mentah("kecil"));
    let keluhan_keras = ada_mentah("terlalu") && (ada_mentah("keras") || ada_mentah("kencang"));
    let keluhan_gelap = (ada_mentah("terlalu") || ada_mentah("sekali") || ada_mentah("banget"))
        && (ada_mentah("gelap") || ada_mentah("redup"));
    let keluhan_silau = (ada_mentah("terlalu") || ada_mentah("sekali") || ada_mentah("banget"))
        && ada_mentah("silau");
    let lepas_bisu = ada_mentah("dilepas") || ada_mentah("lepas") || ada_mentah("unmute");
    match intent {
        "volume_naik" => (arah_turun && !arah_naik) || keluhan_keras,
        "kecerahan_naik" => (arah_turun && !arah_naik) || keluhan_silau,
        "volume_turun" => (arah_naik && !arah_turun) || keluhan_pelan,
        "kecerahan_turun" => (arah_naik && !arah_turun) || keluhan_gelap,
        "volume_bisu" => ada("nyala") || ada("bunyi") || lepas_bisu,
        "volume_nyala" => (ada("bisu") && !lepas_bisu) || ada_mentah("diamkan"),
        "privasi_nyala" => ada("mati") && !ada("nyala"),
        "privasi_mati" => ada("nyala") && !ada("mati"),
        "mode_gelap" => ada_mentah("terangkan") || ada_mentah("cerahkan"),
        "mode_terang" => ada_mentah("gelapkan") || ada_mentah("redupkan"),
        "buka_app" => {
            (ada("tutup") || ada_mentah("ditutup") || ada_mentah("dimatikan"))
                && !ada("buka")
                && !ada_mentah("dibuka")
        }
        "tutup_app" => {
            (ada("buka") || ada_mentah("dibuka")) && !ada("tutup") && !ada_mentah("ditutup")
        }
        "lagu_berikut" | "tab_berikut" => ada("sebelum") || ada_mentah("sebelumnya"),
        "lagu_sebelum" | "tab_sebelum" => {
            ada("berikut") || ada_mentah("berikutnya") || ada_mentah("selanjutnya")
        }
        "gulir_atas" => ada("bawah") && !ada("atas"),
        "gulir_bawah" => ada("atas") && !ada("bawah"),
        // Ganti nama wajib bingkai nama + dua path berbeda;
        // hapus tidak boleh membawa bingkai ganti nama.
        "ganti_nama" => {
            let paths = path_disebut(teks);
            !(ada("nama") || ada("rename")) || paths.len() < 2 || paths[0] == paths[1]
        }
        "hapus_berkas" => {
            (ada("ganti") && ada("nama")) || ada("rename") || path_disebut(teks).is_empty()
        }
        // Intent tanpa slot wajib membawa kata bingkainya
        // sendiri; kata asing yang kebetulan mirip ("perintah
        // asing apa pun") bukan perintah daftar.
        "daftar_perintah" => {
            !(ada("daftar")
                || ada("lihat")
                || ada("tampilkan")
                || teks.to_ascii_lowercase().contains("apa saja")
                || teks.to_ascii_lowercase().contains("bisa apa"))
        }
        "daftar_file" | "daftar_jendela" | "daftar_pengingat" => {
            !(ada("daftar")
                || ada("lihat")
                || ada("tampilkan")
                || teks.to_ascii_lowercase().contains("apa saja"))
        }
        "status" => !(ada("status") || ada("kondisi") || ada("keadaan")),
        // Soal berangka yang memuat kata jam/hari/tanggal
        // ("dalam 8 jam berapa botol", "hari apa 100 hari
        // lagi", "tanggal 29 Februari 2028 hari apa") bukan
        // jam/tanggal sekarang, seberapa pun miripnya.
        "jam" => {
            !(ada("jam") || ada("pukul"))
                || mentah
                    .iter()
                    .any(|t| t.chars().next().is_some_and(|c| c.is_ascii_digit()))
                || ada("kecepatan")
                || ada("jarak")
        }
        "tanggal_hari" => {
            !(ada("tanggal") || ada("hari"))
                || mentah
                    .iter()
                    .any(|t| t.chars().next().is_some_and(|c| c.is_ascii_digit()))
                || ada_mentah("sesudah")
                || ada_mentah("sebelum")
                || ada_mentah("besok")
                || ada_mentah("kemarin")
        }
        // "buku tulis" dalam soal harga bukan perintah
        // ketik; soal persen "kue dipotong" bukan pintasan.
        "ketik" => {
            !ada_mentah("ketik")
                && !ada_mentah("ketikkan")
                && ada_mentah("berapa")
                && mentah
                    .iter()
                    .any(|t| t.chars().next().is_some_and(|c| c.is_ascii_digit()))
        }
        "tekan" => {
            ada_mentah("berapa")
                && mentah
                    .iter()
                    .any(|t| t.chars().next().is_some_and(|c| c.is_ascii_digit()))
                && !ada_mentah("pintasan")
                && !ada_mentah("shortcut")
                && !ada_mentah("keyboard")
                && !ada_mentah("tombol")
        }
        "baterai" => !(ada("baterai") || ada("daya")),
        "briefing" => !(ada("briefing") || ada("ringkasan")),
        // Pertahanan berlapis: selain gerbang TF-IDF mati
        // untuk keduanya, objeknya pun wajib mesin langsung
        // sama seperti pola.rs, dan arahnya tidak tertukar.
        "shutdown" => {
            !objek_langsung_mesin(teks) || ada("restart") || ada_mentah("reboot") || ada("ulang")
        }
        "restart" => {
            !objek_langsung_mesin(teks) || ada_mentah("shutdown") || ada_mentah("poweroff")
        }
        _ => false,
    }
}

/// Isi slot wajib intent secara simbolik dan susun langkah
/// kanoniknya. None = slot wajib tidak terisi persis dari
/// kalimat Bos; model tidak pernah mengarang nilainya.
/// `preferensi` hanya mengisi slot opsional (menit jangan
/// ganggu), tidak pernah slot wajib.
fn langkah_dari_intent(
    intent: &str,
    teks: &str,
    apps: &BTreeSet<String>,
    preferensi: &[(String, String)],
) -> Option<Vec<String>> {
    let satu = |langkah: &str| Some(vec![langkah.to_string()]);
    let app = || cari_aplikasi(teks, apps);
    let persen = || {
        cari_persen(teks).or_else(|| {
            // Angka telanjang sesudah volume/kecerahan adalah
            // persen implisit ("brightness 60", "volume 40").
            crate::bahasa::cari_angka(teks)
                .filter(|n| (0.0..=100.0).contains(n))
                .map(|n| n.round() as u8)
        })
    };
    let menit = || {
        cari_durasi_detik(teks)
            .map(|detik| (detik / 60).max(1))
            .or_else(|| {
                // "timer 15" / "pengingat 10" tanpa satuan: angka
                // yang disebut adalah menitnya.
                crate::bahasa::cari_angka(teks)
                    .filter(|n| *n >= 1.0 && *n <= 10_080.0)
                    .map(|n| n as u64)
            })
    };
    match intent {
        "baterai" => satu("cek baterai"),
        "briefing" => satu("briefing pagi"),
        "buat_berkas" => {
            let (path, isi) = crate::pola::slot_buat_berkas(teks)?;
            Some(vec![format!("buat file {path} {isi}")])
        }
        "buka_app" => Some(vec![format!("buka {}", app()?)]),
        "buka_folder" => {
            let folder = token(teks).into_iter().find(|t| {
                matches!(
                    t.as_str(),
                    "dokumen"
                        | "documents"
                        | "unduhan"
                        | "downloads"
                        | "download"
                        | "desktop"
                        | "gambar"
                        | "pictures"
                        | "musik"
                        | "music"
                        | "video"
                        | "videos"
                )
            })?;
            Some(vec![format!("buka folder {folder}")])
        }
        "cari_berkas" => {
            let kueri = crate::pola::slot_kueri_berkas(teks)?;
            Some(vec![format!("cari berkas {kueri}")])
        }
        "cari_web" => {
            let tokens = token_kanonik(teks);
            let bingkai = [
                "cari", "riset", "berita", "web", "google", "internet", "youtube", "chrome",
                "tentang", "terbaru", "semar",
            ];
            let kueri: Vec<String> = tokens
                .into_iter()
                .filter(|t| !bingkai.contains(&t.as_str()))
                .collect();
            if kueri.is_empty() {
                None
            } else {
                Some(vec![format!("cari web {}", kueri.join(" "))])
            }
        }
        "catat" => {
            let isi = crate::bahasa::teks_kutip(teks).or_else(|| {
                let lower = teks.to_ascii_lowercase();
                for pemicu in ["catatkan", "catetin", "catat", "memo", "tulis catatan"] {
                    if let Some(pos) = lower.find(pemicu) {
                        let sisa = teks[pos + pemicu.len()..]
                            .trim()
                            .trim_start_matches([':', '-', ' '])
                            .trim_end_matches(['.', '!', '?'])
                            .trim();
                        if !sisa.is_empty() {
                            return Some(sisa.to_string());
                        }
                    }
                }
                None
            })?;
            if isi.len() > 512 {
                None
            } else {
                Some(vec![format!("catat {isi}")])
            }
        }
        "catatan_terakhir" => satu("baca catatan terakhir"),
        "daftar_file" => satu("daftar file"),
        "daftar_jendela" => satu("daftar jendela"),
        "daftar_pengingat" => satu("daftar pengingat"),
        "daftar_perintah" => satu("daftar perintah"),
        "dnd_mati" => satu("matikan jangan ganggu"),
        "dnd_nyala" => {
            // Menit adalah slot opsional di sini (pola pun
            // memakai bawaan 30): preferensi teramati Bos
            // menang atas bawaan, angka yang disebut menang
            // atas keduanya.
            let menit = menit()
                .or_else(|| {
                    preferensi
                        .iter()
                        .find(|(k, _)| k == "dnd_menit")
                        .and_then(|(_, v)| v.parse::<u64>().ok())
                        .filter(|n| (1..=10_080).contains(n))
                })
                .unwrap_or(30);
            Some(vec![format!("aktifkan jangan ganggu {menit} menit")])
        }
        "fokus_app" => Some(vec![format!("fokus {}", app()?)]),
        "ganti_nama" => {
            let paths = path_disebut(teks);
            if paths.len() < 2 || paths[0] == paths[1] {
                None
            } else {
                Some(vec![format!(
                    "ganti nama {} menjadi {}",
                    paths[0], paths[1]
                )])
            }
        }
        "gulir_atas" => satu("gulir atas"),
        "gulir_bawah" => satu("gulir bawah"),
        "hapus_berkas" => {
            let path = path_disebut(teks).into_iter().next()?;
            Some(vec![format!("hapus berkas {path}")])
        }
        "jam" => satu("jam berapa sekarang"),
        "kecerahan_naik" => satu("atur kecerahan layar ke 80 persen"),
        "kecerahan_set" => Some(vec![format!(
            "atur kecerahan layar ke {} persen",
            persen()?
        )]),
        "kecerahan_turun" => satu("atur kecerahan layar ke 30 persen"),
        "ketik" => {
            // Target jendela disebut: langkah ketik tunggal
            // tanpa fokus akan mengetik ke jendela salah.
            // None di lapis ini; pola/guru yang menangani.
            if ketik_punya_target_jendela(teks, apps) {
                return None;
            }
            let isi = crate::bahasa::teks_kutip(teks).or_else(|| {
                let lower = teks.to_ascii_lowercase();
                for pemicu in [
                    "ketikkan", "ketikin", "ketik", "tuliskan", "tulisin", "tulis",
                ] {
                    if let Some(pos) = lower.find(pemicu) {
                        let sisa = teks[pos + pemicu.len()..]
                            .trim()
                            .trim_start_matches([':', '-', ' '])
                            .trim_end_matches(['.', '!', '?'])
                            .trim();
                        if !sisa.is_empty() {
                            return Some(sisa.to_string());
                        }
                    }
                }
                None
            })?;
            if isi.is_empty() || isi.len() > 512 || isi.contains('\n') {
                None
            } else {
                Some(vec![format!("ketik {isi}")])
            }
        }
        "kunci_layar" => satu("kunci layar"),
        "lagu_berikut" => satu("lagu berikutnya"),
        "lagu_sebelum" => satu("lagu sebelumnya"),
        "media_jeda" => satu("jeda musik"),
        "media_putar" => satu("putar musik"),
        "mode_gelap" => satu("aktifkan mode gelap"),
        "mode_terang" => satu("matikan mode gelap"),
        "pengingat" => {
            let menit = menit()?;
            let label = crate::pola::slot_label_pengingat(teks);
            Some(vec![format!(
                "ingatkan saya {menit} menit lagi untuk {label}"
            )])
        }
        "privasi_mati" => satu("mode privasi mati"),
        "privasi_nyala" => satu("mode privasi nyala"),
        // Tidak pernah dari TF-IDF (lihat gerbang di
        // tafsir_klasifikasi); pola deterministik pemiliknya.
        "restart" => None,
        "salin_judul" => satu("salin judul tab"),
        "salin_url" => satu("salin url tab"),
        "screenshot" => satu("screenshot"),
        "shutdown" => None,
        "status" => satu("cek status"),
        "tab_berikut" => satu("pindah tab berikutnya"),
        "tab_sebelum" => satu("pindah tab sebelumnya"),
        "tanggal_hari" => satu("hari ini tanggal berapa"),
        "tekan" => {
            let combo = crate::pola::slot_combo(teks)?;
            Some(vec![format!("tekan {combo}")])
        }
        "timer" => Some(vec![format!("timer {} menit", menit()?)]),
        "tutup_app" => Some(vec![format!("tutup {}", app()?)]),
        "tutup_tab" => satu("tutup tab"),
        "volume_bisu" => satu("matikan suara"),
        "volume_naik" => satu("besarkan volume"),
        "volume_nyala" => satu("nyalakan suara"),
        "volume_set" => Some(vec![format!("atur volume ke {} persen", persen()?)]),
        "volume_turun" => satu("kecilkan volume"),
        _ => None,
    }
}

/// Tafsir satu kalimat lewat lapis klasifikasi. Dipanggil
/// otak lokal hanya sesudah pola+bank+pengetahuan gagal.
/// Setiap panggilan mencatat satu keputusan audit.
pub fn tafsir_klasifikasi(
    teks: &str,
    apps: &BTreeSet<String>,
    preferensi: &[(String, String)],
) -> Option<TafsirKlasifikasi> {
    let termasker = masker_slot_intent(teks, apps);
    let prediksi = prediksi_teks_termasker(&termasker)?;
    let keyakinan_milli = (prediksi.keyakinan * 1000.0).round() as u16;
    let margin_milli = (prediksi.margin * 1000.0).round() as u16;
    let tolak = |alasan: &'static str| {
        catat_keputusan(Keputusan {
            intent: prediksi.intent.clone(),
            keyakinan_milli,
            margin_milli,
            diterima: false,
            alasan,
        });
        None
    };
    if !gerbang_lolos(&prediksi.intent, prediksi.keyakinan, prediksi.margin) {
        return tolak("di_bawah_gerbang");
    }
    // Pertanyaan pola entitas yang jelas (ibu kota/mata
    // uang/terbesar/berasal daerah/terjemahan) tidak boleh
    // berubah jadi intent perintah oleh kemiripan TF-IDF
    // yang longgar: itu akar jawaban/langkah basi entitas
    // sebelumnya. Hanya intent pengetahuan/hitung/
    // bukan_perintah yang boleh menilai; sisanya diteruskan
    // ke jawaban deterministik subjeknya atau guru.
    if crate::semantic::pola_entitas_jelas(teks)
        && !matches!(
            prediksi.intent.as_str(),
            "pengetahuan" | "hitung" | "bukan_perintah"
        )
    {
        return tolak("pola_entitas_bukan_perintah");
    }
    // Shutdown/restart tidak pernah lahir dari TF-IDF,
    // setinggi apa pun keyakinannya: pola deterministik
    // objek langsung mesin (berjalan lebih dulu) satu-satunya
    // pemiliknya. Perintah persis Bos tidak terpengaruh.
    if intent_hanya_pola_deterministik(&prediksi.intent) {
        return tolak("shutdown_restart_hanya_pola");
    }
    // Ketik bertarget jendela tidak lahir sebagai langkah
    // ketik tunggal dari lapis ini (salah jendela).
    if prediksi.intent == "ketik" && ketik_punya_target_jendela(teks, apps) {
        return tolak("ketik_target_jendela");
    }
    // Negasi/penolakan Bos tidak pernah dieksekusi sebagai
    // kebalikannya, apa pun kata model. "jangan ganggu" adalah
    // nama mode, bukan negasi.
    let lower = teks.to_ascii_lowercase();
    let tokens = token(teks);
    let negasi_bos = (tokens.iter().any(|t| t == "jangan")
        && !lower.contains("jangan ganggu")
        && !lower.contains("jangan lupa")
        && !lower.contains("diganggu"))
        || crate::bahasa::ada_penolakan(&tokens);
    if negasi_bos && prediksi.intent != "negasi" {
        return tolak("negasi_bos");
    }
    if antitesis_bertentangan(&prediksi.intent, teks) {
        return tolak("antitesis");
    }
    let keyakinan = (prediksi.keyakinan * 100.0).round() as u8;
    let hasil = match prediksi.intent.as_str() {
        // Intent yang tidak dieksekusi sebagai langkah katalog.
        "negasi" => Some(TafsirKlasifikasi {
            intent: prediksi.intent.clone(),
            langkah: Vec::new(),
            jawaban: Some("Siap, Bos, tidak saya jalankan.".to_string()),
            keyakinan,
        }),
        "bukan_perintah" => return tolak("bukan_perintah"),
        "hitung" => crate::hitung::jawab_hitung(teks).map(|hasil| TafsirKlasifikasi {
            intent: prediksi.intent.clone(),
            langkah: Vec::new(),
            jawaban: Some(hasil.jawaban),
            keyakinan,
        }),
        "pengetahuan" => crate::pengetahuan::jawab(teks).map(|jawaban| TafsirKlasifikasi {
            intent: prediksi.intent.clone(),
            langkah: Vec::new(),
            jawaban: Some(jawaban),
            keyakinan,
        }),
        intent => {
            langkah_dari_intent(intent, teks, apps, preferensi).map(|langkah| TafsirKlasifikasi {
                intent: prediksi.intent.clone(),
                langkah,
                jawaban: None,
                keyakinan,
            })
        }
    };
    match hasil {
        Some(hasil) => {
            catat_keputusan(Keputusan {
                intent: prediksi.intent.clone(),
                keyakinan_milli,
                margin_milli,
                diterima: true,
                alasan: "lolos_gerbang_slot_simbolik",
            });
            Some(hasil)
        }
        None => tolak("slot_wajib_kosong"),
    }
}
