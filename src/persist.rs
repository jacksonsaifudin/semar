//! Persistensi aman untuk memori learn/semantik ke disk.
//!
//! Modul ini menyimpan snapshot pasangan kunci-nilai teks (isi
//! learn/semantik diserialkan pemanggil menjadi teks) ke satu
//! berkas per jenis toko di dalam direktori yang dipilih
//! pemanggil. Nama berkas **tetap dan internal**
//! ([`StoreKind::file_name`]); tidak ada nama berkas yang pernah
//! berasal dari masukan, sehingga path traversal lewat nama
//! berkas tidak mungkin. Direktori dikanonikalisasi saat dibuka
//! dan berkas target yang berupa symlink ditolak (tidak pernah
//! diikuti).
//!
//! Format berkas teks berversi:
//!
//! ```text
//! SEMAR-PERSIST\t<versi>\t<jenis>\t<jumlah>\t<panjang payload>\t<sha256 hex payload>\n
//! <kunci ter-escape>\t<updated_at detik unix>\t<nilai ter-escape>\n
//! ... (satu baris per rekaman, kunci terurut menaik)
//! ```
//!
//! Checksum SHA-256 (modul [`crate::sha256`]) menutupi seluruh
//! payload; panjang payload, jumlah rekaman, urutan kunci, dan
//! bentuk escape semuanya divalidasi ketat saat muat. Berkas
//! yang rusak, terpotong, berlebih, versi tak dikenal, atau
//! jenisnya tidak cocok **dikarantina** (diganti nama menjadi
//! `<nama>.corrupt-<n>`, pola tetap) dan toko mulai kosong —
//! data rusak tidak pernah ditimpa diam-diam dan tidak pernah
//! dimuat sebagian.
//!
//! Tulis bersifat atomik: tulis ke berkas sementara berpola
//! tetap di direktori yang sama (izin `0600` di Unix), `fsync`,
//! lalu `rename` menimpa target, lalu `fsync` direktori (Unix).
//! Pembaca selalu melihat snapshot lama utuh atau snapshot baru
//! utuh, tidak pernah campuran. Penulis bersamaan bersifat
//! last-writer-wins; tidak ada penguncian antarproses.
//!
//! Rahasia diredaksi **sebelum** simpan: [`PersistStore::put`]
//! meredaksi kunci dan nilai, dan pengkodean snapshot meredaksi
//! ulang salinannya, jadi byte di disk tidak memuat rahasia yang
//! terdeteksi penyaring ([`redact_secrets`]) sekalipun peta di
//! memori somehow memuatnya. Muat juga meredaksi, sehingga
//! berkas buatan tangan yang memuat rahasia tidak menghidupkan
//! kembali rahasia itu ke memori. Penyaring ini konservatif,
//! bukan brankas: rahasia yang disamarkan penuh bisa lolos.
//!
//! [`PersistStore::forget`] menghapus kunci dari memori,
//! menggosok berkas karantina (yang mungkin memuat kunci itu),
//! dan langsung menyimpan snapshot baru ke disk.
//! [`PersistStore::wipe`] menimpa nol (best-effort), menyinkron,
//! lalu menghapus berkas utama, sisa sementara, dan semua
//! karantina jenis itu, lalu mengosongkan memori. Penimpaan nol
//! adalah pengerasan, bukan jaminan forensik: SSD wear-leveling
//! dan salinan sistem berkas di luar kendali modul ini.
//!
//! Batas keras: ukuran berkas, jumlah rekaman, serta panjang
//! kunci/nilai dibatasi konstanta `MAX_*`; berkas melebihi batas
//! dikarantina tanpa dimuat ke memori secara utuh.
//!
//! Modul ini dihubungkan ke WaveState/engine: snapshot dimuat
//! dari sandbox saat start dan disimpan saat learn/semantik
//! berubah; tanpa sandbox keadaan tetap RAM saja.

use std::collections::BTreeMap;
use std::fs::OpenOptions;
use std::io::{Read, Write};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};

/// Versi format berkas saat ini.
pub const FORMAT_VERSION: u32 = 1;
/// Magic baris kepala format.
pub const MAGIC: &str = "SEMAR-PERSIST";
/// Batas keras ukuran berkas snapshot (byte).
pub const MAX_FILE_BYTES: usize = 4 * 1024 * 1024;
/// Batas keras jumlah rekaman per toko.
pub const MAX_RECORDS: usize = 8192;
/// Batas panjang kunci (byte UTF-8).
pub const MAX_KEY_BYTES: usize = 256;
/// Batas panjang nilai (byte UTF-8).
pub const MAX_VALUE_BYTES: usize = 8192;
/// Batas berkas karantina yang dipertahankan per jenis toko;
/// yang tertua dihapus saat karantina baru melewati batas ini.
pub const MAX_QUARANTINE_FILES: usize = 16;
/// Penanda pengganti rahasia yang diredaksi.
pub const REDACTION_MARKER: &str = "[direduksi]";

static TMP_COUNTER: AtomicU64 = AtomicU64::new(0);

/// Jenis toko persisten. Nama berkasnya tetap dan internal:
/// inilah pertahanan anti path traversal modul ini.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum StoreKind {
    Learn,
    Semantic,
}

impl StoreKind {
    /// Nama berkas tetap di dalam direktori toko.
    pub fn file_name(self) -> &'static str {
        match self {
            StoreKind::Learn => "learn.semar",
            StoreKind::Semantic => "semantic.semar",
        }
    }

    /// Label jenis di baris kepala format.
    pub fn label(self) -> &'static str {
        match self {
            StoreKind::Learn => "learn",
            StoreKind::Semantic => "semantic",
        }
    }

    fn from_label(label: &str) -> Option<Self> {
        match label {
            "learn" => Some(StoreKind::Learn),
            "semantic" => Some(StoreKind::Semantic),
            _ => None,
        }
    }
}

/// Satu rekaman snapshot.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Record {
    pub key: String,
    pub value: String,
    /// Detik Unix pembaruan terakhir; disuntik pemanggil.
    pub updated_at: i64,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum PersistError {
    /// Kegagalan I/O (jenis + pesan sistem operasi).
    Io {
        kind: std::io::ErrorKind,
        message: String,
    },
    /// Snapshot/berkas melewati batas ukuran atau jumlah.
    TooLarge(&'static str),
    /// Kunci kosong, terlalu panjang, atau memuat kontrol.
    InvalidKey,
    /// Nilai terlalu panjang atau memuat kontrol terlarang.
    InvalidValue,
    /// Berkas tidak lolos validasi format/checksum.
    Corrupt(String),
    /// Versi format tidak dikenal modul ini.
    UnsupportedVersion(u32),
    /// Berkas milik jenis toko lain.
    KindMismatch {
        expected: StoreKind,
        found: StoreKind,
    },
    /// Berkas target adalah symlink; tidak pernah diikuti.
    SymlinkRefused(PathBuf),
    /// Toko penuh ([`MAX_RECORDS`]).
    StoreFull,
}

impl std::fmt::Display for PersistError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            PersistError::Io { message, .. } => write!(f, "I/O persistensi: {message}"),
            PersistError::TooLarge(what) => write!(f, "persistensi melewati batas: {what}"),
            PersistError::InvalidKey => write!(f, "kunci persistensi tidak sah"),
            PersistError::InvalidValue => write!(f, "nilai persistensi tidak sah"),
            PersistError::Corrupt(why) => write!(f, "berkas persistensi rusak: {why}"),
            PersistError::UnsupportedVersion(v) => {
                write!(f, "versi format persistensi tidak dikenal: {v}")
            }
            PersistError::KindMismatch { expected, found } => write!(
                f,
                "berkas persistensi jenis {} dimuat sebagai {}",
                found.label(),
                expected.label()
            ),
            PersistError::SymlinkRefused(path) => {
                write!(f, "berkas persistensi symlink ditolak: {}", path.display())
            }
            PersistError::StoreFull => write!(f, "toko persistensi penuh"),
        }
    }
}

