//! Regresi persen bertingkat/majemuk, luas gabungan,
//! satuan campuran, dan cerita tiga langkah.

use semar::hitung::jawab_hitung;

fn nilai(soal: &str) -> f64 {
    jawab_hitung(soal)
        .unwrap_or_else(|| panic!("tidak dijawab lokal: {soal}"))
        .nilai
}

fn dekat(soal: &str, harap: f64) {
    let dapat = nilai(soal);
    assert!(
        (dapat - harap).abs() < 0.01,
        "{soal} -> {dapat}, harap {harap}"
    );
}

#[test]
fn persen_bertingkat_naik_turun_dan_majemuk() {
    dekat(
        "Harga Rp500.000 naik 10% lalu naik lagi 20%. Berapa rupiah harga akhirnya?",
        660_000.0,
    );
    dekat("Harga Rp800.000 didiskon 25% lalu didiskon lagi 10% dari harga setelah diskon pertama. Berapa rupiah harga akhirnya?", 540_000.0);
    dekat("Tabungan Rp1.000.000 berbunga majemuk 10% per tahun selama 2 tahun. Berapa rupiah tabungan akhirnya?", 1_210_000.0);
    dekat("Tabungan Rp2.000.000 berbunga majemuk 5% per tahun selama 2 tahun. Berapa rupiah tabungan akhirnya?", 2_205_000.0);
    dekat("Penduduk 20.000 jiwa bertambah 10% pada tahun pertama lalu berkurang 10% pada tahun kedua. Berapa jiwa penduduk akhirnya?", 19_800.0);
    dekat(
        "Harga Rp400.000 naik 25% kemudian turun 20%. Berapa rupiah harga akhirnya?",
        400_000.0,
    );
    dekat("Sebuah barang Rp600.000 mendapat diskon 20% dan pembeli membayar pajak 10% dari harga setelah diskon. Berapa rupiah yang dibayar?", 528_000.0);
    dekat("Modal Rp1.500.000 untung 20% pada bulan pertama, lalu rugi 10% pada bulan kedua. Berapa rupiah modal akhirnya?", 1_620_000.0);
    dekat(
        "Harga Rp1.000.000 didiskon 10% dua kali berturut-turut. Berapa rupiah harga akhirnya?",
        810_000.0,
    );
    dekat(
        "Gaji Rp5.000.000 naik 12% lalu dipotong 5% untuk iuran. Berapa rupiah gaji bersihnya?",
        5_320_000.0,
    );
    dekat("Sebuah harga naik 20% lalu turun 20%. Berapa persen perubahan bersihnya dari harga awal? Jawab dengan tanda negatif bila turun.", -4.0);
    dekat(
        "Diskon berturut-turut 50% lalu 50% setara dengan diskon tunggal berapa persen?",
        75.0,
    );
    dekat("Harga setelah naik 10% lalu naik 10% lagi adalah Rp1.210.000. Berapa rupiah harga awalnya?", 1_000_000.0);
    dekat("Tabungan berbunga majemuk 20% per tahun selama 2 tahun menjadi Rp1.440.000. Berapa rupiah tabungan awalnya?", 1_000_000.0);
    dekat("Sebuah nilai naik dari 80 menjadi 100, lalu turun menjadi 90. Berapa persen penurunan pada langkah kedua?", 10.0);
    // Varian umum.
    dekat(
        "Harga Rp250.000 turun 20% lalu naik 10%. Berapa rupiah harga akhirnya?",
        220_000.0,
    );
    dekat("Tabungan Rp500.000 berbunga majemuk 10% per tahun selama 3 tahun. Berapa rupiah tabungan akhirnya?", 665_500.0);
    dekat(
        "Harga Rp900.000 didiskon 10% tiga kali berturut-turut. Berapa rupiah harga akhirnya?",
        656_100.0,
    );
    dekat("Sebuah harga turun 10% lalu turun 10% lagi. Berapa persen perubahan bersihnya dari harga awal?", -19.0);
    dekat("Nilai turun dari 200 menjadi 150, lalu naik menjadi 180. Berapa persen kenaikan pada langkah kedua?", 20.0);
}

