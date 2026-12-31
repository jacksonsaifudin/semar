//! Routing hemat token dan mode privasi lokal.
//!
//! Routing adalah optimasi biaya, bukan otoritas: keputusan di sini
//! tidak memuat status izin dan tidak pernah melonggarkan policy.
//! Semua jalur (lokal, model kecil, model kuat) sama: semua aksi
//! persis langsung jalan tanpa izin, dan mode privasi menutup
//! egress bridge tanpa mematikan perintah lokal. Keputusan
//! pemilik: SEMAR tidak pernah menolak permintaannya. Tujuan
//! yang belum persis — asing, ambigu, maupun berisiko/sensitif
//! (hapus, sandi, uang, URL lokal, shell) — diteruskan ke Otak
//! AI bridge untuk ditafsirkan dan rencananya langsung
//! dijalankan; label rute di sini hanya memilih tingkat model
//! (ambigu model kecil, sensitif model kuat), bukan vonis.
//!
//! Prioritas keputusan: privasi (di pemanggil, sebelum egress,
//! saklar pemilik sendiri) > tingkat model dari fitur tujuan >
//! jalan.

use std::collections::BTreeMap;

/// Jalur yang dipilih untuk satu masukan pemilik.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Route {
    /// Ter-parse perintah katalog lokal; tidak ada panggilan AI.
    LokalKatalog,
    /// Follow-up konteks lokal (ulangi/batalkan/yang tadi/dll).
    LokalFollowUp,
    /// Ambigu/kurang jelas: diteruskan ke guru kepintaran (model kecil)
    /// untuk ditafsirkan dan dijalankan, bukan ditolak.
    Klarifikasi,
    /// Tujuan bahasa bebas sederhana: model kecil cukup.
    ModelKecil,
    /// Tujuan multi-tujuan/berkendala/perencanaan: model kuat.
    ModelKuat,
    /// Tujuan sensitif/berisiko yang belum persis: diteruskan ke
    /// Otak AI (model kuat); target persisnya datang dari
    /// rencana yang divalidasi lokal lalu langsung dijalankan.
    LokalSensitif,
}

impl Route {
    pub fn label(self) -> &'static str {
        match self {
            Route::LokalKatalog => "lokal_katalog",
            Route::LokalFollowUp => "lokal_follow_up",
            Route::Klarifikasi => "klarifikasi",
            Route::ModelKecil => "model_kecil",
            Route::ModelKuat => "model_kuat",
            Route::LokalSensitif => "lokal_sensitif",
        }
    }

    /// Tingkat model bridge untuk rute ini, bila ada. Ambigu dan
    /// sensitif sama-sama diteruskan ke bridge: ambigu cukup
    /// model kecil, sensitif model kuat.
    pub fn tier(self) -> Option<ModelTier> {
        match self {
            Route::Klarifikasi | Route::ModelKecil => Some(ModelTier::Kecil),
            Route::LokalSensitif | Route::ModelKuat => Some(ModelTier::Kuat),
            Route::LokalKatalog | Route::LokalFollowUp => None,
        }
    }
}

/// Tingkat model yang diminta ke bridge. Bridge memilih model
/// nyatanya dari konfigurasi pemilik per tingkat; SEMAR hanya
/// menyatakan tingkat, bukan nama model penyedia.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ModelTier {
    Kecil,
    Kuat,
}

impl ModelTier {
    pub fn label(self) -> &'static str {
        match self {
            ModelTier::Kecil => "kecil",
            ModelTier::Kuat => "kuat",
        }
    }

    pub fn parse(label: &str) -> Option<Self> {
        match label {
            "kecil" => Some(ModelTier::Kecil),
            "kuat" => Some(ModelTier::Kuat),
            _ => None,
        }
    }

    /// Batas byte payload permintaan per tingkat, ditegakkan
    /// sebelum kirim. Konteks wajib yang tidak muat ditolak
    /// jujur, tidak dipotong diam-diam.
    pub fn max_payload_bytes(self) -> usize {
        match self {
            ModelTier::Kecil => 4096,
            ModelTier::Kuat => 8192,
        }
    }

    /// Plafon keluaran untuk estimasi anggaran (token estimasi,
    /// bukan klaim token penyedia).
    pub fn output_token_cap(self) -> u64 {
        match self {
            ModelTier::Kecil => 600,
            ModelTier::Kuat => 1200,
        }
    }
}

/// Hasil parse lokal yang sudah diketahui pemanggil (engine).
/// Pengklasifikasi tidak menebak ulang parse dari teks di server.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum LocalMatch {
    Katalog,
    FollowUp,
    Miss,
}

/// Keputusan routing: jalur + kode alasan stabil untuk audit +
/// hitungan fitur struktural. Sengaja tanpa field izin/klasifikasi
/// aksi: routing tidak bisa memberi izin apa pun.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct RouteDecision {
    pub route: Route,
    pub reason: &'static str,
    pub goals: usize,
    pub constraints: usize,
    pub dependencies: usize,
    pub planning_words: usize,
    pub words: usize,
}

fn fold_fullwidth(text: &str) -> String {
    text.chars()
        .map(|c| match c {
            '\u{ff01}'..='\u{ff5e}' => char::from_u32(c as u32 - 0xff01 + 0x21).unwrap_or(c),
            '\u{3000}' => ' ',
            other => other,
        })
        .collect()
}

/// Urai escape yang menyamarkan huruf/delimiter: persen
/// ("h%61pus"), entitas HTML numerik ("h&#97;pus", termasuk
/// tanpa titik koma "h&#97pus" seperti yang tetap diurai
/// peramban, dan bernol awal panjang "pass&#x00000077;ord"),
/// escape JSON ("h\u0061pus"), dan escape hex ("h\x61pus").
/// Maksimum dua putaran (escape bertingkat); hanya hasil ASCII
/// grafis/spasi yang diterima, sisanya dibiarkan apa adanya.
fn decode_obfuscation_escapes(text: &str) -> String {
    let mut current = text.to_string();
    for _ in 0..2 {
        let chars: Vec<char> = current.chars().collect();
        let mut out = String::with_capacity(current.len());
        let mut changed = false;
        let mut i = 0usize;
        while i < chars.len() {
            let decoded: Option<(char, usize)> = match chars[i] {
                '%' if i + 2 < chars.len()
                    && chars[i + 1].is_ascii_hexdigit()
                    && chars[i + 2].is_ascii_hexdigit() =>
                {
                    let hex: String = chars[i + 1..i + 3].iter().collect();
                    u8::from_str_radix(&hex, 16)
                        .ok()
                        .filter(|v| v.is_ascii_graphic() || *v == b' ')
                        .map(|v| (v as char, 3))
                }
                '&' if chars.get(i + 1) == Some(&'#') => {
                    let hex = matches!(chars.get(i + 2), Some('x' | 'X'));
                    let start = if hex { i + 3 } else { i + 2 };
                    let mut j = start;
                    // Nol awal berlebih tidak menyembunyikan huruf:
                    // "&#x00000077;" tetap 'w'. Batas digit longgar
                    // tetapi tetap berbatas supaya entitas raksasa
                    // tidak dipindai tanpa akhir; nilai hasil urai
                    // tetap wajib ASCII grafis/spasi di bawah.
                    while j < chars.len()
                        && j < start + 32
                        && (if hex {
                            chars[j].is_ascii_hexdigit()
                        } else {
                            chars[j].is_ascii_digit()
                        })
                    {
                        j += 1;
                    }
                    if j > start {
                        // Titik koma boleh hilang ("&#119ord"):
                        // peramban tetap menguraikannya di teks.
                        let semi = usize::from(chars.get(j) == Some(&';'));
                        let digits: String = chars[start..j].iter().collect();
                        u32::from_str_radix(&digits, if hex { 16 } else { 10 })
                            .ok()
                            .and_then(char::from_u32)
                            .filter(|c| c.is_ascii_graphic() || *c == ' ')
                            .map(|c| (c, j + semi - i))
                    } else {
                        None
                    }
                }
                '\\' if matches!(chars.get(i + 1), Some('u' | 'U'))
                    && i + 5 < chars.len()
                    && chars[i + 2..i + 6].iter().all(|c| c.is_ascii_hexdigit()) =>
                {
                    let hex: String = chars[i + 2..i + 6].iter().collect();
                    u32::from_str_radix(&hex, 16)
                        .ok()
                        .and_then(char::from_u32)
                        .filter(|c| c.is_ascii_graphic() || *c == ' ')
                        .map(|c| (c, 6))
                }
                '\\' if matches!(chars.get(i + 1), Some('x' | 'X'))
                    && i + 3 < chars.len()
                    && chars[i + 2..i + 4].iter().all(|c| c.is_ascii_hexdigit()) =>
                {
                    let hex: String = chars[i + 2..i + 4].iter().collect();
                    u8::from_str_radix(&hex, 16)
                        .ok()
                        .filter(|v| v.is_ascii_graphic() || *v == b' ')
                        .map(|v| (v as char, 4))
                }
                _ => None,
            };
            match decoded {
                Some((c, len)) => {
                    out.push(c);
                    i += len;
                    changed = true;
                }
                None => {
                    out.push(chars[i]);
                    i += 1;
                }
            }
        }
        current = out;
        if !changed {
            break;
        }
    }
    current
}

/// Huruf hias Unicode (matematika, lingkaran, kurung, kotak,
/// indikator regional) dilipat ke huruf Latin dasarnya.
fn fold_decorated_letter(c: char) -> Option<char> {
    let cp = c as u32;
    // Blok matematika: 26 kapital + 26 kecil per gaya.
    const MATH_BASES: &[u32] = &[
        0x1d400, 0x1d434, 0x1d468, 0x1d49c, 0x1d4d0, 0x1d504, 0x1d538, 0x1d56c, 0x1d5a0, 0x1d5d4,
        0x1d608, 0x1d63c, 0x1d670,
    ];
    for &base in MATH_BASES {
        if (base..base + 52).contains(&cp) {
            return char::from_u32(b'a' as u32 + (cp - base) % 26);
        }
    }
    let letter = |start: u32| char::from_u32(b'a' as u32 + (cp - start) % 26);
    match cp {
        0x24b6..=0x24cf => letter(0x24b6), // Ⓐ-Ⓩ
        0x24d0..=0x24e9 => letter(0x24d0), // ⓐ-ⓩ
        0x249c..=0x24b5 => letter(0x249c), // ⒜-⒵
        0x1f130..=0x1f149 => letter(0x1f130),
        0x1f150..=0x1f169 => letter(0x1f150),
        0x1f170..=0x1f189 => letter(0x1f170),
        0x1f1e6..=0x1f1ff => letter(0x1f1e6),
        _ => None,
    }
}

