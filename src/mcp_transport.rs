// Transport MCP aksi nyata: stdio JSON-RPC + HTTP loopback.
//
// Tahap B upgrade SEMAR (pola CursorTouch/Windows-MCP untuk
// transport, vercel-labs/agent-desktop + microsoft/playwright-mcp
// untuk snapshot ber-ref stabil). Nol dependensi: JSON, hashing
// ID, dan validasi HTTP ditulis tangan di modul ini saja, jadi
// modul bisa di-`include!` tes tanpa menyentuh lib.rs.
//
// Keputusan pemilik berlaku penuh: tidak ada BLOCK dan tidak ada
// izin di jalur ini. Desktop lease di sini murni anti-rebutan
// fokus antar-klien agent (dua klien tidak klik bersamaan dan
// merebut fokus satu sama lain), BUKAN izin dan BUKAN
// autentikasi: jalur pemilik in-process (`call_as_owner`)
// selalu langsung jalan tanpa lease, dan klien JSON tidak bisa
// mengklaim dirinya pemilik lewat argumen apa pun. Yang gagal
// adalah kegagalan teknis jujur: ref basi (elemen hilang atau
// berubah sejak snapshot) ditolak aman tanpa menebak elemen
// pengganti, lease kedaluwarsa berarti nol aksi terkirim, dan
// permintaan HTTP bukan-loopback/Host-Origin-Bearer tidak cocok
// ditolak di pintu transport (anti DNS-rebinding) sebelum
// menyentuh desktop.

use std::collections::BTreeMap;
use std::io::{BufRead, Read, Write};
use std::net::{TcpListener, TcpStream};
use std::time::{Duration, Instant};

/// Batas ukuran satu pesan JSON-RPC (stdio maupun body HTTP).
/// Snapshot ratusan elemen jauh di bawah ini; pesan lebih besar
/// adalah klien rusak atau serangan memori, ditolak utuh.
pub const MAX_MESSAGE_BYTES: usize = 1_048_576;
/// Batas header HTTP sebelum baris kosong.
pub const MAX_HTTP_HEAD_BYTES: usize = 16_384;
/// Deadline TOTAL satu koneksi HTTP MCP (kepala + body +
/// balasan). Tetes byte lambat (slow-loris) tidak meresetnya:
/// batas per-baca saja bisa ditahan selamanya dengan satu
/// byte tiap beberapa detik.
pub const HTTP_CONNECTION_DEADLINE: Duration = Duration::from_secs(10);
/// TTL lease bawaan dan batasnya. Lease pendek memaksa klien
/// memperbarui secara sadar; lease yang ditinggal mati sendiri.
pub const LEASE_DEFAULT_TTL_MS: u64 = 30_000;
pub const LEASE_MIN_TTL_MS: u64 = 1_000;
pub const LEASE_MAX_TTL_MS: u64 = 300_000;
/// Versi protokol MCP yang dikenal server ini. `initialize`
/// menggemakan versi klien bila dikenal, selain itu menjawab
/// versi terbaru yang dikenal (negosiasi standar MCP).
pub const MCP_PROTOCOL_VERSIONS: [&str; 3] = ["2024-11-05", "2025-03-26", "2025-06-18"];

// ----------------------------------------------------------------
// JSON minimal (parser + serializer terbatas, tanpa dependensi)
// ----------------------------------------------------------------

pub mod json {
    /// Nilai JSON. Objek mempertahankan urutan sisip supaya
    /// keluaran deterministik dan mudah dibandingkan di tes.
    #[derive(Debug, Clone, PartialEq)]
    pub enum Value {
        Null,
        Bool(bool),
        Num(f64),
        Str(String),
        Arr(Vec<Value>),
        Obj(Vec<(String, Value)>),
    }

    impl Value {
        pub fn get(&self, key: &str) -> Option<&Value> {
            match self {
                Value::Obj(pairs) => pairs.iter().find(|(k, _)| k == key).map(|(_, v)| v),
                _ => None,
            }
        }
        pub fn as_str(&self) -> Option<&str> {
            match self {
                Value::Str(s) => Some(s),
                _ => None,
            }
        }
        pub fn as_bool(&self) -> Option<bool> {
            match self {
                Value::Bool(b) => Some(*b),
                _ => None,
            }
        }
        pub fn as_i64(&self) -> Option<i64> {
            match self {
                Value::Num(n)
                    if n.fract() == 0.0
                        && *n >= -9_007_199_254_740_992.0
                        && *n <= 9_007_199_254_740_992.0 =>
                {
                    Some(*n as i64)
                }
                _ => None,
            }
        }
        pub fn as_u64(&self) -> Option<u64> {
            self.as_i64().and_then(|n| u64::try_from(n).ok())
        }
        pub fn is_null(&self) -> bool {
            matches!(self, Value::Null)
        }
        pub fn obj(pairs: Vec<(&str, Value)>) -> Value {
            Value::Obj(pairs.into_iter().map(|(k, v)| (k.to_string(), v)).collect())
        }
        pub fn to_string_compact(&self) -> String {
            let mut out = String::new();
            self.write(&mut out);
            out
        }
        fn write(&self, out: &mut String) {
            match self {
                Value::Null => out.push_str("null"),
                Value::Bool(true) => out.push_str("true"),
                Value::Bool(false) => out.push_str("false"),
                Value::Num(n) => {
                    if n.fract() == 0.0 && n.abs() <= 9_007_199_254_740_992.0 {
                        out.push_str(&format!("{}", *n as i64));
                    } else {
                        out.push_str(&format!("{n}"));
                    }
                }
                Value::Str(s) => write_escaped(s, out),
                Value::Arr(items) => {
                    out.push('[');
                    for (i, item) in items.iter().enumerate() {
                        if i > 0 {
                            out.push(',');
                        }
                        item.write(out);
                    }
                    out.push(']');
                }
                Value::Obj(pairs) => {
                    out.push('{');
                    for (i, (k, v)) in pairs.iter().enumerate() {
                        if i > 0 {
                            out.push(',');
                        }
                        write_escaped(k, out);
                        out.push(':');
                        v.write(out);
                    }
                    out.push('}');
                }
            }
        }
    }

    fn write_escaped(s: &str, out: &mut String) {
        out.push('"');
        for c in s.chars() {
            match c {
                '"' => out.push_str("\\\""),
                '\\' => out.push_str("\\\\"),
                '\n' => out.push_str("\\n"),
                '\r' => out.push_str("\\r"),
                '\t' => out.push_str("\\t"),
                c if (c as u32) < 0x20 => out.push_str(&format!("\\u{:04x}", c as u32)),
                c => out.push(c),
            }
        }
        out.push('"');
    }

    const MAX_DEPTH: usize = 64;

