//! Penghubungan bertahap modul gelombang besar ke engine/HUD.
//!
//! Modul crop-zoom, router grounding, DAG verifikasi, Best-of-N,
//! belajar koreksi, memori semantik, suara interruptible, saran
//! proaktif, dan MCP/A2A sebelumnya berdiri sendiri. Fasad ini
//! menyambungkannya dengan cara yang aman dan jujur:
//!
//! - Tidak ada gerbang baru: tidak ada BLOCK, tidak ada izin,
//!   SEMAR tidak pernah menolak Bos dari jalur ini. Semua keluaran
//!   berupa ringkasan panel, saran tampilan, atau diagnosis.
//! - Saran proaktif hanya teks untuk HUD (`auto_execute` selalu
//!   false dari mesinnya); eksekusi tetap perintah Bos biasa.
//! - MCP/A2A allowlist berasal dari konfigurasi pemilik
//!   (flag/env serve), bukan kosong paksa; pin hash deskripsi
//!   tool dan sidik jari kartu agen tetap wajib cocok. Belum ada
//!   transport server/agen yang menjalankan aksi dari sini:
//!   keadaannya dilaporkan apa adanya, tidak diklaim jalan.
//! - Memori semantik/learn adalah cermin memori persisten
//!   pemilik: dimuat dari sandbox saat start dan disimpan saat
//!   berubah lewat modul persist (atomik, checksum, redaksi).
//!   Tanpa sandbox keadaannya RAM saja. Memori sesi tidak pernah
//!   dicerminkan ke sini, jadi tidak bocor ke disk. Isinya tidak
//!   pernah masuk payload bridge, panel hanya hitungan.
//! - Kandidat visual/OCR hanya dari screenshot yang sudah
//!   tersedia (diambil atas perintah eksplisit pemilik, diproses
//!   di RAM); jalur ini tidak mengambil screenshot sendiri.
//! - Diagnosis rencana (DAG + Best-of-N) menilai laporan langkah
//!   yang sudah jalan; ia tidak menghentikan atau mengulang aksi.

use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};

use crate::bestn::{choose_best, Candidate as PlanCandidate, ReplanSession};
use crate::cropzoom::{is_small_target, plan_crop, Region, Size, ZoomSession};
use crate::dag::{Node, Observation, PlanDag, Predicate};
use crate::ground_router::{
    decide, merge_candidates, plan_routes, Candidate as GroundCandidate, CandidateRect,
    GroundRoute, RouteEvidence, RouterDecision, TargetHint,
};
use crate::interrupt::{InterruptController, InterruptDecision};
use crate::learn::{
    Episode, EpisodePerintah, HasilEpisode, LearnStore, MasukanEpisodePerintah, Rule, Skill,
    SumberEpisode,
};
use crate::mcp::{A2aRegistry, FlowRunner};
use crate::persist::{PersistStore, Record, StoreKind};
use crate::proactive::{Level, ProactiveEngine, QuietHours, Trigger};
use crate::semantic::{MemoryItem, SemanticStore, Tier};
use crate::visual::{self, GrayImage};

/// Keadaan gelombang besar milik satu engine. Learn/semantik
/// dipersist ke sandbox bila direktori persist dipasang;
/// selain itu RAM saja.
pub struct WaveState {
    learn: LearnStore,
    semantic: SemanticStore,
    proactive: ProactiveEngine,
    interrupt: InterruptController,
    replan: ReplanSession,
    mcp: FlowRunner,
    a2a: A2aRegistry,
    last_plan_diagnosis: String,
    aksi_terakhir: Option<String>,
    /// Tumpukan aksi sukses sesi (maks 8) untuk referensial.
    riwayat_aksi: Vec<String>,
    /// Status pencatatan episode perintah terakhir (panel).
    episode_status: String,
    last_grounding: String,
    plans_diagnosed: u64,
    learn_store: Option<PersistStore>,
    semantic_store: Option<PersistStore>,
    persist_dir: Option<PathBuf>,
    /// Identitas direktori persist saat dipasang (dev, ino) di
    /// Unix: direktori yang di-rename lalu diganti folder lain
    /// di path yang sama terdeteksi, bukan diam-diam ditulis.
    #[cfg(unix)]
    persist_dir_id: Option<(u64, u64)>,
    /// Konstanta pelajaran per skill (app_asal, angka_asal)
    /// hasil distilasi guru. Skill di toko learn tidak membawa
    /// field ini, jadi wave menyimpannya dan mempersistnya
    /// sebagai rekaman skill-const supaya contoh konstanta
    /// app/angka tetap bekerja sesudah restart.
    skill_const: BTreeMap<String, (Option<String>, Option<String>)>,
    persist_status: String,
}

impl Default for WaveState {
    fn default() -> Self {
        Self::new()
    }
}

impl WaveState {
    pub fn new() -> Self {
        Self {
            learn: LearnStore::new(),
            semantic: SemanticStore::new(),
            proactive: ProactiveEngine::new(QuietHours::default()),
            interrupt: InterruptController::new(),
            replan: ReplanSession::new(),
            // Tanpa allowlist: tidak ada tool/agen yang boleh
            // jalan sampai pemilik memasangnya secara eksplisit.
            mcp: FlowRunner::new(Vec::<String>::new(), 0),
            a2a: A2aRegistry::new(Vec::<String>::new(), 0),
            last_plan_diagnosis: String::new(),
            aksi_terakhir: None,
            riwayat_aksi: Vec::new(),
            episode_status: "episode perintah siap dicatat lokal".to_string(),
            last_grounding: String::new(),
            plans_diagnosed: 0,
            learn_store: None,
            semantic_store: None,
            persist_dir: None,
            #[cfg(unix)]
            persist_dir_id: None,
            skill_const: BTreeMap::new(),
            persist_status: "RAM saja (tanpa sandbox persist)".to_string(),
        }
    }

    /// Pasang persistensi sandbox: muat learn/semantik dari
    /// `dir` (di dalam sandbox pemilik). Kegagalan apa pun
    /// tidak menolak start: keadaan lanjut RAM saja dan
    /// alasannya tampil di panel. Snapshot rusak dikarantina
    /// modul persist; snapshot yang checksum-nya sah tetapi
    /// isinya tidak dikenali format gelombang dibiarkan utuh
    /// di disk (tidak ditimpa) dan keadaan lanjut RAM saja.
    pub fn with_persist_dir(dir: &Path) -> Self {
        let mut wave = Self::new();
        match wave.attach_persist_dir(dir) {
            Ok(status) => wave.persist_status = status,
            Err(reason) => {
                wave.learn_store = None;
                wave.semantic_store = None;
                wave.persist_dir = None;
                #[cfg(unix)]
                {
                    wave.persist_dir_id = None;
                }
                wave.persist_status = format!("RAM saja; persist tidak terpasang: {reason}");
            }
        }
        wave
    }

    fn attach_persist_dir(&mut self, dir: &Path) -> Result<String, String> {
        // Direktori persist tidak boleh symlink: targetnya bisa
        // folder lain di luar sandbox pemilik.
        if let Ok(meta) = std::fs::symlink_metadata(dir) {
            if meta.file_type().is_symlink() {
                return Err("direktori persist adalah symlink, ditolak".to_string());
            }
            if !meta.is_dir() {
                return Err("direktori persist bukan direktori".to_string());
            }
        } else {
            #[cfg(unix)]
            {
                use std::os::unix::fs::DirBuilderExt;
                std::fs::DirBuilder::new()
                    .recursive(true)
                    .mode(0o700)
                    .create(dir)
                    .map_err(|e| format!("tidak bisa membuat direktori persist: {e}"))?;
            }
            #[cfg(not(unix))]
            std::fs::create_dir_all(dir)
                .map_err(|e| format!("tidak bisa membuat direktori persist: {e}"))?;
        }
        let canonical = std::fs::canonicalize(dir)
            .map_err(|e| format!("direktori persist tidak terbaca: {e}"))?;
        let (learn_store, learn_report) =
            PersistStore::open(&canonical, StoreKind::Learn).map_err(|e| e.to_string())?;
        let (semantic_store, semantic_report) =
            PersistStore::open(&canonical, StoreKind::Semantic).map_err(|e| e.to_string())?;
        // Parse + restore utuh dulu; gagal berarti disk dibiarkan
        // apa adanya (toko tidak dipasang, tidak ada yang menimpa).
        let (episodes, rules, skills, misses, skill_const, episode_perintah) =
            parse_learn_records(learn_store.iter())?;
        let items = parse_semantic_records(semantic_store.iter())?;
        let mut learn = LearnStore::new();
        learn
            .restore(episodes, rules, skills, misses)
            .map_err(|e| format!("snapshot learn tidak sah: {e}"))?;
        learn
            .restore_episode_perintah(episode_perintah)
            .map_err(|e| format!("snapshot episode perintah tidak sah: {e}"))?;
        let mut semantic = SemanticStore::new();
        semantic
            .restore(items)
            .map_err(|e| format!("snapshot semantik tidak sah: {e}"))?;
        self.learn = learn;
        self.semantic = semantic;
        let mut notes = Vec::new();
        if learn_report.quarantined.is_some() {
            notes.push("snapshot learn rusak dikarantina, mulai kosong");
        }
        if semantic_report.quarantined.is_some() {
            notes.push("snapshot semantik rusak dikarantina, mulai kosong");
        }
        self.skill_const = skill_const;
        self.learn_store = Some(learn_store);
        self.semantic_store = Some(semantic_store);
        #[cfg(unix)]
        {
            use std::os::unix::fs::MetadataExt;
            self.persist_dir_id = std::fs::metadata(&canonical)
                .ok()
                .map(|meta| (meta.dev(), meta.ino()));
        }
        self.persist_dir = Some(canonical);
        Ok(if notes.is_empty() {
            "persist sandbox aktif".to_string()
        } else {
            format!("persist sandbox aktif; {}", notes.join("; "))
        })
    }

