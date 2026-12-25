//! Suara SEMAR: perintah suara Bos masuk, jawaban SEMAR bersuara.
//!
//! Suara Bos adalah persetujuan mutlak atas perintah Bos sendiri:
//! aksi berisiko yang diucapkan langsung dijalankan, dan kata
//! persetujuan lewat suara menyetujui aksi yang menunggu. Kategori
//! BLOCK (shell bebas, hapus, kata sandi, uang, URL lokal) tetap
//! ditolak dari sumber mana pun.
//!
//! Jalur utama di HUD browser: Web Speech API (SpeechRecognition
//! `id-ID` untuk mendengar, speechSynthesis `id-ID` untuk menjawab),
//! tanpa API key dan tanpa dependensi Rust. Modul ini memegang logika
//! murninya (normalisasi transkrip, ringkasan lisan aman) plus TTS
//! sistem untuk CLI `semar say`.

use std::io::Write;
use std::process::{Command, Stdio};
use std::time::{Duration, Instant};

use crate::command::{is_invisible_format, MAX_COMMAND_BYTES};

/// Sumber perintah. Suara Bos adalah persetujuan mutlak; teks tetap
/// meminta persetujuan eksplisit untuk aksi berisiko.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CommandSource {
    Text,
    Voice,
    /// Langkah rencana Mandor (AI). Internal saja: tidak bisa
    /// dipilih dari JSON/HUD, tidak pernah persetujuan mutlak.
    AiPlan,
}

impl CommandSource {
    pub fn parse(value: &str) -> Option<Self> {
        match value {
            "text" => Some(Self::Text),
            "voice" => Some(Self::Voice),
            _ => None,
        }
    }

    pub fn label(&self) -> &'static str {
        match self {
            Self::Text => "text",
            Self::Voice => "voice",
            Self::AiPlan => "ai_plan",
        }
    }
}

/// Kata yang berarti "menyetujui" bila diucapkan Bos. Ucapan yang
/// seluruhnya terdiri dari kata-kata ini menyetujui aksi berisiko
/// terbaru yang menunggu persetujuan.
const VOICE_APPROVAL_WORDS: &[&str] = &[
    "setujui",
    "menyetujui",
    "disetujui",
    "approve",
    "approved",
    "ya",
    "iya",
    "yes",
    "oke",
    "ok",
    "okay",
    "jalankan",
    "gas",
];

/// Sapaan yang boleh mendahului panggilan "Semar". Satu daftar
/// bersama untuk jalur suara di sini dan mesin wake di `wake.rs`,
/// supaya kedua jalur tidak pernah berbeda pendapat.
pub(crate) const WAKE_GREETINGS: &[&str] = &["hei", "hai", "halo", "hey", "ok", "oke", "woi", "eh"];

/// Awalan panggilan yang boleh mendahului perintah suara: sapaan
/// di atas + "semar", atau "semar" saja.
const WAKE_PREFIXES: &[&str] = &[
    "hei semar",
    "hai semar",
    "halo semar",
    "hey semar",
    "ok semar",
    "oke semar",
    "woi semar",
    "eh semar",
    "semar",
];

/// Kata sopan/panggilan yang boleh mendahului kata berhenti darurat.
/// Satu daftar bersama untuk `voice.rs` dan `wake.rs` (termasuk
/// varian salah dengar panggilan). Kata lain di depan — misalnya
/// "jangan" — membuat ucapan BUKAN darurat.
pub(crate) const STOP_PREFIX_WORDS: &[&str] = &[
    "halo", "ok", "oke", "ayo", "cepat", "sudah", "udah", "please", "tolong", "hei", "hai", "hey",
    "eh", "woi", "semar", "semmar", "semahr", "semarrr",
];

/// Kata berhenti darurat. Berhenti selalu lolos dari keadaan mana pun.
pub(crate) const STOP_WORDS: &[&str] = &["berhenti", "stop", "setop"];

/// Apakah ucapan ini perintah berhenti darurat: kata pertama yang
/// bukan kata sopan/panggilan adalah kata berhenti. Tanda baca
/// pemisah (termasuk "tolong: berhenti" dan "tolong; berhenti")
/// dan karakter kontrol/tak terlihat tidak menghalangi darurat,
/// supaya berhenti benar-benar selalu lolos. "jangan berhenti"
/// bukan darurat karena kata pertamanya "jangan".
pub(crate) fn utterance_is_stop(raw: &str) -> bool {
    let cleaned: String = raw
        .chars()
        .filter(|c| !(c.is_control() && !c.is_whitespace()) && !is_invisible_format(*c))
        .collect();
    let first = cleaned
        .split(|c: char| {
            c.is_whitespace()
                || matches!(
                    c,
                    ',' | '.'
                        | ':'
                        | ';'
                        | '!'
                        | '?'
                        | '('
                        | ')'
                        | '['
                        | ']'
                        | '{'
                        | '}'
                        | '"'
                        | '\''
                        | '-'
                )
        })
        .filter(|w| !w.is_empty())
        .map(|w| w.to_lowercase())
        .find(|w| !STOP_PREFIX_WORDS.contains(&w.as_str()));
    matches!(first.as_deref(), Some(w) if STOP_WORDS.contains(&w))
}

