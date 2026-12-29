//! Native Offline Whisper Sidecar v2 (Hardened Pure Rust, nol dependensi crate).
//! Perbaikan audit:
//! - Validasi status HTTP `200` (mencegah respons error 500 diparsing sebagai perintah suara)
//! - Probe kesiapan `tunggu_siap()` pasca-spawn (menghindari ConnectionRefused pada request pertama)
//! - Batas `MAX_WAV_SAMPLES` (60 detik @ 16 kHz) anti-OOM & overflow u32
//! - Dekoder escape `\uXXXX` penuh pada `ekstrak_json_field_text`

use std::f32::consts::PI;
use std::io::{Read, Write};
use std::net::{SocketAddr, TcpStream};
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};
use std::thread;
use std::time::{Duration, Instant};

pub const DEFAULT_WHISPER_PORT: u16 = 18081;
pub const SAMPLE_RATE_HZ: u32 = 16_000;
pub const MAX_WAV_SAMPLES: usize = 16_000 * 60; // maks 60 detik mono 16 kHz
const MAX_HTTP_RESPONSE_BYTES: usize = 262_144;

#[derive(Debug, Clone)]
pub struct KonfigWhisper {
    pub bin_path: PathBuf,
    pub model_path: PathBuf,
    pub port: u16,
    pub bahasa: String,
    pub threads: u16,
}

impl KonfigWhisper {
    pub fn dari_runtime_dir(runtime_dir: &Path) -> Self {
        let bin_name = if cfg!(target_os = "windows") {
            "whisper-server.exe"
        } else {
            "whisper-server"
        };
        let bin_path = std::env::var("SEMAR_WHISPER_BIN")
            .map(PathBuf::from)
            .unwrap_or_else(|_| runtime_dir.join(bin_name));
        let model_path = std::env::var("SEMAR_WHISPER_MODEL")
            .map(PathBuf::from)
            .unwrap_or_else(|_| runtime_dir.join("ggml-base.bin"));
        let port = std::env::var("SEMAR_WHISPER_PORT")
            .ok()
            .and_then(|s| s.trim().parse::<u16>().ok())
            .filter(|&p| p >= 1024)
            .unwrap_or(DEFAULT_WHISPER_PORT);
        Self {
            bin_path,
            model_path,
            port,
            bahasa: "id".to_string(),
            threads: 4,
        }
    }

    pub fn alamat_loopback(&self) -> SocketAddr {
        SocketAddr::from(([127, 0, 0, 1], self.port))
    }
}

pub struct SidecarWhisper {
    konfig: KonfigWhisper,
    proses: Option<Child>,
}

impl SidecarWhisper {
    pub fn mulai(konfig: KonfigWhisper) -> Result<Self, String> {
        if !konfig.bin_path.is_file() {
            return Err(format!(
                "biner whisper-server tidak ditemukan di {}",
                konfig.bin_path.display()
            ));
        }
        if !konfig.model_path.is_file() {
            return Err(format!(
                "berkas model Whisper tidak ditemukan di {}",
                konfig.model_path.display()
            ));
        }

        let child = Command::new(&konfig.bin_path)
            .arg("-m")
            .arg(&konfig.model_path)
            .arg("--host")
            .arg("127.0.0.1")
            .arg("--port")
            .arg(konfig.port.to_string())
            .arg("-l")
            .arg(&konfig.bahasa)
            .arg("-t")
            .arg(konfig.threads.to_string())
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .spawn()
            .map_err(|e| format!("gagal menyalakan whisper-server: {e}"))?;

        Ok(Self {
            konfig,
            proses: Some(child),
        })
    }

    /// Menunggu hingga port loopback `whisper-server` menerima koneksi TCP.
    pub fn tunggu_siap(&mut self, batas_tunggu: Duration) -> Result<(), String> {
        let addr = self.alamat();
        let mulai = Instant::now();
        while mulai.elapsed() < batas_tunggu {
            if let Some(c) = self.proses.as_mut() {
                if let Ok(Some(status)) = c.try_wait() {
                    return Err(format!(
                        "whisper-server berhenti dini dengan status {status}"
                    ));
                }
            }
            if TcpStream::connect_timeout(&addr, Duration::from_millis(100)).is_ok() {
                return Ok(());
            }
            thread::sleep(Duration::from_millis(50));
        }
        Err(format!(
            "whisper-server belum siap dalam {} ms di {addr}",
            batas_tunggu.as_millis()
        ))
    }

    pub fn alamat(&self) -> SocketAddr {
        self.konfig.alamat_loopback()
    }

    pub fn hentikan(&mut self) {
        if let Some(mut c) = self.proses.take() {
            let _ = c.kill();
            let _ = c.wait();
        }
    }
}

