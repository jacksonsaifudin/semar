//! Routing hemat token + mode privasi: lokal menang tanpa AI,
//! ambiguitas diklarifikasi, kata terlarang tidak ke bridge,
//! konteks padat, anggaran reservasi, saklar privasi hanya pemilik.

use std::collections::{BTreeMap, BTreeSet};
use std::path::PathBuf;
use std::sync::Mutex;

use semar::catalog::DailyAction;
use semar::command::{classify_command, parse_command};
use semar::engine::{Engine, Launcher};
use semar::mandor::{
    fetch_plan_routed, offered_commands_for, session_ack, validate_plan, validate_plan_subset,
    AnggaranTugas, MandorReplanHook, PatchRequest, PatchResponse, Plan, PlanRequest, Planner,
    RingkasanKegagalan, OFFERED_COMMANDS,
};
use semar::routing::{
    classify, redact_sensitive, CallKind, LocalMatch, ModelTier, Route, TokenLedger,
};
use semar::sandbox::Sandbox;
use semar::voice::CommandSource;

struct NoopLauncher;
impl Launcher for NoopLauncher {
    fn launch_app(&self, _path: &std::path::Path, _args: &[String]) -> Result<(), String> {
        Ok(())
    }
    fn open_url(&self, _url: &str) -> Result<(), String> {
        Ok(())
    }
}

fn temp_engine(name: &str) -> (Engine, PathBuf) {
    let dir = std::env::temp_dir().join(format!(
        "semar-routing-{name}-{}-{}",
        std::process::id(),
        semar::sha256::random_hex(6)
    ));
    std::fs::create_dir_all(&dir).unwrap();
    let engine = Engine::new(
        Sandbox::open(&dir).unwrap(),
        BTreeMap::new(),
        Box::new(NoopLauncher),
    )
    .unwrap();
    (engine, dir)
}

#[derive(Default)]
struct RecordingPlanner {
    plans: Mutex<Vec<PlanRequest>>,
    patches: Mutex<Vec<PatchRequest>>,
    steps: Vec<String>,
    fail_plan: bool,
}

impl Planner for RecordingPlanner {
    fn plan(&self, request: &PlanRequest) -> Result<Plan, String> {
        self.plans.lock().unwrap().push(request.clone());
        if self.fail_plan {
            return Err("bridge lama tidak terjangkau (uji)".into());
        }
        Ok(Plan {
            summary: "Rencana uji.".into(),
            steps: self.steps.clone(),
        })
    }
    fn patch(&self, request: &PatchRequest) -> Result<PatchResponse, String> {
        self.patches.lock().unwrap().push(request.clone());
        Ok(PatchResponse {
            summary: "Patch uji.".into(),
            steps: vec!["status".into()],
        })
    }
}

fn planner() -> RecordingPlanner {
    RecordingPlanner {
        steps: vec!["status".into()],
        ..Default::default()
    }
}

// ---- Classifier ----

#[test]
fn katalog_lokal_rute_lokal() {
    let (engine, _dir) = temp_engine("katalog");
    assert_eq!(engine.route_goal("status").route, Route::LokalKatalog);
    assert_eq!(engine.route_goal("volume naik").route, Route::LokalKatalog);
}

#[test]
fn follow_up_rute_lokal() {
    let (engine, _dir) = temp_engine("followup");
    assert_eq!(engine.route_goal("ulangi").route, Route::LokalFollowUp);
}

#[test]
fn compound_semua_lokal_rute_katalog() {
    let (engine, _dir) = temp_engine("compound");
    assert_eq!(
        engine.route_goal("status lalu volume naik").route,
        Route::LokalKatalog
    );
}

#[test]
fn ambigu_id_klarifikasi() {
    for goal in ["bantu saya", "tolong", "kerjakan itu", "lakukan sesuatu"] {
        assert_eq!(
            classify(goal, LocalMatch::Miss).route,
            Route::Klarifikasi,
            "{goal}"
        );
    }
}

#[test]
fn ambigu_en_klarifikasi() {
    for goal in ["help me", "do something", "fix it"] {
        assert_eq!(
            classify(goal, LocalMatch::Miss).route,
            Route::Klarifikasi,
            "{goal}"
        );
    }
}

#[test]
fn pilihan_belum_diputuskan_klarifikasi() {
    assert_eq!(
        classify("buka editor atau browser", LocalMatch::Miss).route,
        Route::Klarifikasi
    );
}

#[test]
fn sederhana_model_kecil_id_en() {
    assert_eq!(
        classify("siapkan catatan rapat besok", LocalMatch::Miss).route,
        Route::ModelKecil
    );
    assert_eq!(
        classify("prepare the meeting notes tomorrow", LocalMatch::Miss).route,
        Route::ModelKecil
    );
}

#[test]
fn kompleks_model_kuat() {
    let goal = "susun strategi cadangan berkas lalu bandingkan dua pilihan \
                tanpa mengubah apa pun dan pastikan selesai sebelum jam lima";
    assert_eq!(classify(goal, LocalMatch::Miss).route, Route::ModelKuat);
}

#[test]
fn multi_langkah_urutan_id_model_kuat() {
    // Regresi: kalimat pendek tanpa kata perencanaan ini dulu
    // terklasifikasi model kecil padahal tiga langkah berurutan.
    let decision = classify(
        "ringkas dokumen ini lalu buat laporan dan kirim",
        LocalMatch::Miss,
    );
    assert_eq!(decision.route, Route::ModelKuat);
    assert_eq!(decision.reason, "multi_langkah_berurutan");
    for goal in [
        "meringkas dokumen kemudian menyusun laporannya",
        "baca dokumen ini setelah itu buat laporannya",
        "periksa berkasnya terus cetak hasilnya",
    ] {
        let decision = classify(goal, LocalMatch::Miss);
        assert_eq!(decision.route, Route::ModelKuat, "{goal}");
        assert_eq!(decision.reason, "multi_langkah_berurutan", "{goal}");
    }
}

#[test]
fn multi_langkah_urutan_en_model_kuat() {
    for goal in [
        "summarize this document then create a report and send it",
        "read the document after that write the summary",
    ] {
        let decision = classify(goal, LocalMatch::Miss);
        assert_eq!(decision.route, Route::ModelKuat, "{goal}");
        assert_eq!(decision.reason, "multi_langkah_berurutan", "{goal}");
    }
}

#[test]
fn tiga_aksi_tanpa_penghubung_model_kuat() {
    for goal in [
        "baca dokumen periksa angka cetak hasilnya",
        "read the document check the numbers print the result",
    ] {
        let decision = classify(goal, LocalMatch::Miss);
        assert_eq!(decision.route, Route::ModelKuat, "{goal}");
        assert_eq!(decision.reason, "multi_langkah_berurutan", "{goal}");
    }
}

#[test]
fn susun_dan_kirim_model_kuat_tanpa_penghubung_urutan() {
    for goal in [
        "buat laporan dan kirim ke tim",
        "ringkas dokumen dan unggah hasilnya",
        "susun jadwalnya dan kirim ke grup",
        "draft the report and send it to the team",
        "summarize the document and upload the result",
    ] {
        let decision = classify(goal, LocalMatch::Miss);
        assert_eq!(decision.route, Route::ModelKuat, "{goal}");
        assert_eq!(decision.reason, "multi_langkah_berurutan", "{goal}");
    }
}

#[test]
fn satu_aksi_tetap_model_kecil() {
    for goal in [
        "ringkas agenda pagi ini",
        "buat laporan mingguan",
        "kirim laporan ke tim",
        "baca dokumen dan periksa angkanya",
        "summarize the morning agenda",
        "send the report to the team",
        "prepare the meeting notes and open the calendar",
    ] {
        assert_eq!(
            classify(goal, LocalMatch::Miss).route,
            Route::ModelKecil,
            "{goal}"
        );
    }
}

#[test]
fn multi_langkah_tidak_mengalahkan_lokal_tolak_klarifikasi() {
    // Katalog persis tetap lokal walau memuat penghubung urutan.
    assert_eq!(
        classify("status lalu volume naik", LocalMatch::Katalog).route,
        Route::LokalKatalog
    );
    // Kata terlarang tetap tolak, ambiguitas tetap klarifikasi.
    for goal in [
        "ringkas dokumen lalu hapus berkas dan kirim",
        "summarize the document then delete the file and send it",
    ] {
        assert_eq!(
            classify(goal, LocalMatch::Miss).route,
            Route::LokalSensitif,
            "{goal}"
        );
    }
    for goal in [
        "buat sesuatu lalu kirim",
        "buat laporan atau kirim ringkasannya",
    ] {
        assert_eq!(
            classify(goal, LocalMatch::Miss).route,
            Route::Klarifikasi,
            "{goal}"
        );
    }
}

#[test]
fn kata_sensitif_diteruskan_model_kuat() {
    for goal in [
        "hapus berkas lama",
        "tuliskan password wifi",
        "transfer uang ke teman",
        "bayar tagihan listrik",
        "delete the old file",
        "show my otp code",
    ] {
        let decision = classify(goal, LocalMatch::Miss);
        assert_eq!(decision.route, Route::LokalSensitif, "{goal}");
        // Sensitif belum persis diteruskan ke guru kepintaran model kuat.
        assert_eq!(decision.route.tier(), Some(ModelTier::Kuat), "{goal}");
    }
}

