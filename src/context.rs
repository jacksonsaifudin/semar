//! State konteks percakapan untuk follow-up.
//!
//! Sesudah satu tugas selesai, pemilik sering melanjutkan dengan
//! kalimat pendek: "ulangi", "yang kedua", "buka lagi", "tutup yang
//! barusan". Modul ini menyimpan rujukan terakhir secara bertipe —
//! kandidat ber-id dengan maksudnya, elemen terpilih, aplikasi dan
//! berkas terakhir, klarifikasi yang menunggu jawaban — bukan
//! riwayat mentah. Rujukan hanya sah pada epoch yang sama, selama
//! umur maksimumnya masing-masing, dan selama keadaan yang menjadi
//! dasarnya belum berubah. Ambigu, basi, atau kedaluwarsa berarti
//! klarifikasi, tidak pernah tebakan.
//!
//! Label kandidat adalah data tak tepercaya dari backend: hanya
//! untuk tampilan tersanitasi dan pencocokan nama persis, tidak
//! pernah menjadi instruksi. Aksi dibangun mesin dari maksud
//! (intent) + identitas tervalidasi, bukan dari teks label.
//! Waktu selalu diberikan pemanggil supaya perilakunya teruji
//! tanpa jam sistem.

use std::path::PathBuf;

use crate::command::{normalize_ref_name, parse_follow_up, FollowUpPhrase};
use crate::desktop_state::ElementIdentity;

/// Umur maksimum konteks follow-up umum: 5 menit.
pub const CONTEXT_TTL_MS: u64 = 5 * 60 * 1_000;
/// Umur maksimum daftar kandidat: 5 menit absolut sejak dibuat;
/// jawaban klarifikasi tidak memperpanjangnya.
pub const CANDIDATE_TTL_MS: u64 = 5 * 60 * 1_000;
/// Umur maksimum klarifikasi yang menunggu jawaban: 2 menit.
pub const PENDING_TTL_MS: u64 = 2 * 60 * 1_000;
/// Umur maksimum rujukan terpilih/aplikasi/berkas/numerik: 5 menit.
pub const REF_TTL_MS: u64 = 5 * 60 * 1_000;
/// Kandidat maksimum dalam satu daftar tawaran.
pub const MAX_CANDIDATES: usize = 20;
/// Opsi maksimum yang dienumerasi dalam satu klarifikasi.
/// Sama dengan batas tawaran pending dan jangkauan ordinal
/// (kesebelas/keduabelas), supaya yang ditampilkan selalu bisa
/// dijawab nomor maupun nama.
pub const MAX_CLARIFY_OPTIONS: usize = 12;
/// Klarifikasi maksimum per rujukan sebelum mesin berhenti
/// bertanya dan meminta perintah lengkap.
pub const MAX_CLARIFY_ATTEMPTS: u8 = 2;

/// Maksud satu daftar kandidat: memilih kandidat menjalankan
/// maksud ini lewat jalur perintah biasa yang sama.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CandidateIntent {
    Focus,
    Open,
    Close,
    Activate,
    /// Memilih mengetik teks persis yang menyertai kandidat ke
    /// kolomnya (klarifikasi grounding maksud ketik).
    Type,
    Read,
    /// Memilih hanya menandai terpilih; aktivasi butuh frasa klik.
    Info,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CandidateKind {
    App,
    Window,
    Element,
    File,
    /// Entri memori lokal pemilik: label hanya kunci+lapisan,
    /// nilai tidak pernah menjadi kandidat/instruksi.
    Memory,
}

impl CandidateKind {
    pub fn label(&self) -> &'static str {
        match self {
            CandidateKind::App => "aplikasi",
            CandidateKind::Window => "jendela",
            CandidateKind::Element => "elemen",
            CandidateKind::File => "berkas",
            CandidateKind::Memory => "memori",
        }
    }
}

