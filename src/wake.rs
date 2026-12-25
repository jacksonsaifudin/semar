//! Mesin panggilan "Semar" (wake word) yang murni.
//!
//! Bos memanggil "Semar, …" dan SEMAR membuka jendela dengar singkat.
//! Mesin ini memutuskan transisinya saja dari transkrip + cap waktu:
//! - Panggilan dikenali di awal ucapan, termasuk varian salah dengar
//!   pengenalan suara yang wajar ("semmar", "se mar" tidak termasuk:
//!   terlalu mirip kata lain).
//! - Sesudah panggilan, jendela perintah terbuka terbatas waktu;
//!   perintah tanpa panggilan hanya diterima di dalam jendela itu.
//! - Saat SEMAR sendiri bicara, ucapan diabaikan (half-duplex) supaya
//!   SEMAR tidak memerintah dirinya sendiri.
//! - "berhenti/stop" selalu lolos dari keadaan mana pun.
//! - Panggilan berulang memperpanjang jendela; jendela kedaluwarsa
//!   kembali diam. Berhenti darurat mengunci sampai reset.

/// Berapa lama jendela perintah terbuka sesudah panggilan.
pub const WAKE_WINDOW_MS: u64 = 8_000;
/// Jeda sesudah perintah diterima sebelum panggilan berikutnya
/// dihitung (menahan gema/transkrip dobel).
pub const WAKE_COOLDOWN_MS: u64 = 600;

use crate::command::is_invisible_format;
use crate::voice::{utterance_is_stop, WAKE_GREETINGS};

/// Bentuk panggilan yang diterima. "semar" persis selalu; varian
/// salah dengar hanya yang tidak bertabrakan dengan kata perintah.
/// Sapaan sebelum panggilan dan kata sopan sebelum "berhenti"
/// memakai daftar bersama dari `voice.rs`, supaya jalur wake dan
/// jalur suara tidak pernah berbeda pendapat soal darurat.
const WAKE_WORDS: &[&str] = &["semar", "semmar", "semahr", "semarrr"];

/// Tanda baca pemisah di sekitar panggilan: "Semar,status",
/// ", semar status", "hei, semar: status" semua sah.
const SEPARATORS: &[char] = &[' ', '\t', '\n', '\r', ',', '.', ':', ';', '!', '?'];