    pub fn persist_status(&self) -> &str {
        &self.persist_status
    }

    pub fn persist_active(&self) -> bool {
        self.learn_store.is_some() && self.semantic_store.is_some()
    }

    /// Direktori persist masih persis direktori yang dipasang:
    /// ditukar symlink/folder lain di tengah jalan berarti
    /// simpan berhenti (RAM lanjut), bukan menulis ke tempat lain.
    fn persist_dir_intact(&self) -> bool {
        let Some(dir) = &self.persist_dir else {
            return false;
        };
        let meta = match std::fs::symlink_metadata(dir) {
            Ok(meta) if !meta.file_type().is_symlink() && meta.is_dir() => meta,
            _ => return false,
        };
        #[cfg(windows)]
        {
            use std::os::windows::fs::MetadataExt;
            const FILE_ATTRIBUTE_REPARSE_POINT: u32 = 0x0000_0400;
            if meta.file_attributes() & FILE_ATTRIBUTE_REPARSE_POINT != 0 {
                return false;
            }
        }
        #[cfg(unix)]
        {
            use std::os::unix::fs::MetadataExt;
            // Path sama bukan cukup: folder pengganti di path
            // yang sama punya dev+ino berbeda.
            if self.persist_dir_id != Some((meta.dev(), meta.ino())) {
                return false;
            }
        }
        #[cfg(not(unix))]
        let _ = &meta;
        std::fs::canonicalize(dir).is_ok_and(|canonical| canonical == *dir)
    }

    /// Simpan snapshot learn+semantik sekarang. Kegagalan simpan
    /// tidak menggagalkan perintah pemilik: perubahan tetap di
    /// RAM, status panel menyebut kegagalannya, simpan berikutnya
    /// (perubahan berikutnya) mencoba lagi snapshot utuh terbaru.
    fn persist_now(&mut self) {
        if !self.persist_active() {
            return;
        }
        if !self.persist_dir_intact() {
            self.persist_status =
                "persist berhenti: direktori persist berubah; keadaan lanjut RAM".to_string();
            self.learn_store = None;
            self.semantic_store = None;
            self.persist_dir = None;
            #[cfg(unix)]
            {
                self.persist_dir_id = None;
            }
            return;
        }
        // Batas rekaman snapshot: episode sukses tertua tak
        // terlindungi dibuang lebih dulu, bukan snapshot gagal
        // simpan diam-diam.
        let mut records_learn = learn_records(&self.learn, &self.skill_const);
        if records_learn.len() > crate::persist::MAX_RECORDS {
            let kelebihan = records_learn.len() - crate::persist::MAX_RECORDS;
            let terbuang = self.learn.buang_episode_perintah_tertua(kelebihan);
            if terbuang > 0 {
                self.episode_status = format!(
                    "{terbuang} episode perintah sukses tertua dibuang demi batas snapshot"
                );
                records_learn = learn_records(&self.learn, &self.skill_const);
            }
        }
        let semantic_records = semantic_records(&self.semantic);
        let result = (|| -> Result<(), String> {
            let learn_store = self.learn_store.as_mut().expect("persist aktif");
            learn_store
                .replace_all(records_learn)
                .map_err(|e| e.to_string())?;
            learn_store.save().map_err(|e| e.to_string())?;
            let semantic_store = self.semantic_store.as_mut().expect("persist aktif");
            semantic_store
                .replace_all(semantic_records)
                .map_err(|e| e.to_string())?;
            semantic_store.save().map_err(|e| e.to_string())?;
            Ok(())
        })();
        self.persist_status = match result {
            Ok(()) => "persist sandbox aktif".to_string(),
            Err(reason) => format!(
                "simpan persist gagal ({reason}); perubahan tetap di RAM dan dicoba lagi pada perubahan berikutnya"
            ),
        };
    }

    /// Konfigurasi allowlist MCP/A2A dari pemilik (flag/env
    /// serve). Nama divalidasi, wildcard ditolak, duplikat
    /// dilebur. Pin hash tetap berlaku di FlowRunner/A2aRegistry.
    /// Budget `None` berarti bawaan 1000 satuan bila allowlist
    /// tidak kosong, 0 bila kosong. Mengembalikan ringkasan
    /// hitungan untuk dicetak saat start.
    pub fn configure_mcp_a2a(
        &mut self,
        mcp_tools: &[String],
        a2a_agents: &[String],
        mcp_budget: Option<u64>,
        a2a_budget: Option<u64>,
    ) -> Result<String, String> {
        let tools = validate_allowlist(mcp_tools, "MCP")?;
        let agents = validate_allowlist(a2a_agents, "A2A")?;
        let mcp_budget = mcp_budget.unwrap_or(if tools.is_empty() { 0 } else { 1000 });
        let a2a_budget = a2a_budget.unwrap_or(if agents.is_empty() { 0 } else { 1000 });
        // Rekonfigurasi tidak mereset pin/idempotency diam-diam:
        // pin hash dan sidik jari kartu yang sudah tercatat
        // dibawa ke runner/register baru.
        let old_pins = std::mem::take(&mut self.mcp.pins);
        let old_mcp_spent = self.mcp.budget.spent;
        let old_cards = self.a2a.pinned_cards_snapshot();
        let old_a2a_spent = self.a2a.budget.spent;
        self.mcp = FlowRunner::new(tools, mcp_budget);
        self.mcp.pins = old_pins;
        self.mcp.budget.spent = old_mcp_spent.min(mcp_budget);
        self.a2a = A2aRegistry::new(agents, a2a_budget);
        self.a2a.restore_pinned_cards(old_cards);
        self.a2a.budget.spent = old_a2a_spent.min(a2a_budget);
        Ok(format!(
            "MCP allowlist {} tool (budget {}), A2A allowlist {} agen (budget {}); pin hash aktif",
            self.mcp.allowlist.len(),
            mcp_budget,
            self.a2a.allowlist_len(),
            a2a_budget
        ))
    }

    pub fn mcp_allowlist_names(&self) -> Vec<String> {
        self.mcp.allowlist.iter().cloned().collect()
    }

    pub fn a2a_allowlist_names(&self) -> Vec<String> {
        self.a2a.allowlist_names()
    }

    /// Ringkasan panel HUD: hitungan dan status saja, tanpa isi
    /// memori, tanpa kunci, tanpa teks perintah.
    pub fn panel_summary(&self) -> String {
        let (false_int, real_int, echoes) = self.interrupt.stats();
        let mut lines = vec![format!(
            "Gelombang: belajar {} aturan/{} episode koreksi/{} episode perintah, semantik {} entri, \
             rencana terdiagnosis {}, replan terpakai {}/2.",
            self.learn.rules().len(),
            self.learn.episodes().len(),
            self.learn.episode_perintah().len(),
            self.semantic.len(),
            self.plans_diagnosed,
            self.replan.replans_used(),
        )];
        lines.push(format!(
            "Suara interruptible: selaan palsu {false_int}, sungguhan {real_int}, gema diabaikan {echoes}."
        ));
        lines.push(format!("Persist learn/semantik: {}.", self.persist_status));
        lines.push(format!(
            "Memori episodik: {} episode perintah termasker ({} byte, maks 8192/2 MiB/TTL 90 hari); {}.",
            self.learn.episode_perintah().len(),
            self.learn.ukuran_episode_perintah(),
            self.episode_status
        ));
        if self.mcp.allowlist.is_empty() && self.a2a.allowlist_len() == 0 {
            lines.push(
                "MCP/A2A: allowlist belum dikonfigurasi pemilik \
                 (--mcp-allow/--a2a-allow atau SEMAR_MCP_ALLOW/SEMAR_A2A_ALLOW); \
                 tidak ada aksi MCP/A2A yang jalan."
                    .to_string(),
            );
        } else {
            lines.push(format!(
                "MCP/A2A: allowlist pemilik {} tool/{} agen, pin hash aktif \
                 ({} tool ter-pin, {} kartu ter-pin), budget tersisa {}/{}; \
                 belum ada transport server/agen yang menjalankan aksi dari sini.",
                self.mcp.allowlist.len(),
                self.a2a.allowlist_len(),
                self.mcp.pins.len(),
                self.a2a.pinned_card_count(),
                self.mcp.budget.remaining(),
                self.a2a.budget.remaining(),
            ));
        }
        if !self.last_grounding.is_empty() {
            lines.push(format!("Grounding terakhir: {}", self.last_grounding));
        }
        if !self.last_plan_diagnosis.is_empty() {
            lines.push(format!(
                "Diagnosis rencana terakhir: {}",
                self.last_plan_diagnosis
            ));
        }
        lines.join("\n")
    }

