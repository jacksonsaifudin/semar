//! Redaksi bebas soal hitung: ekspresi santai, soal cerita,
//! persen uang, pecahan, teori bilangan, statistik daftar,
//! geometri, tanggal dan waktu, konversi, aljabar,
//! perbandingan, dan kecepatan. Perintah aplikasi, volume
//! suara tanpa bangun, dan soal tak lengkap tidak ditelan.

use semar::hitung::{jawab_hitung, tampak_hitung};

fn dekat(teks: &str, harap: f64) {
    let dapat = jawab_hitung(teks).map(|h| h.nilai);
    assert!(
        dapat.is_some_and(|v| (v - harap).abs() < 1e-6 * harap.abs().max(1.0)),
        "{teks:?} harus {harap}, dapat {dapat:?}"
    );
}

fn jawaban(teks: &str) -> String {
    jawab_hitung(teks)
        .unwrap_or_else(|| panic!("{teks:?} harus terjawab lokal"))
        .jawaban
}

fn tidak_dijawab(teks: &str) {
    assert!(jawab_hitung(teks).is_none(), "{teks:?} tidak boleh ditelan");
}

#[test]
fn ekspresi_santai() {
    dekat("Itung dong, berapa 20 + 25 x 15?", 395.0);
    dekat("Brp (60 + 37) x 16?", 1552.0);
    dekat("Tolong itungkan 283 tambah 404?", 687.0);
    dekat("Kira-kira berapa 24 - 90?", -66.0);
    dekat("Brp 913 : 11 dong?", 83.0);
    dekat("Kira-kira berapa minus 56 ditambah 51.", -5.0);
    dekat("Tolong itungkan 14,9 + 10,3.", 25.2);
    dekat("Hitung 94 dikalikan 48 nih?", 4512.0);
    dekat("Brp 915 tambah empat ratus tiga puluh sembilan?", 1354.0);
    dekat("2 kuadrat itu berapa?", 4.0);
    dekat("berapa 7 x 8 sama dengan", 56.0);
    // Akar kuadrat wajib menyebut angkanya.
    dekat("akar kuadrat 81", 9.0);
    assert!(jawaban("akar kuadrat 81").contains('9'));
    dekat("berapa akar kuadrat dari 144 dong", 12.0);
    dekat("hitung akar kuadrat 81 itu berapa", 9.0);
    dekat("√81 berapa", 9.0);
    dekat("akar kuadrat dari 81 berapa?", 9.0);
    dekat("berapa akar kuadrat 81?", 9.0);
    dekat("tolong hitung akar kuadrat dari 81 dong", 9.0);
    dekat("akar pangkat dua dari 81 berapa", 9.0);
    dekat("akar kuadrat 81 itu berapa ya", 9.0);
    dekat("hitungin dong 23 kali 7", 161.0);
    dekat("itungin 23 kali 7 dong", 161.0);
}

#[test]
fn soal_cerita_sederhana() {
    dekat(
        "Sari punya 117 kelereng, diberikan ke temannya 14 butir. Sisa kelereng Sari berapa?",
        103.0,
    );
    dekat(
        "Budi punya 131 buku, lalu membeli lagi 60 buah. Berapa buku Budi sekarang?",
        191.0,
    );
    dekat(
        "Beli barang pertama Rp34.000 dan 6 barang kedua masing-masing Rp50.000. Total belanjanya berapa?",
        334_000.0,
    );
    dekat(
        "Beli kopi Rp83.500, bayar pakai uang Rp200.000. Kembaliannya berapa?",
        116_500.0,
    );
    dekat(
        "Beli 4 buku masing-masing Rp12.500. Totalnya berapa?",
        50_000.0,
    );
    dekat(
        "Ada 96 permen dibagi rata ke 8 anak. Masing-masing mendapat berapa?",
        12.0,
    );
    dekat(
        "Ada 7 kotak, tiap kotak berisi 12 pensil. Jumlah seluruhnya berapa?",
        84.0,
    );
    dekat(
        "Belanja Rp20.000 dan Rp35.500, total belanjanya berapa?",
        55_500.0,
    );
}

#[test]
fn persen_uang() {
    dekat(
        "Harga headphone Rp25.000 diskon 15%. Berapa rupiah potongan harganya?",
        3_750.0,
    );
    dekat(
        "Harga barang Rp2.000.000 belum termasuk PPN 11%. Berapa rupiah PPN-nya saja?",
        220_000.0,
    );
    dekat(
        "Harga naik 20% dari Rp200.000. Harga barunya berapa?",
        240_000.0,
    );
    dekat(
        "Harga turun 10% dari Rp80.000. Harga barunya berapa?",
        72_000.0,
    );
    dekat(
        "Mainan seharga Rp1.000.000 didiskon 50%. Berapa harga yang harus dibayar?",
        500_000.0,
    );
    dekat("45 persen dari 1000 itu berapa?", 450.0);
    dekat("25 itu berapa persen dari 200?", 12.5);
    dekat(
        "Gaji Rp5.000.000 naik 10%. Gaji barunya berapa?",
        5_500_000.0,
    );
    dekat(
        "Tabungan Rp10.000.000 dapat bunga 4% setahun. Berapa rupiah bunganya dalam setahun?",
        400_000.0,
    );
    // Format Indonesia pada jawaban.
    assert!(jawaban("Harga naik 20% dari Rp200.000. Harga barunya berapa?").contains("Rp240.000"));
}

#[test]
fn pecahan_operasi_dan_sederhana() {
    let hasil = jawaban("Berapa hasil 2/3 + 2/5? Jawab dalam bentuk pecahan paling sederhana.");
    assert!(hasil.contains("16/15"), "{hasil}");
    assert!(jawaban("Berapa hasil 1/6 + 1/2?").contains("2/3"));
    assert!(jawaban("Berapa hasil 2/5 - 2/3?").contains("-4/15"));
    assert!(jawaban("Berapa hasil 1/3 x 5/8?").contains("5/24"));
    assert!(jawaban("Berapa hasil 1/2 : 5/8?").contains("4/5"));
    assert!(
        jawaban("Sederhanakan pecahan 63/90 menjadi bentuk paling sederhana.").contains("7/10")
    );
    dekat("Pecahan 3/10 dalam desimal berapa?", 0.3);
    dekat("Pecahan 1/5 sama dengan berapa persen?", 20.0);
}

#[test]
fn teori_bilangan_bebas() {
    assert!(jawaban("Bilangan 615 itu genap atau ganjil?").contains("ganjil"));
    assert!(jawaban("Bilangan 72 itu genap atau ganjil?").contains("genap"));
    dekat("Bilangan prima ke-11 itu berapa?", 31.0);
    dekat("Berapa KPK dari 24 dan 10?", 120.0);
    dekat("Berapa FPB dari 36 dan 48?", 12.0);
    dekat("Kelipatan persekutuan terkecil 21 dan 8 berapa?", 168.0);
    dekat("Berapa sisa pembagian 154 dibagi 16?", 10.0);
    dekat("Ada berapa banyak faktor (pembagi positif) dari 30?", 8.0);
    dekat("Kelipatan 7 yang ke-11 itu bilangan berapa?", 77.0);
    assert!(jawaban("Apakah 21 bilangan prima? Jawab ya atau tidak.").contains("Tidak"));
    assert!(jawaban("Apakah 17 bilangan prima? Jawab ya atau tidak.").contains("Ya"));
}

#[test]
fn statistik_redaksi_bebas() {
    dekat(
        "Dari bilangan 474, 695, 342, 312, 308, 981, mana yang terbesar?",
        981.0,
    );
    dekat("Dari bilangan 32, 265, 183, 886, mana yang terkecil?", 32.0);
    dekat(
        "Berapa rentang (selisih nilai terbesar dan terkecil) dari 70, 78, 100, 58, 52, 164?",
        112.0,
    );
    dekat(
        "Nilai ulangan Dina: 80, 75, 100, 100, 95. Berapa rata-rata nilainya?",
        90.0,
    );
    dekat("Berapa jumlah semua bilangan ini: 59, 41, 31, 47?", 178.0);
    // Redaksi panel tetap lokal.
    dekat("rata-rata dari 4, 8, 15, 16, 23, 42 berapa", 18.0);
    dekat("median dari 9, 3, 7, 1, 5 berapa", 5.0);
    // Label median tidak boleh tertukar rata-rata.
    let median = jawaban("median dari 9, 3, 7, 1, 5 berapa");
    assert!(median.starts_with("Median"), "{median}");
    assert!(!median.contains("Rata-rata"), "{median}");
    let tengah = jawaban("nilai tengah dari 10, 2, 8, 4 berapa");
    assert!(tengah.contains("Median (nilai tengah)"), "{tengah}");
    assert!(tengah.contains('6'), "{tengah}");
    assert!(jawaban("modus dari 2, 3, 3, 5 berapa").starts_with("Modus"));
}

