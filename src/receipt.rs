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
    /// Sebagian bisa dipulihkan; undo-nya langsung jalan tanpa izin.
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
            undo_hint: undo_hint.map(|hint| sanitize_undo_hint(&hint)),
        }
    }

    /// Undo otomatis hanya untuk aksi reversibel yang cara
    /// membatalkannya tercatat. Kelas lain (termasuk sebagian)
    /// langsung jalan, bukan lewat tumpukan ini.
    pub fn is_undoable(&self) -> bool {
        self.reversibility == Reversibility::Reversible && self.undo_hint.is_some()
    }

    fn is_expired(&self, now_ms: u64) -> bool {
        // Jam mundur (now sebelum aksi tercatat) berarti cap
        // waktu tidak lagi bisa membuktikan receipt masih segar:
        // perlakukan kedaluwarsa, jangan hidupkan undo lama
        // hanya karena jam sistem dimundurkan.
        now_ms < self.at_ms || now_ms - self.at_ms > RECEIPT_TTL_MS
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
        receipt.undo_hint = receipt.undo_hint.map(|hint| sanitize_undo_hint(&hint));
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
    /// menimpa keadaan yang lebih baru, dan itu langsung jalan tanpa izin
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
    sanitize_text_inner(text, false)
}

/// Saring petunjuk undo. Sama ketatnya soal rahasia dengan
/// [`sanitize_text`], tetapi path relatif di dalam sandbox
/// (mis. `sandbox/arsip/catatan.txt`) dipertahankan utuh:
/// petunjuk undo yang path-nya digenerikkan menjadi `[path]`
/// tidak bisa dijalankan. Path absolut, `..`, dan nilai
/// rahasia di dalam path tetap direduksi.
pub fn sanitize_undo_hint(text: &str) -> String {
    sanitize_text_inner(text, true)
}