/// Satu kandidat yang bisa dirujuk ordinal/nama. `id` adalah nomor
/// urut lokal monoton yang opak; label tidak pernah dijalankan.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Candidate {
    pub id: u64,
    pub kind: CandidateKind,
    /// Label aman untuk tampilan (sudah digenerikkan pemanggil:
    /// aplikasi/peran/nama berkas sandbox, bukan judul jendela,
    /// bukan isi elemen).
    pub label: String,
    /// Kunci pencocokan nama persis ternormalisasi.
    pub name_key: String,
    /// Nama aplikasi daftar aplikasi terdaftar, bila kandidat ini aplikasi yang
    /// boleh difokus/dibuka/ditutup.
    pub app: Option<String>,
    /// Identitas elemen persis, untuk kandidat elemen.
    pub element: Option<ElementIdentity>,
    /// Sidik jari kandidat grounding asal kandidat ini, bila ada:
    /// pilihan follow-up ("yang kedua") tetap terikat kandidat
    /// persis yang ditawarkan, bukan nama yang sama.
    pub grounding_fingerprint: Option<String>,
    /// Path relatif sandbox, untuk kandidat berkas.
    pub path: Option<PathBuf>,
    /// Hash judul jendela: membedakan jendela bernama sama tanpa
    /// menyimpan judulnya.
    pub title_hash: Option<String>,
    pub focused: bool,
    /// Teks persis untuk kandidat maksud ketik; tidak pernah
    /// ditampilkan di label klarifikasi atau masuk audit.
    pub text: Option<String>,
    /// Kandidat lahir dari konten tak tepercaya (judul jendela,
    /// nama elemen/berkas, run ter-taint): memilihnya untuk aksi
    /// sepele pun berlabel berisiko (audit), langsung jalan.
    pub tainted: bool,
}

impl Candidate {
    pub fn new(kind: CandidateKind, label: impl Into<String>) -> Self {
        let label = label.into();
        let name_key = normalize_ref_name(&label);
        Candidate {
            id: 0,
            kind,
            label,
            name_key,
            app: None,
            element: None,
            grounding_fingerprint: None,
            path: None,
            title_hash: None,
            focused: false,
            text: None,
            tainted: false,
        }
    }

    /// Label enumerasi klarifikasi: jenis + label tersanitasi +
    /// penanda aktif. Tidak pernah judul mentah, path penuh, atau
    /// isi elemen.
    pub fn display_label(&self) -> String {
        let base = match self.kind {
            CandidateKind::File => self
                .path
                .as_ref()
                .and_then(|p| p.file_name())
                .map(|n| n.to_string_lossy().into_owned())
                .unwrap_or_else(|| self.label.clone()),
            _ => self.label.clone(),
        };
        let safe = crate::receipt::sanitize_text(&base);
        let safe: String = safe
            .chars()
            .map(|c| {
                if c.is_control() || crate::command::is_invisible_format(c) {
                    ' '
                } else {
                    c
                }
            })
            .collect();
        let safe = safe.split_whitespace().collect::<Vec<_>>().join(" ");
        if self.focused {
            format!("{} {} (aktif)", self.kind.label(), safe)
        } else {
            format!("{} {}", self.kind.label(), safe)
        }
    }
}

/// Satu daftar kandidat dengan satu maksud. Urutan tampil adalah
/// ordinalnya; nama sama tidak pernah didedup.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CandidateSet {
    pub intent: CandidateIntent,
    pub items: Vec<Candidate>,
    pub generation: u64,
    pub created_ms: u64,
    pub epoch: u64,
    /// Hash keadaan yang menjadi dasar daftar ini; berubah berarti
    /// daftar basi. `None` berarti tidak terverifikasi, bukan sama.
    pub snapshot_hash: Option<String>,
}

impl CandidateSet {
    pub fn is_fresh(&self, now_ms: u64, epoch: u64) -> bool {
        self.epoch == epoch && now_ms.saturating_sub(self.created_ms) <= CANDIDATE_TTL_MS
    }

    pub fn by_id(&self, id: u64) -> Option<&Candidate> {
        self.items.iter().find(|c| c.id == id)
    }
}

/// Klarifikasi yang menunggu jawaban pemilik. Jawaban ordinal/nama
/// hanya sah terhadap tawaran ini: generasi sama, belum
/// kedaluwarsa, keadaan belum berubah.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PendingClarification {
    pub id: u64,
    /// Id kandidat yang ditawarkan, urutan tampil = ordinal.
    pub options: Vec<u64>,
    pub intent: CandidateIntent,
    pub generation: u64,
    pub epoch: u64,
    pub snapshot_hash: Option<String>,
    pub expires_ms: u64,
    pub attempts: u8,
}

impl PendingClarification {
    pub fn is_fresh(&self, now_ms: u64, epoch: u64) -> bool {
        self.epoch == epoch && now_ms <= self.expires_ms
    }
}

