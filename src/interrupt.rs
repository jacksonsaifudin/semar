//! Interupsi suara ala pipeline frame (Pipecat/LiveKit), murni.
//!
//! Tiga mesin deterministik, tanpa jam dinding dan tanpa I/O:
//! - [`FramePipeline`]: setiap putaran ucapan punya `generation_id`
//!   monotonik. Frame dari generasi lama (TTS/STT yang terlambat
//!   tiba sesudah cancel) dibuang, tidak pernah mengubah keadaan
//!   generasi terbaru. Cancel = naikkan generasi + kosongkan antrean,
//!   jadi selesai dalam hitungan mikrodetik di proses yang sama.
//! - [`TurnDetector`]: endpointing dari jeda diam *dan* kelengkapan
//!   kalimat, bukan jeda saja. Kalimat yang menggantung ("buka
//!   chrome dan…") ditunggu lebih lama daripada kalimat tuntas.
//! - [`InterruptController`]: saat SEMAR bicara lalu pengguna
//!   menyela, putuskan apakah itu selaan sungguhan, backchannel
//!   ("hm", "iya"), atau gema suara SEMAR sendiri. Selaan palsu
//!   memulihkan ucapan dari titik terakhir tanpa menggandakan teks
//!   (false-interruption recovery); selaan sungguhan membatalkan
//!   generasi ucapan seketika.
//! - [`WakeGate`]: panggilan "Semar" dua tahap. Tahap 1 skor murah
//!   dari bentuk kata; tahap 2 konfirmasi konteks (keyakinan
//!   akustik, kemiripan pembicara, perintah dikenal sesudahnya).
//!   Kata mirip yang bukan panggilan — semalam, semarang,
//!   sebentar, semangat, semakin, semua — ditolak keras di tahap 1
//!   berapa pun skor akustiknya. Bentuk panggilan diselaraskan
//!   dengan `wake.rs`/`command::wake_call_rest`: persis
//!   semar/semmar/semahr/semarrr (dan panggilan lama muse),
//!   kontekstual smart/semart hanya bila diikuti perintah
//!   dikenal. Perintah berhenti darurat selalu lolos sebelum
//!   penilaian hard negative.
//!
//! Modul ini hanya memutuskan; pemutar TTS dan pengenal suara di
//! lapisan lain yang mengeksekusi keputusannya.

use std::collections::BTreeSet;

// ---------------------------------------------------------------------
// Normalisasi teks bersama
// ---------------------------------------------------------------------

/// Huruf kecil, tanda baca tepi dibuang, spasi diringkas.
/// Tanda baca di tengah kata (mis. "semar,") ikut dibuang per kata.
pub fn normalize(raw: &str) -> String {
    let mut out = String::with_capacity(raw.len());
    for word in raw.split_whitespace() {
        let cleaned: String = word
            .chars()
            .filter(|c| c.is_alphanumeric() || *c == '-')
            .flat_map(|c| c.to_lowercase())
            .collect();
        if cleaned.is_empty() {
            continue;
        }
        if !out.is_empty() {
            out.push(' ');
        }
        out.push_str(&cleaned);
    }
    out
}

fn words(raw: &str) -> Vec<String> {
    normalize(raw)
        .split_whitespace()
        .map(|s| s.to_string())
        .collect()
}

fn clamp01(v: f32) -> f32 {
    if v.is_nan() {
        0.0
    } else {
        v.clamp(0.0, 1.0)
    }
}

