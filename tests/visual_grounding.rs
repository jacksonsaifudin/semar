//! Tes backend visual/OCR grounding (`semar::visual`).

use semar::visual::*;

// ---------------------------------------------------------------------
// Pembantu corpus
// ---------------------------------------------------------------------

/// PRNG deterministik (LCG) untuk corpus/fuzz tanpa dependensi.
struct Rng(u64);

impl Rng {
    fn next_u32(&mut self) -> u32 {
        self.0 = self
            .0
            .wrapping_mul(6364136223846793005)
            .wrapping_add(1442695040888963407);
        (self.0 >> 33) as u32
    }
    fn byte(&mut self) -> u8 {
        (self.next_u32() % 256) as u8
    }
    fn below(&mut self, n: u32) -> u32 {
        self.next_u32() % n.max(1)
    }
}

fn button(image: &mut GrayImage, rect: Rect, label: &str, scale: u32) {
    image.draw_rect_outline(rect, 2, 0);
    let text_w = text_width_px(label, scale).unwrap();
    let x = rect.x + (rect.w.saturating_sub(text_w) / 2) as i32;
    let y = rect.y + (rect.h.saturating_sub(GLYPH_HEIGHT * scale) / 2) as i32;
    draw_text_5x7(image, x, y, label, scale, 0).unwrap();
}

fn filled_button(image: &mut GrayImage, rect: Rect, label: &str, scale: u32) {
    image.fill_rect(rect, 30);
    let text_w = text_width_px(label, scale).unwrap();
    let x = rect.x + (rect.w.saturating_sub(text_w) / 2) as i32;
    let y = rect.y + (rect.h.saturating_sub(GLYPH_HEIGHT * scale) / 2) as i32;
    draw_text_5x7(image, x, y, label, scale, 255).unwrap();
}

