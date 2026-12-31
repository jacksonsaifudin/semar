// CDP Chrome manual: WebSocket client tangan + DOM terindeks.
//
// Tahap C upgrade SEMAR (pola browser-use/browser-use dan
// microsoft/playwright-mcp: DOM terindeks nomor, bukan piksel).
// Nol dependensi: SHA-1, base64, handshake WebSocket, dan codec
// frame ditulis tangan di modul ini; JSON minimal diduplikasi
// supaya modul bisa di-`include!` tes berdiri sendiri.
//
// Keputusan pemilik berlaku penuh: tidak ada BLOCK dan tidak
// ada izin di jalur ini. Indeks DOM bukan identitas permanen —
// aksi memverifikasi elemen masih ada di indeks itu saat
// dieksekusi di halaman; elemen hilang adalah kegagalan teknis
// jujur tanpa menebak pengganti. Navigasi/klik/ketik langsung
// jalan persis seperti diperintah.

use std::io::{Read, Write};
use std::net::TcpStream;
use std::time::{Duration, Instant};

/// Batas satu pesan WebSocket/CDP utuh (hasil evaluate DOM
/// besar masih jauh di bawah ini).
pub const MAX_WS_MESSAGE_BYTES: usize = 8 * 1_048_576;
/// Deadline TOTAL satu panggilan CDP (kirim + tunggu respons
/// ber-id sama). Event asinkron dan ping yang menyela TIDAK
/// menggeser deadline: server yang membanjiri event/ping tanpa
/// pernah menjawab tetap gagal pada batas ini, bukan selamanya.
pub const CDP_CALL_DEADLINE: Duration = Duration::from_secs(30);
/// Maksimum event asinkron yang ditahan klien; yang tertua
/// dibuang. Tanpa batas, banjir event menghabiskan memori.
pub const MAX_CDP_EVENTS: usize = 256;
/// GUID tetap RFC 6455 untuk Sec-WebSocket-Accept.
pub const WS_GUID: &str = "258EAFA5-E914-47DA-95CA-C5AB0DC85B11";

// ----------------------------------------------------------------
// SHA-1 tangan (FIPS 180-1) + base64 tangan (RFC 4648)
// ----------------------------------------------------------------

/// SHA-1 satu tembakan. Hanya untuk handshake WebSocket
/// (bukan keamanan kriptografis); vektor uji RFC 3174 di tes.
pub fn sha1(data: &[u8]) -> [u8; 20] {
    let mut h: [u32; 5] = [
        0x6745_2301,
        0xEFCD_AB89,
        0x98BA_DCFE,
        0x1032_5476,
        0xC3D2_E1F0,
    ];
    let bit_len = (data.len() as u64).wrapping_mul(8);
    let mut msg = data.to_vec();
    msg.push(0x80);
    while msg.len() % 64 != 56 {
        msg.push(0);
    }
    msg.extend_from_slice(&bit_len.to_be_bytes());
    for block in msg.chunks_exact(64) {
        let mut w = [0u32; 80];
        for i in 0..16 {
            w[i] = u32::from_be_bytes([
                block[i * 4],
                block[i * 4 + 1],
                block[i * 4 + 2],
                block[i * 4 + 3],
            ]);
        }
        for i in 16..80 {
            w[i] = (w[i - 3] ^ w[i - 8] ^ w[i - 14] ^ w[i - 16]).rotate_left(1);
        }
        let (mut a, mut b, mut c, mut d, mut e) = (h[0], h[1], h[2], h[3], h[4]);
        for (i, &wi) in w.iter().enumerate() {
            let (f, k) = match i {
                0..=19 => ((b & c) | ((!b) & d), 0x5A82_7999u32),
                20..=39 => (b ^ c ^ d, 0x6ED9_EBA1),
                40..=59 => ((b & c) | (b & d) | (c & d), 0x8F1B_BCDC),
                _ => (b ^ c ^ d, 0xCA62_C1D6),
            };
            let tmp = a
                .rotate_left(5)
                .wrapping_add(f)
                .wrapping_add(e)
                .wrapping_add(k)
                .wrapping_add(wi);
            e = d;
            d = c;
            c = b.rotate_left(30);
            b = a;
            a = tmp;
        }
        h[0] = h[0].wrapping_add(a);
        h[1] = h[1].wrapping_add(b);
        h[2] = h[2].wrapping_add(c);
        h[3] = h[3].wrapping_add(d);
        h[4] = h[4].wrapping_add(e);
    }
    let mut out = [0u8; 20];
    for (i, word) in h.iter().enumerate() {
        out[i * 4..i * 4 + 4].copy_from_slice(&word.to_be_bytes());
    }
    out
}

const B64: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";

pub fn base64_encode(data: &[u8]) -> String {
    let mut out = String::with_capacity(data.len().div_ceil(3) * 4);
    for chunk in data.chunks(3) {
        let b = [
            chunk[0],
            *chunk.get(1).unwrap_or(&0),
            *chunk.get(2).unwrap_or(&0),
        ];
        out.push(B64[(b[0] >> 2) as usize] as char);
        out.push(B64[(((b[0] & 0x03) << 4) | (b[1] >> 4)) as usize] as char);
        out.push(if chunk.len() > 1 {
            B64[(((b[1] & 0x0f) << 2) | (b[2] >> 6)) as usize] as char
        } else {
            '='
        });
        out.push(if chunk.len() > 2 {
            B64[(b[2] & 0x3f) as usize] as char
        } else {
            '='
        });
    }
    out
}

pub fn base64_decode(text: &str) -> Result<Vec<u8>, String> {
    let clean: Vec<u8> = text.bytes().filter(|b| !b.is_ascii_whitespace()).collect();
    if clean.len() % 4 != 0 {
        return Err("base64: panjang bukan kelipatan 4".into());
    }
    let val = |b: u8| -> Result<u32, String> {
        match b {
            b'A'..=b'Z' => Ok(u32::from(b - b'A')),
            b'a'..=b'z' => Ok(u32::from(b - b'a') + 26),
            b'0'..=b'9' => Ok(u32::from(b - b'0') + 52),
            b'+' => Ok(62),
            b'/' => Ok(63),
            _ => Err("base64: karakter tidak valid".into()),
        }
    };
    let mut out = Vec::with_capacity(clean.len() / 4 * 3);
    for chunk in clean.chunks_exact(4) {
        let pad = chunk.iter().filter(|&&b| b == b'=').count();
        if pad > 2 || (pad > 0 && chunk[4 - pad..].iter().any(|&b| b != b'=')) {
            return Err("base64: padding tidak valid".into());
        }
        let mut n: u32 = 0;
        for &b in chunk {
            n = (n << 6) | if b == b'=' { 0 } else { val(b)? };
        }
        out.push((n >> 16) as u8);
        if pad < 2 {
            out.push((n >> 8) as u8);
        }
        if pad < 1 {
            out.push(n as u8);
        }
    }
    Ok(out)
}

/// `Sec-WebSocket-Accept` yang diharapkan dari kunci klien:
/// base64(SHA-1(kunci + GUID)) — RFC 6455 §1.3.
pub fn websocket_accept(client_key: &str) -> String {
    let mut material = client_key.to_string();
    material.push_str(WS_GUID);
    base64_encode(&sha1(material.as_bytes()))
}

// ----------------------------------------------------------------
// Codec frame WebSocket (RFC 6455)
// ----------------------------------------------------------------

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum WsOpcode {
    Continuation,
    Text,
    Binary,
    Close,
    Ping,
    Pong,
}

