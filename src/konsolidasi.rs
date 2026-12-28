//! Pilar konsolidasi memori idle: episode perintah termasker
//! dikonsolidasikan menjadi fakta prosedural, preferensi
//! teramati, dan graf kebiasaan, lalu dicari dengan pencarian
//! hybrid lokal nol dependensi.
//!
//! Sumbernya hanya episode perintah yang sudah termasker
//! (`learn::EpisodePerintah`): ucapan berbentuk slot, langkah
//! kanonik termasker, dan satu-satunya nilai utuh adalah slot
//! opsional daftar putih (persen volume/kecerahan, menit jangan
//! ganggu). Konsolidasi tidak pernah mengarang isi bebas:
//!
//! - **Preferensi**: nilai slot opsional yang sama pada >= 5
//!   keberhasilan terverifikasi, mendominasi >= 70% keberhasilan
//!   slot itu, tanpa koreksi Bos sesudahnya untuk intent itu.
//! - **Fakta prosedural**: pola langkah kanonik yang sama
//!   berhasil terverifikasi >= 3 kali untuk intent yang sama.
//! - **Kebiasaan**: intent yang >= 60% keberhasilannya jatuh di
//!   jam yang sama (>= 5 kali), dan tepi graf urutan
//!   intent A -> B yang terjadi >= 4 kali dengan peluang
//!   bersyarat >= 60% dalam sesi yang sama (jeda <= 30 menit).
//!
//! Koreksi Bos mereset hitungan intent itu; kegagalan/negasi
//! mengurangi keyakinan. Setiap butir punya TTL dan tanggal
//! kedaluwarsa dari dukungan terakhirnya; butir kedaluwarsa
//! dibuang saat konsolidasi/pencarian. Kunci yang sudah diisi
//! Bos sendiri (titipan memori) tidak pernah ditimpa: butir
//! turunannya dilewati dan dihitung jujur di laporan.
//!
//! Pencarian hybrid menggabungkan tiga sinyal lokal:
//! BM25 (kata persis), TF-IDF cosine (bobot istilah), dan
//! embedding hashing ringan 128 dimensi (kata + trigram huruf,
//! bertanda) untuk kemiripan bentuk/sinonim kasar, ditambah
//! perluasan sinonim Indonesia berbobot separuh. Semua
//! deterministik, tanpa jaringan/model/API key, dan rincian
//! skor tiap sinyal ikut dilaporkan supaya bisa diaudit.

use std::collections::BTreeMap;

use crate::learn::{contains_secret, EpisodePerintah, HasilEpisode};

/// Dukungan sukses minimum preferensi teramati.
pub const MIN_DUKUNGAN_PREFERENSI: u32 = 5;
/// Dominansi nilai preferensi atas keberhasilan slotnya.
pub const DOMINANSI_PREFERENSI: f64 = 0.70;
/// Dukungan sukses minimum fakta prosedural.
pub const MIN_DUKUNGAN_FAKTA: u32 = 3;
/// Dukungan sukses minimum kebiasaan jam.
pub const MIN_DUKUNGAN_KEBIASAAN: u32 = 5;
/// Porsi jam dominan untuk kebiasaan jam.
pub const PORSI_JAM_KEBIASAAN: f64 = 0.60;
/// Dukungan minimum tepi graf urutan.
pub const MIN_TEPI_GRAF: u32 = 4;
/// Peluang bersyarat minimum tepi graf urutan.
pub const PELUANG_TEPI_GRAF: f64 = 0.60;
/// Jeda maksimum dua episode masih satu sesi untuk tepi graf.
pub const JEDA_SESI_DETIK: i64 = 30 * 60;
/// Umur episode maksimum yang ikut konsolidasi (selaras TTL
/// episode perintah 90 hari).
pub const TTL_EPISODE_DETIK: i64 = 90 * 24 * 3600;
/// TTL butir preferensi sejak dukungan terakhir.
pub const TTL_PREFERENSI_DETIK: u64 = 180 * 24 * 3600;
/// TTL butir fakta prosedural sejak dukungan terakhir.
pub const TTL_FAKTA_DETIK: u64 = 90 * 24 * 3600;
/// TTL butir kebiasaan sejak dukungan terakhir.
pub const TTL_KEBIASAAN_DETIK: u64 = 60 * 24 * 3600;
/// Maksimum butir hasil satu konsolidasi.
pub const MAKS_BUTIR: usize = 64;
/// Dimensi embedding hashing ringan.
pub const DIMENSI_EMBEDDING: usize = 128;
/// Idle minimum sebelum konsolidasi oportunistik jalan.
pub const AMBANG_IDLE_MS: u64 = 5 * 60 * 1_000;
/// Episode baru minimum sebelum konsolidasi idle jalan lagi.
pub const MIN_EPISODE_BARU: usize = 3;

/// Jenis butir hasil konsolidasi.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum JenisKonsolidasi {
    Fakta,
    Preferensi,
    Kebiasaan,
}

impl JenisKonsolidasi {
    pub fn label(self) -> &'static str {
        match self {
            JenisKonsolidasi::Fakta => "fakta",
            JenisKonsolidasi::Preferensi => "preferensi",
            JenisKonsolidasi::Kebiasaan => "kebiasaan",
        }
    }

    pub fn parse(label: &str) -> Option<Self> {
        match label {
            "fakta" => Some(JenisKonsolidasi::Fakta),
            "preferensi" => Some(JenisKonsolidasi::Preferensi),
            "kebiasaan" => Some(JenisKonsolidasi::Kebiasaan),
            _ => None,
        }
    }

    pub fn ttl_detik(self) -> u64 {
        match self {
            JenisKonsolidasi::Fakta => TTL_FAKTA_DETIK,
            JenisKonsolidasi::Preferensi => TTL_PREFERENSI_DETIK,
            JenisKonsolidasi::Kebiasaan => TTL_KEBIASAAN_DETIK,
        }
    }
}

/// Satu butir pengetahuan hasil konsolidasi episodik.
#[derive(Debug, Clone, PartialEq)]
pub struct ButirKonsolidasi {
    pub jenis: JenisKonsolidasi,
    /// Kunci memori (huruf kecil, <= 64 byte, tanpa rahasia).
    pub kunci: String,
    /// Nilai ringkas (<= 512 byte, termasker).
    pub nilai: String,
    /// Keberhasilan terverifikasi yang mendukung butir ini.
    pub dukungan: u32,
    /// Id episode provenans (terbatas).
    pub episode_ids: Vec<u64>,
    pub pertama_unix: i64,
    pub terakhir_unix: i64,
    /// Keyakinan 0..=1: dukungan, dominansi, dan kesegaran.
    pub keyakinan: f64,
    pub ttl_detik: u64,
    pub kedaluwarsa_unix: i64,
}