impl std::error::Error for PersistError {}

impl From<std::io::Error> for PersistError {
    fn from(e: std::io::Error) -> Self {
        PersistError::Io {
            kind: e.kind(),
            message: e.to_string(),
        }
    }
}

/// Hasil [`PersistStore::put`].
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PutOutcome {
    /// Kunci akhir yang tersimpan (sesudah redaksi).
    pub key: String,
    /// True bila kunci/nilai berubah karena redaksi rahasia.
    pub redacted: bool,
    /// True bila kunci yang sama sudah ada sebelumnya.
    pub replaced: bool,
}

/// Hasil muat dari disk.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LoadReport {
    pub records: usize,
    /// True bila berkas belum ada (toko baru).
    pub fresh: bool,
    /// Jalur karantina bila berkas rusak dipindahkan.
    pub quarantined: Option<PathBuf>,
    /// Alasan karantina, bila ada.
    pub quarantine_reason: Option<String>,
}

/// Hasil simpan ke disk.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SaveReport {
    pub bytes: usize,
    pub records: usize,
    /// Rekaman yang kunci/nilainya diredaksi saat pengkodean.
    pub redacted_records: usize,
}

/// Hasil [`PersistStore::forget`].
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ForgetReport {
    /// True bila kunci ada di memori dan dihapus.
    pub removed: bool,
    /// Berkas karantina yang digosok karena mungkin memuat kunci.
    pub quarantines_removed: usize,
}

/// Hasil [`PersistStore::wipe`].
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct WipeReport {
    pub files_removed: usize,
    /// Byte yang ditimpa nol sebelum hapus (best-effort).
    pub bytes_zeroed: u64,
}

// ----------------------------------------------------------------
// Redaksi rahasia
// ----------------------------------------------------------------

/// True bila teks terdeteksi memuat rahasia oleh penyaring.
pub fn contains_secret(text: &str) -> bool {
    redact_inner(text).1
}

/// Redaksi rahasia dari teks; kembalikan teks bersih dan apakah
/// ada yang berubah. Karakter tak terlihat (zero-width, bidi,
/// BOM) selalu dibuang supaya tidak bisa menyamarkan kata kunci.
pub fn redact_secrets(text: &str) -> (String, bool) {
    let (out, _) = redact_inner(text);
    let changed = out != text;
    (out, changed)
}

fn strip_invisible(text: &str) -> String {
    text.chars()
        .filter(|c| {
            !matches!(c, '\u{200b}'..='\u{200f}' | '\u{202a}'..='\u{202e}' | '\u{2060}'..='\u{2064}' | '\u{feff}' | '\u{00ad}')
                && !matches!(c, '\u{0}'..='\u{8}' | '\u{b}' | '\u{c}' | '\u{e}'..='\u{1f}' | '\u{7f}')
        })
        .collect()
}

/// Lindungi segmen identitas terstruktur internal dari
/// redaksi: digest SHA-256 (`skill:<hex64>`, `miss:<hex64>`)
/// dan id numerik zero-padded (`item:<20 digit>`,
/// `episode:<20 digit>`). Keduanya bukan rahasia, dan
/// meredaksinya merusak restore snapshot (kunci langkah tidak
/// lagi cocok dengan skillnya, id item tidak terbaca). Hanya
/// bentuk `pengenal:<segmen>` tanpa spasi yang dilindungi,
/// pengenal yang memuat kata label rahasia (token/key/
/// password/...) tidak pernah dilindungi, dan hash/kartu
/// telanjang di kalimat tetap diredaksi seperti sebelumnya.
fn protect_structured_digests(text: &str) -> (String, Vec<String>) {
    const LABEL_WORDS: &[&str] = &[
        "password",
        "passwd",
        "pass",
        "pwd",
        "token",
        "secret",
        "key",
        "auth",
        "session",
        "cookie",
        "otp",
        "pin",
        "cvv",
        "nik",
        "ktp",
        "rahasia",
        "kredensial",
        "credential",
        "mnemonic",
        "seed",
        "sandi",
        "bearer",
        "signature",
        "passphrase",
        "passcode",
    ];
    if text.contains('\u{e000}') {
        return (text.to_string(), Vec::new());
    }
    let bytes = text.as_bytes();
    let mut out = String::with_capacity(text.len());
    let mut segments: Vec<String> = Vec::new();
    let mut i = 0;
    while i < bytes.len() {
        // Panjang segmen terstruktur sesudah ':' di posisi i.
        let segment_len = if bytes[i] == b':' {
            let rest = &bytes[i + 1..];
            let hex64 = rest.len() >= 64
                && rest[..64]
                    .iter()
                    .all(|b| b.is_ascii_digit() || (b'a'..=b'f').contains(b))
                && (rest.len() == 64
                    || !(rest[64].is_ascii_digit() || (b'a'..=b'f').contains(&rest[64])));
            if hex64 {
                Some(64)
            } else {
                // Id zero-padded: >=8 nol di depan, total 16-20
                // digit, tidak diikuti digit lagi.
                let digits = rest.iter().take_while(|b| b.is_ascii_digit()).count();
                let leading_zeros = rest.iter().take_while(|b| **b == b'0').count();
                if (16..=20).contains(&digits) && leading_zeros >= 8 {
                    Some(digits)
                } else {
                    None
                }
            }
        } else {
            None
        };
        if let Some(segment_len) = segment_len {
            // Pengenal sebelum ':' (huruf/angka/strip/garis bawah).
            let mut start = i;
            while start > 0
                && (bytes[start - 1].is_ascii_alphanumeric()
                    || bytes[start - 1] == b'-'
                    || bytes[start - 1] == b'_')
            {
                start -= 1;
            }
            let prefix = text[start..i].to_ascii_lowercase();
            let boundary_ok = start == 0
                || !(bytes[start - 1].is_ascii_alphanumeric() || bytes[start - 1] == b'_');
            if boundary_ok
                && !prefix.is_empty()
                && prefix.as_bytes()[0].is_ascii_alphabetic()
                && !LABEL_WORDS.iter().any(|w| prefix.contains(w))
            {
                out.push(':');
                segments.push(text[i + 1..i + 1 + segment_len].to_string());
                out.push_str(&format!("\u{e000}{}\u{e001}", segments.len() - 1));
                i += 1 + segment_len;
                continue;
            }
        }
        let ch_len = utf8_len(bytes[i]).min(bytes.len() - i);
        out.push_str(&text[i..i + ch_len]);
        i += ch_len;
    }
    (out, segments)
}

fn restore_structured_digests(text: &str, segments: &[String]) -> String {
    let mut out = text.to_string();
    for (n, segment) in segments.iter().enumerate() {
        out = out.replace(&format!("\u{e000}{n}\u{e001}"), segment);
    }
    out
}

