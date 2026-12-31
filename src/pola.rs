//! Pola niat otak lokal: kalimat Indonesia bebas -> langkah
//! perintah kanonik SEMAR.
//!
//! Dua lapis:
//! 1. Pendeteksi niat presisi dengan slot (aplikasi, persen,
//!    durasi, teks, kueri) untuk keluarga perintah katalog.
//! 2. Bank contoh + nearest-neighbor semantik (vektor hashing
//!    modul semantic + kemiripan token kanonik) untuk parafrase
//!    yang tidak kena pendeteksi.
//!
//! Keselamatan tafsir: target tidak pernah ditebak. Aplikasi/
//! berkas/nominal yang tidak disebut persis membuat pola gagal
//! (None), bukan menebak; negasi ("jangan buka chrome") tidak
//! pernah dijalankan sebagai kebalikannya. Hasil selalu langkah
//! kanonik yang masih melewati validasi rencana + eksekusi +
//! verifikasi mesin yang sama seperti rencana guru.

use std::collections::BTreeSet;

use crate::bahasa::{
    cari_aplikasi, cari_durasi_detik, cari_persen, cari_url, jarak_edit, kemiripan_token,
    mengandung, normalisasi, teks_kutip, token, token_kanonik,
};

/// Hasil tafsir pola: langkah kanonik + keyakinan 0-100.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TafsirPola {
    pub langkah: Vec<String>,
    pub keyakinan: u8,
    pub pola: &'static str,
}

fn hasil(langkah: Vec<String>, keyakinan: u8, pola: &'static str) -> Option<TafsirPola> {
    if langkah.is_empty() || langkah.iter().any(|l| l.trim().is_empty()) {
        return None;
    }
    Some(TafsirPola {
        langkah,
        keyakinan,
        pola,
    })
}

fn satu(langkah: String, keyakinan: u8, pola: &'static str) -> Option<TafsirPola> {
    hasil(vec![langkah], keyakinan, pola)
}

/// Sisa teks sesudah kata pemicu pertama (untuk slot teks/kueri).
fn sisa_sesudah(teks: &str, pemicu: &[&str]) -> Option<String> {
    let lower = teks.to_ascii_lowercase();
    for p in pemicu {
        // Pemicu wajib batas kata: "catatan" bukan pemicu "catat".
        let mut cari_dari = 0usize;
        let pos = loop {
            match lower[cari_dari..].find(p) {
                Some(rel) => {
                    let pos = cari_dari + rel;
                    let sebelum_ok = pos == 0
                        || !lower[..pos]
                            .chars()
                            .next_back()
                            .is_some_and(|c| c.is_alphanumeric());
                    let sesudah = lower[pos + p.len()..].chars().next();
                    let sesudah_ok = sesudah.is_none_or(|c| !c.is_alphanumeric());
                    if sebelum_ok && sesudah_ok {
                        break Some(pos);
                    }
                    cari_dari = pos + p.len();
                }
                None => break None,
            }
        };
        if let Some(pos) = pos {
            let sisa = teks[pos + p.len()..]
                .trim()
                .trim_start_matches([':', '-', ' '])
                .trim_end_matches(['.', '!', '?'])
                .trim();
            if !sisa.is_empty() {
                return Some(sisa.to_string());
            }
        }
    }
    None
}

/// Kupas penanda tujuan "di chrome" di awal dan/atau akhir isi
/// ketik, tanpa peka huruf besar/kecil: "halo di Chrome" dan
/// "di chrome halo" sama-sama menjadi "halo". Frasa yang sama di
/// tengah isi adalah teks sungguhan dan dipertahankan.
fn kupas_di_chrome(isi: &str) -> String {
    const PENANDA: &str = "di chrome";
    let mut sisa = isi.trim();
    loop {
        let lower = sisa.to_ascii_lowercase();
        if lower == PENANDA {
            return String::new();
        }
        if let Some(ekor) = lower.strip_prefix(PENANDA) {
            if ekor.starts_with(char::is_whitespace) {
                sisa = sisa[PENANDA.len()..].trim_start();
                continue;
            }
        }
        // Sufiks boleh diikuti tanda baca akhir kalimat.
        let tanpa_baca = sisa.trim_end_matches(['.', '!', '?']);
        let lower_baca = tanpa_baca.to_ascii_lowercase();
        if lower_baca == PENANDA {
            return String::new();
        }
        if let Some(kepala) = lower_baca.strip_suffix(PENANDA) {
            if kepala.ends_with(char::is_whitespace) {
                sisa = tanpa_baca[..tanpa_baca.len() - PENANDA.len()].trim_end();
                continue;
            }
        }
        return sisa.to_string();
    }
}

/// Enkode kueri untuk URL pencarian: satu encoder bersama
/// semua jalur (pola, jembatan Chrome) supaya `&`, `#`, `+`,
/// dan spasi tidak pernah mengubah arti URL.
pub fn encode_kueri(kueri: &str) -> String {
    let mut out = String::new();
    for b in kueri.bytes() {
        match b {
            b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'-' | b'_' | b'.' | b'~' => {
                out.push(b as char)
            }
            b' ' => out.push('+'),
            _ => out.push_str(&format!("%{b:02X}")),
        }
    }
    out
}

/// Apakah laptop/komputer/pc adalah objek LANGSUNG kata kerja
/// matikan/tutup/keluar/restart/shutdown, tanpa objek lain yang
/// disebut ("matikan wifi di laptop" objeknya wifi, bukan
/// laptop; "tutup jendela di laptop" objeknya jendela).
fn objek_langsung_mesin(teks: &str) -> bool {
    const MESIN: &[&str] = &["laptop", "komputer", "pc"];
    const OBJEK_LAIN: &[&str] = &[
        "wifi",
        "bluetooth",
        "jendela",
        "tab",
        "akun",
        "layar",
        "musik",
        "notifikasi",
        "suara",
        "volume",
        "audio",
        "aplikasi",
        "program",
        "berkas",
        "file",
        "folder",
        "kamera",
        "mikrofon",
        "hotspot",
        "internet",
        "jaringan",
        "keyboard",
        "mouse",
        "monitor",
        "speaker",
        "headset",
        "baterai",
        "browser",
        "video",
        "lagu",
        "radio",
        "alarm",
        "timer",
        "pengingat",
        "chat",
        "pesan",
        "email",
        "situs",
        "website",
    ];
    let mentah = crate::bahasa::token(teks);
    let dasar: Vec<String> = mentah.iter().map(|t| crate::bahasa::stem(t)).collect();
    if dasar.iter().any(|t| OBJEK_LAIN.contains(&t.as_str())) {
        return false;
    }
    const KATA_KERJA: &[&str] = &[
        "matikan",
        "matiin",
        "mati",
        "tutup",
        "tutupin",
        "keluar",
        "shutdown",
        "poweroff",
        "restart",
        "reboot",
        "dimatikan",
        "ditutup",
        "dinyalakan",
    ];
    let langsung = dasar.iter().enumerate().any(|(i, t)| {
        KATA_KERJA.contains(&t.as_str())
            && (dasar
                .get(i + 1)
                .is_some_and(|n| MESIN.contains(&n.as_str()))
                || (i > 0 && MESIN.contains(&dasar[i - 1].as_str())))
    });
    // "nyalakan ulang laptop" / "laptop dinyalakan ulang":
    // kata kerja + ulang + mesin berurutan.
    let ulang_mesin = dasar.windows(3).any(|w| {
        (matches!(
            w[0].as_str(),
            "nyala" | "hidup" | "mulai" | "buka" | "dinyalakan"
        ) && w[1] == "ulang"
            && MESIN.contains(&w[2].as_str()))
            || (MESIN.contains(&w[0].as_str())
                && matches!(w[1].as_str(), "nyala" | "hidup" | "dinyalakan")
                && w[2] == "ulang")
    });
    langsung || ulang_mesin
}

/// Kirim email alami terstruktur -> langkah kanonik
/// `kirim gmail chrome <alamat> | <subjek> | <isi>`.
/// Bentuk yang diterima:
/// - kirim email/gmail/surel ke <alamat> subjek <s> isi <i>
/// - kirim email ke <alamat> dengan subjek <s> isi <i>
/// - kirim email ke <alamat> | <subjek> | <isi>
/// - email ke <alamat> subjek <s> isi <i>
///
/// Alamat wajib berbentuk alamat email; subjek/isi wajib
/// disebut. Kurang bagian tetap dikenali sebagai maksud
/// kirim (langkah penanda `kirim gmail chrome`) supaya
/// mesin meminta formatnya, bukan menebak penerima/isi.
fn pola_kirim_email(mentah: &str, urutan: &[&str]) -> Option<TafsirPola> {
    let maksud_kirim = (matches!(urutan.first(), Some(&"kirim"))
        && urutan
            .iter()
            .take(3)
            .any(|k| matches!(*k, "email" | "gmail" | "surel")))
        || (matches!(urutan.first(), Some(&"email" | &"gmail" | &"surel"))
            && urutan.get(1) == Some(&"ke"));
    if !maksud_kirim {
        return None;
    }
    let kurang = || satu("kirim gmail chrome".into(), 90, "kirim_gmail_kurang");
    let lower = mentah.to_ascii_lowercase();
    let Some(pos_ke) = lower.find(" ke ") else {
        return kurang();
    };
    let sesudah_ke = mentah[pos_ke + 4..].trim();
    let mut bagian = sesudah_ke.splitn(2, char::is_whitespace);
    let alamat = bagian
        .next()
        .unwrap_or("")
        .trim_matches(|c| matches!(c, ',' | ';'));
    let sisa = bagian.next().unwrap_or("").trim();
    let alamat_sah = {
        let mut it = alamat.split('@');
        matches!((it.next(), it.next(), it.next()), (Some(lokal), Some(domain), None)
            if !lokal.is_empty()
                && domain.contains('.')
                && !domain.starts_with('.')
                && !domain.ends_with('.')
                && alamat.chars().all(|c| !c.is_whitespace() && c != '|' && c != '<' && c != '>'))
    };
    if !alamat_sah {
        return kurang();
    }
    // Bentuk pipa: | subjek | isi
    if let Some(pipa) = sisa.strip_prefix('|') {
        let mut it = pipa.splitn(2, '|');
        let subjek = it.next().unwrap_or("").trim();
        let isi = it.next().unwrap_or("").trim();
        if subjek.is_empty() || isi.is_empty() {
            return kurang();
        }
        return satu(
            format!("kirim gmail chrome {alamat} | {subjek} | {isi}"),
            92,
            "kirim_gmail",
        );
    }
    // Bentuk kata: [dengan] subjek/judul <s> isi <i>
    let sisa_lower = sisa.to_ascii_lowercase();
    let subjek_awal = ["dengan subjek ", "subjek ", "subjek: ", "judul ", "judul: "]
        .iter()
        .find_map(|awalan| sisa_lower.strip_prefix(awalan).map(|_| awalan.len()));
    let Some(awal) = subjek_awal else {
        return kurang();
    };
    let sesudah_subjek = &sisa[awal..];
    let sesudah_lower = sesudah_subjek.to_ascii_lowercase();
    let Some(pos_isi) = [" isi ", " isi: ", ", isi ", ", isi: "]
        .iter()
        .filter_map(|penanda| sesudah_lower.find(penanda).map(|pos| (pos, penanda.len())))
        .min_by_key(|(pos, _)| *pos)
    else {
        return kurang();
    };
    let subjek = sesudah_subjek[..pos_isi.0].trim().trim_end_matches(',');
    let isi = sesudah_subjek[pos_isi.0 + pos_isi.1..].trim();
    if subjek.is_empty() || isi.is_empty() {
        return kurang();
    }
    satu(
        format!("kirim gmail chrome {alamat} | {subjek} | {isi}"),
        92,
        "kirim_gmail",
    )
}

