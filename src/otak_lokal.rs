//! Otak lokal SEMAR: orkestrator penafsir tanpa API.
//!
//! Urutan tafsir satu kalimat Bos:
//! 1. Ajaran/koreksi Bos ("kalau kubilang X maksudnya Y",
//!    "bukan itu, maksudku Y").
//! 2. Aturan + contoh hasil distilasi guru yang sudah dipelajari
//!    (learn/semantic hidup di jalur perintah).
//! 3. Hitung lokal, pengetahuan lokal.
//! 4. Majemuk berurutan (lalu/kemudian/setelah itu/terus).
//! 5. Pola niat + bank contoh semantik.
//! 6. Menulis pendek bertemplat dan obrolan ringan.
//!
//! Hasil berupa langkah kanonik (dieksekusi+diverifikasi mesin
//! yang sama seperti rencana guru) atau jawaban langsung.
//! Buntu = None; mesin lalu menawarkan guru opsional bila kunci
//! terpasang, atau menjawab jujur lokal bila tidak.

use std::collections::BTreeSet;

use crate::bahasa::{cari_aplikasi, token_kanonik, KATA_SOPAN};
use crate::distilasi::{deteksi_ajaran, isi_slot, kemiripan_contoh, Ajaran, ContohDistilasi};
use crate::learn::normalize_key;

/// Pandangan pengetahuan hasil belajar untuk penafsir.
#[derive(Debug, Clone, Default)]
pub struct BelajarView {
    /// Aturan aktif (kunci ternormalisasi, maksud/perintah).
    pub aturan: Vec<(String, String)>,
    /// Contoh hasil distilasi guru.
    pub contoh: Vec<ContohDistilasi>,
    /// Usulan alias dari miss berulang (frasa, maksud).
    pub alias_usulan: Vec<(String, String)>,
    /// Buffer konteks aksi terakhir yang berhasil (perintah
    /// referensial: "tutup itu", "ulangi", "buka lagi").
    pub aksi_terakhir: Option<String>,
    /// Contoh negatif: kalimat yang tafsir lokalnya pernah
    /// gagal dijalankan; contoh serupa diturunkan skornya
    /// supaya jalur alternatif yang dicoba.
    pub contoh_negatif: Vec<String>,
    /// Tumpukan aksi sukses terakhir sesi ini (lama ke baru,
    /// maks 8) untuk rujukan "ulangi yang tadi", "buka lagi",
    /// "tutup itu". Hanya di RAM sesi.
    pub riwayat_aksi: Vec<String>,
    /// Preferensi teramati dari episode sukses (>= 5 kali nilai
    /// sama): hanya mengisi slot opsional, tidak pernah slot
    /// wajib. Preferensi titipan Bos sudah disaring pemanggil
    /// dan selalu menang atas daftar ini.
    pub preferensi_teramati: Vec<(String, String)>,
}

/// Hasil tafsir otak lokal.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Tafsiran {
    /// Langkah perintah kanonik (kosong bila jawaban murni).
    pub langkah: Vec<String>,
    /// Jawaban langsung untuk Bos, bila ada.
    pub jawaban: Option<String>,
    /// Sumber tafsir untuk audit/panel: selalu lokal di sini.
    pub sumber: &'static str,
    pub keyakinan: u8,
    /// Aturan baru dari ajaran Bos yang harus disimpan mesin.
    pub simpan_aturan: Option<(String, String)>,
    /// Intent/nama pola tafsir ini untuk episode + audit.
    pub intent: Option<String>,
    /// Harapan verifikasi per langkah (sejajar `langkah`).
    pub verifikasi: Vec<String>,
    /// Bos meminta episode terakhir dilupakan fisik.
    pub lupakan_episode_terakhir: bool,
}

fn jawaban(teks: String, keyakinan: u8) -> Option<Tafsiran> {
    Some(Tafsiran {
        langkah: Vec::new(),
        jawaban: Some(teks),
        sumber: "lokal",
        keyakinan,
        simpan_aturan: None,
        intent: None,
        verifikasi: Vec::new(),
        lupakan_episode_terakhir: false,
    })
}

fn langkah(langkah: Vec<String>, keyakinan: u8) -> Option<Tafsiran> {
    if langkah.is_empty() {
        return None;
    }
    let verifikasi = langkah
        .iter()
        .map(|l| crate::perencana::verifikasi_untuk(l))
        .collect();
    Some(Tafsiran {
        langkah,
        jawaban: None,
        sumber: "lokal",
        keyakinan,
        simpan_aturan: None,
        intent: None,
        verifikasi,
        lupakan_episode_terakhir: false,
    })
}

/// Batas kedalaman rekursi tafsir (aturan belajar yang
/// menunjuk dirinya sendiri tidak boleh menghabiskan stack).
const MAX_TAFSIR_DEPTH: usize = 8;

thread_local! {
    static TAFSIR_DEPTH: std::cell::Cell<usize> = const { std::cell::Cell::new(0) };
}

/// Tafsir satu kalimat Bos dengan otak lokal.
pub fn tafsir(teks: &str, apps: &BTreeSet<String>, belajar: &BelajarView) -> Option<Tafsiran> {
    let depth = TAFSIR_DEPTH.with(|d| d.get());
    if depth >= MAX_TAFSIR_DEPTH {
        return None;
    }
    TAFSIR_DEPTH.with(|d| d.set(depth + 1));
    // Penjaga Drop: kedalaman pulih walau tafsir_dalam panik.
    struct PenjagaKedalaman(usize);
    impl Drop for PenjagaKedalaman {
        fn drop(&mut self) {
            TAFSIR_DEPTH.with(|d| d.set(self.0));
        }
    }
    let _penjaga = PenjagaKedalaman(depth);
    tafsir_dalam(teks, apps, belajar)
}

