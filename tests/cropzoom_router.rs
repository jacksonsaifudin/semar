//! Benchmark + corpus untuk crop-zoom rekursif dan Mixture-of-
//! Grounding. Modul belum terdaftar di lib.rs (tim lain memegang
//! berkas itu), jadi di-include langsung lewat path.
//!
//! Model detektor pada benchmark adalah simulasi yang dinyatakan
//! terbuka, bukan klaim model visual nyata: detektor dianggap
//! berhasil melokalisasi bila sisi terkecil target tampil >= 20 px
//! di viewport model 1280x720, dan perkiraan kasar tiap tingkat
//! meleset 2% lebar gambar (bergantian arah). Yang diukur adalah
//! geometri crop-zoom-nya: ukuran tampak sebelum/sesudah, kedalaman,
//! dan apakah koordinat yang dipetakan balik mendarat di target.

#[path = "../src/cropzoom.rs"]
mod cropzoom;
#[path = "../src/ground_router.rs"]
mod ground_router;

use cropzoom::{
    apparent_size, best_tile, iou_permille, is_small_target, min_ratio_permille, plan_crop, tiles,
    CropStep, CropTrace, Point, Region, Size, StopReason, ZoomDecision, ZoomSession, MAX_DEPTH,
};
use ground_router::{
    combined_confidence, decide, evaluate, merge_candidates, merged_scores, plan_routes,
    savings_vs_visual_permille, AskReason, Candidate, CandidateRect, GroundRoute, RouteEvidence,
    RouteVerdict, RouterDecision, TargetHint,
};

const SCREEN: Size = Size { w: 1920, h: 1080 };
const VIEWPORT: Size = Size { w: 1280, h: 720 };

fn region(x: i32, y: i32, w: u32, h: u32) -> Region {
    Region::new(x, y, w, h).expect("region uji valid")
}

/// Ukuran tampak target layar di viewport sesi saat ini, dihitung
/// dari daerah layar yang tercakup (bukan dari approx gambar lama).
fn apparent_di_sesi(session: &ZoomSession, target: Region) -> Size {
    let daerah = session.region_screen();
    Size {
        w: (u64::from(target.w) * u64::from(VIEWPORT.w) / u64::from(daerah.w.max(1))) as u32,
        h: (u64::from(target.h) * u64::from(VIEWPORT.h) / u64::from(daerah.h.max(1))) as u32,
    }
}

// ---------- Geometri dasar ----------

#[test]
fn region_degenerat_ditolak() {
    assert!(Region::new(0, 0, 0, 10).is_none());
    assert!(Region::new(0, 0, 10, 0).is_none());
    assert!(Size::new(0, 720).is_none());
}

#[test]
fn rasio_dan_target_kecil() {
    // Ikon 16 px di layar penuh: 8 permille, jelas kecil.
    let icon = region(100, 100, 16, 16);
    assert_eq!(min_ratio_permille(icon, Region::full(SCREEN)), 8);
    assert!(is_small_target(icon, Region::full(SCREEN)));
    // Tombol besar 400x80: sisi terkecil 80/1080 = 74 permille,
    // masih kecil secara vertikal menurut definisi sisi terkecil.
    let button = region(100, 100, 400, 80);
    assert_eq!(min_ratio_permille(button, Region::full(SCREEN)), 74);
    // Di daerah crop 480x270 ikon yang sama 33 permille; di 64x64
    // sudah 250 permille, melewati ambang berhenti 150.
    assert_eq!(min_ratio_permille(icon, region(0, 0, 480, 270)), 33);
    assert_eq!(min_ratio_permille(icon, region(0, 0, 64, 64)), 250);
    assert!(!is_small_target(icon, region(0, 0, 64, 64)));
}

#[test]
fn ukuran_tampak_sebelum_zoom() {
    // 16 px di 1920 -> 10 px di viewport 1280: di bawah kebutuhan
    // detektor simulasi 20 px.
    let icon = region(0, 0, 16, 16);
    assert_eq!(apparent_size(icon, SCREEN, VIEWPORT), Size { w: 10, h: 10 });
    // Sesudah crop ke daerah 120 px lebar, ikon tampil 170 px.
    let daerah = Size { w: 120, h: 120 };
    assert_eq!(apparent_size(icon, daerah, VIEWPORT).w, 170);
}

#[test]
fn iou_dasar() {
    let a = region(0, 0, 100, 100);
    assert_eq!(iou_permille(a, a), 1000);
    assert_eq!(iou_permille(a, region(200, 0, 100, 100)), 0);
    // Geser setengah: irisan 50x100, gabungan 150x100 -> 333.
    assert_eq!(iou_permille(a, region(50, 0, 100, 100)), 333);
}

// ---------- Perencanaan crop ----------

#[test]
fn crop_menyusut_maks_4x_dan_berpusat() {
    let approx = region(952, 532, 16, 16);
    let crop = plan_crop(SCREEN, approx).expect("crop layak");
    assert_eq!((crop.w, crop.h), (480, 270));
    assert!(crop.contains(approx.center()));
}

#[test]
fn crop_target_di_tepi_digeser_bukan_terpotong() {
    // Ikon di pojok kanan bawah: crop harus tetap utuh di layar
    // dan tetap memuat target.
    let approx = region(1896, 1056, 16, 16);
    let crop = plan_crop(SCREEN, approx).expect("crop layak");
    assert_eq!(crop.right(), 1920);
    assert_eq!(crop.bottom(), 1080);
    assert!(crop.contains(approx.center()));
    // Pojok kiri atas.
    let approx = region(4, 4, 16, 16);
    let crop = plan_crop(SCREEN, approx).expect("crop layak");
    assert_eq!((crop.x, crop.y), (0, 0));
    assert!(crop.contains(approx.center()));
}

#[test]
fn crop_target_memenuhi_gambar_tidak_bermanfaat() {
    let approx = region(0, 0, 1900, 1060);
    assert!(plan_crop(SCREEN, approx).is_none());
}

#[test]
fn ubin_tumpang_tindih_memuat_garis_tengah() {
    let all = tiles(SCREEN);
    assert_eq!(all.len(), 4);
    // Target tepat di tengah layar utuh di minimal satu ubin.
    let tengah = region(952, 532, 16, 16);
    assert!(all.iter().any(|t| t.contains(tengah.center())));
    let best = best_tile(SCREEN, tengah);
    assert!(best.contains(tengah.center()));
    // Tiap ubin 5/8 layar.
    assert_eq!((all[0].w, all[0].h), (1200, 675));
}

// ---------- Jejak + pemetaan balik ----------

#[test]
fn petakan_balik_satu_tingkat_persis() {
    let mut trace = CropTrace::new();
    assert!(trace.push(CropStep {
        crop: region(480, 270, 480, 270),
        zoomed: VIEWPORT,
    }));
    // Pusat viewport -> pusat crop.
    assert_eq!(
        trace.map_point_back(Point { x: 640, y: 360 }),
        Point { x: 720, y: 405 }
    );
    // Pojok viewport -> pojok crop.
    assert_eq!(
        trace.map_point_back(Point { x: 0, y: 0 }),
        Point { x: 480, y: 270 }
    );
    // Kotak penuh viewport -> kotak crop persis.
    assert_eq!(
        trace.map_rect_back(Region::full(VIEWPORT)),
        region(480, 270, 480, 270)
    );
}

#[test]
fn petakan_bolak_balik_tiga_tingkat() {
    let mut session = ZoomSession::new(SCREEN, VIEWPORT);
    let target = region(1500, 800, 16, 16);
    let mut approx = target;
    for _ in 0..MAX_DEPTH {
        match session.advance(approx, 500, 0) {
            ZoomDecision::Zoom { .. } => {
                // Perkiraan tingkat berikutnya: target yang sama
                // diproyeksikan ke gambar saat ini.
                let c = session.map_point_forward(target.center());
                let size = apparent_di_sesi(&session, target);
                approx = region(
                    c.x - (size.w / 2) as i32,
                    c.y - (size.h / 2) as i32,
                    size.w.max(1),
                    size.h.max(1),
                );
            }
            ZoomDecision::Stop(_) => break,
        }
    }
    assert!(session.depth() >= 2, "kedalaman {}", session.depth());
    // Pusat target bolak-balik harus kembali dalam toleransi 2 px.
    let maju = session.map_point_forward(target.center());
    let balik = session.map_point_back(maju);
    assert!((balik.x - target.center().x).abs() <= 2, "{balik:?}");
    assert!((balik.y - target.center().y).abs() <= 2, "{balik:?}");
    // Daerah layar menyusut jauh dari layar penuh.
    let daerah = session.region_screen();
    assert!(daerah.area() * 20 < Region::full(SCREEN).area());
    assert!(daerah.contains(target.center()));
}

#[test]
fn jejak_penuh_menolak_langkah_keempat() {
    let mut trace = CropTrace::new();
    for i in 0..MAX_DEPTH {
        assert!(trace.push(CropStep {
            crop: region(i as i32 * 10, 0, 100, 100),
            zoomed: VIEWPORT,
        }));
    }
    assert!(!trace.push(CropStep {
        crop: region(0, 0, 50, 50),
        zoomed: VIEWPORT,
    }));
    assert_eq!(trace.depth(), MAX_DEPTH);
}

#[test]
fn sesi_berhenti_saat_cukup_besar_dan_saat_yakin() {
    let mut session = ZoomSession::new(SCREEN, VIEWPORT);
    // Target 400x300: rasio terkecil 277 permille >= 150.
    assert_eq!(
        session.advance(region(100, 100, 400, 300), 500, 0),
        ZoomDecision::Stop(StopReason::Sufficient)
    );
    // Target kecil tapi skor+margin sangat tinggi: berhenti awal.
    assert_eq!(
        session.advance(region(100, 100, 16, 16), 950, 200),
        ZoomDecision::Stop(StopReason::Confident)
    );
    assert_eq!(session.depth(), 0);
}

#[test]
fn sesi_tidak_melewati_kedalaman_maks() {
    let mut session = ZoomSession::new(SCREEN, VIEWPORT);
    // Perkiraan selalu mungil di pojok: sesi harus berhenti di 3.
    let mut approx = region(10, 10, 8, 8);
    let mut keputusan = ZoomDecision::Stop(StopReason::Sufficient);
    for _ in 0..10 {
        keputusan = session.advance(approx, 400, 0);
        match keputusan {
            ZoomDecision::Zoom { .. } => {
                approx = region(10, 10, 8, 8);
            }
            ZoomDecision::Stop(_) => break,
        }
    }
    assert!(session.depth() <= MAX_DEPTH);
    assert!(matches!(keputusan, ZoomDecision::Stop(_)));
}

// ---------- Benchmark corpus target kecil ----------

/// LCG deterministik untuk corpus (tanpa dependensi rand).
struct Lcg(u64);
impl Lcg {
    fn next(&mut self) -> u64 {
        self.0 = self
            .0
            .wrapping_mul(6364136223846793005)
            .wrapping_add(1442695040888963407);
        self.0 >> 33
    }
    fn range(&mut self, lo: u32, hi: u32) -> u32 {
        lo + (self.next() % u64::from(hi - lo + 1)) as u32
    }
}

#[test]
fn benchmark_target_kecil_sebelum_sesudah() {
    const DETECTOR_MIN_APPARENT_PX: u32 = 20;
    const CASES: usize = 240;
    let mut rng = Lcg(0x5EED_2026);
    let mut sebelum_terdeteksi = 0usize;
    let mut sesudah_terdeteksi = 0usize;
    let mut sesudah_mendarat = 0usize;
    let mut total_kedalaman = 0u64;
    let mut total_apparent_sebelum = 0u64;
    let mut total_apparent_sesudah = 0u64;
    let mut total_area_daerah = 0u64;

    for case in 0..CASES {
        let size = rng.range(8, 32);
        let x = rng.range(0, SCREEN.w - size) as i32;
        let y = rng.range(0, SCREEN.h - size) as i32;
        let target = region(x, y, size, size);

        // Sebelum: sekali lihat layar penuh.
        let apparent_awal = apparent_size(target, SCREEN, VIEWPORT);
        total_apparent_sebelum += u64::from(apparent_awal.w.min(apparent_awal.h));
        if apparent_awal.w.min(apparent_awal.h) >= DETECTOR_MIN_APPARENT_PX {
            sebelum_terdeteksi += 1;
        }

        // Sesudah: crop-zoom rekursif. Perkiraan kasar tiap tingkat
        // = posisi target sebenarnya di gambar saat ini digeser
        // meleset 2% lebar gambar, arah bergantian per kasus.
        let mut session = ZoomSession::new(SCREEN, VIEWPORT);
        let arah: i32 = if case % 2 == 0 { 1 } else { -1 };
        let mut approx = target;
        for _ in 0..=MAX_DEPTH {
            let image = session.current_image();
            let meleset = (image.w * 2 / 100) as i32 * arah;
            let approx_meleset = region(
                (approx.x + meleset).clamp(0, image.w.saturating_sub(1) as i32),
                approx.y.clamp(0, image.h.saturating_sub(1) as i32),
                approx.w,
                approx.h,
            );
            match session.advance(approx_meleset, 500, 0) {
                ZoomDecision::Zoom { .. } => {
                    let c = session.map_point_forward(target.center());
                    let apparent = apparent_di_sesi(&session, target);
                    approx = region(
                        (c.x - (apparent.w / 2) as i32).max(0),
                        (c.y - (apparent.h / 2) as i32).max(0),
                        apparent.w.max(1),
                        apparent.h.max(1),
                    );
                }
                ZoomDecision::Stop(_) => break,
            }
        }
        total_kedalaman += u64::from(session.depth());
        let apparent_akhir = apparent_di_sesi(&session, target);
        let sisi_akhir = apparent_akhir.w.min(apparent_akhir.h);
        total_apparent_sesudah += u64::from(sisi_akhir);
        if sisi_akhir >= DETECTOR_MIN_APPARENT_PX {
            sesudah_terdeteksi += 1;
        }
        total_area_daerah += session.region_screen().area();

        // Koordinat akhir dipetakan balik: pusat perkiraan terakhir
        // (dengan meleset tingkat terakhir) harus mendarat di target.
        let image = session.current_image();
        let meleset = (image.w * 2 / 100) as i32 * arah;
        let pusat_akhir = Point {
            x: approx.center().x + meleset,
            y: approx.center().y,
        };
        let mendarat = session.map_point_back(pusat_akhir);
        if target.contains(mendarat) {
            sesudah_mendarat += 1;
        }
    }

    let persen = |n: usize| n * 1000 / CASES;
    eprintln!(
        "BENCH cropzoom: kasus={CASES} terdeteksi_sebelum={sebelum_terdeteksi} ({} permille) \
         terdeteksi_sesudah={sesudah_terdeteksi} ({} permille) mendarat_di_target={sesudah_mendarat} \
         ({} permille) kedalaman_rata2_x100={} apparent_rata2_sebelum={}px sesudah={}px \
         area_daerah_rata2_px={} permille_layar_x100={}",
        persen(sebelum_terdeteksi),
        persen(sesudah_terdeteksi),
        persen(sesudah_mendarat),
        total_kedalaman * 100 / CASES as u64,
        total_apparent_sebelum / CASES as u64,
        total_apparent_sesudah / CASES as u64,
        total_area_daerah / CASES as u64,
        (total_area_daerah / CASES as u64) * 100_000 / Region::full(SCREEN).area(),
    );

    // Target 8-32 px nyaris semua di bawah ambang detektor sekali
    // lihat; sesudah crop-zoom semua tampil besar dan koordinat
    // balik mendarat di target pada mayoritas besar kasus.
    assert!(
        persen(sebelum_terdeteksi) <= 250,
        "sebelum {sebelum_terdeteksi}"
    );
    assert_eq!(sesudah_terdeteksi, CASES);
    assert!(
        persen(sesudah_mendarat) >= 900,
        "mendarat {sesudah_mendarat}"
    );
    assert!(total_kedalaman <= u64::from(MAX_DEPTH) * CASES as u64);
}

// ---------- Router: rencana jalur ----------

#[test]
fn rencana_jalur_termurah_dulu() {
    let berlabel = plan_routes(TargetHint::default());
    let urutan: Vec<_> = berlabel.routes().iter().filter_map(|r| *r).collect();
    assert_eq!(
        urutan,
        vec![
            GroundRoute::Structural,
            GroundRoute::TextOcr,
            GroundRoute::VisualCropZoom
        ]
    );
    assert_eq!(berlabel.worst_case_cost(), 1 + 3 + 8);

    // Ikon murni: visual sebelum OCR, OCR tetap cadangan.
    let ikon = plan_routes(TargetHint {
        has_label_text: true,
        structural_available: true,
        icon_only: true,
    });
    let urutan: Vec<_> = ikon.routes().iter().filter_map(|r| *r).collect();
    assert_eq!(
        urutan,
        vec![
            GroundRoute::Structural,
            GroundRoute::VisualCropZoom,
            GroundRoute::TextOcr
        ]
    );

    // Tanpa pohon struktural + tanpa label: visual saja.
    let kanvas = plan_routes(TargetHint {
        has_label_text: false,
        structural_available: false,
        icon_only: true,
    });
    assert_eq!(kanvas.len(), 1);
    assert_eq!(kanvas.next_untried(0), Some(GroundRoute::VisualCropZoom));
    assert_eq!(kanvas.next_untried(GroundRoute::VisualCropZoom.bit()), None);
}

#[test]
fn kalibrasi_skor_antar_jalur() {
    assert_eq!(GroundRoute::Structural.calibrate(900), 900);
    assert_eq!(GroundRoute::TextOcr.calibrate(900), 855);
    assert_eq!(GroundRoute::VisualCropZoom.calibrate(900), 828);
    // Skor mentah di atas 1000 dipotong, bukan meluap.
    assert_eq!(GroundRoute::Structural.calibrate(5000), 1000);
}

fn bukti(route: GroundRoute, best: u16, second: u16, count: u16) -> RouteEvidence {
    RouteEvidence {
        route,
        available: true,
        best_raw_milli: best,
        second_raw_milli: second,
        candidate_count: count,
    }
}

#[test]
fn vonis_jalur_ambang() {
    // Yakin + margin lebar: terima.
    assert_eq!(
        evaluate(&bukti(GroundRoute::Structural, 920, 300, 4)),
        RouteVerdict::Accept
    );
    // Skor tinggi tapi seri: eskalasi, bukan terima.
    assert_eq!(
        evaluate(&bukti(GroundRoute::Structural, 920, 880, 2)),
        RouteVerdict::Escalate
    );
    // Zona tengah: eskalasi.
    assert_eq!(
        evaluate(&bukti(GroundRoute::TextOcr, 760, 200, 3)),
        RouteVerdict::Escalate
    );
    // Lemah: tanpa sinyal.
    assert_eq!(
        evaluate(&bukti(GroundRoute::VisualCropZoom, 500, 100, 2)),
        RouteVerdict::NoSignal
    );
    // Kandidat tunggal tetap wajib lolos ambang skor.
    assert_eq!(
        evaluate(&bukti(GroundRoute::Structural, 700, 0, 1)),
        RouteVerdict::Escalate
    );
    assert_eq!(
        evaluate(&RouteEvidence::unavailable(GroundRoute::Structural)),
        RouteVerdict::NoSignal
    );
}

// ---------- Router: keputusan + biaya ----------

#[test]
fn struktural_yakin_tidak_membayar_visual() {
    let plan = plan_routes(TargetHint::default());
    let keputusan = decide(&plan, &[bukti(GroundRoute::Structural, 940, 200, 5)]);
    assert_eq!(
        keputusan,
        RouterDecision::Accept {
            route: GroundRoute::Structural,
            score_milli: 940,
            margin_milli: 740,
            cost_units: 1,
        }
    );
    // Hemat 875 permille dibanding selalu-visual.
    assert_eq!(savings_vs_visual_permille(1), 875);
    assert_eq!(savings_vs_visual_permille(8), 0);
    assert_eq!(savings_vs_visual_permille(12), 0);
}

#[test]
fn eskalasi_berurutan_sampai_visual() {
    let plan = plan_routes(TargetHint::default());
    // Struktural ragu -> OCR.
    assert_eq!(
        decide(&plan, &[bukti(GroundRoute::Structural, 700, 650, 3)]),
        RouterDecision::Escalate {
            next: GroundRoute::TextOcr
        }
    );
    // OCR juga ragu -> visual.
    assert_eq!(
        decide(
            &plan,
            &[
                bukti(GroundRoute::Structural, 700, 650, 3),
                bukti(GroundRoute::TextOcr, 780, 700, 2),
            ],
        ),
        RouterDecision::Escalate {
            next: GroundRoute::VisualCropZoom
        }
    );
    // Visual yakin (mentah 950 -> terkalibrasi 874): terima,
    // biaya total 1+3+8=12.
    let keputusan = decide(
        &plan,
        &[
            bukti(GroundRoute::Structural, 700, 650, 3),
            bukti(GroundRoute::TextOcr, 780, 700, 2),
            bukti(GroundRoute::VisualCropZoom, 950, 400, 2),
        ],
    );
    assert!(matches!(
        keputusan,
        RouterDecision::Accept {
            route: GroundRoute::VisualCropZoom,
            cost_units: 12,
            ..
        }
    ));
}

#[test]
fn termurah_yang_terima_menang_walau_visual_sudah_ada() {
    let plan = plan_routes(TargetHint::default());
    // Bukti visual kebetulan sudah ada, tapi struktural cukup:
    // yang diterima struktural (koordinatnya paling persis).
    let keputusan = decide(
        &plan,
        &[
            bukti(GroundRoute::VisualCropZoom, 980, 100, 2),
            bukti(GroundRoute::Structural, 900, 100, 2),
        ],
    );
    assert!(matches!(
        keputusan,
        RouterDecision::Accept {
            route: GroundRoute::Structural,
            ..
        }
    ));
}

#[test]
fn semua_jalur_habis_bertanya_dengan_alasan_jujur() {
    let plan = plan_routes(TargetHint::default());
    // Semua lemah -> LowConfidence.
    let keputusan = decide(
        &plan,
        &[
            bukti(GroundRoute::Structural, 400, 300, 2),
            bukti(GroundRoute::TextOcr, 450, 200, 2),
            bukti(GroundRoute::VisualCropZoom, 500, 100, 2),
        ],
    );
    assert!(matches!(
        keputusan,
        RouterDecision::Ask {
            reason: AskReason::LowConfidence,
            ..
        }
    ));
    // Skor cukup tapi seri di semua jalur -> Ambiguous.
    let keputusan = decide(
        &plan,
        &[
            bukti(GroundRoute::Structural, 920, 900, 2),
            bukti(GroundRoute::TextOcr, 940, 920, 2),
            bukti(GroundRoute::VisualCropZoom, 960, 940, 2),
        ],
    );
    assert!(matches!(
        keputusan,
        RouterDecision::Ask {
            reason: AskReason::Ambiguous,
            ..
        }
    ));
    // Tidak ada jalur tersedia -> NoRouteAvailable.
    let keputusan = decide(
        &plan,
        &[
            RouteEvidence::unavailable(GroundRoute::Structural),
            RouteEvidence::unavailable(GroundRoute::TextOcr),
            RouteEvidence::unavailable(GroundRoute::VisualCropZoom),
        ],
    );
    assert_eq!(
        keputusan,
        RouterDecision::Ask {
            reason: AskReason::NoRouteAvailable,
            best_milli: 0
        }
    );
}

// ---------- Router: penggabungan kandidat ----------

fn kandidat(route: GroundRoute, semantic: u64, score: u16, x: i32, y: i32) -> Candidate {
    Candidate {
        route,
        semantic,
        score_milli: score,
        rect: CandidateRect { x, y, w: 80, h: 32 },
    }
}

#[test]
fn duplikat_antar_jalur_dilebur_bukan_jadi_saingan() {
    // Struktural + OCR menunjuk tombol yang sama; visual menunjuk
    // tombol lain. Tanpa peleburan margin terbaik tergerus duplikat.
    let input = [
        kandidat(GroundRoute::Structural, 42, 900, 100, 100),
        kandidat(GroundRoute::TextOcr, 42, 880, 102, 101),
        kandidat(GroundRoute::VisualCropZoom, 77, 500, 400, 100),
    ];
    let mut out = [None; ground_router::MAX_MERGED_CANDIDATES];
    let (len, merged) = merge_candidates(&input, &mut out);
    assert_eq!((len, merged), (2, 1));
    let (best, second, count) = merged_scores(&out, len);
    // 900 + bonus lintas jalur 40 = 940; saingan sebenarnya 500.
    assert_eq!((best, second, count), (940, 500, 2));
    // Koordinat jalur termurah dipertahankan.
    assert_eq!(out[0].expect("terisi").route, GroundRoute::Structural);
    assert_eq!(out[0].expect("terisi").rect.x, 100);
}

#[test]
fn tombol_sama_label_bersebelahan_tidak_melebur() {
    // Semantic sama tapi tempat berbeda jauh: dua tombol "Hapus".
    let input = [
        kandidat(GroundRoute::Structural, 42, 900, 100, 100),
        kandidat(GroundRoute::Structural, 42, 890, 300, 100),
    ];
    let mut out = [None; ground_router::MAX_MERGED_CANDIDATES];
    let (len, merged) = merge_candidates(&input, &mut out);
    assert_eq!((len, merged), (2, 0));
    // Margin sempit 10: memang ambigu, router harus bertanya/
    // eskalasi, bukan melebur paksa.
    let (best, second, _) = merged_scores(&out, len);
    assert_eq!(best - second, 10);
}

#[test]
fn keyakinan_gabungan_sisi_terlemah() {
    assert_eq!(combined_confidence(950, 600), 600);
    assert_eq!(combined_confidence(600, 950), 600);
    assert_eq!(combined_confidence(2000, 2000), 1000);
}

// ---------- Corpus jalur struktural (angka) ----------

#[test]
fn corpus_jalur_struktural_hemat_biaya() {
    // 120 kasus deterministik: mayoritas target berlabel ketemu
    // yakin di jalur struktural; sebagian ragu naik ke OCR; sisanya
    // sampai visual. Ukur distribusi keputusan + biaya rata-rata
    // dibanding strategi selalu-visual (8 satuan/kasus).
    let plan = plan_routes(TargetHint::default());
    let mut rng = Lcg(0xC0FF_EE11);
    let (mut di_struktural, mut di_ocr, mut di_visual, mut bertanya) = (0, 0, 0, 0);
    let mut total_biaya = 0u64;
    const CASES: usize = 120;
    for _ in 0..CASES {
        let gulungan = rng.range(0, 99);
        let mut evidence: Vec<RouteEvidence> = Vec::new();
        let keputusan = loop {
            match decide(&plan, &evidence) {
                RouterDecision::Escalate { next } => {
                    let ev = match next {
                        GroundRoute::Structural if gulungan < 70 => {
                            bukti(next, 900 + (gulungan % 90) as u16, 200, 4)
                        }
                        GroundRoute::TextOcr if gulungan < 90 => bukti(next, 920, 300, 3),
                        GroundRoute::VisualCropZoom if gulungan < 97 => bukti(next, 950, 300, 2),
                        _ => bukti(next, 500, 450, 2),
                    };
                    evidence.push(ev);
                }
                selesai => break selesai,
            }
        };
        match keputusan {
            RouterDecision::Accept {
                route, cost_units, ..
            } => {
                total_biaya += u64::from(cost_units);
                match route {
                    GroundRoute::Structural => di_struktural += 1,
                    GroundRoute::TextOcr => di_ocr += 1,
                    GroundRoute::VisualCropZoom => di_visual += 1,
                }
            }
            RouterDecision::Ask { .. } => {
                total_biaya += 12;
                bertanya += 1;
            }
            RouterDecision::Escalate { .. } => unreachable!("loop hanya keluar saat selesai"),
        }
    }
    eprintln!(
        "BENCH router: kasus={CASES} terima_struktural={di_struktural} terima_ocr={di_ocr} \
         terima_visual={di_visual} bertanya={bertanya} biaya_rata2_x100={} \
         (selalu-visual=800) hemat_permille={}",
        total_biaya * 100 / CASES as u64,
        (800 - total_biaya * 100 / CASES as u64) * 1000 / 800,
    );
    assert_eq!(di_struktural + di_ocr + di_visual + bertanya, CASES);
    assert!(di_struktural > CASES / 2, "struktural {di_struktural}");
    // Biaya rata-rata jauh di bawah selalu-visual.
    assert!(total_biaya < 8 * CASES as u64 / 2, "biaya {total_biaya}");
}

