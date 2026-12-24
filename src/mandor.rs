//! Fase 4 — Mandor sebagai otak multi-langkah SEMAR.
//!
//! SEMAR sendiri tetap tidak punya API key dan tidak bicara ke
//! internet. Ia bicara ke satu bridge Mandor di loopback mesin ini
//! (`http://127.0.0.1:<port>/plan`); bridge itulah yang memegang
//! kredensial AI dan memanggil penyedia AI. Bridge mengembalikan
//! rencana JSON berisi langkah-langkah perintah SEMAR yang sudah
//! ada — bukan shell, bukan kode.
//!
//! Keamanan tidak bergantung pada kejujuran AI:
//! - tujuan Bos adalah data, bukan perintah; yang dikirim ke bridge
//!   hanya tujuan + nama aplikasi izin + daftar bentuk perintah.
//!   Isi berkas sandbox, audit, token HUD, dan sidik suara tidak
//!   pernah dikirim.
//! - seluruh rencana divalidasi ulang lokal sebelum langkah pertama
//!   jalan: satu langkah BLOCK menolak seluruh rencana, `berhenti`
//!   dan `reset` tidak boleh datang dari AI.
//! - langkah sepele langsung jalan; langkah berisiko berhenti dan
//!   menunggu persetujuan Bos atas aksi persisnya. AI tidak bisa
//!   menyetujui langkahnya sendiri, dan suara mutlak Bos tidak
//!   diwariskan ke langkah buatan AI (langkah selalu masuk sebagai
//!   teks).
//! - anggaran keras: maks 8 langkah, maks 2 berisiko, respons bridge
//!   maks 64 KiB, berhenti darurat dicek antar langkah.

use std::collections::BTreeSet;
use std::io::{Read, Write};
use std::net::{IpAddr, SocketAddr, TcpStream};
use std::time::Duration;

use crate::command::{classify_command, is_invisible_format, Classification, MAX_COMMAND_BYTES};
use crate::engine::{sanitize_display, Engine, PendingInfo};

pub const MAX_GOAL_BYTES: usize = 2048;
pub const MAX_STEPS: usize = 8;
pub const MAX_RISKY_STEPS: usize = 2;
pub const MAX_SUMMARY_BYTES: usize = 500;
pub const MAX_PLAN_RESPONSE_BYTES: usize = 64 * 1024;
pub const DEFAULT_MANDOR_TIMEOUT_SECS: u64 = 60;

/// Bentuk perintah yang ditawarkan ke Mandor. `berhenti` dan `reset`
/// sengaja tidak ditawarkan: kendali darurat milik Bos, bukan AI.
pub const OFFERED_COMMANDS: &[&str] = &[
    "status",
    "daftar file",
    "baca <path-di-sandbox>",
    "buka <aplikasi-daftar-izin>",
    "fokus <aplikasi-daftar-izin>",
    "kursor <x> <y>",
    "gulir atas|bawah",
    "volume naik|turun|bisu|status",
    "pengaturan [umum|wifi|bluetooth|suara|tampilan|baterai|privasi]",
    "daftar jendela",
    "jendela aktif",
    "daftar elemen",
    "buat file <path> <isi...> (berisiko, menunggu persetujuan Bos)",
    "buka https://<host-publik> (berisiko, menunggu persetujuan Bos)",
    "ketik <teks> (berisiko, menunggu persetujuan Bos)",
    "tekan enter|tab|esc|space|up|down|left|right|home|end|pageup|pagedown|ctrl+c|ctrl+s (berisiko)",
    "tutup <aplikasi-daftar-izin> (berisiko, menunggu persetujuan Bos)",
    "aktifkan tombol <nama> (berisiko, menunggu persetujuan Bos)",
    "ketik di kolom <nama> <teks> (berisiko, menunggu persetujuan Bos)",
];

#[derive(Debug, Clone)]
pub struct MandorConfig {
    addr: SocketAddr,
    path: String,
    token: Option<String>,
    timeout: Duration,
}

impl MandorConfig {
    /// Urai alamat bridge. Hanya loopback literal yang diterima:
    /// nama host (termasuk `localhost`) ditolak supaya resolusi DNS
    /// tidak bisa membelokkan tujuan ke mesin lain, dan skema hanya
    /// `http` karena SEMAR nol dependensi tanpa TLS — bridge lokal
    /// yang meneruskan ke AI lewat HTTPS.
    pub fn parse(url: &str, token: Option<String>) -> Result<Self, String> {
        let rest = url
            .strip_prefix("http://")
            .ok_or("alamat Mandor harus http://127.0.0.1:<port>/plan (bridge lokal)")?;
        if rest.contains(['?', '#', '@', ' ', '\t', '\\']) {
            return Err("alamat Mandor tidak boleh memuat query, fragment, atau kredensial".into());
        }
        let (authority, path) = match rest.split_once('/') {
            Some((authority, path)) => (authority, format!("/{path}")),
            None => (rest, "/plan".to_string()),
        };
        if path.ends_with('/')
            || path.len() > 128
            || !path
                .chars()
                .all(|c| c.is_ascii_alphanumeric() || matches!(c, '/' | '-' | '_' | '.'))
            || path.split('/').any(|part| part == "..")
        {
            return Err("path Mandor tidak valid".into());
        }
        let addr: SocketAddr = authority
            .parse()
            .map_err(|_| "alamat Mandor harus IP loopback literal + port, contoh 127.0.0.1:8791")?;
        if !addr.ip().is_loopback() {
            return Err("Mandor hanya boleh di loopback mesin ini (127.0.0.1 atau ::1)".into());
        }
        if addr.port() == 0 {
            return Err("port Mandor tidak valid: 0".into());
        }
        // Token bersama wajib: tanpanya proses lokal lain bisa
        // merebut port bridge dan menerima tujuan Bos.
        let token = token.ok_or(
            "Mandor wajib token bersama (--mandor-token-file atau SEMAR_MANDOR_TOKEN, \
             samakan dengan MANDOR_TOKEN di bridge)",
        )?;
        if token.len() < 16 || token.len() > 256 || !token.chars().all(|c| c.is_ascii_graphic()) {
            return Err("token Mandor harus 16-256 karakter grafis ASCII".into());
        }
        let token = Some(token);
        Ok(Self {
            addr,
            path,
            token,
            timeout: Duration::from_secs(DEFAULT_MANDOR_TIMEOUT_SECS),
        })
    }