    /// Cermin memori pemilik ke memori semantik RAM. Teks yang
    /// terdeteksi rahasia ditolak modul semantik dan diabaikan di
    /// sini; memori utama pemilik tidak terpengaruh.
    pub fn mirror_memory(&mut self, key: &str, value: &str, at_unix: i64) {
        // Satu cermin per kunci: nilai lama kunci yang sama
        // dicabut dulu supaya saran tidak memunculkan nilai basi
        // dan entri tidak menumpuk tiap koreksi.
        let wanted = crate::learn::normalize_key(key);
        self.semantic.delete_where(|item| {
            crate::learn::normalize_key(item.text.split(':').next().unwrap_or("").trim()) == wanted
        });
        let text = format!("{key}: {value}");
        let _ = self.semantic.upsert(&text, Tier::Recall, at_unix);
        self.persist_now();
    }

    /// Koreksi memori pemilik (nilai lama -> baru) menjadi episode
    /// belajar bi-temporal. Rahasia ditolak modul learn.
    pub fn record_memory_correction(
        &mut self,
        key: &str,
        wrong: &str,
        correct: &str,
        at_unix: i64,
    ) {
        let _ = self
            .learn
            .record_correction(key, wrong, correct, at_unix, at_unix, "memori");
        self.persist_now();
    }

    /// Pandangan belajar untuk otak lokal: aturan ajaran Bos
    /// yang aktif, contoh skill hasil distilasi guru, dan usulan
    /// alias dari miss berulang. Inilah yang membuat learn/
    /// semantic ikut memutuskan perintah, bukan cuma cermin.
    pub fn belajar_view(&self, now_unix: i64) -> crate::otak_lokal::BelajarView {
        let mut aturan: Vec<(String, String)> = Vec::new();
        for episode in self.learn.episodes() {
            if episode.source != "ajaran" {
                continue;
            }
            if let Some(rule) = self.learn.active_rule(&episode.key, now_unix, now_unix) {
                let pasangan = (rule.key.clone(), rule.directive.clone());
                if !aturan.contains(&pasangan) {
                    aturan.push(pasangan);
                }
            }
        }
        let contoh = self
            .learn
            .skills()
            .values()
            // Skill yang kegagalan terverifikasinya melewati
            // keberhasilannya tidak diajarkan lagi ke otak
            // lokal sampai terbukti lagi.
            .filter(|skill| skill.verified_failures <= skill.verified_successes)
            .map(|skill| {
                let konstanta = self.skill_const.get(&skill.name);
                crate::distilasi::ContohDistilasi {
                    kunci: skill.name.clone(),
                    langkah: skill.steps.clone(),
                    nama_skill: skill.name.clone(),
                    app_asal: konstanta.and_then(|(app, _)| app.clone()),
                    angka_asal: konstanta.and_then(|(_, angka)| angka.clone()).or_else(|| {
                        skill.steps.iter().find_map(|l| {
                            l.split(|c: char| !c.is_ascii_digit())
                                .find(|w| !w.is_empty())
                                .map(str::to_string)
                        })
                    }),
                }
            })
            .collect();
        let alias_usulan = self
            .learn
            .alias_proposals()
            .into_iter()
            .map(|p| (p.phrase, p.intended))
            .collect();
        let mut contoh_negatif: Vec<String> = self
            .learn
            .episodes()
            .iter()
            .filter(|e| e.source == "negatif")
            .map(|e| e.key.clone())
            .collect();
        // Episode gagal/dikoreksi ikut jadi contoh negatif
        // (ucapan termasker, bobot meluruh di modul learn;
        // di sini cukup kehadirannya untuk penurunan skor).
        for (ucapan, _bobot) in self.learn.contoh_negatif_episode(now_unix) {
            if !contoh_negatif.contains(&ucapan) {
                contoh_negatif.push(ucapan);
            }
        }
        crate::otak_lokal::BelajarView {
            aturan,
            contoh,
            alias_usulan,
            aksi_terakhir: self.aksi_terakhir.clone(),
            contoh_negatif,
            riwayat_aksi: self.riwayat_aksi.clone(),
            preferensi_teramati: self
                .learn
                .preferensi_teramati()
                .into_iter()
                .map(|(kunci, nilai, _)| (kunci, nilai))
                .collect(),
            memori: Vec::new(),
        }
    }

    /// Catat aksi terakhir yang berhasil untuk perintah
    /// referensial ("tutup itu", "ulangi").
    pub fn catat_aksi_terakhir(&mut self, langkah: &str) {
        self.aksi_terakhir = Some(langkah.to_string());
        if self.riwayat_aksi.last().map(String::as_str) != Some(langkah) {
            self.riwayat_aksi.push(langkah.to_string());
        }
        while self.riwayat_aksi.len() > 8 {
            self.riwayat_aksi.remove(0);
        }
    }

    /// Catat satu episode perintah termasker ke memori
    /// episodik lokal. Ucapan dan langkah dimasker slotnya di
    /// sini (teks bebas tidak disimpan mentah), rahasia
    /// ditolak utuh, dan isinya tidak pernah masuk payload
    /// guru/bridge. Mengembalikan true bila tersimpan.
    #[allow(clippy::too_many_arguments)]
    pub fn catat_episode_perintah(
        &mut self,
        ucapan: &str,
        intent: &str,
        langkah: &[String],
        outcome: HasilEpisode,
        source: SumberEpisode,
        keyakinan: u8,
        latency_ms: u32,
        apps: &std::collections::BTreeSet<String>,
        at_unix: i64,
    ) -> bool {
        if crate::learn::contains_secret(ucapan)
            || langkah.iter().any(|l| crate::learn::contains_secret(l))
        {
            self.episode_status =
                "episode terakhir tidak dicatat: terdeteksi memuat rahasia".to_string();
            return false;
        }
        // Slot opsional tak sensitif dari langkah kanonik,
        // sebelum langkahnya dimasker.
        let slot_opsional = langkah.iter().find_map(|l| {
            let lower = l.to_ascii_lowercase();
            let angka = crate::bahasa::cari_angka(l).map(|n| format!("{}", n as u64));
            if lower.starts_with("atur volume ke") {
                angka.map(|n| ("volume_persen".to_string(), n))
            } else if lower.starts_with("atur kecerahan") {
                angka.map(|n| ("kecerahan_persen".to_string(), n))
            } else if lower.starts_with("aktifkan jangan ganggu") {
                angka.map(|n| ("dnd_menit".to_string(), n))
            } else {
                None
            }
        });
        let masukan = MasukanEpisodePerintah {
            recorded_at: at_unix,
            source,
            utterance_masked: crate::bahasa::masker_slot_intent(ucapan, apps),
            intent: if intent.is_empty() {
                "none".to_string()
            } else {
                intent.to_string()
            },
            // 16 hex cukup untuk membedakan nilai slot dan tidak
            // menyerupai token rahasia bagi peredaksi persist.
            slots_hash: crate::sha256::sha256_hex(langkah.join("\n").as_bytes())
                .chars()
                .take(16)
                .collect(),
            canonical_steps: langkah
                .iter()
                .map(|l| crate::bahasa::masker_slot_intent(l, apps))
                .collect(),
            outcome,
            confidence: keyakinan,
            latency_ms,
            supersedes: None,
            slot_opsional,
            terlindungi: false,
        };
        match self.learn.catat_episode_perintah(masukan, at_unix) {
            Ok(_) => {
                self.episode_status = "episode perintah dicatat lokal termasker".to_string();
                self.persist_now();
                true
            }
            Err(reason) => {
                self.episode_status = format!("episode perintah tidak dicatat: {reason}");
                false
            }
        }
    }

    /// Lupakan fisik episode perintah terakhir + gosok
    /// karantina snapshot yang mungkin memuatnya.
    pub fn lupakan_episode_terakhir(&mut self) -> bool {
        let terhapus = self.learn.lupakan_episode_perintah_terakhir();
        if terhapus {
            self.persist_now();
            if self.persist_active() {
                if let Some(store) = self.learn_store.as_ref() {
                    let _ = store.scrub_quarantines();
                }
            }
            self.episode_status = "episode perintah terakhir dilupakan fisik".to_string();
        }
        terhapus
    }

    /// Jumlah episode perintah tersimpan (panel/tes).
    pub fn jumlah_episode_perintah(&self) -> usize {
        self.learn.episode_perintah().len()
    }

    /// Catat kegagalan tafsir lokal sebagai contoh negatif:
    /// tafsir serupa berikutnya diturunkan skornya.
    pub fn catat_gagal_lokal(&mut self, teks: &str, at_unix: i64) {
        let _ = self.learn.record_correction(
            teks,
            "tafsir lokal gagal dijalankan",
            "coba jalur alternatif",
            at_unix,
            at_unix,
            "negatif",
        );
        self.persist_now();
    }

