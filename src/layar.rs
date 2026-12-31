//! Pembacaan layar cermat: menyusun rincian persis dari bukti
//! yang benar-benar terbaca (jendela, elemen aksesibilitas, OCR).
//! Bagian yang tidak terbaca disebut apa adanya; tidak ada isi
//! karangan, dan teks sensitif diredaksi sebelum disebut.

use crate::desktop_state::{ElementRole, ElementSnapshot, WindowSnapshot};

fn bersih(teks: &str) -> String {
    let redacted = crate::routing::redact_sensitive(teks.trim());
    let mut out = String::new();
    let mut spasi = false;
    for ch in redacted.chars() {
        if ch.is_whitespace() {
            if !spasi && !out.is_empty() {
                out.push(' ');
            }
            spasi = true;
        } else {
            out.push(ch);
            spasi = false;
        }
    }
    let ringkas = out.trim();
    if ringkas.chars().count() > 160 {
        // Pemotongan tidak pernah diam-diam: penanda eksplisit
        // supaya Bos tahu teks aslinya lebih panjang.
        let potong: String = ringkas.chars().take(160).collect();
        format!("{potong}…[terpotong]")
    } else {
        ringkas.to_string()
    }
}

/// Titik klik yang boleh ditawarkan: hanya elemen terlihat,
/// aktif, berbingkai sah (lebar/tinggi > 0), dan titik
/// tengah saturating-nya benar-benar di dalam bingkai.
pub fn titik_klik_layar(el: &ElementSnapshot) -> Option<(i32, i32)> {
    if !el.visible || !el.enabled {
        return None;
    }
    let b = el.bounds?;
    if b.width == 0 || b.height == 0 {
        return None;
    }
    let (x, y) = b.center();
    if b.contains(x, y) {
        Some((x, y))
    } else {
        None
    }
}

fn peran(role: ElementRole) -> &'static str {
    match role {
        ElementRole::Button => "tombol",
        ElementRole::TextField => "kolom teks",
        ElementRole::Checkbox => "kotak centang",
        ElementRole::Link => "tautan",
        ElementRole::MenuItem => "menu",
        ElementRole::Tab => "tab",
    }
}

/// Susun rincian layar dari bukti terbaca. `galat` berisi bagian
/// yang gagal dibaca (mis. "elemen aksesibilitas: ...") dan
/// disebut terang-terangan di akhir.
pub fn rincian_layar(
    windows: &[WindowSnapshot],
    elements: &[ElementSnapshot],
    ocr: Option<&str>,
    galat: &[String],
) -> String {
    let mut baris: Vec<String> = Vec::new();
    match windows.iter().find(|w| w.focused) {
        Some(w) => {
            let app = bersih(&w.app);
            let judul = bersih(&w.title);
            baris.push(format!(
                "Aplikasi aktif: {}. Judul jendela: {}.",
                if app.is_empty() {
                    "tidak terbaca".into()
                } else {
                    app
                },
                if judul.is_empty() {
                    "tidak terbaca".into()
                } else {
                    format!("\"{judul}\"")
                }
            ));
        }
        None => baris.push("Aplikasi aktif: tidak ada jendela berfokus yang terbaca.".into()),
    }
    let lain: Vec<String> = windows
        .iter()
        .filter(|w| !w.focused)
        .map(|w| bersih(&w.title))
        .filter(|t| !t.is_empty())
        .take(5)
        .collect();
    if !lain.is_empty() {
        baris.push(format!("Jendela lain terlihat: {}.", lain.join("; ")));
    }

    let mut terlihat: Vec<String> = Vec::new();
    for el in elements.iter().filter(|e| e.visible) {
        let nama = bersih(&el.name);
        if nama.is_empty() {
            continue;
        }
        let titik = match titik_klik_layar(el) {
            Some((x, y)) => format!(" [klik {x},{y}]"),
            None if !el.enabled => " [nonaktif]".to_string(),
            None => String::new(),
        };
        let label = format!(
            "{} \"{}\"{}{}",
            peran(el.role),
            nama,
            if el.focused { " (berfokus)" } else { "" },
            titik
        );
        if !terlihat.contains(&label) {
            terlihat.push(label);
        }
        if terlihat.len() >= 12 {
            break;
        }
    }
    if terlihat.is_empty() {
        baris.push("Elemen terbaca: tidak ada elemen bernama yang terbaca.".into());
    } else {
        baris.push(format!("Elemen utama terlihat: {}.", terlihat.join(", ")));
    }

    match ocr.map(bersih).filter(|t| !t.is_empty()) {
        Some(teks) => baris.push(format!("Teks layar terbaca OCR: \"{teks}\"")),
        None => baris.push("Teks OCR: tidak terbaca pada pembacaan ini.".into()),
    }
    for g in galat {
        baris.push(format!("Tidak terbaca: {}.", bersih(g)));
    }
    baris.join(" ")
}

/// Selisih dua rincian elemen untuk Pilot loop: nama elemen yang
/// muncul dan hilang, persis dari snapshot, tanpa tebakan.
pub fn diff_elemen(
    sebelum: &[ElementSnapshot],
    sesudah: &[ElementSnapshot],
) -> (Vec<String>, Vec<String>) {
    let nama = |list: &[ElementSnapshot]| -> Vec<String> {
        let mut out: Vec<String> = Vec::new();
        for el in list.iter().filter(|e| e.visible) {
            let n = bersih(&el.name);
            if !n.is_empty() && !out.contains(&n) {
                out.push(n);
            }
        }
        out
    };
    let a = nama(sebelum);
    let b = nama(sesudah);
    (
        b.iter().filter(|n| !a.contains(n)).cloned().collect(),
        a.iter().filter(|n| !b.contains(n)).cloned().collect(),
    )
}
