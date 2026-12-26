// Tes Tahap A mata visual SEMAR. Modul belum terdaftar di
// lib.rs (koordinator yang mengintegrasikan), jadi berkas
// modul di-include langsung di sini.
// `include!` menolak inner doc comment `//!` di kepala modul,
// jadi pemuatan berkas yang sama memakai atribut path.
use semar::visual2::*;

fn hex_bytes(hex: &str) -> Vec<u8> {
    (0..hex.len())
        .step_by(2)
        .map(|i| u8::from_str_radix(&hex[i..i + 2], 16).expect("hex sah"))
        .collect()
}

fn lcg_image(width: u32, height: u32, seed: u64) -> RgbaImage {
    let mut state = seed;
    let mut pixels = Vec::with_capacity(width as usize * height as usize * 4);
    for _ in 0..width as usize * height as usize * 4 {
        state = state
            .wrapping_mul(6364136223846793005)
            .wrapping_add(1442695040888963407);
        pixels.push((state >> 33) as u8);
    }
    RgbaImage::new(width, height, pixels).expect("gambar sah")
}

#[test]
fn crc32_adler32_vektor_dikenal() {
    assert_eq!(crc32(b"123456789"), 0xCBF4_3926);
    assert_eq!(crc32(b""), 0);
    assert_eq!(adler32(b"Wikipedia"), 0x11E6_0398);
    assert_eq!(adler32(b""), 1);
}

#[test]
fn zlib_stored_roundtrip_dan_batas_output() {
    for size in [0usize, 1, 100, 65_535, 65_536, 200_000] {
        let data: Vec<u8> = (0..size).map(|i| (i % 251) as u8).collect();
        let packed = zlib_store(&data);
        let back = zlib_decompress(&packed, size.max(1)).expect("stored roundtrip");
        assert_eq!(back, data, "ukuran {size}");
    }
    let packed = zlib_store(b"data rahasia layar");
    assert!(zlib_decompress(&packed, 4).is_err(), "batas output keras");
    let mut rusak = packed.clone();
    let last = rusak.len() - 1;
    rusak[last] ^= 0xFF;
    assert_eq!(
        zlib_decompress(&rusak, 1024),
        Err(Visual2Error::AdlerMismatch)
    );
}