    struct Parser<'a> {
        bytes: &'a [u8],
        pos: usize,
    }

    impl<'a> Parser<'a> {
        fn ws(&mut self) {
            while self.pos < self.bytes.len()
                && matches!(self.bytes[self.pos], b' ' | b'\t' | b'\n' | b'\r')
            {
                self.pos += 1;
            }
        }
        fn peek(&self) -> Option<u8> {
            self.bytes.get(self.pos).copied()
        }
        fn expect(&mut self, b: u8) -> Result<(), String> {
            self.ws();
            if self.peek() == Some(b) {
                self.pos += 1;
                Ok(())
            } else {
                Err(format!(
                    "JSON: mengharap '{}' di posisi {}",
                    b as char, self.pos
                ))
            }
        }
        fn literal(&mut self, lit: &str, value: Value) -> Result<Value, String> {
            if self.bytes[self.pos..].starts_with(lit.as_bytes()) {
                self.pos += lit.len();
                Ok(value)
            } else {
                Err(format!(
                    "JSON: literal tidak dikenal di posisi {}",
                    self.pos
                ))
            }
        }
        fn string(&mut self) -> Result<String, String> {
            self.expect(b'"')?;
            let mut out = String::new();
            loop {
                // Lintasan linear: rentang ASCII polos disalin
                // sekaligus sebagai satu irisan; karakter non-ASCII
                // didekode dari paling banyak 4 byte di posisinya.
                // Sisa buffer TIDAK pernah divalidasi ulang per
                // karakter (itu kuadratik untuk string besar).
                let start = self.pos;
                while let Some(b) = self.peek() {
                    if b == b'"' || b == b'\\' || !(0x20..0x80).contains(&b) {
                        break;
                    }
                    self.pos += 1;
                }
                if self.pos > start {
                    let run = std::str::from_utf8(&self.bytes[start..self.pos])
                        .map_err(|_| "JSON: UTF-8 tidak valid".to_string())?;
                    out.push_str(run);
                    continue;
                }
                let b = self.peek().ok_or("JSON: string tidak tertutup")?;
                self.pos += 1;
                match b {
                    b'"' => return Ok(out),
                    b'\\' => {
                        let e = self.peek().ok_or("JSON: escape terpotong")?;
                        self.pos += 1;
                        match e {
                            b'"' => out.push('"'),
                            b'\\' => out.push('\\'),
                            b'/' => out.push('/'),
                            b'b' => out.push('\u{0008}'),
                            b'f' => out.push('\u{000c}'),
                            b'n' => out.push('\n'),
                            b'r' => out.push('\r'),
                            b't' => out.push('\t'),
                            b'u' => {
                                let hi = self.hex4()?;
                                if (0xD800..0xDC00).contains(&hi) {
                                    // Pasangan surrogate wajib utuh.
                                    if self.peek() == Some(b'\\') {
                                        self.pos += 1;
                                        if self.peek() == Some(b'u') {
                                            self.pos += 1;
                                            let lo = self.hex4()?;
                                            if (0xDC00..0xE000).contains(&lo) {
                                                let c =
                                                    0x10000 + ((hi - 0xD800) << 10) + (lo - 0xDC00);
                                                out.push(
                                                    char::from_u32(c)
                                                        .ok_or("JSON: surrogate tidak valid")?,
                                                );
                                                continue;
                                            }
                                        }
                                    }
                                    return Err("JSON: surrogate tinggi tanpa pasangan".into());
                                }
                                if (0xDC00..0xE000).contains(&hi) {
                                    return Err("JSON: surrogate rendah yatim".into());
                                }
                                out.push(char::from_u32(hi).ok_or("JSON: \\u tidak valid")?);
                            }
                            _ => return Err("JSON: escape tidak dikenal".into()),
                        }
                    }
                    b if b < 0x20 => {
                        return Err("JSON: karakter kontrol mentah di string".into());
                    }
                    _ => {
                        // Satu karakter UTF-8 non-ASCII: dekode hanya
                        // irisan <=4 byte mulai di posisi karakter ini.
                        let start = self.pos - 1;
                        let width = match b {
                            0xC2..=0xDF => 2,
                            0xE0..=0xEF => 3,
                            0xF0..=0xF4 => 4,
                            _ => return Err("JSON: UTF-8 tidak valid".into()),
                        };
                        let end = start + width;
                        if end > self.bytes.len() {
                            return Err("JSON: string terpotong".into());
                        }
                        let s = std::str::from_utf8(&self.bytes[start..end])
                            .map_err(|_| "JSON: UTF-8 tidak valid".to_string())?;
                        let mut chars = s.chars();
                        let c = chars.next().ok_or("JSON: string terpotong")?;
                        if chars.next().is_some() || c.len_utf8() != width {
                            return Err("JSON: UTF-8 tidak valid".into());
                        }
                        out.push(c);
                        self.pos = end;
                    }
                }
            }
        }
        fn hex4(&mut self) -> Result<u32, String> {
            if self.pos + 4 > self.bytes.len() {
                return Err("JSON: \\u terpotong".into());
            }
            let s = std::str::from_utf8(&self.bytes[self.pos..self.pos + 4])
                .map_err(|_| "JSON: \\u bukan ASCII".to_string())?;
            let v = u32::from_str_radix(s, 16).map_err(|_| "JSON: \\u bukan hex".to_string())?;
            self.pos += 4;
            Ok(v)
        }
        fn number(&mut self) -> Result<Value, String> {
            let start = self.pos;
            if self.peek() == Some(b'-') {
                self.pos += 1;
            }
            while matches!(
                self.peek(),
                Some(b'0'..=b'9' | b'.' | b'e' | b'E' | b'+' | b'-')
            ) {
                self.pos += 1;
            }
            let s = std::str::from_utf8(&self.bytes[start..self.pos])
                .map_err(|_| "JSON: angka bukan ASCII".to_string())?;
            // Tolak bentuk longgar yang diterima f64 tapi bukan JSON.
            let valid = {
                let t = s.strip_prefix('-').unwrap_or(s);
                !t.is_empty()
                    && !t.starts_with('.')
                    && !t.starts_with('+')
                    && !(t.len() > 1 && t.starts_with('0') && t.as_bytes()[1].is_ascii_digit())
            };
            if !valid {
                return Err(format!("JSON: angka tidak valid '{s}'"));
            }
            let n: f64 = s
                .parse()
                .map_err(|_| format!("JSON: angka tidak valid '{s}'"))?;
            // 1e500 meluap jadi tak-hingga di f64: JSON tidak
            // punya tak-hingga, dan Num tak-hingga akan terserial
            // jadi teks bukan-JSON. Tolak di pintu parser.
            if !n.is_finite() {
                return Err(format!("JSON: angka di luar rentang berhingga '{s}'"));
            }
            Ok(Value::Num(n))
        }
        fn value(&mut self, depth: usize) -> Result<Value, String> {
            if depth > MAX_DEPTH {
                return Err("JSON: bersarang terlalu dalam".into());
            }
            self.ws();
            match self.peek().ok_or("JSON: kosong")? {
                b'{' => {
                    self.pos += 1;
                    let mut pairs = Vec::new();
                    self.ws();
                    if self.peek() == Some(b'}') {
                        self.pos += 1;
                        return Ok(Value::Obj(pairs));
                    }
                    let mut seen_keys: std::collections::HashSet<String> =
                        std::collections::HashSet::new();
                    loop {
                        self.ws();
                        let key = self.string()?;
                        // Kunci dobel (termasuk lewat escape \u yang
                        // terdekode sama) ditolak: pembaca yang
                        // mengambil kemunculan pertama vs terakhir
                        // akan melihat dokumen yang berbeda.
                        if !seen_keys.insert(key.clone()) {
                            return Err(format!("JSON: kunci objek dobel '{key}'"));
                        }
                        self.expect(b':')?;
                        let val = self.value(depth + 1)?;
                        pairs.push((key, val));
                        self.ws();
                        match self.peek() {
                            Some(b',') => self.pos += 1,
                            Some(b'}') => {
                                self.pos += 1;
                                return Ok(Value::Obj(pairs));
                            }
                            _ => return Err("JSON: mengharap ',' atau '}'".into()),
                        }
                    }
                }
                b'[' => {
                    self.pos += 1;
                    let mut items = Vec::new();
                    self.ws();
                    if self.peek() == Some(b']') {
                        self.pos += 1;
                        return Ok(Value::Arr(items));
                    }
                    loop {
                        items.push(self.value(depth + 1)?);
                        self.ws();
                        match self.peek() {
                            Some(b',') => self.pos += 1,
                            Some(b']') => {
                                self.pos += 1;
                                return Ok(Value::Arr(items));
                            }
                            _ => return Err("JSON: mengharap ',' atau ']'".into()),
                        }
                    }
                }
                b'"' => Ok(Value::Str(self.string()?)),
                b't' => self.literal("true", Value::Bool(true)),
                b'f' => self.literal("false", Value::Bool(false)),
                b'n' => self.literal("null", Value::Null),
                b'-' | b'0'..=b'9' => self.number(),
                _ => Err(format!("JSON: karakter tak terduga di posisi {}", self.pos)),
            }
        }
    }

    /// Parse satu dokumen JSON utuh; sisa sesudah nilai = galat.
    pub fn parse(text: &str) -> Result<Value, String> {
        if text.len() > super::MAX_MESSAGE_BYTES {
            return Err("JSON: pesan melewati batas ukuran".into());
        }
        let mut p = Parser {
            bytes: text.as_bytes(),
            pos: 0,
        };
        let v = p.value(0)?;
        p.ws();
        if p.pos != p.bytes.len() {
            return Err("JSON: sisa sesudah nilai utama".into());
        }
        Ok(v)
    }
}

use json::Value;

// ----------------------------------------------------------------
// Elemen, ID stabil, snapshot, diff
// ----------------------------------------------------------------

/// Elemen mentah dari backend desktop (UIA/AT-SPI/visual fusi).
/// `ancestors` = jalur leluhur (nama jendela/panel induk, dari
/// terluar) — bagian identitas stabil, bukan hiasan.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RawElement {
    pub role: String,
    pub name: String,
    pub ancestors: Vec<String>,
    pub x: i32,
    pub y: i32,
    pub w: i32,
    pub h: i32,
    /// False = backend tidak punya bounds untuk elemen ini;
    /// dibedakan dari bounds sah bernilai nol semua.
    pub has_bounds: bool,
    pub enabled: bool,
    pub value: String,
}

impl RawElement {
    pub fn new(role: &str, name: &str) -> Self {
        Self {
            role: role.to_string(),
            name: name.to_string(),
            ancestors: Vec::new(),
            x: 0,
            y: 0,
            w: 0,
            h: 0,
            has_bounds: false,
            enabled: true,
            value: String::new(),
        }
    }
    pub fn with_ancestors(mut self, ancestors: &[&str]) -> Self {
        self.ancestors = ancestors.iter().map(|s| s.to_string()).collect();
        self
    }
    pub fn with_bounds(mut self, x: i32, y: i32, w: i32, h: i32) -> Self {
        self.x = x;
        self.y = y;
        self.w = w;
        self.h = h;
        self.has_bounds = true;
        self
    }
}

/// Normalisasi kanonis untuk identitas: huruf kecil, spasi
/// beruntun dilipat, ujung dipotong. Nama yang hanya beda
/// kapitalisasi/spasi adalah elemen yang sama.
pub fn normalize_identity(text: &str) -> String {
    text.split_whitespace()
        .collect::<Vec<_>>()
        .join(" ")
        .to_lowercase()
}

fn fnv1a64(bytes: &[u8]) -> u64 {
    let mut hash: u64 = 0xcbf2_9ce4_8422_2325;
    for &b in bytes {
        hash ^= u64::from(b);
        hash = hash.wrapping_mul(0x0000_0100_0000_01b3);
    }
    hash
}

