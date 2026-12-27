// Tahap E — memori bi-temporal dengan provenance dan fusion RRF.
//
// Pola Graphiti tanpa graph DB: tiap fakta membawa dua sumbu waktu —
// waktu berlaku (`valid_from`/`valid_to`) dan waktu dicatat
// (`recorded_at`) — plus `superseded_by` dan `episode_id` asal.
// Kontradiksi tidak menghapus: fakta lama diinvalidasi
// (`valid_to` ditutup, `superseded_by` menunjuk pengganti) sehingga
// query as-of masa lampau tetap menjawab benar. Penghapusan fisik
// hanya atas perintah pemilik: Forget/Wipe membuang baris dari
// penyimpanan dan indeks (indeks dihitung dari baris yang ada,
// jadi tidak ada sisa indeks yatim), dan fakta temporer
// `expires_at` auto-forget saat kedaluwarsa.
//
// Retrieval fusion: BM25 + hashing char-ngram digabung Reciprocal
// Rank Fusion; mode ablasi tersedia supaya keunggulan fusion
// terukur, bukan diklaim. Profil static/dynamic pola Supermemory:
// fakta statis tidak pernah ditimpa fakta dinamis temporer.

use std::collections::{BTreeMap, HashMap};

/// Batas keras data serialisasi yang diterima deserialize.
pub const MAX_TEMPORAL_BYTES: usize = 2 * 1024 * 1024;
/// Batas wajar jumlah fakta/episode dalam satu data muatan.
pub const MAX_TEMPORAL_FACTS: usize = 8192;
pub const MAX_TEMPORAL_EPISODES: usize = 8192;

pub type FactId = u64;
pub type EpisodeId = u64;
/// Detik Unix; pemanggil menyediakan waktu (modul tidak membaca jam,
/// supaya semua uji deterministik).
pub type UnixSecs = i64;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ProfileKind {
    /// Fakta jangka panjang pemilik (nama, kota asal, preferensi tetap).
    Static,
    /// Keadaan sementara (lagi di mana, fokus hari ini); boleh kedaluwarsa.
    Dynamic,
    /// Fakta umum tanpa peran profil.
    General,
}

