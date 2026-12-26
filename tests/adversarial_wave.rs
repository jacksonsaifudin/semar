//! Corpus regresi adversarial gelombang besar: tiap tes adalah PoC
//! cacat yang terbukti gagal sebelum perbaikan, lalu jadi penjaga.

use std::collections::BTreeMap;

use semar::bestn::{state_fingerprint, EventSignature, LoopDetector};
use semar::cropzoom::{tiles, CropStep, CropTrace, Point, Region, Size};
use semar::dag::{Node, PlanDag, Predicate};
use semar::ground_router::{
    decide, merge_candidates, Candidate, CandidateRect, GroundRoute, RouteEvidence, RouterDecision,
};
use semar::interrupt::{
    Frame, FrameKind, FramePipeline, PushOutcome, WakeCandidate, WakeContext, WakeGate, WakeVerdict,
};
use semar::learn::LearnStore;
use semar::mcp::{
    AgentCard, FlowRunner, Json, McpClient, MemoryTransport, ToolCall, ToolDescriptor, ToolFlow,
};
use semar::proactive::{Level, ProactiveEngine, QuietHours, Trigger};
use semar::semantic::{MemoryOp, SemanticStore, Tier};

#[test]
fn cropzoom_degenerate_tidak_panik() {
    // Region/Size berfield pub: konstruksi degenerat tidak boleh panik.
    let r = Region {
        x: 5,
        y: 5,
        w: 10,
        h: 10,
    };
    let _ = r.shifted_inside(Region {
        x: 0,
        y: 0,
        w: 0,
        h: 0,
    });
    let mut trace = CropTrace::new();
    assert!(trace.push(CropStep {
        crop: Region {
            x: 0,
            y: 0,
            w: 100,
            h: 100
        },
        zoomed: Size { w: 0, h: 0 },
    }));
    let _ = trace.map_point_back(Point { x: 1, y: 1 });
    let _ = trace.map_point_forward(Point { x: 1, y: 1 });
    let _ = tiles(Size {
        w: u32::MAX,
        h: u32::MAX,
    });
    let c = Region {
        x: 0,
        y: 0,
        w: u32::MAX,
        h: 4,
    }
    .center();
    assert!(c.x > 0, "center overflow: {c:?}");
}

#[test]
fn router_duplikat_tidak_menggelembungkan_skor() {
    let rect = CandidateRect {
        x: 0,
        y: 0,
        w: 50,
        h: 50,
    };
    let mut input = vec![Candidate {
        route: GroundRoute::Structural,
        semantic: 7,
        score_milli: 700,
        rect,
    }];
    for _ in 0..10 {
        input.push(Candidate {
            route: GroundRoute::VisualCropZoom,
            semantic: 7,
            score_milli: 700,
            rect,
        });
    }
    let mut out = [None; 16];
    let (len, _) = merge_candidates(&input, &mut out);
    assert_eq!(len, 1);
    assert!(
        out[0].unwrap().score_milli <= 740,
        "bonus berulang: {:?}",
        out[0]
    );
}

#[test]
fn router_bukti_tidak_tersedia_tidak_menggelembungkan_best() {
    let plan = semar::ground_router::plan_routes(Default::default());
    let ev = vec![
        RouteEvidence {
            route: GroundRoute::Structural,
            available: false,
            best_raw_milli: 1000,
            second_raw_milli: 0,
            candidate_count: 0,
        },
        RouteEvidence {
            route: GroundRoute::TextOcr,
            available: true,
            best_raw_milli: 100,
            second_raw_milli: 0,
            candidate_count: 1,
        },
        RouteEvidence {
            route: GroundRoute::VisualCropZoom,
            available: true,
            best_raw_milli: 100,
            second_raw_milli: 0,
            candidate_count: 1,
        },
    ];
    match decide(&plan, &ev) {
        RouterDecision::Ask { best_milli, .. } => assert!(best_milli <= 100, "best={best_milli}"),
        other => panic!("{other:?}"),
    }
}