/// Cocokkan `prefix` (huruf kecil ASCII) di awal `text` tanpa
/// peduli kapital, berbasis `char_indices` teks ASLI. Mengembalikan
/// indeks byte sesudah karakter asli terakhir yang cocok.
///
/// Ini penting untuk Unicode yang panjang lowercase-nya berbeda
/// dari aslinya: tanda Kelvin U+212A (3 byte) lowercase menjadi
/// "k" (1 byte), jadi memotong teks asli sepanjang byte prefix
/// lowercase akan memotong di tengah kata berikutnya. Di sini
/// setiap karakter asli dicocokkan satu per satu lewat lowercase-nya
/// (yang boleh mengembang, mis. İ menjadi i + titik gabungan:
/// cocok hanya bila seluruh hasil lowercase-nya termakan prefix),
/// dan potongan selalu di batas karakter asli.
fn match_prefix_ci(text: &str, prefix: &str) -> Option<usize> {
    let mut prefix_chars = prefix.chars().peekable();
    for (idx, ch) in text.char_indices() {
        if prefix_chars.peek().is_none() {
            return Some(idx);
        }
        for lower in ch.to_lowercase() {
            match prefix_chars.next() {
                Some(expected) if expected == lower => {}
                _ => return None,
            }
        }
    }
    if prefix_chars.peek().is_none() {
        Some(text.len())
    } else {
        None
    }
}

const WAKE_SEPARATORS: &[char] = &[' ', '\t', ',', ':', ';', '!', '?', '.'];

/// Apakah transkrip diawali panggilan "Semar" (sesudah normalisasi
/// ringan). Dipakai mode dengar-terus di HUD; server tetap memeriksa
/// ulang lewat `prepare_voice_command`.
pub fn has_wake_prefix(raw: &str) -> bool {
    let text = raw.trim().trim_start_matches(WAKE_SEPARATORS);
    WAKE_PREFIXES
        .iter()
        .any(|prefix| match match_prefix_ci(text, prefix) {
            Some(cut) => cut == text.len() || text[cut..].starts_with(WAKE_SEPARATORS),
            None => false,
        })
}

fn strip_wake_prefix(text: &str) -> &str {
    let trimmed = text.trim_start_matches(WAKE_SEPARATORS);
    for prefix in WAKE_PREFIXES {
        if let Some(cut) = match_prefix_ci(trimmed, prefix) {
            if cut == trimmed.len() {
                return "";
            }
            if trimmed[cut..].starts_with(WAKE_SEPARATORS) {
                return trimmed[cut..]
                    .trim_start_matches(WAKE_SEPARATORS)
                    .trim_start();
            }
        }
    }
    text
}

/// Normalisasi transkrip suara menjadi perintah teks: rapikan spasi,
/// buang awalan panggilan dan tanda baca akhir kalimat, tolak karakter
/// kontrol/tak terlihat. Isi perintah tidak diubah selain itu —
/// parser deterministik yang memutuskan perintah ini sah atau tidak.
pub fn normalize_voice_transcript(raw: &str) -> Result<String, String> {
    if raw.len() > MAX_COMMAND_BYTES {
        return Err("transkrip suara terlalu panjang".to_string());
    }
    // Darurat diperiksa lebih dulu dan selalu lolos, termasuk bila
    // transkripnya membawa karakter kontrol/tak terlihat: berhenti
    // tidak boleh kalah oleh saringan karakter.
    if utterance_is_stop(raw) {
        return Ok("berhenti".to_string());
    }
    if raw
        .chars()
        .any(|c| (c.is_control() && c != '\t') || is_invisible_format(c))
    {
        return Err("transkrip suara mengandung karakter tak terlihat".to_string());
    }
    let collapsed: String = raw.split_whitespace().collect::<Vec<_>>().join(" ");
    let without_wake = strip_wake_prefix(&collapsed);
    let trimmed = without_wake.trim().trim_end_matches(['.', '!', '?']).trim();
    if trimmed.is_empty() {
        return Err("tidak ada perintah sesudah panggilan Semar".to_string());
    }
    Ok(trimmed.to_string())
}

/// Ucapan darurat berhenti: satu sumber kebenaran untuk server,
/// mesin, dan HUD. "jangan berhenti" bukan urgent.
pub fn is_urgent_voice(raw: &str) -> bool {
    normalize_voice_transcript(raw)
        .map(|c| c == "berhenti")
        .unwrap_or(false)
}