/// ID stabil elemen: hash FNV-1a 64 atas representasi kanonis
/// role + nama ternormalisasi + jalur leluhur. Sengaja BUKAN
/// indeks posisi (indeks bergeser saat UI berubah) dan BUKAN
/// koordinat (jendela berpindah bukan elemen baru). Tabrakan
/// hash untuk elemen berbeda praktis mustahil pada skala
/// desktop; elemen kembar persis dibedakan sufiks urutan di
/// `build_snapshot`.
pub fn stable_element_id(el: &RawElement) -> String {
    let mut canonical = String::new();
    canonical.push_str(&normalize_identity(&el.role));
    canonical.push('\0');
    canonical.push_str(&normalize_identity(&el.name));
    for ancestor in &el.ancestors {
        canonical.push('\u{1f}');
        canonical.push_str(&normalize_identity(ancestor));
    }
    format!("el-{:016x}", fnv1a64(canonical.as_bytes()))
}

/// Elemen dalam snapshot: nomor urut 1-based untuk dipilih
/// manusia/model + ID stabil untuk diverifikasi mesin.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SnapElement {
    pub index: usize,
    pub id: String,
    pub raw: RawElement,
}

impl SnapElement {
    /// Satu baris ringkas pola playwright-mcp/agent-desktop:
    /// `[3] button "Simpan" id=el-… (120,40 80x32)`.
    pub fn render_line(&self) -> String {
        let state = if self.raw.enabled { "" } else { " nonaktif" };
        let value = if self.raw.value.is_empty() {
            String::new()
        } else {
            format!(" nilai={:?}", self.raw.value)
        };
        format!(
            "[{}] {} {:?} id={} ({},{} {}x{}){}{}",
            self.index,
            self.raw.role,
            self.raw.name,
            self.id,
            self.raw.x,
            self.raw.y,
            self.raw.w,
            self.raw.h,
            state,
            value
        )
    }
    pub fn to_json(&self) -> Value {
        Value::obj(vec![
            ("index", Value::Num(self.index as f64)),
            ("id", Value::Str(self.id.clone())),
            ("role", Value::Str(self.raw.role.clone())),
            ("name", Value::Str(self.raw.name.clone())),
            (
                "ancestors",
                Value::Arr(
                    self.raw
                        .ancestors
                        .iter()
                        .map(|a| Value::Str(a.clone()))
                        .collect(),
                ),
            ),
            ("x", Value::Num(f64::from(self.raw.x))),
            ("y", Value::Num(f64::from(self.raw.y))),
            ("w", Value::Num(f64::from(self.raw.w))),
            ("h", Value::Num(f64::from(self.raw.h))),
            ("has_bounds", Value::Bool(self.raw.has_bounds)),
            ("enabled", Value::Bool(self.raw.enabled)),
            ("value", Value::Str(self.raw.value.clone())),
        ])
    }
}

/// Snapshot desktop satu saat: nomor urut `seq` naik tiap
/// pengambilan; ref klien hanya sah terhadap seq terakhir.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Snapshot {
    pub seq: u64,
    pub taken_ms: u64,
    pub elements: Vec<SnapElement>,
}

impl Snapshot {
    pub fn by_id(&self, id: &str) -> Option<&SnapElement> {
        self.elements.iter().find(|e| e.id == id)
    }
    pub fn by_index(&self, index: usize) -> Option<&SnapElement> {
        self.elements.iter().find(|e| e.index == index)
    }
    pub fn render_text(&self) -> String {
        let mut out = format!("snapshot seq={} elemen={}\n", self.seq, self.elements.len());
        for el in &self.elements {
            out.push_str(&el.render_line());
            out.push('\n');
        }
        out
    }
}

/// Bangun snapshot dari elemen mentah: beri nomor + ID stabil,
/// elemen kembar persis (role+nama+leluhur sama) mendapat
/// sufiks `-2`, `-3`, … menurut urutan kemunculan supaya ID
/// tetap unik dan deterministik untuk pohon yang sama.
pub fn build_snapshot(seq: u64, taken_ms: u64, raw: Vec<RawElement>) -> Snapshot {
    let mut seen: BTreeMap<String, usize> = BTreeMap::new();
    let mut elements = Vec::with_capacity(raw.len());
    for (i, el) in raw.into_iter().enumerate() {
        let base = stable_element_id(&el);
        let count = seen.entry(base.clone()).or_insert(0);
        *count += 1;
        let id = if *count == 1 {
            base
        } else {
            format!("{base}-{count}")
        };
        elements.push(SnapElement {
            index: i + 1,
            id,
            raw: el,
        });
    }
    Snapshot {
        seq,
        taken_ms,
        elements,
    }
}

/// Selisih dua snapshot berdasarkan ID stabil. Elemen yang
/// berganti nama/role/leluhur muncul sebagai hilang+baru
/// (identitasnya memang berubah); yang berubah posisi/keadaan/
/// nilai muncul sebagai `changed` dengan ID sama.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct SnapshotDiff {
    pub from_seq: u64,
    pub to_seq: u64,
    pub added: Vec<SnapElement>,
    pub removed: Vec<SnapElement>,
    pub changed: Vec<SnapElement>,
    pub unchanged: usize,
}

impl SnapshotDiff {
    pub fn is_empty(&self) -> bool {
        self.added.is_empty() && self.removed.is_empty() && self.changed.is_empty()
    }
    pub fn render_text(&self) -> String {
        let mut out = format!(
            "diff seq {}->{}: +{} -{} ~{} ={} tetap\n",
            self.from_seq,
            self.to_seq,
            self.added.len(),
            self.removed.len(),
            self.changed.len(),
            self.unchanged
        );
        for el in &self.added {
            out.push_str(&format!("+ {}\n", el.render_line()));
        }
        for el in &self.removed {
            out.push_str(&format!("- {}\n", el.render_line()));
        }
        for el in &self.changed {
            out.push_str(&format!("~ {}\n", el.render_line()));
        }
        out
    }
    pub fn to_json(&self) -> Value {
        let arr = |v: &[SnapElement]| Value::Arr(v.iter().map(|e| e.to_json()).collect());
        Value::obj(vec![
            ("from_seq", Value::Num(self.from_seq as f64)),
            ("to_seq", Value::Num(self.to_seq as f64)),
            ("added", arr(&self.added)),
            ("removed", arr(&self.removed)),
            ("changed", arr(&self.changed)),
            ("unchanged", Value::Num(self.unchanged as f64)),
        ])
    }
}

pub fn diff_snapshots(prev: &Snapshot, cur: &Snapshot) -> SnapshotDiff {
    let prev_by_id: BTreeMap<&str, &SnapElement> =
        prev.elements.iter().map(|e| (e.id.as_str(), e)).collect();
    let cur_by_id: BTreeMap<&str, &SnapElement> =
        cur.elements.iter().map(|e| (e.id.as_str(), e)).collect();
    let mut diff = SnapshotDiff {
        from_seq: prev.seq,
        to_seq: cur.seq,
        ..Default::default()
    };
    for el in &cur.elements {
        match prev_by_id.get(el.id.as_str()) {
            None => diff.added.push(el.clone()),
            Some(old) => {
                if old.raw.x != el.raw.x
                    || old.raw.y != el.raw.y
                    || old.raw.w != el.raw.w
                    || old.raw.h != el.raw.h
                    || old.raw.has_bounds != el.raw.has_bounds
                    || old.raw.enabled != el.raw.enabled
                    || old.raw.value != el.raw.value
                {
                    diff.changed.push(el.clone());
                } else {
                    diff.unchanged += 1;
                }
            }
        }
    }
    for el in &prev.elements {
        if !cur_by_id.contains_key(el.id.as_str()) {
            diff.removed.push(el.clone());
        }
    }
    diff
}

// ----------------------------------------------------------------
// Backend desktop + lease anti-rebutan fokus
// ----------------------------------------------------------------

/// Batas backend desktop nyata. Implementasi produksi membungkus
/// UIA/AT-SPI/fusi visual SEMAR; tes memakai backend simulasi
/// deterministik. Aksi menerima elemen snapshot yang SUDAH
/// diverifikasi ulang ID-nya terhadap keadaan segar oleh server.
pub trait DesktopBackend {
    fn snapshot(&mut self) -> Result<Vec<RawElement>, String>;
    fn click(&mut self, el: &SnapElement) -> Result<String, String>;
    fn type_text(&mut self, el: &SnapElement, text: &str) -> Result<String, String>;
}

/// Lease desktop: satu klien agent memegang fokus pada satu
/// saat supaya dua klien tidak saling merebut fokus/klik
/// bersamaan. Ini arbitrase antar-klien, bukan izin: pemilik
/// (jalur in-process) tidak pernah menunggu lease, dan lease
/// tidak membuktikan siapa pun berhak memerintah — autentikasi
/// transport HTTP adalah Bearer, stdio adalah kepemilikan
/// proses anak.
#[derive(Debug, Clone, Default)]
pub struct DesktopLease {
    holder: Option<String>,
    token: u64,
    expires_ms: u64,
}