/// Pola Chrome/YouTube/ekstensi/situs umum. Langkah kanoniknya
/// sengaja berbentuk persis yang dikenali mesin: situs dibuka
/// sebagai `buka <url>` (mesin membukanya di Chrome profil
/// terakhir), bentuk Edge dan ekstensi disebut eksplisit di
/// langkahnya, dan kendali video memakai tombol pemutar
/// YouTube (`k`/`f`/panah/`shift+n`/`alt+left`), bukan tombol
/// media/volume sistem.
fn tafsir_chrome_youtube(teks: &str) -> Option<TafsirPola> {
    let mentah = teks.trim().trim_end_matches(['.', '!', '?']).trim();
    let lower = mentah.to_ascii_lowercase();
    // Bentuk mentah halaman ekstensi: hanya URL internal persis
    // ini; `chrome://` lain tidak pernah lolos dari pola bebas.
    if matches!(
        lower.as_str(),
        "buka chrome://extensions" | "buka chrome://extensions/"
    ) {
        return satu(
            "buka halaman ekstensi chrome".into(),
            95,
            "ekstensi_halaman",
        );
    }
    if lower.contains("chrome://") {
        return None;
    }
    // Token mentah (tanpa stemming) minus kata sopan/panggilan,
    // supaya nama situs dan kata perintah dinilai persis.
    let kata: Vec<String> = token(teks)
        .into_iter()
        .filter(|t| {
            !matches!(
                t.as_str(),
                "tolong" | "dong" | "ya" | "semar" | "please" | "hei" | "halo" | "oke" | "coba"
            )
        })
        .collect();
    if kata.is_empty() {
        return None;
    }
    let urutan: Vec<&str> = kata.iter().map(String::as_str).collect();

    // --- Aktifkan ekstensi [nama] ---
    if urutan.len() >= 2
        && matches!(urutan[0], "aktifkan" | "nyalakan" | "hidupkan")
        && urutan[1] == "ekstensi"
    {
        // Nama ekstensi diambil dari teks asli (huruf aslinya
        // dipertahankan untuk pencocokan nama kartu).
        let nama = sisa_sesudah(
            teks,
            &[
                "aktifkan ekstensi",
                "nyalakan ekstensi",
                "hidupkan ekstensi",
            ],
        )
        .map(|n| {
            n.trim()
                .trim_end_matches(['.', '!', '?'])
                .trim()
                .to_string()
        })
        .filter(|n| !n.is_empty());
        return match nama.as_deref() {
            None => satu("aktifkan ekstensi".into(), 94, "ekstensi_aktifkan"),
            Some(nama)
                if matches!(
                    nama.to_ascii_lowercase().as_str(),
                    "semua"
                        | "semua yang nonaktif"
                        | "yang nonaktif"
                        | "yang mati"
                        | "di chrome"
                        | "chrome"
                ) =>
            {
                satu("aktifkan ekstensi".into(), 94, "ekstensi_aktifkan")
            }
            Some(nama) => {
                let nama = nama
                    .strip_suffix(" di chrome")
                    .or_else(|| nama.strip_suffix(" di Chrome"))
                    .unwrap_or(nama)
                    .trim();
                if nama.is_empty() || nama.len() > 128 {
                    return None;
                }
                satu(format!("aktifkan ekstensi {nama}"), 94, "ekstensi_aktifkan")
            }
        };
    }

    // --- Halaman ekstensi ---
    if matches!(
        urutan.as_slice(),
        ["buka", "halaman", "ekstensi"]
            | ["buka", "halaman", "ekstensi", "chrome"]
            | ["buka", "ekstensi", "chrome"]
            | ["buka", "ekstensi"]
            | ["tampilkan", "ekstensi"]
            | ["tampilkan", "ekstensi", "chrome"]
            | ["tampilkan", "halaman", "ekstensi", "chrome"]
    ) {
        return satu(
            "buka halaman ekstensi chrome".into(),
            94,
            "ekstensi_halaman",
        );
    }

    // --- Cari di YouTube: dua bentuk, kueri wajib ada ---
    if urutan.first() == Some(&"cari") && urutan.contains(&"youtube") {
        let kueri = if lower.contains("cari di youtube") {
            sisa_sesudah(teks, &["cari di youtube"])
        } else if urutan.len() >= 4 && urutan[urutan.len() - 2..] == ["di", "youtube"] {
            sisa_sesudah(teks, &["cari"]).and_then(|sisa| {
                let sisa_lower = sisa.to_ascii_lowercase();
                sisa_lower
                    .rfind(" di youtube")
                    .map(|pos| sisa[..pos].trim().to_string())
            })
        } else {
            None
        };
        if let Some(kueri) = kueri {
            let kueri = kueri.trim().trim_end_matches(['.', '!', '?']).trim();
            if !kueri.is_empty()
                && !matches!(
                    kueri.to_ascii_lowercase().as_str(),
                    "youtube" | "di youtube"
                )
            {
                return satu(
                    format!(
                        "buka https://www.youtube.com/results?search_query={}",
                        encode_kueri(kueri)
                    ),
                    92,
                    "cari_youtube",
                );
            }
        }
        // Kueri kosong: pola penanda supaya mesin menjawab
        // lokal "kueri belum disebut", bukan membuka pencarian
        // kosong dan bukan lari ke guru/pola lain.
        return satu("cari di youtube".into(), 90, "cari_youtube_kosong");
    }

    // --- Putar/tonton video YouTube: buka hasil pencarian
    // bersih; SEMAR tidak mengklaim video langsung terputar
    // sebelum bukti CDP. ---
    if matches!(urutan[0], "putar" | "putarkan" | "tonton" | "mainkan")
        && urutan.contains(&"youtube")
    {
        let mut kueri =
            sisa_sesudah(teks, &["putarkan", "putar", "tonton", "mainkan"]).unwrap_or_default();
        for awalan in ["video ", "lagu ", "musik "] {
            if let Some(sisa) = kueri.to_ascii_lowercase().strip_prefix(awalan) {
                kueri = kueri[kueri.len() - sisa.len()..].to_string();
                break;
            }
        }
        let rendah = kueri.to_ascii_lowercase();
        if let Some(pos) = rendah.rfind(" di youtube") {
            kueri = kueri[..pos].trim().to_string();
        }
        let kueri = kueri.trim().trim_end_matches(['.', '!', '?']).trim();
        if !kueri.is_empty() {
            // Bukan sekadar membuka hasil pencarian: langkah
            // kanonik ini memilih hasil pertama lalu
            // memverifikasi video benar-benar berputar, atau
            // menjawab jujur baru sampai hasil pencarian.
            return satu(format!("putar youtube chrome {kueri}"), 92, "putar_youtube");
        }
        return satu("buka https://www.youtube.com".into(), 90, "putar_youtube");
    }

    // --- Kirim email terstruktur ---
    // "kirim email ke <alamat> subjek <subjek> isi <isi>"
    // (juga bentuk pipa). Kurang bagian = langkah penanda
    // supaya mesin menjawab formatnya jujur, bukan None
    // yang lari ke guru dan bukan kirim tebakan.
    if let Some(tafsir) = pola_kirim_email(mentah, &urutan) {
        return Some(tafsir);
    }

    // --- Gmail/email alami: baca lewat jembatan Chrome,
    // isi email tidak masuk log. Hanya bila maksud UTAMA
    // memang membaca: kata kerja dominan lain (hapus/catat/
    // ketik/balas/...) atau rangkaian majemuk ("baca gmail
    // lalu hapus") bukan baca-saja — pola ini diam supaya
    // jalur majemuk/pola lain menangani maksud sebenarnya.
    let ada_email = urutan
        .iter()
        .any(|k| matches!(*k, "gmail" | "email" | "surel"));
    let dominan_lain = urutan.iter().any(|k| {
        matches!(
            *k,
            "hapus"
                | "hapuskan"
                | "buang"
                | "catat"
                | "catatkan"
                | "ketik"
                | "ketikkan"
                | "tulis"
                | "ingatkan"
                | "arsip"
                | "arsipkan"
                | "tandai"
                | "balas"
                | "teruskan"
                | "unduh"
                | "cetak"
                | "pindah"
                | "pindahkan"
                | "simpan"
                | "lalu"
                | "kemudian"
                | "sekalian"
        )
    });
    if ada_email && !dominan_lain {
        let kerja_baca = matches!(
            urutan[0],
            "baca" | "cek" | "lihat" | "periksa" | "tampilkan" | "bukakan"
        );
        let bentuk_baca = (kerja_baca && (ada_email || lower.contains("kotak masuk")))
            || (matches!(urutan[0], "gmail" | "email" | "surel")
                && urutan
                    .get(1)
                    .is_some_and(|k| matches!(*k, "baca" | "cek" | "lihat" | "masuk")))
            || (matches!(urutan[0], "apa" | "ada") && urutan.contains(&"masuk"));
        if bentuk_baca {
            return satu("baca gmail chrome".into(), 92, "baca_gmail");
        }
    }

    // --- Situs umum: buka <situs> [di chrome|di edge] ---
    if matches!(urutan[0], "buka" | "bukakan" | "bukain" | "kunjungi") && urutan.len() >= 2 {
        let mut inti = &urutan[1..];
        let mut browser = "chrome";
        if inti.len() >= 3 && inti[inti.len() - 2] == "di" {
            match inti[inti.len() - 1] {
                "chrome" => inti = &inti[..inti.len() - 2],
                "edge" => {
                    browser = "edge";
                    inti = &inti[..inti.len() - 2];
                }
                _ => {}
            }
        }
        let url = match inti {
            ["youtube"] => Some("https://www.youtube.com"),
            ["google"] => Some("https://www.google.com"),
            ["wikipedia"] => Some("https://id.wikipedia.org"),
            ["gmail"] => Some("https://mail.google.com"),
            ["maps"] | ["google", "maps"] => Some("https://www.google.com/maps"),
            ["whatsapp", "web"] => Some("https://web.whatsapp.com"),
            _ => None,
        };
        if let Some(url) = url {
            return if browser == "edge" {
                satu(format!("buka {url} di edge"), 94, "situs_edge")
            } else {
                satu(format!("buka {url}"), 94, "situs_chrome")
            };
        }
        // Domain telanjang: "buka youtube.com" tokennya pecah
        // jadi youtube/com, jadi nilai dari teks mentah.
        // Bentuknya ketat: satu kata domain ber-TLD huruf.
        let kata_mentah: Vec<&str> = lower.split_whitespace().collect();
        if kata_mentah.len() == 2 && matches!(kata_mentah[0], "buka" | "bukakan" | "kunjungi") {
            let domain = kata_mentah[1].trim_end_matches('/');
            let sah = domain.len() >= 4
                && domain.contains('.')
                && !domain.starts_with('.')
                && !domain.ends_with('.')
                && domain
                    .chars()
                    .all(|c| c.is_ascii_alphanumeric() || matches!(c, '.' | '-'))
                && domain.rsplit('.').next().is_some_and(|tld| {
                    tld.len() >= 2 && tld.chars().all(|c| c.is_ascii_alphabetic())
                });
            if sah {
                let host = if domain.matches('.').count() == 1 {
                    format!("www.{domain}")
                } else {
                    domain.to_string()
                };
                return satu(format!("buka https://{host}"), 94, "domain_telanjang");
            }
        }
    }

    // --- Kendali video YouTube ---
    // Sufiks konteks "youtube"/"di youtube" boleh ikut.
    let mut inti = urutan.as_slice();
    if inti.len() >= 3 && inti[inti.len() - 2..] == ["di", "youtube"] {
        inti = &inti[..inti.len() - 2];
    } else if inti.len() >= 2 && inti[inti.len() - 1] == "youtube" {
        inti = &inti[..inti.len() - 1];
    }
    match inti {
        ["putar", "video"] | ["jeda", "video"] | ["putar", "jeda", "video"] => {
            return satu("tekan k".into(), 92, "youtube_putar_jeda");
        }
        ["layar", "penuh"] | ["fullscreen"] => {
            return satu("tekan f".into(), 92, "youtube_layar_penuh");
        }
        ["keluar", "layar", "penuh"] => {
            return satu("tekan esc".into(), 92, "youtube_layar_penuh_keluar");
        }
        ["video", "berikutnya"] | ["video", "selanjutnya"] => {
            return satu("tekan shift+n".into(), 92, "youtube_video_berikutnya");
        }
        ["kembali"] | ["kembali", "di", "chrome"] => {
            return satu("tekan alt+left".into(), 90, "youtube_kembali");
        }
        _ => {}
    }
    // Volume pemutar: wajib menyebut video/youtube supaya tidak
    // tertukar volume sistem ("besarkan volume" tetap sistem).
    if inti.contains(&"volume")
        && (inti.contains(&"video") || inti.contains(&"youtube"))
        && inti.len() <= 5
    {
        if inti
            .iter()
            .any(|t| matches!(*t, "naik" | "naikkan" | "besarkan" | "tambah" | "keraskan"))
        {
            return satu("tekan up".into(), 92, "youtube_volume_naik");
        }
        if inti.iter().any(|t| {
            matches!(
                *t,
                "turun" | "turunkan" | "kecilkan" | "kurang" | "pelankan"
            )
        }) {
            return satu("tekan down".into(), 92, "youtube_volume_turun");
        }
    }
    None
}

