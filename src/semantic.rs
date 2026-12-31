//! Memori semantik lokal: BM25 + hashing n-gram + entitas.
//!
//! Gabungan dua gagasan, seluruhnya lokal dan deterministik:
//!
//! - **Mem0:** setiap fakta masuk lewat keputusan operasi
//!   eksplisit — [`MemoryOp::Add`], [`MemoryOp::Update`],
//!   [`MemoryOp::Delete`], atau [`MemoryOp::Noop`] — bukan
//!   tumpukan teks yang tumbuh tanpa kendali. Duplikat dekat
//!   menjadi Noop, fakta baru tentang entitas yang sama menjadi
//!   Update pada entri lama.
//! - **Letta:** tiga tingkat memori — `Core` (selalu dibawa,
//!   kecil), `Recall` (dicari saat perlu), `Archival` (lama,
//!   jarang) — plus konsolidasi *sleep-time*: dedupe, promosi
//!   yang sering diakses, demosi yang basi, arsip yang tua.
//!
//! Pencarian menggabungkan BM25 leksikal, vektor hashing n-gram
//! (karakter 3-gram + kata, FNV-1a bertanda, dimensi tetap), dan
//! tumpang-tindih entitas lokal (kata berhuruf kapital, angka,
//! teks dalam tanda kutip). Jujur soal batas: hashing n-gram
//! **bukan** embedding semantik — ia menangkap kemiripan ejaan
//! dan morfologi, bukan sinonim murni. Skor dipecah per komponen
//! pada hasil agar bisa diaudit, bukan kotak hitam.
//!
//! Kueri `as_of` hanya melihat entri yang sudah tercatat pada
//! waktu itu (anti kebocoran waktu lintas hari). Rahasia ditolak
//! simpan. Tidak ada gerbang izin dan tidak ada aksi diblokir;
//! modul ini hanya menyimpan dan mencari. Waktu disuntik
//! pemanggil (detik Unix) agar deterministik.
//!
//! Modul ini dipakai WaveState dan dipersist ke sandbox lewat
//! modul persist; tanpa sandbox keadaannya RAM saja.

use std::collections::BTreeMap;

/// Dimensi vektor hashing.
pub const HASH_DIM: usize = 256;
/// Batas panjang satu fakta.
pub const MAX_TEXT_BYTES: usize = 1024;
/// Batas keras jumlah entri: pencarian/konsolidasi tetap terbatas.
pub const MAX_ITEMS: usize = 4096;
/// Kapasitas tingkat Core sesudah konsolidasi.
pub const CORE_CAPACITY: usize = 32;
/// Akses minimum Recall -> Core saat konsolidasi.
pub const PROMOTE_MIN_ACCESSES: u32 = 3;
const DAY: i64 = 86_400;
/// Core yang tidak diakses selama ini turun ke Recall.
pub const CORE_STALE_DAYS: i64 = 30;
/// Recall tanpa akses selama ini turun ke Archival.
pub const RECALL_ARCHIVE_DAYS: i64 = 90;
/// Ambang cosine hashing untuk duplikat dekat (Noop).
pub const DUPLICATE_COSINE: f64 = 0.92;
/// Ambang cosine + entitas sama untuk Update.
pub const UPDATE_COSINE: f64 = 0.45;
/// Dedupe sleep-time lebih ketat daripada NOOP saat sisip:
/// pasangan yang lolos sebagai Add tetap dibersihkan malam hari.
pub const CONSOLIDATE_DEDUPE_COSINE: f64 = 0.85;

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum SemanticError {
    SecretRefused,
    InvalidText,
    StoreFull,
}

impl std::fmt::Display for SemanticError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            SemanticError::SecretRefused => write!(f, "teks memuat rahasia, tidak disimpan"),
            SemanticError::InvalidText => write!(f, "teks kosong atau terlalu panjang"),
            SemanticError::StoreFull => write!(f, "memori semantik penuh"),
        }
    }
}

impl std::error::Error for SemanticError {}

/// Penyaring rahasia yang sama semangatnya dengan modul learn:
/// kata kunci rahasia dan token berbentuk kunci ditolak simpan.
/// Penyaring, bukan brankas — jangan overclaim.
pub fn contains_secret(text: &str) -> bool {
    // Penyaring terpadu: pola rahasia yang sudah dikeraskan di
    // routing (userinfo URL, nomor kartu Luhn, label
    // rahasia/passphrase/passcode/pwd/cookie/mnemonic/seed
    // phrase) ikut melindungi toko belajar/distilasi.
    if crate::routing::redact_sensitive(text) != text || crate::routing::contains_card_number(text)
    {
        return true;
    }
    // Buang karakter tak terlihat yang bisa menyamarkan kata kunci.
    let cleaned: String = text
        .chars()
        .filter(|c| !matches!(c, '\u{200b}'..='\u{200f}' | '\u{202a}'..='\u{202e}' | '\u{2060}'..='\u{2064}' | '\u{feff}' | '\u{00ad}'))
        .collect();
    let lower = cleaned.to_ascii_lowercase();
    const KEYWORDS: &[&str] = &[
        "kata sandi",
        "kata-sandi",
        "katasandi",
        "password",
        "passwd",
        "otp",
        "api key",
        "api_key",
        "api-key",
        "apikey",
        "secret",
        "private key",
        "-----begin",
        "bearer ",
    ];
    if KEYWORDS.iter().any(|k| lower.contains(k)) {
        return true;
    }
    // "token <nilai>" / "pin <angka>" tanpa titik dua juga rahasia:
    // kata kunci diikuti nilai berbentuk kredensial.
    let words: Vec<&str> = lower
        .split(|c: char| !(c.is_ascii_alphanumeric() || c == '_'))
        .filter(|w| !w.is_empty())
        .collect();
    for pair in words.windows(2) {
        if matches!(pair[0], "token" | "pin" | "sandi")
            && (pair[1].len() >= 6
                || (pair[1].len() >= 4 && pair[1].chars().all(|c| c.is_ascii_digit())))
        {
            return true;
        }
    }
    for token in cleaned.split(|c: char| c.is_whitespace() || c == '"' || c == '\'') {
        let t = token.trim_matches(|c: char| ",.;:()[]{}".contains(c));
        if t.len() >= 8
            && (t.starts_with("sk-")
                || t.starts_with("ghp_")
                || t.starts_with("github_pat_")
                || t.starts_with("AKIA")
                || t.starts_with("xoxb-")
                || t.starts_with("xoxp-"))
        {
            return true;
        }
        // JWT: tiga segmen base64url dipisah titik.
        let parts: Vec<&str> = t.split('.').collect();
        if parts.len() == 3
            && parts.iter().all(|part| {
                part.len() >= 8
                    && part
                        .chars()
                        .all(|c| c.is_ascii_alphanumeric() || c == '-' || c == '_')
            })
            && t.len() >= 40
        {
            return true;
        }
        // Rentetan panjang campuran huruf+angka tanpa spasi
        // menyerupai kunci acak, bukan kata bahasa biasa.
        if t.len() >= 32
            && t.chars()
                .all(|c| c.is_ascii_alphanumeric() || "_-+/=.".contains(c))
            && t.chars().any(|c| c.is_ascii_digit())
            && t.chars().any(|c| c.is_ascii_alphabetic())
        {
            return true;
        }
    }
    false
}