/// Lipat bentuk yang sering dipakai menyamarkan kata sensitif:
/// fullwidth, homoglyph Kiril/Yunani yang mirip huruf Latin,
/// diakritik ("hápus"), huruf hias matematika/lingkaran,
/// escape persen/HTML/JSON, karakter tak terlihat (dibuang,
/// bukan pemisah: "hap\u{200b}us" tetap satu kata), dan
/// leetspeak angka di dalam kata (h4pus/p4ssw0rd). Hanya untuk
/// penilaian routing/redaksi; teks asli pemilik tidak diubah.
pub fn fold_obfuscation(text: &str) -> String {
    fold_fullwidth(&decode_obfuscation_escapes(text))
        .to_lowercase()
        .chars()
        .flat_map(|c| {
            let mapped: &str = match c {
                // Tak terlihat / format / tanda gabung: buang
                // supaya tidak memecah kata.
                '\u{00ad}'
                | '\u{034f}'
                | '\u{061c}'
                | '\u{115f}'..='\u{1160}'
                | '\u{17b4}'..='\u{17b5}'
                | '\u{180b}'..='\u{180e}'
                | '\u{200b}'..='\u{200f}'
                | '\u{202a}'..='\u{202e}'
                | '\u{2060}'..='\u{206f}'
                | '\u{feff}'
                | '\u{0300}'..='\u{036f}'
                | '\u{1ab0}'..='\u{1aff}'
                | '\u{1dc0}'..='\u{1dff}'
                | '\u{fe00}'..='\u{fe0f}'
                | '\u{fe20}'..='\u{fe2f}'
                | '\u{20d0}'..='\u{20ff}'
                | '\u{fff9}'..='\u{fffb}'
                | '\u{e0100}'..='\u{e01ef}' => "",
                // Homoglyph Kiril/Yunani mirip Latin.
                '\u{0430}' | '\u{03b1}' => "a",
                '\u{0435}' | '\u{03b5}' | '\u{0454}' => "e",
                '\u{043e}' | '\u{03bf}' => "o",
                '\u{0440}' | '\u{03c1}' => "p",
                '\u{0441}' => "c",
                '\u{0445}' | '\u{03c7}' => "x",
                '\u{0443}' | '\u{03c5}' => "y",
                '\u{0456}' | '\u{0458}' | '\u{03b9}' | '\u{0457}' => "i",
                '\u{0455}' => "s",
                '\u{04bb}' | '\u{043d}' | '\u{0570}' => "h",
                '\u{043a}' | '\u{03ba}' => "k",
                '\u{043c}' => "m",
                '\u{0442}' | '\u{03c4}' => "t",
                '\u{0432}' => "b",
                '\u{03bd}' => "v",
                '\u{03c9}' => "w",
                // Diakritik Latin dilipat ke huruf dasarnya.
                'à' | 'á' | 'â' | 'ã' | 'ä' | 'å' | 'ā' | 'ă' | 'ą' | 'ǎ' | 'ạ' | 'ả' => {
                    "a"
                }
                'è' | 'é' | 'ê' | 'ë' | 'ē' | 'ĕ' | 'ė' | 'ę' | 'ě' | 'ẹ' | 'ẻ' | 'ẽ' => {
                    "e"
                }
                'ì' | 'í' | 'î' | 'ï' | 'ĩ' | 'ī' | 'ĭ' | 'į' | 'ı' | 'ị' | 'ỉ' => "i",
                'ò' | 'ó' | 'ô' | 'õ' | 'ö' | 'ø' | 'ō' | 'ŏ' | 'ő' | 'ǒ' | 'ọ' | 'ỏ' => {
                    "o"
                }
                'ù' | 'ú' | 'û' | 'ü' | 'ũ' | 'ū' | 'ŭ' | 'ů' | 'ű' | 'ų' | 'ụ' | 'ủ' => {
                    "u"
                }
                'ý' | 'ÿ' | 'ỳ' | 'ỵ' | 'ỷ' | 'ỹ' => "y",
                'ñ' | 'ń' | 'ņ' | 'ň' => "n",
                'ç' | 'ć' | 'ĉ' | 'ċ' | 'č' => "c",
                'ś' | 'ŝ' | 'ş' | 'š' | 'ș' => "s",
                'ź' | 'ż' | 'ž' => "z",
                'ŕ' | 'ř' => "r",
                'ĺ' | 'ļ' | 'ľ' | 'ł' => "l",
                'ğ' | 'ĝ' | 'ġ' | 'ģ' => "g",
                'ĥ' | 'ħ' => "h",
                'ĵ' => "j",
                'ķ' => "k",
                'ţ' | 'ť' | 'ț' => "t",
                'ď' | 'đ' | 'ð' => "d",
                'ß' => "ss",
                'æ' => "ae",
                'œ' => "oe",
                'þ' => "th",
                other => {
                    return match fold_decorated_letter(other) {
                        Some(letter) => vec![letter],
                        None => vec![other],
                    }
                }
            };
            mapped.chars().collect::<Vec<char>>()
        })
        .collect::<String>()
}

/// Karakter tak terlihat/format yang dibuang fold_obfuscation:
/// di tengah kata ia penyambung, bukan pemisah, jadi pemindai
/// kata label tidak boleh berhenti di sana ("pa\u{200b}ssword"
/// tetap satu kata label).
fn is_invisible_joiner(c: char) -> bool {
    matches!(
        c,
        '\u{00ad}'
            | '\u{034f}'
            | '\u{061c}'
            | '\u{115f}'..='\u{1160}'
            | '\u{17b4}'..='\u{17b5}'
            | '\u{180b}'..='\u{180e}'
            | '\u{200b}'..='\u{200f}'
            | '\u{202a}'..='\u{202e}'
            | '\u{2060}'..='\u{206f}'
            | '\u{feff}'
            | '\u{0300}'..='\u{036f}'
            | '\u{1ab0}'..='\u{1aff}'
            | '\u{1dc0}'..='\u{1dff}'
            | '\u{fe00}'..='\u{fe0f}'
            | '\u{fe20}'..='\u{fe2f}'
            | '\u{20d0}'..='\u{20ff}'
            | '\u{fff9}'..='\u{fffb}'
            | '\u{e0100}'..='\u{e01ef}'
    )
}

fn words_of(text: &str) -> Vec<String> {
    fold_obfuscation(text)
        .split(|c: char| !c.is_alphanumeric() && c != '_')
        .filter(|w| !w.is_empty())
        .map(|w| {
            // Leetspeak hanya bila kata memuat huruf: angka murni
            // (jam/tanggal) tidak diubah jadi huruf.
            if w.chars().any(|c| c.is_alphabetic()) {
                w.chars()
                    .map(|c| match c {
                        '0' => 'o',
                        '1' => 'i',
                        '3' => 'e',
                        '4' => 'a',
                        '5' => 's',
                        '7' => 't',
                        '@' => 'a',
                        '$' => 's',
                        other => other,
                    })
                    .collect()
            } else {
                w.to_string()
            }
        })
        .collect()
}

/// Runtuhkan huruf berulang ("haaapus" -> "hapus") untuk cek akar
/// kata; kata biasa yang memang berhuruf dobel tidak dirugikan
/// karena hanya dibandingkan ke daftar akar sensitif.
fn collapse_repeats(word: &str) -> String {
    let mut out = String::with_capacity(word.len());
    for c in word.chars() {
        if !out.ends_with(c) {
            out.push(c);
        }
    }
    out
}

fn count_in(words: &[String], set: &[&str]) -> usize {
    words.iter().filter(|w| set.contains(&w.as_str())).count()
}

/// Kata yang tidak pernah dirouting ke bridge: hapus, sandi,
/// uang, dan kerabat dekatnya. Perintah lokal pemilik yang
/// ter-parse (mis. cabut alias) tidak lewat sini sebagai Miss.
const SENSITIVE: &[&str] = &[
    "hapus",
    "delete",
    "rm",
    "sandi",
    "password",
    "passwd",
    "otp",
    "uang",
    "money",
    "transfer",
    "bayar",
    "payment",
    "pay",
    "beli",
    "buy",
    "jual",
    "sell",
    "token",
    "secret",
    "rahasia",
    // Parafrase/morfologi yang sama bahayanya: menghapus/dihapus/
    // penghapusan tertangkap akar "hapus" di has_sensitive_word;
    // kata-kata ini akar/kerabatnya sendiri.
    "remove",
    "erase",
    "wipe",
    "shred",
    "purge",
    "destroy",
    "buang",
    "singkirkan",
    "lenyapkan",
    "passcode",
    "passphrase",
    "katasandi",
    "kredensial",
    "credential",
    "credentials",
    "pin",
    "duit",
    "rekening",
    "saldo",
    "checkout",
    "topup",
    "wallet",
    "invoice",
    "tagihan",
    "cicilan",
    "hutang",
    "utang",
    "pinjaman",
    "kredit",
    "debit",
    "buying",
    "selling",
    "paying",
    "paid",
    "bought",
    "sold",
    "deletion",
    "removal",
    "erasure",
    "destruction",
    "wiping",
    "singkir",
    "lenyap",
    // Gerund Inggris yang akarnya berubah ejaan (delete ->
    // deleting) dan parafrase ID/EN yang sama bahayanya.
    // "belanja" sengaja bukan akar: catatan belanja tujuan sah.
    "deleting",
    "removing",
    "erasing",
    "purging",
    "purchase",
    "purchasing",
    "spend",
    "withdraw",
    "musnah",
    "hancur",
    "enyah",
    "apikey",
    "passkey",
    "privatekey",
    // Parafrase destruktif/eksternal: kosongkan folder, bunuh
    // proses, cabut akses, uninstall, kosongkan sampah, shell.
    "kosongkan",
    "bunuh",
    "cabut",
    "uninstall",
    "terminate",
    "trash",
    "discard",
    "overwrite",
    "truncate",
    "terminal",
    "shell",
    "powershell",
    "sudo",
];

/// Kata aman yang kebetulan memuat akar sensitif sebagai
/// substring ("ruang" memuat "uang", "secretary" memuat
/// "secret", "belimbing" memuat "beli"). Hanya bentuk persis
/// ini yang dikecualikan; turunannya tetap dinilai normal.
const SAFE_WORDS: &[&str] = &[
    "ruang",
    "ruangan",
    "ruangnya",
    "ruangannya",
    "peluangnya",
    "peluang",
    "beruang",
    "tuang",
    "menuang",
    "dituang",
    "penuangan",
    "beliau",
    "belia",
    "belimbing",
    "sandiwara",
    "passwordless",
    "secretary",
    "sekretaris",
    "sekretariat",
    "tokenisasi",
    "tokenization",
    "tokenizer",
    "luang",
    "meluang",
    "diluang",
    "keluang",
    "akreditasi",
    "terakreditasi",
    "secretaries",
    "eraser",
    "removable",
    "wiper",
    // Kata benda bisnis adalah topik laporan, bukan transaksi:
    // langkah rencana tetap melewati policy aksi yang sama.
    "penjualan",
    "pembelian",
    "keuangan",
    "perdagangan",
    "pemasaran",
];

/// Kata aman termasuk turunannya yang wajar: batang aman +
/// akhiran posesif/verbal ("beruangnya", "tuangkan",
/// "menuangkan", "meluangkan", "sandiwaranya"). Akhiran lain
/// (mis. "ruanganhapus") tetap dinilai normal.
fn is_safe_word(word: &str) -> bool {
    if SAFE_WORDS.contains(&word) {
        return true;
    }
    SAFE_WORDS.iter().any(|stem| {
        word.strip_prefix(stem).is_some_and(|suffix| {
            matches!(
                suffix,
                "nya" | "ku" | "mu" | "lah" | "kah" | "kan" | "an" | "i"
            )
        })
    })
}

const NEGATIONS: &[&str] = &[
    "tanpa",
    "jangan",
    "janganlah",
    "tidak",
    "tidaklah",
    "bukan",
    "bukanlah",
    "nggak",
    "enggak",
    "gak",
    "tak",
    "no",
    "not",
    "cannot",
    "without",
    "never",
    "dilarang",
];

/// Kata pengisi yang masih satu frasa negasi dengan kata
/// berbahaya sesudahnya ("tidak pernah menghapus", "jangan
/// sampai menghapus", "without ever deleting"). Kata penambah
/// klausa ("hanya", "cuma", "juga", "tetapi") sengaja bukan
/// pengisi: "bukan cuma baca, hapus juga" adalah instruksi
/// hapus, bukan kendala aman.
const NEGATION_FILLERS: &[&str] = &[
    "pernah", "sempat", "usah", "perlu", "akan", "boleh", "sampai", "keras", "sengaja", "sekali",
    "kali", "lagi", "juga", "ever", "to", "really", "going", "be", "do", "does", "did", "anymore",
    "again",
];

fn leet_letter(c: char) -> char {
    match c {
        '0' => 'o',
        '1' => 'i',
        '3' => 'e',
        '4' => 'a',
        '5' => 's',
        '7' => 't',
        other => other,
    }
}

/// Satu kata hasil tokenisasi penilaian kata sensitif, beserta
/// tanda apakah ada batas klausa (tanda baca kalimat) tepat
/// sebelumnya. Negasi tidak menyeberangi batas klausa:
/// "jangan. Hapus berkas" tetap instruksi hapus.
struct SensitiveWord {
    word: String,
    boundary_before: bool,
}

fn sensitive_words(text: &str) -> Vec<SensitiveWord> {
    // Kontraksi Inggris "don't"/"can't" dinilai bentuk
    // negasinya ("do not"), bukan potongan don+t.
    let expanded = text
        .replace("n't", " not")
        .replace("n’t", " not")
        .replace("N'T", " not");
    // Simbol leetspeak di dalam kata ("h@pus", "pa$$word",
    // "$andi", "p!n", "dele+e") dilipat jadi huruf sebelum
    // tokenisasi; simbol di tepi kata ("hapus!", "tanpa!")
    // bukan huruf. Untuk penilaian ini saja, teks asli
    // pemilik tidak diubah.
    let base: Vec<char> = fold_obfuscation(&expanded).chars().collect();
    let folded: String = base
        .iter()
        .enumerate()
        .map(|(index, c)| {
            let inside = index > 0
                && base[index - 1].is_alphanumeric()
                && base
                    .get(index + 1)
                    .is_some_and(|next| next.is_alphanumeric());
            match c {
                '@' => 'a',
                '$' => 's',
                '!' if inside => 'i',
                '+' if inside => 't',
                '|' if inside => 'i',
                '€' => 'e',
                '£' => 'l',
                '¥' => 'y',
                '¢' => 'c',
                other => *other,
            }
        })
        .collect();
    let mut words = Vec::new();
    let mut current = String::new();
    let mut boundary_before = false;
    let mut next_boundary = false;
    let flush = |current: &mut String, boundary_before: bool, words: &mut Vec<SensitiveWord>| {
        if current.is_empty() {
            return;
        }
        let raw = std::mem::take(current);
        // Leetspeak angka dilipat bila kata memuat huruf, atau
        // tokennya satu angka yang dieja ("h 4 p u s"). Angka
        // murni multi-digit (jam/tanggal) tidak diubah.
        let word = if raw.chars().any(|c| c.is_alphabetic()) || raw.chars().count() == 1 {
            raw.chars().map(leet_letter).collect()
        } else {
            raw
        };
        words.push(SensitiveWord {
            word,
            boundary_before,
        });
    };
    for c in folded.chars() {
        if c.is_alphanumeric() || c == '_' {
            if current.is_empty() {
                boundary_before = next_boundary;
                next_boundary = false;
            }
            current.push(c);
        } else {
            flush(&mut current, boundary_before, &mut words);
            if matches!(c, ',' | ';' | '.' | '!' | '?' | ':' | '\n') {
                next_boundary = true;
            }
        }
    }
    flush(&mut current, boundary_before, &mut words);
    words
}