#[test]
fn dag_predikat_vakum_dan_kontradiksi_ditolak() {
    let vakum = PlanDag::new(
        vec![
            Node::new("a", "aksi", 1).predicate(Predicate::TextContains {
                key: "k".into(),
                needle: String::new(),
            }),
        ],
        10,
    );
    assert!(vakum.validate().is_err(), "needle kosong selalu benar");
    let kontra = PlanDag::new(
        vec![Node::new("a", "aksi", 1).predicates([
            Predicate::Equals {
                key: "k".into(),
                value: "1".into(),
            },
            Predicate::Equals {
                key: "k".into(),
                value: "2".into(),
            },
        ])],
        10,
    );
    assert!(kontra.validate().is_err(), "equals kontradiktif");
    let kontra2 = PlanDag::new(
        vec![Node::new("a", "aksi", 1).predicates([
            Predicate::Exists { key: "k".into() },
            Predicate::Absent { key: "k".into() },
        ])],
        10,
    );
    assert!(kontra2.validate().is_err());
}

#[test]
fn dag_kunci_kanonik_tidak_ambigu() {
    let p1 = PlanDag::new(
        vec![Node::new("a|b", "c", 1).predicate(Predicate::Exists { key: "k".into() })],
        10,
    );
    let p2 = PlanDag::new(
        vec![Node::new("a", "b|c", 1).predicate(Predicate::Exists { key: "k".into() })],
        10,
    );
    assert_ne!(p1.canonical_key(), p2.canonical_key());
    let q1 = Predicate::Equals {
        key: "a=b".into(),
        value: "c".into(),
    };
    let q2 = Predicate::Equals {
        key: "a".into(),
        value: "b=c".into(),
    };
    assert_ne!(q1.canonical(), q2.canonical());
}

#[test]
fn bestn_fingerprint_tidak_ambigu_dan_jendela_terbatas() {
    let mut m1 = BTreeMap::new();
    m1.insert("a=b".to_string(), "c".to_string());
    let mut m2 = BTreeMap::new();
    m2.insert("a".to_string(), "b=c".to_string());
    assert_ne!(state_fingerprint(&m1), state_fingerprint(&m2));
    let mut d = LoopDetector::new(usize::MAX, 3);
    for i in 0..5000u64 {
        d.record(EventSignature::new(format!("a{i}"), "t", "gagal", i), false);
    }
    assert!(d.history_len() <= 1024, "riwayat {}", d.history_len());
}

#[test]
fn rahasia_jwt_token_pin_terdeteksi() {
    assert!(semar::learn::contains_secret("token abcdefghij"));
    assert!(semar::learn::contains_secret("pin 123456"));
    assert!(semar::learn::contains_secret("kata-sandi: hunter2x"));
    let jwt = concat!(
        "eyJhbGciOiJIUzI1NiJ9",
        ".",
        "eyJzdWIiOiIxMjM0NTY3ODkwIn0",
        ".",
        "signaturepart123"
    );
    assert!(semar::semantic::contains_secret(jwt), "JWT lolos");
}

#[test]
fn semantic_negasi_dan_core_tidak_relevan() {
    let mut s = SemanticStore::new();
    s.upsert("Bos suka kopi pagi", Tier::Recall, 100).unwrap();
    let (op, _) = s
        .upsert("Bos tidak suka kopi pagi", Tier::Recall, 200)
        .unwrap();
    assert_ne!(op, MemoryOp::Noop, "negasi ditelan stopword");
    let mut s2 = SemanticStore::new();
    s2.upsert("jadwal rapat proyek alpha besok", Tier::Core, 100)
        .unwrap();
    let hits = s2.search("resep rendang sapi", 5, 200);
    assert!(hits.is_empty(), "core tak relevan ikut: {hits:?}");
}

#[test]
fn semantic_as_of_tidak_melihat_update_masa_depan() {
    let mut s = SemanticStore::new();
    s.upsert("Budi Santoso tinggal di Semarang", Tier::Recall, 100)
        .unwrap();
    let (op, _) = s
        .upsert(
            "Budi Santoso tinggal di Yogyakarta sekarang",
            Tier::Recall,
            10_000,
        )
        .unwrap();
    assert_eq!(op, MemoryOp::Update);
    let hits = s.search("Yogyakarta", 5, 500);
    assert!(
        hits.iter().all(|h| !h.text.contains("Yogyakarta")),
        "bocor waktu: {hits:?}"
    );
}