/// Kalimat hitung yang tidak boleh jadi aksi file/aplikasi:
/// konversi satuan/suhu ("ubah 30 Celsius ke Fahrenheit",
/// "konversikan 5 km ke meter"), urutkan angka, dan bulatkan
/// desimal. Kata kerja "ubah/ganti" di kalimat konversi bukan
/// perintah mengubah berkas; kalimatnya jatuh ke hitung lokal
/// yang menjawabnya, jadi pola wajib diam (None).
///
/// Penentunya penafsir hitung sendiri, bukan daftar satuan
/// duplikat di sini: bila konversi lokal bisa menjawabnya,
/// itu soal hitung. Bingkai isi bebas dikecualikan karena
/// frasa konversi di dalamnya adalah isi yang diketik/dicatat
/// atau label pengingat ("ketik \"ubah 30 celsius ...\"",
/// "catat 30 celsius ke fahrenheit"), dan objek file/nama
/// eksplisit dikecualikan supaya ganti nama berkas yang
/// kebetulan bernama satuan ("ganti nama celsius.txt menjadi
/// fahrenheit.txt") tetap jalan.
fn kalimat_hitung_bukan_aksi(teks: &str) -> bool {
    if teks_kutip(teks).is_some() {
        return false;
    }
    let kata = token(teks);
    let ada = |dicari: &[&str]| kata.iter().any(|t| dicari.contains(&t.as_str()));
    if ada(&[
        "ketik",
        "ketikkan",
        "ketikin",
        "tulis",
        "tuliskan",
        "tulisin",
        "catat",
        "catatkan",
        "catetin",
        "catatan",
        "memo",
        "ingatkan",
        "ingetin",
        "pengingat",
        "file",
        "berkas",
        "folder",
        "dokumen",
        "nama",
    ]) {
        return false;
    }
    if crate::hitung::konversi(teks).is_some() {
        return true;
    }
    // Urutkan/bulatkan hanya hitungan bila penafsir hitung
    // mengakuinya ("urutkan berkas di folder unduhan" dan
    // "bulatkan adonan" bukan soal angka).
    ada(&[
        "urutkan",
        "urutkanlah",
        "mengurutkan",
        "bulatkan",
        "bulatkanlah",
        "pembulatan",
    ]) && crate::hitung::tampak_hitung(teks)
}