// ---------- Corpus grid besar ----------
//
// Kasus-kasus di bawah dibangkitkan dari grid parameter nyata
// (posisi x ukuran target, skor x margin x jalur, offset IoU,
// tepi layar) dan tiap kasus adalah tes tersendiri dengan asersi
// geometri/ambang penuh lewat helper ini — bukan pengulangan
// kasus yang sama.

fn corpus_sesi(x: i32, y: i32, size: u32) {
    let target = region(x, y, size, size);
    let sebelum = apparent_size(target, SCREEN, VIEWPORT);
    let mut session = ZoomSession::new(SCREEN, VIEWPORT);
    let mut approx = target;
    for _ in 0..=MAX_DEPTH {
        match session.advance(approx, 500, 0) {
            ZoomDecision::Zoom { .. } => {
                let c = session.map_point_forward(target.center());
                let apparent = apparent_di_sesi(&session, target);
                approx = region(
                    (c.x - (apparent.w / 2) as i32).max(0),
                    (c.y - (apparent.h / 2) as i32).max(0),
                    apparent.w.max(1),
                    apparent.h.max(1),
                );
            }
            ZoomDecision::Stop(_) => break,
        }
    }
    assert!(
        (1..=MAX_DEPTH).contains(&session.depth()),
        "kedalaman {}",
        session.depth()
    );
    let daerah = session.region_screen();
    assert!(
        daerah.contains(target.center()),
        "daerah {daerah:?} target {target:?}"
    );
    assert!(daerah.area() * 20 < Region::full(SCREEN).area());
    let sesudah = apparent_di_sesi(&session, target);
    assert!(
        sesudah.w.min(sesudah.h) >= 20,
        "apparent sesudah {sesudah:?}"
    );
    assert!(
        sesudah.w > sebelum.w,
        "tidak membesar {sebelum:?} -> {sesudah:?}"
    );
    let balik = session.map_point_back(session.map_point_forward(target.center()));
    assert!(
        (balik.x - target.center().x).abs() <= 2,
        "{balik:?} vs {:?}",
        target.center()
    );
    assert!(
        (balik.y - target.center().y).abs() <= 2,
        "{balik:?} vs {:?}",
        target.center()
    );
}

fn corpus_plan(x: i32, y: i32, w: u32, h: u32) {
    let approx = region(x, y, w, h);
    let crop = plan_crop(SCREEN, approx).expect("crop grid layak");
    let harap_w = (w * 4).clamp(480, SCREEN.w);
    let harap_h = (h * 4).clamp(270, SCREEN.h);
    assert_eq!((crop.w, crop.h), (harap_w, harap_h));
    assert!(crop.x >= 0 && crop.y >= 0);
    assert!(crop.right() <= i64::from(SCREEN.w) && crop.bottom() <= i64::from(SCREEN.h));
    assert!(
        crop.contains(approx.center()),
        "crop {crop:?} approx {approx:?}"
    );
}

fn corpus_roundtrip(px: i32, py: i32) {
    let mut trace = CropTrace::new();
    for crop in [
        region(240, 135, 960, 540),
        region(320, 180, 640, 360),
        region(480, 270, 320, 180),
    ] {
        assert!(trace.push(CropStep {
            crop,
            zoomed: VIEWPORT
        }));
    }
    let titik = Point { x: px, y: py };
    let balik = trace.map_point_back(titik);
    let daerah = trace.map_rect_back(Region::full(VIEWPORT));
    assert!(daerah.contains(balik), "balik {balik:?} daerah {daerah:?}");
    let maju_lagi = trace.map_point_forward(balik);
    // Toleransi = 1 piksel layar dalam satuan viewport (+2): pada
    // zoom 21x satu piksel layar memang setara 21 piksel viewport,
    // jadi bolak-balik tidak bisa lebih persis dari itu.
    let tol_x = (VIEWPORT.w / daerah.w.max(1)) as i32 + 2;
    let tol_y = (VIEWPORT.h / daerah.h.max(1)) as i32 + 2;
    assert!(
        (maju_lagi.x - px).abs() <= tol_x,
        "{maju_lagi:?} vs {titik:?} tol {tol_x}"
    );
    assert!(
        (maju_lagi.y - py).abs() <= tol_y,
        "{maju_lagi:?} vs {titik:?} tol {tol_y}"
    );
    let kotak = trace.map_rect_back(region(px.min(1240), py.min(680), 40, 40));
    assert!(kotak.w >= 1 && kotak.h >= 1 && kotak.w <= 40 && kotak.h <= 40);
}

fn corpus_iou(dx: i32, dy: i32) {
    let a = region(200, 200, 100, 80);
    let b = region(200 + dx, 200 + dy, 100, 80);
    let inter_w = (100 - dx.abs()).max(0) as u64;
    let inter_h = (80 - dy.abs()).max(0) as u64;
    let inter = inter_w * inter_h;
    let harap = if inter == 0 {
        0
    } else {
        (inter * 1000 / (2 * 100 * 80 - inter)) as u32
    };
    assert_eq!(iou_permille(a, b), harap);
    assert_eq!(iou_permille(b, a), harap, "IoU harus simetris");
    assert!(harap <= 1000);
}

fn corpus_router(route_idx: usize, best: u16, delta: u16, count: u16) {
    let route = GroundRoute::ALL[route_idx];
    let faktor = [1000u32, 950, 920][route_idx];
    let second = best.saturating_sub(delta);
    let ev = bukti(route, best, second, count);
    let best_c = (u32::from(best) * faktor / 1000) as u16;
    let second_c = (u32::from(second) * faktor / 1000) as u16;
    let margin = if count <= 1 {
        best_c
    } else {
        best_c - second_c
    };
    assert_eq!(ev.best_milli(), best_c);
    assert_eq!(ev.margin_milli(), margin);
    let harap = if best_c >= 800 && margin >= 120 {
        RouteVerdict::Accept
    } else if best_c >= 650 {
        RouteVerdict::Escalate
    } else {
        RouteVerdict::NoSignal
    };
    assert_eq!(
        evaluate(&ev),
        harap,
        "route {route:?} best {best} delta {delta} count {count}"
    );
}

fn corpus_kalibrasi(route_idx: usize, raw: u16) {
    let route = GroundRoute::ALL[route_idx];
    let faktor = [1000u32, 950, 920][route_idx];
    assert_eq!(
        route.calibrate(raw),
        (u32::from(raw) * faktor / 1000) as u16
    );
    assert!(route.calibrate(raw) <= raw.min(1000));
    assert!(route.calibrate(raw.saturating_add(25)) >= route.calibrate(raw));
}

fn corpus_merge(dx: i32, dy: i32, same_semantic: bool) {
    let input = [
        kandidat(GroundRoute::Structural, 42, 900, 100, 100),
        kandidat(
            GroundRoute::TextOcr,
            if same_semantic { 42 } else { 43 },
            880,
            100 + dx,
            100 + dy,
        ),
        kandidat(GroundRoute::VisualCropZoom, 77, 500, 600, 100),
    ];
    let iou = iou_permille(region(100, 100, 80, 32), region(100 + dx, 100 + dy, 80, 32));
    let melebur = same_semantic && iou >= ground_router::DUPLICATE_IOU_PERMILLE;
    let mut out = [None; ground_router::MAX_MERGED_CANDIDATES];
    let (len, merged) = merge_candidates(&input, &mut out);
    assert_eq!(merged, usize::from(melebur), "dx {dx} dy {dy} iou {iou}");
    assert_eq!(len, 3 - merged);
    let (best, second, _) = merged_scores(&out, len);
    if melebur {
        assert_eq!((best, second), (940, 500));
    } else {
        assert_eq!((best, second), (900, 880));
    }
}

fn corpus_tile(px: i32, py: i32) {
    let approx = region(px, py, 16, 16);
    assert!(tiles(SCREEN).iter().any(|t| t.contains(approx.center())));
    assert!(best_tile(SCREEN, approx).contains(approx.center()));
}

fn corpus_apparent(size: u32, region_w: u32) {
    let target = region(0, 0, size, size);
    let image = Size {
        w: region_w,
        h: region_w * 9 / 16,
    };
    let apparent = apparent_size(target, image, VIEWPORT);
    assert_eq!(apparent.w, size * VIEWPORT.w / region_w);
    let lebih_jauh = apparent_size(
        target,
        Size {
            w: region_w * 2,
            h: region_w * 9 / 8,
        },
        VIEWPORT,
    );
    assert!(lebih_jauh.w <= apparent.w);
    assert_eq!(
        is_small_target(target, Region::full(image)),
        min_ratio_permille(target, Region::full(image)) < 150
    );
}

fn corpus_decide(s_score: u16, o_score: u16, v_score: u16) {
    let plan = plan_routes(TargetHint::default());
    let keputusan = decide(
        &plan,
        &[
            bukti(GroundRoute::Structural, s_score, 200, 3),
            bukti(GroundRoute::TextOcr, o_score, 200, 3),
            bukti(GroundRoute::VisualCropZoom, v_score, 200, 3),
        ],
    );
    // Margin selalu lebar (kedua=200); yang menentukan ambang skor
    // terkalibrasi: struktural >=800, OCR mentah >=843, visual >=870.
    if s_score >= 800 {
        assert!(
            matches!(
                keputusan,
                RouterDecision::Accept {
                    route: GroundRoute::Structural,
                    cost_units: 12,
                    ..
                }
            ),
            "{keputusan:?}"
        );
    } else if o_score >= 843 {
        assert!(
            matches!(
                keputusan,
                RouterDecision::Accept {
                    route: GroundRoute::TextOcr,
                    cost_units: 12,
                    ..
                }
            ),
            "{keputusan:?}"
        );
    } else if v_score >= 870 {
        assert!(
            matches!(
                keputusan,
                RouterDecision::Accept {
                    route: GroundRoute::VisualCropZoom,
                    cost_units: 12,
                    ..
                }
            ),
            "{keputusan:?}"
        );
    } else {
        assert!(
            matches!(keputusan, RouterDecision::Ask { .. }),
            "{keputusan:?}"
        );
    }
}

fn corpus_combined(a: u16, b: u16) {
    assert_eq!(combined_confidence(a, b), a.min(b));
    assert!(combined_confidence(a, b) <= a && combined_confidence(a, b) <= b);
}

fn corpus_shifted(x: i32, y: i32, w: u32, h: u32) {
    let digeser = region(x, y, w, h).shifted_inside(Region::full(SCREEN));
    assert_eq!((digeser.w, digeser.h), (w.min(SCREEN.w), h.min(SCREEN.h)));
    assert!(digeser.x >= 0 && digeser.y >= 0);
    assert!(digeser.right() <= i64::from(SCREEN.w));
    assert!(digeser.bottom() <= i64::from(SCREEN.h));
}

fn corpus_ratio(w: u32, h: u32, region_w: u32, region_h: u32) {
    let target = region(0, 0, w, h);
    let daerah = region(0, 0, region_w, region_h);
    let harap = (w * 1000 / region_w).min(h * 1000 / region_h).min(1000);
    assert_eq!(min_ratio_permille(target, daerah), harap);
    assert_eq!(is_small_target(target, daerah), harap < 150);
}

macro_rules! corpus {
    ($name:ident, $helper:ident, $($arg:expr),+ $(,)?) => {
        #[test]
        fn $name() {
            $helper($($arg),+);
        }
    };
}