fn check_text(text: &str) -> Result<String, SemanticError> {
    let trimmed = text.trim();
    if trimmed.is_empty() || trimmed.len() > MAX_TEXT_BYTES {
        return Err(SemanticError::InvalidText);
    }
    if contains_secret(trimmed) {
        return Err(SemanticError::SecretRefused);
    }
    Ok(trimmed.to_string())
}

/// Tingkat memori gaya Letta.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum Tier {
    Core,
    Recall,
    Archival,
}

impl Tier {
    pub fn label(&self) -> &'static str {
        match self {
            Tier::Core => "core",
            Tier::Recall => "recall",
            Tier::Archival => "archival",
        }
    }
    /// Dorongan skor kecil: Core memang yang paling relevan
    /// secara bawaan, Archival harus menang lewat isi.
    fn score_boost(&self) -> f64 {
        match self {
            Tier::Core => 0.05,
            Tier::Recall => 0.0,
            Tier::Archival => -0.03,
        }
    }
}

/// Operasi memori gaya Mem0.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MemoryOp {
    Add,
    Update,
    Delete,
    Noop,
}

impl MemoryOp {
    pub fn label(&self) -> &'static str {
        match self {
            MemoryOp::Add => "ADD",
            MemoryOp::Update => "UPDATE",
            MemoryOp::Delete => "DELETE",
            MemoryOp::Noop => "NOOP",
        }
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct MemoryItem {
    pub id: u64,
    pub text: String,
    pub tier: Tier,
    pub created_at: i64,
    pub updated_at: i64,
    pub last_access_at: i64,
    pub access_count: u32,
    pub entities: Vec<String>,
    /// Cache vektor hashing teks; dihitung ulang hanya saat
    /// teks berubah (Add/Update), bukan tiap pencarian.
    pub vector: Vec<f64>,
}

/// Hasil pencarian dengan pecahan skor yang bisa diaudit.
#[derive(Debug, Clone, PartialEq)]
pub struct Hit {
    pub id: u64,
    pub text: String,
    pub tier: Tier,
    pub score: f64,
    pub bm25: f64,
    pub cosine: f64,
    pub entity_overlap: f64,
}

/// Laporan satu putaran konsolidasi sleep-time.
#[derive(Debug, Default, Clone, PartialEq, Eq)]
pub struct ConsolidationReport {
    pub duplicates_removed: usize,
    pub promoted_to_core: usize,
    pub demoted_to_recall: usize,
    pub archived: usize,
    pub core_size: usize,
    pub recall_size: usize,
    pub archival_size: usize,
}

const STOPWORDS: &[&str] = &[
    // Kata negasi ("tidak", "bukan", "jangan", "belum") sengaja
    // BUKAN stopword: membuangnya menyamakan fakta dengan
    // kebalikannya.
    "yang", "dan", "di", "ke", "dari", "untuk", "dengan", "adalah", "ini", "itu", "pada", "ada",
    "akan", "saya", "aku", "kamu", "dia", "kami", "kita", "mereka", "juga", "sudah", "atau",
    "karena", "saat", "dalam", "oleh", "sebagai", "bisa", "lebih", "the", "a", "an", "and", "or",
    "of", "to", "in", "is", "are", "was", "were", "for", "with", "on", "at", "by", "it", "this",
    "that", "i", "you", "he", "she", "we", "they",
];

/// Tokenisasi kata: huruf kecil, alfanumerik, stopword dibuang.
pub fn tokenize(text: &str) -> Vec<String> {
    let mut out = Vec::new();
    let mut current = String::new();
    for c in text.chars() {
        if c.is_alphanumeric() {
            current.extend(c.to_lowercase());
        } else if !current.is_empty() {
            out.push(std::mem::take(&mut current));
        }
    }
    if !current.is_empty() {
        out.push(current);
    }
    out.retain(|t| !STOPWORDS.contains(&t.as_str()));
    out
}

/// Ekstraksi entitas lokal sederhana: rangkaian kata berhuruf
/// kapital awal (bukan kata pertama kalimat), angka/tanggal,
/// dan teks di dalam tanda kutip. Deterministik, tanpa model.
pub fn extract_entities(text: &str) -> Vec<String> {
    let mut entities: Vec<String> = Vec::new();
    let push = |e: String, list: &mut Vec<String>| {
        let e = e.trim().to_string();
        if e.len() >= 2 && !list.iter().any(|x| x.eq_ignore_ascii_case(&e)) {
            list.push(e);
        }
    };
    // Teks dalam tanda kutip.
    let mut in_quote = false;
    let mut quoted = String::new();
    for c in text.chars() {
        if c == '"' {
            if in_quote {
                push(std::mem::take(&mut quoted), &mut entities);
            }
            in_quote = !in_quote;
        } else if in_quote {
            quoted.push(c);
        }
    }
    let words: Vec<&str> = text.split_whitespace().collect();
    let mut run: Vec<String> = Vec::new();
    for (i, raw) in words.iter().enumerate() {
        let word = raw.trim_matches(|c: char| ",.;:()[]\"'".contains(c));
        let capitalized = word.chars().count() >= 3
            && word
                .chars()
                .next()
                .map(|c| c.is_uppercase())
                .unwrap_or(false)
            && word.chars().any(|c| c.is_lowercase());
        let all_caps = word.len() >= 2
            && word.chars().any(|c| c.is_alphabetic())
            && word
                .chars()
                .filter(|c| c.is_alphabetic())
                .all(|c| c.is_uppercase());
        let numeric = word.chars().any(|c| c.is_ascii_digit())
            && word
                .chars()
                .all(|c| c.is_ascii_digit() || ".,:/-".contains(c));
        if numeric {
            if !run.is_empty() {
                push(run.join(" "), &mut entities);
                run.clear();
            }
            push(word.to_string(), &mut entities);
        } else if all_caps
            || (capitalized
                && (i > 0
                    || words.get(i + 1).is_some_and(|next| {
                        next.trim_matches(|c: char| ",.;:()[]\"'".contains(c))
                            .chars()
                            .next()
                            .map(|c| c.is_uppercase())
                            .unwrap_or(false)
                    })))
        {
            run.push(word.to_string());
        } else if !run.is_empty() {
            push(run.join(" "), &mut entities);
            run.clear();
        }
    }
    if !run.is_empty() {
        push(run.join(" "), &mut entities);
    }
    entities
}

fn fnv1a(bytes: &[u8]) -> u64 {
    let mut hash: u64 = 0xcbf2_9ce4_8422_2325;
    for &b in bytes {
        hash ^= b as u64;
        hash = hash.wrapping_mul(0x0000_0100_0000_01b3);
    }
    hash
}

/// Vektor hashing: kata utuh + karakter 3-gram per kata,
/// bertanda dari bit hash, dinormalisasi L2. Deterministik
/// lintas proses dan mesin (tanpa benih acak).
pub fn hash_vector(text: &str) -> Vec<f64> {
    let mut vec = vec![0.0f64; HASH_DIM];
    let add = |feature: &str, weight: f64, vec: &mut Vec<f64>| {
        let h = fnv1a(feature.as_bytes());
        let idx = (h % HASH_DIM as u64) as usize;
        let sign = if (h >> 63) == 0 { 1.0 } else { -1.0 };
        vec[idx] += sign * weight;
    };
    for token in tokenize(text) {
        add(&token, 1.0, &mut vec);
        let padded = format!("#{token}#");
        let chars: Vec<char> = padded.chars().collect();
        for window in chars.windows(3) {
            let gram: String = window.iter().collect();
            add(&gram, 0.5, &mut vec);
        }
    }
    let norm: f64 = vec.iter().map(|v| v * v).sum::<f64>().sqrt();
    if norm > 0.0 {
        for v in &mut vec {
            *v /= norm;
        }
    }
    vec
}

/// Token berangka adalah identitas (nomor sesi, penanda, tahun):
/// dua fakta yang berbeda di token berangka bukan duplikat,
/// seberapa pun mirip sisa teksnya.
fn digit_tokens(text: &str) -> Vec<String> {
    let mut out: Vec<String> = tokenize(text)
        .into_iter()
        .filter(|t| t.chars().any(|c| c.is_ascii_digit()))
        .collect();
    out.sort();
    out.dedup();
    out
}

/// Token negasi adalah identitas juga: fakta dan kebalikannya
/// tidak boleh dilebur sebagai duplikat/update.
fn negation_tokens(text: &str) -> Vec<String> {
    let mut out: Vec<String> = tokenize(text)
        .into_iter()
        .filter(|t| matches!(t.as_str(), "tidak" | "bukan" | "jangan" | "belum" | "tanpa"))
        .collect();
    out.sort();
    out.dedup();
    out
}

pub fn cosine(a: &[f64], b: &[f64]) -> f64 {
    let dot: f64 = a.iter().zip(b.iter()).map(|(x, y)| x * y).sum();
    if dot.is_nan() {
        0.0
    } else {
        dot.clamp(-1.0, 1.0)
    }
}

/// Estimasi token kasar (karakter/4) untuk anggaran konteks.
/// Angka pembanding yang jujur untuk benchmark, bukan tokenizer
/// model tertentu.
pub fn estimate_tokens(text: &str) -> usize {
    text.chars().count().div_ceil(4)
}

// ------------------------------------------------------------------
// Kunci cache intent+entitas persis.
//
// Akar jawaban basi antarpertanyaan berurutan: contoh/cache
// semantik mencocokkan bingkai pertanyaan yang mirip
// ("ibu kota ... apa", "... terbesar di Indonesia apa",
// "besok bahasa Inggrisnya apa") lalu mengembalikan jawaban
// entitas sebelumnya (Tokyo untuk Australia, sungai Kapuas
// untuk gunung tertinggi, tomorrow untuk kemarin/past tense).
// Kemiripan bingkai bukan kesamaan subjek. Karena itu
// pertanyaan yang intentnya jelas (pengetahuan/hitung/bahasa,
// termasuk pola ibu kota/mata uang/terbesar/berasal daerah)
// hanya boleh dijawab contoh/cache yang intent DAN token
// subjek/entitasnya persis sama, dengan ambang kemiripan dan
// margin yang ketat. Entitas beda = bukan cache hit: jalur
// deterministik subjeknya sendiri atau guru yang menilai,
// tidak pernah jawaban lama.
// ------------------------------------------------------------------

/// Ambang kemiripan contoh untuk pertanyaan intent jelas.
pub const AMBANG_CONTOH_PERTANYAAN: f64 = 0.85;
/// Margin top1-top2 contoh untuk pertanyaan intent jelas.
pub const MARGIN_CONTOH_PERTANYAAN: f64 = 0.15;
/// Ambang kemiripan contoh perintah (bukan pertanyaan jelas).
pub const AMBANG_CONTOH_PERINTAH: f64 = 0.65;
/// Margin top1-top2 contoh perintah.
pub const MARGIN_CONTOH_PERINTAH: f64 = 0.10;

fn token_mentah_cache(teks: &str) -> Vec<String> {
    let mut tokens: Vec<String> = Vec::new();
    let mut kini = String::new();
    for c in teks.chars() {
        if c.is_alphanumeric() {
            kini.extend(c.to_lowercase());
        } else if !kini.is_empty() {
            tokens.push(std::mem::take(&mut kini));
        }
    }
    if !kini.is_empty() {
        tokens.push(kini);
    }
    // Frasa tanggal relatif dan bentuk rapat dinormalkan jadi
    // satu token subjek: kemarin/yesterday, hari ini/today,
    // besok/tomorrow adalah subjek berbeda yang tidak boleh
    // tertukar oleh kemiripan bingkai.
    let mut out: Vec<String> = Vec::new();
    let mut i = 0;
    while i < tokens.len() {
        let sisa = &tokens[i..];
        let (token, lompat): (String, usize) = if sisa.starts_with(&[
            "the".to_string(),
            "day".to_string(),
            "after".to_string(),
            "tomorrow".to_string(),
        ]) {
            ("lusa".to_string(), 4)
        } else if sisa.starts_with(&["hari".to_string(), "ini".to_string()]) {
            ("hari_ini".to_string(), 2)
        } else if sisa.starts_with(&["tadi".to_string(), "malam".to_string()])
            || sisa.starts_with(&["last".to_string(), "night".to_string()])
        {
            ("tadi_malam".to_string(), 2)
        } else {
            let t = match tokens[i].as_str() {
                "yesterday" => "kemarin",
                "today" => "hari_ini",
                "tomorrow" => "besok",
                "inggrisnya" => "inggris",
                "indonesianya" => "indonesia",
                "matauang" => "matauang",
                lain => lain,
            };
            (t.to_string(), 1)
        };
        out.push(token);
        i += lompat;
    }
    out
}

/// Kunci cache (intent, token subjek/entitas terurut) untuk
/// pertanyaan yang intentnya jelas. `None` berarti kalimat
/// ini bukan pertanyaan pengetahuan/hitung/bahasa yang jelas
/// (mis. perintah laptop), jadi penjaga entitas tidak
/// menghalangi parafrase perintah yang subjeknya sama.
///
/// Entitas adalah token isi sesudah bingkai intent dan kata
/// tanya dibuang: "ibu kota Korea Selatan apa" ->
/// ("ibu_kota", ["korea", "selatan"]), "suku terbesar di
/// Indonesia" -> ("superlative:terbesar", ["indonesia",
/// "suku"]), "past tense dari go" -> ("terjemahan", ["go"]).
pub fn kunci_intent_entitas(teks: &str) -> Option<(String, Vec<String>)> {
    let tokens = token_mentah_cache(teks);
    if tokens.is_empty() {
        return None;
    }
    let ada = |k: &str| tokens.iter().any(|t| t == k);
    let berurutan = |a: &str, b: &str| tokens.windows(2).any(|w| w[0] == a && w[1] == b);
    let ada_angka = tokens.iter().any(|t| t.chars().any(|c| c.is_ascii_digit()));
    let operator = [
        "tambah",
        "kurang",
        "kali",
        "bagi",
        "akar",
        "kuadrat",
        "persen",
        "rata",
        "pangkat",
        "faktorial",
    ]
    .iter()
    .any(|k| ada(k));
    let superlatif = tokens
        .iter()
        .find(|t| {
            // Token superlatif adalah bagian intent, bukan entitas.
            matches!(
                t.as_str(),
                "terbesar"
                    | "terkecil"
                    | "tertinggi"
                    | "terpanjang"
                    | "terluas"
                    | "terdekat"
                    | "terjauh"
                    | "tercepat"
                    | "terlambat"
                    | "terbanyak"
                    | "tersedikit"
                    | "terberat"
                    | "teringan"
                    | "terdalam"
                    | "terpanas"
                    | "terdingin"
            )
        })
        .cloned();
    let kata_tanya = [
        "apa",
        "siapa",
        "kapan",
        "mana",
        "berapa",
        "bagaimana",
        "gimana",
        "mengapa",
        "kenapa",
        "apakah",
    ]
    .iter()
    .any(|k| ada(k))
        || teks.trim_end().ends_with('?');

    let (intent, bingkai): (String, &[&str]) =
        if ada("ibukota") || berurutan("ibu", "kota") || ada("capital") {
            (
                "ibu_kota".to_string(),
                &[
                    "ibu", "kota", "ibukota", "capital", "of", "negara", "provinsi",
                ],
            )
        } else if berurutan("mata", "uang") || ada("matauang") || ada("currency") {
            (
                "mata_uang".to_string(),
                &["mata", "uang", "matauang", "currency", "negara"],
            )
        } else if ada("berasal") || berurutan("asal", "daerah") || (ada("daerah") && ada("mana")) {
            ("berasal_daerah".to_string(), &["berasal", "asal", "daerah"])
        } else if (ada("bahasa") && (ada("resmi") || ada("nasional"))) && kata_tanya {
            (
                "bahasa_negara".to_string(),
                &["bahasa", "resmi", "nasional", "negara"],
            )
        } else if berurutan("past", "tense")
            || ada("terjemahkan")
            || ada("terjemahan")
            || ada("translate")
            || ada("artinya")
            || (ada("bahasa") && (ada("inggris") || ada("indonesia")))
        {
            (
                "terjemahan".to_string(),
                &[
                    "bahasa",
                    "inggris",
                    "indonesia",
                    "terjemahkan",
                    "terjemahan",
                    "translate",
                    "artinya",
                    "arti",
                    "kata",
                    "past",
                    "tense",
                    "dalam",
                ],
            )
        } else if let Some(s) = &superlatif {
            (format!("superlative:{s}"), &[])
        } else if ada("paling") && kata_tanya {
            ("superlative:paling".to_string(), &["paling"])
        } else if (ada("berapa") || operator) && (ada_angka || operator) {
            ("hitung".to_string(), &["hitung", "hasil"])
        } else if kata_tanya || ada("jelaskan") || ada("ceritakan") || ada("sebutkan") {
            ("pengetahuan".to_string(), &[])
        } else {
            return None;
        };

    const KATA_TANYA_DAN_ISI: &[&str] = &[
        "apa",
        "siapa",
        "kapan",
        "mana",
        "berapa",
        "bagaimana",
        "gimana",
        "mengapa",
        "kenapa",
        "apakah",
        "yang",
        "di",
        "dari",
        "ke",
        "dan",
        "atau",
        "itu",
        "adalah",
        "tolong",
        "dong",
        "ya",
        "sih",
        "bos",
        "semar",
        "jelaskan",
        "ceritakan",
        "sebutkan",
        "untuk",
        "dengan",
        "pada",
        "oleh",
        "sebagai",
        "ada",
    ];
    let mut entitas: Vec<String> = tokens
        .into_iter()
        .filter(|t| {
            !KATA_TANYA_DAN_ISI.contains(&t.as_str())
                && !bingkai.contains(&t.as_str())
                && Some(t.as_str()) != superlatif.as_deref()
        })
        .collect();
    entitas.sort();
    entitas.dedup();
    Some((intent, entitas))
}

/// Apakah teks pola entitas yang jelas (ibu kota, mata uang,
/// terbesar/superlatif, berasal daerah, terjemahan, bahasa
/// negara): pertanyaan seperti ini tidak boleh berubah jadi
/// perintah eksekusi oleh contoh/klasifikasi longgar.
pub fn pola_entitas_jelas(teks: &str) -> bool {
    kunci_intent_entitas(teks)
        .is_some_and(|(intent, _)| intent != "pengetahuan" && intent != "hitung")
}

/// Dua teks sama persis intent+entitasnya (dan entitasnya
/// tidak kosong, supaya pertanyaan tanpa subjek tidak pernah
/// dianggap cache hit).
pub fn cache_intent_entitas_sama(a: &str, b: &str) -> bool {
    match (kunci_intent_entitas(a), kunci_intent_entitas(b)) {
        (Some(x), Some(y)) => x == y && !x.1.is_empty(),
        _ => false,
    }
}

/// Salah satu sisi pertanyaan intent jelas tetapi intent atau
/// entitasnya berbeda: contoh/cache sisi lain adalah jawaban
/// basi untuk subjek ini dan wajib ditolak.
pub fn cache_beda_intent_entitas(a: &str, b: &str) -> bool {
    (kunci_intent_entitas(a).is_some() || kunci_intent_entitas(b).is_some())
        && !cache_intent_entitas_sama(a, b)
}

/// Gerbang contoh distilasi/semantik: pertanyaan intent jelas
/// hanya lolos bila intent+entitas persis sama dan
/// kemiripan serta marginnya ketat; perintah biasa
/// ambangnya tetap ketat (0,65/0,10), bukan longgar
/// 0,5/0,05 yang mengulang jawaban pertanyaan sebelumnya.
pub fn contoh_cache_boleh(pertanyaan: &str, kunci_contoh: &str, skor: f64, margin: f64) -> bool {
    if kunci_intent_entitas(pertanyaan).is_some() || kunci_intent_entitas(kunci_contoh).is_some() {
        cache_intent_entitas_sama(pertanyaan, kunci_contoh)
            && skor >= AMBANG_CONTOH_PERTANYAAN
            && margin >= MARGIN_CONTOH_PERTANYAAN
    } else {
        skor >= AMBANG_CONTOH_PERINTAH && margin >= MARGIN_CONTOH_PERINTAH
    }
}

#[derive(Debug, Default)]
pub struct SemanticStore {
    items: Vec<MemoryItem>,
    next_id: u64,
}

impl SemanticStore {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn items(&self) -> &[MemoryItem] {
        &self.items
    }