#[test]
fn inflate_stored_fixed_dynamic_dari_zlib_nyata() {
    // Dihasilkan zlib Python (level 9 default/dynamic, Z_FIXED,
    // Z_HUFFMAN_ONLY, level 0 stored) atas teks yang sama.
    let expected = "SEMAR visual2 inflate test. ".repeat(40).into_bytes();
    let fixed = hex_bytes("78010b76f5750c5228cb2c2e4dcc3152c8cc4bcb492c495528492d2ed153081e951b951b951b95a3400e0028537e68");
    let huffman = hex_bytes("780105c1b10d00200804c0557e020b37b0b0b4d10928302121343cceefdd996b6c3ccb12efb0b82e5450930d67aeb1f12c4bbcc3e2ba50414d369cb9c6c6b32cf10e8beb420535d970e61a1bcfb2c43b2cae0b15d464c3996b6c3ccb12efb0b82e5450930d67aeb1f12c4bbcc3e2ba50414d369cb9c6c6b32cf10e8beb420535d970e61a1bcfb2c43b2cae0b15d464c3996b6c3ccb12efb0b82e5450930d67aeb1f12c4bbcc3e2ba50414d369cb9c6c6b32cf10e8beb420535d970e61a1bcfb2c43b2cae0b15d464c3996b6c3ccb12efb0b82e5450930d67aeb1f12c4bbcc3e2ba50414d369cb9c6c6b32cf10e8beb420535d970e61a1bcfb2c43b2cae0b15d464c3996b6c3ccb12efb0b82e5450930d67aeb1f12c4bbcc3e2ba50414d369cb9c6c6b32cf10e8beb420535d970e61a1bcfb2c43b2cae0b15d464c3996b6c3ccb12efb0b82e5450930d67aeb1f12c4bbcc3e2ba50414d369cb9c6c6b32cf10e8beb420535d970e61a1bcfb2c43b2cae0b15d464c3996b6c3ccb12efb0b82e5450930d67aeb1f12c4bbcc3e2ba50414d369cb9c6c6b32cf10e8beb420535d970e61a1bcfb2c43b2cae0b15d464c3996b6c3ccb12efb0b82e5450930d67aeb1f12c4bbcc3e2ba50414d369cb9c6c6b32cf10e8beb420535d970e61a1bcfb2c43b2cae0b15d464c3996b6c3ccb12efb0b82e5450930d67aeb1f12c4bbcc3e2ba50414d369cb9c6c6b32cf10e8beb420535d970e61a1bcfb2c43b2cae0b15d464c3996b6c3ccb12efb0b82e5450930d67aeb1f12c4bbcc3e2ba50414d369cb9c6c6b32cf10e8beb420535d970e61a1bcfb2c43b2cae0b15d464c30728537e68");
    for (nama, packed) in [("fixed", fixed), ("huffman-only", huffman)] {
        let back = zlib_decompress(&packed, 4096).unwrap_or_else(|e| panic!("{nama}: {e}"));
        assert_eq!(back, expected, "{nama}");
    }
    // Dynamic Huffman asli (BTYPE=2) dari zlib Python atas
    // 600 kata Indonesia acak ber-seed: 4201 byte, CRC dikenal.
    let dynamic = hex_bytes("78da6d578b7283380cfc157ecd34943a84c780dd4eefeb4fd6ee0aa777d3992601a3c76ab512653ad3360f575ac76a9fcb743ed3b0a62bbdd2d7f04c67dee6b40dc774d9ff6d5ff7d38ebeaa3d33147b6e4eaf61cdcbb97feedbb0a4d58c0d5b5ad370d457fe5aecd4389d4bba86f9ac877d7fa5cdcc5fd3b237f3574d767e34573c604f6e7eca1ccb5cfe276fc3f7745ed94ece79f1685acc4b2addb7bf51a4e59aaeeeaae715f9dc96ec67f1748e337f27737258ee064431405a880cf535d9f561d91f136381fdd17039e3d16b2af5598733ffa45f0b69db4bfe34377627e2c0632fbbbf99cfcff4bd9fb9585c8f1f4352c83a0ce639a1348e92c3c0dcae7c95696d353b2cb4325970fb26ef289240bc72f2aa7ee4d7f0c8d762e72296f94c255f51c7a5babb6295bb22876a159b33cde096b94e4a84cf3cad845b0462b819860d9b7d19bed239a7a1362cd7c922cbe412505cf672d3e1396d0f0b7b189b53591131cdc36af1e86c57b8329db931cecd96f455ef5a3248cf9ef67ed36240e6edb16f93656597edf99423f8bfe8007d67a731da22581ae59e2d6b6243ff38c80a21771e00491e75a9ce3d04c56a75f044c14b9dd325b377a4655fc73daaf893965203b274bc40b4316da576b5603cd18e87111feeac75c67456ab81d5d3da82d545a3e0bf8ca0e2f28590cfba9a11676aab83da462d7edff8d8c7bbc4889ab97fa4627f5ec07ab5e0546bf85ba7ad769778e6958efdec1f6abd748a1eafdd51107b1f8d25a7e0b534d9c70a07bdc2ee0b0cd16a4e9a0009b4015dd17dd2c862969600311446f4f1c661c2a2658f3170c4f74e309ccdccae7df218aa29d900e52803a3e370d452af60813a911c8fe03a4780c55316d6ff2ff301cf95cd9f46029dc74dd554b614ff983e7a2e530a427aa2a724f4889f5525e585893ed157200beafaa6b866ba0a0195878490055415986dd3dcd06497312f0a1bc3841351c14601a180e8e02c1531badd95834240eff244abea2bf48637a8c6132a4157cdaccfd6d94e1f1db2381b25581b6a8c494cc18c15d7d8efeaa064901f11157b1ed140c798263fbcabef8a312979023aacef5d708886c55bfaab820035bcb38e2a468cb73f447b4f87c3b50cf5646bde547572ebae3af6f61f552289a82d2021641868863663362186b0db844ac2a7b2a0485e7d648d16279551097214ce710a5c1425427e54017515644e039d79819edd2840d7dfd029bf1b8098aeabd68e70c94680bc223839ea0a04d233913f33409488e1c32c5c0be222172d6736680aea32c782fd942c432bc40ea009065914b1415d0ab0728eb94e9ec708f06d5596247d40851ddd449f684064d18b1a32e43ab846bda701670657c7a802490a4841b5180c4884396ba143c00826b6d4e0b4d313e2d08d8f3f067db4ab1e98d7dde6db244772ef78a05b63aded554e3bfbaf4bafc7198cf3670987a3863e8124b85718f67b805a79f8a3089362c9b4a5d8dae8dc22e303dd54496e94de66884f33fcbab744304cdb316edd54c4194a38a085d5f7b2861a847ec456f23629407444c95e95c6b163843aa2e6b8830644c07c53f18bbe4ca9bf1c462889e490500025f40140e88428445794f647bdf9d93340cf7df110b4109aa606028dd9bed88cc80d0c6fce2129f89baa3767ac2cb6ea8e8eefdd85db90dd6853d50fbb170d0189f725062cf4855b83eddeda9b1bbc76fa4443ab80acf2fe4e14c4d209e3a601cf10b4b87a07a87240852740a7d0a686735f8078dd744f8438d2ee40821a800ea03451074fe82d163ee5c3e189b7d67877c66fed3adee57cb5447135bc5b8b3ae2d0358ff13fef274e7abef52341dcf817f54a2769");
    let back = zlib_decompress(&dynamic, 8192).expect("dynamic");
    assert_eq!(back.len(), 4201);
    assert_eq!(crc32(&back), 0x7268_986e);
    assert!(back.starts_with(b"terang sambung kerja"));
    assert!(back.ends_with(b"berkas layar tombol"));
    // Blok stored dari zlib level 0 (satu blok, LEN 1120).
    let stored = zlib_store(&expected);
    assert_eq!(zlib_decompress(&stored, 4096).expect("stored"), expected);
    // Distance melebihi output dan BTYPE 3 ditolak, bukan panik.
    assert!(inflate(&[0b111], 100).is_err());
    assert!(inflate(&[], 100).is_err());
}

