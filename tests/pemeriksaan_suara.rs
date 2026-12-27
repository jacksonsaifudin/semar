//! Regresi pemeriksaan: sidecar suara
//! offline, interupsi/wake, receipt, suara/voiceprint,
//! proaktif, dan push-to-talk.

use semar::interrupt::{
    InterruptController, InterruptDecision, WakeCandidate, WakeContext, WakeGate, WakeReject,
    WakeVerdict,
};
use semar::proactive::{Feedback, Level, ProactiveEngine, QuietHours, Reason, Trigger};
use semar::push_to_talk::{PttEffect, PttEvent, PushToTalk, StopReason};
use semar::receipt::{sanitize_text, Receipt, ReceiptStack, Reversibility};
use semar::voice::spoken_summary;
use semar::voice_offline::{
    parse_wav_pcm16, run_sidecar_once, transcribe_offline, FallbackTranscriber, SidecarConfig,
    SidecarKind, SidecarRequest, SidecarResponse,
};
use semar::voiceprint::{normalize_features, similarity, VoiceDecision, VoiceGuard, VoiceProfile};

// ---------------------------------------------------------- butir 2

#[test]
fn sidecar_decode_parser_json_asli_tidak_dibajak_isi_text() {
    let resp = SidecarResponse::decode(
        r#"{"id":7,"text":"dia bilang \"wake\":true dan \"error\":\"palsu\"","confidence":0.5,"wake":false}"#,
    )
    .unwrap();
    assert_eq!(resp.id, 7);
    assert!(!resp.wake, "wake di dalam text membajak field asli");
    assert_eq!(resp.error, None, "error di dalam text membajak field asli");
    assert!(resp.text.contains("wake"));

    for bad in [
        r#"{"id":"7","text":"x"}"#,
        r#"{"id":-1,"text":"x"}"#,
        r#"{"id":1.5,"text":"x"}"#,
        r#"{"id":1e999,"text":"x"}"#,
        r#"{"id":7,"id":8,"text":"x"}"#,
        r#"{"id":7,"text":"x","wake":"true"}"#,
        r#"{"id":7,"text":"x","confidence":"tinggi"}"#,
        r#"{"id":7,"text":42}"#,
        r#"[1,2,3]"#,
    ] {
        assert!(SidecarResponse::decode(bad).is_err(), "harus Err: {bad}");
    }
}

fn cfg(program: &str, args: Vec<String>, timeout_ms: u64) -> SidecarConfig {
    SidecarConfig {
        kind: SidecarKind::WhisperCpp,
        program: program.to_string(),
        args,
        timeout_ms,
    }
}