impl WsOpcode {
    fn code(self) -> u8 {
        match self {
            WsOpcode::Continuation => 0,
            WsOpcode::Text => 1,
            WsOpcode::Binary => 2,
            WsOpcode::Close => 8,
            WsOpcode::Ping => 9,
            WsOpcode::Pong => 10,
        }
    }
    fn from_code(code: u8) -> Option<Self> {
        Some(match code {
            0 => WsOpcode::Continuation,
            1 => WsOpcode::Text,
            2 => WsOpcode::Binary,
            8 => WsOpcode::Close,
            9 => WsOpcode::Ping,
            10 => WsOpcode::Pong,
            _ => return None,
        })
    }
    pub fn is_control(self) -> bool {
        matches!(self, WsOpcode::Close | WsOpcode::Ping | WsOpcode::Pong)
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct WsFrame {
    pub fin: bool,
    pub opcode: WsOpcode,
    pub payload: Vec<u8>,
}

/// Enkode satu frame klien: masking WAJIB (RFC 6455 §5.3),
/// kunci mask diberikan pemanggil supaya tes deterministik dan
/// produksi bisa mengacaknya dari sumber entropi OS.
pub fn encode_client_frame(opcode: WsOpcode, payload: &[u8], mask_key: [u8; 4]) -> Vec<u8> {
    let mut out = Vec::with_capacity(payload.len() + 14);
    out.push(0x80 | opcode.code());
    let len = payload.len();
    if len < 126 {
        out.push(0x80 | len as u8);
    } else if len <= u16::MAX as usize {
        out.push(0x80 | 126);
        out.extend_from_slice(&(len as u16).to_be_bytes());
    } else {
        out.push(0x80 | 127);
        out.extend_from_slice(&(len as u64).to_be_bytes());
    }
    out.extend_from_slice(&mask_key);
    for (i, &b) in payload.iter().enumerate() {
        out.push(b ^ mask_key[i % 4]);
    }
    out
}

/// Dekoder frame inkremental sisi klien: terima potongan byte
/// seberapa pun (satu recv bukan satu pesan), keluarkan frame
/// utuh. Menolak: RSV terisi (ekstensi tak dinegosiasikan),
/// frame server bermask (server dilarang masking), frame
/// kontrol terfragmentasi atau >125 byte, opcode tak dikenal,
/// payload melewati batas.
#[derive(Debug, Default)]
pub struct WsFrameDecoder {
    buf: Vec<u8>,
}

impl WsFrameDecoder {
    pub fn new() -> Self {
        Self::default()
    }
    pub fn push(&mut self, bytes: &[u8]) {
        self.buf.extend_from_slice(bytes);
    }
    pub fn buffered(&self) -> usize {
        self.buf.len()
    }
    /// `Ok(None)` = butuh byte lagi.
    pub fn next_frame(&mut self) -> Result<Option<WsFrame>, String> {
        if self.buf.len() < 2 {
            return Ok(None);
        }
        let b0 = self.buf[0];
        let b1 = self.buf[1];
        if b0 & 0x70 != 0 {
            return Err("websocket: bit RSV terisi tanpa ekstensi yang dinegosiasikan".into());
        }
        let fin = b0 & 0x80 != 0;
        let opcode = WsOpcode::from_code(b0 & 0x0f)
            .ok_or_else(|| format!("websocket: opcode tidak dikenal {}", b0 & 0x0f))?;
        if b1 & 0x80 != 0 {
            return Err("websocket: frame server bermask dilarang RFC 6455".into());
        }
        let mut offset = 2usize;
        let len = match b1 & 0x7f {
            126 => {
                if self.buf.len() < offset + 2 {
                    return Ok(None);
                }
                let v = u16::from_be_bytes([self.buf[offset], self.buf[offset + 1]]);
                offset += 2;
                usize::from(v)
            }
            127 => {
                if self.buf.len() < offset + 8 {
                    return Ok(None);
                }
                let mut raw = [0u8; 8];
                raw.copy_from_slice(&self.buf[offset..offset + 8]);
                offset += 8;
                let v = u64::from_be_bytes(raw);
                if v > MAX_WS_MESSAGE_BYTES as u64 {
                    return Err("websocket: payload melewati batas pesan".into());
                }
                v as usize
            }
            n => usize::from(n),
        };
        if len > MAX_WS_MESSAGE_BYTES {
            return Err("websocket: payload melewati batas pesan".into());
        }
        if opcode.is_control() && (!fin || len > 125) {
            return Err(
                "websocket: frame kontrol tidak boleh terfragmentasi atau >125 byte".into(),
            );
        }
        if self.buf.len() < offset + len {
            return Ok(None);
        }
        let payload = self.buf[offset..offset + len].to_vec();
        self.buf.drain(..offset + len);
        Ok(Some(WsFrame {
            fin,
            opcode,
            payload,
        }))
    }
}

/// Perakit pesan terfragmentasi: frame data + continuation
/// menjadi satu pesan; frame kontrol diserahkan apa adanya di
/// tengah fragmentasi (ping wajib dibalas pong tanpa menunggu
/// pesan utuh).
#[derive(Debug, Default)]
pub struct WsMessageAssembler {
    partial: Option<(WsOpcode, Vec<u8>)>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum WsEvent {
    Message(WsOpcode, Vec<u8>),
    Ping(Vec<u8>),
    Pong(Vec<u8>),
    Close(Vec<u8>),
}

impl WsMessageAssembler {
    pub fn new() -> Self {
        Self::default()
    }
    /// Byte pesan terfragmentasi yang sedang ditahan (0 bila
    /// tidak ada fragmentasi berjalan).
    pub fn partial_len(&self) -> usize {
        self.partial.as_ref().map(|(_, d)| d.len()).unwrap_or(0)
    }
    pub fn push_frame(&mut self, frame: WsFrame) -> Result<Option<WsEvent>, String> {
        // Batas diperiksa SEBELUM payload disalin/digabung:
        // frame yang sudah melewati batas tidak pernah masuk
        // buffer perakit, berapa pun kecil fragmentasinya.
        if frame.opcode.is_control() && frame.payload.len() > 125 {
            return Err("websocket: frame kontrol melewati 125 byte".into());
        }
        match frame.opcode {
            WsOpcode::Ping => Ok(Some(WsEvent::Ping(frame.payload))),
            WsOpcode::Pong => Ok(Some(WsEvent::Pong(frame.payload))),
            WsOpcode::Close => Ok(Some(WsEvent::Close(frame.payload))),
            WsOpcode::Text | WsOpcode::Binary => {
                if self.partial.is_some() {
                    return Err("websocket: frame data baru di tengah fragmentasi".into());
                }
                if frame.payload.len() > MAX_WS_MESSAGE_BYTES {
                    return Err("websocket: pesan melewati batas ukuran".into());
                }
                if frame.fin {
                    Ok(Some(WsEvent::Message(frame.opcode, frame.payload)))
                } else {
                    self.partial = Some((frame.opcode, frame.payload));
                    Ok(None)
                }
            }
            WsOpcode::Continuation => {
                let held = self.partial_len();
                if self.partial.is_none() {
                    return Err("websocket: continuation tanpa frame awal".into());
                }
                let total = held
                    .checked_add(frame.payload.len())
                    .ok_or("websocket: pesan terfragmentasi melewati batas")?;
                if total > MAX_WS_MESSAGE_BYTES {
                    // Fragmentasi gugur seluruhnya: sisa pesan
                    // tidak ditahan dan continuation berikutnya
                    // yatim, bukan menyambung data basi.
                    self.partial = None;
                    return Err("websocket: pesan terfragmentasi melewati batas".into());
                }
                let (opcode, mut data) = self.partial.take().expect("partial diperiksa di atas");
                data.extend_from_slice(&frame.payload);
                if frame.fin {
                    Ok(Some(WsEvent::Message(opcode, data)))
                } else {
                    self.partial = Some((opcode, data));
                    Ok(None)
                }
            }
        }
    }
}

// ----------------------------------------------------------------
// JSON minimal (duplikasi sadar dari mcp_transport: modul mandiri)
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
        if text.len() > super::MAX_WS_MESSAGE_BYTES {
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
// Transport WebSocket + handshake klien
// ----------------------------------------------------------------

/// Batas transport teks WebSocket. Produksi: `TcpWsTransport`
/// ke endpoint CDP Chrome (`ws://127.0.0.1:9222/devtools/...`);
/// tes: transport simulasi deterministik.
pub trait WsTransport {
    fn send_text(&mut self, text: &str) -> Result<(), String>;
    fn recv_text(&mut self) -> Result<String, String>;
    /// Pasang deadline total penerimaan berikutnya (None =
    /// lepas). Transport soket nyata menegakkannya pada setiap
    /// baca, termasuk di tengah fragmentasi dan sesudah ping;
    /// transport simulasi boleh mengabaikannya karena
    /// `CdpClient` juga memeriksa deadline di antara pesan.
    fn set_recv_deadline(&mut self, _deadline: Option<Instant>) {}
}

/// Tolak karakter yang bisa membelah baris permintaan/header:
/// kontrol (termasuk CR, LF, NUL, tab), spasi, DEL, backslash,
/// dan percent-encoding yang terdekode menjadi salah satunya
/// (%0d, %0a, %00, %20, %09, ...). Obs-fold (CRLF + spasi/tab)
/// gugur oleh aturan yang sama karena CR/LF-nya sendiri ditolak.
fn reject_unsafe_chars(text: &str, what: &str) -> Result<(), String> {
    let bytes = text.as_bytes();
    let mut i = 0;
    while i < bytes.len() {
        let b = bytes[i];
        if b <= 0x20 || b == 0x7f || b == b'\\' {
            return Err(format!(
                "CDP: {what} memuat spasi/karakter kontrol yang ditolak"
            ));
        }
        if b == b'%' {
            let hex = text
                .get(i + 1..i + 3)
                .ok_or_else(|| format!("CDP: percent-encoding {what} terpotong"))?;
            let decoded = u8::from_str_radix(hex, 16)
                .map_err(|_| format!("CDP: percent-encoding {what} tidak valid"))?;
            if decoded <= 0x20 || decoded == 0x7f || decoded == b'\\' {
                return Err(format!(
                    "CDP: {what} memuat percent-encoding karakter kontrol yang ditolak"
                ));
            }
            i += 3;
            continue;
        }
        i += 1;
    }
    Ok(())
}

fn validate_ws_path(path: &str) -> Result<(), String> {
    if !path.starts_with('/') || path.contains('#') {
        return Err("CDP: path URL harus diawali / tanpa fragment".into());
    }
    reject_unsafe_chars(path, "path")
}

/// Host loopback persis untuk endpoint CDP: hanya
/// `127.0.0.1`, `localhost`, atau `::1`. Bentuk lain apa pun —
/// IP metadata cloud, nama DNS, 0.0.0.0, [::], IPv4-mapped
/// ::ffff:127.0.0.1, IP integer/oktal/hex, localhost bertitik
/// akhir — bukan loopback persis dan ditolak sebelum koneksi.
pub fn is_exact_loopback_host(host: &str) -> bool {
    matches!(host, "127.0.0.1" | "localhost" | "::1")
}

fn parse_port(text: &str) -> Result<u16, String> {
    if text.is_empty() || !text.bytes().all(|b| b.is_ascii_digit()) {
        return Err("CDP: port URL tidak valid".into());
    }
    let port: u32 = text
        .parse()
        .map_err(|_| "CDP: port URL tidak valid".to_string())?;
    if port == 0 || port > 65_535 {
        return Err("CDP: port URL di luar 1-65535".into());
    }
    Ok(port as u16)
}

/// Otoritas `host[:port]` / `[::1][:port]` loopback persis.
fn parse_loopback_authority(authority: &str) -> Result<(String, u16), String> {
    if authority.is_empty() || authority.contains('@') || authority.contains('%') {
        return Err("CDP: otoritas URL tidak valid (userinfo/percent ditolak)".into());
    }
    reject_unsafe_chars(authority, "host")?;
    let (host, port) = if let Some(stripped) = authority.strip_prefix('[') {
        match stripped.split_once(']') {
            Some((inside, "")) => (inside.to_string(), 80u16),
            Some((inside, after)) => {
                let p = after.strip_prefix(':').ok_or("CDP: port URL tidak valid")?;
                (inside.to_string(), parse_port(p)?)
            }
            None => return Err("CDP: host IPv6 URL tidak valid".into()),
        }
    } else {
        if authority.contains('[') || authority.contains(']') {
            return Err("CDP: host URL tidak valid".into());
        }
        match authority.rsplit_once(':') {
            Some((h, p)) => {
                if h.contains(':') {
                    return Err("CDP: host IPv6 harus dalam kurung siku".into());
                }
                (h.to_string(), parse_port(p)?)
            }
            None => (authority.to_string(), 80u16),
        }
    };
    if !is_exact_loopback_host(&host) {
        return Err(format!(
            "CDP: host '{host}' bukan loopback persis (127.0.0.1/localhost/::1); koneksi tidak dibuka"
        ));
    }
    Ok((host, port))
}

/// Bangun permintaan handshake upgrade klien. Host wajib
/// otoritas loopback persis, path wajib bersih dari spasi/
/// kontrol/percent-encoding kontrol, kunci wajib base64 —
/// tidak ada satu pun yang bisa menyisipkan header/baris baru.
pub fn build_handshake_request(
    host: &str,
    path: &str,
    client_key_b64: &str,
) -> Result<String, String> {
    parse_loopback_authority(host)?;
    validate_ws_path(path)?;
    // Kunci RFC 6455 adalah nonce 16 byte ter-base64; bentuk
    // lain (padding di tengah, panjang salah) ditolak.
    match base64_decode(client_key_b64) {
        Ok(raw) if raw.len() == 16 => {}
        _ => return Err("CDP: kunci handshake bukan base64 16 byte yang valid".into()),
    }
    Ok(format!(
        "GET {path} HTTP/1.1\r\nHost: {host}\r\nUpgrade: websocket\r\nConnection: Upgrade\r\nSec-WebSocket-Key: {client_key_b64}\r\nSec-WebSocket-Version: 13\r\n\r\n"
    ))
}

/// Validasi balasan handshake server: status 101, header
/// Upgrade/Connection benar, dan Sec-WebSocket-Accept cocok
/// persis dengan kunci yang dikirim. Mengembalikan sisa byte
/// sesudah kepala (frame bisa sudah menempel di paket sama).
pub fn validate_handshake_response(bytes: &[u8], client_key_b64: &str) -> Result<usize, String> {
    // Kepala dicari di byte mentah dan hanya kepala yang
    // didekode: frame pertama bisa sudah menempel sesudah
    // kepala di paket yang sama dan byte-nya bukan UTF-8.
    let end = bytes
        .windows(4)
        .position(|w| w == b"\r\n\r\n")
        .map(|i| i + 4)
        .ok_or("websocket: balasan handshake belum lengkap")?;
    let text = std::str::from_utf8(&bytes[..end])
        .map_err(|_| "websocket: balasan handshake bukan UTF-8".to_string())?;
    let mut lines = text[..end].split("\r\n");
    let status = lines.next().unwrap_or("");
    if !status.starts_with("HTTP/1.1 101") && !status.starts_with("HTTP/1.0 101") {
        return Err(format!("websocket: handshake ditolak server: {status}"));
    }
    let mut upgrade_ok = false;
    let mut connection_ok = false;
    let mut accept: Option<String> = None;
    for line in lines {
        if let Some((name, value)) = line.split_once(':') {
            let value = value.trim();
            match name.trim().to_ascii_lowercase().as_str() {
                "upgrade" => upgrade_ok = value.eq_ignore_ascii_case("websocket"),
                "connection" => {
                    connection_ok = value
                        .split(',')
                        .any(|t| t.trim().eq_ignore_ascii_case("upgrade"))
                }
                "sec-websocket-accept" => accept = Some(value.to_string()),
                _ => {}
            }
        }
    }
    if !upgrade_ok || !connection_ok {
        return Err("websocket: header Upgrade/Connection balasan tidak benar".into());
    }
    let expected = websocket_accept(client_key_b64);
    match accept {
        Some(got) if got == expected => Ok(end),
        Some(got) => Err(format!(
            "websocket: Sec-WebSocket-Accept tidak cocok (dapat {got}, harap {expected})"
        )),
        None => Err("websocket: Sec-WebSocket-Accept absen".into()),
    }
}

/// Parse URL `ws://host[:port]/path` endpoint CDP lokal.
/// Host wajib loopback persis (lihat `is_exact_loopback_host`);
/// `wss://` ditolak jujur: TLS tangan di luar cakupan modul
/// ini dan endpoint CDP lokal Chrome memang ws polos.
pub fn parse_ws_url(url: &str) -> Result<(String, u16, String), String> {
    reject_unsafe_chars(url, "URL")?;
    let rest = url
        .strip_prefix("ws://")
        .ok_or("CDP: URL harus ws:// (wss/TLS belum didukung modul ini)")?;
    let (authority, path) = match rest.find('/') {
        Some(i) => (&rest[..i], &rest[i..]),
        None => (rest, "/"),
    };
    let (host, port) = parse_loopback_authority(authority)?;
    validate_ws_path(path)?;
    Ok((host, port, path.to_string()))
}

/// Kunci handshake dari entropi OS (`/dev/urandom` di
/// Linux/macOS; di Windows pemanggil menyuplai kunci sendiri
/// lewat `connect_with_key`). Cadangan waktu+pid hanya bila
/// urandom tidak terbaca — kunci WebSocket bukan rahasia,
/// fungsinya anti-cache, bukan autentikasi.
pub fn random_client_key() -> String {
    let mut raw = [0u8; 16];
    if let Ok(mut f) = std::fs::File::open("/dev/urandom") {
        if f.read_exact(&mut raw).is_ok() {
            return base64_encode(&raw);
        }
    }
    let seed = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_nanos() as u64)
        .unwrap_or(0)
        ^ u64::from(std::process::id()).wrapping_mul(0x9E37_79B9_7F4A_7C15);
    let mut x = seed | 1;
    for b in &mut raw {
        x ^= x << 13;
        x ^= x >> 7;
        x ^= x << 17;
        *b = x as u8;
    }
    base64_encode(&raw)
}

/// Transport WebSocket nyata di atas TCP: handshake tangan,
/// frame klien bermask, ping dibalas pong, close dihormati.
pub struct TcpWsTransport {
    stream: TcpStream,
    decoder: WsFrameDecoder,
    assembler: WsMessageAssembler,
    mask_counter: u32,
    recv_deadline: Option<Instant>,
}

impl TcpWsTransport {
    pub fn connect(url: &str) -> Result<Self, String> {
        Self::connect_with_key(url, &random_client_key())
    }

    pub fn connect_with_key(url: &str, client_key_b64: &str) -> Result<Self, String> {
        let (host, port, path) = parse_ws_url(url)?;
        // Sambung ke alamat IP literal loopback, bukan lewat
        // resolusi nama: `localhost` tidak pernah ditanyakan ke
        // DNS sehingga tidak ada celah rebinding di antara
        // validasi dan koneksi.
        let addr: std::net::SocketAddr = if host == "::1" {
            (std::net::Ipv6Addr::LOCALHOST, port).into()
        } else {
            (std::net::Ipv4Addr::LOCALHOST, port).into()
        };
        let mut stream = TcpStream::connect(addr)
            .map_err(|e| format!("CDP: gagal sambung {host}:{port}: {e}"))?;
        let _ = stream.set_read_timeout(Some(Duration::from_secs(30)));
        let _ = stream.set_write_timeout(Some(Duration::from_secs(30)));
        let authority = if host.contains(':') {
            format!("[{host}]:{port}")
        } else {
            format!("{host}:{port}")
        };
        let request = build_handshake_request(&authority, &path, client_key_b64)?;
        stream
            .write_all(request.as_bytes())
            .map_err(|e| format!("CDP: gagal kirim handshake: {e}"))?;
        let mut buf: Vec<u8> = Vec::new();
        let mut chunk = [0u8; 4096];
        // Deadline total handshake: tetes byte lambat tidak
        // mereset batas 30 detik per baca.
        let handshake_deadline = Instant::now() + CDP_CALL_DEADLINE;
        let head_len = loop {
            match validate_handshake_response(&buf, client_key_b64) {
                Ok(n) => break n,
                Err(e) if e.contains("belum lengkap") => {
                    if buf.len() > 16_384 {
                        return Err("websocket: balasan handshake melewati batas".into());
                    }
                    let remaining = handshake_deadline
                        .checked_duration_since(Instant::now())
                        .filter(|d| !d.is_zero())
                        .ok_or("CDP: deadline total handshake terlampaui")?;
                    let _ = stream.set_read_timeout(Some(remaining));
                    let n = stream
                        .read(&mut chunk)
                        .map_err(|e| format!("CDP: gagal baca handshake: {e}"))?;
                    if n == 0 {
                        return Err("CDP: koneksi tertutup saat handshake".into());
                    }
                    buf.extend_from_slice(&chunk[..n]);
                }
                Err(e) => return Err(e),
            }
        };
        let mut decoder = WsFrameDecoder::new();
        if buf.len() > head_len {
            decoder.push(&buf[head_len..]);
        }
        Ok(Self {
            stream,
            decoder,
            assembler: WsMessageAssembler::new(),
            mask_counter: 0,
            recv_deadline: None,
        })
    }

    fn next_mask(&mut self) -> [u8; 4] {
        // RFC 6455: kunci mask harus tak tertebak. Ambil dari
        // entropi OS; counter hanya cadangan bila urandom absen
        // (mis. Windows tanpa /dev/urandom).
        let mut raw = [0u8; 4];
        if let Ok(mut f) = std::fs::File::open("/dev/urandom") {
            if f.read_exact(&mut raw).is_ok() {
                return raw;
            }
        }
        self.mask_counter = self.mask_counter.wrapping_add(1);
        let x = self.mask_counter.wrapping_mul(0x9E37_79B9).rotate_left(13);
        x.to_be_bytes()
    }

    fn send_frame(&mut self, opcode: WsOpcode, payload: &[u8]) -> Result<(), String> {
        let mask = self.next_mask();
        let frame = encode_client_frame(opcode, payload, mask);
        self.stream
            .write_all(&frame)
            .map_err(|e| format!("CDP: gagal kirim frame: {e}"))
    }
}

impl WsTransport for TcpWsTransport {
    fn send_text(&mut self, text: &str) -> Result<(), String> {
        self.send_frame(WsOpcode::Text, text.as_bytes())
    }

    fn set_recv_deadline(&mut self, deadline: Option<Instant>) {
        self.recv_deadline = deadline;
        // Kirim permintaan juga di dalam deadline total yang
        // sama, bukan timeout tulis 30 detik terpisah.
        if let Some(deadline) = deadline {
            if let Some(remaining) = deadline
                .checked_duration_since(Instant::now())
                .filter(|d| !d.is_zero())
            {
                let _ = self.stream.set_write_timeout(Some(remaining));
            }
        }
    }

    fn recv_text(&mut self) -> Result<String, String> {
        // Tanpa deadline terpasang pun penerimaan dibatasi
        // total CDP_CALL_DEADLINE sejak panggilan ini mulai;
        // ping/pong/fragmentasi tidak menggesernya.
        let deadline = self
            .recv_deadline
            .unwrap_or_else(|| Instant::now() + CDP_CALL_DEADLINE);
        let mut chunk = [0u8; 16_384];
        loop {
            if let Some(frame) = self.decoder.next_frame()? {
                if let Some(event) = self.assembler.push_frame(frame)? {
                    match event {
                        WsEvent::Message(WsOpcode::Text, data) => {
                            return String::from_utf8(data)
                                .map_err(|_| "CDP: pesan teks bukan UTF-8".to_string());
                        }
                        WsEvent::Message(_, _) => {
                            return Err("CDP: pesan biner tidak diharapkan dari CDP".into());
                        }
                        WsEvent::Ping(data) => {
                            self.send_frame(WsOpcode::Pong, &data)?;
                        }
                        WsEvent::Pong(_) => {}
                        WsEvent::Close(_) => {
                            let _ = self.send_frame(WsOpcode::Close, &[]);
                            return Err("CDP: server menutup WebSocket".into());
                        }
                    }
                }
                continue;
            }
            let remaining = deadline
                .checked_duration_since(Instant::now())
                .filter(|d| !d.is_zero())
                .ok_or("CDP: deadline total penerimaan terlampaui")?;
            let _ = self.stream.set_read_timeout(Some(remaining));
            let n = self.stream.read(&mut chunk).map_err(|e| {
                // Timeout soket dipasang persis sisa deadline,
                // jadi WouldBlock/TimedOut berarti deadline.
                if Instant::now() >= deadline
                    || matches!(
                        e.kind(),
                        std::io::ErrorKind::WouldBlock | std::io::ErrorKind::TimedOut
                    )
                {
                    "CDP: deadline total penerimaan terlampaui".to_string()
                } else {
                    format!("CDP: gagal baca frame: {e}")
                }
            })?;
            if n == 0 {
                return Err("CDP: koneksi tertutup".into());
            }
            self.decoder.push(&chunk[..n]);
        }
    }
}

// ----------------------------------------------------------------
// Klien CDP JSON-RPC di atas transport
// ----------------------------------------------------------------

/// Klien CDP: id naik monoton, event asinkron yang menyela
/// respons dikumpulkan (bukan dibuang, bukan mengacaukan
/// korelasi), `sessionId` didukung untuk target terpasang.
pub struct CdpClient<T: WsTransport> {
    pub transport: T,
    next_id: u64,
    pub events: Vec<Value>,
    pub session_id: Option<String>,
}

impl<T: WsTransport> CdpClient<T> {
    pub fn new(transport: T) -> Self {
        Self {
            transport,
            next_id: 0,
            events: Vec::new(),
            session_id: None,
        }
    }

    /// Simpan event asinkron dengan batas keras: sesudah
    /// `MAX_CDP_EVENTS`, yang tertua dibuang lebih dulu.
    fn push_event(&mut self, msg: Value) {
        if self.events.len() >= MAX_CDP_EVENTS {
            let excess = self.events.len() + 1 - MAX_CDP_EVENTS;
            self.events.drain(..excess);
        }
        self.events.push(msg);
    }

    /// Panggil satu method CDP dan tunggu respons ber-id sama,
    /// dengan deadline total `CDP_CALL_DEADLINE`.
    pub fn call(&mut self, method: &str, params: Value) -> Result<Value, String> {
        self.call_with_deadline(method, params, CDP_CALL_DEADLINE)
    }

    /// Seperti `call`, dengan anggaran waktu total eksplisit.
    /// Deadline mencakup kirim + seluruh penantian respons:
    /// event asinkron, respons id lain, dan ping yang menyela
    /// tidak menggesernya. Galat protokol CDP (`error`) dan
    /// pengecualian JS (`exceptionDetails` pada
    /// Runtime.evaluate) menjadi `Err` terbaca, bukan hasil
    /// kosong yang menipu.
    pub fn call_with_deadline(
        &mut self,
        method: &str,
        params: Value,
        budget: Duration,
    ) -> Result<Value, String> {
        let deadline = Instant::now() + budget;
        let result = self.call_until(method, params, deadline);
        self.transport.set_recv_deadline(None);
        result
    }

    fn call_until(
        &mut self,
        method: &str,
        params: Value,
        deadline: Instant,
    ) -> Result<Value, String> {
        self.next_id += 1;
        let id = self.next_id;
        let mut pairs = vec![
            ("id", Value::Num(id as f64)),
            ("method", Value::Str(method.to_string())),
            ("params", params),
        ];
        if let Some(session) = &self.session_id {
            pairs.push(("sessionId", Value::Str(session.clone())));
        }
        let request = Value::obj(pairs).to_string_compact();
        self.transport.set_recv_deadline(Some(deadline));
        self.transport.send_text(&request)?;
        loop {
            if Instant::now() >= deadline {
                return Err(format!(
                    "CDP {method}: deadline total terlampaui sebelum respons tiba"
                ));
            }
            let text = self.transport.recv_text()?;
            let msg = json::parse(&text)?;
            match msg.get("id").and_then(Value::as_u64) {
                Some(got) if got == id => {
                    if let Some(error) = msg.get("error") {
                        let message = error
                            .get("message")
                            .and_then(Value::as_str)
                            .unwrap_or("galat CDP tanpa pesan");
                        return Err(format!("CDP {method}: {message}"));
                    }
                    let result = msg.get("result").cloned().unwrap_or(Value::Null);
                    if let Some(exc) = result.get("exceptionDetails") {
                        let text = exc
                            .get("exception")
                            .and_then(|e| e.get("description"))
                            .and_then(Value::as_str)
                            .or_else(|| exc.get("text").and_then(Value::as_str))
                            .unwrap_or("pengecualian JS tanpa deskripsi");
                        return Err(format!("CDP {method}: pengecualian JS: {text}"));
                    }
                    return Ok(result);
                }
                Some(_) => {
                    // Respons id lain (tidak diharapkan pada
                    // klien sekuensial): simpan sebagai event
                    // supaya tidak hilang diam-diam.
                    self.push_event(msg);
                }
                None => self.push_event(msg),
            }
        }
    }

    /// `Runtime.evaluate` dengan returnByValue; mengembalikan
    /// nilai JS apa adanya sebagai JSON.
    pub fn evaluate(&mut self, expression: &str) -> Result<Value, String> {
        let result = self.call(
            "Runtime.evaluate",
            Value::obj(vec![
                ("expression", Value::Str(expression.to_string())),
                ("returnByValue", Value::Bool(true)),
                ("awaitPromise", Value::Bool(true)),
            ]),
        )?;
        Ok(result
            .get("result")
            .and_then(|r| r.get("value"))
            .cloned()
            .unwrap_or(Value::Null))
    }

    pub fn navigate(&mut self, url: &str) -> Result<String, String> {
        let result = self.call(
            "Page.navigate",
            Value::obj(vec![("url", Value::Str(url.to_string()))]),
        )?;
        if let Some(err) = result.get("errorText").and_then(Value::as_str) {
            if !err.is_empty() {
                return Err(format!("navigasi ke {url} gagal: {err}"));
            }
        }
        let frame = result.get("frameId").and_then(Value::as_str).unwrap_or("-");
        Ok(format!("navigasi {url} frame={frame}"))
    }
}

// ----------------------------------------------------------------
// DOM terindeks nomor (pola browser-use)
// ----------------------------------------------------------------

/// Elemen DOM interaktif terindeks. Indeks 1-based sesuai
/// urutan dokumen; `data-semar-index` ditanam skrip indeks
/// supaya aksi berikutnya menunjuk elemen yang sama persis.
#[derive(Debug, Clone, PartialEq)]
pub struct DomElement {
    pub index: usize,
    pub tag: String,
    pub role: String,
    pub name: String,
    pub text: String,
    pub href: String,
    pub input_type: String,
    pub placeholder: String,
    pub x: f64,
    pub y: f64,
    pub w: f64,
    pub h: f64,
}

impl DomElement {
    pub fn center(&self) -> (f64, f64) {
        (self.x + self.w / 2.0, self.y + self.h / 2.0)
    }
    pub fn render_line(&self) -> String {
        let label = if !self.name.is_empty() {
            self.name.clone()
        } else if !self.text.is_empty() {
            self.text.clone()
        } else if !self.placeholder.is_empty() {
            self.placeholder.clone()
        } else {
            String::new()
        };
        let mut extra = String::new();
        if !self.href.is_empty() {
            extra.push_str(&format!(" href={}", self.href));
        }
        if !self.input_type.is_empty() {
            extra.push_str(&format!(" type={}", self.input_type));
        }
        format!(
            "[{}] <{}> {:?}{} ({:.0},{:.0} {:.0}x{:.0})",
            self.index, self.tag, label, extra, self.x, self.y, self.w, self.h
        )
    }
}

/// Skrip indeks DOM: kumpulkan elemen interaktif terlihat,
/// tanam `data-semar-index`, kembalikan JSON string. Batas
/// 512 elemen supaya halaman raksasa tidak membanjiri konteks.
pub const DOM_INDEX_JS: &str = r#"(() => {
  const sel = 'a[href],button,input,select,textarea,[role="button"],[role="link"],[role="textbox"],[role="checkbox"],[role="radio"],[role="tab"],[role="menuitem"],[contenteditable="true"],[tabindex]';
  const out = [];
  const els = document.querySelectorAll(sel);
  for (const el of els) {
    if (out.length >= 512) break;
    const r = el.getBoundingClientRect();
    const style = getComputedStyle(el);
    if (r.width <= 0 || r.height <= 0 || style.visibility === 'hidden' || style.display === 'none') continue;
    const idx = out.length + 1;
    el.setAttribute('data-semar-index', String(idx));
    const name = (el.getAttribute('aria-label') || el.getAttribute('title') || '').trim();
    const text = (el.innerText || el.value || '').trim().replace(/\s+/g, ' ').slice(0, 120);
    out.push({
      index: idx,
      tag: el.tagName.toLowerCase(),
      role: el.getAttribute('role') || '',
      name: name.slice(0, 120),
      text: text,
      href: el.href || '',
      input_type: el.getAttribute('type') || '',
      placeholder: el.getAttribute('placeholder') || '',
      x: r.x, y: r.y, w: r.width, h: r.height
    });
  }
  return JSON.stringify({url: location.href, title: document.title, elements: out});
})()"#;

/// Hasil satu pengambilan DOM terindeks.
#[derive(Debug, Clone, PartialEq)]
pub struct DomSnapshot {
    pub url: String,
    pub title: String,
    pub elements: Vec<DomElement>,
}

impl DomSnapshot {
    pub fn by_index(&self, index: usize) -> Option<&DomElement> {
        self.elements.iter().find(|e| e.index == index)
    }
    /// Ringkasan DOM untuk observasi replan: indeks, tag, dan
    /// label terpotong saja. Tanpa href (bisa memuat token
    /// query), tanpa nilai kolom, tanpa koordinat.
    pub fn ringkasan_observasi(&self, maks_elemen: usize) -> String {
        let mut out = format!(
            "halaman {:?} elemen={}\n",
            self.title.chars().take(80).collect::<String>(),
            self.elements.len()
        );
        for el in self.elements.iter().take(maks_elemen) {
            let label = if !el.name.is_empty() {
                &el.name
            } else if !el.text.is_empty() {
                &el.text
            } else {
                &el.placeholder
            };
            out.push_str(&format!(
                "[{}] <{}> {:?}\n",
                el.index,
                el.tag,
                label.chars().take(80).collect::<String>()
            ));
        }
        out
    }
    pub fn render_text(&self) -> String {
        let mut out = format!(
            "halaman {:?} {} elemen={}\n",
            self.title,
            self.url,
            self.elements.len()
        );
        for el in &self.elements {
            out.push_str(&el.render_line());
            out.push('\n');
        }
        out
    }
}

/// Parse JSON hasil `DOM_INDEX_JS` (string JSON di dalam nilai
/// evaluate, atau objeknya langsung).
pub fn parse_dom_snapshot(value: &Value) -> Result<DomSnapshot, String> {
    let owned;
    let root = match value {
        Value::Str(s) => {
            owned = json::parse(s)?;
            &owned
        }
        other => other,
    };
    let elements_json = match root.get("elements") {
        Some(Value::Arr(items)) => items.clone(),
        _ => return Err("DOM: field elements absen/bukan array".into()),
    };
    let mut elements = Vec::with_capacity(elements_json.len());
    for item in &elements_json {
        let text = |key: &str| {
            item.get(key)
                .and_then(Value::as_str)
                .unwrap_or("")
                .to_string()
        };
        let num = |key: &str| match item.get(key) {
            Some(Value::Num(n)) => *n,
            _ => 0.0,
        };
        elements.push(DomElement {
            index: item
                .get("index")
                .and_then(Value::as_u64)
                .unwrap_or((elements.len() + 1) as u64) as usize,
            tag: text("tag"),
            role: text("role"),
            name: text("name"),
            text: text("text"),
            href: text("href"),
            input_type: text("input_type"),
            placeholder: text("placeholder"),
            x: num("x"),
            y: num("y"),
            w: num("w"),
            h: num("h"),
        });
    }
    Ok(DomSnapshot {
        url: root
            .get("url")
            .and_then(Value::as_str)
            .unwrap_or("")
            .to_string(),
        title: root
            .get("title")
            .and_then(Value::as_str)
            .unwrap_or("")
            .to_string(),
        elements,
    })
}

/// Normalisasi label elemen untuk perbandingan identitas:
/// spasi beruntun dilipat, ujung dipotong (sama seperti skrip
/// indeks DOM menghasilkan name/text).
fn normalize_dom_label(text: &str) -> String {
    text.split_whitespace().collect::<Vec<_>>().join(" ")
}

/// Verifikasi elemen hidup di halaman masih elemen yang sama
/// dengan snapshot terakhir: tag wajib sama persis, dan label
/// name/text (name bila ada, selain itu text) wajib sama bila
/// dilaporkan. href/input_type/placeholder ikut dibandingkan
/// bila dilaporkan. Field name/text yang absen hanya terjadi
/// pada transport simulasi lama; skrip verifikasi produksi di
/// modul ini selalu melaporkannya, jadi jalur nyata selalu
/// terverifikasi penuh. Indeks saja BUKAN identitas: elemen
/// lain yang menempati indeks sama sesudah DOM berubah
/// ditolak, bukan diklik/diketik.
pub fn verify_dom_identity(expected: &DomElement, info: &Value) -> Result<(), String> {
    if info.get("found").and_then(Value::as_bool) != Some(true) {
        return Err("elemen tidak ditemukan di halaman".into());
    }
    let tag = info
        .get("tag")
        .and_then(Value::as_str)
        .ok_or("tag elemen hidup tidak dilaporkan")?;
    if !tag.eq_ignore_ascii_case(&expected.tag) {
        return Err(format!(
            "tag berubah dari <{}> menjadi <{}>",
            expected.tag, tag
        ));
    }
    if info.get("name").is_some() || info.get("text").is_some() {
        let actual_name = info.get("name").and_then(Value::as_str).unwrap_or("");
        let actual_text = info.get("text").and_then(Value::as_str).unwrap_or("");
        let actual_label = if actual_name.trim().is_empty() {
            actual_text
        } else {
            actual_name
        };
        let expected_label = if expected.name.trim().is_empty() {
            expected.text.as_str()
        } else {
            expected.name.as_str()
        };
        if normalize_dom_label(actual_label) != normalize_dom_label(expected_label) {
            return Err(format!(
                "label berubah dari {:?} menjadi {:?}",
                normalize_dom_label(expected_label),
                normalize_dom_label(actual_label)
            ));
        }
    }
    for (key, expected_value) in [
        ("href", expected.href.as_str()),
        ("input_type", expected.input_type.as_str()),
        ("placeholder", expected.placeholder.as_str()),
    ] {
        if let Some(actual) = info.get(key).and_then(Value::as_str) {
            if actual != expected_value {
                return Err(format!(
                    "{key} berubah dari {expected_value:?} menjadi {actual:?}"
                ));
            }
        }
    }
    Ok(())
}

/// Potongan JS identitas elemen, persis cara `DOM_INDEX_JS`
/// menghitung name/text supaya perbandingannya setara.
const DOM_IDENTITY_JS: &str = "const name=(el.getAttribute('aria-label')||el.getAttribute('title')||'').trim().slice(0,120); const text=(el.innerText||el.value||'').trim().replace(/\\s+/g,' ').slice(0,120);";

/// Sesi browser di atas klien CDP: snapshot DOM terindeks +
/// aksi per indeks dengan verifikasi elemen masih ada.
pub struct BrowserSession<T: WsTransport> {
    pub client: CdpClient<T>,
    pub last: Option<DomSnapshot>,
    pub actions_executed: u64,
    pub stale_rejected: u64,
}

impl<T: WsTransport> BrowserSession<T> {
    pub fn new(transport: T) -> Self {
        Self {
            client: CdpClient::new(transport),
            last: None,
            actions_executed: 0,
            stale_rejected: 0,
        }
    }

