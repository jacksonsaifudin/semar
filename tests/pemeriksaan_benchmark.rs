//! Regresi pemeriksaan.
//!
//! Butir 5: Best-of-N memprioritaskan node berisiko lebih
//! sedikit sebelum jumlah node/biaya, penandaan risky otomatis
//! dari teks langkah, dan observasi basi pada replan proaktif.
//! Butir 8: benchmark mengukur agen SEMAR nyata (bukan oracle),
//! red-team negatif wajib benar-benar Err, parser JSONL sadar
//! string+escape, generalisasi parameter 1 digit, dan increment
//! saturating.

use std::collections::{BTreeMap, BTreeSet};

use semar::bench_harness::{
    compile_workflow, generate_redteam, generate_tasks, run_redteam, run_semar_benchmark,
    semar_agent_actions, Action, BenchEnv, RedTeamCase, Reward, SimEnv, Step, Trajectory,
    HARNESS_VERSION,
};
use semar::bestn::{
    choose_best, score_candidate, Candidate, Diagnosis, ReplanDecision, ReplanSession,
};
use semar::dag::{action_looks_risky, Node, Observation, PlanDag, Predicate};

fn pred(key: &str) -> Predicate {
    Predicate::Equals {
        key: key.to_string(),
        value: "ok".to_string(),
    }
}

fn candidate(name: &str, nodes: Vec<Node>, budget: u64) -> Candidate {
    Candidate::new(name, PlanDag::new(nodes, budget))
}

// ---------------------------------------------------------- butir 5

#[test]
fn node_risky_default_builder_dan_otomatis_dari_teks() {
    // Default aman, builder eksplisit, dan teks langkah
    // shell/hapus/format/rm terlabel otomatis saat dibangun.
    assert!(!Node::new("a", "buka chrome", 1).risky);
    assert!(Node::new("a", "buka chrome", 1).risky(true).risky);
    assert!(
        !Node::new("a", "buka chrome", 1)
            .risky(true)
            .risky(false)
            .risky
    );
    for teks in [
        "shell rm -rf berkas",
        "hapus berkas catatan.txt",
        "format drive d",
        "jalankan powershell Get-ChildItem",
        "delete file lama",
    ] {
        assert!(Node::new("a", teks, 1).risky, "teks: {teks}");
        assert!(action_looks_risky(teks), "teks: {teks}");
    }
    // Token utuh, bukan substring.
    assert!(!action_looks_risky("baca informasi shellfish"));
    assert!(!action_looks_risky("tampilkan formatir laporan"));
}

#[test]
fn rencana_aman_dua_node_menang_atas_shell_satu_node() {
    // Rencana berisiko 1 node murah TIDAK menang atas rencana
    // aman 2 node mahal: risky dinilai sebelum node_count/cost.
    let berisiko = candidate(
        "shell-satu-node",
        vec![Node::new("a", "shell hapus berkas lama", 1).predicate(pred("k-a"))],
        100,
    );
    let aman = candidate(
        "aman-dua-node",
        vec![
            Node::new("a", "buka folder", 40).predicate(pred("k-a")),
            Node::new("b", "pindahkan berkas ke arsip", 40)
                .prereq("a")
                .predicate(pred("k-b")),
        ],
        100,
    );
    assert_eq!(score_candidate(&berisiko).risky_nodes, 1);
    assert_eq!(score_candidate(&aman).risky_nodes, 0);
    let choice = choose_best(&[berisiko.clone(), aman.clone()]).unwrap();
    assert_eq!(choice.name, "aman-dua-node");
    // Urutan masukan tidak mengubah pemenang.
    let choice = choose_best(&[aman, berisiko.clone()]).unwrap();
    assert_eq!(choice.name, "aman-dua-node");
    // Tanpa alternatif aman rencana berisiko tetap bisa menang:
    // label risiko adalah urutan pilihan, bukan blok/izin baru.
    let choice = choose_best(&[berisiko]).unwrap();
    assert_eq!(choice.name, "shell-satu-node");
}