impl ButirKonsolidasi {
    pub fn kedaluwarsa(&self, sekarang_unix: i64) -> bool {
        sekarang_unix >= self.kedaluwarsa_unix
    }

    /// Teks yang diindeks pencarian hybrid.
    pub fn teks_indeks(&self) -> String {
        format!("{} {} {}", self.jenis.label(), self.kunci, self.nilai)
    }
}

/// Satu tepi graf kebiasaan: sesudah intent `dari`, Bos sering
/// melanjutkan ke intent `ke`.
#[derive(Debug, Clone, PartialEq)]
pub struct TepiGraf {
    pub dari: String,
    pub ke: String,
    pub bobot: u32,
    /// P(ke | dari) dalam sesi yang sama.
    pub peluang: f64,
    pub terakhir_unix: i64,
}

/// Graf kebiasaan: simpul intent + tepi urutannya.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct GrafKebiasaan {
    pub simpul: Vec<String>,
    pub tepi: Vec<TepiGraf>,
}

impl GrafKebiasaan {
    /// Intent lanjutan paling mungkin sesudah `intent`.
    pub fn lanjutan(&self, intent: &str) -> Option<&TepiGraf> {
        self.tepi
            .iter()
            .filter(|t| t.dari == intent)
            .max_by(|a, b| {
                a.peluang
                    .partial_cmp(&b.peluang)
                    .unwrap_or(std::cmp::Ordering::Equal)
                    .then(a.bobot.cmp(&b.bobot))
            })
    }
}

/// Laporan satu putaran konsolidasi.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct LaporanKonsolidasi {
    pub episode_diproses: usize,
    pub episode_kedaluwarsa: usize,
    pub fakta: usize,
    pub preferensi: usize,
    pub kebiasaan: usize,
    pub tepi_graf: usize,
    /// Butir yang dilewati karena kuncinya titipan Bos sendiri.
    pub dilewati_konflik: usize,
    /// Butir yang ditolak penyaring rahasia.
    pub dilewati_rahasia: usize,
    pub butir: Vec<ButirKonsolidasi>,
    pub graf: GrafKebiasaan,
}

impl LaporanKonsolidasi {
    pub fn ringkasan(&self) -> String {
        format!(
            "Konsolidasi memori: {} episode diproses ({} kedaluwarsa), {} fakta, {} preferensi, {} kebiasaan, {} tepi graf; {} dilewati konflik titipan Bos, {} ditolak rahasia.",
            self.episode_diproses,
            self.episode_kedaluwarsa,
            self.fakta,
            self.preferensi,
            self.kebiasaan,
            self.tepi_graf,
            self.dilewati_konflik,
            self.dilewati_rahasia
        )
    }
}

fn kunci_aman(teks: &str) -> String {
    let mut kunci: String = teks
        .to_ascii_lowercase()
        .chars()
        .map(|c| {
            if c.is_alphanumeric() || c == '-' || c == '.' {
                c
            } else {
                ' '
            }
        })
        .collect();
    kunci = kunci.split_whitespace().collect::<Vec<_>>().join(" ");
    while kunci.len() > 64 {
        kunci.pop();
    }
    kunci.trim().to_string()
}

fn nilai_aman(teks: &str) -> String {
    let bersih: String = teks
        .chars()
        .filter(|c| !c.is_control())
        .collect::<String>()
        .split_whitespace()
        .collect::<Vec<_>>()
        .join(" ");
    let mut nilai = bersih;
    while nilai.len() > 512 {
        nilai.pop();
    }
    nilai.trim().to_string()
}

/// Bobot kesegaran: paruh umur 30 hari.
fn kesegaran(terakhir_unix: i64, sekarang_unix: i64) -> f64 {
    let umur_hari = (sekarang_unix.saturating_sub(terakhir_unix).max(0) as f64) / 86_400.0;
    0.5f64.powf(umur_hari / 30.0)
}

fn keyakinan(dukungan: u32, dominansi: f64, terakhir: i64, sekarang: i64, gagal: u32) -> f64 {
    let dasar = (f64::from(dukungan) / (f64::from(dukungan) + 2.0)) * dominansi;
    let penalti = f64::from(gagal) * 0.05;
    (dasar * (0.5 + 0.5 * kesegaran(terakhir, sekarang)) - penalti).clamp(0.0, 1.0)
}