/// Token lease acak tak tertebak dari entropi OS: 53 bit acak
/// (batas bilangan bulat eksak f64, karena token melintas
/// sebagai angka JSON) dengan bit tertinggi rentang itu
/// dipasang, jadi token tidak pernah kecil/berurutan seperti
/// counter 1, 2, 3 yang bisa ditebak klien lain. Tanpa
/// entropi OS yang terbaca, galat jujur (fail-closed) —
/// tidak ada cadangan counter/waktu yang tertebak.
pub fn random_lease_token() -> Result<u64, String> {
    let mut raw = [0u8; 8];
    #[cfg(windows)]
    {
        #[link(name = "bcrypt")]
        extern "system" {
            fn BCryptGenRandom(
                algorithm: *mut std::ffi::c_void,
                buffer: *mut u8,
                buffer_len: u32,
                flags: u32,
            ) -> i32;
        }
        // BCRYPT_USE_SYSTEM_PREFERRED_RNG = 0x00000002.
        // SAFETY: handle null sah bersama flag RNG sistem;
        // buffer 8 byte hidup selama panggilan.
        #[allow(unsafe_code)]
        let status = unsafe {
            BCryptGenRandom(
                std::ptr::null_mut(),
                raw.as_mut_ptr(),
                raw.len() as u32,
                0x0000_0002,
            )
        };
        if status != 0 {
            return Err(format!(
                "sumber acak sistem operasi untuk token lease gagal: {status}"
            ));
        }
    }
    #[cfg(not(windows))]
    {
        std::fs::File::open("/dev/urandom")
            .and_then(|mut f| f.read_exact(&mut raw))
            .map_err(|e| format!("sumber acak sistem operasi untuk token lease gagal: {e}"))?;
    }
    // 52 bit acak + bit 52 dipasang: nilai di [2^52, 2^53),
    // eksak di f64 dan jauh dari tebakan berurutan.
    Ok((u64::from_le_bytes(raw) & ((1u64 << 52) - 1)) | (1u64 << 52))
}

impl DesktopLease {
    pub fn new() -> Self {
        Self::default()
    }
    fn active(&self, now_ms: u64) -> bool {
        self.holder.is_some() && now_ms < self.expires_ms
    }
    /// Ambil lease baru, atau perbarui lease aktif. Perpanjangan
    /// WAJIB menyerahkan token lama yang benar (`presented_token`)
    /// dengan nama holder yang sama; nama holder yang sama saja
    /// TIDAK PERNAH mengembalikan token lama — nama bukan rahasia
    /// dan klien lain yang menebak nama tidak boleh menerima
    /// token pemegang. Penolakan tidak membocorkan siapa holder
    /// saat ini. Lease baru selalu bertoken acak segar yang
    /// berbeda dari token sebelumnya.
    pub fn acquire(
        &mut self,
        holder: &str,
        now_ms: u64,
        ttl_ms: u64,
        presented_token: Option<u64>,
    ) -> Result<u64, String> {
        let ttl = ttl_ms.clamp(LEASE_MIN_TTL_MS, LEASE_MAX_TTL_MS);
        if self.active(now_ms) {
            let renewal = self.holder.as_deref() == Some(holder)
                && presented_token == Some(self.token)
                && self.token != 0;
            if renewal {
                self.expires_ms = now_ms.saturating_add(ttl);
                return Ok(self.token);
            }
            return Err(format!(
                "desktop sedang dipegang klien lain selama {} ms lagi; tunggu atau perbarui sesudah kedaluwarsa dengan token lease yang sah",
                self.expires_ms - now_ms
            ));
        }
        let mut token = random_lease_token()?;
        if token == self.token {
            // Tabrakan dengan token lama (peluang ~2^-52): geser
            // satu bit acak-rentang supaya token lama yang
            // kedaluwarsa tidak hidup lagi sebagai token baru.
            token ^= 1;
        }
        self.token = token;
        self.holder = Some(holder.to_string());
        self.expires_ms = now_ms.saturating_add(ttl);
        Ok(self.token)
    }
    pub fn release(&mut self, token: u64) -> bool {
        if self.holder.is_some() && token != 0 && self.token == token {
            self.holder = None;
            self.token = 0;
            self.expires_ms = 0;
            true
        } else {
            false
        }
    }
    /// Pemilik mengambil alih seketika (fokus kembali ke
    /// pemilik); klien lama yang mencoba aksi sesudahnya
    /// mendapat galat lease, bukan aksi diam-diam.
    pub fn preempt_by_owner(&mut self) {
        self.holder = None;
        self.token = 0;
        self.expires_ms = 0;
    }
    /// Gerbang aksi klien: token harus cocok dan belum
    /// kedaluwarsa. Sesudah kedaluwarsa nol aksi terkirim.
    pub fn check(&self, token: Option<u64>, now_ms: u64) -> Result<(), String> {
        match token {
            None => Err(
                "aksi klien butuh lease_token dari desktop_lease (anti-rebutan fokus, bukan izin)"
                    .into(),
            ),
            Some(t)
                if self.holder.is_some()
                    && t != 0
                    && t == self.token
                    && now_ms < self.expires_ms =>
            {
                Ok(())
            }
            Some(_) => Err(
                "lease tidak berlaku atau sudah kedaluwarsa; tidak ada aksi yang dikirim, ambil lease baru"
                    .into(),
            ),
        }
    }
    pub fn holder(&self) -> Option<&str> {
        self.holder.as_deref()
    }
    pub fn expires_ms(&self) -> u64 {
        self.expires_ms
    }
}

// ----------------------------------------------------------------
// Server MCP JSON-RPC
// ----------------------------------------------------------------

fn rpc_result(id: &Value, result: Value) -> Value {
    Value::obj(vec![
        ("jsonrpc", Value::Str("2.0".into())),
        ("id", id.clone()),
        ("result", result),
    ])
}

fn rpc_error(id: &Value, code: i64, message: &str) -> Value {
    Value::obj(vec![
        ("jsonrpc", Value::Str("2.0".into())),
        ("id", id.clone()),
        (
            "error",
            Value::obj(vec![
                ("code", Value::Num(code as f64)),
                ("message", Value::Str(message.to_string())),
            ]),
        ),
    ])
}

fn tool_text(text: String, is_error: bool) -> Value {
    Value::obj(vec![
        (
            "content",
            Value::Arr(vec![Value::obj(vec![
                ("type", Value::Str("text".into())),
                ("text", Value::Str(text)),
            ])]),
        ),
        ("isError", Value::Bool(is_error)),
    ])
}

fn tool_structured(text: String, structured: Value) -> Value {
    Value::obj(vec![
        (
            "content",
            Value::Arr(vec![Value::obj(vec![
                ("type", Value::Str("text".into())),
                ("text", Value::Str(text)),
            ])]),
        ),
        ("structuredContent", structured),
        ("isError", Value::Bool(false)),
    ])
}

/// Definisi tool MCP. Anotasi read-only per tool pola
/// playwright-mcp: snapshot murni membaca; klik/ketik mengubah
/// keadaan; lease mengubah arbitrase saja.
pub fn tool_definitions() -> Value {
    let schema = |props: Vec<(&str, Value)>, required: Vec<&str>| {
        Value::obj(vec![
            ("type", Value::Str("object".into())),
            ("properties", Value::obj(props)),
            (
                "required",
                Value::Arr(required.into_iter().map(|r| Value::Str(r.into())).collect()),
            ),
        ])
    };
    let prop = |ty: &str, desc: &str| {
        Value::obj(vec![
            ("type", Value::Str(ty.into())),
            ("description", Value::Str(desc.into())),
        ])
    };
    let tool = |name: &str, desc: &str, input: Value, read_only: bool| {
        Value::obj(vec![
            ("name", Value::Str(name.into())),
            ("description", Value::Str(desc.into())),
            ("inputSchema", input),
            (
                "annotations",
                Value::obj(vec![
                    ("readOnlyHint", Value::Bool(read_only)),
                    ("destructiveHint", Value::Bool(!read_only)),
                    ("openWorldHint", Value::Bool(false)),
                ]),
            ),
        ])
    };
    Value::obj(vec![(
        "tools",
        Value::Arr(vec![
            tool(
                "desktop_snapshot",
                "Ambil snapshot elemen desktop bernomor dengan ID stabil. Beri since_seq untuk menerima diff saja sejak snapshot itu.",
                schema(
                    vec![("since_seq", prop("integer", "seq snapshot sebelumnya untuk diff"))],
                    vec![],
                ),
                true,
            ),
            tool(
                "desktop_lease",
                "Ambil/perbarui/lepas lease anti-rebutan fokus antar-klien. Bukan izin: perintah pemilik tidak pernah menunggu lease.",
                schema(
                    vec![
                        ("action", prop("string", "acquire atau release")),
                        ("holder", prop("string", "nama klien pemegang")),
                        ("ttl_ms", prop("integer", "umur lease milidetik")),
                        ("lease_token", prop("integer", "token lama saat memperbarui lease atau saat release")),
                    ],
                    vec!["action"],
                ),
                false,
            ),
            tool(
                "desktop_click",
                "Klik elemen dari snapshot terakhir (ref nomor atau id stabil). Ref basi ditolak aman tanpa menebak.",
                schema(
                    vec![
                        ("ref", prop("integer", "nomor elemen di snapshot")),
                        ("id", prop("string", "ID stabil elemen")),
                        ("snapshot_seq", prop("integer", "seq snapshot asal ref")),
                        ("lease_token", prop("integer", "token lease aktif")),
                    ],
                    vec!["lease_token"],
                ),
                false,
            ),
            tool(
                "desktop_type",
                "Ketik teks ke elemen dari snapshot terakhir (ref nomor atau id stabil). Ref basi ditolak aman tanpa menebak.",
                schema(
                    vec![
                        ("ref", prop("integer", "nomor elemen di snapshot")),
                        ("id", prop("string", "ID stabil elemen")),
                        ("snapshot_seq", prop("integer", "seq snapshot asal ref")),
                        ("text", prop("string", "teks yang diketik persis")),
                        ("lease_token", prop("integer", "token lease aktif")),
                    ],
                    vec!["text", "lease_token"],
                ),
                false,
            ),
        ]),
    )])
}

