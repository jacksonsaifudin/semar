//! Pembelajaran dari koreksi: episode menjadi aturan bi-temporal.
//!
//! Tiga gagasan digabung secara lokal dan deterministik:
//!
//! - **Graphiti (bi-temporal):** setiap aturan membawa dua sumbu
//!   waktu. Sumbu *valid* (`valid_from`/`valid_until`) menyatakan
//!   kapan aturan berlaku di dunia; sumbu *transaksi*
//!   (`recorded_at`/`invalidated_at`) menyatakan kapan sistem
//!   mengetahuinya. Koreksi baru **menginvalidasi** aturan lama,
//!   tidak pernah menimpanya: riwayat utuh tetap bisa ditanya
//!   "aturan apa yang aktif pada hari X, menurut pengetahuan
//!   sistem pada hari Y". Kueri `as_of` tidak pernah melihat data
//!   dari masa depan (anti kebocoran waktu).
//! - **Reflexion:** tiap episode koreksi menyimpan pelajaran
//!   verbal singkat ("dulu X, yang benar Y") sebagai provenans,
//!   bukan sekadar pasangan mentah.
//! - **Voyager:** skill adalah daftar langkah **deklaratif**
//!   (teks, bukan kode yang dieksekusi). Skill baru boleh dipakai
//!   setelah dipromosikan, yaitu sesudah
//!   [`PROMOTE_AFTER_VERIFIED_SUCCESSES`] keberhasilan yang
//!   terverifikasi pihak pemeriksa — laporan diri tidak dihitung.
//!
//! Miss berulang (frasa yang sama berkali-kali tidak dikenali
//! lalu dikoreksi ke maksud yang sama) memunculkan *usulan*
//! alias; usulan tidak pernah dibuat otomatis.
//!
//! Modul ini murni penyimpanan dan kueri: tidak ada gerbang izin
//! dan tidak ada aksi yang diblokir. Satu-satunya penolakan
//! adalah menyimpan rahasia — teks yang terdeteksi memuat kata
//! sandi/token/kunci ditolak masuk episode, aturan, maupun
//! skill. Waktu selalu disuntik pemanggil (detik Unix) agar
//! perilaku deterministik dan bisa diuji lintas hari.
//!
//! Modul ini dipakai WaveState dan dipersist ke sandbox lewat
//! modul persist; tanpa sandbox keadaannya RAM saja.

use std::collections::BTreeMap;

/// Keberhasilan terverifikasi yang dibutuhkan untuk promosi skill.
pub const PROMOTE_AFTER_VERIFIED_SUCCESSES: u32 = 3;
/// Miss identik yang dibutuhkan sebelum alias diusulkan.
pub const ALIAS_PROPOSAL_AFTER_MISSES: u32 = 3;
/// Batas panjang teks yang disimpan per field.
pub const MAX_TEXT_BYTES: usize = 512;
/// Batas keras isi toko: riwayat tidak tumbuh tanpa batas.
pub const MAX_EPISODES: usize = 8192;
pub const MAX_SKILLS: usize = 1024;

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum LearnError {
    /// Teks terdeteksi memuat rahasia; tidak disimpan sama sekali.
    SecretRefused,
    /// Field wajib kosong atau melewati batas panjang.
    InvalidText,
    /// Toko penuh; koreksi/skill baru tidak disimpan.
    StoreFull,
}

impl std::fmt::Display for LearnError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            LearnError::SecretRefused => write!(f, "teks memuat rahasia, tidak disimpan"),
            LearnError::InvalidText => write!(f, "teks kosong atau terlalu panjang"),
            LearnError::StoreFull => write!(f, "toko pembelajaran penuh"),
        }
    }
}

impl std::error::Error for LearnError {}

