//! Sidik suara Bos (voiceprint) lokal, tanpa dependensi.
//!
//! HUD mengambil ciri spektral kasar dari mikrofon (pita frekuensi
//! logaritmik yang dirata-rata selama ucapan, dinormalisasi), lalu
//! modul ini membandingkannya dengan profil hasil pendaftaran.
//! Ini penyaring "suara siapa yang terdengar", BUKAN autentikasi
//! kriptografis: rekaman suara Bos yang diputar di ruangan yang sama
//! masih bisa lolos, dan mikrofon/ruangan yang sangat berbeda bisa
//! menolak Bos sendiri. Secara bawaan profil TIDAK menahan perintah
//! siapa pun (mode Bebas, aturan pemilik tanpa izin); profil baru
//! menjadi gerbang bila pemilik sendiri menyalakan
//! `SEMAR_VOICE_GATE=terkunci` (lihat `voice_gate`), dan saat itu
//! pun teks/HUD serta berhenti darurat tetap jalan seperti biasa.
//!
//! Aturan keras:
//! - Pendaftaran butuh minimal 3 contoh yang saling mirip; contoh
//!   yang menyimpang jauh ditolak supaya profil tidak tercemar.
//! - Verifikasi gagal berulang mengunci suara sementara (cooldown),
//!   supaya menebak-nebak tidak gratis.
//! - Profil disimpan di sandbox sebagai berkas privat dengan
//!   checksum; berkas rusak/diutak-atik ditolak, bukan dipakai.
//! - Ciri mentah tidak pernah masuk audit.

use crate::sha256::sha256_hex;

/// Jumlah dimensi ciri spektral dari HUD.
pub const FEATURE_DIMS: usize = 16;
/// Contoh minimum untuk pendaftaran.
pub const MIN_ENROLL_SAMPLES: usize = 3;
/// Contoh maksimum yang diterima sekali daftar.
pub const MAX_ENROLL_SAMPLES: usize = 8;
/// Skor kemiripan minimum agar suara diterima (kosinus 0..1).
pub const ACCEPT_SCORE: f64 = 0.86;
/// Kemiripan antar-contoh pendaftaran minimum.
pub const ENROLL_SIMILARITY: f64 = 0.80;
/// Kegagalan verifikasi berturut-turut sebelum kunci sementara.
pub const MAX_FAILURES: u32 = 5;
/// Lama kunci suara sesudah kegagalan beruntun.
pub const LOCKOUT_MS: u64 = 60_000;
/// Penolakan tanpa ciri yang terkumpul sebelum audit berikutnya
/// wajib ditulis (audit pertama selalu langsung ditulis).
pub const MISSING_FEATURES_AUDIT_EVERY: u64 = 100;
/// Jeda maksimum antar-audit penolakan tanpa ciri: sesudah jeda
/// ini, penolakan berikutnya menulis audit berisi jumlah yang
/// terkumpul sejak audit terakhir, berapa pun sedikitnya.
pub const MISSING_FEATURES_AUDIT_INTERVAL_MS: u64 = 60_000;

pub type Features = [f64; FEATURE_DIMS];