/// Server transport MCP di atas satu backend desktop.
pub struct McpTransportServer<B: DesktopBackend> {
    pub backend: B,
    lease: DesktopLease,
    last: Option<Snapshot>,
    prev: Option<Snapshot>,
    seq: u64,
    /// Hitungan jujur untuk benchmark/audit.
    pub actions_executed: u64,
    pub stale_rejected: u64,
    pub lease_rejected: u64,
}

impl<B: DesktopBackend> McpTransportServer<B> {
    pub fn new(backend: B) -> Self {
        Self {
            backend,
            lease: DesktopLease::new(),
            last: None,
            prev: None,
            seq: 0,
            actions_executed: 0,
            stale_rejected: 0,
            lease_rejected: 0,
        }
    }

    pub fn lease(&self) -> &DesktopLease {
        &self.lease
    }
    pub fn last_snapshot(&self) -> Option<&Snapshot> {
        self.last.as_ref()
    }

    fn take_snapshot(&mut self, now_ms: u64) -> Result<Snapshot, String> {
        let raw = self.backend.snapshot()?;
        self.seq += 1;
        let snap = build_snapshot(self.seq, now_ms, raw);
        self.prev = self.last.replace(snap.clone());
        Ok(snap)
    }

    fn tool_snapshot(&mut self, args: &Value, now_ms: u64) -> Value {
        let since = args.get("since_seq").and_then(Value::as_u64);
        // Diff hanya bila snapshot asal masih disimpan persis;
        // selain itu kirim snapshot penuh, jangan diff karangan.
        let base = match (since, &self.last) {
            (Some(s), Some(last)) if last.seq == s => Some(last.clone()),
            _ => None,
        };
        match self.take_snapshot(now_ms) {
            Ok(snap) => {
                if let Some(base) = base {
                    let diff = diff_snapshots(&base, &snap);
                    tool_structured(diff.render_text(), diff.to_json())
                } else {
                    let structured = Value::obj(vec![
                        ("seq", Value::Num(snap.seq as f64)),
                        (
                            "elements",
                            Value::Arr(snap.elements.iter().map(|e| e.to_json()).collect()),
                        ),
                    ]);
                    tool_structured(snap.render_text(), structured)
                }
            }
            Err(e) => tool_text(format!("snapshot gagal teknis: {e}"), true),
        }
    }

    fn tool_lease(&mut self, args: &Value, now_ms: u64) -> Value {
        match args.get("action").and_then(Value::as_str) {
            Some("acquire") => {
                let holder = args
                    .get("holder")
                    .and_then(Value::as_str)
                    .unwrap_or("klien-mcp");
                let ttl = args
                    .get("ttl_ms")
                    .and_then(Value::as_u64)
                    .unwrap_or(LEASE_DEFAULT_TTL_MS);
                let presented = args.get("lease_token").and_then(Value::as_u64);
                match self.lease.acquire(holder, now_ms, ttl, presented) {
                    Ok(token) => tool_structured(
                        format!(
                            "lease dipegang {holder} token={token} kedaluwarsa_ms={}",
                            self.lease.expires_ms()
                        ),
                        Value::obj(vec![
                            ("lease_token", Value::Num(token as f64)),
                            ("expires_ms", Value::Num(self.lease.expires_ms() as f64)),
                            ("holder", Value::Str(holder.to_string())),
                        ]),
                    ),
                    Err(e) => tool_text(e, true),
                }
            }
            Some("release") => {
                let token = args.get("lease_token").and_then(Value::as_u64);
                match token {
                    Some(t) if self.lease.release(t) => tool_text("lease dilepas".into(), false),
                    _ => tool_text(
                        "lease_token tidak cocok; tidak ada yang dilepas".into(),
                        true,
                    ),
                }
            }
            _ => tool_text("action lease harus 'acquire' atau 'release'".into(), true),
        }
    }

    /// Selesaikan ref klien ke elemen segar terverifikasi.
    /// Urutan gerbang: lease dulu (kedaluwarsa = nol aksi,
    /// bahkan sebelum menyentuh backend), lalu seq/ref, lalu
    /// verifikasi ulang ID terhadap snapshot segar. Elemen
    /// hilang/berubah = ref basi, ditolak tanpa pengganti.
    fn resolve_fresh(
        &mut self,
        args: &Value,
        now_ms: u64,
        owner: bool,
    ) -> Result<SnapElement, String> {
        if !owner {
            let token = args.get("lease_token").and_then(Value::as_u64);
            if let Err(e) = self.lease.check(token, now_ms) {
                self.lease_rejected += 1;
                return Err(e);
            }
        }
        let last = self
            .last
            .clone()
            .ok_or("belum ada snapshot; panggil desktop_snapshot dulu")?;
        if let Some(seq) = args.get("snapshot_seq").and_then(Value::as_u64) {
            if seq != last.seq {
                self.stale_rejected += 1;
                return Err(format!(
                    "ref basi: snapshot_seq {seq} bukan snapshot terakhir {}; ambil snapshot ulang",
                    last.seq
                ));
            }
        }
        let target = if let Some(id) = args.get("id").and_then(Value::as_str) {
            last.by_id(id).cloned()
        } else if let Some(index) = args.get("ref").and_then(Value::as_u64) {
            last.by_index(index as usize).cloned()
        } else {
            return Err("beri 'ref' (nomor) atau 'id' (ID stabil) elemen".into());
        };
        let target = match target {
            Some(t) => t,
            None => {
                self.stale_rejected += 1;
                return Err(
                    "ref basi: elemen tidak ada di snapshot terakhir; ambil snapshot ulang, tidak ada elemen pengganti yang ditebak"
                        .into(),
                );
            }
        };
        // Verifikasi ulang terhadap keadaan segar: ID stabil
        // harus masih ada persis. Nama/role/leluhur berubah
        // berarti ID berubah dan elemen lama dianggap hilang.
        let fresh = self.take_snapshot(now_ms)?;
        match fresh.by_id(&target.id) {
            Some(el) if !el.raw.enabled => {
                // Elemen nonaktif (enabled==false) pada keadaan
                // segar ditolak sebelum aksi: klik/ketik ke
                // kontrol mati tidak pernah terkirim.
                self.stale_rejected += 1;
                Err(format!(
                    "elemen {} {:?} sedang nonaktif; tidak ada aksi yang dikirim, ambil snapshot ulang sesudah aktif",
                    target.id, target.raw.name
                ))
            }
            Some(el) => Ok(el.clone()),
            None => {
                self.stale_rejected += 1;
                Err(format!(
                    "ref basi: elemen {} {:?} hilang atau berubah sejak snapshot; tidak ada aksi yang dikirim",
                    target.id, target.raw.name
                ))
            }
        }
    }

    fn tool_click(&mut self, args: &Value, now_ms: u64, owner: bool) -> Value {
        match self.resolve_fresh(args, now_ms, owner) {
            Ok(el) => match self.backend.click(&el) {
                Ok(msg) => {
                    self.actions_executed += 1;
                    tool_text(
                        format!(
                            "klik [{}] {} {:?} id={}: {msg}",
                            el.index, el.raw.role, el.raw.name, el.id
                        ),
                        false,
                    )
                }
                Err(e) => tool_text(format!("klik gagal teknis: {e}"), true),
            },
            Err(e) => tool_text(e, true),
        }
    }

    fn tool_type(&mut self, args: &Value, now_ms: u64, owner: bool) -> Value {
        let text = match args.get("text").and_then(Value::as_str) {
            Some(t) => t.to_string(),
            None => return tool_text("argumen 'text' wajib string".into(), true),
        };
        match self.resolve_fresh(args, now_ms, owner) {
            Ok(el) => match self.backend.type_text(&el, &text) {
                Ok(msg) => {
                    self.actions_executed += 1;
                    tool_text(
                        format!(
                            "ketik {} karakter ke [{}] {} {:?} id={}: {msg}",
                            text.chars().count(),
                            el.index,
                            el.raw.role,
                            el.raw.name,
                            el.id
                        ),
                        false,
                    )
                }
                Err(e) => tool_text(format!("ketik gagal teknis: {e}"), true),
            },
            Err(e) => tool_text(e, true),
        }
    }

    /// Panggil tool sebagai klien MCP (lease berlaku).
    /// `Err(kode, pesan)` untuk galat protokol (tool tak dikenal,
    /// params bukan objek); hasil tool termasuk galat teknis
    /// adalah `Ok` dengan `isError`.
    pub fn call_tool(
        &mut self,
        name: &str,
        args: &Value,
        now_ms: u64,
    ) -> Result<Value, (i64, String)> {
        self.dispatch_tool(name, args, now_ms, false)
    }

    /// Jalur pemilik in-process: langsung jalan tanpa lease
    /// (lease bukan izin), tetap dengan verifikasi ref basi
    /// supaya klik tidak pernah mendarat di elemen yang salah.
    /// Tidak bisa dicapai dari JSON klien mana pun.
    pub fn call_as_owner(
        &mut self,
        name: &str,
        args: &Value,
        now_ms: u64,
    ) -> Result<Value, (i64, String)> {
        if matches!(name, "desktop_click" | "desktop_type") {
            self.lease.preempt_by_owner();
        }
        self.dispatch_tool(name, args, now_ms, true)
    }