impl Drop for SidecarWhisper {
    fn drop(&mut self) {
        self.hentikan();
    }
}

/// Mengodekan sampel audio mono 16-bit PCM menjadi berkas WAV RIFF sah di RAM (dibatasi 60 detik).
pub fn encode_pcm16_wav(samples: &[i16], sample_rate: u32) -> Result<Vec<u8>, String> {
    if sample_rate == 0 {
        return Err("sample_rate tidak boleh nol".to_string());
    }
    if samples.len() > MAX_WAV_SAMPLES {
        return Err(format!(
            "durasi audio melebihi batas {} sampel",
            MAX_WAV_SAMPLES
        ));
    }
    let data_len = (samples.len() as u32)
        .checked_mul(2)
        .ok_or_else(|| "ukuran buffer WAV meluap".to_string())?;
    let riff_len = 36u32
        .checked_add(data_len)
        .ok_or_else(|| "ukuran header RIFF meluap".to_string())?;
    let byte_rate = sample_rate.saturating_mul(2);
    let mut out = Vec::with_capacity(44 + data_len as usize);

    out.extend_from_slice(b"RIFF");
    out.extend_from_slice(&riff_len.to_le_bytes());
    out.extend_from_slice(b"WAVE");
    out.extend_from_slice(b"fmt ");
    out.extend_from_slice(&16u32.to_le_bytes());
    out.extend_from_slice(&1u16.to_le_bytes());
    out.extend_from_slice(&1u16.to_le_bytes());
    out.extend_from_slice(&sample_rate.to_le_bytes());
    out.extend_from_slice(&byte_rate.to_le_bytes());
    out.extend_from_slice(&2u16.to_le_bytes());
    out.extend_from_slice(&16u16.to_le_bytes());
    out.extend_from_slice(b"data");
    out.extend_from_slice(&data_len.to_le_bytes());
    for &s in samples {
        out.extend_from_slice(&s.to_le_bytes());
    }
    Ok(out)
}

pub fn hitung_rms_normal(samples: &[i16]) -> f32 {
    if samples.is_empty() {
        return 0.0;
    }
    let mut sum_sq = 0.0_f64;
    for &s in samples {
        let v = (s as f64) / 32768.0;
        sum_sq += v * v;
    }
    (sum_sq / (samples.len() as f64)).sqrt() as f32
}

pub fn ekstrak_sidik_suara_16pita(samples: &[i16], sample_rate: u32) -> [f32; 16] {
    const FREK_PITA: [f32; 16] = [
        120.0, 180.0, 250.0, 340.0, 460.0, 620.0, 820.0, 1080.0, 1400.0, 1800.0, 2300.0, 2900.0,
        3600.0, 4400.0, 5400.0, 6600.0,
    ];
    let mut vec_pita = [0.0_f32; 16];
    let n = samples.len().min(4096);
    if n < 32 || sample_rate == 0 {
        return vec_pita;
    }

    let sr = sample_rate as f32;
    let mut norm_sq = 0.0_f32;
    for (idx, &freq) in FREK_PITA.iter().enumerate() {
        let omega = 2.0 * PI * freq / sr;
        let coeff = 2.0 * omega.cos();
        let mut q1 = 0.0_f32;
        let mut q2 = 0.0_f32;
        for &s in &samples[..n] {
            let x = (s as f32) / 32768.0;
            let q0 = coeff * q1 - q2 + x;
            q2 = q1;
            q1 = q0;
        }
        let power = (q1 * q1 + q2 * q2 - q1 * q2 * coeff).max(0.0);
        let mag = (power / (n as f32)).sqrt();
        vec_pita[idx] = mag;
        norm_sq += mag * mag;
    }

    let norm = norm_sq.sqrt();
    if norm > 1e-6 && norm.is_finite() {
        for v in &mut vec_pita {
            *v /= norm;
        }
    }
    vec_pita
}

pub fn validasi_status_http_200(header: &str) -> Result<(), String> {
    let status_line = header.lines().next().unwrap_or("");
    let mut parts = status_line.split_whitespace();
    let proto = parts.next().unwrap_or("");
    let code = parts.next().unwrap_or("");
    if proto.starts_with("HTTP/1.") && code == "200" {
        Ok(())
    } else {
        Err(format!(
            "whisper-server mengembalikan status non-200: {status_line}"
        ))
    }
}