/// Validasi + normalisasi vektor ciri dari HUD. Menolak NaN/tak
/// hingga, vektor nol (hening), dan nilai di luar rentang wajar.
pub fn normalize_features(raw: &[f64]) -> Result<Features, String> {
    if raw.len() != FEATURE_DIMS {
        return Err(format!(
            "ciri suara harus {FEATURE_DIMS} dimensi, dapat {}",
            raw.len()
        ));
    }
    for v in raw {
        if !v.is_finite() || *v < -4.0 || *v > 8.0 {
            return Err("ciri suara di luar rentang wajar".to_string());
        }
    }
    // Pusatkan rata-rata dulu: ciri pita log semuanya positif,
    // tanpa pemusatan semua suara terlihat mirip (kosinus ~1).
    // Yang membedakan pembicara adalah bentuk spektrumnya.
    let mean = raw.iter().sum::<f64>() / FEATURE_DIMS as f64;
    let mut out = [0.0f64; FEATURE_DIMS];
    for (i, v) in raw.iter().enumerate() {
        out[i] = *v - mean;
    }
    // Kurangi tren linear (spectral tilt) sebelum normalisasi
    // L2: kemiringan spektrum keseluruhan lebih ditentukan
    // mikrofon/ruangan/jarak daripada pembicara, jadi dua
    // rekaman orang yang sama di perangkat berbeda tidak boleh
    // kalah hanya karena tilt-nya beda, dan dua orang berbeda
    // tidak boleh terlihat sama hanya karena tilt-nya sama.
    // Sumbu indeks dipusatkan supaya tren tidak menggeser rata-rata.
    let center = (FEATURE_DIMS as f64 - 1.0) / 2.0;
    let (mut slope_num, mut slope_den) = (0.0f64, 0.0f64);
    for (i, v) in out.iter().enumerate() {
        let x = i as f64 - center;
        slope_num += x * v;
        slope_den += x * x;
    }
    if slope_den > 0.0 {
        let slope = slope_num / slope_den;
        for (i, v) in out.iter_mut().enumerate() {
            *v -= slope * (i as f64 - center);
        }
    }
    let mut norm = 0.0f64;
    for v in out.iter() {
        norm += v * v;
    }
    let norm = norm.sqrt();
    if norm < 1e-6 {
        return Err("ciri suara kosong (hening)".to_string());
    }
    for v in out.iter_mut() {
        *v /= norm;
    }
    Ok(out)
}

/// Kemiripan kosinus dua vektor ternormalisasi, dijepit 0..1.
pub fn similarity(a: &Features, b: &Features) -> f64 {
    let dot: f64 = a.iter().zip(b.iter()).map(|(x, y)| x * y).sum();
    dot.clamp(0.0, 1.0)
}

#[derive(Debug, Clone, PartialEq)]
pub struct VoiceProfile {
    centroid: Features,
    samples: usize,
}

impl VoiceProfile {
    /// Daftarkan profil dari contoh-contoh suara Bos. Semua contoh
    /// harus saling mirip; satu contoh menyimpang menggagalkan
    /// pendaftaran (kemungkinan suara orang lain ikut terekam).
    pub fn enroll(raw_samples: &[Vec<f64>]) -> Result<Self, String> {
        if raw_samples.len() < MIN_ENROLL_SAMPLES {
            return Err(format!(
                "pendaftaran suara butuh minimal {MIN_ENROLL_SAMPLES} contoh"
            ));
        }
        if raw_samples.len() > MAX_ENROLL_SAMPLES {
            return Err(format!(
                "pendaftaran suara maksimal {MAX_ENROLL_SAMPLES} contoh"
            ));
        }
        let mut samples = Vec::with_capacity(raw_samples.len());
        for raw in raw_samples {
            samples.push(normalize_features(raw)?);
        }
        for i in 0..samples.len() {
            for j in (i + 1)..samples.len() {
                if similarity(&samples[i], &samples[j]) < ENROLL_SIMILARITY {
                    return Err(
                        "contoh suara tidak saling mirip; daftar ulang di ruangan tenang"
                            .to_string(),
                    );
                }
            }
        }
        let mut centroid = [0.0f64; FEATURE_DIMS];
        for s in &samples {
            for (c, v) in centroid.iter_mut().zip(s.iter()) {
                *c += v;
            }
        }
        // Rata-rata, bukan jumlah: jumlah 5-8 contoh identik yang
        // satu dimensinya dominan negatif menabrak batas bawah
        // rentang wajar normalize_features (-4) dan pendaftaran
        // sah ditolak. Dibagi jumlah contoh, centroid tetap dalam
        // rentang satu contoh berapa pun contohnya.
        for c in centroid.iter_mut() {
            *c /= samples.len() as f64;
        }
        let centroid = normalize_features(&centroid)?;
        Ok(Self {
            centroid,
            samples: samples.len(),
        })
    }

    pub fn samples(&self) -> usize {
        self.samples
    }

    /// Skor kemiripan ciri ini dengan profil (0..1).
    pub fn score(&self, raw: &[f64]) -> Result<f64, String> {
        let features = normalize_features(raw)?;
        Ok(similarity(&features, &self.centroid))
    }

