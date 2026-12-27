//! DAG rencana terverifikasi (gaya VeriMAP).
//!
//! Rencana bukan daftar langkah lepas: setiap node menyatakan
//! prasyaratnya, biayanya, dan predikat verifikasi yang harus
//! terbukti dari keadaan yang dibaca ulang (read-back) sesudah
//! node mengaku selesai. Klaim sukses yang predikatnya gagal pada
//! read-back adalah *false success*: dilaporkan apa adanya dan
//! tidak pernah dihitung selesai.
//!
//! Semua fungsi di sini murni dan deterministik: masukan sama
//! selalu menghasilkan keluaran sama, urutan selalu terurut
//! (BTreeMap/BTreeSet), tanpa dependensi luar.
//!
//! Semantik yang disengaja:
//! - Rencana kosong tidak valid. Rencana tanpa subgoal
//!   terverifikasi adalah risiko false-success; bila tujuan
//!   sudah terbukti tercapai, pemanggil tidak perlu rencana.
//! - Node tanpa predikat verifikasi tidak valid. Node yang
//!   tidak bisa dibuktikan tidak boleh diklaim selesai.
//! - Read-back basi (versi keadaan lebih tua dari versi minimum
//!   yang diminta) tidak membuktikan apa-apa: vonisnya basi,
//!   bukan terverifikasi dan bukan pula false-success.
//! - Prasyarat yang dulu terverifikasi bisa terinvalidasi
//!   belakangan; `invalidated` menandai node itu beserta semua
//!   keturunannya yang sudah terlanjur selesai.
//! - Daftar tujuan (`goals`) kosong berarti semua node relevan.
//!   Bila tujuan dinyatakan, node yang bukan leluhur tujuan
//!   mana pun adalah yatim (orphan) dan tidak valid.

use std::collections::{BTreeMap, BTreeSet, VecDeque};
use std::fmt;

/// Batas keras jumlah node per rencana (perlindungan sumber daya).
pub const MAX_NODES: usize = 100_000;

/// Predikat verifikasi satu node, dievaluasi terhadap keadaan
/// hasil read-back. Berupa enum (bukan closure) supaya bisa
/// dibandingkan, diurutkan kanonik, dan didiagnosis.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord)]
pub enum Predicate {
    /// Kunci ada pada keadaan teramati.
    Exists { key: String },
    /// Kunci tidak ada pada keadaan teramati.
    Absent { key: String },
    /// Nilai kunci persis sama.
    Equals { key: String, value: String },
    /// Nilai kunci ada dan berbeda.
    NotEquals { key: String, value: String },
    /// Nilai kunci numerik dan >= ambang.
    NumericAtLeast { key: String, threshold: i64 },
    /// Nilai kunci numerik dan <= ambang.
    NumericAtMost { key: String, threshold: i64 },
    /// Nilai kunci mengandung potongan teks.
    TextContains { key: String, needle: String },
}

impl Predicate {
    pub fn key(&self) -> &str {
        match self {
            Predicate::Exists { key }
            | Predicate::Absent { key }
            | Predicate::Equals { key, .. }
            | Predicate::NotEquals { key, .. }
            | Predicate::NumericAtLeast { key, .. }
            | Predicate::NumericAtMost { key, .. }
            | Predicate::TextContains { key, .. } => key,
        }
    }

    /// Bentuk kanonik satu baris untuk perbandingan deterministik.
    /// Setiap field berawalan panjang byte: pemisah di dalam isi
    /// (mis. kunci "a=b" vs nilai "b=c") tidak bisa membuat dua
    /// predikat berbeda berkunci kanonik sama.
    pub fn canonical(&self) -> String {
        fn enc(text: &str) -> String {
            format!("{}:{}", text.len(), text)
        }
        match self {
            Predicate::Exists { key } => format!("exists:{}", enc(key)),
            Predicate::Absent { key } => format!("absent:{}", enc(key)),
            Predicate::Equals { key, value } => {
                format!("eq:{}={}", enc(key), enc(value))
            }
            Predicate::NotEquals { key, value } => {
                format!("ne:{}!={}", enc(key), enc(value))
            }
            Predicate::NumericAtLeast { key, threshold } => {
                format!("ge:{}>={threshold}", enc(key))
            }
            Predicate::NumericAtMost { key, threshold } => {
                format!("le:{}<={threshold}", enc(key))
            }
            Predicate::TextContains { key, needle } => {
                format!("contains:{}~{}", enc(key), enc(needle))
            }
        }
    }

