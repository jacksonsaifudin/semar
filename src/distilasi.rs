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

/// Rentang byte teks berkutip ("...", '...', “...”, ‘...’),
/// termasuk tanda kutipnya. Kutip tunggal di tengah kata
/// (don't, jum'at) bukan pembuka kutip. Kutip pembuka tanpa
/// penutup memasker sampai akhir teks: isi bebas yang belum
/// tertutup tidak boleh tersimpan mentah hanya karena tanda
/// penutupnya hilang.
fn rentang_kutip(teks: &str) -> Vec<(usize, usize)> {
    let chars: Vec<(usize, char)> = teks.char_indices().collect();
    let mut rentang = Vec::new();
    let mut i = 0usize;
    while i < chars.len() {
        let (pos, c) = chars[i];
        let penutup = match c {
            '"' => Some('"'),
            '“' => Some('”'),
            '‘' => Some('’'),
            '\'' => {
                // Pembuka hanya di batas kata: sebelumnya
                // awal/spasi/tanda baca dan sesudahnya bukan
                // spasi. Apostrof di tengah kata dilewati.
                let sebelum_ok = i == 0
                    || chars[i - 1].1.is_whitespace()
                    || matches!(chars[i - 1].1, '(' | '[' | ':' | ',' | '=');
                let sesudah_ok = chars
                    .get(i + 1)
                    .is_some_and(|(_, n)| !n.is_whitespace() && *n != '\'');
                if sebelum_ok && sesudah_ok {
                    Some('\'')
                } else {
                    None
                }
            }
            _ => None,
        };
        let Some(penutup) = penutup else {
            i += 1;
            continue;
        };
        // Cari penutup pasangannya; kutip lain di dalam isi
        // adalah isi, bukan penutup.
        let mut j = i + 1;
        let mut akhir = teks.len();
        while j < chars.len() {
            if chars[j].1 == penutup {
                // Penutup kutip tunggal juga wajib di batas
                // kata supaya apostrof isi tidak menutup dini.
                if penutup == '\'' && chars.get(j + 1).is_some_and(|(_, n)| n.is_alphanumeric()) {
                    j += 1;
                    continue;
                }
                akhir = chars[j].0 + penutup.len_utf8();
                break;
            }
            j += 1;
        }
        rentang.push((pos, akhir));
        // Lanjut sesudah rentang ini (j menunjuk penutup, atau
        // akhir teks bila tidak tertutup).
        i = if akhir == teks.len() {
            chars.len()
        } else {
            j + 1
        };
    }
    rentang
}

/// Teks dengan setiap rentang berkutip diganti `pengganti`.
fn ganti_kutip(teks: &str, pengganti: &str) -> String {
    let rentang = rentang_kutip(teks);
    if rentang.is_empty() {
        return teks.to_string();
    }
    let mut out = String::with_capacity(teks.len());
    let mut dari = 0usize;
    for (awal, akhir) in rentang {
        out.push_str(&teks[dari..awal]);
        out.push_str(pengganti);
        dari = akhir;
    }
    out.push_str(&teks[dari..]);
    out
}

/// Ganti kemunculan `app` sebagai kata utuh (tanpa peka huruf)
/// menjadi {app}; substring di dalam kata lain tidak disentuh.
fn ganti_app(teks: &str, app: &str) -> String {
    let lower = teks.to_ascii_lowercase();
    let app_lower = app.to_ascii_lowercase();
    if app_lower.is_empty() {
        return teks.to_string();
    }
    let mut out = String::with_capacity(teks.len());
    let mut dari = 0usize;
    while let Some(rel) = lower[dari..].find(&app_lower) {
        let awal = dari + rel;
        let akhir = awal + app_lower.len();
        let batas_awal = teks[..awal]
            .chars()
            .next_back()
            .is_none_or(|c| !c.is_alphanumeric());
        let batas_akhir = teks[akhir..]
            .chars()
            .next()
            .is_none_or(|c| !c.is_alphanumeric());
        if batas_awal && batas_akhir {
            out.push_str(&teks[dari..awal]);
            out.push_str("{app}");
            dari = akhir;
        } else {
            // Bukan kata utuh: salin satu karakter dan lanjut.
            let satu = teks[awal..].chars().next().map_or(1, char::len_utf8);
            out.push_str(&teks[dari..awal + satu]);
            dari = awal + satu;
        }
    }
    out.push_str(&teks[dari..]);
    out
}

/// Masker slot pada teks: teks kutip -> {teks} LEBIH DULU,
/// lalu aplikasi -> {app} dan angka -> {angka}. Urutan ini
/// wajib: nama aplikasi dan angka di dalam kutip adalah isi
/// bebas Bos, bukan slot app/angka, dan tidak boleh tersimpan
/// mentah di contoh distilasi. Generalisasi supaya satu
/// pelajaran guru berlaku untuk kalimat serupa.
pub fn masker_slot(teks: &str, apps: &BTreeSet<String>) -> String {
    let mut hasil = ganti_kutip(teks, "{teks}");
    if let Some(app) = cari_aplikasi(&hasil, apps) {
        hasil = ganti_app(&hasil, &app);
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
    // Nilai asal hanya dari luar kutip: aplikasi/angka di
    // dalam teks berkutip adalah isi bebas, bukan konstanta
    // pelajaran, dan tidak disimpan mentah.
    let tujuan_tanpa_kutip = ganti_kutip(tujuan, " ");
    let app_asal = cari_aplikasi(&tujuan_tanpa_kutip, apps).or_else(|| {
        langkah
            .iter()
            .find_map(|l| cari_aplikasi(&ganti_kutip(l, " "), apps))
    });
    let angka_asal = langkah.iter().find_map(|l| {
        ganti_kutip(l, " ")
            .split(|c: char| !c.is_ascii_digit())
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
/// disebut, {teks} dari teks berkutip yang disebut. Slot yang
/// muncul di kunci tujuan adalah slot wajib: kalimat baru
/// tanpa nilainya menghasilkan None, nilai lama tidak ditebak
/// ("siapkan rapat" tidak membuka aplikasi pelajaran lama).
/// Nilai asal hanya dipakai sebagai konstanta pelajaran bila
/// kunci tidak memuat slot itu (mis. langkah tetap "atur
/// volume ke 50 persen"). {teks} tidak punya nilai asal yang
/// tersimpan (isi kutip lama memang dimasker), jadi tanpa
/// kutip baru hasilnya None, bukan langkah harfiah "{teks}".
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
        if isi.contains("{teks}") {
            let teks = crate::bahasa::teks_kutip(kalimat)?;
            isi = isi.replace("{teks}", &teks);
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
