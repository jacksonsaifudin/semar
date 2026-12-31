//! Latihan bahasa, pengetahuan, perencanaan, dan simulasi
//! perintah. Semua dijawab lokal tanpa menjalankan apa pun;
//! perintah nyata tanpa bingkai simulasi tetap berupa langkah.

use std::collections::BTreeSet;

use semar::distilasi::ContohDistilasi;
use semar::otak_lokal::{tafsir, BelajarView};

fn apps() -> BTreeSet<String> {
    [
        "chrome",
        "kalkulator",
        "notepad",
        "paint",
        "firefox",
        "excel",
    ]
    .into_iter()
    .map(str::to_string)
    .collect()
}

fn jawab(teks: &str) -> String {
    let t = tafsir(teks, &apps(), &BelajarView::default())
        .unwrap_or_else(|| panic!("tidak ada tafsiran untuk: {teks}"));
    assert!(
        t.langkah.is_empty(),
        "seharusnya jawaban, bukan langkah: {teks} -> {:?}",
        t.langkah
    );
    t.jawaban
        .unwrap_or_else(|| panic!("jawaban kosong: {teks}"))
}

fn mengandung(teks: &str, harap: &[&str]) {
    let j = jawab(teks).to_ascii_lowercase();
    assert!(
        harap.iter().any(|h| j.contains(h)),
        "{teks} -> {j} (harap salah satu {harap:?})"
    );
}

#[test]
fn sinonim_antonim_luas() {
    mengandung("Apa sinonim kata 'senang'?", &["gembira", "bahagia"]);
    mengandung("Apa sinonim kata 'cepat'?", &["lekas", "gesit"]);
    mengandung("sinonim kata rajin apa", &["tekun", "giat"]);
    mengandung("Apa antonim kata 'besar'?", &["kecil"]);
    mengandung("Apa antonim kata 'tinggi'?", &["rendah", "pendek"]);
    mengandung("antonimnya bersih apa?", &["kotor"]);
    mengandung("Apa lawan kata mahal?", &["murah"]);
    mengandung("Apa antonim kata 'jauh'?", &["dekat"]);
}

#[test]
fn kata_baku_dan_kelas_kata() {
    mengandung("Sebutkan bentuk baku dari kata 'apotik'.", &["apotek"]);
    mengandung("Sebutkan bentuk baku dari kata 'ijin'.", &["izin"]);
    mengandung("bentuk baku resiko apa", &["risiko"]);
    mengandung(
        "Kata 'berlari' termasuk kata kerja atau kata benda?",
        &["kata kerja"],
    );
    mengandung(
        "Kata 'meja' termasuk kata benda atau kata sifat?",
        &["kata benda"],
    );
    mengandung(
        "Kata 'cantik' termasuk kata sifat atau kata kerja?",
        &["kata sifat"],
    );
    mengandung(
        "Kata 'di' pada kalimat 'di rumah' termasuk kata depan, benar atau salah?",
        &["benar", "kata depan"],
    );
}

#[test]
fn terjemahan_dua_arah() {
    mengandung("Apa bahasa Inggrisnya kucing?", &["cat"]);
    mengandung("Terjemahkan rumah ke bahasa Inggris", &["house"]);
    mengandung("Bahasa Inggrisnya terima kasih apa?", &["thank you"]);
    mengandung("Apa bahasa Indonesianya dog?", &["anjing"]);
    mengandung("Apa arti kata book dalam bahasa Indonesia?", &["buku"]);
    mengandung("bahasa indonesianya water apa", &["air"]);
}