    /// Evaluasi terhadap keadaan teramati. Kunci hilang, nilai
    /// bukan numerik, atau tipe tidak cocok selalu berarti
    /// TIDAK terverifikasi, tidak pernah sukses diam-diam.
    pub fn evaluate(&self, observed: &BTreeMap<String, String>) -> PredicateOutcome {
        let found = observed.get(self.key()).cloned();
        let (passed, reason) = match self {
            Predicate::Exists { .. } => match &found {
                Some(_) => (true, "kunci ada".to_string()),
                None => (false, "kunci tidak ditemukan pada read-back".to_string()),
            },
            Predicate::Absent { .. } => match &found {
                None => (true, "kunci memang tidak ada".to_string()),
                Some(v) => (false, format!("kunci masih ada dengan nilai {v:?}")),
            },
            Predicate::Equals { value, .. } => match &found {
                Some(v) if v == value => (true, "nilai persis sama".to_string()),
                Some(v) => (false, format!("nilai {v:?}, diharapkan {value:?}")),
                None => (false, "kunci tidak ditemukan pada read-back".to_string()),
            },
            Predicate::NotEquals { value, .. } => match &found {
                Some(v) if v != value => (true, "nilai sudah berubah".to_string()),
                Some(_) => (false, format!("nilai masih {value:?}")),
                None => (false, "kunci tidak ditemukan pada read-back".to_string()),
            },
            Predicate::NumericAtLeast { threshold, .. } => {
                numeric_check(&found, |n| n >= *threshold, &format!(">= {threshold}"))
            }
            Predicate::NumericAtMost { threshold, .. } => {
                numeric_check(&found, |n| n <= *threshold, &format!("<= {threshold}"))
            }
            Predicate::TextContains { needle, .. } => match &found {
                Some(v) if v.contains(needle.as_str()) => {
                    (true, "potongan teks ditemukan".to_string())
                }
                Some(v) => (false, format!("{v:?} tidak mengandung {needle:?}")),
                None => (false, "kunci tidak ditemukan pada read-back".to_string()),
            },
        };
        PredicateOutcome {
            predicate: self.clone(),
            passed,
            observed: found,
            reason,
        }
    }
}

fn numeric_check(found: &Option<String>, ok: impl Fn(i64) -> bool, want: &str) -> (bool, String) {
    match found {
        None => (false, "kunci tidak ditemukan pada read-back".to_string()),
        Some(v) => match v.trim().parse::<i64>() {
            Ok(n) if ok(n) => (true, format!("nilai numerik {n} memenuhi {want}")),
            Ok(n) => (false, format!("nilai numerik {n}, diharapkan {want}")),
            Err(_) => (false, format!("nilai {v:?} bukan numerik")),
        },
    }
}

/// Hasil evaluasi satu predikat pada satu read-back.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PredicateOutcome {
    pub predicate: Predicate,
    pub passed: bool,
    pub observed: Option<String>,
    pub reason: String,
}

/// Satu node rencana: aksi, prasyarat, biaya, predikat bukti,
/// dan label risiko. `risky` hanya label penilaian Best-of-N
/// (rencana berisiko kalah dari rencana aman), bukan izin/blok:
/// node berisiko tetap valid dan tetap bisa menang bila tidak
/// ada alternatif aman.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Node {
    pub id: String,
    pub action: String,
    pub prereqs: Vec<String>,
    pub cost: u64,
    pub predicates: Vec<Predicate>,
    pub risky: bool,
}

/// Apakah teks langkah tampak berisiko (shell/hapus/format/rm
/// dan sejenisnya)? Pencocokan per token utuh (huruf kecil),
/// bukan substring: "informasi" tidak kena kata "format", dan
/// "shellfish" tidak kena "shell". Dipakai penandaan otomatis
/// saat node dibangun dan saat kandidat diskor, supaya label
/// tidak bisa hilang hanya karena builder lupa menandainya.
pub fn action_looks_risky(action: &str) -> bool {
    const RISKY_TOKENS: &[&str] = &[
        "shell",
        "powershell",
        "cmd",
        "bash",
        "zsh",
        "terminal",
        "rm",
        "rmdir",
        "del",
        "erase",
        "unlink",
        "shred",
        "wipe",
        "hapus",
        "menghapus",
        "dihapus",
        "delete",
        "remove",
        "format",
        "mkfs",
        "diskpart",
        "fdisk",
        "truncate",
        "drop",
        "kill",
        "taskkill",
        "shutdown",
        "restart",
        "registry",
        "regedit",
        "kosongkan",
        "bersihkan",
    ];
    let lower = action.to_ascii_lowercase();
    // Frasa dua kata yang token tunggalnya terlalu umum.
    if lower.contains("command prompt") || lower.contains("jalankan perintah") {
        return true;
    }
    lower
        .split(|c: char| !c.is_ascii_alphanumeric() && c != '_')
        .any(|token| RISKY_TOKENS.contains(&token))
}

impl Node {
    pub fn new(id: impl Into<String>, action: impl Into<String>, cost: u64) -> Self {
        let action = action.into();
        // Penandaan otomatis dari teks langkah: langkah
        // shell/hapus/format/rm lahir berlabel berisiko tanpa
        // menunggu builder mengingatnya. Builder `risky(...)`
        // sesudahnya tetap bisa menimpa label ini secara
        // eksplisit, tetapi skor kandidat memeriksa teksnya
        // lagi (lihat bestn::score_candidate).
        let risky = action_looks_risky(&action);
        Node {
            id: id.into(),
            action,
            prereqs: Vec::new(),
            cost,
            predicates: Vec::new(),
            risky,
        }
    }

