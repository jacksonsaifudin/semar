//! Regresi router konversi 31 Des 2026.
//!
//! Cacat panel: "ubah 30 Celsius ke Fahrenheit" membuat file
//! bernama "30", bukan menjawab 86 derajat Fahrenheit.
//! Kalimat konversi satuan/suhu, urutkan angka, dan bulatkan
//! desimal adalah hitungan lokal: pola niat tidak boleh
//! mengubahnya jadi aksi file/aplikasi, dan otak lokal wajib
//! menjawabnya sebagai hitungan tanpa langkah.

use std::collections::BTreeSet;

use semar::otak_lokal::{tafsir, BelajarView};
use semar::pola::tafsir_pola;

fn apps() -> BTreeSet<String> {
    BTreeSet::from(["chrome".to_string()])
}

fn jawaban_hitung(teks: &str) -> String {
    let hasil = tafsir(teks, &apps(), &BelajarView::default())
        .unwrap_or_else(|| panic!("otak lokal tidak menjawab: {teks}"));
    assert!(
        hasil.langkah.is_empty(),
        "{teks} jadi langkah aksi {:?}, bukan jawaban hitung",
        hasil.langkah
    );
    hasil
        .jawaban
        .unwrap_or_else(|| panic!("{teks} tanpa jawaban"))
}

#[test]
fn konversi_suhu_dan_satuan_bukan_aksi_pola() {
    for kalimat in [
        "ubah 30 Celsius ke Fahrenheit",
        "konversi 30 celsius ke fahrenheit",
        "ganti 100 fahrenheit jadi celsius",
        "konversikan 5 km ke meter",
        "ubah 2 jam ke menit",
        "konversi 1 kg ke gram",
        "ubah 300 kelvin ke celsius",
    ] {
        assert!(
            tafsir_pola(kalimat, &apps()).is_none(),
            "{kalimat} tidak boleh jadi aksi pola: {:?}",
            tafsir_pola(kalimat, &apps())
        );
    }
}

#[test]
fn konversi_dijawab_hitung_lokal_tanpa_langkah() {
    assert!(jawaban_hitung("ubah 30 Celsius ke Fahrenheit").contains("86"));
    assert!(jawaban_hitung("konversikan 5 km ke meter").contains("5.000"));
    assert!(jawaban_hitung("ubah 2 jam ke menit").contains("120"));
}

#[test]
fn urutkan_dan_bulatkan_bukan_aksi_pola() {
    for kalimat in [
        "urutkan angka 5, 2, 8, 1",
        "urutkan dari terbesar ke terkecil: 5, 2, 8, 1",
        "bulatkan 3,14159 ke dua angka desimal",
        "bulatkan 2,567 menjadi satu desimal",
    ] {
        assert!(
            tafsir_pola(kalimat, &apps()).is_none(),
            "{kalimat} tidak boleh jadi aksi pola: {:?}",
            tafsir_pola(kalimat, &apps())
        );
    }
    assert!(jawaban_hitung("urutkan angka 5, 2, 8, 1").contains("1, 2, 5, 8"));
    assert!(jawaban_hitung("bulatkan 3,14159 ke dua angka desimal").contains("3,14"));
    // Tanpa angka, kata yang sama bukan hitungan dan bukan aksi.
    assert!(tafsir_pola("urutkan berkas di folder unduhan", &apps()).is_none());
    assert!(tafsir_pola("bulatkan adonan sampai kalis", &apps()).is_none());
}

#[test]
fn aksi_file_aplikasi_dan_bingkai_isi_tetap_jalan() {
    // Perintah file/aplikasi persis tidak ikut terblokir guard
    // konversi, termasuk nama berkas yang kebetulan satuan suhu.
    let buat = tafsir_pola("bikin file catatan.txt isinya halo", &apps()).unwrap();
    assert_eq!(buat.pola, "buat_berkas");
    let ganti = tafsir_pola("ganti nama celsius.txt menjadi fahrenheit.txt", &apps()).unwrap();
    assert_eq!(ganti.pola, "ganti_nama");
    let buka = tafsir_pola("buka chrome", &apps()).unwrap();
    assert_eq!(buka.langkah, ["buka chrome"]);
    let volume = tafsir_pola("atur volume ke 50 persen", &apps()).unwrap();
    assert_eq!(volume.langkah, ["atur volume ke 50 persen"]);
    // Bingkai isi bebas: frasa konversi di dalamnya adalah isi
    // yang diketik/dicatat, bukan soal hitung.
    let ketik = tafsir_pola("ketik \"ubah 30 celsius ke fahrenheit\"", &apps()).unwrap();
    assert_eq!(ketik.langkah, ["ketik ubah 30 celsius ke fahrenheit"]);
    let catat = tafsir_pola("catat 30 celsius ke fahrenheit", &apps()).unwrap();
    assert_eq!(catat.langkah, ["catat 30 celsius ke fahrenheit"]);
    let ingatkan = tafsir_pola("ingatkan saya 5 menit lagi untuk ganti galon", &apps()).unwrap();
    assert_eq!(ingatkan.pola, "pengingat");
}