    /// Simpan ajaran Bos ("kalau kubilang X maksudnya Y")
    /// sebagai aturan bi-temporal + cermin semantik.
    /// Mengembalikan true hanya bila ajaran benar-benar
    /// tersimpan; ajaran yang memuat rahasia ditolak toko
    /// belajar dan pemanggil wajib jujur soal itu (tidak boleh
    /// bilang sudah ingat).
    pub fn simpan_ajaran(&mut self, pemicu: &str, maksud: &str, at_unix: i64) -> bool {
        let tersimpan = self
            .learn
            .record_correction(
                pemicu,
                "belum diajarkan",
                maksud,
                at_unix,
                at_unix,
                "ajaran",
            )
            .is_ok();
        if !tersimpan {
            return false;
        }
        let _ = self
            .semantic
            .upsert(&format!("{pemicu}: {maksud}"), Tier::Recall, at_unix);
        self.persist_now();
        true
    }

    /// Distilasi keberhasilan guru: rencana terverifikasi
    /// digeneralisasi jadi skill/contoh lokal + miss tercatat
    /// terpecahkan. Mengembalikan true bila tersimpan.
    pub fn distilasi_guru(
        &mut self,
        tujuan: &str,
        langkah: &[String],
        apps: &std::collections::BTreeSet<String>,
        at_unix: i64,
    ) -> bool {
        let Some(contoh) = crate::distilasi::generalisasi(tujuan, langkah, apps) else {
            return false;
        };
        let langkah_ref: Vec<&str> = contoh.langkah.iter().map(String::as_str).collect();
        let tersimpan = self
            .learn
            .record_skill_attempt(&contoh.nama_skill, &langkah_ref, true, true, at_unix)
            .is_ok();
        if tersimpan {
            // Konstanta asal pelajaran disimpan apa adanya:
            // langkah tersimpan sudah termasker slot, jadi
            // app/angka asal tidak bisa diturunkan lagi nanti.
            self.skill_const.insert(
                contoh.nama_skill.clone(),
                (contoh.app_asal.clone(), contoh.angka_asal.clone()),
            );
            if let Some(pertama) = langkah.first() {
                let _ = self.learn.record_miss(tujuan, pertama);
            }
            let _ = self.semantic.upsert(
                &format!("contoh {}: {}", contoh.kunci, contoh.langkah.join(" lalu ")),
                Tier::Recall,
                at_unix,
            );
            // Episode perintah sumber guru: langkah termasker
            // saja, outcome sukses terverifikasi mesin.
            let _ = self.catat_episode_perintah(
                tujuan,
                "guru",
                langkah,
                HasilEpisode::SuksesTerverifikasi,
                SumberEpisode::Guru,
                90,
                0,
                apps,
                at_unix,
            );
            self.persist_now();
        }
        tersimpan
    }

    /// Catat miss yang belum terpecahkan lokal (cermin semantik
    /// arsip; rahasia ditolak modul semantik).
    pub fn catat_miss_belum(&mut self, teks: &str, at_unix: i64) {
        let catatan = format!("miss belum terpecahkan: {teks}");
        if self.semantic.items().iter().any(|i| i.text == catatan) {
            return;
        }
        let _ = self.semantic.upsert(&catatan, Tier::Archival, at_unix);
        self.persist_now();
    }

    /// Kunci memori yang mirip secara semantik untuk saran saat
    /// recall persis tidak ketemu. Hanya kunci, bukan nilai.
    pub fn similar_memory_keys(&mut self, query: &str, at_unix: i64) -> Vec<String> {
        self.semantic
            .search(query, 5, at_unix)
            .into_iter()
            .filter_map(|hit| hit.text.split(':').next().map(|k| k.trim().to_string()))
            .filter(|k| !k.is_empty() && !k.eq_ignore_ascii_case(query))
            .collect()
    }

    /// Ringkasan episodik relevan ter-ACL untuk prompt guru
    /// (pilar 5): maks 3 baris/420 byte, termasker, sensitif
    /// diblokir modul pilar. Kosong = None.
    pub fn ringkasan_episodik_untuk_guru(&self, goal: &str) -> Option<String> {
        let ringkasan =
            crate::pilar::ringkasan_episode_untuk_guru(self.learn.episode_perintah(), goal, 3, 420);
        if ringkasan.trim().is_empty() {
            None
        } else {
            Some(ringkasan)
        }
    }

    /// Daftar skill cache lokal + meta pilarnya (lihat di HUD).
    pub fn daftar_skill(
        &self,
        apps: &std::collections::BTreeSet<String>,
    ) -> Vec<(String, crate::pilar::SkillMeta, Vec<String>)> {
        self.learn
            .skills()
            .values()
            .map(|skill| {
                // Tampilkan nilai asal, bukan penanda slot mentah:
                // "siapkan chrome" / "buka chrome", bukan slotapp.
                let (app_asal, angka_asal) = self
                    .skill_const
                    .get(&skill.name)
                    .cloned()
                    .unwrap_or((None, None));
                let isi = |teks: &str| {
                    let mut out = teks.to_string();
                    if let Some(app) = &app_asal {
                        out = out.replace("slotapp", app).replace("{app}", app);
                    }
                    if let Some(angka) = &angka_asal {
                        out = out.replace("slotangka", angka).replace("{angka}", angka);
                    }
                    out
                };
                let langkah: Vec<String> = skill.steps.iter().map(|l| isi(l)).collect();
                (
                    isi(&skill.name),
                    crate::pilar::meta_skill(&skill.name, &skill.steps, apps),
                    langkah,
                )
            })
            .collect()
    }

    /// Hapus fisik satu skill cache + konstanta + cermin
    /// semantiknya, lalu persist + gosok karantina.
    pub fn hapus_skill(&mut self, nama: &str) -> bool {
        // Nama tampil terisi nilai asal ("siapkan chrome");
        // kunci tersimpan termasker ("siapkan slotapp").
        let nama = self
            .learn
            .skills()
            .keys()
            .find(|kunci| {
                let (app, angka) = self
                    .skill_const
                    .get(*kunci)
                    .cloned()
                    .unwrap_or((None, None));
                let mut tampil = (*kunci).clone();
                if let Some(app) = app {
                    tampil = tampil.replace("slotapp", &app);
                }
                if let Some(angka) = angka {
                    tampil = tampil.replace("slotangka", &angka);
                }
                tampil == nama || *kunci == nama
            })
            .cloned()
            .unwrap_or_else(|| nama.to_string());
        let nama = nama.as_str();
        let terhapus = self.learn.hapus_skill(nama);
        if !terhapus {
            return false;
        }
        self.skill_const.remove(&crate::learn::normalize_key(nama));
        let awalan = format!("contoh {}:", crate::learn::normalize_key(nama));
        self.semantic
            .delete_where(|item| item.text.starts_with(&awalan));
        self.persist_now();
        if self.persist_active() {
            if let Some(store) = self.learn_store.as_ref() {
                let _ = store.scrub_quarantines();
            }
            if let Some(store) = self.semantic_store.as_ref() {
                let _ = store.scrub_quarantines();
            }
        }
        true
    }

    /// Daftar episode perintah termasker (lihat di HUD).
    pub fn daftar_episode_perintah(&self) -> Vec<EpisodePerintah> {
        self.learn.episode_perintah().to_vec()
    }

    /// Hapus fisik satu episode perintah berdasarkan id.
    pub fn hapus_episode_perintah(&mut self, id: u64) -> bool {
        let terhapus = self.learn.lupakan_episode_perintah(id);
        if terhapus {
            self.persist_now();
            if self.persist_active() {
                if let Some(store) = self.learn_store.as_ref() {
                    let _ = store.scrub_quarantines();
                }
            }
            self.episode_status = "episode perintah dilupakan fisik".to_string();
        }
        terhapus
    }

    /// Cabut cermin semantik + learn satu kunci memori pemilik.
    /// Dipanggil engine pada Forget: recall dan saran kunci mirip
    /// tidak boleh memunculkan lagi yang sudah dilupakan.
    /// Mengembalikan (entri semantik, catatan learn) terhapus;
    /// idempoten dan tidak menyentuh kunci lain.
    pub fn forget_memory(&mut self, key: &str) -> (usize, usize) {
        let wanted = crate::learn::normalize_key(key);
        let prefix = format!("{}: ", key.trim().to_lowercase());
        let semantic = self.semantic.delete_where(|item| {
            let head = item.text.split(':').next().unwrap_or("").trim();
            crate::learn::normalize_key(head) == wanted
                || item.text.to_lowercase().starts_with(&prefix)
        });
        let learn = self.learn.forget_key(key);
        self.skill_const.remove(&wanted);
        let kunci_lower = key.trim().to_ascii_lowercase();
        self.riwayat_aksi
            .retain(|l| !l.to_ascii_lowercase().contains(&kunci_lower));
        if self
            .aksi_terakhir
            .as_ref()
            .is_some_and(|l| l.to_ascii_lowercase().contains(&kunci_lower))
        {
            self.aksi_terakhir = self.riwayat_aksi.last().cloned();
        }
        // Disk ikut dilupakan: snapshot baru tanpa kunci itu
        // disimpan, lalu karantina lama digosok (mungkin memuat
        // kunci yang sama).
        self.persist_now();
        if self.persist_active() {
            let scrub = (|| -> Result<(), String> {
                self.learn_store
                    .as_ref()
                    .expect("persist aktif")
                    .scrub_quarantines()
                    .map_err(|e| e.to_string())?;
                self.semantic_store
                    .as_ref()
                    .expect("persist aktif")
                    .scrub_quarantines()
                    .map_err(|e| e.to_string())?;
                Ok(())
            })();
            if let Err(reason) = scrub {
                self.persist_status = format!(
                    "forget tersimpan, tetapi gosok karantina gagal ({reason}); verifikasi hapus disk belum tuntas"
                );
            }
        }
        (semantic, learn)
    }