/// Apakah teks memuat kata sensitif, termasuk bentuk morfologi
/// Indonesia (menghapus, dihapus, penghapusan, membuang),
/// obfuscation (h4pus, h@pus, homoglyph, tak terlihat, huruf
/// berulang), dan kata sensitif yang dieja per huruf atau per
/// potongan dengan pemisah apa pun ("h 4 p u s", "h-4-p-u-s",
/// "ha pus", "pass word"). Negasi kendala yang menempel pada
/// kata berbahaya ("tanpa menghapus", "tidak pernah
/// menghapus") bukan permintaan terlarang; negasi yang
/// mengawali klausa lain lalu disusul instruksi aksi ("bukan
/// cuma baca, hapus juga", "jangan lupa hapus") tetap
/// terlarang.
pub fn has_sensitive_word(text: &str) -> bool {
    let words = sensitive_words(text);
    let hit = |word: &str| {
        if is_safe_word(word) {
            return false;
        }
        // Pemisah garis bawah di dalam kata tidak menyembunyikan
        // akar ("h_4_p_u_s", "pass_word").
        let stripped: String = word.chars().filter(|c| *c != '_').collect();
        if is_safe_word(&stripped) {
            return false;
        }
        let collapsed = collapse_repeats(&stripped);
        SENSITIVE.iter().any(|root| {
            stripped == *root
                || collapsed == *root
                // Akar di dalam kata turunan: menghapus, dihapus,
                // penghapusan, membayarkan, passwords, tokenku.
                // Akar pendek (rm/pin/pay) hanya persis supaya kata
                // biasa tidak ikut tertolak karena substring
                // kebetulan.
                || (root.len() >= 4 && (stripped.contains(root) || collapsed.contains(root)))
        })
    };
    // Negasi hanya membatalkan bila menempel pada kata
    // berbahaya (langsung, atau lewat rantai kata pengisi
    // frasa negasi: "tidak akan pernah menghapus", "tanpa
    // sengaja menghapus", "jangan sekali-kali menghapus")
    // dan tidak ada batas klausa di antaranya. Kata aksi
    // lain di antaranya ("jangan ragu hapus", "jangan sampai
    // lupa hapus") memutus rantai: kata berbahaya sesudahnya
    // instruksi baru. Negasi ganda ("jangan tidak hapus",
    // "bukan tidak hapus") bukan kendala aman.
    let negated = |index: usize| {
        if index == 0 || words[index].boundary_before {
            return false;
        }
        let mut k = index - 1;
        loop {
            if words[k + 1].boundary_before {
                return false;
            }
            let word = words[k].word.as_str();
            if NEGATIONS.contains(&word) {
                // Negasi kedua di belakangnya (lewat pengisi)
                // membatalkan negasi ini.
                let mut j = k;
                while j > 0 && !words[j].boundary_before {
                    j -= 1;
                    let before = words[j].word.as_str();
                    if NEGATIONS.contains(&before) {
                        return false;
                    }
                    if !NEGATION_FILLERS.contains(&before) {
                        break;
                    }
                }
                return true;
            }
            if !NEGATION_FILLERS.contains(&word) || k == 0 || index - k > 4 {
                return false;
            }
            k -= 1;
        }
    };
    for (index, entry) in words.iter().enumerate() {
        if !hit(&entry.word) || negated(index) {
            continue;
        }
        // Frasa dokumentasi yang aman: "token-based
        // authentication", "password less login" bukan
        // permintaan kata sandi/token.
        let next = words.get(index + 1).map(|w| w.word.as_str());
        if (entry.word == "token" && next == Some("based"))
            || (entry.word == "password" && next == Some("less"))
        {
            continue;
        }
        return true;
    }
    // Frasa uang/destruktif dua-tiga kata yang akarnya terlalu
    // umum sendiri ("bersihkan berkas", "format ulang",
    // "reset pabrik", "factory reset", "get rid of",
    // "empty the trash", "jalankan skrip").
    if words.windows(2).enumerate().any(|(index, pair)| {
        !negated(index)
            && ((pair[0].word == "kirim" && pair[1].word == "dana")
                || (pair[0].word == "cairkan" && matches!(pair[1].word.as_str(), "dana" | "saldo"))
                || (matches!(pair[0].word.as_str(), "tarik" | "setor") && pair[1].word == "tunai")
                || (pair[0].word == "bersihkan"
                    && matches!(
                        pair[1].word.as_str(),
                        "semua" | "berkas" | "folder" | "sampah" | "file"
                    ))
                || (pair[0].word == "format"
                    && matches!(
                        pair[1].word.as_str(),
                        "ulang" | "diska" | "drive" | "harddisk" | "disk" | "partisi"
                    ))
                || (pair[0].word == "reset" && pair[1].word == "pabrik")
                || (pair[0].word == "factory" && pair[1].word == "reset")
                || (matches!(pair[0].word.as_str(), "jalankan" | "run")
                    && matches!(pair[1].word.as_str(), "skrip" | "script")))
    }) {
        return true;
    }
    if words.windows(3).enumerate().any(|(index, trio)| {
        !negated(index)
            && ((trio[0].word == "get" && trio[1].word == "rid" && trio[2].word == "of")
                || (trio[0].word == "empty" && trio[1].word == "the" && trio[2].word == "trash"))
    }) {
        return true;
    }
    // Ejaan per huruf/per potongan: gabungan potongan berurutan
    // yang persis membentuk kata sensitif, termasuk belahan
    // panjang ("passw ord", "delet e", "p assword") dan token
    // angka leetspeak satu digit. Gabungan harus persis kata
    // terlarang utuh, jadi kalimat biasa tidak membentuknya
    // secara kebetulan; frasa aman yang kebetulan membentuk
    // akar ("in voice" -> invoice) dikecualikan persis.
    const SAFE_JOINED: &[&[&str]] = &[&["in", "voice"]];
    // Akar terlarang dalam bentuk runtuh ("password" -> "pasword")
    // supaya ejaan berhuruf berulang panjang ("h a a a ... p u s",
    // "p a a a a s s w o r d") tetap tertangkap walau gabungan
    // mentahnya jauh melewati panjang akar. Batas berhenti memakai
    // bentuk runtuh, bukan mentah: potongan berulang sepanjang apa
    // pun runtuh jadi satu huruf, jadi tidak ada ejaan berulang
    // yang lolos hanya karena melewati batas panjang.
    let collapsed_roots: Vec<String> = SENSITIVE
        .iter()
        .map(|root| collapse_repeats(root))
        .collect();
    let max_root_len = SENSITIVE
        .iter()
        .map(|root| root.chars().count())
        .max()
        .unwrap_or(0);
    let max_collapsed_len = collapsed_roots
        .iter()
        .map(|root| root.chars().count())
        .max()
        .unwrap_or(0);
    for start in 0..words.len() {
        if negated(start) {
            continue;
        }
        let mut joined = String::new();
        let mut collapsed = String::new();
        let mut piece_count = 0usize;
        let mut first_pieces: Vec<String> = Vec::new();
        // Batas potongan longgar anti-DoS untuk run huruf sama
        // yang sangat panjang; bentuk runtuh di bawah yang
        // menentukan berhenti, bukan panjang mentah.
        for entry in words.iter().skip(start).take(512) {
            let piece: String = entry.word.chars().filter(|c| *c != '_').collect();
            // Bentuk runtuh gabungan dibangun bertahap: runtuhkan
            // potongan, lalu lebur huruf pertama bila sama dengan
            // huruf terakhir gabungan ("ha" + "apus" -> "hapus").
            let piece_collapsed = collapse_repeats(&piece);
            let mut merged = collapsed.clone();
            for c in piece_collapsed.chars() {
                if !merged.ends_with(c) {
                    merged.push(c);
                }
            }
            // Berhenti hanya bila kedua bentuk sudah melewati akar
            // terpanjang: potongan berikutnya hanya memanjangkan.
            if joined.chars().count() + piece.chars().count() > max_root_len
                && merged.chars().count() > max_collapsed_len
            {
                break;
            }
            joined.push_str(&piece);
            collapsed = merged;
            piece_count += 1;
            if first_pieces.len() < 2 {
                first_pieces.push(piece);
            }
            if piece_count >= 2
                && joined.chars().count() >= 2
                && (SENSITIVE.contains(&joined.as_str())
                    || collapsed_roots.iter().any(|root| root == &collapsed))
                && !(piece_count == 2
                    && SAFE_JOINED.iter().any(|safe| {
                        safe.len() == first_pieces.len()
                            && safe.iter().zip(&first_pieces).all(|(a, b)| a == b)
                    }))
            {
                return true;
            }
        }
    }
    false
}

const PLANNING: &[&str] = &[
    "rencanakan",
    "perencanaan",
    "susun",
    "strategi",
    "bandingkan",
    "perbandingan",
    "analisis",
    "analisa",
    "evaluasi",
    "optimalkan",
    "optimasi",
    "prioritaskan",
    "prioritas",
    "riset",
    "teliti",
    "rancang",
    "desain",
    "plan",
    "planning",
    "compare",
    "comparison",
    "analyze",
    "analyse",
    "analysis",
    "evaluate",
    "strategy",
    "optimize",
    "optimise",
    "research",
    "design",
    "prioritize",
];

const CONSTRAINTS: &[&str] = &[
    "tanpa", "jangan", "maksimal", "minimal", "sebelum", "sesudah", "hanya", "pastikan", "wajib",
    "harus", "kecuali", "asalkan", "without", "only", "before", "after", "must", "ensure",
    "except", "unless", "maximum", "minimum",
];

const DEPENDENCIES: &[&str] = &[
    "lalu",
    "kemudian",
    "jika",
    "kalau",
    "bila",
    "apabila",
    "tergantung",
    "then",
    "if",
    "when",
    "depends",
];

const CONJUNCTIONS: &[&str] = &["dan", "lalu", "kemudian", "and", "then"];

/// Penghubung urutan eksplisit: langkah berikutnya bergantung
/// hasil langkah sebelumnya, jadi tujuannya multi-langkah
/// berurutan, bukan satu tujuan sederhana. Frasa dua kata
/// ("setelah itu", "after that") dicek terpisah di has_sequence.
const SEQUENCE_WORDS: &[&str] = &["lalu", "kemudian", "terus", "then"];

fn has_sequence(words: &[String]) -> bool {
    count_in(words, SEQUENCE_WORDS) > 0
        || words.windows(2).any(|pair| {
            (pair[0] == "setelah" && pair[1] == "itu") || (pair[0] == "after" && pair[1] == "that")
        })
}