/// Lindungi frasa jinak label-lemah + kata polos di tengah
/// kalimat ("token bucket membatasi...", "secret santa di
/// kantor", "sandi morse dipelajari", "password manager
/// membantu...") dari sapuan routing. Routing dirancang untuk
/// egress bridge dan meredaksi kata sesudah label apa pun;
/// persist menyimpan memori pemilik, jadi frasa jinak yang
/// sama tidak boleh rusak di disk. Label kuat (password/pwd/
/// passphrase/otp/pin/cvv/ktp/nik/mnemonic/seed/rahasia/
/// kredensial) dan nilai berbentuk kredensial tidak pernah
/// dilindungi: pipeline persist di atas sudah menilai mereka,
/// dan routing tetap menangkap sisanya.
fn protect_benign_label_phrases(text: &str) -> (String, Vec<String>) {
    // HANYA frasa kolokasi jinak persis yang dilindungi.
    // Deskriptor kredensial (wifi/key/api/akun/server/bank/
    // manager + nilai) tidak pernah dilindungi: "sandi wifi
    // hunter2" dan "password manager kudaterbang" wajib
    // terlihat routing::redact_sensitive dan teredaksi.
    const BENIGN_PHRASES: &[&str] = &[
        "token bucket",
        "secret santa",
        "sandi morse",
        "sandi pramuka",
        "cookie consent",
        "session timeout",
        "session belajar",
        "cookie resep",
        "authorization flow",
        "password manager membantu",
    ];
    if text.contains('\u{e002}') {
        return (text.to_string(), Vec::new());
    }
    let lower = text.to_ascii_lowercase();
    let mut out = String::with_capacity(text.len());
    let mut phrases: Vec<String> = Vec::new();
    let mut i = 0usize;
    while i < text.len() {
        let boundary_left = i == 0 || !text.as_bytes()[i - 1].is_ascii_alphanumeric();
        let matched = if boundary_left {
            BENIGN_PHRASES.iter().find(|phrase| {
                lower[i..].starts_with(**phrase)
                    && text
                        .as_bytes()
                        .get(i + phrase.len())
                        .is_none_or(|b| !b.is_ascii_alphanumeric())
            })
        } else {
            None
        };
        if let Some(phrase) = matched {
            phrases.push(text[i..i + phrase.len()].to_string());
            out.push_str(&format!("\u{e002}{}\u{e003}", phrases.len() - 1));
            i += phrase.len();
        } else {
            let ch_len = utf8_len(text.as_bytes()[i]).min(text.len() - i);
            out.push_str(&text[i..i + ch_len]);
            i += ch_len;
        }
    }
    (out, phrases)
}

fn restore_benign_label_phrases(text: &str, phrases: &[String]) -> String {
    let mut out = text.to_string();
    for (n, phrase) in phrases.iter().enumerate() {
        out = out.replace(&format!("\u{e002}{n}\u{e003}"), phrase);
    }
    out
}

fn redact_inner(text: &str) -> (String, bool) {
    let mut found = false;
    let stripped = strip_invisible(text);
    let (mut s, digests) = protect_structured_digests(&stripped);
    s = redact_pem(&s, &mut found);
    s = redact_url_credentials(&s, &mut found);
    s = redact_card_numbers(&s, &mut found);
    s = redact_labelled(&s, &mut found);
    s = redact_token_shapes(&s, &mut found);
    // Gabung penyaring routing yang sudah dikeraskan (label
    // majemuk/typo/leet, deskriptor, kartu bertitik dan 15
    // digit Luhn, userinfo URL, PEM) supaya persist tidak
    // pernah lebih lemah dari gerbang bridge, dengan frasa
    // jinak label-lemah dilindungi dari over-redaksi egress.
    let (protected, phrases) = protect_benign_label_phrases(&s);
    let routed = crate::routing::redact_sensitive(&protected);
    if routed != protected {
        found = true;
    }
    s = restore_benign_label_phrases(&routed, &phrases);
    (restore_structured_digests(&s, &digests), found)
}

fn redact_pem(text: &str, found: &mut bool) -> String {
    let lower = text.to_ascii_lowercase();
    let mut out = String::with_capacity(text.len());
    let mut rest = text;
    let mut rest_lower = lower.as_str();
    while let Some(start) = rest_lower.find("-----begin") {
        out.push_str(&rest[..start]);
        let after = &rest[start..];
        let after_lower = &rest_lower[start..];
        let end = match after_lower.find("-----end") {
            Some(e) => match after[e..].find("-----") {
                // Lompat penutup "-----" sesudah label END.
                Some(close) => {
                    let tail = &after[e + close + 5..];
                    e + close + 5 + tail.find("-----").map(|i| i + 5).unwrap_or(0)
                }
                None => after.len(),
            },
            None => after.len(),
        };
        let end = end.min(after.len());
        out.push_str(REDACTION_MARKER);
        *found = true;
        rest = &after[end..];
        rest_lower = &after_lower[end..];
    }
    out.push_str(rest);
    out
}

fn redact_url_credentials(text: &str, found: &mut bool) -> String {
    let mut out = String::with_capacity(text.len());
    let mut rest = text;
    while let Some(pos) = rest.find("://") {
        let authority_start = pos + 3;
        let tail = &rest[authority_start..];
        let authority_len = tail
            .find(|c: char| c == '/' || c == '?' || c == '#' || c.is_whitespace())
            .unwrap_or(tail.len());
        let authority = &tail[..authority_len];
        match (authority.find(':'), authority.rfind('@')) {
            (Some(colon), Some(at)) if colon < at => {
                out.push_str(&rest[..authority_start + colon + 1]);
                out.push_str(REDACTION_MARKER);
                *found = true;
                rest = &tail[at..];
            }
            _ => {
                out.push_str(&rest[..authority_start]);
                rest = tail;
            }
        }
    }
    out.push_str(rest);
    out
}

fn redact_card_numbers(text: &str, found: &mut bool) -> String {
    // Pola dddd<spasi/dash>dddd<...>dddd<...>dddd (kartu).
    let bytes = text.as_bytes();
    let mut out = String::with_capacity(text.len());
    let mut i = 0;
    while i < bytes.len() {
        if bytes[i].is_ascii_digit() {
            if let Some(len) = card_pattern_len(&bytes[i..]) {
                out.push_str(REDACTION_MARKER);
                *found = true;
                i += len;
                continue;
            }
        }
        let ch_len = utf8_len(bytes[i]);
        out.push_str(&text[i..i + ch_len]);
        i += ch_len;
    }
    out
}

fn card_pattern_len(b: &[u8]) -> Option<usize> {
    let mut idx = 0;
    for group in 0..4 {
        if idx + 4 > b.len() || !b[idx..idx + 4].iter().all(|c| c.is_ascii_digit()) {
            return None;
        }
        idx += 4;
        if group < 3 {
            if idx >= b.len() || !(b[idx] == b' ' || b[idx] == b'-' || b[idx] == b'.') {
                return None;
            }
            idx += 1;
        }
    }
    // Jangan potong rentetan digit yang lebih panjang di tengah.
    if idx < b.len() && b[idx].is_ascii_digit() {
        return None;
    }
    Some(idx)
}

fn utf8_len(first: u8) -> usize {
    if first < 0x80 {
        1
    } else if first >> 5 == 0b110 {
        2
    } else if first >> 4 == 0b1110 {
        3
    } else {
        4
    }
}

const LABEL_KEYWORDS: &[&str] = &[
    "seed phrase",
    "kata sandi",
    "kata-sandi",
    "katasandi",
    "password",
    "passwd",
    "private key",
    "api key",
    "api_key",
    "api-key",
    "apikey",
    "authorization",
    "access token",
    "refresh token",
    "secret",
    "token",
    "cookie",
    "session",
    "bearer",
    "sandi",
    "otp",
    "pin",
    "pwd",
    "passphrase",
    "passcode",
    "cvv",
    "mnemonic",
    "rahasia",
    "kredensial",
    "ktp",
    "nik",
];