fn ui_scene() -> (GrayImage, Vec<(Rect, &'static str)>) {
    let mut image = GrayImage::filled(800, 600, 255).unwrap();
    draw_text_5x7(&mut image, 40, 30, "PENGATURAN SEMAR", 3, 0).unwrap();
    let mut buttons = Vec::new();
    let labels = ["SIMPAN", "BATAL", "HAPUS", "KIRIM", "BUKA", "TUTUP"];
    for (i, label) in labels.iter().enumerate() {
        let rect = Rect {
            x: 40 + (i % 3) as i32 * 250,
            y: 120 + (i / 3) as i32 * 140,
            w: 200,
            h: 64,
        };
        if i == 3 {
            filled_button(&mut image, rect, label, 2);
        } else {
            button(&mut image, rect, label, 2);
        }
        buttons.push((rect, *label));
    }
    draw_text_5x7(&mut image, 40, 430, "VERSI 0.6.0 SIAP", 2, 0).unwrap();
    (image, buttons)
}

// ---------------------------------------------------------------------
// Dekoder
// ---------------------------------------------------------------------

#[test]
fn dekode_pgm_ppm_pbm_dan_bmp() {
    // P5 biner + komentar header.
    let pgm = b"P5\n# tangkapan layar\n3 2\n255\n\x00\x80\xff\x10\x20\x30";
    let image = decode_pgm(pgm).unwrap();
    assert_eq!((image.width(), image.height()), (3, 2));
    assert_eq!(image.pixels(), &[0, 128, 255, 16, 32, 48]);

    // P2 ASCII dengan maxval bukan 255: diskalakan.
    let image = decode_pgm(b"P2 2 2 15 0 15 7 3").unwrap();
    assert_eq!(image.pixels(), &[0, 255, 119, 51]);

    // P5 16-bit big-endian.
    let mut pgm16 = b"P5\n2 1\n65535\n".to_vec();
    pgm16.extend_from_slice(&[0xFF, 0xFF, 0x80, 0x00]);
    let image = decode_pgm(&pgm16).unwrap();
    assert_eq!(image.pixels(), &[255, 128]);

    // P6 warna -> luminans BT.601: merah 76, hijau 150, biru 29.
    let ppm = b"P6\n3 1\n255\n\xff\x00\x00\x00\xff\x00\x00\x00\xff";
    let image = decode_ppm(ppm).unwrap();
    assert_eq!(image.pixels(), &[76, 150, 29]);

    // P3 ASCII.
    let image = decode_ppm(b"P3 1 1 255 255 255 255").unwrap();
    assert_eq!(image.pixels(), &[255]);

    // P1/P4 PBM: 1 = hitam.
    let image = decode_image(b"P1 4 1 0 1 1 0").unwrap();
    assert_eq!(image.pixels(), &[255, 0, 0, 255]);
    let image = decode_image(b"P4\n8 1\n\xaa").unwrap();
    assert_eq!(image.pixels(), &[0, 255, 0, 255, 0, 255, 0, 255]);

    // Round-trip encode -> decode ketiga format.
    let source = GrayImage::from_fn(37, 23, |x, y| ((x * 7 + y * 13) % 256) as u8).unwrap();
    assert_eq!(decode_pgm(&source.encode_pgm()).unwrap(), source);
    assert_eq!(decode_ppm(&source.encode_ppm()).unwrap(), source);
    assert_eq!(decode_bmp(&source.encode_bmp24()).unwrap(), source);

    // Format salah jalur ditolak, bukan ditebak.
    assert!(decode_pgm(&source.encode_ppm()).is_err());
    assert!(decode_bmp(&source.encode_pgm()).is_err());
}

#[test]
fn dekode_bmp_varian() {
    // BMP 32-bit top-down buatan tangan 2x2.
    let mut bmp = Vec::new();
    let data_offset = 54u32;
    let image_bytes = 2 * 2 * 4u32;
    bmp.extend_from_slice(b"BM");
    bmp.extend_from_slice(&(data_offset + image_bytes).to_le_bytes());
    bmp.extend_from_slice(&[0; 4]);
    bmp.extend_from_slice(&data_offset.to_le_bytes());
    bmp.extend_from_slice(&40u32.to_le_bytes());
    bmp.extend_from_slice(&2i32.to_le_bytes());
    bmp.extend_from_slice(&(-2i32).to_le_bytes()); // top-down
    bmp.extend_from_slice(&1u16.to_le_bytes());
    bmp.extend_from_slice(&32u16.to_le_bytes());
    bmp.extend_from_slice(&0u32.to_le_bytes());
    bmp.extend_from_slice(&image_bytes.to_le_bytes());
    bmp.extend_from_slice(&[0; 16]);
    // BGRA: merah, hijau / biru, putih.
    bmp.extend_from_slice(&[0, 0, 255, 255, 0, 255, 0, 255]);
    bmp.extend_from_slice(&[255, 0, 0, 255, 255, 255, 255, 255]);
    let image = decode_bmp(&bmp).unwrap();
    assert_eq!(image.pixels(), &[76, 150, 29, 255]);

    // BMP 8-bit palet 2 warna.
    let mut bmp = Vec::new();
    let palette = [0u8, 0, 0, 0, 255, 255, 255, 0]; // hitam, putih (BGRA)
    let data_offset = 54 + palette.len() as u32;
    bmp.extend_from_slice(b"BM");
    bmp.extend_from_slice(&(data_offset + 4).to_le_bytes());
    bmp.extend_from_slice(&[0; 4]);
    bmp.extend_from_slice(&data_offset.to_le_bytes());
    bmp.extend_from_slice(&40u32.to_le_bytes());
    bmp.extend_from_slice(&3i32.to_le_bytes());
    bmp.extend_from_slice(&1i32.to_le_bytes());
    bmp.extend_from_slice(&1u16.to_le_bytes());
    bmp.extend_from_slice(&8u16.to_le_bytes());
    bmp.extend_from_slice(&0u32.to_le_bytes());
    bmp.extend_from_slice(&4u32.to_le_bytes());
    bmp.extend_from_slice(&[0; 8]);
    bmp.extend_from_slice(&2u32.to_le_bytes()); // colors used
    bmp.extend_from_slice(&0u32.to_le_bytes());
    bmp.extend_from_slice(&palette);
    bmp.extend_from_slice(&[0, 1, 0, 0]); // 3 piksel + padding
    let image = decode_bmp(&bmp).unwrap();
    assert_eq!(image.pixels(), &[0, 255, 0]);
}

#[test]
fn masukan_rusak_ditolak_tanpa_panik() {
    let cases: Vec<Vec<u8>> = vec![
        Vec::new(),
        b"P".to_vec(),
        b"P9 1 1 255 x".to_vec(),
        b"GIF89a....".to_vec(),
        b"P5 0 10 255 ".to_vec(),
        b"P5 10 0 255 ".to_vec(),
        b"P5 99999 99999 255 ".to_vec(), // dimensi raksasa: tolak sebelum alokasi
        b"P5 4000 4000 255 ".to_vec(), // 16 MP lewat batas piksel? 16.000.000 < batas, tapi data hilang
        b"P5 10 10 0 ".to_vec(),
        b"P5 10 10 70000 ".to_vec(),
        b"P5 10 10 255 pendek".to_vec(),
        b"P2 2 2 255 0 1 2".to_vec(),
        b"P2 2 2 255 0 1 2 999".to_vec(),
        b"P2 2 2 255 0 1 2 -5".to_vec(),
        b"P2 abc def 255 0".to_vec(),
        b"P6 2 2 255 \x01\x02\x03".to_vec(),
        b"BM".to_vec(),
        b"BM pendek sekali".to_vec(),
    ];
    for case in &cases {
        assert!(decode_image(case).is_err(), "harusnya ditolak: {case:?}");
    }
    // BMP dengan bpp/kompresi tak didukung.
    let mut bmp = GrayImage::filled(4, 4, 128).unwrap().encode_bmp24();
    bmp[28] = 16; // bpp 16
    assert!(decode_bmp(&bmp).is_err());
    let mut bmp = GrayImage::filled(4, 4, 128).unwrap().encode_bmp24();
    bmp[30] = 1; // kompresi
    assert!(decode_bmp(&bmp).is_err());
    let mut bmp = GrayImage::filled(4, 4, 128).unwrap().encode_bmp24();
    bmp.truncate(60); // data piksel terpotong
    assert!(decode_bmp(&bmp).is_err());
    // Header mengklaim dimensi raksasa: ditolak dari header saja.
    let mut bmp = GrayImage::filled(4, 4, 128).unwrap().encode_bmp24();
    bmp[18..22].copy_from_slice(&100_000i32.to_le_bytes());
    bmp[22..26].copy_from_slice(&100_000i32.to_le_bytes());
    assert!(matches!(
        decode_bmp(&bmp),
        Err(VisualError::DimensionsTooLarge { .. })
    ));
}

// ---------------------------------------------------------------------
// Binarisasi, proyeksi, komponen
// ---------------------------------------------------------------------

#[test]
fn otsu_polaritas_dan_proyeksi() {
    let mut image = GrayImage::filled(100, 60, 240).unwrap();
    image.fill_rect(Rect::new(10, 10, 30, 20).unwrap(), 20);
    let threshold = otsu_threshold(&image);
    assert!((20..240).contains(&threshold), "ambang {threshold}");
    assert_eq!(resolve_polarity(&image, threshold), Polarity::DarkOnLight);
    let mask = binarize(&image, Polarity::Auto);
    assert_eq!(mask.ink_count(), 30 * 20);
    let rows = row_projection(&mask);
    assert_eq!(rows[15], 30);
    assert_eq!(rows[0], 0);
    let cols = col_projection(&mask);
    assert_eq!(cols[15], 20);
    assert_eq!(projection_bands(&rows, 1, 0, 1), vec![(10, 30)]);

    // Terbalik: tinta terang di latar gelap.
    let mut image = GrayImage::filled(100, 60, 15).unwrap();
    image.fill_rect(Rect::new(10, 10, 30, 20).unwrap(), 245);
    let mask = binarize(&image, Polarity::Auto);
    assert_eq!(mask.ink_count(), 30 * 20);

    // Seragam: tidak ada tinta.
    let image = GrayImage::filled(50, 50, 128).unwrap();
    assert_eq!(binarize(&image, Polarity::Auto).ink_count(), 0);

    // Pita proyeksi dengan celah digabung sesuai max_gap.
    let projection = [0, 3, 3, 0, 0, 2, 2, 0, 5];
    assert_eq!(
        projection_bands(&projection, 1, 0, 1),
        vec![(1, 3), (5, 7), (8, 9)]
    );
    // Celah kosong 2 lalu 1: max_gap 2 menggabungkan semuanya.
    assert_eq!(projection_bands(&projection, 1, 2, 1), vec![(1, 9)]);
    assert_eq!(projection_bands(&projection, 1, 1, 1), vec![(1, 3), (5, 9)]);
    assert_eq!(projection_bands(&projection, 4, 0, 1), vec![(8, 9)]);
}

#[test]
fn komponen_terhubung_dan_klasifikasi_bentuk() {
    let mut mask = Mask::empty(60, 40).unwrap();
    // Bingkai tombol 40x20 di (5,5).
    for x in 5..45 {
        mask.set(x, 5, true);
        mask.set(x, 24, true);
    }
    for y in 5..25 {
        mask.set(5, y, true);
        mask.set(44, y, true);
    }
    // Blok solid 6x6 dan garis pemisah.
    for y in 30..36 {
        for x in 50..56 {
            mask.set(x, y, true);
        }
    }
    for x in 0..60 {
        mask.set(x, 38, true);
    }
    let set = connected_components(&mask, Connectivity::Eight);
    assert_eq!(set.components.len(), 3);
    assert!(!set.truncated);
    let frame = set.components.iter().find(|c| c.is_frame_like()).unwrap();
    assert_eq!(frame.rect, Rect::new(5, 5, 40, 20).unwrap());
    assert!(frame.density_permille < 200);
    assert!(set.components.iter().any(|c| c.is_rule_like()));

    // Diagonal: 8-arah menyatu, 4-arah terpisah.
    let mut mask = Mask::empty(10, 10).unwrap();
    for i in 0..10 {
        mask.set(i, i, true);
    }
    assert_eq!(
        connected_components(&mask, Connectivity::Eight)
            .components
            .len(),
        1
    );
    assert_eq!(
        connected_components(&mask, Connectivity::Four)
            .components
            .len(),
        10
    );

    // Batas komponen: titik-titik terpisah melebihi MAX_COMPONENTS.
    let mut mask = Mask::empty(320, 280).unwrap();
    for y in (0..280).step_by(2) {
        for x in (0..320).step_by(2) {
            mask.set(x, y, true);
        }
    }
    let set = connected_components(&mask, Connectivity::Four);
    assert!(set.truncated);
    assert_eq!(set.components.len(), MAX_COMPONENTS);
}

// ---------------------------------------------------------------------
// OCR
// ---------------------------------------------------------------------

#[test]
fn ocr_baris_spasi_multibaris_dan_terbalik() {
    let image = render_text_5x7("SIMPAN BERKAS 123", 2, 0, 255, 6).unwrap();
    let ocr = recognize_text(&image);
    assert_eq!(ocr.text, "SIMPAN BERKAS 123");
    assert!(ocr.score_milli >= 950, "skor {}", ocr.score_milli);
    assert_eq!(ocr.lines.len(), 1);
    assert_eq!(ocr.lines[0].chars.len(), 15);

    // Huruf kecil dibaca kapital.
    let image = render_text_5x7("simpan", 2, 0, 255, 4).unwrap();
    assert_eq!(recognize_text(&image).text, "SIMPAN");

    // Tinta terang di latar gelap.
    let image = render_text_5x7("MODE MALAM", 2, 255, 10, 6).unwrap();
    assert_eq!(recognize_text(&image).text, "MODE MALAM");

    // Dua baris.
    let mut image = GrayImage::filled(320, 120, 255).unwrap();
    draw_text_5x7(&mut image, 10, 10, "BARIS SATU", 2, 0).unwrap();
    draw_text_5x7(&mut image, 10, 60, "BARIS DUA 42", 2, 0).unwrap();
    let ocr = recognize_text(&image);
    assert_eq!(ocr.text, "BARIS SATU\nBARIS DUA 42");
    assert_eq!(ocr.lines.len(), 2);

    // Tanda baca dalam konteks.
    let image = render_text_5x7("HARGA: RP.1500,- (OK!)", 2, 0, 255, 6).unwrap();
    assert_eq!(recognize_text(&image).text, "HARGA: RP.1500,- (OK!)");

    // Noise piksel tunggal tidak meruntuhkan bacaan.
    let mut image = render_text_5x7("TAHAN NOISE", 3, 0, 255, 8).unwrap();
    let mut rng = Rng(42);
    for _ in 0..40 {
        let x = rng.below(image.width());
        let y = rng.below(image.height());
        let current = image.pixel(x, y).unwrap();
        image.set_pixel(x, y, 255 - current);
    }
    let ocr = recognize_text(&image);
    assert!(
        text_match_score_milli("TAHAN NOISE", &ocr.text) >= 800,
        "terbaca {:?}",
        ocr.text
    );

    // Gambar kosong/seragam: teks kosong, bukan karangan.
    assert_eq!(
        recognize_text(&GrayImage::filled(80, 40, 255).unwrap()).text,
        ""
    );
    assert_eq!(
        recognize_text(&GrayImage::filled(80, 40, 0).unwrap()).text,
        ""
    );
}

#[test]
fn font_5x7_kontrak() {
    // Setiap glyph berbeda dari glyph lain (kecuali spasi kosong).
    let chars: Vec<char> = supported_ocr_chars()
        .chars()
        .filter(|c| *c != ' ')
        .collect();
    assert!(chars.len() >= 58, "hanya {} glyph", chars.len());
    for (i, a) in chars.iter().enumerate() {
        for b in &chars[i + 1..] {
            assert_ne!(glyph_5x7(*a), glyph_5x7(*b), "glyph {a} == {b}");
        }
    }
    assert!(glyph_5x7('a').is_some());
    assert!(glyph_5x7('é').is_none());
    assert_eq!(text_width_px("ABC", 1).unwrap(), 17);
    assert_eq!(text_width_px("", 2).unwrap(), 0);
    assert!(render_text_5x7("halo é", 1, 0, 255, 0).is_err());
    assert!(render_text_5x7("ABC", 0, 0, 255, 0).is_err());
    assert!(render_text_5x7("ABC", MAX_TEXT_SCALE + 1, 0, 255, 0).is_err());
    // Skor kemiripan teks.
    assert_eq!(text_match_score_milli("simpan", "SIMPAN"), 1000);
    assert!(text_match_score_milli("SIMPAN", "SIMPAN BERKAS") >= 700);
    assert!(text_match_score_milli("SIMPAN", "BATAL") < 500);
    assert_eq!(text_match_score_milli("", "SIMPAN"), 0);
}

// ---------------------------------------------------------------------
// Deteksi + grounding
// ---------------------------------------------------------------------

#[test]
fn deteksi_ui_dan_grounding_label() {
    let (image, buttons) = ui_scene();
    let candidates = detect_regions_with_ocr(&image, &DetectConfig::default());
    let controls: Vec<_> = candidates
        .iter()
        .filter(|c| c.kind == CandidateKind::Control)
        .collect();
    assert!(controls.len() >= 6, "kontrol terdeteksi {}", controls.len());
    for (rect, label) in &buttons {
        let found = ground_text(&image, label, &DetectConfig::default());
        assert!(!found.is_empty(), "label {label} tidak ketemu");
        let best = &found[0];
        let (cx, cy) = best.center();
        assert!(
            rect.contains_point(cx, cy),
            "label {label}: pusat ({cx},{cy}) di luar tombol {rect:?}, kandidat {best:?}"
        );
        assert!(
            best.score_milli >= 800,
            "label {label} skor {}",
            best.score_milli
        );
    }
    // Judul dan baris versi terbaca sebagai teks.
    assert!(!ground_text(&image, "PENGATURAN", &DetectConfig::default()).is_empty());
    assert!(!ground_text(&image, "VERSI", &DetectConfig::default()).is_empty());
    // Label yang tidak ada: jujur kosong, bukan tebakan.
    assert!(ground_text(&image, "ZZZZQQ", &DetectConfig::default()).is_empty());
    // Gambar seragam: tidak ada kandidat.
    assert!(detect_regions(
        &GrayImage::filled(200, 100, 255).unwrap(),
        &DetectConfig::default()
    )
    .is_empty());
}

#[test]
fn gabung_kandidat_dan_nms() {
    let a = VisualCandidate {
        rect: Rect::new(10, 10, 100, 40).unwrap(),
        kind: CandidateKind::Control,
        score_milli: 800,
        text: Some("SIMPAN".into()),
        component_count: 7,
        density_permille: 150,
        source: CandidateSource::Components,
    };
    let mut duplicate = a.clone();
    duplicate.rect = Rect::new(12, 11, 98, 39).unwrap();
    duplicate.score_milli = 700;
    duplicate.kind = CandidateKind::TextLine;
    let text_inside = VisualCandidate {
        rect: Rect::new(35, 23, 50, 14).unwrap(),
        kind: CandidateKind::TextLine,
        score_milli: 750,
        text: Some("SIMPAN".into()),
        component_count: 6,
        density_permille: 300,
        source: CandidateSource::Projection,
    };
    let far = VisualCandidate {
        rect: Rect::new(400, 300, 80, 30).unwrap(),
        kind: CandidateKind::Control,
        score_milli: 600,
        text: None,
        component_count: 1,
        density_permille: 100,
        source: CandidateSource::Components,
    };
    let merged = merge_candidates(vec![a.clone(), duplicate, text_inside.clone(), far], 500);
    // Duplikat menyatu, teks di dalam kontrol TIDAK ditelan,
    // kandidat jauh tetap hidup: total 3.
    assert_eq!(merged.len(), 3, "{merged:?}");
    assert!(
        merged[0].score_milli > 800,
        "bonus gabungan: {}",
        merged[0].score_milli
    );
    assert_eq!(merged[0].source, CandidateSource::Merged);
    assert!(merged.iter().any(|c| c.rect == text_inside.rect));

    let kept = non_max_suppression(vec![a.clone(), a.clone(), text_inside], 500);
    assert_eq!(kept.len(), 2);
}

// ---------------------------------------------------------------------
// Integral image + template matching
// ---------------------------------------------------------------------

#[test]
fn integral_image_sama_dengan_brute_force() {
    let mut rng = Rng(7);
    let image = GrayImage::from_fn(64, 48, |_, _| rng.byte()).unwrap();
    let integral = IntegralImage::new(&image);
    for _ in 0..200 {
        let x = rng.below(60);
        let y = rng.below(44);
        let w = 1 + rng.below(64 - x);
        let h = 1 + rng.below(48 - y);
        let rect = Rect::new(x as i32, y as i32, w, h).unwrap();
        let mut brute_sum: u64 = 0;
        let mut brute_square: u64 = 0;
        for row in y..y + h {
            for col in x..x + w {
                let value = u64::from(image.pixel(col, row).unwrap());
                brute_sum += value;
                brute_square += value * value;
            }
        }
        assert_eq!(integral.rect_sum(rect), brute_sum);
        assert_eq!(integral.rect_square_sum(rect), brute_square);
        assert_eq!(
            integral.rect_mean_milli(rect),
            (brute_sum * 1000 / u64::from(w * h)) as u32
        );
    }
    // Persegi di luar gambar dijepit, bukan panik.
    assert_eq!(integral.rect_sum(Rect::new(-10, -10, 5, 5).unwrap()), 0);
    assert!(integral.rect_stddev_milli(Rect::full(64, 48)) > 0);
    let flat = IntegralImage::new(&GrayImage::filled(10, 10, 77).unwrap());
    assert_eq!(flat.rect_stddev_milli(Rect::full(10, 10)), 0);
    assert_eq!(flat.rect_mean_milli(Rect::full(10, 10)), 77_000);
}

fn icon_template() -> GrayImage {
    // Ikon 18x18 pola khas: bingkai + diagonal + titik tengah.
    let mut icon = GrayImage::filled(18, 18, 255).unwrap();
    icon.draw_rect_outline(Rect::full(18, 18), 2, 0);
    icon.draw_line(2, 15, 15, 2, 0);
    icon.fill_rect(Rect::new(7, 7, 4, 4).unwrap(), 0);
    icon
}

#[test]
fn template_matching_posisi_inversi_dan_stride() {
    let template = icon_template();
    let mut image = GrayImage::filled(400, 300, 255).unwrap();
    // Tempel ikon di (123, 87) dan salinan kedua di (300, 200).
    for (ox, oy) in [(123u32, 87u32), (300, 200)] {
        for y in 0..18 {
            for x in 0..18 {
                image.set_pixel(ox + x, oy + y, template.pixel(x, y).unwrap());
            }
        }
    }
    draw_text_5x7(&mut image, 20, 20, "IKON DI SINI", 2, 0).unwrap();
    let found = template_match(&image, &template, &TemplateMatchConfig::default());
    assert_eq!(found.len(), 2, "{found:?}");
    assert_eq!(found[0].score_milli, 1000);
    let positions: Vec<(i32, i32)> = found.iter().map(|m| (m.rect.x, m.rect.y)).collect();
    assert!(positions.contains(&(123, 87)));
    assert!(positions.contains(&(300, 200)));

    // Skor eksak satu posisi.
    let exact = template_score_at(&image, &template, 123, 87, false).unwrap();
    assert_eq!(exact.score_milli, 1000);
    assert_eq!(exact.mean_abs_diff_milli, 0);
    assert!(template_score_at(&image, &template, 390, 290, false).is_none());

    // Inversi: ikon putih di latar hitam hanya ketemu dengan allow_invert.
    let mut dark = GrayImage::filled(200, 150, 0).unwrap();
    for y in 0..18 {
        for x in 0..18 {
            dark.set_pixel(50 + x, 60 + y, 255 - template.pixel(x, y).unwrap());
        }
    }
    let config = TemplateMatchConfig {
        allow_invert: true,
        ..TemplateMatchConfig::default()
    };
    let found = template_match(&dark, &template, &config);
    assert_eq!(found.len(), 1);
    assert!(found[0].inverted);
    assert_eq!((found[0].rect.x, found[0].rect.y), (50, 60));

    // Templat lebih besar dari gambar: kosong jujur.
    let big = GrayImage::filled(500, 500, 0).unwrap();
    assert!(template_match(&image, &big, &TemplateMatchConfig::default()).is_empty());

    // Gambar besar memaksa stride adaptif; penyempurnaan lokal
    // tetap menemukan posisi eksak ganjil.
    let mut large = GrayImage::filled(1600, 1200, 255).unwrap();
    for y in 0..18 {
        for x in 0..18 {
            large.set_pixel(1231 + x, 777 + y, template.pixel(x, y).unwrap());
        }
    }
    let found = template_match(&large, &template, &TemplateMatchConfig::default());
    assert_eq!(found.len(), 1, "{found:?}");
    assert_eq!((found[0].rect.x, found[0].rect.y), (1231, 777));
    assert_eq!(found[0].score_milli, 1000);
}

// ---------------------------------------------------------------------
// Crop-zoom rekursif
// ---------------------------------------------------------------------

#[test]
fn zoom_crop_dan_pemetaan_balik() {
    let mut image = GrayImage::filled(640, 480, 255).unwrap();
    draw_text_5x7(&mut image, 300, 200, "KECIL", 1, 0).unwrap();
    let crop = Rect::new(280, 180, 80, 60).unwrap();
    let zoomed = zoom_crop(&image, crop, 640, 480).unwrap();
    assert_eq!(zoomed.width(), 640);
    assert_eq!(zoomed.height(), 480);
    // Teks yang diperbesar terbaca OCR.
    assert_eq!(recognize_text(&zoomed).text, "KECIL");
    // Pemetaan balik: kotak teks di gambar zoom -> sekitar (300,200).
    let ocr = recognize_text(&zoomed);
    let line = &ocr.lines[0];
    let mapped = map_rect_from_zoom(line.rect, crop, zoomed.width(), zoomed.height());
    assert!((mapped.x - 300).abs() <= 2, "x hasil petak {}", mapped.x);
    assert!((mapped.y - 200).abs() <= 2, "y hasil petak {}", mapped.y);
    assert!(zoom_crop(&image, Rect::new(5000, 5000, 10, 10).unwrap(), 100, 100).is_err());
}

#[test]
fn crop_zoom_menemukan_teks_kecil_dan_templat() {
    // Teks skala 1 (tinggi 7 px) di layar 640x480: terlalu kecil
    // untuk diterima langsung, crop-zoom harus memperbesarnya.
    let mut image = GrayImage::filled(640, 480, 255).unwrap();
    draw_text_5x7(&mut image, 40, 40, "MENU UTAMA", 2, 0).unwrap();
    draw_text_5x7(&mut image, 420, 360, "SIMPAN", 1, 0).unwrap();
    draw_text_5x7(&mut image, 60, 400, "BATALKAN SEMUA", 1, 0).unwrap();
    let outcome = find_text_crop_zoom(&image, "SIMPAN", &CropZoomConfig::default());
    let candidate = outcome
        .candidate
        .expect("SIMPAN harus ketemu via crop-zoom");
    assert!(outcome.depth >= 1, "kedalaman {}", outcome.depth);
    assert!(!outcome.path.is_empty());
    assert!(outcome.nodes_visited >= 2);
    let (cx, cy) = candidate.center();
    assert!(
        (420..456).contains(&cx) && (360..368).contains(&cy),
        "pusat ({cx},{cy}) bukan di teks SIMPAN, kandidat {candidate:?}"
    );
    assert_eq!(candidate.source, CandidateSource::CropZoom);

    // Templat kecil di gambar besar.
    let template = icon_template();
    let mut image = GrayImage::filled(800, 600, 255).unwrap();
    for y in 0..18 {
        for x in 0..18 {
            image.set_pixel(611 + x, 433 + y, template.pixel(x, y).unwrap());
        }
    }
    let outcome = find_template_crop_zoom(&image, &template, &CropZoomConfig::default());
    let candidate = outcome.candidate.expect("ikon harus ketemu");
    let (cx, cy) = candidate.center();
    assert!(
        (611..629).contains(&cx) && (433..451).contains(&cy),
        "pusat ({cx},{cy})"
    );

    // Tidak ada target: anggaran simpul dihormati, hasil kosong jujur.
    let config = CropZoomConfig {
        max_depth: 2,
        viewport_width: 320,
        viewport_height: 240,
        node_budget: 21,
        ..CropZoomConfig::default()
    };
    let blank = GrayImage::filled(640, 480, 255).unwrap();
    let outcome = find_text_crop_zoom(&blank, "TIDAKADA", &config);
    assert!(outcome.candidate.is_none());
    assert!(
        outcome.nodes_visited <= 21,
        "simpul {}",
        outcome.nodes_visited
    );
}

// ---------------------------------------------------------------------
// Corpus besar (>= 300 kasus bermakna, dihitung dan dilaporkan)
// ---------------------------------------------------------------------

#[test]
fn corpus_visual_grounding() {
    let mut cases: u32 = 0;

    // 1) Dekode: pola piksel beragam ukuran lewat PGM/PPM/BMP.
    let mut rng = Rng(1234);
    for i in 0..48 {
        let w = 1 + rng.below(90);
        let h = 1 + rng.below(70);
        let seed = rng.next_u32();
        let image = GrayImage::from_fn(w, h, |x, y| {
            ((x.wrapping_mul(31) ^ y.wrapping_mul(17) ^ seed) % 256) as u8
        })
        .unwrap();
        let decoded = match i % 3 {
            0 => decode_pgm(&image.encode_pgm()).unwrap(),
            1 => decode_ppm(&image.encode_ppm()).unwrap(),
            _ => decode_bmp(&image.encode_bmp24()).unwrap(),
        };
        assert_eq!(decoded, image, "round-trip kasus {i}");
        cases += 1;
    }
    // Maxval scaling beragam.
    for maxval in [1u32, 3, 7, 15, 31, 63, 100, 200, 255, 1000, 4095, 65535] {
        let text = format!("P2 3 1 {maxval} 0 {maxval} {}", maxval / 2);
        let image = decode_pgm(text.as_bytes()).unwrap();
        assert_eq!(image.pixel(0, 0), Some(0));
        assert_eq!(image.pixel(1, 0), Some(255));
        let middle = image.pixel(2, 0).unwrap();
        let expected = (((maxval / 2) * 255 + maxval / 2) / maxval) as u8;
        assert_eq!(middle, expected, "maxval {maxval}");
        cases += 1;
    }

    // 2) OCR setiap glyph dalam konteks, skala 1..=3.
    for ch in supported_ocr_chars().chars().filter(|c| *c != ' ') {
        for scale in 1..=3u32 {
            let text = format!("A{ch}A");
            let image = render_text_5x7(&text, scale, 0, 255, 3 * scale).unwrap();
            let ocr = recognize_text(&image);
            assert_eq!(ocr.text, text, "glyph {ch:?} skala {scale}");
            cases += 1;
        }
    }

    // 3) OCR kata label UI beragam skala/polaritas/padding.
    let words = [
        "SIMPAN",
        "BATAL",
        "HAPUS",
        "KIRIM",
        "BUKA",
        "TUTUP",
        "MASUK",
        "KELUAR",
        "DAFTAR",
        "CARI",
        "UNDUH",
        "UNGGAH",
        "SALIN",
        "TEMPEL",
        "POTONG",
        "GANTI",
        "BUAT BARU",
        "PILIH SEMUA",
        "LANJUT",
        "KEMBALI",
        "SELESAI",
        "MULAI",
        "BERHENTI",
        "SETUJU",
        "TOLAK",
        "BANTUAN",
        "PENGATURAN",
        "BERANDA",
        "PROFIL",
        "KELUAR AKUN",
        "SAVE",
        "CANCEL",
        "DELETE",
        "SEARCH",
        "LOGIN",
        "LOGOUT",
        "DOWNLOAD",
        "UPLOAD",
        "SETTINGS",
        "HOME",
        "MENU",
        "FILE",
        "FOLDER",
        "EMAIL",
        "HARGA 1500",
        "TOTAL 99",
        "VERSI 2",
        "BAB 12",
    ];
    for (i, word) in words.iter().enumerate() {
        let scale = 1 + (i % 3) as u32;
        let (ink, background) = if i % 4 == 3 { (255, 20) } else { (0, 255) };
        let image = render_text_5x7(word, scale, ink, background, 2 + (i % 5) as u32).unwrap();
        assert_eq!(
            recognize_text(&image).text,
            *word,
            "kata {word} skala {scale}"
        );
        cases += 1;
    }

    // 4) Deteksi + grounding tombol di grid posisi/ukuran/label.
    let labels = ["SIMPAN", "BATAL", "KIRIM", "BUKA", "HAPUS", "CARI"];
    for i in 0..36 {
        let mut image = GrayImage::filled(640, 480, 255).unwrap();
        let label = labels[i % labels.len()];
        let rect = Rect {
            x: 20 + (i % 6) as i32 * 100,
            y: 20 + (i / 6) as i32 * 70,
            w: 170,
            h: 52,
        };
        if i % 5 == 4 {
            filled_button(&mut image, rect, label, 2);
        } else {
            button(&mut image, rect, label, 2);
        }
        // Pengganggu: teks lain dan garis pemisah.
        draw_text_5x7(&mut image, 20, 450, "PENGGANGGU 123", 1, 0).unwrap();
        image.fill_rect(Rect::new(0, 440, 640, 2).unwrap(), 0);
        let found = ground_text(&image, label, &DetectConfig::default());
        assert!(!found.is_empty(), "kasus deteksi {i} label {label}");
        let (cx, cy) = found[0].center();
        assert!(
            rect.contains_point(cx, cy),
            "kasus {i}: pusat ({cx},{cy}) di luar {rect:?}"
        );
        cases += 1;
    }

    // 5) Template matching di grid posisi.
    let template = icon_template();
    for i in 0..36 {
        let mut image = GrayImage::filled(320, 240, 255).unwrap();
        let ox = (i % 6) as u32 * 50 + 3;
        let oy = (i / 6) as u32 * 38 + 5;
        for y in 0..18 {
            for x in 0..18 {
                image.set_pixel(ox + x, oy + y, template.pixel(x, y).unwrap());
            }
        }
        let found = template_match(&image, &template, &TemplateMatchConfig::default());
        assert_eq!(found.len(), 1, "kasus templat {i}");
        assert_eq!((found[0].rect.x, found[0].rect.y), (ox as i32, oy as i32));
        assert_eq!(found[0].score_milli, 1000);
        cases += 1;
    }

    // 6) Komponen + proyeksi bentuk beragam.
    for i in 0..30u32 {
        let mut mask = Mask::empty(120, 90).unwrap();
        let rects = 1 + (i % 4);
        for r in 0..rects {
            let x0 = 5 + r * 28;
            let y0 = 5 + (i % 3) * 10;
            for y in y0..y0 + 12 {
                for x in x0..x0 + 18 {
                    mask.set(x, y, true);
                }
            }
        }
        let set = connected_components(&mask, Connectivity::Eight);
        assert_eq!(set.components.len() as u32, rects, "kasus komponen {i}");
        let rows = row_projection(&mask);
        assert_eq!(rows.iter().sum::<u32>(), mask.ink_count() as u32);
        cases += 1;
    }

    // 7) Geometri rect + gabungan kandidat geseran beragam.
    for offset in 0..30i32 {
        let a = Rect::new(100, 100, 80, 40).unwrap();
        let b = Rect::new(100 + offset, 100, 80, 40).unwrap();
        let iou = a.iou_permille(b);
        if offset == 0 {
            assert_eq!(iou, 1000);
        } else {
            assert!(iou < 1000);
        }
        assert_eq!(a.intersection(b).unwrap().w, (80 - offset) as u32);
        assert!(a.union(b).contains_rect(a) && a.union(b).contains_rect(b));
        cases += 1;
    }

    // 8) Crop-zoom teks kecil di posisi beragam.
    for i in 0..12 {
        let mut image = GrayImage::filled(640, 480, 255).unwrap();
        let tx = 30 + (i % 4) * 150;
        let ty = 30 + (i / 4) * 150;
        draw_text_5x7(&mut image, tx, ty, "TARGET", 1, 0).unwrap();
        draw_text_5x7(&mut image, 30, 450, "LAINNYA", 2, 0).unwrap();
        let outcome = find_text_crop_zoom(&image, "TARGET", &CropZoomConfig::default());
        let candidate = outcome
            .candidate
            .unwrap_or_else(|| panic!("crop-zoom kasus {i} gagal"));
        let (cx, cy) = candidate.center();
        assert!(
            (tx..tx + 36).contains(&cx) && (ty..ty + 8).contains(&cy),
            "crop-zoom kasus {i}: pusat ({cx},{cy}) target ({tx},{ty})"
        );
        cases += 1;
    }

    eprintln!("corpus_visual_grounding: {cases} kasus bermakna lolos");
    assert!(cases >= 300, "corpus hanya {cases} kasus");
}

// ---------------------------------------------------------------------
// Fuzz ringan: tidak panik pada data acak
// ---------------------------------------------------------------------

#[test]
fn fuzz_tidak_panik() {
    let mut rng = Rng(99);
    let mut decoded_ok = 0u32;
    for i in 0..300 {
        let len = rng.below(512) as usize;
        let mut bytes: Vec<u8> = (0..len).map(|_| rng.byte()).collect();
        // Separuh kasus diberi magic sah agar jalur dekoder dalam
        // benar-benar terlatih, bukan hanya penolakan magic.
        if i % 2 == 0 && bytes.len() >= 2 {
            let magic: &[u8] = match i % 6 {
                0 => b"P5",
                2 => b"P6",
                _ => b"BM",
            };
            bytes[0] = magic[0];
            bytes[1] = magic[1];
        }
        if decode_image(&bytes).is_ok() {
            decoded_ok += 1;
        }
    }
    eprintln!("fuzz dekoder: 300 masukan acak, {decoded_ok} terdekode, 0 panik");

    for i in 0..60 {
        let w = 8 + rng.below(120);
        let h = 8 + rng.below(90);
        let image = GrayImage::from_fn(w, h, |_, _| rng.byte()).unwrap();
        let _ = detect_regions(&image, &DetectConfig::default());
        let _ = recognize_text(&image);
        let template = GrayImage::from_fn(8, 8, |_, _| rng.byte()).unwrap();
        let _ = template_match(&image, &template, &TemplateMatchConfig::default());
        if i % 6 == 0 {
            let config = CropZoomConfig {
                max_depth: 2,
                viewport_width: 160,
                viewport_height: 120,
                node_budget: 21,
                ..CropZoomConfig::default()
            };
            let outcome = find_text_crop_zoom(&image, "SIMPAN", &config);
            assert!(outcome.nodes_visited <= 21);
        }
    }
}

// ---------------------------------------------------------------------
// Benchmark angka deteksi
// ---------------------------------------------------------------------

#[test]
fn benchmark_deteksi_angka() {
    // Adegan UI 1280x720: judul + 12 tombol berlabel + teks kaki.
    let mut image = GrayImage::filled(1280, 720, 255).unwrap();
    draw_text_5x7(&mut image, 48, 36, "PANEL KONTROL SEMAR", 3, 0).unwrap();
    let labels = [
        "SIMPAN", "BATAL", "HAPUS", "KIRIM", "BUKA", "TUTUP", "MASUK", "KELUAR", "CARI", "UNDUH",
        "SALIN", "TEMPEL",
    ];
    for (i, label) in labels.iter().enumerate() {
        let rect = Rect {
            x: 48 + (i % 4) as i32 * 300,
            y: 120 + (i / 4) as i32 * 150,
            w: 240,
            h: 72,
        };
        if i % 4 == 3 {
            filled_button(&mut image, rect, label, 2);
        } else {
            button(&mut image, rect, label, 2);
        }
    }
    draw_text_5x7(&mut image, 48, 640, "STATUS SIAP 100 PERSEN", 2, 0).unwrap();

    let report = benchmark_detection(&image, 10, &DetectConfig::default());
    eprintln!(
        "benchmark deteksi+OCR {}x{}: {} iterasi, {} kandidat/iterasi, \
         {} us/iterasi, {} piksel/detik, total {} ms",
        report.width,
        report.height,
        report.iterations,
        report.candidates_per_iteration,
        report.micros_per_iteration,
        report.pixels_per_second,
        report.elapsed_millis
    );
    assert!(report.candidates_per_iteration >= 12);
    assert!(report.pixels_per_second > 0);

    // Akurasi grounding pada adegan benchmark: 12/12 label ketemu
    // di tombolnya masing-masing.
    let mut hits = 0;
    for (i, label) in labels.iter().enumerate() {
        let rect = Rect {
            x: 48 + (i % 4) as i32 * 300,
            y: 120 + (i / 4) as i32 * 150,
            w: 240,
            h: 72,
        };
        let found = ground_text(&image, label, &DetectConfig::default());
        if found.first().is_some_and(|c| {
            let (cx, cy) = c.center();
            rect.contains_point(cx, cy)
        }) {
            hits += 1;
        }
    }
    eprintln!("benchmark grounding: {hits}/12 label tepat di tombolnya");
    assert_eq!(hits, 12);

    // Benchmark template matching layar penuh.
    let template = icon_template();
    let mut screen = image.clone();
    for y in 0..18 {
        for x in 0..18 {
            screen.set_pixel(1000 + x, 600 + y, template.pixel(x, y).unwrap());
        }
    }
    let started = std::time::Instant::now();
    let iterations = 10;
    let strict = TemplateMatchConfig {
        min_score_milli: 950,
        ..TemplateMatchConfig::default()
    };
    for _ in 0..iterations {
        let found = template_match(&screen, &template, &strict);
        assert_eq!(found.len(), 1);
        assert_eq!((found[0].rect.x, found[0].rect.y), (1000, 600));
    }
    let elapsed = started.elapsed();
    eprintln!(
        "benchmark template 1280x720: {} us/pencarian ({} iterasi)",
        elapsed.as_micros() / iterations,
        iterations
    );
}