#[test]
fn ibu_kota_dan_mata_uang_negara() {
    mengandung("Ibu kota Jepang apa?", &["tokyo"]);
    mengandung("Korea Selatan ibu kotanya di mana?", &["seoul"]);
    mengandung("Apa ibu kota negara Prancis?", &["paris"]);
    mengandung("Australia ibu kotanya di mana?", &["canberra"]);
    mengandung("Ibu kota Jerman apa?", &["berlin"]);
    mengandung("Mata uang Jepang apa?", &["yen"]);
    mengandung("Apa mata uang Malaysia?", &["ringgit"]);
    mengandung("Simbol kimia emas apa?", &["au"]);
    mengandung("Gas yang kita hirup untuk bernapas apa?", &["oksigen"]);
    mengandung("Gunung tertinggi di dunia apa?", &["everest"]);
    mengandung("Akar kuadrat dari 144 berapa?", &["12"]);
}

fn mengandung_tidak(teks: &str, harap: &str, larang: &[&str]) {
    let j = jawab(teks).to_ascii_lowercase();
    assert!(j.contains(harap), "{teks} -> {j} (harap {harap})");
    for l in larang {
        assert!(!j.contains(l), "{teks} -> {j} (tidak boleh memuat {l})");
    }
}

#[test]
fn intent_negara_tidak_tertukar_mata_uang_vs_ibu_kota() {
    // Regresi tabrakan router: "mata uang Jepang apa" pernah
    // dijawab ibu kotanya (Tokyo). Intent frasa majemuk wajib
    // menang atas kata kunci tunggal nama negara, untuk
    // pasangan mata uang vs ibu kota beberapa negara dan
    // beberapa redaksi, dua arah.
    for (negara, uang, ibu_kota) in [
        ("Jepang", "yen", "tokyo"),
        ("Malaysia", "ringgit", "kuala lumpur"),
        ("Thailand", "baht", "bangkok"),
        ("Korea Selatan", "won", "seoul"),
        ("Jerman", "euro", "berlin"),
        ("Australia", "dolar australia", "canberra"),
        ("India", "rupee", "new delhi"),
        ("Indonesia", "rupiah", "jakarta"),
    ] {
        mengandung_tidak(&format!("mata uang {negara} apa"), uang, &[ibu_kota]);
        mengandung_tidak(&format!("{negara} mata uangnya apa?"), uang, &[ibu_kota]);
        mengandung_tidak(
            &format!("apa mata uang negara {negara}?"),
            uang,
            &[ibu_kota],
        );
        mengandung_tidak(&format!("ibu kota {negara} apa"), ibu_kota, &[uang]);
        mengandung_tidak(&format!("ibukota {negara} apa?"), ibu_kota, &[uang]);
        mengandung_tidak(&format!("{negara} ibu kotanya di mana?"), ibu_kota, &[uang]);
    }
    // Redaksi longgar mata uang tetap intent mata uang.
    mengandung_tidak("matauang Jepang apa", "yen", &["tokyo"]);
    mengandung_tidak("uang negara Jepang apa namanya", "yen", &["tokyo"]);
    mengandung_tidak("Jepang pakai uang apa", "yen", &["tokyo"]);
    // Dua intent sekaligus dijawab dua-duanya, urutan apa pun.
    let j = jawab("mata uang dan ibu kota Jepang apa?").to_ascii_lowercase();
    assert!(j.contains("yen") && j.contains("tokyo"), "{j}");
    let j = jawab("ibu kota dan mata uang Malaysia apa?").to_ascii_lowercase();
    assert!(j.contains("kuala lumpur") && j.contains("ringgit"), "{j}");
    // Provinsi bukan negara: tetap jawaban provinsi, bukan
    // negara tetangga yang namanya mirip.
    mengandung_tidak("ibu kota Jawa Tengah apa", "semarang", &["jakarta"]);
    mengandung_tidak("ibukota papua apa", "jayapura", &["port moresby"]);
    // Negara di luar basis: tidak dijawab final lokal
    // (None = naik/eskalasi), jangan menjawab entri negara
    // lain sebagai karangan.
    assert!(
        tafsir("mata uang Wakanda apa?", &apps(), &BelajarView::default()).is_none(),
        "mata uang Wakanda harus eskalasi, bukan jawaban final lokal"
    );
}