    pub fn with_timeout(mut self, timeout: Duration) -> Self {
        self.timeout = timeout;
        self
    }

    pub fn endpoint_label(&self) -> String {
        format!("http://{}{}", self.addr, self.path)
    }
}

#[derive(Debug, Clone)]
pub struct PlanRequest {
    pub goal: String,
    pub apps: Vec<String>,
}

impl PlanRequest {
    pub fn new(goal: &str, apps: &BTreeSet<String>) -> Result<Self, String> {
        let goal = goal.trim();
        if goal.is_empty() {
            return Err("tujuan untuk Mandor kosong".into());
        }
        if goal.len() > MAX_GOAL_BYTES {
            return Err(format!(
                "tujuan terlalu panjang (maks {MAX_GOAL_BYTES} byte)"
            ));
        }
        if goal
            .chars()
            .any(|c| (c.is_control() && c != '\n') || is_invisible_format(c))
        {
            return Err("tujuan mengandung karakter kontrol/tak terlihat".into());
        }
        // Tujuan diteruskan ke penyedia AI: pola rahasia yang jelas
        // dihentikan lokal, tidak pernah dikirim. Heuristik, bukan
        // jaminan: rahasia tanpa label tidak bisa dideteksi tuntas.
        let lower = goal.to_ascii_lowercase();
        let collapsed: String = lower.split_whitespace().collect::<Vec<_>>().join(" ");
        let words: Vec<&str> = collapsed
            .split(|c: char| !c.is_ascii_alphanumeric() && c != '_' && c != '-')
            .filter(|w| !w.is_empty())
            .collect();
        let phrase = [
            "kata sandi",
            "api key",
            "secret key",
            "private key",
            "seed phrase",
            "recovery phrase",
            "kode verifikasi",
        ]
        .iter()
        .any(|pattern| collapsed.contains(pattern));
        let word = [
            "password", "passwd", "pwd", "sandi", "otp", "apikey", "api_key", "api-key", "token",
            "bearer", "secret", "cvv", "mnemonic", "ktp", "nik",
        ]
        .iter()
        .any(|w| words.contains(w));
        let shape = [
            "-----begin",
            "sk-",
            "ghp_",
            "gho_",
            "github_pat_",
            "akia",
            "aiza",
            "token=",
            "token:",
            "bearer:",
            "pin:",
            "pin=",
        ]
        .iter()
        .any(|pattern| collapsed.contains(pattern))
            || words.iter().any(|w| {
                (w.len() >= 32 && w.bytes().all(|b| b.is_ascii_hexdigit()))
                    || (w.starts_with("eyj") && w.len() >= 30)
            })
            || goal
                .split_whitespace()
                .any(|t| t.starts_with("eyJ") && t.matches('.').count() == 2 && t.len() >= 30);
        if phrase || word || shape {
            return Err(
                "tujuan tampak memuat rahasia (sandi/OTP/token); ubah tujuan tanpa rahasia itu"
                    .into(),
            );
        }
        Ok(Self {
            goal: goal.to_string(),
            apps: apps.iter().cloned().collect(),
        })
    }

