//! Klien MCP (stdio JSON-RPC) + pola A2A, nol dependensi.
//!
//! Isi modul:
//! - [`Json`]: parser/penulis JSON kecil dengan batas kedalaman dan
//!   ukuran, plus serialisasi kanonik (kunci objek terurut) untuk
//!   bahan hash yang stabil.
//! - SHA-256 sendiri untuk pin hash deskripsi tool: deskripsi tool
//!   yang berubah diam-diam sesudah pertama kali dilihat (rug-pull)
//!   terdeteksi dan `act` ditolak sampai pin diperbarui sadar lewat
//!   [`ToolPins::repin`].
//! - [`McpClient`]: JSON-RPC 2.0 per baris di atas transport apa pun
//!   ([`Transport`]); [`StdioTransport`] menjalankan server MCP
//!   sebagai proses anak dengan batas waktu baca. Id permintaan
//!   monotonik, id balasan wajib cocok, balasan terlambat/asing
//!   ditolak.
//! - Pola **observe → find → act → verify**: baca keadaan, temukan
//!   sasaran, bertindak sekali, lalu buktikan hasilnya dari bacaan
//!   ulang. Flow hanya jalan bila semua tool-nya (observe/find/
//!   act/verify) ada di allowlist, pin hash tiap tool cocok dengan
//!   deskripsi segar tools/list, dan budget cukup; kunci idempotency membuat pengulangan
//!   permintaan yang sama tidak bertindak dua kali dan tidak
//!   menagih budget dua kali. Verifikasi gagal tidak memicu `act`
//!   ulang otomatis.
//! - A2A: [`AgentCard`] (JSON, sidik jari hash) dan siklus hidup
//!   tugas [`TaskState`] dengan transisi ilegal ditolak, allowlist
//!   agen, budget, dan idempotency pengiriman tugas.
//!
//! Modul ini tidak membuka jaringan sendiri; transport A2A milik
//! pemanggil. Semua keputusan lokal dan deterministik.

use std::collections::{BTreeMap, BTreeSet};
use std::fmt;
use std::io::{BufRead, BufReader, Write};
use std::process::{Child, ChildStdin, Command, Stdio};
use std::sync::mpsc;
use std::time::Duration;

// ---------------------------------------------------------------------
// JSON kecil
// ---------------------------------------------------------------------

/// Batas ukuran satu pesan JSON-RPC / dokumen JSON.
pub const MAX_JSON_BYTES: usize = 1_048_576;
/// Batas kedalaman sarang JSON.
pub const MAX_JSON_DEPTH: usize = 64;

#[derive(Debug, Clone, PartialEq)]
pub enum Json {
    Null,
    Bool(bool),
    Num(f64),
    Str(String),
    Arr(Vec<Json>),
    Obj(Vec<(String, Json)>),
}

impl Json {
    pub fn obj(pairs: Vec<(&str, Json)>) -> Json {
        Json::Obj(pairs.into_iter().map(|(k, v)| (k.to_string(), v)).collect())
    }

    pub fn get(&self, key: &str) -> Option<&Json> {
        match self {
            Json::Obj(pairs) => pairs.iter().find(|(k, _)| k == key).map(|(_, v)| v),
            _ => None,
        }
    }

    pub fn as_str(&self) -> Option<&str> {
        match self {
            Json::Str(s) => Some(s),
            _ => None,
        }
    }

    pub fn as_arr(&self) -> Option<&[Json]> {
        match self {
            Json::Arr(a) => Some(a),
            _ => None,
        }
    }

    pub fn as_num(&self) -> Option<f64> {
        match self {
            Json::Num(n) => Some(*n),
            _ => None,
        }
    }

    pub fn as_bool(&self) -> Option<bool> {
        match self {
            Json::Bool(b) => Some(*b),
            _ => None,
        }
    }

    /// Serialisasi biasa (urutan kunci dipertahankan).
    pub fn to_string_compact(&self) -> String {
        let mut out = String::new();
        self.write(&mut out, false);
        out
    }

    /// Serialisasi kanonik: kunci objek terurut rekursif, tanpa
    /// spasi. Dua dokumen yang sama isinya selalu sama byte-nya,
    /// berapa pun urutan kunci asalnya — bahan pin hash.
    pub fn to_canonical(&self) -> String {
        let mut out = String::new();
        self.write(&mut out, true);
        out
    }

    fn write(&self, out: &mut String, canonical: bool) {
        self.write_depth(out, canonical, 0);
    }

    fn write_depth(&self, out: &mut String, canonical: bool, depth: usize) {
        if depth > MAX_JSON_DEPTH {
            out.push_str("null");
            return;
        }
        match self {
            Json::Null => out.push_str("null"),
            Json::Bool(true) => out.push_str("true"),
            Json::Bool(false) => out.push_str("false"),
            Json::Num(n) => {
                if n.is_finite() && *n == n.trunc() && n.abs() < 9.007_199_254_740_992e15 {
                    out.push_str(&format!("{}", *n as i64));
                } else if n.is_finite() {
                    out.push_str(&format!("{n}"));
                } else {
                    out.push_str("null");
                }
            }
            Json::Str(s) => write_json_string(out, s),
            Json::Arr(items) => {
                out.push('[');
                for (i, item) in items.iter().enumerate() {
                    if i > 0 {
                        out.push(',');
                    }
                    item.write_depth(out, canonical, depth + 1);
                }
                out.push(']');
            }
            Json::Obj(pairs) => {
                let mut ordered: Vec<&(String, Json)> = pairs.iter().collect();
                if canonical {
                    ordered.sort_by(|a, b| a.0.cmp(&b.0));
                }
                out.push('{');
                for (i, (k, v)) in ordered.iter().enumerate() {
                    if i > 0 {
                        out.push(',');
                    }
                    write_json_string(out, k);
                    out.push(':');
                    v.write_depth(out, canonical, depth + 1);
                }
                out.push('}');
            }
        }
    }

    pub fn parse(input: &str) -> Result<Json, McpError> {
        if input.len() > MAX_JSON_BYTES {
            return Err(McpError::TooLarge(input.len()));
        }
        let bytes = input.as_bytes();
        let mut p = Parser { bytes, pos: 0 };
        p.skip_ws();
        let value = p.value(0)?;
        p.skip_ws();
        if p.pos != bytes.len() {
            return Err(McpError::BadJson(format!(
                "sisa byte sesudah dokumen di posisi {}",
                p.pos
            )));
        }
        Ok(value)
    }
}

fn write_json_string(out: &mut String, s: &str) {
    out.push('"');
    for c in s.chars() {
        match c {
            '"' => out.push_str("\\\""),
            '\\' => out.push_str("\\\\"),
            '\n' => out.push_str("\\n"),
            '\r' => out.push_str("\\r"),
            '\t' => out.push_str("\\t"),
            '\u{08}' => out.push_str("\\b"),
            '\u{0c}' => out.push_str("\\f"),
            c if (c as u32) < 0x20 => out.push_str(&format!("\\u{:04x}", c as u32)),
            c => out.push(c),
        }
    }
    out.push('"');
}

struct Parser<'a> {
    bytes: &'a [u8],
    pos: usize,
}

impl<'a> Parser<'a> {
    fn peek(&self) -> Option<u8> {
        self.bytes.get(self.pos).copied()
    }

    fn skip_ws(&mut self) {
        while matches!(self.peek(), Some(b' ' | b'\t' | b'\n' | b'\r')) {
            self.pos += 1;
        }
    }

    fn expect(&mut self, byte: u8) -> Result<(), McpError> {
        if self.peek() == Some(byte) {
            self.pos += 1;
            Ok(())
        } else {
            Err(McpError::BadJson(format!(
                "mengharap {:?} di posisi {}",
                byte as char, self.pos
            )))
        }
    }