fn credential_like(word: &str) -> bool {
    let w = word.trim_matches(|c: char| ",.;:()[]{}\"'".contains(c));
    if w.len() >= 4 && w.chars().all(|c| c.is_ascii_digit()) {
        return true;
    }
    if w.len() < 6 {
        return false;
    }
    let digit = w.chars().any(|c| c.is_ascii_digit());
    let upper = w.chars().any(|c| c.is_ascii_uppercase());
    let lower = w.chars().any(|c| c.is_ascii_lowercase());
    let symbol = w
        .chars()
        .any(|c| matches!(c, '_' | '-' | '.' | '/' | '+' | '='));
    digit || (upper && lower) || symbol
}

fn redact_labelled(text: &str, found: &mut bool) -> String {
    let lower = text.to_ascii_lowercase();
    let bytes = text.as_bytes();
    let mut out = String::with_capacity(text.len());
    let mut i = 0;
    while i < text.len() {
        // Cari kata kunci label yang mulai tepat di i dengan
        // batas kata di kiri.
        let boundary = i == 0 || !(bytes[i - 1].is_ascii_alphanumeric() || bytes[i - 1] == b'_');
        let keyword = if boundary {
            LABEL_KEYWORDS
                .iter()
                .find(|k| lower[i..].starts_with(**k))
                .copied()
        } else {
            None
        };
        let Some(keyword) = keyword else {
            let ch_len = utf8_len(bytes[i]).min(text.len() - i);
            out.push_str(&text[i..i + ch_len]);
            i += ch_len;
            continue;
        };
        let after_kw = i + keyword.len();
        // Batas kata di kanan kata kunci (kecuali pemisah label).
        if after_kw < text.len()
            && (bytes[after_kw].is_ascii_alphanumeric() || bytes[after_kw] == b'_')
        {
            out.push_str(&text[i..after_kw]);
            i = after_kw;
            continue;
        }
        // Lewati spasi + kutip penutup label (bentuk JSON
        // `"password": "..."`), lalu pemisah :=, =, :, =>.
        let mut j = after_kw;
        while j < text.len() && (bytes[j] == b' ' || bytes[j] == b'\t') {
            j += 1;
        }
        if j < text.len() && (bytes[j] == b'"' || bytes[j] == b'\'') {
            j += 1;
            while j < text.len() && (bytes[j] == b' ' || bytes[j] == b'\t') {
                j += 1;
            }
        }
        let mut has_separator = false;
        if j < text.len() && (bytes[j] == b':' || bytes[j] == b'=') {
            has_separator = true;
            j += 1;
            if j < text.len() && (bytes[j] == b'=' || bytes[j] == b'>') {
                j += 1;
            }
            while j < text.len() && (bytes[j] == b' ' || bytes[j] == b'\t') {
                j += 1;
            }
        }
        // Kata pengisi "adalah"/"is" sesudah label tanpa pemisah.
        let mut filler = false;
        if !has_separator {
            for word in ["adalah", "is"] {
                if lower[j..].starts_with(word) {
                    let end = j + word.len();
                    if end >= text.len()
                        || !(bytes[end].is_ascii_alphanumeric() || bytes[end] == b'_')
                    {
                        let mut k = end;
                        while k < text.len() && (bytes[k] == b' ' || bytes[k] == b'\t') {
                            k += 1;
                        }
                        if k > end {
                            filler = true;
                            j = k;
                        }
                    }
                    break;
                }
            }
        }
        // Nilai: kutip pembuka opsional. Nilai berkutip boleh
        // multi-kata (password="rahasia besar banget"): seluruh
        // isi kutip adalah nilainya, bukan kata pertama saja.
        // Tanpa kutip penutup, nilai berjalan sampai akhir teks.
        let mut value_start = j;
        let mut quote: Option<u8> = None;
        if value_start < text.len() && (bytes[value_start] == b'"' || bytes[value_start] == b'\'') {
            quote = Some(bytes[value_start]);
            value_start += 1;
        }
        let mut value_end = value_start;
        if let Some(q) = quote {
            while value_end < text.len() && bytes[value_end] != q {
                value_end += 1;
            }
        } else {
            while value_end < text.len()
                && !bytes[value_end].is_ascii_whitespace()
                && !matches!(
                    bytes[value_end],
                    b',' | b';' | b')' | b']' | b'}' | b'"' | b'\''
                )
            {
                value_end += 1;
            }
        }
        let value = &text[value_start..value_end];
        let should_redact = !value.is_empty()
            && value != REDACTION_MARKER
            && (has_separator
                || keyword == "bearer"
                || (filler && value.len() >= 3)
                || credential_like(value));
        if should_redact {
            out.push_str(&text[i..value_start]);
            out.push_str(REDACTION_MARKER);
            *found = true;
            i = value_end;
        } else {
            out.push_str(&text[i..after_kw]);
            i = after_kw;
        }
    }
    out
}

const SECRET_PREFIXES: &[&str] = &[
    "sk_live_",
    "sk_test_",
    "sk-",
    "ghp_",
    "gho_",
    "ghu_",
    "ghs_",
    "ghr_",
    "github_pat_",
    "glpat-",
    "xoxb-",
    "xoxp-",
    "xoxa-",
    "xoxr-",
    "xoxs-",
    "AIza",
    "hf_",
    "r8_",
    "pplx-",
    "AKIA",
    "ASIA",
];

fn token_is_secret(core: &str) -> bool {
    if core.len() < 8 {
        return false;
    }
    if SECRET_PREFIXES.iter().any(|p| core.starts_with(p)) {
        return true;
    }
    // JWT: tiga segmen base64url, kepala mulai eyJ.
    if core.starts_with("eyJ") && core.matches('.').count() == 2 && core.len() >= 30 {
        return true;
    }
    let digit = core.chars().any(|c| c.is_ascii_digit());
    let upper = core.chars().any(|c| c.is_ascii_uppercase());
    let lower = core.chars().any(|c| c.is_ascii_lowercase());
    // Hex panjang (hash/kunci): >=32, campuran digit+huruf hex.
    if core.len() >= 32 && core.chars().all(|c| c.is_ascii_hexdigit()) && digit && (upper || lower)
    {
        return true;
    }
    // Digit telanjang sangat panjang (nomor kartu/akun).
    // 15 digit hanya rahasia bila nomor kartu Luhn-valid
    // (selaras routing::contains_card_number): nomor pesanan
    // 15 digit non-Luhn bukan rahasia dan tidak boleh merusak
    // restore snapshot yang memuatnya.
    if core.len() == 15 && core.chars().all(|c| c.is_ascii_digit()) {
        return crate::routing::contains_card_number(core);
    }
    if core.len() >= 16 && core.chars().all(|c| c.is_ascii_digit()) {
        return true;
    }
    // Token campuran panjang berbentuk kredensial.
    if core.len() >= 24
        && core
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || matches!(c, '_' | '-' | '.' | '/' | '+' | '='))
        && digit
        && (upper || lower)
        && ((upper && lower)
            || core
                .chars()
                .any(|c| matches!(c, '_' | '-' | '.' | '/' | '+' | '='))
            || core.len() >= 32)
    {
        return true;
    }
    false
}