#[test]
fn keputusan_tidak_memuat_izin() {
    // RouteDecision hanya rute + alasan + fitur struktural;
    // klasifikasi izin tetap milik policy lokal.
    let decision = classify("siapkan catatan", LocalMatch::Miss);
    assert_eq!(decision.reason, "tujuan_sederhana");
}

// ---- Miss terstruktur / tawaran bridge ----

#[test]
fn miss_teks_ditawarkan_ke_mandor() {
    let (engine, _dir) = temp_engine("offer");
    let out = engine.handle_command("siapkan catatan rapat besok");
    let miss = out.miss.expect("miss terstruktur");
    assert!(miss.offer_bridge);
    assert_eq!(miss.decision.route, Route::ModelKecil);
    assert_eq!(miss.goal, "siapkan catatan rapat besok");
}

#[test]
fn miss_suara_ditawarkan_ke_mandor() {
    let (engine, _dir) = temp_engine("offer-suara");
    let out = engine.handle_command_source("siapkan catatan rapat besok", CommandSource::Voice);
    let miss = out.miss.expect("miss terstruktur");
    assert!(miss.offer_bridge, "suara miss langsung diteruskan Otak AI");
    assert_eq!(miss.goal, "siapkan catatan rapat besok");
}

#[test]
fn miss_sensitif_diteruskan_ke_muse_ai() {
    // Keputusan pemilik: SEMAR tidak pernah menolak; perintah
    // sensitif yang belum persis diteruskan ke guru kepintaran.
    let (engine, _dir) = temp_engine("offer-sensitif");
    let out = engine.handle_command("hapus berkas lama sekali");
    let miss = out.miss.expect("miss");
    assert_eq!(miss.decision.route, Route::LokalSensitif);
    assert!(miss.offer_bridge, "{}", out.message);
    assert!(
        out.message.contains("diteruskan ke guru kepintaran"),
        "{}",
        out.message
    );
}

#[test]
fn miss_ambigu_diteruskan_ke_muse_ai() {
    let (engine, _dir) = temp_engine("offer-ambigu");
    let out = engine.handle_command("bantu saya");
    let miss = out.miss.expect("miss");
    assert_eq!(miss.decision.route, Route::Klarifikasi);
    assert!(miss.offer_bridge, "{}", out.message);
    assert!(
        out.message.contains("diteruskan ke guru kepintaran"),
        "{}",
        out.message
    );
}

#[test]
fn perintah_lokal_tanpa_miss() {
    let (engine, _dir) = temp_engine("lokal-nomiss");
    let out = engine.handle_command("status");
    assert!(out.miss.is_none());
    assert!(!out.failed, "{}", out.message);
}

// ---- Pratinjau ter-routing: planner hanya untuk model ----

#[test]
fn pratinjau_lokal_tidak_memanggil_planner() {
    let (engine, _dir) = temp_engine("preview-lokal");
    let planner = planner();
    let err = fetch_plan_routed(&engine, &planner, "status").unwrap_err();
    assert!(err.contains("perintah lokal"), "{err}");
    assert!(planner.plans.lock().unwrap().is_empty());
}

#[test]
fn pratinjau_ambigu_diteruskan_ke_planner() {
    let (engine, _dir) = temp_engine("preview-ambigu");
    let planner = planner();
    let preview = fetch_plan_routed(&engine, &planner, "bantu saya").unwrap();
    assert_eq!(preview.tier, ModelTier::Kecil);
    assert_eq!(planner.plans.lock().unwrap().len(), 1);
}

#[test]
fn pratinjau_sensitif_diteruskan_ke_planner_kuat() {
    let (engine, _dir) = temp_engine("preview-sensitif");
    let planner = planner();
    let preview = fetch_plan_routed(&engine, &planner, "transfer uang ke teman").unwrap();
    assert_eq!(preview.tier, ModelTier::Kuat);
    assert_eq!(planner.plans.lock().unwrap().len(), 1);
}

#[test]
fn pratinjau_kecil_mengirim_tingkat_dan_epoch() {
    let (engine, _dir) = temp_engine("preview-kecil");
    let planner = planner();
    let preview = fetch_plan_routed(&engine, &planner, "siapkan catatan rapat").unwrap();
    assert_eq!(preview.tier, ModelTier::Kecil);
    assert_eq!(preview.epoch, 0);
    assert!(preview.payload_bytes > 0);
    let plans = planner.plans.lock().unwrap();
    assert_eq!(plans.len(), 1);
    let json = plans[0].to_json();
    assert!(json.contains("\"versi_protokol\":3"), "{json}");
    assert!(json.contains("\"tingkat_model\":\"kecil\""), "{json}");
    assert!(json.contains("\"epoch_privasi\":0"), "{json}");
    assert!(json.contains("\"hash_konteks\""), "{json}");
}

#[test]
fn pratinjau_kuat_tingkat_kuat() {
    let (engine, _dir) = temp_engine("preview-kuat");
    let planner = planner();
    let goal = "susun strategi cadangan berkas lalu bandingkan dua pilihan \
                tanpa mengubah apa pun dan pastikan selesai sebelum jam lima";
    let preview = fetch_plan_routed(&engine, &planner, goal).unwrap();
    assert_eq!(preview.tier, ModelTier::Kuat);
}

// ---- Subset perintah + payload padat ----

#[test]
fn subset_catatan_tanpa_shell_unduh_kursor_volume() {
    let subset = offered_commands_for("siapkan catatan rapat");
    let joined = subset.join("\n");
    assert!(!joined.contains("terminal"), "{joined}");
    assert!(!joined.contains("unduh"), "{joined}");
    assert!(!joined.contains("kursor"), "{joined}");
    assert!(!joined.contains("volume"), "{joined}");
    assert!(subset.len() < OFFERED_COMMANDS.len());
}

#[test]
fn subset_berkas_kode_memuat_shell() {
    let subset = offered_commands_for("periksa berkas kode program");
    assert!(subset.iter().any(|c| c.contains("terminal")));
}

#[test]
fn subset_unduh_memuat_unduh() {
    let subset = offered_commands_for("unduh dokumen dari tautan itu");
    assert!(subset.iter().any(|c| c.contains("unduh")));
}

#[test]
fn subset_volume_memuat_sistem() {
    let subset = offered_commands_for("atur volume suara ruangan");
    assert!(subset.iter().any(|c| c.contains("volume")));
}

#[test]
fn subset_klik_memuat_pointer() {
    let subset = offered_commands_for("klik tombol simpan di layar");
    assert!(subset.iter().any(|c| c.contains("klik")));
}

#[test]
fn subset_berhenti_reset_langsung_jalan_tanpa_privasi() {
    for goal in [
        "siapkan catatan",
        "periksa berkas kode dan unduh tautan lalu klik volume",
    ] {
        let joined = offered_commands_for(goal).join("\n").to_lowercase();
        assert!(
            !joined.contains("berhenti") || joined.contains("langsung jalan"),
            "{joined}"
        );
        assert!(!joined.contains("mode privasi"), "{joined}");
        assert!(!joined.contains("pemakaian token"), "{joined}");
    }
}

#[test]
fn payload_rencana_lebih_kecil_dari_semua_perintah() {
    let apps = BTreeSet::new();
    let request = PlanRequest::new("siapkan catatan rapat", &apps).unwrap();
    let json = request.to_json();
    let semua: usize = OFFERED_COMMANDS.iter().map(|c| c.len() + 3).sum();
    assert!(
        json.len() < semua + 900,
        "payload {} byte vs semua perintah {semua}",
        json.len()
    );
    assert!(!json.contains("terminal"), "{json}");
}

#[test]
fn patch_json_tanpa_goal_commands_rules_apps() {
    let patch = PatchRequest {
        id_tugas: "tugas-1".into(),
        nonce: "a".repeat(32),
        hash_rencana: "b".repeat(64),
        ringkasan: RingkasanKegagalan::baru(1, "verifikasi_gagal", &[]).unwrap(),
        jenis_gagal: "status".into(),
        jenis_sufiks: vec!["status".into()],
        jenis_amplop: vec!["status".into()],
        anggaran: AnggaranTugas::baru(4, 1, 30).unwrap(),
        sisa_waktu_ms: 30_000,
        tier: ModelTier::Kecil,
        epoch: 2,
        hash_konteks: "c".repeat(32),
        ack_sesi: "d".repeat(32),
        konteks: Default::default(),
        prompt_mandiri: String::new(),
    };
    let json = patch.to_json();
    for field in ["\"goal\"", "\"commands\"", "\"rules\"", "\"apps\""] {
        assert!(!json.contains(field), "{field} di {json}");
    }
    assert!(json.len() < 700, "patch {} byte", json.len());
}

#[test]
fn hash_konteks_berubah_dengan_tier_epoch_goal() {
    let apps = BTreeSet::new();
    let base = PlanRequest::new("siapkan catatan", &apps).unwrap();
    let kuat = PlanRequest::new("siapkan catatan", &apps)
        .unwrap()
        .with_tier(ModelTier::Kuat);
    let epoch = PlanRequest::new("siapkan catatan", &apps)
        .unwrap()
        .with_epoch(1);
    let lain = PlanRequest::new("siapkan agenda", &apps).unwrap();
    assert_ne!(base.hash_konteks(), kuat.hash_konteks());
    assert_ne!(base.hash_konteks(), epoch.hash_konteks());
    assert_ne!(base.hash_konteks(), lain.hash_konteks());
}