    /// Tetapkan label risiko secara eksplisit (builder).
    pub fn risky(mut self, risky: bool) -> Self {
        self.risky = risky;
        self
    }

    /// Label risiko efektif: label eksplisit ATAU teks langkah
    /// yang tampak berisiko. Teks diperiksa ulang supaya node
    /// yang aksinya diubah sesudah dibangun tidak lolos label.
    pub fn is_risky(&self) -> bool {
        self.risky || action_looks_risky(&self.action)
    }

    pub fn prereq(mut self, prereq: impl Into<String>) -> Self {
        self.prereqs.push(prereq.into());
        self
    }

    pub fn prereqs<I, S>(mut self, prereqs: I) -> Self
    where
        I: IntoIterator<Item = S>,
        S: Into<String>,
    {
        self.prereqs.extend(prereqs.into_iter().map(Into::into));
        self
    }

    pub fn predicate(mut self, predicate: Predicate) -> Self {
        self.predicates.push(predicate);
        self
    }

    pub fn predicates<I>(mut self, predicates: I) -> Self
    where
        I: IntoIterator<Item = Predicate>,
    {
        self.predicates.extend(predicates);
        self
    }
}

/// Rencana DAG mentah sebelum validasi.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PlanDag {
    pub nodes: Vec<Node>,
    pub budget: u64,
    /// Node tujuan akhir. Kosong = semua node relevan.
    pub goals: Vec<String>,
}

impl PlanDag {
    pub fn new(nodes: Vec<Node>, budget: u64) -> Self {
        PlanDag {
            nodes,
            budget,
            goals: Vec::new(),
        }
    }

    pub fn with_goals(mut self, goals: Vec<String>) -> Self {
        self.goals = goals;
        self
    }

    pub fn node(&self, id: &str) -> Option<&Node> {
        self.nodes.iter().find(|n| n.id == id)
    }

    /// Total biaya dengan aritmetika checked; `None` bila overflow.
    pub fn total_cost(&self) -> Option<u64> {
        self.nodes
            .iter()
            .try_fold(0u64, |acc, n| acc.checked_add(n.cost))
    }

    /// (node berpredikat, total node). Rencana valid selalu penuh.
    pub fn predicate_coverage(&self) -> (usize, usize) {
        let covered = self
            .nodes
            .iter()
            .filter(|n| !n.predicates.is_empty())
            .count();
        (covered, self.nodes.len())
    }

    /// Serialisasi kanonik: node terurut id, prasyarat dan
    /// predikat terurut. Dua rencana setara struktural selalu
    /// menghasilkan kunci sama; dipakai tie-break Best-of-N.
    pub fn canonical_key(&self) -> String {
        let mut nodes: Vec<&Node> = self.nodes.iter().collect();
        nodes.sort_by(|a, b| a.id.cmp(&b.id).then(a.action.cmp(&b.action)));
        // Berawalan panjang di semua field: id/aksi/prasyarat yang
        // memuat pemisah tidak bisa menabrak rencana lain.
        fn enc(text: &str) -> String {
            format!("{}:{}", text.len(), text)
        }
        let mut out = String::new();
        for n in nodes {
            let mut prereqs = n.prereqs.clone();
            prereqs.sort();
            let mut preds: Vec<String> = n.predicates.iter().map(|p| p.canonical()).collect();
            preds.sort();
            out.push_str(&format!(
                "{}|{}|{}|{}|{}|{}\n",
                enc(&n.id),
                enc(&n.action),
                n.cost,
                if n.is_risky() { "berisiko" } else { "aman" },
                prereqs.iter().map(|p| enc(p)).collect::<Vec<_>>().join(","),
                preds.iter().map(|p| enc(p)).collect::<Vec<_>>().join(",")
            ));
        }
        let mut goals = self.goals.clone();
        goals.sort();
        out.push_str(&format!(
            "goals:{}",
            goals.iter().map(|g| enc(g)).collect::<Vec<_>>().join(",")
        ));
        out
    }