fn redact_token_shapes(text: &str, found: &mut bool) -> String {
    let mut out = String::with_capacity(text.len());
    for chunk in text.split_inclusive(|c: char| c.is_whitespace()) {
        let (body, tail) = match chunk.char_indices().rev().find(|(_, c)| !c.is_whitespace()) {
            Some((idx, c)) => chunk.split_at(idx + c.len_utf8()),
            None => (chunk, ""),
        };
        let core = body.trim_matches(|c: char| ",.;:()[]{}\"'<>|".contains(c));
        if !core.is_empty() && core != REDACTION_MARKER && token_is_secret(core) {
            let start = body.find(core).unwrap_or(0);
            out.push_str(&body[..start]);
            out.push_str(REDACTION_MARKER);
            out.push_str(&body[start + core.len()..]);
            *found = true;
        } else {
            out.push_str(body);
        }
        out.push_str(tail);
    }
    out
}

// ----------------------------------------------------------------
// Pengkodean snapshot (murni, tanpa disk)
// ----------------------------------------------------------------

fn validate_key(key: &str) -> Result<(), PersistError> {
    if key.is_empty() || key.len() > MAX_KEY_BYTES || key.chars().any(|c| c.is_control()) {
        return Err(PersistError::InvalidKey);
    }
    Ok(())
}

fn validate_value(value: &str) -> Result<(), PersistError> {
    if value.len() > MAX_VALUE_BYTES
        || value
            .chars()
            .any(|c| c.is_control() && !matches!(c, '\t' | '\n' | '\r'))
    {
        return Err(PersistError::InvalidValue);
    }
    Ok(())
}

fn escape_field(text: &str, out: &mut String) {
    for c in text.chars() {
        match c {
            '\\' => out.push_str("\\\\"),
            '\t' => out.push_str("\\t"),
            '\n' => out.push_str("\\n"),
            '\r' => out.push_str("\\r"),
            c if c.is_control() => out.push_str(&format!("\\x{:02x}", c as u32)),
            c => out.push(c),
        }
    }
}

fn unescape_field(text: &str) -> Result<String, PersistError> {
    let mut out = String::with_capacity(text.len());
    let mut chars = text.chars();
    while let Some(c) = chars.next() {
        match c {
            '\\' => match chars.next() {
                Some('\\') => out.push('\\'),
                Some('t') => out.push('\t'),
                Some('n') => out.push('\n'),
                Some('r') => out.push('\r'),
                Some('x') => {
                    let h1 = chars.next().and_then(|c| c.to_digit(16));
                    let h2 = chars.next().and_then(|c| c.to_digit(16));
                    match (h1, h2) {
                        (Some(a), Some(b)) => {
                            let byte = (a * 16 + b) as u8;
                            if byte >= 0x80 {
                                return Err(corrupt("escape \\x bukan kontrol ASCII"));
                            }
                            out.push(byte as char);
                        }
                        _ => return Err(corrupt("escape \\x tidak lengkap")),
                    }
                }
                _ => return Err(corrupt("escape tidak dikenal")),
            },
            c if c.is_control() => return Err(corrupt("karakter kontrol mentah di field")),
            c => out.push(c),
        }
    }
    Ok(out)
}

fn corrupt(why: &str) -> PersistError {
    PersistError::Corrupt(why.to_string())
}

struct Encoded {
    bytes: Vec<u8>,
    redacted_records: usize,
}

fn encode_inner(
    kind: StoreKind,
    records: &BTreeMap<String, Record>,
) -> Result<Encoded, PersistError> {
    if records.len() > MAX_RECORDS {
        return Err(PersistError::TooLarge("jumlah rekaman"));
    }
    // Redaksi ulang salinan: byte disk tidak pernah memuat
    // rahasia terdeteksi, apa pun isi peta memori.
    let mut clean: BTreeMap<String, Record> = BTreeMap::new();
    let mut redacted_records = 0;
    for record in records.values() {
        let (key, _) = redact_secrets(&record.key);
        let (value, _) = redact_secrets(&record.value);
        if key != record.key || value != record.value {
            redacted_records += 1;
        }
        validate_key(&key)?;
        validate_value(&value)?;
        if clean.contains_key(&key) {
            return Err(corrupt("kunci duplikat sesudah redaksi"));
        }
        clean.insert(
            key.clone(),
            Record {
                key,
                value,
                updated_at: record.updated_at,
            },
        );
    }
    let mut payload = String::new();
    for record in clean.values() {
        escape_field(&record.key, &mut payload);
        payload.push('\t');
        payload.push_str(&record.updated_at.to_string());
        payload.push('\t');
        escape_field(&record.value, &mut payload);
        payload.push('\n');
    }
    let header = format!(
        "{MAGIC}\t{FORMAT_VERSION}\t{}\t{}\t{}\t{}\n",
        kind.label(),
        clean.len(),
        payload.len(),
        crate::sha256::sha256_hex(payload.as_bytes())
    );
    let mut bytes = Vec::with_capacity(header.len() + payload.len());
    bytes.extend_from_slice(header.as_bytes());
    bytes.extend_from_slice(payload.as_bytes());
    if bytes.len() > MAX_FILE_BYTES {
        return Err(PersistError::TooLarge("ukuran berkas snapshot"));
    }
    Ok(Encoded {
        bytes,
        redacted_records,
    })
}

/// Kodekan snapshot menjadi byte format berversi + checksum.
/// Kunci/nilai diredaksi sebelum dikodekan.
pub fn encode_snapshot(
    kind: StoreKind,
    records: &BTreeMap<String, Record>,
) -> Result<Vec<u8>, PersistError> {
    Ok(encode_inner(kind, records)?.bytes)
}