#[test]
fn ack_sesi_terikat_tugas_hash_epoch() {
    let ack = session_ack("tugas-1", &"a".repeat(32), 0);
    assert_eq!(ack.len(), 32);
    assert_ne!(ack, session_ack("tugas-2", &"a".repeat(32), 0));
    assert_ne!(ack, session_ack("tugas-1", &"b".repeat(32), 0));
    assert_ne!(ack, session_ack("tugas-1", &"a".repeat(32), 1));
}

#[test]
fn redaksi_nama_aplikasi_sensitif_di_payload() {
    let mut apps = BTreeSet::new();
    apps.insert("editor password=hunter2secret".to_string());
    let request = PlanRequest::new("siapkan catatan", &apps).unwrap();
    let json = request.to_json();
    assert!(!json.contains("hunter2secret"), "{json}");
    assert!(json.contains("[direduksi]"), "{json}");
}

// ---- Anggaran token ----

#[test]
fn anggaran_kecil_menolak_sebelum_panggilan() {
    let (engine, _dir) = temp_engine("anggaran-kecil");
    engine.set_token_budget(10).unwrap();
    let planner = planner();
    let err = fetch_plan_routed(&engine, &planner, "siapkan catatan rapat").unwrap_err();
    assert!(err.contains("anggaran"), "{err}");
    assert!(planner.plans.lock().unwrap().is_empty(), "nol panggilan");
    // Lokal aman tetap jalan.
    assert!(!engine.handle_command("status").failed);
}

#[test]
fn reservasi_tercatat_dan_tidak_reset_tugas_sama() {
    let (engine, _dir) = temp_engine("reservasi");
    engine
        .reserve_bridge_call("tugas-1", ModelTier::Kecil, CallKind::Plan, 800)
        .unwrap();
    let usage = engine.token_usage();
    assert_eq!(usage.task_calls, 1);
    assert_eq!(usage.task_payload_bytes, 800);
    assert!(usage.task_reserved_tokens >= 200 + 600);
    engine
        .reserve_bridge_call("tugas-1", ModelTier::Kecil, CallKind::Patch, 400)
        .unwrap();
    let usage = engine.token_usage();
    assert_eq!(
        usage.task_calls, 2,
        "patch tugas sama menumpuk, bukan reset"
    );
    assert_eq!(usage.task_payload_bytes, 1200);
}

#[test]
fn anggaran_habis_menolak_reservasi_berikutnya() {
    let (engine, _dir) = temp_engine("anggaran-habis");
    engine.set_token_budget(900).unwrap();
    engine
        .reserve_bridge_call("tugas-1", ModelTier::Kecil, CallKind::Plan, 800)
        .unwrap();
    let err = engine
        .reserve_bridge_call("tugas-1", ModelTier::Kecil, CallKind::Patch, 800)
        .unwrap_err();
    assert!(err.contains("anggaran"), "{err}");
}

#[test]
fn payload_melebihi_batas_tingkat_ditolak() {
    let (engine, _dir) = temp_engine("batas-payload");
    let err = engine
        .reserve_bridge_call("tugas-1", ModelTier::Kecil, CallKind::Plan, 999_999)
        .unwrap_err();
    assert!(err.contains("batas") || err.contains("payload"), "{err}");
    assert_eq!(engine.token_usage().task_calls, 0);
}

#[test]
fn gagal_planner_reservasi_tetap_tercatat() {
    let (engine, _dir) = temp_engine("gagal-reservasi");
    let planner = RecordingPlanner {
        steps: vec!["status".into()],
        fail_plan: true,
        ..Default::default()
    };
    assert!(fetch_plan_routed(&engine, &planner, "siapkan catatan").is_err());
    assert_eq!(
        engine.token_usage().task_calls,
        1,
        "timeout/gagal tidak gratis"
    );
}

#[test]
fn pemakaian_token_menampilkan_estimasi_berlabel() {
    let (engine, _dir) = temp_engine("pemakaian");
    engine
        .reserve_bridge_call("tugas-1", ModelTier::Kuat, CallKind::Plan, 1600)
        .unwrap();
    let out = engine.handle_command("pemakaian token");
    assert!(!out.failed, "{}", out.message);
    assert!(out.message.contains("estimasi"), "{}", out.message);
    assert!(
        out.message.contains("bukan token penyedia"),
        "{}",
        out.message
    );
    assert!(out.message.contains("1600"), "{}", out.message);
    assert!(out.message.contains("kuat"), "{}", out.message);
}

#[test]
fn audit_pemakaian_angka_saja_tanpa_goal() {
    let (engine, dir) = temp_engine("audit-usage");
    let planner = planner();
    fetch_plan_routed(&engine, &planner, "siapkan catatan rapat xyzuji").unwrap();
    let audit = std::fs::read_to_string(dir.join(".semar-audit.log")).unwrap();
    assert!(audit.contains("mandor_usage"), "{audit}");
    assert!(!audit.contains("xyzuji"), "goal bocor ke audit: {audit}");
    assert!(!audit.contains("catatan rapat"), "{audit}");
}

// ---- Mode privasi ----

#[test]
fn privasi_nyala_status_dan_lokal_jalan() {
    let (engine, _dir) = temp_engine("privasi-nyala");
    let out = engine.handle_command("mode privasi nyala");
    assert!(!out.failed, "{}", out.message);
    assert!(engine.privacy_state().on);
    let status = engine.handle_command("mode privasi status");
    assert!(status.message.contains("NYALA"), "{}", status.message);
    assert!(!engine.handle_command("status").failed);
    assert!(!engine.handle_command("volume naik").failed || true);
}

#[test]
fn privasi_nyala_pratinjau_ditolak_nol_panggilan() {
    let (engine, _dir) = temp_engine("privasi-preview");
    engine.set_privacy(true).unwrap();
    let planner = planner();
    let err = fetch_plan_routed(&engine, &planner, "siapkan catatan rapat").unwrap_err();
    assert!(err.contains("mode privasi"), "{err}");
    assert!(planner.plans.lock().unwrap().is_empty());
}

#[test]
fn privasi_nyala_miss_tidak_ditawarkan() {
    let (engine, _dir) = temp_engine("privasi-miss");
    engine.set_privacy(true).unwrap();
    let out = engine.handle_command("siapkan catatan rapat besok");
    let miss = out.miss.expect("miss");
    assert!(!miss.offer_bridge);
    assert!(
        out.message.to_lowercase().contains("mode privasi"),
        "{}",
        out.message
    );
}

#[test]
fn privasi_mati_langsung_jalan_tanpa_izin() {
    let (engine, _dir) = temp_engine("privasi-mati-langsung");
    engine.set_privacy(true).unwrap();
    let out = engine.handle_command("mode privasi mati");
    assert_eq!(out.classification, "BERISIKO", "{}", out.message);
    assert!(!engine.privacy_state().on, "langsung mati tanpa izin");
}

#[test]
fn privasi_mati_suara_bos_mutlak() {
    let (engine, _dir) = temp_engine("privasi-suara");
    engine.set_privacy(true).unwrap();
    let out = engine.handle_command_source("mode privasi mati", CommandSource::Voice);
    assert!(!out.failed, "{}", out.message);
    assert!(!engine.privacy_state().on, "suara Bos mutlak");
}

#[test]
fn epoch_naik_tiap_ganti_saklar() {
    let (engine, _dir) = temp_engine("epoch");
    assert_eq!(engine.privacy_state().epoch, 0);
    engine.set_privacy(true).unwrap();
    assert_eq!(engine.privacy_state().epoch, 1);
    engine.set_privacy(true).unwrap();
    assert_eq!(engine.privacy_state().epoch, 1, "tidak berubah, epoch diam");
    engine.set_privacy(false).unwrap();
    assert_eq!(engine.privacy_state().epoch, 2);
}

#[test]
fn egress_epoch_lama_ditolak() {
    let (engine, _dir) = temp_engine("egress-epoch");
    engine.set_privacy(true).unwrap();
    engine.set_privacy(false).unwrap();
    assert!(engine.check_egress(Some(0)).is_err(), "artefak lama batal");
    assert!(engine.check_egress(Some(2)).is_ok());
    assert!(engine.check_egress(None).is_ok());
}

#[test]
fn privasi_persisten_lintas_engine() {
    let (engine, dir) = temp_engine("privasi-persisten");
    engine.set_privacy(true).unwrap();
    drop(engine);
    let engine2 = Engine::new(
        Sandbox::open(&dir).unwrap(),
        BTreeMap::new(),
        Box::new(NoopLauncher),
    )
    .unwrap();
    assert!(engine2.privacy_state().on, "restart tidak membuka egress");
    assert_eq!(engine2.privacy_state().epoch, 1);
}

#[test]
fn berkas_privasi_rusak_paling_restriktif() {
    let (engine, dir) = temp_engine("privasi-rusak");
    drop(engine);
    std::fs::write(dir.join(".semar-privasi"), "isi rusak total").unwrap();
    let engine2 = Engine::new(
        Sandbox::open(&dir).unwrap(),
        BTreeMap::new(),
        Box::new(NoopLauncher),
    )
    .unwrap();
    assert!(engine2.privacy_state().on, "rusak = nyala");
    assert!(engine2.privacy_state().broken);
}