/// Deteksi rahasia konservatif untuk penolakan simpan.
///
/// Menangkap kata kunci rahasia (kata sandi/password/OTP/token/
/// api key/secret/PIN) dan token berbentuk kunci (awalan umum
/// penyedia, atau rentetan panjang campuran huruf-angka).
/// Ini penyaring penyimpanan, bukan jaminan keamanan: rahasia
/// yang disamarkan penuh bisa lolos, jadi jangan perlakukan
/// modul ini sebagai brankas.
pub fn contains_secret(text: &str) -> bool {
    // Penyaring terpadu: pola rahasia yang sudah dikeraskan di
    // routing (userinfo URL, nomor kartu Luhn, label
    // rahasia/passphrase/passcode/pwd/cookie/mnemonic/seed
    // phrase) ikut melindungi toko belajar/distilasi.
    if crate::routing::redact_sensitive(text) != text || crate::routing::contains_card_number(text)
    {
        return true;
    }
    // Buang karakter tak terlihat yang bisa menyamarkan kata kunci.
    let cleaned: String = text
        .chars()
        .filter(|c| !matches!(c, '\u{200b}'..='\u{200f}' | '\u{202a}'..='\u{202e}' | '\u{2060}'..='\u{2064}' | '\u{feff}' | '\u{00ad}'))
        .collect();
    let lower = cleaned.to_ascii_lowercase();
    const KEYWORDS: &[&str] = &[
        "kata sandi",
        "kata-sandi",
        "katasandi",
        "password",
        "passwd",
        "otp",
        "api key",
        "api_key",
        "api-key",
        "apikey",
        "secret",
        "private key",
        "-----begin",
        "bearer ",
    ];
    if KEYWORDS.iter().any(|k| lower.contains(k)) {
        return true;
    }
    // "token <nilai>" / "pin <angka>" tanpa titik dua juga rahasia:
    // kata kunci diikuti nilai berbentuk kredensial.
    let words: Vec<&str> = lower
        .split(|c: char| !(c.is_ascii_alphanumeric() || c == '_'))
        .filter(|w| !w.is_empty())
        .collect();
    for pair in words.windows(2) {
        if matches!(pair[0], "token" | "pin" | "sandi")
            && (pair[1].len() >= 6
                || (pair[1].len() >= 4 && pair[1].chars().all(|c| c.is_ascii_digit())))
        {
            return true;
        }
    }
    for token in cleaned.split(|c: char| c.is_whitespace() || c == '"' || c == '\'') {
        let t = token.trim_matches(|c: char| ",.;:()[]{}".contains(c));
        if t.len() >= 8
            && (t.starts_with("sk-")
                || t.starts_with("ghp_")
                || t.starts_with("github_pat_")
                || t.starts_with("AKIA")
                || t.starts_with("xoxb-")
                || t.starts_with("xoxp-"))
        {
            return true;
        }
        // JWT: tiga segmen base64url dipisah titik.
        let parts: Vec<&str> = t.split('.').collect();
        if parts.len() == 3
            && parts.iter().all(|part| {
                part.len() >= 8
                    && part
                        .chars()
                        .all(|c| c.is_ascii_alphanumeric() || c == '-' || c == '_')
            })
            && t.len() >= 40
        {
            return true;
        }
        // Rentetan panjang campuran huruf+angka tanpa spasi
        // menyerupai kunci acak, bukan kata bahasa biasa.
        if t.len() >= 32
            && t.chars()
                .all(|c| c.is_ascii_alphanumeric() || "_-+/=.".contains(c))
            && t.chars().any(|c| c.is_ascii_digit())
            && t.chars().any(|c| c.is_ascii_alphabetic())
        {
            return true;
        }
    }
    false
}

fn check_text(text: &str) -> Result<String, LearnError> {
    let trimmed = text.trim();
    if trimmed.is_empty() || trimmed.len() > MAX_TEXT_BYTES {
        return Err(LearnError::InvalidText);
    }
    if contains_secret(trimmed) {
        return Err(LearnError::SecretRefused);
    }
    Ok(trimmed.to_string())
}

/// Normalisasi kunci topik: huruf kecil, tanda baca dibuang,
/// spasi diringkas. "Buka  Folder-Laporan!" dan "buka folder
/// laporan" adalah topik yang sama.
pub fn normalize_key(text: &str) -> String {
    let mut out = String::new();
    let mut last_space = true;
    for c in text.chars() {
        if c.is_alphanumeric() {
            out.extend(c.to_lowercase());
            last_space = false;
        } else if !last_space {
            out.push(' ');
            last_space = true;
        }
    }
    out.trim().to_string()
}

/// Satu episode koreksi dari pemilik (provenans aturan).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Episode {
    pub id: u64,
    /// Kunci topik ternormalisasi.
    pub key: String,
    /// Yang dilakukan/dikatakan sistem sebelum dikoreksi.
    pub wrong: String,
    /// Yang benar menurut pemilik.
    pub correct: String,
    /// Pelajaran verbal gaya Reflexion, diturunkan deterministik.
    pub lesson: String,
    /// Kapan koreksi berlaku di dunia (sumbu valid).
    pub valid_from: i64,
    /// Kapan sistem mencatatnya (sumbu transaksi).
    pub recorded_at: i64,
    /// Asal episode, mis. "suara", "ketik", "panel".
    pub source: String,
}

/// Aturan hasil belajar, bi-temporal dan tidak pernah ditimpa.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Rule {
    pub id: u64,
    pub key: String,
    /// Isi aturan yang berlaku (teks `correct` episode asal).
    pub directive: String,
    pub valid_from: i64,
    /// `None` = masih berlaku sampai batas yang diketahui.
    pub valid_until: Option<i64>,
    pub recorded_at: i64,
    /// Kapan aturan ini diinvalidasi koreksi berikutnya.
    pub invalidated_at: Option<i64>,
    /// Aturan yang digantikan aturan ini, bila ada.
    pub supersedes: Option<u64>,
    /// Episode-episode yang menjadi provenans aturan ini.
    pub episode_ids: Vec<u64>,
}

impl Rule {
    /// Aktif pada titik bi-temporal (`valid_at`, `known_at`).
    ///
    /// Dua pertanyaan berbeda dijawab satu fungsi:
    /// - historis: "apa yang berlaku pada `valid_at`, menurut
    ///   pengetahuan sampai `known_at`?" Aturan yang belakangan
    ///   terinvalidasi tetap jawaban benar untuk masa validnya.
    /// - kebocoran waktu dicegah sumbu transaksi: aturan yang
    ///   belum tercatat pada `known_at` tidak terlihat, dan
    ///   sebelum invalidasi tercatat aturan lama masih jawaban
    ///   untuk waktu valid sesudah penggantinya mulai berlaku
    ///   (koreksi retroaktif belum diketahui sistem saat itu).
    pub fn is_active_at(&self, valid_at: i64, known_at: i64) -> bool {
        if self.recorded_at > known_at || self.valid_from > valid_at {
            return false;
        }
        match self.valid_until {
            None => self.invalidated_at.is_none_or(|t| known_at < t),
            Some(until) => valid_at < until || self.invalidated_at.is_some_and(|t| known_at < t),
        }
    }
}

