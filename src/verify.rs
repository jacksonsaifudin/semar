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

use crate::catalog::DailyAction;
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

fn count_app_windows(windows: &[WindowSnapshot], app: &str) -> usize {
    let wanted = app.trim().to_ascii_lowercase();
    windows
        .iter()
        .filter(|w| w.app.trim().to_ascii_lowercase() == wanted)
        .count()
}

/// Tutup aplikasi terverifikasi bila tidak ada lagi jendela aplikasi
/// itu pada snapshot sesudah aksi.
///
/// Daftar kosong tidak pernah cukup: daftar kosong juga berarti
/// backend tidak mengembalikan apa-apa atau aplikasi itu memang
/// tidak pernah ada, jadi ketiadaan di daftar kosong bukan bukti
/// aplikasi tertutup. Pemanggil yang punya snapshot sebelum aksi
/// wajib memakai `verify_close_transition`, yang membuktikan
/// aplikasi itu ada sebelum dan hilang sesudah.
pub fn verify_close(windows: Option<&[WindowSnapshot]>, app: &str) -> Verification {
    let Some(windows) = windows else {
        return unverified("daftar jendela tidak bisa dibaca sesudah tutup");
    };
    if windows.is_empty() {
        return unverified(
            "daftar jendela sesudah tutup kosong; tidak terbukti aplikasi itu ada sebelumnya",
        );
    }
    let remaining = count_app_windows(windows, app);
    if remaining == 0 {
        verified(format!("tidak ada lagi jendela {app}"))
    } else {
        unverified(format!("masih ada {remaining} jendela {app}"))
    }
}