#[test]
fn geometri_redaksi_bebas() {
    dekat(
        "Balok berukuran 14 cm x 4 cm x 4 cm. Berapa volumenya dalam cm kubik?",
        224.0,
    );
    dekat(
        "Kubus rusuknya 19 cm. Berapa volumenya dalam cm kubik?",
        6859.0,
    );
    dekat(
        "Segitiga siku-siku sisi tegaknya 3 cm dan 4 cm. Berapa cm sisi miringnya?",
        5.0,
    );
    dekat(
        "Lingkaran jari-jarinya 20 cm, pakai pi = 3,14. Berapa luasnya dalam cm persegi?",
        1256.0,
    );
    dekat(
        "Keliling lingkaran berjari-jari 21 cm dengan pi = 22/7 itu berapa cm?",
        132.0,
    );
    dekat(
        "Persegi panjang panjangnya 11 cm dan lebarnya 23 cm. Berapa luasnya?",
        253.0,
    );
    dekat(
        "Sebuah taman berbentuk persegi panjang 40 m x 6 m. Berapa meter kelilingnya?",
        92.0,
    );
    dekat(
        "Persegi sisinya 19 cm. Berapa luasnya dalam cm persegi?",
        361.0,
    );
    dekat("Keliling persegi dengan sisi 27 cm itu berapa cm?", 108.0);
    dekat(
        "Segitiga alasnya 12 cm dan tingginya 12 cm. Berapa luasnya?",
        72.0,
    );
    dekat(
        "Dua sudut segitiga besarnya 34 derajat dan 97 derajat. Berapa derajat sudut ketiganya?",
        49.0,
    );
    dekat("Kubus rusuknya 5 cm. Berapa luas permukaannya?", 150.0);
    dekat(
        "Balok panjang 5 cm lebar 4 cm tinggi 3 cm. Berapa luas permukaannya?",
        94.0,
    );
    dekat(
        "Bola jari-jarinya 7 cm, pi = 22/7. Berapa volumenya?",
        1437.333333,
    );
    dekat(
        "Kerucut jari-jarinya 7 cm dan tingginya 12 cm, pi = 22/7. Berapa volumenya?",
        616.0,
    );
    // "dalam cm persegi" adalah satuan hasil, bukan bangun
    // persegi: segitiga/trapesium/jajar genjang tidak boleh
    // dijawab luas persegi bersisi angka pertama, dan
    // persegi yang luasnya diketahui ditanya sisinya.
    dekat(
        "Segitiga alasnya 18 cm dan tingginya 11 cm. Berapa luasnya dalam cm persegi?",
        99.0,
    );
    dekat(
        "Trapesium sisi sejajarnya 15 cm dan 9 cm, tingginya 8 cm. Berapa luasnya dalam cm persegi?",
        96.0,
    );
    dekat(
        "Jajar genjang alasnya 16 cm dan tingginya 7 cm. Berapa luasnya dalam cm persegi?",
        112.0,
    );
    dekat(
        "Persegi luasnya 196 cm persegi. Berapa panjang sisinya dalam cm?",
        14.0,
    );
    // Varian urutan dan satuan yang sama polanya.
    dekat(
        "Tingginya 6 cm, sisi sejajar trapesium 10 cm dan 14 cm. Berapa luasnya dalam cm persegi?",
        72.0,
    );
    dekat(
        "Luas jajar genjang dengan alas 9 m dan tinggi 5 m berapa meter persegi?",
        45.0,
    );
    dekat(
        "Segitiga dengan alas 20 cm dan tinggi 7 cm, luasnya berapa cm persegi?",
        70.0,
    );
    dekat(
        "Sebuah persegi mempunyai luas 225 cm persegi. Berapa panjang sisinya?",
        15.0,
    );
    dekat(
        "Persegi kelilingnya 56 cm. Berapa panjang sisinya dalam cm?",
        14.0,
    );
    // Redaksi panel tetap lokal.
    dekat("luas lingkaran jari-jari 7 cm berapa", 154.0);
    dekat("volume balok panjang 5 lebar 4 tinggi 3 berapa", 60.0);
}

#[test]
fn tanggal_bebas_dan_relatif() {
    assert!(jawaban("Apakah tahun 2028 adalah tahun kabisat? Jawab ya atau tidak.").contains("Ya"));
    assert!(
        jawaban("Apakah tahun 2100 adalah tahun kabisat? Jawab ya atau tidak.").contains("Tidak")
    );
    dekat("Bulan September 2026 ada berapa hari?", 30.0);
    dekat("Bulan Februari 2028 ada berapa hari?", 29.0);
    dekat(
        "Berapa hari selisih antara 14 Juli 2025 dan 30 Januari 2026?",
        200.0,
    );
    dekat(
        "Seseorang lahir tahun 1987. Berapa umurnya pada tahun 2012 setelah ulang tahunnya?",
        25.0,
    );
    assert!(
        jawaban("Kalau 16 September 2028 hari Sabtu, 1 minggu sesudahnya hari apa?")
            .contains("Sabtu")
    );
    // "Minggu" sebagai nama hari tidak boleh tertukar
    // dengan "minggu" sebagai durasi: kelipatan pekan
    // sesudah/sebelum hari apa pun tetap hari yang sama,
    // bukan jam sekarang.
    let minggu = jawaban("Kalau 29 Oktober 2028 hari Minggu, 1 minggu sesudahnya hari apa?");
    assert!(minggu.contains("Minggu"), "{minggu}");
    assert!(!minggu.contains("pukul"), "{minggu}");
    assert!(tampak_hitung(
        "Kalau 29 Oktober 2028 hari Minggu, 1 minggu sesudahnya hari apa?"
    ));
    assert!(
        jawaban("Kalau 30 Oktober 2028 hari Senin, 2 minggu sebelumnya hari apa?")
            .contains("Senin")
    );
    assert!(
        jawaban("Kalau 31 Oktober 2028 hari Selasa, tiga minggu sesudahnya hari apa?")
            .contains("Selasa")
    );
    assert!(
        jawaban("Kalau 1 November 2028 hari Rabu, 4 minggu sebelumnya hari apa?").contains("Rabu")
    );
    assert!(
        jawaban("Kalau 2 November 2028 hari Kamis, seminggu sesudahnya hari apa?")
            .contains("Kamis")
    );
    assert!(
        jawaban("Kalau 3 November 2028 hari Jumat, 2 minggu kemudian hari apa?").contains("Jumat")
    );
    assert!(
        jawaban("Kalau hari ini hari Minggu, 1 minggu sesudahnya hari apa?").contains("Minggu")
    );
    // "Minggu depan" tetap geseran relatif dari hari ini,
    // bukan hari yang sama dari soal hipotetis.
    assert!(jawaban("minggu depan hari apa").starts_with("Minggu depan"));
    // Relatif terhadap hari ini: besok, kemarin, dan lusa
    // tiga tanggal berbeda, bukan hari ini semua.
    let besok = jawaban("besok tanggal berapa");
    let kemarin = jawaban("kemarin hari apa");
    let lusa = jawaban("lusa tanggal berapa");
    assert!(besok.starts_with("Besok"), "{besok}");
    assert!(kemarin.starts_with("Kemarin"), "{kemarin}");
    assert!(lusa.starts_with("Lusa"), "{lusa}");
    assert_ne!(besok, kemarin);
    assert_ne!(besok, lusa);
    // Urutan harinya bergeser tepat: kemarin, hari ini,
    // besok, lusa berurutan dalam pekan.
    let hari = [
        "Minggu", "Senin", "Selasa", "Rabu", "Kamis", "Jumat", "Sabtu",
    ];
    let indeks = |teks: &str| {
        hari.iter()
            .position(|h| teks.contains(h))
            .unwrap_or_else(|| panic!("nama hari tidak ada di {teks:?}"))
    };
    assert_eq!((indeks(&kemarin) + 2) % 7, indeks(&besok));
    assert_eq!((indeks(&besok) + 1) % 7, indeks(&lusa));
    // Varian redaksi panel tetap digeser, bukan hari ini.
    assert!(jawaban("besok hari apa").starts_with("Besok"));
    assert!(jawaban("kemarin tanggal berapa").starts_with("Kemarin"));
    assert!(jawaban("besoknya tanggal berapa").starts_with("Besok"));
    assert!(jawaban("kemaren hari apa").starts_with("Kemarin"));
    assert!(jawaban("tanggal besok berapa").starts_with("Besok"));
    assert!(jawaban("besok tanggalnya berapa").starts_with("Besok"));
    assert_ne!(jawaban("besok hari apa"), jawaban("kemarin hari apa"));
    tidak_dijawab("jadwal besok apa");
    tidak_dijawab("cuaca besok bagaimana");
}

