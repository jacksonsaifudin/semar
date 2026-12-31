//! Memori berlapis lokal milik pemilik.
//!
//! Tiga lapisan: sesi (RAM saja, hilang saat proses berhenti),
//! preferensi, dan fakta (keduanya persisten di berkas internal
//! sandbox). Isi memori adalah data pemilik yang tidak tepercaya
//! sebagai instruksi: mengingat folder/aplikasi tidak memberi akses
//! apa pun, teks injeksi di dalam nilai tidak mengubah policy, dan
//! isi memori tidak pernah masuk payload bridge. Hanya perintah
//! pemilik langsung yang menulis; rencana AI, ekspansi alias,
//! perintah majemuk, dan follow-up ditolak di mesin. Konflik kunci
//! yang sama tidak pernah ditimpa diam-diam: pemilik harus memakai
//! perintah ubah eksplisit. Rahasia diredaksi sebelum disimpan dan
//! audit hanya mencatat hash kunci, bukan isi mentah.

use std::collections::BTreeMap;
use std::io::{Read, Write};
use std::path::{Path, PathBuf};

use crate::command::is_invisible_format;
use crate::routing::{fold_obfuscation, redact_sensitive};

pub const MEMORY_FILE: &str = ".semar-memori";
pub const MEMORY_MARKER_FILE: &str = ".semar-memori-epoch";
pub const MAX_KEY_BYTES: usize = 64;
pub const MAX_VALUE_BYTES: usize = 512;
pub const MAX_ENTRIES: usize = 256;
pub const MAX_TOTAL_BYTES: usize = 64 * 1024;
pub const MAX_MEMORY_FILE_BYTES: u64 = 128 * 1024;
pub const MAX_TTL_SECS: u64 = 365 * 24 * 3600;
/// Umur bawaan entri sesi bila pemilik tidak menyebut durasi.
pub const SESSION_DEFAULT_TTL_SECS: u64 = 12 * 3600;
/// Rentang field berkas persisten yang sah saat parse: waktu
/// tidak nol/tidak masa depan, TTL tidak melampaui batas yang
/// sama dengan jalur tulis, revisi/generasi tidak suntingan
/// ekstrem. Di luar rentang = berkas rusak fail-closed.
pub const MIN_ENTRY_UNIX: u64 = 946_684_800; // 2000-01-01 UTC
/// Toleransi jam mundur: entri sah yang dibuat sebelum jam
/// sistem dimundurkan (koreksi NTP/manual) tidak dikarantina
/// hanya karena timestamp-nya kini di masa depan. Masa depan
/// lebih jauh dari ini dikarantina tetapi barisnya dipertahankan
/// apa adanya pada simpan berikutnya (tidak terhapus diam-diam);
/// hanya 'perbaiki memori'/'hapus semua memori' eksplisit yang
/// membuangnya.
pub const MAX_CLOCK_SKEW_SECS: u64 = 366 * 24 * 3600;
pub const MAX_REVISION: u64 = 1_000_000;
pub const MAX_GENERATION: u64 = 10_000_000;

fn system_now_unix() -> u64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|duration| duration.as_secs())
        .unwrap_or(0)
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum MemoryLayer {
    Session,
    Preference,
    Fact,
}

impl MemoryLayer {
    pub fn key(&self) -> &'static str {
        match self {
            MemoryLayer::Session => "sesi",
            MemoryLayer::Preference => "preferensi",
            MemoryLayer::Fact => "fakta",
        }
    }
    pub fn label(&self) -> &'static str {
        match self {
            MemoryLayer::Session => "sesi",
            MemoryLayer::Preference => "preferensi",
            MemoryLayer::Fact => "fakta",
        }
    }
    pub fn parse(text: &str) -> Option<Self> {
        match text.trim().to_ascii_lowercase().as_str() {
            "sesi" | "session" | "sementara" => Some(MemoryLayer::Session),
            "preferensi" | "preference" | "kesukaan" => Some(MemoryLayer::Preference),
            "fakta" | "fact" | "tetap" => Some(MemoryLayer::Fact),
            _ => None,
        }
    }
    pub fn is_persistent(&self) -> bool {
        !matches!(self, MemoryLayer::Session)
    }
    /// Urutan bayangan saat kunci sama ada di beberapa lapisan:
    /// sesi menimpa preferensi, preferensi menimpa fakta.
    pub fn priority(&self) -> u8 {
        match self {
            MemoryLayer::Session => 0,
            MemoryLayer::Preference => 1,
            MemoryLayer::Fact => 2,
        }
    }
    pub const ALL: [MemoryLayer; 3] = [
        MemoryLayer::Session,
        MemoryLayer::Preference,
        MemoryLayer::Fact,
    ];
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MemoryKind {
    Text,
    FolderAlias,
    AppAlias,
}

impl MemoryKind {
    pub fn key(&self) -> &'static str {
        match self {
            MemoryKind::Text => "teks",
            MemoryKind::FolderAlias => "folder",
            MemoryKind::AppAlias => "aplikasi",
        }
    }
    pub fn label(&self) -> &'static str {
        match self {
            MemoryKind::Text => "teks",
            MemoryKind::FolderAlias => "alias folder",
            MemoryKind::AppAlias => "alias aplikasi",
        }
    }
    pub fn parse(text: &str) -> Option<Self> {
        match text.trim().to_ascii_lowercase().as_str() {
            "teks" | "text" => Some(MemoryKind::Text),
            "folder" | "direktori" => Some(MemoryKind::FolderAlias),
            "aplikasi" | "app" | "application" => Some(MemoryKind::AppAlias),
            _ => None,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MemoryEntry {
    pub layer: MemoryLayer,
    pub kind: MemoryKind,
    pub key: String,
    pub value: String,
    pub created_unix: u64,
    pub updated_unix: u64,
    pub expires_unix: Option<u64>,
    pub revision: u64,
}

impl MemoryEntry {
    pub fn is_expired(&self, now_unix: u64) -> bool {
        self.expires_unix.is_some_and(|expires| now_unix >= expires)
    }
    /// Baris penjelajah memori untuk pemilik. Kunci dan nilai
    /// ditampilkan teredaksi + tersanitasi, tidak pernah sebagai
    /// instruksi dan tidak pernah membocorkan rahasia mentah
    /// walau entri dibangun di luar jalur simpan.
    pub fn display_line(&self, now_unix: u64) -> String {
        let expiry = match self.expires_unix {
            Some(expires) if expires > now_unix => {
                format!(", kedaluwarsa dalam {}", format_ttl(expires - now_unix))
            }
            Some(_) => ", kedaluwarsa".to_string(),
            None => String::new(),
        };
        format!(
            "- [{}] {} ({}) = {} (revisi {}{})",
            self.layer.label(),
            display_memory_text(&self.key),
            self.kind.label(),
            display_memory_text(&self.value),
            self.revision,
            expiry
        )
    }
    pub fn audit_detail(&self, event_kind: &str) -> String {
        format!(
            "kind={} layer={} type={} key_hash={} bytes={} revision={}",
            event_kind,
            self.layer.key(),
            self.kind.key(),
            key_hash(&self.key),
            self.value.len(),
            self.revision
        )
    }
}

pub fn format_ttl(secs: u64) -> String {
    if secs % (24 * 3600) == 0 && secs >= 24 * 3600 {
        format!("{} hari", secs / (24 * 3600))
    } else if secs % 3600 == 0 && secs >= 3600 {
        format!("{} jam", secs / 3600)
    } else if secs % 60 == 0 && secs >= 60 {
        format!("{} menit", secs / 60)
    } else {
        format!("{secs} detik")
    }
}

/// Teks memori untuk tampilan: redaksi yang sama dengan jalur
/// simpan (`redact_value`) lalu sanitasi kontrol/format. Nilai
/// aksi yang masih mentah ("token=abc123", "sk-...") tidak
/// pernah tampil apa adanya; nilai tersimpan yang sudah
/// teredaksi tetap sama (redaksi idempoten). Ini hanya
/// tampilan: `canonical_fields` tetap mentah untuk sidik hash
/// pengikat persetujuan.
fn display_memory_text(text: &str) -> String {
    sanitize_memory_text(&redact_value(text).0)
}

/// Escape karakter kontrol/format sebelum nilai memori tampil,
/// supaya isi tersimpan tidak menipu terminal/HUD.
pub fn sanitize_memory_text(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    for c in text.chars() {
        if c.is_control() || is_invisible_format(c) {
            out.push_str(&format!("\\u{{{:04x}}}", c as u32));
        } else {
            out.push(c);
        }
    }
    out
}

/// Hash kunci untuk audit: kunci mentah (bisa memuat nama pribadi)
/// tidak pernah masuk log.
pub fn key_hash(key: &str) -> String {
    crate::sha256::sha256_hex(format!("semar-memori-kunci-v1\n{key}").as_bytes())[..16].to_string()
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum MemoryError {
    Invalid(String),
    Conflict {
        layer: MemoryLayer,
        key: String,
        existing_value: String,
    },
    NotFound(String),
    Ambiguous(String),
    Limit(String),
    Broken(String),
}

impl std::fmt::Display for MemoryError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            MemoryError::Invalid(reason)
            | MemoryError::NotFound(reason)
            | MemoryError::Ambiguous(reason)
            | MemoryError::Limit(reason)
            | MemoryError::Broken(reason) => write!(f, "{reason}"),
            MemoryError::Conflict {
                layer,
                key,
                existing_value,
            } => write!(
                f,
                "memori {} '{}' sudah ada dengan nilai '{}'; tidak ditimpa diam-diam. \
                 Pakai 'ubah memori {key} menjadi <nilai baru>' bila memang mau diganti",
                layer.label(),
                sanitize_memory_text(key),
                sanitize_memory_text(existing_value)
            ),
        }
    }
}

impl std::error::Error for MemoryError {}

fn invalid(reason: impl Into<String>) -> MemoryError {
    MemoryError::Invalid(reason.into())
}

/// Normalisasi kunci memori: huruf kecil, spasi diringkas, tanda
/// baca akhir dibuang. Kunci rahasia (sandi/token/...) ditolak:
/// memori bukan brankas kredensial.
pub fn normalize_key(raw: &str) -> Result<String, MemoryError> {
    let trimmed = raw
        .trim()
        .trim_matches(|c| matches!(c, '"' | '\''))
        .trim()
        .trim_end_matches(['.', '!', '?'])
        .trim();
    if trimmed.is_empty() {
        return Err(invalid("kunci memori kosong"));
    }
    if trimmed.len() > MAX_KEY_BYTES {
        return Err(invalid(format!(
            "kunci memori maksimal {MAX_KEY_BYTES} byte"
        )));
    }
    if trimmed
        .chars()
        .any(|c| c.is_control() || is_invisible_format(c))
    {
        return Err(invalid(
            "kunci memori mengandung karakter kontrol/tak terlihat",
        ));
    }
    let lowered = trimmed.to_lowercase();
    let key = lowered.split_whitespace().collect::<Vec<_>>().join(" ");
    // Batas dinilai sesudah normalisasi: lowercase Unicode bisa
    // memperpanjang byte kunci melewati batas walau bentuk
    // mentahnya pas, dan kunci seperti itu tidak boleh tersimpan
    // lalu ditolak saat dimuat ulang.
    if key.len() > MAX_KEY_BYTES {
        return Err(invalid(format!(
            "kunci memori maksimal {MAX_KEY_BYTES} byte sesudah normalisasi"
        )));
    }
    if key.is_empty() || !key.chars().any(|c| c.is_alphanumeric()) {
        return Err(invalid("kunci memori wajib memuat huruf/angka"));
    }
    if !key
        .chars()
        .all(|c| c.is_alphanumeric() || matches!(c, ' ' | '-' | '_' | '.'))
    {
        return Err(invalid(
            "kunci memori hanya huruf/angka/spasi/strip/garis bawah/titik",
        ));
    }
    // Kunci berlabel rahasia ditolak walau disamarkan leet/Unicode:
    // penilaian memakai lipatan obfuskasi yang sama dengan routing.
    // Leet angka/simbol dilipat juga: p4ssw0rd/t0k3n/s4ndi adalah
    // label rahasia yang sama.
    let folded: String = fold_obfuscation(&key)
        .chars()
        .map(|c| match c {
            '4' | '@' => 'a',
            '0' => 'o',
            '3' => 'e',
            '1' | '!' => 'i',
            '5' | '$' => 's',
            '7' => 't',
            other => other,
        })
        .collect();
    const SECRET_KEY_WORDS: &[&str] = &[
        "password",
        "passwd",
        "sandi",
        "otp",
        "token",
        "secret",
        "rahasia",
        "apikey",
        "pin",
        "ktp",
        "nik",
        "cvv",
        "credential",
        "kredensial",
        "mnemonic",
        "passphrase",
        "pwd",
        "cookie",
        "passcode",
        "bearer",
        "authorization",
        "auth",
        "pasword",
        "paswrod",
        "passwrod",
    ];
    // Frasa label majemuk dinilai per pasangan kata bersebelahan
    // sesudah pemisahnya dibuang, supaya "api-key", "api_key",
    // "api.key", dan "api key" adalah label yang sama; begitu
    // pula "pass-word", "seed-phrase", "kunci api", "frasa
    // benih", dan "session cookie"/"cookie sesi". Pasangan kata
    // (bukan substring bebas) menjaga "kunci apik" tetap sah.
    const SECRET_KEY_PHRASES: &[&str] = &[
        "apikey",
        "privatekey",
        "seedphrase",
        "password",
        "katasandi",
        "kunciapi",
        "kunciprivat",
        "kuncipribadi",
        "frasabenih",
        "benihfrasa",
        "sessioncookie",
        "cookiesession",
        "cookiesesi",
        "sesicookie",
        "sessionid",
        "kodeverifikasi",
        "kodeotp",
        "kodeakses",
        "koderahasia",
        "kodekeamanan",
        "kodebrankas",
        "pinbrankas",
        "sandibrankas",
        "kunciwifi",
        "kunciakses",
        "securitycode",
    ];
    // Penanda milik menempel ("otpku", "pinku", "tokennya")
    // tidak menyamarkan labelnya; batang sesudah penanda dibuang
    // dinilai sebagai kata utuh, jadi "pintu" tetap bukan "pin".
    fn stem(word: &str) -> &str {
        ["ku", "mu", "nya"]
            .iter()
            .find_map(|suffix| word.strip_suffix(suffix))
            .filter(|stem| !stem.is_empty())
            .unwrap_or(word)
    }
    let words: Vec<&str> = folded
        .split(|c: char| !c.is_alphanumeric())
        .filter(|w| !w.is_empty())
        .collect();
    let secret = words.iter().any(|word| {
        SECRET_KEY_WORDS.contains(word)
            || SECRET_KEY_WORDS.contains(&stem(word))
            || SECRET_KEY_PHRASES.contains(&stem(word))
            || SECRET_KEY_WORDS
                .iter()
                .any(|root| root.len() >= 5 && word.contains(root))
    }) || words.windows(2).any(|pair| {
        let joined = format!("{}{}", stem(pair[0]), stem(pair[1]));
        SECRET_KEY_PHRASES.contains(&joined.as_str())
            || joined
                .strip_suffix('s')
                .is_some_and(|singular| SECRET_KEY_PHRASES.contains(&singular))
    });
    // Label majemuk yang hanya rahasia dalam konteks kredensial:
    // "kata kunci wifi" dan "pass wifi" adalah sandi, sedangkan
    // "kata kunci pelajaran" dan "boarding pass" wajar. Konteks
    // dinilai dari kata lain di kunci yang sama.
    const CREDENTIAL_CONTEXT: &[&str] = &[
        "wifi",
        "akun",
        "email",
        "bank",
        "hp",
        "server",
        "api",
        "aplikasi",
        "app",
        "router",
        "hotspot",
        "jaringan",
        "login",
        "atm",
        "kartu",
        "dompet",
        "wallet",
        "brankas",
        "gmail",
        "google",
        "facebook",
        "instagram",
        "telegram",
        "whatsapp",
        "modem",
    ];
    let stems: Vec<&str> = words.iter().map(|word| stem(word)).collect();
    let has_context = stems.iter().any(|word| CREDENTIAL_CONTEXT.contains(word));
    let kata_kunci = stems.windows(2).any(|pair| pair == ["kata", "kunci"]);
    let secret = secret
        || (kata_kunci && (stems.len() == 2 || has_context))
        || (stems.contains(&"pass") && (stems.len() == 1 || has_context));
    if secret {
        return Err(invalid(
            "kunci memori berlabel rahasia ditolak; memori bukan tempat sandi/token",
        ));
    }
    Ok(key)
}

/// Apakah kunci memori berlabel rahasia (sandi/token/...):
/// penilaian yang sama dengan penolakan `normalize_key`. Recall
/// kunci seperti ini berlabel BERISIKO, bukan SEPELE: yang
/// diminta rahasia, walau mesin tetap menolak jujur karena
/// memori bukan tempat sandi dan tidak ada nilai yang
/// ditampilkan atau dibacakan.
pub fn kunci_berlabel_rahasia(key: &str) -> bool {
    matches!(
        normalize_key(key),
        Err(MemoryError::Invalid(reason)) if reason.contains("berlabel rahasia")
    )
}

