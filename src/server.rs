//! HUD lokal: server HTTP kecil di atas `std::net::TcpListener`.
//! Bind hanya 127.0.0.1 port acak, token sesi acak wajib untuk POST,
//! Host harus persis, Origin (bila ada) harus cocok.

use std::collections::VecDeque;
use std::io::{Read, Write};
use std::net::{Shutdown, TcpListener, TcpStream};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use crate::engine::Engine;
use crate::mandor::{execute_plan, preview_display, preview_plan, HttpPlanner, MandorConfig, Plan};
use crate::sha256::{constant_time_eq, random_hex};
use crate::voice::{spoken_summary, CommandSource};

const MAX_HEADER_BYTES: usize = 16 * 1024;
const MAX_BODY_BYTES: usize = 16 * 1024;

/// Pratinjau rencana yang menunggu keputusan Bos (sekali pakai).
struct StoredPreview {
    id: String,
    plan: Plan,
    expiry_unix: u64,
}

/// Sisa rencana yang berhenti di persetujuan langkah berisiko;
/// dilanjutkan hanya sesudah hash persetujuan itu disetujui Bos.
struct Continuation {
    pending_hash: String,
    summary: String,
    remaining: Vec<String>,
}

#[derive(Default)]
struct MandorState {
    preview: Option<StoredPreview>,
    continuation: Option<Continuation>,
}

pub struct Server {
    listener: TcpListener,
    port: u16,
    token: String,
    engine: Arc<Engine>,
    mandor: Option<Arc<HttpPlanner>>,
    mandor_state: Arc<Mutex<MandorState>>,
}

impl Server {
    pub fn bind(engine: Arc<Engine>) -> std::io::Result<Self> {
        Self::bind_with_mandor(engine, None)
    }

    /// Bind dengan Mandor terpasang (bridge lokal) atau tanpa.
    pub fn bind_with_mandor(
        engine: Arc<Engine>,
        mandor: Option<MandorConfig>,
    ) -> std::io::Result<Self> {
        let listener = TcpListener::bind(("127.0.0.1", 0))?;
        let port = listener.local_addr()?.port();
        Ok(Self {
            listener,
            port,
            token: random_hex(32),
            engine,
            mandor: mandor.map(|config| Arc::new(HttpPlanner::new(config))),
            mandor_state: Arc::default(),
        })
    }

    pub fn mandor_label(&self) -> Option<String> {
        self.mandor.as_ref().map(|m| m.endpoint_label())
    }

    pub fn port(&self) -> u16 {
        self.port
    }

    pub fn token(&self) -> &str {
        &self.token
    }

    /// URL HUD untuk dibuka pemilik mesin; token di fragment supaya
    /// tidak ikut terkirim ke server saat halaman dimuat.
    pub fn hud_url(&self) -> String {
        format!("http://127.0.0.1:{}/#token={}", self.port, self.token)
    }

    pub fn serve_forever(self) {
        // Batas koneksi serentak. Bila penuh, koneksi tertua diputus:
        // koneksi diam tidak boleh mengunci tombol Berhenti.
        const MAX_CONNECTIONS: usize = 32;
        let open: Arc<Mutex<VecDeque<(u64, TcpStream)>>> = Arc::default();
        for (id, stream) in (0u64..).zip(self.listener.incoming()) {
            let Ok(stream) = stream else {
                // accept gagal berulang (mis. EMFILE) tidak boleh
                // berputar membakar CPU.
                std::thread::sleep(std::time::Duration::from_millis(50));
                continue;
            };
            let Ok(handle) = stream.try_clone() else {
                continue;
            };
            {
                let mut list = open.lock().unwrap_or_else(|e| e.into_inner());
                if list.len() >= MAX_CONNECTIONS {
                    if let Some((_, oldest)) = list.pop_front() {
                        let _ = oldest.shutdown(Shutdown::Both);
                    }
                }
                list.push_back((id, handle));
            }
            let engine = Arc::clone(&self.engine);
            let mandor = self.mandor.clone();
            let mandor_state = Arc::clone(&self.mandor_state);
            let token = self.token.clone();
            let port = self.port;
            let open = Arc::clone(&open);
            std::thread::spawn(move || {
                let _ = handle_connection(
                    stream,
                    &engine,
                    mandor.as_deref(),
                    &mandor_state,
                    &token,
                    port,
                );
                open.lock()
                    .unwrap_or_else(|e| e.into_inner())
                    .retain(|(other, _)| *other != id);
            });
        }
    }
}

struct Request {
    method: String,
    path: String,
    headers: Vec<(String, String)>,
    body: Vec<u8>,
}

impl Request {
    fn header(&self, name: &str) -> Option<&str> {
        self.headers
            .iter()
            .find(|(n, _)| n.eq_ignore_ascii_case(name))
            .map(|(_, v)| v.as_str())
    }
}

fn read_request(stream: &mut TcpStream) -> Option<Request> {
    stream.set_read_timeout(Some(Duration::from_secs(5))).ok()?;
    let started = Instant::now();
    let mut buf: Vec<u8> = Vec::new();
    let mut chunk = [0u8; 4096];
    let header_end = loop {
        if let Some(pos) = find_subslice(&buf, b"\r\n\r\n") {
            break pos + 4;
        }
        if buf.len() > MAX_HEADER_BYTES || started.elapsed() > Duration::from_secs(10) {
            return None;
        }
        match stream.read(&mut chunk) {
            Ok(0) => return None,
            Ok(n) => buf.extend_from_slice(&chunk[..n]),
            Err(_) => return None,
        }
    };
    // Header harus UTF-8 valid; lossy replacement bisa menyamarkan
    // perbedaan tafsir antar-parser.
    let header_text = String::from_utf8(buf[..header_end].to_vec()).ok()?;
    let mut lines = header_text.split("\r\n");
    let request_line = lines.next()?;
    let mut parts = request_line.split(' ');
    let method = parts.next()?.to_string();
    let path = parts.next()?.to_string();
    let version = parts.next()?;
    if parts.next().is_some()
        || method.is_empty()
        || !method.chars().all(|c| c.is_ascii_uppercase())
        || !path.starts_with('/')
        || path.chars().any(|c| c.is_control() || c == ' ')
        || !matches!(version, "HTTP/1.0" | "HTTP/1.1")
    {
        return None;
    }
    let mut headers: Vec<(String, String)> = Vec::new();
    for line in lines {
        if line.is_empty() {
            continue;
        }
        // Tanpa obs-fold, tanpa baris tanpa titik dua, nama header
        // harus token HTTP yang ketat.
        if line.starts_with([' ', '\t']) || headers.len() >= 64 {
            return None;
        }
        let (name, value) = line.split_once(':')?;
        if name.is_empty()
            || !name
                .chars()
                .all(|c| c.is_ascii_alphanumeric() || "!#$%&'*+-.^_`|~".contains(c))
        {
            return None;
        }
        let value = value.trim();
        if value.chars().any(|c| c.is_control()) {
            return None;
        }
        // Header penentu framing/keamanan tidak boleh dobel, dan
        // Transfer-Encoding tidak didukung sama sekali.
        let lower = name.to_ascii_lowercase();
        if lower == "transfer-encoding" {
            return None;
        }
        if matches!(
            lower.as_str(),
            "host" | "content-length" | "content-type" | "origin" | "x-semar-token"
        ) && headers.iter().any(|(n, _)| n.eq_ignore_ascii_case(name))
        {
            return None;
        }
        headers.push((name.to_string(), value.to_string()));
    }
    let mut body: Vec<u8> = buf[header_end..].to_vec();
    let content_length: usize = match headers
        .iter()
        .find(|(n, _)| n.eq_ignore_ascii_case("content-length"))
    {
        Some((_, v)) => {
            if v.is_empty() || !v.chars().all(|c| c.is_ascii_digit()) {
                return None;
            }
            v.parse().ok()?
        }
        None => 0,
    };
    if content_length > MAX_BODY_BYTES {
        return Some(Request {
            method,
            path,
            headers,
            body: vec![0; MAX_BODY_BYTES + 1],
        });
    }
    while body.len() < content_length {
        if started.elapsed() > Duration::from_secs(10) {
            return None;
        }
        match stream.read(&mut chunk) {
            Ok(0) => break,
            Ok(n) => body.extend_from_slice(&chunk[..n]),
            Err(_) => break,
        }
    }
    if body.len() < content_length {
        return None;
    }
    body.truncate(content_length);
    Some(Request {
        method,
        path,
        headers,
        body,
    })
}

fn find_subslice(haystack: &[u8], needle: &[u8]) -> Option<usize> {
    haystack
        .windows(needle.len())
        .position(|window| window == needle)
}