#[test]
fn luas_gabungan_dan_kurang_bangun() {
    dekat("Sebuah bangun L terdiri dari persegi panjang 12 cm x 5 cm ditambah persegi 5 cm x 5 cm di atas salah satu ujungnya tanpa tumpang tindih. Berapa luas totalnya dalam cm persegi?", 85.0);
    dekat("Sebuah taman berbentuk persegi panjang 20 m x 12 m dengan kolam persegi 4 m x 4 m di tengahnya. Berapa luas taman di luar kolam dalam meter persegi?", 224.0);
    dekat("Sebuah atap segitiga alasnya 10 m dan tingginya 4 m berdiri di atas dinding persegi panjang 10 m x 6 m. Berapa luas gabungan tampak depannya dalam meter persegi?", 80.0);
    dekat("Dua persegi masing-masing sisinya 7 cm dan 5 cm digabung tanpa tumpang tindih. Berapa luas gabungannya dalam cm persegi?", 74.0);
    dekat("Sebuah lantai persegi panjang 9 m x 6 m ditutup karpet persegi panjang 5 m x 4 m. Berapa meter persegi lantai yang tidak tertutup karpet?", 34.0);
    dekat("Sebuah bangun terdiri dari persegi panjang 15 cm x 8 cm dan segitiga alas 8 cm tinggi 6 cm menempel pada sisi lebarnya tanpa tumpang tindih. Berapa luas totalnya dalam cm persegi?", 144.0);
    dekat("Sebuah jendela persegi panjang 120 cm x 90 cm mempunyai kaca segitiga hias alas 40 cm tinggi 30 cm yang menutupi sebagian jendela. Berapa cm persegi luas jendela di luar segitiga hias itu?", 10_200.0);
    dekat("Tiga persegi panjang sama besar 6 cm x 4 cm disusun tanpa tumpang tindih. Berapa luas totalnya dalam cm persegi?", 72.0);
    dekat("Sebuah papan persegi sisi 14 cm dipotong lubang persegi panjang 6 cm x 4 cm. Berapa cm persegi luas papan tersisa?", 172.0);
    dekat(
        "Sebuah lingkaran berdiameter 20 cm. Dengan pi = 3,14, berapa kelilingnya dalam cm?",
        62.8,
    );
    dekat("Sebuah persegi panjang kelilingnya 46 cm dan panjangnya 14 cm. Berapa luasnya dalam cm persegi?", 126.0);
    // Varian umum.
    dekat("Sebuah taman persegi panjang 10 m x 8 m dengan kolam segitiga alas 4 m tinggi 3 m di tengahnya. Berapa luas taman di luar kolam dalam meter persegi?", 74.0);
    dekat("Empat persegi sama besar sisinya 3 cm digabung tanpa tumpang tindih. Berapa luas gabungannya dalam cm persegi?", 36.0);
    dekat("Sebuah persegi panjang kelilingnya 30 cm dan lebarnya 5 cm. Berapa luasnya dalam cm persegi?", 50.0);
    dekat(
        "Sebuah lingkaran berjari-jari 10 cm. Dengan pi = 3,14, berapa kelilingnya dalam cm?",
        62.8,
    );
}

#[test]
fn satuan_campuran_tambah_kurang_bagi() {
    dekat(
        "Berapa meter hasil 2 km 350 m ditambah 1 km 275 m?",
        3_625.0,
    );
    dekat(
        "Berapa gram hasil 3 kg 250 g dikurangi 1 kg 800 g?",
        1_450.0,
    );
    dekat(
        "Berapa menit hasil 2 jam 45 menit ditambah 1 jam 30 menit?",
        255.0,
    );
    dekat(
        "Berapa detik hasil 5 menit 20 detik dikurangi 2 menit 50 detik?",
        150.0,
    );
    dekat(
        "Berapa mililiter hasil 4 liter 250 ml ditambah 750 ml?",
        5_000.0,
    );
    dekat(
        "Berapa sentimeter hasil 3 m 40 cm ditambah 2 m 85 cm?",
        625.0,
    );
    dekat("Sebuah tali 6 m 30 cm dipotong menjadi 7 bagian sama panjang. Berapa cm panjang tiap potongan?", 90.0);
    dekat("Berapa hari hasil 3 minggu ditambah 5 hari?", 26.0);
    dekat(
        "Berapa bulan hasil 2 tahun 4 bulan ditambah 1 tahun 9 bulan?",
        49.0,
    );
    dekat("Berapa kg hasil 2 kuintal ditambah 75 kg?", 275.0);
    dekat(
        "Berapa meter persegi hasil 2 hektare ditambah 500 meter persegi?",
        20_500.0,
    );
    dekat("Berapa km per jam kecepatan 36 meter per detik?", 129.6);
    dekat(
        "Berapa liter hasil 3 meter kubik dikurangi 450 liter?",
        2_550.0,
    );
    // Varian umum.
    dekat(
        "Berapa detik hasil 1 jam 15 menit ditambah 45 menit?",
        7_200.0,
    );
    dekat("Berapa meter hasil 5 km dikurangi 1 km 250 m?", 3_750.0);
    dekat("Berapa gram hasil 2 kg ditambah 3 ons?", 2_300.0);
    dekat("Berapa meter per detik kecepatan 72 km per jam?", 20.0);
    dekat("Sebuah pita 4 m 80 cm dipotong menjadi 6 bagian sama panjang. Berapa cm panjang tiap potongan?", 80.0);
}

