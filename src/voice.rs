//! Suara SEMAR: perintah suara Bos masuk, jawaban SEMAR bersuara.
//!
//! Keputusan pemilik: tidak ada izin di jalur mana pun. Suara
//! yang terdengar langsung menjalankan aksi persis yang disebut
//! (termasuk hapus, kata sandi, uang, URL lokal, shell, DevTools,
//! reset), sama seperti ketikan panel dan rencana bridge/AI.
//! Kata "setujui" tidak menyetujui apa pun karena tidak ada yang
//! menunggu. Yang belum persis adalah klarifikasi.
//!
//! Jalur utama di HUD browser: Web Speech API (SpeechRecognition
//! `id-ID` untuk mendengar, speechSynthesis `id-ID` untuk menjawab),
//! tanpa API key dan tanpa dependensi Rust. Modul ini memegang logika
//! murninya (normalisasi transkrip, ringkasan lisan aman) plus TTS
//! sistem untuk CLI `semar say`.

use std::io::Write;
use std::process::{Command, Stdio};
use std::time::{Duration, Instant};

use crate::command::{
    is_invisible_format, normalize_command_text, utterance_is_stop, wake_call_rest,
    MAX_COMMAND_BYTES,
};

/// Sumber perintah. Semua sumber langsung menjalankan aksi
/// persis tanpa izin; sumber hanya label audit.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CommandSource {
    Text,
    Voice,
    /// Langkah rencana Otak AI (AI). Internal saja: tidak bisa
    /// dipilih dari JSON/HUD.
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

