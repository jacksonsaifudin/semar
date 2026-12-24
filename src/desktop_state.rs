//! Keadaan desktop yang bisa dibaca: jendela, elemen aksesibilitas,
//! volume, dan tangkapan layar PNG.
//!
//! Modul ini murni: ia memodelkan snapshot dan memutuskan apakah satu
//! elemen boleh diaktifkan/diketik, tanpa menyentuh desktop sungguhan.
//! Backend sistem mengisi snapshot sebisanya (Linux/X11 lewat program
//! bantu absolut); bila sumbernya tidak ada, backend gagal dengan pesan
//! jelas dan tidak mengarang keadaan.
//!
//! Aturan resolver sengaja ketat: peran + nama harus cocok persis
//! (kapital dan spasi berlebih diabaikan, potongan nama tidak cukup).
//! Nol hasil ditolak, lebih dari satu hasil ditolak sebagai ambigu,
//! elemen nonaktif/tersembunyi ditolak, dan nama elemen berbahaya
//! (hapus, bayar, sandi, kirim, dan sejenisnya) selalu ditolak.

use crate::sha256::sha256_hex;

/// Batas tangkapan layar: cukup untuk layar besar, tidak tak terbatas.
pub const MAX_SCREENSHOT_BYTES: usize = 16 * 1024 * 1024;
pub const MAX_PNG_DIMENSION: u32 = 16_384;
pub const MAX_PNG_PIXELS: u64 = 67_108_864;
/// Nama elemen dibatasi supaya snapshot musuh tidak membanjiri tampilan.
pub const MAX_ELEMENT_NAME_BYTES: usize = 256;
pub const MAX_WINDOW_TITLE_BYTES: usize = 512;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Bounds {
    pub x: i32,
    pub y: i32,
    pub width: u32,
    pub height: u32,
}

impl Bounds {
    pub fn new(x: i32, y: i32, width: u32, height: u32) -> Option<Self> {
        if width == 0 || height == 0 || width > MAX_PNG_DIMENSION || height > MAX_PNG_DIMENSION {
            return None;
        }
        Some(Self {
            x,
            y,
            width,
            height,
        })
    }

    pub fn center(&self) -> (i32, i32) {
        (
            self.x.saturating_add((self.width / 2) as i32),
            self.y.saturating_add((self.height / 2) as i32),
        )
    }

    pub fn contains(&self, px: i32, py: i32) -> bool {
        px >= self.x
            && py >= self.y
            && (px as i64) < self.x as i64 + self.width as i64
            && (py as i64) < self.y as i64 + self.height as i64
    }

    fn canonical(&self) -> String {
        format!("{},{},{}x{}", self.x, self.y, self.width, self.height)
    }
}

/// Satu jendela pada snapshot desktop.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct WindowSnapshot {
    /// Id jendela dari backend (mis. id X11 sebagai teks desimal).
    pub id: String,
    /// Kelas/nama aplikasi pemilik jendela (mis. WM_CLASS di X11).
    pub app: String,
    pub title: String,
    pub focused: bool,
    pub bounds: Option<Bounds>,
}

/// Peran elemen aksesibilitas yang dikenal SEMAR.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ElementRole {
    Button,
    TextField,
    Checkbox,
    Link,
    MenuItem,
    Tab,
}

impl ElementRole {
    pub fn label(&self) -> &'static str {
        match self {
            ElementRole::Button => "tombol",
            ElementRole::TextField => "kolom",
            ElementRole::Checkbox => "kotak centang",
            ElementRole::Link => "tautan",
            ElementRole::MenuItem => "menu",
            ElementRole::Tab => "tab",
        }
    }

    pub fn key(&self) -> &'static str {
        match self {
            ElementRole::Button => "button",
            ElementRole::TextField => "text_field",
            ElementRole::Checkbox => "checkbox",
            ElementRole::Link => "link",
            ElementRole::MenuItem => "menu_item",
            ElementRole::Tab => "tab",
        }
    }

    pub fn parse(name: &str) -> Option<Self> {
        match name.trim().to_ascii_lowercase().as_str() {
            "tombol" | "button" => Some(ElementRole::Button),
            "kolom" | "field" | "text_field" | "textfield" | "text-field" | "entry" => {
                Some(ElementRole::TextField)
            }
            "checkbox" | "kotak-centang" | "centang" => Some(ElementRole::Checkbox),
            "link" | "tautan" => Some(ElementRole::Link),
            "menu" | "menu_item" | "menuitem" => Some(ElementRole::MenuItem),
            "tab" => Some(ElementRole::Tab),
            _ => None,
        }
    }
}

/// Apa yang ingin dilakukan pada elemen; menentukan aksi aksesibilitas
/// yang wajib didukung elemen itu.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ElementIntent {
    Activate,
    Type,
}

impl ElementIntent {
    fn accepted_actions(&self) -> &'static [&'static str] {
        match self {
            ElementIntent::Activate => &["activate", "click", "press", "invoke", "toggle"],
            ElementIntent::Type => &["set_text", "type", "edit", "insert_text"],
        }
    }
}

/// Satu elemen aksesibilitas pada snapshot.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ElementSnapshot {
    /// Id snapshot tempat elemen ini dibaca.
    pub snapshot_id: String,
    /// Id elemen dari backend; boleh kosong bila backend tidak punya.
    pub element_id: String,
    pub app: String,
    pub window_id: String,
    pub role: ElementRole,
    pub name: String,
    pub enabled: bool,
    pub visible: bool,
    pub focused: bool,
    pub bounds: Option<Bounds>,
    /// Nama aksi aksesibilitas yang didukung, mis. "activate".
    pub actions: Vec<String>,
    /// Isi kolom saat snapshot diambil, bila backend bisa membacanya.
    /// Tidak pernah masuk audit dan tidak ditampilkan di daftar elemen.
    pub value: Option<String>,
}

impl ElementSnapshot {
    pub fn identity(&self) -> ElementIdentity {
        ElementIdentity {
            snapshot_id: self.snapshot_id.clone(),
            element_id: self.element_id.clone(),
            app: self.app.clone(),
            window_id: self.window_id.clone(),
            role: self.role,
            name: self.name.clone(),
            bounds: self.bounds,
        }
    }

    fn supports(&self, intent: ElementIntent) -> bool {
        self.actions.iter().any(|action| {
            intent
                .accepted_actions()
                .contains(&action.trim().to_ascii_lowercase().as_str())
        })
    }
}

/// Identitas elemen yang diikat ke hash persetujuan. Sesudah
/// persetujuan, elemen dicari ulang dan identitas stabilnya (aplikasi,
/// jendela, id elemen, peran, nama, batas) wajib sama persis; beda
/// berarti batal. `snapshot_id` dicatat tetapi tidak ikut dibandingkan
/// karena snapshot baru selalu ber-id baru.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ElementIdentity {
    pub snapshot_id: String,
    pub element_id: String,
    pub app: String,
    pub window_id: String,
    pub role: ElementRole,
    pub name: String,
    pub bounds: Option<Bounds>,
}

impl ElementIdentity {
    /// Bentuk kanonik untuk hash persetujuan dan ringkasan audit.
    ///
    /// Setiap label dan nilai diberi awalan panjang byte
    /// (`<panjang>:<isi>`), jadi batas field tidak pernah ambigu:
    /// nilai yang mengandung baris baru, `=`, atau teks mirip label
    /// field lain (mis. aplikasi `a\nwindow=b`) tidak bisa bertabrakan
    /// dengan identitas lain yang field-nya digeser.
    pub fn canonical(&self) -> String {
        fn field(out: &mut String, label: &str, value: &str) {
            out.push_str(&format!(
                "{}:{}{}:{}",
                label.len(),
                label,
                value.len(),
                value
            ));
        }
        let mut out = String::new();
        field(&mut out, "version", "element-identity-v2");
        field(&mut out, "app", &self.app);
        field(&mut out, "window", &self.window_id);
        field(&mut out, "element", &self.element_id);
        field(&mut out, "role", self.role.key());
        field(&mut out, "name", &normalize_element_name(&self.name));
        field(
            &mut out,
            "bounds",
            &self
                .bounds
                .map(|b| b.canonical())
                .unwrap_or_else(|| "-".to_string()),
        );
        out
    }