/// Skill deklaratif gaya Voyager: langkah teks, bukan kode.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Skill {
    pub name: String,
    pub steps: Vec<String>,
    pub verified_successes: u32,
    pub verified_failures: u32,
    /// Laporan diri (tanpa verifikasi) dicatat tetapi tidak
    /// pernah menggerakkan promosi.
    pub unverified_attempts: u32,
    pub promoted: bool,
    pub promoted_at: Option<i64>,
}

/// Usulan alias dari miss berulang; menunggu keputusan pemilik.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AliasProposal {
    pub phrase: String,
    pub intended: String,
    pub misses: u32,
}

#[derive(Debug, Default)]
pub struct LearnStore {
    episodes: Vec<Episode>,
    /// Episode perintah harian termasker (memori episodik).
    episode_perintah: Vec<EpisodePerintah>,
    rules: Vec<Rule>,
    skills: BTreeMap<String, Skill>,
    misses: BTreeMap<(String, String), u32>,
    next_id: u64,
}

impl LearnStore {
    pub fn new() -> Self {
        Self::default()
    }

    fn alloc_id(&mut self) -> u64 {
        self.next_id = self.next_id.saturating_add(1);
        self.next_id
    }

    /// Catat koreksi pemilik dan turunkan aturannya.
    ///
    /// Aturan aktif sebelumnya untuk kunci yang sama
    /// diinvalidasi (`valid_until = valid_from` koreksi baru,
    /// `invalidated_at = recorded_at`), bukan ditimpa. Koreksi
    /// yang isinya sama persis dengan aturan aktif hanya
    /// menambah provenans (episode baru menempel ke aturan lama)
    /// dan mengembalikan id aturan lama.
    pub fn record_correction(
        &mut self,
        key: &str,
        wrong: &str,
        correct: &str,
        valid_from: i64,
        recorded_at: i64,
        source: &str,
    ) -> Result<u64, LearnError> {
        let key = normalize_key(&check_text(key)?);
        if key.is_empty() {
            return Err(LearnError::InvalidText);
        }
        let wrong = check_text(wrong)?;
        let correct = check_text(correct)?;
        if self.episodes.len() >= MAX_EPISODES {
            return Err(LearnError::StoreFull);
        }
        let source = if source.trim().is_empty() {
            "pemilik".to_string()
        } else {
            check_text(source)?
        };

        let episode_id = self.alloc_id();
        self.episodes.push(Episode {
            id: episode_id,
            key: key.clone(),
            lesson: format!("Untuk \"{key}\": dulu \"{wrong}\", yang benar \"{correct}\"."),
            wrong,
            correct: correct.clone(),
            valid_from,
            recorded_at,
            source,
        });

        // Aturan yang aktif menurut pengetahuan saat pencatatan.
        let current = self
            .rules
            .iter()
            .filter(|r| r.key == key && r.is_active_at(valid_from, recorded_at))
            .max_by_key(|r| (r.recorded_at, r.id))
            .map(|r| r.id);

        if let Some(current_id) = current {
            let same = self
                .rules
                .iter()
                .find(|r| r.id == current_id)
                .map(|r| normalize_key(&r.directive) == normalize_key(&correct))
                .unwrap_or(false);
            if same {
                if let Some(rule) = self.rules.iter_mut().find(|r| r.id == current_id) {
                    rule.episode_ids.push(episode_id);
                }
                return Ok(current_id);
            }
            if let Some(rule) = self.rules.iter_mut().find(|r| r.id == current_id) {
                rule.valid_until = Some(valid_from);
                rule.invalidated_at = Some(recorded_at);
            }
        }

        let rule_id = self.alloc_id();
        self.rules.push(Rule {
            id: rule_id,
            key,
            directive: correct,
            valid_from,
            valid_until: None,
            recorded_at,
            invalidated_at: None,
            supersedes: current,
            episode_ids: vec![episode_id],
        });
        Ok(rule_id)
    }

    /// Aturan aktif untuk `key` pada titik bi-temporal.
    /// Tie-break deterministik: `recorded_at` terbaru, lalu id
    /// terbesar.
    pub fn active_rule(&self, key: &str, valid_at: i64, known_at: i64) -> Option<&Rule> {
        let key = normalize_key(key);
        self.rules
            .iter()
            .filter(|r| r.key == key && r.is_active_at(valid_at, known_at))
            .max_by_key(|r| (r.recorded_at, r.id))
    }

    /// Seluruh riwayat aturan satu kunci, urut pencatatan —
    /// termasuk yang sudah terinvalidasi (provenans utuh).
    pub fn history(&self, key: &str) -> Vec<&Rule> {
        let key = normalize_key(key);
        let mut out: Vec<&Rule> = self.rules.iter().filter(|r| r.key == key).collect();
        out.sort_by_key(|r| (r.recorded_at, r.id));
        out
    }