#[test]
fn sidecar_program_wajib_path_absolut_executable() {
    let req = SidecarRequest::transcribe(1, vec![0; 16], 16_000);
    let err = run_sidecar_once(&cfg("semar-sidecar-whisper", vec![], 100), &req).unwrap_err();
    assert!(err.contains("path absolut"), "{err}");
    let err = run_sidecar_once(&cfg("/tidak/ada/sidecar-xyz", vec![], 100), &req).unwrap_err();
    assert!(err.contains("belum dipasang"), "{err}");

    #[cfg(unix)]
    {
        let dir = std::env::temp_dir().join(format!("semar-audit4b-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let berkas = dir.join("bukan-executable");
        std::fs::write(&berkas, "halo").unwrap();
        let err = run_sidecar_once(&cfg(&berkas.to_string_lossy(), vec![], 100), &req).unwrap_err();
        assert!(err.contains("tidak executable"), "{err}");
        let _ = std::fs::remove_dir_all(&dir);
    }
}

#[cfg(unix)]
#[test]
fn sidecar_macet_tidak_deadlock_dan_jawaban_dibatasi() {
    // Sidecar macet tanpa membaca stdin + permintaan besar
    // (melewati buffer pipa): timeout harus tetap nyata.
    let req = SidecarRequest::transcribe(1, vec![1000; 2_000_000], 16_000);
    let t0 = std::time::Instant::now();
    let err = run_sidecar_once(
        &cfg("/bin/sh", vec!["-c".into(), "sleep 30".into()], 300),
        &req,
    )
    .unwrap_err();
    assert!(err.contains("timeout"), "{err}");
    assert!(t0.elapsed().as_secs() < 5, "timeout tidak nyata");

    // Jawaban sah lewat subprocess absolut tetap jalan.
    let req = SidecarRequest::transcribe(1, vec![0; 16], 16_000);
    let resp = run_sidecar_once(
        &cfg(
            "/bin/sh",
            vec![
                "-c".into(),
                "read line; printf '%s\\n' '{\"id\":1,\"text\":\"halo bos\",\"confidence\":0.9,\"wake\":true}'"
                    .into(),
            ],
            5_000,
        ),
        &req,
    )
    .unwrap();
    assert_eq!(resp.text, "halo bos");
    assert!(resp.wake);

    // Stdout membanjir melewati 1 MiB ditolak, tidak ditelan utuh.
    let err = run_sidecar_once(
        &cfg(
            "/bin/sh",
            vec![
                "-c".into(),
                "head -c 2000000 /dev/zero | tr '\\0' 'a'; echo".into(),
            ],
            5_000,
        ),
        &req,
    )
    .unwrap_err();
    assert!(err.contains("1 MiB"), "{err}");
}

#[test]
fn fallback_kosong_jujur_sidecar_belum_dipasang() {
    let fallback = FallbackTranscriber::new();
    let pcm = vec![0i16; 16_000];
    let t = transcribe_offline(None, &fallback, &pcm, 16_000, 1);
    assert!(t.text.is_empty());
    let note = t.sidecar_note.expect("kosong wajib bercatatan");
    assert!(note.contains("belum dipasang"), "{note}");

    let relatif = cfg("semar-sidecar-whisper", vec![], 100);
    let t = transcribe_offline(Some(&relatif), &fallback, &pcm, 16_000, 2);
    assert!(t.text.is_empty());
    let note = t.sidecar_note.expect("kosong wajib bercatatan");
    assert!(note.contains("belum dipasang"), "{note}");
    assert!(note.contains("kosong"), "{note}");
}

fn wav_dengan_chunk_data(ukuran_data: u32, data: &[u8]) -> Vec<u8> {
    let mut out = Vec::new();
    out.extend_from_slice(b"RIFF");
    out.extend_from_slice(&0u32.to_le_bytes());
    out.extend_from_slice(b"WAVE");
    out.extend_from_slice(b"fmt ");
    out.extend_from_slice(&16u32.to_le_bytes());
    out.extend_from_slice(&1u16.to_le_bytes()); // PCM
    out.extend_from_slice(&1u16.to_le_bytes()); // mono
    out.extend_from_slice(&16_000u32.to_le_bytes());
    out.extend_from_slice(&32_000u32.to_le_bytes());
    out.extend_from_slice(&2u16.to_le_bytes());
    out.extend_from_slice(&16u16.to_le_bytes());
    out.extend_from_slice(b"data");
    out.extend_from_slice(&ukuran_data.to_le_bytes());
    out.extend_from_slice(data);
    out
}

#[test]
fn parse_wav_ukuran_chunk_raksasa_tidak_overflow() {
    // Ukuran data mengklaim jauh melewati berkas: sampel yang
    // benar-benar ada tetap terbaca, tanpa panic/luapan offset.
    let data: Vec<u8> = [100i16, -200, 300]
        .iter()
        .flat_map(|s| s.to_le_bytes())
        .collect();
    let (pcm, rate) = parse_wav_pcm16(&wav_dengan_chunk_data(u32::MAX, &data)).unwrap();
    assert_eq!(rate, 16_000);
    assert_eq!(pcm, vec![100, -200, 300]);
    // Ukuran ganjil raksasa (padding ikut dihitung) juga aman.
    let (pcm, _) = parse_wav_pcm16(&wav_dengan_chunk_data(u32::MAX - 1, &data)).unwrap();
    assert_eq!(pcm.len(), 3);
}

// ---------------------------------------------------------- butir 6

fn sela(heard: &str, confidence: f32) -> InterruptDecision {
    let mut ctl = InterruptController::new();
    ctl.start_speaking("saya membacakan laporan cuaca hari ini cerah sekali untuk Bos");
    ctl.on_user_speech(heard, confidence, 1_000)
}

#[test]
fn batal_dan_perintah_dua_kata_selaan_sungguhan_langsung() {
    for heard in ["batal", "batalkan", "cancel", "tolong batalkan itu"] {
        assert!(
            matches!(sela(heard, 0.9), InterruptDecision::RealInterruption { .. }),
            "{heard}"
        );
    }
    // Negasi batal bukan selaan: ucapan diteruskan.
    assert!(matches!(
        sela("jangan batalkan", 0.9),
        InterruptDecision::FalseInterruption { .. }
    ));
    // Perintah dua kata berawalan kata kerja dikenal langsung
    // selaan sungguhan walau keyakinan rendah dan kata-katanya
    // sama dengan ucapan SEMAR (tidak ditelan gema).
    let mut ctl = InterruptController::new();
    ctl.start_speaking("saya akan buka chrome untuk Bos sekarang juga");
    assert!(matches!(
        ctl.on_user_speech("buka chrome", 0.1, 1_000),
        InterruptDecision::RealInterruption { .. }
    ));
    assert!(matches!(
        sela("tutup jendela", 0.1),
        InterruptDecision::RealInterruption { .. }
    ));
}

#[test]
fn gema_hanya_tiga_kata_ke_atas() {
    // Potongan berurutan ucapan SEMAR sendiri: gema.
    assert_eq!(sela("cuaca hari ini", 0.9), InterruptDecision::IgnoreEcho);
    // Tumpang-tindih kata sangat tinggi walau urutan beda: gema.
    assert_eq!(
        sela("cerah sekali ini hari cuaca laporan", 0.9),
        InterruptDecision::IgnoreEcho
    );
    // Dua kata bukan kata kerja perintah tidak ditelan gema:
    // ditahan untuk verifikasi.
    assert!(matches!(
        sela("cuaca hari", 0.9),
        InterruptDecision::HoldVerify { .. }
    ));
    // Tiga kata yang bukan gema dan keyakinan cukup: selaan.
    assert!(matches!(
        sela("tolong putar musik", 0.9),
        InterruptDecision::RealInterruption { .. }
    ));
}

#[test]
fn wake_gate_selaras_wake_rs_dan_berhenti_lolos_dulu() {
    let gate = WakeGate::new();
    // Berhenti dinilai sebelum hard negative.
    assert_eq!(gate.stage1("smart berhenti"), Err(WakeReject::StopCommand));
    assert_eq!(
        WakeGate::new().evaluate(
            "smart berhenti",
            WakeContext {
                acoustic: 0.1,
                speaker_match: None
            }
        ),
        WakeVerdict::Stop
    );
    assert_eq!(
        gate.stage1("semarang berhenti"),
        Err(WakeReject::HardNegative)
    );

    // Kontekstual smart/semart hanya diikuti perintah dikenal.
    let cand = gate.stage1("smart buka chrome").unwrap();
    assert_eq!(cand.rest, "buka chrome");
    assert!(gate.stage1("smart status").is_ok());
    assert!(gate.stage1("semart naikkan volume").is_ok());
    assert_eq!(gate.stage1("smart tv"), Err(WakeReject::NoWakeForm));
    assert_eq!(gate.stage1("smart"), Err(WakeReject::NoWakeForm));
    assert_eq!(gate.stage1("smart check"), Err(WakeReject::NoWakeForm));

    // Bentuk yang ditolak wake.rs tidak diterima di sini.
    for heard in [
        "zamar buka chrome",
        "semarx buka chrome",
        "semah buka chrome",
    ] {
        assert_eq!(gate.stage1(heard), Err(WakeReject::HardNegative), "{heard}");
    }
    // Bentuk persis wake_call_rest diterima, termasuk semahr
    // dan panggilan lama muse yang memang diterima wake.rs.
    assert!(gate.stage1("semahr buka chrome").is_ok());
    assert!(gate.stage1("muse buka chrome").is_ok());
    assert!(gate.stage1("halo semar buka chrome").is_ok());
    // Panggilan di tengah cerita bukan panggilan.
    assert!(gate.stage1("kemarin semar buka chrome").is_err());

    // Kandidat palsu kontekstual tanpa perintah dikenal ditolak
    // di tahap 2 walau akustik sempurna.
    let forged = WakeCandidate {
        stage1_score: 0.80,
        matched_form: "smart".into(),
        rest: "tv".into(),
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

// ---------------------------------------------------------- butir 7

#[test]
fn receipt_label_baru_intro_leetspeak_dan_sk_live() {
    for (raw, rahasia) in [
        ("passcode 847291 dicatat", "847291"),
        ("passphrase frasa-kuat-sekali dicatat", "frasa-kuat-sekali"),
        ("cvv 731 dicatat", "731"),
        ("cvc 731 dicatat", "731"),
        ("mnemonic alpha-bravo dicatat", "alpha-bravo"),
        ("seed alpha-bravo dicatat", "alpha-bravo"),
        ("ktp 3201234567890001 dicatat", "3201234567890001"),
        ("nik 3201234567890001 dicatat", "3201234567890001"),
        ("kredensial hunter2x dicatat", "hunter2x"),
        ("credential hunter2x dicatat", "hunter2x"),
        ("password akun saya hunter2x", "hunter2x"),
        ("password email saya hunter2x", "hunter2x"),
        ("token bank saya hunter2x", "hunter2x"),
        ("password server saya hunter2x", "hunter2x"),
        ("p4ssw0rd hunter2x", "hunter2x"),
        ("p4ssw0rd=hunter2x", "hunter2x"),
        ("kunci sk_live_51H7abcXYZ dicatat", "sk_live_51H7abcXYZ"),
        ("session_id=abcdef123456 dicatat", "abcdef123456"),
    ] {
        let out = sanitize_text(raw);
        assert!(!out.contains(rahasia), "{raw:?} -> {out:?}");
    }
}

#[test]
fn receipt_undo_hint_path_relatif_sandbox_utuh_rahasia_tetap_teredaksi() {
    let receipt = Receipt::new(
        1,
        "tugas",
        "pindah berkas",
        "sandbox",
        1_000,
        "sebelum",
        "sesudah",
        "terverifikasi",
        Reversibility::Reversible,
        Some("pulihkan sandbox/arsip-2026/catatan-lama.txt lalu password hunter2x".to_string()),
    );
    let hint = receipt.undo_hint.as_deref().unwrap();
    assert!(
        hint.contains("sandbox/arsip-2026/catatan-lama.txt"),
        "{hint}"
    );
    assert!(!hint.contains("[path]"), "{hint}");
    assert!(!hint.contains("hunter2x"), "{hint}");

    // Path absolut tetap digenerikkan, path relatif berisi
    // rahasia tetap direduksi.
    let absolut = Receipt::new(
        2,
        "tugas",
        "pindah",
        "sandbox",
        1_000,
        "a",
        "b",
        "ok",
        Reversibility::Reversible,
        Some("pulihkan /home/bos/rahasia.txt".to_string()),
    );
    assert!(absolut.undo_hint.as_deref().unwrap().contains("[path]"));
    let berisi_rahasia = Receipt::new(
        3,
        "tugas",
        "pindah",
        "sandbox",
        1_000,
        "a",
        "b",
        "ok",
        Reversibility::Reversible,
        Some("pulihkan sandbox/sk_live_51H7abcXYZ.txt".to_string()),
    );
    assert!(
        !berisi_rahasia
            .undo_hint
            .as_deref()
            .unwrap()
            .contains("sk_live_"),
        "{:?}",
        berisi_rahasia.undo_hint
    );
}

#[test]
fn receipt_jam_mundur_kedaluwarsa() {
    let mut stack = ReceiptStack::new();
    stack.push(Receipt::new(
        1,
        "tugas",
        "pindah",
        "sandbox",
        100_000,
        "a",
        "b",
        "ok",
        Reversibility::Reversible,
        Some("pulihkan sandbox/catatan.txt".to_string()),
    ));
    // Jam mundur ke sebelum aksi tercatat: undo tidak hidup lagi.
    assert!(stack.pop_undoable(50_000).is_none());
    assert!(stack.is_empty(), "receipt jam mundur harus dibuang");
}

// ---------------------------------------------------------- butir 9

#[test]
fn spoken_tolak_angka_berurutan_dan_stem_baru() {
    for message in [
        "Kode 12 34 selesai.",
        "Nomor 4111 1111 dicatat.",
        "Kartu kredit Bos aktif.",
        "Alamat rumah tercatat.",
        "Dompet digital terhubung.",
        "KTP Bos tersimpan.",
        "NPWP Bos tersimpan.",
        "Debit otomatis aktif.",
    ] {
        let spoken = spoken_summary("SEPELE", message);
        assert_eq!(spoken, "Rinciannya di layar, Bos.", "{message}");
    }
    // Satu angka status dan kata biasa "selamat" tetap dibacakan.
    assert_eq!(
        spoken_summary("SEPELE", "Volume 50 persen."),
        "Volume 50 persen."
    );
    assert_eq!(
        spoken_summary("SEPELE", "Selamat pagi Bos."),
        "Selamat pagi Bos."
    );
    // Awalan Fakta/Memori tidak dibacakan isinya.
    let spoken = spoken_summary("SEPELE", "Fakta tercatat: warna kesukaan biru");
    assert!(!spoken.contains("biru"), "{spoken}");
    let spoken = spoken_summary("SEPELE", "Memori [preferensi] warna = biru");
    assert!(!spoken.contains("biru"), "{spoken}");
}

fn pola_dasar() -> Vec<f64> {
    vec![
        0.2, 1.1, 0.4, 1.6, 0.8, 0.3, 1.9, 0.6, 1.3, 0.5, 1.7, 0.9, 0.1, 1.4, 0.7, 1.0,
    ]
}

fn dengan_tilt(pola: &[f64], awal: f64, akhir: f64) -> Vec<f64> {
    pola.iter()
        .enumerate()
        .map(|(i, v)| v + awal + (akhir - awal) * i as f64 / (pola.len() - 1) as f64)
        .collect()
}

#[test]
fn voiceprint_tilt_spektral_dikurangi_sebelum_normalisasi() {
    let pola = pola_dasar();
    let a = normalize_features(&dengan_tilt(&pola, 2.0, -1.0)).unwrap();
    let b = normalize_features(&dengan_tilt(&pola, -1.5, 2.5)).unwrap();
    assert!(
        similarity(&a, &b) > 0.999,
        "tilt beda orang sama harus nyaris identik: {}",
        similarity(&a, &b)
    );
    // Pola berbeda dengan tilt sama tetap berbeda.
    let lain: Vec<f64> = pola.iter().rev().copied().collect();
    let c = normalize_features(&dengan_tilt(&lain, 2.0, -1.0)).unwrap();
    assert!(similarity(&a, &c) < 0.86, "{}", similarity(&a, &c));
    // Tilt murni tanpa bentuk spektrum adalah hening.
    let ramp: Vec<f64> = (0..16).map(|i| i as f64 * 0.2).collect();
    assert!(normalize_features(&ramp).is_err());
}

#[test]
fn voiceprint_lockout_jam_mundur_dikoreksi() {
    let pola = pola_dasar();
    let samples = vec![
        dengan_tilt(&pola, 1.0, 0.0),
        dengan_tilt(&pola, 0.0, 1.0),
        dengan_tilt(&pola, 0.5, 0.5),
    ];
    let profile = VoiceProfile::enroll(&samples).unwrap();
    let mut guard = VoiceGuard::new(Some(profile));
    let lain: Vec<f64> = pola.iter().rev().copied().collect();
    // Lima gagal pada t=100.000: kunci sampai 160.000.
    for _ in 0..5 {
        guard.check(Some(&lain), 100_000);
    }
    assert_eq!(
        guard.check(Some(&pola), 100_001).0,
        VoiceDecision::LockedOut
    );
    // Jam mundur besar ke 40.000: sisa kunci digeser, bukan
    // membengkak sampai jam mengejar 160.000.
    assert_eq!(guard.check(Some(&pola), 40_000).0, VoiceDecision::LockedOut);
    assert_eq!(
        guard.check(Some(&pola), 100_001).0,
        VoiceDecision::Accepted,
        "kunci harus berakhir 60 detik sesudah koreksi jam"
    );
}

// --------------------------------------------------------- butir 10

fn trigger(id: &str, category: &str) -> Trigger {
    Trigger {
        id: id.into(),
        category: category.into(),
        title: "Baterai".into(),
        detail: "rendah".into(),
        urgency: 0.95,
        confidence: 0.95,
        benefit: 0.9,
        cost: 0.02,
        suggested_action: Some("isi daya".into()),
    }
}

#[test]
fn proactive_dismiss_cooldown_penuh_dan_suppressed_silent() {
    let mut engine = ProactiveEngine::new(QuietHours::none());
    let t = trigger("baterai-1", "baterai");
    let d = engine.evaluate(&t, 0, 720);
    assert_eq!(d.level, Level::Card);
    assert!(!d.suggestion.as_ref().unwrap().auto_execute());

    // Duplikat yang ditekan: level Silent, bukan level lama.
    let d = engine.evaluate(&t, 1_000, 720);
    assert_eq!(d.level, Level::Silent);
    assert!(d.suggestion.is_none());
    assert!(d.reasons.contains(&Reason::DuplicateSuppressed));

    // Dismiss: trigger yang sama tidak dieskalasi ke suara
    // lima menit kemudian; cooldown dismiss berlaku penuh.
    engine.record_feedback("baterai", Feedback::Dismissed, 2_000);
    let d = engine.evaluate(&t, 2_000 + 5 * 60 * 1_000, 720);
    assert_eq!(d.level, Level::Silent, "dismiss ditembus eskalasi");
    assert!(d.suggestion.is_none());
    assert!(d.reasons.contains(&Reason::CooldownActive));

    // Sesudah cooldown dismiss (2x30 menit) lewat, trigger
    // yang sama boleh tampil lagi.
    let d = engine.evaluate(&t, 2_000 + 61 * 60 * 1_000, 720);
    assert!(d.level >= Level::Card, "{:?}", d.level);
    assert!(d.suggestion.is_some());
}

// -------------------------------------------------------- butir 11a

#[test]
fn push_to_talk_jam_mundur_sesudah_release_tidak_lockout() {
    let mut ptt = PushToTalk::default();
    assert_eq!(
        ptt.handle(PttEvent::Press, 10_000),
        PttEffect::StartListening
    );
    assert_eq!(
        ptt.handle(PttEvent::Release, 10_100),
        PttEffect::StopListening(StopReason::Released)
    );
    // Pantulan wajar dalam debounce tetap diabaikan.
    assert_eq!(ptt.handle(PttEvent::Press, 10_150), PttEffect::Ignored);
    // Jam mundur jauh sesudah release: tombol tidak terkunci.
    assert_eq!(
        ptt.handle(PttEvent::Press, 5_000),
        PttEffect::StartListening
    );
    assert!(ptt.is_listening());
}