/// Konsolidasikan episode perintah menjadi butir + graf.
///
/// `kunci_titipan_bos`: kunci memori yang sudah diisi Bos
/// sendiri; butir turunan berkunci sama dilewati (titipan Bos
/// selalu menang). `tz_offset_menit`: offset zona Bos untuk
/// kebiasaan jam.
pub fn konsolidasi_episode(
    episode: &[EpisodePerintah],
    kunci_titipan_bos: &[String],
    sekarang_unix: i64,
    tz_offset_menit: i32,
) -> LaporanKonsolidasi {
    let mut laporan = LaporanKonsolidasi::default();
    // Urut waktu; yang kedaluwarsa tidak ikut.
    let mut urut: Vec<&EpisodePerintah> = episode.iter().collect();
    urut.sort_by_key(|e| (e.recorded_at, e.id));
    let mut aktif: Vec<&EpisodePerintah> = Vec::new();
    for satu in urut {
        if sekarang_unix.saturating_sub(satu.recorded_at) > TTL_EPISODE_DETIK
            || satu.recorded_at > sekarang_unix.saturating_add(3600)
        {
            laporan.episode_kedaluwarsa += 1;
        } else {
            aktif.push(satu);
        }
    }
    laporan.episode_diproses = aktif.len();

    // Koreksi Bos mereset hitungan intent itu: hanya episode
    // sesudah koreksi terakhir per intent yang dihitung.
    let mut koreksi_terakhir: BTreeMap<&str, i64> = BTreeMap::new();
    for satu in &aktif {
        if satu.outcome == HasilEpisode::DikoreksiBos {
            koreksi_terakhir.insert(satu.intent.as_str(), satu.recorded_at);
        }
    }
    let sesudah_koreksi = |satu: &EpisodePerintah| {
        koreksi_terakhir
            .get(satu.intent.as_str())
            .is_none_or(|&koreksi| satu.recorded_at > koreksi)
    };
    let sukses: Vec<&EpisodePerintah> = aktif
        .iter()
        .copied()
        .filter(|e| e.outcome == HasilEpisode::SuksesTerverifikasi && sesudah_koreksi(e))
        .collect();
    // Kegagalan/negasi per intent sesudah koreksi: penalti keyakinan.
    let mut gagal_per_intent: BTreeMap<&str, u32> = BTreeMap::new();
    for satu in &aktif {
        if matches!(
            satu.outcome,
            HasilEpisode::GagalEksekusi | HasilEpisode::Negasi
        ) && sesudah_koreksi(satu)
        {
            *gagal_per_intent.entry(satu.intent.as_str()).or_insert(0) += 1;
        }
    }

    let mut butir: Vec<ButirKonsolidasi> = Vec::new();

    // --- Preferensi: nilai slot opsional dominan. ---
    // (intent, slot, nilai) -> (hitungan, ids, pertama, terakhir)
    type Agregat = (u32, Vec<u64>, i64, i64);
    let mut per_nilai: BTreeMap<(String, String, String), Agregat> = BTreeMap::new();
    let mut per_slot: BTreeMap<(String, String), u32> = BTreeMap::new();
    for satu in &sukses {
        if let Some((slot, nilai)) = &satu.slot_opsional {
            *per_slot
                .entry((satu.intent.clone(), slot.clone()))
                .or_insert(0) += 1;
            let entri = per_nilai
                .entry((satu.intent.clone(), slot.clone(), nilai.clone()))
                .or_insert((0, Vec::new(), satu.recorded_at, satu.recorded_at));
            entri.0 += 1;
            if entri.1.len() < 16 {
                entri.1.push(satu.id);
            }
            entri.2 = entri.2.min(satu.recorded_at);
            entri.3 = entri.3.max(satu.recorded_at);
        }
    }
    for ((intent, slot, nilai), (hitungan, ids, pertama, terakhir)) in per_nilai {
        let total_slot = per_slot
            .get(&(intent.clone(), slot.clone()))
            .copied()
            .unwrap_or(hitungan);
        let dominansi = f64::from(hitungan) / f64::from(total_slot.max(1));
        if hitungan < MIN_DUKUNGAN_PREFERENSI || dominansi < DOMINANSI_PREFERENSI {
            continue;
        }
        let slot_label = slot.replace('_', " ");
        butir.push(ButirKonsolidasi {
            jenis: JenisKonsolidasi::Preferensi,
            kunci: kunci_aman(&format!("preferensi {slot_label}")),
            nilai: nilai_aman(&format!(
                "{nilai} (teramati {hitungan} kali untuk {intent})"
            )),
            dukungan: hitungan,
            episode_ids: ids,
            pertama_unix: pertama,
            terakhir_unix: terakhir,
            keyakinan: keyakinan(
                hitungan,
                dominansi,
                terakhir,
                sekarang_unix,
                gagal_per_intent.get(intent.as_str()).copied().unwrap_or(0),
            ),
            ttl_detik: TTL_PREFERENSI_DETIK,
            kedaluwarsa_unix: terakhir.saturating_add(TTL_PREFERENSI_DETIK as i64),
        });
    }

    // --- Fakta prosedural: pola langkah kanonik berulang. ---
    let mut per_pola: BTreeMap<(String, String), Agregat> = BTreeMap::new();
    for satu in &sukses {
        if satu.canonical_steps.is_empty() {
            continue;
        }
        let pola = satu.canonical_steps.join(" lalu ");
        let entri = per_pola.entry((satu.intent.clone(), pola)).or_insert((
            0,
            Vec::new(),
            satu.recorded_at,
            satu.recorded_at,
        ));
        entri.0 += 1;
        if entri.1.len() < 16 {
            entri.1.push(satu.id);
        }
        entri.2 = entri.2.min(satu.recorded_at);
        entri.3 = entri.3.max(satu.recorded_at);
    }
    // Total sukses per intent untuk dominansi pola.
    let mut sukses_per_intent: BTreeMap<&str, u32> = BTreeMap::new();
    for satu in &sukses {
        *sukses_per_intent.entry(satu.intent.as_str()).or_insert(0) += 1;
    }
    for ((intent, pola), (hitungan, ids, pertama, terakhir)) in per_pola {
        if hitungan < MIN_DUKUNGAN_FAKTA {
            continue;
        }
        let total = sukses_per_intent
            .get(intent.as_str())
            .copied()
            .unwrap_or(hitungan);
        let dominansi = f64::from(hitungan) / f64::from(total.max(1));
        butir.push(ButirKonsolidasi {
            jenis: JenisKonsolidasi::Fakta,
            kunci: kunci_aman(&format!("cara {}", intent.replace('_', " "))),
            nilai: nilai_aman(&format!("{pola} (berhasil {hitungan} kali)")),
            dukungan: hitungan,
            episode_ids: ids,
            pertama_unix: pertama,
            terakhir_unix: terakhir,
            keyakinan: keyakinan(
                hitungan,
                dominansi,
                terakhir,
                sekarang_unix,
                gagal_per_intent.get(intent.as_str()).copied().unwrap_or(0),
            ),
            ttl_detik: TTL_FAKTA_DETIK,
            kedaluwarsa_unix: terakhir.saturating_add(TTL_FAKTA_DETIK as i64),
        });
    }

    // --- Kebiasaan jam + graf urutan. ---
    let mut per_intent_jam: BTreeMap<(String, u32), Agregat> = BTreeMap::new();
    for satu in &sukses {
        let lokal = satu
            .recorded_at
            .saturating_add(i64::from(tz_offset_menit) * 60);
        let jam = ((lokal.rem_euclid(86_400)) / 3600) as u32;
        let entri = per_intent_jam.entry((satu.intent.clone(), jam)).or_insert((
            0,
            Vec::new(),
            satu.recorded_at,
            satu.recorded_at,
        ));
        entri.0 += 1;
        if entri.1.len() < 16 {
            entri.1.push(satu.id);
        }
        entri.2 = entri.2.min(satu.recorded_at);
        entri.3 = entri.3.max(satu.recorded_at);
    }
    for ((intent, jam), (hitungan, ids, pertama, terakhir)) in per_intent_jam {
        let total = sukses_per_intent
            .get(intent.as_str())
            .copied()
            .unwrap_or(hitungan);
        let porsi = f64::from(hitungan) / f64::from(total.max(1));
        if hitungan < MIN_DUKUNGAN_KEBIASAAN || porsi < PORSI_JAM_KEBIASAAN {
            continue;
        }
        butir.push(ButirKonsolidasi {
            jenis: JenisKonsolidasi::Kebiasaan,
            kunci: kunci_aman(&format!("kebiasaan {}", intent.replace('_', " "))),
            nilai: nilai_aman(&format!(
                "sering sekitar jam {jam:02}.00 ({hitungan} dari {total} kali)"
            )),
            dukungan: hitungan,
            episode_ids: ids,
            pertama_unix: pertama,
            terakhir_unix: terakhir,
            keyakinan: keyakinan(hitungan, porsi, terakhir, sekarang_unix, 0),
            ttl_detik: TTL_KEBIASAAN_DETIK,
            kedaluwarsa_unix: terakhir.saturating_add(TTL_KEBIASAAN_DETIK as i64),
        });
    }

    // Graf urutan dalam sesi yang sama.
    let mut tepi_hitungan: BTreeMap<(String, String), (u32, i64)> = BTreeMap::new();
    let mut keluar_per_intent: BTreeMap<String, u32> = BTreeMap::new();
    for pasangan in sukses.windows(2) {
        let (a, b) = (pasangan[0], pasangan[1]);
        if b.recorded_at - a.recorded_at > JEDA_SESI_DETIK || a.intent == b.intent {
            continue;
        }
        *keluar_per_intent.entry(a.intent.clone()).or_insert(0) += 1;
        let entri = tepi_hitungan
            .entry((a.intent.clone(), b.intent.clone()))
            .or_insert((0, b.recorded_at));
        entri.0 += 1;
        entri.1 = entri.1.max(b.recorded_at);
    }
    let mut graf = GrafKebiasaan::default();
    for ((dari, ke), (bobot, terakhir)) in tepi_hitungan {
        let keluar = keluar_per_intent.get(&dari).copied().unwrap_or(bobot);
        let peluang = f64::from(bobot) / f64::from(keluar.max(1));
        if bobot < MIN_TEPI_GRAF || peluang < PELUANG_TEPI_GRAF {
            continue;
        }
        if sekarang_unix.saturating_sub(terakhir) > TTL_KEBIASAAN_DETIK as i64 {
            continue;
        }
        for simpul in [&dari, &ke] {
            if !graf.simpul.contains(simpul) {
                graf.simpul.push(simpul.clone());
            }
        }
        graf.tepi.push(TepiGraf {
            dari,
            ke,
            bobot,
            peluang,
            terakhir_unix: terakhir,
        });
    }
    graf.simpul.sort();
    graf.tepi.sort_by(|a, b| {
        b.bobot
            .cmp(&a.bobot)
            .then(a.dari.cmp(&b.dari))
            .then(a.ke.cmp(&b.ke))
    });
    // Tepi graf terkuat juga menjadi butir kebiasaan yang bisa
    // dicari/dilihat Bos.
    for tepi in graf.tepi.iter().take(8) {
        butir.push(ButirKonsolidasi {
            jenis: JenisKonsolidasi::Kebiasaan,
            kunci: kunci_aman(&format!("sesudah {}", tepi.dari.replace('_', " "))),
            nilai: nilai_aman(&format!(
                "sering {} ({} kali, peluang {:.0} persen)",
                tepi.ke.replace('_', " "),
                tepi.bobot,
                tepi.peluang * 100.0
            )),
            dukungan: tepi.bobot,
            episode_ids: Vec::new(),
            pertama_unix: tepi.terakhir_unix,
            terakhir_unix: tepi.terakhir_unix,
            keyakinan: keyakinan(
                tepi.bobot,
                tepi.peluang,
                tepi.terakhir_unix,
                sekarang_unix,
                0,
            ),
            ttl_detik: TTL_KEBIASAAN_DETIK,
            kedaluwarsa_unix: tepi
                .terakhir_unix
                .saturating_add(TTL_KEBIASAAN_DETIK as i64),
        });
    }

    // Saring: kedaluwarsa, rahasia, konflik titipan Bos, duplikat
    // kunci (keyakinan tertinggi menang), lalu batas jumlah.
    let titipan: Vec<String> = kunci_titipan_bos.iter().map(|k| kunci_aman(k)).collect();
    butir.retain(|satu| {
        if satu.kedaluwarsa(sekarang_unix) || satu.kunci.is_empty() || satu.nilai.is_empty() {
            return false;
        }
        if contains_secret(&satu.kunci) || contains_secret(&satu.nilai) {
            laporan.dilewati_rahasia += 1;
            return false;
        }
        if titipan.contains(&satu.kunci) {
            laporan.dilewati_konflik += 1;
            return false;
        }
        true
    });
    butir.sort_by(|a, b| {
        b.keyakinan
            .partial_cmp(&a.keyakinan)
            .unwrap_or(std::cmp::Ordering::Equal)
            .then(b.dukungan.cmp(&a.dukungan))
            .then(a.kunci.cmp(&b.kunci))
    });
    let mut kunci_terlihat: Vec<String> = Vec::new();
    butir.retain(|satu| {
        if kunci_terlihat.contains(&satu.kunci) {
            false
        } else {
            kunci_terlihat.push(satu.kunci.clone());
            true
        }
    });
    butir.truncate(MAKS_BUTIR);

    laporan.fakta = butir
        .iter()
        .filter(|b| b.jenis == JenisKonsolidasi::Fakta)
        .count();
    laporan.preferensi = butir
        .iter()
        .filter(|b| b.jenis == JenisKonsolidasi::Preferensi)
        .count();
    laporan.kebiasaan = butir
        .iter()
        .filter(|b| b.jenis == JenisKonsolidasi::Kebiasaan)
        .count();
    laporan.tepi_graf = graf.tepi.len();
    laporan.butir = butir;
    laporan.graf = graf;
    laporan
}