    pub fn episodes(&self) -> &[Episode] {
        &self.episodes
    }

    pub fn rules(&self) -> &[Rule] {
        &self.rules
    }

    pub fn skills(&self) -> &BTreeMap<String, Skill> {
        &self.skills
    }

    pub fn misses(&self) -> &BTreeMap<(String, String), u32> {
        &self.misses
    }

    /// Pulihkan keadaan dari snapshot persisten. Semua teks
    /// divalidasi ulang (rahasia ditolak), id wajib unik dan
    /// bukan nol, jumlah dibatasi toko; snapshot yang tidak
    /// lolos ditolak utuh, keadaan lama tidak berubah.
    pub fn restore(
        &mut self,
        episodes: Vec<Episode>,
        rules: Vec<Rule>,
        skills: BTreeMap<String, Skill>,
        misses: BTreeMap<(String, String), u32>,
    ) -> Result<(), LearnError> {
        if episodes.len() > MAX_EPISODES || rules.len() > MAX_EPISODES || skills.len() > MAX_SKILLS
        {
            return Err(LearnError::StoreFull);
        }
        let mut ids = std::collections::BTreeSet::new();
        for episode in &episodes {
            if episode.id == 0 || !ids.insert(episode.id) {
                return Err(LearnError::InvalidText);
            }
            if normalize_key(&check_text(&episode.key)?) != episode.key || episode.key.is_empty() {
                return Err(LearnError::InvalidText);
            }
            check_text(&episode.wrong)?;
            check_text(&episode.correct)?;
            check_text(&episode.lesson)?;
            check_text(&episode.source)?;
        }
        for rule in &rules {
            if rule.id == 0 || !ids.insert(rule.id) {
                return Err(LearnError::InvalidText);
            }
            if normalize_key(&check_text(&rule.key)?) != rule.key || rule.key.is_empty() {
                return Err(LearnError::InvalidText);
            }
            check_text(&rule.directive)?;
            if rule.episode_ids.contains(&0) {
                return Err(LearnError::InvalidText);
            }
        }
        for (name, skill) in &skills {
            if name != &skill.name
                || normalize_key(&check_text(name)?) != *name
                || skill.steps.is_empty()
                || skill.steps.len() > 32
            {
                return Err(LearnError::InvalidText);
            }
            for step in &skill.steps {
                check_text(step)?;
            }
        }
        if misses.len() > MAX_EPISODES {
            return Err(LearnError::StoreFull);
        }
        for ((phrase, intended), count) in &misses {
            if *count == 0
                || phrase.is_empty()
                || intended.is_empty()
                || phrase == intended
                || normalize_key(&check_text(phrase)?) != *phrase
                || normalize_key(&check_text(intended)?) != *intended
            {
                return Err(LearnError::InvalidText);
            }
        }
        self.next_id = ids.into_iter().max().unwrap_or(0).max(self.next_id);
        self.episodes = episodes;
        self.rules = rules;
        self.skills = skills;
        self.misses = misses;
        Ok(())
    }

    /// Cabut semua jejak belajar satu kunci topik: episode,
    /// aturan, skill, dan catatan meleset yang menyebutnya.
    /// Mengembalikan jumlah catatan terhapus; idempoten.
    pub fn forget_key(&mut self, key: &str) -> usize {
        let key = normalize_key(key);
        if key.is_empty() {
            return 0;
        }
        let before = self.episodes.len()
            + self.rules.len()
            + self.skills.len()
            + self.misses.len()
            + self.episode_perintah.len();
        self.episodes.retain(|e| e.key != key);
        // Episode perintah ikut dilupakan: yang ucapannya atau
        // intent-nya persis kunci itu tidak boleh muncul lagi
        // lewat retrieval/preferensi.
        self.episode_perintah.retain(|e| {
            normalize_key(&e.utterance_masked) != key && normalize_key(&e.intent) != key
        });
        self.rules.retain(|r| r.key != key);
        self.skills.retain(|name, _| *name != key);
        self.misses.retain(|(phrase, intended), _| {
            normalize_key(phrase) != key && normalize_key(intended) != key
        });
        before
            - (self.episodes.len()
                + self.rules.len()
                + self.skills.len()
                + self.misses.len()
                + self.episode_perintah.len())
    }

    /// Kosongkan seluruh jejak belajar (hapus menyeluruh
    /// pemilik). `next_id` tetap monoton.
    pub fn clear_all(&mut self) {
        self.episodes.clear();
        self.episode_perintah.clear();
        self.rules.clear();
        self.skills.clear();
        self.misses.clear();
    }