/// Tafsir satu kalimat bebas menjadi langkah kanonik.
/// `apps` = aplikasi terdaftar yang boleh dibuka.
pub fn tafsir_pola(teks: &str, apps: &BTreeSet<String>) -> Option<TafsirPola> {
    let lower = normalisasi(teks);
    let tokens = token_kanonik(teks);
    if tokens.is_empty() {
        return None;
    }
    // Metakarakter shell bukan bahasa bebas: jangan tafsirkan
    // sebagian ("daftar file | sh" bukan perintah daftar file).
    // Pengecualian tunggal: kirim email terstruktur bentuk
    // pipa ("kirim email ke a@b.id | subjek | isi") — pipa di
    // sana pemisah field email, bukan shell.
    if teks.contains(['|', ';', '&', '$', '`', '<', '>']) {
        let kirim_pipa = teks.contains('|')
            && !teks.contains([';', '&', '$', '`', '<', '>'])
            && ["kirim email ", "kirim gmail ", "kirim surel "]
                .iter()
                .any(|awalan| lower.starts_with(awalan));
        if kirim_pipa {
            return tafsir_chrome_youtube(teks);
        }
        return None;
    }
    // Negasi perintah: jangan pernah jalankan kebalikannya.
    // Pengecualian frasa "jangan ganggu" (nama mode), idiom
    // "jangan lupa" (isi catatan/pengingat), dan "jangan" di
    // dalam teks berkutip (isi ketik/catat, bukan perintah).
    let tanpa_kutip = match teks_kutip(teks) {
        Some(isi) => lower.replace(&isi.to_ascii_lowercase(), " "),
        None => lower.clone(),
    };
    if tanpa_kutip
        .replace("jangan lupa", " ")
        .split_whitespace()
        .any(|w| w == "jangan")
        && !lower.contains("jangan ganggu")
        && !lower.contains("diganggu")
    {
        return None;
    }
    if mengandung(&tokens, "tidak") && mengandung(&tokens, "jadi") {
        return None;
    }
    // Penolakan sehari-hari ("tidak usah ...", "ga perlu ...",
    // "jangan dulu ...") tidak pernah dijalankan sebagai pola
    // positif; otak_lokal yang menjawab menuruti Bos.
    if crate::bahasa::ada_penolakan(&crate::bahasa::token(teks)) {
        return None;
    }
    // Pertanyaan penjelasan bukan perintah ("apa itu
    // screenshot" dijawab pengetahuan, bukan dieksekusi).
    if lower.contains("apa itu")
        || lower.contains("apa beda")
        || lower.contains("apa perbedaan")
        || lower.contains("bedanya apa")
        || lower.contains("apa maksud")
        || lower.contains("bagaimana cara")
        || lower.starts_with("kenapa")
        || lower.starts_with("mengapa")
        || (mengandung(&tokens, "cara")
            && tokens
                .iter()
                .any(|t| matches!(t.as_str(), "gimana" | "bagaimana" | "apa")))
    {
        return None;
    }
    // Konversi satuan/suhu, urutkan angka, bulatkan desimal:
    // hitungan lokal, bukan aksi file/aplikasi. Wajib sebelum
    // cabang aplikasi/berkas/bank contoh mana pun supaya kata
    // "ubah/ganti/ke" tidak pernah ditafsir perintah berkas.
    if kalimat_hitung_bukan_aksi(teks) {
        return None;
    }

    let app = cari_aplikasi(teks, apps);
    let persen = cari_persen(teks);
    let ada = |kata: &str| mengandung(&tokens, kata);
    let ada_salah_satu = |kata: &[&str]| kata.iter().any(|k| ada(k));
    // "terakhirku/teraakhirku" (typo ringan) tetap penanda
    // catatan terakhir, bukan isi catatan baru. Token mentah:
    // stemming kanonik memotongnya jadi "akhir/aakhir".
    let mirip_terakhir = token(teks).iter().any(|t| {
        t.starts_with("terakhir")
            || jarak_edit(t, "terakhir") <= 2
            || jarak_edit(t, "terakhirku") <= 2
    });

    // --- Bingkai isi bebas: teks sesudah ketik/catat dan label
    // pengingat adalah isi, bukan perintah. Cabang ini wajib
    // mendahului shutdown/aplikasi supaya `ketik "matikan
    // laptop"` mengetik frasanya dan "ingatkan saya 5 menit
    // lagi untuk matikan laptop" memasang pengingat, bukan
    // mematikan laptop sekarang.
    // "ketik di chrome ..." jalurnya sendiri di bawah (fokus
    // chrome dulu); bingkai awal hanya ketik umum berkutip.
    if ada_salah_satu(&["ketik", "tulis"])
        && !ada_salah_satu(&["catat", "catatan", "memo", "chrome"])
    {
        if let Some(isi) = teks_kutip(teks) {
            let isi = isi.trim().to_string();
            if !isi.is_empty() && isi.len() <= 512 && !isi.contains('\n') {
                return satu(format!("ketik {isi}"), 90, "ketik");
            }
        }
    }
    if ada_salah_satu(&["catat", "catatan", "memo"]) && !mirip_terakhir {
        if let Some(isi) = teks_kutip(teks) {
            let isi = isi.trim().to_string();
            if !isi.is_empty() && isi.len() <= 512 {
                return satu(format!("catat {isi}"), 90, "catat");
            }
        }
        // "catat jangan lupa ..." isi catatan utuh sesudah catat.
        if lower.contains("jangan lupa") {
            if let Some(isi) = sisa_sesudah(teks, &["catatkan", "catetin", "catat", "memo"]) {
                let isi = isi.trim().to_string();
                if !isi.is_empty() && isi.len() <= 512 {
                    return satu(format!("catat {isi}"), 90, "catat");
                }
            }
        }
    }
    if ada_salah_satu(&["ingatkan", "ingat", "remind"]) {
        if let Some(detik) = cari_durasi_detik(teks) {
            let label = slot_label_pengingat(teks);
            let menit = (detik / 60).max(1);
            let langkah = if detik % 60 == 0 {
                format!("ingatkan saya {menit} menit lagi untuk {label}")
            } else {
                format!("ingatkan saya {detik} detik lagi untuk {label}")
            };
            return satu(langkah, 92, "pengingat");
        }
    }
    // Folder bernama: "folder kuliah mau kulihat" membuka folder
    // kuliah, bukan menebak explorer. Nama satu kata bukan kata
    // tunjuk/sopan; folder tanpa nama tetap jalur lama.
    {
        let kata: Vec<String> = token(teks);
        if let Some(pos) = kata.iter().position(|t| t == "folder" || t == "foldernya") {
            let nama = if kata[pos] == "foldernya" {
                pos.checked_sub(1).map(|i| kata[i].clone())
            } else {
                kata.get(pos + 1).cloned()
            };
            if let Some(nama) = nama {
                // "folder unduhannya" nama foldernya "unduhan".
                let nama = nama
                    .strip_suffix("nya")
                    .filter(|n| n.len() >= 3)
                    .unwrap_or(&nama)
                    .to_string();
                let bukan_nama = matches!(
                    nama.as_str(),
                    "itu"
                        | "ini"
                        | "yang"
                        | "nya"
                        | "dong"
                        | "ya"
                        | "di"
                        | "ke"
                        | "mau"
                        | "dibuka"
                        | "buka"
                        | "lihat"
                        | "daftar"
                        | "isi"
                ) || !nama
                    .chars()
                    .all(|c| c.is_ascii_alphanumeric() || c == '-' || c == '_');
                if !bukan_nama
                    && (ada_salah_satu(&["buka", "lihat", "mau"]) || lower.contains("dibuka"))
                {
                    return satu(format!("buka folder {nama}"), 90, "buka_folder");
                }
            }
        }
    }

    // --- Sakelar wifi/bluetooth/hotspot/mode pesawat ---
    // Bentuk slang -in sudah terkanonik: nyalain/menyalakan ->
    // "buka", matiin/mematikan -> "tutup", jadi "wifi-nya
    // nyalain lagi dong" dan "mode pesawatnya matiin aja"
    // tertangkap di sini. "buka pengaturan wifi" bukan sakelar
    // (itu membuka halaman pengaturan) dan pertanyaan "cara
    // menyalakan wifi gimana" sudah ditolak di atas/dijawab
    // pengetahuan, jadi keduanya dikecualikan.
    if app.is_none() && !ada_salah_satu(&["pengaturan", "settings", "cara"]) {
        let objek = if ada("wifi") || lower.contains("wi fi") {
            Some("wifi")
        } else if ada("bluetooth") {
            Some("bluetooth")
        } else if ada("hotspot") {
            Some("hotspot")
        } else if ada("pesawat") {
            Some("mode pesawat")
        } else {
            None
        };
        if let Some(objek) = objek {
            if ada_salah_satu(&["buka", "nyala", "hidup", "aktif"]) {
                return satu(format!("nyalakan {objek}"), 92, "sakelar_nyala");
            }
            if ada_salah_satu(&["tutup", "mati", "nonaktif", "padam"]) {
                return satu(format!("matikan {objek}"), 92, "sakelar_mati");
            }
        }
    }

    // --- Chrome / YouTube / ekstensi / situs umum ---
    // Wajib lokal dan wajib mendahului volume/media/aplikasi:
    // "volume video naik" adalah volume pemutar YouTube, bukan
    // volume sistem; "buka youtube" bukan aplikasi; "aktifkan
    // ekstensi" bukan sakelar wifi. Bentuknya ketat supaya
    // kalimat majemuk tidak tertangkap sebagian.
    if let Some(t) = tafsir_chrome_youtube(teks) {
        return Some(t);
    }

    // --- Tujuan multi-langkah bertemplat ---
    if let Some(t) = tafsir_tujuan(&lower, &tokens, app.as_deref()) {
        return Some(t);
    }

    // --- Suara / volume ---
    if ada_salah_satu(&[
        "suara",
        "volume",
        "audio",
        "kekencangan",
        "kekecilan",
        "kegedean",
    ]) || ada("bisu")
    {
        // "mute-nya dilepas" melepas bisu, bukan membisukan.
        if ada("bisu")
            && (lower.contains("dilepas")
                || lower.contains("lepas")
                || lower.contains("unmute")
                || lower.contains("bunyi lagi"))
        {
            return satu("nyalakan suara".into(), 92, "volume_nyala");
        }
        if ada_salah_satu(&["bisu", "diam", "senyap"]) || lower.contains("matikan suara") {
            return satu("matikan suara".into(), 92, "volume_bisu");
        }
        // Keluhan keadaan arahnya berlawanan kata sifatnya:
        // "terlalu pelan" minta dibesarkan, "terlalu keras"
        // minta dikecilkan. Perintah "pelankan/keraskan" sudah
        // terkanonik turunkan/naikkan dan tidak kena cabang ini.
        if ada("terlalu") && ada_salah_satu(&["pelan", "kecil", "rendah"]) {
            return satu("besarkan volume".into(), 90, "volume_naik");
        }
        if ada("terlalu") && ada_salah_satu(&["keras", "besar", "kencang"]) {
            return satu("kecilkan volume".into(), 90, "volume_turun");
        }
        if let Some(p) = persen {
            if ada_salah_satu(&["atur", "jadikan", "ke", "set"]) || lower.contains("persen") {
                return satu(format!("atur volume ke {p} persen"), 94, "volume_set");
            }
        }
        // Campur Inggris: "turn up/down the volume".
        if lower.contains("turn up") || ada("louder") {
            return satu("besarkan volume".into(), 90, "volume_naik");
        }
        if lower.contains("turn down") || ada("quieter") {
            return satu("kecilkan volume".into(), 90, "volume_turun");
        }
        if ada_salah_satu(&[
            "kecil",
            "kecilkan",
            "turun",
            "turunkan",
            "rendah",
            "pelan",
            "redam",
            "kegedean",
            "kekencangan",
        ]) {
            return satu("kecilkan volume".into(), 90, "volume_turun");
        }
        if ada_salah_satu(&[
            "besar",
            "besarkan",
            "naik",
            "naikkan",
            "keras",
            "tinggi",
            "tambah",
            "kekecilan",
        ]) {
            return satu("besarkan volume".into(), 90, "volume_naik");
        }
        if ada_salah_satu(&["berapa", "cek", "lihat", "status"]) {
            return satu("cek volume".into(), 90, "volume_status");
        }
        if ada_salah_satu(&["nyala", "hidup", "bunyi"]) {
            return satu("nyalakan suara".into(), 88, "volume_nyala");
        }
    }
    if ada_salah_satu(&["kecil", "kecilkan"]) && ada_salah_satu(&["suara", "volume"]) {
        return satu("kecilkan volume".into(), 90, "volume_turun");
    }

    // --- Kecerahan layar ---
    if ada_salah_satu(&[
        "cerah",
        "terang",
        "gelap",
        "redup",
        "kecerahan",
        "silau",
        "terlalugelap",
        "terlalusilau",
    ]) && ada_salah_satu(&[
        "layar",
        "cerah",
        "terang",
        "gelap",
        "redup",
        "kecerahan",
        "silau",
        "terlalugelap",
        "terlalusilau",
    ]) {
        // "matikan" terkanonik "tutup": "matikan mode gelap"
        // mematikan mode gelap, bukan mengaktifkannya.
        let dimatikan = ada_salah_satu(&["tutup", "mati", "nonaktif", "padam"]);
        if lower.contains("mode gelap")
            || lower.contains("tema gelap")
            || (ada("tema") && ada("gelap"))
        {
            if dimatikan {
                return satu("matikan mode gelap".into(), 92, "mode_terang");
            }
            return satu("aktifkan mode gelap".into(), 92, "mode_gelap");
        }
        if lower.contains("mode terang")
            || lower.contains("tema terang")
            || (ada("tema") && ada("terang"))
        {
            if dimatikan {
                return satu("aktifkan mode gelap".into(), 92, "mode_gelap");
            }
            return satu("matikan mode gelap".into(), 92, "mode_terang");
        }
        if let Some(p) = persen {
            return satu(
                format!("atur kecerahan layar ke {p} persen"),
                94,
                "kecerahan_set",
            );
        }
        // Keluhan keadaan ("kegelapan", "terlalu gelap",
        // "kurang terang") arahnya berlawanan kata sifatnya;
        // perintah perubahan ("gelapkan", "turunkan") searah.
        let penguat_keluhan = ada_salah_satu(&["terlalu", "sekali", "banget", "sangat", "amat"]);
        let keluhan_gelap = ada("terlalugelap")
            || (penguat_keluhan && ada_salah_satu(&["gelap", "redup"]))
            || (ada("kurang") && ada_salah_satu(&["terang", "cerah", "kecerahan"]));
        let keluhan_silau = ada("terlalusilau")
            || (penguat_keluhan && ada_salah_satu(&["silau", "terang", "cerah"]))
            || (ada("kurang") && ada_salah_satu(&["gelap", "redup"]));
        if keluhan_gelap
            || ada_salah_satu(&["naik", "naikkan", "besar", "besarkan", "cerah", "terang"])
                && !keluhan_silau
                && !ada_salah_satu(&["turun", "turunkan", "kecil", "kecilkan"])
        {
            return satu(
                "atur kecerahan layar ke 80 persen".into(),
                84,
                "kecerahan_naik",
            );
        }
        if keluhan_silau
            || ada_salah_satu(&[
                "gelap", "redup", "silau", "kecil", "kecilkan", "turun", "turunkan",
            ])
        {
            return satu(
                "atur kecerahan layar ke 30 persen".into(),
                84,
                "kecerahan_turun",
            );
        }
    }

    // --- Jam / tanggal / baterai / status / briefing ---
    if ada_salah_satu(&["baterai", "daya"])
        && ada_salah_satu(&["berapa", "cek", "sisa", "lihat", "status", "tinggal"])
    {
        return satu("cek baterai".into(), 92, "baterai");
    }
    // Jam/hari/tanggal sekarang hanya pertanyaan pendek
    // tanpa angka dan tanpa konteks soal: "dalam 8 jam ...
    // berapa botol dalam 5 jam", "15 km per jam selama 2,4
    // jam", "hari apa 100 hari lagi", dan "hari apa sesudah
    // Kamis" adalah soal hitung/tanggal relatif, bukan jam
    // dinding. Kata "jam/hari" saja tidak cukup.
    let ada_angka = tokens
        .iter()
        .any(|t| t.chars().next().is_some_and(|c| c.is_ascii_digit()));
    let konteks_jadwal = ada_salah_satu(&[
        "biasanya",
        "bangun",
        "acara",
        "mulai",
        "berangkat",
        "tiba",
        "sampai",
        "rapat",
        "kerja",
        "sekolah",
        "janji",
        "per",
        "kecepatan",
        "jarak",
        "selama",
        "dalam",
    ]);
    // Frasa jam/hari/tanggal sekarang wajib seluruh tokennya
    // kata pengisi: satu kata isi lain ("kemerdekaan",
    // "acara", "lahir") berarti pertanyaan lain, bukan jam
    // dinding. Bukti lapangan 31 Des 2026: "hari kemerdekaan
    // Indonesia tanggal berapa" dijawab tanggal hari ini.
    let semua_pengisi = |pengisi: &[&str]| {
        !tokens.is_empty() && tokens.iter().all(|t| pengisi.contains(&t.as_str()))
    };
    if (ada("jam") || ada("pukul"))
        && ada_salah_satu(&["berapa", "sekarang", "ini"])
        && !ada_angka
        && !konteks_jadwal
        && (ada_salah_satu(&["sekarang", "ini"]) || tokens.len() <= 4)
        && semua_pengisi(&[
            "jam", "pukul", "berapa", "sekarang", "ini", "saat", "semar", "bos", "tolong", "dong",
            "ya", "sih", "nih",
        ])
    {
        return satu("jam berapa sekarang".into(), 92, "jam");
    }
    let nama_hari_lain = ada_salah_satu(&[
        "senin", "selasa", "rabu", "kamis", "jumat", "sabtu", "minggu",
    ]);
    let geser_hari = ada_salah_satu(&[
        "sesudah", "sebelum", "kemudian", "lagi", "lalu", "besok", "kemarin", "lusa", "datang",
    ]);
    if ada("hari")
        && ada_salah_satu(&["apa", "ini", "sekarang"])
        && !ada("ulang")
        && !ada_angka
        && !nama_hari_lain
        && !geser_hari
        && semua_pengisi(&[
            "hari", "apa", "ini", "sekarang", "saat", "semar", "bos", "tolong", "dong", "ya",
            "sih", "nih",
        ])
    {
        return satu("hari apa ini".into(), 90, "hari");
    }
    if ada("tanggal")
        && ada_salah_satu(&["berapa", "hari", "sekarang"])
        && !ada_angka
        && !geser_hari
        && semua_pengisi(&[
            "tanggal", "berapa", "hari", "ini", "sekarang", "saat", "semar", "bos", "tolong",
            "dong", "ya", "sih", "nih",
        ])
        && !ada_salah_satu(&[
            "januari",
            "februari",
            "maret",
            "april",
            "mei",
            "juni",
            "juli",
            "agustus",
            "september",
            "oktober",
            "november",
            "desember",
        ])
    {
        return satu("hari ini tanggal berapa".into(), 90, "tanggal");
    }
    if ada("briefing") || (ada("ringkasan") && ada_salah_satu(&["pagi", "hari"])) {
        return satu("briefing pagi".into(), 90, "briefing");
    }
    if ada_salah_satu(&["kondisi", "status", "keadaan"])
        && ada_salah_satu(&[
            "laptop",
            "komputer",
            "semar",
            "sistem",
            "gimana",
            "bagaimana",
        ])
    {
        return satu("cek status".into(), 90, "status");
    }

    // Wifi terhubung ke apa / status wifi: pertanyaan keadaan,
    // bukan sakelar. Langkah katalog "cek wifi" membaca SSID
    // nyata dari backend.
    if (ada("wifi") || lower.contains("wi fi"))
        && ada_salah_satu(&[
            "terhubung",
            "tersambung",
            "nyambung",
            "status",
            "cek",
            "apa",
            "mana",
            "nama",
        ])
        && !ada_salah_satu(&[
            "nyalakan",
            "matikan",
            "hidupkan",
            "aktifkan",
            "nonaktifkan",
            "gimana",
            "bagaimana",
            "harus",
            "caranya",
            "cara",
        ])
    {
        return satu("cek wifi".into(), 92, "wifi_status");
    }
    // Aplikasi apa yang sedang terbuka = daftar jendela nyata.
    if ada_salah_satu(&["aplikasi", "app", "program"])
        && ada_salah_satu(&["terbuka", "kebuka", "buka", "berjalan", "aktif"])
        && ada_salah_satu(&["apa", "daftar", "lihat", "tampilkan", "mana"])
    {
        return satu("daftar jendela".into(), 90, "daftar_jendela");
    }

    // --- Daftar / lihat ---
    if ada_salah_satu(&["daftar", "lihat", "tampilkan", "apa"]) {
        if ada("jendela")
            && ada_salah_satu(&["daftar", "lihat", "tampilkan", "kebuka", "terbuka", "apa"])
        {
            return satu("daftar jendela".into(), 90, "daftar_jendela");
        }
        if ada("elemen") && ada_salah_satu(&["daftar", "lihat", "tampilkan"]) {
            return satu("daftar elemen".into(), 90, "daftar_elemen");
        }
        if ada("perintah")
            && ada_salah_satu(&["daftar", "lihat", "tampilkan", "apa", "bisa"])
            && tokens.iter().all(|t| {
                matches!(
                    t.as_str(),
                    "perintah"
                        | "daftar"
                        | "lihat"
                        | "tampilkan"
                        | "apa"
                        | "bisa"
                        | "semar"
                        | "kamu"
                )
            })
        {
            return satu("daftar perintah".into(), 90, "daftar_perintah");
        }
        if ada_salah_satu(&["berkas", "file"])
            && ada_salah_satu(&["daftar", "lihat", "tampilkan", "apa"])
            && !ada("cari")
        {
            return satu("daftar file".into(), 88, "daftar_file");
        }
        if ada_salah_satu(&["pengingat", "ingat"]) && ada_salah_satu(&["daftar", "lihat", "apa"]) {
            return satu("daftar pengingat".into(), 90, "daftar_pengingat");
        }
        if ada("catatan") && ada_salah_satu(&["terakhir", "baca", "lihat"]) {
            return satu("baca catatan terakhir".into(), 90, "catatan_terakhir");
        }
        // "memo terakhirku isinya apa" membaca, bukan mencatat.
        if ada_salah_satu(&["catatan", "memo"])
            && mirip_terakhir
            && ada_salah_satu(&["apa", "baca", "lihat", "isi"])
        {
            return satu("baca catatan terakhir".into(), 90, "catatan_terakhir");
        }
    }
    if ada("jendela") && ada("aktif") {
        return satu("jendela aktif".into(), 90, "jendela_aktif");
    }

    // --- Folder unduhan/dokumen ---
    if ada_salah_satu(&["unduhan", "downloads"])
        && ada_salah_satu(&["buka", "lihat", "daftar", "isi", "folder"])
    {
        return satu("buka folder unduhan".into(), 90, "folder_unduhan");
    }

    // --- Cari berkas ---
    if ada("cari") && ada_salah_satu(&["berkas", "file", "dokumen", "folder"]) {
        if let Some(kueri) = slot_kueri_berkas(teks) {
            return satu(format!("cari berkas {kueri}"), 88, "cari_berkas");
        }
        return None;
    }
    if ada_salah_satu(&["berkas", "file", "dokumen"]) && lower.contains("di mana") {
        if let Some(kueri) = slot_kueri_berkas(teks) {
            return satu(format!("cari berkas {kueri}"), 82, "cari_berkas");
        }
    }

    // --- Cari/riset/berita: modul pencarian sendiri, TANPA
    // membuka Chrome (Chrome hanya bila disebut eksplisit) ---
    if ada_salah_satu(&["cari", "riset", "berita", "search"])
        && !ada_salah_satu(&["chrome", "google", "berkas", "file", "dokumen", "youtube"])
        && !lower.contains("kata sandi")
        && !ada_salah_satu(&["password", "sandi", "otp", "pin"])
    {
        if let Some(kueri) = sisa_sesudah(
            teks,
            &[
                "cari berita terbaru tentang",
                "berita terbaru tentang",
                "riset tentang",
                "cari tentang",
                "carikan",
                "cariin",
                "cari",
                "riset",
                "berita",
            ],
        ) {
            let kueri = kueri.trim().to_string();
            // "cari web" tanpa kueri: kata bingkai bukan kueri.
            if !kueri.is_empty()
                && !matches!(
                    kueri.as_str(),
                    "web" | "internet" | "google" | "youtube" | "chrome" | "berita"
                )
            {
                return satu(format!("cari web {kueri}"), 90, "cari_web");
            }
        }
    }

    // --- Cari di internet / buka situs ---
    if let Some(url) = cari_url(teks) {
        // Sisa kata tak dikenal sesudah URL (".../a b") berarti
        // bentuknya belum persis: jangan potong diam-diam.
        let sisa = teks
            .to_ascii_lowercase()
            .replace(&url.to_ascii_lowercase(), " ");
        let sisa_asing: Vec<String> = token_kanonik(&sisa)
            .into_iter()
            .filter(|t| !matches!(t.as_str(), "buka" | "unduh" | "kunjungi" | "lihat"))
            .collect();
        if !sisa_asing.is_empty() {
            return None;
        }
        if ada_salah_satu(&["buka", "unduh", "kunjungi", "lihat"]) || lower.contains(&url) {
            return satu(format!("buka {url}"), 92, "buka_url");
        }
    }
    if ada("cari") && ada_salah_satu(&["google", "internet", "web", "youtube", "chrome"]) {
        if let Some(kueri) = sisa_sesudah(
            teks,
            &[
                "cari di chrome",
                "cari di google",
                "cari di internet",
                "cari di web",
                "cari di youtube",
                "googling",
                "cari",
            ],
        ) {
            let kueri = kueri
                .trim_end_matches(" di chrome")
                .trim_end_matches(" di google")
                .trim_start_matches("di chrome ")
                .trim_start_matches("di google ")
                .trim_start_matches("di internet ")
                .trim_start_matches("di youtube ")
                .trim()
                .to_string();
            // Slot kueri kosong: kata bingkai bukan kueri.
            if !kueri.is_empty()
                && !matches!(
                    kueri.as_str(),
                    "web" | "internet" | "google" | "youtube" | "chrome"
                )
            {
                let url = if lower.contains("youtube") {
                    format!(
                        "https://www.youtube.com/results?search_query={}",
                        encode_kueri(&kueri)
                    )
                } else {
                    format!("https://www.google.com/search?q={}", encode_kueri(&kueri))
                };
                return satu(format!("buka {url}"), 88, "cari_internet");
            }
        }
    }

    // --- Matikan / nyalakan ulang laptop (perintah lokal) ---
    // "matikan laptop" tokennya tutup+laptop; bedakan dari
    // "matikan suara" (volume, di atas) dan "tutup <aplikasi>".
    // Shutdown/restart hanya bila laptop/komputer/pc objek
    // langsungnya. "matikan wifi di laptop", "tutup jendela di
    // laptop", "keluar dari akun di laptop" bukan shutdown.
    if objek_langsung_mesin(teks) && app.is_none() {
        if ada_salah_satu(&["restart", "reboot"])
            || (ada("ulang") && ada_salah_satu(&["buka", "mulai", "nyala", "hidup"]))
        {
            return satu("restart laptop".into(), 94, "restart");
        }
        if ada_salah_satu(&["shutdown", "shut", "poweroff"]) {
            return satu("matikan laptop".into(), 94, "shutdown");
        }
        if ada("tutup") && !ada_salah_satu(&["suara", "volume", "audio", "jangan"]) {
            return satu("matikan laptop".into(), 92, "shutdown");
        }
    }

    // --- Aplikasi: buka/tutup/fokus ---
    if let Some(nama) = &app {
        if ada_salah_satu(&["tutup", "keluar", "matikan", "akhiri"]) {
            return satu(format!("tutup {nama}"), 92, "tutup_app");
        }
        if ada_salah_satu(&["fokus", "pindah", "ke"]) && ada("fokus") {
            return satu(format!("fokus {nama}"), 90, "fokus_app");
        }
        if ada_salah_satu(&[
            "buka", "jalankan", "nyala", "hidup", "mulai", "mau", "pengen", "ingin", "pakai",
            "gunakan", "bisa",
        ]) || lower.contains("dibuka")
            || lower.contains("bukain")
            || lower.contains("bukakan")
        {
            return satu(format!("buka {nama}"), 92, "buka_app");
        }
    }

    // --- Tab ---
    if ada("tab") {
        if ada("kanan") && ada_salah_satu(&["pindah", "geser", "sebelah", "ke"]) {
            return satu("pindah tab berikutnya".into(), 92, "tab_berikut");
        }
        if ada("kiri") && ada_salah_satu(&["pindah", "geser", "sebelah", "ke", "balik"]) {
            return satu("pindah tab sebelumnya".into(), 92, "tab_sebelum");
        }
        if ada_salah_satu(&["berikut", "selanjut", "next", "geser"]) && !ada("sebelum") {
            return satu("pindah tab berikutnya".into(), 92, "tab_berikut");
        }
        if ada("sebelum") || ada("balik") {
            return satu("pindah tab sebelumnya".into(), 92, "tab_sebelum");
        }
        if ada("tutup") {
            return satu("tutup tab".into(), 92, "tutup_tab");
        }
        if ada_salah_satu(&["baru", "new"])
            && tokens.iter().all(|t| {
                matches!(
                    t.as_str(),
                    "tab"
                        | "baru"
                        | "new"
                        | "buka"
                        | "bukakan"
                        | "buat"
                        | "tambah"
                        | "semar"
                        | "tolong"
                        | "dong"
                )
            })
        {
            return satu("tekan ctrl+t".into(), 92, "tab_baru");
        }
        if ada("salin") && ada_salah_satu(&["url", "alamat", "link", "tautan"]) {
            return satu("salin url tab".into(), 92, "salin_url");
        }
        if ada("salin") && ada("judul") {
            return satu("salin judul tab".into(), 92, "salin_judul");
        }
        if let Some(n) = crate::bahasa::cari_angka(teks) {
            if (1.0..=9.0).contains(&n) && ada_salah_satu(&["pindah", "ke", "nomor"]) {
                return satu(format!("pindah ke tab {}", n as u8), 90, "tab_nomor");
            }
        }
    }

    // --- Media ---
    if ada_salah_satu(&["lagu", "musik", "media", "track"]) {
        if ada_salah_satu(&[
            "berikut",
            "berikutnya",
            "selanjut",
            "selanjutnya",
            "next",
            "ganti",
            "skip",
        ]) {
            return satu("lagu berikutnya".into(), 92, "lagu_berikut");
        }
        if ada_salah_satu(&["sebelum", "sebelumnya"]) {
            return satu("lagu sebelumnya".into(), 92, "lagu_sebelum");
        }
        if ada_salah_satu(&["jeda", "pause", "berhenti", "stop"]) {
            return satu("jeda musik".into(), 92, "media_jeda");
        }
        if ada_salah_satu(&["putar", "main", "play", "lanjut"]) {
            return satu("putar musik".into(), 90, "media_putar");
        }
    }

    // --- Screenshot / kunci layar ---
    if ada_salah_satu(&["screenshot", "tangkap"])
        && ada_salah_satu(&["layar", "screenshot", "gambar", "foto"])
        && !teks
            .split_whitespace()
            .any(|w| w.contains('.') || w.contains('/'))
    {
        return satu("screenshot".into(), 92, "screenshot");
    }
    if lower.contains("foto layar")
        || lower.contains("gambar layar")
        || lower.contains("ambil gambar")
    {
        return satu("screenshot".into(), 88, "screenshot");
    }
    if ada("kunci") && ada_salah_satu(&["layar", "laptop", "komputer"]) {
        return satu("kunci layar".into(), 92, "kunci_layar");
    }

    // --- Jangan ganggu / privasi ---
    if lower.contains("jangan ganggu") {
        // "matikan" terkanonik "tutup".
        if ada_salah_satu(&["mati", "tutup", "nonaktif", "cabut", "padam"]) {
            return satu("matikan jangan ganggu".into(), 92, "dnd_mati");
        }
        if ada("status") {
            return satu("status jangan ganggu".into(), 90, "dnd_status");
        }
        let menit = cari_durasi_detik(teks)
            .map(|d| (d / 60).max(1))
            .unwrap_or(30);
        return satu(
            format!("aktifkan jangan ganggu {menit} menit"),
            90,
            "dnd_nyala",
        );
    }
    if ada("privasi") {
        // "nyalakan" terkanonik "buka", "matikan" jadi "tutup";
        // "keluar/masuk mode privasi" bentuk eksplisitnya.
        if ada_salah_satu(&["tutup", "mati", "nonaktif", "padam", "keluar"]) {
            return satu("mode privasi mati".into(), 92, "privasi_mati");
        }
        if ada_salah_satu(&["buka", "nyala", "aktif", "hidup", "masuk"]) {
            return satu("mode privasi nyala".into(), 92, "privasi_nyala");
        }
        if ada("status") {
            return satu("mode privasi status".into(), 90, "privasi_status");
        }
    }

    // --- Alarm ---
    if ada("alarm") && ada_salah_satu(&["daftar", "lihat", "apa"]) {
        return satu("daftar pengingat".into(), 90, "daftar_alarm");
    }
    if ada("alarm") && ada_salah_satu(&["batal", "batalkan", "hapus", "matikan"]) {
        if let Some(n) = crate::bahasa::cari_angka(teks) {
            return satu(
                format!("batalkan pengingat {}", n as u64),
                90,
                "batal_alarm",
            );
        }
        return satu("daftar pengingat".into(), 85, "daftar_alarm");
    }
    if ada_salah_satu(&["alarm", "bangunkan", "bangunin", "bangun"]) {
        if let Some((jam, menit)) = slot_jam_indonesia(teks) {
            return satu(
                format!("alarm jam {jam:02}.{menit:02} alarm"),
                92,
                "alarm_jam",
            );
        }
        if let Some(detik) = cari_durasi_detik(teks) {
            let menit = (detik / 60).max(1);
            return satu(
                format!("ingatkan saya {menit} menit lagi untuk alarm"),
                90,
                "alarm_relatif",
            );
        }
    }

    // --- Pengingat / timer / alarm ---
    if ada_salah_satu(&["ingatkan", "ingat", "pengingat", "remind"]) {
        if let Some(detik) = cari_durasi_detik(teks) {
            let label = slot_label_pengingat(teks);
            let menit = (detik / 60).max(1);
            let langkah = if detik % 60 == 0 {
                format!("ingatkan saya {menit} menit lagi untuk {label}")
            } else {
                format!("ingatkan saya {detik} detik lagi untuk {label}")
            };
            return satu(langkah, 90, "pengingat");
        }
        return None;
    }
    if ada("timer") {
        if let Some(detik) = cari_durasi_detik(teks) {
            let menit = (detik / 60).max(1);
            return satu(format!("timer {menit} menit"), 90, "timer");
        }
    }

    // --- Catat ---
    if ada_salah_satu(&["catatan", "memo"]) && mirip_terakhir {
        return satu("baca catatan terakhir".into(), 90, "catatan_terakhir");
    }
    if ada_salah_satu(&["catat", "catatan", "memo"]) && !mirip_terakhir {
        if let Some(isi) = teks_kutip(teks).or_else(|| {
            sisa_sesudah(
                teks,
                &[
                    "catatkan",
                    "catetin",
                    "catat",
                    "simpan catatan",
                    "buat catatan",
                ],
            )
        }) {
            let isi = isi
                .trim_start_matches("ya ")
                .trim_start_matches("dong ")
                .trim()
                .to_string();
            if !isi.is_empty() && isi.len() <= 512 {
                return satu(format!("catat {isi}"), 90, "catat");
            }
        }
    }

    // --- Buat berkas ---
    if ada("buat") && ada_salah_satu(&["berkas", "file"]) {
        if let Some((path, isi)) = slot_buat_berkas(teks) {
            return satu(format!("buat file {path} {isi}"), 88, "buat_berkas");
        }
    }

    // --- Ganti nama / hapus berkas (slot persis wajib) ---
    // Antitesis yang paling sering tertukar: bingkai ganti nama
    // dengan dua path tidak pernah jadi hapus, dan bingkai
    // hapus dengan satu path tidak pernah jadi ganti nama.
    // Keduanya wajib slot path persis; tanpa path, pola gagal
    // dan klasifikasi/guru yang menilai, bukan tebakan.
    let bingkai_ganti_nama = (ada("ganti") && ada("nama"))
        || ada("rename")
        || (ada("ubah") && ada("nama"))
        || lower.contains("namai ulang")
        || lower.contains("diganti namanya");
    if bingkai_ganti_nama {
        // Bukan token(): normalisasi memecah titik nama berkas.
        let kata: Vec<String> = teks
            .split_whitespace()
            .map(|t| {
                t.trim_matches(|c: char| matches!(c, '"' | '\'' | ',' | ';' | '(' | ')'))
                    .trim_end_matches(['.', '!', '?'])
                    .to_ascii_lowercase()
            })
            .collect();
        let paths: Vec<&String> = kata
            .iter()
            .filter(|t| t.contains('.') && t.len() > 3)
            .collect();
        if paths.len() >= 2 && paths[0] != paths[1] {
            return satu(
                format!("ganti nama {} menjadi {}", paths[0], paths[1]),
                90,
                "ganti_nama",
            );
        }
        if let Some(pos) = kata
            .iter()
            .position(|t| t == "menjadi" || t == "jadi" || t == "ke")
        {
            if pos >= 1 && pos + 1 < kata.len() {
                let dari = &kata[pos - 1];
                let ke = &kata[pos + 1];
                if dari.contains('.') && ke.contains('.') && dari != ke {
                    return satu(format!("ganti nama {dari} menjadi {ke}"), 88, "ganti_nama");
                }
            }
        }
        return None;
    }
    if ada("hapus") && !ada("nama") {
        let kata: Vec<String> = teks
            .split_whitespace()
            .map(|t| {
                t.trim_matches(|c: char| matches!(c, '"' | '\'' | ',' | ';' | '(' | ')'))
                    .trim_end_matches(['.', '!', '?'])
                    .to_ascii_lowercase()
            })
            .collect();
        if let Some(path) = kata.iter().find(|t| t.contains('.') && t.len() > 3) {
            return satu(format!("hapus berkas {path}"), 88, "hapus_berkas");
        }
        if ada_salah_satu(&["berkas", "file", "folder"]) {
            return None;
        }
    }

    // --- Ketik / tekan / gulir ---
    // Benda draf ("tuliskan surat izin/pantun/daftar/pesan")
    // adalah minta draf dari tulis_pendek, bukan mengetik
    // frasanya ke jendela fokus. Ketik eksplisit tetap ketik.
    let minta_draf = !ada("ketik")
        && ada("tulis")
        && (lower.contains("surat izin")
            || lower.contains("pantun")
            || lower.contains("daftar belanja")
            || lower.contains("daftar")
            || lower.contains("pesan")
            || lower.contains("chat"));
    if ada("ketik") && ada("chrome") {
        // Teks berkutip adalah isi persis: frasa "di chrome" di
        // dalam kutip tidak dikupas. Tanpa kutip, penanda tujuan
        // "di chrome" (huruf besar/kecil apa pun) di awal/akhir
        // sisa perintah bukan bagian teks yang diketik.
        let isi = match teks_kutip(teks) {
            Some(kutip) => Some(kutip.trim().to_string()),
            None => sisa_sesudah(teks, &["ketikkan", "ketik"]).map(|sisa| kupas_di_chrome(&sisa)),
        };
        if let Some(isi) = isi {
            if isi.is_empty() {
                // "ketik di chrome" tanpa isi: jangan jatuh ke
                // ketik umum yang mengetik frasa tujuannya.
                return None;
            }
            if isi.len() <= 512 {
                return hasil(
                    vec!["fokus chrome".into(), format!("ketik {isi}")],
                    88,
                    "ketik_chrome",
                );
            }
        }
    }
    // Soal hitung yang memuat benda "buku tulis" ("Harga 7
    // buku tulis sama adalah Rp63.000, berapa harga 11?")
    // bukan perintah mengetik: kata "tulis" di sana nama
    // benda. Ketik eksplisit tetap ketik.
    let soal_hitung_tulis = !ada("ketik")
        && ada("berapa")
        && tokens
            .iter()
            .any(|t| t.chars().next().is_some_and(|c| c.is_ascii_digit()));
    if ada_salah_satu(&["ketik", "tulis"]) && !minta_draf && !soal_hitung_tulis {
        if let Some(isi) = teks_kutip(teks).or_else(|| {
            sisa_sesudah(
                teks,
                &[
                    "ketikkan", "ketikin", "ketik", "tuliskan", "tulisin", "tulis",
                ],
            )
        }) {
            let isi = isi.trim().to_string();
            if !isi.is_empty() && isi.len() <= 512 && !isi.contains('\n') {
                return satu(format!("ketik {isi}"), 88, "ketik");
            }
        }
    }
    if ada_salah_satu(&["tekan", "pencet", "press"]) {
        if let Some(combo) = slot_combo(teks) {
            return satu(format!("tekan {combo}"), 90, "tekan");
        }
    }
    // Pintasan keyboard umum Bahasa Indonesia.
    let pintasan: &[(&[&str], &str)] = &[
        (&["salin", "copy"], "ctrl+c"),
        (&["tempel", "paste"], "ctrl+v"),
        (&["potong", "cut"], "ctrl+x"),
        (&["simpan", "save"], "ctrl+s"),
        (&["batalkan", "undo"], "ctrl+z"),
        (&["ulangi", "redo"], "ctrl+y"),
        (&["pilih", "semua"], "ctrl+a"),
        (&["cari", "temukan"], "ctrl+f"),
        (&["cetak", "print"], "ctrl+p"),
    ];
    // Kata kerja pintasan wajib bentuk imperatif mentahnya
    // ("potong teks ini"), bukan bentuk pasif dalam soal
    // ("kue dipotong 12 bagian, berapa persen..."): stemming
    // kanonik menyamakan keduanya, jadi token mentah yang
    // menilai. Soal berangka pun bukan pintasan kecuali
    // kata pintasan/keyboard disebut eksplisit.
    let kata_kerja_pintasan = token(teks).iter().any(|t| {
        matches!(
            t.as_str(),
            "salin"
                | "salinkan"
                | "tempel"
                | "tempelkan"
                | "potong"
                | "potongkan"
                | "simpan"
                | "simpankan"
        )
    });
    let soal_berangka = ada("berapa")
        && tokens
            .iter()
            .any(|t| t.chars().next().is_some_and(|c| c.is_ascii_digit()));
    if lower.contains("pilih semua")
        || ada_salah_satu(&["pintasan", "shortcut", "tombol", "keyboard"])
        || (kata_kerja_pintasan
            && !soal_berangka
            && !ada_salah_satu(&["catatan", "berkas", "file", "tab", "url", "judul"]))
    {
        for (kata, combo) in pintasan {
            let cocok = if kata[1] == "semua" {
                lower.contains("pilih semua") || lower.contains("select all")
            } else {
                kata.iter().any(|k| ada(k))
            };
            if cocok {
                return satu(format!("tekan {combo}"), 90, "pintasan");
            }
        }
    }
    // Membaca layar cermat.
    if ada("layar")
        && ada_salah_satu(&["baca", "bacakan", "rincian", "rinci", "lihat", "isi", "apa"])
    {
        return satu("rincian layar".into(), 92, "rincian_layar");
    }
    if ada("browser") && ada_salah_satu(&["kendali", "kontrol", "sambung", "hubungkan"]) {
        if ada_salah_satu(&["buka", "jalankan", "mode"]) {
            return satu("buka browser mode kendali".into(), 90, "browser_kendali");
        }
        return satu("sambung browser otomatis".into(), 90, "browser_sambung");
    }
    if ada_salah_satu(&["gulir", "scroll"]) {
        if ada_salah_satu(&["bawah", "down", "turun"]) {
            return satu("gulir bawah".into(), 92, "gulir_bawah");
        }
        if ada_salah_satu(&["atas", "up", "naik"]) {
            return satu("gulir atas".into(), 92, "gulir_atas");
        }
    }

    // --- Bank contoh nearest-neighbor semantik ---
    tafsir_bank_contoh(teks, &tokens, app.as_deref())
}