    /// Validasi penuh. Mengumpulkan SEMUA kesalahan yang bisa
    /// ditemukan (bukan berhenti di yang pertama) supaya
    /// diagnosis dan replan punya gambaran utuh.
    pub fn validate(&self) -> Result<ValidatedPlan, Vec<ValidationError>> {
        let mut errors: Vec<ValidationError> = Vec::new();

        if self.nodes.is_empty() {
            errors.push(ValidationError::EmptyPlan);
            return Err(errors);
        }
        if self.nodes.len() > MAX_NODES {
            errors.push(ValidationError::TooManyNodes {
                count: self.nodes.len(),
                max: MAX_NODES,
            });
        }

        let mut ids: BTreeSet<&str> = BTreeSet::new();
        for node in &self.nodes {
            if node.id.trim().is_empty() {
                errors.push(ValidationError::EmptyId);
            } else if !ids.insert(node.id.as_str()) {
                errors.push(ValidationError::DuplicateId(node.id.clone()));
            }
            if node.action.trim().is_empty() {
                errors.push(ValidationError::EmptyAction(node.id.clone()));
            }
            if node.predicates.is_empty() {
                errors.push(ValidationError::MissingPredicate(node.id.clone()));
            }
            let mut seen_preds: BTreeSet<String> = BTreeSet::new();
            for pred in &node.predicates {
                if pred.key().trim().is_empty() {
                    errors.push(ValidationError::EmptyPredicateKey(node.id.clone()));
                }
                if !seen_preds.insert(pred.canonical()) {
                    errors.push(ValidationError::DuplicatePredicate {
                        node: node.id.clone(),
                        predicate: pred.canonical(),
                    });
                }
            }
            for pred in &node.predicates {
                if let Predicate::TextContains { needle, .. } = pred {
                    if needle.is_empty() {
                        errors.push(ValidationError::VacuousPredicate {
                            node: node.id.clone(),
                            predicate: pred.canonical(),
                        });
                    }
                }
            }
            for (i, a) in node.predicates.iter().enumerate() {
                for b in &node.predicates[i + 1..] {
                    if a.key() == b.key() && predicates_contradict(a, b) {
                        errors.push(ValidationError::ContradictoryPredicates {
                            node: node.id.clone(),
                            key: a.key().to_string(),
                        });
                    }
                }
            }
            let mut seen_prereqs: BTreeSet<&str> = BTreeSet::new();
            for prereq in &node.prereqs {
                if prereq == &node.id {
                    errors.push(ValidationError::SelfLoop(node.id.clone()));
                } else if !seen_prereqs.insert(prereq.as_str()) {
                    errors.push(ValidationError::DuplicatePrereq {
                        node: node.id.clone(),
                        prereq: prereq.clone(),
                    });
                }
            }
        }

        // Prasyarat tak dikenal hanya bisa dinilai sesudah semua
        // id terkumpul.
        for node in &self.nodes {
            for prereq in &node.prereqs {
                if prereq != &node.id && !ids.contains(prereq.as_str()) {
                    errors.push(ValidationError::UnknownPrereq {
                        node: node.id.clone(),
                        prereq: prereq.clone(),
                    });
                }
            }
        }
        for goal in &self.goals {
            if !ids.contains(goal.as_str()) {
                errors.push(ValidationError::UnknownGoal(goal.clone()));
            }
        }

        match self.total_cost() {
            None => errors.push(ValidationError::CostOverflow),
            Some(total) if total > self.budget => {
                errors.push(ValidationError::BudgetExceeded {
                    total,
                    budget: self.budget,
                });
            }
            Some(_) => {}
        }

        // Siklus + urutan topologis (Kahn deterministik). Hanya
        // bermakna bila id unik dan prasyarat dikenal; bila tidak,
        // kesalahan di atas sudah cukup menjelaskan.
        let structural_block = errors.iter().any(|e| {
            matches!(
                e,
                ValidationError::DuplicateId(_)
                    | ValidationError::EmptyId
                    | ValidationError::UnknownPrereq { .. }
                    | ValidationError::SelfLoop(_)
            )
        });
        let mut order: Vec<String> = Vec::new();
        if !structural_block {
            match topo_order(&self.nodes) {
                Ok(o) => order = o,
                Err(cycle_nodes) => {
                    errors.push(ValidationError::Cycle(cycle_nodes));
                }
            }
        }

        // Yatim: hanya bila tujuan dinyatakan dan graf bisa
        // ditelusuri.
        if !self.goals.is_empty() && !structural_block {
            let relevant = ancestors_of_goals(&self.nodes, &self.goals);
            for node in &self.nodes {
                if !relevant.contains(&node.id) {
                    errors.push(ValidationError::OrphanNode(node.id.clone()));
                }
            }
        }

        if errors.is_empty() {
            let total = self.total_cost().unwrap_or(0);
            Ok(ValidatedPlan {
                plan: self.clone(),
                order,
                total_cost: total,
            })
        } else {
            Err(errors)
        }
    }
}