#[test]
fn png_roundtrip_acak_dan_besar() {
    for (w, h, seed) in [(1, 1, 7u64), (64, 48, 42), (320, 200, 99)] {
        let image = lcg_image(w, h, seed);
        let png = encode_png(&image).expect("encode");
        assert_eq!(&png[..8], &[137, 80, 78, 71, 13, 10, 26, 10]);
        let back = decode_png(&png).expect("decode");
        assert_eq!(back.width, w);
        assert_eq!(back.height, h);
        assert_eq!(back.pixels, image.pixels);
    }
}

#[test]
fn png_decode_filter_dan_palette_dari_encoder_lain() {
    // PNG 4x5 RGBA, baris memakai filter 0,1,2,3,4 berurutan,
    // dibuat zlib/struct Python.
    let png = hex_bytes("89504e470d0a1a0a0000000d494844520000000400000005080600000062ad4ddb0000003449444154789c6360d008a85870e2838443c6841d0f380c2218b98ca29a162001262e34c02ca26113101a7a150842c1140bba0a00df7b18e7f1a1e14b0000000049454e44ae426082");
    let image = decode_png(&png).expect("decode filter");
    assert_eq!((image.width, image.height), (4, 5));
    assert_eq!(image.pixel(0, 0), Some([0, 40, 80, 120]));
    assert_eq!(image.pixel(3, 4), Some([8, 48, 88, 128]));
    // PNG palette 4x1.
    let palette = hex_bytes("89504e470d0a1a0a0000000d4948445200000004000000010803000000cee2ffff0000000c504c5445ff000000ff000000ff0a141e228829040000000d49444154789c63606064620600000f0007848e996d0000000049454e44ae426082");
    let image = decode_png(&palette).expect("decode palette");
    assert_eq!(image.pixel(0, 0), Some([255, 0, 0, 255]));
    assert_eq!(image.pixel(2, 0), Some([0, 0, 255, 255]));
    assert_eq!(image.pixel(3, 0), Some([10, 20, 30, 255]));
}