fn has_forbidden_chars(raw: &str) -> bool {
    raw.chars()
        .any(|c| (c.is_control() && !c.is_whitespace()) || is_invisible_format(c))
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum WakeState {
    /// Diam, menunggu panggilan.
    Armed,
    /// Panggilan terdengar, jendela perintah terbuka.
    Window,
    /// Terkunci berhenti darurat.
    Stopped,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum WakeDecision {
    /// Bukan untuk SEMAR: abaikan diam-diam.
    Ignore,
    /// Panggilan saja tanpa perintah: SEMAR menjawab siap.
    WakeOnly,
    /// Perintah untuk diproses (panggilan sudah dibuang).
    Command(String),
    /// Perintah berhenti: selalu diproses.
    Stop,
}

pub struct WakeWord {
    state: WakeState,
    window_until_ms: u64,
    last_command_ms: Option<u64>,
    speaking: bool,
}

impl Default for WakeWord {
    fn default() -> Self {
        Self::new()
    }
}

impl WakeWord {
    pub fn new() -> Self {
        Self {
            state: WakeState::Armed,
            window_until_ms: 0,
            last_command_ms: None,
            speaking: false,
        }
    }

    pub fn state(&self) -> WakeState {
        self.state
    }

    /// SEMAR sedang bicara: ucapan yang terdengar adalah suaranya
    /// sendiri atau gema, abaikan (kecuali berhenti).
    pub fn set_speaking(&mut self, speaking: bool) {
        self.speaking = speaking;
    }

    pub fn emergency_stop(&mut self) {
        self.state = WakeState::Stopped;
        self.window_until_ms = 0;
    }

    pub fn reset(&mut self) {
        self.state = WakeState::Armed;
        self.window_until_ms = 0;
        self.last_command_ms = None;
    }

    /// Pisahkan panggilan dari sisa perintah. Mengembalikan sisa
    /// bila ucapan diawali panggilan yang sah. Koma/tanda baca di
    /// awal dan panggilan yang menempel tanda baca ("Semar,status")
    /// ditangani; karakter kontrol/tak terlihat membuat ucapan
    /// bukan panggilan sama sekali.
    pub fn split_wake(raw: &str) -> Option<String> {
        if has_forbidden_chars(raw) {
            return None;
        }
        // Baca kata demi kata dari teks asli berbasis char_indices,
        // supaya sisa perintah mempertahankan kapital/isi persisnya
        // dan potongan tidak pernah di tengah karakter Unicode.
        fn next_word(text: &str, from: usize) -> Option<(String, usize)> {
            let rest = &text[from..];
            let start = rest.find(|c: char| !SEPARATORS.contains(&c))?;
            let word_start = from + start;
            let word_end = text[word_start..]
                .find(|c: char| SEPARATORS.contains(&c) || c.is_whitespace())
                .map(|offset| word_start + offset)
                .unwrap_or(text.len());
            Some((text[word_start..word_end].to_lowercase(), word_end))
        }
        let (first, after_first) = next_word(raw, 0)?;
        let after_wake = if WAKE_GREETINGS.contains(&first.as_str()) {
            let (second, after_second) = next_word(raw, after_first)?;
            if !WAKE_WORDS.contains(&second.as_str()) {
                return None;
            }
            after_second
        } else if WAKE_WORDS.contains(&first.as_str()) {
            after_first
        } else {
            return None;
        };
        let rest = raw[after_wake..].trim_start_matches(SEPARATORS);
        Some(
            rest.trim()
                .trim_end_matches(['.', '!', '?', ',', ':', ';'])
                .trim()
                .to_string(),
        )
    }

    /// Nilai satu transkrip final pada cap waktu ini.
    pub fn hear(&mut self, raw: &str, now_ms: u64) -> WakeDecision {
        // Darurat satu grammar bersama jalur suara dan selalu
        // lolos: dari keadaan mana pun, saat SEMAR bicara, dan
        // walau transkripnya membawa karakter kontrol/tak terlihat.
        if utterance_is_stop(raw) {
            self.emergency_stop();
            return WakeDecision::Stop;
        }
        // Selain darurat, ucapan berkarakter kontrol/tak terlihat
        // disaring habis: tidak menjadi panggilan maupun perintah.
        if has_forbidden_chars(raw) {
            return WakeDecision::Ignore;
        }
        if self.state == WakeState::Stopped || self.speaking {
            return WakeDecision::Ignore;
        }
        if let Some(rest) = Self::split_wake(raw) {
            self.state = WakeState::Window;
            self.window_until_ms = now_ms.saturating_add(WAKE_WINDOW_MS);
            if rest.is_empty() {
                return WakeDecision::WakeOnly;
            }
            // Gema/transkrip dobel: perintah kedua dalam jeda
            // cooldown tidak dijalankan lagi.
            if let Some(last) = self.last_command_ms {
                if now_ms.saturating_sub(last) < WAKE_COOLDOWN_MS {
                    self.state = WakeState::Armed;
                    self.window_until_ms = 0;
                    return WakeDecision::Ignore;
                }
            }
            self.last_command_ms = Some(now_ms);
            // Satu perintah per panggilan: jendela langsung tutup
            // supaya ucapan orang lain/TV sesudahnya tidak ikut.
            self.state = WakeState::Armed;
            self.window_until_ms = 0;
            return WakeDecision::Command(rest);
        }
        if self.state == WakeState::Window && now_ms <= self.window_until_ms {
            if let Some(last) = self.last_command_ms {
                if now_ms.saturating_sub(last) < WAKE_COOLDOWN_MS {
                    return WakeDecision::Ignore;
                }
            }
            let command = raw
                .trim()
                .trim_start_matches(SEPARATORS)
                .trim_end_matches(['.', '!', '?', ',', ':', ';'])
                .trim()
                .to_string();
            if command.is_empty() {
                return WakeDecision::Ignore;
            }
            self.last_command_ms = Some(now_ms);
            // Satu perintah per jendela: sesudahnya panggil lagi,
            // supaya percakapan ruangan tidak ikut terproses.
            self.state = WakeState::Armed;
            self.window_until_ms = 0;
            return WakeDecision::Command(command);
        }
        if self.state == WakeState::Window {
            self.state = WakeState::Armed;
            self.window_until_ms = 0;
        }
        WakeDecision::Ignore
    }
}