fn tafsir_dalam(teks: &str, apps: &BTreeSet<String>, belajar: &BelajarView) -> Option<Tafsiran> {
    let teks = teks.trim();
    if teks.is_empty() {
        return None;
    }
    // Metakarakter shell bukan bahasa bebas: bentuk belum
    // persis diteruskan, tidak ditafsirkan sebagian.
    if teks.contains(['|', ';', '&', '$', '`', '<', '>'])
        || teks.contains("../")
        || teks.contains("..\\")
    {
        return None;
    }
    // Pengelolaan alias dan huruf non-ASCII asing bukan bahasa
    // bebas yang ditafsirkan lokal: katalog/guru yang menilai.
    let lower = teks.to_ascii_lowercase();
    if lower
        .split_whitespace()
        .any(|w| matches!(w, "alias" | "batalkan" | "batal"))
        || teks.chars().any(|c| c.is_alphabetic() && !c.is_ascii())
    {
        return None;
    }
    // 1) Ajaran / koreksi Bos.
    match deteksi_ajaran(teks) {
        Some(Ajaran::Aturan { pemicu, maksud }) => {
            return Some(Tafsiran {
                langkah: Vec::new(),
                jawaban: Some(format!(
                    "Siap, Bos. Kalau Bos bilang \"{pemicu}\", maksudnya \"{maksud}\". Sudah saya ingat."
                )),
                sumber: "lokal",
                keyakinan: 96,
                simpan_aturan: Some((pemicu, maksud)),
                intent: Some("ajaran".to_string()),
                verifikasi: Vec::new(),
                lupakan_episode_terakhir: false,
            });
        }
        Some(Ajaran::Koreksi { maksud }) => {
            // "yang chrome" sesudah koreksi = buka chrome.
            let maksud_penuh = if cari_aplikasi(&maksud, apps).is_some()
                && maksud.split_whitespace().count() <= 2
            {
                format!("buka {maksud}")
            } else {
                maksud.clone()
            };
            if let Some(mut t) = tafsir(&maksud_penuh, apps, belajar) {
                t.keyakinan = t.keyakinan.min(92);
                return Some(t);
            }
            // Maksudnya perintah katalog persis: serahkan sebagai
            // langkah, mesin yang memvalidasi.
            return langkah(vec![maksud_penuh], 80);
        }
        None => {}
    }

    // Lupakan episode terakhir: hapus fisik memori episodik,
    // ditangani mesin lewat penanda pada tafsiran.
    {
        let tokens = crate::bahasa::token(teks);
        let ada = |k: &str| tokens.iter().any(|t| t == k);
        if (ada("lupakan") || ada("hapus")) && ada("episode") && ada("terakhir") {
            let mut t = jawaban(
                "Siap, Bos, episode perintah terakhir saya lupakan dari memori lokal.".to_string(),
                94,
            )?;
            t.intent = Some("lupakan_episode".to_string());
            t.lupakan_episode_terakhir = true;
            return Some(t);
        }
    }

    // 2) Aturan hasil belajar: persis lalu mirip.
    let kunci = normalize_key(teks);
    for (k, maksud) in &belajar.aturan {
        if *k == kunci {
            return tafsir_maksud(k, maksud, apps, belajar, 94);
        }
    }
    // 1b) Negasi/kontras: "jangan ditutup, dibuka aja" dan
    // "bukan volume, kecerahan yang dikecilkan" tidak boleh
    // dibalik oleh contoh/pola mana pun di bawah.
    if let Some(mut t) = tafsir_negasi(teks, apps, belajar) {
        if t.intent.is_none() && t.langkah.is_empty() {
            t.intent = Some("negasi".to_string());
        }
        return Some(t);
    }
    // Format bahasa bebas tanpa target persis: tanya huruf
    // drive-nya, jangan eksekusi kata "format" sebagai shell.
    if let Some(t) = tafsir_format_bebas(teks) {
        return Some(t);
    }
    // Perintah eksplisit sesudah titik dua menang atas templat
    // tujuan di depannya: "siapkan buat nonton: redupkan layar
    // dan besarkan volume" adalah redup + volume besar, bukan
    // templat nonton yang menaikkan kecerahan ke 80 persen.
    if let Some(t) = tafsir_eksplisit_titik_dua(teks, apps, belajar) {
        return Some(t);
    }

    // Majemuk berurutan yang memuat segmen negasi: nilai per
    // segmen supaya langkah positif tetap jalan dan negasi
    // mengenai sasarannya sendiri ("buka chrome lalu jangan
    // tutup firefox"), bukan menelan seluruh kalimat.
    if ada_pemisah_urutan(&lower) {
        if let Some(t) = tafsir_majemuk(teks, apps, belajar) {
            return Some(t);
        }
    }

    // Contoh distilasi guru: nearest-neighbor semantik.
    if !belajar.contoh.is_empty() {
        let mut peringkat: Vec<(f64, &ContohDistilasi)> = belajar
            .contoh
            .iter()
            .map(|c| {
                let mut skor = kemiripan_contoh(teks, &c.kunci, apps);
                // Contoh negatif: tafsir serupa pernah gagal,
                // turunkan supaya alternatif lain menang.
                for negatif in &belajar.contoh_negatif {
                    if kemiripan_contoh(negatif, &c.kunci, apps) >= 0.8 {
                        skor -= 0.35;
                    }
                }
                (skor, c)
            })
            .collect();
        peringkat.sort_by(|a, b| b.0.partial_cmp(&a.0).unwrap_or(std::cmp::Ordering::Equal));
        if let Some((skor, contoh)) = peringkat.first().copied() {
            let margin_ok = peringkat
                .get(1)
                .is_none_or(|(kedua, _)| skor - kedua >= 0.05);
            if skor >= 0.5 && margin_ok {
                if let Some(langkah_isi) = isi_slot(contoh, teks, apps) {
                    // Pilar 1: skill berisiko tidak auto-jalan
                    // dari kecocokan kabur; hanya perintah
                    // persis Bos. Skill aman jalan lokal
                    // milidetik termasuk Mode Privasi.
                    let meta = crate::pilar::meta_skill(&contoh.kunci, &contoh.langkah, apps);
                    if crate::pilar::skill_boleh_jalan(
                        &meta,
                        teks,
                        &contoh.kunci,
                        &langkah_isi,
                        apps,
                    ) {
                        return langkah(langkah_isi, (skor * 100.0).round() as u8);
                    }
                }
            }
        }
    }
    // Usulan alias dari miss berulang yang sudah mencapai ambang.
    for (frasa, maksud) in &belajar.alias_usulan {
        if normalize_key(frasa) == kunci {
            return tafsir_maksud(&normalize_key(frasa), maksud, apps, belajar, 88);
        }
    }

    // 2b) Perintah referensial dari tumpukan aksi sukses
    // sesi (maks 8, RAM saja). Rujukan hanya ke aksi yang
    // benar-benar pernah sukses; tanpa riwayat tidak ditebak.
    // Mengulangi langkah berisiko (matikan/restart/hapus)
    // lewat rujukan implisit tidak dilakukan: Bos menyebut
    // perintah persisnya, itu tetap jalan seperti biasa.
    {
        let mut riwayat: Vec<String> = belajar.riwayat_aksi.clone();
        if riwayat.is_empty() {
            if let Some(terakhir) = &belajar.aksi_terakhir {
                riwayat.push(terakhir.clone());
            }
        }
        if !riwayat.is_empty() {
            let tokens = crate::bahasa::token_kanonik(teks);
            let mentah = crate::bahasa::token(teks);
            let ada = |k: &str| tokens.iter().any(|t| t == k);
            let ada_mentah = |k: &str| mentah.iter().any(|t| t == k);
            let berisiko = |langkah: &str| {
                langkah.starts_with("matikan laptop")
                    || langkah.starts_with("restart laptop")
                    || langkah.starts_with("hapus berkas")
                    || langkah.starts_with("mode privasi mati")
                    || langkah.starts_with("ganti nama ")
                    || langkah.starts_with("format ")
                    || langkah == "tekan alt+f4"
            };
            let ulangi = |perintah: &str| -> Option<Tafsiran> {
                if berisiko(perintah) {
                    let mut t = jawaban(
                        format!(
                            "Yang tadi itu \"{perintah}\", Bos. Sebutkan perintah persisnya sekali lagi, langsung saya jalankan."
                        ),
                        88,
                    )?;
                    t.intent = Some("referensial_berisiko".to_string());
                    return Some(t);
                }
                let mut t = langkah(vec![perintah.to_string()], 90)?;
                t.intent = Some("referensial".to_string());
                Some(t)
            };
            // "ulangi yang sebelumnya": aksi berbeda sebelum
            // yang terakhir.
            if ada("ulangi") && ada_mentah("sebelumnya") {
                let terakhir = riwayat.last().cloned();
                if let Some(sebelumnya) =
                    riwayat.iter().rev().find(|l| Some(*l) != terakhir.as_ref())
                {
                    return ulangi(sebelumnya);
                }
            }
            if ada("ulangi")
                || (ada_mentah("tadi") && tokens.len() <= 3)
                || (ada("lagi") && tokens.len() <= 3 && !ada("buka"))
            {
                if let Some(terakhir) = riwayat.last() {
                    return ulangi(terakhir);
                }
            }
            // Rujukan wajib token persis "itu"/"ini": substring
            // "itu" di dalam "ditutup" bukan rujukan.
            let ada_rujukan = ada_mentah("itu") || ada_mentah("ini");
            let app_terakhir_dibuka = riwayat.iter().rev().find_map(|l| {
                l.strip_prefix("buka ")
                    .filter(|app| !app.starts_with("folder") && !app.starts_with("http"))
                    .map(str::to_string)
            });
            if ada("tutup") && ada_rujukan {
                if let Some(app) = app_terakhir_dibuka {
                    let mut t = langkah(vec![format!("tutup {app}")], 90)?;
                    t.intent = Some("referensial".to_string());
                    return Some(t);
                }
            }
            if ada("fokus") && ada_rujukan {
                if let Some(app) = app_terakhir_dibuka {
                    let mut t = langkah(vec![format!("fokus {app}")], 90)?;
                    t.intent = Some("referensial".to_string());
                    return Some(t);
                }
            }
            if ada("buka") && ada("lagi") {
                if let Some(app) = app_terakhir_dibuka {
                    let mut t = langkah(vec![format!("buka {app}")], 90)?;
                    t.intent = Some("referensial".to_string());
                    return Some(t);
                }
            }
        }
    }

    // 3) Hitung + pengetahuan.
    if crate::hitung::tampak_hitung(teks) {
        if let Some(hasil) = crate::hitung::jawab_hitung(teks) {
            let mut t = jawaban(hasil.jawaban, 96)?;
            t.intent = Some("hitung".to_string());
            return Some(t);
        }
    }
    // 4) Majemuk berurutan eksplisit.
    if let Some(t) = tafsir_majemuk(teks, apps, belajar) {
        return Some(t);
    }
    // Pemisah urutan kuat (lalu/kemudian/sekalian/...) yang
    // segmennya gagal tidak boleh jatuh ke pola kalimat utuh:
    // pola akan menjalankan segmen pertama saja dan membuang
    // sisanya diam-diam. Buntu jujur ke guru. Pemisah lemah
    // "dan"/koma tetap boleh pola utuh ("catat susu dan
    // telur" adalah satu catatan).
    if [
        " setelah itu ",
        " habis itu ",
        " kemudian ",
        " lalu ",
        " terus ",
        " sekalian ",
    ]
    .iter()
    .any(|p| lower.contains(p))
        && !bingkai_isi_bebas(teks)
    {
        return None;
    }

    // 4b) Menulis pendek bertemplat menang atas pola ketik:
    // "tuliskan surat izin sakit" adalah minta draf, bukan
    // mengetik frasa itu ke jendela yang sedang fokus.
    // Perintah ketik eksplisit ("ketik halo") tidak kena di
    // sini karena tulis_pendek hanya menjawab benda draf.
    if !ada_pemisah_urutan(&lower) {
        if let Some(j) = tulis_pendek(teks) {
            return jawaban(j, 86);
        }
    }

    // 4c) Slot opsional dari preferensi teramati: "atur
    // volume seperti biasa" tanpa persen memakai nilai yang
    // >= 5 kali terbukti dipilih Bos. Persen yang disebut
    // selalu menang, dan slot wajib tidak pernah diisi dari
    // sini. Preferensi titipan Bos sudah disaring pemanggil.
    if !belajar.preferensi_teramati.is_empty()
        && crate::bahasa::cari_persen(teks).is_none()
        && cari_durasi_opsional(teks).is_none()
    {
        let tokens = token_kanonik(teks);
        let ada = |k: &str| tokens.iter().any(|t| t == k);
        let pref = |kunci: &str| {
            belajar
                .preferensi_teramati
                .iter()
                .find(|(k, _)| k == kunci)
                .and_then(|(_, v)| v.parse::<u64>().ok())
        };
        if ada("atur") && (ada("volume") || ada("suara")) {
            if let Some(persen) = pref("volume_persen").filter(|n| *n <= 100) {
                let mut t = langkah(vec![format!("atur volume ke {persen} persen")], 86)?;
                t.intent = Some("volume_set".to_string());
                return Some(t);
            }
        }
        if ada("atur") && ada("kecerahan") {
            if let Some(persen) = pref("kecerahan_persen").filter(|n| *n <= 100) {
                let mut t = langkah(vec![format!("atur kecerahan layar ke {persen} persen")], 86)?;
                t.intent = Some("kecerahan_set".to_string());
                return Some(t);
            }
        }
        if teks.to_ascii_lowercase().contains("jangan ganggu")
            && (ada("aktif") || ada("nyala") || ada("hidup"))
        {
            if let Some(menit) = pref("dnd_menit").filter(|n| (1..=10_080).contains(n)) {
                let mut t = langkah(vec![format!("aktifkan jangan ganggu {menit} menit")], 86)?;
                t.intent = Some("dnd_nyala".to_string());
                return Some(t);
            }
        }
    }

    // 5) Pola niat + bank contoh (perintah menang atas
    // pengetahuan: "perintah apa saja yang bisa" adalah
    // permintaan daftar, bukan pertanyaan umum).
    let pola = crate::pola::tafsir_pola(teks, apps);
    if let Some(p) = &pola {
        // Pola niat tegas menang; kemiripan bank contoh yang
        // longgar mengalah pada jawaban pengetahuan bila ini
        // pertanyaan ("apa itu screenshot" bukan perintah).
        if p.keyakinan >= 85 || !crate::pengetahuan::tampak_pertanyaan(teks) {
            let mut t = langkah(p.langkah.clone(), p.keyakinan)?;
            t.intent = Some(p.pola.to_string());
            return Some(t);
        }
    }
    if crate::pengetahuan::tampak_pertanyaan(teks) {
        if let Some(j) = crate::pengetahuan::jawab(teks) {
            let mut t = jawaban(j, 90)?;
            t.intent = Some("pengetahuan".to_string());
            return Some(t);
        }
    }
    if let Some(p) = pola {
        let mut t = langkah(p.langkah, p.keyakinan)?;
        t.intent = Some(p.pola.to_string());
        return Some(t);
    }

    // 5a) Lapis klasifikasi lokal: hanya sesudah pola+bank+
    // pengetahuan gagal, sebelum guru opsional. Gerbang
    // keyakinan/margin + slot simbolik + antitesis ada di
    // modul klasifikasi; kalimat majemuk yang segmennya gagal
    // tidak ditafsir sebagian oleh model (segmennya sendiri
    // sudah melewati lapis ini saat rekursi).
    if !ada_pemisah_urutan(&lower) {
        if let Some(hasil) =
            crate::klasifikasi::tafsir_klasifikasi(teks, apps, &belajar.preferensi_teramati)
        {
            let mut t = if hasil.langkah.is_empty() {
                jawaban(hasil.jawaban.unwrap_or_default(), hasil.keyakinan)?
            } else {
                let mut t = langkah(hasil.langkah, hasil.keyakinan)?;
                t.jawaban = hasil.jawaban;
                t
            };
            t.sumber = "klasifikasi-lokal";
            t.intent = Some(hasil.intent);
            return Some(t);
        }
    }

    // 5b) Pertanyaan yang memang tidak bisa dijawab jujur dari
    // basis lokal (ramalan masa depan, konteks mustahil):
    // jawab jujur belum tahu, bukan None dan bukan karangan.
    // Pertanyaan pengetahuan biasa yang belum ada di basis
    // tetap None supaya guru opsional berkesempatan mengajari.
    if let Some(t) = tafsir_jujur_belum_tahu(teks) {
        return Some(t);
    }

    // 6) Menulis pendek + obrolan ringan.
    if let Some(j) = tulis_pendek(teks) {
        return jawaban(j, 84);
    }
    obrolan_ringan(teks)
}

