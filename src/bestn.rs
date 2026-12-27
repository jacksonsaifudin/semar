//! Replan proaktif, diagnosis kegagalan, dan Best-of-N.
//!
//! Sesudah setiap subgoal — bukan hanya sesudah kegagalan —
//! sesi replan memeriksa: apakah bukti node selesai masih
//! berlaku, apakah sisa anggaran cukup untuk sisa rencana, dan
//! apakah pola kegagalan yang sama berulang (loop). Bila ada
//! masalah, replan diminta sebelum kegagalan berikutnya
//! terlanjur terjadi. Replan dibatasi keras maks 2 kali per
//! sesi; sesudah itu vonisnya menyerah jujur dengan diagnosis,
//! bukan mencoba selamanya.
//!
//! Best-of-N memilih satu rencana dari beberapa kandidat dengan
//! validator deterministik: kandidat invalid atau di luar
//! anggaran dibuang lebih dulu (skor tidak pernah membuat
//! rencana invalid jadi kompetitif), lalu dibandingkan menurut
//! cakupan predikat, jumlah node berisiko (lebih sedikit
//! menang: rencana shell/hapus 1 node tidak mengalahkan rencana
//! aman 2 node), jumlah node, total biaya, dan terakhir kunci
//! kanonik leksikografis. Label risiko hanya urutan pilihan,
//! bukan blok/izin: rencana berisiko tetap bisa menang bila
//! tidak ada alternatif aman yang setara cakupannya. Masukan sama dalam urutan apa
//! pun selalu memilih pemenang yang sama — tidak ada goyangan
//! antar rencana setara.
//!
//! Modul ini murni: tidak menjalankan aksi apa pun, hanya
//! menilai, mendiagnosis, dan memilih. Eksekusi tetap milik
//! pemanggil.

use std::cmp::Ordering;
use std::collections::{BTreeMap, BTreeSet};

use crate::dag::{
    NodeVerdict, Observation, PlanDag, PredicateOutcome, ValidatedPlan, ValidationError,
};

/// Batas keras replan per sesi.
pub const MAX_REPLANS: u32 = 2;

/// Diagnosis satu kegagalan. Satu kejadian bisa punya beberapa
/// sebab; `diagnose` mengembalikan semuanya terurut prioritas
/// supaya sebab anggaran tidak menutupi ketidakcocokan predikat.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Diagnosis {
    /// Pola kegagalan identik berulang tanpa kemajuan.
    LoopDetected { signature: String, count: usize },
    /// Klaim sukses gugur pada read-back (false success).
    PredicateMismatch {
        node: String,
        failures: Vec<PredicateOutcome>,
    },
    /// Node dicoba padahal prasyaratnya belum selesai.
    PrerequisiteMissing { node: String, missing: Vec<String> },
    /// Bukti node selesai yang lama kini gugur.
    Invalidated { nodes: Vec<String> },
    /// Read-back terlalu tua untuk menilai.
    StaleObservation { node: String },
    /// Sisa anggaran tidak cukup untuk sisa rencana.
    BudgetExhausted {
        spent: u64,
        budget: u64,
        remaining_cost: u64,
    },
    /// Node tidak dikenal rencana.
    UnknownNode { node: String },
    /// Pelaksana mengaku gagal dan tidak ada sebab teknis lain:
    /// kegagalan jujur, bukan false success.
    HonestFailure { node: String },
}