    /// Serialisasi teks dengan checksum SHA-256. Format sengaja
    /// sederhana dan bisa diperiksa manusia.
    pub fn serialize(&self) -> String {
        let values: Vec<String> = self.centroid.iter().map(|v| format!("{v:.6}")).collect();
        let body = format!(
            "semar-voiceprint-v1\nsamples={}\ncentroid={}\n",
            self.samples,
            values.join(",")
        );
        format!("{body}sha256={}\n", sha256_hex(body.as_bytes()))
    }

    pub fn deserialize(text: &str) -> Result<Self, String> {
        // Whitespace wajar boleh: CRLF, baris kosong, spasi di tepi
        // baris / sekitar "=" / sesudah koma. Selain itu formatnya
        // persis yang ditulis serialize(): tepat empat baris
        // bermakna, angka centroid enam desimal, checksum 64 heksa
        // kecil, dan checksum dihitung atas bentuk kanoniknya.
        // Baris sampah, baris ganda, atau nilai yang tidak pernah
        // dihasilkan serialize() ditolak, bukan ditoleransi.
        let lines: Vec<&str> = text
            .lines()
            .map(|line| line.trim())
            .filter(|line| !line.is_empty())
            .collect();
        if lines.len() != 4 {
            return Err("profil suara rusak: jumlah baris".to_string());
        }
        if lines[0] != "semar-voiceprint-v1" {
            return Err("profil suara rusak: versi tidak dikenal".to_string());
        }
        let field = |line: &str, key: &str| -> Result<String, String> {
            let (name, value) = line
                .split_once('=')
                .ok_or_else(|| "profil suara rusak: baris tanpa =".to_string())?;
            if name.trim() != key {
                return Err("profil suara rusak: baris tidak dikenal".to_string());
            }
            Ok(value.trim().to_string())
        };
        let samples_text = field(lines[1], "samples")?;
        let samples: usize = samples_text
            .parse()
            .map_err(|_| "profil suara rusak: samples".to_string())?;
        if samples_text != samples.to_string()
            || !(MIN_ENROLL_SAMPLES..=MAX_ENROLL_SAMPLES).contains(&samples)
        {
            return Err("profil suara rusak: samples di luar rentang".to_string());
        }
        let centroid_text = field(lines[2], "centroid")?;
        let mut values = Vec::with_capacity(FEATURE_DIMS);
        for part in centroid_text.split(',') {
            let part = part.trim();
            let value: f64 = part
                .parse()
                .map_err(|_| "profil suara rusak: angka".to_string())?;
            // Persis enam desimal seperti serialize(): menolak
            // "1e-1", "+0.100000", "NaN", dan presisi liar.
            if !value.is_finite() || part != format!("{value:.6}") {
                return Err("profil suara rusak: angka".to_string());
            }
            values.push(value);
        }
        if values.len() != FEATURE_DIMS {
            return Err("profil suara rusak: centroid".to_string());
        }
        // Centroid sah adalah vektor satuan terpusat: komponen di
        // [-1, 1], rata-rata ~0, norma ~1 (longgar sebatas galat
        // pembulatan enam desimal). Vektor sembarang yang
        // checksum-nya kebetulan cocok tetap ditolak di sini.
        let mean = values.iter().sum::<f64>() / FEATURE_DIMS as f64;
        let norm = values.iter().map(|v| v * v).sum::<f64>().sqrt();
        if values.iter().any(|v| v.abs() > 1.0)
            || mean.abs() > 0.001
            || !(0.99..=1.01).contains(&norm)
        {
            return Err("profil suara rusak: centroid bukan vektor satuan".to_string());
        }
        let checksum = field(lines[3], "sha256")?;
        if checksum.len() != 64
            || !checksum
                .chars()
                .all(|c| c.is_ascii_digit() || ('a'..='f').contains(&c))
        {
            return Err("profil suara rusak: checksum".to_string());
        }
        let canonical_values: Vec<String> = values.iter().map(|v| format!("{v:.6}")).collect();
        let body = format!(
            "semar-voiceprint-v1\nsamples={}\ncentroid={}\n",
            samples,
            canonical_values.join(",")
        );
        if sha256_hex(body.as_bytes()) != checksum {
            return Err("profil suara rusak: checksum tidak cocok".to_string());
        }
        Ok(Self {
            centroid: normalize_features(&values)?,
            samples,
        })
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum VoiceDecision {
    /// Belum ada profil: suara jalan seperti sebelumnya.
    NoProfile,
    /// Suara cocok dengan profil Bos.
    Accepted,
    /// Suara tidak cocok / ciri tidak ada: tolak perintah suara.
    Rejected,
    /// Terlalu banyak gagal: suara dikunci sementara.
    LockedOut,
}

/// Hasil satu pemeriksaan penjaga suara, termasuk sinyal audit
/// penolakan tanpa ciri yang sudah di-rate-limit.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct VoiceCheck {
    pub decision: VoiceDecision,
    pub score: Option<f64>,
    /// `Some(n)` hanya bila penolakan ini adalah penolakan tanpa
    /// ciri dan auditnya jatuh tempo: `n` adalah jumlah penolakan
    /// tanpa ciri sejak audit terakhir (termasuk yang ini).
    /// `None` berarti jangan menulis audit untuk penolakan tanpa
    /// ciri ini — jumlahnya tetap terhitung untuk audit berikutnya.
    pub missing_features_audit: Option<u64>,
    /// Penolakan ini karena ciri tidak dikirim sama sekali (bukan
    /// profil rusak/terkunci/ciri salah).
    pub missing_features: bool,
}

/// Penjaga verifikasi dengan hitungan kegagalan + kunci sementara.
pub struct VoiceGuard {
    profile: Option<VoiceProfile>,
    /// Berkas profil ada tetapi tidak bisa dipercaya.
    broken: bool,
    failures: u32,
    locked_until_ms: u64,
    /// Cap waktu terbesar yang pernah terlihat. Jam yang mundur
    /// besar (koreksi jam) menggeser akhir kunci sebesar
    /// mundurnya supaya sisa kunci tidak membengkak; jam mundur
    /// kecil dinilai pada cap terakhir (monotonik konservatif).
    last_seen_ms: u64,
    /// Penghitung penolakan tanpa ciri, terpisah penuh dari
    /// `failures`/`locked_until_ms`: hanya untuk audit
    /// rate-limited, tidak pernah mengunci atau membuka kunci.
    missing_features_total: u64,
    missing_features_since_audit: u64,
    last_missing_features_audit_ms: Option<u64>,
}

impl Default for VoiceGuard {
    fn default() -> Self {
        Self::new(None)
    }
}

impl VoiceGuard {
    pub fn new(profile: Option<VoiceProfile>) -> Self {
        Self {
            profile,
            broken: false,
            failures: 0,
            locked_until_ms: 0,
            last_seen_ms: 0,
            missing_features_total: 0,
            missing_features_since_audit: 0,
            last_missing_features_audit_ms: None,
        }
    }