#[test]
fn png_rusak_ditolak_tanpa_panik() {
    assert_eq!(decode_png(&[]), Err(Visual2Error::EmptyInput));
    assert_eq!(
        decode_png(b"bukan png sama sekali"),
        Err(Visual2Error::NotPng)
    );
    let image = lcg_image(16, 16, 5);
    let png = encode_png(&image).expect("encode");
    assert!(decode_png(&png[..png.len() / 2]).is_err(), "terpotong");
    let mut crc_rusak = png.clone();
    crc_rusak[20] ^= 0xFF;
    assert!(matches!(
        decode_png(&crc_rusak),
        Err(Visual2Error::BadChunkCrc { .. })
    ));
    // Dimensi raksasa di IHDR ditolak sebelum alokasi.
    let mut raksasa = png.clone();
    raksasa[16..20].copy_from_slice(&16_000u32.to_be_bytes());
    raksasa[20..24].copy_from_slice(&16_000u32.to_be_bytes());
    let crc = crc32(&raksasa[12..29]);
    raksasa[29..33].copy_from_slice(&crc.to_be_bytes());
    assert!(matches!(
        decode_png(&raksasa),
        Err(Visual2Error::DimensionsTooLarge { .. })
    ));
}

#[test]
fn bgra_stride_bottom_up_dan_alpha_dipaksa() {
    // 2x2, stride 12 (4 byte padding), bottom-up.
    let mut bytes = vec![0u8; 24];
    // Baris bawah dulu: biru, putih. Lalu baris atas: merah, hijau.
    bytes[0..8].copy_from_slice(&[255, 0, 0, 0, 255, 255, 255, 0]);
    bytes[12..20].copy_from_slice(&[0, 0, 255, 0, 0, 255, 0, 0]);
    let rgba = bgra_to_rgba(&bytes, 2, 2, 12, true).expect("bgra");
    assert_eq!(&rgba[0..4], &[255, 0, 0, 255]);
    assert_eq!(&rgba[4..8], &[0, 255, 0, 255]);
    assert_eq!(&rgba[8..12], &[0, 0, 255, 255]);
    assert_eq!(&rgba[12..16], &[255, 255, 255, 255]);
    assert!(
        bgra_to_rgba(&bytes, 2, 2, 4, false).is_err(),
        "stride kecil"
    );
    assert!(
        bgra_to_rgba(&bytes[..8], 2, 2, 12, false).is_err(),
        "terpotong"
    );
}

#[test]
fn capture_platform_jujur() {
    #[cfg(not(windows))]
    assert!(matches!(
        capture_screen(),
        Err(Visual2Error::CaptureUnavailable(_))
    ));
    #[cfg(windows)]
    {
        let shot = capture_screen().expect("screenshot windows");
        assert!(shot.width > 0 && shot.height > 0);
    }
}

#[test]
fn ocr_huruf_kecil_angka_tanda_baca_cer() {
    let phrases = [
        "Simpan berkas",
        "Buka Pengaturan",
        "Hapus 12 pesan?",
        "Kirim ke teman!",
        "Harga Rp50.000,-",
        "Sandi: rahasia123",
        "Pukul 19.30 WIB",
        "file_name-01.txt",
        "abcdefghijklmnopqrstuvwxyz",
        "ABCDEFGHIJKLMNOPQRSTUVWXYZ",
        "0123456789",
        "Unduh aplikasi sekarang",
        "Jangan lupa bayar listrik",
        "Kata sandi salah; coba lagi",
    ];
    let mut bench = BenchReport::default();
    for scale in [2u32, 3] {
        for phrase in phrases {
            let image = render_text(phrase, scale, [10, 10, 10, 255], [250, 250, 250, 255], 8)
                .expect("render");
            let ocr = recognize_text2(&image);
            bench.add_cer(phrase, &ocr.text);
            println!("OCR skala {scale} acuan={phrase:?} hasil={:?}", ocr.text);
        }
    }
    println!(
        "CER OCR templat: {} permille ({} sunting / {} karakter)",
        bench.cer_permille(),
        bench.cer_edits,
        bench.cer_reference_chars
    );
    assert!(
        bench.cer_permille() <= 50,
        "CER {} permille melewati gerbang 5%",
        bench.cer_permille()
    );
}