    fn literal(&mut self, lit: &str) -> Result<(), McpError> {
        if self.bytes[self.pos..].starts_with(lit.as_bytes()) {
            self.pos += lit.len();
            Ok(())
        } else {
            Err(McpError::BadJson(format!(
                "literal tidak dikenal di posisi {}",
                self.pos
            )))
        }
    }

    fn value(&mut self, depth: usize) -> Result<Json, McpError> {
        if depth > MAX_JSON_DEPTH {
            return Err(McpError::BadJson("sarang JSON terlalu dalam".into()));
        }
        match self.peek() {
            Some(b'{') => {
                self.pos += 1;
                let mut pairs = Vec::new();
                self.skip_ws();
                if self.peek() == Some(b'}') {
                    self.pos += 1;
                    return Ok(Json::Obj(pairs));
                }
                loop {
                    self.skip_ws();
                    let key = match self.value(depth + 1)? {
                        Json::Str(s) => s,
                        _ => return Err(McpError::BadJson("kunci objek bukan string".into())),
                    };
                    self.skip_ws();
                    self.expect(b':')?;
                    self.skip_ws();
                    let val = self.value(depth + 1)?;
                    if pairs.iter().any(|(k, _)| *k == key) {
                        return Err(McpError::BadJson(format!("kunci objek dobel: {key:?}")));
                    }
                    pairs.push((key, val));
                    self.skip_ws();
                    match self.peek() {
                        Some(b',') => self.pos += 1,
                        Some(b'}') => {
                            self.pos += 1;
                            return Ok(Json::Obj(pairs));
                        }
                        _ => {
                            return Err(McpError::BadJson(format!(
                                "mengharap , atau }} di posisi {}",
                                self.pos
                            )))
                        }
                    }
                }
            }
            Some(b'[') => {
                self.pos += 1;
                let mut items = Vec::new();
                self.skip_ws();
                if self.peek() == Some(b']') {
                    self.pos += 1;
                    return Ok(Json::Arr(items));
                }
                loop {
                    self.skip_ws();
                    items.push(self.value(depth + 1)?);
                    self.skip_ws();
                    match self.peek() {
                        Some(b',') => self.pos += 1,
                        Some(b']') => {
                            self.pos += 1;
                            return Ok(Json::Arr(items));
                        }
                        _ => {
                            return Err(McpError::BadJson(format!(
                                "mengharap , atau ] di posisi {}",
                                self.pos
                            )))
                        }
                    }
                }
            }
            Some(b'"') => Ok(Json::Str(self.string()?)),
            Some(b't') => {
                self.literal("true")?;
                Ok(Json::Bool(true))
            }
            Some(b'f') => {
                self.literal("false")?;
                Ok(Json::Bool(false))
            }
            Some(b'n') => {
                self.literal("null")?;
                Ok(Json::Null)
            }
            Some(b'-' | b'0'..=b'9') => self.number(),
            other => Err(McpError::BadJson(format!(
                "byte tak terduga {:?} di posisi {}",
                other.map(|b| b as char),
                self.pos
            ))),
        }
    }

    fn hex4(&mut self) -> Result<u32, McpError> {
        let mut value: u32 = 0;
        for _ in 0..4 {
            let b = self
                .peek()
                .ok_or_else(|| McpError::BadJson("escape \\u terpotong".into()))?;
            let digit = (b as char)
                .to_digit(16)
                .ok_or_else(|| McpError::BadJson("digit hex tidak sah".into()))?;
            value = value * 16 + digit;
            self.pos += 1;
        }
        Ok(value)
    }

    fn string(&mut self) -> Result<String, McpError> {
        self.expect(b'"')?;
        let mut out = String::new();
        loop {
            let b = self
                .peek()
                .ok_or_else(|| McpError::BadJson("string tidak tertutup".into()))?;
            match b {
                b'"' => {
                    self.pos += 1;
                    return Ok(out);
                }
                b'\\' => {
                    self.pos += 1;
                    let esc = self
                        .peek()
                        .ok_or_else(|| McpError::BadJson("escape terpotong".into()))?;
                    self.pos += 1;
                    match esc {
                        b'"' => out.push('"'),
                        b'\\' => out.push('\\'),
                        b'/' => out.push('/'),
                        b'b' => out.push('\u{08}'),
                        b'f' => out.push('\u{0c}'),
                        b'n' => out.push('\n'),
                        b'r' => out.push('\r'),
                        b't' => out.push('\t'),
                        b'u' => {
                            let first = self.hex4()?;
                            if (0xD800..0xDC00).contains(&first) {
                                // Pasangan surrogate.
                                if self.peek() == Some(b'\\') {
                                    self.pos += 1;
                                    self.expect(b'u')?;
                                    let second = self.hex4()?;
                                    if (0xDC00..0xE000).contains(&second) {
                                        let c =
                                            0x10000 + ((first - 0xD800) << 10) + (second - 0xDC00);
                                        out.push(char::from_u32(c).ok_or_else(|| {
                                            McpError::BadJson("surrogate tidak sah".into())
                                        })?);
                                    } else {
                                        return Err(McpError::BadJson(
                                            "surrogate rendah tidak sah".into(),
                                        ));
                                    }
                                } else {
                                    return Err(McpError::BadJson(
                                        "surrogate tinggi tanpa pasangan".into(),
                                    ));
                                }
                            } else {
                                out.push(char::from_u32(first).ok_or_else(|| {
                                    McpError::BadJson("kode \\u tidak sah".into())
                                })?);
                            }
                        }
                        _ => return Err(McpError::BadJson("escape tidak dikenal".into())),
                    }
                }
                0x00..=0x1F => {
                    return Err(McpError::BadJson(
                        "karakter kontrol mentah di string".into(),
                    ))
                }
                _ => {
                    // Salin satu karakter UTF-8 utuh: panjang dari
                    // byte awal saja, bukan memvalidasi sisa string
                    // tiap karakter (kuadratik pada string besar).
                    let len = if b < 0x80 {
                        1
                    } else if b >> 5 == 0b110 {
                        2
                    } else if b >> 4 == 0b1110 {
                        3
                    } else if b >> 3 == 0b11110 {
                        4
                    } else {
                        return Err(McpError::BadJson("UTF-8 tidak sah".into()));
                    };
                    let end = self.pos + len;
                    let slice = self
                        .bytes
                        .get(self.pos..end)
                        .ok_or_else(|| McpError::BadJson("string terpotong".into()))?;
                    let text = std::str::from_utf8(slice)
                        .map_err(|_| McpError::BadJson("UTF-8 tidak sah".into()))?;
                    let c = text
                        .chars()
                        .next()
                        .ok_or_else(|| McpError::BadJson("string terpotong".into()))?;
                    out.push(c);
                    self.pos = end;
                }
            }
        }
    }

    fn number(&mut self) -> Result<Json, McpError> {
        let start = self.pos;
        if self.peek() == Some(b'-') {
            self.pos += 1;
        }
        match self.peek() {
            Some(b'0') => self.pos += 1,
            Some(b'1'..=b'9') => {
                while matches!(self.peek(), Some(b'0'..=b'9')) {
                    self.pos += 1;
                }
            }
            _ => return Err(McpError::BadJson("angka tidak sah".into())),
        }
        if self.peek() == Some(b'.') {
            self.pos += 1;
            if !matches!(self.peek(), Some(b'0'..=b'9')) {
                return Err(McpError::BadJson("pecahan tanpa digit".into()));
            }
            while matches!(self.peek(), Some(b'0'..=b'9')) {
                self.pos += 1;
            }
        }
        if matches!(self.peek(), Some(b'e' | b'E')) {
            self.pos += 1;
            if matches!(self.peek(), Some(b'+' | b'-')) {
                self.pos += 1;
            }
            if !matches!(self.peek(), Some(b'0'..=b'9')) {
                return Err(McpError::BadJson("eksponen tanpa digit".into()));
            }
            while matches!(self.peek(), Some(b'0'..=b'9')) {
                self.pos += 1;
            }
        }
        let text = std::str::from_utf8(&self.bytes[start..self.pos])
            .map_err(|_| McpError::BadJson("angka bukan UTF-8".into()))?;
        let value = text
            .parse::<f64>()
            .map_err(|_| McpError::BadJson(format!("angka tidak terbaca: {text}")))?;
        if !value.is_finite() {
            return Err(McpError::BadJson(format!("angka di luar rentang: {text}")));
        }
        Ok(Json::Num(value))
    }
}