// ---------------------------------------------------------------------
// Pencarian hybrid BM25 + TF-IDF + embedding hashing
// ---------------------------------------------------------------------

const STOPWORDS: &[&str] = &[
    "yang", "dan", "di", "ke", "dari", "untuk", "dengan", "adalah", "ini", "itu", "pada", "ada",
    "akan", "saya", "aku", "kamu", "dia", "kami", "kita", "mereka", "juga", "sudah", "atau",
    "karena", "saat", "dalam", "oleh", "sebagai", "bisa", "lebih", "tolong", "dong", "ya", "semar",
    "bos", "the", "a", "an", "and", "or", "of", "to", "in", "is",
    "are",
    // Negasi ("tidak", "bukan", "jangan", "belum") sengaja bukan
    // stopword: membuangnya menyamakan fakta dengan kebalikannya.
];

/// Sinonim Indonesia kasar untuk perluasan kueri berbobot separuh.
const SINONIM: &[(&str, &[&str])] = &[
    ("volume", &["suara", "bunyi"]),
    ("suara", &["volume", "bunyi"]),
    ("kecerahan", &["terang", "brightness", "layar"]),
    ("terang", &["kecerahan", "brightness"]),
    ("buka", &["jalankan", "nyalakan", "open"]),
    ("jalankan", &["buka", "open"]),
    ("tutup", &["matikan", "close"]),
    ("matikan", &["tutup", "shutdown"]),
    ("berkas", &["file", "dokumen"]),
    ("file", &["berkas", "dokumen"]),
    ("catatan", &["note", "memo"]),
    ("pengingat", &["timer", "alarm", "reminder"]),
    ("timer", &["pengingat", "alarm"]),
    ("browser", &["chrome", "internet", "web"]),
    ("chrome", &["browser"]),
    ("tab", &["jendela"]),
    ("jendela", &["tab", "window"]),
    ("jam", &["waktu", "pukul"]),
    ("kebiasaan", &["sering", "biasanya", "rutin"]),
    ("sering", &["kebiasaan", "biasanya"]),
    ("preferensi", &["kesukaan", "suka", "favorit"]),
    ("suka", &["preferensi", "kesukaan"]),
];