impl Diagnosis {
    /// Nama kelas kegagalan yang stabil, untuk tanda tangan loop.
    pub fn class_name(&self) -> &'static str {
        match self {
            Diagnosis::LoopDetected { .. } => "loop",
            Diagnosis::PredicateMismatch { .. } => "predikat-tidak-cocok",
            Diagnosis::PrerequisiteMissing { .. } => "prasyarat-hilang",
            Diagnosis::Invalidated { .. } => "bukti-gugur",
            Diagnosis::StaleObservation { .. } => "read-back-basi",
            Diagnosis::BudgetExhausted { .. } => "anggaran-habis",
            Diagnosis::UnknownNode { .. } => "node-asing",
            Diagnosis::HonestFailure { .. } => "gagal-jujur",
        }
    }

    pub fn describe(&self) -> String {
        match self {
            Diagnosis::LoopDetected { signature, count } => {
                format!("loop terdeteksi: {signature} berulang {count} kali")
            }
            Diagnosis::PredicateMismatch { node, failures } => {
                let detail: Vec<String> = failures
                    .iter()
                    .map(|f| format!("{} ({})", f.predicate.canonical(), f.reason))
                    .collect();
                format!("false success pada {node}: {}", detail.join("; "))
            }
            Diagnosis::PrerequisiteMissing { node, missing } => {
                format!("prasyarat {node} belum selesai: {}", missing.join(", "))
            }
            Diagnosis::Invalidated { nodes } => {
                format!("bukti gugur untuk: {}", nodes.join(", "))
            }
            Diagnosis::StaleObservation { node } => {
                format!("read-back {node} basi, belum bisa dinilai")
            }
            Diagnosis::BudgetExhausted {
                spent,
                budget,
                remaining_cost,
            } => format!(
                "anggaran tidak cukup: terpakai {spent} dari {budget}, sisa rencana butuh {remaining_cost}"
            ),
            Diagnosis::UnknownNode { node } => format!("node {node} tidak dikenal"),
            Diagnosis::HonestFailure { node } => {
                format!("node {node} gagal dan pelaksana mengakuinya")
            }
        }
    }
}

/// Sidik jari deterministik keadaan teramati (FNV-1a 64-bit atas
/// pasangan kunci=nilai terurut). Keadaan berubah berarti sidik
/// berubah, sehingga retry sesudah perubahan nyata tidak
/// dituduh loop.
pub fn state_fingerprint(values: &BTreeMap<String, String>) -> u64 {
    let mut hash: u64 = 0xcbf2_9ce4_8422_2325;
    let mut mix = |bytes: &[u8]| {
        for &b in bytes {
            hash ^= u64::from(b);
            hash = hash.wrapping_mul(0x0000_0100_0000_01b3);
        }
    };
    // Berawalan panjang: pasangan ("a=b","c") dan ("a","b=c")
    // tidak boleh bersidik sama.
    for (k, v) in values {
        mix(&(k.len() as u64).to_le_bytes());
        mix(k.as_bytes());
        mix(&(v.len() as u64).to_le_bytes());
        mix(v.as_bytes());
    }
    hash
}

/// Tanda tangan satu kejadian kegagalan untuk detektor loop.
/// Mencakup aksi, target, kelas kegagalan, dan sidik keadaan:
/// kegagalan sama pada keadaan yang sudah berubah bukan loop.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord)]
pub struct EventSignature {
    pub action: String,
    pub target: String,
    pub failure_class: String,
    pub state_fingerprint: u64,
}

impl EventSignature {
    pub fn new(
        action: impl Into<String>,
        target: impl Into<String>,
        failure_class: impl Into<String>,
        state_fingerprint: u64,
    ) -> Self {
        EventSignature {
            action: action.into(),
            target: target.into(),
            failure_class: failure_class.into(),
            state_fingerprint,
        }
    }

    pub fn label(&self) -> String {
        format!(
            "{}@{}:{}#{:016x}",
            self.action, self.target, self.failure_class, self.state_fingerprint
        )
    }
}

/// Laporan loop yang terdeteksi.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LoopReport {
    pub signature: String,
    pub count: usize,
    /// true bila polanya bolak-balik dua tanda tangan (A-B-A-B).
    pub alternating: bool,
}

/// Detektor loop berjendela geser.
///
/// - Tanda tangan identik muncul >= ambang dalam jendela
///   terakhir tanpa kemajuan di antaranya = loop.
/// - Pola bolak-balik A-B-A-B-A-B dalam jendela = loop juga,
///   walau masing-masing belum mencapai ambang sendiri.
/// - Kemajuan nyata (`progressed = true`) mengosongkan riwayat:
///   retry yang menghasilkan kemajuan bukan loop.
/// - Riwayat lama di luar jendela tidak dihitung, jadi retry
///   sah yang tersebar jauh tidak jadi positif palsu.
#[derive(Debug, Clone)]
pub struct LoopDetector {
    window: usize,
    threshold: usize,
    history: Vec<EventSignature>,
}