#[test]
fn learn_skill_diturunkan_sesudah_gagal_terverifikasi() {
    let mut s = LearnStore::new();
    for i in 0..3 {
        s.record_skill_attempt("rapikan", &["buka folder"], true, true, i)
            .unwrap();
    }
    assert!(s.usable_skill("rapikan").is_some());
    for i in 0..10 {
        s.record_skill_attempt("rapikan", &["buka folder"], false, true, 10 + i)
            .unwrap();
    }
    assert!(
        s.usable_skill("rapikan").is_none(),
        "skill rusak tetap terpromosi"
    );
}

#[test]
fn interrupt_antrean_terbatas_dan_kandidat_palsu_ditolak() {
    let mut p = FramePipeline::new();
    let gen = p.generation_id();
    let mut accepted = 0;
    for seq in 0..100_000u64 {
        if p.push(Frame::new(gen, seq, FrameKind::Audio, "x", seq)) == PushOutcome::Accepted {
            accepted += 1;
        }
    }
    assert!(accepted <= 4096, "antrean tak terbatas: {accepted}");
    assert!(p.pending_len() <= 4096);
    let forged = WakeCandidate {
        stage1_score: f32::INFINITY,
        matched_form: "bukan-semar".into(),
        rest: "buka chrome".into(),
        position: 0,
    };
    let verdict = WakeGate::new().stage2(
        &forged,
        WakeContext {
            acoustic: 1.0,
            speaker_match: None,
        },
    );
    assert!(
        !matches!(verdict, WakeVerdict::Confirmed { .. }),
        "{verdict:?}"
    );
}

fn trigger(score: f32) -> Trigger {
    Trigger {
        id: "t1".into(),
        category: "baterai".into(),
        title: "Baterai".into(),
        detail: "rendah".into(),
        urgency: score,
        confidence: 1.0,
        benefit: 1.0,
        cost: 0.0,
        suggested_action: None,
    }
}

#[test]
fn proactive_turun_tingkat_saat_skor_turun() {
    let mut e = ProactiveEngine::new(QuietHours::none());
    let d1 = e.evaluate(&trigger(1.0), 0, 720);
    assert_eq!(d1.level, Level::Card);
    let d2 = e.evaluate(&trigger(1.0), 6 * 60_000, 720);
    assert_eq!(d2.level, Level::Voice);
    // Skor anjlok ke badge: tidak boleh tetap suara selamanya.
    let d3 = e.evaluate(&trigger(0.15), 12 * 60_000, 720);
    assert!(d3.level <= Level::Badge, "tetap {:?}", d3.level);
}

#[test]
fn mcp_flow_overflow_dan_verify_kosong_dan_idempotency_beda() {
    // verify_expect kosong tidak boleh jadi bukti verified.
    let mut runner = FlowRunner::new(["obs".into(), "act".into(), "ver".into()], 100);
    let desc = ToolDescriptor {
        name: "act".into(),
        description: "d".into(),
        input_schema: Json::obj(vec![]),
    };
    runner.pins.observe(&desc);
    let flow = ToolFlow {
        observe: ToolCall::read("obs", Json::obj(vec![])),
        find: None,
        act: ToolCall::act("act", Json::obj(vec![]), 1),
        verify: ToolCall::read("ver", Json::obj(vec![])),
        verify_expect: String::new(),
        idempotency_key: "k1".into(),
    };
    let mut client = McpClient::new(MemoryTransport::new(|line: &str| {
        let req = Json::parse(line).unwrap();
        let id = req.get("id").unwrap().clone();
        Ok(Json::obj(vec![
            ("jsonrpc", Json::Str("2.0".into())),
            ("id", id),
            (
                "result",
                Json::obj(vec![
                    (
                        "content",
                        Json::Arr(vec![Json::obj(vec![
                            ("type", Json::Str("text".into())),
                            ("text", Json::Str("apa saja".into())),
                        ])]),
                    ),
                    ("isError", Json::Bool(false)),
                ]),
            ),
        ])
        .to_string_compact())
    }));
    let report = runner.run(&mut client, &flow, &desc);
    assert!(
        report.is_err() || !report.unwrap().verified,
        "verify kosong = verified palsu"
    );

    // Overflow biaya tidak boleh membungkus budget.
    let mut runner2 = FlowRunner::new(["obs".into(), "act".into(), "ver".into()], 100);
    runner2.pins.observe(&desc);
    let mut flow2 = flow.clone();
    flow2.verify_expect = "apa".into();
    flow2.idempotency_key = "k2".into();
    flow2.observe.cost = u64::MAX;
    flow2.act.cost = 2;
    let mut client2 = McpClient::new(MemoryTransport::new(|_: &str| {
        panic!("tidak boleh sampai transport");
    }));
    assert!(runner2.run(&mut client2, &flow2, &desc).is_err());
}