    pub fn snapshot_dom(&mut self) -> Result<DomSnapshot, String> {
        let value = self.client.evaluate(DOM_INDEX_JS)?;
        let snap = parse_dom_snapshot(&value)?;
        self.last = Some(snap.clone());
        Ok(snap)
    }

    pub fn navigate(&mut self, url: &str) -> Result<String, String> {
        let msg = self.client.navigate(url)?;
        self.actions_executed += 1;
        self.last = None;
        Ok(msg)
    }

    /// Elemen snapshot terakhir untuk indeks ini, atau galat
    /// basi: tanpa snapshot / indeks di luar snapshot tidak
    /// ada identitas yang bisa diverifikasi, jadi tidak ada
    /// aksi yang dikirim.
    fn expected_for_action(&mut self, index: usize, action: &str) -> Result<DomElement, String> {
        let expected = self
            .last
            .as_ref()
            .and_then(|snap| snap.by_index(index).cloned());
        match expected {
            Some(el) => Ok(el),
            None => {
                self.stale_rejected += 1;
                Err(format!(
                    "indeks DOM [{index}] tidak ada di snapshot terakhir; ambil snapshot DOM ulang, tidak ada {action} yang dikirim"
                ))
            }
        }
    }

    /// JS pemeriksaan identitas di dalam halaman sebelum aksi
    /// JS (fokus/klik fallback): tag + label harus masih sama
    /// dengan snapshot, diperiksa pada elemen yang sama yang
    /// akan diaksi, tanpa celah tukar elemen antar-evaluate.
    fn identity_guard_js(expected: &DomElement) -> String {
        let label = if expected.name.trim().is_empty() {
            expected.text.as_str()
        } else {
            expected.name.as_str()
        };
        format!(
            "const expectedTag={}; const expectedLabel={}; {DOM_IDENTITY_JS} const label=(name||text).replace(/\\s+/g,' ').trim(); if (el.tagName.toLowerCase()!==expectedTag || label!==expectedLabel) return false;",
            Value::Str(expected.tag.to_lowercase()).to_string_compact(),
            Value::Str(normalize_dom_label(label)).to_string_compact(),
        )
    }