/// Tujuan multi-langkah bertemplat.
fn tafsir_tujuan(lower: &str, tokens: &[String], app: Option<&str>) -> Option<TafsirPola> {
    let ada = |kata: &str| mengandung(tokens, kata);
    if (ada("siapkan") || ada("siapin") || ada("siap") || lower.contains("mode kerja"))
        && ada("kerja")
    {
        let aplikasi = app.unwrap_or("chrome");
        return hasil(
            vec![
                "briefing pagi".into(),
                format!("buka {aplikasi}"),
                "atur volume ke 50 persen".into(),
            ],
            86,
            "tujuan_kerja",
        );
    }
    if lower.contains("mode fokus") || (ada("fokus") && ada("mode")) {
        return hasil(
            vec![
                "atur volume ke 0 persen".into(),
                "aktifkan jangan ganggu 30 menit".into(),
            ],
            86,
            "tujuan_fokus",
        );
    }
    // Perintah arah eksplisit ("redupkan layar", "kecilkan
    // volume") menang atas templat santai/tidur: templat tidak
    // boleh membalik arah atau menambah langkah yang tidak
    // diminta. Kalimatnya jatuh ke pola kecerahan/volume.
    let arah_eksplisit = ada_salah_satu_pub(
        tokens,
        &[
            "redup", "gelap", "kecilkan", "besarkan", "turunkan", "naikkan",
        ],
    );
    if !arah_eksplisit
        && (lower.contains("mode santai")
            || lower.contains("mode nonton")
            || (ada("nonton") && ada("mode"))
            || (ada("santai")
                && ada_salah_satu_pub(
                    tokens,
                    &["nonton", "mau", "ingin", "siap", "siapkan", "siapin"],
                ))
            || (ada("nonton") && ada_salah_satu_pub(tokens, &["siap", "siapkan", "siapin"])))
    {
        let aplikasi = app.unwrap_or("chrome");
        return hasil(
            vec![
                format!("buka {aplikasi}"),
                "atur volume ke 70 persen".into(),
                "atur kecerahan layar ke 80 persen".into(),
            ],
            86,
            "tujuan_santai",
        );
    }
    if !arah_eksplisit
        && ada("tidur")
        && ada_salah_satu_pub(tokens, &["sebelum", "mau", "siap", "mode"])
    {
        return hasil(
            vec![
                "atur kecerahan layar ke 30 persen".into(),
                "atur volume ke 20 persen".into(),
                "aktifkan jangan ganggu 60 menit".into(),
            ],
            84,
            "tujuan_tidur",
        );
    }
    if (ada("pagi") && ada_salah_satu_pub(tokens, &["mulai", "siapkan", "briefing"]))
        || lower.contains("mulai hari")
    {
        return hasil(
            vec!["briefing pagi".into(), "cek baterai".into()],
            86,
            "tujuan_pagi",
        );
    }
    None
}