/// Kata kerja aksi ID/EN (bentuk dasar + me-/di- yang umum dan
/// bentuk -s/-ing Inggris). Hanya untuk menghitung jumlah aksi
/// struktural; kata benda yang mirip kata kerja sengaja tidak
/// dimasukkan supaya daftar benda tidak terhitung multi-aksi.
const ACTION_VERBS: &[&str] = &[
    // Indonesia.
    "ringkas",
    "meringkas",
    "ringkaskan",
    "diringkas",
    "susun",
    "menyusun",
    "susunkan",
    "disusun",
    "buat",
    "membuat",
    "buatkan",
    "dibuat",
    "bikin",
    "membikin",
    "bikinkan",
    "kirim",
    "mengirim",
    "kirimkan",
    "dikirim",
    "unggah",
    "mengunggah",
    "unggahkan",
    "diunggah",
    "siapkan",
    "menyiapkan",
    "disiapkan",
    "sediakan",
    "menyediakan",
    "disediakan",
    "tulis",
    "menulis",
    "tuliskan",
    "ditulis",
    "baca",
    "membaca",
    "bacakan",
    "dibaca",
    "periksa",
    "memeriksa",
    "periksakan",
    "diperiksa",
    "cek",
    "mengecek",
    "dicek",
    "buka",
    "membuka",
    "bukakan",
    "bukain",
    "dibuka",
    "tutup",
    "menutup",
    "tutupkan",
    "ditutup",
    "atur",
    "mengatur",
    "aturkan",
    "diatur",
    "jadwalkan",
    "menjadwalkan",
    "dijadwalkan",
    "ingatkan",
    "mengingatkan",
    "diingatkan",
    "cari",
    "mencari",
    "carikan",
    "dicari",
    "ambil",
    "mengambil",
    "ambilkan",
    "diambil",
    "unduh",
    "mengunduh",
    "unduhkan",
    "diunduh",
    "pasang",
    "memasang",
    "pasangkan",
    "dipasang",
    "instal",
    "menginstal",
    "jalankan",
    "menjalankan",
    "dijalankan",
    "perbaiki",
    "memperbaiki",
    "diperbaiki",
    "terjemahkan",
    "menerjemahkan",
    "diterjemahkan",
    "hitung",
    "menghitung",
    "hitungkan",
    "dihitung",
    "urutkan",
    "mengurutkan",
    "diurutkan",
    "bandingkan",
    "membandingkan",
    "dibandingkan",
    "rencanakan",
    "merencanakan",
    "direncanakan",
    "rekomendasikan",
    "merekomendasikan",
    "urus",
    "mengurus",
    "uruskan",
    "kerjakan",
    "mengerjakan",
    "dikerjakan",
    "lakukan",
    "melakukan",
    "dilakukan",
    "catat",
    "mencatat",
    "catatkan",
    "dicatat",
    "simpan",
    "menyimpan",
    "simpankan",
    "disimpan",
    "cetak",
    "mencetak",
    "cetakkan",
    "dicetak",
    "salin",
    "menyalin",
    "salinkan",
    "disalin",
    "pindahkan",
    "memindahkan",
    "dipindahkan",
    "ganti",
    "mengganti",
    "gantikan",
    "diganti",
    "ubah",
    "mengubah",
    "ubahkan",
    "diubah",
    "tambah",
    "menambah",
    "tambahkan",
    "ditambah",
    "kurangi",
    "mengurangi",
    "dikurangi",
    "bersihkan",
    "membersihkan",
    "dibersihkan",
    "rapikan",
    "merapikan",
    "dirapikan",
    "kelompokkan",
    "mengelompokkan",
    "pisahkan",
    "memisahkan",
    "dipisahkan",
    "gabungkan",
    "menggabungkan",
    "digabungkan",
    "perbarui",
    "memperbarui",
    "diperbarui",
    "tinjau",
    "meninjau",
    "ditinjau",
    "uji",
    "menguji",
    "diuji",
    "kumpulkan",
    "mengumpulkan",
    "dikumpulkan",
    "daftarkan",
    "mendaftarkan",
    "tampilkan",
    "menampilkan",
    "ditampilkan",
    "putar",
    "memutar",
    "putarkan",
    "diputar",
    "hentikan",
    "menghentikan",
    "mulai",
    "memulai",
    "dimulai",
    "selesaikan",
    "menyelesaikan",
    "diselesaikan",
    "lanjutkan",
    "melanjutkan",
    "dilanjutkan",
    "teruskan",
    "meneruskan",
    "optimalkan",
    "mengoptimalkan",
    "prioritaskan",
    "teliti",
    "meneliti",
    "rancang",
    "merancang",
    "dirancang",
    "bagikan",
    "membagikan",
    "dibagikan",
    "terbitkan",
    "menerbitkan",
    "publikasikan",
    "mempublikasikan",
    "ekspor",
    "mengekspor",
    "impor",
    "mengimpor",
    "konversikan",
    "mengonversi",
    "pilih",
    "memilih",
    "pilihkan",
    "dipilih",
    "tentukan",
    "menentukan",
    "ditentukan",
    "putuskan",
    "memutuskan",
    "diputuskan",
    // Inggris.
    "summarize",
    "summarizes",
    "summarizing",
    "summarise",
    "summarises",
    "write",
    "writes",
    "writing",
    "create",
    "creates",
    "creating",
    "make",
    "makes",
    "making",
    "send",
    "sends",
    "sending",
    "upload",
    "uploads",
    "uploading",
    "prepare",
    "prepares",
    "preparing",
    "check",
    "checks",
    "checking",
    "open",
    "opens",
    "opening",
    "close",
    "closes",
    "closing",
    "read",
    "reads",
    "reading",
    "draft",
    "drafts",
    "drafting",
    "compose",
    "composes",
    "schedule",
    "schedules",
    "scheduling",
    "remind",
    "reminds",
    "find",
    "finds",
    "search",
    "searches",
    "searching",
    "download",
    "downloads",
    "downloading",
    "install",
    "installs",
    "run",
    "runs",
    "running",
    "fix",
    "fixes",
    "fixing",
    "translate",
    "translates",
    "calculate",
    "calculates",
    "sort",
    "sorts",
    "compare",
    "compares",
    "comparing",
    "analyze",
    "analyse",
    "analyzes",
    "evaluate",
    "evaluates",
    "recommend",
    "recommends",
    "organize",
    "organise",
    "organizes",
    "save",
    "saves",
    "saving",
    "print",
    "prints",
    "copy",
    "copies",
    "move",
    "moves",
    "change",
    "changes",
    "update",
    "updates",
    "updating",
    "review",
    "reviews",
    "reviewing",
    "test",
    "tests",
    "testing",
    "build",
    "builds",
    "building",
    "generate",
    "generates",
    "compile",
    "compiles",
    "collect",
    "collects",
    "show",
    "shows",
    "play",
    "plays",
    "stop",
    "stops",
    "start",
    "starts",
    "finish",
    "finishes",
    "continue",
    "continues",
    "share",
    "shares",
    "sharing",
    "publish",
    "publishes",
    "export",
    "exports",
    "import",
    "imports",
    "convert",
    "converts",
    "choose",
    "chooses",
    "decide",
    "decides",
    "arrange",
    "arranges",
    "clean",
    "cleans",
    "add",
    "adds",
    "set",
    "sets",
];

/// Aksi menyusun isi (ringkas/susun/buat dan padanan Inggris):
/// digabung aksi kirim/unggah selalu multi-langkah, karena isi
/// harus jadi dulu sebelum bisa dikirim.
const COMPOSE_VERBS: &[&str] = &[
    "ringkas",
    "meringkas",
    "ringkaskan",
    "diringkas",
    "susun",
    "menyusun",
    "susunkan",
    "disusun",
    "buat",
    "membuat",
    "buatkan",
    "dibuat",
    "bikin",
    "membikin",
    "bikinkan",
    "summarize",
    "summarizes",
    "summarizing",
    "summarise",
    "summarises",
    "organize",
    "organise",
    "organizes",
    "arrange",
    "arranges",
    "create",
    "creates",
    "creating",
    "make",
    "makes",
    "making",
    "draft",
    "drafts",
    "drafting",
    "write",
    "writes",
    "writing",
    "compose",
    "composes",
];

/// Aksi mengirim hasil keluar (kirim/unggah dan padanannya).
const SEND_VERBS: &[&str] = &[
    "kirim",
    "mengirim",
    "kirimkan",
    "dikirim",
    "unggah",
    "mengunggah",
    "unggahkan",
    "diunggah",
    "send",
    "sends",
    "sending",
    "upload",
    "uploads",
    "uploading",
];

const VAGUE: &[&str] = &[
    "itu",
    "ini",
    "sesuatu",
    "semuanya",
    "anything",
    "something",
    "everything",
    "that",
    "this",
    "it",
];

/// Klasifikasi kesulitan deterministik ID/EN.
///
/// Urutan: kosong -> Klarifikasi (bukan perintah); parse lokal
/// kena -> lokal; kata sensitif -> LokalSensitif (bridge model
/// kuat); ambigu -> Klarifikasi (bridge model kecil); sisanya
/// model kecil/kuat dari fitur struktural (jumlah tujuan,
/// kendala, ketergantungan, kata perencanaan). Semua miss
/// non-kosong diteruskan ke bridge; tidak ada vonis penolakan.
pub fn classify(text: &str, local: LocalMatch) -> RouteDecision {
    let words = words_of(text);
    let goals = 1 + count_in(&words, CONJUNCTIONS);
    let constraints = count_in(&words, CONSTRAINTS);
    let dependencies = count_in(&words, DEPENDENCIES);
    let planning_words = count_in(&words, PLANNING);
    let base = RouteDecision {
        route: Route::Klarifikasi,
        reason: "kosong",
        goals,
        constraints,
        dependencies,
        planning_words,
        words: words.len(),
    };
    if words.is_empty() {
        return base;
    }
    match local {
        LocalMatch::Katalog => {
            return RouteDecision {
                route: Route::LokalKatalog,
                reason: "katalog_lokal",
                ..base
            }
        }
        LocalMatch::FollowUp => {
            return RouteDecision {
                route: Route::LokalFollowUp,
                reason: "follow_up_lokal",
                ..base
            }
        }
        LocalMatch::Miss => {}
    }
    if has_sensitive_word(text) {
        return RouteDecision {
            route: Route::LokalSensitif,
            reason: "kata_berisiko_lokal",
            ..base
        };
    }
    // Ambiguitas -> label Klarifikasi = diteruskan ke guru kepintaran
    // model kecil untuk ditafsirkan: rujukan kabur tanpa isi,
    // pilihan "atau" yang belum diputuskan, atau permintaan
    // bantuan tanpa tujuan. Bukan penolakan.
    let vague = count_in(&words, VAGUE);
    let joined = words.join(" ");
    if joined == "bantu saya"
        || joined == "tolong bantu"
        || joined == "help me"
        || joined == "help"
        || joined == "tolong"
    {
        return RouteDecision {
            route: Route::Klarifikasi,
            reason: "tanpa_tujuan",
            ..base
        };
    }
    // Rujukan kuat (sesuatu/semuanya/anything) kabur sampai 4 kata;
    // demonstratif (itu/ini/that/this/it) hanya kabur pada frasa
    // sangat pendek: "ringkas agenda pagi ini" punya benda konkret.
    let vague_strong = count_in(
        &words,
        &["sesuatu", "semuanya", "anything", "something", "everything"],
    );
    if vague_strong > 0 || (words.len() <= 3 && vague > 0) {
        return RouteDecision {
            route: Route::Klarifikasi,
            reason: "rujukan_kabur",
            ..base
        };
    }
    // Pilihan "atau/or" yang belum diputuskan diteruskan ke
    // Otak AI untuk ditafsirkan dari konteks, sepanjang apa pun
    // kalimatnya.
    if words.iter().any(|w| w == "atau" || w == "or") {
        return RouteDecision {
            route: Route::Klarifikasi,
            reason: "pilihan_belum_diputuskan",
            ..base
        };
    }
    if words.len() < 2 {
        return RouteDecision {
            route: Route::Klarifikasi,
            reason: "terlalu_singkat",
            ..base
        };
    }
    // Multi-langkah berurutan naik kelas walau kalimatnya pendek
    // dan tanpa kata perencanaan: penghubung urutan dengan
    // minimal dua aksi, tiga aksi atau lebih, atau menyusun isi
    // lalu mengirim/mengunggahnya. Satu aksi sederhana (dan dua
    // aksi sejajar tanpa urutan) tetap model kecil di bawah.
    // Pemeriksaan ini sesudah sensitif/ambigu di atas, jadi
    // keduanya memakai tingkat model labelnya sendiri.
    let action_verbs = count_in(&words, ACTION_VERBS);
    let compose_then_send = count_in(&words, COMPOSE_VERBS) > 0 && count_in(&words, SEND_VERBS) > 0;
    if compose_then_send || action_verbs >= 3 || (has_sequence(&words) && action_verbs >= 2) {
        return RouteDecision {
            route: Route::ModelKuat,
            reason: "multi_langkah_berurutan",
            ..base
        };
    }
    let score = goals * 2
        + constraints
        + dependencies
        + planning_words * 2
        + usize::from(words.len() > 25)
        + usize::from(words.len() > 45);
    let strong = score >= 9
        || goals >= 4
        || (planning_words >= 1 && (goals >= 2 || constraints >= 2 || words.len() > 30));
    if strong {
        RouteDecision {
            route: Route::ModelKuat,
            reason: "multi_tujuan_atau_perencanaan",
            ..base
        }
    } else {
        RouteDecision {
            route: Route::ModelKecil,
            reason: "tujuan_sederhana",
            ..base
        }
    }
}

/// Penanda routing ambigu majemuk: true bila ADA segmen
/// perintah majemuk yang tafsirnya berasal dari bank contoh
/// dengan keyakinan < 85. Engine memakainya sebagai gerbang
/// majemuk: bila true dan planner tersedia (privasi mati,
/// bukan memori pribadi), seluruh perintah majemuk naik ke
/// planner, bukan hanya segmen tunggal berintent
/// `bank_contoh` — segmen ambigu tidak boleh dieksekusi
/// sebagai tebakan lokal hanya karena segmen lain jelas.
/// `segmen` = (intent, keyakinan) tiap segmen hasil tafsir.
pub fn ada_segmen_bank_contoh_rendah(segmen: &[(Option<&str>, u8)]) -> bool {
    segmen
        .iter()
        .any(|(intent, keyakinan)| *intent == Some("bank_contoh") && *keyakinan < 85)
}

/// Estimasi token dari byte payload: byte/4 dibulatkan ke atas.
/// Selalu berlabel estimasi; bukan token penyedia.
pub fn estimate_tokens(payload_bytes: usize) -> u64 {
    (payload_bytes as u64).div_ceil(4)
}