impl Default for LoopDetector {
    fn default() -> Self {
        LoopDetector::new(8, 3)
    }
}

impl LoopDetector {
    pub fn new(window: usize, threshold: usize) -> Self {
        // Jendela dibatasi keras: riwayat tidak tumbuh tanpa batas
        // berapa pun angka yang diminta pemanggil.
        let window = window.clamp(2, 1024);
        LoopDetector {
            window,
            threshold: threshold.clamp(2, window),
            history: Vec::new(),
        }
    }

    pub fn history_len(&self) -> usize {
        self.history.len()
    }

    pub fn reset(&mut self) {
        self.history.clear();
    }

    /// Catat satu kejadian. `progressed` menandai ada subgoal
    /// yang benar-benar maju sejak kejadian sebelumnya.
    pub fn record(&mut self, signature: EventSignature, progressed: bool) -> Option<LoopReport> {
        if progressed {
            self.history.clear();
        }
        self.history.push(signature.clone());
        if self.history.len() > self.window {
            let excess = self.history.len() - self.window;
            self.history.drain(..excess);
        }

        let count = self.history.iter().filter(|s| *s == &signature).count();
        if count >= self.threshold {
            return Some(LoopReport {
                signature: signature.label(),
                count,
                alternating: false,
            });
        }

        // Pola bolak-balik: enam kejadian terakhir A-B-A-B-A-B.
        let h = &self.history;
        if h.len() >= 6 {
            let tail = &h[h.len() - 6..];
            let a = &tail[0];
            let b = &tail[1];
            if a != b && tail[2] == *a && tail[3] == *b && tail[4] == *a && tail[5] == *b {
                return Some(LoopReport {
                    signature: format!("{} <-> {}", a.label(), b.label()),
                    count: 6,
                    alternating: true,
                });
            }
        }
        None
    }
}

/// Diagnosis kegagalan satu node: semua sebab yang ditemukan,
/// terurut prioritas (loop, predikat, prasyarat, basi, anggaran).
/// Anggaran sengaja terakhir supaya tidak menutupi sebab teknis.
#[allow(clippy::too_many_arguments)]
pub fn diagnose(
    plan: &ValidatedPlan,
    node_id: &str,
    claimed_success: bool,
    completed: &BTreeSet<String>,
    observation: &Observation,
    min_version: u64,
    spent: u64,
    loop_report: Option<&LoopReport>,
) -> Vec<Diagnosis> {
    let mut out: Vec<Diagnosis> = Vec::new();

    if let Some(report) = loop_report {
        out.push(Diagnosis::LoopDetected {
            signature: report.signature.clone(),
            count: report.count,
        });
    }

    let node = match plan.node(node_id) {
        Some(n) => n,
        None => {
            out.push(Diagnosis::UnknownNode {
                node: node_id.to_string(),
            });
            return out;
        }
    };

    match plan.verify_readback(node_id, claimed_success, observation, min_version) {
        NodeVerdict::FalseSuccess { failures, .. } => {
            out.push(Diagnosis::PredicateMismatch {
                node: node_id.to_string(),
                failures,
            });
        }
        NodeVerdict::StaleObservation { .. } => {
            out.push(Diagnosis::StaleObservation {
                node: node_id.to_string(),
            });
        }
        _ => {}
    }

    let missing: Vec<String> = node
        .prereqs
        .iter()
        .filter(|p| !completed.contains(*p))
        .cloned()
        .collect();
    if !missing.is_empty() {
        out.push(Diagnosis::PrerequisiteMissing {
            node: node_id.to_string(),
            missing,
        });
    }

    let remaining_cost = plan.remaining_cost(completed);
    if spent.saturating_add(remaining_cost) > plan.budget() {
        out.push(Diagnosis::BudgetExhausted {
            spent,
            budget: plan.budget(),
            remaining_cost,
        });
    }

    out
}

