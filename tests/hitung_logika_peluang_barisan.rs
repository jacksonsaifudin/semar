//! Logika sederhana, probabilitas sederhana, dan barisan
//! aritmetika/geometri. Varian nama/angka/redaksi dipakai
//! supaya penalarannya umum, bukan hafalan soal tertentu;
//! perintah aplikasi dan soal yang datanya kurang tidak
//! boleh ditelan.

use semar::hitung::{jawab_hitung, tampak_hitung};

fn jawaban(teks: &str) -> String {
    jawab_hitung(teks)
        .unwrap_or_else(|| panic!("{teks:?} harus terjawab lokal"))
        .jawaban
}

fn dekat(teks: &str, harap: f64) {
    let dapat = jawab_hitung(teks).map(|h| h.nilai);
    assert!(
        dapat.is_some_and(|v| (v - harap).abs() < 1e-9 * harap.abs().max(1.0)),
        "{teks:?} harus {harap}, dapat {dapat:?}"
    );
}

fn mengandung(teks: &str, potongan: &str) {
    let dapat = jawaban(teks);
    assert!(
        dapat.to_lowercase().contains(&potongan.to_lowercase()),
        "{teks:?} harus mengandung {potongan:?}, dapat {dapat:?}"
    );
}

fn tidak_dijawab(teks: &str) {
    assert!(jawab_hitung(teks).is_none(), "{teks:?} tidak boleh ditelan");
}

#[test]
fn silogisme_semua_sebagian_dan_negasi() {
    mengandung(
        "Semua kucing di rumah ini berwarna oranye. Milo adalah kucing di rumah ini. Apakah Milo berwarna oranye? Jawab dengan satu kata persetujuan atau penolakan.",
        "ya",
    );
    mengandung(
        "Tidak ada siswa di kelas ini yang memakai topi. Rani adalah siswa di kelas ini. Apakah Rani memakai topi?",
        "tidak",
    );
    mengandung(
        "Sebagian anjing berwarna cokelat. Bruno adalah anjing. Apakah pasti Bruno berwarna cokelat?",
        "tidak pasti",
    );
    mengandung(
        "Beberapa burung bisa berenang. Pingu adalah burung. Apakah mungkin Pingu bisa berenang?",
        "ya",
    );
    mengandung(
        "Tidak semua buah di pasar ini manis. Apakah pasti ada buah di pasar ini yang bukan manis?",
        "ya",
    );
    mengandung(
        "Bukan semua peserta memakai kaus merah. Apakah semua peserta memakai kaus merah?",
        "tidak",
    );
    // Kontraposisi: predikat berlawanan berarti bukan anggota.
    mengandung(
        "Semua anggota tim memakai jaket biru. Dodi tidak memakai jaket biru. Apakah Dodi anggota tim?",
        "tidak",
    );
    // Predikat yang sama tidak membuktikan keanggotaan.
    mengandung(
        "Semua anggota tim memakai jaket biru. Dodi memakai jaket biru. Apakah pasti Dodi anggota tim?",
        "tidak pasti",
    );
    // Predikat negatif pada premis semua.
    mengandung(
        "Semua ikan di akuarium ini tidak berwarna merah. Nila adalah ikan di akuarium ini. Apakah Nila berwarna merah?",
        "tidak",
    );
    mengandung(
        "Setiap segitiga sama sisi adalah bangun beraturan. ABC adalah segitiga sama sisi. Apakah ABC bangun beraturan?",
        "ya",
    );
    assert!(tampak_hitung(
        "Semua kucing di rumah ini berwarna oranye. Milo adalah kucing di rumah ini. Apakah Milo berwarna oranye?"
    ));
}

