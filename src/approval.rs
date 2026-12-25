//! Persetujuan sekali pakai untuk aksi berisiko.
//!
//! Setiap permintaan persetujuan menghasilkan hash SHA-256 atas encoding
//! kanonik aksi persis + waktu kedaluwarsa + nonce acak. Hash itu adalah
//! satu-satunya kunci untuk menjalankan aksi tersebut: sekali dipakai
//! langsung hangus, kedaluwarsa ditolak, dan hash untuk aksi lain tidak
//! bisa dipakai menggantikan aksi ini. Antrian persetujuan hanya hidup
//! di memori; restart proses tidak melanjutkannya.

use std::collections::HashMap;
use std::sync::Mutex;
use std::time::{Duration, Instant};

use crate::command::{classify_action, Action, Classification};
use crate::sha256::{constant_time_eq, random_bytes, sha256_hex};

pub const DEFAULT_TTL_SECS: u64 = 120;
pub const MAX_PENDING: usize = 32;

struct Pending {
    /// Urutan pendaftaran: persetujuan suara menyetujui yang terbaru.
    seq: u64,
    action: Action,
    expiry_unix: u64,
    /// Batas monotonik: jam dinding yang dimundurkan tidak bisa
    /// memperpanjang persetujuan melewati TTL + 1 detik.
    deadline: Instant,
    nonce: Vec<u8>,
}

/// Asal persetujuan. Reset tidak pernah sah dari suara, dan
/// larangan itu ditegakkan di store ini sendiri, bukan hanya
/// dipercayakan ke pemanggil.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ApprovalSource {
    HumanText,
    BosVoice,
}

/// Hasil persetujuan suara atomik atas pendaftaran terbaru.
#[derive(Debug)]
pub enum VoiceApproval {
    Approved(Box<Action>),
    /// Terbaru adalah reset: tidak disetujui, tidak hangus.
    ResetPending,
    None,
}

pub struct ApprovalStore {
    inner: Mutex<HashMap<String, Pending>>,
    seq: Mutex<u64>,
    ttl_secs: u64,
}

impl ApprovalStore {
    pub fn new(ttl_secs: u64) -> Self {
        Self {
            inner: Mutex::new(HashMap::new()),
            seq: Mutex::new(0),
            // TTL raksasa dijepit: Instant + Duration raksasa panic.
            ttl_secs: ttl_secs.min(3_600),
        }
    }

    /// Daftarkan aksi berisiko; kembalikan (hash persetujuan, kedaluwarsa).
    pub fn request(&self, action: Action, now_unix: u64) -> Result<(String, u64), String> {
        self.request_inner(action, now_unix, false)
    }

    /// Seperti `request`, untuk baca/daftar asal rencana AI yang
    /// naik kelas berisiko karena asalnya, bukan jenis aksinya.
    pub fn request_origin_risky(
        &self,
        action: Action,
        now_unix: u64,
    ) -> Result<(String, u64), String> {
        self.request_inner(action, now_unix, true)
    }

    fn request_inner(
        &self,
        action: Action,
        now_unix: u64,
        origin_risky: bool,
    ) -> Result<(String, u64), String> {
        let origin_kind = matches!(
            action,
            Action::Read { .. }
                | Action::List
                | Action::ListWindows
                | Action::ListElements
                | Action::ActiveWindow
        ) || matches!(&action, Action::Daily(daily) if daily.reads_untrusted());
        // Pertahanan berlapis: aksi BLOCK tidak pernah boleh masuk
        // antrian persetujuan, termasuk jalur origin_risky.
        if matches!(classify_action(&action), Classification::Blocked(_)) {
            return Err("aksi BLOCK tidak pernah boleh didaftarkan untuk persetujuan".to_string());
        }
        // Baca berkas internal/keluar sandbox tidak pernah didaftarkan,
        // walau klasifikasi jenis aksinya sepele.
        if let Action::Read { path } = &action {
            if crate::sandbox::validate_relative_path(&path.to_string_lossy()).is_err() {
                return Err("aksi baca di luar sandbox tidak boleh didaftarkan".to_string());
            }
        }
        if classify_action(&action) != Classification::Risky && !(origin_risky && origin_kind) {
            return Err("hanya aksi berisiko yang bisa didaftarkan untuk persetujuan".to_string());
        }
        let expiry = now_unix.saturating_add(self.ttl_secs);
        let deadline = Instant::now() + Duration::from_secs(self.ttl_secs.saturating_add(1));
        let mut guard = self.inner.lock().unwrap_or_else(|e| e.into_inner());
        guard.retain(|_, p| p.expiry_unix >= now_unix && Instant::now() <= p.deadline);
        if guard.len() >= MAX_PENDING {
            return Err("terlalu banyak persetujuan menunggu".to_string());
        }
        loop {
            let nonce = random_bytes(16);
            let hash = sha256_hex(&action.canonical_bytes(&nonce, expiry));
            if !guard.contains_key(&hash) {
                let seq = {
                    let mut seq = self.seq.lock().unwrap_or_else(|e| e.into_inner());
                    *seq = seq.saturating_add(1);
                    *seq
                };
                guard.insert(
                    hash.clone(),
                    Pending {
                        seq,
                        action,
                        expiry_unix: expiry,
                        deadline,
                        nonce,
                    },
                );
                return Ok((hash, expiry));
            }
        }
    }

