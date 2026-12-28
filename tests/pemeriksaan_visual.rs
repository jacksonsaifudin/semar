//! Regresi pemeriksaan: grounding visual,
//! aplikasi umum, visual2, crop-zoom, dan router grounding.

#[cfg(not(windows))]
use semar::apps::search_path_in;
use semar::apps::{
    canonical_common_app, scan_shortcuts, windows_candidates, APP_PATHS_HIVES, COMMON_APPS,
};
use semar::cropzoom::{Region, Size, StopReason, ZoomDecision, ZoomSession};
use semar::ground_router::{
    decide, merge_candidates, AskReason, Candidate, CandidateRect, GroundRoute, RouteEvidence,
    RouterDecision, MAX_MERGED_CANDIDATES,
};
use semar::visual::{
    connected_components, draw_text_5x7, ground_text, recognize_text, text_match_score_milli,
    text_width_px, Connectivity, DetectConfig, GrayImage, Mask, Rect, GLYPH_HEIGHT,
};
use semar::visual2::{
    correct_word_id, ground_query, label_match_milli, validated_program_path, verify_diff, Mark,
    Rect2, RgbaImage, GROUND_THRESHOLD_MILLI, MAX_TESSERACT_STDOUT_BYTES,
};

// ---------------------------------------------------------------------
// Butir 1: negasi, token utuh, margin ambiguitas
// ---------------------------------------------------------------------

#[test]
fn negasi_beda_jumlah_skor_nol_di_kedua_jalur() {
    for (query, label) in [
        ("simpan", "Jangan simpan"),
        ("jangan simpan", "Simpan"),
        ("simpan", "Tidak simpan"),
        ("bukan simpan", "Simpan"),
        ("simpan tanpa berkas", "Simpan berkas"),
        ("save", "Do not save"),
        ("never save", "Save"),
        ("aktif", "Non-aktif"),
        ("non aktif", "Aktif"),
        ("no", "Nomor"),
    ] {
        assert_eq!(label_match_milli(query, label), 0, "{query} vs {label}");
        assert_eq!(
            text_match_score_milli(query, label),
            0,
            "{query} vs {label}"
        );
    }
    // Jumlah negasi sama tetap boleh cocok.
    assert_eq!(label_match_milli("jangan simpan", "Jangan simpan"), 1000);
    assert_eq!(text_match_score_milli("tidak simpan", "TIDAK SIMPAN"), 1000);
    assert!(label_match_milli("simpan", "Simpan berkas") >= 850);
}

#[test]
fn potongan_tengah_kata_tidak_cocok() {
    for (query, label) in [
        ("ya", "Bayar"),
        ("ok", "Blokir"),
        ("simpan", "Simpang"),
        ("simpan berkas", "Simpang berkas"),
        ("atur", "Pengaturan"),
    ] {
        assert!(
            label_match_milli(query, label) < GROUND_THRESHOLD_MILLI,
            "{query} vs {label}: {}",
            label_match_milli(query, label)
        );
        assert!(
            text_match_score_milli(query, label) < 500,
            "{query} vs {label}: {}",
            text_match_score_milli(query, label)
        );
    }
    // Token utuh dan huruf ganda salah ketik tetap toleran.
    assert!(label_match_milli("simpan", "Simpan berkas") >= 850);
    assert!(label_match_milli("pengaturan", "Pengaturann") >= GROUND_THRESHOLD_MILLI);
    assert!(text_match_score_milli("simpan", "SIMPAN BERKAS") >= 700);
}

fn mark(id: u32, x: i32, label: &str) -> Mark {
    Mark {
        id,
        rect: Rect2::new(x, 10, 160, 48).unwrap(),
        normalized: (0, 0, 0, 0),
        label: label.to_string(),
        label_rect: None,
        score_milli: 900,
        sources: 1,
    }
}

#[test]
fn ground_query_margin_ambiguitas_120() {
    // Dua label sama persis: ambigu, tidak ditebak.
    let marks = vec![mark(1, 10, "Simpan"), mark(2, 300, "Simpan")];
    assert!(ground_query(&marks, "simpan").is_none());
    // Persis 1000 vs token-subset 880: margin tepat 120, lolos.
    let marks = vec![mark(1, 10, "Simpan"), mark(2, 300, "Simpan berkas")];
    assert_eq!(ground_query(&marks, "simpan").map(|m| m.id), Some(1));
    // Persis 1000 vs token sama urutan beda 920: margin 80 < 120.
    let marks = vec![mark(1, 10, "Simpan berkas"), mark(2, 300, "Berkas simpan")];
    assert!(ground_query(&marks, "simpan berkas").is_none());
    // Pesaing jauh di bawah ambang tidak menghalangi.
    let marks = vec![mark(1, 10, "Simpan"), mark(2, 300, "Batal")];
    assert_eq!(ground_query(&marks, "simpan").map(|m| m.id), Some(1));
    // Label negasi tidak pernah dipilih untuk query positif.
    let marks = vec![mark(1, 10, "Jangan simpan")];
    assert!(ground_query(&marks, "simpan").is_none());
}