#[test]
fn jika_maka_ponens_tollens_dan_kekeliruan() {
    mengandung(
        "Jika bel berbunyi, pelajaran dimulai. Bel berbunyi. Apakah pelajaran dimulai menurut premis itu?",
        "ya",
    );
    mengandung(
        "Jika hujan turun, lapangan basah. Lapangan tidak basah. Apakah hujan turun menurut premis itu?",
        "tidak",
    );
    mengandung(
        "Jika sebuah bilangan habis dibagi 9, bilangan itu habis dibagi 3. Bilangan 54 habis dibagi 9. Apakah 54 habis dibagi 3?",
        "ya",
    );
    mengandung(
        "Jika hari ini Kamis, maka besok Jumat. Hari ini Kamis. Besok hari apa?",
        "jumat",
    );
    // Konvers dan invers tidak mengikuti premis.
    mengandung(
        "Jika hujan turun, jalanan basah. Jalanan basah. Apakah pasti hujan turun?",
        "tidak pasti",
    );
    mengandung(
        "Jika hujan turun, jalanan basah. Hujan tidak turun. Apakah pasti jalanan tidak basah?",
        "tidak pasti",
    );
    mengandung(
        "Apabila lampu merah menyala, kendaraan berhenti. Lampu merah menyala. Apakah kendaraan berhenti?",
        "ya",
    );
}

#[test]
fn eliminasi_pilihan_terbatas() {
    mengandung(
        "Sebuah laci hanya berisi pensil hitam atau pensil merah. Pensil yang diambil bukan hitam. Pensil itu berwarna apa?",
        "merah",
    );
    mengandung(
        "Sebuah pintu hanya bisa dibuka dengan kunci tembaga atau kunci besi. Kunci yang dipakai bukan tembaga dan pintu terbuka. Kunci apa yang dipakai?",
        "besi",
    );
    mengandung(
        "Semua buah di keranjang ini adalah apel atau pir. Buah yang diambil bukan apel. Buah apa itu?",
        "pir",
    );
    mengandung(
        "Kotak itu hanya berisi kelereng hijau, kelereng kuning, atau kelereng ungu. Kelereng yang diambil bukan hijau dan bukan kuning. Kelereng apa itu?",
        "ungu",
    );
}

#[test]
fn urutan_orang_dari_relasi() {
    mengandung(
        "Dewi lebih tinggi daripada Eka. Eka lebih tinggi daripada Fani. Siapa yang paling pendek di antara ketiganya?",
        "fani",
    );
    mengandung(
        "Gilang lebih tua daripada Hadi. Hadi lebih tua daripada Iwan. Joko lebih muda daripada Iwan. Siapa yang paling tua?",
        "gilang",
    );
    mengandung(
        "Kiki lebih cepat berlari daripada Lala. Lala lebih cepat daripada Maman. Nani lebih lambat daripada Maman. Siapa yang paling lambat?",
        "nani",
    );
    mengandung(
        "Dalam lomba, Oki finis sebelum Pita tetapi sesudah Qori. Siapa yang finis di tengah di antara ketiganya?",
        "oki",
    );
    mengandung(
        "Tiga bersaudara: Rara lahir sebelum Seno, dan Tio lahir sesudah Seno. Siapa anak tengahnya?",
        "seno",
    );
    mengandung(
        "Umar duduk di sebelah kiri Vera. Wati duduk di sebelah kanan Vera. Siapa yang duduk di tengah?",
        "vera",
    );
    mengandung(
        "Xena lebih berat daripada Yuda. Yuda lebih berat daripada Zaki. Siapa yang paling ringan?",
        "zaki",
    );
    mengandung(
        "Andi lebih tinggi daripada Budi. Budi lebih tinggi daripada Cici. Siapa yang lebih tinggi, Andi atau Cici?",
        "andi",
    );
    mengandung(
        "Kemarin adalah Kamis. Hari ini bukan Kamis dan bukan Sabtu. Hari ini hari apa?",
        "jumat",
    );
    mengandung(
        "Hari ini bukan Rabu dan bukan Kamis. Kemarin adalah Rabu. Hari ini hari apa?",
        "jumat",
    );
    mengandung(
        "Sebuah segitiga mempunyai dua sisi sama panjang dan satu sisi berbeda. Segitiga itu disebut segitiga apa?",
        "sama kaki",
    );
    mengandung(
        "Sebuah segitiga ketiga sisinya sama panjang. Segitiga itu disebut segitiga apa?",
        "sama sisi",
    );
}