/// Kandidat yang terakhir dipilih pemilik.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SelectedRef {
    pub candidate_id: u64,
    pub kind: CandidateKind,
    pub label: String,
    pub app: Option<String>,
    pub element: Option<ElementIdentity>,
    /// Sidik jari grounding kandidat terpilih, bila asalnya
    /// deskripsi grounding.
    pub grounding_fingerprint: Option<String>,
    pub path: Option<PathBuf>,
    pub generation: u64,
    pub at_ms: u64,
    pub epoch: u64,
    /// Terpilih dari kandidat ter-taint: tindak lanjut sepele
    /// atasnya berlabel berisiko, langsung jalan.
    pub tainted: bool,
}

impl SelectedRef {
    pub fn is_fresh(&self, now_ms: u64, epoch: u64) -> bool {
        self.epoch == epoch && now_ms.saturating_sub(self.at_ms) <= REF_TTL_MS
    }
}

/// Aplikasi terakhir yang dibuka/difokus/ditutup SEMAR sendiri.
/// `name` selalu nama daftar aplikasi terdaftar; label backend tidak masuk sini.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AppRef {
    pub name: String,
    pub at_ms: u64,
    pub epoch: u64,
}

impl AppRef {
    pub fn is_fresh(&self, now_ms: u64, epoch: u64) -> bool {
        self.epoch == epoch && now_ms.saturating_sub(self.at_ms) <= REF_TTL_MS
    }
}

/// Berkas sandbox terakhir yang dibuat/dibaca SEMAR.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FileRef {
    pub path: PathBuf,
    pub at_ms: u64,
    pub epoch: u64,
}

impl FileRef {
    pub fn is_fresh(&self, now_ms: u64, epoch: u64) -> bool {
        self.epoch == epoch && now_ms.saturating_sub(self.at_ms) <= REF_TTL_MS
    }
}

/// Penyesuaian numerik terakhir (volume). Nilainya dibaca ulang
/// langsung dari perangkat saat follow-up, jadi persen di sini
/// hanya catatan terakhir yang terbaca, bukan dasar hitungan.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct NumericRef {
    pub percent: Option<u16>,
    pub at_ms: u64,
    pub epoch: u64,
}

impl NumericRef {
    pub fn is_fresh(&self, now_ms: u64, epoch: u64) -> bool {
        self.epoch == epoch && now_ms.saturating_sub(self.at_ms) <= REF_TTL_MS
    }
}

/// Hash snapshot keadaan sesudah aksi terakhir beserta cap waktunya.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SnapshotRef {
    pub hash: String,
    pub at_ms: u64,
}

/// Perbandingan snapshot tiga nilai: tidak diketahui tidak pernah
/// berarti sama.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SnapshotCompare {
    Same,
    Changed,
    Unknown,
}

pub fn compare_snapshot(saved: Option<&str>, current: Option<&str>) -> SnapshotCompare {
    match (saved, current) {
        (Some(a), Some(b)) if a == b => SnapshotCompare::Same,
        (Some(_), Some(_)) => SnapshotCompare::Changed,
        _ => SnapshotCompare::Unknown,
    }
}

/// Seluruh rujukan percakapan sesi aktif. Hanya di memori, tidak
/// pernah dikirim ke bridge, dan dibersihkan berhenti/reset.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct ContextState {
    /// Naik tiap berhenti/reset; rujukan epoch lama tidak sah.
    pub epoch: u64,
    /// Naik tiap perubahan kandidat/klarifikasi/terpilih.
    pub generation: u64,
    /// Nomor urut commit penulis konteks terakhir; pembaruan dari
    /// rencana yang lebih tua maksudnya tidak menimpa aksi pemilik
    /// yang menyela di tengah rencana.
    pub commit_seq: u64,
    pub updated_ms: u64,
    /// Tugas terakhir yang selesai, dalam kata-kata ringkas aman.
    pub last_task: Option<String>,
    /// Jenis aksi terakhir yang benar-benar terjadi.
    pub last_action_kind: Option<String>,
    /// Receipt aksi terakhir, untuk "batalkan".
    pub last_receipt_id: Option<u64>,
    pub candidate_set: Option<CandidateSet>,
    pub selected: Option<SelectedRef>,
    pub pending: Option<PendingClarification>,
    /// Aplikasi terakhir difokus/dibuka SEMAR.
    pub last_app: Option<AppRef>,
    /// Aplikasi terakhir ditutup SEMAR, untuk "buka lagi".
    pub last_closed_app: Option<AppRef>,
    /// Rujukan "tutup yang barusan" sudah habis karena aplikasi
    /// terakhir disentuh baru saja ditutup: perintah yang sama
    /// berikutnya klarifikasi, tidak diam-diam bergeser ke
    /// aplikasi sebelumnya. Sentuhan aplikasi baru menghidupkannya.
    pub close_ref_exhausted: bool,
    /// Aplikasi yang disentuh SEMAR belakangan ini, urut lama ke
    /// baru tanpa duplikat; dasar ambiguitas "tutup yang itu".
    pub app_history: Vec<AppRef>,
    pub last_file: Option<FileRef>,
    pub last_numeric: Option<NumericRef>,
    pub snapshot: Option<SnapshotRef>,
    /// Penghitung id kandidat/klarifikasi monoton.
    pub next_candidate_id: u64,
    pub next_pending_id: u64,
    // Cermin ringkas untuk pembaca lama (panel/laporan): label
    // kandidat, jendela aplikasi terakhir, dan hash snapshot.
    // Sumber kebenarannya field bertipe di atas.
    pub candidates: Vec<String>,
    pub last_app_window: Option<String>,
    pub snapshot_hash: Option<String>,
}