fn button(image: &mut GrayImage, rect: Rect, label: &str) {
    image.draw_rect_outline(rect, 2, 0);
    let text_w = text_width_px(label, 2).unwrap();
    let x = rect.x + (rect.w.saturating_sub(text_w) / 2) as i32;
    let y = rect.y + (rect.h.saturating_sub(GLYPH_HEIGHT * 2) / 2) as i32;
    draw_text_5x7(image, x, y, label, 2, 0).unwrap();
}

#[test]
fn ground_text_margin_dan_token_utuh() {
    let config = DetectConfig::default();
    // Satu tombol: ketemu (baris teks di dalamnya bukan pesaing).
    let mut image = GrayImage::filled(800, 300, 255).unwrap();
    button(&mut image, Rect::new(40, 40, 220, 64).unwrap(), "SIMPAN");
    button(&mut image, Rect::new(340, 40, 220, 64).unwrap(), "BATAL");
    assert!(!ground_text(&image, "SIMPAN", &config).is_empty());
    // Dua tombol berlabel sama: ambigu, kosong.
    let mut image = GrayImage::filled(800, 300, 255).unwrap();
    button(&mut image, Rect::new(40, 40, 220, 64).unwrap(), "SIMPAN");
    button(&mut image, Rect::new(340, 40, 220, 64).unwrap(), "SIMPAN");
    assert!(ground_text(&image, "SIMPAN", &config).is_empty());
    // "SIMPAN" bukan potongan dari "SIMPANG".
    let mut image = GrayImage::filled(800, 300, 255).unwrap();
    button(&mut image, Rect::new(40, 40, 220, 64).unwrap(), "SIMPANG");
    assert!(ground_text(&image, "SIMPAN", &config).is_empty());
}

// ---------------------------------------------------------------------
// Butir 3: aplikasi umum
// ---------------------------------------------------------------------

#[test]
fn fuzzy_aplikasi_ketat() {
    for raw in ["print", "amd", "call", "apt", "put", "world", "exel"] {
        assert_eq!(canonical_common_app(raw), None, "{raw}");
    }
    // Salah ketik ringan kata >= 5 huruf tetap dikenali.
    for (raw, canonical) in [
        ("chrom", "chrome"),
        ("notpad", "notepad"),
        ("kalkulatr", "calculator"),
        ("powerpoin", "powerpoint"),
        ("firefoxx", "firefox"),
        ("settingg", "settings"),
    ] {
        assert_eq!(canonical_common_app(raw), Some(canonical), "{raw}");
    }
    // Alias persis pendek tetap jalan.
    assert_eq!(canonical_common_app("cmd"), Some("cmd"));
    assert_eq!(canonical_common_app("ppt"), Some("powerpoint"));
    assert_eq!(canonical_common_app("word"), Some("word"));
}

#[test]
fn kandidat_windows_env_beracun_ditolak() {
    let chrome = COMMON_APPS
        .iter()
        .find(|a| a.canonical == "chrome")
        .unwrap();
    let calc = COMMON_APPS
        .iter()
        .find(|a| a.canonical == "calculator")
        .unwrap();
    let poisoned = |name: &str| match name {
        "ProgramFiles" => Some("relatif\\jahat".to_string()),
        "ProgramFiles(x86)" => Some("\\\\server\\share".to_string()),
        "LOCALAPPDATA" => Some("C:\\Users\\Bos\\..\\jahat".to_string()),
        "SystemRoot" => Some("C:\\Users\\jahat".to_string()),
        _ => None,
    };
    let candidates = windows_candidates(chrome, &poisoned);
    assert!(candidates
        .iter()
        .all(|p| p.to_string_lossy().starts_with("C:\\Program Files")));
    assert_eq!(candidates.len(), 2, "kandidat LOCAL beracun dibuang");
    assert_eq!(
        windows_candidates(calc, &poisoned)[0].to_string_lossy(),
        "C:\\Windows\\System32\\calc.exe"
    );
    // Env sah tetap dihormati.
    let valid = |name: &str| match name {
        "ProgramFiles" => Some("D:\\Program Files".to_string()),
        "SystemRoot" => Some("D:\\Windows".to_string()),
        _ => None,
    };
    assert_eq!(
        windows_candidates(calc, &valid)[0].to_string_lossy(),
        "D:\\Windows\\System32\\calc.exe"
    );
    assert_eq!(APP_PATHS_HIVES, ["HKLM", "HKCU"]);
}