/// Kata konfirmasi kosong. Ucapan yang seluruhnya kata-kata ini
/// tidak menjalankan apa pun: tidak ada aksi yang menunggu izin.
const VOICE_CONFIRM_WORDS: &[&str] = &[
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

/// Apakah transkrip diawali panggilan "Semar". Panggilan persis
/// (semar/semmar/semahr/semarrr, boleh didahului sapaan) selalu
/// panggilan; salah dengar kontekstual "smart"/"semart" hanya
/// panggilan bila diikuti perintah katalog dikenal ("smart buka
/// chrome"), bukan kata Inggris biasa ("smart tv", "be smart").
/// Dipakai mode dengar-terus di HUD; server tetap memeriksa ulang
/// lewat `prepare_voice_command`.
pub fn has_wake_prefix(raw: &str) -> bool {
    wake_call_rest(raw).is_some()
}

/// Normalisasi transkrip suara menjadi perintah teks lewat satu
/// helper bersama wake/parser (`normalize_command_text`): spasi/
/// tab/newline pemisah yang sama, awalan panggilan terlepas,
/// tanda baca akhir hanya dibuang dari dikte biasa, payload
/// literal persis, karakter kontrol/tak terlihat ditolak.
pub fn normalize_voice_transcript(raw: &str) -> Result<String, String> {
    // Darurat diperiksa SEBELUM batas panjang dan saringan
    // karakter: berhenti selalu lolos dari keadaan mana pun,
    // termasuk transkrip panjang atau berkarakter kontrol.
    if utterance_is_stop(raw) {
        return Ok("berhenti".to_string());
    }
    if raw.len() > MAX_COMMAND_BYTES {
        return Err("transkrip suara terlalu panjang".to_string());
    }
    if raw.trim().is_empty() {
        return Err("transkrip suara kosong".to_string());
    }
    normalize_command_text(raw).map_err(|reason| {
        if reason.contains("terlihat") || reason.contains("kontrol") {
            "transkrip suara mengandung karakter tak terlihat".to_string()
        } else {
            reason
        }
    })
}

/// Ucapan darurat berhenti: satu sumber kebenaran untuk server,
/// mesin, dan HUD. "jangan berhenti" bukan urgent.
pub fn is_urgent_voice(raw: &str) -> bool {
    normalize_voice_transcript(raw)
        .map(|c| c == "berhenti")
        .unwrap_or(false)
}

/// Apakah ucapan ini hanya kata konfirmasi kosong ("ya",
/// "setujui", "oke jalankan", "gas"). Ucapan yang memuat perintah
/// lain bukan konfirmasi kosong — itu perintah, parser yang menilai.
pub fn is_voice_confirm_word(normalized: &str) -> bool {
    let lower = normalized.to_lowercase();
    // Tanda baca pemisah tidak mengubah konfirmasi kosong:
    // "ya, oke" sama sahnya dengan "ya oke".
    let words: Vec<&str> = lower
        .split(|c: char| c.is_whitespace() || matches!(c, ',' | '.' | ':' | ';' | '!' | '?'))
        .filter(|w| !w.is_empty())
        .collect();
    // "jalankan" sendirian (mis. "Semar jalankan") adalah perintah
    // yang belum menyebut sasarannya, bukan konfirmasi kosong;
    // ia hanya konfirmasi bila ditemani kata konfirmasi lain
    // ("oke jalankan").
    !words.is_empty()
        && words.len() <= 4
        && words.iter().all(|w| VOICE_CONFIRM_WORDS.contains(w))
        && !(words.len() == 1 && words[0] == "jalankan")
        // Empat kata hanya untuk konfirmasi murni ("oke ya oke
        // gas"); frasa empat kata yang memuat kata kerja
        // "jalankan" dinilai perintah belum persis.
        && !(words.len() == 4 && words.contains(&"jalankan"))
}

/// Siapkan perintah dari transkrip suara. Mengembalikan perintah
/// teks yang siap masuk parser yang sama dengan input teks, atau
/// alasan klarifikasi.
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

const MAX_SPOKEN_CHARS: usize = 4000;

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
fn spoken_word_is_plain(word: &str, prev: Option<&str>, next: Option<&str>) -> bool {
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
            && number.len() <= 3
            && number.chars().all(|c| c.is_ascii_digit());
    }
    if core.chars().all(|c| c.is_ascii_digit()) {
        // Digit pendek (jumlah/klik/persen) boleh. Digit 4-6
        // berbentuk OTP/kode/PIN dan hanya boleh pada pola status
        // aman yang dikenal persis: tahun sesudah nama bulan atau
        // kata "tahun", dan durasi menit/detik dalam batas wajar
        // timer/jangan-ganggu. Di luar pola itu generik utuh.
        if core.len() <= 3 {
            return true;
        }
        if core.len() > 6 {
            return false;
        }
        let value: u32 = core.parse().unwrap_or(u32::MAX);
        let prev_word = prev
            .map(|w| {
                w.trim_matches(|c| matches!(c, '.' | ',' | ':' | ';' | '!' | '?' | '(' | ')'))
                    .to_lowercase()
            })
            .unwrap_or_default();
        let next_word = next
            .map(|w| {
                w.trim_matches(|c| matches!(c, '.' | ',' | ':' | ';' | '!' | '?' | '(' | ')'))
                    .to_lowercase()
            })
            .unwrap_or_default();
        const MONTHS: &[&str] = &[
            "januari",
            "februari",
            "maret",
            "april",
            "mei",
            "juni",
            "juli",
            "agustus",
            "september",
            "oktober",
            "november",
            "desember",
            "jan",
            "feb",
            "mar",
            "apr",
            "jun",
            "jul",
            "agu",
            "sep",
            "okt",
            "nov",
            "des",
            "tahun",
        ];
        if core.len() == 4 && (1900..=2199).contains(&value) && MONTHS.contains(&prev_word.as_str())
        {
            return true;
        }
        return match next_word.as_str() {
            "menit" => value <= 10_080,
            "detik" => value <= 604_800,
            _ => false,
        };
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
        "pasword",
        "passwd",
        "passcode",
        "passphrase",
        "pass",
        "pwd",
        "sandi",
        "secret",
        "rahasia",
        "token",
        "credential",
        "creds",
        "bearer",
        "authorization",
        "auth",
        "oauth",
        "cookie",
        "session",
        "private",
        "apikey",
        "kunci",
        "kode",
        "cvv",
        "cvc",
        "saldo",
        "rekening",
        "nik",
        "seed",
        "recovery",
        "mnemonic",
    ];
    // Stem tambahan yang hanya cocok di awal kata (termasuk
    // akhiran pemilik: kartuku, alamatnya, dompetku). Pencocokan
    // `contains` untuk "alamat" akan menelan kata biasa
    // "selamat", jadi stem ini tidak masuk daftar contains.
    const SECRET_STEMS_AWAL: &[&str] = &[
        "kartu", "ktp", "npwp", "debit", "kredit", "dompet", "alamat",
    ];
    // Label pendek rahasia juga dengan akhiran pemilik Bahasa
    // Indonesia: PINmu, OTPnya, JWTku, pinnya, dan seterusnya.
    let short_secret = ["otp", "pin", "jwt"].iter().any(|stem| {
        lower == *stem
            || ["nya", "ku", "mu"]
                .iter()
                .any(|suffix| lower == format!("{stem}{suffix}"))
    });
    !(SECRET_STEMS.iter().any(|stem| lower.contains(stem))
        || SECRET_STEMS_AWAL.iter().any(|stem| lower.starts_with(stem))
        || short_secret
        || matches!(
            lower.as_str(),
            "key" | "api" | "verifikasi" | "verification"
        ))
}