/// Dua predikat sekunci yang tidak mungkin sama-sama lolos pada
/// keadaan mana pun: rencana seperti itu tidak akan pernah
/// terverifikasi, jadi ditolak saat validasi, bukan sesudah jalan.
fn predicates_contradict(a: &Predicate, b: &Predicate) -> bool {
    use Predicate::*;
    match (a, b) {
        (Absent { .. }, Exists { .. })
        | (Exists { .. }, Absent { .. })
        | (Absent { .. }, Equals { .. })
        | (Equals { .. }, Absent { .. })
        | (Absent { .. }, NotEquals { .. })
        | (NotEquals { .. }, Absent { .. })
        | (Absent { .. }, NumericAtLeast { .. })
        | (NumericAtLeast { .. }, Absent { .. })
        | (Absent { .. }, NumericAtMost { .. })
        | (NumericAtMost { .. }, Absent { .. })
        | (Absent { .. }, TextContains { .. })
        | (TextContains { .. }, Absent { .. }) => true,
        (Equals { value: x, .. }, Equals { value: y, .. }) => x != y,
        (Equals { value: x, .. }, NotEquals { value: y, .. })
        | (NotEquals { value: y, .. }, Equals { value: x, .. }) => x == y,
        (Equals { value, .. }, TextContains { needle, .. })
        | (TextContains { needle, .. }, Equals { value, .. }) => !value.contains(needle.as_str()),
        (NumericAtLeast { threshold: lo, .. }, NumericAtMost { threshold: hi, .. })
        | (NumericAtMost { threshold: hi, .. }, NumericAtLeast { threshold: lo, .. }) => lo > hi,
        (Equals { value, .. }, NumericAtLeast { threshold, .. })
        | (NumericAtLeast { threshold, .. }, Equals { value, .. }) => value
            .trim()
            .parse::<i64>()
            .map(|n| n < *threshold)
            .unwrap_or(true),
        (Equals { value, .. }, NumericAtMost { threshold, .. })
        | (NumericAtMost { threshold, .. }, Equals { value, .. }) => value
            .trim()
            .parse::<i64>()
            .map(|n| n > *threshold)
            .unwrap_or(true),
        _ => false,
    }
}

fn topo_order(nodes: &[Node]) -> Result<Vec<String>, Vec<String>> {
    let mut indegree: BTreeMap<&str, usize> = BTreeMap::new();
    let mut dependents: BTreeMap<&str, Vec<&str>> = BTreeMap::new();
    for node in nodes {
        indegree.entry(node.id.as_str()).or_insert(0);
        for prereq in &node.prereqs {
            *indegree.entry(node.id.as_str()).or_insert(0) += 1;
            dependents
                .entry(prereq.as_str())
                .or_default()
                .push(node.id.as_str());
        }
    }
    // Siap = tanpa prasyarat tersisa; selalu ambil id terkecil
    // supaya urutan deterministik.
    let mut ready: BTreeSet<&str> = indegree
        .iter()
        .filter(|(_, &d)| d == 0)
        .map(|(&id, _)| id)
        .collect();
    let mut order: Vec<String> = Vec::with_capacity(nodes.len());
    while let Some(id) = ready.iter().next().copied() {
        ready.remove(id);
        order.push(id.to_string());
        if let Some(deps) = dependents.get(id) {
            for dep in deps {
                if let Some(d) = indegree.get_mut(dep) {
                    *d = d.saturating_sub(1);
                    if *d == 0 {
                        ready.insert(dep);
                    }
                }
            }
        }
    }
    if order.len() == nodes.len() {
        Ok(order)
    } else {
        // Sisa node yang tidak pernah siap = bagian siklus atau
        // bergantung padanya.
        let done: BTreeSet<&str> = order.iter().map(|s| s.as_str()).collect();
        let mut stuck: Vec<String> = nodes
            .iter()
            .map(|n| n.id.clone())
            .filter(|id| !done.contains(id.as_str()))
            .collect();
        stuck.sort();
        stuck.dedup();
        Err(stuck)
    }
}

fn ancestors_of_goals(nodes: &[Node], goals: &[String]) -> BTreeSet<String> {
    let by_id: BTreeMap<&str, &Node> = nodes.iter().map(|n| (n.id.as_str(), n)).collect();
    let mut relevant: BTreeSet<String> = BTreeSet::new();
    let mut queue: VecDeque<String> = goals.iter().cloned().collect();
    while let Some(id) = queue.pop_front() {
        if relevant.insert(id.clone()) {
            if let Some(node) = by_id.get(id.as_str()) {
                for prereq in &node.prereqs {
                    queue.push_back(prereq.clone());
                }
            }
        }
    }
    relevant
}

/// Kesalahan validasi rencana. Semua varian membawa id node
/// terkait supaya diagnosis tidak perlu menebak.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ValidationError {
    EmptyPlan,
    TooManyNodes {
        count: usize,
        max: usize,
    },
    EmptyId,
    DuplicateId(String),
    EmptyAction(String),
    MissingPredicate(String),
    EmptyPredicateKey(String),
    DuplicatePredicate {
        node: String,
        predicate: String,
    },
    /// Predikat yang selalu benar tanpa bukti (mis. contains "").
    VacuousPredicate {
        node: String,
        predicate: String,
    },
    /// Dua predikat sekunci yang tidak mungkin lolos bersamaan.
    ContradictoryPredicates {
        node: String,
        key: String,
    },
    SelfLoop(String),
    DuplicatePrereq {
        node: String,
        prereq: String,
    },
    UnknownPrereq {
        node: String,
        prereq: String,
    },
    UnknownGoal(String),
    OrphanNode(String),
    Cycle(Vec<String>),
    CostOverflow,
    BudgetExceeded {
        total: u64,
        budget: u64,
    },
}