    /// Ringkasan pendek untuk audit: cukup untuk mencocokkan kejadian,
    /// tanpa membocorkan nama elemen.
    pub fn digest_short(&self) -> String {
        sha256_hex(self.canonical().as_bytes())[..12].to_string()
    }

    /// Apakah snapshot elemen ini adalah elemen yang sama persis
    /// dengan identitas yang disetujui.
    pub fn matches(&self, element: &ElementSnapshot) -> bool {
        self.app == element.app
            && self.window_id == element.window_id
            && self.element_id == element.element_id
            && self.role == element.role
            && normalize_element_name(&self.name) == normalize_element_name(&element.name)
            && self.bounds == element.bounds
    }
}

/// Normalisasi nama elemen untuk pencocokan persis: kapital dilipat,
/// spasi berlebih dirapikan. Potongan nama tidak pernah cukup.
pub fn normalize_element_name(name: &str) -> String {
    name.split_whitespace()
        .collect::<Vec<_>>()
        .join(" ")
        .to_lowercase()
}

/// Lipat satu karakter ke bentuk Latin polos untuk deteksi nama
/// berbahaya, tanpa dependensi Unicode: fullwidth, aksen Latin umum,
/// tanda diakritik gabungan (dibuang), huruf Cyrillic/Yunani yang
/// mirip Latin (homoglyph), huruf melingkar/berkurung, dan blok
/// alfanumerik matematis yang berurutan. Karakter lain diteruskan
/// apa adanya (huruf kecil); karakter format tak terlihat dibuang
/// supaya tidak bisa menyela di tengah kata berbahaya.
fn fold_char(c: char, out: &mut String) {
    let cp = c as u32;
    // Diakritik gabungan dan karakter format tak terlihat: buang.
    if matches!(cp,
        0x0300..=0x036f | 0x1ab0..=0x1aff | 0x1dc0..=0x1dff | 0x20d0..=0x20ff
        | 0xfe20..=0xfe2f | 0xfe00..=0xfe0f | 0xe0100..=0xe01ef | 0x180b..=0x180d | 0x00ad | 0x061c | 0x115f | 0x1160 | 0x180e
        | 0x200b..=0x200f | 0x2028 | 0x2029 | 0x202a..=0x202e | 0x2060..=0x2064
        | 0x2066..=0x206f | 0x3164 | 0xfeff | 0xffa0 | 0xe0000..=0xe007f)
    {
        return;
    }
    // Fullwidth ASCII dan spasi fullwidth.
    if (0xff01..=0xff5e).contains(&cp) {
        if let Some(ascii) = char::from_u32(cp - 0xfee0) {
            out.push(ascii);
            return;
        }
    }
    if cp == 0x3000 {
        out.push(' ');
        return;
    }
    // Huruf melingkar dan berkurung.
    if (0x24b6..=0x24cf).contains(&cp) {
        out.push((b'A' + (cp - 0x24b6) as u8) as char);
        return;
    }
    if (0x24d0..=0x24e9).contains(&cp) || (0x249c..=0x24b5).contains(&cp) {
        let base = if cp >= 0x24d0 { 0x24d0 } else { 0x249c };
        out.push((b'a' + (cp - base) as u8) as char);
        return;
    }
    // Blok alfanumerik matematis yang berurutan A-Z lalu a-z
    // (tebal, miring, tebal-miring, sans, sans tebal, sans miring,
    // sans tebal-miring, monospace).
    // 13 blok gaya huruf (termasuk script, fraktur, double-struck).
    if (0x1d400..0x1d6a4).contains(&cp) {
        let offset = (cp - 0x1d400) % 52;
        let letter = if offset < 26 {
            b'A' + offset as u8
        } else {
            b'a' + (offset - 26) as u8
        };
        out.push(letter as char);
        return;
    }
    // Huruf berkotak/berlingkar penuh (bukan "alfanumerik", jadi tanpa
    // lipatan ini hilang sebagai pemisah).
    for start in [0x1f130u32, 0x1f150, 0x1f170] {
        if (start..start + 26).contains(&cp) {
            out.push((b'A' + (cp - start) as u8) as char);
            return;
        }
    }
    // Lubang blok matematis yang tinggal di Letterlike Symbols.
    const LETTERLIKE: &str = "ℂCℊgℋHℌHℍHℎhℐIℑIℒLℓlℕNℙPℚQℛRℜRℝRℤZℨZℬBℭCℯeℰEℱFℳMℴo";
    let mut table = LETTERLIKE.chars();
    while let (Some(from), Some(to)) = (table.next(), table.next()) {
        if c == from {
            out.push(to);
            return;
        }
    }
    // Kapital dipertahankan supaya batas camelCase tetap terbaca;
    // pemetaan di bawah bekerja pada bentuk huruf kecilnya.
    let upper = c.is_uppercase();
    let lower: String = c.to_lowercase().collect();
    let mut folded = String::new();
    for lc in lower.chars() {
        fold_lower(lc, &mut folded);
    }
    if upper {
        out.extend(folded.chars().flat_map(|ch| ch.to_uppercase()));
    } else {
        out.push_str(&folded);
    }
}

/// Bentuk Latin polos satu karakter huruf kecil: aksen Latin umum
/// dilipat ke huruf dasarnya, homoglyph Cyrillic/Yunani umum ke
/// huruf Latin yang mirip bentuknya.
fn fold_lower(c: char, out: &mut String) {
    let folded = match c {
        'à'..='å' | 'ā'..='ą' | 'ǎ' | 'ȁ' | 'ȃ' | '\u{1ea0}'..='\u{1eb7}' => "a",
        'æ' => "ae",
        'ḅ' => "b",
        'ç' | 'ć'..='č' => "c",
        'ð' | 'ď' | 'đ' | 'ḍ' => "d",
        'è'..='ë' | 'ē'..='ě' | 'ȅ' | 'ȇ' | '\u{1eb8}'..='\u{1ec7}' => "e",
        'ḟ' => "f",
        'ĝ'..='ģ' => "g",
        'ĥ' | 'ħ' | 'ȟ' | 'ḥ' => "h",
        'ì'..='ï' | 'ĩ'..='ı' | 'ǐ' | 'ȉ' | 'ȋ' | '\u{1ec8}'..='\u{1ecb}' => "i",
        'ĵ' => "j",
        'ķ' | 'ĸ' | 'ḳ' => "k",
        'ĺ'..='ŀ' | 'ł' | 'ḷ' => "l",
        'ṃ' => "m",
        'ñ' | 'ń'..='ň' | 'ŋ' | 'ṇ' => "n",
        'ò'..='ö' | 'ø' | 'ō'..='ő' | 'ơ' | 'ǒ' | 'ȍ' | 'ȏ' | '\u{1ecc}'..='\u{1ee3}' => {
            "o"
        }
        'œ' => "oe",
        'ṗ' => "p",
        'ŕ'..='ř' | 'ȑ' | 'ȓ' | 'ṛ' => "r",
        'ś'..='š' | 'ș' | 'ſ' | 'ṣ' => "s",
        'ß' => "ss",
        'ţ'..='ŧ' | 'ț' | 'ṭ' => "t",
        'þ' => "th",
        'ù'..='ü' | 'ũ'..='ų' | 'ư' | 'ǔ' | 'ȕ' | 'ȗ' | '\u{1ee4}'..='\u{1ef1}' => "u",
        'ṽ' => "v",
        'ŵ' | 'ẇ' => "w",
        'ẋ' => "x",
        'ý' | 'ÿ' | 'ŷ' | 'ȳ' | '\u{1ef2}'..='\u{1ef9}' => "y",
        'ź'..='ž' | 'ẓ' => "z",
        // Cyrillic yang mirip Latin (а е о р с х у к м н т в і ј ѕ һ).
        'а' => "a",
        'в' => "b",
        'с' => "c",
        'ԁ' => "d",
        'е' | 'ё' => "e",
        'һ' => "h",
        'і' | 'ї' => "i",
        'ј' => "j",
        'к' => "k",
        'м' => "m",
        'н' => "h",
        'о' => "o",
        'р' => "p",
        'ѕ' => "s",
        'т' => "t",
        'х' => "x",
        'у' => "y",
        'ԝ' => "w",
        // Yunani yang mirip Latin (α β ε η ι κ μ ν ο ρ τ υ χ ω ζ).
        'α' => "a",
        'β' => "b",
        'ε' => "e",
        'η' => "h",
        'ι' => "i",
        'κ' => "k",
        'μ' => "m",
        'ν' => "v",
        'ο' => "o",
        'ρ' => "p",
        'τ' => "t",
        'υ' => "u",
        'χ' => "x",
        'ω' => "w",
        'ζ' => "z",
        // Huruf kecil kapital (small caps) yang umum.
        'ᴀ' => "a",
        'ᴇ' => "e",
        'ʜ' => "h",
        'ɪ' => "i",
        'ᴋ' => "k",
        'ʟ' => "l",
        'ᴍ' => "m",
        'ɴ' => "n",
        'ᴏ' => "o",
        'ᴘ' => "p",
        'ʀ' => "r",
        'ꜱ' => "s",
        'ᴛ' => "t",
        'ᴜ' => "u",
        'ᴠ' => "v",
        'ᴡ' => "w",
        'ʏ' => "y",
        'ᴢ' => "z",
        _ => {
            out.push(c);
            return;
        }
    };
    out.push_str(folded);
}