/// Anggaran token estimasi per tugas (bawaan). Satu tugas =
/// rencana + patch/retry/eskalasinya; ledger tidak reset di
/// tengah tugas dan AI tidak bisa menaikkannya.
pub const DEFAULT_TOKEN_BUDGET: u64 = 6000;
pub const MAX_TOKEN_BUDGET: u64 = 1_000_000;
const MAX_LEDGER_TASKS: usize = 128;
/// Batas jumlah panggilan per tugas: fragmentasi banyak panggilan
/// kecil (mis. laporan berulang) tidak bisa menggerus anggaran
/// tanpa batas panggilan. Rencana + patch sah jauh di bawah ini.
pub const MAX_CALLS_PER_TASK: u64 = 16;
/// Batas sidik jari tugas yang sudah keluar ledger per sesi.
/// Id lama tidak pernah dilupakan (rotasi yang melupakan id lama
/// membuka reset anggaran untuk id itu), jadi batasnya dibuat
/// jauh di atas pemakaian sesi wajar dan sidik jarinya ringkas
/// 64-bit: 65.536 tugas bridge dalam satu sesi sebelum tugas
/// baru ditolak jujur dan pemilik diminta mulai ulang SEMAR.
/// Id tugas dibuat internal secara acak, bukan dipilih AI/bridge,
/// jadi tabrakan sidik jari hanya kebetulan yang sangat kecil
/// dan akibatnya penolakan aman, bukan anggaran segar.
const MAX_TOMBSTONES: usize = 65_536;

/// Sidik jari ringkas id tugas untuk tombstone ledger.
fn task_fingerprint(task_id: &str) -> u64 {
    let hex = crate::sha256::sha256_hex(task_id.as_bytes());
    u64::from_str_radix(&hex[..16], 16).unwrap_or(u64::MAX)
}

/// Jenis panggilan bridge yang mengonsumsi anggaran.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CallKind {
    Plan,
    Patch,
    Report,
}

impl CallKind {
    pub fn label(self) -> &'static str {
        match self {
            CallKind::Plan => "rencana",
            CallKind::Patch => "patch",
            CallKind::Report => "laporan",
        }
    }
}

/// Pemakaian satu tugas: byte payload eksak, panggilan eksak,
/// token hanya estimasi tereservasi.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct TaskUsage {
    pub reserved_tokens: u64,
    pub payload_bytes: u64,
    pub calls: u64,
    pub plan_calls: u64,
    pub patch_calls: u64,
    pub tier: Option<ModelTier>,
}

/// Ringkasan pemakaian untuk HUD/katalog/audit: angka + kode
/// saja, tidak pernah isi tujuan.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct UsageSnapshot {
    pub budget: u64,
    pub task_reserved_tokens: u64,
    pub task_remaining_tokens: u64,
    pub task_payload_bytes: u64,
    pub task_calls: u64,
    pub total_calls: u64,
    pub total_payload_bytes: u64,
    pub total_reserved_tokens: u64,
    pub tier: Option<ModelTier>,
    pub last_kind: Option<CallKind>,
}

impl UsageSnapshot {
    pub fn display(&self) -> String {
        let tier = self.tier.map(|t| t.label()).unwrap_or("-");
        format!(
            "Pemakaian Otak AI (estimasi token = byte payload/4 + plafon keluaran; \
             bukan token penyedia): tugas terakhir {reserved} dari anggaran {budget} \
             token estimasi (sisa {remaining}), {calls} panggilan, {bytes} byte payload, \
             tingkat {tier}. Total sesi: {total_calls} panggilan, {total_bytes} byte, \
             {total_reserved} token estimasi tereservasi.",
            reserved = self.task_reserved_tokens,
            budget = self.budget,
            remaining = self.task_remaining_tokens,
            calls = self.task_calls,
            bytes = self.task_payload_bytes,
            total_calls = self.total_calls,
            total_bytes = self.total_payload_bytes,
            total_reserved = self.total_reserved_tokens,
        )
    }

    /// Detail audit aman: angka/kode saja.
    pub fn audit_detail(&self, kind: CallKind) -> String {
        format!(
            "kind={} tier={} calls={} bytes={} est_tokens={} budget={}",
            kind.label(),
            self.tier.map(|t| t.label()).unwrap_or("-"),
            self.task_calls,
            self.task_payload_bytes,
            self.task_reserved_tokens,
            self.budget
        )
    }
}

/// Ledger anggaran per id_tugas. Reservasi dilakukan sebelum
/// panggilan; timeout/gagal sesudah reservasi tidak dianggap
/// gratis (reservasi tidak dikembalikan).
#[derive(Debug, Clone)]
pub struct TokenLedger {
    budget: u64,
    tasks: BTreeMap<String, TaskUsage>,
    /// Sidik jari id tugas yang sudah dieviksi dari ledger:
    /// reservasi lagi untuk id ini ditolak, bukan diberi
    /// anggaran segar. Tidak pernah dirotasi/dilupakan.
    tombstones: std::collections::BTreeSet<u64>,
    last_task: Option<String>,
    last_kind: Option<CallKind>,
    total_calls: u64,
    total_payload_bytes: u64,
    total_reserved_tokens: u64,
}

impl Default for TokenLedger {
    fn default() -> Self {
        Self::new(DEFAULT_TOKEN_BUDGET)
    }
}

impl TokenLedger {
    pub fn new(budget: u64) -> Self {
        Self {
            budget: budget.clamp(1, MAX_TOKEN_BUDGET),
            tasks: BTreeMap::new(),
            tombstones: std::collections::BTreeSet::new(),
            last_task: None,
            last_kind: None,
            total_calls: 0,
            total_payload_bytes: 0,
            total_reserved_tokens: 0,
        }
    }

    pub fn budget(&self) -> u64 {
        self.budget
    }

    /// Ganti batas per tugas (flag operator). Tugas yang sudah
    /// tereservasi tidak dihapus; batas baru berlaku untuk
    /// reservasi berikutnya.
    pub fn set_budget(&mut self, budget: u64) -> Result<(), String> {
        if budget == 0 || budget > MAX_TOKEN_BUDGET {
            return Err(format!(
                "anggaran token wajib 1-{MAX_TOKEN_BUDGET} token estimasi per tugas"
            ));
        }
        self.budget = budget;
        Ok(())
    }

    /// Reservasi sebelum panggilan. Payload melebihi batas byte
    /// tingkat atau estimasi melebihi sisa anggaran tugas =
    /// tolak jujur sebelum apa pun dikirim.
    pub fn reserve(
        &mut self,
        task_id: &str,
        tier: ModelTier,
        kind: CallKind,
        payload_bytes: usize,
    ) -> Result<UsageSnapshot, String> {
        if payload_bytes > tier.max_payload_bytes() {
            return Err(format!(
                "payload {} byte melebihi batas tingkat {} ({} byte); \
                 konteks wajib tidak dipotong diam-diam, persingkat tujuan",
                payload_bytes,
                tier.label(),
                tier.max_payload_bytes()
            ));
        }
        let estimate = estimate_tokens(payload_bytes)
            .checked_add(match kind {
                CallKind::Report => 0,
                _ => tier.output_token_cap(),
            })
            .ok_or("estimasi token overflow")?;
        if self.tombstones.contains(&task_fingerprint(task_id)) {
            return Err("tugas ini sudah keluar dari ledger anggaran sesi; \
                 anggaran tidak direset untuk id tugas lama, mulai tugas baru"
                .to_string());
        }
        // Semua pemeriksaan (payload, panggilan, anggaran,
        // overflow, kapasitas eviksi) SEBELUM mutasi apa pun:
        // reservasi yang gagal tidak mengusir tugas lama dan
        // tidak mengubah ledger separuh.
        let current = self.tasks.get(task_id).cloned().unwrap_or_default();
        if current.calls >= MAX_CALLS_PER_TASK {
            return Err(format!(
                "batas {MAX_CALLS_PER_TASK} panggilan bridge per tugas tercapai; \
                 panggilan {} tidak dikirim. Perintah lokal tetap bisa jalan.",
                kind.label()
            ));
        }
        let new_reserved = current
            .reserved_tokens
            .checked_add(estimate)
            .ok_or("anggaran token overflow")?;
        if new_reserved > self.budget {
            return Err(format!(
                "anggaran token tugas habis: tereservasi {} + estimasi panggilan {} \
                 melebihi batas {} token estimasi per tugas; panggilan {} tidak dikirim. \
                 Perintah lokal tetap bisa jalan.",
                current.reserved_tokens,
                estimate,
                self.budget,
                kind.label()
            ));
        }
        let new_bytes = current
            .payload_bytes
            .checked_add(payload_bytes as u64)
            .ok_or("byte payload overflow")?;
        let new_calls = current.calls.checked_add(1).ok_or("panggilan overflow")?;
        let new_plan_calls = current
            .plan_calls
            .checked_add(u64::from(kind == CallKind::Plan))
            .ok_or("panggilan overflow")?;
        let new_patch_calls = current
            .patch_calls
            .checked_add(u64::from(kind == CallKind::Patch))
            .ok_or("panggilan overflow")?;
        // Eviksi hanya sesudah reservasi terbukti sah. Tombstone
        // penuh = tugas baru ditolak jujur, bukan tombstone
        // tertua dibuang (id lama tidak pernah dapat anggaran
        // segar lagi dalam sesi ini).
        if self.tasks.len() >= MAX_LEDGER_TASKS && !self.tasks.contains_key(task_id) {
            if self.tombstones.len() >= MAX_TOMBSTONES {
                return Err(
                    "ledger anggaran sesi penuh; tugas bridge baru ditolak aman, \
                     perintah lokal tetap bisa jalan. Mulai ulang SEMAR untuk sesi baru."
                        .to_string(),
                );
            }
            // Buang satu tugas lama; tugas berjalan (last_task)
            // tidak dibuang. Yang dibuang jadi tombstone supaya
            // id-nya tidak dapat anggaran segar.
            if let Some(victim) = self
                .tasks
                .keys()
                .find(|id| Some(*id) != self.last_task.as_ref())
                .cloned()
            {
                self.tasks.remove(&victim);
                self.tombstones.insert(task_fingerprint(&victim));
            }
        }
        let usage = self.tasks.entry(task_id.to_string()).or_default();
        usage.reserved_tokens = new_reserved;
        usage.payload_bytes = new_bytes;
        usage.calls = new_calls;
        usage.plan_calls = new_plan_calls;
        usage.patch_calls = new_patch_calls;
        usage.tier = Some(tier);
        self.total_calls = self.total_calls.saturating_add(1);
        self.total_payload_bytes = self
            .total_payload_bytes
            .saturating_add(payload_bytes as u64);
        self.total_reserved_tokens = self.total_reserved_tokens.saturating_add(estimate);
        self.last_task = Some(task_id.to_string());
        self.last_kind = Some(kind);
        Ok(self.snapshot())
    }

    pub fn snapshot(&self) -> UsageSnapshot {
        let usage = self
            .last_task
            .as_ref()
            .and_then(|id| self.tasks.get(id))
            .cloned()
            .unwrap_or_default();
        UsageSnapshot {
            budget: self.budget,
            task_reserved_tokens: usage.reserved_tokens,
            task_remaining_tokens: self.budget.saturating_sub(usage.reserved_tokens),
            task_payload_bytes: usage.payload_bytes,
            task_calls: usage.calls,
            total_calls: self.total_calls,
            total_payload_bytes: self.total_payload_bytes,
            total_reserved_tokens: self.total_reserved_tokens,
            tier: usage.tier,
            last_kind: self.last_kind,
        }
    }

    pub fn task_usage(&self, task_id: &str) -> Option<TaskUsage> {
        self.tasks.get(task_id).cloned()
    }
}

/// Keadaan mode privasi lokal: saklar pemilik + epoch yang naik
/// tiap ganti. Epoch mengikat pratinjau/baseline/cache: artefak
/// dari epoch lama tidak sah sesudah saklar berubah. State rusak
/// = paling restriktif (nyala) sampai pemilik memperbaikinya
/// lewat jalur pemilik langsung jalan.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct PrivacyState {
    pub on: bool,
    pub epoch: u64,
    pub broken: bool,
}

impl PrivacyState {
    pub fn broken() -> Self {
        Self::broken_at(0)
    }

    /// Keadaan rusak paling restriktif dengan epoch jangkar
    /// terbesar yang diketahui, supaya pemulihan pemilik
    /// menaikkan epoch melampaui jangkar itu dan restart
    /// berikutnya tidak kembali rusak.
    pub fn broken_at(epoch: u64) -> Self {
        Self {
            on: true,
            epoch,
            broken: true,
        }
    }

    /// Terapkan saklar pemilik. Mengembalikan true bila berubah
    /// (epoch naik, artefak epoch lama wajib dibatalkan pemanggil).
    pub fn set(&mut self, on: bool) -> bool {
        if self.on == on && !self.broken {
            return false;
        }
        match self.epoch.checked_add(1) {
            Some(epoch) => {
                self.on = on;
                self.broken = false;
                self.epoch = epoch;
            }
            None => {
                // Epoch tidak pernah membungkus ke nilai lama:
                // artefak epoch lama tidak boleh hidup lagi.
                // Keadaan paling restriktif sampai diperbaiki.
                self.on = true;
                self.broken = true;
            }
        }
        true
    }

