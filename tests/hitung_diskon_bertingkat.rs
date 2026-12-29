//! Diskon bertingkat Bahasa Indonesia: tingkat berikutnya
//! dihitung dari harga yang sudah turun, bukan dijumlahkan.
//! Cashback dan pajak yang ikut disebut bukan potongan harga
//! di kasir, dan diskon tunggal lama wajib tetap sama.

use semar::hitung::jawab_hitung;

fn nilai(teks: &str) -> Option<f64> {
    jawab_hitung(teks).map(|h| h.nilai)
}

fn dekat(teks: &str, harap: f64) {
    let dapat = nilai(teks);
    assert!(
        dapat.is_some_and(|v| (v - harap).abs() < 1e-6),
        "{teks:?} harus {harap}, dapat {dapat:?}"
    );
}

fn jawaban(teks: &str) -> String {
    jawab_hitung(teks)
        .unwrap_or_else(|| panic!("{teks:?} harus terjawab"))
        .jawaban
}

#[test]
fn bertingkat_dihitung_multiplikatif() {
    dekat(
        "harga 200 ribu diskon 50 persen ditambah 20 persen bayar berapa",
        80_000.0,
    );
    dekat("harga sejuta diskon 40% + 15% bayar berapa", 510_000.0);
    dekat(
        "harga 750 ribu diskon 30 persen lalu 10 persen lagi bayar berapa",
        472_500.0,
    );
    dekat(
        "potongan 25 persen kemudian 20 persen dari harga 400 ribu",
        240_000.0,
    );
    // 50% + 50% efektifnya 75%, bukan gratis.
    dekat("harga 500 ribu diskon 50% + 50% bayar berapa", 125_000.0);
    dekat(
        "harga 100 ribu diskon 90 persen ditambah 90 persen bayar berapa",
        1_000.0,
    );
    // Persen dieja kata dan harga kata bilangan.
    dekat(
        "harga dua juta diskon dua puluh persen ditambah sepuluh persen bayar berapa",
        1_440_000.0,
    );
    // Tiga tingkat.
    dekat(
        "harga 300 ribu diskon 10 persen plus 10 persen plus 10 persen bayar berapa",
        218_700.0,
    );
    // Harga koma desimal berskala dan persen koma desimal.
    dekat(
        "harga 1,5 juta diskon 20% ditambah 5% bayar berapa",
        1_140_000.0,
    );
    dekat(
        "harga 80 ribu diskon 12,5 persen ditambah 10 persen bayar berapa",
        63_000.0,
    );
    dekat(
        "harga 60 ribu diskon 33 persen ditambah 10 persen bayar berapa",
        36_180.0,
    );
    // Urutan tingkat tidak mengubah hasil.
    dekat(
        "harga 200 ribu diskon 20 persen ditambah 50 persen bayar berapa",
        80_000.0,
    );
    dekat(
        "harga 250 ribu dapat potongan 20 persen dan tambahan 10 persen di kasir bayar berapa",
        180_000.0,
    );
    dekat("harga 999 ribu diskon 50% + 20% bayar berapa", 399_600.0);
    // Jawaban menyebut tiap tingkat dan total efektifnya,
    // supaya jelas bukan penjumlahan biasa.
    let teks = jawaban("harga 200 ribu diskon 50 persen ditambah 20 persen bayar berapa");
    assert!(teks.contains("50 persen lalu 20 persen"), "{teks}");
    assert!(teks.contains("efektifnya 60 persen"), "{teks}");
    assert!(teks.contains("bukan 70 persen"), "{teks}");
    assert!(teks.contains("80.000"), "{teks}");
}

#[test]
fn cashback_bukan_diskon() {
    let teks = "harga 200 ribu diskon 50 persen plus cashback 20 persen bayar berapa";
    // Bayar di kasir tetap 100 ribu, bukan 80 ribu.
    dekat(teks, 100_000.0);
    let jawab = jawaban(teks);
    assert!(jawab.contains("Cashback 20 persen"), "{jawab}");
    assert!(jawab.contains("kembali 20.000"), "{jawab}");
    assert!(jawab.contains("bukan potongan di kasir"), "{jawab}");
}