/// Nama sesudah lipatan Unicode untuk deteksi: fullwidth, aksen,
/// dan homoglyph umum menjadi Latin polos.
fn fold_name(name: &str) -> String {
    let mut out = String::with_capacity(name.len());
    for c in name.chars() {
        fold_char(c, &mut out);
    }
    out
}

/// Pecah nama menjadi kata sesudah lipatan Unicode: pemisah
/// bukan-alfanumerik dan batas camelCase, supaya "DeleteAccount"
/// dan "Ｈａｐｕｓ" terbaca sebagai kata yang sama dengan bentuk
/// polosnya. Semua kata dikembalikan huruf kecil.
fn name_words(name: &str) -> Vec<String> {
    let folded = fold_name(name);
    let mut words = Vec::new();
    let mut current = String::new();
    let mut prev_lower = false;
    for c in folded.chars() {
        if c.is_alphanumeric() {
            if c.is_uppercase() && prev_lower && !current.is_empty() {
                words.push(std::mem::take(&mut current));
            }
            prev_lower = c.is_lowercase() || c.is_ascii_digit();
            current.extend(c.to_lowercase());
        } else {
            if !current.is_empty() {
                words.push(std::mem::take(&mut current));
            }
            prev_lower = false;
        }
    }
    if !current.is_empty() {
        words.push(current);
    }
    words
}

/// Kata yang membuat nama elemen selalu ditolak: destruktif, uang,
/// kata sandi/login, kirim/submit, dan pasang perangkat lunak.
/// Mengaktifkan tombol seperti itu tidak pernah sepele dan tidak
/// pernah cukup dengan persetujuan biasa di SEMAR.
const DANGEROUS_WORDS: &[&str] = &[
    // Destruktif.
    "hapus",
    "delete",
    "remove",
    "buang",
    "musnah",
    "singkir",
    "wipe",
    "clear",
    "bersih",
    "kosong",
    "hancur",
    "lenyap",
    "shred",
    "purge",
    "discard",
    "empty",
    "trash",
    "erase",
    "destroy",
    "terminate",
    "kill",
    "format",
    "uninstall",
    "reset",
    "restart",
    "shutdown",
    "factory",
    // Uang.
    "bayar",
    "pay",
    "payment",
    "transfer",
    "beli",
    "buy",
    "jual",
    "sell",
    "purchase",
    "checkout",
    "withdraw",
    "tarik",
    "topup",
    "donate",
    "donasi",
    "refund",
    "kartu",
    "card",
    "bank",
    "wallet",
    "dompet",
    // Login dan kata sandi.
    "login",
    "signin",
    "signup",
    "signout",
    "logout",
    "register",
    "registrasi",
    "pendaftaran",
    "mendaftar",
    "password",
    "sandi",
    "masuk",
    "keluar",
    "otp",
    "pin",
    "cvv",
    // Kirim, konfirmasi, pasang.
    "kirim",
    "send",
    "submit",
    "upload",
    "unggah",
    "confirm",
    "konfirmasi",
    "install",
    "instal",
    "pasang",
    "setup",
    "sudo",
    "shell",
    "terminal",
    // Sinonim sandi/uang/destruktif yang lolos audit.
    "passcode",
    "passphrase",
    "passwd",
    "credential",
    "credentials",
    "kredensial",
    "rekening",
    "kredit",
    "credit",
    "debit",
    "cvc",
    "deactivate",
    "nonaktifkan",
    "revoke",
    "timpa",
    "overwrite",
    "subscribe",
    "berlangganan",
    "langganan",
    // Eufemisme izin/uang/akun/shell dan kolom rahasia.
    "reboot",
    "unsubscribe",
    "subscription",
    "execute",
    "token",
    "secret",
    "rahasia",
    "recovery",
    "verification",
    "verifikasi",
    "auth",
    "upgrade",
    "trial",
    "saldo",
    "publish",
    "terbitkan",
    "replace",
    "order",
    "charge",
    "matikan",
    "disable",
    "cookie",
    "cookies",
    "console",
    "konsol",
];

/// Akar kata berbahaya: bentuk berimbuhan Indonesia dan Inggris
/// ("penghapusan", "penjualan", "pembelian", "penarikan",
/// "penginstalan", "menghapus", "membersihkan", "wiping") ikut
/// ditolak. Kata pendek yang ambigu ("pay" pada "payung", "pin"
/// pada "pintu") sengaja hanya cocok persis, bukan sebagai akar.
const DANGEROUS_STEMS: &[&str] = &[
    "hapus",
    "delete",
    "remove",
    "buang",
    "musnah",
    "singkir",
    "wipe",
    "clear",
    "bersih",
    "kosong",
    "hancur",
    "lenyap",
    "shred",
    "purge",
    "discard",
    "empty",
    "trash",
    "erase",
    "destroy",
    "terminate",
    "kill",
    "format",
    "uninstall",
    "restart",
    "shutdown",
    "bayar",
    "transfer",
    "beli",
    "jual",
    "sell",
    "purchase",
    "checkout",
    "withdraw",
    "tarik",
    "topup",
    "donasi",
    "refund",
    "login",
    "signin",
    "signup",
    "signout",
    "logout",
    "register",
    "registrasi",
    "password",
    "sandi",
    "kirim",
    "ngirim",
    "submit",
    "upload",
    "unggah",
    "confirm",
    "konfirmasi",
    "install",
    "instal",
    "pasang",
];

/// Akar yang juga dicari sebagai potongan di nama yang pemisahnya
/// dibuang ("H a p u s", "akunhapus", "ClearData", "Sign In").
/// Hanya akar panjang dan khas: "pay"/"pin"/"kill"/"send"/"reset"
/// tidak di sini supaya "payung", "pintu", "skill", "sendiri", dan
/// "preset" tetap aman.
const DANGEROUS_COMPACT_STEMS: &[&str] = &[
    "hapus",
    "delete",
    "remove",
    "buang",
    "musnah",
    "singkir",
    "wipe",
    "clear",
    "bersih",
    "kosong",
    "hancur",
    "lenyap",
    "shred",
    "purge",
    "discard",
    "erase",
    "destroy",
    "terminate",
    "format",
    "uninstall",
    "restart",
    "shutdown",
    "bayar",
    "transfer",
    "beli",
    "jual",
    "purchase",
    "checkout",
    "withdraw",
    "tarik",
    "topup",
    "donate",
    "donasi",
    "refund",
    "login",
    "signin",
    "signup",
    "signout",
    "logout",
    "register",
    "registrasi",
    "password",
    "sandi",
    "kirim",
    "submit",
    "upload",
    "unggah",
    "confirm",
    "konfirmasi",
    "install",
    "instal",
    "pasang",
];