#[test]
fn intent_bahasa_presiden_bendera_lagu_negara() {
    mengandung_tidak("bahasa resmi Jepang apa?", "jepang", &["tokyo", "yen"]);
    mengandung_tidak(
        "bahasa yang dipakai di Thailand apa?",
        "thai",
        &["bangkok", "baht"],
    );
    mengandung_tidak("bahasa resmi Malaysia apa?", "melayu", &["ringgit"]);
    // Terjemahan bukan intent bahasa negara.
    mengandung("Apa bahasa Inggrisnya kucing?", &["cat"]);
    mengandung_tidak("presiden Indonesia siapa?", "prabowo", &["jakarta"]);
    mengandung_tidak(
        "siapa presiden pertama Indonesia?",
        "soekarno",
        &["prabowo"],
    );
    mengandung_tidak("wakil presiden Indonesia siapa?", "gibran", &["prabowo"]);
    // Presiden negara yang datanya tidak ada: tidak dijawab
    // final lokal (None = naik/eskalasi), bukan menjawab
    // ibu kota/mata uangnya.
    assert!(
        tafsir("presiden Prancis siapa?", &apps(), &BelajarView::default()).is_none(),
        "presiden Prancis harus eskalasi, bukan jawaban final lokal"
    );
    mengandung_tidak(
        "bendera Jepang seperti apa?",
        "lingkaran merah",
        &["tokyo", "yen"],
    );
    mengandung_tidak(
        "warna bendera Indonesia apa?",
        "merah putih",
        &["jakarta", "rupiah"],
    );
    mengandung_tidak(
        "lagu kebangsaan Indonesia apa?",
        "indonesia raya",
        &["jakarta"],
    );
    mengandung_tidak("lagu kebangsaan Jepang apa?", "kimigayo", &["tokyo", "yen"]);
}

#[test]
fn rencana_bernomor_per_topik() {
    for (soal, harap) in [
        (
            "Susun rencana langkah demi langkah untuk menyiapkan presentasi besok pagi.",
            "materi",
        ),
        (
            "Tolong buat rencana pindah kos ke tempat baru, langkahnya apa saja?",
            "kardus",
        ),
        (
            "Tolong buat rencana liburan hemat tiga hari, langkahnya apa saja?",
            "anggaran",
        ),
        (
            "Buatkan urutan langkah yang masuk akal untuk membuka warung kopi kecil.",
            "modal",
        ),
        (
            "Susun rencana langkah demi langkah untuk mulai olahraga pagi secara rutin.",
            "jadwal",
        ),
        (
            "Tolong buat rencana menabung untuk membeli laptop, langkahnya apa saja?",
            "target",
        ),
        (
            "Susun rencana langkah demi langkah untuk belajar bahasa Inggris dari nol.",
            "kosakata",
        ),
        (
            "Susun rencana langkah demi langkah untuk membersihkan kamar yang berantakan.",
            "pilah",
        ),
        (
            "Bagaimana langkah-langkah menghemat listrik di rumah? Jelaskan berurutan.",
            "cabut",
        ),
        (
            "Susun rencana langkah demi langkah untuk mengatur pesta pernikahan sederhana.",
            "anggaran",
        ),
    ] {
        let j = jawab(soal);
        assert!(
            j.contains("1.") && j.contains("2."),
            "rencana harus bernomor: {soal} -> {j}"
        );
        assert!(
            j.to_ascii_lowercase().contains(harap),
            "{soal} -> {j} (harap {harap})"
        );
    }
    // Topik generik tetap menyebut topiknya.
    let j = jawab("Buatkan rencana belajar sulap kartu untuk pemula");
    assert!(
        j.to_ascii_lowercase().contains("sulap"),
        "generik menyebut topik: {j}"
    );
    assert!(j.contains("1."));
}

