//! Mixture-of-Grounding: pilih jalur lokalisasi termurah yang cukup
//! (pola Agent S).
//!
//! Tiga jalur mencari elemen yang sama dengan biaya sangat berbeda:
//!
//! 1. **Katalog/struktural** — pohon aksesibilitas (UIA/AT-SPI) dan
//!    katalog perintah lokal. Nyaris gratis, koordinat persis, tapi
//!    buta pada kanvas/gambar dan aplikasi tanpa label.
//! 2. **Teks/OCR** — cari tulisan yang terlihat. Murah, kuat untuk
//!    tombol berlabel, gagal pada ikon murni.
//! 3. **Visual crop-zoom** — model visual + crop rekursif modul
//!    `cropzoom`. Paling mahal per panggilan, satu-satunya yang
//!    melihat ikon kecil tanpa label.
//!
//! Router ini menjalankan jalur berurutan dari termurah dan berhenti
//! begitu satu jalur cukup yakin (skor + margin melewati ambang).
//! Jalur mahal hanya dibayar bila jalur murah benar-benar ragu.
//! Bila semua jalur habis dan tetap ragu/ambigu, keputusannya
//! bertanya (klarifikasi) — bukan menebak klik. Ini bukan gerbang
//! persetujuan: perintah yang persis tetap langsung jalan; yang
//! ditanyakan hanya target mana yang dimaksud bila buktinya seri.
//!
//! Murni keputusan: tanpa dependensi, tanpa alokasi heap (kandidat
//! digabung dalam array tetap), skor integer permille 0..=1000.

/// Skor terkalibrasi minimum untuk menerima kandidat jalur mana pun.
pub const ACCEPT_SCORE_MILLI: u16 = 800;
/// Margin minimum kandidat terbaik atas kandidat kedua. Skor tinggi
/// tapi seri dengan kandidat lain = ambigu, bukan yakin.
pub const ACCEPT_MARGIN_MILLI: u16 = 120;
/// Di bawah skor ini sesudah semua jalur habis: bertanya, jangan klik.
pub const ASK_SCORE_MILLI: u16 = 650;
/// IoU minimum (permille) agar dua kandidat antar-jalur dianggap
/// elemen yang sama dan digabung, bukan dihitung sebagai saingan.
pub const DUPLICATE_IOU_PERMILLE: u32 = 700;
/// Bonus skor bila dua jalur independen menunjuk elemen yang sama.
/// Konservatif dan dibatasi 1000: bukti berkorelasi tidak dijumlah
/// penuh.
pub const CROSS_ROUTE_BONUS_MILLI: u16 = 40;
/// Kapasitas penggabungan kandidat (array tetap, tanpa alokasi).
pub const MAX_MERGED_CANDIDATES: usize = 16;

/// Jalur lokalisasi, urutan deklarasi = urutan biaya menaik.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum GroundRoute {
    /// Katalog perintah + pohon aksesibilitas.
    Structural,
    /// Teks terlihat / OCR.
    TextOcr,
    /// Model visual dengan crop-zoom rekursif.
    VisualCropZoom,
}

impl GroundRoute {
    pub const ALL: [GroundRoute; 3] = [
        GroundRoute::Structural,
        GroundRoute::TextOcr,
        GroundRoute::VisualCropZoom,
    ];

    /// Biaya relatif satu kali jalan jalur ini (satuan abstrak:
    /// panggilan model visual berkali lipat baca pohon lokal).
    pub fn cost_units(self) -> u32 {
        match self {
            GroundRoute::Structural => 1,
            GroundRoute::TextOcr => 3,
            GroundRoute::VisualCropZoom => 8,
        }
    }

    /// Bit jalur ini dalam masker "sudah dicoba".
    pub fn bit(self) -> u8 {
        match self {
            GroundRoute::Structural => 0b001,
            GroundRoute::TextOcr => 0b010,
            GroundRoute::VisualCropZoom => 0b100,
        }
    }