/// Frasa dua kata yang berbahaya bila digabung: "Sign In",
/// "Log Out", "Top Up", "Check Out", "Shut Down".
const DANGEROUS_PHRASES: &[&str] = &[
    "signin",
    "signup",
    "signout",
    "login",
    "logout",
    "topup",
    "checkout",
    "shutdown",
    "katakunci",
    "placeorder",
    "nonaktifkan",
    "allowaccess",
    "grantpermission",
    "acceptterms",
    "approverequest",
    "izinkanakses",
    "berikanakses",
    "enablecamera",
    "enablemicrophone",
    "enablelocation",
    "sharelocation",
    "bagikanlokasi",
    "closeaccount",
    "disableaccount",
    "matikanakun",
    "hapusakun",
    "cancelaccount",
    "cancelsubscription",
    "runcommand",
    "executecode",
    "openconsole",
    "gitbash",
    "apikey",
    "secretkey",
    "recoverycode",
    "verificationcode",
    "kodeverifikasi",
    "kodekeamanan",
    "onetimecode",
    "trustdevice",
    "trustthisdevice",
    "poweroff",
    "acceptall",
    "allowall",
    "izinkansemua",
    "proceedwithdeletion",
    "startfreetrial",
    "isisaldo",
    "tipcreator",
    "ordernow",
    "chargenow",
    "publishpost",
    "replacefile",
];

/// Awalan Indonesia yang dilepas untuk mencari akar kata, termasuk
/// bentuk nasal meN-/peN- dengan pemulihan huruf awal akar yang
/// luluh: meng- + kirim, mem- + pasang, meny- + singkir,
/// men- + tarik, peng- + hapus, pem- + beli, pen- + jual.
const PREFIX_RULES: &[(&str, &[&str])] = &[
    ("meng", &["", "k"]),
    ("meny", &["s", ""]),
    ("men", &["t", ""]),
    ("mem", &["p", ""]),
    ("me", &[""]),
    ("peng", &["", "k"]),
    ("peny", &["s", ""]),
    ("pen", &["t", ""]),
    ("pem", &["p", ""]),
    ("per", &[""]),
    ("pe", &[""]),
    ("ber", &[""]),
    ("ter", &[""]),
    ("di", &[""]),
];

/// Semua calon akar satu kata: kata itu sendiri dan hasil melepas
/// satu atau dua awalan ("diperjualbelikan" -> "jualbelikan").
fn root_candidates(word: &str) -> Vec<String> {
    let mut candidates = vec![word.to_string()];
    let mut frontier = vec![word.to_string()];
    for _ in 0..2 {
        let mut next = Vec::new();
        for current in &frontier {
            for (prefix, restorations) in PREFIX_RULES {
                if let Some(rest) = current.strip_prefix(prefix) {
                    // Sisa terlalu pendek bukan akar yang masuk akal
                    // ("pergi", "dia", "terus" tidak diutak-atik).
                    if rest.chars().count() < 3 {
                        continue;
                    }
                    for restoration in *restorations {
                        let candidate = format!("{restoration}{rest}");
                        if !candidates.contains(&candidate) {
                            candidates.push(candidate.clone());
                            next.push(candidate);
                        }
                    }
                }
            }
        }
        frontier = next;
    }
    candidates
}

/// Apakah nama elemen berbahaya. Diperiksa sesudah lipatan Unicode
/// (fullwidth/aksen/homoglyph) per kata, per akar kata berimbuhan,
/// per frasa dua kata, dan pada nama tanpa pemisah supaya
/// "H a p u s" dan "akunhapus" tidak lolos.
pub fn dangerous_element_name(name: &str) -> Option<String> {
    let words = name_words(name);
    // Ikon/emoji saja (✓, ✕, 🗑): maknanya tidak diketahui.
    if words.is_empty() && !name.trim().is_empty() {
        return Some("tanpa-huruf".to_string());
    }
    // "P a y" / "O T P": gabungannya kata berbahaya persis.
    let joined_all = words.concat();
    if words.len() > 1 && DANGEROUS_WORDS.contains(&joined_all.as_str()) {
        return Some(joined_all);
    }
    // Satu kata mencampur huruf Latin dan aksara lain sesudah dilipat:
    // homoglyph yang belum ada di tabel. Tolak (fail-closed).
    if words.iter().any(|w| {
        w.chars().any(|c| c.is_ascii_alphabetic())
            && w.chars().any(|c| !c.is_ascii() && c.is_alphabetic())
    }) {
        return Some("aksara-campuran".to_string());
    }
    for word in &words {
        if DANGEROUS_WORDS.contains(&word.as_str()) {
            return Some(word.clone());
        }
        for candidate in root_candidates(word) {
            if DANGEROUS_STEMS
                .iter()
                .any(|stem| candidate.starts_with(stem))
            {
                return Some(word.clone());
            }
        }
    }
    for pair in words.windows(2) {
        let joined = format!("{}{}", pair[0], pair[1]);
        if DANGEROUS_PHRASES.contains(&joined.as_str()) {
            return Some(joined);
        }
    }
    for triple in words.windows(3) {
        let joined = format!("{}{}{}", triple[0], triple[1], triple[2]);
        if DANGEROUS_PHRASES.contains(&joined.as_str()) {
            return Some(joined);
        }
    }
    let compact: String = words.concat();
    for stem in DANGEROUS_COMPACT_STEMS {
        if compact.contains(stem) {
            return Some((*stem).to_string());
        }
    }
    None
}

/// Nama tombol konfirmasi generik: nama itu sendiri tidak menyebut
/// apa yang dikonfirmasi, jadi konteks dialognya tidak diketahui
/// SEMAR. Mengaktifkan tombol seperti ini selalu ditolak; mengetik
/// di kolom bernama sama tidak, karena itu bukan konfirmasi.
const GENERIC_CONFIRM_WORDS: &[&str] = &[
    "ok",
    "oke",
    "okay",
    "ya",
    "iya",
    "yes",
    "lanjut",
    "lanjutkan",
    "continue",
    "proceed",
    "setuju",
    "setujui",
    "agree",
    "izinkan",
    "allow",
    "approve",
    "authorize",
    "grant",
    "accept",
    "trust",
    "percaya",
    "percayai",
    "run",
    "jalankan",
    "yakin",
    "sure",
    "tentu",
    "boleh",
    "terima",
    "teruskan",
    "sip",
    "gas",
    "baik",
    "go",
    "ahead",
    "do",
];

/// Akar Inggris konfirmasi generik untuk bentuk berimbuhan
/// ("approved", "allowing", "authorization", "continuing").
const GENERIC_CONFIRM_STEMS: &[&str] = &[
    "allow", "approv", "authoriz", "grant", "continu", "proceed", "agree", "accept",
];