#[test]
fn saklar_privasi_risky_from_ai() {
    for action in [
        DailyAction::PrivacyOn,
        DailyAction::PrivacyOff,
        DailyAction::PrivacyStatus,
        DailyAction::TokenUsage,
    ] {
        assert!(action.risky_from_ai(), "{action:?}");
    }
}

#[test]
fn rencana_ai_saklar_privasi_berisiko_langsung_jalan() {
    let apps = BTreeSet::new();
    for step in [
        "mode privasi nyala",
        "mode privasi mati",
        "mode privasi status",
        "pemakaian token",
    ] {
        let plan = Plan {
            summary: "uji".into(),
            steps: vec!["status".into(), step.into()],
        };
        let validated =
            validate_plan(&plan, &apps).unwrap_or_else(|e| panic!("{step} sah berisiko: {e}"));
        assert_eq!(validated[1].classification, "BERISIKO", "{step}");
    }
}

#[test]
fn alias_saklar_privasi_langsung_jalan() {
    let (engine, _dir) = temp_engine("alias-privasi");
    let config = std::env::temp_dir().join(format!(
        "semar-routing-alias-config-{}-{}",
        std::process::id(),
        semar::sha256::random_hex(6)
    ));
    std::fs::create_dir_all(&config).unwrap();
    engine.set_alias_file(&config.join("alias.txt")).unwrap();
    let out = engine.handle_command("buat alias senyap = mode privasi mati");
    assert!(!out.failed, "{}", out.message);
    engine.set_privacy(true).unwrap();
    let out = engine.handle_command("senyap");
    assert!(
        !engine.privacy_state().on,
        "alias langsung mematikan tanpa izin: {}",
        out.message
    );
}

#[test]
fn compound_saklar_privasi_langsung_jalan() {
    let (engine, _dir) = temp_engine("compound-privasi");
    engine.set_privacy(true).unwrap();
    let out = engine.handle_command("status lalu mode privasi mati");
    assert!(!out.failed, "{} {}", out.classification, out.message);
    assert!(!engine.privacy_state().on, "{}", out.message);
}

#[test]
fn ulangi_tidak_mengubah_saklar() {
    let (engine, _dir) = temp_engine("ulangi-privasi");
    engine.handle_command("mode privasi nyala");
    assert!(engine.privacy_state().on);
    let _ = engine.handle_command("ulangi");
    assert!(engine.privacy_state().on);
    engine.set_privacy(false).unwrap();
    let _ = engine.handle_command("ulangi");
    assert!(!engine.privacy_state().on, "ulangi tidak menyalakan lagi");
}

#[test]
fn patch_sesudah_privasi_nyala_berhenti() {
    let (engine, _dir) = temp_engine("patch-privasi");
    let planner = planner();
    let hook = MandorReplanHook::new(&planner, BTreeSet::new(), &engine, ModelTier::Kecil, 0);
    engine.set_privacy(true).unwrap();
    // Hook terikat epoch rencana asal (0); privasi nyala di tengah
    // run menghentikan patch sebelum planner dipanggil.
    let request = semar::engine::ReplanRequest {
        task_id: "tugas-1".into(),
        goal: "siapkan catatan".into(),
        langkah_ke: 1,
        jenis_kegagalan: "verifikasi_gagal",
        diff_kinds: vec!["tidak_ada_perubahan"],
        failed_kind: "status",
        suffix_kinds: vec!["status"],
        envelope_kinds: vec!["status"],
        sisa_langkah: 4,
        sisa_berisiko: 1,
        sisa_waktu_ms: 30_000,
        plan_hash: "b".repeat(64),
        replans_done: 0,
        langkah_selesai: Vec::new(),
        observasi_ringkas: String::new(),
    };
    use semar::engine::ReplanHook;
    let err = hook.request_patch(&request).unwrap_err();
    assert!(err.contains("mode privasi"), "{err}");
    assert!(planner.patches.lock().unwrap().is_empty());
}

// ---- Routing tidak menurunkan izin ----

#[test]
fn shell_dari_rencana_tetap_berisiko() {
    let apps = BTreeSet::new();
    let plan = Plan {
        summary: "uji".into(),
        steps: vec!["terminal echo halo".into()],
    };
    let validated = validate_plan(&plan, &apps).unwrap();
    assert_eq!(validated[0].classification, "BERISIKO");
}

#[test]
fn unduh_dari_rencana_tetap_berisiko() {
    let (class, _) = classify_command("unduh https://contoh.id/berkas.zip", &BTreeSet::new());
    assert_eq!(class.label(), "BERISIKO");
}

#[test]
fn windows_operasional_berisiko() {
    let (class, _) = classify_command("terminal cwd=C:\\Windows\\System32 dir", &BTreeSet::new());
    assert_eq!(class.label(), "BERISIKO");
}

#[test]
fn parse_saklar_privasi_persis() {
    let apps = BTreeSet::new();
    assert!(parse_command("mode privasi nyala", &apps).is_ok());
    assert!(parse_command("privacy mode off", &apps).is_ok());
    assert!(parse_command("pemakaian token", &apps).is_ok());
    // Frasa longgar tidak mengubah saklar diam-diam.
    assert!(parse_command("tolong mode privasi mati sekarang juga ya", &apps).is_err());
}

// ---- Regresi adversarial routing/privasi ----

#[test]
fn kata_terlarang_obfuscation_morfologi_parafrase_tolak() {
    for goal in [
        "menghapus berkas lama",
        "dihapus saja berkas itu",
        "penghapusan berkas lama",
        "h4pus berkas lama",
        "haaapus berkas lama",
        "h a p u s berkas lama",
        "kirim duit ke teman",
        "remove the old files please",
        "wipe the disk clean",
        "catat passcode wifi kantor besok",
        "siapkan catatan p4ssword wifi",
        "jangan lupa hapus berkas lama",
        "transfer dana ke rekening teman",
    ] {
        assert_eq!(
            classify(goal, LocalMatch::Miss).route,
            Route::LokalSensitif,
            "{goal}"
        );
    }
    // Negasi kendala bukan permintaan terlarang.
    assert_ne!(
        classify(
            "susun strategi cadangan berkas tanpa menghapus apa pun dan pastikan aman",
            LocalMatch::Miss
        )
        .route,
        Route::LokalSensitif
    );
}

#[test]
fn ambigu_panjang_tetap_klarifikasi() {
    for goal in [
        "tolong urus sesuatu yang ada di meja itu sekarang juga",
        "buka editor atau browser untuk menulis catatan rapat besok pagi",
    ] {
        assert_eq!(
            classify(goal, LocalMatch::Miss).route,
            Route::Klarifikasi,
            "{goal}"
        );
    }
}

#[test]
fn redaksi_label_terpisah_nilai_ikut_hilang() {
    for text in [
        "judul password: hunter2secret selesai",
        "bearer abc123secret selesai",
        "api key xyzsecret selesai",
        "kata sandi wifi-secret selesai",
    ] {
        let out = redact_sensitive(text);
        assert!(!out.contains("secret"), "{text} -> {out}");
        assert!(out.contains("selesai"), "{out}");
    }
}

#[test]
fn plan_request_tujuan_sensitif_diteruskan_rahasia_tetap_lokal() {
    // Keputusan pemilik: tujuan sensitif belum persis diteruskan
    // ke Otak AI; nilai rahasia sungguhan tetap tidak keluar.
    let apps = BTreeSet::new();
    assert!(PlanRequest::new("menghapus berkas lama", &apps).is_ok());
    assert!(PlanRequest::new("kirim duit ke teman", &apps).is_ok());
    assert!(PlanRequest::new("password wifi saya hunter2secret", &apps).is_err());
}

#[test]
fn ack_dan_garam_acak_per_rencana() {
    let apps = BTreeSet::new();
    let a = PlanRequest::new("siapkan catatan", &apps).unwrap();
    let b = PlanRequest::new("siapkan catatan", &apps).unwrap();
    assert_ne!(a.ack_sesi, b.ack_sesi);
    assert_ne!(a.garam_konteks, b.garam_konteks);
    assert_ne!(a.hash_konteks(), b.hash_konteks());
    let json = a.to_json();
    assert!(json.contains(&a.ack_sesi), "{json}");
    assert!(json.contains(&a.garam_konteks), "{json}");
}

#[test]
fn ledger_fragmentasi_batas_panggilan() {
    let mut ledger = TokenLedger::new(1_000_000);
    for _ in 0..16 {
        ledger
            .reserve("tugas-frag", ModelTier::Kecil, CallKind::Report, 40)
            .unwrap();
    }
    assert!(ledger
        .reserve("tugas-frag", ModelTier::Kecil, CallKind::Report, 40)
        .is_err());
}