    /// Profil pernah didaftarkan tetapi rusak: semua suara ditolak
    /// sampai didaftarkan ulang atau dihapus lewat HUD.
    pub fn broken() -> Self {
        let mut guard = Self::new(None);
        guard.broken = true;
        guard
    }

    pub fn has_profile(&self) -> bool {
        self.profile.is_some() || self.broken
    }

    pub fn profile(&self) -> Option<&VoiceProfile> {
        self.profile.as_ref()
    }

    pub fn set_profile(&mut self, profile: Option<VoiceProfile>) {
        self.profile = profile;
        self.broken = false;
        self.failures = 0;
        self.locked_until_ms = 0;
        self.last_seen_ms = 0;
        // Profil baru = epoch audit baru: hitungan tanpa ciri lama
        // tidak menempel ke profil berikutnya.
        self.missing_features_total = 0;
        self.missing_features_since_audit = 0;
        self.last_missing_features_audit_ms = None;
    }

    /// Total penolakan tanpa ciri sejak profil dipasang. Hanya
    /// untuk audit/pengujian; tidak pernah ikut respons perintah.
    pub fn missing_features_total(&self) -> u64 {
        self.missing_features_total
    }

    /// Nilai ciri suara satu ucapan. Tanpa profil selalu lolos
    /// (perilaku lama); dengan profil, ciri wajib ada dan cocok.
    pub fn check(&mut self, features: Option<&[f64]>, now_ms: u64) -> (VoiceDecision, Option<f64>) {
        let result = self.check_detailed(features, now_ms);
        (result.decision, result.score)
    }