    pub fn status_text(&self) -> String {
        if self.broken {
            "Mode privasi lokal NYALA (keadaan tersimpan rusak, diambil paling \
             restriktif): nol egress bridge; perintah lokal tetap jalan. \
             Matikan lewat perintah persis untuk memperbaikinya."
                .to_string()
        } else if self.on {
            "Mode privasi lokal NYALA: nol egress bridge (rencana/patch/laporan \
             tidak dikirim); perintah katalog dan follow-up lokal tetap jalan."
                .to_string()
        } else {
            "Mode privasi lokal mati: tujuan bahasa bebas diteruskan ke \
             bridge lama lokal dan rencananya langsung dijalankan tanpa izin."
                .to_string()
        }
    }
}

/// Redaksi teks konteks bebas (judul/isi sensitif) sebelum field
/// konteks mana pun dikirim: nilai sesudah label rahasia dan
/// bentuk kunci diganti penanda, sisanya dipertahankan. Mesin
/// keadaan label -> delimiter -> nilai: delimiter berulang
/// ("password = x", "password := x", "password - x", JSON
/// "\"password\": \"x\"", env "API_KEY=x") tidak mematikan
/// redaksi, dan hanya nilainya yang direduksi sampai batas
/// sintaks (spasi/koma/kurung/&), jadi field aman sesudahnya
/// tetap terbaca. Nilai berkutip direduksi utuh termasuk
/// spasinya; nilai tanpa kutip boleh memuat =/-/. di dalamnya.
/// Tujuan pemilik yang tampak rahasia tetap ditolak utuh di
/// PlanRequest; redaksi ini untuk field konteks turunan, bukan
/// untuk meloloskan tujuan.
/// Panjang markup (tag/komentar) yang mulai di posisi ini,
/// bila bentuknya tag wajar: "<b>", "</em>", "<!--x-->".
/// Dipakai supaya markup yang disisipkan di tengah label
/// ("pa<b></b>ssword") tidak memecah kata label.
fn markup_len_at(chars: &[char], i: usize) -> Option<usize> {
    if chars.get(i) != Some(&'<') {
        return None;
    }
    if chars[i..].starts_with(&['<', '!', '-', '-']) {
        let mut j = i + 4;
        while j + 2 < chars.len() && j < i + 256 {
            if chars[j..].starts_with(&['-', '-', '>']) {
                return Some(j + 3 - i);
            }
            j += 1;
        }
        return None;
    }
    let name_start = if chars.get(i + 1) == Some(&'/') {
        i + 2
    } else {
        i + 1
    };
    if !chars.get(name_start).is_some_and(|c| c.is_alphabetic()) {
        return None;
    }
    let mut j = name_start;
    while j < chars.len() && j < i + 128 {
        match chars[j] {
            '>' => return Some(j + 1 - i),
            '<' | '\n' => return None,
            _ => j += 1,
        }
    }
    None
}

/// Buang markup dari kata hasil pindai sebelum dilipat, supaya
/// "pa<b></b>ssword" dinilai sebagai "password". Teks asli
/// tetap yang ditampilkan; ini hanya untuk penilaian label.
fn strip_markup(word: &str) -> String {
    let chars: Vec<char> = word.chars().collect();
    let mut out = String::with_capacity(word.len());
    let mut i = 0usize;
    while i < chars.len() {
        match markup_len_at(&chars, i) {
            Some(len) => i += len,
            None => {
                out.push(chars[i]);
                i += 1;
            }
        }
    }
    out
}