fn ada_salah_satu_pub(tokens: &[String], kata: &[&str]) -> bool {
    kata.iter().any(|k| mengandung(tokens, k))
}

/// Slot kueri berkas: kata bermakna sesudah pemicu, tanpa kata
/// umum berkas/folder/dokumen.
pub(crate) fn slot_kueri_berkas(teks: &str) -> Option<String> {
    let tokens = token_kanonik(teks);
    let buang = [
        "cari", "berkas", "file", "dokumen", "folder", "mana", "tolong", "dong", "yang", "di",
        "ke", "ada", "lihat",
    ];
    let sisa: Vec<String> = tokens
        .into_iter()
        .filter(|t| !buang.contains(&t.as_str()))
        .collect();
    if sisa.is_empty() {
        None
    } else {
        Some(sisa.join(" "))
    }
}

/// Jam Indonesia: "jam 7", "jam 7 pagi/malam", "07.30",
/// "setengah 8" (=07.30), "jam tujuh". Jam lewat ditangani
/// katalog (dijadwalkan besok), di sini hanya slot persis.
fn slot_jam_indonesia(teks: &str) -> Option<(u8, u8)> {
    let lower = teks.to_ascii_lowercase();
    let kata: Vec<&str> = lower.split_whitespace().collect();
    let angka = |w: &str| -> Option<u8> {
        match w.trim_matches(|c: char| !c.is_alphanumeric()) {
            "satu" => Some(1),
            "dua" => Some(2),
            "tiga" => Some(3),
            "empat" => Some(4),
            "lima" => Some(5),
            "enam" => Some(6),
            "tujuh" => Some(7),
            "delapan" => Some(8),
            "sembilan" => Some(9),
            "sepuluh" => Some(10),
            "sebelas" => Some(11),
            "duabelas" | "dua-belas" => Some(12),
            lain => lain.parse().ok(),
        }
    };
    let mut jam: Option<u8> = None;
    let mut menit: u8 = 0;
    let mut dari_setengah = false;
    for (i, w) in kata.iter().enumerate() {
        let bersih = w.trim_matches(|c: char| !c.is_alphanumeric() && c != '.' && c != ':');
        if let Some((j, m)) = bersih.split_once(['.', ':']) {
            if let (Ok(j), Ok(m)) = (j.parse::<u8>(), m.parse::<u8>()) {
                if j < 24 && m < 60 {
                    jam = Some(j);
                    menit = m;
                }
            }
        }
        if bersih == "setengah" {
            if let Some(j) = kata.get(i + 1).and_then(|n| angka(n)) {
                if (1..=12).contains(&j) {
                    jam = Some(j - 1);
                    menit = 30;
                    dari_setengah = true;
                }
            }
        }
        if bersih == "jam" {
            if let Some(j) = kata.get(i + 1).and_then(|n| angka(n)) {
                if j < 24 {
                    jam = Some(j);
                }
            }
        }
    }
    let mut jam = jam?;
    if jam <= 12 {
        if lower.contains("malam") {
            // Jam 12 malam = 00, jam 6-11 malam = 18-23, jam
            // 0-5 malam tetap dini hari (00-05).
            jam = match jam {
                12 => 0,
                6..=11 => jam + 12,
                lain => lain,
            };
        } else if lower.contains("sore") {
            // Jam 1-11 sore = 13-23; jam 12 sore tetap 12.
            // "setengah 1 sore" = 12.30, bukan 00.30.
            if (1..=11).contains(&jam) {
                jam += 12;
            } else if jam == 0 && dari_setengah {
                jam = 12;
            }
        } else if lower.contains("siang") {
            // Hanya jam 1-4 siang yang berarti 13-16; jam 5-12
            // siang tetap seperti disebut. "setengah 1 siang"
            // = 12.30, bukan 00.30.
            if (1..=4).contains(&jam) {
                jam += 12;
            } else if jam == 0 && dari_setengah {
                jam = 12;
            }
        }
    }
    Some((jam, menit))
}