impl ContextState {
    pub fn new() -> Self {
        ContextState::default()
    }

    pub fn is_empty(&self) -> bool {
        self.last_task.is_none()
            && self.last_receipt_id.is_none()
            && self.candidate_set.is_none()
            && self.selected.is_none()
            && self.last_app.is_none()
            && self.last_file.is_none()
    }

    pub fn is_expired(&self, now_ms: u64) -> bool {
        self.updated_ms > 0 && now_ms.saturating_sub(self.updated_ms) > CONTEXT_TTL_MS
    }

    /// Lupakan semua rujukan dan naikkan epoch, misalnya saat
    /// berhenti darurat atau reset. Receipt di tumpukan mesin
    /// adalah urusan mesin; rujukan ke sana hilang di sini.
    pub fn clear(&mut self) {
        let epoch = self.epoch.saturating_add(1);
        self.clear_to_epoch(epoch);
    }

    pub fn clear_to_epoch(&mut self, epoch: u64) {
        let commit_seq = self.commit_seq;
        let next_candidate_id = self.next_candidate_id;
        let next_pending_id = self.next_pending_id;
        *self = ContextState {
            epoch,
            commit_seq,
            next_candidate_id,
            next_pending_id,
            ..ContextState::default()
        };
    }

    fn sync_mirrors(&mut self) {
        self.candidates = self
            .candidate_set
            .as_ref()
            .map(|set| {
                set.items
                    .iter()
                    .map(|c| crate::receipt::sanitize_text(&c.label))
                    .collect()
            })
            .unwrap_or_default();
        self.snapshot_hash = self.snapshot.as_ref().map(|s| s.hash.clone());
    }

    /// Catat snapshot keadaan sesudah aksi terakhir.
    pub fn set_snapshot(&mut self, hash: Option<String>, at_ms: u64) {
        self.snapshot = hash.map(|hash| SnapshotRef { hash, at_ms });
        self.sync_mirrors();
    }

    /// Pasang daftar kandidat baru sekaligus tawaran jawabannya:
    /// "yang kedua" sesudah daftar adalah jawaban atas tawaran yang
    /// masih segar, bukan rujukan global tanpa konteks. Id kandidat
    /// diberikan di sini, monoton dan tidak dipakai ulang.
    pub fn set_candidates(
        &mut self,
        intent: CandidateIntent,
        mut items: Vec<Candidate>,
        now_ms: u64,
        snapshot_hash: Option<String>,
    ) {
        items.truncate(MAX_CANDIDATES);
        for item in &mut items {
            self.next_candidate_id = self.next_candidate_id.saturating_add(1);
            item.id = self.next_candidate_id;
            if item.label.chars().count() > 160 {
                item.label = item.label.chars().take(160).collect();
            }
        }
        self.generation = self.generation.saturating_add(1);
        let generation = self.generation;
        let options: Vec<u64> = items
            .iter()
            .take(MAX_CLARIFY_OPTIONS)
            .map(|c| c.id)
            .collect();
        self.candidate_set = Some(CandidateSet {
            intent,
            items,
            generation,
            created_ms: now_ms,
            epoch: self.epoch,
            snapshot_hash: snapshot_hash.clone(),
        });
        self.next_pending_id = self.next_pending_id.saturating_add(1);
        self.pending = Some(PendingClarification {
            id: self.next_pending_id,
            options,
            intent,
            generation,
            epoch: self.epoch,
            snapshot_hash,
            expires_ms: now_ms.saturating_add(PENDING_TTL_MS),
            attempts: 0,
        });
        self.selected = None;
        self.updated_ms = now_ms;
        self.sync_mirrors();
    }