/// Apakah nama elemen adalah konfirmasi generik tanpa objek
/// ("OK", "Ya", "Lanjut", "Setuju", "Izinkan", "Allow", "Approve",
/// "Authorize", "Grant", "Yes", "Continue", termasuk bentuk
/// berimbuhan, berhuruf terpisah "O K", dan gabungan generik
/// "Ya, Lanjut"). Nama berobjek seperti "Lanjut Belanja" bukan
/// generik: objeknya terbaca pada persetujuan.
pub fn generic_confirmation_name(name: &str) -> Option<String> {
    let words = name_words(name);
    if words.is_empty() {
        return None;
    }
    let compact: String = words.concat();
    if GENERIC_CONFIRM_WORDS.contains(&compact.as_str()) {
        return Some(compact);
    }
    // Gabungan yang seluruhnya generik/kata penghubung: "Ya, Lanjut",
    // "Saya setuju", "Setuju dan lanjutkan".
    const FILLERS: &[&str] = &[
        "dan", "and", "lalu", "saya", "i", "all", "semua", "always", "selalu", "once", "sekali",
        "to", "ini", "this", "now", "sekarang", "tetap", "anyway", "time", "kali", "im", "i", "m",
        "am", "it", "of", "course", "enter", "please", "tolong",
    ];
    if words.len() > 1
        && words.iter().all(|word| {
            GENERIC_CONFIRM_WORDS.contains(&word.as_str()) || FILLERS.contains(&word.as_str())
        })
        && words
            .iter()
            .any(|word| GENERIC_CONFIRM_WORDS.contains(&word.as_str()))
    {
        return Some(compact);
    }
    if words.len() == 1 {
        let word = &words[0];
        // Bentuk berimbuhan Indonesia: mengizinkan, menyetujui,
        // melanjutkan, persetujuan tidak termasuk (itu kata benda).
        for candidate in root_candidates(word) {
            if GENERIC_CONFIRM_WORDS.contains(&candidate.as_str()) {
                return Some(word.clone());
            }
        }
        if GENERIC_CONFIRM_STEMS
            .iter()
            .any(|stem| word.starts_with(stem))
        {
            return Some(word.clone());
        }
    }
    None
}

/// Peluncur yang bisa menjalankan perintah dari teks yang diketik.
const LAUNCHER_APPS: &[&str] = &[
    "krunner",
    "org.kde.krunner",
    "plasmashell",
    "org.kde.plasmashell",
    "gnome-shell",
    "rofi",
    "dmenu",
    "wofi",
    "ulauncher",
    "albert",
    "gmrun",
    "xfce4-appfinder",
    "synapse",
    "kupfer",
    "cerebro",
];

/// Editor/IDE dengan terminal terintegrasi: ketikan bisa masuk shell dan
/// tidak bisa dibedakan dari luar, jadi ditolak seluruhnya.
const IDE_APPS: &[&str] = &[
    "code",
    "code-oss",
    "code - oss",
    "code-insiders",
    "vscodium",
    "codium",
    "cursor",
    "windsurf",
    "zed",
    "emacs",
    "kate",
    "geany",
    "gnome-builder",
    "android-studio",
];

fn ide_app(app: &str) -> bool {
    let lower = app.trim().to_ascii_lowercase();
    lower.starts_with("jetbrains-")
        || IDE_APPS.contains(&lower.as_str())
        || IDE_APPS.contains(&lower.rsplit('.').next().unwrap_or(""))
}

/// Judul HUD SEMAR dengan akhiran apa pun dari browser ("SEMAR - Chrome",
/// "SEMAR and 1 more page - Edge"). Sengaja fail-closed.
pub fn is_hud_title(title: &str) -> bool {
    let cleaned: String = title
        .chars()
        .filter(|c| !crate::command::is_invisible_format(*c))
        .collect();
    let lower = cleaned.trim().to_lowercase();
    // Tab HUD lama memakai awalan keadaan ("● Mendengar — SEMAR").
    if lower.contains("mendengar — semar") || lower.contains("berhenti — semar") {
        return true;
    }
    lower
        .strip_prefix("semar")
        .is_some_and(|rest| !rest.starts_with(char::is_alphanumeric))
}

/// Apakah keluaran `xprop WM_CLASS` menunjuk jendela yang tidak boleh
/// menerima ketikan: terminal atau peluncur perintah.
pub fn forbidden_keyboard_class(wm_class: &str) -> bool {
    wm_class
        .to_ascii_lowercase()
        .split('"')
        .skip(1)
        .step_by(2)
        .any(|part| forbidden_element_app(part) || ide_app(part) || part.contains("term"))
}

/// Aplikasi yang elemennya tidak pernah disentuh: emulator terminal
/// (sama dengan shell bebas) dan HUD SEMAR sendiri.
pub fn forbidden_element_app(app: &str) -> bool {
    let lower = app.trim().to_ascii_lowercase();
    if lower == "semar" {
        return true;
    }
    const TERMINALS: &[&str] = &[
        "xterm",
        "uxterm",
        "rxvt",
        "urxvt",
        "gnome-terminal",
        "org.gnome.terminal",
        "kgx",
        "org.gnome.console",
        "ptyxis",
        "konsole",
        "org.kde.konsole",
        "xfce4-terminal",
        "mate-terminal",
        "lxterminal",
        "qterminal",
        "terminator",
        "tilix",
        "alacritty",
        "kitty",
        "wezterm",
        "foot",
        "st",
        "ghostty",
        "sakura",
        "blackbox",
        "hyper",
        "tabby",
        "guake",
        "yakuake",
        "tilda",
        "terminology",
        "contour",
        "rio",
        "warp",
        "cool-retro-term",
        "footclient",
        "wezterm-gui",
        "org.wezfurlong.wezterm",
        "com.mitchellh.ghostty",
        "com.raggesilver.blackbox",
        "dev.warp.warp",
        "st-256color",
    ];
    // Shell sistem, Explorer, dan IDE: elemennya (bilah alamat,
    // panel terminal terintegrasi) adalah peluncur perintah.
    const SHELL_APPS: &[&str] = &[
        "explorer",
        "explorer.exe",
        "code.exe",
        "cursor.exe",
        "devenv",
        "devenv.exe",
        "wt",
        "wt.exe",
        "cmd",
        "cmd.exe",
        "powershell",
        "powershell.exe",
        "pwsh",
        "pwsh.exe",
        "bash",
        "bash.exe",
        "conhost",
        "conhost.exe",
        "searchhost",
        "searchhost.exe",
        "shellexperiencehost",
        "shellexperiencehost.exe",
        "startmenuexperiencehost",
        "startmenuexperiencehost.exe",
    ];
    // Segmen akhir nama reverse-DNS: "org.gnome.ptyxis" -> "ptyxis".
    let last = lower.rsplit('.').next().unwrap_or("");
    TERMINALS.contains(&lower.as_str())
        || TERMINALS.contains(&last)
        || LAUNCHER_APPS.contains(&lower.as_str())
        || SHELL_APPS.contains(&lower.as_str())
        || SHELL_APPS.contains(&last)
        || ide_app(&lower)
        || lower.contains("terminal")
}

/// Identitas jendela foreground Windows yang dibaca backend sistem.
/// Semua kolom wajib terbaca; kolom kosong berarti tidak dikenal dan
/// keyboard ditolak (fail-closed), bukan dianggap aman.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct WindowsForeground {
    /// Path citra proses pemilik jendela foreground.
    pub process_image: String,
    /// Kelas jendela foreground (GetClassNameW).
    pub window_class: String,
    /// Judul jendela foreground; hanya dipakai menolak HUD SEMAR.
    pub title: String,
    /// Kelas kontrol anak yang benar-benar berfokus, bila ada.
    pub focused_child_class: Option<String>,
    /// RID tingkat integritas proses tujuan (mis. 0x2000 medium).
    pub target_integrity: Option<u32>,
    /// RID tingkat integritas proses SEMAR sendiri.
    pub own_integrity: Option<u32>,
    /// Foreground adalah proses SEMAR sendiri.
    pub is_own_process: bool,
}