    /// Catat satu percobaan skill deklaratif.
    ///
    /// Hanya hasil `verified` (diperiksa pemeriksa independen,
    /// mis. keadaan layar dibaca ulang) yang menggerakkan
    /// promosi. Promosi terjadi pada keberhasilan terverifikasi
    /// ke-[`PROMOTE_AFTER_VERIFIED_SUCCESSES`] selama kegagalan
    /// terverifikasi tidak melebihi keberhasilan. Langkah yang
    /// berubah di tengah jalan mereset hitungan: skill yang
    /// dipromosikan harus persis skill yang teruji.
    pub fn record_skill_attempt(
        &mut self,
        name: &str,
        steps: &[&str],
        success: bool,
        verified: bool,
        at: i64,
    ) -> Result<bool, LearnError> {
        let name = normalize_key(&check_text(name)?);
        if name.is_empty() || steps.is_empty() || steps.len() > 32 {
            return Err(LearnError::InvalidText);
        }
        let mut clean_steps = Vec::with_capacity(steps.len());
        for step in steps {
            clean_steps.push(check_text(step)?);
        }
        if !self.skills.contains_key(&name) && self.skills.len() >= MAX_SKILLS {
            return Err(LearnError::StoreFull);
        }
        let skill = self.skills.entry(name.clone()).or_insert_with(|| Skill {
            name: name.clone(),
            steps: clean_steps.clone(),
            verified_successes: 0,
            verified_failures: 0,
            unverified_attempts: 0,
            promoted: false,
            promoted_at: None,
        });
        if skill.steps != clean_steps {
            skill.steps = clean_steps;
            skill.verified_successes = 0;
            skill.verified_failures = 0;
            skill.promoted = false;
            skill.promoted_at = None;
        }
        if !verified {
            skill.unverified_attempts = skill.unverified_attempts.saturating_add(1);
            return Ok(skill.promoted);
        }
        if success {
            skill.verified_successes = skill.verified_successes.saturating_add(1);
        } else {
            skill.verified_failures = skill.verified_failures.saturating_add(1);
        }
        // Promosi bukan seumur hidup: kegagalan terverifikasi yang
        // melewati keberhasilan mencabutnya sampai terbukti lagi.
        if skill.promoted && skill.verified_failures > skill.verified_successes {
            skill.promoted = false;
            skill.promoted_at = None;
        }
        if !skill.promoted
            && skill.verified_successes >= PROMOTE_AFTER_VERIFIED_SUCCESSES
            && skill.verified_failures < skill.verified_successes
        {
            skill.promoted = true;
            skill.promoted_at = Some(at);
        }
        Ok(skill.promoted)
    }

    /// Skill hanya boleh dipakai sesudah promosi.
    pub fn usable_skill(&self, name: &str) -> Option<&Skill> {
        self.skills.get(&normalize_key(name)).filter(|s| s.promoted)
    }

    pub fn skill(&self, name: &str) -> Option<&Skill> {
        self.skills.get(&normalize_key(name))
    }

    /// Hapus fisik satu skill cache berdasarkan nama/kunci.
    pub fn hapus_skill(&mut self, name: &str) -> bool {
        self.skills.remove(&normalize_key(name)).is_some()
    }

    /// Catat frasa yang tidak dikenali lalu dikoreksi pemilik
    /// ke maksud tertentu. Mengembalikan hitungan miss pasangan
    /// (frasa, maksud) ini.
    pub fn record_miss(&mut self, phrase: &str, intended: &str) -> Result<u32, LearnError> {
        let phrase = normalize_key(&check_text(phrase)?);
        let intended = normalize_key(&check_text(intended)?);
        if phrase.is_empty() || intended.is_empty() || phrase == intended {
            return Err(LearnError::InvalidText);
        }
        if self.misses.len() >= MAX_EPISODES
            && !self
                .misses
                .contains_key(&(phrase.clone(), intended.clone()))
        {
            return Err(LearnError::StoreFull);
        }
        let count = self.misses.entry((phrase, intended)).or_insert(0);
        *count = count.saturating_add(1);
        Ok(*count)
    }

    /// Usulan alias: pasangan miss yang mencapai ambang.
    /// Urut hitungan menurun, lalu frasa — deterministik.
    pub fn alias_proposals(&self) -> Vec<AliasProposal> {
        let mut out: Vec<AliasProposal> = self
            .misses
            .iter()
            .filter(|(_, &n)| n >= ALIAS_PROPOSAL_AFTER_MISSES)
            .map(|((phrase, intended), &misses)| AliasProposal {
                phrase: phrase.clone(),
                intended: intended.clone(),
                misses,
            })
            .collect();
        out.sort_by(|a, b| b.misses.cmp(&a.misses).then(a.phrase.cmp(&b.phrase)));
        out
    }
}

// ---------------------------------------------------------------------
// Memori episodik: episode perintah harian termasker
// ---------------------------------------------------------------------

/// Batas keras episode perintah: jumlah, ukuran serial, umur.
pub const MAX_EPISODE_PERINTAH: usize = 8192;
pub const MAX_EPISODE_PERINTAH_BYTES: usize = 2 * 1024 * 1024;
pub const TTL_EPISODE_PERINTAH_DETIK: i64 = 90 * 24 * 3600;
/// Keberhasilan terverifikasi minimum sebelum nilai slot
/// opsional dianggap preferensi teramati Bos.
pub const PREFERENSI_TERAMATI_MIN_SUKSES: u32 = 5;

/// Asal satu episode perintah.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SumberEpisode {
    Suara,
    Ketik,
    Panel,
    Guru,
    Sistem,
}

impl SumberEpisode {
    pub fn label(self) -> &'static str {
        match self {
            SumberEpisode::Suara => "suara",
            SumberEpisode::Ketik => "ketik",
            SumberEpisode::Panel => "panel",
            SumberEpisode::Guru => "guru",
            SumberEpisode::Sistem => "sistem",
        }
    }

    pub fn parse(label: &str) -> Option<Self> {
        Some(match label {
            "suara" => SumberEpisode::Suara,
            "ketik" => SumberEpisode::Ketik,
            "panel" => SumberEpisode::Panel,
            "guru" => SumberEpisode::Guru,
            "sistem" => SumberEpisode::Sistem,
            _ => return None,
        })
    }
}