/// Bentuk kunci telanjang yang tampak seperti kredensial: diredaksi
/// utuh walau tanpa label, supaya nilai rahasia tidak tersimpan.
fn looks_like_bare_secret(token: &str) -> bool {
    let token = token.trim_matches(|c: char| {
        matches!(
            c,
            '(' | ')' | '[' | ']' | '{' | '}' | '<' | '>' | '"' | '\'' | ',' | ';'
        )
    });
    if token.len() < 8 {
        return false;
    }
    const PREFIXES: &[(&str, usize)] = &[
        ("sk-", 6),
        ("sk_live_", 6),
        ("sk_test_", 6),
        ("rk_live_", 6),
        ("pk_live_", 6),
        ("xoxb-", 6),
        ("xoxp-", 6),
        ("glpat-", 6),
        ("hf_", 16),
        ("npm_", 16),
        ("gsk_", 16),
        ("ghp_", 6),
        ("gho_", 6),
        ("github_pat_", 6),
        ("semar_bridge_", 16),
        ("semar_muse_", 16),
        ("semar_mandor_", 16),
    ];
    let lower = fold_obfuscation(token);
    if PREFIXES.iter().any(|(prefix, min_rest)| {
        lower.starts_with(prefix) && lower.len() >= prefix.len() + min_rest
    }) {
        return true;
    }
    if (lower.starts_with("akia") || lower.starts_with("aiza")) && lower.len() >= 16 {
        return true;
    }
    if lower.starts_with("eyj") && lower.matches('.').count() == 2 && lower.len() >= 30 {
        return true;
    }
    if lower.len() >= 32 && lower.bytes().all(|b| b.is_ascii_hexdigit()) {
        return true;
    }
    false
}

/// Kata kendali persetujuan/berhenti: tidak pernah jadi nilai
/// alias, supaya resolusi memori tidak bisa menyelundupkan kata
/// jalur suara ("jalankan browserku" -> "jalankan
/// setujui"). Dinilai sesudah lipatan obfuskasi dan pemisah
/// dibuang, jadi "setuju-i"/homoglyph ikut tertolak.
pub fn is_control_word(value: &str) -> bool {
    let folded: String = fold_obfuscation(value.trim())
        .chars()
        .filter(|c| c.is_alphanumeric())
        .collect();
    matches!(
        folded.as_str(),
        "setujui"
            | "setuju"
            | "batalkan"
            | "batal"
            | "berhenti"
            | "ya"
            | "tidak"
            | "stop"
            | "cancel"
            | "approve"
            | "approved"
            | "lanjutkan"
            | "ulangi"
            | "undo"
            | "reset"
            | "pulihkan"
    )
}

/// Apakah hasil redaksi pasti bersih: tidak ada token bebas
/// sesudah penanda redaksi yang bisa jadi rahasia asli yang
/// tertinggal ("password saya hunter9" -> "password [direduksi]
/// hunter9" tidak pasti dan wajib ditolak utuh, bukan diklaim
/// diredaksi). Token sesudah batas field (, ; & |) adalah field
/// lain; kata waktu/penutup yang dikenal sesudah bentuk
/// descriptor tanpa delimiter/kopula ("reset password akun
/// email besok") bukan bagian rahasia. Sesudah delimiter/kopula
/// eksplisit ("password adalah X besok") token apa pun sesudah
/// nilai membuat rentang rahasia tidak pasti.
fn redaction_is_certain(redacted: &str) -> bool {
    const SAFE_TRAILING: &[&str] = &[
        "besok", "lusa", "kemarin", "sekarang", "nanti", "lagi", "dulu", "saja", "ya", "tolong",
        "segera", "selesai", "dibahas", "hari", "ini", "itu", "pagi", "siang", "sore", "malam",
        "senin", "selasa", "rabu", "kamis", "jumat", "sabtu", "minggu", "depan", "today",
        "tomorrow", "later", "please", "now", "done",
    ];
    for marker in ["[direduksi]", "<redacted>"] {
        let mut search_from = 0usize;
        while let Some(offset) = redacted[search_from..].find(marker) {
            let at = search_from + offset;
            let after = &redacted[at + marker.len()..];
            // Penanda menempel token ("[direduksi]xyz"): rentang
            // aslinya tidak jelas.
            if after
                .chars()
                .next()
                .is_some_and(|c| c.is_alphanumeric() || c == '_')
            {
                return false;
            }
            // Label + kata pengantar posesif ("password saya X")
            // diredaksi routing/receipt, tetapi memori menolak
            // utuh: rentang nilai sesudah pengantar tidak pasti.
            {
                let before = redacted[..at].to_ascii_lowercase();
                let segment = before
                    .rsplit([',', ';', '&', '|'])
                    .next()
                    .unwrap_or(&before);
                let intro = [
                    " saya ", " aku ", " milik ", " untuk ", " buat ", " the ", " my ",
                ]
                .iter()
                .any(|word| segment.contains(word));
                let explicit = segment.contains(" adalah ")
                    || segment.contains(" is ")
                    || segment.contains(" yaitu ");
                if intro && !explicit {
                    return false;
                }
            }
            let rest = after.trim_start_matches([' ', '\t', ')', ']', '}', '>', '"', '\'', '`']);
            if rest.is_empty() || rest.starts_with([',', ';', '&', '|']) {
                search_from = at + marker.len();
                continue;
            }
            if !rest
                .chars()
                .next()
                .is_some_and(|c| c.is_alphanumeric() || c == '_')
            {
                search_from = at + marker.len();
                continue;
            }
            let before = &redacted[..at];
            let segment = before
                .rsplit([',', ';', '&', '|'])
                .next()
                .unwrap_or(before)
                .to_ascii_lowercase();
            let explicit = segment.contains(" adalah ")
                || segment.contains(" is ")
                || segment.contains(" yaitu ")
                || segment.contains('=')
                || segment.contains(':');
            if explicit {
                return false;
            }
            let trailing_words: Vec<String> = rest
                .split(|c: char| !c.is_alphanumeric())
                .filter(|word| !word.is_empty())
                .map(fold_obfuscation)
                .collect();
            if trailing_words.is_empty()
                || !trailing_words
                    .iter()
                    .all(|word| SAFE_TRAILING.contains(&word.as_str()))
            {
                return false;
            }
            search_from = at + marker.len();
        }
    }
    true
}

/// Validasi + redaksi nilai sebelum simpan. Mengembalikan nilai
/// yang boleh disimpan dan apakah redaksi mengubahnya. Nilai
/// berlabel rahasia yang redaksinya tidak pasti ditolak utuh;
/// batas byte dinilai sesudah redaksi, bukan sebelumnya.
pub fn validate_value(kind: MemoryKind, raw: &str) -> Result<(String, bool), MemoryError> {
    let value = raw.trim();
    if value.is_empty() {
        return Err(invalid("nilai memori kosong"));
    }
    if value.len() > MAX_VALUE_BYTES {
        return Err(MemoryError::Limit(format!(
            "nilai memori maksimal {MAX_VALUE_BYTES} byte"
        )));
    }
    if value
        .chars()
        .any(|c| c.is_control() || is_invisible_format(c))
    {
        return Err(invalid(
            "nilai memori mengandung karakter kontrol/tak terlihat",
        ));
    }
    let checked = |redacted: String, changed: bool| -> Result<(String, bool), MemoryError> {
        if !redaction_is_certain(&redacted) {
            return Err(invalid(
                "nilai memuat label rahasia yang tidak bisa diredaksi dengan pasti; \
                 ditolak utuh, memori bukan tempat sandi/token. Tulis ulang tanpa nilai rahasianya",
            ));
        }
        if redacted.len() > MAX_VALUE_BYTES {
            return Err(MemoryError::Limit(format!(
                "nilai memori maksimal {MAX_VALUE_BYTES} byte sesudah redaksi"
            )));
        }
        Ok((redacted, changed))
    };
    match kind {
        MemoryKind::AppAlias => {
            let name = value.to_ascii_lowercase();
            if name.split_whitespace().count() != 1
                || !name
                    .chars()
                    .all(|c| c.is_ascii_alphanumeric() || matches!(c, '-' | '_'))
            {
                return Err(invalid(
                    "alias aplikasi wajib satu nama aplikasi [a-z0-9-_]",
                ));
            }
            if is_control_word(&name) {
                return Err(invalid(
                    "alias aplikasi tidak boleh kata kendali (setujui/batalkan/berhenti dan sejenisnya)",
                ));
            }
            Ok((name, false))
        }
        MemoryKind::FolderAlias => {
            if value.split_whitespace().count() == 1 && is_control_word(value) {
                return Err(invalid(
                    "alias folder tidak boleh kata kendali (setujui/batalkan/berhenti dan sejenisnya)",
                ));
            }
            if value.contains("://")
                || value
                    .chars()
                    .any(|c| matches!(c, ';' | '|' | '&' | '$' | '`' | '<' | '>' | '"' | '\''))
            {
                return Err(invalid(
                    "alias folder wajib nama folder terdaftar atau path polos tanpa metakarakter shell",
                ));
            }
            // Wilayah operasional Windows pun boleh jadi alias
            // folder: resolusinya BERISIKO (label audit) langsung jalan path persis.
            let (redacted, changed) = redact_value(value);
            checked(redacted, changed)
        }
        MemoryKind::Text => {
            let (redacted, changed) = redact_value(value);
            if redacted.trim().is_empty() {
                return Err(invalid("nilai memori kosong sesudah redaksi"));
            }
            checked(redacted, changed)
        }
    }
}

/// Penanda redaksi literal dari input segar ditolak: penanda
/// hanya sah sebagai hasil redaksi tersimpan, bukan sertifikat
/// palsu yang ditempel pengguna sesudah rahasia mentah
/// ("Hunter9! [direduksi]"). Jalur muat berkas tidak memakai
/// cek ini; nilai tersimpan teredaksi tetap terbaca.
pub fn reject_literal_redaction_marker(value: &str) -> Result<(), MemoryError> {
    if value.contains("[direduksi]") || value.contains("<redacted>") {
        return Err(invalid(
            "nilai memuat penanda redaksi literal; tulis ulang tanpa penanda dan tanpa nilai rahasianya",
        ));
    }
    Ok(())
}

/// Penilaian gabungan kunci+nilai: kunci konteks kredensial
/// ("wifi", "email kantor", "bank") dengan nilai satu token
/// mirip rahasia ditolak walau masing-masing sendiri tampak
/// lolos. Alamat email dan kata biasa tetap sah.
pub fn validate_key_value(key: &str, kind: MemoryKind, value: &str) -> Result<(), MemoryError> {
    if kind != MemoryKind::Text {
        return Ok(());
    }
    const CONTEXT: &[&str] = &[
        "wifi", "email", "bank", "server", "hp", "router", "hotspot", "jaringan", "login", "atm",
    ];
    let key_words: Vec<String> = key
        .split(|c: char| !c.is_alphanumeric())
        .filter(|word| !word.is_empty())
        .map(fold_obfuscation)
        .collect();
    if !key_words
        .iter()
        .any(|word| CONTEXT.contains(&word.as_str()))
    {
        return Ok(());
    }
    let value = value.trim();
    let single_token = !value.contains(char::is_whitespace);
    let email_shaped =
        value.contains('@') && value.rsplit('@').next().is_some_and(|d| d.contains('.'));
    let looks_secret = single_token
        && !email_shaped
        && value.len() >= 6
        && value.chars().all(|c| {
            c.is_ascii_alphanumeric()
                || matches!(
                    c,
                    '!' | '@'
                        | '#'
                        | '$'
                        | '%'
                        | '^'
                        | '&'
                        | '*'
                        | '('
                        | ')'
                        | '_'
                        | '+'
                        | '-'
                        | '='
                )
        })
        && value.chars().any(|c| c.is_ascii_digit())
        && value.chars().any(|c| c.is_ascii_alphabetic());
    if looks_secret {
        return Err(invalid(
            "kunci konteks kredensial dengan nilai mirip rahasia ditolak; memori bukan tempat sandi/token",
        ));
    }
    Ok(())
}

fn redact_value(value: &str) -> (String, bool) {
    let labelled = redact_sensitive(value);
    let mut changed = labelled != value;
    let mut out = String::with_capacity(labelled.len());
    for (index, token) in labelled.split(' ').enumerate() {
        if index > 0 {
            out.push(' ');
        }
        if looks_like_bare_secret(token) {
            out.push_str("<redacted>");
            changed = true;
        } else {
            out.push_str(token);
        }
    }
    (out, changed)
}

/// Aksi memori bertipe dari perintah pemilik.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum MemoryAction {
    Remember {
        layer: MemoryLayer,
        kind: MemoryKind,
        key: String,
        value: String,
        ttl_secs: Option<u64>,
    },
    Update {
        layer: Option<MemoryLayer>,
        key: String,
        value: String,
        ttl_secs: Option<u64>,
    },
    Recall {
        layer: Option<MemoryLayer>,
        key: String,
    },
    List {
        layer: Option<MemoryLayer>,
        explorer: bool,
    },
    Forget {
        layer: Option<MemoryLayer>,
        key: String,
    },
    Repair,
    Wipe,
}