// ---------------------------------------------------------------------
// SHA-256 (FIPS 180-4), ringkas untuk pin hash
// ---------------------------------------------------------------------

const SHA_K: [u32; 64] = [
    0x428a2f98, 0x71374491, 0xb5c0fbcf, 0xe9b5dba5, 0x3956c25b, 0x59f111f1, 0x923f82a4, 0xab1c5ed5,
    0xd807aa98, 0x12835b01, 0x243185be, 0x550c7dc3, 0x72be5d74, 0x80deb1fe, 0x9bdc06a7, 0xc19bf174,
    0xe49b69c1, 0xefbe4786, 0x0fc19dc6, 0x240ca1cc, 0x2de92c6f, 0x4a7484aa, 0x5cb0a9dc, 0x76f988da,
    0x983e5152, 0xa831c66d, 0xb00327c8, 0xbf597fc7, 0xc6e00bf3, 0xd5a79147, 0x06ca6351, 0x14292967,
    0x27b70a85, 0x2e1b2138, 0x4d2c6dfc, 0x53380d13, 0x650a7354, 0x766a0abb, 0x81c2c92e, 0x92722c85,
    0xa2bfe8a1, 0xa81a664b, 0xc24b8b70, 0xc76c51a3, 0xd192e819, 0xd6990624, 0xf40e3585, 0x106aa070,
    0x19a4c116, 0x1e376c08, 0x2748774c, 0x34b0bcb5, 0x391c0cb3, 0x4ed8aa4a, 0x5b9cca4f, 0x682e6ff3,
    0x748f82ee, 0x78a5636f, 0x84c87814, 0x8cc70208, 0x90befffa, 0xa4506ceb, 0xbef9a3f7, 0xc67178f2,
];

pub fn sha256_hex(data: &[u8]) -> String {
    let mut h: [u32; 8] = [
        0x6a09e667, 0xbb67ae85, 0x3c6ef372, 0xa54ff53a, 0x510e527f, 0x9b05688c, 0x1f83d9ab,
        0x5be0cd19,
    ];
    let bit_len = (data.len() as u64).wrapping_mul(8);
    let mut msg = data.to_vec();
    msg.push(0x80);
    while msg.len() % 64 != 56 {
        msg.push(0);
    }
    msg.extend_from_slice(&bit_len.to_be_bytes());
    for chunk in msg.chunks_exact(64) {
        let mut w = [0u32; 64];
        for i in 0..16 {
            w[i] = u32::from_be_bytes([
                chunk[i * 4],
                chunk[i * 4 + 1],
                chunk[i * 4 + 2],
                chunk[i * 4 + 3],
            ]);
        }
        for i in 16..64 {
            let s0 = w[i - 15].rotate_right(7) ^ w[i - 15].rotate_right(18) ^ (w[i - 15] >> 3);
            let s1 = w[i - 2].rotate_right(17) ^ w[i - 2].rotate_right(19) ^ (w[i - 2] >> 10);
            w[i] = w[i - 16]
                .wrapping_add(s0)
                .wrapping_add(w[i - 7])
                .wrapping_add(s1);
        }
        let (mut a, mut b, mut c, mut d, mut e, mut f, mut g, mut hh) =
            (h[0], h[1], h[2], h[3], h[4], h[5], h[6], h[7]);
        for i in 0..64 {
            let s1 = e.rotate_right(6) ^ e.rotate_right(11) ^ e.rotate_right(25);
            let ch = (e & f) ^ ((!e) & g);
            let t1 = hh
                .wrapping_add(s1)
                .wrapping_add(ch)
                .wrapping_add(SHA_K[i])
                .wrapping_add(w[i]);
            let s0 = a.rotate_right(2) ^ a.rotate_right(13) ^ a.rotate_right(22);
            let maj = (a & b) ^ (a & c) ^ (b & c);
            let t2 = s0.wrapping_add(maj);
            hh = g;
            g = f;
            f = e;
            e = d.wrapping_add(t1);
            d = c;
            c = b;
            b = a;
            a = t1.wrapping_add(t2);
        }
        for (slot, v) in h.iter_mut().zip([a, b, c, d, e, f, g, hh]) {
            *slot = slot.wrapping_add(v);
        }
    }
    let mut out = String::with_capacity(64);
    for v in h {
        out.push_str(&format!("{v:08x}"));
    }
    out
}

// ---------------------------------------------------------------------
// Kesalahan
// ---------------------------------------------------------------------

#[derive(Debug, Clone, PartialEq)]
pub enum McpError {
    BadJson(String),
    TooLarge(usize),
    Transport(String),
    Timeout,
    /// Balasan id tidak cocok dengan permintaan (terlambat/asing).
    IdMismatch {
        expected: u64,
        got: String,
    },
    /// Objek error JSON-RPC dari server.
    Rpc {
        code: i64,
        message: String,
    },
    BadResponse(String),
    ToolNotAllowed(String),
    PinMismatch {
        tool: String,
        expected: String,
        actual: String,
    },
    ToolNotPinned(String),
    BudgetExceeded {
        needed: u64,
        remaining: u64,
    },
    AgentNotAllowed(String),
    BadTransition {
        from: String,
        to: String,
    },
    UnknownTask(String),
    BadAgentCard(String),
}

impl fmt::Display for McpError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            McpError::BadJson(m) => write!(f, "JSON tidak sah: {m}"),
            McpError::TooLarge(n) => write!(f, "pesan terlalu besar: {n} byte"),
            McpError::Transport(m) => write!(f, "transport gagal: {m}"),
            McpError::Timeout => write!(f, "batas waktu baca habis"),
            McpError::IdMismatch { expected, got } => {
                write!(
                    f,
                    "id balasan {got} tidak cocok dengan permintaan {expected}"
                )
            }
            McpError::Rpc { code, message } => write!(f, "error JSON-RPC {code}: {message}"),
            McpError::BadResponse(m) => write!(f, "balasan tidak sah: {m}"),
            McpError::ToolNotAllowed(t) => write!(f, "tool {t} tidak ada di allowlist"),
            McpError::PinMismatch {
                tool,
                expected,
                actual,
            } => write!(
                f,
                "pin hash tool {tool} berubah: tercatat {expected}, sekarang {actual}"
            ),
            McpError::ToolNotPinned(t) => write!(f, "tool {t} belum ter-pin"),
            McpError::BudgetExceeded { needed, remaining } => {
                write!(f, "budget kurang: butuh {needed}, sisa {remaining}")
            }
            McpError::AgentNotAllowed(a) => write!(f, "agen {a} tidak ada di allowlist"),
            McpError::BadTransition { from, to } => {
                write!(f, "transisi tugas {from} -> {to} tidak sah")
            }
            McpError::UnknownTask(id) => write!(f, "tugas {id} tidak dikenal"),
            McpError::BadAgentCard(m) => write!(f, "Agent Card tidak sah: {m}"),
        }
    }
}

impl std::error::Error for McpError {}

// ---------------------------------------------------------------------
// Transport + klien JSON-RPC
// ---------------------------------------------------------------------

/// Satu baris JSON keluar, satu baris JSON masuk (framing MCP stdio).
pub trait Transport {
    fn round_trip(&mut self, line: &str) -> Result<String, McpError>;
    /// Kirim notifikasi JSON-RPC tanpa balasan (mis.
    /// notifications/initialized sesudah initialize MCP).
    fn notify(&mut self, _line: &str) -> Result<(), McpError> {
        Ok(())
    }
}