fn sanitize_text_inner(text: &str, preserve_relative_paths: bool) -> String {
    // Penyaring routing yang lebih luas (label, bentuk token,
    // dan pola rahasia yang dikenal di jalur perintah) jalan di
    // atas teks ini, lalu penyaring receipt di atas hasilnya.
    // Nilai berkutip diredaksi receipt lebih dulu dan sekali
    // lagi sesudahnya: routing hanya meredaksi kata pertama di
    // dalam kutip lengkung/guillemet dan menelan kutip
    // pembukanya, sehingga kata berikutnya akan bocor bila
    // routing jalan sendirian lebih dulu.
    let pre = redact_sensitive_quoted_values(text);
    let routed = crate::routing::redact_sensitive(&pre);
    let redacted = redact_sensitive_quoted_values(&routed);
    let without_quotes = generalize_long_quotes(&redacted);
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
    // Kata pengantar sesudah label ("password saya X", "token
    // milik saya X", "sandi untuk wifi X") bukan nilainya:
    // lewati terbatas, nilai sebenarnya sesudahnya direduksi.
    let mut intro_skips = 0usize;
    // Sesudah label Authorization, kata skema (Basic/Bearer)
    // dipertahankan dan nilainya yang direduksi; nilai langsung
    // tanpa skema pun direduksi.
    let mut auth_scheme_next = false;
    for (index, token) in tokens.iter().enumerate() {
        let token = *token;
        if digit_group[index] {
            out.push("[angka]".to_string());
            redact_next = false;
            auth_scheme_next = false;
            continue;
        }
        if redact_next {
            let intro = token
                .to_lowercase()
                .trim_end_matches([':', '='])
                .to_string();
            if intro_skips < 4
                && matches!(
                    intro.as_str(),
                    "saya"
                        | "aku"
                        | "milik"
                        | "milikku"
                        | "punyaku"
                        | "adalah"
                        | "is"
                        | "itu"
                        | "ini"
                        | "untuk"
                        | "buat"
                        | "the"
                        | "my"
                        | "nya"
                        | "wifi"
                        | "manager"
                        | "akun"
                        | "email"
                        | "bank"
                        | "server"
                )
            {
                out.push(token.to_string());
                intro_skips += 1;
                continue;
            }
            out.push("[rahasia]".to_string());
            redact_next = false;
            intro_skips = 0;
            continue;
        }
        let lower = token.to_lowercase();
        if auth_scheme_next {
            auth_scheme_next = false;
            let scheme = lower.trim_end_matches([':', '=']);
            if scheme == "basic" || scheme == "bearer" {
                out.push(token.to_string());
                redact_next = true;
                continue;
            }
            out.push("[rahasia]".to_string());
            continue;
        }
        if lower.trim_end_matches([':', '=']) == "authorization" {
            out.push(token.to_string());
            auth_scheme_next = true;
            continue;
        }
        if is_sensitive_label(&lower) {
            out.push(token.to_string());
            redact_next = true;
            continue;
        }
        out.push(sanitize_token(token, &lower, preserve_relative_paths));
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
    "token",
    "password",
    "passwd",
    "pwd",
    "pass",
    "sandi",
    "kunci",
    "key",
    "secret",
    "rahasia",
    "bearer",
    "basic",
    "cookie",
    "otp",
    "pin",
    "api-key",
    "apikey",
    "api_key",
    "authorization",
    "passcode",
    "passphrase",
    "cvv",
    "cvc",
    "mnemonic",
    "seed",
    "ktp",
    "nik",
    "kredensial",
    "credential",
];

/// Label cocok persis, atau sebagai akhiran berpenanda
/// ("user_password", "set-cookie", "x-api-key"). Label panjang
/// boleh menempel langsung ("mypassword"); label pendek/umum
/// (pass/pwd/pin/key/otp/basic) tidak, supaya kata biasa seperti
/// "compass", "monkey", atau "basic" di tengah kalimat tidak
/// membuat kata sesudahnya ikut direduksi tanpa konteks label.
fn label_matches(label: &str, word: &str) -> bool {
    if label == word {
        return true;
    }
    if [
        "pass", "pwd", "pin", "key", "otp", "basic", "cvv", "cvc", "seed", "ktp", "nik",
    ]
    .contains(&word)
    {
        return label
            .strip_suffix(word)
            .is_some_and(|head| head.ends_with(['_', '-', '.']));
    }
    label.ends_with(word)
}

/// Lipat leetspeak label yang lazim (p4ssw0rd, s3cret, t0ken)
/// ke bentuk hurufnya supaya label menyamar tetap dikenali.
/// Hanya dipakai menilai label, tidak mengubah teks keluaran.
fn fold_leetspeak(lower: &str) -> String {
    lower
        .chars()
        .map(|c| match c {
            '4' | '@' => 'a',
            '3' => 'e',
            '1' | '!' => 'i',
            '0' => 'o',
            '5' | '$' => 's',
            '7' => 't',
            c => c,
        })
        .collect()
}

fn is_sensitive_label(lower_token: &str) -> bool {
    // "Bearer <token>" / "Basic <base64>" tidak memakai titik dua.
    if lower_token == "bearer" || lower_token == "basic" {
        return true;
    }
    // Label sensitif tanpa tanda baca pun ("kunci abc...",
    // "password hunter2", "pwd hunter2", "cookie abc...") membuat
    // kata berikutnya rahasia.
    let label = lower_token.trim_end_matches([':', '=']);
    if SENSITIVE_LABELS
        .iter()
        .any(|word| label_matches(label, word))
    {
        return true;
    }
    // Label leetspeak: p4ssw0rd / p4ssw0rd=... / s3cret ...
    let folded = fold_leetspeak(label);
    if folded != label
        && SENSITIVE_LABELS
            .iter()
            .any(|word| label_matches(&folded, word))
    {
        return true;
    }
    // Label posesif menempel: "tokenku", "passwordnya", "sandiku".
    for suffix in ["ku", "mu", "nya"] {
        if let Some(head) = label.strip_suffix(suffix) {
            if SENSITIVE_LABELS
                .iter()
                .any(|word| label_matches(head, word))
            {
                return true;
            }
        }
    }
    false
}

/// Pasangan kutip pembuka -> penutup yang dikenali untuk nilai
/// label sensitif: lurus, lengkung, dan guillemet.
fn quote_close(c: char) -> Option<char> {
    match c {
        '"' => Some('"'),
        '\'' => Some('\''),
        '`' => Some('`'),
        '\u{201c}' => Some('\u{201d}'),
        '\u{2018}' => Some('\u{2019}'),
        '«' => Some('»'),
        _ => None,
    }
}

/// Apakah token label (huruf kecil) adalah label sensitif,
/// termasuk bentuk posesif menempel dan label dua kata.
fn quoted_label_is_sensitive(label: &str) -> bool {
    if matches!(label, "api key" | "kata sandi" | "kata-sandi") {
        return true;
    }
    if SENSITIVE_LABELS
        .iter()
        .any(|word| label_matches(label, word))
    {
        return true;
    }
    for suffix in ["ku", "mu", "nya"] {
        if let Some(head) = label.strip_suffix(suffix) {
            if SENSITIVE_LABELS
                .iter()
                .any(|word| label_matches(head, word))
            {
                return true;
            }
        }
    }
    false
}

/// Redaksi nilai berkutip sesudah label sensitif sampai kutip
/// penutupnya, utuh termasuk spasi/tab/baris baru di dalamnya:
/// `password="my secret pass"` tidak boleh membocorkan kata
/// sesudah spasi pertama. Placeholder tetap `[rahasia]` tanpa
/// membocorkan panjang nilai. Kutip tak tertutup diredaksi
/// sampai akhir teks. Escape `\"`/`\'` tidak menutup nilai;
/// apostrof di tengah kata (`don't`) bukan penutup kutip tunggal.
fn redact_sensitive_quoted_values(text: &str) -> String {
    let chars: Vec<char> = text.chars().collect();
    let mut out = String::with_capacity(text.len());
    let mut i = 0usize;
    while i < chars.len() {
        // Label hanya mulai di batas kata (atau sesudah kutip
        // pembuka label gaya JSON: "password": "...").
        let boundary =
            i == 0 || !(chars[i - 1].is_alphanumeric() || matches!(chars[i - 1], '_' | '-' | '.'));
        let mut matched = false;
        if boundary {
            let mut j = i;
            // Kutip pembuka label opsional.
            let label_quote = quote_close(chars[j]).map(|close| (chars[j], close));
            if label_quote.is_some() {
                j += 1;
            }
            // Token label: alfanumerik + _-. (x-api-key, user_password).
            let label_start = j;
            while j < chars.len()
                && (chars[j].is_alphanumeric() || matches!(chars[j], '_' | '-' | '.'))
            {
                j += 1;
            }
            if j > label_start {
                let mut label: String = chars[label_start..j]
                    .iter()
                    .collect::<String>()
                    .to_lowercase();
                // Label dua kata: "api key", "kata sandi".
                if matches!(label.as_str(), "api" | "kata") {
                    let mut k = j;
                    while k < chars.len() && matches!(chars[k], ' ' | '\t') {
                        k += 1;
                    }
                    let second_start = k;
                    while k < chars.len() && chars[k].is_alphabetic() {
                        k += 1;
                    }
                    let second: String = chars[second_start..k]
                        .iter()
                        .collect::<String>()
                        .to_lowercase();
                    if (label == "api" && second == "key") || (label == "kata" && second == "sandi")
                    {
                        label = format!("{label} {second}");
                        j = k;
                    }
                }
                if quoted_label_is_sensitive(&label) {
                    let mut k = j;
                    // Kutip penutup label opsional.
                    if let Some((_, close)) = label_quote {
                        if chars.get(k) == Some(&close) {
                            k += 1;
                        }
                    }
                    // Separator = / : / := / => dan kata pengantar
                    // terbatas (saya/adalah/Bearer/...) boleh
                    // mendahului kutip nilai.
                    let mut intros = 0usize;
                    loop {
                        while k < chars.len() && chars[k].is_whitespace() {
                            k += 1;
                        }
                        if k < chars.len() && matches!(chars[k], '=' | ':') {
                            k += 1;
                            if chars.get(k) == Some(&'=') {
                                k += 1;
                            }
                            continue;
                        }
                        if chars.get(k) == Some(&'>') && intros == 0 {
                            k += 1;
                            continue;
                        }
                        // Kata pengantar hanya bila sesudahnya
                        // masih ada kutip nilai; cek tanpa makan.
                        let word_start = k;
                        while k < chars.len() && chars[k].is_alphabetic() {
                            k += 1;
                        }
                        if k > word_start && intros < 3 {
                            let word: String = chars[word_start..k]
                                .iter()
                                .collect::<String>()
                                .to_lowercase();
                            if matches!(
                                word.as_str(),
                                "saya"
                                    | "aku"
                                    | "adalah"
                                    | "is"
                                    | "milik"
                                    | "untuk"
                                    | "buat"
                                    | "the"
                                    | "my"
                                    | "bearer"
                                    | "basic"
                            ) {
                                intros += 1;
                                continue;
                            }
                        }
                        k = word_start;
                        break;
                    }
                    while k < chars.len() && chars[k].is_whitespace() {
                        k += 1;
                    }
                    if let Some(&open) = chars.get(k) {
                        if let Some(close) = quote_close(open) {
                            // Cari penutup: escape hanya untuk kutip
                            // lurus; apostrof tengah kata bukan penutup.
                            let mut end = None;
                            let mut m = k + 1;
                            while m < chars.len() {
                                if chars[m] == '\\'
                                    && matches!(open, '"' | '\'' | '`')
                                    && m + 1 < chars.len()
                                {
                                    m += 2;
                                    continue;
                                }
                                if chars[m] == close {
                                    let closes = open != '\''
                                        || chars
                                            .get(m + 1)
                                            .is_none_or(|next| !next.is_alphanumeric());
                                    if closes {
                                        end = Some(m);
                                        break;
                                    }
                                }
                                m += 1;
                            }
                            out.extend(&chars[i..=k]);
                            out.push_str("[rahasia]");
                            out.push(close);
                            i = match end {
                                Some(end) => end + 1,
                                None => chars.len(),
                            };
                            matched = true;
                        }
                    }
                }
            }
        }
        if !matched {
            out.push(chars[i]);
            i += 1;
        }
    }
    out
}

fn sanitize_token(token: &str, lower: &str, preserve_relative_paths: bool) -> String {
    // Nilai menempel label: "password_hunter2", "token-abc123",
    // "passwordhunter2". Sufiks nama label ("password_hash",
    // "token_value") dan kata biasa ("tokenisasi", "secretary",
    // "sandiwara") tetap terbaca.
    const LABEL_SUFFIXES: &[&str] = &[
        "hash", "manager", "less", "free", "based", "value", "field", "input", "policy", "reset",
        "id", "key", "name", "label", "type", "format", "wifi", "akun", "account",
    ];
    for word in [
        "password",
        "passwd",
        "passcode",
        "passphrase",
        "sandi",
        "token",
        "secret",
        "rahasia",
        "cookie",
        "apikey",
        "mnemonic",
        "credential",
        "kredensial",
    ] {
        if let Some(rest) = lower.strip_prefix(word) {
            if let Some(value) = rest.strip_prefix(['_', '-', '.']) {
                if !value.is_empty() && !LABEL_SUFFIXES.contains(&value) {
                    let head: String = token.chars().take(word.len() + 1).collect();
                    return format!("{head}[rahasia]");
                }
            } else if rest.chars().count() >= 3
                && !rest.starts_with(['=', ':'])
                && !LABEL_SUFFIXES.contains(&rest)
                && !matches!(
                    rest,
                    "isasi" | "ization" | "ary" | "wara" | "ku" | "mu" | "nya"
                )
            {
                let head: String = token.chars().take(word.len()).collect();
                return format!("{head}[rahasia]");
            }
        }
    }
    // Pasangan label:nilai dengan label sensitif: nilai dibuang.
    if let Some((label, _value)) = token.split_once(':') {
        let label_lower = label.to_lowercase();
        if SENSITIVE_LABELS
            .iter()
            .any(|word| label_matches(&label_lower, word))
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
    // Pasangan label:nilai leetspeak (p4ssw0rd:hunter2).
    if let Some((label, _value)) = token.split_once(':') {
        if is_sensitive_label(&label.to_lowercase()) {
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
        // Petunjuk undo: path relatif sandbox yang bersih
        // dipertahankan; rahasia di dalamnya sudah disaring
        // label/token di atas dan di bawah.
        if preserve_relative_paths
            && is_safe_relative_path(token)
            && !token
                .split(['/', '\\'])
                .any(|segment| looks_like_token(segment, &segment.to_lowercase()))
        {
            return token.to_string();
        }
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

/// Path relatif yang aman dipertahankan di petunjuk undo:
/// tanpa akar, tanpa `..`, tanpa skema/email, komponen biasa.
fn is_safe_relative_path(token: &str) -> bool {
    let core = token.trim_matches(|c: char| matches!(c, ',' | ';' | '(' | ')' | '"' | '\''));
    if core.is_empty()
        || core.starts_with(['/', '~', '.'])
        || core.contains("://")
        || core.contains('@')
        || core.contains('=')
        || core.contains(':')
    {
        return false;
    }
    // Huruf drive Windows (C:...) bukan relatif.
    let bytes = core.as_bytes();
    if bytes.len() >= 2 && bytes[0].is_ascii_alphabetic() && bytes[1] == b':' {
        return false;
    }
    core.split(['/', '\\']).all(|part| {
        !part.is_empty()
            && part != ".."
            && part != "."
            && part
                .chars()
                .all(|c| c.is_alphanumeric() || matches!(c, '.' | '_' | '-'))
    }) && core.contains(['/', '\\'])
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
    const PREFIXES: [&str; 12] = [
        "semar_bridge_",
        "semar_muse_",
        "semar_mandor_",
        "sk-",
        "sk_live_",
        "sk_test_",
        "rk_live_",
        "rk_test_",
        "ghp_",
        "github_pat_",
        "xoxb-",
        "akia",
    ];
    if PREFIXES.iter().any(|prefix| core_lower.starts_with(prefix)) {
        return true;
    }
    if looks_like_jwt(core) {
        return true;
    }
    // Rangkaian panjang tanpa spasi khas token/kunci/hash. Kata
    // biasa sepanjang ini hampir tidak pernah muncul di ringkasan
    // aksi, jadi yang sangat panjang digenerikkan apa pun isinya.
    // Titik hanya diizinkan pada bentuk dua titik (tiga segmen,
    // khas JWT/token bertitik) supaya nama berkas bertitik biasa
    // tidak ikut tersaring hanya karena panjang.
    let dots = core.chars().filter(|c| *c == '.').count();
    let token_chars = core
        .chars()
        .all(|c| c.is_ascii_alphanumeric() || "_-+/".contains(c) || (c == '.' && dots == 2));
    token_chars
        && ((core.len() >= 24
            && core.chars().any(|c| c.is_ascii_digit())
            && core.chars().any(|c| c.is_ascii_alphabetic()))
            || core.len() >= 32)
}

/// JWT: tepat tiga segmen base64url dipisah titik, tiap segmen
/// cukup panjang dan keseluruhan memuat digit/huruf besar khas
/// base64. Nama berkas ("file.v1.txt"), versi ("1.2.3"), dan IP
/// (empat segmen) bukan JWT dan tetap terbaca.
fn looks_like_jwt(core: &str) -> bool {
    let segments: Vec<&str> = core.split('.').collect();
    if segments.len() != 3 {
        return false;
    }
    segments.iter().all(|segment| {
        segment.len() >= 8
            && segment
                .trim_end_matches('=')
                .chars()
                .all(|c| c.is_ascii_alphanumeric() || c == '-' || c == '_')
    }) && core
        .chars()
        .any(|c| c.is_ascii_digit() || c.is_ascii_uppercase())
}

/// Kutipan panjang (isi layar/berkas yang ditempel apa adanya)
/// digenerikkan; kutipan pendek seperti nama tombol dibiarkan.
/// Kutip tunggal ditangani juga, tetapi apostrof di tengah kata
/// ("don't") bukan pembuka/penutup kutipan: pembuka hanya sesudah
/// spasi/tanda baca pembuka, penutup hanya sebelum spasi/tanda
/// baca penutup/akhir teks.
fn generalize_long_quotes(text: &str) -> String {
    let chars: Vec<char> = text.chars().collect();
    let mut out = String::with_capacity(text.len());
    let mut i = 0usize;
    while i < chars.len() {
        let c = chars[i];
        let opens = match c {
            '"' | '`' => true,
            '\'' => {
                let prev_ok = i == 0
                    || chars[i - 1].is_whitespace()
                    || matches!(chars[i - 1], '(' | '[' | '{' | ':' | '=' | '<');
                let next_ok = chars.get(i + 1).is_some_and(|next| !next.is_whitespace());
                prev_ok && next_ok
            }
            _ => false,
        };
        if !opens {
            out.push(c);
            i += 1;
            continue;
        }
        // Cari penutup yang sah untuk kutip ini.
        let mut close = None;
        let mut j = i + 1;
        while j < chars.len() {
            if chars[j] == c {
                let closes = c != '\''
                    || chars.get(j + 1).is_none_or(|next| {
                        next.is_whitespace()
                            || matches!(next, '.' | ',' | ':' | ';' | '!' | '?' | ')' | ']' | '}')
                    });
                if closes {
                    close = Some(j);
                    break;
                }
            }
            j += 1;
        }
        match close {
            Some(end) if end - i - 1 <= 40 => {
                out.extend(&chars[i..=end]);
                i = end + 1;
            }
            Some(end) => {
                out.push_str("[kutipan]");
                i = end + 1;
            }
            None => {
                // Tak tertutup: sisa panjang digenerikkan utuh,
                // sisa pendek dibiarkan apa adanya.
                if c != '\'' || chars.len() - i - 1 > 40 {
                    out.push_str("[kutipan]");
                } else {
                    out.extend(&chars[i..]);
                }
                break;
            }
        }
    }
    out
}