#[test]
fn cerita_tiga_langkah_umum() {
    dekat("Di aula ada 16 baris kursi, tiap baris 25 kursi. Sebanyak 40 kursi rusak, lalu kursi baik dibagi rata ke 9 ruangan. Berapa kursi tiap ruangan?", 40.0);
    dekat("Sebuah percetakan mencetak 12 rim kertas, tiap rim 500 lembar. Sebanyak 400 lembar terbuang, lalu sisanya dijilid menjadi buku berisi 140 lembar. Berapa buku yang terbentuk?", 40.0);
    dekat("Koperasi mempunyai 20 kotak susu, tiap kotak 36 bungkus. Sebanyak 80 bungkus kedaluwarsa, lalu sisanya dikirim sama banyak ke 16 warung. Berapa bungkus tiap warung?", 40.0);
    dekat("Sebuah bengkel menerima 26 ban dalam tiap hari selama 7 hari. Sebanyak 42 ban sudah terpasang, lalu sisanya disimpan sama banyak di 14 rak. Berapa ban tiap rak?", 10.0);
    dekat("Di perpustakaan keliling ada 11 rak, tiap rak 48 majalah. Sebanyak 88 majalah dipinjam, lalu sisanya dipindah sama banyak ke 22 kotak. Berapa majalah tiap kotak?", 20.0);
    dekat("Harga 5 meter kain adalah Rp150.000. Ibu membeli 8 meter kain yang sama, lalu membayar dengan uang Rp300.000. Berapa rupiah kembaliannya?", 60_000.0);
    dekat("Harga 4 kg beras adalah Rp56.000. Ayah membeli 9 kg beras yang sama, lalu membayar dengan uang Rp200.000. Berapa rupiah kembaliannya?", 74_000.0);
    dekat("Sebuah bus menempuh 180 km dalam 3 jam dengan kecepatan tetap. Berapa km jarak yang ditempuh dalam 7 jam, lalu ditambah 25 km lagi?", 445.0);
    dekat("Seorang penjahit membuat 24 baju dalam 4 hari dengan laju tetap. Berapa baju dibuat dalam 11 hari, lalu dikurangi 6 baju yang belum selesai?", 60.0);
    dekat("Tangki berisi 1.200 liter. Setiap hari dipakai 85 liter selama 6 hari, lalu diisi lagi 310 liter. Berapa liter isi tangki sekarang?", 1_000.0);
    dekat("Tabungan awal Rp450.000. Setiap minggu ditambah Rp75.000 selama 8 minggu, lalu diambil Rp125.000. Berapa rupiah tabungan sekarang?", 925_000.0);
    dekat("Sebuah kelas mengumpulkan Rp360.000 dari 24 siswa yang menyumbang sama besar. Jika 9 siswa lagi menyumbang sama besar, berapa rupiah total sumbangan sekarang?", 495_000.0);
    dekat("Sebuah truk mengangkut 45 kotak, tiap kotak 28 kg. Di gudang pertama diturunkan 430 kg dan di gudang kedua 365 kg. Berapa kg muatan tersisa?", 465.0);
    dekat("Andini membaca 23 halaman tiap hari selama 9 hari. Buku itu 320 halaman, lalu ia membaca lagi 41 halaman. Berapa halaman yang belum dibaca?", 72.0);
    // Varian umum.
    dekat("Harga 3 kg gula adalah Rp45.000. Ibu membeli 7 kg gula yang sama, lalu membayar dengan uang Rp200.000. Berapa rupiah kembaliannya?", 95_000.0);
    dekat("Sebuah tangki berisi 900 liter. Setiap hari dipakai 60 liter selama 5 hari, lalu diisi lagi 200 liter. Berapa liter isi tangki sekarang?", 800.0);
    dekat("Seorang pelari menempuh 40 km dalam 5 jam dengan kecepatan tetap. Berapa km jarak yang ditempuh dalam 9 jam, lalu dikurangi 2 km?", 70.0);
    dekat("Sebuah kelas mengumpulkan Rp240.000 dari 16 siswa yang menyumbang sama besar. Jika 4 siswa lagi menyumbang sama besar, berapa rupiah total sumbangan sekarang?", 300_000.0);
}

#[test]
fn bukan_soal_y2_tidak_ditelan() {
    // Perintah aplikasi dan soal kurang data tetap bukan
    // hitungan Y2 (boleh None, tidak boleh angka karangan
    // dari penafsir ini); diuji lewat jawaban yang wajar.
    for soal in ["naikkan volume suara 20 persen", "buka chrome"] {
        assert!(jawab_hitung(soal).is_none(), "{soal}");
    }
}
