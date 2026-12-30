//! Ringkasan daftar angka Bahasa Indonesia pada penafsir
//! hitung: rata-rata, median, modus, jangkauan/rentang, nilai
//! terbesar/terkecil, dan jumlah/total daftar. Angka boleh
//! digit, dieja kata, desimal koma, dan negatif; kalimat yang
//! bukan pola daftar utuh tidak dijawab separuh.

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
fn rata_rata_daftar_angka() {
    dekat("berapa rata-rata dari 4, 8, 15, 16, 23, 42", 18.0);
    dekat("rata-rata dari tujuh, tujuh, dan tujuh", 7.0);
    // Koma tanpa spasi di antara digit adalah desimal,
    // koma dengan spasi adalah pemisah daftar.
    dekat("berapa rata-rata dari 2,5 dan 3,5 dan 4", 10.0 / 3.0);
    dekat("rata-rata dari 2,5, 3,5, 4", 10.0 / 3.0);
    dekat("rata-rata dari minus sepuluh dan sepuluh", 0.0);
    // Bilangan dieja majemuk dipisah koma: koma adalah batas
    // angkanya, bukan hilang lalu katanya menyatu.
    dekat("rata-rata dari dua puluh lima, tiga puluh lima", 30.0);
    // Desimal koma digit tetap satu angka di daftar yang sama.
    dekat("rata-rata dari 2,5, tiga puluh lima", 18.75);
    dekat("berapa rata-rata nilai 100, 90, 80, 70", 85.0);
    dekat("rata-rata dari 15", 15.0);
    dekat("berapa rata-rata dari -5, 5", 0.0);
    let hasil = jawab_hitung("berapa rata-rata dari 4, 8, 15, 16, 23, 42").unwrap();
    assert!(hasil.jawaban.contains("18"), "{}", hasil.jawaban);
    assert!(hasil.jawaban.contains("Bos"), "{}", hasil.jawaban);
}

#[test]
fn median_daftar_angka() {
    // Ganjil: daftar diurutkan dulu sebelum diambil tengahnya.
    dekat("median dari 9, 3, 7, 1, 5", 5.0);
    // Genap: rata-rata dua angka tengah.
    dekat("median dari 10, 20, 30, 40", 25.0);
    dekat("berapa median dari minus lima, nol, lima, sepuluh", 2.5);
    dekat("median dari 15", 15.0);
    dekat("median dari dua, empat, enam", 4.0);
    dekat(
        "median dari seratus dua puluh, delapan puluh, enam puluh",
        80.0,
    );
    dekat("berapa median dari 10, 20, 30, 40", 25.0);
}

#[test]
fn modus_daftar_angka() {
    dekat("modus dari 2, 3, 3, 5, 7, 3", 3.0);
    dekat("modus dari 6, 6, 6, 6", 6.0);
    dekat("modus dari 15", 15.0);
    dekat(
        "modus dari dua puluh lima, tiga puluh, dua puluh lima",
        25.0,
    );
    // Dua modus: keduanya disebut dalam jawaban.
    let hasil = jawab_hitung("modus dari 1, 1, 2, 2, 3").unwrap();
    assert!(hasil.jawaban.contains('1'), "{}", hasil.jawaban);
    assert!(hasil.jawaban.contains('2'), "{}", hasil.jawaban);
    assert!(hasil.jawaban.contains("Bos"), "{}", hasil.jawaban);
    // Semua angka berbeda: tidak ada modus, dijawab jujur
    // tanpa mengarang angka.
    let hasil = jawab_hitung("modus dari 4, 9, 2, 8").unwrap();
    assert!(hasil.nilai.is_nan(), "{}", hasil.nilai);
    assert!(
        hasil.jawaban.contains("Tidak ada modus"),
        "{}",
        hasil.jawaban
    );
    assert!(hasil.jawaban.contains("Bos"), "{}", hasil.jawaban);
}