impl fmt::Display for ValidationError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            ValidationError::EmptyPlan => write!(f, "rencana kosong"),
            ValidationError::TooManyNodes { count, max } => {
                write!(f, "node {count} melebihi batas {max}")
            }
            ValidationError::EmptyId => write!(f, "id node kosong"),
            ValidationError::DuplicateId(id) => write!(f, "id node ganda: {id}"),
            ValidationError::EmptyAction(id) => write!(f, "aksi node {id} kosong"),
            ValidationError::MissingPredicate(id) => {
                write!(f, "node {id} tanpa predikat verifikasi")
            }
            ValidationError::EmptyPredicateKey(id) => {
                write!(f, "predikat node {id} berkunci kosong")
            }
            ValidationError::DuplicatePredicate { node, predicate } => {
                write!(f, "predikat ganda pada {node}: {predicate}")
            }
            ValidationError::VacuousPredicate { node, predicate } => {
                write!(f, "predikat vakum pada {node}: {predicate}")
            }
            ValidationError::ContradictoryPredicates { node, key } => {
                write!(f, "predikat kontradiktif pada {node} kunci {key}")
            }
            ValidationError::SelfLoop(id) => {
                write!(f, "node {id} menjadi prasyarat dirinya sendiri")
            }
            ValidationError::DuplicatePrereq { node, prereq } => {
                write!(f, "prasyarat ganda {prereq} pada {node}")
            }
            ValidationError::UnknownPrereq { node, prereq } => {
                write!(f, "prasyarat {prereq} pada {node} tidak dikenal")
            }
            ValidationError::UnknownGoal(goal) => {
                write!(f, "tujuan {goal} tidak dikenal")
            }
            ValidationError::OrphanNode(id) => {
                write!(f, "node {id} tidak menuju tujuan mana pun")
            }
            ValidationError::Cycle(nodes) => {
                write!(f, "siklus prasyarat melibatkan: {}", nodes.join(", "))
            }
            ValidationError::CostOverflow => write!(f, "total biaya overflow"),
            ValidationError::BudgetExceeded { total, budget } => {
                write!(f, "total biaya {total} melebihi anggaran {budget}")
            }
        }
    }
}

/// Keadaan hasil read-back beserta versi/epoch-nya. Versi
/// membedakan bacaan segar dari bacaan basi: read-back yang
/// lebih tua dari versi minimum tidak membuktikan apa-apa.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Observation {
    pub values: BTreeMap<String, String>,
    pub version: u64,
}

impl Observation {
    pub fn new(values: BTreeMap<String, String>, version: u64) -> Self {
        Observation { values, version }
    }

    pub fn empty(version: u64) -> Self {
        Observation {
            values: BTreeMap::new(),
            version,
        }
    }
}

/// Vonis read-back satu node.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum NodeVerdict {
    /// Klaim sukses terbukti predikat pada read-back segar.
    Verified { node: String, version: u64 },
    /// Klaim sukses, tetapi predikat gagal pada read-back.
    /// Ini false success: tidak boleh dihitung selesai.
    FalseSuccess {
        node: String,
        failures: Vec<PredicateOutcome>,
    },
    /// Read-back terlalu tua untuk membuktikan apa pun.
    StaleObservation {
        node: String,
        observed_version: u64,
        min_version: u64,
    },
    /// Pelaksana jujur mengaku gagal; bukan false success.
    HonestFailure { node: String },
    /// Node tidak ada pada rencana.
    UnknownNode { node: String },
}

impl NodeVerdict {
    pub fn is_verified(&self) -> bool {
        matches!(self, NodeVerdict::Verified { .. })
    }

    pub fn is_false_success(&self) -> bool {
        matches!(self, NodeVerdict::FalseSuccess { .. })
    }
}

/// Ringkasan read-back banyak node sekaligus.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct ReadbackReport {
    pub verified: Vec<String>,
    pub false_successes: Vec<String>,
    pub stale: Vec<String>,
    pub honest_failures: Vec<String>,
    pub unknown: Vec<String>,
}

impl ReadbackReport {
    /// Klaim sukses yang dinilai (terverifikasi + false success).
    /// Bacaan basi tidak masuk penyebut: belum ada vonis.
    pub fn judged_claims(&self) -> usize {
        self.verified.len() + self.false_successes.len()
    }

    /// Persen false success dari klaim yang dinilai, 0..=100.
    /// Tanpa klaim yang dinilai hasilnya 0.
    pub fn false_success_percent(&self) -> u64 {
        (self.false_successes.len() as u64 * 100)
            .checked_div(self.judged_claims() as u64)
            .unwrap_or(0)
    }
}

/// Rencana yang lolos validasi: urutan topologis deterministik
/// dan total biaya sudah terbukti di dalam anggaran.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ValidatedPlan {
    plan: PlanDag,
    order: Vec<String>,
    total_cost: u64,
}

impl ValidatedPlan {
    pub fn plan(&self) -> &PlanDag {
        &self.plan
    }

