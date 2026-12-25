//! Receipt tiap aksi dan tumpukan undo terbatas.
//!
//! Setiap aksi yang benar-benar terjadi meninggalkan receipt: apa
//! yang dilakukan, ke target mana, keadaan sebelum dan sesudah,
//! hasil verifikasi, dan apakah aksi itu bisa dibatalkan. Receipt
//! adalah catatan untuk pemilik, jadi isinya harus aman dibaca dan
//! disimpan: konstruktornya menyaring rahasia dan isi mentah dari
//! semua field teks sebelum receipt dibuat. Token, path, email,
//! tautan, dan kutipan panjang digenerikkan; yang tersisa hanya
//! ringkasan yang cukup untuk mengenali aksinya.
//!
//! Undo hanya untuk aksi reversibel yang punya petunjuk cara
//! membatalkannya. Tumpukan receipt maks 50 entri dan kedaluwarsa
//! 5 menit; waktu selalu diberikan pemanggil (`at_ms`/`now_ms`)
//! supaya perilakunya teruji tanpa jam sistem.

/// Umur maksimum receipt untuk undo: 5 menit sejak aksi terjadi.
pub const RECEIPT_TTL_MS: u64 = 5 * 60 * 1_000;

/// Jumlah receipt maksimum yang disimpan untuk undo.
pub const MAX_RECEIPTS: usize = 50;

/// Batas panjang satu field teks receipt sesudah disaring.
const MAX_FIELD_CHARS: usize = 160;

/// Seberapa jauh satu aksi bisa dibatalkan.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Reversibility {
    /// Bisa dibatalkan penuh lewat petunjuk undo-nya.
    Reversible,
    /// Sebagian bisa dipulihkan; undo-nya wajib izin pemilik.
    Partial,
    /// Tidak bisa dibatalkan.
    Irreversible,
    /// Belum diketahui; perlakukan seperti tidak bisa dibatalkan.
    Unknown,
}

/// Catatan satu aksi yang sudah terjadi. Semua field teks sudah
/// disaring konstruktor; jangan mengisi field langsung dari isi
/// layar atau berkas mentah.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Receipt {
    pub id: u64,
    pub task_id: String,
    pub action: String,
    pub target: String,
    pub at_ms: u64,
    pub before: String,
    pub after: String,
    pub verification: String,
    pub reversibility: Reversibility,
    pub undo_hint: Option<String>,
}

impl Receipt {
    /// Buat receipt; semua field teks disaring lebih dulu.
    #[allow(clippy::too_many_arguments)]
    pub fn new(
        id: u64,
        task_id: impl Into<String>,
        action: impl Into<String>,
        target: impl Into<String>,
        at_ms: u64,
        before: impl Into<String>,
        after: impl Into<String>,
        verification: impl Into<String>,
        reversibility: Reversibility,
        undo_hint: Option<String>,
    ) -> Self {
        Receipt {
            id,
            task_id: sanitize_text(&task_id.into()),
            action: sanitize_text(&action.into()),
            target: sanitize_text(&target.into()),
            at_ms,
            before: sanitize_text(&before.into()),
            after: sanitize_text(&after.into()),
            verification: sanitize_text(&verification.into()),
            reversibility,
            undo_hint: undo_hint.map(|hint| sanitize_text(&hint)),
        }
    }

    /// Undo otomatis hanya untuk aksi reversibel yang cara
    /// membatalkannya tercatat. Kelas lain (termasuk sebagian)
    /// selalu lewat izin pemilik, bukan tumpukan ini.
    pub fn is_undoable(&self) -> bool {
        self.reversibility == Reversibility::Reversible && self.undo_hint.is_some()
    }

    fn is_expired(&self, now_ms: u64) -> bool {
        now_ms.saturating_sub(self.at_ms) > RECEIPT_TTL_MS
    }
}

/// Tumpukan receipt untuk undo, entri terbaru di ujung.
#[derive(Debug, Clone, Default)]
pub struct ReceiptStack {
    receipts: Vec<Receipt>,
}

impl ReceiptStack {
    pub fn new() -> Self {
        ReceiptStack {
            receipts: Vec::new(),
        }
    }

    /// Tambahkan receipt; entri tertua dibuang bila tumpukan penuh.
    /// Field teks disaring ulang di sini: receipt yang dibuat
    /// dengan mengisi field langsung tidak bisa menyelundupkan
    /// rahasia melewati konstruktor.
    pub fn push(&mut self, mut receipt: Receipt) {
        receipt.task_id = sanitize_text(&receipt.task_id);
        receipt.action = sanitize_text(&receipt.action);
        receipt.target = sanitize_text(&receipt.target);
        receipt.before = sanitize_text(&receipt.before);
        receipt.after = sanitize_text(&receipt.after);
        receipt.verification = sanitize_text(&receipt.verification);
        receipt.undo_hint = receipt.undo_hint.map(|hint| sanitize_text(&hint));
        self.receipts.push(receipt);
        while self.receipts.len() > MAX_RECEIPTS {
            self.receipts.remove(0);
        }
    }