/// Hasil akhir satu episode perintah, dari verifikasi mesin
/// (bukan laporan diri penafsir).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum HasilEpisode {
    SuksesTerverifikasi,
    GagalEksekusi,
    Buntu,
    DikoreksiBos,
    Negasi,
    DibatalkanDarurat,
}

impl HasilEpisode {
    pub fn label(self) -> &'static str {
        match self {
            HasilEpisode::SuksesTerverifikasi => "sukses",
            HasilEpisode::GagalEksekusi => "gagal",
            HasilEpisode::Buntu => "buntu",
            HasilEpisode::DikoreksiBos => "dikoreksi",
            HasilEpisode::Negasi => "negasi",
            HasilEpisode::DibatalkanDarurat => "darurat",
        }
    }

    pub fn parse(label: &str) -> Option<Self> {
        Some(match label {
            "sukses" => HasilEpisode::SuksesTerverifikasi,
            "gagal" => HasilEpisode::GagalEksekusi,
            "buntu" => HasilEpisode::Buntu,
            "dikoreksi" => HasilEpisode::DikoreksiBos,
            "negasi" => HasilEpisode::Negasi,
            "darurat" => HasilEpisode::DibatalkanDarurat,
            _ => return None,
        })
    }
}

/// Satu episode perintah Bos yang sudah termasker slotnya.
/// Teks bebas (catatan/kueri/label) tidak pernah disimpan
/// mentah: ucapannya bentuk slotteks/slotkueri dan nilai slot
/// bebas hanya hash-nya. Satu-satunya nilai slot yang boleh
/// utuh adalah slot opsional tak sensitif daftar putih
/// (persen volume/kecerahan, menit jangan ganggu) untuk
/// preferensi teramati; itu pun hanya mengisi slot opsional,
/// tidak pernah slot wajib yang tidak disebut Bos.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct EpisodePerintah {
    pub id: u64,
    pub recorded_at: i64,
    pub source: SumberEpisode,
    pub utterance_masked: String,
    pub intent: String,
    pub slots_hash: String,
    /// Langkah kanonik termasker, maks 8.
    pub canonical_steps: Vec<String>,
    pub outcome: HasilEpisode,
    pub confidence: u8,
    pub latency_ms: u32,
    pub supersedes: Option<u64>,
    pub slot_opsional: Option<(String, String)>,
    /// Provenans aturan/skill aktif: tidak dibuang diam-diam
    /// saat toko penuh.
    pub terlindungi: bool,
}

/// Masukan pencatatan episode perintah (id dialokasikan toko).
#[derive(Debug, Clone)]
pub struct MasukanEpisodePerintah {
    pub recorded_at: i64,
    pub source: SumberEpisode,
    pub utterance_masked: String,
    pub intent: String,
    pub slots_hash: String,
    pub canonical_steps: Vec<String>,
    pub outcome: HasilEpisode,
    pub confidence: u8,
    pub latency_ms: u32,
    pub supersedes: Option<u64>,
    pub slot_opsional: Option<(String, String)>,
    pub terlindungi: bool,
}

/// Kunci slot opsional yang boleh disimpan utuh (tak sensitif).
const SLOT_OPSIONAL_IZIN: &[&str] = &["volume_persen", "kecerahan_persen", "dnd_menit"];

fn ukuran_episode(episode: &EpisodePerintah) -> usize {
    // Perkiraan atas ukuran serialnya (field + pemisah +
    // kunci rekaman), supaya batas 2 MiB benar-benar menahan
    // berkasnya, bukan hanya hitungan di memori.
    96 + episode.utterance_masked.len()
        + episode.intent.len()
        + episode.slots_hash.len()
        + episode
            .canonical_steps
            .iter()
            .map(|s| s.len() + 1)
            .sum::<usize>()
        + episode
            .slot_opsional
            .as_ref()
            .map_or(0, |(k, v)| k.len() + v.len() + 1)
}

fn validasi_episode_perintah(episode: &EpisodePerintah) -> Result<(), LearnError> {
    if episode.utterance_masked.trim().is_empty()
        || episode.utterance_masked.len() > MAX_TEXT_BYTES
        || episode.intent.is_empty()
        || episode.intent.len() > 64
        || episode.canonical_steps.len() > 8
        || episode
            .canonical_steps
            .iter()
            .any(|s| s.trim().is_empty() || s.len() > MAX_TEXT_BYTES)
        || episode.confidence > 100
        || episode.slots_hash.len() > 64
        || !episode.slots_hash.chars().all(|c| c.is_ascii_hexdigit())
    {
        return Err(LearnError::InvalidText);
    }
    if let Some((kunci, nilai)) = &episode.slot_opsional {
        if !SLOT_OPSIONAL_IZIN.contains(&kunci.as_str())
            || nilai.is_empty()
            || nilai.len() > 32
            || !nilai.chars().all(|c| c.is_ascii_digit())
        {
            return Err(LearnError::InvalidText);
        }
    }
    // Rahasia ditolak utuh, bukan diredaksi sebagian: episode
    // yang terdeteksi memuat rahasia tidak disimpan sama sekali.
    if contains_secret(&episode.utterance_masked)
        || contains_secret(&episode.intent)
        || episode.canonical_steps.iter().any(|s| contains_secret(s))
    {
        return Err(LearnError::SecretRefused);
    }
    Ok(())
}