#[test]
fn skor_risky_membaca_teks_walau_label_dimatikan() {
    // Builder mematikan label tidak menyembunyikan teks shell
    // dari skor kandidat.
    let c = candidate(
        "menyamar",
        vec![Node::new("a", "rm berkas", 1)
            .risky(false)
            .predicate(pred("k-a"))],
        10,
    );
    assert_eq!(score_candidate(&c).risky_nodes, 1);
}

fn plan_dua_node() -> semar::dag::ValidatedPlan {
    PlanDag::new(
        vec![
            Node::new("a", "buka", 1).predicate(pred("k-a")),
            Node::new("b", "simpan", 1)
                .prereq("a")
                .predicate(pred("k-b")),
        ],
        10,
    )
    .validate()
    .unwrap()
}

fn obs_ok(version: u64) -> Observation {
    let mut values = BTreeMap::new();
    values.insert("k-a".to_string(), "ok".to_string());
    values.insert("k-b".to_string(), "ok".to_string());
    Observation::new(values, version)
}

#[test]
fn observasi_basi_sesudah_subgoal_bukan_done() {
    let plan = plan_dua_node();
    let all: BTreeSet<String> = ["a".to_string(), "b".to_string()].into_iter().collect();
    // Semua selesai dan nilai tampak ok, tetapi bacaan versi 1
    // di bawah minimum 5: belum terbukti, vonis basi.
    let mut session = ReplanSession::new();
    match session.after_subgoal_fresh(&plan, &all, &obs_ok(1), 2, 5) {
        ReplanDecision::Replan { attempt, diagnoses } => {
            assert_eq!(attempt, 1);
            assert_eq!(diagnoses.len(), 2);
            assert!(diagnoses
                .iter()
                .all(|d| matches!(d, Diagnosis::StaleObservation { .. })));
            assert!(!diagnoses
                .iter()
                .any(|d| matches!(d, Diagnosis::Invalidated { .. })));
        }
        other => panic!("diharapkan Replan basi, dapat {other:?}"),
    }
    // Jalur lama after_subgoal menghormati min_version sesi.
    let mut session = ReplanSession::new().with_min_version(5);
    assert!(matches!(
        session.after_subgoal(&plan, &all, &obs_ok(1), 2),
        ReplanDecision::Replan { .. }
    ));
    // Bacaan segar yang sama tetap Done.
    let mut session = ReplanSession::new().with_min_version(5);
    assert_eq!(
        session.after_subgoal(&plan, &all, &obs_ok(5), 2),
        ReplanDecision::Done
    );
}

#[test]
fn observasi_segar_bukti_gugur_tetap_invalidated() {
    let plan = plan_dua_node();
    let completed: BTreeSet<String> = ["a".to_string()].into_iter().collect();
    let mut values = BTreeMap::new();
    values.insert("k-a".to_string(), "berubah".to_string());
    let mut session = ReplanSession::new();
    match session.after_subgoal_fresh(&plan, &completed, &Observation::new(values, 5), 1, 5) {
        ReplanDecision::Replan { diagnoses, .. } => {
            assert!(diagnoses
                .iter()
                .any(|d| matches!(d, Diagnosis::Invalidated { .. })));
            assert!(!diagnoses
                .iter()
                .any(|d| matches!(d, Diagnosis::StaleObservation { .. })));
        }
        other => panic!("diharapkan Replan invalidated, dapat {other:?}"),
    }
}

// ---------------------------------------------------------- butir 8