#[test]
fn jangkauan_dan_rentang_daftar_angka() {
    dekat("jangkauan dari 12, 45, 7, 30", 38.0);
    dekat("jangkauan dari 5, 5, 5", 0.0);
    dekat("berapa rentang dari 12, 45, 7, 30", 38.0);
    dekat("jangkauan dari 15", 0.0);
    dekat("jangkauan dari minus dua puluh, tiga puluh", 50.0);
    dekat("jangkauan dari minus dua puluh, dan tiga puluh", 50.0);
    dekat("rentang dari seratus dua puluh, delapan puluh", 40.0);
}

#[test]
fn nilai_terbesar_dan_terkecil_daftar_angka() {
    dekat("nilai terbesar dari 3, 99, 41", 99.0);
    dekat("nilai terkecil dari 3, 99, 41", 3.0);
    dekat("berapa nilai paling besar dari 3, 99, 41", 99.0);
    dekat("nilai paling kecil dari 3, 99, 41", 3.0);
    dekat("nilai terbesar dari minus dua, minus sepuluh, nol", 0.0);
    dekat(
        "nilai terbesar dari seratus dua puluh, delapan puluh",
        120.0,
    );
    dekat("nilai terkecil dari seratus dua puluh, delapan puluh", 80.0);
}

#[test]
fn jumlah_dan_total_daftar_angka() {
    dekat("jumlah dari 10, 20, 30, 40", 100.0);
    dekat("berapa total dari 10, 20, 30, 40", 100.0);
    dekat("jumlah dari lima, lima, dan lima", 15.0);
    dekat("jumlah dari seratus dua puluh, delapan puluh", 200.0);
    // Satu angka bukan daftar: tidak dijawab sebagai jumlah.
    assert_eq!(nilai("jumlah dari 10"), None);
}

#[test]
fn bukan_pola_daftar_tidak_ditelan() {
    assert_eq!(nilai("buka chrome sekarang"), None);
    assert_eq!(nilai("berapa rata-rata"), None);
    assert_eq!(nilai("berapa median"), None);
    assert_eq!(nilai("modus"), None);
    // Perintah/pernyataan berisi kata penanda tanpa daftar
    // angka utuh tidak dijawab.
    assert_eq!(nilai("jadwalkan rapat membahas median gaji besok"), None);
    assert_eq!(nilai("jadwalkan rapat, membahas median gaji besok"), None);
    assert_eq!(nilai("catat rata-rata nilai kelas ini"), None);
    // Tanpa koma pemisah, bilangan dieja majemuk yang menyatu
    // ambigu tidak ditebak batasnya.
    assert_eq!(nilai("jangkauan dari minus dua puluh tiga puluh"), None);
    assert_eq!(
        nilai("median dari seratus dua puluh delapan puluh enam puluh"),
        None
    );
    assert_eq!(nilai("rata-rata nilai kelas ini 80, 85, 90"), None);
    // Sisa kata tak dikenal di dalam daftar: tidak dijawab
    // separuh.
    assert_eq!(nilai("median dari 1, 2, pisang, 4"), None);
    assert_eq!(nilai("rata-rata dari 10, 20, 30 besok pagi"), None);
    assert_eq!(nilai("modus dari 1, 2, 2 untuk ujian"), None);
    // "jumlah" dalam konteks harga/diskon bukan daftar angka.
    assert_eq!(nilai("jumlah bayar sesudah diskon berapa"), None);
    assert_eq!(nilai("jumlah harga sesudah diskon 20 persen berapa"), None);
    // Rentang tanggal bukan daftar angka.
    assert_eq!(
        nilai("rentang 30 desember 2026 sampai 2 januari 2027"),
        None
    );
    // Daftar bersatuan tetap milik penalaran waktu/kuantitas.
    dekat("total 2 jam 30 menit berapa menit", 150.0);
}

#[test]
fn daftar_panjang_dibatasi() {
    let daftar: Vec<String> = (0..1001).map(|i| i.to_string()).collect();
    let teks = format!("rata-rata dari {}", daftar.join(", "));
    assert_eq!(nilai(&teks), None);
    let daftar: Vec<String> = (0..1000).map(|i| i.to_string()).collect();
    let teks = format!("modus dari {}", daftar.join(", "));
    let hasil = jawab_hitung(&teks).unwrap();
    assert!(hasil.nilai.is_nan(), "{}", hasil.nilai);
}