impl LearnStore {
    pub fn episode_perintah(&self) -> &[EpisodePerintah] {
        &self.episode_perintah
    }

    /// Ukuran serial perkiraan seluruh episode perintah.
    pub fn ukuran_episode_perintah(&self) -> usize {
        self.episode_perintah.iter().map(ukuran_episode).sum()
    }

    /// Buang fisik episode perintah yang melewati TTL 90 hari.
    /// Mengembalikan jumlah terbuang.
    pub fn pangkas_episode_perintah_kedaluwarsa(&mut self, now_unix: i64) -> usize {
        let sebelum = self.episode_perintah.len();
        self.episode_perintah
            .retain(|e| now_unix.saturating_sub(e.recorded_at) <= TTL_EPISODE_PERINTAH_DETIK);
        sebelum - self.episode_perintah.len()
    }

    /// Catat satu episode perintah termasker. Penuh berarti
    /// episode sukses tertua yang tidak terlindungi dibuang;
    /// bila semua terlindungi, pencatatan berhenti jujur
    /// (StoreFull) dan pemanggil melaporkannya, bukan gagal
    /// diam-diam.
    pub fn catat_episode_perintah(
        &mut self,
        masukan: MasukanEpisodePerintah,
        now_unix: i64,
    ) -> Result<u64, LearnError> {
        self.pangkas_episode_perintah_kedaluwarsa(now_unix);
        let mut episode = EpisodePerintah {
            id: 0,
            recorded_at: masukan.recorded_at,
            source: masukan.source,
            utterance_masked: masukan.utterance_masked.trim().to_string(),
            intent: masukan.intent.trim().to_string(),
            slots_hash: masukan.slots_hash,
            canonical_steps: masukan.canonical_steps,
            outcome: masukan.outcome,
            confidence: masukan.confidence,
            latency_ms: masukan.latency_ms,
            supersedes: masukan.supersedes,
            slot_opsional: masukan.slot_opsional,
            terlindungi: masukan.terlindungi,
        };
        validasi_episode_perintah(&episode)?;
        let ukuran_baru = ukuran_episode(&episode);
        while self.episode_perintah.len() >= MAX_EPISODE_PERINTAH
            || self.ukuran_episode_perintah() + ukuran_baru > MAX_EPISODE_PERINTAH_BYTES
        {
            let Some(pos) = self
                .episode_perintah
                .iter()
                .position(|e| e.outcome == HasilEpisode::SuksesTerverifikasi && !e.terlindungi)
            else {
                return Err(LearnError::StoreFull);
            };
            self.episode_perintah.remove(pos);
        }
        episode.id = self.alloc_id();
        let id = episode.id;
        self.episode_perintah.push(episode);
        Ok(id)
    }

    /// Pulihkan episode perintah dari snapshot. Divalidasi
    /// ulang utuh (rahasia, batas, id unik); snapshot tidak
    /// lolos ditolak tanpa mengubah keadaan lama.
    pub fn restore_episode_perintah(
        &mut self,
        mut episodes: Vec<EpisodePerintah>,
    ) -> Result<(), LearnError> {
        if episodes.len() > MAX_EPISODE_PERINTAH {
            return Err(LearnError::StoreFull);
        }
        let mut ids = std::collections::BTreeSet::new();
        let mut total = 0usize;
        for episode in &episodes {
            if episode.id == 0 || !ids.insert(episode.id) {
                return Err(LearnError::InvalidText);
            }
            validasi_episode_perintah(episode)?;
            total += ukuran_episode(episode);
            if total > MAX_EPISODE_PERINTAH_BYTES {
                return Err(LearnError::StoreFull);
            }
        }
        episodes.sort_by_key(|e| e.id);
        self.next_id = ids.into_iter().max().unwrap_or(0).max(self.next_id);
        self.episode_perintah = episodes;
        Ok(())
    }

    /// Lupakan fisik episode perintah terakhir ("lupakan
    /// episode terakhir"). True bila ada yang terhapus.
    pub fn lupakan_episode_perintah_terakhir(&mut self) -> bool {
        self.episode_perintah.pop().is_some()
    }

    /// Lupakan fisik satu episode perintah berdasarkan id.
    pub fn lupakan_episode_perintah(&mut self, id: u64) -> bool {
        let sebelum = self.episode_perintah.len();
        self.episode_perintah.retain(|e| e.id != id);
        self.episode_perintah.len() != sebelum
    }

    /// Buang sampai `n` episode sukses tertua tak terlindungi
    /// (untuk batas rekaman snapshot persist). Mengembalikan
    /// jumlah terbuang.
    pub fn buang_episode_perintah_tertua(&mut self, n: usize) -> usize {
        let mut terbuang = 0usize;
        while terbuang < n {
            let Some(pos) = self
                .episode_perintah
                .iter()
                .position(|e| e.outcome == HasilEpisode::SuksesTerverifikasi && !e.terlindungi)
            else {
                break;
            };
            self.episode_perintah.remove(pos);
            terbuang += 1;
        }
        terbuang
    }

