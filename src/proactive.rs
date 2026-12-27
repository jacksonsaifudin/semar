//! Saran proaktif deterministik (pola PITCH), murni.
//!
//! SEMAR boleh *menyarankan*, tidak pernah mengeksekusi sendiri:
//! keluaran modul ini hanya [`Suggestion`] berisi teks. Tidak ada
//! callback, tidak ada jalur aksi — pengguna yang memutuskan dan
//! memerintah lewat jalur perintah biasa.
//!
//! Skor trigger: `urgensi × keyakinan × manfaat × bobot_kategori
//! − biaya`, semua masukan 0..1 dan dijepit. Keputusan murni dari
//! masukan + keadaan yang eksplisit (cap waktu dan menit-hari
//! diberikan pemanggil, modul tidak membaca jam), sehingga hasil
//! yang sama selalu menghasilkan keputusan yang sama.
//!
//! Penjaga kebisingan:
//! - **Cooldown per kategori**: sesudah kartu/suara tampil, kategori
//!   yang sama diam selama cooldown (bawaan 30 menit), kecuali
//!   trigger kritis.
//! - **Quiet hours**: pada jam tenang tingkat dibatasi badge;
//!   kritis boleh naik ke kartu, tidak pernah ke suara.
//! - **Eskalasi bertahap**: badge → kartu → suara, naik paling
//!   banyak satu tingkat per evaluasi trigger yang sama dan hanya
//!   sesudah jeda eskalasi. Suara tidak pernah jadi tingkat pertama.
//! - **Belajar accept/dismiss**: bobot per kategori bergerak
//!   terbatas (±, dijepit 0,5..1,5); dismiss memperpanjang cooldown
//!   kategori itu. Cold start netral (bobot 1,0).

use std::collections::BTreeMap;

/// Ambang skor untuk badge (penanda diam di tray/HUD).
pub const BADGE_MIN: f32 = 0.12;
/// Ambang skor untuk kartu saran yang terlihat.
pub const CARD_MIN: f32 = 0.30;
/// Ambang skor untuk saran bersuara.
pub const VOICE_MIN: f32 = 0.55;
/// Cooldown bawaan per kategori sesudah kartu/suara: 30 menit.
pub const DEFAULT_COOLDOWN_MS: u64 = 30 * 60 * 1_000;
/// Jeda minimum antar-eskalasi trigger yang sama: 5 menit.
pub const ESCALATION_INTERVAL_MS: u64 = 5 * 60 * 1_000;
/// Bobot belajar dijepit ke rentang ini.
pub const WEIGHT_MIN: f32 = 0.5;
pub const WEIGHT_MAX: f32 = 1.5;
const ACCEPT_STEP: f32 = 0.05;
const DISMISS_STEP: f32 = 0.08;