/// Keputusan sesi replan sesudah satu subgoal dinilai.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ReplanDecision {
    /// Semua node selesai dan buktinya masih berlaku.
    Done,
    /// Lanjut rencana sekarang; tidak ada masalah terdeteksi.
    Continue,
    /// Minta rencana baru sekarang (proaktif atau sesudah gagal).
    /// `attempt` adalah nomor replan yang akan dipakai, 1..=2.
    Replan {
        attempt: u32,
        diagnoses: Vec<Diagnosis>,
    },
    /// Batas replan habis; berhenti jujur dengan diagnosis.
    GiveUp { diagnoses: Vec<Diagnosis> },
}

/// Sesi replan satu tugas: menghitung replan terpakai (maks 2)
/// dan memegang detektor loop antar subgoal.
#[derive(Debug, Clone)]
pub struct ReplanSession {
    replans_used: u32,
    detector: LoopDetector,
    /// Versi observasi minimum yang dianggap segar. 0 = pemanggil
    /// belum menyatakan syarat kesegaran, jadi tidak ada bacaan
    /// yang divonis basi dari jalur lama ini.
    min_version: u64,
}

impl Default for ReplanSession {
    fn default() -> Self {
        ReplanSession::new()
    }
}

impl ReplanSession {
    pub fn new() -> Self {
        ReplanSession {
            replans_used: 0,
            detector: LoopDetector::default(),
            min_version: 0,
        }
    }

    pub fn with_detector(detector: LoopDetector) -> Self {
        ReplanSession {
            replans_used: 0,
            detector,
            min_version: 0,
        }
    }

    /// Sesi dengan syarat kesegaran observasi: bacaan di bawah
    /// `min_version` divonis basi pada `after_subgoal`.
    pub fn with_min_version(mut self, min_version: u64) -> Self {
        self.min_version = min_version;
        self
    }

    pub fn set_min_version(&mut self, min_version: u64) {
        self.min_version = min_version;
    }

    pub fn min_version(&self) -> u64 {
        self.min_version
    }

    pub fn replans_used(&self) -> u32 {
        self.replans_used
    }

    pub fn replans_left(&self) -> u32 {
        MAX_REPLANS.saturating_sub(self.replans_used)
    }

    fn decide(&mut self, diagnoses: Vec<Diagnosis>) -> ReplanDecision {
        if diagnoses.is_empty() {
            return ReplanDecision::Continue;
        }
        if self.replans_used >= MAX_REPLANS {
            return ReplanDecision::GiveUp { diagnoses };
        }
        self.replans_used += 1;
        ReplanDecision::Replan {
            attempt: self.replans_used,
            diagnoses,
        }
    }

    /// Pemeriksaan proaktif sesudah setiap subgoal, termasuk
    /// yang sukses: bukti lama gugur atau sisa anggaran tidak
    /// cukup berarti replan diminta SEBELUM kegagalan berikutnya.
    /// Kesegaran dinilai terhadap `min_version` sesi (lihat
    /// `with_min_version`/`set_min_version`); pemanggil yang
    /// punya versi minimum per panggilan memakai
    /// `after_subgoal_fresh`.
    pub fn after_subgoal(
        &mut self,
        plan: &ValidatedPlan,
        completed: &BTreeSet<String>,
        observation: &Observation,
        spent: u64,
    ) -> ReplanDecision {
        let min_version = self.min_version;
        self.after_subgoal_fresh(plan, completed, observation, spent, min_version)
    }