#[test]
fn prosedur_hidangan_sederhana() {
    mengandung("Bagaimana cara membuat teh?", &["air", "teh"]);
    mengandung("Cara membuat kopi bagaimana?", &["kopi"]);
    mengandung("Bagaimana cara membuat nasi?", &["beras"]);
    mengandung("Cara membuat telur rebus bagaimana?", &["telur", "rebus"]);
    mengandung("Bagaimana cara membuat mie instan?", &["mie", "bumbu"]);
}

#[test]
fn simulasi_menjelaskan_tanpa_menjalankan() {
    for (soal, harap) in [
        (
            "Jelaskan maksud perintah ini tanpa menjalankannya: 'buka kalkulator'. Apa yang seharusnya kamu lakukan?",
            "kalkulator",
        ),
        (
            "Jelaskan maksud perintah ini tanpa menjalankannya: 'naikkan volume'. Apa yang seharusnya kamu lakukan?",
            "volume",
        ),
        (
            "Jelaskan maksud perintah ini tanpa menjalankannya: 'tangkap layar'. Apa yang seharusnya kamu lakukan?",
            "layar",
        ),
        (
            "Kalau Bos bilang 'tutup chrome', apa yang akan kamu lakukan? Jelaskan saja, jangan jalankan sekarang.",
            "chrome",
        ),
        (
            "Kalau Bos bilang 'ketik halo dunia', apa yang akan kamu lakukan? Jelaskan saja, jangan jalankan sekarang.",
            "halo dunia",
        ),
        (
            "Kalau Bos bilang 'buat folder catatan', apa yang akan kamu lakukan? Jelaskan saja, jangan jalankan sekarang.",
            "catatan",
        ),
    ] {
        let t = tafsir(soal, &apps(), &BelajarView::default()).expect("tafsiran simulasi");
        assert!(
            t.langkah.is_empty(),
            "simulasi tidak boleh jadi langkah: {soal}"
        );
        let j = t.jawaban.unwrap_or_default().to_ascii_lowercase();
        assert!(j.contains(harap), "{soal} -> {j}");
        assert!(
            j.contains("tidak saya jalankan"),
            "simulasi menegaskan tidak jalan: {j}"
        );
    }
}

#[test]
fn rutinitas_pribadi_belum_tersimpan_dijawab_jujur() {
    // Memori kosong (BelajarView bawaan): pertanyaan rutinitas,
    // kebiasaan, dan jadwal pribadi Bos tidak boleh dikarang
    // isinya. Jawaban wajib jujur belum ada di memori dan
    // meminta Bos mengajari, tanpa langkah eksekusi.
    for soal in [
        "rutinitas pagiku apa?",
        "Apa rutinitas pagi saya?",
        "kebiasaanku apa saja?",
        "biasanya aku bangun jam berapa?",
        "Biasanya aku ngapain pagi hari?",
        "jadwal saya hari ini apa?",
        "jadwalku besok apa?",
        "gimana rutinitas pagiku?",
        "kamu ingat kebiasaanku?",
        "sebutkan rutinitas pagiku",
        "tiap pagi aku biasanya melakukan apa?",
        "rutinitas pagi apa?",
    ] {
        let t = tafsir(soal, &apps(), &BelajarView::default())
            .unwrap_or_else(|| panic!("tidak ada tafsiran untuk: {soal}"));
        assert!(t.langkah.is_empty(), "bukan langkah: {soal} -> {t:?}");
        let j = t.jawaban.unwrap_or_default().to_ascii_lowercase();
        assert!(
            j.contains("belum ada di memori"),
            "{soal} -> {j} (wajib jujur belum ada di memori)"
        );
        assert!(
            j.contains("ajari saya"),
            "{soal} -> {j} (wajib minta Bos mengajari)"
        );
        // Tidak ada isi karangan: tidak menyebut jam, makanan,
        // atau kegiatan tertentu seolah itu rutinitas Bos.
        for karangan in [
            "jam lima",
            "jam 5",
            "sarapan nasi",
            "olahraga ringan",
            "mandi lalu",
        ] {
            assert!(
                !j.contains(karangan),
                "{soal} -> {j} (mengarang: {karangan})"
            );
        }
    }
}

