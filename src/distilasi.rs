//! Distilasi guru ke otak lokal.
//!
//! API/AI opsional adalah guru, bukan napas harian SEMAR:
//! rencana guru yang terverifikasi sukses digeneralisasi
//! menjadi contoh + skill lokal (nama aplikasi/angka/teks
//! kutip dimasker jadi slot), koreksi Bos menjadi aturan
//! bi-temporal, dan miss yang akhirnya terpecahkan dicatat
//! supaya usulan alias hidup. Sesudah diajari, kalimat serupa
//! diselesaikan otak lokal sendiri tanpa guru.
//!
//! Rahasia tidak pernah disimpan: teks yang terdeteksi memuat
//! kata sandi/token/kunci ditolak modul learn/semantic.

use std::collections::BTreeSet;

use crate::bahasa::{cari_aplikasi, normalisasi, token_kanonik};
use crate::learn::normalize_key;

/// Contoh hasil distilasi: tujuan tergeneralisasi + langkah.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ContohDistilasi {
    /// Kunci tujuan ternormalisasi (slot dimasker).
    pub kunci: String,
    /// Langkah kanonik tergeneralisasi (slot {app}).
    pub langkah: Vec<String>,
    /// Nama skill deklaratif.
    pub nama_skill: String,
    /// Aplikasi asal pelajaran. Hanya konstanta pelajaran bila
    /// kunci tidak memuat slot {app}; bukan tebakan slot wajib.
    pub app_asal: Option<String>,
    /// Angka asal pelajaran. Hanya konstanta pelajaran bila
    /// kunci tidak memuat slot {angka}; bukan tebakan slot wajib.
    pub angka_asal: Option<String>,
}

/// Masker slot pada teks: aplikasi -> {app}, angka -> {angka},
/// teks kutip -> {teks}. Generalisasi supaya satu pelajaran
/// guru berlaku untuk kalimat serupa.
pub fn masker_slot(teks: &str, apps: &BTreeSet<String>) -> String {
    let mut hasil = teks.to_string();
    if let Some(app) = cari_aplikasi(teks, apps) {
        hasil = hasil.replace(&app, "{app}");
        let kapital = {
            let mut c = app.chars();
            match c.next() {
                Some(f) => f.to_uppercase().collect::<String>() + c.as_str(),
                None => app.clone(),
            }
        };
        hasil = hasil.replace(&kapital, "{app}");
    }
    // Angka digit -> {angka}.
    let mut out = String::with_capacity(hasil.len());
    let mut in_digit = false;
    for c in hasil.chars() {
        if c.is_ascii_digit() {
            if !in_digit {
                out.push_str("{angka}");
                in_digit = true;
            }
        } else {
            in_digit = false;
            out.push(c);
        }
    }
    out
}

/// Generalisasi satu keberhasilan guru menjadi contoh lokal.
/// None bila tujuan/langkah memuat rahasia atau terlalu panjang
/// untuk toko belajar.
pub fn generalisasi(
    tujuan: &str,
    langkah: &[String],
    apps: &BTreeSet<String>,
) -> Option<ContohDistilasi> {
    if tujuan.trim().is_empty() || langkah.is_empty() || langkah.len() > 8 {
        return None;
    }
    if crate::learn::contains_secret(tujuan)
        || langkah.iter().any(|l| crate::learn::contains_secret(l))
    {
        return None;
    }
    // Penanda slot sebagai token kata (slotapp/slotangka)
    // supaya selamat dari normalize_key toko belajar yang
    // membuang kurung kurawal {app}/{angka}.
    let kunci = normalize_key(
        &masker_slot(tujuan, apps)
            .replace("{app}", "slotapp")
            .replace("{angka}", "slotangka")
            .replace("{teks}", "slotteks"),
    );
    if kunci.is_empty() || kunci.len() > 512 {
        return None;
    }
    let langkah_masker: Vec<String> = langkah.iter().map(|l| masker_slot(l, apps)).collect();
    if langkah_masker.iter().any(|l| l.len() > 512) {
        return None;
    }
    // Nama skill = kunci tujuan utuh supaya contoh bisa
    // ditemukan lagi persis dari toko belajar sesudah restart.
    let nama_skill = kunci.clone();
    let app_asal =
        cari_aplikasi(tujuan, apps).or_else(|| langkah.iter().find_map(|l| cari_aplikasi(l, apps)));
    let angka_asal = langkah.iter().find_map(|l| {
        l.split(|c: char| !c.is_ascii_digit())
            .find(|w| !w.is_empty())
            .map(str::to_string)
    });
    Some(ContohDistilasi {
        kunci,
        langkah: langkah_masker,
        nama_skill,
        app_asal,
        angka_asal,
    })
}