    /// Badan JSON ke bridge. Hanya tujuan + nama aplikasi izin +
    /// bentuk perintah yang ditawarkan; tidak ada isi berkas, audit,
    /// token, atau keadaan desktop.
    pub fn to_json(&self) -> String {
        let apps: Vec<String> = self.apps.iter().map(|a| escape_json(a)).collect();
        let commands: Vec<String> = OFFERED_COMMANDS.iter().map(|c| escape_json(c)).collect();
        format!(
            "{{\"goal\":{},\"apps\":[{}],\"commands\":[{}],\"max_steps\":{MAX_STEPS},\
             \"rules\":\"Balas hanya JSON summary dan steps. \
             Langkah hanya dari daftar commands. Jangan shell, hapus, kata sandi, uang, \
             URL lokal, berhenti, atau reset. Langkah berisiko akan menunggu persetujuan Bos.\"}}",
            escape_json(&self.goal),
            apps.join(","),
            commands.join(",")
        )
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Plan {
    pub summary: String,
    pub steps: Vec<String>,
}

/// Perencana: bridge HTTP sungguhan, atau pencatat untuk tes/demo.
pub trait Planner {
    fn plan(&self, request: &PlanRequest) -> Result<Plan, String>;
}

/// HMAC-SHA256 hex, untuk autentikasi dua arah SEMAR<->bridge.
pub fn hmac_sha256_hex(key: &str, message: &str) -> String {
    let mut key_block = [0u8; 64];
    let key_bytes = key.as_bytes();
    if key_bytes.len() > 64 {
        key_block[..32].copy_from_slice(&crate::sha256::sha256(key_bytes));
    } else {
        key_block[..key_bytes.len()].copy_from_slice(key_bytes);
    }
    let inner: Vec<u8> = key_block
        .iter()
        .map(|b| b ^ 0x36)
        .chain(message.as_bytes().iter().copied())
        .collect();
    let inner_hash = crate::sha256::sha256(&inner);
    let outer: Vec<u8> = key_block
        .iter()
        .map(|b| b ^ 0x5c)
        .chain(inner_hash.iter().copied())
        .collect();
    crate::sha256::sha256_hex(&outer)
}

pub struct HttpPlanner {
    config: MandorConfig,
}

impl HttpPlanner {
    pub fn new(config: MandorConfig) -> Self {
        Self { config }
    }

    pub fn endpoint_label(&self) -> String {
        self.config.endpoint_label()
    }
}

type HttpExchange = Result<(u16, Vec<(String, String)>, String), String>;

impl HttpPlanner {
    /// Satu pertukaran HTTP di koneksi yang sudah terbuka:
    /// (status, header, body). Content-Length wajib dan ketat,
    /// Transfer-Encoding dan header keamanan dobel ditolak, body
    /// dibaca persis sepanjang Content-Length supaya koneksi yang
    /// sama bisa dipakai untuk langkah berikutnya.
    fn exchange_on(
        &self,
        stream: &mut TcpStream,
        path: &str,
        body: &str,
        extra_headers: &str,
        keep_alive: bool,
    ) -> HttpExchange {
        let connection = if keep_alive { "keep-alive" } else { "close" };
        let http = format!(
            "POST {path} HTTP/1.1\r\nHost: {}\r\nContent-Type: application/json\r\n\
             {extra_headers}Content-Length: {}\r\nConnection: {connection}\r\n\r\n{}",
            self.config.addr,
            body.len(),
            body
        );
        stream
            .write_all(http.as_bytes())
            .map_err(|e| format!("gagal mengirim ke Mandor: {e}"))?;
        stream.flush().ok();
        let mut raw: Vec<u8> = Vec::new();
        let mut chunk = [0u8; 4096];
        let header_end = loop {
            if let Some(pos) = raw.windows(4).position(|w| w == b"\r\n\r\n") {
                break pos + 4;
            }
            if raw.len() > 16 * 1024 {
                return Err("header respons Mandor terlalu besar, ditolak".into());
            }
            match stream.read(&mut chunk) {
                Ok(0) => return Err("respons Mandor terputus sebelum header selesai".into()),
                Ok(n) => raw.extend_from_slice(&chunk[..n]),
                Err(e) => return Err(format!("gagal membaca jawaban Mandor: {e}")),
            }
        };
        let head = String::from_utf8(raw[..header_end].to_vec())
            .map_err(|_| "header Mandor bukan UTF-8 valid")?;
        let mut lines = head.split("\r\n").filter(|l| !l.is_empty());
        let mut status_parts = lines.next().unwrap_or("").split_whitespace();
        if !matches!(status_parts.next(), Some("HTTP/1.0" | "HTTP/1.1")) {
            return Err("versi HTTP Mandor tidak valid".into());
        }
        let status: u16 = status_parts
            .next()
            .and_then(|v| v.parse().ok())
            .ok_or("status HTTP Mandor tidak terbaca")?;
        let mut headers: Vec<(String, String)> = Vec::new();
        let mut content_length: Option<usize> = None;
        for line in lines {
            let (name, value) = line.split_once(':').ok_or("header Mandor tidak valid")?;
            let lower = name.trim().to_ascii_lowercase();
            let val = value.trim().to_string();
            if lower == "transfer-encoding" {
                return Err("Transfer-Encoding dari Mandor tidak didukung".into());
            }
            if matches!(lower.as_str(), "x-mandor-proof" | "content-length")
                && headers.iter().any(|(n, _)| n == &lower)
            {
                return Err("header keamanan Mandor duplikat, ditolak".into());
            }
            if lower == "content-length" {
                if val.is_empty() || !val.bytes().all(|b| b.is_ascii_digit()) {
                    return Err("Content-Length Mandor tidak valid".into());
                }
                content_length = Some(val.parse().map_err(|_| "Content-Length overflow")?);
            }
            headers.push((lower, val));
        }
        let length = content_length.ok_or("respons Mandor wajib menyertakan Content-Length")?;
        if length > MAX_PLAN_RESPONSE_BYTES {
            return Err("respons Mandor terlalu besar, ditolak".into());
        }
        let mut body_bytes = raw[header_end..].to_vec();
        while body_bytes.len() < length {
            match stream.read(&mut chunk) {
                Ok(0) => return Err("body respons Mandor terputus".into()),
                Ok(n) => body_bytes.extend_from_slice(&chunk[..n]),
                Err(e) => return Err(format!("gagal membaca body Mandor: {e}")),
            }
        }
        body_bytes.truncate(length);
        let response_body =
            String::from_utf8(body_bytes).map_err(|_| "respons Mandor bukan UTF-8 valid")?;
        Ok((status, headers, response_body))
    }
}

impl Planner for HttpPlanner {
    fn plan(&self, request: &PlanRequest) -> Result<Plan, String> {
        let token = self
            .config
            .token
            .as_deref()
            .ok_or("Mandor wajib token bersama")?;
        // Satu koneksi untuk hello + rencana, dan token mentah tidak
        // pernah dikirim: kedua arah membuktikan HMAC atas nonce
        // kedua pihak + hash badan persisnya. Relay hello ke bridge
        // asli tidak lagi memanen token di koneksi kedua.
        let mut stream = TcpStream::connect_timeout(&self.config.addr, self.config.timeout)
            .map_err(|e| {
                format!(
                    "tidak bisa menghubungi Mandor di {}: {e}. \
                     Pastikan bridge Mandor berjalan di mesin ini.",
                    self.config.endpoint_label()
                )
            })?;
        stream.set_read_timeout(Some(self.config.timeout)).ok();
        stream.set_write_timeout(Some(self.config.timeout)).ok();
        let c_nonce = crate::sha256::random_hex(16);
        let hello_path = format!("{}/hello", self.config.path);
        let hello_body = format!("{{\"nonce\":{}}}", escape_json(&c_nonce));
        let (status, headers, hello_resp) =
            self.exchange_on(&mut stream, &hello_path, &hello_body, "", true)?;
        let proof = headers
            .iter()
            .find(|(name, _)| name == "x-mandor-proof")
            .map(|(_, value)| value.as_str())
            .unwrap_or("");
        let b_nonce = crate::server::json_string_field(&hello_resp, "bridge_nonce")
            .ok_or("bridge Mandor tidak mengirim bridge_nonce")?;
        if b_nonce.len() != 32
            || !b_nonce
                .bytes()
                .all(|b| b.is_ascii_hexdigit() && !b.is_ascii_uppercase())
        {
            return Err("bridge_nonce Mandor tidak valid".into());
        }
        let expected = hmac_sha256_hex(token, &format!("hello:{c_nonce}:{b_nonce}"));
        if status != 200 || !crate::sha256::constant_time_eq(proof.as_bytes(), expected.as_bytes())
        {
            return Err(
                "bridge Mandor tidak terbukti memegang token bersama; tujuan tidak dikirim".into(),
            );
        }
        let body = request.to_json();
        let req_hash = crate::sha256::sha256_hex(body.as_bytes());
        let req_sig = hmac_sha256_hex(token, &format!("req:{c_nonce}:{b_nonce}:{req_hash}"));
        let auth = format!(
            "X-Mandor-Nonce: {c_nonce}\r\nX-Mandor-Bridge-Nonce: {b_nonce}\r\n\
             X-Mandor-Auth: {req_sig}\r\n"
        );
        let (status, headers, response_body) =
            self.exchange_on(&mut stream, &self.config.path, &body, &auth, false)?;
        if status != 200 {
            return Err(format!(
                "Mandor menolak permintaan (HTTP {status}); periksa bridge dan kredensial AI di bridge"
            ));
        }
        // Respons terikat nonce kedua pihak + hash permintaan +
        // hash respons: rencana lama/permintaan lain tidak replay.
        let proof = headers
            .iter()
            .find(|(name, _)| name == "x-mandor-proof")
            .map(|(_, value)| value.as_str())
            .unwrap_or("");
        let resp_hash = crate::sha256::sha256_hex(response_body.as_bytes());
        let expected = hmac_sha256_hex(
            token,
            &format!("resp:{c_nonce}:{b_nonce}:{req_hash}:{resp_hash}"),
        );
        if !crate::sha256::constant_time_eq(proof.as_bytes(), expected.as_bytes()) {
            return Err("rencana Mandor tidak terbukti asli untuk permintaan ini, ditolak".into());
        }
        parse_plan_json(&response_body)
    }
}

pub fn escape_json(text: &str) -> String {
    let mut out = String::with_capacity(text.len() + 2);
    out.push('"');
    for c in text.chars() {
        match c {
            '"' => out.push_str("\\\""),
            '\\' => out.push_str("\\\\"),
            '\n' => out.push_str("\\n"),
            '\r' => out.push_str("\\r"),
            '\t' => out.push_str("\\t"),
            c if (c as u32) < 0x20 || c == '\u{7f}' || is_invisible_format(c) => {
                let mut units = [0u16; 2];
                for unit in c.encode_utf16(&mut units) {
                    out.push_str(&format!("\\u{unit:04x}"));
                }
            }
            c => out.push(c),
        }
    }
    out.push('"');
    out
}

/// Urai rencana JSON bridge dengan ketat: objek datar, hanya field
/// `summary` (string) dan `steps` (larik string), kunci dobel/asing
/// ditolak, tidak ada sisa sesudah objek.
pub fn parse_plan_json(body: &str) -> Result<Plan, String> {
    if body.len() > MAX_PLAN_RESPONSE_BYTES {
        return Err("rencana Mandor terlalu besar, ditolak".into());
    }
    let mut parser = Parser {
        chars: body.chars().collect(),
        pos: 0,
    };
    parser.skip_ws();
    parser.expect('{')?;
    let mut summary: Option<String> = None;
    let mut steps: Option<Vec<String>> = None;
    parser.skip_ws();
    if parser.peek() == Some('}') {
        parser.pos += 1;
    } else {
        loop {
            parser.skip_ws();
            let key = parser.string()?;
            parser.skip_ws();
            parser.expect(':')?;
            parser.skip_ws();
            match key.as_str() {
                "summary" => {
                    if summary.is_some() {
                        return Err("rencana Mandor: field summary dobel".into());
                    }
                    summary = Some(parser.string()?);
                }
                "steps" => {
                    if steps.is_some() {
                        return Err("rencana Mandor: field steps dobel".into());
                    }
                    steps = Some(parser.string_array()?);
                }
                other => {
                    return Err(format!(
                        "rencana Mandor: field tidak dikenal {other:?}, ditolak"
                    ))
                }
            }
            parser.skip_ws();
            match parser.next() {
                Some(',') => continue,
                Some('}') => break,
                _ => return Err("rencana Mandor: JSON tidak valid".into()),
            }
        }
    }
    parser.skip_ws();
    if parser.pos != parser.chars.len() {
        return Err("rencana Mandor: ada sisa sesudah objek JSON".into());
    }
    let summary = summary.unwrap_or_default();
    if summary.len() > MAX_SUMMARY_BYTES {
        return Err("ringkasan rencana Mandor terlalu panjang, ditolak".into());
    }
    let steps = steps.ok_or("rencana Mandor tidak memuat steps")?;
    Ok(Plan { summary, steps })
}

struct Parser {
    chars: Vec<char>,
    pos: usize,
}

impl Parser {
    fn peek(&self) -> Option<char> {
        self.chars.get(self.pos).copied()
    }
    fn next(&mut self) -> Option<char> {
        let c = self.peek()?;
        self.pos += 1;
        Some(c)
    }
    fn skip_ws(&mut self) {
        while matches!(self.peek(), Some(' ' | '\t' | '\n' | '\r')) {
            self.pos += 1;
        }
    }
    fn expect(&mut self, want: char) -> Result<(), String> {
        if self.next() == Some(want) {
            Ok(())
        } else {
            Err("rencana Mandor: JSON tidak valid".into())
        }
    }
    fn string(&mut self) -> Result<String, String> {
        self.expect('"')?;
        let mut out = String::new();
        loop {
            let c = self.next().ok_or("rencana Mandor: string tidak ditutup")?;
            match c {
                '"' => return Ok(out),
                '\\' => {
                    let esc = self.next().ok_or("rencana Mandor: escape tidak lengkap")?;
                    match esc {
                        '"' => out.push('"'),
                        '\\' => out.push('\\'),
                        '/' => out.push('/'),
                        'b' => out.push('\u{0008}'),
                        'f' => out.push('\u{000c}'),
                        'n' => out.push('\n'),
                        'r' => out.push('\r'),
                        't' => out.push('\t'),
                        'u' => {
                            let first = self.hex4()?;
                            if (0xD800..0xDC00).contains(&first) {
                                // Pasangan surrogate wajib lengkap.
                                if self.next() != Some('\\') || self.next() != Some('u') {
                                    return Err("rencana Mandor: surrogate tidak lengkap".into());
                                }
                                let second = self.hex4()?;
                                if !(0xDC00..0xE000).contains(&second) {
                                    return Err("rencana Mandor: surrogate tidak valid".into());
                                }
                                let code = 0x10000 + ((first - 0xD800) << 10) + (second - 0xDC00);
                                out.push(
                                    char::from_u32(code)
                                        .ok_or("rencana Mandor: kode Unicode tidak valid")?,
                                );
                            } else if (0xDC00..0xE000).contains(&first) {
                                return Err("rencana Mandor: surrogate yatim".into());
                            } else {
                                out.push(
                                    char::from_u32(first)
                                        .ok_or("rencana Mandor: kode Unicode tidak valid")?,
                                );
                            }
                        }
                        _ => return Err("rencana Mandor: escape tidak dikenal".into()),
                    }
                }
                c if (c as u32) < 0x20 => {
                    return Err("rencana Mandor: karakter kontrol mentah di string".into())
                }
                c => out.push(c),
            }
            if out.len() > MAX_PLAN_RESPONSE_BYTES {
                return Err("rencana Mandor terlalu besar, ditolak".into());
            }
        }
    }
    fn hex4(&mut self) -> Result<u32, String> {
        let mut value: u32 = 0;
        for _ in 0..4 {
            let c = self.next().ok_or("rencana Mandor: \\u tidak lengkap")?;
            let digit = c.to_digit(16).ok_or("rencana Mandor: \\u bukan heksa")?;
            value = value * 16 + digit;
        }
        Ok(value)
    }
    fn string_array(&mut self) -> Result<Vec<String>, String> {
        self.expect('[')?;
        let mut out = Vec::new();
        self.skip_ws();
        if self.peek() == Some(']') {
            self.pos += 1;
            return Ok(out);
        }
        loop {
            self.skip_ws();
            out.push(self.string()?);
            if out.len() > MAX_STEPS {
                return Err(format!(
                    "rencana Mandor melebihi {MAX_STEPS} langkah, ditolak"
                ));
            }
            self.skip_ws();
            match self.next() {
                Some(',') => continue,
                Some(']') => return Ok(out),
                _ => return Err("rencana Mandor: larik steps tidak valid".into()),
            }
        }
    }
}

#[derive(Debug, Clone)]
pub struct ValidatedStep {
    pub command: String,
    pub classification: String,
    pub action_display: String,
}

/// Lipat fullwidth/ideografik ke ASCII supaya "ｌｏｃａｌｈｏｓｔ"
/// tidak lolos dari pemeriksaan URL lokal.
fn fold_confusable_ascii(input: &str) -> String {
    let mut out = String::with_capacity(input.len());
    for c in input.chars() {
        let mapped = match c {
            '\u{ff01}'..='\u{ff5e}' => char::from_u32(c as u32 - 0xfee0).unwrap_or(c),
            '\u{3002}' | '\u{ff61}' => '.',
            '\u{3000}' => ' ',
            other => other,
        };
        out.push(mapped.to_ascii_lowercase());
    }
    out
}

/// Urai IPv4 obfuskasi gaya WHATWG: desimal tunggal, heksa, oktal,
/// dan bentuk 1-4 bagian.
fn parse_ipv4_obfuscated(host: &str) -> Option<std::net::Ipv4Addr> {
    let h = host.trim_end_matches('.');
    if h.is_empty() || !h.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'.') {
        return None;
    }
    let parts: Vec<&str> = h.split('.').collect();
    if parts.is_empty() || parts.len() > 4 {
        return None;
    }
    let parse_num = |s: &str| -> Option<u64> {
        if let Some(hex) = s.strip_prefix("0x") {
            u64::from_str_radix(hex, 16).ok()
        } else if s.len() > 1 && s.starts_with('0') && s.bytes().all(|b| matches!(b, b'0'..=b'7')) {
            u64::from_str_radix(s, 8).ok()
        } else if !s.is_empty() && s.bytes().all(|b| b.is_ascii_digit()) {
            s.parse::<u64>().ok()
        } else {
            None
        }
    };
    let nums: Vec<u64> = parts
        .iter()
        .map(|part| parse_num(part))
        .collect::<Option<_>>()?;
    let val: u32 = match nums.as_slice() {
        [a] => u32::try_from(*a).ok()?,
        [a, b] if *a <= 0xff && *b <= 0xff_ffff => ((*a as u32) << 24) | (*b as u32),
        [a, b, c] if *a <= 0xff && *b <= 0xff && *c <= 0xffff => {
            ((*a as u32) << 24) | ((*b as u32) << 16) | (*c as u32)
        }
        [a, b, c, d] if *a <= 0xff && *b <= 0xff && *c <= 0xff && *d <= 0xff => {
            ((*a as u32) << 24) | ((*b as u32) << 16) | ((*c as u32) << 8) | (*d as u32)
        }
        _ => return None,
    };
    Some(std::net::Ipv4Addr::from(val))
}

fn is_non_public_ipv4(ip: std::net::Ipv4Addr) -> bool {
    let o = ip.octets();
    ip.is_loopback()
        || ip.is_unspecified()
        || ip.is_private()
        || ip.is_link_local()
        || ip.is_multicast()
        || (o[0] == 100 && (64..=127).contains(&o[1]))
        || (o[0] == 192 && o[1] == 0 && o[2] == 0)
}

fn is_non_public_ipv6(ip: std::net::Ipv6Addr) -> bool {
    if let Some(v4) = ip.to_ipv4_mapped() {
        return is_non_public_ipv4(v4);
    }
    let seg = ip.segments();
    ip.is_loopback()
        || ip.is_unspecified()
        || (seg[0] & 0xfe00) == 0xfc00
        || (seg[0] & 0xffc0) == 0xfe80
}

/// Teks ketik rencana AI tidak boleh menyelundupkan URL lokal,
/// privat, metadata, atau skema berbahaya lewat bilah alamat.
fn contains_local_or_dangerous_url(text: &str) -> bool {
    let folded = fold_confusable_ascii(text);
    const BAD_NEEDLES: &[&str] = &[
        "localhost",
        "127.",
        "0.0.0.0",
        "::1",
        "[::]",
        ".local",
        ".lan",
        ".internal",
        ".home.arpa",
        "localtest.me",
        "lvh.me",
        "nip.io",
        "sslip.io",
        "xip.io",
        "vcap.me",
        "file:",
        "javascript:",
        "vbscript:",
        "data:",
        "blob:",
        "filesystem:",
        "view-source:",
        "about:",
        "chrome:",
        "chrome-extension:",
        "edge:",
        "ftp:",
        "smb:",
        "dav:",
        "search-ms:",
        "powershell:",
        "cmd:",
        "shell:",
        "ms-",
    ];
    if BAD_NEEDLES.iter().any(|needle| folded.contains(needle)) {
        return true;
    }
    for tok in folded.split(|c: char| {
        matches!(
            c,
            ' ' | '\t'
                | '\n'
                | '\r'
                | '/'
                | '?'
                | '#'
                | '"'
                | '\''
                | '<'
                | '>'
                | ','
                | ';'
                | '('
                | ')'
        )
    }) {
        let tok = tok.trim();
        if tok.is_empty() {
            continue;
        }
        let hostport = tok.rsplit_once('@').map(|(_, h)| h).unwrap_or(tok);
        let host = if let Some(inner) = hostport
            .strip_prefix('[')
            .and_then(|rest| rest.split(']').next())
        {
            inner
        } else if let Some((h, _port)) = hostport.rsplit_once(':') {
            if h.contains(':') {
                hostport
            } else {
                h
            }
        } else {
            hostport
        };
        // Angka polos ("ketik 0") bukan URL: hanya periksa bentuk
        // yang mirip host (ada titik/port/heksa/IPv6).
        let host_like = host.contains('.')
            || host.contains(':')
            || hostport.contains(':')
            || host.starts_with("0x")
            || folded.contains(&format!("://{host}"));
        if !host_like {
            continue;
        }
        if let Some(ip4) = parse_ipv4_obfuscated(host) {
            if is_non_public_ipv4(ip4) {
                return true;
            }
        }
        if let Ok(ip6) = host.parse::<std::net::Ipv6Addr>() {
            if is_non_public_ipv6(ip6) {
                return true;
            }
        }
    }
    false
}

/// Validasi seluruh rencana sebelum langkah apa pun jalan. Satu
/// langkah BLOCK / berhenti / reset menolak seluruh rencana.
pub fn validate_plan(plan: &Plan, apps: &BTreeSet<String>) -> Result<Vec<ValidatedStep>, String> {
    if plan.steps.is_empty() {
        return Err("rencana Mandor kosong; tidak ada langkah yang dijalankan".into());
    }
    if plan.steps.len() > MAX_STEPS {
        return Err(format!(
            "rencana Mandor {} langkah, melebihi batas {MAX_STEPS}; ditolak seluruhnya",
            plan.steps.len()
        ));
    }
    let mut validated = Vec::with_capacity(plan.steps.len());
    let mut risky = 0usize;
    let mut open_apps = 0usize;
    let mut volumes = 0usize;
    let mut seen_steps: Vec<String> = Vec::new();
    let mut combined_typed = String::new();
    const PLAN_PRESS_KEYS: &[&str] = &[
        "enter", "tab", "esc", "space", "up", "down", "left", "right", "home", "end", "pageup",
        "pagedown", "ctrl+c", "ctrl+s",
    ];
    for (index, raw) in plan.steps.iter().enumerate() {
        let step = raw.trim();
        if step.is_empty() || step.len() > MAX_COMMAND_BYTES {
            return Err(format!(
                "langkah {} rencana Mandor kosong/terlalu panjang; rencana ditolak seluruhnya",
                index + 1
            ));
        }
        if step
            .chars()
            .any(|c| c.is_control() || is_invisible_format(c))
        {
            return Err(format!(
                "langkah {} rencana Mandor mengandung karakter kontrol/tak terlihat; ditolak",
                index + 1
            ));
        }
        let (classification, action) = classify_command(step, apps);
        match &classification {
            Classification::Blocked(reason) => {
                return Err(format!(
                    "langkah {} rencana Mandor ditolak ({reason}); \
                     seluruh rencana dibatalkan sebelum langkah apa pun jalan",
                    index + 1
                ));
            }
            Classification::Risky => {
                risky += 1;
                if risky > MAX_RISKY_STEPS {
                    return Err(format!(
                        "rencana Mandor memuat lebih dari {MAX_RISKY_STEPS} langkah berisiko; ditolak"
                    ));
                }
            }
            Classification::Trivial => {}
        }
        let action = action.ok_or("langkah rencana Mandor tidak terurai")?;
        if matches!(action.kind(), "stop" | "reset") {
            return Err(format!(
                "langkah {} rencana Mandor adalah kendali darurat; \
                 berhenti/reset hanya milik Bos, rencana ditolak seluruhnya",
                index + 1
            ));
        }
        // Yang sah untuk Bos langsung belum tentu sah untuk AI:
        // klik koordinat tebakan dan tangkapan layar sensitif yang
        // AI tidak bisa lihat tidak ditawarkan ke rencana.
        if matches!(action.kind(), "click_mouse" | "screenshot" | "notify") {
            return Err(format!(
                "langkah {} rencana Mandor memakai klik koordinat/tangkap layar/notifikasi; \
                 itu hanya perintah langsung Bos, rencana ditolak seluruhnya",
                index + 1
            ));
        }
        if let crate::command::Action::PressKey { combo } = &action {
            if !PLAN_PRESS_KEYS.contains(&combo.as_str()) {
                return Err(format!(
                    "langkah {} rencana Mandor menekan tombol di luar daftar rencana; ditolak",
                    index + 1
                ));
            }
        }
        if seen_steps
            .iter()
            .any(|seen| seen == &action.display_exact())
        {
            return Err("rencana Mandor memuat langkah berulang persis; ditolak".into());
        }
        seen_steps.push(action.display_exact());
        match action.kind() {
            "open_app" => {
                open_apps += 1;
                if open_apps > 1 {
                    return Err("rencana Mandor membuka lebih dari satu aplikasi; ditolak".into());
                }
            }
            "volume" => {
                volumes += 1;
                if volumes > 1 {
                    return Err("rencana Mandor mengubah volume lebih dari sekali; ditolak".into());
                }
            }
            _ => {}
        }
        if let crate::command::Action::CreateFile { path, .. } = &action {
            // Allowlist, bukan denylist: rencana AI hanya membuat
            // berkas teks aman di sandbox. Dotfile dan tanpa
            // ekstensi ditolak.
            let file_name = path.file_name().and_then(|n| n.to_str()).unwrap_or("");
            let ext = path
                .extension()
                .and_then(|e| e.to_str())
                .unwrap_or("")
                .to_ascii_lowercase();
            const ALLOWED_AI_EXTS: &[&str] = &["txt", "md", "csv", "tsv", "log", "rst", "adoc"];
            if file_name.starts_with('.') || !ALLOWED_AI_EXTS.contains(&ext.as_str()) {
                return Err(format!(
                    "langkah {} rencana Mandor membuat berkas di luar ekstensi teks aman; ditolak",
                    index + 1
                ));
            }
        }
        if let crate::command::Action::OpenUrl { url } = &action {
            let opaque = url.len() > 160
                || url.contains('#')
                || url
                    .split_once('?')
                    .map(|(_, query)| query.len() > 32)
                    .unwrap_or(false)
                || url.split('/').any(|segment| segment.len() > 64);
            if opaque {
                return Err(format!(
                    "langkah {} rencana Mandor membuka URL dengan muatan opak panjang; ditolak",
                    index + 1
                ));
            }
        }
        // Isi ketik AI tidak boleh menyelundupkan URL lokal/skema
        // berbahaya, termasuk dipecah antar langkah ketik.
        let typed_text = match &action {
            crate::command::Action::TypeText { text } => Some(text.as_str()),
            crate::command::Action::TypeInElement { text, .. } => Some(text.as_str()),
            _ => None,
        };
        if let Some(text) = typed_text {
            combined_typed.push_str(text);
            if contains_local_or_dangerous_url(text)
                || contains_local_or_dangerous_url(&combined_typed)
            {
                return Err(format!(
                    "langkah {} rencana Mandor mengetik URL lokal/skema berbahaya; ditolak",
                    index + 1
                ));
            }
        }
        // Sadar-asal: baca/daftar dari AI berisiko, bukan sepele.
        let origin_risky = matches!(
            action.kind(),
            "read" | "list" | "list_windows" | "list_elements" | "active_window"
        );
        if origin_risky && classification == Classification::Trivial {
            risky += 1;
            if risky > MAX_RISKY_STEPS {
                return Err(format!(
                    "rencana Mandor memuat lebih dari {MAX_RISKY_STEPS} langkah berisiko; ditolak"
                ));
            }
        }
        validated.push(ValidatedStep {
            command: step.to_string(),
            classification: if origin_risky {
                "BERISIKO".to_string()
            } else {
                classification.label().to_string()
            },
            action_display: action.display_exact(),
        });
    }
    Ok(validated)
}

#[derive(Debug, Clone)]
pub struct StepReport {
    pub command: String,
    pub classification: String,
    pub message: String,
}

#[derive(Debug, Clone)]
pub struct PlanReport {
    pub summary: String,
    pub steps: Vec<StepReport>,
    /// Persetujuan yang menunggu Bos (rencana berhenti di sini).
    pub pending: Option<PendingInfo>,
    /// Langkah sesudah titik berhenti, belum dijalankan.
    pub remaining: Vec<String>,
    pub halted_reason: Option<String>,
}

impl PlanReport {
    pub fn executed(&self) -> usize {
        self.steps.len()
    }