/// Apakah ucapan ini persetujuan suara Bos: seluruh ucapan hanya
/// kata persetujuan ("ya", "setujui", "oke jalankan", "gas").
/// Ucapan yang diawali kata persetujuan lalu memuat perintah lain
/// bukan persetujuan kosong — itu perintah, dan parser yang menilai.
pub fn is_voice_approval(normalized: &str) -> bool {
    let lower = normalized.to_lowercase();
    // Tanda baca pemisah tidak membatalkan persetujuan Bos:
    // "ya, oke" sama sahnya dengan "ya oke".
    let words: Vec<&str> = lower
        .split(|c: char| c.is_whitespace() || matches!(c, ',' | '.' | ':' | ';' | '!' | '?'))
        .filter(|w| !w.is_empty())
        .collect();
    !words.is_empty() && words.len() <= 3 && words.iter().all(|w| VOICE_APPROVAL_WORDS.contains(w))
}

/// Siapkan perintah dari transkrip suara. Mengembalikan perintah teks
/// yang siap masuk parser yang sama dengan input teks, atau alasan
/// penolakan. Kata persetujuan diteruskan apa adanya; mesin yang
/// menjalankannya sebagai persetujuan mutlak Bos.
pub fn prepare_voice_command(raw: &str) -> Result<String, String> {
    normalize_voice_transcript(raw)
}

/// Kunci cooldown anti-dobel transkrip suara: bentuk perintah yang
/// benar-benar akan dijalankan (`normalize_voice_transcript`:
/// panggilan "Semar" dan tanda baca akhir dibuang, spasi dirapikan)
/// dilipat huruf kecil Unicode penuh, jadi "Semar, STATUS." dan
/// "status" adalah ucapan yang sama, sedangkan perintah yang
/// berbeda tetap berkunci berbeda. Transkrip yang gagal normalisasi
/// (kosong, tak terlihat, terlalu panjang) memakai hash persis teks
/// mentahnya dengan awalan terpisah: hanya pengulangan yang persis
/// sama yang ter-dobel, varian lain tidak pernah menekan perintah
/// berbeda, dan teks mentah panjang tidak disimpan apa adanya.
pub fn voice_cooldown_key(raw: &str) -> String {
    match normalize_voice_transcript(raw) {
        Ok(command) => format!("perintah\0{}", command.to_lowercase()),
        Err(_) => format!("mentah\0{}", crate::sha256::sha256_hex(raw.as_bytes())),
    }
}

const MAX_SPOKEN_CHARS: usize = 220;

fn truncate_spoken(text: &str) -> String {
    if text.chars().count() <= MAX_SPOKEN_CHARS {
        return text.to_string();
    }
    let mut out: String = text.chars().take(MAX_SPOKEN_CHARS).collect();
    if let Some(pos) = out.rfind(' ') {
        out.truncate(pos);
    }
    format!("{}…", out.trim_end())
}