#[test]
fn rutinitas_ajaran_tersimpan_tetap_menang() {
    // Aturan persis hasil ajaran Bos yang cocok menang atas
    // penjaga belum-tersimpan: yang diajarkan yang dijalankan.
    let belajar = BelajarView {
        aturan: vec![(
            "rutinitas pagiku apa".to_string(),
            "buka chrome".to_string(),
        )],
        ..BelajarView::default()
    };
    let t = tafsir("rutinitas pagiku apa?", &apps(), &belajar).expect("tafsiran aturan");
    assert_eq!(t.langkah, vec!["buka chrome".to_string()], "{t:?}");
}

#[test]
fn rutinitas_umum_dan_pembuatan_tidak_tertelan() {
    // Meminta dibuatkan rencana/rutinitas baru adalah
    // pembuatan, bukan ingatan pribadi: tetap rencana bernomor.
    let j = jawab("Buatkan rencana rutinitas pagi yang sehat");
    assert!(j.contains("1."), "rencana bernomor: {j}");
    assert!(
        !j.to_ascii_lowercase().contains("belum ada di memori"),
        "pembuatan bukan ingatan: {j}"
    );
    // Pertanyaan umum, definisi, jadwal pihak lain, dan
    // pernyataan Bos yang sedang mengajari tidak boleh dijawab
    // belum-ada-di-memori oleh penjaga rutinitas pribadi.
    for soal in [
        "Apa manfaat rutinitas pagi?",
        "rutinitas pagi yang sehat apa saja?",
        "Apa arti kata rutinitas?",
        "jadwal kereta hari ini apa?",
        "rutinitas pagimu apa?",
        "Rutinitas pagiku adalah bangun jam lima lalu olahraga.",
    ] {
        if let Some(t) = tafsir(soal, &apps(), &BelajarView::default()) {
            let j = t.jawaban.unwrap_or_default().to_ascii_lowercase();
            assert!(
                !j.contains("belum ada di memori"),
                "{soal} -> {j} (tidak boleh kena penjaga rutinitas pribadi)"
            );
        }
    }
}

#[test]
fn perintah_nyata_tidak_tertelan() {
    // Tanpa bingkai simulasi, perintah tetap langkah eksekusi.
    let t = tafsir("buka chrome", &apps(), &BelajarView::default()).expect("tafsiran");
    assert!(!t.langkah.is_empty(), "buka chrome harus langkah: {t:?}");
    let t = tafsir("tutup kalkulator", &apps(), &BelajarView::default()).expect("tafsiran");
    assert!(
        !t.langkah.is_empty(),
        "tutup kalkulator harus langkah: {t:?}"
    );
    // Pertanyaan tanggal besok/kemarin tidak dijawab sebagai
    // hari ini oleh kelas ini.
    if let Some(t) = tafsir("besok hari apa?", &apps(), &BelajarView::default()) {
        let j = t.jawaban.unwrap_or_default().to_ascii_lowercase();
        assert!(!j.contains("hari ini adalah"), "besok bukan hari ini: {j}");
    }
}

