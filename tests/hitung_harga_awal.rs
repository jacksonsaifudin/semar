//! Harga sebelum diskon: jumlah bayar sesudah potongan
//! diketahui, harga awalnya yang dicari. Tingkat bertingkat
//! dibalik secara multiplikatif, potongan nominal ditambah
//! kembali, dan cashback serta pajak bukan tingkat diskon.
//! Bentuk maju lama wajib tetap sama.

use semar::hitung::jawab_hitung;

fn nilai(teks: &str) -> Option<f64> {
    jawab_hitung(teks).map(|h| h.nilai)
}

fn dekat(teks: &str, harap: f64) {
    let dapat = nilai(teks);
    assert!(
        dapat.is_some_and(|v| (v - harap).abs() < 1e-4),
        "{teks:?} harus {harap}, dapat {dapat:?}"
    );
}

fn jawaban(teks: &str) -> String {
    jawab_hitung(teks)
        .unwrap_or_else(|| panic!("{teks:?} harus terjawab"))
        .jawaban
}

#[test]
fn mundur_tunggal_dan_bertingkat() {
    dekat(
        "di kasir aku bayar 135 ribu sesudah diskon 10 persen, harga semula berapa",
        150_000.0,
    );
    dekat(
        "harga coretnya berapa ya kalau yang dibayar 340 ribu karena diskon 15 persen",
        400_000.0,
    );
    // Bertingkat dibalik multiplikatif: 360 ribu adalah sisa
    // sesudah 20 persen lalu 10 persen dari 500 ribu.
    dekat(
        "bayarnya 360 ribu setelah potongan 20 persen lalu 10 persen lagi, harga aslinya berapa",
        500_000.0,
    );
    dekat(
        "aku membayar 437500 sesudah diskon 12,5% harga normal berapa",
        500_000.0,
    );
    // Persen dan jumlah bayar sama-sama dieja kata.
    dekat(
        "setelah diskon tiga puluh persen bayar tujuh ratus ribu, berapa harga awalnya",
        1_000_000.0,
    );
    dekat(
        "bayar 729 ribu sesudah diskon 10 persen plus 10 persen plus 10 persen harga sebelum potongan berapa",
        1_000_000.0,
    );
    dekat(
        "harga sesudah potongan 40 persen jadi 270 ribu, harga awalnya berapa",
        450_000.0,
    );
    dekat(
        "sebelum diskon berapa harganya kalau bayar 255 ribu sesudah diskon 15 persen",
        300_000.0,
    );
    dekat(
        "bayar 1,7 juta sesudah diskon 15 persen harga awalnya berapa",
        2_000_000.0,
    );
    // Bentuk lisan setengah juga bisa dibalik.
    dekat(
        "bayar 125 ribu sesudah diskon setengah harga awalnya berapa",
        250_000.0,
    );
    // Jumlah bayar sesudah diskon saja sudah penanda mundur.
    dekat("aku bayar 160 ribu setelah diskon 20 persen", 200_000.0);
    // Jawaban menyebut jumlah bayar, tingkat, dan harga
    // awalnya supaya tafsirnya bisa diperiksa.
    let teks = jawaban("di kasir aku bayar 135 ribu sesudah diskon 10 persen, harga semula berapa");
    assert!(teks.contains("135.000"), "{teks}");
    assert!(teks.contains("10 persen"), "{teks}");
    assert!(teks.contains("150.000"), "{teks}");
    assert!(teks.ends_with(", Bos."), "{teks}");
    let teks = jawaban(
        "bayarnya 360 ribu setelah potongan 20 persen lalu 10 persen lagi, harga aslinya berapa",
    );
    assert!(teks.contains("20 persen lalu 10 persen"), "{teks}");
    assert!(teks.contains("efektifnya 28 persen"), "{teks}");
}

#[test]
fn mundur_potongan_nominal() {
    dekat(
        "aku dapat potongan harga sebesar 35 ribu dan bayar 165 ribu, harga semulanya berapa",
        200_000.0,
    );
    dekat(
        "diskon 25 ribu, bayarnya 175 ribu, harga coret berapa",
        200_000.0,
    );
    dekat(
        "bayar 90 ribu, potongannya 10 ribu, harga aslinya berapa",
        100_000.0,
    );
    // Potongan nominal di samping tingkat persen dihitung
    // sesudah diskon persennya dan urutannya dinyatakan.
    let teks =
        "bayar 190 ribu setelah diskon 20 persen dan potongan nominal 10 ribu harga awalnya berapa";
    dekat(teks, 250_000.0);
    let jawab = jawaban(teks);
    assert!(jawab.contains("potongan nominal 10.000"), "{jawab}");
    assert!(
        jawab.contains("dihitung sesudah diskon persennya"),
        "{jawab}"
    );
}