#[test]
fn jam_sekarang_typo() {
    let hasil = jawaban("jamm brapa skrang");
    assert!(hasil.contains("pukul"), "{hasil}");
    assert!(jawaban("jam brapa skrang").contains("pukul"));
    assert!(jawaban("jamm berapa sekarang").contains("pukul"));
    tidak_dijawab("jam berapa acara mulai");
}

#[test]
fn waktu_bebas() {
    assert!(jawaban(
        "Harus tiba pukul 14.30, perjalanan 60 menit. Paling lambat berangkat pukul berapa?"
    )
    .contains("13.30"));
    assert!(
        jawaban("Berangkat pukul 08.00, perjalanan 90 menit. Tiba pukul berapa?").contains("09.30")
    );
    dekat(
        "Sebuah acara mulai pukul 12.45 dan selesai pukul 13.20 di hari yang sama. Berapa menit lamanya?",
        35.0,
    );
    assert!(
        jawaban("190 menit itu sama dengan berapa jam dan berapa menit?")
            .contains("3 jam 10 menit")
    );
    assert!(
        jawaban("90 menit itu sama dengan berapa jam dan berapa menit?").contains("1 jam 30 menit")
    );
}

#[test]
fn konversi_bebas() {
    dekat("Berapa milimeter dalam 75 sentimeter?", 750.0);
    dekat("3 gros sama dengan berapa buah?", 432.0);
    dekat("1 kodi = berapa buah?", 20.0);
    dekat("satu lusin sama dengan berapa buah?", 12.0);
    dekat("Konversikan 4 gram ke miligram, hasilnya berapa?", 4000.0);
    dekat("2 gram sama dengan berapa miligram?", 2000.0);
    dekat("Konversi 35°C ke Fahrenheit, berapa hasilnya?", 95.0);
    dekat("Konversi 10°C ke Fahrenheit, berapa hasilnya?", 50.0);
    dekat("1 tahun = berapa bulan?", 12.0);
    dekat("Berapa bulan dalam 5 tahun?", 60.0);
    dekat("24 bulan sama dengan berapa tahun?", 2.0);
    dekat("Berapa sentimeter dalam dua meter?", 200.0);
    dekat("Berapa meter dalam 150 sentimeter?", 1.5);
    dekat("Berapa menit dalam 3 jam?", 180.0);
}

#[test]
fn aljabar_perbandingan_kecepatan() {
    dekat("x + 5 = 12, x berapa?", 7.0);
    dekat("x - 4 = 9, berapa nilai x?", 13.0);
    dekat("3x = 21, x berapa?", 7.0);
    dekat("4 x = 28, x berapa?", 7.0);
    dekat("2x + 6 = 20, x berapa?", 7.0);
    dekat("x : 4 = 5, x berapa?", 20.0);
    assert!(jawaban("Sederhanakan perbandingan 12 : 18").contains("2 : 3"));
    assert!(jawaban("Perbandingan 4 banding 6 paling sederhana berapa?").contains("2 : 3"));
    dekat(
        "Jarak 120 kilometer ditempuh dalam waktu 2 jam. Berapa kecepatannya?",
        60.0,
    );
    dekat(
        "Kecepatan 60 kilometer per jam selama waktu 3 jam. Berapa jaraknya?",
        180.0,
    );
}

#[test]
fn kecepatan_jarak_waktu_sebelum_jam_sekarang() {
    // Tabrakan panel: kata "jam" pada soal kecepatan tidak
    // boleh dijawab jam sekarang; 60 km dalam 2 jam adalah
    // kecepatan 30 km per jam, walau ada kata "sekarang".
    dekat("kecepatan menempuh 60 km dalam 2 jam berapa", 30.0);
    dekat("60 km dalam 2 jam kecepatannya berapa sekarang", 30.0);
    dekat(
        "sekarang berapa kecepatan jika jarak 60 km ditempuh dalam 2 jam",
        30.0,
    );
    dekat(
        "jarak 60 kilometer dalam waktu 2 jam berapa kecepatannya sekarang",
        30.0,
    );
    dekat(
        "enam puluh kilometer dalam dua jam kecepatannya berapa",
        30.0,
    );
    let hasil = jawaban("60 km dalam 2 jam kecepatannya berapa sekarang");
    assert!(hasil.contains("30 km per jam"), "{hasil}");
    assert!(!hasil.contains("pukul"), "{hasil}");
    // Intent jarak dan waktu tempuh juga menang atas kata
    // "jam"/"sekarang" di kalimat yang sama.
    dekat(
        "kecepatan 60 km per jam selama 2 jam jaraknya berapa sekarang",
        120.0,
    );
    dekat(
        "jarak 120 km dengan kecepatan 60 km per jam berapa jam waktu tempuhnya",
        2.0,
    );
    dekat(
        "berapa lama menempuh 120 km dengan kecepatan 60 km per jam",
        2.0,
    );
    dekat("jaraknya 60 km dalam 2 jam kecepatannya berapa", 30.0);
    dekat("waktunya 2 jam jarak 60 km kecepatannya berapa", 30.0);
    // Jam sekarang dan konversi biasa tidak direbut.
    assert!(jawaban("jam berapa sekarang").contains("pukul"));
    tidak_dijawab("sepuluh kilometer dibagi dua jam berapa kilometer per jam");
    dekat("2 jam berapa menit", 120.0);
    dekat("60 km berapa meter", 60_000.0);
}

#[test]
fn urutan_bilangan_berikutnya() {
    // Pola kali.
    dekat("urutan 2, 4, 8, 16 berikutnya berapa", 32.0);
    dekat("bilangan berikutnya dari 2, 4, 8, 16 berapa", 32.0);
    dekat("2, 4, 8, 16 berikutnya berapa", 32.0);
    dekat("lanjutan urutan 3, 6, 12, 24 berapa", 48.0);
    dekat("deret 81, 27, 9, 3 suku berikutnya berapa", 1.0);
    dekat("pola bilangan 5, 10, 20, 40 selanjutnya berapa", 80.0);
    // Pola tambah dan kurang tetap.
    dekat("urutan 5, 9, 13, 17 berikutnya berapa", 21.0);
    dekat("barisan 10, 7, 4, 1 bilangan selanjutnya berapa", -2.0);
    dekat("urutan 1, 4, 7, 10, 13 berikutnya berapa", 16.0);
    // Kali lalu tambah, selisih yang bertambah tetap, dan
    // jumlah dua suku sebelumnya.
    dekat("urutan 2, 5, 11, 23 berikutnya berapa", 47.0);
    dekat("urutan 1, 3, 6, 10 berikutnya berapa", 15.0);
    dekat("urutan 1, 1, 2, 3, 5 berikutnya berapa", 8.0);
    // Angka dieja dan tanda tanya di depan.
    dekat(
        "urutan dua, empat, delapan, enam belas berikutnya berapa",
        32.0,
    );
    dekat("berapa angka selanjutnya dari 2, 4, 8, 16", 32.0);
    dekat("2, 4, 8, 16, ... berapa", 32.0);
    // Jawabannya menyebut pola, bukan rata-rata.
    let hasil = jawaban("urutan 2, 4, 8, 16 berikutnya berapa");
    assert!(hasil.contains("32"), "{hasil}");
    assert!(!hasil.to_ascii_lowercase().contains("rata"), "{hasil}");
    dekat("suku ke-6 urutan 2, 4, 8, 16 berapa", 64.0);
    dekat("suku ke-5 barisan 5, 9, 13, 17 berapa", 21.0);
    // Daftar tanpa pola yang konsisten tidak ditebak.
    tidak_dijawab("urutan 2, 5, 9, 20 berikutnya berapa");
    tidak_dijawab("urutan 7 berikutnya berapa");
    // Penanda statistik eksplisit tidak direbut urutan.
    dekat("rata-rata urutan 2, 4, 8, 16 berapa", 7.5);
    // Tanpa angka pun tampak hitung: geser hari, typo jam,
    // dan urutan wajib sampai ke penafsirnya.
    assert!(tampak_hitung("besok tanggal berapa"));
    assert!(tampak_hitung("kemarin hari apa"));
    assert!(tampak_hitung("jamm brapa skrang"));
    assert!(tampak_hitung("urutan 2, 4, 8, 16 berikutnya berapa"));
    assert!(!tampak_hitung("jadwal besok apa"));
    assert!(!tampak_hitung("cuaca besok bagaimana"));
}