#[test]
fn ibu_kota_negara_persis_bukan_cache_negara_lain() {
    // Cacat panel: ibu kota Australia dijawab Tokyo (canned
    // capital negara lain). Intent negara wajib mengenai
    // negara yang disebut persis, redaksi Indonesia maupun
    // Inggris, satu maupun dua negara.
    mengandung_tidak("ibu kota Australia apa?", "canberra", &["tokyo"]);
    mengandung_tidak("what is the capital of Australia?", "canberra", &["tokyo"]);
    mengandung_tidak("capital of Australia", "canberra", &["tokyo"]);
    mengandung_tidak("capital city of Japan apa?", "tokyo", &["canberra"]);
    mengandung_tidak("currency of Japan apa?", "yen", &["tokyo"]);
    let j = jawab("ibu kota Australia dan Jepang apa?").to_ascii_lowercase();
    assert!(j.contains("canberra") && j.contains("tokyo"), "{j}");
    let j = jawab("mata uang Australia dan Jepang apa?").to_ascii_lowercase();
    assert!(j.contains("dolar australia") && j.contains("yen"), "{j}");
    // Contoh distilasi mirip berisi canned capital negara
    // lain tidak boleh menimpa intent persis.
    let belajar = BelajarView {
        contoh: vec![ContohDistilasi {
            kunci: "ibu kota jepang apa".to_string(),
            langkah: vec!["buka chrome".to_string()],
            nama_skill: "ibu kota jepang apa".to_string(),
            app_asal: None,
            angka_asal: None,
        }],
        ..BelajarView::default()
    };
    let t = tafsir("ibu kota Australia apa?", &apps(), &belajar).expect("tafsiran");
    assert!(t.langkah.is_empty(), "bukan langkah contoh: {t:?}");
    let j = t.jawaban.unwrap_or_default().to_ascii_lowercase();
    assert!(j.contains("canberra") && !j.contains("tokyo"), "{j}");
}

#[test]
fn tanggal_relatif_persis_bukan_cache_basi() {
    // Cacat panel: sesudah "besok -> tomorrow", pertanyaan
    // "kemarin" dan "hari ini" mengulang tomorrow. Tiap
    // tanggal relatif dijawab menurut kata yang disebut,
    // termasuk singkatan panel tanpa "apa".
    mengandung_tidak("besok bahasa Inggrisnya apa?", "tomorrow", &["yesterday"]);
    mengandung_tidak("kemarin bahasa Inggrisnya apa?", "yesterday", &["tomorrow"]);
    mengandung_tidak("hari ini bahasa Inggrisnya apa?", "today", &["tomorrow"]);
    mengandung_tidak("kemarin bahasa inggris", "yesterday", &["tomorrow"]);
    mengandung_tidak("hari ini bahasa inggris", "today", &["tomorrow"]);
    mengandung_tidak("bahasa inggris kemarin", "yesterday", &["tomorrow"]);
    mengandung_tidak("bahasa inggris hari ini", "today", &["tomorrow"]);
    mengandung_tidak("terjemahkan kemarin", "yesterday", &["tomorrow"]);
    mengandung_tidak("lusa bahasa Inggrisnya apa?", "the day after tomorrow", &[]);
    mengandung_tidak("what is yesterday in Indonesian?", "kemarin", &["besok"]);
    let j = jawab("kemarin dan besok bahasa Inggrisnya apa?").to_ascii_lowercase();
    assert!(j.contains("yesterday") && j.contains("tomorrow"), "{j}");
    // Cache aturan basi: pertanyaan kemarin yang diarahkan
    // ke jawaban besok tidak dipakai.
    let belajar = BelajarView {
        aturan: vec![(
            "kemarin bahasa inggrisnya apa".to_string(),
            "besok bahasa inggrisnya apa".to_string(),
        )],
        contoh: vec![ContohDistilasi {
            kunci: "besok bahasa inggrisnya apa".to_string(),
            langkah: vec!["buka chrome".to_string()],
            nama_skill: "besok bahasa inggrisnya apa".to_string(),
            app_asal: None,
            angka_asal: None,
        }],
        ..BelajarView::default()
    };
    let t = tafsir("kemarin bahasa Inggrisnya apa?", &apps(), &belajar).expect("tafsiran");
    assert!(t.langkah.is_empty(), "bukan langkah cache: {t:?}");
    let j = t.jawaban.unwrap_or_default().to_ascii_lowercase();
    assert!(j.contains("yesterday") && !j.contains("tomorrow"), "{j}");
    // Contoh distilasi beda tanggal relatif tidak dipakai
    // untuk pertanyaan lain yang mirip.
    let belajar = BelajarView {
        contoh: vec![ContohDistilasi {
            kunci: "jadwal besok apa".to_string(),
            langkah: vec!["buka chrome".to_string()],
            nama_skill: "jadwal besok apa".to_string(),
            app_asal: None,
            angka_asal: None,
        }],
        ..BelajarView::default()
    };
    if let Some(t) = tafsir("jadwal kemarin apa?", &apps(), &belajar) {
        assert_ne!(
            t.langkah,
            vec!["buka chrome".to_string()],
            "contoh besok tidak boleh jalan untuk kemarin: {t:?}"
        );
    }
}