impl MemoryAction {
    pub fn kind_str(&self) -> &'static str {
        match self {
            MemoryAction::Remember { .. } => "memory_remember",
            MemoryAction::Update { .. } => "memory_update",
            MemoryAction::Recall { .. } => "memory_recall",
            MemoryAction::List { .. } => "memory_list",
            MemoryAction::Forget { .. } => "memory_forget",
            MemoryAction::Repair => "memory_repair",
            MemoryAction::Wipe => "memory_wipe",
        }
    }
    pub fn is_write(&self) -> bool {
        matches!(
            self,
            MemoryAction::Remember { .. }
                | MemoryAction::Update { .. }
                | MemoryAction::Forget { .. }
                | MemoryAction::Repair
                | MemoryAction::Wipe
        )
    }
    pub fn is_risky(&self) -> bool {
        // Tulis selalu berisiko; baca berisiko hanya bila kunci
        // yang diminta berlabel rahasia ("apa password wifi
        // saya?"), supaya labelnya BERISIKO dan caption/ucapan
        // memperlakukannya sebagai rahasia. Recall biasa tetap
        // sepele.
        self.is_write()
            || matches!(self, MemoryAction::Recall { key, .. } if kunci_berlabel_rahasia(key))
    }
    /// Tampilan persis aksi untuk pemilik/audit: kunci dan nilai
    /// semua cabang lewat `display_memory_text`, jadi rahasia
    /// mentah di nilai (Remember/Update) maupun kunci
    /// (Recall/Forget) tidak pernah tampil. Cabang tanpa
    /// kunci/nilai (List/Repair/Wipe) tidak memuat isi memori.
    pub fn display_exact(&self) -> String {
        match self {
            MemoryAction::Remember {
                layer,
                kind,
                key,
                value,
                ttl_secs,
            } => format!(
                "simpan memori {} {} '{}' = {}{} (memori bukan izin; rahasia diredaksi sebelum simpan)",
                layer.label(),
                kind.label(),
                display_memory_text(key),
                display_memory_text(value),
                ttl_secs
                    .map(|ttl| format!(" selama {}", format_ttl(ttl)))
                    .unwrap_or_default()
            ),
            MemoryAction::Update {
                layer,
                key,
                value,
                ttl_secs,
            } => format!(
                "ubah memori{} '{}' menjadi {}{}",
                layer
                    .map(|layer| format!(" {}", layer.label()))
                    .unwrap_or_default(),
                display_memory_text(key),
                display_memory_text(value),
                ttl_secs
                    .map(|ttl| format!(" selama {}", format_ttl(ttl)))
                    .unwrap_or_default()
            ),
            MemoryAction::Recall { layer, key } => format!(
                "lihat memori{} '{}'",
                layer
                    .map(|layer| format!(" {}", layer.label()))
                    .unwrap_or_default(),
                display_memory_text(key)
            ),
            MemoryAction::List { layer, explorer } => format!(
                "{} memori{}",
                if *explorer { "jelajahi" } else { "lihat" },
                layer
                    .map(|layer| format!(" {}", layer.label()))
                    .unwrap_or_default()
            ),
            MemoryAction::Forget { layer, key } => format!(
                "lupakan memori{} '{}' (hanya entri memori itu, bukan berkas)",
                layer
                    .map(|layer| format!(" {}", layer.label()))
                    .unwrap_or_default(),
                display_memory_text(key)
            ),
            MemoryAction::Repair => {
                "perbaiki memori: buang entri karantina yang rusak, entri sehat tetap \
                 hidup, lalu verifikasi muat ulang (bukan berkas lain)"
                    .to_string()
            }
            MemoryAction::Wipe => {
                "hapus SEMUA memori sesi/preferensi/fakta dan verifikasi kosong \
                 (bukan berkas lain)"
                    .to_string()
            }
        }
    }
    /// Field kanonik tetap mentah persis, termasuk nilai yang
    /// memuat rahasia: hanya dipakai sidik hash pengikat
    /// persetujuan, tidak pernah ditampilkan atau dicatat
    /// apa adanya. Tampilan memakai `display_exact` teredaksi.
    pub fn canonical_fields(&self) -> Vec<String> {
        match self {
            MemoryAction::Remember {
                layer,
                kind,
                key,
                value,
                ttl_secs,
            } => vec![
                layer.key().to_string(),
                kind.key().to_string(),
                key.clone(),
                value.clone(),
                ttl_secs.map(|ttl| ttl.to_string()).unwrap_or_default(),
            ],
            MemoryAction::Update {
                layer,
                key,
                value,
                ttl_secs,
            } => vec![
                layer
                    .map(|layer| layer.key().to_string())
                    .unwrap_or_default(),
                key.clone(),
                value.clone(),
                ttl_secs.map(|ttl| ttl.to_string()).unwrap_or_default(),
            ],
            MemoryAction::Recall { layer, key } | MemoryAction::Forget { layer, key } => vec![
                layer
                    .map(|layer| layer.key().to_string())
                    .unwrap_or_default(),
                key.clone(),
            ],
            MemoryAction::List { layer, explorer } => vec![
                layer
                    .map(|layer| layer.key().to_string())
                    .unwrap_or_default(),
                explorer.to_string(),
            ],
            MemoryAction::Repair | MemoryAction::Wipe => Vec::new(),
        }
    }
    /// Detail audit aman: hash kunci + ukuran, tidak pernah isi.
    pub fn audit_detail(&self) -> String {
        match self {
            MemoryAction::Remember {
                layer,
                kind,
                key,
                value,
                ..
            } => format!(
                "kind=memory_remember layer={} type={} key_hash={} bytes={}",
                layer.key(),
                kind.key(),
                key_hash(key),
                value.len()
            ),
            MemoryAction::Update {
                layer, key, value, ..
            } => format!(
                "kind=memory_update layer={} key_hash={} bytes={}",
                layer.map(|layer| layer.key()).unwrap_or("-"),
                key_hash(key),
                value.len()
            ),
            MemoryAction::Recall { layer, key } => format!(
                "kind=memory_recall layer={} key_hash={}",
                layer.map(|layer| layer.key()).unwrap_or("-"),
                key_hash(key)
            ),
            MemoryAction::Forget { layer, key } => format!(
                "kind=memory_forget layer={} key_hash={}",
                layer.map(|layer| layer.key()).unwrap_or("-"),
                key_hash(key)
            ),
            MemoryAction::List { layer, .. } => format!(
                "kind=memory_list layer={}",
                layer.map(|layer| layer.key()).unwrap_or("-")
            ),
            MemoryAction::Repair => "kind=memory_repair".to_string(),
            MemoryAction::Wipe => "kind=memory_wipe".to_string(),
        }
    }
    pub fn target_label(&self) -> String {
        match self {
            MemoryAction::Remember { layer, .. } => format!("memori {}", layer.label()),
            MemoryAction::Update { .. } => "memori".to_string(),
            MemoryAction::Forget { .. } => "memori".to_string(),
            MemoryAction::Repair => "memori".to_string(),
            MemoryAction::Wipe => "semua memori".to_string(),
            MemoryAction::Recall { .. } | MemoryAction::List { .. } => "memori".to_string(),
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RememberOutcome {
    pub entry: MemoryEntry,
    pub redacted: bool,
    pub replaced_expired: bool,
}

/// Penyimpan memori. Entri persisten tinggal di berkas internal
/// sandbox; entri sesi hanya di RAM struktur ini.
type EntryMap = BTreeMap<(MemoryLayer, String), MemoryEntry>;

pub struct MemoryStore {
    root: Option<PathBuf>,
    entries: BTreeMap<(MemoryLayer, String), MemoryEntry>,
    generation: u64,
    broken: Option<String>,
    /// Entri yang dikarantina saat muat: snapshot utuh (hash
    /// cocok) tetapi entri itu melanggar kebijakan/rentang.
    /// Entri sehat tetap hidup; karantina dibuang permanen oleh
    /// 'perbaiki memori' atau simpan berikutnya. Isi hanya
    /// hash kunci + alasan, tidak pernah nilai mentah.
    quarantined: Vec<String>,
    /// Baris mentah entri karantina masa-depan-jauh (jam mundur
    /// ekstrem): dipertahankan apa adanya pada simpan berikutnya
    /// supaya tidak terhapus permanen tanpa keputusan pemilik.
    quarantined_preserved: Vec<String>,
    quarantined_preserved_reasons: Vec<String>,
    /// Identitas folder root saat dimuat (dev, ino) di Unix:
    /// root yang diganti symlink/folder lain sesudah muat tidak
    /// pernah ditulis tembus.
    #[cfg(unix)]
    root_id: Option<(u64, u64)>,
    /// Catatan pemulihan tulis terputus yang sudah diterapkan
    /// saat muat (keadaan lama utuh dipakai lagi).
    recovered_note: Option<String>,
    /// Hash berkas persisten pada generasi saat ini, untuk
    /// memulihkan penanda bila tulis berkas gagal di tengah.
    persistent_hash: Option<String>,
}

impl MemoryStore {
    pub fn in_memory() -> Self {
        MemoryStore {
            root: None,
            entries: BTreeMap::new(),
            generation: 0,
            broken: None,
            quarantined: Vec::new(),
            quarantined_preserved: Vec::new(),
            quarantined_preserved_reasons: Vec::new(),
            #[cfg(unix)]
            root_id: None,
            recovered_note: None,
            persistent_hash: None,
        }
    }

    /// Muat dari sandbox. Berkas rusak/symlink/hardlink/FIFO/
    /// rollback tidak ditebak: keadaan rusak fail-closed, hanya
    /// hapus-menyeluruh eksplisit pemilik yang memulihkan.
    pub fn load(root: &Path) -> Self {
        #[cfg(unix)]
        let root_id = {
            use std::os::unix::fs::MetadataExt;
            std::fs::symlink_metadata(root).ok().and_then(|meta| {
                if meta.file_type().is_symlink() || !meta.is_dir() {
                    None
                } else {
                    Some((meta.dev(), meta.ino()))
                }
            })
        };
        match load_persistent(root) {
            Ok(loaded) => MemoryStore {
                root: Some(root.to_path_buf()),
                entries: loaded.entries,
                generation: loaded.generation,
                broken: None,
                quarantined: loaded.quarantined,
                quarantined_preserved: loaded.quarantined_preserved,
                quarantined_preserved_reasons: loaded.quarantined_preserved_reasons,
                #[cfg(unix)]
                root_id,
                recovered_note: loaded.recovered_note,
                persistent_hash: loaded.hash,
            },
            Err(reason) => MemoryStore {
                root: Some(root.to_path_buf()),
                entries: BTreeMap::new(),
                generation: marker_generation(root)
                    .unwrap_or(0)
                    .max(audit_max_generation(root).unwrap_or(0)),
                broken: Some(reason),
                quarantined: Vec::new(),
                quarantined_preserved: Vec::new(),
                quarantined_preserved_reasons: Vec::new(),
                #[cfg(unix)]
                root_id,
                recovered_note: None,
                persistent_hash: None,
            },
        }
    }

    pub fn quarantined_count(&self) -> usize {
        self.quarantined.len()
    }
    pub fn quarantined_reasons(&self) -> &[String] {
        &self.quarantined
    }
    pub fn recovered_note(&self) -> Option<&str> {
        self.recovered_note.as_deref()
    }

    /// Perbaiki memori: tulis ulang snapshot tanpa entri
    /// karantina, entri sehat tetap hidup, verifikasi muat
    /// ulang. Kerusakan integritas (hash/generasi/rollback)
    /// tidak ditebak di sini; hanya 'hapus semua memori' yang
    /// memulihkannya. Mengembalikan jumlah karantina dibuang.
    pub fn repair(&mut self, _now_unix: u64) -> Result<usize, MemoryError> {
        self.ensure_usable()?;
        let count = self.quarantined.len();
        if count == 0 && self.recovered_note.is_none() {
            return Ok(0);
        }
        // Perbaiki adalah keputusan eksplisit membuang karantina,
        // termasuk baris masa-depan yang dipertahankan.
        let preserved = std::mem::take(&mut self.quarantined_preserved);
        let preserved_reasons = std::mem::take(&mut self.quarantined_preserved_reasons);
        if let Err(reason) = self.save_persistent() {
            self.quarantined_preserved = preserved;
            self.quarantined_preserved_reasons = preserved_reasons;
            return Err(reason);
        }
        if let Some(root) = &self.root {
            match load_persistent(root) {
                Ok(loaded)
                    if loaded.generation == self.generation && loaded.quarantined.is_empty() => {}
                Ok(_) => {
                    return Err(MemoryError::Broken(
                        "perbaiki memori tidak terverifikasi bersih sesudah ditulis".to_string(),
                    ))
                }
                Err(reason) => {
                    return Err(MemoryError::Broken(format!(
                        "perbaiki memori tidak terverifikasi: {reason}"
                    )))
                }
            }
        }
        Ok(count)
    }

    pub fn is_broken(&self) -> bool {
        self.broken.is_some()
    }
    pub fn broken_reason(&self) -> Option<&str> {
        self.broken.as_deref()
    }
    pub fn generation(&self) -> u64 {
        self.generation
    }

    fn ensure_usable(&self) -> Result<(), MemoryError> {
        match &self.broken {
            Some(reason) => Err(MemoryError::Broken(format!(
                "memori persisten rusak/tidak terverifikasi ({reason}); \
                 tidak ditebak. 'hapus semua memori' memulihkan dari kosong; \
                 entri rusak pada snapshot utuh dikarantina otomatis dan \
                 dibuang lewat 'perbaiki memori'"
            ))),
            None => Ok(()),
        }
    }

    /// Buang entri kedaluwarsa dari peta. Penghapusan persisten
    /// dicoba disimpan; kegagalan simpan pada jalur baca tidak
    /// menghidupkan lagi entri itu di sesi ini dan berkas lama
    /// tetap kedaluwarsa saat dimuat ulang.
    pub fn purge_expired(&mut self, now_unix: u64) -> usize {
        let before = self.entries.len();
        let mut persistent_changed = false;
        self.entries.retain(|_, entry| {
            let keep = !entry.is_expired(now_unix);
            if !keep && entry.layer.is_persistent() {
                persistent_changed = true;
            }
            keep
        });
        let removed = before - self.entries.len();
        if persistent_changed && self.broken.is_none() {
            let _ = self.save_persistent();
        }
        removed
    }

    pub fn len(&mut self, now_unix: u64) -> usize {
        self.purge_expired(now_unix);
        self.entries.len()
    }
    pub fn is_empty(&mut self, now_unix: u64) -> bool {
        self.len(now_unix) == 0
    }
    pub fn count_layer(&mut self, now_unix: u64, layer: MemoryLayer) -> usize {
        self.purge_expired(now_unix);
        self.entries.keys().filter(|(l, _)| *l == layer).count()
    }
    pub fn total_bytes(&mut self, now_unix: u64) -> usize {
        self.purge_expired(now_unix);
        self.entries
            .values()
            .map(|entry| entry.key.len() + entry.value.len())
            .sum()
    }

    fn check_limits(
        &self,
        replacing: Option<&(MemoryLayer, String)>,
        new_key: &str,
        new_value: &str,
    ) -> Result<(), MemoryError> {
        let mut count = self.entries.len();
        let mut total: usize = self
            .entries
            .values()
            .map(|entry| entry.key.len() + entry.value.len())
            .sum();
        if let Some(old_key) = replacing {
            if let Some(old) = self.entries.get(old_key) {
                count -= 1;
                total -= old.key.len() + old.value.len();
            }
        }
        if count + 1 > MAX_ENTRIES {
            return Err(MemoryError::Limit(format!(
                "memori penuh (maks {MAX_ENTRIES} entri); lupakan entri lama dulu"
            )));
        }
        if total + new_key.len() + new_value.len() > MAX_TOTAL_BYTES {
            return Err(MemoryError::Limit(format!(
                "memori penuh (maks {MAX_TOTAL_BYTES} byte kunci+nilai)"
            )));
        }
        Ok(())
    }

    pub fn remember(
        &mut self,
        now_unix: u64,
        layer: MemoryLayer,
        kind: MemoryKind,
        raw_key: &str,
        raw_value: &str,
        ttl_secs: Option<u64>,
    ) -> Result<RememberOutcome, MemoryError> {
        self.ensure_usable()?;
        let key = normalize_key(raw_key)?;
        reject_literal_redaction_marker(raw_value)?;
        let (value, redacted) = validate_value(kind, raw_value)?;
        validate_key_value(&key, kind, &value)?;
        let expires = expiry_for(layer, now_unix, ttl_secs)?;
        self.purge_expired(now_unix);
        let map_key = (layer, key.clone());
        if let Some(existing) = self.entries.get(&map_key) {
            return Err(MemoryError::Conflict {
                layer,
                key,
                existing_value: existing.value.clone(),
            });
        }
        self.check_limits(None, &key, &value)?;
        let entry = MemoryEntry {
            layer,
            kind,
            key,
            value,
            created_unix: now_unix,
            updated_unix: now_unix,
            expires_unix: expires,
            revision: 1,
        };
        self.entries.insert(map_key, entry.clone());
        if layer.is_persistent() {
            if let Err(reason) = self.save_persistent() {
                self.entries.remove(&(layer, entry.key.clone()));
                return Err(reason);
            }
        }
        Ok(RememberOutcome {
            entry,
            redacted,
            replaced_expired: false,
        })
    }

    /// Ganti eksplisit pemilik: satu-satunya jalan menimpa nilai
    /// yang masih hidup. Entri harus ada; jenis alias tidak berubah
    /// diam-diam (nilai baru divalidasi menurut jenis lama).
    pub fn update(
        &mut self,
        now_unix: u64,
        layer: Option<MemoryLayer>,
        raw_key: &str,
        raw_value: &str,
        ttl_secs: Option<u64>,
    ) -> Result<RememberOutcome, MemoryError> {
        self.ensure_usable()?;
        let key = normalize_key(raw_key)?;
        self.purge_expired(now_unix);
        let existing = self
            .find_for_write(layer, &key)?
            .ok_or_else(|| {
                MemoryError::NotFound(format!(
                    "memori '{key}' belum ada; pakai 'ingat {key} adalah <nilai>' dulu"
                ))
            })?
            .clone();
        if existing.revision >= MAX_REVISION {
            return Err(MemoryError::Limit(
                "revisi memori mencapai batas sah; lupakan lalu ingat ulang entri itu".to_string(),
            ));
        }
        reject_literal_redaction_marker(raw_value)?;
        let (value, redacted) = validate_value(existing.kind, raw_value)?;
        validate_key_value(&existing.key, existing.kind, &value)?;
        // Jam mundur tidak merusak berkas: updated tidak pernah
        // sebelum created, dan TTL dihitung dari basis yang sama.
        let effective_now = now_unix.max(existing.created_unix);
        let expires = match ttl_secs {
            Some(_) => expiry_for(existing.layer, effective_now, ttl_secs)?,
            None => existing.expires_unix,
        };
        self.check_limits(
            Some(&(existing.layer, existing.key.clone())),
            &existing.key,
            &value,
        )?;
        let entry = MemoryEntry {
            value,
            updated_unix: effective_now,
            expires_unix: expires,
            revision: existing.revision.saturating_add(1),
            ..existing.clone()
        };
        self.entries
            .insert((entry.layer, entry.key.clone()), entry.clone());
        if entry.layer.is_persistent() {
            if let Err(reason) = self.save_persistent() {
                self.entries
                    .insert((existing.layer, existing.key.clone()), existing);
                return Err(reason);
            }
        }
        Ok(RememberOutcome {
            entry,
            redacted,
            replaced_expired: false,
        })
    }

    fn find_for_write(
        &self,
        layer: Option<MemoryLayer>,
        key: &str,
    ) -> Result<Option<&MemoryEntry>, MemoryError> {
        // Kunci persis yang disebut pemilik selalu menang atas
        // bentuk miliknya ("warna favoritku" adalah entitasnya
        // sendiri bila entri itu ada, bukan "warna favorit").
        let layers: &[MemoryLayer] = match layer {
            Some(layer) => match layer {
                MemoryLayer::Session => &[MemoryLayer::Session],
                MemoryLayer::Preference => &[MemoryLayer::Preference],
                MemoryLayer::Fact => &[MemoryLayer::Fact],
            },
            None => &MemoryLayer::ALL,
        };
        let exact: Vec<&MemoryEntry> = layers
            .iter()
            .filter_map(|layer| self.entries.get(&(*layer, key.to_string())))
            .collect();
        match exact.len() {
            1 => return Ok(Some(exact[0])),
            n if n > 1 => {
                return Err(MemoryError::Ambiguous(format!(
                    "memori '{key}' ada di beberapa lapisan ({}); sebutkan lapisannya, \
                     contoh 'ubah memori fakta {key} menjadi <nilai>'",
                    exact
                        .iter()
                        .map(|entry| entry.layer.label())
                        .collect::<Vec<_>>()
                        .join(", ")
                )));
            }
            _ => {}
        }
        // Tanpa entri persis, bentuk milik yang sama ("warna
        // favoritku"/"warna favorit saya" untuk entri "warna
        // favorit") boleh menyelesaikan rujukan, tetapi hanya
        // bila hasilnya satu entri: dua entri berbeda yang sama
        // cocok adalah ambigu dan tidak dipilih diam-diam.
        let mut found: Vec<&MemoryEntry> = Vec::new();
        for candidate in possessive_variants(key) {
            if candidate == key {
                continue;
            }
            for layer in layers {
                if let Some(entry) = self.entries.get(&(*layer, candidate.clone())) {
                    if !found
                        .iter()
                        .any(|seen| seen.layer == entry.layer && seen.key == entry.key)
                    {
                        found.push(entry);
                    }
                }
            }
        }
        match found.len() {
            0 => Ok(None),
            1 => Ok(Some(found[0])),
            _ => Err(MemoryError::Ambiguous(format!(
                "rujukan memori '{key}' ambigu: cocok dengan {}; sebutkan kunci persisnya",
                found
                    .iter()
                    .map(|entry| format!("'{}' ({})", entry.key, entry.layer.label()))
                    .collect::<Vec<_>>()
                    .join(", ")
            ))),
        }
    }

    /// Sasaran ubah/lupakan untuk kunci yang disebut pemilik,
    /// termasuk bentuk miliknya; `None` bila belum ada dan
    /// ambigu bila bentuk milik cocok ke beberapa entri.
    pub fn find_write_target(
        &mut self,
        now_unix: u64,
        layer: Option<MemoryLayer>,
        raw_key: &str,
    ) -> Result<Option<MemoryEntry>, MemoryError> {
        self.ensure_usable()?;
        let key = normalize_key(raw_key)?;
        self.purge_expired(now_unix);
        Ok(self.find_for_write(layer, &key)?.cloned())
    }

    /// Baca satu kunci persis apa adanya, tanpa penyelesaian
    /// bentuk milik. Jalur tulis/verifikasi memakai bentuk ini
    /// supaya entri tetangga ("warna favorit") tidak pernah
    /// dianggap entri yang sedang ditulis ("warna favoritku").
    pub fn recall_exact(
        &mut self,
        now_unix: u64,
        layer: Option<MemoryLayer>,
        raw_key: &str,
    ) -> Result<Option<MemoryEntry>, MemoryError> {
        self.ensure_usable()?;
        let key = normalize_key(raw_key)?;
        self.purge_expired(now_unix);
        Ok(match layer {
            Some(layer) => self.entries.get(&(layer, key)).cloned(),
            None => MemoryLayer::ALL
                .iter()
                .find_map(|layer| self.entries.get(&(*layer, key.clone())).cloned()),
        })
    }

    /// Baca satu ingatan yang ditanya pemilik. Kunci persis
    /// menang; tanpa entri persis, bentuk milik yang sama
    /// ("apa warna favoritku" untuk entri "warna favorit",
    /// "sebutkan nama kucing saya" untuk entri "nama kucing")
    /// menyelesaikan rujukan hanya bila satu entri yang cocok.
    /// Dua entri berbeda yang sama cocok adalah ambigu, bukan
    /// tebakan. Tanpa lapisan: sesi membayangi preferensi
    /// membayangi fakta untuk kunci yang sama (didokumentasikan,
    /// bukan tebakan diam-diam: daftar memori menampilkan semua
    /// lapisan).
    pub fn recall(
        &mut self,
        now_unix: u64,
        layer: Option<MemoryLayer>,
        raw_key: &str,
    ) -> Result<Option<MemoryEntry>, MemoryError> {
        self.ensure_usable()?;
        let key = normalize_key(raw_key)?;
        self.purge_expired(now_unix);
        let layers: &[MemoryLayer] = match layer {
            Some(layer) => match layer {
                MemoryLayer::Session => &[MemoryLayer::Session],
                MemoryLayer::Preference => &[MemoryLayer::Preference],
                MemoryLayer::Fact => &[MemoryLayer::Fact],
            },
            None => &MemoryLayer::ALL,
        };
        // Persis dulu, di lapisan mana pun yang diminta.
        for layer in layers {
            if let Some(entry) = self.entries.get(&(*layer, key.clone())) {
                return Ok(Some(entry.clone()));
            }
        }
        let mut found: Vec<MemoryEntry> = Vec::new();
        for candidate in possessive_variants(&key) {
            if candidate == key {
                continue;
            }
            // Satu kandidat: lapisan berprioritas tertinggi saja,
            // sama seperti baca kunci persis tanpa lapisan.
            if let Some(entry) = layers
                .iter()
                .find_map(|layer| self.entries.get(&(*layer, candidate.clone())))
            {
                if !found
                    .iter()
                    .any(|seen| seen.layer == entry.layer && seen.key == entry.key)
                {
                    found.push(entry.clone());
                }
            }
        }
        match found.len() {
            0 => Ok(None),
            1 => Ok(Some(found.remove(0))),
            _ => Err(MemoryError::Ambiguous(format!(
                "rujukan memori '{key}' ambigu: cocok dengan {}; sebutkan kunci persisnya",
                found
                    .iter()
                    .map(|entry| format!("'{}'", sanitize_memory_text(&entry.key)))
                    .collect::<Vec<_>>()
                    .join(", ")
            ))),
        }
    }

    pub fn list(
        &mut self,
        now_unix: u64,
        layer: Option<MemoryLayer>,
    ) -> Result<Vec<MemoryEntry>, MemoryError> {
        self.ensure_usable()?;
        self.purge_expired(now_unix);
        let mut entries: Vec<MemoryEntry> = self
            .entries
            .values()
            .filter(|entry| layer.is_none_or(|want| entry.layer == want))
            .cloned()
            .collect();
        entries.sort_by(|a, b| {
            a.layer
                .priority()
                .cmp(&b.layer.priority())
                .then_with(|| a.key.cmp(&b.key))
        });
        Ok(entries)
    }

    pub fn forget(
        &mut self,
        now_unix: u64,
        layer: Option<MemoryLayer>,
        raw_key: &str,
    ) -> Result<MemoryEntry, MemoryError> {
        self.ensure_usable()?;
        let key = normalize_key(raw_key)?;
        self.purge_expired(now_unix);
        let existing = self
            .find_for_write(layer, &key)?
            .ok_or_else(|| MemoryError::NotFound(format!("memori '{key}' tidak ada")))?
            .clone();
        self.entries.remove(&(existing.layer, existing.key.clone()));
        if existing.layer.is_persistent() {
            if let Err(reason) = self.save_persistent() {
                self.entries
                    .insert((existing.layer, existing.key.clone()), existing.clone());
                return Err(reason);
            }
        }
        Ok(existing)
    }

    /// Hapus menyeluruh terverifikasi: sesi + persisten kosong,
    /// berkas ditulis ulang kosong bergenerasi baru, lalu dibaca
    /// ulang dari disk untuk membuktikan kosong. Juga jalan
    /// pemulihan eksplisit dari keadaan rusak.
    pub fn wipe(&mut self, now_unix: u64) -> Result<usize, MemoryError> {
        let removed = self.entries.len();
        let old_entries = std::mem::take(&mut self.entries);
        let old_broken = self.broken.take();
        if self.root.is_some() {
            // Generasi pemulihan melampaui penanda/berkas mana pun
            // yang masih terbaca, supaya keadaan kosong baru tidak
            // tampak seperti rollback.
            if let Some(root) = &self.root {
                // Generasi suntingan ekstrem tidak mengunci
                // pemulihan: lantai dibatasi di bawah batas sah
                // supaya generasi kosong baru tetap bisa dimuat.
                let floor = marker_generation(root)
                    .unwrap_or(0)
                    .max(file_generation(root).unwrap_or(0))
                    .max(audit_max_generation(root).unwrap_or(0))
                    .min(MAX_GENERATION - 1);
                if floor > self.generation {
                    self.generation = floor;
                }
            }
            if let Err(reason) = self.save_persistent_recovery(old_broken.is_some()) {
                self.entries = old_entries;
                self.broken = old_broken;
                return Err(reason);
            }
            // Verifikasi baca-ulang dari disk.
            if let Some(root) = &self.root {
                match load_persistent(root) {
                    Ok(loaded)
                        if loaded.entries.is_empty() && loaded.generation == self.generation => {}
                    Ok(_) => {
                        return Err(MemoryError::Broken(
                            "hapus semua memori tidak terverifikasi kosong sesudah ditulis"
                                .to_string(),
                        ));
                    }
                    Err(reason) => {
                        return Err(MemoryError::Broken(format!(
                            "hapus semua memori tidak terverifikasi: {reason}"
                        )));
                    }
                }
            }
        }
        let _ = now_unix;
        Ok(removed)
    }

    /// Selesaikan rujukan pemilik ("folder proyekku", "browserku")
    /// ke alias bertipe yang tersimpan. Ambigu antar-kunci berbeda
    /// adalah klarifikasi, bukan tebakan; jenis yang salah ditolak
    /// menyebut jenis sebenarnya.
    pub fn resolve_reference(
        &mut self,
        now_unix: u64,
        reference: &str,
        want: MemoryKind,
    ) -> Result<Option<MemoryEntry>, MemoryError> {
        self.ensure_usable()?;
        self.purge_expired(now_unix);
        let candidates = reference_candidates(reference);
        let mut matched: Vec<MemoryEntry> = Vec::new();
        let mut wrong_kind: Vec<MemoryEntry> = Vec::new();
        for candidate in &candidates {
            // Lapisan berprioritas tertinggi untuk kunci kandidat ini.
            if let Some(entry) = MemoryLayer::ALL
                .iter()
                .find_map(|layer| self.entries.get(&(*layer, candidate.clone())))
            {
                if entry.kind == want {
                    if !matched
                        .iter()
                        .any(|seen| seen.layer == entry.layer && seen.key == entry.key)
                    {
                        matched.push(entry.clone());
                    }
                } else if !wrong_kind
                    .iter()
                    .any(|seen| seen.layer == entry.layer && seen.key == entry.key)
                {
                    wrong_kind.push(entry.clone());
                }
            }
        }
        match matched.len() {
            1 => Ok(Some(matched.remove(0))),
            0 => {
                if let Some(entry) = wrong_kind.first() {
                    Err(MemoryError::Ambiguous(format!(
                        "memori '{}' adalah {}, bukan {}; rujukan tidak dipakai",
                        entry.key,
                        entry.kind.label(),
                        want.label()
                    )))
                } else {
                    Ok(None)
                }
            }
            _ => Err(MemoryError::Ambiguous(format!(
                "rujukan '{}' ambigu: cocok dengan {}; sebutkan kunci persisnya",
                sanitize_memory_text(reference.trim()),
                matched
                    .iter()
                    .map(|entry| format!("'{}'", entry.key))
                    .collect::<Vec<_>>()
                    .join(", ")
            ))),
        }
    }

    /// Render penjelajah memori: hitungan per lapisan + semua
    /// entri. Nilai adalah data pemilik tersanitasi.
    pub fn render_explorer(
        &mut self,
        now_unix: u64,
        layer: Option<MemoryLayer>,
    ) -> Result<String, MemoryError> {
        let entries = self.list(now_unix, layer)?;
        let mut lines = Vec::new();
        match layer {
            Some(layer) => lines.push(format!(
                "Memori {} ({} entri{}):",
                layer.label(),
                entries.len(),
                if layer.is_persistent() {
                    ", persisten lokal"
                } else {
                    ", RAM saja"
                }
            )),
            None => {
                let counts: Vec<String> = MemoryLayer::ALL
                    .iter()
                    .map(|layer| {
                        format!(
                            "{} {}",
                            layer.label(),
                            entries.iter().filter(|e| e.layer == *layer).count()
                        )
                    })
                    .collect();
                lines.push(format!(
                    "Memori lokal ({} entri: {}). Memori bukan izin dan tidak dikirim ke bridge.",
                    entries.len(),
                    counts.join(", ")
                ));
            }
        }
        if entries.is_empty() {
            lines.push("(kosong) Contoh: ingat warna favorit adalah biru".to_string());
        }
        for entry in &entries {
            lines.push(entry.display_line(now_unix));
        }
        if !self.quarantined.is_empty() {
            lines.push(format!(
                "({} entri rusak dikarantina dan tidak dipakai; 'perbaiki memori' membuangnya permanen, entri sehat tetap hidup)",
                self.quarantined.len()
            ));
        }
        if let Some(note) = &self.recovered_note {
            lines.push(format!("({note})"));
        }
        Ok(lines.join("\n"))
    }

    /// Ringkasan aman untuk panel HUD: hitungan saja, tanpa kunci
    /// atau nilai apa pun.
    pub fn panel_summary(&mut self, now_unix: u64) -> String {
        if let Some(reason) = &self.broken {
            return format!("Memori: rusak/tidak terverifikasi ({reason}).");
        }
        let total = self.len(now_unix);
        let session = self.count_layer(now_unix, MemoryLayer::Session);
        let preference = self.count_layer(now_unix, MemoryLayer::Preference);
        let fact = self.count_layer(now_unix, MemoryLayer::Fact);
        let quarantine = if self.quarantined.is_empty() {
            String::new()
        } else {
            format!(
                " {} entri rusak dikarantina; perbaiki memori membuangnya.",
                self.quarantined.len()
            )
        };
        format!(
            "Memori lokal: {total} entri (sesi {session}, preferensi {preference}, fakta {fact}).{quarantine}"
        )
    }

    fn save_persistent(&mut self) -> Result<(), MemoryError> {
        self.save_persistent_recovery(false)
    }

    fn save_persistent_recovery(&mut self, recovery: bool) -> Result<(), MemoryError> {
        let Some(root) = self.root.clone() else {
            return Ok(());
        };
        // Root diganti sesudah muat (symlink/folder lain di nama
        // yang sama): jangan tulis memori ke luar sandbox.
        match std::fs::symlink_metadata(&root) {
            Ok(meta) if meta.file_type().is_symlink() || !meta.is_dir() => {
                return Err(MemoryError::Broken(
                    "folder sandbox memori berubah sejak dimuat; simpan ditolak".to_string(),
                ));
            }
            Ok(meta) => {
                #[cfg(unix)]
                {
                    use std::os::unix::fs::MetadataExt;
                    if let Some(expected) = self.root_id {
                        if (meta.dev(), meta.ino()) != expected {
                            return Err(MemoryError::Broken(
                                "folder sandbox memori berubah sejak dimuat; simpan ditolak"
                                    .to_string(),
                            ));
                        }
                    }
                }
                #[cfg(not(unix))]
                let _ = meta;
            }
            Err(_) => {}
        }
        // Konkurensi optimistis: instans basi tidak menimpa berkas
        // yang sudah maju oleh penulis lain. Pemulihan eksplisit
        // pemilik dari keadaan rusak (hapus semua memori)
        // melewati cek ini: penandanya sendiri bisa yang rusak.
        if !recovery {
            match marker_generation(&root) {
                Some(on_disk) if on_disk != self.generation => {
                    return Err(MemoryError::Conflict {
                        layer: MemoryLayer::Fact,
                        key: "berkas memori".to_string(),
                        existing_value: format!("generasi {on_disk} di disk"),
                    });
                }
                None if self.generation > 0 && self.broken.is_none() => {
                    return Err(MemoryError::Broken(
                        "penanda memori hilang di disk; simpan ditolak".to_string(),
                    ));
                }
                _ => {}
            }
        }
        if self.generation >= MAX_GENERATION {
            return Err(MemoryError::Broken(
                "generasi memori mencapai batas sah; hapus semua memori untuk memulihkan"
                    .to_string(),
            ));
        }
        let next_generation = self.generation + 1;
        // Baris karantina masa-depan dipertahankan, kecuali
        // kunci yang kini punya entri hidup (nilai baru eksplisit
        // pemilik menggantikannya) atau pemulihan hapus-semua.
        let preserved: Vec<String> = if recovery {
            Vec::new()
        } else {
            self.quarantined_preserved
                .iter()
                .filter(|line| {
                    let mut parts = line.split('\t');
                    let layer = parts.next().and_then(MemoryLayer::parse);
                    let _kind = parts.next();
                    let key = parts.next().and_then(unescape_field);
                    match (layer, key) {
                        (Some(layer), Some(key)) => !self.entries.contains_key(&(layer, key)),
                        _ => true,
                    }
                })
                .cloned()
                .collect()
        };
        let text = render_persistent(&self.entries, next_generation, &preserved);
        if text.len() as u64 > MAX_MEMORY_FILE_BYTES {
            return Err(MemoryError::Limit(
                "berkas memori melebihi batas ukuran".to_string(),
            ));
        }
        // Uji muat-ulang sebelum menulis: hasil render wajib
        // terparse kembali identik tanpa karantina. Bila tidak,
        // tidak ada yang ditulis dan memori lama tetap utuh.
        match parse_persistent(&text) {
            Ok((parsed, parsed_generation, quarantined, parsed_preserved, _))
                if parsed_generation == next_generation
                    && quarantined.len() == preserved.len()
                    && parsed_preserved == preserved
                    && parsed
                        == self
                            .entries
                            .iter()
                            .filter(|((layer, _), _)| layer.is_persistent())
                            .map(|(key, entry)| (key.clone(), entry.clone()))
                            .collect::<EntryMap>() => {}
            _ => {
                return Err(MemoryError::Broken(
                    "hasil render memori tidak terparse ulang identik; simpan dibatalkan, memori lama tetap utuh"
                        .to_string(),
                ))
            }
        }
        let hash = crate::sha256::sha256_hex(text.as_bytes());
        if recovery {
            // Hapus-semua benar-benar memulihkan: berkas keadaan
            // yang diganti symlink/hardlink/FIFO/folder kosong
            // di-unlink tanpa mengikuti tautan (target di luar
            // sandbox tidak disentuh), lalu ditulis segar.
            for name in [MEMORY_FILE, MEMORY_MARKER_FILE] {
                unlink_state_obstacle(&root.join(name))?;
            }
        }
        // Penanda generasi+hash ditulis lebih dulu: crash di
        // antara keduanya meninggalkan berkas lama utuh di bawah
        // penanda yang maju satu generasi. Saat muat, keadaan
        // itu dipulihkan ke berkas lama bila audit membuktikan
        // generasi lama adalah yang terakhir diakui; tanpa
        // bukti audit ia tetap rusak fail-closed (rollback
        // berkas tunggal tidak dibedakan dari crash).
        write_state_file(
            &root,
            MEMORY_MARKER_FILE,
            ".semar-memori-epoch",
            &format!("{next_generation} {hash}\n"),
        )?;
        if let Err(reason) = write_state_file(&root, MEMORY_FILE, ".semar-memori", &text) {
            // Tulis gagal di tengah tidak mengunci memori:
            // kembalikan penanda ke generasi lama supaya keadaan
            // lama utuh dan simpan berikutnya bisa jalan.
            let restored = match (&self.persistent_hash, self.generation) {
                (Some(old_hash), old_generation) if old_generation > 0 => write_state_file(
                    &root,
                    MEMORY_MARKER_FILE,
                    ".semar-memori-epoch",
                    &format!("{old_generation} {old_hash}\n"),
                )
                .is_ok(),
                _ => std::fs::remove_file(root.join(MEMORY_MARKER_FILE)).is_ok(),
            };
            if restored {
                return Err(MemoryError::Broken(format!(
                    "tulis memori gagal di tengah ({reason}); keadaan lama dipulihkan utuh, coba lagi"
                )));
            }
            self.broken = Some(
                "tulis memori gagal di tengah dan penanda tidak bisa dikembalikan".to_string(),
            );
            return Err(MemoryError::Broken(format!(
                "tulis memori gagal di tengah ({reason}) dan penanda tidak bisa dikembalikan; \
                 muat ulang memulihkan keadaan lama bila audit membuktikannya, \
                 atau 'hapus semua memori' memulihkan dari kosong"
            )));
        }
        self.generation = next_generation;
        self.persistent_hash = Some(hash);
        self.broken = None;
        // Karantina biasa gugur pada simpan; baris masa-depan yang
        // dipertahankan tetap karantina sampai pemilik memperbaiki.
        if recovery {
            self.quarantined_preserved.clear();
            self.quarantined_preserved_reasons.clear();
            self.quarantined.clear();
        } else {
            self.quarantined_preserved = preserved;
            self.quarantined = self.quarantined_preserved_reasons.clone();
            self.quarantined.truncate(self.quarantined_preserved.len());
        }
        self.recovered_note = None;
        Ok(())
    }
}

/// Unlink penghalang berkas keadaan saat pemulihan eksplisit:
/// symlink/hardlink/FIFO/folder kosong dibuang namanya saja
/// tanpa mengikuti tautan. Berkas biasa dibiarkan (rename
/// atomik menimpanya). Folder tidak kosong gagal jujur.
fn unlink_state_obstacle(path: &Path) -> Result<(), MemoryError> {
    let meta = match std::fs::symlink_metadata(path) {
        Ok(meta) => meta,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(()),
        Err(e) => {
            return Err(MemoryError::Broken(format!(
                "berkas keadaan memori tidak bisa diperiksa: {e}"
            )))
        }
    };
    #[cfg(unix)]
    let hardlink = {
        use std::os::unix::fs::MetadataExt;
        meta.is_file() && meta.nlink() != 1
    };
    #[cfg(not(unix))]
    let hardlink = false;
    if meta.is_file() && !meta.file_type().is_symlink() && !hardlink {
        return Ok(());
    }
    let removed = if meta.is_dir() && !meta.file_type().is_symlink() {
        std::fs::remove_dir(path)
    } else {
        // remove_file pada symlink/FIFO/hardlink hanya membuang
        // nama di sandbox; target tautan tidak diikuti/disentuh.
        std::fs::remove_file(path)
    };
    removed.map_err(|e| {
        MemoryError::Broken(format!(
            "berkas keadaan memori {} tidak bisa dibuang untuk pemulihan: {e}",
            path.file_name().unwrap_or_default().to_string_lossy()
        ))
    })
}

fn expiry_for(
    layer: MemoryLayer,
    now_unix: u64,
    ttl_secs: Option<u64>,
) -> Result<Option<u64>, MemoryError> {
    match ttl_secs {
        Some(ttl) => {
            if ttl == 0 || ttl > MAX_TTL_SECS {
                return Err(invalid(format!(
                    "durasi memori wajib 1 detik sampai {} hari",
                    MAX_TTL_SECS / 86_400
                )));
            }
            Ok(Some(now_unix.saturating_add(ttl)))
        }
        None => Ok(match layer {
            MemoryLayer::Session => Some(now_unix.saturating_add(SESSION_DEFAULT_TTL_SECS)),
            _ => None,
        }),
    }
}

/// Kandidat kunci untuk satu rujukan pemilik: bentuk apa adanya,
/// tanpa penanda milik (-ku/-saya/my), dan dengan awalan jenis.
pub fn reference_candidates(reference: &str) -> Vec<String> {
    let raw = reference
        .trim()
        .trim_end_matches(['.', '!', '?'])
        .trim()
        .to_lowercase();
    let raw = raw.split_whitespace().collect::<Vec<_>>().join(" ");
    let mut bases = vec![raw.clone()];
    let mut stripped = raw.clone();
    for prefix in ["my ", "folder ", "aplikasi ", "app ", "direktori "] {
        if let Some(rest) = stripped.strip_prefix(prefix) {
            stripped = rest.trim().to_string();
            break;
        }
    }
    for suffix in [" saya", "ku", " saya punya"] {
        if let Some(rest) = stripped.strip_suffix(suffix) {
            let rest = rest.trim();
            // "buku" bukan "bu"+ku: batang wajib cukup panjang.
            if rest.chars().count() >= 3 {
                stripped = rest.to_string();
            }
            break;
        }
    }
    if !stripped.is_empty() && stripped != raw {
        bases.push(stripped.clone());
    }
    let mut out: Vec<String> = Vec::new();
    for base in &bases {
        for candidate in [
            base.clone(),
            format!("folder {base}"),
            format!("aplikasi {base}"),
            format!("app {base}"),
        ] {
            if normalize_key(&candidate).is_ok() && !out.contains(&candidate) {
                out.push(candidate);
            }
        }
    }
    out
}

/// Rujukan pemilik yang bisa diselesaikan dari memori lokal:
/// "buka folder proyekku", "buka browserku", "open my browser".
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ReferenceRequest {
    pub verb: &'static str,
    pub want: MemoryKind,
    pub reference: String,
}

pub fn reference_request(input: &str) -> Option<ReferenceRequest> {
    // Rujukan di dalam simulasi/hipotetis tidak diselesaikan
    // dari memori sungguhan dan tidak dijalankan.
    if bingkai_simulasi_aman(input) {
        return None;
    }
    let trimmed = input.trim().trim_end_matches(['.', '!']).trim();
    let lower = trimmed.to_ascii_lowercase();
    // Bentuk folder eksplisit.
    for (prefix, verb) in [
        ("buka folder ", "buka"),
        ("bukakan folder ", "buka"),
        ("bukain folder ", "buka"),
        ("open folder ", "open"),
        ("daftar folder ", "daftar"),
        ("list folder ", "list"),
        ("daftar isi folder ", "daftar"),
        ("list contents of folder ", "list"),
    ] {
        if let Some(rest) = lower.strip_prefix(prefix) {
            let reference = trimmed[prefix.len()..].trim();
            if !reference.is_empty() && reference.split_whitespace().count() <= 4 {
                return Some(ReferenceRequest {
                    verb,
                    want: MemoryKind::FolderAlias,
                    reference: format!("folder {}", reference.trim()),
                });
            }
            let _ = rest;
        }
    }
    if matches!(
        lower.as_str(),
        "buka folderku" | "bukakan folderku" | "bukain folderku" | "open my folder"
    ) {
        return Some(ReferenceRequest {
            verb: "buka",
            want: MemoryKind::FolderAlias,
            reference: "folderku".to_string(),
        });
    }
    // Bentuk aplikasi berpenanda milik saja, supaya perintah
    // aplikasi biasa tidak pernah dibajak resolusi memori.
    for (prefix, verb) in [
        ("buka ", "buka"),
        ("bukakan ", "buka"),
        ("bukain ", "buka"),
        ("open ", "open"),
        ("fokus ", "fokus"),
        ("focus ", "focus"),
        ("tutup ", "tutup"),
        ("close ", "close"),
        ("jalankan ", "jalankan"),
        ("run ", "run"),
    ] {
        if let Some(rest) = lower.strip_prefix(prefix) {
            let rest = rest.trim();
            let possessive = rest.starts_with("my ")
                || rest.ends_with(" saya")
                || (rest.split_whitespace().count() == 1
                    && rest.ends_with("ku")
                    && rest.chars().count() >= 5);
            if possessive && rest.split_whitespace().count() <= 3 {
                return Some(ReferenceRequest {
                    verb,
                    want: MemoryKind::AppAlias,
                    reference: trimmed[prefix.len()..].trim().to_string(),
                });
            }
        }
    }
    None
}

/// Memori tidak pernah menjadi bagian payload bridge, dalam mode
/// privasi maupun tidak: fragmen konteksnya selalu kosong (0 byte).
pub fn bridge_context_fragment(_store: &MemoryStore, _privacy_on: bool) -> &'static str {
    ""
}

// ---- Persistensi ----

fn escape_field(text: &str) -> String {
    text.replace('\\', "\\\\")
        .replace('\t', "\\t")
        .replace('\n', "\\n")
        .replace('\r', "\\r")
}

fn unescape_field(raw: &str) -> Option<String> {
    let mut out = String::new();
    let mut chars = raw.chars();
    while let Some(c) = chars.next() {
        if c == '\\' {
            match chars.next()? {
                '\\' => out.push('\\'),
                't' => out.push('\t'),
                'n' => out.push('\n'),
                'r' => out.push('\r'),
                _ => return None,
            }
        } else {
            out.push(c);
        }
    }
    Some(out)
}

fn render_persistent(
    entries: &BTreeMap<(MemoryLayer, String), MemoryEntry>,
    generation: u64,
    preserved: &[String],
) -> String {
    let mut out = format!("semar-memori-v1 generation={generation}\n");
    for entry in entries.values().filter(|e| e.layer.is_persistent()) {
        out.push_str(&format!(
            "{}\t{}\t{}\t{}\t{}\t{}\t{}\t{}\n",
            entry.layer.key(),
            entry.kind.key(),
            escape_field(&entry.key),
            escape_field(&entry.value),
            entry.created_unix,
            entry.updated_unix,
            entry.expires_unix.unwrap_or(0),
            entry.revision
        ));
    }
    for line in preserved {
        out.push_str(line);
        out.push('\n');
    }
    out
}

/// Parse snapshot yang integritasnya sudah terverifikasi
/// (hash penanda cocok). Kerusakan struktur (kepala, jumlah
/// kolom, lapisan/jenis, escape, angka) adalah Err fail-closed.
/// Pelanggaran semantik per entri (kunci/nilai melanggar
/// kebijakan, rentang waktu/revisi/kedaluwarsa, kunci dobel,
/// batas) mengkarantina entri itu saja; entri sehat tetap
/// hidup. Alasan karantina hanya hash kunci + sebab.
type ParsedPersistent = (EntryMap, u64, Vec<String>, Vec<String>, Vec<String>);

fn parse_persistent(text: &str) -> Result<ParsedPersistent, String> {
    let now_unix = system_now_unix();
    let mut lines = text.lines();
    let header = lines.next().ok_or("berkas memori kosong")?;
    let generation: u64 = header
        .strip_prefix("semar-memori-v1 generation=")
        .and_then(|raw| raw.trim().parse().ok())
        .filter(|generation| *generation > 0 && *generation <= MAX_GENERATION)
        .ok_or("kepala berkas memori rusak")?;
    let mut entries = BTreeMap::new();
    let mut quarantined: Vec<String> = Vec::new();
    let mut preserved: Vec<String> = Vec::new();
    let mut preserved_reasons: Vec<String> = Vec::new();
    let mut total_bytes = 0usize;
    for line in lines {
        if line.is_empty() {
            return Err("baris kosong di berkas memori".to_string());
        }
        let parts: Vec<&str> = line.split('\t').collect();
        if parts.len() != 8 {
            return Err("baris berkas memori rusak".to_string());
        }
        let layer = MemoryLayer::parse(parts[0])
            .filter(|layer| layer.is_persistent())
            .ok_or("lapisan berkas memori rusak")?;
        let kind = MemoryKind::parse(parts[1]).ok_or("jenis berkas memori rusak")?;
        let key_raw = unescape_field(parts[2]).ok_or("kunci berkas memori rusak")?;
        let value_raw = unescape_field(parts[3]).ok_or("nilai berkas memori rusak")?;
        let created: u64 = parts[4].parse().map_err(|_| "waktu berkas memori rusak")?;
        let updated_raw: u64 = parts[5].parse().map_err(|_| "waktu berkas memori rusak")?;
        let expires_raw: u64 = parts[6]
            .parse()
            .map_err(|_| "kedaluwarsa berkas memori rusak")?;
        let revision: u64 = parts[7].parse().map_err(|_| "revisi berkas memori rusak")?;
        // Dari sini pelanggaran bersifat semantik per entri.
        let quarantine = |reason: &str, quarantined: &mut Vec<String>| {
            quarantined.push(format!("key_hash={} sebab={reason}", key_hash(&key_raw)));
        };
        let key = match normalize_key(&key_raw) {
            Ok(key) if key == key_raw => key,
            _ => {
                quarantine("kunci tidak sah/ternormalisasi", &mut quarantined);
                continue;
            }
        };
        let (value, redacted) = match validate_value(kind, &value_raw) {
            Ok(pair) => pair,
            Err(_) => {
                quarantine("nilai tidak sah", &mut quarantined);
                continue;
            }
        };
        if redacted || value != value_raw {
            // Nilai tersimpan wajib sudah teredaksi pasti; entri
            // suntingan tangan berrahasia mentah dikarantina,
            // bukan merusak seluruh memori.
            quarantine("nilai belum teredaksi pasti", &mut quarantined);
            continue;
        }
        if validate_key_value(&key, kind, &value).is_err() {
            quarantine("kunci+nilai mirip rahasia", &mut quarantined);
            continue;
        }
        // Jam mundur lama (updated sebelum created) dinormalisasi,
        // bukan dirusak: kedua waktu tetap wajib dalam rentang sah.
        let updated = updated_raw.max(created);
        let latest_sane = now_unix.saturating_add(MAX_CLOCK_SKEW_SECS);
        if revision == 0
            || revision > MAX_REVISION
            || created < MIN_ENTRY_UNIX
            || created > latest_sane
            || updated > latest_sane
        {
            quarantine("revisi/waktu di luar rentang sah", &mut quarantined);
            // Masa depan jauh saja (revisi/kunci sah): baris
            // dipertahankan apa adanya supaya jam mundur ekstrem
            // tidak menghapus entri sah pada simpan berikutnya.
            if revision > 0
                && revision <= MAX_REVISION
                && created >= MIN_ENTRY_UNIX
                && (created > latest_sane || updated > latest_sane)
            {
                preserved.push(line.to_string());
                preserved_reasons.push(quarantined.last().cloned().unwrap_or_default());
            }
            continue;
        }
        let expires = if expires_raw == 0 {
            None
        } else {
            match expires_raw.checked_sub(updated) {
                Some(ttl) if ttl > 0 && ttl <= MAX_TTL_SECS => Some(expires_raw),
                _ => {
                    quarantine("kedaluwarsa di luar rentang sah", &mut quarantined);
                    continue;
                }
            }
        };
        if entries.len() + 1 > MAX_ENTRIES
            || total_bytes + key.len() + value.len() > MAX_TOTAL_BYTES
        {
            quarantine("melebihi batas memori", &mut quarantined);
            continue;
        }
        total_bytes += key.len() + value.len();
        let entry = MemoryEntry {
            layer,
            kind,
            key: key.clone(),
            value,
            created_unix: created,
            updated_unix: updated,
            expires_unix: expires,
            revision,
        };
        if entries.insert((layer, key), entry).is_some() {
            quarantine("kunci dobel", &mut quarantined);
        }
    }
    Ok((
        entries,
        generation,
        quarantined,
        preserved,
        preserved_reasons,
    ))
}

/// Baca berkas keadaan internal tanpa mengikuti symlink, tanpa
/// blokir FIFO, dari handle yang sama yang diperiksa metadata-nya.
enum StateFile {
    Missing,
    Broken(String),
    Content(String),
}

fn read_state_file(path: &Path, max_bytes: u64) -> StateFile {
    let mut options = std::fs::OpenOptions::new();
    options.read(true);
    #[cfg(unix)]
    {
        use crate::sandbox::oflags::{NOFOLLOW, NONBLOCK};
        use std::os::unix::fs::OpenOptionsExt;
        options.custom_flags(NOFOLLOW | NONBLOCK);
    }
    #[cfg(windows)]
    {
        use std::os::windows::fs::OpenOptionsExt;
        options.custom_flags(0x0020_0000); // FILE_FLAG_OPEN_REPARSE_POINT
    }
    let mut file = match options.open(path) {
        Ok(file) => file,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return StateFile::Missing,
        Err(e) => return StateFile::Broken(format!("tidak bisa dibuka: {e}")),
    };
    let meta = match file.metadata() {
        Ok(meta) => meta,
        Err(e) => return StateFile::Broken(format!("tidak bisa diperiksa: {e}")),
    };
    #[cfg(windows)]
    {
        use std::os::windows::fs::MetadataExt;
        if meta.file_attributes() & 0x0000_0400 != 0 {
            return StateFile::Broken("junction/reparse point ditolak".to_string());
        }
    }
    if meta.file_type().is_symlink() || !meta.is_file() {
        return StateFile::Broken("bukan berkas biasa (symlink/FIFO ditolak)".to_string());
    }
    #[cfg(unix)]
    {
        use std::os::unix::fs::{MetadataExt, PermissionsExt};
        if meta.nlink() != 1 {
            return StateFile::Broken("hardlink ditolak".to_string());
        }
        if meta.permissions().mode() & 0o022 != 0 {
            return StateFile::Broken(
                "bisa ditulis pengguna lain; perketat izinnya (chmod 600)".to_string(),
            );
        }
    }
    #[cfg(not(unix))]
    if let Err(cause) = crate::sandbox::reject_hardlink(&file) {
        return StateFile::Broken(cause);
    }
    if meta.len() > max_bytes {
        return StateFile::Broken("terlalu besar".to_string());
    }
    let mut buf = Vec::new();
    if Read::by_ref(&mut file)
        .take(max_bytes + 1)
        .read_to_end(&mut buf)
        .is_err()
        || buf.len() as u64 > max_bytes
    {
        return StateFile::Broken("tidak bisa dibaca/terlalu besar".to_string());
    }
    match String::from_utf8(buf) {
        Ok(text) => StateFile::Content(text),
        Err(_) => StateFile::Broken("bukan teks UTF-8".to_string()),
    }
}

fn parse_marker(text: &str) -> Option<(u64, String)> {
    let mut parts = text.split_whitespace();
    let generation: u64 = parts.next()?.parse().ok()?;
    let hash = parts.next()?;
    if generation == 0
        || generation > MAX_GENERATION
        || parts.next().is_some()
        || hash.len() != 64
        || !hash.bytes().all(|b| b.is_ascii_hexdigit())
    {
        return None;
    }
    Some((generation, hash.to_ascii_lowercase()))
}

fn marker_generation(root: &Path) -> Option<u64> {
    match read_state_file(&root.join(MEMORY_MARKER_FILE), 256) {
        StateFile::Content(text) => parse_marker(&text).map(|(generation, _)| generation),
        _ => None,
    }
}

fn file_generation(root: &Path) -> Option<u64> {
    match read_state_file(&root.join(MEMORY_FILE), MAX_MEMORY_FILE_BYTES) {
        StateFile::Content(text) => text
            .lines()
            .next()
            .and_then(|header| header.strip_prefix("semar-memori-v1 generation="))
            .and_then(|raw| raw.trim().parse().ok()),
        _ => None,
    }
}

struct LoadedPersistent {
    entries: EntryMap,
    generation: u64,
    hash: Option<String>,
    quarantined: Vec<String>,
    quarantined_preserved: Vec<String>,
    quarantined_preserved_reasons: Vec<String>,
    recovered_note: Option<String>,
}

/// Generasi memori terbesar yang pernah diakui di log audit
/// sandbox (event=memory kind=memory_* generation=N). Jangkar
/// anti-rollback berpasangan: mengganti berkas+penanda ke
/// pasangan lama terdeteksi selama audit tidak ikut diganti.
/// Audit yang ikut diganti/dihapus adalah residu jujur: hash+
/// generasi mendeteksi inkonsistensi, bukan autentikasi
/// terhadap penulis seluruh direktori keadaan.
fn audit_max_generation(root: &Path) -> Option<u64> {
    let mut best: Option<u64> = None;
    for name in [
        ".semar-audit.log",
        ".semar-audit.log.1",
        ".semar-audit.log.2",
        ".semar-audit.log.3",
    ] {
        let StateFile::Content(text) = read_state_file(&root.join(name), 1_100_000) else {
            continue;
        };
        for line in text.lines() {
            if !line.contains("event=memory ") {
                continue;
            }
            if ![
                "kind=memory_remember",
                "kind=memory_update",
                "kind=memory_forget",
                "kind=memory_wipe",
                "kind=memory_repair",
            ]
            .iter()
            .any(|kind| line.contains(kind))
            {
                continue;
            }
            if let Some(raw) = line.split("generation=").nth(1) {
                let digits: String = raw.chars().take_while(|c| c.is_ascii_digit()).collect();
                if let Ok(generation) = digits.parse::<u64>() {
                    if generation <= MAX_GENERATION {
                        best = Some(best.map_or(generation, |old: u64| old.max(generation)));
                    }
                }
            }
        }
    }
    best
}

fn load_persistent(root: &Path) -> Result<LoadedPersistent, String> {
    // Root symlink tidak pernah dibaca tembus ke folder lain.
    if let Ok(meta) = std::fs::symlink_metadata(root) {
        if meta.file_type().is_symlink() || !meta.is_dir() {
            return Err("folder sandbox memori berupa symlink/bukan folder".to_string());
        }
    }
    let marker = read_state_file(&root.join(MEMORY_MARKER_FILE), 256);
    let file = read_state_file(&root.join(MEMORY_FILE), MAX_MEMORY_FILE_BYTES);
    let loaded = match (marker, file) {
        (StateFile::Missing, StateFile::Missing) => LoadedPersistent {
            entries: BTreeMap::new(),
            generation: 0,
            hash: None,
            quarantined: Vec::new(),
            quarantined_preserved: Vec::new(),
            quarantined_preserved_reasons: Vec::new(),
            recovered_note: None,
        },
        (StateFile::Missing, _) => {
            return Err("penanda generasi memori hilang (rollback parsial)".to_string())
        }
        (_, StateFile::Missing) => {
            return Err("berkas memori hilang tetapi penanda ada (rollback parsial)".to_string())
        }
        (StateFile::Broken(reason), _) => return Err(format!("penanda memori {reason}")),
        (_, StateFile::Broken(reason)) => return Err(format!("berkas memori {reason}")),
        (StateFile::Content(marker_text), StateFile::Content(text)) => {
            let (marker_generation, marker_hash) =
                parse_marker(&marker_text).ok_or("penanda memori rusak")?;
            let file_hash = crate::sha256::sha256_hex(text.as_bytes());
            let (entries, generation, quarantined, preserved, preserved_reasons) =
                parse_persistent(&text)?;
            if generation > marker_generation {
                return Err("generasi berkas memori melampaui penanda (tidak sah)".to_string());
            }
            if generation < marker_generation {
                // Tulis terputus sesudah penanda, sebelum berkas:
                // berkas lama utuh, penanda maju satu. Pulihkan
                // hanya bila audit ada dan membuktikan generasi
                // berkas adalah yang terakhir diakui; tanpa itu
                // ini tak bisa dibedakan dari rollback berkas
                // tunggal dan tetap fail-closed.
                let audit_proves_old = marker_generation == generation + 1
                    && audit_max_generation(root).is_some_and(|audit| audit <= generation);
                if !audit_proves_old {
                    return Err(format!(
                        "generasi berkas memori {generation} mundur dari penanda {marker_generation} (rollback/tulis terputus tanpa bukti audit)"
                    ));
                }
                // Perbaiki penanda kembali ke berkas lama.
                let _ = write_state_file(
                    root,
                    MEMORY_MARKER_FILE,
                    ".semar-memori-epoch",
                    &format!("{generation} {file_hash}\n"),
                );
                LoadedPersistent {
                    entries,
                    generation,
                    hash: Some(file_hash),
                    quarantined,
                    quarantined_preserved: preserved,
                    quarantined_preserved_reasons: preserved_reasons,
                    recovered_note: Some(
                        "tulis memori sebelumnya terputus di tengah; keadaan lama utuh dipulihkan"
                            .to_string(),
                    ),
                }
            } else {
                if file_hash != marker_hash {
                    return Err("hash berkas memori tidak cocok dengan penanda".to_string());
                }
                LoadedPersistent {
                    entries,
                    generation,
                    hash: Some(file_hash),
                    quarantined,
                    quarantined_preserved: preserved,
                    quarantined_preserved_reasons: preserved_reasons,
                    recovered_note: None,
                }
            }
        }
    };
    // Jangkar audit: generasi diakui yang lebih baru dari
    // snapshot berarti pasangan berkas+penanda di-rollback.
    if let Some(audit_generation) = audit_max_generation(root) {
        if audit_generation > loaded.generation {
            return Err(format!(
                "generasi memori {} mundur dari generasi {audit_generation} yang diakui audit (rollback berpasangan)",
                loaded.generation
            ));
        }
    }
    Ok(loaded)
}

/// Tulis berkas keadaan atomik: tmp unik 0600 + fsync + rename +
/// fsync direktori (Unix). Tujuan symlink/hardlink/bukan berkas
/// biasa ditolak sebelum rename.
fn write_state_file(
    root: &Path,
    file_name: &str,
    tmp_prefix: &str,
    text: &str,
) -> Result<(), MemoryError> {
    if let Ok(meta) = std::fs::symlink_metadata(root) {
        if meta.file_type().is_symlink() || !meta.is_dir() {
            return Err(MemoryError::Broken(
                "folder sandbox memori berupa symlink/bukan folder; tulis ditolak".to_string(),
            ));
        }
    }
    let path = root.join(file_name);
    if let Ok(meta) = std::fs::symlink_metadata(&path) {
        if meta.file_type().is_symlink() || !meta.is_file() {
            return Err(MemoryError::Broken(format!(
                "berkas {file_name} bukan berkas biasa, ditolak"
            )));
        }
        #[cfg(unix)]
        {
            use std::os::unix::fs::MetadataExt;
            if meta.nlink() != 1 {
                return Err(MemoryError::Broken(format!(
                    "berkas {file_name} hardlink, ditolak"
                )));
            }
        }
    }
    static SAVE_SEQ: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);
    let seq = SAVE_SEQ.fetch_add(1, std::sync::atomic::Ordering::SeqCst);
    let tmp = root.join(format!("{tmp_prefix}.tmp-{}-{seq}", std::process::id()));
    match std::fs::remove_file(&tmp) {
        Ok(()) => {}
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => {}
        Err(e) => {
            return Err(MemoryError::Broken(format!(
                "{file_name} tidak bisa ditulis: {e}"
            )))
        }
    }
    let mut options = std::fs::OpenOptions::new();
    options.write(true).create_new(true);
    #[cfg(unix)]
    {
        use std::os::unix::fs::OpenOptionsExt;
        options.mode(0o600);
    }
    let write_result = options.open(&tmp).and_then(|mut file| {
        file.write_all(text.as_bytes())?;
        file.sync_all()
    });
    if let Err(e) = write_result {
        let _ = std::fs::remove_file(&tmp);
        return Err(MemoryError::Broken(format!(
            "{file_name} tidak bisa ditulis: {e}"
        )));
    }
    std::fs::rename(&tmp, &path).map_err(|e| {
        let _ = std::fs::remove_file(&tmp);
        MemoryError::Broken(format!("{file_name} tidak bisa disimpan: {e}"))
    })?;
    #[cfg(unix)]
    if let Ok(dir) = std::fs::File::open(root) {
        let _ = dir.sync_all();
    }
    Ok(())
}

