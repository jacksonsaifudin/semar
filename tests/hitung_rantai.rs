//! Rantai tambah/kurang kuantitas bersatuan sekelompok pada
//! penafsir hitung Bahasa Indonesia: tiga suku atau lebih
//! dihitung kiri ke kanan, hasil dalam satuan sesudah
//! "berapa" bila disebut, selain itu satuan suku pertama.
//! Kelompok beda di suku mana pun, satuan hasil beda
//! kelompok, dan operator kali/bagi antar suku bersatuan
//! tidak dijawab sama sekali. Satuan multi-kata (kecepatan,
//! luas, kubik) di tengah rantai tidak terpotong, kuantitas
//! yang mengandung kata tambah/kurang sendiri tetap utuh,
//! dan "sekon" berlaku sebagai sinonim detik termasuk pada
//! satuan kecepatan. Bentuk dua suku dan konversi lama
//! tetap utuh.

use semar::hitung::jawab_hitung;

fn nilai(teks: &str) -> Option<f64> {
    jawab_hitung(teks).map(|h| h.nilai)
}

fn dekat(teks: &str, harap: f64) {
    let dapat = nilai(teks);
    let toleransi = 1e-9 * harap.abs().max(1.0);
    assert!(
        dapat.is_some_and(|v| (v - harap).abs() < toleransi),
        "{teks:?} harus {harap}, dapat {dapat:?}"
    );
}

#[test]
fn rantai_tiga_dan_empat_suku() {
    dekat(
        "tiga jam ditambah empat puluh lima menit dikurangi sembilan ratus detik berapa menit",
        210.0,
    );
    dekat(
        "satu hari dikurangi dua belas jam ditambah tiga puluh menit berapa jam",
        12.5,
    );
    dekat(
        "dua kilogram ditambah tiga ons dikurangi dua ratus gram ditambah satu pon berapa gram",
        2_553.592,
    );
    // Tanpa satuan hasil: satuan suku pertama (liter).
    dekat(
        "lima liter dikurangi satu liter ditambah lima ratus mililiter berapa",
        4.5,
    );
    // Hasil negatif sah.
    dekat(
        "tiga puluh menit dikurangi satu jam ditambah lima belas menit berapa menit",
        -15.0,
    );
    dekat(
        "satu gb ditambah lima ratus mb dikurangi dua ratus lima puluh enam mb berapa mb",
        1_268.0,
    );
}

#[test]
fn rantai_delapan_suku_dan_batasnya() {
    dekat(
        "10 menit ditambah 20 menit ditambah 30 menit dikurangi 5 menit \
         ditambah 15 menit dikurangi 10 menit ditambah 40 menit ditambah 20 menit berapa menit",
        120.0,
    );
    // Sembilan suku melewati batas rantai: tidak dijawab,
    // dan tidak boleh bocor jadi konversi.
    let sembilan = format!("{} berapa menit", ["1 menit"; 9].join(" ditambah "));
    assert_eq!(nilai(&sembilan), None);
}

#[test]
fn rantai_pecahan_campuran_dan_kuantitas_beroperator() {
    dekat(
        "setengah jam ditambah tiga perempat jam ditambah lima belas menit berapa menit",
        90.0,
    );
    dekat(
        "satu tiga perempat hektar dikurangi dua ribu lima ratus meter persegi \
         ditambah satu are berapa hektar",
        1.51,
    );
    // Kuantitas suku pertama mengandung kata tambah sendiri.
    dekat(
        "dua tambah dua jam ditambah tiga puluh menit dikurangi satu jam berapa menit",
        210.0,
    );
    // Kuantitas suku tengah juga boleh mengandung operator.
    dekat("satu jam ditambah dua tambah satu jam berapa menit", 240.0);
}

#[test]
fn rantai_satuan_multi_kata_di_tengah() {
    // Kecepatan multi-kata di awal dan tengah rantai.
    dekat(
        "36 kilometer per jam ditambah 18 kilometer per jam \
         dikurangi 5 meter per detik berapa meter per detik",
        10.0,
    );
    dekat(
        "20 meter per detik dikurangi 36 kilometer per jam ditambah 18 knot \
         berapa meter per detik",
        19.26,
    );
    // Luas dua kata di tengah rantai.
    dekat(
        "dua hektar ditambah lima puluh are dikurangi tiga ribu meter persegi berapa hektar",
        2.2,
    );
    dekat(
        "seratus meter persegi ditambah dua are dikurangi lima puluh meter persegi \
         berapa meter persegi",
        250.0,
    );
    // Volume kubik dua kata di awal dan tengah rantai.
    dekat(
        "dua meter kubik ditambah lima ratus liter \
         dikurangi seribu sentimeter kubik berapa liter",
        2_499.0,
    );
    dekat(
        "satu meter kubik dikurangi dua ratus lima puluh liter \
         ditambah lima ratus mililiter berapa liter",
        750.5,
    );
}

