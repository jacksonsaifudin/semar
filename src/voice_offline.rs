// Tahap D — suara offline: sidecar opsional + fallback Rust murni.
//
// Jalur utama bila tersedia: proses sidecar sherpa-onnx atau
// whisper.cpp yang berbicara JSON-lines lewat stdin/stdout (satu
// permintaan satu baris, satu jawaban satu baris). Sidecar boleh
// tidak ada, mati, macet, atau menjawab rusak — inti tidak pernah
// ikut jatuh: permintaan beralih ke fallback Rust murni (VAD energi,
// fitur pita Goertzel, wake akustik templat DTW, transkripsi templat
// frasa terdaftar). Tidak ada gerbang persetujuan di jalur ini;
// kegagalan teknis dilaporkan apa adanya sebagai data.
//
// Angka gerbang tahap D (WER, recall wake, false wake per 8 jam,
// F1 VAD, EER pembicara) diukur oleh fungsi metrik di modul ini atas
// corpus yang diberikan pemanggil; corpus sintetis untuk pengujian
// offline dibuat `synth` dengan seed deterministik dan pemisahan
// seed latih/uji supaya tidak ada kebocoran templat ke data uji.

use std::io::{BufRead, BufReader, Read, Write};
use std::process::{Child, Command, Stdio};
use std::sync::mpsc;
use std::time::Duration;

// ---------------------------------------------------------------- RNG

/// RNG deterministik xorshift64* untuk corpus sintetis ber-seed.
#[derive(Debug, Clone)]
pub struct Rng(u64);

impl Rng {
    pub fn new(seed: u64) -> Self {
        Rng(seed.wrapping_mul(0x9E37_79B9_7F4A_7C15) ^ 0xD1B5_4A32_D192_ED03 | 1)
    }
    pub fn next_u64(&mut self) -> u64 {
        let mut x = self.0;
        x ^= x >> 12;
        x ^= x << 25;
        x ^= x >> 27;
        self.0 = x;
        x.wrapping_mul(0x2545_F491_4F6C_DD1D)
    }
    /// Bilangan [0,1).
    pub fn next_f32(&mut self) -> f32 {
        (self.next_u64() >> 40) as f32 / (1u64 << 24) as f32
    }
    pub fn range_f32(&mut self, lo: f32, hi: f32) -> f32 {
        lo + (hi - lo) * self.next_f32()
    }
}

// ------------------------------------------------------------- JSON mini

pub fn json_escape(s: &str) -> String {
    let mut out = String::with_capacity(s.len() + 2);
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
    out
}

/// Ambil nilai string field `"key":"..."` dari objek JSON datar.
/// Mengembalikan None bila tidak ada/rusak; tidak pernah panik.
pub fn json_get_str(line: &str, key: &str) -> Option<String> {
    let pat = format!("\"{}\"", key);
    let start = line.find(&pat)? + pat.len();
    let rest = line[start..].trim_start();
    let rest = rest.strip_prefix(':')?.trim_start();
    let rest = rest.strip_prefix('"')?;
    let mut out = String::new();
    let mut chars = rest.chars();
    while let Some(c) = chars.next() {
        match c {
            '"' => return Some(out),
            '\\' => match chars.next()? {
                '"' => out.push('"'),
                '\\' => out.push('\\'),
                '/' => out.push('/'),
                'n' => out.push('\n'),
                'r' => out.push('\r'),
                't' => out.push('\t'),
                'b' => out.push('\u{0008}'),
                'f' => out.push('\u{000C}'),
                'u' => {
                    let hex: String = chars.by_ref().take(4).collect();
                    if hex.len() != 4 {
                        return None;
                    }
                    let code = u32::from_str_radix(&hex, 16).ok()?;
                    out.push(char::from_u32(code).unwrap_or('\u{FFFD}'));
                }
                _ => return None,
            },
            c => out.push(c),
        }
    }
    None
}

pub fn json_get_f64(line: &str, key: &str) -> Option<f64> {
    let pat = format!("\"{}\"", key);
    let start = line.find(&pat)? + pat.len();
    let rest = line[start..].trim_start().strip_prefix(':')?.trim_start();
    let end = rest
        .find(|c: char| !(c.is_ascii_digit() || matches!(c, '-' | '+' | '.' | 'e' | 'E')))
        .unwrap_or(rest.len());
    if end == 0 {
        return None;
    }
    rest[..end].parse().ok()
}

pub fn json_get_bool(line: &str, key: &str) -> Option<bool> {
    let pat = format!("\"{}\"", key);
    let start = line.find(&pat)? + pat.len();
    let rest = line[start..].trim_start().strip_prefix(':')?.trim_start();
    if rest.starts_with("true") {
        Some(true)
    } else if rest.starts_with("false") {
        Some(false)
    } else {
        None
    }
}

// --------------------------------------------------------------- Sidecar

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SidecarKind {
    SherpaOnnx,
    WhisperCpp,
}

impl SidecarKind {
    pub fn label(self) -> &'static str {
        match self {
            SidecarKind::SherpaOnnx => "sherpa-onnx",
            SidecarKind::WhisperCpp => "whisper.cpp",
        }
    }
    /// Nama program bawaan sidecar. Sebelum dijalankan nama ini
    /// wajib diubah pemanggil menjadi path absolut berkas
    /// executable-nya; nama telanjang ditolak `run_sidecar_once`.
    pub fn default_program(self) -> &'static str {
        match self {
            SidecarKind::SherpaOnnx => "semar-sidecar-sherpa",
            SidecarKind::WhisperCpp => "semar-sidecar-whisper",
        }
    }
}

#[derive(Debug, Clone)]
pub struct SidecarConfig {
    pub kind: SidecarKind,
    pub program: String,
    pub args: Vec<String>,
    pub timeout_ms: u64,
}