fn temp_dir(tag: &str) -> std::path::PathBuf {
    let dir = std::env::temp_dir().join(format!(
        "semar-pemeriksaan-visual-{tag}-{}",
        std::process::id()
    ));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    dir
}

#[cfg(unix)]
fn make_executable(path: &std::path::Path) {
    use std::os::unix::fs::PermissionsExt;
    std::fs::write(path, b"#!/bin/sh\n").unwrap();
    std::fs::set_permissions(path, std::fs::Permissions::from_mode(0o755)).unwrap();
}

#[cfg(unix)]
#[test]
fn search_path_tolak_relatif_dan_world_writable() {
    use std::os::unix::fs::PermissionsExt;
    let dir = temp_dir("path");
    make_executable(&dir.join("program-uji"));
    // Absolut + tidak world-writable: ketemu.
    assert_eq!(
        search_path_in(dir.as_os_str(), "program-uji"),
        Some(dir.join("program-uji"))
    );
    // World-writable: dilewati.
    std::fs::set_permissions(&dir, std::fs::Permissions::from_mode(0o777)).unwrap();
    assert_eq!(search_path_in(dir.as_os_str(), "program-uji"), None);
    std::fs::set_permissions(&dir, std::fs::Permissions::from_mode(0o755)).unwrap();
    // Relatif: ditolak walau foldernya ada dari folder kerja tes.
    let rel = std::path::Path::new("target").join("pemeriksaan-visual-rel");
    let _ = std::fs::remove_dir_all(&rel);
    std::fs::create_dir_all(&rel).unwrap();
    make_executable(&rel.join("program-uji"));
    assert_eq!(search_path_in(rel.as_os_str(), "program-uji"), None);
    let _ = std::fs::remove_dir_all(&rel);
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn scan_shortcuts_alias_persis_bukan_fuzzy() {
    let dir = temp_dir("lnk");
    let paint = COMMON_APPS.iter().find(|a| a.canonical == "paint").unwrap();
    std::fs::write(dir.join("Print.lnk"), b"x").unwrap();
    assert_eq!(scan_shortcuts(&dir, paint, 0), None);
    // Symlink direktori tidak diikuti keluar pohon.
    #[cfg(unix)]
    {
        let outside = temp_dir("lnk-outside");
        std::fs::write(outside.join("Paint.lnk"), b"x").unwrap();
        std::os::unix::fs::symlink(&outside, dir.join("tautan")).unwrap();
        assert_eq!(scan_shortcuts(&dir, paint, 0), None);
        let _ = std::fs::remove_dir_all(&outside);
    }
    // Alias persis di subfolder asli ketemu.
    let sub = dir.join("Aksesori");
    std::fs::create_dir_all(&sub).unwrap();
    std::fs::write(sub.join("Gambar.lnk"), b"x").unwrap();
    assert_eq!(scan_shortcuts(&dir, paint, 0), Some(sub.join("Gambar.lnk")));
    let _ = std::fs::remove_dir_all(&dir);
}

// ---------------------------------------------------------------------
// Butir 4: visual2
// ---------------------------------------------------------------------

#[test]
fn verify_diff_rect_luar_dan_dimensi_beda_tidak_berubah() {
    let before = RgbaImage::filled(100, 100, [240, 240, 240, 255]).unwrap();
    let mut after = before.clone();
    after.fill_rect(Rect2::new(0, 0, 100, 100).unwrap(), [0, 0, 0, 255]);
    let outside = Rect2::new(500, 500, 40, 40).unwrap();
    let report = verify_diff(&before, &after, outside);
    assert!(!report.changed && report.changed_permille == 0);
    assert_eq!(report.roi, outside, "bukan ROI seluruh layar");
    let bigger = RgbaImage::filled(200, 100, [0, 0, 0, 255]).unwrap();
    let report = verify_diff(&before, &bigger, Rect2::new(10, 10, 20, 20).unwrap());
    assert!(!report.changed && report.mean_abs_diff == 0);
}

#[test]
fn verify_diff_ambang_hover_naik() {
    let before = RgbaImage::filled(100, 100, [240, 240, 240, 255]).unwrap();
    let rect = Rect2::new(40, 40, 20, 20).unwrap();
    // Hover kecil: 16 piksel berubah dari ROI 40x40 = 10 permille.
    let mut hover = before.clone();
    hover.fill_rect(Rect2::new(40, 40, 4, 4).unwrap(), [0, 0, 0, 255]);
    let report = verify_diff(&before, &hover, rect);
    assert!(report.changed_permille >= 5, "kasus lama lolos ambang lama");
    assert!(!report.changed, "{report:?}");
    // Pergeseran warna merata kecil: mean 5 < 8, bukan perubahan.
    let mut tint = before.clone();
    tint.fill_rect(Rect2::new(0, 0, 100, 100).unwrap(), [235, 235, 235, 255]);
    assert!(!verify_diff(&before, &tint, rect).changed);
    // Perubahan nyata tetap terdeteksi.
    let mut dialog = before.clone();
    dialog.fill_rect(Rect2::new(30, 30, 40, 40).unwrap(), [30, 30, 120, 255]);
    assert!(verify_diff(&before, &dialog, rect).changed);
    let mut strong_tint = before.clone();
    strong_tint.fill_rect(Rect2::new(0, 0, 100, 100).unwrap(), [228, 228, 228, 255]);
    assert!(verify_diff(&before, &strong_tint, rect).changed);
}

#[test]
fn leksikon_tanpa_duplikat_koreksi_jalan() {
    // Dulu daftar/dengar/sandi/kirim muncul dua kali sehingga
    // koreksi jarak-1 selalu dianggap ambigu dan batal.
    assert_eq!(correct_word_id("daftarr", 500), "daftar");
    assert_eq!(correct_word_id("dengarr", 500), "dengar");
    assert_eq!(correct_word_id("sandii", 500), "sandi");
    assert_eq!(correct_word_id("kirimm", 500), "kirim");
    assert_eq!(correct_word_id("Daftarr", 500), "Daftar");
    // Keyakinan tinggi tidak diubah.
    assert_eq!(correct_word_id("daftarr", 950), "daftarr");
}

#[test]
fn tesseract_path_tervalidasi_dan_stdout_dibatasi() {
    assert_eq!(MAX_TESSERACT_STDOUT_BYTES, 8 * 1024 * 1024);
    assert!(!validated_program_path(std::path::Path::new("tesseract")));
    assert!(!validated_program_path(std::path::Path::new(
        "/tidak/ada/tesseract"
    )));
    #[cfg(unix)]
    {
        let exe = std::env::current_exe().unwrap();
        assert!(validated_program_path(&exe), "{exe:?}");
    }
    if let Some(program) = semar::visual2::resolve_tesseract_program() {
        assert!(validated_program_path(&program), "{program:?}");
    }
    // Urutan GDI + batas take hanya bisa dijaga dari sumber di
    // platform non-Windows: GetDIBits sesudah SelectObject lama,
    // stdout dibaca lewat take berbatas.
    let source = std::fs::read_to_string(
        std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("src/visual2.rs"),
    )
    .unwrap();
    let deselect = source
        .find("SelectObject(memory_dc.0, old_object)")
        .unwrap();
    let get_dibits = source[deselect..].find("GetDIBits(").unwrap() + deselect;
    assert!(deselect < get_dibits);
    assert!(source.contains(".take(MAX_TESSERACT_STDOUT_BYTES as u64)"));
    assert!(!source.contains("Command::new(\"tesseract\")"));
}

// ---------------------------------------------------------------------
// Butir 11b/11c/11d
// ---------------------------------------------------------------------

#[test]
fn komponen_menyimpan_seed_dan_ocr_bingkai_utuh() {
    let mut mask = Mask::empty(10, 10).unwrap();
    // Komponen A membungkus titik B di dalam bbox-nya; seed A
    // adalah piksel A sendiri, bukan tinta B di sudut bbox.
    for (x, y) in [
        (4, 0),
        (4, 1),
        (4, 2),
        (4, 3),
        (3, 3),
        (2, 3),
        (1, 3),
        (0, 3),
        (0, 2),
    ] {
        mask.set(x, y, true);
    }
    mask.set(1, 1, true);
    let set = connected_components(&mask, Connectivity::Four);
    assert_eq!(set.components.len(), 2);
    for component in &set.components {
        assert!(
            mask.get(component.seed_x, component.seed_y),
            "seed wajib piksel tinta komponennya: {component:?}"
        );
    }
    let wrapping = set
        .components
        .iter()
        .find(|c| c.area == 9)
        .expect("komponen pembungkus");
    assert_eq!((wrapping.seed_x, wrapping.seed_y), (4, 0));
    // Penghapusan bingkai dari seed tidak menelan teks interior.
    let mut image = GrayImage::filled(400, 160, 255).unwrap();
    button(&mut image, Rect::new(40, 40, 220, 64).unwrap(), "SIMPAN");
    let ocr = recognize_text(&image);
    assert!(ocr.text.contains("SIMPAN"), "OCR: {:?}", ocr.text);
}

#[test]
fn cropzoom_approx_di_luar_layar_no_benefit() {
    let mut session =
        ZoomSession::new(Size::new(1920, 1080).unwrap(), Size::new(800, 600).unwrap());
    // Skor sempurna pun tidak menyelamatkan kotak di luar layar.
    assert_eq!(
        session.advance(Region::new(5000, 5000, 100, 100).unwrap(), 1000, 1000),
        ZoomDecision::Stop(StopReason::NoBenefit)
    );
    // Kotak raksasa seluruhnya di kiri layar: bukan "cukup besar".
    assert_eq!(
        session.advance(Region::new(-5000, 0, 4000, 4000).unwrap(), 0, 0),
        ZoomDecision::Stop(StopReason::NoBenefit)
    );
    // Kotak kecil di dalam layar tetap melangkah.
    let mut session =
        ZoomSession::new(Size::new(1920, 1080).unwrap(), Size::new(800, 600).unwrap());
    assert!(matches!(
        session.advance(Region::new(100, 100, 40, 20).unwrap(), 0, 0),
        ZoomDecision::Zoom { .. }
    ));
}

fn candidate(route: GroundRoute, score_milli: u16) -> Candidate {
    Candidate {
        route,
        semantic: 7,
        score_milli,
        rect: CandidateRect {
            x: 10,
            y: 10,
            w: 100,
            h: 40,
        },
    }
}

#[test]
fn router_bonus_hanya_bila_kedua_rute_kuat() {
    let merged_score = |input: &[Candidate]| {
        let mut out = [None; MAX_MERGED_CANDIDATES];
        let (len, merged) = merge_candidates(input, &mut out);
        assert_eq!((len, merged), (1, 1));
        out[0].unwrap().score_milli
    };
    assert_eq!(
        merged_score(&[
            candidate(GroundRoute::Structural, 600),
            candidate(GroundRoute::TextOcr, 600),
        ]),
        640
    );
    assert_eq!(
        merged_score(&[
            candidate(GroundRoute::Structural, 600),
            candidate(GroundRoute::TextOcr, 400),
        ]),
        600,
        "rute lemah tidak memberi bonus"
    );
    assert_eq!(
        merged_score(&[
            candidate(GroundRoute::TextOcr, 499),
            candidate(GroundRoute::Structural, 900),
        ]),
        900
    );
}

#[test]
fn router_alasan_bertanya_benar() {
    let plan = semar::ground_router::plan_routes(Default::default());
    let evidence = |route: GroundRoute, available: bool, count: u16| RouteEvidence {
        route,
        available,
        best_raw_milli: 0,
        second_raw_milli: 0,
        candidate_count: count,
    };
    // Rute tersedia tapi 0 kandidat: LowConfidence.
    let all_empty: Vec<_> = GroundRoute::ALL
        .iter()
        .map(|r| evidence(*r, true, 0))
        .collect();
    assert_eq!(
        decide(&plan, &all_empty),
        RouterDecision::Ask {
            reason: AskReason::LowConfidence,
            best_milli: 0
        }
    );
    // Satu rute tersedia kosong, sisanya tidak tersedia: tetap
    // LowConfidence, bukan NoRouteAvailable.
    let one_empty = vec![
        evidence(GroundRoute::Structural, true, 0),
        evidence(GroundRoute::TextOcr, false, 0),
        evidence(GroundRoute::VisualCropZoom, false, 0),
    ];
    assert!(matches!(
        decide(&plan, &one_empty),
        RouterDecision::Ask {
            reason: AskReason::LowConfidence,
            ..
        }
    ));
    // Benar-benar tidak ada rute: NoRouteAvailable.
    let none: Vec<_> = GroundRoute::ALL
        .iter()
        .map(|r| evidence(*r, false, 0))
        .collect();
    assert!(matches!(
        decide(&plan, &none),
        RouterDecision::Ask {
            reason: AskReason::NoRouteAvailable,
            ..
        }
    ));
}