/// Tokenisasi + stemming ringan Indonesia: huruf kecil,
/// alfanumerik, stopword dibuang, akhiran -nya/-lah/-kah/-kan
/// dibuang bila batang tersisa cukup panjang. Negasi dipertahankan.
pub fn tokenisasi(teks: &str) -> Vec<String> {
    let mut out: Vec<String> = Vec::new();
    let mut kini = String::new();
    let dorong = |token: &mut String, out: &mut Vec<String>| {
        if token.is_empty() {
            return;
        }
        let mut batang = token.as_str();
        for akhiran in ["nya", "lah", "kah", "kan"] {
            if let Some(sisa) = batang.strip_suffix(akhiran) {
                if sisa.chars().count() >= 4 {
                    batang = sisa;
                }
                break;
            }
        }
        if !STOPWORDS.contains(&batang) {
            out.push(batang.to_string());
        }
        token.clear();
    };
    for c in teks.chars() {
        if c.is_alphanumeric() {
            kini.extend(c.to_lowercase());
        } else {
            dorong(&mut kini, &mut out);
        }
    }
    dorong(&mut kini, &mut out);
    out
}

fn hash_token(token: &str) -> u64 {
    // FNV-1a 64: deterministik, tanpa dependensi.
    let mut hash: u64 = 0xcbf2_9ce4_8422_2325;
    for byte in token.bytes() {
        hash ^= u64::from(byte);
        hash = hash.wrapping_mul(0x0000_0100_0000_01b3);
    }
    hash
}

/// Embedding hashing ringan: kata (bobot 1) + trigram huruf
/// (bobot 0,5) dipetakan bertanda ke 128 dimensi, lalu
/// dinormalisasi L2. Kemiripan bentuk kata (salah ketik ringan,
/// imbuhan) ikut tertangkap tanpa model apa pun.
pub fn embedding_ringan(teks: &str) -> Vec<f64> {
    let mut vektor = vec![0.0f64; DIMENSI_EMBEDDING];
    for token in tokenisasi(teks) {
        let hash = hash_token(&token);
        let indeks = (hash % DIMENSI_EMBEDDING as u64) as usize;
        let tanda = if (hash >> 63) == 0 { 1.0 } else { -1.0 };
        vektor[indeks] += tanda;
        let huruf: Vec<char> = token.chars().collect();
        if huruf.len() >= 3 {
            for jendela in huruf.windows(3) {
                let trigram: String = jendela.iter().collect();
                let hash = hash_token(&format!("#{trigram}"));
                let indeks = (hash % DIMENSI_EMBEDDING as u64) as usize;
                let tanda = if (hash >> 63) == 0 { 0.5 } else { -0.5 };
                vektor[indeks] += tanda;
            }
        }
    }
    let norma = vektor.iter().map(|v| v * v).sum::<f64>().sqrt();
    if norma > 0.0 {
        for nilai in &mut vektor {
            *nilai /= norma;
        }
    }
    vektor
}

fn cosine(a: &[f64], b: &[f64]) -> f64 {
    a.iter().zip(b).map(|(x, y)| x * y).sum()
}

/// Satu dokumen indeks hybrid.
#[derive(Debug, Clone, PartialEq)]
pub struct DokumenIndeks {
    pub kunci: String,
    pub jenis: JenisKonsolidasi,
    pub teks: String,
    pub kedaluwarsa_unix: i64,
    pub terakhir_unix: i64,
}

/// Hasil pencarian hybrid dengan rincian skor per sinyal.
#[derive(Debug, Clone, PartialEq)]
pub struct HasilHybrid {
    pub kunci: String,
    pub jenis: JenisKonsolidasi,
    pub teks: String,
    pub skor: f64,
    pub bm25: f64,
    pub tfidf: f64,
    pub embedding: f64,
}

/// Indeks hybrid atas butir konsolidasi (+ episode termasker
/// opsional). Dibangun ulang tiap konsolidasi; ukurannya kecil
/// (maks 64 butir + episode terbatas) jadi tanpa persistensi
/// indeks terpisah.
#[derive(Debug, Clone, Default)]
pub struct IndeksHybrid {
    dokumen: Vec<DokumenIndeks>,
}

impl IndeksHybrid {
    pub fn dari_butir(butir: &[ButirKonsolidasi]) -> Self {
        Self {
            dokumen: butir
                .iter()
                .map(|b| DokumenIndeks {
                    kunci: b.kunci.clone(),
                    jenis: b.jenis,
                    teks: b.teks_indeks(),
                    kedaluwarsa_unix: b.kedaluwarsa_unix,
                    terakhir_unix: b.terakhir_unix,
                })
                .collect(),
        }
    }