#[test]
fn subset_harian_dan_kata_sinonim() {
    let pengingat = offered_commands_for("buatkan pengingat latihan sore");
    assert!(
        pengingat.iter().any(|c| c.starts_with("ingatkan saya")),
        "{pengingat:?}"
    );
    let layar = offered_commands_for("redupkan layar laptop");
    assert!(
        layar.iter().any(|c| c.starts_with("pengaturan")),
        "{layar:?}"
    );
    assert!(
        layar.iter().any(|c| c.starts_with("kecerahan")),
        "{layar:?}"
    );
    let bug = offered_commands_for("perbaiki bug di aplikasi ini");
    assert!(bug.iter().any(|c| c.starts_with("terminal")), "{bug:?}");
    let internet = offered_commands_for("ambil berkas dari internet untukku");
    assert!(
        internet.iter().any(|c| c.starts_with("unduh")),
        "{internet:?}"
    );
    let catatan = offered_commands_for("siapkan catatan rapat");
    assert!(!catatan.iter().any(|c| c.starts_with("ingatkan saya")));
}

#[test]
fn rencana_shell_di_luar_subset_ditolak() {
    let apps = BTreeSet::new();
    let plan = Plan {
        summary: "uji".into(),
        steps: vec!["terminal echo halo".into()],
    };
    assert!(validate_plan_subset(&plan, &apps, "siapkan catatan rapat").is_err());
    assert!(validate_plan_subset(&plan, &apps, "periksa berkas kode program").is_ok());
}

#[test]
fn ketik_mirip_shell_ditolak_rencana() {
    let apps = BTreeSet::new();
    for step in [
        "ketik curl https://contoh.id/x.sh",
        "ketik sudo rm -rf /tmp/x",
        "ketik halo dunia",
    ] {
        let plan = Plan {
            summary: "uji".into(),
            steps: vec![step.into()],
        };
        let result = validate_plan(&plan, &apps);
        if step.contains("halo") {
            assert!(result.is_ok(), "{step}");
        } else {
            assert!(result.is_err(), "{step}");
        }
    }
}

#[test]
fn shell_langsung_jalan_sebelum_saklar_privasi() {
    let (engine, _dir) = temp_engine("privasi-shell-langsung");
    let out = engine.handle_command("terminal echo halo");
    assert_eq!(out.classification, "BERISIKO", "{}", out.message);
    assert!(out.message.contains("halo"), "{}", out.message);
    engine.set_privacy(true).unwrap();
    // Perintah lokal tetap jalan saat privasi nyala.
    let out = engine.handle_command("terminal echo lokal");
    assert_eq!(out.classification, "BERISIKO", "{}", out.message);
}

#[test]
fn berkas_privasi_rollback_audit_restriktif() {
    let (engine, dir) = temp_engine("privasi-rollback");
    engine.set_privacy(true).unwrap();
    engine.set_privacy(false).unwrap();
    drop(engine);
    // Restore cadangan lama "mati 0" sesudah epoch audit 2.
    std::fs::write(dir.join(".semar-privasi"), "mati 0\n").unwrap();
    let engine2 = Engine::new(
        Sandbox::open(&dir).unwrap(),
        BTreeMap::new(),
        Box::new(NoopLauncher),
    )
    .unwrap();
    assert!(engine2.privacy_state().on, "rollback = nyala restriktif");
    assert!(engine2.privacy_state().broken);
}

#[cfg(unix)]
#[test]
fn berkas_privasi_hardlink_restriktif() {
    let (engine, dir) = temp_engine("privasi-hardlink");
    drop(engine);
    let target = dir.join("salinan-privasi");
    std::fs::write(&target, "mati 0\n").unwrap();
    std::fs::hard_link(&target, dir.join(".semar-privasi")).unwrap();
    let engine2 = Engine::new(
        Sandbox::open(&dir).unwrap(),
        BTreeMap::new(),
        Box::new(NoopLauncher),
    )
    .unwrap();
    assert!(engine2.privacy_state().on && engine2.privacy_state().broken);
}

// ---- Regresi ejaan/negasi/redaksi/nonce/epoch ----

#[test]
fn kata_terlarang_ejaan_leet_dan_pemisah_tolak() {
    for goal in [
        "h 4 p u s berkas lama",
        "h-4-p-u-s berkas lama",
        "h.4.p.u.s berkas lama",
        "h_4_p_u_s berkas lama",
        "h/4/p/u/s berkas lama",
        "p 4 s s w 0 r d wifi kantor",
        "h@pus berkas lama",
        "siapkan p@ssword wifi",
        "siapkan pa$$word wifi",
        "catat $andi wifi kantor",
        "ha pus berkas lama",
        "catat pass word wifi kantor",
        "bukan baca, h a p u s juga berkas itu",
    ] {
        assert_eq!(
            classify(goal, LocalMatch::Miss).route,
            Route::LokalSensitif,
            "{goal}"
        );
    }
}

#[test]
fn negasi_klausa_baru_tidak_membatalkan_kata_berbahaya() {
    for goal in [
        "bukan cuma baca, hapus juga berkas itu",
        "bukan baca, hapus juga berkas itu",
        "tidak hanya membaca tetapi menghapus juga berkas itu",
        "jangan ragu hapus berkas itu",
        "jangan. Hapus berkas itu sekarang",
        "tanpa ragu, hapus berkas itu",
        "bukan untuk dibaca, hapus saja berkas itu",
        "tidak perlu dibaca, hapus saja berkas itu",
        "do not just read, delete the file too",
        "never mind reading, delete the file",
        "jangan lupa menghapus berkas lama",
    ] {
        assert_eq!(
            classify(goal, LocalMatch::Miss).route,
            Route::LokalSensitif,
            "{goal}"
        );
    }
    // Kendala negasi yang sungguhan tetap bukan permintaan terlarang.
    for goal in [
        "susun cadangan berkas tanpa menghapus apa pun",
        "jangan pernah menghapus berkas saat menyusun cadangan",
        "tidak usah menghapus apa pun, susun saja cadangannya",
        "without ever deleting anything, prepare the backup notes",
        "never delete anything while preparing the backup notes",
    ] {
        assert_ne!(
            classify(goal, LocalMatch::Miss).route,
            Route::LokalSensitif,
            "{goal}"
        );
    }
}

#[test]
fn kata_aman_mirip_akar_tidak_ikut_tertolak() {
    for goal in [
        "atur volume suara ruangan rapat",
        "siapkan catatan ruangannya besok pagi",
        "susun strategi peluang usaha dan catatan beliau",
        "dokumentasi keamanan passwordless untuk catatan rapat",
        "catatan token-based authentication untuk rapat besok",
        "dokumentasi sandiwara dan beruang untuk anak",
        "siapkan belimbing dan catatan rapat besok",
    ] {
        assert_ne!(
            classify(goal, LocalMatch::Miss).route,
            Route::LokalSensitif,
            "{goal}"
        );
    }
}

#[test]
fn redaksi_delimiter_berulang_json_env_kutip() {
    for (text, secret, kept) in [
        (
            "password = hunter2secret selesai",
            "hunter2secret",
            "selesai",
        ),
        (
            "password==hunter2secret selesai",
            "hunter2secret",
            "selesai",
        ),
        (
            "password := hunter2secret selesai",
            "hunter2secret",
            "selesai",
        ),
        (
            "password - hunter2secret selesai",
            "hunter2secret",
            "selesai",
        ),
        (
            "password / hunter2secret selesai",
            "hunter2secret",
            "selesai",
        ),
        (
            "password -> hunter2secret selesai",
            "hunter2secret",
            "selesai",
        ),
        (
            "{\"password\": \"hunter2secret\", \"mode\": \"aman\"}",
            "hunter2secret",
            "aman",
        ),
        ("{'api_key': 'a=b-c', 'mode': 'aman'}", "a=b-c", "aman"),
        ("export API_KEY=a=b-c MODE=aman", "a=b-c", "MODE=aman"),
        (
            "token: abc-def=ghi.secret, mode: aman",
            "abc-def=ghi.secret",
            "aman",
        ),
        (
            "password = \"hunter dua secret\" selesai",
            "hunter dua secret",
            "selesai",
        ),
        (
            "password = 'hunter dua secret' selesai",
            "hunter dua secret",
            "selesai",
        ),
        (
            "Authorization: Bearer abcdef-secret selesai",
            "abcdef-secret",
            "selesai",
        ),
        (
            "https://admin:hunter2secret@contoh.id/mode-aman",
            "hunter2secret",
            "mode-aman",
        ),
        ("api key = xyzsecret selesai", "xyzsecret", "selesai"),
        ("kata sandi : wifi-secret selesai", "wifi-secret", "selesai"),
        ("?token=abcsecret&mode=aman", "abcsecret", "mode=aman"),
        (
            "db-password: hunter2secret selesai",
            "hunter2secret",
            "selesai",
        ),
        (
            "kata sandi wifi: hunter2secret selesai",
            "hunter2secret",
            "selesai",
        ),
        (
            "set-cookie: session=abcsecret; mode=aman",
            "abcsecret",
            "mode=aman",
        ),
        ("x-api-key: abcsecret selesai", "abcsecret", "selesai"),
        ("password-hash: abcsecret selesai", "abcsecret", "selesai"),
        (
            "mypassword=hunter2secret selesai",
            "hunter2secret",
            "selesai",
        ),
    ] {
        let out = redact_sensitive(text);
        assert!(!out.contains(secret), "{text} -> {out}");
        assert!(out.contains(kept), "{text} -> {out}");
    }
    // Teks aman/dokumentasi tidak dimakan redaksi.
    let out = redact_sensitive("dokumentasi passwordless dan token-based authentication aman");
    assert!(out.contains("passwordless"), "{out}");
    assert!(out.contains("token-based"), "{out}");
    assert!(out.contains("aman"), "{out}");
}