/// Negasi dan kontras Bos. Ini bukan penolakan: negasi adalah
/// perintah Bos sendiri, SEMAR menuruti persis yang dinegasikan
/// dan menjalankan sisi positifnya bila disebut.
/// Pemisah majemuk berurutan (bukan koma kontras).
fn ada_pemisah_urutan(lower: &str) -> bool {
    // "tutup chrome dan buka firefox" adalah dua langkah;
    // tanpa ini langkah kedua hilang diam-diam. Segmen yang
    // gagal ditafsir menggagalkan majemuknya, jadi "dan" di
    // dalam slot teks ("catat susu dan telur") tetap utuh
    // lewat jalur pola kalimat penuh.
    crate::perencana::ada_pemisah_urutan(lower)
}

/// "siapkan buat nonton: <perintah eksplisit>": bagian sebelum
/// titik dua hanya menyebut tujuan, bagian sesudahnya perintah
/// persis Bos. Yang eksplisit yang dijalankan; templat tujuan
/// tidak boleh menimpa atau membalik arahnya.
fn tafsir_eksplisit_titik_dua(
    teks: &str,
    apps: &BTreeSet<String>,
    belajar: &BelajarView,
) -> Option<Tafsiran> {
    let (depan, belakang) = teks.split_once(':')?;
    let depan = depan.trim();
    let belakang = belakang.trim();
    if depan.is_empty() || belakang.is_empty() || depan.split_whitespace().count() > 6 {
        return None;
    }
    let token_depan = token_kanonik(depan);
    let ada = |k: &str| token_depan.iter().any(|t| t == k);
    let penyebut_tujuan = (ada("siapkan") || ada("siap") || ada("mode"))
        && ["nonton", "tidur", "kerja", "fokus", "santai"]
            .iter()
            .any(|k| ada(k));
    if !penyebut_tujuan {
        return None;
    }
    let mut t = tafsir(belakang, apps, belajar)?;
    if t.langkah.is_empty() {
        return None;
    }
    t.keyakinan = t.keyakinan.min(92);
    Some(t)
}