fn respond(
    stream: &mut TcpStream,
    status: u16,
    content_type: &str,
    body: &str,
    csp: Option<&str>,
) -> std::io::Result<()> {
    let reason = match status {
        200 => "OK",
        400 => "Bad Request",
        401 => "Unauthorized",
        403 => "Forbidden",
        404 => "Not Found",
        405 => "Method Not Allowed",
        413 => "Payload Too Large",
        503 => "Service Unavailable",
        _ => "Error",
    };
    let csp_header = match csp {
        Some(value) => format!("Content-Security-Policy: {value}\r\n"),
        None => {
            "Content-Security-Policy: default-src 'none'; frame-ancestors 'none'\r\n".to_string()
        }
    };
    let head = format!(
        "HTTP/1.1 {status} {reason}\r\n\
         Content-Type: {content_type}\r\n\
         Content-Length: {}\r\n\
         Cache-Control: no-store\r\n\
         X-Content-Type-Options: nosniff\r\n\
         Referrer-Policy: no-referrer\r\n\
         Permissions-Policy: microphone=(self)\r\n\
         {csp_header}\
         Connection: close\r\n\r\n",
        body.len()
    );
    stream.write_all(head.as_bytes())?;
    stream.write_all(body.as_bytes())?;
    stream.flush()
}