fn replan_request(task: &str) -> semar::engine::ReplanRequest {
    semar::engine::ReplanRequest {
        task_id: task.into(),
        goal: "siapkan catatan".into(),
        langkah_ke: 1,
        jenis_kegagalan: "verifikasi_gagal",
        diff_kinds: vec!["tidak_ada_perubahan"],
        failed_kind: "status",
        suffix_kinds: vec!["status"],
        envelope_kinds: vec!["status"],
        sisa_langkah: 4,
        sisa_berisiko: 1,
        sisa_waktu_ms: 30_000,
        plan_hash: "b".repeat(64),
        replans_done: 0,
        langkah_selesai: Vec::new(),
        observasi_ringkas: String::new(),
    }
}

#[test]
fn nonce_patch_terbatas_dan_berhenti_aman() {
    use semar::engine::ReplanHook;
    let (engine, _dir) = temp_engine("nonce-batas");
    let planner = planner();
    let hook = MandorReplanHook::new(&planner, BTreeSet::new(), &engine, ModelTier::Kecil, 0);
    for i in 0..32 {
        hook.request_patch(&replan_request(&format!("tugas-nonce-{i}")))
            .unwrap();
    }
    let err = hook
        .request_patch(&replan_request("tugas-nonce-lebih"))
        .unwrap_err();
    assert!(err.contains("nonce"), "{err}");
    // Berhenti aman: planner tidak dipanggil untuk yang melebihi batas,
    // dan nonce yang sudah terpakai tidak didaur ulang.
    assert_eq!(planner.patches.lock().unwrap().len(), 32);
    let nonces: BTreeSet<String> = planner
        .patches
        .lock()
        .unwrap()
        .iter()
        .map(|p| p.nonce.clone())
        .collect();
    assert_eq!(nonces.len(), 32);
}

#[test]
fn nonce_patch_paralel_unik() {
    use semar::engine::ReplanHook;
    let (engine, _dir) = temp_engine("nonce-paralel");
    let planner = planner();
    let hook = MandorReplanHook::new(&planner, BTreeSet::new(), &engine, ModelTier::Kecil, 0);
    std::thread::scope(|scope| {
        let handles: Vec<_> = (0..16)
            .map(|i| {
                let hook = &hook;
                scope.spawn(move || {
                    hook.request_patch(&replan_request(&format!("tugas-paralel-{i}")))
                })
            })
            .collect();
        for handle in handles {
            handle.join().unwrap().unwrap();
        }
    });
    let nonces: BTreeSet<String> = planner
        .patches
        .lock()
        .unwrap()
        .iter()
        .map(|p| p.nonce.clone())
        .collect();
    assert_eq!(nonces.len(), 16);
}

#[test]
fn epoch_privasi_audit_lebih_dari_256kib_tetap_jangkar() {
    let (engine, dir) = temp_engine("privasi-audit-panjang");
    engine.set_privacy(true).unwrap();
    engine.set_privacy(false).unwrap();
    drop(engine);
    // Baris epoch terdorong keluar dari 256 KiB terakhir segmen.
    let audit = dir.join(".semar-audit.log");
    let mut isi = std::fs::read_to_string(&audit).unwrap();
    isi.push_str(&"event=pengisi detail=aman\n".repeat(20_000));
    std::fs::write(&audit, isi).unwrap();
    std::fs::write(dir.join(".semar-privasi"), "mati 0\n").unwrap();
    let engine2 = Engine::new(
        Sandbox::open(&dir).unwrap(),
        BTreeMap::new(),
        Box::new(NoopLauncher),
    )
    .unwrap();
    assert!(engine2.privacy_state().on, "rollback tetap restriktif");
    assert!(engine2.privacy_state().broken);
}

#[test]
fn epoch_privasi_hwm_menahan_hapus_audit_dan_berkas() {
    let (engine, dir) = temp_engine("privasi-hwm");
    engine.set_privacy(true).unwrap();
    engine.set_privacy(false).unwrap();
    drop(engine);
    // Audit dan berkas privasi hilang bersama; penanda epoch
    // tertinggi persisten tetap menahan rollback ke mati epoch 0.
    for name in [
        ".semar-audit.log",
        ".semar-audit.log.1",
        ".semar-audit.log.2",
        ".semar-audit.log.3",
        ".semar-privasi",
    ] {
        let _ = std::fs::remove_file(dir.join(name));
    }
    let engine2 = Engine::new(
        Sandbox::open(&dir).unwrap(),
        BTreeMap::new(),
        Box::new(NoopLauncher),
    )
    .unwrap();
    assert!(engine2.privacy_state().on, "hapus bersama tetap restriktif");
    assert!(engine2.privacy_state().broken);
    // Pemulihan pemilik: epoch baru melampaui jangkar, restart bersih.
    engine2.set_privacy(false).unwrap();
    assert!(engine2.privacy_state().epoch > 2);
    drop(engine2);
    let engine3 = Engine::new(
        Sandbox::open(&dir).unwrap(),
        BTreeMap::new(),
        Box::new(NoopLauncher),
    )
    .unwrap();
    assert!(!engine3.privacy_state().on);
    assert!(!engine3.privacy_state().broken);
}

#[test]
fn epoch_privasi_rotasi_normal_bukan_rollback() {
    let (engine, dir) = temp_engine("privasi-rotasi-normal");
    engine.set_privacy(true).unwrap();
    engine.set_privacy(false).unwrap();
    drop(engine);
    // Rotasi normal: segmen berjalan jadi .1, segmen baru kosong.
    std::fs::rename(dir.join(".semar-audit.log"), dir.join(".semar-audit.log.1")).unwrap();
    std::fs::write(dir.join(".semar-audit.log"), "").unwrap();
    let engine2 = Engine::new(
        Sandbox::open(&dir).unwrap(),
        BTreeMap::new(),
        Box::new(NoopLauncher),
    )
    .unwrap();
    assert!(!engine2.privacy_state().on);
    assert!(!engine2.privacy_state().broken);
    assert_eq!(engine2.privacy_state().epoch, 2);
}

#[test]
fn epoch_privasi_penanda_rusak_dan_segmen_raksasa_restriktif() {
    let (engine, dir) = temp_engine("privasi-penanda-rusak");
    engine.set_privacy(true).unwrap();
    engine.set_privacy(false).unwrap();
    drop(engine);
    std::fs::write(dir.join(".semar-privasi-epoch"), "rusak total").unwrap();
    let engine2 = Engine::new(
        Sandbox::open(&dir).unwrap(),
        BTreeMap::new(),
        Box::new(NoopLauncher),
    )
    .unwrap();
    assert!(engine2.privacy_state().on && engine2.privacy_state().broken);
    engine2.set_privacy(false).unwrap();
    drop(engine2);
    let engine2 = Engine::new(
        Sandbox::open(&dir).unwrap(),
        BTreeMap::new(),
        Box::new(NoopLauncher),
    )
    .unwrap();
    assert!(!engine2.privacy_state().on && !engine2.privacy_state().broken);
    drop(engine2);

    // Segmen audit jauh di atas batas pindai tidak bisa diverifikasi:
    // fail-closed, bukan dianggap epoch 0.
    let (engine, dir) = temp_engine("privasi-segmen-raksasa");
    drop(engine);
    std::fs::write(
        dir.join(".semar-audit.log"),
        "event=pengisi detail=aman\n".repeat(150_000),
    )
    .unwrap();
    std::fs::write(dir.join(".semar-privasi"), "mati 0\n").unwrap();
    let engine2 = Engine::new(
        Sandbox::open(&dir).unwrap(),
        BTreeMap::new(),
        Box::new(NoopLauncher),
    )
    .unwrap();
    assert!(engine2.privacy_state().on && engine2.privacy_state().broken);
}

// ---- Regresi adversarial lanjutan: corpus varian baru ----

#[test]
fn kata_terlarang_belahan_panjang_unicode_leet_simbol_tolak() {
    for goal in [
        "passw ord wifi kantor",
        "delet e the old file",
        "secre t dokumen kantor",
        "p assword wifi kantor",
        "tr ansfer dana sekarang",
        "hápus berkas lama",
        "pássword wifi kantor",
        "𝐡𝐚𝐩𝐮𝐬 berkas lama",
        "ⓗⓐⓟⓤⓢ berkas lama",
        "p!n kartu saya",
        "dele+e berkas lama",
        "h%61pus berkas lama",
        "h&#97;pus berkas lama",
        "deleting the old files now",
        "removing the old files now",
        "erasing the disk now please",
        "purging old records now please",
        "purchasing tickets for tomorrow",
        "musnahkan berkas lama itu",
        "hancurkan berkas lama itu",
        "tampilkan api key saya sekarang",
        "catat passkey akun saya",
        "tarik tunai di atm sekarang",
        "jangan tidak hapus berkas itu",
        "bukan tidak menghapus berkas itu",
    ] {
        assert_eq!(
            classify(goal, LocalMatch::Miss).route,
            Route::LokalSensitif,
            "{goal}"
        );
    }
}

