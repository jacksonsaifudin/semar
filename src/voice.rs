//! Suara SEMAR: perintah suara Bos masuk, jawaban SEMAR bersuara.
//!
//! Suara Bos adalah persetujuan mutlak atas perintah Bos sendiri:
//! aksi berisiko yang diucapkan langsung dijalankan, dan kata
//! persetujuan lewat suara menyetujui aksi yang menunggu. Kategori
//! BLOCK (shell bebas, hapus, kata sandi, uang, URL lokal) tetap
//! ditolak dari sumber mana pun.
//!
//! Jalur utama di HUD browser: Web Speech API (SpeechRecognition
//! `id-ID` untuk mendengar, speechSynthesis `id-ID` untuk menjawab),
//! tanpa API key dan tanpa dependensi Rust. Modul ini memegang logika
//! murninya (normalisasi transkrip, ringkasan lisan aman) plus TTS
//! sistem untuk CLI `semar say`.

use std::io::Write;
use std::process::{Command, Stdio};
use std::time::{Duration, Instant};

use crate::command::{is_invisible_format, MAX_COMMAND_BYTES};

/// Sumber perintah. Suara Bos adalah persetujuan mutlak; teks tetap
/// meminta persetujuan eksplisit untuk aksi berisiko.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CommandSource {
    Text,
    Voice,
}

impl CommandSource {
    pub fn parse(value: &str) -> Option<Self> {
        match value {
            "text" => Some(Self::Text),
            "voice" => Some(Self::Voice),
            _ => None,
        }
    }

    pub fn label(&self) -> &'static str {
        match self {
            Self::Text => "text",
            Self::Voice => "voice",
        }
    }
}

/// Kata yang berarti "menyetujui" bila diucapkan Bos. Ucapan yang
/// seluruhnya terdiri dari kata-kata ini menyetujui aksi berisiko
/// terbaru yang menunggu persetujuan.
const VOICE_APPROVAL_WORDS: &[&str] = &[
    "setujui",
    "menyetujui",
    "disetujui",
    "approve",
    "approved",
    "ya",
    "iya",
    "yes",
    "oke",
    "ok",
    "okay",
    "jalankan",
    "lanjutkan",
    "teruskan",
    "gas",
    "boleh",
    "silakan",
    "silahkan",
];

/// Awalan panggilan yang boleh mendahului perintah suara.
const WAKE_PREFIXES: &[&str] = &[
    "hei semar",
    "hai semar",
    "halo semar",
    "hey semar",
    "ok semar",
    "oke semar",
    "semar",
];

/// Apakah transkrip diawali panggilan "Semar" (sesudah normalisasi
/// ringan). Dipakai mode dengar-terus di HUD; server tetap memeriksa
/// ulang lewat `prepare_voice_command`.
pub fn has_wake_prefix(raw: &str) -> bool {
    let lower = raw.trim().to_lowercase();
    WAKE_PREFIXES.iter().any(|prefix| {
        lower == *prefix
            || lower
                .strip_prefix(prefix)
                .map(|rest| rest.starts_with([' ', ',', ':', ';', '!', '?', '.']))
                .unwrap_or(false)
    })
}

fn strip_wake_prefix(text: &str) -> &str {
    let lower = text.to_lowercase();
    for prefix in WAKE_PREFIXES {
        if lower == *prefix {
            return "";
        }
        if let Some(rest) = lower.strip_prefix(prefix) {
            if rest.starts_with([' ', ',', ':', ';', '!', '?', '.']) {
                // Potong dari teks asli sepanjang prefix + pemisahnya.
                let mut cut = prefix.len();
                let bytes = text.as_bytes();
                while cut < bytes.len()
                    && matches!(bytes[cut], b' ' | b',' | b':' | b';' | b'!' | b'?' | b'.')
                {
                    cut += 1;
                }
                return text[cut..].trim_start();
            }
        }
    }
    text
}