    pub fn len(&self) -> usize {
        self.items.len()
    }

    pub fn is_empty(&self) -> bool {
        self.items.is_empty()
    }

    pub fn tier_len(&self, tier: Tier) -> usize {
        self.items.iter().filter(|i| i.tier == tier).count()
    }

    /// Pulihkan entri dari snapshot persisten. Teks divalidasi
    /// ulang (rahasia ditolak), id unik bukan nol, entitas dan
    /// vektor dihitung ulang dari teks (tidak dipercaya dari
    /// disk); snapshot tidak lolos ditolak utuh.
    pub fn restore(&mut self, items: Vec<MemoryItem>) -> Result<(), SemanticError> {
        if items.len() > MAX_ITEMS {
            return Err(SemanticError::StoreFull);
        }
        let mut ids = std::collections::BTreeSet::new();
        let mut restored = Vec::with_capacity(items.len());
        for item in items {
            if item.id == 0 || !ids.insert(item.id) {
                return Err(SemanticError::InvalidText);
            }
            let text = check_text(&item.text)?;
            restored.push(MemoryItem {
                entities: extract_entities(&text),
                vector: hash_vector(&text),
                text,
                ..item
            });
        }
        self.next_id = ids.into_iter().max().unwrap_or(0).max(self.next_id);
        self.items = restored;
        Ok(())
    }

