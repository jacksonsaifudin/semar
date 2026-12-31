//! Teori bilangan dasar Bahasa Indonesia pada penafsir
//! hitung: FPB/KPK, faktorial, cek bilangan prima,
//! faktorisasi prima, dan penyederhanaan pecahan. Angka boleh
//! digit maupun dieja; perintah, parameter kurang, nol/
//! negatif yang tidak sah, dan bilangan di luar cakupan tidak
//! dijawab separuh, dan penalaran lain tetap utuh.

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

fn jawaban(teks: &str) -> String {
    jawab_hitung(teks)
        .unwrap_or_else(|| panic!("{teks:?} harus dijawab"))
        .jawaban
}

fn tidak_dijawab(teks: &str) {
    assert_eq!(nilai(teks), None, "{teks:?} tidak boleh dijawab");
}

#[test]
fn fpb_dan_kpk_digit_dan_dieja() {
    dekat("fpb dari 12 dan 18", 6.0);
    dekat("berapa fpb 12, 18, dan 24", 6.0);
    dekat("hitung kpk dari 4 dan 6", 12.0);
    dekat("kpk dari 6, 8, 9, dan 12", 72.0);
    dekat("fpb dari dua belas dan delapan belas", 6.0);
    dekat("kpk dari empat dan enam", 12.0);
    dekat("fpb dua puluh empat, tiga puluh enam", 12.0);
    dekat("12 dan 18 fpbnya berapa", 6.0);
    dekat("fpb(12, 18)", 6.0);
    dekat("kpk (4, 6)", 12.0);
    dekat("fpb dari 1.200 dan 1.800", 600.0);
    dekat("fpb dari 7 dan 13", 1.0);
    dekat("kpk dari 7 dan 13", 91.0);
    // Frasa penuhnya sama sahnya dengan singkatannya.
    dekat("faktor persekutuan terbesar dari 12 dan 18", 6.0);
    dekat("berapa kelipatan persekutuan terkecil 4 dan 6", 12.0);
    dekat(
        "tentukan faktor persekutuan terbesar dua belas dan delapan belas",
        6.0,
    );
    let hasil = jawaban("fpb dari 12 dan 18");
    assert!(hasil.contains("FPB dari 12 dan 18 adalah 6"), "{hasil}");
    assert!(hasil.ends_with(", Bos."), "{hasil}");
    // Format angka Indonesia: pemisah ribuan titik.
    let hasil = jawaban("kpk dari 999 dan 1000");
    assert!(hasil.contains("999.000"), "{hasil}");
}

#[test]
fn faktorial_digit_dan_dieja() {
    dekat("faktorial 0", 1.0);
    dekat("faktorial dari 1", 1.0);
    dekat("berapa faktorial 5", 120.0);
    dekat("faktorial lima", 120.0);
    dekat("lima faktorial berapa", 120.0);
    dekat("faktorial dua puluh", 2_432_902_008_176_640_000.0);
    dekat("5!", 120.0);
    dekat("berapa 0!", 1.0);
    dekat("hitung lima!", 120.0);
    let hasil = jawaban("faktorial 20");
    assert!(hasil.contains("2.432.902.008.176.640.000"), "{hasil}");
    assert!(hasil.ends_with(", Bos."), "{hasil}");
    // Seruan biasa bukan faktorial: ekspresi tetap dijawab.
    dekat("berapa 5 tambah 3!", 8.0);
}