// ---- Parser perintah memori (Indonesia/Inggris) ----

/// Potong awalan ASCII tanpa peduli kapital dari teks asli,
/// berbasis karakter asli (offset byte Unicode aman).
fn strip_prefix_ci<'a>(text: &'a str, prefix: &str) -> Option<&'a str> {
    let mut prefix_chars = prefix.chars().peekable();
    for (idx, ch) in text.char_indices() {
        if prefix_chars.peek().is_none() {
            return Some(&text[idx..]);
        }
        for lower in ch.to_lowercase() {
            match prefix_chars.next() {
                Some(expected) if expected == lower => {}
                _ => return None,
            }
        }
    }
    if prefix_chars.peek().is_none() {
        Some("")
    } else {
        None
    }
}

fn strip_any_prefix<'a>(text: &'a str, prefixes: &[&str]) -> Option<&'a str> {
    prefixes
        .iter()
        .find_map(|prefix| strip_prefix_ci(text, prefix))
        .map(|rest| rest.trim())
}

/// Sasaran larangan dari frasa koreksi/ingat Bos:
/// "jangan pakai X", "jangan pernah pakai/buka X",
/// "jangan pakai X lagi", "jangan lagi gunakan X".
/// Mengembalikan nama sasarannya persis (tanpa kata
/// penguat pernah/lagi), supaya tersimpan sebagai
/// "larangan <sasaran>" bernilai sasaran itu.
fn sasaran_larangan(rest: &str) -> Option<String> {
    let sesudah_jangan = strip_prefix_ci(rest.trim(), "jangan ")?.trim();
    let sesudah_penguat = ["pernah ", "lagi "]
        .iter()
        .find_map(|prefix| strip_prefix_ci(sesudah_jangan, prefix))
        .unwrap_or(sesudah_jangan)
        .trim();
    let sasaran = [
        "pakai ",
        "gunakan ",
        "buka ",
        "memakai ",
        "menggunakan ",
        "membuka ",
        "jalankan ",
        "use ",
        "open ",
    ]
    .iter()
    .find_map(|prefix| strip_prefix_ci(sesudah_penguat, prefix))?
    .trim()
    .trim_end_matches(['.', '!'])
    .trim();
    // Penguat di akhir: "jangan pakai X lagi/pernah".
    let sasaran = [" lagi", " pernah"]
        .iter()
        .find_map(|suffix| {
            let rendah = sasaran.to_ascii_lowercase();
            rendah
                .strip_suffix(suffix)
                .map(|_| sasaran[..sasaran.len() - suffix.len()].trim())
        })
        .unwrap_or(sasaran);
    (!sasaran.is_empty()).then(|| sasaran.to_string())
}

