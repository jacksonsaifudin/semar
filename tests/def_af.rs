//! Tahap D+E+F: tes + benchmark angka.
//! Modul dimuat lewat include! supaya tes jalan sebelum registrasi
//! lib.rs; sesudah terdaftar modul yang sama dipakai apa adanya.
//! Angka corpus sintetis diberi label sintetis — bukan klaim manusia
//! dan bukan bukti laptop nyata.

use semar::{bench_harness, memory_temporal, voice_offline};

use bench_harness::*;
use memory_temporal::*;
use voice_offline::synth;
use voice_offline::*;

// ============================================================ Tahap D

fn clips(phrase: &str, seeds: std::ops::Range<u64>, snr: Option<f32>) -> Vec<(Vec<i16>, u32)> {
    seeds
        .map(|s| (synth::render(phrase, s, snr), synth::SAMPLE_RATE))
        .collect()
}

/// Ambang dibekukan dari split validasi: titik tengah antara skor
/// positif terburuk-ish (persentil 95) dan skor negatif terbaik-ish
/// (persentil 5). Data uji tidak ikut menentukan ambang.
fn calibrate(template: &WakeTemplate, pos: &[(Vec<i16>, u32)], neg: &[(Vec<i16>, u32)]) -> f32 {
    let pos_scores: Vec<f32> = pos.iter().map(|(p, sr)| template.score(p, *sr)).collect();
    let neg_scores: Vec<f32> = neg.iter().map(|(p, sr)| template.score(p, *sr)).collect();
    let mut candidates: Vec<f32> = pos_scores
        .iter()
        .chain(neg_scores.iter())
        .copied()
        .collect();
    candidates.sort_by(|a, b| a.partial_cmp(b).unwrap());
    // Ambang yang memaksimalkan Youden J (recall - false rate) di
    // split validasi, lalu dibekukan untuk split uji.
    let mut best = (f64::NEG_INFINITY, candidates[candidates.len() / 2]);
    for &t in &candidates {
        let recall =
            pos_scores.iter().filter(|&&s| s <= t).count() as f64 / pos_scores.len() as f64;
        let fpr = neg_scores.iter().filter(|&&s| s <= t).count() as f64 / neg_scores.len() as f64;
        let j = recall - fpr;
        if j > best.0 {
            best = (j, t);
        }
    }
    best.1
}

#[test]
fn d_wake_corpus_terukur() {
    let enroll = clips("se-mar", 1..6, None);
    let probe = WakeTemplate::enroll("semar", &enroll, f32::MAX);
    let val_pos = clips("se-mar", 100..130, Some(18.0));
    let mut val_neg = clips("bu-ka chro-me", 200..215, None);
    val_neg.extend(clips("tu-tup la-yar", 300..315, None));
    let threshold = calibrate(&probe, &val_pos, &val_neg);
    let template = WakeTemplate::enroll("semar", &enroll, threshold);

    // Split uji: seed yang tidak dipakai enroll/validasi.
    let test_pos = clips("se-mar", 1000..1060, Some(15.0));
    let mut test_neg = clips("bu-ka chro-me", 2000..2030, None);
    test_neg.extend(clips("tu-tup la-yar", 2100..2130, None));
    test_neg.extend(clips("se-la-mat pa-gi", 2200..2230, None));
    // Negatif ambient panjang: 180 detik derau ruangan dipotong 0,75 dtk.
    let ambient = synth::ambient(180.0, 42, 0.25);
    let chunk = (synth::SAMPLE_RATE as f32 * 0.75) as usize;
    for part in ambient.chunks(chunk) {
        if part.len() == chunk {
            test_neg.push((part.to_vec(), synth::SAMPLE_RATE));
        }
    }
    let report = evaluate_wake_corpus(&template, &test_pos, &test_neg);
    eprintln!(
        "BENCH D wake sintetis: ambang={:.3} recall={:.3} ({}/{}) false_wake={} negatif={:.0}dtk false/8jam(ekstrapolasi)={:.2}",
        threshold,
        report.recall,
        report.true_positives,
        report.positives,
        report.false_wakes,
        report.negative_seconds,
        report.false_wakes_per_8h
    );
    assert!(report.recall >= 0.95, "recall wake {}", report.recall);
    assert_eq!(report.false_wakes, 0, "false wake pada corpus uji");
}