    /// Masukkan fakta lewat keputusan operasi Mem0.
    ///
    /// - Duplikat dekat (cosine hashing >= [`DUPLICATE_COSINE`]
    ///   atau teks ternormalisasi sama) -> `Noop`, entri lama
    ///   disentuh aksesnya.
    /// - Fakta mirip tentang entitas yang sama -> `Update`:
    ///   teks entri lama diganti, id dan waktu buat dipertahankan.
    /// - Selain itu -> `Add` ke tingkat yang diminta.
    pub fn upsert(
        &mut self,
        text: &str,
        tier: Tier,
        at: i64,
    ) -> Result<(MemoryOp, u64), SemanticError> {
        let text = check_text(text)?;
        let vector = hash_vector(&text);
        let entities = extract_entities(&text);
        let normalized = tokenize(&text).join(" ");

        // Duplikat persis dicari di SEMUA entri, bukan hanya yang
        // cosine-nya tertinggi: entri lain yang lebih mirip tetapi
        // beda identitas tidak boleh menyembunyikan duplikat sejati.
        // Teks yang seluruhnya stopword (normalized kosong) hanya
        // duplikat bila teks mentahnya sama persis.
        for idx in 0..self.items.len() {
            let same_text = if normalized.is_empty() {
                self.items[idx].text.eq_ignore_ascii_case(&text)
            } else {
                tokenize(&self.items[idx].text).join(" ") == normalized
            };
            if same_text {
                let item = &mut self.items[idx];
                item.last_access_at = item.last_access_at.max(at);
                item.access_count = item.access_count.saturating_add(1);
                return Ok((MemoryOp::Noop, item.id));
            }
        }

        let mut best: Option<(usize, f64)> = None;
        for (idx, item) in self.items.iter().enumerate() {
            let sim = cosine(&vector, &item.vector);
            if best.is_none_or(|(_, s)| sim > s) {
                best = Some((idx, sim));
            }
        }

        if let Some((idx, sim)) = best {
            let same_identity = digit_tokens(&self.items[idx].text) == digit_tokens(&text)
                && negation_tokens(&self.items[idx].text) == negation_tokens(&text);
            if sim >= DUPLICATE_COSINE && same_identity {
                let item = &mut self.items[idx];
                item.last_access_at = item.last_access_at.max(at);
                item.access_count = item.access_count.saturating_add(1);
                return Ok((MemoryOp::Noop, item.id));
            }
            // Update hanya bila entitas bersama adalah subjek
            // fakta (cakupan tokennya besar), bukan sekadar
            // tempat/waktu yang kebetulan sama pada dua fakta
            // berbeda bertemplat mirip.
            let shared_entity_tokens: usize = entities
                .iter()
                .filter(|e| {
                    self.items[idx]
                        .entities
                        .iter()
                        .any(|x| x.eq_ignore_ascii_case(e))
                })
                .map(|e| e.split_whitespace().count())
                .sum();
            let min_tokens = tokenize(&text)
                .len()
                .min(tokenize(&self.items[idx].text).len())
                .max(1);
            let subject_coverage = shared_entity_tokens as f64 / min_tokens as f64;
            if subject_coverage >= 0.34 && sim >= UPDATE_COSINE && same_identity {
                let item = &mut self.items[idx];
                item.text = text;
                item.entities = entities;
                item.vector = vector;
                item.updated_at = item.updated_at.max(at);
                item.last_access_at = item.last_access_at.max(at);
                item.access_count = item.access_count.saturating_add(1);
                return Ok((MemoryOp::Update, item.id));
            }
        }

        if self.items.len() >= MAX_ITEMS {
            return Err(SemanticError::StoreFull);
        }
        self.next_id = self.next_id.saturating_add(1);
        let id = self.next_id;
        self.items.push(MemoryItem {
            id,
            text,
            tier,
            created_at: at,
            updated_at: at,
            last_access_at: at,
            access_count: 0,
            entities,
            vector,
        });
        Ok((MemoryOp::Add, id))
    }