    /// Klik indeks DOM: elemen hidup diverifikasi tag +
    /// name/text-nya terhadap snapshot terakhir sebelum klik
    /// apa pun dikirim (indeks yang kini ditempati elemen lain
    /// ditolak basi), lalu klik mouse CDP sungguhan di pusat
    /// kotaknya; elemen tanpa kotak diklik lewat JS dengan
    /// pemeriksaan identitas ulang di dalam halaman.
    pub fn click_index(&mut self, index: usize) -> Result<String, String> {
        let expected = self.expected_for_action(index, "klik")?;
        let expr = format!(
            r#"(() => {{ const el = document.querySelector('[data-semar-index="{index}"]'); if (!el) return JSON.stringify({{found:false}}); el.scrollIntoView({{block:'center'}}); const r = el.getBoundingClientRect(); {DOM_IDENTITY_JS} return JSON.stringify({{found:true, tag: el.tagName.toLowerCase(), name: name, text: text, href: el.href || '', input_type: el.getAttribute('type') || '', placeholder: el.getAttribute('placeholder') || '', x: r.x + r.width/2, y: r.y + r.height/2, w: r.width, h: r.height}}); }})()"#
        );
        let value = self.client.evaluate(&expr)?;
        let info = match &value {
            Value::Str(s) => json::parse(s)?,
            other => other.clone(),
        };
        if let Err(reason) = verify_dom_identity(&expected, &info) {
            self.stale_rejected += 1;
            return Err(format!(
                "indeks DOM [{index}] sudah tidak ada atau berubah sejak snapshot ({reason}); ambil snapshot DOM ulang, tidak ada klik yang dikirim"
            ));
        }
        let num = |key: &str| match info.get(key) {
            Some(Value::Num(n)) => *n,
            _ => 0.0,
        };
        let (cx, cy, w, h) = (num("x"), num("y"), num("w"), num("h"));
        if w > 0.0 && h > 0.0 {
            for kind in ["mousePressed", "mouseReleased"] {
                self.client.call(
                    "Input.dispatchMouseEvent",
                    Value::obj(vec![
                        ("type", Value::Str(kind.into())),
                        ("x", Value::Num(cx)),
                        ("y", Value::Num(cy)),
                        ("button", Value::Str("left".into())),
                        ("clickCount", Value::Num(1.0)),
                    ]),
                )?;
            }
        } else {
            let guard = Self::identity_guard_js(&expected);
            let clicked = self.client.evaluate(&format!(
                r#"(() => {{ const el = document.querySelector('[data-semar-index="{index}"]'); if (!el) return false; {guard} el.click(); return true; }})()"#
            ))?;
            if clicked.as_bool() != Some(true) {
                self.stale_rejected += 1;
                return Err(format!(
                    "indeks DOM [{index}] berubah sebelum klik JS; ambil snapshot DOM ulang, tidak ada klik yang dikirim"
                ));
            }
        }
        self.actions_executed += 1;
        Ok(format!("klik [{index}] di ({cx:.0},{cy:.0})"))
    }

    /// Ketik ke indeks DOM: identitas elemen hidup (tag +
    /// name/text vs snapshot terakhir) diverifikasi sebelum
    /// fokus/teks apa pun; fokus sendiri memeriksa ulang
    /// identitas di dalam halaman. `submit` menekan Enter.
    pub fn type_index(&mut self, index: usize, text: &str, submit: bool) -> Result<String, String> {
        let expected = self.expected_for_action(index, "teks")?;
        let expr = format!(
            r#"(() => {{ const el = document.querySelector('[data-semar-index="{index}"]'); if (!el) return JSON.stringify({{found:false}}); el.scrollIntoView({{block:'center'}}); const r = el.getBoundingClientRect(); {DOM_IDENTITY_JS} return JSON.stringify({{found:true, tag: el.tagName.toLowerCase(), name: name, text: text, href: el.href || '', input_type: el.getAttribute('type') || '', placeholder: el.getAttribute('placeholder') || '', x: r.x + r.width/2, y: r.y + r.height/2, w: r.width, h: r.height}}); }})()"#
        );
        let value = self.client.evaluate(&expr)?;
        let info = match &value {
            Value::Str(s) => json::parse(s)?,
            other => other.clone(),
        };
        if let Err(reason) = verify_dom_identity(&expected, &info) {
            self.stale_rejected += 1;
            return Err(format!(
                "indeks DOM [{index}] sudah tidak ada atau berubah sejak snapshot ({reason}); ambil snapshot DOM ulang, tidak ada teks yang dikirim"
            ));
        }
        let guard = Self::identity_guard_js(&expected);
        let focused = self.client.evaluate(&format!(
            r#"(() => {{ const el = document.querySelector('[data-semar-index="{index}"]'); if (!el) return false; {guard} el.scrollIntoView({{block:'center'}}); el.focus(); return document.activeElement === el; }})()"#
        ))?;
        if focused.as_bool() != Some(true) {
            self.stale_rejected += 1;
            return Err(format!(
                "indeks DOM [{index}] sudah tidak ada, berubah, atau tidak bisa difokus; ambil snapshot DOM ulang, tidak ada teks yang dikirim"
            ));
        }
        self.client.call(
            "Input.insertText",
            Value::obj(vec![("text", Value::Str(text.to_string()))]),
        )?;
        if submit {
            for kind in ["keyDown", "keyUp"] {
                self.client.call(
                    "Input.dispatchKeyEvent",
                    Value::obj(vec![
                        ("type", Value::Str(kind.into())),
                        ("key", Value::Str("Enter".into())),
                        ("code", Value::Str("Enter".into())),
                        ("windowsVirtualKeyCode", Value::Num(13.0)),
                    ]),
                )?;
            }
        }
        self.actions_executed += 1;
        Ok(format!(
            "ketik {} karakter ke [{index}]{}",
            text.chars().count(),
            if submit { " + Enter" } else { "" }
        ))
    }