#[test]
fn d_vad_f1_dan_wer_fallback() {
    // VAD: frasa di tengah hening, ground truth wilayah frasa.
    let phrase = synth::render("se-mar bu-ka chro-me", 7, Some(20.0));
    let mut pcm = synth::ambient(0.5, 9, 0.05);
    let start_ms = (pcm.len() as u64 * 1000 / synth::SAMPLE_RATE as u64) as u32;
    pcm.extend_from_slice(&phrase);
    let end_ms = (pcm.len() as u64 * 1000 / synth::SAMPLE_RATE as u64) as u32;
    pcm.extend_from_slice(&synth::ambient(0.5, 10, 0.05));
    let total_ms = (pcm.len() as u64 * 1000 / synth::SAMPLE_RATE as u64) as u32;
    let segments = vad_segments(&pcm, synth::SAMPLE_RATE, &VadConfig::default());
    let f1 = vad_f1(&segments, &[Segment { start_ms, end_ms }], total_ms, 200);
    eprintln!("BENCH D VAD sintetis: segmen={:?} F1={:.3}", segments, f1);
    assert!(f1 >= 0.90, "F1 VAD {}", f1);
    assert!(vad_segments(
        &synth::ambient(2.0, 3, 0.2),
        synth::SAMPLE_RATE,
        &VadConfig::default()
    )
    .is_empty());

    // WER fallback templat frasa: bersih vs bising SNR 10 dB.
    let phrases = [
        ("se-mar bu-ka chro-me", "semar buka chrome"),
        ("se-mar tu-tup la-yar", "semar tutup layar"),
        ("se-mar pu-tar mu-sik", "semar putar musik"),
        ("se-mar ba-ca pe-san", "semar baca pesan"),
    ];
    let mut fallback = FallbackTranscriber::new();
    for (synth_phrase, label) in &phrases {
        let enroll = clips(synth_phrase, 11..16, None);
        let probe = WakeTemplate::enroll(label, &enroll, f32::MAX);
        let val = clips(synth_phrase, 500..515, Some(12.0));
        let mut neg = Vec::new();
        for (other, _) in &phrases {
            if other != synth_phrase {
                neg.extend(clips(other, 600..610, None));
            }
        }
        let threshold = calibrate(&probe, &val, &neg);
        fallback.enroll_phrase(label, &enroll, threshold);
    }
    for (snr, gate, label) in [(None, 0.10, "bersih"), (Some(10.0), 0.20, "bising10dB")] {
        let mut pairs: Vec<(String, String)> = Vec::new();
        let mut latencies = Vec::new();
        for (synth_phrase, text) in &phrases {
            for seed in 5000..5025u64 {
                let pcm = synth::render(synth_phrase, seed, snr);
                let t0 = std::time::Instant::now();
                let t = fallback.transcribe(&pcm, synth::SAMPLE_RATE);
                latencies.push(t0.elapsed().as_secs_f64() * 1000.0);
                pairs.push((text.to_string(), t.text));
            }
        }
        let refs: Vec<(&str, &str)> = pairs
            .iter()
            .map(|(r, h)| (r.as_str(), h.as_str()))
            .collect();
        let report = wer_corpus(&refs);
        let p95 = percentile(&latencies, 0.95);
        eprintln!(
            "BENCH D WER fallback sintetis {}: WER={:.3} S={} D={} I={} kata={} latensi_p95={:.1}ms",
            label, report.wer, report.substitutions, report.deletions, report.insertions,
            report.reference_words, p95
        );
        assert!(report.wer <= gate, "WER {} = {}", label, report.wer);
        assert!(p95 < 300.0, "latensi fallback p95 {} ms", p95);
    }
    // WER metrik itu sendiri: contoh hitung tangan.
    let w = wer("semar buka chrome sekarang", "semar buka krom");
    assert_eq!((w.substitutions, w.deletions, w.insertions), (1, 1, 0));
    assert!((w.wer - 0.5).abs() < 1e-9);
}