/// Transport dalam memori untuk pengujian dan server tertanam:
/// handler menerima baris permintaan, mengembalikan baris balasan.
pub struct MemoryTransport<F: FnMut(&str) -> Result<String, McpError>> {
    handler: F,
    pub sent: Vec<String>,
}

impl<F: FnMut(&str) -> Result<String, McpError>> MemoryTransport<F> {
    pub fn new(handler: F) -> Self {
        Self {
            handler,
            sent: Vec::new(),
        }
    }
}

impl<F: FnMut(&str) -> Result<String, McpError>> Transport for MemoryTransport<F> {
    fn round_trip(&mut self, line: &str) -> Result<String, McpError> {
        if self.sent.len() < 4096 {
            self.sent.push(line.to_string());
        }
        (self.handler)(line)
    }

    fn notify(&mut self, line: &str) -> Result<(), McpError> {
        if self.sent.len() < 4096 {
            self.sent.push(line.to_string());
        }
        Ok(())
    }
}

/// Transport stdio sungguhan: proses anak server MCP, satu baris
/// JSON per pesan, baca dengan batas waktu lewat utas pembaca.
pub struct StdioTransport {
    child: Child,
    stdin: ChildStdin,
    lines: mpsc::Receiver<std::io::Result<String>>,
    // (kanal sinkron terbatas di sisi pembaca)
    timeout: Duration,
}

impl StdioTransport {
    pub fn spawn(program: &str, args: &[&str], timeout: Duration) -> Result<Self, McpError> {
        let mut child = Command::new(program)
            .args(args)
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::null())
            .spawn()
            .map_err(|e| McpError::Transport(format!("gagal menjalankan {program}: {e}")))?;
        let stdin = child
            .stdin
            .take()
            .ok_or_else(|| McpError::Transport("stdin anak tidak tersedia".into()))?;
        let stdout = child
            .stdout
            .take()
            .ok_or_else(|| McpError::Transport("stdout anak tidak tersedia".into()))?;
        // Kanal terbatas + pembaca berbaris terbatas: server yang
        // membanjiri notifikasi atau satu baris raksasa tanpa
        // newline tidak menghabiskan memori.
        let (tx, rx) = mpsc::sync_channel::<std::io::Result<String>>(16);
        std::thread::spawn(move || {
            let mut reader = BufReader::new(stdout);
            loop {
                let mut buf: Vec<u8> = Vec::new();
                let mut too_large = false;
                loop {
                    let available = match reader.fill_buf() {
                        Ok(a) => a,
                        Err(e) => {
                            let _ = tx.send(Err(e));
                            return;
                        }
                    };
                    if available.is_empty() {
                        break;
                    }
                    let take = available
                        .iter()
                        .position(|b| *b == b'\n')
                        .map(|i| i + 1)
                        .unwrap_or(available.len());
                    if buf.len() + take > MAX_JSON_BYTES + 2 {
                        too_large = true;
                    } else if !too_large {
                        buf.extend_from_slice(&available[..take]);
                    }
                    let done = available[take - 1] == b'\n';
                    reader.consume(take);
                    if done {
                        break;
                    }
                }
                if buf.is_empty() && !too_large {
                    return;
                }
                let line = if too_large {
                    Err(std::io::Error::new(
                        std::io::ErrorKind::InvalidData,
                        "baris server MCP melewati batas ukuran",
                    ))
                } else {
                    String::from_utf8(buf)
                        .map(|text| text.trim_end_matches(['\n', '\r']).to_string())
                        .map_err(|_| {
                            std::io::Error::new(
                                std::io::ErrorKind::InvalidData,
                                "baris server MCP bukan UTF-8",
                            )
                        })
                };
                if tx.send(line).is_err() {
                    return;
                }
            }
        });
        Ok(Self {
            child,
            stdin,
            lines: rx,
            timeout,
        })
    }

    pub fn shutdown(&mut self) {
        let _ = self.child.kill();
        let _ = self.child.wait();
    }
}

impl Drop for StdioTransport {
    fn drop(&mut self) {
        let _ = self.child.kill();
        let _ = self.child.wait();
    }
}

impl Transport for StdioTransport {
    fn notify(&mut self, line: &str) -> Result<(), McpError> {
        self.write_line(line)
    }

    fn round_trip(&mut self, line: &str) -> Result<String, McpError> {
        self.write_line(line)?;
        // Batas waktu total, bukan per baris: baris kosong/
        // notifikasi yang menetes tidak memperpanjang tenggat.
        let deadline = std::time::Instant::now() + self.timeout;
        loop {
            let remaining = deadline.saturating_duration_since(std::time::Instant::now());
            if remaining.is_zero() {
                return Err(McpError::Timeout);
            }
            match self.lines.recv_timeout(remaining) {
                Ok(Ok(reply)) => {
                    if reply.len() > MAX_JSON_BYTES {
                        return Err(McpError::TooLarge(reply.len()));
                    }
                    if reply.trim().is_empty() {
                        continue;
                    }
                    // Notifikasi dari server (method tanpa id)
                    // bukan balasan permintaan ini: lewati.
                    if let Ok(parsed) = Json::parse(&reply) {
                        if parsed.get("method").is_some() && parsed.get("id").is_none() {
                            continue;
                        }
                    }
                    return Ok(reply);
                }
                Ok(Err(e)) => {
                    return Err(McpError::Transport(format!("baca dari server gagal: {e}")))
                }
                Err(mpsc::RecvTimeoutError::Timeout) => return Err(McpError::Timeout),
                Err(mpsc::RecvTimeoutError::Disconnected) => {
                    return Err(McpError::Transport("server menutup stdout".into()))
                }
            }
        }
    }
}

impl StdioTransport {
    fn write_line(&mut self, line: &str) -> Result<(), McpError> {
        if line.len() > MAX_JSON_BYTES {
            return Err(McpError::TooLarge(line.len()));
        }
        self.stdin
            .write_all(line.as_bytes())
            .and_then(|_| self.stdin.write_all(b"\n"))
            .and_then(|_| self.stdin.flush())
            .map_err(|e| McpError::Transport(format!("tulis ke server gagal: {e}")))
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct ToolDescriptor {
    pub name: String,
    pub description: String,
    pub input_schema: Json,
}

impl ToolDescriptor {
    /// Pin hash: SHA-256 atas bentuk kanonik nama+deskripsi+skema.
    /// Urutan kunci skema tidak memengaruhi; perubahan isi apa pun
    /// mengubah hash.
    pub fn pin_hash(&self) -> String {
        let canonical = Json::obj(vec![
            ("name", Json::Str(self.name.clone())),
            ("description", Json::Str(self.description.clone())),
            ("inputSchema", self.input_schema.clone()),
        ])
        .to_canonical();
        sha256_hex(canonical.as_bytes())
    }
}

fn valid_tool_name(name: &str) -> bool {
    !name.is_empty()
        && name.len() <= 128
        && name
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || matches!(c, '_' | '-' | '.' | '/'))
}

pub struct McpClient<T: Transport> {
    transport: T,
    next_id: u64,
    server_name: String,
}

impl<T: Transport> McpClient<T> {
    pub fn new(transport: T) -> Self {
        Self {
            transport,
            next_id: 1,
            server_name: String::new(),
        }
    }

    pub fn server_name(&self) -> &str {
        &self.server_name
    }

    pub fn transport(&self) -> &T {
        &self.transport
    }