    /// Baca teks halaman terlihat (terpotong batas) untuk
    /// verifikasi hasil tugas tanpa screenshot.
    pub fn page_text(&mut self, max_chars: usize) -> Result<String, String> {
        let value = self.client.evaluate(&format!(
            "(document.body ? document.body.innerText : '').slice(0, {})",
            max_chars.max(1)
        ))?;
        Ok(value.as_str().unwrap_or("").to_string())
    }

    /// Judul + URL saat ini sebagai bukti navigasi.
    pub fn location(&mut self) -> Result<String, String> {
        let value = self
            .client
            .evaluate("JSON.stringify({url: location.href, title: document.title})")?;
        Ok(match value {
            Value::Str(s) => s,
            other => other.to_string_compact(),
        })
    }
}

// ----------------------------------------------------------------
// Ukur token: DOM terindeks vs jalur visual screenshot
// ----------------------------------------------------------------

/// Estimasi token teks kasar yang sama untuk kedua jalur:
/// ±4 karakter per token (aturan ibu jari tokeniser umum).
/// Yang dibandingkan adalah orde besaran, bukan token persis
/// satu model.
pub fn estimate_tokens(text: &str) -> usize {
    text.chars().count().div_ceil(4)
}

/// Laporan token satu tugas browser: teks DOM terindeks yang
/// dikirim ke model vs screenshot PNG base64 yang harus
/// dikirim jalur visual untuk halaman yang sama.
#[derive(Debug, Clone, PartialEq)]
pub struct TokenReport {
    pub dom_chars: usize,
    pub dom_tokens: usize,
    pub screenshot_bytes: usize,
    pub visual_tokens: usize,
    /// Persen penghematan token DOM terhadap visual
    /// (negatif bila DOM justru lebih boros).
    pub saving_percent: f64,
}

pub fn token_report(dom_text: &str, screenshot_png_bytes: usize) -> TokenReport {
    let dom_tokens = estimate_tokens(dom_text);
    // Screenshot masuk konteks sebagai base64: 4 karakter per
    // 3 byte, lalu ±4 karakter per token.
    let visual_chars = screenshot_png_bytes.div_ceil(3) * 4;
    let visual_tokens = visual_chars.div_ceil(4);
    let saving_percent = if visual_tokens == 0 {
        0.0
    } else {
        (1.0 - dom_tokens as f64 / visual_tokens as f64) * 100.0
    };
    TokenReport {
        dom_chars: dom_text.chars().count(),
        dom_tokens,
        screenshot_bytes: screenshot_png_bytes,
        visual_tokens,
        saving_percent,
    }
}

// ----------------------------------------------------------------
// Auto-attach: temukan tab aktif Chrome lewat /json/list
// ----------------------------------------------------------------

/// Port debug CDP baku Chrome (`--remote-debugging-port=9222`).
pub const CDP_DEBUG_PORT: u16 = 9222;
/// Batas badan `/json/list`. Daftar target nyata hanya
/// beberapa KiB; 1 MiB sudah sangat longgar.
pub const MAX_TARGET_LIST_BYTES: usize = 1_048_576;
/// Deadline TOTAL ambil daftar target (sambung + kirim +
/// baca). Auto-attach harus cepat gagal jujur, bukan
/// menggantung perintah pengguna.
pub const TARGET_LIST_TIMEOUT: Duration = Duration::from_secs(3);

/// Satu target tab dari `/json/list` yang sudah lolos
/// validasi URL WebSocket loopback persis.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CdpTarget {
    pub id: String,
    pub title: String,
    pub url: String,
    pub ws_url: String,
}

/// Validasi URL WebSocket tab persis bentuk Chrome lokal:
/// `ws://127.0.0.1:9222/devtools/page/<id>`. Host lain
/// (termasuk `localhost`/`::1` yang sah untuk sambung manual),
/// port lain, skema `wss`, userinfo, dan path lain ditolak:
/// daftar target datang dari jaringan lokal dan tidak boleh
/// mengarahkan SEMAR ke endpoint mana pun selain tab Chrome
/// di port debug baku.
pub fn validate_debug_ws_url(url: &str) -> Result<(), String> {
    let (host, port, path) = parse_ws_url(url)?;
    if host != "127.0.0.1" || port != CDP_DEBUG_PORT {
        return Err(format!(
            "CDP: webSocketDebuggerUrl '{url}' bukan loopback persis \
             ws://127.0.0.1:{CDP_DEBUG_PORT}/...; ditolak"
        ));
    }
    let id = path.strip_prefix("/devtools/page/").ok_or_else(|| {
        format!("CDP: webSocketDebuggerUrl '{url}' bukan path /devtools/page/<id>; ditolak")
    })?;
    if id.is_empty()
        || !id
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || b == b'-' || b == b'_')
    {
        return Err(format!(
            "CDP: id target pada webSocketDebuggerUrl '{url}' tidak valid; ditolak"
        ));
    }
    Ok(())
}

/// Apakah host URL menunjuk loopback (127.0.0.0/8, `::1`,
/// `localhost`/`*.localhost`, alamat tak tentu 0.0.0.0/`::`).
/// Nama yang hanya mirip (`127.0.0.1.evil.example`,
/// `localhost.evil.example`) bukan loopback.
fn url_host_loopback(url: &str) -> bool {
    let lower = url.to_ascii_lowercase();
    let Some((_, rest)) = lower.split_once("://") else {
        return false;
    };
    let authority = rest.split(['/', '?', '#']).next().unwrap_or(rest);
    // Kredensial userinfo bukan host: host sesudah '@' terakhir.
    let host_port = authority.rsplit('@').next().unwrap_or(authority);
    let host = if let Some(after_bracket) = host_port.strip_prefix('[') {
        match after_bracket.split_once(']') {
            Some((host, _)) => host,
            None => return false,
        }
    } else {
        host_port
            .rsplit_once(':')
            .filter(|(_, port)| !port.is_empty() && port.bytes().all(|b| b.is_ascii_digit()))
            .map_or(host_port, |(host, _)| host)
    };
    let host = host.strip_suffix('.').unwrap_or(host);
    if host == "localhost" || host.ends_with(".localhost") {
        return true;
    }
    if let Ok(ip) = host.parse::<std::net::Ipv4Addr>() {
        return ip.is_loopback() || ip.is_unspecified();
    }
    if let Ok(ip) = host.parse::<std::net::Ipv6Addr>() {
        return ip.is_loopback() || ip.is_unspecified();
    }
    false
}

/// Port eksplisit pada URL, bila ada dan sah.
fn url_port(url: &str) -> Option<u16> {
    let (_, rest) = url.split_once("://")?;
    let authority = rest.split(['/', '?', '#']).next().unwrap_or(rest);
    let host_port = authority.rsplit('@').next().unwrap_or(authority);
    let port = if let Some(after_bracket) = host_port.strip_prefix('[') {
        after_bracket.split_once(']')?.1.strip_prefix(':')?
    } else {
        host_port.rsplit_once(':')?.1
    };
    port.parse().ok()
}

/// Tab HUD SEMAR sendiri: halaman loopback pada port HUD yang
/// sedang hidup, atau berjudul HUD ("SEMAR", "SEMAR \u{25cf}
/// Mendengar", "SEMAR \u{25a0} Berhenti"). Tab ini tidak pernah
/// dipilih untuk dikendalikan; tab loopback lain (dev lokal)
/// hanya diturunkan peringkatnya, bukan dikecualikan.
fn tab_hud_semar(url: &str, title: &str) -> bool {
    if !url_host_loopback(url) {
        return false;
    }
    if url_port(url).is_some_and(crate::otak::port_hud_hidup) {
        return true;
    }
    let judul = title.trim().to_ascii_lowercase();
    judul == "semar" || judul.starts_with("semar \u{25cf}") || judul.starts_with("semar \u{25a0}")
}

/// Peringkat tab untuk dipilih (kecil = didahulukan):
/// 0 halaman web/file biasa dan tab baru aktif
/// (`chrome://newtab`, `about:blank`) — urutan `/json/list`
/// dipertahankan di dalam peringkat sama, jadi tab aktif
/// (pertama) tidak kalah dari tab latar biasa; 1 skema lain;
/// 2 devtools/kosong; 3 terendah: loopback (termasuk HUD
/// SEMAR bila lolos saringan judul) dan `chrome-extension://`.
/// Peringkat terendah tetap dipilih bila hanya itu yang ada.
fn tab_rank(url: &str) -> u8 {
    let lower = url.to_ascii_lowercase();
    if lower.starts_with("chrome-extension://") || url_host_loopback(&lower) {
        3
    } else if lower.starts_with("http://")
        || lower.starts_with("https://")
        || lower.starts_with("file://")
        || lower == "about:blank"
        || lower.starts_with("chrome://newtab")
    {
        0
    } else if lower.is_empty() || lower.starts_with("devtools://") {
        2
    } else {
        1
    }
}

/// Parse murni badan `/json/list`: kembalikan semua target
/// `type=page` yang `webSocketDebuggerUrl`-nya lolos
/// [`validate_debug_ws_url`], terurut peringkat tab (stabil:
/// urutan daftar dipertahankan di dalam peringkat sama, jadi
/// tab pertama/aktif menang atas tab latar berperingkat sama).
/// Target bukan page dilewati; tab HUD SEMAR sendiri tidak
/// pernah ikut; page dengan URL WebSocket tidak sah dilewati
/// juga, tetapi bila tidak ada satu pun yang lolos, galatnya
/// menyebut alasannya dengan jujur.
pub fn parse_target_list(body: &str) -> Result<Vec<CdpTarget>, String> {
    if body.len() > MAX_TARGET_LIST_BYTES {
        return Err("CDP: daftar target /json/list melewati batas ukuran".into());
    }
    let value = json::parse(body)?;
    let items = match &value {
        Value::Arr(items) => items,
        _ => return Err("CDP: /json/list bukan array JSON".into()),
    };
    if items.is_empty() {
        return Err(
            "CDP: daftar target /json/list kosong; tidak ada tab Chrome yang bisa disambung".into(),
        );
    }
    let mut pages = 0usize;
    let mut rejected: Option<String> = None;
    let mut targets: Vec<CdpTarget> = Vec::new();
    for item in items {
        if item.get("type").and_then(Value::as_str) != Some("page") {
            continue;
        }
        pages += 1;
        let ws_url = match item.get("webSocketDebuggerUrl").and_then(Value::as_str) {
            Some(u) => u.to_string(),
            None => {
                rejected.get_or_insert_with(|| {
                    "CDP: target page tanpa webSocketDebuggerUrl".to_string()
                });
                continue;
            }
        };
        if let Err(e) = validate_debug_ws_url(&ws_url) {
            rejected.get_or_insert(e);
            continue;
        }
        let title = item
            .get("title")
            .and_then(Value::as_str)
            .unwrap_or("")
            .to_string();
        let url = item
            .get("url")
            .and_then(Value::as_str)
            .unwrap_or("")
            .to_string();
        if tab_hud_semar(&url, &title) {
            // HUD SEMAR sendiri tidak pernah jadi tab kendali,
            // bahkan bila ia satu-satunya tab: galat jujur di
            // bawah menyebut alasannya.
            rejected.get_or_insert_with(|| {
                "CDP: satu-satunya tab yang terbaca adalah HUD SEMAR sendiri; \
                 tab itu tidak dikendalikan, buka tab lain dulu"
                    .to_string()
            });
            continue;
        }
        targets.push(CdpTarget {
            id: item
                .get("id")
                .and_then(Value::as_str)
                .unwrap_or("")
                .to_string(),
            title,
            url,
            ws_url,
        });
    }
    if targets.is_empty() {
        if pages == 0 {
            return Err(
                "CDP: /json/list tidak memuat target type=page; tidak ada tab yang bisa disambung"
                    .into(),
            );
        }
        return Err(rejected.unwrap_or_else(|| {
            "CDP: tidak ada target page dengan webSocketDebuggerUrl yang sah".into()
        }));
    }
    targets.sort_by_key(|t| tab_rank(&t.url));
    Ok(targets)
}

/// Pilih URL WebSocket tab aktif dari badan `/json/list`:
/// tab pertama/aktif berperingkat terbaik, bukan HUD SEMAR,
/// loopback, atau ekstensi bila ada tab biasa.
pub fn choose_active_tab_ws_url(body: &str) -> Result<String, String> {
    Ok(parse_target_list(body)?.remove(0).ws_url)
}

/// Bongkar satu balasan HTTP `/json/list` (murni, untuk tes):
/// status wajib 200, `Content-Length` dihormati dan dibatasi,
/// `Transfer-Encoding: chunked` dibongkar dengan batas sama.
pub fn parse_target_list_http_response(bytes: &[u8]) -> Result<String, String> {
    let (head_end, sep_len) = match bytes.windows(4).position(|w| w == b"\r\n\r\n") {
        Some(i) => (i, 4),
        None => match bytes.windows(2).position(|w| w == b"\n\n") {
            Some(i) => (i, 2),
            None => return Err("CDP: balasan /json/list belum lengkap (kepala HTTP absen)".into()),
        },
    };
    let head = std::str::from_utf8(&bytes[..head_end])
        .map_err(|_| "CDP: kepala balasan /json/list bukan UTF-8".to_string())?;
    let mut lines = head.lines();
    let status = lines.next().unwrap_or("");
    if !status.starts_with("HTTP/1.1 200") && !status.starts_with("HTTP/1.0 200") {
        return Err(format!("CDP: /json/list ditolak server: {status}"));
    }
    let mut content_length: Option<usize> = None;
    let mut chunked = false;
    for line in lines {
        if let Some((name, value)) = line.split_once(':') {
            match name.trim().to_ascii_lowercase().as_str() {
                "content-length" => {
                    content_length =
                        Some(value.trim().parse().map_err(|_| {
                            "CDP: Content-Length /json/list tidak valid".to_string()
                        })?);
                }
                "transfer-encoding" => {
                    chunked = value
                        .split(',')
                        .any(|t| t.trim().eq_ignore_ascii_case("chunked"));
                }
                _ => {}
            }
        }
    }
    let body = &bytes[head_end + sep_len..];
    let body: Vec<u8> = if chunked {
        dechunk(body)?
    } else if let Some(len) = content_length {
        if len > MAX_TARGET_LIST_BYTES {
            return Err("CDP: daftar target /json/list melewati batas ukuran".into());
        }
        if body.len() < len {
            return Err("CDP: badan /json/list terpotong sebelum Content-Length".into());
        }
        body[..len].to_vec()
    } else {
        if body.len() > MAX_TARGET_LIST_BYTES {
            return Err("CDP: daftar target /json/list melewati batas ukuran".into());
        }
        body.to_vec()
    };
    String::from_utf8(body).map_err(|_| "CDP: badan /json/list bukan UTF-8".to_string())
}