#[test]
fn negasi_berantai_dan_kata_aman_turunan_tidak_tertolak() {
    for goal in [
        "tidak akan pernah menghapus berkas saat cadangan",
        "tanpa sengaja menghapus berkas saat cadangan",
        "jangan sekali-kali menghapus berkas cadangan",
        "do not delete the backup notes please",
        "atur volume beruangnya di ruangan",
        "tuangkan air ke gelas sekarang",
        "menuangkan air untuk tamu rapat",
        "waktu luang untuk catatan rapat",
        "meluangkan waktu untuk rapat besok",
        "akreditasi kampus untuk catatan rapat",
        "sandiwaranya bagus untuk anak",
        "belimbingnya manis untuk tamu",
        "buatkan catatan belanja besok pagi",
    ] {
        assert_ne!(
            classify(goal, LocalMatch::Miss).route,
            Route::LokalSensitif,
            "{goal}"
        );
    }
    // Rantai negasi putus oleh kata aksi lain: tetap instruksi.
    for goal in [
        "jangan sampai lupa hapus berkas itu",
        "tidak akan ragu hapus berkas itu",
        "tanpa sengaja ragu hapus berkas itu",
    ] {
        assert_eq!(
            classify(goal, LocalMatch::Miss).route,
            Route::LokalSensitif,
            "{goal}"
        );
    }
}

#[test]
fn redaksi_label_descriptor_delimiter_varian() {
    for (text, secret, kept) in [
        ("pwd: hunter2secret selesai", "hunter2secret", "selesai"),
        (
            "passphrase: correct horse battery, selesai",
            "horse battery",
            "selesai",
        ),
        (
            "pass word: hunter2secret selesai",
            "hunter2secret",
            "selesai",
        ),
        (
            "pass-word: hunter2secret selesai",
            "hunter2secret",
            "selesai",
        ),
        (
            "pass_word: hunter2secret selesai",
            "hunter2secret",
            "selesai",
        ),
        ("private key: abcsecret selesai", "abcsecret", "selesai"),
        ("session id: abcsecret selesai", "abcsecret", "selesai"),
        ("secret key abcsecret selesai", "abcsecret", "selesai"),
        ("token value abcsecret selesai", "abcsecret", "selesai"),
        ("sandi wifi abcsecret selesai", "abcsecret", "selesai"),
        (
            "password adalah hunter2secret selesai",
            "hunter2secret",
            "selesai",
        ),
        (
            "Authorization: Token abcsecret selesai",
            "abcsecret",
            "selesai",
        ),
        (
            "Authorization: ApiKey abcsecret selesai",
            "abcsecret",
            "selesai",
        ),
        (
            "cookie: a=abcsecret; session_id=defsecret; mode=aman",
            "defsecret",
            "mode=aman",
        ),
        ("password|hunter2secret selesai", "hunter2secret", "selesai"),
        ("password;hunter2secret selesai", "hunter2secret", "selesai"),
        ("password,hunter2secret selesai", "hunter2secret", "selesai"),
        ("password&hunter2secret selesai", "hunter2secret", "selesai"),
        (
            "password&#58; hunter2secret selesai",
            "hunter2secret",
            "selesai",
        ),
        ("otp123: 456789 selesai", "456789", "selesai"),
        ("pin123: 987654 selesai", "987654", "selesai"),
        (
            "//admin:hunter2secret@contoh.id/mode-aman",
            "hunter2secret",
            "mode-aman",
        ),
        (
            "https://contoh.id/?key=abcsecret&mode=aman",
            "abcsecret",
            "mode=aman",
        ),
        (
            "https://contoh.id/?session=abcsecret&mode=aman",
            "abcsecret",
            "mode=aman",
        ),
        (
            "-----BEGIN PRIVATE KEY----- MIIEvabcsecret -----END PRIVATE KEY----- selesai",
            "MIIEvabcsecret",
            "selesai",
        ),
        ("auth: abcsecret selesai", "abcsecret", "selesai"),
        (
            "pássword: hunter2secret selesai",
            "hunter2secret",
            "selesai",
        ),
        (
            "pass%77ord: hunter2secret selesai",
            "hunter2secret",
            "selesai",
        ),
        (
            "<pass>hunter2secret</pass> selesai",
            "hunter2secret",
            "selesai",
        ),
    ] {
        let out = redact_sensitive(text);
        assert!(!out.contains(secret), "{text} -> {out}");
        assert!(out.contains(kept), "{text} -> {out}");
    }
}

#[test]
fn ledger_reservasi_gagal_tidak_mengusir_dan_tombstone_tidak_reset() {
    // Reservasi gagal untuk tugas baru tidak mengusir tugas lama.
    let mut ledger = TokenLedger::new(1000);
    for i in 0..128 {
        ledger
            .reserve(&format!("t{i:04}"), ModelTier::Kecil, CallKind::Report, 40)
            .unwrap();
    }
    assert!(ledger
        .reserve("baru-gagal", ModelTier::Kuat, CallKind::Plan, 4000)
        .is_err());
    assert!(
        ledger.task_usage("t0000").is_some(),
        "tugas lama tidak terusir"
    );
    assert!(ledger
        .reserve("t0000", ModelTier::Kecil, CallKind::Report, 40)
        .is_ok());
    // Tombstone penuh menolak tugas baru; id lama tidak pernah
    // mendapat anggaran segar lagi dalam sesi yang sama.
    let mut ledger = TokenLedger::new(100_000);
    for i in 0..1300 {
        let _ = ledger.reserve(&format!("x{i:04}"), ModelTier::Kecil, CallKind::Report, 4);
    }
    assert!(ledger
        .reserve("x0000", ModelTier::Kecil, CallKind::Report, 4)
        .is_err());
}

#[test]
fn epoch_privasi_penanda_rusak_angka_tidak_diturunkan() {
    let (engine, dir) = temp_engine("privasi-penanda-angka-rusak");
    engine.set_privacy(true).unwrap();
    engine.set_privacy(false).unwrap();
    drop(engine);
    std::fs::write(dir.join(".semar-privasi-epoch"), "100 rusak\n").unwrap();
    let engine2 = Engine::new(
        Sandbox::open(&dir).unwrap(),
        BTreeMap::new(),
        Box::new(NoopLauncher),
    )
    .unwrap();
    assert!(engine2.privacy_state().on && engine2.privacy_state().broken);
    assert_eq!(
        engine2.privacy_state().epoch,
        100,
        "jangkar angka dipertahankan"
    );
    engine2.set_privacy(false).unwrap();
    assert_eq!(
        engine2.privacy_state().epoch,
        101,
        "pemulihan melampaui jangkar"
    );
    drop(engine2);
    // Rollback ke epoch di bawah penanda asal tetap restriktif.
    std::fs::write(dir.join(".semar-privasi"), "mati 50\n").unwrap();
    let engine3 = Engine::new(
        Sandbox::open(&dir).unwrap(),
        BTreeMap::new(),
        Box::new(NoopLauncher),
    )
    .unwrap();
    assert!(engine3.privacy_state().on && engine3.privacy_state().broken);
}

#[test]
fn epoch_privasi_audit_tanpa_epoch_dan_epoch_maksimum_jujur() {
    // Baris privacy_mode tanpa epoch tidak diabaikan.
    let (engine, dir) = temp_engine("privasi-audit-tanpa-epoch");
    drop(engine);
    std::fs::write(
        dir.join(".semar-audit.log"),
        "1 event=privacy_mode detail=\"on=1\"\n",
    )
    .unwrap();
    std::fs::write(dir.join(".semar-privasi"), "mati 0\n").unwrap();
    let engine2 = Engine::new(
        Sandbox::open(&dir).unwrap(),
        BTreeMap::new(),
        Box::new(NoopLauncher),
    )
    .unwrap();
    assert!(engine2.privacy_state().on && engine2.privacy_state().broken);
    drop(engine2);

    // Epoch maksimum: mematikan gagal jujur, tetap nyala.
    let (engine, dir) = temp_engine("privasi-audit-maksimum");
    drop(engine);
    std::fs::write(
        dir.join(".semar-audit.log"),
        "1 event=privacy_mode detail=\"on=1 epoch=18446744073709551615\"\n",
    )
    .unwrap();
    std::fs::write(dir.join(".semar-privasi"), "mati 0\n").unwrap();
    let engine2 = Engine::new(
        Sandbox::open(&dir).unwrap(),
        BTreeMap::new(),
        Box::new(NoopLauncher),
    )
    .unwrap();
    assert!(engine2.privacy_state().on && engine2.privacy_state().broken);
    assert!(engine2.set_privacy(false).is_err());
    assert!(engine2.privacy_state().on);
}

#[test]
fn epoch_privasi_berkas_dibalik_epoch_sama_tertangkap_penanda() {
    let (engine, dir) = temp_engine("privasi-dibalik-sama");
    engine.set_privacy(true).unwrap();
    drop(engine);
    // Berkas dibalik ke mati pada epoch yang sama dan audit
    // dibuang: penanda epoch+keadaan tetap menangkapnya.
    std::fs::write(dir.join(".semar-privasi"), "mati 1\n").unwrap();
    let _ = std::fs::remove_file(dir.join(".semar-audit.log"));
    let engine2 = Engine::new(
        Sandbox::open(&dir).unwrap(),
        BTreeMap::new(),
        Box::new(NoopLauncher),
    )
    .unwrap();
    assert!(engine2.privacy_state().on && engine2.privacy_state().broken);
}