/// Dekode + validasi ketat byte snapshot untuk jenis `expected`.
/// Rahasia yang terdeteksi di berkas diredaksi saat dekode.
pub fn decode_snapshot(
    expected: StoreKind,
    bytes: &[u8],
) -> Result<BTreeMap<String, Record>, PersistError> {
    if bytes.len() > MAX_FILE_BYTES {
        return Err(PersistError::TooLarge("ukuran berkas snapshot"));
    }
    let newline = bytes
        .iter()
        .position(|b| *b == b'\n')
        .ok_or_else(|| corrupt("baris kepala tidak ada"))?;
    let header =
        std::str::from_utf8(&bytes[..newline]).map_err(|_| corrupt("baris kepala bukan UTF-8"))?;
    let fields: Vec<&str> = header.split('\t').collect();
    if fields.len() != 6 {
        return Err(corrupt("baris kepala harus 6 field"));
    }
    if fields[0] != MAGIC {
        return Err(corrupt("magic tidak cocok"));
    }
    let version: u32 = fields[1]
        .parse()
        .map_err(|_| corrupt("versi bukan angka"))?;
    if version != FORMAT_VERSION {
        return Err(PersistError::UnsupportedVersion(version));
    }
    let found = StoreKind::from_label(fields[2]).ok_or_else(|| corrupt("jenis tidak dikenal"))?;
    if found != expected {
        return Err(PersistError::KindMismatch { expected, found });
    }
    let count: usize = fields[3]
        .parse()
        .map_err(|_| corrupt("jumlah bukan angka"))?;
    if count > MAX_RECORDS {
        return Err(PersistError::TooLarge("jumlah rekaman"));
    }
    let payload_len: usize = fields[4]
        .parse()
        .map_err(|_| corrupt("panjang payload bukan angka"))?;
    let checksum = fields[5];
    if checksum.len() != 64
        || !checksum
            .chars()
            .all(|c| c.is_ascii_digit() || ('a'..='f').contains(&c))
    {
        return Err(corrupt("checksum bukan hex SHA-256"));
    }
    let payload = &bytes[newline + 1..];
    if payload.len() != payload_len {
        return Err(corrupt("panjang payload tidak cocok"));
    }
    let actual = crate::sha256::sha256_hex(payload);
    if !crate::sha256::constant_time_eq(actual.as_bytes(), checksum.as_bytes()) {
        return Err(corrupt("checksum tidak cocok"));
    }
    let payload_text = std::str::from_utf8(payload).map_err(|_| corrupt("payload bukan UTF-8"))?;
    if count == 0 {
        if !payload_text.is_empty() {
            return Err(corrupt("payload tidak kosong untuk 0 rekaman"));
        }
        return Ok(BTreeMap::new());
    }
    if !payload_text.ends_with('\n') {
        return Err(corrupt("payload tidak diakhiri newline"));
    }
    let lines: Vec<&str> = payload_text[..payload_text.len() - 1].split('\n').collect();
    if lines.len() != count {
        return Err(corrupt("jumlah baris tidak cocok"));
    }
    let mut records: BTreeMap<String, Record> = BTreeMap::new();
    let mut previous_key: Option<String> = None;
    for line in lines {
        if line.contains('\r') {
            return Err(corrupt("CR mentah di payload"));
        }
        let parts: Vec<&str> = line.split('\t').collect();
        if parts.len() != 3 {
            return Err(corrupt("baris rekaman harus 3 field"));
        }
        let raw_key = unescape_field(parts[0])?;
        let updated_at: i64 = parts[1]
            .parse()
            .map_err(|_| corrupt("updated_at bukan angka"))?;
        let raw_value = unescape_field(parts[2])?;
        // Urutan kanonik dinilai pada kunci mentah di berkas.
        if let Some(prev) = &previous_key {
            if raw_key.as_str() <= prev.as_str() {
                return Err(corrupt("kunci tidak terurut menaik/duplikat"));
            }
        }
        previous_key = Some(raw_key.clone());
        let (key, _) = redact_secrets(&raw_key);
        let (value, _) = redact_secrets(&raw_value);
        validate_key(&key).map_err(|_| corrupt("kunci tidak sah"))?;
        validate_value(&value).map_err(|_| corrupt("nilai tidak sah"))?;
        if records.contains_key(&key) {
            return Err(corrupt("kunci duplikat sesudah redaksi"));
        }
        records.insert(
            key.clone(),
            Record {
                key,
                value,
                updated_at,
            },
        );
    }
    Ok(records)
}

// ----------------------------------------------------------------
// Nama berkas terkelola (pola tetap, anti traversal)
// ----------------------------------------------------------------

/// True bila `name` adalah berkas yang dikelola modul ini untuk
/// `kind`: berkas utama, sisa sementara, atau karantina.
/// Nama lain tidak pernah disentuh wipe/forget.
pub fn is_managed_file_name(kind: StoreKind, name: &str) -> bool {
    is_quarantine_file_name(kind, name) || is_tmp_file_name(kind, name) || name == kind.file_name()
}

/// True bila `name` berpola karantina `<utama>.corrupt-<digit>`.
pub fn is_quarantine_file_name(kind: StoreKind, name: &str) -> bool {
    match name.strip_prefix(kind.file_name()) {
        Some(rest) => match rest.strip_prefix(".corrupt-") {
            Some(digits) => {
                !digits.is_empty()
                    && digits.len() <= 6
                    && digits.bytes().all(|b| b.is_ascii_digit())
            }
            None => false,
        },
        None => false,
    }
}

/// True bila `name` berpola sementara `<utama>.tmp-<digit>-<digit>`.
pub fn is_tmp_file_name(kind: StoreKind, name: &str) -> bool {
    match name.strip_prefix(kind.file_name()) {
        Some(rest) => match rest.strip_prefix(".tmp-") {
            Some(rest) => {
                let mut parts = rest.split('-');
                let a = parts.next().unwrap_or("");
                let b = parts.next().unwrap_or("");
                parts.next().is_none()
                    && !a.is_empty()
                    && !b.is_empty()
                    && a.bytes().all(|c| c.is_ascii_digit())
                    && b.bytes().all(|c| c.is_ascii_digit())
            }
            None => false,
        },
        None => false,
    }
}

// ----------------------------------------------------------------
// Toko di disk
// ----------------------------------------------------------------

/// Toko snapshot persisten satu jenis di satu direktori.
#[derive(Debug)]
pub struct PersistStore {
    dir: PathBuf,
    kind: StoreKind,
    records: BTreeMap<String, Record>,
}

impl PersistStore {
    /// Buka (buat bila perlu) direktori, kanonikalisasi, lalu
    /// muat snapshot. Berkas rusak dikarantina dan toko mulai
    /// kosong; lihat [`LoadReport`]. Symlink target ditolak.
    pub fn open(dir: &Path, kind: StoreKind) -> Result<(Self, LoadReport), PersistError> {
        std::fs::create_dir_all(dir)?;
        let canonical = std::fs::canonicalize(dir)?;
        if !canonical.is_dir() {
            return Err(corrupt("direktori toko bukan direktori"));
        }
        let mut store = PersistStore {
            dir: canonical,
            kind,
            records: BTreeMap::new(),
        };
        let report = store.load_from_disk()?;
        Ok((store, report))
    }

    pub fn kind(&self) -> StoreKind {
        self.kind
    }

    /// Direktori kanonik toko.
    pub fn dir(&self) -> &Path {
        &self.dir
    }

    /// Jalur berkas utama: selalu `<dir kanonik>/<nama tetap>`.
    pub fn file_path(&self) -> PathBuf {
        self.dir.join(self.kind.file_name())
    }

    pub fn len(&self) -> usize {
        self.records.len()
    }

    pub fn is_empty(&self) -> bool {
        self.records.is_empty()
    }

    pub fn get(&self, key: &str) -> Option<&Record> {
        let (key, _) = redact_secrets(key);
        self.records.get(&key)
    }

    pub fn contains(&self, key: &str) -> bool {
        self.get(key).is_some()
    }

    pub fn keys(&self) -> impl Iterator<Item = &str> {
        self.records.keys().map(String::as_str)
    }

    pub fn iter(&self) -> impl Iterator<Item = &Record> {
        self.records.values()
    }

    /// Sisipkan/perbarui rekaman di memori (belum ke disk;
    /// panggil [`PersistStore::save`]). Kunci dan nilai
    /// diredaksi sebelum disimpan ke peta.
    pub fn put(
        &mut self,
        key: &str,
        value: &str,
        updated_at: i64,
    ) -> Result<PutOutcome, PersistError> {
        // Kontrol mentah ditolak sebelum redaksi sempat membuangnya
        // diam-diam; karakter tak terlihat Unicode tetap dibuang.
        if key.chars().any(|c| c.is_control()) {
            return Err(PersistError::InvalidKey);
        }
        if value
            .chars()
            .any(|c| c.is_control() && !matches!(c, '\t' | '\n' | '\r'))
        {
            return Err(PersistError::InvalidValue);
        }
        let (key, key_changed) = redact_secrets(key);
        let (value, value_changed) = redact_secrets(value);
        validate_key(&key)?;
        validate_value(&value)?;
        let replaced = self.records.contains_key(&key);
        if !replaced && self.records.len() >= MAX_RECORDS {
            return Err(PersistError::StoreFull);
        }
        self.records.insert(
            key.clone(),
            Record {
                key: key.clone(),
                value,
                updated_at,
            },
        );
        Ok(PutOutcome {
            key,
            redacted: key_changed || value_changed,
            replaced,
        })
    }