fn dechunk(bytes: &[u8]) -> Result<Vec<u8>, String> {
    let mut out: Vec<u8> = Vec::new();
    let mut pos = 0usize;
    loop {
        let line_end = bytes[pos..]
            .windows(2)
            .position(|w| w == b"\r\n")
            .map(|i| pos + i)
            .ok_or("CDP: chunk /json/list terpotong")?;
        let size_text = std::str::from_utf8(&bytes[pos..line_end])
            .map_err(|_| "CDP: ukuran chunk /json/list bukan ASCII".to_string())?;
        let size = usize::from_str_radix(size_text.split(';').next().unwrap_or("").trim(), 16)
            .map_err(|_| "CDP: ukuran chunk /json/list tidak valid".to_string())?;
        pos = line_end + 2;
        if size == 0 {
            return Ok(out);
        }
        if out.len() + size > MAX_TARGET_LIST_BYTES {
            return Err("CDP: daftar target /json/list melewati batas ukuran".into());
        }
        if pos + size + 2 > bytes.len() || &bytes[pos + size..pos + size + 2] != b"\r\n" {
            return Err("CDP: chunk /json/list terpotong".into());
        }
        out.extend_from_slice(&bytes[pos..pos + size]);
        pos += size + 2;
    }
}

/// Badan balasan sudah utuh menurut kepala HTTP-nya sendiri
/// (Content-Length terpenuhi atau chunk penutup tiba).
fn http_response_complete(bytes: &[u8]) -> bool {
    let Some(head_end) = bytes.windows(4).position(|w| w == b"\r\n\r\n") else {
        return false;
    };
    let Ok(head) = std::str::from_utf8(&bytes[..head_end]) else {
        return false;
    };
    let body_len = bytes.len() - (head_end + 4);
    for line in head.lines().skip(1) {
        if let Some((name, value)) = line.split_once(':') {
            match name.trim().to_ascii_lowercase().as_str() {
                "content-length" => {
                    if let Ok(len) = value.trim().parse::<usize>() {
                        return body_len >= len;
                    }
                }
                "transfer-encoding"
                    if value
                        .split(',')
                        .any(|t| t.trim().eq_ignore_ascii_case("chunked")) =>
                {
                    return dechunk(&bytes[head_end + 4..]).is_ok();
                }
                _ => {}
            }
        }
    }
    false
}

/// Ambil badan `/json/list` dari Chrome lokal lewat HTTP
/// manual di atas `TcpStream` ke alamat IP literal
/// `127.0.0.1:9222` — tanpa DNS sama sekali, dengan deadline
/// total [`TARGET_LIST_TIMEOUT`] dan batas ukuran
/// [`MAX_TARGET_LIST_BYTES`] (+ ruang kepala HTTP).
pub fn fetch_target_list_body() -> Result<String, String> {
    let addr: std::net::SocketAddr = (std::net::Ipv4Addr::LOCALHOST, CDP_DEBUG_PORT).into();
    let deadline = Instant::now() + TARGET_LIST_TIMEOUT;
    let remaining = |deadline: Instant| {
        deadline
            .checked_duration_since(Instant::now())
            .filter(|d| !d.is_zero())
            .ok_or_else(|| "CDP: deadline total /json/list terlampaui".to_string())
    };
    let mut stream = TcpStream::connect_timeout(&addr, remaining(deadline)?).map_err(|e| {
        format!("CDP: gagal sambung 127.0.0.1:{CDP_DEBUG_PORT} (Chrome debug belum jalan?): {e}")
    })?;
    let _ = stream.set_write_timeout(Some(remaining(deadline)?));
    let request = format!(
        "GET /json/list HTTP/1.1\r\nHost: 127.0.0.1:{CDP_DEBUG_PORT}\r\n\
         Accept: application/json\r\nConnection: close\r\n\r\n"
    );
    stream
        .write_all(request.as_bytes())
        .map_err(|e| format!("CDP: gagal kirim permintaan /json/list: {e}"))?;
    // Kepala HTTP diberi ruang 16 KiB di atas batas badan;
    // tetes byte lambat tidak menggeser deadline total.
    let cap = MAX_TARGET_LIST_BYTES + 16_384;
    let mut buf: Vec<u8> = Vec::new();
    let mut chunk = [0u8; 16_384];
    loop {
        let _ = stream.set_read_timeout(Some(remaining(deadline)?));
        let n = stream.read(&mut chunk).map_err(|e| {
            if Instant::now() >= deadline
                || matches!(
                    e.kind(),
                    std::io::ErrorKind::WouldBlock | std::io::ErrorKind::TimedOut
                )
            {
                "CDP: deadline total /json/list terlampaui".to_string()
            } else {
                format!("CDP: gagal baca /json/list: {e}")
            }
        })?;
        if n == 0 {
            break;
        }
        if buf.len() + n > cap {
            return Err("CDP: balasan /json/list melewati batas ukuran".into());
        }
        buf.extend_from_slice(&chunk[..n]);
        // Badan utuh menurut Content-Length/chunk akhir:
        // berhenti tanpa menunggu server menutup koneksi.
        // Tanpa keduanya, hanya tutup koneksi yang menandai
        // akhir — badan parsial tidak pernah dianggap utuh.
        if http_response_complete(&buf) {
            break;
        }
    }
    if buf.is_empty() {
        return Err("CDP: /json/list membalas kosong".into());
    }
    parse_target_list_http_response(&buf)
}

/// Auto-attach satu panggilan untuk wiring engine: ambil
/// `/json/list` dari `127.0.0.1:9222`, pilih tab aktif, dan
/// kembalikan URL WebSocket-nya yang sudah tervalidasi
/// loopback persis. Galat jujur bila Chrome debug tidak
/// jalan, daftar kosong, atau tidak ada tab yang sah.
pub fn fetch_active_tab_ws_url() -> Result<String, String> {
    choose_active_tab_ws_url(&fetch_target_list_body()?)
}

/// Seperti [`fetch_active_tab_ws_url`], langsung tersambung:
/// klien CDP siap pakai ke tab aktif Chrome lokal.
pub fn connect_active_tab() -> Result<CdpClient<TcpWsTransport>, String> {
    let ws_url = fetch_active_tab_ws_url()?;
    Ok(CdpClient::new(TcpWsTransport::connect(&ws_url)?))
}

/// Auto-attach untuk wiring engine (`sambung browser
/// otomatis`): ambil `/json/list`, pilih tab aktif, sambung
/// WebSocket-nya, kembalikan transport siap
/// `BrowserSession::new` beserta judul tab (URL bila judul
/// kosong) untuk dilaporkan ke pengguna.
pub fn sambung_browser_otomatis() -> Result<(TcpWsTransport, String), String> {
    let target = parse_target_list(&fetch_target_list_body()?)?.remove(0);
    let judul = if target.title.trim().is_empty() {
        target.url.clone()
    } else {
        target.title.clone()
    };
    let transport = TcpWsTransport::connect(&target.ws_url)?;
    Ok((transport, judul))
}

// ----------------------------------------------------------------
// Konteks terisolasi latar (pilar fokus-bebas v0.9.4)
// ----------------------------------------------------------------

/// Apakah URL boleh dibuka di konteks latar terisolasi.
/// Aturan yang sama dengan shadow workspace: hanya
/// http/https publik atau `about:blank`; loopback, privat,
/// link-local, metadata (literal maupun nama), bentuk IP
/// lama/samar, kredensial di URL, port debug Chrome 9222,
/// dan port HUD yang sedang hidup ditolak, supaya kerja
/// latar tidak berubah jadi pembaca layanan lokal pemilik
/// (SSRF lewat tab latar). Nama DNS biasa boleh; resolusi
/// DNS nama itu di luar kendali modul ini (residu yang sama
/// dengan shadow workspace, dinyatakan apa adanya).
pub fn url_latar_boleh(url: &str) -> bool {
    let url = url.trim();
    if url.eq_ignore_ascii_case("about:blank") {
        return true;
    }
    if url.len() > 2048 || url.chars().any(|c| c.is_control() || c == ' ' || c == '\\') {
        return false;
    }
    let Some((_, host, port)) = crate::otak::urai_url(url) else {
        return false;
    };
    let rendah = host.trim().trim_end_matches('.').to_ascii_lowercase();
    if matches!(
        rendah.as_str(),
        "metadata.google.internal" | "metadata" | "instance-data" | "instance-data-compute"
    ) {
        return false;
    }
    if port == crate::otak::PORT_DEBUG_CHROME || crate::otak::port_hud_hidup(port) {
        return false;
    }
    matches!(
        crate::otak::kelas_host(&host),
        crate::otak::KelasHost::Publik | crate::otak::KelasHost::NamaHost
    )
}

fn id_cdp_sah(id: &str) -> bool {
    !id.is_empty() && id.len() <= 256 && !id.chars().any(|c| c.is_control() || c == ' ')
}

/// Konteks browser terisolasi di latar: browser context
/// CDP tersendiri (`Target.createBrowserContext` dengan
/// `disposeOnDetach`) + target latar di dalamnya
/// (`background:true`) + sesi flatten tersendiri. Cookie,
/// storage, dan cache konteks ini terpisah dari profil/tab
/// pemilik, targetnya tidak pernah diaktifkan
/// (`Target.activateTarget`/`Page.bringToFront` tidak
/// pernah dikirim), dan navigasinya dipagar
/// `url_latar_boleh` di setiap perpindahan, bukan hanya
/// saat dibuka. Kegagalan di tengah pembukaan membersihkan
/// konteks/target yang sudah terlanjur dibuat supaya tidak
/// ada konteks yatim yang tertinggal di Chrome pemilik.
pub struct KonteksTerisolasi<T: WsTransport> {
    client: CdpClient<T>,
    pub browser_context_id: String,
    pub target_id: String,
    pub session_id: String,
    pub navigasi_dilakukan: u64,
    pub navigasi_ditolak: u64,
}

impl<T: WsTransport> KonteksTerisolasi<T> {
    pub fn buka(mut client: CdpClient<T>, url: &str) -> Result<Self, String> {
        if !url_latar_boleh(url) {
            return Err(format!(
                "konteks terisolasi hanya membuka http/https publik atau about:blank (loopback/privat/metadata/HUD/CDP ditolak), bukan {url:?}"
            ));
        }
        let hasil = client.call(
            "Target.createBrowserContext",
            Value::obj(vec![("disposeOnDetach", Value::Bool(true))]),
        )?;
        let browser_context_id = hasil
            .get("browserContextId")
            .and_then(Value::as_str)
            .filter(|id| id_cdp_sah(id))
            .ok_or_else(|| "Target.createBrowserContext tanpa browserContextId sah".to_string())?
            .to_string();
        // Dari sini konteks sudah hidup di Chrome: setiap
        // kegagalan wajib membuangnya sebelum kembali.
        let target_id = match client.call(
            "Target.createTarget",
            Value::obj(vec![
                ("url", Value::Str(url.to_string())),
                ("background", Value::Bool(true)),
                ("browserContextId", Value::Str(browser_context_id.clone())),
            ]),
        ) {
            Ok(hasil) => match hasil
                .get("targetId")
                .and_then(Value::as_str)
                .filter(|id| id_cdp_sah(id))
            {
                Some(id) => id.to_string(),
                None => {
                    let _ = buang_konteks(&mut client, &browser_context_id);
                    return Err("Target.createTarget tanpa targetId sah".to_string());
                }
            },
            Err(alasan) => {
                let _ = buang_konteks(&mut client, &browser_context_id);
                return Err(alasan);
            }
        };
        let session_id = match client.call(
            "Target.attachToTarget",
            Value::obj(vec![
                ("targetId", Value::Str(target_id.clone())),
                ("flatten", Value::Bool(true)),
            ]),
        ) {
            Ok(hasil) => match hasil
                .get("sessionId")
                .and_then(Value::as_str)
                .filter(|id| id_cdp_sah(id))
            {
                Some(id) => id.to_string(),
                None => {
                    let _ = tutup_target(&mut client, &target_id);
                    let _ = buang_konteks(&mut client, &browser_context_id);
                    return Err("Target.attachToTarget tanpa sessionId sah".to_string());
                }
            },
            Err(alasan) => {
                let _ = tutup_target(&mut client, &target_id);
                let _ = buang_konteks(&mut client, &browser_context_id);
                return Err(alasan);
            }
        };
        client.session_id = Some(session_id.clone());
        Ok(Self {
            client,
            browser_context_id,
            target_id,
            session_id,
            navigasi_dilakukan: 0,
            navigasi_ditolak: 0,
        })
    }

    /// Navigasi target latar; URL diperiksa ulang setiap
    /// kali, penolakan dihitung dan tidak mengirim apa pun.
    pub fn navigasi(&mut self, url: &str) -> Result<String, String> {
        if !url_latar_boleh(url) {
            self.navigasi_ditolak += 1;
            return Err(format!(
                "konteks terisolasi hanya menavigasi http/https publik atau about:blank (loopback/privat/metadata/HUD/CDP ditolak), bukan {url:?}"
            ));
        }
        let hasil = self.client.navigate(url)?;
        self.navigasi_dilakukan += 1;
        Ok(hasil)
    }