/// Isi slot contoh tergeneralisasi dari kalimat baru Bos:
/// {app} dari aplikasi yang disebut, {angka} dari angka yang
/// disebut. Slot yang muncul di kunci tujuan adalah slot
/// wajib: kalimat baru tanpa nilainya menghasilkan None,
/// nilai lama tidak ditebak ("siapkan rapat" tidak membuka
/// aplikasi pelajaran lama). Nilai asal hanya dipakai sebagai
/// konstanta pelajaran bila kunci tidak memuat slot itu
/// (mis. langkah tetap "atur volume ke 50 persen").
pub fn isi_slot(
    contoh: &ContohDistilasi,
    kalimat: &str,
    apps: &BTreeSet<String>,
) -> Option<Vec<String>> {
    let mut out = Vec::with_capacity(contoh.langkah.len());
    for langkah in &contoh.langkah {
        let mut isi = langkah.clone();
        if isi.contains("{app}") {
            let app = cari_aplikasi(kalimat, apps).or_else(|| {
                if kunci_punya_slot(&contoh.kunci, "app") {
                    None
                } else {
                    contoh.app_asal.clone()
                }
            })?;
            isi = isi.replace("{app}", &app);
        }
        if isi.contains("{angka}") {
            let angka = crate::bahasa::cari_angka(kalimat)
                .map(|a| format!("{}", a as i64))
                .or_else(|| {
                    if kunci_punya_slot(&contoh.kunci, "angka") {
                        None
                    } else {
                        contoh.angka_asal.clone()
                    }
                })?;
            isi = isi.replace("{angka}", &angka);
        }
        out.push(isi);
    }
    Some(out)
}

/// Apakah kunci tujuan memuat slot wajib itu: penanda baru
/// slotapp/slotangka, bentuk {app}/{angka}, atau kunci lama
/// pra-perbaikan yang tokennya tinggal app/angka.
fn kunci_punya_slot(kunci: &str, slot: &str) -> bool {
    kunci.contains(&format!("{{{slot}}}"))
        || kunci
            .split_whitespace()
            .any(|w| w == format!("slot{slot}") || w == slot)
}

/// Kemiripan kalimat baru dengan kunci contoh tergeneralisasi
/// (token kanonik + vektor hashing semantik).
pub fn kemiripan_contoh(kalimat: &str, kunci: &str, apps: &BTreeSet<String>) -> f64 {
    // Aplikasi dimasker di kedua sisi supaya pelajaran berlaku
    // lintas aplikasi ("siapkan chrome" ~ "siapkan firefox").
    let a = token_kanonik(&masker_slot(kalimat, apps));
    let kunci_token = kunci
        .replace("slotapp", "app")
        .replace("slotangka", "angka")
        .replace("slotteks", "teks");
    let b = token_kanonik(&kunci_token);
    let jaccard = crate::bahasa::kemiripan_token(&a, &b);
    let cosine = crate::semantic::cosine(
        &crate::semantic::hash_vector(&a.join(" ")),
        &crate::semantic::hash_vector(&b.join(" ")),
    );
    let embedding = crate::bahasa::kemiripan_embedding(&a.join(" "), &b.join(" "));
    jaccard * 0.5 + cosine.max(0.0) * 0.25 + embedding.max(0.0) * 0.25
}