    /// [`PersistStore::put`] lalu langsung simpan ke disk.
    pub fn put_and_save(
        &mut self,
        key: &str,
        value: &str,
        updated_at: i64,
    ) -> Result<(PutOutcome, SaveReport), PersistError> {
        let outcome = self.put(key, value, updated_at)?;
        let report = self.save()?;
        Ok((outcome, report))
    }

    /// Ganti seluruh isi memori toko dengan snapshot baru
    /// (belum ke disk; panggil [`PersistStore::save`]). Kunci dan
    /// nilai divalidasi serta diredaksi seperti [`PersistStore::put`];
    /// kegagalan tidak mengubah isi lama.
    pub fn replace_all(&mut self, records: BTreeMap<String, Record>) -> Result<(), PersistError> {
        if records.len() > MAX_RECORDS {
            return Err(PersistError::TooLarge("jumlah rekaman"));
        }
        let mut clean: BTreeMap<String, Record> = BTreeMap::new();
        for record in records.values() {
            if record.key.chars().any(|c| c.is_control()) {
                return Err(PersistError::InvalidKey);
            }
            if record
                .value
                .chars()
                .any(|c| c.is_control() && !matches!(c, '\t' | '\n' | '\r'))
            {
                return Err(PersistError::InvalidValue);
            }
            let (key, _) = redact_secrets(&record.key);
            let (value, _) = redact_secrets(&record.value);
            validate_key(&key)?;
            validate_value(&value)?;
            if clean.contains_key(&key) {
                return Err(corrupt("kunci duplikat sesudah redaksi"));
            }
            clean.insert(
                key.clone(),
                Record {
                    key,
                    value,
                    updated_at: record.updated_at,
                },
            );
        }
        self.records = clean;
        Ok(())
    }

    /// Gosok semua berkas karantina jenis ini tanpa mengubah
    /// snapshot utama. Dipakai sesudah forget yang snapshot
    /// barunya sudah tersimpan: karantina lama mungkin memuat
    /// kunci yang dilupakan.
    pub fn scrub_quarantines(&self) -> Result<usize, PersistError> {
        let mut removed = 0;
        for path in self.quarantine_paths()? {
            scrub_and_remove(&path)?;
            removed += 1;
        }
        Ok(removed)
    }

    /// Byte snapshot saat ini (sudah teredaksi) tanpa menulis.
    pub fn snapshot_bytes(&self) -> Result<Vec<u8>, PersistError> {
        encode_snapshot(self.kind, &self.records)
    }

    /// Simpan snapshot ke disk secara atomik (tmp + fsync +
    /// rename + fsync direktori di Unix).
    pub fn save(&self) -> Result<SaveReport, PersistError> {
        let encoded = encode_inner(self.kind, &self.records)?;
        let target = self.file_path();
        refuse_symlink(&target)?;
        let tmp_name = format!(
            "{}.tmp-{}-{}",
            self.kind.file_name(),
            std::process::id(),
            TMP_COUNTER.fetch_add(1, Ordering::Relaxed)
        );
        let tmp_path = self.dir.join(&tmp_name);
        debug_assert!(is_tmp_file_name(self.kind, &tmp_name));
        let write_result = (|| -> Result<(), PersistError> {
            let mut options = OpenOptions::new();
            options.write(true).create_new(true);
            #[cfg(unix)]
            {
                use std::os::unix::fs::OpenOptionsExt;
                options.mode(0o600);
            }
            let mut file = options.open(&tmp_path)?;
            file.write_all(&encoded.bytes)?;
            file.sync_all()?;
            drop(file);
            refuse_symlink(&target)?;
            std::fs::rename(&tmp_path, &target)?;
            sync_dir(&self.dir);
            Ok(())
        })();
        if write_result.is_err() {
            let _ = std::fs::remove_file(&tmp_path);
        }
        write_result?;
        Ok(SaveReport {
            bytes: encoded.bytes.len(),
            records: self.records.len(),
            redacted_records: encoded.redacted_records,
        })
    }

    /// Muat ulang dari disk, mengganti isi memori. Berkas rusak
    /// dikarantina dan memori dikosongkan.
    pub fn reload(&mut self) -> Result<LoadReport, PersistError> {
        self.load_from_disk()
    }

    fn load_from_disk(&mut self) -> Result<LoadReport, PersistError> {
        let target = self.file_path();
        let metadata = match std::fs::symlink_metadata(&target) {
            Ok(m) => m,
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => {
                self.records.clear();
                return Ok(LoadReport {
                    records: 0,
                    fresh: true,
                    quarantined: None,
                    quarantine_reason: None,
                });
            }
            Err(e) => return Err(e.into()),
        };
        if metadata.file_type().is_symlink() {
            return Err(PersistError::SymlinkRefused(target));
        }
        if !metadata.is_file() {
            return Err(corrupt("berkas toko bukan berkas biasa"));
        }
        if metadata.len() > MAX_FILE_BYTES as u64 {
            let reason = format!(
                "ukuran {} byte melewati batas {MAX_FILE_BYTES}",
                metadata.len()
            );
            let quarantined = self.quarantine(&target)?;
            self.records.clear();
            return Ok(LoadReport {
                records: 0,
                fresh: false,
                quarantined: Some(quarantined),
                quarantine_reason: Some(reason),
            });
        }
        // Baca terbatas: berkas yang tumbuh di tengah baca tetap
        // tidak bisa memaksa alokasi tak terbatas.
        let mut bytes = Vec::with_capacity(metadata.len() as usize);
        let file = open_regular_no_follow(&target, false)?;
        file.take(MAX_FILE_BYTES as u64 + 1)
            .read_to_end(&mut bytes)?;
        match decode_snapshot(self.kind, &bytes) {
            Ok(records) => {
                let count = records.len();
                self.records = records;
                Ok(LoadReport {
                    records: count,
                    fresh: false,
                    quarantined: None,
                    quarantine_reason: None,
                })
            }
            Err(e) => {
                let reason = e.to_string();
                let quarantined = self.quarantine(&target)?;
                self.records.clear();
                Ok(LoadReport {
                    records: 0,
                    fresh: false,
                    quarantined: Some(quarantined),
                    quarantine_reason: Some(reason),
                })
            }
        }
    }

    /// Pindahkan berkas rusak ke nama karantina berpola tetap.
    fn quarantine(&self, target: &Path) -> Result<PathBuf, PersistError> {
        let existing = self.quarantine_paths()?;
        if existing.len() >= MAX_QUARANTINE_FILES {
            // Hapus yang tertua (mtime; seri -> nama terkecil).
            let mut by_age: Vec<(std::time::SystemTime, PathBuf)> = existing
                .iter()
                .map(|p| {
                    let mtime = std::fs::metadata(p)
                        .and_then(|m| m.modified())
                        .unwrap_or(std::time::UNIX_EPOCH);
                    (mtime, p.clone())
                })
                .collect();
            by_age.sort();
            for (_, old) in by_age
                .iter()
                .take(existing.len() + 1 - MAX_QUARANTINE_FILES)
            {
                scrub_and_remove(old)?;
            }
        }
        for n in 1..=999_999u32 {
            let candidate = self
                .dir
                .join(format!("{}.corrupt-{n}", self.kind.file_name()));
            if std::fs::symlink_metadata(&candidate).is_err() {
                std::fs::rename(target, &candidate)?;
                sync_dir(&self.dir);
                return Ok(candidate);
            }
        }
        Err(corrupt("tidak ada nama karantina bebas"))
    }