    fn dispatch_tool(
        &mut self,
        name: &str,
        args: &Value,
        now_ms: u64,
        owner: bool,
    ) -> Result<Value, (i64, String)> {
        if !matches!(args, Value::Obj(_)) && !args.is_null() {
            return Err((-32602, "arguments harus objek".into()));
        }
        let empty = Value::Obj(Vec::new());
        let args = if args.is_null() { &empty } else { args };
        match name {
            "desktop_snapshot" => Ok(self.tool_snapshot(args, now_ms)),
            "desktop_lease" => Ok(self.tool_lease(args, now_ms)),
            "desktop_click" => Ok(self.tool_click(args, now_ms, owner)),
            "desktop_type" => Ok(self.tool_type(args, now_ms, owner)),
            other => Err((-32602, format!("tool tidak dikenal: {other}"))),
        }
    }

    /// Tangani satu pesan JSON-RPC. Notifikasi (tanpa `id`)
    /// tidak dibalas. Batch array ditolak: MCP tidak memakai
    /// batch JSON-RPC.
    pub fn handle_value(&mut self, msg: &Value, now_ms: u64) -> Option<Value> {
        let id = msg.get("id").cloned();
        let is_notification = id.is_none();
        let id = id.unwrap_or(Value::Null);
        let reply = |v: Value| if is_notification { None } else { Some(v) };
        if !matches!(msg, Value::Obj(_)) {
            return reply(rpc_error(&id, -32600, "pesan harus objek JSON-RPC"));
        }
        if msg.get("jsonrpc").and_then(Value::as_str) != Some("2.0") {
            return reply(rpc_error(&id, -32600, "field jsonrpc harus \"2.0\""));
        }
        let method = match msg.get("method").and_then(Value::as_str) {
            Some(m) => m.to_string(),
            None => return reply(rpc_error(&id, -32600, "field method wajib string")),
        };
        let params = msg.get("params").cloned().unwrap_or(Value::Null);
        match method.as_str() {
            "initialize" => {
                let asked = params
                    .get("protocolVersion")
                    .and_then(Value::as_str)
                    .unwrap_or("");
                let version = if MCP_PROTOCOL_VERSIONS.contains(&asked) {
                    asked
                } else {
                    MCP_PROTOCOL_VERSIONS[MCP_PROTOCOL_VERSIONS.len() - 1]
                };
                reply(rpc_result(
                    &id,
                    Value::obj(vec![
                        ("protocolVersion", Value::Str(version.to_string())),
                        (
                            "capabilities",
                            Value::obj(vec![("tools", Value::obj(vec![]))]),
                        ),
                        (
                            "serverInfo",
                            Value::obj(vec![
                                ("name", Value::Str("semar".into())),
                                ("version", Value::Str(env!("CARGO_PKG_VERSION").into())),
                            ]),
                        ),
                    ]),
                ))
            }
            "ping" => reply(rpc_result(&id, Value::obj(vec![]))),
            "tools/list" => reply(rpc_result(&id, tool_definitions())),
            "tools/call" => {
                let name = match params.get("name").and_then(Value::as_str) {
                    Some(n) => n.to_string(),
                    None => {
                        return reply(rpc_error(&id, -32602, "params.name wajib string"));
                    }
                };
                let args = params.get("arguments").cloned().unwrap_or(Value::Null);
                match self.call_tool(&name, &args, now_ms) {
                    Ok(result) => reply(rpc_result(&id, result)),
                    Err((code, message)) => reply(rpc_error(&id, code, &message)),
                }
            }
            other if other.starts_with("notifications/") => None,
            other => reply(rpc_error(
                &id,
                -32601,
                &format!("method tidak dikenal: {other}"),
            )),
        }
    }

    /// Tangani satu baris stdio. Baris kosong diabaikan; JSON
    /// rusak dibalas galat parse -32700 dengan id null.
    pub fn handle_line(&mut self, line: &str, now_ms: u64) -> Option<String> {
        let line = line.trim();
        if line.is_empty() {
            return None;
        }
        if line.len() > MAX_MESSAGE_BYTES {
            return Some(
                rpc_error(&Value::Null, -32700, "pesan melewati batas ukuran").to_string_compact(),
            );
        }
        match json::parse(line) {
            Ok(msg) => self
                .handle_value(&msg, now_ms)
                .map(|v| v.to_string_compact()),
            Err(e) => Some(rpc_error(&Value::Null, -32700, &e).to_string_compact()),
        }
    }
}

/// Satu baris masukan stdio yang sudah dibatasi ukurannya.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum BoundedLine {
    /// Baris utuh dalam batas (tanpa `\n`, `\r` ujung dibuang).
    Line(String),
    /// Baris melewati batas byte; dilaporkan begitu batas
    /// terlampaui, sebelum newline tiba, dan sisa baris yang
    /// sama dibuang tanpa ditampung.
    TooLong,
    /// Baris dalam batas tetapi bukan UTF-8 sah.
    InvalidUtf8,
}

/// Pembaca baris berbatas keras untuk stdin MCP. Berbeda dari
/// `BufRead::lines`, baris raksasa tidak pernah ditampung utuh:
/// begitu isinya melewati batas, [`BoundedLine::TooLong`]
/// dikembalikan seketika dan sisa baris itu dibuang potong demi
/// potong sampai newline, sehingga baris sah berikutnya tetap
/// diproses dan memori tidak pernah tumbuh mengikuti masukan.
pub struct BoundedLines<R: BufRead> {
    reader: R,
    limit: usize,
    discarding: bool,
}

impl<R: BufRead> BoundedLines<R> {
    pub fn new(reader: R) -> Self {
        Self::with_limit(reader, MAX_MESSAGE_BYTES)
    }

    pub fn with_limit(reader: R, limit: usize) -> Self {
        Self {
            reader,
            limit,
            discarding: false,
        }
    }

    /// Baris berikutnya; `Ok(None)` di EOF bersih.
    pub fn next_line(&mut self) -> std::io::Result<Option<BoundedLine>> {
        let mut buf: Vec<u8> = Vec::new();
        loop {
            let chunk = self.reader.fill_buf()?;
            if chunk.is_empty() {
                // EOF: sisa baris raksasa yang dibuang selesai,
                // baris parsial terakhir tetap diserahkan.
                self.discarding = false;
                if buf.is_empty() {
                    return Ok(None);
                }
                return Ok(Some(finish_bounded_line(buf)));
            }
            if self.discarding {
                match chunk.iter().position(|&b| b == b'\n') {
                    Some(pos) => {
                        self.reader.consume(pos + 1);
                        self.discarding = false;
                    }
                    None => {
                        let n = chunk.len();
                        self.reader.consume(n);
                    }
                }
                continue;
            }
            match chunk.iter().position(|&b| b == b'\n') {
                Some(pos) => {
                    let total = buf.len() + pos;
                    let ends_cr = if pos > 0 {
                        chunk[pos - 1] == b'\r'
                    } else {
                        buf.last() == Some(&b'\r')
                    };
                    let effective = total - usize::from(ends_cr);
                    if effective <= self.limit {
                        buf.extend_from_slice(&chunk[..pos]);
                    }
                    self.reader.consume(pos + 1);
                    if effective > self.limit {
                        return Ok(Some(BoundedLine::TooLong));
                    }
                    return Ok(Some(finish_bounded_line(buf)));
                }
                None => {
                    let total = buf.len() + chunk.len();
                    // Tepat batas+1 dengan `\r` terakhir masih bisa
                    // jadi baris tepat-batas berujung CRLF; tunggu
                    // potongan berikutnya sebelum menolak.
                    let maybe_crlf = total == self.limit + 1 && chunk.last() == Some(&b'\r');
                    if total > self.limit && !maybe_crlf {
                        let n = chunk.len();
                        self.reader.consume(n);
                        self.discarding = true;
                        return Ok(Some(BoundedLine::TooLong));
                    }
                    buf.extend_from_slice(chunk);
                    let n = chunk.len();
                    self.reader.consume(n);
                }
            }
        }
    }
}

fn finish_bounded_line(mut buf: Vec<u8>) -> BoundedLine {
    if buf.last() == Some(&b'\r') {
        buf.pop();
    }
    match String::from_utf8(buf) {
        Ok(line) => BoundedLine::Line(line),
        Err(_) => BoundedLine::InvalidUtf8,
    }
}

/// Balasan galat JSON-RPC untuk baris yang ditolak pembaca
/// terbatas (terlalu panjang / bukan UTF-8), id null karena
/// pesan aslinya memang tidak pernah utuh terbaca.
pub fn bounded_line_error(line: &BoundedLine) -> Option<String> {
    match line {
        BoundedLine::Line(_) => None,
        BoundedLine::TooLong => Some(
            rpc_error(
                &Value::Null,
                -32700,
                &format!("pesan melewati batas ukuran {MAX_MESSAGE_BYTES} byte per baris"),
            )
            .to_string_compact(),
        ),
        BoundedLine::InvalidUtf8 => {
            Some(rpc_error(&Value::Null, -32700, "pesan bukan UTF-8 sah").to_string_compact())
        }
    }
}