#[test]
fn ocr_teks_terang_di_gelap_dan_derau_bintik() {
    let mut image = render_text(
        "Mode gelap aktif",
        3,
        [240, 240, 240, 255],
        [20, 20, 30, 255],
        10,
    )
    .expect("render");
    // Bintik derau 1 piksel tersebar deterministik.
    let mut state = 12345u64;
    for _ in 0..40 {
        state = state.wrapping_mul(6364136223846793005).wrapping_add(1);
        let x = (state >> 33) as u32 % image.width;
        state = state.wrapping_mul(6364136223846793005).wrapping_add(1);
        let y = (state >> 33) as u32 % image.height;
        image.set_pixel(x as i32, y as i32, [240, 240, 240, 255]);
    }
    let ocr = recognize_text2(&image);
    println!("OCR gelap+derau: {:?}", ocr.text);
    assert!(cer_permille("Mode gelap aktif", &ocr.text) <= 100);
}

#[test]
fn tsv_parser_dan_frasa() {
    let tsv = "level\tpage_num\tblock_num\tpar_num\tline_num\tword_num\tleft\ttop\twidth\theight\tconf\ttext\n\
1\t1\t0\t0\t0\t0\t0\t0\t800\t600\t-1\t\n\
5\t1\t1\t1\t1\t1\t40\t50\t70\t20\t96.5\tSimpan\n\
5\t1\t1\t1\t1\t2\t120\t50\t80\t20\t88.0\tberkas\n\
5\t1\t1\t1\t2\t1\t40\t120\t60\t20\t-1\tbuang\n\
5\t1\t1\t1\t2\t2\t40\t120\t60\t20\t77.25\tBatal\n\
baris\trusak\n";
    let words = parse_tesseract_tsv(tsv);
    assert_eq!(words.len(), 3);
    assert_eq!(words[0].conf_milli, 965);
    let candidates = candidates_from_tsv(&words);
    assert_eq!(candidates.len(), 2);
    assert_eq!(candidates[0].label, "Simpan berkas");
    assert_eq!(candidates[1].label, "Batal");
    assert!(parse_tesseract_tsv("").is_empty());
    assert!(parse_tesseract_tsv("tanpa\theader").is_empty());
}

#[test]
fn tesseract_sidecar_bila_tersedia() {
    let image =
        render_text("Simpan berkas", 5, [0, 0, 0, 255], [255, 255, 255, 255], 24).expect("render");
    let png = encode_png(&image).expect("png");
    match run_tesseract_tsv(&png, "ind", 30_000) {
        Ok(words) => {
            let joined = words
                .iter()
                .map(|w| w.text.to_lowercase())
                .collect::<Vec<_>>()
                .join(" ");
            println!("Tesseract ind: {joined:?} ({} kata)", words.len());
            assert!(joined.contains("simpan"), "hasil tesseract: {joined:?}");
        }
        Err(e) => println!("sidecar tidak tersedia, dilewati jujur: {e}"),
    }
    assert!(run_tesseract_tsv(&png, "ind;rm", 1000).is_err());
}