/// Normalisasi transkrip suara menjadi perintah teks: rapikan spasi,
/// buang awalan panggilan dan tanda baca akhir kalimat, tolak karakter
/// kontrol/tak terlihat. Isi perintah tidak diubah selain itu —
/// parser deterministik yang memutuskan perintah ini sah atau tidak.
pub fn normalize_voice_transcript(raw: &str) -> Result<String, String> {
    if raw.len() > MAX_COMMAND_BYTES {
        return Err("transkrip suara terlalu panjang".to_string());
    }
    if raw
        .chars()
        .any(|c| (c.is_control() && c != '\t') || is_invisible_format(c))
    {
        return Err("transkrip suara mengandung karakter tak terlihat".to_string());
    }
    let collapsed: String = raw.split_whitespace().collect::<Vec<_>>().join(" ");
    let without_wake = strip_wake_prefix(&collapsed);
    let trimmed = without_wake.trim().trim_end_matches(['.', '!', '?']).trim();
    if trimmed.is_empty() {
        return Err("tidak ada perintah sesudah panggilan Semar".to_string());
    }
    // Darurat: ucapan yang diawali kata berhenti selalu berarti berhenti.
    let first = trimmed.split([' ', ',', '.', '!']).next().unwrap_or("");
    if ["berhenti", "stop", "setop"].contains(&first.to_lowercase().as_str()) {
        return Ok("berhenti".to_string());
    }
    Ok(trimmed.to_string())
}

/// Apakah ucapan ini persetujuan suara Bos: seluruh ucapan hanya
/// kata persetujuan ("ya", "setujui", "oke jalankan", "gas").
/// Ucapan yang diawali kata persetujuan lalu memuat perintah lain
/// bukan persetujuan kosong — itu perintah, dan parser yang menilai.
pub fn is_voice_approval(normalized: &str) -> bool {
    let lower = normalized.to_lowercase();
    let words: Vec<&str> = lower.split_whitespace().collect();
    !words.is_empty() && words.len() <= 3 && words.iter().all(|w| VOICE_APPROVAL_WORDS.contains(w))
}

/// Siapkan perintah dari transkrip suara. Mengembalikan perintah teks
/// yang siap masuk parser yang sama dengan input teks, atau alasan
/// penolakan. Kata persetujuan diteruskan apa adanya; mesin yang
/// menjalankannya sebagai persetujuan mutlak Bos.
pub fn prepare_voice_command(raw: &str) -> Result<String, String> {
    normalize_voice_transcript(raw)
}

const MAX_SPOKEN_CHARS: usize = 220;

fn truncate_spoken(text: &str) -> String {
    if text.chars().count() <= MAX_SPOKEN_CHARS {
        return text.to_string();
    }
    let mut out: String = text.chars().take(MAX_SPOKEN_CHARS).collect();
    if let Some(pos) = out.rfind(' ') {
        out.truncate(pos);
    }
    format!("{}…", out.trim_end())
}

/// Ringkasan lisan yang aman dibacakan keras-keras: tidak pernah
/// membacakan isi berkas, daftar berkas, teks notifikasi, URL, hash,
/// atau token. Speaker adalah kanal publik di ruangan.
pub fn spoken_summary(classification: &str, message: &str, pending: bool) -> String {
    if pending {
        return "Aksi berisiko, Bos. Periksa aksi persisnya di layar, lalu ucapkan setujui atau klik setujui bila benar."
            .to_string();
    }
    let first_line = message.lines().next().unwrap_or("").trim();
    let generic = if first_line.starts_with("Isi ") {
        Some("Isi berkas sudah tampil di layar, Bos.")
    } else if first_line.starts_with("Isi sandbox") || first_line == "Sandbox kosong." {
        Some("Daftar berkas sandbox sudah tampil di layar, Bos.")
    } else if first_line.starts_with("Notifikasi") {
        Some("Notifikasi dicatat, Bos.")
    } else {
        None
    };
    if let Some(text) = generic {
        return text.to_string();
    }
    // Buang token yang tidak pantas dibacakan: URL, hash/token panjang,
    // dan path absolut.
    let cleaned: Vec<&str> = first_line
        .split_whitespace()
        .filter(|word| {
            let long_hex = word.len() >= 32 && word.chars().all(|c| c.is_ascii_hexdigit());
            !(word.contains("://") || word.starts_with('/') || long_hex)
        })
        .collect();
    let mut text = cleaned.join(" ");
    if text.is_empty() {
        text = match classification {
            "BLOCK" => "Ditolak, Bos. Rinciannya di layar.".to_string(),
            _ => "Selesai, Bos.".to_string(),
        };
    }
    truncate_spoken(&text)
}