    /// Satu panggilan JSON-RPC; validasi versi, id, dan objek error.
    pub fn call(&mut self, method: &str, params: Json) -> Result<Json, McpError> {
        let id = self.next_id;
        self.next_id = self.next_id.saturating_add(1);
        let request = Json::obj(vec![
            ("jsonrpc", Json::Str("2.0".into())),
            ("id", Json::Num(id as f64)),
            ("method", Json::Str(method.to_string())),
            ("params", params),
        ]);
        let line = request.to_string_compact();
        let reply_line = self.transport.round_trip(&line)?;
        let reply = Json::parse(&reply_line)?;
        if reply.get("jsonrpc").and_then(|v| v.as_str()) != Some("2.0") {
            return Err(McpError::BadResponse("jsonrpc bukan 2.0".into()));
        }
        match reply.get("id") {
            Some(Json::Num(n)) if *n == id as f64 => {}
            Some(other) => {
                return Err(McpError::IdMismatch {
                    expected: id,
                    got: other.to_string_compact(),
                })
            }
            None => return Err(McpError::BadResponse("balasan tanpa id".into())),
        }
        if let Some(err) = reply.get("error") {
            if !matches!(err, Json::Null) {
                let code = err.get("code").and_then(|v| v.as_num()).unwrap_or(-1.0) as i64;
                let message = err
                    .get("message")
                    .and_then(|v| v.as_str())
                    .unwrap_or("(tanpa pesan)")
                    .to_string();
                return Err(McpError::Rpc { code, message });
            }
        }
        reply
            .get("result")
            .cloned()
            .ok_or_else(|| McpError::BadResponse("balasan tanpa result".into()))
    }

    /// Jabat tangan MCP: initialize + catat nama server.
    pub fn initialize(&mut self, client_name: &str) -> Result<Json, McpError> {
        let result = self.call(
            "initialize",
            Json::obj(vec![
                ("protocolVersion", Json::Str("2025-03-26".into())),
                ("capabilities", Json::obj(vec![])),
                (
                    "clientInfo",
                    Json::obj(vec![
                        ("name", Json::Str(client_name.to_string())),
                        ("version", Json::Str("1.0.0".into())),
                    ]),
                ),
            ]),
        )?;
        if result
            .get("protocolVersion")
            .and_then(|v| v.as_str())
            .is_none_or(|v| v.trim().is_empty())
        {
            return Err(McpError::BadResponse(
                "initialize tanpa protocolVersion".into(),
            ));
        }
        if let Some(name) = result
            .get("serverInfo")
            .and_then(|s| s.get("name"))
            .and_then(|n| n.as_str())
        {
            self.server_name = name.chars().take(256).collect();
        }
        // Jabat tangan MCP: sesudah initialize, klien wajib
        // mengirim notifications/initialized sebelum permintaan lain.
        let notification = Json::obj(vec![
            ("jsonrpc", Json::Str("2.0".into())),
            ("method", Json::Str("notifications/initialized".into())),
        ]);
        self.transport.notify(&notification.to_string_compact())?;
        Ok(result)
    }

    pub fn list_tools(&mut self) -> Result<Vec<ToolDescriptor>, McpError> {
        let result = self.call("tools/list", Json::obj(vec![]))?;
        let tools = result
            .get("tools")
            .and_then(|t| t.as_arr())
            .ok_or_else(|| McpError::BadResponse("result tanpa daftar tools".into()))?;
        if tools.len() > 512 {
            return Err(McpError::BadResponse(format!(
                "daftar tool terlalu banyak: {}",
                tools.len()
            )));
        }
        let mut out = Vec::with_capacity(tools.len());
        let mut seen_names: BTreeSet<String> = BTreeSet::new();
        for tool in tools {
            let name = tool
                .get("name")
                .and_then(|n| n.as_str())
                .ok_or_else(|| McpError::BadResponse("tool tanpa name".into()))?
                .to_string();
            if !valid_tool_name(&name) {
                return Err(McpError::BadResponse(format!(
                    "nama tool tidak sah: {name:?}"
                )));
            }
            if !seen_names.insert(name.clone()) {
                return Err(McpError::BadResponse(format!("nama tool dobel: {name}")));
            }
            let description = tool
                .get("description")
                .and_then(|d| d.as_str())
                .unwrap_or("")
                .chars()
                .take(8192)
                .collect::<String>();
            let input_schema = tool
                .get("inputSchema")
                .cloned()
                .unwrap_or_else(|| Json::obj(vec![]));
            out.push(ToolDescriptor {
                name,
                description,
                input_schema,
            });
        }
        Ok(out)
    }

    /// Panggil tool; kembalikan teks gabungan blok konten teks dan
    /// bendera isError dari server.
    pub fn call_tool(&mut self, name: &str, arguments: Json) -> Result<ToolResult, McpError> {
        if !valid_tool_name(name) {
            return Err(McpError::BadResponse(format!(
                "nama tool tidak sah: {name:?}"
            )));
        }
        let result = self.call(
            "tools/call",
            Json::obj(vec![
                ("name", Json::Str(name.to_string())),
                ("arguments", arguments),
            ]),
        )?;
        let is_error = result
            .get("isError")
            .and_then(|v| v.as_bool())
            .unwrap_or(false);
        let mut text = String::new();
        if let Some(content_blocks) = result.get("content").and_then(|c| c.as_arr()) {
            for item in content_blocks {
                if item.get("type").and_then(|t| t.as_str()) == Some("text") {
                    if let Some(t) = item.get("text").and_then(|t| t.as_str()) {
                        if !text.is_empty() {
                            text.push('\n');
                        }
                        text.push_str(t);
                    }
                }
            }
        }
        Ok(ToolResult {
            text,
            is_error,
            raw: result,
        })
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct ToolResult {
    pub text: String,
    pub is_error: bool,
    pub raw: Json,
}

// ---------------------------------------------------------------------
// Pin hash, allowlist, budget
// ---------------------------------------------------------------------

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum PinVerdict {
    /// Pertama kali dilihat: pin baru tercatat.
    PinnedNew,
    Match,
    Mismatch {
        expected: String,
        actual: String,
    },
}

/// Catatan pin hash per tool (nama tool → hash deskripsi).
#[derive(Debug, Default)]
pub struct ToolPins {
    pins: BTreeMap<String, String>,
}

impl ToolPins {
    pub fn new() -> Self {
        Self::default()
    }

    /// Lihat deskripsi tool: pin bila baru, cocokkan bila sudah ada.
    /// Ketidakcocokan TIDAK memperbarui pin diam-diam.
    pub fn observe(&mut self, tool: &ToolDescriptor) -> PinVerdict {
        let actual = tool.pin_hash();
        match self.pins.get(&tool.name) {
            None => {
                self.pins.insert(tool.name.clone(), actual);
                PinVerdict::PinnedNew
            }
            Some(expected) if *expected == actual => PinVerdict::Match,
            Some(expected) => PinVerdict::Mismatch {
                expected: expected.clone(),
                actual,
            },
        }
    }

    /// Perbarui pin secara sadar (sesudah perubahan deskripsi
    /// diperiksa manusia). Satu-satunya jalan pin berubah.
    pub fn repin(&mut self, tool: &ToolDescriptor) -> String {
        let hash = tool.pin_hash();
        self.pins.insert(tool.name.clone(), hash.clone());
        hash
    }

    pub fn pin_of(&self, tool_name: &str) -> Option<&str> {
        self.pins.get(tool_name).map(|s| s.as_str())
    }

    pub fn len(&self) -> usize {
        self.pins.len()
    }

    pub fn is_empty(&self) -> bool {
        self.pins.is_empty()
    }

    /// Syarat act: tool harus sudah ter-pin dan deskripsi terkininya
    /// cocok dengan pin.
    pub fn require_match(&self, tool: &ToolDescriptor) -> Result<(), McpError> {
        match self.pins.get(&tool.name) {
            None => Err(McpError::ToolNotPinned(tool.name.clone())),
            Some(expected) => {
                let actual = tool.pin_hash();
                if *expected == actual {
                    Ok(())
                } else {
                    Err(McpError::PinMismatch {
                        tool: tool.name.clone(),
                        expected: expected.clone(),
                        actual,
                    })
                }
            }
        }
    }
}

/// Budget satuan biaya (panggilan/token/rupiah, pemanggil yang
/// menentukan satuan). Penagihan gagal tidak mengubah saldo.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Budget {
    pub limit: u64,
    pub spent: u64,
}

impl Budget {
    pub fn new(limit: u64) -> Self {
        Self { limit, spent: 0 }
    }

