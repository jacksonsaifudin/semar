//! Mesin panggilan "Semar" (wake word) yang murni.
//!
//! Bos memanggil "Semar, …" dan SEMAR membuka jendela dengar singkat.
//! Mesin ini memutuskan transisinya saja dari transkrip + cap waktu:
//! - Panggilan dikenali di awal ucapan, termasuk varian salah dengar
//!   pengenalan suara yang wajar ("semmar"). Salah dengar
//!   kontekstual "smart"/"semart" hanya panggilan bila diikuti
//!   perintah katalog dikenal ("smart buka chrome"); kata Inggris
//!   biasa ("smart tv", "be smart") dan bentuk ambigu tanpa
//!   perintah jelas tidak memicu.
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

use crate::command::{
    is_invisible_format, normalize_command_text, utterance_is_stop, wake_call_rest,
};

fn has_unreadable_chars(raw: &str) -> bool {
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
    /// Riwayat kecil perintah terakhir + cap waktunya: cooldown
    /// menahan pengulangan perintah yang sama (gema transkrip)
    /// termasuk pola A-B-A, perintah berbeda tetap jalan.
    recent_commands: Vec<(String, u64)>,
    /// Cap waktu terbesar yang pernah terlihat: jam yang mundur
    /// tidak mengunci cooldown/jendela, waktu efektif monotonik.
    last_seen_ms: u64,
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
            recent_commands: Vec::new(),
            last_seen_ms: 0,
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
        self.recent_commands.clear();
    }

    /// Apakah perintah ini pengulangan persis perintah terakhir
    /// di dalam jeda cooldown (gema/transkrip dobel).
    fn in_cooldown(&self, command: &str, now_ms: u64) -> bool {
        self.recent_commands.iter().any(|(last, at)| {
            last.eq_ignore_ascii_case(command) && now_ms.saturating_sub(*at) < WAKE_COOLDOWN_MS
        })
    }

    fn record_command(&mut self, command: &str, now_ms: u64) {
        self.recent_commands
            .retain(|(_, at)| now_ms.saturating_sub(*at) < WAKE_COOLDOWN_MS);
        self.recent_commands.push((command.to_string(), now_ms));
        if self.recent_commands.len() > 8 {
            self.recent_commands.remove(0);
        }
    }

    /// Pisahkan panggilan dari sisa perintah. Mengembalikan sisa
    /// bila ucapan diawali panggilan yang sah. Koma/tanda baca di
    /// awal dan panggilan yang menempel tanda baca ("Semar,status")
    /// ditangani; karakter kontrol/tak terlihat membuat ucapan
    /// bukan panggilan sama sekali.
    pub fn split_wake(raw: &str) -> Option<String> {
        if has_unreadable_chars(raw) {
            return None;
        }
        // Satu logika panggilan bersama parser perintah: panggilan
        // persis selalu terlepas (termasuk sendirian -> WakeOnly),
        // "smart"/"semart" hanya bila diikuti perintah dikenal.
        // Sisa perintah dinormalisasi helper bersama yang sama
        // dengan suara/parser: tanda baca akhir dikte dibuang,
        // payload literal persis.
        let (rest, _exact) = wake_call_rest(raw)?;
        if rest.trim().is_empty() {
            return Some(String::new());
        }
        normalize_command_text(rest).ok()
    }

    /// Nilai satu transkrip final pada cap waktu ini.
    pub fn hear(&mut self, raw: &str, now_ms: u64) -> WakeDecision {
        // Jam mundur kecil: waktu efektif monotonik konservatif.
        // Jam mundur besar (koreksi jam): state timing direset
        // supaya cooldown/jendela lama tidak mengunci, tetapi
        // berhenti darurat tidak pernah dibuka oleh jam.
        let now_ms = if self.last_seen_ms.saturating_sub(now_ms) > 2_000 {
            self.recent_commands.clear();
            self.window_until_ms = 0;
            if self.state == WakeState::Window {
                self.state = WakeState::Armed;
            }
            self.last_seen_ms = now_ms;
            now_ms
        } else {
            let effective = now_ms.max(self.last_seen_ms);
            self.last_seen_ms = effective;
            effective
        };
        // Darurat satu grammar bersama jalur suara dan selalu
        // lolos: dari keadaan mana pun, saat SEMAR bicara, dan
        // walau transkripnya membawa karakter kontrol/tak terlihat.
        if utterance_is_stop(raw) {
            self.emergency_stop();
            return WakeDecision::Stop;
        }
        // Selain darurat, ucapan berkarakter kontrol/tak terlihat
        // disaring habis: tidak menjadi panggilan maupun perintah.
        if has_unreadable_chars(raw) {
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
            // Gema/transkrip dobel: pengulangan perintah yang sama
            // dalam jeda cooldown tidak dijalankan lagi; perintah
            // berbeda tetap jalan.
            if self.in_cooldown(&rest, now_ms) {
                self.state = WakeState::Armed;
                self.window_until_ms = 0;
                return WakeDecision::Ignore;
            }
            self.record_command(&rest, now_ms);
            // Satu perintah per panggilan: jendela langsung tutup
            // supaya ucapan orang lain/TV sesudahnya tidak ikut.
            self.state = WakeState::Armed;
            self.window_until_ms = 0;
            return WakeDecision::Command(rest);
        }
        if self.state == WakeState::Window && now_ms <= self.window_until_ms {
            let Ok(command) = normalize_command_text(raw) else {
                return WakeDecision::Ignore;
            };
            if self.in_cooldown(&command, now_ms) {
                return WakeDecision::Ignore;
            }
            self.record_command(&command, now_ms);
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