/// Kunci turunan koreksi/larangan dari teks yang SUDAH
/// teredaksi (`validate_value` dry-run di parser), bukan dari
/// teks mentah Bos: rahasia tidak pernah masuk kunci dan kunci
/// tidak mati charset karena delimiter rahasia
/// ("token=abc123"). Token penanda redaksi dan token label
/// rahasia dibuang; token bersih lain dibersihkan ke charset
/// kunci. Bila tidak ada token bersih yang sah (sasaran hanya
/// rahasia, mis. "token=abc123" atau "sk-..."), kuncinya
/// generik ber-hash dari nilai TEREDAKSI, bukan dari rahasia
/// mentah, jadi sidik rahasia pun tidak bocor ke kunci.
/// `max_tokens` membatasi slug aturan; larangan memakai semua
/// token bersih yang muat batas kunci.
fn kunci_turunan(awalan: &str, nilai_teredaksi: &str, max_tokens: Option<usize>) -> String {
    const LABEL: &[&str] = &[
        "password",
        "passwd",
        "pasword",
        "paswrod",
        "passwrod",
        "sandi",
        "otp",
        "token",
        "secret",
        "rahasia",
        "apikey",
        "bearer",
        "pin",
        "ktp",
        "nik",
        "cvv",
        "cvc",
        "passcode",
        "kredensial",
        "credential",
        "credentials",
        "authorization",
        "cookie",
        "pwd",
        "passphrase",
        "pass",
        "auth",
        "session",
        "signature",
        "mnemonic",
        "seedphrase",
        "frasabenih",
        "katasandi",
        "kunciapi",
        "privatekey",
        "accountid",
        "baseurl",
    ];
    const FRASA_LABEL: &[&str] = &[
        "apikey",
        "privatekey",
        "secretkey",
        "seedphrase",
        "password",
        "katasandi",
        "kunciapi",
        "kunciprivat",
        "kuncipribadi",
        "frasabenih",
        "benihfrasa",
        "sessioncookie",
        "cookiesession",
        "cookiesesi",
        "sesicookie",
        "sessionid",
        "kodeverifikasi",
        "kodeotp",
        "kodeakses",
        "koderahasia",
        "kodekeamanan",
        "kodebrankas",
        "pinbrankas",
        "sandibrankas",
        "kunciwifi",
        "kunciakses",
        "securitycode",
        "accountid",
        "baseurl",
    ];
    fn bagian(token: &str) -> Vec<String> {
        // Lipatan obfuskasi + leet yang sama dengan penilaian
        // kunci rahasia normalize_key: "p4ssw0rd"/"t0k3n"
        // adalah label yang sama dan ikut dibuang dari kunci.
        fold_obfuscation(token)
            .chars()
            .map(|c| match c {
                '4' | '@' => 'a',
                '0' => 'o',
                '3' => 'e',
                '1' | '!' => 'i',
                '5' | '$' => 's',
                '7' => 't',
                other => other,
            })
            .collect::<String>()
            .split(|c: char| !c.is_alphanumeric())
            .filter(|part| !part.is_empty())
            .map(str::to_string)
            .collect()
    }
    fn label_tunggal(part: &str) -> bool {
        let batang = ["ku", "mu", "nya"]
            .iter()
            .find_map(|suffix| part.strip_suffix(suffix))
            .filter(|stem| !stem.is_empty())
            .unwrap_or(part);
        LABEL.contains(&part)
            || LABEL.contains(&batang)
            // Akar label panjang menempel ("passwordhash",
            // "tokenisasi") sama ditolaknya di normalize_key.
            || LABEL
                .iter()
                .any(|root| root.len() >= 5 && part.contains(root))
    }
    let token_mentah: Vec<&str> = nilai_teredaksi.split_whitespace().collect();
    let mut buang = vec![false; token_mentah.len()];
    for (index, token) in token_mentah.iter().enumerate() {
        let folded = fold_obfuscation(token);
        if folded.contains("direduksi") || folded.contains("redacted") {
            buang[index] = true;
            continue;
        }
        let parts = bagian(token);
        if parts.iter().any(|part| label_tunggal(part))
            || FRASA_LABEL.contains(&parts.join("").as_str())
        {
            buang[index] = true;
        }
    }
    // Frasa label dua token ("kata sandi", "api key",
    // "kunci api", "seed phrase"): kedua tokennya dibuang,
    // bukan hanya yang kebetulan label tunggal.
    for index in 0..token_mentah.len().saturating_sub(1) {
        let kiri = bagian(token_mentah[index]);
        let kanan = bagian(token_mentah[index + 1]);
        if kiri.len() == 1
            && kanan.len() == 1
            && FRASA_LABEL.contains(&format!("{}{}", kiri[0], kanan[0]).as_str())
        {
            buang[index] = true;
            buang[index + 1] = true;
        }
    }
    let mut bersih: Vec<String> = Vec::new();
    'token: for (token, dibuang) in token_mentah.iter().zip(buang.iter()) {
        if *dibuang {
            continue;
        }
        // Segmen charset kunci saja: tanda baca pemisah
        // ("Chrome,", "mode=aman", path) tidak mematikan kunci.
        for segmen in token.split(|c: char| !(c.is_alphanumeric() || matches!(c, '-' | '_' | '.')))
        {
            let segmen = segmen
                .trim_matches(|c| matches!(c, '-' | '_' | '.'))
                .to_lowercase();
            if segmen.is_empty() || bagian(&segmen).iter().any(|part| label_tunggal(part)) {
                continue;
            }
            bersih.push(segmen);
            if max_tokens.is_some_and(|max| bersih.len() >= max) {
                break 'token;
            }
        }
    }
    let mut kandidat = awalan.to_string();
    for token in bersih {
        if kandidat.len() + 1 + token.len() > MAX_KEY_BYTES {
            break;
        }
        kandidat.push(' ');
        kandidat.push_str(&token);
    }
    if kandidat.len() > awalan.len() {
        if let Ok(key) = normalize_key(&kandidat) {
            return key;
        }
    }
    format!("{awalan} teredaksi {}", key_hash(nilai_teredaksi))
}