    pub fn evaluate(&mut self, ekspresi: &str) -> Result<Value, String> {
        self.client.evaluate(ekspresi)
    }

    /// Teks halaman target latar, terpotong batas pemanggil.
    pub fn teks_halaman(&mut self, maks_karakter: usize) -> Result<String, String> {
        let nilai = self.client.evaluate(&format!(
            "(document.body ? document.body.innerText : '').slice(0, {})",
            maks_karakter.max(1)
        ))?;
        Ok(nilai.as_str().unwrap_or("").to_string())
    }

    /// Snapshot DOM terindeks target latar (indeks yang sama
    /// dengan jalur tab aktif, tanpa menyentuh tab pemilik).
    pub fn snapshot_dom(&mut self) -> Result<DomSnapshot, String> {
        let value = self.client.evaluate(DOM_INDEX_JS)?;
        parse_dom_snapshot(&value)
    }

    /// Tutup target lalu buang konteksnya. Keduanya dicoba
    /// walau yang pertama gagal; galat digabung apa adanya.
    pub fn tutup(mut self) -> Result<(), String> {
        self.client.session_id = None;
        let tutup = tutup_target(&mut self.client, &self.target_id);
        let buang = buang_konteks(&mut self.client, &self.browser_context_id);
        match (tutup, buang) {
            (Ok(()), Ok(())) => Ok(()),
            (Err(a), Ok(())) => Err(a),
            (Ok(()), Err(b)) => Err(b),
            (Err(a), Err(b)) => Err(format!("{a}; {b}")),
        }
    }

    pub fn transport(&self) -> &T {
        &self.client.transport
    }
}

fn tutup_target<T: WsTransport>(client: &mut CdpClient<T>, target_id: &str) -> Result<(), String> {
    client.call(
        "Target.closeTarget",
        Value::obj(vec![("targetId", Value::Str(target_id.to_string()))]),
    )?;
    Ok(())
}

fn buang_konteks<T: WsTransport>(
    client: &mut CdpClient<T>,
    browser_context_id: &str,
) -> Result<(), String> {
    client.call(
        "Target.disposeBrowserContext",
        Value::obj(vec![(
            "browserContextId",
            Value::Str(browser_context_id.to_string()),
        )]),
    )?;
    Ok(())
}

// ----------------------------------------------------------------
// Jembatan Chrome penuh: tab, tunggu muat, YouTube, Gmail.
// Semua HTTP hanya ke 127.0.0.1:9222 (IP literal, tanpa DNS).
// ----------------------------------------------------------------

fn http_debug(method: &str, path: &str) -> Result<String, String> {
    if !path.starts_with("/json/") || path.chars().any(|c| c.is_control() || c == ' ') {
        return Err("CDP: path debug tidak sah".into());
    }
    let addr: std::net::SocketAddr = (std::net::Ipv4Addr::LOCALHOST, CDP_DEBUG_PORT).into();
    let mut stream = TcpStream::connect_timeout(&addr, TARGET_LIST_TIMEOUT)
        .map_err(|e| format!("CDP: gagal sambung 127.0.0.1:{CDP_DEBUG_PORT}: {e}"))?;
    let _ = stream.set_read_timeout(Some(TARGET_LIST_TIMEOUT));
    let _ = stream.set_write_timeout(Some(TARGET_LIST_TIMEOUT));
    let req = format!(
        "{method} {path} HTTP/1.1\r\nHost: 127.0.0.1:{CDP_DEBUG_PORT}\r\nAccept: application/json\r\nConnection: close\r\nContent-Length: 0\r\n\r\n"
    );
    stream
        .write_all(req.as_bytes())
        .map_err(|e| format!("CDP: kirim {path} gagal: {e}"))?;
    let mut buf = Vec::new();
    let mut chunk = [0u8; 16384];
    loop {
        let n = stream
            .read(&mut chunk)
            .map_err(|e| format!("CDP: baca {path} gagal: {e}"))?;
        if n == 0 {
            break;
        }
        if buf.len() + n > MAX_TARGET_LIST_BYTES + 16384 {
            return Err("CDP: balasan debug melewati batas ukuran".into());
        }
        buf.extend_from_slice(&chunk[..n]);
        if http_response_complete(&buf) {
            break;
        }
    }
    parse_target_list_http_response(&buf)
}

fn persen_encode(s: &str) -> String {
    let mut out = String::new();
    for b in s.bytes() {
        if b.is_ascii_alphanumeric() || matches!(b, b'-' | b'_' | b'.' | b'~') {
            out.push(b as char);
        } else {
            out.push_str(&format!("%{b:02X}"));
        }
    }
    out
}

/// Daftar tab Chrome nyata dari /json/list (judul+URL bukti).
pub fn daftar_tab_chrome() -> Result<Vec<CdpTarget>, String> {
    parse_target_list(&fetch_target_list_body()?)
}

/// Host metadata/link-local yang SELALU ditolak untuk tab
/// baru, siapa pun yang meminta (Bos langsung maupun
/// langkah model): alamat metadata cloud dan link-local
/// bukan tujuan browsing yang sah.
fn host_metadata_atau_link_local(host: &str) -> bool {
    let rendah = host.trim().trim_end_matches('.').to_ascii_lowercase();
    if matches!(
        rendah.as_str(),
        "metadata.google.internal" | "metadata" | "instance-data" | "instance-data-compute"
    ) {
        return true;
    }
    match rendah.parse::<std::net::IpAddr>() {
        Ok(std::net::IpAddr::V4(v4)) => v4.is_link_local() || v4.octets() == [169, 254, 169, 254],
        Ok(std::net::IpAddr::V6(v6)) => {
            (v6.segments()[0] & 0xffc0) == 0xfe80
                || v6.to_ipv4_mapped().is_some_and(|v4| v4.is_link_local())
        }
        Err(_) => false,
    }
}

/// Validasi URL tab baru Chrome. Aturan sama semua jalur:
/// - `chrome://` hanya `chrome://extensions` persis;
/// - metadata/link-local selalu ditolak;
/// - URL berkredensial ditolak;
/// - privat/loopback/CGNAT/ULA hanya bila Bos menyebut
///   alamat persis di perintah langsung (`dari_model`
///   false); langkah rencana model tidak pernah membuka
///   alamat lokal/privat;
/// - selain itu http/https publik dan `about:blank`.
pub fn validasi_url_tab_baru(url: &str, dari_model: bool) -> Result<(), String> {
    let url = url.trim();
    if url.is_empty() || url.len() > 4096 || url.chars().any(|c| c.is_control() || c == ' ') {
        return Err("URL tab kosong/terlalu panjang/berkarakter kontrol".into());
    }
    if url == "about:blank" || matches!(url, "chrome://extensions" | "chrome://extensions/") {
        return Ok(());
    }
    let lower = url.to_ascii_lowercase();
    if lower.starts_with("chrome://") || lower.starts_with("chrome-extension://") {
        return Err(format!(
            "URL internal Chrome selain chrome://extensions persis tidak dibuka: {url}"
        ));
    }
    if !(lower.starts_with("https://") || lower.starts_with("http://")) {
        return Err(format!("URL tab harus http/https eksplisit: {url}"));
    }
    let otoritas = url
        .split_once("://")
        .map(|(_, sisa)| sisa.split(['/', '?', '#']).next().unwrap_or(""))
        .unwrap_or("");
    if otoritas.contains('@') {
        return Err("URL tab berkredensial (userinfo) tidak dibuka".into());
    }
    let Some((_, host, _port)) = crate::otak::urai_url(url) else {
        return Err(format!("URL tab tidak terbaca host-nya: {url}"));
    };
    if host_metadata_atau_link_local(&host) {
        return Err(format!(
            "URL metadata/link-local tidak dibuka di tab Chrome: {host}"
        ));
    }
    if dari_model
        && !matches!(
            crate::otak::kelas_host(&host),
            crate::otak::KelasHost::Publik | crate::otak::KelasHost::NamaHost
        )
    {
        return Err(format!(
            "langkah model tidak membuka URL privat/loopback ({host}); alamat lokal hanya dari perintah Bos langsung yang menyebutnya persis"
        ));
    }
    Ok(())
}

/// Buka tab baru ke URL atas perintah Bos langsung.
pub fn buka_tab_chrome(url: &str) -> Result<CdpTarget, String> {
    buka_tab_chrome_dari(url, false)
}

/// Buka tab baru; `dari_model` true untuk langkah rencana
/// Otak AI (privat/loopback ditolak, lihat validasi).
pub fn buka_tab_chrome_dari(url: &str, dari_model: bool) -> Result<CdpTarget, String> {
    let url = url.trim();
    validasi_url_tab_baru(url, dari_model)?;
    let body = http_debug("PUT", &format!("/json/new?{}", persen_encode(url)))?;
    let v = json::parse(&body)?;
    let id = v
        .get("id")
        .and_then(json::Value::as_str)
        .unwrap_or("")
        .to_string();
    let ws = v
        .get("webSocketDebuggerUrl")
        .and_then(json::Value::as_str)
        .unwrap_or("")
        .to_string();
    if !ws.is_empty() {
        validate_debug_ws_url(&ws)?;
    }
    Ok(CdpTarget {
        id,
        title: v
            .get("title")
            .and_then(json::Value::as_str)
            .unwrap_or("")
            .to_string(),
        url: v
            .get("url")
            .and_then(json::Value::as_str)
            .unwrap_or(url)
            .to_string(),
        ws_url: ws,
    })
}

fn id_tab_sah(id: &str) -> bool {
    !id.is_empty()
        && id
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || b == b'-' || b == b'_')
}

/// Pindah ke tab (activate) lalu kembalikan bukti judul+URL.
pub fn pindah_tab_chrome(id: &str) -> Result<String, String> {
    if !id_tab_sah(id) {
        return Err("id tab tidak sah".into());
    }
    http_debug("GET", &format!("/json/activate/{id}"))?;
    let tabs = daftar_tab_chrome()?;
    let t = tabs
        .iter()
        .find(|t| t.id == id)
        .ok_or("tab tidak ditemukan sesudah activate")?;
    Ok(format!("Tab aktif: {} — {}", t.title, t.url))
}

pub fn tutup_tab_chrome(id: &str) -> Result<String, String> {
    if !id_tab_sah(id) {
        return Err("id tab tidak sah".into());
    }
    let sebelum = daftar_tab_chrome()?;
    let t = sebelum
        .iter()
        .find(|t| t.id == id)
        .cloned()
        .ok_or("tab tidak ditemukan")?;
    http_debug("GET", &format!("/json/close/{id}"))?;
    Ok(format!("Tab ditutup: {} — {}", t.title, t.url))
}

/// Origin YouTube persis yang boleh dikendalikan.
pub fn origin_youtube_sah(origin: &str) -> bool {
    matches!(
        origin,
        "https://www.youtube.com"
            | "https://youtube.com"
            | "https://m.youtube.com"
            | "https://music.youtube.com"
    )
}

/// Origin Gmail persis yang boleh dibaca/dikirimi.
pub fn origin_gmail_sah(origin: &str) -> bool {
    origin == "https://mail.google.com"
}

/// JS keadaan pemutar YouTube (tanpa aksi): bukti origin,
/// paused, layar penuh, URL, judul.
pub const JS_YOUTUBE_KEADAAN: &str = "(()=>{const v=document.querySelector('video');return JSON.stringify({origin:location.origin,ada_video:!!v,paused:v?v.paused:null,fullscreen:!!document.fullscreenElement,url:location.href,title:document.title})})()";

/// JS YouTube: play/pause/fullscreen HANYA di origin
/// YouTube persis. Fullscreen berarti masuk layar penuh
/// (sudah penuh = tetap, tidak ditoggle keluar). Hasil JS
/// ini BUKTI AWAL saja; pemanggil wajib menunggu dan
/// membaca ulang keadaan akhir sebelum mengklaim berhasil.
pub fn js_youtube(aksi: &str) -> Option<String> {
    let inti = match aksi {
        "play" => "const p=v.play();if(p&&p.catch)p.catch(()=>{});",
        "pause" => "v.pause();",
        "fullscreen" => "if(!document.fullscreenElement){const el=document.querySelector('.html5-video-player')||v;const p=el.requestFullscreen&&el.requestFullscreen();if(p&&p.catch)p.catch(()=>{});}",
        _ => return None,
    };
    Some(format!(
        "(()=>{{const sah=['https://www.youtube.com','https://youtube.com','https://m.youtube.com','https://music.youtube.com'].includes(location.origin);const v=document.querySelector('video');if(!sah||!v)return JSON.stringify({{ok:false,origin:location.origin,ada_video:!!v,url:location.href,title:document.title}});{inti}return JSON.stringify({{ok:true,origin:location.origin,paused:v.paused,fullscreen:!!document.fullscreenElement,url:location.href,title:document.title}})}})()"
    ))
}

/// JS klik hasil pertama pencarian YouTube, hanya di
/// halaman hasil origin YouTube persis.
pub const JS_YOUTUBE_HASIL_PERTAMA: &str = "(()=>{const sah=['https://www.youtube.com','https://youtube.com','https://m.youtube.com'].includes(location.origin);if(!sah||location.pathname!=='/results')return JSON.stringify({ok:false,origin:location.origin,url:location.href});const a=document.querySelector('ytd-video-renderer a#video-title, ytd-video-renderer a[href^=\"/watch\"], a#video-title[href^=\"/watch\"]');if(!a)return JSON.stringify({ok:false,origin:location.origin,url:location.href,alasan:'hasil video pertama belum terbaca'});const judul=(a.textContent||'').trim();a.click();return JSON.stringify({ok:true,origin:location.origin,judul,url:location.href})})()";

/// JS Gmail baca: HANYA origin mail.google.com persis;
/// halaman lain yang kebetulan punya tr.zA tidak dibaca.
pub const JS_GMAIL_BACA: &str = "(()=>{if(location.origin!=='https://mail.google.com')return JSON.stringify({ok:false,origin:location.origin,url:location.href,title:document.title,rows:[]});const rows=[...document.querySelectorAll('tr.zA')].slice(0,10).map(r=>(r.innerText||'').replace(/\\s+/g,' ').trim().slice(0,200));return JSON.stringify({ok:true,origin:location.origin,url:location.href,title:document.title,rows})})()";