#[test]
fn mcp_json_kunci_dobel_dan_angka_inf_ditolak() {
    assert!(Json::parse("{\"a\":1,\"a\":2}").is_err());
    assert!(Json::parse("1e999").is_err());
}

#[test]
fn a2a_url_loopback_palsu_ditolak() {
    for url in [
        "http://127.0.0.1.evil.example/x",
        "http://localhost.evil.example/x",
        "http://127.0.0.1@evil.example/x",
        "https://user:pass@evil.example/x",
    ] {
        let card = AgentCard {
            name: "agen".into(),
            description: String::new(),
            url: url.into(),
            version: "1".into(),
            skills: vec![],
        };
        assert!(card.validate().is_err(), "{url} lolos");
    }
    let ok = AgentCard {
        name: "agen".into(),
        description: String::new(),
        url: "http://127.0.0.1:8791/a2a".into(),
        version: "1".into(),
        skills: vec![],
    };
    assert!(ok.validate().is_ok());
}

#[test]
fn panggilan_muse_ai_dikenali() {
    assert_eq!(
        semar::wake::WakeWord::split_wake("Muse AI, buka chrome").as_deref(),
        Some("buka chrome")
    );
    assert_eq!(
        semar::wake::WakeWord::split_wake("hei Muse buka chrome").as_deref(),
        Some("buka chrome")
    );
}

#[test]
fn wave_terhubung_panel_diagnosis_saran_interrupt() {
    let mut wave = semar::wave::WaveState::new();
    wave.mirror_memory("alamat kantor", "Semarang", 100);
    wave.record_memory_correction("alamat kantor", "Semarang", "Jakarta", 200);
    let summary = wave.panel_summary();
    assert!(summary.contains("semantik 1 entri"), "{summary}");
    assert!(
        summary.contains("MCP/A2A: allowlist belum dikonfigurasi"),
        "{summary}"
    );
    assert!(
        !summary.contains("Jakarta"),
        "isi memori bocor ke panel: {summary}"
    );

    let diagnosis = wave.diagnose_plan(&[
        ("langkah 1 SEPELE".to_string(), true),
        ("langkah 2 BERISIKO".to_string(), false),
    ]);
    assert!(diagnosis.contains("1 terverifikasi"), "{diagnosis}");
    assert!(diagnosis.contains("1 false-success"), "{diagnosis}");

    let suggestion = wave.reminder_suggestion("rapat", 300, 1_000_000, 720);
    assert!(suggestion.is_some(), "saran pengingat dekat");
    assert!(wave
        .reminder_suggestion("rapat", 86_400, 2_000_000, 720)
        .is_none());

    let decision = wave.interrupt_decision(
        Some("saya membacakan laporan panjang untuk Bos"),
        "berhenti",
        0.9,
        5_000,
    );
    assert!(decision.starts_with("selaan_sungguhan"), "{decision}");

    let grounding = wave.note_grounding(&[950, 400], true);
    assert!(grounding.contains("struktural"), "{grounding}");
    assert!(grounding.contains("crop-zoom"), "{grounding}");
}
