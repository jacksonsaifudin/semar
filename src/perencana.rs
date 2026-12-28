//! Perencana multi-langkah otak lokal SEMAR.
//!
//! Tujuan majemuk Bos ("buka chrome lalu kecilkan volume
//! sekalian screenshot") dipecah menjadi sub-tujuan berurutan,
//! tiap sub-tujuan ditafsir penafsir lokal yang sama, dan
//! rencana hasilnya membawa harapan verifikasi per langkah.
//! Eksekusi berjalan langkah demi langkah: tiap langkah
//! diverifikasi mesin dari keadaan yang dibaca ulang, dan
//! kegagalan satu langkah menghentikan rencana di situ juga
//! dengan laporan jujur langkah mana yang gagal dan langkah
//! sebelumnya yang sudah jalan (tidak digulung otomatis,
//! tidak diklaim selesai). Tanpa BLOCK/izin baru: perencana
//! hanya menyusun urutan dan berhenti saat verifikasi gagal,
//! persis seperti perintah majemuk yang sudah ada.

/// Satu langkah rencana + harapan verifikasinya.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LangkahRencana {
    pub perintah: String,
    pub verifikasi: String,
}

/// Rencana berurutan siap eksekusi mesin.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Rencana {
    pub langkah: Vec<LangkahRencana>,
}

/// Hasil menjalankan rencana langkah demi langkah.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct HasilRencana {
    /// Pesan langkah yang selesai terverifikasi, berurutan.
    pub selesai: Vec<String>,
    /// (indeks langkah gagal mulai 0, pesan kegagalan).
    pub gagal: Option<(usize, String)>,
}

impl HasilRencana {
    /// Ringkasan jujur: berhenti di langkah gagal, langkah
    /// sebelumnya yang sudah jalan disebut apa adanya.
    pub fn ringkasan_gagal(&self, total_langkah: usize) -> Option<String> {
        let (indeks, pesan) = self.gagal.as_ref()?;
        Some(format!(
            "Berhenti di langkah {}/{}: {} Langkah sebelumnya yang sudah jalan tidak digulung otomatis.",
            indeks + 1,
            total_langkah,
            pesan
        ))
    }
}

/// Pemisah sub-tujuan berurutan dalam bahasa Bos.
const PEMISAH: &[&str] = &[
    " setelah itu ",
    " habis itu ",
    " kemudian ",
    " lalu ",
    " terus ",
    " sekalian ",
    " dan juga ",
    " dan ",
    ", ",
];

/// Apakah teks memuat pemisah urutan eksplisit (bukan koma).
pub fn ada_pemisah_urutan(lower: &str) -> bool {
    PEMISAH[..PEMISAH.len() - 1]
        .iter()
        .any(|p| lower.contains(p))
}

/// Pecah tujuan majemuk menjadi segmen sub-tujuan. Segmen
/// kosong dibuang; satu segmen berarti bukan majemuk.
pub fn pecah_tujuan(teks: &str) -> Vec<String> {
    let lower = teks.to_ascii_lowercase();
    if !PEMISAH.iter().any(|p| lower.contains(p)) {
        return vec![teks.trim().to_string()];
    }
    let mut segmen: Vec<String> = vec![teks.to_string()];
    for pemisah in PEMISAH {
        let mut baru = Vec::new();
        for s in segmen {
            let ls = s.to_ascii_lowercase();
            let mut mulai = 0usize;
            loop {
                match ls[mulai..].find(pemisah) {
                    Some(pos) => {
                        baru.push(s[mulai..mulai + pos].trim().to_string());
                        mulai += pos + pemisah.len();
                    }
                    None => {
                        baru.push(s[mulai..].trim().to_string());
                        break;
                    }
                }
            }
        }
        segmen = baru;
    }
    segmen.into_iter().filter(|s| !s.is_empty()).collect()
}

/// Harapan verifikasi satu langkah kanonik: keadaan apa yang
/// harus terbaca ulang sesudah langkah itu jalan.
pub fn verifikasi_untuk(langkah: &str) -> String {
    let lower = langkah.trim().to_ascii_lowercase();
    let mut kata = lower.split_whitespace();
    let pertama = kata.next().unwrap_or_default();
    let sisa = kata.collect::<Vec<_>>().join(" ");
    match pertama {
        "buka" if !sisa.starts_with("folder") && !sisa.starts_with("http") => {
            format!("aplikasi {sisa} terbuka atau berfokus")
        }
        "tutup" if sisa != "tab" => format!("aplikasi {sisa} tidak lagi terbuka"),
        "fokus" => format!("jendela {sisa} berfokus"),
        "atur" if lower.contains("volume") => {
            "volume terbaca ulang sesuai persen yang diminta".to_string()
        }
        "atur" if lower.contains("kecerahan") => {
            "kecerahan terbaca ulang sesuai persen yang diminta".to_string()
        }
        "kecilkan" | "besarkan" if lower.contains("volume") => {
            "volume terbaca ulang berubah ke arah yang diminta".to_string()
        }
        "matikan" if lower.contains("suara") => "suara terbaca bisu".to_string(),
        "nyalakan" if lower.contains("suara") => "suara terbaca menyala".to_string(),
        "screenshot" => "berkas tangkapan layar ada dan tidak kosong".to_string(),
        "catat" => "catatan tersimpan dan bisa dibaca kembali".to_string(),
        "ingatkan" | "timer" | "alarm" => "pengingat terjadwal pada waktunya".to_string(),
        "hapus" => "berkas tujuan tidak ada lagi".to_string(),
        "ganti" if lower.contains("nama") => {
            "berkas nama baru ada dan nama lama tidak ada".to_string()
        }
        "buat" if lower.contains("file") => "berkas baru ada dengan isi yang diminta".to_string(),
        "mode" if lower.contains("privasi") => {
            "sakelar privasi terbaca sesuai yang diminta".to_string()
        }
        "aktifkan" | "matikan" if lower.contains("jangan ganggu") => {
            "status jangan ganggu terbaca sesuai yang diminta".to_string()
        }
        "kunci" => "layar terkunci".to_string(),
        "cari" => "hasil pencarian terbaca dari sumbernya".to_string(),
        _ => "keadaan sesudah langkah dibaca ulang mesin".to_string(),
    }
}

/// Susun rencana dari langkah kanonik (maks 8 langkah, sama
/// seperti batas rencana mesin).
pub fn susun_rencana(langkah: &[String]) -> Option<Rencana> {
    if langkah.is_empty() || langkah.len() > 8 {
        return None;
    }
    Some(Rencana {
        langkah: langkah
            .iter()
            .map(|perintah| LangkahRencana {
                perintah: perintah.clone(),
                verifikasi: verifikasi_untuk(perintah),
            })
            .collect(),
    })
}

/// Jalankan rencana langkah demi langkah lewat eksekutor
/// mesin. Eksekutor mengembalikan Ok(pesan) hanya bila
/// langkah itu terverifikasi; Err menghentikan rencana di
/// langkah itu, langkah sesudahnya tidak dijalankan.
pub fn jalankan_rencana<F>(rencana: &Rencana, mut eksekutor: F) -> HasilRencana
where
    F: FnMut(&LangkahRencana) -> Result<String, String>,
{
    let mut selesai = Vec::new();
    for (indeks, langkah) in rencana.langkah.iter().enumerate() {
        match eksekutor(langkah) {
            Ok(pesan) => selesai.push(pesan),
            Err(pesan) => {
                return HasilRencana {
                    selesai,
                    gagal: Some((indeks, pesan)),
                };
            }
        }
    }
    HasilRencana {
        selesai,
        gagal: None,
    }
}