/// Rincian lisan: SEMAR membacakan rincian jawaban di layar,
/// bukan cuma bilang "rinciannya di layar" (perintah Bos).
/// Seluruh baris jawaban dibacakan, termasuk kegagalan,
/// klarifikasi, daftar, dan isi yang diminta Bos. Yang tetap
/// disembunyikan hanya kata berbentuk rahasia (token, kata
/// sandi, OTP, URL, path, hash): kata itu diganti
/// "disembunyikan", sisa rinciannya tetap dibacakan utuh.
/// Teks yang diketik tidak dibacakan ulang (bisa kata sandi).
pub fn spoken_summary(classification: &str, message: &str) -> String {
    let bersih: Vec<String> = message
        .lines()
        .map(str::trim)
        .filter(|line| !line.is_empty())
        .map(spoken_line_redacted)
        .collect();
    if bersih.is_empty() {
        return "Tidak ada rincian, Bos.".to_string();
    }
    let mut out = bersih.join("\n");
    let first_lower = out.to_lowercase();
    if classification == "KLARIFIKASI" && !first_lower.starts_with("belum jalan") {
        out = format!("Belum jalan, Bos. {out}");
    } else if classification == "GAGAL" && !first_lower.starts_with("gagal") {
        out = format!("Gagal, Bos. {out}");
    }
    truncate_spoken(&out)
}

/// Satu baris rincian siap dibacakan: kata polos apa adanya,
/// kata berbentuk rahasia diganti "disembunyikan" (berurutan
/// digabung satu), pasangan angka berurutan (bentuk OTP/kartu
/// terpecah spasi) ikut disembunyikan.
fn spoken_line_redacted(line: &str) -> String {
    if line.strip_prefix("Mengetik").is_some_and(|rest| {
        rest.is_empty() || rest.starts_with(|c: char| c.is_whitespace() || c == ':')
    }) {
        return "Teks sudah diketik, Bos.".to_string();
    }
    let words: Vec<&str> = line.split_whitespace().collect();
    let numeric = |word: &str| {
        let core = word
            .trim_matches(|c| matches!(c, '.' | ',' | ':' | ';' | '!' | '?' | '(' | ')'))
            .strip_suffix('%')
            .unwrap_or_else(|| {
                word.trim_matches(|c| matches!(c, '.' | ',' | ':' | ';' | '!' | '?' | '(' | ')'))
            });
        !core.is_empty() && core.chars().all(|c| c.is_ascii_digit())
    };
    let mut out: Vec<&str> = Vec::new();
    let mut sembunyikan_berikutnya = false;
    for (i, word) in words.iter().enumerate() {
        let prev = i.checked_sub(1).and_then(|j| words.get(j)).copied();
        let next = words.get(i + 1).copied();
        let pair_numeric =
            numeric(word) && (prev.is_some_and(numeric) || next.is_some_and(numeric));
        let polos = !pair_numeric && spoken_word_is_plain(word, prev, next);
        if polos && !sembunyikan_berikutnya {
            out.push(word);
        } else if out.last() != Some(&"disembunyikan") {
            out.push("disembunyikan");
        }
        // Kata sesudah label rahasia murni huruf ("pasword
        // kucing", "token abc") adalah nilai rahasianya sendiri:
        // ikut disembunyikan walau bentuknya kata biasa. Kata
        // pengisi di antara label dan nilai ("kata sandi saya
        // adalah kucing", "token baru saya yaitu anggrek")
        // tidak mematikan ikatan itu: pengisi ikut tersembunyi
        // dan kata polos pertama sesudahnya tetap nilai yang
        // disembunyikan. Pengisi penutup klausa (berakhir
        // . ! ? ;) tidak meneruskan ikatan ke klausa berikut.
        let inti =
            word.trim_matches(|c| matches!(c, '.' | ',' | ':' | ';' | '!' | '?' | '(' | ')'));
        let pengisi = !word
            .trim_end_matches(['\'', '"', ')'])
            .ends_with(['.', '!', '?', ';'])
            && (inti.is_empty()
                || matches!(inti, "=" | "-")
                || matches!(
                    inti.to_lowercase().as_str(),
                    "saya"
                        | "aku"
                        | "kamu"
                        | "anda"
                        | "adalah"
                        | "ialah"
                        | "yaitu"
                        | "yakni"
                        | "ini"
                        | "itu"
                        | "yang"
                        | "baru"
                        | "lama"
                ));
        sembunyikan_berikutnya = (sembunyikan_berikutnya && pengisi)
            || (!polos && !inti.is_empty() && inti.chars().all(|c| c.is_alphabetic()));
    }
    out.join(" ")
}