/// Apakah satu kata pantas dibacakan apa adanya. Ini allowlist,
/// bukan denylist: kata hanya lolos bila bentuknya kata/angka
/// biasa dalam kalimat Bahasa Indonesia. Apa pun yang berbentuk
/// path (termasuk `C:\...`), email, domain/berkas bertitik
/// (TLD/ekstensi apa pun: .id, .co, .app, .dev, .env, .pem,
/// .key, .rs, .toml, ...), URL/query, JWT/token (campuran
/// huruf-angka, kapital di tengah, `_`/`-`/`=`/`+`, heksadesimal,
/// atau terlalu panjang), kutipan isi pengguna, dan kata kunci
/// rahasia tidak lolos — barisnya diganti kalimat generik utuh,
/// bukan dibacakan sebagian dengan kata berisiko dibuang.
fn spoken_word_is_plain(word: &str) -> bool {
    if word
        .chars()
        .any(|c| c.is_control() || is_invisible_format(c))
    {
        return false;
    }
    // Simbol khas path/URL/token/kutipan tidak pernah ada di kata
    // kalimat biasa.
    if word.chars().any(|c| {
        matches!(
            c,
            '@' | '\\'
                | '/'
                | '?'
                | '&'
                | '='
                | '#'
                | '~'
                | '+'
                | '*'
                | '$'
                | '^'
                | '|'
                | '<'
                | '>'
                | '['
                | ']'
                | '{'
                | '}'
                | '"'
                | '\''
                | '`'
                | '_'
                | '-'
        )
    }) {
        return false;
    }
    // Tanda baca kalimat hanya boleh di tepi kata. Titik/koma/
    // titik dua di tengah berarti domain, nama berkas, alamat IP,
    // jam, atau pasangan kunci:nilai.
    let core = word.trim_matches(|c| matches!(c, '.' | ',' | ':' | ';' | '!' | '?' | '(' | ')'));
    if core.is_empty() {
        // Kata yang isinya tanda baca saja tidak membawa informasi.
        return true;
    }
    if core
        .chars()
        .any(|c| matches!(c, '.' | ',' | ':' | ';' | '!' | '?' | '(' | ')'))
    {
        return false;
    }
    // Persen biasa: "50%".
    if let Some(number) = core.strip_suffix('%') {
        return !number.is_empty()
            && number.len() <= 4
            && number.chars().all(|c| c.is_ascii_digit());
    }
    if core.chars().all(|c| c.is_ascii_digit()) {
        // Jumlah/tahun/persen pendek boleh; deret digit panjang
        // berbentuk nomor/OTP/kode.
        return core.len() <= 6;
    }
    if !core.chars().all(|c| c.is_alphabetic()) {
        // Campuran huruf-angka/simbol: bentuk token, hash, atau
        // pengenal, bukan kata kalimat.
        return false;
    }
    if core.chars().count() > 15 {
        return false;
    }
    // Kapital hanya di awal kata atau seluruhnya (akronim).
    // Kapital di tengah adalah bentuk pengenal/token (camelCase,
    // segmen JWT).
    let mut chars = core.chars();
    let first = chars.next().unwrap_or(' ');
    let rest: String = chars.collect();
    let case_ok =
        rest.chars().all(|c| !c.is_uppercase()) || core.chars().all(|c| !c.is_lowercase());
    if !case_ok || (first.is_lowercase() && rest.chars().any(|c| c.is_uppercase())) {
        return false;
    }
    let lower = core.to_lowercase();
    // Potongan heksadesimal yang hanya berisi huruf a-f.
    if lower.len() >= 8 && lower.chars().all(|c| ('a'..='f').contains(&c)) {
        return false;
    }
    // Kata yang menyebut rahasia membuat seluruh baris generik.
    const SECRET_STEMS: &[&str] = &[
        "password",
        "sandi",
        "secret",
        "rahasia",
        "token",
        "credential",
        "bearer",
        "authorization",
        "cookie",
        "session",
        "private",
        "apikey",
        "kunci",
        "passcode",
        "passphrase",
        "mnemonic",
    ];
    !(SECRET_STEMS.iter().any(|stem| lower.contains(stem))
        || matches!(
            lower.as_str(),
            "otp" | "pin" | "jwt" | "key" | "api" | "verifikasi" | "verification"
        ))
}

/// Baris hanya dibacakan apa adanya bila SEMUA katanya polos.
fn spoken_line_is_plain(line: &str) -> bool {
    !line.is_empty() && line.split_whitespace().all(spoken_word_is_plain)
}