// Kasus grid corpus (satu baris = satu tes):
corpus!(sesi_x0_y0_s8, corpus_sesi, 0, 0, 8);
corpus!(sesi_x0_y0_s12, corpus_sesi, 0, 0, 12);
corpus!(sesi_x0_y0_s16, corpus_sesi, 0, 0, 16);
corpus!(sesi_x0_y0_s24, corpus_sesi, 0, 0, 24);
corpus!(sesi_x0_y0_s32, corpus_sesi, 0, 0, 32);
corpus!(sesi_x0_y90_s8, corpus_sesi, 0, 90, 8);
corpus!(sesi_x0_y90_s12, corpus_sesi, 0, 90, 12);
corpus!(sesi_x0_y90_s16, corpus_sesi, 0, 90, 16);
corpus!(sesi_x0_y90_s24, corpus_sesi, 0, 90, 24);
corpus!(sesi_x0_y90_s32, corpus_sesi, 0, 90, 32);
corpus!(sesi_x0_y270_s8, corpus_sesi, 0, 270, 8);
corpus!(sesi_x0_y270_s12, corpus_sesi, 0, 270, 12);
corpus!(sesi_x0_y270_s16, corpus_sesi, 0, 270, 16);
corpus!(sesi_x0_y270_s24, corpus_sesi, 0, 270, 24);
corpus!(sesi_x0_y270_s32, corpus_sesi, 0, 270, 32);
corpus!(sesi_x0_y532_s8, corpus_sesi, 0, 532, 8);
corpus!(sesi_x0_y532_s12, corpus_sesi, 0, 532, 12);
corpus!(sesi_x0_y532_s16, corpus_sesi, 0, 532, 16);
corpus!(sesi_x0_y532_s24, corpus_sesi, 0, 532, 24);
corpus!(sesi_x0_y532_s32, corpus_sesi, 0, 532, 32);
corpus!(sesi_x0_y720_s8, corpus_sesi, 0, 720, 8);
corpus!(sesi_x0_y720_s12, corpus_sesi, 0, 720, 12);
corpus!(sesi_x0_y720_s16, corpus_sesi, 0, 720, 16);
corpus!(sesi_x0_y720_s24, corpus_sesi, 0, 720, 24);
corpus!(sesi_x0_y720_s32, corpus_sesi, 0, 720, 32);
corpus!(sesi_x0_y900_s8, corpus_sesi, 0, 900, 8);
corpus!(sesi_x0_y900_s12, corpus_sesi, 0, 900, 12);
corpus!(sesi_x0_y900_s16, corpus_sesi, 0, 900, 16);
corpus!(sesi_x0_y900_s24, corpus_sesi, 0, 900, 24);
corpus!(sesi_x0_y900_s32, corpus_sesi, 0, 900, 32);
corpus!(sesi_x0_y1064_s8, corpus_sesi, 0, 1064, 8);
corpus!(sesi_x0_y1064_s12, corpus_sesi, 0, 1064, 12);
corpus!(sesi_x0_y1064_s16, corpus_sesi, 0, 1064, 16);
corpus!(sesi_x120_y0_s8, corpus_sesi, 120, 0, 8);
corpus!(sesi_x120_y0_s12, corpus_sesi, 120, 0, 12);
corpus!(sesi_x120_y0_s16, corpus_sesi, 120, 0, 16);
corpus!(sesi_x120_y0_s24, corpus_sesi, 120, 0, 24);
corpus!(sesi_x120_y0_s32, corpus_sesi, 120, 0, 32);
corpus!(sesi_x120_y90_s8, corpus_sesi, 120, 90, 8);
corpus!(sesi_x120_y90_s12, corpus_sesi, 120, 90, 12);
corpus!(sesi_x120_y90_s16, corpus_sesi, 120, 90, 16);
corpus!(sesi_x120_y90_s24, corpus_sesi, 120, 90, 24);
corpus!(sesi_x120_y90_s32, corpus_sesi, 120, 90, 32);
corpus!(sesi_x120_y270_s8, corpus_sesi, 120, 270, 8);
corpus!(sesi_x120_y270_s12, corpus_sesi, 120, 270, 12);
corpus!(sesi_x120_y270_s16, corpus_sesi, 120, 270, 16);
corpus!(sesi_x120_y270_s24, corpus_sesi, 120, 270, 24);
corpus!(sesi_x120_y270_s32, corpus_sesi, 120, 270, 32);
corpus!(sesi_x120_y532_s8, corpus_sesi, 120, 532, 8);
corpus!(sesi_x120_y532_s12, corpus_sesi, 120, 532, 12);
corpus!(sesi_x120_y532_s16, corpus_sesi, 120, 532, 16);
corpus!(sesi_x120_y532_s24, corpus_sesi, 120, 532, 24);
corpus!(sesi_x120_y532_s32, corpus_sesi, 120, 532, 32);
corpus!(sesi_x120_y720_s8, corpus_sesi, 120, 720, 8);
corpus!(sesi_x120_y720_s12, corpus_sesi, 120, 720, 12);
corpus!(sesi_x120_y720_s16, corpus_sesi, 120, 720, 16);
corpus!(sesi_x120_y720_s24, corpus_sesi, 120, 720, 24);
corpus!(sesi_x120_y720_s32, corpus_sesi, 120, 720, 32);
corpus!(sesi_x120_y900_s8, corpus_sesi, 120, 900, 8);
corpus!(sesi_x120_y900_s12, corpus_sesi, 120, 900, 12);
corpus!(sesi_x120_y900_s16, corpus_sesi, 120, 900, 16);
corpus!(sesi_x120_y900_s24, corpus_sesi, 120, 900, 24);
corpus!(sesi_x120_y900_s32, corpus_sesi, 120, 900, 32);
corpus!(sesi_x120_y1064_s8, corpus_sesi, 120, 1064, 8);
corpus!(sesi_x120_y1064_s12, corpus_sesi, 120, 1064, 12);
corpus!(sesi_x120_y1064_s16, corpus_sesi, 120, 1064, 16);
corpus!(sesi_x360_y0_s8, corpus_sesi, 360, 0, 8);
corpus!(sesi_x360_y0_s12, corpus_sesi, 360, 0, 12);
corpus!(sesi_x360_y0_s16, corpus_sesi, 360, 0, 16);
corpus!(sesi_x360_y0_s24, corpus_sesi, 360, 0, 24);
corpus!(sesi_x360_y0_s32, corpus_sesi, 360, 0, 32);
corpus!(sesi_x360_y90_s8, corpus_sesi, 360, 90, 8);
corpus!(sesi_x360_y90_s12, corpus_sesi, 360, 90, 12);
corpus!(sesi_x360_y90_s16, corpus_sesi, 360, 90, 16);
corpus!(sesi_x360_y90_s24, corpus_sesi, 360, 90, 24);
corpus!(sesi_x360_y90_s32, corpus_sesi, 360, 90, 32);
corpus!(sesi_x360_y270_s8, corpus_sesi, 360, 270, 8);
corpus!(sesi_x360_y270_s12, corpus_sesi, 360, 270, 12);
corpus!(sesi_x360_y270_s16, corpus_sesi, 360, 270, 16);
corpus!(sesi_x360_y270_s24, corpus_sesi, 360, 270, 24);
corpus!(sesi_x360_y270_s32, corpus_sesi, 360, 270, 32);
corpus!(sesi_x360_y532_s8, corpus_sesi, 360, 532, 8);
corpus!(sesi_x360_y532_s12, corpus_sesi, 360, 532, 12);
corpus!(sesi_x360_y532_s16, corpus_sesi, 360, 532, 16);
corpus!(sesi_x360_y532_s24, corpus_sesi, 360, 532, 24);
corpus!(sesi_x360_y532_s32, corpus_sesi, 360, 532, 32);
corpus!(sesi_x360_y720_s8, corpus_sesi, 360, 720, 8);
corpus!(sesi_x360_y720_s12, corpus_sesi, 360, 720, 12);
corpus!(sesi_x360_y720_s16, corpus_sesi, 360, 720, 16);
corpus!(sesi_x360_y720_s24, corpus_sesi, 360, 720, 24);
corpus!(sesi_x360_y720_s32, corpus_sesi, 360, 720, 32);
corpus!(sesi_x360_y900_s8, corpus_sesi, 360, 900, 8);
corpus!(sesi_x360_y900_s12, corpus_sesi, 360, 900, 12);
corpus!(sesi_x360_y900_s16, corpus_sesi, 360, 900, 16);
corpus!(sesi_x360_y900_s24, corpus_sesi, 360, 900, 24);
corpus!(sesi_x360_y900_s32, corpus_sesi, 360, 900, 32);
corpus!(sesi_x360_y1064_s8, corpus_sesi, 360, 1064, 8);
corpus!(sesi_x360_y1064_s12, corpus_sesi, 360, 1064, 12);
corpus!(sesi_x360_y1064_s16, corpus_sesi, 360, 1064, 16);
corpus!(sesi_x640_y0_s8, corpus_sesi, 640, 0, 8);
corpus!(sesi_x640_y0_s12, corpus_sesi, 640, 0, 12);
corpus!(sesi_x640_y0_s16, corpus_sesi, 640, 0, 16);
corpus!(sesi_x640_y0_s24, corpus_sesi, 640, 0, 24);
corpus!(sesi_x640_y0_s32, corpus_sesi, 640, 0, 32);
corpus!(sesi_x640_y90_s8, corpus_sesi, 640, 90, 8);
corpus!(sesi_x640_y90_s12, corpus_sesi, 640, 90, 12);
corpus!(sesi_x640_y90_s16, corpus_sesi, 640, 90, 16);
corpus!(sesi_x640_y90_s24, corpus_sesi, 640, 90, 24);
corpus!(sesi_x640_y90_s32, corpus_sesi, 640, 90, 32);
corpus!(sesi_x640_y270_s8, corpus_sesi, 640, 270, 8);
corpus!(sesi_x640_y270_s12, corpus_sesi, 640, 270, 12);
corpus!(sesi_x640_y270_s16, corpus_sesi, 640, 270, 16);
corpus!(sesi_x640_y270_s24, corpus_sesi, 640, 270, 24);
corpus!(sesi_x640_y270_s32, corpus_sesi, 640, 270, 32);
corpus!(sesi_x640_y532_s8, corpus_sesi, 640, 532, 8);
corpus!(sesi_x640_y532_s12, corpus_sesi, 640, 532, 12);
corpus!(sesi_x640_y532_s16, corpus_sesi, 640, 532, 16);
corpus!(sesi_x640_y532_s24, corpus_sesi, 640, 532, 24);
corpus!(sesi_x640_y532_s32, corpus_sesi, 640, 532, 32);
corpus!(sesi_x640_y720_s8, corpus_sesi, 640, 720, 8);
corpus!(sesi_x640_y720_s12, corpus_sesi, 640, 720, 12);
corpus!(sesi_x640_y720_s16, corpus_sesi, 640, 720, 16);
corpus!(sesi_x640_y720_s24, corpus_sesi, 640, 720, 24);
corpus!(sesi_x640_y720_s32, corpus_sesi, 640, 720, 32);
corpus!(sesi_x640_y900_s8, corpus_sesi, 640, 900, 8);
corpus!(sesi_x640_y900_s12, corpus_sesi, 640, 900, 12);
corpus!(sesi_x640_y900_s16, corpus_sesi, 640, 900, 16);
corpus!(sesi_x640_y900_s24, corpus_sesi, 640, 900, 24);
corpus!(sesi_x640_y900_s32, corpus_sesi, 640, 900, 32);
corpus!(sesi_x640_y1064_s8, corpus_sesi, 640, 1064, 8);
corpus!(sesi_x640_y1064_s12, corpus_sesi, 640, 1064, 12);
corpus!(sesi_x640_y1064_s16, corpus_sesi, 640, 1064, 16);
corpus!(sesi_x952_y0_s8, corpus_sesi, 952, 0, 8);
corpus!(sesi_x952_y0_s12, corpus_sesi, 952, 0, 12);
corpus!(sesi_x952_y0_s16, corpus_sesi, 952, 0, 16);
corpus!(sesi_x952_y0_s24, corpus_sesi, 952, 0, 24);
corpus!(sesi_x952_y0_s32, corpus_sesi, 952, 0, 32);
corpus!(sesi_x952_y90_s8, corpus_sesi, 952, 90, 8);
corpus!(sesi_x952_y90_s12, corpus_sesi, 952, 90, 12);
corpus!(sesi_x952_y90_s16, corpus_sesi, 952, 90, 16);
corpus!(sesi_x952_y90_s24, corpus_sesi, 952, 90, 24);
corpus!(sesi_x952_y90_s32, corpus_sesi, 952, 90, 32);
corpus!(sesi_x952_y270_s8, corpus_sesi, 952, 270, 8);
corpus!(sesi_x952_y270_s12, corpus_sesi, 952, 270, 12);
corpus!(sesi_x952_y270_s16, corpus_sesi, 952, 270, 16);
corpus!(sesi_x952_y270_s24, corpus_sesi, 952, 270, 24);
corpus!(sesi_x952_y270_s32, corpus_sesi, 952, 270, 32);
corpus!(sesi_x952_y532_s8, corpus_sesi, 952, 532, 8);
corpus!(sesi_x952_y532_s12, corpus_sesi, 952, 532, 12);
corpus!(sesi_x952_y532_s16, corpus_sesi, 952, 532, 16);
corpus!(sesi_x952_y532_s24, corpus_sesi, 952, 532, 24);
corpus!(sesi_x952_y532_s32, corpus_sesi, 952, 532, 32);
corpus!(sesi_x952_y720_s8, corpus_sesi, 952, 720, 8);
corpus!(sesi_x952_y720_s12, corpus_sesi, 952, 720, 12);
corpus!(sesi_x952_y720_s16, corpus_sesi, 952, 720, 16);
corpus!(sesi_x952_y720_s24, corpus_sesi, 952, 720, 24);
corpus!(sesi_x952_y720_s32, corpus_sesi, 952, 720, 32);
corpus!(sesi_x952_y900_s8, corpus_sesi, 952, 900, 8);
corpus!(sesi_x952_y900_s12, corpus_sesi, 952, 900, 12);
corpus!(sesi_x952_y900_s16, corpus_sesi, 952, 900, 16);
corpus!(sesi_x952_y900_s24, corpus_sesi, 952, 900, 24);
corpus!(sesi_x952_y900_s32, corpus_sesi, 952, 900, 32);
corpus!(sesi_x952_y1064_s8, corpus_sesi, 952, 1064, 8);
corpus!(sesi_x952_y1064_s12, corpus_sesi, 952, 1064, 12);
corpus!(sesi_x952_y1064_s16, corpus_sesi, 952, 1064, 16);
corpus!(sesi_x1280_y0_s8, corpus_sesi, 1280, 0, 8);
corpus!(sesi_x1280_y0_s12, corpus_sesi, 1280, 0, 12);
corpus!(sesi_x1280_y0_s16, corpus_sesi, 1280, 0, 16);
corpus!(sesi_x1280_y0_s24, corpus_sesi, 1280, 0, 24);
corpus!(sesi_x1280_y0_s32, corpus_sesi, 1280, 0, 32);
corpus!(sesi_x1280_y90_s8, corpus_sesi, 1280, 90, 8);
corpus!(sesi_x1280_y90_s12, corpus_sesi, 1280, 90, 12);
corpus!(sesi_x1280_y90_s16, corpus_sesi, 1280, 90, 16);
corpus!(sesi_x1280_y90_s24, corpus_sesi, 1280, 90, 24);
corpus!(sesi_x1280_y90_s32, corpus_sesi, 1280, 90, 32);
corpus!(sesi_x1280_y270_s8, corpus_sesi, 1280, 270, 8);
corpus!(sesi_x1280_y270_s12, corpus_sesi, 1280, 270, 12);
corpus!(sesi_x1280_y270_s16, corpus_sesi, 1280, 270, 16);
corpus!(sesi_x1280_y270_s24, corpus_sesi, 1280, 270, 24);
corpus!(sesi_x1280_y270_s32, corpus_sesi, 1280, 270, 32);
corpus!(sesi_x1280_y532_s8, corpus_sesi, 1280, 532, 8);
corpus!(sesi_x1280_y532_s12, corpus_sesi, 1280, 532, 12);
corpus!(sesi_x1280_y532_s16, corpus_sesi, 1280, 532, 16);
corpus!(sesi_x1280_y532_s24, corpus_sesi, 1280, 532, 24);
corpus!(sesi_x1280_y532_s32, corpus_sesi, 1280, 532, 32);
corpus!(sesi_x1280_y720_s8, corpus_sesi, 1280, 720, 8);
corpus!(sesi_x1280_y720_s12, corpus_sesi, 1280, 720, 12);
corpus!(sesi_x1280_y720_s16, corpus_sesi, 1280, 720, 16);
corpus!(sesi_x1280_y720_s24, corpus_sesi, 1280, 720, 24);
corpus!(sesi_x1280_y720_s32, corpus_sesi, 1280, 720, 32);
corpus!(sesi_x1280_y900_s8, corpus_sesi, 1280, 900, 8);
corpus!(sesi_x1280_y900_s12, corpus_sesi, 1280, 900, 12);
corpus!(sesi_x1280_y900_s16, corpus_sesi, 1280, 900, 16);
corpus!(sesi_x1280_y900_s24, corpus_sesi, 1280, 900, 24);
corpus!(sesi_x1280_y900_s32, corpus_sesi, 1280, 900, 32);
corpus!(sesi_x1280_y1064_s8, corpus_sesi, 1280, 1064, 8);
corpus!(sesi_x1280_y1064_s12, corpus_sesi, 1280, 1064, 12);
corpus!(sesi_x1280_y1064_s16, corpus_sesi, 1280, 1064, 16);
corpus!(sesi_x1600_y0_s8, corpus_sesi, 1600, 0, 8);
corpus!(sesi_x1600_y0_s12, corpus_sesi, 1600, 0, 12);
corpus!(sesi_x1600_y0_s16, corpus_sesi, 1600, 0, 16);
corpus!(sesi_x1600_y0_s24, corpus_sesi, 1600, 0, 24);
corpus!(sesi_x1600_y0_s32, corpus_sesi, 1600, 0, 32);
corpus!(sesi_x1600_y90_s8, corpus_sesi, 1600, 90, 8);
corpus!(sesi_x1600_y90_s12, corpus_sesi, 1600, 90, 12);
corpus!(sesi_x1600_y90_s16, corpus_sesi, 1600, 90, 16);
corpus!(sesi_x1600_y90_s24, corpus_sesi, 1600, 90, 24);
corpus!(sesi_x1600_y90_s32, corpus_sesi, 1600, 90, 32);
corpus!(sesi_x1600_y270_s8, corpus_sesi, 1600, 270, 8);
corpus!(sesi_x1600_y270_s12, corpus_sesi, 1600, 270, 12);
corpus!(sesi_x1600_y270_s16, corpus_sesi, 1600, 270, 16);
corpus!(sesi_x1600_y270_s24, corpus_sesi, 1600, 270, 24);
corpus!(sesi_x1600_y270_s32, corpus_sesi, 1600, 270, 32);
corpus!(sesi_x1600_y532_s8, corpus_sesi, 1600, 532, 8);
corpus!(sesi_x1600_y532_s12, corpus_sesi, 1600, 532, 12);
corpus!(sesi_x1600_y532_s16, corpus_sesi, 1600, 532, 16);
corpus!(sesi_x1600_y532_s24, corpus_sesi, 1600, 532, 24);
corpus!(sesi_x1600_y532_s32, corpus_sesi, 1600, 532, 32);
corpus!(sesi_x1600_y720_s8, corpus_sesi, 1600, 720, 8);
corpus!(sesi_x1600_y720_s12, corpus_sesi, 1600, 720, 12);
corpus!(sesi_x1600_y720_s16, corpus_sesi, 1600, 720, 16);
corpus!(sesi_x1600_y720_s24, corpus_sesi, 1600, 720, 24);
corpus!(sesi_x1600_y720_s32, corpus_sesi, 1600, 720, 32);
corpus!(sesi_x1600_y900_s8, corpus_sesi, 1600, 900, 8);
corpus!(sesi_x1600_y900_s12, corpus_sesi, 1600, 900, 12);
corpus!(sesi_x1600_y900_s16, corpus_sesi, 1600, 900, 16);
corpus!(sesi_x1600_y900_s24, corpus_sesi, 1600, 900, 24);
corpus!(sesi_x1600_y900_s32, corpus_sesi, 1600, 900, 32);
corpus!(sesi_x1600_y1064_s8, corpus_sesi, 1600, 1064, 8);
corpus!(sesi_x1600_y1064_s12, corpus_sesi, 1600, 1064, 12);
corpus!(sesi_x1600_y1064_s16, corpus_sesi, 1600, 1064, 16);
corpus!(sesi_x1800_y0_s8, corpus_sesi, 1800, 0, 8);
corpus!(sesi_x1800_y0_s12, corpus_sesi, 1800, 0, 12);
corpus!(sesi_x1800_y0_s16, corpus_sesi, 1800, 0, 16);
corpus!(sesi_x1800_y0_s24, corpus_sesi, 1800, 0, 24);
corpus!(sesi_x1800_y0_s32, corpus_sesi, 1800, 0, 32);
corpus!(sesi_x1800_y90_s8, corpus_sesi, 1800, 90, 8);
corpus!(sesi_x1800_y90_s12, corpus_sesi, 1800, 90, 12);
corpus!(sesi_x1800_y90_s16, corpus_sesi, 1800, 90, 16);
corpus!(sesi_x1800_y90_s24, corpus_sesi, 1800, 90, 24);
corpus!(sesi_x1800_y90_s32, corpus_sesi, 1800, 90, 32);
corpus!(sesi_x1800_y270_s8, corpus_sesi, 1800, 270, 8);
corpus!(sesi_x1800_y270_s12, corpus_sesi, 1800, 270, 12);
corpus!(sesi_x1800_y270_s16, corpus_sesi, 1800, 270, 16);
corpus!(sesi_x1800_y270_s24, corpus_sesi, 1800, 270, 24);
corpus!(sesi_x1800_y270_s32, corpus_sesi, 1800, 270, 32);
corpus!(sesi_x1800_y532_s8, corpus_sesi, 1800, 532, 8);
corpus!(sesi_x1800_y532_s12, corpus_sesi, 1800, 532, 12);
corpus!(sesi_x1800_y532_s16, corpus_sesi, 1800, 532, 16);
corpus!(sesi_x1800_y532_s24, corpus_sesi, 1800, 532, 24);
corpus!(sesi_x1800_y532_s32, corpus_sesi, 1800, 532, 32);
corpus!(sesi_x1800_y720_s8, corpus_sesi, 1800, 720, 8);
corpus!(sesi_x1800_y720_s12, corpus_sesi, 1800, 720, 12);
corpus!(sesi_x1800_y720_s16, corpus_sesi, 1800, 720, 16);
corpus!(sesi_x1800_y720_s24, corpus_sesi, 1800, 720, 24);
corpus!(sesi_x1800_y720_s32, corpus_sesi, 1800, 720, 32);
corpus!(sesi_x1800_y900_s8, corpus_sesi, 1800, 900, 8);
corpus!(sesi_x1800_y900_s12, corpus_sesi, 1800, 900, 12);
corpus!(sesi_x1800_y900_s16, corpus_sesi, 1800, 900, 16);
corpus!(sesi_x1800_y900_s24, corpus_sesi, 1800, 900, 24);
corpus!(sesi_x1800_y900_s32, corpus_sesi, 1800, 900, 32);
corpus!(sesi_x1800_y1064_s8, corpus_sesi, 1800, 1064, 8);
corpus!(sesi_x1800_y1064_s12, corpus_sesi, 1800, 1064, 12);
corpus!(sesi_x1800_y1064_s16, corpus_sesi, 1800, 1064, 16);
corpus!(sesi_x1904_y0_s8, corpus_sesi, 1904, 0, 8);
corpus!(sesi_x1904_y0_s12, corpus_sesi, 1904, 0, 12);
corpus!(sesi_x1904_y0_s16, corpus_sesi, 1904, 0, 16);
corpus!(sesi_x1904_y90_s8, corpus_sesi, 1904, 90, 8);
corpus!(sesi_x1904_y90_s12, corpus_sesi, 1904, 90, 12);
corpus!(sesi_x1904_y90_s16, corpus_sesi, 1904, 90, 16);
corpus!(sesi_x1904_y270_s8, corpus_sesi, 1904, 270, 8);
corpus!(sesi_x1904_y270_s12, corpus_sesi, 1904, 270, 12);
corpus!(sesi_x1904_y270_s16, corpus_sesi, 1904, 270, 16);
corpus!(sesi_x1904_y532_s8, corpus_sesi, 1904, 532, 8);
corpus!(sesi_x1904_y532_s12, corpus_sesi, 1904, 532, 12);
corpus!(sesi_x1904_y532_s16, corpus_sesi, 1904, 532, 16);
corpus!(sesi_x1904_y720_s8, corpus_sesi, 1904, 720, 8);
corpus!(sesi_x1904_y720_s12, corpus_sesi, 1904, 720, 12);
corpus!(sesi_x1904_y720_s16, corpus_sesi, 1904, 720, 16);
corpus!(sesi_x1904_y900_s8, corpus_sesi, 1904, 900, 8);
corpus!(sesi_x1904_y900_s12, corpus_sesi, 1904, 900, 12);
corpus!(sesi_x1904_y900_s16, corpus_sesi, 1904, 900, 16);
corpus!(sesi_x1904_y1064_s8, corpus_sesi, 1904, 1064, 8);
corpus!(sesi_x1904_y1064_s12, corpus_sesi, 1904, 1064, 12);
corpus!(sesi_x1904_y1064_s16, corpus_sesi, 1904, 1064, 16);
corpus!(plan_x0_y0_w8_h8, corpus_plan, 0, 0, 8, 8);
corpus!(plan_x0_y0_w8_h32, corpus_plan, 0, 0, 8, 32);
corpus!(plan_x0_y0_w16_h8, corpus_plan, 0, 0, 16, 8);
corpus!(plan_x0_y0_w16_h32, corpus_plan, 0, 0, 16, 32);
corpus!(plan_x0_y0_w64_h8, corpus_plan, 0, 0, 64, 8);
corpus!(plan_x0_y0_w64_h32, corpus_plan, 0, 0, 64, 32);
corpus!(plan_x0_y0_w200_h8, corpus_plan, 0, 0, 200, 8);
corpus!(plan_x0_y0_w200_h32, corpus_plan, 0, 0, 200, 32);
corpus!(plan_x0_y180_w8_h8, corpus_plan, 0, 180, 8, 8);
corpus!(plan_x0_y180_w8_h32, corpus_plan, 0, 180, 8, 32);
corpus!(plan_x0_y180_w16_h8, corpus_plan, 0, 180, 16, 8);
corpus!(plan_x0_y180_w16_h32, corpus_plan, 0, 180, 16, 32);
corpus!(plan_x0_y180_w64_h8, corpus_plan, 0, 180, 64, 8);
corpus!(plan_x0_y180_w64_h32, corpus_plan, 0, 180, 64, 32);
corpus!(plan_x0_y180_w200_h8, corpus_plan, 0, 180, 200, 8);
corpus!(plan_x0_y180_w200_h32, corpus_plan, 0, 180, 200, 32);
corpus!(plan_x0_y450_w8_h8, corpus_plan, 0, 450, 8, 8);
corpus!(plan_x0_y450_w8_h32, corpus_plan, 0, 450, 8, 32);
corpus!(plan_x0_y450_w16_h8, corpus_plan, 0, 450, 16, 8);
corpus!(plan_x0_y450_w16_h32, corpus_plan, 0, 450, 16, 32);
corpus!(plan_x0_y450_w64_h8, corpus_plan, 0, 450, 64, 8);
corpus!(plan_x0_y450_w64_h32, corpus_plan, 0, 450, 64, 32);
corpus!(plan_x0_y450_w200_h8, corpus_plan, 0, 450, 200, 8);
corpus!(plan_x0_y450_w200_h32, corpus_plan, 0, 450, 200, 32);
corpus!(plan_x0_y800_w8_h8, corpus_plan, 0, 800, 8, 8);
corpus!(plan_x0_y800_w8_h32, corpus_plan, 0, 800, 8, 32);
corpus!(plan_x0_y800_w16_h8, corpus_plan, 0, 800, 16, 8);
corpus!(plan_x0_y800_w16_h32, corpus_plan, 0, 800, 16, 32);
corpus!(plan_x0_y800_w64_h8, corpus_plan, 0, 800, 64, 8);
corpus!(plan_x0_y800_w64_h32, corpus_plan, 0, 800, 64, 32);
corpus!(plan_x0_y800_w200_h8, corpus_plan, 0, 800, 200, 8);
corpus!(plan_x0_y800_w200_h32, corpus_plan, 0, 800, 200, 32);
corpus!(plan_x0_y1020_w8_h8, corpus_plan, 0, 1020, 8, 8);
corpus!(plan_x0_y1020_w8_h32, corpus_plan, 0, 1020, 8, 32);
corpus!(plan_x0_y1020_w16_h8, corpus_plan, 0, 1020, 16, 8);
corpus!(plan_x0_y1020_w16_h32, corpus_plan, 0, 1020, 16, 32);
corpus!(plan_x0_y1020_w64_h8, corpus_plan, 0, 1020, 64, 8);
corpus!(plan_x0_y1020_w64_h32, corpus_plan, 0, 1020, 64, 32);
corpus!(plan_x0_y1020_w200_h8, corpus_plan, 0, 1020, 200, 8);
corpus!(plan_x0_y1020_w200_h32, corpus_plan, 0, 1020, 200, 32);
corpus!(plan_x240_y0_w8_h8, corpus_plan, 240, 0, 8, 8);
corpus!(plan_x240_y0_w8_h32, corpus_plan, 240, 0, 8, 32);
corpus!(plan_x240_y0_w16_h8, corpus_plan, 240, 0, 16, 8);
corpus!(plan_x240_y0_w16_h32, corpus_plan, 240, 0, 16, 32);
corpus!(plan_x240_y0_w64_h8, corpus_plan, 240, 0, 64, 8);
corpus!(plan_x240_y0_w64_h32, corpus_plan, 240, 0, 64, 32);
corpus!(plan_x240_y0_w200_h8, corpus_plan, 240, 0, 200, 8);
corpus!(plan_x240_y0_w200_h32, corpus_plan, 240, 0, 200, 32);
corpus!(plan_x240_y180_w8_h8, corpus_plan, 240, 180, 8, 8);
corpus!(plan_x240_y180_w8_h32, corpus_plan, 240, 180, 8, 32);
corpus!(plan_x240_y180_w16_h8, corpus_plan, 240, 180, 16, 8);
corpus!(plan_x240_y180_w16_h32, corpus_plan, 240, 180, 16, 32);
corpus!(plan_x240_y180_w64_h8, corpus_plan, 240, 180, 64, 8);
corpus!(plan_x240_y180_w64_h32, corpus_plan, 240, 180, 64, 32);
corpus!(plan_x240_y180_w200_h8, corpus_plan, 240, 180, 200, 8);
corpus!(plan_x240_y180_w200_h32, corpus_plan, 240, 180, 200, 32);
corpus!(plan_x240_y450_w8_h8, corpus_plan, 240, 450, 8, 8);
corpus!(plan_x240_y450_w8_h32, corpus_plan, 240, 450, 8, 32);
corpus!(plan_x240_y450_w16_h8, corpus_plan, 240, 450, 16, 8);
corpus!(plan_x240_y450_w16_h32, corpus_plan, 240, 450, 16, 32);
corpus!(plan_x240_y450_w64_h8, corpus_plan, 240, 450, 64, 8);
corpus!(plan_x240_y450_w64_h32, corpus_plan, 240, 450, 64, 32);
corpus!(plan_x240_y450_w200_h8, corpus_plan, 240, 450, 200, 8);
corpus!(plan_x240_y450_w200_h32, corpus_plan, 240, 450, 200, 32);
corpus!(plan_x240_y800_w8_h8, corpus_plan, 240, 800, 8, 8);
corpus!(plan_x240_y800_w8_h32, corpus_plan, 240, 800, 8, 32);
corpus!(plan_x240_y800_w16_h8, corpus_plan, 240, 800, 16, 8);
corpus!(plan_x240_y800_w16_h32, corpus_plan, 240, 800, 16, 32);
corpus!(plan_x240_y800_w64_h8, corpus_plan, 240, 800, 64, 8);
corpus!(plan_x240_y800_w64_h32, corpus_plan, 240, 800, 64, 32);
corpus!(plan_x240_y800_w200_h8, corpus_plan, 240, 800, 200, 8);
corpus!(plan_x240_y800_w200_h32, corpus_plan, 240, 800, 200, 32);
corpus!(plan_x240_y1020_w8_h8, corpus_plan, 240, 1020, 8, 8);
corpus!(plan_x240_y1020_w8_h32, corpus_plan, 240, 1020, 8, 32);
corpus!(plan_x240_y1020_w16_h8, corpus_plan, 240, 1020, 16, 8);
corpus!(plan_x240_y1020_w16_h32, corpus_plan, 240, 1020, 16, 32);
corpus!(plan_x240_y1020_w64_h8, corpus_plan, 240, 1020, 64, 8);
corpus!(plan_x240_y1020_w64_h32, corpus_plan, 240, 1020, 64, 32);
corpus!(plan_x240_y1020_w200_h8, corpus_plan, 240, 1020, 200, 8);
corpus!(plan_x240_y1020_w200_h32, corpus_plan, 240, 1020, 200, 32);
corpus!(plan_x720_y0_w8_h8, corpus_plan, 720, 0, 8, 8);
corpus!(plan_x720_y0_w8_h32, corpus_plan, 720, 0, 8, 32);
corpus!(plan_x720_y0_w16_h8, corpus_plan, 720, 0, 16, 8);
corpus!(plan_x720_y0_w16_h32, corpus_plan, 720, 0, 16, 32);
corpus!(plan_x720_y0_w64_h8, corpus_plan, 720, 0, 64, 8);
corpus!(plan_x720_y0_w64_h32, corpus_plan, 720, 0, 64, 32);
corpus!(plan_x720_y0_w200_h8, corpus_plan, 720, 0, 200, 8);
corpus!(plan_x720_y0_w200_h32, corpus_plan, 720, 0, 200, 32);
corpus!(plan_x720_y180_w8_h8, corpus_plan, 720, 180, 8, 8);
corpus!(plan_x720_y180_w8_h32, corpus_plan, 720, 180, 8, 32);
corpus!(plan_x720_y180_w16_h8, corpus_plan, 720, 180, 16, 8);
corpus!(plan_x720_y180_w16_h32, corpus_plan, 720, 180, 16, 32);
corpus!(plan_x720_y180_w64_h8, corpus_plan, 720, 180, 64, 8);
corpus!(plan_x720_y180_w64_h32, corpus_plan, 720, 180, 64, 32);
corpus!(plan_x720_y180_w200_h8, corpus_plan, 720, 180, 200, 8);
corpus!(plan_x720_y180_w200_h32, corpus_plan, 720, 180, 200, 32);
corpus!(plan_x720_y450_w8_h8, corpus_plan, 720, 450, 8, 8);
corpus!(plan_x720_y450_w8_h32, corpus_plan, 720, 450, 8, 32);
corpus!(plan_x720_y450_w16_h8, corpus_plan, 720, 450, 16, 8);
corpus!(plan_x720_y450_w16_h32, corpus_plan, 720, 450, 16, 32);
corpus!(plan_x720_y450_w64_h8, corpus_plan, 720, 450, 64, 8);
corpus!(plan_x720_y450_w64_h32, corpus_plan, 720, 450, 64, 32);
corpus!(plan_x720_y450_w200_h8, corpus_plan, 720, 450, 200, 8);
corpus!(plan_x720_y450_w200_h32, corpus_plan, 720, 450, 200, 32);
corpus!(plan_x720_y800_w8_h8, corpus_plan, 720, 800, 8, 8);
corpus!(plan_x720_y800_w8_h32, corpus_plan, 720, 800, 8, 32);
corpus!(plan_x720_y800_w16_h8, corpus_plan, 720, 800, 16, 8);
corpus!(plan_x720_y800_w16_h32, corpus_plan, 720, 800, 16, 32);
corpus!(plan_x720_y800_w64_h8, corpus_plan, 720, 800, 64, 8);
corpus!(plan_x720_y800_w64_h32, corpus_plan, 720, 800, 64, 32);
corpus!(plan_x720_y800_w200_h8, corpus_plan, 720, 800, 200, 8);
corpus!(plan_x720_y800_w200_h32, corpus_plan, 720, 800, 200, 32);
corpus!(plan_x720_y1020_w8_h8, corpus_plan, 720, 1020, 8, 8);
corpus!(plan_x720_y1020_w8_h32, corpus_plan, 720, 1020, 8, 32);
corpus!(plan_x720_y1020_w16_h8, corpus_plan, 720, 1020, 16, 8);
corpus!(plan_x720_y1020_w16_h32, corpus_plan, 720, 1020, 16, 32);
corpus!(plan_x720_y1020_w64_h8, corpus_plan, 720, 1020, 64, 8);
corpus!(plan_x720_y1020_w64_h32, corpus_plan, 720, 1020, 64, 32);
corpus!(plan_x720_y1020_w200_h8, corpus_plan, 720, 1020, 200, 8);
corpus!(plan_x720_y1020_w200_h32, corpus_plan, 720, 1020, 200, 32);
corpus!(plan_x1200_y0_w8_h8, corpus_plan, 1200, 0, 8, 8);
corpus!(plan_x1200_y0_w8_h32, corpus_plan, 1200, 0, 8, 32);
corpus!(plan_x1200_y0_w16_h8, corpus_plan, 1200, 0, 16, 8);
corpus!(plan_x1200_y0_w16_h32, corpus_plan, 1200, 0, 16, 32);
corpus!(plan_x1200_y0_w64_h8, corpus_plan, 1200, 0, 64, 8);
corpus!(plan_x1200_y0_w64_h32, corpus_plan, 1200, 0, 64, 32);
corpus!(plan_x1200_y0_w200_h8, corpus_plan, 1200, 0, 200, 8);
corpus!(plan_x1200_y0_w200_h32, corpus_plan, 1200, 0, 200, 32);
corpus!(plan_x1200_y180_w8_h8, corpus_plan, 1200, 180, 8, 8);
corpus!(plan_x1200_y180_w8_h32, corpus_plan, 1200, 180, 8, 32);
corpus!(plan_x1200_y180_w16_h8, corpus_plan, 1200, 180, 16, 8);
corpus!(plan_x1200_y180_w16_h32, corpus_plan, 1200, 180, 16, 32);
corpus!(plan_x1200_y180_w64_h8, corpus_plan, 1200, 180, 64, 8);
corpus!(plan_x1200_y180_w64_h32, corpus_plan, 1200, 180, 64, 32);
corpus!(plan_x1200_y180_w200_h8, corpus_plan, 1200, 180, 200, 8);
corpus!(plan_x1200_y180_w200_h32, corpus_plan, 1200, 180, 200, 32);
corpus!(plan_x1200_y450_w8_h8, corpus_plan, 1200, 450, 8, 8);
corpus!(plan_x1200_y450_w8_h32, corpus_plan, 1200, 450, 8, 32);
corpus!(plan_x1200_y450_w16_h8, corpus_plan, 1200, 450, 16, 8);
corpus!(plan_x1200_y450_w16_h32, corpus_plan, 1200, 450, 16, 32);
corpus!(plan_x1200_y450_w64_h8, corpus_plan, 1200, 450, 64, 8);
corpus!(plan_x1200_y450_w64_h32, corpus_plan, 1200, 450, 64, 32);
corpus!(plan_x1200_y450_w200_h8, corpus_plan, 1200, 450, 200, 8);
corpus!(plan_x1200_y450_w200_h32, corpus_plan, 1200, 450, 200, 32);
corpus!(plan_x1200_y800_w8_h8, corpus_plan, 1200, 800, 8, 8);
corpus!(plan_x1200_y800_w8_h32, corpus_plan, 1200, 800, 8, 32);
corpus!(plan_x1200_y800_w16_h8, corpus_plan, 1200, 800, 16, 8);
corpus!(plan_x1200_y800_w16_h32, corpus_plan, 1200, 800, 16, 32);
corpus!(plan_x1200_y800_w64_h8, corpus_plan, 1200, 800, 64, 8);
corpus!(plan_x1200_y800_w64_h32, corpus_plan, 1200, 800, 64, 32);
corpus!(plan_x1200_y800_w200_h8, corpus_plan, 1200, 800, 200, 8);
corpus!(plan_x1200_y800_w200_h32, corpus_plan, 1200, 800, 200, 32);
corpus!(plan_x1200_y1020_w8_h8, corpus_plan, 1200, 1020, 8, 8);
corpus!(plan_x1200_y1020_w8_h32, corpus_plan, 1200, 1020, 8, 32);
corpus!(plan_x1200_y1020_w16_h8, corpus_plan, 1200, 1020, 16, 8);
corpus!(plan_x1200_y1020_w16_h32, corpus_plan, 1200, 1020, 16, 32);
corpus!(plan_x1200_y1020_w64_h8, corpus_plan, 1200, 1020, 64, 8);
corpus!(plan_x1200_y1020_w64_h32, corpus_plan, 1200, 1020, 64, 32);
corpus!(plan_x1200_y1020_w200_h8, corpus_plan, 1200, 1020, 200, 8);
corpus!(plan_x1200_y1020_w200_h32, corpus_plan, 1200, 1020, 200, 32);
corpus!(plan_x1680_y0_w8_h8, corpus_plan, 1680, 0, 8, 8);
corpus!(plan_x1680_y0_w8_h32, corpus_plan, 1680, 0, 8, 32);
corpus!(plan_x1680_y0_w16_h8, corpus_plan, 1680, 0, 16, 8);
corpus!(plan_x1680_y0_w16_h32, corpus_plan, 1680, 0, 16, 32);
corpus!(plan_x1680_y0_w64_h8, corpus_plan, 1680, 0, 64, 8);
corpus!(plan_x1680_y0_w64_h32, corpus_plan, 1680, 0, 64, 32);
corpus!(plan_x1680_y0_w200_h8, corpus_plan, 1680, 0, 200, 8);
corpus!(plan_x1680_y0_w200_h32, corpus_plan, 1680, 0, 200, 32);
corpus!(plan_x1680_y180_w8_h8, corpus_plan, 1680, 180, 8, 8);
corpus!(plan_x1680_y180_w8_h32, corpus_plan, 1680, 180, 8, 32);
corpus!(plan_x1680_y180_w16_h8, corpus_plan, 1680, 180, 16, 8);
corpus!(plan_x1680_y180_w16_h32, corpus_plan, 1680, 180, 16, 32);
corpus!(plan_x1680_y180_w64_h8, corpus_plan, 1680, 180, 64, 8);
corpus!(plan_x1680_y180_w64_h32, corpus_plan, 1680, 180, 64, 32);
corpus!(plan_x1680_y180_w200_h8, corpus_plan, 1680, 180, 200, 8);
corpus!(plan_x1680_y180_w200_h32, corpus_plan, 1680, 180, 200, 32);
corpus!(plan_x1680_y450_w8_h8, corpus_plan, 1680, 450, 8, 8);
corpus!(plan_x1680_y450_w8_h32, corpus_plan, 1680, 450, 8, 32);
corpus!(plan_x1680_y450_w16_h8, corpus_plan, 1680, 450, 16, 8);
corpus!(plan_x1680_y450_w16_h32, corpus_plan, 1680, 450, 16, 32);
corpus!(plan_x1680_y450_w64_h8, corpus_plan, 1680, 450, 64, 8);
corpus!(plan_x1680_y450_w64_h32, corpus_plan, 1680, 450, 64, 32);
corpus!(plan_x1680_y450_w200_h8, corpus_plan, 1680, 450, 200, 8);
corpus!(plan_x1680_y450_w200_h32, corpus_plan, 1680, 450, 200, 32);
corpus!(plan_x1680_y800_w8_h8, corpus_plan, 1680, 800, 8, 8);
corpus!(plan_x1680_y800_w8_h32, corpus_plan, 1680, 800, 8, 32);
corpus!(plan_x1680_y800_w16_h8, corpus_plan, 1680, 800, 16, 8);
corpus!(plan_x1680_y800_w16_h32, corpus_plan, 1680, 800, 16, 32);
corpus!(plan_x1680_y800_w64_h8, corpus_plan, 1680, 800, 64, 8);
corpus!(plan_x1680_y800_w64_h32, corpus_plan, 1680, 800, 64, 32);
corpus!(plan_x1680_y800_w200_h8, corpus_plan, 1680, 800, 200, 8);
corpus!(plan_x1680_y800_w200_h32, corpus_plan, 1680, 800, 200, 32);
corpus!(plan_x1680_y1020_w8_h8, corpus_plan, 1680, 1020, 8, 8);
corpus!(plan_x1680_y1020_w8_h32, corpus_plan, 1680, 1020, 8, 32);
corpus!(plan_x1680_y1020_w16_h8, corpus_plan, 1680, 1020, 16, 8);
corpus!(plan_x1680_y1020_w16_h32, corpus_plan, 1680, 1020, 16, 32);
corpus!(plan_x1680_y1020_w64_h8, corpus_plan, 1680, 1020, 64, 8);
corpus!(plan_x1680_y1020_w64_h32, corpus_plan, 1680, 1020, 64, 32);
corpus!(plan_x1680_y1020_w200_h8, corpus_plan, 1680, 1020, 200, 8);
corpus!(plan_x1680_y1020_w200_h32, corpus_plan, 1680, 1020, 200, 32);
corpus!(plan_x1880_y0_w8_h8, corpus_plan, 1880, 0, 8, 8);
corpus!(plan_x1880_y0_w8_h32, corpus_plan, 1880, 0, 8, 32);
corpus!(plan_x1880_y0_w16_h8, corpus_plan, 1880, 0, 16, 8);
corpus!(plan_x1880_y0_w16_h32, corpus_plan, 1880, 0, 16, 32);
corpus!(plan_x1880_y180_w8_h8, corpus_plan, 1880, 180, 8, 8);
corpus!(plan_x1880_y180_w8_h32, corpus_plan, 1880, 180, 8, 32);
corpus!(plan_x1880_y180_w16_h8, corpus_plan, 1880, 180, 16, 8);
corpus!(plan_x1880_y180_w16_h32, corpus_plan, 1880, 180, 16, 32);
corpus!(plan_x1880_y450_w8_h8, corpus_plan, 1880, 450, 8, 8);
corpus!(plan_x1880_y450_w8_h32, corpus_plan, 1880, 450, 8, 32);
corpus!(plan_x1880_y450_w16_h8, corpus_plan, 1880, 450, 16, 8);
corpus!(plan_x1880_y450_w16_h32, corpus_plan, 1880, 450, 16, 32);
corpus!(plan_x1880_y800_w8_h8, corpus_plan, 1880, 800, 8, 8);
corpus!(plan_x1880_y800_w8_h32, corpus_plan, 1880, 800, 8, 32);
corpus!(plan_x1880_y800_w16_h8, corpus_plan, 1880, 800, 16, 8);
corpus!(plan_x1880_y800_w16_h32, corpus_plan, 1880, 800, 16, 32);
corpus!(plan_x1880_y1020_w8_h8, corpus_plan, 1880, 1020, 8, 8);
corpus!(plan_x1880_y1020_w8_h32, corpus_plan, 1880, 1020, 8, 32);
corpus!(plan_x1880_y1020_w16_h8, corpus_plan, 1880, 1020, 16, 8);
corpus!(plan_x1880_y1020_w16_h32, corpus_plan, 1880, 1020, 16, 32);
corpus!(roundtrip_x0_y0, corpus_roundtrip, 0, 0);
corpus!(roundtrip_x0_y60, corpus_roundtrip, 0, 60);
corpus!(roundtrip_x0_y180, corpus_roundtrip, 0, 180);
corpus!(roundtrip_x0_y360, corpus_roundtrip, 0, 360);
corpus!(roundtrip_x0_y540, corpus_roundtrip, 0, 540);
corpus!(roundtrip_x0_y719, corpus_roundtrip, 0, 719);
corpus!(roundtrip_x80_y0, corpus_roundtrip, 80, 0);
corpus!(roundtrip_x80_y60, corpus_roundtrip, 80, 60);
corpus!(roundtrip_x80_y180, corpus_roundtrip, 80, 180);
corpus!(roundtrip_x80_y360, corpus_roundtrip, 80, 360);
corpus!(roundtrip_x80_y540, corpus_roundtrip, 80, 540);
corpus!(roundtrip_x80_y719, corpus_roundtrip, 80, 719);
corpus!(roundtrip_x200_y0, corpus_roundtrip, 200, 0);
corpus!(roundtrip_x200_y60, corpus_roundtrip, 200, 60);
corpus!(roundtrip_x200_y180, corpus_roundtrip, 200, 180);
corpus!(roundtrip_x200_y360, corpus_roundtrip, 200, 360);
corpus!(roundtrip_x200_y540, corpus_roundtrip, 200, 540);
corpus!(roundtrip_x200_y719, corpus_roundtrip, 200, 719);
corpus!(roundtrip_x400_y0, corpus_roundtrip, 400, 0);
corpus!(roundtrip_x400_y60, corpus_roundtrip, 400, 60);
corpus!(roundtrip_x400_y180, corpus_roundtrip, 400, 180);
corpus!(roundtrip_x400_y360, corpus_roundtrip, 400, 360);
corpus!(roundtrip_x400_y540, corpus_roundtrip, 400, 540);
corpus!(roundtrip_x400_y719, corpus_roundtrip, 400, 719);
corpus!(roundtrip_x640_y0, corpus_roundtrip, 640, 0);
corpus!(roundtrip_x640_y60, corpus_roundtrip, 640, 60);
corpus!(roundtrip_x640_y180, corpus_roundtrip, 640, 180);
corpus!(roundtrip_x640_y360, corpus_roundtrip, 640, 360);
corpus!(roundtrip_x640_y540, corpus_roundtrip, 640, 540);
corpus!(roundtrip_x640_y719, corpus_roundtrip, 640, 719);
corpus!(roundtrip_x900_y0, corpus_roundtrip, 900, 0);
corpus!(roundtrip_x900_y60, corpus_roundtrip, 900, 60);
corpus!(roundtrip_x900_y180, corpus_roundtrip, 900, 180);
corpus!(roundtrip_x900_y360, corpus_roundtrip, 900, 360);
corpus!(roundtrip_x900_y540, corpus_roundtrip, 900, 540);
corpus!(roundtrip_x900_y719, corpus_roundtrip, 900, 719);
corpus!(roundtrip_x1100_y0, corpus_roundtrip, 1100, 0);
corpus!(roundtrip_x1100_y60, corpus_roundtrip, 1100, 60);
corpus!(roundtrip_x1100_y180, corpus_roundtrip, 1100, 180);
corpus!(roundtrip_x1100_y360, corpus_roundtrip, 1100, 360);
corpus!(roundtrip_x1100_y540, corpus_roundtrip, 1100, 540);
corpus!(roundtrip_x1100_y719, corpus_roundtrip, 1100, 719);
corpus!(roundtrip_x1279_y0, corpus_roundtrip, 1279, 0);
corpus!(roundtrip_x1279_y60, corpus_roundtrip, 1279, 60);
corpus!(roundtrip_x1279_y180, corpus_roundtrip, 1279, 180);
corpus!(roundtrip_x1279_y360, corpus_roundtrip, 1279, 360);
corpus!(roundtrip_x1279_y540, corpus_roundtrip, 1279, 540);
corpus!(roundtrip_x1279_y719, corpus_roundtrip, 1279, 719);
corpus!(iou_dxm100_dym80, corpus_iou, -100, -80);
corpus!(iou_dxm100_dym64, corpus_iou, -100, -64);
corpus!(iou_dxm100_dym48, corpus_iou, -100, -48);
corpus!(iou_dxm100_dym32, corpus_iou, -100, -32);
corpus!(iou_dxm100_dym16, corpus_iou, -100, -16);
corpus!(iou_dxm100_dy0, corpus_iou, -100, 0);
corpus!(iou_dxm100_dy16, corpus_iou, -100, 16);
corpus!(iou_dxm100_dy32, corpus_iou, -100, 32);
corpus!(iou_dxm100_dy48, corpus_iou, -100, 48);
corpus!(iou_dxm100_dy64, corpus_iou, -100, 64);
corpus!(iou_dxm100_dy80, corpus_iou, -100, 80);
corpus!(iou_dxm80_dym80, corpus_iou, -80, -80);
corpus!(iou_dxm80_dym64, corpus_iou, -80, -64);
corpus!(iou_dxm80_dym48, corpus_iou, -80, -48);
corpus!(iou_dxm80_dym32, corpus_iou, -80, -32);
corpus!(iou_dxm80_dym16, corpus_iou, -80, -16);
corpus!(iou_dxm80_dy0, corpus_iou, -80, 0);
corpus!(iou_dxm80_dy16, corpus_iou, -80, 16);
corpus!(iou_dxm80_dy32, corpus_iou, -80, 32);
corpus!(iou_dxm80_dy48, corpus_iou, -80, 48);
corpus!(iou_dxm80_dy64, corpus_iou, -80, 64);
corpus!(iou_dxm80_dy80, corpus_iou, -80, 80);
corpus!(iou_dxm60_dym80, corpus_iou, -60, -80);
corpus!(iou_dxm60_dym64, corpus_iou, -60, -64);
corpus!(iou_dxm60_dym48, corpus_iou, -60, -48);
corpus!(iou_dxm60_dym32, corpus_iou, -60, -32);
corpus!(iou_dxm60_dym16, corpus_iou, -60, -16);
corpus!(iou_dxm60_dy0, corpus_iou, -60, 0);
corpus!(iou_dxm60_dy16, corpus_iou, -60, 16);
corpus!(iou_dxm60_dy32, corpus_iou, -60, 32);
corpus!(iou_dxm60_dy48, corpus_iou, -60, 48);
corpus!(iou_dxm60_dy64, corpus_iou, -60, 64);
corpus!(iou_dxm60_dy80, corpus_iou, -60, 80);
corpus!(iou_dxm40_dym80, corpus_iou, -40, -80);
corpus!(iou_dxm40_dym64, corpus_iou, -40, -64);
corpus!(iou_dxm40_dym48, corpus_iou, -40, -48);
corpus!(iou_dxm40_dym32, corpus_iou, -40, -32);
corpus!(iou_dxm40_dym16, corpus_iou, -40, -16);
corpus!(iou_dxm40_dy0, corpus_iou, -40, 0);
corpus!(iou_dxm40_dy16, corpus_iou, -40, 16);
corpus!(iou_dxm40_dy32, corpus_iou, -40, 32);
corpus!(iou_dxm40_dy48, corpus_iou, -40, 48);
corpus!(iou_dxm40_dy64, corpus_iou, -40, 64);
corpus!(iou_dxm40_dy80, corpus_iou, -40, 80);
corpus!(iou_dxm20_dym80, corpus_iou, -20, -80);
corpus!(iou_dxm20_dym64, corpus_iou, -20, -64);
corpus!(iou_dxm20_dym48, corpus_iou, -20, -48);
corpus!(iou_dxm20_dym32, corpus_iou, -20, -32);
corpus!(iou_dxm20_dym16, corpus_iou, -20, -16);
corpus!(iou_dxm20_dy0, corpus_iou, -20, 0);
corpus!(iou_dxm20_dy16, corpus_iou, -20, 16);
corpus!(iou_dxm20_dy32, corpus_iou, -20, 32);
corpus!(iou_dxm20_dy48, corpus_iou, -20, 48);
corpus!(iou_dxm20_dy64, corpus_iou, -20, 64);
corpus!(iou_dxm20_dy80, corpus_iou, -20, 80);
corpus!(iou_dx0_dym80, corpus_iou, 0, -80);
corpus!(iou_dx0_dym64, corpus_iou, 0, -64);
corpus!(iou_dx0_dym48, corpus_iou, 0, -48);
corpus!(iou_dx0_dym32, corpus_iou, 0, -32);
corpus!(iou_dx0_dym16, corpus_iou, 0, -16);
corpus!(iou_dx0_dy0, corpus_iou, 0, 0);
corpus!(iou_dx0_dy16, corpus_iou, 0, 16);
corpus!(iou_dx0_dy32, corpus_iou, 0, 32);
corpus!(iou_dx0_dy48, corpus_iou, 0, 48);
corpus!(iou_dx0_dy64, corpus_iou, 0, 64);
corpus!(iou_dx0_dy80, corpus_iou, 0, 80);
corpus!(iou_dx20_dym80, corpus_iou, 20, -80);
corpus!(iou_dx20_dym64, corpus_iou, 20, -64);
corpus!(iou_dx20_dym48, corpus_iou, 20, -48);
corpus!(iou_dx20_dym32, corpus_iou, 20, -32);
corpus!(iou_dx20_dym16, corpus_iou, 20, -16);
corpus!(iou_dx20_dy0, corpus_iou, 20, 0);
corpus!(iou_dx20_dy16, corpus_iou, 20, 16);
corpus!(iou_dx20_dy32, corpus_iou, 20, 32);
corpus!(iou_dx20_dy48, corpus_iou, 20, 48);
corpus!(iou_dx20_dy64, corpus_iou, 20, 64);
corpus!(iou_dx20_dy80, corpus_iou, 20, 80);
corpus!(iou_dx40_dym80, corpus_iou, 40, -80);
corpus!(iou_dx40_dym64, corpus_iou, 40, -64);
corpus!(iou_dx40_dym48, corpus_iou, 40, -48);
corpus!(iou_dx40_dym32, corpus_iou, 40, -32);
corpus!(iou_dx40_dym16, corpus_iou, 40, -16);
corpus!(iou_dx40_dy0, corpus_iou, 40, 0);
corpus!(iou_dx40_dy16, corpus_iou, 40, 16);
corpus!(iou_dx40_dy32, corpus_iou, 40, 32);
corpus!(iou_dx40_dy48, corpus_iou, 40, 48);
corpus!(iou_dx40_dy64, corpus_iou, 40, 64);
corpus!(iou_dx40_dy80, corpus_iou, 40, 80);
corpus!(iou_dx60_dym80, corpus_iou, 60, -80);
corpus!(iou_dx60_dym64, corpus_iou, 60, -64);
corpus!(iou_dx60_dym48, corpus_iou, 60, -48);
corpus!(iou_dx60_dym32, corpus_iou, 60, -32);
corpus!(iou_dx60_dym16, corpus_iou, 60, -16);
corpus!(iou_dx60_dy0, corpus_iou, 60, 0);
corpus!(iou_dx60_dy16, corpus_iou, 60, 16);
corpus!(iou_dx60_dy32, corpus_iou, 60, 32);
corpus!(iou_dx60_dy48, corpus_iou, 60, 48);
corpus!(iou_dx60_dy64, corpus_iou, 60, 64);
corpus!(iou_dx60_dy80, corpus_iou, 60, 80);
corpus!(iou_dx80_dym80, corpus_iou, 80, -80);
corpus!(iou_dx80_dym64, corpus_iou, 80, -64);
corpus!(iou_dx80_dym48, corpus_iou, 80, -48);
corpus!(iou_dx80_dym32, corpus_iou, 80, -32);
corpus!(iou_dx80_dym16, corpus_iou, 80, -16);
corpus!(iou_dx80_dy0, corpus_iou, 80, 0);
corpus!(iou_dx80_dy16, corpus_iou, 80, 16);
corpus!(iou_dx80_dy32, corpus_iou, 80, 32);
corpus!(iou_dx80_dy48, corpus_iou, 80, 48);
corpus!(iou_dx80_dy64, corpus_iou, 80, 64);
corpus!(iou_dx80_dy80, corpus_iou, 80, 80);
corpus!(iou_dx100_dym80, corpus_iou, 100, -80);
corpus!(iou_dx100_dym64, corpus_iou, 100, -64);
corpus!(iou_dx100_dym48, corpus_iou, 100, -48);
corpus!(iou_dx100_dym32, corpus_iou, 100, -32);
corpus!(iou_dx100_dym16, corpus_iou, 100, -16);
corpus!(iou_dx100_dy0, corpus_iou, 100, 0);
corpus!(iou_dx100_dy16, corpus_iou, 100, 16);
corpus!(iou_dx100_dy32, corpus_iou, 100, 32);
corpus!(iou_dx100_dy48, corpus_iou, 100, 48);
corpus!(iou_dx100_dy64, corpus_iou, 100, 64);
corpus!(iou_dx100_dy80, corpus_iou, 100, 80);
corpus!(router_r0_b0_d0_c1, corpus_router, 0, 0, 0, 1);
corpus!(router_r0_b0_d0_c3, corpus_router, 0, 0, 0, 3);
corpus!(router_r0_b0_d30_c1, corpus_router, 0, 0, 30, 1);
corpus!(router_r0_b0_d30_c3, corpus_router, 0, 0, 30, 3);
corpus!(router_r0_b0_d119_c1, corpus_router, 0, 0, 119, 1);
corpus!(router_r0_b0_d119_c3, corpus_router, 0, 0, 119, 3);
corpus!(router_r0_b0_d120_c1, corpus_router, 0, 0, 120, 1);
corpus!(router_r0_b0_d120_c3, corpus_router, 0, 0, 120, 3);
corpus!(router_r0_b0_d121_c1, corpus_router, 0, 0, 121, 1);
corpus!(router_r0_b0_d121_c3, corpus_router, 0, 0, 121, 3);
corpus!(router_r0_b0_d200_c1, corpus_router, 0, 0, 200, 1);
corpus!(router_r0_b0_d200_c3, corpus_router, 0, 0, 200, 3);
corpus!(router_r0_b0_d500_c1, corpus_router, 0, 0, 500, 1);
corpus!(router_r0_b0_d500_c3, corpus_router, 0, 0, 500, 3);
corpus!(router_r0_b300_d0_c1, corpus_router, 0, 300, 0, 1);
corpus!(router_r0_b300_d0_c3, corpus_router, 0, 300, 0, 3);
corpus!(router_r0_b300_d30_c1, corpus_router, 0, 300, 30, 1);
corpus!(router_r0_b300_d30_c3, corpus_router, 0, 300, 30, 3);
corpus!(router_r0_b300_d119_c1, corpus_router, 0, 300, 119, 1);
corpus!(router_r0_b300_d119_c3, corpus_router, 0, 300, 119, 3);
corpus!(router_r0_b300_d120_c1, corpus_router, 0, 300, 120, 1);
corpus!(router_r0_b300_d120_c3, corpus_router, 0, 300, 120, 3);
corpus!(router_r0_b300_d121_c1, corpus_router, 0, 300, 121, 1);
corpus!(router_r0_b300_d121_c3, corpus_router, 0, 300, 121, 3);
corpus!(router_r0_b300_d200_c1, corpus_router, 0, 300, 200, 1);
corpus!(router_r0_b300_d200_c3, corpus_router, 0, 300, 200, 3);
corpus!(router_r0_b300_d500_c1, corpus_router, 0, 300, 500, 1);
corpus!(router_r0_b300_d500_c3, corpus_router, 0, 300, 500, 3);
corpus!(router_r0_b500_d0_c1, corpus_router, 0, 500, 0, 1);
corpus!(router_r0_b500_d0_c3, corpus_router, 0, 500, 0, 3);
corpus!(router_r0_b500_d30_c1, corpus_router, 0, 500, 30, 1);
corpus!(router_r0_b500_d30_c3, corpus_router, 0, 500, 30, 3);
corpus!(router_r0_b500_d119_c1, corpus_router, 0, 500, 119, 1);
corpus!(router_r0_b500_d119_c3, corpus_router, 0, 500, 119, 3);
corpus!(router_r0_b500_d120_c1, corpus_router, 0, 500, 120, 1);
corpus!(router_r0_b500_d120_c3, corpus_router, 0, 500, 120, 3);
corpus!(router_r0_b500_d121_c1, corpus_router, 0, 500, 121, 1);
corpus!(router_r0_b500_d121_c3, corpus_router, 0, 500, 121, 3);
corpus!(router_r0_b500_d200_c1, corpus_router, 0, 500, 200, 1);
corpus!(router_r0_b500_d200_c3, corpus_router, 0, 500, 200, 3);
corpus!(router_r0_b500_d500_c1, corpus_router, 0, 500, 500, 1);
corpus!(router_r0_b500_d500_c3, corpus_router, 0, 500, 500, 3);
corpus!(router_r0_b649_d0_c1, corpus_router, 0, 649, 0, 1);
corpus!(router_r0_b649_d0_c3, corpus_router, 0, 649, 0, 3);
corpus!(router_r0_b649_d30_c1, corpus_router, 0, 649, 30, 1);
corpus!(router_r0_b649_d30_c3, corpus_router, 0, 649, 30, 3);
corpus!(router_r0_b649_d119_c1, corpus_router, 0, 649, 119, 1);
corpus!(router_r0_b649_d119_c3, corpus_router, 0, 649, 119, 3);
corpus!(router_r0_b649_d120_c1, corpus_router, 0, 649, 120, 1);
corpus!(router_r0_b649_d120_c3, corpus_router, 0, 649, 120, 3);
corpus!(router_r0_b649_d121_c1, corpus_router, 0, 649, 121, 1);
corpus!(router_r0_b649_d121_c3, corpus_router, 0, 649, 121, 3);
corpus!(router_r0_b649_d200_c1, corpus_router, 0, 649, 200, 1);
corpus!(router_r0_b649_d200_c3, corpus_router, 0, 649, 200, 3);
corpus!(router_r0_b649_d500_c1, corpus_router, 0, 649, 500, 1);
corpus!(router_r0_b649_d500_c3, corpus_router, 0, 649, 500, 3);
corpus!(router_r0_b650_d0_c1, corpus_router, 0, 650, 0, 1);
corpus!(router_r0_b650_d0_c3, corpus_router, 0, 650, 0, 3);
corpus!(router_r0_b650_d30_c1, corpus_router, 0, 650, 30, 1);
corpus!(router_r0_b650_d30_c3, corpus_router, 0, 650, 30, 3);
corpus!(router_r0_b650_d119_c1, corpus_router, 0, 650, 119, 1);
corpus!(router_r0_b650_d119_c3, corpus_router, 0, 650, 119, 3);
corpus!(router_r0_b650_d120_c1, corpus_router, 0, 650, 120, 1);
corpus!(router_r0_b650_d120_c3, corpus_router, 0, 650, 120, 3);
corpus!(router_r0_b650_d121_c1, corpus_router, 0, 650, 121, 1);
corpus!(router_r0_b650_d121_c3, corpus_router, 0, 650, 121, 3);
corpus!(router_r0_b650_d200_c1, corpus_router, 0, 650, 200, 1);
corpus!(router_r0_b650_d200_c3, corpus_router, 0, 650, 200, 3);
corpus!(router_r0_b650_d500_c1, corpus_router, 0, 650, 500, 1);
corpus!(router_r0_b650_d500_c3, corpus_router, 0, 650, 500, 3);
corpus!(router_r0_b700_d0_c1, corpus_router, 0, 700, 0, 1);
corpus!(router_r0_b700_d0_c3, corpus_router, 0, 700, 0, 3);
corpus!(router_r0_b700_d30_c1, corpus_router, 0, 700, 30, 1);
corpus!(router_r0_b700_d30_c3, corpus_router, 0, 700, 30, 3);
corpus!(router_r0_b700_d119_c1, corpus_router, 0, 700, 119, 1);
corpus!(router_r0_b700_d119_c3, corpus_router, 0, 700, 119, 3);
corpus!(router_r0_b700_d120_c1, corpus_router, 0, 700, 120, 1);
corpus!(router_r0_b700_d120_c3, corpus_router, 0, 700, 120, 3);
corpus!(router_r0_b700_d121_c1, corpus_router, 0, 700, 121, 1);
corpus!(router_r0_b700_d121_c3, corpus_router, 0, 700, 121, 3);
corpus!(router_r0_b700_d200_c1, corpus_router, 0, 700, 200, 1);
corpus!(router_r0_b700_d200_c3, corpus_router, 0, 700, 200, 3);
corpus!(router_r0_b700_d500_c1, corpus_router, 0, 700, 500, 1);
corpus!(router_r0_b700_d500_c3, corpus_router, 0, 700, 500, 3);
corpus!(router_r0_b760_d0_c1, corpus_router, 0, 760, 0, 1);
corpus!(router_r0_b760_d0_c3, corpus_router, 0, 760, 0, 3);
corpus!(router_r0_b760_d30_c1, corpus_router, 0, 760, 30, 1);
corpus!(router_r0_b760_d30_c3, corpus_router, 0, 760, 30, 3);
corpus!(router_r0_b760_d119_c1, corpus_router, 0, 760, 119, 1);
corpus!(router_r0_b760_d119_c3, corpus_router, 0, 760, 119, 3);
corpus!(router_r0_b760_d120_c1, corpus_router, 0, 760, 120, 1);
corpus!(router_r0_b760_d120_c3, corpus_router, 0, 760, 120, 3);
corpus!(router_r0_b760_d121_c1, corpus_router, 0, 760, 121, 1);
corpus!(router_r0_b760_d121_c3, corpus_router, 0, 760, 121, 3);
corpus!(router_r0_b760_d200_c1, corpus_router, 0, 760, 200, 1);
corpus!(router_r0_b760_d200_c3, corpus_router, 0, 760, 200, 3);
corpus!(router_r0_b760_d500_c1, corpus_router, 0, 760, 500, 1);
corpus!(router_r0_b760_d500_c3, corpus_router, 0, 760, 500, 3);
corpus!(router_r0_b799_d0_c1, corpus_router, 0, 799, 0, 1);
corpus!(router_r0_b799_d0_c3, corpus_router, 0, 799, 0, 3);
corpus!(router_r0_b799_d30_c1, corpus_router, 0, 799, 30, 1);
corpus!(router_r0_b799_d30_c3, corpus_router, 0, 799, 30, 3);
corpus!(router_r0_b799_d119_c1, corpus_router, 0, 799, 119, 1);
corpus!(router_r0_b799_d119_c3, corpus_router, 0, 799, 119, 3);
corpus!(router_r0_b799_d120_c1, corpus_router, 0, 799, 120, 1);
corpus!(router_r0_b799_d120_c3, corpus_router, 0, 799, 120, 3);
corpus!(router_r0_b799_d121_c1, corpus_router, 0, 799, 121, 1);
corpus!(router_r0_b799_d121_c3, corpus_router, 0, 799, 121, 3);
corpus!(router_r0_b799_d200_c1, corpus_router, 0, 799, 200, 1);
corpus!(router_r0_b799_d200_c3, corpus_router, 0, 799, 200, 3);
corpus!(router_r0_b799_d500_c1, corpus_router, 0, 799, 500, 1);
corpus!(router_r0_b799_d500_c3, corpus_router, 0, 799, 500, 3);
corpus!(router_r0_b800_d0_c1, corpus_router, 0, 800, 0, 1);
corpus!(router_r0_b800_d0_c3, corpus_router, 0, 800, 0, 3);
corpus!(router_r0_b800_d30_c1, corpus_router, 0, 800, 30, 1);
corpus!(router_r0_b800_d30_c3, corpus_router, 0, 800, 30, 3);
corpus!(router_r0_b800_d119_c1, corpus_router, 0, 800, 119, 1);
corpus!(router_r0_b800_d119_c3, corpus_router, 0, 800, 119, 3);
corpus!(router_r0_b800_d120_c1, corpus_router, 0, 800, 120, 1);
corpus!(router_r0_b800_d120_c3, corpus_router, 0, 800, 120, 3);
corpus!(router_r0_b800_d121_c1, corpus_router, 0, 800, 121, 1);
corpus!(router_r0_b800_d121_c3, corpus_router, 0, 800, 121, 3);
corpus!(router_r0_b800_d200_c1, corpus_router, 0, 800, 200, 1);
corpus!(router_r0_b800_d200_c3, corpus_router, 0, 800, 200, 3);
corpus!(router_r0_b800_d500_c1, corpus_router, 0, 800, 500, 1);
corpus!(router_r0_b800_d500_c3, corpus_router, 0, 800, 500, 3);
corpus!(router_r0_b850_d0_c1, corpus_router, 0, 850, 0, 1);
corpus!(router_r0_b850_d0_c3, corpus_router, 0, 850, 0, 3);
corpus!(router_r0_b850_d30_c1, corpus_router, 0, 850, 30, 1);
corpus!(router_r0_b850_d30_c3, corpus_router, 0, 850, 30, 3);
corpus!(router_r0_b850_d119_c1, corpus_router, 0, 850, 119, 1);
corpus!(router_r0_b850_d119_c3, corpus_router, 0, 850, 119, 3);
corpus!(router_r0_b850_d120_c1, corpus_router, 0, 850, 120, 1);
corpus!(router_r0_b850_d120_c3, corpus_router, 0, 850, 120, 3);
corpus!(router_r0_b850_d121_c1, corpus_router, 0, 850, 121, 1);
corpus!(router_r0_b850_d121_c3, corpus_router, 0, 850, 121, 3);
corpus!(router_r0_b850_d200_c1, corpus_router, 0, 850, 200, 1);
corpus!(router_r0_b850_d200_c3, corpus_router, 0, 850, 200, 3);
corpus!(router_r0_b850_d500_c1, corpus_router, 0, 850, 500, 1);
corpus!(router_r0_b850_d500_c3, corpus_router, 0, 850, 500, 3);
corpus!(router_r0_b900_d0_c1, corpus_router, 0, 900, 0, 1);
corpus!(router_r0_b900_d0_c3, corpus_router, 0, 900, 0, 3);
corpus!(router_r0_b900_d30_c1, corpus_router, 0, 900, 30, 1);
corpus!(router_r0_b900_d30_c3, corpus_router, 0, 900, 30, 3);
corpus!(router_r0_b900_d119_c1, corpus_router, 0, 900, 119, 1);
corpus!(router_r0_b900_d119_c3, corpus_router, 0, 900, 119, 3);
corpus!(router_r0_b900_d120_c1, corpus_router, 0, 900, 120, 1);
corpus!(router_r0_b900_d120_c3, corpus_router, 0, 900, 120, 3);
corpus!(router_r0_b900_d121_c1, corpus_router, 0, 900, 121, 1);
corpus!(router_r0_b900_d121_c3, corpus_router, 0, 900, 121, 3);
corpus!(router_r0_b900_d200_c1, corpus_router, 0, 900, 200, 1);
corpus!(router_r0_b900_d200_c3, corpus_router, 0, 900, 200, 3);
corpus!(router_r0_b900_d500_c1, corpus_router, 0, 900, 500, 1);
corpus!(router_r0_b900_d500_c3, corpus_router, 0, 900, 500, 3);
corpus!(router_r0_b950_d0_c1, corpus_router, 0, 950, 0, 1);
corpus!(router_r0_b950_d0_c3, corpus_router, 0, 950, 0, 3);
corpus!(router_r0_b950_d30_c1, corpus_router, 0, 950, 30, 1);
corpus!(router_r0_b950_d30_c3, corpus_router, 0, 950, 30, 3);
corpus!(router_r0_b950_d119_c1, corpus_router, 0, 950, 119, 1);
corpus!(router_r0_b950_d119_c3, corpus_router, 0, 950, 119, 3);
corpus!(router_r0_b950_d120_c1, corpus_router, 0, 950, 120, 1);
corpus!(router_r0_b950_d120_c3, corpus_router, 0, 950, 120, 3);
corpus!(router_r0_b950_d121_c1, corpus_router, 0, 950, 121, 1);
corpus!(router_r0_b950_d121_c3, corpus_router, 0, 950, 121, 3);
corpus!(router_r0_b950_d200_c1, corpus_router, 0, 950, 200, 1);
corpus!(router_r0_b950_d200_c3, corpus_router, 0, 950, 200, 3);
corpus!(router_r0_b950_d500_c1, corpus_router, 0, 950, 500, 1);
corpus!(router_r0_b950_d500_c3, corpus_router, 0, 950, 500, 3);
corpus!(router_r0_b1000_d0_c1, corpus_router, 0, 1000, 0, 1);
corpus!(router_r0_b1000_d0_c3, corpus_router, 0, 1000, 0, 3);
corpus!(router_r0_b1000_d30_c1, corpus_router, 0, 1000, 30, 1);
corpus!(router_r0_b1000_d30_c3, corpus_router, 0, 1000, 30, 3);
corpus!(router_r0_b1000_d119_c1, corpus_router, 0, 1000, 119, 1);
corpus!(router_r0_b1000_d119_c3, corpus_router, 0, 1000, 119, 3);
corpus!(router_r0_b1000_d120_c1, corpus_router, 0, 1000, 120, 1);
corpus!(router_r0_b1000_d120_c3, corpus_router, 0, 1000, 120, 3);
corpus!(router_r0_b1000_d121_c1, corpus_router, 0, 1000, 121, 1);
corpus!(router_r0_b1000_d121_c3, corpus_router, 0, 1000, 121, 3);
corpus!(router_r0_b1000_d200_c1, corpus_router, 0, 1000, 200, 1);
corpus!(router_r0_b1000_d200_c3, corpus_router, 0, 1000, 200, 3);
corpus!(router_r0_b1000_d500_c1, corpus_router, 0, 1000, 500, 1);
corpus!(router_r0_b1000_d500_c3, corpus_router, 0, 1000, 500, 3);
corpus!(router_r1_b0_d0_c1, corpus_router, 1, 0, 0, 1);
corpus!(router_r1_b0_d0_c3, corpus_router, 1, 0, 0, 3);
corpus!(router_r1_b0_d30_c1, corpus_router, 1, 0, 30, 1);
corpus!(router_r1_b0_d30_c3, corpus_router, 1, 0, 30, 3);
corpus!(router_r1_b0_d119_c1, corpus_router, 1, 0, 119, 1);
corpus!(router_r1_b0_d119_c3, corpus_router, 1, 0, 119, 3);
corpus!(router_r1_b0_d120_c1, corpus_router, 1, 0, 120, 1);
corpus!(router_r1_b0_d120_c3, corpus_router, 1, 0, 120, 3);
corpus!(router_r1_b0_d121_c1, corpus_router, 1, 0, 121, 1);
corpus!(router_r1_b0_d121_c3, corpus_router, 1, 0, 121, 3);
corpus!(router_r1_b0_d200_c1, corpus_router, 1, 0, 200, 1);
corpus!(router_r1_b0_d200_c3, corpus_router, 1, 0, 200, 3);
corpus!(router_r1_b0_d500_c1, corpus_router, 1, 0, 500, 1);
corpus!(router_r1_b0_d500_c3, corpus_router, 1, 0, 500, 3);
corpus!(router_r1_b300_d0_c1, corpus_router, 1, 300, 0, 1);
corpus!(router_r1_b300_d0_c3, corpus_router, 1, 300, 0, 3);
corpus!(router_r1_b300_d30_c1, corpus_router, 1, 300, 30, 1);
corpus!(router_r1_b300_d30_c3, corpus_router, 1, 300, 30, 3);
corpus!(router_r1_b300_d119_c1, corpus_router, 1, 300, 119, 1);
corpus!(router_r1_b300_d119_c3, corpus_router, 1, 300, 119, 3);
corpus!(router_r1_b300_d120_c1, corpus_router, 1, 300, 120, 1);
corpus!(router_r1_b300_d120_c3, corpus_router, 1, 300, 120, 3);
corpus!(router_r1_b300_d121_c1, corpus_router, 1, 300, 121, 1);
corpus!(router_r1_b300_d121_c3, corpus_router, 1, 300, 121, 3);
corpus!(router_r1_b300_d200_c1, corpus_router, 1, 300, 200, 1);
corpus!(router_r1_b300_d200_c3, corpus_router, 1, 300, 200, 3);
corpus!(router_r1_b300_d500_c1, corpus_router, 1, 300, 500, 1);
corpus!(router_r1_b300_d500_c3, corpus_router, 1, 300, 500, 3);
corpus!(router_r1_b500_d0_c1, corpus_router, 1, 500, 0, 1);
corpus!(router_r1_b500_d0_c3, corpus_router, 1, 500, 0, 3);
corpus!(router_r1_b500_d30_c1, corpus_router, 1, 500, 30, 1);
corpus!(router_r1_b500_d30_c3, corpus_router, 1, 500, 30, 3);
corpus!(router_r1_b500_d119_c1, corpus_router, 1, 500, 119, 1);
corpus!(router_r1_b500_d119_c3, corpus_router, 1, 500, 119, 3);
corpus!(router_r1_b500_d120_c1, corpus_router, 1, 500, 120, 1);
corpus!(router_r1_b500_d120_c3, corpus_router, 1, 500, 120, 3);
corpus!(router_r1_b500_d121_c1, corpus_router, 1, 500, 121, 1);
corpus!(router_r1_b500_d121_c3, corpus_router, 1, 500, 121, 3);
corpus!(router_r1_b500_d200_c1, corpus_router, 1, 500, 200, 1);
corpus!(router_r1_b500_d200_c3, corpus_router, 1, 500, 200, 3);
corpus!(router_r1_b500_d500_c1, corpus_router, 1, 500, 500, 1);
corpus!(router_r1_b500_d500_c3, corpus_router, 1, 500, 500, 3);
corpus!(router_r1_b649_d0_c1, corpus_router, 1, 649, 0, 1);
corpus!(router_r1_b649_d0_c3, corpus_router, 1, 649, 0, 3);
corpus!(router_r1_b649_d30_c1, corpus_router, 1, 649, 30, 1);
corpus!(router_r1_b649_d30_c3, corpus_router, 1, 649, 30, 3);
corpus!(router_r1_b649_d119_c1, corpus_router, 1, 649, 119, 1);
corpus!(router_r1_b649_d119_c3, corpus_router, 1, 649, 119, 3);
corpus!(router_r1_b649_d120_c1, corpus_router, 1, 649, 120, 1);
corpus!(router_r1_b649_d120_c3, corpus_router, 1, 649, 120, 3);
corpus!(router_r1_b649_d121_c1, corpus_router, 1, 649, 121, 1);
corpus!(router_r1_b649_d121_c3, corpus_router, 1, 649, 121, 3);
corpus!(router_r1_b649_d200_c1, corpus_router, 1, 649, 200, 1);
corpus!(router_r1_b649_d200_c3, corpus_router, 1, 649, 200, 3);
corpus!(router_r1_b649_d500_c1, corpus_router, 1, 649, 500, 1);
corpus!(router_r1_b649_d500_c3, corpus_router, 1, 649, 500, 3);
corpus!(router_r1_b650_d0_c1, corpus_router, 1, 650, 0, 1);
corpus!(router_r1_b650_d0_c3, corpus_router, 1, 650, 0, 3);
corpus!(router_r1_b650_d30_c1, corpus_router, 1, 650, 30, 1);
corpus!(router_r1_b650_d30_c3, corpus_router, 1, 650, 30, 3);
corpus!(router_r1_b650_d119_c1, corpus_router, 1, 650, 119, 1);
corpus!(router_r1_b650_d119_c3, corpus_router, 1, 650, 119, 3);
corpus!(router_r1_b650_d120_c1, corpus_router, 1, 650, 120, 1);
corpus!(router_r1_b650_d120_c3, corpus_router, 1, 650, 120, 3);
corpus!(router_r1_b650_d121_c1, corpus_router, 1, 650, 121, 1);
corpus!(router_r1_b650_d121_c3, corpus_router, 1, 650, 121, 3);
corpus!(router_r1_b650_d200_c1, corpus_router, 1, 650, 200, 1);
corpus!(router_r1_b650_d200_c3, corpus_router, 1, 650, 200, 3);
corpus!(router_r1_b650_d500_c1, corpus_router, 1, 650, 500, 1);
corpus!(router_r1_b650_d500_c3, corpus_router, 1, 650, 500, 3);
corpus!(router_r1_b700_d0_c1, corpus_router, 1, 700, 0, 1);
corpus!(router_r1_b700_d0_c3, corpus_router, 1, 700, 0, 3);
corpus!(router_r1_b700_d30_c1, corpus_router, 1, 700, 30, 1);
corpus!(router_r1_b700_d30_c3, corpus_router, 1, 700, 30, 3);
corpus!(router_r1_b700_d119_c1, corpus_router, 1, 700, 119, 1);
corpus!(router_r1_b700_d119_c3, corpus_router, 1, 700, 119, 3);
corpus!(router_r1_b700_d120_c1, corpus_router, 1, 700, 120, 1);
corpus!(router_r1_b700_d120_c3, corpus_router, 1, 700, 120, 3);
corpus!(router_r1_b700_d121_c1, corpus_router, 1, 700, 121, 1);
corpus!(router_r1_b700_d121_c3, corpus_router, 1, 700, 121, 3);
corpus!(router_r1_b700_d200_c1, corpus_router, 1, 700, 200, 1);
corpus!(router_r1_b700_d200_c3, corpus_router, 1, 700, 200, 3);
corpus!(router_r1_b700_d500_c1, corpus_router, 1, 700, 500, 1);
corpus!(router_r1_b700_d500_c3, corpus_router, 1, 700, 500, 3);
corpus!(router_r1_b760_d0_c1, corpus_router, 1, 760, 0, 1);
corpus!(router_r1_b760_d0_c3, corpus_router, 1, 760, 0, 3);
corpus!(router_r1_b760_d30_c1, corpus_router, 1, 760, 30, 1);
corpus!(router_r1_b760_d30_c3, corpus_router, 1, 760, 30, 3);
corpus!(router_r1_b760_d119_c1, corpus_router, 1, 760, 119, 1);
corpus!(router_r1_b760_d119_c3, corpus_router, 1, 760, 119, 3);
corpus!(router_r1_b760_d120_c1, corpus_router, 1, 760, 120, 1);
corpus!(router_r1_b760_d120_c3, corpus_router, 1, 760, 120, 3);
corpus!(router_r1_b760_d121_c1, corpus_router, 1, 760, 121, 1);
corpus!(router_r1_b760_d121_c3, corpus_router, 1, 760, 121, 3);
corpus!(router_r1_b760_d200_c1, corpus_router, 1, 760, 200, 1);
corpus!(router_r1_b760_d200_c3, corpus_router, 1, 760, 200, 3);
corpus!(router_r1_b760_d500_c1, corpus_router, 1, 760, 500, 1);
corpus!(router_r1_b760_d500_c3, corpus_router, 1, 760, 500, 3);
corpus!(router_r1_b799_d0_c1, corpus_router, 1, 799, 0, 1);
corpus!(router_r1_b799_d0_c3, corpus_router, 1, 799, 0, 3);
corpus!(router_r1_b799_d30_c1, corpus_router, 1, 799, 30, 1);
corpus!(router_r1_b799_d30_c3, corpus_router, 1, 799, 30, 3);
corpus!(router_r1_b799_d119_c1, corpus_router, 1, 799, 119, 1);
corpus!(router_r1_b799_d119_c3, corpus_router, 1, 799, 119, 3);
corpus!(router_r1_b799_d120_c1, corpus_router, 1, 799, 120, 1);
corpus!(router_r1_b799_d120_c3, corpus_router, 1, 799, 120, 3);
corpus!(router_r1_b799_d121_c1, corpus_router, 1, 799, 121, 1);
corpus!(router_r1_b799_d121_c3, corpus_router, 1, 799, 121, 3);
corpus!(router_r1_b799_d200_c1, corpus_router, 1, 799, 200, 1);
corpus!(router_r1_b799_d200_c3, corpus_router, 1, 799, 200, 3);
corpus!(router_r1_b799_d500_c1, corpus_router, 1, 799, 500, 1);
corpus!(router_r1_b799_d500_c3, corpus_router, 1, 799, 500, 3);
corpus!(router_r1_b800_d0_c1, corpus_router, 1, 800, 0, 1);
corpus!(router_r1_b800_d0_c3, corpus_router, 1, 800, 0, 3);
corpus!(router_r1_b800_d30_c1, corpus_router, 1, 800, 30, 1);
corpus!(router_r1_b800_d30_c3, corpus_router, 1, 800, 30, 3);
corpus!(router_r1_b800_d119_c1, corpus_router, 1, 800, 119, 1);
corpus!(router_r1_b800_d119_c3, corpus_router, 1, 800, 119, 3);
corpus!(router_r1_b800_d120_c1, corpus_router, 1, 800, 120, 1);
corpus!(router_r1_b800_d120_c3, corpus_router, 1, 800, 120, 3);
corpus!(router_r1_b800_d121_c1, corpus_router, 1, 800, 121, 1);
corpus!(router_r1_b800_d121_c3, corpus_router, 1, 800, 121, 3);
corpus!(router_r1_b800_d200_c1, corpus_router, 1, 800, 200, 1);
corpus!(router_r1_b800_d200_c3, corpus_router, 1, 800, 200, 3);
corpus!(router_r1_b800_d500_c1, corpus_router, 1, 800, 500, 1);
corpus!(router_r1_b800_d500_c3, corpus_router, 1, 800, 500, 3);
corpus!(router_r1_b850_d0_c1, corpus_router, 1, 850, 0, 1);
corpus!(router_r1_b850_d0_c3, corpus_router, 1, 850, 0, 3);
corpus!(router_r1_b850_d30_c1, corpus_router, 1, 850, 30, 1);
corpus!(router_r1_b850_d30_c3, corpus_router, 1, 850, 30, 3);
corpus!(router_r1_b850_d119_c1, corpus_router, 1, 850, 119, 1);
corpus!(router_r1_b850_d119_c3, corpus_router, 1, 850, 119, 3);
corpus!(router_r1_b850_d120_c1, corpus_router, 1, 850, 120, 1);
corpus!(router_r1_b850_d120_c3, corpus_router, 1, 850, 120, 3);
corpus!(router_r1_b850_d121_c1, corpus_router, 1, 850, 121, 1);
corpus!(router_r1_b850_d121_c3, corpus_router, 1, 850, 121, 3);
corpus!(router_r1_b850_d200_c1, corpus_router, 1, 850, 200, 1);
corpus!(router_r1_b850_d200_c3, corpus_router, 1, 850, 200, 3);
corpus!(router_r1_b850_d500_c1, corpus_router, 1, 850, 500, 1);
corpus!(router_r1_b850_d500_c3, corpus_router, 1, 850, 500, 3);
corpus!(router_r1_b900_d0_c1, corpus_router, 1, 900, 0, 1);
corpus!(router_r1_b900_d0_c3, corpus_router, 1, 900, 0, 3);
corpus!(router_r1_b900_d30_c1, corpus_router, 1, 900, 30, 1);
corpus!(router_r1_b900_d30_c3, corpus_router, 1, 900, 30, 3);
corpus!(router_r1_b900_d119_c1, corpus_router, 1, 900, 119, 1);
corpus!(router_r1_b900_d119_c3, corpus_router, 1, 900, 119, 3);
corpus!(router_r1_b900_d120_c1, corpus_router, 1, 900, 120, 1);
corpus!(router_r1_b900_d120_c3, corpus_router, 1, 900, 120, 3);
corpus!(router_r1_b900_d121_c1, corpus_router, 1, 900, 121, 1);
corpus!(router_r1_b900_d121_c3, corpus_router, 1, 900, 121, 3);
corpus!(router_r1_b900_d200_c1, corpus_router, 1, 900, 200, 1);
corpus!(router_r1_b900_d200_c3, corpus_router, 1, 900, 200, 3);
corpus!(router_r1_b900_d500_c1, corpus_router, 1, 900, 500, 1);
corpus!(router_r1_b900_d500_c3, corpus_router, 1, 900, 500, 3);
corpus!(router_r1_b950_d0_c1, corpus_router, 1, 950, 0, 1);
corpus!(router_r1_b950_d0_c3, corpus_router, 1, 950, 0, 3);
corpus!(router_r1_b950_d30_c1, corpus_router, 1, 950, 30, 1);
corpus!(router_r1_b950_d30_c3, corpus_router, 1, 950, 30, 3);
corpus!(router_r1_b950_d119_c1, corpus_router, 1, 950, 119, 1);
corpus!(router_r1_b950_d119_c3, corpus_router, 1, 950, 119, 3);
corpus!(router_r1_b950_d120_c1, corpus_router, 1, 950, 120, 1);
corpus!(router_r1_b950_d120_c3, corpus_router, 1, 950, 120, 3);
corpus!(router_r1_b950_d121_c1, corpus_router, 1, 950, 121, 1);
corpus!(router_r1_b950_d121_c3, corpus_router, 1, 950, 121, 3);
corpus!(router_r1_b950_d200_c1, corpus_router, 1, 950, 200, 1);
corpus!(router_r1_b950_d200_c3, corpus_router, 1, 950, 200, 3);
corpus!(router_r1_b950_d500_c1, corpus_router, 1, 950, 500, 1);
corpus!(router_r1_b950_d500_c3, corpus_router, 1, 950, 500, 3);
corpus!(router_r1_b1000_d0_c1, corpus_router, 1, 1000, 0, 1);
corpus!(router_r1_b1000_d0_c3, corpus_router, 1, 1000, 0, 3);
corpus!(router_r1_b1000_d30_c1, corpus_router, 1, 1000, 30, 1);
corpus!(router_r1_b1000_d30_c3, corpus_router, 1, 1000, 30, 3);
corpus!(router_r1_b1000_d119_c1, corpus_router, 1, 1000, 119, 1);
corpus!(router_r1_b1000_d119_c3, corpus_router, 1, 1000, 119, 3);
corpus!(router_r1_b1000_d120_c1, corpus_router, 1, 1000, 120, 1);
corpus!(router_r1_b1000_d120_c3, corpus_router, 1, 1000, 120, 3);
corpus!(router_r1_b1000_d121_c1, corpus_router, 1, 1000, 121, 1);
corpus!(router_r1_b1000_d121_c3, corpus_router, 1, 1000, 121, 3);
corpus!(router_r1_b1000_d200_c1, corpus_router, 1, 1000, 200, 1);
corpus!(router_r1_b1000_d200_c3, corpus_router, 1, 1000, 200, 3);
corpus!(router_r1_b1000_d500_c1, corpus_router, 1, 1000, 500, 1);
corpus!(router_r1_b1000_d500_c3, corpus_router, 1, 1000, 500, 3);
corpus!(router_r2_b0_d0_c1, corpus_router, 2, 0, 0, 1);
corpus!(router_r2_b0_d0_c3, corpus_router, 2, 0, 0, 3);
corpus!(router_r2_b0_d30_c1, corpus_router, 2, 0, 30, 1);
corpus!(router_r2_b0_d30_c3, corpus_router, 2, 0, 30, 3);
corpus!(router_r2_b0_d119_c1, corpus_router, 2, 0, 119, 1);
corpus!(router_r2_b0_d119_c3, corpus_router, 2, 0, 119, 3);
corpus!(router_r2_b0_d120_c1, corpus_router, 2, 0, 120, 1);
corpus!(router_r2_b0_d120_c3, corpus_router, 2, 0, 120, 3);
corpus!(router_r2_b0_d121_c1, corpus_router, 2, 0, 121, 1);
corpus!(router_r2_b0_d121_c3, corpus_router, 2, 0, 121, 3);
corpus!(router_r2_b0_d200_c1, corpus_router, 2, 0, 200, 1);
corpus!(router_r2_b0_d200_c3, corpus_router, 2, 0, 200, 3);
corpus!(router_r2_b0_d500_c1, corpus_router, 2, 0, 500, 1);
corpus!(router_r2_b0_d500_c3, corpus_router, 2, 0, 500, 3);
corpus!(router_r2_b300_d0_c1, corpus_router, 2, 300, 0, 1);
corpus!(router_r2_b300_d0_c3, corpus_router, 2, 300, 0, 3);
corpus!(router_r2_b300_d30_c1, corpus_router, 2, 300, 30, 1);
corpus!(router_r2_b300_d30_c3, corpus_router, 2, 300, 30, 3);
corpus!(router_r2_b300_d119_c1, corpus_router, 2, 300, 119, 1);
corpus!(router_r2_b300_d119_c3, corpus_router, 2, 300, 119, 3);
corpus!(router_r2_b300_d120_c1, corpus_router, 2, 300, 120, 1);
corpus!(router_r2_b300_d120_c3, corpus_router, 2, 300, 120, 3);
corpus!(router_r2_b300_d121_c1, corpus_router, 2, 300, 121, 1);
corpus!(router_r2_b300_d121_c3, corpus_router, 2, 300, 121, 3);
corpus!(router_r2_b300_d200_c1, corpus_router, 2, 300, 200, 1);
corpus!(router_r2_b300_d200_c3, corpus_router, 2, 300, 200, 3);
corpus!(router_r2_b300_d500_c1, corpus_router, 2, 300, 500, 1);
corpus!(router_r2_b300_d500_c3, corpus_router, 2, 300, 500, 3);
corpus!(router_r2_b500_d0_c1, corpus_router, 2, 500, 0, 1);
corpus!(router_r2_b500_d0_c3, corpus_router, 2, 500, 0, 3);
corpus!(router_r2_b500_d30_c1, corpus_router, 2, 500, 30, 1);
corpus!(router_r2_b500_d30_c3, corpus_router, 2, 500, 30, 3);
corpus!(router_r2_b500_d119_c1, corpus_router, 2, 500, 119, 1);
corpus!(router_r2_b500_d119_c3, corpus_router, 2, 500, 119, 3);
corpus!(router_r2_b500_d120_c1, corpus_router, 2, 500, 120, 1);
corpus!(router_r2_b500_d120_c3, corpus_router, 2, 500, 120, 3);
corpus!(router_r2_b500_d121_c1, corpus_router, 2, 500, 121, 1);
corpus!(router_r2_b500_d121_c3, corpus_router, 2, 500, 121, 3);
corpus!(router_r2_b500_d200_c1, corpus_router, 2, 500, 200, 1);
corpus!(router_r2_b500_d200_c3, corpus_router, 2, 500, 200, 3);
corpus!(router_r2_b500_d500_c1, corpus_router, 2, 500, 500, 1);
corpus!(router_r2_b500_d500_c3, corpus_router, 2, 500, 500, 3);
corpus!(router_r2_b649_d0_c1, corpus_router, 2, 649, 0, 1);
corpus!(router_r2_b649_d0_c3, corpus_router, 2, 649, 0, 3);
corpus!(router_r2_b649_d30_c1, corpus_router, 2, 649, 30, 1);
corpus!(router_r2_b649_d30_c3, corpus_router, 2, 649, 30, 3);
corpus!(router_r2_b649_d119_c1, corpus_router, 2, 649, 119, 1);
corpus!(router_r2_b649_d119_c3, corpus_router, 2, 649, 119, 3);
corpus!(router_r2_b649_d120_c1, corpus_router, 2, 649, 120, 1);
corpus!(router_r2_b649_d120_c3, corpus_router, 2, 649, 120, 3);
corpus!(router_r2_b649_d121_c1, corpus_router, 2, 649, 121, 1);
corpus!(router_r2_b649_d121_c3, corpus_router, 2, 649, 121, 3);
corpus!(router_r2_b649_d200_c1, corpus_router, 2, 649, 200, 1);
corpus!(router_r2_b649_d200_c3, corpus_router, 2, 649, 200, 3);
corpus!(router_r2_b649_d500_c1, corpus_router, 2, 649, 500, 1);
corpus!(router_r2_b649_d500_c3, corpus_router, 2, 649, 500, 3);
corpus!(router_r2_b650_d0_c1, corpus_router, 2, 650, 0, 1);
corpus!(router_r2_b650_d0_c3, corpus_router, 2, 650, 0, 3);
corpus!(router_r2_b650_d30_c1, corpus_router, 2, 650, 30, 1);
corpus!(router_r2_b650_d30_c3, corpus_router, 2, 650, 30, 3);
corpus!(router_r2_b650_d119_c1, corpus_router, 2, 650, 119, 1);
corpus!(router_r2_b650_d119_c3, corpus_router, 2, 650, 119, 3);
corpus!(router_r2_b650_d120_c1, corpus_router, 2, 650, 120, 1);
corpus!(router_r2_b650_d120_c3, corpus_router, 2, 650, 120, 3);
corpus!(router_r2_b650_d121_c1, corpus_router, 2, 650, 121, 1);
corpus!(router_r2_b650_d121_c3, corpus_router, 2, 650, 121, 3);
corpus!(router_r2_b650_d200_c1, corpus_router, 2, 650, 200, 1);
corpus!(router_r2_b650_d200_c3, corpus_router, 2, 650, 200, 3);
corpus!(router_r2_b650_d500_c1, corpus_router, 2, 650, 500, 1);
corpus!(router_r2_b650_d500_c3, corpus_router, 2, 650, 500, 3);
corpus!(router_r2_b700_d0_c1, corpus_router, 2, 700, 0, 1);
corpus!(router_r2_b700_d0_c3, corpus_router, 2, 700, 0, 3);
corpus!(router_r2_b700_d30_c1, corpus_router, 2, 700, 30, 1);
corpus!(router_r2_b700_d30_c3, corpus_router, 2, 700, 30, 3);
corpus!(router_r2_b700_d119_c1, corpus_router, 2, 700, 119, 1);
corpus!(router_r2_b700_d119_c3, corpus_router, 2, 700, 119, 3);
corpus!(router_r2_b700_d120_c1, corpus_router, 2, 700, 120, 1);
corpus!(router_r2_b700_d120_c3, corpus_router, 2, 700, 120, 3);
corpus!(router_r2_b700_d121_c1, corpus_router, 2, 700, 121, 1);
corpus!(router_r2_b700_d121_c3, corpus_router, 2, 700, 121, 3);
corpus!(router_r2_b700_d200_c1, corpus_router, 2, 700, 200, 1);
corpus!(router_r2_b700_d200_c3, corpus_router, 2, 700, 200, 3);
corpus!(router_r2_b700_d500_c1, corpus_router, 2, 700, 500, 1);
corpus!(router_r2_b700_d500_c3, corpus_router, 2, 700, 500, 3);
corpus!(router_r2_b760_d0_c1, corpus_router, 2, 760, 0, 1);
corpus!(router_r2_b760_d0_c3, corpus_router, 2, 760, 0, 3);
corpus!(router_r2_b760_d30_c1, corpus_router, 2, 760, 30, 1);
corpus!(router_r2_b760_d30_c3, corpus_router, 2, 760, 30, 3);
corpus!(router_r2_b760_d119_c1, corpus_router, 2, 760, 119, 1);
corpus!(router_r2_b760_d119_c3, corpus_router, 2, 760, 119, 3);
corpus!(router_r2_b760_d120_c1, corpus_router, 2, 760, 120, 1);
corpus!(router_r2_b760_d120_c3, corpus_router, 2, 760, 120, 3);
corpus!(router_r2_b760_d121_c1, corpus_router, 2, 760, 121, 1);
corpus!(router_r2_b760_d121_c3, corpus_router, 2, 760, 121, 3);
corpus!(router_r2_b760_d200_c1, corpus_router, 2, 760, 200, 1);
corpus!(router_r2_b760_d200_c3, corpus_router, 2, 760, 200, 3);
corpus!(router_r2_b760_d500_c1, corpus_router, 2, 760, 500, 1);
corpus!(router_r2_b760_d500_c3, corpus_router, 2, 760, 500, 3);
corpus!(router_r2_b799_d0_c1, corpus_router, 2, 799, 0, 1);
corpus!(router_r2_b799_d0_c3, corpus_router, 2, 799, 0, 3);
corpus!(router_r2_b799_d30_c1, corpus_router, 2, 799, 30, 1);
corpus!(router_r2_b799_d30_c3, corpus_router, 2, 799, 30, 3);
corpus!(router_r2_b799_d119_c1, corpus_router, 2, 799, 119, 1);
corpus!(router_r2_b799_d119_c3, corpus_router, 2, 799, 119, 3);
corpus!(router_r2_b799_d120_c1, corpus_router, 2, 799, 120, 1);
corpus!(router_r2_b799_d120_c3, corpus_router, 2, 799, 120, 3);
corpus!(router_r2_b799_d121_c1, corpus_router, 2, 799, 121, 1);
corpus!(router_r2_b799_d121_c3, corpus_router, 2, 799, 121, 3);
corpus!(router_r2_b799_d200_c1, corpus_router, 2, 799, 200, 1);
corpus!(router_r2_b799_d200_c3, corpus_router, 2, 799, 200, 3);
corpus!(router_r2_b799_d500_c1, corpus_router, 2, 799, 500, 1);
corpus!(router_r2_b799_d500_c3, corpus_router, 2, 799, 500, 3);
corpus!(router_r2_b800_d0_c1, corpus_router, 2, 800, 0, 1);
corpus!(router_r2_b800_d0_c3, corpus_router, 2, 800, 0, 3);
corpus!(router_r2_b800_d30_c1, corpus_router, 2, 800, 30, 1);
corpus!(router_r2_b800_d30_c3, corpus_router, 2, 800, 30, 3);
corpus!(router_r2_b800_d119_c1, corpus_router, 2, 800, 119, 1);
corpus!(router_r2_b800_d119_c3, corpus_router, 2, 800, 119, 3);
corpus!(router_r2_b800_d120_c1, corpus_router, 2, 800, 120, 1);
corpus!(router_r2_b800_d120_c3, corpus_router, 2, 800, 120, 3);
corpus!(router_r2_b800_d121_c1, corpus_router, 2, 800, 121, 1);
corpus!(router_r2_b800_d121_c3, corpus_router, 2, 800, 121, 3);
corpus!(router_r2_b800_d200_c1, corpus_router, 2, 800, 200, 1);
corpus!(router_r2_b800_d200_c3, corpus_router, 2, 800, 200, 3);
corpus!(router_r2_b800_d500_c1, corpus_router, 2, 800, 500, 1);
corpus!(router_r2_b800_d500_c3, corpus_router, 2, 800, 500, 3);
corpus!(router_r2_b850_d0_c1, corpus_router, 2, 850, 0, 1);
corpus!(router_r2_b850_d0_c3, corpus_router, 2, 850, 0, 3);
corpus!(router_r2_b850_d30_c1, corpus_router, 2, 850, 30, 1);
corpus!(router_r2_b850_d30_c3, corpus_router, 2, 850, 30, 3);
corpus!(router_r2_b850_d119_c1, corpus_router, 2, 850, 119, 1);
corpus!(router_r2_b850_d119_c3, corpus_router, 2, 850, 119, 3);
corpus!(router_r2_b850_d120_c1, corpus_router, 2, 850, 120, 1);
corpus!(router_r2_b850_d120_c3, corpus_router, 2, 850, 120, 3);
corpus!(router_r2_b850_d121_c1, corpus_router, 2, 850, 121, 1);
corpus!(router_r2_b850_d121_c3, corpus_router, 2, 850, 121, 3);
corpus!(router_r2_b850_d200_c1, corpus_router, 2, 850, 200, 1);
corpus!(router_r2_b850_d200_c3, corpus_router, 2, 850, 200, 3);
corpus!(router_r2_b850_d500_c1, corpus_router, 2, 850, 500, 1);
corpus!(router_r2_b850_d500_c3, corpus_router, 2, 850, 500, 3);
corpus!(router_r2_b900_d0_c1, corpus_router, 2, 900, 0, 1);
corpus!(router_r2_b900_d0_c3, corpus_router, 2, 900, 0, 3);
corpus!(router_r2_b900_d30_c1, corpus_router, 2, 900, 30, 1);
corpus!(router_r2_b900_d30_c3, corpus_router, 2, 900, 30, 3);
corpus!(router_r2_b900_d119_c1, corpus_router, 2, 900, 119, 1);
corpus!(router_r2_b900_d119_c3, corpus_router, 2, 900, 119, 3);
corpus!(router_r2_b900_d120_c1, corpus_router, 2, 900, 120, 1);
corpus!(router_r2_b900_d120_c3, corpus_router, 2, 900, 120, 3);
corpus!(router_r2_b900_d121_c1, corpus_router, 2, 900, 121, 1);
corpus!(router_r2_b900_d121_c3, corpus_router, 2, 900, 121, 3);
corpus!(router_r2_b900_d200_c1, corpus_router, 2, 900, 200, 1);
corpus!(router_r2_b900_d200_c3, corpus_router, 2, 900, 200, 3);
corpus!(router_r2_b900_d500_c1, corpus_router, 2, 900, 500, 1);
corpus!(router_r2_b900_d500_c3, corpus_router, 2, 900, 500, 3);
corpus!(router_r2_b950_d0_c1, corpus_router, 2, 950, 0, 1);
corpus!(router_r2_b950_d0_c3, corpus_router, 2, 950, 0, 3);
corpus!(router_r2_b950_d30_c1, corpus_router, 2, 950, 30, 1);
corpus!(router_r2_b950_d30_c3, corpus_router, 2, 950, 30, 3);
corpus!(router_r2_b950_d119_c1, corpus_router, 2, 950, 119, 1);
corpus!(router_r2_b950_d119_c3, corpus_router, 2, 950, 119, 3);
corpus!(router_r2_b950_d120_c1, corpus_router, 2, 950, 120, 1);
corpus!(router_r2_b950_d120_c3, corpus_router, 2, 950, 120, 3);
corpus!(router_r2_b950_d121_c1, corpus_router, 2, 950, 121, 1);
corpus!(router_r2_b950_d121_c3, corpus_router, 2, 950, 121, 3);
corpus!(router_r2_b950_d200_c1, corpus_router, 2, 950, 200, 1);
corpus!(router_r2_b950_d200_c3, corpus_router, 2, 950, 200, 3);
corpus!(router_r2_b950_d500_c1, corpus_router, 2, 950, 500, 1);
corpus!(router_r2_b950_d500_c3, corpus_router, 2, 950, 500, 3);
corpus!(router_r2_b1000_d0_c1, corpus_router, 2, 1000, 0, 1);
corpus!(router_r2_b1000_d0_c3, corpus_router, 2, 1000, 0, 3);
corpus!(router_r2_b1000_d30_c1, corpus_router, 2, 1000, 30, 1);
corpus!(router_r2_b1000_d30_c3, corpus_router, 2, 1000, 30, 3);
corpus!(router_r2_b1000_d119_c1, corpus_router, 2, 1000, 119, 1);
corpus!(router_r2_b1000_d119_c3, corpus_router, 2, 1000, 119, 3);
corpus!(router_r2_b1000_d120_c1, corpus_router, 2, 1000, 120, 1);
corpus!(router_r2_b1000_d120_c3, corpus_router, 2, 1000, 120, 3);
corpus!(router_r2_b1000_d121_c1, corpus_router, 2, 1000, 121, 1);
corpus!(router_r2_b1000_d121_c3, corpus_router, 2, 1000, 121, 3);
corpus!(router_r2_b1000_d200_c1, corpus_router, 2, 1000, 200, 1);
corpus!(router_r2_b1000_d200_c3, corpus_router, 2, 1000, 200, 3);
corpus!(router_r2_b1000_d500_c1, corpus_router, 2, 1000, 500, 1);
corpus!(router_r2_b1000_d500_c3, corpus_router, 2, 1000, 500, 3);
corpus!(kalibrasi_r0_raw0, corpus_kalibrasi, 0, 0);
corpus!(kalibrasi_r0_raw25, corpus_kalibrasi, 0, 25);
corpus!(kalibrasi_r0_raw50, corpus_kalibrasi, 0, 50);
corpus!(kalibrasi_r0_raw75, corpus_kalibrasi, 0, 75);
corpus!(kalibrasi_r0_raw100, corpus_kalibrasi, 0, 100);
corpus!(kalibrasi_r0_raw125, corpus_kalibrasi, 0, 125);
corpus!(kalibrasi_r0_raw150, corpus_kalibrasi, 0, 150);
corpus!(kalibrasi_r0_raw175, corpus_kalibrasi, 0, 175);
corpus!(kalibrasi_r0_raw200, corpus_kalibrasi, 0, 200);
corpus!(kalibrasi_r0_raw225, corpus_kalibrasi, 0, 225);
corpus!(kalibrasi_r0_raw250, corpus_kalibrasi, 0, 250);
corpus!(kalibrasi_r0_raw275, corpus_kalibrasi, 0, 275);
corpus!(kalibrasi_r0_raw300, corpus_kalibrasi, 0, 300);
corpus!(kalibrasi_r0_raw325, corpus_kalibrasi, 0, 325);
corpus!(kalibrasi_r0_raw350, corpus_kalibrasi, 0, 350);
corpus!(kalibrasi_r0_raw375, corpus_kalibrasi, 0, 375);
corpus!(kalibrasi_r0_raw400, corpus_kalibrasi, 0, 400);
corpus!(kalibrasi_r0_raw425, corpus_kalibrasi, 0, 425);
corpus!(kalibrasi_r0_raw450, corpus_kalibrasi, 0, 450);
corpus!(kalibrasi_r0_raw475, corpus_kalibrasi, 0, 475);
corpus!(kalibrasi_r0_raw500, corpus_kalibrasi, 0, 500);
corpus!(kalibrasi_r0_raw525, corpus_kalibrasi, 0, 525);
corpus!(kalibrasi_r0_raw550, corpus_kalibrasi, 0, 550);
corpus!(kalibrasi_r0_raw575, corpus_kalibrasi, 0, 575);
corpus!(kalibrasi_r0_raw600, corpus_kalibrasi, 0, 600);
corpus!(kalibrasi_r0_raw625, corpus_kalibrasi, 0, 625);
corpus!(kalibrasi_r0_raw650, corpus_kalibrasi, 0, 650);
corpus!(kalibrasi_r0_raw675, corpus_kalibrasi, 0, 675);
corpus!(kalibrasi_r0_raw700, corpus_kalibrasi, 0, 700);
corpus!(kalibrasi_r0_raw725, corpus_kalibrasi, 0, 725);
corpus!(kalibrasi_r0_raw750, corpus_kalibrasi, 0, 750);
corpus!(kalibrasi_r0_raw775, corpus_kalibrasi, 0, 775);
corpus!(kalibrasi_r0_raw800, corpus_kalibrasi, 0, 800);
corpus!(kalibrasi_r0_raw825, corpus_kalibrasi, 0, 825);
corpus!(kalibrasi_r0_raw850, corpus_kalibrasi, 0, 850);
corpus!(kalibrasi_r0_raw875, corpus_kalibrasi, 0, 875);
corpus!(kalibrasi_r0_raw900, corpus_kalibrasi, 0, 900);
corpus!(kalibrasi_r0_raw925, corpus_kalibrasi, 0, 925);
corpus!(kalibrasi_r0_raw950, corpus_kalibrasi, 0, 950);
corpus!(kalibrasi_r0_raw975, corpus_kalibrasi, 0, 975);
corpus!(kalibrasi_r0_raw1000, corpus_kalibrasi, 0, 1000);
corpus!(kalibrasi_r1_raw0, corpus_kalibrasi, 1, 0);
corpus!(kalibrasi_r1_raw25, corpus_kalibrasi, 1, 25);
corpus!(kalibrasi_r1_raw50, corpus_kalibrasi, 1, 50);
corpus!(kalibrasi_r1_raw75, corpus_kalibrasi, 1, 75);
corpus!(kalibrasi_r1_raw100, corpus_kalibrasi, 1, 100);
corpus!(kalibrasi_r1_raw125, corpus_kalibrasi, 1, 125);
corpus!(kalibrasi_r1_raw150, corpus_kalibrasi, 1, 150);
corpus!(kalibrasi_r1_raw175, corpus_kalibrasi, 1, 175);
corpus!(kalibrasi_r1_raw200, corpus_kalibrasi, 1, 200);
corpus!(kalibrasi_r1_raw225, corpus_kalibrasi, 1, 225);
corpus!(kalibrasi_r1_raw250, corpus_kalibrasi, 1, 250);
corpus!(kalibrasi_r1_raw275, corpus_kalibrasi, 1, 275);
corpus!(kalibrasi_r1_raw300, corpus_kalibrasi, 1, 300);
corpus!(kalibrasi_r1_raw325, corpus_kalibrasi, 1, 325);
corpus!(kalibrasi_r1_raw350, corpus_kalibrasi, 1, 350);
corpus!(kalibrasi_r1_raw375, corpus_kalibrasi, 1, 375);
corpus!(kalibrasi_r1_raw400, corpus_kalibrasi, 1, 400);
corpus!(kalibrasi_r1_raw425, corpus_kalibrasi, 1, 425);
corpus!(kalibrasi_r1_raw450, corpus_kalibrasi, 1, 450);
corpus!(kalibrasi_r1_raw475, corpus_kalibrasi, 1, 475);
corpus!(kalibrasi_r1_raw500, corpus_kalibrasi, 1, 500);
corpus!(kalibrasi_r1_raw525, corpus_kalibrasi, 1, 525);
corpus!(kalibrasi_r1_raw550, corpus_kalibrasi, 1, 550);
corpus!(kalibrasi_r1_raw575, corpus_kalibrasi, 1, 575);
corpus!(kalibrasi_r1_raw600, corpus_kalibrasi, 1, 600);
corpus!(kalibrasi_r1_raw625, corpus_kalibrasi, 1, 625);
corpus!(kalibrasi_r1_raw650, corpus_kalibrasi, 1, 650);
corpus!(kalibrasi_r1_raw675, corpus_kalibrasi, 1, 675);
corpus!(kalibrasi_r1_raw700, corpus_kalibrasi, 1, 700);
corpus!(kalibrasi_r1_raw725, corpus_kalibrasi, 1, 725);
corpus!(kalibrasi_r1_raw750, corpus_kalibrasi, 1, 750);
corpus!(kalibrasi_r1_raw775, corpus_kalibrasi, 1, 775);
corpus!(kalibrasi_r1_raw800, corpus_kalibrasi, 1, 800);
corpus!(kalibrasi_r1_raw825, corpus_kalibrasi, 1, 825);
corpus!(kalibrasi_r1_raw850, corpus_kalibrasi, 1, 850);
corpus!(kalibrasi_r1_raw875, corpus_kalibrasi, 1, 875);
corpus!(kalibrasi_r1_raw900, corpus_kalibrasi, 1, 900);
corpus!(kalibrasi_r1_raw925, corpus_kalibrasi, 1, 925);
corpus!(kalibrasi_r1_raw950, corpus_kalibrasi, 1, 950);
corpus!(kalibrasi_r1_raw975, corpus_kalibrasi, 1, 975);
corpus!(kalibrasi_r1_raw1000, corpus_kalibrasi, 1, 1000);
corpus!(kalibrasi_r2_raw0, corpus_kalibrasi, 2, 0);
corpus!(kalibrasi_r2_raw25, corpus_kalibrasi, 2, 25);
corpus!(kalibrasi_r2_raw50, corpus_kalibrasi, 2, 50);
corpus!(kalibrasi_r2_raw75, corpus_kalibrasi, 2, 75);
corpus!(kalibrasi_r2_raw100, corpus_kalibrasi, 2, 100);
corpus!(kalibrasi_r2_raw125, corpus_kalibrasi, 2, 125);
corpus!(kalibrasi_r2_raw150, corpus_kalibrasi, 2, 150);
corpus!(kalibrasi_r2_raw175, corpus_kalibrasi, 2, 175);
corpus!(kalibrasi_r2_raw200, corpus_kalibrasi, 2, 200);
corpus!(kalibrasi_r2_raw225, corpus_kalibrasi, 2, 225);
corpus!(kalibrasi_r2_raw250, corpus_kalibrasi, 2, 250);
corpus!(kalibrasi_r2_raw275, corpus_kalibrasi, 2, 275);
corpus!(kalibrasi_r2_raw300, corpus_kalibrasi, 2, 300);
corpus!(kalibrasi_r2_raw325, corpus_kalibrasi, 2, 325);
corpus!(kalibrasi_r2_raw350, corpus_kalibrasi, 2, 350);
corpus!(kalibrasi_r2_raw375, corpus_kalibrasi, 2, 375);
corpus!(kalibrasi_r2_raw400, corpus_kalibrasi, 2, 400);
corpus!(kalibrasi_r2_raw425, corpus_kalibrasi, 2, 425);
corpus!(kalibrasi_r2_raw450, corpus_kalibrasi, 2, 450);
corpus!(kalibrasi_r2_raw475, corpus_kalibrasi, 2, 475);
corpus!(kalibrasi_r2_raw500, corpus_kalibrasi, 2, 500);
corpus!(kalibrasi_r2_raw525, corpus_kalibrasi, 2, 525);
corpus!(kalibrasi_r2_raw550, corpus_kalibrasi, 2, 550);
corpus!(kalibrasi_r2_raw575, corpus_kalibrasi, 2, 575);
corpus!(kalibrasi_r2_raw600, corpus_kalibrasi, 2, 600);
corpus!(kalibrasi_r2_raw625, corpus_kalibrasi, 2, 625);
corpus!(kalibrasi_r2_raw650, corpus_kalibrasi, 2, 650);
corpus!(kalibrasi_r2_raw675, corpus_kalibrasi, 2, 675);
corpus!(kalibrasi_r2_raw700, corpus_kalibrasi, 2, 700);
corpus!(kalibrasi_r2_raw725, corpus_kalibrasi, 2, 725);
corpus!(kalibrasi_r2_raw750, corpus_kalibrasi, 2, 750);
corpus!(kalibrasi_r2_raw775, corpus_kalibrasi, 2, 775);
corpus!(kalibrasi_r2_raw800, corpus_kalibrasi, 2, 800);
corpus!(kalibrasi_r2_raw825, corpus_kalibrasi, 2, 825);
corpus!(kalibrasi_r2_raw850, corpus_kalibrasi, 2, 850);
corpus!(kalibrasi_r2_raw875, corpus_kalibrasi, 2, 875);
corpus!(kalibrasi_r2_raw900, corpus_kalibrasi, 2, 900);
corpus!(kalibrasi_r2_raw925, corpus_kalibrasi, 2, 925);
corpus!(kalibrasi_r2_raw950, corpus_kalibrasi, 2, 950);
corpus!(kalibrasi_r2_raw975, corpus_kalibrasi, 2, 975);
corpus!(kalibrasi_r2_raw1000, corpus_kalibrasi, 2, 1000);
corpus!(merge_dx0_dy0_sama, corpus_merge, 0, 0, true);
corpus!(merge_dx0_dy0_beda, corpus_merge, 0, 0, false);
corpus!(merge_dx0_dy2_sama, corpus_merge, 0, 2, true);
corpus!(merge_dx0_dy2_beda, corpus_merge, 0, 2, false);
corpus!(merge_dx0_dy4_sama, corpus_merge, 0, 4, true);
corpus!(merge_dx0_dy4_beda, corpus_merge, 0, 4, false);
corpus!(merge_dx0_dy8_sama, corpus_merge, 0, 8, true);
corpus!(merge_dx0_dy8_beda, corpus_merge, 0, 8, false);
corpus!(merge_dx0_dy16_sama, corpus_merge, 0, 16, true);
corpus!(merge_dx0_dy16_beda, corpus_merge, 0, 16, false);
corpus!(merge_dx0_dy32_sama, corpus_merge, 0, 32, true);
corpus!(merge_dx0_dy32_beda, corpus_merge, 0, 32, false);
corpus!(merge_dx4_dy0_sama, corpus_merge, 4, 0, true);
corpus!(merge_dx4_dy0_beda, corpus_merge, 4, 0, false);
corpus!(merge_dx4_dy2_sama, corpus_merge, 4, 2, true);
corpus!(merge_dx4_dy2_beda, corpus_merge, 4, 2, false);
corpus!(merge_dx4_dy4_sama, corpus_merge, 4, 4, true);
corpus!(merge_dx4_dy4_beda, corpus_merge, 4, 4, false);
corpus!(merge_dx4_dy8_sama, corpus_merge, 4, 8, true);
corpus!(merge_dx4_dy8_beda, corpus_merge, 4, 8, false);
corpus!(merge_dx4_dy16_sama, corpus_merge, 4, 16, true);
corpus!(merge_dx4_dy16_beda, corpus_merge, 4, 16, false);
corpus!(merge_dx4_dy32_sama, corpus_merge, 4, 32, true);
corpus!(merge_dx4_dy32_beda, corpus_merge, 4, 32, false);
corpus!(merge_dx8_dy0_sama, corpus_merge, 8, 0, true);
corpus!(merge_dx8_dy0_beda, corpus_merge, 8, 0, false);
corpus!(merge_dx8_dy2_sama, corpus_merge, 8, 2, true);
corpus!(merge_dx8_dy2_beda, corpus_merge, 8, 2, false);
corpus!(merge_dx8_dy4_sama, corpus_merge, 8, 4, true);
corpus!(merge_dx8_dy4_beda, corpus_merge, 8, 4, false);
corpus!(merge_dx8_dy8_sama, corpus_merge, 8, 8, true);
corpus!(merge_dx8_dy8_beda, corpus_merge, 8, 8, false);
corpus!(merge_dx8_dy16_sama, corpus_merge, 8, 16, true);
corpus!(merge_dx8_dy16_beda, corpus_merge, 8, 16, false);
corpus!(merge_dx8_dy32_sama, corpus_merge, 8, 32, true);
corpus!(merge_dx8_dy32_beda, corpus_merge, 8, 32, false);
corpus!(merge_dx12_dy0_sama, corpus_merge, 12, 0, true);
corpus!(merge_dx12_dy0_beda, corpus_merge, 12, 0, false);
corpus!(merge_dx12_dy2_sama, corpus_merge, 12, 2, true);
corpus!(merge_dx12_dy2_beda, corpus_merge, 12, 2, false);
corpus!(merge_dx12_dy4_sama, corpus_merge, 12, 4, true);
corpus!(merge_dx12_dy4_beda, corpus_merge, 12, 4, false);
corpus!(merge_dx12_dy8_sama, corpus_merge, 12, 8, true);
corpus!(merge_dx12_dy8_beda, corpus_merge, 12, 8, false);
corpus!(merge_dx12_dy16_sama, corpus_merge, 12, 16, true);
corpus!(merge_dx12_dy16_beda, corpus_merge, 12, 16, false);
corpus!(merge_dx12_dy32_sama, corpus_merge, 12, 32, true);
corpus!(merge_dx12_dy32_beda, corpus_merge, 12, 32, false);
corpus!(merge_dx16_dy0_sama, corpus_merge, 16, 0, true);
corpus!(merge_dx16_dy0_beda, corpus_merge, 16, 0, false);
corpus!(merge_dx16_dy2_sama, corpus_merge, 16, 2, true);
corpus!(merge_dx16_dy2_beda, corpus_merge, 16, 2, false);
corpus!(merge_dx16_dy4_sama, corpus_merge, 16, 4, true);
corpus!(merge_dx16_dy4_beda, corpus_merge, 16, 4, false);
corpus!(merge_dx16_dy8_sama, corpus_merge, 16, 8, true);
corpus!(merge_dx16_dy8_beda, corpus_merge, 16, 8, false);
corpus!(merge_dx16_dy16_sama, corpus_merge, 16, 16, true);
corpus!(merge_dx16_dy16_beda, corpus_merge, 16, 16, false);
corpus!(merge_dx16_dy32_sama, corpus_merge, 16, 32, true);
corpus!(merge_dx16_dy32_beda, corpus_merge, 16, 32, false);
corpus!(merge_dx24_dy0_sama, corpus_merge, 24, 0, true);
corpus!(merge_dx24_dy0_beda, corpus_merge, 24, 0, false);
corpus!(merge_dx24_dy2_sama, corpus_merge, 24, 2, true);
corpus!(merge_dx24_dy2_beda, corpus_merge, 24, 2, false);
corpus!(merge_dx24_dy4_sama, corpus_merge, 24, 4, true);
corpus!(merge_dx24_dy4_beda, corpus_merge, 24, 4, false);
corpus!(merge_dx24_dy8_sama, corpus_merge, 24, 8, true);
corpus!(merge_dx24_dy8_beda, corpus_merge, 24, 8, false);
corpus!(merge_dx24_dy16_sama, corpus_merge, 24, 16, true);
corpus!(merge_dx24_dy16_beda, corpus_merge, 24, 16, false);
corpus!(merge_dx24_dy32_sama, corpus_merge, 24, 32, true);
corpus!(merge_dx24_dy32_beda, corpus_merge, 24, 32, false);
corpus!(merge_dx40_dy0_sama, corpus_merge, 40, 0, true);
corpus!(merge_dx40_dy0_beda, corpus_merge, 40, 0, false);
corpus!(merge_dx40_dy2_sama, corpus_merge, 40, 2, true);
corpus!(merge_dx40_dy2_beda, corpus_merge, 40, 2, false);
corpus!(merge_dx40_dy4_sama, corpus_merge, 40, 4, true);
corpus!(merge_dx40_dy4_beda, corpus_merge, 40, 4, false);
corpus!(merge_dx40_dy8_sama, corpus_merge, 40, 8, true);
corpus!(merge_dx40_dy8_beda, corpus_merge, 40, 8, false);
corpus!(merge_dx40_dy16_sama, corpus_merge, 40, 16, true);
corpus!(merge_dx40_dy16_beda, corpus_merge, 40, 16, false);
corpus!(merge_dx40_dy32_sama, corpus_merge, 40, 32, true);
corpus!(merge_dx40_dy32_beda, corpus_merge, 40, 32, false);
corpus!(merge_dx80_dy0_sama, corpus_merge, 80, 0, true);
corpus!(merge_dx80_dy0_beda, corpus_merge, 80, 0, false);
corpus!(merge_dx80_dy2_sama, corpus_merge, 80, 2, true);
corpus!(merge_dx80_dy2_beda, corpus_merge, 80, 2, false);
corpus!(merge_dx80_dy4_sama, corpus_merge, 80, 4, true);
corpus!(merge_dx80_dy4_beda, corpus_merge, 80, 4, false);
corpus!(merge_dx80_dy8_sama, corpus_merge, 80, 8, true);
corpus!(merge_dx80_dy8_beda, corpus_merge, 80, 8, false);
corpus!(merge_dx80_dy16_sama, corpus_merge, 80, 16, true);
corpus!(merge_dx80_dy16_beda, corpus_merge, 80, 16, false);
corpus!(merge_dx80_dy32_sama, corpus_merge, 80, 32, true);
corpus!(merge_dx80_dy32_beda, corpus_merge, 80, 32, false);
corpus!(tile_x0_y0, corpus_tile, 0, 0);
corpus!(tile_x0_y120, corpus_tile, 0, 120);
corpus!(tile_x0_y240, corpus_tile, 0, 240);
corpus!(tile_x0_y360, corpus_tile, 0, 360);
corpus!(tile_x0_y480, corpus_tile, 0, 480);
corpus!(tile_x0_y600, corpus_tile, 0, 600);
corpus!(tile_x0_y720, corpus_tile, 0, 720);
corpus!(tile_x0_y840, corpus_tile, 0, 840);
corpus!(tile_x0_y960, corpus_tile, 0, 960);
corpus!(tile_x160_y0, corpus_tile, 160, 0);
corpus!(tile_x160_y120, corpus_tile, 160, 120);
corpus!(tile_x160_y240, corpus_tile, 160, 240);
corpus!(tile_x160_y360, corpus_tile, 160, 360);
corpus!(tile_x160_y480, corpus_tile, 160, 480);
corpus!(tile_x160_y600, corpus_tile, 160, 600);
corpus!(tile_x160_y720, corpus_tile, 160, 720);
corpus!(tile_x160_y840, corpus_tile, 160, 840);
corpus!(tile_x160_y960, corpus_tile, 160, 960);
corpus!(tile_x320_y0, corpus_tile, 320, 0);
corpus!(tile_x320_y120, corpus_tile, 320, 120);
corpus!(tile_x320_y240, corpus_tile, 320, 240);
corpus!(tile_x320_y360, corpus_tile, 320, 360);
corpus!(tile_x320_y480, corpus_tile, 320, 480);
corpus!(tile_x320_y600, corpus_tile, 320, 600);
corpus!(tile_x320_y720, corpus_tile, 320, 720);
corpus!(tile_x320_y840, corpus_tile, 320, 840);
corpus!(tile_x320_y960, corpus_tile, 320, 960);
corpus!(tile_x480_y0, corpus_tile, 480, 0);
corpus!(tile_x480_y120, corpus_tile, 480, 120);
corpus!(tile_x480_y240, corpus_tile, 480, 240);
corpus!(tile_x480_y360, corpus_tile, 480, 360);
corpus!(tile_x480_y480, corpus_tile, 480, 480);
corpus!(tile_x480_y600, corpus_tile, 480, 600);
corpus!(tile_x480_y720, corpus_tile, 480, 720);
corpus!(tile_x480_y840, corpus_tile, 480, 840);
corpus!(tile_x480_y960, corpus_tile, 480, 960);
corpus!(tile_x640_y0, corpus_tile, 640, 0);
corpus!(tile_x640_y120, corpus_tile, 640, 120);
corpus!(tile_x640_y240, corpus_tile, 640, 240);
corpus!(tile_x640_y360, corpus_tile, 640, 360);
corpus!(tile_x640_y480, corpus_tile, 640, 480);
corpus!(tile_x640_y600, corpus_tile, 640, 600);
corpus!(tile_x640_y720, corpus_tile, 640, 720);
corpus!(tile_x640_y840, corpus_tile, 640, 840);
corpus!(tile_x640_y960, corpus_tile, 640, 960);
corpus!(tile_x800_y0, corpus_tile, 800, 0);
corpus!(tile_x800_y120, corpus_tile, 800, 120);
corpus!(tile_x800_y240, corpus_tile, 800, 240);
corpus!(tile_x800_y360, corpus_tile, 800, 360);
corpus!(tile_x800_y480, corpus_tile, 800, 480);
corpus!(tile_x800_y600, corpus_tile, 800, 600);
corpus!(tile_x800_y720, corpus_tile, 800, 720);
corpus!(tile_x800_y840, corpus_tile, 800, 840);
corpus!(tile_x800_y960, corpus_tile, 800, 960);
corpus!(tile_x960_y0, corpus_tile, 960, 0);
corpus!(tile_x960_y120, corpus_tile, 960, 120);
corpus!(tile_x960_y240, corpus_tile, 960, 240);
corpus!(tile_x960_y360, corpus_tile, 960, 360);
corpus!(tile_x960_y480, corpus_tile, 960, 480);
corpus!(tile_x960_y600, corpus_tile, 960, 600);
corpus!(tile_x960_y720, corpus_tile, 960, 720);
corpus!(tile_x960_y840, corpus_tile, 960, 840);
corpus!(tile_x960_y960, corpus_tile, 960, 960);
corpus!(tile_x1120_y0, corpus_tile, 1120, 0);
corpus!(tile_x1120_y120, corpus_tile, 1120, 120);
corpus!(tile_x1120_y240, corpus_tile, 1120, 240);
corpus!(tile_x1120_y360, corpus_tile, 1120, 360);
corpus!(tile_x1120_y480, corpus_tile, 1120, 480);
corpus!(tile_x1120_y600, corpus_tile, 1120, 600);
corpus!(tile_x1120_y720, corpus_tile, 1120, 720);
corpus!(tile_x1120_y840, corpus_tile, 1120, 840);
corpus!(tile_x1120_y960, corpus_tile, 1120, 960);
corpus!(tile_x1280_y0, corpus_tile, 1280, 0);
corpus!(tile_x1280_y120, corpus_tile, 1280, 120);
corpus!(tile_x1280_y240, corpus_tile, 1280, 240);
corpus!(tile_x1280_y360, corpus_tile, 1280, 360);
corpus!(tile_x1280_y480, corpus_tile, 1280, 480);
corpus!(tile_x1280_y600, corpus_tile, 1280, 600);
corpus!(tile_x1280_y720, corpus_tile, 1280, 720);
corpus!(tile_x1280_y840, corpus_tile, 1280, 840);
corpus!(tile_x1280_y960, corpus_tile, 1280, 960);
corpus!(tile_x1440_y0, corpus_tile, 1440, 0);
corpus!(tile_x1440_y120, corpus_tile, 1440, 120);
corpus!(tile_x1440_y240, corpus_tile, 1440, 240);
corpus!(tile_x1440_y360, corpus_tile, 1440, 360);
corpus!(tile_x1440_y480, corpus_tile, 1440, 480);
corpus!(tile_x1440_y600, corpus_tile, 1440, 600);
corpus!(tile_x1440_y720, corpus_tile, 1440, 720);
corpus!(tile_x1440_y840, corpus_tile, 1440, 840);
corpus!(tile_x1440_y960, corpus_tile, 1440, 960);
corpus!(tile_x1600_y0, corpus_tile, 1600, 0);
corpus!(tile_x1600_y120, corpus_tile, 1600, 120);
corpus!(tile_x1600_y240, corpus_tile, 1600, 240);
corpus!(tile_x1600_y360, corpus_tile, 1600, 360);
corpus!(tile_x1600_y480, corpus_tile, 1600, 480);
corpus!(tile_x1600_y600, corpus_tile, 1600, 600);
corpus!(tile_x1600_y720, corpus_tile, 1600, 720);
corpus!(tile_x1600_y840, corpus_tile, 1600, 840);
corpus!(tile_x1600_y960, corpus_tile, 1600, 960);
corpus!(tile_x1760_y0, corpus_tile, 1760, 0);
corpus!(tile_x1760_y120, corpus_tile, 1760, 120);
corpus!(tile_x1760_y240, corpus_tile, 1760, 240);
corpus!(tile_x1760_y360, corpus_tile, 1760, 360);
corpus!(tile_x1760_y480, corpus_tile, 1760, 480);
corpus!(tile_x1760_y600, corpus_tile, 1760, 600);
corpus!(tile_x1760_y720, corpus_tile, 1760, 720);
corpus!(tile_x1760_y840, corpus_tile, 1760, 840);
corpus!(tile_x1760_y960, corpus_tile, 1760, 960);
corpus!(apparent_s8_rw64, corpus_apparent, 8, 64);
corpus!(apparent_s8_rw120, corpus_apparent, 8, 120);
corpus!(apparent_s8_rw240, corpus_apparent, 8, 240);
corpus!(apparent_s8_rw480, corpus_apparent, 8, 480);
corpus!(apparent_s8_rw960, corpus_apparent, 8, 960);
corpus!(apparent_s8_rw1920, corpus_apparent, 8, 1920);
corpus!(apparent_s12_rw64, corpus_apparent, 12, 64);
corpus!(apparent_s12_rw120, corpus_apparent, 12, 120);
corpus!(apparent_s12_rw240, corpus_apparent, 12, 240);
corpus!(apparent_s12_rw480, corpus_apparent, 12, 480);
corpus!(apparent_s12_rw960, corpus_apparent, 12, 960);
corpus!(apparent_s12_rw1920, corpus_apparent, 12, 1920);
corpus!(apparent_s16_rw64, corpus_apparent, 16, 64);
corpus!(apparent_s16_rw120, corpus_apparent, 16, 120);
corpus!(apparent_s16_rw240, corpus_apparent, 16, 240);
corpus!(apparent_s16_rw480, corpus_apparent, 16, 480);
corpus!(apparent_s16_rw960, corpus_apparent, 16, 960);
corpus!(apparent_s16_rw1920, corpus_apparent, 16, 1920);
corpus!(apparent_s20_rw64, corpus_apparent, 20, 64);
corpus!(apparent_s20_rw120, corpus_apparent, 20, 120);
corpus!(apparent_s20_rw240, corpus_apparent, 20, 240);
corpus!(apparent_s20_rw480, corpus_apparent, 20, 480);
corpus!(apparent_s20_rw960, corpus_apparent, 20, 960);
corpus!(apparent_s20_rw1920, corpus_apparent, 20, 1920);
corpus!(apparent_s24_rw64, corpus_apparent, 24, 64);
corpus!(apparent_s24_rw120, corpus_apparent, 24, 120);
corpus!(apparent_s24_rw240, corpus_apparent, 24, 240);
corpus!(apparent_s24_rw480, corpus_apparent, 24, 480);
corpus!(apparent_s24_rw960, corpus_apparent, 24, 960);
corpus!(apparent_s24_rw1920, corpus_apparent, 24, 1920);
corpus!(apparent_s28_rw64, corpus_apparent, 28, 64);
corpus!(apparent_s28_rw120, corpus_apparent, 28, 120);
corpus!(apparent_s28_rw240, corpus_apparent, 28, 240);
corpus!(apparent_s28_rw480, corpus_apparent, 28, 480);
corpus!(apparent_s28_rw960, corpus_apparent, 28, 960);
corpus!(apparent_s28_rw1920, corpus_apparent, 28, 1920);
corpus!(apparent_s32_rw64, corpus_apparent, 32, 64);
corpus!(apparent_s32_rw120, corpus_apparent, 32, 120);
corpus!(apparent_s32_rw240, corpus_apparent, 32, 240);
corpus!(apparent_s32_rw480, corpus_apparent, 32, 480);
corpus!(apparent_s32_rw960, corpus_apparent, 32, 960);
corpus!(apparent_s32_rw1920, corpus_apparent, 32, 1920);
corpus!(apparent_s36_rw64, corpus_apparent, 36, 64);
corpus!(apparent_s36_rw120, corpus_apparent, 36, 120);
corpus!(apparent_s36_rw240, corpus_apparent, 36, 240);
corpus!(apparent_s36_rw480, corpus_apparent, 36, 480);
corpus!(apparent_s36_rw960, corpus_apparent, 36, 960);
corpus!(apparent_s36_rw1920, corpus_apparent, 36, 1920);
corpus!(apparent_s40_rw64, corpus_apparent, 40, 64);
corpus!(apparent_s40_rw120, corpus_apparent, 40, 120);
corpus!(apparent_s40_rw240, corpus_apparent, 40, 240);
corpus!(apparent_s40_rw480, corpus_apparent, 40, 480);
corpus!(apparent_s40_rw960, corpus_apparent, 40, 960);
corpus!(apparent_s40_rw1920, corpus_apparent, 40, 1920);
corpus!(apparent_s44_rw64, corpus_apparent, 44, 64);
corpus!(apparent_s44_rw120, corpus_apparent, 44, 120);
corpus!(apparent_s44_rw240, corpus_apparent, 44, 240);
corpus!(apparent_s44_rw480, corpus_apparent, 44, 480);
corpus!(apparent_s44_rw960, corpus_apparent, 44, 960);
corpus!(apparent_s44_rw1920, corpus_apparent, 44, 1920);
corpus!(apparent_s48_rw64, corpus_apparent, 48, 64);
corpus!(apparent_s48_rw120, corpus_apparent, 48, 120);
corpus!(apparent_s48_rw240, corpus_apparent, 48, 240);
corpus!(apparent_s48_rw480, corpus_apparent, 48, 480);
corpus!(apparent_s48_rw960, corpus_apparent, 48, 960);
corpus!(apparent_s48_rw1920, corpus_apparent, 48, 1920);
corpus!(apparent_s52_rw64, corpus_apparent, 52, 64);
corpus!(apparent_s52_rw120, corpus_apparent, 52, 120);
corpus!(apparent_s52_rw240, corpus_apparent, 52, 240);
corpus!(apparent_s52_rw480, corpus_apparent, 52, 480);
corpus!(apparent_s52_rw960, corpus_apparent, 52, 960);
corpus!(apparent_s52_rw1920, corpus_apparent, 52, 1920);
corpus!(apparent_s56_rw64, corpus_apparent, 56, 64);
corpus!(apparent_s56_rw120, corpus_apparent, 56, 120);
corpus!(apparent_s56_rw240, corpus_apparent, 56, 240);
corpus!(apparent_s56_rw480, corpus_apparent, 56, 480);
corpus!(apparent_s56_rw960, corpus_apparent, 56, 960);
corpus!(apparent_s56_rw1920, corpus_apparent, 56, 1920);
corpus!(apparent_s60_rw64, corpus_apparent, 60, 64);
corpus!(apparent_s60_rw120, corpus_apparent, 60, 120);
corpus!(apparent_s60_rw240, corpus_apparent, 60, 240);
corpus!(apparent_s60_rw480, corpus_apparent, 60, 480);
corpus!(apparent_s60_rw960, corpus_apparent, 60, 960);
corpus!(apparent_s60_rw1920, corpus_apparent, 60, 1920);
corpus!(apparent_s64_rw64, corpus_apparent, 64, 64);
corpus!(apparent_s64_rw120, corpus_apparent, 64, 120);
corpus!(apparent_s64_rw240, corpus_apparent, 64, 240);
corpus!(apparent_s64_rw480, corpus_apparent, 64, 480);
corpus!(apparent_s64_rw960, corpus_apparent, 64, 960);
corpus!(apparent_s64_rw1920, corpus_apparent, 64, 1920);
corpus!(decide_s500_o500_v500, corpus_decide, 500, 500, 500);
corpus!(decide_s500_o500_v869, corpus_decide, 500, 500, 869);
corpus!(decide_s500_o500_v870, corpus_decide, 500, 500, 870);
corpus!(decide_s500_o800_v500, corpus_decide, 500, 800, 500);
corpus!(decide_s500_o800_v869, corpus_decide, 500, 800, 869);
corpus!(decide_s500_o800_v870, corpus_decide, 500, 800, 870);
corpus!(decide_s500_o842_v500, corpus_decide, 500, 842, 500);
corpus!(decide_s500_o842_v869, corpus_decide, 500, 842, 869);
corpus!(decide_s500_o842_v870, corpus_decide, 500, 842, 870);
corpus!(decide_s500_o843_v500, corpus_decide, 500, 843, 500);
corpus!(decide_s500_o843_v869, corpus_decide, 500, 843, 869);
corpus!(decide_s500_o843_v870, corpus_decide, 500, 843, 870);
corpus!(decide_s500_o900_v500, corpus_decide, 500, 900, 500);
corpus!(decide_s500_o900_v869, corpus_decide, 500, 900, 869);
corpus!(decide_s500_o900_v870, corpus_decide, 500, 900, 870);
corpus!(decide_s500_o1000_v500, corpus_decide, 500, 1000, 500);
corpus!(decide_s500_o1000_v869, corpus_decide, 500, 1000, 869);
corpus!(decide_s500_o1000_v870, corpus_decide, 500, 1000, 870);
corpus!(decide_s700_o500_v500, corpus_decide, 700, 500, 500);
corpus!(decide_s700_o500_v869, corpus_decide, 700, 500, 869);
corpus!(decide_s700_o500_v870, corpus_decide, 700, 500, 870);
corpus!(decide_s700_o800_v500, corpus_decide, 700, 800, 500);
corpus!(decide_s700_o800_v869, corpus_decide, 700, 800, 869);
corpus!(decide_s700_o800_v870, corpus_decide, 700, 800, 870);
corpus!(decide_s700_o842_v500, corpus_decide, 700, 842, 500);
corpus!(decide_s700_o842_v869, corpus_decide, 700, 842, 869);
corpus!(decide_s700_o842_v870, corpus_decide, 700, 842, 870);
corpus!(decide_s700_o843_v500, corpus_decide, 700, 843, 500);
corpus!(decide_s700_o843_v869, corpus_decide, 700, 843, 869);
corpus!(decide_s700_o843_v870, corpus_decide, 700, 843, 870);
corpus!(decide_s700_o900_v500, corpus_decide, 700, 900, 500);
corpus!(decide_s700_o900_v869, corpus_decide, 700, 900, 869);
corpus!(decide_s700_o900_v870, corpus_decide, 700, 900, 870);
corpus!(decide_s700_o1000_v500, corpus_decide, 700, 1000, 500);
corpus!(decide_s700_o1000_v869, corpus_decide, 700, 1000, 869);
corpus!(decide_s700_o1000_v870, corpus_decide, 700, 1000, 870);
corpus!(decide_s799_o500_v500, corpus_decide, 799, 500, 500);
corpus!(decide_s799_o500_v869, corpus_decide, 799, 500, 869);
corpus!(decide_s799_o500_v870, corpus_decide, 799, 500, 870);
corpus!(decide_s799_o800_v500, corpus_decide, 799, 800, 500);
corpus!(decide_s799_o800_v869, corpus_decide, 799, 800, 869);
corpus!(decide_s799_o800_v870, corpus_decide, 799, 800, 870);
corpus!(decide_s799_o842_v500, corpus_decide, 799, 842, 500);
corpus!(decide_s799_o842_v869, corpus_decide, 799, 842, 869);
corpus!(decide_s799_o842_v870, corpus_decide, 799, 842, 870);
corpus!(decide_s799_o843_v500, corpus_decide, 799, 843, 500);
corpus!(decide_s799_o843_v869, corpus_decide, 799, 843, 869);
corpus!(decide_s799_o843_v870, corpus_decide, 799, 843, 870);
corpus!(decide_s799_o900_v500, corpus_decide, 799, 900, 500);
corpus!(decide_s799_o900_v869, corpus_decide, 799, 900, 869);
corpus!(decide_s799_o900_v870, corpus_decide, 799, 900, 870);
corpus!(decide_s799_o1000_v500, corpus_decide, 799, 1000, 500);
corpus!(decide_s799_o1000_v869, corpus_decide, 799, 1000, 869);
corpus!(decide_s799_o1000_v870, corpus_decide, 799, 1000, 870);
corpus!(decide_s800_o500_v500, corpus_decide, 800, 500, 500);
corpus!(decide_s800_o500_v869, corpus_decide, 800, 500, 869);
corpus!(decide_s800_o500_v870, corpus_decide, 800, 500, 870);
corpus!(decide_s800_o800_v500, corpus_decide, 800, 800, 500);
corpus!(decide_s800_o800_v869, corpus_decide, 800, 800, 869);
corpus!(decide_s800_o800_v870, corpus_decide, 800, 800, 870);
corpus!(decide_s800_o842_v500, corpus_decide, 800, 842, 500);
corpus!(decide_s800_o842_v869, corpus_decide, 800, 842, 869);
corpus!(decide_s800_o842_v870, corpus_decide, 800, 842, 870);
corpus!(decide_s800_o843_v500, corpus_decide, 800, 843, 500);
corpus!(decide_s800_o843_v869, corpus_decide, 800, 843, 869);
corpus!(decide_s800_o843_v870, corpus_decide, 800, 843, 870);
corpus!(decide_s800_o900_v500, corpus_decide, 800, 900, 500);
corpus!(decide_s800_o900_v869, corpus_decide, 800, 900, 869);
corpus!(decide_s800_o900_v870, corpus_decide, 800, 900, 870);
corpus!(decide_s800_o1000_v500, corpus_decide, 800, 1000, 500);
corpus!(decide_s800_o1000_v869, corpus_decide, 800, 1000, 869);
corpus!(decide_s800_o1000_v870, corpus_decide, 800, 1000, 870);
corpus!(decide_s900_o500_v500, corpus_decide, 900, 500, 500);
corpus!(decide_s900_o500_v869, corpus_decide, 900, 500, 869);
corpus!(decide_s900_o500_v870, corpus_decide, 900, 500, 870);
corpus!(decide_s900_o800_v500, corpus_decide, 900, 800, 500);
corpus!(decide_s900_o800_v869, corpus_decide, 900, 800, 869);
corpus!(decide_s900_o800_v870, corpus_decide, 900, 800, 870);
corpus!(decide_s900_o842_v500, corpus_decide, 900, 842, 500);
corpus!(decide_s900_o842_v869, corpus_decide, 900, 842, 869);
corpus!(decide_s900_o842_v870, corpus_decide, 900, 842, 870);
corpus!(decide_s900_o843_v500, corpus_decide, 900, 843, 500);
corpus!(decide_s900_o843_v869, corpus_decide, 900, 843, 869);
corpus!(decide_s900_o843_v870, corpus_decide, 900, 843, 870);
corpus!(decide_s900_o900_v500, corpus_decide, 900, 900, 500);
corpus!(decide_s900_o900_v869, corpus_decide, 900, 900, 869);
corpus!(decide_s900_o900_v870, corpus_decide, 900, 900, 870);
corpus!(decide_s900_o1000_v500, corpus_decide, 900, 1000, 500);
corpus!(decide_s900_o1000_v869, corpus_decide, 900, 1000, 869);
corpus!(decide_s900_o1000_v870, corpus_decide, 900, 1000, 870);
corpus!(combined_a0_b0, corpus_combined, 0, 0);
corpus!(combined_a0_b125, corpus_combined, 0, 125);
corpus!(combined_a0_b250, corpus_combined, 0, 250);
corpus!(combined_a0_b375, corpus_combined, 0, 375);
corpus!(combined_a0_b500, corpus_combined, 0, 500);
corpus!(combined_a0_b625, corpus_combined, 0, 625);
corpus!(combined_a0_b750, corpus_combined, 0, 750);
corpus!(combined_a0_b875, corpus_combined, 0, 875);
corpus!(combined_a0_b1000, corpus_combined, 0, 1000);
corpus!(combined_a125_b0, corpus_combined, 125, 0);
corpus!(combined_a125_b125, corpus_combined, 125, 125);
corpus!(combined_a125_b250, corpus_combined, 125, 250);
corpus!(combined_a125_b375, corpus_combined, 125, 375);
corpus!(combined_a125_b500, corpus_combined, 125, 500);
corpus!(combined_a125_b625, corpus_combined, 125, 625);
corpus!(combined_a125_b750, corpus_combined, 125, 750);
corpus!(combined_a125_b875, corpus_combined, 125, 875);
corpus!(combined_a125_b1000, corpus_combined, 125, 1000);
corpus!(combined_a250_b0, corpus_combined, 250, 0);
corpus!(combined_a250_b125, corpus_combined, 250, 125);
corpus!(combined_a250_b250, corpus_combined, 250, 250);
corpus!(combined_a250_b375, corpus_combined, 250, 375);
corpus!(combined_a250_b500, corpus_combined, 250, 500);
corpus!(combined_a250_b625, corpus_combined, 250, 625);
corpus!(combined_a250_b750, corpus_combined, 250, 750);
corpus!(combined_a250_b875, corpus_combined, 250, 875);
corpus!(combined_a250_b1000, corpus_combined, 250, 1000);
corpus!(combined_a375_b0, corpus_combined, 375, 0);
corpus!(combined_a375_b125, corpus_combined, 375, 125);
corpus!(combined_a375_b250, corpus_combined, 375, 250);
corpus!(combined_a375_b375, corpus_combined, 375, 375);
corpus!(combined_a375_b500, corpus_combined, 375, 500);
corpus!(combined_a375_b625, corpus_combined, 375, 625);
corpus!(combined_a375_b750, corpus_combined, 375, 750);
corpus!(combined_a375_b875, corpus_combined, 375, 875);
corpus!(combined_a375_b1000, corpus_combined, 375, 1000);
corpus!(combined_a500_b0, corpus_combined, 500, 0);
corpus!(combined_a500_b125, corpus_combined, 500, 125);
corpus!(combined_a500_b250, corpus_combined, 500, 250);
corpus!(combined_a500_b375, corpus_combined, 500, 375);
corpus!(combined_a500_b500, corpus_combined, 500, 500);
corpus!(combined_a500_b625, corpus_combined, 500, 625);
corpus!(combined_a500_b750, corpus_combined, 500, 750);
corpus!(combined_a500_b875, corpus_combined, 500, 875);
corpus!(combined_a500_b1000, corpus_combined, 500, 1000);
corpus!(combined_a625_b0, corpus_combined, 625, 0);
corpus!(combined_a625_b125, corpus_combined, 625, 125);
corpus!(combined_a625_b250, corpus_combined, 625, 250);
corpus!(combined_a625_b375, corpus_combined, 625, 375);
corpus!(combined_a625_b500, corpus_combined, 625, 500);
corpus!(combined_a625_b625, corpus_combined, 625, 625);
corpus!(combined_a625_b750, corpus_combined, 625, 750);
corpus!(combined_a625_b875, corpus_combined, 625, 875);
corpus!(combined_a625_b1000, corpus_combined, 625, 1000);
corpus!(combined_a750_b0, corpus_combined, 750, 0);
corpus!(combined_a750_b125, corpus_combined, 750, 125);
corpus!(combined_a750_b250, corpus_combined, 750, 250);
corpus!(combined_a750_b375, corpus_combined, 750, 375);
corpus!(combined_a750_b500, corpus_combined, 750, 500);
corpus!(combined_a750_b625, corpus_combined, 750, 625);
corpus!(combined_a750_b750, corpus_combined, 750, 750);
corpus!(combined_a750_b875, corpus_combined, 750, 875);
corpus!(combined_a750_b1000, corpus_combined, 750, 1000);
corpus!(combined_a875_b0, corpus_combined, 875, 0);
corpus!(combined_a875_b125, corpus_combined, 875, 125);
corpus!(combined_a875_b250, corpus_combined, 875, 250);
corpus!(combined_a875_b375, corpus_combined, 875, 375);
corpus!(combined_a875_b500, corpus_combined, 875, 500);
corpus!(combined_a875_b625, corpus_combined, 875, 625);
corpus!(combined_a875_b750, corpus_combined, 875, 750);
corpus!(combined_a875_b875, corpus_combined, 875, 875);
corpus!(combined_a875_b1000, corpus_combined, 875, 1000);
corpus!(combined_a1000_b0, corpus_combined, 1000, 0);
corpus!(combined_a1000_b125, corpus_combined, 1000, 125);
corpus!(combined_a1000_b250, corpus_combined, 1000, 250);
corpus!(combined_a1000_b375, corpus_combined, 1000, 375);
corpus!(combined_a1000_b500, corpus_combined, 1000, 500);
corpus!(combined_a1000_b625, corpus_combined, 1000, 625);
corpus!(combined_a1000_b750, corpus_combined, 1000, 750);
corpus!(combined_a1000_b875, corpus_combined, 1000, 875);
corpus!(combined_a1000_b1000, corpus_combined, 1000, 1000);
corpus!(
    shifted_xm200_ym100_w16_h16,
    corpus_shifted,
    -200,
    -100,
    16,
    16
);
corpus!(
    shifted_xm200_ym100_w16_h200,
    corpus_shifted,
    -200,
    -100,
    16,
    200
);
corpus!(
    shifted_xm200_ym100_w200_h16,
    corpus_shifted,
    -200,
    -100,
    200,
    16
);
corpus!(
    shifted_xm200_ym100_w200_h200,
    corpus_shifted,
    -200,
    -100,
    200,
    200
);
corpus!(
    shifted_xm200_ym100_w800_h16,
    corpus_shifted,
    -200,
    -100,
    800,
    16
);
corpus!(
    shifted_xm200_ym100_w800_h200,
    corpus_shifted,
    -200,
    -100,
    800,
    200
);
corpus!(shifted_xm200_y0_w16_h16, corpus_shifted, -200, 0, 16, 16);
corpus!(shifted_xm200_y0_w16_h200, corpus_shifted, -200, 0, 16, 200);
corpus!(shifted_xm200_y0_w200_h16, corpus_shifted, -200, 0, 200, 16);
corpus!(
    shifted_xm200_y0_w200_h200,
    corpus_shifted,
    -200,
    0,
    200,
    200
);
corpus!(shifted_xm200_y0_w800_h16, corpus_shifted, -200, 0, 800, 16);
corpus!(
    shifted_xm200_y0_w800_h200,
    corpus_shifted,
    -200,
    0,
    800,
    200
);
corpus!(
    shifted_xm200_y450_w16_h16,
    corpus_shifted,
    -200,
    450,
    16,
    16
);
corpus!(
    shifted_xm200_y450_w16_h200,
    corpus_shifted,
    -200,
    450,
    16,
    200
);
corpus!(
    shifted_xm200_y450_w200_h16,
    corpus_shifted,
    -200,
    450,
    200,
    16
);
corpus!(
    shifted_xm200_y450_w200_h200,
    corpus_shifted,
    -200,
    450,
    200,
    200
);
corpus!(
    shifted_xm200_y450_w800_h16,
    corpus_shifted,
    -200,
    450,
    800,
    16
);
corpus!(
    shifted_xm200_y450_w800_h200,
    corpus_shifted,
    -200,
    450,
    800,
    200
);
corpus!(
    shifted_xm200_y1000_w16_h16,
    corpus_shifted,
    -200,
    1000,
    16,
    16
);
corpus!(
    shifted_xm200_y1000_w16_h200,
    corpus_shifted,
    -200,
    1000,
    16,
    200
);
corpus!(
    shifted_xm200_y1000_w200_h16,
    corpus_shifted,
    -200,
    1000,
    200,
    16
);
corpus!(
    shifted_xm200_y1000_w200_h200,
    corpus_shifted,
    -200,
    1000,
    200,
    200
);
corpus!(
    shifted_xm200_y1000_w800_h16,
    corpus_shifted,
    -200,
    1000,
    800,
    16
);
corpus!(
    shifted_xm200_y1000_w800_h200,
    corpus_shifted,
    -200,
    1000,
    800,
    200
);
corpus!(
    shifted_xm10_ym100_w16_h16,
    corpus_shifted,
    -10,
    -100,
    16,
    16
);
corpus!(
    shifted_xm10_ym100_w16_h200,
    corpus_shifted,
    -10,
    -100,
    16,
    200
);
corpus!(
    shifted_xm10_ym100_w200_h16,
    corpus_shifted,
    -10,
    -100,
    200,
    16
);
corpus!(
    shifted_xm10_ym100_w200_h200,
    corpus_shifted,
    -10,
    -100,
    200,
    200
);
corpus!(
    shifted_xm10_ym100_w800_h16,
    corpus_shifted,
    -10,
    -100,
    800,
    16
);
corpus!(
    shifted_xm10_ym100_w800_h200,
    corpus_shifted,
    -10,
    -100,
    800,
    200
);
corpus!(shifted_xm10_y0_w16_h16, corpus_shifted, -10, 0, 16, 16);
corpus!(shifted_xm10_y0_w16_h200, corpus_shifted, -10, 0, 16, 200);
corpus!(shifted_xm10_y0_w200_h16, corpus_shifted, -10, 0, 200, 16);
corpus!(shifted_xm10_y0_w200_h200, corpus_shifted, -10, 0, 200, 200);
corpus!(shifted_xm10_y0_w800_h16, corpus_shifted, -10, 0, 800, 16);
corpus!(shifted_xm10_y0_w800_h200, corpus_shifted, -10, 0, 800, 200);
corpus!(shifted_xm10_y450_w16_h16, corpus_shifted, -10, 450, 16, 16);
corpus!(
    shifted_xm10_y450_w16_h200,
    corpus_shifted,
    -10,
    450,
    16,
    200
);
corpus!(
    shifted_xm10_y450_w200_h16,
    corpus_shifted,
    -10,
    450,
    200,
    16
);
corpus!(
    shifted_xm10_y450_w200_h200,
    corpus_shifted,
    -10,
    450,
    200,
    200
);
corpus!(
    shifted_xm10_y450_w800_h16,
    corpus_shifted,
    -10,
    450,
    800,
    16
);
corpus!(
    shifted_xm10_y450_w800_h200,
    corpus_shifted,
    -10,
    450,
    800,
    200
);
corpus!(
    shifted_xm10_y1000_w16_h16,
    corpus_shifted,
    -10,
    1000,
    16,
    16
);
corpus!(
    shifted_xm10_y1000_w16_h200,
    corpus_shifted,
    -10,
    1000,
    16,
    200
);
corpus!(
    shifted_xm10_y1000_w200_h16,
    corpus_shifted,
    -10,
    1000,
    200,
    16
);
corpus!(
    shifted_xm10_y1000_w200_h200,
    corpus_shifted,
    -10,
    1000,
    200,
    200
);
corpus!(
    shifted_xm10_y1000_w800_h16,
    corpus_shifted,
    -10,
    1000,
    800,
    16
);
corpus!(
    shifted_xm10_y1000_w800_h200,
    corpus_shifted,
    -10,
    1000,
    800,
    200
);
corpus!(shifted_x0_ym100_w16_h16, corpus_shifted, 0, -100, 16, 16);
corpus!(shifted_x0_ym100_w16_h200, corpus_shifted, 0, -100, 16, 200);
corpus!(shifted_x0_ym100_w200_h16, corpus_shifted, 0, -100, 200, 16);
corpus!(
    shifted_x0_ym100_w200_h200,
    corpus_shifted,
    0,
    -100,
    200,
    200
);
corpus!(shifted_x0_ym100_w800_h16, corpus_shifted, 0, -100, 800, 16);
corpus!(
    shifted_x0_ym100_w800_h200,
    corpus_shifted,
    0,
    -100,
    800,
    200
);
corpus!(shifted_x0_y0_w16_h16, corpus_shifted, 0, 0, 16, 16);
corpus!(shifted_x0_y0_w16_h200, corpus_shifted, 0, 0, 16, 200);
corpus!(shifted_x0_y0_w200_h16, corpus_shifted, 0, 0, 200, 16);
corpus!(shifted_x0_y0_w200_h200, corpus_shifted, 0, 0, 200, 200);
corpus!(shifted_x0_y0_w800_h16, corpus_shifted, 0, 0, 800, 16);
corpus!(shifted_x0_y0_w800_h200, corpus_shifted, 0, 0, 800, 200);
corpus!(shifted_x0_y450_w16_h16, corpus_shifted, 0, 450, 16, 16);
corpus!(shifted_x0_y450_w16_h200, corpus_shifted, 0, 450, 16, 200);
corpus!(shifted_x0_y450_w200_h16, corpus_shifted, 0, 450, 200, 16);
corpus!(shifted_x0_y450_w200_h200, corpus_shifted, 0, 450, 200, 200);
corpus!(shifted_x0_y450_w800_h16, corpus_shifted, 0, 450, 800, 16);
corpus!(shifted_x0_y450_w800_h200, corpus_shifted, 0, 450, 800, 200);
corpus!(shifted_x0_y1000_w16_h16, corpus_shifted, 0, 1000, 16, 16);
corpus!(shifted_x0_y1000_w16_h200, corpus_shifted, 0, 1000, 16, 200);
corpus!(shifted_x0_y1000_w200_h16, corpus_shifted, 0, 1000, 200, 16);
corpus!(
    shifted_x0_y1000_w200_h200,
    corpus_shifted,
    0,
    1000,
    200,
    200
);
corpus!(shifted_x0_y1000_w800_h16, corpus_shifted, 0, 1000, 800, 16);
corpus!(
    shifted_x0_y1000_w800_h200,
    corpus_shifted,
    0,
    1000,
    800,
    200
);
corpus!(
    shifted_x500_ym100_w16_h16,
    corpus_shifted,
    500,
    -100,
    16,
    16
);
corpus!(
    shifted_x500_ym100_w16_h200,
    corpus_shifted,
    500,
    -100,
    16,
    200
);
corpus!(
    shifted_x500_ym100_w200_h16,
    corpus_shifted,
    500,
    -100,
    200,
    16
);
corpus!(
    shifted_x500_ym100_w200_h200,
    corpus_shifted,
    500,
    -100,
    200,
    200
);
corpus!(
    shifted_x500_ym100_w800_h16,
    corpus_shifted,
    500,
    -100,
    800,
    16
);
corpus!(
    shifted_x500_ym100_w800_h200,
    corpus_shifted,
    500,
    -100,
    800,
    200
);
corpus!(shifted_x500_y0_w16_h16, corpus_shifted, 500, 0, 16, 16);
corpus!(shifted_x500_y0_w16_h200, corpus_shifted, 500, 0, 16, 200);
corpus!(shifted_x500_y0_w200_h16, corpus_shifted, 500, 0, 200, 16);
corpus!(shifted_x500_y0_w200_h200, corpus_shifted, 500, 0, 200, 200);
corpus!(shifted_x500_y0_w800_h16, corpus_shifted, 500, 0, 800, 16);
corpus!(shifted_x500_y0_w800_h200, corpus_shifted, 500, 0, 800, 200);
corpus!(shifted_x500_y450_w16_h16, corpus_shifted, 500, 450, 16, 16);
corpus!(
    shifted_x500_y450_w16_h200,
    corpus_shifted,
    500,
    450,
    16,
    200
);
corpus!(
    shifted_x500_y450_w200_h16,
    corpus_shifted,
    500,
    450,
    200,
    16
);
corpus!(
    shifted_x500_y450_w200_h200,
    corpus_shifted,
    500,
    450,
    200,
    200
);
corpus!(
    shifted_x500_y450_w800_h16,
    corpus_shifted,
    500,
    450,
    800,
    16
);
corpus!(
    shifted_x500_y450_w800_h200,
    corpus_shifted,
    500,
    450,
    800,
    200
);
corpus!(
    shifted_x500_y1000_w16_h16,
    corpus_shifted,
    500,
    1000,
    16,
    16
);
corpus!(
    shifted_x500_y1000_w16_h200,
    corpus_shifted,
    500,
    1000,
    16,
    200
);
corpus!(
    shifted_x500_y1000_w200_h16,
    corpus_shifted,
    500,
    1000,
    200,
    16
);
corpus!(
    shifted_x500_y1000_w200_h200,
    corpus_shifted,
    500,
    1000,
    200,
    200
);
corpus!(
    shifted_x500_y1000_w800_h16,
    corpus_shifted,
    500,
    1000,
    800,
    16
);
corpus!(
    shifted_x500_y1000_w800_h200,
    corpus_shifted,
    500,
    1000,
    800,
    200
);
corpus!(
    shifted_x1800_ym100_w16_h16,
    corpus_shifted,
    1800,
    -100,
    16,
    16
);
corpus!(
    shifted_x1800_ym100_w16_h200,
    corpus_shifted,
    1800,
    -100,
    16,
    200
);
corpus!(
    shifted_x1800_ym100_w200_h16,
    corpus_shifted,
    1800,
    -100,
    200,
    16
);
corpus!(
    shifted_x1800_ym100_w200_h200,
    corpus_shifted,
    1800,
    -100,
    200,
    200
);
corpus!(
    shifted_x1800_ym100_w800_h16,
    corpus_shifted,
    1800,
    -100,
    800,
    16
);
corpus!(
    shifted_x1800_ym100_w800_h200,
    corpus_shifted,
    1800,
    -100,
    800,
    200
);
corpus!(shifted_x1800_y0_w16_h16, corpus_shifted, 1800, 0, 16, 16);
corpus!(shifted_x1800_y0_w16_h200, corpus_shifted, 1800, 0, 16, 200);
corpus!(shifted_x1800_y0_w200_h16, corpus_shifted, 1800, 0, 200, 16);
corpus!(
    shifted_x1800_y0_w200_h200,
    corpus_shifted,
    1800,
    0,
    200,
    200
);
corpus!(shifted_x1800_y0_w800_h16, corpus_shifted, 1800, 0, 800, 16);
corpus!(
    shifted_x1800_y0_w800_h200,
    corpus_shifted,
    1800,
    0,
    800,
    200
);
corpus!(
    shifted_x1800_y450_w16_h16,
    corpus_shifted,
    1800,
    450,
    16,
    16
);
corpus!(
    shifted_x1800_y450_w16_h200,
    corpus_shifted,
    1800,
    450,
    16,
    200
);
corpus!(
    shifted_x1800_y450_w200_h16,
    corpus_shifted,
    1800,
    450,
    200,
    16
);
corpus!(
    shifted_x1800_y450_w200_h200,
    corpus_shifted,
    1800,
    450,
    200,
    200
);
corpus!(
    shifted_x1800_y450_w800_h16,
    corpus_shifted,
    1800,
    450,
    800,
    16
);
corpus!(
    shifted_x1800_y450_w800_h200,
    corpus_shifted,
    1800,
    450,
    800,
    200
);
corpus!(
    shifted_x1800_y1000_w16_h16,
    corpus_shifted,
    1800,
    1000,
    16,
    16
);
corpus!(
    shifted_x1800_y1000_w16_h200,
    corpus_shifted,
    1800,
    1000,
    16,
    200
);
corpus!(
    shifted_x1800_y1000_w200_h16,
    corpus_shifted,
    1800,
    1000,
    200,
    16
);
corpus!(
    shifted_x1800_y1000_w200_h200,
    corpus_shifted,
    1800,
    1000,
    200,
    200
);
corpus!(
    shifted_x1800_y1000_w800_h16,
    corpus_shifted,
    1800,
    1000,
    800,
    16
);
corpus!(
    shifted_x1800_y1000_w800_h200,
    corpus_shifted,
    1800,
    1000,
    800,
    200
);
corpus!(
    shifted_x2000_ym100_w16_h16,
    corpus_shifted,
    2000,
    -100,
    16,
    16
);
corpus!(
    shifted_x2000_ym100_w16_h200,
    corpus_shifted,
    2000,
    -100,
    16,
    200
);
corpus!(
    shifted_x2000_ym100_w200_h16,
    corpus_shifted,
    2000,
    -100,
    200,
    16
);
corpus!(
    shifted_x2000_ym100_w200_h200,
    corpus_shifted,
    2000,
    -100,
    200,
    200
);
corpus!(
    shifted_x2000_ym100_w800_h16,
    corpus_shifted,
    2000,
    -100,
    800,
    16
);
corpus!(
    shifted_x2000_ym100_w800_h200,
    corpus_shifted,
    2000,
    -100,
    800,
    200
);
corpus!(shifted_x2000_y0_w16_h16, corpus_shifted, 2000, 0, 16, 16);
corpus!(shifted_x2000_y0_w16_h200, corpus_shifted, 2000, 0, 16, 200);
corpus!(shifted_x2000_y0_w200_h16, corpus_shifted, 2000, 0, 200, 16);
corpus!(
    shifted_x2000_y0_w200_h200,
    corpus_shifted,
    2000,
    0,
    200,
    200
);
corpus!(shifted_x2000_y0_w800_h16, corpus_shifted, 2000, 0, 800, 16);
corpus!(
    shifted_x2000_y0_w800_h200,
    corpus_shifted,
    2000,
    0,
    800,
    200
);
corpus!(
    shifted_x2000_y450_w16_h16,
    corpus_shifted,
    2000,
    450,
    16,
    16
);
corpus!(
    shifted_x2000_y450_w16_h200,
    corpus_shifted,
    2000,
    450,
    16,
    200
);
corpus!(
    shifted_x2000_y450_w200_h16,
    corpus_shifted,
    2000,
    450,
    200,
    16
);
corpus!(
    shifted_x2000_y450_w200_h200,
    corpus_shifted,
    2000,
    450,
    200,
    200
);
corpus!(
    shifted_x2000_y450_w800_h16,
    corpus_shifted,
    2000,
    450,
    800,
    16
);
corpus!(
    shifted_x2000_y450_w800_h200,
    corpus_shifted,
    2000,
    450,
    800,
    200
);
corpus!(
    shifted_x2000_y1000_w16_h16,
    corpus_shifted,
    2000,
    1000,
    16,
    16
);
corpus!(
    shifted_x2000_y1000_w16_h200,
    corpus_shifted,
    2000,
    1000,
    16,
    200
);
corpus!(
    shifted_x2000_y1000_w200_h16,
    corpus_shifted,
    2000,
    1000,
    200,
    16
);
corpus!(
    shifted_x2000_y1000_w200_h200,
    corpus_shifted,
    2000,
    1000,
    200,
    200
);
corpus!(
    shifted_x2000_y1000_w800_h16,
    corpus_shifted,
    2000,
    1000,
    800,
    16
);
corpus!(
    shifted_x2000_y1000_w800_h200,
    corpus_shifted,
    2000,
    1000,
    800,
    200
);
corpus!(ratio_w8_h8_rw1920, corpus_ratio, 8, 8, 1920, 1080);
corpus!(ratio_w8_h8_rw480, corpus_ratio, 8, 8, 480, 270);
corpus!(ratio_w8_h8_rw128, corpus_ratio, 8, 8, 128, 128);
corpus!(ratio_w8_h16_rw1920, corpus_ratio, 8, 16, 1920, 1080);
corpus!(ratio_w8_h16_rw480, corpus_ratio, 8, 16, 480, 270);
corpus!(ratio_w8_h16_rw128, corpus_ratio, 8, 16, 128, 128);
corpus!(ratio_w8_h32_rw1920, corpus_ratio, 8, 32, 1920, 1080);
corpus!(ratio_w8_h32_rw480, corpus_ratio, 8, 32, 480, 270);
corpus!(ratio_w8_h32_rw128, corpus_ratio, 8, 32, 128, 128);
corpus!(ratio_w8_h64_rw1920, corpus_ratio, 8, 64, 1920, 1080);
corpus!(ratio_w8_h64_rw480, corpus_ratio, 8, 64, 480, 270);
corpus!(ratio_w8_h64_rw128, corpus_ratio, 8, 64, 128, 128);
corpus!(ratio_w8_h128_rw1920, corpus_ratio, 8, 128, 1920, 1080);
corpus!(ratio_w8_h128_rw480, corpus_ratio, 8, 128, 480, 270);
corpus!(ratio_w8_h128_rw128, corpus_ratio, 8, 128, 128, 128);
corpus!(ratio_w16_h8_rw1920, corpus_ratio, 16, 8, 1920, 1080);
corpus!(ratio_w16_h8_rw480, corpus_ratio, 16, 8, 480, 270);
corpus!(ratio_w16_h8_rw128, corpus_ratio, 16, 8, 128, 128);
corpus!(ratio_w16_h16_rw1920, corpus_ratio, 16, 16, 1920, 1080);
corpus!(ratio_w16_h16_rw480, corpus_ratio, 16, 16, 480, 270);
corpus!(ratio_w16_h16_rw128, corpus_ratio, 16, 16, 128, 128);
corpus!(ratio_w16_h32_rw1920, corpus_ratio, 16, 32, 1920, 1080);
corpus!(ratio_w16_h32_rw480, corpus_ratio, 16, 32, 480, 270);
corpus!(ratio_w16_h32_rw128, corpus_ratio, 16, 32, 128, 128);
corpus!(ratio_w16_h64_rw1920, corpus_ratio, 16, 64, 1920, 1080);
corpus!(ratio_w16_h64_rw480, corpus_ratio, 16, 64, 480, 270);
corpus!(ratio_w16_h64_rw128, corpus_ratio, 16, 64, 128, 128);
corpus!(ratio_w16_h128_rw1920, corpus_ratio, 16, 128, 1920, 1080);
corpus!(ratio_w16_h128_rw480, corpus_ratio, 16, 128, 480, 270);
corpus!(ratio_w16_h128_rw128, corpus_ratio, 16, 128, 128, 128);
corpus!(ratio_w32_h8_rw1920, corpus_ratio, 32, 8, 1920, 1080);
corpus!(ratio_w32_h8_rw480, corpus_ratio, 32, 8, 480, 270);
corpus!(ratio_w32_h8_rw128, corpus_ratio, 32, 8, 128, 128);
corpus!(ratio_w32_h16_rw1920, corpus_ratio, 32, 16, 1920, 1080);
corpus!(ratio_w32_h16_rw480, corpus_ratio, 32, 16, 480, 270);
corpus!(ratio_w32_h16_rw128, corpus_ratio, 32, 16, 128, 128);
corpus!(ratio_w32_h32_rw1920, corpus_ratio, 32, 32, 1920, 1080);
corpus!(ratio_w32_h32_rw480, corpus_ratio, 32, 32, 480, 270);
corpus!(ratio_w32_h32_rw128, corpus_ratio, 32, 32, 128, 128);
corpus!(ratio_w32_h64_rw1920, corpus_ratio, 32, 64, 1920, 1080);
corpus!(ratio_w32_h64_rw480, corpus_ratio, 32, 64, 480, 270);
corpus!(ratio_w32_h64_rw128, corpus_ratio, 32, 64, 128, 128);
corpus!(ratio_w32_h128_rw1920, corpus_ratio, 32, 128, 1920, 1080);
corpus!(ratio_w32_h128_rw480, corpus_ratio, 32, 128, 480, 270);
corpus!(ratio_w32_h128_rw128, corpus_ratio, 32, 128, 128, 128);
corpus!(ratio_w64_h8_rw1920, corpus_ratio, 64, 8, 1920, 1080);
corpus!(ratio_w64_h8_rw480, corpus_ratio, 64, 8, 480, 270);
corpus!(ratio_w64_h8_rw128, corpus_ratio, 64, 8, 128, 128);
corpus!(ratio_w64_h16_rw1920, corpus_ratio, 64, 16, 1920, 1080);
corpus!(ratio_w64_h16_rw480, corpus_ratio, 64, 16, 480, 270);
corpus!(ratio_w64_h16_rw128, corpus_ratio, 64, 16, 128, 128);
corpus!(ratio_w64_h32_rw1920, corpus_ratio, 64, 32, 1920, 1080);
corpus!(ratio_w64_h32_rw480, corpus_ratio, 64, 32, 480, 270);
corpus!(ratio_w64_h32_rw128, corpus_ratio, 64, 32, 128, 128);
corpus!(ratio_w64_h64_rw1920, corpus_ratio, 64, 64, 1920, 1080);
corpus!(ratio_w64_h64_rw480, corpus_ratio, 64, 64, 480, 270);
corpus!(ratio_w64_h64_rw128, corpus_ratio, 64, 64, 128, 128);
corpus!(ratio_w64_h128_rw1920, corpus_ratio, 64, 128, 1920, 1080);
corpus!(ratio_w64_h128_rw480, corpus_ratio, 64, 128, 480, 270);
corpus!(ratio_w64_h128_rw128, corpus_ratio, 64, 128, 128, 128);
corpus!(ratio_w128_h8_rw1920, corpus_ratio, 128, 8, 1920, 1080);
corpus!(ratio_w128_h8_rw480, corpus_ratio, 128, 8, 480, 270);
corpus!(ratio_w128_h8_rw128, corpus_ratio, 128, 8, 128, 128);
corpus!(ratio_w128_h16_rw1920, corpus_ratio, 128, 16, 1920, 1080);
corpus!(ratio_w128_h16_rw480, corpus_ratio, 128, 16, 480, 270);
corpus!(ratio_w128_h16_rw128, corpus_ratio, 128, 16, 128, 128);
corpus!(ratio_w128_h32_rw1920, corpus_ratio, 128, 32, 1920, 1080);
corpus!(ratio_w128_h32_rw480, corpus_ratio, 128, 32, 480, 270);
corpus!(ratio_w128_h32_rw128, corpus_ratio, 128, 32, 128, 128);
corpus!(ratio_w128_h64_rw1920, corpus_ratio, 128, 64, 1920, 1080);
corpus!(ratio_w128_h64_rw480, corpus_ratio, 128, 64, 480, 270);
corpus!(ratio_w128_h64_rw128, corpus_ratio, 128, 64, 128, 128);
corpus!(ratio_w128_h128_rw1920, corpus_ratio, 128, 128, 1920, 1080);
corpus!(ratio_w128_h128_rw480, corpus_ratio, 128, 128, 480, 270);
corpus!(ratio_w128_h128_rw128, corpus_ratio, 128, 128, 128, 128);

#[test]
fn api_publik_jejak_dan_sesi() {
    let mut session = ZoomSession::new(SCREEN, VIEWPORT);
    assert!(plan_routes(TargetHint::default()).len() == 3);
    assert!(!plan_routes(TargetHint::default()).is_empty());
    match session.advance(region(952, 532, 16, 16), 500, 0) {
        ZoomDecision::Zoom {
            depth,
            region_screen,
            ..
        } => {
            assert_eq!(depth, 1);
            assert_eq!((region_screen.w, region_screen.h), (480, 270));
        }
        other => panic!("harap Zoom, dapat {other:?}"),
    }
    assert_eq!(session.trace().steps().len(), 1);
    assert!(session.trace().steps()[0].is_some());
    // Daerah 480 px mengisi viewport 1280: zoom efektif 4x layar
    // penuh (1920/480) = 4000 permille.
    assert_eq!(session.trace().effective_zoom_permille(SCREEN.w), 4000);
    // Kotak target di gambar zoom dipetakan balik ke sekitar pusat.
    let kotak = session.map_rect_back(region(620, 340, 40, 40));
    assert!(kotak.contains(Point { x: 960, y: 540 }), "{kotak:?}");
    assert_eq!(SCREEN.area(), 1920 * 1080);
}