/// Tutup aplikasi terverifikasi hanya bila aplikasi itu benar-benar
/// ada pada snapshot sebelum aksi dan tidak ada lagi sesudahnya.
/// Aplikasi yang sejak awal tidak ada tidak pernah dihitung tertutup,
/// dan snapshot yang hilang di sisi mana pun tidak membuktikan
/// apa-apa.
pub fn verify_close_transition(
    before: Option<&[WindowSnapshot]>,
    after: Option<&[WindowSnapshot]>,
    app: &str,
) -> Verification {
    let Some(before) = before else {
        return unverified("daftar jendela tidak bisa dibaca sebelum tutup");
    };
    let Some(after) = after else {
        return unverified("daftar jendela tidak bisa dibaca sesudah tutup");
    };
    if count_app_windows(before, app) == 0 {
        return unverified(format!(
            "aplikasi {app} tidak ada pada daftar sebelum tutup; penutupannya tidak terbukti"
        ));
    }
    let remaining = count_app_windows(after, app);
    if remaining == 0 {
        verified(format!(
            "jendela {app} ada sebelum dan hilang sesudah tutup"
        ))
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

/// Aktifkan elemen terverifikasi hanya oleh bukti kuat sesudah
/// aksi: elemen hilang (konsisten dengan aktivasi, misalnya dialog
/// tertutup — bukan klaim pasti sebabnya), aktif/nonaktif berbalik,
/// keterlihatan berubah, atau isinya berubah.
///
/// Fokus yang berubah saja adalah bukti lemah: fokus berpindah juga
/// karena pengguna/aksi lain, jadi sendirian ia tidak terverifikasi.
/// Identitas yang cocok ke lebih dari satu elemen ambigu dan tidak
/// pernah terverifikasi. Keadaan sama persis juga tidak.
pub fn verify_activate(
    before: &ElementSnapshot,
    after: Option<&[ElementSnapshot]>,
) -> Verification {
    let Some(after) = after else {
        return unverified("daftar elemen tidak bisa dibaca sesudah aktivasi");
    };
    if after.is_empty() {
        // Daftar kosong bukan bukti elemen hilang karena aktivasi:
        // backend yang mengembalikan nol elemen (pohon gagal dibaca,
        // jendela berpindah) tampak sama. Sama seperti verify_close,
        // ketiadaan di daftar kosong tidak terverifikasi.
        return unverified(
            "daftar elemen sesudah aktivasi kosong; hilangnya elemen tidak terbukti",
        );
    }
    let identity = before.identity();
    let mut matches = after.iter().filter(|e| identity.matches(e));
    let first = matches.next();
    if matches.next().is_some() {
        return unverified("elemen cocok ke lebih dari satu elemen; keadaan ambigu");
    }
    match first {
        None => verified("elemen tidak ada lagi sesudah diaktifkan, konsisten dengan aktivasi"),
        Some(now) => {
            if now.enabled != before.enabled {
                verified("keadaan aktif elemen berubah sesudah diaktifkan")
            } else if now.visible != before.visible {
                verified("keterlihatan elemen berubah sesudah diaktifkan")
            } else if now.value != before.value {
                verified("isi elemen berubah sesudah diaktifkan")
            } else if now.focused != before.focused {
                unverified(
                    "hanya fokus elemen yang berubah; itu bukti lemah, dampak aktivasi tidak terbukti",
                )
            } else {
                unverified("keadaan elemen sama persis; dampak aktivasi tidak terlihat")
            }
        }
    }
}

/// Teks muncul utuh di batas kata: "ya" di dalam "bayar" bukan
/// bukti teks itu yang diketik.
fn contains_bounded(value: &str, text: &str) -> bool {
    if text.is_empty() {
        return false;
    }
    value.match_indices(text).any(|(start, _)| {
        let before_ok = value[..start]
            .chars()
            .next_back()
            .is_none_or(|c| !c.is_alphanumeric());
        let after_ok = value[start + text.len()..]
            .chars()
            .next()
            .is_none_or(|c| !c.is_alphanumeric());
        before_ok && after_ok
    })
}

/// Ketik di kolom terverifikasi bila isi kolom sesudah aksi memuat
/// teks yang diketik persis. Isi yang tidak terbaca berarti tidak
/// terverifikasi, bukan sukses. Identitas yang cocok ke lebih dari
/// satu elemen ambigu dan tidak pernah terverifikasi.
///
/// Fungsi ini hanya melihat keadaan sesudah: teks yang sudah ada
/// sebelum mengetik bisa tampak seperti hasil ketikan. Pemanggil
/// yang punya snapshot sebelum wajib memakai
/// `verify_typed_transition`.
pub fn verify_typed(
    identity: &ElementIdentity,
    text: &str,
    after: Option<&[ElementSnapshot]>,
) -> Verification {
    let Some(after) = after else {
        return unverified("daftar elemen tidak bisa dibaca sesudah mengetik");
    };
    let mut matches = after.iter().filter(|e| identity.matches(e));
    let Some(now) = matches.next() else {
        return unverified("kolom tidak ditemukan lagi sesudah mengetik");
    };
    if matches.next().is_some() {
        return unverified("kolom cocok ke lebih dari satu elemen; keadaan ambigu");
    }
    if text.is_empty() {
        return unverified("teks kosong tidak bisa diverifikasi");
    }
    match &now.value {
        None => unverified("isi kolom tidak bisa dibaca backend"),
        Some(value) => {
            if contains_bounded(value, text) {
                verified("isi kolom memuat teks yang diketik")
            } else if normalize_element_name(value).contains(&normalize_element_name(text)) {
                unverified("isi kolom mirip tetapi tidak persis teks yang diketik")
            } else {
                unverified("isi kolom tidak memuat teks yang diketik")
            }
        }
    }
}

/// Ketik di kolom terverifikasi hanya bila isi kolom berubah dari
/// sebelum ke sesudah dan isi sesudah memuat teks yang diketik
/// persis di batas kata. Isi yang sama persis dengan sebelum —
/// termasuk teks yang memang sudah ada di kolom — bukan bukti
/// ketikan mendarat.
pub fn verify_typed_transition(
    before: &ElementSnapshot,
    text: &str,
    after: Option<&[ElementSnapshot]>,
) -> Verification {
    let identity = before.identity();
    let verdict = verify_typed(&identity, text, after);
    if !verdict.is_verified() {
        return verdict;
    }
    let now = after.and_then(|all| find_identity(all, &identity));
    match now {
        Some(now) if now.value != before.value => {
            verified("isi kolom berubah dan memuat teks yang diketik")
        }
        _ => unverified("isi kolom sama dengan sebelum mengetik; ketikan tidak terbukti"),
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

// ---- Invariant langkah loop observasi (tiga keadaan) ----
//
// `Verification` lama hanya membedakan terverifikasi / tidak. Loop
// butuh membedakan "terbukti gagal" (boleh retry bila non-berisiko)
// dari "tidak bisa diverifikasi" (jujur tidak_terverifikasi, bukan
// berhasil, dan retry tidak akan membuktikan apa-apa). Vonis di
// sini murni dari snapshot sebelum/sesudah; penilaian AI tidak
// pernah ikut menentukan lanjut/berhenti.

use crate::command::Action;

/// Vonis invariant satu langkah loop.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Invariant {
    Verified(String),
    /// Keadaan sesudah terbaca dan invariant terbukti tidak terpenuhi.
    Failed(String),
    /// Invariant tidak bisa diperiksa dari keadaan yang terbaca.
    Unverifiable(String),
}

impl Invariant {
    pub fn label(&self) -> &'static str {
        match self {
            Invariant::Verified(_) => "terverifikasi",
            Invariant::Failed(_) => "gagal",
            Invariant::Unverifiable(_) => "tidak_terverifikasi",
        }
    }

    pub fn is_verified(&self) -> bool {
        matches!(self, Invariant::Verified(_))
    }

    pub fn describe(&self) -> String {
        match self {
            Invariant::Verified(d) => format!("Terverifikasi: {d}"),
            Invariant::Failed(d) => format!("Gagal verifikasi: {d}"),
            Invariant::Unverifiable(d) => format!("Tidak terverifikasi: {d}"),
        }
    }
}

fn inv_ok(detail: impl Into<String>) -> Invariant {
    Invariant::Verified(detail.into())
}
fn inv_failed(detail: impl Into<String>) -> Invariant {
    Invariant::Failed(detail.into())
}
fn inv_unknown(detail: impl Into<String>) -> Invariant {
    Invariant::Unverifiable(detail.into())
}

/// Keadaan terstruktur yang dibaca di sekitar satu langkah. `None`
/// berarti backend tidak bisa membacanya — bukan berarti kosong.
/// Isi teks di dalamnya (judul/nama) data tak tepercaya dan tidak
/// pernah ditafsirkan sebagai perintah oleh pemeriksa ini.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct ObservedState {
    pub windows: Option<Vec<WindowSnapshot>>,
    pub elements: Option<Vec<ElementSnapshot>>,
    pub volume: Option<VolumeStatus>,
    /// `None` = tidak diperiksa; `Some(None)` = berkas tidak ada;
    /// `Some(Some(n))` = berkas ada sebesar n byte.
    pub file_len: Option<Option<u64>>,
    /// Nilai pengaturan numerik terbaca (mis. persen), bila ada.
    pub setting_value: Option<Option<i64>>,
    /// Dialog teramati: `None` = tidak bisa ditentukan.
    pub dialog_present: Option<bool>,
}

impl ObservedState {
    pub fn active_app(&self) -> Option<&str> {
        self.windows
            .as_ref()?
            .iter()
            .find(|w| w.focused)
            .map(|w| w.app.as_str())
    }
}

/// Harapan invariant eksplisit untuk langkah yang invariantnya tidak
/// bisa diturunkan dari aksinya saja (dialog, rentang pengaturan).
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Expectation {
    ActiveWindowApp(String),
    ElementState {
        name: String,
        enabled: Option<bool>,
        visible: Option<bool>,
    },
    DialogPresent(bool),
    DialogGone,
    FileExactSize(u64),
    FileNonEmpty,
    SettingRange {
        min: i64,
        max: i64,
    },
}

/// Periksa satu harapan terhadap keadaan sesudah (dan sebelum untuk
/// transisi dialog/berkas). Tidak terbaca = tidak_terverifikasi,
/// terbaca tetapi tidak cocok = gagal.
pub fn verify_expectation(
    expectation: &Expectation,
    before: &ObservedState,
    after: &ObservedState,
) -> Invariant {
    match expectation {
        Expectation::ActiveWindowApp(app) => match &after.windows {
            None => inv_unknown("daftar jendela tidak bisa dibaca sesudah langkah"),
            Some(windows) => {
                let focused: Vec<&WindowSnapshot> = windows.iter().filter(|w| w.focused).collect();
                match focused.len() {
                    0 => inv_failed("tidak ada jendela berfokus sesudah langkah"),
                    1 if focused[0].app.trim().eq_ignore_ascii_case(app.trim()) => {
                        inv_ok(format!("jendela aktif adalah {app}"))
                    }
                    1 => inv_failed(format!(
                        "jendela aktif bukan {app} (aplikasi lain yang berfokus)"
                    )),
                    _ => inv_unknown("lebih dari satu jendela mengaku berfokus; ambigu"),
                }
            }
        },
        Expectation::ElementState {
            name,
            enabled,
            visible,
        } => match &after.elements {
            None => inv_unknown("daftar elemen tidak bisa dibaca sesudah langkah"),
            Some(elements) => {
                let wanted = normalize_element_name(name);
                let matches: Vec<&ElementSnapshot> = elements
                    .iter()
                    .filter(|e| normalize_element_name(&e.name) == wanted)
                    .collect();
                match matches.len() {
                    0 => inv_failed("elemen target tidak ditemukan sesudah langkah"),
                    1 => {
                        let e = matches[0];
                        if enabled.is_some_and(|want| e.enabled != want) {
                            inv_failed("status aktif elemen tidak sesuai harapan")
                        } else if visible.is_some_and(|want| e.visible != want) {
                            inv_failed("keterlihatan elemen tidak sesuai harapan")
                        } else {
                            inv_ok("status elemen sesuai harapan")
                        }
                    }
                    _ => inv_unknown("elemen target cocok ke lebih dari satu elemen; ambigu"),
                }
            }
        },
        Expectation::DialogPresent(want) => match after.dialog_present {
            None => inv_unknown("keberadaan dialog tidak bisa ditentukan"),
            Some(got) if got == *want => inv_ok(if *want {
                "dialog konfirmasi muncul"
            } else {
                "tidak ada dialog"
            }),
            Some(_) => inv_failed(if *want {
                "dialog konfirmasi tidak muncul"
            } else {
                "dialog masih terbuka"
            }),
        },
        Expectation::DialogGone => match (before.dialog_present, after.dialog_present) {
            (Some(true), Some(false)) => inv_ok("dialog ada sebelum dan hilang sesudah"),
            (Some(true), Some(true)) => inv_failed("dialog masih terbuka sesudah langkah"),
            (Some(false), _) => {
                inv_unknown("dialog tidak ada sebelum langkah; hilangnya tidak terbukti")
            }
            _ => inv_unknown("keberadaan dialog tidak bisa ditentukan lengkap"),
        },
        Expectation::FileExactSize(size) => match after.file_len {
            None => inv_unknown("berkas target tidak bisa diperiksa sesudah langkah"),
            Some(None) => inv_failed("berkas target tidak ada sesudah langkah"),
            Some(Some(n)) if n == *size => inv_ok(format!("berkas ada sebesar {n} byte")),
            Some(Some(n)) => inv_failed(format!(
                "ukuran berkas {n} byte, bukan {size} byte yang diharapkan"
            )),
        },
        Expectation::FileNonEmpty => match after.file_len {
            None => inv_unknown("berkas target tidak bisa diperiksa sesudah langkah"),
            Some(None) => inv_failed("berkas target tidak ada sesudah langkah"),
            Some(Some(0)) => inv_failed("berkas target kosong"),
            Some(Some(n)) => inv_ok(format!("berkas ada sebesar {n} byte")),
        },
        Expectation::SettingRange { min, max } => {
            if min > max {
                return inv_unknown("rentang pengaturan yang diminta tidak masuk akal");
            }
            match after.setting_value {
                None | Some(None) => {
                    inv_unknown("nilai pengaturan tidak bisa dibaca sesudah langkah")
                }
                Some(Some(v)) if (*min..=*max).contains(&v) => {
                    inv_ok(format!("nilai pengaturan {v} dalam rentang {min}..={max}"))
                }
                Some(Some(v)) => inv_failed(format!(
                    "nilai pengaturan {v} di luar rentang {min}..={max}"
                )),
            }
        }
    }
}

/// Turunkan invariant dari jenis langkah dan periksa. Jenis langkah
/// tanpa invariant lokal yang bisa dibaca (ketik bebas, tekan
/// tombol, klik, URL, gerak kursor) jujur tidak_terverifikasi.
pub fn verify_step_invariant(
    action: &Action,
    before: &ObservedState,
    after: &ObservedState,
) -> Invariant {
    match action {
        Action::FocusApp { name } | Action::OpenApp { name } | Action::RunApp { name } => {
            verify_expectation(&Expectation::ActiveWindowApp(name.clone()), before, after)
        }
        Action::CloseApp { name } => {
            match verify_close_transition(before.windows.as_deref(), after.windows.as_deref(), name)
            {
                Verification::Verified(d) => inv_ok(d),
                Verification::Unverified(d) => {
                    // Terbaca lengkap dan aplikasi masih ada = gagal;
                    // snapshot hilang/kosong = tidak terverifikasi.
                    let readable = before.windows.is_some() && after.windows.is_some();
                    let still_there = after
                        .windows
                        .as_ref()
                        .is_some_and(|ws| count_app_windows(ws, name) > 0);
                    if readable && still_there {
                        inv_failed(d)
                    } else {
                        inv_unknown(d)
                    }
                }
            }
        }
        Action::CreateFile { content, .. } => verify_expectation(
            &Expectation::FileExactSize(content.len() as u64),
            before,
            after,
        ),
        Action::Screenshot { .. } => verify_expectation(&Expectation::FileNonEmpty, before, after),
        Action::Volume { action } => match (before.volume, after.volume) {
            (Some(b), Some(a)) => match verify_volume(Some(b), Some(a), *action) {
                Verification::Verified(d) => inv_ok(d),
                // Terbaca lengkap tetapi tidak berubah searah aksi:
                // terbukti tidak mendarat (atau mentok di batas).
                Verification::Unverified(d) => inv_failed(d),
            },
            _ => inv_unknown("keadaan volume tidak bisa dibaca lengkap"),
        },
        Action::ActivateElement { identity, .. } => {
            let (Some(identity), Some(before_elements)) = (identity, &before.elements) else {
                return inv_unknown("identitas/snapshot elemen sebelum aktivasi tidak tersedia");
            };
            let Some(before_el) = find_identity(before_elements, identity) else {
                return inv_unknown("elemen target tidak ada pada snapshot sebelum aktivasi");
            };
            match verify_activate(before_el, after.elements.as_deref()) {
                Verification::Verified(d) => inv_ok(d),
                Verification::Unverified(d) => {
                    if after.elements.is_none()
                        || after.elements.as_ref().is_some_and(|els| els.is_empty())
                        || d.contains("ambigu")
                        || d.contains("lemah")
                    {
                        inv_unknown(d)
                    } else {
                        inv_failed(d)
                    }
                }
            }
        }
        Action::TypeInElement { text, identity, .. } => {
            let (Some(identity), Some(before_elements)) = (identity, &before.elements) else {
                return inv_unknown("identitas/snapshot kolom sebelum mengetik tidak tersedia");
            };
            let Some(before_el) = find_identity(before_elements, identity) else {
                return inv_unknown("kolom target tidak ada pada snapshot sebelum mengetik");
            };
            match verify_typed_transition(before_el, text, after.elements.as_deref()) {
                Verification::Verified(d) => inv_ok(d),
                Verification::Unverified(d) => {
                    if after.elements.is_none()
                        || d.contains("ambigu")
                        || d.contains("tidak bisa dibaca")
                    {
                        inv_unknown(d)
                    } else {
                        inv_failed(d)
                    }
                }
            }
        }
        // Baca/daftar/status: hasil eksekusi itu sendiri buktinya,
        // selama eksekutor melaporkan sukses (loop memeriksa itu
        // terpisah). Tidak ada keadaan sesudah yang perlu dibuktikan.
        Action::Status
        | Action::List
        | Action::Read { .. }
        | Action::ListWindows
        | Action::ActiveWindow
        | Action::ListElements
        | Action::VolumeStatus
        | Action::Notify { .. } => inv_ok("hasil baca/laporan langkah itu sendiri"),
        Action::OpenSettings { .. } => {
            // Halaman pengaturan yang terbuka tidak bisa dibuktikan
            // dari daftar jendela generik, dan nilai pengaturan yang
            // terbaca (setting_value) bukan bukti halaman itu yang
            // terbuka — nilai itu ada sebelum/sesudah apa pun.
            // Selalu unknown; rentang nilai diperiksa lewat
            // Expectation::SettingRange bila pemanggil punya.
            let _ = after.setting_value;
            inv_unknown("halaman pengaturan tidak bisa diverifikasi lokal")
        }
        Action::TypeText { .. }
        | Action::PressKey { .. }
        | Action::ClickMouse { .. }
        | Action::MoveMouse { .. }
        | Action::ScrollMouse { .. }
        | Action::OpenUrl { .. }
        | Action::Stop
        | Action::GroundElement { .. }
        | Action::Reset => inv_unknown(format!(
            "langkah {} tidak punya invariant lokal yang bisa dibaca",
            action.kind()
        )),
        Action::Shell { .. } => inv_ok(
            "perintah shell yang persis selesai dijalankan; dampak di luar kode keluar tidak diverifikasi invariant desktop",
        ),
        Action::WriteFile { content, .. } => verify_expectation(
            &Expectation::FileExactSize(content.len() as u64),
            before,
            after,
        ),
        Action::DeleteFile { .. } => inv_ok(
            "target hapus diverifikasi hilang oleh eksekutornya sendiri",
        ),
        Action::MoneyAction { .. } => inv_unknown(
            "uang tanpa kanal pembayaran terhubung; tidak ada yang berpindah",
        ),
        Action::Daily(daily) => verify_daily_invariant(daily, before, after),
    }
}

/// Invariant katalog harian dari snapshot yang sama: persen
/// terbaca, jendela aktif/tertutup, berkas tangkapan tidak kosong,
/// dan baca/laporan yang hasilnya sendiri buktinya. Sisanya jujur
/// tidak terverifikasi, bukan diklaim.
fn verify_daily_invariant(
    daily: &DailyAction,
    before: &ObservedState,
    after: &ObservedState,
) -> Invariant {
    match daily {
        DailyAction::VolumeSet { percent } => match after.volume {
            // Persen cocok saja belum cukup: volume yang masih bisu
            // tidak terdengar pada persen itu.
            Some(volume) if volume.percent == u16::from(*percent) && !volume.muted => {
                inv_ok(format!("volume terbaca {percent} persen"))
            }
            Some(volume) if volume.percent == u16::from(*percent) && volume.muted => {
                inv_failed(format!("volume terbaca {percent} persen tetapi masih bisu"))
            }
            Some(volume) => inv_failed(format!(
                "volume terbaca {} persen, bukan {percent} persen",
                volume.percent
            )),
            None => inv_unknown("keadaan volume tidak bisa dibaca sesudah atur persen"),
        },
        DailyAction::BrightnessSet { percent } => {
            let target = i64::from((*percent).max(crate::catalog::BRIGHTNESS_FLOOR));
            match after.setting_value {
                Some(Some(value)) if (value - target).abs() <= 2 => {
                    inv_ok(format!("kecerahan terbaca {value} persen"))
                }
                Some(Some(value)) => inv_failed(format!(
                    "kecerahan terbaca {value} persen, bukan {target} persen"
                )),
                _ => inv_unknown("kecerahan tidak bisa dibaca sesudah atur persen"),
            }
        }
        DailyAction::Radio { target, on } => match after.setting_value {
            Some(Some(value)) if (value != 0) == *on => inv_ok(format!(
                "status {} terbaca {}",
                target.label(),
                if *on { "nyala" } else { "mati" }
            )),
            Some(Some(value)) => inv_failed(format!(
                "status {} terbaca {}, bukan {}",
                target.label(),
                if value != 0 { "nyala" } else { "mati" },
                if *on { "nyala" } else { "mati" }
            )),
            _ => inv_unknown(format!(
                "status {} tidak bisa dibaca sesudah sakelar",
                target.label()
            )),
        },
        DailyAction::ActivateWindow { name } => {
            let lowered = name.to_ascii_lowercase();
            match &after.windows {
                Some(windows)
                    if windows.iter().any(|w| {
                        w.focused
                            && (w.app.eq_ignore_ascii_case(&lowered)
                                || w.title.to_ascii_lowercase().contains(&lowered))
                    }) =>
                {
                    inv_ok("jendela tujuan berfokus sesudah aktivasi")
                }
                Some(_) => inv_failed("jendela tujuan belum berfokus sesudah aktivasi"),
                None => inv_unknown("daftar jendela tidak bisa dibaca sesudah aktivasi"),
            }
        }
        DailyAction::CloseActiveWindow { bound } => match (&before.windows, &after.windows) {
            (Some(before_windows), Some(after_windows)) => {
                let id = bound.as_ref().map(|b| b.window_id.as_str());
                let was_there = id.is_some_and(|id| before_windows.iter().any(|w| w.id == id));
                let still_there = id.is_some_and(|id| after_windows.iter().any(|w| w.id == id));
                if was_there && !still_there {
                    inv_ok("jendela aktif hilang dari daftar sesudah tutup")
                } else if still_there {
                    inv_failed("jendela masih ada sesudah permintaan tutup")
                } else {
                    inv_unknown("jendela target tidak terbukti ada sebelumnya")
                }
            }
            _ => inv_unknown("daftar jendela tidak bisa dibaca lengkap"),
        },
        DailyAction::Screenshot { .. } => {
            verify_expectation(&Expectation::FileNonEmpty, before, after)
        }
        DailyAction::ListDir { .. }
        | DailyAction::SearchFiles { .. }
        | DailyAction::Briefing
        | DailyAction::ClockDate
        | DailyAction::Battery
        | DailyAction::NoteReadLast
        | DailyAction::StateDiff
        | DailyAction::CatalogList
        | DailyAction::DryRun { .. }
        | DailyAction::ReminderList
        | DailyAction::AliasList
        | DailyAction::DoNotDisturbStatus => inv_ok("hasil baca/laporan langkah itu sendiri"),
        _ => inv_unknown(format!(
            "langkah {} tidak punya invariant lokal yang bisa dibaca",
            daily.kind()
        )),
    }
}

#[cfg(test)]
mod invariant_tests {
    use super::*;
    use crate::desktop_state::ElementRole;
    use std::path::PathBuf;

    fn window(app: &str, focused: bool) -> WindowSnapshot {
        WindowSnapshot {
            id: "1".into(),
            app: app.into(),
            title: "judul".into(),
            focused,
            bounds: None,
        }
    }

    #[test]
    fn jendela_aktif_cocok_salah_dan_tak_terbaca() {
        let before = ObservedState::default();
        let after = ObservedState {
            windows: Some(vec![window("editor", true)]),
            ..Default::default()
        };
        assert!(verify_step_invariant(
            &Action::FocusApp {
                name: "editor".into()
            },
            &before,
            &after
        )
        .is_verified());
        assert!(matches!(
            verify_step_invariant(
                &Action::FocusApp {
                    name: "browser".into()
                },
                &before,
                &after
            ),
            Invariant::Failed(_)
        ));
        assert!(matches!(
            verify_step_invariant(
                &Action::FocusApp {
                    name: "editor".into()
                },
                &before,
                &ObservedState::default()
            ),
            Invariant::Unverifiable(_)
        ));
    }

    #[test]
    fn berkas_ada_ukuran_persis() {
        let action = Action::CreateFile {
            path: PathBuf::from("a.txt"),
            content: "halo".into(),
        };
        let mut after = ObservedState {
            file_len: Some(Some(4)),
            ..Default::default()
        };
        assert!(verify_step_invariant(&action, &ObservedState::default(), &after).is_verified());
        after.file_len = Some(Some(3));
        assert!(matches!(
            verify_step_invariant(&action, &ObservedState::default(), &after),
            Invariant::Failed(_)
        ));
        after.file_len = Some(None);
        assert!(matches!(
            verify_step_invariant(&action, &ObservedState::default(), &after),
            Invariant::Failed(_)
        ));
        assert!(matches!(
            verify_step_invariant(
                &action,
                &ObservedState::default(),
                &ObservedState::default()
            ),
            Invariant::Unverifiable(_)
        ));
    }

    #[test]
    fn dialog_muncul_dan_hilang() {
        let before = ObservedState {
            dialog_present: Some(true),
            ..Default::default()
        };
        let after = ObservedState {
            dialog_present: Some(false),
            ..Default::default()
        };
        assert!(verify_expectation(&Expectation::DialogGone, &before, &after).is_verified());
        assert!(matches!(
            verify_expectation(&Expectation::DialogPresent(true), &before, &after),
            Invariant::Failed(_)
        ));
        assert!(matches!(
            verify_expectation(
                &Expectation::DialogPresent(true),
                &before,
                &ObservedState::default()
            ),
            Invariant::Unverifiable(_)
        ));
    }

    #[test]
    fn pengaturan_dalam_dan_luar_rentang() {
        let mut after = ObservedState {
            setting_value: Some(Some(50)),
            ..Default::default()
        };
        let exp = Expectation::SettingRange { min: 40, max: 60 };
        assert!(verify_expectation(&exp, &ObservedState::default(), &after).is_verified());
        after.setting_value = Some(Some(90));
        assert!(matches!(
            verify_expectation(&exp, &ObservedState::default(), &after),
            Invariant::Failed(_)
        ));
        assert!(matches!(
            verify_expectation(&exp, &ObservedState::default(), &ObservedState::default()),
            Invariant::Unverifiable(_)
        ));
    }

    #[test]
    fn elemen_status_dan_ambigu() {
        let el = |enabled: bool| ElementSnapshot {
            snapshot_id: "s".into(),
            element_id: "e".into(),
            app: "editor".into(),
            window_id: "1".into(),
            role: ElementRole::Button,
            name: "Simpan".into(),
            enabled,
            visible: true,
            focused: false,
            bounds: None,
            actions: vec![],
            value: None,
        };
        let exp = Expectation::ElementState {
            name: "simpan".into(),
            enabled: Some(false),
            visible: None,
        };
        let mut after = ObservedState {
            elements: Some(vec![el(false)]),
            ..Default::default()
        };
        assert!(verify_expectation(&exp, &ObservedState::default(), &after).is_verified());
        after.elements = Some(vec![el(true)]);
        assert!(matches!(
            verify_expectation(&exp, &ObservedState::default(), &after),
            Invariant::Failed(_)
        ));
        after.elements = Some(vec![el(false), el(false)]);
        assert!(matches!(
            verify_expectation(&exp, &ObservedState::default(), &after),
            Invariant::Unverifiable(_)
        ));
    }

    #[test]
    fn tanpa_invariant_jujur_tidak_terverifikasi() {
        let v = verify_step_invariant(
            &Action::MoveMouse { x: 1, y: 2 },
            &ObservedState::default(),
            &ObservedState::default(),
        );
        assert_eq!(v.label(), "tidak_terverifikasi");
        assert!(!v.is_verified());
    }
}