/// Lingkaran stdio MCP: satu pesan JSON per baris masuk, satu
/// balasan per baris keluar, log TIDAK pernah ke stdout ini.
/// Berhenti bersih di EOF. Mengembalikan jumlah balasan terkirim.
pub fn run_stdio<B: DesktopBackend, R: BufRead, W: Write>(
    server: &mut McpTransportServer<B>,
    reader: R,
    mut writer: W,
    mut now_ms: impl FnMut() -> u64,
) -> std::io::Result<usize> {
    let mut lines = BoundedLines::new(reader);
    let mut sent = 0usize;
    while let Some(line) = lines.next_line()? {
        let reply = match &line {
            BoundedLine::Line(text) => server.handle_line(text, now_ms()),
            rejected => bounded_line_error(rejected),
        };
        if let Some(reply) = reply {
            writer.write_all(reply.as_bytes())?;
            writer.write_all(b"\n")?;
            writer.flush()?;
            sent += 1;
        }
    }
    Ok(sent)
}

// ----------------------------------------------------------------
// HTTP loopback: validasi Host/Origin/Bearer anti DNS-rebinding
// ----------------------------------------------------------------

/// Penolakan HTTP dengan status yang jujur.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct HttpReject {
    pub status: u16,
    pub reason: String,
}

