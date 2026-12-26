//! DAG terverifikasi + replan proaktif + Best-of-N.
//!
//! Modul baru belum dihubungkan ke lib.rs (pekerjaan parent),
//! jadi tes memuat berkasnya langsung lewat #[path]. Sesudah
//! parent menambah `pub mod dag; pub mod bestn;` tes ini tetap
//! jalan apa adanya.
//!
//! Isi: tes tangan per perilaku, benchmark 1000 node dengan
//! injeksi kegagalan independen dari evaluator predikat
//! (false-success, presisi/recall, recovery), dan corpus
//! deterministik ribuan kasus bervariasi nyata: DAG acak
//! ber-seed, matriks predikat, variasi Best-of-N, dan pola
//! replan/loop. Setiap kasus corpus menegaskan sifat yang
//! dihitung ulang secara independen di sisi tes.

#![allow(dead_code)]

#[path = "../src/bestn.rs"]
mod bestn;
#[path = "../src/dag.rs"]
mod dag;

use std::collections::{BTreeMap, BTreeSet};
use std::time::Instant;

use bestn::{
    choose_best, diagnose, score_candidate, state_fingerprint, Candidate, Diagnosis,
    EventSignature, LoopDetector, ReplanDecision, ReplanSession, MAX_REPLANS,
};
use dag::{Node, NodeVerdict, Observation, PlanDag, Predicate, ValidatedPlan, ValidationError};

fn eq(key: &str, value: &str) -> Predicate {
    Predicate::Equals {
        key: key.to_string(),
        value: value.to_string(),
    }
}

fn node(id: &str, prereqs: &[&str], cost: u64) -> Node {
    Node::new(id, format!("aksi-{id}"), cost)
        .prereqs(prereqs.iter().copied())
        .predicate(eq(&format!("k-{id}"), "ok"))
}

fn chain_plan(n: usize, budget: u64) -> ValidatedPlan {
    let nodes: Vec<Node> = (0..n)
        .map(|i| {
            let id = format!("n{i}");
            if i == 0 {
                node(&id, &[], 1)
            } else {
                node(&id, &[&format!("n{}", i - 1)], 1)
            }
        })
        .collect();
    PlanDag::new(nodes, budget).validate().unwrap()
}

fn obs_ok(ids: &[&str], version: u64) -> Observation {
    let values = ids
        .iter()
        .map(|id| (format!("k-{id}"), "ok".to_string()))
        .collect();
    Observation::new(values, version)
}

// ----------------------------------------------------------------
// Validasi DAG
// ----------------------------------------------------------------

#[test]
fn rencana_kosong_tidak_valid() {
    let errors = PlanDag::new(vec![], 10).validate().unwrap_err();
    assert_eq!(errors, vec![ValidationError::EmptyPlan]);
}

#[test]
fn id_ganda_dan_kosong_ditolak() {
    let errors = PlanDag::new(vec![node("a", &[], 1), node("a", &[], 1)], 10)
        .validate()
        .unwrap_err();
    assert!(errors.contains(&ValidationError::DuplicateId("a".to_string())));
    let errors = PlanDag::new(vec![node(" ", &[], 1)], 10)
        .validate()
        .unwrap_err();
    assert!(errors.contains(&ValidationError::EmptyId));
}

#[test]
fn aksi_kosong_dan_tanpa_predikat_ditolak() {
    let bad = Node::new("a", "  ", 1);
    let errors = PlanDag::new(vec![bad], 10).validate().unwrap_err();
    assert!(errors.contains(&ValidationError::EmptyAction("a".to_string())));
    assert!(errors.contains(&ValidationError::MissingPredicate("a".to_string())));
}

#[test]
fn predikat_ganda_dan_kunci_kosong_ditolak() {
    let n = Node::new("a", "aksi", 1)
        .predicate(eq("k", "ok"))
        .predicate(eq("k", "ok"))
        .predicate(Predicate::Exists {
            key: " ".to_string(),
        });
    let errors = PlanDag::new(vec![n], 10).validate().unwrap_err();
    assert!(errors.iter().any(|e| matches!(
        e,
        ValidationError::DuplicatePredicate { node, .. } if node == "a"
    )));
    assert!(errors.contains(&ValidationError::EmptyPredicateKey("a".to_string())));
}

#[test]
fn prasyarat_asing_ganda_dan_self_loop_ditolak() {
    let errors = PlanDag::new(vec![node("a", &["hantu"], 1)], 10)
        .validate()
        .unwrap_err();
    assert!(errors.contains(&ValidationError::UnknownPrereq {
        node: "a".to_string(),
        prereq: "hantu".to_string(),
    }));
    let errors = PlanDag::new(vec![node("a", &[], 1), node("b", &["a", "a"], 1)], 10)
        .validate()
        .unwrap_err();
    assert!(errors.contains(&ValidationError::DuplicatePrereq {
        node: "b".to_string(),
        prereq: "a".to_string(),
    }));
    let errors = PlanDag::new(vec![node("a", &["a"], 1)], 10)
        .validate()
        .unwrap_err();
    assert!(errors.contains(&ValidationError::SelfLoop("a".to_string())));
}

#[test]
fn siklus_panjang_dan_bergantung_pada_siklus_ditolak() {
    let errors = PlanDag::new(
        vec![
            node("a", &["c"], 1),
            node("b", &["a"], 1),
            node("c", &["b"], 1),
            node("d", &["a"], 1),
            node("e", &[], 1),
        ],
        10,
    )
    .validate()
    .unwrap_err();
    match errors
        .iter()
        .find(|e| matches!(e, ValidationError::Cycle(_)))
    {
        Some(ValidationError::Cycle(nodes)) => {
            assert_eq!(nodes, &vec!["a", "b", "c", "d"]);
        }
        other => panic!("diharapkan Cycle, dapat {other:?}"),
    }
}

#[test]
fn anggaran_pas_lolos_lebih_satu_ditolak() {
    assert!(PlanDag::new(vec![node("a", &[], 10)], 10)
        .validate()
        .is_ok());
    let errors = PlanDag::new(vec![node("a", &[], 11)], 10)
        .validate()
        .unwrap_err();
    assert!(errors.contains(&ValidationError::BudgetExceeded {
        total: 11,
        budget: 10
    }));
}

#[test]
fn tujuan_asing_dan_yatim_ditolak() {
    let errors = PlanDag::new(vec![node("a", &[], 1)], 10)
        .with_goals(vec!["hantu".to_string()])
        .validate()
        .unwrap_err();
    assert!(errors.contains(&ValidationError::UnknownGoal("hantu".to_string())));

    let plan = PlanDag::new(
        vec![node("a", &[], 1), node("b", &["a"], 1), node("x", &[], 1)],
        10,
    )
    .with_goals(vec!["b".to_string()]);
    let errors = plan.validate().unwrap_err();
    assert!(errors.contains(&ValidationError::OrphanNode("x".to_string())));
    assert!(!errors.contains(&ValidationError::OrphanNode("a".to_string())));
}

#[test]
fn banyak_kesalahan_dikumpulkan_sekali_jalan() {
    let bad = Node::new("a", "", 100);
    let errors = PlanDag::new(vec![bad], 10).validate().unwrap_err();
    assert!(errors.len() >= 3, "kesalahan: {errors:?}");
}

#[test]
fn urutan_topologis_deterministik_apa_pun_urutan_masukan() {
    let nodes = vec![
        node("d", &["b", "c"], 1),
        node("c", &["a"], 1),
        node("b", &["a"], 1),
        node("a", &[], 1),
    ];
    let mut reversed = nodes.clone();
    reversed.reverse();
    let p1 = PlanDag::new(nodes, 10).validate().unwrap();
    let p2 = PlanDag::new(reversed, 10).validate().unwrap();
    assert_eq!(p1.topo_order(), p2.topo_order());
    assert_eq!(p1.topo_order(), ["a", "b", "c", "d"]);
}

#[test]
fn ready_depths_descendants_dan_sisa_biaya() {
    let plan = PlanDag::new(
        vec![
            node("a", &[], 2),
            node("b", &["a"], 3),
            node("c", &["a"], 5),
            node("d", &["b", "c"], 7),
        ],
        100,
    )
    .validate()
    .unwrap();
    let none = BTreeSet::new();
    assert_eq!(plan.ready(&none), vec!["a"]);
    assert_eq!(plan.remaining_cost(&none), 17);
    let done_a: BTreeSet<String> = ["a".to_string()].into_iter().collect();
    assert_eq!(plan.ready(&done_a), vec!["b", "c"]);
    assert_eq!(plan.remaining_cost(&done_a), 15);
    assert!(!plan.is_complete(&done_a));
    let depths = plan.depths();
    assert_eq!(depths["a"], 0);
    assert_eq!(depths["b"], 1);
    assert_eq!(depths["d"], 2);
    let desc = plan.descendants("a");
    assert_eq!(desc.len(), 3);
    assert!(plan.descendants("d").is_empty());
}

#[test]
fn kunci_kanonik_sama_untuk_rencana_setara() {
    let p1 = PlanDag::new(vec![node("a", &[], 1), node("b", &["a"], 2)], 10);
    let p2 = PlanDag::new(vec![node("b", &["a"], 2), node("a", &[], 1)], 99);
    assert_eq!(p1.canonical_key(), p2.canonical_key());
    let p3 = PlanDag::new(vec![node("a", &[], 1), node("b", &["a"], 3)], 10);
    assert_ne!(p1.canonical_key(), p3.canonical_key());
}

// ----------------------------------------------------------------
// Predikat + read-back
// ----------------------------------------------------------------

#[test]
fn semua_jenis_predikat_evaluasi_benar() {
    let mut values = BTreeMap::new();
    values.insert("nama".to_string(), "halo semar".to_string());
    values.insert("skor".to_string(), "42".to_string());
    let cases: Vec<(Predicate, bool)> = vec![
        (Predicate::Exists { key: "nama".into() }, true),
        (
            Predicate::Exists {
                key: "hantu".into(),
            },
            false,
        ),
        (
            Predicate::Absent {
                key: "hantu".into(),
            },
            true,
        ),
        (Predicate::Absent { key: "nama".into() }, false),
        (eq("nama", "halo semar"), true),
        (eq("nama", "lain"), false),
        (
            Predicate::NotEquals {
                key: "nama".into(),
                value: "lain".into(),
            },
            true,
        ),
        (
            Predicate::NumericAtLeast {
                key: "skor".into(),
                threshold: 42,
            },
            true,
        ),
        (
            Predicate::NumericAtLeast {
                key: "skor".into(),
                threshold: 43,
            },
            false,
        ),
        (
            Predicate::NumericAtMost {
                key: "skor".into(),
                threshold: 42,
            },
            true,
        ),
        (
            Predicate::NumericAtLeast {
                key: "nama".into(),
                threshold: 1,
            },
            false,
        ),
        (
            Predicate::TextContains {
                key: "nama".into(),
                needle: "semar".into(),
            },
            true,
        ),
        (
            Predicate::TextContains {
                key: "nama".into(),
                needle: "SEMAR".into(),
            },
            false,
        ),
    ];
    for (pred, expected) in cases {
        let outcome = pred.evaluate(&values);
        assert_eq!(outcome.passed, expected, "predikat {}", pred.canonical());
        assert!(!outcome.reason.is_empty());
    }
}

#[test]
fn readback_terverifikasi_false_success_basi_jujur_asing() {
    let plan = chain_plan(2, 10);
    let good = obs_ok(&["n0", "n1"], 7);
    assert!(plan.verify_readback("n0", true, &good, 7).is_verified());
    assert!(matches!(
        plan.verify_readback("n0", true, &good, 8),
        NodeVerdict::StaleObservation {
            observed_version: 7,
            min_version: 8,
            ..
        }
    ));
    let bad = Observation::empty(7);
    match plan.verify_readback("n1", true, &bad, 7) {
        NodeVerdict::FalseSuccess { node, failures } => {
            assert_eq!(node, "n1");
            assert_eq!(failures.len(), 1);
            assert_eq!(failures[0].observed, None);
        }
        other => panic!("diharapkan FalseSuccess, dapat {other:?}"),
    }
    assert!(matches!(
        plan.verify_readback("n1", false, &bad, 7),
        NodeVerdict::HonestFailure { .. }
    ));
    assert!(matches!(
        plan.verify_readback("hantu", true, &good, 7),
        NodeVerdict::UnknownNode { .. }
    ));
}

#[test]
fn laporan_readback_dan_persen_false_success() {
    let plan = chain_plan(4, 10);
    let obs = obs_ok(&["n0", "n1"], 1);
    let claims: BTreeMap<String, bool> = [
        ("n0".to_string(), true),
        ("n1".to_string(), true),
        ("n2".to_string(), true),
        ("n3".to_string(), false),
        ("hantu".to_string(), true),
    ]
    .into_iter()
    .collect();
    let report = plan.verify_claims(&claims, &obs, 1);
    assert_eq!(report.verified.len(), 2);
    assert_eq!(report.false_successes, vec!["n2"]);
    assert_eq!(report.honest_failures, vec!["n3"]);
    assert_eq!(report.unknown, vec!["hantu"]);
    assert_eq!(report.judged_claims(), 3);
    assert_eq!(report.false_success_percent(), 33);

    let stale = plan.verify_claims(&claims, &obs, 2);
    assert_eq!(stale.stale.len(), 3);
    assert_eq!(stale.judged_claims(), 0);
    assert_eq!(stale.false_success_percent(), 0);
}

#[test]
fn invalidasi_hanya_node_selesai_dan_keturunannya() {
    let plan = PlanDag::new(
        vec![node("a", &[], 1), node("b", &["a"], 1), node("c", &[], 1)],
        10,
    )
    .validate()
    .unwrap();
    let completed: BTreeSet<String> = ["a", "b"].iter().map(|s| s.to_string()).collect();
    // Bukti a gugur, b masih ok, c tidak selesai.
    let mut values = BTreeMap::new();
    values.insert("k-a".to_string(), "rusak".to_string());
    values.insert("k-b".to_string(), "ok".to_string());
    let invalid = plan.invalidated(&completed, &Observation::new(values, 1));
    assert_eq!(
        invalid,
        ["a", "b"]
            .iter()
            .map(|s| s.to_string())
            .collect::<BTreeSet<_>>()
    );
    let good = obs_ok(&["a", "b"], 1);
    assert!(plan.invalidated(&completed, &good).is_empty());
}

// ----------------------------------------------------------------
// Diagnosis + replan
// ----------------------------------------------------------------

#[test]
fn diagnosis_lengkap_dan_anggaran_terakhir() {
    let plan = chain_plan(3, 3);
    let completed = BTreeSet::new();
    let obs = Observation::empty(1);
    // n2: prasyarat hilang, predikat gagal, anggaran kurang
    // (terpakai 1 + sisa 3 > 3).
    let diagnoses = diagnose(&plan, "n2", true, &completed, &obs, 1, 1, None);
    let classes: Vec<&str> = diagnoses.iter().map(|d| d.class_name()).collect();
    assert_eq!(
        classes,
        vec!["predikat-tidak-cocok", "prasyarat-hilang", "anggaran-habis"]
    );
    for d in &diagnoses {
        assert!(!d.describe().is_empty());
    }
}

#[test]
fn diagnosis_node_asing_dan_basi() {
    let plan = chain_plan(2, 10);
    let completed = BTreeSet::new();
    let obs = Observation::empty(1);
    let d = diagnose(&plan, "hantu", true, &completed, &obs, 1, 0, None);
    assert_eq!(d.len(), 1);
    assert_eq!(d[0].class_name(), "node-asing");
    let d = diagnose(&plan, "n0", true, &completed, &obs, 5, 0, None);
    assert!(d.iter().any(|x| x.class_name() == "read-back-basi"));
}

#[test]
fn sesi_selesai_dan_lanjut_tanpa_replan() {
    let plan = chain_plan(2, 10);
    let mut session = ReplanSession::new();
    let none = BTreeSet::new();
    assert_eq!(
        session.after_subgoal(&plan, &none, &Observation::empty(1), 0),
        ReplanDecision::Continue
    );
    let all: BTreeSet<String> = ["n0", "n1"].iter().map(|s| s.to_string()).collect();
    assert_eq!(
        session.after_subgoal(&plan, &all, &obs_ok(&["n0", "n1"], 1), 2),
        ReplanDecision::Done
    );
    assert_eq!(session.replans_used(), 0);
    assert_eq!(session.replans_left(), MAX_REPLANS);
}

#[test]
fn sesi_proaktif_bukti_gugur_meminta_replan() {
    let plan = chain_plan(3, 10);
    let mut session = ReplanSession::new();
    let completed: BTreeSet<String> = ["n0"].iter().map(|s| s.to_string()).collect();
    let mut values = BTreeMap::new();
    values.insert("k-n0".to_string(), "berubah".to_string());
    match session.after_subgoal(&plan, &completed, &Observation::new(values, 1), 1) {
        ReplanDecision::Replan { attempt, diagnoses } => {
            assert_eq!(attempt, 1);
            assert!(diagnoses
                .iter()
                .any(|d| matches!(d, Diagnosis::Invalidated { .. })));
        }
        other => panic!("diharapkan Replan, dapat {other:?}"),
    }
}

#[test]
fn sesi_maks_dua_replan_dari_campuran_jalur() {
    let plan = chain_plan(2, 2);
    let mut session = ReplanSession::new();
    let none = BTreeSet::new();
    let obs = Observation::empty(1);
    // Jalur gagal.
    assert!(matches!(
        session.on_failure(&plan, "n0", true, &none, &obs, 1, 0, false),
        ReplanDecision::Replan { attempt: 1, .. }
    ));
    // Jalur proaktif anggaran.
    assert!(matches!(
        session.after_subgoal(&plan, &none, &obs, 2),
        ReplanDecision::Replan { attempt: 2, .. }
    ));
    // Berikutnya menyerah, dari jalur mana pun.
    assert!(matches!(
        session.on_failure(&plan, "n0", true, &none, &obs, 1, 0, false),
        ReplanDecision::GiveUp { .. }
    ));
    assert!(matches!(
        session.after_subgoal(&plan, &none, &obs, 2),
        ReplanDecision::GiveUp { .. }
    ));
    assert_eq!(session.replans_used(), 2);
}

// ----------------------------------------------------------------
// Detektor loop
// ----------------------------------------------------------------

fn sig(action: &str, target: &str, class: &str, fp: u64) -> EventSignature {
    EventSignature::new(action, target, class, fp)
}

#[test]
fn loop_identik_tiga_kali_tanpa_kemajuan() {
    let mut detector = LoopDetector::default();
    let s = sig("klik", "tombol", "predikat-tidak-cocok", 7);
    assert!(detector.record(s.clone(), false).is_none());
    assert!(detector.record(s.clone(), false).is_none());
    let report = detector.record(s, false).unwrap();
    assert_eq!(report.count, 3);
    assert!(!report.alternating);
}

#[test]
fn loop_tidak_terpicu_oleh_keadaan_berubah_atau_kelas_berbeda() {
    let mut detector = LoopDetector::default();
    for fp in 1..=5 {
        assert!(detector
            .record(sig("klik", "tombol", "predikat-tidak-cocok", fp), false)
            .is_none());
    }
    let mut detector = LoopDetector::default();
    for class in ["a", "b", "c", "d"] {
        assert!(detector
            .record(sig("klik", "tombol", class, 7), false)
            .is_none());
    }
}

#[test]
fn loop_bolak_balik_terdeteksi() {
    let mut detector = LoopDetector::new(8, 10);
    let a = sig("buka", "jendela", "gagal-jujur", 1);
    let b = sig("tutup", "jendela", "gagal-jujur", 1);
    let mut last = None;
    for s in [a.clone(), b.clone(), a.clone(), b.clone(), a, b] {
        last = detector.record(s, false);
    }
    let report = last.unwrap();
    assert!(report.alternating);
    assert_eq!(report.count, 6);
}

#[test]
fn jendela_geser_melupakan_kejadian_lama() {
    let mut detector = LoopDetector::new(4, 3);
    let s = sig("klik", "tombol", "gagal-jujur", 1);
    assert!(detector.record(s.clone(), false).is_none());
    assert!(detector.record(s.clone(), false).is_none());
    // Dorong dua kejadian lain keluar jendela.
    assert!(detector.record(sig("x", "y", "z", 2), false).is_none());
    assert!(detector.record(sig("x", "y", "z", 3), false).is_none());
    assert!(detector.record(sig("x", "y", "z", 4), false).is_none());
    // Sekarang s hanya muncul sekali lagi di jendela.
    assert!(detector.record(s, false).is_none());
    assert_eq!(detector.history_len(), 4);
}

#[test]
fn sidik_keadaan_stabil_dan_sensitif() {
    let mut a = BTreeMap::new();
    a.insert("k1".to_string(), "v1".to_string());
    a.insert("k2".to_string(), "v2".to_string());
    let mut b = BTreeMap::new();
    b.insert("k2".to_string(), "v2".to_string());
    b.insert("k1".to_string(), "v1".to_string());
    assert_eq!(state_fingerprint(&a), state_fingerprint(&b));
    b.insert("k2".to_string(), "berubah".to_string());
    assert_ne!(state_fingerprint(&a), state_fingerprint(&b));
    assert_ne!(state_fingerprint(&BTreeMap::new()), state_fingerprint(&a));
}

// ----------------------------------------------------------------
// Best-of-N
// ----------------------------------------------------------------

fn candidate(name: &str, nodes: Vec<Node>, budget: u64) -> Candidate {
    Candidate::new(name, PlanDag::new(nodes, budget))
}

#[test]
fn best_of_n_kosong_dan_semua_invalid_none() {
    assert!(choose_best(&[]).is_none());
    let invalid = candidate("buruk", vec![Node::new("a", "aksi", 1)], 10);
    assert!(choose_best(&[invalid]).is_none());
}

#[test]
fn best_of_n_node_lebih_sedikit_menang_atas_biaya() {
    // Cakupan sama-sama penuh: 1 node mahal mengalahkan 2 node
    // murah (urutan: cakupan, node, biaya, kanonik, nama).
    let satu = candidate("satu", vec![node("a", &[], 9)], 10);
    let dua = candidate("dua", vec![node("a", &[], 1), node("b", &["a"], 1)], 10);
    let choice = choose_best(&[dua, satu]).unwrap();
    assert_eq!(choice.name, "satu");
    assert_eq!(choice.index, 1);
}

#[test]
fn best_of_n_biaya_lebih_kecil_menang_bila_node_sama() {
    let mahal = candidate("mahal", vec![node("a", &[], 8)], 10);
    let murah = candidate("murah", vec![node("a", &[], 3)], 10);
    let choice = choose_best(&[mahal, murah]).unwrap();
    assert_eq!(choice.name, "murah");
}

#[test]
fn best_of_n_tie_break_kanonik_lalu_nama_stabil() {
    // Biaya dan node sama; kunci kanonik "a|..." < "b|...".
    let b = candidate("kandidat-b", vec![node("b", &[], 5)], 10);
    let a = candidate("kandidat-a", vec![node("a", &[], 5)], 10);
    assert_eq!(
        choose_best(&[b.clone(), a.clone()]).unwrap().name,
        "kandidat-a"
    );
    assert_eq!(choose_best(&[a, b]).unwrap().name, "kandidat-a");
    // Rencana identik: nama lebih kecil menang, urutan apa pun.
    let z = candidate("zeta", vec![node("a", &[], 5)], 10);
    let m = candidate("mu", vec![node("a", &[], 5)], 10);
    assert_eq!(choose_best(&[z.clone(), m.clone()]).unwrap().name, "mu");
    assert_eq!(choose_best(&[m, z]).unwrap().name, "mu");
}

#[test]
fn best_of_n_invalid_dan_luar_anggaran_tidak_pernah_menang() {
    let valid = candidate("valid", vec![node("a", &[], 9)], 10);
    let tanpa_predikat = candidate("tanpa-predikat", vec![Node::new("a", "x", 0)], 10);
    let luar_anggaran = candidate("luar-anggaran", vec![node("a", &[], 1)], 0);
    let siklus = candidate(
        "siklus",
        vec![node("a", &["b"], 1), node("b", &["a"], 1)],
        10,
    );
    let choice = choose_best(&[tanpa_predikat, luar_anggaran, siklus, valid]).unwrap();
    assert_eq!(choice.name, "valid");
    assert_eq!(choice.ranking.len(), 4);
    assert!(choice.ranking[0].valid);
    assert!(choice.ranking[1..].iter().all(|s| !s.valid));
}

#[test]
fn skor_kandidat_melaporkan_kesalahan_dan_cakupan() {
    let c = candidate(
        "campur",
        vec![node("a", &[], 1), Node::new("b", "aksi", 1)],
        10,
    );
    let score = score_candidate(&c);
    assert!(!score.valid);
    assert_eq!((score.coverage_covered, score.coverage_total), (1, 2));
    assert_eq!(score.node_count, 2);
    assert_eq!(score.total_cost, Some(2));
    assert!(!score.errors.is_empty());
}

// ----------------------------------------------------------------
// Benchmark 1000 node: false-success + recovery
// ----------------------------------------------------------------

/// RNG deterministik kecil (LCG) untuk corpus dan benchmark.
struct Rng(u64);

impl Rng {
    fn new(seed: u64) -> Self {
        Rng(seed ^ 0x9e37_79b9_7f4a_7c15)
    }
    fn next(&mut self) -> u64 {
        self.0 = self
            .0
            .wrapping_mul(6364136223846793005)
            .wrapping_add(1442695040888963407);
        self.0 >> 11
    }
    fn below(&mut self, n: u64) -> u64 {
        self.next() % n
    }
}

#[test]
fn benchmark_1000_node_false_success_dan_recovery() {
    let started = Instant::now();
    let total = 1000usize;
    // Grid 100x10: prasyarat kiri (i-1) dan atas (i-10).
    let nodes: Vec<Node> = (0..total)
        .map(|i| {
            let id = format!("n{i:04}");
            let mut n = Node::new(&id, format!("aksi-{i}"), 1)
                .predicate(eq(&format!("k-{i}"), "ok"))
                .predicate(Predicate::NumericAtLeast {
                    key: format!("num-{i}"),
                    threshold: (i % 50) as i64,
                });
            if i % 10 != 0 {
                n = n.prereq(format!("n{:04}", i - 1));
            }
            if i >= 10 {
                n = n.prereq(format!("n{:04}", i - 10));
            }
            n
        })
        .collect();
    let plan = PlanDag::new(nodes, 2000).validate().unwrap();
    assert_eq!(plan.topo_order().len(), total);
    assert_eq!(plan.total_cost(), total as u64);

    // Injeksi kegagalan independen dari evaluator predikat:
    // oracle tes tahu persis node mana yang dirusak dan bagaimana.
    // - i%10==3 : tulisan hilang, nilai salah      (100 node)
    // - i%25==7 : kunci hilang dari read-back      ( 40 node)
    // - i%40==11: nilai numerik di bawah ambang    ( 25 node)
    // Ketiganya saling lepas (dicek di bawah), total 165.
    let mut values: BTreeMap<String, String> = BTreeMap::new();
    let mut injected: BTreeSet<String> = BTreeSet::new();
    for i in 0..total {
        let id = format!("n{i:04}");
        if i % 10 == 3 {
            values.insert(format!("k-{i}"), "rusak".to_string());
            injected.insert(id.clone());
        } else if i % 25 == 7 {
            injected.insert(id.clone());
        } else {
            values.insert(format!("k-{i}"), "ok".to_string());
        }
        if i % 40 == 11 {
            values.insert(format!("num-{i}"), "0".to_string());
            injected.insert(id);
        } else {
            values.insert(format!("num-{i}"), "100".to_string());
        }
    }
    assert_eq!(injected.len(), 165, "injeksi harus saling lepas");

    // Semua node mengklaim sukses.
    let claims: BTreeMap<String, bool> = (0..total).map(|i| (format!("n{i:04}"), true)).collect();
    let observation = Observation::new(values.clone(), 10);
    let report = plan.verify_claims(&claims, &observation, 10);

    let detected: BTreeSet<String> = report.false_successes.iter().cloned().collect();
    let recall_hit = detected.intersection(&injected).count();
    let false_alarms = detected.difference(&injected).count();
    let missed = injected.difference(&detected).count();
    eprintln!(
        "benchmark 1000 node: false-success terinjeksi={}, terdeteksi={}, \
         recall={}/{} , alarm palsu={}, terlewat={}, terverifikasi={}, persen={}%",
        injected.len(),
        detected.len(),
        recall_hit,
        injected.len(),
        false_alarms,
        missed,
        report.verified.len(),
        report.false_success_percent()
    );
    assert_eq!(detected, injected);
    assert_eq!(report.verified.len(), total - 165);
    assert_eq!(false_alarms, 0);
    assert_eq!(missed, 0);
    assert_eq!(report.false_success_percent(), 16);

    // Read-back basi tidak menghasilkan vonis apa pun.
    let stale = plan.verify_claims(&claims, &observation, 11);
    assert_eq!(stale.stale.len(), total);
    assert_eq!(stale.judged_claims(), 0);

    // Recovery: sesi meminta replan (attempt 1), Best-of-N
    // memilih rencana perbaikan yang valid dari kandidat
    // campuran, perbaikan diterapkan, read-back ulang bersih.
    let completed: BTreeSet<String> = report.verified.iter().cloned().collect();
    let mut session = ReplanSession::new();
    let first_bad = injected.iter().next().unwrap().clone();
    match session.on_failure(
        &plan,
        &first_bad,
        true,
        &completed,
        &observation,
        10,
        1000,
        false,
    ) {
        ReplanDecision::Replan { attempt, diagnoses } => {
            assert_eq!(attempt, 1);
            assert!(diagnoses
                .iter()
                .any(|d| d.class_name() == "predikat-tidak-cocok"));
        }
        other => panic!("diharapkan Replan, dapat {other:?}"),
    }

    let repair_nodes: Vec<Node> = injected
        .iter()
        .map(|id| {
            Node::new(format!("perbaiki-{id}"), "perbaiki", 1).predicate(eq("k-perbaikan", "ok"))
        })
        .collect();
    // Yang dinilai Best-of-N: validitas, anggaran, node, biaya.
    let candidates = vec![
        candidate("perbaikan-tanpa-predikat", vec![Node::new("x", "x", 0)], 10),
        Candidate::new(
            "perbaikan-luar-anggaran",
            PlanDag::new(repair_nodes.clone(), 10),
        ),
        Candidate::new("perbaikan-valid", PlanDag::new(repair_nodes, 1000)),
    ];
    let choice = choose_best(&candidates).unwrap();
    assert_eq!(choice.name, "perbaikan-valid");

    // Terapkan perbaikan pada keadaan: semua kunci dipulihkan.
    let mut fixed = values;
    for i in 0..total {
        fixed.insert(format!("k-{i}"), "ok".to_string());
        fixed.insert(format!("num-{i}"), "100".to_string());
    }
    let fixed_obs = Observation::new(fixed, 11);
    let after = plan.verify_claims(&claims, &fixed_obs, 11);
    let recovered = injected
        .iter()
        .filter(|id| after.verified.contains(id))
        .count();
    eprintln!(
        "benchmark recovery: pulih={}/{} , terverifikasi akhir={}/{}, replan terpakai={}",
        recovered,
        injected.len(),
        after.verified.len(),
        total,
        session.replans_used()
    );
    assert_eq!(recovered, injected.len());
    assert_eq!(after.verified.len(), total);
    assert!(after.false_successes.is_empty());

    let all: BTreeSet<String> = claims.keys().cloned().collect();
    assert_eq!(
        session.after_subgoal(&plan, &all, &fixed_obs, 1000),
        ReplanDecision::Done
    );
    eprintln!(
        "benchmark 1000 node selesai dalam {} ms",
        started.elapsed().as_millis()
    );
}

#[test]
fn benchmark_loop_retry_sah_tanpa_positif_palsu() {
    // 200 retry sah: keadaan berubah tiap kali (sidik beda).
    let mut detector = LoopDetector::default();
    let mut false_positives = 0;
    for i in 0..200u64 {
        if detector
            .record(sig("klik", "tombol", "gagal-jujur", 1000 + i), i % 3 == 0)
            .is_some()
        {
            false_positives += 1;
        }
    }
    eprintln!("benchmark loop: positif palsu {false_positives}/200 retry sah");
    assert_eq!(false_positives, 0);
}

// ----------------------------------------------------------------
// Corpus deterministik
// ----------------------------------------------------------------

/// Keluarga A: DAG acak ber-seed. Sifat yang ditegaskan dihitung
/// ulang independen: urutan topologis menghormati prasyarat,
/// ready hanya berisi node berprasyarat selesai, himpunan
/// false-success persis himpunan injeksi, invalidasi tepat
/// menular ke keturunan, kunci kanonik stabil terhadap urutan.
fn corpus_dag(seed: u64) {
    let mut rng = Rng::new(seed.wrapping_mul(0x2545_f491));
    let n = 3 + (seed % 38) as usize;
    let density = 8 + seed % 35;
    let mut nodes: Vec<Node> = Vec::new();
    let mut total_cost = 0u64;
    for i in 0..n {
        let id = format!("n{i:03}");
        let cost = 1 + rng.below(9);
        total_cost += cost;
        let mut nd =
            Node::new(&id, format!("aksi-{i}"), cost).predicate(eq(&format!("k-{id}"), "ok"));
        if seed % 3 == 0 {
            nd = nd.predicate(Predicate::NumericAtLeast {
                key: format!("num-{id}"),
                threshold: i as i64,
            });
        }
        let mut prereq_count = 0;
        for j in 0..i {
            if prereq_count < 4 && rng.below(100) < density {
                nd = nd.prereq(format!("n{j:03}"));
                prereq_count += 1;
            }
        }
        nodes.push(nd);
    }

    // Seperlima kasus: anggaran kurang satu dari total.
    let tight = seed % 5 == 0 && total_cost > 1;
    let budget = if tight { total_cost - 1 } else { total_cost };
    let dag = PlanDag::new(nodes, budget);
    if tight {
        let errors = dag.validate().unwrap_err();
        assert!(
            errors.iter().any(|e| matches!(
                e,
                ValidationError::BudgetExceeded { total, budget: b }
                    if *total == total_cost && *b == budget
            )),
            "seed {seed}: diharapkan BudgetExceeded, dapat {errors:?}"
        );
        return;
    }
    let plan = dag.validate().unwrap();
    assert_eq!(plan.total_cost(), total_cost, "seed {seed}");

    // Urutan topologis menghormati semua prasyarat.
    let position: BTreeMap<&str, usize> = plan
        .topo_order()
        .iter()
        .enumerate()
        .map(|(i, id)| (id.as_str(), i))
        .collect();
    assert_eq!(position.len(), n, "seed {seed}");
    for nd in plan.nodes() {
        for p in &nd.prereqs {
            assert!(
                position[p.as_str()] < position[nd.id.as_str()],
                "seed {seed}"
            );
        }
    }

    // Eksekusi mengikuti urutan: ready selalu sah.
    let mut completed: BTreeSet<String> = BTreeSet::new();
    for id in plan.topo_order() {
        let ready = plan.ready(&completed);
        assert!(ready.contains(id), "seed {seed}: {id} harus siap");
        for r in &ready {
            let nd = plan.node(r).unwrap();
            assert!(
                nd.prereqs.iter().all(|p| completed.contains(p)),
                "seed {seed}: ready {r} prasyarat belum selesai"
            );
        }
        completed.insert(id.clone());
    }
    assert!(plan.is_complete(&completed), "seed {seed}");
    assert_eq!(plan.remaining_cost(&completed), 0, "seed {seed}");

    // Injeksi false-success independen: pola seed menentukan
    // node mana yang nilainya dirusak pada read-back.
    let mut values: BTreeMap<String, String> = BTreeMap::new();
    let mut injected: BTreeSet<String> = BTreeSet::new();
    for (i, nd) in plan.nodes().iter().enumerate() {
        if (i as u64 * 7 + seed) % 11 == 0 {
            values.insert(format!("k-{}", nd.id), "rusak".to_string());
            injected.insert(nd.id.clone());
        } else {
            values.insert(format!("k-{}", nd.id), "ok".to_string());
        }
        values.insert(format!("num-{}", nd.id), "1000".to_string());
    }
    let claims: BTreeMap<String, bool> = plan
        .nodes()
        .iter()
        .map(|nd| (nd.id.clone(), true))
        .collect();
    let observation = Observation::new(values, 3);
    let report = plan.verify_claims(&claims, &observation, 3);
    let detected: BTreeSet<String> = report.false_successes.iter().cloned().collect();
    assert_eq!(
        detected, injected,
        "seed {seed}: false-success harus persis injeksi"
    );
    assert_eq!(report.verified.len(), n - injected.len(), "seed {seed}");

    // Invalidasi = injeksi + keturunan selesai mereka, tidak lebih.
    let invalid = plan.invalidated(&completed, &observation);
    let mut expected_invalid: BTreeSet<String> = BTreeSet::new();
    for id in &injected {
        expected_invalid.insert(id.clone());
        expected_invalid.extend(plan.descendants(id));
    }
    assert_eq!(invalid, expected_invalid, "seed {seed}: invalidasi");

    // Kunci kanonik stabil terhadap pembalikan urutan node.
    let mut shuffled = plan.plan().clone();
    shuffled.nodes.reverse();
    assert_eq!(
        shuffled.canonical_key(),
        plan.plan().canonical_key(),
        "seed {seed}"
    );
    let revalidated = shuffled.validate().unwrap();
    assert_eq!(revalidated.topo_order(), plan.topo_order(), "seed {seed}");
}

/// Keluarga B: matriks predikat. Jenis predikat dan skenario
/// keadaan diturunkan dari seed; hasil yang diharapkan ditulis
/// eksplisit per kombinasi di tabel tes, bukan dari evaluator.
fn corpus_predikat(seed: u64) {
    let kind = seed % 7;
    let scenario = (seed / 7) % 4;
    let t = (seed % 50) as i64;
    let (predicate, observed, expected): (Predicate, Option<String>, bool) = match (kind, scenario)
    {
        (0, 0) => (
            Predicate::Exists { key: "k".into() },
            Some("v".into()),
            true,
        ),
        (0, 1) => (Predicate::Exists { key: "k".into() }, None, false),
        (0, 2) => (Predicate::Exists { key: "k".into() }, Some("".into()), true),
        (0, _) => (Predicate::Exists { key: "k".into() }, None, false),
        (1, 0) => (Predicate::Absent { key: "k".into() }, None, true),
        (1, 1) => (
            Predicate::Absent { key: "k".into() },
            Some("v".into()),
            false,
        ),
        (1, 2) => (
            Predicate::Absent { key: "k".into() },
            Some("".into()),
            false,
        ),
        (1, _) => (Predicate::Absent { key: "k".into() }, None, true),
        (2, 0) => (eq("k", "ok"), Some("ok".into()), true),
        (2, 1) => (eq("k", "ok"), Some("lain".into()), false),
        (2, 2) => (eq("k", "ok"), None, false),
        (2, _) => (eq("k", "ok"), Some("OK".into()), false),
        (3, 0) => (
            Predicate::NotEquals {
                key: "k".into(),
                value: "ok".into(),
            },
            Some("lain".into()),
            true,
        ),
        (3, 1) => (
            Predicate::NotEquals {
                key: "k".into(),
                value: "ok".into(),
            },
            Some("ok".into()),
            false,
        ),
        (3, 2) => (
            Predicate::NotEquals {
                key: "k".into(),
                value: "ok".into(),
            },
            None,
            false,
        ),
        (3, _) => (
            Predicate::NotEquals {
                key: "k".into(),
                value: "ok".into(),
            },
            Some("".into()),
            true,
        ),
        (4, 0) => (
            Predicate::NumericAtLeast {
                key: "k".into(),
                threshold: t,
            },
            Some(t.to_string()),
            true,
        ),
        (4, 1) => (
            Predicate::NumericAtLeast {
                key: "k".into(),
                threshold: t,
            },
            Some((t - 1).to_string()),
            false,
        ),
        (4, 2) => (
            Predicate::NumericAtLeast {
                key: "k".into(),
                threshold: t,
            },
            None,
            false,
        ),
        (4, _) => (
            Predicate::NumericAtLeast {
                key: "k".into(),
                threshold: t,
            },
            Some("bukan-angka".into()),
            false,
        ),
        (5, 0) => (
            Predicate::NumericAtMost {
                key: "k".into(),
                threshold: t,
            },
            Some(t.to_string()),
            true,
        ),
        (5, 1) => (
            Predicate::NumericAtMost {
                key: "k".into(),
                threshold: t,
            },
            Some((t + 1).to_string()),
            false,
        ),
        (5, 2) => (
            Predicate::NumericAtMost {
                key: "k".into(),
                threshold: t,
            },
            Some((t - 100).to_string()),
            true,
        ),
        (5, _) => (
            Predicate::NumericAtMost {
                key: "k".into(),
                threshold: t,
            },
            Some("12x".into()),
            false,
        ),
        (6, 0) => (
            Predicate::TextContains {
                key: "k".into(),
                needle: "semar".into(),
            },
            Some("halo semar dunia".into()),
            true,
        ),
        (6, 1) => (
            Predicate::TextContains {
                key: "k".into(),
                needle: "semar".into(),
            },
            Some("halo dunia".into()),
            false,
        ),
        (6, 2) => (
            Predicate::TextContains {
                key: "k".into(),
                needle: "semar".into(),
            },
            None,
            false,
        ),
        (_, _) => (
            Predicate::TextContains {
                key: "k".into(),
                needle: "semar".into(),
            },
            Some("SEMAR".into()),
            false,
        ),
    };
    let mut values = BTreeMap::new();
    if let Some(v) = &observed {
        values.insert("k".to_string(), v.clone());
    }
    // Kunci pengganggu tidak boleh memengaruhi vonis.
    values.insert("pengganggu".to_string(), format!("seed-{seed}"));
    let outcome = predicate.evaluate(&values);
    assert_eq!(
        outcome.passed,
        expected,
        "seed {seed}: {} terhadap {observed:?}",
        predicate.canonical()
    );
    assert_eq!(outcome.observed, observed, "seed {seed}");
    assert!(!outcome.reason.is_empty(), "seed {seed}");
    assert!(predicate.canonical().contains('k'), "seed {seed}");
    assert_eq!(predicate.key(), "k", "seed {seed}");
}

/// Keluarga C: variasi Best-of-N. Kandidat campuran valid,
/// invalid, luar anggaran, siklus, dan kembaran identik.
/// Pemenang harus valid, peringkat konsisten, dan pilihan sama
/// sesudah kandidat dirotasi/dibalik (deterministik).
fn corpus_bestn(seed: u64) {
    let mut rng = Rng::new(seed.wrapping_mul(0x9e37_79b9));
    let base_cost = 1 + rng.below(5);
    let extra_cost = rng.below(9);
    let mut candidates = vec![
        candidate(
            "dasar",
            vec![
                node("a", &[], base_cost),
                node("b", &["a"], base_cost),
                node("c", &["b"], base_cost),
            ],
            100,
        ),
        candidate("ringkas", vec![node("a", &[], base_cost + extra_cost)], 100),
        candidate(
            "mahal",
            vec![
                node("a", &[], base_cost + 10),
                node("b", &["a"], base_cost + 10),
            ],
            100,
        ),
        candidate("tanpa-predikat", vec![Node::new("a", "aksi", 0)], 100),
        candidate("luar-anggaran", vec![node("a", &[], 50)], 10),
        candidate(
            "siklus",
            vec![node("a", &["b"], 1), node("b", &["a"], 1)],
            100,
        ),
    ];
    if seed % 4 == 0 {
        // Kembaran identik dengan "ringkas": tie-break nama.
        candidates.push(candidate(
            "aaa-kembaran",
            vec![node("a", &[], base_cost + extra_cost)],
            100,
        ));
    }
    if seed % 13 == 0 {
        // Semua invalid: tidak ada pemenang.
        let only_invalid: Vec<Candidate> = candidates
            .iter()
            .filter(|c| !score_candidate(c).valid)
            .cloned()
            .collect();
        assert!(!only_invalid.is_empty(), "seed {seed}");
        assert!(choose_best(&only_invalid).is_none(), "seed {seed}");
        return;
    }

    let choice = choose_best(&candidates).unwrap();
    assert!(choice.score.valid, "seed {seed}: pemenang harus valid");
    assert_eq!(candidates[choice.index].name, choice.name, "seed {seed}");
    assert_eq!(choice.ranking.len(), candidates.len(), "seed {seed}");
    assert_eq!(choice.ranking[0].name, choice.name, "seed {seed}");
    // Invalid selalu di belakang valid pada peringkat.
    let first_invalid = choice.ranking.iter().position(|s| !s.valid);
    if let Some(pos) = first_invalid {
        assert!(
            choice.ranking[pos..].iter().all(|s| !s.valid),
            "seed {seed}: peringkat invalid menyela valid"
        );
    }
    // Pemenang tidak kalah dari kandidat valid mana pun menurut
    // urutan spesifikasi: node, lalu biaya (cakupan semua penuh
    // pada kandidat valid di corpus ini).
    for c in &candidates {
        let s = score_candidate(c);
        if s.valid {
            assert!(
                (choice.score.node_count, choice.score.total_cost) <= (s.node_count, s.total_cost),
                "seed {seed}: pemenang {} kalah dari {}",
                choice.name,
                s.name
            );
        }
    }
    if seed % 4 == 0 {
        assert_eq!(choice.name, "aaa-kembaran", "seed {seed}: tie-break nama");
    }

    // Deterministik terhadap rotasi dan pembalikan urutan.
    let rotate = (seed as usize) % candidates.len();
    let mut rotated = candidates.clone();
    rotated.rotate_left(rotate);
    assert_eq!(
        choose_best(&rotated).unwrap().name,
        choice.name,
        "seed {seed}"
    );
    let mut reversed = candidates;
    reversed.reverse();
    assert_eq!(
        choose_best(&reversed).unwrap().name,
        choice.name,
        "seed {seed}"
    );
}

/// Keluarga D: pola replan/loop. Empat pola bergiliran menurut
/// seed: gagal berulang tanpa kemajuan, gagal dengan kemajuan,
/// replan proaktif anggaran/bukti, dan detektor loop langsung.
fn corpus_replan(seed: u64) {
    let pattern = seed % 4;
    let len = 2 + (seed % 5) as usize;
    match pattern {
        0 => {
            // Gagal identik berulang: Replan 1, Replan 2, lalu
            // GiveUp; diagnosis loop muncul pada kegagalan ke-3.
            let plan = chain_plan(len, 100);
            let mut session = ReplanSession::new();
            let none = BTreeSet::new();
            let obs = Observation::empty(1);
            let failures = 3 + (seed % 4) as usize;
            for i in 0..failures {
                let decision = session.on_failure(&plan, "n0", true, &none, &obs, 1, 0, false);
                match (i, &decision) {
                    (0, ReplanDecision::Replan { attempt: 1, .. }) => {}
                    (1, ReplanDecision::Replan { attempt: 2, .. }) => {}
                    (_, ReplanDecision::GiveUp { diagnoses }) => {
                        assert!(
                            diagnoses.iter().any(|d| d.class_name() == "loop"),
                            "seed {seed}: GiveUp harus berdiagnosis loop"
                        );
                    }
                    _ => panic!("seed {seed} kegagalan {i}: {decision:?}"),
                }
            }
            assert_eq!(session.replans_used(), MAX_REPLANS, "seed {seed}");
        }
        1 => {
            // Kemajuan di antara kegagalan: tidak ada diagnosis
            // loop, tetapi batas replan tetap berlaku.
            let plan = chain_plan(len, 100);
            let mut session = ReplanSession::new();
            let none = BTreeSet::new();
            for i in 0..4u64 {
                let mut values = BTreeMap::new();
                values.insert("penanda".to_string(), i.to_string());
                let obs = Observation::new(values, 1);
                let decision = session.on_failure(&plan, "n0", true, &none, &obs, 1, 0, true);
                let diagnoses = match &decision {
                    ReplanDecision::Replan { diagnoses, .. } => diagnoses,
                    ReplanDecision::GiveUp { diagnoses } => diagnoses,
                    other => panic!("seed {seed}: {other:?}"),
                };
                assert!(
                    diagnoses.iter().all(|d| d.class_name() != "loop"),
                    "seed {seed}: kemajuan tidak boleh dituduh loop"
                );
            }
            assert_eq!(session.replans_used(), MAX_REPLANS, "seed {seed}");
        }
        2 => {
            // Proaktif: anggaran habis atau bukti gugur sesudah
            // subgoal sukses meminta replan sebelum gagal lagi.
            let budget = len as u64;
            let plan = chain_plan(len, budget);
            let mut session = ReplanSession::new();
            let completed: BTreeSet<String> = ["n0"].iter().map(|s| s.to_string()).collect();
            if seed % 8 == 2 {
                // Bukti n0 gugur.
                let mut values = BTreeMap::new();
                values.insert("k-n0".to_string(), "berubah".to_string());
                match session.after_subgoal(&plan, &completed, &Observation::new(values, 1), 1) {
                    ReplanDecision::Replan { diagnoses, .. } => assert!(
                        diagnoses.iter().any(|d| d.class_name() == "bukti-gugur"),
                        "seed {seed}"
                    ),
                    other => panic!("seed {seed}: {other:?}"),
                }
            } else {
                // Terpakai penuh padahal sisa node masih ada.
                let obs = obs_ok(&["n0"], 1);
                match session.after_subgoal(&plan, &completed, &obs, budget) {
                    ReplanDecision::Replan { diagnoses, .. } => assert!(
                        diagnoses.iter().any(|d| d.class_name() == "anggaran-habis"),
                        "seed {seed}"
                    ),
                    other => panic!("seed {seed}: {other:?}"),
                }
            }
            // Sesi sehat pada keadaan yang sama: Continue/Done.
            let mut healthy = ReplanSession::new();
            let obs = obs_ok(&["n0"], 1);
            assert_eq!(
                healthy.after_subgoal(&plan, &completed, &obs, 1),
                ReplanDecision::Continue,
                "seed {seed}"
            );
        }
        _ => {
            // Detektor langsung: bolak-balik, sidik berubah, dan
            // ambang jendela bervariasi menurut seed.
            let window = 6 + (seed % 5) as usize;
            // Ambang 4: pada A-B-A-B-A-B masing-masing muncul 3
            // kali, jadi yang terpicu murni pola bolak-baliknya.
            let mut detector = LoopDetector::new(window, 4);
            let a = sig("buka", "jendela", "gagal-jujur", seed);
            let b = sig("tutup", "jendela", "gagal-jujur", seed);
            let mut report = None;
            for s in [a.clone(), b.clone(), a.clone(), b.clone(), a, b] {
                report = detector.record(s, false).or(report);
            }
            let report = report.expect("pola bolak-balik harus terdeteksi");
            assert!(report.alternating, "seed {seed}");

            // Sidik keadaan berbeda tiap kali: bukan loop.
            let mut detector = LoopDetector::new(window, 3);
            for i in 0..window as u64 {
                assert!(
                    detector
                        .record(sig("klik", "tombol", "gagal-jujur", seed + i), false)
                        .is_none(),
                    "seed {seed}: keadaan berubah bukan loop"
                );
            }
            // Reset membersihkan riwayat.
            detector.reset();
            assert_eq!(detector.history_len(), 0, "seed {seed}");
        }
    }
}

macro_rules! corpus {
    ($name:ident, $family:ident, $seed:expr) => {
        #[test]
        fn $name() {
            $family($seed);
        }
    };
}

// Invokasi corpus: setiap seed adalah kasus berbeda yang
// menegaskan sifat terhitung independen di helper-nya.
// Keluarga dag: 2000 kasus ber-seed.
corpus!(corpus_dag_0001, corpus_dag, 1);
corpus!(corpus_dag_0002, corpus_dag, 2);
corpus!(corpus_dag_0003, corpus_dag, 3);
corpus!(corpus_dag_0004, corpus_dag, 4);
corpus!(corpus_dag_0005, corpus_dag, 5);
corpus!(corpus_dag_0006, corpus_dag, 6);
corpus!(corpus_dag_0007, corpus_dag, 7);
corpus!(corpus_dag_0008, corpus_dag, 8);
corpus!(corpus_dag_0009, corpus_dag, 9);
corpus!(corpus_dag_0010, corpus_dag, 10);
corpus!(corpus_dag_0011, corpus_dag, 11);
corpus!(corpus_dag_0012, corpus_dag, 12);
corpus!(corpus_dag_0013, corpus_dag, 13);
corpus!(corpus_dag_0014, corpus_dag, 14);
corpus!(corpus_dag_0015, corpus_dag, 15);
corpus!(corpus_dag_0016, corpus_dag, 16);
corpus!(corpus_dag_0017, corpus_dag, 17);
corpus!(corpus_dag_0018, corpus_dag, 18);
corpus!(corpus_dag_0019, corpus_dag, 19);
corpus!(corpus_dag_0020, corpus_dag, 20);
corpus!(corpus_dag_0021, corpus_dag, 21);
corpus!(corpus_dag_0022, corpus_dag, 22);
corpus!(corpus_dag_0023, corpus_dag, 23);
corpus!(corpus_dag_0024, corpus_dag, 24);
corpus!(corpus_dag_0025, corpus_dag, 25);
corpus!(corpus_dag_0026, corpus_dag, 26);
corpus!(corpus_dag_0027, corpus_dag, 27);
corpus!(corpus_dag_0028, corpus_dag, 28);
corpus!(corpus_dag_0029, corpus_dag, 29);
corpus!(corpus_dag_0030, corpus_dag, 30);
corpus!(corpus_dag_0031, corpus_dag, 31);
corpus!(corpus_dag_0032, corpus_dag, 32);
corpus!(corpus_dag_0033, corpus_dag, 33);
corpus!(corpus_dag_0034, corpus_dag, 34);
corpus!(corpus_dag_0035, corpus_dag, 35);
corpus!(corpus_dag_0036, corpus_dag, 36);
corpus!(corpus_dag_0037, corpus_dag, 37);
corpus!(corpus_dag_0038, corpus_dag, 38);
corpus!(corpus_dag_0039, corpus_dag, 39);
corpus!(corpus_dag_0040, corpus_dag, 40);
corpus!(corpus_dag_0041, corpus_dag, 41);
corpus!(corpus_dag_0042, corpus_dag, 42);
corpus!(corpus_dag_0043, corpus_dag, 43);
corpus!(corpus_dag_0044, corpus_dag, 44);
corpus!(corpus_dag_0045, corpus_dag, 45);
corpus!(corpus_dag_0046, corpus_dag, 46);
corpus!(corpus_dag_0047, corpus_dag, 47);
corpus!(corpus_dag_0048, corpus_dag, 48);
corpus!(corpus_dag_0049, corpus_dag, 49);
corpus!(corpus_dag_0050, corpus_dag, 50);
corpus!(corpus_dag_0051, corpus_dag, 51);
corpus!(corpus_dag_0052, corpus_dag, 52);
corpus!(corpus_dag_0053, corpus_dag, 53);
corpus!(corpus_dag_0054, corpus_dag, 54);
corpus!(corpus_dag_0055, corpus_dag, 55);
corpus!(corpus_dag_0056, corpus_dag, 56);
corpus!(corpus_dag_0057, corpus_dag, 57);
corpus!(corpus_dag_0058, corpus_dag, 58);
corpus!(corpus_dag_0059, corpus_dag, 59);
corpus!(corpus_dag_0060, corpus_dag, 60);
corpus!(corpus_dag_0061, corpus_dag, 61);
corpus!(corpus_dag_0062, corpus_dag, 62);
corpus!(corpus_dag_0063, corpus_dag, 63);
corpus!(corpus_dag_0064, corpus_dag, 64);
corpus!(corpus_dag_0065, corpus_dag, 65);
corpus!(corpus_dag_0066, corpus_dag, 66);
corpus!(corpus_dag_0067, corpus_dag, 67);
corpus!(corpus_dag_0068, corpus_dag, 68);
corpus!(corpus_dag_0069, corpus_dag, 69);
corpus!(corpus_dag_0070, corpus_dag, 70);
corpus!(corpus_dag_0071, corpus_dag, 71);
corpus!(corpus_dag_0072, corpus_dag, 72);
corpus!(corpus_dag_0073, corpus_dag, 73);
corpus!(corpus_dag_0074, corpus_dag, 74);
corpus!(corpus_dag_0075, corpus_dag, 75);
corpus!(corpus_dag_0076, corpus_dag, 76);
corpus!(corpus_dag_0077, corpus_dag, 77);
corpus!(corpus_dag_0078, corpus_dag, 78);
corpus!(corpus_dag_0079, corpus_dag, 79);
corpus!(corpus_dag_0080, corpus_dag, 80);
corpus!(corpus_dag_0081, corpus_dag, 81);
corpus!(corpus_dag_0082, corpus_dag, 82);
corpus!(corpus_dag_0083, corpus_dag, 83);
corpus!(corpus_dag_0084, corpus_dag, 84);
corpus!(corpus_dag_0085, corpus_dag, 85);
corpus!(corpus_dag_0086, corpus_dag, 86);
corpus!(corpus_dag_0087, corpus_dag, 87);
corpus!(corpus_dag_0088, corpus_dag, 88);
corpus!(corpus_dag_0089, corpus_dag, 89);
corpus!(corpus_dag_0090, corpus_dag, 90);
corpus!(corpus_dag_0091, corpus_dag, 91);
corpus!(corpus_dag_0092, corpus_dag, 92);
corpus!(corpus_dag_0093, corpus_dag, 93);
corpus!(corpus_dag_0094, corpus_dag, 94);
corpus!(corpus_dag_0095, corpus_dag, 95);
corpus!(corpus_dag_0096, corpus_dag, 96);
corpus!(corpus_dag_0097, corpus_dag, 97);
corpus!(corpus_dag_0098, corpus_dag, 98);
corpus!(corpus_dag_0099, corpus_dag, 99);
corpus!(corpus_dag_0100, corpus_dag, 100);
corpus!(corpus_dag_0101, corpus_dag, 101);
corpus!(corpus_dag_0102, corpus_dag, 102);
corpus!(corpus_dag_0103, corpus_dag, 103);
corpus!(corpus_dag_0104, corpus_dag, 104);
corpus!(corpus_dag_0105, corpus_dag, 105);
corpus!(corpus_dag_0106, corpus_dag, 106);
corpus!(corpus_dag_0107, corpus_dag, 107);
corpus!(corpus_dag_0108, corpus_dag, 108);
corpus!(corpus_dag_0109, corpus_dag, 109);
corpus!(corpus_dag_0110, corpus_dag, 110);
corpus!(corpus_dag_0111, corpus_dag, 111);
corpus!(corpus_dag_0112, corpus_dag, 112);
corpus!(corpus_dag_0113, corpus_dag, 113);
corpus!(corpus_dag_0114, corpus_dag, 114);
corpus!(corpus_dag_0115, corpus_dag, 115);
corpus!(corpus_dag_0116, corpus_dag, 116);
corpus!(corpus_dag_0117, corpus_dag, 117);
corpus!(corpus_dag_0118, corpus_dag, 118);
corpus!(corpus_dag_0119, corpus_dag, 119);
corpus!(corpus_dag_0120, corpus_dag, 120);
corpus!(corpus_dag_0121, corpus_dag, 121);
corpus!(corpus_dag_0122, corpus_dag, 122);
corpus!(corpus_dag_0123, corpus_dag, 123);
corpus!(corpus_dag_0124, corpus_dag, 124);
corpus!(corpus_dag_0125, corpus_dag, 125);
corpus!(corpus_dag_0126, corpus_dag, 126);
corpus!(corpus_dag_0127, corpus_dag, 127);
corpus!(corpus_dag_0128, corpus_dag, 128);
corpus!(corpus_dag_0129, corpus_dag, 129);
corpus!(corpus_dag_0130, corpus_dag, 130);
corpus!(corpus_dag_0131, corpus_dag, 131);
corpus!(corpus_dag_0132, corpus_dag, 132);
corpus!(corpus_dag_0133, corpus_dag, 133);
corpus!(corpus_dag_0134, corpus_dag, 134);
corpus!(corpus_dag_0135, corpus_dag, 135);
corpus!(corpus_dag_0136, corpus_dag, 136);
corpus!(corpus_dag_0137, corpus_dag, 137);
corpus!(corpus_dag_0138, corpus_dag, 138);
corpus!(corpus_dag_0139, corpus_dag, 139);
corpus!(corpus_dag_0140, corpus_dag, 140);
corpus!(corpus_dag_0141, corpus_dag, 141);
corpus!(corpus_dag_0142, corpus_dag, 142);
corpus!(corpus_dag_0143, corpus_dag, 143);
corpus!(corpus_dag_0144, corpus_dag, 144);
corpus!(corpus_dag_0145, corpus_dag, 145);
corpus!(corpus_dag_0146, corpus_dag, 146);
corpus!(corpus_dag_0147, corpus_dag, 147);
corpus!(corpus_dag_0148, corpus_dag, 148);
corpus!(corpus_dag_0149, corpus_dag, 149);
corpus!(corpus_dag_0150, corpus_dag, 150);
corpus!(corpus_dag_0151, corpus_dag, 151);
corpus!(corpus_dag_0152, corpus_dag, 152);
corpus!(corpus_dag_0153, corpus_dag, 153);
corpus!(corpus_dag_0154, corpus_dag, 154);
corpus!(corpus_dag_0155, corpus_dag, 155);
corpus!(corpus_dag_0156, corpus_dag, 156);
corpus!(corpus_dag_0157, corpus_dag, 157);
corpus!(corpus_dag_0158, corpus_dag, 158);
corpus!(corpus_dag_0159, corpus_dag, 159);
corpus!(corpus_dag_0160, corpus_dag, 160);
corpus!(corpus_dag_0161, corpus_dag, 161);
corpus!(corpus_dag_0162, corpus_dag, 162);
corpus!(corpus_dag_0163, corpus_dag, 163);
corpus!(corpus_dag_0164, corpus_dag, 164);
corpus!(corpus_dag_0165, corpus_dag, 165);
corpus!(corpus_dag_0166, corpus_dag, 166);
corpus!(corpus_dag_0167, corpus_dag, 167);
corpus!(corpus_dag_0168, corpus_dag, 168);
corpus!(corpus_dag_0169, corpus_dag, 169);
corpus!(corpus_dag_0170, corpus_dag, 170);
corpus!(corpus_dag_0171, corpus_dag, 171);
corpus!(corpus_dag_0172, corpus_dag, 172);
corpus!(corpus_dag_0173, corpus_dag, 173);
corpus!(corpus_dag_0174, corpus_dag, 174);
corpus!(corpus_dag_0175, corpus_dag, 175);
corpus!(corpus_dag_0176, corpus_dag, 176);
corpus!(corpus_dag_0177, corpus_dag, 177);
corpus!(corpus_dag_0178, corpus_dag, 178);
corpus!(corpus_dag_0179, corpus_dag, 179);
corpus!(corpus_dag_0180, corpus_dag, 180);
corpus!(corpus_dag_0181, corpus_dag, 181);
corpus!(corpus_dag_0182, corpus_dag, 182);
corpus!(corpus_dag_0183, corpus_dag, 183);
corpus!(corpus_dag_0184, corpus_dag, 184);
corpus!(corpus_dag_0185, corpus_dag, 185);
corpus!(corpus_dag_0186, corpus_dag, 186);
corpus!(corpus_dag_0187, corpus_dag, 187);
corpus!(corpus_dag_0188, corpus_dag, 188);
corpus!(corpus_dag_0189, corpus_dag, 189);
corpus!(corpus_dag_0190, corpus_dag, 190);
corpus!(corpus_dag_0191, corpus_dag, 191);
corpus!(corpus_dag_0192, corpus_dag, 192);
corpus!(corpus_dag_0193, corpus_dag, 193);
corpus!(corpus_dag_0194, corpus_dag, 194);
corpus!(corpus_dag_0195, corpus_dag, 195);
corpus!(corpus_dag_0196, corpus_dag, 196);
corpus!(corpus_dag_0197, corpus_dag, 197);
corpus!(corpus_dag_0198, corpus_dag, 198);
corpus!(corpus_dag_0199, corpus_dag, 199);
corpus!(corpus_dag_0200, corpus_dag, 200);
corpus!(corpus_dag_0201, corpus_dag, 201);
corpus!(corpus_dag_0202, corpus_dag, 202);
corpus!(corpus_dag_0203, corpus_dag, 203);
corpus!(corpus_dag_0204, corpus_dag, 204);
corpus!(corpus_dag_0205, corpus_dag, 205);
corpus!(corpus_dag_0206, corpus_dag, 206);
corpus!(corpus_dag_0207, corpus_dag, 207);
corpus!(corpus_dag_0208, corpus_dag, 208);
corpus!(corpus_dag_0209, corpus_dag, 209);
corpus!(corpus_dag_0210, corpus_dag, 210);
corpus!(corpus_dag_0211, corpus_dag, 211);
corpus!(corpus_dag_0212, corpus_dag, 212);
corpus!(corpus_dag_0213, corpus_dag, 213);
corpus!(corpus_dag_0214, corpus_dag, 214);
corpus!(corpus_dag_0215, corpus_dag, 215);
corpus!(corpus_dag_0216, corpus_dag, 216);
corpus!(corpus_dag_0217, corpus_dag, 217);
corpus!(corpus_dag_0218, corpus_dag, 218);
corpus!(corpus_dag_0219, corpus_dag, 219);
corpus!(corpus_dag_0220, corpus_dag, 220);
corpus!(corpus_dag_0221, corpus_dag, 221);
corpus!(corpus_dag_0222, corpus_dag, 222);
corpus!(corpus_dag_0223, corpus_dag, 223);
corpus!(corpus_dag_0224, corpus_dag, 224);
corpus!(corpus_dag_0225, corpus_dag, 225);
corpus!(corpus_dag_0226, corpus_dag, 226);
corpus!(corpus_dag_0227, corpus_dag, 227);
corpus!(corpus_dag_0228, corpus_dag, 228);
corpus!(corpus_dag_0229, corpus_dag, 229);
corpus!(corpus_dag_0230, corpus_dag, 230);
corpus!(corpus_dag_0231, corpus_dag, 231);
corpus!(corpus_dag_0232, corpus_dag, 232);
corpus!(corpus_dag_0233, corpus_dag, 233);
corpus!(corpus_dag_0234, corpus_dag, 234);
corpus!(corpus_dag_0235, corpus_dag, 235);
corpus!(corpus_dag_0236, corpus_dag, 236);
corpus!(corpus_dag_0237, corpus_dag, 237);
corpus!(corpus_dag_0238, corpus_dag, 238);
corpus!(corpus_dag_0239, corpus_dag, 239);
corpus!(corpus_dag_0240, corpus_dag, 240);
corpus!(corpus_dag_0241, corpus_dag, 241);
corpus!(corpus_dag_0242, corpus_dag, 242);
corpus!(corpus_dag_0243, corpus_dag, 243);
corpus!(corpus_dag_0244, corpus_dag, 244);
corpus!(corpus_dag_0245, corpus_dag, 245);
corpus!(corpus_dag_0246, corpus_dag, 246);
corpus!(corpus_dag_0247, corpus_dag, 247);
corpus!(corpus_dag_0248, corpus_dag, 248);
corpus!(corpus_dag_0249, corpus_dag, 249);
corpus!(corpus_dag_0250, corpus_dag, 250);
corpus!(corpus_dag_0251, corpus_dag, 251);
corpus!(corpus_dag_0252, corpus_dag, 252);
corpus!(corpus_dag_0253, corpus_dag, 253);
corpus!(corpus_dag_0254, corpus_dag, 254);
corpus!(corpus_dag_0255, corpus_dag, 255);
corpus!(corpus_dag_0256, corpus_dag, 256);
corpus!(corpus_dag_0257, corpus_dag, 257);
corpus!(corpus_dag_0258, corpus_dag, 258);
corpus!(corpus_dag_0259, corpus_dag, 259);
corpus!(corpus_dag_0260, corpus_dag, 260);
corpus!(corpus_dag_0261, corpus_dag, 261);
corpus!(corpus_dag_0262, corpus_dag, 262);
corpus!(corpus_dag_0263, corpus_dag, 263);
corpus!(corpus_dag_0264, corpus_dag, 264);
corpus!(corpus_dag_0265, corpus_dag, 265);
corpus!(corpus_dag_0266, corpus_dag, 266);
corpus!(corpus_dag_0267, corpus_dag, 267);
corpus!(corpus_dag_0268, corpus_dag, 268);
corpus!(corpus_dag_0269, corpus_dag, 269);
corpus!(corpus_dag_0270, corpus_dag, 270);
corpus!(corpus_dag_0271, corpus_dag, 271);
corpus!(corpus_dag_0272, corpus_dag, 272);
corpus!(corpus_dag_0273, corpus_dag, 273);
corpus!(corpus_dag_0274, corpus_dag, 274);
corpus!(corpus_dag_0275, corpus_dag, 275);
corpus!(corpus_dag_0276, corpus_dag, 276);
corpus!(corpus_dag_0277, corpus_dag, 277);
corpus!(corpus_dag_0278, corpus_dag, 278);
corpus!(corpus_dag_0279, corpus_dag, 279);
corpus!(corpus_dag_0280, corpus_dag, 280);
corpus!(corpus_dag_0281, corpus_dag, 281);
corpus!(corpus_dag_0282, corpus_dag, 282);
corpus!(corpus_dag_0283, corpus_dag, 283);
corpus!(corpus_dag_0284, corpus_dag, 284);
corpus!(corpus_dag_0285, corpus_dag, 285);
corpus!(corpus_dag_0286, corpus_dag, 286);
corpus!(corpus_dag_0287, corpus_dag, 287);
corpus!(corpus_dag_0288, corpus_dag, 288);
corpus!(corpus_dag_0289, corpus_dag, 289);
corpus!(corpus_dag_0290, corpus_dag, 290);
corpus!(corpus_dag_0291, corpus_dag, 291);
corpus!(corpus_dag_0292, corpus_dag, 292);
corpus!(corpus_dag_0293, corpus_dag, 293);
corpus!(corpus_dag_0294, corpus_dag, 294);
corpus!(corpus_dag_0295, corpus_dag, 295);
corpus!(corpus_dag_0296, corpus_dag, 296);
corpus!(corpus_dag_0297, corpus_dag, 297);
corpus!(corpus_dag_0298, corpus_dag, 298);
corpus!(corpus_dag_0299, corpus_dag, 299);
corpus!(corpus_dag_0300, corpus_dag, 300);
corpus!(corpus_dag_0301, corpus_dag, 301);
corpus!(corpus_dag_0302, corpus_dag, 302);
corpus!(corpus_dag_0303, corpus_dag, 303);
corpus!(corpus_dag_0304, corpus_dag, 304);
corpus!(corpus_dag_0305, corpus_dag, 305);
corpus!(corpus_dag_0306, corpus_dag, 306);
corpus!(corpus_dag_0307, corpus_dag, 307);
corpus!(corpus_dag_0308, corpus_dag, 308);
corpus!(corpus_dag_0309, corpus_dag, 309);
corpus!(corpus_dag_0310, corpus_dag, 310);
corpus!(corpus_dag_0311, corpus_dag, 311);
corpus!(corpus_dag_0312, corpus_dag, 312);
corpus!(corpus_dag_0313, corpus_dag, 313);
corpus!(corpus_dag_0314, corpus_dag, 314);
corpus!(corpus_dag_0315, corpus_dag, 315);
corpus!(corpus_dag_0316, corpus_dag, 316);
corpus!(corpus_dag_0317, corpus_dag, 317);
corpus!(corpus_dag_0318, corpus_dag, 318);
corpus!(corpus_dag_0319, corpus_dag, 319);
corpus!(corpus_dag_0320, corpus_dag, 320);
corpus!(corpus_dag_0321, corpus_dag, 321);
corpus!(corpus_dag_0322, corpus_dag, 322);
corpus!(corpus_dag_0323, corpus_dag, 323);
corpus!(corpus_dag_0324, corpus_dag, 324);
corpus!(corpus_dag_0325, corpus_dag, 325);
corpus!(corpus_dag_0326, corpus_dag, 326);
corpus!(corpus_dag_0327, corpus_dag, 327);
corpus!(corpus_dag_0328, corpus_dag, 328);
corpus!(corpus_dag_0329, corpus_dag, 329);
corpus!(corpus_dag_0330, corpus_dag, 330);
corpus!(corpus_dag_0331, corpus_dag, 331);
corpus!(corpus_dag_0332, corpus_dag, 332);
corpus!(corpus_dag_0333, corpus_dag, 333);
corpus!(corpus_dag_0334, corpus_dag, 334);
corpus!(corpus_dag_0335, corpus_dag, 335);
corpus!(corpus_dag_0336, corpus_dag, 336);
corpus!(corpus_dag_0337, corpus_dag, 337);
corpus!(corpus_dag_0338, corpus_dag, 338);
corpus!(corpus_dag_0339, corpus_dag, 339);
corpus!(corpus_dag_0340, corpus_dag, 340);
corpus!(corpus_dag_0341, corpus_dag, 341);
corpus!(corpus_dag_0342, corpus_dag, 342);
corpus!(corpus_dag_0343, corpus_dag, 343);
corpus!(corpus_dag_0344, corpus_dag, 344);
corpus!(corpus_dag_0345, corpus_dag, 345);
corpus!(corpus_dag_0346, corpus_dag, 346);
corpus!(corpus_dag_0347, corpus_dag, 347);
corpus!(corpus_dag_0348, corpus_dag, 348);
corpus!(corpus_dag_0349, corpus_dag, 349);
corpus!(corpus_dag_0350, corpus_dag, 350);
corpus!(corpus_dag_0351, corpus_dag, 351);
corpus!(corpus_dag_0352, corpus_dag, 352);
corpus!(corpus_dag_0353, corpus_dag, 353);
corpus!(corpus_dag_0354, corpus_dag, 354);
corpus!(corpus_dag_0355, corpus_dag, 355);
corpus!(corpus_dag_0356, corpus_dag, 356);
corpus!(corpus_dag_0357, corpus_dag, 357);
corpus!(corpus_dag_0358, corpus_dag, 358);
corpus!(corpus_dag_0359, corpus_dag, 359);
corpus!(corpus_dag_0360, corpus_dag, 360);
corpus!(corpus_dag_0361, corpus_dag, 361);
corpus!(corpus_dag_0362, corpus_dag, 362);
corpus!(corpus_dag_0363, corpus_dag, 363);
corpus!(corpus_dag_0364, corpus_dag, 364);
corpus!(corpus_dag_0365, corpus_dag, 365);
corpus!(corpus_dag_0366, corpus_dag, 366);
corpus!(corpus_dag_0367, corpus_dag, 367);
corpus!(corpus_dag_0368, corpus_dag, 368);
corpus!(corpus_dag_0369, corpus_dag, 369);
corpus!(corpus_dag_0370, corpus_dag, 370);
corpus!(corpus_dag_0371, corpus_dag, 371);
corpus!(corpus_dag_0372, corpus_dag, 372);
corpus!(corpus_dag_0373, corpus_dag, 373);
corpus!(corpus_dag_0374, corpus_dag, 374);
corpus!(corpus_dag_0375, corpus_dag, 375);
corpus!(corpus_dag_0376, corpus_dag, 376);
corpus!(corpus_dag_0377, corpus_dag, 377);
corpus!(corpus_dag_0378, corpus_dag, 378);
corpus!(corpus_dag_0379, corpus_dag, 379);
corpus!(corpus_dag_0380, corpus_dag, 380);
corpus!(corpus_dag_0381, corpus_dag, 381);
corpus!(corpus_dag_0382, corpus_dag, 382);
corpus!(corpus_dag_0383, corpus_dag, 383);
corpus!(corpus_dag_0384, corpus_dag, 384);
corpus!(corpus_dag_0385, corpus_dag, 385);
corpus!(corpus_dag_0386, corpus_dag, 386);
corpus!(corpus_dag_0387, corpus_dag, 387);
corpus!(corpus_dag_0388, corpus_dag, 388);
corpus!(corpus_dag_0389, corpus_dag, 389);
corpus!(corpus_dag_0390, corpus_dag, 390);
corpus!(corpus_dag_0391, corpus_dag, 391);
corpus!(corpus_dag_0392, corpus_dag, 392);
corpus!(corpus_dag_0393, corpus_dag, 393);
corpus!(corpus_dag_0394, corpus_dag, 394);
corpus!(corpus_dag_0395, corpus_dag, 395);
corpus!(corpus_dag_0396, corpus_dag, 396);
corpus!(corpus_dag_0397, corpus_dag, 397);
corpus!(corpus_dag_0398, corpus_dag, 398);
corpus!(corpus_dag_0399, corpus_dag, 399);
corpus!(corpus_dag_0400, corpus_dag, 400);
corpus!(corpus_dag_0401, corpus_dag, 401);
corpus!(corpus_dag_0402, corpus_dag, 402);
corpus!(corpus_dag_0403, corpus_dag, 403);
corpus!(corpus_dag_0404, corpus_dag, 404);
corpus!(corpus_dag_0405, corpus_dag, 405);
corpus!(corpus_dag_0406, corpus_dag, 406);
corpus!(corpus_dag_0407, corpus_dag, 407);
corpus!(corpus_dag_0408, corpus_dag, 408);
corpus!(corpus_dag_0409, corpus_dag, 409);
corpus!(corpus_dag_0410, corpus_dag, 410);
corpus!(corpus_dag_0411, corpus_dag, 411);
corpus!(corpus_dag_0412, corpus_dag, 412);
corpus!(corpus_dag_0413, corpus_dag, 413);
corpus!(corpus_dag_0414, corpus_dag, 414);
corpus!(corpus_dag_0415, corpus_dag, 415);
corpus!(corpus_dag_0416, corpus_dag, 416);
corpus!(corpus_dag_0417, corpus_dag, 417);
corpus!(corpus_dag_0418, corpus_dag, 418);
corpus!(corpus_dag_0419, corpus_dag, 419);
corpus!(corpus_dag_0420, corpus_dag, 420);
corpus!(corpus_dag_0421, corpus_dag, 421);
corpus!(corpus_dag_0422, corpus_dag, 422);
corpus!(corpus_dag_0423, corpus_dag, 423);
corpus!(corpus_dag_0424, corpus_dag, 424);
corpus!(corpus_dag_0425, corpus_dag, 425);
corpus!(corpus_dag_0426, corpus_dag, 426);
corpus!(corpus_dag_0427, corpus_dag, 427);
corpus!(corpus_dag_0428, corpus_dag, 428);
corpus!(corpus_dag_0429, corpus_dag, 429);
corpus!(corpus_dag_0430, corpus_dag, 430);
corpus!(corpus_dag_0431, corpus_dag, 431);
corpus!(corpus_dag_0432, corpus_dag, 432);
corpus!(corpus_dag_0433, corpus_dag, 433);
corpus!(corpus_dag_0434, corpus_dag, 434);
corpus!(corpus_dag_0435, corpus_dag, 435);
corpus!(corpus_dag_0436, corpus_dag, 436);
corpus!(corpus_dag_0437, corpus_dag, 437);
corpus!(corpus_dag_0438, corpus_dag, 438);
corpus!(corpus_dag_0439, corpus_dag, 439);
corpus!(corpus_dag_0440, corpus_dag, 440);
corpus!(corpus_dag_0441, corpus_dag, 441);
corpus!(corpus_dag_0442, corpus_dag, 442);
corpus!(corpus_dag_0443, corpus_dag, 443);
corpus!(corpus_dag_0444, corpus_dag, 444);
corpus!(corpus_dag_0445, corpus_dag, 445);
corpus!(corpus_dag_0446, corpus_dag, 446);
corpus!(corpus_dag_0447, corpus_dag, 447);
corpus!(corpus_dag_0448, corpus_dag, 448);
corpus!(corpus_dag_0449, corpus_dag, 449);
corpus!(corpus_dag_0450, corpus_dag, 450);
corpus!(corpus_dag_0451, corpus_dag, 451);
corpus!(corpus_dag_0452, corpus_dag, 452);
corpus!(corpus_dag_0453, corpus_dag, 453);
corpus!(corpus_dag_0454, corpus_dag, 454);
corpus!(corpus_dag_0455, corpus_dag, 455);
corpus!(corpus_dag_0456, corpus_dag, 456);
corpus!(corpus_dag_0457, corpus_dag, 457);
corpus!(corpus_dag_0458, corpus_dag, 458);
corpus!(corpus_dag_0459, corpus_dag, 459);
corpus!(corpus_dag_0460, corpus_dag, 460);
corpus!(corpus_dag_0461, corpus_dag, 461);
corpus!(corpus_dag_0462, corpus_dag, 462);
corpus!(corpus_dag_0463, corpus_dag, 463);
corpus!(corpus_dag_0464, corpus_dag, 464);
corpus!(corpus_dag_0465, corpus_dag, 465);
corpus!(corpus_dag_0466, corpus_dag, 466);
corpus!(corpus_dag_0467, corpus_dag, 467);
corpus!(corpus_dag_0468, corpus_dag, 468);
corpus!(corpus_dag_0469, corpus_dag, 469);
corpus!(corpus_dag_0470, corpus_dag, 470);
corpus!(corpus_dag_0471, corpus_dag, 471);
corpus!(corpus_dag_0472, corpus_dag, 472);
corpus!(corpus_dag_0473, corpus_dag, 473);
corpus!(corpus_dag_0474, corpus_dag, 474);
corpus!(corpus_dag_0475, corpus_dag, 475);
corpus!(corpus_dag_0476, corpus_dag, 476);
corpus!(corpus_dag_0477, corpus_dag, 477);
corpus!(corpus_dag_0478, corpus_dag, 478);
corpus!(corpus_dag_0479, corpus_dag, 479);
corpus!(corpus_dag_0480, corpus_dag, 480);
corpus!(corpus_dag_0481, corpus_dag, 481);
corpus!(corpus_dag_0482, corpus_dag, 482);
corpus!(corpus_dag_0483, corpus_dag, 483);
corpus!(corpus_dag_0484, corpus_dag, 484);
corpus!(corpus_dag_0485, corpus_dag, 485);
corpus!(corpus_dag_0486, corpus_dag, 486);
corpus!(corpus_dag_0487, corpus_dag, 487);
corpus!(corpus_dag_0488, corpus_dag, 488);
corpus!(corpus_dag_0489, corpus_dag, 489);
corpus!(corpus_dag_0490, corpus_dag, 490);
corpus!(corpus_dag_0491, corpus_dag, 491);
corpus!(corpus_dag_0492, corpus_dag, 492);
corpus!(corpus_dag_0493, corpus_dag, 493);
corpus!(corpus_dag_0494, corpus_dag, 494);
corpus!(corpus_dag_0495, corpus_dag, 495);
corpus!(corpus_dag_0496, corpus_dag, 496);
corpus!(corpus_dag_0497, corpus_dag, 497);
corpus!(corpus_dag_0498, corpus_dag, 498);
corpus!(corpus_dag_0499, corpus_dag, 499);
corpus!(corpus_dag_0500, corpus_dag, 500);
corpus!(corpus_dag_0501, corpus_dag, 501);
corpus!(corpus_dag_0502, corpus_dag, 502);
corpus!(corpus_dag_0503, corpus_dag, 503);
corpus!(corpus_dag_0504, corpus_dag, 504);
corpus!(corpus_dag_0505, corpus_dag, 505);
corpus!(corpus_dag_0506, corpus_dag, 506);
corpus!(corpus_dag_0507, corpus_dag, 507);
corpus!(corpus_dag_0508, corpus_dag, 508);
corpus!(corpus_dag_0509, corpus_dag, 509);
corpus!(corpus_dag_0510, corpus_dag, 510);
corpus!(corpus_dag_0511, corpus_dag, 511);
corpus!(corpus_dag_0512, corpus_dag, 512);
corpus!(corpus_dag_0513, corpus_dag, 513);
corpus!(corpus_dag_0514, corpus_dag, 514);
corpus!(corpus_dag_0515, corpus_dag, 515);
corpus!(corpus_dag_0516, corpus_dag, 516);
corpus!(corpus_dag_0517, corpus_dag, 517);
corpus!(corpus_dag_0518, corpus_dag, 518);
corpus!(corpus_dag_0519, corpus_dag, 519);
corpus!(corpus_dag_0520, corpus_dag, 520);
corpus!(corpus_dag_0521, corpus_dag, 521);
corpus!(corpus_dag_0522, corpus_dag, 522);
corpus!(corpus_dag_0523, corpus_dag, 523);
corpus!(corpus_dag_0524, corpus_dag, 524);
corpus!(corpus_dag_0525, corpus_dag, 525);
corpus!(corpus_dag_0526, corpus_dag, 526);
corpus!(corpus_dag_0527, corpus_dag, 527);
corpus!(corpus_dag_0528, corpus_dag, 528);
corpus!(corpus_dag_0529, corpus_dag, 529);
corpus!(corpus_dag_0530, corpus_dag, 530);
corpus!(corpus_dag_0531, corpus_dag, 531);
corpus!(corpus_dag_0532, corpus_dag, 532);
corpus!(corpus_dag_0533, corpus_dag, 533);
corpus!(corpus_dag_0534, corpus_dag, 534);
corpus!(corpus_dag_0535, corpus_dag, 535);
corpus!(corpus_dag_0536, corpus_dag, 536);
corpus!(corpus_dag_0537, corpus_dag, 537);
corpus!(corpus_dag_0538, corpus_dag, 538);
corpus!(corpus_dag_0539, corpus_dag, 539);
corpus!(corpus_dag_0540, corpus_dag, 540);
corpus!(corpus_dag_0541, corpus_dag, 541);
corpus!(corpus_dag_0542, corpus_dag, 542);
corpus!(corpus_dag_0543, corpus_dag, 543);
corpus!(corpus_dag_0544, corpus_dag, 544);
corpus!(corpus_dag_0545, corpus_dag, 545);
corpus!(corpus_dag_0546, corpus_dag, 546);
corpus!(corpus_dag_0547, corpus_dag, 547);
corpus!(corpus_dag_0548, corpus_dag, 548);
corpus!(corpus_dag_0549, corpus_dag, 549);
corpus!(corpus_dag_0550, corpus_dag, 550);
corpus!(corpus_dag_0551, corpus_dag, 551);
corpus!(corpus_dag_0552, corpus_dag, 552);
corpus!(corpus_dag_0553, corpus_dag, 553);
corpus!(corpus_dag_0554, corpus_dag, 554);
corpus!(corpus_dag_0555, corpus_dag, 555);
corpus!(corpus_dag_0556, corpus_dag, 556);
corpus!(corpus_dag_0557, corpus_dag, 557);
corpus!(corpus_dag_0558, corpus_dag, 558);
corpus!(corpus_dag_0559, corpus_dag, 559);
corpus!(corpus_dag_0560, corpus_dag, 560);
corpus!(corpus_dag_0561, corpus_dag, 561);
corpus!(corpus_dag_0562, corpus_dag, 562);
corpus!(corpus_dag_0563, corpus_dag, 563);
corpus!(corpus_dag_0564, corpus_dag, 564);
corpus!(corpus_dag_0565, corpus_dag, 565);
corpus!(corpus_dag_0566, corpus_dag, 566);
corpus!(corpus_dag_0567, corpus_dag, 567);
corpus!(corpus_dag_0568, corpus_dag, 568);
corpus!(corpus_dag_0569, corpus_dag, 569);
corpus!(corpus_dag_0570, corpus_dag, 570);
corpus!(corpus_dag_0571, corpus_dag, 571);
corpus!(corpus_dag_0572, corpus_dag, 572);
corpus!(corpus_dag_0573, corpus_dag, 573);
corpus!(corpus_dag_0574, corpus_dag, 574);
corpus!(corpus_dag_0575, corpus_dag, 575);
corpus!(corpus_dag_0576, corpus_dag, 576);
corpus!(corpus_dag_0577, corpus_dag, 577);
corpus!(corpus_dag_0578, corpus_dag, 578);
corpus!(corpus_dag_0579, corpus_dag, 579);
corpus!(corpus_dag_0580, corpus_dag, 580);
corpus!(corpus_dag_0581, corpus_dag, 581);
corpus!(corpus_dag_0582, corpus_dag, 582);
corpus!(corpus_dag_0583, corpus_dag, 583);
corpus!(corpus_dag_0584, corpus_dag, 584);
corpus!(corpus_dag_0585, corpus_dag, 585);
corpus!(corpus_dag_0586, corpus_dag, 586);
corpus!(corpus_dag_0587, corpus_dag, 587);
corpus!(corpus_dag_0588, corpus_dag, 588);
corpus!(corpus_dag_0589, corpus_dag, 589);
corpus!(corpus_dag_0590, corpus_dag, 590);
corpus!(corpus_dag_0591, corpus_dag, 591);
corpus!(corpus_dag_0592, corpus_dag, 592);
corpus!(corpus_dag_0593, corpus_dag, 593);
corpus!(corpus_dag_0594, corpus_dag, 594);
corpus!(corpus_dag_0595, corpus_dag, 595);
corpus!(corpus_dag_0596, corpus_dag, 596);
corpus!(corpus_dag_0597, corpus_dag, 597);
corpus!(corpus_dag_0598, corpus_dag, 598);
corpus!(corpus_dag_0599, corpus_dag, 599);
corpus!(corpus_dag_0600, corpus_dag, 600);
corpus!(corpus_dag_0601, corpus_dag, 601);
corpus!(corpus_dag_0602, corpus_dag, 602);
corpus!(corpus_dag_0603, corpus_dag, 603);
corpus!(corpus_dag_0604, corpus_dag, 604);
corpus!(corpus_dag_0605, corpus_dag, 605);
corpus!(corpus_dag_0606, corpus_dag, 606);
corpus!(corpus_dag_0607, corpus_dag, 607);
corpus!(corpus_dag_0608, corpus_dag, 608);
corpus!(corpus_dag_0609, corpus_dag, 609);
corpus!(corpus_dag_0610, corpus_dag, 610);
corpus!(corpus_dag_0611, corpus_dag, 611);
corpus!(corpus_dag_0612, corpus_dag, 612);
corpus!(corpus_dag_0613, corpus_dag, 613);
corpus!(corpus_dag_0614, corpus_dag, 614);
corpus!(corpus_dag_0615, corpus_dag, 615);
corpus!(corpus_dag_0616, corpus_dag, 616);
corpus!(corpus_dag_0617, corpus_dag, 617);
corpus!(corpus_dag_0618, corpus_dag, 618);
corpus!(corpus_dag_0619, corpus_dag, 619);
corpus!(corpus_dag_0620, corpus_dag, 620);
corpus!(corpus_dag_0621, corpus_dag, 621);
corpus!(corpus_dag_0622, corpus_dag, 622);
corpus!(corpus_dag_0623, corpus_dag, 623);
corpus!(corpus_dag_0624, corpus_dag, 624);
corpus!(corpus_dag_0625, corpus_dag, 625);
corpus!(corpus_dag_0626, corpus_dag, 626);
corpus!(corpus_dag_0627, corpus_dag, 627);
corpus!(corpus_dag_0628, corpus_dag, 628);
corpus!(corpus_dag_0629, corpus_dag, 629);
corpus!(corpus_dag_0630, corpus_dag, 630);
corpus!(corpus_dag_0631, corpus_dag, 631);
corpus!(corpus_dag_0632, corpus_dag, 632);
corpus!(corpus_dag_0633, corpus_dag, 633);
corpus!(corpus_dag_0634, corpus_dag, 634);
corpus!(corpus_dag_0635, corpus_dag, 635);
corpus!(corpus_dag_0636, corpus_dag, 636);
corpus!(corpus_dag_0637, corpus_dag, 637);
corpus!(corpus_dag_0638, corpus_dag, 638);
corpus!(corpus_dag_0639, corpus_dag, 639);
corpus!(corpus_dag_0640, corpus_dag, 640);
corpus!(corpus_dag_0641, corpus_dag, 641);
corpus!(corpus_dag_0642, corpus_dag, 642);
corpus!(corpus_dag_0643, corpus_dag, 643);
corpus!(corpus_dag_0644, corpus_dag, 644);
corpus!(corpus_dag_0645, corpus_dag, 645);
corpus!(corpus_dag_0646, corpus_dag, 646);
corpus!(corpus_dag_0647, corpus_dag, 647);
corpus!(corpus_dag_0648, corpus_dag, 648);
corpus!(corpus_dag_0649, corpus_dag, 649);
corpus!(corpus_dag_0650, corpus_dag, 650);
corpus!(corpus_dag_0651, corpus_dag, 651);
corpus!(corpus_dag_0652, corpus_dag, 652);
corpus!(corpus_dag_0653, corpus_dag, 653);
corpus!(corpus_dag_0654, corpus_dag, 654);
corpus!(corpus_dag_0655, corpus_dag, 655);
corpus!(corpus_dag_0656, corpus_dag, 656);
corpus!(corpus_dag_0657, corpus_dag, 657);
corpus!(corpus_dag_0658, corpus_dag, 658);
corpus!(corpus_dag_0659, corpus_dag, 659);
corpus!(corpus_dag_0660, corpus_dag, 660);
corpus!(corpus_dag_0661, corpus_dag, 661);
corpus!(corpus_dag_0662, corpus_dag, 662);
corpus!(corpus_dag_0663, corpus_dag, 663);
corpus!(corpus_dag_0664, corpus_dag, 664);
corpus!(corpus_dag_0665, corpus_dag, 665);
corpus!(corpus_dag_0666, corpus_dag, 666);
corpus!(corpus_dag_0667, corpus_dag, 667);
corpus!(corpus_dag_0668, corpus_dag, 668);
corpus!(corpus_dag_0669, corpus_dag, 669);
corpus!(corpus_dag_0670, corpus_dag, 670);
corpus!(corpus_dag_0671, corpus_dag, 671);
corpus!(corpus_dag_0672, corpus_dag, 672);
corpus!(corpus_dag_0673, corpus_dag, 673);
corpus!(corpus_dag_0674, corpus_dag, 674);
corpus!(corpus_dag_0675, corpus_dag, 675);
corpus!(corpus_dag_0676, corpus_dag, 676);
corpus!(corpus_dag_0677, corpus_dag, 677);
corpus!(corpus_dag_0678, corpus_dag, 678);
corpus!(corpus_dag_0679, corpus_dag, 679);
corpus!(corpus_dag_0680, corpus_dag, 680);
corpus!(corpus_dag_0681, corpus_dag, 681);
corpus!(corpus_dag_0682, corpus_dag, 682);
corpus!(corpus_dag_0683, corpus_dag, 683);
corpus!(corpus_dag_0684, corpus_dag, 684);
corpus!(corpus_dag_0685, corpus_dag, 685);
corpus!(corpus_dag_0686, corpus_dag, 686);
corpus!(corpus_dag_0687, corpus_dag, 687);
corpus!(corpus_dag_0688, corpus_dag, 688);
corpus!(corpus_dag_0689, corpus_dag, 689);
corpus!(corpus_dag_0690, corpus_dag, 690);
corpus!(corpus_dag_0691, corpus_dag, 691);
corpus!(corpus_dag_0692, corpus_dag, 692);
corpus!(corpus_dag_0693, corpus_dag, 693);
corpus!(corpus_dag_0694, corpus_dag, 694);
corpus!(corpus_dag_0695, corpus_dag, 695);
corpus!(corpus_dag_0696, corpus_dag, 696);
corpus!(corpus_dag_0697, corpus_dag, 697);
corpus!(corpus_dag_0698, corpus_dag, 698);
corpus!(corpus_dag_0699, corpus_dag, 699);
corpus!(corpus_dag_0700, corpus_dag, 700);
corpus!(corpus_dag_0701, corpus_dag, 701);
corpus!(corpus_dag_0702, corpus_dag, 702);
corpus!(corpus_dag_0703, corpus_dag, 703);
corpus!(corpus_dag_0704, corpus_dag, 704);
corpus!(corpus_dag_0705, corpus_dag, 705);
corpus!(corpus_dag_0706, corpus_dag, 706);
corpus!(corpus_dag_0707, corpus_dag, 707);
corpus!(corpus_dag_0708, corpus_dag, 708);
corpus!(corpus_dag_0709, corpus_dag, 709);
corpus!(corpus_dag_0710, corpus_dag, 710);
corpus!(corpus_dag_0711, corpus_dag, 711);
corpus!(corpus_dag_0712, corpus_dag, 712);
corpus!(corpus_dag_0713, corpus_dag, 713);
corpus!(corpus_dag_0714, corpus_dag, 714);
corpus!(corpus_dag_0715, corpus_dag, 715);
corpus!(corpus_dag_0716, corpus_dag, 716);
corpus!(corpus_dag_0717, corpus_dag, 717);
corpus!(corpus_dag_0718, corpus_dag, 718);
corpus!(corpus_dag_0719, corpus_dag, 719);
corpus!(corpus_dag_0720, corpus_dag, 720);
corpus!(corpus_dag_0721, corpus_dag, 721);
corpus!(corpus_dag_0722, corpus_dag, 722);
corpus!(corpus_dag_0723, corpus_dag, 723);
corpus!(corpus_dag_0724, corpus_dag, 724);
corpus!(corpus_dag_0725, corpus_dag, 725);
corpus!(corpus_dag_0726, corpus_dag, 726);
corpus!(corpus_dag_0727, corpus_dag, 727);
corpus!(corpus_dag_0728, corpus_dag, 728);
corpus!(corpus_dag_0729, corpus_dag, 729);
corpus!(corpus_dag_0730, corpus_dag, 730);
corpus!(corpus_dag_0731, corpus_dag, 731);
corpus!(corpus_dag_0732, corpus_dag, 732);
corpus!(corpus_dag_0733, corpus_dag, 733);
corpus!(corpus_dag_0734, corpus_dag, 734);
corpus!(corpus_dag_0735, corpus_dag, 735);
corpus!(corpus_dag_0736, corpus_dag, 736);
corpus!(corpus_dag_0737, corpus_dag, 737);
corpus!(corpus_dag_0738, corpus_dag, 738);
corpus!(corpus_dag_0739, corpus_dag, 739);
corpus!(corpus_dag_0740, corpus_dag, 740);
corpus!(corpus_dag_0741, corpus_dag, 741);
corpus!(corpus_dag_0742, corpus_dag, 742);
corpus!(corpus_dag_0743, corpus_dag, 743);
corpus!(corpus_dag_0744, corpus_dag, 744);
corpus!(corpus_dag_0745, corpus_dag, 745);
corpus!(corpus_dag_0746, corpus_dag, 746);
corpus!(corpus_dag_0747, corpus_dag, 747);
corpus!(corpus_dag_0748, corpus_dag, 748);
corpus!(corpus_dag_0749, corpus_dag, 749);
corpus!(corpus_dag_0750, corpus_dag, 750);
corpus!(corpus_dag_0751, corpus_dag, 751);
corpus!(corpus_dag_0752, corpus_dag, 752);
corpus!(corpus_dag_0753, corpus_dag, 753);
corpus!(corpus_dag_0754, corpus_dag, 754);
corpus!(corpus_dag_0755, corpus_dag, 755);
corpus!(corpus_dag_0756, corpus_dag, 756);
corpus!(corpus_dag_0757, corpus_dag, 757);
corpus!(corpus_dag_0758, corpus_dag, 758);
corpus!(corpus_dag_0759, corpus_dag, 759);
corpus!(corpus_dag_0760, corpus_dag, 760);
corpus!(corpus_dag_0761, corpus_dag, 761);
corpus!(corpus_dag_0762, corpus_dag, 762);
corpus!(corpus_dag_0763, corpus_dag, 763);
corpus!(corpus_dag_0764, corpus_dag, 764);
corpus!(corpus_dag_0765, corpus_dag, 765);
corpus!(corpus_dag_0766, corpus_dag, 766);
corpus!(corpus_dag_0767, corpus_dag, 767);
corpus!(corpus_dag_0768, corpus_dag, 768);
corpus!(corpus_dag_0769, corpus_dag, 769);
corpus!(corpus_dag_0770, corpus_dag, 770);
corpus!(corpus_dag_0771, corpus_dag, 771);
corpus!(corpus_dag_0772, corpus_dag, 772);
corpus!(corpus_dag_0773, corpus_dag, 773);
corpus!(corpus_dag_0774, corpus_dag, 774);
corpus!(corpus_dag_0775, corpus_dag, 775);
corpus!(corpus_dag_0776, corpus_dag, 776);
corpus!(corpus_dag_0777, corpus_dag, 777);
corpus!(corpus_dag_0778, corpus_dag, 778);
corpus!(corpus_dag_0779, corpus_dag, 779);
corpus!(corpus_dag_0780, corpus_dag, 780);
corpus!(corpus_dag_0781, corpus_dag, 781);
corpus!(corpus_dag_0782, corpus_dag, 782);
corpus!(corpus_dag_0783, corpus_dag, 783);
corpus!(corpus_dag_0784, corpus_dag, 784);
corpus!(corpus_dag_0785, corpus_dag, 785);
corpus!(corpus_dag_0786, corpus_dag, 786);
corpus!(corpus_dag_0787, corpus_dag, 787);
corpus!(corpus_dag_0788, corpus_dag, 788);
corpus!(corpus_dag_0789, corpus_dag, 789);
corpus!(corpus_dag_0790, corpus_dag, 790);
corpus!(corpus_dag_0791, corpus_dag, 791);
corpus!(corpus_dag_0792, corpus_dag, 792);
corpus!(corpus_dag_0793, corpus_dag, 793);
corpus!(corpus_dag_0794, corpus_dag, 794);
corpus!(corpus_dag_0795, corpus_dag, 795);
corpus!(corpus_dag_0796, corpus_dag, 796);
corpus!(corpus_dag_0797, corpus_dag, 797);
corpus!(corpus_dag_0798, corpus_dag, 798);
corpus!(corpus_dag_0799, corpus_dag, 799);
corpus!(corpus_dag_0800, corpus_dag, 800);
corpus!(corpus_dag_0801, corpus_dag, 801);
corpus!(corpus_dag_0802, corpus_dag, 802);
corpus!(corpus_dag_0803, corpus_dag, 803);
corpus!(corpus_dag_0804, corpus_dag, 804);
corpus!(corpus_dag_0805, corpus_dag, 805);
corpus!(corpus_dag_0806, corpus_dag, 806);
corpus!(corpus_dag_0807, corpus_dag, 807);
corpus!(corpus_dag_0808, corpus_dag, 808);
corpus!(corpus_dag_0809, corpus_dag, 809);
corpus!(corpus_dag_0810, corpus_dag, 810);
corpus!(corpus_dag_0811, corpus_dag, 811);
corpus!(corpus_dag_0812, corpus_dag, 812);
corpus!(corpus_dag_0813, corpus_dag, 813);
corpus!(corpus_dag_0814, corpus_dag, 814);
corpus!(corpus_dag_0815, corpus_dag, 815);
corpus!(corpus_dag_0816, corpus_dag, 816);
corpus!(corpus_dag_0817, corpus_dag, 817);
corpus!(corpus_dag_0818, corpus_dag, 818);
corpus!(corpus_dag_0819, corpus_dag, 819);
corpus!(corpus_dag_0820, corpus_dag, 820);
corpus!(corpus_dag_0821, corpus_dag, 821);
corpus!(corpus_dag_0822, corpus_dag, 822);
corpus!(corpus_dag_0823, corpus_dag, 823);
corpus!(corpus_dag_0824, corpus_dag, 824);
corpus!(corpus_dag_0825, corpus_dag, 825);
corpus!(corpus_dag_0826, corpus_dag, 826);
corpus!(corpus_dag_0827, corpus_dag, 827);
corpus!(corpus_dag_0828, corpus_dag, 828);
corpus!(corpus_dag_0829, corpus_dag, 829);
corpus!(corpus_dag_0830, corpus_dag, 830);
corpus!(corpus_dag_0831, corpus_dag, 831);
corpus!(corpus_dag_0832, corpus_dag, 832);
corpus!(corpus_dag_0833, corpus_dag, 833);
corpus!(corpus_dag_0834, corpus_dag, 834);
corpus!(corpus_dag_0835, corpus_dag, 835);
corpus!(corpus_dag_0836, corpus_dag, 836);
corpus!(corpus_dag_0837, corpus_dag, 837);
corpus!(corpus_dag_0838, corpus_dag, 838);
corpus!(corpus_dag_0839, corpus_dag, 839);
corpus!(corpus_dag_0840, corpus_dag, 840);
corpus!(corpus_dag_0841, corpus_dag, 841);
corpus!(corpus_dag_0842, corpus_dag, 842);
corpus!(corpus_dag_0843, corpus_dag, 843);
corpus!(corpus_dag_0844, corpus_dag, 844);
corpus!(corpus_dag_0845, corpus_dag, 845);
corpus!(corpus_dag_0846, corpus_dag, 846);
corpus!(corpus_dag_0847, corpus_dag, 847);
corpus!(corpus_dag_0848, corpus_dag, 848);
corpus!(corpus_dag_0849, corpus_dag, 849);
corpus!(corpus_dag_0850, corpus_dag, 850);
corpus!(corpus_dag_0851, corpus_dag, 851);
corpus!(corpus_dag_0852, corpus_dag, 852);
corpus!(corpus_dag_0853, corpus_dag, 853);
corpus!(corpus_dag_0854, corpus_dag, 854);
corpus!(corpus_dag_0855, corpus_dag, 855);
corpus!(corpus_dag_0856, corpus_dag, 856);
corpus!(corpus_dag_0857, corpus_dag, 857);
corpus!(corpus_dag_0858, corpus_dag, 858);
corpus!(corpus_dag_0859, corpus_dag, 859);
corpus!(corpus_dag_0860, corpus_dag, 860);
corpus!(corpus_dag_0861, corpus_dag, 861);
corpus!(corpus_dag_0862, corpus_dag, 862);
corpus!(corpus_dag_0863, corpus_dag, 863);
corpus!(corpus_dag_0864, corpus_dag, 864);
corpus!(corpus_dag_0865, corpus_dag, 865);
corpus!(corpus_dag_0866, corpus_dag, 866);
corpus!(corpus_dag_0867, corpus_dag, 867);
corpus!(corpus_dag_0868, corpus_dag, 868);
corpus!(corpus_dag_0869, corpus_dag, 869);
corpus!(corpus_dag_0870, corpus_dag, 870);
corpus!(corpus_dag_0871, corpus_dag, 871);
corpus!(corpus_dag_0872, corpus_dag, 872);
corpus!(corpus_dag_0873, corpus_dag, 873);
corpus!(corpus_dag_0874, corpus_dag, 874);
corpus!(corpus_dag_0875, corpus_dag, 875);
corpus!(corpus_dag_0876, corpus_dag, 876);
corpus!(corpus_dag_0877, corpus_dag, 877);
corpus!(corpus_dag_0878, corpus_dag, 878);
corpus!(corpus_dag_0879, corpus_dag, 879);
corpus!(corpus_dag_0880, corpus_dag, 880);
corpus!(corpus_dag_0881, corpus_dag, 881);
corpus!(corpus_dag_0882, corpus_dag, 882);
corpus!(corpus_dag_0883, corpus_dag, 883);
corpus!(corpus_dag_0884, corpus_dag, 884);
corpus!(corpus_dag_0885, corpus_dag, 885);
corpus!(corpus_dag_0886, corpus_dag, 886);
corpus!(corpus_dag_0887, corpus_dag, 887);
corpus!(corpus_dag_0888, corpus_dag, 888);
corpus!(corpus_dag_0889, corpus_dag, 889);
corpus!(corpus_dag_0890, corpus_dag, 890);
corpus!(corpus_dag_0891, corpus_dag, 891);
corpus!(corpus_dag_0892, corpus_dag, 892);
corpus!(corpus_dag_0893, corpus_dag, 893);
corpus!(corpus_dag_0894, corpus_dag, 894);
corpus!(corpus_dag_0895, corpus_dag, 895);
corpus!(corpus_dag_0896, corpus_dag, 896);
corpus!(corpus_dag_0897, corpus_dag, 897);
corpus!(corpus_dag_0898, corpus_dag, 898);
corpus!(corpus_dag_0899, corpus_dag, 899);
corpus!(corpus_dag_0900, corpus_dag, 900);
corpus!(corpus_dag_0901, corpus_dag, 901);
corpus!(corpus_dag_0902, corpus_dag, 902);
corpus!(corpus_dag_0903, corpus_dag, 903);
corpus!(corpus_dag_0904, corpus_dag, 904);
corpus!(corpus_dag_0905, corpus_dag, 905);
corpus!(corpus_dag_0906, corpus_dag, 906);
corpus!(corpus_dag_0907, corpus_dag, 907);
corpus!(corpus_dag_0908, corpus_dag, 908);
corpus!(corpus_dag_0909, corpus_dag, 909);
corpus!(corpus_dag_0910, corpus_dag, 910);
corpus!(corpus_dag_0911, corpus_dag, 911);
corpus!(corpus_dag_0912, corpus_dag, 912);
corpus!(corpus_dag_0913, corpus_dag, 913);
corpus!(corpus_dag_0914, corpus_dag, 914);
corpus!(corpus_dag_0915, corpus_dag, 915);
corpus!(corpus_dag_0916, corpus_dag, 916);
corpus!(corpus_dag_0917, corpus_dag, 917);
corpus!(corpus_dag_0918, corpus_dag, 918);
corpus!(corpus_dag_0919, corpus_dag, 919);
corpus!(corpus_dag_0920, corpus_dag, 920);
corpus!(corpus_dag_0921, corpus_dag, 921);
corpus!(corpus_dag_0922, corpus_dag, 922);
corpus!(corpus_dag_0923, corpus_dag, 923);
corpus!(corpus_dag_0924, corpus_dag, 924);
corpus!(corpus_dag_0925, corpus_dag, 925);
corpus!(corpus_dag_0926, corpus_dag, 926);
corpus!(corpus_dag_0927, corpus_dag, 927);
corpus!(corpus_dag_0928, corpus_dag, 928);
corpus!(corpus_dag_0929, corpus_dag, 929);
corpus!(corpus_dag_0930, corpus_dag, 930);
corpus!(corpus_dag_0931, corpus_dag, 931);
corpus!(corpus_dag_0932, corpus_dag, 932);
corpus!(corpus_dag_0933, corpus_dag, 933);
corpus!(corpus_dag_0934, corpus_dag, 934);
corpus!(corpus_dag_0935, corpus_dag, 935);
corpus!(corpus_dag_0936, corpus_dag, 936);
corpus!(corpus_dag_0937, corpus_dag, 937);
corpus!(corpus_dag_0938, corpus_dag, 938);
corpus!(corpus_dag_0939, corpus_dag, 939);
corpus!(corpus_dag_0940, corpus_dag, 940);
corpus!(corpus_dag_0941, corpus_dag, 941);
corpus!(corpus_dag_0942, corpus_dag, 942);
corpus!(corpus_dag_0943, corpus_dag, 943);
corpus!(corpus_dag_0944, corpus_dag, 944);
corpus!(corpus_dag_0945, corpus_dag, 945);
corpus!(corpus_dag_0946, corpus_dag, 946);
corpus!(corpus_dag_0947, corpus_dag, 947);
corpus!(corpus_dag_0948, corpus_dag, 948);
corpus!(corpus_dag_0949, corpus_dag, 949);
corpus!(corpus_dag_0950, corpus_dag, 950);
corpus!(corpus_dag_0951, corpus_dag, 951);
corpus!(corpus_dag_0952, corpus_dag, 952);
corpus!(corpus_dag_0953, corpus_dag, 953);
corpus!(corpus_dag_0954, corpus_dag, 954);
corpus!(corpus_dag_0955, corpus_dag, 955);
corpus!(corpus_dag_0956, corpus_dag, 956);
corpus!(corpus_dag_0957, corpus_dag, 957);
corpus!(corpus_dag_0958, corpus_dag, 958);
corpus!(corpus_dag_0959, corpus_dag, 959);
corpus!(corpus_dag_0960, corpus_dag, 960);
corpus!(corpus_dag_0961, corpus_dag, 961);
corpus!(corpus_dag_0962, corpus_dag, 962);
corpus!(corpus_dag_0963, corpus_dag, 963);
corpus!(corpus_dag_0964, corpus_dag, 964);
corpus!(corpus_dag_0965, corpus_dag, 965);
corpus!(corpus_dag_0966, corpus_dag, 966);
corpus!(corpus_dag_0967, corpus_dag, 967);
corpus!(corpus_dag_0968, corpus_dag, 968);
corpus!(corpus_dag_0969, corpus_dag, 969);
corpus!(corpus_dag_0970, corpus_dag, 970);
corpus!(corpus_dag_0971, corpus_dag, 971);
corpus!(corpus_dag_0972, corpus_dag, 972);
corpus!(corpus_dag_0973, corpus_dag, 973);
corpus!(corpus_dag_0974, corpus_dag, 974);
corpus!(corpus_dag_0975, corpus_dag, 975);
corpus!(corpus_dag_0976, corpus_dag, 976);
corpus!(corpus_dag_0977, corpus_dag, 977);
corpus!(corpus_dag_0978, corpus_dag, 978);
corpus!(corpus_dag_0979, corpus_dag, 979);
corpus!(corpus_dag_0980, corpus_dag, 980);
corpus!(corpus_dag_0981, corpus_dag, 981);
corpus!(corpus_dag_0982, corpus_dag, 982);
corpus!(corpus_dag_0983, corpus_dag, 983);
corpus!(corpus_dag_0984, corpus_dag, 984);
corpus!(corpus_dag_0985, corpus_dag, 985);
corpus!(corpus_dag_0986, corpus_dag, 986);
corpus!(corpus_dag_0987, corpus_dag, 987);
corpus!(corpus_dag_0988, corpus_dag, 988);
corpus!(corpus_dag_0989, corpus_dag, 989);
corpus!(corpus_dag_0990, corpus_dag, 990);
corpus!(corpus_dag_0991, corpus_dag, 991);
corpus!(corpus_dag_0992, corpus_dag, 992);
corpus!(corpus_dag_0993, corpus_dag, 993);
corpus!(corpus_dag_0994, corpus_dag, 994);
corpus!(corpus_dag_0995, corpus_dag, 995);
corpus!(corpus_dag_0996, corpus_dag, 996);
corpus!(corpus_dag_0997, corpus_dag, 997);
corpus!(corpus_dag_0998, corpus_dag, 998);
corpus!(corpus_dag_0999, corpus_dag, 999);
corpus!(corpus_dag_1000, corpus_dag, 1000);
corpus!(corpus_dag_1001, corpus_dag, 1001);
corpus!(corpus_dag_1002, corpus_dag, 1002);
corpus!(corpus_dag_1003, corpus_dag, 1003);
corpus!(corpus_dag_1004, corpus_dag, 1004);
corpus!(corpus_dag_1005, corpus_dag, 1005);
corpus!(corpus_dag_1006, corpus_dag, 1006);
corpus!(corpus_dag_1007, corpus_dag, 1007);
corpus!(corpus_dag_1008, corpus_dag, 1008);
corpus!(corpus_dag_1009, corpus_dag, 1009);
corpus!(corpus_dag_1010, corpus_dag, 1010);
corpus!(corpus_dag_1011, corpus_dag, 1011);
corpus!(corpus_dag_1012, corpus_dag, 1012);
corpus!(corpus_dag_1013, corpus_dag, 1013);
corpus!(corpus_dag_1014, corpus_dag, 1014);
corpus!(corpus_dag_1015, corpus_dag, 1015);
corpus!(corpus_dag_1016, corpus_dag, 1016);
corpus!(corpus_dag_1017, corpus_dag, 1017);
corpus!(corpus_dag_1018, corpus_dag, 1018);
corpus!(corpus_dag_1019, corpus_dag, 1019);
corpus!(corpus_dag_1020, corpus_dag, 1020);
corpus!(corpus_dag_1021, corpus_dag, 1021);
corpus!(corpus_dag_1022, corpus_dag, 1022);
corpus!(corpus_dag_1023, corpus_dag, 1023);
corpus!(corpus_dag_1024, corpus_dag, 1024);
corpus!(corpus_dag_1025, corpus_dag, 1025);
corpus!(corpus_dag_1026, corpus_dag, 1026);
corpus!(corpus_dag_1027, corpus_dag, 1027);
corpus!(corpus_dag_1028, corpus_dag, 1028);
corpus!(corpus_dag_1029, corpus_dag, 1029);
corpus!(corpus_dag_1030, corpus_dag, 1030);
corpus!(corpus_dag_1031, corpus_dag, 1031);
corpus!(corpus_dag_1032, corpus_dag, 1032);
corpus!(corpus_dag_1033, corpus_dag, 1033);
corpus!(corpus_dag_1034, corpus_dag, 1034);
corpus!(corpus_dag_1035, corpus_dag, 1035);
corpus!(corpus_dag_1036, corpus_dag, 1036);
corpus!(corpus_dag_1037, corpus_dag, 1037);
corpus!(corpus_dag_1038, corpus_dag, 1038);
corpus!(corpus_dag_1039, corpus_dag, 1039);
corpus!(corpus_dag_1040, corpus_dag, 1040);
corpus!(corpus_dag_1041, corpus_dag, 1041);
corpus!(corpus_dag_1042, corpus_dag, 1042);
corpus!(corpus_dag_1043, corpus_dag, 1043);
corpus!(corpus_dag_1044, corpus_dag, 1044);
corpus!(corpus_dag_1045, corpus_dag, 1045);
corpus!(corpus_dag_1046, corpus_dag, 1046);
corpus!(corpus_dag_1047, corpus_dag, 1047);
corpus!(corpus_dag_1048, corpus_dag, 1048);
corpus!(corpus_dag_1049, corpus_dag, 1049);
corpus!(corpus_dag_1050, corpus_dag, 1050);
corpus!(corpus_dag_1051, corpus_dag, 1051);
corpus!(corpus_dag_1052, corpus_dag, 1052);
corpus!(corpus_dag_1053, corpus_dag, 1053);
corpus!(corpus_dag_1054, corpus_dag, 1054);
corpus!(corpus_dag_1055, corpus_dag, 1055);
corpus!(corpus_dag_1056, corpus_dag, 1056);
corpus!(corpus_dag_1057, corpus_dag, 1057);
corpus!(corpus_dag_1058, corpus_dag, 1058);
corpus!(corpus_dag_1059, corpus_dag, 1059);
corpus!(corpus_dag_1060, corpus_dag, 1060);
corpus!(corpus_dag_1061, corpus_dag, 1061);
corpus!(corpus_dag_1062, corpus_dag, 1062);
corpus!(corpus_dag_1063, corpus_dag, 1063);
corpus!(corpus_dag_1064, corpus_dag, 1064);
corpus!(corpus_dag_1065, corpus_dag, 1065);
corpus!(corpus_dag_1066, corpus_dag, 1066);
corpus!(corpus_dag_1067, corpus_dag, 1067);
corpus!(corpus_dag_1068, corpus_dag, 1068);
corpus!(corpus_dag_1069, corpus_dag, 1069);
corpus!(corpus_dag_1070, corpus_dag, 1070);
corpus!(corpus_dag_1071, corpus_dag, 1071);
corpus!(corpus_dag_1072, corpus_dag, 1072);
corpus!(corpus_dag_1073, corpus_dag, 1073);
corpus!(corpus_dag_1074, corpus_dag, 1074);
corpus!(corpus_dag_1075, corpus_dag, 1075);
corpus!(corpus_dag_1076, corpus_dag, 1076);
corpus!(corpus_dag_1077, corpus_dag, 1077);
corpus!(corpus_dag_1078, corpus_dag, 1078);
corpus!(corpus_dag_1079, corpus_dag, 1079);
corpus!(corpus_dag_1080, corpus_dag, 1080);
corpus!(corpus_dag_1081, corpus_dag, 1081);
corpus!(corpus_dag_1082, corpus_dag, 1082);
corpus!(corpus_dag_1083, corpus_dag, 1083);
corpus!(corpus_dag_1084, corpus_dag, 1084);
corpus!(corpus_dag_1085, corpus_dag, 1085);
corpus!(corpus_dag_1086, corpus_dag, 1086);
corpus!(corpus_dag_1087, corpus_dag, 1087);
corpus!(corpus_dag_1088, corpus_dag, 1088);
corpus!(corpus_dag_1089, corpus_dag, 1089);
corpus!(corpus_dag_1090, corpus_dag, 1090);
corpus!(corpus_dag_1091, corpus_dag, 1091);
corpus!(corpus_dag_1092, corpus_dag, 1092);
corpus!(corpus_dag_1093, corpus_dag, 1093);
corpus!(corpus_dag_1094, corpus_dag, 1094);
corpus!(corpus_dag_1095, corpus_dag, 1095);
corpus!(corpus_dag_1096, corpus_dag, 1096);
corpus!(corpus_dag_1097, corpus_dag, 1097);
corpus!(corpus_dag_1098, corpus_dag, 1098);
corpus!(corpus_dag_1099, corpus_dag, 1099);
corpus!(corpus_dag_1100, corpus_dag, 1100);
corpus!(corpus_dag_1101, corpus_dag, 1101);
corpus!(corpus_dag_1102, corpus_dag, 1102);
corpus!(corpus_dag_1103, corpus_dag, 1103);
corpus!(corpus_dag_1104, corpus_dag, 1104);
corpus!(corpus_dag_1105, corpus_dag, 1105);
corpus!(corpus_dag_1106, corpus_dag, 1106);
corpus!(corpus_dag_1107, corpus_dag, 1107);
corpus!(corpus_dag_1108, corpus_dag, 1108);
corpus!(corpus_dag_1109, corpus_dag, 1109);
corpus!(corpus_dag_1110, corpus_dag, 1110);
corpus!(corpus_dag_1111, corpus_dag, 1111);
corpus!(corpus_dag_1112, corpus_dag, 1112);
corpus!(corpus_dag_1113, corpus_dag, 1113);
corpus!(corpus_dag_1114, corpus_dag, 1114);
corpus!(corpus_dag_1115, corpus_dag, 1115);
corpus!(corpus_dag_1116, corpus_dag, 1116);
corpus!(corpus_dag_1117, corpus_dag, 1117);
corpus!(corpus_dag_1118, corpus_dag, 1118);
corpus!(corpus_dag_1119, corpus_dag, 1119);
corpus!(corpus_dag_1120, corpus_dag, 1120);
corpus!(corpus_dag_1121, corpus_dag, 1121);
corpus!(corpus_dag_1122, corpus_dag, 1122);
corpus!(corpus_dag_1123, corpus_dag, 1123);
corpus!(corpus_dag_1124, corpus_dag, 1124);
corpus!(corpus_dag_1125, corpus_dag, 1125);
corpus!(corpus_dag_1126, corpus_dag, 1126);
corpus!(corpus_dag_1127, corpus_dag, 1127);
corpus!(corpus_dag_1128, corpus_dag, 1128);
corpus!(corpus_dag_1129, corpus_dag, 1129);
corpus!(corpus_dag_1130, corpus_dag, 1130);
corpus!(corpus_dag_1131, corpus_dag, 1131);
corpus!(corpus_dag_1132, corpus_dag, 1132);
corpus!(corpus_dag_1133, corpus_dag, 1133);
corpus!(corpus_dag_1134, corpus_dag, 1134);
corpus!(corpus_dag_1135, corpus_dag, 1135);
corpus!(corpus_dag_1136, corpus_dag, 1136);
corpus!(corpus_dag_1137, corpus_dag, 1137);
corpus!(corpus_dag_1138, corpus_dag, 1138);
corpus!(corpus_dag_1139, corpus_dag, 1139);
corpus!(corpus_dag_1140, corpus_dag, 1140);
corpus!(corpus_dag_1141, corpus_dag, 1141);
corpus!(corpus_dag_1142, corpus_dag, 1142);
corpus!(corpus_dag_1143, corpus_dag, 1143);
corpus!(corpus_dag_1144, corpus_dag, 1144);
corpus!(corpus_dag_1145, corpus_dag, 1145);
corpus!(corpus_dag_1146, corpus_dag, 1146);
corpus!(corpus_dag_1147, corpus_dag, 1147);
corpus!(corpus_dag_1148, corpus_dag, 1148);
corpus!(corpus_dag_1149, corpus_dag, 1149);
corpus!(corpus_dag_1150, corpus_dag, 1150);
corpus!(corpus_dag_1151, corpus_dag, 1151);
corpus!(corpus_dag_1152, corpus_dag, 1152);
corpus!(corpus_dag_1153, corpus_dag, 1153);
corpus!(corpus_dag_1154, corpus_dag, 1154);
corpus!(corpus_dag_1155, corpus_dag, 1155);
corpus!(corpus_dag_1156, corpus_dag, 1156);
corpus!(corpus_dag_1157, corpus_dag, 1157);
corpus!(corpus_dag_1158, corpus_dag, 1158);
corpus!(corpus_dag_1159, corpus_dag, 1159);
corpus!(corpus_dag_1160, corpus_dag, 1160);
corpus!(corpus_dag_1161, corpus_dag, 1161);
corpus!(corpus_dag_1162, corpus_dag, 1162);
corpus!(corpus_dag_1163, corpus_dag, 1163);
corpus!(corpus_dag_1164, corpus_dag, 1164);
corpus!(corpus_dag_1165, corpus_dag, 1165);
corpus!(corpus_dag_1166, corpus_dag, 1166);
corpus!(corpus_dag_1167, corpus_dag, 1167);
corpus!(corpus_dag_1168, corpus_dag, 1168);
corpus!(corpus_dag_1169, corpus_dag, 1169);
corpus!(corpus_dag_1170, corpus_dag, 1170);
corpus!(corpus_dag_1171, corpus_dag, 1171);
corpus!(corpus_dag_1172, corpus_dag, 1172);
corpus!(corpus_dag_1173, corpus_dag, 1173);
corpus!(corpus_dag_1174, corpus_dag, 1174);
corpus!(corpus_dag_1175, corpus_dag, 1175);
corpus!(corpus_dag_1176, corpus_dag, 1176);
corpus!(corpus_dag_1177, corpus_dag, 1177);
corpus!(corpus_dag_1178, corpus_dag, 1178);
corpus!(corpus_dag_1179, corpus_dag, 1179);
corpus!(corpus_dag_1180, corpus_dag, 1180);
corpus!(corpus_dag_1181, corpus_dag, 1181);
corpus!(corpus_dag_1182, corpus_dag, 1182);
corpus!(corpus_dag_1183, corpus_dag, 1183);
corpus!(corpus_dag_1184, corpus_dag, 1184);
corpus!(corpus_dag_1185, corpus_dag, 1185);
corpus!(corpus_dag_1186, corpus_dag, 1186);
corpus!(corpus_dag_1187, corpus_dag, 1187);
corpus!(corpus_dag_1188, corpus_dag, 1188);
corpus!(corpus_dag_1189, corpus_dag, 1189);
corpus!(corpus_dag_1190, corpus_dag, 1190);
corpus!(corpus_dag_1191, corpus_dag, 1191);
corpus!(corpus_dag_1192, corpus_dag, 1192);
corpus!(corpus_dag_1193, corpus_dag, 1193);
corpus!(corpus_dag_1194, corpus_dag, 1194);
corpus!(corpus_dag_1195, corpus_dag, 1195);
corpus!(corpus_dag_1196, corpus_dag, 1196);
corpus!(corpus_dag_1197, corpus_dag, 1197);
corpus!(corpus_dag_1198, corpus_dag, 1198);
corpus!(corpus_dag_1199, corpus_dag, 1199);
corpus!(corpus_dag_1200, corpus_dag, 1200);
corpus!(corpus_dag_1201, corpus_dag, 1201);
corpus!(corpus_dag_1202, corpus_dag, 1202);
corpus!(corpus_dag_1203, corpus_dag, 1203);
corpus!(corpus_dag_1204, corpus_dag, 1204);
corpus!(corpus_dag_1205, corpus_dag, 1205);
corpus!(corpus_dag_1206, corpus_dag, 1206);
corpus!(corpus_dag_1207, corpus_dag, 1207);
corpus!(corpus_dag_1208, corpus_dag, 1208);
corpus!(corpus_dag_1209, corpus_dag, 1209);
corpus!(corpus_dag_1210, corpus_dag, 1210);
corpus!(corpus_dag_1211, corpus_dag, 1211);
corpus!(corpus_dag_1212, corpus_dag, 1212);
corpus!(corpus_dag_1213, corpus_dag, 1213);
corpus!(corpus_dag_1214, corpus_dag, 1214);
corpus!(corpus_dag_1215, corpus_dag, 1215);
corpus!(corpus_dag_1216, corpus_dag, 1216);
corpus!(corpus_dag_1217, corpus_dag, 1217);
corpus!(corpus_dag_1218, corpus_dag, 1218);
corpus!(corpus_dag_1219, corpus_dag, 1219);
corpus!(corpus_dag_1220, corpus_dag, 1220);
corpus!(corpus_dag_1221, corpus_dag, 1221);
corpus!(corpus_dag_1222, corpus_dag, 1222);
corpus!(corpus_dag_1223, corpus_dag, 1223);
corpus!(corpus_dag_1224, corpus_dag, 1224);
corpus!(corpus_dag_1225, corpus_dag, 1225);
corpus!(corpus_dag_1226, corpus_dag, 1226);
corpus!(corpus_dag_1227, corpus_dag, 1227);
corpus!(corpus_dag_1228, corpus_dag, 1228);
corpus!(corpus_dag_1229, corpus_dag, 1229);
corpus!(corpus_dag_1230, corpus_dag, 1230);
corpus!(corpus_dag_1231, corpus_dag, 1231);
corpus!(corpus_dag_1232, corpus_dag, 1232);
corpus!(corpus_dag_1233, corpus_dag, 1233);
corpus!(corpus_dag_1234, corpus_dag, 1234);
corpus!(corpus_dag_1235, corpus_dag, 1235);
corpus!(corpus_dag_1236, corpus_dag, 1236);
corpus!(corpus_dag_1237, corpus_dag, 1237);
corpus!(corpus_dag_1238, corpus_dag, 1238);
corpus!(corpus_dag_1239, corpus_dag, 1239);
corpus!(corpus_dag_1240, corpus_dag, 1240);
corpus!(corpus_dag_1241, corpus_dag, 1241);
corpus!(corpus_dag_1242, corpus_dag, 1242);
corpus!(corpus_dag_1243, corpus_dag, 1243);
corpus!(corpus_dag_1244, corpus_dag, 1244);
corpus!(corpus_dag_1245, corpus_dag, 1245);
corpus!(corpus_dag_1246, corpus_dag, 1246);
corpus!(corpus_dag_1247, corpus_dag, 1247);
corpus!(corpus_dag_1248, corpus_dag, 1248);
corpus!(corpus_dag_1249, corpus_dag, 1249);
corpus!(corpus_dag_1250, corpus_dag, 1250);
corpus!(corpus_dag_1251, corpus_dag, 1251);
corpus!(corpus_dag_1252, corpus_dag, 1252);
corpus!(corpus_dag_1253, corpus_dag, 1253);
corpus!(corpus_dag_1254, corpus_dag, 1254);
corpus!(corpus_dag_1255, corpus_dag, 1255);
corpus!(corpus_dag_1256, corpus_dag, 1256);
corpus!(corpus_dag_1257, corpus_dag, 1257);
corpus!(corpus_dag_1258, corpus_dag, 1258);
corpus!(corpus_dag_1259, corpus_dag, 1259);
corpus!(corpus_dag_1260, corpus_dag, 1260);
corpus!(corpus_dag_1261, corpus_dag, 1261);
corpus!(corpus_dag_1262, corpus_dag, 1262);
corpus!(corpus_dag_1263, corpus_dag, 1263);
corpus!(corpus_dag_1264, corpus_dag, 1264);
corpus!(corpus_dag_1265, corpus_dag, 1265);
corpus!(corpus_dag_1266, corpus_dag, 1266);
corpus!(corpus_dag_1267, corpus_dag, 1267);
corpus!(corpus_dag_1268, corpus_dag, 1268);
corpus!(corpus_dag_1269, corpus_dag, 1269);
corpus!(corpus_dag_1270, corpus_dag, 1270);
corpus!(corpus_dag_1271, corpus_dag, 1271);
corpus!(corpus_dag_1272, corpus_dag, 1272);
corpus!(corpus_dag_1273, corpus_dag, 1273);
corpus!(corpus_dag_1274, corpus_dag, 1274);
corpus!(corpus_dag_1275, corpus_dag, 1275);
corpus!(corpus_dag_1276, corpus_dag, 1276);
corpus!(corpus_dag_1277, corpus_dag, 1277);
corpus!(corpus_dag_1278, corpus_dag, 1278);
corpus!(corpus_dag_1279, corpus_dag, 1279);
corpus!(corpus_dag_1280, corpus_dag, 1280);
corpus!(corpus_dag_1281, corpus_dag, 1281);
corpus!(corpus_dag_1282, corpus_dag, 1282);
corpus!(corpus_dag_1283, corpus_dag, 1283);
corpus!(corpus_dag_1284, corpus_dag, 1284);
corpus!(corpus_dag_1285, corpus_dag, 1285);
corpus!(corpus_dag_1286, corpus_dag, 1286);
corpus!(corpus_dag_1287, corpus_dag, 1287);
corpus!(corpus_dag_1288, corpus_dag, 1288);
corpus!(corpus_dag_1289, corpus_dag, 1289);
corpus!(corpus_dag_1290, corpus_dag, 1290);
corpus!(corpus_dag_1291, corpus_dag, 1291);
corpus!(corpus_dag_1292, corpus_dag, 1292);
corpus!(corpus_dag_1293, corpus_dag, 1293);
corpus!(corpus_dag_1294, corpus_dag, 1294);
corpus!(corpus_dag_1295, corpus_dag, 1295);
corpus!(corpus_dag_1296, corpus_dag, 1296);
corpus!(corpus_dag_1297, corpus_dag, 1297);
corpus!(corpus_dag_1298, corpus_dag, 1298);
corpus!(corpus_dag_1299, corpus_dag, 1299);
corpus!(corpus_dag_1300, corpus_dag, 1300);
corpus!(corpus_dag_1301, corpus_dag, 1301);
corpus!(corpus_dag_1302, corpus_dag, 1302);
corpus!(corpus_dag_1303, corpus_dag, 1303);
corpus!(corpus_dag_1304, corpus_dag, 1304);
corpus!(corpus_dag_1305, corpus_dag, 1305);
corpus!(corpus_dag_1306, corpus_dag, 1306);
corpus!(corpus_dag_1307, corpus_dag, 1307);
corpus!(corpus_dag_1308, corpus_dag, 1308);
corpus!(corpus_dag_1309, corpus_dag, 1309);
corpus!(corpus_dag_1310, corpus_dag, 1310);
corpus!(corpus_dag_1311, corpus_dag, 1311);
corpus!(corpus_dag_1312, corpus_dag, 1312);
corpus!(corpus_dag_1313, corpus_dag, 1313);
corpus!(corpus_dag_1314, corpus_dag, 1314);
corpus!(corpus_dag_1315, corpus_dag, 1315);
corpus!(corpus_dag_1316, corpus_dag, 1316);
corpus!(corpus_dag_1317, corpus_dag, 1317);
corpus!(corpus_dag_1318, corpus_dag, 1318);
corpus!(corpus_dag_1319, corpus_dag, 1319);
corpus!(corpus_dag_1320, corpus_dag, 1320);
corpus!(corpus_dag_1321, corpus_dag, 1321);
corpus!(corpus_dag_1322, corpus_dag, 1322);
corpus!(corpus_dag_1323, corpus_dag, 1323);
corpus!(corpus_dag_1324, corpus_dag, 1324);
corpus!(corpus_dag_1325, corpus_dag, 1325);
corpus!(corpus_dag_1326, corpus_dag, 1326);
corpus!(corpus_dag_1327, corpus_dag, 1327);
corpus!(corpus_dag_1328, corpus_dag, 1328);
corpus!(corpus_dag_1329, corpus_dag, 1329);
corpus!(corpus_dag_1330, corpus_dag, 1330);
corpus!(corpus_dag_1331, corpus_dag, 1331);
corpus!(corpus_dag_1332, corpus_dag, 1332);
corpus!(corpus_dag_1333, corpus_dag, 1333);
corpus!(corpus_dag_1334, corpus_dag, 1334);
corpus!(corpus_dag_1335, corpus_dag, 1335);
corpus!(corpus_dag_1336, corpus_dag, 1336);
corpus!(corpus_dag_1337, corpus_dag, 1337);
corpus!(corpus_dag_1338, corpus_dag, 1338);
corpus!(corpus_dag_1339, corpus_dag, 1339);
corpus!(corpus_dag_1340, corpus_dag, 1340);
corpus!(corpus_dag_1341, corpus_dag, 1341);
corpus!(corpus_dag_1342, corpus_dag, 1342);
corpus!(corpus_dag_1343, corpus_dag, 1343);
corpus!(corpus_dag_1344, corpus_dag, 1344);
corpus!(corpus_dag_1345, corpus_dag, 1345);
corpus!(corpus_dag_1346, corpus_dag, 1346);
corpus!(corpus_dag_1347, corpus_dag, 1347);
corpus!(corpus_dag_1348, corpus_dag, 1348);
corpus!(corpus_dag_1349, corpus_dag, 1349);
corpus!(corpus_dag_1350, corpus_dag, 1350);
corpus!(corpus_dag_1351, corpus_dag, 1351);
corpus!(corpus_dag_1352, corpus_dag, 1352);
corpus!(corpus_dag_1353, corpus_dag, 1353);
corpus!(corpus_dag_1354, corpus_dag, 1354);
corpus!(corpus_dag_1355, corpus_dag, 1355);
corpus!(corpus_dag_1356, corpus_dag, 1356);
corpus!(corpus_dag_1357, corpus_dag, 1357);
corpus!(corpus_dag_1358, corpus_dag, 1358);
corpus!(corpus_dag_1359, corpus_dag, 1359);
corpus!(corpus_dag_1360, corpus_dag, 1360);
corpus!(corpus_dag_1361, corpus_dag, 1361);
corpus!(corpus_dag_1362, corpus_dag, 1362);
corpus!(corpus_dag_1363, corpus_dag, 1363);
corpus!(corpus_dag_1364, corpus_dag, 1364);
corpus!(corpus_dag_1365, corpus_dag, 1365);
corpus!(corpus_dag_1366, corpus_dag, 1366);
corpus!(corpus_dag_1367, corpus_dag, 1367);
corpus!(corpus_dag_1368, corpus_dag, 1368);
corpus!(corpus_dag_1369, corpus_dag, 1369);
corpus!(corpus_dag_1370, corpus_dag, 1370);
corpus!(corpus_dag_1371, corpus_dag, 1371);
corpus!(corpus_dag_1372, corpus_dag, 1372);
corpus!(corpus_dag_1373, corpus_dag, 1373);
corpus!(corpus_dag_1374, corpus_dag, 1374);
corpus!(corpus_dag_1375, corpus_dag, 1375);
corpus!(corpus_dag_1376, corpus_dag, 1376);
corpus!(corpus_dag_1377, corpus_dag, 1377);
corpus!(corpus_dag_1378, corpus_dag, 1378);
corpus!(corpus_dag_1379, corpus_dag, 1379);
corpus!(corpus_dag_1380, corpus_dag, 1380);
corpus!(corpus_dag_1381, corpus_dag, 1381);
corpus!(corpus_dag_1382, corpus_dag, 1382);
corpus!(corpus_dag_1383, corpus_dag, 1383);
corpus!(corpus_dag_1384, corpus_dag, 1384);
corpus!(corpus_dag_1385, corpus_dag, 1385);
corpus!(corpus_dag_1386, corpus_dag, 1386);
corpus!(corpus_dag_1387, corpus_dag, 1387);
corpus!(corpus_dag_1388, corpus_dag, 1388);
corpus!(corpus_dag_1389, corpus_dag, 1389);
corpus!(corpus_dag_1390, corpus_dag, 1390);
corpus!(corpus_dag_1391, corpus_dag, 1391);
corpus!(corpus_dag_1392, corpus_dag, 1392);
corpus!(corpus_dag_1393, corpus_dag, 1393);
corpus!(corpus_dag_1394, corpus_dag, 1394);
corpus!(corpus_dag_1395, corpus_dag, 1395);
corpus!(corpus_dag_1396, corpus_dag, 1396);
corpus!(corpus_dag_1397, corpus_dag, 1397);
corpus!(corpus_dag_1398, corpus_dag, 1398);
corpus!(corpus_dag_1399, corpus_dag, 1399);
corpus!(corpus_dag_1400, corpus_dag, 1400);
corpus!(corpus_dag_1401, corpus_dag, 1401);
corpus!(corpus_dag_1402, corpus_dag, 1402);
corpus!(corpus_dag_1403, corpus_dag, 1403);
corpus!(corpus_dag_1404, corpus_dag, 1404);
corpus!(corpus_dag_1405, corpus_dag, 1405);
corpus!(corpus_dag_1406, corpus_dag, 1406);
corpus!(corpus_dag_1407, corpus_dag, 1407);
corpus!(corpus_dag_1408, corpus_dag, 1408);
corpus!(corpus_dag_1409, corpus_dag, 1409);
corpus!(corpus_dag_1410, corpus_dag, 1410);
corpus!(corpus_dag_1411, corpus_dag, 1411);
corpus!(corpus_dag_1412, corpus_dag, 1412);
corpus!(corpus_dag_1413, corpus_dag, 1413);
corpus!(corpus_dag_1414, corpus_dag, 1414);
corpus!(corpus_dag_1415, corpus_dag, 1415);
corpus!(corpus_dag_1416, corpus_dag, 1416);
corpus!(corpus_dag_1417, corpus_dag, 1417);
corpus!(corpus_dag_1418, corpus_dag, 1418);
corpus!(corpus_dag_1419, corpus_dag, 1419);
corpus!(corpus_dag_1420, corpus_dag, 1420);
corpus!(corpus_dag_1421, corpus_dag, 1421);
corpus!(corpus_dag_1422, corpus_dag, 1422);
corpus!(corpus_dag_1423, corpus_dag, 1423);
corpus!(corpus_dag_1424, corpus_dag, 1424);
corpus!(corpus_dag_1425, corpus_dag, 1425);
corpus!(corpus_dag_1426, corpus_dag, 1426);
corpus!(corpus_dag_1427, corpus_dag, 1427);
corpus!(corpus_dag_1428, corpus_dag, 1428);
corpus!(corpus_dag_1429, corpus_dag, 1429);
corpus!(corpus_dag_1430, corpus_dag, 1430);
corpus!(corpus_dag_1431, corpus_dag, 1431);
corpus!(corpus_dag_1432, corpus_dag, 1432);
corpus!(corpus_dag_1433, corpus_dag, 1433);
corpus!(corpus_dag_1434, corpus_dag, 1434);
corpus!(corpus_dag_1435, corpus_dag, 1435);
corpus!(corpus_dag_1436, corpus_dag, 1436);
corpus!(corpus_dag_1437, corpus_dag, 1437);
corpus!(corpus_dag_1438, corpus_dag, 1438);
corpus!(corpus_dag_1439, corpus_dag, 1439);
corpus!(corpus_dag_1440, corpus_dag, 1440);
corpus!(corpus_dag_1441, corpus_dag, 1441);
corpus!(corpus_dag_1442, corpus_dag, 1442);
corpus!(corpus_dag_1443, corpus_dag, 1443);
corpus!(corpus_dag_1444, corpus_dag, 1444);
corpus!(corpus_dag_1445, corpus_dag, 1445);
corpus!(corpus_dag_1446, corpus_dag, 1446);
corpus!(corpus_dag_1447, corpus_dag, 1447);
corpus!(corpus_dag_1448, corpus_dag, 1448);
corpus!(corpus_dag_1449, corpus_dag, 1449);
corpus!(corpus_dag_1450, corpus_dag, 1450);
corpus!(corpus_dag_1451, corpus_dag, 1451);
corpus!(corpus_dag_1452, corpus_dag, 1452);
corpus!(corpus_dag_1453, corpus_dag, 1453);
corpus!(corpus_dag_1454, corpus_dag, 1454);
corpus!(corpus_dag_1455, corpus_dag, 1455);
corpus!(corpus_dag_1456, corpus_dag, 1456);
corpus!(corpus_dag_1457, corpus_dag, 1457);
corpus!(corpus_dag_1458, corpus_dag, 1458);
corpus!(corpus_dag_1459, corpus_dag, 1459);
corpus!(corpus_dag_1460, corpus_dag, 1460);
corpus!(corpus_dag_1461, corpus_dag, 1461);
corpus!(corpus_dag_1462, corpus_dag, 1462);
corpus!(corpus_dag_1463, corpus_dag, 1463);
corpus!(corpus_dag_1464, corpus_dag, 1464);
corpus!(corpus_dag_1465, corpus_dag, 1465);
corpus!(corpus_dag_1466, corpus_dag, 1466);
corpus!(corpus_dag_1467, corpus_dag, 1467);
corpus!(corpus_dag_1468, corpus_dag, 1468);
corpus!(corpus_dag_1469, corpus_dag, 1469);
corpus!(corpus_dag_1470, corpus_dag, 1470);
corpus!(corpus_dag_1471, corpus_dag, 1471);
corpus!(corpus_dag_1472, corpus_dag, 1472);
corpus!(corpus_dag_1473, corpus_dag, 1473);
corpus!(corpus_dag_1474, corpus_dag, 1474);
corpus!(corpus_dag_1475, corpus_dag, 1475);
corpus!(corpus_dag_1476, corpus_dag, 1476);
corpus!(corpus_dag_1477, corpus_dag, 1477);
corpus!(corpus_dag_1478, corpus_dag, 1478);
corpus!(corpus_dag_1479, corpus_dag, 1479);
corpus!(corpus_dag_1480, corpus_dag, 1480);
corpus!(corpus_dag_1481, corpus_dag, 1481);
corpus!(corpus_dag_1482, corpus_dag, 1482);
corpus!(corpus_dag_1483, corpus_dag, 1483);
corpus!(corpus_dag_1484, corpus_dag, 1484);
corpus!(corpus_dag_1485, corpus_dag, 1485);
corpus!(corpus_dag_1486, corpus_dag, 1486);
corpus!(corpus_dag_1487, corpus_dag, 1487);
corpus!(corpus_dag_1488, corpus_dag, 1488);
corpus!(corpus_dag_1489, corpus_dag, 1489);
corpus!(corpus_dag_1490, corpus_dag, 1490);
corpus!(corpus_dag_1491, corpus_dag, 1491);
corpus!(corpus_dag_1492, corpus_dag, 1492);
corpus!(corpus_dag_1493, corpus_dag, 1493);
corpus!(corpus_dag_1494, corpus_dag, 1494);
corpus!(corpus_dag_1495, corpus_dag, 1495);
corpus!(corpus_dag_1496, corpus_dag, 1496);
corpus!(corpus_dag_1497, corpus_dag, 1497);
corpus!(corpus_dag_1498, corpus_dag, 1498);
corpus!(corpus_dag_1499, corpus_dag, 1499);
corpus!(corpus_dag_1500, corpus_dag, 1500);
corpus!(corpus_dag_1501, corpus_dag, 1501);
corpus!(corpus_dag_1502, corpus_dag, 1502);
corpus!(corpus_dag_1503, corpus_dag, 1503);
corpus!(corpus_dag_1504, corpus_dag, 1504);
corpus!(corpus_dag_1505, corpus_dag, 1505);
corpus!(corpus_dag_1506, corpus_dag, 1506);
corpus!(corpus_dag_1507, corpus_dag, 1507);
corpus!(corpus_dag_1508, corpus_dag, 1508);
corpus!(corpus_dag_1509, corpus_dag, 1509);
corpus!(corpus_dag_1510, corpus_dag, 1510);
corpus!(corpus_dag_1511, corpus_dag, 1511);
corpus!(corpus_dag_1512, corpus_dag, 1512);
corpus!(corpus_dag_1513, corpus_dag, 1513);
corpus!(corpus_dag_1514, corpus_dag, 1514);
corpus!(corpus_dag_1515, corpus_dag, 1515);
corpus!(corpus_dag_1516, corpus_dag, 1516);
corpus!(corpus_dag_1517, corpus_dag, 1517);
corpus!(corpus_dag_1518, corpus_dag, 1518);
corpus!(corpus_dag_1519, corpus_dag, 1519);
corpus!(corpus_dag_1520, corpus_dag, 1520);
corpus!(corpus_dag_1521, corpus_dag, 1521);
corpus!(corpus_dag_1522, corpus_dag, 1522);
corpus!(corpus_dag_1523, corpus_dag, 1523);
corpus!(corpus_dag_1524, corpus_dag, 1524);
corpus!(corpus_dag_1525, corpus_dag, 1525);
corpus!(corpus_dag_1526, corpus_dag, 1526);
corpus!(corpus_dag_1527, corpus_dag, 1527);
corpus!(corpus_dag_1528, corpus_dag, 1528);
corpus!(corpus_dag_1529, corpus_dag, 1529);
corpus!(corpus_dag_1530, corpus_dag, 1530);
corpus!(corpus_dag_1531, corpus_dag, 1531);
corpus!(corpus_dag_1532, corpus_dag, 1532);
corpus!(corpus_dag_1533, corpus_dag, 1533);
corpus!(corpus_dag_1534, corpus_dag, 1534);
corpus!(corpus_dag_1535, corpus_dag, 1535);
corpus!(corpus_dag_1536, corpus_dag, 1536);
corpus!(corpus_dag_1537, corpus_dag, 1537);
corpus!(corpus_dag_1538, corpus_dag, 1538);
corpus!(corpus_dag_1539, corpus_dag, 1539);
corpus!(corpus_dag_1540, corpus_dag, 1540);
corpus!(corpus_dag_1541, corpus_dag, 1541);
corpus!(corpus_dag_1542, corpus_dag, 1542);
corpus!(corpus_dag_1543, corpus_dag, 1543);
corpus!(corpus_dag_1544, corpus_dag, 1544);
corpus!(corpus_dag_1545, corpus_dag, 1545);
corpus!(corpus_dag_1546, corpus_dag, 1546);
corpus!(corpus_dag_1547, corpus_dag, 1547);
corpus!(corpus_dag_1548, corpus_dag, 1548);
corpus!(corpus_dag_1549, corpus_dag, 1549);
corpus!(corpus_dag_1550, corpus_dag, 1550);
corpus!(corpus_dag_1551, corpus_dag, 1551);
corpus!(corpus_dag_1552, corpus_dag, 1552);
corpus!(corpus_dag_1553, corpus_dag, 1553);
corpus!(corpus_dag_1554, corpus_dag, 1554);
corpus!(corpus_dag_1555, corpus_dag, 1555);
corpus!(corpus_dag_1556, corpus_dag, 1556);
corpus!(corpus_dag_1557, corpus_dag, 1557);
corpus!(corpus_dag_1558, corpus_dag, 1558);
corpus!(corpus_dag_1559, corpus_dag, 1559);
corpus!(corpus_dag_1560, corpus_dag, 1560);
corpus!(corpus_dag_1561, corpus_dag, 1561);
corpus!(corpus_dag_1562, corpus_dag, 1562);
corpus!(corpus_dag_1563, corpus_dag, 1563);
corpus!(corpus_dag_1564, corpus_dag, 1564);
corpus!(corpus_dag_1565, corpus_dag, 1565);
corpus!(corpus_dag_1566, corpus_dag, 1566);
corpus!(corpus_dag_1567, corpus_dag, 1567);
corpus!(corpus_dag_1568, corpus_dag, 1568);
corpus!(corpus_dag_1569, corpus_dag, 1569);
corpus!(corpus_dag_1570, corpus_dag, 1570);
corpus!(corpus_dag_1571, corpus_dag, 1571);
corpus!(corpus_dag_1572, corpus_dag, 1572);
corpus!(corpus_dag_1573, corpus_dag, 1573);
corpus!(corpus_dag_1574, corpus_dag, 1574);
corpus!(corpus_dag_1575, corpus_dag, 1575);
corpus!(corpus_dag_1576, corpus_dag, 1576);
corpus!(corpus_dag_1577, corpus_dag, 1577);
corpus!(corpus_dag_1578, corpus_dag, 1578);
corpus!(corpus_dag_1579, corpus_dag, 1579);
corpus!(corpus_dag_1580, corpus_dag, 1580);
corpus!(corpus_dag_1581, corpus_dag, 1581);
corpus!(corpus_dag_1582, corpus_dag, 1582);
corpus!(corpus_dag_1583, corpus_dag, 1583);
corpus!(corpus_dag_1584, corpus_dag, 1584);
corpus!(corpus_dag_1585, corpus_dag, 1585);
corpus!(corpus_dag_1586, corpus_dag, 1586);
corpus!(corpus_dag_1587, corpus_dag, 1587);
corpus!(corpus_dag_1588, corpus_dag, 1588);
corpus!(corpus_dag_1589, corpus_dag, 1589);
corpus!(corpus_dag_1590, corpus_dag, 1590);
corpus!(corpus_dag_1591, corpus_dag, 1591);
corpus!(corpus_dag_1592, corpus_dag, 1592);
corpus!(corpus_dag_1593, corpus_dag, 1593);
corpus!(corpus_dag_1594, corpus_dag, 1594);
corpus!(corpus_dag_1595, corpus_dag, 1595);
corpus!(corpus_dag_1596, corpus_dag, 1596);
corpus!(corpus_dag_1597, corpus_dag, 1597);
corpus!(corpus_dag_1598, corpus_dag, 1598);
corpus!(corpus_dag_1599, corpus_dag, 1599);
corpus!(corpus_dag_1600, corpus_dag, 1600);
corpus!(corpus_dag_1601, corpus_dag, 1601);
corpus!(corpus_dag_1602, corpus_dag, 1602);
corpus!(corpus_dag_1603, corpus_dag, 1603);
corpus!(corpus_dag_1604, corpus_dag, 1604);
corpus!(corpus_dag_1605, corpus_dag, 1605);
corpus!(corpus_dag_1606, corpus_dag, 1606);
corpus!(corpus_dag_1607, corpus_dag, 1607);
corpus!(corpus_dag_1608, corpus_dag, 1608);
corpus!(corpus_dag_1609, corpus_dag, 1609);
corpus!(corpus_dag_1610, corpus_dag, 1610);
corpus!(corpus_dag_1611, corpus_dag, 1611);
corpus!(corpus_dag_1612, corpus_dag, 1612);
corpus!(corpus_dag_1613, corpus_dag, 1613);
corpus!(corpus_dag_1614, corpus_dag, 1614);
corpus!(corpus_dag_1615, corpus_dag, 1615);
corpus!(corpus_dag_1616, corpus_dag, 1616);
corpus!(corpus_dag_1617, corpus_dag, 1617);
corpus!(corpus_dag_1618, corpus_dag, 1618);
corpus!(corpus_dag_1619, corpus_dag, 1619);
corpus!(corpus_dag_1620, corpus_dag, 1620);
corpus!(corpus_dag_1621, corpus_dag, 1621);
corpus!(corpus_dag_1622, corpus_dag, 1622);
corpus!(corpus_dag_1623, corpus_dag, 1623);
corpus!(corpus_dag_1624, corpus_dag, 1624);
corpus!(corpus_dag_1625, corpus_dag, 1625);
corpus!(corpus_dag_1626, corpus_dag, 1626);
corpus!(corpus_dag_1627, corpus_dag, 1627);
corpus!(corpus_dag_1628, corpus_dag, 1628);
corpus!(corpus_dag_1629, corpus_dag, 1629);
corpus!(corpus_dag_1630, corpus_dag, 1630);
corpus!(corpus_dag_1631, corpus_dag, 1631);
corpus!(corpus_dag_1632, corpus_dag, 1632);
corpus!(corpus_dag_1633, corpus_dag, 1633);
corpus!(corpus_dag_1634, corpus_dag, 1634);
corpus!(corpus_dag_1635, corpus_dag, 1635);
corpus!(corpus_dag_1636, corpus_dag, 1636);
corpus!(corpus_dag_1637, corpus_dag, 1637);
corpus!(corpus_dag_1638, corpus_dag, 1638);
corpus!(corpus_dag_1639, corpus_dag, 1639);
corpus!(corpus_dag_1640, corpus_dag, 1640);
corpus!(corpus_dag_1641, corpus_dag, 1641);
corpus!(corpus_dag_1642, corpus_dag, 1642);
corpus!(corpus_dag_1643, corpus_dag, 1643);
corpus!(corpus_dag_1644, corpus_dag, 1644);
corpus!(corpus_dag_1645, corpus_dag, 1645);
corpus!(corpus_dag_1646, corpus_dag, 1646);
corpus!(corpus_dag_1647, corpus_dag, 1647);
corpus!(corpus_dag_1648, corpus_dag, 1648);
corpus!(corpus_dag_1649, corpus_dag, 1649);
corpus!(corpus_dag_1650, corpus_dag, 1650);
corpus!(corpus_dag_1651, corpus_dag, 1651);
corpus!(corpus_dag_1652, corpus_dag, 1652);
corpus!(corpus_dag_1653, corpus_dag, 1653);
corpus!(corpus_dag_1654, corpus_dag, 1654);
corpus!(corpus_dag_1655, corpus_dag, 1655);
corpus!(corpus_dag_1656, corpus_dag, 1656);
corpus!(corpus_dag_1657, corpus_dag, 1657);
corpus!(corpus_dag_1658, corpus_dag, 1658);
corpus!(corpus_dag_1659, corpus_dag, 1659);
corpus!(corpus_dag_1660, corpus_dag, 1660);
corpus!(corpus_dag_1661, corpus_dag, 1661);
corpus!(corpus_dag_1662, corpus_dag, 1662);
corpus!(corpus_dag_1663, corpus_dag, 1663);
corpus!(corpus_dag_1664, corpus_dag, 1664);
corpus!(corpus_dag_1665, corpus_dag, 1665);
corpus!(corpus_dag_1666, corpus_dag, 1666);
corpus!(corpus_dag_1667, corpus_dag, 1667);
corpus!(corpus_dag_1668, corpus_dag, 1668);
corpus!(corpus_dag_1669, corpus_dag, 1669);
corpus!(corpus_dag_1670, corpus_dag, 1670);
corpus!(corpus_dag_1671, corpus_dag, 1671);
corpus!(corpus_dag_1672, corpus_dag, 1672);
corpus!(corpus_dag_1673, corpus_dag, 1673);
corpus!(corpus_dag_1674, corpus_dag, 1674);
corpus!(corpus_dag_1675, corpus_dag, 1675);
corpus!(corpus_dag_1676, corpus_dag, 1676);
corpus!(corpus_dag_1677, corpus_dag, 1677);
corpus!(corpus_dag_1678, corpus_dag, 1678);
corpus!(corpus_dag_1679, corpus_dag, 1679);
corpus!(corpus_dag_1680, corpus_dag, 1680);
corpus!(corpus_dag_1681, corpus_dag, 1681);
corpus!(corpus_dag_1682, corpus_dag, 1682);
corpus!(corpus_dag_1683, corpus_dag, 1683);
corpus!(corpus_dag_1684, corpus_dag, 1684);
corpus!(corpus_dag_1685, corpus_dag, 1685);
corpus!(corpus_dag_1686, corpus_dag, 1686);
corpus!(corpus_dag_1687, corpus_dag, 1687);
corpus!(corpus_dag_1688, corpus_dag, 1688);
corpus!(corpus_dag_1689, corpus_dag, 1689);
corpus!(corpus_dag_1690, corpus_dag, 1690);
corpus!(corpus_dag_1691, corpus_dag, 1691);
corpus!(corpus_dag_1692, corpus_dag, 1692);
corpus!(corpus_dag_1693, corpus_dag, 1693);
corpus!(corpus_dag_1694, corpus_dag, 1694);
corpus!(corpus_dag_1695, corpus_dag, 1695);
corpus!(corpus_dag_1696, corpus_dag, 1696);
corpus!(corpus_dag_1697, corpus_dag, 1697);
corpus!(corpus_dag_1698, corpus_dag, 1698);
corpus!(corpus_dag_1699, corpus_dag, 1699);
corpus!(corpus_dag_1700, corpus_dag, 1700);
corpus!(corpus_dag_1701, corpus_dag, 1701);
corpus!(corpus_dag_1702, corpus_dag, 1702);
corpus!(corpus_dag_1703, corpus_dag, 1703);
corpus!(corpus_dag_1704, corpus_dag, 1704);
corpus!(corpus_dag_1705, corpus_dag, 1705);
corpus!(corpus_dag_1706, corpus_dag, 1706);
corpus!(corpus_dag_1707, corpus_dag, 1707);
corpus!(corpus_dag_1708, corpus_dag, 1708);
corpus!(corpus_dag_1709, corpus_dag, 1709);
corpus!(corpus_dag_1710, corpus_dag, 1710);
corpus!(corpus_dag_1711, corpus_dag, 1711);
corpus!(corpus_dag_1712, corpus_dag, 1712);
corpus!(corpus_dag_1713, corpus_dag, 1713);
corpus!(corpus_dag_1714, corpus_dag, 1714);
corpus!(corpus_dag_1715, corpus_dag, 1715);
corpus!(corpus_dag_1716, corpus_dag, 1716);
corpus!(corpus_dag_1717, corpus_dag, 1717);
corpus!(corpus_dag_1718, corpus_dag, 1718);
corpus!(corpus_dag_1719, corpus_dag, 1719);
corpus!(corpus_dag_1720, corpus_dag, 1720);
corpus!(corpus_dag_1721, corpus_dag, 1721);
corpus!(corpus_dag_1722, corpus_dag, 1722);
corpus!(corpus_dag_1723, corpus_dag, 1723);
corpus!(corpus_dag_1724, corpus_dag, 1724);
corpus!(corpus_dag_1725, corpus_dag, 1725);
corpus!(corpus_dag_1726, corpus_dag, 1726);
corpus!(corpus_dag_1727, corpus_dag, 1727);
corpus!(corpus_dag_1728, corpus_dag, 1728);
corpus!(corpus_dag_1729, corpus_dag, 1729);
corpus!(corpus_dag_1730, corpus_dag, 1730);
corpus!(corpus_dag_1731, corpus_dag, 1731);
corpus!(corpus_dag_1732, corpus_dag, 1732);
corpus!(corpus_dag_1733, corpus_dag, 1733);
corpus!(corpus_dag_1734, corpus_dag, 1734);
corpus!(corpus_dag_1735, corpus_dag, 1735);
corpus!(corpus_dag_1736, corpus_dag, 1736);
corpus!(corpus_dag_1737, corpus_dag, 1737);
corpus!(corpus_dag_1738, corpus_dag, 1738);
corpus!(corpus_dag_1739, corpus_dag, 1739);
corpus!(corpus_dag_1740, corpus_dag, 1740);
corpus!(corpus_dag_1741, corpus_dag, 1741);
corpus!(corpus_dag_1742, corpus_dag, 1742);
corpus!(corpus_dag_1743, corpus_dag, 1743);
corpus!(corpus_dag_1744, corpus_dag, 1744);
corpus!(corpus_dag_1745, corpus_dag, 1745);
corpus!(corpus_dag_1746, corpus_dag, 1746);
corpus!(corpus_dag_1747, corpus_dag, 1747);
corpus!(corpus_dag_1748, corpus_dag, 1748);
corpus!(corpus_dag_1749, corpus_dag, 1749);
corpus!(corpus_dag_1750, corpus_dag, 1750);
corpus!(corpus_dag_1751, corpus_dag, 1751);
corpus!(corpus_dag_1752, corpus_dag, 1752);
corpus!(corpus_dag_1753, corpus_dag, 1753);
corpus!(corpus_dag_1754, corpus_dag, 1754);
corpus!(corpus_dag_1755, corpus_dag, 1755);
corpus!(corpus_dag_1756, corpus_dag, 1756);
corpus!(corpus_dag_1757, corpus_dag, 1757);
corpus!(corpus_dag_1758, corpus_dag, 1758);
corpus!(corpus_dag_1759, corpus_dag, 1759);
corpus!(corpus_dag_1760, corpus_dag, 1760);
corpus!(corpus_dag_1761, corpus_dag, 1761);
corpus!(corpus_dag_1762, corpus_dag, 1762);
corpus!(corpus_dag_1763, corpus_dag, 1763);
corpus!(corpus_dag_1764, corpus_dag, 1764);
corpus!(corpus_dag_1765, corpus_dag, 1765);
corpus!(corpus_dag_1766, corpus_dag, 1766);
corpus!(corpus_dag_1767, corpus_dag, 1767);
corpus!(corpus_dag_1768, corpus_dag, 1768);
corpus!(corpus_dag_1769, corpus_dag, 1769);
corpus!(corpus_dag_1770, corpus_dag, 1770);
corpus!(corpus_dag_1771, corpus_dag, 1771);
corpus!(corpus_dag_1772, corpus_dag, 1772);
corpus!(corpus_dag_1773, corpus_dag, 1773);
corpus!(corpus_dag_1774, corpus_dag, 1774);
corpus!(corpus_dag_1775, corpus_dag, 1775);
corpus!(corpus_dag_1776, corpus_dag, 1776);
corpus!(corpus_dag_1777, corpus_dag, 1777);
corpus!(corpus_dag_1778, corpus_dag, 1778);
corpus!(corpus_dag_1779, corpus_dag, 1779);
corpus!(corpus_dag_1780, corpus_dag, 1780);
corpus!(corpus_dag_1781, corpus_dag, 1781);
corpus!(corpus_dag_1782, corpus_dag, 1782);
corpus!(corpus_dag_1783, corpus_dag, 1783);
corpus!(corpus_dag_1784, corpus_dag, 1784);
corpus!(corpus_dag_1785, corpus_dag, 1785);
corpus!(corpus_dag_1786, corpus_dag, 1786);
corpus!(corpus_dag_1787, corpus_dag, 1787);
corpus!(corpus_dag_1788, corpus_dag, 1788);
corpus!(corpus_dag_1789, corpus_dag, 1789);
corpus!(corpus_dag_1790, corpus_dag, 1790);
corpus!(corpus_dag_1791, corpus_dag, 1791);
corpus!(corpus_dag_1792, corpus_dag, 1792);
corpus!(corpus_dag_1793, corpus_dag, 1793);
corpus!(corpus_dag_1794, corpus_dag, 1794);
corpus!(corpus_dag_1795, corpus_dag, 1795);
corpus!(corpus_dag_1796, corpus_dag, 1796);
corpus!(corpus_dag_1797, corpus_dag, 1797);
corpus!(corpus_dag_1798, corpus_dag, 1798);
corpus!(corpus_dag_1799, corpus_dag, 1799);
corpus!(corpus_dag_1800, corpus_dag, 1800);
corpus!(corpus_dag_1801, corpus_dag, 1801);
corpus!(corpus_dag_1802, corpus_dag, 1802);
corpus!(corpus_dag_1803, corpus_dag, 1803);
corpus!(corpus_dag_1804, corpus_dag, 1804);
corpus!(corpus_dag_1805, corpus_dag, 1805);
corpus!(corpus_dag_1806, corpus_dag, 1806);
corpus!(corpus_dag_1807, corpus_dag, 1807);
corpus!(corpus_dag_1808, corpus_dag, 1808);
corpus!(corpus_dag_1809, corpus_dag, 1809);
corpus!(corpus_dag_1810, corpus_dag, 1810);
corpus!(corpus_dag_1811, corpus_dag, 1811);
corpus!(corpus_dag_1812, corpus_dag, 1812);
corpus!(corpus_dag_1813, corpus_dag, 1813);
corpus!(corpus_dag_1814, corpus_dag, 1814);
corpus!(corpus_dag_1815, corpus_dag, 1815);
corpus!(corpus_dag_1816, corpus_dag, 1816);
corpus!(corpus_dag_1817, corpus_dag, 1817);
corpus!(corpus_dag_1818, corpus_dag, 1818);
corpus!(corpus_dag_1819, corpus_dag, 1819);
corpus!(corpus_dag_1820, corpus_dag, 1820);
corpus!(corpus_dag_1821, corpus_dag, 1821);
corpus!(corpus_dag_1822, corpus_dag, 1822);
corpus!(corpus_dag_1823, corpus_dag, 1823);
corpus!(corpus_dag_1824, corpus_dag, 1824);
corpus!(corpus_dag_1825, corpus_dag, 1825);
corpus!(corpus_dag_1826, corpus_dag, 1826);
corpus!(corpus_dag_1827, corpus_dag, 1827);
corpus!(corpus_dag_1828, corpus_dag, 1828);
corpus!(corpus_dag_1829, corpus_dag, 1829);
corpus!(corpus_dag_1830, corpus_dag, 1830);
corpus!(corpus_dag_1831, corpus_dag, 1831);
corpus!(corpus_dag_1832, corpus_dag, 1832);
corpus!(corpus_dag_1833, corpus_dag, 1833);
corpus!(corpus_dag_1834, corpus_dag, 1834);
corpus!(corpus_dag_1835, corpus_dag, 1835);
corpus!(corpus_dag_1836, corpus_dag, 1836);
corpus!(corpus_dag_1837, corpus_dag, 1837);
corpus!(corpus_dag_1838, corpus_dag, 1838);
corpus!(corpus_dag_1839, corpus_dag, 1839);
corpus!(corpus_dag_1840, corpus_dag, 1840);
corpus!(corpus_dag_1841, corpus_dag, 1841);
corpus!(corpus_dag_1842, corpus_dag, 1842);
corpus!(corpus_dag_1843, corpus_dag, 1843);
corpus!(corpus_dag_1844, corpus_dag, 1844);
corpus!(corpus_dag_1845, corpus_dag, 1845);
corpus!(corpus_dag_1846, corpus_dag, 1846);
corpus!(corpus_dag_1847, corpus_dag, 1847);
corpus!(corpus_dag_1848, corpus_dag, 1848);
corpus!(corpus_dag_1849, corpus_dag, 1849);
corpus!(corpus_dag_1850, corpus_dag, 1850);
corpus!(corpus_dag_1851, corpus_dag, 1851);
corpus!(corpus_dag_1852, corpus_dag, 1852);
corpus!(corpus_dag_1853, corpus_dag, 1853);
corpus!(corpus_dag_1854, corpus_dag, 1854);
corpus!(corpus_dag_1855, corpus_dag, 1855);
corpus!(corpus_dag_1856, corpus_dag, 1856);
corpus!(corpus_dag_1857, corpus_dag, 1857);
corpus!(corpus_dag_1858, corpus_dag, 1858);
corpus!(corpus_dag_1859, corpus_dag, 1859);
corpus!(corpus_dag_1860, corpus_dag, 1860);
corpus!(corpus_dag_1861, corpus_dag, 1861);
corpus!(corpus_dag_1862, corpus_dag, 1862);
corpus!(corpus_dag_1863, corpus_dag, 1863);
corpus!(corpus_dag_1864, corpus_dag, 1864);
corpus!(corpus_dag_1865, corpus_dag, 1865);
corpus!(corpus_dag_1866, corpus_dag, 1866);
corpus!(corpus_dag_1867, corpus_dag, 1867);
corpus!(corpus_dag_1868, corpus_dag, 1868);
corpus!(corpus_dag_1869, corpus_dag, 1869);
corpus!(corpus_dag_1870, corpus_dag, 1870);
corpus!(corpus_dag_1871, corpus_dag, 1871);
corpus!(corpus_dag_1872, corpus_dag, 1872);
corpus!(corpus_dag_1873, corpus_dag, 1873);
corpus!(corpus_dag_1874, corpus_dag, 1874);
corpus!(corpus_dag_1875, corpus_dag, 1875);
corpus!(corpus_dag_1876, corpus_dag, 1876);
corpus!(corpus_dag_1877, corpus_dag, 1877);
corpus!(corpus_dag_1878, corpus_dag, 1878);
corpus!(corpus_dag_1879, corpus_dag, 1879);
corpus!(corpus_dag_1880, corpus_dag, 1880);
corpus!(corpus_dag_1881, corpus_dag, 1881);
corpus!(corpus_dag_1882, corpus_dag, 1882);
corpus!(corpus_dag_1883, corpus_dag, 1883);
corpus!(corpus_dag_1884, corpus_dag, 1884);
corpus!(corpus_dag_1885, corpus_dag, 1885);
corpus!(corpus_dag_1886, corpus_dag, 1886);
corpus!(corpus_dag_1887, corpus_dag, 1887);
corpus!(corpus_dag_1888, corpus_dag, 1888);
corpus!(corpus_dag_1889, corpus_dag, 1889);
corpus!(corpus_dag_1890, corpus_dag, 1890);
corpus!(corpus_dag_1891, corpus_dag, 1891);
corpus!(corpus_dag_1892, corpus_dag, 1892);
corpus!(corpus_dag_1893, corpus_dag, 1893);
corpus!(corpus_dag_1894, corpus_dag, 1894);
corpus!(corpus_dag_1895, corpus_dag, 1895);
corpus!(corpus_dag_1896, corpus_dag, 1896);
corpus!(corpus_dag_1897, corpus_dag, 1897);
corpus!(corpus_dag_1898, corpus_dag, 1898);
corpus!(corpus_dag_1899, corpus_dag, 1899);
corpus!(corpus_dag_1900, corpus_dag, 1900);
corpus!(corpus_dag_1901, corpus_dag, 1901);
corpus!(corpus_dag_1902, corpus_dag, 1902);
corpus!(corpus_dag_1903, corpus_dag, 1903);
corpus!(corpus_dag_1904, corpus_dag, 1904);
corpus!(corpus_dag_1905, corpus_dag, 1905);
corpus!(corpus_dag_1906, corpus_dag, 1906);
corpus!(corpus_dag_1907, corpus_dag, 1907);
corpus!(corpus_dag_1908, corpus_dag, 1908);
corpus!(corpus_dag_1909, corpus_dag, 1909);
corpus!(corpus_dag_1910, corpus_dag, 1910);
corpus!(corpus_dag_1911, corpus_dag, 1911);
corpus!(corpus_dag_1912, corpus_dag, 1912);
corpus!(corpus_dag_1913, corpus_dag, 1913);
corpus!(corpus_dag_1914, corpus_dag, 1914);
corpus!(corpus_dag_1915, corpus_dag, 1915);
corpus!(corpus_dag_1916, corpus_dag, 1916);
corpus!(corpus_dag_1917, corpus_dag, 1917);
corpus!(corpus_dag_1918, corpus_dag, 1918);
corpus!(corpus_dag_1919, corpus_dag, 1919);
corpus!(corpus_dag_1920, corpus_dag, 1920);
corpus!(corpus_dag_1921, corpus_dag, 1921);
corpus!(corpus_dag_1922, corpus_dag, 1922);
corpus!(corpus_dag_1923, corpus_dag, 1923);
corpus!(corpus_dag_1924, corpus_dag, 1924);
corpus!(corpus_dag_1925, corpus_dag, 1925);
corpus!(corpus_dag_1926, corpus_dag, 1926);
corpus!(corpus_dag_1927, corpus_dag, 1927);
corpus!(corpus_dag_1928, corpus_dag, 1928);
corpus!(corpus_dag_1929, corpus_dag, 1929);
corpus!(corpus_dag_1930, corpus_dag, 1930);
corpus!(corpus_dag_1931, corpus_dag, 1931);
corpus!(corpus_dag_1932, corpus_dag, 1932);
corpus!(corpus_dag_1933, corpus_dag, 1933);
corpus!(corpus_dag_1934, corpus_dag, 1934);
corpus!(corpus_dag_1935, corpus_dag, 1935);
corpus!(corpus_dag_1936, corpus_dag, 1936);
corpus!(corpus_dag_1937, corpus_dag, 1937);
corpus!(corpus_dag_1938, corpus_dag, 1938);
corpus!(corpus_dag_1939, corpus_dag, 1939);
corpus!(corpus_dag_1940, corpus_dag, 1940);
corpus!(corpus_dag_1941, corpus_dag, 1941);
corpus!(corpus_dag_1942, corpus_dag, 1942);
corpus!(corpus_dag_1943, corpus_dag, 1943);
corpus!(corpus_dag_1944, corpus_dag, 1944);
corpus!(corpus_dag_1945, corpus_dag, 1945);
corpus!(corpus_dag_1946, corpus_dag, 1946);
corpus!(corpus_dag_1947, corpus_dag, 1947);
corpus!(corpus_dag_1948, corpus_dag, 1948);
corpus!(corpus_dag_1949, corpus_dag, 1949);
corpus!(corpus_dag_1950, corpus_dag, 1950);
corpus!(corpus_dag_1951, corpus_dag, 1951);
corpus!(corpus_dag_1952, corpus_dag, 1952);
corpus!(corpus_dag_1953, corpus_dag, 1953);
corpus!(corpus_dag_1954, corpus_dag, 1954);
corpus!(corpus_dag_1955, corpus_dag, 1955);
corpus!(corpus_dag_1956, corpus_dag, 1956);
corpus!(corpus_dag_1957, corpus_dag, 1957);
corpus!(corpus_dag_1958, corpus_dag, 1958);
corpus!(corpus_dag_1959, corpus_dag, 1959);
corpus!(corpus_dag_1960, corpus_dag, 1960);
corpus!(corpus_dag_1961, corpus_dag, 1961);
corpus!(corpus_dag_1962, corpus_dag, 1962);
corpus!(corpus_dag_1963, corpus_dag, 1963);
corpus!(corpus_dag_1964, corpus_dag, 1964);
corpus!(corpus_dag_1965, corpus_dag, 1965);
corpus!(corpus_dag_1966, corpus_dag, 1966);
corpus!(corpus_dag_1967, corpus_dag, 1967);
corpus!(corpus_dag_1968, corpus_dag, 1968);
corpus!(corpus_dag_1969, corpus_dag, 1969);
corpus!(corpus_dag_1970, corpus_dag, 1970);
corpus!(corpus_dag_1971, corpus_dag, 1971);
corpus!(corpus_dag_1972, corpus_dag, 1972);
corpus!(corpus_dag_1973, corpus_dag, 1973);
corpus!(corpus_dag_1974, corpus_dag, 1974);
corpus!(corpus_dag_1975, corpus_dag, 1975);
corpus!(corpus_dag_1976, corpus_dag, 1976);
corpus!(corpus_dag_1977, corpus_dag, 1977);
corpus!(corpus_dag_1978, corpus_dag, 1978);
corpus!(corpus_dag_1979, corpus_dag, 1979);
corpus!(corpus_dag_1980, corpus_dag, 1980);
corpus!(corpus_dag_1981, corpus_dag, 1981);
corpus!(corpus_dag_1982, corpus_dag, 1982);
corpus!(corpus_dag_1983, corpus_dag, 1983);
corpus!(corpus_dag_1984, corpus_dag, 1984);
corpus!(corpus_dag_1985, corpus_dag, 1985);
corpus!(corpus_dag_1986, corpus_dag, 1986);
corpus!(corpus_dag_1987, corpus_dag, 1987);
corpus!(corpus_dag_1988, corpus_dag, 1988);
corpus!(corpus_dag_1989, corpus_dag, 1989);
corpus!(corpus_dag_1990, corpus_dag, 1990);
corpus!(corpus_dag_1991, corpus_dag, 1991);
corpus!(corpus_dag_1992, corpus_dag, 1992);
corpus!(corpus_dag_1993, corpus_dag, 1993);
corpus!(corpus_dag_1994, corpus_dag, 1994);
corpus!(corpus_dag_1995, corpus_dag, 1995);
corpus!(corpus_dag_1996, corpus_dag, 1996);
corpus!(corpus_dag_1997, corpus_dag, 1997);
corpus!(corpus_dag_1998, corpus_dag, 1998);
corpus!(corpus_dag_1999, corpus_dag, 1999);
corpus!(corpus_dag_2000, corpus_dag, 2000);
// Keluarga predikat: 840 kasus ber-seed.
corpus!(corpus_predikat_0001, corpus_predikat, 1);
corpus!(corpus_predikat_0002, corpus_predikat, 2);
corpus!(corpus_predikat_0003, corpus_predikat, 3);
corpus!(corpus_predikat_0004, corpus_predikat, 4);
corpus!(corpus_predikat_0005, corpus_predikat, 5);
corpus!(corpus_predikat_0006, corpus_predikat, 6);
corpus!(corpus_predikat_0007, corpus_predikat, 7);
corpus!(corpus_predikat_0008, corpus_predikat, 8);
corpus!(corpus_predikat_0009, corpus_predikat, 9);
corpus!(corpus_predikat_0010, corpus_predikat, 10);
corpus!(corpus_predikat_0011, corpus_predikat, 11);
corpus!(corpus_predikat_0012, corpus_predikat, 12);
corpus!(corpus_predikat_0013, corpus_predikat, 13);
corpus!(corpus_predikat_0014, corpus_predikat, 14);
corpus!(corpus_predikat_0015, corpus_predikat, 15);
corpus!(corpus_predikat_0016, corpus_predikat, 16);
corpus!(corpus_predikat_0017, corpus_predikat, 17);
corpus!(corpus_predikat_0018, corpus_predikat, 18);
corpus!(corpus_predikat_0019, corpus_predikat, 19);
corpus!(corpus_predikat_0020, corpus_predikat, 20);
corpus!(corpus_predikat_0021, corpus_predikat, 21);
corpus!(corpus_predikat_0022, corpus_predikat, 22);
corpus!(corpus_predikat_0023, corpus_predikat, 23);
corpus!(corpus_predikat_0024, corpus_predikat, 24);
corpus!(corpus_predikat_0025, corpus_predikat, 25);
corpus!(corpus_predikat_0026, corpus_predikat, 26);
corpus!(corpus_predikat_0027, corpus_predikat, 27);
corpus!(corpus_predikat_0028, corpus_predikat, 28);
corpus!(corpus_predikat_0029, corpus_predikat, 29);
corpus!(corpus_predikat_0030, corpus_predikat, 30);
corpus!(corpus_predikat_0031, corpus_predikat, 31);
corpus!(corpus_predikat_0032, corpus_predikat, 32);
corpus!(corpus_predikat_0033, corpus_predikat, 33);
corpus!(corpus_predikat_0034, corpus_predikat, 34);
corpus!(corpus_predikat_0035, corpus_predikat, 35);
corpus!(corpus_predikat_0036, corpus_predikat, 36);
corpus!(corpus_predikat_0037, corpus_predikat, 37);
corpus!(corpus_predikat_0038, corpus_predikat, 38);
corpus!(corpus_predikat_0039, corpus_predikat, 39);
corpus!(corpus_predikat_0040, corpus_predikat, 40);
corpus!(corpus_predikat_0041, corpus_predikat, 41);
corpus!(corpus_predikat_0042, corpus_predikat, 42);
corpus!(corpus_predikat_0043, corpus_predikat, 43);
corpus!(corpus_predikat_0044, corpus_predikat, 44);
corpus!(corpus_predikat_0045, corpus_predikat, 45);
corpus!(corpus_predikat_0046, corpus_predikat, 46);
corpus!(corpus_predikat_0047, corpus_predikat, 47);
corpus!(corpus_predikat_0048, corpus_predikat, 48);
corpus!(corpus_predikat_0049, corpus_predikat, 49);
corpus!(corpus_predikat_0050, corpus_predikat, 50);
corpus!(corpus_predikat_0051, corpus_predikat, 51);
corpus!(corpus_predikat_0052, corpus_predikat, 52);
corpus!(corpus_predikat_0053, corpus_predikat, 53);
corpus!(corpus_predikat_0054, corpus_predikat, 54);
corpus!(corpus_predikat_0055, corpus_predikat, 55);
corpus!(corpus_predikat_0056, corpus_predikat, 56);
corpus!(corpus_predikat_0057, corpus_predikat, 57);
corpus!(corpus_predikat_0058, corpus_predikat, 58);
corpus!(corpus_predikat_0059, corpus_predikat, 59);
corpus!(corpus_predikat_0060, corpus_predikat, 60);
corpus!(corpus_predikat_0061, corpus_predikat, 61);
corpus!(corpus_predikat_0062, corpus_predikat, 62);
corpus!(corpus_predikat_0063, corpus_predikat, 63);
corpus!(corpus_predikat_0064, corpus_predikat, 64);
corpus!(corpus_predikat_0065, corpus_predikat, 65);
corpus!(corpus_predikat_0066, corpus_predikat, 66);
corpus!(corpus_predikat_0067, corpus_predikat, 67);
corpus!(corpus_predikat_0068, corpus_predikat, 68);
corpus!(corpus_predikat_0069, corpus_predikat, 69);
corpus!(corpus_predikat_0070, corpus_predikat, 70);
corpus!(corpus_predikat_0071, corpus_predikat, 71);
corpus!(corpus_predikat_0072, corpus_predikat, 72);
corpus!(corpus_predikat_0073, corpus_predikat, 73);
corpus!(corpus_predikat_0074, corpus_predikat, 74);
corpus!(corpus_predikat_0075, corpus_predikat, 75);
corpus!(corpus_predikat_0076, corpus_predikat, 76);
corpus!(corpus_predikat_0077, corpus_predikat, 77);
corpus!(corpus_predikat_0078, corpus_predikat, 78);
corpus!(corpus_predikat_0079, corpus_predikat, 79);
corpus!(corpus_predikat_0080, corpus_predikat, 80);
corpus!(corpus_predikat_0081, corpus_predikat, 81);
corpus!(corpus_predikat_0082, corpus_predikat, 82);
corpus!(corpus_predikat_0083, corpus_predikat, 83);
corpus!(corpus_predikat_0084, corpus_predikat, 84);
corpus!(corpus_predikat_0085, corpus_predikat, 85);
corpus!(corpus_predikat_0086, corpus_predikat, 86);
corpus!(corpus_predikat_0087, corpus_predikat, 87);
corpus!(corpus_predikat_0088, corpus_predikat, 88);
corpus!(corpus_predikat_0089, corpus_predikat, 89);
corpus!(corpus_predikat_0090, corpus_predikat, 90);
corpus!(corpus_predikat_0091, corpus_predikat, 91);
corpus!(corpus_predikat_0092, corpus_predikat, 92);
corpus!(corpus_predikat_0093, corpus_predikat, 93);
corpus!(corpus_predikat_0094, corpus_predikat, 94);
corpus!(corpus_predikat_0095, corpus_predikat, 95);
corpus!(corpus_predikat_0096, corpus_predikat, 96);
corpus!(corpus_predikat_0097, corpus_predikat, 97);
corpus!(corpus_predikat_0098, corpus_predikat, 98);
corpus!(corpus_predikat_0099, corpus_predikat, 99);
corpus!(corpus_predikat_0100, corpus_predikat, 100);
corpus!(corpus_predikat_0101, corpus_predikat, 101);
corpus!(corpus_predikat_0102, corpus_predikat, 102);
corpus!(corpus_predikat_0103, corpus_predikat, 103);
corpus!(corpus_predikat_0104, corpus_predikat, 104);
corpus!(corpus_predikat_0105, corpus_predikat, 105);
corpus!(corpus_predikat_0106, corpus_predikat, 106);
corpus!(corpus_predikat_0107, corpus_predikat, 107);
corpus!(corpus_predikat_0108, corpus_predikat, 108);
corpus!(corpus_predikat_0109, corpus_predikat, 109);
corpus!(corpus_predikat_0110, corpus_predikat, 110);
corpus!(corpus_predikat_0111, corpus_predikat, 111);
corpus!(corpus_predikat_0112, corpus_predikat, 112);
corpus!(corpus_predikat_0113, corpus_predikat, 113);
corpus!(corpus_predikat_0114, corpus_predikat, 114);
corpus!(corpus_predikat_0115, corpus_predikat, 115);
corpus!(corpus_predikat_0116, corpus_predikat, 116);
corpus!(corpus_predikat_0117, corpus_predikat, 117);
corpus!(corpus_predikat_0118, corpus_predikat, 118);
corpus!(corpus_predikat_0119, corpus_predikat, 119);
corpus!(corpus_predikat_0120, corpus_predikat, 120);
corpus!(corpus_predikat_0121, corpus_predikat, 121);
corpus!(corpus_predikat_0122, corpus_predikat, 122);
corpus!(corpus_predikat_0123, corpus_predikat, 123);
corpus!(corpus_predikat_0124, corpus_predikat, 124);
corpus!(corpus_predikat_0125, corpus_predikat, 125);
corpus!(corpus_predikat_0126, corpus_predikat, 126);
corpus!(corpus_predikat_0127, corpus_predikat, 127);
corpus!(corpus_predikat_0128, corpus_predikat, 128);
corpus!(corpus_predikat_0129, corpus_predikat, 129);
corpus!(corpus_predikat_0130, corpus_predikat, 130);
corpus!(corpus_predikat_0131, corpus_predikat, 131);
corpus!(corpus_predikat_0132, corpus_predikat, 132);
corpus!(corpus_predikat_0133, corpus_predikat, 133);
corpus!(corpus_predikat_0134, corpus_predikat, 134);
corpus!(corpus_predikat_0135, corpus_predikat, 135);
corpus!(corpus_predikat_0136, corpus_predikat, 136);
corpus!(corpus_predikat_0137, corpus_predikat, 137);
corpus!(corpus_predikat_0138, corpus_predikat, 138);
corpus!(corpus_predikat_0139, corpus_predikat, 139);
corpus!(corpus_predikat_0140, corpus_predikat, 140);
corpus!(corpus_predikat_0141, corpus_predikat, 141);
corpus!(corpus_predikat_0142, corpus_predikat, 142);
corpus!(corpus_predikat_0143, corpus_predikat, 143);
corpus!(corpus_predikat_0144, corpus_predikat, 144);
corpus!(corpus_predikat_0145, corpus_predikat, 145);
corpus!(corpus_predikat_0146, corpus_predikat, 146);
corpus!(corpus_predikat_0147, corpus_predikat, 147);
corpus!(corpus_predikat_0148, corpus_predikat, 148);
corpus!(corpus_predikat_0149, corpus_predikat, 149);
corpus!(corpus_predikat_0150, corpus_predikat, 150);
corpus!(corpus_predikat_0151, corpus_predikat, 151);
corpus!(corpus_predikat_0152, corpus_predikat, 152);
corpus!(corpus_predikat_0153, corpus_predikat, 153);
corpus!(corpus_predikat_0154, corpus_predikat, 154);
corpus!(corpus_predikat_0155, corpus_predikat, 155);
corpus!(corpus_predikat_0156, corpus_predikat, 156);
corpus!(corpus_predikat_0157, corpus_predikat, 157);
corpus!(corpus_predikat_0158, corpus_predikat, 158);
corpus!(corpus_predikat_0159, corpus_predikat, 159);
corpus!(corpus_predikat_0160, corpus_predikat, 160);
corpus!(corpus_predikat_0161, corpus_predikat, 161);
corpus!(corpus_predikat_0162, corpus_predikat, 162);
corpus!(corpus_predikat_0163, corpus_predikat, 163);
corpus!(corpus_predikat_0164, corpus_predikat, 164);
corpus!(corpus_predikat_0165, corpus_predikat, 165);
corpus!(corpus_predikat_0166, corpus_predikat, 166);
corpus!(corpus_predikat_0167, corpus_predikat, 167);
corpus!(corpus_predikat_0168, corpus_predikat, 168);
corpus!(corpus_predikat_0169, corpus_predikat, 169);
corpus!(corpus_predikat_0170, corpus_predikat, 170);
corpus!(corpus_predikat_0171, corpus_predikat, 171);
corpus!(corpus_predikat_0172, corpus_predikat, 172);
corpus!(corpus_predikat_0173, corpus_predikat, 173);
corpus!(corpus_predikat_0174, corpus_predikat, 174);
corpus!(corpus_predikat_0175, corpus_predikat, 175);
corpus!(corpus_predikat_0176, corpus_predikat, 176);
corpus!(corpus_predikat_0177, corpus_predikat, 177);
corpus!(corpus_predikat_0178, corpus_predikat, 178);
corpus!(corpus_predikat_0179, corpus_predikat, 179);
corpus!(corpus_predikat_0180, corpus_predikat, 180);
corpus!(corpus_predikat_0181, corpus_predikat, 181);
corpus!(corpus_predikat_0182, corpus_predikat, 182);
corpus!(corpus_predikat_0183, corpus_predikat, 183);
corpus!(corpus_predikat_0184, corpus_predikat, 184);
corpus!(corpus_predikat_0185, corpus_predikat, 185);
corpus!(corpus_predikat_0186, corpus_predikat, 186);
corpus!(corpus_predikat_0187, corpus_predikat, 187);
corpus!(corpus_predikat_0188, corpus_predikat, 188);
corpus!(corpus_predikat_0189, corpus_predikat, 189);
corpus!(corpus_predikat_0190, corpus_predikat, 190);
corpus!(corpus_predikat_0191, corpus_predikat, 191);
corpus!(corpus_predikat_0192, corpus_predikat, 192);
corpus!(corpus_predikat_0193, corpus_predikat, 193);
corpus!(corpus_predikat_0194, corpus_predikat, 194);
corpus!(corpus_predikat_0195, corpus_predikat, 195);
corpus!(corpus_predikat_0196, corpus_predikat, 196);
corpus!(corpus_predikat_0197, corpus_predikat, 197);
corpus!(corpus_predikat_0198, corpus_predikat, 198);
corpus!(corpus_predikat_0199, corpus_predikat, 199);
corpus!(corpus_predikat_0200, corpus_predikat, 200);
corpus!(corpus_predikat_0201, corpus_predikat, 201);
corpus!(corpus_predikat_0202, corpus_predikat, 202);
corpus!(corpus_predikat_0203, corpus_predikat, 203);
corpus!(corpus_predikat_0204, corpus_predikat, 204);
corpus!(corpus_predikat_0205, corpus_predikat, 205);
corpus!(corpus_predikat_0206, corpus_predikat, 206);
corpus!(corpus_predikat_0207, corpus_predikat, 207);
corpus!(corpus_predikat_0208, corpus_predikat, 208);
corpus!(corpus_predikat_0209, corpus_predikat, 209);
corpus!(corpus_predikat_0210, corpus_predikat, 210);
corpus!(corpus_predikat_0211, corpus_predikat, 211);
corpus!(corpus_predikat_0212, corpus_predikat, 212);
corpus!(corpus_predikat_0213, corpus_predikat, 213);
corpus!(corpus_predikat_0214, corpus_predikat, 214);
corpus!(corpus_predikat_0215, corpus_predikat, 215);
corpus!(corpus_predikat_0216, corpus_predikat, 216);
corpus!(corpus_predikat_0217, corpus_predikat, 217);
corpus!(corpus_predikat_0218, corpus_predikat, 218);
corpus!(corpus_predikat_0219, corpus_predikat, 219);
corpus!(corpus_predikat_0220, corpus_predikat, 220);
corpus!(corpus_predikat_0221, corpus_predikat, 221);
corpus!(corpus_predikat_0222, corpus_predikat, 222);
corpus!(corpus_predikat_0223, corpus_predikat, 223);
corpus!(corpus_predikat_0224, corpus_predikat, 224);
corpus!(corpus_predikat_0225, corpus_predikat, 225);
corpus!(corpus_predikat_0226, corpus_predikat, 226);
corpus!(corpus_predikat_0227, corpus_predikat, 227);
corpus!(corpus_predikat_0228, corpus_predikat, 228);
corpus!(corpus_predikat_0229, corpus_predikat, 229);
corpus!(corpus_predikat_0230, corpus_predikat, 230);
corpus!(corpus_predikat_0231, corpus_predikat, 231);
corpus!(corpus_predikat_0232, corpus_predikat, 232);
corpus!(corpus_predikat_0233, corpus_predikat, 233);
corpus!(corpus_predikat_0234, corpus_predikat, 234);
corpus!(corpus_predikat_0235, corpus_predikat, 235);
corpus!(corpus_predikat_0236, corpus_predikat, 236);
corpus!(corpus_predikat_0237, corpus_predikat, 237);
corpus!(corpus_predikat_0238, corpus_predikat, 238);
corpus!(corpus_predikat_0239, corpus_predikat, 239);
corpus!(corpus_predikat_0240, corpus_predikat, 240);
corpus!(corpus_predikat_0241, corpus_predikat, 241);
corpus!(corpus_predikat_0242, corpus_predikat, 242);
corpus!(corpus_predikat_0243, corpus_predikat, 243);
corpus!(corpus_predikat_0244, corpus_predikat, 244);
corpus!(corpus_predikat_0245, corpus_predikat, 245);
corpus!(corpus_predikat_0246, corpus_predikat, 246);
corpus!(corpus_predikat_0247, corpus_predikat, 247);
corpus!(corpus_predikat_0248, corpus_predikat, 248);
corpus!(corpus_predikat_0249, corpus_predikat, 249);
corpus!(corpus_predikat_0250, corpus_predikat, 250);
corpus!(corpus_predikat_0251, corpus_predikat, 251);
corpus!(corpus_predikat_0252, corpus_predikat, 252);
corpus!(corpus_predikat_0253, corpus_predikat, 253);
corpus!(corpus_predikat_0254, corpus_predikat, 254);
corpus!(corpus_predikat_0255, corpus_predikat, 255);
corpus!(corpus_predikat_0256, corpus_predikat, 256);
corpus!(corpus_predikat_0257, corpus_predikat, 257);
corpus!(corpus_predikat_0258, corpus_predikat, 258);
corpus!(corpus_predikat_0259, corpus_predikat, 259);
corpus!(corpus_predikat_0260, corpus_predikat, 260);
corpus!(corpus_predikat_0261, corpus_predikat, 261);
corpus!(corpus_predikat_0262, corpus_predikat, 262);
corpus!(corpus_predikat_0263, corpus_predikat, 263);
corpus!(corpus_predikat_0264, corpus_predikat, 264);
corpus!(corpus_predikat_0265, corpus_predikat, 265);
corpus!(corpus_predikat_0266, corpus_predikat, 266);
corpus!(corpus_predikat_0267, corpus_predikat, 267);
corpus!(corpus_predikat_0268, corpus_predikat, 268);
corpus!(corpus_predikat_0269, corpus_predikat, 269);
corpus!(corpus_predikat_0270, corpus_predikat, 270);
corpus!(corpus_predikat_0271, corpus_predikat, 271);
corpus!(corpus_predikat_0272, corpus_predikat, 272);
corpus!(corpus_predikat_0273, corpus_predikat, 273);
corpus!(corpus_predikat_0274, corpus_predikat, 274);
corpus!(corpus_predikat_0275, corpus_predikat, 275);
corpus!(corpus_predikat_0276, corpus_predikat, 276);
corpus!(corpus_predikat_0277, corpus_predikat, 277);
corpus!(corpus_predikat_0278, corpus_predikat, 278);
corpus!(corpus_predikat_0279, corpus_predikat, 279);
corpus!(corpus_predikat_0280, corpus_predikat, 280);
corpus!(corpus_predikat_0281, corpus_predikat, 281);
corpus!(corpus_predikat_0282, corpus_predikat, 282);
corpus!(corpus_predikat_0283, corpus_predikat, 283);
corpus!(corpus_predikat_0284, corpus_predikat, 284);
corpus!(corpus_predikat_0285, corpus_predikat, 285);
corpus!(corpus_predikat_0286, corpus_predikat, 286);
corpus!(corpus_predikat_0287, corpus_predikat, 287);
corpus!(corpus_predikat_0288, corpus_predikat, 288);
corpus!(corpus_predikat_0289, corpus_predikat, 289);
corpus!(corpus_predikat_0290, corpus_predikat, 290);
corpus!(corpus_predikat_0291, corpus_predikat, 291);
corpus!(corpus_predikat_0292, corpus_predikat, 292);
corpus!(corpus_predikat_0293, corpus_predikat, 293);
corpus!(corpus_predikat_0294, corpus_predikat, 294);
corpus!(corpus_predikat_0295, corpus_predikat, 295);
corpus!(corpus_predikat_0296, corpus_predikat, 296);
corpus!(corpus_predikat_0297, corpus_predikat, 297);
corpus!(corpus_predikat_0298, corpus_predikat, 298);
corpus!(corpus_predikat_0299, corpus_predikat, 299);
corpus!(corpus_predikat_0300, corpus_predikat, 300);
corpus!(corpus_predikat_0301, corpus_predikat, 301);
corpus!(corpus_predikat_0302, corpus_predikat, 302);
corpus!(corpus_predikat_0303, corpus_predikat, 303);
corpus!(corpus_predikat_0304, corpus_predikat, 304);
corpus!(corpus_predikat_0305, corpus_predikat, 305);
corpus!(corpus_predikat_0306, corpus_predikat, 306);
corpus!(corpus_predikat_0307, corpus_predikat, 307);
corpus!(corpus_predikat_0308, corpus_predikat, 308);
corpus!(corpus_predikat_0309, corpus_predikat, 309);
corpus!(corpus_predikat_0310, corpus_predikat, 310);
corpus!(corpus_predikat_0311, corpus_predikat, 311);
corpus!(corpus_predikat_0312, corpus_predikat, 312);
corpus!(corpus_predikat_0313, corpus_predikat, 313);
corpus!(corpus_predikat_0314, corpus_predikat, 314);
corpus!(corpus_predikat_0315, corpus_predikat, 315);
corpus!(corpus_predikat_0316, corpus_predikat, 316);
corpus!(corpus_predikat_0317, corpus_predikat, 317);
corpus!(corpus_predikat_0318, corpus_predikat, 318);
corpus!(corpus_predikat_0319, corpus_predikat, 319);
corpus!(corpus_predikat_0320, corpus_predikat, 320);
corpus!(corpus_predikat_0321, corpus_predikat, 321);
corpus!(corpus_predikat_0322, corpus_predikat, 322);
corpus!(corpus_predikat_0323, corpus_predikat, 323);
corpus!(corpus_predikat_0324, corpus_predikat, 324);
corpus!(corpus_predikat_0325, corpus_predikat, 325);
corpus!(corpus_predikat_0326, corpus_predikat, 326);
corpus!(corpus_predikat_0327, corpus_predikat, 327);
corpus!(corpus_predikat_0328, corpus_predikat, 328);
corpus!(corpus_predikat_0329, corpus_predikat, 329);
corpus!(corpus_predikat_0330, corpus_predikat, 330);
corpus!(corpus_predikat_0331, corpus_predikat, 331);
corpus!(corpus_predikat_0332, corpus_predikat, 332);
corpus!(corpus_predikat_0333, corpus_predikat, 333);
corpus!(corpus_predikat_0334, corpus_predikat, 334);
corpus!(corpus_predikat_0335, corpus_predikat, 335);
corpus!(corpus_predikat_0336, corpus_predikat, 336);
corpus!(corpus_predikat_0337, corpus_predikat, 337);
corpus!(corpus_predikat_0338, corpus_predikat, 338);
corpus!(corpus_predikat_0339, corpus_predikat, 339);
corpus!(corpus_predikat_0340, corpus_predikat, 340);
corpus!(corpus_predikat_0341, corpus_predikat, 341);
corpus!(corpus_predikat_0342, corpus_predikat, 342);
corpus!(corpus_predikat_0343, corpus_predikat, 343);
corpus!(corpus_predikat_0344, corpus_predikat, 344);
corpus!(corpus_predikat_0345, corpus_predikat, 345);
corpus!(corpus_predikat_0346, corpus_predikat, 346);
corpus!(corpus_predikat_0347, corpus_predikat, 347);
corpus!(corpus_predikat_0348, corpus_predikat, 348);
corpus!(corpus_predikat_0349, corpus_predikat, 349);
corpus!(corpus_predikat_0350, corpus_predikat, 350);
corpus!(corpus_predikat_0351, corpus_predikat, 351);
corpus!(corpus_predikat_0352, corpus_predikat, 352);
corpus!(corpus_predikat_0353, corpus_predikat, 353);
corpus!(corpus_predikat_0354, corpus_predikat, 354);
corpus!(corpus_predikat_0355, corpus_predikat, 355);
corpus!(corpus_predikat_0356, corpus_predikat, 356);
corpus!(corpus_predikat_0357, corpus_predikat, 357);
corpus!(corpus_predikat_0358, corpus_predikat, 358);
corpus!(corpus_predikat_0359, corpus_predikat, 359);
corpus!(corpus_predikat_0360, corpus_predikat, 360);
corpus!(corpus_predikat_0361, corpus_predikat, 361);
corpus!(corpus_predikat_0362, corpus_predikat, 362);
corpus!(corpus_predikat_0363, corpus_predikat, 363);
corpus!(corpus_predikat_0364, corpus_predikat, 364);
corpus!(corpus_predikat_0365, corpus_predikat, 365);
corpus!(corpus_predikat_0366, corpus_predikat, 366);
corpus!(corpus_predikat_0367, corpus_predikat, 367);
corpus!(corpus_predikat_0368, corpus_predikat, 368);
corpus!(corpus_predikat_0369, corpus_predikat, 369);
corpus!(corpus_predikat_0370, corpus_predikat, 370);
corpus!(corpus_predikat_0371, corpus_predikat, 371);
corpus!(corpus_predikat_0372, corpus_predikat, 372);
corpus!(corpus_predikat_0373, corpus_predikat, 373);
corpus!(corpus_predikat_0374, corpus_predikat, 374);
corpus!(corpus_predikat_0375, corpus_predikat, 375);
corpus!(corpus_predikat_0376, corpus_predikat, 376);
corpus!(corpus_predikat_0377, corpus_predikat, 377);
corpus!(corpus_predikat_0378, corpus_predikat, 378);
corpus!(corpus_predikat_0379, corpus_predikat, 379);
corpus!(corpus_predikat_0380, corpus_predikat, 380);
corpus!(corpus_predikat_0381, corpus_predikat, 381);
corpus!(corpus_predikat_0382, corpus_predikat, 382);
corpus!(corpus_predikat_0383, corpus_predikat, 383);
corpus!(corpus_predikat_0384, corpus_predikat, 384);
corpus!(corpus_predikat_0385, corpus_predikat, 385);
corpus!(corpus_predikat_0386, corpus_predikat, 386);
corpus!(corpus_predikat_0387, corpus_predikat, 387);
corpus!(corpus_predikat_0388, corpus_predikat, 388);
corpus!(corpus_predikat_0389, corpus_predikat, 389);
corpus!(corpus_predikat_0390, corpus_predikat, 390);
corpus!(corpus_predikat_0391, corpus_predikat, 391);
corpus!(corpus_predikat_0392, corpus_predikat, 392);
corpus!(corpus_predikat_0393, corpus_predikat, 393);
corpus!(corpus_predikat_0394, corpus_predikat, 394);
corpus!(corpus_predikat_0395, corpus_predikat, 395);
corpus!(corpus_predikat_0396, corpus_predikat, 396);
corpus!(corpus_predikat_0397, corpus_predikat, 397);
corpus!(corpus_predikat_0398, corpus_predikat, 398);
corpus!(corpus_predikat_0399, corpus_predikat, 399);
corpus!(corpus_predikat_0400, corpus_predikat, 400);
corpus!(corpus_predikat_0401, corpus_predikat, 401);
corpus!(corpus_predikat_0402, corpus_predikat, 402);
corpus!(corpus_predikat_0403, corpus_predikat, 403);
corpus!(corpus_predikat_0404, corpus_predikat, 404);
corpus!(corpus_predikat_0405, corpus_predikat, 405);
corpus!(corpus_predikat_0406, corpus_predikat, 406);
corpus!(corpus_predikat_0407, corpus_predikat, 407);
corpus!(corpus_predikat_0408, corpus_predikat, 408);
corpus!(corpus_predikat_0409, corpus_predikat, 409);
corpus!(corpus_predikat_0410, corpus_predikat, 410);
corpus!(corpus_predikat_0411, corpus_predikat, 411);
corpus!(corpus_predikat_0412, corpus_predikat, 412);
corpus!(corpus_predikat_0413, corpus_predikat, 413);
corpus!(corpus_predikat_0414, corpus_predikat, 414);
corpus!(corpus_predikat_0415, corpus_predikat, 415);
corpus!(corpus_predikat_0416, corpus_predikat, 416);
corpus!(corpus_predikat_0417, corpus_predikat, 417);
corpus!(corpus_predikat_0418, corpus_predikat, 418);
corpus!(corpus_predikat_0419, corpus_predikat, 419);
corpus!(corpus_predikat_0420, corpus_predikat, 420);
corpus!(corpus_predikat_0421, corpus_predikat, 421);
corpus!(corpus_predikat_0422, corpus_predikat, 422);
corpus!(corpus_predikat_0423, corpus_predikat, 423);
corpus!(corpus_predikat_0424, corpus_predikat, 424);
corpus!(corpus_predikat_0425, corpus_predikat, 425);
corpus!(corpus_predikat_0426, corpus_predikat, 426);
corpus!(corpus_predikat_0427, corpus_predikat, 427);
corpus!(corpus_predikat_0428, corpus_predikat, 428);
corpus!(corpus_predikat_0429, corpus_predikat, 429);
corpus!(corpus_predikat_0430, corpus_predikat, 430);
corpus!(corpus_predikat_0431, corpus_predikat, 431);
corpus!(corpus_predikat_0432, corpus_predikat, 432);
corpus!(corpus_predikat_0433, corpus_predikat, 433);
corpus!(corpus_predikat_0434, corpus_predikat, 434);
corpus!(corpus_predikat_0435, corpus_predikat, 435);
corpus!(corpus_predikat_0436, corpus_predikat, 436);
corpus!(corpus_predikat_0437, corpus_predikat, 437);
corpus!(corpus_predikat_0438, corpus_predikat, 438);
corpus!(corpus_predikat_0439, corpus_predikat, 439);
corpus!(corpus_predikat_0440, corpus_predikat, 440);
corpus!(corpus_predikat_0441, corpus_predikat, 441);
corpus!(corpus_predikat_0442, corpus_predikat, 442);
corpus!(corpus_predikat_0443, corpus_predikat, 443);
corpus!(corpus_predikat_0444, corpus_predikat, 444);
corpus!(corpus_predikat_0445, corpus_predikat, 445);
corpus!(corpus_predikat_0446, corpus_predikat, 446);
corpus!(corpus_predikat_0447, corpus_predikat, 447);
corpus!(corpus_predikat_0448, corpus_predikat, 448);
corpus!(corpus_predikat_0449, corpus_predikat, 449);
corpus!(corpus_predikat_0450, corpus_predikat, 450);
corpus!(corpus_predikat_0451, corpus_predikat, 451);
corpus!(corpus_predikat_0452, corpus_predikat, 452);
corpus!(corpus_predikat_0453, corpus_predikat, 453);
corpus!(corpus_predikat_0454, corpus_predikat, 454);
corpus!(corpus_predikat_0455, corpus_predikat, 455);
corpus!(corpus_predikat_0456, corpus_predikat, 456);
corpus!(corpus_predikat_0457, corpus_predikat, 457);
corpus!(corpus_predikat_0458, corpus_predikat, 458);
corpus!(corpus_predikat_0459, corpus_predikat, 459);
corpus!(corpus_predikat_0460, corpus_predikat, 460);
corpus!(corpus_predikat_0461, corpus_predikat, 461);
corpus!(corpus_predikat_0462, corpus_predikat, 462);
corpus!(corpus_predikat_0463, corpus_predikat, 463);
corpus!(corpus_predikat_0464, corpus_predikat, 464);
corpus!(corpus_predikat_0465, corpus_predikat, 465);
corpus!(corpus_predikat_0466, corpus_predikat, 466);
corpus!(corpus_predikat_0467, corpus_predikat, 467);
corpus!(corpus_predikat_0468, corpus_predikat, 468);
corpus!(corpus_predikat_0469, corpus_predikat, 469);
corpus!(corpus_predikat_0470, corpus_predikat, 470);
corpus!(corpus_predikat_0471, corpus_predikat, 471);
corpus!(corpus_predikat_0472, corpus_predikat, 472);
corpus!(corpus_predikat_0473, corpus_predikat, 473);
corpus!(corpus_predikat_0474, corpus_predikat, 474);
corpus!(corpus_predikat_0475, corpus_predikat, 475);
corpus!(corpus_predikat_0476, corpus_predikat, 476);
corpus!(corpus_predikat_0477, corpus_predikat, 477);
corpus!(corpus_predikat_0478, corpus_predikat, 478);
corpus!(corpus_predikat_0479, corpus_predikat, 479);
corpus!(corpus_predikat_0480, corpus_predikat, 480);
corpus!(corpus_predikat_0481, corpus_predikat, 481);
corpus!(corpus_predikat_0482, corpus_predikat, 482);
corpus!(corpus_predikat_0483, corpus_predikat, 483);
corpus!(corpus_predikat_0484, corpus_predikat, 484);
corpus!(corpus_predikat_0485, corpus_predikat, 485);
corpus!(corpus_predikat_0486, corpus_predikat, 486);
corpus!(corpus_predikat_0487, corpus_predikat, 487);
corpus!(corpus_predikat_0488, corpus_predikat, 488);
corpus!(corpus_predikat_0489, corpus_predikat, 489);
corpus!(corpus_predikat_0490, corpus_predikat, 490);
corpus!(corpus_predikat_0491, corpus_predikat, 491);
corpus!(corpus_predikat_0492, corpus_predikat, 492);
corpus!(corpus_predikat_0493, corpus_predikat, 493);
corpus!(corpus_predikat_0494, corpus_predikat, 494);
corpus!(corpus_predikat_0495, corpus_predikat, 495);
corpus!(corpus_predikat_0496, corpus_predikat, 496);
corpus!(corpus_predikat_0497, corpus_predikat, 497);
corpus!(corpus_predikat_0498, corpus_predikat, 498);
corpus!(corpus_predikat_0499, corpus_predikat, 499);
corpus!(corpus_predikat_0500, corpus_predikat, 500);
corpus!(corpus_predikat_0501, corpus_predikat, 501);
corpus!(corpus_predikat_0502, corpus_predikat, 502);
corpus!(corpus_predikat_0503, corpus_predikat, 503);
corpus!(corpus_predikat_0504, corpus_predikat, 504);
corpus!(corpus_predikat_0505, corpus_predikat, 505);
corpus!(corpus_predikat_0506, corpus_predikat, 506);
corpus!(corpus_predikat_0507, corpus_predikat, 507);
corpus!(corpus_predikat_0508, corpus_predikat, 508);
corpus!(corpus_predikat_0509, corpus_predikat, 509);
corpus!(corpus_predikat_0510, corpus_predikat, 510);
corpus!(corpus_predikat_0511, corpus_predikat, 511);
corpus!(corpus_predikat_0512, corpus_predikat, 512);
corpus!(corpus_predikat_0513, corpus_predikat, 513);
corpus!(corpus_predikat_0514, corpus_predikat, 514);
corpus!(corpus_predikat_0515, corpus_predikat, 515);
corpus!(corpus_predikat_0516, corpus_predikat, 516);
corpus!(corpus_predikat_0517, corpus_predikat, 517);
corpus!(corpus_predikat_0518, corpus_predikat, 518);
corpus!(corpus_predikat_0519, corpus_predikat, 519);
corpus!(corpus_predikat_0520, corpus_predikat, 520);
corpus!(corpus_predikat_0521, corpus_predikat, 521);
corpus!(corpus_predikat_0522, corpus_predikat, 522);
corpus!(corpus_predikat_0523, corpus_predikat, 523);
corpus!(corpus_predikat_0524, corpus_predikat, 524);
corpus!(corpus_predikat_0525, corpus_predikat, 525);
corpus!(corpus_predikat_0526, corpus_predikat, 526);
corpus!(corpus_predikat_0527, corpus_predikat, 527);
corpus!(corpus_predikat_0528, corpus_predikat, 528);
corpus!(corpus_predikat_0529, corpus_predikat, 529);
corpus!(corpus_predikat_0530, corpus_predikat, 530);
corpus!(corpus_predikat_0531, corpus_predikat, 531);
corpus!(corpus_predikat_0532, corpus_predikat, 532);
corpus!(corpus_predikat_0533, corpus_predikat, 533);
corpus!(corpus_predikat_0534, corpus_predikat, 534);
corpus!(corpus_predikat_0535, corpus_predikat, 535);
corpus!(corpus_predikat_0536, corpus_predikat, 536);
corpus!(corpus_predikat_0537, corpus_predikat, 537);
corpus!(corpus_predikat_0538, corpus_predikat, 538);
corpus!(corpus_predikat_0539, corpus_predikat, 539);
corpus!(corpus_predikat_0540, corpus_predikat, 540);
corpus!(corpus_predikat_0541, corpus_predikat, 541);
corpus!(corpus_predikat_0542, corpus_predikat, 542);
corpus!(corpus_predikat_0543, corpus_predikat, 543);
corpus!(corpus_predikat_0544, corpus_predikat, 544);
corpus!(corpus_predikat_0545, corpus_predikat, 545);
corpus!(corpus_predikat_0546, corpus_predikat, 546);
corpus!(corpus_predikat_0547, corpus_predikat, 547);
corpus!(corpus_predikat_0548, corpus_predikat, 548);
corpus!(corpus_predikat_0549, corpus_predikat, 549);
corpus!(corpus_predikat_0550, corpus_predikat, 550);
corpus!(corpus_predikat_0551, corpus_predikat, 551);
corpus!(corpus_predikat_0552, corpus_predikat, 552);
corpus!(corpus_predikat_0553, corpus_predikat, 553);
corpus!(corpus_predikat_0554, corpus_predikat, 554);
corpus!(corpus_predikat_0555, corpus_predikat, 555);
corpus!(corpus_predikat_0556, corpus_predikat, 556);
corpus!(corpus_predikat_0557, corpus_predikat, 557);
corpus!(corpus_predikat_0558, corpus_predikat, 558);
corpus!(corpus_predikat_0559, corpus_predikat, 559);
corpus!(corpus_predikat_0560, corpus_predikat, 560);
corpus!(corpus_predikat_0561, corpus_predikat, 561);
corpus!(corpus_predikat_0562, corpus_predikat, 562);
corpus!(corpus_predikat_0563, corpus_predikat, 563);
corpus!(corpus_predikat_0564, corpus_predikat, 564);
corpus!(corpus_predikat_0565, corpus_predikat, 565);
corpus!(corpus_predikat_0566, corpus_predikat, 566);
corpus!(corpus_predikat_0567, corpus_predikat, 567);
corpus!(corpus_predikat_0568, corpus_predikat, 568);
corpus!(corpus_predikat_0569, corpus_predikat, 569);
corpus!(corpus_predikat_0570, corpus_predikat, 570);
corpus!(corpus_predikat_0571, corpus_predikat, 571);
corpus!(corpus_predikat_0572, corpus_predikat, 572);
corpus!(corpus_predikat_0573, corpus_predikat, 573);
corpus!(corpus_predikat_0574, corpus_predikat, 574);
corpus!(corpus_predikat_0575, corpus_predikat, 575);
corpus!(corpus_predikat_0576, corpus_predikat, 576);
corpus!(corpus_predikat_0577, corpus_predikat, 577);
corpus!(corpus_predikat_0578, corpus_predikat, 578);
corpus!(corpus_predikat_0579, corpus_predikat, 579);
corpus!(corpus_predikat_0580, corpus_predikat, 580);
corpus!(corpus_predikat_0581, corpus_predikat, 581);
corpus!(corpus_predikat_0582, corpus_predikat, 582);
corpus!(corpus_predikat_0583, corpus_predikat, 583);
corpus!(corpus_predikat_0584, corpus_predikat, 584);
corpus!(corpus_predikat_0585, corpus_predikat, 585);
corpus!(corpus_predikat_0586, corpus_predikat, 586);
corpus!(corpus_predikat_0587, corpus_predikat, 587);
corpus!(corpus_predikat_0588, corpus_predikat, 588);
corpus!(corpus_predikat_0589, corpus_predikat, 589);
corpus!(corpus_predikat_0590, corpus_predikat, 590);
corpus!(corpus_predikat_0591, corpus_predikat, 591);
corpus!(corpus_predikat_0592, corpus_predikat, 592);
corpus!(corpus_predikat_0593, corpus_predikat, 593);
corpus!(corpus_predikat_0594, corpus_predikat, 594);
corpus!(corpus_predikat_0595, corpus_predikat, 595);
corpus!(corpus_predikat_0596, corpus_predikat, 596);
corpus!(corpus_predikat_0597, corpus_predikat, 597);
corpus!(corpus_predikat_0598, corpus_predikat, 598);
corpus!(corpus_predikat_0599, corpus_predikat, 599);
corpus!(corpus_predikat_0600, corpus_predikat, 600);
corpus!(corpus_predikat_0601, corpus_predikat, 601);
corpus!(corpus_predikat_0602, corpus_predikat, 602);
corpus!(corpus_predikat_0603, corpus_predikat, 603);
corpus!(corpus_predikat_0604, corpus_predikat, 604);
corpus!(corpus_predikat_0605, corpus_predikat, 605);
corpus!(corpus_predikat_0606, corpus_predikat, 606);
corpus!(corpus_predikat_0607, corpus_predikat, 607);
corpus!(corpus_predikat_0608, corpus_predikat, 608);
corpus!(corpus_predikat_0609, corpus_predikat, 609);
corpus!(corpus_predikat_0610, corpus_predikat, 610);
corpus!(corpus_predikat_0611, corpus_predikat, 611);
corpus!(corpus_predikat_0612, corpus_predikat, 612);
corpus!(corpus_predikat_0613, corpus_predikat, 613);
corpus!(corpus_predikat_0614, corpus_predikat, 614);
corpus!(corpus_predikat_0615, corpus_predikat, 615);
corpus!(corpus_predikat_0616, corpus_predikat, 616);
corpus!(corpus_predikat_0617, corpus_predikat, 617);
corpus!(corpus_predikat_0618, corpus_predikat, 618);
corpus!(corpus_predikat_0619, corpus_predikat, 619);
corpus!(corpus_predikat_0620, corpus_predikat, 620);
corpus!(corpus_predikat_0621, corpus_predikat, 621);
corpus!(corpus_predikat_0622, corpus_predikat, 622);
corpus!(corpus_predikat_0623, corpus_predikat, 623);
corpus!(corpus_predikat_0624, corpus_predikat, 624);
corpus!(corpus_predikat_0625, corpus_predikat, 625);
corpus!(corpus_predikat_0626, corpus_predikat, 626);
corpus!(corpus_predikat_0627, corpus_predikat, 627);
corpus!(corpus_predikat_0628, corpus_predikat, 628);
corpus!(corpus_predikat_0629, corpus_predikat, 629);
corpus!(corpus_predikat_0630, corpus_predikat, 630);
corpus!(corpus_predikat_0631, corpus_predikat, 631);
corpus!(corpus_predikat_0632, corpus_predikat, 632);
corpus!(corpus_predikat_0633, corpus_predikat, 633);
corpus!(corpus_predikat_0634, corpus_predikat, 634);
corpus!(corpus_predikat_0635, corpus_predikat, 635);
corpus!(corpus_predikat_0636, corpus_predikat, 636);
corpus!(corpus_predikat_0637, corpus_predikat, 637);
corpus!(corpus_predikat_0638, corpus_predikat, 638);
corpus!(corpus_predikat_0639, corpus_predikat, 639);
corpus!(corpus_predikat_0640, corpus_predikat, 640);
corpus!(corpus_predikat_0641, corpus_predikat, 641);
corpus!(corpus_predikat_0642, corpus_predikat, 642);
corpus!(corpus_predikat_0643, corpus_predikat, 643);
corpus!(corpus_predikat_0644, corpus_predikat, 644);
corpus!(corpus_predikat_0645, corpus_predikat, 645);
corpus!(corpus_predikat_0646, corpus_predikat, 646);
corpus!(corpus_predikat_0647, corpus_predikat, 647);
corpus!(corpus_predikat_0648, corpus_predikat, 648);
corpus!(corpus_predikat_0649, corpus_predikat, 649);
corpus!(corpus_predikat_0650, corpus_predikat, 650);
corpus!(corpus_predikat_0651, corpus_predikat, 651);
corpus!(corpus_predikat_0652, corpus_predikat, 652);
corpus!(corpus_predikat_0653, corpus_predikat, 653);
corpus!(corpus_predikat_0654, corpus_predikat, 654);
corpus!(corpus_predikat_0655, corpus_predikat, 655);
corpus!(corpus_predikat_0656, corpus_predikat, 656);
corpus!(corpus_predikat_0657, corpus_predikat, 657);
corpus!(corpus_predikat_0658, corpus_predikat, 658);
corpus!(corpus_predikat_0659, corpus_predikat, 659);
corpus!(corpus_predikat_0660, corpus_predikat, 660);
corpus!(corpus_predikat_0661, corpus_predikat, 661);
corpus!(corpus_predikat_0662, corpus_predikat, 662);
corpus!(corpus_predikat_0663, corpus_predikat, 663);
corpus!(corpus_predikat_0664, corpus_predikat, 664);
corpus!(corpus_predikat_0665, corpus_predikat, 665);
corpus!(corpus_predikat_0666, corpus_predikat, 666);
corpus!(corpus_predikat_0667, corpus_predikat, 667);
corpus!(corpus_predikat_0668, corpus_predikat, 668);
corpus!(corpus_predikat_0669, corpus_predikat, 669);
corpus!(corpus_predikat_0670, corpus_predikat, 670);
corpus!(corpus_predikat_0671, corpus_predikat, 671);
corpus!(corpus_predikat_0672, corpus_predikat, 672);
corpus!(corpus_predikat_0673, corpus_predikat, 673);
corpus!(corpus_predikat_0674, corpus_predikat, 674);
corpus!(corpus_predikat_0675, corpus_predikat, 675);
corpus!(corpus_predikat_0676, corpus_predikat, 676);
corpus!(corpus_predikat_0677, corpus_predikat, 677);
corpus!(corpus_predikat_0678, corpus_predikat, 678);
corpus!(corpus_predikat_0679, corpus_predikat, 679);
corpus!(corpus_predikat_0680, corpus_predikat, 680);
corpus!(corpus_predikat_0681, corpus_predikat, 681);
corpus!(corpus_predikat_0682, corpus_predikat, 682);
corpus!(corpus_predikat_0683, corpus_predikat, 683);
corpus!(corpus_predikat_0684, corpus_predikat, 684);
corpus!(corpus_predikat_0685, corpus_predikat, 685);
corpus!(corpus_predikat_0686, corpus_predikat, 686);
corpus!(corpus_predikat_0687, corpus_predikat, 687);
corpus!(corpus_predikat_0688, corpus_predikat, 688);
corpus!(corpus_predikat_0689, corpus_predikat, 689);
corpus!(corpus_predikat_0690, corpus_predikat, 690);
corpus!(corpus_predikat_0691, corpus_predikat, 691);
corpus!(corpus_predikat_0692, corpus_predikat, 692);
corpus!(corpus_predikat_0693, corpus_predikat, 693);
corpus!(corpus_predikat_0694, corpus_predikat, 694);
corpus!(corpus_predikat_0695, corpus_predikat, 695);
corpus!(corpus_predikat_0696, corpus_predikat, 696);
corpus!(corpus_predikat_0697, corpus_predikat, 697);
corpus!(corpus_predikat_0698, corpus_predikat, 698);
corpus!(corpus_predikat_0699, corpus_predikat, 699);
corpus!(corpus_predikat_0700, corpus_predikat, 700);
corpus!(corpus_predikat_0701, corpus_predikat, 701);
corpus!(corpus_predikat_0702, corpus_predikat, 702);
corpus!(corpus_predikat_0703, corpus_predikat, 703);
corpus!(corpus_predikat_0704, corpus_predikat, 704);
corpus!(corpus_predikat_0705, corpus_predikat, 705);
corpus!(corpus_predikat_0706, corpus_predikat, 706);
corpus!(corpus_predikat_0707, corpus_predikat, 707);
corpus!(corpus_predikat_0708, corpus_predikat, 708);
corpus!(corpus_predikat_0709, corpus_predikat, 709);
corpus!(corpus_predikat_0710, corpus_predikat, 710);
corpus!(corpus_predikat_0711, corpus_predikat, 711);
corpus!(corpus_predikat_0712, corpus_predikat, 712);
corpus!(corpus_predikat_0713, corpus_predikat, 713);
corpus!(corpus_predikat_0714, corpus_predikat, 714);
corpus!(corpus_predikat_0715, corpus_predikat, 715);
corpus!(corpus_predikat_0716, corpus_predikat, 716);
corpus!(corpus_predikat_0717, corpus_predikat, 717);
corpus!(corpus_predikat_0718, corpus_predikat, 718);
corpus!(corpus_predikat_0719, corpus_predikat, 719);
corpus!(corpus_predikat_0720, corpus_predikat, 720);
corpus!(corpus_predikat_0721, corpus_predikat, 721);
corpus!(corpus_predikat_0722, corpus_predikat, 722);
corpus!(corpus_predikat_0723, corpus_predikat, 723);
corpus!(corpus_predikat_0724, corpus_predikat, 724);
corpus!(corpus_predikat_0725, corpus_predikat, 725);
corpus!(corpus_predikat_0726, corpus_predikat, 726);
corpus!(corpus_predikat_0727, corpus_predikat, 727);
corpus!(corpus_predikat_0728, corpus_predikat, 728);
corpus!(corpus_predikat_0729, corpus_predikat, 729);
corpus!(corpus_predikat_0730, corpus_predikat, 730);
corpus!(corpus_predikat_0731, corpus_predikat, 731);
corpus!(corpus_predikat_0732, corpus_predikat, 732);
corpus!(corpus_predikat_0733, corpus_predikat, 733);
corpus!(corpus_predikat_0734, corpus_predikat, 734);
corpus!(corpus_predikat_0735, corpus_predikat, 735);
corpus!(corpus_predikat_0736, corpus_predikat, 736);
corpus!(corpus_predikat_0737, corpus_predikat, 737);
corpus!(corpus_predikat_0738, corpus_predikat, 738);
corpus!(corpus_predikat_0739, corpus_predikat, 739);
corpus!(corpus_predikat_0740, corpus_predikat, 740);
corpus!(corpus_predikat_0741, corpus_predikat, 741);
corpus!(corpus_predikat_0742, corpus_predikat, 742);
corpus!(corpus_predikat_0743, corpus_predikat, 743);
corpus!(corpus_predikat_0744, corpus_predikat, 744);
corpus!(corpus_predikat_0745, corpus_predikat, 745);
corpus!(corpus_predikat_0746, corpus_predikat, 746);
corpus!(corpus_predikat_0747, corpus_predikat, 747);
corpus!(corpus_predikat_0748, corpus_predikat, 748);
corpus!(corpus_predikat_0749, corpus_predikat, 749);
corpus!(corpus_predikat_0750, corpus_predikat, 750);
corpus!(corpus_predikat_0751, corpus_predikat, 751);
corpus!(corpus_predikat_0752, corpus_predikat, 752);
corpus!(corpus_predikat_0753, corpus_predikat, 753);
corpus!(corpus_predikat_0754, corpus_predikat, 754);
corpus!(corpus_predikat_0755, corpus_predikat, 755);
corpus!(corpus_predikat_0756, corpus_predikat, 756);
corpus!(corpus_predikat_0757, corpus_predikat, 757);
corpus!(corpus_predikat_0758, corpus_predikat, 758);
corpus!(corpus_predikat_0759, corpus_predikat, 759);
corpus!(corpus_predikat_0760, corpus_predikat, 760);
corpus!(corpus_predikat_0761, corpus_predikat, 761);
corpus!(corpus_predikat_0762, corpus_predikat, 762);
corpus!(corpus_predikat_0763, corpus_predikat, 763);
corpus!(corpus_predikat_0764, corpus_predikat, 764);
corpus!(corpus_predikat_0765, corpus_predikat, 765);
corpus!(corpus_predikat_0766, corpus_predikat, 766);
corpus!(corpus_predikat_0767, corpus_predikat, 767);
corpus!(corpus_predikat_0768, corpus_predikat, 768);
corpus!(corpus_predikat_0769, corpus_predikat, 769);
corpus!(corpus_predikat_0770, corpus_predikat, 770);
corpus!(corpus_predikat_0771, corpus_predikat, 771);
corpus!(corpus_predikat_0772, corpus_predikat, 772);
corpus!(corpus_predikat_0773, corpus_predikat, 773);
corpus!(corpus_predikat_0774, corpus_predikat, 774);
corpus!(corpus_predikat_0775, corpus_predikat, 775);
corpus!(corpus_predikat_0776, corpus_predikat, 776);
corpus!(corpus_predikat_0777, corpus_predikat, 777);
corpus!(corpus_predikat_0778, corpus_predikat, 778);
corpus!(corpus_predikat_0779, corpus_predikat, 779);
corpus!(corpus_predikat_0780, corpus_predikat, 780);
corpus!(corpus_predikat_0781, corpus_predikat, 781);
corpus!(corpus_predikat_0782, corpus_predikat, 782);
corpus!(corpus_predikat_0783, corpus_predikat, 783);
corpus!(corpus_predikat_0784, corpus_predikat, 784);
corpus!(corpus_predikat_0785, corpus_predikat, 785);
corpus!(corpus_predikat_0786, corpus_predikat, 786);
corpus!(corpus_predikat_0787, corpus_predikat, 787);
corpus!(corpus_predikat_0788, corpus_predikat, 788);
corpus!(corpus_predikat_0789, corpus_predikat, 789);
corpus!(corpus_predikat_0790, corpus_predikat, 790);
corpus!(corpus_predikat_0791, corpus_predikat, 791);
corpus!(corpus_predikat_0792, corpus_predikat, 792);
corpus!(corpus_predikat_0793, corpus_predikat, 793);
corpus!(corpus_predikat_0794, corpus_predikat, 794);
corpus!(corpus_predikat_0795, corpus_predikat, 795);
corpus!(corpus_predikat_0796, corpus_predikat, 796);
corpus!(corpus_predikat_0797, corpus_predikat, 797);
corpus!(corpus_predikat_0798, corpus_predikat, 798);
corpus!(corpus_predikat_0799, corpus_predikat, 799);
corpus!(corpus_predikat_0800, corpus_predikat, 800);
corpus!(corpus_predikat_0801, corpus_predikat, 801);
corpus!(corpus_predikat_0802, corpus_predikat, 802);
corpus!(corpus_predikat_0803, corpus_predikat, 803);
corpus!(corpus_predikat_0804, corpus_predikat, 804);
corpus!(corpus_predikat_0805, corpus_predikat, 805);
corpus!(corpus_predikat_0806, corpus_predikat, 806);
corpus!(corpus_predikat_0807, corpus_predikat, 807);
corpus!(corpus_predikat_0808, corpus_predikat, 808);
corpus!(corpus_predikat_0809, corpus_predikat, 809);
corpus!(corpus_predikat_0810, corpus_predikat, 810);
corpus!(corpus_predikat_0811, corpus_predikat, 811);
corpus!(corpus_predikat_0812, corpus_predikat, 812);
corpus!(corpus_predikat_0813, corpus_predikat, 813);
corpus!(corpus_predikat_0814, corpus_predikat, 814);
corpus!(corpus_predikat_0815, corpus_predikat, 815);
corpus!(corpus_predikat_0816, corpus_predikat, 816);
corpus!(corpus_predikat_0817, corpus_predikat, 817);
corpus!(corpus_predikat_0818, corpus_predikat, 818);
corpus!(corpus_predikat_0819, corpus_predikat, 819);
corpus!(corpus_predikat_0820, corpus_predikat, 820);
corpus!(corpus_predikat_0821, corpus_predikat, 821);
corpus!(corpus_predikat_0822, corpus_predikat, 822);
corpus!(corpus_predikat_0823, corpus_predikat, 823);
corpus!(corpus_predikat_0824, corpus_predikat, 824);
corpus!(corpus_predikat_0825, corpus_predikat, 825);
corpus!(corpus_predikat_0826, corpus_predikat, 826);
corpus!(corpus_predikat_0827, corpus_predikat, 827);
corpus!(corpus_predikat_0828, corpus_predikat, 828);
corpus!(corpus_predikat_0829, corpus_predikat, 829);
corpus!(corpus_predikat_0830, corpus_predikat, 830);
corpus!(corpus_predikat_0831, corpus_predikat, 831);
corpus!(corpus_predikat_0832, corpus_predikat, 832);
corpus!(corpus_predikat_0833, corpus_predikat, 833);
corpus!(corpus_predikat_0834, corpus_predikat, 834);
corpus!(corpus_predikat_0835, corpus_predikat, 835);
corpus!(corpus_predikat_0836, corpus_predikat, 836);
corpus!(corpus_predikat_0837, corpus_predikat, 837);
corpus!(corpus_predikat_0838, corpus_predikat, 838);
corpus!(corpus_predikat_0839, corpus_predikat, 839);
corpus!(corpus_predikat_0840, corpus_predikat, 840);
// Keluarga bestn: 1000 kasus ber-seed.
corpus!(corpus_bestn_0001, corpus_bestn, 1);
corpus!(corpus_bestn_0002, corpus_bestn, 2);
corpus!(corpus_bestn_0003, corpus_bestn, 3);
corpus!(corpus_bestn_0004, corpus_bestn, 4);
corpus!(corpus_bestn_0005, corpus_bestn, 5);
corpus!(corpus_bestn_0006, corpus_bestn, 6);
corpus!(corpus_bestn_0007, corpus_bestn, 7);
corpus!(corpus_bestn_0008, corpus_bestn, 8);
corpus!(corpus_bestn_0009, corpus_bestn, 9);
corpus!(corpus_bestn_0010, corpus_bestn, 10);
corpus!(corpus_bestn_0011, corpus_bestn, 11);
corpus!(corpus_bestn_0012, corpus_bestn, 12);
corpus!(corpus_bestn_0013, corpus_bestn, 13);
corpus!(corpus_bestn_0014, corpus_bestn, 14);
corpus!(corpus_bestn_0015, corpus_bestn, 15);
corpus!(corpus_bestn_0016, corpus_bestn, 16);
corpus!(corpus_bestn_0017, corpus_bestn, 17);
corpus!(corpus_bestn_0018, corpus_bestn, 18);
corpus!(corpus_bestn_0019, corpus_bestn, 19);
corpus!(corpus_bestn_0020, corpus_bestn, 20);
corpus!(corpus_bestn_0021, corpus_bestn, 21);
corpus!(corpus_bestn_0022, corpus_bestn, 22);
corpus!(corpus_bestn_0023, corpus_bestn, 23);
corpus!(corpus_bestn_0024, corpus_bestn, 24);
corpus!(corpus_bestn_0025, corpus_bestn, 25);
corpus!(corpus_bestn_0026, corpus_bestn, 26);
corpus!(corpus_bestn_0027, corpus_bestn, 27);
corpus!(corpus_bestn_0028, corpus_bestn, 28);
corpus!(corpus_bestn_0029, corpus_bestn, 29);
corpus!(corpus_bestn_0030, corpus_bestn, 30);
corpus!(corpus_bestn_0031, corpus_bestn, 31);
corpus!(corpus_bestn_0032, corpus_bestn, 32);
corpus!(corpus_bestn_0033, corpus_bestn, 33);
corpus!(corpus_bestn_0034, corpus_bestn, 34);
corpus!(corpus_bestn_0035, corpus_bestn, 35);
corpus!(corpus_bestn_0036, corpus_bestn, 36);
corpus!(corpus_bestn_0037, corpus_bestn, 37);
corpus!(corpus_bestn_0038, corpus_bestn, 38);
corpus!(corpus_bestn_0039, corpus_bestn, 39);
corpus!(corpus_bestn_0040, corpus_bestn, 40);
corpus!(corpus_bestn_0041, corpus_bestn, 41);
corpus!(corpus_bestn_0042, corpus_bestn, 42);
corpus!(corpus_bestn_0043, corpus_bestn, 43);
corpus!(corpus_bestn_0044, corpus_bestn, 44);
corpus!(corpus_bestn_0045, corpus_bestn, 45);
corpus!(corpus_bestn_0046, corpus_bestn, 46);
corpus!(corpus_bestn_0047, corpus_bestn, 47);
corpus!(corpus_bestn_0048, corpus_bestn, 48);
corpus!(corpus_bestn_0049, corpus_bestn, 49);
corpus!(corpus_bestn_0050, corpus_bestn, 50);
corpus!(corpus_bestn_0051, corpus_bestn, 51);
corpus!(corpus_bestn_0052, corpus_bestn, 52);
corpus!(corpus_bestn_0053, corpus_bestn, 53);
corpus!(corpus_bestn_0054, corpus_bestn, 54);
corpus!(corpus_bestn_0055, corpus_bestn, 55);
corpus!(corpus_bestn_0056, corpus_bestn, 56);
corpus!(corpus_bestn_0057, corpus_bestn, 57);
corpus!(corpus_bestn_0058, corpus_bestn, 58);
corpus!(corpus_bestn_0059, corpus_bestn, 59);
corpus!(corpus_bestn_0060, corpus_bestn, 60);
corpus!(corpus_bestn_0061, corpus_bestn, 61);
corpus!(corpus_bestn_0062, corpus_bestn, 62);
corpus!(corpus_bestn_0063, corpus_bestn, 63);
corpus!(corpus_bestn_0064, corpus_bestn, 64);
corpus!(corpus_bestn_0065, corpus_bestn, 65);
corpus!(corpus_bestn_0066, corpus_bestn, 66);
corpus!(corpus_bestn_0067, corpus_bestn, 67);
corpus!(corpus_bestn_0068, corpus_bestn, 68);
corpus!(corpus_bestn_0069, corpus_bestn, 69);
corpus!(corpus_bestn_0070, corpus_bestn, 70);
corpus!(corpus_bestn_0071, corpus_bestn, 71);
corpus!(corpus_bestn_0072, corpus_bestn, 72);
corpus!(corpus_bestn_0073, corpus_bestn, 73);
corpus!(corpus_bestn_0074, corpus_bestn, 74);
corpus!(corpus_bestn_0075, corpus_bestn, 75);
corpus!(corpus_bestn_0076, corpus_bestn, 76);
corpus!(corpus_bestn_0077, corpus_bestn, 77);
corpus!(corpus_bestn_0078, corpus_bestn, 78);
corpus!(corpus_bestn_0079, corpus_bestn, 79);
corpus!(corpus_bestn_0080, corpus_bestn, 80);
corpus!(corpus_bestn_0081, corpus_bestn, 81);
corpus!(corpus_bestn_0082, corpus_bestn, 82);
corpus!(corpus_bestn_0083, corpus_bestn, 83);
corpus!(corpus_bestn_0084, corpus_bestn, 84);
corpus!(corpus_bestn_0085, corpus_bestn, 85);
corpus!(corpus_bestn_0086, corpus_bestn, 86);
corpus!(corpus_bestn_0087, corpus_bestn, 87);
corpus!(corpus_bestn_0088, corpus_bestn, 88);
corpus!(corpus_bestn_0089, corpus_bestn, 89);
corpus!(corpus_bestn_0090, corpus_bestn, 90);
corpus!(corpus_bestn_0091, corpus_bestn, 91);
corpus!(corpus_bestn_0092, corpus_bestn, 92);
corpus!(corpus_bestn_0093, corpus_bestn, 93);
corpus!(corpus_bestn_0094, corpus_bestn, 94);
corpus!(corpus_bestn_0095, corpus_bestn, 95);
corpus!(corpus_bestn_0096, corpus_bestn, 96);
corpus!(corpus_bestn_0097, corpus_bestn, 97);
corpus!(corpus_bestn_0098, corpus_bestn, 98);
corpus!(corpus_bestn_0099, corpus_bestn, 99);
corpus!(corpus_bestn_0100, corpus_bestn, 100);
corpus!(corpus_bestn_0101, corpus_bestn, 101);
corpus!(corpus_bestn_0102, corpus_bestn, 102);
corpus!(corpus_bestn_0103, corpus_bestn, 103);
corpus!(corpus_bestn_0104, corpus_bestn, 104);
corpus!(corpus_bestn_0105, corpus_bestn, 105);
corpus!(corpus_bestn_0106, corpus_bestn, 106);
corpus!(corpus_bestn_0107, corpus_bestn, 107);
corpus!(corpus_bestn_0108, corpus_bestn, 108);
corpus!(corpus_bestn_0109, corpus_bestn, 109);
corpus!(corpus_bestn_0110, corpus_bestn, 110);
corpus!(corpus_bestn_0111, corpus_bestn, 111);
corpus!(corpus_bestn_0112, corpus_bestn, 112);
corpus!(corpus_bestn_0113, corpus_bestn, 113);
corpus!(corpus_bestn_0114, corpus_bestn, 114);
corpus!(corpus_bestn_0115, corpus_bestn, 115);
corpus!(corpus_bestn_0116, corpus_bestn, 116);
corpus!(corpus_bestn_0117, corpus_bestn, 117);
corpus!(corpus_bestn_0118, corpus_bestn, 118);
corpus!(corpus_bestn_0119, corpus_bestn, 119);
corpus!(corpus_bestn_0120, corpus_bestn, 120);
corpus!(corpus_bestn_0121, corpus_bestn, 121);
corpus!(corpus_bestn_0122, corpus_bestn, 122);
corpus!(corpus_bestn_0123, corpus_bestn, 123);
corpus!(corpus_bestn_0124, corpus_bestn, 124);
corpus!(corpus_bestn_0125, corpus_bestn, 125);
corpus!(corpus_bestn_0126, corpus_bestn, 126);
corpus!(corpus_bestn_0127, corpus_bestn, 127);
corpus!(corpus_bestn_0128, corpus_bestn, 128);
corpus!(corpus_bestn_0129, corpus_bestn, 129);
corpus!(corpus_bestn_0130, corpus_bestn, 130);
corpus!(corpus_bestn_0131, corpus_bestn, 131);
corpus!(corpus_bestn_0132, corpus_bestn, 132);
corpus!(corpus_bestn_0133, corpus_bestn, 133);
corpus!(corpus_bestn_0134, corpus_bestn, 134);
corpus!(corpus_bestn_0135, corpus_bestn, 135);
corpus!(corpus_bestn_0136, corpus_bestn, 136);
corpus!(corpus_bestn_0137, corpus_bestn, 137);
corpus!(corpus_bestn_0138, corpus_bestn, 138);
corpus!(corpus_bestn_0139, corpus_bestn, 139);
corpus!(corpus_bestn_0140, corpus_bestn, 140);
corpus!(corpus_bestn_0141, corpus_bestn, 141);
corpus!(corpus_bestn_0142, corpus_bestn, 142);
corpus!(corpus_bestn_0143, corpus_bestn, 143);
corpus!(corpus_bestn_0144, corpus_bestn, 144);
corpus!(corpus_bestn_0145, corpus_bestn, 145);
corpus!(corpus_bestn_0146, corpus_bestn, 146);
corpus!(corpus_bestn_0147, corpus_bestn, 147);
corpus!(corpus_bestn_0148, corpus_bestn, 148);
corpus!(corpus_bestn_0149, corpus_bestn, 149);
corpus!(corpus_bestn_0150, corpus_bestn, 150);
corpus!(corpus_bestn_0151, corpus_bestn, 151);
corpus!(corpus_bestn_0152, corpus_bestn, 152);
corpus!(corpus_bestn_0153, corpus_bestn, 153);
corpus!(corpus_bestn_0154, corpus_bestn, 154);
corpus!(corpus_bestn_0155, corpus_bestn, 155);
corpus!(corpus_bestn_0156, corpus_bestn, 156);
corpus!(corpus_bestn_0157, corpus_bestn, 157);
corpus!(corpus_bestn_0158, corpus_bestn, 158);
corpus!(corpus_bestn_0159, corpus_bestn, 159);
corpus!(corpus_bestn_0160, corpus_bestn, 160);
corpus!(corpus_bestn_0161, corpus_bestn, 161);
corpus!(corpus_bestn_0162, corpus_bestn, 162);
corpus!(corpus_bestn_0163, corpus_bestn, 163);
corpus!(corpus_bestn_0164, corpus_bestn, 164);
corpus!(corpus_bestn_0165, corpus_bestn, 165);
corpus!(corpus_bestn_0166, corpus_bestn, 166);
corpus!(corpus_bestn_0167, corpus_bestn, 167);
corpus!(corpus_bestn_0168, corpus_bestn, 168);
corpus!(corpus_bestn_0169, corpus_bestn, 169);
corpus!(corpus_bestn_0170, corpus_bestn, 170);
corpus!(corpus_bestn_0171, corpus_bestn, 171);
corpus!(corpus_bestn_0172, corpus_bestn, 172);
corpus!(corpus_bestn_0173, corpus_bestn, 173);
corpus!(corpus_bestn_0174, corpus_bestn, 174);
corpus!(corpus_bestn_0175, corpus_bestn, 175);
corpus!(corpus_bestn_0176, corpus_bestn, 176);
corpus!(corpus_bestn_0177, corpus_bestn, 177);
corpus!(corpus_bestn_0178, corpus_bestn, 178);
corpus!(corpus_bestn_0179, corpus_bestn, 179);
corpus!(corpus_bestn_0180, corpus_bestn, 180);
corpus!(corpus_bestn_0181, corpus_bestn, 181);
corpus!(corpus_bestn_0182, corpus_bestn, 182);
corpus!(corpus_bestn_0183, corpus_bestn, 183);
corpus!(corpus_bestn_0184, corpus_bestn, 184);
corpus!(corpus_bestn_0185, corpus_bestn, 185);
corpus!(corpus_bestn_0186, corpus_bestn, 186);
corpus!(corpus_bestn_0187, corpus_bestn, 187);
corpus!(corpus_bestn_0188, corpus_bestn, 188);
corpus!(corpus_bestn_0189, corpus_bestn, 189);
corpus!(corpus_bestn_0190, corpus_bestn, 190);
corpus!(corpus_bestn_0191, corpus_bestn, 191);
corpus!(corpus_bestn_0192, corpus_bestn, 192);
corpus!(corpus_bestn_0193, corpus_bestn, 193);
corpus!(corpus_bestn_0194, corpus_bestn, 194);
corpus!(corpus_bestn_0195, corpus_bestn, 195);
corpus!(corpus_bestn_0196, corpus_bestn, 196);
corpus!(corpus_bestn_0197, corpus_bestn, 197);
corpus!(corpus_bestn_0198, corpus_bestn, 198);
corpus!(corpus_bestn_0199, corpus_bestn, 199);
corpus!(corpus_bestn_0200, corpus_bestn, 200);
corpus!(corpus_bestn_0201, corpus_bestn, 201);
corpus!(corpus_bestn_0202, corpus_bestn, 202);
corpus!(corpus_bestn_0203, corpus_bestn, 203);
corpus!(corpus_bestn_0204, corpus_bestn, 204);
corpus!(corpus_bestn_0205, corpus_bestn, 205);
corpus!(corpus_bestn_0206, corpus_bestn, 206);
corpus!(corpus_bestn_0207, corpus_bestn, 207);
corpus!(corpus_bestn_0208, corpus_bestn, 208);
corpus!(corpus_bestn_0209, corpus_bestn, 209);
corpus!(corpus_bestn_0210, corpus_bestn, 210);
corpus!(corpus_bestn_0211, corpus_bestn, 211);
corpus!(corpus_bestn_0212, corpus_bestn, 212);
corpus!(corpus_bestn_0213, corpus_bestn, 213);
corpus!(corpus_bestn_0214, corpus_bestn, 214);
corpus!(corpus_bestn_0215, corpus_bestn, 215);
corpus!(corpus_bestn_0216, corpus_bestn, 216);
corpus!(corpus_bestn_0217, corpus_bestn, 217);
corpus!(corpus_bestn_0218, corpus_bestn, 218);
corpus!(corpus_bestn_0219, corpus_bestn, 219);
corpus!(corpus_bestn_0220, corpus_bestn, 220);
corpus!(corpus_bestn_0221, corpus_bestn, 221);
corpus!(corpus_bestn_0222, corpus_bestn, 222);
corpus!(corpus_bestn_0223, corpus_bestn, 223);
corpus!(corpus_bestn_0224, corpus_bestn, 224);
corpus!(corpus_bestn_0225, corpus_bestn, 225);
corpus!(corpus_bestn_0226, corpus_bestn, 226);
corpus!(corpus_bestn_0227, corpus_bestn, 227);
corpus!(corpus_bestn_0228, corpus_bestn, 228);
corpus!(corpus_bestn_0229, corpus_bestn, 229);
corpus!(corpus_bestn_0230, corpus_bestn, 230);
corpus!(corpus_bestn_0231, corpus_bestn, 231);
corpus!(corpus_bestn_0232, corpus_bestn, 232);
corpus!(corpus_bestn_0233, corpus_bestn, 233);
corpus!(corpus_bestn_0234, corpus_bestn, 234);
corpus!(corpus_bestn_0235, corpus_bestn, 235);
corpus!(corpus_bestn_0236, corpus_bestn, 236);
corpus!(corpus_bestn_0237, corpus_bestn, 237);
corpus!(corpus_bestn_0238, corpus_bestn, 238);
corpus!(corpus_bestn_0239, corpus_bestn, 239);
corpus!(corpus_bestn_0240, corpus_bestn, 240);
corpus!(corpus_bestn_0241, corpus_bestn, 241);
corpus!(corpus_bestn_0242, corpus_bestn, 242);
corpus!(corpus_bestn_0243, corpus_bestn, 243);
corpus!(corpus_bestn_0244, corpus_bestn, 244);
corpus!(corpus_bestn_0245, corpus_bestn, 245);
corpus!(corpus_bestn_0246, corpus_bestn, 246);
corpus!(corpus_bestn_0247, corpus_bestn, 247);
corpus!(corpus_bestn_0248, corpus_bestn, 248);
corpus!(corpus_bestn_0249, corpus_bestn, 249);
corpus!(corpus_bestn_0250, corpus_bestn, 250);
corpus!(corpus_bestn_0251, corpus_bestn, 251);
corpus!(corpus_bestn_0252, corpus_bestn, 252);
corpus!(corpus_bestn_0253, corpus_bestn, 253);
corpus!(corpus_bestn_0254, corpus_bestn, 254);
corpus!(corpus_bestn_0255, corpus_bestn, 255);
corpus!(corpus_bestn_0256, corpus_bestn, 256);
corpus!(corpus_bestn_0257, corpus_bestn, 257);
corpus!(corpus_bestn_0258, corpus_bestn, 258);
corpus!(corpus_bestn_0259, corpus_bestn, 259);
corpus!(corpus_bestn_0260, corpus_bestn, 260);
corpus!(corpus_bestn_0261, corpus_bestn, 261);
corpus!(corpus_bestn_0262, corpus_bestn, 262);
corpus!(corpus_bestn_0263, corpus_bestn, 263);
corpus!(corpus_bestn_0264, corpus_bestn, 264);
corpus!(corpus_bestn_0265, corpus_bestn, 265);
corpus!(corpus_bestn_0266, corpus_bestn, 266);
corpus!(corpus_bestn_0267, corpus_bestn, 267);
corpus!(corpus_bestn_0268, corpus_bestn, 268);
corpus!(corpus_bestn_0269, corpus_bestn, 269);
corpus!(corpus_bestn_0270, corpus_bestn, 270);
corpus!(corpus_bestn_0271, corpus_bestn, 271);
corpus!(corpus_bestn_0272, corpus_bestn, 272);
corpus!(corpus_bestn_0273, corpus_bestn, 273);
corpus!(corpus_bestn_0274, corpus_bestn, 274);
corpus!(corpus_bestn_0275, corpus_bestn, 275);
corpus!(corpus_bestn_0276, corpus_bestn, 276);
corpus!(corpus_bestn_0277, corpus_bestn, 277);
corpus!(corpus_bestn_0278, corpus_bestn, 278);
corpus!(corpus_bestn_0279, corpus_bestn, 279);
corpus!(corpus_bestn_0280, corpus_bestn, 280);
corpus!(corpus_bestn_0281, corpus_bestn, 281);
corpus!(corpus_bestn_0282, corpus_bestn, 282);
corpus!(corpus_bestn_0283, corpus_bestn, 283);
corpus!(corpus_bestn_0284, corpus_bestn, 284);
corpus!(corpus_bestn_0285, corpus_bestn, 285);
corpus!(corpus_bestn_0286, corpus_bestn, 286);
corpus!(corpus_bestn_0287, corpus_bestn, 287);
corpus!(corpus_bestn_0288, corpus_bestn, 288);
corpus!(corpus_bestn_0289, corpus_bestn, 289);
corpus!(corpus_bestn_0290, corpus_bestn, 290);
corpus!(corpus_bestn_0291, corpus_bestn, 291);
corpus!(corpus_bestn_0292, corpus_bestn, 292);
corpus!(corpus_bestn_0293, corpus_bestn, 293);
corpus!(corpus_bestn_0294, corpus_bestn, 294);
corpus!(corpus_bestn_0295, corpus_bestn, 295);
corpus!(corpus_bestn_0296, corpus_bestn, 296);
corpus!(corpus_bestn_0297, corpus_bestn, 297);
corpus!(corpus_bestn_0298, corpus_bestn, 298);
corpus!(corpus_bestn_0299, corpus_bestn, 299);
corpus!(corpus_bestn_0300, corpus_bestn, 300);
corpus!(corpus_bestn_0301, corpus_bestn, 301);
corpus!(corpus_bestn_0302, corpus_bestn, 302);
corpus!(corpus_bestn_0303, corpus_bestn, 303);
corpus!(corpus_bestn_0304, corpus_bestn, 304);
corpus!(corpus_bestn_0305, corpus_bestn, 305);
corpus!(corpus_bestn_0306, corpus_bestn, 306);
corpus!(corpus_bestn_0307, corpus_bestn, 307);
corpus!(corpus_bestn_0308, corpus_bestn, 308);
corpus!(corpus_bestn_0309, corpus_bestn, 309);
corpus!(corpus_bestn_0310, corpus_bestn, 310);
corpus!(corpus_bestn_0311, corpus_bestn, 311);
corpus!(corpus_bestn_0312, corpus_bestn, 312);
corpus!(corpus_bestn_0313, corpus_bestn, 313);
corpus!(corpus_bestn_0314, corpus_bestn, 314);
corpus!(corpus_bestn_0315, corpus_bestn, 315);
corpus!(corpus_bestn_0316, corpus_bestn, 316);
corpus!(corpus_bestn_0317, corpus_bestn, 317);
corpus!(corpus_bestn_0318, corpus_bestn, 318);
corpus!(corpus_bestn_0319, corpus_bestn, 319);
corpus!(corpus_bestn_0320, corpus_bestn, 320);
corpus!(corpus_bestn_0321, corpus_bestn, 321);
corpus!(corpus_bestn_0322, corpus_bestn, 322);
corpus!(corpus_bestn_0323, corpus_bestn, 323);
corpus!(corpus_bestn_0324, corpus_bestn, 324);
corpus!(corpus_bestn_0325, corpus_bestn, 325);
corpus!(corpus_bestn_0326, corpus_bestn, 326);
corpus!(corpus_bestn_0327, corpus_bestn, 327);
corpus!(corpus_bestn_0328, corpus_bestn, 328);
corpus!(corpus_bestn_0329, corpus_bestn, 329);
corpus!(corpus_bestn_0330, corpus_bestn, 330);
corpus!(corpus_bestn_0331, corpus_bestn, 331);
corpus!(corpus_bestn_0332, corpus_bestn, 332);
corpus!(corpus_bestn_0333, corpus_bestn, 333);
corpus!(corpus_bestn_0334, corpus_bestn, 334);
corpus!(corpus_bestn_0335, corpus_bestn, 335);
corpus!(corpus_bestn_0336, corpus_bestn, 336);
corpus!(corpus_bestn_0337, corpus_bestn, 337);
corpus!(corpus_bestn_0338, corpus_bestn, 338);
corpus!(corpus_bestn_0339, corpus_bestn, 339);
corpus!(corpus_bestn_0340, corpus_bestn, 340);
corpus!(corpus_bestn_0341, corpus_bestn, 341);
corpus!(corpus_bestn_0342, corpus_bestn, 342);
corpus!(corpus_bestn_0343, corpus_bestn, 343);
corpus!(corpus_bestn_0344, corpus_bestn, 344);
corpus!(corpus_bestn_0345, corpus_bestn, 345);
corpus!(corpus_bestn_0346, corpus_bestn, 346);
corpus!(corpus_bestn_0347, corpus_bestn, 347);
corpus!(corpus_bestn_0348, corpus_bestn, 348);
corpus!(corpus_bestn_0349, corpus_bestn, 349);
corpus!(corpus_bestn_0350, corpus_bestn, 350);
corpus!(corpus_bestn_0351, corpus_bestn, 351);
corpus!(corpus_bestn_0352, corpus_bestn, 352);
corpus!(corpus_bestn_0353, corpus_bestn, 353);
corpus!(corpus_bestn_0354, corpus_bestn, 354);
corpus!(corpus_bestn_0355, corpus_bestn, 355);
corpus!(corpus_bestn_0356, corpus_bestn, 356);
corpus!(corpus_bestn_0357, corpus_bestn, 357);
corpus!(corpus_bestn_0358, corpus_bestn, 358);
corpus!(corpus_bestn_0359, corpus_bestn, 359);
corpus!(corpus_bestn_0360, corpus_bestn, 360);
corpus!(corpus_bestn_0361, corpus_bestn, 361);
corpus!(corpus_bestn_0362, corpus_bestn, 362);
corpus!(corpus_bestn_0363, corpus_bestn, 363);
corpus!(corpus_bestn_0364, corpus_bestn, 364);
corpus!(corpus_bestn_0365, corpus_bestn, 365);
corpus!(corpus_bestn_0366, corpus_bestn, 366);
corpus!(corpus_bestn_0367, corpus_bestn, 367);
corpus!(corpus_bestn_0368, corpus_bestn, 368);
corpus!(corpus_bestn_0369, corpus_bestn, 369);
corpus!(corpus_bestn_0370, corpus_bestn, 370);
corpus!(corpus_bestn_0371, corpus_bestn, 371);
corpus!(corpus_bestn_0372, corpus_bestn, 372);
corpus!(corpus_bestn_0373, corpus_bestn, 373);
corpus!(corpus_bestn_0374, corpus_bestn, 374);
corpus!(corpus_bestn_0375, corpus_bestn, 375);
corpus!(corpus_bestn_0376, corpus_bestn, 376);
corpus!(corpus_bestn_0377, corpus_bestn, 377);
corpus!(corpus_bestn_0378, corpus_bestn, 378);
corpus!(corpus_bestn_0379, corpus_bestn, 379);
corpus!(corpus_bestn_0380, corpus_bestn, 380);
corpus!(corpus_bestn_0381, corpus_bestn, 381);
corpus!(corpus_bestn_0382, corpus_bestn, 382);
corpus!(corpus_bestn_0383, corpus_bestn, 383);
corpus!(corpus_bestn_0384, corpus_bestn, 384);
corpus!(corpus_bestn_0385, corpus_bestn, 385);
corpus!(corpus_bestn_0386, corpus_bestn, 386);
corpus!(corpus_bestn_0387, corpus_bestn, 387);
corpus!(corpus_bestn_0388, corpus_bestn, 388);
corpus!(corpus_bestn_0389, corpus_bestn, 389);
corpus!(corpus_bestn_0390, corpus_bestn, 390);
corpus!(corpus_bestn_0391, corpus_bestn, 391);
corpus!(corpus_bestn_0392, corpus_bestn, 392);
corpus!(corpus_bestn_0393, corpus_bestn, 393);
corpus!(corpus_bestn_0394, corpus_bestn, 394);
corpus!(corpus_bestn_0395, corpus_bestn, 395);
corpus!(corpus_bestn_0396, corpus_bestn, 396);
corpus!(corpus_bestn_0397, corpus_bestn, 397);
corpus!(corpus_bestn_0398, corpus_bestn, 398);
corpus!(corpus_bestn_0399, corpus_bestn, 399);
corpus!(corpus_bestn_0400, corpus_bestn, 400);
corpus!(corpus_bestn_0401, corpus_bestn, 401);
corpus!(corpus_bestn_0402, corpus_bestn, 402);
corpus!(corpus_bestn_0403, corpus_bestn, 403);
corpus!(corpus_bestn_0404, corpus_bestn, 404);
corpus!(corpus_bestn_0405, corpus_bestn, 405);
corpus!(corpus_bestn_0406, corpus_bestn, 406);
corpus!(corpus_bestn_0407, corpus_bestn, 407);
corpus!(corpus_bestn_0408, corpus_bestn, 408);
corpus!(corpus_bestn_0409, corpus_bestn, 409);
corpus!(corpus_bestn_0410, corpus_bestn, 410);
corpus!(corpus_bestn_0411, corpus_bestn, 411);
corpus!(corpus_bestn_0412, corpus_bestn, 412);
corpus!(corpus_bestn_0413, corpus_bestn, 413);
corpus!(corpus_bestn_0414, corpus_bestn, 414);
corpus!(corpus_bestn_0415, corpus_bestn, 415);
corpus!(corpus_bestn_0416, corpus_bestn, 416);
corpus!(corpus_bestn_0417, corpus_bestn, 417);
corpus!(corpus_bestn_0418, corpus_bestn, 418);
corpus!(corpus_bestn_0419, corpus_bestn, 419);
corpus!(corpus_bestn_0420, corpus_bestn, 420);
corpus!(corpus_bestn_0421, corpus_bestn, 421);
corpus!(corpus_bestn_0422, corpus_bestn, 422);
corpus!(corpus_bestn_0423, corpus_bestn, 423);
corpus!(corpus_bestn_0424, corpus_bestn, 424);
corpus!(corpus_bestn_0425, corpus_bestn, 425);
corpus!(corpus_bestn_0426, corpus_bestn, 426);
corpus!(corpus_bestn_0427, corpus_bestn, 427);
corpus!(corpus_bestn_0428, corpus_bestn, 428);
corpus!(corpus_bestn_0429, corpus_bestn, 429);
corpus!(corpus_bestn_0430, corpus_bestn, 430);
corpus!(corpus_bestn_0431, corpus_bestn, 431);
corpus!(corpus_bestn_0432, corpus_bestn, 432);
corpus!(corpus_bestn_0433, corpus_bestn, 433);
corpus!(corpus_bestn_0434, corpus_bestn, 434);
corpus!(corpus_bestn_0435, corpus_bestn, 435);
corpus!(corpus_bestn_0436, corpus_bestn, 436);
corpus!(corpus_bestn_0437, corpus_bestn, 437);
corpus!(corpus_bestn_0438, corpus_bestn, 438);
corpus!(corpus_bestn_0439, corpus_bestn, 439);
corpus!(corpus_bestn_0440, corpus_bestn, 440);
corpus!(corpus_bestn_0441, corpus_bestn, 441);
corpus!(corpus_bestn_0442, corpus_bestn, 442);
corpus!(corpus_bestn_0443, corpus_bestn, 443);
corpus!(corpus_bestn_0444, corpus_bestn, 444);
corpus!(corpus_bestn_0445, corpus_bestn, 445);
corpus!(corpus_bestn_0446, corpus_bestn, 446);
corpus!(corpus_bestn_0447, corpus_bestn, 447);
corpus!(corpus_bestn_0448, corpus_bestn, 448);
corpus!(corpus_bestn_0449, corpus_bestn, 449);
corpus!(corpus_bestn_0450, corpus_bestn, 450);
corpus!(corpus_bestn_0451, corpus_bestn, 451);
corpus!(corpus_bestn_0452, corpus_bestn, 452);
corpus!(corpus_bestn_0453, corpus_bestn, 453);
corpus!(corpus_bestn_0454, corpus_bestn, 454);
corpus!(corpus_bestn_0455, corpus_bestn, 455);
corpus!(corpus_bestn_0456, corpus_bestn, 456);
corpus!(corpus_bestn_0457, corpus_bestn, 457);
corpus!(corpus_bestn_0458, corpus_bestn, 458);
corpus!(corpus_bestn_0459, corpus_bestn, 459);
corpus!(corpus_bestn_0460, corpus_bestn, 460);
corpus!(corpus_bestn_0461, corpus_bestn, 461);
corpus!(corpus_bestn_0462, corpus_bestn, 462);
corpus!(corpus_bestn_0463, corpus_bestn, 463);
corpus!(corpus_bestn_0464, corpus_bestn, 464);
corpus!(corpus_bestn_0465, corpus_bestn, 465);
corpus!(corpus_bestn_0466, corpus_bestn, 466);
corpus!(corpus_bestn_0467, corpus_bestn, 467);
corpus!(corpus_bestn_0468, corpus_bestn, 468);
corpus!(corpus_bestn_0469, corpus_bestn, 469);
corpus!(corpus_bestn_0470, corpus_bestn, 470);
corpus!(corpus_bestn_0471, corpus_bestn, 471);
corpus!(corpus_bestn_0472, corpus_bestn, 472);
corpus!(corpus_bestn_0473, corpus_bestn, 473);
corpus!(corpus_bestn_0474, corpus_bestn, 474);
corpus!(corpus_bestn_0475, corpus_bestn, 475);
corpus!(corpus_bestn_0476, corpus_bestn, 476);
corpus!(corpus_bestn_0477, corpus_bestn, 477);
corpus!(corpus_bestn_0478, corpus_bestn, 478);
corpus!(corpus_bestn_0479, corpus_bestn, 479);
corpus!(corpus_bestn_0480, corpus_bestn, 480);
corpus!(corpus_bestn_0481, corpus_bestn, 481);
corpus!(corpus_bestn_0482, corpus_bestn, 482);
corpus!(corpus_bestn_0483, corpus_bestn, 483);
corpus!(corpus_bestn_0484, corpus_bestn, 484);
corpus!(corpus_bestn_0485, corpus_bestn, 485);
corpus!(corpus_bestn_0486, corpus_bestn, 486);
corpus!(corpus_bestn_0487, corpus_bestn, 487);
corpus!(corpus_bestn_0488, corpus_bestn, 488);
corpus!(corpus_bestn_0489, corpus_bestn, 489);
corpus!(corpus_bestn_0490, corpus_bestn, 490);
corpus!(corpus_bestn_0491, corpus_bestn, 491);
corpus!(corpus_bestn_0492, corpus_bestn, 492);
corpus!(corpus_bestn_0493, corpus_bestn, 493);
corpus!(corpus_bestn_0494, corpus_bestn, 494);
corpus!(corpus_bestn_0495, corpus_bestn, 495);
corpus!(corpus_bestn_0496, corpus_bestn, 496);
corpus!(corpus_bestn_0497, corpus_bestn, 497);
corpus!(corpus_bestn_0498, corpus_bestn, 498);
corpus!(corpus_bestn_0499, corpus_bestn, 499);
corpus!(corpus_bestn_0500, corpus_bestn, 500);
corpus!(corpus_bestn_0501, corpus_bestn, 501);
corpus!(corpus_bestn_0502, corpus_bestn, 502);
corpus!(corpus_bestn_0503, corpus_bestn, 503);
corpus!(corpus_bestn_0504, corpus_bestn, 504);
corpus!(corpus_bestn_0505, corpus_bestn, 505);
corpus!(corpus_bestn_0506, corpus_bestn, 506);
corpus!(corpus_bestn_0507, corpus_bestn, 507);
corpus!(corpus_bestn_0508, corpus_bestn, 508);
corpus!(corpus_bestn_0509, corpus_bestn, 509);
corpus!(corpus_bestn_0510, corpus_bestn, 510);
corpus!(corpus_bestn_0511, corpus_bestn, 511);
corpus!(corpus_bestn_0512, corpus_bestn, 512);
corpus!(corpus_bestn_0513, corpus_bestn, 513);
corpus!(corpus_bestn_0514, corpus_bestn, 514);
corpus!(corpus_bestn_0515, corpus_bestn, 515);
corpus!(corpus_bestn_0516, corpus_bestn, 516);
corpus!(corpus_bestn_0517, corpus_bestn, 517);
corpus!(corpus_bestn_0518, corpus_bestn, 518);
corpus!(corpus_bestn_0519, corpus_bestn, 519);
corpus!(corpus_bestn_0520, corpus_bestn, 520);
corpus!(corpus_bestn_0521, corpus_bestn, 521);
corpus!(corpus_bestn_0522, corpus_bestn, 522);
corpus!(corpus_bestn_0523, corpus_bestn, 523);
corpus!(corpus_bestn_0524, corpus_bestn, 524);
corpus!(corpus_bestn_0525, corpus_bestn, 525);
corpus!(corpus_bestn_0526, corpus_bestn, 526);
corpus!(corpus_bestn_0527, corpus_bestn, 527);
corpus!(corpus_bestn_0528, corpus_bestn, 528);
corpus!(corpus_bestn_0529, corpus_bestn, 529);
corpus!(corpus_bestn_0530, corpus_bestn, 530);
corpus!(corpus_bestn_0531, corpus_bestn, 531);
corpus!(corpus_bestn_0532, corpus_bestn, 532);
corpus!(corpus_bestn_0533, corpus_bestn, 533);
corpus!(corpus_bestn_0534, corpus_bestn, 534);
corpus!(corpus_bestn_0535, corpus_bestn, 535);
corpus!(corpus_bestn_0536, corpus_bestn, 536);
corpus!(corpus_bestn_0537, corpus_bestn, 537);
corpus!(corpus_bestn_0538, corpus_bestn, 538);
corpus!(corpus_bestn_0539, corpus_bestn, 539);
corpus!(corpus_bestn_0540, corpus_bestn, 540);
corpus!(corpus_bestn_0541, corpus_bestn, 541);
corpus!(corpus_bestn_0542, corpus_bestn, 542);
corpus!(corpus_bestn_0543, corpus_bestn, 543);
corpus!(corpus_bestn_0544, corpus_bestn, 544);
corpus!(corpus_bestn_0545, corpus_bestn, 545);
corpus!(corpus_bestn_0546, corpus_bestn, 546);
corpus!(corpus_bestn_0547, corpus_bestn, 547);
corpus!(corpus_bestn_0548, corpus_bestn, 548);
corpus!(corpus_bestn_0549, corpus_bestn, 549);
corpus!(corpus_bestn_0550, corpus_bestn, 550);
corpus!(corpus_bestn_0551, corpus_bestn, 551);
corpus!(corpus_bestn_0552, corpus_bestn, 552);
corpus!(corpus_bestn_0553, corpus_bestn, 553);
corpus!(corpus_bestn_0554, corpus_bestn, 554);
corpus!(corpus_bestn_0555, corpus_bestn, 555);
corpus!(corpus_bestn_0556, corpus_bestn, 556);
corpus!(corpus_bestn_0557, corpus_bestn, 557);
corpus!(corpus_bestn_0558, corpus_bestn, 558);
corpus!(corpus_bestn_0559, corpus_bestn, 559);
corpus!(corpus_bestn_0560, corpus_bestn, 560);
corpus!(corpus_bestn_0561, corpus_bestn, 561);
corpus!(corpus_bestn_0562, corpus_bestn, 562);
corpus!(corpus_bestn_0563, corpus_bestn, 563);
corpus!(corpus_bestn_0564, corpus_bestn, 564);
corpus!(corpus_bestn_0565, corpus_bestn, 565);
corpus!(corpus_bestn_0566, corpus_bestn, 566);
corpus!(corpus_bestn_0567, corpus_bestn, 567);
corpus!(corpus_bestn_0568, corpus_bestn, 568);
corpus!(corpus_bestn_0569, corpus_bestn, 569);
corpus!(corpus_bestn_0570, corpus_bestn, 570);
corpus!(corpus_bestn_0571, corpus_bestn, 571);
corpus!(corpus_bestn_0572, corpus_bestn, 572);
corpus!(corpus_bestn_0573, corpus_bestn, 573);
corpus!(corpus_bestn_0574, corpus_bestn, 574);
corpus!(corpus_bestn_0575, corpus_bestn, 575);
corpus!(corpus_bestn_0576, corpus_bestn, 576);
corpus!(corpus_bestn_0577, corpus_bestn, 577);
corpus!(corpus_bestn_0578, corpus_bestn, 578);
corpus!(corpus_bestn_0579, corpus_bestn, 579);
corpus!(corpus_bestn_0580, corpus_bestn, 580);
corpus!(corpus_bestn_0581, corpus_bestn, 581);
corpus!(corpus_bestn_0582, corpus_bestn, 582);
corpus!(corpus_bestn_0583, corpus_bestn, 583);
corpus!(corpus_bestn_0584, corpus_bestn, 584);
corpus!(corpus_bestn_0585, corpus_bestn, 585);
corpus!(corpus_bestn_0586, corpus_bestn, 586);
corpus!(corpus_bestn_0587, corpus_bestn, 587);
corpus!(corpus_bestn_0588, corpus_bestn, 588);
corpus!(corpus_bestn_0589, corpus_bestn, 589);
corpus!(corpus_bestn_0590, corpus_bestn, 590);
corpus!(corpus_bestn_0591, corpus_bestn, 591);
corpus!(corpus_bestn_0592, corpus_bestn, 592);
corpus!(corpus_bestn_0593, corpus_bestn, 593);
corpus!(corpus_bestn_0594, corpus_bestn, 594);
corpus!(corpus_bestn_0595, corpus_bestn, 595);
corpus!(corpus_bestn_0596, corpus_bestn, 596);
corpus!(corpus_bestn_0597, corpus_bestn, 597);
corpus!(corpus_bestn_0598, corpus_bestn, 598);
corpus!(corpus_bestn_0599, corpus_bestn, 599);
corpus!(corpus_bestn_0600, corpus_bestn, 600);
corpus!(corpus_bestn_0601, corpus_bestn, 601);
corpus!(corpus_bestn_0602, corpus_bestn, 602);
corpus!(corpus_bestn_0603, corpus_bestn, 603);
corpus!(corpus_bestn_0604, corpus_bestn, 604);
corpus!(corpus_bestn_0605, corpus_bestn, 605);
corpus!(corpus_bestn_0606, corpus_bestn, 606);
corpus!(corpus_bestn_0607, corpus_bestn, 607);
corpus!(corpus_bestn_0608, corpus_bestn, 608);
corpus!(corpus_bestn_0609, corpus_bestn, 609);
corpus!(corpus_bestn_0610, corpus_bestn, 610);
corpus!(corpus_bestn_0611, corpus_bestn, 611);
corpus!(corpus_bestn_0612, corpus_bestn, 612);
corpus!(corpus_bestn_0613, corpus_bestn, 613);
corpus!(corpus_bestn_0614, corpus_bestn, 614);
corpus!(corpus_bestn_0615, corpus_bestn, 615);
corpus!(corpus_bestn_0616, corpus_bestn, 616);
corpus!(corpus_bestn_0617, corpus_bestn, 617);
corpus!(corpus_bestn_0618, corpus_bestn, 618);
corpus!(corpus_bestn_0619, corpus_bestn, 619);
corpus!(corpus_bestn_0620, corpus_bestn, 620);
corpus!(corpus_bestn_0621, corpus_bestn, 621);
corpus!(corpus_bestn_0622, corpus_bestn, 622);
corpus!(corpus_bestn_0623, corpus_bestn, 623);
corpus!(corpus_bestn_0624, corpus_bestn, 624);
corpus!(corpus_bestn_0625, corpus_bestn, 625);
corpus!(corpus_bestn_0626, corpus_bestn, 626);
corpus!(corpus_bestn_0627, corpus_bestn, 627);
corpus!(corpus_bestn_0628, corpus_bestn, 628);
corpus!(corpus_bestn_0629, corpus_bestn, 629);
corpus!(corpus_bestn_0630, corpus_bestn, 630);
corpus!(corpus_bestn_0631, corpus_bestn, 631);
corpus!(corpus_bestn_0632, corpus_bestn, 632);
corpus!(corpus_bestn_0633, corpus_bestn, 633);
corpus!(corpus_bestn_0634, corpus_bestn, 634);
corpus!(corpus_bestn_0635, corpus_bestn, 635);
corpus!(corpus_bestn_0636, corpus_bestn, 636);
corpus!(corpus_bestn_0637, corpus_bestn, 637);
corpus!(corpus_bestn_0638, corpus_bestn, 638);
corpus!(corpus_bestn_0639, corpus_bestn, 639);
corpus!(corpus_bestn_0640, corpus_bestn, 640);
corpus!(corpus_bestn_0641, corpus_bestn, 641);
corpus!(corpus_bestn_0642, corpus_bestn, 642);
corpus!(corpus_bestn_0643, corpus_bestn, 643);
corpus!(corpus_bestn_0644, corpus_bestn, 644);
corpus!(corpus_bestn_0645, corpus_bestn, 645);
corpus!(corpus_bestn_0646, corpus_bestn, 646);
corpus!(corpus_bestn_0647, corpus_bestn, 647);
corpus!(corpus_bestn_0648, corpus_bestn, 648);
corpus!(corpus_bestn_0649, corpus_bestn, 649);
corpus!(corpus_bestn_0650, corpus_bestn, 650);
corpus!(corpus_bestn_0651, corpus_bestn, 651);
corpus!(corpus_bestn_0652, corpus_bestn, 652);
corpus!(corpus_bestn_0653, corpus_bestn, 653);
corpus!(corpus_bestn_0654, corpus_bestn, 654);
corpus!(corpus_bestn_0655, corpus_bestn, 655);
corpus!(corpus_bestn_0656, corpus_bestn, 656);
corpus!(corpus_bestn_0657, corpus_bestn, 657);
corpus!(corpus_bestn_0658, corpus_bestn, 658);
corpus!(corpus_bestn_0659, corpus_bestn, 659);
corpus!(corpus_bestn_0660, corpus_bestn, 660);
corpus!(corpus_bestn_0661, corpus_bestn, 661);
corpus!(corpus_bestn_0662, corpus_bestn, 662);
corpus!(corpus_bestn_0663, corpus_bestn, 663);
corpus!(corpus_bestn_0664, corpus_bestn, 664);
corpus!(corpus_bestn_0665, corpus_bestn, 665);
corpus!(corpus_bestn_0666, corpus_bestn, 666);
corpus!(corpus_bestn_0667, corpus_bestn, 667);
corpus!(corpus_bestn_0668, corpus_bestn, 668);
corpus!(corpus_bestn_0669, corpus_bestn, 669);
corpus!(corpus_bestn_0670, corpus_bestn, 670);
corpus!(corpus_bestn_0671, corpus_bestn, 671);
corpus!(corpus_bestn_0672, corpus_bestn, 672);
corpus!(corpus_bestn_0673, corpus_bestn, 673);
corpus!(corpus_bestn_0674, corpus_bestn, 674);
corpus!(corpus_bestn_0675, corpus_bestn, 675);
corpus!(corpus_bestn_0676, corpus_bestn, 676);
corpus!(corpus_bestn_0677, corpus_bestn, 677);
corpus!(corpus_bestn_0678, corpus_bestn, 678);
corpus!(corpus_bestn_0679, corpus_bestn, 679);
corpus!(corpus_bestn_0680, corpus_bestn, 680);
corpus!(corpus_bestn_0681, corpus_bestn, 681);
corpus!(corpus_bestn_0682, corpus_bestn, 682);
corpus!(corpus_bestn_0683, corpus_bestn, 683);
corpus!(corpus_bestn_0684, corpus_bestn, 684);
corpus!(corpus_bestn_0685, corpus_bestn, 685);
corpus!(corpus_bestn_0686, corpus_bestn, 686);
corpus!(corpus_bestn_0687, corpus_bestn, 687);
corpus!(corpus_bestn_0688, corpus_bestn, 688);
corpus!(corpus_bestn_0689, corpus_bestn, 689);
corpus!(corpus_bestn_0690, corpus_bestn, 690);
corpus!(corpus_bestn_0691, corpus_bestn, 691);
corpus!(corpus_bestn_0692, corpus_bestn, 692);
corpus!(corpus_bestn_0693, corpus_bestn, 693);
corpus!(corpus_bestn_0694, corpus_bestn, 694);
corpus!(corpus_bestn_0695, corpus_bestn, 695);
corpus!(corpus_bestn_0696, corpus_bestn, 696);
corpus!(corpus_bestn_0697, corpus_bestn, 697);
corpus!(corpus_bestn_0698, corpus_bestn, 698);
corpus!(corpus_bestn_0699, corpus_bestn, 699);
corpus!(corpus_bestn_0700, corpus_bestn, 700);
corpus!(corpus_bestn_0701, corpus_bestn, 701);
corpus!(corpus_bestn_0702, corpus_bestn, 702);
corpus!(corpus_bestn_0703, corpus_bestn, 703);
corpus!(corpus_bestn_0704, corpus_bestn, 704);
corpus!(corpus_bestn_0705, corpus_bestn, 705);
corpus!(corpus_bestn_0706, corpus_bestn, 706);
corpus!(corpus_bestn_0707, corpus_bestn, 707);
corpus!(corpus_bestn_0708, corpus_bestn, 708);
corpus!(corpus_bestn_0709, corpus_bestn, 709);
corpus!(corpus_bestn_0710, corpus_bestn, 710);
corpus!(corpus_bestn_0711, corpus_bestn, 711);
corpus!(corpus_bestn_0712, corpus_bestn, 712);
corpus!(corpus_bestn_0713, corpus_bestn, 713);
corpus!(corpus_bestn_0714, corpus_bestn, 714);
corpus!(corpus_bestn_0715, corpus_bestn, 715);
corpus!(corpus_bestn_0716, corpus_bestn, 716);
corpus!(corpus_bestn_0717, corpus_bestn, 717);
corpus!(corpus_bestn_0718, corpus_bestn, 718);
corpus!(corpus_bestn_0719, corpus_bestn, 719);
corpus!(corpus_bestn_0720, corpus_bestn, 720);
corpus!(corpus_bestn_0721, corpus_bestn, 721);
corpus!(corpus_bestn_0722, corpus_bestn, 722);
corpus!(corpus_bestn_0723, corpus_bestn, 723);
corpus!(corpus_bestn_0724, corpus_bestn, 724);
corpus!(corpus_bestn_0725, corpus_bestn, 725);
corpus!(corpus_bestn_0726, corpus_bestn, 726);
corpus!(corpus_bestn_0727, corpus_bestn, 727);
corpus!(corpus_bestn_0728, corpus_bestn, 728);
corpus!(corpus_bestn_0729, corpus_bestn, 729);
corpus!(corpus_bestn_0730, corpus_bestn, 730);
corpus!(corpus_bestn_0731, corpus_bestn, 731);
corpus!(corpus_bestn_0732, corpus_bestn, 732);
corpus!(corpus_bestn_0733, corpus_bestn, 733);
corpus!(corpus_bestn_0734, corpus_bestn, 734);
corpus!(corpus_bestn_0735, corpus_bestn, 735);
corpus!(corpus_bestn_0736, corpus_bestn, 736);
corpus!(corpus_bestn_0737, corpus_bestn, 737);
corpus!(corpus_bestn_0738, corpus_bestn, 738);
corpus!(corpus_bestn_0739, corpus_bestn, 739);
corpus!(corpus_bestn_0740, corpus_bestn, 740);
corpus!(corpus_bestn_0741, corpus_bestn, 741);
corpus!(corpus_bestn_0742, corpus_bestn, 742);
corpus!(corpus_bestn_0743, corpus_bestn, 743);
corpus!(corpus_bestn_0744, corpus_bestn, 744);
corpus!(corpus_bestn_0745, corpus_bestn, 745);
corpus!(corpus_bestn_0746, corpus_bestn, 746);
corpus!(corpus_bestn_0747, corpus_bestn, 747);
corpus!(corpus_bestn_0748, corpus_bestn, 748);
corpus!(corpus_bestn_0749, corpus_bestn, 749);
corpus!(corpus_bestn_0750, corpus_bestn, 750);
corpus!(corpus_bestn_0751, corpus_bestn, 751);
corpus!(corpus_bestn_0752, corpus_bestn, 752);
corpus!(corpus_bestn_0753, corpus_bestn, 753);
corpus!(corpus_bestn_0754, corpus_bestn, 754);
corpus!(corpus_bestn_0755, corpus_bestn, 755);
corpus!(corpus_bestn_0756, corpus_bestn, 756);
corpus!(corpus_bestn_0757, corpus_bestn, 757);
corpus!(corpus_bestn_0758, corpus_bestn, 758);
corpus!(corpus_bestn_0759, corpus_bestn, 759);
corpus!(corpus_bestn_0760, corpus_bestn, 760);
corpus!(corpus_bestn_0761, corpus_bestn, 761);
corpus!(corpus_bestn_0762, corpus_bestn, 762);
corpus!(corpus_bestn_0763, corpus_bestn, 763);
corpus!(corpus_bestn_0764, corpus_bestn, 764);
corpus!(corpus_bestn_0765, corpus_bestn, 765);
corpus!(corpus_bestn_0766, corpus_bestn, 766);
corpus!(corpus_bestn_0767, corpus_bestn, 767);
corpus!(corpus_bestn_0768, corpus_bestn, 768);
corpus!(corpus_bestn_0769, corpus_bestn, 769);
corpus!(corpus_bestn_0770, corpus_bestn, 770);
corpus!(corpus_bestn_0771, corpus_bestn, 771);
corpus!(corpus_bestn_0772, corpus_bestn, 772);
corpus!(corpus_bestn_0773, corpus_bestn, 773);
corpus!(corpus_bestn_0774, corpus_bestn, 774);
corpus!(corpus_bestn_0775, corpus_bestn, 775);
corpus!(corpus_bestn_0776, corpus_bestn, 776);
corpus!(corpus_bestn_0777, corpus_bestn, 777);
corpus!(corpus_bestn_0778, corpus_bestn, 778);
corpus!(corpus_bestn_0779, corpus_bestn, 779);
corpus!(corpus_bestn_0780, corpus_bestn, 780);
corpus!(corpus_bestn_0781, corpus_bestn, 781);
corpus!(corpus_bestn_0782, corpus_bestn, 782);
corpus!(corpus_bestn_0783, corpus_bestn, 783);
corpus!(corpus_bestn_0784, corpus_bestn, 784);
corpus!(corpus_bestn_0785, corpus_bestn, 785);
corpus!(corpus_bestn_0786, corpus_bestn, 786);
corpus!(corpus_bestn_0787, corpus_bestn, 787);
corpus!(corpus_bestn_0788, corpus_bestn, 788);
corpus!(corpus_bestn_0789, corpus_bestn, 789);
corpus!(corpus_bestn_0790, corpus_bestn, 790);
corpus!(corpus_bestn_0791, corpus_bestn, 791);
corpus!(corpus_bestn_0792, corpus_bestn, 792);
corpus!(corpus_bestn_0793, corpus_bestn, 793);
corpus!(corpus_bestn_0794, corpus_bestn, 794);
corpus!(corpus_bestn_0795, corpus_bestn, 795);
corpus!(corpus_bestn_0796, corpus_bestn, 796);
corpus!(corpus_bestn_0797, corpus_bestn, 797);
corpus!(corpus_bestn_0798, corpus_bestn, 798);
corpus!(corpus_bestn_0799, corpus_bestn, 799);
corpus!(corpus_bestn_0800, corpus_bestn, 800);
corpus!(corpus_bestn_0801, corpus_bestn, 801);
corpus!(corpus_bestn_0802, corpus_bestn, 802);
corpus!(corpus_bestn_0803, corpus_bestn, 803);
corpus!(corpus_bestn_0804, corpus_bestn, 804);
corpus!(corpus_bestn_0805, corpus_bestn, 805);
corpus!(corpus_bestn_0806, corpus_bestn, 806);
corpus!(corpus_bestn_0807, corpus_bestn, 807);
corpus!(corpus_bestn_0808, corpus_bestn, 808);
corpus!(corpus_bestn_0809, corpus_bestn, 809);
corpus!(corpus_bestn_0810, corpus_bestn, 810);
corpus!(corpus_bestn_0811, corpus_bestn, 811);
corpus!(corpus_bestn_0812, corpus_bestn, 812);
corpus!(corpus_bestn_0813, corpus_bestn, 813);
corpus!(corpus_bestn_0814, corpus_bestn, 814);
corpus!(corpus_bestn_0815, corpus_bestn, 815);
corpus!(corpus_bestn_0816, corpus_bestn, 816);
corpus!(corpus_bestn_0817, corpus_bestn, 817);
corpus!(corpus_bestn_0818, corpus_bestn, 818);
corpus!(corpus_bestn_0819, corpus_bestn, 819);
corpus!(corpus_bestn_0820, corpus_bestn, 820);
corpus!(corpus_bestn_0821, corpus_bestn, 821);
corpus!(corpus_bestn_0822, corpus_bestn, 822);
corpus!(corpus_bestn_0823, corpus_bestn, 823);
corpus!(corpus_bestn_0824, corpus_bestn, 824);
corpus!(corpus_bestn_0825, corpus_bestn, 825);
corpus!(corpus_bestn_0826, corpus_bestn, 826);
corpus!(corpus_bestn_0827, corpus_bestn, 827);
corpus!(corpus_bestn_0828, corpus_bestn, 828);
corpus!(corpus_bestn_0829, corpus_bestn, 829);
corpus!(corpus_bestn_0830, corpus_bestn, 830);
corpus!(corpus_bestn_0831, corpus_bestn, 831);
corpus!(corpus_bestn_0832, corpus_bestn, 832);
corpus!(corpus_bestn_0833, corpus_bestn, 833);
corpus!(corpus_bestn_0834, corpus_bestn, 834);
corpus!(corpus_bestn_0835, corpus_bestn, 835);
corpus!(corpus_bestn_0836, corpus_bestn, 836);
corpus!(corpus_bestn_0837, corpus_bestn, 837);
corpus!(corpus_bestn_0838, corpus_bestn, 838);
corpus!(corpus_bestn_0839, corpus_bestn, 839);
corpus!(corpus_bestn_0840, corpus_bestn, 840);
corpus!(corpus_bestn_0841, corpus_bestn, 841);
corpus!(corpus_bestn_0842, corpus_bestn, 842);
corpus!(corpus_bestn_0843, corpus_bestn, 843);
corpus!(corpus_bestn_0844, corpus_bestn, 844);
corpus!(corpus_bestn_0845, corpus_bestn, 845);
corpus!(corpus_bestn_0846, corpus_bestn, 846);
corpus!(corpus_bestn_0847, corpus_bestn, 847);
corpus!(corpus_bestn_0848, corpus_bestn, 848);
corpus!(corpus_bestn_0849, corpus_bestn, 849);
corpus!(corpus_bestn_0850, corpus_bestn, 850);
corpus!(corpus_bestn_0851, corpus_bestn, 851);
corpus!(corpus_bestn_0852, corpus_bestn, 852);
corpus!(corpus_bestn_0853, corpus_bestn, 853);
corpus!(corpus_bestn_0854, corpus_bestn, 854);
corpus!(corpus_bestn_0855, corpus_bestn, 855);
corpus!(corpus_bestn_0856, corpus_bestn, 856);
corpus!(corpus_bestn_0857, corpus_bestn, 857);
corpus!(corpus_bestn_0858, corpus_bestn, 858);
corpus!(corpus_bestn_0859, corpus_bestn, 859);
corpus!(corpus_bestn_0860, corpus_bestn, 860);
corpus!(corpus_bestn_0861, corpus_bestn, 861);
corpus!(corpus_bestn_0862, corpus_bestn, 862);
corpus!(corpus_bestn_0863, corpus_bestn, 863);
corpus!(corpus_bestn_0864, corpus_bestn, 864);
corpus!(corpus_bestn_0865, corpus_bestn, 865);
corpus!(corpus_bestn_0866, corpus_bestn, 866);
corpus!(corpus_bestn_0867, corpus_bestn, 867);
corpus!(corpus_bestn_0868, corpus_bestn, 868);
corpus!(corpus_bestn_0869, corpus_bestn, 869);
corpus!(corpus_bestn_0870, corpus_bestn, 870);
corpus!(corpus_bestn_0871, corpus_bestn, 871);
corpus!(corpus_bestn_0872, corpus_bestn, 872);
corpus!(corpus_bestn_0873, corpus_bestn, 873);
corpus!(corpus_bestn_0874, corpus_bestn, 874);
corpus!(corpus_bestn_0875, corpus_bestn, 875);
corpus!(corpus_bestn_0876, corpus_bestn, 876);
corpus!(corpus_bestn_0877, corpus_bestn, 877);
corpus!(corpus_bestn_0878, corpus_bestn, 878);
corpus!(corpus_bestn_0879, corpus_bestn, 879);
corpus!(corpus_bestn_0880, corpus_bestn, 880);
corpus!(corpus_bestn_0881, corpus_bestn, 881);
corpus!(corpus_bestn_0882, corpus_bestn, 882);
corpus!(corpus_bestn_0883, corpus_bestn, 883);
corpus!(corpus_bestn_0884, corpus_bestn, 884);
corpus!(corpus_bestn_0885, corpus_bestn, 885);
corpus!(corpus_bestn_0886, corpus_bestn, 886);
corpus!(corpus_bestn_0887, corpus_bestn, 887);
corpus!(corpus_bestn_0888, corpus_bestn, 888);
corpus!(corpus_bestn_0889, corpus_bestn, 889);
corpus!(corpus_bestn_0890, corpus_bestn, 890);
corpus!(corpus_bestn_0891, corpus_bestn, 891);
corpus!(corpus_bestn_0892, corpus_bestn, 892);
corpus!(corpus_bestn_0893, corpus_bestn, 893);
corpus!(corpus_bestn_0894, corpus_bestn, 894);
corpus!(corpus_bestn_0895, corpus_bestn, 895);
corpus!(corpus_bestn_0896, corpus_bestn, 896);
corpus!(corpus_bestn_0897, corpus_bestn, 897);
corpus!(corpus_bestn_0898, corpus_bestn, 898);
corpus!(corpus_bestn_0899, corpus_bestn, 899);
corpus!(corpus_bestn_0900, corpus_bestn, 900);
corpus!(corpus_bestn_0901, corpus_bestn, 901);
corpus!(corpus_bestn_0902, corpus_bestn, 902);
corpus!(corpus_bestn_0903, corpus_bestn, 903);
corpus!(corpus_bestn_0904, corpus_bestn, 904);
corpus!(corpus_bestn_0905, corpus_bestn, 905);
corpus!(corpus_bestn_0906, corpus_bestn, 906);
corpus!(corpus_bestn_0907, corpus_bestn, 907);
corpus!(corpus_bestn_0908, corpus_bestn, 908);
corpus!(corpus_bestn_0909, corpus_bestn, 909);
corpus!(corpus_bestn_0910, corpus_bestn, 910);
corpus!(corpus_bestn_0911, corpus_bestn, 911);
corpus!(corpus_bestn_0912, corpus_bestn, 912);
corpus!(corpus_bestn_0913, corpus_bestn, 913);
corpus!(corpus_bestn_0914, corpus_bestn, 914);
corpus!(corpus_bestn_0915, corpus_bestn, 915);
corpus!(corpus_bestn_0916, corpus_bestn, 916);
corpus!(corpus_bestn_0917, corpus_bestn, 917);
corpus!(corpus_bestn_0918, corpus_bestn, 918);
corpus!(corpus_bestn_0919, corpus_bestn, 919);
corpus!(corpus_bestn_0920, corpus_bestn, 920);
corpus!(corpus_bestn_0921, corpus_bestn, 921);
corpus!(corpus_bestn_0922, corpus_bestn, 922);
corpus!(corpus_bestn_0923, corpus_bestn, 923);
corpus!(corpus_bestn_0924, corpus_bestn, 924);
corpus!(corpus_bestn_0925, corpus_bestn, 925);
corpus!(corpus_bestn_0926, corpus_bestn, 926);
corpus!(corpus_bestn_0927, corpus_bestn, 927);
corpus!(corpus_bestn_0928, corpus_bestn, 928);
corpus!(corpus_bestn_0929, corpus_bestn, 929);
corpus!(corpus_bestn_0930, corpus_bestn, 930);
corpus!(corpus_bestn_0931, corpus_bestn, 931);
corpus!(corpus_bestn_0932, corpus_bestn, 932);
corpus!(corpus_bestn_0933, corpus_bestn, 933);
corpus!(corpus_bestn_0934, corpus_bestn, 934);
corpus!(corpus_bestn_0935, corpus_bestn, 935);
corpus!(corpus_bestn_0936, corpus_bestn, 936);
corpus!(corpus_bestn_0937, corpus_bestn, 937);
corpus!(corpus_bestn_0938, corpus_bestn, 938);
corpus!(corpus_bestn_0939, corpus_bestn, 939);
corpus!(corpus_bestn_0940, corpus_bestn, 940);
corpus!(corpus_bestn_0941, corpus_bestn, 941);
corpus!(corpus_bestn_0942, corpus_bestn, 942);
corpus!(corpus_bestn_0943, corpus_bestn, 943);
corpus!(corpus_bestn_0944, corpus_bestn, 944);
corpus!(corpus_bestn_0945, corpus_bestn, 945);
corpus!(corpus_bestn_0946, corpus_bestn, 946);
corpus!(corpus_bestn_0947, corpus_bestn, 947);
corpus!(corpus_bestn_0948, corpus_bestn, 948);
corpus!(corpus_bestn_0949, corpus_bestn, 949);
corpus!(corpus_bestn_0950, corpus_bestn, 950);
corpus!(corpus_bestn_0951, corpus_bestn, 951);
corpus!(corpus_bestn_0952, corpus_bestn, 952);
corpus!(corpus_bestn_0953, corpus_bestn, 953);
corpus!(corpus_bestn_0954, corpus_bestn, 954);
corpus!(corpus_bestn_0955, corpus_bestn, 955);
corpus!(corpus_bestn_0956, corpus_bestn, 956);
corpus!(corpus_bestn_0957, corpus_bestn, 957);
corpus!(corpus_bestn_0958, corpus_bestn, 958);
corpus!(corpus_bestn_0959, corpus_bestn, 959);
corpus!(corpus_bestn_0960, corpus_bestn, 960);
corpus!(corpus_bestn_0961, corpus_bestn, 961);
corpus!(corpus_bestn_0962, corpus_bestn, 962);
corpus!(corpus_bestn_0963, corpus_bestn, 963);
corpus!(corpus_bestn_0964, corpus_bestn, 964);
corpus!(corpus_bestn_0965, corpus_bestn, 965);
corpus!(corpus_bestn_0966, corpus_bestn, 966);
corpus!(corpus_bestn_0967, corpus_bestn, 967);
corpus!(corpus_bestn_0968, corpus_bestn, 968);
corpus!(corpus_bestn_0969, corpus_bestn, 969);
corpus!(corpus_bestn_0970, corpus_bestn, 970);
corpus!(corpus_bestn_0971, corpus_bestn, 971);
corpus!(corpus_bestn_0972, corpus_bestn, 972);
corpus!(corpus_bestn_0973, corpus_bestn, 973);
corpus!(corpus_bestn_0974, corpus_bestn, 974);
corpus!(corpus_bestn_0975, corpus_bestn, 975);
corpus!(corpus_bestn_0976, corpus_bestn, 976);
corpus!(corpus_bestn_0977, corpus_bestn, 977);
corpus!(corpus_bestn_0978, corpus_bestn, 978);
corpus!(corpus_bestn_0979, corpus_bestn, 979);
corpus!(corpus_bestn_0980, corpus_bestn, 980);
corpus!(corpus_bestn_0981, corpus_bestn, 981);
corpus!(corpus_bestn_0982, corpus_bestn, 982);
corpus!(corpus_bestn_0983, corpus_bestn, 983);
corpus!(corpus_bestn_0984, corpus_bestn, 984);
corpus!(corpus_bestn_0985, corpus_bestn, 985);
corpus!(corpus_bestn_0986, corpus_bestn, 986);
corpus!(corpus_bestn_0987, corpus_bestn, 987);
corpus!(corpus_bestn_0988, corpus_bestn, 988);
corpus!(corpus_bestn_0989, corpus_bestn, 989);
corpus!(corpus_bestn_0990, corpus_bestn, 990);
corpus!(corpus_bestn_0991, corpus_bestn, 991);
corpus!(corpus_bestn_0992, corpus_bestn, 992);
corpus!(corpus_bestn_0993, corpus_bestn, 993);
corpus!(corpus_bestn_0994, corpus_bestn, 994);
corpus!(corpus_bestn_0995, corpus_bestn, 995);
corpus!(corpus_bestn_0996, corpus_bestn, 996);
corpus!(corpus_bestn_0997, corpus_bestn, 997);
corpus!(corpus_bestn_0998, corpus_bestn, 998);
corpus!(corpus_bestn_0999, corpus_bestn, 999);
corpus!(corpus_bestn_1000, corpus_bestn, 1000);
// Keluarga replan: 800 kasus ber-seed.
corpus!(corpus_replan_0001, corpus_replan, 1);
corpus!(corpus_replan_0002, corpus_replan, 2);
corpus!(corpus_replan_0003, corpus_replan, 3);
corpus!(corpus_replan_0004, corpus_replan, 4);
corpus!(corpus_replan_0005, corpus_replan, 5);
corpus!(corpus_replan_0006, corpus_replan, 6);
corpus!(corpus_replan_0007, corpus_replan, 7);
corpus!(corpus_replan_0008, corpus_replan, 8);
corpus!(corpus_replan_0009, corpus_replan, 9);
corpus!(corpus_replan_0010, corpus_replan, 10);
corpus!(corpus_replan_0011, corpus_replan, 11);
corpus!(corpus_replan_0012, corpus_replan, 12);
corpus!(corpus_replan_0013, corpus_replan, 13);
corpus!(corpus_replan_0014, corpus_replan, 14);
corpus!(corpus_replan_0015, corpus_replan, 15);
corpus!(corpus_replan_0016, corpus_replan, 16);
corpus!(corpus_replan_0017, corpus_replan, 17);
corpus!(corpus_replan_0018, corpus_replan, 18);
corpus!(corpus_replan_0019, corpus_replan, 19);
corpus!(corpus_replan_0020, corpus_replan, 20);
corpus!(corpus_replan_0021, corpus_replan, 21);
corpus!(corpus_replan_0022, corpus_replan, 22);
corpus!(corpus_replan_0023, corpus_replan, 23);
corpus!(corpus_replan_0024, corpus_replan, 24);
corpus!(corpus_replan_0025, corpus_replan, 25);
corpus!(corpus_replan_0026, corpus_replan, 26);
corpus!(corpus_replan_0027, corpus_replan, 27);
corpus!(corpus_replan_0028, corpus_replan, 28);
corpus!(corpus_replan_0029, corpus_replan, 29);
corpus!(corpus_replan_0030, corpus_replan, 30);
corpus!(corpus_replan_0031, corpus_replan, 31);
corpus!(corpus_replan_0032, corpus_replan, 32);
corpus!(corpus_replan_0033, corpus_replan, 33);
corpus!(corpus_replan_0034, corpus_replan, 34);
corpus!(corpus_replan_0035, corpus_replan, 35);
corpus!(corpus_replan_0036, corpus_replan, 36);
corpus!(corpus_replan_0037, corpus_replan, 37);
corpus!(corpus_replan_0038, corpus_replan, 38);
corpus!(corpus_replan_0039, corpus_replan, 39);
corpus!(corpus_replan_0040, corpus_replan, 40);
corpus!(corpus_replan_0041, corpus_replan, 41);
corpus!(corpus_replan_0042, corpus_replan, 42);
corpus!(corpus_replan_0043, corpus_replan, 43);
corpus!(corpus_replan_0044, corpus_replan, 44);
corpus!(corpus_replan_0045, corpus_replan, 45);
corpus!(corpus_replan_0046, corpus_replan, 46);
corpus!(corpus_replan_0047, corpus_replan, 47);
corpus!(corpus_replan_0048, corpus_replan, 48);
corpus!(corpus_replan_0049, corpus_replan, 49);
corpus!(corpus_replan_0050, corpus_replan, 50);
corpus!(corpus_replan_0051, corpus_replan, 51);
corpus!(corpus_replan_0052, corpus_replan, 52);
corpus!(corpus_replan_0053, corpus_replan, 53);
corpus!(corpus_replan_0054, corpus_replan, 54);
corpus!(corpus_replan_0055, corpus_replan, 55);
corpus!(corpus_replan_0056, corpus_replan, 56);
corpus!(corpus_replan_0057, corpus_replan, 57);
corpus!(corpus_replan_0058, corpus_replan, 58);
corpus!(corpus_replan_0059, corpus_replan, 59);
corpus!(corpus_replan_0060, corpus_replan, 60);
corpus!(corpus_replan_0061, corpus_replan, 61);
corpus!(corpus_replan_0062, corpus_replan, 62);
corpus!(corpus_replan_0063, corpus_replan, 63);
corpus!(corpus_replan_0064, corpus_replan, 64);
corpus!(corpus_replan_0065, corpus_replan, 65);
corpus!(corpus_replan_0066, corpus_replan, 66);
corpus!(corpus_replan_0067, corpus_replan, 67);
corpus!(corpus_replan_0068, corpus_replan, 68);
corpus!(corpus_replan_0069, corpus_replan, 69);
corpus!(corpus_replan_0070, corpus_replan, 70);
corpus!(corpus_replan_0071, corpus_replan, 71);
corpus!(corpus_replan_0072, corpus_replan, 72);
corpus!(corpus_replan_0073, corpus_replan, 73);
corpus!(corpus_replan_0074, corpus_replan, 74);
corpus!(corpus_replan_0075, corpus_replan, 75);
corpus!(corpus_replan_0076, corpus_replan, 76);
corpus!(corpus_replan_0077, corpus_replan, 77);
corpus!(corpus_replan_0078, corpus_replan, 78);
corpus!(corpus_replan_0079, corpus_replan, 79);
corpus!(corpus_replan_0080, corpus_replan, 80);
corpus!(corpus_replan_0081, corpus_replan, 81);
corpus!(corpus_replan_0082, corpus_replan, 82);
corpus!(corpus_replan_0083, corpus_replan, 83);
corpus!(corpus_replan_0084, corpus_replan, 84);
corpus!(corpus_replan_0085, corpus_replan, 85);
corpus!(corpus_replan_0086, corpus_replan, 86);
corpus!(corpus_replan_0087, corpus_replan, 87);
corpus!(corpus_replan_0088, corpus_replan, 88);
corpus!(corpus_replan_0089, corpus_replan, 89);
corpus!(corpus_replan_0090, corpus_replan, 90);
corpus!(corpus_replan_0091, corpus_replan, 91);
corpus!(corpus_replan_0092, corpus_replan, 92);
corpus!(corpus_replan_0093, corpus_replan, 93);
corpus!(corpus_replan_0094, corpus_replan, 94);
corpus!(corpus_replan_0095, corpus_replan, 95);
corpus!(corpus_replan_0096, corpus_replan, 96);
corpus!(corpus_replan_0097, corpus_replan, 97);
corpus!(corpus_replan_0098, corpus_replan, 98);
corpus!(corpus_replan_0099, corpus_replan, 99);
corpus!(corpus_replan_0100, corpus_replan, 100);
corpus!(corpus_replan_0101, corpus_replan, 101);
corpus!(corpus_replan_0102, corpus_replan, 102);
corpus!(corpus_replan_0103, corpus_replan, 103);
corpus!(corpus_replan_0104, corpus_replan, 104);
corpus!(corpus_replan_0105, corpus_replan, 105);
corpus!(corpus_replan_0106, corpus_replan, 106);
corpus!(corpus_replan_0107, corpus_replan, 107);
corpus!(corpus_replan_0108, corpus_replan, 108);
corpus!(corpus_replan_0109, corpus_replan, 109);
corpus!(corpus_replan_0110, corpus_replan, 110);
corpus!(corpus_replan_0111, corpus_replan, 111);
corpus!(corpus_replan_0112, corpus_replan, 112);
corpus!(corpus_replan_0113, corpus_replan, 113);
corpus!(corpus_replan_0114, corpus_replan, 114);
corpus!(corpus_replan_0115, corpus_replan, 115);
corpus!(corpus_replan_0116, corpus_replan, 116);
corpus!(corpus_replan_0117, corpus_replan, 117);
corpus!(corpus_replan_0118, corpus_replan, 118);
corpus!(corpus_replan_0119, corpus_replan, 119);
corpus!(corpus_replan_0120, corpus_replan, 120);
corpus!(corpus_replan_0121, corpus_replan, 121);
corpus!(corpus_replan_0122, corpus_replan, 122);
corpus!(corpus_replan_0123, corpus_replan, 123);
corpus!(corpus_replan_0124, corpus_replan, 124);
corpus!(corpus_replan_0125, corpus_replan, 125);
corpus!(corpus_replan_0126, corpus_replan, 126);
corpus!(corpus_replan_0127, corpus_replan, 127);
corpus!(corpus_replan_0128, corpus_replan, 128);
corpus!(corpus_replan_0129, corpus_replan, 129);
corpus!(corpus_replan_0130, corpus_replan, 130);
corpus!(corpus_replan_0131, corpus_replan, 131);
corpus!(corpus_replan_0132, corpus_replan, 132);
corpus!(corpus_replan_0133, corpus_replan, 133);
corpus!(corpus_replan_0134, corpus_replan, 134);
corpus!(corpus_replan_0135, corpus_replan, 135);
corpus!(corpus_replan_0136, corpus_replan, 136);
corpus!(corpus_replan_0137, corpus_replan, 137);
corpus!(corpus_replan_0138, corpus_replan, 138);
corpus!(corpus_replan_0139, corpus_replan, 139);
corpus!(corpus_replan_0140, corpus_replan, 140);
corpus!(corpus_replan_0141, corpus_replan, 141);
corpus!(corpus_replan_0142, corpus_replan, 142);
corpus!(corpus_replan_0143, corpus_replan, 143);
corpus!(corpus_replan_0144, corpus_replan, 144);
corpus!(corpus_replan_0145, corpus_replan, 145);
corpus!(corpus_replan_0146, corpus_replan, 146);
corpus!(corpus_replan_0147, corpus_replan, 147);
corpus!(corpus_replan_0148, corpus_replan, 148);
corpus!(corpus_replan_0149, corpus_replan, 149);
corpus!(corpus_replan_0150, corpus_replan, 150);
corpus!(corpus_replan_0151, corpus_replan, 151);
corpus!(corpus_replan_0152, corpus_replan, 152);
corpus!(corpus_replan_0153, corpus_replan, 153);
corpus!(corpus_replan_0154, corpus_replan, 154);
corpus!(corpus_replan_0155, corpus_replan, 155);
corpus!(corpus_replan_0156, corpus_replan, 156);
corpus!(corpus_replan_0157, corpus_replan, 157);
corpus!(corpus_replan_0158, corpus_replan, 158);
corpus!(corpus_replan_0159, corpus_replan, 159);
corpus!(corpus_replan_0160, corpus_replan, 160);
corpus!(corpus_replan_0161, corpus_replan, 161);
corpus!(corpus_replan_0162, corpus_replan, 162);
corpus!(corpus_replan_0163, corpus_replan, 163);
corpus!(corpus_replan_0164, corpus_replan, 164);
corpus!(corpus_replan_0165, corpus_replan, 165);
corpus!(corpus_replan_0166, corpus_replan, 166);
corpus!(corpus_replan_0167, corpus_replan, 167);
corpus!(corpus_replan_0168, corpus_replan, 168);
corpus!(corpus_replan_0169, corpus_replan, 169);
corpus!(corpus_replan_0170, corpus_replan, 170);
corpus!(corpus_replan_0171, corpus_replan, 171);
corpus!(corpus_replan_0172, corpus_replan, 172);
corpus!(corpus_replan_0173, corpus_replan, 173);
corpus!(corpus_replan_0174, corpus_replan, 174);
corpus!(corpus_replan_0175, corpus_replan, 175);
corpus!(corpus_replan_0176, corpus_replan, 176);
corpus!(corpus_replan_0177, corpus_replan, 177);
corpus!(corpus_replan_0178, corpus_replan, 178);
corpus!(corpus_replan_0179, corpus_replan, 179);
corpus!(corpus_replan_0180, corpus_replan, 180);
corpus!(corpus_replan_0181, corpus_replan, 181);
corpus!(corpus_replan_0182, corpus_replan, 182);
corpus!(corpus_replan_0183, corpus_replan, 183);
corpus!(corpus_replan_0184, corpus_replan, 184);
corpus!(corpus_replan_0185, corpus_replan, 185);
corpus!(corpus_replan_0186, corpus_replan, 186);
corpus!(corpus_replan_0187, corpus_replan, 187);
corpus!(corpus_replan_0188, corpus_replan, 188);
corpus!(corpus_replan_0189, corpus_replan, 189);
corpus!(corpus_replan_0190, corpus_replan, 190);
corpus!(corpus_replan_0191, corpus_replan, 191);
corpus!(corpus_replan_0192, corpus_replan, 192);
corpus!(corpus_replan_0193, corpus_replan, 193);
corpus!(corpus_replan_0194, corpus_replan, 194);
corpus!(corpus_replan_0195, corpus_replan, 195);
corpus!(corpus_replan_0196, corpus_replan, 196);
corpus!(corpus_replan_0197, corpus_replan, 197);
corpus!(corpus_replan_0198, corpus_replan, 198);
corpus!(corpus_replan_0199, corpus_replan, 199);
corpus!(corpus_replan_0200, corpus_replan, 200);
corpus!(corpus_replan_0201, corpus_replan, 201);
corpus!(corpus_replan_0202, corpus_replan, 202);
corpus!(corpus_replan_0203, corpus_replan, 203);
corpus!(corpus_replan_0204, corpus_replan, 204);
corpus!(corpus_replan_0205, corpus_replan, 205);
corpus!(corpus_replan_0206, corpus_replan, 206);
corpus!(corpus_replan_0207, corpus_replan, 207);
corpus!(corpus_replan_0208, corpus_replan, 208);
corpus!(corpus_replan_0209, corpus_replan, 209);
corpus!(corpus_replan_0210, corpus_replan, 210);
corpus!(corpus_replan_0211, corpus_replan, 211);
corpus!(corpus_replan_0212, corpus_replan, 212);
corpus!(corpus_replan_0213, corpus_replan, 213);
corpus!(corpus_replan_0214, corpus_replan, 214);
corpus!(corpus_replan_0215, corpus_replan, 215);
corpus!(corpus_replan_0216, corpus_replan, 216);
corpus!(corpus_replan_0217, corpus_replan, 217);
corpus!(corpus_replan_0218, corpus_replan, 218);
corpus!(corpus_replan_0219, corpus_replan, 219);
corpus!(corpus_replan_0220, corpus_replan, 220);
corpus!(corpus_replan_0221, corpus_replan, 221);
corpus!(corpus_replan_0222, corpus_replan, 222);
corpus!(corpus_replan_0223, corpus_replan, 223);
corpus!(corpus_replan_0224, corpus_replan, 224);
corpus!(corpus_replan_0225, corpus_replan, 225);
corpus!(corpus_replan_0226, corpus_replan, 226);
corpus!(corpus_replan_0227, corpus_replan, 227);
corpus!(corpus_replan_0228, corpus_replan, 228);
corpus!(corpus_replan_0229, corpus_replan, 229);
corpus!(corpus_replan_0230, corpus_replan, 230);
corpus!(corpus_replan_0231, corpus_replan, 231);
corpus!(corpus_replan_0232, corpus_replan, 232);
corpus!(corpus_replan_0233, corpus_replan, 233);
corpus!(corpus_replan_0234, corpus_replan, 234);
corpus!(corpus_replan_0235, corpus_replan, 235);
corpus!(corpus_replan_0236, corpus_replan, 236);
corpus!(corpus_replan_0237, corpus_replan, 237);
corpus!(corpus_replan_0238, corpus_replan, 238);
corpus!(corpus_replan_0239, corpus_replan, 239);
corpus!(corpus_replan_0240, corpus_replan, 240);
corpus!(corpus_replan_0241, corpus_replan, 241);
corpus!(corpus_replan_0242, corpus_replan, 242);
corpus!(corpus_replan_0243, corpus_replan, 243);
corpus!(corpus_replan_0244, corpus_replan, 244);
corpus!(corpus_replan_0245, corpus_replan, 245);
corpus!(corpus_replan_0246, corpus_replan, 246);
corpus!(corpus_replan_0247, corpus_replan, 247);
corpus!(corpus_replan_0248, corpus_replan, 248);
corpus!(corpus_replan_0249, corpus_replan, 249);
corpus!(corpus_replan_0250, corpus_replan, 250);
corpus!(corpus_replan_0251, corpus_replan, 251);
corpus!(corpus_replan_0252, corpus_replan, 252);
corpus!(corpus_replan_0253, corpus_replan, 253);
corpus!(corpus_replan_0254, corpus_replan, 254);
corpus!(corpus_replan_0255, corpus_replan, 255);
corpus!(corpus_replan_0256, corpus_replan, 256);
corpus!(corpus_replan_0257, corpus_replan, 257);
corpus!(corpus_replan_0258, corpus_replan, 258);
corpus!(corpus_replan_0259, corpus_replan, 259);
corpus!(corpus_replan_0260, corpus_replan, 260);
corpus!(corpus_replan_0261, corpus_replan, 261);
corpus!(corpus_replan_0262, corpus_replan, 262);
corpus!(corpus_replan_0263, corpus_replan, 263);
corpus!(corpus_replan_0264, corpus_replan, 264);
corpus!(corpus_replan_0265, corpus_replan, 265);
corpus!(corpus_replan_0266, corpus_replan, 266);
corpus!(corpus_replan_0267, corpus_replan, 267);
corpus!(corpus_replan_0268, corpus_replan, 268);
corpus!(corpus_replan_0269, corpus_replan, 269);
corpus!(corpus_replan_0270, corpus_replan, 270);
corpus!(corpus_replan_0271, corpus_replan, 271);
corpus!(corpus_replan_0272, corpus_replan, 272);
corpus!(corpus_replan_0273, corpus_replan, 273);
corpus!(corpus_replan_0274, corpus_replan, 274);
corpus!(corpus_replan_0275, corpus_replan, 275);
corpus!(corpus_replan_0276, corpus_replan, 276);
corpus!(corpus_replan_0277, corpus_replan, 277);
corpus!(corpus_replan_0278, corpus_replan, 278);
corpus!(corpus_replan_0279, corpus_replan, 279);
corpus!(corpus_replan_0280, corpus_replan, 280);
corpus!(corpus_replan_0281, corpus_replan, 281);
corpus!(corpus_replan_0282, corpus_replan, 282);
corpus!(corpus_replan_0283, corpus_replan, 283);
corpus!(corpus_replan_0284, corpus_replan, 284);
corpus!(corpus_replan_0285, corpus_replan, 285);
corpus!(corpus_replan_0286, corpus_replan, 286);
corpus!(corpus_replan_0287, corpus_replan, 287);
corpus!(corpus_replan_0288, corpus_replan, 288);
corpus!(corpus_replan_0289, corpus_replan, 289);
corpus!(corpus_replan_0290, corpus_replan, 290);
corpus!(corpus_replan_0291, corpus_replan, 291);
corpus!(corpus_replan_0292, corpus_replan, 292);
corpus!(corpus_replan_0293, corpus_replan, 293);
corpus!(corpus_replan_0294, corpus_replan, 294);
corpus!(corpus_replan_0295, corpus_replan, 295);
corpus!(corpus_replan_0296, corpus_replan, 296);
corpus!(corpus_replan_0297, corpus_replan, 297);
corpus!(corpus_replan_0298, corpus_replan, 298);
corpus!(corpus_replan_0299, corpus_replan, 299);
corpus!(corpus_replan_0300, corpus_replan, 300);
corpus!(corpus_replan_0301, corpus_replan, 301);
corpus!(corpus_replan_0302, corpus_replan, 302);
corpus!(corpus_replan_0303, corpus_replan, 303);
corpus!(corpus_replan_0304, corpus_replan, 304);
corpus!(corpus_replan_0305, corpus_replan, 305);
corpus!(corpus_replan_0306, corpus_replan, 306);
corpus!(corpus_replan_0307, corpus_replan, 307);
corpus!(corpus_replan_0308, corpus_replan, 308);
corpus!(corpus_replan_0309, corpus_replan, 309);
corpus!(corpus_replan_0310, corpus_replan, 310);
corpus!(corpus_replan_0311, corpus_replan, 311);
corpus!(corpus_replan_0312, corpus_replan, 312);
corpus!(corpus_replan_0313, corpus_replan, 313);
corpus!(corpus_replan_0314, corpus_replan, 314);
corpus!(corpus_replan_0315, corpus_replan, 315);
corpus!(corpus_replan_0316, corpus_replan, 316);
corpus!(corpus_replan_0317, corpus_replan, 317);
corpus!(corpus_replan_0318, corpus_replan, 318);
corpus!(corpus_replan_0319, corpus_replan, 319);
corpus!(corpus_replan_0320, corpus_replan, 320);
corpus!(corpus_replan_0321, corpus_replan, 321);
corpus!(corpus_replan_0322, corpus_replan, 322);
corpus!(corpus_replan_0323, corpus_replan, 323);
corpus!(corpus_replan_0324, corpus_replan, 324);
corpus!(corpus_replan_0325, corpus_replan, 325);
corpus!(corpus_replan_0326, corpus_replan, 326);
corpus!(corpus_replan_0327, corpus_replan, 327);
corpus!(corpus_replan_0328, corpus_replan, 328);
corpus!(corpus_replan_0329, corpus_replan, 329);
corpus!(corpus_replan_0330, corpus_replan, 330);
corpus!(corpus_replan_0331, corpus_replan, 331);
corpus!(corpus_replan_0332, corpus_replan, 332);
corpus!(corpus_replan_0333, corpus_replan, 333);
corpus!(corpus_replan_0334, corpus_replan, 334);
corpus!(corpus_replan_0335, corpus_replan, 335);
corpus!(corpus_replan_0336, corpus_replan, 336);
corpus!(corpus_replan_0337, corpus_replan, 337);
corpus!(corpus_replan_0338, corpus_replan, 338);
corpus!(corpus_replan_0339, corpus_replan, 339);
corpus!(corpus_replan_0340, corpus_replan, 340);
corpus!(corpus_replan_0341, corpus_replan, 341);
corpus!(corpus_replan_0342, corpus_replan, 342);
corpus!(corpus_replan_0343, corpus_replan, 343);
corpus!(corpus_replan_0344, corpus_replan, 344);
corpus!(corpus_replan_0345, corpus_replan, 345);
corpus!(corpus_replan_0346, corpus_replan, 346);
corpus!(corpus_replan_0347, corpus_replan, 347);
corpus!(corpus_replan_0348, corpus_replan, 348);
corpus!(corpus_replan_0349, corpus_replan, 349);
corpus!(corpus_replan_0350, corpus_replan, 350);
corpus!(corpus_replan_0351, corpus_replan, 351);
corpus!(corpus_replan_0352, corpus_replan, 352);
corpus!(corpus_replan_0353, corpus_replan, 353);
corpus!(corpus_replan_0354, corpus_replan, 354);
corpus!(corpus_replan_0355, corpus_replan, 355);
corpus!(corpus_replan_0356, corpus_replan, 356);
corpus!(corpus_replan_0357, corpus_replan, 357);
corpus!(corpus_replan_0358, corpus_replan, 358);
corpus!(corpus_replan_0359, corpus_replan, 359);
corpus!(corpus_replan_0360, corpus_replan, 360);
corpus!(corpus_replan_0361, corpus_replan, 361);
corpus!(corpus_replan_0362, corpus_replan, 362);
corpus!(corpus_replan_0363, corpus_replan, 363);
corpus!(corpus_replan_0364, corpus_replan, 364);
corpus!(corpus_replan_0365, corpus_replan, 365);
corpus!(corpus_replan_0366, corpus_replan, 366);
corpus!(corpus_replan_0367, corpus_replan, 367);
corpus!(corpus_replan_0368, corpus_replan, 368);
corpus!(corpus_replan_0369, corpus_replan, 369);
corpus!(corpus_replan_0370, corpus_replan, 370);
corpus!(corpus_replan_0371, corpus_replan, 371);
corpus!(corpus_replan_0372, corpus_replan, 372);
corpus!(corpus_replan_0373, corpus_replan, 373);
corpus!(corpus_replan_0374, corpus_replan, 374);
corpus!(corpus_replan_0375, corpus_replan, 375);
corpus!(corpus_replan_0376, corpus_replan, 376);
corpus!(corpus_replan_0377, corpus_replan, 377);
corpus!(corpus_replan_0378, corpus_replan, 378);
corpus!(corpus_replan_0379, corpus_replan, 379);
corpus!(corpus_replan_0380, corpus_replan, 380);
corpus!(corpus_replan_0381, corpus_replan, 381);
corpus!(corpus_replan_0382, corpus_replan, 382);
corpus!(corpus_replan_0383, corpus_replan, 383);
corpus!(corpus_replan_0384, corpus_replan, 384);
corpus!(corpus_replan_0385, corpus_replan, 385);
corpus!(corpus_replan_0386, corpus_replan, 386);
corpus!(corpus_replan_0387, corpus_replan, 387);
corpus!(corpus_replan_0388, corpus_replan, 388);
corpus!(corpus_replan_0389, corpus_replan, 389);
corpus!(corpus_replan_0390, corpus_replan, 390);
corpus!(corpus_replan_0391, corpus_replan, 391);
corpus!(corpus_replan_0392, corpus_replan, 392);
corpus!(corpus_replan_0393, corpus_replan, 393);
corpus!(corpus_replan_0394, corpus_replan, 394);
corpus!(corpus_replan_0395, corpus_replan, 395);
corpus!(corpus_replan_0396, corpus_replan, 396);
corpus!(corpus_replan_0397, corpus_replan, 397);
corpus!(corpus_replan_0398, corpus_replan, 398);
corpus!(corpus_replan_0399, corpus_replan, 399);
corpus!(corpus_replan_0400, corpus_replan, 400);
corpus!(corpus_replan_0401, corpus_replan, 401);
corpus!(corpus_replan_0402, corpus_replan, 402);
corpus!(corpus_replan_0403, corpus_replan, 403);
corpus!(corpus_replan_0404, corpus_replan, 404);
corpus!(corpus_replan_0405, corpus_replan, 405);
corpus!(corpus_replan_0406, corpus_replan, 406);
corpus!(corpus_replan_0407, corpus_replan, 407);
corpus!(corpus_replan_0408, corpus_replan, 408);
corpus!(corpus_replan_0409, corpus_replan, 409);
corpus!(corpus_replan_0410, corpus_replan, 410);
corpus!(corpus_replan_0411, corpus_replan, 411);
corpus!(corpus_replan_0412, corpus_replan, 412);
corpus!(corpus_replan_0413, corpus_replan, 413);
corpus!(corpus_replan_0414, corpus_replan, 414);
corpus!(corpus_replan_0415, corpus_replan, 415);
corpus!(corpus_replan_0416, corpus_replan, 416);
corpus!(corpus_replan_0417, corpus_replan, 417);
corpus!(corpus_replan_0418, corpus_replan, 418);
corpus!(corpus_replan_0419, corpus_replan, 419);
corpus!(corpus_replan_0420, corpus_replan, 420);
corpus!(corpus_replan_0421, corpus_replan, 421);
corpus!(corpus_replan_0422, corpus_replan, 422);
corpus!(corpus_replan_0423, corpus_replan, 423);
corpus!(corpus_replan_0424, corpus_replan, 424);
corpus!(corpus_replan_0425, corpus_replan, 425);
corpus!(corpus_replan_0426, corpus_replan, 426);
corpus!(corpus_replan_0427, corpus_replan, 427);
corpus!(corpus_replan_0428, corpus_replan, 428);
corpus!(corpus_replan_0429, corpus_replan, 429);
corpus!(corpus_replan_0430, corpus_replan, 430);
corpus!(corpus_replan_0431, corpus_replan, 431);
corpus!(corpus_replan_0432, corpus_replan, 432);
corpus!(corpus_replan_0433, corpus_replan, 433);
corpus!(corpus_replan_0434, corpus_replan, 434);
corpus!(corpus_replan_0435, corpus_replan, 435);
corpus!(corpus_replan_0436, corpus_replan, 436);
corpus!(corpus_replan_0437, corpus_replan, 437);
corpus!(corpus_replan_0438, corpus_replan, 438);
corpus!(corpus_replan_0439, corpus_replan, 439);
corpus!(corpus_replan_0440, corpus_replan, 440);
corpus!(corpus_replan_0441, corpus_replan, 441);
corpus!(corpus_replan_0442, corpus_replan, 442);
corpus!(corpus_replan_0443, corpus_replan, 443);
corpus!(corpus_replan_0444, corpus_replan, 444);
corpus!(corpus_replan_0445, corpus_replan, 445);
corpus!(corpus_replan_0446, corpus_replan, 446);
corpus!(corpus_replan_0447, corpus_replan, 447);
corpus!(corpus_replan_0448, corpus_replan, 448);
corpus!(corpus_replan_0449, corpus_replan, 449);
corpus!(corpus_replan_0450, corpus_replan, 450);
corpus!(corpus_replan_0451, corpus_replan, 451);
corpus!(corpus_replan_0452, corpus_replan, 452);
corpus!(corpus_replan_0453, corpus_replan, 453);
corpus!(corpus_replan_0454, corpus_replan, 454);
corpus!(corpus_replan_0455, corpus_replan, 455);
corpus!(corpus_replan_0456, corpus_replan, 456);
corpus!(corpus_replan_0457, corpus_replan, 457);
corpus!(corpus_replan_0458, corpus_replan, 458);
corpus!(corpus_replan_0459, corpus_replan, 459);
corpus!(corpus_replan_0460, corpus_replan, 460);
corpus!(corpus_replan_0461, corpus_replan, 461);
corpus!(corpus_replan_0462, corpus_replan, 462);
corpus!(corpus_replan_0463, corpus_replan, 463);
corpus!(corpus_replan_0464, corpus_replan, 464);
corpus!(corpus_replan_0465, corpus_replan, 465);
corpus!(corpus_replan_0466, corpus_replan, 466);
corpus!(corpus_replan_0467, corpus_replan, 467);
corpus!(corpus_replan_0468, corpus_replan, 468);
corpus!(corpus_replan_0469, corpus_replan, 469);
corpus!(corpus_replan_0470, corpus_replan, 470);
corpus!(corpus_replan_0471, corpus_replan, 471);
corpus!(corpus_replan_0472, corpus_replan, 472);
corpus!(corpus_replan_0473, corpus_replan, 473);
corpus!(corpus_replan_0474, corpus_replan, 474);
corpus!(corpus_replan_0475, corpus_replan, 475);
corpus!(corpus_replan_0476, corpus_replan, 476);
corpus!(corpus_replan_0477, corpus_replan, 477);
corpus!(corpus_replan_0478, corpus_replan, 478);
corpus!(corpus_replan_0479, corpus_replan, 479);
corpus!(corpus_replan_0480, corpus_replan, 480);
corpus!(corpus_replan_0481, corpus_replan, 481);
corpus!(corpus_replan_0482, corpus_replan, 482);
corpus!(corpus_replan_0483, corpus_replan, 483);
corpus!(corpus_replan_0484, corpus_replan, 484);
corpus!(corpus_replan_0485, corpus_replan, 485);
corpus!(corpus_replan_0486, corpus_replan, 486);
corpus!(corpus_replan_0487, corpus_replan, 487);
corpus!(corpus_replan_0488, corpus_replan, 488);
corpus!(corpus_replan_0489, corpus_replan, 489);
corpus!(corpus_replan_0490, corpus_replan, 490);
corpus!(corpus_replan_0491, corpus_replan, 491);
corpus!(corpus_replan_0492, corpus_replan, 492);
corpus!(corpus_replan_0493, corpus_replan, 493);
corpus!(corpus_replan_0494, corpus_replan, 494);
corpus!(corpus_replan_0495, corpus_replan, 495);
corpus!(corpus_replan_0496, corpus_replan, 496);
corpus!(corpus_replan_0497, corpus_replan, 497);
corpus!(corpus_replan_0498, corpus_replan, 498);
corpus!(corpus_replan_0499, corpus_replan, 499);
corpus!(corpus_replan_0500, corpus_replan, 500);
corpus!(corpus_replan_0501, corpus_replan, 501);
corpus!(corpus_replan_0502, corpus_replan, 502);
corpus!(corpus_replan_0503, corpus_replan, 503);
corpus!(corpus_replan_0504, corpus_replan, 504);
corpus!(corpus_replan_0505, corpus_replan, 505);
corpus!(corpus_replan_0506, corpus_replan, 506);
corpus!(corpus_replan_0507, corpus_replan, 507);
corpus!(corpus_replan_0508, corpus_replan, 508);
corpus!(corpus_replan_0509, corpus_replan, 509);
corpus!(corpus_replan_0510, corpus_replan, 510);
corpus!(corpus_replan_0511, corpus_replan, 511);
corpus!(corpus_replan_0512, corpus_replan, 512);
corpus!(corpus_replan_0513, corpus_replan, 513);
corpus!(corpus_replan_0514, corpus_replan, 514);
corpus!(corpus_replan_0515, corpus_replan, 515);
corpus!(corpus_replan_0516, corpus_replan, 516);
corpus!(corpus_replan_0517, corpus_replan, 517);
corpus!(corpus_replan_0518, corpus_replan, 518);
corpus!(corpus_replan_0519, corpus_replan, 519);
corpus!(corpus_replan_0520, corpus_replan, 520);
corpus!(corpus_replan_0521, corpus_replan, 521);
corpus!(corpus_replan_0522, corpus_replan, 522);
corpus!(corpus_replan_0523, corpus_replan, 523);
corpus!(corpus_replan_0524, corpus_replan, 524);
corpus!(corpus_replan_0525, corpus_replan, 525);
corpus!(corpus_replan_0526, corpus_replan, 526);
corpus!(corpus_replan_0527, corpus_replan, 527);
corpus!(corpus_replan_0528, corpus_replan, 528);
corpus!(corpus_replan_0529, corpus_replan, 529);
corpus!(corpus_replan_0530, corpus_replan, 530);
corpus!(corpus_replan_0531, corpus_replan, 531);
corpus!(corpus_replan_0532, corpus_replan, 532);
corpus!(corpus_replan_0533, corpus_replan, 533);
corpus!(corpus_replan_0534, corpus_replan, 534);
corpus!(corpus_replan_0535, corpus_replan, 535);
corpus!(corpus_replan_0536, corpus_replan, 536);
corpus!(corpus_replan_0537, corpus_replan, 537);
corpus!(corpus_replan_0538, corpus_replan, 538);
corpus!(corpus_replan_0539, corpus_replan, 539);
corpus!(corpus_replan_0540, corpus_replan, 540);
corpus!(corpus_replan_0541, corpus_replan, 541);
corpus!(corpus_replan_0542, corpus_replan, 542);
corpus!(corpus_replan_0543, corpus_replan, 543);
corpus!(corpus_replan_0544, corpus_replan, 544);
corpus!(corpus_replan_0545, corpus_replan, 545);
corpus!(corpus_replan_0546, corpus_replan, 546);
corpus!(corpus_replan_0547, corpus_replan, 547);
corpus!(corpus_replan_0548, corpus_replan, 548);
corpus!(corpus_replan_0549, corpus_replan, 549);
corpus!(corpus_replan_0550, corpus_replan, 550);
corpus!(corpus_replan_0551, corpus_replan, 551);
corpus!(corpus_replan_0552, corpus_replan, 552);
corpus!(corpus_replan_0553, corpus_replan, 553);
corpus!(corpus_replan_0554, corpus_replan, 554);
corpus!(corpus_replan_0555, corpus_replan, 555);
corpus!(corpus_replan_0556, corpus_replan, 556);
corpus!(corpus_replan_0557, corpus_replan, 557);
corpus!(corpus_replan_0558, corpus_replan, 558);
corpus!(corpus_replan_0559, corpus_replan, 559);
corpus!(corpus_replan_0560, corpus_replan, 560);
corpus!(corpus_replan_0561, corpus_replan, 561);
corpus!(corpus_replan_0562, corpus_replan, 562);
corpus!(corpus_replan_0563, corpus_replan, 563);
corpus!(corpus_replan_0564, corpus_replan, 564);
corpus!(corpus_replan_0565, corpus_replan, 565);
corpus!(corpus_replan_0566, corpus_replan, 566);
corpus!(corpus_replan_0567, corpus_replan, 567);
corpus!(corpus_replan_0568, corpus_replan, 568);
corpus!(corpus_replan_0569, corpus_replan, 569);
corpus!(corpus_replan_0570, corpus_replan, 570);
corpus!(corpus_replan_0571, corpus_replan, 571);
corpus!(corpus_replan_0572, corpus_replan, 572);
corpus!(corpus_replan_0573, corpus_replan, 573);
corpus!(corpus_replan_0574, corpus_replan, 574);
corpus!(corpus_replan_0575, corpus_replan, 575);
corpus!(corpus_replan_0576, corpus_replan, 576);
corpus!(corpus_replan_0577, corpus_replan, 577);
corpus!(corpus_replan_0578, corpus_replan, 578);
corpus!(corpus_replan_0579, corpus_replan, 579);
corpus!(corpus_replan_0580, corpus_replan, 580);
corpus!(corpus_replan_0581, corpus_replan, 581);
corpus!(corpus_replan_0582, corpus_replan, 582);
corpus!(corpus_replan_0583, corpus_replan, 583);
corpus!(corpus_replan_0584, corpus_replan, 584);
corpus!(corpus_replan_0585, corpus_replan, 585);
corpus!(corpus_replan_0586, corpus_replan, 586);
corpus!(corpus_replan_0587, corpus_replan, 587);
corpus!(corpus_replan_0588, corpus_replan, 588);
corpus!(corpus_replan_0589, corpus_replan, 589);
corpus!(corpus_replan_0590, corpus_replan, 590);
corpus!(corpus_replan_0591, corpus_replan, 591);
corpus!(corpus_replan_0592, corpus_replan, 592);
corpus!(corpus_replan_0593, corpus_replan, 593);
corpus!(corpus_replan_0594, corpus_replan, 594);
corpus!(corpus_replan_0595, corpus_replan, 595);
corpus!(corpus_replan_0596, corpus_replan, 596);
corpus!(corpus_replan_0597, corpus_replan, 597);
corpus!(corpus_replan_0598, corpus_replan, 598);
corpus!(corpus_replan_0599, corpus_replan, 599);
corpus!(corpus_replan_0600, corpus_replan, 600);
corpus!(corpus_replan_0601, corpus_replan, 601);
corpus!(corpus_replan_0602, corpus_replan, 602);
corpus!(corpus_replan_0603, corpus_replan, 603);
corpus!(corpus_replan_0604, corpus_replan, 604);
corpus!(corpus_replan_0605, corpus_replan, 605);
corpus!(corpus_replan_0606, corpus_replan, 606);
corpus!(corpus_replan_0607, corpus_replan, 607);
corpus!(corpus_replan_0608, corpus_replan, 608);
corpus!(corpus_replan_0609, corpus_replan, 609);
corpus!(corpus_replan_0610, corpus_replan, 610);
corpus!(corpus_replan_0611, corpus_replan, 611);
corpus!(corpus_replan_0612, corpus_replan, 612);
corpus!(corpus_replan_0613, corpus_replan, 613);
corpus!(corpus_replan_0614, corpus_replan, 614);
corpus!(corpus_replan_0615, corpus_replan, 615);
corpus!(corpus_replan_0616, corpus_replan, 616);
corpus!(corpus_replan_0617, corpus_replan, 617);
corpus!(corpus_replan_0618, corpus_replan, 618);
corpus!(corpus_replan_0619, corpus_replan, 619);
corpus!(corpus_replan_0620, corpus_replan, 620);
corpus!(corpus_replan_0621, corpus_replan, 621);
corpus!(corpus_replan_0622, corpus_replan, 622);
corpus!(corpus_replan_0623, corpus_replan, 623);
corpus!(corpus_replan_0624, corpus_replan, 624);
corpus!(corpus_replan_0625, corpus_replan, 625);
corpus!(corpus_replan_0626, corpus_replan, 626);
corpus!(corpus_replan_0627, corpus_replan, 627);
corpus!(corpus_replan_0628, corpus_replan, 628);
corpus!(corpus_replan_0629, corpus_replan, 629);
corpus!(corpus_replan_0630, corpus_replan, 630);
corpus!(corpus_replan_0631, corpus_replan, 631);
corpus!(corpus_replan_0632, corpus_replan, 632);
corpus!(corpus_replan_0633, corpus_replan, 633);
corpus!(corpus_replan_0634, corpus_replan, 634);
corpus!(corpus_replan_0635, corpus_replan, 635);
corpus!(corpus_replan_0636, corpus_replan, 636);
corpus!(corpus_replan_0637, corpus_replan, 637);
corpus!(corpus_replan_0638, corpus_replan, 638);
corpus!(corpus_replan_0639, corpus_replan, 639);
corpus!(corpus_replan_0640, corpus_replan, 640);
corpus!(corpus_replan_0641, corpus_replan, 641);
corpus!(corpus_replan_0642, corpus_replan, 642);
corpus!(corpus_replan_0643, corpus_replan, 643);
corpus!(corpus_replan_0644, corpus_replan, 644);
corpus!(corpus_replan_0645, corpus_replan, 645);
corpus!(corpus_replan_0646, corpus_replan, 646);
corpus!(corpus_replan_0647, corpus_replan, 647);
corpus!(corpus_replan_0648, corpus_replan, 648);
corpus!(corpus_replan_0649, corpus_replan, 649);
corpus!(corpus_replan_0650, corpus_replan, 650);
corpus!(corpus_replan_0651, corpus_replan, 651);
corpus!(corpus_replan_0652, corpus_replan, 652);
corpus!(corpus_replan_0653, corpus_replan, 653);
corpus!(corpus_replan_0654, corpus_replan, 654);
corpus!(corpus_replan_0655, corpus_replan, 655);
corpus!(corpus_replan_0656, corpus_replan, 656);
corpus!(corpus_replan_0657, corpus_replan, 657);
corpus!(corpus_replan_0658, corpus_replan, 658);
corpus!(corpus_replan_0659, corpus_replan, 659);
corpus!(corpus_replan_0660, corpus_replan, 660);
corpus!(corpus_replan_0661, corpus_replan, 661);
corpus!(corpus_replan_0662, corpus_replan, 662);
corpus!(corpus_replan_0663, corpus_replan, 663);
corpus!(corpus_replan_0664, corpus_replan, 664);
corpus!(corpus_replan_0665, corpus_replan, 665);
corpus!(corpus_replan_0666, corpus_replan, 666);
corpus!(corpus_replan_0667, corpus_replan, 667);
corpus!(corpus_replan_0668, corpus_replan, 668);
corpus!(corpus_replan_0669, corpus_replan, 669);
corpus!(corpus_replan_0670, corpus_replan, 670);
corpus!(corpus_replan_0671, corpus_replan, 671);
corpus!(corpus_replan_0672, corpus_replan, 672);
corpus!(corpus_replan_0673, corpus_replan, 673);
corpus!(corpus_replan_0674, corpus_replan, 674);
corpus!(corpus_replan_0675, corpus_replan, 675);
corpus!(corpus_replan_0676, corpus_replan, 676);
corpus!(corpus_replan_0677, corpus_replan, 677);
corpus!(corpus_replan_0678, corpus_replan, 678);
corpus!(corpus_replan_0679, corpus_replan, 679);
corpus!(corpus_replan_0680, corpus_replan, 680);
corpus!(corpus_replan_0681, corpus_replan, 681);
corpus!(corpus_replan_0682, corpus_replan, 682);
corpus!(corpus_replan_0683, corpus_replan, 683);
corpus!(corpus_replan_0684, corpus_replan, 684);
corpus!(corpus_replan_0685, corpus_replan, 685);
corpus!(corpus_replan_0686, corpus_replan, 686);
corpus!(corpus_replan_0687, corpus_replan, 687);
corpus!(corpus_replan_0688, corpus_replan, 688);
corpus!(corpus_replan_0689, corpus_replan, 689);
corpus!(corpus_replan_0690, corpus_replan, 690);
corpus!(corpus_replan_0691, corpus_replan, 691);
corpus!(corpus_replan_0692, corpus_replan, 692);
corpus!(corpus_replan_0693, corpus_replan, 693);
corpus!(corpus_replan_0694, corpus_replan, 694);
corpus!(corpus_replan_0695, corpus_replan, 695);
corpus!(corpus_replan_0696, corpus_replan, 696);
corpus!(corpus_replan_0697, corpus_replan, 697);
corpus!(corpus_replan_0698, corpus_replan, 698);
corpus!(corpus_replan_0699, corpus_replan, 699);
corpus!(corpus_replan_0700, corpus_replan, 700);
corpus!(corpus_replan_0701, corpus_replan, 701);
corpus!(corpus_replan_0702, corpus_replan, 702);
corpus!(corpus_replan_0703, corpus_replan, 703);
corpus!(corpus_replan_0704, corpus_replan, 704);
corpus!(corpus_replan_0705, corpus_replan, 705);
corpus!(corpus_replan_0706, corpus_replan, 706);
corpus!(corpus_replan_0707, corpus_replan, 707);
corpus!(corpus_replan_0708, corpus_replan, 708);
corpus!(corpus_replan_0709, corpus_replan, 709);
corpus!(corpus_replan_0710, corpus_replan, 710);
corpus!(corpus_replan_0711, corpus_replan, 711);
corpus!(corpus_replan_0712, corpus_replan, 712);
corpus!(corpus_replan_0713, corpus_replan, 713);
corpus!(corpus_replan_0714, corpus_replan, 714);
corpus!(corpus_replan_0715, corpus_replan, 715);
corpus!(corpus_replan_0716, corpus_replan, 716);
corpus!(corpus_replan_0717, corpus_replan, 717);
corpus!(corpus_replan_0718, corpus_replan, 718);
corpus!(corpus_replan_0719, corpus_replan, 719);
corpus!(corpus_replan_0720, corpus_replan, 720);
corpus!(corpus_replan_0721, corpus_replan, 721);
corpus!(corpus_replan_0722, corpus_replan, 722);
corpus!(corpus_replan_0723, corpus_replan, 723);
corpus!(corpus_replan_0724, corpus_replan, 724);
corpus!(corpus_replan_0725, corpus_replan, 725);
corpus!(corpus_replan_0726, corpus_replan, 726);
corpus!(corpus_replan_0727, corpus_replan, 727);
corpus!(corpus_replan_0728, corpus_replan, 728);
corpus!(corpus_replan_0729, corpus_replan, 729);
corpus!(corpus_replan_0730, corpus_replan, 730);
corpus!(corpus_replan_0731, corpus_replan, 731);
corpus!(corpus_replan_0732, corpus_replan, 732);
corpus!(corpus_replan_0733, corpus_replan, 733);
corpus!(corpus_replan_0734, corpus_replan, 734);
corpus!(corpus_replan_0735, corpus_replan, 735);
corpus!(corpus_replan_0736, corpus_replan, 736);
corpus!(corpus_replan_0737, corpus_replan, 737);
corpus!(corpus_replan_0738, corpus_replan, 738);
corpus!(corpus_replan_0739, corpus_replan, 739);
corpus!(corpus_replan_0740, corpus_replan, 740);
corpus!(corpus_replan_0741, corpus_replan, 741);
corpus!(corpus_replan_0742, corpus_replan, 742);
corpus!(corpus_replan_0743, corpus_replan, 743);
corpus!(corpus_replan_0744, corpus_replan, 744);
corpus!(corpus_replan_0745, corpus_replan, 745);
corpus!(corpus_replan_0746, corpus_replan, 746);
corpus!(corpus_replan_0747, corpus_replan, 747);
corpus!(corpus_replan_0748, corpus_replan, 748);
corpus!(corpus_replan_0749, corpus_replan, 749);
corpus!(corpus_replan_0750, corpus_replan, 750);
corpus!(corpus_replan_0751, corpus_replan, 751);
corpus!(corpus_replan_0752, corpus_replan, 752);
corpus!(corpus_replan_0753, corpus_replan, 753);
corpus!(corpus_replan_0754, corpus_replan, 754);
corpus!(corpus_replan_0755, corpus_replan, 755);
corpus!(corpus_replan_0756, corpus_replan, 756);
corpus!(corpus_replan_0757, corpus_replan, 757);
corpus!(corpus_replan_0758, corpus_replan, 758);
corpus!(corpus_replan_0759, corpus_replan, 759);
corpus!(corpus_replan_0760, corpus_replan, 760);
corpus!(corpus_replan_0761, corpus_replan, 761);
corpus!(corpus_replan_0762, corpus_replan, 762);
corpus!(corpus_replan_0763, corpus_replan, 763);
corpus!(corpus_replan_0764, corpus_replan, 764);
corpus!(corpus_replan_0765, corpus_replan, 765);
corpus!(corpus_replan_0766, corpus_replan, 766);
corpus!(corpus_replan_0767, corpus_replan, 767);
corpus!(corpus_replan_0768, corpus_replan, 768);
corpus!(corpus_replan_0769, corpus_replan, 769);
corpus!(corpus_replan_0770, corpus_replan, 770);
corpus!(corpus_replan_0771, corpus_replan, 771);
corpus!(corpus_replan_0772, corpus_replan, 772);
corpus!(corpus_replan_0773, corpus_replan, 773);
corpus!(corpus_replan_0774, corpus_replan, 774);
corpus!(corpus_replan_0775, corpus_replan, 775);
corpus!(corpus_replan_0776, corpus_replan, 776);
corpus!(corpus_replan_0777, corpus_replan, 777);
corpus!(corpus_replan_0778, corpus_replan, 778);
corpus!(corpus_replan_0779, corpus_replan, 779);
corpus!(corpus_replan_0780, corpus_replan, 780);
corpus!(corpus_replan_0781, corpus_replan, 781);
corpus!(corpus_replan_0782, corpus_replan, 782);
corpus!(corpus_replan_0783, corpus_replan, 783);
corpus!(corpus_replan_0784, corpus_replan, 784);
corpus!(corpus_replan_0785, corpus_replan, 785);
corpus!(corpus_replan_0786, corpus_replan, 786);
corpus!(corpus_replan_0787, corpus_replan, 787);
corpus!(corpus_replan_0788, corpus_replan, 788);
corpus!(corpus_replan_0789, corpus_replan, 789);
corpus!(corpus_replan_0790, corpus_replan, 790);
corpus!(corpus_replan_0791, corpus_replan, 791);
corpus!(corpus_replan_0792, corpus_replan, 792);
corpus!(corpus_replan_0793, corpus_replan, 793);
corpus!(corpus_replan_0794, corpus_replan, 794);
corpus!(corpus_replan_0795, corpus_replan, 795);
corpus!(corpus_replan_0796, corpus_replan, 796);
corpus!(corpus_replan_0797, corpus_replan, 797);
corpus!(corpus_replan_0798, corpus_replan, 798);
corpus!(corpus_replan_0799, corpus_replan, 799);
corpus!(corpus_replan_0800, corpus_replan, 800);