/// Ringkasan lisan yang aman dibacakan keras-keras: tidak pernah
/// membacakan isi berkas, daftar berkas, teks notifikasi, URL, hash,
/// atau token. Speaker adalah kanal publik di ruangan.
pub fn spoken_summary(classification: &str, message: &str, pending: bool) -> String {
    if pending {
        return "Aksi berisiko, Bos. Periksa aksi persisnya di layar, lalu ucapkan setujui atau klik setujui bila benar."
            .to_string();
    }
    // Alasan penolakan/kegagalan bisa memuat kata yang diketik atau
    // diucapkan pengguna (termasuk kata sandi yang salah tempat) dan
    // nama dari backend. Speaker adalah kanal publik: generik saja,
    // rincian persisnya tetap tampil di layar.
    let first_line = message.lines().next().unwrap_or("").trim();
    let first_lower = first_line.to_lowercase();
    if classification == "BLOCK" || first_lower.starts_with("ditolak") {
        return "Ditolak, Bos. Rinciannya di layar.".to_string();
    }
    if first_lower.starts_with("gagal") {
        return "Gagal, Bos. Rinciannya di layar.".to_string();
    }
    // Hanya klasifikasi yang dikenal yang boleh dibacakan; label
    // asing diperlakukan generik.
    if !matches!(classification, "SEPELE" | "BERISIKO") {
        return "Rinciannya di layar, Bos.".to_string();
    }
    // Judul jendela, nama elemen, isi berkas, teks notifikasi, dan
    // path tangkapan layar tidak pernah dibacakan: speaker adalah
    // kanal publik di ruangan. Awalan yang dikenal ini diganti
    // kalimat generik yang tetap memberi tahu Bos hasilnya.
    let generic = if first_line.starts_with("Isi sandbox")
        || first_line.starts_with("Sandbox kosong")
    {
        Some("Daftar berkas sandbox sudah tampil di layar, Bos.")
    } else if first_line.starts_with("Isi ") || first_line.starts_with("Isi:") {
        Some("Isi berkas sudah tampil di layar, Bos.")
    } else if first_line.starts_with("Notifikasi") {
        Some("Notifikasi dicatat, Bos.")
    } else if first_line.starts_with("Daftar jendela") || first_line.starts_with("Jendela aktif") {
        Some("Keadaan jendela sudah tampil di layar, Bos.")
    } else if first_line.starts_with("Daftar elemen") {
        Some("Daftar elemen sudah tampil di layar, Bos.")
    } else if first_line.starts_with("Selesai: tombol") {
        Some("Tombol sudah diaktifkan, Bos. Rinciannya di layar.")
    } else if first_line.starts_with("Dijalankan tetapi tidak terverifikasi: tombol") {
        Some("Tombol dijalankan tetapi belum terverifikasi, Bos. Periksa layar.")
    } else if first_line.starts_with("Mengetik:") || first_line.starts_with("Mengetik ") {
        // Teks yang diketik tidak pernah dibacakan ulang: bisa kata
        // sandi/frasa yang seluruh katanya tampak polos.
        Some("Teks sudah diketik, Bos.")
    } else if first_line.starts_with("Selesai: teks diketik di kolom") {
        Some("Teks sudah diketik di kolom, Bos.")
    } else if first_line.starts_with("Dijalankan tetapi tidak terverifikasi: teks") {
        Some("Teks dijalankan tetapi belum terverifikasi, Bos. Periksa layar.")
    } else if first_line.starts_with("Selesai: file") {
        Some("Berkas sudah dibuat di sandbox, Bos.")
    } else if first_line.starts_with("Selesai: membuka") {
        Some("Halaman sudah dibuka, Bos.")
    } else if first_line.starts_with("Selesai: tangkapan layar") {
        Some("Tangkapan layar tersimpan di sandbox, Bos.")
    } else if first_line.starts_with("Dijalankan tetapi tidak terverifikasi: tangkapan") {
        Some("Tangkapan layar belum terverifikasi, Bos. Periksa layar.")
    } else if first_line.starts_with("Volume bisu/nyala") {
        // Label sah satu-satunya yang mengandung garis miring;
        // garis miring lain tetap dianggap path.
        Some(if first_line.contains("Tidak terverifikasi") {
            "Volume bisu atau nyala diubah tetapi belum terverifikasi, Bos. Periksa layar."
        } else {
            "Volume bisu atau nyala diubah, Bos."
        })
    } else if first_line.starts_with("Dijalankan tetapi tidak terverifikasi: tutup aplikasi") {
        Some("Aplikasi dijalankan untuk ditutup tetapi belum terverifikasi, Bos. Periksa layar.")
    } else {
        None
    };
    if let Some(text) = generic {
        return text.to_string();
    }
    // Allowlist: baris dibacakan apa adanya hanya bila setiap
    // katanya kata/angka kalimat biasa (mis. "Volume dinaikkan.",
    // "Firefox dibuka."). Satu kata berisiko saja — path Windows,
    // email, domain, nama berkas, token — mengganti SELURUH baris
    // menjadi generik, supaya sisa kalimat tidak membocorkan
    // konteks rahasianya.
    if !spoken_line_is_plain(first_line) {
        return "Rinciannya di layar, Bos.".to_string();
    }
    truncate_spoken(first_line)
}

/// Pengaturan TTS sistem yang tervalidasi. Nilai di luar rentang
/// ditolak, bukan dijepit diam-diam, supaya yang dibacakan sesuai
/// yang diminta.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct TtsSettings {
    /// Kecepatan bicara kata per menit (espeak-ng -s).
    pub rate_wpm: u16,
    /// Nada espeak-ng 0-99 (50 bawaan).
    pub pitch: u8,
}

impl Default for TtsSettings {
    fn default() -> Self {
        Self {
            rate_wpm: 165,
            pitch: 50,
        }
    }
}

impl TtsSettings {
    pub fn new(rate_wpm: u16, pitch: u8) -> Result<Self, String> {
        let settings = Self { rate_wpm, pitch };
        settings.validate()?;
        Ok(settings)
    }

    pub fn validate(&self) -> Result<(), String> {
        if !(80..=450).contains(&self.rate_wpm) {
            return Err("kecepatan TTS harus 80-450 kata per menit".to_string());
        }
        if self.pitch > 99 {
            return Err("nada TTS harus 0-99".to_string());
        }
        Ok(())
    }

    /// spd-say memakai skala -100..100 untuk kecepatan dan nada.
    pub fn spd_rate(&self) -> i32 {
        ((self.rate_wpm as i32 - 165) * 100 / 285).clamp(-100, 100)
    }

    pub fn spd_pitch(&self) -> i32 {
        (self.pitch as i32 - 50) * 2
    }
}

pub const MAX_SPEECH_CHARS: usize = 1000;