    /// Faktor kalibrasi skor mentah jalur ini (permille). Skor antar
    /// jalur tidak setara mentah-mentah: kecocokan label persis di
    /// pohon aksesibilitas lebih bisa dipercaya daripada tebakan
    /// visual dengan angka yang sama, jadi skor visual/OCR
    /// didiskon sedikit sebelum dibandingkan dengan ambang bersama.
    fn calibration_permille(self) -> u32 {
        match self {
            GroundRoute::Structural => 1000,
            GroundRoute::TextOcr => 950,
            GroundRoute::VisualCropZoom => 920,
        }
    }

    /// Skor mentah jalur ini -> skor terkalibrasi 0..=1000.
    pub fn calibrate(self, raw_milli: u16) -> u16 {
        let raw = u32::from(raw_milli.min(1000));
        ((raw * self.calibration_permille()) / 1000) as u16
    }
}

/// Petunjuk bentuk target untuk menyusun urutan jalur.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct TargetHint {
    /// Target disebut dengan tulisan yang terlihat ("tombol Simpan").
    pub has_label_text: bool,
    /// Pohon aksesibilitas/katalog tersedia untuk jendela ini.
    pub structural_available: bool,
    /// Target ikon murni tanpa tulisan ("ikon gerigi").
    pub icon_only: bool,
}

impl Default for TargetHint {
    fn default() -> Self {
        Self {
            has_label_text: true,
            structural_available: true,
            icon_only: false,
        }
    }
}

/// Urutan jalur yang akan dicoba, ukuran tetap.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct RoutePlan {
    routes: [Option<GroundRoute>; 3],
    len: u8,
}

impl RoutePlan {
    pub fn routes(&self) -> &[Option<GroundRoute>] {
        &self.routes[..usize::from(self.len)]
    }

    pub fn len(&self) -> usize {
        usize::from(self.len)
    }

    pub fn is_empty(&self) -> bool {
        self.len == 0
    }

    /// Jalur berikutnya yang belum dicoba menurut rencana ini.
    pub fn next_untried(&self, tried_mask: u8) -> Option<GroundRoute> {
        self.routes[..usize::from(self.len)]
            .iter()
            .filter_map(|r| *r)
            .find(|r| tried_mask & r.bit() == 0)
    }

    /// Biaya terburuk bila semua jalur rencana harus dijalankan.
    pub fn worst_case_cost(&self) -> u32 {
        self.routes[..usize::from(self.len)]
            .iter()
            .filter_map(|r| *r)
            .map(GroundRoute::cost_units)
            .sum()
    }
}

/// Susun urutan jalur termurah-dulu yang masuk akal untuk target ini:
///
/// - Struktural selalu pertama bila tersedia (biaya 1, persis).
/// - Target berlabel: OCR sebelum visual.
/// - Ikon murni: visual sebelum OCR (OCR nyaris pasti kosong,
///   tapi tetap jadi cadangan terakhir, bukan dibuang).
/// - Tanpa pohon struktural: mulai dari OCR/visual sesuai label.
pub fn plan_routes(hint: TargetHint) -> RoutePlan {
    let mut plan = RoutePlan {
        routes: [None; 3],
        len: 0,
    };
    let mut push = |route: GroundRoute| {
        plan.routes[usize::from(plan.len)] = Some(route);
        plan.len += 1;
    };
    if hint.structural_available {
        push(GroundRoute::Structural);
    }
    if hint.has_label_text && !hint.icon_only {
        push(GroundRoute::TextOcr);
        push(GroundRoute::VisualCropZoom);
    } else {
        push(GroundRoute::VisualCropZoom);
        if hint.has_label_text {
            push(GroundRoute::TextOcr);
        }
    }
    plan
}

/// Hasil satu jalur: skor mentah kandidat terbaik dan kedua
/// (permille), jumlah kandidat, dan apakah jalur benar-benar jalan.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct RouteEvidence {
    pub route: GroundRoute,
    pub available: bool,
    pub best_raw_milli: u16,
    pub second_raw_milli: u16,
    pub candidate_count: u16,
}

impl RouteEvidence {
    pub fn unavailable(route: GroundRoute) -> Self {
        Self {
            route,
            available: false,
            best_raw_milli: 0,
            second_raw_milli: 0,
            candidate_count: 0,
        }
    }