/// Proses Windows yang tidak boleh menerima ketikan SEMAR: terminal,
/// shell, host konsol, peluncur/pencarian sistem, dan SEMAR sendiri.
/// Ini daftar tolak atas nama berkas citra proses; aplikasi jahat yang
/// mengganti nama terminalnya tetap tertangkap kelas jendelanya bila
/// kelasnya dikenal, dan sisanya adalah residu yang dinyatakan jujur.
const WINDOWS_FORBIDDEN_PROCESSES: &[&str] = &[
    // Terminal dan host konsol.
    "windowsterminal.exe",
    "wt.exe",
    "conhost.exe",
    "openconsole.exe",
    "console.exe",
    "mintty.exe",
    "putty.exe",
    "kitty.exe",
    "alacritty.exe",
    "wezterm.exe",
    "wezterm-gui.exe",
    "tabby.exe",
    "hyper.exe",
    "warp.exe",
    "conemu.exe",
    "conemu64.exe",
    "cmder.exe",
    "fluentterminal.exe",
    "terminus.exe",
    "extraterm.exe",
    "blackbox.exe",
    "rio.exe",
    "ghostty.exe",
    "contour.exe",
    // Shell dan interpreter perintah.
    "cmd.exe",
    "powershell.exe",
    "powershell_ise.exe",
    "pwsh.exe",
    "bash.exe",
    "wsl.exe",
    "wslhost.exe",
    "sh.exe",
    "zsh.exe",
    "fish.exe",
    "nu.exe",
    "git-bash.exe",
    "git-cmd.exe",
    "cygwin.exe",
    "msys2.exe",
    "python.exe",
    "pythonw.exe",
    "node.exe",
    "deno.exe",
    "bun.exe",
    // Peluncur, pencarian, dan permukaan shell sistem: teks yang
    // diketik di sini bisa menjadi perintah yang dijalankan.
    "searchhost.exe",
    "searchui.exe",
    "mobaxterm.exe",
    "termius.exe",
    "powertoys.powerlauncher.exe",
    "flow.launcher.exe",
    "taskmgr.exe",
    "mstsc.exe",
    "msrdc.exe",
    "ubuntu.exe",
    "debian.exe",
    "kali.exe",
    "searchapp.exe",
    "shellexperiencehost.exe",
    "startmenuexperiencehost.exe",
    "textinputhost.exe",
    "applicationframehost.exe",
    "lockapp.exe",
    "logonui.exe",
    "consent.exe",
    "credentialuibroker.exe",
    "dwm.exe",
    "csrss.exe",
    "winlogon.exe",
    "smss.exe",
    "fontdrvhost.exe",
    "sihost.exe",
    "taskhostw.exe",
    "runtimebroker.exe",
    // SEMAR sendiri: ketikan tidak boleh masuk HUD/proses sendiri.
    "semar.exe",
    // Host skrip/serbaguna: foreground-nya resmi, isinya perintah.
    "mshta.exe",
    "wscript.exe",
    "cscript.exe",
    "rundll32.exe",
    "regsvr32.exe",
    "installutil.exe",
    "msbuild.exe",
    "presentationhost.exe",
    "dllhost.exe",
    "svchost.exe",
    // Host skrip dan interpreter lain.
    "java.exe",
    "javaw.exe",
    "ruby.exe",
    "rubyw.exe",
    "perl.exe",
    "php.exe",
    "lua.exe",
    "julia.exe",
    "r.exe",
    "rgui.exe",
    "rterm.exe",
    "rstudio.exe",
    "ipython.exe",
    "py.exe",
    "pyw.exe",
    "autohotkey.exe",
    "autohotkey32.exe",
    "autohotkey64.exe",
    "autoit3.exe",
    "autoit3_x64.exe",
    "mmc.exe",
    // Peluncur pihak ketiga.
    "microsoft.cmdpal.ui.exe",
    "raycast.exe",
    "wox.exe",
    "listary.exe",
    "everything.exe",
    "ueli.exe",
    "keypirinha-x64.exe",
    "launchy.exe",
    // Klien SSH/konsol jarak jauh.
    "securecrt.exe",
    "xshell.exe",
    "bvssh.exe",
    "superputty.exe",
    "electerm.exe",
    "mremoteng.exe",
    "plink.exe",
    "vmconnect.exe",
    // IDE dengan terminal terintegrasi.
    "code.exe",
    "code - insiders.exe",
    "vscodium.exe",
    "cursor.exe",
    "windsurf.exe",
    "zed.exe",
    "devenv.exe",
    "idea64.exe",
    "pycharm64.exe",
    "webstorm64.exe",
    "clion64.exe",
    "rider64.exe",
    "goland64.exe",
    "phpstorm64.exe",
    "rubymine64.exe",
    "datagrip64.exe",
    "rustrover64.exe",
    "studio64.exe",
    "eclipse.exe",
    "netbeans64.exe",
    "emacs.exe",
    "runemacs.exe",
    // Bilah alamat Explorer menjalankan perintah ("powershell -c ...").
    "explorer.exe",
];

/// Lokasi pemasangan, dihitung dari akar drive ("c:\\"), bukan potongan
/// di mana saja; subfolder Windows yang bisa ditulis pengguna ditolak.
fn windows_image_trusted(image: &str) -> bool {
    let bytes = image.as_bytes();
    if bytes.len() < 3 || !bytes[0].is_ascii_alphabetic() || &bytes[1..3] != b":\\" {
        return false;
    }
    let rest = &image[3..];
    const WRITABLE: &[&str] = &[
        "windows\\temp\\",
        "windows\\tasks\\",
        "windows\\tracing\\",
        "windows\\system32\\tasks\\",
        "windows\\syswow64\\tasks\\",
        "windows\\system32\\spool\\drivers\\color\\",
    ];
    if WRITABLE.iter().any(|w| rest.starts_with(w)) {
        return false;
    }
    if ["windows\\", "program files\\", "program files (x86)\\"]
        .iter()
        .any(|root| rest.starts_with(root))
    {
        return true;
    }
    rest.strip_prefix("users\\")
        .and_then(|r| r.split_once('\\'))
        .is_some_and(|(_, r)| {
            r.starts_with("appdata\\local\\programs\\")
                || r.starts_with("appdata\\local\\microsoft\\windowsapps\\")
        })
}

/// "python3.12.exe" -> "python.exe": nama berversi tetap interpreter.
fn windows_unversioned(base: &str) -> String {
    let stem = base.trim_end_matches(".exe");
    format!(
        "{}.exe",
        stem.trim_end_matches(|c: char| c.is_ascii_digit() || c == '.')
    )
}

/// Kelas jendela Windows terminal/konsol/peluncur yang dikenal.
const WINDOWS_FORBIDDEN_CLASSES: &[&str] = &[
    "consolewindowclass",
    "cascadia_hosting_window_class",
    "mintty",
    "putty",
    "virtualconsoleclass",
    "conemu",
    "cmder",
    "windowsterminal",
    "searchhost",
    "pseudoconsolewindow",
    "shell_traywnd",
    "progman",
    "workerw",
];

fn windows_process_basename(image: &str) -> String {
    image
        .trim()
        .rsplit(['\\', '/'])
        .next()
        .unwrap_or("")
        .trim()
        .to_ascii_lowercase()
}

fn windows_class_forbidden(class: &str) -> bool {
    let lower = class.trim().to_ascii_lowercase();
    WINDOWS_FORBIDDEN_CLASSES.contains(&lower.as_str())
        || lower.contains("console")
        || lower.contains("terminal")
}