#[test]
fn cek_bilangan_prima() {
    // Nilai 1 untuk prima, 0 untuk bukan; kalimatnya yang
    // menyebut bilangannya.
    dekat("apakah 97 bilangan prima", 1.0);
    dekat("apakah 91 bilangan prima", 0.0);
    dekat("97 prima atau bukan", 1.0);
    dekat("cek bilangan prima 91", 0.0);
    dekat("apakah sembilan puluh tujuh bilangan prima", 1.0);
    dekat("apakah 2 bilangan prima", 1.0);
    dekat("apakah 3 bilangan prima", 1.0);
    dekat("apakah 4 bilangan prima", 0.0);
    // Nol dan satu bukan prima, dijawab beserta alasannya.
    dekat("apakah 1 bilangan prima", 0.0);
    dekat("apakah 0 bilangan prima", 0.0);
    dekat("apakah nol bilangan prima", 0.0);
    // Bilangan besar yang masih wajar diuji bagi sampai akar.
    dekat("apakah 999999999989 bilangan prima", 1.0);
    dekat("apakah 999999999990 bilangan prima", 0.0);
    let hasil = jawaban("apakah 97 bilangan prima");
    assert!(hasil.contains("Ya, 97 adalah bilangan prima"), "{hasil}");
    assert!(hasil.ends_with(", Bos."), "{hasil}");
    let hasil = jawaban("apakah 91 bilangan prima");
    assert!(hasil.contains("Bukan, 91 bukan bilangan prima"), "{hasil}");
    assert!(hasil.contains("habis dibagi 7"), "{hasil}");
    let hasil = jawaban("apakah 1 bilangan prima");
    assert!(hasil.contains("lebih besar dari 1"), "{hasil}");
}

#[test]
fn faktorisasi_prima_bentuk_pangkat() {
    // Nilai yang dilaporkan bilangan itu sendiri.
    dekat("faktorisasi prima dari 60", 60.0);
    dekat("faktorisasi prima 360", 360.0);
    dekat("faktorisasi prima dari enam puluh", 60.0);
    dekat("faktor prima dari 60", 60.0);
    dekat("faktorisasi prima dari 97", 97.0);
    dekat("faktorisasi prima dari 2", 2.0);
    dekat("faktorisasi prima dari 1", 1.0);
    let hasil = jawaban("faktorisasi prima dari 60");
    assert!(hasil.contains("2^2 × 3 × 5"), "{hasil}");
    assert!(hasil.ends_with(", Bos."), "{hasil}");
    let hasil = jawaban("faktorisasi prima dari 360");
    assert!(hasil.contains("2^3 × 3^2 × 5"), "{hasil}");
    let hasil = jawaban("faktorisasi prima dari 97");
    assert!(hasil.contains("adalah 97"), "{hasil}");
    let hasil = jawaban("faktorisasi prima dari 1");
    assert!(
        hasil.contains("tidak mempunyai faktorisasi prima"),
        "{hasil}"
    );
}

#[test]
fn sederhanakan_pecahan() {
    dekat("sederhanakan pecahan 18/24", 0.75);
    dekat("45 per 60 disederhanakan", 0.75);
    dekat("sederhanakan 18 per 24", 0.75);
    dekat(
        "sederhanakan pecahan delapan belas per dua puluh empat",
        0.75,
    );
    dekat("bentuk paling sederhana dari pecahan 18/24", 0.75);
    dekat("pecahan paling sederhana dari 45 per 60", 0.75);
    dekat("sederhanakan pecahan 100/250", 0.4);
    dekat("sederhanakan pecahan 0/5", 0.0);
    let hasil = jawaban("sederhanakan pecahan 18/24");
    assert!(
        hasil.contains("18/24 disederhanakan menjadi 3/4"),
        "{hasil}"
    );
    assert!(hasil.ends_with(", Bos."), "{hasil}");
    // Sudah paling sederhana: dinyatakan jujur, tetap dijawab.
    dekat("sederhanakan pecahan 3/4", 0.75);
    let hasil = jawaban("sederhanakan pecahan 3/4");
    assert!(hasil.contains("sudah paling sederhana"), "{hasil}");
    assert!(hasil.contains("tetap 3/4"), "{hasil}");
}