/// Bersihkan teks untuk dibacakan: buang karakter kontrol dan tak
/// terlihat, rapikan spasi, dan tolak hasil kosong/terlalu panjang.
/// Teks tetap lewat stdin proses TTS, tidak pernah jadi argumen,
/// jadi tanda baca biasa dipertahankan apa adanya.
pub fn sanitize_speech_text(text: &str) -> Result<String, String> {
    let cleaned: String = text
        .chars()
        .filter(|c| !(c.is_control() && *c != '\n' && *c != '\t') && !is_invisible_format(*c))
        .collect();
    // Markup tertanam TTS ([[slnc 5000]] macOS say, mnemonik
    // espeak-ng) dibuang: teks dibacakan apa adanya, bukan perintah.
    let mut no_markup = String::with_capacity(cleaned.len());
    let mut rest = cleaned.as_str();
    while let Some(start) = rest.find("[[") {
        no_markup.push_str(&rest[..start]);
        match rest[start..].find("]]") {
            Some(end) => rest = &rest[start + end + 2..],
            None => {
                rest = "";
                break;
            }
        }
    }
    no_markup.push_str(rest);
    let collapsed = no_markup.split_whitespace().collect::<Vec<_>>().join(" ");
    if collapsed.is_empty() {
        return Err("teks suara kosong".to_string());
    }
    if collapsed.chars().count() > MAX_SPEECH_CHARS {
        return Err(format!(
            "teks suara terlalu panjang (maks {MAX_SPEECH_CHARS} karakter)"
        ));
    }
    Ok(collapsed)
}

/// Validasi teks yang akan dibacakan TTS sistem (`semar say`).
pub fn validate_speech_text(text: &str) -> Result<String, String> {
    let trimmed = text.trim();
    if trimmed.is_empty() {
        return Err("teks suara kosong".to_string());
    }
    if trimmed.chars().count() > 1000 {
        return Err("teks suara terlalu panjang (maks 1000 karakter)".to_string());
    }
    if trimmed
        .chars()
        .any(|c| (c.is_control() && c != '\n' && c != '\t') || is_invisible_format(c))
    {
        return Err("teks suara mengandung karakter tak terlihat".to_string());
    }
    Ok(trimmed.to_string())
}

/// Apakah nilai `SystemRoot` berbentuk akar Windows yang wajar:
/// huruf drive, lalu satu komponen folder biasa (mis.
/// `C:\Windows`). Path relatif, `..`, UNC, atau komponen aneh
/// ditolak supaya variabel lingkungan tidak bisa mengarahkan
/// SEMAR menjalankan `powershell.exe` dari folder sembarangan.
#[cfg_attr(not(target_os = "windows"), allow(dead_code))]
fn valid_system_root(value: &str) -> bool {
    let bytes = value.as_bytes();
    if bytes.len() < 4 || !bytes[0].is_ascii_alphabetic() || bytes[1] != b':' || bytes[2] != b'\\' {
        return false;
    }
    let folder = value[3..].trim_end_matches('\\');
    !folder.is_empty()
        && !folder.contains('\\')
        && !folder.contains('/')
        && folder != "."
        && folder != ".."
        && folder
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || matches!(c, ' ' | '_' | '-' | '.'))
}

/// Path `powershell.exe` di bawah `SystemRoot` tervalidasi, atau
/// `None` bila `SystemRoot` tidak ada/tidak wajar. Keberadaan
/// berkasnya diperiksa pemanggil.
#[cfg_attr(not(target_os = "windows"), allow(dead_code))]
fn powershell_path_from(system_root: Option<&str>) -> Option<std::path::PathBuf> {
    let root = system_root?;
    if !valid_system_root(root) {
        return None;
    }
    Some(
        std::path::Path::new(root.trim_end_matches('\\'))
            .join("System32")
            .join("WindowsPowerShell")
            .join("v1.0")
            .join("powershell.exe"),
    )
}

/// Path PowerShell sistem yang benar-benar ada di mesin ini.
/// Tanpa ini backend TTS Windows tidak boleh mengaku terdeteksi.
#[cfg(target_os = "windows")]
fn windows_powershell_path() -> Option<std::path::PathBuf> {
    let from_env = std::env::var("SystemRoot").ok();
    // Cadangan baku hanya bila SystemRoot hilang/tidak wajar;
    // tetap wajib berkasnya benar-benar ada.
    let candidates = [
        powershell_path_from(from_env.as_deref()),
        powershell_path_from(Some("C:\\Windows")),
    ];
    candidates.into_iter().flatten().find(|path| path.is_file())
}

/// Skrip PowerShell tetap untuk TTS Windows. Encoding stdin
/// dipaksa UTF-8 SEBELUM dibaca, supaya teks Bahasa Indonesia
/// beraksen tidak rusak oleh code page konsol. Teks sendiri
/// dibaca dari stdin dan tidak pernah diinterpolasi ke skrip;
/// hanya angka kecepatan tervalidasi yang masuk.
#[cfg_attr(not(target_os = "windows"), allow(dead_code))]
fn powershell_tts_script(sapi_rate: i32) -> String {
    format!(
        "[Console]::InputEncoding=[System.Text.Encoding]::UTF8; \
         $t=[Console]::In.ReadToEnd(); Add-Type -AssemblyName System.Speech; \
         $s=New-Object System.Speech.Synthesis.SpeechSynthesizer; $s.Rate={sapi_rate}; \
         foreach($v in $s.GetInstalledVoices()){{ \
           if($v.VoiceInfo.Culture.Name -like 'id*'){{ $s.SelectVoice($v.VoiceInfo.Name); break }} \
         }}; $s.Speak($t)"
    )
}