#[test]
fn urutan_tidak_jadi_prima_dan_pemisah_angka() {
    // Urutan bilangan prima adalah urutan, bukan pertanyaan
    // "bilangan prima ke-7": berikutnya sesudah 7 adalah 11.
    dekat("urutan bilangan prima 2, 3, 5, 7 berikutnya berapa", 11.0);
    let hasil = jawaban("urutan bilangan prima 2, 3, 5, 7 berikutnya berapa");
    assert!(hasil.contains("11"), "{hasil}");
    assert!(!hasil.contains("prima ke-7"), "{hasil}");
    dekat("urutan 2, 3, 5, 7, 11 berikutnya berapa", 13.0);
    dekat("suku ke-6 urutan bilangan prima 2, 3, 5, 7 berapa", 13.0);
    // Urutan ganjil yang diawali 1 bukan cek prima atas 1.
    dekat("urutan 1, 3, 5, 7 berikutnya berapa", 9.0);
    assert!(!jawaban("urutan 1, 3, 5, 7 berikutnya berapa").contains("bilangan prima"));
    // Pemisah tanpa spasi adalah pemisah daftar, bukan koma
    // desimal: 2,4,8,16 adalah empat suku, bukan 2,4 dan 8,16.
    dekat("urutan 2,4,8,16 berikutnya berapa", 32.0);
    dekat("urutan 2-4-8-16 berikutnya berapa", 32.0);
    dekat("urutan 2.4.8.16 berikutnya berapa", 32.0);
    dekat("urutan 5,9,13,17 selanjutnya berapa", 21.0);
    // Sortir dengan pemisah yang sama, dan intent lokal
    // tanggal relatif/urutan/sortir wajib tampak hitung
    // supaya router mencegatnya sebelum guru.
    assert!(jawaban("sortir angka 5,2,8,1").contains("1, 2, 5, 8"));
    assert!(jawaban("urutkan angka 9,3,7,1").contains("1, 3, 7, 9"));
    assert!(tampak_hitung("sortir angka 5,2,8,1"));
    assert!(tampak_hitung(
        "urutan bilangan prima 2, 3, 5, 7 berikutnya berapa"
    ));
    assert!(tampak_hitung("besok tanggal berapa"));
    assert!(tampak_hitung(
        "tiga hari kerja dari sekarang tanggal berapa"
    ));
    // Pertanyaan prima yang sesungguhnya tetap prima.
    dekat("Bilangan prima ke-11 itu berapa?", 31.0);
    assert!(jawaban("Apakah 17 bilangan prima?").contains("Ya"));
}

#[test]
fn anti_rata_rata_tanpa_penanda() {
    // Pertanyaan "berapa" tanpa penanda statistik tidak
    // boleh dijawab rata-rata angka pertamanya.
    tidak_dijawab("berapa 4, 8, 15, 16");
    tidak_dijawab("4, 8, 15, 16 berapa");
    tidak_dijawab("angka 4, 8, 15 berapa");
    tidak_dijawab("berapa bilangan 31, 12, 2026");
    // Ekspresi biasa tetap ekspresi.
    dekat("hitungin dong 23 kali 7", 161.0);
    dekat("berapa 23 kali 7", 161.0);
    dekat("berapa hasil 10 tambah 5", 15.0);
    dekat("berapa 100 dibagi 4", 25.0);
    dekat("berapa 9 kuadrat", 81.0);
    // Selisih tanggal dijawab selisihnya, bukan rata-rata
    // tanggal pertama.
    dekat(
        "berapa hari selisih antara 14 Juli 2025 dan 30 Januari 2026",
        200.0,
    );
    dekat(
        "selisih tanggal 1 Januari 2026 sampai 31 Januari 2026 berapa hari",
        30.0,
    );
    dekat(
        "berapa selisih antara 31 Desember 2026 dan 1 Januari 2027",
        1.0,
    );
    dekat("dari 1 Januari 2026 ke 31 Januari 2026 berapa hari", 30.0);
    dekat("31 Januari 2026 dikurangi 1 Januari 2026 berapa hari", 30.0);
    let selisih = jawaban("selisih tanggal 1 Januari 2026 sampai 31 Januari 2026 berapa hari");
    assert!(!selisih.to_ascii_lowercase().contains("rata"), "{selisih}");
    // Akar kuadrat menyebut angkanya.
    dekat("akar kuadrat 81 berapa", 9.0);
    assert!(jawaban("akar kuadrat 81 berapa").contains('9'));
    // Median dan nilai tengah tidak dilabeli rata-rata.
    let median = jawaban("median dari 2, 4, 8, 16 berapa");
    assert!(median.starts_with("Median"), "{median}");
    assert!(!median.contains("Rata-rata"), "{median}");
    dekat("median dari 2, 4, 8, 16 berapa", 6.0);
    // Penanda statistik eksplisit tetap dijawab sesuai
    // penandanya masing-masing.
    dekat("rata-rata dari 2, 4, 8, 16 berapa", 7.5);
    dekat("modus dari 2, 4, 4, 8 berapa", 4.0);
    dekat("rentang dari 2, 4, 8, 16 berapa", 14.0);
    dekat("bilangan terbesar dari 2, 4, 8, 16 berapa", 16.0);
    dekat("bilangan terkecil dari 2, 4, 8, 16 berapa", 2.0);
    dekat("jumlah semua bilangan 2, 4, 8, 16 berapa", 30.0);
    dekat("jumlah semua dari 4, 8, 15 berapa", 27.0);
    // Geser hari relatif dan typo jam sekarang.
    assert!(jawaban("hari apa besok").starts_with("Besok"));
    assert!(jawaban("tanggal berapa besok").starts_with("Besok"));
    assert!(jawaban("kemarin tanggalnya berapa").starts_with("Kemarin"));
    assert!(jawaban("lusa hari apa").starts_with("Lusa"));
    assert!(jawaban("esok tanggal berapa").starts_with("Besok"));
    assert!(jawaban("kemaren tanggal berapa").starts_with("Kemarin"));
    assert_ne!(
        jawaban("besok tanggal berapa"),
        jawaban("kemarin tanggal berapa")
    );
    assert!(jawaban("jam brp skrg").contains("pukul"));
    assert!(jawaban("pukul brapa skrang").contains("pukul"));
    assert!(jawaban("skrang jam brapa").contains("pukul"));
    assert!(jawaban("jam berapa skrg").contains("pukul"));
    assert!(jawaban("jamm brp sekarang").contains("pukul"));
    // Hari ini dan jam sekarang ejaan baku tetap dijawab,
    // dan berbeda dari besok/kemarin.
    assert!(
        jawaban("hari ini tanggal berapa").contains("hari ini")
            || jawaban("hari ini tanggal berapa").contains("Hari ini")
    );
    assert_ne!(
        jawaban("hari ini tanggal berapa"),
        jawaban("besok tanggal berapa")
    );
    assert_ne!(
        jawaban("sekarang tanggal berapa"),
        jawaban("kemarin tanggal berapa")
    );
    assert!(jawaban("jam sekarang berapa").contains("pukul"));
    assert!(jawaban("sekarang jam berapa").contains("pukul"));
    assert!(jawaban("pukul berapa sekarang").contains("pukul"));
    // Selisih dua bilangan polos bukan rata-rata.
    dekat("berapa selisih antara 31 dan 12", 19.0);
    dekat("selisih 31 dan 12 berapa", 19.0);
}