    /// Seperti `after_subgoal`, dengan versi observasi minimum
    /// eksplisit per panggilan. Observasi basi
    /// (`observation.version < min_version`) tidak membuktikan
    /// bukti node selesai masih berlaku: vonisnya
    /// `Diagnosis::StaleObservation` per node selesai yang
    /// belum terbukti (dari `invalidated_fresh`), bukan
    /// `Done`/`Continue` dan bukan pula bukti-gugur karangan.
    pub fn after_subgoal_fresh(
        &mut self,
        plan: &ValidatedPlan,
        completed: &BTreeSet<String>,
        observation: &Observation,
        spent: u64,
        min_version: u64,
    ) -> ReplanDecision {
        let mut diagnoses: Vec<Diagnosis> = Vec::new();

        if observation.version < min_version {
            for node in plan.invalidated_fresh(completed, observation, min_version) {
                diagnoses.push(Diagnosis::StaleObservation { node });
            }
        } else {
            let invalidated = plan.invalidated_fresh(completed, observation, min_version);
            if !invalidated.is_empty() {
                diagnoses.push(Diagnosis::Invalidated {
                    nodes: invalidated.into_iter().collect(),
                });
            }
        }

        if diagnoses.is_empty() && plan.is_complete(completed) {
            // Selesai dan bukti masih berlaku: anggaran yang
            // terlewat dicatat di tempat lain, bukan alasan replan
            // untuk rencana yang sudah tuntas.
            return ReplanDecision::Done;
        }
        let remaining_cost = plan.remaining_cost(completed);
        if spent.saturating_add(remaining_cost) > plan.budget() {
            diagnoses.push(Diagnosis::BudgetExhausted {
                spent,
                budget: plan.budget(),
                remaining_cost,
            });
        }
        self.decide(diagnoses)
    }

    /// Penilaian sesudah satu node gagal atau klaimnya gugur:
    /// diagnosis lengkap + detektor loop, lalu keputusan replan
    /// berbatas. `progressed` = ada subgoal lain yang maju
    /// sejak kegagalan sebelumnya.
    #[allow(clippy::too_many_arguments)]
    pub fn on_failure(
        &mut self,
        plan: &ValidatedPlan,
        node_id: &str,
        claimed_success: bool,
        completed: &BTreeSet<String>,
        observation: &Observation,
        min_version: u64,
        spent: u64,
        progressed: bool,
    ) -> ReplanDecision {
        // Kelas kegagalan untuk tanda tangan diambil dari vonis
        // read-back; diagnosis penuh menyusul di bawah.
        let failure_class =
            match plan.verify_readback(node_id, claimed_success, observation, min_version) {
                NodeVerdict::FalseSuccess { .. } => "predikat-tidak-cocok",
                NodeVerdict::StaleObservation { .. } => "read-back-basi",
                NodeVerdict::HonestFailure { .. } => "gagal-jujur",
                NodeVerdict::UnknownNode { .. } => "node-asing",
                NodeVerdict::Verified { .. } => "terverifikasi",
            };
        let action = plan
            .node(node_id)
            .map(|n| n.action.clone())
            .unwrap_or_default();
        let signature = EventSignature::new(
            action,
            node_id,
            failure_class,
            state_fingerprint(&observation.values),
        );
        let loop_report = self.detector.record(signature, progressed);

        let diagnoses = diagnose(
            plan,
            node_id,
            claimed_success,
            completed,
            observation,
            min_version,
            spent,
            loop_report.as_ref(),
        );
        // Kegagalan tanpa diagnosis teknis tetap kegagalan, tetapi
        // dilabeli jujur: bukan false success karangan. Vonis
        // terverifikasi tanpa masalah lain berarti tidak ada yang
        // perlu di-replan.
        let diagnoses = if diagnoses.is_empty() {
            if failure_class == "terverifikasi" {
                return ReplanDecision::Continue;
            }
            vec![Diagnosis::HonestFailure {
                node: node_id.to_string(),
            }]
        } else {
            diagnoses
        };
        self.decide(diagnoses)
    }
}

/// Satu kandidat rencana Best-of-N.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Candidate {
    pub name: String,
    pub plan: PlanDag,
}

impl Candidate {
    pub fn new(name: impl Into<String>, plan: PlanDag) -> Self {
        Candidate {
            name: name.into(),
            plan,
        }
    }
}