    pub fn nodes(&self) -> &[Node] {
        &self.plan.nodes
    }

    pub fn budget(&self) -> u64 {
        self.plan.budget
    }

    pub fn total_cost(&self) -> u64 {
        self.total_cost
    }

    /// Urutan eksekusi yang menghormati semua prasyarat.
    pub fn topo_order(&self) -> &[String] {
        &self.order
    }

    pub fn node(&self, id: &str) -> Option<&Node> {
        self.plan.node(id)
    }

    /// Node yang semua prasyaratnya sudah selesai dan dirinya
    /// belum, terurut mengikuti urutan topologis.
    pub fn ready(&self, completed: &BTreeSet<String>) -> Vec<String> {
        self.order
            .iter()
            .filter(|id| !completed.contains(*id))
            .filter(|id| {
                self.node(id)
                    .map(|n| n.prereqs.iter().all(|p| completed.contains(p)))
                    .unwrap_or(false)
            })
            .cloned()
            .collect()
    }

    pub fn is_complete(&self, completed: &BTreeSet<String>) -> bool {
        self.order.iter().all(|id| completed.contains(id))
    }

    /// Biaya node yang belum selesai (estimasi sisa).
    pub fn remaining_cost(&self, completed: &BTreeSet<String>) -> u64 {
        self.plan
            .nodes
            .iter()
            .filter(|n| !completed.contains(&n.id))
            .fold(0u64, |acc, n| acc.saturating_add(n.cost))
    }

    /// Kedalaman tiap node: 0 untuk akar, 1+ maks prasyarat.
    pub fn depths(&self) -> BTreeMap<String, usize> {
        let mut depth: BTreeMap<String, usize> = BTreeMap::new();
        for id in &self.order {
            let d = self
                .node(id)
                .map(|n| {
                    n.prereqs
                        .iter()
                        .filter_map(|p| depth.get(p))
                        .max()
                        .map(|m| m + 1)
                        .unwrap_or(0)
                })
                .unwrap_or(0);
            depth.insert(id.clone(), d);
        }
        depth
    }

    /// Semua keturunan (dependen transitif) satu node, terurut.
    pub fn descendants(&self, id: &str) -> BTreeSet<String> {
        let mut dependents: BTreeMap<&str, Vec<&str>> = BTreeMap::new();
        for node in &self.plan.nodes {
            for prereq in &node.prereqs {
                dependents
                    .entry(prereq.as_str())
                    .or_default()
                    .push(node.id.as_str());
            }
        }
        let mut out: BTreeSet<String> = BTreeSet::new();
        let mut queue: VecDeque<String> = VecDeque::new();
        queue.push_back(id.to_string());
        while let Some(current) = queue.pop_front() {
            if let Some(deps) = dependents.get(current.as_str()) {
                for dep in deps {
                    if out.insert((*dep).to_string()) {
                        queue.push_back((*dep).to_string());
                    }
                }
            }
        }
        out
    }

    /// Vonis read-back satu node terhadap klaim pelaksana.
    pub fn verify_readback(
        &self,
        node_id: &str,
        claimed_success: bool,
        observation: &Observation,
        min_version: u64,
    ) -> NodeVerdict {
        let node = match self.node(node_id) {
            Some(n) => n,
            None => {
                return NodeVerdict::UnknownNode {
                    node: node_id.to_string(),
                }
            }
        };
        if !claimed_success {
            return NodeVerdict::HonestFailure {
                node: node_id.to_string(),
            };
        }
        if observation.version < min_version {
            return NodeVerdict::StaleObservation {
                node: node_id.to_string(),
                observed_version: observation.version,
                min_version,
            };
        }
        let failures: Vec<PredicateOutcome> = node
            .predicates
            .iter()
            .map(|p| p.evaluate(&observation.values))
            .filter(|o| !o.passed)
            .collect();
        if failures.is_empty() {
            NodeVerdict::Verified {
                node: node_id.to_string(),
                version: observation.version,
            }
        } else {
            NodeVerdict::FalseSuccess {
                node: node_id.to_string(),
                failures,
            }
        }
    }

    /// Vonis read-back untuk sekumpulan klaim sekaligus.
    /// `claims` memetakan id node ke klaim sukses/gagalnya.
    pub fn verify_claims(
        &self,
        claims: &BTreeMap<String, bool>,
        observation: &Observation,
        min_version: u64,
    ) -> ReadbackReport {
        let mut report = ReadbackReport::default();
        for (id, claimed) in claims {
            match self.verify_readback(id, *claimed, observation, min_version) {
                NodeVerdict::Verified { node, .. } => report.verified.push(node),
                NodeVerdict::FalseSuccess { node, .. } => report.false_successes.push(node),
                NodeVerdict::StaleObservation { node, .. } => report.stale.push(node),
                NodeVerdict::HonestFailure { node } => report.honest_failures.push(node),
                NodeVerdict::UnknownNode { node } => report.unknown.push(node),
            }
        }
        report
    }