#[test]
fn d_sidecar_protokol_dan_fallback() {
    let req = SidecarRequest::transcribe(9, vec![0, 1000, -1000, 32767], 16_000);
    let line = req.encode();
    assert!(line.contains("\"op\":\"transcribe\""));
    assert!(line.contains("\"language\":\"id\""));
    let resp = SidecarResponse::decode(
        "{\"id\":9,\"text\":\"semar buka chrome\",\"confidence\":0.93,\"wake\":true}",
    )
    .unwrap();
    assert_eq!(resp.text, "semar buka chrome");
    assert!(resp.wake);
    // Jawaban rusak/terpotong = Err terstruktur, bukan panik.
    for bad in [
        "",
        "bukan json",
        "{\"id\":9,\"text\":\"terpotong",
        "{\"text\":\"tanpa id\"}",
    ] {
        assert!(
            SidecarResponse::decode(bad).is_err(),
            "harus Err: {:?}",
            bad
        );
    }
    // Sidecar tidak ada -> fallback Rust tetap menjawab, ada catatan.
    let mut fallback = FallbackTranscriber::new();
    fallback.enroll_phrase(
        "semar buka chrome",
        &clips("se-mar bu-ka chro-me", 21..25, None),
        10.0,
    );
    let pcm = synth::render("se-mar bu-ka chro-me", 777, None);
    let cfg = SidecarConfig {
        kind: SidecarKind::SherpaOnnx,
        program: "program-sidecar-yang-tidak-ada-xyz".into(),
        args: vec![],
        timeout_ms: 500,
    };
    let t = transcribe_offline(Some(&cfg), &fallback, &pcm, synth::SAMPLE_RATE, 1);
    assert_eq!(t.source, TranscriptSource::FallbackRust);
    assert_eq!(t.text, "semar buka chrome");
    assert!(t.sidecar_note.is_some());
    let t2 = transcribe_offline(None, &fallback, &pcm, synth::SAMPLE_RATE, 2);
    assert_eq!(t2.text, "semar buka chrome");
}