    /// Seperti `check`, ditambah sinyal audit rate-limited untuk
    /// penolakan tanpa ciri. Penghitung tanpa ciri terpisah penuh:
    /// ia tidak menaikkan, menurunkan, atau mereset `failures` dan
    /// tidak menyentuh `locked_until_ms`, jadi banjir request
    /// kosong tidak bisa mengunci Bos dan juga tidak bisa membuka
    /// kunci yang sudah terpasang.
    pub fn check_detailed(&mut self, features: Option<&[f64]>, now_ms: u64) -> VoiceCheck {
        let plain = |decision, score| VoiceCheck {
            decision,
            score,
            missing_features_audit: None,
            missing_features: false,
        };
        // Koreksi jam mundur sebelum menilai kunci: tanpa ini
        // kunci 60 detik bisa terasa berjam-jam sesudah jam
        // sistem dimundurkan. Mundur besar menggeser akhir kunci
        // (dan cap audit terakhir) sebesar mundurnya, sisa kunci
        // tetap seperti sebelum koreksi; mundur kecil memakai
        // waktu efektif monotonik supaya kunci tidak terbuka
        // hanya karena jitter cap waktu.
        let now_ms = if now_ms < self.last_seen_ms {
            let mundur = self.last_seen_ms - now_ms;
            if mundur > 2_000 {
                self.locked_until_ms = self.locked_until_ms.saturating_sub(mundur);
                if let Some(last) = self.last_missing_features_audit_ms {
                    self.last_missing_features_audit_ms = Some(last.saturating_sub(mundur));
                }
                self.last_seen_ms = now_ms;
                now_ms
            } else {
                self.last_seen_ms
            }
        } else {
            self.last_seen_ms = now_ms;
            now_ms
        };
        if self.broken {
            return plain(VoiceDecision::Rejected, None);
        }
        let Some(profile) = &self.profile else {
            return plain(VoiceDecision::NoProfile, None);
        };
        if now_ms < self.locked_until_ms {
            return plain(VoiceDecision::LockedOut, None);
        }
        // Tanpa ciri sama sekali (klien/HUD yang tidak mengirim
        // features): perintah suara tetap ditolak, tetapi TIDAK
        // dihitung kegagalan. Klien tanpa ciri tidak boleh bisa
        // mengunci suara Bos hanya dengan mengulang request kosong.
        // Ciri yang ada tetapi salah/rusak tetap kegagalan penuh.
        // Yang dicatat hanya penghitung audit terpisah di bawah.
        let Some(features) = features else {
            self.missing_features_total = self.missing_features_total.saturating_add(1);
            self.missing_features_since_audit = self.missing_features_since_audit.saturating_add(1);
            let due = match self.last_missing_features_audit_ms {
                None => true,
                Some(last) => {
                    self.missing_features_since_audit >= MISSING_FEATURES_AUDIT_EVERY
                        || now_ms.saturating_sub(last) >= MISSING_FEATURES_AUDIT_INTERVAL_MS
                }
            };
            let audit = if due {
                self.last_missing_features_audit_ms = Some(now_ms);
                Some(std::mem::take(&mut self.missing_features_since_audit))
            } else {
                None
            };
            return VoiceCheck {
                decision: VoiceDecision::Rejected,
                score: None,
                missing_features_audit: audit,
                missing_features: true,
            };
        };
        let score = profile.score(features).ok();
        match score {
            Some(s) if s >= ACCEPT_SCORE => {
                self.failures = 0;
                plain(VoiceDecision::Accepted, Some(s))
            }
            other => {
                self.failures += 1;
                if self.failures >= MAX_FAILURES {
                    self.locked_until_ms = now_ms.saturating_add(LOCKOUT_MS);
                    self.failures = 0;
                    return plain(VoiceDecision::LockedOut, other);
                }
                plain(VoiceDecision::Rejected, other)
            }
        }
    }
}