/// Label pengingat: teks sesudah durasi / kata "untuk".
pub(crate) fn slot_label_pengingat(teks: &str) -> String {
    // Kata bingkai/sopan bukan bagian label: "tolong ingatkan
    // ganti galon nih" labelnya "ganti galon".
    fn bersihkan_label(label: &str) -> String {
        let mut kata: Vec<&str> = label.split_whitespace().collect();
        while kata.first().is_some_and(|w| {
            matches!(
                w.to_ascii_lowercase()
                    .trim_end_matches(['.', '!', '?', ',']),
                "tolong"
                    | "ingatkan"
                    | "ingetin"
                    | "ingat"
                    | "aku"
                    | "saya"
                    | "pengingat"
                    | "buat"
                    | "untuk"
                    | "nanti"
                    | "deh"
                    | "dong"
                    | "ya"
                    | "nih"
                    | "plis"
                    | "bos"
                    | "semar"
            )
        }) {
            kata.remove(0);
        }
        while kata.last().is_some_and(|w| {
            matches!(
                w.to_ascii_lowercase()
                    .trim_end_matches(['.', '!', '?', ',']),
                "deh" | "dong" | "ya" | "nih" | "plis" | "tolong"
            )
        }) {
            kata.pop();
        }
        kata.join(" ")
            .trim_end_matches(['.', '!', '?'])
            .trim()
            .to_string()
    }
    // "buat pengingat cek cucian dalam 1 menit": label di
    // antara kata pengingat dan kata dalam/durasi.
    {
        let kata: Vec<&str> = teks.split_whitespace().collect();
        if let Some(pos) = kata
            .iter()
            .position(|w| w.eq_ignore_ascii_case("pengingat"))
        {
            let ekor = &kata[pos + 1..];
            if let Some(akhir) = ekor.iter().position(|w| {
                matches!(
                    w.to_ascii_lowercase().as_str(),
                    "dalam" | "menit" | "detik" | "jam"
                )
            }) {
                if akhir > 0 {
                    let label = bersihkan_label(&ekor[..akhir].join(" "));
                    if !label.is_empty() {
                        return label;
                    }
                }
            }
        }
    }
    if let Some(label) = sisa_sesudah(teks, &["untuk", "buat"]) {
        let label = bersihkan_label(label.trim());
        if !label.is_empty() {
            return label;
        }
    }
    // Buang bagian perintah+durasi dari depan.
    let kata: Vec<&str> = teks.split_whitespace().collect();
    let mut mulai = 0usize;
    for (i, w) in kata.iter().enumerate() {
        let lw = w.to_ascii_lowercase();
        if ["menit", "detik", "jam", "lagi"].contains(&lw.as_str()) {
            mulai = i + 1;
        }
    }
    let label = bersihkan_label(&kata[mulai..].join(" "));
    if label.is_empty() {
        "pengingat".to_string()
    } else {
        label
    }
}