    /// Jalur berkas karantina jenis ini, terurut nama.
    pub fn quarantine_paths(&self) -> Result<Vec<PathBuf>, PersistError> {
        let mut paths = Vec::new();
        for entry in std::fs::read_dir(&self.dir)? {
            let entry = entry?;
            let name = entry.file_name();
            if let Some(name) = name.to_str() {
                if is_quarantine_file_name(self.kind, name) {
                    paths.push(entry.path());
                }
            }
        }
        paths.sort();
        Ok(paths)
    }

    /// Lupakan satu kunci **dari disk juga**: hapus dari memori,
    /// gosok semua karantina jenis ini (mungkin memuat kunci
    /// itu), lalu simpan snapshot baru secara atomik.
    pub fn forget(&mut self, key: &str) -> Result<ForgetReport, PersistError> {
        let (key, _) = redact_secrets(key);
        let removed = self.records.remove(&key).is_some();
        let mut quarantines_removed = 0;
        for path in self.quarantine_paths()? {
            scrub_and_remove(&path)?;
            quarantines_removed += 1;
        }
        self.save()?;
        Ok(ForgetReport {
            removed,
            quarantines_removed,
        })
    }

    /// Hapus seluruh toko dari disk: timpa nol best-effort +
    /// hapus berkas utama, sisa sementara, dan karantina jenis
    /// ini; kosongkan memori. Berkas jenis lain dan berkas asing
    /// di direktori yang sama tidak disentuh.
    pub fn wipe(&mut self) -> Result<WipeReport, PersistError> {
        let mut files_removed = 0;
        let mut bytes_zeroed = 0u64;
        let mut targets: Vec<PathBuf> = Vec::new();
        for entry in std::fs::read_dir(&self.dir)? {
            let entry = entry?;
            let name = entry.file_name();
            if let Some(name) = name.to_str() {
                if is_managed_file_name(self.kind, name) {
                    targets.push(entry.path());
                }
            }
        }
        targets.sort();
        for path in &targets {
            bytes_zeroed += scrub_and_remove(path)?;
            files_removed += 1;
        }
        self.records.clear();
        if self.file_path().exists() {
            return Err(corrupt("berkas utama masih ada sesudah wipe"));
        }
        sync_dir(&self.dir);
        Ok(WipeReport {
            files_removed,
            bytes_zeroed,
        })
    }
}

fn refuse_symlink(path: &Path) -> Result<(), PersistError> {
    if let Ok(metadata) = std::fs::symlink_metadata(path) {
        if metadata.file_type().is_symlink() {
            return Err(PersistError::SymlinkRefused(path.to_path_buf()));
        }
    }
    Ok(())
}

/// Buka berkas biasa tanpa mengikuti tautan, dinilai dari
/// handle yang sama dengan yang dibaca/ditulis (tanpa jendela
/// check-then-open lewat path):
///
/// - Unix: `O_NOFOLLOW|O_NONBLOCK` (flag terverifikasi
///   `sandbox::oflags`); symlink gagal dibuka, FIFO tidak
///   menggantung lalu ditolak metadata handle.
/// - Windows: `FILE_FLAG_OPEN_REPARSE_POINT` membuka
///   symlink/junction apa adanya, lalu atribut reparse pada
///   handle ditolak.
/// - Wajib berkas biasa; hardlink ditolak (`nlink != 1` di
///   Unix, `sandbox::reject_hardlink` di non-Unix) supaya isi
///   berkas di luar direktori toko tidak pernah dibaca/ditimpa
///   lewat nama di dalam toko.
#[cfg(all(unix, target_os = "macos"))]
const ELOOP: i32 = 62;
#[cfg(all(unix, not(target_os = "macos")))]
const ELOOP: i32 = 40;

fn open_regular_no_follow(path: &Path, write: bool) -> Result<std::fs::File, PersistError> {
    let mut options = OpenOptions::new();
    if write {
        options.write(true);
    } else {
        options.read(true);
    }
    #[cfg(unix)]
    {
        use crate::sandbox::oflags::{NOFOLLOW, NONBLOCK};
        use std::os::unix::fs::OpenOptionsExt;
        options.custom_flags(NOFOLLOW | NONBLOCK);
    }
    #[cfg(windows)]
    {
        use std::os::windows::fs::OpenOptionsExt;
        const FILE_FLAG_OPEN_REPARSE_POINT: u32 = 0x0020_0000;
        options.custom_flags(FILE_FLAG_OPEN_REPARSE_POINT);
    }
    let file = options.open(path).map_err(|e| {
        // ELOOP di Unix = komponen terakhir symlink yang
        // ditolak O_NOFOLLOW; laporkan sebagai penolakan
        // symlink, bukan galat I/O generik.
        #[cfg(unix)]
        if e.raw_os_error() == Some(ELOOP) {
            return PersistError::SymlinkRefused(path.to_path_buf());
        }
        PersistError::from(e)
    })?;
    let metadata = file.metadata()?;
    #[cfg(windows)]
    {
        use std::os::windows::fs::MetadataExt;
        const FILE_ATTRIBUTE_REPARSE_POINT: u32 = 0x0000_0400;
        if metadata.file_attributes() & FILE_ATTRIBUTE_REPARSE_POINT != 0 {
            return Err(PersistError::SymlinkRefused(path.to_path_buf()));
        }
    }
    if metadata.file_type().is_symlink() {
        return Err(PersistError::SymlinkRefused(path.to_path_buf()));
    }
    if !metadata.is_file() {
        return Err(corrupt("berkas toko bukan berkas biasa"));
    }
    #[cfg(unix)]
    {
        use std::os::unix::fs::MetadataExt;
        if metadata.nlink() != 1 {
            return Err(corrupt("berkas toko hardlink ditolak"));
        }
    }
    #[cfg(not(unix))]
    crate::sandbox::reject_hardlink(&file).map_err(|_| corrupt("berkas toko hardlink ditolak"))?;
    Ok(file)
}

/// Timpa nol isi berkas biasa (best-effort, dibatasi ukuran
/// berkas itu sendiri), sinkron, lalu hapus. Berkas yang gagal
/// dibuka aman (symlink/hardlink/reparse/bukan berkas biasa)
/// TIDAK ditimpa nol lewat path-nya — target eksternal tautan
/// tetap utuh — melainkan langsung dicabut namanya dengan
/// `remove_file`. Mengembalikan byte yang ditimpa nol.
fn scrub_and_remove(path: &Path) -> Result<u64, PersistError> {
    match std::fs::symlink_metadata(path) {
        Ok(_) => {}
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(0),
        Err(e) => return Err(e.into()),
    }
    let mut zeroed = 0u64;
    if let Ok(mut file) = open_regular_no_follow(path, true) {
        let len = file.metadata().map(|m| m.len()).unwrap_or(0);
        let zeros = [0u8; 8192];
        let mut remaining = len;
        while remaining > 0 {
            let chunk = remaining.min(zeros.len() as u64) as usize;
            if file.write_all(&zeros[..chunk]).is_err() {
                break;
            }
            remaining -= chunk as u64;
            zeroed += chunk as u64;
        }
        let _ = file.sync_all();
        drop(file);
    }
    std::fs::remove_file(path)?;
    Ok(zeroed)
}

fn sync_dir(dir: &Path) {
    #[cfg(unix)]
    {
        if let Ok(file) = std::fs::File::open(dir) {
            let _ = file.sync_all();
        }
    }
    #[cfg(not(unix))]
    {
        let _ = dir;
    }
}