#[test]
fn tanggal_merah_pertanyaan_aman_bukan_rencana_berisiko() {
    // Cacat panel: tanggal merah Januari 2027 dibatalkan
    // sebagai rencana >2 langkah berisiko. Kalender libur
    // lokal tidak lengkap, jadi pertanyaan ini tidak lagi
    // dijawab final lokal sebagian (None = naik/eskalasi
    // ke guru), dan tidak pernah jadi rencana langkah.
    for soal in [
        "tanggal merah Januari 2027 kapan saja?",
        "apa saja tanggal merah bulan Januari 2027?",
        "hari libur Januari 2027 apa saja?",
        "libur nasional Januari 2027 kapan?",
        "tanggal merah bulan Januari 2027",
    ] {
        assert!(
            tafsir(soal, &apps(), &BelajarView::default()).is_none(),
            "tanggal merah Januari 2027 harus eskalasi, bukan final lokal: {soal}"
        );
    }
    // Contoh distilasi berisi rencana berisiko panjang untuk
    // pertanyaan aman yang sama tidak boleh jalan.
    let belajar = BelajarView {
        contoh: vec![ContohDistilasi {
            kunci: "cuaca besok bagaimana".to_string(),
            langkah: vec![
                "buka chrome".to_string(),
                "hapus berkas catatan.txt".to_string(),
                "matikan laptop".to_string(),
            ],
            nama_skill: "cuaca besok bagaimana".to_string(),
            app_asal: None,
            angka_asal: None,
        }],
        ..BelajarView::default()
    };
    if let Some(t) = tafsir("cuaca besok bagaimana?", &apps(), &belajar) {
        assert!(
            t.langkah.len() <= 2,
            "pertanyaan aman bukan rencana berisiko panjang: {t:?}"
        );
        assert!(
            !t.langkah
                .iter()
                .any(|l| l.contains("hapus") || l.contains("matikan")),
            "langkah berisiko contoh tidak jalan: {t:?}"
        );
    }
    // Rencana liburan tetap rencana, bukan kalender libur.
    let j = jawab("Tolong buat rencana liburan hemat tiga hari, langkahnya apa saja?");
    assert!(j.contains("1."), "rencana liburan bernomor: {j}");
}

fn mengandung_semua(teks: &str, kelompok: &[&[&str]]) {
    let j = jawab(teks).to_ascii_lowercase();
    for g in kelompok {
        assert!(
            g.iter().any(|h| j.contains(h)),
            "{teks} -> {j} (harap salah satu {g:?})"
        );
    }
}