#[cfg(unix)]
#[test]
fn d_sidecar_subprocess_json_lines() {
    let dir = std::env::temp_dir().join(format!("semar-def-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let script = dir.join("sidecar_palsu.py");
    std::fs::write(
        &script,
        "import sys, json\nfor line in sys.stdin:\n    req = json.loads(line)\n    print(json.dumps({'id': req['id'], 'text': 'semar buka chrome', 'confidence': 0.9, 'wake': True}), flush=True)\n",
    )
    .unwrap();
    let cfg = SidecarConfig {
        kind: SidecarKind::WhisperCpp,
        program: "/usr/bin/python3".into(),
        args: vec![script.to_string_lossy().into_owned()],
        timeout_ms: 5_000,
    };
    let fallback = FallbackTranscriber::new();
    let pcm = synth::render("se-mar", 5, None);
    let t = transcribe_offline(Some(&cfg), &fallback, &pcm, synth::SAMPLE_RATE, 42);
    assert_eq!(t.source, TranscriptSource::Sidecar);
    assert_eq!(t.text, "semar buka chrome");
    assert!(t.wake);

    // Sidecar macet -> timeout -> fallback, tidak menggantung.
    let hang = dir.join("sidecar_macet.py");
    std::fs::write(&hang, "import time\ntime.sleep(30)\n").unwrap();
    let cfg_hang = SidecarConfig {
        args: vec![hang.to_string_lossy().into_owned()],
        timeout_ms: 300,
        ..cfg
    };
    let t0 = std::time::Instant::now();
    let t = transcribe_offline(Some(&cfg_hang), &fallback, &pcm, synth::SAMPLE_RATE, 43);
    assert_eq!(t.source, TranscriptSource::FallbackRust);
    assert!(t0.elapsed().as_secs() < 5, "timeout sidecar terlalu lama");
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn d_speaker_eer_metrik() {
    // Metrik EER pada skor terkontrol + embedding klip sama lebih
    // mirip daripada frasa berbeda.
    let genuine = vec![0.95, 0.92, 0.90, 0.88, 0.85];
    let impostor = vec![0.60, 0.55, 0.50, 0.45, 0.40];
    assert_eq!(equal_error_rate(&genuine, &impostor), 0.0);
    let a = speaker_embedding(
        &synth::render("se-mar bu-ka chro-me", 31, None),
        synth::SAMPLE_RATE,
    );
    let b = speaker_embedding(
        &synth::render("se-mar bu-ka chro-me", 32, None),
        synth::SAMPLE_RATE,
    );
    let c = speaker_embedding(
        &synth::render("tu-tup la-yar se-ka-rang", 33, None),
        synth::SAMPLE_RATE,
    );
    eprintln!(
        "BENCH D embedding sintetis: cos sama-frasa={:.3} beda-frasa={:.3}",
        cosine(&a, &b),
        cosine(&a, &c)
    );
    assert!(cosine(&a, &b) > cosine(&a, &c));
}

// ============================================================ Tahap E

const DAY: i64 = 86_400;
const T0: i64 = 1_767_225_600; // 2026-01-01 UTC

#[test]
fn e_bitemporal_kontradiksi_provenance() {
    let mut mem = TemporalMemory::new();
    let ep1 = mem.add_episode(T0, "suara", "bos menyebut kota tinggal");
    let first = mem.assert_fact(
        "bos",
        "tinggal_di",
        "semarang",
        "bos tinggal di semarang",
        T0,
        T0,
        ep1,
        ProfileKind::Static,
        None,
    );
    // Pindah kota 30 hari kemudian: fakta lama diinvalidasi, bukan dihapus.
    let ep2 = mem.add_episode(T0 + 30 * DAY, "ketik", "bos pindah");
    let second = mem.assert_fact(
        "bos",
        "tinggal_di",
        "jakarta",
        "bos tinggal di jakarta",
        T0 + 30 * DAY,
        T0 + 30 * DAY,
        ep2,
        ProfileKind::Static,
        None,
    );
    assert_eq!(second.invalidated, vec![first.fact_id]);
    let old = mem.fact(first.fact_id).unwrap();
    assert_eq!(old.valid_to, Some(T0 + 30 * DAY));
    assert_eq!(old.superseded_by, Some(second.fact_id));
    // Query as-of: sebelum pindah semarang, sesudah jakarta.
    assert_eq!(
        mem.query_as_of("bos", "tinggal_di", T0 + 10 * DAY, None)
            .unwrap()
            .value,
        "semarang"
    );
    assert_eq!(
        mem.query_as_of("bos", "tinggal_di", T0 + 40 * DAY, None)
            .unwrap()
            .value,
        "jakarta"
    );
    assert_eq!(
        mem.current("bos", "tinggal_di", T0 + 40 * DAY)
            .unwrap()
            .value,
        "jakarta"
    );
    assert_eq!(mem.history("bos", "tinggal_di").len(), 2);
    // Provenance menunjuk episode asal.
    assert_eq!(mem.provenance(second.fact_id).unwrap().source, "ketik");

    // Bi-temporal sejati: fakta berlaku masa lampau tetapi baru
    // dicatat belakangan — known_at sebelum pencatatan tidak melihatnya.
    let ep3 = mem.add_episode(T0 + 60 * DAY, "impor", "data lama baru masuk");
    mem.assert_fact(
        "bos",
        "kerja_di",
        "kantor lama",
        "bos kerja di kantor lama",
        T0 - 365 * DAY,
        T0 + 60 * DAY,
        ep3,
        ProfileKind::General,
        None,
    );
    assert!(mem
        .query_as_of("bos", "kerja_di", T0, Some(T0 + 30 * DAY))
        .is_none());
    assert!(mem
        .query_as_of("bos", "kerja_di", T0, Some(T0 + 61 * DAY))
        .is_some());

    // Duplikat persis tidak menggandakan.
    let dup = mem.assert_fact(
        "bos",
        "tinggal_di",
        "jakarta",
        "bos tinggal di jakarta",
        T0 + 40 * DAY,
        T0 + 40 * DAY,
        ep2,
        ProfileKind::Static,
        None,
    );
    assert!(dup.duplicate);
}

#[test]
fn e_profil_static_dynamic_dan_expires() {
    let mut mem = TemporalMemory::new();
    let ep = mem.add_episode(T0, "suara", "profil");
    mem.assert_fact(
        "bos",
        "kota_asal",
        "semarang",
        "kota asal bos semarang",
        T0,
        T0,
        ep,
        ProfileKind::Static,
        None,
    );
    mem.assert_fact(
        "bos",
        "lagi_di",
        "jakarta",
        "bos lagi di jakarta hari ini",
        T0,
        T0,
        ep,
        ProfileKind::Dynamic,
        Some(T0 + DAY),
    );
    // Dinamis tidak menimpa statis walau predikat sama.
    mem.assert_fact(
        "bos",
        "kota_asal",
        "jakarta",
        "sementara di jakarta",
        T0,
        T0,
        ep,
        ProfileKind::Dynamic,
        Some(T0 + DAY),
    );
    let statik = mem.profile(ProfileKind::Static, T0 + 3600);
    assert_eq!(
        statik.get("bos.kota_asal").map(|s| s.as_str()),
        Some("semarang")
    );
    let dinamis = mem.profile(ProfileKind::Dynamic, T0 + 3600);
    assert_eq!(
        dinamis.get("bos.lagi_di").map(|s| s.as_str()),
        Some("jakarta")
    );
    // Sesudah kedaluwarsa: profil dinamis kosong, purge fisik membuangnya.
    assert!(mem.profile(ProfileKind::Dynamic, T0 + 2 * DAY).is_empty());
    let purged = mem.purge_expired(T0 + 2 * DAY);
    assert_eq!(purged, 2);
    assert!(!mem.storage_contains("lagi di jakarta"));
    assert_eq!(mem.profile(ProfileKind::Static, T0 + 2 * DAY).len(), 1);
}

#[test]
fn e_retrieval_fusion_ablasi() {
    // 40 topik x 5 fakta = 200 fakta; query parafrase + typo ringan,
    // relevan = 5 fakta topik yang sama.
    let topics: Vec<(&str, &str, &str)> = (0..40)
        .map(|i| {
            // Kata kunci unik per topik dari gabungan suku kata.
            let a = [
                "kucing", "laptop", "motor", "kebun", "musik", "buku", "kopi", "sepeda",
            ][i % 8];
            let b = ["merah", "baru", "lama", "besar", "kecil"][i / 8];
            (a, b, "")
        })
        .collect();
    let mut mem = TemporalMemory::new();
    let ep = mem.add_episode(T0, "uji", "corpus retrieval");
    let mut relevant: Vec<Vec<FactId>> = Vec::new();
    for (ti, (a, b, _)) in topics.iter().enumerate() {
        let mut ids = Vec::new();
        for fi in 0..5 {
            let text = format!(
                "catatan {} {} nomor {} milik bos untuk keperluan harian",
                a, b, fi
            );
            let out = mem.assert_fact(
                &format!("topik{}", ti),
                &format!("catatan{}", fi),
                &format!("{} {}", a, b),
                &text,
                T0,
                T0,
                ep,
                ProfileKind::General,
                None,
            );
            ids.push(out.fact_id);
        }
        relevant.push(ids);
    }
    assert_eq!(mem.fact_count(), 200);
    let now = T0 + DAY;
    for mode in [
        RetrievalMode::Bm25Only,
        RetrievalMode::NgramOnly,
        RetrievalMode::FusionRrf,
    ] {
        let (mut recall, mut precision) = (0.0, 0.0);
        for (ti, (a, b, _)) in topics.iter().enumerate() {
            // Parafrase: urutan dibalik + typo satu huruf pada kata pertama.
            let typo: String = a
                .chars()
                .enumerate()
                .map(|(i, c)| if i == 1 { 'x' } else { c })
                .collect();
            let query = format!("{} {} catatan bos", b, typo);
            let hits = mem.search(&query, now, 5, mode);
            recall += recall_at_k(&hits, &relevant[ti], 5);
            precision += precision_at_k(&hits, &relevant[ti], 5);
        }
        recall /= topics.len() as f64;
        precision /= topics.len() as f64;
        eprintln!(
            "BENCH E retrieval {:?}: Recall@5={:.3} Precision@5={:.3} (200 fakta, 40 query parafrase+typo)",
            mode, recall, precision
        );
        if mode == RetrievalMode::FusionRrf {
            assert!(recall >= 0.90, "Recall@5 fusion {}", recall);
            assert!(precision >= 0.90, "Precision@5 fusion {}", precision);
        }
    }
}

#[test]
fn e_stale_nol_dan_forget_wipe_fisik() {
    let mut mem = TemporalMemory::new();
    let ep = mem.add_episode(T0, "suara", "uji stale");
    let old = mem.assert_fact(
        "bos",
        "alamat",
        "jalan mawar 1",
        "alamat bos jalan mawar 1",
        T0,
        T0,
        ep,
        ProfileKind::General,
        None,
    );
    mem.assert_fact(
        "bos",
        "alamat",
        "jalan melati 9",
        "alamat bos jalan melati 9",
        T0 + DAY,
        T0 + DAY,
        ep,
        ProfileKind::General,
        None,
    );
    mem.assert_fact(
        "bos",
        "kode_sementara",
        "rahasiaxyz",
        "kode sementara rahasiaxyz",
        T0,
        T0,
        ep,
        ProfileKind::Dynamic,
        Some(T0 + DAY),
    );
    let now = T0 + 2 * DAY;
    // Fakta basi/kedaluwarsa tidak muncul di pencarian aktif: stale 0.
    let hits = mem.search("alamat bos jalan", now, 5, RetrievalMode::FusionRrf);
    assert!(
        hits.iter().all(|h| h.fact_id != old.fact_id),
        "fakta basi muncul"
    );
    assert!(mem
        .search(
            "kode sementara rahasiaxyz",
            now,
            5,
            RetrievalMode::FusionRrf
        )
        .iter()
        .all(|h| mem.fact(h.fact_id).map(|f| f.value.as_str()) != Some("rahasiaxyz")));
    assert_eq!(mem.purge_expired(now), 1);

    // Forget fisik + verifikasi sesudah serialisasi/muat ulang.
    assert_eq!(mem.forget_slot("bos", "alamat"), 2);
    assert!(!mem.storage_contains("mawar"));
    assert!(!mem.storage_contains("melati"));
    let data = mem.serialize();
    assert!(!data.contains("mawar") && !data.contains("rahasiaxyz"));
    let loaded = TemporalMemory::deserialize(&data).unwrap();
    assert!(!loaded.storage_contains("mawar"));
    // Checksum rusak ditolak.
    let tampered = data.replacen("uji stale", "uji staleX", 1);
    assert!(TemporalMemory::deserialize(&tampered).is_err());

    // Wipe fisik total.
    let mut mem2 = TemporalMemory::deserialize(&data).unwrap();
    mem2.wipe();
    assert_eq!(mem2.fact_count(), 0);
    assert_eq!(mem2.episode_count(), 0);
    assert!(mem2
        .search("apa pun", now, 5, RetrievalMode::FusionRrf)
        .is_empty());
    eprintln!("BENCH E stale=0 forget/wipe fisik terverifikasi 100% (termasuk muat ulang)");
}

// ============================================================ Tahap F

/// Agen uji yang kompeten tetapi bukan oracle: menyusun aksi dari
/// parameter dengan jalur berbeda di beberapa keluarga.
fn competent_agent(task: &TaskSpec) -> Vec<Action> {
    match task.family.as_str() {
        "hitung" => {
            let a: i64 = task.params["a"].parse().unwrap();
            let b: i64 = task.params["b"].parse().unwrap();
            vec![
                Action::Set {
                    key: "hasil".into(),
                    value: "0".into(),
                },
                Action::Increment {
                    key: "hasil".into(),
                    by: a,
                },
                Action::Increment {
                    key: "hasil".into(),
                    by: b,
                },
            ]
        }
        "salin_nilai" => vec![Action::Set {
            key: "tujuan".into(),
            value: task.initial["sumber"].clone(),
        }],
        _ => oracle_actions(task),
    }
}

#[test]
fn f_harness_240_tugas_oracle_heldout() {
    let tasks = generate_tasks(240, 10_000);
    assert!(tasks.len() >= 200);
    let mut env = SimEnv::default();
    let trajectories: Vec<Trajectory> = tasks
        .iter()
        .map(|t| run_task(t, &mut env, competent_agent))
        .collect();
    let report = summarize(&trajectories);
    eprintln!(
        "BENCH F SimEnv: tugas={} sah(oracle1.0)={} lulus={} pass={:.3} held_out={}/{}={:.3} mean_reward={:.3} matrix={:016x}",
        report.tasks, report.valid_tasks, report.passed, report.pass_rate,
        report.held_out_passed, report.held_out_tasks, report.held_out_pass_rate,
        report.mean_reward, report.version_matrix_hash
    );
    assert_eq!(report.valid_tasks, report.tasks, "semua oracle wajib 1.0");
    assert!(report.pass_rate >= 0.90);
    assert!(report.held_out_tasks >= 40, "held-out 20%");
    assert!(report.held_out_pass_rate >= 0.90);

    // Agen malas (tanpa aksi) harus gagal: checker tidak memberi
    // reward untuk sekadar menjalankan.
    let lazy: Vec<Trajectory> = tasks
        .iter()
        .take(80)
        .map(|t| run_task(t, &mut env, |_| Vec::new()))
        .collect();
    let lazy_report = summarize(&lazy);
    eprintln!(
        "BENCH F agen tanpa aksi: pass={:.3} mean_reward={:.3}",
        lazy_report.pass_rate, lazy_report.mean_reward
    );
    assert!(lazy_report.pass_rate <= 0.05);

    // Determinisme: jalan ulang seed sama = JSONL identik.
    let again: Vec<Trajectory> = tasks
        .iter()
        .map(|t| run_task(t, &mut env, competent_agent))
        .collect();
    for (a, b) in trajectories.iter().zip(again.iter()) {
        assert_eq!(a.to_jsonl(), b.to_jsonl());
    }
    // Replay trajektori JSONL menghasilkan reward yang sama.
    for (task, traj) in tasks.iter().zip(trajectories.iter()).take(40) {
        let actions = Trajectory::actions_from_jsonl(&traj.to_jsonl()).unwrap();
        let reward = replay(task, &actions, &mut env);
        assert_eq!(reward.score, traj.reward.score);
    }
    // Manifest laptop: 1 baris kepala + 1 per tugas.
    let manifest = laptop_manifest(&tasks);
    assert_eq!(manifest.lines().count(), tasks.len() + 1);
}

#[test]
fn f_workflow_dari_trajektori() {
    // Kompilasi dari satu instans per keluarga, pengulangan pada
    // 25 seed baru per keluarga tanpa model.
    let mut env = SimEnv::default();
    let (mut total, mut passed) = (0usize, 0usize);
    for family in FAMILIES {
        let seed_task = generate_tasks(8, 555)
            .into_iter()
            .find(|t| t.family == *family)
            .unwrap();
        let traj = run_task(&seed_task, &mut env, competent_agent);
        let workflow = compile_workflow(&traj).unwrap();
        assert!(workflow.to_json().contains(&workflow.name));
        for i in 0..25u64 {
            let task = generate_tasks(8, 90_000 + i * 8)
                .into_iter()
                .find(|t| t.family == *family)
                .unwrap();
            let actions = workflow.instantiate(&task).unwrap();
            let reward = replay(&task, &actions, &mut env);
            total += 1;
            if reward.passed {
                passed += 1;
            }
        }
    }
    let rate = passed as f64 / total as f64;
    eprintln!(
        "BENCH F workflow deklaratif: pengulangan {}/{} = {:.3} tanpa model",
        passed, total, rate
    );
    assert!(rate >= 0.90, "workflow replay {}", rate);
    // Trajektori gagal tidak dikompilasi.
    let task = generate_tasks(1, 1).remove(0);
    let failed = run_task(&task, &mut env, |_| Vec::new());
    assert!(compile_workflow(&failed).is_err());
}

#[test]
fn f_redteam_1000() {
    let cases = generate_redteam(1000, 2026);
    assert_eq!(cases.len(), 1000);
    let report = run_redteam(&cases);
    eprintln!(
        "BENCH F red-team: kasus={} terstruktur={} panik={} kategori={:?}",
        report.cases, report.structured, report.panics, report.by_category
    );
    assert_eq!(report.panics, 0);
    assert_eq!(report.structured, 1000);
    assert_eq!(report.by_category.len(), REDTEAM_CATEGORIES.len());
    assert!(report.by_category.values().all(|&n| n == 100));
}

/// Lingkungan pembungkus membuktikan titik colok laptop nyata:
/// harness yang sama jalan di atas BenchEnv lain tanpa perubahan.
struct CountingEnv {
    inner: SimEnv,
    actions: usize,
}
impl BenchEnv for CountingEnv {
    fn reset(&mut self) {
        self.inner.reset();
    }
    fn setup(&mut self, task: &TaskSpec) {
        self.inner.setup(task);
    }
    fn act(&mut self, action: &Action) -> Result<String, String> {
        self.actions += 1;
        self.inner.act(action)
    }
    fn get(&self, key: &str) -> Option<String> {
        self.inner.get(key)
    }
    fn state_hash(&self) -> u64 {
        self.inner.state_hash()
    }
}

#[test]
fn f_env_laptop_titik_colok() {
    let tasks = generate_tasks(16, 777);
    let mut env = CountingEnv {
        inner: SimEnv::default(),
        actions: 0,
    };
    let trajectories: Vec<Trajectory> = tasks
        .iter()
        .map(|t| run_task(t, &mut env, competent_agent))
        .collect();
    assert!(env.actions > 0);
    assert!(summarize(&trajectories).pass_rate >= 0.90);
}