    /// Pakai persetujuan: ambil dan hanguskan secara atomik, lalu periksa
    /// kedaluwarsa dan cocokkan ulang hash terhadap aksi yang tersimpan.
    /// Panggilan paralel dengan hash sama: hanya satu yang menang.
    pub fn approve(&self, hash: &str, now_unix: u64) -> Result<Action, String> {
        self.approve_with_source(hash, now_unix, ApprovalSource::HumanText)
    }

    /// Seperti `approve`, dengan asal eksplisit: suara Bos tidak
    /// pernah bisa menyetujui Reset, walau hash-nya diketahui.
    pub fn approve_with_source(
        &self,
        hash: &str,
        now_unix: u64,
        source: ApprovalSource,
    ) -> Result<Action, String> {
        let pending = {
            let mut guard = self.inner.lock().unwrap_or_else(|e| e.into_inner());
            if source == ApprovalSource::BosVoice
                && matches!(guard.get(hash).map(|p| &p.action), Some(Action::Reset))
            {
                // Reset tidak hangus oleh percobaan suara.
                return Err("reset tidak pernah disetujui lewat suara".to_string());
            }
            guard.remove(hash)
        };
        let pending = pending.ok_or_else(|| {
            "persetujuan tidak ditemukan (sudah dipakai, dicabut, atau tidak pernah ada)"
                .to_string()
        })?;
        if now_unix > pending.expiry_unix || Instant::now() > pending.deadline {
            return Err("persetujuan sudah kedaluwarsa".to_string());
        }
        let recomputed = sha256_hex(
            &pending
                .action
                .canonical_bytes(&pending.nonce, pending.expiry_unix),
        );
        if !constant_time_eq(recomputed.as_bytes(), hash.as_bytes()) {
            return Err("hash persetujuan tidak cocok dengan aksi".to_string());
        }
        Ok(pending.action)
    }

    /// Atomik untuk suara Bos: pendaftaran terbaru diambil dan
    /// disetujui dalam satu kunci yang sama. Tidak ada jendela
    /// cek-lalu-ambil tempat Reset bisa menyela, dan Reset terbaru
    /// tidak disetujui maupun dihanguskan lewat jalur ini.
    pub fn approve_latest_voice(&self, now_unix: u64) -> Result<VoiceApproval, String> {
        let mut guard = self.inner.lock().unwrap_or_else(|e| e.into_inner());
        let newest = *self.seq.lock().unwrap_or_else(|e| e.into_inner());
        let Some(hash) = guard
            .iter()
            .find(|(_, p)| p.seq == newest)
            .map(|(hash, _)| hash.clone())
        else {
            return Ok(VoiceApproval::None);
        };
        let pending = guard.get(&hash).expect("hash baru saja ditemukan");
        if pending.expiry_unix < now_unix || Instant::now() > pending.deadline {
            guard.remove(&hash);
            return Ok(VoiceApproval::None);
        }
        if matches!(pending.action, Action::Reset) {
            return Ok(VoiceApproval::ResetPending);
        }
        let pending = guard.remove(&hash).expect("hash baru saja ditemukan");
        drop(guard);
        let recomputed = sha256_hex(
            &pending
                .action
                .canonical_bytes(&pending.nonce, pending.expiry_unix),
        );
        if !constant_time_eq(recomputed.as_bytes(), hash.as_bytes()) {
            return Err("hash persetujuan tidak cocok dengan aksi".to_string());
        }
        Ok(VoiceApproval::Approved(Box::new(pending.action)))
    }