    /// Tambahkan episode termasker sebagai dokumen fakta
    /// episodik (TTL episode berlaku).
    pub fn tambah_episode(&mut self, episode: &[EpisodePerintah]) {
        for satu in episode {
            if satu.outcome != HasilEpisode::SuksesTerverifikasi {
                continue;
            }
            self.dokumen.push(DokumenIndeks {
                kunci: format!("episode {}", satu.id),
                jenis: JenisKonsolidasi::Fakta,
                teks: format!(
                    "{} {} {}",
                    satu.intent.replace('_', " "),
                    satu.utterance_masked,
                    satu.canonical_steps.join(" ")
                ),
                kedaluwarsa_unix: satu.recorded_at.saturating_add(TTL_EPISODE_DETIK),
                terakhir_unix: satu.recorded_at,
            });
        }
    }

    pub fn len(&self) -> usize {
        self.dokumen.len()
    }

    pub fn is_empty(&self) -> bool {
        self.dokumen.is_empty()
    }

    /// Cari `k` dokumen teratas untuk kueri pada waktu
    /// `sekarang_unix`. Dokumen kedaluwarsa tidak pernah tampil.
    /// Skor = 0,45 BM25 ternormalisasi + 0,30 TF-IDF cosine +
    /// 0,25 embedding cosine, dikali faktor kesegaran ringan
    /// (0,85..=1). Sinyal isi wajib ada: dorongan kesegaran saja
    /// bukan relevansi.
    pub fn cari(&self, kueri: &str, k: usize, sekarang_unix: i64) -> Vec<HasilHybrid> {
        if k == 0 {
            return Vec::new();
        }
        // Token kueri + perluasan sinonim berbobot separuh.
        let mut token_kueri: Vec<(String, f64)> = Vec::new();
        for token in tokenisasi(kueri) {
            if !token_kueri.iter().any(|(t, _)| t == &token) {
                token_kueri.push((token.clone(), 1.0));
            }
            for (kata, sinonim) in SINONIM {
                if *kata == token {
                    for satu in *sinonim {
                        if !token_kueri.iter().any(|(t, _)| t == satu) {
                            token_kueri.push((satu.to_string(), 0.5));
                        }
                    }
                }
            }
        }
        if token_kueri.is_empty() {
            return Vec::new();
        }
        let hidup: Vec<&DokumenIndeks> = self
            .dokumen
            .iter()
            .filter(|d| sekarang_unix < d.kedaluwarsa_unix)
            .collect();
        if hidup.is_empty() {
            return Vec::new();
        }
        let token_dokumen: Vec<Vec<String>> = hidup.iter().map(|d| tokenisasi(&d.teks)).collect();
        let n = hidup.len() as f64;
        let rata_panjang = token_dokumen.iter().map(Vec::len).sum::<usize>() as f64 / n.max(1.0);
        let mut frekuensi_dokumen: BTreeMap<&str, usize> = BTreeMap::new();
        for token in &token_dokumen {
            let mut terlihat: Vec<&str> = Vec::new();
            for satu in token {
                if !terlihat.contains(&satu.as_str()) {
                    terlihat.push(satu.as_str());
                    *frekuensi_dokumen.entry(satu.as_str()).or_insert(0) += 1;
                }
            }
        }
        let idf = |token: &str| -> f64 {
            let df = frekuensi_dokumen.get(token).copied().unwrap_or(0) as f64;
            if df == 0.0 {
                0.0
            } else {
                ((n - df + 0.5) / (df + 0.5) + 1.0).ln()
            }
        };
        // Vektor TF-IDF kueri (tf sublinear).
        let mut vektor_kueri: BTreeMap<&str, f64> = BTreeMap::new();
        for (token, bobot) in &token_kueri {
            let nilai = bobot * idf(token);
            if nilai > 0.0 {
                vektor_kueri.insert(token.as_str(), nilai);
            }
        }
        let norma_kueri = vektor_kueri.values().map(|v| v * v).sum::<f64>().sqrt();
        let embedding_kueri = embedding_ringan(kueri);

        const K1: f64 = 1.5;
        const B: f64 = 0.75;
        let mut mentah: Vec<(usize, f64, f64, f64)> = Vec::new();
        let mut bm25_maks = 0.0f64;
        for (indeks, token) in token_dokumen.iter().enumerate() {
            let panjang = token.len().max(1) as f64;
            let mut bm25 = 0.0f64;
            for (token_kueri_satu, bobot) in &token_kueri {
                let tf = token.iter().filter(|t| *t == token_kueri_satu).count() as f64;
                if tf == 0.0 {
                    continue;
                }
                bm25 += bobot * idf(token_kueri_satu) * (tf * (K1 + 1.0))
                    / (tf + K1 * (1.0 - B + B * panjang / rata_panjang.max(1.0)));
            }
            // TF-IDF cosine dokumen.
            let mut hitung: BTreeMap<&str, usize> = BTreeMap::new();
            for satu in token {
                *hitung.entry(satu.as_str()).or_insert(0) += 1;
            }
            let mut titik = 0.0f64;
            let mut norma_dokumen = 0.0f64;
            for (token_dok, jumlah) in &hitung {
                let nilai = (1.0 + (*jumlah as f64).ln()) * idf(token_dok);
                norma_dokumen += nilai * nilai;
                if let Some(nilai_kueri) = vektor_kueri.get(token_dok) {
                    titik += nilai * nilai_kueri;
                }
            }
            let tfidf = if norma_kueri > 0.0 && norma_dokumen > 0.0 {
                titik / (norma_kueri * norma_dokumen.sqrt())
            } else {
                0.0
            };
            let embedding = cosine(&embedding_kueri, &embedding_ringan(&hidup[indeks].teks));
            if bm25 > bm25_maks {
                bm25_maks = bm25;
            }
            mentah.push((indeks, bm25, tfidf, embedding));
        }

        let mut hasil: Vec<HasilHybrid> = Vec::new();
        for (indeks, bm25, tfidf, embedding) in mentah {
            let bm25_norm = if bm25_maks > 0.0 {
                bm25 / bm25_maks
            } else {
                0.0
            };
            let ada_sinyal = bm25 > 0.0 || tfidf >= 0.15 || embedding >= 0.35;
            if !ada_sinyal {
                continue;
            }
            let dokumen = hidup[indeks];
            let segar = 0.85 + 0.15 * kesegaran(dokumen.terakhir_unix, sekarang_unix);
            let skor =
                (0.45 * bm25_norm + 0.30 * tfidf.max(0.0) + 0.25 * embedding.max(0.0)) * segar;
            if skor <= 0.0 {
                continue;
            }
            hasil.push(HasilHybrid {
                kunci: dokumen.kunci.clone(),
                jenis: dokumen.jenis,
                teks: dokumen.teks.clone(),
                skor,
                bm25,
                tfidf,
                embedding,
            });
        }
        hasil.sort_by(|a, b| {
            b.skor
                .partial_cmp(&a.skor)
                .unwrap_or(std::cmp::Ordering::Equal)
                .then(a.kunci.cmp(&b.kunci))
        });
        hasil.truncate(k);
        hasil
    }
}