    pub fn best_milli(&self) -> u16 {
        self.route.calibrate(self.best_raw_milli)
    }

    pub fn second_milli(&self) -> u16 {
        self.route.calibrate(self.second_raw_milli)
    }

    /// Selisih kandidat terbaik atas kedua (terkalibrasi). Kandidat
    /// tunggal: margin = skor itu sendiri (tidak ada saingan),
    /// tapi ambang skor tetap wajib lolos — tunggal bukan berarti
    /// benar.
    pub fn margin_milli(&self) -> u16 {
        if self.candidate_count <= 1 {
            self.best_milli()
        } else {
            self.best_milli().saturating_sub(self.second_milli())
        }
    }
}

/// Vonis satu jalur.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RouteVerdict {
    /// Cukup yakin: terima, jangan bayar jalur lebih mahal.
    Accept,
    /// Ada sinyal tapi belum cukup (skor di zona tengah, atau seri):
    /// naik ke jalur berikutnya bila masih ada.
    Escalate,
    /// Jalur ini tidak memberi apa-apa (tidak tersedia/kosong/lemah).
    NoSignal,
}

/// Nilai satu bukti jalur terhadap ambang bersama.
pub fn evaluate(evidence: &RouteEvidence) -> RouteVerdict {
    if !evidence.available || evidence.candidate_count == 0 {
        return RouteVerdict::NoSignal;
    }
    let best = evidence.best_milli();
    if best >= ACCEPT_SCORE_MILLI && evidence.margin_milli() >= ACCEPT_MARGIN_MILLI {
        RouteVerdict::Accept
    } else if best >= ASK_SCORE_MILLI {
        RouteVerdict::Escalate
    } else {
        RouteVerdict::NoSignal
    }
}

/// Alasan router bertanya alih-alih menebak.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AskReason {
    /// Semua jalur lemah di bawah ambang bertanya.
    LowConfidence,
    /// Skor cukup tapi dua kandidat nyaris seri di semua jalur.
    Ambiguous,
    /// Tidak ada jalur yang tersedia sama sekali.
    NoRouteAvailable,
}

/// Keputusan router sesudah bukti yang ada dinilai.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RouterDecision {
    /// Terima kandidat jalur ini. `cost_units` = total biaya yang
    /// sudah dikeluarkan termasuk jalur ini (jalur lebih mahal
    /// tidak dijalankan — di situlah hematnya).
    Accept {
        route: GroundRoute,
        score_milli: u16,
        margin_milli: u16,
        cost_units: u32,
    },
    /// Jalankan jalur berikutnya ini, lalu nilai lagi.
    Escalate { next: GroundRoute },
    /// Semua jalur rencana habis dan bukti tetap tidak cukup:
    /// tanya pengguna target mana yang dimaksud.
    Ask { reason: AskReason, best_milli: u16 },
}