    /// Hash persetujuan menunggu yang paling baru didaftarkan dan
    /// belum kedaluwarsa. Dipakai persetujuan suara Bos.
    pub fn latest_hash(&self, now_unix: u64) -> Option<String> {
        let mut guard = self.inner.lock().unwrap_or_else(|e| e.into_inner());
        guard.retain(|_, p| p.expiry_unix >= now_unix && Instant::now() <= p.deadline);
        // Hanya pendaftaran PALING AKHIR. Bila sudah dipakai, dibatalkan,
        // atau dilucuti, suara tidak boleh mundur ke aksi yang lebih lama.
        let newest = *self.seq.lock().unwrap_or_else(|e| e.into_inner());
        guard
            .iter()
            .find(|(_, p)| p.seq == newest)
            .map(|(hash, _)| hash.clone())
    }

    /// Apakah persetujuan terbaru adalah reset. Reset tidak pernah
    /// disetujui lewat suara: berhenti boleh siapa saja, menghidupkan
    /// lagi hanya klik/CLI pemilik.
    pub fn latest_is_reset(&self, now_unix: u64) -> bool {
        let guard = self.inner.lock().unwrap_or_else(|e| e.into_inner());
        let newest = *self.seq.lock().unwrap_or_else(|e| e.into_inner());
        guard.iter().any(|(_, p)| {
            p.seq == newest
                && p.expiry_unix >= now_unix
                && Instant::now() <= p.deadline
                && matches!(p.action, Action::Reset)
        })
    }

    /// Perintah baru menggantikan layar persetujuan: aksi lama tidak lagi
    /// bisa disetujui lewat suara (klik dengan hash tetap bisa).
    pub fn disarm_voice(&self) {
        let mut seq = self.seq.lock().unwrap_or_else(|e| e.into_inner());
        *seq = seq.saturating_add(1);
    }

    /// Cabut aksi yang sasaran/konteksnya berubah: input, tangkapan
    /// layar (isi layar berubah), dan tutup aplikasi (pekerjaan baru).
    pub fn revoke_input(&self) {
        let mut guard = self.inner.lock().unwrap_or_else(|e| e.into_inner());
        guard.retain(|_, p| {
            !matches!(
                p.action,
                Action::TypeText { .. }
                    | Action::PressKey { .. }
                    | Action::ClickMouse { .. }
                    | Action::ActivateElement { .. }
                    | Action::TypeInElement { .. }
                    | Action::Screenshot { .. }
                    | Action::CloseApp { .. }
                    // Baca/daftar asal rencana AI membaca keadaan
                    // saat dieksekusi: konteks berubah, persetujuan
                    // lama tidak lagi mewakili yang akan dibaca.
                    | Action::Read { .. }
                    | Action::List
                    | Action::ListWindows
                    | Action::ListElements
                    | Action::ActiveWindow
            ) || matches!(
                &p.action,
                Action::Daily(daily)
                    if daily.reads_untrusted()
                        || matches!(
                            daily,
                            crate::catalog::DailyAction::Screenshot { .. }
                                | crate::catalog::DailyAction::CloseTab { .. }
                                | crate::catalog::DailyAction::CloseActiveWindow { .. }
                                | crate::catalog::DailyAction::CopyTabTitle { .. }
                                | crate::catalog::DailyAction::CopyTabUrl { .. }
                        )
            )
        });
    }

    /// Aksi persis yang menunggu hash ini, tanpa menghanguskannya.
    /// Untuk membaca keadaan sebelum/sesudah saat persetujuan itu
    /// benar-benar dipakai; bukan jalan menjalankan apa pun.
    pub fn peek_action(&self, hash: &str) -> Option<Action> {
        self.inner
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .get(hash)
            .map(|pending| pending.action.clone())
    }

    /// Tolak/batalkan satu persetujuan menunggu.
    pub fn reject(&self, hash: &str) -> bool {
        let mut guard = self.inner.lock().unwrap_or_else(|e| e.into_inner());
        guard.remove(hash).is_some()
    }

    /// Cabut semua persetujuan menunggu (berhenti darurat).
    pub fn clear(&self) -> usize {
        let mut guard = self.inner.lock().unwrap_or_else(|e| e.into_inner());
        let n = guard.len();
        guard.clear();
        n
    }

