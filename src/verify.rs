//! Verifikasi sesudah aksi (postcondition).
//!
//! Sesudah aksi dijalankan, SEMAR membaca ulang keadaan sebisanya dan
//! melaporkan jujur: terverifikasi, atau tidak terverifikasi beserta
//! alasannya. Hasil tidak terverifikasi tidak pernah diklaim sukses
//! penuh, dan verifikasi yang gagal tidak memicu pengulangan otomatis
//! — mengulang aksi yang mungkin sudah berdampak lebih berbahaya
//! daripada melaporkannya.
//!
//! Semua fungsi di sini murni: masukan snapshot, keluaran vonis.

use crate::desktop::VolumeAction;
use crate::desktop_state::{
    normalize_element_name, ElementIdentity, ElementSnapshot, PngInfo, VolumeStatus, WindowSnapshot,
};

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Verification {
    Verified(String),
    Unverified(String),
}

impl Verification {
    pub fn is_verified(&self) -> bool {
        matches!(self, Verification::Verified(_))
    }

    /// Kalimat laporan untuk Bos, selalu diawali label yang jelas.
    pub fn describe(&self) -> String {
        match self {
            Verification::Verified(detail) => format!("Terverifikasi: {detail}"),
            Verification::Unverified(detail) => format!("Tidak terverifikasi: {detail}"),
        }
    }
}

fn verified(detail: impl Into<String>) -> Verification {
    Verification::Verified(detail.into())
}

fn unverified(detail: impl Into<String>) -> Verification {
    Verification::Unverified(detail.into())
}

/// Keadaan yang dibaca terlalu lambat tidak membuktikan apa-apa:
/// snapshot basi selalu tidak terverifikasi.
pub fn check_freshness(taken_ms: u64, now_ms: u64, max_age_ms: u64) -> Verification {
    if now_ms < taken_ms {
        return unverified("cap waktu keadaan tidak masuk akal");
    }
    if now_ms - taken_ms > max_age_ms {
        return unverified(format!(
            "keadaan dibaca {} ms sesudah aksi (batas {max_age_ms} ms), dianggap basi",
            now_ms - taken_ms
        ));
    }
    verified("keadaan masih segar")
}

/// Gabungkan vonis kesegaran dengan vonis isi: basi mengalahkan isi.
pub fn with_freshness(freshness: Verification, inner: Verification) -> Verification {
    match freshness {
        Verification::Unverified(_) => freshness,
        Verification::Verified(_) => inner,
    }
}

/// Fokus aplikasi terverifikasi bila tepat jendela aplikasi itu yang
/// berfokus pada snapshot sesudah aksi.
pub fn verify_focus(windows: Option<&[WindowSnapshot]>, app: &str) -> Verification {
    let Some(windows) = windows else {
        return unverified("daftar jendela tidak bisa dibaca sesudah fokus");
    };
    let wanted = app.trim().to_ascii_lowercase();
    let focused: Vec<&WindowSnapshot> = windows.iter().filter(|w| w.focused).collect();
    match focused.len() {
        0 => unverified("tidak ada jendela berfokus pada snapshot sesudah fokus"),
        1 => {
            if focused[0].app.trim().to_ascii_lowercase() == wanted {
                verified(format!("jendela {app} berfokus"))
            } else {
                unverified(format!(
                    "yang berfokus adalah {}, bukan {app}",
                    focused[0].app
                ))
            }
        }
        n => unverified(format!(
            "ada {n} jendela mengaku berfokus; keadaan tidak jelas"
        )),
    }
}

/// Tutup aplikasi terverifikasi bila tidak ada lagi jendela aplikasi
/// itu pada snapshot sesudah aksi.
pub fn verify_close(windows: Option<&[WindowSnapshot]>, app: &str) -> Verification {
    let Some(windows) = windows else {
        return unverified("daftar jendela tidak bisa dibaca sesudah tutup");
    };
    let wanted = app.trim().to_ascii_lowercase();
    let remaining = windows
        .iter()
        .filter(|w| w.app.trim().to_ascii_lowercase() == wanted)
        .count();
    if remaining == 0 {
        verified(format!("tidak ada lagi jendela {app}"))
    } else {
        unverified(format!("masih ada {remaining} jendela {app}"))
    }
}