    /// Buang daftar kandidat + tawaran jawabannya (keadaan berubah
    /// oleh aksi lain, atau daftar kedaluwarsa).
    pub fn clear_candidates(&mut self) {
        // Selalu naik: clear adalah invalidasi rujukan, termasuk
        // saat daftar sudah kosong, supaya generasi lama tidak
        // pernah cocok lagi dengan daftar berikutnya.
        self.generation = self.generation.saturating_add(1);
        self.candidate_set = None;
        self.pending = None;
        // Pilihan terpilih adalah bagian dari daftar kandidat:
        // membiarkannya hidup membuat "klik yang itu" melewati cek
        // kesegaran snapshot daftar yang sudah dibersihkan.
        self.selected = None;
        self.sync_mirrors();
    }

    /// Persempit opsi klarifikasi yang menunggu (mis. sisa sesudah
    /// "bukan yang itu", atau duplikat nama saja). Hanya boleh
    /// mempersempit tawaran yang sudah ada: opsi di luar tawaran
    /// asal dibuang, kedaluwarsa tidak pernah melewati kedaluwarsa
    /// asal, dan tanpa tawaran asal tidak ada tawaran baru yang
    /// dihidupkan dari sini.
    pub fn narrow_pending(
        &mut self,
        options: Vec<u64>,
        intent: CandidateIntent,
        now_ms: u64,
        snapshot_hash: Option<String>,
    ) {
        let Some(existing) = self.pending.clone() else {
            return;
        };
        let mut narrowed: Vec<u64> = Vec::new();
        for id in options {
            if existing.options.contains(&id) && !narrowed.contains(&id) {
                narrowed.push(id);
            }
            if narrowed.len() >= MAX_CLARIFY_OPTIONS {
                break;
            }
        }
        self.next_pending_id = self.next_pending_id.saturating_add(1);
        self.pending = Some(PendingClarification {
            id: self.next_pending_id,
            options: narrowed,
            intent,
            generation: existing.generation,
            epoch: existing.epoch,
            snapshot_hash,
            expires_ms: existing
                .expires_ms
                .min(now_ms.saturating_add(PENDING_TTL_MS)),
            attempts: existing.attempts,
        });
    }

    /// Tandai kandidat sebagai terpilih.
    pub fn select(&mut self, candidate: &Candidate, now_ms: u64) {
        self.generation = self.generation.saturating_add(1);
        self.selected = Some(SelectedRef {
            candidate_id: candidate.id,
            kind: candidate.kind,
            label: candidate.label.clone(),
            app: candidate.app.clone(),
            element: candidate.element.clone(),
            grounding_fingerprint: candidate.grounding_fingerprint.clone(),
            path: candidate.path.clone(),
            generation: self
                .candidate_set
                .as_ref()
                .map(|set| set.generation)
                .unwrap_or(self.generation),
            at_ms: now_ms,
            epoch: self.epoch,
            tainted: candidate.tainted,
        });
        self.updated_ms = now_ms;
    }

    /// Catat aplikasi yang baru dibuka/difokus SEMAR.
    pub fn note_app(&mut self, name: &str, now_ms: u64) {
        let app_ref = AppRef {
            name: name.to_string(),
            at_ms: now_ms,
            epoch: self.epoch,
        };
        self.app_history.retain(|a| a.name != name);
        self.app_history.push(app_ref.clone());
        while self.app_history.len() > MAX_CLARIFY_OPTIONS {
            self.app_history.remove(0);
        }
        self.last_app = Some(app_ref);
        self.close_ref_exhausted = false;
        if self
            .last_closed_app
            .as_ref()
            .is_some_and(|closed| closed.name == name)
        {
            self.last_closed_app = None;
        }
        self.last_app_window = Some(crate::receipt::sanitize_text(name));
    }