    pub fn remaining(&self) -> u64 {
        self.limit.saturating_sub(self.spent)
    }

    pub fn charge(&mut self, cost: u64) -> Result<(), McpError> {
        if cost > self.remaining() {
            return Err(McpError::BudgetExceeded {
                needed: cost,
                remaining: self.remaining(),
            });
        }
        self.spent += cost;
        Ok(())
    }
}

// ---------------------------------------------------------------------
// Observe → Find → Act → Verify
// ---------------------------------------------------------------------

#[derive(Debug, Clone, PartialEq)]
pub struct ToolCall {
    pub tool: String,
    pub arguments: Json,
    /// Biaya budget langkah ini (act yang ditagih; langkah baca
    /// lazimnya 0, tetapi boleh diberi biaya juga).
    pub cost: u64,
}

impl ToolCall {
    pub fn read(tool: &str, arguments: Json) -> Self {
        Self {
            tool: tool.to_string(),
            arguments,
            cost: 0,
        }
    }

    pub fn act(tool: &str, arguments: Json, cost: u64) -> Self {
        Self {
            tool: tool.to_string(),
            arguments,
            cost,
        }
    }
}

/// Rencana satu aksi terverifikasi.
#[derive(Debug, Clone, PartialEq)]
pub struct ToolFlow {
    pub observe: ToolCall,
    pub find: Option<ToolCall>,
    pub act: ToolCall,
    pub verify: ToolCall,
    /// Teks yang wajib muncul di hasil verify sebagai bukti berhasil.
    pub verify_expect: String,
    /// Kunci idempotency aksi ini: pengulangan dengan kunci sama
    /// mengembalikan laporan lama tanpa act/budget kedua.
    pub idempotency_key: String,
}

#[derive(Debug, Clone, PartialEq)]
pub struct FlowReport {
    pub observe_text: String,
    pub find_text: Option<String>,
    pub act_text: String,
    pub verify_text: String,
    pub verified: bool,
    /// True bila laporan ini hasil putar-ulang idempotency (act
    /// tidak dijalankan lagi).
    pub replayed: bool,
    pub budget_spent_total: u64,
}

/// Penjalan flow dengan allowlist tool, pin, budget, dan catatan
/// idempotency. Keadaan disimpan di sini, bukan di klien, supaya
/// satu penjalan bisa memakai beberapa server.
fn flow_fingerprint(flow: &ToolFlow) -> String {
    let call = |c: &ToolCall| {
        Json::obj(vec![
            ("tool", Json::Str(c.tool.clone())),
            ("arguments", c.arguments.clone()),
            ("cost", Json::Str(c.cost.to_string())),
        ])
    };
    let canonical = Json::obj(vec![
        ("observe", call(&flow.observe)),
        ("find", flow.find.as_ref().map(&call).unwrap_or(Json::Null)),
        ("act", call(&flow.act)),
        ("verify", call(&flow.verify)),
        ("verify_expect", Json::Str(flow.verify_expect.clone())),
    ])
    .to_canonical();
    sha256_hex(canonical.as_bytes())
}

pub struct FlowRunner {
    pub allowlist: BTreeSet<String>,
    pub pins: ToolPins,
    pub budget: Budget,
    done: BTreeMap<String, (String, FlowReport)>,
}

impl FlowRunner {
    pub fn new(allowlist: impl IntoIterator<Item = String>, budget_limit: u64) -> Self {
        Self {
            allowlist: allowlist.into_iter().collect(),
            pins: ToolPins::new(),
            budget: Budget::new(budget_limit),
            done: BTreeMap::new(),
        }
    }

    fn require_allowed(&self, tool: &str) -> Result<(), McpError> {
        if self.allowlist.contains(tool) {
            Ok(())
        } else {
            Err(McpError::ToolNotAllowed(tool.to_string()))
        }
    }

    /// Pin wajib cocok untuk SEMUA tool flow — observe, find,
    /// act, dan verify — bukan act saja: deskripsi tool baca yang
    /// berubah diam-diam sama berbahayanya (observe/verify bisa
    /// berbohong soal keadaan yang membenarkan act). Tool flow
    /// yang tidak ada di daftar deskripsi terkini ditolak, bukan
    /// dilewati.
    pub fn require_flow_pins(
        &self,
        flow: &ToolFlow,
        descriptors: &[ToolDescriptor],
    ) -> Result<(), McpError> {
        let mut names: Vec<&str> = vec![flow.observe.tool.as_str()];
        if let Some(find) = &flow.find {
            names.push(find.tool.as_str());
        }
        names.push(flow.act.tool.as_str());
        names.push(flow.verify.tool.as_str());
        let mut checked: BTreeSet<&str> = BTreeSet::new();
        for name in names {
            if !checked.insert(name) {
                continue;
            }
            let descriptor = descriptors.iter().find(|d| d.name == name).ok_or_else(|| {
                McpError::BadResponse(format!(
                    "deskripsi tool flow {name} tidak ada di tools/list terkini"
                ))
            })?;
            self.pins.require_match(descriptor)?;
        }
        Ok(())
    }