/// Profil suara SEMAR. Bawaan robot pria wayang Semar: nada
/// sangat rendah dan tempo lambat berwibawa, tetap jelas.
/// Bukan suara perempuan: pemilih suara HUD/SAPI menyaring
/// keras suara wanita (Gadis/Google Bahasa Indonesia/female/
/// wanita/perempuan dan sejenisnya) dan hanya memakai suara
/// pria (Andika/Ardi atau pria lain); bila tidak ada suara
/// pria, HUD jatuh ke subtitle dan SAPI gagal jujur, tidak
/// pernah memakai suara wanita. Suara normal dihapus
/// total (perintah Bos): tidak ada pilihan suara lain.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum VoiceProfile {
    #[default]
    Robot,
}

impl VoiceProfile {
    pub fn parse(value: &str) -> Option<Self> {
        match value.trim().to_ascii_lowercase().as_str() {
            "robot" => Some(Self::Robot),
            _ => None,
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            Self::Robot => "robot",
        }
    }

    /// Nada speechSynthesis HUD (skala 0..2). Audio keluaran
    /// speechSynthesis tidak bisa diakses WebAudio, jadi efek
    /// ring modulator atas suara TTS browser memang mustahil;
    /// karakter robot HUD datang dari nada sangat rendah ini
    /// plus bunyi servo WebAudio pendamping yang sangat pendek.
    pub fn hud_pitch(self) -> f32 {
        match self {
            Self::Robot => 0.1,
        }
    }

    /// Tempo speechSynthesis HUD (1 = normal).
    pub fn hud_rate(self) -> f32 {
        match self {
            Self::Robot => 0.72,
        }
    }

    pub fn settings(self) -> TtsSettings {
        match self {
            Self::Robot => TtsSettings {
                rate_wpm: 115,
                pitch: 5,
                profile: self,
            },
        }
    }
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
    /// Profil asal pengaturan ini (robot memakai perlakuan
    /// tambahan per backend, mis. SSML nada sangat rendah di
    /// SAPI Windows).
    pub profile: VoiceProfile,
}

impl Default for TtsSettings {
    fn default() -> Self {
        VoiceProfile::default().settings()
    }
}

impl TtsSettings {
    pub fn new(rate_wpm: u16, pitch: u8) -> Result<Self, String> {
        let settings = Self {
            rate_wpm,
            pitch,
            profile: VoiceProfile::Robot,
        };
        settings.validate()?;
        Ok(settings)
    }