#[test]
fn peluang_dadu_dan_koin() {
    mengandung(
        "Sebuah dadu adil dilempar sekali. Berapa peluang muncul mata 4? Jawab sebagai pecahan paling sederhana.",
        "1/6",
    );
    dekat(
        "Sebuah dadu adil dilempar sekali. Berapa peluang muncul mata 4?",
        1.0 / 6.0,
    );
    mengandung(
        "Sebuah dadu adil dilempar sekali. Berapa peluang muncul mata ganjil?",
        "1/2",
    );
    mengandung(
        "Sebuah dadu adil dilempar sekali. Berapa peluang muncul mata kurang dari 3?",
        "1/3",
    );
    mengandung(
        "Sebuah dadu adil dilempar sekali. Berapa peluang muncul mata bukan 2?",
        "5/6",
    );
    mengandung(
        "Sebuah dadu adil dilempar sekali. Berapa peluang muncul mata prima?",
        "1/2",
    );
    mengandung(
        "Sebuah dadu adil dilempar sekali. Berapa peluang muncul mata kelipatan 2?",
        "1/2",
    );
    mengandung(
        "Dua dadu adil dilempar bersamaan. Berapa peluang jumlah mata 7?",
        "1/6",
    );
    mengandung(
        "Dua dadu adil dilempar bersamaan. Berapa peluang keduanya mata genap?",
        "1/4",
    );
    mengandung(
        "Dua dadu adil dilempar bersamaan. Berapa peluang tepat satu mata 6?",
        "5/18",
    );
    mengandung(
        "Sebuah koin adil dilempar sekali. Berapa peluang muncul sisi gambar?",
        "1/2",
    );
    mengandung(
        "Dua koin adil dilempar bersamaan. Berapa peluang keduanya muncul sisi angka?",
        "1/4",
    );
    mengandung(
        "Tiga koin adil dilempar bersamaan. Berapa peluang tepat dua sisi gambar?",
        "3/8",
    );
    mengandung(
        "Dua koin adil dilempar bersamaan. Berapa peluang minimal satu sisi gambar?",
        "3/4",
    );
}

#[test]
fn peluang_kantong_kartu_roda_huruf_dan_persen() {
    mengandung(
        "Dalam kantong ada 5 bola hijau dan 5 bola kuning. Satu bola diambil acak. Berapa peluang bola hijau? Jawab sebagai pecahan paling sederhana.",
        "1/2",
    );
    mengandung(
        "Dalam kantong ada 6 kelereng merah dan 9 kelereng biru. Satu kelereng diambil acak. Berapa peluang kelereng biru?",
        "3/5",
    );
    mengandung(
        "Dalam kelas ada 15 siswa perempuan dan 10 siswa laki-laki. Satu siswa dipilih acak. Berapa peluang terpilih siswa perempuan?",
        "3/5",
    );
    mengandung(
        "Dalam toples ada 8 permen cokelat dan 12 permen susu. Satu permen diambil acak. Berapa peluang permen cokelat dalam persen?",
        "40%",
    );
    dekat(
        "Dalam toples ada 8 permen cokelat dan 12 permen susu. Satu permen diambil acak. Berapa peluang permen cokelat dalam persen?",
        40.0,
    );
    mengandung(
        "Dari kartu bernomor 1 sampai 12 diambil satu acak. Berapa peluang terambil kartu bernomor kelipatan 4?",
        "1/4",
    );
    mengandung(
        "Dari kartu bernomor 1 sampai 30 diambil satu acak. Berapa peluang terambil kartu bernomor prima?",
        "1/3",
    );
    mengandung(
        "Dari kartu bernomor 5 sampai 14 diambil satu acak. Berapa peluang terambil kartu bernomor genap?",
        "1/2",
    );
    mengandung(
        "Sebuah roda putar dibagi 10 bagian sama besar, 3 bagian berwarna perak. Berapa peluang berhenti di bagian perak?",
        "3/10",
    );
    mengandung(
        "Dari huruf pada kata MATEMATIKA diambil satu huruf acak. Berapa peluang terambil huruf A?",
        "3/10",
    );
    mengandung(
        "Dari setumpuk kartu remi diambil satu kartu acak. Berapa peluang terambil kartu hati?",
        "1/4",
    );
    mengandung(
        "Dalam kantong ada 4 bola merah, 3 bola biru, dan 3 bola hijau. Satu bola diambil acak. Berapa peluang bola merah atau biru?",
        "7/10",
    );
    mengandung(
        "Dalam kantong ada 4 bola merah dan 6 bola biru. Satu bola diambil acak. Berapa peluang bola bukan merah?",
        "3/5",
    );
}