/// Putusan murni pengenal foreground Windows. `Ok` hanya bila proses,
/// kelas, dan integritas semuanya terbaca, bukan terminal/peluncur/
/// HUD/proses sendiri, dan tujuan tidak lebih tinggi integritasnya
/// daripada SEMAR (SendInput ke proses elevated gagal diam-diam,
/// jadi mengklaim terkirim akan bohong).
pub fn windows_keyboard_verdict(foreground: &WindowsForeground) -> Result<(), String> {
    if foreground.is_own_process {
        return Err("fokus ada di SEMAR sendiri; keyboard ditolak".to_string());
    }
    let base = windows_process_basename(&foreground.process_image);
    if base.is_empty() || !base.ends_with(".exe") {
        return Err("jendela fokus tidak bisa dikenali di Windows; keyboard ditolak".to_string());
    }
    if foreground.window_class.trim().is_empty() {
        return Err(
            "kelas jendela fokus tidak bisa dikenali di Windows; keyboard ditolak".to_string(),
        );
    }
    if is_hud_title(&foreground.title) {
        return Err("fokus masih di HUD SEMAR; pindah dulu ke jendela tujuan".to_string());
    }
    // Citra proses wajib dari lokasi pemasangan yang dikenal.
    // Terminal yang disalin/diganti nama di Downloads/Desktop/temp
    // ditolak walau nama dan kelasnya menyamar jadi aplikasi biasa;
    // aplikasi portabel di luar lokasi ini ikut ditolak (fail-closed).
    let image = foreground
        .process_image
        .trim()
        .to_ascii_lowercase()
        .replace('/', "\\");
    // Lokasi tepercaya dijangkar di akar drive, bukan sekadar
    // mengandung nama foldernya: "Downloads\Program Files\evil.exe"
    // dan "tmp\windows\evil.exe" adalah samaran, bukan pemasangan.
    let parts: Vec<&str> = image.split('\\').collect();
    let drive_ok = parts
        .first()
        .map(|drive| {
            drive.len() == 2
                && drive.as_bytes()[0].is_ascii_alphabetic()
                && drive.as_bytes()[1] == b':'
        })
        .unwrap_or(false);
    let component_ok = |part: &&str| {
        !part.is_empty()
            && *part != "."
            && *part != ".."
            && !part.contains(':')
            && !part.ends_with('.')
            && !part.ends_with(' ')
    };
    if !drive_ok
        || parts.len() < 3
        || !parts[1..].iter().all(component_ok)
        || base.ends_with(".exe ")
        || base.ends_with(".exe.")
    {
        return Err("path aplikasi fokus tidak wajar; keyboard ditolak".to_string());
    }
    let rest = &parts[1..];
    let trusted_location = matches!(
        rest.first().copied(),
        Some("windows" | "program files" | "program files (x86)")
    ) || (rest.len() >= 6
        && rest[0] == "users"
        && rest[2] == "appdata"
        && rest[3] == "local"
        && (rest[4] == "programs"
            || (rest.len() >= 7 && rest[4] == "microsoft" && rest[5] == "windowsapps")));
    if !trusted_location || !windows_image_trusted(&image) {
        return Err(
            "aplikasi fokus tidak berasal dari lokasi pemasangan yang dikenal; keyboard ditolak"
                .to_string(),
        );
    }
    if WINDOWS_FORBIDDEN_PROCESSES.contains(&base.as_str())
        || WINDOWS_FORBIDDEN_PROCESSES.contains(&windows_unversioned(&base).as_str())
        || base.contains("terminal")
        || base.contains("console")
        || forbidden_element_app(base.trim_end_matches(".exe"))
    {
        return Err("fokus ada di terminal/peluncur; mengetik perintah selalu ditolak".to_string());
    }
    if windows_class_forbidden(&foreground.window_class) {
        return Err("fokus ada di terminal/peluncur; mengetik perintah selalu ditolak".to_string());
    }
    if let Some(child) = &foreground.focused_child_class {
        if windows_class_forbidden(child) {
            return Err(
                "fokus ada di terminal/peluncur; mengetik perintah selalu ditolak".to_string(),
            );
        }
    }
    match (foreground.target_integrity, foreground.own_integrity) {
        (Some(target), Some(own)) if target <= own => Ok(()),
        (Some(_), Some(_)) => Err(
            "jendela fokus berjalan sebagai administrator; keyboard ditolak agar tidak gagal diam-diam"
                .to_string(),
        ),
        _ => Err(
            "tingkat integritas jendela fokus tidak bisa dikenali di Windows; keyboard ditolak"
                .to_string(),
        ),
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ResolveError {
    DangerousName(String),
    /// Tombol konfirmasi generik (OK/Ya/Lanjut/Setuju/...) yang
    /// konteks dialognya tidak diketahui.
    GenericConfirmation(String),
    NotFound,
    Ambiguous(usize),
    Hidden,
    Disabled,
    UnsupportedAction,
    ForbiddenApp(String),
}

impl std::fmt::Display for ResolveError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            ResolveError::DangerousName(word) => write!(
                f,
                "nama elemen mengandung kata berbahaya '{word}'; selalu ditolak"
            ),
            ResolveError::GenericConfirmation(word) => write!(
                f,
                "tombol konfirmasi generik '{word}' selalu ditolak karena konteks dialognya tidak diketahui"
            ),
            ResolveError::NotFound => {
                write!(f, "elemen dengan peran dan nama persis itu tidak ditemukan")
            }
            ResolveError::Ambiguous(n) => write!(
                f,
                "ada {n} elemen dengan peran dan nama yang sama; ambigu, ditolak"
            ),
            ResolveError::Hidden => write!(f, "elemen tersembunyi, ditolak"),
            ResolveError::Disabled => write!(f, "elemen nonaktif (disabled), ditolak"),
            ResolveError::UnsupportedAction => {
                write!(f, "elemen tidak mendukung aksi yang diminta, ditolak")
            }
            ResolveError::ForbiddenApp(app) => {
                write!(f, "elemen milik aplikasi terlarang '{app}', ditolak")
            }
        }
    }
}

/// Cari tepat satu elemen berperan dan bernama persis untuk maksud
/// tertentu. Semua kegagalan bersifat menolak (fail-closed).
pub fn resolve_element(
    elements: &[ElementSnapshot],
    role: ElementRole,
    name: &str,
    intent: ElementIntent,
) -> Result<ElementSnapshot, ResolveError> {
    if let Some(word) = dangerous_element_name(name) {
        return Err(ResolveError::DangerousName(word));
    }
    if intent == ElementIntent::Activate {
        if let Some(word) = generic_confirmation_name(name) {
            return Err(ResolveError::GenericConfirmation(word));
        }
    }
    let wanted = normalize_element_name(name);
    if wanted.is_empty() || name.len() > MAX_ELEMENT_NAME_BYTES {
        return Err(ResolveError::NotFound);
    }
    let matches: Vec<&ElementSnapshot> = elements
        .iter()
        .filter(|e| e.role == role && normalize_element_name(&e.name) == wanted)
        .collect();
    match matches.len() {
        0 => Err(ResolveError::NotFound),
        1 => {
            let element = matches[0];
            if forbidden_element_app(&element.app) || ide_app(&element.app) {
                return Err(ResolveError::ForbiddenApp(element.app.clone()));
            }
            if !element.visible {
                return Err(ResolveError::Hidden);
            }
            if !element.enabled {
                return Err(ResolveError::Disabled);
            }
            if !element.supports(intent) {
                return Err(ResolveError::UnsupportedAction);
            }
            Ok(element.clone())
        }
        n => Err(ResolveError::Ambiguous(n)),
    }
}

/// Cari ulang elemen yang identitasnya sudah disetujui, tepat sebelum
/// eksekusi. Elemen harus masih ada tepat satu, sama persis, terlihat,
/// aktif, dan mendukung aksinya; selain itu batal.
pub fn re_resolve_element(
    elements: &[ElementSnapshot],
    identity: &ElementIdentity,
    intent: ElementIntent,
) -> Result<ElementSnapshot, ResolveError> {
    if let Some(word) = dangerous_element_name(&identity.name) {
        return Err(ResolveError::DangerousName(word));
    }
    if intent == ElementIntent::Activate {
        if let Some(word) = generic_confirmation_name(&identity.name) {
            return Err(ResolveError::GenericConfirmation(word));
        }
    }
    let matches: Vec<&ElementSnapshot> = elements.iter().filter(|e| identity.matches(e)).collect();
    match matches.len() {
        0 => Err(ResolveError::NotFound),
        1 => {
            let element = matches[0];
            if forbidden_element_app(&element.app) || ide_app(&element.app) {
                return Err(ResolveError::ForbiddenApp(element.app.clone()));
            }
            if !element.visible {
                return Err(ResolveError::Hidden);
            }
            if !element.enabled {
                return Err(ResolveError::Disabled);
            }
            if !element.supports(intent) {
                return Err(ResolveError::UnsupportedAction);
            }
            Ok(element.clone())
        }
        n => Err(ResolveError::Ambiguous(n)),
    }
}

/// Keadaan volume keluaran.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct VolumeStatus {
    pub percent: u16,
    pub muted: bool,
}

impl VolumeStatus {
    pub fn describe(&self) -> String {
        if self.muted {
            format!("Volume saat ini {}% dan sedang bisu.", self.percent)
        } else {
            format!("Volume saat ini {}%.", self.percent)
        }
    }
}