#[test]
fn konversi_ubah_bukan_aksi_file() {
    // "Ubah" di sini konversi satuan, bukan perintah file:
    // wajib dijawab lokal 86 derajat Fahrenheit.
    dekat("ubah 30 Celsius ke Fahrenheit", 86.0);
    assert!(jawaban("ubah 30 Celsius ke Fahrenheit").contains("86"));
    assert!(jawaban("ubah 30 Celsius ke Fahrenheit").contains("Fahrenheit"));
    dekat("Ubah 100 derajat Celsius ke Fahrenheit berapa?", 212.0);
    dekat("konversikan 0 Celsius ke Fahrenheit", 32.0);
    dekat("ubah 86 Fahrenheit ke Celsius", 30.0);
    dekat("ubah 5 kilometer ke meter", 5000.0);
    dekat("ubah 2 jam ke menit", 120.0);
    assert!(tampak_hitung("ubah 30 Celsius ke Fahrenheit"));
}

#[test]
fn urutkan_angka_naik_turun() {
    // Urutkan bukan rata-rata angka pertama.
    let naik = jawaban("urutkan angka 5, 2, 8, 1");
    assert!(naik.contains("1, 2, 5, 8"), "{naik}");
    assert!(!naik.to_ascii_lowercase().contains("rata"), "{naik}");
    assert!(jawaban("urutkan angka 5, 2, 8, 1 dari terkecil ke terbesar").contains("1, 2, 5, 8"));
    assert!(jawaban("urutkan dari terbesar ke terkecil: 5, 2, 8, 1").contains("8, 5, 2, 1"));
    assert!(jawaban("urutkan angka 9, 3, 7 secara menurun").contains("9, 7, 3"));
    assert!(jawaban("urutkan bilangan 4, -1, 10, 0 menaik").contains("-1, 0, 4, 10"));
    assert!(jawaban("susun angka 12, 3, 25, 7 dari yang terkecil").contains("3, 7, 12, 25"));
    assert!(tampak_hitung("urutkan angka 5, 2, 8, 1"));
    tidak_dijawab("urutkan berkas di folder unduhan");
}

#[test]
// 3,14 di bawah hasil pembulatan yang diharapkan, bukan
// pendekatan konstanta pi.
#[allow(clippy::approx_constant)]
fn bulatkan_desimal() {
    // Bulatkan bukan rata-rata angka pertama.
    dekat("bulatkan 3,14159 ke dua angka desimal", 3.14);
    dekat("bulatkan 2,567 menjadi satu desimal", 2.6);
    dekat("bulatkan desimal 7,85 ke satu tempat desimal", 7.9);
    dekat(
        "pembulatan 1234,56 ke bilangan bulat terdekat berapa",
        1235.0,
    );
    dekat("bulatkan 0,125 ke dua desimal", 0.13);
    dekat("bulatkan 9,99 ke satu angka di belakang koma", 10.0);
    let hasil = jawaban("bulatkan 3,14159 ke dua angka desimal");
    assert!(hasil.contains("3,14"), "{hasil}");
    assert!(!hasil.to_ascii_lowercase().contains("rata"), "{hasil}");
    assert!(tampak_hitung("bulatkan 3,14159 ke dua angka desimal"));
    tidak_dijawab("bulatkan adonan sampai kalis");
}

#[test]
fn hari_kerja_dari_sekarang() {
    // Geser hari kerja dari hari ini, bukan hari ini juga.
    let hasil = jawaban("tiga hari kerja dari sekarang tanggal berapa");
    assert!(!hasil.starts_with("Hari ini"), "{hasil}");
    assert_ne!(hasil, jawaban("hari ini tanggal berapa"));
    // Hasilnya hari kerja (Senin-Jumat), dan tiga hari
    // kerja sesudahnya konsisten dengan satu hari kerja.
    let hari_kerja = ["Senin", "Selasa", "Rabu", "Kamis", "Jumat"];
    assert!(hari_kerja.iter().any(|h| hasil.contains(h)), "{hasil}");
    assert!(
        !hasil.contains("Sabtu") && !hasil.contains("Minggu"),
        "{hasil}"
    );
    let satu = jawaban("satu hari kerja dari sekarang tanggal berapa");
    assert!(hari_kerja.iter().any(|h| satu.contains(h)), "{satu}");
    assert_ne!(satu, hasil);
    assert_ne!(satu, jawaban("hari ini tanggal berapa"));
    assert!(
        jawaban("3 hari kerja lagi tanggal berapa").contains("hari kerja")
            || jawaban("3 hari kerja lagi tanggal berapa")
                .chars()
                .any(|c| c.is_ascii_digit())
    );
    assert_ne!(
        jawaban("3 hari kerja lagi tanggal berapa"),
        jawaban("hari ini tanggal berapa")
    );
    assert!(tampak_hitung("tiga hari kerja dari sekarang"));
}

#[test]
fn anti_telan_dan_tak_lengkap() {
    tidak_dijawab("naikkan volume suara ke 50 persen");
    tidak_dijawab("setel volume 50");
    tidak_dijawab("buka chrome");
    tidak_dijawab("buka aplikasi kalkulator");
    tidak_dijawab("buka aplikasi fpb 12 dan 18");
    tidak_dijawab("tulis fpb 12 dan 18 di catatan");
    tidak_dijawab("harga diskon 15 persen potongannya berapa");
    tidak_dijawab("balok berukuran 5 cm x 4 cm berapa volumenya");
    tidak_dijawab("berapa kpk dari 24");
    tidak_dijawab("sederhanakan pecahan 3");
    tidak_dijawab("volume suara berapa");
    // Volume bangun tetap dijawab.
    dekat("volume kubus rusuknya 5 cm berapa", 125.0);
}