fn clamp01(v: f32) -> f32 {
    if v.is_nan() {
        0.0
    } else {
        v.clamp(0.0, 1.0)
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum Level {
    Silent = 0,
    Badge = 1,
    Card = 2,
    Voice = 3,
}

impl Level {
    fn from_score(score: f32) -> Level {
        // Epsilon menelan galat float di batas persis ambang
        // (mis. 0,35 - 0,05 = 0,29999998 padahal maksudnya 0,30).
        let score = score + 1e-6;
        if score >= VOICE_MIN {
            Level::Voice
        } else if score >= CARD_MIN {
            Level::Card
        } else if score >= BADGE_MIN {
            Level::Badge
        } else {
            Level::Silent
        }
    }

    fn one_up(self) -> Level {
        match self {
            Level::Silent => Level::Badge,
            Level::Badge => Level::Card,
            Level::Card => Level::Voice,
            Level::Voice => Level::Voice,
        }
    }
}

/// Jam tenang dalam menit-hari lokal (0..1440). Boleh melintasi
/// tengah malam (mis. 22:00–07:00 = start 1320, end 420).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct QuietHours {
    pub start_min: u16,
    pub end_min: u16,
}

impl Default for QuietHours {
    fn default() -> Self {
        Self {
            start_min: 22 * 60,
            end_min: 7 * 60,
        }
    }
}

impl QuietHours {
    pub fn new(start_min: u16, end_min: u16) -> Self {
        Self {
            start_min: start_min % 1440,
            end_min: end_min % 1440,
        }
    }

    /// Nonaktifkan jam tenang (start == end).
    pub fn none() -> Self {
        Self {
            start_min: 0,
            end_min: 0,
        }
    }

    pub fn contains(&self, minute_of_day: u16) -> bool {
        let m = minute_of_day % 1440;
        if self.start_min == self.end_min {
            return false;
        }
        if self.start_min < self.end_min {
            m >= self.start_min && m < self.end_min
        } else {
            m >= self.start_min || m < self.end_min
        }
    }
}

/// Satu pemicu saran dari pengamat keadaan (baterai, kalender,
/// unduhan selesai, dll). Semua skor 0..1.
#[derive(Debug, Clone, PartialEq)]
pub struct Trigger {
    /// Identitas stabil pemicu ini (untuk eskalasi/dedup).
    pub id: String,
    /// Kategori untuk cooldown + belajar (mis. "baterai", "rapat").
    pub category: String,
    pub title: String,
    pub detail: String,
    pub urgency: f32,
    pub confidence: f32,
    pub benefit: f32,
    /// Biaya mengganggu yang dikurangkan langsung dari skor:
    /// 0 = gratis, nilai lazim 0,0–0,3, 1 = sangat mengganggu.
    pub cost: f32,
    /// Teks aksi yang disarankan, bila ada. Hanya teks untuk
    /// ditampilkan; modul ini tidak menjalankannya.
    pub suggested_action: Option<String>,
}

impl Trigger {
    /// Skor mentah tanpa bobot belajar: u×k×m − biaya.
    pub fn raw_score(&self) -> f32 {
        clamp01(self.urgency) * clamp01(self.confidence) * clamp01(self.benefit)
            - clamp01(self.cost)
    }

    /// Kritis: sangat mendesak dan sangat yakin. Boleh menembus
    /// cooldown dan naik ke kartu di jam tenang (bukan suara).
    pub fn is_critical(&self) -> bool {
        clamp01(self.urgency) >= 0.95 && clamp01(self.confidence) >= 0.90
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Reason {
    BelowThreshold,
    QuietHoursCapped,
    CooldownActive,
    DuplicateSuppressed,
    Escalated,
    CriticalBypass,
    LearnedWeightApplied,
    FirstSighting,
}

/// Saran yang boleh ditampilkan. Mesin selalu mengisi
/// `auto_execute: false`: saran tidak pernah mengeksekusi sendiri
/// dan modul ini tidak punya jalur aksi. Field-nya masih publik
/// hanya demi pemanggil lama di berkas lain yang membacanya
/// langsung (`wave.rs`); pemanggil baru wajib membaca lewat
/// [`Suggestion::auto_execute`] dan tidak pernah memutasinya —
/// begitu pemanggil lama pindah ke getter, field ini diprivatkan.
#[derive(Debug, Clone, PartialEq)]
pub struct Suggestion {
    pub trigger_id: String,
    pub category: String,
    pub level: Level,
    pub score: f32,
    pub title: String,
    pub detail: String,
    pub suggested_action: Option<String>,
    auto_execute: bool,
}

impl Suggestion {
    /// Apakah saran ini boleh mengeksekusi sendiri. Selalu
    /// `false` dari mesin; getter ini jalur baca resmi supaya
    /// field-nya bisa diprivatkan tanpa mengubah pemanggil baru.
    pub fn auto_execute(&self) -> bool {
        self.auto_execute
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct Decision {
    pub level: Level,
    pub score: f32,
    pub reasons: Vec<Reason>,
    pub suggestion: Option<Suggestion>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Feedback {
    Accepted,
    Dismissed,
    /// Dilihat lalu dibiarkan kedaluwarsa: sinyal lemah negatif.
    Ignored,
}

#[derive(Debug, Clone)]
struct CategoryState {
    weight: f32,
    cooldown_until_ms: u64,
    /// Cooldown khusus dismiss: berlaku penuh untuk semua
    /// trigger sekategori, termasuk trigger yang sama yang
    /// sedang dieskalasi. Terpisah dari cooldown tampil biasa
    /// yang memang boleh dilewati eskalasi trigger yang sama.
    dismiss_cooldown_until_ms: u64,
    accepted: u64,
    dismissed: u64,
}

impl Default for CategoryState {
    fn default() -> Self {
        Self {
            weight: 1.0,
            cooldown_until_ms: 0,
            dismiss_cooldown_until_ms: 0,
            accepted: 0,
            dismissed: 0,
        }
    }
}

#[derive(Debug, Clone)]
struct TriggerState {
    level: Level,
    last_shown_ms: u64,
    last_score: f32,
    category: String,
}

pub struct ProactiveEngine {
    quiet: QuietHours,
    cooldown_ms: u64,
    categories: BTreeMap<String, CategoryState>,
    triggers: BTreeMap<String, TriggerState>,
    /// Cap waktu terbesar yang terlihat: jam mundur tidak membuka
    /// cooldown/eskalasi lebih awal.
    last_seen_ms: u64,
    shown_badge: u64,
    shown_card: u64,
    shown_voice: u64,
    suppressed: u64,
}

impl Default for ProactiveEngine {
    fn default() -> Self {
        Self::new(QuietHours::default())
    }
}

impl ProactiveEngine {
    pub fn new(quiet: QuietHours) -> Self {
        Self {
            quiet,
            cooldown_ms: DEFAULT_COOLDOWN_MS,
            categories: BTreeMap::new(),
            triggers: BTreeMap::new(),
            last_seen_ms: 0,
            shown_badge: 0,
            shown_card: 0,
            shown_voice: 0,
            suppressed: 0,
        }
    }

    pub fn with_cooldown_ms(mut self, cooldown_ms: u64) -> Self {
        self.cooldown_ms = cooldown_ms;
        self
    }

    pub fn weight_of(&self, category: &str) -> f32 {
        self.categories
            .get(category)
            .map(|c| c.weight)
            .unwrap_or(1.0)
    }

    pub fn feedback_counts(&self, category: &str) -> (u64, u64) {
        self.categories
            .get(category)
            .map(|c| (c.accepted, c.dismissed))
            .unwrap_or((0, 0))
    }

    pub fn stats(&self) -> (u64, u64, u64, u64) {
        (
            self.shown_badge,
            self.shown_card,
            self.shown_voice,
            self.suppressed,
        )
    }

    /// Skor akhir trigger dengan bobot belajar kategorinya.
    pub fn score_of(&self, trigger: &Trigger) -> f32 {
        let w = self.weight_of(&trigger.category);
        clamp01(trigger.urgency) * clamp01(trigger.confidence) * clamp01(trigger.benefit) * w
            - clamp01(trigger.cost)
    }

    /// Nilai satu trigger pada waktu `now_ms` (monotonik) dan
    /// `minute_of_day` lokal. Mengembalikan tingkat tampil + alasan.
    pub fn evaluate(&mut self, trigger: &Trigger, now_ms: u64, minute_of_day: u16) -> Decision {
        let now = now_ms.max(self.last_seen_ms);
        self.last_seen_ms = now;
        let score = self.score_of(trigger);
        let mut reasons: Vec<Reason> = Vec::new();
        if (self.weight_of(&trigger.category) - 1.0).abs() > f32::EPSILON {
            reasons.push(Reason::LearnedWeightApplied);
        }

        let desired = Level::from_score(score);
        if desired == Level::Silent {
            reasons.push(Reason::BelowThreshold);
            self.suppressed = self.suppressed.saturating_add(1);
            return Decision {
                level: Level::Silent,
                score,
                reasons,
                suggestion: None,
            };
        }

        let critical = trigger.is_critical();

        // Cooldown kategori: trigger lain sekategori diam dulu.
        // Trigger yang sama yang sedang dieskalasi tidak kena
        // cooldown kategorinya sendiri.
        // Id sama tetapi kategori berbeda adalah trigger lain:
        // tidak mewarisi eskalasi/cooldown bypass trigger lama.
        let same_trigger_known = self
            .triggers
            .get(&trigger.id)
            .is_some_and(|t| t.category == trigger.category);
        // Dismiss adalah kata pengguna sendiri: cooldown-nya
        // berlaku penuh, termasuk untuk trigger yang sama dan
        // termasuk yang kritis. Tanpa ini trigger yang baru
        // saja ditolak pengguna dieskalasi ke suara lima menit
        // kemudian lewat jalur eskalasi trigger yang sama.
        let in_dismiss_cooldown = self
            .categories
            .get(&trigger.category)
            .map(|c| now < c.dismiss_cooldown_until_ms)
            .unwrap_or(false);
        if in_dismiss_cooldown {
            reasons.push(Reason::CooldownActive);
            self.suppressed = self.suppressed.saturating_add(1);
            return Decision {
                level: Level::Silent,
                score,
                reasons,
                suggestion: None,
            };
        }
        let in_cooldown = self
            .categories
            .get(&trigger.category)
            .map(|c| now < c.cooldown_until_ms)
            .unwrap_or(false);
        if in_cooldown && !same_trigger_known {
            if critical {
                reasons.push(Reason::CriticalBypass);
            } else {
                reasons.push(Reason::CooldownActive);
                self.suppressed = self.suppressed.saturating_add(1);
                return Decision {
                    level: Level::Silent,
                    score,
                    reasons,
                    suggestion: None,
                };
            }
        }

        // Eskalasi bertahap per trigger.
        let level = match self.triggers.get(&trigger.id) {
            None => {
                reasons.push(Reason::FirstSighting);
                // Tingkat pertama paling tinggi kartu, dan hanya bila
                // skor memang setinggi suara; selain itu badge dulu.
                if desired == Level::Voice {
                    Level::Card
                } else {
                    desired.min(Level::Badge)
                }
            }
            Some(prev) if prev.category != trigger.category => {
                reasons.push(Reason::FirstSighting);
                if desired == Level::Voice {
                    Level::Card
                } else {
                    desired.min(Level::Badge)
                }
            }
            Some(prev) => {
                if desired < prev.level {
                    // Skor turun: tingkat ikut turun sesudah jeda,
                    // bukan bersuara selamanya dari skor lama.
                    if now.saturating_sub(prev.last_shown_ms) < ESCALATION_INTERVAL_MS {
                        reasons.push(Reason::DuplicateSuppressed);
                        self.suppressed = self.suppressed.saturating_add(1);
                        return Decision {
                            level: Level::Silent,
                            score,
                            reasons,
                            suggestion: None,
                        };
                    }
                    desired
                } else if desired == prev.level {
                    if now.saturating_sub(prev.last_shown_ms) < ESCALATION_INTERVAL_MS {
                        reasons.push(Reason::DuplicateSuppressed);
                        self.suppressed = self.suppressed.saturating_add(1);
                        return Decision {
                            level: Level::Silent,
                            score,
                            reasons,
                            suggestion: None,
                        };
                    }
                    prev.level
                } else if now.saturating_sub(prev.last_shown_ms) >= ESCALATION_INTERVAL_MS {
                    reasons.push(Reason::Escalated);
                    prev.level.one_up().min(desired)
                } else {
                    reasons.push(Reason::DuplicateSuppressed);
                    self.suppressed = self.suppressed.saturating_add(1);
                    return Decision {
                        level: Level::Silent,
                        score,
                        reasons,
                        suggestion: None,
                    };
                }
            }
        };

        // Jam tenang membatasi tingkat; kritis mentok kartu.
        let mut level = level;
        if self.quiet.contains(minute_of_day) {
            let cap = if critical { Level::Card } else { Level::Badge };
            if level > cap {
                level = cap;
                reasons.push(Reason::QuietHoursCapped);
                if critical {
                    reasons.push(Reason::CriticalBypass);
                }
            }
        }

        // Catat tampilan + mulai cooldown kategori untuk kartu/suara.
        // Batas keras peta trigger: yang paling lama tampil
        // dilupakan lebih dulu.
        if !self.triggers.contains_key(&trigger.id) && self.triggers.len() >= 1024 {
            if let Some(oldest) = self
                .triggers
                .iter()
                .min_by_key(|(_, t)| t.last_shown_ms)
                .map(|(id, _)| id.clone())
            {
                self.triggers.remove(&oldest);
            }
        }
        self.triggers.insert(
            trigger.id.clone(),
            TriggerState {
                level,
                last_shown_ms: now,
                last_score: score,
                category: trigger.category.clone(),
            },
        );
        if level >= Level::Card {
            let cat = self.categories.entry(trigger.category.clone()).or_default();
            cat.cooldown_until_ms = now.saturating_add(self.cooldown_ms);
        }
        match level {
            Level::Badge => self.shown_badge = self.shown_badge.saturating_add(1),
            Level::Card => self.shown_card = self.shown_card.saturating_add(1),
            Level::Voice => self.shown_voice = self.shown_voice.saturating_add(1),
            Level::Silent => {}
        }

        Decision {
            level,
            score,
            reasons,
            suggestion: Some(Suggestion {
                trigger_id: trigger.id.clone(),
                category: trigger.category.clone(),
                level,
                score,
                title: trigger.title.clone(),
                detail: trigger.detail.clone(),
                suggested_action: trigger.suggested_action.clone(),
                auto_execute: false,
            }),
        }
    }

    /// Belajar dari respons pengguna terhadap saran sekategori.
    /// Bobot bergerak terbatas dan dijepit; dismiss juga
    /// memperpanjang cooldown kategori (pengguna bilang "jangan
    /// ganggu soal ini dulu").
    pub fn record_feedback(&mut self, category: &str, feedback: Feedback, now_ms: u64) {
        let now = now_ms.max(self.last_seen_ms);
        self.last_seen_ms = now;
        let cooldown = self.cooldown_ms;
        if !self.categories.contains_key(category) && self.categories.len() >= 1024 {
            return;
        }
        let cat = self.categories.entry(category.to_string()).or_default();
        match feedback {
            Feedback::Accepted => {
                cat.accepted = cat.accepted.saturating_add(1);
                cat.weight = (cat.weight + ACCEPT_STEP).clamp(WEIGHT_MIN, WEIGHT_MAX);
                cat.cooldown_until_ms = 0;
                cat.dismiss_cooldown_until_ms = 0;
            }
            Feedback::Dismissed => {
                cat.dismissed = cat.dismissed.saturating_add(1);
                cat.weight = (cat.weight - DISMISS_STEP).clamp(WEIGHT_MIN, WEIGHT_MAX);
                cat.cooldown_until_ms = now.saturating_add(cooldown.saturating_mul(2));
                cat.dismiss_cooldown_until_ms = cat.cooldown_until_ms;
            }
            Feedback::Ignored => {
                cat.weight = (cat.weight - DISMISS_STEP / 4.0).clamp(WEIGHT_MIN, WEIGHT_MAX);
            }
        }
    }

    /// Lupakan trigger yang sudah selesai (mis. baterai terisi) supaya
    /// kemunculan berikutnya mulai lagi dari badge.
    pub fn resolve_trigger(&mut self, trigger_id: &str) {
        self.triggers.remove(trigger_id);
    }

    pub fn last_score_of(&self, trigger_id: &str) -> Option<f32> {
        self.triggers.get(trigger_id).map(|t| t.last_score)
    }
}