#[test]
fn parameter_kurang_nol_negatif_dan_di_luar_cakupan() {
    // Parameter kurang atau menggantung.
    tidak_dijawab("fpb dari 12");
    tidak_dijawab("fpb dari 12 dan");
    tidak_dijawab("kpk dari");
    tidak_dijawab("faktor persekutuan terbesar dari 12");
    tidak_dijawab("faktorial");
    tidak_dijawab("faktorial dari");
    tidak_dijawab("apakah bilangan prima");
    tidak_dijawab("faktorisasi prima dari");
    tidak_dijawab("sederhanakan pecahan 18");
    tidak_dijawab("sederhanakan pecahan");
    // Lebih dari empat bilangan di luar cakupan FPB/KPK.
    tidak_dijawab("fpb dari 12, 18, 24, 30, dan 36");
    // Nol dan negatif di tempat yang tidak sah.
    tidak_dijawab("fpb dari 0 dan 18");
    tidak_dijawab("kpk dari nol dan enam");
    tidak_dijawab("fpb dari minus 12 dan 18");
    tidak_dijawab("kpk dari -4 dan 6");
    tidak_dijawab("faktorial minus 3");
    tidak_dijawab("apakah minus 97 bilangan prima");
    tidak_dijawab("faktorisasi prima dari 0");
    tidak_dijawab("faktorisasi prima dari minus 60");
    tidak_dijawab("sederhanakan pecahan 18/0");
    tidak_dijawab("sederhanakan pecahan minus 18 per 24");
    tidak_dijawab("sederhanakan pecahan 18 per nol");
    // Di luar cakupan yang dinyatakan.
    tidak_dijawab("faktorial 21");
    tidak_dijawab("faktorial dua puluh satu");
    tidak_dijawab("25!");
    tidak_dijawab("apakah 1000000000039 bilangan prima");
    tidak_dijawab("faktorisasi prima dari 1000000000039");
    // Bukan bilangan bulat.
    tidak_dijawab("fpb dari 12,5 dan 18");
    tidak_dijawab("faktorial 2,5");
    tidak_dijawab("apakah 97,5 bilangan prima");
    tidak_dijawab("sederhanakan pecahan 18,5/24");
    // Sisa hitungan sesudah pola tidak dijawab separuh.
    tidak_dijawab("fpb dari 12 dan 18 ditambah 5");
    tidak_dijawab("faktorial 5 ditambah 3");
    tidak_dijawab("5! tambah 3");
    tidak_dijawab("apakah 97 bilangan prima ditambah 3");
    tidak_dijawab("faktorisasi prima dari 60 ditambah 1");
    tidak_dijawab("sederhanakan pecahan 18/24 ditambah 1");
}

#[test]
fn perintah_dan_pertanyaan_lain_tidak_tertelan() {
    tidak_dijawab("buka aplikasi fpb");
    tidak_dijawab("tulis fpb 12 dan 18 di catatan");
    tidak_dijawab("jelaskan apa itu bilangan prima");
    tidak_dijawab("apa itu fpb");
    tidak_dijawab("apa yang dimaksud faktorisasi prima");
    tidak_dijawab("cari faktorisasi prima 60 di google");
    tidak_dijawab("sederhanakan kalimat ini");
    tidak_dijawab("buat file prima.txt");
    tidak_dijawab("jadwalkan pengingat faktorial besok");
}

#[test]
fn penalaran_lain_tetap_utuh() {
    // Statistik, geometri, konversi, diskon/persen, dan
    // ekspresi biasa tidak berubah oleh pola baru ini.
    dekat("berapa rata-rata dari 4, 8, 15, 16, 23, 42", 18.0);
    dekat("median dari 9, 3, 7, 1, 5", 5.0);
    dekat("berapa luas persegi dengan sisi 5 cm", 25.0);
    dekat("2 jam berapa menit", 120.0);
    dekat("15% dari 2.000.000", 300_000.0);
    dekat("tiga tambah empat kali dua", 11.0);
    dekat("akar kuadrat dari 144", 12.0);
    // Tanpa penanda penyederhanaan, pecahan tetap ekspresi.
    dekat("12/24", 0.5);
    dekat("45 per 60", 0.75);
}