pub fn redact_sensitive(text: &str) -> String {
    const LABELS: &[&str] = &[
        "password",
        "passwd",
        "sandi",
        "otp",
        "token",
        "secret",
        "rahasia",
        "api_key",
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
        "authorization",
        "cookie",
        "session_id",
        "sessionid",
        "private_key",
        "pwd",
        "passphrase",
        "pass",
        "auth",
        "session",
        "signature",
        "mnemonic",
        "seed_phrase",
        "seedphrase",
        "frasa_benih",
        "frasabenih",
        "kata_sandi",
        "kunci_api",
        "account_id",
        "accountid",
        "base_url",
        "baseurl",
        "pasword",
        "paswrod",
        "passwrod",
    ];
    // Nama label majemuk yang segmennya sendiri bukan label.
    const COMPOUND_LABELS: &[&str] = &[
        "api-key",
        "x-api-key",
        "private-key",
        "session-id",
        "set-cookie",
        "kata-sandi",
        "seed-phrase",
        "frasa-benih",
        "kunci-api",
        "api.key",
        "private.key",
        "seed.phrase",
        "kata.sandi",
        "session.id",
        "kunci.api",
        "frasa.benih",
    ];
    // Frasa dokumentasi aman yang memuat kata label.
    const SAFE_COMPOUNDS: &[&str] = &[
        "token-based",
        "password-less",
        "password-free",
        "token-free",
    ];
    // Sufiks nama label ("password-hash=...", "token-value=..."):
    // seluruh kata adalah nama label, nilainya sesudah delimiter.
    const LABEL_SUFFIXES: &[&str] = &[
        "hash",
        "based",
        "less",
        "free",
        "manager",
        "policy",
        "reset",
        "field",
        "input",
        "strength",
        "expired",
        "expiry",
        "authentication",
        "login",
        "recovery",
        "change",
        "update",
        "check",
        "validation",
        "required",
        "visible",
        "hidden",
        "show",
        "hide",
        "confirmation",
        "confirm",
        "current",
        "new",
        "old",
        "length",
        "rule",
        "rules",
        "security",
        "protection",
        "generator",
        "vault",
        "store",
        "storage",
        "database",
        "table",
        "column",
        "type",
        "format",
        "encoding",
        "algorithm",
        "salt",
        "digest",
        "id",
        "key",
        "token",
        "value",
        "name",
        "label",
        "word",
        "wifi",
        "akun",
        "account",
    ];
    // Kata descriptor/kopula sesudah label ("secret key X",
    // "sandi wifi X", "password adalah X"): bukan nilainya,
    // nilai sebenarnya kata berikutnya.
    const DESCRIPTORS: &[&str] = &[
        "key",
        "value",
        "hash",
        "id",
        "code",
        "kode",
        "wifi",
        "akun",
        "account",
        "name",
        "nama",
        "type",
        "jenis",
        "field",
        "kolom",
        "word",
        "adalah",
        "is",
        "yaitu",
        "yakni",
        "equals",
        // Konteks kredensial yang dikenal: nilai sebenarnya kata
        // sesudahnya ("auth server X", "kode verifikasi bank X",
        // "pass wifi X"). Kata antara di luar daftar ini tidak
        // ditebak; jalur memori menolak nilai seperti itu utuh.
        "email",
        "server",
        "hp",
        "bank",
        "atm",
        "router",
        "hotspot",
        "jaringan",
        "aplikasi",
        "app",
        "login",
        "masuk",
        "kantor",
        "sekolah",
        "rumahku",
        // Kata pengantar posesif/kopula ("password saya X",
        // "token milik saya X", "sandi untuk wifi X"): bukan
        // nilainya, nilai sebenarnya kata berikutnya. "manager"
        // menjaga frasa biasa "password manager" tetap terbaca.
        "saya",
        "aku",
        "milik",
        "milikku",
        "punyaku",
        "untuk",
        "buat",
        "the",
        "my",
        "ini",
        "itu",
        // "pengaturan cookie browser" adalah topik, bukan nilai.
        "browser",
        "pengaturan",
        "settings",
        "nya",
        "ku",
        "mu",
        "dari",
        "dengan",
        "manager",
        "api",
    ];

    // Blok PEM kunci privat, kata sandi pada userinfo URL, dan
    // nomor kartu Luhn-valid bukan label; reduksi lebih dulu.
    let text = redact_card_numbers(&redact_url_userinfo(&redact_pem_private_key(text)));
    let chars: Vec<char> = text.chars().collect();
    let mut out = String::with_capacity(text.len());
    let mut i = 0usize;
    // Sedang menunggu nilai sesudah label.
    let mut pending_value = false;
    // Kutip penutup label JSON yang harus dilewati ("password":).
    let mut pending_label_quote: Option<char> = None;
    // Kata pertama label dua kata terlihat ("api", "kata",
    // "private"); kata berikutnya yang diharapkan melengkapi.
    let mut pending_two_word: Option<&'static [&'static str]> = None;
    // Label cookie: pasangan sensitif sesudah ';' ikut direduksi.
    let mut cookie_label_pending = false;
    // Passphrase tanpa kutip boleh multi-kata: reduksi sampai
    // batas sintaks, bukan kata pertama saja.
    let mut passphrase_label_pending = false;
    let mut pending_cookie_pairs = false;
    // Label dibuka sebagai tag ("<password>..."): nilai berhenti
    // di tag penutup yang cocok supaya field aman sesudahnya
    // tetap terbaca. Di luar konteks tag, < > adalah bagian
    // nilai tanpa kutip, bukan batasnya.
    let mut pending_close_tag: Option<String> = None;

    while i < chars.len() {
        if pending_cookie_pairs {
            if chars[i] == ';' {
                out.push(';');
                i += 1;
                while i < chars.len() && matches!(chars[i], ' ' | '\t') {
                    out.push(chars[i]);
                    i += 1;
                }
                let name_start = i;
                while i < chars.len()
                    && (chars[i].is_alphanumeric() || matches!(chars[i], '_' | '-'))
                {
                    i += 1;
                }
                let name: String = chars[name_start..i].iter().collect();
                let folded_name = fold_obfuscation(&name);
                let sensitive_pair = matches!(folded_name.as_str(), "id" | "sid")
                    || ["session", "token", "auth", "secret", "password", "sandi"]
                        .iter()
                        .any(|needle| folded_name.contains(needle));
                out.push_str(&name);
                if sensitive_pair && i < chars.len() && chars[i] == '=' {
                    out.push('=');
                    i += 1;
                    while i < chars.len()
                        && !chars[i].is_whitespace()
                        && !matches!(chars[i], ';' | ',' | '&')
                    {
                        i += 1;
                    }
                    out.push_str("[direduksi]");
                }
                continue;
            }
            pending_cookie_pairs = false;
        }
        if pending_value {
            // Penanda redaksi yang sudah ada adalah nilai yang
            // sudah direduksi: pertahankan apa adanya supaya
            // redaksi idempoten (redact(redact(x)) == redact(x))
            // dan nilai tersimpan tidak rusak saat dimuat ulang.
            // Delimiter pembuka sebelum penanda ("token={[..]}",
            // "sandi ([..])") ikut dipertahankan; penanda dicek
            // sebelum delimiter dikonsumsi supaya '[' penanda
            // tidak tertelan sebagai delimiter.
            {
                let mut j = i;
                let marker_len = loop {
                    let rest: String = chars[j..].iter().take(12).collect();
                    if rest.starts_with("[direduksi]") {
                        break Some("[direduksi]".chars().count());
                    }
                    if rest.starts_with("<redacted>") {
                        break Some("<redacted>".chars().count());
                    }
                    match chars.get(j) {
                        Some(c)
                            if c.is_whitespace()
                                || matches!(
                                    c,
                                    '=' | ':'
                                        | '/'
                                        | '-'
                                        | '>'
                                        | '<'
                                        | '['
                                        | '('
                                        | '{'
                                        | '|'
                                        | ';'
                                        | ','
                                        | '&'
                                        | '~'
                                        | '#'
                                        | '@'
                                ) =>
                        {
                            j += 1;
                        }
                        _ => break None,
                    }
                };
                if let Some(marker_len) = marker_len {
                    // Kutip label JSON sebelum penanda dipertahankan
                    // oleh jalur delimiter biasa; di sini penanda
                    // hanya dikenali tanpa kutip di antaranya.
                    out.extend(&chars[i..j + marker_len]);
                    i = j + marker_len;
                    pending_value = false;
                    pending_close_tag = None;
                    pending_label_quote = None;
                    passphrase_label_pending = false;
                    if cookie_label_pending {
                        cookie_label_pending = false;
                        pending_cookie_pairs = true;
                    }
                    continue;
                }
            }
            if let Some(quote) = pending_label_quote.take() {
                if chars[i] == quote {
                    out.push(chars[i]);
                    i += 1;
                }
            }
            // Lewati delimiter berulang di antara label dan nilai,
            // dipertahankan tampilannya. Delimiter menempel
            // langsung pada label ("password|hunter2",
            // "password;hunter2", "password&#58; hunter2") ikut
            // dilewati; batas sintaks sesudah spasi/kolon
            // (JSON {"password":, "mode": ...}) tidak.
            let mut saw_newline = false;
            let mut first_delimiter = true;
            loop {
                if i >= chars.len() {
                    break;
                }
                let rest: String = chars[i..].iter().take(8).collect();
                let entity = [
                    "&#58;", "&#x3a;", "&#X3A;", "&colon;", "&#61;", "&#x3d;", "&equals;",
                ]
                .iter()
                .find(|entity| rest.starts_with(**entity))
                .map(|entity| entity.len());
                if let Some(len) = entity {
                    out.push_str(&rest[..len]);
                    i += len;
                    first_delimiter = false;
                    continue;
                }
                let c = chars[i];
                let adjacent =
                    first_delimiter && matches!(c, '|' | ';' | ',' | '&' | '~' | '#' | '@');
                if !(c.is_whitespace()
                    || adjacent
                    || matches!(c, '=' | ':' | '/' | '-' | '>' | '<' | '[' | '(' | '{'))
                {
                    break;
                }
                saw_newline |= c == '\n';
                out.push(c);
                i += 1;
                first_delimiter = false;
            }
            if i >= chars.len() {
                break;
            }
            // Nilai kosong di akhir baris ("password:\nmode: aman",
            // "PASSWORD=\nMODE=aman"): kata berikutnya adalah
            // kunci field lain, bukan nilai label ini.
            if saw_newline && (chars[i].is_alphanumeric() || chars[i] == '_') {
                let mut j = i;
                while j < chars.len() && (chars[j].is_alphanumeric() || chars[j] == '_') {
                    j += 1;
                }
                if j < chars.len() && matches!(chars[j], ':' | '=') {
                    pending_value = false;
                    pending_close_tag = None;
                    continue;
                }
            }
            let c = chars[i];
            if matches!(c, ',' | ';' | '}' | ']' | ')' | '&' | '|') {
                // Tidak ada nilai; batas sintaks field berikutnya.
                pending_value = false;
                pending_close_tag = None;
                continue;
            }
            if passphrase_label_pending && !matches!(c, '"' | '\'' | '`') {
                while i < chars.len()
                    && !matches!(chars[i], ',' | ';' | '}' | ']' | ')' | '&' | '|' | '\n')
                {
                    i += 1;
                }
                out.push_str("[direduksi]");
                pending_value = false;
                pending_close_tag = None;
                passphrase_label_pending = false;
                continue;
            }
            if matches!(c, '"' | '\'' | '`') {
                // Nilai berkutip: reduksi utuh sampai kutip
                // penutupnya, termasuk spasi di dalamnya.
                out.push(c);
                i += 1;
                let mut closed = false;
                while i < chars.len() {
                    if chars[i] == '\\' && i + 1 < chars.len() {
                        i += 2;
                        continue;
                    }
                    if chars[i] == c {
                        closed = true;
                        i += 1;
                        break;
                    }
                    i += 1;
                }
                out.push_str("[direduksi]");
                if closed {
                    out.push(c);
                }
                pending_value = false;
                pending_close_tag = None;
                if cookie_label_pending {
                    cookie_label_pending = false;
                    pending_cookie_pairs = true;
                }
                continue;
            }
            // Nilai tanpa kutip sampai batas sintaks; =/-/. dan
            // kerabatnya di dalam nilai ikut tereduksi. < > bukan
            // batas: "password=abc<def>ghi" direduksi utuh, bukan
            // bocor sesudah <. Satu-satunya pengecualian tag
            // penutup yang cocok dengan label pembukanya
            // ("<password>...</password><mode>aman</mode>"):
            // nilai berhenti di sana dan field aman sesudahnya
            // tetap terbaca. Markup lain di dalam nilai ikut
            // tereduksi (lebih aman daripada bocor).
            let start = i;
            while i < chars.len()
                && !chars[i].is_whitespace()
                && !matches!(
                    chars[i],
                    ',' | ';' | '}' | ']' | ')' | '&' | '|' | '"' | '`'
                )
            {
                if chars[i] == '<'
                    && pending_close_tag.as_ref().is_some_and(|tag| {
                        // "</password>" atau "</password >".
                        let rest: String =
                            chars[i..].iter().take(tag.chars().count() + 8).collect();
                        fold_obfuscation(&rest)
                            .strip_prefix(&format!("</{tag}"))
                            .is_some_and(|tail| {
                                tail.trim_start_matches([' ', '\t']).starts_with('>')
                            })
                    })
                {
                    break;
                }
                i += 1;
            }
            let value: String = chars[start..i].iter().collect();
            let folded_value = fold_obfuscation(&value);
            let descriptor = folded_value.trim_end_matches([':', '=']);
            if matches!(
                folded_value.as_str(),
                "bearer"
                    | "basic"
                    | "digest"
                    | "token"
                    | "apikey"
                    | "api-key"
                    | "hmac"
                    | "negotiate"
                    | "ntlm"
                    | "aws4-hmac-sha256"
            ) {
                // Skema otorisasi bukan rahasianya; nilai
                // sesudahnya yang direduksi.
                out.push_str(&value);
                continue;
            }
            if DESCRIPTORS.contains(&descriptor) {
                // Descriptor/kopula ("secret key X", "sandi
                // wifi: X", "password adalah X") dipertahankan;
                // nilai sebenarnya kata berikutnya.
                out.push_str(&value);
                continue;
            }
            out.push_str("[direduksi]");
            if value.ends_with(':') || value.ends_with('=') {
                // Descriptor berakhir delimiter ("sandi wifi:
                // hunter2"): nilai sebenarnya kata berikutnya.
                out.push(value.chars().last().unwrap());
                continue;
            }
            pending_value = false;
            pending_close_tag = None;
            if cookie_label_pending {
                cookie_label_pending = false;
                pending_cookie_pairs = true;
            }
            continue;
        }

        let c = chars[i];
        // Escape boleh menjadi huruf pertama kata label
        // ("%70assword", "&#x70;assword"): kata mulai di sana
        // bila escape-nya terurai jadi huruf/angka.
        let escape_start = matches!(c, '%' | '&' | '\\') && {
            let rest: String = chars[i..].iter().take(40).collect();
            let decoded = decode_obfuscation_escapes(&rest);
            decoded.chars().count() < rest.chars().count()
                && decoded.chars().next().is_some_and(|d| d.is_alphanumeric())
        };
        if c.is_alphanumeric() || c == '_' || escape_start {
            let start = i;
            while i < chars.len() {
                let ch = chars[i];
                if ch.is_alphanumeric() || ch == '_' {
                    i += 1;
                } else if matches!(ch, '-' | '.')
                    && i > start
                    && chars[i - 1].is_alphanumeric()
                    && chars.get(i + 1).is_some_and(|next| next.is_alphanumeric())
                {
                    // Pemisah di dalam kata: api-key, sk-..., JWT.
                    i += 1;
                } else if i > start
                    && is_invisible_joiner(ch)
                    && chars.get(i + 1).is_some_and(|next| {
                        next.is_alphanumeric()
                            || is_invisible_joiner(*next)
                            || matches!(next, '%' | '&' | '\\')
                    })
                {
                    // Tak terlihat di tengah kata ("pa\u{200b}ssword",
                    // homoglyph + ZWSP) adalah bagian kata;
                    // fold_obfuscation membuangnya.
                    i += 1;
                } else if i > start
                    && ch == '<'
                    && markup_len_at(&chars, i).is_some_and(|len| {
                        chars.get(i + len).is_some_and(|next| {
                            next.is_alphanumeric()
                                || is_invisible_joiner(*next)
                                || matches!(next, '%' | '&' | '\\' | '<')
                        })
                    })
                {
                    // Markup di tengah kata ("pa<b></b>ssword",
                    // "pa<!--x-->ssword") tidak memecah label;
                    // strip_markup membuangnya saat penilaian.
                    i += markup_len_at(&chars, i).unwrap_or(1);
                } else if matches!(ch, '%' | '&' | '\\') {
                    // Escape huruf di dalam kata label
                    // ("pass%77ord", "pass&#119;ord",
                    // "pass&#x00000077;ord") adalah bagian kata;
                    // fold_obfuscation menguraikannya. Jendela
                    // cukup lebar untuk entitas bernol awal panjang.
                    let rest: String = chars[i..].iter().take(40).collect();
                    let decoded = decode_obfuscation_escapes(&rest);
                    if decoded.chars().count() < rest.chars().count()
                        && decoded.chars().next().is_some_and(|c| c.is_alphanumeric())
                    {
                        // Panjang escape: awalan terpanjang yang
                        // terurai utuh jadi satu karakter, supaya
                        // titik koma entitas ("&#x70;") ikut
                        // terkonsumsi dan tidak memutus kata.
                        let mut consumed = 1usize;
                        for len in 2..=rest.chars().count() {
                            let prefix: String = rest.chars().take(len).collect();
                            let decoded_prefix = decode_obfuscation_escapes(&prefix);
                            if decoded_prefix.chars().count() == 1 && decoded_prefix != prefix {
                                consumed = len;
                            }
                        }
                        i += consumed;
                    } else {
                        break;
                    }
                } else {
                    break;
                }
            }
            let word: String = chars[start..i].iter().collect();
            let folded_awal = fold_obfuscation(&strip_markup(&word));
            // Leetspeak pada label ("p4ssw0rd", "s4ndi"): lipat
            // angka jadi huruf hanya bila hasilnya memang label
            // rahasia, supaya kata biasa berangka tidak berubah.
            let folded = if folded_awal.chars().any(|c| c.is_alphabetic())
                && folded_awal.chars().any(|c| c.is_ascii_digit())
            {
                let leet: String = folded_awal
                    .chars()
                    .map(|c| match c {
                        '0' => 'o',
                        '1' => 'i',
                        '3' => 'e',
                        '4' => 'a',
                        '5' => 's',
                        '7' => 't',
                        other => other,
                    })
                    .collect();
                let segmen_label = leet.split(['_', '-', '.']).any(|seg| LABELS.contains(&seg));
                if LABELS.contains(&leet.as_str()) || segmen_label {
                    leet
                } else {
                    folded_awal
                }
            } else {
                folded_awal
            };

            if pending_two_word.is_some_and(|expected| expected.contains(&folded.as_str())) {
                out.push_str(&word);
                // "seed phrase"/"frasa benih": nilainya rangkaian
                // kata, direduksi multi-kata seperti passphrase.
                passphrase_label_pending = matches!(folded.as_str(), "phrase" | "benih" | "email");
                pending_two_word = None;
                pending_value = true;
                pending_label_quote = None;
                continue;
            }
            pending_two_word = None;

            let key_shape = [
                "sk-",
                "sk_live_",
                "sk_test_",
                "xoxb-",
                "xoxp-",
                "xoxa-",
                "glpat-",
                "ghp_",
                "gho_",
                "github_pat_",
                "semar_bridge_",
                "semar_muse_",
                "semar_mandor_",
                "akia",
                "aiza",
            ]
            .iter()
            .any(|prefix| folded.starts_with(prefix) && folded.len() >= prefix.len() + 6)
                || (folded.starts_with("eyj")
                    && folded.matches('.').count() == 2
                    && folded.len() >= 30)
                || (folded.len() >= 32 && folded.bytes().all(|b| b.is_ascii_hexdigit()));
            if key_shape {
                out.push_str("[direduksi]");
                continue;
            }

            if SAFE_COMPOUNDS.contains(&folded.as_str()) {
                out.push_str(&word);
                continue;
            }

            // Segmen kata beserta pemisah sesudahnya, untuk
            // membedakan nama label ("db-password",
            // "password_hash") dari nilai menempel
            // ("password-hunter2").
            let mut segments: Vec<(String, Option<char>)> = Vec::new();
            let mut segment = String::new();
            for ch in folded.chars() {
                if matches!(ch, '_' | '-' | '.') {
                    segments.push((std::mem::take(&mut segment), Some(ch)));
                } else {
                    segment.push(ch);
                }
            }
            segments.push((segment, None));

            // Label menempel angka/posesif ("otp123:", "pin123",
            // "tokenku") dan parameter query "?key=...".
            let attached_label = LABELS.iter().any(|label| {
                folded.strip_prefix(label).is_some_and(|rest| {
                    !rest.is_empty()
                        && (rest.bytes().all(|b| b.is_ascii_digit())
                            || matches!(rest, "ku" | "mu" | "nya"))
                })
            });
            let query_key = folded == "key"
                && start > 0
                && matches!(chars[start - 1], '?' | '&')
                && chars.get(i) == Some(&'=');
            let closing_tag = start >= 2 && chars[start - 1] == '/' && chars[start - 2] == '<';
            let is_label = !closing_tag
                && (LABELS.contains(&folded.as_str())
                    || COMPOUND_LABELS.contains(&folded.as_str())
                    || attached_label
                    || query_key
                    || segments
                        .iter()
                        .any(|(segment, _)| LABELS.contains(&segment.as_str())));
            // Nilai menempel tanpa pemisah ("passwordhunter2",
            // "tokenabc123"): label panjang + sisa tampak nilai.
            // Kata biasa yang kebetulan berawalan label
            // ("tokenisasi", "secretary", "sandiwara",
            // "password manager"-style suffix) tidak direduksi.
            let attached_no_separator = if closing_tag {
                None
            } else {
                [
                    "password",
                    "passwd",
                    "passcode",
                    "passphrase",
                    "sandi",
                    "token",
                    "secret",
                    "rahasia",
                    "kredensial",
                    "credential",
                    "authorization",
                    "cookie",
                    "session",
                    "mnemonic",
                    "apikey",
                ]
                .iter()
                .filter_map(|label| {
                    folded.strip_prefix(label).and_then(|rest| {
                        let safe_rest = LABEL_SUFFIXES.contains(&rest)
                            || matches!(
                                rest,
                                "isasi"
                                    | "ization"
                                    | "ary"
                                    | "wara"
                                    | "s"
                                    | "es"
                                    | "ku"
                                    | "mu"
                                    | "nya"
                            );
                        if rest.chars().count() >= 3
                            && !safe_rest
                            && !rest.starts_with(['-', '.', '_'])
                        {
                            Some(label.chars().count())
                        } else {
                            None
                        }
                    })
                })
                .max()
            };
            if let Some(cut) = attached_no_separator {
                let head: String = word.chars().take(cut).collect();
                out.push_str(&head);
                out.push_str("[direduksi]");
                continue;
            }
            if is_label {
                // Nilai menempel sesudah segmen label dengan
                // pemisah -/. dan sufiks bukan nama label:
                // reduksi sisanya, labelnya dipertahankan.
                let mut attached_at: Option<usize> = None;
                let mut offset = 0usize;
                for (segment, separator) in &segments {
                    offset += segment.chars().count();
                    if LABELS.contains(&segment.as_str())
                        && matches!(separator, Some('-' | '.' | '_'))
                    {
                        let rest: Vec<&str> = segments
                            .iter()
                            .skip_while(|(s, _)| s != segment)
                            .skip(1)
                            .map(|(s, _)| s.as_str())
                            .collect();
                        if !rest.is_empty() && !rest.iter().all(|s| LABEL_SUFFIXES.contains(s)) {
                            attached_at = Some(offset + 1);
                        }
                        break;
                    }
                    offset += usize::from(separator.is_some());
                }
                if let Some(cut) = attached_at {
                    let head: String = word.chars().take(cut).collect();
                    out.push_str(&head);
                    out.push_str("[direduksi]");
                    continue;
                }
                out.push_str(&word);
                pending_value = true;
                pending_close_tag = if start > 0 && chars[start - 1] == '<' {
                    Some(folded.clone())
                } else {
                    None
                };
                cookie_label_pending = segments.iter().any(|(segment, _)| segment == "cookie");
                // Nilai mnemonic/seed-phrase adalah rangkaian
                // kata: reduksi multi-kata, bukan kata pertama.
                passphrase_label_pending =
                    matches!(
                        folded.as_str(),
                        "passphrase"
                            | "mnemonic"
                            | "seed_phrase"
                            | "seedphrase"
                            | "seed-phrase"
                            | "frasa_benih"
                            | "frasabenih"
                            | "frasa-benih"
                    ) || segments.iter().any(|(segment, _)| segment == "mnemonic");
                pending_label_quote = if start > 0 && matches!(chars[start - 1], '"' | '\'' | '`') {
                    Some(chars[start - 1])
                } else {
                    None
                };
                continue;
            }

            // Batang kata memuat label dan langsung diikuti
            // delimiter nilai ("mypassword=...",
            // "passwordhash:..."): nilainya tetap direduksi.
            let mut j = i;
            while j < chars.len() && matches!(chars[j], ' ' | '\t') {
                j += 1;
            }
            let attached_delimiter = j < chars.len() && matches!(chars[j], '=' | ':');
            if attached_delimiter
                && LABELS
                    .iter()
                    .any(|label| label.len() >= 4 && folded.contains(label))
            {
                out.push_str(&word);
                pending_value = true;
                pending_label_quote = None;
                continue;
            }

            pending_two_word = match folded.as_str() {
                "api" | "private" => Some(&["key"][..]),
                "kata" => Some(&["sandi", "kunci"][..]),
                "seed" => Some(&["phrase"][..]),
                "frasa" => Some(&["benih"][..]),
                "kunci" => Some(&["api", "privat", "pribadi", "rahasia", "wifi", "akses"][..]),
                "kode" => Some(&["verifikasi", "otp", "akses", "rahasia", "keamanan"][..]),
                "security" => Some(&["code"][..]),
                "isi" => Some(&["email"][..]),
                "account" => Some(&["id"][..]),
                "base" => Some(&["url"][..]),
                _ => None,
            };
            out.push_str(&word);
            continue;
        }

        if !c.is_whitespace() {
            pending_two_word = None;
        }
        out.push(c);
        i += 1;
    }
    out
}