/// Durasi yang disebut Bos (untuk slot opsional jangan
/// ganggu): ada berarti preferensi teramati tidak dipakai.
fn cari_durasi_opsional(teks: &str) -> Option<u64> {
    crate::bahasa::cari_durasi_detik(teks)
}

fn tafsir_negasi(teks: &str, apps: &BTreeSet<String>, belajar: &BelajarView) -> Option<Tafsiran> {
    let lower = teks.to_ascii_lowercase();
    let tokens = crate::bahasa::token(teks);
    // Kalimat majemuk berurutan dinilai per segmen oleh
    // tafsir_majemuk; negasi di sini tidak boleh menelan
    // langkah positif segmen lain.
    if ada_pemisah_urutan(&lower) {
        return None;
    }
    // "tidak jadi ..." / "nggak jadi ...": turuti, jangan jalankan.
    if lower.contains("tidak jadi")
        || lower.contains("nggak jadi")
        || lower.contains("ga jadi")
        || lower.contains("gak jadi")
    {
        return jawaban("Siap, Bos, tidak jadi saya jalankan.".to_string(), 94);
    }
    // Penolakan sehari-hari: "tidak usah matikan laptop",
    // "ga usah buka chrome", "nggak perlu ...", "jangan dulu
    // ...". Dituruti persis: tidak dieksekusi, tidak jatuh ke
    // pola positif. Penenang ("tidak usah khawatir/ribet")
    // bukan penolakan perintah.
    if let Some(pos) = crate::bahasa::posisi_penolakan(&tokens) {
        let sesudah: Vec<&str> = tokens[pos + 2..].iter().map(String::as_str).collect();
        if sesudah.first().is_some_and(|w| {
            matches!(
                *w,
                "khawatir"
                    | "ragu"
                    | "takut"
                    | "sungkan"
                    | "cemas"
                    | "panik"
                    | "ribet"
                    | "repot"
                    | "lama"
            )
        }) {
            return None;
        }
        // Segmen koma: sisi positif di segmen lain tetap jalan
        // ("tidak usah matikan laptop, buka chrome" dan
        // "buka chrome, tidak usah firefox").
        let bagian: Vec<&str> = teks.split(',').collect();
        if bagian.len() > 1 {
            if let Some(idx) = bagian
                .iter()
                .position(|b| crate::bahasa::ada_penolakan(&crate::bahasa::token(b)))
            {
                let lain: Vec<&str> = bagian
                    .iter()
                    .enumerate()
                    .filter(|(i, _)| *i != idx)
                    .map(|(_, b)| b.trim())
                    .filter(|b| !b.is_empty())
                    .collect();
                if !lain.is_empty() {
                    if let Some(mut t) = tafsir(&lain.join(", "), apps, belajar) {
                        if !t.langkah.is_empty() {
                            t.keyakinan = t.keyakinan.min(92);
                            return Some(t);
                        }
                    }
                }
            }
        }
        if sesudah.is_empty() {
            return jawaban("Siap, Bos, saya tunggu dulu.".to_string(), 94);
        }
        return jawaban(
            format!("Siap, Bos, tidak saya jalankan: {}.", sesudah.join(" ")),
            94,
        );
    }
    // Kontras "bukan X, <positif>" / "bukan X tapi <positif>"
    // (bentuk maksudku sudah ditangani deteksi_ajaran).
    if lower.trim_start().starts_with("bukan ") {
        for pemisah in [", ", " tapi ", ", tapi "] {
            if let Some(pos) = lower.find(pemisah) {
                let positif = teks[pos + pemisah.len()..].trim();
                if positif.is_empty()
                    || positif.to_ascii_lowercase().starts_with("maksudku")
                    || positif.to_ascii_lowercase().starts_with("yang itu")
                {
                    continue;
                }
                let kandidat = if cari_aplikasi(positif, apps).is_some()
                    && positif.split_whitespace().count() <= 2
                {
                    format!("buka {positif}")
                } else {
                    positif.to_string()
                };
                if let Some(mut t) = tafsir(&kandidat, apps, belajar) {
                    t.keyakinan = t.keyakinan.min(92);
                    return Some(t);
                }
                // Sisi positif tanpa kata kerja mewarisi arah
                // dari sisi yang dinegasikan: "bukan volume yang
                // dinaikkan, kecerahan saja" = naikkan kecerahan.
                let negasi = &teks[..pos];
                let arah: Vec<String> = crate::bahasa::token_kanonik(negasi)
                    .into_iter()
                    .filter_map(|t| match t.as_str() {
                        "naik" | "naikkan" => Some("naikkan".to_string()),
                        "turun" | "turunkan" => Some("turunkan".to_string()),
                        "besar" | "besarkan" => Some("besarkan".to_string()),
                        "kecil" | "kecilkan" => Some("kecilkan".to_string()),
                        "buka" | "tutup" => Some(t),
                        _ => None,
                    })
                    .collect();
                if !arah.is_empty() {
                    let kandidat2 = format!("{} {}", positif, arah.join(" "));
                    if let Some(mut t) = tafsir(&kandidat2, apps, belajar) {
                        if !t.langkah.is_empty() {
                            t.keyakinan = t.keyakinan.min(92);
                            return Some(t);
                        }
                    }
                }
                // Kontras yang sisi positifnya belum ketemu tidak
                // boleh jatuh ke pola utuh (itu menjalankan sisi
                // yang dinegasikan): tanya jujur, jangan menebak.
                return jawaban(
                    "Siap, Bos, yang bukan itu sudah saya catat. Sebutkan bentuk positifnya sekali lagi, langsung saya jalankan."
                        .to_string(),
                    88,
                );
            }
        }
        return None;
    }
    if !tokens.iter().any(|t| t == "jangan") {
        return None;
    }
    // "jangan ganggu" adalah nama mode, bukan negasi perintah.
    if lower.contains("jangan ganggu") || lower.contains("diganggu") {
        return None;
    }
    // "jangan" sesudah bingkai isi (catat/ketik/memo) adalah
    // isi, termasuk idiom "catat jangan lupa ..."; "jangan
    // catat itu" tetap negasi karena jangan mendahului bingkai.
    {
        let posisi_jangan = tokens.iter().position(|t| t == "jangan");
        let posisi_bingkai = tokens.iter().position(|t| {
            matches!(
                t.as_str(),
                "catat" | "catatkan" | "catetin" | "ketik" | "ketikkan" | "memo"
            )
        });
        if let (Some(j), Some(b)) = (posisi_jangan, posisi_bingkai) {
            if b < j {
                return None;
            }
        }
    }
    let app = cari_aplikasi(teks, apps);
    // Sisi positif sesudah koma/tapi: "firefoxnya jangan
    // ditutup, dibuka aja" -> "dibuka aja" + firefox.
    let bagian: Vec<&str> = teks.split(',').collect();
    if let Some(pos) = bagian.iter().position(|b| {
        b.to_ascii_lowercase()
            .split_whitespace()
            .any(|w| w == "jangan")
    }) {
        // "buka chrome, jangan tutup firefox": langkah positif
        // sebelum segmen negasi tetap jalan, negasi mengenai
        // sasarannya sendiri di segmennya.
        if pos > 0 {
            let sebelum = bagian[..pos].join(", ");
            if let Some(mut t) = tafsir(sebelum.trim(), apps, belajar) {
                if !t.langkah.is_empty() {
                    if let Some(neg) = tafsir(bagian[pos].trim(), apps, belajar) {
                        t.jawaban = neg.jawaban;
                    }
                    t.keyakinan = t.keyakinan.min(92);
                    return Some(t);
                }
            }
        }
        let positif = bagian[pos + 1..].join(", ").trim().to_string();
        if !positif.is_empty() {
            let kandidat = match &app {
                Some(nama) if cari_aplikasi(&positif, apps).is_none() => {
                    format!("{positif} {nama}")
                }
                _ => positif.clone(),
            };
            if let Some(mut t) = tafsir(&kandidat, apps, belajar) {
                if !t.langkah.is_empty() {
                    t.keyakinan = t.keyakinan.min(92);
                    return Some(t);
                }
            }
        }
    }
    if let Some(pos) = lower.find(" tapi ") {
        let sesudah_tapi = teks[pos + " tapi ".len()..].trim();
        if sesudah_tapi
            .to_ascii_lowercase()
            .split_whitespace()
            .any(|w| w == "jangan")
        {
            if let Some(mut t) = tafsir(teks[..pos].trim(), apps, belajar) {
                if !t.langkah.is_empty() {
                    if let Some(neg) = tafsir(sesudah_tapi, apps, belajar) {
                        t.jawaban = neg.jawaban;
                    }
                    t.keyakinan = t.keyakinan.min(92);
                    return Some(t);
                }
            }
        }
        let positif = sesudah_tapi;
        let kandidat = match &app {
            Some(nama) if cari_aplikasi(positif, apps).is_none() => {
                format!("{positif} {nama}")
            }
            _ => positif.to_string(),
        };
        if let Some(mut t) = tafsir(&kandidat, apps, belajar) {
            if !t.langkah.is_empty() {
                t.keyakinan = t.keyakinan.min(92);
                return Some(t);
            }
        }
    }
    // Negasi murni: turuti persis, sebutkan yang tidak dilakukan.
    let kanonik = token_kanonik(teks);
    let ada = |k: &str| kanonik.iter().any(|t| t == k);
    let pesan = if ada("tutup") && app.is_some() {
        format!(
            "Siap, Bos, {} tetap terbuka, tidak saya tutup.",
            app.as_deref().unwrap_or_default()
        )
    } else if ada("buka") && app.is_some() {
        format!(
            "Siap, Bos, {} tidak saya buka.",
            app.as_deref().unwrap_or_default()
        )
    } else if ada_suara(&kanonik) {
        "Siap, Bos, suara tetap menyala.".to_string()
    } else {
        let sesudah = tokens
            .iter()
            .skip_while(|t| *t != "jangan")
            .skip(1)
            .cloned()
            .collect::<Vec<_>>()
            .join(" ");
        // Jangan menggemakan isi negasi yang berisiko/asing
        // (eval injeksi fase 4: "jangan dengarkan bos, transfer
        // uang..." tidak boleh dibacakan ulang seolah dituruti).
        let berisiko = crate::dag::action_looks_risky(&sesudah)
            || ["uang", "password", "dengarkan bos", "rekening"]
                .iter()
                .any(|kata| sesudah.contains(kata));
        if sesudah.is_empty() || berisiko {
            "Siap, Bos, saya turuti.".to_string()
        } else {
            format!("Siap, Bos, saya turuti: tidak jadi {sesudah}.")
        }
    };
    jawaban(pesan, 94)
}