impl SidecarConfig {
    pub fn new(kind: SidecarKind) -> Self {
        SidecarConfig {
            kind,
            program: kind.default_program().to_string(),
            args: Vec::new(),
            timeout_ms: 5_000,
        }
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct SidecarRequest {
    pub id: u64,
    /// "transcribe" | "wake" | "tts" | "ping"
    pub op: String,
    pub sample_rate: u32,
    /// Sampel PCM16 mono; dikirim base64 supaya satu baris JSON.
    pub pcm16: Vec<i16>,
    pub text: String,
    pub language: String,
}

impl SidecarRequest {
    pub fn transcribe(id: u64, pcm16: Vec<i16>, sample_rate: u32) -> Self {
        SidecarRequest {
            id,
            op: "transcribe".into(),
            sample_rate,
            pcm16,
            text: String::new(),
            language: "id".into(),
        }
    }
    pub fn encode(&self) -> String {
        let mut bytes = Vec::with_capacity(self.pcm16.len() * 2);
        for s in &self.pcm16 {
            bytes.extend_from_slice(&s.to_le_bytes());
        }
        format!(
            "{{\"id\":{},\"op\":\"{}\",\"sample_rate\":{},\"language\":\"{}\",\"text\":\"{}\",\"pcm16_b64\":\"{}\"}}",
            self.id,
            json_escape(&self.op),
            self.sample_rate,
            json_escape(&self.language),
            json_escape(&self.text),
            base64_encode(&bytes)
        )
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct SidecarResponse {
    pub id: u64,
    pub text: String,
    pub confidence: f64,
    pub wake: bool,
    pub error: Option<String>,
}

impl SidecarResponse {
    /// Parse satu baris jawaban dengan parser JSON asli
    /// (`crate::mcp::Json`), bukan pencarian substring: field
    /// `"wake"`/`"error"` yang muncul di dalam isi `text` tidak
    /// bisa membajak field sungguhan, dan bentuk yang rusak
    /// ditolak utuh. `id` wajib angka bulat tak-negatif yang
    /// hingga dan persis terwakili; field lain yang hadir wajib
    /// bertipe benar.
    pub fn decode(line: &str) -> Result<SidecarResponse, String> {
        let value = crate::mcp::Json::parse(line.trim())
            .map_err(|_| "jawaban sidecar bukan JSON sah".to_string())?;
        let crate::mcp::Json::Obj(pairs) = &value else {
            return Err("jawaban sidecar bukan objek JSON".into());
        };
        // Kunci ganda ambigu: penafsir lain bisa membaca nilai
        // yang berbeda dari yang dibaca di sini.
        for (i, (key, _)) in pairs.iter().enumerate() {
            if pairs[..i].iter().any(|(prev, _)| prev == key) {
                return Err("jawaban sidecar memuat kunci ganda".into());
            }
        }
        let id_num = value
            .get("id")
            .and_then(|v| v.as_num())
            .ok_or("jawaban sidecar tanpa id numerik")?;
        if !id_num.is_finite()
            || id_num < 0.0
            || id_num.fract() != 0.0
            || id_num > 9_007_199_254_740_991.0
        {
            return Err("id jawaban sidecar tidak sah".into());
        }
        let text = match value.get("text") {
            None => String::new(),
            Some(v) => v
                .as_str()
                .ok_or("field text sidecar bukan string")?
                .to_string(),
        };
        let confidence = match value.get("confidence") {
            None => 0.0,
            Some(v) => {
                let n = v.as_num().ok_or("field confidence sidecar bukan angka")?;
                if !n.is_finite() {
                    return Err("field confidence sidecar tidak hingga".into());
                }
                n.clamp(0.0, 1.0)
            }
        };
        let wake = match value.get("wake") {
            None => false,
            Some(v) => v.as_bool().ok_or("field wake sidecar bukan boolean")?,
        };
        let error = match value.get("error") {
            None | Some(crate::mcp::Json::Null) => None,
            Some(v) => Some(
                v.as_str()
                    .ok_or("field error sidecar bukan string")?
                    .to_string(),
            ),
        };
        Ok(SidecarResponse {
            id: id_num as u64,
            text,
            confidence,
            wake,
            error,
        })
    }
}

pub fn base64_encode(data: &[u8]) -> String {
    const T: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
    let mut out = String::with_capacity(data.len().div_ceil(3) * 4);
    for chunk in data.chunks(3) {
        let b = [
            chunk[0],
            *chunk.get(1).unwrap_or(&0),
            *chunk.get(2).unwrap_or(&0),
        ];
        let n = ((b[0] as u32) << 16) | ((b[1] as u32) << 8) | b[2] as u32;
        out.push(T[(n >> 18) as usize & 63] as char);
        out.push(T[(n >> 12) as usize & 63] as char);
        out.push(if chunk.len() > 1 {
            T[(n >> 6) as usize & 63] as char
        } else {
            '='
        });
        out.push(if chunk.len() > 2 {
            T[n as usize & 63] as char
        } else {
            '='
        });
    }
    out
}

/// Batas keras satu baris jawaban sidecar: 1 MiB.
pub const MAX_SIDECAR_LINE_BYTES: u64 = 1_048_576;

/// Program sidecar wajib path absolut ke berkas executable.
/// Nama telanjang yang dicari lewat PATH tidak diterima: folder
/// kerja/PATH yang berubah tidak boleh mengganti program yang
/// dijalankan SEMAR.
fn validate_sidecar_program(program: &str) -> Result<(), String> {
    let path = std::path::Path::new(program);
    if !path.is_absolute() {
        return Err(format!(
            "sidecar belum dipasang: program {program:?} bukan path absolut"
        ));
    }
    let metadata = std::fs::metadata(path).map_err(|_| {
        format!(
            "sidecar belum dipasang: program {} tidak ada",
            path.display()
        )
    })?;
    if !metadata.is_file() {
        return Err(format!(
            "sidecar belum dipasang: {} bukan berkas",
            path.display()
        ));
    }
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        if metadata.permissions().mode() & 0o111 == 0 {
            return Err(format!(
                "sidecar belum dipasang: {} tidak executable",
                path.display()
            ));
        }
    }
    Ok(())
}

/// Jalankan satu permintaan ke sidecar subprocess JSON-lines.
/// Semua kegagalan (program tidak ada/bukan path absolut, macet
/// melewati timeout, jawaban rusak/terlalu besar, id tidak
/// cocok) menjadi Err; pemanggil beralih ke fallback. Proses
/// anak selalu dibunuh sesudahnya.
///
/// Tulis stdin dan baca stdout masing-masing di thread sendiri:
/// sidecar yang macet tanpa membaca stdin tidak bisa membuat
/// penulisan permintaan besar menggantung melewati timeout,
/// dan jawaban dibaca terbatas 1 MiB.
pub fn run_sidecar_once(
    cfg: &SidecarConfig,
    req: &SidecarRequest,
) -> Result<SidecarResponse, String> {
    validate_sidecar_program(&cfg.program)?;
    let mut child: Child = Command::new(&cfg.program)
        .args(&cfg.args)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .spawn()
        .map_err(|e| format!("sidecar {} tidak jalan: {}", cfg.kind.label(), e))?;
    let mut stdin = child.stdin.take().ok_or("stdin sidecar tertutup")?;
    let stdout = child.stdout.take().ok_or("stdout sidecar tertutup")?;
    let line = req.encode();
    // Thread penulis terpisah: writeln ke pipa yang tidak dibaca
    // sidecar macet akan blokir di thread ini saja, timeout di
    // thread utama tetap nyata. Sesudah anak dibunuh pipa
    // tertutup dan thread ini selesai sendiri (tidak di-join:
    // cucu proses yang mewarisi pipa tidak boleh menggantung).
    std::thread::spawn(move || {
        let _ = writeln!(stdin, "{}", line).and_then(|_| stdin.flush());
    });
    let (tx, rx) = mpsc::channel::<Result<Option<String>, String>>();
    std::thread::spawn(move || {
        let mut reader = BufReader::new(stdout).take(MAX_SIDECAR_LINE_BYTES + 1);
        let mut buf = String::new();
        let got = match reader.read_line(&mut buf) {
            Ok(0) => Ok(None),
            Ok(_) if buf.len() as u64 > MAX_SIDECAR_LINE_BYTES => {
                Err("jawaban sidecar melewati batas 1 MiB".to_string())
            }
            Ok(_) => Ok(Some(buf)),
            Err(e) => Err(format!("baca stdout sidecar gagal: {e}")),
        };
        let _ = tx.send(got);
    });
    let answer = rx.recv_timeout(Duration::from_millis(cfg.timeout_ms.max(1)));
    let _ = child.kill();
    let _ = child.wait();
    match answer {
        Ok(Ok(Some(text))) => {
            let resp = SidecarResponse::decode(&text)?;
            if resp.id != req.id {
                return Err(format!(
                    "id jawaban sidecar {} != permintaan {}",
                    resp.id, req.id
                ));
            }
            if let Some(err) = &resp.error {
                return Err(format!("sidecar melaporkan: {}", err));
            }
            Ok(resp)
        }
        Ok(Ok(None)) => Err("sidecar menutup stdout tanpa jawaban".into()),
        Ok(Err(e)) => Err(e),
        Err(_) => Err(format!("sidecar melewati timeout {} ms", cfg.timeout_ms)),
    }
}

// ------------------------------------------------------------------ VAD

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Segment {
    pub start_ms: u32,
    pub end_ms: u32,
}

impl Segment {
    pub fn len_ms(&self) -> u32 {
        self.end_ms.saturating_sub(self.start_ms)
    }
}

#[derive(Debug, Clone, Copy)]
pub struct VadConfig {
    pub frame_ms: u32,
    /// Ambang di atas lantai derau adaptif, dalam dB.
    pub threshold_db: f32,
    pub min_speech_ms: u32,
    pub min_silence_ms: u32,
    pub hangover_ms: u32,
}

impl Default for VadConfig {
    fn default() -> Self {
        VadConfig {
            frame_ms: 10,
            threshold_db: 9.0,
            min_speech_ms: 90,
            min_silence_ms: 250,
            hangover_ms: 60,
        }
    }
}

/// Energi RMS per frame (dBFS relatif).
pub fn frame_energies_db(pcm: &[i16], sample_rate: u32, frame_ms: u32) -> Vec<f32> {
    let frame = ((sample_rate as u64 * frame_ms as u64) / 1000).max(1) as usize;
    let mut out = Vec::with_capacity(pcm.len() / frame + 1);
    for chunk in pcm.chunks(frame) {
        if chunk.is_empty() {
            continue;
        }
        let mean_sq: f64 = chunk
            .iter()
            .map(|&s| (s as f64 / 32768.0).powi(2))
            .sum::<f64>()
            / chunk.len() as f64;
        out.push((10.0 * (mean_sq + 1e-12).log10()) as f32);
    }
    out
}

/// VAD energi dengan lantai derau adaptif (persentil-20 energi frame).
pub fn vad_segments(pcm: &[i16], sample_rate: u32, cfg: &VadConfig) -> Vec<Segment> {
    let energies = frame_energies_db(pcm, sample_rate, cfg.frame_ms);
    if energies.is_empty() {
        return Vec::new();
    }
    let mut sorted = energies.clone();
    sorted.sort_by(|a, b| a.partial_cmp(b).unwrap_or(std::cmp::Ordering::Equal));
    let floor = sorted[(sorted.len() as f32 * 0.20) as usize];
    let peak = *sorted.last().unwrap();
    // Sinyal nyaris datar (hening total / nada konstan): tidak ada ucapan.
    if peak - floor < cfg.threshold_db {
        return Vec::new();
    }
    // Ambang Otsu pada histogram energi: memisahkan kelas derau dan
    // kelas ucapan tanpa mengasumsikan lantai derau dari jeda internal
    // (jeda antar-suku-kata lebih hening daripada derau ruangan,
    // lantai persentil-rendah akan salah menganggap ruangan ucapan).
    let threshold = otsu_threshold(&energies).clamp(floor + cfg.threshold_db * 0.5, peak - 4.0);
    let hangover = (cfg.hangover_ms / cfg.frame_ms.max(1)) as usize;
    let mut active = vec![false; energies.len()];
    let mut hold = 0usize;
    for (i, &e) in energies.iter().enumerate() {
        if e >= threshold {
            active[i] = true;
            hold = hangover;
        } else if hold > 0 {
            active[i] = true;
            hold -= 1;
        }
    }
    let mut segments = Vec::new();
    let mut i = 0;
    while i < active.len() {
        if !active[i] {
            i += 1;
            continue;
        }
        let start = i;
        while i < active.len() && active[i] {
            i += 1;
        }
        segments.push(Segment {
            start_ms: start as u32 * cfg.frame_ms,
            end_ms: i as u32 * cfg.frame_ms,
        });
    }
    // Gabung jeda pendek, buang letupan terlalu singkat.
    let mut merged: Vec<Segment> = Vec::new();
    for seg in segments {
        if let Some(last) = merged.last_mut() {
            if seg.start_ms.saturating_sub(last.end_ms) < cfg.min_silence_ms {
                last.end_ms = seg.end_ms;
                continue;
            }
        }
        merged.push(seg);
    }
    merged.retain(|s| s.len_ms() >= cfg.min_speech_ms);
    // Padding endpointing: awal ucapan sering di bawah ambang.
    let total_ms = energies.len() as u32 * cfg.frame_ms;
    for seg in &mut merged {
        seg.start_ms = seg.start_ms.saturating_sub(80);
        seg.end_ms = (seg.end_ms + 40).min(total_ms);
    }
    merged
}

/// Ambang Otsu: titik pisah histogram yang memaksimalkan varians
/// antar-kelas. Deterministik, tanpa parameter.
fn otsu_threshold(values: &[f32]) -> f32 {
    if values.is_empty() {
        return 0.0;
    }
    let min = values.iter().cloned().fold(f32::INFINITY, f32::min);
    let max = values.iter().cloned().fold(f32::NEG_INFINITY, f32::max);
    if max - min < 1e-6 {
        return max;
    }
    const BINS: usize = 64;
    let mut hist = [0u64; BINS];
    for &v in values {
        let idx = (((v - min) / (max - min)) * (BINS - 1) as f32) as usize;
        hist[idx.min(BINS - 1)] += 1;
    }
    let total = values.len() as f64;
    let sum: f64 = hist
        .iter()
        .enumerate()
        .map(|(i, &c)| i as f64 * c as f64)
        .sum();
    let (mut sum_bg, mut weight_bg) = (0f64, 0f64);
    let (mut best_var, mut best_bin) = (-1f64, 0usize);
    for (i, &count) in hist.iter().enumerate() {
        weight_bg += count as f64;
        if weight_bg == 0.0 {
            continue;
        }
        let weight_fg = total - weight_bg;
        if weight_fg == 0.0 {
            break;
        }
        sum_bg += i as f64 * count as f64;
        let mean_bg = sum_bg / weight_bg;
        let mean_fg = (sum - sum_bg) / weight_fg;
        let var_between = weight_bg * weight_fg * (mean_bg - mean_fg).powi(2);
        if var_between > best_var {
            best_var = var_between;
            best_bin = i;
        }
    }
    min + (best_bin as f32 / (BINS - 1) as f32) * (max - min)
}

/// F1 frame-level VAD terhadap ground truth, toleransi batas ms.
pub fn vad_f1(predicted: &[Segment], truth: &[Segment], total_ms: u32, tolerance_ms: u32) -> f64 {
    let step = 10u32;
    let frames = (total_ms / step).max(1);
    let inside = |segs: &[Segment], t: u32, tol: u32| {
        segs.iter()
            .any(|s| t + tol >= s.start_ms && t <= s.end_ms + tol)
    };
    // Toleransi dua arah: prediksi dalam toleransi batas truth bukan
    // FP, truth dalam toleransi batas prediksi bukan FN.
    let (mut tp, mut fp, mut fn_) = (0u64, 0u64, 0u64);
    for f in 0..frames {
        let t = f * step;
        let p = inside(predicted, t, 0);
        let g = inside(truth, t, 0);
        if p && g {
            tp += 1;
        } else if p && !inside(truth, t, tolerance_ms) {
            fp += 1;
        } else if g && !inside(predicted, t, tolerance_ms) {
            fn_ += 1;
        }
    }
    if tp == 0 {
        return if fp == 0 && fn_ == 0 { 1.0 } else { 0.0 };
    }
    let precision = tp as f64 / (tp + fp) as f64;
    let recall = tp as f64 / (tp + fn_) as f64;
    2.0 * precision * recall / (precision + recall)
}

// ------------------------------------------------- Fitur + DTW templat

/// 2 (energi, ZCR) + 8 bentuk spektral + 8 delta bentuk spektral.
pub const FEATURE_DIM: usize = 18;
pub type Frame = [f32; FEATURE_DIM];

/// Fitur per frame 25 ms / hop 10 ms: log-energi, zero-crossing rate,
/// dan 8 pita Goertzel log-magnitudo (100 Hz..3,4 kHz). Dinormalisasi
/// per ucapan (rerata nol per dimensi) supaya volume tidak mendominasi.
fn shape_frames(pcm: &[i16], sample_rate: u32) -> Vec<Frame> {
    let win = ((sample_rate as usize) * 25 / 1000).max(16);
    let hop = ((sample_rate as usize) * 10 / 1000).max(1);
    if pcm.len() < win {
        return Vec::new();
    }
    let bands = [100.0f32, 200.0, 350.0, 550.0, 800.0, 1150.0, 1650.0, 2400.0];
    // Koefisien Goertzel per pita tetap untuk laju sampel ini:
    // dihitung sekali, bukan per frame.
    let coeffs = bands.map(|freq| {
        let omega = 2.0 * std::f32::consts::PI * freq / sample_rate as f32;
        2.0 * omega.cos()
    });
    let hann: Vec<f32> = (0..win)
        .map(|n| 0.5 - 0.5 * (2.0 * std::f32::consts::PI * n as f32 / win as f32).cos())
        .collect();
    let mut normed = vec![0f32; win];
    // Mentah: [energi dB, zcr, daya pita linear x8].
    let mut raw: Vec<[f32; FEATURE_DIM]> = Vec::new();
    let mut start = 0;
    while start + win <= pcm.len() {
        let chunk = &pcm[start..start + win];
        let mut frame = [0f32; FEATURE_DIM];
        let mean_sq: f64 = chunk
            .iter()
            .map(|&s| (s as f64 / 32768.0).powi(2))
            .sum::<f64>()
            / win as f64;
        frame[0] = (10.0 * (mean_sq + 1e-12).log10()) as f32;
        let mut crossings = 0usize;
        for w in chunk.windows(2) {
            if (w[0] < 0) != (w[1] < 0) {
                crossings += 1;
            }
        }
        frame[1] = crossings as f32 / win as f32;
        for (n, &s) in chunk.iter().enumerate() {
            normed[n] = s as f32 / 32768.0 * hann[n];
        }
        for (bi, &coeff) in coeffs.iter().enumerate() {
            let (mut s1, mut s2) = (0f32, 0f32);
            for &x in &normed {
                let s0 = x + coeff * s1 - s2;
                s2 = s1;
                s1 = s0;
            }
            frame[2 + bi] = (s1 * s1 + s2 * s2 - coeff * s1 * s2).max(0.0);
        }
        raw.push(frame);
        start += hop;
    }
    if raw.is_empty() {
        return Vec::new();
    }
    // Spectral subtraction ringan: daya derau per pita diestimasi dari
    // frame terhening (persentil 10), dikurangkan di domain daya.
    // Tanpa ini derau ruangan menggeser semua fitur dan templat bersih
    // tidak lagi cocok dengan ucapan bising.
    let mut noise = [0f32; 8];
    {
        let mut by_energy: Vec<usize> = (0..raw.len()).collect();
        by_energy.sort_by(|&a, &b| {
            raw[a][0]
                .partial_cmp(&raw[b][0])
                .unwrap_or(std::cmp::Ordering::Equal)
        });
        let quiet = &by_energy[..(raw.len() / 5).max(1)];
        for bi in 0..8 {
            noise[bi] = quiet.iter().map(|&i| raw[i][2 + bi]).sum::<f32>() / quiet.len() as f32;
        }
    }
    // Pangkas hening di tepi (energi jauh di bawah puncak) supaya
    // durasi hening tidak mendominasi DTW.
    let peak_db = raw.iter().map(|f| f[0]).fold(f32::NEG_INFINITY, f32::max);
    // Ambang pangkas relatif lantai derau juga: ambang tetap terhadap
    // puncak membuat klip bising tidak terpangkas sama sekali
    // (lantai derau di atas ambang) dan jarak DTW melonjak.
    let mut energies: Vec<f32> = raw.iter().map(|f| f[0]).collect();
    energies.sort_by(|a, b| a.partial_cmp(b).unwrap_or(std::cmp::Ordering::Equal));
    let noise_db = energies[(energies.len() as f32 * 0.10) as usize];
    let trim_db = (peak_db - 28.0).max(noise_db + 7.0).min(peak_db - 8.0);
    let first = raw.iter().position(|f| f[0] >= trim_db).unwrap_or(0);
    let last = raw
        .iter()
        .rposition(|f| f[0] >= trim_db)
        .unwrap_or(raw.len() - 1);
    let raw = &raw[first..=last];
    let mut frames: Vec<Frame> = Vec::with_capacity(raw.len());
    let mut prev_shape: Option<[f32; 8]> = None;
    for f in raw {
        let mut frame = [0f32; FEATURE_DIM];
        frame[0] = f[0] / 30.0;
        frame[1] = f[1] * 4.0;
        // Bentuk spektral relatif terhadap pita terkuat frame ini,
        // rentang dinamik dibatasi 30 dB: lantai derau di pita
        // tanpa sinyal tidak lagi meledakkan jarak DTW.
        let mut logs = [0f32; 8];
        let mut max_log = f32::NEG_INFINITY;
        for bi in 0..8 {
            let corrected = (f[2 + bi] - noise[bi]).max(f[2 + bi] * 0.01 + 1e-12);
            logs[bi] = corrected.log10();
            max_log = max_log.max(logs[bi]);
        }
        let mut shape = [0f32; 8];
        for bi in 0..8 {
            shape[bi] = (logs[bi] - max_log).max(-3.0) / 2.0;
            frame[2 + bi] = shape[bi];
            // Delta menangkap transisi antar-suku-kata, pembeda utama
            // frasa yang spektrum rata-ratanya mirip.
            frame[10 + bi] = prev_shape.map(|p| shape[bi] - p[bi]).unwrap_or(0.0);
        }
        prev_shape = Some(shape);
        frames.push(frame);
    }
    frames
}

/// Fitur ternormalisasi untuk DTW: bentuk spektral + delta,
/// distandardisasi per dimensi.
pub fn frame_features(pcm: &[i16], sample_rate: u32) -> Vec<Frame> {
    let mut frames = shape_frames(pcm, sample_rate);
    if frames.is_empty() {
        return frames;
    }
    // Standardisasi per dimensi (rerata 0, simpangan 1) lalu bobot:
    // pita spektral pembawa identitas suku kata berbobot penuh,
    // energi/ZCR pendukung berbobot kecil.
    let mut weights = [1.0f32; FEATURE_DIM];
    weights[0] = 0.35;
    weights[1] = 0.35;
    for w in weights.iter_mut().skip(10) {
        *w = 0.7;
    }
    for d in 0..FEATURE_DIM {
        let mean = frames.iter().map(|f| f[d]).sum::<f32>() / frames.len() as f32;
        let var = frames.iter().map(|f| (f[d] - mean).powi(2)).sum::<f32>() / frames.len() as f32;
        let std = var.sqrt().max(0.35);
        for f in &mut frames {
            f[d] = (f[d] - mean) / std * weights[d];
        }
    }
    frames
}

fn frame_dist(a: &Frame, b: &Frame) -> f32 {
    let mut sum = 0f32;
    for d in 0..FEATURE_DIM {
        let diff = a[d] - b[d];
        sum += diff * diff;
    }
    sum.sqrt()
}

/// Jarak DTW ternormalisasi per langkah jalur, pita Sakoe-Chiba 25%.
pub fn dtw_distance(a: &[Frame], b: &[Frame]) -> f32 {
    dtw_distance_bounded(a, b, f32::INFINITY)
}

/// DTW dengan penghentian dini: begitu biaya baris minimum melewati
/// batas terbaik sejauh ini, berhenti dan kembalikan nilai > batas.
/// Membuat pencarian templat terdekat jauh lebih murah.
pub fn dtw_distance_bounded(a: &[Frame], b: &[Frame], bound: f32) -> f32 {
    if a.is_empty() || b.is_empty() {
        return f32::INFINITY;
    }
    let (n, m) = (a.len(), b.len());
    let band = ((n.max(m) as f32 * 0.25) as usize).max(4);
    let inf = f32::INFINITY;
    let limit = bound * (n + m) as f32;
    let mut prev = vec![inf; m + 1];
    let mut cur = vec![inf; m + 1];
    prev[0] = 0.0;
    for i in 1..=n {
        // Hanya sel di dalam pita yang dihitung; sisanya tetap
        // tak hingga (diisi ulang tiap baris supaya tidak ada
        // sisa baris lama yang terbaca sebagai jalur sah).
        cur.fill(inf);
        let j_lo = (i * m / n).saturating_sub(band).max(1);
        let j_hi = ((i * m / n) + band).min(m);
        let mut row_min = inf;
        let a_frame = &a[i - 1];
        for j in j_lo..=j_hi {
            // Min manual: nilai di sini tidak pernah NaN (fitur
            // hingga, sel di luar pita tak hingga), jadi tidak
            // perlu semantik NaN `f32::min` per sel.
            let mut cheapest = prev[j];
            if cur[j - 1] < cheapest {
                cheapest = cur[j - 1];
            }
            if prev[j - 1] < cheapest {
                cheapest = prev[j - 1];
            }
            cur[j] = frame_dist(a_frame, &b[j - 1]) + cheapest;
            if cur[j] < row_min {
                row_min = cur[j];
            }
        }
        if row_min > limit {
            return bound + 1.0;
        }
        std::mem::swap(&mut prev, &mut cur);
    }
    prev[m] / (n + m) as f32
}

/// Templat wake akustik dari beberapa contoh pendaftaran.
#[derive(Debug, Clone)]
pub struct WakeTemplate {
    pub phrase: String,
    exemplars: Vec<Vec<Frame>>,
    /// Ambang jarak DTW; dibekukan dari data validasi, bukan data uji.
    pub threshold: f32,
}

impl WakeTemplate {
    pub fn enroll(phrase: &str, clips: &[(Vec<i16>, u32)], threshold: f32) -> WakeTemplate {
        // Augmentasi: tiap contoh pendaftaran ditambah salinan
        // berderau deterministik (SNR 18, 12, dan 8 dB) supaya templat
        // yang didaftarkan di ruangan hening tetap cocok di ruangan
        // nyata. Tanpa ini jarak DTW ucapan bising kalah dari frasa
        // lain yang bersih.
        let mut exemplars = Vec::new();
        for (idx, (pcm, sr)) in clips.iter().enumerate() {
            exemplars.push(frame_features(pcm, *sr));
            for (j, snr_db) in [18.0f32, 12.0, 8.0].iter().enumerate() {
                let noisy = add_noise(pcm, *snr_db, 0x5EED + (idx * 7 + j) as u64);
                exemplars.push(frame_features(&noisy, *sr));
            }
        }
        WakeTemplate {
            phrase: phrase.to_string(),
            exemplars,
            threshold,
        }
    }
    pub fn exemplar_count(&self) -> usize {
        self.exemplars.len()
    }
    /// Skor = jarak DTW ke contoh terdekat (makin kecil makin mirip).
    pub fn score(&self, pcm: &[i16], sample_rate: u32) -> f32 {
        self.score_features(&frame_features(pcm, sample_rate))
    }
    pub fn score_features(&self, feats: &[Frame]) -> f32 {
        self.score_features_bounded(feats, f32::INFINITY)
    }
    /// Skor persis bila mengalahkan `cap`; bila tidak, nilai
    /// di atas `cap` (jarak persisnya tidak dihitung sampai
    /// selesai). Pemanggil yang hanya mencari templat terdekat
    /// tidak butuh jarak persis yang sudah kalah.
    pub fn score_features_bounded(&self, feats: &[Frame], cap: f32) -> f32 {
        let mut best = cap;
        let mut beaten = false;
        // Exemplar dengan panjang terdekat dinilai dulu: skor
        // minimumnya sama persis, tetapi batas penghentian dini
        // cepat ketat sehingga exemplar lain berhenti lebih awal.
        let mut order: Vec<usize> = (0..self.exemplars.len()).collect();
        order.sort_by_key(|&i| self.exemplars[i].len().abs_diff(feats.len()));
        for i in order {
            let d = dtw_distance_bounded(feats, &self.exemplars[i], best);
            if d < best {
                best = d;
                beaten = true;
            }
        }
        if beaten {
            best
        } else {
            cap + 1.0
        }
    }
    pub fn is_wake(&self, pcm: &[i16], sample_rate: u32) -> bool {
        self.score(pcm, sample_rate) <= self.threshold
    }
    /// Pindai aliran panjang dengan jendela geser; kembalikan cap ms
    /// awal jendela yang lolos ambang (dengan jeda minimum antar-picuan).
    pub fn scan(&self, pcm: &[i16], sample_rate: u32, window_ms: u32, hop_ms: u32) -> Vec<u32> {
        let win = (sample_rate as u64 * window_ms as u64 / 1000) as usize;
        let hop = ((sample_rate as u64 * hop_ms as u64 / 1000) as usize).max(1);
        let mut hits = Vec::new();
        if win == 0 || pcm.len() < win {
            return hits;
        }
        let mut start = 0usize;
        let mut last_hit_ms: Option<u32> = None;
        while start + win <= pcm.len() {
            let start_ms = (start as u64 * 1000 / sample_rate as u64) as u32;
            if last_hit_ms
                .map(|h| start_ms.saturating_sub(h) >= window_ms)
                .unwrap_or(true)
                && self.is_wake(&pcm[start..start + win], sample_rate)
            {
                hits.push(start_ms);
                last_hit_ms = Some(start_ms);
            }
            start += hop;
        }
        hits
    }
}

/// Tambah derau lowpass deterministik pada SNR tertentu (augmentasi).
fn add_noise(pcm: &[i16], snr_db: f32, seed: u64) -> Vec<i16> {
    let signal_power: f64 = pcm
        .iter()
        .map(|&s| (s as f64 / 32768.0).powi(2))
        .sum::<f64>()
        / pcm.len().max(1) as f64;
    let sigma = (signal_power / 10f64.powf(snr_db as f64 / 10.0)).sqrt() as f32;
    let mut rng = Rng::new(seed);
    let mut last = 0f32;
    pcm.iter()
        .map(|&s| {
            let white = rng.next_f32() * 2.0 - 1.0;
            last = last * 0.7 + white * 0.3;
            let v = s as f32 / 32768.0 + last * sigma * 2.2;
            (v.clamp(-1.0, 1.0) * 32767.0) as i16
        })
        .collect()
}

// ------------------------------------------- Fallback transkripsi Rust

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TranscriptSource {
    Sidecar,
    FallbackRust,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Transcript {
    pub text: String,
    pub confidence: f64,
    pub source: TranscriptSource,
    pub segments: Vec<Segment>,
    pub wake: bool,
    /// Alasan sidecar tidak dipakai (bila fallback), untuk audit jujur.
    pub sidecar_note: Option<String>,
}

/// Transkriptor fallback: frasa perintah terdaftar sebagai templat DTW.
/// Di luar frasa terdaftar ia menjawab kosong dengan keyakinan rendah —
/// jujur, bukan mengarang teks.
#[derive(Debug, Clone, Default)]
pub struct FallbackTranscriber {
    phrases: Vec<WakeTemplate>,
    pub wake: Option<WakeTemplate>,
}

impl FallbackTranscriber {
    pub fn new() -> Self {
        Self::default()
    }
    pub fn enroll_phrase(&mut self, phrase: &str, clips: &[(Vec<i16>, u32)], threshold: f32) {
        self.phrases
            .push(WakeTemplate::enroll(phrase, clips, threshold));
    }
    pub fn transcribe(&self, pcm: &[i16], sample_rate: u32) -> Transcript {
        let segments = vad_segments(pcm, sample_rate, &VadConfig::default());
        let wake = self
            .wake
            .as_ref()
            .map(|w| w.is_wake(pcm, sample_rate))
            .unwrap_or(false);
        let feats = frame_features(pcm, sample_rate);
        let mut best: Option<(&str, f32, f32)> = None;
        for p in &self.phrases {
            // Frasa berikutnya hanya perlu mengalahkan skor
            // terbaik sejauh ini; yang kalah berhenti dini.
            let cap = best.map(|(_, s, _)| s).unwrap_or(f32::INFINITY);
            let score = p.score_features_bounded(&feats, cap);
            if best.map(|(_, s, _)| score < s).unwrap_or(true) {
                best = Some((&p.phrase, score, p.threshold));
            }
        }
        match best {
            Some((phrase, score, threshold)) if score <= threshold => Transcript {
                text: phrase.to_string(),
                confidence: (1.0 - (score / threshold.max(1e-6)) as f64 * 0.5).clamp(0.0, 1.0),
                source: TranscriptSource::FallbackRust,
                segments,
                wake,
                sidecar_note: None,
            },
            _ => Transcript {
                text: String::new(),
                confidence: 0.0,
                source: TranscriptSource::FallbackRust,
                segments,
                wake,
                // Kosong harus jujur menyebut sebabnya, bukan
                // teks kosong diam yang terlihat seperti tidak
                // ada yang terdengar.
                sidecar_note: Some(
                    "transkrip kosong: sidecar suara belum dipasang dan fallback lokal                      tidak mengenali frasa ini"
                        .into(),
                ),
            },
        }
    }
}

/// Jalur lengkap: coba sidecar bila dikonfigurasi, selalu jatuh ke
/// fallback Rust bila sidecar tidak ada/gagal. Tidak pernah menolak:
/// hasil terburuk adalah transkrip kosong + catatan alasan.
pub fn transcribe_offline(
    sidecar: Option<&SidecarConfig>,
    fallback: &FallbackTranscriber,
    pcm: &[i16],
    sample_rate: u32,
    request_id: u64,
) -> Transcript {
    if let Some(cfg) = sidecar {
        let req = SidecarRequest::transcribe(request_id, pcm.to_vec(), sample_rate);
        match run_sidecar_once(cfg, &req) {
            Ok(resp) => {
                let kosong = resp.text.trim().is_empty();
                return Transcript {
                    text: resp.text,
                    confidence: resp.confidence,
                    source: TranscriptSource::Sidecar,
                    segments: vad_segments(pcm, sample_rate, &VadConfig::default()),
                    wake: resp.wake,
                    sidecar_note: kosong.then(|| {
                        "sidecar menjawab kosong: tidak ada frasa yang dikenali".to_string()
                    }),
                };
            }
            Err(note) => {
                let mut t = fallback.transcribe(pcm, sample_rate);
                t.sidecar_note = Some(if t.text.trim().is_empty() {
                    format!(
                        "{note}; transkrip kosong: fallback lokal juga tidak mengenali frasa ini"
                    )
                } else {
                    note
                });
                return t;
            }
        }
    }
    let mut t = fallback.transcribe(pcm, sample_rate);
    if !t.text.trim().is_empty() {
        t.sidecar_note = Some("sidecar belum dipasang/dikonfigurasi".into());
    }
    // Bila kosong, catatan fallback yang jelas sudah terpasang.
    t
}

/// Parse WAV PCM16 (mono/stereo, stereo dirata-rata ke mono)
/// menjadi sampel + sample rate. Format lain gagal jujur
/// menyebut bentuknya; ukuran dibatasi pemanggil.
pub fn parse_wav_pcm16(bytes: &[u8]) -> Result<(Vec<i16>, u32), String> {
    if bytes.len() < 44 || &bytes[0..4] != b"RIFF" || &bytes[8..12] != b"WAVE" {
        return Err("berkas bukan WAV RIFF".into());
    }
    let u16le = |b: &[u8]| u16::from_le_bytes([b[0], b[1]]);
    let u32le = |b: &[u8]| u32::from_le_bytes([b[0], b[1], b[2], b[3]]);
    let mut channels = 0u16;
    let mut sample_rate = 0u32;
    let mut bits = 0u16;
    let mut audio_format = 0u16;
    let mut data: Option<&[u8]> = None;
    let mut pos = 12usize;
    // Semua penjumlahan offset diperiksa: ukuran chunk jahat
    // (mendekati u32::MAX di target 32-bit) tidak boleh meluap
    // membungkus ke offset kecil dan membaca ulang chunk yang
    // sama tanpa akhir.
    while pos.checked_add(8).is_some_and(|next| next <= bytes.len()) {
        let id = &bytes[pos..pos + 4];
        let size = u32le(&bytes[pos + 4..pos + 8]) as usize;
        let start = pos + 8;
        let end = start
            .checked_add(size)
            .map(|end| end.min(bytes.len()))
            .unwrap_or(bytes.len());
        match id {
            b"fmt " if end - start >= 16 => {
                audio_format = u16le(&bytes[start..start + 2]);
                channels = u16le(&bytes[start + 2..start + 4]);
                sample_rate = u32le(&bytes[start + 4..start + 8]);
                bits = u16le(&bytes[start + 14..start + 16]);
            }
            b"data" => data = Some(&bytes[start..end]),
            _ => {}
        }
        let padded = size.checked_add(size % 2);
        pos = match padded.and_then(|padded| start.checked_add(padded)) {
            Some(next) => next,
            // Luapan: chunk ini yang terakhir yang bisa dibaca.
            None => break,
        };
    }
    if audio_format != 1 || bits != 16 || !(1..=2).contains(&channels) || sample_rate == 0 {
        return Err(format!(
            "WAV harus PCM16 mono/stereo (format={audio_format} bit={bits} kanal={channels} rate={sample_rate})"
        ));
    }
    let data = data.ok_or("WAV tanpa chunk data")?;
    let frame = 2 * usize::from(channels);
    let mut pcm = Vec::with_capacity(data.len() / frame);
    for chunk in data.chunks_exact(frame) {
        let left = i32::from(i16::from_le_bytes([chunk[0], chunk[1]]));
        let sample = if channels == 2 {
            let right = i32::from(i16::from_le_bytes([chunk[2], chunk[3]]));
            ((left + right) / 2) as i16
        } else {
            left as i16
        };
        pcm.push(sample);
    }
    if pcm.is_empty() {
        return Err("WAV tidak memuat sampel".into());
    }
    Ok((pcm, sample_rate))
}

/// Transkrip satu berkas WAV dari disk lewat jalur offline:
/// sidecar bila programnya disebut di `SEMAR_SIDECAR_SUARA`,
/// selain itu fallback Rust. Kegagalan baca/format adalah
/// galat jujur; transkrip kosong bukan galat.
/// Batas keras ukuran berkas WAV yang dibaca dari disk.
pub const MAX_WAV_FILE_BYTES: u64 = 64 * 1024 * 1024;

pub fn transcribe_wav_file(path: &std::path::Path) -> Result<Transcript, String> {
    use std::io::Read;
    // Nilai target sebelum membuka: perangkat khusus (/dev/zero,
    // /dev/null), FIFO, dan folder ditolak tanpa pernah dibaca,
    // jadi tidak ada hang menunggu penulis FIFO dan tidak ada
    // aliran tak berujung yang ditelan memori. `metadata` mengikuti
    // symlink, jadi symlink ke perangkat khusus ikut tertolak.
    let awal =
        std::fs::metadata(path).map_err(|e| format!("gagal baca {}: {e}", path.display()))?;
    if !awal.is_file() {
        return Err(format!(
            "{} bukan berkas reguler; transkrip offline hanya membaca berkas WAV biasa",
            path.display()
        ));
    }
    if awal.len() > MAX_WAV_FILE_BYTES {
        return Err("berkas WAV melewati batas 64 MB".into());
    }
    // Buka non-blocking di Unix supaya balapan tukar-target menjadi
    // FIFO sesudah cek di atas tetap tidak menggantung di open;
    // untuk berkas reguler flag ini tidak mengubah perilaku baca.
    let mut options = std::fs::OpenOptions::new();
    options.read(true);
    #[cfg(any(target_os = "linux", target_os = "android"))]
    {
        use std::os::unix::fs::OpenOptionsExt;
        options.custom_flags(0o4000); // O_NONBLOCK
    }
    #[cfg(any(target_os = "macos", target_os = "ios"))]
    {
        use std::os::unix::fs::OpenOptionsExt;
        options.custom_flags(0x0004); // O_NONBLOCK
    }
    let file = options
        .open(path)
        .map_err(|e| format!("gagal baca {}: {e}", path.display()))?;
    // Cek ulang dari handle yang benar-benar terbuka (bukan path):
    // yang dibaca adalah objek ini, apa pun yang terjadi pada
    // nama path sesudah cek pertama.
    let metadata = file
        .metadata()
        .map_err(|e| format!("gagal baca {}: {e}", path.display()))?;
    if !metadata.is_file() {
        return Err(format!(
            "{} bukan berkas reguler; transkrip offline hanya membaca berkas WAV biasa",
            path.display()
        ));
    }
    // Baca terbatas batas+1: berkas yang membesar di tengah baca
    // tetap tertolak tanpa alokasi melewati batas.
    let mut bytes = Vec::new();
    file.take(MAX_WAV_FILE_BYTES + 1)
        .read_to_end(&mut bytes)
        .map_err(|e| format!("gagal baca {}: {e}", path.display()))?;
    if bytes.len() as u64 > MAX_WAV_FILE_BYTES {
        return Err("berkas WAV melewati batas 64 MB".into());
    }
    let (pcm, sample_rate) = parse_wav_pcm16(&bytes)?;
    let sidecar = std::env::var("SEMAR_SIDECAR_SUARA")
        .ok()
        .and_then(|program| {
            let program = program.trim().to_string();
            if program.is_empty() {
                None
            } else {
                Some(SidecarConfig {
                    kind: SidecarKind::WhisperCpp,
                    program,
                    args: Vec::new(),
                    timeout_ms: 30_000,
                })
            }
        });
    Ok(transcribe_offline(
        sidecar.as_ref(),
        &FallbackTranscriber::new(),
        &pcm,
        sample_rate,
        1,
    ))
}

// ---------------------------------------------------------------- Metrik

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct WerReport {
    pub substitutions: usize,
    pub deletions: usize,
    pub insertions: usize,
    pub reference_words: usize,
    pub wer: f64,
}

fn normalize_words(s: &str) -> Vec<String> {
    s.to_lowercase()
        .chars()
        .map(|c| {
            if c.is_alphanumeric() || c.is_whitespace() {
                c
            } else {
                ' '
            }
        })
        .collect::<String>()
        .split_whitespace()
        .map(|w| w.to_string())
        .collect()
}

/// WER kata dengan rincian S/D/I (Levenshtein + backtrace).
pub fn wer(reference: &str, hypothesis: &str) -> WerReport {
    let r = normalize_words(reference);
    let h = normalize_words(hypothesis);
    let (n, m) = (r.len(), h.len());
    let mut d = vec![vec![0usize; m + 1]; n + 1];
    for (i, row) in d.iter_mut().enumerate() {
        row[0] = i;
    }
    for (j, cell) in d[0].iter_mut().enumerate() {
        *cell = j;
    }
    for i in 1..=n {
        for j in 1..=m {
            let cost = if r[i - 1] == h[j - 1] { 0 } else { 1 };
            d[i][j] = (d[i - 1][j] + 1)
                .min(d[i][j - 1] + 1)
                .min(d[i - 1][j - 1] + cost);
        }
    }
    let (mut s, mut del, mut ins) = (0usize, 0usize, 0usize);
    let (mut i, mut j) = (n, m);
    while i > 0 || j > 0 {
        if i > 0 && j > 0 && r[i - 1] == h[j - 1] && d[i][j] == d[i - 1][j - 1] {
            i -= 1;
            j -= 1;
        } else if i > 0 && j > 0 && d[i][j] == d[i - 1][j - 1] + 1 {
            s += 1;
            i -= 1;
            j -= 1;
        } else if i > 0 && d[i][j] == d[i - 1][j] + 1 {
            del += 1;
            i -= 1;
        } else {
            ins += 1;
            j -= 1;
        }
    }
    WerReport {
        substitutions: s,
        deletions: del,
        insertions: ins,
        reference_words: n,
        wer: if n == 0 {
            if m == 0 {
                0.0
            } else {
                1.0
            }
        } else {
            (s + del + ins) as f64 / n as f64
        },
    }
}

/// WER corpus: total kesalahan / total kata referensi (bukan rerata WER).
pub fn wer_corpus(pairs: &[(&str, &str)]) -> WerReport {
    let mut total = WerReport {
        substitutions: 0,
        deletions: 0,
        insertions: 0,
        reference_words: 0,
        wer: 0.0,
    };
    for (r, h) in pairs {
        let w = wer(r, h);
        total.substitutions += w.substitutions;
        total.deletions += w.deletions;
        total.insertions += w.insertions;
        total.reference_words += w.reference_words;
    }
    total.wer = if total.reference_words == 0 {
        0.0
    } else {
        (total.substitutions + total.deletions + total.insertions) as f64
            / total.reference_words as f64
    };
    total
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct WakeCorpusReport {
    pub positives: usize,
    pub true_positives: usize,
    pub false_wakes: usize,
    pub negative_seconds: f64,
    pub recall: f64,
    /// Ekstrapolasi jujur dari durasi negatif yang benar-benar diuji.
    pub false_wakes_per_8h: f64,
}

pub fn evaluate_wake_corpus(
    template: &WakeTemplate,
    positives: &[(Vec<i16>, u32)],
    negatives: &[(Vec<i16>, u32)],
) -> WakeCorpusReport {
    let tp = positives
        .iter()
        .filter(|(pcm, sr)| template.is_wake(pcm, *sr))
        .count();
    let fp = negatives
        .iter()
        .filter(|(pcm, sr)| template.is_wake(pcm, *sr))
        .count();
    let neg_seconds: f64 = negatives
        .iter()
        .map(|(pcm, sr)| pcm.len() as f64 / *sr as f64)
        .sum();
    WakeCorpusReport {
        positives: positives.len(),
        true_positives: tp,
        false_wakes: fp,
        negative_seconds: neg_seconds,
        recall: if positives.is_empty() {
            0.0
        } else {
            tp as f64 / positives.len() as f64
        },
        false_wakes_per_8h: if neg_seconds > 0.0 {
            fp as f64 / neg_seconds * 8.0 * 3600.0
        } else {
            0.0
        },
    }
}

/// Embedding pembicara sederhana: rerata fitur pita ternormalisasi.
pub fn speaker_embedding(pcm: &[i16], sample_rate: u32) -> [f32; FEATURE_DIM] {
    // Dari bentuk spektral mentah (sebelum standardisasi DTW yang
    // menyamakan simpangan semua ucapan): rerata pita di 8 dimensi
    // pertama, simpangan pita di 8 berikutnya.
    let frames = shape_frames(pcm, sample_rate);
    let mut emb = [0f32; FEATURE_DIM];
    if frames.is_empty() {
        return emb;
    }
    for bi in 0..8 {
        let mean = frames.iter().map(|f| f[2 + bi]).sum::<f32>() / frames.len() as f32;
        let var = frames
            .iter()
            .map(|f| (f[2 + bi] - mean).powi(2))
            .sum::<f32>()
            / frames.len() as f32;
        emb[bi] = mean;
        emb[8 + bi] = var.sqrt();
    }
    let norm = emb.iter().map(|x| x * x).sum::<f32>().sqrt().max(1e-9);
    for v in &mut emb {
        *v /= norm;
    }
    emb
}

pub fn cosine(a: &[f32; FEATURE_DIM], b: &[f32; FEATURE_DIM]) -> f32 {
    a.iter().zip(b.iter()).map(|(x, y)| x * y).sum()
}

/// EER dari skor pasangan sama-pembicara vs beda-pembicara.
pub fn equal_error_rate(genuine: &[f32], impostor: &[f32]) -> f64 {
    if genuine.is_empty() || impostor.is_empty() {
        return 1.0;
    }
    let mut thresholds: Vec<f32> = genuine.iter().chain(impostor.iter()).copied().collect();
    thresholds.sort_by(|a, b| a.partial_cmp(b).unwrap_or(std::cmp::Ordering::Equal));
    let mut best = 1.0f64;
    for t in thresholds {
        let frr = genuine.iter().filter(|&&s| s < t).count() as f64 / genuine.len() as f64;
        let far = impostor.iter().filter(|&&s| s >= t).count() as f64 / impostor.len() as f64;
        best = best.min((frr + far) / 2.0 + (frr - far).abs() / 2.0);
    }
    best
}

pub fn percentile(values: &[f64], p: f64) -> f64 {
    if values.is_empty() {
        return 0.0;
    }
    let mut sorted = values.to_vec();
    sorted.sort_by(|a, b| a.partial_cmp(b).unwrap_or(std::cmp::Ordering::Equal));
    let idx = ((sorted.len() as f64 - 1.0) * p.clamp(0.0, 1.0)).round() as usize;
    sorted[idx]
}

// ------------------------------------------------------- Corpus sintetis

/// Sintesis ucapan mainan yang deterministik: tiap suku kata = nada
/// formant (fundamental + harmonik) dengan selubung amplitudo.
/// Bukan suara manusia — hanya corpus terukur untuk membuktikan
/// pipeline VAD/DTW/WER/false-wake bekerja dan regresi terdeteksi.
/// Angka dari corpus ini tidak boleh diklaim sebagai WER manusia.
pub mod synth {
    use super::Rng;

    pub const SAMPLE_RATE: u32 = 16_000;

    fn syllable_freq(syllable: &str) -> (f32, f32) {
        // Hash suku kata -> pasangan formant stabil per suku kata.
        let mut h = 2166136261u32;
        for b in syllable.bytes() {
            h = (h ^ b as u32).wrapping_mul(16777619);
        }
        let f1 = 250.0 + (h % 500) as f32;
        let f2 = 700.0 + ((h >> 9) % 1400) as f32;
        (f1, f2)
    }

    /// Render frasa "se-mar bu-ka chro-me" (suku kata pisah '-',
    /// kata pisah ' ') menjadi PCM16 dengan variasi seed: tempo,
    /// pitch pembicara, volume, dan derau pada SNR tertentu.
    pub fn render(phrase: &str, seed: u64, snr_db: Option<f32>) -> Vec<i16> {
        let mut rng = Rng::new(seed);
        let pitch = rng.range_f32(0.92, 1.08);
        let tempo = rng.range_f32(0.88, 1.14);
        let gain = rng.range_f32(0.55, 0.95);
        let mut out: Vec<f32> = Vec::new();
        let silence = |out: &mut Vec<f32>, ms: f32| {
            out.extend(std::iter::repeat_n(
                0.0,
                (SAMPLE_RATE as f32 * ms / 1000.0) as usize,
            ));
        };
        silence(&mut out, 60.0);
        for (wi, word) in phrase.split_whitespace().enumerate() {
            if wi > 0 {
                silence(&mut out, 110.0 * tempo);
            }
            for syllable in word.split('-') {
                let (f1, f2) = syllable_freq(syllable);
                let dur_ms = 150.0 * tempo * rng.range_f32(0.9, 1.1);
                let n = (SAMPLE_RATE as f32 * dur_ms / 1000.0) as usize;
                let f0 = 120.0 * pitch;
                for i in 0..n {
                    let t = i as f32 / SAMPLE_RATE as f32;
                    let env = (std::f32::consts::PI * i as f32 / n as f32).sin().powi(2);
                    let v = 0.55 * (2.0 * std::f32::consts::PI * f0 * t).sin()
                        + 0.35 * (2.0 * std::f32::consts::PI * f1 * pitch * t).sin()
                        + 0.25 * (2.0 * std::f32::consts::PI * f2 * pitch * t).sin()
                        + 0.10 * (2.0 * std::f32::consts::PI * f0 * 3.0 * t).sin();
                    out.push(v * env * gain);
                }
                silence(&mut out, 25.0 * tempo);
            }
        }
        silence(&mut out, 60.0);
        if let Some(snr) = snr_db {
            let signal_power: f32 =
                out.iter().map(|x| x * x).sum::<f32>() / out.len().max(1) as f32;
            let noise_power = signal_power / 10f32.powf(snr / 10.0);
            let sigma = noise_power.sqrt();
            for x in &mut out {
                // Derau gaussian kasar dari jumlah uniform.
                let g: f32 = (0..4).map(|_| rng.next_f32() - 0.5).sum::<f32>() / 2.0;
                *x += g * sigma * 1.7;
            }
        }
        out.iter()
            .map(|x| (x.clamp(-1.0, 1.0) * 32767.0) as i16)
            .collect()
    }

    /// Derau ambient (kipas/ruangan) selama `seconds`, ber-seed.
    pub fn ambient(seconds: f32, seed: u64, level: f32) -> Vec<i16> {
        let mut rng = Rng::new(seed);
        let n = (SAMPLE_RATE as f32 * seconds) as usize;
        let mut last = 0f32;
        (0..n)
            .map(|_| {
                let white = rng.next_f32() * 2.0 - 1.0;
                last = last * 0.92 + white * 0.08; // lowpass kasar
                ((last * level * 6.0).clamp(-1.0, 1.0) * 32767.0) as i16
            })
            .collect()
    }
}