    /// Hapus entri berdasarkan id. `Delete` bila ada, `Noop`
    /// bila tidak ada — menghapus dua kali bukan kesalahan.
    pub fn delete(&mut self, id: u64) -> MemoryOp {
        let before = self.items.len();
        self.items.retain(|i| i.id != id);
        if self.items.len() < before {
            MemoryOp::Delete
        } else {
            MemoryOp::Noop
        }
    }

    /// Hapus semua entri yang cocok predikat; mengembalikan
    /// jumlah terhapus. Dipakai saat pemilik melupakan memori:
    /// cermin semantik tidak boleh hidup lebih lama dari aslinya.
    pub fn delete_where<F: Fn(&MemoryItem) -> bool>(&mut self, pred: F) -> usize {
        let before = self.items.len();
        self.items.retain(|item| !pred(item));
        before - self.items.len()
    }

    /// Kosongkan seluruh cermin (hapus menyeluruh pemilik).
    /// `next_id` tetap monoton supaya id lama tidak dipakai ulang.
    pub fn clear(&mut self) {
        self.items.clear();
    }

    /// Cari `k` entri teratas untuk kueri, hanya dari entri yang
    /// sudah tercatat pada `as_of` (anti kebocoran waktu).
    /// Skor = 0,55*BM25 ternormalisasi + 0,35*cosine hashing
    /// + 0,10*tumpang-tindih entitas + dorongan tingkat.
    ///
    /// Entri yang terambil dicatat aksesnya pada `as_of`.
    pub fn search(&mut self, query: &str, k: usize, as_of: i64) -> Vec<Hit> {
        let query_tokens = tokenize(query);
        if query_tokens.is_empty() || k == 0 {
            return Vec::new();
        }
        let query_vector = hash_vector(query);
        let query_entities = extract_entities(query);

        // Statistik BM25 atas korpus yang terlihat pada as_of.
        // Anti bocor waktu penuh: entri yang teksnya diganti
        // sesudah as_of tidak terlihat sama sekali pada as_of itu
        // (versi lamanya tidak disimpan, jadi jujur disembunyikan
        // daripada menampilkan teks masa depan).
        let visible: Vec<usize> = self
            .items
            .iter()
            .enumerate()
            .filter(|(_, item)| item.created_at <= as_of && item.updated_at <= as_of)
            .map(|(idx, _)| idx)
            .collect();
        if visible.is_empty() {
            return Vec::new();
        }
        let doc_tokens: BTreeMap<usize, Vec<String>> = visible
            .iter()
            .map(|&idx| (idx, tokenize(&self.items[idx].text)))
            .collect();
        let n = visible.len() as f64;
        let avg_len = doc_tokens.values().map(|t| t.len()).sum::<usize>() as f64 / n;
        let mut doc_freq: BTreeMap<&str, usize> = BTreeMap::new();
        for tokens in doc_tokens.values() {
            let mut seen: Vec<&str> = Vec::new();
            for token in tokens {
                if !seen.contains(&token.as_str()) {
                    seen.push(token.as_str());
                    *doc_freq.entry(token.as_str()).or_insert(0) += 1;
                }
            }
        }
        const K1: f64 = 1.5;
        const B: f64 = 0.75;

        let mut scored: Vec<(usize, Hit)> = Vec::new();
        let mut max_bm25 = 0.0f64;
        let mut raw: Vec<(usize, f64, f64, f64)> = Vec::new();
        // Kunci cache intent+entitas: kueri pola entitas jelas
        // (ibu kota/mata uang/terbesar/berasal/terjemahan)
        // tidak boleh mengambil entri contoh entitas lain
        // hanya karena bingkainya mirip. Kunci entri adalah
        // bagian sebelum ':' (format "contoh <kunci>: ...").
        let kunci_kueri = kunci_intent_entitas(query);
        for &idx in &visible {
            if let Some(kunci) = &kunci_kueri {
                let kepala = self.items[idx]
                    .text
                    .split(':')
                    .next()
                    .unwrap_or_default()
                    .trim();
                let kepala = kepala.strip_prefix("contoh ").unwrap_or(kepala);
                if let Some(kunci_entri) = kunci_intent_entitas(kepala) {
                    if &kunci_entri != kunci {
                        continue;
                    }
                }
            }
            let tokens = &doc_tokens[&idx];
            let doc_len = tokens.len().max(1) as f64;
            let mut bm25 = 0.0f64;
            for qt in &query_tokens {
                let df = *doc_freq.get(qt.as_str()).unwrap_or(&0) as f64;
                if df == 0.0 {
                    continue;
                }
                let tf = tokens.iter().filter(|t| *t == qt).count() as f64;
                if tf == 0.0 {
                    continue;
                }
                let idf = ((n - df + 0.5) / (df + 0.5) + 1.0).ln();
                bm25 += idf * (tf * (K1 + 1.0))
                    / (tf + K1 * (1.0 - B + B * doc_len / avg_len.max(1.0)));
            }
            let cos = cosine(&query_vector, &self.items[idx].vector);
            let entity_overlap = if query_entities.is_empty() {
                0.0
            } else {
                let matched = query_entities
                    .iter()
                    .filter(|e| {
                        self.items[idx]
                            .entities
                            .iter()
                            .any(|x| x.eq_ignore_ascii_case(e))
                    })
                    .count();
                matched as f64 / query_entities.len() as f64
            };
            if bm25 > max_bm25 {
                max_bm25 = bm25;
            }
            raw.push((idx, bm25, cos, entity_overlap));
        }
        for (idx, bm25, cos, entity_overlap) in raw {
            let bm25_norm = if max_bm25 > 0.0 { bm25 / max_bm25 } else { 0.0 };
            let item = &self.items[idx];
            let score = 0.55 * bm25_norm
                + 0.35 * cos.max(0.0)
                + 0.10 * entity_overlap
                + item.tier.score_boost();
            // Dorongan tingkat saja bukan relevansi: hit wajib
            // punya sinyal isi (BM25, cosine cukup, atau entitas).
            let has_signal = bm25 > 0.0 || cos >= 0.25 || entity_overlap > 0.0;
            if has_signal && score > 0.0 {
                scored.push((
                    idx,
                    Hit {
                        id: item.id,
                        text: item.text.clone(),
                        tier: item.tier,
                        score,
                        bm25,
                        cosine: cos,
                        entity_overlap,
                    },
                ));
            }
        }
        scored.sort_by(|a, b| {
            b.1.score
                .partial_cmp(&a.1.score)
                .unwrap_or(std::cmp::Ordering::Equal)
                .then(a.1.id.cmp(&b.1.id))
        });
        scored.truncate(k);
        for (idx, _) in &scored {
            self.items[*idx].access_count = self.items[*idx].access_count.saturating_add(1);
            // Kueri as_of masa lalu tidak memundurkan cap akses.
            self.items[*idx].last_access_at = self.items[*idx].last_access_at.max(as_of);
        }
        scored.into_iter().map(|(_, hit)| hit).collect()
    }