/// Uraikan keluaran `pactl get-sink-volume @DEFAULT_SINK@`, contoh:
/// `Volume: front-left: 32768 /  50% / -18.06 dB,   front-right: ...`
/// Persen pertama yang dipakai; nilai di atas 150 ditolak sebagai
/// keluaran yang tidak masuk akal.
pub fn parse_pactl_volume(text: &str) -> Option<u16> {
    for token in text.split(|c: char| c.is_whitespace() || c == ',') {
        if let Some(number) = token.strip_suffix('%') {
            if let Ok(value) = number.parse::<u16>() {
                if value <= 150 {
                    return Some(value);
                }
                return None;
            }
        }
    }
    None
}

/// Uraikan keluaran `pactl get-sink-mute @DEFAULT_SINK@`:
/// `Mute: yes` / `Mute: no`.
pub fn parse_pactl_mute(text: &str) -> Option<bool> {
    let lower = text.trim().to_ascii_lowercase();
    if lower.contains("mute: yes") || lower == "yes" {
        Some(true)
    } else if lower.contains("mute: no") || lower == "no" {
        Some(false)
    } else {
        None
    }
}

/// Uraikan `WM_CLASS(STRING) = "firefox", "Firefox"` menjadi kelas
/// kedua (kelas jendela), atau yang pertama bila hanya ada satu.
pub fn parse_wm_class(text: &str) -> Option<String> {
    let quoted: Vec<&str> = text.split('"').skip(1).step_by(2).collect();
    let chosen = quoted.get(1).or_else(|| quoted.first())?;
    let chosen = chosen.trim();
    if chosen.is_empty() || chosen.len() > 128 {
        None
    } else {
        Some(chosen.to_string())
    }
}

/// Uraikan keluaran `xdotool getwindowgeometry --shell <id>`:
/// baris `X=`, `Y=`, `WIDTH=`, `HEIGHT=`.
pub fn parse_geometry_shell(text: &str) -> Option<Bounds> {
    let mut x = None;
    let mut y = None;
    let mut width = None;
    let mut height = None;
    for line in text.lines() {
        let (key, value) = line.split_once('=')?;
        match key.trim() {
            "X" => x = value.trim().parse::<i32>().ok(),
            "Y" => y = value.trim().parse::<i32>().ok(),
            "WIDTH" => width = value.trim().parse::<u32>().ok(),
            "HEIGHT" => height = value.trim().parse::<u32>().ok(),
            _ => {}
        }
    }
    Bounds::new(x?, y?, width?, height?)
}

/// CRC-32 (IEEE) murni, untuk memeriksa chunk PNG.
pub fn crc32(bytes: &[u8]) -> u32 {
    let mut crc: u32 = 0xFFFF_FFFF;
    for &byte in bytes {
        crc ^= byte as u32;
        for _ in 0..8 {
            let mask = (crc & 1).wrapping_neg();
            crc = (crc >> 1) ^ (0xEDB8_8320 & mask);
        }
    }
    !crc
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct PngInfo {
    pub width: u32,
    pub height: u32,
    pub byte_len: usize,
}

const PNG_MAGIC: [u8; 8] = [137, 80, 78, 71, 13, 10, 26, 10];

/// Validasi PNG murni: magic, urutan chunk, CRC tiap chunk, IHDR
/// pertama dengan dimensi masuk akal, ada IDAT, IEND tepat di akhir,
/// dan ukuran total di bawah batas tangkapan layar.
pub fn validate_png(bytes: &[u8]) -> Result<PngInfo, String> {
    if bytes.len() > MAX_SCREENSHOT_BYTES {
        return Err(format!(
            "tangkapan layar terlalu besar (batas {MAX_SCREENSHOT_BYTES} byte)"
        ));
    }
    if bytes.len() < PNG_MAGIC.len() + 8 {
        return Err("berkas PNG terlalu pendek".to_string());
    }
    if bytes[..8] != PNG_MAGIC {
        return Err("bukan berkas PNG (magic tidak cocok)".to_string());
    }
    let mut pos = 8usize;
    let mut width = 0u32;
    let mut height = 0u32;
    let mut seen_ihdr = false;
    let mut seen_idat = false;
    let mut seen_iend = false;
    let mut chunk_index = 0usize;
    while pos < bytes.len() {
        if bytes.len() - pos < 12 {
            return Err("chunk PNG terpotong".to_string());
        }
        let length =
            u32::from_be_bytes([bytes[pos], bytes[pos + 1], bytes[pos + 2], bytes[pos + 3]])
                as usize;
        let kind = &bytes[pos + 4..pos + 8];
        if !kind.iter().all(|b| b.is_ascii_alphabetic()) {
            return Err("nama chunk PNG tidak valid".to_string());
        }
        let data_start = pos + 8;
        let data_end = data_start
            .checked_add(length)
            .ok_or("chunk PNG terlalu besar")?;
        let crc_end = data_end.checked_add(4).ok_or("chunk PNG terlalu besar")?;
        if crc_end > bytes.len() {
            return Err("chunk PNG melewati akhir berkas".to_string());
        }
        let stored_crc = u32::from_be_bytes([
            bytes[data_end],
            bytes[data_end + 1],
            bytes[data_end + 2],
            bytes[data_end + 3],
        ]);
        if crc32(&bytes[pos + 4..data_end]) != stored_crc {
            return Err("CRC chunk PNG tidak cocok".to_string());
        }
        match kind {
            b"IHDR" => {
                if chunk_index != 0 || seen_ihdr {
                    return Err("IHDR harus chunk pertama dan tunggal".to_string());
                }
                if length != 13 {
                    return Err("IHDR PNG harus 13 byte".to_string());
                }
                let data = &bytes[data_start..data_end];
                width = u32::from_be_bytes([data[0], data[1], data[2], data[3]]);
                height = u32::from_be_bytes([data[4], data[5], data[6], data[7]]);
                let bit_depth = data[8];
                let color_type = data[9];
                if width == 0
                    || height == 0
                    || width > MAX_PNG_DIMENSION
                    || height > MAX_PNG_DIMENSION
                    || width as u64 * height as u64 > MAX_PNG_PIXELS
                {
                    return Err("dimensi PNG di luar batas".to_string());
                }
                if !matches!(bit_depth, 1 | 2 | 4 | 8 | 16)
                    || !matches!(color_type, 0 | 2 | 3 | 4 | 6)
                    || data[10] != 0
                    || data[11] != 0
                    || data[12] > 1
                {
                    return Err("format IHDR PNG tidak dikenal".to_string());
                }
                seen_ihdr = true;
            }
            b"IDAT" => {
                if !seen_ihdr {
                    return Err("IDAT sebelum IHDR".to_string());
                }
                if !seen_idat {
                    // IDAT pertama wajib mulai header zlib sah
                    // (CM=8 deflate, FCHECK habis dibagi 31); IDAT
                    // berisi teks acak bukan tangkapan layar.
                    let data = &bytes[data_start..data_end];
                    if data.len() < 2
                        || data[0] & 0x0f != 8
                        || ((u16::from(data[0]) << 8) | u16::from(data[1])) % 31 != 0
                    {
                        return Err("IDAT PNG bukan aliran zlib yang sah".to_string());
                    }
                }
                seen_idat = true;
            }
            b"IEND" => {
                if length != 0 {
                    return Err("IEND PNG harus kosong".to_string());
                }
                if crc_end != bytes.len() {
                    return Err("ada data sesudah IEND PNG".to_string());
                }
                seen_iend = true;
            }
            _ => {
                if chunk_index == 0 {
                    return Err("chunk pertama PNG harus IHDR".to_string());
                }
            }
        }
        pos = crc_end;
        chunk_index += 1;
        if chunk_index > 4096 {
            return Err("terlalu banyak chunk PNG".to_string());
        }
    }
    if !seen_ihdr || !seen_idat || !seen_iend {
        return Err("PNG tidak lengkap (IHDR/IDAT/IEND wajib ada)".to_string());
    }
    Ok(PngInfo {
        width,
        height,
        byte_len: bytes.len(),
    })
}