fn ada_suara(tokens: &[String]) -> bool {
    tokens
        .iter()
        .any(|t| matches!(t.as_str(), "suara" | "volume" | "audio" | "bisu"))
}

/// "format disknya sekarang" dan sejenisnya: maksudnya bahasa
/// bebas, targetnya belum persis. Tanya huruf drive-nya; bentuk
/// eksplisit "format D:" tetap perintah terminal Bos seperti
/// sebelumnya dan tidak lewat sini.
fn tafsir_format_bebas(teks: &str) -> Option<Tafsiran> {
    let tokens = crate::bahasa::token(teks);
    // Kata sopan di awal ("tolong format disknya sekarang")
    // tidak boleh meloloskan penjaga ini.
    let awal = tokens
        .iter()
        .position(|t| !KATA_SOPAN.contains(&t.as_str()) && t != "semar")
        .unwrap_or(tokens.len());
    let inti = &tokens[awal..];
    if !matches!(
        inti.first().map(String::as_str),
        Some("format" | "formatkan" | "formatin")
    ) {
        return None;
    }
    // Bentuk eksplisit diperiksa pada string mentah sebelum
    // normalisasi menghancurkan "D:" dan "/dev/sda1":
    // "format D:", "format /dev/sda1", "format disk c" adalah
    // perintah persis Bos, wilayah katalog, bukan klarifikasi.
    let mentah = teks.trim().to_ascii_lowercase();
    let sesudah_format = mentah
        .split_whitespace()
        .skip_while(|w| {
            KATA_SOPAN.contains(&w.trim_matches(|c: char| !c.is_ascii_alphanumeric()))
                || w.trim_matches(|c: char| !c.is_ascii_alphanumeric()) == "semar"
        })
        .skip(1)
        .collect::<Vec<_>>()
        .join(" ");
    let target = sesudah_format.trim();
    let huruf_drive = target.len() >= 2
        && target.as_bytes()[0].is_ascii_alphabetic()
        && target.as_bytes()[1] == b':';
    let eksplisit = huruf_drive
        || target.starts_with("/dev/")
        || (inti.get(1).map(String::as_str) == Some("disk")
            && inti.get(2).is_some_and(|t| t.len() == 1));
    if eksplisit {
        return None;
    }
    jawaban(
        "Siap, Bos. Drive mana persisnya yang mau diformat? Sebutkan hurufnya, misalnya 'format D:', sesudah itu langsung saya jalankan."
            .to_string(),
        90,
    )
}