#[test]
fn barisan_aritmetika_suku_dan_jumlah() {
    dekat(
        "Barisan aritmetika suku pertamanya 5 dan bedanya 6. Berapa suku ke-10?",
        59.0,
    );
    dekat(
        "Barisan aritmetika suku pertamanya 20 dan bedanya -4. Berapa suku ke-7?",
        -4.0,
    );
    dekat(
        "Barisan aritmetika suku pertama 3 dan beda 8. Berapa suku ke-15?",
        115.0,
    );
    dekat(
        "Berapa jumlah 12 suku pertama barisan aritmetika dengan suku pertama 4 dan beda 5?",
        378.0,
    );
    dekat(
        "Berapa jumlah 20 suku pertama barisan aritmetika dengan suku pertama 2 dan beda 3?",
        610.0,
    );
    dekat(
        "Suku ke-4 barisan aritmetika adalah 19 dan suku ke-9 adalah 44. Berapa beda barisannya?",
        5.0,
    );
    dekat(
        "Suku ke-3 barisan aritmetika adalah 11 dan suku ke-8 adalah 31. Berapa suku ke-12?",
        47.0,
    );
    dekat(
        "Barisan aritmetika 6, 11, 16, 21, ... Berapa suku ke-9?",
        46.0,
    );
    dekat(
        "Barisan aritmetika suku pertamanya empat dan bedanya tujuh. Berapa suku ke-12?",
        81.0,
    );
}

#[test]
fn barisan_geometri_suku_dan_jumlah() {
    dekat(
        "Barisan geometri suku pertamanya 2 dan rasionya 3. Berapa suku ke-7?",
        1458.0,
    );
    dekat(
        "Barisan geometri suku pertamanya 64 dan rasionya 0,5. Berapa suku ke-6?",
        2.0,
    );
    dekat(
        "Barisan geometri suku pertama 5 dan rasio 2. Berapa suku ke-9?",
        1280.0,
    );
    dekat(
        "Berapa jumlah 6 suku pertama barisan geometri dengan suku pertama 3 dan rasio 2?",
        189.0,
    );
    dekat(
        "Berapa jumlah 5 suku pertama barisan geometri dengan suku pertama 4 dan rasio 3?",
        484.0,
    );
    dekat(
        "Suku ke-2 barisan geometri adalah 18 dan suku ke-5 adalah 486, rasionya positif. Berapa rasio barisannya?",
        3.0,
    );
    dekat(
        "Suku ke-3 barisan geometri adalah 12 dan suku ke-6 adalah 96. Berapa suku ke-8?",
        384.0,
    );
    dekat(
        "Barisan geometri 3, 6, 12, 24, ... Berapa suku ke-8?",
        384.0,
    );
    dekat(
        "Barisan geometri suku pertamanya 81 dan rasionya 1/3. Berapa suku ke-5?",
        1.0,
    );
}

#[test]
fn bukan_pola_tidak_ditelan() {
    tidak_dijawab("buka aplikasi kalkulator");
    tidak_dijawab("semua berkas di folder ini tolong hapus");
    tidak_dijawab("jika hujan turun besok ingatkan aku");
    tidak_dijawab("berapa peluang menang lotre");
    tidak_dijawab("barisan aritmetika itu apa");
    tidak_dijawab("dalam kantong ada bola merah dan bola biru, berapa peluang bola merah");
    tidak_dijawab("siapa yang paling tinggi di kelas ini");
    tidak_dijawab("tulis barisan aritmetika suku pertama 4 beda 7 di catatan");
}