    /// Catat aplikasi yang baru ditutup SEMAR.
    pub fn note_closed_app(&mut self, name: &str, now_ms: u64) {
        if self.last_app.as_ref().is_some_and(|a| a.name == name) {
            // Yang barusan disentuh sudah ditutup: rujukan tutup
            // berikutnya habis, bukan bergeser ke aplikasi lama.
            self.close_ref_exhausted = true;
        }
        self.app_history.retain(|a| a.name != name);
        if self.last_app.as_ref().is_some_and(|a| a.name == name) {
            self.last_app = self.app_history.last().cloned();
        }
        self.last_closed_app = Some(AppRef {
            name: name.to_string(),
            at_ms: now_ms,
            epoch: self.epoch,
        });
    }

    /// Teks klarifikasi terenumerasi dari opsi yang ditawarkan.
    /// Maksimum dua belas opsi bernomor; ordinal adalah pembedanya
    /// bila dua label tidak terbedakan tanpa data sensitif.
    pub fn clarify_text(&self, reason: &str, option_ids: &[u64]) -> String {
        let mut lines = vec![format!("{reason} Yang mana, Bos? Pilih nomornya:")];
        if let Some(set) = &self.candidate_set {
            for (index, id) in option_ids.iter().take(MAX_CLARIFY_OPTIONS).enumerate() {
                if let Some(candidate) = set.by_id(*id) {
                    lines.push(format!("{}. {}", index + 1, candidate.display_label()));
                }
            }
        }
        lines.join("\n")
    }

    /// Selesaikan frasa dasar ("ulangi"/"batalkan"/"yang tadi")
    /// terhadap konteks ini. Frasa yang lebih kaya diselesaikan
    /// mesin dari state bertipe yang sama; di sini hanya tiga
    /// maksud dasar supaya pembaca lama tetap punya jawaban jujur.
    ///
    /// Snapshot yang tidak diketahui tidak pernah berarti sama:
    /// rujukan yang dasar keadaannya tidak terverifikasi dijawab
    /// klarifikasi, bukan diteruskan apa adanya.
    pub fn resolve_follow_up(
        &self,
        text: &str,
        now_ms: u64,
        current_snapshot: Option<&str>,
    ) -> Option<FollowUp> {
        let phrase = parse_follow_up(text)?;
        if !matches!(
            phrase,
            FollowUpPhrase::Repeat | FollowUpPhrase::Undo | FollowUpPhrase::Last
        ) {
            return None;
        }
        if self.is_empty() {
            return Some(FollowUp::Clarify(
                "Belum ada tugas sebelumnya yang bisa dilanjutkan. Mau mengerjakan apa?"
                    .to_string(),
            ));
        }
        if self.is_expired(now_ms) {
            return Some(FollowUp::Expired);
        }
        let saved = self
            .snapshot
            .as_ref()
            .map(|s| s.hash.as_str())
            .or(self.snapshot_hash.as_deref());
        if compare_snapshot(saved, current_snapshot) != SnapshotCompare::Same {
            return Some(FollowUp::Clarify(
                "Keadaan sudah berubah atau tidak terverifikasi sejak tugas terakhir. Maksudnya yang mana?"
                    .to_string(),
            ));
        }
        Some(match phrase {
            FollowUpPhrase::Repeat => match &self.last_task {
                Some(task) if !task.trim().is_empty() => FollowUp::Repeat,
                _ => FollowUp::Clarify(
                    "Tidak ada tugas terakhir yang bisa diulangi. Ulangi yang mana?".to_string(),
                ),
            },
            FollowUpPhrase::Undo => match self.last_receipt_id {
                Some(_) => FollowUp::Undo,
                None => {
                    FollowUp::Clarify("Tidak ada aksi terakhir yang bisa dibatalkan.".to_string())
                }
            },
            _ => {
                let labels: Vec<String> = match &self.candidate_set {
                    Some(set) => set.items.iter().map(|c| c.label.clone()).collect(),
                    None => self.candidates.clone(),
                };
                match labels.as_slice() {
                    [only] => FollowUp::LastCandidate(only.clone()),
                    [] => FollowUp::Clarify(
                        "Tidak ada kandidat dari tugas terakhir. Yang mana maksudnya?".to_string(),
                    ),
                    many => FollowUp::Clarify(format!(
                        "Ada {} kandidat dari tugas terakhir. Yang mana?",
                        many.len()
                    )),
                }
            }
        })
    }
}

/// Hasil penyelesaian frasa dasar terhadap konteks.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum FollowUp {
    Repeat,
    Undo,
    LastCandidate(String),
    Clarify(String),
    Expired,
}