fn scene_ikon() -> (RgbaImage, Vec<Rect2>) {
    let mut image = RgbaImage::filled(480, 320, [245, 245, 245, 255]).expect("scene");
    let ink = [30, 90, 200, 255];
    // Kotak padat.
    let square = Rect2::new(40, 40, 36, 36).unwrap();
    image.fill_rect(square, ink);
    // Cakram.
    let disc = Rect2::new(160, 40, 40, 40).unwrap();
    for y in 0..40 {
        for x in 0..40 {
            let dx = x - 20;
            let dy = y - 20;
            if dx * dx + dy * dy <= 19 * 19 {
                image.set_pixel(160 + x, 40 + y, [200, 60, 40, 255]);
            }
        }
    }
    // Segitiga.
    let tri = Rect2::new(280, 40, 40, 36).unwrap();
    for y in 0..36 {
        let half = y * 20 / 36;
        for x in (20 - half)..=(20 + half) {
            image.set_pixel(280 + x, 40 + y, [40, 160, 70, 255]);
        }
    }
    // Tombol bingkai + teks.
    let button = Rect2::new(40, 160, 220, 56).unwrap();
    image.draw_rect_border(button, 3, [60, 60, 60, 255]);
    draw_text(&mut image, 70, 178, "Simpan", 2, [20, 20, 20, 255]);
    (image, vec![square, disc, tri, button])
}

#[test]
fn blob_ikon_dan_tombol_visual_saja() {
    let (image, truth) = scene_ikon();
    let blobs = detect_blobs(&image);
    println!("blob: {}", blobs.len());
    for blob in &blobs {
        println!("  {:?} skor {}", blob.rect, blob.score_milli);
    }
    let mut hit = 0;
    for target in &truth {
        let (cx, cy) = target.center();
        if blobs.iter().any(|b| b.rect.contains_point(cx, cy)) {
            hit += 1;
        }
    }
    assert!(hit >= 3, "hanya {hit}/4 target visual tertangkap blob");
}

#[test]
fn fusi_nms_nomor_dan_anak_valid() {
    let button = Rect2::new(100, 100, 200, 60).unwrap();
    let word = Rect2::new(150, 118, 100, 22).unwrap();
    let panel = Rect2::new(50, 50, 500, 300).unwrap();
    let icon = Rect2::new(420, 70, 32, 32).unwrap();
    let candidates = vec![
        Candidate2::structural(panel, "Panel utama", 900),
        Candidate2::structural(button, "Simpan berkas", 920),
        Candidate2::ocr(word, "Simpan berkas", 880),
        Candidate2::blob(button, 700),
        Candidate2::blob(icon, 780),
        Candidate2::ocr(Rect2::new(60, 60, 90, 20).unwrap(), "Judul", 850),
    ];
    let marks = fuse_candidates(candidates, 800, 600, &FuseConfig::default());
    for mark in &marks {
        println!(
            "[{}] {:?} {:?} sumber={} norm={:?}",
            mark.id, mark.rect, mark.label, mark.sources, mark.normalized
        );
    }
    let simpan = ground_query(&marks, "simpan berkas").expect("grounding simpan");
    assert_eq!(
        simpan.sources,
        CandidateSource::Structural.bit()
            | CandidateSource::Ocr.bit()
            | CandidateSource::Blob.bit(),
        "tiga sumber menyatu satu tanda"
    );
    assert_eq!(simpan.label_rect, Some(word));
    // Anak berlabel beda di dalam panel tetap tanda sendiri.
    assert!(ground_query(&marks, "judul").is_some());
    assert!(ground_query(&marks, "panel utama").is_some());
    // Nomor 1.. berurutan, normalisasi dalam 0..=1000.
    for (i, mark) in marks.iter().enumerate() {
        assert_eq!(mark.id, i as u32 + 1);
        assert!(mark.normalized.0 <= 1000 && mark.normalized.3 <= 1000);
    }
    // Query tanpa target tidak ditebak.
    assert!(ground_query(&marks, "terbang ke bulan").is_none());
    // Set-of-Marks tergambar dan bisa di-encode PNG.
    let (image, _) = scene_ikon();
    let scene_marks = fuse_candidates(detect_blobs(&image), 480, 320, &FuseConfig::default());
    let drawn = draw_marks(&image, &scene_marks);
    assert_ne!(drawn.pixels, image.pixels);
    let png = encode_png(&drawn).expect("png marks");
    assert!(decode_png(&png).is_ok());
}