#[test]
fn tingkat_penuh_dan_melebihi_penuh_tidak_negatif() {
    dekat(
        "harga 150 ribu diskon 100 persen ditambah 20 persen bayar berapa",
        0.0,
    );
    let teks = jawaban("harga 150 ribu diskon 100 persen ditambah 20 persen bayar berapa");
    assert!(teks.contains("gratis"), "{teks}");

    // Diskon di atas 100 persen dijawab gratis plus penjelasan
    // kelebihannya, tidak ditolak dan tidak negatif.
    dekat("harga 100 ribu diskon 120 persen bayar berapa", 0.0);
    let teks = jawaban("harga 100 ribu diskon 120 persen bayar berapa");
    assert!(teks.contains("melebihi harga penuh"), "{teks}");
    assert!(teks.contains("kelebihan 20 persen"), "{teks}");
}

#[test]
fn tanpa_harga_dijawab_persen_efektif() {
    dekat(
        "diskon 50 persen ditambah 20 persen totalnya berapa persen",
        60.0,
    );
    let teks = jawaban("diskon 50 persen ditambah 20 persen totalnya berapa persen");
    assert!(teks.contains("efektifnya 60 persen"), "{teks}");
}

#[test]
fn persen_pajak_bukan_diskon() {
    // Tanpa kata diskon/potongan, tambahan persen pajak tidak
    // boleh berubah jadi potongan harga.
    let dapat = nilai("harga 200 ribu ditambah 20 persen pajak jadi berapa");
    assert!(
        dapat.is_none() || (dapat.unwrap() - 240_000.0).abs() < 1e-6,
        "pajak tidak boleh jadi diskon 160 ribu, dapat {dapat:?}"
    );
    // Pajak dalam kalimat diskon yang sama juga tidak tertelan
    // sebagai tingkat berikutnya.
    dekat(
        "harga 200 ribu diskon 20 persen ditambah pajak 11 persen bayar berapa",
        160_000.0,
    );
    dekat(
        "harga 200 ribu diskon 20 persen ditambah 11 persen ppn bayar berapa",
        160_000.0,
    );
}

#[test]
fn diskon_tunggal_lama_tetap_sama() {
    dekat("harga 200 ribu diskon 15 persen bayar berapa", 170_000.0);
    dekat(
        "harga sejuta diskon dua puluh persen bayar berapa",
        800_000.0,
    );
    dekat("harga 20 dolar diskon 25 persen bayar berapa", 15.0);
    dekat(
        "potongan 15 persen dari harga 200 ribu bayar berapa",
        170_000.0,
    );
    // Bentuk lisan lama tetap terbaca.
    dekat("harga 200 ribu diskon setengah bayar berapa", 100_000.0);
    dekat("harga 200 ribu diskon penuh bayar berapa", 0.0);
    // Persen tunggal koma desimal dihitung persis.
    dekat("harga 80 ribu diskon 12,5 persen bayar berapa", 70_000.0);
    // Persen lain yang berdiri sendiri tidak jadi tingkat
    // berikutnya.
    dekat(
        "harga 200 ribu diskon 20 persen baterai tinggal 80 persen bayar berapa",
        160_000.0,
    );
}

#[test]
fn kenaikan_bukan_tingkat_diskon() {
    // Persen kenaikan mengubah harga dasar, jadi tidak boleh
    // ditelan sebagai tingkat potongan.
    assert!(nilai("harga 200 ribu naik 50 persen lalu diskon 20 persen bayar berapa").is_none());
}

#[test]
fn hingga_adalah_skenario_maksimum() {
    dekat(
        "harga 200 ribu diskon hingga 50 persen ditambah 20 persen bayar berapa",
        80_000.0,
    );
    let teks = jawaban("harga 200 ribu diskon hingga 50 persen ditambah 20 persen bayar berapa");
    assert!(teks.contains("maksimum"), "{teks}");
}