#[test]
fn parser_konversi_hitung_bukan_create_file() {
    use semar::command::parse_command;
    // Residu kritis: cabang ubah/edit (dan buat/tulis) parser
    // menelan angka pertama sebagai path, jadi kalimat
    // konversi yang jawab_hitung bisa jawab membuat file "30"
    // sebelum otak lokal sempat menjawab.
    for kalimat in [
        "ubah 30 Celsius ke Fahrenheit",
        "edit 30 celsius ke fahrenheit",
        "ubah 2 jam ke menit",
        "ubah 300 kelvin ke celsius",
        "buat 30.5 celsius ke fahrenheit",
        "tulis 30 celsius ke fahrenheit",
        "ganti 100 fahrenheit jadi celsius",
        "konversi 30 celsius ke fahrenheit",
        "konversikan 5 km ke meter",
    ] {
        assert!(
            parse_command(kalimat, &apps()).is_err(),
            "{kalimat} tidak boleh jadi aksi parser: {:?}",
            parse_command(kalimat, &apps())
        );
    }
    // Berkas persis dan bingkai isi bebas tetap aksi katalog:
    // guard hitung tidak menelan perintah file/catatan/ketik.
    let ubah = parse_command("ubah catatan.txt isi baru", &apps()).unwrap();
    assert_eq!(ubah.kind(), "create_file");
    let buat = parse_command("buat file catatan.txt isinya halo", &apps()).unwrap();
    assert_eq!(buat.kind(), "create_file");
    let catat = parse_command("catat 30 celsius ke fahrenheit", &apps()).unwrap();
    assert_eq!(catat.kind(), "note_append");
    let ketik = parse_command("ketik 30 celsius ke fahrenheit", &apps()).unwrap();
    assert_eq!(ketik.kind(), "type_text");
}

#[test]
fn mesin_konversi_dijawab_86_tanpa_file_tercipta() {
    use std::collections::BTreeMap;

    use semar::engine::{Engine, SystemLauncher};
    use semar::sandbox::Sandbox;

    let dir = std::env::temp_dir().join(format!(
        "semar-router-konversi-{}-{}",
        std::process::id(),
        semar::sha256::random_hex(4)
    ));
    std::fs::create_dir_all(&dir).unwrap();
    let sandbox_dir = dir.join("sandbox");
    let sandbox = Sandbox::open(&sandbox_dir).unwrap();
    let engine = Engine::new(sandbox, BTreeMap::new(), Box::new(SystemLauncher)).unwrap();
    let sebelum: BTreeSet<String> = std::fs::read_dir(&sandbox_dir)
        .unwrap()
        .map(|e| e.unwrap().file_name().to_string_lossy().into_owned())
        .collect();

    let hasil = engine.handle_command("ubah 30 Celsius ke Fahrenheit");
    assert!(!hasil.failed, "konversi gagal: {}", hasil.message);
    assert_eq!(hasil.classification, "SEPELE", "{}", hasil.message);
    assert!(hasil.message.contains("86"), "jawaban: {}", hasil.message);
    assert!(
        !sandbox_dir.join("30").exists(),
        "file 30 tercipta dari kalimat konversi"
    );
    let sesudah: BTreeSet<String> = std::fs::read_dir(&sandbox_dir)
        .unwrap()
        .map(|e| e.unwrap().file_name().to_string_lossy().into_owned())
        .collect();
    // Satu-satunya berkas baru yang boleh lahir adalah audit
    // log SEMAR sendiri, bukan berkas hasil perintah.
    let baru: Vec<&String> = sesudah.difference(&sebelum).collect();
    assert!(
        baru.iter().all(|nama| nama.as_str() == ".semar-audit.log"),
        "berkas baru dari konversi: {baru:?}"
    );

    // Majemuk: segmen konversi dijawab hitung, segmen lain
    // tetap jalan, tetap tanpa file angka.
    let majemuk = engine.handle_command("ubah 30 celsius ke fahrenheit lalu status");
    assert!(!majemuk.failed, "majemuk gagal: {}", majemuk.message);
    assert!(
        majemuk.message.contains("86"),
        "jawaban: {}",
        majemuk.message
    );
    assert!(!sandbox_dir.join("30").exists());
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn soal_jam_dan_keyboard_bukan_jam_sekarang_atau_ketik() {
    // Soal yang memuat kata jam/hari/tulis/potong bukan
    // pertanyaan jam sekarang dan bukan perintah keyboard.
    for kalimat in [
        "Sebuah pabrik membuat 1.240 botol dalam 8 jam dengan laju tetap. Berapa botol dibuat dalam 5 jam?",
        "Sepeda melaju 15 km per jam selama 2,4 jam. Berapa km jarak yang ditempuh?",
        "Jika hari ini Rabu, hari apa 100 hari lagi?",
        "Hari apa yang datang sesudah hari Kamis?",
        "Harga 7 buku tulis sama adalah Rp63.000. Berapa harga 11 buku tulis itu dalam rupiah?",
        "Sebuah kue dipotong 12 bagian sama, dimakan 5 bagian. Berapa persen kue yang dimakan, dibulatkan ke persen terdekat?",
    ] {
        let pola = tafsir_pola(kalimat, &apps());
        assert!(
            pola.as_ref().is_none_or(|p| {
                !matches!(p.pola, "jam" | "hari" | "tanggal" | "ketik" | "pintasan")
            }),
            "{kalimat} salah rute pola: {pola:?}"
        );
    }
    // Pertanyaan dan perintah aslinya tetap jalan.
    for (kalimat, pola_harap) in [
        ("jam berapa sekarang", "jam"),
        ("sekarang pukul berapa", "jam"),
        ("jam berapa sih", "jam"),
        ("hari apa ini", "hari"),
        ("hari ini hari apa ya", "hari"),
        ("tanggal berapa hari ini", "tanggal"),
        ("ketik halo dunia", "ketik"),
        ("potong teks ini", "pintasan"),
        ("tolong salin teks ini", "pintasan"),
    ] {
        let pola = tafsir_pola(kalimat, &apps())
            .unwrap_or_else(|| panic!("{kalimat} harus jadi pola {pola_harap}"));
        assert_eq!(pola.pola, pola_harap, "{kalimat}: {pola:?}");
    }
}