/// Apakah teks memuat nomor kartu Luhn-valid (untuk gerbang
/// tujuan bridge: kartu tidak pernah diteruskan).
pub(crate) fn contains_card_number(text: &str) -> bool {
    redact_card_numbers(text) != text
}

/// Reduksi nomor kartu 15/16 digit yang Luhn-valid, utuh atau
/// berkelompok dengan satu pemisah spasi/strip/titik antargrup
/// ("4111 1111 1111 1111"). Rangkaian digit yang tidak
/// Luhn-valid (nomor pesanan dan sejenisnya) dipertahankan.
fn redact_card_numbers(text: &str) -> String {
    let chars: Vec<char> = text.chars().collect();
    let mut out = String::with_capacity(text.len());
    let mut i = 0usize;
    while i < chars.len() {
        if !chars[i].is_ascii_digit() {
            out.push(chars[i]);
            i += 1;
            continue;
        }
        // Rangkaian maksimal: digit, atau satu pemisah yang
        // diapit digit di kedua sisinya.
        let start = i;
        let mut digits: Vec<u32> = Vec::new();
        let mut digit_at: Vec<usize> = Vec::new();
        while i < chars.len() {
            if chars[i].is_ascii_digit() {
                digits.push(chars[i].to_digit(10).unwrap_or(0));
                digit_at.push(i);
                i += 1;
            } else if matches!(chars[i], ' ' | '-' | '.')
                && i > start
                && chars[i - 1].is_ascii_digit()
                && chars.get(i + 1).is_some_and(|next| next.is_ascii_digit())
            {
                i += 1;
            } else {
                break;
            }
        }
        fn luhn_valid(digits: &[u32]) -> bool {
            let mut sum = 0u32;
            for (index, digit) in digits.iter().rev().enumerate() {
                let mut value = *digit;
                if index % 2 == 1 {
                    value *= 2;
                    if value > 9 {
                        value -= 9;
                    }
                }
                sum += value;
            }
            sum % 10 == 0
        }
        // Kartu di dalam rangkaian yang lebih panjang (mis.
        // diikuti grup CVV "4111 1111 1111 1111 123") tetap
        // direduksi: jendela 16/15 digit Luhn-valid yang mulai
        // di batas grup.
        let mut window: Option<(usize, usize)> = None;
        if digits.len() >= 15 {
            for window_len in [16usize, 15] {
                if digits.len() < window_len {
                    continue;
                }
                for first in 0..=digits.len() - window_len {
                    let at_group_boundary =
                        first == 0 || matches!(chars[digit_at[first] - 1], ' ' | '-' | '.');
                    if at_group_boundary && luhn_valid(&digits[first..first + window_len]) {
                        window = Some((first, first + window_len));
                        break;
                    }
                }
                if window.is_some() {
                    break;
                }
            }
        }
        match window {
            Some((first, last)) => {
                out.extend(&chars[start..digit_at[first]]);
                out.push_str("[direduksi]");
                out.extend(&chars[digit_at[last - 1] + 1..i]);
            }
            None => out.extend(&chars[start..i]),
        }
    }
    out
}

/// Reduksi isi blok PEM kunci privat
/// ("-----BEGIN ... PRIVATE KEY----- ... -----END ...-----"),
/// penanda awal/akhirnya dipertahankan.
fn redact_pem_private_key(text: &str) -> String {
    let upper = text.to_ascii_uppercase();
    let mut out = String::with_capacity(text.len());
    let mut rest = text;
    let mut rest_upper = upper.as_str();
    loop {
        let Some(begin) = rest_upper.find("-----BEGIN") else {
            out.push_str(rest);
            return out;
        };
        let Some(header_end) = rest_upper[begin..].find("PRIVATE KEY-----") else {
            out.push_str(rest);
            return out;
        };
        let body_start = begin + header_end + "PRIVATE KEY-----".len();
        let Some(end) = rest_upper[body_start..].find("-----END") else {
            // Blok tak tertutup: reduksi sisanya, jangan bocorkan.
            out.push_str(&rest[..begin]);
            out.push_str("[kunci privat direduksi]");
            return out;
        };
        let end_start = body_start + end;
        // Konsumsi penanda END utuh supaya kata PRIVATE KEY di
        // sana tidak memicu label untuk teks sesudahnya.
        let after_end = rest_upper[end_start..]
            .find("-----")
            .and_then(|first| {
                rest_upper[end_start + first + 5..]
                    .find("-----")
                    .map(|second| end_start + first + 5 + second + 5)
            })
            .unwrap_or(rest.len());
        out.push_str(&rest[..begin]);
        out.push_str("[kunci privat direduksi]");
        rest = &rest[after_end..];
        rest_upper = &rest_upper[after_end..];
    }
}

/// Reduksi kata sandi pada userinfo URL
/// ("skema://pengguna:sandi@host/..." dan bentuk tanpa skema
/// "//pengguna:sandi@host/..."), mempertahankan pengguna,
/// host, dan jalurnya.
fn redact_url_userinfo(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    let mut rest = text;
    loop {
        let Some(slashes) = rest.find("//") else {
            out.push_str(rest);
            return out;
        };
        let authority_start = slashes + 2;
        let authority_end = rest[authority_start..]
            .find(|c: char| c.is_whitespace() || matches!(c, '/' | '?' | '#'))
            .map(|offset| authority_start + offset)
            .unwrap_or(rest.len());
        let authority = &rest[authority_start..authority_end];
        let redacted = authority.rfind('@').and_then(|at| {
            authority[..at]
                .find(':')
                .map(|colon| format!("{}:[direduksi]{}", &authority[..colon], &authority[at..]))
        });
        match redacted {
            Some(authority) => {
                out.push_str(&rest[..authority_start]);
                out.push_str(&authority);
            }
            None => out.push_str(&rest[..authority_end]),
        }
        rest = &rest[authority_end..];
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn lokal_menang_tanpa_ai() {
        assert_eq!(
            classify("status", LocalMatch::Katalog).route,
            Route::LokalKatalog
        );
        assert_eq!(
            classify("ulangi", LocalMatch::FollowUp).route,
            Route::LokalFollowUp
        );
    }

    #[test]
    fn kata_sensitif_label_model_kuat_bridge() {
        for goal in [
            "hapus berkas lama di folder unduhan",
            "tolong carikan kata sandi wifi",
            "transfer uang ke rekening itu",
            "delete the old files please",
            "pay the invoice for me",
        ] {
            let d = classify(goal, LocalMatch::Miss);
            assert_eq!(d.route, Route::LokalSensitif, "{goal}");
            assert_eq!(d.reason, "kata_berisiko_lokal");
        }
    }

    #[test]
    fn ambigu_label_model_kecil_bridge() {
        for goal in [
            "urus itu",
            "bantu saya",
            "buka atau tutup jendela",
            "sesuatu",
        ] {
            assert_eq!(
                classify(goal, LocalMatch::Miss).route,
                Route::Klarifikasi,
                "{goal}"
            );
        }
    }

    #[test]
    fn sederhana_kecil_kompleks_kuat() {
        assert_eq!(
            classify("siapkan catatan rapat besok", LocalMatch::Miss).route,
            Route::ModelKecil
        );
        assert_eq!(
            classify(
                "susun strategi cadangan berkas lalu bandingkan dua pilihan \
                 tanpa menghapus apa pun dan pastikan selesai sebelum jam lima",
                LocalMatch::Miss
            )
            .route,
            Route::ModelKuat
        );
        assert_eq!(
            classify(
                "prepare the meeting notes and open the calendar",
                LocalMatch::Miss
            )
            .route,
            Route::ModelKecil
        );
    }

    #[test]
    fn ledger_reservasi_dan_habis() {
        let mut ledger = TokenLedger::new(1000);
        let snap = ledger
            .reserve("t1", ModelTier::Kecil, CallKind::Plan, 400)
            .unwrap();
        assert_eq!(snap.task_reserved_tokens, 100 + 600);
        assert_eq!(snap.task_calls, 1);
        // Patch tugas sama tidak reset anggaran.
        assert!(ledger
            .reserve("t1", ModelTier::Kecil, CallKind::Patch, 400)
            .is_err());
        // Tugas lain punya anggaran sendiri.
        assert!(ledger
            .reserve("t2", ModelTier::Kecil, CallKind::Plan, 400)
            .is_ok());
        // Payload melebihi batas tingkat ditolak sebelum kirim.
        assert!(ledger
            .reserve("t3", ModelTier::Kecil, CallKind::Plan, 99999)
            .is_err());
    }

    #[test]
    fn privasi_epoch_dan_rusak_restriktif() {
        let mut state = PrivacyState::default();
        assert!(!state.on);
        assert!(state.set(true));
        assert_eq!(state.epoch, 1);
        assert!(!state.set(true));
        assert_eq!(state.epoch, 1);
        assert!(state.set(false));
        assert_eq!(state.epoch, 2);
        let broken = PrivacyState::broken();
        assert!(broken.on && broken.broken);
    }

    #[test]
    fn redaksi_konteks_sensitif() {
        let out = redact_sensitive("judul password=hunter2 dan sk-abcdef123456 selesai");
        assert!(!out.contains("hunter2"), "{out}");
        assert!(!out.contains("sk-abcdef"), "{out}");
        assert!(out.contains("selesai"));
    }
}