/// Putuskan langkah berikutnya dari bukti jalur yang sudah jalan.
///
/// Aturan: jalur termurah yang vonisnya Accept langsung menang
/// (bukti jalur mahal yang kebetulan sudah ada tidak mengalahkan
/// jalur murah yang cukup). Bila belum ada yang Accept tapi rencana
/// masih punya jalur belum dicoba, eskalasi ke jalur itu. Bila
/// rencana habis, bertanya dengan alasan yang jujur.
pub fn decide(plan: &RoutePlan, evidence: &[RouteEvidence]) -> RouterDecision {
    // Bukti rute di luar rencana tidak ikut menilai: rencana adalah
    // kontrak jalur yang boleh dibayar. Duplikat bukti satu rute
    // digabung mengambil yang terkuat dan biayanya dihitung sekali,
    // bukan menumpuk biaya/skor dari laporan yang sama.
    let in_plan = |route: GroundRoute| plan.routes().iter().filter_map(|r| *r).any(|r| r == route);
    let best_of = |route: GroundRoute| {
        evidence
            .iter()
            .filter(|e| e.route == route && in_plan(route))
            .max_by_key(|e| (e.available, e.best_milli(), e.margin_milli()))
    };
    let tried_mask = GroundRoute::ALL
        .iter()
        .filter(|r| best_of(**r).is_some())
        .fold(0u8, |mask, r| mask | r.bit());
    let spent: u32 = GroundRoute::ALL
        .iter()
        .filter_map(|r| best_of(*r))
        .filter(|e| e.available)
        .map(|e| e.route.cost_units())
        .sum();

    // Termurah yang Accept menang: urutkan penilaian menurut biaya,
    // bukan urutan bukti datang.
    for route in GroundRoute::ALL {
        if let Some(ev) = best_of(route) {
            if evaluate(ev) == RouteVerdict::Accept {
                return RouterDecision::Accept {
                    route,
                    score_milli: ev.best_milli(),
                    margin_milli: ev.margin_milli(),
                    cost_units: spent,
                };
            }
        }
    }

    if let Some(next) = plan.next_untried(tried_mask) {
        return RouterDecision::Escalate { next };
    }

    let usable: Vec<&RouteEvidence> = GroundRoute::ALL
        .iter()
        .filter_map(|r| best_of(*r))
        .filter(|e| e.available && e.candidate_count > 0)
        .collect();
    // Rute yang tersedia tetapi menghasilkan 0 kandidat adalah
    // keyakinan rendah, bukan "tidak ada rute": NoRouteAvailable
    // hanya bila benar-benar tidak ada rute yang jalan.
    let any_available = GroundRoute::ALL
        .iter()
        .filter_map(|r| best_of(*r))
        .any(|e| e.available);
    // Skor bukti tidak tersedia/kosong bukan sinyal: tidak boleh
    // menggelembungkan best_milli pada keputusan Ask.
    let best = usable.iter().map(|e| e.best_milli()).max().unwrap_or(0);
    let ambiguous = usable.iter().any(|e| {
        e.candidate_count > 1
            && e.best_milli() >= ACCEPT_SCORE_MILLI
            && e.margin_milli() < ACCEPT_MARGIN_MILLI
    });
    let reason = if !any_available {
        AskReason::NoRouteAvailable
    } else if ambiguous {
        AskReason::Ambiguous
    } else {
        AskReason::LowConfidence
    };
    RouterDecision::Ask {
        reason,
        best_milli: best,
    }
}

/// Persegi kandidat (koordinat layar penuh, half-open).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct CandidateRect {
    pub x: i32,
    pub y: i32,
    pub w: u32,
    pub h: u32,
}

impl CandidateRect {
    fn area(self) -> u64 {
        u64::from(self.w) * u64::from(self.h)
    }

    fn iou_permille(self, other: CandidateRect) -> u32 {
        let left = i64::from(self.x).max(i64::from(other.x));
        let top = i64::from(self.y).max(i64::from(other.y));
        let right =
            (i64::from(self.x) + i64::from(self.w)).min(i64::from(other.x) + i64::from(other.w));
        let bottom =
            (i64::from(self.y) + i64::from(self.h)).min(i64::from(other.y) + i64::from(other.h));
        if right <= left || bottom <= top {
            return 0;
        }
        let inter = ((right - left) * (bottom - top)) as u64;
        let union = self.area() + other.area() - inter;
        if union == 0 {
            0
        } else {
            ((inter as u128 * 1000) / union as u128) as u32
        }
    }
}

/// Satu kandidat elemen dari satu jalur. `semantic` adalah hash
/// identitas (label+peran) dari lapisan pemanggil; dua kandidat
/// hanya digabung bila tempat DAN identitasnya cocok — dua tombol
/// "Hapus" bersebelahan tidak boleh melebur jadi satu.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Candidate {
    pub route: GroundRoute,
    pub semantic: u64,
    pub score_milli: u16,
    pub rect: CandidateRect,
}