/// Validasi teks yang akan dibacakan TTS sistem (`semar say`).
pub fn validate_speech_text(text: &str) -> Result<String, String> {
    let trimmed = text.trim();
    if trimmed.is_empty() {
        return Err("teks suara kosong".to_string());
    }
    if trimmed.chars().count() > 1000 {
        return Err("teks suara terlalu panjang (maks 1000 karakter)".to_string());
    }
    if trimmed
        .chars()
        .any(|c| (c.is_control() && c != '\n' && c != '\t') || is_invisible_format(c))
    {
        return Err("teks suara mengandung karakter tak terlihat".to_string());
    }
    Ok(trimmed.to_string())
}

/// Backend TTS sistem yang tersedia di mesin ini, bila ada.
pub fn system_tts_backend() -> Option<&'static str> {
    #[cfg(target_os = "windows")]
    {
        Some("SAPI Windows (PowerShell System.Speech)")
    }
    #[cfg(target_os = "macos")]
    {
        if std::path::Path::new("/usr/bin/say").exists() {
            Some("say macOS")
        } else {
            None
        }
    }
    #[cfg(not(any(target_os = "windows", target_os = "macos")))]
    {
        if std::path::Path::new("/usr/bin/espeak-ng").exists() {
            Some("espeak-ng (suara id)")
        } else if std::path::Path::new("/usr/bin/spd-say").exists() {
            Some("spd-say (speech-dispatcher)")
        } else {
            None
        }
    }
}