/// Volume terverifikasi bila perubahan sebelum/sesudah searah aksi:
/// naik berarti persen bertambah, turun berarti berkurang, bisu/nyala
/// berarti keadaan bisu berbalik.
pub fn verify_volume(
    before: Option<VolumeStatus>,
    after: Option<VolumeStatus>,
    action: VolumeAction,
) -> Verification {
    let (Some(before), Some(after)) = (before, after) else {
        return unverified("keadaan volume tidak bisa dibaca lengkap");
    };
    match action {
        VolumeAction::Up => {
            if after.percent > before.percent {
                verified(format!(
                    "volume naik {}% menjadi {}%",
                    before.percent, after.percent
                ))
            } else if before.percent >= 150 && after.percent == before.percent {
                unverified("volume sudah di batas atas; kenaikan tidak terlihat")
            } else {
                unverified(format!(
                    "volume tidak naik ({}% menjadi {}%)",
                    before.percent, after.percent
                ))
            }
        }
        VolumeAction::Down => {
            if after.percent < before.percent {
                verified(format!(
                    "volume turun {}% menjadi {}%",
                    before.percent, after.percent
                ))
            } else if before.percent == 0 && after.percent == 0 {
                unverified("volume sudah 0%; penurunan tidak terlihat")
            } else {
                unverified(format!(
                    "volume tidak turun ({}% menjadi {}%)",
                    before.percent, after.percent
                ))
            }
        }
        VolumeAction::MuteToggle => {
            if after.muted != before.muted {
                verified(if after.muted {
                    "volume kini bisu"
                } else {
                    "volume kini bersuara lagi"
                })
            } else {
                unverified("keadaan bisu tidak berubah")
            }
        }
        VolumeAction::Mute => {
            if after.muted {
                verified("volume kini bisu")
            } else {
                unverified("volume belum bisu sesudah perintah bisu")
            }
        }
        VolumeAction::Unmute => {
            if !after.muted {
                verified("volume kini bersuara lagi")
            } else {
                unverified("volume masih bisu sesudah perintah nyala")
            }
        }
    }
}

fn find_identity<'a>(
    elements: &'a [ElementSnapshot],
    identity: &ElementIdentity,
) -> Option<&'a ElementSnapshot> {
    elements.iter().find(|e| identity.matches(e))
}

/// Aktifkan elemen terverifikasi bila keadaan elemen berubah sesudah
/// aksi: hilang (dialog tertutup), fokus berpindah, aktif/nonaktif
/// berbalik, atau isinya berubah. Keadaan yang sama persis berarti
/// dampaknya tidak terlihat, jadi tidak terverifikasi.
pub fn verify_activate(
    before: &ElementSnapshot,
    after: Option<&[ElementSnapshot]>,
) -> Verification {
    let Some(after) = after else {
        return unverified("daftar elemen tidak bisa dibaca sesudah aktivasi");
    };
    let identity = before.identity();
    match find_identity(after, &identity) {
        None => verified("elemen tidak ada lagi sesudah diaktifkan"),
        Some(now) => {
            if now.focused != before.focused {
                verified("fokus elemen berubah sesudah diaktifkan")
            } else if now.enabled != before.enabled {
                verified("keadaan aktif elemen berubah sesudah diaktifkan")
            } else if now.visible != before.visible {
                verified("keterlihatan elemen berubah sesudah diaktifkan")
            } else if now.value != before.value {
                verified("isi elemen berubah sesudah diaktifkan")
            } else {
                unverified("keadaan elemen sama persis; dampak aktivasi tidak terlihat")
            }
        }
    }
}

/// Ketik di kolom terverifikasi bila isi kolom sesudah aksi memuat
/// teks yang diketik persis. Isi yang tidak terbaca berarti tidak
/// terverifikasi, bukan sukses.
pub fn verify_typed(
    identity: &ElementIdentity,
    text: &str,
    after: Option<&[ElementSnapshot]>,
) -> Verification {
    let Some(after) = after else {
        return unverified("daftar elemen tidak bisa dibaca sesudah mengetik");
    };
    let Some(now) = find_identity(after, identity) else {
        return unverified("kolom tidak ditemukan lagi sesudah mengetik");
    };
    if text.is_empty() {
        return unverified("teks kosong tidak bisa diverifikasi");
    }
    match &now.value {
        None => unverified("isi kolom tidak bisa dibaca backend"),
        Some(value) => {
            // Teks harus muncul utuh di batas kata: "ya" di dalam
            // "bayar" bukan bukti teks itu yang diketik.
            let bounded = value.match_indices(text).any(|(start, _)| {
                let before_ok = value[..start]
                    .chars()
                    .next_back()
                    .is_none_or(|c| !c.is_alphanumeric());
                let after_ok = value[start + text.len()..]
                    .chars()
                    .next()
                    .is_none_or(|c| !c.is_alphanumeric());
                before_ok && after_ok
            });
            if bounded {
                verified("isi kolom memuat teks yang diketik")
            } else if normalize_element_name(value).contains(&normalize_element_name(text)) {
                unverified("isi kolom mirip tetapi tidak persis teks yang diketik")
            } else {
                unverified("isi kolom tidak memuat teks yang diketik")
            }
        }
    }
}

/// Tangkapan layar terverifikasi bila PNG sah dan berkas yang tertulis
/// berukuran persis sama dengan byte yang divalidasi.
pub fn verify_screenshot(info: &PngInfo, written_bytes: Option<usize>) -> Verification {
    match written_bytes {
        None => unverified("berkas tangkapan layar tidak bisa diperiksa sesudah ditulis"),
        Some(n) if n == info.byte_len => verified(format!(
            "PNG {}x{} tertulis utuh ({n} byte)",
            info.width, info.height
        )),
        Some(n) => unverified(format!(
            "ukuran berkas tertulis {n} byte, tidak sama dengan PNG tervalidasi {} byte",
            info.byte_len
        )),
    }
}