    pub fn with_profile(mut self, profile: VoiceProfile) -> Self {
        self.profile = profile;
        self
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
    /// Pemetaan simetris terhadap pusat 165 wpm: batas bawah
    /// 80 wpm adalah -100 dan batas atas 450 wpm adalah 100,
    /// jadi separuh rentang bawah tidak terkompresi.
    pub fn spd_rate(&self) -> i32 {
        let rate = self.rate_wpm as i32;
        if rate <= 165 {
            ((rate - 165) * 100 / 85).clamp(-100, 100)
        } else {
            ((rate - 165) * 100 / 285).clamp(-100, 100)
        }
    }

    pub fn spd_pitch(&self) -> i32 {
        ((self.pitch as i32 - 50) * 2).clamp(-100, 100)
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
    // Ulangi sampai bersih: markup bersarang "[[a[[b]]c]]" tidak
    // boleh menyisakan potongan markup yang bisa dibaca backend.
    let mut no_markup = cleaned;
    while let Some(start) = no_markup.find("[[") {
        match no_markup[start..].find("]]") {
            Some(end) => {
                no_markup.replace_range(start..start + end + 2, " ");
            }
            None => {
                no_markup.truncate(start);
                break;
            }
        }
    }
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
    if bytes.len() < 4
        || !bytes[0].is_ascii_alphabetic()
        || bytes[1] != b':'
        || !matches!(bytes[2], b'\\' | b'/')
    {
        return false;
    }
    let folder = value[3..].trim_end_matches(['\\', '/']);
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
        std::path::Path::new(root.trim_end_matches(['\\', '/']))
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
#[cfg_attr(target_os = "windows", allow(dead_code))]
fn powershell_tts_script(sapi_rate: i32) -> String {
    powershell_tts_script_profile(sapi_rate, VoiceProfile::Robot)
}

/// Skrip SAPI per profil. Robot memakai SSML prosody nada
/// sangat rendah; teks pemilik di-escape XML oleh PowerShell
/// sendiri (SecurityElement.Escape) sebelum masuk SSML, jadi
/// teks tidak pernah menjadi markup. Teks tetap dari stdin.
fn powershell_tts_script_profile(sapi_rate: i32, profile: VoiceProfile) -> String {
    let _ = profile;
    let speak = "$e=[System.Security.SecurityElement]::Escape($t); \
             $s.SpeakSsml(\"<speak version='1.0' xmlns='http://www.w3.org/2001/10/synthesis' \
             xml:lang='id-ID'><prosody pitch='x-low' rate='-30%'>$e</prosody></speak>\")"
        .to_string();
    format!(
        "[Console]::InputEncoding=[System.Text.Encoding]::UTF8; \
         $t=[Console]::In.ReadToEnd(); Add-Type -AssemblyName System.Speech; \
         $s=New-Object System.Speech.Synthesis.SpeechSynthesizer; $s.Rate={sapi_rate}; \
         $pilih=$null; $priaLain=$null; \
         foreach($v in $s.GetInstalledVoices()){{ \
           $n=$v.VoiceInfo.Name; \
           if($v.VoiceInfo.Gender -eq 'Female' -or $n -match 'Gadis|Google Bahasa Indonesia|female|wanita|perempuan|Siti|Sari|Damayanti|Kartika|Putri|Dewi|Zira|Aria|Jenny|Michelle'){{ continue }} \
           $pria = ($v.VoiceInfo.Gender -eq 'Male' -or $n -match 'Andika|Ardi|David|Daniel|James|Ryan|Christopher|Eric|Guy|Brian|Roger|Steffan'); \
           if(-not $pria){{ continue }} \
           if($v.VoiceInfo.Culture.Name -like 'id*'){{ $pilih=$n; break }} \
           if(-not $priaLain){{ $priaLain=$n }} \
         }}; \
         if($pilih){{ $s.SelectVoice($pilih) }} elseif($priaLain){{ $s.SelectVoice($priaLain) }} else{{ [Console]::Error.WriteLine('tidak ada suara pria SAPI; SEMAR tidak memakai suara wanita'); exit 3 }}; {speak}"
    )
}

/// Cari executable TTS: lokasi sistem baku dulu, lalu PATH.
/// Distro menaruh espeak-ng/spd-say tidak selalu di /usr/bin
/// (mis. /usr/local/bin atau profil Nix), jadi backend tidak
/// boleh mengaku tidak ada hanya karena path bakunya kosong.
#[cfg_attr(target_os = "windows", allow(dead_code))]
fn find_tts_program(name: &str) -> Option<std::path::PathBuf> {
    fn executable(path: &std::path::Path) -> bool {
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            path.is_file()
                && std::fs::metadata(path)
                    .map(|meta| meta.permissions().mode() & 0o111 != 0)
                    .unwrap_or(false)
        }
        #[cfg(not(unix))]
        {
            path.is_file()
        }
    }
    for dir in ["/usr/bin", "/usr/local/bin", "/bin"] {
        let candidate = std::path::Path::new(dir).join(name);
        if executable(&candidate) {
            return Some(candidate);
        }
    }
    let path_var = std::env::var_os("PATH")?;
    std::env::split_paths(&path_var)
        .filter(|dir| {
            // PATH tidak boleh mengarahkan TTS ke binary bayangan
            // di folder relatif atau yang bisa ditulis semua orang
            // (mis. /tmp): hanya direktori absolut tepercaya.
            #[cfg(unix)]
            {
                use std::os::unix::fs::PermissionsExt;
                dir.is_absolute()
                    && std::fs::metadata(dir)
                        .map(|meta| meta.permissions().mode() & 0o002 == 0)
                        .unwrap_or(false)
            }
            #[cfg(not(unix))]
            {
                dir.is_absolute()
            }
        })
        .map(|dir| dir.join(name))
        .find(|candidate| executable(candidate))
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
        if find_tts_program("say").is_some() {
            Some("say macOS")
        } else {
            None
        }
    }
    #[cfg(not(any(target_os = "windows", target_os = "macos")))]
    {
        if find_tts_program("espeak-ng").is_some() {
            Some("espeak-ng (suara id)")
        } else if find_tts_program("spd-say").is_some() {
            Some("spd-say (speech-dispatcher)")
        } else {
            None
        }
    }
}

/// Bacakan teks lewat TTS sistem dengan profil bawaan robot.
/// Teks selalu lewat stdin proses langsung tanpa shell, tidak
/// pernah diinterpolasi ke perintah.
pub fn speak_system(text: &str) -> Result<(), String> {
    speak_system_with(text, TtsSettings::default())
}

/// Bacakan teks lewat TTS sistem dengan profil pilihan.
pub fn speak_system_profile(text: &str, profile: VoiceProfile) -> Result<(), String> {
    speak_system_with(text, profile.settings())
}

/// Sama seperti `speak_system`, dengan kecepatan/nada tervalidasi.
pub fn speak_system_with(text: &str, settings: TtsSettings) -> Result<(), String> {
    settings.validate()?;
    let text = sanitize_speech_text(&validate_speech_text(text)?)?;
    // macOS say: nada dasar sangat rendah untuk robot. Markup
    // ini ditambah sesudah sanitasi teks pemilik (markup dari
    // teks pemilik sendiri sudah dibuang sanitasi).
    #[cfg(target_os = "macos")]
    let text = format!("[[pbas 15]] {text}");
    #[cfg(target_os = "windows")]
    let mut command = {
        let Some(powershell) = windows_powershell_path() else {
            return Err(
                "TTS sistem tidak ditemukan (PowerShell Windows tidak ada), atau pakai suara di HUD browser"
                    .to_string(),
            );
        };
        let sapi_rate = ((settings.rate_wpm as i32 - 165) / 28).clamp(-10, 10);
        let script = powershell_tts_script_profile(sapi_rate, settings.profile);
        let mut cmd = Command::new(powershell);
        cmd.args(["-NoProfile", "-NonInteractive", "-Command", &script]);
        cmd
    };
    #[cfg(target_os = "macos")]
    let mut command = {
        let Some(say) = find_tts_program("say") else {
            return Err(
                "TTS sistem tidak ditemukan (say macOS tidak ada), atau pakai suara di HUD browser"
                    .to_string(),
            );
        };
        let mut cmd = Command::new(say);
        cmd.args(["-r", &settings.rate_wpm.to_string(), "-f", "-"]);
        cmd
    };
    #[cfg(not(any(target_os = "windows", target_os = "macos")))]
    let mut command = {
        if let Some(espeak) = find_tts_program("espeak-ng") {
            let mut cmd = Command::new(espeak);
            // Robot: varian suara laki-laki dalam m1 + nada
            // sangat rendah. Varian tak dikenal diabaikan
            // espeak-ng dengan aman (tetap bicara), jadi mesin
            // tanpa data varian tidak kehilangan suara.
            let voice = "id+m1";
            cmd.args([
                "-v",
                voice,
                "-s",
                &settings.rate_wpm.to_string(),
                "-p",
                &settings.pitch.to_string(),
            ]);
            cmd
        } else if let Some(spd_say) = find_tts_program("spd-say") {
            let mut cmd = Command::new(spd_say);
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
        if let Err(e) = stdin.write_all(text.as_bytes()) {
            // Teks tidak sampai ke TTS: jujur gagal, jangan mengaku
            // sudah dibacakan.
            drop(stdin);
            let _ = child.kill();
            let _ = child.wait();
            return Err(format!("TTS sistem gagal menerima teks: {e}"));
        }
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
        // SEMAR vs SMART kontekstual.
        assert!(has_wake_prefix("smart buka chrome"));
        assert!(has_wake_prefix("smart status"));
        assert!(has_wake_prefix("semart naikkan volume"));
        assert!(!has_wake_prefix("smart tv"));
        assert!(!has_wake_prefix("smart home"));
        assert!(!has_wake_prefix("be smart"));
        assert!(!has_wake_prefix("smart"));
        assert!(!has_wake_prefix("semart"));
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
    fn voice_confirm_word_is_empty() {
        for raw in ["setujui", "Semar, ya", "oke jalankan", "approve", "gas"] {
            let prepared = prepare_voice_command(raw).unwrap();
            assert!(is_voice_confirm_word(&prepared), "{raw}");
        }
        // Perintah yang diawali kata persetujuan bukan persetujuan kosong.
        assert!(!is_voice_confirm_word("ya buat file a.txt isi"));
        assert!(!is_voice_confirm_word("status"));
        assert_eq!(prepare_voice_command("Semar berhenti").unwrap(), "berhenti");
    }

    #[test]
    fn spoken_summary_never_reads_secrets() {
        let risky = spoken_summary("BERISIKO", "Selesai: file catatan.txt dibuat (3 byte).");
        assert!(!risky.contains("setujui"), "{risky}");
        let read = spoken_summary("SEPELE", "Isi catatan.txt:\nISI-RAHASIA");
        assert!(!read.contains("RAHASIA"));
        let url = spoken_summary("SEPELE", "Selesai: membuka https://example.com/?d=rahasia.");
        assert!(!url.contains("rahasia"));
        let hash = spoken_summary(
            "GAGAL",
            "Gagal: hash aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa salah",
        );
        assert!(!hash.contains("aaaa"));
        // Nilai kata polos sesudah label rahasia berjarak kata
        // pengisi tetap tidak dibacakan; rincian sesudah nilai
        // itu tetap tampil.
        for (pesan, terlarang) in [
            ("Kata sandi saya adalah kucing", "kucing"),
            ("password saya adalah melati", "melati"),
            ("token baru saya yaitu anggrek", "anggrek"),
            ("Kata sandi saya, adalah kucing", "kucing"),
        ] {
            let spoken = spoken_summary("SEPELE", pesan);
            assert!(!spoken.contains(terlarang), "{pesan} bocor jadi {spoken}");
        }
        let sesudah = spoken_summary(
            "SEPELE",
            "Kata sandi saya adalah kucing dan sudah tersimpan",
        );
        assert!(!sesudah.contains("kucing"), "{sesudah}");
        assert!(sesudah.contains("tersimpan"), "{sesudah}");
        // Kunci jawaban bukan label rahasia yang menelan klausa.
        let jawaban = spoken_summary("SEPELE", "kunci jawaban soal ini adalah H2O");
        assert!(jawaban.contains("soal"), "{jawaban}");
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
        assert!(valid_system_root("C:/Windows"));
        assert!(valid_system_root("C:/Windows/"));
        assert!(powershell_path_from(Some("C:/Windows"))
            .unwrap()
            .ends_with("powershell.exe"));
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