// ---------------------------------------------------------------------
// Frame pipeline bergenerasi
// ---------------------------------------------------------------------

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FrameKind {
    Audio,
    TranscriptPartial,
    TranscriptFinal,
    TtsChunk,
    Control,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Frame {
    pub generation_id: u64,
    pub seq: u64,
    pub kind: FrameKind,
    pub text: String,
    pub at_ms: u64,
}

impl Frame {
    pub fn new(
        generation_id: u64,
        seq: u64,
        kind: FrameKind,
        text: impl Into<String>,
        at_ms: u64,
    ) -> Self {
        Self {
            generation_id,
            seq,
            kind,
            text: text.into(),
            at_ms,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PushOutcome {
    Accepted,
    /// Frame generasi lama/future yang tidak dikenal: dibuang.
    DroppedStale,
    /// Seq yang sama sudah pernah diterima di generasi ini.
    DroppedDuplicate,
    /// Antrean/teks frame melewati batas keras: dibuang, bukan
    /// ditumpuk tanpa batas.
    DroppedFull,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct CancelReport {
    /// Generasi yang dibatalkan.
    pub cancelled_generation: u64,
    /// Generasi baru yang sekarang berlaku.
    pub new_generation: u64,
    /// Frame antre yang ikut dibuang.
    pub dropped_pending: usize,
}

/// Antrean frame satu arah dengan penjaga generasi.
///
/// Invarian:
/// - `generation_id` hanya naik, tidak pernah turun atau dipakai ulang.
/// - Frame yang diterima selalu bergenerasi sama dengan generasi kini.
/// - Sesudah [`FramePipeline::cancel`], semua frame generasi lama
///   yang masih melayang di pipeline lain menjadi basi dan dibuang.
pub struct FramePipeline {
    generation_id: u64,
    pending: Vec<Frame>,
    seen_seq: BTreeSet<u64>,
    accepted: u64,
    dropped_stale: u64,
    dropped_duplicate: u64,
    cancels: u64,
}

impl Default for FramePipeline {
    fn default() -> Self {
        Self::new()
    }
}

impl FramePipeline {
    pub fn new() -> Self {
        Self {
            generation_id: 1,
            pending: Vec::new(),
            seen_seq: BTreeSet::new(),
            accepted: 0,
            dropped_stale: 0,
            dropped_duplicate: 0,
            cancels: 0,
        }
    }

    pub fn generation_id(&self) -> u64 {
        self.generation_id
    }

    pub fn pending_len(&self) -> usize {
        self.pending.len()
    }

    pub fn stats(&self) -> (u64, u64, u64, u64) {
        (
            self.accepted,
            self.dropped_stale,
            self.dropped_duplicate,
            self.cancels,
        )
    }

    /// Mulai generasi baru tanpa membatalkan (putaran normal berikutnya).
    /// Antrean lama dibuang karena milik putaran sebelumnya.
    pub fn begin_generation(&mut self) -> u64 {
        self.generation_id = self.generation_id.saturating_add(1);
        self.pending.clear();
        self.seen_seq.clear();
        self.generation_id
    }

    pub fn push(&mut self, frame: Frame) -> PushOutcome {
        if frame.generation_id != self.generation_id {
            self.dropped_stale = self.dropped_stale.saturating_add(1);
            return PushOutcome::DroppedStale;
        }
        // Batas keras antrean + teks: produsen frame yang banjir
        // tidak boleh menghabiskan memori proses.
        if self.pending.len() >= 1024 || frame.text.len() > 8192 {
            return PushOutcome::DroppedFull;
        }
        if !self.seen_seq.insert(frame.seq) {
            self.dropped_duplicate = self.dropped_duplicate.saturating_add(1);
            return PushOutcome::DroppedDuplicate;
        }
        // Jendela dedup terbatas: seq tertua dilupakan.
        while self.seen_seq.len() > 8192 {
            self.seen_seq.pop_first();
        }
        self.accepted = self.accepted.saturating_add(1);
        self.pending.push(frame);
        PushOutcome::Accepted
    }

    /// Ambil semua frame antre terurut seq (frame bisa tiba terbalik).
    pub fn drain(&mut self) -> Vec<Frame> {
        let mut out = std::mem::take(&mut self.pending);
        out.sort_by_key(|f| f.seq);
        out
    }

    /// Batalkan generasi kini seketika: generasi naik sehingga frame
    /// lama yang masih melayang otomatis basi, antrean dikosongkan.
    /// Idempoten secara efek: cancel beruntun hanya menaikkan generasi
    /// dan tidak menghidupkan kembali frame apa pun.
    pub fn cancel(&mut self) -> CancelReport {
        let cancelled = self.generation_id;
        let dropped = self.pending.len();
        self.generation_id = self.generation_id.saturating_add(1);
        self.pending.clear();
        self.seen_seq.clear();
        self.cancels = self.cancels.saturating_add(1);
        CancelReport {
            cancelled_generation: cancelled,
            new_generation: self.generation_id,
            dropped_pending: dropped,
        }
    }

    /// Apakah frame ini masih berlaku untuk generasi kini.
    pub fn is_current(&self, generation_id: u64) -> bool {
        generation_id == self.generation_id
    }
}

// ---------------------------------------------------------------------
// Turn detector (endpointing)
// ---------------------------------------------------------------------

/// Jeda diam minimum untuk kalimat yang sudah tuntas.
pub const ENDPOINT_SILENCE_COMPLETE_MS: u64 = 700;
/// Jeda diam untuk kalimat menggantung sebelum tetap ditutup.
pub const ENDPOINT_SILENCE_INCOMPLETE_MS: u64 = 1_600;
/// Di bawah ini ucapan tidak pernah ditutup, seberapa tuntas pun.
pub const ENDPOINT_MIN_SILENCE_MS: u64 = 350;

const TRAILING_INCOMPLETE: &[&str] = &[
    "dan", "tapi", "tetapi", "karena", "yang", "di", "ke", "dari", "untuk", "dengan", "atau",
    "lalu", "terus", "kalau", "jika", "supaya", "agar", "sambil", "sebelum", "sesudah", "setelah",
    "nya", "pun", "juga", "sama", "pada", "dalam", "bahwa", "bersama",
];

const QUESTION_STARTERS: &[&str] = &[
    "apa",
    "apakah",
    "siapa",
    "kapan",
    "di",
    "mana",
    "dimana",
    "kenapa",
    "mengapa",
    "bagaimana",
    "berapa",
    "bisakah",
    "bolehkah",
];

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TurnDecision {
    /// Pengguna masih bicara / jeda terlalu pendek.
    Continue,
    /// Kalimat tuntas dan jeda cukup: giliran selesai.
    Endpoint,
    /// Kalimat menggantung tetapi jeda sudah sangat lama: tutup juga
    /// supaya asisten tidak menunggu selamanya.
    EndpointForced,
}

/// Skor kelengkapan kalimat 0..1 dari bentuk teks saja.
pub fn completeness_score(text: &str) -> f32 {
    let raw = text.trim();
    if raw.is_empty() {
        return 0.0;
    }
    let ws = words(raw);
    if ws.is_empty() {
        return 0.0;
    }
    let mut score: f32 = 0.45;
    // Panjang wajar menaikkan keyakinan kalimat utuh.
    score += (ws.len().min(8) as f32) * 0.04;
    // Tanda akhir kalimat dari pengenal suara.
    if raw.ends_with(['.', '!', '?']) {
        score += 0.30;
    }
    // Perintah diawali kata kerja dikenal: tuntas walau pendek
    // ("buka chrome" dua kata sudah perintah utuh).
    if COMMAND_VERBS.contains(&ws[0].as_str()) {
        score += 0.20;
    }
    // Kata tanya di awal + minimal 3 kata: pertanyaan utuh walau
    // tanpa tanda tanya.
    if ws.len() >= 3 && QUESTION_STARTERS.contains(&ws[0].as_str()) {
        score += 0.15;
    }
    // Berakhir kata sambung/kata depan: jelas menggantung.
    // (ini/itu/atas/bawah tidak di daftar: "simpan dokumen ini" dan
    // "scroll ke bawah" adalah perintah tuntas.)
    if TRAILING_INCOMPLETE.contains(&ws[ws.len() - 1].as_str()) {
        score -= 0.45;
    }
    // Kata pengantar klausa bawahan di dua kata terakhir tanpa isi
    // klausa yang cukup: "dia berkata bahwa dia…" menggantung.
    let tail_start = ws.len().saturating_sub(2);
    if ws[tail_start..].iter().any(|w| {
        matches!(
            w.as_str(),
            "bahwa" | "karena" | "kalau" | "jika" | "supaya" | "agar"
        )
    }) {
        score -= 0.45;
    }
    // Berakhir elipsis/strip: pembicara terpotong.
    if raw.ends_with("...") || raw.ends_with('…') || raw.ends_with('-') {
        score -= 0.35;
    }
    clamp01(score)
}

pub struct TurnDetector {
    last_text: String,
    endpoints: u64,
    ended_text: Option<String>,
}

impl Default for TurnDetector {
    fn default() -> Self {
        Self::new()
    }
}

impl TurnDetector {
    pub fn new() -> Self {
        Self {
            last_text: String::new(),
            endpoints: 0,
            ended_text: None,
        }
    }

    pub fn endpoints(&self) -> u64 {
        self.endpoints
    }

    /// Nilai transkrip parsial/final + lama diam sesudahnya.
    /// `is_final` dari pengenal suara menutup giliran tanpa menunggu jeda.
    pub fn feed(&mut self, text: &str, silence_ms: u64, is_final: bool) -> TurnDecision {
        self.last_text = text.chars().take(4096).collect();
        if normalize(text).is_empty() {
            return TurnDecision::Continue;
        }
        if is_final {
            // Transkrip final yang sama dikirim ulang bukan
            // giliran baru.
            if self.ended_text.as_deref() != Some(text) {
                self.endpoints = self.endpoints.saturating_add(1);
                self.ended_text = Some(text.to_string());
            }
            return TurnDecision::Endpoint;
        }
        if self.ended_text.as_deref() != Some(text) {
            self.ended_text = None;
        }
        if silence_ms < ENDPOINT_MIN_SILENCE_MS {
            return TurnDecision::Continue;
        }
        let complete = completeness_score(text) >= 0.60;
        if complete && silence_ms >= ENDPOINT_SILENCE_COMPLETE_MS {
            self.endpoints = self.endpoints.saturating_add(1);
            TurnDecision::Endpoint
        } else if silence_ms >= ENDPOINT_SILENCE_INCOMPLETE_MS {
            self.endpoints = self.endpoints.saturating_add(1);
            TurnDecision::EndpointForced
        } else {
            TurnDecision::Continue
        }
    }

    pub fn last_text(&self) -> &str {
        &self.last_text
    }
}

// ---------------------------------------------------------------------
// Selaan: sungguhan vs palsu (backchannel/gema)
// ---------------------------------------------------------------------

const BACKCHANNELS: &[&str] = &[
    "hm", "hmm", "hmmm", "mm", "mmm", "iya", "ya", "yap", "oke", "ok", "oh", "ooh", "ah", "eh",
    "uh", "uh huh", "mm hm", "iya iya", "oke oke", "ya ya", "betul", "benar", "sip", "siap",
    "lanjut", "terus", "gitu", "oh gitu", "hmm iya",
];

const STOP_WORDS: &[&str] = &[
    "berhenti",
    "stop",
    "diam",
    "cukup",
    "tunggu",
    "sebentar dulu",
];

/// Awalan sopan/panggilan yang boleh mendahului frasa kendali
/// bicara dan negasi, sama dengan lapisan HUD.
const SPEECH_PREFIX_WORDS: &[&str] = &[
    "tolong", "please", "semar", "semmar", "semahr", "semarrr", "muse", "ai", "hai", "halo", "hey",
    "hei", "eh", "oke", "ok", "sudah", "udah", "cepat", "ayo", "woi",
];

/// Frasa kendali bicara murni: menghentikan ucapan SEMAR, bukan
/// perintah mesin. Lapisan HUD yang menahan penerusannya ke
/// mesin; di sini keputusannya selaan sungguhan supaya ucapan
/// berhenti. "stop musik" dan kawan-kawan tidak ada di daftar:
/// itu perintah mesin sungguhan.
const SPEECH_CONTROL_CORES: &[&str] = &[
    "diam",
    "cukup",
    "tunggu dulu",
    "tunggu sebentar",
    "sebentar dulu",
    "diam sebentar",
    "stop bicara",
    "berhenti bicara",
    "setop bicara",
    "stop ngomong",
    "berhenti ngomong",
    "setop ngomong",
    "stop berbicara",
    "berhenti berbicara",
    "stop bersuara",
    "berhenti bersuara",
    "jangan bicara",
    "jangan ngomong",
    "jangan berbicara",
    "stop talking",
    "stop speaking",
    "be quiet",
    "quiet",
    "shut up",
    "hush",
    "hold on",
    "hang on",
    "thats enough",
    "pause dulu",
];

/// Frasa negasi/teruskan murni: pengguna menyuruh SEMAR tetap
/// bicara. Mengandung kata berhenti/stop/diam tetapi artinya
/// kebalikannya, jadi tidak boleh menghentikan ucapan.
const SPEECH_NEGATION_CORES: &[&str] = &[
    "jangan berhenti",
    "jangan stop",
    "jangan setop",
    "jangan diam",
    "jangan berhenti bicara",
    "jangan stop bicara",
    "jangan berhenti ngomong",
    "dont stop",
    "do not stop",
    "dont stop talking",
    "do not stop talking",
    "never stop",
    "terus bicara",
    "teruskan bicara",
    "lanjut bicara",
    "lanjutkan bicara",
    "terus ngomong",
    "lanjut ngomong",
    "keep talking",
    "keep speaking",
    "jangan batal",
    "jangan batalkan",
    "jangan cancel",
    "dont cancel",
    "do not cancel",
];

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum SpeechPhrase {
    Control,
    Negation,
}

/// Nilai frasa murni (seluruh ucapan) sesudah awalan
/// sopan/panggilan dibuang dan kata pengisi akhir
/// dulu/ya/please ditoleransi.
fn speech_phrase_core(ws: &[String]) -> Option<SpeechPhrase> {
    if ws.len() > 8 {
        return None;
    }
    let mut start = 0;
    while ws.len() - start > 1 && SPEECH_PREFIX_WORDS.contains(&ws[start].as_str()) {
        start += 1;
    }
    let mut end = ws.len();
    for _ in 0..3 {
        let joined = ws[start..end].join(" ");
        if SPEECH_CONTROL_CORES.contains(&joined.as_str()) {
            return Some(SpeechPhrase::Control);
        }
        if SPEECH_NEGATION_CORES.contains(&joined.as_str()) {
            return Some(SpeechPhrase::Negation);
        }
        if end - start > 1
            && matches!(
                ws[end - 1].as_str(),
                "dulu"
                    | "ya"
                    | "please"
                    | "sekarang"
                    | "dong"
                    | "lah"
                    | "now"
                    | "sebentar"
                    | "lalu"
                    | "dan"
                    | "terus"
                    | "kemudian"
            )
        {
            end -= 1;
        } else {
            break;
        }
    }
    None
}

/// Apakah ucapan diawali inti kendali bicara majemuk
/// ("diam lalu buka chrome"): selaan sungguhan juga, sisa
/// perintahnya urusan lapisan HUD.
fn starts_with_speech_control(ws: &[String]) -> bool {
    const SEPARATORS: &[&str] = &["lalu", "terus", "dan", "kemudian", "then", "and"];
    (1..ws.len().min(9)).any(|end| {
        SEPARATORS.contains(&ws[end].as_str())
            && speech_phrase_core(&ws[..end]) == Some(SpeechPhrase::Control)
    })
}

#[derive(Debug, Clone, PartialEq)]
pub enum InterruptDecision {
    /// Gema suara SEMAR sendiri: abaikan, ucapan jalan terus.
    IgnoreEcho,
    /// Backchannel: bukan selaan. Pulihkan ucapan dari `resume_text`
    /// (sisa yang belum terucap, tanpa menggandakan yang sudah).
    FalseInterruption { resume_text: String },
    /// Selaan sungguhan: generasi ucapan dibatalkan, dengarkan ini.
    RealInterruption {
        cancelled_generation: u64,
        heard: String,
    },
    /// Ambigu (1–2 kata bukan backchannel): jeda ucapan, tunggu bukti
    /// lanjutan sampai `verify_until_ms`, lalu putuskan lewat
    /// [`InterruptController::resolve_verify`].
    HoldVerify { verify_until_ms: u64 },
    /// SEMAR tidak sedang bicara: tidak ada yang disela.
    NotSpeaking,
}

/// Berapa lama menunggu bukti lanjutan untuk selaan ambigu.
pub const VERIFY_WINDOW_MS: u64 = 800;

/// Jeda pengaman sesudah SEMAR selesai bicara: transkrip gema
/// ekor ucapan yang tiba terlambat dari STT dalam jendela ini
/// tetap dibuang, bukan masuk perintah.
pub const ECHO_GUARD_MS: u64 = 6_000;

pub struct InterruptController {
    pipeline: FramePipeline,
    speaking_text: String,
    spoken_words: usize,
    speaking: bool,
    last_spoken_text: String,
    last_finished_at_ms: Option<u64>,
    paused_for_verify: bool,
    false_interruptions: u64,
    real_interruptions: u64,
    echoes_ignored: u64,
}

impl Default for InterruptController {
    fn default() -> Self {
        Self::new()
    }
}

impl InterruptController {
    pub fn new() -> Self {
        Self {
            pipeline: FramePipeline::new(),
            speaking_text: String::new(),
            spoken_words: 0,
            speaking: false,
            last_spoken_text: String::new(),
            last_finished_at_ms: None,
            paused_for_verify: false,
            false_interruptions: 0,
            real_interruptions: 0,
            echoes_ignored: 0,
        }
    }

    pub fn generation_id(&self) -> u64 {
        self.pipeline.generation_id()
    }

    pub fn is_speaking(&self) -> bool {
        self.speaking
    }

    /// Teks ucapan yang sedang berjalan menurut controller.
    pub fn speaking_text(&self) -> &str {
        &self.speaking_text
    }

    pub fn stats(&self) -> (u64, u64, u64) {
        (
            self.false_interruptions,
            self.real_interruptions,
            self.echoes_ignored,
        )
    }

    /// Mulai mengucapkan teks; kembalikan generation_id ucapan ini.
    /// Frame TTS untuk ucapan ini wajib memakai generasi tersebut.
    pub fn start_speaking(&mut self, text: &str) -> u64 {
        let gen = self.pipeline.begin_generation();
        self.speaking_text = text.to_string();
        self.spoken_words = 0;
        self.speaking = true;
        self.paused_for_verify = false;
        gen
    }

    /// Catat kemajuan pemutaran (berapa kata sudah terdengar).
    pub fn advance_spoken(&mut self, words_done: usize) {
        let total = self.speaking_text.split_whitespace().count();
        self.spoken_words = words_done.min(total);
    }

    /// Sisa teks yang belum terucap.
    pub fn remaining_text(&self) -> String {
        self.speaking_text
            .split_whitespace()
            .skip(self.spoken_words)
            .collect::<Vec<_>>()
            .join(" ")
    }

    pub fn finish_speaking(&mut self) {
        self.finish_speaking_at(u64::MAX);
    }

    /// Selesai bicara pada cap waktu monotonik `at_ms`; teks
    /// terakhir disimpan untuk penapis gema ekor ucapan.
    pub fn finish_speaking_at(&mut self, at_ms: u64) {
        if !self.speaking_text.is_empty() {
            self.last_spoken_text = std::mem::take(&mut self.speaking_text);
        }
        self.last_finished_at_ms = Some(at_ms);
        self.speaking = false;
        self.paused_for_verify = false;
        self.spoken_words = 0;
    }

    /// Kata terdengar cocok dengan kata terucap: persis, atau
    /// salah dengar dekat (jarak edit 1 untuk kata >= 3 huruf,
    /// mis. bos/boss/pos, jalan/jalam).
    fn word_matches(heard: &str, spoken: &str) -> bool {
        if heard == spoken {
            return true;
        }
        let h: Vec<char> = heard.chars().collect();
        let t: Vec<char> = spoken.chars().collect();
        if h.len() < 3 || t.len() < 3 || h.len().abs_diff(t.len()) > 1 {
            return false;
        }
        // Jarak edit <= 1 tanpa alokasi matriks penuh.
        let (mut i, mut j, mut edits) = (0usize, 0usize, 0usize);
        while i < h.len() && j < t.len() {
            if h[i] == t[j] {
                i += 1;
                j += 1;
            } else {
                edits += 1;
                if edits > 1 {
                    return false;
                }
                if h.len() == t.len() {
                    i += 1;
                    j += 1;
                } else if h.len() > t.len() {
                    i += 1;
                } else {
                    j += 1;
                }
            }
        }
        edits + (h.len() - i) + (t.len() - j) <= 1
    }

    /// Skor gema: jendela berurutan terbaik pada teks terucap
    /// untuk kata yang terdengar (potongan + salah dengar dekat).
    fn echo_score(heard: &[String], spoken_text: &str) -> f32 {
        if heard.is_empty() {
            return 0.0;
        }
        let spoken = words(spoken_text);
        if spoken.is_empty() {
            return 0.0;
        }
        if heard.len() == 1 {
            return if spoken.iter().any(|w| Self::word_matches(&heard[0], w)) {
                1.0
            } else {
                0.0
            };
        }
        let mut best = 0usize;
        for start in 0..spoken.len() {
            let mut hit = 0usize;
            for (k, hw) in heard.iter().enumerate() {
                match spoken.get(start + k) {
                    Some(sw) if Self::word_matches(hw, sw) => hit += 1,
                    _ => {}
                }
            }
            best = best.max(hit);
        }
        best as f32 / heard.len() as f32
    }

    fn is_echo(&self, heard: &[String]) -> bool {
        // Dua kata potongan persis/dekat sudah gema; tiga kata
        // atau lebih cukup dua pertiga cocok berurutan. Urutan
        // acak STT tetap gema bila hampir semua kata terdengar
        // ada di ucapan SEMAR.
        let score = Self::echo_score(heard, &self.speaking_text);
        if score >= 0.99 || (heard.len() >= 3 && score >= 0.66) {
            return true;
        }
        if heard.len() >= 4 {
            let spoken = words(&self.speaking_text);
            let hit = heard
                .iter()
                .filter(|hw| spoken.iter().any(|sw| Self::word_matches(hw, sw)))
                .count();
            return hit as f32 / heard.len() as f32 >= 0.85;
        }
        false
    }

    /// Pengguna terdengar saat SEMAR bicara. `confidence` keyakinan
    /// pengenal suara 0..1, `at_ms` cap waktu monotonik pemanggil.
    pub fn on_user_speech(&mut self, text: &str, confidence: f32, at_ms: u64) -> InterruptDecision {
        let norm = normalize(text);
        if norm.is_empty() {
            return InterruptDecision::IgnoreEcho;
        }
        let ws: Vec<String> = norm.split_whitespace().map(|s| s.to_string()).collect();
        if !self.speaking {
            // Ekor gema: transkrip STT yang tiba sesudah ucapan
            // selesai tetapi masih potongan/salah dengar dekat
            // teks terakhir SEMAR dibuang dalam jendela pengaman.
            // Kata berhenti selalu lolos.
            let in_guard = self
                .last_finished_at_ms
                .is_some_and(|done| at_ms >= done && at_ms - done <= ECHO_GUARD_MS);
            let stop = ws.iter().any(|w| {
                matches!(
                    w.as_str(),
                    "berhenti" | "stop" | "setop" | "batal" | "batalkan" | "cancel"
                )
            });
            if in_guard && !stop {
                let score = Self::echo_score(&ws, &self.last_spoken_text);
                if score >= 0.99 || (ws.len() >= 3 && score >= 0.66) {
                    self.echoes_ignored = self.echoes_ignored.saturating_add(1);
                    return InterruptDecision::IgnoreEcho;
                }
            }
            return InterruptDecision::NotSpeaking;
        }

        // Negasi murni ("jangan berhenti dulu", "terus bicara"):
        // pengguna menyuruh ucapan lanjut, bukan menyela. Dinilai
        // sebelum aturan kata berhenti karena frasanya memang
        // mengandung kata berhenti/stop/diam.
        if speech_phrase_core(&ws) == Some(SpeechPhrase::Negation) {
            self.false_interruptions = self.false_interruptions.saturating_add(1);
            return InterruptDecision::FalseInterruption {
                resume_text: self.remaining_text(),
            };
        }
        // Kendali bicara murni/majemuk ("stop bicara", "diam
        // dulu", "diam lalu buka chrome"): selaan sungguhan,
        // ucapan berhenti. Penerusan ke mesin ditahan lapisan
        // HUD; "stop musik" tidak termasuk dan tetap diteruskan
        // sebagai perintah mesin.
        if speech_phrase_core(&ws) == Some(SpeechPhrase::Control) || starts_with_speech_control(&ws)
        {
            return self.real_interruption(norm);
        }
        // Kata berhenti selalu selaan sungguhan, sekecil apa pun.
        // Batal/batalkan/cancel sama: pengguna membatalkan yang
        // sedang berjalan, ucapan tidak boleh diteruskan.
        if STOP_WORDS.contains(&norm.as_str())
            || ws.iter().any(|w| {
                matches!(
                    w.as_str(),
                    "berhenti" | "stop" | "setop" | "batal" | "batalkan" | "cancel"
                )
            })
        {
            return self.real_interruption(norm);
        }
        // Backchannel murni: pulihkan ucapan, generasi tidak berubah.
        if BACKCHANNELS.contains(&norm.as_str()) {
            self.false_interruptions = self.false_interruptions.saturating_add(1);
            return InterruptDecision::FalseInterruption {
                resume_text: self.remaining_text(),
            };
        }
        // Gema dinilai SEBELUM kata kerja perintah: potongan
        // ucapan SEMAR sendiri yang berawalan kata perintah
        // ("buka chrome" dari "buka chrome belum jalan, Bos")
        // adalah gema, bukan selaan. Mikrofon dijeda selama
        // SEMAR bicara; hanya berhenti/batalkan di atas yang
        // boleh menyela.
        if self.is_echo(&ws) {
            self.echoes_ignored = self.echoes_ignored.saturating_add(1);
            return InterruptDecision::IgnoreEcho;
        }
        // Perintah berawalan kata kerja perintah dikenal yang
        // bukan gema adalah selaan sungguhan langsung.
        if ws.len() >= 2
            && COMMAND_VERBS.contains(&ws[0].as_str())
            && (ws.len() == 2 || clamp01(confidence) >= 0.50)
        {
            return self.real_interruption(norm);
        }
        // Kalimat substantif dengan keyakinan cukup: selaan sungguhan.
        if ws.len() >= 3 && clamp01(confidence) >= 0.45 {
            return self.real_interruption(norm);
        }
        if ws.len() >= 5 {
            return self.real_interruption(norm);
        }
        // 1–2 kata ambigu atau keyakinan rendah: tahan dan verifikasi.
        self.paused_for_verify = true;
        InterruptDecision::HoldVerify {
            verify_until_ms: at_ms.saturating_add(VERIFY_WINDOW_MS),
        }
    }

    fn real_interruption(&mut self, heard: String) -> InterruptDecision {
        let report = self.pipeline.cancel();
        self.speaking = false;
        self.paused_for_verify = false;
        self.speaking_text.clear();
        self.spoken_words = 0;
        self.real_interruptions = self.real_interruptions.saturating_add(1);
        InterruptDecision::RealInterruption {
            cancelled_generation: report.cancelled_generation,
            heard,
        }
    }

    /// Putuskan selaan ambigu sesudah jendela verifikasi.
    /// `continued` = teks lanjutan yang terdengar (None bila senyap).
    /// Senyap/backchannel lanjutan → pulihkan ucapan; kalimat nyata
    /// → selaan sungguhan.
    pub fn resolve_verify(&mut self, continued: Option<&str>) -> InterruptDecision {
        if !self.speaking {
            return InterruptDecision::NotSpeaking;
        }
        self.paused_for_verify = false;
        match continued {
            None => {
                self.false_interruptions = self.false_interruptions.saturating_add(1);
                InterruptDecision::FalseInterruption {
                    resume_text: self.remaining_text(),
                }
            }
            Some(text) => {
                let norm = normalize(text);
                if norm.is_empty() || BACKCHANNELS.contains(&norm.as_str()) {
                    self.false_interruptions = self.false_interruptions.saturating_add(1);
                    InterruptDecision::FalseInterruption {
                        resume_text: self.remaining_text(),
                    }
                } else {
                    // Bukti lanjutan nyata sesudah jendela verifikasi
                    // adalah selaan sungguhan; jangan tahan lagi
                    // (putaran HoldVerify tanpa akhir).
                    self.real_interruption(norm)
                }
            }
        }
    }

    pub fn is_paused_for_verify(&self) -> bool {
        self.paused_for_verify
    }

    /// Teruskan frame ke pipeline ucapan (penjaga generasi).
    pub fn push_frame(&mut self, frame: Frame) -> PushOutcome {
        self.pipeline.push(frame)
    }
}

// ---------------------------------------------------------------------
// Wake dua tahap
// ---------------------------------------------------------------------

/// Ambang tahap 1: di bawah ini bukan kandidat panggilan.
pub const WAKE_STAGE1_MIN: f32 = 0.65;
/// Ambang tahap 2: skor akhir minimum untuk benar-benar bangun.
pub const WAKE_STAGE2_MIN: f32 = 0.80;

/// Kata mirip yang BUKAN panggilan. Ditolak keras berapa pun
/// keyakinan akustiknya — ini sumber false-wake tersering.
pub const HARD_NEGATIVES: &[&str] = &[
    "semalam",
    "semarang",
    "sebentar",
    "semangat",
    "semakin",
    "semua",
    "sempat",
    "sembilan",
    "sembunyi",
    "semangka",
    "semarakan",
    "semarak",
    "sebar",
    "sebelum",
    "sebenarnya",
    "semestinya",
    "seminar",
    "semesta",
    "semut",
    // Bentuk yang ditolak wake.rs/wake_call_rest: bukan salah
    // dengar yang sah, jadi jangan diterima di sini juga.
    "zamar",
    "semarx",
    "semah",
    "semer",
    "semarr",
];

/// Bentuk panggilan persis yang sah menurut
/// `command::wake_call_rest` (satu logika dengan `wake.rs`)
/// beserta skor dasarnya. Bentuk di luar daftar ini (zamar,
/// semarx, semah, semer, semarr) bukan panggilan di jalur mana pun.
const WAKE_FORMS: &[(&str, f32)] = &[
    ("semar", 0.96),
    ("muse", 0.94),
    ("semmar", 0.86),
    ("semahr", 0.84),
    ("semarrr", 0.82),
];

/// Salah dengar kontekstual yang sah menurut wake_call_rest:
/// hanya panggilan bila diikuti perintah dikenal ("smart buka
/// chrome"), bukan kata Inggris biasa ("smart tv").
const WAKE_CONTEXTUAL_FORMS: &[(&str, f32)] = &[("smart", 0.80), ("semart", 0.80)];

/// Sapaan yang boleh mendahului panggilan, sama dengan
/// wake_call_rest.
const WAKE_GREETINGS: &[&str] = &["hei", "hai", "halo", "hey", "ok", "oke", "woi", "eh"];

/// Awalan perintah dikenal untuk menilai panggilan kontekstual:
/// kata kerja perintah modul ini plus kata perintah katalog yang
/// lazim sesudah panggilan (status, volume, daftar, ...).
/// Cermin ringkas `command::is_known_command_start`; modul ini
/// dimuat mandiri oleh tes, jadi tidak mengimpor crate::command.
fn rest_is_known_command(rest: &[String]) -> bool {
    const EXTRA: &[&str] = &[
        "status",
        "volume",
        "daftar",
        "jam",
        "tanggal",
        "baterai",
        "open",
        "close",
        "click",
        "check",
        "select",
        "screenshot",
        "terminal",
        "shell",
        "reset",
        "batalkan",
        "ulangi",
        "jalankan",
        "fokus",
        "notifikasi",
        "pengaturan",
        "katalog",
        "ingat",
        "catat",
        "bukakan",
        "naikkan",
        "turunkan",
    ];
    let Some(first) = rest.first() else {
        return false;
    };
    if !COMMAND_VERBS.contains(&first.as_str()) && !EXTRA.contains(&first.as_str()) {
        return false;
    }
    // "smart check/select" juga frasa Inggris/nama fitur: sama
    // seperti wake_call_rest, objek elemennya wajib eksplisit.
    if matches!(first.as_str(), "check" | "select")
        && !rest.iter().any(|w| {
            matches!(
                w.as_str(),
                "button"
                    | "checkbox"
                    | "box"
                    | "link"
                    | "menu"
                    | "tab"
                    | "field"
                    | "icon"
                    | "tombol"
                    | "kotak"
                    | "tautan"
                    | "kolom"
                    | "ikon"
            )
        })
    {
        return false;
    }
    true
}

/// Cermin `command::utterance_is_stop`: kata pertama yang bukan
/// kata sopan/panggilan adalah kata berhenti persis
/// (berhenti/stop/setop); ucapan bertanda tanya akhir adalah
/// pertanyaan, bukan darurat. Modul ini dimuat mandiri oleh
/// tes, jadi logikanya dicerminkan di sini dan wajib tetap
/// selaras dengan command.rs.
fn utterance_is_stop(raw: &str) -> bool {
    const PREFIX: &[&str] = &[
        "halo", "ok", "oke", "ayo", "cepat", "sudah", "udah", "please", "tolong", "hei", "hai",
        "hey", "eh", "woi", "semar", "semmar", "semahr", "semarrr", "smart", "semart", "muse",
    ];
    let tail_has_question = raw
        .chars()
        .rev()
        .take_while(|c| c.is_whitespace() || matches!(c, '.' | '!' | '?' | ',' | ':' | ';'))
        .any(|c| c == '?');
    if tail_has_question {
        return false;
    }
    for word in words(raw) {
        if PREFIX.contains(&word.as_str()) {
            continue;
        }
        return matches!(word.as_str(), "berhenti" | "stop" | "setop");
    }
    false
}

const COMMAND_VERBS: &[&str] = &[
    "buka",
    "tutup",
    "putar",
    "matikan",
    "hidupkan",
    "nyalakan",
    "cari",
    "ketik",
    "klik",
    "scroll",
    "gulir",
    "berhenti",
    "stop",
    "ingatkan",
    "jadwalkan",
    "kirim",
    "tulis",
    "baca",
    "cek",
    "lihat",
    "naikkan",
    "turunkan",
    "pindah",
    "ganti",
    "buat",
    "hapus",
    "simpan",
    "tampilkan",
    "sembunyikan",
    "mainkan",
    "jeda",
    "lanjutkan",
    "ulang",
    "tolong",
    "coba",
    "tanya",
    "jawab",
    "jelaskan",
    "hitung",
    "terjemahkan",
    "unduh",
    "unggah",
    "pasang",
    "lepas",
    "kunci",
    "perbesar",
    "perkecil",
    "geser",
    "pilih",
    "tekan",
    "tahan",
    "salin",
    "tempel",
    "potong",
    "cetak",
    "pindai",
    "rekam",
    "foto",
    "telepon",
    "chat",
    "email",
];

#[derive(Debug, Clone, PartialEq)]
pub struct WakeCandidate {
    /// Skor tahap 1 (bentuk kata + posisi).
    pub stage1_score: f32,
    pub matched_form: String,
    /// Sisa ucapan sesudah panggilan (calon perintah).
    pub rest: String,
    /// Posisi kata panggilan (0 = awal ucapan).
    pub position: usize,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum WakeReject {
    /// Perintah berhenti darurat: bukan penolakan biasa,
    /// pemanggil wajib menghentikan apa pun yang berjalan.
    StopCommand,
    HardNegative,
    NoWakeForm,
    Stage1TooLow,
    Stage2TooLow,
    WakeTooDeep,
}

#[derive(Debug, Clone, PartialEq)]
pub enum WakeVerdict {
    /// Berhenti darurat terdengar: selalu lolos, dari keadaan
    /// mana pun, sebelum penilaian panggilan apa pun.
    Stop,
    Confirmed {
        /// Perintah sesudah panggilan (boleh kosong = panggilan saja).
        command: String,
        final_score: f32,
    },
    Rejected {
        reason: WakeReject,
        score: f32,
    },
    /// Kandidat lemah: dengarkan potongan berikutnya sebelum memutuskan.
    NeedMoreAudio {
        score: f32,
    },
}

/// Konteks tahap 2 dari lapisan suara.
#[derive(Debug, Clone, Copy)]
pub struct WakeContext {
    /// Keyakinan akustik pengenal suara 0..1.
    pub acoustic: f32,
    /// Kemiripan pembicara dengan pemilik 0..1, bila tersedia.
    pub speaker_match: Option<f32>,
}

impl Default for WakeContext {
    fn default() -> Self {
        Self {
            acoustic: 0.9,
            speaker_match: None,
        }
    }
}

pub struct WakeGate {
    confirmed: u64,
    rejected: u64,
}

impl Default for WakeGate {
    fn default() -> Self {
        Self::new()
    }
}

impl WakeGate {
    pub fn new() -> Self {
        Self {
            confirmed: 0,
            rejected: 0,
        }
    }

    pub fn stats(&self) -> (u64, u64) {
        (self.confirmed, self.rejected)
    }

    /// Tahap 1: skor bentuk kata saja, murah, tanpa konteks akustik.
    /// Panggilan hanya diakui sebagai kata panggil pertama
    /// (boleh didahului sapaan, sama dengan wake.rs); "semar" di
    /// tengah cerita bukan panggilan. Berhenti darurat dinilai
    /// sebelum hard negative: "smart berhenti" adalah darurat,
    /// bukan kata Inggris yang ditolak.
    pub fn stage1(&self, transcript: &str) -> Result<WakeCandidate, WakeReject> {
        if utterance_is_stop(transcript) {
            return Err(WakeReject::StopCommand);
        }
        let ws = words(transcript);
        if ws.is_empty() {
            return Err(WakeReject::NoWakeForm);
        }
        // Sapaan boleh beruntun maks tiga, sama dengan
        // wake_call_rest; kata sesudahnya adalah kata panggil.
        let mut pos = 0usize;
        while pos < ws.len() && pos < 3 && WAKE_GREETINGS.contains(&ws[pos].as_str()) {
            pos += 1;
        }
        if pos >= ws.len() || pos >= 3 && WAKE_GREETINGS.contains(&ws[pos].as_str()) {
            return Err(WakeReject::NoWakeForm);
        }
        let word = &ws[pos];
        // Hard negative sebagai kata panggil menolak seluruh
        // ucapan, walau ada "semar" sungguhan sesudahnya
        // ("semarang semar …" adalah cerita tentang kota).
        if HARD_NEGATIVES.contains(&word.as_str()) {
            return Err(WakeReject::HardNegative);
        }
        let exact = WAKE_FORMS.iter().find(|(form, _)| form == word);
        let contextual = WAKE_CONTEXTUAL_FORMS.iter().find(|(form, _)| form == word);
        let Some((_, base)) = exact.or(contextual) else {
            // Ada bentuk panggilan tetapi terlalu dalam di kalimat.
            if ws
                .iter()
                .skip(3)
                .any(|w| WAKE_FORMS.iter().any(|(f, _)| f == w))
            {
                return Err(WakeReject::WakeTooDeep);
            }
            return Err(WakeReject::NoWakeForm);
        };
        // "Otak AI ..." nama asisten dua kata: "ai" bukan
        // bagian perintahnya.
        let rest_start = if word == "muse" && ws.get(pos + 1).map(String::as_str) == Some("ai") {
            pos + 2
        } else {
            pos + 1
        };
        let rest_words = &ws[rest_start.min(ws.len())..];
        // Panggilan kontekstual hanya sah diikuti perintah
        // dikenal, persis seperti wake_call_rest: "smart tv"
        // dan "smart" sendirian bukan panggilan.
        if contextual.is_some() && !rest_is_known_command(rest_words) {
            return Err(WakeReject::NoWakeForm);
        }
        let position_penalty = pos as f32 * 0.06;
        let score = clamp01(base - position_penalty);
        if score < WAKE_STAGE1_MIN {
            return Err(WakeReject::Stage1TooLow);
        }
        Ok(WakeCandidate {
            stage1_score: score,
            matched_form: word.clone(),
            rest: rest_words.join(" "),
            position: pos,
        })
    }

    /// Tahap 2: konfirmasi konteks. Perintah dikenal sesudah panggilan
    /// menaikkan skor; sisa ucapan yang bukan perintah menurunkannya;
    /// panggilan saja sah bila akustiknya kuat.
    pub fn stage2(&mut self, candidate: &WakeCandidate, ctx: WakeContext) -> WakeVerdict {
        // Kandidat berfield pub bisa dipalsukan pemanggil: skor
        // tak hingga/bentuk asing/posisi dalam tidak pernah lolos.
        let rest_words: Vec<String> = words(&candidate.rest);
        let form_known = WAKE_FORMS
            .iter()
            .any(|(form, _)| *form == candidate.matched_form)
            || (WAKE_CONTEXTUAL_FORMS
                .iter()
                .any(|(form, _)| *form == candidate.matched_form)
                && rest_is_known_command(&rest_words));
        let valid_candidate = candidate.stage1_score.is_finite()
            && (0.0..=1.0).contains(&candidate.stage1_score)
            && candidate.position <= 3
            && candidate.rest.len() <= 4096
            && form_known;
        if !valid_candidate {
            self.rejected = self.rejected.saturating_add(1);
            return WakeVerdict::Rejected {
                reason: WakeReject::Stage2TooLow,
                score: 0.0,
            };
        }
        let acoustic = clamp01(ctx.acoustic);
        let mut score = candidate.stage1_score * 0.55 + acoustic * 0.45;
        if let Some(sp) = ctx.speaker_match {
            score = score * 0.85 + clamp01(sp) * 0.15;
        }
        if rest_words.is_empty() {
            // Panggilan saja: butuh bentuk persis atau akustik kuat.
            if candidate.matched_form == "semar" || candidate.matched_form == "muse" {
                score += 0.04;
            }
        } else if rest_is_known_command(&rest_words) {
            score += 0.08;
        } else if rest_words.len() >= 2 {
            // Sisa kalimat cerita, bukan perintah: curigai.
            score -= 0.10;
        }
        let score = clamp01(score);
        if score >= WAKE_STAGE2_MIN {
            self.confirmed = self.confirmed.saturating_add(1);
            WakeVerdict::Confirmed {
                command: candidate.rest.clone(),
                final_score: score,
            }
        } else if score >= WAKE_STAGE1_MIN {
            WakeVerdict::NeedMoreAudio { score }
        } else {
            self.rejected = self.rejected.saturating_add(1);
            WakeVerdict::Rejected {
                reason: WakeReject::Stage2TooLow,
                score,
            }
        }
    }

    /// Dua tahap sekaligus.
    pub fn evaluate(&mut self, transcript: &str, ctx: WakeContext) -> WakeVerdict {
        match self.stage1(transcript) {
            Ok(candidate) => self.stage2(&candidate, ctx),
            Err(WakeReject::StopCommand) => WakeVerdict::Stop,
            Err(reason) => {
                self.rejected = self.rejected.saturating_add(1);
                WakeVerdict::Rejected { reason, score: 0.0 }
            }
        }
    }
}

/// Apakah sisa ucapan diawali kata kerja perintah dikenal.
pub fn rest_is_command(rest: &str) -> bool {
    let ws = words(rest);
    ws.first()
        .map(|w| COMMAND_VERBS.contains(&w.as_str()))
        .unwrap_or(false)
}
