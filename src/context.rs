//! State konteks minimal untuk follow-up sederhana.
//!
//! Sesudah satu tugas selesai, pemilik sering melanjutkan dengan
//! kalimat pendek: "ulangi", "batalkan", "yang tadi". Modul ini
//! menyimpan rujukan terakhir secara bertipe (bukan riwayat mentah)
//! dan menyelesaikan follow-up itu hanya bila rujukannya tunggal,
//! masih segar, dan keadaan sekarang masih cocok dengan snapshot
//! terakhir. Bila ambigu, basi, atau kedaluwarsa, jawabannya
//! klarifikasi — tidak pernah tebakan.
//!
//! Konteks hidup maks 5 menit sejak aksi terakhir dan hanya di
//! dalam sesi yang dibuka pemilik; waktu selalu diberikan pemanggil
//! supaya perilakunya teruji tanpa jam sistem.

/// Umur maksimum konteks follow-up: 5 menit sejak aksi terakhir.
pub const CONTEXT_TTL_MS: u64 = 5 * 60 * 1_000;

/// Rujukan terakhir yang boleh dipakai follow-up.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct ContextState {
    /// Tugas terakhir yang selesai, dalam kata-kata ringkas.
    pub last_task: Option<String>,
    /// Receipt aksi terakhir, untuk "batalkan".
    pub last_receipt_id: Option<u64>,
    /// Kandidat yang dihasilkan langkah terakhir, bila ada.
    pub candidates: Vec<String>,
    /// Jendela aplikasi terakhir yang disentuh tugas.
    pub last_app_window: Option<String>,
    /// Hash snapshot keadaan sesudah aksi terakhir; dipakai
    /// memeriksa konteks belum basi.
    pub snapshot_hash: Option<String>,
    /// Cap waktu aksi terakhir (milidetik, dari jam pemanggil).
    pub updated_ms: u64,
}

impl ContextState {
    pub fn new() -> Self {
        ContextState::default()
    }

    /// Belum ada rujukan apa pun yang bisa dilanjutkan.
    pub fn is_empty(&self) -> bool {
        self.last_task.is_none() && self.last_receipt_id.is_none() && self.candidates.is_empty()
    }

    pub fn is_expired(&self, now_ms: u64) -> bool {
        now_ms.saturating_sub(self.updated_ms) > CONTEXT_TTL_MS
    }

    /// Lupakan semua rujukan, misalnya saat sesi ditutup pemilik.
    pub fn clear(&mut self) {
        *self = ContextState::default();
    }

    /// Selesaikan kalimat follow-up pemilik terhadap konteks ini.
    ///
    /// Mengembalikan `None` untuk teks yang bukan follow-up yang
    /// dikenal — teks itu urusan parser perintah biasa. Follow-up
    /// yang dikenal tetapi rujukannya tidak tunggal, sudah basi,
    /// atau kedaluwarsa menghasilkan `Clarify`/`Expired`, bukan
    /// tebakan. `current_snapshot` adalah hash keadaan sekarang
    /// bila pemanggil sempat membacanya; tanpa itu kebasian tidak
    /// bisa diperiksa dan follow-up diteruskan apa adanya.
    pub fn resolve_follow_up(
        &self,
        text: &str,
        now_ms: u64,
        current_snapshot: Option<&str>,
    ) -> Option<FollowUp> {
        let phrase = normalize(text);
        let kind = match phrase.as_str() {
            "ulangi" | "ulangi lagi" | "ulangi itu" | "ulangi yang tadi" | "repeat"
            | "repeat that" | "do it again" => Phrase::Repeat,
            "batalkan" | "batalkan yang tadi" | "batalkan itu" | "undo" | "undo that" => {
                Phrase::Undo
            }
            "yang tadi" | "yang terakhir" | "the last one" | "last one" => Phrase::Last,
            _ => return None,
        };

        if self.is_empty() {
            return Some(FollowUp::Clarify(
                "Belum ada tugas sebelumnya yang bisa dilanjutkan. Mau mengerjakan apa?"
                    .to_string(),
            ));
        }
        if self.is_expired(now_ms) {
            return Some(FollowUp::Expired);
        }
        if let (Some(saved), Some(current)) = (&self.snapshot_hash, current_snapshot) {
            if saved != current {
                return Some(FollowUp::Clarify(
                    "Keadaan sudah berubah sejak tugas terakhir. Maksudnya yang mana?".to_string(),
                ));
            }
        }

        Some(match kind {
            Phrase::Repeat => match &self.last_task {
                Some(task) if !task.trim().is_empty() => FollowUp::Repeat,
                _ => FollowUp::Clarify(
                    "Tidak ada tugas terakhir yang bisa diulangi. Ulangi yang mana?".to_string(),
                ),
            },
            Phrase::Undo => match self.last_receipt_id {
                Some(_) => FollowUp::Undo,
                None => {
                    FollowUp::Clarify("Tidak ada aksi terakhir yang bisa dibatalkan.".to_string())
                }
            },
            Phrase::Last => match self.candidates.as_slice() {
                [only] => FollowUp::LastCandidate(only.clone()),
                [] => FollowUp::Clarify(
                    "Tidak ada kandidat dari tugas terakhir. Yang mana maksudnya?".to_string(),
                ),
                many => FollowUp::Clarify(format!(
                    "Ada {} kandidat dari tugas terakhir. Yang mana?",
                    many.len()
                )),
            },
        })
    }
}

/// Hasil penyelesaian satu follow-up.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum FollowUp {
    /// Ulangi tugas terakhir (`ContextState::last_task`).
    Repeat,
    /// Batalkan aksi terakhir (`ContextState::last_receipt_id`);
    /// boleh tidaknya tetap ditentukan receipt-nya.
    Undo,
    /// Satu-satunya kandidat dari langkah terakhir.
    LastCandidate(String),
    /// Rujukan ambigu atau basi: tanyakan satu pertanyaan ini,
    /// jangan menebak.
    Clarify(String),
    /// Konteks sudah kedaluwarsa; minta pemilik menyebut ulang
    /// tugasnya secara lengkap.
    Expired,
}

enum Phrase {
    Repeat,
    Undo,
    Last,
}

/// Kecilkan huruf, rapikan spasi, buang tanda baca akhir dan kata
/// pembuka sopan, supaya "Tolong ulangi." dan "ulangi" sama.
fn normalize(text: &str) -> String {
    let lowered = text.trim().to_lowercase();
    let trimmed = lowered.trim_end_matches(['.', '!', '?']);
    let words: Vec<&str> = trimmed.split_whitespace().collect();
    let words = match words.first() {
        Some(&"tolong") | Some(&"please") => &words[1..],
        _ => &words[..],
    };
    words.join(" ")
}