    /// Receipt paling baru, apa pun kelas reversibelnya.
    pub fn last(&self) -> Option<&Receipt> {
        self.receipts.last()
    }

    /// Receipt dengan id ini, di posisi mana pun di tumpukan.
    pub fn get(&self, id: u64) -> Option<&Receipt> {
        self.receipts.iter().find(|r| r.id == id)
    }

    pub fn len(&self) -> usize {
        self.receipts.len()
    }

    pub fn is_empty(&self) -> bool {
        self.receipts.is_empty()
    }

    /// Kosongkan tumpukan, misalnya saat reset: panel dan konteks
    /// mulai bersih selaras.
    pub fn clear(&mut self) {
        self.receipts.clear();
    }

    /// Buang receipt yang sudah kedaluwarsa pada `now_ms`;
    /// mengembalikan jumlah yang dibuang.
    pub fn prune_expired(&mut self, now_ms: u64) -> usize {
        let before = self.receipts.len();
        self.receipts.retain(|r| !r.is_expired(now_ms));
        before - self.receipts.len()
    }

    /// Ambil receipt terbaru untuk di-undo, bila memang boleh.
    ///
    /// Hanya receipt paling baru yang boleh diambil: membatalkan
    /// aksi lama sementara ada aksi lebih baru di atasnya bisa
    /// menimpa keadaan yang lebih baru, dan itu wajib izin pemilik
    /// lewat jalur lain. Receipt kedaluwarsa dibuang lebih dulu.
    pub fn pop_undoable(&mut self, now_ms: u64) -> Option<Receipt> {
        self.prune_expired(now_ms);
        match self.receipts.last() {
            Some(receipt) if receipt.is_undoable() => self.receipts.pop(),
            _ => None,
        }
    }
}

/// Saring satu field teks receipt dari rahasia dan isi mentah.
///
/// Penyaring sederhana yang sengaja cenderung berlebihan:
/// token panjang, path, email, tautan, angka panjang, nilai sesudah
/// label sensitif (token/sandi/kunci/…), dan kutipan panjang
/// diganti label generik. Kata biasa dibiarkan supaya receipt tetap
/// terbaca manusia.
pub fn sanitize_text(text: &str) -> String {
    let without_quotes = generalize_long_quotes(text);
    let tokens: Vec<&str> = without_quotes.split_whitespace().collect();
    // Rangkaian grup angka (mis. nomor kartu/OTP yang dipecah spasi)
    // digenerikkan utuh bila total digitnya panjang.
    let mut digit_group = vec![false; tokens.len()];
    let mut run_start = 0usize;
    let mut run_digits = 0usize;
    for index in 0..=tokens.len() {
        let digits = if index < tokens.len() {
            let token = tokens[index].trim_matches(|c: char| !c.is_ascii_alphanumeric());
            if !token.is_empty() && token.chars().all(|c| c.is_ascii_digit() || c == '-') {
                token.chars().filter(|c| c.is_ascii_digit()).count()
            } else {
                0
            }
        } else {
            0
        };
        if digits > 0 {
            if run_digits == 0 {
                run_start = index;
            }
            run_digits += digits;
        } else {
            if run_digits >= 12 {
                for slot in &mut digit_group[run_start..index] {
                    *slot = true;
                }
            }
            run_digits = 0;
        }
    }
    let mut out: Vec<String> = Vec::new();
    let mut redact_next = false;
    for (index, token) in tokens.iter().enumerate() {
        let token = *token;
        if digit_group[index] {
            out.push("[angka]".to_string());
            redact_next = false;
            continue;
        }
        if redact_next {
            out.push("[rahasia]".to_string());
            redact_next = false;
            continue;
        }
        let lower = token.to_lowercase();
        if is_sensitive_label(&lower) {
            out.push(token.to_string());
            redact_next = true;
            continue;
        }
        out.push(sanitize_token(token, &lower));
    }
    let joined = out.join(" ");
    if joined.chars().count() > MAX_FIELD_CHARS {
        let truncated: String = joined.chars().take(MAX_FIELD_CHARS).collect();
        format!("{truncated}…")
    } else {
        joined
    }
}