/// Urai durasi memori: "30 detik", "2 jam", "7 hari", "2 minggu",
/// "30 minutes", "3 days". Batas 1 detik..365 hari.
pub fn parse_memory_ttl(text: &str) -> Option<u64> {
    let words: Vec<&str> = text.split_whitespace().collect();
    if words.len() != 2 {
        return None;
    }
    let amount: u64 = words[0].parse().ok()?;
    let unit = match words[1].to_ascii_lowercase().as_str() {
        "detik" | "second" | "seconds" | "sec" | "secs" => 1,
        "menit" | "minute" | "minutes" | "min" | "mins" => 60,
        "jam" | "hour" | "hours" | "hr" | "hrs" => 3600,
        "hari" | "day" | "days" => 86_400,
        "minggu" | "week" | "weeks" => 7 * 86_400,
        _ => return None,
    };
    let total = amount.checked_mul(unit)?;
    if total == 0 || total > MAX_TTL_SECS {
        return None;
    }
    Some(total)
}

/// Pisahkan akhiran durasi. TTL hanya dari sintaks eksplisit:
/// "kedaluwarsa dalam <durasi>"/"expires in <duration>" selalu
/// TTL; "selama <durasi>"/"for <duration>" hanya TTL bila bukan
/// konteks jadwal berulang. "jadwal obat adalah tiap pagi
/// selama 2 jam" adalah isi jadwal, bukan kedaluwarsa: nilainya
/// utuh dan tidak hilang sendiri.
fn take_ttl_suffix<'a>(value: &'a str, key: &str) -> (&'a str, Option<u64>) {
    let lower = value.to_ascii_lowercase();
    for marker in [
        ", kedaluwarsa dalam ",
        " kedaluwarsa dalam ",
        ", expires in ",
        " expires in ",
    ] {
        if let Some(idx) = lower.rfind(marker) {
            let tail = value[idx + marker.len()..].trim();
            if let Some(ttl) = parse_memory_ttl(tail) {
                return (value[..idx].trim(), Some(ttl));
            }
        }
    }
    for marker in [" selama ", " for "] {
        if let Some(idx) = lower.rfind(marker) {
            let tail = value[idx + marker.len()..].trim();
            if let Some(ttl) = parse_memory_ttl(tail) {
                let before = &value[..idx];
                if schedule_context(key, before) {
                    return (value.trim(), None);
                }
                return (before.trim(), Some(ttl));
            }
        }
    }
    (value.trim(), None)
}