    /// Jalankan flow. `act_descriptor` adalah deskripsi terkini tool
    /// act dari tools/list terakhir; pin-nya wajib cocok. Selain
    /// itu deskripsi terkini SEMUA tool flow (observe/find/act/
    /// verify) dibaca ulang dari tools/list dan pin tiap tool
    /// wajib cocok sebelum langkah pertama dijalankan.
    pub fn run<T: Transport>(
        &mut self,
        client: &mut McpClient<T>,
        flow: &ToolFlow,
        act_descriptor: &ToolDescriptor,
    ) -> Result<FlowReport, McpError> {
        if flow.idempotency_key.trim().is_empty() || flow.idempotency_key.len() > 256 {
            return Err(McpError::BadResponse(
                "kunci idempotency wajib 1-256 karakter".into(),
            ));
        }
        if flow.verify_expect.trim().is_empty() {
            // contains("") selalu benar: bukti kosong bukan verifikasi.
            return Err(McpError::BadResponse(
                "verify_expect kosong tidak membuktikan apa pun".into(),
            ));
        }
        // Kunci idempotency terikat isi flow persis: kunci sama
        // untuk aksi berbeda bukan putar-ulang, itu kesalahan.
        let fingerprint = flow_fingerprint(flow);
        if let Some((prev_fingerprint, prev)) = self.done.get(&flow.idempotency_key) {
            if *prev_fingerprint != fingerprint {
                return Err(McpError::BadResponse(
                    "kunci idempotency dipakai ulang untuk flow berbeda".into(),
                ));
            }
            let mut replay = prev.clone();
            replay.replayed = true;
            return Ok(replay);
        }
        // Semua penjaga diperiksa SEBELUM langkah pertama, supaya
        // penolakan tidak meninggalkan efek samping setengah jalan.
        self.require_allowed(&flow.observe.tool)?;
        if let Some(find) = &flow.find {
            self.require_allowed(&find.tool)?;
        }
        self.require_allowed(&flow.act.tool)?;
        self.require_allowed(&flow.verify.tool)?;
        if act_descriptor.name != flow.act.tool {
            return Err(McpError::BadResponse(format!(
                "deskripsi act {} tidak sama dengan tool act {}",
                act_descriptor.name, flow.act.tool
            )));
        }
        self.pins.require_match(act_descriptor)?;
        let total_cost = flow
            .observe
            .cost
            .checked_add(flow.find.as_ref().map(|f| f.cost).unwrap_or(0))
            .and_then(|sum| sum.checked_add(flow.act.cost))
            .and_then(|sum| sum.checked_add(flow.verify.cost))
            .ok_or(McpError::BudgetExceeded {
                needed: u64::MAX,
                remaining: self.budget.remaining(),
            })?;
        if total_cost > self.budget.remaining() {
            return Err(McpError::BudgetExceeded {
                needed: total_cost,
                remaining: self.budget.remaining(),
            });
        }
        // Pin semua tool flow atas deskripsi segar server, bukan
        // hanya act atas deskripsi kiriman pemanggil.
        let descriptors = client.list_tools()?;
        self.require_flow_pins(flow, &descriptors)?;

        let observe = client.call_tool(&flow.observe.tool, flow.observe.arguments.clone())?;
        if observe.is_error {
            return Err(McpError::BadResponse(format!(
                "observe {} gagal: {}",
                flow.observe.tool, observe.text
            )));
        }
        let find_text = match &flow.find {
            Some(find) => {
                let found = client.call_tool(&find.tool, find.arguments.clone())?;
                if found.is_error {
                    return Err(McpError::BadResponse(format!(
                        "find {} gagal: {}",
                        find.tool, found.text
                    )));
                }
                Some(found.text)
            }
            None => None,
        };

        // Budget ditagih tepat sebelum act: kegagalan observe/find
        // tidak menagih, act yang sudah jalan tidak bisa dibatalkan
        // tagihannya oleh kegagalan verify.
        self.budget.charge(total_cost)?;
        // Sesudah titik ini act mungkin sudah terjadi: kegagalan
        // transport pada act/verify dicatat sebagai laporan belum
        // terverifikasi di bawah kunci idempotency, supaya
        // pengulangan tidak bertindak dua kali.
        let act = match client.call_tool(&flow.act.tool, flow.act.arguments.clone()) {
            Ok(act) => act,
            Err(error) => {
                self.done.insert(
                    flow.idempotency_key.clone(),
                    (
                        fingerprint,
                        FlowReport {
                            observe_text: observe.text,
                            find_text,
                            act_text: String::new(),
                            verify_text: String::new(),
                            verified: false,
                            replayed: false,
                            budget_spent_total: self.budget.spent,
                        },
                    ),
                );
                return Err(error);
            }
        };
        let verify = match client.call_tool(&flow.verify.tool, flow.verify.arguments.clone()) {
            Ok(verify) => verify,
            Err(error) => {
                self.done.insert(
                    flow.idempotency_key.clone(),
                    (
                        fingerprint,
                        FlowReport {
                            observe_text: observe.text,
                            find_text,
                            act_text: act.text,
                            verify_text: String::new(),
                            verified: false,
                            replayed: false,
                            budget_spent_total: self.budget.spent,
                        },
                    ),
                );
                return Err(error);
            }
        };
        let verified =
            !act.is_error && !verify.is_error && verify.text.contains(&flow.verify_expect);

        let report = FlowReport {
            observe_text: observe.text,
            find_text,
            act_text: act.text,
            verify_text: verify.text,
            verified,
            replayed: false,
            budget_spent_total: self.budget.spent,
        };
        if self.done.len() >= 4096 {
            self.done.pop_first();
        }
        self.done
            .insert(flow.idempotency_key.clone(), (fingerprint, report.clone()));
        Ok(report)
    }
}

// ---------------------------------------------------------------------
// A2A: Agent Card + siklus hidup tugas
// ---------------------------------------------------------------------

fn valid_agent_url(url: &str) -> bool {
    // URL agen diurai ketat per otoritas: tepat satu host dan
    // paling banyak satu port u16 sah. Bentuk longgar seperti
    // [::1]:notaport atau 127.0.0.1:80:90 tidak boleh lolos
    // hanya karena host-nya tampak loopback.
    if url.is_empty()
        || url.chars().any(|c| c.is_whitespace() || c.is_control())
        || url.contains('\\')
        || url.contains('#')
    {
        return false;
    }
    let (scheme, rest) = match url.split_once("://") {
        Some(pair) => pair,
        None => return false,
    };
    if scheme != "https" && scheme != "http" {
        return false;
    }
    let authority = rest.split(['/', '?']).next().unwrap_or("");
    // Userinfo dan host/port ter-encode tidak pernah sah di sini:
    // keduanya cara klasik menyamarkan host sebenarnya.
    if authority.is_empty() || authority.contains('@') || authority.contains('%') {
        return false;
    }
    fn valid_port(port: &str) -> bool {
        !port.is_empty()
            && port.len() <= 10
            && port.bytes().all(|b| b.is_ascii_digit())
            && port
                .parse::<u32>()
                .is_ok_and(|value| (1..=65535).contains(&value))
    }
    let host: &str = if let Some(stripped) = authority.strip_prefix('[') {
        // IPv6 berk kurung: [host] atau [host]:port, tanpa ekor lain.
        let Some((host, tail)) = stripped.split_once(']') else {
            return false;
        };
        if host.parse::<std::net::Ipv6Addr>().is_err() {
            return false;
        }
        if let Some(port) = tail.strip_prefix(':') {
            if !valid_port(port) {
                return false;
            }
        } else if !tail.is_empty() {
            return false;
        }
        host
    } else {
        if authority.contains(['[', ']']) {
            return false;
        }
        // Tepat nol atau satu titik dua: port ganda ditolak.
        let mut parts = authority.split(':');
        let host = parts.next().unwrap_or("");
        if let Some(port) = parts.next() {
            if parts.next().is_some() || !valid_port(port) {
                return false;
            }
        }
        // Label DNS/IPv4 ketat: tanpa label kosong (termasuk titik
        // akhir), tanpa garis bawah, tanpa tanda hubung di tepi.
        if host.is_empty() || host.len() > 253 {
            return false;
        }
        for label in host.split('.') {
            if label.is_empty()
                || label.len() > 63
                || label.starts_with('-')
                || label.ends_with('-')
                || !label.chars().all(|c| c.is_ascii_alphanumeric() || c == '-')
            {
                return false;
            }
        }
        // Host yang seluruhnya angka+titik wajib IPv4 sah empat
        // oktet tanpa nol di depan (127.000.0.1 ambigu oktal).
        if host.chars().all(|c| c.is_ascii_digit() || c == '.') {
            let octets: Vec<&str> = host.split('.').collect();
            if octets.len() != 4
                || octets.iter().any(|octet| {
                    octet.is_empty()
                        || (octet.len() > 1 && octet.starts_with('0'))
                        || octet.parse::<u8>().is_err()
                })
            {
                return false;
            }
        }
        host
    };
    scheme == "https" || matches!(host, "127.0.0.1" | "localhost" | "::1")
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AgentSkill {
    pub id: String,
    pub name: String,
    pub description: String,
}

/// Kartu identitas agen A2A (subset bidang yang dipakai SEMAR).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AgentCard {
    pub name: String,
    pub description: String,
    pub url: String,
    pub version: String,
    pub skills: Vec<AgentSkill>,
}

impl AgentCard {
    pub fn validate(&self) -> Result<(), McpError> {
        if self.name.trim().is_empty() {
            return Err(McpError::BadAgentCard("name kosong".into()));
        }
        // Host diurai persis: awalan "http://127.0.0.1" juga cocok
        // untuk 127.0.0.1.evil.example dan 127.0.0.1@evil.example.
        if !valid_agent_url(&self.url) {
            return Err(McpError::BadAgentCard(format!(
                "url harus https atau loopback: {}",
                self.url
            )));
        }
        if self.name.len() > 256 || self.description.len() > 8192 || self.skills.len() > 128 {
            return Err(McpError::BadAgentCard("kartu agen terlalu besar".into()));
        }
        if self.version.trim().is_empty() {
            return Err(McpError::BadAgentCard("version kosong".into()));
        }
        let mut seen = BTreeSet::new();
        for skill in &self.skills {
            if skill.id.trim().is_empty() || skill.name.trim().is_empty() {
                return Err(McpError::BadAgentCard("skill tanpa id/name".into()));
            }
            if !seen.insert(skill.id.clone()) {
                return Err(McpError::BadAgentCard(format!(
                    "id skill dobel: {}",
                    skill.id
                )));
            }
        }
        Ok(())
    }