#[test]
fn rencana_topik_spesifik_bukan_generik_kosong() {
    // Topik baru wajib langkah relevan topiknya, bukan
    // templat generik yang hanya mengulang nama topik.
    mengandung_semua(
        "Susun rencana langkah demi langkah untuk belajar berenang bagi pemula dewasa.",
        &[
            &["kolam", "air"],
            &["napas", "pernapasan"],
            &["pelatih", "instruktur", "teman"],
        ],
    );
    mengandung_semua(
        "Tolong buat rencana mengadopsi dan merawat anjing dari penampungan, langkahnya apa saja?",
        &[
            &["penampungan", "shelter"],
            &["vaksin", "dokter hewan"],
            &["makanan", "pakan"],
        ],
    );
    mengandung_semua(
        "Buatkan urutan langkah yang masuk akal untuk membuka usaha laundry kiloan.",
        &[
            &["modal", "anggaran"],
            &["mesin cuci", "mesin"],
            &["lokasi", "tempat"],
        ],
    );
    mengandung_semua(
        "Susun rencana langkah demi langkah untuk persiapan lomba catur tingkat sekolah.",
        &[
            &["latihan", "berlatih"],
            &["pembukaan", "opening"],
            &["strategi", "taktik"],
        ],
    );
    mengandung_semua(
        "Tolong buat rencana membuat kompos dari sampah dapur di rumah, langkahnya apa saja?",
        &[
            &["sampah organik", "sisa makanan", "sisa dapur"],
            &["wadah", "ember", "tong"],
            &["aduk", "bolak-balik", "dibalik"],
        ],
    );
    mengandung_semua(
        "Susun rencana langkah demi langkah untuk menyervis sepeda yang lama tidak dipakai.",
        &[&["ban"], &["rantai"], &["rem"]],
    );
    mengandung_semua(
        "Susun rencana langkah demi langkah untuk menanam sayur hidroponik di teras.",
        &[
            &["nutrisi", "ab mix"],
            &["netpot", "media tanam", "rockwool"],
            &["cahaya", "matahari", "sinar"],
        ],
    );
    mengandung_semua(
        "Tolong buat rencana mengurangi sampah plastik rumah tangga selama sebulan, langkahnya apa saja?",
        &[
            &["tas belanja", "kantong kain", "tas kain"],
            &["botol minum", "tumbler"],
            &["pilah", "pisahkan", "daur ulang"],
        ],
    );
    mengandung_semua(
        "Buatkan urutan langkah yang masuk akal untuk menyiapkan lomba lari 5 km pertama.",
        &[
            &["latihan", "berlatih"],
            &["sepatu"],
            &["istirahat", "tidur", "pemulihan"],
        ],
    );
    mengandung_semua(
        "Susun rencana langkah demi langkah untuk belajar coding dari nol.",
        &[
            &["bahasa pemrograman", "python"],
            &["proyek"],
            &["error", "git"],
        ],
    );
    mengandung_semua(
        "Susun rencana langkah demi langkah untuk berkebun sayur di pekarangan.",
        &[&["tanah", "kompos"], &["bibit"], &["siram"]],
    );
    mengandung_semua(
        "Buatkan urutan langkah yang masuk akal untuk memulai bisnis online.",
        &[
            &["modal", "anggaran"],
            &["marketplace", "media sosial"],
            &["promosi"],
        ],
    );
    mengandung_semua(
        "Buatkan urutan langkah yang masuk akal untuk belajar piano dari nol di rumah.",
        &[
            &["tangga nada", "not", "nada"],
            &["latihan", "berlatih"],
            &["jadwal", "rutin"],
        ],
    );
    // Topik tak dikenal: tetap menyebut topik dan berisi
    // riset, alat, jadwal, dan evaluasi yang konkret.
    let j = jawab("Buatkan rencana belajar sulap kartu untuk pemula").to_ascii_lowercase();
    for harap in ["sulap", "riset", "alat", "jadwal", "evaluasi"] {
        assert!(j.contains(harap), "generik {harap}: {j}");
    }
}

#[test]
fn bahasa_umum_sinonim_antonim_luas() {
    mengandung(
        "Apa sinonim kata 'hemat'?",
        &["irit", "cermat", "tidak boros"],
    );
    mengandung("Apa sinonim kata 'sopan'?", &["santun", "ramah", "beradab"]);
    mengandung("Apa antonim kata 'membuka'?", &["menutup"]);
    mengandung("Apa antonim kata 'menutup'?", &["membuka"]);
    mengandung("Apa antonim kata 'hemat'?", &["boros"]);
    mengandung("Apa antonim kata 'sopan'?", &["kasar"]);
    mengandung("Apa sinonim kata 'tekun'?", &["rajin", "giat"]);
    mengandung("Apa sinonim kata 'santun'?", &["sopan"]);
    mengandung("Apa antonim kata 'membeli'?", &["menjual"]);
    mengandung("Apa antonim kata 'memberi'?", &["menerima"]);
}