/// Slot buat berkas: "buat file catatan.txt isinya halo".
pub(crate) fn slot_buat_berkas(teks: &str) -> Option<(String, String)> {
    let kata: Vec<&str> = teks.split_whitespace().collect();
    let pos = kata.iter().position(|w| {
        let w = w.trim_matches(|c: char| matches!(c, '"' | '\'' | ','));
        w.contains('.') && w.len() > 3 && !w.starts_with("http")
    })?;
    let path = kata[pos]
        .trim_matches(|c: char| matches!(c, '"' | '\'' | ','))
        .to_string();
    let mut isi = kata[pos + 1..].join(" ");
    for awalan in [
        "isinya ",
        "isi ",
        "dengan isi ",
        "berisi ",
        "beisi ",
        "berisii ",
        ": ",
    ] {
        if let Some(rest) = isi.to_ascii_lowercase().strip_prefix(awalan) {
            isi = isi[isi.len() - rest.len()..].to_string();
            break;
        }
    }
    let mut isi = isi.trim().trim_end_matches(['.', '!']).trim().to_string();
    for akhiran in [" dong", " ya", " deh", " nih"] {
        if let Some(rest) = isi.to_ascii_lowercase().strip_suffix(akhiran) {
            isi = isi[..rest.len()].trim().to_string();
            break;
        }
    }
    if isi.is_empty() {
        None
    } else {
        Some((path, isi))
    }
}

/// Slot combo tombol: "tekan enter", "pencet ctrl c",
/// "tekan tombol escape".
pub(crate) fn slot_combo(teks: &str) -> Option<String> {
    // Normalisasi memisah "+" jadi token sendiri ("alt+f4" ->
    // alt, +, f4); "+" bukan tombol dan tidak boleh jadi kunci
    // combo ("tekan alt++").
    let tokens: Vec<String> = token(teks).into_iter().filter(|t| t != "+").collect();
    let tombol = [
        "enter",
        "escape",
        "esc",
        "tab",
        "space",
        "spasi",
        "backspace",
        "delete",
        "home",
        "end",
        "up",
        "down",
        "left",
        "right",
        "atas",
        "bawah",
        "kiri",
        "kanan",
    ];
    // Modifier + huruf: ctrl c / control v / alt tab / shift enter.
    for pair in tokens.windows(2) {
        let modifier = match pair[0].as_str() {
            "ctrl" | "control" => Some("ctrl"),
            "alt" => Some("alt"),
            "shift" => Some("shift"),
            "win" | "windows" | "super" => Some("win"),
            _ => None,
        };
        if let Some(m) = modifier {
            let key = pair[1].as_str();
            let tombol_f = key.len() >= 2
                && key.starts_with('f')
                && key[1..].chars().all(|c| c.is_ascii_digit());
            if (key.len() == 1 && key.chars().all(|c| c.is_ascii_alphanumeric()))
                || tombol.contains(&key)
                || tombol_f
            {
                let key = match key {
                    "spasi" => "space",
                    "esc" => "escape",
                    "atas" => "up",
                    "bawah" => "down",
                    "kiri" => "left",
                    "kanan" => "right",
                    other => other,
                };
                return Some(format!("{m}+{key}"));
            }
        }
    }
    for t in &tokens {
        if tombol.contains(&t.as_str()) {
            let key = match t.as_str() {
                "spasi" => "space",
                "esc" => "escape",
                "atas" => "up",
                "bawah" => "down",
                "kiri" => "left",
                "kanan" => "right",
                other => other,
            };
            return Some(key.to_string());
        }
        if t.len() >= 2 && t.starts_with('f') && t[1..].chars().all(|c| c.is_ascii_digit()) {
            return Some(t.clone());
        }
    }
    None
}

/// Bank contoh: (frasa contoh, templat langkah). Slot {app}
/// diisi aplikasi yang disebut; contoh tanpa slot adalah
/// langkah utuh. Ini data latih awal otak lokal; distilasi
/// guru menambah contoh hidup di learn/semantic.
pub const BANK_CONTOH: &[(&str, &str)] = &[
    ("bukain aplikasinya dong", "buka {app}"),
    ("aplikasinya dibuka ya", "buka {app}"),
    ("aku mau pakai aplikasinya", "buka {app}"),
    ("tolong nyalain aplikasinya", "buka {app}"),
    ("aplikasinya ditutup aja", "tutup {app}"),
    ("keluar dari aplikasinya", "tutup {app}"),
    ("matikan aplikasinya", "tutup {app}"),
    ("pindah ke aplikasinya", "fokus {app}"),
    ("suaranya kekencangan", "kecilkan volume"),
    ("suaranya terlalu keras", "kecilkan volume"),
    ("volumenya kegedean", "kecilkan volume"),
    ("suaranya kekecilan", "besarkan volume"),
    ("suaranya kurang keras", "besarkan volume"),
    ("volumenya kurang gede", "besarkan volume"),
    ("suaranya dimatikan dulu", "matikan suara"),
    ("diamkan suaranya", "matikan suara"),
    ("layarnya kesilauan", "atur kecerahan layar ke 30 persen"),
    ("layarnya kegelapan", "atur kecerahan layar ke 80 persen"),
    (
        "layarnya kurang terang",
        "atur kecerahan layar ke 80 persen",
    ),
    (
        "layarnya terlalu terang",
        "atur kecerahan layar ke 30 persen",
    ),
    ("sekarang pukul berapa", "jam berapa sekarang"),
    ("ini jam berapa sih", "jam berapa sekarang"),
    ("hari ini hari apa ya", "hari apa ini"),
    ("tanggal berapa hari ini", "hari ini tanggal berapa"),
    ("baterainya sisa berapa", "cek baterai"),
    ("daya baterainya tinggal berapa", "cek baterai"),
    ("kondisi laptopnya gimana", "cek status"),
    ("keadaan komputernya bagaimana", "cek status"),
    ("jendela apa saja yang terbuka", "daftar jendela"),
    ("lihat jendela yang kebuka", "daftar jendela"),
    ("perintah apa saja yang bisa", "daftar perintah"),
    ("kamu bisa apa saja", "daftar perintah"),
    ("file apa saja yang ada", "daftar file"),
    ("lihat isi foldernya", "daftar file"),
    ("tab sebelahnya dong", "pindah tab berikutnya"),
    ("geser ke tab berikutnya", "pindah tab berikutnya"),
    ("balik ke tab sebelumnya", "pindah tab sebelumnya"),
    ("tabnya ditutup aja", "tutup tab"),
    ("lagunya diganti dong", "lagu berikutnya"),
    ("ganti lagu berikutnya", "lagu berikutnya"),
    ("musiknya dijeda dulu", "jeda musik"),
    ("lagunya diputar lagi", "putar musik"),
    ("ambil gambar layarnya", "screenshot"),
    ("fotoin layarnya dong", "screenshot"),
    ("laptopnya dikunci dulu", "kunci layar"),
    ("kuncikan layarnya", "kunci layar"),
    ("scroll ke bawah dong", "gulir bawah"),
    ("gulir ke atas dikit", "gulir atas"),
    ("catatan terakhirku apa", "baca catatan terakhir"),
    ("lihat catatan yang terakhir", "baca catatan terakhir"),
    ("pengingatku apa saja", "daftar pengingat"),
    ("lihat daftar pengingat", "daftar pengingat"),
    ("ringkasan pagi ini dong", "briefing pagi"),
    ("briefingnya mana", "briefing pagi"),
    ("jangan diganggu dulu ya", "aktifkan jangan ganggu 30 menit"),
    ("mode jangan ganggunya dimatikan", "matikan jangan ganggu"),
    ("privasi dinyalakan ya", "mode privasi nyala"),
    ("privasi dimatikan saja", "mode privasi mati"),
    ("tema gelapnya dinyalakan", "aktifkan mode gelap"),
    ("temanya dibuat terang", "matikan mode gelap"),
    // Antitesis arah: bentuk pasif dan keluhan berlawanan arah
    // kata sifatnya, supaya naik/turun dan nyala/mati tidak
    // tertukar oleh kemiripan semantik.
    ("volumenya diturunkan saja", "kecilkan volume"),
    ("volumenya dinaikkan saja", "besarkan volume"),
    ("suaranya dipelankan", "kecilkan volume"),
    ("suaranya dikeraskan", "besarkan volume"),
    ("audionya terlalu bising", "kecilkan volume"),
    ("audionya kurang terdengar", "besarkan volume"),
    ("layarnya diredupkan", "atur kecerahan layar ke 30 persen"),
    ("layarnya dicerahkan", "atur kecerahan layar ke 80 persen"),
    ("cahayanya diturunkan", "atur kecerahan layar ke 30 persen"),
    ("cahayanya dinaikkan", "atur kecerahan layar ke 80 persen"),
    ("lagu yang sebelumnya", "lagu sebelumnya"),
    ("putar track sebelumnya", "lagu sebelumnya"),
    ("balik ke lagu tadi", "lagu sebelumnya"),
    ("naik ke atas halaman", "gulir atas"),
    ("turun ke bawah halaman", "gulir bawah"),
    ("privasi dihidupkan", "mode privasi nyala"),
    ("privasi dinonaktifkan", "mode privasi mati"),
    ("tab yang sebelumnya", "pindah tab sebelumnya"),
    ("tab yang berikutnya", "pindah tab berikutnya"),
    ("aplikasinya difokuskan", "fokus {app}"),
    ("aplikasinya diakhiri saja", "tutup {app}"),
    ("aplikasinya dijalankan", "buka {app}"),
];

/// Nearest-neighbor semantik atas bank contoh.
fn tafsir_bank_contoh(teks: &str, tokens: &[String], app: Option<&str>) -> Option<TafsirPola> {
    let vektor = crate::semantic::hash_vector(&tokens.join(" "));
    let mut peringkat: Vec<(f64, &str, &str)> = BANK_CONTOH
        .iter()
        .map(|(contoh, templat)| {
            let contoh_token = token_kanonik(contoh);
            let jaccard = kemiripan_token(tokens, &contoh_token);
            let cosine = crate::semantic::cosine(
                &vektor,
                &crate::semantic::hash_vector(&contoh_token.join(" ")),
            );
            let embedding =
                crate::bahasa::kemiripan_embedding(&tokens.join(" "), &contoh_token.join(" "));
            (
                jaccard * 0.5 + cosine.max(0.0) * 0.25 + embedding.max(0.0) * 0.25,
                *contoh,
                *templat,
            )
        })
        .collect();
    peringkat.sort_by(|a, b| b.0.partial_cmp(&a.0).unwrap_or(std::cmp::Ordering::Equal));
    let (skor, _contoh, templat) = peringkat.first().copied()?;
    if skor < 0.65 {
        return None;
    }
    if let Some((kedua, _, templat2)) = peringkat.get(1) {
        if skor - kedua < 0.05 && templat2 != &templat {
            return None;
        }
    }
    let langkah = if templat.contains("{app}") {
        let nama = app?;
        templat.replace("{app}", nama)
    } else {
        templat.to_string()
    };
    let _ = teks;
    satu(langkah, (skor * 100.0).round() as u8, "bank_contoh")
}

/// Bentuk perintah terdekat untuk jawaban jujur saat lokal
/// buntu: contoh katalog yang paling mirip maksudnya.
pub fn bentuk_terdekat(teks: &str) -> Vec<String> {
    let tokens = token_kanonik(teks);
    let mut peringkat: Vec<(f64, &str)> = BANK_CONTOH
        .iter()
        .map(|(contoh, _)| (kemiripan_token(&tokens, &token_kanonik(contoh)), *contoh))
        .filter(|(s, _)| *s > 0.0)
        .collect();
    peringkat.sort_by(|a, b| b.0.partial_cmp(&a.0).unwrap_or(std::cmp::Ordering::Equal));
    peringkat
        .into_iter()
        .take(3)
        .map(|(_, contoh)| contoh.to_string())
        .collect()
}