/// Gabung kandidat antar-jalur: yang menunjuk elemen sama
/// (IoU >= [`DUPLICATE_IOU_PERMILLE`] dan `semantic` sama) dilebur
/// jadi satu dengan skor tertinggi + bonus lintas jalur, supaya
/// duplikat tidak dihitung sebagai saingan yang menggerus margin.
/// Hasil ditulis ke array tetap `out`; mengembalikan
/// (jumlah kandidat hasil, jumlah yang dilebur). Kandidat melebihi
/// kapasitas diabaikan sesudah yang terkuat diproses lebih dulu —
/// pemanggil mengurutkan menurun menurut skor.
pub fn merge_candidates(
    input: &[Candidate],
    out: &mut [Option<Candidate>; MAX_MERGED_CANDIDATES],
) -> (usize, usize) {
    for slot in out.iter_mut() {
        *slot = None;
    }
    let mut len = 0usize;
    let mut merged = 0usize;
    // Bonus lintas jalur hanya sekali per elemen: duplikat laporan
    // yang sama berulang tidak boleh menaikkan skor terus-menerus.
    let mut bonused = [false; MAX_MERGED_CANDIDATES];
    for cand in input {
        let cand = &Candidate {
            score_milli: cand.score_milli.min(1000),
            ..*cand
        };
        let mut absorbed = false;
        for (slot_idx, slot) in out[..len].iter_mut().enumerate() {
            let existing = slot.expect("di bawah len selalu terisi");
            if existing.semantic == cand.semantic
                && existing.rect.iou_permille(cand.rect) >= DUPLICATE_IOU_PERMILLE
            {
                let cross_route = existing.route != cand.route;
                let base = existing.score_milli.min(1000).max(cand.score_milli);
                // Bonus lintas rute hanya bila kedua rute sama-sama
                // memberi sinyal berarti (>= 500): rute lemah yang
                // kebetulan menunjuk tempat sama tidak menaikkan
                // keyakinan rute kuat, dan sebaliknya.
                let both_strong = existing.score_milli.min(1000) >= 500 && cand.score_milli >= 500;
                let bonus = if cross_route && both_strong && !bonused[slot_idx] {
                    bonused[slot_idx] = true;
                    CROSS_ROUTE_BONUS_MILLI
                } else {
                    0
                };
                // Koordinat jalur termurah dipertahankan (paling persis).
                let (route, rect) = if cand.route < existing.route {
                    (cand.route, cand.rect)
                } else {
                    (existing.route, existing.rect)
                };
                *slot = Some(Candidate {
                    route,
                    semantic: existing.semantic,
                    score_milli: base.saturating_add(bonus).min(1000),
                    rect,
                });
                merged += 1;
                absorbed = true;
                break;
            }
        }
        if !absorbed && len < MAX_MERGED_CANDIDATES {
            out[len] = Some(*cand);
            len += 1;
        }
    }
    (len, merged)
}

/// Skor akhir kandidat hasil gabungan sebagai bukti satu jalur
/// semu: (terbaik, kedua, jumlah). Margin dihitung sesudah
/// deduplikasi — urutan yang benar.
pub fn merged_scores(
    merged: &[Option<Candidate>; MAX_MERGED_CANDIDATES],
    len: usize,
) -> (u16, u16, u16) {
    let mut best = 0u16;
    let mut second = 0u16;
    let mut count = 0usize;
    for cand in merged[..len.min(MAX_MERGED_CANDIDATES)].iter().flatten() {
        count += 1;
        let score = cand.score_milli.min(1000);
        if score > best {
            second = best;
            best = score;
        } else if score > second {
            second = score;
        }
    }
    (best, second, count.min(u16::MAX as usize) as u16)
}

/// Keyakinan gabungan = yang terlemah antara keyakinan semantik
/// (elemen ini memang yang dimaksud) dan lokalisasi (koordinatnya
/// benar). Rata-rata menyembunyikan sisi yang rapuh.
pub fn combined_confidence(semantic_milli: u16, localization_milli: u16) -> u16 {
    semantic_milli.min(localization_milli).min(1000)
}

/// Penghematan biaya (permille) keputusan ini dibanding strategi
/// selalu-visual: 1000 = gratis, 0 = sama mahal, negatif tidak
/// mungkin (dibatasi 0). Biaya visual saja = 8 satuan.
pub fn savings_vs_visual_permille(cost_units: u32) -> u32 {
    let visual = GroundRoute::VisualCropZoom.cost_units();
    if cost_units >= visual {
        0
    } else {
        (visual - cost_units) * 1000 / visual
    }
}