/// Skor deterministik satu kandidat. Kandidat invalid tetap
/// diskor untuk laporan, tetapi tidak pernah bisa menang.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CandidateScore {
    pub name: String,
    pub valid: bool,
    pub errors: Vec<ValidationError>,
    pub coverage_covered: usize,
    pub coverage_total: usize,
    /// Node berlabel berisiko (label eksplisit atau teks langkah
    /// shell/hapus/format/rm dsb). Lebih sedikit lebih baik,
    /// dinilai sebelum jumlah node dan biaya.
    pub risky_nodes: usize,
    pub node_count: usize,
    pub total_cost: Option<u64>,
    pub canonical_key: String,
}

pub fn score_candidate(candidate: &Candidate) -> CandidateScore {
    let (covered, total) = candidate.plan.predicate_coverage();
    let (valid, errors) = match candidate.plan.validate() {
        Ok(_) => (true, Vec::new()),
        Err(e) => (false, e),
    };
    CandidateScore {
        name: candidate.name.clone(),
        valid,
        errors,
        coverage_covered: covered,
        coverage_total: total,
        risky_nodes: candidate.plan.nodes.iter().filter(|n| n.is_risky()).count(),
        node_count: candidate.plan.nodes.len(),
        total_cost: candidate.plan.total_cost(),
        canonical_key: candidate.plan.canonical_key(),
    }
}

/// Urutan pemenang di antara kandidat valid:
/// cakupan predikat lebih besar, node berisiko lebih sedikit,
/// node lebih sedikit, biaya lebih kecil, kunci kanonik lebih
/// kecil, nama lebih kecil. Risiko dinilai SEBELUM jumlah node
/// dan biaya: rencana shell/hapus 1 node yang murah tidak
/// mengalahkan rencana aman 2 node.
/// Mengembalikan `Ordering::Less` bila `a` lebih baik dari `b`.
fn compare_scores(a: &CandidateScore, b: &CandidateScore) -> Ordering {
    // Bandingkan pecahan cakupan tanpa float: a.cov/a.tot vs
    // b.cov/b.tot lewat perkalian silang.
    let left = (a.coverage_covered as u128) * (b.coverage_total.max(1) as u128);
    let right = (b.coverage_covered as u128) * (a.coverage_total.max(1) as u128);
    right
        .cmp(&left) // cakupan lebih besar menang
        .then_with(|| a.risky_nodes.cmp(&b.risky_nodes))
        .then_with(|| a.node_count.cmp(&b.node_count))
        .then_with(|| {
            a.total_cost
                .unwrap_or(u64::MAX)
                .cmp(&b.total_cost.unwrap_or(u64::MAX))
        })
        .then_with(|| a.canonical_key.cmp(&b.canonical_key))
        .then_with(|| a.name.cmp(&b.name))
}

/// Hasil pemilihan Best-of-N beserta peringkat lengkapnya.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct BestChoice {
    /// Indeks pemenang pada daftar kandidat masukan.
    pub index: usize,
    pub name: String,
    pub score: CandidateScore,
    /// Semua kandidat terurut dari terbaik; invalid di belakang.
    pub ranking: Vec<CandidateScore>,
}