#[test]
fn klik_pusat_origin_negatif_dan_verifikasi_diff() {
    let mut image = RgbaImage::filled(800, 600, [240, 240, 240, 255]).expect("img");
    image.origin_x = -1920;
    image.origin_y = -100;
    let mark = Mark {
        id: 3,
        rect: Rect2::new(100, 100, 200, 60).unwrap(),
        normalized: (125, 166, 375, 266),
        label: "Simpan".into(),
        label_rect: Some(Rect2::new(150, 118, 100, 22).unwrap()),
        score_milli: 900,
        sources: 3,
    };
    let plan = plan_click(&mark, &image);
    assert_eq!((plan.image_x, plan.image_y), (200, 129), "pusat label");
    assert_eq!((plan.screen_x, plan.screen_y), (-1720, 29));
    // Tanpa perubahan: tidak berubah.
    let same = verify_click(&image, &image.clone(), &plan);
    assert!(!same.changed && same.changed_permille == 0);
    // Dialog terbuka menutupi ROI: berubah.
    let mut after = image.clone();
    after.fill_rect(Rect2::new(80, 80, 300, 160).unwrap(), [30, 30, 120, 255]);
    let diff = verify_click(&image, &after, &plan);
    println!("diff dialog: {} permille", diff.changed_permille);
    assert!(diff.changed);
    // Animasi 2 piksel: bukan perubahan nyata.
    let mut tiny = image.clone();
    tiny.set_pixel(200, 129, [0, 0, 0, 255]);
    tiny.set_pixel(201, 129, [0, 0, 0, 255]);
    assert!(!verify_click(&image, &tiny, &plan).changed);
}

#[test]
fn label_match_prioritas() {
    assert_eq!(label_match_milli("Simpan", "simpan"), 1000);
    assert!(label_match_milli("simpan", "Simpan berkas") >= 850);
    assert!(label_match_milli("simpan berkas", "Simpan") >= 800);
    assert!(label_match_milli("pengaturan", "Pengaturann") >= GROUND_THRESHOLD_MILLI);
    assert!(label_match_milli("terbang", "Simpan berkas") < GROUND_THRESHOLD_MILLI);
}

const LABELS: &[&str] = &[
    "Simpan berkas",
    "Buka folder",
    "Hapus pesan",
    "Kirim surat",
    "Unduh gambar",
    "Unggah video",
    "Putar musik",
    "Jeda lagu",
    "Atur suara",
    "Mode gelap",
    "Bahasa Indonesia",
    "Profil pengguna",
    "Ubah sandi",
    "Daftar akun",
    "Masuk sekarang",
    "Keluar akun",
    "Cari teman",
    "Tambah grup",
    "Bagikan tautan",
    "Salin teks",
    "Tempel teks",
    "Potong gambar",
    "Perbarui aplikasi",
    "Pasang paket",
    "Lepas paket",
    "Sambung jaringan",
    "Putus sambungan",
    "Lihat riwayat",
    "Arsip pesan",
    "Pulihkan berkas",
    "Balas pesan",
    "Teruskan surat",
    "Tulis catatan",
    "Baca berita",
    "Dengar radio",
    "Atur jadwal",
    "Pengingat tugas",
    "Lihat kalender",
    "Bayar tagihan",
    "Lihat keranjang",
    "Pesan makanan",
    "Alamat rumah",
    "Nomor telepon",
    "Kode pos",
    "Bantuan teknis",
    "Tentang aplikasi",
    "Versi terbaru",
    "Kamera depan",
    "Mikrofon aktif",
    "Lokasi saya",
];

fn scene_tombol(labels: &[&str]) -> (RgbaImage, Vec<Rect2>) {
    let mut image = RgbaImage::filled(800, 600, [248, 248, 248, 255]).expect("scene");
    let mut rects = Vec::new();
    for (i, label) in labels.iter().enumerate() {
        let col = (i % 2) as i32;
        let row = (i / 2) as i32;
        let rect = Rect2::new(30 + col * 390, 24 + row * 112, 350, 76).unwrap();
        image.fill_rect(rect, [255, 255, 255, 255]);
        image.draw_rect_border(rect, 3, [70, 70, 70, 255]);
        draw_text(
            &mut image,
            rect.x + 24,
            rect.y + 28,
            label,
            2,
            [15, 15, 15, 255],
        );
        rects.push(rect);
    }
    (image, rects)
}