    /// Tampilan untuk Bos: ringkasan AI ditandai sebagai kata AI,
    /// langkah persisnya selalu tampil, yang belum jalan dinyatakan.
    pub fn display(&self) -> String {
        let mut out = String::new();
        if !self.summary.trim().is_empty() {
            out.push_str(&format!(
                "Mandor: {}\n",
                sanitize_display(self.summary.trim())
            ));
        }
        for (index, step) in self.steps.iter().enumerate() {
            out.push_str(&format!(
                "{}. [{}] {}\n   {}\n",
                index + 1,
                step.classification,
                sanitize_display(&step.command),
                sanitize_display(step.message.trim())
            ));
        }
        if let Some(reason) = &self.halted_reason {
            out.push_str(&format!("Rencana berhenti: {reason}\n"));
        }
        if !self.remaining.is_empty() {
            out.push_str("Belum dijalankan:\n");
            for step in &self.remaining {
                out.push_str(&format!("- {}\n", sanitize_display(step)));
            }
            out.push_str(
                "Sesudah Bos menyetujui/menolak langkah yang menunggu, \
                 minta Mandor lagi untuk sisa tujuannya.\n",
            );
        }
        out.trim_end().to_string()
    }
}

/// Jalankan rencana yang sudah divalidasi seluruhnya lebih dulu.
/// `approver` dipanggil untuk langkah berisiko dengan aksi persisnya;
/// kembalikan `true` hanya bila Bos sendiri menyetujui di tempat
/// (CLI interaktif). Di HUD approver selalu `false`: rencana
/// berhenti, persetujuan memakai kotak persetujuan HUD yang sama.
pub fn execute_plan(
    engine: &Engine,
    plan: &Plan,
    approver: &mut dyn FnMut(&PendingInfo, &str) -> bool,
) -> Result<PlanReport, String> {
    let apps = engine.app_names();
    let validated = validate_plan(plan, &apps)?;
    if engine.is_stopped() {
        return Err(
            "SEMAR sedang berhenti darurat; rencana Mandor tidak dijalankan sampai reset".into(),
        );
    }
    let mut report = PlanReport {
        summary: plan.summary.clone(),
        steps: Vec::new(),
        pending: None,
        remaining: Vec::new(),
        halted_reason: None,
    };
    for (index, step) in validated.iter().enumerate() {
        if engine.is_stopped() {
            report.halted_reason = Some("berhenti darurat aktif".into());
            report.remaining = validated[index..]
                .iter()
                .map(|s| s.command.clone())
                .collect();
            break;
        }
        // Langkah AI selalu masuk sebagai teks: suara mutlak Bos
        // tidak pernah diwariskan ke rencana buatan AI.
        let outcome =
            engine.handle_command_source(&step.command, crate::voice::CommandSource::AiPlan);
        let mut message = outcome.message.clone();
        if let Some(pending) = outcome.pending.clone() {
            if approver(&pending, &step.command) {
                match engine.approve(&pending.hash) {
                    Ok(done) => {
                        message = format!("{message}\nDisetujui Bos, dijalankan: {done}");
                        report.steps.push(StepReport {
                            command: step.command.clone(),
                            classification: step.classification.clone(),
                            message,
                        });
                        continue;
                    }
                    Err(reason) => {
                        message = format!("{message}\nPersetujuan gagal: {reason}");
                        report.steps.push(StepReport {
                            command: step.command.clone(),
                            classification: step.classification.clone(),
                            message,
                        });
                        report.halted_reason = Some("persetujuan langkah berisiko gagal".into());
                        report.remaining = validated[index + 1..]
                            .iter()
                            .map(|s| s.command.clone())
                            .collect();
                        break;
                    }
                }
            }
            // Tidak disetujui di tempat: berhenti, persetujuan tetap
            // menunggu Bos (HUD) — jangan dibatalkan diam-diam.
            report.steps.push(StepReport {
                command: step.command.clone(),
                classification: step.classification.clone(),
                message,
            });
            report.pending = Some(pending);
            report.halted_reason =
                Some("langkah berisiko menunggu persetujuan Bos atas aksi persisnya".into());
            report.remaining = validated[index + 1..]
                .iter()
                .map(|s| s.command.clone())
                .collect();
            break;
        }
        let blocked = outcome.classification == "BLOCK";
        report.steps.push(StepReport {
            command: step.command.clone(),
            classification: step.classification.clone(),
            message,
        });
        if blocked {
            report.halted_reason = Some("langkah ditolak mesin saat dijalankan".into());
            report.remaining = validated[index + 1..]
                .iter()
                .map(|s| s.command.clone())
                .collect();
            break;
        }
    }
    engine.audit_mandor_plan(
        validated.len(),
        report.executed(),
        report.halted_reason.is_some(),
    );
    Ok(report)
}

/// Minta rencana ke Mandor dan validasi, TANPA menjalankan apa pun.
/// Inilah yang dilihat Bos sebelum memutuskan menjalankan rencana:
/// langkah persis + klasifikasinya, bukan hanya ringkasan AI.
pub fn preview_plan(
    engine: &Engine,
    planner: &dyn Planner,
    goal: &str,
) -> Result<(Plan, Vec<ValidatedStep>), String> {
    if engine.is_stopped() {
        return Err("SEMAR sedang berhenti darurat; Mandor tidak dipanggil sampai reset".into());
    }
    let request = PlanRequest::new(goal, &engine.app_names())?;
    let plan = planner.plan(&request)?;
    let validated = validate_plan(&plan, &engine.app_names())?;
    Ok((plan, validated))
}

/// Tampilan pratinjau rencana untuk Bos.
pub fn preview_display(plan: &Plan, validated: &[ValidatedStep]) -> String {
    let mut out = String::new();
    if !plan.summary.trim().is_empty() {
        out.push_str(&format!(
            "Usulan Mandor: {}\n",
            sanitize_display(plan.summary.trim())
        ));
    }
    out.push_str("Rencana persisnya (belum ada yang dijalankan):\n");
    for (index, step) in validated.iter().enumerate() {
        out.push_str(&format!(
            "{}. [{}] {}\n",
            index + 1,
            step.classification,
            sanitize_display(&step.action_display)
        ));
    }
    let risky = validated
        .iter()
        .filter(|s| s.classification == "BERISIKO")
        .count();
    out.push_str(&format!(
        "{risky} langkah berisiko akan berhenti satu-satu menunggu persetujuan Bos."
    ));
    out
}

/// Minta rencana ke Mandor lalu jalankan dengan gerbang yang sama.
pub fn ask_and_execute(
    engine: &Engine,
    planner: &dyn Planner,
    goal: &str,
    approver: &mut dyn FnMut(&PendingInfo, &str) -> bool,
) -> Result<PlanReport, String> {
    // Berhenti darurat: tujuan tidak boleh terkirim ke bridge sama
    // sekali, bukan hanya rencananya yang ditolak sesudahnya.
    let (plan, _validated) = preview_plan(engine, planner, goal)?;
    execute_plan(engine, &plan, approver)
}

/// IP loopback literal saja; dipakai validasi alamat bridge.
pub fn is_loopback_literal(ip: IpAddr) -> bool {
    ip.is_loopback()
}