/// Pilih rencana terbaik dari N kandidat. Kandidat invalid atau
/// di luar anggaran dibuang dari persaingan; bila tidak ada
/// yang valid, hasilnya `None` — bukan rencana invalid terbaik.
pub fn choose_best(candidates: &[Candidate]) -> Option<BestChoice> {
    let scored: Vec<(usize, CandidateScore)> = candidates
        .iter()
        .enumerate()
        .map(|(i, c)| (i, score_candidate(c)))
        .collect();

    let mut ranking: Vec<CandidateScore> = scored.iter().map(|(_, s)| s.clone()).collect();
    ranking.sort_by(|a, b| match (a.valid, b.valid) {
        (true, false) => Ordering::Less,
        (false, true) => Ordering::Greater,
        _ => compare_scores(a, b),
    });

    let (index, score) = scored
        .into_iter()
        .filter(|(_, s)| s.valid)
        .min_by(|(_, a), (_, b)| compare_scores(a, b))?;

    Some(BestChoice {
        index,
        name: score.name.clone(),
        score,
        ranking,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::dag::{Node, Predicate};

    fn plan_simple() -> ValidatedPlan {
        PlanDag::new(
            vec![
                Node::new("a", "buka", 3).predicate(Predicate::Equals {
                    key: "k-a".to_string(),
                    value: "ok".to_string(),
                }),
                Node::new("b", "simpan", 3)
                    .prereq("a")
                    .predicate(Predicate::Equals {
                        key: "k-b".to_string(),
                        value: "ok".to_string(),
                    }),
            ],
            10,
        )
        .validate()
        .unwrap()
    }

    #[test]
    fn replan_maks_dua_kali_lalu_menyerah() {
        let plan = plan_simple();
        let mut session = ReplanSession::new();
        let completed = BTreeSet::new();
        let obs = Observation::empty(1);
        for attempt in 1..=2 {
            match session.on_failure(&plan, "a", true, &completed, &obs, 1, 0, false) {
                ReplanDecision::Replan { attempt: got, .. } => {
                    assert_eq!(got, attempt)
                }
                other => panic!("diharapkan Replan, dapat {other:?}"),
            }
        }
        let decision = session.on_failure(&plan, "a", true, &completed, &obs, 1, 0, false);
        assert!(matches!(decision, ReplanDecision::GiveUp { .. }));
        assert_eq!(session.replans_used(), MAX_REPLANS);
    }

    #[test]
    fn proaktif_anggaran_kurang_meminta_replan_sebelum_gagal() {
        let plan = plan_simple();
        let mut session = ReplanSession::new();
        let completed: BTreeSet<String> = ["a".to_string()].into_iter().collect();
        let mut values = BTreeMap::new();
        values.insert("k-a".to_string(), "ok".to_string());
        // Terpakai 8, sisa node b butuh 3, anggaran 10: kurang.
        let decision = session.after_subgoal(&plan, &completed, &Observation::new(values, 1), 8);
        match decision {
            ReplanDecision::Replan { diagnoses, .. } => {
                assert!(diagnoses
                    .iter()
                    .any(|d| matches!(d, Diagnosis::BudgetExhausted { .. })));
            }
            other => panic!("diharapkan Replan proaktif, dapat {other:?}"),
        }
    }

    #[test]
    fn loop_terdeteksi_dan_kemajuan_mereset() {
        let mut detector = LoopDetector::default();
        let sig = EventSignature::new("klik", "tombol", "predikat-tidak-cocok", 42);
        assert!(detector.record(sig.clone(), false).is_none());
        assert!(detector.record(sig.clone(), false).is_none());
        assert!(detector.record(sig.clone(), false).is_some());
        // Kemajuan nyata mengosongkan riwayat.
        assert!(detector.record(sig.clone(), true).is_none());
        assert!(detector.record(sig, false).is_none());
    }

    #[test]
    fn best_of_n_membuang_invalid_dan_deterministik() {
        let valid = Candidate::new("valid", plan_simple().plan().clone());
        let invalid = Candidate::new(
            "invalid",
            PlanDag::new(vec![Node::new("x", "tanpa-predikat", 1)], 10),
        );
        let choice = choose_best(&[invalid.clone(), valid.clone()]).unwrap();
        assert_eq!(choice.name, "valid");
        let choice2 = choose_best(&[valid, invalid]).unwrap();
        assert_eq!(choice2.name, "valid");
        assert!(choose_best(&[]).is_none());
    }

    #[test]
    fn sidik_keadaan_berubah_bila_nilai_berubah() {
        let mut a = BTreeMap::new();
        a.insert("k".to_string(), "1".to_string());
        let mut b = BTreeMap::new();
        b.insert("k".to_string(), "2".to_string());
        assert_ne!(state_fingerprint(&a), state_fingerprint(&b));
        assert_eq!(state_fingerprint(&a), state_fingerprint(&a.clone()));
    }
}