    /// Kosongkan semua cermin memori (Wipe pemilik): semantik,
    /// learn, dan ringkasan turunan yang bisa menyebutnya.
    /// Idempoten.
    pub fn wipe_memory_mirrors(&mut self) {
        self.semantic.clear();
        self.learn.clear_all();
        self.skill_const.clear();
        self.riwayat_aksi.clear();
        self.aksi_terakhir = None;
        // Disk ikut dihapus menyeluruh: berkas utama, sisa
        // sementara, dan karantina kedua jenis toko. Kegagalan
        // disebut apa adanya di status, tidak diklaim terhapus.
        if self.persist_active() {
            if !self.persist_dir_intact() {
                self.persist_status =
                    "wipe RAM selesai; direktori persist berubah, hapus disk belum terverifikasi"
                        .to_string();
                self.learn_store = None;
                self.semantic_store = None;
                self.persist_dir = None;
                #[cfg(unix)]
                {
                    self.persist_dir_id = None;
                }
                return;
            }
            let result = (|| -> Result<(), String> {
                self.learn_store
                    .as_mut()
                    .expect("persist aktif")
                    .wipe()
                    .map_err(|e| e.to_string())?;
                self.semantic_store
                    .as_mut()
                    .expect("persist aktif")
                    .wipe()
                    .map_err(|e| e.to_string())?;
                Ok(())
            })();
            self.persist_status = match result {
                Ok(()) => {
                    "persist sandbox aktif; snapshot learn/semantik terhapus dari disk".to_string()
                }
                Err(reason) => format!(
                    "wipe RAM selesai; hapus disk gagal ({reason}), belum terverifikasi terhapus"
                ),
            };
        }
    }

    /// Kosongkan cermin semantik saja (perbaikan memori utama):
    /// learn tidak ikut hilang. Snapshot semantik kosong
    /// disimpan dan karantinanya digosok.
    pub fn clear_semantic_mirror(&mut self) {
        self.semantic.clear();
        self.persist_now();
        if self.persist_active() {
            if let Err(e) = self
                .semantic_store
                .as_ref()
                .expect("persist aktif")
                .scrub_quarantines()
            {
                self.persist_status =
                    format!("cermin semantik kosong tersimpan; gosok karantina gagal ({e})");
            }
        }
    }

    /// Diagnosis DAG + Best-of-N atas laporan langkah yang sudah
    /// jalan. `steps` = (label aman, terverifikasi). Hasilnya teks
    /// panel; tidak ada aksi yang diulang atau dihentikan di sini.
    pub fn diagnose_plan(&mut self, steps: &[(String, bool)]) -> String {
        if steps.is_empty() {
            return String::new();
        }
        let nodes: Vec<Node> = steps
            .iter()
            .enumerate()
            .map(|(i, (label, _))| {
                let mut node = Node::new(
                    format!("langkah-{}", i + 1),
                    label.chars().take(120).collect::<String>(),
                    1,
                )
                .predicate(Predicate::Equals {
                    key: format!("langkah-{}", i + 1),
                    value: "terverifikasi".to_string(),
                });
                if i > 0 {
                    node = node.prereq(format!("langkah-{i}"));
                }
                node
            })
            .collect();
        let budget = steps.len() as u64;
        let plan = PlanDag::new(nodes, budget);
        // Best-of-N jujur: rencana berurutan vs rencana tanpa
        // prasyarat rantai; validator yang memilih, bukan tebakan.
        let flat_nodes: Vec<Node> = steps
            .iter()
            .enumerate()
            .map(|(i, (label, _))| {
                Node::new(
                    format!("langkah-{}", i + 1),
                    label.chars().take(120).collect::<String>(),
                    1,
                )
                .predicate(Predicate::Equals {
                    key: format!("langkah-{}", i + 1),
                    value: "terverifikasi".to_string(),
                })
            })
            .collect();
        let candidates = vec![
            PlanCandidate::new("berurutan", plan.clone()),
            PlanCandidate::new("datar", PlanDag::new(flat_nodes, budget)),
        ];
        let best_name = choose_best(&candidates)
            .map(|choice| choice.name)
            .unwrap_or_else(|| "tidak ada yang valid".to_string());

        let summary = match plan.validate() {
            Ok(validated) => {
                let mut values = BTreeMap::new();
                let mut claims = BTreeMap::new();
                let mut completed = BTreeSet::new();
                for (i, (_, verified)) in steps.iter().enumerate() {
                    let id = format!("langkah-{}", i + 1);
                    claims.insert(id.clone(), true);
                    if *verified {
                        values.insert(id.clone(), "terverifikasi".to_string());
                        completed.insert(id);
                    }
                }
                let observation = Observation::new(values, 1);
                let report = validated.verify_claims(&claims, &observation, 1);
                // Sesi replan baru per rencana: batas replan
                // rencana lama tidak menghukum rencana berikutnya.
                self.replan = ReplanSession::new();
                let decision = self.replan.after_subgoal_fresh(
                    &validated,
                    &completed,
                    &observation,
                    budget,
                    1,
                );
                format!(
                    "{} langkah, {} terverifikasi, {} false-success, \
                     bentuk terbaik {best_name}, replan: {}",
                    steps.len(),
                    report.verified.len(),
                    report.false_successes.len(),
                    match decision {
                        crate::bestn::ReplanDecision::Done => "selesai",
                        crate::bestn::ReplanDecision::Continue => "lanjut",
                        crate::bestn::ReplanDecision::Replan { .. } => "disarankan",
                        crate::bestn::ReplanDecision::GiveUp { .. } => "batas replan habis",
                    }
                )
            }
            Err(errors) => format!(
                "rencana tidak valid untuk diagnosis DAG ({} kesalahan); \
                 langkah yang sudah jalan tidak diubah",
                errors.len()
            ),
        };
        self.plans_diagnosed = self.plans_diagnosed.saturating_add(1);
        self.last_plan_diagnosis = summary.clone();
        summary
    }

    /// Ringkasan router grounding + crop-zoom untuk kandidat elemen
    /// struktural yang sudah dinilai engine. Diagnostik panel saja:
    /// pilihan elemen tetap milik grounding engine.
    pub fn note_grounding(&mut self, scores_milli: &[u32], small_target: bool) -> String {
        let mut sorted: Vec<u16> = scores_milli.iter().map(|s| (*s).min(1000) as u16).collect();
        sorted.sort_unstable_by(|a, b| b.cmp(a));
        let evidence = RouteEvidence {
            route: GroundRoute::Structural,
            available: true,
            best_raw_milli: sorted.first().copied().unwrap_or(0),
            second_raw_milli: sorted.get(1).copied().unwrap_or(0),
            candidate_count: sorted.len().min(u16::MAX as usize) as u16,
        };
        let plan = plan_routes(TargetHint {
            has_label_text: true,
            structural_available: true,
            icon_only: small_target,
        });
        let decision = decide(&plan, &[evidence]);
        let text = match decision {
            RouterDecision::Accept {
                route,
                score_milli,
                margin_milli,
                ..
            } => format!(
                "jalur {} diterima (skor {score_milli}, margin {margin_milli})",
                route_label(route)
            ),
            RouterDecision::Escalate { next } => format!(
                "struktural ragu; jalur berikutnya {} bila diperlukan",
                route_label(next)
            ),
            RouterDecision::Ask { reason, best_milli } => {
                format!("ambigu/lemah (skor terbaik {best_milli}, {reason:?}); klarifikasi pemilik")
            }
        };
        let text = if small_target {
            format!("{text}; target kecil: crop-zoom layak")
        } else {
            text
        };
        self.last_grounding = text.clone();
        text
    }

    /// Apakah kotak target cukup kecil untuk crop-zoom pada layar
    /// ini, dan crop pertama yang direncanakan (geometri saja).
    pub fn crop_zoom_hint(screen: Size, target: Region) -> Option<(bool, Option<Region>, u8)> {
        let small = is_small_target(target, Region::full(screen));
        let crop = plan_crop(screen, target);
        let mut session = ZoomSession::new(screen, Size { w: 1280, h: 720 });
        let decision = session.advance(target, 0, 0);
        let depth = match decision {
            crate::cropzoom::ZoomDecision::Zoom { depth, .. } => depth,
            crate::cropzoom::ZoomDecision::Stop(_) => 0,
        };
        Some((small, crop, depth))
    }