    pub fn pending_count(&self, now_unix: u64) -> usize {
        let mut guard = self.inner.lock().unwrap_or_else(|e| e.into_inner());
        guard.retain(|_, p| p.expiry_unix >= now_unix && Instant::now() <= p.deadline);
        guard.len()
    }
}

/// Sidik target persis satu aksi: hash encoding kanoniknya tanpa
/// nonce/kedaluwarsa. Izin loop terikat sidik ini; target berubah
/// berarti sidik berubah dan izin lama tidak cocok lagi.
pub fn target_fingerprint(action: &Action) -> String {
    sha256_hex(&action.canonical_bytes(b"semar-loop-target", 0))
}

/// Apakah izin yang diberikan untuk `approved_fingerprint` masih
/// cocok dengan aksi yang akan dijalankan sekarang.
pub fn approval_matches_target(approved_fingerprint: &str, action: &Action) -> bool {
    constant_time_eq(
        approved_fingerprint.as_bytes(),
        target_fingerprint(action).as_bytes(),
    )
}

/// Ringkasan simulasi singkat yang wajib tampil saat izin diminta
/// (termasuk izin ulang karena target berubah): apa yang akan dan
/// tidak akan terjadi. Izin ini sekali pakai untuk aksi persis ini
/// saja dan tidak diwariskan ke langkah/siklus berikutnya.
pub fn approval_summary(action: &Action, target_changed: bool) -> String {
    let mut out = String::new();
    if target_changed {
        out.push_str("Target berubah dari yang disetujui sebelumnya; izin lama tidak berlaku.\n");
    }
    out.push_str(&format!("Akan: {}\n", action.display_exact()));
    out.push_str(
        "Tidak akan: menjalankan aksi lain, mengulang otomatis, atau memakai izin ini \
         untuk langkah berikutnya. Izin hanya sekali pakai untuk aksi persis di atas.",
    );
    out
}

impl ApprovalStore {
    /// Daftarkan izin loop untuk aksi yang naik wajib-izin karena
    /// konteks run (taint/target berubah), termasuk aksi yang
    /// biasanya sepele. Gerbangnya sama ketatnya: BLOCK, berhenti,
    /// dan reset tidak pernah bisa didaftarkan lewat jalur ini;
    /// hash-nya sekali pakai dan terikat aksi persis seperti biasa.
    pub fn request_loop_approval(
        &self,
        action: Action,
        now_unix: u64,
    ) -> Result<(String, u64), String> {
        if matches!(action, Action::Stop | Action::Reset)
            || matches!(classify_action(&action), Classification::Blocked(_))
        {
            return Err("aksi itu tidak pernah boleh didaftarkan untuk persetujuan".to_string());
        }
        if let Action::Read { path } = &action {
            if crate::sandbox::validate_relative_path(&path.to_string_lossy()).is_err() {
                return Err("aksi baca di luar sandbox tidak boleh didaftarkan".to_string());
            }
        }
        // Jalur origin_risky hanya menerima jenis baca/daftar;
        // untuk jenis lain pakai pendaftaran berisiko biasa bila
        // memang berisiko, dan tolak sisanya di sini dengan
        // pendaftaran langsung yang sama bentuknya.
        match classify_action(&action) {
            Classification::Risky => self.request(action, now_unix),
            Classification::Trivial
                if matches!(
                    action,
                    Action::Read { .. }
                        | Action::List
                        | Action::ListWindows
                        | Action::ListElements
                        | Action::ActiveWindow
                ) =>
            {
                self.request_origin_risky(action, now_unix)
            }
            Classification::Trivial => self.request_trivial_loop(action, now_unix),
            Classification::Blocked(_) => {
                Err("aksi BLOCK tidak pernah boleh didaftarkan untuk persetujuan".to_string())
            }
        }
    }