/// Label seperti `token:`, `password=`, `kunci` membuat kata
/// berikutnya dianggap nilai rahasia.
const SENSITIVE_LABELS: &[&str] = &[
    "token", "password", "passwd", "sandi", "kunci", "key", "secret", "rahasia", "bearer", "otp",
    "pin", "api-key", "apikey", "api_key",
];

fn is_sensitive_label(lower_token: &str) -> bool {
    // "Bearer <token>" tidak memakai titik dua.
    if lower_token == "bearer" {
        return true;
    }
    // Label sensitif tanpa tanda baca pun ("kunci abc...",
    // "password hunter2") membuat kata berikutnya rahasia.
    let label = lower_token.trim_end_matches([':', '=']);
    SENSITIVE_LABELS
        .iter()
        .any(|word| label == *word || label.ends_with(word))
}

fn sanitize_token(token: &str, lower: &str) -> String {
    // Pasangan label:nilai dengan label sensitif: nilai dibuang.
    if let Some((label, _value)) = token.split_once(':') {
        let label_lower = label.to_lowercase();
        if SENSITIVE_LABELS
            .iter()
            .any(|word| label_lower == *word || label_lower.ends_with(word))
        {
            return format!("{label}=[rahasia]");
        }
    }
    // Pasangan label=nilai dengan label sensitif: nilai dibuang,
    // labelnya dipertahankan supaya konteksnya jelas.
    if let Some((label, _value)) = token.split_once('=') {
        let label_lower = label.to_lowercase();
        if is_sensitive_label(&format!("{label_lower}=")) {
            return format!("{label}=[rahasia]");
        }
    }
    if lower.contains("://") || lower.starts_with("www.") {
        return "[tautan]".to_string();
    }
    if lower.contains('@') && lower.rsplit('@').next().is_some_and(|d| d.contains('.')) {
        return "[email]".to_string();
    }
    if looks_like_path(token, lower) {
        return "[path]".to_string();
    }
    if looks_like_token(token, lower) {
        return "[token]".to_string();
    }
    if token.chars().filter(|c| c.is_ascii_digit()).count() >= 12
        && token
            .chars()
            .all(|c| c.is_ascii_digit() || "-.".contains(c))
    {
        return "[angka]".to_string();
    }
    token.to_string()
}

fn looks_like_path(token: &str, lower: &str) -> bool {
    if token.starts_with('/')
        || token.starts_with("~/")
        || token.starts_with("./")
        || token.starts_with("../")
        || token.contains('\\')
    {
        return true;
    }
    // Path relatif seperti dokumen/catatan.txt; frasa biasa dengan
    // garis miring seperti "sebelum/sesudah" tidak ikut tersaring.
    if let Some((_, last)) = lower.rsplit_once('/') {
        return last.contains('.') && !last.starts_with('.');
    }
    false
}

fn looks_like_token(token: &str, lower: &str) -> bool {
    // Buang tanda baca pembungkus seperti (token) atau token,
    let core = token.trim_matches(|c: char| !c.is_ascii_alphanumeric());
    let core_lower = lower.trim_matches(|c: char| !c.is_ascii_alphanumeric());
    const PREFIXES: [&str; 6] = [
        "semar_mandor_",
        "sk-",
        "ghp_",
        "github_pat_",
        "xoxb-",
        "akia",
    ];
    if PREFIXES.iter().any(|prefix| core_lower.starts_with(prefix)) {
        return true;
    }
    // Rangkaian panjang tanpa spasi khas token/kunci/hash. Kata
    // biasa sepanjang ini hampir tidak pernah muncul di ringkasan
    // aksi, jadi yang sangat panjang digenerikkan apa pun isinya.
    let token_chars = core
        .chars()
        .all(|c| c.is_ascii_alphanumeric() || "_-+/".contains(c));
    token_chars
        && ((core.len() >= 24
            && core.chars().any(|c| c.is_ascii_digit())
            && core.chars().any(|c| c.is_ascii_alphabetic()))
            || core.len() >= 32)
}

/// Kutipan panjang (isi layar/berkas yang ditempel apa adanya)
/// digenerikkan; kutipan pendek seperti nama tombol dibiarkan.
fn generalize_long_quotes(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    let mut chars = text.chars().peekable();
    while let Some(c) = chars.next() {
        if c == '"' || c == '`' {
            let mut quoted = String::new();
            let mut closed = false;
            for inner in chars.by_ref() {
                if inner == c {
                    closed = true;
                    break;
                }
                quoted.push(inner);
            }
            if closed && quoted.chars().count() <= 40 {
                out.push(c);
                out.push_str(&quoted);
                out.push(c);
            } else {
                out.push_str("[kutipan]");
            }
        } else {
            out.push(c);
        }
    }
    out
}