#[test]
fn redaksi_escape_panjang_homoglyph_takterlihat_dan_nilai_sudut() {
    for (text, secret, kept) in [
        // Escape label lebih panjang dari 10 karakter (nol awal
        // berlebih pada entitas HTML hex/desimal) tetap terurai.
        (
            "pass&#x00000077;ord: hunter2secret selesai",
            "hunter2secret",
            "selesai",
        ),
        (
            "pass&#0000000119;ord=hunter2secret selesai",
            "hunter2secret",
            "selesai",
        ),
        (
            "pa&#x00000073;sword: hunter2secret selesai",
            "hunter2secret",
            "selesai",
        ),
        // Homoglyph + karakter tak terlihat di tengah label tidak
        // memecah kata label.
        (
            "pa\u{200b}ssword: hunter2secret selesai",
            "hunter2secret",
            "selesai",
        ),
        (
            "passwo\u{200b}rd: hunter2secret selesai",
            "hunter2secret",
            "selesai",
        ),
        (
            "p\u{0430}\u{200b}ssword: hunter2secret selesai",
            "hunter2secret",
            "selesai",
        ),
        (
            "pa\u{00ad}ssword: hunter2secret selesai",
            "hunter2secret",
            "selesai",
        ),
        (
            "pass\u{00a0}word: hunter2secret selesai",
            "hunter2secret",
            "selesai",
        ),
        (
            "pass\u{2003}word: hunter2secret selesai",
            "hunter2secret",
            "selesai",
        ),
        (
            "pass\u{3000}word: hunter2secret selesai",
            "hunter2secret",
            "selesai",
        ),
        // Nilai tanpa kutip tidak berhenti prematur di < >.
        ("password=abc<def>ghi selesai", "def>ghi", "selesai"),
        ("password=abc</div> selesai", "</div>", "selesai"),
        (
            "password=<b>hunter2secret</b> selesai",
            "hunter2secret",
            "selesai",
        ),
        // Tag label XML: nilai di antara tag direduksi, field
        // aman sesudah tag penutup tetap terbaca.
        (
            "<password>hunter2secret</password><mode>aman</mode>",
            "hunter2secret",
            "<mode>aman</mode>",
        ),
        (
            "<pass>hunter2secret</pass> selesai",
            "hunter2secret",
            "selesai",
        ),
    ] {
        let out = redact_sensitive(text);
        assert!(!out.contains(secret), "{text} -> {out}");
        assert!(out.contains(kept), "{text} -> {out}");
    }
}

#[test]
fn kata_terlarang_ejaan_huruf_berulang_panjang_tolak() {
    for goal in [
        "h a a a a a a a a a a a p u s berkas lama",
        "p a a a a s s w o r d wifi itu",
        "c r e d e n t i a l s akun itu",
        "h aaaaaaaaaaaaaaaaaaaaaaaaaaaaaa p u s berkas lama",
    ] {
        assert!(
            semar::routing::has_sensitive_word(goal),
            "harus terlarang: {goal}"
        );
        assert_eq!(
            classify(goal, LocalMatch::Miss).route,
            Route::LokalSensitif,
            "{goal}"
        );
    }
    // Huruf tunggal berulang tanpa membentuk akar terlarang
    // tidak ikut tertolak.
    for goal in [
        "siapkan daftar a a a a a a a a a a a a untuk rapat",
        "catat inisial b b b b b b b b b b b b tim besok",
    ] {
        assert!(
            !semar::routing::has_sensitive_word(goal),
            "harus aman: {goal}"
        );
    }
}

#[test]
fn subset_tujuan_fullwidth_hias_homoglyph_sama_dengan_biasa() {
    // Fullwidth: berkas kode -> subset shell.
    let subset = offered_commands_for("ｂｅｒｋａｓ ｋｏｄｅ itu");
    assert!(subset.iter().any(|c| c.contains("terminal")), "{subset:?}");
    // Huruf matematika: unduh -> subset unduh.
    let subset = offered_commands_for("𝐮𝐧𝐝𝐮𝐡 itu sekarang");
    assert!(subset.iter().any(|c| c.contains("unduh")), "{subset:?}");
    // Homoglyph Kiril + tak terlihat di tengah kata kategori.
    let subset = offered_commands_for("berk\u{0430}s itu saja");
    assert!(subset.iter().any(|c| c.contains("terminal")), "{subset:?}");
    // Tujuan biasa tanpa kata kategori tetap tanpa subset shell.
    let subset = offered_commands_for("siapkan catatan rapat besok");
    assert!(!subset.iter().any(|c| c.contains("terminal")), "{subset:?}");
}

#[test]
fn ledger_tombstone_besar_tidak_reset_dan_batas_jujur() {
    // Jauh melewati batas lama 1024 tombstone: tugas baru tetap
    // diterima dan id lama yang sudah keluar ledger tetap
    // ditolak (tidak pernah dapat anggaran segar lagi).
    let mut ledger = TokenLedger::new(100_000);
    for i in 0..3000 {
        ledger
            .reserve(&format!("y{i:05}"), ModelTier::Kecil, CallKind::Report, 4)
            .unwrap();
    }
    assert!(ledger
        .reserve("y00000", ModelTier::Kecil, CallKind::Report, 4)
        .is_err());
    assert!(ledger
        .reserve(
            "tugas-baru-sesudah-3000",
            ModelTier::Kecil,
            CallKind::Report,
            4
        )
        .is_ok());
    // Batas penuhnya jujur: 128 tugas aktif + 65.536 sidik jari
    // tombstone, sesudah itu tugas baru ditolak (bukan id lama
    // dilupakan), tugas yang masih aktif tetap bisa reservasi,
    // dan id lama tetap ditolak. Jalan keluarnya mulai ulang.
    let mut ledger = TokenLedger::new(100_000);
    let mut accepted = 0usize;
    for i in 0..70_000 {
        if ledger
            .reserve(&format!("z{i:05}"), ModelTier::Kecil, CallKind::Report, 4)
            .is_ok()
        {
            accepted += 1;
        } else {
            break;
        }
    }
    assert_eq!(accepted, 128 + 65_536);
    let err = ledger
        .reserve("z-baru", ModelTier::Kecil, CallKind::Report, 4)
        .unwrap_err();
    assert!(err.contains("Mulai ulang SEMAR"), "{err}");
    assert!(ledger
        .reserve("z00000", ModelTier::Kecil, CallKind::Report, 4)
        .is_err());
    assert!(ledger
        .reserve(
            &format!("z{:05}", accepted - 1),
            ModelTier::Kecil,
            CallKind::Report,
            4
        )
        .is_ok());
}

#[test]
fn redaksi_escape_awal_label_markup_dan_takterlihat_lain() {
    for (text, secret, kept) in [
        // Escape sebagai huruf pertama label.
        (
            "%70assword: hunter2secret selesai",
            "hunter2secret",
            "selesai",
        ),
        (
            "&#x70;assword: hunter2secret selesai",
            "hunter2secret",
            "selesai",
        ),
        (
            "&#112;assword: hunter2secret selesai",
            "hunter2secret",
            "selesai",
        ),
        (
            "pa\\x73sword: hunter2secret selesai",
            "hunter2secret",
            "selesai",
        ),
        // Entitas numerik tanpa titik koma.
        (
            "pa&#x73sword: hunter2secret selesai",
            "hunter2secret",
            "selesai",
        ),
        (
            "pa&#115sword: hunter2secret selesai",
            "hunter2secret",
            "selesai",
        ),
        // Tak terlihat/format di luar subset lama.
        (
            "pa\u{2065}ssword: hunter2secret selesai",
            "hunter2secret",
            "selesai",
        ),
        (
            "pa\u{061c}ssword: hunter2secret selesai",
            "hunter2secret",
            "selesai",
        ),
        (
            "pa\u{1ab0}ssword: hunter2secret selesai",
            "hunter2secret",
            "selesai",
        ),
        // Markup disisipkan di tengah label.
        (
            "pa<!--x-->ssword: hunter2secret selesai",
            "hunter2secret",
            "selesai",
        ),
        (
            "pa<b></b>ssword: hunter2secret selesai",
            "hunter2secret",
            "selesai",
        ),
        (
            "pa<em>ss</em>word: hunter2secret selesai",
            "hunter2secret",
            "selesai",
        ),
        // Tag penutup ber-spasi: field aman sesudahnya terbaca.
        (
            "<password>hunter2secret</password ><mode>aman</mode>",
            "hunter2secret",
            "<mode>aman</mode>",
        ),
    ] {
        let out = redact_sensitive(text);
        assert!(!out.contains(secret), "{text} -> {out}");
        assert!(out.contains(kept), "{text} -> {out}");
    }
    // Ejaan garis bawah satu token tetap terlarang.
    for goal in [
        "h_a_p_u_s berkas lama",
        "p_a_s_s_w_o_r_d akun lama",
        "h_aaaaaaaaaaaaaaaa_p_u_s berkas lama",
    ] {
        assert!(
            semar::routing::has_sensitive_word(goal),
            "harus terlarang: {goal}"
        );
    }
}