    /// Konsolidasi sleep-time pada waktu `now`:
    /// 1. buang duplikat dekat (simpan yang aksesnya terbanyak,
    ///    lalu tertua);
    /// 2. Recall sering diakses naik ke Core;
    /// 3. Core basi turun ke Recall;
    /// 4. Recall tua tanpa akses turun ke Archival;
    /// 5. Core dipangkas ke [`CORE_CAPACITY`] (akses terbanyak,
    ///    lalu terakhir diakses) — sisanya turun ke Recall.
    pub fn consolidate(&mut self, now: i64) -> ConsolidationReport {
        let mut report = ConsolidationReport::default();

        // 1. Dedupe.
        let mut keep: Vec<bool> = vec![true; self.items.len()];
        for i in 0..self.items.len() {
            if !keep[i] {
                continue;
            }
            let vi = self.items[i].vector.clone();
            for j in (i + 1)..self.items.len() {
                if !keep[j] {
                    continue;
                }
                let sim = cosine(&vi, &self.items[j].vector);
                if sim >= CONSOLIDATE_DEDUPE_COSINE
                    && digit_tokens(&self.items[i].text) == digit_tokens(&self.items[j].text)
                    && negation_tokens(&self.items[i].text) == negation_tokens(&self.items[j].text)
                {
                    let drop_j = (
                        self.items[j].access_count,
                        std::cmp::Reverse(self.items[j].created_at),
                    ) <= (
                        self.items[i].access_count,
                        std::cmp::Reverse(self.items[i].created_at),
                    );
                    if drop_j {
                        keep[j] = false;
                    } else {
                        keep[i] = false;
                        break;
                    }
                    report.duplicates_removed += 1;
                }
            }
        }
        let mut idx = 0;
        self.items.retain(|_| {
            let k = keep[idx];
            idx += 1;
            k
        });

        // 2-4. Perpindahan tingkat berdasarkan akses dan umur.
        for item in &mut self.items {
            let idle_days = now.saturating_sub(item.last_access_at) / DAY;
            match item.tier {
                Tier::Recall if item.access_count >= PROMOTE_MIN_ACCESSES => {
                    item.tier = Tier::Core;
                    report.promoted_to_core += 1;
                }
                Tier::Core if idle_days > CORE_STALE_DAYS => {
                    item.tier = Tier::Recall;
                    report.demoted_to_recall += 1;
                }
                Tier::Recall if item.access_count == 0 && idle_days > RECALL_ARCHIVE_DAYS => {
                    item.tier = Tier::Archival;
                    report.archived += 1;
                }
                _ => {}
            }
        }

        // 5. Pangkas Core.
        let core_count = self.tier_len(Tier::Core);
        if core_count > CORE_CAPACITY {
            let mut core_idx: Vec<usize> = self
                .items
                .iter()
                .enumerate()
                .filter(|(_, i)| i.tier == Tier::Core)
                .map(|(idx, _)| idx)
                .collect();
            core_idx.sort_by(|&a, &b| {
                self.items[b]
                    .access_count
                    .cmp(&self.items[a].access_count)
                    .then(
                        self.items[b]
                            .last_access_at
                            .cmp(&self.items[a].last_access_at),
                    )
                    .then(self.items[a].id.cmp(&self.items[b].id))
            });
            for &idx in core_idx.iter().skip(CORE_CAPACITY) {
                self.items[idx].tier = Tier::Recall;
                report.demoted_to_recall += 1;
            }
        }

        report.core_size = self.tier_len(Tier::Core);
        report.recall_size = self.tier_len(Tier::Recall);
        report.archival_size = self.tier_len(Tier::Archival);
        report
    }

    /// Token bila seluruh memori dituang ke konteks (baseline).
    pub fn full_dump_tokens(&self) -> usize {
        self.items
            .iter()
            .map(|i| estimate_tokens(&i.text))
            .sum::<usize>()
            + self.items.len()
    }

    /// Paket konteks hemat: hasil pencarian teratas yang muat
    /// anggaran token, satu fakta per baris. Mengembalikan
    /// (teks paket, estimasi token paket, id yang terambil).
    pub fn context_pack(
        &mut self,
        query: &str,
        token_budget: usize,
        as_of: i64,
    ) -> (String, usize, Vec<u64>) {
        let hits = self.search(query, 64, as_of);
        let mut lines: Vec<String> = Vec::new();
        let mut ids: Vec<u64> = Vec::new();
        let mut used = 0usize;
        for hit in hits {
            let line = format!("- {}", hit.text);
            let cost = estimate_tokens(&line) + 1;
            if used + cost > token_budget {
                continue;
            }
            used += cost;
            lines.push(line);
            ids.push(hit.id);
        }
        (lines.join("\n"), used, ids)
    }
}