#[test]
fn cashback_dan_pajak_bukan_tingkat_mundur() {
    let teks =
        "bayar 240 ribu setelah diskon 20 persen plus cashback 10 persen harga awalnya berapa";
    dekat(teks, 300_000.0);
    let jawab = jawaban(teks);
    assert!(jawab.contains("Cashback 10 persen"), "{jawab}");
    assert!(jawab.contains("terpisah"), "{jawab}");
    assert!(jawab.contains("kembali 24.000"), "{jawab}");

    let teks =
        "bayar 180 ribu sesudah diskon 10 persen, belum termasuk pajak 11 persen, harga normalnya berapa";
    dekat(teks, 200_000.0);
    let jawab = jawaban(teks);
    assert!(jawab.contains("pajak/PPN 11 persen"), "{jawab}");
    assert!(jawab.contains("tidak dihitung"), "{jawab}");
}

#[test]
fn hingga_adalah_skenario_maksimum_mundur() {
    let teks = "bayar 450 ribu setelah diskon hingga 25 persen harga awalnya berapa";
    dekat(teks, 600_000.0);
    let jawab = jawaban(teks);
    assert!(jawab.contains("hingga"), "{jawab}");
    assert!(jawab.contains("maksimum"), "{jawab}");
    assert!(jawab.contains("belum pasti"), "{jawab}");
}

#[test]
fn bayar_nol_potongan_penuh_tidak_menentukan_harga_awal() {
    let teks = "bayarnya nol sesudah diskon 100 persen, harga aslinya berapa";
    dekat(teks, 0.0);
    let jawab = jawaban(teks);
    assert!(jawab.contains("tidak bisa ditentukan"), "{jawab}");
    assert!(jawab.contains("berapa pun"), "{jawab}");
    assert!(jawab.contains("gratis"), "{jawab}");
    assert!(!jawab.contains("harga awalnya 0"), "{jawab}");

    // Kelebihan di atas harga penuh disebut, hasilnya tidak
    // negatif dan tidak ditolak.
    let teks = "bayar 0 setelah diskon 130 persen harga coretnya berapa";
    let dapat = nilai(teks).expect("harus dijawab");
    assert!(dapat >= 0.0, "{dapat}");
    let jawab = jawaban(teks);
    assert!(jawab.contains("tidak bisa ditentukan"), "{jawab}");
    assert!(jawab.contains("kelebihan 30 persen"), "{jawab}");

    dekat(
        "bayar gratis sesudah diskon 100 persen harga awalnya berapa",
        0.0,
    );

    // Bayar di atas nol tidak cocok dengan potongan penuh.
    let jawab = jawaban("bayar 50 ribu setelah diskon 100 persen harga awalnya berapa");
    assert!(jawab.contains("tidak cocok"), "{jawab}");
    assert!(jawab.contains("seharusnya 0"), "{jawab}");
}

#[test]
fn bentuk_maju_tidak_berubah() {
    dekat("harga 300 ribu diskon 20 persen bayar berapa", 240_000.0);
    dekat(
        "harga 400 ribu diskon 25 persen ditambah 20 persen bayar berapa",
        240_000.0,
    );
    // Harga awal yang disebut sebagai data adalah bentuk
    // maju, bukan pertanyaan mundur.
    dekat(
        "harga awal 300 ribu diskon 20 persen bayar berapa",
        240_000.0,
    );
    dekat(
        "harga sebelum diskon 300 ribu, diskon 20 persen, bayar berapa",
        240_000.0,
    );
    dekat(
        "setelah diskon 20 persen bayar berapa dari harga 300 ribu",
        240_000.0,
    );
    dekat(
        "harga awal 250 ribu bayar 200 ribu setelah diskon 20 persen",
        200_000.0,
    );
    // Tambahan pajak bukan potongan, jadi tidak dibalik
    // sebagai diskon.
    let dapat = nilai("harga 300 ribu ditambah 10 persen pajak jadi berapa");
    assert!(
        dapat.is_none() || (dapat.unwrap() - 330_000.0).abs() < 1e-4,
        "pajak tidak boleh jadi diskon mundur, dapat {dapat:?}"
    );
}