    /// Preferensi teramati: nilai slot opsional yang sama pada
    /// minimal 5 keberhasilan terverifikasi tanpa koreksi Bos di
    /// antaranya untuk intent itu. Urut hitungan menurun.
    /// Preferensi titipan Bos selalu menang atas ini; pemanggil
    /// yang menyaringnya.
    pub fn preferensi_teramati(&self) -> Vec<(String, String, u32)> {
        let mut hitungan: BTreeMap<(String, String, String), u32> = BTreeMap::new();
        for episode in &self.episode_perintah {
            match episode.outcome {
                HasilEpisode::DikoreksiBos => {
                    hitungan.retain(|(intent, _, _), _| intent != &episode.intent);
                }
                HasilEpisode::SuksesTerverifikasi => {
                    if let Some((kunci, nilai)) = &episode.slot_opsional {
                        *hitungan
                            .entry((episode.intent.clone(), kunci.clone(), nilai.clone()))
                            .or_insert(0) += 1;
                    }
                }
                _ => {}
            }
        }
        let mut out: Vec<(String, String, u32)> = hitungan
            .into_iter()
            .filter(|(_, n)| *n >= PREFERENSI_TERAMATI_MIN_SUKSES)
            .map(|((_, kunci, nilai), n)| (kunci, nilai, n))
            .collect();
        // Satu nilai per kunci: yang paling sering menang.
        out.sort_by(|a, b| b.2.cmp(&a.2).then(a.0.cmp(&b.0)).then(a.1.cmp(&b.1)));
        let mut kunci_terlihat = std::collections::BTreeSet::new();
        out.retain(|(kunci, _, _)| kunci_terlihat.insert(kunci.clone()));
        out
    }

    /// Contoh negatif dari episode gagal/dikoreksi dengan bobot
    /// meluruh: umur <= 30 hari bobot penuh, 30-90 hari
    /// separuh, sesudah itu hilang bersama TTL.
    pub fn contoh_negatif_episode(&self, now_unix: i64) -> Vec<(String, f64)> {
        self.episode_perintah
            .iter()
            .filter(|e| {
                matches!(
                    e.outcome,
                    HasilEpisode::GagalEksekusi | HasilEpisode::DikoreksiBos
                )
            })
            .filter_map(|e| {
                let umur = now_unix.saturating_sub(e.recorded_at);
                if umur > TTL_EPISODE_PERINTAH_DETIK {
                    None
                } else if umur > 30 * 24 * 3600 {
                    Some((e.utterance_masked.clone(), 0.5))
                } else {
                    Some((e.utterance_masked.clone(), 1.0))
                }
            })
            .collect()
    }

    /// Episode serupa secara leksikal atas ucapan termasker
    /// (tumpang tindih token), untuk usulan alias dan bahan
    /// latih masa depan. Deterministik, tanpa model.
    ///
    /// Penjaga jawaban basi: pertanyaan intent jelas
    /// (pengetahuan/hitung/bahasa, pola ibu kota/mata
    /// uang/terbesar/berasal daerah) hanya serupa dengan
    /// episode yang intent+entitasnya persis sama; bingkai
    /// mirip dengan entitas beda bukan episode serupa.
    /// Perintah biasa wajib tumpang tindih token >= 0,5
    /// (Jaccard), bukan satu token bingkai saja.
    pub fn episode_serupa(&self, utterance_masked: &str, batas: usize) -> Vec<&EpisodePerintah> {
        let kueri: std::collections::BTreeSet<String> = normalize_key(utterance_masked)
            .split_whitespace()
            .map(str::to_string)
            .collect();
        if kueri.is_empty() {
            return Vec::new();
        }
        let mut peringkat: Vec<(usize, &EpisodePerintah)> = self
            .episode_perintah
            .iter()
            .filter(|e| {
                !crate::semantic::cache_beda_intent_entitas(utterance_masked, &e.utterance_masked)
            })
            .map(|e| {
                let token: std::collections::BTreeSet<String> = normalize_key(&e.utterance_masked)
                    .split_whitespace()
                    .map(str::to_string)
                    .collect();
                let tumpang = kueri.intersection(&token).count();
                let gabung = kueri.union(&token).count();
                (tumpang, gabung, e)
            })
            .filter(|(tumpang, gabung, _)| *gabung > 0 && *tumpang * 2 >= *gabung)
            .map(|(tumpang, _, e)| (tumpang, e))
            .collect();
        peringkat.sort_by(|a, b| b.0.cmp(&a.0).then(b.1.id.cmp(&a.1.id)));
        peringkat.into_iter().take(batas).map(|(_, e)| e).collect()
    }

    /// Ekspor bahan latih hanya bentuk termasker dari episode
    /// sukses terverifikasi: (ucapan termasker, intent).
    pub fn ekspor_latih_episode(&self) -> Vec<(String, String)> {
        self.episode_perintah
            .iter()
            .filter(|e| e.outcome == HasilEpisode::SuksesTerverifikasi)
            .map(|e| (e.utterance_masked.clone(), e.intent.clone()))
            .collect()
    }
}