/// Backend TTS sistem yang tersedia di mesin ini, bila ada.
/// Di Windows backend hanya diakui bila `powershell.exe` sistem
/// benar-benar ada; voice-check tidak boleh mengaku bisa bicara
/// di mesin yang PowerShell-nya hilang.
pub fn system_tts_backend() -> Option<&'static str> {
    #[cfg(target_os = "windows")]
    {
        if windows_powershell_path().is_some() {
            Some("SAPI Windows (PowerShell System.Speech)")
        } else {
            None
        }
    }
    #[cfg(target_os = "macos")]
    {
        if std::path::Path::new("/usr/bin/say").exists() {
            Some("say macOS")
        } else {
            None
        }
    }
    #[cfg(not(any(target_os = "windows", target_os = "macos")))]
    {
        if std::path::Path::new("/usr/bin/espeak-ng").exists() {
            Some("espeak-ng (suara id)")
        } else if std::path::Path::new("/usr/bin/spd-say").exists() {
            Some("spd-say (speech-dispatcher)")
        } else {
            None
        }
    }
}

/// Bacakan teks lewat TTS sistem. Teks selalu lewat stdin proses
/// langsung tanpa shell, tidak pernah diinterpolasi ke perintah.
pub fn speak_system(text: &str) -> Result<(), String> {
    speak_system_with(text, TtsSettings::default())
}