impl HttpReject {
    fn new(status: u16, reason: impl Into<String>) -> Self {
        Self {
            status,
            reason: reason.into(),
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct HttpHead {
    pub method: String,
    pub path: String,
    pub headers: Vec<(String, String)>,
    pub content_length: usize,
}

impl HttpHead {
    pub fn header(&self, name: &str) -> Option<&str> {
        self.headers
            .iter()
            .find(|(k, _)| k.eq_ignore_ascii_case(name))
            .map(|(_, v)| v.as_str())
    }
    fn header_count(&self, name: &str) -> usize {
        self.headers
            .iter()
            .filter(|(k, _)| k.eq_ignore_ascii_case(name))
            .count()
    }
}

/// Parse kepala HTTP/1.1 sampai baris kosong. Mengembalikan
/// kepala + panjang byte kepala (body mulai sesudahnya).
pub fn parse_http_head(bytes: &[u8]) -> Result<(HttpHead, usize), HttpReject> {
    // Cari akhir kepala di byte mentah dan dekode HANYA kepala:
    // byte body yang sudah menempel di buffer yang sama (termasuk
    // UTF-8 terpotong di batas baca) tidak boleh meracuni parse
    // kepala; body dinilai terpisah sesudahnya.
    let end = bytes
        .windows(4)
        .position(|w| w == b"\r\n\r\n")
        .map(|i| i + 4)
        .ok_or_else(|| HttpReject::new(400, "kepala HTTP belum lengkap"))?;
    let text = std::str::from_utf8(&bytes[..end])
        .map_err(|_| HttpReject::new(400, "kepala HTTP bukan UTF-8"))?;
    if end > MAX_HTTP_HEAD_BYTES {
        return Err(HttpReject::new(431, "kepala HTTP melewati batas"));
    }
    let mut lines = text[..end].split("\r\n");
    let request_line = lines.next().unwrap_or("");
    let mut parts = request_line.split(' ');
    let method = parts.next().unwrap_or("").to_string();
    let path = parts.next().unwrap_or("").to_string();
    let version = parts.next().unwrap_or("");
    if method.is_empty()
        || path.is_empty()
        || !version.starts_with("HTTP/1.")
        || parts.next().is_some()
    {
        return Err(HttpReject::new(400, "baris permintaan HTTP tidak valid"));
    }
    let mut headers = Vec::new();
    for line in lines {
        if line.is_empty() {
            break;
        }
        // Lipatan header (obs-fold) ditolak: parser ambigu
        // adalah celah smuggling klasik.
        if line.starts_with(' ') || line.starts_with('\t') {
            return Err(HttpReject::new(400, "lipatan header tidak diterima"));
        }
        let (name, value) = line
            .split_once(':')
            .ok_or_else(|| HttpReject::new(400, "header tanpa titik dua"))?;
        let name = name.trim();
        if name.is_empty()
            || !name
                .chars()
                .all(|c| c.is_ascii_alphanumeric() || c == '-' || c == '_')
        {
            return Err(HttpReject::new(400, "nama header tidak valid"));
        }
        headers.push((name.to_string(), value.trim().to_string()));
    }
    let mut head = HttpHead {
        method,
        path,
        headers,
        content_length: 0,
    };
    if let Some(cl) = head.header("content-length") {
        // Hanya digit desimal polos: tanda +/-, spasi dalam,
        // dan bentuk lain yang diterima parser longgar adalah
        // bahan smuggling antar-parser.
        if cl.is_empty() || !cl.bytes().all(|b| b.is_ascii_digit()) {
            return Err(HttpReject::new(400, "Content-Length tidak valid"));
        }
        head.content_length = cl
            .parse::<usize>()
            .map_err(|_| HttpReject::new(400, "Content-Length tidak valid"))?;
    }
    Ok((head, end))
}

/// Host loopback persis: `127.0.0.1`, `localhost`, `[::1]`,
/// masing-masing boleh berport. Bentuk lain — termasuk nama
/// DNS yang kebetulan resolve ke loopback (DNS-rebinding),
/// `localhost.` bertitik akhir, userinfo `@`, atau port
/// bukan angka — ditolak.
pub fn is_loopback_host(host: &str) -> bool {
    let host = host.trim();
    if host.is_empty() || host.contains('@') || host.contains(char::is_whitespace) {
        return false;
    }
    let (name, port) = if let Some(rest) = host.strip_prefix('[') {
        match rest.split_once(']') {
            Some((inside, "")) => (inside, None),
            Some((inside, after)) => match after.strip_prefix(':') {
                Some(p) => (inside, Some(p)),
                None => return false,
            },
            None => return false,
        }
    } else {
        match host.rsplit_once(':') {
            Some((name, p)) if !name.contains(':') => (name, Some(p)),
            _ => (host, None),
        }
    };
    if let Some(p) = port {
        if p.is_empty() || !p.chars().all(|c| c.is_ascii_digit()) {
            return false;
        }
        match p.parse::<u32>() {
            Ok(v) if v <= 65_535 => {}
            _ => return false,
        }
    }
    matches!(name, "127.0.0.1" | "localhost" | "::1")
}

/// Origin loopback persis: `http://127.0.0.1[:port]` dan
/// kawan-kawannya, tanpa path/query/fragment. Origin `null`
/// (dokumen sandbox/file) ditolak.
pub fn is_loopback_origin(origin: &str) -> bool {
    let origin = origin.trim();
    if origin == "null" || origin.is_empty() {
        return false;
    }
    let rest = match origin
        .strip_prefix("http://")
        .or_else(|| origin.strip_prefix("https://"))
    {
        Some(r) => r,
        None => return false,
    };
    if rest.contains('/') || rest.contains('?') || rest.contains('#') {
        return false;
    }
    is_loopback_host(rest)
}

fn constant_time_eq(a: &[u8], b: &[u8]) -> bool {
    if a.len() != b.len() {
        return false;
    }
    let mut diff = 0u8;
    for i in 0..a.len() {
        diff |= a[i] ^ b[i];
    }
    diff == 0
}

/// `application/json` persis + parameter sah opsional.
pub fn is_exact_json_content_type(value: &str) -> bool {
    let mut parts = value.split(';');
    let media = parts.next().unwrap_or("").trim();
    if !media.eq_ignore_ascii_case("application/json") {
        return false;
    }
    for param in parts {
        let param = param.trim();
        let Some((name, val)) = param.split_once('=') else {
            return false;
        };
        let name = name.trim();
        let val = val.trim().trim_matches('"');
        if name.is_empty()
            || val.is_empty()
            || !name
                .bytes()
                .all(|b| b.is_ascii_alphanumeric() || b == b'-' || b == b'_')
            || val.bytes().any(|b| b <= 0x20 || b == 0x7f)
        {
            return false;
        }
    }
    true
}

/// Body galat HTTP sebagai JSON sah: pesan di-escape aturan
/// JSON (kutip, backslash, baris baru, kontrol, unicode),
/// bukan format Debug Rust yang bisa menghasilkan `\\u{b}`.
pub fn http_error_body(reason: &str) -> String {
    json::Value::obj(vec![("error", json::Value::Str(reason.to_string()))]).to_string_compact()
}

/// Validasi satu permintaan HTTP MCP loopback. Semua syarat
/// harus lolos SEBELUM body dibaca/diproses:
/// - hanya `POST /mcp` persis (token tidak pernah di URL),
/// - Host loopback persis (anti DNS-rebinding),
/// - Origin, bila ada, loopback persis; Origin absen hanya
///   diterima bersama Bearer yang benar (klien native MCP
///   memang tidak mengirim Origin — Bearer tetap wajib),
/// - `Authorization: Bearer <token>` cocok waktu-konstan,
/// - Content-Type JSON, Content-Length dalam batas, tanpa
///   Transfer-Encoding, tanpa header ganda yang ambigu.
pub fn validate_http_request(head: &HttpHead, expected_bearer: &str) -> Result<(), HttpReject> {
    if expected_bearer.is_empty() {
        return Err(HttpReject::new(500, "token Bearer server belum dipasang"));
    }
    if head.method != "POST" {
        return Err(HttpReject::new(405, "hanya POST yang diterima"));
    }
    if head.path != "/mcp" {
        return Err(HttpReject::new(404, "hanya path /mcp yang dilayani"));
    }
    for name in [
        "host",
        "origin",
        "authorization",
        "content-length",
        "content-type",
    ] {
        if head.header_count(name) > 1 {
            return Err(HttpReject::new(
                400,
                format!("header {name} ganda tidak diterima"),
            ));
        }
    }
    if head.header("transfer-encoding").is_some() {
        return Err(HttpReject::new(
            400,
            "Transfer-Encoding tidak diterima; pakai Content-Length",
        ));
    }
    let host = head
        .header("host")
        .ok_or_else(|| HttpReject::new(400, "header Host wajib"))?;
    if !is_loopback_host(host) {
        return Err(HttpReject::new(
            403,
            "Host bukan loopback persis; ditolak anti DNS-rebinding",
        ));
    }
    if let Some(origin) = head.header("origin") {
        if !is_loopback_origin(origin) {
            return Err(HttpReject::new(
                403,
                "Origin bukan loopback persis; ditolak anti DNS-rebinding",
            ));
        }
    }
    let auth = head
        .header("authorization")
        .ok_or_else(|| HttpReject::new(401, "Authorization Bearer wajib"))?;
    let presented = auth
        .strip_prefix("Bearer ")
        .ok_or_else(|| HttpReject::new(401, "skema Authorization harus Bearer"))?;
    if !constant_time_eq(presented.as_bytes(), expected_bearer.as_bytes()) {
        return Err(HttpReject::new(401, "token Bearer tidak cocok"));
    }
    // Tepat `application/json` (huruf besar/kecil bebas),
    // boleh diikuti parameter `; nama=nilai` yang sah.
    // `application/jsonp`, `application/jsonx`, suffix
    // `+json`, dan parameter kosong/rusak ditolak.
    let content_type = head.header("content-type").unwrap_or("");
    if !is_exact_json_content_type(content_type) {
        return Err(HttpReject::new(415, "Content-Type harus application/json"));
    }
    if head.content_length > MAX_MESSAGE_BYTES {
        return Err(HttpReject::new(413, "body melewati batas ukuran pesan"));
    }
    Ok(())
}

/// Ikat listener HANYA di 127.0.0.1. Tidak ada pilihan bind
/// 0.0.0.0 di modul ini; membuka ke LAN adalah keputusan
/// terpisah yang tidak diambil diam-diam di sini.
pub fn bind_loopback(port: u16) -> std::io::Result<TcpListener> {
    TcpListener::bind(("127.0.0.1", port))
}

fn http_response(status: u16, body: &str) -> Vec<u8> {
    let reason = match status {
        200 => "OK",
        202 => "Accepted",
        400 => "Bad Request",
        401 => "Unauthorized",
        403 => "Forbidden",
        404 => "Not Found",
        405 => "Method Not Allowed",
        408 => "Request Timeout",
        413 => "Payload Too Large",
        415 => "Unsupported Media Type",
        431 => "Request Header Fields Too Large",
        _ => "Error",
    };
    format!(
        "HTTP/1.1 {status} {reason}\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}",
        body.len()
    )
    .into_bytes()
}

/// Sisa waktu sampai deadline total; None bila sudah lewat.
fn remaining_until(deadline: Instant) -> Option<Duration> {
    deadline
        .checked_duration_since(Instant::now())
        .filter(|d| !d.is_zero())
}

/// Tutup koneksi dengan sopan: shutdown tulis lalu kuras sisa
/// byte klien sebentar. Menutup soket dengan body belum terbaca
/// memicu RST yang bisa menghapus respons penolakan di klien.
/// Kuras tidak pernah melewati deadline total koneksi.
fn finish_connection(stream: &mut TcpStream, deadline: Instant) {
    use std::net::Shutdown;
    let _ = stream.shutdown(Shutdown::Write);
    let mut sink = [0u8; 4096];
    let mut drained = 0usize;
    while let Some(remaining) = remaining_until(deadline) {
        let _ = stream.set_read_timeout(Some(remaining.min(Duration::from_millis(200))));
        match stream.read(&mut sink) {
            Ok(0) => break,
            Ok(n) => {
                drained += n;
                if drained > MAX_MESSAGE_BYTES {
                    break;
                }
            }
            Err(_) => break,
        }
    }
}

/// Tulis respons dalam sisa deadline lalu tutup sopan.
fn respond_and_finish(
    stream: &mut TcpStream,
    status: u16,
    body: &str,
    deadline: Instant,
) -> std::io::Result<u16> {
    // Sesudah deadline pun respons penolakan tetap dicoba
    // dengan grace tulis terbatas 100 ms, bukan tutup diam;
    // total koneksi tetap terikat deadline + grace ini.
    let write_budget = remaining_until(deadline).unwrap_or(Duration::from_millis(100));
    let _ = stream.set_write_timeout(Some(write_budget));
    let _ = stream.write_all(&http_response(status, body));
    finish_connection(stream, deadline);
    Ok(status)
}

/// Layani satu koneksi HTTP MCP dengan deadline total bawaan
/// `HTTP_CONNECTION_DEADLINE`.
pub fn serve_http_connection<B: DesktopBackend>(
    stream: TcpStream,
    server: &mut McpTransportServer<B>,
    expected_bearer: &str,
    now_ms: u64,
) -> std::io::Result<u16> {
    serve_http_connection_with_deadline(
        stream,
        server,
        expected_bearer,
        now_ms,
        HTTP_CONNECTION_DEADLINE,
    )
}

/// Layani satu koneksi HTTP MCP: baca kepala terbatas, validasi
/// penuh, baca body persis Content-Length, proses JSON-RPC,
/// balas, tutup. Notifikasi dibalas 202 tanpa body. Seluruhnya
/// di bawah satu deadline total `budget`: tetes byte kepala/
/// body tidak mereset batas, dan body bukan UTF-8 ditolak 400
/// utuh (tidak pernah diteruskan lossy ke pemroses JSON-RPC).
pub fn serve_http_connection_with_deadline<B: DesktopBackend>(
    mut stream: TcpStream,
    server: &mut McpTransportServer<B>,
    expected_bearer: &str,
    now_ms: u64,
    budget: Duration,
) -> std::io::Result<u16> {
    let deadline = Instant::now() + budget;
    let mut buf: Vec<u8> = Vec::new();
    let mut chunk = [0u8; 4096];
    let (head, head_len) = loop {
        if buf.len() > MAX_HTTP_HEAD_BYTES {
            let reject = HttpReject::new(431, "kepala HTTP melewati batas");
            return respond_and_finish(
                &mut stream,
                reject.status,
                &http_error_body(&reject.reason),
                deadline,
            );
        }
        match parse_http_head(&buf) {
            Ok(parsed) => break parsed,
            Err(e) if e.reason.contains("belum lengkap") => {
                let Some(remaining) = remaining_until(deadline) else {
                    return respond_and_finish(
                        &mut stream,
                        408,
                        &http_error_body("deadline total koneksi terlampaui"),
                        deadline,
                    );
                };
                let _ = stream.set_read_timeout(Some(remaining));
                match stream.read(&mut chunk) {
                    Ok(0) => return Ok(400),
                    Ok(n) => buf.extend_from_slice(&chunk[..n]),
                    Err(_) if remaining_until(deadline).is_none() => {
                        return respond_and_finish(
                            &mut stream,
                            408,
                            &http_error_body("deadline total koneksi terlampaui"),
                            deadline,
                        );
                    }
                    Err(e) => return Err(e),
                }
            }
            Err(e) => {
                return respond_and_finish(
                    &mut stream,
                    e.status,
                    &http_error_body(&e.reason),
                    deadline,
                );
            }
        }
    };
    if let Err(e) = validate_http_request(&head, expected_bearer) {
        return respond_and_finish(&mut stream, e.status, &http_error_body(&e.reason), deadline);
    }
    let mut body = buf[head_len..].to_vec();
    while body.len() < head.content_length {
        let Some(remaining) = remaining_until(deadline) else {
            return respond_and_finish(
                &mut stream,
                408,
                &http_error_body("deadline total koneksi terlampaui"),
                deadline,
            );
        };
        let _ = stream.set_read_timeout(Some(remaining));
        match stream.read(&mut chunk) {
            Ok(0) => break,
            Ok(n) => body.extend_from_slice(&chunk[..n]),
            Err(_) if remaining_until(deadline).is_none() => {
                return respond_and_finish(
                    &mut stream,
                    408,
                    &http_error_body("deadline total koneksi terlampaui"),
                    deadline,
                );
            }
            Err(_) => break,
        }
    }
    if body.len() < head.content_length {
        // Body terpotong (kurang dari Content-Length, termasuk
        // kurang satu byte): 400 dan TIDAK diteruskan ke
        // pemroses JSON-RPC, walau potongannya kebetulan JSON
        // sah. Meneruskannya mengundang smuggling antar-parser.
        let reject = HttpReject::new(400, "body terpotong dari Content-Length");
        return respond_and_finish(
            &mut stream,
            reject.status,
            &http_error_body(&reject.reason),
            deadline,
        );
    }
    body.truncate(head.content_length);
    // Body wajib UTF-8 persis: from_utf8_lossy akan mengubah
    // byte rusak jadi karakter pengganti dan bisa meloloskan
    // dokumen yang bukan yang dikirim klien.
    let text = match String::from_utf8(body) {
        Ok(text) => text,
        Err(_) => {
            let reject = HttpReject::new(400, "body bukan UTF-8 sah");
            return respond_and_finish(
                &mut stream,
                reject.status,
                &http_error_body(&reject.reason),
                deadline,
            );
        }
    };
    match server.handle_line(&text, now_ms) {
        Some(reply) => respond_and_finish(&mut stream, 200, &reply, deadline),
        None => respond_and_finish(&mut stream, 202, "", deadline),
    }
}