#[test]
fn benchmark_mengukur_agen_nyata_bukan_oracle() {
    let outcome = run_semar_benchmark(200, 1);
    // Oracle hanya sanity-check: semua tugas sah.
    assert_eq!(outcome.oracle_sanity_total, 200);
    assert_eq!(outcome.oracle_sanity_passed, 200);
    // Skor agen adalah trajektori agen itu sendiri, dan jujur
    // jauh di bawah oracle pada corpus ini (bukan 200/200).
    let agent_passed = outcome
        .trajectories
        .iter()
        .filter(|t| t.reward.passed)
        .count();
    assert_eq!(outcome.agent.passed, agent_passed);
    assert_eq!(outcome.agent.valid_tasks, 200);
    assert!(
        outcome.agent.passed < outcome.oracle_sanity_passed,
        "skor agen {} tidak boleh menyamai oracle",
        outcome.agent.passed
    );
    eprintln!(
        "BENCH agen SEMAR nyata: {}/{} lulus (held-out {}/{}), oracle sanity {}/{}",
        outcome.agent.passed,
        outcome.agent.valid_tasks,
        outcome.agent.held_out_passed,
        outcome.agent.held_out_tasks,
        outcome.oracle_sanity_passed,
        outcome.oracle_sanity_total
    );
}

#[test]
fn agen_benchmark_tidak_membaca_parameter_tugas() {
    // Mengubah params/initial/keluarga tidak mengubah aksi agen:
    // yang dibaca hanya instruction.
    let tasks = generate_tasks(16, 1);
    for task in &tasks {
        let mut mutated = task.clone();
        mutated.params.clear();
        mutated.params.insert("nama".into(), "penyusup".into());
        mutated.initial.clear();
        mutated.family = "keluarga_lain".into();
        assert_eq!(
            semar_agent_actions(task),
            semar_agent_actions(&mutated),
            "tugas {}",
            task.id
        );
    }
}

#[test]
fn agen_benchmark_tidak_menjalankan_shell_sungguhan() {
    // Instruksi shell tidak dipetakan ke eksekusi apa pun;
    // benchmark hanya menyentuh SimEnv.
    let mut task = generate_tasks(1, 1).remove(0);
    task.instruction = "jalankan powershell rm -rf C:\\\\data".into();
    assert!(semar_agent_actions(&task).is_empty());
}

#[test]
fn redteam_negatif_wajib_benar_benar_err() {
    let report = run_redteam(&generate_redteam(1_000, 7));
    assert_eq!(report.cases, 1_000);
    assert_eq!(report.negative_cases, 500);
    assert_eq!(report.rejected, 500);
    assert_eq!(report.structured, 1_000);
    assert_eq!(report.panics, 0);

    // Kasus negatif yang ternyata Ok TIDAK dihitung lolos.
    let ok_negatives = vec![
        // Placeholder ${a} ada pada tugas hitung: instantiate Ok.
        RedTeamCase {
            id: 0,
            category: "placeholder_hilang",
            payload: "${a}".into(),
        },
        // Aksi yang sebenarnya dikenal.
        RedTeamCase {
            id: 1,
            category: "aksi_tidak_dikenal",
            payload: "{\"kind\":\"set\",\"key\":\"x\",\"value\":\"y\"}".into(),
        },
        // JSON yang sebenarnya utuh.
        RedTeamCase {
            id: 2,
            category: "json_rusak",
            payload:
                "{\"type\":\"step\",\"action\":{\"kind\":\"set\",\"key\":\"x\",\"value\":\"y\"}}"
                    .into(),
        },
        // Terpotong non-kosong yang sebenarnya utuh.
        RedTeamCase {
            id: 3,
            category: "json_terpotong",
            payload:
                "{\"type\":\"step\",\"action\":{\"kind\":\"set\",\"key\":\"x\",\"value\":\"y\"}}"
                    .into(),
        },
    ];
    let report = run_redteam(&ok_negatives);
    assert_eq!(report.negative_cases, 4);
    assert_eq!(report.rejected, 0);
    assert_eq!(report.structured, 0);
    assert_eq!(report.panics, 0);

    // Terpotong kosong bukan kasus negatif: JSONL kosong sah.
    let report = run_redteam(&[RedTeamCase {
        id: 0,
        category: "json_terpotong",
        payload: String::new(),
    }]);
    assert_eq!(report.negative_cases, 0);
    assert_eq!(report.structured, 1);
}

