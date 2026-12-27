//! Mesin keadaan tahan-untuk-bicara (push-to-talk) yang murni.
//!
//! Bos menahan tombol untuk bicara dan melepasnya untuk berhenti.
//! Mesin ini memutuskan transisinya saja — kapan mulai mendengar,
//! kapan berhenti, mana tekanan yang cuma pantulan (debounce), dan
//! bagaimana berhenti darurat memotong semuanya — tanpa mikrofon,
//! tanpa jam dinding: pemanggil memberi cap waktu milidetik.
//!
//! Aturannya:
//! - Tekan saat diam: mulai mendengar.
//! - Lepas sebelum tahan minimum (`min_hold_ms`): dengar dibatalkan
//!   (`StopReason::TooShort`); transkrip apa pun dari tekanan itu
//!   wajib dibuang pemanggil, tidak pernah menjadi perintah.
//! - Lepas saat mendengar sesudah tahan minimum: berhenti dan
//!   transkripnya boleh menjadi perintah.
//! - Tekan berulang saat mendengar: diabaikan.
//! - Tekan terlalu cepat sesudah lepas: pantulan, diabaikan.
//! - Mendengar melewati batas maksimum: berhenti sendiri.
//! - Berhenti darurat memotong dari keadaan mana pun dan mengunci
//!   sampai reset eksplisit.

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PttState {
    Idle,
    Listening,
    /// Terkunci oleh berhenti darurat sampai reset.
    Stopped,
}

impl PttState {
    /// Nama keadaan visual HUD (wayang sederhana): diam, dengar,
    /// berhenti.
    pub fn visual(&self) -> &'static str {
        match self {
            PttState::Idle => "idle",
            PttState::Listening => "dengar",
            PttState::Stopped => "berhenti",
        }
    }

    pub fn label(&self) -> &'static str {
        match self {
            PttState::Idle => "Semar diam, siap mendengar",
            PttState::Listening => "Semar mendengar",
            PttState::Stopped => "Semar berhenti darurat",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PttEvent {
    Press,
    Release,
    /// Berhenti darurat: memotong dengar seketika dan mengunci.
    Stop,
    /// Reset sesudah berhenti darurat.
    Reset,
    /// Denyut berkala untuk memeriksa batas maksimum mendengar.
    Tick,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum StopReason {
    /// Dilepas sesudah tahan minimum: transkrip boleh diproses.
    Released,
    /// Dilepas sebelum tahan minimum: tekanan terlalu singkat,
    /// dengar dibatalkan dan transkripnya wajib dibuang — tidak
    /// boleh menjadi perintah.
    TooShort,
    Timeout,
    Emergency,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PttEffect {
    None,
    StartListening,
    StopListening(StopReason),
    /// Pantulan tombol / tekanan yang tidak mengubah apa pun.
    Ignored,
    EmergencyStop,
    ResetDone,
}

pub struct PushToTalk {
    state: PttState,
    listening_since_ms: u64,
    last_release_ms: Option<u64>,
    debounce_ms: u64,
    min_hold_ms: u64,
    max_listen_ms: u64,
}

impl Default for PushToTalk {
    fn default() -> Self {
        Self::new(150, 50, 30_000)
    }
}

impl PushToTalk {
    pub fn new(debounce_ms: u64, min_hold_ms: u64, max_listen_ms: u64) -> Self {
        Self {
            state: PttState::Idle,
            listening_since_ms: 0,
            last_release_ms: None,
            debounce_ms,
            min_hold_ms,
            max_listen_ms,
        }
    }

    pub fn state(&self) -> PttState {
        self.state
    }

    pub fn is_listening(&self) -> bool {
        self.state == PttState::Listening
    }

    /// Berapa lama sudah mendengar pada cap waktu ini (0 bila tidak).
    pub fn listening_for_ms(&self, now_ms: u64) -> u64 {
        if self.state == PttState::Listening {
            now_ms.saturating_sub(self.listening_since_ms)
        } else {
            0
        }
    }

    pub fn handle(&mut self, event: PttEvent, now_ms: u64) -> PttEffect {
        match event {
            PttEvent::Stop => {
                let was = self.state;
                self.state = PttState::Stopped;
                if was == PttState::Listening {
                    PttEffect::StopListening(StopReason::Emergency)
                } else {
                    PttEffect::EmergencyStop
                }
            }
            PttEvent::Reset => {
                if self.state == PttState::Stopped {
                    self.state = PttState::Idle;
                    self.last_release_ms = None;
                    PttEffect::ResetDone
                } else {
                    PttEffect::Ignored
                }
            }
            PttEvent::Press => match self.state {
                PttState::Stopped => PttEffect::Ignored,
                PttState::Listening => PttEffect::Ignored,
                PttState::Idle => {
                    if let Some(released) = self.last_release_ms {
                        if now_ms < released {
                            // Jam mundur sesudah lepas (koreksi jam):
                            // cap lepas lama tidak lagi bisa
                            // membuktikan pantulan. Lupakan debounce
                            // itu; menahannya akan mengunci tombol
                            // sampai jam mengejar cap lama.
                            self.last_release_ms = None;
                        } else if now_ms - released < self.debounce_ms {
                            return PttEffect::Ignored;
                        }
                    }
                    self.state = PttState::Listening;
                    self.listening_since_ms = now_ms;
                    PttEffect::StartListening
                }
            },
            PttEvent::Release => match self.state {
                PttState::Listening => {
                    // Lepas sebelum tahan minimum = batal dengar
                    // tanpa perintah, bukan macet mendengar sampai
                    // batas maksimum dan bukan perintah dari
                    // ketukan tak sengaja. Cap waktu yang mundur
                    // juga tidak membuktikan tahan minimum.
                    let held_ms = now_ms.saturating_sub(self.listening_since_ms);
                    self.state = PttState::Idle;
                    self.last_release_ms = Some(now_ms);
                    if held_ms < self.min_hold_ms {
                        PttEffect::StopListening(StopReason::TooShort)
                    } else {
                        PttEffect::StopListening(StopReason::Released)
                    }
                }
                _ => PttEffect::Ignored,
            },
            PttEvent::Tick => {
                if self.state == PttState::Listening
                    && now_ms.saturating_sub(self.listening_since_ms) >= self.max_listen_ms
                {
                    // Batas maksimum yang lebih kecil dari tahan
                    // minimum tetap tidak menghasilkan perintah.
                    let held_ms = now_ms.saturating_sub(self.listening_since_ms);
                    self.state = PttState::Idle;
                    self.last_release_ms = Some(now_ms);
                    if held_ms < self.min_hold_ms {
                        PttEffect::StopListening(StopReason::TooShort)
                    } else {
                        PttEffect::StopListening(StopReason::Timeout)
                    }
                } else {
                    PttEffect::None
                }
            }
        }
    }
}