/// Koreksi/ajaran Bos yang terdeteksi dari kalimat.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Ajaran {
    /// "kalau kubilang X maksudnya Y" -> aturan X -> Y.
    Aturan { pemicu: String, maksud: String },
    /// "bukan itu, maksudku Y" / "bukan X, yang Y" -> jalankan Y.
    Koreksi { maksud: String },
}

/// Deteksi ajaran/koreksi Bos.
pub fn deteksi_ajaran(teks: &str) -> Option<Ajaran> {
    let lower = teks.to_ascii_lowercase();
    let bersih = |s: &str| {
        s.trim()
            .trim_matches(|c: char| matches!(c, '"' | '\'' | '.' | '!' | '?'))
            .trim()
            .to_string()
    };
    // "kalau kubilang X maksudnya Y" dan variannya.
    for awalan in [
        "kalau kubilang ",
        "kalau saya bilang ",
        "kalau aku bilang ",
        "kalau kubilang",
        "ingat ya kalau kubilang ",
    ] {
        if let Some(rest) = lower.strip_prefix(awalan) {
            for pemisah in [" maksudnya ", " artinya ", " maksudku ", " itu "] {
                if let Some(pos) = rest.find(pemisah) {
                    let pemicu = bersih(&rest[..pos]);
                    let maksud = bersih(&teks[teks.len() - rest.len() + pos + pemisah.len()..]);
                    if !pemicu.is_empty() && !maksud.is_empty() {
                        return Some(Ajaran::Aturan { pemicu, maksud });
                    }
                }
            }
        }
    }
    // "X maksudnya Y" tanpa awalan kalau (pemicu pendek).
    if let Some(pos) = lower.find(" maksudnya ") {
        let pemicu = bersih(&teks[..pos]);
        let maksud = bersih(&teks[pos + " maksudnya ".len()..]);
        if !pemicu.is_empty()
            && pemicu.split_whitespace().count() <= 4
            && !maksud.is_empty()
            && !pemicu.to_ascii_lowercase().starts_with("bukan")
        {
            return Some(Ajaran::Aturan { pemicu, maksud });
        }
    }
    // Koreksi langsung: "bukan itu, maksudku Y".
    for awalan in [
        "bukan itu maksudku ",
        "bukan itu, maksudku ",
        "bukan maksudku ",
        "maksudku ",
        "maksud saya ",
    ] {
        if let Some(rest) = lower.strip_prefix(awalan) {
            let maksud = bersih(&teks[teks.len() - rest.len()..]);
            if !maksud.is_empty() {
                return Some(Ajaran::Koreksi { maksud });
            }
        }
    }
    // "bukan X, maksudku Y" / "bukan X maksudnya Y".
    if lower.starts_with("bukan ") {
        for pemisah in [", maksudku ", " maksudku ", ", maksudnya ", " maksudnya "] {
            if let Some(pos) = lower.find(pemisah) {
                let maksud = bersih(&teks[pos + pemisah.len()..]);
                if !maksud.is_empty() {
                    return Some(Ajaran::Koreksi { maksud });
                }
            }
        }
    }
    // "bukan X, yang Y" / "bukan X tapi Y".
    if lower.starts_with("bukan ") {
        for pemisah in [", yang ", " tapi ", ", tapi "] {
            if let Some(pos) = lower.find(pemisah) {
                let maksud = bersih(&teks[pos + pemisah.len()..]);
                if !maksud.is_empty() {
                    // "yang chrome" -> "buka chrome" ditangani
                    // penafsir maksud di otak_lokal.
                    return Some(Ajaran::Koreksi { maksud });
                }
            }
        }
    }
    let _ = normalisasi(teks);
    None
}