impl ProfileKind {
    fn tag(self) -> &'static str {
        match self {
            ProfileKind::Static => "static",
            ProfileKind::Dynamic => "dynamic",
            ProfileKind::General => "general",
        }
    }
    fn from_tag(s: &str) -> Option<ProfileKind> {
        match s {
            "static" => Some(ProfileKind::Static),
            "dynamic" => Some(ProfileKind::Dynamic),
            "general" => Some(ProfileKind::General),
            _ => None,
        }
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct Episode {
    pub id: EpisodeId,
    pub recorded_at: UnixSecs,
    /// Kanal asal: "suara", "ketik", "impor", nama berkas, dsb.
    pub source: String,
    pub summary: String,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Fact {
    pub id: FactId,
    pub subject: String,
    pub predicate: String,
    pub value: String,
    /// Teks bebas untuk retrieval (biasanya kalimat fakta).
    pub text: String,
    pub valid_from: UnixSecs,
    /// None = masih berlaku tanpa batas.
    pub valid_to: Option<UnixSecs>,
    pub recorded_at: UnixSecs,
    pub superseded_by: Option<FactId>,
    /// Waktu transaksi koreksi yang menginvalidasi fakta ini
    /// dicatat (None = belum pernah diinvalidasi). Sumbu
    /// bi-temporal kedua: query as-of dengan `known_at` sebelum
    /// waktu ini masih melihat fakta ini berlaku seperti yang
    /// diketahui saat itu, walau koreksi retroaktif kemudian
    /// menutup `valid_to`-nya.
    pub invalidated_at: Option<UnixSecs>,
    pub episode_id: EpisodeId,
    pub profile: ProfileKind,
    /// Fakta temporer: sesudah waktu ini auto-forget fisik.
    pub expires_at: Option<UnixSecs>,
}

impl Fact {
    pub fn is_valid_at(&self, t: UnixSecs) -> bool {
        self.valid_from <= t && self.valid_to.map(|to| t < to).unwrap_or(true)
    }
    pub fn is_expired(&self, now: UnixSecs) -> bool {
        self.expires_at.map(|e| now >= e).unwrap_or(false)
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct AssertOutcome {
    pub fact_id: FactId,
    /// Fakta lama yang diinvalidasi oleh kontradiksi ini.
    pub invalidated: Vec<FactId>,
    /// True bila fakta yang sama persis sudah ada (tidak diduplikasi).
    pub duplicate: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RetrievalMode {
    Bm25Only,
    NgramOnly,
    /// Fusion RRF BM25 + ngram.
    FusionRrf,
}

#[derive(Debug, Clone, PartialEq)]
pub struct SearchHit {
    pub fact_id: FactId,
    pub score: f64,
    pub bm25_rank: Option<usize>,
    pub ngram_rank: Option<usize>,
}

#[derive(Debug, Default)]
pub struct TemporalMemory {
    facts: Vec<Fact>,
    episodes: Vec<Episode>,
    next_fact: FactId,
    next_episode: EpisodeId,
}

fn norm_key(s: &str) -> String {
    s.trim().to_lowercase()
}

impl TemporalMemory {
    pub fn new() -> Self {
        TemporalMemory {
            facts: Vec::new(),
            episodes: Vec::new(),
            next_fact: 1,
            next_episode: 1,
        }
    }

    pub fn fact_count(&self) -> usize {
        self.facts.len()
    }
    pub fn episode_count(&self) -> usize {
        self.episodes.len()
    }
    pub fn fact(&self, id: FactId) -> Option<&Fact> {
        self.facts.iter().find(|f| f.id == id)
    }
    pub fn episode(&self, id: EpisodeId) -> Option<&Episode> {
        self.episodes.iter().find(|e| e.id == id)
    }
    /// Provenance: episode asal sebuah fakta.
    pub fn provenance(&self, fact_id: FactId) -> Option<&Episode> {
        self.episode(self.fact(fact_id)?.episode_id)
    }

    pub fn add_episode(&mut self, recorded_at: UnixSecs, source: &str, summary: &str) -> EpisodeId {
        let id = self.next_episode;
        self.next_episode += 1;
        self.episodes.push(Episode {
            id,
            recorded_at,
            source: source.to_string(),
            summary: summary.to_string(),
        });
        id
    }

    /// Nyatakan fakta baru. Bila ada fakta aktif subjek+predikat sama
    /// dengan nilai berbeda dan jendela berlaku tumpang tindih, fakta
    /// lama diinvalidasi (valid_to = valid_from baru, superseded_by =
    /// id baru) — jejaknya tetap ada untuk query as-of. Fakta sama
    /// persis tidak diduplikasi. Fakta statis tidak diinvalidasi oleh
    /// fakta dinamis (dan sebaliknya): keduanya hidup berdampingan.
    #[allow(clippy::too_many_arguments)]
    pub fn assert_fact(
        &mut self,
        subject: &str,
        predicate: &str,
        value: &str,
        text: &str,
        valid_from: UnixSecs,
        recorded_at: UnixSecs,
        episode_id: EpisodeId,
        profile: ProfileKind,
        expires_at: Option<UnixSecs>,
    ) -> AssertOutcome {
        let (subj, pred) = (norm_key(subject), norm_key(predicate));
        for f in &self.facts {
            if norm_key(&f.subject) == subj
                && norm_key(&f.predicate) == pred
                && f.value == value
                && f.profile == profile
                && f.is_valid_at(valid_from)
                && f.superseded_by.is_none()
            {
                return AssertOutcome {
                    fact_id: f.id,
                    invalidated: Vec::new(),
                    duplicate: true,
                };
            }
        }
        let id = self.next_fact;
        self.next_fact += 1;
        let mut invalidated = Vec::new();
        for f in &mut self.facts {
            let same_slot = norm_key(&f.subject) == subj && norm_key(&f.predicate) == pred;
            let same_profile_lane = f.profile == profile || profile == ProfileKind::General;
            let overlaps =
                f.valid_from <= valid_from && f.valid_to.map(|to| to > valid_from).unwrap_or(true);
            if same_slot
                && same_profile_lane
                && overlaps
                && f.value != value
                && f.superseded_by.is_none()
            {
                f.valid_to = Some(valid_from);
                f.superseded_by = Some(id);
                f.invalidated_at = Some(recorded_at);
                invalidated.push(f.id);
            }
        }
        self.facts.push(Fact {
            id,
            subject: subject.to_string(),
            predicate: predicate.to_string(),
            value: value.to_string(),
            text: if text.is_empty() {
                format!("{} {} {}", subject, predicate, value)
            } else {
                text.to_string()
            },
            valid_from,
            valid_to: None,
            recorded_at,
            superseded_by: None,
            invalidated_at: None,
            episode_id,
            profile,
            expires_at,
        });
        AssertOutcome {
            fact_id: id,
            invalidated,
            duplicate: false,
        }
    }

    /// Query bi-temporal: fakta yang berlaku pada `valid_at` DAN sudah
    /// dicatat pada `known_at` (None = pengetahuan terbaru). Inilah
    /// bedanya "apa yang benar pada waktu T" vs "apa yang kita tahu
    /// pada waktu T tentang waktu T".
    pub fn query_as_of(
        &self,
        subject: &str,
        predicate: &str,
        valid_at: UnixSecs,
        known_at: Option<UnixSecs>,
    ) -> Option<&Fact> {
        let (subj, pred) = (norm_key(subject), norm_key(predicate));
        let known = known_at.unwrap_or(UnixSecs::MAX);
        self.facts
            .iter()
            .filter(|f| {
                if norm_key(&f.subject) != subj || norm_key(&f.predicate) != pred {
                    return false;
                }
                if f.recorded_at > known || f.valid_from > valid_at {
                    return false;
                }
                match f.valid_to {
                    None => true,
                    Some(to) if valid_at < to => true,
                    // Koreksi retroaktif menutup valid_to sesudah
                    // fakta ini diketahui: pada known_at sebelum
                    // invalidasi dicatat, fakta ini masih yang
                    // diketahui berlaku pada valid_at.
                    Some(_) => f.invalidated_at.map(|inv| known < inv).unwrap_or(false),
                }
            })
            .max_by_key(|f| (f.valid_from, f.recorded_at, f.id))
    }

    /// Nilai berlaku sekarang (valid_at = now, pengetahuan terbaru,
    /// belum kedaluwarsa).
    pub fn current(&self, subject: &str, predicate: &str, now: UnixSecs) -> Option<&Fact> {
        self.query_as_of(subject, predicate, now, None)
            .filter(|f| !f.is_expired(now))
    }

    /// Riwayat lengkap satu slot, urut waktu berlaku (termasuk yang
    /// sudah diinvalidasi — jejak tidak dihapus).
    pub fn history(&self, subject: &str, predicate: &str) -> Vec<&Fact> {
        let (subj, pred) = (norm_key(subject), norm_key(predicate));
        let mut out: Vec<&Fact> = self
            .facts
            .iter()
            .filter(|f| norm_key(&f.subject) == subj && norm_key(&f.predicate) == pred)
            .collect();
        out.sort_by_key(|f| (f.valid_from, f.recorded_at, f.id));
        out
    }

    /// Profil: nilai terbaru per predikat untuk satu jenis profil.
    /// Dinamis yang kedaluwarsa tidak muncul; statis tidak tersentuh
    /// perubahan dinamis.
    pub fn profile(&self, kind: ProfileKind, now: UnixSecs) -> BTreeMap<String, String> {
        let mut latest: BTreeMap<String, &Fact> = BTreeMap::new();
        for f in &self.facts {
            if f.profile != kind || !f.is_valid_at(now) || f.is_expired(now) {
                continue;
            }
            let key = format!("{}.{}", norm_key(&f.subject), norm_key(&f.predicate));
            let replace = latest
                .get(&key)
                .map(|old| (f.valid_from, f.id) > (old.valid_from, old.id))
                .unwrap_or(true);
            if replace {
                latest.insert(key, f);
            }
        }
        latest
            .into_iter()
            .map(|(k, f)| (k, f.value.clone()))
            .collect()
    }

    // ------------------------------------------------------ Retrieval

    fn active_facts(&self, now: UnixSecs) -> Vec<&Fact> {
        self.facts
            .iter()
            .filter(|f| f.is_valid_at(now) && !f.is_expired(now) && f.superseded_by.is_none())
            .collect()
    }

    /// Cari fakta aktif. Fakta basi (diinvalidasi/kedaluwarsa/tidak
    /// berlaku) tidak pernah muncul sebagai hasil aktif.
    pub fn search(
        &self,
        query: &str,
        now: UnixSecs,
        top_k: usize,
        mode: RetrievalMode,
    ) -> Vec<SearchHit> {
        let docs = self.active_facts(now);
        if docs.is_empty() || top_k == 0 {
            return Vec::new();
        }
        let bm25 = bm25_ranking(query, &docs);
        let ngram = ngram_ranking(query, &docs);
        let rank_of =
            |ranking: &[(FactId, f64)], id: FactId| ranking.iter().position(|(fid, _)| *fid == id);
        let mut hits: Vec<SearchHit> = match mode {
            RetrievalMode::Bm25Only => bm25
                .iter()
                .enumerate()
                .map(|(i, (id, s))| SearchHit {
                    fact_id: *id,
                    score: *s,
                    bm25_rank: Some(i),
                    ngram_rank: rank_of(&ngram, *id),
                })
                .collect(),
            RetrievalMode::NgramOnly => ngram
                .iter()
                .enumerate()
                .map(|(i, (id, s))| SearchHit {
                    fact_id: *id,
                    score: *s,
                    bm25_rank: rank_of(&bm25, *id),
                    ngram_rank: Some(i),
                })
                .collect(),
            RetrievalMode::FusionRrf => {
                const K: f64 = 60.0;
                let mut fused: HashMap<FactId, f64> = HashMap::new();
                for (i, (id, _)) in bm25.iter().enumerate() {
                    *fused.entry(*id).or_default() += 1.0 / (K + i as f64 + 1.0);
                }
                for (i, (id, _)) in ngram.iter().enumerate() {
                    *fused.entry(*id).or_default() += 1.0 / (K + i as f64 + 1.0);
                }
                fused
                    .into_iter()
                    .map(|(id, score)| SearchHit {
                        fact_id: id,
                        score,
                        bm25_rank: rank_of(&bm25, id),
                        ngram_rank: rank_of(&ngram, id),
                    })
                    .collect()
            }
        };
        hits.retain(|h| h.score > 0.0);
        hits.sort_by(|a, b| {
            b.score
                .partial_cmp(&a.score)
                .unwrap_or(std::cmp::Ordering::Equal)
                .then(a.fact_id.cmp(&b.fact_id))
        });
        hits.truncate(top_k);
        hits
    }

    // ------------------------------------------- Forget / Wipe / expiry

    /// Auto-forget fisik fakta temporer yang kedaluwarsa pada `now`.
    /// Mengembalikan jumlah yang dibuang.
    pub fn purge_expired(&mut self, now: UnixSecs) -> usize {
        let before = self.facts.len();
        self.facts.retain(|f| !f.is_expired(now));
        before - self.facts.len()
    }

    /// Forget fisik satu slot (semua versi) atas perintah pemilik.
    /// Baris benar-benar dibuang, bukan ditandai.
    pub fn forget_slot(&mut self, subject: &str, predicate: &str) -> usize {
        let (subj, pred) = (norm_key(subject), norm_key(predicate));
        let before = self.facts.len();
        self.facts
            .retain(|f| !(norm_key(&f.subject) == subj && norm_key(&f.predicate) == pred));
        before - self.facts.len()
    }

    /// Forget fisik semua fakta yang teks/nilainya memuat potongan ini.
    pub fn forget_containing(&mut self, needle: &str) -> usize {
        let needle = needle.to_lowercase();
        let before = self.facts.len();
        self.facts.retain(|f| {
            !f.text.to_lowercase().contains(&needle) && !f.value.to_lowercase().contains(&needle)
        });
        before - self.facts.len()
    }

    /// Wipe fisik seluruh memori temporal (fakta + episode).
    pub fn wipe(&mut self) -> usize {
        let n = self.facts.len() + self.episodes.len();
        self.facts.clear();
        self.episodes.clear();
        n
    }

    /// Pindai penyimpanan mentah: true bila potongan teks masih ada
    /// di mana pun (fakta/episode). Alat verifikasi Forget/Wipe.
    pub fn storage_contains(&self, needle: &str) -> bool {
        let needle = needle.to_lowercase();
        self.facts.iter().any(|f| {
            f.subject.to_lowercase().contains(&needle)
                || f.predicate.to_lowercase().contains(&needle)
                || f.value.to_lowercase().contains(&needle)
                || f.text.to_lowercase().contains(&needle)
        }) || self.episodes.iter().any(|e| {
            e.source.to_lowercase().contains(&needle) || e.summary.to_lowercase().contains(&needle)
        })
    }

    // ---------------------------------------------------- Serialisasi

    /// Format baris tab-terpisah dengan escape + checksum FNV-1a di
    /// baris terakhir. Cukup untuk persistensi berkas pemilik dan
    /// verifikasi Forget sesudah muat ulang.
    pub fn serialize(&self) -> String {
        self.serialize_inner(false)
    }

    /// Bentuk yang boleh mendarat di disk: setiap field teks
    /// diredaksi penyaring rahasia yang sama dengan persist.rs
    /// sebelum di-escape dan di-checksum, jadi byte di disk tidak
    /// memuat rahasia terdeteksi dan format tetap sah dimuat
    /// ulang. Isi memori di RAM tidak berubah.
    pub fn serialize_for_disk(&self) -> String {
        self.serialize_inner(true)
    }

    fn serialize_inner(&self, redact: bool) -> String {
        let field = |text: &str| -> String {
            if redact {
                escape(&crate::persist::redact_secrets(text).0)
            } else {
                escape(text)
            }
        };
        let mut out = String::from("SEMAR-TEMPORAL-1\n");
        for e in &self.episodes {
            out.push_str(&format!(
                "E\t{}\t{}\t{}\t{}\n",
                e.id,
                e.recorded_at,
                field(&e.source),
                field(&e.summary)
            ));
        }
        for f in &self.facts {
            // Nilai dinilai BERSAMA subject+predicate: label
            // rahasia bisa tinggal di subject/predicate dan
            // nilainya sendiri tampak jinak per field ("bank" +
            // "pin" + "123456", "gmail" + "password" +
            // "rahasiaku"). Bila gabungannya terdeteksi rahasia,
            // nilai dan teks bebas tidak mendarat mentah di disk.
            let joint_secret = redact
                && (crate::persist::contains_secret(&format!(
                    "{} {} {}",
                    f.subject, f.predicate, f.value
                )) || crate::persist::contains_secret(&format!("{} {}", f.predicate, f.value))
                    || crate::persist::contains_secret(&format!("{} {}", f.subject, f.value)));
            let value_field = if joint_secret {
                escape(crate::persist::REDACTION_MARKER)
            } else {
                field(&f.value)
            };
            let text_field = if joint_secret {
                field(
                    &crate::persist::redact_secrets(&format!(
                        "{} {} {}",
                        f.subject, f.predicate, f.value
                    ))
                    .0,
                )
            } else {
                field(&f.text)
            };
            out.push_str(&format!(
                "F\t{}\t{}\t{}\t{}\t{}\t{}\t{}\t{}\t{}\t{}\t{}\t{}\t{}\n",
                f.id,
                field(&f.subject),
                field(&f.predicate),
                value_field,
                text_field,
                f.valid_from,
                f.valid_to
                    .map(|v| v.to_string())
                    .unwrap_or_else(|| "-".into()),
                f.recorded_at,
                f.superseded_by
                    .map(|v| v.to_string())
                    .unwrap_or_else(|| "-".into()),
                f.episode_id,
                f.profile.tag(),
                f.expires_at
                    .map(|v| v.to_string())
                    .unwrap_or_else(|| "-".into()),
                f.invalidated_at
                    .map(|v| v.to_string())
                    .unwrap_or_else(|| "-".into()),
            ));
        }
        let checksum = fnv1a(out.as_bytes());
        out.push_str(&format!("C\t{:016x}\n", checksum));
        out
    }

    pub fn deserialize(data: &str) -> Result<TemporalMemory, String> {
        if data.len() > MAX_TEMPORAL_BYTES {
            return Err("data memori temporal melewati batas 2MB".into());
        }
        if !data.ends_with('\n') {
            return Err("data memori temporal tidak diakhiri newline".into());
        }
        let mut lines: Vec<&str> = data.lines().collect();
        let checksum_line = lines.pop().ok_or("data kosong")?;
        let expected = checksum_line
            .strip_prefix("C\t")
            .ok_or("baris checksum hilang")?;
        // checked_sub: baris checksum yang menelan seluruh data
        // tidak boleh underflow (panic di debug, wrap di rilis).
        let body_len = data
            .len()
            .checked_sub(checksum_line.len() + 1)
            .ok_or("baris checksum tidak sah")?;
        let actual = format!("{:016x}", fnv1a(&data.as_bytes()[..body_len]));
        if actual != expected {
            return Err("checksum memori temporal tidak cocok".into());
        }
        if lines.first() != Some(&"SEMAR-TEMPORAL-1") {
            return Err("kepala format tidak dikenal".into());
        }
        let mut mem = TemporalMemory::new();
        for line in &lines[1..] {
            let fields: Vec<&str> = line.split('\t').collect();
            match fields.first().copied() {
                Some("E") if fields.len() == 5 => {
                    if mem.episodes.len() >= MAX_TEMPORAL_EPISODES {
                        return Err("jumlah episode memori temporal melewati batas".into());
                    }
                    let id: EpisodeId = parse_num(fields[1])?;
                    mem.next_episode = mem
                        .next_episode
                        .max(id.checked_add(1).ok_or("id episode tidak sah")?);
                    mem.episodes.push(Episode {
                        id,
                        recorded_at: parse_num(fields[2])?,
                        source: unescape(fields[3]),
                        summary: unescape(fields[4]),
                    });
                }
                // 13 field = berkas lama tanpa invalidated_at;
                // 14 field = format kini. Keduanya sah dimuat.
                Some("F") if fields.len() == 13 || fields.len() == 14 => {
                    if mem.facts.len() >= MAX_TEMPORAL_FACTS {
                        return Err("jumlah fakta memori temporal melewati batas".into());
                    }
                    let id: FactId = parse_num(fields[1])?;
                    mem.next_fact = mem
                        .next_fact
                        .max(id.checked_add(1).ok_or("id fakta tidak sah")?);
                    mem.facts.push(Fact {
                        id,
                        subject: unescape(fields[2]),
                        predicate: unescape(fields[3]),
                        value: unescape(fields[4]),
                        text: unescape(fields[5]),
                        valid_from: parse_num(fields[6])?,
                        valid_to: parse_opt(fields[7])?,
                        recorded_at: parse_num(fields[8])?,
                        superseded_by: parse_opt(fields[9])?,
                        invalidated_at: if fields.len() == 14 {
                            parse_opt(fields[13])?
                        } else {
                            None
                        },
                        episode_id: parse_num(fields[10])?,
                        profile: ProfileKind::from_tag(fields[11])
                            .ok_or("jenis profil tidak dikenal")?,
                        expires_at: parse_opt(fields[12])?,
                    });
                }
                _ => {
                    return Err(format!(
                        "baris tidak dikenal: {}",
                        &line[..line.len().min(40)]
                    ))
                }
            }
        }
        // Berkas lama: invalidated_at disimpulkan dari waktu
        // catat fakta pengganti, supaya query bi-temporal tetap
        // benar sesudah muat ulang format lama.
        let recorded_by_id: std::collections::HashMap<FactId, UnixSecs> =
            mem.facts.iter().map(|f| (f.id, f.recorded_at)).collect();
        for fact in &mut mem.facts {
            if fact.invalidated_at.is_none() {
                if let Some(replacement) = fact.superseded_by {
                    fact.invalidated_at = recorded_by_id.get(&replacement).copied();
                }
            }
        }
        Ok(mem)
    }
}

fn parse_num<T: std::str::FromStr>(s: &str) -> Result<T, String> {
    s.parse().map_err(|_| format!("angka rusak: {}", s))
}
fn parse_opt<T: std::str::FromStr>(s: &str) -> Result<Option<T>, String> {
    if s == "-" {
        Ok(None)
    } else {
        Ok(Some(parse_num(s)?))
    }
}

fn escape(s: &str) -> String {
    s.replace('\\', "\\\\")
        .replace('\t', "\\t")
        .replace('\n', "\\n")
        .replace('\r', "\\r")
}
fn unescape(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    let mut chars = s.chars();
    while let Some(c) = chars.next() {
        if c == '\\' {
            match chars.next() {
                Some('t') => out.push('\t'),
                Some('n') => out.push('\n'),
                Some('r') => out.push('\r'),
                Some(other) => out.push(other),
                None => out.push('\\'),
            }
        } else {
            out.push(c);
        }
    }
    out
}

pub fn fnv1a(data: &[u8]) -> u64 {
    let mut h = 0xcbf2_9ce4_8422_2325u64;
    for &b in data {
        h ^= b as u64;
        h = h.wrapping_mul(0x0000_0100_0000_01b3);
    }
    h
}

// ------------------------------------------------------------ BM25/ngram

fn tokenize(s: &str) -> Vec<String> {
    s.to_lowercase()
        .split(|c: char| !c.is_alphanumeric())
        .filter(|w| w.len() >= 2)
        .map(|w| w.to_string())
        .collect()
}

fn bm25_ranking(query: &str, docs: &[&Fact]) -> Vec<(FactId, f64)> {
    let q_terms = tokenize(query);
    if q_terms.is_empty() || docs.is_empty() {
        return Vec::new();
    }
    let doc_tokens: Vec<Vec<String>> = docs
        .iter()
        .map(|f| {
            tokenize(&format!(
                "{} {} {} {}",
                f.subject, f.predicate, f.value, f.text
            ))
        })
        .collect();
    let avg_len =
        doc_tokens.iter().map(|d| d.len()).sum::<usize>() as f64 / docs.len().max(1) as f64;
    let mut df: HashMap<&str, usize> = HashMap::new();
    for tokens in &doc_tokens {
        let mut seen: Vec<&str> = tokens.iter().map(|s| s.as_str()).collect();
        seen.sort();
        seen.dedup();
        for t in seen {
            *df.entry(t).or_default() += 1;
        }
    }
    let (k1, b) = (1.2f64, 0.75f64);
    let n = docs.len() as f64;
    // Ekspansi toleran typo: istilah query yang tidak persis ada di
    // kosakata dicocokkan ke istilah berjarak edit <= 1 dengan bobot
    // 0,6 — parafrase/typo pemilik tidak boleh membuat BM25 buta.
    let vocab: Vec<&str> = df.keys().copied().collect();
    let expanded: Vec<(String, f64)> = q_terms
        .iter()
        .flat_map(|term| {
            let mut out = vec![(term.clone(), 1.0)];
            if term.chars().count() >= 4 {
                for candidate in &vocab {
                    if *candidate != term.as_str()
                        && candidate.chars().count().abs_diff(term.chars().count()) <= 1
                        && edit_distance_le1(term, candidate)
                    {
                        out.push((candidate.to_string(), 0.6));
                    }
                }
            }
            out
        })
        .collect();
    let mut scored: Vec<(FactId, f64)> = Vec::new();
    for (doc, tokens) in docs.iter().zip(doc_tokens.iter()) {
        let mut score = 0.0;
        for (term, weight) in &expanded {
            let tf = tokens.iter().filter(|t| *t == term).count() as f64;
            if tf == 0.0 {
                continue;
            }
            let dfi = *df.get(term.as_str()).unwrap_or(&0) as f64;
            let idf = ((n - dfi + 0.5) / (dfi + 0.5) + 1.0).ln();
            let denom = tf + k1 * (1.0 - b + b * tokens.len() as f64 / avg_len.max(1.0));
            score += weight * idf * tf * (k1 + 1.0) / denom;
        }
        if score > 0.0 {
            scored.push((doc.id, score));
        }
    }
    scored.sort_by(|a, b| {
        b.1.partial_cmp(&a.1)
            .unwrap_or(std::cmp::Ordering::Equal)
            .then(a.0.cmp(&b.0))
    });
    scored
}

/// True bila jarak edit Levenshtein <= 1 (sisip/hapus/ganti satu huruf).
fn edit_distance_le1(a: &str, b: &str) -> bool {
    let a: Vec<char> = a.chars().collect();
    let b: Vec<char> = b.chars().collect();
    if a.len().abs_diff(b.len()) > 1 {
        return false;
    }
    let (short, long) = if a.len() <= b.len() {
        (&a, &b)
    } else {
        (&b, &a)
    };
    let (mut i, mut j, mut edits) = (0usize, 0usize, 0usize);
    while i < short.len() && j < long.len() {
        if short[i] == long[j] {
            i += 1;
            j += 1;
        } else {
            edits += 1;
            if edits > 1 {
                return false;
            }
            if short.len() == long.len() {
                i += 1;
            }
            j += 1;
        }
    }
    edits + (long.len() - j) <= 1
}

const NGRAM_DIMS: usize = 1024;

fn ngram_vector(s: &str) -> [f64; NGRAM_DIMS] {
    let normalized: String = s
        .to_lowercase()
        .chars()
        .map(|c| if c.is_alphanumeric() { c } else { ' ' })
        .collect();
    let padded = format!(
        "  {}  ",
        normalized.split_whitespace().collect::<Vec<_>>().join(" ")
    );
    let chars: Vec<char> = padded.chars().collect();
    let mut vec = [0f64; NGRAM_DIMS];
    for n in 3..=5usize {
        if chars.len() < n {
            continue;
        }
        for window in chars.windows(n) {
            let gram: String = window.iter().collect();
            let h = fnv1a(gram.as_bytes());
            vec[(h % NGRAM_DIMS as u64) as usize] += 1.0;
        }
    }
    let norm = vec.iter().map(|x| x * x).sum::<f64>().sqrt().max(1e-9);
    for v in &mut vec {
        *v /= norm;
    }
    vec
}

fn ngram_ranking(query: &str, docs: &[&Fact]) -> Vec<(FactId, f64)> {
    // IDF per dimensi hash: ngram yang muncul di hampir semua dokumen
    // ("catatan", "bos") tidak boleh menenggelamkan ngram pembeda.
    let doc_vecs: Vec<[f64; NGRAM_DIMS]> = docs
        .iter()
        .map(|f| ngram_vector(&format!("{} {}", f.value, f.text)))
        .collect();
    let n = docs.len() as f64;
    let mut idf = [0f64; NGRAM_DIMS];
    for d in 0..NGRAM_DIMS {
        let df = doc_vecs.iter().filter(|v| v[d] > 0.0).count() as f64;
        idf[d] = ((n + 1.0) / (df + 1.0)).ln() + 0.1;
    }
    let apply_idf = |v: &[f64; NGRAM_DIMS]| -> [f64; NGRAM_DIMS] {
        let mut out = [0f64; NGRAM_DIMS];
        for d in 0..NGRAM_DIMS {
            out[d] = v[d] * idf[d];
        }
        let norm = out.iter().map(|x| x * x).sum::<f64>().sqrt().max(1e-9);
        for x in &mut out {
            *x /= norm;
        }
        out
    };
    let q = apply_idf(&ngram_vector(query));
    let mut scored: Vec<(FactId, f64)> = docs
        .iter()
        .zip(doc_vecs.iter())
        .map(|(f, dv)| {
            let d = apply_idf(dv);
            let cos: f64 = q.iter().zip(d.iter()).map(|(a, b)| a * b).sum();
            (f.id, cos)
        })
        .filter(|(_, s)| *s > 0.05)
        .collect();
    scored.sort_by(|a, b| {
        b.1.partial_cmp(&a.1)
            .unwrap_or(std::cmp::Ordering::Equal)
            .then(a.0.cmp(&b.0))
    });
    scored
}

// ---------------------------------------------------------------- Metrik

/// Recall@k: proporsi fakta relevan yang muncul di k hasil teratas.
pub fn recall_at_k(hits: &[SearchHit], relevant: &[FactId], k: usize) -> f64 {
    if relevant.is_empty() {
        return 1.0;
    }
    let found = hits
        .iter()
        .take(k)
        .filter(|h| relevant.contains(&h.fact_id))
        .count();
    found as f64 / relevant.len() as f64
}

pub fn precision_at_k(hits: &[SearchHit], relevant: &[FactId], k: usize) -> f64 {
    let taken = hits.len().min(k);
    if taken == 0 {
        return 0.0;
    }
    hits.iter()
        .take(k)
        .filter(|h| relevant.contains(&h.fact_id))
        .count() as f64
        / taken as f64
}