    fn request_trivial_loop(&self, action: Action, now_unix: u64) -> Result<(String, u64), String> {
        let expiry = now_unix.saturating_add(self.ttl_secs);
        let deadline = Instant::now() + Duration::from_secs(self.ttl_secs.saturating_add(1));
        let mut guard = self.inner.lock().unwrap_or_else(|e| e.into_inner());
        guard.retain(|_, p| p.expiry_unix >= now_unix && Instant::now() <= p.deadline);
        if guard.len() >= MAX_PENDING {
            return Err("terlalu banyak persetujuan menunggu".to_string());
        }
        loop {
            let nonce = random_bytes(16);
            let hash = sha256_hex(&action.canonical_bytes(&nonce, expiry));
            if !guard.contains_key(&hash) {
                let seq = {
                    let mut seq = self.seq.lock().unwrap_or_else(|e| e.into_inner());
                    *seq = seq.saturating_add(1);
                    *seq
                };
                guard.insert(
                    hash.clone(),
                    Pending {
                        seq,
                        action,
                        expiry_unix: expiry,
                        deadline,
                        nonce,
                    },
                );
                return Ok((hash, expiry));
            }
        }
    }
}

impl Default for ApprovalStore {
    fn default() -> Self {
        Self::new(DEFAULT_TTL_SECS)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::path::PathBuf;

    fn create_action(content: &str) -> Action {
        Action::CreateFile {
            path: PathBuf::from("catatan.txt"),
            content: content.to_string(),
        }
    }

    #[test]
    fn sekali_pakai_replay_ditolak() {
        let store = ApprovalStore::new(120);
        let (hash, _) = store.request(create_action("halo"), 1_000).unwrap();
        assert!(store.approve(&hash, 1_001).is_ok());
        assert!(store.approve(&hash, 1_002).is_err());
    }

    #[test]
    fn kedaluwarsa_ditolak_dan_hangus() {
        let store = ApprovalStore::new(10);
        let (hash, expiry) = store.request(create_action("halo"), 1_000).unwrap();
        assert_eq!(expiry, 1_010);
        assert!(store.approve(&hash, 1_011).is_err());
        // Sudah hangus walau waktu dimundurkan.
        assert!(store.approve(&hash, 1_005).is_err());
    }

    #[test]
    fn substitusi_hash_ditolak() {
        let store = ApprovalStore::new(120);
        let (hash_a, _) = store.request(create_action("isi A"), 1_000).unwrap();
        let (hash_b, _) = store.request(create_action("isi B"), 1_000).unwrap();
        assert_ne!(hash_a, hash_b);
        // Hash yang diubah satu karakter tidak membuka apa pun.
        let mut tampered = hash_a.clone();
        tampered.replace_range(0..1, if tampered.starts_with('0') { "1" } else { "0" });
        assert!(store.approve(&tampered, 1_001).is_err());
        // Menyetujui B hanya menjalankan B, bukan A.
        match store.approve(&hash_b, 1_001).unwrap() {
            Action::CreateFile { content, .. } => assert_eq!(content, "isi B"),
            other => panic!("aksi salah: {other:?}"),
        }
        assert!(store.approve(&hash_a, 1_001).is_ok());
    }
}

#[cfg(test)]
mod loop_approval_tests {
    use super::*;
    use crate::desktop::VolumeAction;

    #[test]
    fn ringkasan_akan_tidak_akan() {
        let action = Action::Volume {
            action: VolumeAction::Up,
        };
        let summary = approval_summary(&action, true);
        assert!(summary.contains("Target berubah"));
        assert!(summary.contains("Akan: volume naik"));
        assert!(summary.contains("Tidak akan:"));
        assert!(summary.contains("sekali pakai"));
    }

    #[test]
    fn sidik_target_berubah_bila_aksi_berubah() {
        let up = Action::Volume {
            action: VolumeAction::Up,
        };
        let down = Action::Volume {
            action: VolumeAction::Down,
        };
        let fp = target_fingerprint(&up);
        assert!(approval_matches_target(&fp, &up));
        assert!(!approval_matches_target(&fp, &down));
    }

    #[test]
    fn izin_loop_sekali_pakai_tidak_diwariskan() {
        let store = ApprovalStore::new(120);
        let action = Action::Volume {
            action: VolumeAction::Up,
        };
        let (hash, _) = store.request_loop_approval(action.clone(), 1_000).unwrap();
        assert_eq!(store.approve(&hash, 1_001).unwrap(), action);
        // Hash yang sama tidak bisa dipakai lagi untuk langkah lain.
        assert!(store.approve(&hash, 1_002).is_err());
    }

    #[test]
    fn izin_loop_menolak_stop_dan_reset() {
        let store = ApprovalStore::new(120);
        assert!(store.request_loop_approval(Action::Stop, 1_000).is_err());
        assert!(store.request_loop_approval(Action::Reset, 1_000).is_err());
        assert_eq!(store.pending_count(1_000), 0);
    }
}