// ---------------------------------------------------------------------
// Penjadwal idle + serialisasi persisten
// ---------------------------------------------------------------------

/// Penjadwal konsolidasi idle: jalan hanya bila Bos sudah idle
/// cukup lama DAN ada episode baru yang cukup. Konsolidasi tidak
/// pernah menyela perintah yang sedang jalan.
#[derive(Debug, Clone)]
pub struct PenjadwalIdle {
    pub ambang_idle_ms: u64,
    pub min_episode_baru: usize,
    pub terakhir_jalan_ms: u64,
    pub episode_terakhir: usize,
}

impl Default for PenjadwalIdle {
    fn default() -> Self {
        Self {
            ambang_idle_ms: AMBANG_IDLE_MS,
            min_episode_baru: MIN_EPISODE_BARU,
            terakhir_jalan_ms: 0,
            episode_terakhir: 0,
        }
    }
}

impl PenjadwalIdle {
    /// Waktunya konsolidasi? `aktivitas_terakhir_ms` adalah cap
    /// perintah terakhir Bos; `jumlah_episode` total episode kini.
    pub fn waktunya(
        &self,
        sekarang_ms: u64,
        aktivitas_terakhir_ms: u64,
        jumlah_episode: usize,
    ) -> bool {
        if jumlah_episode == 0 {
            return false;
        }
        let idle = sekarang_ms.saturating_sub(aktivitas_terakhir_ms);
        let baru = jumlah_episode.saturating_sub(self.episode_terakhir);
        // Putaran pertama (belum pernah jalan) cukup idle saja:
        // episode lama dari sesi sebelumnya tetap dikonsolidasi.
        if self.terakhir_jalan_ms == 0 {
            return idle >= self.ambang_idle_ms;
        }
        idle >= self.ambang_idle_ms && baru >= self.min_episode_baru
    }

    pub fn catat_jalan(&mut self, sekarang_ms: u64, jumlah_episode: usize) {
        self.terakhir_jalan_ms = sekarang_ms;
        self.episode_terakhir = jumlah_episode;
    }
}

fn escape_baris(teks: &str) -> String {
    let mut out = String::with_capacity(teks.len());
    for c in teks.chars() {
        match c {
            '%' => out.push_str("%25"),
            '\t' => out.push_str("%09"),
            '\n' => out.push_str("%0A"),
            '\r' => out.push_str("%0D"),
            _ => out.push(c),
        }
    }
    out
}

fn unescape_baris(teks: &str) -> Option<String> {
    let mut out = String::with_capacity(teks.len());
    let mut chars = teks.chars();
    while let Some(c) = chars.next() {
        if c == '%' {
            let kode: String = chars.by_ref().take(2).collect();
            match kode.as_str() {
                "25" => out.push('%'),
                "09" => out.push('\t'),
                "0A" => out.push('\n'),
                "0D" => out.push('\r'),
                _ => return None,
            }
        } else {
            out.push(c);
        }
    }
    Some(out)
}

/// Serialisasi butir + graf untuk berkas keadaan kecil sandbox.
/// Format v1 tab-terpisah; rahasia tidak pernah ikut (butir
/// sudah tersaring, dan di sini disaring ulang).
pub fn serialisasi(butir: &[ButirKonsolidasi], graf: &GrafKebiasaan) -> String {
    let mut out = String::from("semar-konsolidasi-v1\n");
    for satu in butir.iter().take(MAKS_BUTIR) {
        if contains_secret(&satu.kunci) || contains_secret(&satu.nilai) {
            continue;
        }
        out.push_str(&format!(
            "butir\t{}\t{}\t{}\t{}\t{}\t{}\t{:.4}\t{}\t{}\n",
            satu.jenis.label(),
            escape_baris(&satu.kunci),
            escape_baris(&satu.nilai),
            satu.dukungan,
            satu.pertama_unix,
            satu.terakhir_unix,
            satu.keyakinan,
            satu.ttl_detik,
            satu.kedaluwarsa_unix
        ));
    }
    for tepi in &graf.tepi {
        out.push_str(&format!(
            "tepi\t{}\t{}\t{}\t{:.4}\t{}\n",
            escape_baris(&tepi.dari),
            escape_baris(&tepi.ke),
            tepi.bobot,
            tepi.peluang,
            tepi.terakhir_unix
        ));
    }
    out
}