    pub fn to_json(&self) -> Json {
        Json::obj(vec![
            ("name", Json::Str(self.name.clone())),
            ("description", Json::Str(self.description.clone())),
            ("url", Json::Str(self.url.clone())),
            ("version", Json::Str(self.version.clone())),
            (
                "skills",
                Json::Arr(
                    self.skills
                        .iter()
                        .map(|s| {
                            Json::obj(vec![
                                ("id", Json::Str(s.id.clone())),
                                ("name", Json::Str(s.name.clone())),
                                ("description", Json::Str(s.description.clone())),
                            ])
                        })
                        .collect(),
                ),
            ),
        ])
    }

    pub fn from_json(value: &Json) -> Result<AgentCard, McpError> {
        let text = |key: &str| -> Result<String, McpError> {
            value
                .get(key)
                .and_then(|v| v.as_str())
                .map(|s| s.to_string())
                .ok_or_else(|| McpError::BadAgentCard(format!("bidang {key} hilang/bukan string")))
        };
        let mut skills = Vec::new();
        if let Some(items) = value.get("skills").and_then(|s| s.as_arr()) {
            for item in items {
                let field = |key: &str| -> String {
                    item.get(key)
                        .and_then(|v| v.as_str())
                        .unwrap_or("")
                        .to_string()
                };
                skills.push(AgentSkill {
                    id: field("id"),
                    name: field("name"),
                    description: field("description"),
                });
            }
        }
        let card = AgentCard {
            name: text("name")?,
            description: text("description").unwrap_or_default(),
            url: text("url")?,
            version: text("version")?,
            skills,
        };
        card.validate()?;
        Ok(card)
    }

    /// Sidik jari kartu: perubahan bidang apa pun mengubahnya.
    pub fn fingerprint(&self) -> String {
        sha256_hex(self.to_json().to_canonical().as_bytes())
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TaskState {
    Submitted,
    Working,
    InputRequired,
    Completed,
    Failed,
    Canceled,
    Rejected,
}

impl TaskState {
    pub fn as_str(&self) -> &'static str {
        match self {
            TaskState::Submitted => "submitted",
            TaskState::Working => "working",
            TaskState::InputRequired => "input-required",
            TaskState::Completed => "completed",
            TaskState::Failed => "failed",
            TaskState::Canceled => "canceled",
            TaskState::Rejected => "rejected",
        }
    }

    pub fn is_terminal(&self) -> bool {
        matches!(
            self,
            TaskState::Completed | TaskState::Failed | TaskState::Canceled | TaskState::Rejected
        )
    }

    /// Tabel transisi sah siklus hidup tugas A2A.
    pub fn can_transition_to(&self, next: TaskState) -> bool {
        use TaskState::*;
        match self {
            Submitted => matches!(next, Working | Canceled | Rejected | Failed),
            Working => matches!(next, InputRequired | Completed | Failed | Canceled),
            InputRequired => matches!(next, Working | Completed | Failed | Canceled),
            Completed | Failed | Canceled | Rejected => false,
        }
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct A2aTask {
    pub id: String,
    pub agent: String,
    pub message: String,
    pub state: TaskState,
    pub idempotency_key: String,
    pub cost: u64,
    pub history: Vec<TaskState>,
}

/// Register tugas A2A lokal: allowlist agen (nama kartu), budget,
/// idempotency pengiriman, dan penjaga transisi. Pengiriman ke
/// jaringan milik pemanggil; register ini sumber kebenaran lokal.
pub struct A2aRegistry {
    allowlist: BTreeSet<String>,
    pub budget: Budget,
    tasks: BTreeMap<String, A2aTask>,
    by_idempotency: BTreeMap<String, String>,
    /// Sidik jari kartu pertama per nama agen: kartu bernama sama
    /// tetapi url/skill berbeda sesudahnya ditolak.
    pinned_cards: BTreeMap<String, String>,
    next_seq: u64,
}

impl A2aRegistry {
    pub fn new(allowlist: impl IntoIterator<Item = String>, budget_limit: u64) -> Self {
        Self {
            allowlist: allowlist.into_iter().collect(),
            budget: Budget::new(budget_limit),
            tasks: BTreeMap::new(),
            by_idempotency: BTreeMap::new(),
            pinned_cards: BTreeMap::new(),
            next_seq: 1,
        }
    }

    /// Kirim tugas ke agen terdaftar. Kunci idempotency yang sama
    /// mengembalikan tugas lama (tanpa tagihan budget kedua),
    /// walau isi pesannya berbeda — kunci adalah identitas kiriman.
    pub fn submit(
        &mut self,
        card: &AgentCard,
        message: &str,
        idempotency_key: &str,
        cost: u64,
    ) -> Result<A2aTask, McpError> {
        if let Some(id) = self.by_idempotency.get(idempotency_key) {
            if let Some(task) = self.tasks.get(id) {
                return Ok(task.clone());
            }
        }
        if idempotency_key.trim().is_empty()
            || idempotency_key.len() > 256
            || message.len() > 65_536
        {
            return Err(McpError::BadAgentCard(
                "kunci idempotency/pesan tugas tidak sah".into(),
            ));
        }
        card.validate()?;
        if !self.allowlist.contains(&card.name) {
            return Err(McpError::AgentNotAllowed(card.name.clone()));
        }
        let fingerprint = card.fingerprint();
        match self.pinned_cards.get(&card.name) {
            Some(pinned) if *pinned != fingerprint => {
                return Err(McpError::AgentNotAllowed(format!(
                    "{} (kartu berubah dari pin pertama)",
                    card.name
                )));
            }
            Some(_) => {}
            None => {
                self.pinned_cards.insert(card.name.clone(), fingerprint);
            }
        }
        if self.tasks.len() >= 4096 {
            return Err(McpError::BadAgentCard("register tugas penuh".into()));
        }
        self.budget.charge(cost)?;
        let id = format!("task-{:06}", self.next_seq);
        self.next_seq = self.next_seq.saturating_add(1);
        let task = A2aTask {
            id: id.clone(),
            agent: card.name.clone(),
            message: message.to_string(),
            state: TaskState::Submitted,
            idempotency_key: idempotency_key.to_string(),
            cost,
            history: vec![TaskState::Submitted],
        };
        self.by_idempotency
            .insert(idempotency_key.to_string(), id.clone());
        self.tasks.insert(id, task.clone());
        Ok(task)
    }

    pub fn transition(&mut self, task_id: &str, next: TaskState) -> Result<A2aTask, McpError> {
        let task = self
            .tasks
            .get_mut(task_id)
            .ok_or_else(|| McpError::UnknownTask(task_id.to_string()))?;
        if !task.state.can_transition_to(next) {
            return Err(McpError::BadTransition {
                from: task.state.as_str().to_string(),
                to: next.as_str().to_string(),
            });
        }
        task.state = next;
        if task.history.len() < 1024 {
            task.history.push(next);
        }
        Ok(task.clone())
    }

    pub fn cancel(&mut self, task_id: &str) -> Result<A2aTask, McpError> {
        self.transition(task_id, TaskState::Canceled)
    }

    pub fn get(&self, task_id: &str) -> Option<&A2aTask> {
        self.tasks.get(task_id)
    }

    pub fn task_count(&self) -> usize {
        self.tasks.len()
    }

    pub fn allowlist_len(&self) -> usize {
        self.allowlist.len()
    }

    pub fn allowlist_names(&self) -> Vec<String> {
        self.allowlist.iter().cloned().collect()
    }

    pub fn pinned_card_count(&self) -> usize {
        self.pinned_cards.len()
    }

    /// Salinan pin kartu untuk dibawa saat allowlist
    /// dikonfigurasi ulang: rekonfigurasi tidak boleh mereset
    /// pin diam-diam.
    pub fn pinned_cards_snapshot(&self) -> BTreeMap<String, String> {
        self.pinned_cards.clone()
    }

    pub fn restore_pinned_cards(&mut self, cards: BTreeMap<String, String>) {
        self.pinned_cards = cards;
    }
}