#[test]
fn cerita_dua_langkah_umum() {
    // Kelompok dikali isi lalu kurang/tambah sisa.
    dekat(
        "Warung membeli 7 keranjang mangga, tiap keranjang 24 buah, lalu 31 buah terjual. Berapa sisa mangganya?",
        137.0,
    );
    dekat(
        "Ada 8 dus botol, tiap dus berisi 15 botol, lalu membeli lagi 9 botol. Berapa botol seluruhnya?",
        129.0,
    );
    dekat(
        "Ibu membuat 9 loyang kue, tiap loyang dipotong 16 bagian, lalu 27 bagian dimakan. Berapa potong tersisa?",
        117.0,
    );
    // Stok awal naik-turun berurutan.
    dekat(
        "Petani memanen 512 kg padi, dijual 137 kg dan diberikan 75 kg. Berapa kg yang masih ada?",
        300.0,
    );
    dekat(
        "Sebuah bus memuat 48 penumpang, di halte turun 13 orang lalu naik 19 orang. Berapa penumpang sekarang?",
        54.0,
    );
    dekat(
        "Sebuah tangki berisi 720 liter, dipakai 260 liter lalu diisi lagi 140 liter. Berapa liter isi tangki sekarang?",
        600.0,
    );
    // Total kelompok lalu dibagi, dan kurang lalu dikemas.
    dekat(
        "Kakak membeli 5 pak permen, tiap pak 18 butir, dibagikan rata kepada 6 anak. Berapa butir diterima tiap anak?",
        15.0,
    );
    dekat(
        "Sebuah toko mempunyai 390 telur, 90 telur pecah, sisanya dikemas 15 telur per kotak. Berapa kotak yang terisi penuh?",
        20.0,
    );
    // Dua kelompok berbeda.
    dekat(
        "Ada 4 kotak berisi masing-masing 27 baut dan 6 kotak berisi masing-masing 14 baut. Berapa baut seluruhnya?",
        192.0,
    );
    // Proporsi harga satuan dan laju tetap.
    dekat(
        "Harga 6 buku tulis sama adalah Rp48.000. Berapa harga 9 buku tulis itu dalam rupiah?",
        72_000.0,
    );
    dekat(
        "Sebuah mesin mencetak 960 lembar dalam 6 menit dengan laju tetap. Berapa lembar dicetak dalam 9 menit?",
        1_440.0,
    );
    // Lusin, gros, dan kodi ditambah/dikurangi sisa lepas.
    dekat(
        "Rani punya 4 lusin pensil dan membeli 13 pensil lagi. Berapa pensil Rani sekarang?",
        61.0,
    );
    dekat(
        "Dari 2 gros kancing, 40 kancing terjual. Berapa sisa kancingnya?",
        248.0,
    );
    dekat(
        "Ibu membeli 3 kodi kain dan 7 lembar kain lagi. Berapa lembar kain seluruhnya?",
        67.0,
    );
    // Umur berkali, pulang-pergi, dan laju harian ke mingguan.
    dekat(
        "Umur ibu 3 kali umur anaknya yang berumur 11 tahun. Berapa jumlah umur mereka?",
        44.0,
    );
    dekat(
        "Jarak rumah ke pasar 1.850 meter. Jika Budi pulang-pergi sekali, berapa meter jarak yang ia tempuh?",
        3_700.0,
    );
    dekat(
        "Sinta membaca 28 halaman tiap hari. Berapa halaman yang ia baca dalam 2 minggu?",
        392.0,
    );
    // Total sama besar dan jumlah daftar seunit.
    dekat(
        "Sebuah kelas mengumpulkan Rp360.000 dari 18 siswa yang menyumbang sama besar. Berapa sumbangan tiap siswa dalam rupiah?",
        20_000.0,
    );
    dekat(
        "Toko menjual 74 kg beras pada Senin, 88 kg pada Selasa, dan 63 kg pada Rabu. Berapa kg beras terjual tiga hari itu?",
        225.0,
    );
    assert!(tampak_hitung(
        "Warung membeli 7 keranjang mangga, tiap keranjang 24 buah, lalu 31 buah terjual. Berapa sisa mangganya?"
    ));
}

#[test]
fn persen_bentuk_baru() {
    dekat(
        "Sebuah barang dibeli Rp250.000 lalu dijual Rp300.000. Berapa persen keuntungannya?",
        20.0,
    );
    dekat(
        "Sebuah barang dibeli Rp400.000 lalu dijual Rp340.000. Berapa persen kerugiannya?",
        15.0,
    );
    dekat(
        "Harga awal Rp500.000 turun menjadi Rp425.000. Berapa persen penurunannya?",
        15.0,
    );
    dekat(
        "Produksi naik dari 800 unit menjadi 920 unit. Berapa persen kenaikannya?",
        15.0,
    );
    dekat(
        "Sebuah kelas berisi 36 siswa, 27 di antaranya perempuan. Berapa persen siswa perempuan?",
        75.0,
    );
    dekat(
        "Dari 50 siswa, 35 siswa perempuan. Berapa persen siswa perempuan?",
        70.0,
    );
    dekat(
        "Setelah diskon 25%, harga sebuah tas Rp300.000. Berapa rupiah harga sebelum diskon?",
        400_000.0,
    );
    dekat(
        "Harga motor Rp2.400.000 dicicil dengan uang muka 25%. Berapa rupiah uang mukanya?",
        600_000.0,
    );
    dekat(
        "Sebuah kue dipotong 8 bagian sama, dimakan 3 bagian. Berapa persen kue yang dimakan, dibulatkan ke persen terdekat?",
        38.0,
    );
    assert!(tampak_hitung(
        "Sebuah barang dibeli Rp250.000 lalu dijual Rp300.000. Berapa persen keuntungannya?"
    ));
    tidak_dijawab("berapa persen keuntungannya");
}

#[test]
fn pecahan_bentuk_baru() {
    assert!(jawaban("Ubahlah 0,625 menjadi pecahan paling sederhana.").contains("5/8"));
    assert!(jawaban("Ubahlah 45% menjadi pecahan paling sederhana.").contains("9/20"));
    assert!(jawaban("Ubahlah 12,5% menjadi pecahan paling sederhana.").contains("1/8"));
    dekat("Berapa hasil 3 1/4 + 2 1/2 dalam bentuk desimal?", 5.75);
    assert!(
        jawaban("Berapa hasil 1/3 + 1/4 + 1/12? Jawab dalam bentuk pecahan paling sederhana.")
            .contains("2/3")
    );
    assert!(jawaban("Mana yang lebih kecil, 4/9 atau 3/7? Jawab pecahannya saja.").contains("3/7"));
    dekat(
        "Jika 3/5 suatu bilangan adalah 45, berapa bilangan itu?",
        75.0,
    );
    dekat("Berapa hasil 2/3 - 1/6 + 1/2?", 1.0);
    assert!(tampak_hitung(
        "Ubahlah 0,625 menjadi pecahan paling sederhana."
    ));
}

#[test]
fn aljabar_dua_sisi_dan_substitusi() {
    dekat("Jika 6x - 4 = 2x + 20, berapa nilai x?", 6.0);
    dekat("Jika 3(x + 4) = 27, berapa nilai x?", 5.0);
    dekat("Jika 2(x - 3) = x + 4, berapa nilai x?", 10.0);
    dekat("Jika a = 5 dan b = 3, berapa nilai 4a + 2b?", 26.0);
    dekat("Jika p = 9, berapa nilai p kuadrat - 3p?", 54.0);
    dekat(
        "Dua bilangan jumlahnya 64 dan selisihnya 18. Berapa bilangan yang lebih besar?",
        41.0,
    );
    dekat(
        "Dua bilangan jumlahnya 64 dan selisihnya 18. Berapa bilangan yang lebih kecil?",
        23.0,
    );
    dekat(
        "Harga 4 pensil dan 3 penghapus Rp26.000, harga 1 pensil Rp5.000. Berapa rupiah harga 1 penghapus?",
        2_000.0,
    );
    dekat("x / 5 + 2 = 7, x berapa?", 25.0);
    let hasil = jawaban("Jika 5y + 3 = 2y + 18, berapa nilai y?");
    assert!(hasil.contains("Nilai y adalah 5"), "{hasil}");
}

#[test]
fn sortir_pecahan_desimal_kata_kalender() {
    assert!(
        jawaban("Urutkan pecahan berikut dari terkecil ke terbesar: 2/3, 1/4, 3/5, 1/2.")
            .contains("1/4, 1/2, 3/5, 2/3")
    );
    assert!(
        jawaban("Urutkan pecahan berikut dari terbesar ke terkecil: 1/3, 3/4, 2/5.")
            .contains("3/4, 2/5, 1/3")
    );
    assert!(jawaban(
        "Urutkan bilangan desimal berikut dari terkecil ke terbesar: 3,5; 3,05; 3,55; 3,15."
    )
    .contains("3,05, 3,15, 3,5, 3,55"));
    assert!(
        jawaban("Urutkan bilangan berikut dari terkecil ke terbesar: 1/2, 0,75, 2/3.")
            .contains("1/2, 2/3, 0,75")
    );
    assert!(
        jawaban("Urutkan kata berikut menurut abjad: zebra, kuda, ayam, sapi.")
            .contains("ayam, kuda, sapi, zebra")
    );
    assert!(jawaban("Hari apa yang datang sesudah hari Jumat?").contains("Sabtu"));
    assert!(jawaban("Hari apa yang datang sebelum hari Senin?").contains("Minggu"));
    assert!(jawaban("Bulan apa yang datang sesudah bulan Desember?").contains("Januari"));
    assert!(jawaban("Bulan apa yang datang sebelum bulan Januari?").contains("Desember"));
    dekat("Berapa jumlah 12 bilangan asli pertama?", 78.0);
    dekat("Berapa jumlah 8 bilangan genap pertama?", 72.0);
    dekat("Berapa jumlah 9 bilangan ganjil pertama?", 81.0);
    assert!(tampak_hitung(
        "Urutkan kata berikut menurut abjad: zebra, kuda, ayam, sapi."
    ));
    assert!(tampak_hitung("Hari apa yang datang sesudah hari Jumat?"));
    tidak_dijawab("urutkan berkas di folder unduhan");
}