#[test]
fn benchmark_korpus_500_elemen() {
    let mut bench = BenchReport::default();
    let mut visual_only = BenchReport::default();
    let scenes = 50usize;
    let per_scene = 10usize;
    for scene in 0..scenes {
        let labels: Vec<&str> = (0..per_scene)
            .map(|k| LABELS[(scene * 7 + k * 5) % LABELS.len()])
            .collect();
        // Label dalam satu scene harus unik untuk ground truth.
        let mut unique: Vec<&str> = Vec::new();
        for label in labels {
            if !unique.contains(&label) {
                unique.push(label);
            }
        }
        let (image, rects) = scene_tombol(&unique);
        let structural: Vec<Candidate2> = unique
            .iter()
            .zip(rects.iter())
            .map(|(label, rect)| Candidate2::structural(*rect, *label, 920))
            .collect();
        let ocr = recognize_text2(&image);
        let ocr_candidates = candidates_from_ocr(&ocr.words);
        let blobs = detect_blobs(&image);
        // Jalur penuh: struktural + OCR + blob.
        let mut all = structural.clone();
        all.extend(ocr_candidates.iter().cloned());
        all.extend(blobs.iter().cloned());
        let marks = fuse_candidates(all, 800, 600, &FuseConfig::default());
        for (label, rect) in unique.iter().zip(rects.iter()) {
            bench.add_grounding(&marks, label, Some(*rect));
        }
        bench.add_grounding(&marks, "Terbang ke bulan", None);
        bench.add_grounding(&marks, "Beli pesawat terbang", None);
        // Jalur visual-saja: OCR + blob, tanpa struktural.
        if scene < 10 {
            let mut visual = ocr_candidates.clone();
            visual.extend(blobs.iter().cloned());
            let visual_marks = fuse_candidates(visual, 800, 600, &FuseConfig::default());
            for (label, rect) in unique.iter().zip(rects.iter()) {
                visual_only.add_grounding(&visual_marks, label, Some(*rect));
            }
            visual_only.add_grounding(&visual_marks, "Terbang ke bulan", None);
        }
        // CER teks scene: kata OCR vs label gabungan urutan baca.
        let expected_text = unique.join(" ");
        let got_text = ocr
            .words
            .iter()
            .map(|w| w.text.as_str())
            .collect::<Vec<_>>()
            .join(" ");
        bench.add_cer(&expected_text, &got_text);
    }
    println!(
        "BENCH penuh: elemen={} top1={}/{} ({} permille) aksi={} false={} ({} permille) CER={} permille",
        bench.grounding_total,
        bench.grounding_top1,
        bench.grounding_total,
        bench.top1_permille(),
        bench.actions,
        bench.false_actions,
        bench.false_action_permille(),
        bench.cer_permille()
    );
    println!(
        "BENCH visual-saja: elemen={} top1={}/{} ({} permille) false={}/{}",
        visual_only.grounding_total,
        visual_only.grounding_top1,
        visual_only.grounding_total,
        visual_only.top1_permille(),
        visual_only.false_actions,
        visual_only.actions
    );
    assert!(bench.grounding_total >= 450, "korpus mendekati 500 elemen");
    assert!(
        bench.top1_permille() >= 900,
        "grounding top-1 {} permille < gerbang 90%",
        bench.top1_permille()
    );
    assert!(
        bench.false_action_permille() <= 10,
        "false-action {} permille > gerbang 1%",
        bench.false_action_permille()
    );
    assert!(
        bench.cer_permille() <= 50,
        "CER scene {} permille > gerbang 5%",
        bench.cer_permille()
    );
    assert!(
        visual_only.top1_permille() >= 850,
        "visual-saja terklik {} permille < gerbang 85%",
        visual_only.top1_permille()
    );
}