#[test]
fn sekon_konversi_rantai_dan_kecepatan() {
    dekat("tiga menit berapa sekon", 180.0);
    dekat("seratus delapan puluh sekon berapa menit", 3.0);
    dekat("sembilan puluh sekon berapa detik", 90.0);
    dekat("dua jam berapa sekon", 7_200.0);
    dekat(
        "satu menit ditambah empat puluh lima sekon dikurangi lima belas detik berapa sekon",
        90.0,
    );
    // Tanpa satuan hasil: satuan suku pertama (sekon).
    dekat("45 sekon ditambah 1 menit ditambah 15 sekon berapa", 120.0);
    dekat("36 kilometer per jam berapa meter per sekon", 10.0);
    dekat("15 meter per sekon berapa kilometer per jam", 54.0);
    dekat("15 m per sekon berapa meter per detik", 15.0);
    dekat(
        "10 meter per sekon ditambah 36 kilometer per jam dikurangi 5 m per sekon \
         berapa meter per sekon",
        15.0,
    );
}

#[test]
fn jawaban_menggemakan_sekon_dan_format_rantai() {
    let hasil = jawab_hitung("tiga menit berapa sekon").unwrap();
    assert!(hasil.jawaban.contains("180 sekon"), "{}", hasil.jawaban);
    let hasil = jawab_hitung(
        "satu menit ditambah empat puluh lima sekon dikurangi lima belas detik berapa sekon",
    )
    .unwrap();
    assert!(
        hasil.jawaban.contains("= 90 sekon, Bos."),
        "{}",
        hasil.jawaban
    );
    let hasil = jawab_hitung("36 kilometer per jam berapa meter per sekon").unwrap();
    assert!(
        hasil.jawaban.contains("10 meter per sekon"),
        "{}",
        hasil.jawaban
    );
    // Format rantai sejajar bentuk dua suku, operator
    // dinormalkan jadi ditambah/dikurangi.
    let hasil = jawab_hitung("2 jam ditambah 15 menit dikurangi 30 detik berapa menit").unwrap();
    assert_eq!(
        hasil.jawaban,
        "2 jam ditambah 15 menit dikurangi 30 detik = 134,5 menit, Bos."
    );
    let hasil = jawab_hitung("2 jam plus 30 menit minus 10 menit berapa menit").unwrap();
    assert_eq!(
        hasil.jawaban,
        "2 jam ditambah 30 menit dikurangi 10 menit = 140 menit, Bos."
    );
}

#[test]
fn kelompok_beda_di_tengah_dan_satuan_hasil_tetap_none() {
    assert_eq!(
        nilai("dua jam ditambah tiga kilogram ditambah empat jam berapa menit"),
        None
    );
    assert_eq!(
        nilai("lima meter ditambah dua liter dikurangi satu meter berapa meter"),
        None
    );
    assert_eq!(
        nilai("dua hari ditambah enam jam dikurangi tiga puluh menit berapa liter"),
        None
    );
    assert_eq!(
        nilai(
            "36 kilometer per jam ditambah 3 jam ditambah 5 meter per detik berapa meter per detik"
        ),
        None
    );
}

#[test]
fn kali_bagi_antar_suku_bersatuan_tetap_none() {
    assert_eq!(nilai("dua jam kali tiga puluh menit berapa menit"), None);
    assert_eq!(
        nilai("satu jam ditambah tiga puluh menit kali dua menit berapa menit"),
        None
    );
    assert_eq!(
        nilai("sepuluh kilometer dibagi dua jam berapa kilometer per jam"),
        None
    );
    assert_eq!(nilai("tiga liter dikali dua liter berapa liter"), None);
    // Kali/bagi kuantitas polos sesudah suku bersatuan juga
    // tidak boleh bocor jadi konversi.
    assert_eq!(nilai("dua jam kali tiga berapa menit"), None);
    assert_eq!(nilai("sembilan puluh menit dibagi tiga berapa menit"), None);
}

#[test]
fn bentuk_dua_suku_dan_konversi_lama_tetap_utuh() {
    dekat("dua jam ditambah tiga puluh menit berapa menit", 150.0);
    let hasil = jawab_hitung("dua jam ditambah tiga puluh menit berapa menit").unwrap();
    assert_eq!(hasil.jawaban, "2 jam ditambah 30 menit = 150 menit, Bos.");
    dekat("dua jam berapa menit", 120.0);
    dekat("tiga perempat jam berapa menit", 45.0);
    dekat("lima kubik berapa", 125.0);
    dekat("36 kilometer per jam berapa meter per detik", 10.0);
    assert_eq!(nilai("dua meter ditambah tiga kilogram berapa"), None);
    assert_eq!(nilai("bentuk persegi berapa"), None);
}

#[test]
fn rantai_gagal_tidak_bocor_jadi_konversi() {
    // Suku tengah yang tidak terurai utuh tidak boleh
    // diabaikan konversi satuan pertama ke terakhir.
    assert_eq!(
        nilai("dua jam ditambah kurang lebih tiga puluh menit berapa menit"),
        None
    );
    assert_eq!(nilai("2 jam kali ini ditambah 30 menit berapa menit"), None);
    assert_eq!(nilai("2 jam ditambah 30 berapa menit"), None);
    // Operator sebelum satuan pertama bukan rantai, dan garis
    // miring satuan kecepatan bukan operator bagi.
    dekat("tambah dua jam berapa menit", 120.0);
    dekat("dua tambah dua jam berapa menit", 240.0);
    dekat("60 km/jam berapa m/detik", 60.0 * 5.0 / 18.0);
}