#[test]
fn kecepatan_varian_baru() {
    dekat(
        "Sepeda melaju 20 km per jam selama 1,5 jam. Berapa km jarak yang ditempuh?",
        30.0,
    );
    dekat(
        "Seorang pelari menempuh 12 km dalam 40 menit. Berapa kecepatan rata-ratanya dalam km per jam?",
        18.0,
    );
    dekat(
        "Sebuah motor melaju 36 km per jam. Berapa meter jarak yang ditempuh dalam 15 detik?",
        150.0,
    );
    dekat(
        "Kereta berangkat pukul 09.20 dan tiba pukul 12.05. Berapa menit lama perjalanannya?",
        165.0,
    );
    assert!(
        jawaban(
            "Dua kota berjarak 240 km. Bus berkecepatan 80 km per jam berangkat pukul 06.30. Pukul berapa bus tiba?"
        )
        .contains("09.30")
    );
    dekat(
        "Sebuah benda bergerak dengan kecepatan 10 meter per detik selama 2 menit. Berapa meter jarak yang ditempuh?",
        1_200.0,
    );
    dekat(
        "Jarak 150 km dengan kecepatan 50 km per jam. Berapa menit lama perjalanannya?",
        180.0,
    );
    dekat(
        "Sebuah mobil menempuh 90 km dalam 1,5 jam. Berapa kecepatan rata-ratanya dalam km per jam?",
        60.0,
    );
}

#[test]
fn dua_kelompok_kotak_dan_satuan_barang() {
    // Bilangan pembuka banyak kelompok tidak menggeser
    // pasangan banyak wadah dan isinya, dan jumlah wadah
    // tidak dijawab sebagai jumlah isinya.
    dekat(
        "Di gudang ada 2 kelompok kotak baut. Kelompok pertama 4 kotak masing-masing berisi 21 baut, kelompok kedua 3 kotak masing-masing berisi 17 baut. Berapa baut seluruhnya?",
        135.0,
    );
    dekat(
        "Dua kelompok kotak: 6 kotak masing-masing 15 baut dan 2 kotak masing-masing 28 baut. Berapa baut semuanya?",
        146.0,
    );
    dekat(
        "Dua kelompok kotak baut masing-masing berisi 21 dan 17 baut. Kelompok pertama ada 4 kotak, kelompok kedua ada 3 kotak. Berapa baut seluruhnya?",
        135.0,
    );
    // Lusin dan kodi yang ditanya jumlah buahnya
    // dijumlahkan dalam buah, bukan dikonversi.
    dekat("3 lusin dan 2 kodi sama dengan berapa buah?", 76.0);
    dekat("Berapa jumlah buah dari 5 lusin dan 1 kodi?", 80.0);
    dekat(
        "Ibu membeli 4 lusin telur dan 2 kodi kain. Berapa buah jumlah seluruhnya?",
        88.0,
    );
    // Konversi satu satuan ke satuan lain tetap konversi.
    dekat("2 lusin sama dengan berapa kodi?", 1.2);
    dekat("satu lusin sama dengan berapa buah?", 12.0);
}

#[test]
fn konversi_luas_volume_dua_arah() {
    dekat("Berapa meter persegi dalam 4 hektare?", 40_000.0);
    dekat("Berapa are dalam 3 hektare?", 300.0);
    dekat("Berapa hektare dalam 450 are?", 4.5);
    dekat("6 are sama dengan berapa meter persegi?", 600.0);
    dekat("Berapa cm kubik dalam 5 liter?", 5_000.0);
    dekat("Berapa liter dalam 7.500 sentimeter kubik?", 7.5);
    dekat("3 liter berapa cm kubik?", 3_000.0);
    dekat("4.500 cm kubik berapa liter?", 4.5);
    dekat("2 meter kubik sama dengan berapa liter?", 2_000.0);
    dekat(
        "Sebuah botol berisi 2,5 liter. Berapa cm kubik isinya?",
        2_500.0,
    );
    // Geometri tidak direbut konversi polos.
    dekat(
        "Segitiga alasnya 18 cm dan tingginya 11 cm. Berapa luasnya dalam cm persegi?",
        99.0,
    );
    dekat("volume kubus rusuknya 5 cm berapa", 125.0);
}

#[test]
fn hari_bernama_umur_dan_inklusif() {
    // Geser dari nama hari yang disebut soal.
    assert!(jawaban("Jika hari ini hari Senin, 10 hari kemudian hari apa?").contains("Kamis"));
    assert!(jawaban("Hari ini hari Rabu, 100 hari lagi hari apa?").contains("Jumat"));
    assert!(jawaban("Hari apa 100 hari setelah hari Rabu?").contains("Jumat"));
    assert!(jawaban("10 hari setelah hari Senin hari apa?").contains("Kamis"));
    assert!(jawaban("Kalau sekarang hari Jumat, 30 hari lagi hari apa?").contains("Minggu"));
    assert!(jawaban("Hari ini Rabu, seratus hari lagi hari apa?").contains("Jumat"));
    assert!(jawaban("Jika hari ini hari Senin, 3 hari sebelumnya hari apa?").contains("Jumat"));
    assert!(tampak_hitung("Hari ini hari Rabu, 100 hari lagi hari apa?"));
    // Kelipatan pekan tetap hari yang sama.
    assert!(
        jawaban("Kalau 29 Oktober 2028 hari Minggu, 1 minggu sesudahnya hari apa?")
            .contains("Minggu")
    );
    // Umur sehari sebelum ulang tahun belum bertambah.
    dekat(
        "Seseorang lahir 10 Mei 2000. Berapa umurnya pada 9 Mei 2025, sehari sebelum ulang tahunnya?",
        24.0,
    );
    dekat(
        "Ani lahir 3 Maret 2012. Berapa umur Ani pada 2 Maret 2026?",
        13.0,
    );
    dekat(
        "Seseorang lahir pada 20 Juni 2005. Berapa umurnya sehari sebelum ulang tahunnya yang ke-20?",
        19.0,
    );
    dekat(
        "Umur Dina sehari sebelum ulang tahunnya yang ke-17 berapa tahun?",
        16.0,
    );
    // Ulang tahun sudah lewat tetap umur penuhnya.
    dekat(
        "Seseorang lahir tahun 1987. Berapa umurnya pada tahun 2012 setelah ulang tahunnya?",
        25.0,
    );
    // Selisih inklusif kedua ujung ditambah satu.
    dekat(
        "Berapa hari dari 1 Januari 2026 sampai 10 Januari 2026 termasuk kedua ujungnya?",
        10.0,
    );
    dekat(
        "Berapa banyak hari dari 5 April 2026 sampai 20 April 2026 jika kedua ujungnya ikut dihitung?",
        16.0,
    );
    dekat(
        "Hitung jumlah hari dari 1 Januari 2026 hingga 31 Januari 2026 termasuk tanggal awal dan akhir.",
        31.0,
    );
    // Selisih biasa tanpa penanda inklusif tidak berubah.
    dekat(
        "Berapa hari selisih antara 14 Juli 2025 dan 30 Januari 2026?",
        200.0,
    );
}