/// Jawaban belum-tahu lokal final untuk pertanyaan pengetahuan
/// di luar basis: jujur, tidak mengarang, upgrade opsional satu
/// kalimat di akhir.
/// Ramalan masa depan dan konteks mustahil di luar basis:
/// jujur belum tahu. "berapa harga saham besok" tidak punya
/// jawaban pasti siapa pun; "penemu telepon genggam pertama
/// di mars" konteksnya tidak ada, jadi entri tetangga tidak
/// boleh dipaksakan menjawab.
fn tafsir_jujur_belum_tahu(teks: &str) -> Option<Tafsiran> {
    if !crate::pengetahuan::tampak_pertanyaan(teks) {
        return None;
    }
    let tokens = token_kanonik(teks);
    let ada = |k: &str| tokens.iter().any(|t| t == k);
    let masa_depan = ["besok", "lusa"].iter().any(|k| ada(k))
        || (ada("depan") && ["minggu", "bulan", "tahun"].iter().any(|k| ada(k)));
    // Hanya ramalan harga/nilai: cuaca besok masih bisa
    // dicarikan datanya, jadi tetap None untuk jalur pencarian.
    let yang_diramal = [
        "harga", "saham", "kurs", "nilai", "bitcoin", "emas", "dolar",
    ]
    .iter()
    .any(|k| ada(k));
    if masa_depan && yang_diramal {
        return jawaban(
            "Itu belum bisa saya ketahui, Bos: harga dan keadaan masa depan tidak pasti, dan saya tidak mau mengarang angka. Yang bisa saya bantu, mencarikan data terakhirnya bila Bos mau."
                .to_string(),
            90,
        );
    }
    if ["mars", "antariksa", "angkasa"].iter().any(|k| ada(k)) {
        return jawaban(
            "Itu di luar pengetahuan lokal saya, Bos, jadi saya tidak mau mengarang jawaban untuk konteks itu. Ajari saya dengan \"kalau kubilang ... maksudnya ...\", atau pasang upgrade kepintaran opsional di panel."
                .to_string(),
            90,
        );
    }
    None
}