/// Baca kembali serialisasi. Baris rusak dilewati; kepala versi
/// yang salah menolak seluruh berkas (keadaan lama dipertahankan
/// pemanggil). Butir kedaluwarsa pada `sekarang_unix` dibuang.
pub fn deserialisasi(
    teks: &str,
    sekarang_unix: i64,
) -> Option<(Vec<ButirKonsolidasi>, GrafKebiasaan)> {
    let mut baris = teks.lines();
    if baris.next()? != "semar-konsolidasi-v1" {
        return None;
    }
    let mut butir: Vec<ButirKonsolidasi> = Vec::new();
    let mut graf = GrafKebiasaan::default();
    for satu in baris {
        let kolom: Vec<&str> = satu.split('\t').collect();
        match kolom.first().copied() {
            Some("butir") if kolom.len() == 10 => {
                let Some(jenis) = JenisKonsolidasi::parse(kolom[1]) else {
                    continue;
                };
                let (Some(kunci), Some(nilai)) =
                    (unescape_baris(kolom[2]), unescape_baris(kolom[3]))
                else {
                    continue;
                };
                let Ok(dukungan) = kolom[4].parse::<u32>() else {
                    continue;
                };
                let (Ok(pertama), Ok(terakhir), Ok(keyakinan), Ok(ttl), Ok(kedaluwarsa)) = (
                    kolom[5].parse::<i64>(),
                    kolom[6].parse::<i64>(),
                    kolom[7].parse::<f64>(),
                    kolom[8].parse::<u64>(),
                    kolom[9].parse::<i64>(),
                ) else {
                    continue;
                };
                if kunci.is_empty()
                    || kunci.len() > 64
                    || nilai.is_empty()
                    || nilai.len() > 512
                    || !keyakinan.is_finite()
                    || !(0.0..=1.0).contains(&keyakinan)
                    || ttl == 0
                    || ttl > TTL_PREFERENSI_DETIK
                    || sekarang_unix >= kedaluwarsa
                    || contains_secret(&kunci)
                    || contains_secret(&nilai)
                    || butir.len() >= MAKS_BUTIR
                {
                    continue;
                }
                butir.push(ButirKonsolidasi {
                    jenis,
                    kunci,
                    nilai,
                    dukungan,
                    episode_ids: Vec::new(),
                    pertama_unix: pertama,
                    terakhir_unix: terakhir,
                    keyakinan,
                    ttl_detik: ttl,
                    kedaluwarsa_unix: kedaluwarsa,
                });
            }
            Some("tepi") if kolom.len() == 6 => {
                let (Some(dari), Some(ke)) = (unescape_baris(kolom[1]), unescape_baris(kolom[2]))
                else {
                    continue;
                };
                let (Ok(bobot), Ok(peluang), Ok(terakhir)) = (
                    kolom[3].parse::<u32>(),
                    kolom[4].parse::<f64>(),
                    kolom[5].parse::<i64>(),
                ) else {
                    continue;
                };
                if dari.is_empty()
                    || ke.is_empty()
                    || dari.len() > 64
                    || ke.len() > 64
                    || !peluang.is_finite()
                    || !(0.0..=1.0).contains(&peluang)
                    || sekarang_unix.saturating_sub(terakhir) > TTL_KEBIASAAN_DETIK as i64
                {
                    continue;
                }
                for simpul in [&dari, &ke] {
                    if !graf.simpul.contains(simpul) {
                        graf.simpul.push(simpul.clone());
                    }
                }
                graf.tepi.push(TepiGraf {
                    dari,
                    ke,
                    bobot,
                    peluang,
                    terakhir_unix: terakhir,
                });
            }
            _ => continue,
        }
    }
    graf.simpul.sort();
    Some((butir, graf))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::learn::SumberEpisode;

    fn episode(
        id: u64,
        at: i64,
        intent: &str,
        outcome: HasilEpisode,
        slot: Option<(&str, &str)>,
        langkah: &[&str],
    ) -> EpisodePerintah {
        EpisodePerintah {
            id,
            recorded_at: at,
            source: SumberEpisode::Ketik,
            utterance_masked: format!("{intent} slotteks"),
            intent: intent.to_string(),
            slots_hash: String::new(),
            canonical_steps: langkah.iter().map(|s| s.to_string()).collect(),
            outcome,
            confidence: 90,
            latency_ms: 10,
            supersedes: None,
            slot_opsional: slot.map(|(k, v)| (k.to_string(), v.to_string())),
            terlindungi: false,
        }
    }

    #[test]
    fn preferensi_dominan_dan_koreksi_mereset() {
        let sekarang = 1_800_000_000i64;
        let mut daftar: Vec<EpisodePerintah> = (0..6)
            .map(|i| {
                episode(
                    i + 1,
                    sekarang - 3600 + i as i64 * 60,
                    "volume_set",
                    HasilEpisode::SuksesTerverifikasi,
                    Some(("volume_persen", "40")),
                    &["volume 40"],
                )
            })
            .collect();
        let laporan = konsolidasi_episode(&daftar, &[], sekarang, 420);
        assert_eq!(laporan.preferensi, 1, "{}", laporan.ringkasan());
        assert!(laporan.butir[0].kunci.contains("volume"));
        // Koreksi sesudahnya mereset: preferensi hilang.
        daftar.push(episode(
            99,
            sekarang - 60,
            "volume_set",
            HasilEpisode::DikoreksiBos,
            None,
            &["volume 70"],
        ));
        let laporan = konsolidasi_episode(&daftar, &[], sekarang, 420);
        assert_eq!(laporan.preferensi, 0, "{}", laporan.ringkasan());
    }

    #[test]
    fn hybrid_sinonim_dan_ttl() {
        let sekarang = 1_800_000_000i64;
        let butir = vec![ButirKonsolidasi {
            jenis: JenisKonsolidasi::Preferensi,
            kunci: "preferensi volume persen".into(),
            nilai: "40 (teramati 6 kali)".into(),
            dukungan: 6,
            episode_ids: vec![],
            pertama_unix: sekarang - 3600,
            terakhir_unix: sekarang - 3600,
            keyakinan: 0.8,
            ttl_detik: TTL_PREFERENSI_DETIK,
            kedaluwarsa_unix: sekarang + 3600,
        }];
        let indeks = IndeksHybrid::dari_butir(&butir);
        // Kueri sinonim "suara" tetap menemukan preferensi volume.
        let hasil = indeks.cari("suara favoritku berapa", 3, sekarang);
        assert_eq!(hasil.len(), 1, "{hasil:?}");
        assert!(hasil[0].skor > 0.0);
        // Sesudah TTL: tidak tampil.
        assert!(indeks.cari("volume", 3, sekarang + 7200).is_empty());
    }

    #[test]
    fn serialisasi_roundtrip() {
        let sekarang = 1_800_000_000i64;
        let butir = vec![ButirKonsolidasi {
            jenis: JenisKonsolidasi::Kebiasaan,
            kunci: "kebiasaan buka chrome".into(),
            nilai: "sering sekitar jam 08.00 (5 dari 6 kali)".into(),
            dukungan: 5,
            episode_ids: vec![1, 2],
            pertama_unix: sekarang - 7200,
            terakhir_unix: sekarang - 3600,
            keyakinan: 0.75,
            ttl_detik: TTL_KEBIASAAN_DETIK,
            kedaluwarsa_unix: sekarang + TTL_KEBIASAAN_DETIK as i64,
        }];
        let graf = GrafKebiasaan {
            simpul: vec!["buka_chrome".into(), "buka_word".into()],
            tepi: vec![TepiGraf {
                dari: "buka_chrome".into(),
                ke: "buka_word".into(),
                bobot: 4,
                peluang: 0.8,
                terakhir_unix: sekarang - 3600,
            }],
        };
        let teks = serialisasi(&butir, &graf);
        let (kembali, graf_kembali) = deserialisasi(&teks, sekarang).unwrap();
        assert_eq!(kembali.len(), 1);
        assert_eq!(kembali[0].kunci, butir[0].kunci);
        assert_eq!(graf_kembali.tepi.len(), 1);
        assert!(deserialisasi("versi-lain\n", sekarang).is_none());
    }
}