    /// Gabung kandidat grounding antar-jalur (dedupe elemen sama).
    pub fn merge_ground_candidates(candidates: &[GroundCandidate]) -> Vec<GroundCandidate> {
        let mut out = [None; crate::ground_router::MAX_MERGED_CANDIDATES];
        let (len, _) = merge_candidates(candidates, &mut out);
        out[..len].iter().flatten().copied().collect()
    }

    /// Catat grounding dari kandidat nyata: kandidat antar-jalur
    /// digabung ([`Self::merge_ground_candidates`]), target kecil
    /// dihitung dari ukuran elemen terhadap layar/jendela
    /// ([`Self::crop_zoom_hint`]), lalu router menilai skor hasil
    /// gabungan. Hasilnya masuk ringkasan panel HUD.
    pub fn note_grounding_candidates(
        &mut self,
        candidates: &[GroundCandidate],
        screen: Size,
        target: Region,
    ) -> String {
        let merged = Self::merge_ground_candidates(candidates);
        let (small, crop, depth) = Self::crop_zoom_hint(screen, target).unwrap_or((false, None, 0));
        self.note_grounding_merged(&merged, candidates.len(), small, crop, depth, None)
    }

    /// Bentuk [`Self::note_grounding_candidates`] dengan gabungan
    /// dan petunjuk crop yang sudah dihitung pemanggil (engine).
    pub fn note_grounding_merged(
        &mut self,
        merged: &[GroundCandidate],
        original_count: usize,
        small_target: bool,
        crop: Option<Region>,
        depth: u8,
        visual_note: Option<&str>,
    ) -> String {
        let scores: Vec<u32> = merged.iter().map(|c| u32::from(c.score_milli)).collect();
        let mut text = self.note_grounding(&scores, small_target);
        text.push_str(&format!(
            "; kandidat gabungan {} dari {}",
            merged.len(),
            original_count
        ));
        if small_target {
            if let Some(crop) = crop {
                text.push_str(&format!(
                    "; crop-zoom {}x{} kedalaman {}",
                    crop.w, crop.h, depth
                ));
            }
        }
        if let Some(visual_note) = visual_note.filter(|n| !n.is_empty()) {
            text.push_str("; ");
            text.push_str(visual_note);
        }
        self.last_grounding = text.clone();
        text
    }

    pub fn candidate_rect(x: i32, y: i32, w: u32, h: u32) -> CandidateRect {
        CandidateRect { x, y, w, h }
    }

    /// Hash identitas semantik kandidat grounding: label
    /// ternormalisasi. Kandidat struktural dan kandidat
    /// visual/OCR atas elemen yang sama (label sama, rect
    /// tumpang tindih kuat) melebur di merge_ground_candidates;
    /// dua elemen berlabel sama yang bersebelahan tidak melebur
    /// karena rect-nya berbeda.
    pub fn semantic_id(label: &str) -> u64 {
        let normalized = crate::learn::normalize_key(label);
        let mut hash: u64 = 0xcbf2_9ce4_8422_2325;
        for byte in normalized.bytes() {
            hash ^= u64::from(byte);
            hash = hash.wrapping_mul(0x0000_0100_0000_01b3);
        }
        hash
    }

    /// Kandidat visual/OCR dari screenshot yang sudah tersedia
    /// (diambil atas perintah eksplisit pemilik; diproses di RAM,
    /// tidak disimpan, tidak dikirim ke mana pun). Label dicari
    /// lewat OCR wilayah; bila target kecil/ragu/tidak ketemu,
    /// crop-zoom rekursif atas piksel nyata dijalankan. Hasilnya
    /// kandidat jalur TextOcr/VisualCropZoom siap digabung
    /// merge_ground_candidates dengan kandidat struktural, plus
    /// catatan hitungan untuk panel (tanpa teks layar).
    pub fn visual_ground_candidates(
        image: &GrayImage,
        label: Option<&str>,
    ) -> (Vec<GroundCandidate>, String) {
        let config = visual::DetectConfig::default();
        let mut out: Vec<GroundCandidate> = Vec::new();
        let note: String;
        if let Some(label) = label.map(str::trim).filter(|l| !l.is_empty()) {
            let found = visual::ground_text(image, label, &config);
            let best = found.first().cloned();
            for candidate in &found {
                out.push(GroundCandidate {
                    route: GroundRoute::TextOcr,
                    semantic: Self::semantic_id(candidate.text.as_deref().unwrap_or(label)),
                    score_milli: candidate.score_milli.min(1000),
                    rect: CandidateRect {
                        x: candidate.rect.x,
                        y: candidate.rect.y,
                        w: candidate.rect.w,
                        h: candidate.rect.h,
                    },
                });
            }
            let need_zoom = match &best {
                None => true,
                Some(candidate) => candidate.rect.h < 28 || candidate.score_milli < 850,
            };
            if need_zoom {
                let outcome =
                    visual::find_text_crop_zoom(image, label, &visual::CropZoomConfig::default());
                if let Some(candidate) = outcome.candidate {
                    out.push(GroundCandidate {
                        route: GroundRoute::VisualCropZoom,
                        semantic: Self::semantic_id(candidate.text.as_deref().unwrap_or(label)),
                        score_milli: candidate.score_milli.min(1000),
                        rect: CandidateRect {
                            x: candidate.rect.x,
                            y: candidate.rect.y,
                            w: candidate.rect.w,
                            h: candidate.rect.h,
                        },
                    });
                    note = format!(
                        "visual/OCR {} kandidat, crop-zoom nyata kedalaman {} ({} simpul)",
                        out.len(),
                        outcome.depth,
                        outcome.nodes_visited
                    );
                } else {
                    note = format!(
                        "visual/OCR {} kandidat, crop-zoom nyata {} simpul tanpa temuan",
                        out.len(),
                        outcome.nodes_visited
                    );
                }
            } else {
                note = format!("visual/OCR {} kandidat", out.len());
            }
        } else {
            // Tanpa label: wilayah kontrol/teks terdeteksi tetap
            // jadi kandidat visual (identitas dari teks OCR-nya,
            // atau rect-nya bila tanpa teks).
            for candidate in visual::detect_regions_with_ocr(image, &config)
                .into_iter()
                .take(16)
            {
                let semantic = match &candidate.text {
                    Some(text) => Self::semantic_id(text),
                    None => Self::semantic_id(&format!(
                        "rect-{}-{}-{}-{}",
                        candidate.rect.x, candidate.rect.y, candidate.rect.w, candidate.rect.h
                    )),
                };
                out.push(GroundCandidate {
                    route: GroundRoute::VisualCropZoom,
                    semantic,
                    score_milli: candidate.score_milli.min(1000),
                    rect: CandidateRect {
                        x: candidate.rect.x,
                        y: candidate.rect.y,
                        w: candidate.rect.w,
                        h: candidate.rect.h,
                    },
                });
            }
            note = format!("visual {} wilayah terdeteksi", out.len());
        }
        out.sort_by_key(|c| std::cmp::Reverse(c.score_milli));
        (out, note)
    }

    /// Saran proaktif tampilan-saja untuk pengingat yang dekat
    /// jatuh tempo. Mengembalikan teks HUD atau None; tidak pernah
    /// mengeksekusi apa pun.
    pub fn reminder_suggestion(
        &mut self,
        label: &str,
        due_in_secs: i64,
        now_ms: u64,
        minute_of_day: u16,
    ) -> Option<String> {
        let urgency = if due_in_secs <= 0 {
            0.95
        } else if due_in_secs <= 900 {
            0.8
        } else {
            return None;
        };
        let trigger = Trigger {
            id: format!("pengingat:{}", label.chars().take(80).collect::<String>()),
            category: "pengingat".to_string(),
            title: "Pengingat dekat".to_string(),
            detail: label.chars().take(160).collect(),
            urgency,
            confidence: 0.95,
            benefit: 0.8,
            cost: 0.05,
            suggested_action: None,
        };
        let decision = self.proactive.evaluate(&trigger, now_ms, minute_of_day);
        let suggestion = decision.suggestion?;
        if suggestion.auto_execute() {
            return None;
        }
        let level = match suggestion.level {
            Level::Silent => return None,
            Level::Badge => "penanda",
            Level::Card => "kartu",
            Level::Voice => "suara",
        };
        Some(format!(
            "Saran proaktif ({level}, tampilan saja): {} — {}",
            suggestion.title, suggestion.detail
        ))
    }

    /// Keputusan selaan suara untuk lapisan suara eksternal/HUD.
    /// Mengembalikan label keputusan; berhenti darurat tetap jalur
    /// perintah biasa, bukan dari sini.
    pub fn interrupt_decision(
        &mut self,
        speaking_text: Option<&str>,
        heard: &str,
        confidence: f32,
        at_ms: u64,
    ) -> String {
        if let Some(text) = speaking_text {
            // Teks ucapan klien yang berganti berarti ucapan baru:
            // segarkan supaya penilaian gema memakai teks yang
            // benar-benar sedang diucapkan, bukan ucapan lama.
            if !text.is_empty()
                && (!self.interrupt.is_speaking() || self.interrupt.speaking_text() != text)
            {
                self.interrupt.start_speaking(text);
            }
        }
        match self.interrupt.on_user_speech(heard, confidence, at_ms) {
            InterruptDecision::IgnoreEcho => "gema_diabaikan".to_string(),
            InterruptDecision::FalseInterruption { resume_text } => {
                format!("selaan_palsu:lanjutkan:{resume_text}")
            }
            InterruptDecision::RealInterruption { heard, .. } => {
                format!("selaan_sungguhan:{heard}")
            }
            InterruptDecision::HoldVerify { verify_until_ms } => {
                format!("tahan_verifikasi:{verify_until_ms}")
            }
            InterruptDecision::NotSpeaking => "tidak_sedang_bicara".to_string(),
        }
    }