pub fn transkrip_wav_lokal(
    addr: SocketAddr,
    wav_bytes: &[u8],
    timeout: Duration,
) -> Result<String, String> {
    if !addr.ip().is_loopback() {
        return Err("transkripsi lokal hanya mengizinkan alamat loopback 127.0.0.1".to_string());
    }
    let boundary = "----SemarWhisperBoundary99";
    let mut body = Vec::with_capacity(wav_bytes.len() + 512);
    body.extend_from_slice(
        format!(
            "--{boundary}\r\nContent-Disposition: form-data; name=\"file\"; filename=\"audio.wav\"\r\nContent-Type: audio/wav\r\n\r\n"
        )
        .as_bytes(),
    );
    body.extend_from_slice(wav_bytes);
    body.extend_from_slice(
        format!(
            "\r\n--{boundary}\r\nContent-Disposition: form-data; name=\"response_format\"\r\n\r\njson\r\n--{boundary}--\r\n"
        )
        .as_bytes(),
    );

    let header = format!(
        "POST /inference HTTP/1.1\r\nHost: {addr}\r\nContent-Type: multipart/form-data; boundary={boundary}\r\nContent-Length: {}\r\nConnection: close\r\n\r\n",
        body.len()
    );

    let mut stream = TcpStream::connect_timeout(&addr, timeout)
        .map_err(|e| format!("gagal menghubungi whisper-server lokal: {e}"))?;
    let _ = stream.set_read_timeout(Some(timeout));
    let _ = stream.set_write_timeout(Some(timeout));
    stream
        .write_all(header.as_bytes())
        .and_then(|_| stream.write_all(&body))
        .map_err(|e| format!("gagal mengirim audio ke whisper-server: {e}"))?;

    let mut resp = Vec::new();
    let mut buf = [0u8; 4096];
    loop {
        match stream.read(&mut buf) {
            Ok(0) => break,
            Ok(n) => {
                let sisa = MAX_HTTP_RESPONSE_BYTES.saturating_sub(resp.len());
                resp.extend_from_slice(&buf[..n.min(sisa)]);
                if resp.len() >= MAX_HTTP_RESPONSE_BYTES {
                    break;
                }
            }
            Err(e) => return Err(format!("gagal membaca respons whisper-server: {e}")),
        }
    }

    let text = String::from_utf8_lossy(&resp);
    let (resp_header, body_str) = text
        .split_once("\r\n\r\n")
        .ok_or_else(|| "respons HTTP whisper-server tidak lengkap".to_string())?;
    validasi_status_http_200(resp_header)?;
    ekstrak_json_field_text(body_str)
        .ok_or_else(|| "respons whisper-server tidak memuat field \"text\"".to_string())
}

/// Parser JSON aman untuk `"text": "..."` dengan dukungan escape `\uXXXX`.
pub fn ekstrak_json_field_text(json: &str) -> Option<String> {
    let mut cursor = json;
    while let Some(key_idx) = cursor.find("\"text\"") {
        let after_key = cursor[key_idx + 6..].trim_start();
        if let Some(after_colon) = after_key.strip_prefix(':') {
            let trimmed = after_colon.trim_start();
            let mut chars = trimmed.chars();
            if chars.next() != Some('"') {
                cursor = after_colon;
                continue;
            }
            let mut out = String::new();
            let mut escaped = false;
            while let Some(c) = chars.next() {
                if escaped {
                    match c {
                        'n' => out.push('\n'),
                        'r' => out.push('\r'),
                        't' => out.push('\t'),
                        '"' => out.push('"'),
                        '\\' => out.push('\\'),
                        'u' => {
                            let hex: String = chars.by_ref().take(4).collect();
                            if hex.len() == 4 {
                                if let Ok(cp) = u32::from_str_radix(&hex, 16) {
                                    if let Some(ch) = char::from_u32(cp) {
                                        out.push(ch);
                                    }
                                }
                            }
                        }
                        other => out.push(other),
                    }
                    escaped = false;
                } else if c == '\\' {
                    escaped = true;
                } else if c == '"' {
                    return Some(out.trim().to_string());
                } else {
                    out.push(c);
                }
            }
            return None;
        }
        cursor = &cursor[key_idx + 6..];
    }
    None
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn tolak_http_500_dan_dekode_unicode_json() {
        assert!(validasi_status_http_200("HTTP/1.1 500 Internal Server Error\r\n").is_err());
        assert!(validasi_status_http_200("HTTP/1.1 200 OK\r\n").is_ok());
        let raw = r#"{"text": "Buka caf\u00e9 sekarang"}"#;
        assert_eq!(
            ekstrak_json_field_text(raw).as_deref(),
            Some("Buka café sekarang")
        );
    }

    #[test]
    fn encode_wav_menolak_sample_rate_nol() {
        assert!(encode_pcm16_wav(&[0, 1], 0).is_err());
        let wav = encode_pcm16_wav(&[0, 1000, -1000], 16000).expect("wav sah");
        assert_eq!(&wav[0..4], b"RIFF");
    }
}