pub fn escape_html(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    for c in text.chars() {
        match c {
            '&' => out.push_str("&amp;"),
            '<' => out.push_str("&lt;"),
            '>' => out.push_str("&gt;"),
            '"' => out.push_str("&quot;"),
            '\'' => out.push_str("&#39;"),
            _ => out.push(c),
        }
    }
    out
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
            c if (c as u32) < 0x20 || c == '\u{7f}' || crate::command::is_invisible_format(c) => {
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

/// Ambil field string dari objek JSON datar. Parser ketat: hanya objek
/// datar dengan nilai string, kunci dobel ditolak, dan kunci di dalam
/// nilai string tidak pernah tertukar dengan kunci sungguhan.
pub fn json_string_field(body: &str, field: &str) -> Option<String> {
    let mut parser = JsonParser {
        chars: body.chars().peekable(),
    };
    parser.skip_ws();
    if parser.next()? != '{' {
        return None;
    }
    let mut found: Option<String> = None;
    let mut seen: Vec<String> = Vec::new();
    parser.skip_ws();
    if parser.peek() == Some('}') {
        parser.next();
    } else {
        loop {
            parser.skip_ws();
            let key = parser.string()?;
            if seen.contains(&key) {
                return None; // kunci dobel apa pun
            }
            seen.push(key.clone());
            parser.skip_ws();
            if parser.next()? != ':' {
                return None;
            }
            parser.skip_ws();
            if key == field {
                found = Some(parser.string()?);
            } else {
                parser.skip_value(0)?;
            }
            parser.skip_ws();
            match parser.next()? {
                ',' => continue,
                '}' => break,
                _ => return None,
            }
        }
    }
    parser.skip_ws();
    if parser.next().is_some() {
        return None;
    }
    found
}

/// Angka JSON ketat: tanpa +1, .5, 1., NaN, inf.
fn parse_json_number(parser: &mut JsonParser<'_>) -> Option<f64> {
    parser.skip_ws();
    let mut tok = String::new();
    while let Some(c) = parser.peek() {
        if matches!(c, ',' | ']' | '}' | ' ' | '\t' | '\n' | '\r') {
            break;
        }
        tok.push(c);
        parser.next();
    }
    if tok.is_empty()
        || tok.starts_with('+')
        || tok.starts_with('.')
        || tok.ends_with('.')
        || (tok.len() > 1 && tok.starts_with('0') && tok.as_bytes()[1].is_ascii_digit())
        || (tok.len() > 2 && tok.starts_with("-0") && tok.as_bytes()[2].is_ascii_digit())
    {
        return None;
    }
    let v: f64 = tok.parse().ok()?;
    if v.is_finite() {
        Some(v)
    } else {
        None
    }
}

fn parse_number_vec(parser: &mut JsonParser<'_>, max_len: usize) -> Option<Vec<f64>> {
    parser.skip_ws();
    if parser.next()? != '[' {
        return None;
    }
    let mut out = Vec::new();
    parser.skip_ws();
    if parser.peek() == Some(']') {
        parser.next();
        return Some(out);
    }
    loop {
        if out.len() >= max_len {
            return None;
        }
        out.push(parse_json_number(parser)?);
        parser.skip_ws();
        match parser.next()? {
            ',' => continue,
            ']' => return Some(out),
            _ => return None,
        }
    }
}

/// Jelajahi objek JSON tingkat atas secara struktural: kunci di
/// dalam nilai string tidak pernah tertukar kunci sungguhan, kunci
/// dobel apa pun ditolak, sisa sesudah objek ditolak.
fn scan_object<T>(
    body: &str,
    field: &str,
    mut take: impl FnMut(&mut JsonParser<'_>) -> Option<T>,
) -> Option<T> {
    let mut parser = JsonParser {
        chars: body.chars().peekable(),
    };
    parser.skip_ws();
    if parser.next()? != '{' {
        return None;
    }
    let mut found: Option<T> = None;
    let mut seen: Vec<String> = Vec::new();
    parser.skip_ws();
    if parser.peek() == Some('}') {
        parser.next();
    } else {
        loop {
            parser.skip_ws();
            let key = parser.string()?;
            if seen.contains(&key) {
                return None;
            }
            seen.push(key.clone());
            parser.skip_ws();
            if parser.next()? != ':' {
                return None;
            }
            parser.skip_ws();
            if key == field {
                found = Some(take(&mut parser)?);
            } else {
                parser.skip_value(0)?;
            }
            parser.skip_ws();
            match parser.next()? {
                ',' => continue,
                '}' => break,
                _ => return None,
            }
        }
    }
    parser.skip_ws();
    if parser.next().is_some() {
        return None;
    }
    found
}

/// Ambil field larik angka datar, mis. "features":[0.1,...].
/// Ketat: hanya angka JSON sah, maks 64 nilai, kunci dobel ditolak.
pub fn json_number_array(body: &str, field: &str) -> Option<Vec<f64>> {
    scan_object(body, field, |parser| parse_number_vec(parser, 64))
}

/// Ambil field boolean, mis. "listening":true (spasi boleh).
pub fn json_bool_field(body: &str, field: &str) -> Option<bool> {
    scan_object(body, field, |parser| {
        parser.skip_ws();
        let mut tok = String::new();
        while let Some(c) = parser.peek() {
            if matches!(c, ',' | '}' | ' ' | '\t' | '\n' | '\r') {
                break;
            }
            tok.push(c);
            parser.next();
        }
        match tok.as_str() {
            "true" => Some(true),
            "false" => Some(false),
            _ => None,
        }
    })
}

/// Ambil "samples":[[...],[...]] untuk pendaftaran sidik suara.
pub fn json_samples(body: &str) -> Option<Vec<Vec<f64>>> {
    scan_object(body, "samples", |parser| {
        parser.skip_ws();
        if parser.next()? != '[' {
            return None;
        }
        let mut samples = Vec::new();
        parser.skip_ws();
        if parser.peek() == Some(']') {
            parser.next();
            return Some(samples);
        }
        loop {
            if samples.len() >= 8 {
                return None;
            }
            samples.push(parse_number_vec(parser, 64)?);
            parser.skip_ws();
            match parser.next()? {
                ',' => continue,
                ']' => return Some(samples),
                _ => return None,
            }
        }
    })
}

struct JsonParser<'a> {
    chars: std::iter::Peekable<std::str::Chars<'a>>,
}

impl JsonParser<'_> {
    fn next(&mut self) -> Option<char> {
        self.chars.next()
    }
    fn peek(&mut self) -> Option<char> {
        self.chars.peek().copied()
    }
    fn skip_ws(&mut self) {
        while matches!(self.peek(), Some(' ' | '\t' | '\n' | '\r')) {
            self.chars.next();
        }
    }
    fn string(&mut self) -> Option<String> {
        if self.next()? != '"' {
            return None;
        }
        let mut out = String::new();
        loop {
            match self.next()? {
                '"' => return Some(out),
                '\\' => match self.next()? {
                    '"' => out.push('"'),
                    '\\' => out.push('\\'),
                    '/' => out.push('/'),
                    'b' => out.push('\u{0008}'),
                    'f' => out.push('\u{000c}'),
                    'n' => out.push('\n'),
                    'r' => out.push('\r'),
                    't' => out.push('\t'),
                    'u' => {
                        let code = self.hex4()?;
                        if (0xD800..0xDC00).contains(&code) {
                            if self.next()? != '\\' || self.next()? != 'u' {
                                return None;
                            }
                            let low = self.hex4()?;
                            if !(0xDC00..0xE000).contains(&low) {
                                return None;
                            }
                            let combined = 0x10000 + ((code - 0xD800) << 10) + (low - 0xDC00);
                            out.push(char::from_u32(combined)?);
                        } else {
                            out.push(char::from_u32(code)?);
                        }
                    }
                    _ => return None,
                },
                c if (c as u32) < 0x20 => return None,
                c => out.push(c),
            }
        }
    }
    /// Lewati satu nilai JSON apa pun (untuk field lain), dengan
    /// batas kedalaman supaya body bersarang tidak menghabiskan stack.
    fn skip_value(&mut self, depth: usize) -> Option<()> {
        if depth > 16 {
            return None;
        }
        self.skip_ws();
        match self.peek()? {
            '"' => {
                self.string()?;
            }
            '{' => {
                self.next();
                self.skip_ws();
                if self.peek() == Some('}') {
                    self.next();
                    return Some(());
                }
                loop {
                    self.skip_ws();
                    self.string()?;
                    self.skip_ws();
                    if self.next()? != ':' {
                        return None;
                    }
                    self.skip_value(depth + 1)?;
                    self.skip_ws();
                    match self.next()? {
                        ',' => continue,
                        '}' => break,
                        _ => return None,
                    }
                }
            }
            '[' => {
                self.next();
                self.skip_ws();
                if self.peek() == Some(']') {
                    self.next();
                    return Some(());
                }
                loop {
                    self.skip_value(depth + 1)?;
                    self.skip_ws();
                    match self.next()? {
                        ',' => continue,
                        ']' => break,
                        _ => return None,
                    }
                }
            }
            _ => {
                // true/false/null/angka: token sampai pemisah.
                let mut token = String::new();
                while let Some(c) = self.peek() {
                    if matches!(c, ',' | '}' | ']' | ' ' | '\t' | '\n' | '\r') {
                        break;
                    }
                    token.push(c);
                    self.next();
                }
                let valid = matches!(token.as_str(), "true" | "false" | "null")
                    || (!token.starts_with('+')
                        && !token.starts_with('.')
                        && !token.ends_with('.')
                        && token.parse::<f64>().map(|v| v.is_finite()).unwrap_or(false));
                if !valid {
                    return None;
                }
            }
        }
        Some(())
    }
    fn hex4(&mut self) -> Option<u32> {
        let mut value = 0u32;
        for _ in 0..4 {
            value = value * 16 + self.next()?.to_digit(16)?;
        }
        Some(value)
    }
}

fn outcome_json(
    transcript: &str,
    classification: &str,
    message: &str,
    pending: Option<&crate::engine::PendingInfo>,
) -> String {
    outcome_json_speak(transcript, classification, message, pending, None)
}

/// Seperti `outcome_json`, ringkasan lisan bisa dipaksa generik.
/// Rencana Mandor memakainya: ringkasan/isi langkah AI tidak pernah
/// dibacakan keras-keras, speaker adalah kanal publik di ruangan.
fn outcome_json_speak(
    transcript: &str,
    classification: &str,
    message: &str,
    pending: Option<&crate::engine::PendingInfo>,
    speak_override: Option<&str>,
) -> String {
    // Ringkasan rencana AI tidak pernah dibacakan, termasuk saat
    // berhenti menunggu persetujuan: generik saja.
    let speak = match speak_override {
        Some(_) if pending.is_some() => {
            "Rencana Mandor berhenti menunggu persetujuan di layar, Bos.".to_string()
        }
        Some(text) => text.to_string(),
        None => spoken_summary(classification, message, pending.is_some()),
    };
    let pending_json = match pending {
        Some(p) => format!(
            "{{\"hash\":{},\"expiry_unix\":{},\"action\":{}}}",
            escape_json(&p.hash),
            p.expiry_unix,
            escape_json(&p.action_display)
        ),
        None => "null".to_string(),
    };
    format!(
        "{{\"transcript\":{},\"classification\":{},\"message\":{},\"speak\":{},\"pending\":{}}}",
        escape_json(transcript),
        escape_json(classification),
        escape_json(message),
        escape_json(&speak),
        pending_json
    )
}

/// Jalankan rencana; bila berhenti di langkah berisiko, simpan
/// sisanya untuk dilanjutkan sesudah Bos menyetujui hash itu.
fn run_plan_storing(
    engine: &Engine,
    mandor_state: &Mutex<MandorState>,
    plan: &Plan,
) -> Result<crate::mandor::PlanReport, String> {
    let report = execute_plan(engine, plan, &mut |_, _| false)?;
    let mut state = mandor_state.lock().unwrap_or_else(|e| e.into_inner());
    state.continuation = match (&report.pending, report.remaining.is_empty()) {
        _ if engine.is_stopped() => None,
        (Some(pending), false) => Some(Continuation {
            pending_hash: pending.hash.clone(),
            summary: plan.summary.clone(),
            remaining: report.remaining.clone(),
        }),
        _ => None,
    };
    Ok(report)
}

fn handle_connection(
    mut stream: TcpStream,
    engine: &Engine,
    mandor: Option<&HttpPlanner>,
    mandor_state: &Mutex<MandorState>,
    token: &str,
    port: u16,
) -> std::io::Result<()> {
    let request = match read_request(&mut stream) {
        Some(req) => req,
        None => {
            return respond(
                &mut stream,
                400,
                "application/json",
                "{\"error\":\"permintaan tidak valid\"}",
                None,
            )
        }
    };

    // Host harus persis alamat loopback kita (anti DNS-rebinding).
    let expected_host = format!("127.0.0.1:{port}");
    if request.header("host") != Some(expected_host.as_str()) {
        return respond(
            &mut stream,
            403,
            "application/json",
            "{\"error\":\"host tidak cocok\"}",
            None,
        );
    }
    // Origin, bila dikirim browser, harus persis asal HUD ini.
    if let Some(origin) = request.header("origin") {
        let expected_origin = format!("http://127.0.0.1:{port}");
        if origin != expected_origin {
            return respond(
                &mut stream,
                403,
                "application/json",
                "{\"error\":\"origin tidak cocok\"}",
                None,
            );
        }
    }

    let path_only = request.path.split('?').next().unwrap_or("/");

    if request.method == "GET" {
        if path_only == "/" {
            let nonce = random_hex(16);
            let csp = format!(
                "default-src 'none'; script-src 'nonce-{nonce}'; style-src 'nonce-{nonce}'; \
                 connect-src 'self'; base-uri 'none'; form-action 'self'; frame-ancestors 'none'"
            );
            let page = hud_page(&nonce);
            return respond(
                &mut stream,
                200,
                "text/html; charset=utf-8",
                &page,
                Some(&csp),
            );
        }
        return respond(
            &mut stream,
            404,
            "application/json",
            "{\"error\":\"tidak ditemukan\"}",
            None,
        );
    }

    if request.method != "POST" {
        return respond(
            &mut stream,
            405,
            "application/json",
            "{\"error\":\"metode tidak diizinkan\"}",
            None,
        );
    }

    // Semua POST wajib token sesi + JSON (pertahanan CSRF berlapis).
    let given_token = request.header("x-semar-token").unwrap_or("");
    if !constant_time_eq(given_token.as_bytes(), token.as_bytes()) {
        return respond(
            &mut stream,
            401,
            "application/json",
            "{\"error\":\"token sesi salah atau tidak ada\"}",
            None,
        );
    }
    let content_type = request.header("content-type").unwrap_or("");
    let content_type_ok = content_type == "application/json"
        || content_type
            .strip_prefix("application/json;")
            .map(|params| params.trim().starts_with("charset="))
            .unwrap_or(false);
    if !content_type_ok {
        return respond(
            &mut stream,
            400,
            "application/json",
            "{\"error\":\"content-type harus application/json\"}",
            None,
        );
    }
    if request.body.len() > MAX_BODY_BYTES {
        return respond(
            &mut stream,
            413,
            "application/json",
            "{\"error\":\"body terlalu besar\"}",
            None,
        );
    }
    let body = match String::from_utf8(request.body.clone()) {
        Ok(body) => body,
        Err(_) => {
            return respond(
                &mut stream,
                400,
                "application/json",
                "{\"error\":\"body harus UTF-8 valid\"}",
                None,
            )
        }
    };

    match path_only {
        "/command" => {
            let command = match json_string_field(&body, "command") {
                Some(c) => c,
                None => {
                    return respond(
                        &mut stream,
                        400,
                        "application/json",
                        "{\"error\":\"field command wajib ada\"}",
                        None,
                    )
                }
            };
            let source = match json_string_field(&body, "source") {
                None if scan_object(&body, "source", |parser| {
                    parser.skip_value(0).map(|_| true)
                })
                .is_some() =>
                {
                    return respond(
                        &mut stream,
                        400,
                        "application/json",
                        "{\"error\":\"source harus text atau voice\"}",
                        None,
                    )
                }
                None => CommandSource::Text,
                Some(value) => match CommandSource::parse(&value) {
                    Some(source) => source,
                    None => {
                        return respond(
                            &mut stream,
                            400,
                            "application/json",
                            "{\"error\":\"source harus text atau voice\"}",
                            None,
                        )
                    }
                },
            };
            let features = json_number_array(&body, "features");
            let outcome = engine.handle_command_features(&command, source, features.as_deref());
            let json = outcome_json(
                &outcome.transcript,
                &outcome.classification,
                &outcome.message,
                outcome.pending.as_ref(),
            );
            respond(&mut stream, 200, "application/json", &json, None)
        }
        "/mandor" => {
            // Tujuan bahasa bebas Bos -> rencana Mandor -> gerbang
            // yang sama. Langkah berisiko berhenti di kotak
            // persetujuan HUD; AI tidak menyetujui langkahnya sendiri.
            let goal = match json_string_field(&body, "goal") {
                Some(g) => g,
                None => {
                    return respond(
                        &mut stream,
                        400,
                        "application/json",
                        "{\"error\":\"field goal wajib ada\"}",
                        None,
                    )
                }
            };
            let Some(planner) = mandor else {
                let json = outcome_json(
                    &goal,
                    "BLOCK",
                    "Ditolak: Mandor belum dipasang. Jalankan serve dengan \
                     --mandor-url http://127.0.0.1:<port>/plan dan bridge Mandor berjalan.",
                    None,
                );
                return respond(&mut stream, 400, "application/json", &json, None);
            };
            // Fase pratinjau: belum ada yang dijalankan. Bos melihat
            // langkah persisnya dulu, lalu klik Jalankan rencana.
            match preview_plan(engine, planner, &goal) {
                Ok((plan, validated)) => {
                    let id = random_hex(16);
                    let display = preview_display(&plan, &validated);
                    if engine.is_stopped() {
                        let json =
                            outcome_json(&goal, "BLOCK", "Ditolak: berhenti darurat aktif.", None);
                        return respond(&mut stream, 400, "application/json", &json, None);
                    }
                    {
                        let mut state = mandor_state.lock().unwrap_or_else(|e| e.into_inner());
                        state.preview = Some(StoredPreview {
                            id: id.clone(),
                            plan,
                            expiry_unix: crate::engine::now_unix() + 300,
                        });
                        state.continuation = None;
                    }
                    let base = outcome_json_speak(
                        &goal,
                        "BERISIKO",
                        &display,
                        None,
                        Some("Rencana Mandor siap diperiksa di layar, Bos."),
                    );
                    let json = format!(
                        "{},\"plan_id\":{}}}",
                        base.trim_end_matches('}'),
                        escape_json(&id)
                    );
                    respond(&mut stream, 200, "application/json", &json, None)
                }
                Err(reason) => {
                    let json = outcome_json(&goal, "BLOCK", &format!("Ditolak: {reason}"), None);
                    respond(&mut stream, 400, "application/json", &json, None)
                }
            }
        }
        "/mandor/run" => {
            let plan_id = json_string_field(&body, "plan_id").unwrap_or_default();
            let stored = {
                let mut state = mandor_state.lock().unwrap_or_else(|e| e.into_inner());
                match state.preview.as_ref() {
                    Some(preview) if crate::engine::now_unix() > preview.expiry_unix => {
                        state.preview = None;
                        None
                    }
                    Some(preview)
                        if constant_time_eq(preview.id.as_bytes(), plan_id.as_bytes()) =>
                    {
                        state.preview.take().map(|preview| preview.plan)
                    }
                    _ => None,
                }
            };
            let Some(plan) = stored else {
                let json = outcome_json(
                    "",
                    "BLOCK",
                    "Ditolak: pratinjau rencana tidak ada/kedaluwarsa; minta Mandor lagi.",
                    None,
                );
                return respond(&mut stream, 400, "application/json", &json, None);
            };
            match run_plan_storing(engine, mandor_state, &plan) {
                Ok(report) => {
                    let classification = if report.pending.is_some() {
                        "BERISIKO"
                    } else if report.halted_reason.is_some() {
                        "BLOCK"
                    } else {
                        "SEPELE"
                    };
                    let json = outcome_json_speak(
                        "",
                        classification,
                        &report.display(),
                        report.pending.as_ref(),
                        Some("Rencana Mandor selesai dijalankan, Bos. Rinciannya di layar."),
                    );
                    respond(&mut stream, 200, "application/json", &json, None)
                }
                Err(reason) => {
                    let json = outcome_json("", "BLOCK", &format!("Ditolak: {reason}"), None);
                    respond(&mut stream, 400, "application/json", &json, None)
                }
            }
        }
        "/approve" => {
            let hash = json_string_field(&body, "hash").unwrap_or_default();
            match engine.approve(&hash) {
                Ok(message) => {
                    // Sisa rencana Mandor hanya lanjut bila hash yang
                    // disetujui persis hash titik berhentinya.
                    let continuation = {
                        let mut state = mandor_state.lock().unwrap_or_else(|e| e.into_inner());
                        if state
                            .continuation
                            .as_ref()
                            .map(|c| constant_time_eq(c.pending_hash.as_bytes(), hash.as_bytes()))
                            .unwrap_or(false)
                        {
                            state.continuation.take()
                        } else {
                            None
                        }
                    };
                    match continuation {
                        Some(c) => {
                            let plan = Plan {
                                summary: c.summary,
                                steps: c.remaining,
                            };
                            match run_plan_storing(engine, mandor_state, &plan) {
                                Ok(report) => {
                                    let classification = if report.pending.is_some() {
                                        "BERISIKO"
                                    } else if report.halted_reason.is_some() {
                                        "BLOCK"
                                    } else {
                                        "SEPELE"
                                    };
                                    let combined = format!("{message}\n{}", report.display());
                                    let json = outcome_json_speak(
                                        "",
                                        classification,
                                        &combined,
                                        report.pending.as_ref(),
                                        Some(
                                            "Rencana Mandor dilanjutkan, Bos. Rinciannya di layar.",
                                        ),
                                    );
                                    respond(&mut stream, 200, "application/json", &json, None)
                                }
                                Err(reason) => {
                                    let combined =
                                        format!("{message}\nSisa rencana Mandor ditolak: {reason}");
                                    let json = outcome_json("", "BLOCK", &combined, None);
                                    respond(&mut stream, 200, "application/json", &json, None)
                                }
                            }
                        }
                        None => {
                            let json = outcome_json("", "BERISIKO", &message, None);
                            respond(&mut stream, 200, "application/json", &json, None)
                        }
                    }
                }
                Err(reason) => {
                    let json = outcome_json("", "BLOCK", &format!("Ditolak: {reason}"), None);
                    respond(&mut stream, 403, "application/json", &json, None)
                }
            }
        }
        "/reject" => {
            let hash = json_string_field(&body, "hash").unwrap_or_default();
            {
                // Batalkan langkah = batalkan seluruh sisa rencana.
                let mut state = mandor_state.lock().unwrap_or_else(|e| e.into_inner());
                if state
                    .continuation
                    .as_ref()
                    .map(|c| constant_time_eq(c.pending_hash.as_bytes(), hash.as_bytes()))
                    .unwrap_or(false)
                {
                    state.continuation = None;
                }
            }
            let removed = engine.reject(&hash);
            let message = if removed {
                "Persetujuan dibatalkan; aksi tidak dijalankan."
            } else {
                "Tidak ada persetujuan menunggu dengan hash itu."
            };
            let json = outcome_json("", "BERISIKO", message, None);
            respond(&mut stream, 200, "application/json", &json, None)
        }
        "/stop" => {
            {
                let mut state = mandor_state.lock().unwrap_or_else(|e| e.into_inner());
                state.preview = None;
                state.continuation = None;
            }
            let revoked = engine.emergency_stop();
            let message = format!(
                "Berhenti darurat aktif. {revoked} persetujuan menunggu dicabut. Aksi baru diblokir sampai reset."
            );
            let json = outcome_json("berhenti", "SEPELE", &message, None);
            respond(&mut stream, 200, "application/json", &json, None)
        }
        "/reset" => {
            engine.reset();
            let json = outcome_json(
                "reset",
                "SEPELE",
                "SEMAR aktif lagi. Aksi berisiko tetap butuh persetujuan.",
                None,
            );
            respond(&mut stream, 200, "application/json", &json, None)
        }
        "/voiceprint/enroll" => {
            let samples = json_samples(&body).unwrap_or_default();
            match engine.enroll_voice(&samples) {
                Ok(count) => {
                    let json = outcome_json("", "SEPELE",
                        &format!("Sidik suara Bos terdaftar dari {count} contoh. Perintah suara kini hanya dari suara Bos."), None);
                    respond(&mut stream, 200, "application/json", &json, None)
                }
                Err(reason) => {
                    let json = outcome_json("", "BLOCK", &format!("Ditolak: {reason}"), None);
                    respond(&mut stream, 400, "application/json", &json, None)
                }
            }
        }
        "/voiceprint/clear" => match engine.clear_voice_profile() {
            Ok(()) => {
                let json = outcome_json(
                    "",
                    "SEPELE",
                    "Sidik suara dihapus. Perintah suara kembali tanpa pembeda suara.",
                    None,
                );
                respond(&mut stream, 200, "application/json", &json, None)
            }
            Err(reason) => {
                let json = outcome_json("", "BLOCK", &format!("Ditolak: {reason}"), None);
                respond(&mut stream, 400, "application/json", &json, None)
            }
        },
        "/tray" => {
            let listening = json_bool_field(&body, "listening").unwrap_or(false);
            let json = outcome_json("", "SEPELE", &engine.tray_status(listening), None);
            respond(&mut stream, 200, "application/json", &json, None)
        }
        _ => respond(
            &mut stream,
            404,
            "application/json",
            "{\"error\":\"tidak ditemukan\"}",
            None,
        ),
    }
}

/// Halaman HUD bertema wayang: gunungan digambar sebagai SVG orisinal
/// sederhana, tanpa sumber daya luar. Semua teks dinamis dimasukkan
/// lewat `textContent` di sisi browser, jadi tidak ada HTML mentah
/// dari perintah pengguna yang pernah dirender.
fn hud_page(nonce: &str) -> String {
    format!(
        r##"<!DOCTYPE html>
<html lang="id">
<head>
<meta charset="utf-8">
<meta name="viewport" content="width=device-width, initial-scale=1">
<title>SEMAR</title>
<style nonce="{nonce}">
  body {{ margin:0; font-family: Georgia, 'Times New Roman', serif;
         background:#1d130b; color:#f3e5c8; }}
  main {{ max-width:720px; margin:0 auto; padding:24px 16px 48px; }}
  header {{ text-align:center; }}
  h1 {{ letter-spacing:.35em; margin:8px 0 0; color:#e8b84b; }}
  .sub {{ color:#c9a86a; font-style:italic; margin-top:4px; }}
  .card {{ background:#2a1c10; border:1px solid #6b4a1f; border-radius:12px;
           padding:16px; margin-top:16px; }}
  label {{ display:block; margin-bottom:6px; color:#e8b84b; }}
  label.spaced {{ margin-top:14px; }}
  input[type=text], input[type=password] {{ width:100%; box-sizing:border-box; padding:10px;
    border-radius:8px; border:1px solid #6b4a1f; background:#160e07;
    color:#f3e5c8; font-size:16px; }}
  button {{ padding:10px 16px; border-radius:8px; border:1px solid #e8b84b;
    background:#3a2612; color:#f3e5c8; cursor:pointer; font-size:15px; }}
  button:hover {{ background:#4d3218; }}
  button.danger {{ border-color:#c0392b; background:#3d1410; }}
  .row {{ display:flex; gap:8px; flex-wrap:wrap; margin-top:10px; }}
  pre {{ white-space:pre-wrap; word-break:break-word; background:#160e07;
         border:1px solid #6b4a1f; border-radius:8px; padding:12px;
         min-height:60px; }}
  #approval {{ border-color:#e8b84b; display:none; }}
  button.listening {{ border-color:#c0392b; background:#5a1a12; }}
  #gunungan {{ transition: filter .25s ease, transform .25s ease; }}
  #gunungan.dengar {{ filter: drop-shadow(0 0 14px #e8b84b); transform: scale(1.06); }}
  #gunungan.berhenti {{ filter: grayscale(1) drop-shadow(0 0 10px #c0392b); }}
  #ptt {{ touch-action:none; user-select:none; -webkit-user-select:none; }}
  #ptt.listening {{ border-color:#c0392b; background:#5a1a12; }}
  #visual-state {{ color:#e8b84b; font-style:italic; }}
  .check {{ display:flex; gap:8px; align-items:center; margin-top:10px;
    color:#f3e5c8; font-size:15px; }}
  .check input {{ width:18px; height:18px; }}
  .hint {{ color:#c9a86a; font-size:14px; }}
  code {{ color:#ffd97a; }}
</style>
</head>
<body>
<main>
  <header>
    <svg id="gunungan" class="idle" width="90" height="120" viewBox="0 0 90 120" role="img" aria-label="Gunungan">
      <path d="M45 4 C62 26 76 44 76 70 C76 94 62 108 45 116 C28 108 14 94 14 70 C14 44 28 26 45 4 Z"
            fill="none" stroke="#e8b84b" stroke-width="3"/>
      <path d="M45 20 C56 36 64 50 64 68 C64 86 55 96 45 102 C35 96 26 86 26 68 C26 50 34 36 45 20 Z"
            fill="none" stroke="#c9a86a" stroke-width="2"/>
      <circle cx="45" cy="52" r="9" fill="none" stroke="#e8b84b" stroke-width="2"/>
      <path d="M45 70 L45 96 M32 84 L58 84" stroke="#c9a86a" stroke-width="2"/>
      <circle cx="45" cy="52" r="3" fill="#e8b84b"/>
    </svg>
    <h1>SEMAR</h1>
    <p class="sub">Punakawan penjaga komputer: yang sepele langsung jalan,
    yang berisiko minta izin dulu.</p>
    <p id="visual-state">Semar diam, siap mendengar.</p>
    <p class="hint" id="tray-status"></p>
  </header>

  <section class="card">
    <label for="token">Token sesi</label>
    <input type="password" id="token" autocomplete="off" placeholder="terisi otomatis dari tautan HUD">
    <label for="command" class="spaced">Perintah</label>
    <input type="text" id="command" autocomplete="off"
      placeholder="contoh: status / daftar file / buat file catatan.txt halo">
    <div class="row">
      <button id="send" type="button">Kirim perintah</button>
      <button id="stop" type="button" class="danger">Berhenti darurat</button>
      <button id="reset" type="button">Reset</button>
    </div>
    <p class="hint">Sepele tanpa izin: <code>status</code>, <code>daftar file</code>,
    <code>baca &lt;path&gt;</code>, <code>notifikasi &lt;teks&gt;</code>,
    <code>buka &lt;aplikasi-izin&gt;</code>, <code>berhenti</code>.
    Berisiko wajib persetujuan: <code>buat file &lt;path&gt; &lt;isi&gt;</code>,
    <code>buka https://...</code> (publik saja), <code>reset</code>,
    <code>ketik &lt;teks&gt;</code>, <code>tekan &lt;tombol&gt;</code>,
    <code>klik [x y]</code>, <code>tutup &lt;aplikasi&gt;</code>.
    Desktop sepele: <code>kursor &lt;x&gt; &lt;y&gt;</code>, <code>gulir atas/bawah</code>,
    <code>fokus &lt;aplikasi&gt;</code>, <code>volume naik/turun/bisu</code>,
    <code>pengaturan [wifi/suara/tampilan/...]</code>,
    <code>daftar jendela</code>, <code>jendela aktif</code>,
    <code>daftar elemen</code>, <code>volume status</code>.
    Elemen berisiko: <code>aktifkan tombol &lt;nama&gt;</code>,
    <code>ketik di kolom &lt;nama&gt; &lt;teks&gt;</code>,
    <code>tangkap layar &lt;path.png&gt;</code> (sandbox saja).
    Nama elemen berbahaya (hapus/bayar/sandi/kirim/...) selalu ditolak.
    Shell, hapus, kata sandi, uang, dan URL lokal/privat selalu ditolak.</p>
  </section>


  <section class="card">
    <label>Suara</label>
    <div class="row">
      <button id="mic" type="button">Bicara ke SEMAR</button>
      <button id="ptt" type="button">Tahan untuk bicara</button>
      <button id="hush" type="button">Diamkan suara SEMAR</button>
    </div>
    <div class="row">
      <button id="enroll" type="button">Daftarkan suara Bos</button>
      <button id="enroll-clear" type="button">Hapus sidik suara</button>
    </div>
    <p class="hint">Sidik suara: klik Daftarkan, lalu ucapkan
    &ldquo;Semar, ini Bos&rdquo; tiga kali. Sesudah terdaftar, perintah
    suara hanya diterima dari suara yang cocok; teks tetap jalan.
    Panggil &ldquo;Semar&rdquo; saja untuk membuka jendela perintah 8 detik.</p>
    <label class="check"><input type="checkbox" id="speak-toggle" checked>
      SEMAR menjawab bersuara (Bahasa Indonesia)</label>
    <label class="check"><input type="checkbox" id="wake-toggle">
      Dengar terus: ucapkan &ldquo;Semar, &hellip;&rdquo; untuk memerintah</label>
    <p class="hint" id="voice-status">Mikrofon belum dipakai. Klik
    &ldquo;Bicara ke SEMAR&rdquo;, izinkan mikrofon, lalu ucapkan perintah,
    contoh: &ldquo;Semar, status&rdquo; atau &ldquo;daftar file&rdquo;.
    Suara Bos mutlak: hal sepele langsung jalan, aksi berisiko yang
    diucapkan langsung dijalankan, dan &ldquo;setujui&rdquo; menyetujui
    aksi yang menunggu. Shell, hapus, kata sandi, dan uang tetap ditolak.</p>
    <p class="hint" id="voice-privacy"></p>
  </section>

  <section class="card">
    <label for="goal">Tujuan untuk Mandor</label>
    <input type="text" id="goal" autocomplete="off"
      placeholder="contoh: siapkan catatan rapat dan buka firefox">
    <div class="row">
      <button id="ask-mandor" type="button">Minta rencana Mandor</button>
      <button id="run-mandor" type="button" style="display:none">Jalankan rencana ini</button>
    </div>
    <p class="hint">Tujuan dikirim ke AI lewat bridge Mandor lokal di mesin
    ini — jangan tulis kata sandi/rahasia sebagai tujuan. Mandor menyusun
    rencana dulu untuk Bos periksa; sesudah Bos klik Jalankan, yang sepele
    jalan dan yang berisiko berhenti satu-satu menunggu persetujuan Bos
    atas aksi persisnya. Mandor tidak bisa menyetujui rencananya sendiri.</p>
  </section>

  <section class="card" id="approval">
    <label>Persetujuan aksi berisiko</label>
    <pre id="approval-action"></pre>
    <p class="hint" id="approval-expiry"></p>
    <div class="row">
      <button id="approve" type="button">Setujui dan jalankan sekali</button>
      <button id="reject" type="button" class="danger">Batalkan</button>
    </div>
  </section>

  <section class="card">
    <label>Hasil</label>
    <pre id="output">Siap.</pre>
  </section>
</main>
<script nonce="{nonce}">
"use strict";
var tokenInput = document.getElementById('token');
var commandInput = document.getElementById('command');
var output = document.getElementById('output');
var approvalBox = document.getElementById('approval');
var approvalAction = document.getElementById('approval-action');
var approvalExpiry = document.getElementById('approval-expiry');
var pendingHash = null;
var sendTimer = null;
var stopEpoch = 0;
function cancelDelayed() {{
  if (sendTimer !== null) {{ clearTimeout(sendTimer); sendTimer = null; return true; }}
  return false;
}}

if (location.hash.indexOf('#token=') === 0) {{
  try {{ tokenInput.value = decodeURIComponent(location.hash.slice(7)); }} catch (e) {{}}
  history.replaceState(null, '', location.pathname);
}}

function show(text) {{ output.textContent = text; }}

function post(path, payload) {{
  return fetch(path, {{
    method: 'POST',
    headers: {{
      'Content-Type': 'application/json',
      'X-Semar-Token': tokenInput.value.trim()
    }},
    body: JSON.stringify(payload)
  }}).then(function (res) {{ return res.json(); }});
}}

function render(data) {{
  var lines = [];
  if (data.transcript) lines.push('Perintah persis: ' + data.transcript);
  if (data.classification) lines.push('Klasifikasi: ' + data.classification);
  if (data.message) lines.push(data.message);
  if (data.error) lines.push('Galat: ' + data.error);
  show(lines.join('\n'));
  if (data.speak) speakAloud(data.speak);
  if (data.pending) {{
    pendingHash = data.pending.hash;
    approvalBox.dataset.hash = data.pending.hash;
    approvalAction.textContent = data.pending.action;
    approvalExpiry.textContent = 'Persetujuan sekali pakai, kedaluwarsa pada unix ' +
      data.pending.expiry_unix + '. Hash: ' + data.pending.hash;
    approvalBox.style.display = 'block';
  }} else if (!data.transcript || data.transcript === 'berhenti' ||
      data.transcript === 'reset' ||
      /^(Selesai|Ditolak|Dijalankan|Persetujuan dibatalkan|Tidak ada persetujuan)/.test(data.message || '')) {{
    pendingHash = null;
    approvalBox.style.display = 'none';
  }}
  // Respons lain (mis. status) tidak menyembunyikan kotak
  // persetujuan yang masih hidup.
}}

function fail(err) {{ show('Gagal menghubungi SEMAR: ' + err); }}

document.getElementById('send').addEventListener('click', function () {{
  cancelDelayed();
  post('/command', {{ command: commandInput.value }}).then(render).catch(fail);
}});
commandInput.addEventListener('keydown', function (ev) {{
  if (ev.key === 'Enter') document.getElementById('send').click();
}});
var goalInput = document.getElementById('goal');
var runMandorButton = document.getElementById('run-mandor');
var planId = null;
document.getElementById('ask-mandor').addEventListener('click', function () {{
  cancelDelayed();
  planId = null;
  runMandorButton.style.display = 'none';
  show('Mandor menyusun rencana…');
  post('/mandor', {{ goal: goalInput.value }}).then(function (data) {{
    render(data);
    if (data.plan_id) {{
      planId = data.plan_id;
      runMandorButton.style.display = '';
    }}
  }}).catch(fail);
}});
runMandorButton.addEventListener('click', function () {{
  if (!planId) return;
  var id = planId;
  planId = null;
  runMandorButton.style.display = 'none';
  post('/mandor/run', {{ plan_id: id }}).then(render).catch(fail);
}});
goalInput.addEventListener('keydown', function (ev) {{
  if (ev.key === 'Enter') document.getElementById('ask-mandor').click();
}});
document.getElementById('approve').addEventListener('click', function () {{
  if (!pendingHash) return;
  var hash = pendingHash;
  function send() {{ post('/approve', {{ hash: hash }}).then(render).catch(fail); }}
  // Ketik/tekan/klik: beri waktu pindah dari HUD ke jendela tujuan.
  if (/^(ketik |tekan |klik |aktifkan tombol |tangkap layar )/.test(approvalAction.textContent)) {{
    pendingHash = null;
    show('Pindah ke jendela tujuan. Dijalankan dalam 5 detik.');
    cancelDelayed();
    sendTimer = setTimeout(function () {{ sendTimer = null; send(); }}, 5000);
  }} else {{
    send();
  }}
}});
document.getElementById('reject').addEventListener('click', function () {{
  cancelDelayed();
  var hash = pendingHash || approvalBox.dataset.hash;
  if (!hash) return;
  post('/reject', {{ hash: hash }}).then(render).catch(fail);
}});
document.getElementById('stop').addEventListener('click', function () {{
  cancelDelayed();
  voiceWanted = false;
  if ('speechSynthesis' in window) window.speechSynthesis.cancel();
  speaking = false;
  stopEpoch++;
  if (recognition) {{ try {{ recognition.abort(); }} catch (e) {{}} }}
  pttHeld = false; pttWanted = false;
  if (typeof stopListening === 'function') stopListening();
  setVisual('berhenti');
  post('/stop', {{}}).then(render).catch(fail);
}});
document.getElementById('reset').addEventListener('click', function () {{
  cancelDelayed();
  setVisual('idle');
  post('/reset', {{}}).then(render).catch(fail);
}});

// ---- Suara: Bos memerintah, SEMAR menjawab. Suara Bos mutlak:
// aksi berisiko yang diucapkan langsung jalan.
var micBtn = document.getElementById('mic');
var pttBtn = document.getElementById('ptt');
var gunungan = document.getElementById('gunungan');
var visualState = document.getElementById('visual-state');
var pttHeld = false;
var pttWanted = false;
var voiceWanted = false;

// Keadaan visual wayang: idle (diam), dengar (mendengar),
// berhenti (berhenti darurat). Gunungan menyala saat mendengar
// dan memucat merah saat berhenti.
function setVisual(state) {{
  gunungan.className.baseVal = state;
  document.title = state === 'dengar' ? 'SEMAR ● Mendengar' :
    state === 'berhenti' ? 'SEMAR ■ Berhenti' : 'SEMAR';
  refreshTray();
  visualState.textContent =
    state === 'dengar' ? 'Semar mendengar…' :
    state === 'berhenti' ? 'Semar berhenti darurat. Tekan Reset untuk aktif lagi.' :
    'Semar diam, siap mendengar.';
}}
var hushBtn = document.getElementById('hush');
var speakToggle = document.getElementById('speak-toggle');
var wakeToggle = document.getElementById('wake-toggle');
var voiceStatus = document.getElementById('voice-status');
var voicePrivacy = document.getElementById('voice-privacy');
var RecognitionCtor = window.SpeechRecognition || window.webkitSpeechRecognition;
var recognition = null;
var listening = false;
var wakeMode = false;
var cloudConfirmed = false;
var localMode = false;
var speaking = false;

function setVoiceStatus(text) {{ voiceStatus.textContent = text; }}

function pickIndonesianVoice() {{
  if (!('speechSynthesis' in window)) return null;
  var voices = window.speechSynthesis.getVoices();
  var idVoices = voices.filter(function (v) {{
    return v.lang && v.lang.toLowerCase().indexOf('id') === 0;
  }});
  for (var i = 0; i < idVoices.length; i++) {{
    if (idVoices[i].localService) return idVoices[i];
  }}
  return idVoices[0] || null;
}}

function speakAloud(text) {{
  if (!speakToggle.checked || !text || !('speechSynthesis' in window)) return;
  window.speechSynthesis.cancel();
  var chunks = (text.match(/[^.!?]+[.!?]?/g) || [text]).filter(function (c) {{ return c.trim(); }});
  var voice = pickIndonesianVoice();
  speaking = true;
  if (recognition && listening) {{ try {{ recognition.stop(); }} catch (e) {{}} }}
  var done = 0;
  chunks.forEach(function (chunk) {{
    var trimmed = chunk.trim();
    if (!trimmed) return;
    var utter = new SpeechSynthesisUtterance(trimmed.slice(0, 180));
    utter.lang = 'id-ID';
    utter.rate = 0.98;
    utter.pitch = 0.9;
    if (voice) utter.voice = voice;
    utter.onend = utter.onerror = function () {{
      done++;
      if (done >= chunks.length) {{
        speaking = false;
        if (wakeMode) startListening(true);
      }}
    }};
    window.speechSynthesis.speak(utter);
  }});
  if (!chunks.length) speaking = false;
}}
if ('speechSynthesis' in window) {{
  window.speechSynthesis.onvoiceschanged = function () {{ pickIndonesianVoice(); }};
}}
hushBtn.addEventListener('click', function () {{
  if ('speechSynthesis' in window) window.speechSynthesis.cancel();
  speaking = false;
  setVoiceStatus('Suara SEMAR didiamkan.');
}});

function voiceErrorText(code) {{
  if (code === 'not-allowed' || code === 'service-not-allowed')
    return 'Mikrofon diblokir browser. Izinkan mikrofon untuk 127.0.0.1 ini, lalu coba lagi.';
  if (code === 'audio-capture') return 'Tidak ada mikrofon yang terdeteksi.';
  if (code === 'network')
    return 'Pengenalan suara cloud butuh internet dan sedang tidak terjangkau. Perintah teks tetap jalan.';
  if (code === 'no-speech') return 'Tidak terdengar perintah. Klik Bicara lalu ucapkan perintahnya.';
  if (code === 'language-not-supported')
    return 'Bahasa Indonesia tidak didukung pengenalan suara browser ini. Coba Chrome/Edge terbaru.';
  return 'Pengenalan suara gagal (' + code + '). Perintah teks tetap jalan.';
}}

// Ciri suara: pita spektral kasar dari WebAudio, hanya selama
// mikrofon aktif. Yang dikirim vektor 16 angka, bukan audio.
var featCtx = null, featAnalyser = null, featStream = null, featTimer = null;
var featRing = [], featGen = 0, featPending = false;
var enrollSamples = null;
var wakeArmedUntil = 0;
function startFeatures() {{
  if (featTimer || featPending || !navigator.mediaDevices || !navigator.mediaDevices.getUserMedia) return;
  featPending = true;
  var gen = ++featGen;
  featRing = [];
  navigator.mediaDevices.getUserMedia({{ audio: {{
    echoCancellation: false, noiseSuppression: false, autoGainControl: false
  }} }}).then(function (stream) {{
    // Stop/lepas tombol sebelum izin keluar: jangan biarkan mik terbuka.
    if (gen !== featGen) {{ stream.getTracks().forEach(function (t) {{ t.stop(); }}); return; }}
    featPending = false;
    featStream = stream;
    featCtx = new (window.AudioContext || window.webkitAudioContext)();
    var src = featCtx.createMediaStreamSource(stream);
    featAnalyser = featCtx.createAnalyser();
    featAnalyser.fftSize = 2048;
    src.connect(featAnalyser);
    var bins = new Float32Array(featAnalyser.frequencyBinCount);
    featTimer = setInterval(function () {{
      if (!featAnalyser) return;
      featAnalyser.getFloatFrequencyData(bins);
      var sr = featCtx.sampleRate, total = 0, frame = [];
      for (var b = 0; b < 16; b++) {{
        var lo = 80 * Math.pow(100, b / 16), hi = 80 * Math.pow(100, (b + 1) / 16);
        var i0 = Math.max(1, Math.floor(lo * featAnalyser.fftSize / sr));
        var i1 = Math.min(bins.length - 1, Math.ceil(hi * featAnalyser.fftSize / sr));
        var sum = 0, n = 0;
        for (var i = i0; i <= i1; i++) {{ sum += Math.pow(10, bins[i] / 20); n++; }}
        var v = n ? sum / n : 0;
        frame.push(v); total += v;
      }}
      var now = Date.now();
      if (total > 0.001) featRing.push({{ t: now, v: frame }});
      while (featRing.length && now - featRing[0].t > 4000) featRing.shift();
    }}, 50);
  }}).catch(function () {{
    /* tanpa ciri: server menolak bila profil ada */
    if (gen === featGen) featPending = false;
  }});
}}
function takeFeatures() {{
  var ring = featRing;
  featRing = [];
  if (ring.length < 3 || Date.now() - ring[ring.length - 1].t > 5000) return null;
  var sum = new Array(16).fill(0);
  ring.forEach(function (f) {{ for (var b = 0; b < 16; b++) sum[b] += f.v[b]; }});
  return sum.map(function (v) {{ return Math.log(1 + v / ring.length * 1000); }});
}}
function stopFeatures() {{
  featGen++;
  featPending = false;
  if (featTimer) {{ clearInterval(featTimer); featTimer = null; }}
  if (featStream) {{ featStream.getTracks().forEach(function (t) {{ t.stop(); }}); featStream = null; }}
  if (featCtx) {{ featCtx.close().catch(function () {{}}); featCtx = null; }}
  featAnalyser = null;
}}
function refreshTray() {{
  var el = document.getElementById('tray-status');
  if (!el || !tokenInput.value) return;
  post('/tray', {{ listening: !!listening }}).then(function (d) {{
    el.textContent = d.message || '';
  }}).catch(function () {{}});
}}
// Sama dengan server: kata sopan di depan tidak menghalangi berhenti.
function isUrgent(text) {{
  var polite = ['tolong','ayo','cepat','eh','hei','hey','hai','woi','sudah','udah','please','semar'];
  var words = text.toLowerCase().split(/[ ,.!?]+/).filter(function (w) {{
    return w && polite.indexOf(w) < 0;
  }});
  return words[0] === 'berhenti' || words[0] === 'stop' || words[0] === 'setop';
}}
function sendVoiceCommand(transcript) {{
  cancelDelayed();
  commandInput.value = transcript;
  var features = takeFeatures();
  if (enrollSamples !== null && !isUrgent(transcript)) {{
    if (features) enrollSamples.push(features);
    if (enrollSamples.length >= 3) {{
      var samples = enrollSamples; enrollSamples = null;
      post('/voiceprint/enroll', {{ samples: samples }}).then(render).catch(fail);
      setVoiceStatus('Contoh suara terkirim, mendaftarkan sidik suara Bos.');
    }} else {{
      setVoiceStatus('Contoh ' + enrollSamples.length + ' dari 3. Ucapkan lagi: "Semar, ini Bos".');
    }}
    return;
  }}
  setVoiceStatus('Terdengar: "' + transcript + '" — dikirim ke SEMAR.');
  var payload = {{ command: transcript, source: 'voice' }};
  if (features) payload.features = features;
  post('/command', payload).then(render).catch(fail);
}}

function buildRecognition() {{
  var rec = new RecognitionCtor();
  rec.lang = 'id-ID';
  rec.interimResults = true;
  rec.continuous = wakeMode;
  rec.maxAlternatives = 1;
  if (localMode && 'processLocally' in rec) rec.processLocally = true;
  var born = stopEpoch;
  rec.onresult = function (ev) {{
    if (born !== stopEpoch) return; // hasil sesudah Stop dibuang
    var interim = '';
    for (var i = ev.resultIndex; i < ev.results.length; i++) {{
      var result = ev.results[i];
      var text = result[0].transcript.trim();
      // Saat SEMAR bicara hanya "berhenti" yang lolos (bukan gemanya sendiri).
      if (speaking && !(result.isFinal && isUrgent(text) && !/^berhenti darurat aktif/i.test(text))) {{
        takeFeatures();
        continue;
      }}
      if (result.isFinal) {{
        // Berhenti darurat tidak butuh panggilan "Semar".
        var urgent = isUrgent(text);
        var wakeOnly = /^(hei |hai |halo |hey |ok |oke )?semar[.!?]?$/i.test(text);
        if (wakeMode && wakeOnly) {{
          wakeArmedUntil = Date.now() + 8000;
          takeFeatures();
          setVoiceStatus('Ya, Bos. Ucapkan perintahnya (8 detik).');
          continue;
        }}
        if (wakeMode && !urgent && Date.now() > wakeArmedUntil &&
            !/^(hei |hai |halo |hey |ok |oke )?semar\b/i.test(text)) {{
          takeFeatures(); // ucapan diabaikan tidak boleh menempel ke berikutnya
          setVoiceStatus('Mendengarkan… panggil "Semar, …" untuk memerintah.');
          continue;
        }}
        wakeArmedUntil = 0;
        sendVoiceCommand(text);
      }} else {{
        interim += text;
      }}
    }}
    if (interim) {{
      setVoiceStatus('Mendengar: "' + interim + '"');
    }}
  }};
  rec.onerror = function (ev) {{
    if (ev.error === 'aborted') return;
    setVoiceStatus(voiceErrorText(ev.error));
    if (ev.error === 'not-allowed' || ev.error === 'audio-capture') {{
      wakeMode = false;
      wakeToggle.checked = false;
    }}
  }};
  rec.onend = function () {{
    listening = false;
    if (!wakeMode) setVisual('idle');
    if (!wakeMode && !pttHeld && recognition === rec) stopFeatures();
    micBtn.classList.remove('listening');
    micBtn.textContent = 'Bicara ke SEMAR';
    if (wakeMode && !speaking) {{
      setTimeout(function () {{ if (wakeMode) startListening(true); }}, 400);
    }}
  }};
  return rec;
}}

function startListening(fromWake) {{
  if (!RecognitionCtor) return;
  if (listening) return;
  if (!fromWake && 'speechSynthesis' in window) {{
    window.speechSynthesis.cancel();
    speaking = false;
  }}
  recognition = buildRecognition();
  try {{
    recognition.start();
    startFeatures();
    listening = true;
    setVisual('dengar');
    micBtn.classList.add('listening');
    micBtn.textContent = wakeMode ? 'Mendengarkan… (klik untuk berhenti)' : 'Mendengar… klik untuk berhenti';
    setVoiceStatus(wakeMode
      ? 'Mendengarkan terus. Ucapkan "Semar, status" atau perintah lain.'
      : 'Mendengar… ucapkan perintahnya, Bos.');
  }} catch (e) {{
    setVoiceStatus('Mikrofon belum bisa dimulai: ' + e);
  }}
}}

function stopListening() {{
  stopFeatures();
  voiceWanted = false;
  pttHeld = false;
  pttBtn.classList.remove('listening');
  setVisual('idle');
  wakeMode = false;
  wakeToggle.checked = false;
  if (recognition && listening) {{ try {{ recognition.stop(); }} catch (e) {{}} }}
  listening = false;
  micBtn.classList.remove('listening');
  micBtn.textContent = 'Bicara ke SEMAR';
  setVoiceStatus('Mikrofon berhenti.');
}}

// Coba mode lokal (on-device) dulu; mode cloud tidak pernah diam-diam.
function prepareVoice(callback) {{
  var born = stopEpoch;
  var run = callback;
  var guarded = function () {{
    // Berhenti darurat / toggle mati selama persiapan async:
    // mikrofon tidak boleh terbuka sesudahnya.
    if (born !== stopEpoch || !voiceWanted) return;
    run();
  }};
  callback = guarded;
  if (localMode || cloudConfirmed) {{ callback(); return; }}
  var standard = window.SpeechRecognition;
  if (standard && standard.available) {{
    standard.available({{ langs: ['id-ID'], processLocally: true }}).then(function (state) {{
      if (state === 'available') {{
        localMode = true;
        voicePrivacy.textContent = 'Mode suara lokal aktif: audio diproses di perangkat ini.';
        callback();
      }} else if (state === 'downloadable' || state === 'downloading') {{
        setVoiceStatus('Mengunduh paket bahasa Indonesia untuk mode suara lokal…');
        standard.install({{ langs: ['id-ID'], processLocally: true }}).then(function (ok) {{
          if (ok) {{
            localMode = true;
            voicePrivacy.textContent = 'Mode suara lokal aktif: audio diproses di perangkat ini.';
            callback();
          }} else {{
            askCloud(callback);
          }}
        }}).catch(function () {{ askCloud(callback); }});
      }} else {{
        askCloud(callback);
      }}
    }}).catch(function () {{ askCloud(callback); }});
  }} else {{
    askCloud(callback);
  }}
}}

function askCloud(callback) {{
  if (cloudConfirmed) {{ callback(); return; }}
  voicePrivacy.textContent = 'Mode lokal tidak tersedia di browser ini. Mode cloud mengirim audio ke layanan browser (Google di Chrome, Microsoft di Edge). Klik tombol bicara sekali lagi bila setuju.';
  setVoiceStatus('Klik "Bicara ke SEMAR" sekali lagi untuk memakai mode cloud, atau tetap pakai perintah teks.');
  micBtn.onclick = function () {{
    cloudConfirmed = true;
    micBtn.onclick = null;
    voicePrivacy.textContent = 'Mode cloud aktif: audio dikirim ke layanan pengenalan suara browser.';
    callback();
  }};
}}

if (!RecognitionCtor) {{
  micBtn.disabled = true;
  pttBtn.disabled = true;
  wakeToggle.disabled = true;
  setVoiceStatus('Browser ini tidak mendukung pengenalan suara. Buka HUD ini di Chrome atau Edge terbaru untuk bicara ke SEMAR; perintah teks tetap jalan.');
}} else {{
  document.getElementById('enroll').addEventListener('click', function () {{
  enrollSamples = [];
  setVoiceStatus('Daftarkan suara: ucapkan "Semar, ini Bos" tiga kali.');
  if (!listening) micBtn.click();
}});
document.getElementById('enroll-clear').addEventListener('click', function () {{
  enrollSamples = null;
  post('/voiceprint/clear', {{}}).then(render).catch(fail);
}});
micBtn.addEventListener('click', function () {{
    if (micBtn.onclick) return; // klik konfirmasi cloud ditangani askCloud
    if (listening) {{ stopListening(); return; }}
    voiceWanted = true;
    prepareVoice(function () {{ startListening(false); }});
  }});
  // Tahan-untuk-bicara: tekan mulai mendengar, lepas berhenti.
  // Debounce sederhana: lepas <50 ms sesudah tekan diabaikan
  // sebagai pantulan, tekan ulang <150 ms sesudah lepas juga.
  var pttDownAt = 0;
  var pttUpAt = 0;
  pttBtn.addEventListener('pointerdown', function (ev) {{
    ev.preventDefault();
    var now = Date.now();
    if (now - pttUpAt < 150) return;
    pttDownAt = now;
    pttHeld = true;
    pttWanted = true;
    voiceWanted = true;
    pttBtn.classList.add('listening');
    prepareVoice(function () {{
      if (pttWanted) startListening(false);
    }});
  }});
  function pttRelease() {{
    if (!pttHeld) return;
    // Ketukan <50 ms: batalkan mik, jangan biarkan terbuka.
    if (Date.now() - pttDownAt < 50 && recognition && listening) {{
      try {{ recognition.abort(); }} catch (e) {{}}
    }}
    pttHeld = false;
    pttWanted = false;
    voiceWanted = false;
    pttUpAt = Date.now();
    pttBtn.classList.remove('listening');
    if (listening && !wakeMode) stopListening();
    else setVisual('idle');
  }}
  pttBtn.addEventListener('pointerup', pttRelease);
  pttBtn.addEventListener('pointerleave', pttRelease);
  pttBtn.addEventListener('pointercancel', pttRelease);
  wakeToggle.addEventListener('change', function () {{
    if (wakeToggle.checked) {{
      wakeMode = true;
      voiceWanted = true;
      prepareVoice(function () {{ if (wakeMode) startListening(true); }});
    }} else {{
      stopListening();
    }}
  }});
}}
</script>
</body>
</html>
"##
    )
}