#[test]
fn statistik_rata_rata_berurutan_rentang() {
    // Tertinggi daftar yang diakhiri kata dan, termasuk
    // bentuk kepunyaannya.
    dekat(
        "Dari bilangan 12, 45, 7, dan 89, mana yang tertinggi?",
        89.0,
    );
    dekat("Data: 12, 45, 7, dan 89. Berapa nilai tertingginya?", 89.0);
    dekat(
        "Nilai ulangan: 70, 85, 78, dan 92. Berapa nilai tertinggi?",
        92.0,
    );
    // Selisih terbesar dan terkecil bukan terbesarnya.
    dekat(
        "Berapa selisih nilai terbesar dan terkecil dari data 8, 15, 3, 21, 9?",
        18.0,
    );
    dekat(
        "Selisih nilai tertinggi dan terendah dari data 40, 65, 52, 80 berapa?",
        40.0,
    );
    // Rata-rata diketahui, jumlah yang ditanya.
    dekat(
        "Rata-rata 5 bilangan adalah 14. Berapa jumlah kelima bilangan itu?",
        70.0,
    );
    dekat(
        "Rata-rata nilai 8 siswa adalah 75. Berapa jumlah nilai seluruh siswa?",
        600.0,
    );
    dekat(
        "Rata-rata dari 6 bilangan adalah 12,5. Berapa jumlah semua bilangan itu?",
        75.0,
    );
    // Rata-rata daftar nilai tetap rata-rata daftarnya.
    dekat(
        "Nilai ulangan Dina: 80, 75, 100, 100, 95. Berapa rata-rata nilainya?",
        90.0,
    );
    // Tiga bilangan berurutan yang jumlahnya diketahui.
    dekat(
        "Tiga bilangan berurutan jumlahnya 48. Berapa bilangan terbesarnya?",
        17.0,
    );
    dekat(
        "Jumlah tiga bilangan berurutan adalah 75. Berapa bilangan terkecilnya?",
        24.0,
    );
    dekat(
        "Tiga bilangan bulat berurutan berjumlah 60. Berapa bilangan tengahnya?",
        20.0,
    );
    dekat(
        "Jumlah tiga bilangan ganjil berurutan adalah 45. Berapa bilangan terbesarnya?",
        17.0,
    );
    dekat(
        "Jumlah tiga bilangan genap berurutan adalah 36. Berapa bilangan terkecilnya?",
        10.0,
    );
    let tiga = jawaban("Tiga bilangan berurutan jumlahnya 51. Tentukan bilangan-bilangan itu.");
    assert!(tiga.contains("16, 17, 18"), "{tiga}");
    // Banyak dan jumlah genap/ganjil dalam rentang.
    dekat("Berapa banyak bilangan genap dari 1 sampai 50?", 25.0);
    dekat("Ada berapa bilangan genap antara 11 dan 29?", 9.0);
    dekat(
        "Banyaknya bilangan genap dari 11 sampai 40 adalah berapa?",
        15.0,
    );
    dekat("Berapa jumlah bilangan ganjil dari 1 sampai 20?", 100.0);
    dekat("Jumlah bilangan ganjil dari 11 sampai 29 berapa?", 200.0);
    dekat("Berapa jumlah bilangan ganjil antara 1 dan 50?", 625.0);
    dekat("Berapa banyak bilangan ganjil dari 1 sampai 99?", 50.0);
    // Jumlah bilangan pertama tidak berubah arti.
    dekat("Berapa jumlah 9 bilangan ganjil pertama?", 81.0);
}

#[test]
fn prima_berikutnya_habis_dibagi_faktorial() {
    dekat(
        "Bilangan prima pertama yang lebih besar dari 50 berapa?",
        53.0,
    );
    dekat("Prima pertama setelah 100 berapa?", 101.0);
    dekat("Bilangan prima terkecil yang lebih dari 90 berapa?", 97.0);
    dekat(
        "Prima pertama yang lebih besar dari 20 adalah berapa?",
        23.0,
    );
    dekat("Bilangan prima terbesar yang kurang dari 50 berapa?", 47.0);
    // Cek prima dan prima ke-n tetap bentuknya.
    dekat("Bilangan prima ke-11 itu berapa?", 31.0);
    assert!(jawaban("Apakah 17 bilangan prima? Jawab ya atau tidak.").contains("Ya"));
    // Terkecil yang habis dibagi adalah KPK-nya, bukan
    // nilai terkecil dari daftar pembaginya.
    dekat("Bilangan terkecil yang habis dibagi 4 dan 6 berapa?", 12.0);
    dekat(
        "Berapa bilangan positif terkecil yang habis dibagi 6 dan 8?",
        24.0,
    );
    dekat(
        "Bilangan terkecil yang habis dibagi 6 dan 9 adalah berapa?",
        18.0,
    );
    dekat("Berapa KPK dari 24 dan 10?", 120.0);
    // Faktorial yang disebut kata dengan pengantar bebas.
    dekat("Berapa nilai lima faktorial?", 120.0);
    dekat("Berapa faktorial dari enam?", 720.0);
    dekat("berapa hasil faktorial dari 6", 720.0);
    dekat("Nilai dari 5 faktorial adalah berapa?", 120.0);
    dekat("Hitung tujuh faktorial berapa?", 5040.0);
}

#[test]
fn sortir_desimal_titik_koma() {
    // Titik desimal dengan tiga angka di belakangnya
    // bukan ribuan bila daftarnya berpemisah titik koma.
    assert!(
        jawaban("Urutkan bilangan berikut dari terkecil ke terbesar: 2.75; 2.7; 2.705.")
            .contains("2,7, 2,705, 2,75")
    );
    assert!(
        jawaban("Urutkan desimal berikut dari terkecil ke terbesar: 3.5;3.05;3.55;3.15.")
            .contains("3,05, 3,15, 3,5, 3,55")
    );
    assert!(
        jawaban("Urutkan bilangan desimal 1.25; 1.5; 1.05; 1.75 dari terbesar ke terkecil.")
            .contains("1,75, 1,5, 1,25, 1,05")
    );
    assert!(jawaban("Urutkan dari yang terbesar: 0.45; 0.5; 0.405.").contains("0,5, 0,45, 0,405"));
    // Koma desimal berpemisah titik koma tetap sama.
    assert!(jawaban(
        "Urutkan bilangan desimal berikut dari terkecil ke terbesar: 3,5; 3,05; 3,55; 3,15."
    )
    .contains("3,05, 3,15, 3,5, 3,55"));
    tidak_dijawab("urutkan berkas di folder unduhan");
}

#[test]
fn substitusi_majemuk() {
    dekat("Jika a = 4 dan b = 7, berapa nilai 3a + 2b - 5?", 21.0);
    dekat("Jika a = 3, b = 5, berapa hasil (a + b) x (a - b)?", -16.0);
    dekat("Jika a = 10 dan b = 4, berapa nilai 2(a + 3b)?", 44.0);
    dekat(
        "Diketahui a = 4, b = 5. Nilai dari 3(a + b) - 2a adalah berapa?",
        19.0,
    );
    dekat("Jika a=5 dan b=3, hitung 2a + 3b - a x b.", 4.0);
    dekat("Jika a = 12 dan b = 4, berapa nilai a : b + 3a?", 39.0);
    dekat(
        "Jika a = 7 dan b = 3, berapa nilai a kuadrat dikurangi b kuadrat?",
        40.0,
    );
    dekat(
        "Jika a = 5 dan b = 2, berapa nilai a kuadrat - 3b + 4?",
        23.0,
    );
    dekat(
        "Diketahui a=6 dan b=2. Berapa nilai a kuadrat + b kuadrat?",
        40.0,
    );
    // Persamaan satu variabel tetap persamaan.
    dekat("Jika 6x - 4 = 2x + 20, berapa nilai x?", 6.0);
}

#[test]
fn varian_redaksi_bentuk_sekolah() {
    dekat("Berapa m2 dalam 1 hektare?", 10_000.0);
    dekat("Berapa cm3 dalam 2 liter?", 2_000.0);
    dekat(
        "Dari 1 Januari 2026 sampai 7 Januari 2026 ada berapa hari termasuk hari pertama dan terakhir?",
        7.0,
    );
    dekat("Nilai paling tinggi dari 12, 45, 7 dan 89 berapa?", 89.0);
    dekat(
        "Berapa selisih nilai paling tinggi dan paling rendah dari 12, 45, 7 dan 89?",
        82.0,
    );
    dekat("Jumlah 6 bilangan yang rata-ratanya 15 berapa?", 90.0);
    assert!(
        jawaban("Susunlah bilangan desimal berikut dari yang terbesar: 1.5; 1.05; 1.55.")
            .contains("1,55, 1,5, 1,05")
    );
    dekat("Jika a=2 dan b=3, tentukan nilai a^2 + 2ab + b^2.", 25.0);
    dekat("Jika a = 4 dan b = 5, berapa nilai ab + a?", 24.0);
    tidak_dijawab("faktorial minus 3");
}