/// Validasi penerima Gmail: satu alamat email polos.
pub fn penerima_gmail_sah(ke: &str) -> bool {
    let ke = ke.trim();
    if ke.is_empty() || ke.len() > 254 || ke.chars().any(|c| c.is_whitespace() || c.is_control()) {
        return false;
    }
    let mut it = ke.split('@');
    match (it.next(), it.next(), it.next()) {
        (Some(lokal), Some(domain), None) => {
            !lokal.is_empty()
                && domain.contains('.')
                && !domain.starts_with('.')
                && !domain.ends_with('.')
                && domain
                    .chars()
                    .all(|c| c.is_ascii_alphanumeric() || matches!(c, '.' | '-'))
        }
        _ => false,
    }
}

/// JS Gmail kirim tahap isi+klik: origin persis, compose
/// wajib terbuka, draf yang sudah terisi TIDAK ditimpa
/// (field terisi beda = gagal jujur), penerima/subjek/isi
/// dibaca ulang sesudah diisi dan wajib cocok, tombol
/// wajib teks persis Send/Kirim (bukan Kirim nanti/
/// Schedule send) dan tunggal. Klik di sini belum bukti
/// terkirim; pemanggil menunggu compose tertutup/toast.
pub fn js_gmail_kirim(ke: &str, subjek: &str, isi: &str) -> String {
    format!(
        "(()=>{{const gagal=(alasan)=>JSON.stringify({{ok:false,alasan,origin:location.origin,url:location.href,title:document.title}});if(location.origin!=='https://mail.google.com')return gagal('bukan halaman Gmail (origin bukan mail.google.com)');const keEl=document.querySelector('input[name=\"to\"],textarea[name=\"to\"],[aria-label=\"To recipients\"],[aria-label=\"Penerima\"]');const subEl=document.querySelector('input[name=\"subjectbox\"]');const bodyEl=document.querySelector('div[aria-label=\"Message Body\"],div[aria-label=\"Isi pesan\"],div[g_editable=\"true\"]');if(!keEl||!bodyEl)return gagal('compose Gmail belum terbuka');const baca=(el)=>((el.value!==undefined?el.value:el.innerText)||'').replace(/\\s+/g,' ').trim();const mau={{ke:{},subjek:{},isi:{}}};const kini={{ke:baca(keEl),subjek:subEl?baca(subEl):'',isi:baca(bodyEl)}};const norm=(x)=>String(x).replace(/\\s+/g,' ').trim();if((kini.ke&&norm(kini.ke)!==norm(mau.ke))||(kini.subjek&&norm(kini.subjek)!==norm(mau.subjek))||(kini.isi&&norm(kini.isi)!==norm(mau.isi)))return gagal('compose sudah berisi draf lain; tidak ditimpa diam-diam');const set=(el,val)=>{{if(norm(baca(el))===norm(val))return;el.focus();document.execCommand('selectAll',false,null);document.execCommand('insertText',false,val);el.dispatchEvent(new Event('input',{{bubbles:true}}))}};set(keEl,mau.ke);if(subEl)set(subEl,mau.subjek);set(bodyEl,mau.isi);const ulang={{ke:baca(keEl),subjek:subEl?baca(subEl):'',isi:baca(bodyEl)}};if(!norm(ulang.ke).includes(norm(mau.ke)))return gagal('penerima tidak terbaca ulang sesudah diisi; tidak dikirim');if(subEl&&norm(ulang.subjek)!==norm(mau.subjek))return gagal('subjek tidak terbaca ulang sesudah diisi; tidak dikirim');if(norm(ulang.isi)!==norm(mau.isi))return gagal('isi tidak terbaca ulang sesudah diisi; tidak dikirim');const tombol=[...document.querySelectorAll('div[role=\"button\"],button')].filter(b=>{{const t=(b.innerText||b.getAttribute('aria-label')||'').replace(/\\s+/g,' ').trim();return t==='Send'||t==='Kirim'}});if(tombol.length===0)return gagal('tombol Kirim persis tidak ditemukan');if(tombol.length>1)return gagal('tombol Kirim ambigu (lebih dari satu)');tombol[0].click();return JSON.stringify({{ok:true,terklik:true,origin:location.origin,url:location.href,title:document.title}})}})()",
        json::Value::Str(ke.to_string()).to_string_compact(),
        json::Value::Str(subjek.to_string()).to_string_compact(),
        json::Value::Str(isi.to_string()).to_string_compact(),
    )
}

/// JS cek terkirim: compose tertutup atau toast terkirim
/// terlihat di origin Gmail persis.
pub const JS_GMAIL_CEK_TERKIRIM: &str = "(()=>{const compose=document.querySelector('div[aria-label=\"Message Body\"],div[aria-label=\"Isi pesan\"],div[g_editable=\"true\"]');const teks=(document.body?document.body.innerText:'');const toast=/Message sent|Pesan terkirim|Email sent/.test(teks);return JSON.stringify({origin:location.origin,compose_terbuka:!!compose,toast,url:location.href})})()";

fn parse_bukti(s: &str) -> Result<json::Value, String> {
    json::parse(s).map_err(|e| format!("bukti halaman tidak terbaca: {e}"))
}

impl<T: WsTransport> BrowserSession<T> {
    /// Tunggu document.readyState complete (maks ~10 dtk),
    /// kembalikan bukti judul+URL akhir.
    pub fn tunggu_muat(&mut self) -> Result<String, String> {
        for _ in 0..50 {
            let v = self.client.evaluate(
                "JSON.stringify({state:document.readyState,url:location.href,title:document.title})",
            )?;
            let s = v.as_str().unwrap_or("").to_string();
            if s.contains("\"complete\"") {
                return Ok(s);
            }
            std::thread::sleep(Duration::from_millis(200));
        }
        Err("halaman belum selesai dimuat dalam 10 detik".into())
    }

    fn bukti_youtube(&mut self) -> Result<json::Value, String> {
        let v = self.client.evaluate(JS_YOUTUBE_KEADAAN)?;
        parse_bukti(v.as_str().unwrap_or(""))
    }

    /// Play/pause/fullscreen YouTube dengan verifikasi
    /// keadaan AKHIR: origin persis, lalu tunggu sampai
    /// paused/fullscreenElement benar-benar sesuai aksi.
    /// Klaim ok hanya dari bacaan ulang itu.
    pub fn youtube(&mut self, aksi: &str) -> Result<String, String> {
        let js = js_youtube(aksi).ok_or_else(|| format!("aksi YouTube tidak dikenal: {aksi}"))?;
        let awal = self.bukti_youtube()?;
        let origin = awal
            .get("origin")
            .and_then(json::Value::as_str)
            .unwrap_or("");
        if !origin_youtube_sah(origin) {
            return Err(format!(
                "tab aktif bukan YouTube (origin {origin}); aksi {aksi} tidak dikirim"
            ));
        }
        if awal.get("ada_video").and_then(json::Value::as_bool) != Some(true) {
            return Err("tidak ada pemutar video di tab YouTube ini; aksi tidak dikirim".into());
        }
        let v = self.client.evaluate(&js)?;
        self.actions_executed += 1;
        let bukti = parse_bukti(v.as_str().unwrap_or(""))?;
        if bukti.get("ok").and_then(json::Value::as_bool) != Some(true) {
            return Err(format!(
                "aksi YouTube {aksi} ditolak halaman: {}",
                v.as_str().unwrap_or("")
            ));
        }
        // Tunggu keadaan akhir (play/fullscreen asinkron).
        let mut terakhir = String::new();
        for _ in 0..25 {
            std::thread::sleep(Duration::from_millis(200));
            let keadaan = self.bukti_youtube()?;
            terakhir = keadaan.to_string_compact();
            let paused = keadaan.get("paused").and_then(json::Value::as_bool);
            let penuh = keadaan
                .get("fullscreen")
                .and_then(json::Value::as_bool)
                .unwrap_or(false);
            let cocok = match aksi {
                "play" => paused == Some(false),
                "pause" => paused == Some(true),
                "fullscreen" => penuh,
                _ => false,
            };
            if cocok {
                return Ok(format!(
                    "YouTube {aksi} terverifikasi dari keadaan akhir: {terakhir}"
                ));
            }
        }
        Err(format!(
            "YouTube {aksi} sudah dikirim tetapi keadaan akhir tidak terverifikasi dalam 5 detik: {terakhir}"
        ))
    }

    /// Putar hasil pertama halaman pencarian YouTube yang
    /// sedang terbuka di sesi ini, lalu verifikasi video
    /// benar-benar berputar (paused == false).
    pub fn youtube_putar_hasil_pertama(&mut self) -> Result<String, String> {
        let _ = self.tunggu_muat();
        let mut judul = String::new();
        let mut terklik = false;
        for _ in 0..25 {
            let v = self.client.evaluate(JS_YOUTUBE_HASIL_PERTAMA)?;
            let bukti = parse_bukti(v.as_str().unwrap_or(""))?;
            if bukti.get("ok").and_then(json::Value::as_bool) == Some(true) {
                judul = bukti
                    .get("judul")
                    .and_then(json::Value::as_str)
                    .unwrap_or("")
                    .to_string();
                terklik = true;
                self.actions_executed += 1;
                break;
            }
            let origin = bukti
                .get("origin")
                .and_then(json::Value::as_str)
                .unwrap_or("");
            if !origin.is_empty() && !origin_youtube_sah(origin) {
                return Err(format!(
                    "tab aktif bukan YouTube (origin {origin}); hasil pertama tidak diklik"
                ));
            }
            std::thread::sleep(Duration::from_millis(200));
        }
        if !terklik {
            return Err(
                "baru sampai hasil pencarian YouTube; hasil video pertama belum terbaca untuk diklik, jadi video belum terputar"
                    .into(),
            );
        }
        // Halaman watch: tunggu pemutar, paksa play bila
        // autoplay tertahan, verifikasi paused == false.
        for putaran in 0..30 {
            std::thread::sleep(Duration::from_millis(250));
            if let Ok(keadaan) = self.bukti_youtube() {
                if keadaan.get("paused").and_then(json::Value::as_bool) == Some(false) {
                    return Ok(format!(
                        "Selesai: video pertama diputar dan terverifikasi berputar: {judul} — {}",
                        keadaan
                            .get("url")
                            .and_then(json::Value::as_str)
                            .unwrap_or("")
                    ));
                }
                if putaran == 8
                    && keadaan.get("ada_video").and_then(json::Value::as_bool) == Some(true)
                {
                    let _ = self.youtube("play");
                }
            }
        }
        Err(format!(
            "hasil pertama sudah dibuka ({judul}) tetapi keadaan berputar tidak terverifikasi; video mungkin tertahan autoplay"
        ))
    }

    pub fn gmail_baca(&mut self) -> Result<String, String> {
        let v = self.client.evaluate(JS_GMAIL_BACA)?;
        let s = v.as_str().unwrap_or("").to_string();
        let bukti = parse_bukti(&s)?;
        let origin = bukti
            .get("origin")
            .and_then(json::Value::as_str)
            .unwrap_or("");
        if !origin_gmail_sah(origin) {
            return Err(format!(
                "tab aktif bukan Gmail (origin {origin}); kotak masuk tidak dibaca dari halaman lain"
            ));
        }
        Ok(s)
    }

    pub fn gmail_kirim(&mut self, ke: &str, subjek: &str, isi: &str) -> Result<String, String> {
        let ke = ke.trim();
        if !penerima_gmail_sah(ke) {
            return Err(format!(
                "penerima email tidak sah: {ke:?}; format kirim gmail chrome <alamat> | <subjek> | <isi>"
            ));
        }
        if subjek.trim().is_empty() || isi.trim().is_empty() {
            return Err("subjek dan isi email wajib disebut; tidak dikirim".into());
        }
        let v = self.client.evaluate(&js_gmail_kirim(ke, subjek, isi))?;
        let s = v.as_str().unwrap_or("").to_string();
        let bukti = parse_bukti(&s)?;
        if bukti.get("ok").and_then(json::Value::as_bool) != Some(true) {
            let alasan = bukti
                .get("alasan")
                .and_then(json::Value::as_str)
                .unwrap_or("alasan tidak terbaca");
            return Err(format!("email tidak dikirim: {alasan}"));
        }
        self.actions_executed += 1;
        // Klik bukan bukti terkirim: tunggu compose tertutup
        // atau toast terkirim, baca ulang keadaannya.
        let mut terakhir = String::new();
        for _ in 0..25 {
            std::thread::sleep(Duration::from_millis(200));
            let cek = self.client.evaluate(JS_GMAIL_CEK_TERKIRIM)?;
            let keadaan = parse_bukti(cek.as_str().unwrap_or(""))?;
            terakhir = keadaan.to_string_compact();
            let origin = keadaan
                .get("origin")
                .and_then(json::Value::as_str)
                .unwrap_or("");
            if !origin_gmail_sah(origin) {
                return Err(format!(
                    "halaman berpindah dari Gmail sesudah klik Kirim (origin {origin}); terkirim tidak terverifikasi"
                ));
            }
            let compose_terbuka = keadaan
                .get("compose_terbuka")
                .and_then(json::Value::as_bool)
                .unwrap_or(true);
            let toast = keadaan
                .get("toast")
                .and_then(json::Value::as_bool)
                .unwrap_or(false);
            if toast || !compose_terbuka {
                return Ok(format!(
                    "Selesai: email ke {ke} terkirim dan terverifikasi (compose tertutup/toast terkirim): {terakhir}"
                ));
            }
        }
        Err(format!(
            "tombol Kirim sudah diklik tetapi compose masih terbuka tanpa toast terkirim dalam 5 detik; email belum terverifikasi terkirim: {terakhir}"
        ))
    }
}