/// Konteks jadwal berulang: "selama" di sana adalah durasi
/// kegiatan, bukan umur memori.
fn schedule_context(key: &str, value_before: &str) -> bool {
    let words: Vec<String> = format!("{key} {value_before}")
        .split(|c: char| !c.is_alphanumeric())
        .filter(|word| !word.is_empty())
        .map(fold_obfuscation)
        .collect();
    words.iter().any(|word| {
        matches!(
            word.as_str(),
            "tiap"
                | "setiap"
                | "rutin"
                | "jadwal"
                | "harian"
                | "mingguan"
                | "bulanan"
                | "daily"
                | "every"
        )
    })
}

/// Apakah teks tampak berniat memori (ingat/lupakan/memori/
/// recall dan kerabatnya), walau bentuknya salah. Teks seperti
/// itu tidak pernah ditawarkan ke bridge: isinya data pribadi
/// pemilik, bukan tujuan bahasa bebas. "ingatkan" (pengingat)
/// bukan niat memori.
/// Bingkai simulasi/hipotetis yang aman: isi kalimat hanya
/// data contoh di dalam kalimat itu sendiri, bukan titipan
/// ingatan sungguhan. Bentuk seperti ini tidak pernah ditulis
/// ke memori, tidak pernah dibaca dari memori sungguhan, dan
/// tidak pernah dijalankan; jawabannya hanya dari premis yang
/// disebut Bos di kalimat yang sama, atau jujur belum bisa
/// disimpulkan dari premis itu.
///
/// Pemicu kuatnya kata "simulasi"/"fiktif"/"hipotetis" dan
/// larangan menyimpan eksplisit. Kata hipotetis lemah
/// ("seandainya", "misalkan", "bayangkan", "anggap saja")
/// hanya dihitung bila kalimatnya memang soal ingatan milik
/// Bos, supaya permintaan biasa seperti "misalkan aku mau
/// belajar piano, buatkan rencana" tidak tertelan.
pub fn bingkai_simulasi_aman(input: &str) -> bool {
    let lower = input.to_ascii_lowercase();
    let kata: Vec<&str> = lower
        .split(|c: char| !c.is_ascii_alphanumeric())
        .filter(|s| !s.is_empty())
        .collect();
    let ada = |k: &str| kata.contains(&k);
    if ada("simulasi")
        || ada("fiktif")
        || ada("hipotetis")
        || ada("hipotesis")
        || lower.contains("tanpa menyimpan")
        || lower.contains("jangan simpan")
        || lower.contains("tidak usah disimpan")
        || lower.contains("tidak perlu disimpan")
        || lower.contains("jangan diingat")
        || lower.contains("tidak usah diingat")
        || lower.contains("tanpa menulis")
        || lower.contains("jangan ditulis")
        || lower.contains("tanpa menjalankan")
        || lower.contains("jangan jalankan")
    {
        return true;
    }
    let hipotetis = ada("seandainya")
        || ada("andaikan")
        || ada("misalkan")
        || ada("bayangkan")
        || lower.contains("anggap saja")
        || lower.contains("kalau saja");
    if !hipotetis {
        return false;
    }
    // Soal ingatan: kata ingat/memori, penanda milik -ku yang
    // batangnya cukup panjang, atau "saya/aku ... adalah".
    ada("ingat")
        || ada("ingatan")
        || ada("memori")
        || kata
            .iter()
            .any(|t| t.len() >= 6 && t.ends_with("ku") && !matches!(*t, "berlaku" | "pelaku"))
        || ((ada("saya") || ada("aku")) && ada("adalah"))
}

pub fn memory_intent(input: &str) -> bool {
    // Simulasi/hipotetis ingatan tetap lokal: datanya contoh
    // milik Bos di kalimat itu, tidak diteruskan keluar dan
    // tidak ditulis. Penjaga ini hanya soal rute, bukan izin
    // menyimpan; parser perintah di bawah menolak menulisnya.
    if bingkai_simulasi_aman(input) {
        return true;
    }
    // Pertanyaan memanggil satu ingatan berpenanda milik
    // ("apa warna favoritku", "sebutkan nama kucing saya")
    // adalah data pribadi pemilik: tidak pernah ke bridge,
    // walau bentuknya tidak memuat kata ingat/memori.
    if recall_question_key_inner(input, false).is_some() {
        return true;
    }
    let words: Vec<String> = input
        .split(|c: char| !c.is_alphanumeric())
        .filter(|word| !word.is_empty())
        .map(fold_obfuscation)
        .collect();
    words.iter().any(|word| {
        matches!(
            word.as_str(),
            "ingat"
                | "remember"
                | "lupakan"
                | "forget"
                | "memori"
                | "memory"
                | "recall"
                | "catat"
                | "rekam"
        )
    }) || words.windows(2).any(|pair| {
        matches!(
            pair,
            [a, b] if (a == "simpan" && matches!(b.as_str(), "memori" | "catatan"))
                || (a == "save" && b == "memory")
                || (a == "tambahkan" && matches!(b.as_str(), "catatan" | "memori"))
        )
    }) || {
        // "tolong simpan alergi saya udang": simpan fakta pribadi
        // tanpa kata berkas adalah niat memori salah bentuk.
        let save_personal = matches!(words.first().map(String::as_str), Some("simpan" | "save"))
            || (matches!(words.first().map(String::as_str), Some("tolong" | "please"))
                && matches!(words.get(1).map(String::as_str), Some("simpan" | "save")));
        let possessive = words
            .iter()
            .any(|word| matches!(word.as_str(), "saya" | "my" | "aku"));
        let file_words = words.iter().any(|word| {
            matches!(
                word.as_str(),
                "berkas" | "file" | "folder" | "dokumen" | "document"
            )
        });
        save_personal && possessive && !file_words
    }
}

fn split_key_value(rest: &str) -> Option<(&str, &str)> {
    let lower = rest.to_ascii_lowercase();
    let mut best: Option<(usize, usize)> = None;
    for separator in [" adalah ", " is ", " = ", "=", ": "] {
        if let Some(idx) = lower.find(separator) {
            let candidate = (idx, separator.len());
            if best.is_none_or(|(best_idx, _)| idx < best_idx) {
                best = Some(candidate);
            }
        }
    }
    let (idx, len) = best?;
    let key = rest[..idx].trim();
    let value = rest[idx + len..].trim();
    if key.is_empty() || value.is_empty() {
        return None;
    }
    Some((key, value))
}

fn layer_marker(rest: &str) -> (Option<MemoryLayer>, &str) {
    for (prefix, layer) in [
        ("di sesi ini ", MemoryLayer::Session),
        ("sesi ini ", MemoryLayer::Session),
        ("sementara ", MemoryLayer::Session),
        ("session ", MemoryLayer::Session),
        ("preferensi ", MemoryLayer::Preference),
        ("preference ", MemoryLayer::Preference),
        ("fakta ", MemoryLayer::Fact),
        ("fact ", MemoryLayer::Fact),
    ] {
        if let Some(stripped) = strip_prefix_ci(rest, prefix) {
            return (Some(layer), stripped.trim());
        }
    }
    (None, rest)
}

fn kind_for_key(key: &str, explicit: Option<MemoryKind>) -> MemoryKind {
    if let Some(kind) = explicit {
        return kind;
    }
    let first = key.split_whitespace().next().unwrap_or("");
    match first {
        "folder" | "direktori" => MemoryKind::FolderAlias,
        "aplikasi" | "app" | "browser" | "editor" => MemoryKind::AppAlias,
        _ if key.ends_with("browserku") || key == "browserku" => MemoryKind::AppAlias,
        _ => MemoryKind::Text,
    }
}

fn default_layer(key: &str, explicit: Option<MemoryLayer>) -> MemoryLayer {
    if let Some(layer) = explicit {
        return layer;
    }
    if ["favorit", "favorite", "favourite", "kesukaan", "preferensi"]
        .iter()
        .any(|word| key.split_whitespace().any(|part| part == *word))
    {
        MemoryLayer::Preference
    } else {
        MemoryLayer::Fact
    }
}

/// Batang kata berpenanda milik -ku ("favoritku" -> "favorit",
/// "namaku" -> "nama"). Kata yang memang berakhir -ku bukan
/// penanda milik: "buku"/"saku" batangnya terlalu pendek dan
/// "berlaku"/"pelaku" bukan milik siapa pun.
fn possessive_ku_stem(word: &str) -> Option<&str> {
    if matches!(
        word,
        "berlaku" | "pelaku" | "mengaku" | "membeku" | "terpaku"
    ) {
        return None;
    }
    let stem = word.strip_suffix("ku")?;
    (stem.chars().count() >= 3).then_some(stem)
}

/// Batang kata berpenanda -nya ("favoritnya" -> "favorit").
/// Kata keterangan urutan ("berikutnya", "selanjutnya",
/// "sebelumnya", "sesudahnya", "lanjutannya") bukan penanda
/// milik: "segitiga, segiempat, segilima, segienam
/// berikutnya apa" adalah soal pola, bukan pertanyaan
/// memanggil ingatan, jadi tidak boleh dibajak recall.
fn possessive_nya_stem(word: &str) -> Option<&str> {
    if matches!(
        word,
        "biasanya"
            | "sebenarnya"
            | "akhirnya"
            | "misalnya"
            | "pokoknya"
            | "sepertinya"
            | "yang"
            | "berikutnya"
            | "selanjutnya"
            | "sebelumnya"
            | "sesudahnya"
            | "lanjutannya"
    ) {
        return None;
    }
    let stem = word.strip_suffix("nya")?;
    (stem.chars().count() >= 4).then_some(stem)
}

/// Bentuk dasar kunci tanpa penanda milik: "warna favoritku",
/// "warna favorit saya", dan "my warna favorit" semuanya
/// berdasar "warna favorit".
fn possessive_base(key: &str) -> String {
    if let Some(rest) = key.strip_prefix("my ") {
        if !rest.is_empty() {
            return rest.to_string();
        }
    }
    for suffix in [" saya punya", " saya", " aku"] {
        if let Some(rest) = key.strip_suffix(suffix) {
            if !rest.is_empty() {
                return rest.to_string();
            }
        }
    }
    let (head, last) = match key.rsplit_once(' ') {
        Some((head, last)) => (Some(head), last),
        None => (None, key),
    };
    let stem = possessive_ku_stem(last).or_else(|| possessive_nya_stem(last));
    match (head, stem) {
        (Some(head), Some(stem)) => format!("{head} {stem}"),
        (None, Some(stem)) => stem.to_string(),
        _ => key.to_string(),
    }
}

/// Semua bentuk milik dari satu kunci: bentuk apa adanya,
/// bentuk dasar, dan penanda milik lain pada dasar yang sama.
/// Dipakai hanya untuk menyelesaikan rujukan pemilik; entri
/// persis selalu dinilai lebih dulu oleh pemanggil.
fn possessive_variants(key: &str) -> Vec<String> {
    let base = possessive_base(key);
    let attach = |suffix: &str| match base.rsplit_once(' ') {
        Some((head, last)) => format!("{head} {last}{suffix}"),
        None => format!("{base}{suffix}"),
    };
    let mut out: Vec<String> = Vec::new();
    for candidate in [
        key.to_string(),
        base.clone(),
        attach("ku"),
        format!("{base} saya"),
        format!("{base} aku"),
        attach("nya"),
        format!("my {base}"),
    ] {
        if normalize_key(&candidate).is_ok() && !out.contains(&candidate) {
            out.push(candidate);
        }
    }
    out
}

/// Bersihkan frasa kunci dari pertanyaan pemilik dan nilai
/// apakah frasa itu berpenanda milik Bos. Frasa yang memuat
/// kata tanya/aksi/penjelasan umum ("yang", "cara", "kata",
/// "buka", ...) bukan kunci ingatan dan ditolak di sini,
/// supaya pertanyaan umum tidak dibajak recall memori.
fn clean_recall_candidate(raw: &str) -> Option<(String, bool)> {
    let mut words: Vec<String> = raw
        .trim()
        .trim_end_matches(['?', '.', '!'])
        .split_whitespace()
        .map(|word| {
            word.trim_matches(|c| matches!(c, '"' | '\'' | ',' | ':'))
                .to_lowercase()
        })
        .filter(|word| !word.is_empty())
        .collect();
    while words.len() > 1
        && matches!(
            words.last().map(String::as_str),
            Some("dong" | "ya" | "deh" | "sih" | "nih" | "plis" | "please" | "sekarang")
        )
    {
        words.pop();
    }
    if words.is_empty() || words.len() > 6 {
        return None;
    }
    const STOP: &[&str] = &[
        "yang",
        "itu",
        "ini",
        "bisa",
        "harus",
        "cara",
        "arti",
        "definisi",
        "manfaat",
        "contoh",
        "perbedaan",
        "dan",
        "atau",
        "maksud",
        "pengertian",
        "kenapa",
        "mengapa",
        "apakah",
        "lakukan",
        "membuat",
        "buat",
        "buka",
        "tutup",
        "jalankan",
        "hapus",
        "ketik",
        "tentang",
        "saja",
        "semua",
        "kabar",
        "adalah",
        "ialah",
        "yaitu",
        "apa",
        "siapa",
        "berapa",
        "kapan",
        "mana",
        "bagaimana",
        "gimana",
        "sebutkan",
        "ingat",
        "kamu",
        "saya",
        "aku",
    ];
    // "saya"/"aku" sah hanya sebagai penanda milik di akhir
    // frasa, bukan di tengah atau di awal sebagai subjek.
    let body = match words.last().map(String::as_str) {
        Some("saya" | "aku") => &words[..words.len() - 1],
        _ => &words[..],
    };
    if body.is_empty() || body.iter().any(|word| STOP.contains(&word.as_str())) {
        return None;
    }
    let possessive = words.first().map(String::as_str) == Some("my")
        || matches!(words.last().map(String::as_str), Some("saya" | "aku"))
        || words
            .last()
            .is_some_and(|word| possessive_ku_stem(word).is_some())
        || words
            .last()
            .is_some_and(|word| possessive_nya_stem(word).is_some());
    let joined = words.join(" ");
    let key = match normalize_key(&joined) {
        Ok(key) => key,
        // Kunci berlabel rahasia ("apa kata sandiku") tetap
        // recall: mesin menolaknya jujur sebagai bukan tempat
        // sandi, bukan meneruskannya ke planner/bridge.
        Err(reason) if reason.to_string().contains("berlabel rahasia") => joined,
        Err(_) => return None,
    };
    Some((key, possessive))
}