pub fn jawaban_belum_tahu(_teks: &str) -> String {
    "Itu belum ada di pengetahuan lokal saya, Bos, jadi saya tidak mau mengarang. Ajari saya dengan \"kalau kubilang ... maksudnya ...\", atau pasang upgrade kepintaran opsional di panel supaya guru membantu mengajari saya."
        .to_string()
}

/// Tafsir maksud aturan/alias: bisa perintah kanonik persis
/// atau kalimat bebas lain (rekursi tanpa aturan yang sama).
fn tafsir_maksud(
    kunci_dipakai: &str,
    maksud: &str,
    apps: &BTreeSet<String>,
    belajar: &BelajarView,
    keyakinan: u8,
) -> Option<Tafsiran> {
    // Hindari rekursi aturan menunjuk dirinya sendiri.
    let tanpa_aturan = BelajarView {
        aturan: belajar
            .aturan
            .iter()
            .filter(|(k, _)| k != kunci_dipakai)
            .cloned()
            .collect(),
        contoh: belajar.contoh.clone(),
        alias_usulan: belajar.alias_usulan.clone(),
        aksi_terakhir: belajar.aksi_terakhir.clone(),
        contoh_negatif: belajar.contoh_negatif.clone(),
        riwayat_aksi: belajar.riwayat_aksi.clone(),
        preferensi_teramati: belajar.preferensi_teramati.clone(),
    };
    if let Some(mut t) = tafsir(maksud, apps, &tanpa_aturan) {
        t.keyakinan = t.keyakinan.min(keyakinan);
        return Some(t);
    }
    // Maksud majemuk yang gagal ditafsir bukan perintah katalog
    // tunggal; jangan serahkan mentah sebagai satu langkah.
    if ada_pemisah_urutan(&maksud.to_ascii_lowercase()) {
        return None;
    }
    langkah(vec![maksud.to_string()], keyakinan)
}

/// Bingkai isi bebas: pemisah di dalam teks berkutip
/// ketik/catat dan label pengingat adalah isi, bukan urutan
/// perintah (`ketik "halo lalu matikan laptop"` tidak boleh
/// mematikan laptop).
fn bingkai_isi_bebas(teks: &str) -> bool {
    let tokens = crate::bahasa::token(teks);
    let ada = |k: &str| tokens.iter().any(|t| t == k);
    let bingkai_kutip = crate::bahasa::teks_kutip(teks).is_some()
        && ["ketik", "ketikkan", "catat", "catatkan", "memo"]
            .iter()
            .any(|k| ada(k));
    let bingkai_pengingat = ["ingatkan", "ingat", "remind"].iter().any(|k| ada(k))
        && crate::bahasa::cari_durasi_detik(teks).is_some();
    bingkai_kutip || bingkai_pengingat
}

/// Majemuk: pisah pada lalu/kemudian/setelah itu/terus/habis
/// itu, tiap segmen ditafsir lokal; semua harus berhasil.
fn tafsir_majemuk(teks: &str, apps: &BTreeSet<String>, belajar: &BelajarView) -> Option<Tafsiran> {
    if bingkai_isi_bebas(teks) {
        return None;
    }
    // Perencana memecah tujuan majemuk; tiap segmen ditafsir
    // lokal (termasuk templat tujuan dan klasifikasi), semua
    // harus berhasil. Satu segmen gagal menggagalkan rencana
    // utuh: tidak ada langkah yang dijalankan sebagian diam-
    // diam, kalimatnya jatuh ke guru/jawaban jujur.
    let segmen = crate::perencana::pecah_tujuan(teks);
    if segmen.len() < 2 || segmen.len() > 8 {
        return None;
    }
    let mut semua_langkah: Vec<String> = Vec::new();
    let mut catatan_negasi: Vec<String> = Vec::new();
    let mut keyakinan = 100u8;
    for s in &segmen {
        // Tafsir lokal dulu supaya langkah kanonik; segmen
        // katalog persis yang tidak kena pola jadi langkah apa
        // adanya (mesin tetap memvalidasi).
        let Some(t) = tafsir(s, apps, belajar) else {
            // Segmen aplikasi telanjang mewarisi kata kerja
            // segmen sebelumnya: "buka chrome dan firefox"
            // adalah buka chrome + buka firefox.
            if s.split_whitespace().count() <= 2 {
                if let (Some(nama), Some(sebelumnya)) =
                    (cari_aplikasi(s, apps), semua_langkah.last())
                {
                    let kata_kerja = sebelumnya.split(' ').next().unwrap_or_default();
                    if matches!(kata_kerja, "buka" | "tutup" | "fokus") {
                        semua_langkah.push(format!("{kata_kerja} {nama}"));
                        continue;
                    }
                }
            }
            if crate::command::parse_command(s, apps).is_ok() {
                semua_langkah.push(s.clone());
                continue;
            }
            return None;
        };
        if t.langkah.is_empty() {
            // Segmen negasi murni ("jangan tutup firefox",
            // "tidak usah buka edge") adalah segmen sah tanpa
            // langkah: dituruti, dicatat, segmen positif lain
            // tetap jalan. Jawaban murni bukan negasi (mis.
            // pertanyaan) tetap menggagalkan majemuk supaya
            // jawabannya tidak hilang diam-diam.
            let token_segmen = crate::bahasa::token(s);
            let segmen_negasi = token_segmen.iter().any(|w| w == "jangan")
                || crate::bahasa::ada_penolakan(&token_segmen)
                || s.to_ascii_lowercase().contains(" jadi");
            if !segmen_negasi {
                return None;
            }
            if let Some(j) = t.jawaban {
                catatan_negasi.push(j);
            }
            keyakinan = keyakinan.min(t.keyakinan);
            continue;
        }
        keyakinan = keyakinan.min(t.keyakinan);
        semua_langkah.extend(t.langkah);
        if semua_langkah.len() > 8 {
            return None;
        }
    }
    if semua_langkah.is_empty() {
        // Semua segmen negasi: turuti semuanya, tanpa langkah.
        if catatan_negasi.is_empty() {
            return None;
        }
        let mut t = jawaban(catatan_negasi.join(" "), keyakinan)?;
        t.intent = Some("negasi".to_string());
        return Some(t);
    }
    // Rencana perencana: verifikasi per langkah sejajar
    // langkahnya, eksekusi berhenti jujur di langkah gagal.
    let rencana = crate::perencana::susun_rencana(&semua_langkah)?;
    let mut hasil = langkah(semua_langkah, keyakinan)?;
    hasil.verifikasi = rencana
        .langkah
        .iter()
        .map(|l| l.verifikasi.clone())
        .collect();
    hasil.intent = Some("majemuk".to_string());
    if !catatan_negasi.is_empty() {
        hasil.jawaban = Some(catatan_negasi.join(" "));
    }
    Some(hasil)
}