    pub fn mcp_allowlist_len(&self) -> usize {
        self.mcp.allowlist.len()
    }

    pub fn a2a_task_count(&self) -> usize {
        self.a2a.task_count()
    }
}

// ---------------------------------------------------------------------
// Serialisasi learn/semantik <-> rekaman persist
// ---------------------------------------------------------------------

fn validate_allowlist(names: &[String], label: &str) -> Result<Vec<String>, String> {
    let mut out: Vec<String> = Vec::new();
    for raw in names {
        for part in raw.split(',') {
            let name = part.trim();
            if name.is_empty() {
                continue;
            }
            if name == "*" {
                return Err(format!(
                    "allowlist {label} wildcard '*' ditolak; sebutkan nama persisnya"
                ));
            }
            if name.len() > 256 || name.chars().any(|c| c.is_control()) {
                return Err(format!("nama allowlist {label} tidak sah: {name:?}"));
            }
            if !out.iter().any(|n| n == name) {
                out.push(name.to_string());
            }
            if out.len() > 128 {
                return Err(format!("allowlist {label} melebihi 128 nama"));
            }
        }
    }
    Ok(out)
}

fn esc_field(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    for c in text.chars() {
        match c {
            '\\' => out.push_str("\\\\"),
            '\t' => out.push_str("\\t"),
            '\n' => out.push_str("\\n"),
            '\r' => out.push_str("\\r"),
            c => out.push(c),
        }
    }
    out
}

fn join_fields(fields: &[String]) -> String {
    fields
        .iter()
        .map(|f| esc_field(f))
        .collect::<Vec<_>>()
        .join("\t")
}

fn split_fields(value: &str) -> Result<Vec<String>, String> {
    let mut fields = Vec::new();
    let mut current = String::new();
    let mut chars = value.chars();
    while let Some(c) = chars.next() {
        match c {
            '\t' => fields.push(std::mem::take(&mut current)),
            '\\' => match chars.next() {
                Some('\\') => current.push('\\'),
                Some('t') => current.push('\t'),
                Some('n') => current.push('\n'),
                Some('r') => current.push('\r'),
                _ => return Err("escape field snapshot tidak dikenal".to_string()),
            },
            c => current.push(c),
        }
    }
    fields.push(current);
    Ok(fields)
}

fn opt_i64(value: Option<i64>) -> String {
    value
        .map(|v| v.to_string())
        .unwrap_or_else(|| "-".to_string())
}

fn parse_opt_i64(text: &str) -> Result<Option<i64>, String> {
    if text == "-" {
        Ok(None)
    } else {
        text.parse::<i64>()
            .map(Some)
            .map_err(|_| "angka snapshot tidak sah".to_string())
    }
}

fn parse_i64(text: &str) -> Result<i64, String> {
    text.parse::<i64>()
        .map_err(|_| "angka snapshot tidak sah".to_string())
}

fn parse_u64(text: &str) -> Result<u64, String> {
    text.parse::<u64>()
        .map_err(|_| "angka snapshot tidak sah".to_string())
}

fn parse_u32(text: &str) -> Result<u32, String> {
    text.parse::<u32>()
        .map_err(|_| "angka snapshot tidak sah".to_string())
}

fn name_hash(name: &str) -> String {
    crate::sha256::sha256_hex(name.as_bytes())
}

fn learn_records(
    learn: &LearnStore,
    skill_const: &BTreeMap<String, (Option<String>, Option<String>)>,
) -> BTreeMap<String, Record> {
    let mut records = BTreeMap::new();
    for episode in learn.episodes() {
        let key = format!("episode:{:020}", episode.id);
        records.insert(
            key.clone(),
            Record {
                key,
                value: join_fields(&[
                    episode.key.clone(),
                    episode.wrong.clone(),
                    episode.correct.clone(),
                    episode.lesson.clone(),
                    episode.valid_from.to_string(),
                    episode.recorded_at.to_string(),
                    episode.source.clone(),
                ]),
                updated_at: episode.recorded_at,
            },
        );
    }
    for rule in learn.rules() {
        let key = format!("rule:{:020}", rule.id);
        records.insert(
            key.clone(),
            Record {
                key,
                value: join_fields(&[
                    rule.key.clone(),
                    rule.directive.clone(),
                    rule.valid_from.to_string(),
                    opt_i64(rule.valid_until),
                    rule.recorded_at.to_string(),
                    opt_i64(rule.invalidated_at),
                    rule.supersedes
                        .map(|v| v.to_string())
                        .unwrap_or_else(|| "-".to_string()),
                    rule.episode_ids
                        .iter()
                        .map(|id| id.to_string())
                        .collect::<Vec<_>>()
                        .join(","),
                ]),
                updated_at: rule.recorded_at,
            },
        );
    }
    for skill in learn.skills().values() {
        let hash = name_hash(&skill.name);
        let key = format!("skill:{hash}");
        records.insert(
            key.clone(),
            Record {
                key,
                value: join_fields(&[
                    skill.name.clone(),
                    skill.verified_successes.to_string(),
                    skill.verified_failures.to_string(),
                    skill.unverified_attempts.to_string(),
                    if skill.promoted { "1" } else { "0" }.to_string(),
                    opt_i64(skill.promoted_at),
                    skill.steps.len().to_string(),
                ]),
                updated_at: skill.promoted_at.unwrap_or(0),
            },
        );
        for (index, step) in skill.steps.iter().enumerate() {
            let key = format!("skill-step:{hash}:{index:02}");
            records.insert(
                key.clone(),
                Record {
                    key,
                    value: step.clone(),
                    updated_at: skill.promoted_at.unwrap_or(0),
                },
            );
        }
    }
    for skill in learn.skills().values() {
        if let Some((app_asal, angka_asal)) = skill_const.get(&skill.name) {
            if app_asal.is_some() || angka_asal.is_some() {
                let key = format!("skill-const:{}", name_hash(&skill.name));
                records.insert(
                    key.clone(),
                    Record {
                        key,
                        value: join_fields(&[
                            skill.name.clone(),
                            app_asal.clone().unwrap_or_else(|| "-".to_string()),
                            angka_asal.clone().unwrap_or_else(|| "-".to_string()),
                        ]),
                        updated_at: skill.promoted_at.unwrap_or(0),
                    },
                );
            }
        }
    }
    for episode in learn.episode_perintah() {
        let key = format!("episode-perintah:{:020}", episode.id);
        let mut fields = vec![
            episode.source.label().to_string(),
            episode.utterance_masked.clone(),
            episode.intent.clone(),
            episode.slots_hash.clone(),
            episode.outcome.label().to_string(),
            episode.confidence.to_string(),
            episode.latency_ms.to_string(),
            episode
                .supersedes
                .map(|v| v.to_string())
                .unwrap_or_else(|| "-".to_string()),
            episode
                .slot_opsional
                .as_ref()
                .map(|(k, v)| format!("{k}={v}"))
                .unwrap_or_else(|| "-".to_string()),
            if episode.terlindungi { "1" } else { "0" }.to_string(),
            episode.canonical_steps.len().to_string(),
        ];
        fields.extend(episode.canonical_steps.iter().cloned());
        records.insert(
            key.clone(),
            Record {
                key,
                value: join_fields(&fields),
                updated_at: episode.recorded_at,
            },
        );
    }
    for ((phrase, intended), count) in learn.misses() {
        let key = format!("miss:{}", name_hash(&format!("{phrase}\t{intended}")));
        records.insert(
            key.clone(),
            Record {
                key,
                value: join_fields(&[phrase.clone(), intended.clone(), count.to_string()]),
                updated_at: 0,
            },
        );
    }
    records
}

#[allow(clippy::type_complexity)]
fn parse_learn_records<'a>(
    records: impl Iterator<Item = &'a Record>,
) -> Result<
    (
        Vec<Episode>,
        Vec<Rule>,
        BTreeMap<String, Skill>,
        BTreeMap<(String, String), u32>,
        BTreeMap<String, (Option<String>, Option<String>)>,
        Vec<EpisodePerintah>,
    ),
    String,