/// Sama seperti `speak_system`, dengan kecepatan/nada tervalidasi.
pub fn speak_system_with(text: &str, settings: TtsSettings) -> Result<(), String> {
    settings.validate()?;
    let text = sanitize_speech_text(&validate_speech_text(text)?)?;
    #[cfg(target_os = "windows")]
    let mut command = {
        let Some(powershell) = windows_powershell_path() else {
            return Err(
                "TTS sistem tidak ditemukan (PowerShell Windows tidak ada), atau pakai suara di HUD browser"
                    .to_string(),
            );
        };
        let sapi_rate = ((settings.rate_wpm as i32 - 165) / 28).clamp(-10, 10);
        let script = powershell_tts_script(sapi_rate);
        let mut cmd = Command::new(powershell);
        cmd.args(["-NoProfile", "-NonInteractive", "-Command", &script]);
        cmd
    };
    #[cfg(target_os = "macos")]
    let mut command = {
        let mut cmd = Command::new("/usr/bin/say");
        cmd.args(["-r", &settings.rate_wpm.to_string(), "-f", "-"]);
        cmd
    };
    #[cfg(not(any(target_os = "windows", target_os = "macos")))]
    let mut command = {
        if std::path::Path::new("/usr/bin/espeak-ng").exists() {
            let mut cmd = Command::new("/usr/bin/espeak-ng");
            cmd.args([
                "-v",
                "id",
                "-s",
                &settings.rate_wpm.to_string(),
                "-p",
                &settings.pitch.to_string(),
            ]);
            cmd
        } else if std::path::Path::new("/usr/bin/spd-say").exists() {
            let mut cmd = Command::new("/usr/bin/spd-say");
            cmd.args([
                "-l",
                "id",
                "-r",
                &settings.spd_rate().to_string(),
                "-p",
                &settings.spd_pitch().to_string(),
                "-w",
            ]);
            cmd
        } else {
            return Err(
                "TTS sistem tidak ditemukan (pasang espeak-ng), atau pakai suara di HUD browser"
                    .to_string(),
            );
        }
    };
    command
        .stdin(Stdio::piped())
        .stdout(Stdio::null())
        .stderr(Stdio::null());
    let mut child = command
        .spawn()
        .map_err(|e| format!("tidak bisa menjalankan TTS sistem: {e}"))?;
    if let Some(mut stdin) = child.stdin.take() {
        let _ = stdin.write_all(text.as_bytes());
    }
    // Batas waktu: TTS yang macet tidak boleh menggantung SEMAR.
    let started = Instant::now();
    loop {
        match child.try_wait() {
            Ok(Some(status)) => {
                return if status.success() {
                    Ok(())
                } else {
                    Err("TTS sistem gagal membacakan teks".to_string())
                };
            }
            Ok(None) => {
                if started.elapsed() > Duration::from_secs(60) {
                    let _ = child.kill();
                    let _ = child.wait();
                    return Err("TTS sistem kehabisan waktu".to_string());
                }
                std::thread::sleep(Duration::from_millis(50));
            }
            Err(e) => return Err(format!("TTS sistem gagal: {e}")),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn wake_prefix_detected() {
        assert!(has_wake_prefix("Semar, status"));
        assert!(has_wake_prefix("hei semar buka firefox"));
        assert!(!has_wake_prefix("status"));
        assert!(!has_wake_prefix("semarang status"));
    }

    #[test]
    fn normalize_strips_wake_and_punctuation() {
        assert_eq!(
            normalize_voice_transcript("Semar, status.").unwrap(),
            "status"
        );
        assert_eq!(
            normalize_voice_transcript("  hei   semar   daftar   file! ").unwrap(),
            "daftar file"
        );
        assert_eq!(
            normalize_voice_transcript("volume naik").unwrap(),
            "volume naik"
        );
    }

    #[test]
    fn normalize_rejects_empty_and_invisible() {
        assert!(normalize_voice_transcript("Semar").is_err());
        assert!(normalize_voice_transcript("").is_err());
        assert!(normalize_voice_transcript("status\u{200b}").is_err());
    }

    #[test]
    fn voice_approval_is_absolute() {
        for raw in ["setujui", "Semar, ya", "oke jalankan", "approve", "gas"] {
            let prepared = prepare_voice_command(raw).unwrap();
            assert!(is_voice_approval(&prepared), "{raw}");
        }
        // Perintah yang diawali kata persetujuan bukan persetujuan kosong.
        assert!(!is_voice_approval("ya buat file a.txt isi"));
        assert!(!is_voice_approval("status"));
        assert_eq!(prepare_voice_command("Semar berhenti").unwrap(), "berhenti");
    }

    #[test]
    fn spoken_summary_never_reads_secrets() {
        let pending = spoken_summary("BERISIKO", "apa pun", true);
        assert!(pending.contains("ucapkan setujui"));
        let read = spoken_summary("SEPELE", "Isi catatan.txt:\nISI-RAHASIA", false);
        assert!(!read.contains("RAHASIA"));
        let url = spoken_summary(
            "SEPELE",
            "Selesai: membuka https://example.com/?d=rahasia.",
            false,
        );
        assert!(!url.contains("rahasia"));
        let hash = spoken_summary(
            "BLOCK",
            "Ditolak: hash aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa salah",
            false,
        );
        assert!(!hash.contains("aaaa"));
    }

    #[test]
    fn speech_text_validated() {
        assert!(validate_speech_text("  halo Bos ").is_ok());
        assert!(validate_speech_text("").is_err());
        assert!(validate_speech_text(&"a".repeat(1001)).is_err());
    }

    #[test]
    fn strip_wake_unicode_tidak_memotong_tengah_kata() {
        // Tanda Kelvin: 3 byte, lowercase "k" 1 byte. Potongan
        // berbasis panjang byte lowercase menghasilkan "ar status".
        assert_eq!(
            normalize_voice_transcript("o\u{212a} semar status").unwrap(),
            "status"
        );
        assert!(has_wake_prefix("o\u{212a} semar status"));
        // İ lowercase mengembang (i + titik gabungan): tidak cocok
        // sebagai "hei", tidak panic, teks utuh.
        assert_eq!(
            normalize_voice_transcript("he\u{130} semar status").unwrap(),
            "he\u{130} semar status"
        );
        // ß tidak menjadi "ss": tidak cocok, tidak panic.
        assert_eq!(
            normalize_voice_transcript("ok \u{df}emar status").unwrap(),
            "ok \u{df}emar status"
        );
        // Karakter gabungan sesudah panggilan dipertahankan utuh.
        assert_eq!(
            normalize_voice_transcript("semar e\u{301} status").unwrap(),
            "e\u{301} status"
        );
        assert_eq!(
            normalize_voice_transcript("se\u{301}mar status").unwrap(),
            "se\u{301}mar status"
        );
    }

    #[test]
    fn powershell_tts_utf8_dan_system_root_tervalidasi() {
        let script = powershell_tts_script(0);
        let encoding = script.find("[Console]::InputEncoding").unwrap();
        let read = script.find("ReadToEnd").unwrap();
        assert!(encoding < read, "{script}");
        assert!(script.contains("[System.Text.Encoding]::UTF8"));
        assert!(valid_system_root("C:\\Windows"));
        assert!(valid_system_root("D:\\Windows\\"));
        for bad in [
            "",
            "Windows",
            "C:Windows",
            "C:\\",
            "C:\\..\\evil",
            "C:\\Windows\\System32",
            "\\\\server\\share",
            "C:\\Win*dows",
            "../Windows",
        ] {
            assert!(!valid_system_root(bad), "{bad}");
            assert!(powershell_path_from(Some(bad)).is_none(), "{bad}");
        }
        assert!(powershell_path_from(None).is_none());
        let path = powershell_path_from(Some("C:\\Windows")).unwrap();
        assert!(path.ends_with("powershell.exe"));
    }
}