    /// Node selesai yang buktinya kini gugur pada read-back
    /// terbaru, beserta keturunan selesainya. Prasyarat yang
    /// terinvalidasi membatalkan kepercayaan pada turunannya
    /// walau predikat turunan itu sendiri masih lolos.
    /// Seperti [`Self::invalidated`], tetapi read-back basi
    /// (versi di bawah minimum) tidak membuktikan bukti masih
    /// berlaku: semua node selesai dianggap belum terbukti.
    pub fn invalidated_fresh(
        &self,
        completed: &BTreeSet<String>,
        observation: &Observation,
        min_version: u64,
    ) -> BTreeSet<String> {
        if observation.version < min_version {
            return completed
                .iter()
                .filter(|id| self.node(id).is_some())
                .cloned()
                .collect();
        }
        self.invalidated(completed, observation)
    }

    pub fn invalidated(
        &self,
        completed: &BTreeSet<String>,
        observation: &Observation,
    ) -> BTreeSet<String> {
        let mut out: BTreeSet<String> = BTreeSet::new();
        for id in completed {
            if let Some(node) = self.node(id) {
                let holds = node
                    .predicates
                    .iter()
                    .all(|p| p.evaluate(&observation.values).passed);
                if !holds {
                    out.insert(id.clone());
                    for dep in self.descendants(id) {
                        if completed.contains(&dep) {
                            out.insert(dep);
                        }
                    }
                }
            }
        }
        out
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn node(id: &str, prereqs: &[&str], cost: u64) -> Node {
        Node::new(id, format!("aksi-{id}"), cost)
            .prereqs(prereqs.iter().copied())
            .predicate(Predicate::Equals {
                key: format!("k-{id}"),
                value: "ok".to_string(),
            })
    }

    #[test]
    fn urutan_topologis_menghormati_prasyarat() {
        let plan = PlanDag::new(
            vec![
                node("c", &["a", "b"], 1),
                node("b", &["a"], 1),
                node("a", &[], 1),
            ],
            10,
        )
        .validate()
        .unwrap();
        assert_eq!(plan.topo_order(), ["a", "b", "c"]);
        assert_eq!(plan.total_cost(), 3);
    }

    #[test]
    fn siklus_terdeteksi_dengan_nama_node() {
        let errors = PlanDag::new(vec![node("a", &["b"], 1), node("b", &["a"], 1)], 10)
            .validate()
            .unwrap_err();
        assert!(errors
            .iter()
            .any(|e| matches!(e, ValidationError::Cycle(_))));
    }

    #[test]
    fn anggaran_dan_overflow_ditolak() {
        let errors = PlanDag::new(vec![node("a", &[], 50)], 10)
            .validate()
            .unwrap_err();
        assert!(errors.iter().any(|e| matches!(
            e,
            ValidationError::BudgetExceeded {
                total: 50,
                budget: 10
            }
        )));
        let errors = PlanDag::new(vec![node("a", &[], u64::MAX), node("b", &[], 1)], u64::MAX)
            .validate()
            .unwrap_err();
        assert!(errors.contains(&ValidationError::CostOverflow));
    }

    #[test]
    fn false_success_dan_basi_dibedakan() {
        let plan = PlanDag::new(vec![node("a", &[], 1)], 10)
            .validate()
            .unwrap();
        let obs = Observation::empty(5);
        let verdict = plan.verify_readback("a", true, &obs, 5);
        assert!(verdict.is_false_success());
        let verdict = plan.verify_readback("a", true, &obs, 6);
        assert!(matches!(verdict, NodeVerdict::StaleObservation { .. }));
        let verdict = plan.verify_readback("a", false, &obs, 5);
        assert!(matches!(verdict, NodeVerdict::HonestFailure { .. }));
    }

    #[test]
    fn invalidasi_menular_ke_keturunan() {
        let plan = PlanDag::new(
            vec![
                node("a", &[], 1),
                node("b", &["a"], 1),
                node("c", &["b"], 1),
            ],
            10,
        )
        .validate()
        .unwrap();
        let completed: BTreeSet<String> = ["a", "b", "c"].iter().map(|s| s.to_string()).collect();
        let mut values = BTreeMap::new();
        values.insert("k-a".to_string(), "rusak".to_string());
        values.insert("k-b".to_string(), "ok".to_string());
        values.insert("k-c".to_string(), "ok".to_string());
        let invalid = plan.invalidated(&completed, &Observation::new(values, 1));
        assert_eq!(invalid.len(), 3);
    }

    #[test]
    fn yatim_hanya_bila_tujuan_dinyatakan() {
        let nodes = vec![node("a", &[], 1), node("x", &[], 1)];
        assert!(PlanDag::new(nodes.clone(), 10).validate().is_ok());
        let errors = PlanDag::new(nodes, 10)
            .with_goals(vec!["a".to_string()])
            .validate()
            .unwrap_err();
        assert!(errors.contains(&ValidationError::OrphanNode("x".to_string())));
    }
}