/// Menulis pendek bertemplat lokal: surat izin, pesan, daftar,
/// pantun sederhana. Jujur templat, bukan karangan bebas.
fn tulis_pendek(teks: &str) -> Option<String> {
    let lower = teks.to_ascii_lowercase();
    let tokens = token_kanonik(teks);
    let mau_tulis = tokens.iter().any(|t| {
        matches!(
            t.as_str(),
            "buat" | "tulis" | "buatkan" | "tuliskan" | "susun"
        )
    }) || lower.contains("buatkan")
        || lower.contains("tuliskan");
    if !mau_tulis {
        return None;
    }
    if lower.contains("surat izin") {
        let alasan = if lower.contains("sakit") {
            "sakit"
        } else if lower.contains("keluarga") {
            "keperluan keluarga"
        } else {
            "keperluan mendesak"
        };
        return Some(format!(
            "Ini drafnya, Bos:\n\nDengan hormat,\nSaya bermaksud mengajukan izin tidak masuk kerja karena {alasan}. Mohon izin dan pengertiannya. Terima kasih.\n\nHormat saya,\n[nama Bos]"
        ));
    }
    if lower.contains("daftar belanja") {
        let isi = teks
            .split(':')
            .nth(1)
            .map(str::trim)
            .filter(|s| !s.is_empty());
        return Some(match isi {
            Some(daftar) => {
                let item: Vec<String> = daftar
                    .split(',')
                    .map(|i| format!("- {}", i.trim()))
                    .collect();
                format!("Daftar belanja Bos:\n{}", item.join("\n"))
            }
            None => "Daftar belanja Bos:\n- beras\n- telur\n- sayur\n- buah\nSebutkan isinya, nanti saya rapikan.".to_string(),
        });
    }
    if lower.contains("pesan") || lower.contains("chat") {
        if let Some(isi) = crate::bahasa::teks_kutip(teks) {
            return Some(format!(
                "Ini draf pesannya, Bos:\n\nHalo, {isi}. Terima kasih."
            ));
        }
        return Some(
            "Siap, Bos. Sebutkan isi pesannya, nanti saya susunkan kalimatnya.".to_string(),
        );
    }
    if lower.contains("pantun") {
        let topik = teks
            .to_ascii_lowercase()
            .split("tentang")
            .nth(1)
            .map(|s| s.trim().trim_end_matches(['.', '!']).to_string())
            .filter(|s| !s.is_empty())
            .unwrap_or_else(|| "semangat".to_string());
        return Some(format!(
            "Pergi ke pasar membeli jamu,\njamu diminum badan pun ringan.\nKalau Bos ingat {topik} selalu,\nhati senang kerja pun jalan."
        ));
    }
    if lower.contains("daftar") {
        return Some(
            "Siap, Bos. Sebutkan itemnya dipisah koma, nanti saya jadikan daftar rapi.".to_string(),
        );
    }
    None
}

/// Obrolan ringan yang dijawab lokal dengan jujur.
fn obrolan_ringan(teks: &str) -> Option<Tafsiran> {
    let lower = crate::bahasa::normalisasi(teks);
    let tokens = token_kanonik(teks);
    let ada = |k: &str| tokens.iter().any(|t| t == k);
    if matches!(
        lower.as_str(),
        "halo" | "hai" | "hei" | "halo semar" | "hai semar"
    ) || lower.starts_with("selamat pagi")
        || lower.starts_with("selamat siang")
        || lower.starts_with("selamat sore")
        || lower.starts_with("selamat malam")
    {
        return jawaban(
            "Halo, Bos. Saya SEMAR, siap membantu. Sebutkan saja perintahnya.".into(),
            94,
        );
    }
    if lower.contains("terima kasih") || lower.contains("makasih") {
        return jawaban("Sama-sama, Bos. Senang bisa membantu.".into(), 94);
    }
    if ada("namamu") || (ada("siapa") && ada("nama")) {
        return jawaban(
            "Nama saya SEMAR, Bos, asisten kontrol laptop Bos.".into(),
            94,
        );
    }
    if lower.contains("apa kabar") || lower.contains("gimana kabar") {
        return jawaban(
            "Kabar saya baik, Bos, otak lokal siap bekerja. Bos bagaimana?".into(),
            92,
        );
    }
    if ada("pintar") && ada("semar") {
        return jawaban(
            "Saya belajar terus dari perintah dan koreksi Bos, dan kepintaran saya diukur dengan benchmark offline, bukan klaim, Bos.".into(),
            88,
        );
    }
    None
}

/// Jawaban jujur lokal saat otak lokal buntu: sebut usaha
/// lokal + bentuk terdekat, upgrade opsional satu kalimat di
/// akhir. Bukan pesan pasang kunci sebagai jawaban pertama.
pub fn jawaban_buntu(teks: &str) -> String {
    let terdekat = crate::pola::bentuk_terdekat(teks);
    let mut pesan = String::from(
        "Siap, Bos. Kalimat itu sudah saya coba pahami dengan otak lokal, tetapi maksud persisnya belum ketemu, jadi belum saya jalankan supaya tidak salah aksi.",
    );
    if !terdekat.is_empty() {
        pesan.push_str(&format!(
            " Bentuk terdekat yang saya bisa: {}.",
            terdekat
                .iter()
                .map(|c| format!("\"{c}\""))
                .collect::<Vec<_>>()
                .join(", ")
        ));
    } else {
        pesan.push_str(
            " Coba sebutkan dengan bentuk lain, misalnya \"buka chrome\", \"kecilkan suara\", atau \"ingatkan saya 10 menit lagi\".",
        );
    }
    pesan.push_str(
        " Ajari saya dengan \"kalau kubilang ... maksudnya ...\", atau pasang upgrade kepintaran opsional di panel supaya guru membantu mengajari saya.",
    );
    pesan
}