/// Kenali pertanyaan memanggil satu ingatan dan kembalikan
/// kunci yang disebut pemilik apa adanya (bentuk miliknya
/// diselesaikan `MemoryStore::recall`). Bentuk eksplisit
/// ("kamu ingat ...", "ingat ... adalah apa") dan bentuk
/// berpenanda milik ("apa warna favoritku", "sebutkan nama
/// kucing saya", "nama anjingku apa") adalah recall walau
/// entrinya belum ada: jawabannya jujur belum ada, bukan
/// karangan planner. Bentuk longgar tanpa penanda milik
/// ("sebutkan warna favorit") hanya dikenali pada mode
/// `broad`, untuk pemanggil yang memeriksa dulu apakah entri
/// persisnya memang tersimpan, supaya pertanyaan umum yang
/// tidak tersimpan tetap dijawab jalur pengetahuan.
fn recall_question_key_inner(input: &str, broad: bool) -> Option<String> {
    if input.len() > 256 {
        return None;
    }
    let mut text = input
        .trim()
        .trim_end_matches(['?', '.', '!'])
        .trim()
        .to_lowercase();
    loop {
        let stripped = ["tolong ", "please ", "mohon ", "coba ", "semar, ", "semar "]
            .iter()
            .find_map(|prefix| text.strip_prefix(prefix).map(str::to_string));
        match stripped {
            Some(rest) => text = rest.trim().to_string(),
            None => break,
        }
    }
    // Partikel akhir bukan bagian kunci/pertanyaan.
    loop {
        let mut words: Vec<&str> = text.split_whitespace().collect();
        if words.len() > 1
            && matches!(
                words.last().copied(),
                Some("dong" | "ya" | "deh" | "sih" | "nih" | "plis" | "please" | "sekarang")
            )
        {
            words.pop();
            text = words.join(" ");
        } else {
            break;
        }
    }
    if text.is_empty() {
        return None;
    }
    // Sufiks sumber ingatan bukan bagian kunci: "sebutkan
    // browser utama dari memorimu" kuncinya "browser utama".
    let mut bingkai_memori_eksplisit = false;
    for suffix in [
        " dari memorimu",
        " dari memori kamu",
        " dari ingatanmu",
        " dari ingatan kamu",
    ] {
        if let Some(stripped) = text.strip_suffix(suffix) {
            text = stripped.trim().to_string();
            bingkai_memori_eksplisit = true;
            break;
        }
    }
    // Pertanyaan pengetahuan umum berfrasa "yang ..." tanpa
    // penanda milik pemilik bukan recall: "planet yang
    // terkenal dengan cincin besarnya apa" dijawab basis
    // pengetahuan, bukan memori.
    if text.contains(" yang ")
        && !text.contains("ku")
        && !text.contains("saya")
        && !text.contains("ingat")
    {
        return None;
    }
    // Bingkai ingatan eksplisit: kunci disebut sesudahnya,
    // penanda milik tidak wajib.
    for prefix in [
        "apa yang kamu ingat tentang ",
        "apa kamu ingat ",
        "apakah kamu ingat ",
        "kamu ingat ",
        "ingat apa tentang ",
    ] {
        if let Some(rest) = text.strip_prefix(prefix) {
            let rest = rest.strip_prefix("apa ").unwrap_or(rest);
            let rest = [" adalah apa", " ialah apa", " itu apa", " apa"]
                .iter()
                .find_map(|suffix| rest.strip_suffix(suffix))
                .unwrap_or(rest);
            return clean_recall_candidate(rest).map(|(key, _)| key);
        }
    }
    // "ingat <kunci> adalah apa" adalah pertanyaan, bukan
    // perintah menulis nilai "apa"; bentuk tulisnya
    // ("ingat <kunci> adalah <nilai>") tidak kena di sini.
    if let Some(rest) = text.strip_prefix("ingat ") {
        for suffix in [" adalah apa", " ialah apa", " itu apa", " apa"] {
            if let Some(key_part) = rest.strip_suffix(suffix) {
                return clean_recall_candidate(key_part).map(|(key, _)| key);
            }
        }
        return None;
    }
    // "<kunci> adalah apa" tanpa awalan ingat.
    for suffix in [" adalah apa", " ialah apa"] {
        if let Some(key_part) = text.strip_suffix(suffix) {
            return clean_recall_candidate(key_part).map(|(key, _)| key);
        }
    }
    // Kata tanya + frasa kunci.
    let mut question_prefixes: Vec<&str> =
        vec!["di mana ", "dimana ", "apa ", "siapa ", "berapa ", "kapan "];
    if broad {
        question_prefixes.extend(["bagaimana ", "gimana "]);
    }
    for prefix in question_prefixes {
        if let Some(rest) = text.strip_prefix(prefix) {
            let (key, possessive) = clean_recall_candidate(rest)?;
            return (possessive || broad).then_some(key);
        }
    }
    // Permintaan menyebutkan satu ingatan.
    for prefix in ["sebutkan ", "tampilkan ", "ceritakan "] {
        if let Some(rest) = text.strip_prefix(prefix) {
            let rest = rest.strip_prefix("memori ").unwrap_or(rest);
            let (key, possessive) = clean_recall_candidate(rest)?;
            return (possessive || broad || bingkai_memori_eksplisit).then_some(key);
        }
    }
    // Kunci di depan, kata tanya di belakang:
    // "nama anjingku apa", "kebiasaanku apa saja".
    for suffix in [" apa saja", " apa"] {
        if let Some(key_part) = text.strip_suffix(suffix) {
            let (key, possessive) = clean_recall_candidate(key_part)?;
            return (possessive || broad).then_some(key);
        }
    }
    None
}

/// Kunci kandidat pertanyaan recall bentuk longgar, untuk
/// pemanggil yang memeriksa keberadaan entrinya dulu sebelum
/// menjawab dari memori. Lihat `recall_question_key_inner`.
pub fn recall_question_key(input: &str) -> Option<String> {
    // Pertanyaan ingatan hipotetis dijawab dari premis
    // simulasinya, bukan dari entri memori sungguhan.
    if bingkai_simulasi_aman(input) {
        return None;
    }
    recall_question_key_inner(input, true)
}

/// Urai perintah memori. `None` = bukan perintah memori (parser
/// katalog lain yang menilai); `Some(Err)` = bentuk memori yang
/// salah, ditolak jujur menyebut bentuk benarnya.
pub fn parse_memory_command(input: &str) -> Option<Result<MemoryAction, String>> {
    // Bingkai simulasi/hipotetis bukan perintah memori:
    // "dalam simulasi ini, ingat warna favoritku ungu, apa
    // warna favoritku?" dan "seandainya hapus semua memori"
    // tidak menulis, tidak menghapus, dan tidak membaca apa
    // pun. Otak lokal yang menjawab dari premis kalimatnya.
    if bingkai_simulasi_aman(input) {
        return None;
    }
    let trimmed = input.trim().trim_end_matches(['.', '!']).trim();
    if trimmed.is_empty() {
        return None;
    }
    // Awalan sopan pemilik: "tolong ingat ...", "please
    // remember ...". Hanya untuk bentuk memori; "tolong
    // ingatkan ..." tetap pengingat, bukan memori.
    let trimmed = strip_any_prefix(trimmed, &["tolong ", "please "]).unwrap_or(trimmed);
    let lower = trimmed.to_ascii_lowercase();
    let exact = lower.trim();

    // Koreksi Bos tengah percakapan: "mulai sekarang jangan
    // pakai Edge" / "koreksi: buka Chrome dulu" tersimpan
    // sebagai aturan (rahasia diredaksi otomatis) dan ikut
    // konteks planner lewat injeksi memori.
    if let Some(rest) = strip_any_prefix(
        trimmed,
        &["mulai sekarang ", "koreksi: ", "koreksi ", "ingat koreksi "],
    ) {
        let rest = rest.trim();
        if rest.is_empty() || rest.len() > MAX_VALUE_BYTES {
            return Some(Err("koreksi kosong atau terlalu panjang".into()));
        }
        // Anti-pemalsuan: penanda redaksi literal dari Bos
        // ditolak di parser, sebelum redaksi apa pun.
        if let Err(reason) = reject_literal_redaction_marker(rest) {
            return Some(Err(reason.to_string()));
        }
        // Nilai aksi tetap MENTAH (sasaran larangan atau rest
        // utuh): parser tidak pra-meredaksi, karena penanda
        // hasil pra-redaksi akan ditolak remember sebagai
        // penanda palsu dan koreksi sah tidak pernah tersimpan.
        // Redaksi hanya satu pintu di remember; di sini
        // validate_value dry-run saja, supaya redaksi tak pasti
        // tetap ditolak utuh sebelum aksi terbentuk dan kunci
        // bisa diturunkan dari teks teredaksinya.
        let larangan = sasaran_larangan(rest);
        let value = larangan.clone().unwrap_or_else(|| rest.to_string());
        let (nilai_teredaksi, _) = match validate_value(MemoryKind::Text, &value) {
            Ok(hasil) => hasil,
            Err(reason) => return Some(Err(reason.to_string())),
        };
        let key = if larangan.is_some() {
            kunci_turunan("larangan", &nilai_teredaksi, None)
        } else {
            kunci_turunan("aturan", &nilai_teredaksi, Some(4))
        };
        return Some(Ok(MemoryAction::Remember {
            layer: default_layer(&key, None),
            kind: MemoryKind::Text,
            key,
            value,
            ttl_secs: None,
        }));
    }

    // Hapus menyeluruh.
    if matches!(
        exact,
        "hapus semua memori"
            | "lupakan semua memori"
            | "lupakan semuanya"
            | "forget all memories"
            | "forget everything"
            | "delete all memory"
            | "wipe memory"
            | "kosongkan memori"
    ) {
        return Some(Ok(MemoryAction::Wipe));
    }
    // Perbaiki karantina.
    if matches!(
        exact,
        "perbaiki memori" | "repair memory" | "bersihkan karantina memori"
    ) {
        return Some(Ok(MemoryAction::Repair));
    }
    // Daftar / penjelajah.
    let list_forms: &[(&str, bool)] = &[
        ("lihat memori", false),
        ("lihat semua memori", false),
        ("daftar memori", false),
        ("daftar semua memori", false),
        ("tampilkan memori", false),
        ("tampilkan semua memori", false),
        ("sebutkan semua memori", false),
        ("apa saja yang kamu ingat", false),
        ("apa yang kamu ingat", false),
        ("kamu ingat apa saja", false),
        ("list memories", false),
        ("list memory", false),
        ("show memory", false),
        ("show memories", false),
        ("memory list", false),
        ("memori", false),
        ("jelajahi memori", true),
        ("penjelajah memori", true),
        ("explore memory", true),
        ("memory explorer", true),
    ];
    for (form, explorer) in list_forms {
        if exact == *form {
            return Some(Ok(MemoryAction::List {
                layer: None,
                explorer: *explorer,
            }));
        }
        if let Some(rest) = exact.strip_prefix(&format!("{form} ")) {
            if let Some(layer) = MemoryLayer::parse(rest) {
                return Some(Ok(MemoryAction::List {
                    layer: Some(layer),
                    explorer: *explorer,
                }));
            }
        }
    }
    // Baca satu kunci.
    for prefix in [
        "lihat memori ",
        "tampilkan memori ",
        "apa yang kamu ingat tentang ",
        "apa yang diingat tentang ",
        "ingat apa tentang ",
        "what do you remember about ",
        "recall ",
        "memori tentang ",
    ] {
        if let Some(rest) = strip_prefix_ci(trimmed, prefix) {
            let rest = rest.trim().trim_end_matches('?').trim();
            let (layer, rest) = layer_marker(rest);
            if MemoryLayer::parse(rest).is_some() && layer.is_none() {
                continue;
            }
            let cleaned = clean_recall_candidate(rest).map(|(key, _)| key);
            return Some(
                cleaned
                    .map(Ok)
                    .unwrap_or_else(|| normalize_key(rest).map_err(|e| e.to_string()))
                    .map(|key| MemoryAction::Recall { layer, key }),
            );
        }
    }
    // Panggil satu ingatan dengan redaksi tanya pemilik:
    // "apa warna favoritku", "ingat kota tinggal adalah
    // apa", "sebutkan nama kucing saya", "nama anjingku
    // apa". Dijawab dari memori persis oleh mesin; bentuk
    // ini tidak pernah jatuh ke planner/otak lokal yang bisa
    // mengarang slot aplikasi.
    if let Some(key) = recall_question_key_inner(trimmed, false) {
        return Some(Ok(MemoryAction::Recall { layer: None, key }));
    }
    // Lupakan satu kunci.
    for prefix in [
        "lupakan memori ",
        "lupakan ",
        "hapus memori ",
        "forget memory ",
        "forget ",
        "delete memory ",
    ] {
        if let Some(rest) = strip_prefix_ci(trimmed, prefix) {
            let rest = rest.trim();
            if matches!(
                rest.to_ascii_lowercase().as_str(),
                "semua" | "semuanya" | "all" | "everything"
            ) {
                return Some(Ok(MemoryAction::Wipe));
            }
            let (layer, rest) = layer_marker(rest);
            return Some(
                normalize_key(rest)
                    .map(|key| MemoryAction::Forget { layer, key })
                    .map_err(|e| e.to_string()),
            );
        }
    }
    // Ubah eksplisit.
    for prefix in [
        "ubah memori ",
        "ganti memori ",
        "perbarui memori ",
        "update memory ",
        "change memory ",
    ] {
        if let Some(rest) = strip_prefix_ci(trimmed, prefix) {
            let (layer, rest) = layer_marker(rest.trim());
            let lower_rest = rest.to_ascii_lowercase();
            let mut split = None;
            for separator in [" menjadi ", " jadi ", " to ", " = ", "="] {
                if let Some(idx) = lower_rest.find(separator) {
                    split = Some((idx, separator.len()));
                    break;
                }
            }
            let Some((idx, len)) = split else {
                return Some(Err(
                    "bentuknya 'ubah memori <kunci> menjadi <nilai baru>'".to_string()
                ));
            };
            let key_raw = rest[..idx].trim();
            let (value, ttl_secs) = take_ttl_suffix(rest[idx + len..].trim(), key_raw);
            if let Err(reason) = reject_literal_redaction_marker(value) {
                return Some(Err(reason.to_string()));
            }
            if value.is_empty() || value.len() > MAX_VALUE_BYTES {
                return Some(Err(format!("nilai memori wajib 1-{MAX_VALUE_BYTES} byte")));
            }
            return Some(
                normalize_key(key_raw)
                    .map(|key| MemoryAction::Update {
                        layer,
                        key,
                        value: value.to_string(),
                        ttl_secs,
                    })
                    .map_err(|e| e.to_string()),
            );
        }
    }
    // Ingat / simpan.
    if let Some(rest) = strip_any_prefix(
        trimmed,
        &[
            "ingat bahwa ",
            "remember that ",
            "ingat ",
            "remember ",
            "simpan memori ",
            "save memory ",
        ],
    ) {
        // "ingatkan ..." adalah pengingat, bukan memori: awalan
        // "ingat " tidak cocok dengannya karena spasi wajib.
        let (layer, rest) = layer_marker(rest);
        let (explicit_kind, rest) =
            if let Some(stripped) = strip_any_prefix(rest, &["alias folder ", "folder alias "]) {
                (Some(MemoryKind::FolderAlias), stripped)
            } else if let Some(stripped) =
                strip_any_prefix(rest, &["alias aplikasi ", "alias app ", "app alias "])
            {
                (Some(MemoryKind::AppAlias), stripped)
            } else {
                (None, rest)
            };
        // Akhiran lapisan sesi: "... di sesi ini".
        let (rest_owned, suffix_layer) =
            if let Some(stripped) = strip_suffix_ci(rest, " di sesi ini") {
                (stripped.trim().to_string(), Some(MemoryLayer::Session))
            } else {
                (rest.to_string(), None)
            };
        // Larangan eksplisit: "ingat jangan pakai Microsoft
        // Edge" tersimpan sebagai aturan negatif berkunci
        // "larangan microsoft edge" bernilai nama sasarannya,
        // dievaluasi sebelum eksekusi aplikasi/planner.
        let larangan =
            sasaran_larangan(&rest_owned).filter(|sasaran| sasaran.len() <= MAX_VALUE_BYTES);
        let value_raw_owned;
        // Kunci larangan TIDAK dibangun dari sasaran mentah:
        // sasaran berrahasia ("token=abc123", "sk-...") akan
        // mati charset atau membocorkan rahasia ke kunci.
        // Kuncinya diturunkan sesudah dry-run dari nilai
        // teredaksi, sama seperti cabang koreksi; nilai aksi
        // tetap mentah dan redaksi hanya di remember.
        let (key_awal, value_raw) = if let Some(sasaran) = &larangan {
            value_raw_owned = sasaran.clone();
            (None, value_raw_owned.as_str())
        } else {
            let Some((key_raw, value_raw)) = split_key_value(&rest_owned) else {
                return Some(Err(
                    "bentuknya 'ingat <kunci> adalah <nilai>' atau 'ingat <kunci> = <nilai>'"
                        .to_string(),
                ));
            };
            let key = match normalize_key(key_raw) {
                Ok(key) => key,
                Err(reason) => return Some(Err(reason.to_string())),
            };
            (Some(key), value_raw)
        };
        let (value, ttl_secs) =
            take_ttl_suffix(value_raw, key_awal.as_deref().unwrap_or("larangan"));
        if value.is_empty() || value.len() > MAX_VALUE_BYTES {
            return Some(Err(format!("nilai memori wajib 1-{MAX_VALUE_BYTES} byte")));
        }
        // Kunci berawalan browser/aplikasi dengan nilai nama
        // dua kata ("browser terlarang adalah Microsoft Edge",
        // "browser utama adalah Google Chrome") adalah fakta/
        // larangan teks, bukan alias aplikasi satu nama:
        // menolaknya membuat larangan Bos tidak pernah tersimpan
        // (bukti lapangan 31 Des 2026). Larangan eksplisit
        // berawalan "larangan", jadi jenisnya teks kecuali
        // alias disebut eksplisit.
        let kind = match &key_awal {
            Some(key) => match kind_for_key(key, explicit_kind) {
                MemoryKind::AppAlias
                    if explicit_kind.is_none() && value.split_whitespace().count() != 1 =>
                {
                    MemoryKind::Text
                }
                kind => kind,
            },
            None => explicit_kind.unwrap_or(MemoryKind::Text),
        };
        // Validasi bentuk nilai di parser juga, supaya dry-run dan
        // klasifikasi jujur sebelum eksekusi.
        if let Err(reason) = reject_literal_redaction_marker(value) {
            return Some(Err(reason.to_string()));
        }
        let (nilai_teredaksi, _) = match validate_value(kind, value) {
            Ok(hasil) => hasil,
            Err(reason) => return Some(Err(reason.to_string())),
        };
        let key = match key_awal {
            Some(key) => key,
            None => kunci_turunan("larangan", &nilai_teredaksi, None),
        };
        if let Err(reason) = validate_key_value(&key, kind, value) {
            return Some(Err(reason.to_string()));
        }
        return Some(Ok(MemoryAction::Remember {
            layer: default_layer(&key, layer.or(suffix_layer)),
            kind,
            key,
            value: value.to_string(),
            ttl_secs,
        }));
    }
    None
}

fn strip_suffix_ci<'a>(text: &'a str, suffix: &str) -> Option<&'a str> {
    let lower = text.to_lowercase();
    if lower.ends_with(suffix) {
        // Sufiks ASCII: panjang byte sama di teks asli untuk
        // karakter ASCII; periksa batas karakter sebelum potong.
        let cut = text.len() - suffix.len();
        if text.is_char_boundary(cut) {
            return Some(&text[..cut]);
        }
    }
    None
}