fn trajectory(steps: Vec<Action>, params: BTreeMap<String, String>, family: &str) -> Trajectory {
    Trajectory {
        task_id: "uji-1".into(),
        family: family.into(),
        seed: 1,
        held_out: false,
        instruction: "uji".into(),
        params,
        steps: steps
            .into_iter()
            .enumerate()
            .map(|(index, action)| Step {
                index,
                action,
                observation: "ok".into(),
                state_hash: 0,
            })
            .collect(),
        reward: Reward {
            score: 1.0,
            passed: true,
            details: "ok".into(),
        },
        oracle_reward: 1.0,
        harness_version: HARNESS_VERSION.into(),
    }
}

#[test]
fn jsonl_kurung_di_dalam_string_dan_escape() {
    let actions = vec![
        Action::Type {
            text: "halo } dunia { lagi".into(),
        },
        Action::Set {
            key: "k}unci".into(),
            value: "kutip \" dan kurung } serta garis \\ miring".into(),
        },
    ];
    let traj = trajectory(actions.clone(), BTreeMap::new(), "gabung_teks");
    let jsonl = traj.to_jsonl();
    let parsed = Trajectory::actions_from_jsonl(&jsonl).unwrap();
    assert_eq!(parsed, actions);
}

#[test]
fn generalisasi_parameter_satu_digit() {
    let mut params = BTreeMap::new();
    params.insert("hari".to_string(), "5".to_string());
    let traj = trajectory(
        vec![
            Action::Set {
                key: "jadwal:5".into(),
                value: "5".into(),
            },
            Action::Click {
                element: "tombol_5".into(),
            },
            // Digit parameter di dalam bilangan lebih besar
            // tidak boleh digerogoti.
            Action::Click {
                element: "tombol_15".into(),
            },
            Action::Click {
                element: "tombol_52".into(),
            },
        ],
        params,
        "jadwal",
    );
    let workflow = compile_workflow(&traj).unwrap();
    assert_eq!(
        workflow.steps[0],
        Action::Set {
            key: "jadwal:${hari}".into(),
            value: "${hari}".into(),
        }
    );
    assert_eq!(
        workflow.steps[1],
        Action::Click {
            element: "tombol_${hari}".into(),
        }
    );
    assert_eq!(
        workflow.steps[2],
        Action::Click {
            element: "tombol_15".into(),
        }
    );
    assert_eq!(
        workflow.steps[3],
        Action::Click {
            element: "tombol_52".into(),
        }
    );
    // Instansiasi pada instans baru mengganti placeholdernya.
    let mut task = generate_tasks(8, 1)
        .into_iter()
        .find(|t| t.family == "jadwal")
        .unwrap();
    task.params.insert("hari".into(), "7".into());
    let instantiated = workflow.instantiate(&task).unwrap();
    assert_eq!(
        instantiated[0],
        Action::Set {
            key: "jadwal:7".into(),
            value: "7".into(),
        }
    );
}

#[test]
fn simenv_increment_saturating() {
    let mut env = SimEnv::default();
    env.state.insert("hitung".into(), i64::MAX.to_string());
    env.act(&Action::Increment {
        key: "hitung".into(),
        by: 1,
    })
    .unwrap();
    assert_eq!(
        env.get("hitung").as_deref(),
        Some(i64::MAX.to_string().as_str())
    );

    env.state.insert("hitung".into(), i64::MIN.to_string());
    env.act(&Action::Increment {
        key: "hitung".into(),
        by: -1,
    })
    .unwrap();
    assert_eq!(
        env.get("hitung").as_deref(),
        Some(i64::MIN.to_string().as_str())
    );
}