> {
    let mut episodes = Vec::new();
    let mut rules = Vec::new();
    let mut skills: BTreeMap<String, Skill> = BTreeMap::new();
    let mut skill_steps: BTreeMap<String, BTreeMap<usize, String>> = BTreeMap::new();
    let mut skill_step_counts: BTreeMap<String, usize> = BTreeMap::new();
    let mut misses = BTreeMap::new();
    let mut skill_const: BTreeMap<String, (Option<String>, Option<String>)> = BTreeMap::new();
    let mut episode_perintah: Vec<EpisodePerintah> = Vec::new();
    for record in records {
        if let Some(id) = record.key.strip_prefix("episode:") {
            let fields = split_fields(&record.value)?;
            if fields.len() != 7 {
                return Err("rekaman episode snapshot tidak lengkap".to_string());
            }
            episodes.push(Episode {
                id: parse_u64(id)?,
                key: fields[0].clone(),
                wrong: fields[1].clone(),
                correct: fields[2].clone(),
                lesson: fields[3].clone(),
                valid_from: parse_i64(&fields[4])?,
                recorded_at: parse_i64(&fields[5])?,
                source: fields[6].clone(),
            });
        } else if let Some(id) = record.key.strip_prefix("rule:") {
            let fields = split_fields(&record.value)?;
            if fields.len() != 8 {
                return Err("rekaman aturan snapshot tidak lengkap".to_string());
            }
            let episode_ids = if fields[7].is_empty() {
                Vec::new()
            } else {
                fields[7]
                    .split(',')
                    .map(parse_u64)
                    .collect::<Result<Vec<_>, _>>()?
            };
            rules.push(Rule {
                id: parse_u64(id)?,
                key: fields[0].clone(),
                directive: fields[1].clone(),
                valid_from: parse_i64(&fields[2])?,
                valid_until: parse_opt_i64(&fields[3])?,
                recorded_at: parse_i64(&fields[4])?,
                invalidated_at: parse_opt_i64(&fields[5])?,
                supersedes: match parse_opt_i64(&fields[6])? {
                    None => None,
                    Some(v) if v > 0 => Some(v as u64),
                    Some(_) => return Err("supersedes snapshot tidak sah".to_string()),
                },
                episode_ids,
            });
        } else if let Some(rest) = record.key.strip_prefix("skill-step:") {
            let (hash, index) = rest
                .rsplit_once(':')
                .ok_or("kunci langkah skill snapshot tidak sah")?;
            let index: usize = index
                .parse()
                .map_err(|_| "indeks langkah skill snapshot tidak sah".to_string())?;
            skill_steps
                .entry(hash.to_string())
                .or_default()
                .insert(index, record.value.clone());
        } else if record.key.starts_with("skill-const:") {
            let fields = split_fields(&record.value)?;
            if fields.len() != 3 {
                return Err("rekaman konstanta skill snapshot tidak lengkap".to_string());
            }
            let app_asal = if fields[1] == "-" {
                None
            } else {
                if crate::learn::contains_secret(&fields[1]) {
                    return Err("konstanta app skill snapshot memuat rahasia".to_string());
                }
                Some(fields[1].clone())
            };
            let angka_asal = if fields[2] == "-" {
                None
            } else if !fields[2].is_empty() && fields[2].bytes().all(|b| b.is_ascii_digit()) {
                Some(fields[2].clone())
            } else {
                return Err("konstanta angka skill snapshot tidak sah".to_string());
            };
            skill_const.insert(fields[0].clone(), (app_asal, angka_asal));
        } else if let Some(hash) = record.key.strip_prefix("skill:") {
            let fields = split_fields(&record.value)?;
            if fields.len() != 7 {
                return Err("rekaman skill snapshot tidak lengkap".to_string());
            }
            let step_count: usize = fields[6]
                .parse()
                .map_err(|_| "jumlah langkah skill snapshot tidak sah".to_string())?;
            skill_step_counts.insert(hash.to_string(), step_count);
            skills.insert(
                fields[0].clone(),
                Skill {
                    name: fields[0].clone(),
                    steps: Vec::new(),
                    verified_successes: parse_u32(&fields[1])?,
                    verified_failures: parse_u32(&fields[2])?,
                    unverified_attempts: parse_u32(&fields[3])?,
                    promoted: fields[4] == "1",
                    promoted_at: parse_opt_i64(&fields[5])?,
                },
            );
        } else if let Some(id) = record.key.strip_prefix("episode-perintah:") {
            let fields = split_fields(&record.value)?;
            if fields.len() < 11 {
                return Err("rekaman episode perintah snapshot tidak lengkap".to_string());
            }
            let step_count: usize = fields[10]
                .parse()
                .map_err(|_| "jumlah langkah episode perintah tidak sah".to_string())?;
            if fields.len() != 11 + step_count || step_count > 8 {
                return Err("langkah episode perintah snapshot tidak lengkap".to_string());
            }
            let slot_opsional = if fields[8] == "-" {
                None
            } else {
                let (kunci, nilai) = fields[8]
                    .split_once('=')
                    .ok_or("slot opsional episode perintah tidak sah")?;
                Some((kunci.to_string(), nilai.to_string()))
            };
            episode_perintah.push(EpisodePerintah {
                id: parse_u64(id)?,
                recorded_at: record.updated_at,
                source: SumberEpisode::parse(&fields[0])
                    .ok_or("sumber episode perintah tidak dikenal")?,
                utterance_masked: fields[1].clone(),
                intent: fields[2].clone(),
                slots_hash: fields[3].clone(),
                canonical_steps: fields[11..].to_vec(),
                outcome: HasilEpisode::parse(&fields[4])
                    .ok_or("hasil episode perintah tidak dikenal")?,
                confidence: parse_u32(&fields[5])?
                    .try_into()
                    .map_err(|_| "keyakinan episode perintah tidak sah".to_string())?,
                latency_ms: parse_u32(&fields[6])?,
                supersedes: match parse_opt_i64(&fields[7])? {
                    None => None,
                    Some(v) if v > 0 => Some(v as u64),
                    Some(_) => return Err("supersedes episode perintah tidak sah".to_string()),
                },
                slot_opsional,
                terlindungi: fields[9] == "1",
            });
        } else if record.key.starts_with("miss:") {
            let fields = split_fields(&record.value)?;
            if fields.len() != 3 {
                return Err("rekaman miss snapshot tidak lengkap".to_string());
            }
            misses.insert(
                (fields[0].clone(), fields[1].clone()),
                parse_u32(&fields[2])?,
            );
        } else {
            return Err(format!(
                "rekaman learn snapshot tidak dikenal: {}",
                record.key
            ));
        }
    }
    for skill in skills.values_mut() {
        let hash = name_hash(&skill.name);
        let expected = skill_step_counts.get(&hash).copied().unwrap_or(0);
        let steps = skill_steps.remove(&hash).unwrap_or_default();
        if steps.len() != expected
            || steps.keys().copied().collect::<Vec<_>>() != (0..expected).collect::<Vec<_>>()
        {
            return Err("langkah skill snapshot tidak lengkap".to_string());
        }
        skill.steps = steps.into_values().collect();
    }
    if !skill_steps.is_empty() {
        return Err("langkah skill snapshot tanpa skill".to_string());
    }
    episodes.sort_by_key(|e| e.id);
    rules.sort_by_key(|r| r.id);
    // Konstanta hanya untuk skill yang benar-benar ada.
    skill_const.retain(|name, _| skills.contains_key(name));
    episode_perintah.sort_by_key(|e| e.id);
    Ok((
        episodes,
        rules,
        skills,
        misses,
        skill_const,
        episode_perintah,
    ))
}

fn semantic_records(semantic: &SemanticStore) -> BTreeMap<String, Record> {
    let mut records = BTreeMap::new();
    for item in semantic.items() {
        let key = format!("item:{:020}", item.id);
        records.insert(
            key.clone(),
            Record {
                key,
                value: join_fields(&[
                    item.tier.label().to_string(),
                    item.created_at.to_string(),
                    item.updated_at.to_string(),
                    item.last_access_at.to_string(),
                    item.access_count.to_string(),
                    item.text.clone(),
                ]),
                updated_at: item.updated_at,
            },
        );
    }
    records
}

fn parse_semantic_records<'a>(
    records: impl Iterator<Item = &'a Record>,
) -> Result<Vec<MemoryItem>, String> {
    let mut items = Vec::new();
    for record in records {
        let Some(id) = record.key.strip_prefix("item:") else {
            return Err(format!(
                "rekaman semantik snapshot tidak dikenal: {}",
                record.key
            ));
        };
        let fields = split_fields(&record.value)?;
        if fields.len() != 6 {
            return Err("rekaman semantik snapshot tidak lengkap".to_string());
        }
        let tier = match fields[0].as_str() {
            "core" => Tier::Core,
            "recall" => Tier::Recall,
            "archival" => Tier::Archival,
            _ => return Err("tingkat semantik snapshot tidak dikenal".to_string()),
        };
        items.push(MemoryItem {
            id: parse_u64(id)?,
            text: fields[5].clone(),
            tier,
            created_at: parse_i64(&fields[1])?,
            updated_at: parse_i64(&fields[2])?,
            last_access_at: parse_i64(&fields[3])?,
            access_count: parse_u32(&fields[4])?,
            entities: Vec::new(),
            vector: Vec::new(),
        });
    }
    items.sort_by_key(|i| i.id);
    Ok(items)
}

fn route_label(route: GroundRoute) -> &'static str {
    match route {
        GroundRoute::Structural => "struktural",
        GroundRoute::TextOcr => "teks/OCR",
        GroundRoute::VisualCropZoom => "visual crop-zoom",
    }
}