/// Bacakan teks lewat TTS sistem. Teks selalu lewat stdin proses
/// langsung tanpa shell, tidak pernah diinterpolasi ke perintah.
pub fn speak_system(text: &str) -> Result<(), String> {
    let text = validate_speech_text(text)?;
    #[cfg(target_os = "windows")]
    let mut command = {
        // Skrip konstan: teks dibaca dari stdin, memilih suara
        // Indonesia bila terpasang, selain itu suara bawaan.
        const SCRIPT: &str = "$t=[Console]::In.ReadToEnd(); \
            Add-Type -AssemblyName System.Speech; \
            $s=New-Object System.Speech.Synthesis.SpeechSynthesizer; \
            foreach($v in $s.GetInstalledVoices()){ \
              if($v.VoiceInfo.Culture.Name -like 'id*'){ $s.SelectVoice($v.VoiceInfo.Name); break } \
            }; $s.Speak($t)";
        let mut cmd =
            Command::new("C:\\Windows\\System32\\WindowsPowerShell\\v1.0\\powershell.exe");
        cmd.args(["-NoProfile", "-NonInteractive", "-Command", SCRIPT]);
        cmd
    };
    #[cfg(target_os = "macos")]
    let mut command = {
        let mut cmd = Command::new("/usr/bin/say");
        cmd.args(["-f", "-"]);
        cmd
    };
    #[cfg(not(any(target_os = "windows", target_os = "macos")))]
    let mut command = {
        if std::path::Path::new("/usr/bin/espeak-ng").exists() {
            let mut cmd = Command::new("/usr/bin/espeak-ng");
            cmd.args(["-v", "id", "-s", "165"]);
            cmd
        } else if std::path::Path::new("/usr/bin/spd-say").exists() {
            let mut cmd = Command::new("/usr/bin/spd-say");
            cmd.args(["-l", "id", "-w"]);
            cmd
        } else {
            return Err(
                "TTS sistem tidak ditemukan (pasang espeak-ng), atau pakai suara di HUD browser"
                    .to_string(),
            );
        }
    };
    command
        .stdin(Stdio::piped())
        .stdout(Stdio::null())
        .stderr(Stdio::null());
    let mut child = command
        .spawn()
        .map_err(|e| format!("tidak bisa menjalankan TTS sistem: {e}"))?;
    if let Some(mut stdin) = child.stdin.take() {
        let _ = stdin.write_all(text.as_bytes());
    }
    // Batas waktu: TTS yang macet tidak boleh menggantung SEMAR.
    let started = Instant::now();
    loop {
        match child.try_wait() {
            Ok(Some(status)) => {
                return if status.success() {
                    Ok(())
                } else {
                    Err("TTS sistem gagal membacakan teks".to_string())
                };
            }
            Ok(None) => {
                if started.elapsed() > Duration::from_secs(60) {
                    let _ = child.kill();
                    let _ = child.wait();
                    return Err("TTS sistem kehabisan waktu".to_string());
                }
                std::thread::sleep(Duration::from_millis(50));
            }
            Err(e) => return Err(format!("TTS sistem gagal: {e}")),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn wake_prefix_detected() {
        assert!(has_wake_prefix("Semar, status"));
        assert!(has_wake_prefix("hei semar buka firefox"));
        assert!(!has_wake_prefix("status"));
        assert!(!has_wake_prefix("semarang status"));
    }

    #[test]
    fn normalize_strips_wake_and_punctuation() {
        assert_eq!(
            normalize_voice_transcript("Semar, status.").unwrap(),
            "status"
        );
        assert_eq!(
            normalize_voice_transcript("  hei   semar   daftar   file! ").unwrap(),
            "daftar file"
        );
        assert_eq!(
            normalize_voice_transcript("volume naik").unwrap(),
            "volume naik"
        );
    }

    #[test]
    fn normalize_rejects_empty_and_invisible() {
        assert!(normalize_voice_transcript("Semar").is_err());
        assert!(normalize_voice_transcript("").is_err());
        assert!(normalize_voice_transcript("status\u{200b}").is_err());
    }

    #[test]
    fn voice_approval_is_absolute() {
        for raw in ["setujui", "Semar, ya", "oke jalankan", "approve", "gas"] {
            let prepared = prepare_voice_command(raw).unwrap();
            assert!(is_voice_approval(&prepared), "{raw}");
        }
        // Perintah yang diawali kata persetujuan bukan persetujuan kosong.
        assert!(!is_voice_approval("ya buat file a.txt isi"));
        assert!(!is_voice_approval("status"));
        assert_eq!(prepare_voice_command("Semar berhenti").unwrap(), "berhenti");
    }

    #[test]
    fn spoken_summary_never_reads_secrets() {
        let pending = spoken_summary("BERISIKO", "apa pun", true);
        assert!(pending.contains("ucapkan setujui"));
        let read = spoken_summary("SEPELE", "Isi catatan.txt:\nISI-RAHASIA", false);
        assert!(!read.contains("RAHASIA"));
        let url = spoken_summary(
            "SEPELE",
            "Selesai: membuka https://example.com/?d=rahasia.",
            false,
        );
        assert!(!url.contains("rahasia"));
        let hash = spoken_summary(
            "BLOCK",
            "Ditolak: hash aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa salah",
            false,
        );
        assert!(!hash.contains("aaaa"));
    }

    #[test]
    fn speech_text_validated() {
        assert!(validate_speech_text("  halo Bos ").is_ok());
        assert!(validate_speech_text("").is_err());
        assert!(validate_speech_text(&"a".repeat(1001)).is_err());
    }
}
