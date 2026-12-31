//! Basis pengetahuan lokal SEMAR: tanya-jawab terkurasi yang
//! bisa dijawab tanpa internet dan tanpa API.
//!
//! Isinya fakta stabil dan bantuan pemakaian laptop/SEMAR
//! sendiri. Pencarian menggabungkan tumpang-tindih token
//! kanonik dan kemiripan vektor hashing semantik yang sudah
//! ada. Aturan kejujuran: hanya jawab bila kecocokan kuat dan
//! tunggal; selain itu None supaya otak lokal berkata jujur
//! belum tahu, bukan mengarang.

use crate::bahasa::{kanonik, kemiripan_token, token_kanonik};

/// Satu entri pengetahuan: kata kunci pemicu + jawaban.
pub struct Entri {
    pub kunci: &'static [&'static str],
    pub jawaban: &'static str,
}

const fn e(kunci: &'static [&'static str], jawaban: &'static str) -> Entri {
    Entri { kunci, jawaban }
}

/// Pengetahuan terkurasi. Jawaban singkat, siap diucapkan.
pub const PENGETAHUAN: &[Entri] = &[
    // SEMAR sendiri
    e(
        &["kabar", "semar"],
        "Kabar saya baik, Bos, otak lokal siap bekerja. Bos bagaimana?",
    ),
    e(
        &["semar", "apa"],
        "Saya SEMAR, asisten kontrol laptop Bos. Otak saya lokal di laptop ini; perintah Bos saya pahami dan jalankan sendiri, tanpa perlu internet.",
    ),
    e(
        &["siapa", "semar"],
        "Saya SEMAR, asisten kontrol laptop Bos. Otak saya lokal di laptop ini; perintah Bos saya pahami dan jalankan sendiri, tanpa perlu internet.",
    ),
    e(
        &["semar", "bisa", "apa"],
        "Saya bisa membuka dan menutup aplikasi, mengatur volume dan kecerahan, mencari berkas, mencatat, mengingatkan, menghitung, menjawab pertanyaan, dan menjalankan perintah berurutan, Bos. Sebutkan saja maunya.",
    ),
    e(
        &["cara", "pakai", "semar"],
        "Sebutkan perintah dengan bahasa biasa, Bos, misalnya 'buka chrome', 'kecilkan suara', atau 'ingatkan saya 10 menit lagi'. Bisa diketik di panel atau diucapkan.",
    ),
    e(
        &["semar", "internet"],
        "Tidak perlu, Bos. Otak saya lokal; internet hanya untuk upgrade kepintaran opsional bila Bos memasangnya.",
    ),
    e(
        &["upgrade", "kepintaran"],
        "Upgrade kepintaran itu opsional, Bos: kunci penyedia AI yang Bos tempel sekali di panel. Tanpa itu pun saya tetap bekerja dengan otak lokal; dengan itu, hal yang belum saya bisa akan diajarkan ke saya.",
    ),
    e(
        &["berhenti", "darurat"],
        "Tombol Berhenti Darurat menghentikan aksi baru sampai Bos menekan reset, Bos. Ucapkan 'berhenti' untuk berhenti seketika.",
    ),
    e(
        &["mode", "privasi"],
        "Mode privasi menutup pengiriman apa pun keluar laptop, Bos. Perintah lokal tetap jalan. Ucapkan 'mode privasi nyala' atau 'mode privasi mati'.",
    ),
    e(
        &["alias", "semar"],
        "Alias adalah nama panggilan perintah buatan Bos, misalnya 'kerjaan' untuk membuka aplikasi kerja. Buat dengan 'buat alias kerjaan adalah buka chrome', Bos.",
    ),
    e(
        &["ingat", "semar", "memori"],
        "Saya mengingat fakta yang Bos titipkan, misalnya 'ingat folder proyek adalah dokumen'. Tanya lagi dengan 'folder proyekku', Bos.",
    ),
    // Laptop / Windows umum
    e(
        &["screenshot", "cara"],
        "Ucapkan 'tangkap layar' atau 'screenshot', Bos, nanti saya ambilkan gambar layarnya.",
    ),
    e(
        &["apa", "screenshot"],
        "Screenshot adalah gambar tangkapan layar, Bos. Ucapkan 'tangkap layar' untuk mengambilnya.",
    ),
    e(
        &["kunci", "layar", "cara"],
        "Ucapkan 'kunci layar', Bos, atau tekan Windows+L di keyboard.",
    ),
    e(
        &["volume", "tidak", "bunyi"],
        "Coba ucapkan 'nyalakan suara' lalu 'naikkan volume', Bos. Bila masih diam, periksa perangkat keluaran suara di pengaturan.",
    ),
    e(
        &["wifi", "putus"],
        "Coba matikan lalu nyalakan Wi-Fi di pengaturan, Bos, atau dekatkan laptop ke router. Saya bisa bukakan pengaturannya: ucapkan 'buka pengaturan'.",
    ),
    e(
        &["laptop", "lambat"],
        "Penyebab umum laptop lambat: aplikasi latar terlalu banyak, penyimpanan penuh, atau pembaruan berjalan, Bos. Ucapkan 'daftar jendela' untuk melihat yang terbuka.",
    ),
    e(
        &["baterai", "awet"],
        "Supaya baterai awet: turunkan kecerahan, tutup aplikasi berat yang tidak dipakai, dan aktifkan mode hemat baterai, Bos.",
    ),
    e(
        &["folder", "unduhan"],
        "Folder unduhan adalah tempat berkas hasil unduhan browser tersimpan, Bos. Ucapkan 'buka folder unduhan' untuk melihatnya.",
    ),
    e(
        &["tab", "browser"],
        "Tab adalah halaman-halaman terbuka di dalam satu jendela browser, Bos. Ucapkan 'pindah tab berikutnya' atau 'tutup tab'.",
    ),
    e(
        &["salin", "tempel"],
        "Salin itu Ctrl+C dan tempel itu Ctrl+V, Bos. Saya juga bisa menyalin judul atau alamat tab yang sedang terbuka.",
    ),
    e(
        &["kata", "sandi", "kuat"],
        "Kata sandi kuat itu panjang, campuran huruf angka simbol, dan berbeda tiap akun, Bos. Jangan pakai tanggal lahir.",
    ),
    e(
        &["virus", "komputer"],
        "Tanda komputer kena virus: tiba-tiba lambat, muncul iklan aneh, atau program tak dikenal jalan sendiri, Bos. Jalankan pemindaian antivirus bawaan Windows.",
    ),
    e(
        &["backup", "cadangan"],
        "Cadangan adalah salinan berkas penting di tempat lain, Bos, supaya tidak hilang bila laptop rusak. Simpan di drive eksternal atau penyimpanan awan.",
    ),
    // Sains dasar stabil
    e(&["planet", "terkenal", "cincin"], "Planet yang terkenal dengan cincin besarnya adalah Saturnus, Bos."),
    e(&["organ", "menyaring", "darah"], "Organ yang menyaring darah dan membuat urine adalah ginjal, Bos."),
    e(&["tulang", "terpanjang"], "Tulang terpanjang pada tubuh manusia adalah tulang paha atau femur, Bos."),
    e(&["ph", "netral"], "Nilai pH larutan netral pada suhu ruang adalah 7, Bos."),
    e(&["planet", "terdekat", "matahari"], "Planet terdekat dari Matahari adalah Merkurius, Bos."),
    e(&["planet", "terbesar"], "Planet terbesar di tata surya adalah Jupiter, Bos."),
    e(&["gas", "pernapasan"], "Gas yang dibutuhkan manusia untuk bernapas adalah oksigen, Bos."),
    e(&["organ", "memompa", "darah"], "Organ yang memompa darah ke seluruh tubuh adalah jantung, Bos."),
    e(&["satelit", "alami", "bumi"], "Satelit alami Bumi adalah Bulan, Bos."),
    e(&["rumus", "kimia", "air"], "Rumus kimia air adalah H2O, Bos."),
    e(&["kaki", "laba"], "Laba-laba mempunyai 8 kaki, Bos."),
    e(&["zat", "hijau", "daun"], "Zat hijau daun yang menangkap cahaya matahari adalah klorofil, Bos."),
    e(&["sungai", "terpanjang", "indonesia"], "Sungai terpanjang di Indonesia adalah Sungai Kapuas, Bos."),
    e(&["jumlah", "benua"], "Menurut pembagian umum ada 7 benua di dunia, Bos."),
    e(&["proses", "tumbuhan", "makanan"], "Proses tumbuhan membuat makanan disebut fotosintesis, Bos."),
    e(&["gaya", "menarik", "bumi"], "Gaya yang menarik benda ke bumi adalah gravitasi, Bos."),
    e(&["warna", "pelangi"], "Pelangi mempunyai 7 warna, Bos."),
    e(&["titik", "beku", "air"], "Titik beku air adalah 0 derajat Celsius, Bos."),
    e(&["sisi", "kubus"], "Kubus mempunyai 6 sisi, Bos."),
    e(&["planet", "merah"], "Planet merah adalah Mars, Bos."),
    e(&["jumlah", "planet", "tata", "surya"], "Ada 8 planet di tata surya, Bos."),
    e(&["kaki", "serangga"], "Serangga mempunyai 6 kaki, Bos."),
    e(&["roda", "sepeda"], "Sepeda mempunyai 2 roda, Bos."),
    e(&["hewan", "tercepat", "darat"], "Hewan tercepat di darat adalah cheetah atau citah, Bos."),
    e(&["kaki", "kucing"], "Kucing mempunyai 4 kaki, Bos."),
    e(&["organ", "bernapas", "ikan"], "Organ untuk bernapas pada ikan adalah insang, Bos."),
    e(&["kaki", "ayam"], "Ayam mempunyai 2 kaki, Bos."),
    e(&["proses", "air", "uap"], "Proses air berubah menjadi uap disebut penguapan atau evaporasi, Bos."),
    e(&["jumlah", "hari", "setahun"], "Setahun biasa mempunyai 365 hari, Bos."),
    e(&["hari", "tahun", "kabisat"], "Tahun kabisat mempunyai 366 hari, Bos."),
    e(&["hari", "kabisat"], "Tahun kabisat mempunyai 366 hari, Bos."),
    e(&["alat", "mengukur", "suhu"], "Alat untuk mengukur suhu adalah termometer, Bos."),
    e(&["kaki", "semut"], "Semut mempunyai 6 kaki, Bos."),
    e(&["alat", "mengukur", "berat"], "Alat untuk mengukur berat adalah timbangan, Bos."),
    e(&["kaki", "kupu"], "Kupu-kupu mempunyai 6 kaki, Bos."),
    e(&["alat", "melihat", "kecil"], "Alat untuk melihat benda sangat kecil adalah mikroskop, Bos."),
    e(&["kaki", "belalang"], "Belalang mempunyai 6 kaki, Bos."),
    e(&["alat", "melihat", "bintang"], "Alat untuk melihat bintang adalah teleskop, Bos."),
    e(&["kaki", "nyamuk"], "Nyamuk mempunyai 6 kaki, Bos."),
    e(&["alat", "mengukur", "waktu"], "Alat untuk mengukur waktu adalah jam atau stopwatch, Bos."),
    e(&["alat", "mengukur", "panjang"], "Alat untuk mengukur panjang adalah penggaris atau meteran, Bos."),
    e(&["alat", "mengukur", "kecepatan", "angin"], "Alat untuk mengukur kecepatan angin adalah anemometer, Bos."),
    e(&["alat", "mengukur", "tekanan", "udara"], "Alat untuk mengukur tekanan udara adalah barometer, Bos."),
    e(&["alat", "mengukur", "curah", "hujan"], "Alat untuk mengukur curah hujan adalah ombrometer atau penakar hujan, Bos."),
    e(&["alat", "mengukur", "kelembapan"], "Alat untuk mengukur kelembapan udara adalah higrometer, Bos."),
    e(&["alat", "mengukur", "gempa"], "Alat untuk mengukur gempa bumi adalah seismograf, Bos."),
    e(&["alat", "mengukur", "arah", "angin"], "Alat untuk mengukur arah angin adalah anemoskop atau penunjuk arah angin, Bos."),
    e(&["alat", "mengukur", "intensitas", "cahaya"], "Alat untuk mengukur intensitas cahaya adalah lux meter atau light meter, Bos."),
    e(&["alat", "mengukur", "gula", "darah"], "Alat untuk mengukur kadar gula darah adalah glukometer, Bos."),
    e(&["alat", "mengukur", "tekanan", "darah"], "Alat untuk mengukur tekanan darah adalah tensimeter atau sfigmomanometer, Bos."),
    e(&["alat", "mengukur", "volume", "cairan"], "Alat untuk mengukur volume cairan adalah gelas ukur, Bos."),
    e(&["alat", "mengukur", "massa"], "Alat untuk mengukur massa benda adalah neraca atau timbangan, Bos."),
    e(&["alat", "mengukur", "arus", "listrik"], "Alat untuk mengukur arus listrik adalah amperemeter, Bos."),
    e(&["alat", "mengukur", "tegangan", "listrik"], "Alat untuk mengukur tegangan listrik adalah voltmeter, Bos."),
    // Indonesia / umum stabil
    e(
        &["ibukota", "indonesia"],
        "Ibukota Indonesia adalah Jakarta, Bos.",
    ),
    e(
        &["presiden", "pertama", "indonesia"],
        "Presiden pertama Indonesia adalah Ir. Soekarno, Bos.",
    ),
    e(
        &["proklamasi", "kemerdekaan"],
        "Proklamasi kemerdekaan Indonesia dibacakan 17 Agustus 1945, Bos.",
    ),
    e(
        &["pulau", "terbesar", "indonesia"],
        "Pulau terbesar di Indonesia adalah Kalimantan, Bos.",
    ),
    e(
        &["jumlah", "pulau", "besar", "indonesia"],
        "Pulau besar utama di Indonesia ada 5, Bos: Sumatra, Jawa, Kalimantan, Sulawesi, dan Papua.",
    ),
    e(
        &["berapa", "pulau", "besar", "indonesia"],
        "Pulau besar utama di Indonesia ada 5, Bos: Sumatra, Jawa, Kalimantan, Sulawesi, dan Papua.",
    ),
    e(
        &["gunung", "tertinggi", "indonesia"],
        "Gunung tertinggi di Indonesia adalah Puncak Jaya di Papua, Bos.",
    ),
    e(
        &["mata", "uang", "indonesia"],
        "Mata uang Indonesia adalah rupiah, Bos.",
    ),
    e(
        &["bahasa", "resmi", "indonesia"],
        "Bahasa resmi Indonesia adalah bahasa Indonesia, Bos.",
    ),
    e(
        &["hari", "kemerdekaan"],
        "Hari kemerdekaan Indonesia diperingati tiap 17 Agustus, Bos.",
    ),
    e(
        &["pancasila", "berapa", "sila"],
        "Pancasila ada 5 sila, Bos.",
    ),
    e(
        &["jumlah", "sila", "pancasila"],
        "Pancasila ada 5 sila, Bos.",
    ),
    e(
        &["sila", "pertama", "pancasila"],
        "Sila pertama Pancasila adalah Ketuhanan Yang Maha Esa, Bos.",
    ),
    e(
        &["planet", "terdekat", "matahari"],
        "Planet terdekat dari Matahari adalah Merkurius, Bos.",
    ),
    e(
        &["planet", "terbesar"],
        "Planet terbesar di tata surya adalah Jupiter, Bos.",
    ),
    e(
        &["air", "mendidih", "suhu"],
        "Air mendidih pada 100 derajat Celsius di permukaan laut, Bos.",
    ),
    e(
        &["kecepatan", "cahaya"],
        "Kecepatan cahaya sekitar 300.000 kilometer per detik, Bos.",
    ),
    e(&["pi", "lingkaran"], "Nilai pi sekitar 3,14159, Bos."),
    e(
        &["satu", "tahun", "hari"],
        "Satu tahun ada 365 hari, dan 366 hari pada tahun kabisat, Bos.",
    ),
    e(&["satu", "jam", "menit"], "Satu jam ada 60 menit, Bos."),
    e(&["satu", "menit", "detik"], "Satu menit ada 60 detik, Bos."),
    e(
        &["warna", "primer"],
        "Warna primer cahaya adalah merah, hijau, dan biru, Bos.",
    ),
    e(
        &["hewan", "terbesar", "dunia"],
        "Hewan terbesar di dunia adalah paus biru, Bos.",
    ),
    e(
        &["benua", "terbesar"],
        "Benua terbesar di dunia adalah Asia, Bos.",
    ),
    e(
        &["samudra", "terluas"],
        "Samudra terluas adalah Samudra Pasifik, Bos.",
    ),
    e(
        &["sungai", "terpanjang", "dunia"],
        "Sungai terpanjang di dunia umumnya disebut Nil, Bos.",
    ),
    // Indonesia dasar + sains + sejarah stabil
    e(
        &["jumlah", "provinsi", "indonesia"],
        "Indonesia punya 38 provinsi, Bos.",
    ),
    e(
        &["provinsi", "indonesia", "berapa"],
        "Indonesia punya 38 provinsi, Bos.",
    ),
    e(
        &["presiden", "indonesia", "sekarang"],
        "Presiden Indonesia saat ini Prabowo Subianto, Bos, sejak 20 Oktober 2024.",
    ),
    e(
        &["wakil", "presiden", "indonesia"],
        "Wakil Presiden Indonesia saat ini Gibran Rakabuming Raka, Bos.",
    ),
    e(
        &["ibukota", "jawa", "tengah"],
        "Ibukota Jawa Tengah adalah Semarang, Bos.",
    ),
    e(
        &["ibukota", "jawa", "barat"],
        "Ibukota Jawa Barat adalah Bandung, Bos.",
    ),
    e(
        &["ibukota", "jawa", "timur"],
        "Ibukota Jawa Timur adalah Surabaya, Bos.",
    ),
    e(&["ibukota", "bali"], "Ibukota Bali adalah Denpasar, Bos."),
    e(
        &["suku", "terbesar", "indonesia"],
        "Suku terbesar di Indonesia adalah suku Jawa, Bos.",
    ),
    e(
        &["agama", "terbesar", "indonesia"],
        "Agama dengan pemeluk terbanyak di Indonesia adalah Islam, Bos.",
    ),
    e(
        &["penemu", "relativitas"],
        "Teori relativitas umum dikemukakan Albert Einstein, Bos, pada 1915.",
    ),
    e(
        &["penemu", "lampu", "pijar"],
        "Lampu pijar praktis dikembangkan Thomas Alva Edison, Bos.",
    ),
    e(
        &["penemu", "telepon"],
        "Telepon dipatenkan Alexander Graham Bell, Bos.",
    ),
    e(
        &["penemu", "telepon", "genggam"],
        "Telepon genggam pertama dikembangkan Martin Cooper dari Motorola, Bos, dan dipamerkan pada 1973.",
    ),
    e(
        &["penemu", "gravitasi"],
        "Hukum gravitasi dirumuskan Isaac Newton, Bos.",
    ),
    e(&["planet", "merah"], "Planet merah adalah Mars, Bos."),
    e(
        &["planet", "cincin"],
        "Planet bercincin paling terkenal adalah Saturnus, Bos.",
    ),
    e(
        &["bintang", "terdekat", "bumi"],
        "Bintang terdekat dari Bumi adalah Matahari, Bos.",
    ),
    e(
        &["bulan", "mengelilingi", "bumi"],
        "Bulan mengelilingi Bumi sekitar 27,3 hari sekali, Bos.",
    ),
    e(
        &["bumi", "mengelilingi", "matahari"],
        "Bumi mengelilingi Matahari sekitar 365,25 hari sekali, Bos.",
    ),
    e(
        &["rumus", "air", "kimia"],
        "Rumus kimia air adalah H2O, Bos.",
    ),
    e(
        &["gas", "pernapasan"],
        "Gas yang kita hirup untuk bernapas adalah oksigen, Bos.",
    ),
    e(
        &["tumbuhan", "fotosintesis"],
        "Fotosintesis adalah cara tumbuhan membuat makanan dari cahaya matahari, air, dan karbon dioksida, Bos.",
    ),
    e(
        &["perang", "dunia", "kedua", "berakhir"],
        "Perang Dunia II berakhir pada 1945, Bos.",
    ),
    e(
        &["manusia", "pertama", "bulan"],
        "Manusia pertama yang menginjak Bulan adalah Neil Armstrong, Bos, pada 1969.",
    ),
    e(
        &["benua", "terkecil"],
        "Benua terkecil adalah Australia, Bos.",
    ),
    e(
        &["negara", "terbesar", "dunia"],
        "Negara terbesar di dunia adalah Rusia, Bos.",
    ),
    e(
        &["negara", "terpadat", "penduduk"],
        "Negara berpenduduk terbanyak saat ini India, Bos.",
    ),
    e(
        &["bahasa", "terbanyak", "penutur"],
        "Bahasa dengan penutur asli terbanyak adalah Mandarin, Bos.",
    ),
    // Panduan laptop umum
    e(
        &["cara", "matikan", "laptop"],
        "Cara mematikan laptop yang benar: simpan dulu pekerjaan Bos, tutup aplikasi, lalu ucapkan 'matikan laptop' ke saya atau pakai menu Start lalu Shut down. Jangan cabut baterai/adaptor saat laptop menyala, Bos.",
    ),
    e(
        &["matikan", "laptop", "benar"],
        "Cara mematikan laptop yang benar: simpan dulu pekerjaan Bos, tutup aplikasi, lalu ucapkan 'matikan laptop' ke saya atau pakai menu Start lalu Shut down, Bos.",
    ),
    e(
        &["wifi", "nyambung"],
        "Kalau Wi-Fi tidak nyambung: matikan lalu nyalakan Wi-Fi di pengaturan, lupakan jaringan lalu sambungkan ulang, dekatkan laptop ke router, dan restart router bila perlu, Bos. Ucapkan 'buka pengaturan' nanti saya bukakan.",
    ),
    e(
        &["wifi", "tidak", "terhubung"],
        "Kalau Wi-Fi tidak terhubung: matikan lalu nyalakan Wi-Fi di pengaturan, lupakan jaringan lalu sambungkan ulang, dan dekatkan laptop ke router, Bos.",
    ),
    // Kunci "buka"/"tutup" adalah bentuk kanonik
    // menyalakan/mematikan (lihat SINONIM di bahasa.rs).
    e(
        &["cara", "buka", "wifi"],
        "Cara menyalakan Wi-Fi yang benar: buka Pengaturan, masuk ke Jaringan dan internet, pilih Wi-Fi, lalu aktifkan sakelar Wi-Fi dan pilih jaringannya, Bos. Ucapkan 'pengaturan wifi', nanti saya bukakan halamannya.",
    ),
    e(
        &["buka", "wifi", "benar"],
        "Cara menyalakan Wi-Fi yang benar: buka Pengaturan, masuk ke Jaringan dan internet, pilih Wi-Fi, lalu aktifkan sakelar Wi-Fi dan pilih jaringannya, Bos. Ucapkan 'pengaturan wifi', nanti saya bukakan halamannya.",
    ),
    e(
        &["cara", "tutup", "wifi"],
        "Cara mematikan Wi-Fi: buka Pengaturan, masuk ke Jaringan dan internet, pilih Wi-Fi, lalu nonaktifkan sakelar Wi-Fi, Bos. Ucapkan 'pengaturan wifi', nanti saya bukakan halamannya.",
    ),
    e(
        &["mars", "planet"],
        "Mars adalah planet keempat dari Matahari, Bos, dikenal sebagai planet merah.",
    ),
    e(
        &["internet", "tidak", "nyambung"],
        "Kalau internet tidak nyambung: periksa Wi-Fi tersambung ke jaringan yang benar, restart router, lalu coba lagi, Bos.",
    ),
    e(
        &["laptop", "panas"],
        "Laptop panas biasanya karena ventilasi tertutup debu atau aplikasi berat berjalan, Bos. Pakai di permukaan keras yang rata, tutup aplikasi berat, dan bersihkan kipas bila perlu.",
    ),
    e(
        &["layar", "hitam", "laptop"],
        "Layar hitam tapi laptop menyala: coba naikkan kecerahan, tekan tombol daya sekali sebentar, atau sambungkan ke monitor lain untuk memastikan, Bos.",
    ),
    e(
        &["baterai", "cepat", "habis"],
        "Baterai cepat habis biasanya karena kecerahan tinggi dan aplikasi latar banyak, Bos. Turunkan kecerahan dan tutup aplikasi yang tidak dipakai.",
    ),
    e(
        &["penyimpanan", "penuh"],
        "Penyimpanan penuh: hapus berkas unduhan lama, kosongkan tempat sampah, dan pindahkan berkas besar ke drive eksternal, Bos. Ucapkan 'buka folder unduhan' untuk mulai.",
    ),
    e(
        &["aplikasi", "macet", "hang"],
        "Aplikasi macet: tunggu sebentar, lalu tutup paksa lewat Pengelola Tugas (Ctrl+Shift+Esc), Bos. Saya juga bisa menutup aplikasinya bila Bos sebutkan namanya.",
    ),
    // Kesehatan & keseharian (umum, bukan nasihat medis pribadi)
    e(
        &["minum", "air", "sehari"],
        "Umumnya orang dewasa dianjurkan minum sekitar 2 liter air sehari, Bos, menyesuaikan aktivitas dan cuaca.",
    ),
    e(
        &["tidur", "cukup", "jam"],
        "Orang dewasa umumnya butuh tidur 7 sampai 9 jam semalam, Bos.",
    ),
    // Bantuan antitesis: arah dan bingkai yang sering tertukar
    e(
        &["cara", "ganti", "nama", "berkas"],
        "Ucapkan 'ganti nama laporan.pdf menjadi arsip.pdf', Bos: nama lama dan nama baru dua-duanya disebut persis. Itu berbeda dari menghapus, berkasnya tetap ada.",
    ),
    e(
        &["cara", "hapus", "berkas"],
        "Ucapkan 'hapus berkas laporan.pdf', Bos. Berkasnya hilang; bila hanya mau mengganti namanya, ucapkan 'ganti nama ... menjadi ...'.",
    ),
    e(
        &["beda", "ganti", "nama", "hapus"],
        "Ganti nama hanya mengubah nama berkas, isinya tetap ada, Bos. Hapus menghilangkan berkasnya. Sebutkan yang Bos mau persis, langsung saya jalankan.",
    ),
    e(
        &["cara", "naik", "volume"],
        "Ucapkan 'besarkan volume' atau 'atur volume ke 70 persen', Bos.",
    ),
    e(
        &["cara", "turun", "volume"],
        "Ucapkan 'kecilkan volume' atau 'atur volume ke 30 persen', Bos.",
    ),
    e(
        &["cara", "buka", "privasi"],
        "Ucapkan 'mode privasi nyala', Bos. Sesudah itu tidak ada yang dikirim keluar laptop; perintah lokal tetap jalan.",
    ),
    e(
        &["cara", "tutup", "privasi"],
        "Ucapkan 'mode privasi mati', Bos. Sesudah itu guru kepintaran opsional bisa dipanggil lagi bila Bos memasangnya.",
    ),
    e(
        &["apa", "jangan", "ganggu"],
        "Mode jangan ganggu menahan notifikasi selama waktu yang Bos tentukan, Bos. Ucapkan misalnya 'aktifkan jangan ganggu 30 menit'.",
    ),
    e(
        &["cara", "buat", "pengingat"],
        "Ucapkan misalnya 'ingatkan saya 10 menit lagi untuk minum obat', Bos. Saya jadwalkan dan bunyikan pada waktunya.",
    ),
    e(
        &["klasifikasi", "semar"],
        "Saya punya penafsir intent lokal kecil di laptop ini, Bos. Ia hanya dipakai sesudah pola perintah biasa gagal dan hanya bila sangat yakin; selebihnya saya jawab jujur atau minta guru opsional mengajari.",
    ),
    e(
        &["memori", "episodik", "semar"],
        "Saya mencatat perintah Bos yang sudah berhasil dalam bentuk termasker di laptop ini saja, Bos, supaya bisa mengulangi yang tadi dan mengingat kesukaan slot opsional. Isi catatan dan kueri Bos tidak disimpan mentah dan tidak pernah dikirim keluar.",
    ),
    e(
        &["cara", "lupakan", "episode"],
        "Ucapkan 'lupakan episode terakhir', Bos, nanti catatan perintah terakhir saya hapus fisik dari memori lokal.",
    ),
    // Ibukota provinsi (fakta stabil)
    e(&["ibukota", "aceh"], "Ibukota Aceh adalah Banda Aceh, Bos."),
    e(
        &["ibukota", "sumatera", "utara"],
        "Ibukota Sumatera Utara adalah Medan, Bos.",
    ),
    e(&["ibukota", "riau"], "Ibukota Riau adalah Pekanbaru, Bos."),
    e(
        &["ibukota", "lampung"],
        "Ibukota Lampung adalah Bandar Lampung, Bos.",
    ),
    e(&["ibukota", "banten"], "Ibukota Banten adalah Serang, Bos."),
    e(
        &["ibukota", "yogyakarta"],
        "Ibukota Daerah Istimewa Yogyakarta adalah Yogyakarta, Bos.",
    ),
    e(
        &["ibukota", "kalimantan", "timur"],
        "Ibukota Kalimantan Timur adalah Samarinda, Bos.",
    ),
    e(
        &["ibukota", "sulawesi", "selatan"],
        "Ibukota Sulawesi Selatan adalah Makassar, Bos.",
    ),
    e(
        &["ibukota", "nusa", "tenggara", "barat"],
        "Ibukota Nusa Tenggara Barat adalah Mataram, Bos.",
    ),
    e(&["ibukota", "maluku"], "Ibukota Maluku adalah Ambon, Bos."),
    e(
        &["ibukota", "papua", "barat"],
        "Ibukota Papua Barat adalah Manokwari, Bos.",
    ),
    e(&["ibukota", "papua"], "Ibukota Papua adalah Jayapura, Bos."),
    e(
        &["ibukota", "papua", "barat", "daya"],
        "Ibukota Papua Barat Daya adalah Sorong, Bos.",
    ),
    e(
        &["ibukota", "papua", "pegunungan"],
        "Ibukota Papua Pegunungan adalah Wamena, Bos.",
    ),
    e(
        &["ibukota", "papua", "selatan"],
        "Ibukota Papua Selatan adalah Merauke, Bos.",
    ),
    e(
        &["ibukota", "papua", "tengah"],
        "Ibukota Papua Tengah adalah Nabire, Bos.",
    ),
    e(
        &["ibukota", "kalimantan", "utara"],
        "Ibukota Kalimantan Utara adalah Tanjung Selor, Bos.",
    ),
    // Sains dan keseharian stabil
    e(
        &["rumus", "luas", "lingkaran"],
        "Luas lingkaran adalah pi dikali jari-jari kuadrat, Bos.",
    ),
    e(
        &["rumus", "keliling", "lingkaran"],
        "Keliling lingkaran adalah dua dikali pi dikali jari-jari, Bos.",
    ),
    e(
        &["satu", "kilometer", "meter"],
        "Satu kilometer ada 1.000 meter, Bos.",
    ),
    e(
        &["satu", "kilogram", "gram"],
        "Satu kilogram ada 1.000 gram, Bos.",
    ),
    e(
        &["titik", "beku", "air"],
        "Air membeku pada 0 derajat Celsius di permukaan laut, Bos.",
    ),
    e(
        &["mata", "lelah", "layar"],
        "Istirahatkan mata tiap 20 menit dengan melihat jauh sekitar 20 detik, Bos, dan atur kecerahan layar senyaman mungkin.",
    ),
];

/// Skor kecocokan pertanyaan ke satu entri: fraksi kata kunci
/// yang hadir + kemiripan token.
fn skor(pertanyaan_token: &[String], entri: &Entri) -> f64 {
    if entri.kunci.is_empty() {
        return 0.0;
    }
    let kunci_token: Vec<String> = entri.kunci.iter().map(|s| kanonik(s)).collect();
    let hadir = kunci_token
        .iter()
        .filter(|k| pertanyaan_token.iter().any(|t| t == *k))
        .count();
    let fraksi = hadir as f64 / entri.kunci.len() as f64;
    fraksi * 0.8 + kemiripan_token(pertanyaan_token, &kunci_token) * 0.2
}

/// Penanda pengubah yang mengubah jawaban entri dasar:
/// sebelum/sesudah, ordinal sesudah superlatif atau
/// presiden, bukan, lama/dulu, darat pada hewan terbesar,
/// bercincin pada planet terbesar, "yang ..." berkualifikasi
/// lain, dan tanya ukuran (berapa meter) pada gunung
/// tertinggi. Tanpa entri spesifik untuk kualifikasi itu,
/// pertanyaan wajib naik ke Otak AI (None), bukan dijawab
/// entri tetangganya yang kualifikasinya dibuang.
fn ada_kualifikasi_tak_terjawab(teks: &str) -> bool {
    let lower = rendah(teks);
    let tokens = kata_kata(teks);
    let ada = |k: &str| tokens.iter().any(|t| t == k);
    let superlatif = tokens.iter().any(|t| {
        matches!(
            t.as_str(),
            "terbesar"
                | "tertinggi"
                | "terpanjang"
                | "terluas"
                | "terpadat"
                | "tercepat"
                | "terkecil"
                | "terberat"
                | "terdalam"
        )
    });
    // Urutan waktu: presiden/ibu kota/mata uang sebelum
    // atau sesudah X bukan yang sekarang.
    if ada("sebelum")
        || ada("sesudah")
        || ada("sebelumnya")
        || ada("sesudahnya")
        || ada("terdahulu")
    {
        return true;
    }
    if (ada("lama") || ada("dulu"))
        && (lower.contains("ibu kota")
            || ada("ibukota")
            || ada("presiden")
            || lower.contains("mata uang"))
    {
        return true;
    }
    // Ordinal: superlatif kedua/ketiga/... dan presiden
    // selain yang pertama tidak ada entri spesifiknya.
    let ordinal = tokens.iter().any(|t| {
        matches!(
            t.as_str(),
            "kedua"
                | "ketiga"
                | "keempat"
                | "kelima"
                | "keenam"
                | "ketujuh"
                | "kedelapan"
                | "kesembilan"
                | "kesepuluh"
        )
    });
    if ordinal && (superlatif || ada("presiden")) {
        return true;
    }
    // Negasi superlatif: "planet yang bukan terbesar"
    // bukan Jupiter.
    if ada("bukan") && superlatif {
        return true;
    }
    // Kualifikasi habitat/bentuk yang mengubah pemenang.
    if ada("darat") && (ada("terbesar") || ada("terberat")) {
        return true;
    }
    if ada("bercincin") && ada("terbesar") {
        return true;
    }
    // Tanya ukuran, bukan nama: "gunung tertinggi berapa
    // meter" wajib angka meternya atau None.
    if ada("gunung")
        && ada("tertinggi")
        && (lower.contains("berapa meter")
            || lower.contains("berapa tinggi")
            || lower.contains("tingginya berapa")
            || ada("ketinggiannya"))
    {
        return true;
    }
    // "yang ..." dengan kualifikasi isi lain sesudah
    // superlatif ("terbesar yang bercincin", "terbesar
    // yang hidup di darat"); "yang ada di Indonesia/dunia"
    // adalah cakupan biasa, bukan kualifikasi baru.
    if superlatif {
        if let Some(pos) = tokens.iter().position(|t| t == "yang") {
            let ekor = &tokens[pos + 1..];
            if ekor.iter().any(|t| {
                !matches!(
                    t.as_str(),
                    "ada"
                        | "di"
                        | "dunia"
                        | "indonesia"
                        | "tata"
                        | "surya"
                        | "pernah"
                        | "apa"
                        | "siapa"
                        | "mana"
                )
            }) {
                return true;
            }
        }
    }

    // --- Kualifikasi spesifik yang tidak disebut entri dasar:
    // tahun tertentu, ordinal ke-N, pengecualian "selain",
    // medium/keadaan, pencipta, dan suhu tertentu mengubah
    // jawaban, jadi naik ke guru (None), bukan entri tetangga.
    let ada_angka = tokens.iter().any(|t| t.chars().any(|c| c.is_ascii_digit()));
    let tahun_tertentu = tokens.iter().any(|t| {
        t.len() == 4
            && t.chars().all(|c| c.is_ascii_digit())
            && t.parse::<i64>().is_ok_and(|y| (1000..=2999).contains(&y))
    }) || (ada("tahun") && ada_angka);
    let topik_berubah_waktu = ada("presiden")
        || ada("provinsi")
        || ada("ibukota")
        || lower.contains("ibu kota")
        || lower.contains("mata uang")
        || ada("gubernur")
        || ada("walikota")
        || ada("bupati")
        || ada("menteri")
        || ada("raja")
        || ada("ratu")
        || ada("pemimpin")
        || lower.contains("lagu kebangsaan");
    if tahun_tertentu && topik_berubah_waktu {
        return true;
    }
    // Ordinal bentuk "ke-7"/"ke7" dan kata pertama pada
    // wakil presiden (entri wakil adalah yang sekarang;
    // entri presiden pertama bukan wakilnya).
    let ordinal_angka = tokens.windows(2).any(|w| {
        w[0] == "ke" && !w[1].is_empty() && w[1].chars().all(|c| c.is_ascii_digit())
    }) || tokens.iter().any(|t| {
        t.strip_prefix("ke").is_some_and(|sisa| {
            !sisa.is_empty() && sisa.chars().all(|c| c.is_ascii_digit())
        })
    });
    if ordinal_angka && (ada("presiden") || superlatif) {
        return true;
    }
    if ada("wakil")
        && ada("presiden")
        && (ada("pertama") || ordinal || ordinal_angka || ada("sebelum") || ada("sesudah"))
    {
        return true;
    }
    // Pengecualian eksplisit: jawaban dasar adalah yang
    // dikecualikan ("selain Jupiter", "selain ginjal").
    if ada("selain")
        && (superlatif
            || tokens.iter().any(|t| {
                matches!(
                    t.as_str(),
                    "organ" | "planet" | "hewan" | "presiden" | "ibukota" | "provinsi"
                        | "sungai" | "gunung" | "benua" | "samudra" | "pulau" | "tulang"
                        | "warna" | "gas" | "zat" | "alat" | "proses"
                )
            })
            || lower.contains("ibu kota"))
    {
        return true;
    }
    // Warna primer entri adalah cahaya; cat/pigmen/tinta
    // adalah sistem lain (merah-kuning-biru / CMYK).
    if lower.contains("warna primer")
        && (ada("cat") || ada("pigmen") || ada("tinta") || ada("lukis") || ada("cetak"))
    {
        return true;
    }
    // Kecepatan cahaya/bunyi di medium tertentu bukan
    // nilai vakum/udara entri dasar.
    if ada("kecepatan")
        && (ada("cahaya") || ada("bunyi") || ada("suara"))
        && tokens.iter().any(|t| {
            matches!(
                t.as_str(),
                "kaca" | "air" | "minyak" | "baja" | "besi" | "kayu" | "es" | "intan"
                    | "plastik" | "medium" | "zat"
            )
        })
    {
        return true;
    }
    // Pencipta/pengarang lagu kebangsaan bukan judul lagunya.
    if (ada("pencipta") || ada("pengarang") || ada("pencetus") || ada("komposer")
        || lower.contains("yang menciptakan") || lower.contains("yang mengarang"))
        && (ada("lagu") || ada("kebangsaan") || ada("indonesia"))
    {
        return true;
    }
    // pH pada suhu tertentu bukan pH netral suhu ruang.
    if ada("ph") && (ada("suhu") || ada("derajat") || ada_angka) {
        return true;
    }
    // Titik didih/beku pada tekanan/ketinggian tertentu.
    if (lower.contains("titik didih") || lower.contains("titik beku") || ada("mendidih"))
        && (ada("tekanan") || ada("ketinggian") || ada("gunung") || ada("atmosfer"))
    {
        return true;
    }
    false
}

/// Ibu kota provinsi dengan nama terpanjang yang persis
/// disebut: "Papua Barat Daya" bukan "Papua Barat",
/// "Papua Pegunungan/Selatan/Tengah" bukan "Papua".
fn jawab_ibu_kota_provinsi(teks: &str) -> Option<String> {
    if ada_kualifikasi_tak_terjawab(teks) {
        return None;
    }
    let lower = rendah(teks);
    if !lower.contains("ibu kota") && !frasa_utuh(&lower, "ibukota") {
        return None;
    }
    const PROVINSI: &[(&str, &str, &str)] = &[
        ("papua barat daya", "Papua Barat Daya", "Sorong"),
        ("papua pegunungan", "Papua Pegunungan", "Wamena"),
        ("papua selatan", "Papua Selatan", "Merauke"),
        ("papua tengah", "Papua Tengah", "Nabire"),
        ("papua barat", "Papua Barat", "Manokwari"),
        ("kalimantan utara", "Kalimantan Utara", "Tanjung Selor"),
        ("kalimantan timur", "Kalimantan Timur", "Samarinda"),
        ("kalimantan barat", "Kalimantan Barat", "Pontianak"),
        ("kalimantan tengah", "Kalimantan Tengah", "Palangka Raya"),
        ("kalimantan selatan", "Kalimantan Selatan", "Banjarmasin"),
        ("sumatera utara", "Sumatera Utara", "Medan"),
        ("sumatera barat", "Sumatera Barat", "Padang"),
        ("sumatera selatan", "Sumatera Selatan", "Palembang"),
        ("sulawesi selatan", "Sulawesi Selatan", "Makassar"),
        ("sulawesi utara", "Sulawesi Utara", "Manado"),
        ("sulawesi tengah", "Sulawesi Tengah", "Palu"),
        ("sulawesi tenggara", "Sulawesi Tenggara", "Kendari"),
        ("sulawesi barat", "Sulawesi Barat", "Mamuju"),
        ("nusa tenggara barat", "Nusa Tenggara Barat", "Mataram"),
        ("nusa tenggara timur", "Nusa Tenggara Timur", "Kupang"),
        ("jawa tengah", "Jawa Tengah", "Semarang"),
        ("jawa barat", "Jawa Barat", "Bandung"),
        ("jawa timur", "Jawa Timur", "Surabaya"),
        ("maluku utara", "Maluku Utara", "Sofifi"),
        ("kepulauan riau", "Kepulauan Riau", "Tanjung Pinang"),
        ("bangka belitung", "Bangka Belitung", "Pangkal Pinang"),
        ("yogyakarta", "Daerah Istimewa Yogyakarta", "Yogyakarta"),
        ("aceh", "Aceh", "Banda Aceh"),
        ("riau", "Riau", "Pekanbaru"),
        ("jambi", "Jambi", "Jambi"),
        ("bengkulu", "Bengkulu", "Bengkulu"),
        ("lampung", "Lampung", "Bandar Lampung"),
        ("banten", "Banten", "Serang"),
        ("jakarta", "DKI Jakarta", "Jakarta"),
        ("bali", "Bali", "Denpasar"),
        ("gorontalo", "Gorontalo", "Gorontalo"),
        ("maluku", "Maluku", "Ambon"),
        ("papua", "Papua", "Jayapura"),
    ];
    let (_, nama, kota) = PROVINSI
        .iter()
        .filter(|(kunci, ..)| frasa_utuh(&lower, kunci))
        .max_by_key(|(kunci, ..)| kunci.len())?;
    Some(format!("Ibu kota {nama} adalah {kota}, Bos."))
}

/// Jawab pertanyaan dari basis pengetahuan lokal. Hanya bila
/// entri terbaik kuat (semua kata kunci hadir atau hampir) dan
/// unggul jelas dari peringkat kedua.
pub fn jawab(pertanyaan: &str) -> Option<String> {
    if ada_kualifikasi_tak_terjawab(pertanyaan) {
        return None;
    }
    if let Some(j) = jawab_ibu_kota_provinsi(pertanyaan) {
        return Some(j);
    }
    // Intent negara (mata uang X, ibu kota X, bahasa X,
    // presiden X, bendera/lagu kebangsaan X) dinilai sebelum
    // skor kata kunci tunggal: nama negara saja tidak boleh
    // menarik jawaban topik lain, misalnya "mata uang Jepang
    // apa" dijawab ibu kotanya.
    if let Some(j) = jawab_intent_negara(pertanyaan) {
        return Some(j);
    }
    if let Some(j) = jawab_kalender_libur(pertanyaan) {
        return Some(j);
    }
    // Frasa majemuk digabung supaya "ibu kota" cocok kunci
    // "ibukota" dan "mata uang" tetap terbaca sebagai satu
    // konsep di samping token asalnya.
    let mut tokens = token_kanonik(pertanyaan);
    for pair in [("ibu", "kota", "ibukota"), ("kata", "sandi", "katasandi")] {
        if tokens.windows(2).any(|w| w[0] == pair.0 && w[1] == pair.1)
            && !tokens.iter().any(|t| t == pair.2)
        {
            tokens.push(pair.2.to_string());
        }
    }
    if tokens.is_empty() {
        return None;
    }
    // Penjaga konteks: pertanyaan jumlah ("berapa jumlah
    // pulau besar") tidak dijawab entri superlatif tetangganya
    // ("pulau terbesar adalah Kalimantan") — stemming membuat
    // "terbesar" dan "besar" sama, jadi kata kunci mentah
    // entri yang dinilai. Konteks mustahil/di luar basis
    // ("penemu telepon genggam pertama di mars") juga tidak
    // boleh dijawab entri yang tidak menyebut konteks itu.
    let tanya_jumlah = tokens.iter().any(|t| t == "jumlah" || t == "banyak");
    let konteks_luar_basis: Vec<&str> = ["mars", "antariksa", "angkasa"]
        .into_iter()
        .filter(|k| tokens.iter().any(|t| t == k))
        .collect();
    let mut peringkat: Vec<(f64, &Entri)> = PENGETAHUAN
        .iter()
        .filter(|entri| {
            let kunci_superlatif = entri.kunci.iter().any(|k| k.starts_with("ter"));
            let kunci_jumlah = entri
                .kunci
                .iter()
                .any(|k| matches!(*k, "jumlah" | "banyak" | "berapa"));
            if tanya_jumlah && kunci_superlatif && !kunci_jumlah {
                return false;
            }
            // Entri generik satu jam/menit tidak menjawab
            // konversi angka spesifik ("satu jam ditambah
            // dua jam berapa menit" adalah hitungan).
            if entri.kunci == ["satu", "jam", "menit"]
                && tokens.iter().any(|t| {
                    t.chars().any(|c| c.is_ascii_digit())
                        || matches!(
                            t.as_str(),
                            "dua"
                                | "tiga"
                                | "empat"
                                | "lima"
                                | "enam"
                                | "tujuh"
                                | "delapan"
                                | "sembilan"
                                | "sepuluh"
                                | "sebelas"
                                | "setengah"
                                | "perempat"
                        )
                })
            {
                return false;
            }
            konteks_luar_basis.iter().all(|k| entri.kunci.contains(k))
        })
        .map(|entri| (skor(&tokens, entri), entri))
        // Hanya entri yang semua kata kuncinya hadir yang
        // bersaing: entri tetangga yang kuncinya baru sebagian
        // hadir ("ibukota papua barat" untuk pertanyaan
        // "ibukota papua") tidak boleh menggagalkan jawaban
        // yang persis.
        .filter(|(s, entri)| {
            *s > 0.0
                && entri
                    .kunci
                    .iter()
                    .all(|k| tokens.iter().any(|t| *t == kanonik(k)))
        })
        .collect();
    peringkat.sort_by(|a, b| b.0.partial_cmp(&a.0).unwrap_or(std::cmp::Ordering::Equal));
    let (terbaik, entri) = peringkat.first()?;
    // Semua kata kunci entri harus hadir (fraksi penuh) kecuali
    // entri 3 kata kunci boleh kurang satu bila skor tinggi.
    let hadir = entri
        .kunci
        .iter()
        .filter(|k| tokens.iter().any(|t| *t == kanonik(k)))
        .count();
    // Semua kata kunci wajib hadir: pertanyaan near-miss
    // ("gunung tertinggi di dunia", "suhu air membeku") tidak
    // boleh dijawab entri tetangga yang subjeknya berbeda.
    let cukup = hadir == entri.kunci.len();
    if !cukup {
        return None;
    }
    if let Some((kedua, entri_kedua)) = peringkat.get(1) {
        // Seri hanya menolak bila jawabannya benar-benar
        // bersaing. Entri lebih spesifik (kata kunci lebih
        // banyak, semua hadir) atau jawaban setopik yang sama
        // arahnya bukan persaingan: pilih yang teratas.
        let lebih_spesifik =
            entri.kunci.len() > entri_kedua.kunci.len() && hadir == entri.kunci.len();
        let setopik = entri.jawaban.split_whitespace().take(4).collect::<Vec<_>>()
            == entri_kedua
                .jawaban
                .split_whitespace()
                .take(4)
                .collect::<Vec<_>>();
        if terbaik - kedua < 0.08 && !lebih_spesifik && !setopik {
            return None;
        }
    }
    Some(entri.jawaban.to_string())
}

/// Apakah teks tampak pertanyaan pengetahuan (bukan perintah).
pub fn tampak_pertanyaan(teks: &str) -> bool {
    let lower = teks.to_ascii_lowercase();
    let tokens = token_kanonik(teks);
    lower.trim_end().ends_with('?')
        || tokens.iter().any(|t| {
            matches!(
                t.as_str(),
                "apa"
                    | "siapa"
                    | "kapan"
                    | "mana"
                    | "kenapa"
                    | "mengapa"
                    | "bagaimana"
                    | "gimana"
                    | "berapa"
                    | "apakah"
                    | "jelaskan"
                    | "ceritakan"
                    | "sebutkan"
                    | "sebut"
            )
        })
}

// ------------------------------------------------------------------
// Bahasa, negara, perencanaan, prosedur, dan simulasi perintah.
//
// Semua pola di bawah sengaja ketat: hanya kalimat yang jelas
// berbentuk pertanyaan bahasa/negara, permintaan rencana, cara
// membuat hidangan sederhana, atau bingkai simulasi eksplisit
// yang dijawab di sini. Perintah laptop nyata tanpa bingkai
// ("buka chrome") tidak pernah tertelan bagian ini.
// ------------------------------------------------------------------

fn rendah(teks: &str) -> String {
    teks.to_ascii_lowercase()
}

/// Kata/frasa di dalam tanda kutip pertama ('...' atau "...").
fn dalam_kutip(teks: &str) -> Option<String> {
    for q in ['\'', '"'] {
        if let Some(awal) = teks.find(q) {
            let sisa = &teks[awal + q.len_utf8()..];
            if let Some(akhir) = sisa.find(q) {
                let isi = sisa[..akhir].trim();
                if !isi.is_empty() {
                    return Some(isi.to_string());
                }
            }
        }
    }
    None
}

/// Token kata sederhana (huruf/angka), huruf kecil.
fn kata_kata(teks: &str) -> Vec<String> {
    rendah(teks)
        .split(|c: char| !c.is_ascii_alphanumeric())
        .filter(|s| !s.is_empty())
        .map(str::to_string)
        .collect()
}

/// Kata yang ditanyakan: isi kutip bila ada, selain itu kata
/// sesudah penanda ("kata", "dari kata", ...), dibersihkan dari
/// kata tanya di ekornya.
fn kata_ditanya(teks: &str, penanda: &[&str]) -> Option<String> {
    if let Some(k) = dalam_kutip(teks) {
        let k = k.trim().trim_end_matches(['?', '.', '!']).trim();
        if !k.is_empty() && k.split_whitespace().count() <= 3 {
            return Some(rendah(k));
        }
    }
    let tokens = kata_kata(teks);
    // Kemunculan penanda terakhir yang menang: "suku kata
    // kata sekolah" menanyakan sekolah, bukan kata; kata
    // penanda/tanya sesudahnya dilewati ("kata dasar
    // ketiduran" -> ketiduran, "termasuk kata kerja" bukan
    // kata yang ditanya).
    for p in penanda {
        for pos in (0..tokens.len()).rev() {
            if tokens[pos] != *p {
                continue;
            }
            let mut j = pos + 1;
            while j < tokens.len()
                && matches!(
                    tokens[j].as_str(),
                    "apa" | "yang" | "itu" | "ini" | "dalam" | "ke" | "dari" | "kata"
                        | "dasar" | "imbuhan" | "kerja" | "benda" | "sifat" | "depan"
                        | "termasuk" | "adalah" | "suku"
                )
            {
                j += 1;
            }
            if let Some(k) = tokens.get(j) {
                return Some(k.clone());
            }
        }
    }
    None
}

const SINONIM: &[(&str, &[&str])] = &[
    ("gigih", &["tekun", "ulet", "pantang menyerah"]),
    ("tekun", &["gigih", "ulet", "rajin"]),
    ("ulet", &["gigih", "tekun", "tahan banting"]),
    ("senang", &["gembira", "bahagia", "riang", "suka cita"]),
    ("gembira", &["senang", "bahagia", "riang"]),
    ("bahagia", &["senang", "gembira", "sejahtera"]),
    ("sedih", &["duka", "murung", "pilu", "sendu"]),
    ("marah", &["geram", "murka", "gusar", "berang"]),
    ("takut", &["ngeri", "gentar", "cemas", "khawatir"]),
    ("berani", &["gagah", "perkasa", "tidak gentar"]),
    ("cepat", &["lekas", "gesit", "kilat", "tangkas"]),
    ("lambat", &["pelan", "perlahan", "lelet"]),
    ("besar", &["agung", "raya", "raksasa", "akbar"]),
    ("kecil", &["mungil", "mini", "kate"]),
    ("pintar", &["cerdas", "pandai", "cerdik"]),
    ("bodoh", &["dungu", "tolol", "bebal"]),
    ("indah", &["cantik", "elok", "permai", "molek"]),
    ("cantik", &["indah", "elok", "rupawan"]),
    ("jelek", &["buruk rupa", "tidak elok"]),
    ("kuat", &["kokoh", "tangguh", "perkasa", "teguh"]),
    ("lemah", &["rapuh", "lunglai", "tidak berdaya"]),
    ("sulit", &["sukar", "rumit", "pelik"]),
    ("mudah", &["gampang", "ringan", "enteng"]),
    (
        "melihat",
        &["memandang", "menatap", "menonton", "menyaksikan"],
    ),
    (
        "berbicara",
        &["berkata", "bercakap", "mengobrol", "bertutur"],
    ),
    ("pergi", &["berangkat", "bertolak", "beranjak"]),
    ("datang", &["tiba", "hadir", "sampai"]),
    ("tinggi", &["menjulang", "jangkung", "luhur"]),
    ("rendah", &["pendek", "hina", "dangkal"]),
    ("baru", &["anyar", "segar", "modern"]),
    ("lama", &["tua", "kuno", "usang"]),
    ("baik", &["bagus", "elok", "saleh"]),
    ("buruk", &["jelek", "jahat", "rusak"]),
    ("rajin", &["tekun", "giat", "disiplin"]),
    ("malas", &["enggan", "segan", "lamban"]),
    ("panas", &["terik", "hangat", "gerah"]),
    ("dingin", &["sejuk", "beku", "adem"]),
    ("terang", &["benderang", "cerah", "jelas"]),
    ("gelap", &["kelam", "suram", "pekat"]),
    ("bersih", &["jernih", "suci", "rapi"]),
    ("kotor", &["kumuh", "jorok", "noda"]),
    ("penuh", &["padat", "sesak", "lengkap"]),
    ("kosong", &["hampa", "lowong", "melompong"]),
    ("jauh", &["jaraknya panjang", "terpencil"]),
    ("dekat", &["rapat", "akrab", "hampir"]),
    ("mahal", &["berharga tinggi", "mewah"]),
    ("murah", &["terjangkau", "ekonomis"]),
    ("kaya", &["berharta", "makmur", "berada"]),
    ("miskin", &["melarat", " papa", "tidak mampu"]),
    ("panjang", &["memanjang", "lama"]),
    ("pendek", &["singkat", "cebol"]),
    ("keras", &["padat", "teguh", "kaku"]),
    ("lunak", &["lembut", "empuk", "liat"]),
    ("basah", &["lembap", "kuyup"]),
    ("kering", &["gersang", "tandus"]),
    ("naik", &["mendaki", "meningkat", "bertambah"]),
    ("turun", &["menurun", "merosot", "berkurang"]),
    ("masuk", &["bergabung", "memasuki"]),
    ("keluar", &["meninggalkan", "mencuat"]),
    ("awal", &["permulaan", "mula", "pertama"]),
    ("akhir", &["penghabisan", "ujung", "terakhir"]),
    ("makan", &["menyantap", "melahap", "menikmati hidangan"]),
    ("minum", &["meneguk", "menyesap"]),
    ("tidur", &["terlelap", "beristirahat", "memejamkan mata"]),
    ("bangun", &["terjaga", "sadar", "berdiri"]),
    ("kerja", &["pekerjaan", "tugas", "usaha"]),
    ("belajar", &["menuntut ilmu", "berlatih", "mempelajari"]),
    ("cinta", &["kasih", "sayang", "asmara"]),
    ("benci", &["tidak suka", "muak", "dendam"]),
    ("teman", &["kawan", "sahabat", "rekan"]),
    ("musuh", &["lawan", "seteru"]),
    ("rumah", &["kediaman", "tempat tinggal", "hunian"]),
    ("jalan", &["lintasan", "rute", "cara"]),
    ("waktu", &["masa", "ketika", "saat"]),
    ("uang", &["dana", "duit", "modal"]),
    ("anak", &["bocah", "putra-putri", "keturunan"]),
    ("besar hati", &["lapang dada", "sabar"]),
    ("sabar", &["tabah", "tahan", "lapang dada"]),
    ("jujur", &["terus terang", "lurus", "apa adanya"]),
    ("bohong", &["dusta", "tidak benar", "mengada-ada"]),
    ("sehat", &["bugar", "fit", "prima"]),
    ("sakit", &["tidak sehat", "merana", "menderita"]),
    ("lapar", &["kelaparan", "ingin makan"]),
    ("haus", &["dahaga", "ingin minum"]),
    ("lelah", &["capek", "penat", "letih"]),
    ("segar", &["bugar", "baru", "nyaman"]),
    ("aman", &["selamat", "terlindung", "tenteram"]),
    ("bahaya", &["ancaman", "risiko", "rawan"]),
    ("penting", &["utama", "krusial", "berarti"]),
    ("biasa", &["umum", "lazim", "normal"]),
    ("khusus", &["istimewa", "spesial", "tertentu"]),
    ("benar", &["betul", "tepat", "sahih"]),
    ("salah", &["keliru", "tidak benar", "khilaf"]),
    ("banyak", &["berlimpah", "sejumlah besar"]),
    ("sedikit", &["secuil", "sejumlah kecil"]),
    ("semua", &["seluruh", "segenap", "tiap-tiap"]),
    ("mulai", &["memulai", "bermula", "mengawali"]),
    ("selesai", &["tuntas", "rampung", "berakhir"]),
    ("membantu", &["menolong", "mendukung", "membantu"]),
    ("menolong", &["membantu", "menyelamatkan"]),
    ("membuat", &["menciptakan", "menyusun", "menghasilkan"]),
    ("mengambil", &["memungut", "meraih", "menjemput"]),
    ("memberi", &["menyerahkan", "menghadiahkan", "menyumbang"]),
    ("mencari", &["menelusuri", "memburu", "mengupayakan"]),
    ("menemukan", &["mendapati", "menjumpai"]),
    ("berjalan", &["melangkah", "berkelana"]),
    ("berlari", &["berpacu", "bergegas"]),
    (
        "bergegas",
        &["bercepat-cepat", "terburu-buru", "lekas", "cepat", "gesit"],
    ),
    ("terburu-buru", &["bergegas", "bercepat-cepat", "lekas"]),
    ("sementara", &["temporer", "tidak tetap", "sejenak"]),
    ("tetap", &["permanen", "tidak berubah", "ajek"]),
    ("permanen", &["tetap", "selamanya", "tidak sementara"]),
    ("sejenak", &["sebentar", "sesaat", "sekejap"]),
    ("sebentar", &["sejenak", "sesaat", "sekejap"]),
    ("selamanya", &["kekal", "abadi", "permanen"]),
    ("kekal", &["abadi", "selamanya", "tetap"]),
    ("sering", &["kerap", "acap kali", "berulang kali"]),
    ("jarang", &["tidak sering", "langka"]),
    ("kadang-kadang", &["sesekali", "terkadang", "sewaktu-waktu"]),
    ("sesekali", &["kadang-kadang", "terkadang"]),
    ("segera", &["lekas", "cepat", "tanpa menunggu"]),
    ("akhirnya", &["pada akhirnya", "kesudahannya"]),
    ("mungkin", &["barangkali", "boleh jadi", "agaknya"]),
    ("barangkali", &["mungkin", "boleh jadi"]),
    ("pasti", &["tentu", "niscaya", "tidak ragu"]),
    ("tentu", &["pasti", "sudah tentu"]),
    ("hampir", &["nyaris", "mendekati"]),
    ("nyaris", &["hampir", "mendekati"]),
    ("sangat", &["amat", "teramat", "sekali"]),
    ("amat", &["sangat", "teramat"]),
    ("cukup", &["memadai", "lumayan", "tidak kurang"]),
    ("kurang", &["tidak cukup", "belum memadai"]),
    ("berhasil", &["sukses", "tercapai", "berjaya"]),
    ("gagal", &["tidak berhasil", "kandas", "batal"]),
    ("sukses", &["berhasil", "berjaya"]),
    ("bermanfaat", &["berguna", "berfaedah", "memberi manfaat"]),
    ("berguna", &["bermanfaat", "berfaedah"]),
    ("berbahaya", &["mengancam", "rawan", "berisiko"]),
    ("nyaman", &["enak", "menyenangkan", "betah"]),
    ("betah", &["nyaman", "kerasan"]),
    ("capek", &["lelah", "penat", "letih"]),
    ("dahaga", &["haus", "ingin minum"]),
    ("bugar", &["sehat", "fit"]),
    ("pengecut", &["penakut", "tidak berani"]),
    ("penakut", &["pengecut", "mudah takut"]),
    ("dusta", &["bohong", "tidak benar"]),
    ("adil", &["tidak berat sebelah", "seimbang", "patut"]),
    ("zalim", &["tidak adil", "aniaya", "kejam"]),
    ("kejam", &["zalim", "tidak berperasaan", "ganas"]),
    ("bijaksana", &["arif", "bijak", "berakal budi"]),
    ("arif", &["bijaksana", "bijak"]),
    ("cerdas", &["pintar", "pandai", "cerdik"]),
    ("pandai", &["pintar", "cerdas", "mahir"]),
    ("mahir", &["pandai", "ahli", "terampil"]),
    ("ahli", &["mahir", "pakar", "spesialis"]),
    ("terampil", &["mahir", "cakap", "pandai"]),
    ("cakap", &["terampil", "mampu", "pandai"]),
    ("mampu", &["sanggup", "bisa", "cakap"]),
    ("sanggup", &["mampu", "bersedia", "bisa"]),
    ("duduk", &["bersila", "bertengger"]),
    ("berdiri", &["tegak", "bangkit"]),
    (
        "hemat",
        &["irit", "cermat", "tidak boros", "berhati-hati memakai uang"],
    ),
    ("irit", &["hemat", "cermat", "tidak boros"]),
    (
        "boros",
        &["royal berlebihan", "menghamburkan", "tidak hemat"],
    ),
    ("sopan", &["santun", "beradab", "ramah", "tahu tata krama"]),
    ("santun", &["sopan", "beradab", "halus budi bahasanya"]),
    ("ramah", &["sopan", "bersahabat", "mudah bergaul", "santun"]),
    ("kasar", &["tidak sopan", "keras", "tidak halus"]),
    ("disiplin", &["tertib", "taat aturan", "teratur"]),
    ("tekun", &["rajin", "giat", "bersungguh-sungguh"]),
    ("giat", &["rajin", "tekun", "bersemangat bekerja"]),
    ("cermat", &["teliti", "hati-hati", "saksama"]),
    ("teliti", &["cermat", "saksama", "hati-hati"]),
    ("ceroboh", &["sembrono", "tidak hati-hati", "gegabah"]),
    ("tulus", &["jujur", "ikhlas", "lurus hati"]),
    ("ikhlas", &["tulus", "rela", "dengan hati bersih"]),
    ("dermawan", &["murah hati", "suka memberi", "pemurah"]),
    ("pelit", &["kikir", "tidak mau memberi"]),
    ("sombong", &["angkuh", "congkak", "besar kepala"]),
    ("rendah hati", &["tidak sombong", "sederhana"]),
    (
        "mandiri",
        &["berdiri sendiri", "tidak bergantung pada orang lain"],
    ),
    ("kreatif", &["penuh gagasan", "inventif", "banyak akal"]),
    (
        "bertanggung jawab",
        &["dapat dipercaya", "menepati kewajiban"],
    ),
    ("pemarah", &["mudah marah", "cepat naik darah"]),
    ("pendiam", &["tidak banyak bicara", "tenang"]),
    ("cerewet", &["banyak bicara", "bawel"]),
    ("membuka", &["membukakan", "menganga", "memulai"]),
    ("menutup", &["menutupkan", "mengatupkan", "mengakhiri"]),
    (
        "membeli",
        &["berbelanja", "menebus", "memperoleh dengan membayar"],
    ),
    (
        "menjual",
        &["berdagang", "memasarkan", "melepas dengan harga"],
    ),
    (
        "menerima",
        &["mendapat", "menyambut", "mengambil yang diberikan"],
    ),
    ("mendengar", &["menyimak", "mendengarkan"]),
    ("bekerja", &["berkarya", "bertugas", "berusaha"]),
    (
        "bermain",
        &["bersenang-senang", "bercanda", "berolahraga ringan"],
    ),
    ("membaca", &["menelaah", "menyimak tulisan"]),
    ("menulis", &["mengarang", "mencatat", "menyusun tulisan"]),
    ("menggambar", &["melukis", "membuat gambar", "mensketsa"]),
    ("memasak", &["mengolah makanan", "menyiapkan hidangan"]),
    ("membersihkan", &["merapikan", "menyapu", "mencuci"]),
    ("merawat", &["memelihara", "menjaga", "mengasuh"]),
    ("menjaga", &["melindungi", "mengawal", "merawat"]),
    ("melindungi", &["menjaga", "menaungi", "membela"]),
    ("menghormati", &["menghargai", "memuliakan", "menyegani"]),
    ("menghargai", &["menghormati", "menilai tinggi"]),
    ("berenang", &["berenang-renang", "meluncur di air"]),
    (
        "berlatih",
        &[
            "berlatih-latih",
            "berusaha membiasakan diri",
            "berlatih rutin",
        ],
    ),
    ("latihan", &["pelatihan", "praktik", "gladi"]),
];

const ANTONIM: &[(&str, &str)] = &[
    ("langka", "melimpah"),
    ("fana", "kekal"),
    ("kekal", "fana"),
    ("besar", "kecil"),
    ("tinggi", "rendah"),
    ("panjang", "pendek"),
    ("cepat", "lambat"),
    ("panas", "dingin"),
    ("terang", "gelap"),
    ("kaya", "miskin"),
    ("berani", "takut"),
    ("naik", "turun"),
    ("masuk", "keluar"),
    ("awal", "akhir"),
    ("senang", "sedih"),
    ("keras", "lunak"),
    ("basah", "kering"),
    ("jauh", "dekat"),
    ("baru", "lama"),
    ("baik", "buruk"),
    ("indah", "jelek"),
    ("mudah", "sulit"),
    ("rajin", "malas"),
    ("kuat", "lemah"),
    ("pintar", "bodoh"),
    ("bersih", "kotor"),
    ("penuh", "kosong"),
    ("mahal", "murah"),
    ("pergi", "datang"),
    ("bangun", "tidur"),
    ("cinta", "benci"),
    ("teman", "musuh"),
    ("jujur", "bohong"),
    ("sehat", "sakit"),
    ("aman", "bahaya"),
    ("benar", "salah"),
    ("banyak", "sedikit"),
    ("mulai", "selesai"),
    ("hidup", "mati"),
    ("siang", "malam"),
    ("pagi", "sore"),
    ("atas", "bawah"),
    ("depan", "belakang"),
    ("kiri", "kanan"),
    ("dalam", "luar"),
    ("berat", "ringan"),
    ("tebal", "tipis"),
    ("lebar", "sempit"),
    ("luas", "sempit"),
    ("tua", "muda"),
    ("gemuk", "kurus"),
    ("manis", "pahit"),
    ("asin", "tawar"),
    ("asam", "manis"),
    ("halus", "kasar"),
    ("lembut", "keras"),
    ("tajam", "tumpul"),
    ("ramai", "sepi"),
    ("sibuk", "santai"),
    ("menang", "kalah"),
    ("untung", "rugi"),
    ("jual", "beli"),
    ("buka", "tutup"),
    ("nyala", "mati"),
    ("tertawa", "menangis"),
    ("ingat", "lupa"),
    ("tanya", "jawab"),
    ("dengar", "bicara"),
    ("beri", "terima"),
    ("ambil", "taruh"),
    ("datang", "pergi"),
    ("duduk", "berdiri"),
    ("berlari", "berjalan"),
    ("lapar", "kenyang"),
    ("haus", "puas minum"),
    ("lelah", "segar"),
    ("sabar", "tergesa-gesa"),
    ("penting", "sepele"),
    ("biasa", "luar biasa"),
    ("umum", "khusus"),
    ("sama", "beda"),
    ("semua", "tidak ada"),
    ("selalu", "tidak pernah"),
    ("pertama", "terakhir"),
    ("maju", "mundur"),
    ("utara", "selatan"),
    ("timur", "barat"),
    ("langit", "bumi"),
    ("surga", "neraka"),
    ("positif", "negatif"),
    ("aktif", "pasif"),
    ("modern", "kuno"),
    ("asli", "palsu"),
    ("tetap", "berubah"),
    ("pasti", "ragu"),
    ("hemat", "boros"),
    ("sopan", "kasar"),
    ("santun", "kasar"),
    ("ramah", "ketus"),
    ("disiplin", "sembrono"),
    ("tekun", "malas"),
    ("giat", "malas"),
    ("cermat", "ceroboh"),
    ("teliti", "ceroboh"),
    ("tulus", "pura-pura"),
    ("dermawan", "pelit"),
    ("sombong", "rendah hati"),
    ("mandiri", "bergantung"),
    ("kreatif", "tidak berdaya cipta"),
    ("membuka", "menutup"),
    ("membeli", "menjual"),
    ("memberi", "menerima"),
    ("mengambil", "meletakkan"),
    ("menaikkan", "menurunkan"),
    ("menghidupkan", "mematikan"),
    ("menyalakan", "mematikan"),
    ("memulai", "mengakhiri"),
    ("bertanya", "menjawab"),
    ("bekerja", "beristirahat"),
    ("membersihkan", "mengotori"),
    ("merawat", "menelantarkan"),
    ("menjaga", "mengabaikan"),
    ("menghormati", "meremehkan"),
    ("gembira", "sedih"),
    ("bahagia", "menderita"),
    ("tenang", "gelisah"),
    ("damai", "perang"),
    ("jujur", "curang"),
    ("adil", "zalim"),
    ("bijaksana", "bodoh"),
    ("dewasa", "kekanak-kanakan"),
    ("matang", "mentah"),
    ("segar", "layu"),
    ("subur", "tandus"),
    ("jernih", "keruh"),
    ("dalam", "dangkal"),
    ("sempit", "luas"),
    ("longgar", "ketat"),
    ("ringan", "berat"),
    ("laku", "tidak laku"),
    ("laris", "sepi pembeli"),
    ("sementara", "tetap"),
    ("temporer", "permanen"),
    ("sejenak", "selamanya"),
    ("sebentar", "lama"),
    ("sering", "jarang"),
    ("kadang-kadang", "selalu"),
    ("segera", "nanti"),
    ("mungkin", "pasti"),
    ("hampir", "jauh dari"),
    ("cukup", "kurang"),
    ("berhasil", "gagal"),
    ("sukses", "gagal"),
    ("bermanfaat", "tidak berguna"),
    ("berguna", "tidak berguna"),
    ("berbahaya", "aman"),
    ("nyaman", "tidak nyaman"),
    ("betah", "tidak betah"),
    ("capek", "segar"),
    ("bugar", "lemas"),
    ("pengecut", "berani"),
    ("penakut", "berani"),
    ("dusta", "jujur"),
    ("kejam", "baik hati"),
    ("cerdas", "bodoh"),
    ("pandai", "bodoh"),
    ("mahir", "tidak mahir"),
    ("ahli", "pemula"),
    ("terampil", "tidak terampil"),
    ("mampu", "tidak mampu"),
    ("sanggup", "tidak sanggup"),
    ("bergegas", "berlambat-lambat"),
    ("terburu-buru", "santai"),
    ("dekat", "jauh"),
    ("aman", "berbahaya"),
    ("muda", "tua"),
    ("kecil", "besar"),
    ("rendah", "tinggi"),
    ("pendek", "panjang"),
    ("lambat", "cepat"),
    ("dingin", "panas"),
    ("gelap", "terang"),
    ("miskin", "kaya"),
    ("takut", "berani"),
    ("turun", "naik"),
    ("keluar", "masuk"),
    ("akhir", "awal"),
    ("sedih", "senang"),
    ("lunak", "keras"),
    ("kering", "basah"),
    ("lama", "baru"),
    ("buruk", "baik"),
    ("jelek", "indah"),
    ("sulit", "mudah"),
    ("malas", "rajin"),
    ("lemah", "kuat"),
    ("bodoh", "pintar"),
    ("kotor", "bersih"),
    ("kosong", "penuh"),
    ("murah", "mahal"),
    ("tidur", "bangun"),
    ("benci", "cinta"),
    ("musuh", "teman"),
    ("bohong", "jujur"),
    ("sakit", "sehat"),
    ("bahaya", "aman"),
    ("salah", "benar"),
    ("sedikit", "banyak"),
    ("selesai", "mulai"),
    ("mati", "hidup"),
    ("malam", "siang"),
    ("sore", "pagi"),
    ("bawah", "atas"),
    ("belakang", "depan"),
    ("kanan", "kiri"),
    ("luar", "dalam"),
    ("tipis", "tebal"),
    ("sempit", "lebar"),
    ("kurus", "gemuk"),
    ("pahit", "manis"),
    ("tawar", "asin"),
    ("kasar", "halus"),
    ("tumpul", "tajam"),
    ("sepi", "ramai"),
    ("kalah", "menang"),
    ("rugi", "untung"),
    ("beli", "jual"),
    ("tutup", "buka"),
    ("menangis", "tertawa"),
    ("lupa", "ingat"),
    ("jawab", "tanya"),
    ("terima", "beri"),
    ("berdiri", "duduk"),
    ("berjalan", "berlari"),
    ("kenyang", "lapar"),
    ("segar", "lelah"),
    ("sepele", "penting"),
    ("khusus", "umum"),
    ("beda", "sama"),
    ("terakhir", "pertama"),
    ("mundur", "maju"),
    ("selatan", "utara"),
    ("barat", "timur"),
    ("bumi", "langit"),
    ("negatif", "positif"),
    ("pasif", "aktif"),
    ("kuno", "modern"),
    ("palsu", "asli"),
    ("berubah", "tetap"),
    ("ragu", "pasti"),
    ("boros", "hemat"),
    ("ketus", "ramah"),
    ("sembrono", "disiplin"),
    ("ceroboh", "cermat"),
    ("pelit", "dermawan"),
    ("rendah hati", "sombong"),
    ("bergantung", "mandiri"),
    ("menutup", "membuka"),
    ("menjual", "membeli"),
    ("menerima", "memberi"),
    ("menurunkan", "menaikkan"),
    ("mematikan", "menyalakan"),
    ("mengakhiri", "memulai"),
    ("menjawab", "bertanya"),
    ("beristirahat", "bekerja"),
    ("mengotori", "membersihkan"),
    ("menelantarkan", "merawat"),
    ("mengabaikan", "menjaga"),
    ("meremehkan", "menghormati"),
    ("gelisah", "tenang"),
    ("perang", "damai"),
    ("curang", "jujur"),
    ("mentah", "matang"),
    ("layu", "segar"),
    ("tandus", "subur"),
    ("keruh", "jernih"),
    ("dangkal", "dalam"),
    ("ketat", "longgar"),
];

const KATA_BAKU: &[(&str, &str)] = &[
    ("propinsi", "provinsi"),
    ("frustasi", "frustrasi"),
    ("apotik", "apotek"),
    ("ijin", "izin"),
    ("jaman", "zaman"),
    ("nasehat", "nasihat"),
    ("resiko", "risiko"),
    ("sistim", "sistem"),
    ("aktip", "aktif"),
    ("praktek", "praktik"),
    ("cabe", "cabai"),
    ("hutang", "utang"),
    ("jadual", "jadwal"),
    ("karir", "karier"),
    ("kwitansi", "kuitansi"),
    ("telpon", "telepon"),
    ("silahkan", "silakan"),
    ("merubah", "mengubah"),
    ("analisa", "analisis"),
    ("diagnosa", "diagnosis"),
    ("efektifitas", "efektivitas"),
    ("kreativitas", "kreativitas"),
    ("kwalitas", "kualitas"),
    ("kwantitas", "kuantitas"),
    ("fihak", "pihak"),
    ("fikir", "pikir"),
    ("fikiran", "pikiran"),
    ("hakekat", "hakikat"),
    ("khatulistiwa", "khatulistiwa"),
    ("obyek", "objek"),
    ("subyek", "subjek"),
    ("proyek", "proyek"),
    ("tehnik", "teknik"),
    ("teknologi", "teknologi"),
    ("standarisasi", "standardisasi"),
    ("sekedar", "sekadar"),
    ("terlanjur", "telanjur"),
    ("mempengaruhi", "memengaruhi"),
    ("memperhatikan", "memperhatikan"),
    ("berfikir", "berpikir"),
    ("mensukseskan", "menyukseskan"),
    ("mengkritik", "mengritik"),
    ("mensyukuri", "mensyukuri"),
    ("atlit", "atlet"),
    ("bis", "bus"),
    ("sopir", "sopir"),
    ("supir", "sopir"),
    ("tauladan", "teladan"),
    ("ushul", "usul"),
    ("ijazah", "ijazah"),
    ("konsekwen", "konsekuen"),
    ("frekwensi", "frekuensi"),
    ("komplek", "kompleks"),
    ("detil", "detail"),
    ("sovenir", "suvenir"),
    ("photo", "foto"),
    ("phobia", "fobia"),
    ("hypotesa", "hipotesis"),
    ("hipotesa", "hipotesis"),
    ("methode", "metode"),
    ("organisasi", "organisasi"),
    ("manajemen", "manajemen"),
    ("manager", "manajer"),
    ("direktur", "direktur"),
    ("piutang", "piutang"),
    ("kreditor", "kreditur"),
    ("debitor", "debitur"),
    ("prosentase", "persentase"),
    ("presentase", "persentase"),
    ("milyar", "miliar"),
    ("trilyun", "triliun"),
    ("pondasi", "fondasi"),
    ("formil", "formal"),
    ("riil", "real"),
    ("syah", "sah"),
    ("sah", "sah"),
    ("dzikir", "zikir"),
    ("shalat", "salat"),
    ("sholat", "salat"),
    ("ramadhan", "Ramadan"),
    ("idul fitri", "Idulfitri"),
    ("musholla", "musala"),
    ("mushola", "musala"),
    ("ustadz", "ustaz"),
    ("khotbah", "khutbah"),
    ("taqwa", "takwa"),
    ("iman", "iman"),
    ("nampak", "tampak"),
    ("nafas", "napas"),
    ("hembus", "embus"),
    ("hembusan", "embusan"),
    ("isap", "hisap"),
    ("mengisap", "mengisap"),
    ("gubuk", "gubuk"),
    ("pondok", "pondok"),
    ("sanggar", "sanggar"),
    ("coklat", "cokelat"),
    ("hapal", "hafal"),
    ("antri", "antre"),
    ("aktifitas", "aktivitas"),
    ("cendikia", "cendekia"),
    ("cidera", "cedera"),
    ("ekstrim", "ekstrem"),
    ("faham", "paham"),
    ("handal", "andal"),
    ("himbau", "imbau"),
    ("insyaf", "insaf"),
    ("isteri", "istri"),
    ("jendral", "jenderal"),
    ("kawatir", "khawatir"),
    ("konkrit", "konkret"),
    ("konsekwensi", "konsekuensi"),
    ("lobang", "lubang"),
    ("menejemen", "manajemen"),
    ("olah raga", "olahraga"),
    ("panitya", "panitia"),
    ("perduli", "peduli"),
    ("rapih", "rapi"),
    ("resleting", "risleting"),
    ("sutera", "sutra"),
    ("trampil", "terampil"),
];

/// Pasangan kata Indonesia - Inggris yang umum.
const TERJEMAHAN: &[(&str, &str)] = &[
    ("kucing", "cat"),
    ("anjing", "dog"),
    ("buku", "book"),
    ("rumah", "house"),
    ("air", "water"),
    ("makan", "eat"),
    ("minum", "drink"),
    ("pergi", "go"),
    ("datang", "come"),
    ("besar", "big"),
    ("kecil", "small"),
    ("sekolah", "school"),
    ("guru", "teacher"),
    ("teman", "friend"),
    ("cinta", "love"),
    ("waktu", "time"),
    ("hari", "day"),
    ("malam", "night"),
    ("pagi", "morning"),
    ("uang", "money"),
    ("mobil", "car"),
    ("jalan", "road"),
    ("kota", "city"),
    ("anak", "child"),
    ("ibu", "mother"),
    ("ayah", "father"),
    ("kakak", "older sibling"),
    ("adik", "younger sibling"),
    ("keluarga", "family"),
    ("makanan", "food"),
    ("minuman", "drink"),
    ("nasi", "rice"),
    ("roti", "bread"),
    ("susu", "milk"),
    ("kopi", "coffee"),
    ("teh", "tea"),
    ("gula", "sugar"),
    ("garam", "salt"),
    ("telur", "egg"),
    ("ayam", "chicken"),
    ("ikan", "fish"),
    ("daging", "meat"),
    ("sayur", "vegetable"),
    ("buah", "fruit"),
    ("apel", "apple"),
    ("pisang", "banana"),
    ("jeruk", "orange"),
    ("pohon", "tree"),
    ("bunga", "flower"),
    ("matahari", "sun"),
    ("bulan", "moon"),
    ("bintang", "star"),
    ("langit", "sky"),
    ("laut", "sea"),
    ("gunung", "mountain"),
    ("sungai", "river"),
    ("hujan", "rain"),
    ("angin", "wind"),
    ("api", "fire"),
    ("tanah", "soil"),
    ("batu", "stone"),
    ("kayu", "wood"),
    ("meja", "table"),
    ("kursi", "chair"),
    ("pintu", "door"),
    ("jendela", "window"),
    ("kamar", "room"),
    ("dapur", "kitchen"),
    ("pasar", "market"),
    ("toko", "shop"),
    ("kantor", "office"),
    ("rumah sakit", "hospital"),
    ("stasiun", "station"),
    ("bandara", "airport"),
    ("hotel", "hotel"),
    ("taman", "park"),
    ("jembatan", "bridge"),
    ("sepeda", "bicycle"),
    ("motor", "motorcycle"),
    ("kereta", "train"),
    ("pesawat", "airplane"),
    ("kapal", "ship"),
    ("baju", "shirt"),
    ("celana", "pants"),
    ("sepatu", "shoes"),
    ("topi", "hat"),
    ("tas", "bag"),
    ("kunci", "key"),
    ("telepon", "telephone"),
    ("komputer", "computer"),
    ("laptop", "laptop"),
    ("kertas", "paper"),
    ("pensil", "pencil"),
    ("pena", "pen"),
    ("gambar", "picture"),
    ("lagu", "song"),
    ("musik", "music"),
    ("film", "movie"),
    ("cerita", "story"),
    ("bahasa", "language"),
    ("kata", "word"),
    ("nama", "name"),
    ("orang", "person"),
    ("laki-laki", "man"),
    ("perempuan", "woman"),
    ("dokter", "doctor"),
    ("petani", "farmer"),
    ("polisi", "police"),
    ("murid", "student"),
    ("siswa", "student"),
    ("kerja", "work"),
    ("belajar", "study"),
    ("bermain", "play"),
    ("tidur", "sleep"),
    ("bangun", "wake up"),
    ("berlari", "run"),
    ("berjalan", "walk"),
    ("duduk", "sit"),
    ("berdiri", "stand"),
    ("melihat", "see"),
    ("mendengar", "hear"),
    ("berbicara", "speak"),
    ("membaca", "read"),
    ("menulis", "write"),
    ("membeli", "buy"),
    ("menjual", "sell"),
    ("membuka", "open"),
    ("menutup", "close"),
    ("membantu", "help"),
    ("senang", "happy"),
    ("sedih", "sad"),
    ("marah", "angry"),
    ("takut", "afraid"),
    ("cepat", "fast"),
    ("lambat", "slow"),
    ("tinggi", "tall"),
    ("rendah", "low"),
    ("panjang", "long"),
    ("pendek", "short"),
    ("panas", "hot"),
    ("dingin", "cold"),
    ("baru", "new"),
    ("lama", "old"),
    ("baik", "good"),
    ("buruk", "bad"),
    ("indah", "beautiful"),
    ("mudah", "easy"),
    ("sulit", "difficult"),
    ("kuat", "strong"),
    ("lemah", "weak"),
    ("bersih", "clean"),
    ("kotor", "dirty"),
    ("penuh", "full"),
    ("kosong", "empty"),
    ("jauh", "far"),
    ("dekat", "near"),
    ("mahal", "expensive"),
    ("murah", "cheap"),
    ("kaya", "rich"),
    ("miskin", "poor"),
    ("merah", "red"),
    ("biru", "blue"),
    ("hijau", "green"),
    ("kuning", "yellow"),
    ("hitam", "black"),
    ("putih", "white"),
    ("cokelat", "brown"),
    ("ungu", "purple"),
    ("merah muda", "pink"),
    ("abu-abu", "gray"),
    ("emas", "gold"),
    ("perak", "silver"),
    ("besi", "iron"),
    ("kaca", "glass"),
    ("kepala", "head"),
    ("mata", "eye"),
    ("telinga", "ear"),
    ("hidung", "nose"),
    ("mulut", "mouth"),
    ("tangan", "hand"),
    ("kaki", "foot"),
    ("jantung", "heart"),
    ("darah", "blood"),
    ("hari ini", "today"),
    ("besok", "tomorrow"),
    ("kemarin", "yesterday"),
    ("lusa", "the day after tomorrow"),
    ("tadi malam", "last night"),
    ("sekarang", "now"),
    ("nanti", "later"),
    ("selalu", "always"),
    ("tidak pernah", "never"),
    ("terima kasih banyak", "thank you very much"),
    ("sampai jumpa besok", "see you tomorrow"),
    ("banyak", "many"),
    ("terima kasih", "thank you"),
    ("selamat pagi", "good morning"),
    ("selamat malam", "good night"),
    ("apa kabar", "how are you"),
    ("sampai jumpa", "see you"),
    ("perpustakaan", "library"),
    ("tangga", "stairs"),
    ("kamar mandi", "bathroom"),
    ("kamar tidur", "bedroom"),
    ("ruang tamu", "living room"),
    ("halaman", "yard"),
    ("atap", "roof"),
    ("lantai", "floor"),
    ("dinding", "wall"),
    ("lemari", "cupboard"),
    ("cermin", "mirror"),
    ("jam", "clock"),
    ("minggu", "week"),
    ("tahun", "year"),
    ("siang", "afternoon"),
    ("sore", "evening"),
    ("cuaca", "weather"),
    ("salju", "snow"),
    ("daun", "leaf"),
    ("akar", "root"),
    ("pasir", "sand"),
    ("pantai", "beach"),
    ("danau", "lake"),
    ("hutan", "forest"),
    ("desa", "village"),
    ("pelabuhan", "port"),
    ("warung", "stall"),
    ("bank", "bank"),
    ("masjid", "mosque"),
    ("gereja", "church"),
    ("kuil", "temple"),
    ("museum", "museum"),
    ("bioskop", "cinema"),
    ("restoran", "restaurant"),
    ("lift", "elevator"),
    ("dompet", "wallet"),
    ("kacamata", "glasses"),
    ("payung", "umbrella"),
    ("jam tangan", "watch"),
    ("cincin", "ring"),
    ("kalung", "necklace"),
    ("gelang", "bracelet"),
    ("anting", "earring"),
    ("sarung tangan", "gloves"),
    ("kaus kaki", "socks"),
    ("jaket", "jacket"),
    ("kemeja", "shirt"),
    ("rok", "skirt"),
    ("gaun", "dress"),
    ("handuk", "towel"),
    ("sabun", "soap"),
    ("sampo", "shampoo"),
    ("sikat gigi", "toothbrush"),
    ("pasta gigi", "toothpaste"),
    ("sisir", "comb"),
    ("gunting", "scissors"),
    ("pisau", "knife"),
    ("sendok", "spoon"),
    ("garpu", "fork"),
    ("piring", "plate"),
    ("gelas", "glass"),
    ("mangkuk", "bowl"),
    ("panci", "pot"),
    ("wajan", "pan"),
    ("kompor", "stove"),
    ("kulkas", "refrigerator"),
    ("kipas angin", "fan"),
    ("lampu", "lamp"),
    ("baterai", "battery"),
    ("kabel", "cable"),
    ("pengisi daya", "charger"),
    ("layar", "screen"),
    ("papan ketik", "keyboard"),
    ("tetikus", "mouse"),
    ("pencetak", "printer"),
    ("berkas", "file"),
    ("folder", "folder"),
    ("kata sandi", "password"),
    ("pengguna", "user"),
    ("jaringan", "network"),
    ("internet", "internet"),
    ("situs web", "website"),
    ("surel", "email"),
    ("pesan", "message"),
    ("foto", "photo"),
    ("video", "video"),
    ("suara", "voice"),
    ("puisi", "poem"),
    ("novel", "novel"),
    ("majalah", "magazine"),
    ("koran", "newspaper"),
    ("kamus", "dictionary"),
    ("peta", "map"),
    ("tiket", "ticket"),
    ("harga", "price"),
    ("diskon", "discount"),
    ("gratis", "free"),
    ("lelah", "tired"),
    ("lapar", "hungry"),
    ("haus", "thirsty"),
    ("sakit", "sick"),
    ("sehat", "healthy"),
    ("berani", "brave"),
    ("bangga", "proud"),
    ("malu", "shy"),
    ("sibuk", "busy"),
    ("santai", "relaxed"),
    ("rajin", "diligent"),
    ("malas", "lazy"),
    ("pintar", "smart"),
    ("bodoh", "stupid"),
    ("tampan", "handsome"),
    ("muda", "young"),
    ("basah", "wet"),
    ("kering", "dry"),
    ("terang", "bright"),
    ("gelap", "dark"),
    ("ramai", "crowded"),
    ("sepi", "quiet"),
    ("aman", "safe"),
    ("berbahaya", "dangerous"),
    ("penting", "important"),
    ("biasa", "ordinary"),
    ("khusus", "special"),
    ("sama", "same"),
    ("berbeda", "different"),
    ("semua", "all"),
    ("setiap", "every"),
    ("kadang-kadang", "sometimes"),
    ("sering", "often"),
    ("jarang", "rarely"),
    ("sudah", "already"),
    ("belum", "not yet"),
    ("masih", "still"),
    ("lagi", "again"),
    ("juga", "also"),
    ("hanya", "only"),
    ("sangat", "very"),
    ("terlalu", "too"),
    ("cukup", "enough"),
    ("hampir", "almost"),
    ("mungkin", "maybe"),
    ("pasti", "certainly"),
    ("tentu", "of course"),
    ("sementara", "temporary"),
    ("tetap", "permanent"),
    ("segera", "immediately"),
    ("akhirnya", "finally"),
    ("berhasil", "succeed"),
    ("gagal", "fail"),
    ("bergegas", "hurry"),
    ("terburu-buru", "in a hurry"),
];

/// Negara: (nama yang dicocokkan, nama tampil, ibu kota, mata uang).
const NEGARA: &[(&str, &str, &str, &str)] = &[
    ("indonesia", "Indonesia", "Jakarta", "rupiah"),
    ("jepang", "Jepang", "Tokyo", "yen"),
    ("korea selatan", "Korea Selatan", "Seoul", "won"),
    ("korea utara", "Korea Utara", "Pyongyang", "won Korea Utara"),
    ("tiongkok", "Tiongkok", "Beijing", "yuan"),
    ("china", "Tiongkok", "Beijing", "yuan"),
    ("cina", "Tiongkok", "Beijing", "yuan"),
    ("india", "India", "New Delhi", "rupee"),
    ("thailand", "Thailand", "Bangkok", "baht"),
    ("vietnam", "Vietnam", "Hanoi", "dong"),
    ("malaysia", "Malaysia", "Kuala Lumpur", "ringgit"),
    ("singapura", "Singapura", "Singapura", "dolar Singapura"),
    ("filipina", "Filipina", "Manila", "peso"),
    ("australia", "Australia", "Canberra", "dolar Australia"),
    ("inggris", "Inggris", "London", "pound sterling"),
    ("britania raya", "Britania Raya", "London", "pound sterling"),
    ("prancis", "Prancis", "Paris", "euro"),
    ("jerman", "Jerman", "Berlin", "euro"),
    ("italia", "Italia", "Roma", "euro"),
    ("spanyol", "Spanyol", "Madrid", "euro"),
    ("portugal", "Portugal", "Lisbon", "euro"),
    ("belanda", "Belanda", "Amsterdam", "euro"),
    ("rusia", "Rusia", "Moskow", "rubel"),
    ("turki", "Turki", "Ankara", "lira"),
    ("mesir", "Mesir", "Kairo", "pound Mesir"),
    ("brasil", "Brasil", "Brasilia", "real"),
    ("kanada", "Kanada", "Ottawa", "dolar Kanada"),
    ("meksiko", "Meksiko", "Mexico City", "peso Meksiko"),
    ("argentina", "Argentina", "Buenos Aires", "peso Argentina"),
    ("arab saudi", "Arab Saudi", "Riyadh", "riyal"),
    ("pakistan", "Pakistan", "Islamabad", "rupee Pakistan"),
    ("bangladesh", "Bangladesh", "Dhaka", "taka"),
    ("myanmar", "Myanmar", "Naypyidaw", "kyat"),
    ("kamboja", "Kamboja", "Phnom Penh", "riel"),
    ("laos", "Laos", "Vientiane", "kip"),
    (
        "brunei darussalam",
        "Brunei Darussalam",
        "Bandar Seri Begawan",
        "dolar Brunei",
    ),
    (
        "brunei",
        "Brunei Darussalam",
        "Bandar Seri Begawan",
        "dolar Brunei",
    ),
    (
        "selandia baru",
        "Selandia Baru",
        "Wellington",
        "dolar Selandia Baru",
    ),
    ("iran", "Iran", "Teheran", "rial"),
    ("irak", "Irak", "Bagdad", "dinar Irak"),
    (
        "amerika serikat",
        "Amerika Serikat",
        "Washington, D.C.",
        "dolar Amerika Serikat",
    ),
    (
        "amerika",
        "Amerika Serikat",
        "Washington, D.C.",
        "dolar Amerika Serikat",
    ),
    ("taiwan", "Taiwan", "Taipei", "dolar Taiwan baru"),
    ("hong kong", "Hong Kong", "Hong Kong", "dolar Hong Kong"),
    ("mongolia", "Mongolia", "Ulaanbaatar", "tugrik"),
    ("nepal", "Nepal", "Kathmandu", "rupee Nepal"),
    (
        "sri lanka",
        "Sri Lanka",
        "Sri Jayawardenepura Kotte",
        "rupee Sri Lanka",
    ),
    ("afganistan", "Afganistan", "Kabul", "afghani"),
    ("kazakhstan", "Kazakhstan", "Astana", "tenge"),
    ("uzbekistan", "Uzbekistan", "Tashkent", "som"),
    ("qatar", "Qatar", "Doha", "riyal Qatar"),
    ("uni emirat arab", "Uni Emirat Arab", "Abu Dhabi", "dirham"),
    ("kuwait", "Kuwait", "Kota Kuwait", "dinar Kuwait"),
    ("oman", "Oman", "Muskat", "rial Oman"),
    ("yordania", "Yordania", "Amman", "dinar Yordania"),
    ("lebanon", "Lebanon", "Beirut", "pound Lebanon"),
    ("israel", "Israel", "Yerusalem", "syekel"),
    ("palestina", "Palestina", "Ramallah", "syekel"),
    ("yaman", "Yaman", "Sanaa", "rial Yaman"),
    ("suriah", "Suriah", "Damaskus", "pound Suriah"),
    ("swiss", "Swiss", "Bern", "franc Swiss"),
    ("austria", "Austria", "Wina", "euro"),
    ("belgia", "Belgia", "Brussels", "euro"),
    ("swedia", "Swedia", "Stockholm", "krona Swedia"),
    ("norwegia", "Norwegia", "Oslo", "krone Norwegia"),
    ("denmark", "Denmark", "Kopenhagen", "krone Denmark"),
    ("finlandia", "Finlandia", "Helsinki", "euro"),
    ("irlandia", "Irlandia", "Dublin", "euro"),
    ("polandia", "Polandia", "Warsawa", "zloty"),
    ("ukraina", "Ukraina", "Kyiv", "hryvnia"),
    ("yunani", "Yunani", "Athena", "euro"),
    ("hungaria", "Hungaria", "Budapest", "forint"),
    ("ceko", "Ceko", "Praha", "koruna Ceko"),
    ("rumania", "Rumania", "Bukares", "leu"),
    (
        "bulgaria",
        "Bulgaria",
        "Sofia",
        "euro (sejak 1 Januari 2026)",
    ),
    ("kroasia", "Kroasia", "Zagreb", "euro"),
    ("serbia", "Serbia", "Beograd", "dinar Serbia"),
    ("islandia", "Islandia", "Reykjavik", "krona Islandia"),
    ("afrika selatan", "Afrika Selatan", "Pretoria", "rand"),
    ("nigeria", "Nigeria", "Abuja", "naira"),
    ("kenya", "Kenya", "Nairobi", "syiling Kenya"),
    ("etiopia", "Etiopia", "Addis Ababa", "birr"),
    ("maroko", "Maroko", "Rabat", "dirham Maroko"),
    ("aljazair", "Aljazair", "Aljir", "dinar Aljazair"),
    ("tunisia", "Tunisia", "Tunis", "dinar Tunisia"),
    ("ghana", "Ghana", "Accra", "cedi"),
    ("chili", "Chili", "Santiago", "peso Chili"),
    ("peru", "Peru", "Lima", "sol"),
    ("kolombia", "Kolombia", "Bogota", "peso Kolombia"),
    ("venezuela", "Venezuela", "Caracas", "bolivar"),
    ("ekuador", "Ekuador", "Quito", "dolar Amerika Serikat"),
    ("bolivia", "Bolivia", "Sucre", "boliviano"),
    ("uruguay", "Uruguay", "Montevideo", "peso Uruguay"),
    ("paraguay", "Paraguay", "Asuncion", "guarani"),
    ("kuba", "Kuba", "Havana", "peso Kuba"),
    ("panama", "Panama", "Kota Panama", "balboa"),
    (
        "timor leste",
        "Timor Leste",
        "Dili",
        "dolar Amerika Serikat",
    ),
    ("papua nugini", "Papua Nugini", "Port Moresby", "kina"),
    ("fiji", "Fiji", "Suva", "dolar Fiji"),
    ("slowakia", "Slowakia", "Bratislava", "euro"),
    ("slovenia", "Slovenia", "Ljubljana", "euro"),
    ("estonia", "Estonia", "Tallinn", "euro"),
    ("latvia", "Latvia", "Riga", "euro"),
    ("lituania", "Lituania", "Vilnius", "euro"),
    ("belarusia", "Belarusia", "Minsk", "rubel Belarusia"),
    ("moldova", "Moldova", "Chisinau", "leu Moldova"),
    ("albania", "Albania", "Tirana", "lek"),
    ("makedonia utara", "Makedonia Utara", "Skopje", "denar"),
    ("montenegro", "Montenegro", "Podgorica", "euro"),
    (
        "bosnia",
        "Bosnia dan Herzegovina",
        "Sarajevo",
        "mark konvertibel",
    ),
    ("luksemburg", "Luksemburg", "Luksemburg", "euro"),
    ("malta", "Malta", "Valletta", "euro"),
    ("monako", "Monako", "Monako", "euro"),
    ("andorra", "Andorra", "Andorra la Vella", "euro"),
    ("liechtenstein", "Liechtenstein", "Vaduz", "franc Swiss"),
    ("san marino", "San Marino", "San Marino", "euro"),
    ("vatikan", "Vatikan", "Kota Vatikan", "euro"),
    ("siprus", "Siprus", "Nikosia", "euro"),
    ("georgia", "Georgia", "Tbilisi", "lari"),
    ("armenia", "Armenia", "Yerevan", "dram"),
    ("azerbaijan", "Azerbaijan", "Baku", "manat"),
    ("kirgistan", "Kirgistan", "Bishkek", "som Kirgistan"),
    ("tajikistan", "Tajikistan", "Dushanbe", "somoni"),
    (
        "turkmenistan",
        "Turkmenistan",
        "Ashgabat",
        "manat Turkmenistan",
    ),
    ("bhutan", "Bhutan", "Thimphu", "ngultrum"),
    ("maladewa", "Maladewa", "Male", "rufiyaa"),
    ("kosta rika", "Kosta Rika", "San Jose", "colon"),
    ("guatemala", "Guatemala", "Kota Guatemala", "quetzal"),
    ("honduras", "Honduras", "Tegucigalpa", "lempira"),
    ("nikaragua", "Nikaragua", "Managua", "cordoba"),
    (
        "dominika",
        "Republik Dominika",
        "Santo Domingo",
        "peso Dominika",
    ),
    ("jamaika", "Jamaika", "Kingston", "dolar Jamaika"),
    ("bahama", "Bahama", "Nassau", "dolar Bahama"),
    ("sudan", "Sudan", "Khartoum", "pound Sudan"),
    ("libya", "Libya", "Tripoli", "dinar Libya"),
    ("uganda", "Uganda", "Kampala", "syiling Uganda"),
    ("tanzania", "Tanzania", "Dodoma", "syiling Tanzania"),
    ("angola", "Angola", "Luanda", "kwanza"),
    ("mozambik", "Mozambik", "Maputo", "metikal"),
    ("madagaskar", "Madagaskar", "Antananarivo", "ariary"),
    ("kamerun", "Kamerun", "Yaounde", "franc CFA"),
    ("senegal", "Senegal", "Dakar", "franc CFA"),
    ("zimbabwe", "Zimbabwe", "Harare", "ZiG (sejak April 2024)"),
    ("zambia", "Zambia", "Lusaka", "kwacha"),
    ("botswana", "Botswana", "Gaborone", "pula"),
    ("namibia", "Namibia", "Windhoek", "dolar Namibia"),
    // Alias bahasa Inggris: "capital of Australia" dan
    // "capital of Japan" wajib mengenai negara yang disebut
    // persis, bukan negara tetangga dari contoh/cache mirip.
    ("japan", "Jepang", "Tokyo", "yen"),
    ("south korea", "Korea Selatan", "Seoul", "won"),
    ("north korea", "Korea Utara", "Pyongyang", "won Korea Utara"),
    ("singapore", "Singapura", "Singapura", "dolar Singapura"),
    ("philippines", "Filipina", "Manila", "peso"),
    ("england", "Inggris", "London", "pound sterling"),
    (
        "united kingdom",
        "Britania Raya",
        "London",
        "pound sterling",
    ),
    ("france", "Prancis", "Paris", "euro"),
    ("germany", "Jerman", "Berlin", "euro"),
    ("italy", "Italia", "Roma", "euro"),
    ("spain", "Spanyol", "Madrid", "euro"),
    ("netherlands", "Belanda", "Amsterdam", "euro"),
    ("russia", "Rusia", "Moskow", "rubel"),
    ("turkey", "Turki", "Ankara", "lira"),
    ("egypt", "Mesir", "Kairo", "pound Mesir"),
    ("brazil", "Brasil", "Brasilia", "real"),
    ("canada", "Kanada", "Ottawa", "dolar Kanada"),
    ("mexico", "Meksiko", "Mexico City", "peso Meksiko"),
    ("saudi arabia", "Arab Saudi", "Riyadh", "riyal"),
    (
        "new zealand",
        "Selandia Baru",
        "Wellington",
        "dolar Selandia Baru",
    ),
    (
        "united states",
        "Amerika Serikat",
        "Washington, D.C.",
        "dolar Amerika Serikat",
    ),
];

const UNSUR: &[(&str, &str)] = &[
    ("emas", "Au"),
    ("perak", "Ag"),
    ("besi", "Fe"),
    ("tembaga", "Cu"),
    ("aluminium", "Al"),
    ("aluminum", "Al"),
    ("oksigen", "O"),
    ("hidrogen", "H"),
    ("karbon", "C"),
    ("nitrogen", "N"),
    ("kalsium", "Ca"),
    ("natrium", "Na"),
    ("kalium", "K"),
    ("seng", "Zn"),
    ("timah", "Sn"),
    ("timbal", "Pb"),
    ("merkuri", "Hg"),
    ("raksa", "Hg"),
    ("belerang", "S"),
    ("fosfor", "P"),
    ("klor", "Cl"),
    ("helium", "He"),
    ("neon", "Ne"),
    ("silikon", "Si"),
    ("magnesium", "Mg"),
    ("platina", "Pt"),
    ("uranium", "U"),
    ("nikel", "Ni"),
];

const KATA_KERJA: &[&str] = &[
    "berlari",
    "berjalan",
    "makan",
    "minum",
    "tidur",
    "membaca",
    "menulis",
    "melihat",
    "mendengar",
    "berbicara",
    "pergi",
    "datang",
    "duduk",
    "berdiri",
    "belajar",
    "bermain",
    "bekerja",
    "memasak",
    "membeli",
    "menjual",
    "membuka",
    "menutup",
    "mengambil",
    "memberi",
    "mencari",
    "berenang",
    "melompat",
    "tertawa",
    "menangis",
    "menyanyi",
    "menari",
    "mengajar",
    "membantu",
    "menolong",
    "membuat",
    "menemukan",
    "mengirim",
    "menerima",
    "memakai",
    "menggunakan",
    "menyimpan",
    "menitipkan",
    "membawa",
    "memegang",
    "memiliki",
    "menjadi",
    "bernama",
    "tinggal",
    "hidup",
    "mati",
    "jatuh",
    "naik",
    "turun",
    "masuk",
    "keluar",
    "pulang",
    "berangkat",
    "tiba",
    "sampai",
    "menunggu",
    "bertemu",
    "berbicara",
    "bertanya",
    "menjawab",
    "bercerita",
    "berpikir",
    "merasa",
    "ingin",
    "mau",
    "suka",
    "cinta",
    "benci",
    "tahu",
    "kenal",
    "ingat",
    "lupa",
    "melihat",
    "mendengar",
    "merasakan",
    "mencium",
    "menyentuh",
    "memukul",
    "menendang",
    "melempar",
    "menangkap",
    "memotong",
    "menggambar",
    "melukis",
    "mewarnai",
    "membersihkan",
    "mencuci",
    "menyapu",
    "mengepel",
    "merapikan",
    "merawat",
    "menjaga",
    "melindungi",
    "menghormati",
    "menghargai",
    "berlatih",
    "berolahraga",
    "berkebun",
    "bertani",
    "berdagang",
    "berjualan",
    "berbelanja",
    "berlibur",
    "berwisata",
    "berkemah",
    "mendaki",
    "memancing",
    "berburu",
    "menyelam",
    "bersepeda",
    "berkendara",
    "terbang",
    "berlayar",
    "berenang",
    "melompat",
    "berlari",
    "berjalan",
    "berdiri",
    "duduk",
    "tidur",
    "bangun",
    "mandi",
    "makan",
    "minum",
    "memasak",
    "membaca",
    "menulis",
    "belajar",
    "bekerja",
    "bermain",
    "tertawa",
    "menangis",
    "tersenyum",
    "berteriak",
    "berbisik",
    "berdoa",
    "beribadah",
    "bersyukur",
    "berharap",
    "berusaha",
    "berjuang",
    "berhasil",
    "gagal",
    "menang",
    "kalah",
    "berhenti",
    "mulai",
    "selesai",
    "lanjut",
    "kembali",
    "pergi",
    "datang",
];
const KATA_BENDA: &[&str] = &[
    "meja", "kursi", "buku", "rumah", "kucing", "anjing", "sekolah", "guru", "teman", "mobil",
    "kota", "anak", "ibu", "ayah", "pohon", "bunga", "matahari", "bulan", "laut", "gunung",
    "pintu", "jendela", "kamar", "pasar", "toko", "kantor", "sepeda", "kereta", "pesawat", "baju",
    "sepatu", "tas", "telepon", "komputer", "kertas", "pensil", "lagu", "musik", "kepala", "mata",
    "tangan", "kaki", "air", "api", "tanah",
];
const KATA_SIFAT: &[&str] = &[
    "cantik", "indah", "besar", "kecil", "cepat", "lambat", "senang", "sedih", "pintar", "kuat",
    "lemah", "tinggi", "rendah", "panas", "dingin", "bersih", "kotor", "mahal", "murah", "baik",
    "buruk", "rajin", "malas", "berani", "takut", "mudah", "sulit", "baru", "lama", "jauh",
    "dekat",
];

/// Rentang inti vokal (nukleus) tiap suku kata. Diftong
/// ai/au/oi/ei satu inti; vokal kembar aa/ii/uu/ee/oo dan
/// rangkaian vokal lain (ia, ua, io) masing-masing inti
/// sendiri, sesuai pemenggalan bahasa Indonesia.
fn inti_suku_kata(kata: &str) -> Vec<(usize, usize)> {
    let huruf: Vec<char> = kata.chars().collect();
    let vokal = |c: char| matches!(c, 'a' | 'i' | 'u' | 'e' | 'o');
    let mut inti = Vec::new();
    let mut i = 0;
    while i < huruf.len() {
        if vokal(huruf[i]) {
            let diftong = i + 1 < huruf.len()
                && matches!(
                    (huruf[i], huruf[i + 1]),
                    ('a', 'i') | ('a', 'u') | ('o', 'i') | ('e', 'i')
                );
            if diftong {
                inti.push((i, i + 2));
                i += 2;
            } else {
                inti.push((i, i + 1));
                i += 1;
            }
        } else {
            i += 1;
        }
    }
    inti
}

/// Pengecualian hiatus yang umum: ai/oi di kata ini bukan
/// diftong (a-ir, la-in, ko-in, na-if, ka-i-dah).
fn suku_kata_pengecualian(kata: &str) -> Option<usize> {
    match kata {
        "air" => Some(2),
        "lain" => Some(2),
        "koin" => Some(2),
        "naif" => Some(2),
        "kaidah" => Some(3),
        "sains" => Some(1),
        "baik" => Some(1),
        "main" => Some(1),
        _ => None,
    }
}

/// Pemenggalan suku kata sederhana: satu konsonan di antara
/// dua inti menjadi awal suku berikutnya, dua konsonan atau
/// lebih dipecah sesudah konsonan pertama; gugus ng/ny/kh/sy
/// tidak dipecah.
fn penggal_suku_kata(kata: &str) -> Vec<String> {
    if suku_kata_pengecualian(kata).is_some() {
        return match kata {
            "air" => vec!["a".into(), "ir".into()],
            "lain" => vec!["la".into(), "in".into()],
            "koin" => vec!["ko".into(), "in".into()],
            "naif" => vec!["na".into(), "if".into()],
            "kaidah" => vec!["ka".into(), "i".into(), "dah".into()],
            _ => vec![kata.to_string()],
        };
    }
    let huruf: Vec<char> = kata.chars().collect();
    let inti = inti_suku_kata(kata);
    if inti.len() <= 1 {
        return vec![kata.to_string()];
    }
    let mut batas = Vec::new();
    for pasangan in inti.windows(2) {
        let akhir = pasangan[0].1;
        let awal_berikut = pasangan[1].0;
        let gugus: String = huruf[akhir..awal_berikut].iter().collect();
        let titik = if gugus.is_empty() {
            awal_berikut
        } else if gugus.len() == 1 || matches!(gugus.as_str(), "ng" | "ny" | "kh" | "sy") {
            akhir
        } else if gugus.starts_with("ng")
            || gugus.starts_with("ny")
            || gugus.starts_with("kh")
            || gugus.starts_with("sy")
        {
            akhir + 2
        } else {
            akhir + 1
        };
        batas.push(titik);
    }
    let mut hasil = Vec::new();
    let mut mulai = 0;
    for titik in batas {
        hasil.push(huruf[mulai..titik].iter().collect());
        mulai = titik;
    }
    hasil.push(huruf[mulai..].iter().collect());
    hasil
}

fn jawab_suku_kata(teks: &str) -> Option<String> {
    let lower = rendah(teks);
    if !lower.contains("suku kata") {
        return None;
    }
    let kata = kata_ditanya(teks, &["kata"])?;
    let kata = kata.trim().trim_matches(['\'', '"']).to_string();
    if kata.is_empty() || kata.split_whitespace().count() > 1 {
        // Belum tahu persis: None supaya naik ke guru.
        return None;
    }
    // Kata ulang berstrip dihitung per bagian.
    let bagian: Vec<String> = kata.split('-').flat_map(penggal_suku_kata).collect();
    if bagian.is_empty() || inti_suku_kata(&kata.replace('-', "")).is_empty() {
        return None;
    }
    Some(format!(
        "Kata '{kata}' terdiri dari {} suku kata, Bos: {}.",
        bagian.len(),
        bagian.join("-")
    ))
}

/// Apakah token tampak kata kerja: daftar umum, atau awalan
/// me-/ber-/ter-/di- yang bukan kata benda/sifat yang dikenal.
fn tampak_kata_kerja(kata: &str) -> bool {
    if KATA_KERJA.contains(&kata) {
        return true;
    }
    if KATA_BENDA.contains(&kata) || KATA_SIFAT.contains(&kata) {
        return false;
    }
    const BUKAN_KERJA: &[&str] = &[
        "meja", "merah", "melati", "mentega", "merica", "berita", "beras", "beranda", "terigu",
        "terasi", "dinding", "dinas", "diri", "diam", "dia", "menara", "menteri", "mengapa",
        "memang", "menurut", "terhadap", "terima", "berikut", "bersama", "berupa", "terdiri",
        "terletak", "termasuk", "menjadi",
    ];
    if BUKAN_KERJA.contains(&kata) {
        return kata == "menjadi";
    }
    kata.len() >= 5
        && (kata.starts_with("me")
            || kata.starts_with("ber")
            || kata.starts_with("ter")
            || kata.starts_with("di"))
}

/// Unsur kalimat sederhana (subjek, predikat, objek,
/// pelengkap, keterangan) dari kalimat berkutip. Aturannya
/// pola dasar S-P-O-K bahasa Indonesia; unsur yang tidak
/// jelas tidak dikarang.
fn jawab_unsur_kalimat(teks: &str) -> Option<String> {
    let lower = rendah(teks);
    let peran = ["subjek", "predikat", "objek", "pelengkap", "keterangan"]
        .into_iter()
        .filter(|p| lower.contains(p))
        .collect::<Vec<_>>();
    if peran.is_empty() || !lower.contains("kalimat") {
        return None;
    }
    let kalimat = dalam_kutip(teks).filter(|k| k.split_whitespace().count() >= 2)?;
    let kata_asli: Vec<String> = kalimat
        .split_whitespace()
        .map(|k| k.trim_matches([',', '.', '!', '?', ';', ':']).to_string())
        .filter(|k| !k.is_empty())
        .collect();
    let kata: Vec<String> = kata_asli.iter().map(|k| rendah(k)).collect();
    if kata.len() < 2 {
        return None;
    }
    const KATA_DEPAN: &[&str] = &[
        "di", "ke", "dari", "pada", "untuk", "dengan", "karena", "saat", "ketika", "sebelum",
        "sesudah", "setelah", "tanpa", "oleh", "tentang", "seperti", "hingga", "sampai",
    ];
    const PENOLONG: &[&str] = &[
        "sedang", "sudah", "telah", "akan", "masih", "tidak", "bukan", "belum", "pernah", "harus",
        "bisa", "dapat", "mau", "ingin",
    ];
    // Keterangan waktu di depan kalimat bukan subjek.
    let mut awal = 0;
    while awal < kata.len()
        && matches!(
            kata[awal].as_str(),
            "kemarin" | "tadi" | "besok" | "lusa" | "sekarang" | "nanti"
        )
    {
        awal += 1;
    }
    let gabung = |rentang: std::ops::Range<usize>| -> Option<String> {
        if rentang.start >= rentang.end || rentang.end > kata_asli.len() {
            None
        } else {
            Some(kata_asli[rentang].join(" "))
        }
    };
    let (subjek, predikat, objek, pelengkap, keterangan);
    if let Some(pos) = kata
        .iter()
        .position(|k| matches!(k.as_str(), "adalah" | "ialah" | "yaitu"))
    {
        subjek = gabung(awal..pos);
        predikat = gabung(pos..kata.len());
        objek = None;
        pelengkap = None;
        keterangan = None;
    } else {
        // Predikat: kata kerja pertama sesudah subjek, atau
        // kata sifat/benda penutup pada kalimat nominal.
        let pos_kerja = (awal + 1..kata.len()).find(|&i| tampak_kata_kerja(&kata[i]));
        let pos_predikat = match pos_kerja {
            Some(p) => {
                // Kata penolong tepat sebelum kata kerja ikut
                // predikat ("adik sedang membaca").
                let mut p = p;
                while p > awal + 1 && PENOLONG.contains(&kata[p - 1].as_str()) {
                    p -= 1;
                }
                p
            }
            None => {
                // Kalimat nominal: predikat mulai dari kata
                // sifat/benda sesudah subjek satu-dua kata.
                let mut p = awal + 1;
                if kata.get(p).map(String::as_str) == Some("itu")
                    || kata.get(p).map(String::as_str) == Some("ini")
                {
                    p += 1;
                }
                if p >= kata.len() {
                    // Pola belum jelas: None, naik ke guru.
                    return None;
                }
                p
            }
        };
        subjek = gabung(awal..pos_predikat);
        let akhir_predikat = if let Some(pos) = pos_kerja {
            pos + 1
        } else {
            kata.len()
        };
        predikat = gabung(pos_predikat..akhir_predikat);
        // Sesudah predikat kerja: frasa kata depan adalah
        // keterangan; sisanya objek, kecuali sesudah
        // menjadi/bernama yang menjadi pelengkap.
        let sisa_awal = akhir_predikat;
        let pos_depan = (sisa_awal..kata.len()).find(|&i| KATA_DEPAN.contains(&kata[i].as_str()));
        let akhir_objek = pos_depan.unwrap_or(kata.len());
        let kata_kerja = pos_kerja.map(|p| kata[p].as_str()).unwrap_or("");
        if matches!(kata_kerja, "menjadi" | "bernama" | "termasuk") {
            pelengkap = gabung(sisa_awal..akhir_objek);
            objek = None;
        } else {
            objek = gabung(sisa_awal..akhir_objek);
            pelengkap = None;
        }
        keterangan = pos_depan.and_then(|p| gabung(p..kata.len()));
    }
    let nilai = |p: &str| -> Option<&String> {
        match p {
            "subjek" => subjek.as_ref(),
            "predikat" => predikat.as_ref(),
            "objek" => objek.as_ref(),
            "pelengkap" => pelengkap.as_ref(),
            _ => keterangan.as_ref(),
        }
    };
    if peran.len() == 1 {
        let p = peran[0];
        // Pola jelas tetapi unsur memang tidak ada adalah
        // jawaban benar ("tidak ada objek"), bukan
        // belum-tahu; pola tak jelas sudah None di atas.
        return Some(match nilai(p) {
            Some(v) => format!(
                "Dalam kalimat '{kalimat}', {p}nya adalah '{v}', Bos."
            ),
            None => format!(
                "Dalam kalimat '{kalimat}' tidak ada {p}, Bos."
            ),
        });
    }
    let mut baris = vec![format!("Unsur kalimat '{kalimat}', Bos:")];
    for p in ["subjek", "predikat", "objek", "pelengkap", "keterangan"] {
        if peran.contains(&p) {
            baris.push(match nilai(p) {
                Some(v) => format!("- {p}: {v}"),
                None => format!("- {p}: tidak ada"),
            });
        }
    }
    Some(baris.join("\n"))
}

/// Semua frasa berkutip, urut kemunculannya.
fn semua_kutip(teks: &str) -> Vec<String> {
    let mut hasil = Vec::new();
    let mut sisa = teks;
    while let Some(pos) = sisa.find(['\'', '"']) {
        let kutip = sisa[pos..].chars().next().unwrap();
        let sesudah = &sisa[pos + kutip.len_utf8()..];
        let Some(akhir) = sesudah.find(kutip) else {
            break;
        };
        let isi = sesudah[..akhir].trim();
        if !isi.is_empty() {
            hasil.push(isi.to_string());
        }
        sisa = &sesudah[akhir + kutip.len_utf8()..];
    }
    hasil
}

/// Awalan dengan alomorf nasal: (bentuk permukaan, bentuk
/// dasar imbuhan, huruf awal kata dasar yang luluh).
const AWALAN_NASAL: &[(&str, &str, Option<char>)] = &[
    ("meny", "me-", Some('s')),
    ("meng", "me-", Some('k')),
    ("men", "me-", Some('t')),
    ("mem", "me-", Some('p')),
    ("me", "me-", None),
    ("peny", "pe-", Some('s')),
    ("peng", "pe-", Some('k')),
    ("pen", "pe-", Some('t')),
    ("pem", "pe-", Some('p')),
    ("pe", "pe-", None),
    ("per", "per-", None),
    ("ber", "ber-", None),
    ("bel", "ber-", None),
    ("be", "ber-", None),
    ("ter", "ter-", None),
    ("di", "di-", None),
    ("ke", "ke-", None),
    ("se", "se-", None),
    ("pel", "pe-", None),
];

fn cocok_awalan(turunan: &str, dasar: &str) -> Option<(&'static str, &'static str, bool)> {
    for (permukaan, bentuk, luluh) in AWALAN_NASAL {
        let Some(sisa) = turunan.strip_prefix(permukaan) else {
            continue;
        };
        if sisa == dasar {
            return Some((permukaan, bentuk, false));
        }
        if let Some(huruf) = luluh {
            if dasar.len() > 1 && dasar.starts_with(*huruf) && &dasar[1..] == sisa {
                return Some((permukaan, bentuk, true));
            }
        }
        // belajar = ber- + ajar (r luluh), pelajar = pe- + ajar.
        if matches!(*permukaan, "bel" | "pel") && sisa == dasar {
            return Some((permukaan, bentuk, false));
        }
    }
    None
}

fn jawab_imbuhan(teks: &str) -> Option<String> {
    let lower = rendah(teks);
    if !(lower.contains("imbuhan")
        || lower.contains("awalan")
        || lower.contains("akhiran")
        || lower.contains("sisipan")
        || lower.contains("kata dasar"))
    {
        return None;
    }
    let kutip = semua_kutip(teks);
    let tokens = kata_kata(teks);
    // Kata turunan: kutip pertama, atau kata sesudah "kata".
    let turunan = kutip
        .first()
        .map(|k| rendah(k))
        .or_else(|| kata_ditanya(teks, &["kata"]))?;
    let turunan = turunan.trim().to_string();
    if turunan.split_whitespace().count() != 1 {
        return None;
    }
    // Kata dasar: kutip kedua, atau kata sesudah "dari".
    let dasar = kutip.get(1).map(|k| rendah(k)).or_else(|| {
        tokens
            .iter()
            .position(|t| t == "dari")
            .and_then(|p| tokens.get(p + 1).cloned())
            .filter(|k| *k != turunan && !matches!(k.as_str(), "kata" | "apa"))
    });
    if lower.contains("kata dasar") && dasar.is_none() {
        // Tebak kata dasar dengan melepas awalan/akhiran yang
        // dikenal, termasuk huruf yang luluh.
        let mut kata = turunan.clone();
        for akhiran in ["kan", "an", "i"] {
            // berlari/berdiri: -i bukan akhiran, kata dasarnya
            // lari/diri.
            if akhiran == "i" && kata.starts_with("ber") {
                continue;
            }
            if akhiran == "an" && matches!(kata.as_str(), "berjalan" | "bermakan") {
                continue;
            }
            if let Some(sisa) = kata.strip_suffix(akhiran) {
                if sisa.len() >= 3 {
                    kata = sisa.to_string();
                    break;
                }
            }
        }
        // Lepas awalan berulang: memperbaiki -> perbaik -> baik.
        loop {
            let mut berubah = false;
            let mut urut: Vec<_> = AWALAN_NASAL.iter().collect();
            urut.sort_by_key(|x| std::cmp::Reverse(x.0.len()));
            for (permukaan, _, luluh) in urut {
                if let Some(sisa) = kata.strip_prefix(permukaan) {
                    if sisa.len() >= 3 {
                        kata = match luluh {
                            Some(h) if sisa.chars().next().is_some_and(|c| "aiueo".contains(c)) => {
                                format!("{h}{sisa}")
                            }
                            _ => sisa.to_string(),
                        };
                        berubah = true;
                        break;
                    }
                }
            }
            if !berubah {
                break;
            }
        }
        if kata != turunan {
            if turunan == "berenang" {
                kata = "renang".to_string();
            }
            return Some(format!("Kata dasar dari '{turunan}' adalah '{kata}', Bos."));
        }
        return None;
    }
    let Some(dasar) = dasar else {
        // Konfiks lebih dulu: ketiduran = ke-...-an + tidur,
        // bukan awalan ke- + tiduran. Frasa imbuhan terpanjang
        // yang menang atas potongannya.
        for (awalan, bentuk) in [("ke", "ke-"), ("per", "per-"), ("pe", "pe-"), ("ber", "ber-")] {
            if matches!(turunan.as_str(), "berjalan" | "bermakan" | "bermain") {
                break;
            }
            if let Some(tengah) = turunan
                .strip_prefix(awalan)
                .and_then(|sisa| sisa.strip_suffix("an"))
            {
                if tengah.len() >= 3 {
                    return Some(format!(
                        "Imbuhan pada kata '{turunan}' adalah konfiks {bentuk}...-an dengan kata dasar '{tengah}', Bos."
                    ));
                }
            }
        }
        // Hanya kata turunan disebut: laporkan awalan/akhiran
        // permukaannya.
        for (permukaan, bentuk, luluh) in AWALAN_NASAL {
            if let Some(sisa) = turunan.strip_prefix(permukaan) {
                if sisa.len() >= 3 {
                    let dasar_tebak = match luluh {
                        Some(h) if sisa.chars().next().is_some_and(|c| "aiueo".contains(c)) => {
                            format!("{h}{sisa}")
                        }
                        _ => sisa.to_string(),
                    };
                    return Some(format!(
                        "Imbuhan pada kata '{turunan}' adalah awalan {bentuk} (bentuk {permukaan}-) dengan kata dasar '{dasar_tebak}', Bos."
                    ));
                }
            }
        }
        for akhiran in ["kan", "an", "i", "nya"] {
            if let Some(sisa) = turunan.strip_suffix(akhiran) {
                if sisa.len() >= 3 {
                    return Some(format!(
                        "Imbuhan pada kata '{turunan}' adalah akhiran -{akhiran} dengan kata dasar '{sisa}', Bos."
                    ));
                }
            }
        }
        return None;
    };
    let dasar = dasar.trim().to_string();
    if turunan == dasar {
        return Some(format!(
            "Kata '{turunan}' tidak memakai imbuhan dari kata dasar '{dasar}', Bos."
        ));
    }
    // Konfiks awalan + akhiran: ke-...-an, pe-...-an,
    // ber-...-an, me-...-kan/-i, di-...-kan/-i, per-...-an.
    for akhiran in ["kan", "an", "i"] {
        if let Some(tengah) = turunan.strip_suffix(akhiran) {
            if let Some((permukaan, bentuk, luluh)) = cocok_awalan(tengah, &dasar) {
                let catatan_luluh = if luluh {
                    "; huruf awal kata dasar luluh".to_string()
                } else {
                    String::new()
                };
                return Some(format!(
                    "Imbuhan yang membentuk '{turunan}' dari '{dasar}' adalah konfiks {bentuk}...-{akhiran} (bentuk {permukaan}-...-{akhiran}{catatan_luluh}), Bos."
                ));
            }
        }
    }
    if let Some((permukaan, bentuk, luluh)) = cocok_awalan(&turunan, &dasar) {
        let catatan = if luluh {
            format!(
                " (bentuk {permukaan}- sebelum kata dasar '{dasar}'; huruf {} luluh)",
                dasar.chars().next().unwrap_or('-')
            )
        } else if permukaan != bentuk.trim_end_matches('-') {
            format!(" (bentuk {permukaan}-)")
        } else {
            String::new()
        };
        return Some(format!(
            "Imbuhan yang membentuk '{turunan}' dari '{dasar}' adalah awalan {bentuk}{catatan}, Bos. Jadi {turunan} = {permukaan}- + {dasar}."
        ));
    }
    for akhiran in ["kan", "an", "i", "nya", "ku", "mu", "lah", "kah"] {
        if turunan.strip_suffix(akhiran) == Some(dasar.as_str()) {
            return Some(format!(
                "Imbuhan yang membentuk '{turunan}' dari '{dasar}' adalah akhiran -{akhiran}, Bos."
            ));
        }
    }
    // Sisipan -el-/-em-/-er- sesudah huruf pertama kata dasar.
    if dasar.len() >= 2 {
        for sisipan in ["el", "em", "er"] {
            let bentuk = format!("{}{}{}", &dasar[..1], sisipan, &dasar[1..]);
            if turunan == bentuk {
                return Some(format!(
                    "Imbuhan yang membentuk '{turunan}' dari '{dasar}' adalah sisipan -{sisipan}-, Bos."
                ));
            }
        }
    }
    None
}

/// Homonim umum: (kata, [(makna, kata petunjuk konteks)]).
type MaknaHomonim = &'static [(&'static str, &'static [&'static str])];
const HOMONIM: &[(&str, MaknaHomonim)] = &[
    (
        "bisa",
        &[
            ("racun", &["ular", "berbisa", "racun", "gigitan", "patuk"]),
            (
                "kemampuan",
                &["dapat", "mampu", "sanggup", "boleh", "pandai"],
            ),
        ],
    ),
    (
        "tahu",
        &[
            ("makanan", &["goreng", "tempe", "kedelai", "lauk", "isi"]),
            ("mengetahui", &["paham", "mengerti", "kenal", "sadar"]),
        ],
    ),
    (
        "apel",
        &[
            ("buah", &["merah", "pohon", "manis", "makan", "buah"]),
            (
                "upacara",
                &["pagi", "bendera", "baris", "lapangan", "upacara"],
            ),
        ],
    ),
    (
        "genting",
        &[
            ("atap", &["rumah", "bocor", "hujan", "atap"]),
            (
                "kritis",
                &["keadaan", "situasi", "darurat", "tegang", "kritis"],
            ),
        ],
    ),
    (
        "bulan",
        &[
            ("satelit bumi", &["langit", "malam", "purnama", "bintang"]),
            (
                "satuan waktu",
                &["januari", "februari", "tanggal", "kalender", "tahun"],
            ),
        ],
    ),
    (
        "bunga",
        &[
            ("tumbuhan", &["mawar", "mekar", "taman", "harum"]),
            (
                "imbalan pinjaman",
                &["bank", "pinjaman", "persen", "kredit"],
            ),
        ],
    ),
    (
        "kaki",
        &[
            (
                "anggota tubuh",
                &["berjalan", "sepatu", "melangkah", "lari"],
            ),
            ("bagian bawah", &["gunung", "meja", "bukit", "langit"]),
        ],
    ),
    (
        "mata",
        &[
            (
                "organ penglihatan",
                &["melihat", "kacamata", "berkedip", "menatap"],
            ),
            ("bagian tajam", &["pisau", "jarum", "kail"]),
        ],
    ),
    (
        "kepala",
        &[
            ("bagian tubuh", &["rambut", "topi", "leher", "pusing"]),
            (
                "pemimpin",
                &["sekolah", "dinas", "keluarga", "desa", "kantor"],
            ),
        ],
    ),
    (
        "jalan",
        &[
            (
                "tempat lalu lintas",
                &["raya", "aspal", "kendaraan", "macet"],
            ),
            ("cara", &["keluar", "penyelesaian", "hidup", "pintas"]),
        ],
    ),
];

fn jawab_homonim(teks: &str) -> Option<String> {
    let lower = rendah(teks);
    if !(lower.contains("berkaitan dengan")
        || lower.contains("berarti")
        || lower.contains("artinya")
        || lower.contains("homonim"))
    {
        return None;
    }
    let kutip = semua_kutip(teks);
    let kata = kutip.first().map(|k| rendah(k))?;
    let (_, makna_daftar) = HOMONIM.iter().find(|(k, _)| *k == kata)?;
    let kalimat = kutip.get(1).map(|k| rendah(k)).unwrap_or_default();
    // Pilihan sesudah "berkaitan dengan X atau Y".
    let pilihan: Vec<String> = lower
        .split("berkaitan dengan")
        .nth(1)
        .map(|sisa| {
            sisa.trim()
                .trim_end_matches(['?', '.', '!'])
                .split(" atau ")
                .map(|p| p.trim().to_string())
                .collect()
        })
        .unwrap_or_default();
    let mut terbaik: Option<(&str, usize)> = None;
    for (makna, petunjuk) in *makna_daftar {
        let mut skor = petunjuk
            .iter()
            .filter(|p| {
                kalimat
                    .split(|c: char| !c.is_ascii_alphanumeric())
                    .any(|t| t == **p)
            })
            .count()
            * 2;
        // Bentuk turunan di kalimat ikut jadi petunjuk
        // ("berbisa" memuat "bisa" dengan makna racun).
        if kalimat.contains(&format!("ber{kata}")) && *makna == "racun" {
            skor += 3;
        }
        if pilihan.iter().any(|p| p == makna) && skor > 0 {
            skor += 1;
        }
        if terbaik.is_none_or(|(_, s)| skor > s) {
            terbaik = Some((makna, skor));
        }
    }
    let (makna, skor) = terbaik?;
    if skor == 0 {
        let daftar: Vec<&str> = makna_daftar.iter().map(|(m, _)| *m).collect();
        return Some(format!(
            "Kata '{kata}' bisa berarti {}, Bos; konteks kalimatnya belum cukup jelas untuk memastikan salah satunya.",
            daftar.join(" atau ")
        ));
    }
    Some(format!(
        "Kata '{kata}' pada kalimat itu berkaitan dengan {makna}, Bos."
    ))
}

fn jawab_bahasa(teks: &str) -> Option<String> {
    let lower = rendah(teks);
    let tokens = kata_kata(teks);
    let ada = |k: &str| tokens.iter().any(|t| t == k);

    // Pola bahasa yang khas dinilai sebelum kamus umum:
    // suku kata, unsur kalimat, imbuhan, dan homonim dalam
    // konteks kalimat tidak boleh jatuh ke terjemahan kata
    // pengisi ("kata" -> word) atau perintah ketik.
    if let Some(j) = jawab_suku_kata(teks) {
        return Some(j);
    }
    if let Some(j) = jawab_unsur_kalimat(teks) {
        return Some(j);
    }
    if let Some(j) = jawab_imbuhan(teks) {
        return Some(j);
    }
    if let Some(j) = jawab_homonim(teks) {
        return Some(j);
    }

    if lower.contains("sinonim") || lower.contains("persamaan kata") {
        let kata = kata_ditanya(teks, &["kata", "sinonim", "sinonimnya"])?;
        let kata = kata.strip_suffix("nya").unwrap_or(&kata).to_string();
        if let Some((_, daftar)) = SINONIM.iter().find(|(k, _)| *k == kata) {
            let bersih: Vec<&str> = daftar.iter().map(|s| s.trim()).collect();
            return Some(format!(
                "Sinonim kata '{kata}' antara lain {}, Bos.",
                bersih.join(", ")
            ));
        }
        // Arah balik: kata yang muncul sebagai sinonim di
        // entri lain tetap dijawab dari entri itu, supaya
        // kamus tidak hanya bekerja satu arah.
        if let Some((kunci, daftar)) = SINONIM
            .iter()
            .find(|(_, daftar)| daftar.iter().any(|d| d.trim() == kata))
        {
            let mut bersih: Vec<&str> = vec![kunci];
            bersih.extend(
                daftar
                    .iter()
                    .map(|d| d.trim())
                    .filter(|d| *d != kata.as_str()),
            );
            return Some(format!(
                "Sinonim kata '{kata}' antara lain {}, Bos.",
                bersih.join(", ")
            ));
        }
        return None;
    }
    if lower.contains("antonim") || lower.contains("lawan kata") {
        let kata = kata_ditanya(teks, &["kata", "antonim", "antonimnya"])?;
        let kata = kata.strip_suffix("nya").unwrap_or(&kata).to_string();
        for (a, b) in ANTONIM {
            if *a == kata {
                return Some(format!("Antonim kata '{kata}' adalah {b}, Bos."));
            }
            if *b == kata {
                return Some(format!("Antonim kata '{kata}' adalah {a}, Bos."));
            }
        }
        return None;
    }
    if lower.contains("bentuk baku") || lower.contains("kata baku") {
        let kata = kata_ditanya(teks, &["kata", "baku"])?;
        if let Some((_, baku)) = KATA_BAKU.iter().find(|(k, _)| *k == kata) {
            if rendah(baku) == kata {
                return Some(format!("Kata '{kata}' sudah baku, Bos."));
            }
            return Some(format!(
                "Bentuk baku dari kata '{kata}' adalah {baku}, Bos."
            ));
        }
        // Kata yang sudah menjadi bentuk baku entri lain
        // ("analisis", "cokelat", "hafal") sudah baku.
        if KATA_BAKU.iter().any(|(_, baku)| rendah(baku) == kata) {
            return Some(format!("Kata '{kata}' sudah baku, Bos."));
        }
        return None;
    }
    // Kelas kata: "Kata 'berlari' termasuk kata kerja atau kata
    // benda?" dan "Kata 'di' ... kata depan, benar atau salah?"
    if lower.contains("termasuk kata") || lower.contains("kata depan") {
        let kata = kata_ditanya(teks, &["kata"])?;
        if matches!(
            kata.as_str(),
            "di" | "ke" | "dari" | "pada" | "untuk" | "dengan"
        ) {
            return Some(format!("Benar, Bos. Kata '{kata}' termasuk kata depan."));
        }
        let kelas = if KATA_KERJA.contains(&kata.as_str())
            || (kata.len() > 4
                && (kata.starts_with("ber") || kata.starts_with("me"))
                && !KATA_BENDA.contains(&kata.as_str())
                && !KATA_SIFAT.contains(&kata.as_str()))
        {
            Some("kata kerja")
        } else if KATA_BENDA.contains(&kata.as_str()) {
            Some("kata benda")
        } else if KATA_SIFAT.contains(&kata.as_str()) {
            Some("kata sifat")
        } else {
            None
        };
        return kelas.map(|k| format!("Kata '{kata}' termasuk {k}, Bos."));
    }
    // Terjemahan kata umum dua arah. Tanggal relatif dinilai
    // persis per frasa yang disebut Bos: "kemarin" selalu
    // yesterday dan "hari ini" selalu today, tidak pernah
    // mengulang jawaban pertanyaan mirip sebelumnya
    // ("besok" -> tomorrow). Pencocokan frasa utuh, bukan
    // substring, supaya potongan kata lain tidak ikut cocok.
    let penanda_eksplisit = ada("apa")
        || ada("terjemahkan")
        || ada("terjemahan")
        || ada("translate")
        || ada("artinya")
        || ada("inggrisnya")
        || ada("indonesianya")
        || lower.contains("arti kata");
    // Bahasa resmi/nasional negara dan rencana belajar bahasa
    // bukan permintaan terjemahan kata.
    let bukan_terjemahan = lower.contains("bahasa resmi")
        || lower.contains("bahasa nasional")
        || ((lower.contains("rencana")
            || lower.contains("langkah")
            || lower.contains("kursus")
            || lower.contains("belajar bahasa"))
            && !ada("terjemahkan")
            && !ada("translate"));
    if bukan_terjemahan {
        return None;
    }
    let arah_inggris = lower.contains("bahasa inggris")
        || lower.contains("in english")
        || lower.contains("english for")
        || lower.contains("ke inggris");
    let arah_indonesia = lower.contains("bahasa indonesia")
        || lower.contains("in indonesian")
        || lower.contains("indonesian for")
        || lower.contains("ke indonesia")
        || lower.contains("arti kata");
    // "terjemahkan kemarin" tanpa arah disebut: bahasa
    // Inggris adalah tujuan bawaan panel; "translate
    // yesterday" sebaliknya ke bahasa Indonesia.
    let minta_inggris = arah_inggris
        || (ada("terjemahkan") && !arah_indonesia)
        || (ada("terjemahan") && !arah_indonesia);
    let minta_indonesia = arah_indonesia || ada("translate");
    if minta_inggris && minta_indonesia && arah_inggris && arah_indonesia {
        // Dua arah sekaligus dalam satu kalimat tidak
        // dijawab separuh; naik ke Otak AI.
        return None;
    }
    if minta_inggris || minta_indonesia {
        let ke_inggris = minta_inggris;
        // Terjemahkan satu target utuh: entri persis, atau
        // susunan frasa terpanjang yang mengonsumsi seluruh
        // kata target. Satu kata saja tidak dikenal berarti
        // target gagal seluruhnya (None), bukan potongannya
        // yang dijawab (mis. hanya "besok" dari kalimat
        // panjang yang tidak dikenal).
        let terjemah_target = |target: &str| -> Option<String> {
            let target = target.trim().trim_end_matches(['?', '.', '!']).trim();
            if target.is_empty() {
                return None;
            }
            if let Some((id, en)) = TERJEMAHAN.iter().find(|(id, en)| {
                if ke_inggris {
                    *id == target
                } else {
                    *en == target
                }
            }) {
                let hasil = if ke_inggris { *en } else { *id };
                // Ejaan sama dua bahasa bukan arti: "arti kata
                // bank" tidak dijawab "bank" (tautologi), naik
                // ke guru bila makna persisnya tidak dikenal.
                if hasil == target {
                    return None;
                }
                return Some(hasil.to_string());
            }
            let kata: Vec<&str> = target.split_whitespace().collect();
            if kata.len() < 2 {
                return None;
            }
            let mut hasil: Vec<String> = Vec::new();
            let mut i = 0usize;
            while i < kata.len() {
                let mut cocok: Option<(usize, String)> = None;
                for panjang in (1..=4.min(kata.len() - i)).rev() {
                    let frasa = kata[i..i + panjang].join(" ");
                    if let Some((id, en)) = TERJEMAHAN.iter().find(|(id, en)| {
                        if ke_inggris {
                            *id == frasa
                        } else {
                            *en == frasa
                        }
                    }) {
                        cocok = Some((
                            panjang,
                            if ke_inggris {
                                en.to_string()
                            } else {
                                id.to_string()
                            },
                        ));
                        break;
                    }
                }
                let (panjang, terjemahan) = cocok?;
                hasil.push(terjemahan);
                i += panjang;
            }
            // Frasa sifat majemuk tidak diterjemahkan
            // kata-per-kata seurutan: bahasa Indonesia
            // benda+sifat ("kucing hitam besar"), bahasa
            // Inggris sifat+benda dengan urutan sifat
            // terbalik ("big black cat"). Pola lain yang
            // tersusun kata-per-kata tanpa entri frasa persis
            // naik ke guru, bukan susunan karangan.
            const SIFAT_ID: &[&str] = &[
                "besar", "kecil", "hitam", "putih", "merah", "biru", "hijau", "kuning",
                "baru", "lama", "tua", "muda", "tinggi", "rendah", "panjang", "pendek",
                "baik", "buruk", "indah", "cantik", "panas", "dingin", "cepat", "lambat",
                "kuat", "lemah", "bersih", "kotor", "mahal", "murah", "gelap", "terang",
            ];
            const SIFAT_EN: &[&str] = &[
                "big", "small", "black", "white", "red", "blue", "green", "yellow",
                "new", "old", "young", "tall", "low", "long", "short", "good", "bad",
                "beautiful", "hot", "cold", "fast", "slow", "strong", "weak", "clean",
                "dirty", "expensive", "cheap", "dark", "bright",
            ];
            if ke_inggris
                && kata.len() >= 2
                && !SIFAT_ID.contains(&kata[0])
                && kata[1..].iter().all(|k| SIFAT_ID.contains(k))
            {
                let mut urut: Vec<String> = hasil[1..].to_vec();
                urut.reverse();
                urut.push(hasil[0].clone());
                return Some(urut.join(" "));
            }
            if !ke_inggris
                && kata.len() >= 2
                && !SIFAT_EN.contains(&kata[kata.len() - 1])
                && kata[..kata.len() - 1]
                    .iter()
                    .all(|k| SIFAT_EN.contains(k))
            {
                let mut urut: Vec<String> = vec![hasil[hasil.len() - 1].clone()];
                let mut sifat: Vec<String> = hasil[..hasil.len() - 1].to_vec();
                sifat.reverse();
                urut.append(&mut sifat);
                return Some(urut.join(" "));
            }
            // Susunan kata-per-kata lain hanya sah bila salah
            // satu potongannya frasa majemuk yang dikenal;
            // sisanya belum tentu susunan bahasa tujuan.
            None
        };

        // Semua target berkutip, urut kemunculannya.
        let mut target_kutip: Vec<String> = Vec::new();
        let mut sisa_tanpa_kutip = String::new();
        {
            let huruf: Vec<char> = teks.chars().collect();
            let mut i = 0usize;
            while i < huruf.len() {
                if huruf[i] == '\'' || huruf[i] == '"' {
                    let q = huruf[i];
                    if let Some(j) = huruf[i + 1..].iter().position(|c| *c == q) {
                        let isi: String = huruf[i + 1..i + 1 + j].iter().collect();
                        if !isi.trim().is_empty() {
                            target_kutip.push(rendah(isi.trim()));
                            sisa_tanpa_kutip.push(' ');
                            i += j + 2;
                            continue;
                        }
                    }
                }
                sisa_tanpa_kutip.push(huruf[i]);
                i += 1;
            }
        }

        // Target tanpa kutip: buang frasa pengisi permintaan,
        // sisanya dipisah "dan"/koma menjadi target-target.
        // Frasa relatif (kemarin/besok/...) hanya dijawab
        // bila ia memang targetnya di sisa ini, bukan karena
        // ia muncul di dalam kalimat lain yang tidak dikenal.
        // Pengisi dibuang sebagai kata/frasa utuh saja,
        // bukan potongan kata lain ("apa" di "siapa").
        let mut sisa = format!(
            " {} ",
            rendah(&sisa_tanpa_kutip)
                .chars()
                .map(|c| if c.is_ascii_alphanumeric() || c == '-' {
                    c
                } else {
                    ' '
                })
                .collect::<String>()
                .split_whitespace()
                .collect::<Vec<_>>()
                .join(" ")
        );
        for pengisi in [
            "apa bahasa inggrisnya",
            "apa bahasa indonesianya",
            "bahasa inggrisnya",
            "bahasa indonesianya",
            "ke bahasa inggris",
            "ke bahasa indonesia",
            "dalam bahasa inggris",
            "dalam bahasa indonesia",
            "bahasa inggris",
            "bahasa indonesia",
            "english for",
            "indonesian for",
            "in english",
            "in indonesian",
            "terjemahkan",
            "terjemahan",
            "translate",
            "arti kata",
            "artinya",
            "ke inggris",
            "ke indonesia",
            "tolong",
            "dong",
            "kata",
            "apa",
            "what",
            "is",
            "how",
            "do",
            "you",
            "say",
            "the",
            "word",
            "for",
            "please",
        ] {
            sisa = sisa.replace(&format!(" {pengisi} "), " ");
        }
        let mut target: Vec<String> = target_kutip;
        for potong in sisa.split(['\n', ',', ';']) {
            for bagian in potong.split(" dan ") {
                let bagian = bagian
                    .trim()
                    .trim_matches(|c: char| !c.is_ascii_alphanumeric() && c != '-')
                    .trim();
                if !bagian.is_empty() {
                    target.push(bagian.to_string());
                }
            }
        }
        if target.is_empty() {
            return None;
        }
        // Banyak target: jawab semua atau None.
        let mut jawaban: Vec<String> = Vec::new();
        for t in &target {
            let terjemahan = terjemah_target(t)?;
            jawaban.push(if ke_inggris {
                format!("Bahasa Inggrisnya '{t}' adalah {terjemahan}")
            } else {
                format!("Bahasa Indonesianya '{t}' adalah {terjemahan}")
            });
        }
        return Some(format!("{}, Bos.", jawaban.join("; ")));
    }
    let _ = penanda_eksplisit;
    None
}

/// Apakah `frasa` hadir di `lower` sebagai kata utuh (bukan
/// potongan kata lain, misalnya "inggris" di "inggrisnya"
/// adalah bentuk terjemahan, bukan nama negara yang ditanya).
fn frasa_utuh(lower: &str, frasa: &str) -> bool {
    lower.match_indices(frasa).any(|(i, _)| {
        let sebelum_ok = lower[..i]
            .chars()
            .next_back()
            .is_none_or(|c| !c.is_ascii_alphanumeric());
        let sesudah_ok = lower[i + frasa.len()..]
            .chars()
            .next()
            .is_none_or(|c| !c.is_ascii_alphanumeric());
        sebelum_ok && sesudah_ok
    })
}

fn cari_negara(
    lower: &str,
) -> Option<&'static (&'static str, &'static str, &'static str, &'static str)> {
    NEGARA
        .iter()
        .filter(|(kunci, ..)| frasa_utuh(lower, kunci))
        .max_by_key(|(kunci, ..)| kunci.len())
}

/// Detail negara di luar ibu kota/mata uang:
/// (nama tampil, bahasa, presiden, bendera, lagu kebangsaan).
/// Presiden hanya diisi yang sudah ada di basis (Indonesia);
/// negara lain dijawab jujur belum ada, bukan ditebak, karena
/// jabatan itu berganti dan basis lokal tidak boleh basi
/// diam-diam. Bendera/lagu hanya yang pasti.
type DetailNegara = (
    &'static str,
    &'static str,
    Option<&'static str>,
    Option<&'static str>,
    Option<&'static str>,
);

const DETAIL_NEGARA: &[DetailNegara] = &[
    (
        "Indonesia",
        "bahasa Indonesia",
        Some("Prabowo Subianto, sejak 20 Oktober 2024"),
        Some("merah putih: merah di atas dan putih di bawah"),
        Some("Indonesia Raya"),
    ),
    (
        "Jepang",
        "bahasa Jepang",
        None,
        Some("putih dengan lingkaran merah di tengah"),
        Some("Kimigayo"),
    ),
    (
        "Korea Selatan",
        "bahasa Korea",
        None,
        Some(
            "putih dengan lingkaran taegeuk merah-biru di tengah dan empat trigram hitam di sudut",
        ),
        Some("Aegukga"),
    ),
    ("Korea Utara", "bahasa Korea", None, None, None),
    (
        "Tiongkok",
        "bahasa Mandarin",
        None,
        Some("merah dengan lima bintang kuning di sudut kiri atas"),
        Some("Yiyongjun Jinxingqu"),
    ),
    (
        "India",
        "bahasa Hindi dan bahasa Inggris",
        None,
        Some("jingga, putih, dan hijau dengan roda biru Ashoka Chakra di tengah"),
        Some("Jana Gana Mana"),
    ),
    (
        "Thailand",
        "bahasa Thai",
        None,
        Some("garis merah, putih, biru, putih, dan merah"),
        Some("Phleng Chat Thai"),
    ),
    (
        "Vietnam",
        "bahasa Vietnam",
        None,
        Some("merah dengan bintang kuning di tengah"),
        Some("Tien Quan Ca"),
    ),
    (
        "Malaysia",
        "bahasa Melayu",
        None,
        Some("garis-garis merah putih dengan kanton biru berisi bulan sabit dan bintang kuning"),
        Some("Negaraku"),
    ),
    (
        "Singapura",
        "bahasa Inggris, Melayu, Mandarin, dan Tamil",
        None,
        Some("merah di atas dan putih di bawah, dengan bulan sabit dan lima bintang putih"),
        Some("Majulah Singapura"),
    ),
    (
        "Filipina",
        "bahasa Filipino dan bahasa Inggris",
        None,
        Some("biru, merah, dan putih dengan matahari dan tiga bintang emas"),
        Some("Lupang Hinirang"),
    ),
    (
        "Australia",
        "bahasa Inggris",
        None,
        Some("biru dengan Union Jack, bintang persemakmuran, dan rasi Salib Selatan"),
        Some("Advance Australia Fair"),
    ),
    (
        "Inggris",
        "bahasa Inggris",
        None,
        Some("Union Jack: biru, merah, dan putih"),
        Some("God Save the King"),
    ),
    (
        "Britania Raya",
        "bahasa Inggris",
        None,
        Some("Union Jack: biru, merah, dan putih"),
        Some("God Save the King"),
    ),
    (
        "Prancis",
        "bahasa Prancis",
        None,
        Some("biru, putih, dan merah tegak"),
        Some("La Marseillaise"),
    ),
    (
        "Jerman",
        "bahasa Jerman",
        None,
        Some("hitam, merah, dan emas mendatar"),
        Some("Deutschlandlied"),
    ),
    (
        "Italia",
        "bahasa Italia",
        None,
        Some("hijau, putih, dan merah tegak"),
        Some("Il Canto degli Italiani"),
    ),
    (
        "Spanyol",
        "bahasa Spanyol",
        None,
        Some("merah, kuning, dan merah mendatar"),
        Some("Marcha Real"),
    ),
    (
        "Portugal",
        "bahasa Portugis",
        None,
        Some("hijau dan merah dengan lambang negara"),
        Some("A Portuguesa"),
    ),
    (
        "Belanda",
        "bahasa Belanda",
        None,
        Some("merah, putih, dan biru mendatar"),
        Some("Wilhelmus"),
    ),
    (
        "Rusia",
        "bahasa Rusia",
        None,
        Some("putih, biru, dan merah mendatar"),
        Some("Lagu Kebangsaan Federasi Rusia"),
    ),
    (
        "Turki",
        "bahasa Turki",
        None,
        Some("merah dengan bulan sabit dan bintang putih"),
        Some("Istiklal Marsi"),
    ),
    (
        "Mesir",
        "bahasa Arab",
        None,
        Some("merah, putih, dan hitam dengan elang Saladin di tengah"),
        Some("Biladi, Biladi, Biladi"),
    ),
    (
        "Brasil",
        "bahasa Portugis",
        None,
        Some("hijau dengan belah ketupat kuning dan lingkaran biru berbintang"),
        Some("Hino Nacional Brasileiro"),
    ),
    (
        "Kanada",
        "bahasa Inggris dan bahasa Prancis",
        None,
        Some("merah dan putih dengan daun maple merah di tengah"),
        Some("O Canada"),
    ),
    (
        "Meksiko",
        "bahasa Spanyol",
        None,
        Some("hijau, putih, dan merah dengan lambang elang di tengah"),
        Some("Himno Nacional Mexicano"),
    ),
    (
        "Argentina",
        "bahasa Spanyol",
        None,
        Some("biru muda, putih, dan biru muda dengan matahari di tengah"),
        Some("Himno Nacional Argentino"),
    ),
    (
        "Arab Saudi",
        "bahasa Arab",
        None,
        Some("hijau dengan tulisan syahadat putih dan pedang"),
        Some("Aash Al Maleek"),
    ),
    (
        "Pakistan",
        "bahasa Urdu dan bahasa Inggris",
        None,
        None,
        None,
    ),
    ("Bangladesh", "bahasa Bengali", None, None, None),
    ("Myanmar", "bahasa Burma", None, None, None),
    ("Kamboja", "bahasa Khmer", None, None, None),
    ("Laos", "bahasa Lao", None, None, None),
    ("Brunei Darussalam", "bahasa Melayu", None, None, None),
    (
        "Selandia Baru",
        "bahasa Inggris dan bahasa Maori",
        None,
        Some("biru dengan Union Jack dan empat bintang merah Salib Selatan"),
        Some("God Defend New Zealand"),
    ),
    (
        "Iran",
        "bahasa Persia",
        None,
        Some("hijau, putih, dan merah dengan lambang merah di tengah"),
        None,
    ),
    ("Irak", "bahasa Arab dan bahasa Kurdi", None, None, None),
    (
        "Amerika Serikat",
        "bahasa Inggris",
        None,
        Some("garis-garis merah putih dengan kanton biru berisi 50 bintang putih"),
        Some("The Star-Spangled Banner"),
    ),
    ("Taiwan", "bahasa Mandarin", None, None, None),
    (
        "Hong Kong",
        "bahasa Tionghoa dan bahasa Inggris",
        None,
        None,
        None,
    ),
    ("Mongolia", "bahasa Mongolia", None, None, None),
    ("Nepal", "bahasa Nepali", None, None, None),
    (
        "Sri Lanka",
        "bahasa Sinhala dan bahasa Tamil",
        None,
        None,
        None,
    ),
    (
        "Afganistan",
        "bahasa Pashto dan bahasa Dari",
        None,
        None,
        None,
    ),
    (
        "Kazakhstan",
        "bahasa Kazakh dan bahasa Rusia",
        None,
        None,
        None,
    ),
    ("Uzbekistan", "bahasa Uzbek", None, None, None),
    ("Qatar", "bahasa Arab", None, None, None),
    ("Uni Emirat Arab", "bahasa Arab", None, None, None),
    ("Kuwait", "bahasa Arab", None, None, None),
    ("Oman", "bahasa Arab", None, None, None),
    ("Yordania", "bahasa Arab", None, None, None),
    ("Lebanon", "bahasa Arab", None, None, None),
    ("Israel", "bahasa Ibrani", None, None, None),
    ("Palestina", "bahasa Arab", None, None, None),
    ("Yaman", "bahasa Arab", None, None, None),
    ("Suriah", "bahasa Arab", None, None, None),
    (
        "Swiss",
        "bahasa Jerman, Prancis, Italia, dan Romansh",
        None,
        Some("merah dengan salib putih di tengah"),
        Some("Mazmur Swiss"),
    ),
    ("Austria", "bahasa Jerman", None, None, None),
    (
        "Belgia",
        "bahasa Belanda, Prancis, dan Jerman",
        None,
        None,
        None,
    ),
    (
        "Swedia",
        "bahasa Swedia",
        None,
        Some("biru dengan salib kuning"),
        Some("Du gamla, Du fria"),
    ),
    ("Norwegia", "bahasa Norwegia", None, None, None),
    ("Denmark", "bahasa Denmark", None, None, None),
    (
        "Finlandia",
        "bahasa Finlandia dan bahasa Swedia",
        None,
        None,
        None,
    ),
    (
        "Irlandia",
        "bahasa Irlandia dan bahasa Inggris",
        None,
        None,
        None,
    ),
    ("Polandia", "bahasa Polandia", None, None, None),
    ("Ukraina", "bahasa Ukraina", None, None, None),
    ("Yunani", "bahasa Yunani", None, None, None),
    ("Hungaria", "bahasa Hungaria", None, None, None),
    ("Ceko", "bahasa Ceko", None, None, None),
    ("Rumania", "bahasa Rumania", None, None, None),
    ("Bulgaria", "bahasa Bulgaria", None, None, None),
    ("Kroasia", "bahasa Kroasia", None, None, None),
    ("Serbia", "bahasa Serbia", None, None, None),
    ("Islandia", "bahasa Islandia", None, None, None),
    (
        "Afrika Selatan",
        "12 bahasa resmi, antara lain Zulu, Xhosa, Afrikaans, dan Inggris",
        None,
        None,
        None,
    ),
    ("Nigeria", "bahasa Inggris", None, None, None),
    (
        "Kenya",
        "bahasa Swahili dan bahasa Inggris",
        None,
        None,
        None,
    ),
    ("Etiopia", "bahasa Amharik", None, None, None),
    (
        "Maroko",
        "bahasa Arab dan bahasa Tamazight",
        None,
        None,
        None,
    ),
    (
        "Aljazair",
        "bahasa Arab dan bahasa Tamazight",
        None,
        None,
        None,
    ),
    ("Tunisia", "bahasa Arab", None, None, None),
    ("Ghana", "bahasa Inggris", None, None, None),
    ("Chili", "bahasa Spanyol", None, None, None),
    ("Peru", "bahasa Spanyol", None, None, None),
    ("Kolombia", "bahasa Spanyol", None, None, None),
    ("Venezuela", "bahasa Spanyol", None, None, None),
    ("Ekuador", "bahasa Spanyol", None, None, None),
    (
        "Bolivia",
        "bahasa Spanyol, Quechua, dan Aymara",
        None,
        None,
        None,
    ),
    ("Uruguay", "bahasa Spanyol", None, None, None),
    (
        "Paraguay",
        "bahasa Spanyol dan bahasa Guarani",
        None,
        None,
        None,
    ),
    ("Kuba", "bahasa Spanyol", None, None, None),
    ("Panama", "bahasa Spanyol", None, None, None),
    (
        "Timor Leste",
        "bahasa Tetun dan bahasa Portugis",
        None,
        None,
        None,
    ),
    (
        "Papua Nugini",
        "bahasa Tok Pisin dan bahasa Inggris",
        None,
        None,
        None,
    ),
    (
        "Fiji",
        "bahasa Inggris, Fiji, dan Hindi Fiji",
        None,
        None,
        None,
    ),
];

#[derive(Clone, Copy, PartialEq, Eq)]
enum IntentNegara {
    MataUang,
    IbuKota,
    Bahasa,
    Presiden,
    Bendera,
    LaguKebangsaan,
}

/// Intent negara dari frasa majemuk, dinilai sebelum kata
/// kunci tunggal mana pun: "mata uang X" selalu mata uang X,
/// "ibu kota X" selalu ibu kota X, begitu juga bahasa,
/// presiden, bendera, dan lagu kebangsaan X. Negara yang
/// tidak ada di basis (atau detailnya belum ada) dijawab
/// jujur belum tahu, tidak pernah diganti entri negara lain.
/// None berarti kalimat ini bukan intent negara, silakan
/// jalur lain yang menilai (provinsi, terjemahan, definisi).
fn jawab_intent_negara(teks: &str) -> Option<String> {
    if ada_kualifikasi_tak_terjawab(teks) {
        return None;
    }
    let lower = rendah(teks);
    let tokens = kata_kata(teks);
    let ada = |k: &str| tokens.iter().any(|t| t == k);
    let negara = cari_negara(&lower);

    // Definisi dan topik bukan-negara bukan intent negara.
    if [
        "arti ", "maksud ", "definisi", "apa itu", "kripto", "bitcoin", "digital",
    ]
    .iter()
    .any(|p| lower.contains(p))
    {
        return None;
    }

    let mut intent: Vec<(usize, IntentNegara)> = Vec::new();
    let mut tandai = |posisi: Option<usize>, jenis: IntentNegara| {
        if let Some(p) = posisi {
            if !intent.iter().any(|(_, j)| *j == jenis) {
                intent.push((p, jenis));
            }
        }
    };
    // Mata uang: frasa persis, bentuk rapat, "uang negara X",
    // "X pakai uang apa", dan "uang X apa" (uang tepat sebelum
    // nama negara).
    let uang_sebelum_negara = negara.is_some_and(|(kunci, ..)| {
        lower
            .find(&format!("uang {kunci}"))
            .is_some_and(|i| frasa_utuh(&lower[i..], &format!("uang {kunci}")))
    });
    // "pakai uang" hanya intent mata uang pada pertanyaan
    // mata uang ("Jepang pakai uang apa"); pada soal cerita
    // ("bayar pakai uang Rp200.000, kembaliannya berapa")
    // frasa yang sama adalah uang pembayaran, bukan
    // pertanyaan mata uang negara.
    let tanya_mata_uang = ada("apa") || negara.is_some();
    tandai(
        lower
            .find("mata uang")
            .or_else(|| lower.find("matauang"))
            .or_else(|| lower.find("uang negara"))
            .or_else(|| tanya_mata_uang.then(|| lower.find("pakai uang")).flatten())
            .or_else(|| {
                tanya_mata_uang
                    .then(|| lower.find("memakai uang"))
                    .flatten()
            })
            .or_else(|| {
                tanya_mata_uang
                    .then(|| lower.find("menggunakan uang"))
                    .flatten()
            })
            .or_else(|| {
                frasa_utuh(&lower, "currency")
                    .then(|| lower.find("currency"))
                    .flatten()
            })
            .or_else(|| uang_sebelum_negara.then(|| lower.find("uang ")).flatten()),
        IntentNegara::MataUang,
    );
    // "capital of Australia" / "capital city of Japan":
    // redaksi Inggris wajib mengenai negara yang disebut
    // persis (Canberra untuk Australia, bukan Tokyo).
    let capital_negara = frasa_utuh(&lower, "capital")
        && (negara.is_some() || lower.contains("capital of") || lower.contains("capital city"));
    tandai(
        lower
            .find("ibu kota")
            .or_else(|| lower.find("ibukota"))
            .or_else(|| capital_negara.then(|| lower.find("capital")).flatten()),
        IntentNegara::IbuKota,
    );
    // Bahasa negara, bukan terjemahan ("bahasa Inggrisnya
    // kucing") dan bukan rencana belajar bahasa.
    let terjemahan = [
        "terjemah",
        "inggrisnya",
        "indonesianya",
        "dalam bahasa",
        "in english",
        "in indonesian",
        "english for",
        "indonesian for",
    ]
    .iter()
    .any(|p| lower.contains(p));
    let rencana_belajar = ["rencana", "langkah", "belajar", "kursus"]
        .iter()
        .any(|p| lower.contains(p));
    if !terjemahan && !rencana_belajar {
        // Bentuk telanjang "bahasa <negara>" hanya intent
        // bahasa negara bila tidak ada kata isi lain. Bila ada
        // kata lain ("kemarin bahasa inggris", "kucing bahasa
        // inggris") itu singkatan terjemahan kata tersebut,
        // bukan pertanyaan bahasa resmi Inggris.
        let bahasa_negara = negara.is_some_and(|(kunci, ..)| {
            let bentuk = frasa_utuh(&lower, &format!("bahasa {kunci}"))
                || frasa_utuh(&lower, &format!("bahasa di {kunci}"));
            let kunci_tokens: Vec<&str> = kunci.split_whitespace().collect();
            let sisa_isi = tokens.iter().any(|t| {
                !matches!(
                    t.as_str(),
                    "bahasa"
                        | "apa"
                        | "saja"
                        | "di"
                        | "yang"
                        | "dipakai"
                        | "digunakan"
                        | "itu"
                        | "negara"
                        | "resmi"
                        | "nasional"
                ) && !kunci_tokens.contains(&t.as_str())
            });
            bentuk && !sisa_isi
        });
        tandai(
            lower
                .find("bahasa resmi")
                .or_else(|| lower.find("bahasa nasional"))
                .or_else(|| lower.find("bahasa yang dipakai"))
                .or_else(|| lower.find("bahasa yang digunakan"))
                .or_else(|| lower.find("berbahasa apa"))
                .or_else(|| bahasa_negara.then(|| lower.find("bahasa ")).flatten()),
            IntentNegara::Bahasa,
        );
    }
    if negara.is_some() {
        tandai(
            tokens
                .iter()
                .position(|t| t.starts_with("presiden"))
                .map(|i| i * 8),
            IntentNegara::Presiden,
        );
        tandai(
            tokens
                .iter()
                .position(|t| t.starts_with("bendera"))
                .map(|i| i * 8),
            IntentNegara::Bendera,
        );
        tandai(
            lower
                .find("lagu kebangsaan")
                .or_else(|| lower.find("lagu nasional")),
            IntentNegara::LaguKebangsaan,
        );
    }
    if intent.is_empty() {
        return None;
    }
    intent.sort_by_key(|(p, _)| *p);

    // Dua negara atau lebih dalam satu intent dijawab satu
    // per satu menurut nama yang disebut persis ("ibu kota
    // Australia dan Jepang apa" -> Canberra dan Tokyo), bukan
    // hanya negara terpanjang/terakhir yang menang.
    if intent.len() == 1
        && (lower.contains(" dan ") || lower.contains(" and ") || lower.contains(", "))
    {
        let mut disebut: Vec<(usize, &str)> = Vec::new();
        for (kunci, nama, ..) in NEGARA {
            if frasa_utuh(&lower, kunci) {
                if let Some(pos) = lower.find(kunci) {
                    if let Some(lama) = disebut.iter_mut().find(|(_, n)| n == nama) {
                        lama.0 = lama.0.min(pos);
                    } else {
                        disebut.push((pos, nama));
                    }
                }
            }
        }
        disebut.sort_by_key(|(pos, _)| *pos);
        if disebut.len() > 1 {
            let jenis = intent[0].1;
            let jawaban: Vec<String> = disebut
                .iter()
                .filter_map(|(_, nama)| {
                    let sintesis = match jenis {
                        IntentNegara::MataUang => format!("mata uang {nama} apa"),
                        IntentNegara::IbuKota => format!("ibu kota {nama} apa"),
                        IntentNegara::Bahasa => format!("bahasa resmi {nama} apa"),
                        IntentNegara::Presiden => format!("presiden {nama} siapa"),
                        IntentNegara::Bendera => format!("bendera {nama} seperti apa"),
                        IntentNegara::LaguKebangsaan => {
                            format!("lagu kebangsaan {nama} apa")
                        }
                    };
                    jawab_intent_negara(&sintesis)
                })
                .collect();
            if jawaban.len() == disebut.len() {
                return Some(jawaban.join(" "));
            }
        }
    }

    // Ibu kota provinsi/kota Indonesia ditangani basis
    // pengetahuan biasa, bukan intent negara.
    let provinsi = [
        "aceh",
        "sumatera",
        "riau",
        "lampung",
        "banten",
        "jawa",
        "yogyakarta",
        "bali",
        "kalimantan",
        "sulawesi",
        "nusa tenggara",
        "maluku",
        "papua",
    ]
    .iter()
    .any(|p| frasa_utuh(&lower, p));
    if negara.is_none() && provinsi && intent.iter().all(|(_, j)| *j == IntentNegara::IbuKota) {
        return None;
    }

    // Detail yang belum ada di basis bukan jawaban final:
    // kosong di sini menggagalkan seluruh intent (None)
    // supaya Otak AI berkesempatan menjawab; jawaban jujur
    // hanya bila guru tidak terpasang, di mesin pemanggil.
    let belum = |_topik: &str| -> String { String::new() };
    let detail = negara.and_then(|(_, nama, ..)| DETAIL_NEGARA.iter().find(|(n, ..)| n == nama));

    let mut jawaban: Vec<String> = Vec::new();
    for (_, jenis) in &intent {
        jawaban.push(match jenis {
            IntentNegara::MataUang => match negara {
                Some((_, nama, _, uang)) => {
                    format!("Mata uang {nama} adalah {uang}, Bos.")
                }
                None => belum("Mata uang"),
            },
            IntentNegara::IbuKota => match negara {
                Some((_, nama, ibu_kota, _)) => {
                    format!("Ibu kota {nama} adalah {ibu_kota}, Bos.")
                }
                None if provinsi => continue,
                None => belum("Ibu kota"),
            },
            IntentNegara::Bahasa => match (negara, detail) {
                (Some((_, nama, ..)), Some((_, bahasa, ..))) => {
                    format!("Bahasa resmi {nama} adalah {bahasa}, Bos.")
                }
                _ => belum("Bahasa resmi"),
            },
            IntentNegara::Presiden => {
                let nama = negara.map(|(_, n, ..)| *n).unwrap_or("");
                if nama == "Indonesia" && ada("pertama") {
                    "Presiden pertama Indonesia adalah Ir. Soekarno, Bos.".to_string()
                } else if nama == "Indonesia" && ada("wakil") {
                    "Wakil Presiden Indonesia saat ini Gibran Rakabuming Raka, Bos.".to_string()
                } else {
                    match detail.and_then(|(_, _, presiden, ..)| *presiden) {
                        Some(presiden) => {
                            format!("Presiden {nama} saat ini {presiden}, Bos.")
                        }
                        None => belum("Presiden"),
                    }
                }
            }
            IntentNegara::Bendera => {
                let nama = negara.map(|(_, n, ..)| *n).unwrap_or("");
                match detail.and_then(|(_, _, _, bendera, _)| *bendera) {
                    Some(bendera) => format!("Bendera {nama} {bendera}, Bos."),
                    None => belum("Bendera"),
                }
            }
            IntentNegara::LaguKebangsaan => {
                let nama = negara.map(|(_, n, ..)| *n).unwrap_or("");
                match detail.and_then(|(_, _, _, _, lagu)| *lagu) {
                    Some(lagu) => {
                        format!("Lagu kebangsaan {nama} adalah {lagu}, Bos.")
                    }
                    None => belum("Lagu kebangsaan"),
                }
            }
        });
    }
    if jawaban.is_empty() || jawaban.iter().any(|j| j.is_empty()) {
        None
    } else {
        Some(jawaban.join(" "))
    }
}

fn jawab_negara_dan_fakta(teks: &str) -> Option<String> {
    if ada_kualifikasi_tak_terjawab(teks) {
        return None;
    }
    let lower = rendah(teks);
    let tokens = kata_kata(teks);
    let ada = |k: &str| tokens.iter().any(|t| t == k);

    if lower.contains("ibu kota") || ada("ibukota") {
        if let Some((_, nama, ibu_kota, _)) = cari_negara(&lower) {
            return Some(format!("Ibu kota {nama} adalah {ibu_kota}, Bos."));
        }
        // Provinsi/kota Indonesia ditangani basis pengetahuan
        // biasa; di sini jangan menelan.
        return None;
    }
    if lower.contains("mata uang") {
        if let Some((_, nama, _, uang)) = cari_negara(&lower) {
            return Some(format!("Mata uang {nama} adalah {uang}, Bos."));
        }
        return None;
    }
    if lower.contains("simbol kimia") {
        for (nama, simbol) in UNSUR {
            if ada(nama) {
                return Some(format!("Simbol kimia {nama} adalah {simbol}, Bos."));
            }
        }
        return None;
    }
    // Fakta umum stabil yang redaksinya khas.
    // Bagian tumbuhan untuk fotosintesis dijawab organnya,
    // bukan definisi fotosintesisnya.
    if lower.contains("fotosintesis")
        && (ada("bagian") || ada("organ") || ada("tumbuhan") || ada("tanaman"))
        && !ada("gas")
    {
        return Some(
            "Bagian tumbuhan yang umumnya melakukan fotosintesis adalah daun, Bos.".to_string(),
        );
    }
    if (lower.contains("gas") && (ada("hirup") || ada("bernapas") || ada("pernapasan")))
        || (lower.contains("fotosintesis") && ada("gas"))
    {
        return Some("Gasnya adalah oksigen (O2), Bos.".to_string());
    }
    // Benua tempat gurun besar berada.
    if ada("benua") || lower.contains("di benua") {
        for (gurun, benua) in [
            ("sahara", "Afrika"),
            ("gobi", "Asia"),
            ("atacama", "Amerika Selatan"),
            ("kalahari", "Afrika"),
            ("arabia", "Asia"),
            ("mojave", "Amerika Utara"),
            ("victoria", "Australia"),
            ("thar", "Asia"),
            ("namib", "Afrika"),
            ("patagonia", "Amerika Selatan"),
        ] {
            if ada(gurun) {
                let nama = format!("{}{}", gurun[..1].to_ascii_uppercase(), &gurun[1..]);
                return Some(format!("Gurun {nama} berada di benua {benua}, Bos."));
            }
        }
    }
    // Samudra/laut menurut arah dari pulau Indonesia yang
    // pasti.
    if ada("samudra") || ada("laut") {
        for (pulau, arah, perairan) in [
            ("sumatra", "barat", "Samudra Hindia"),
            ("sumatera", "barat", "Samudra Hindia"),
            ("jawa", "selatan", "Samudra Hindia"),
            ("jawa", "utara", "Laut Jawa"),
            ("kalimantan", "timur", "Selat Makassar"),
            ("sulawesi", "barat", "Selat Makassar"),
            ("papua", "utara", "Samudra Pasifik"),
            ("papua", "selatan", "Laut Arafura"),
        ] {
            if ada(pulau) && ada(arah) {
                let nama = format!("{}{}", pulau[..1].to_ascii_uppercase(), &pulau[1..]);
                return Some(format!(
                    "Perairan di sebelah {arah} Pulau {nama} adalah {perairan}, Bos."
                ));
            }
        }
        if ada("terkecil") {
            return Some("Samudra terkecil di dunia adalah Samudra Arktik, Bos.".to_string());
        }
        if ada("terdalam") {
            return Some(
                "Samudra terdalam adalah Samudra Pasifik, dengan Palung Mariana sebagai titik terdalamnya, Bos."
                    .to_string(),
            );
        }
    }
    if ada("mamalia") && (ada("terbesar") || ada("terberat")) {
        return Some("Hewan mamalia terbesar di dunia adalah paus biru, Bos.".to_string());
    }
    if ada("planet") && lower.contains("merah") {
        return Some("Planet yang dijuluki Planet Merah adalah Mars, Bos.".to_string());
    }
    if ada("air")
        && (ada("membeku") || ada("beku"))
        && (ada("suhu") || ada("derajat") || ada("berapa"))
    {
        return Some("Air membeku pada 0 derajat Celsius di permukaan laut, Bos.".to_string());
    }
    if lower.contains("sisi segitiga") {
        return Some("Segitiga mempunyai 3 sisi, Bos.".to_string());
    }
    if lower.contains("sisi segi empat") || lower.contains("sisi segiempat") {
        return Some("Segi empat mempunyai 4 sisi, Bos.".to_string());
    }
    // Canned satu jam hanya untuk pertanyaan generiknya
    // ("berapa menit dalam satu jam"). Konversi angka
    // spesifik ("3 jam berapa menit", "dua jam berapa
    // menit", "190 menit sama dengan berapa jam dan
    // berapa menit") adalah hitungan lokal, bukan fakta
    // satu jam ini.
    let ada_angka_spesifik = tokens.iter().any(|t| {
        t.chars().any(|c| c.is_ascii_digit())
            || matches!(
                t.as_str(),
                "dua"
                    | "tiga"
                    | "empat"
                    | "lima"
                    | "enam"
                    | "tujuh"
                    | "delapan"
                    | "sembilan"
                    | "sepuluh"
                    | "sebelas"
                    | "belas"
                    | "puluh"
                    | "ratus"
                    | "setengah"
                    | "perempat"
                    | "seperempat"
            )
    });
    if ada("menit") && ada("jam") && ada("berapa") && ada("satu") && !ada_angka_spesifik {
        return Some("Satu jam ada 60 menit, Bos.".to_string());
    }
    if ada("pelangi") && ada("warna") {
        return Some("Warna pelangi yang umum disebut ada 7, Bos: merah, jingga, kuning, hijau, biru, nila, dan ungu.".to_string());
    }
    if lower.contains("raja hutan") {
        return Some("Hewan yang disebut raja hutan adalah singa, Bos.".to_string());
    }
    if ada("organ") && lower.contains("memompa darah") {
        return Some("Organ tubuh yang memompa darah adalah jantung, Bos.".to_string());
    }
    if ada("organ") && ada("bernapas") && ada("ikan") {
        return Some("Organ untuk bernapas pada ikan adalah insang, Bos.".to_string());
    }
    if ada("organ") && ada("bernapas") {
        return Some("Organ tubuh untuk bernapas adalah paru-paru, Bos.".to_string());
    }
    if lower.contains("satelit alami") && ada("bumi") {
        return Some("Satelit alami Bumi adalah Bulan, Bos.".to_string());
    }
    if ada("samudra") && (ada("terbesar") || ada("terluas")) {
        return Some("Samudra terbesar di dunia adalah Samudra Pasifik, Bos.".to_string());
    }
    if ada("gunung") && ada("tertinggi") && ada("dunia") {
        return Some("Gunung tertinggi di dunia adalah Everest, Bos.".to_string());
    }
    None
}

/// Bingkai simulasi eksplisit: jelaskan maksud perintah berkutip
/// tanpa menjalankannya. Tanpa bingkai ini fungsi mengembalikan
/// None, jadi perintah nyata tetap jalan seperti biasa.
fn jawab_simulasi(teks: &str) -> Option<String> {
    let lower = rendah(teks);
    let bingkai = lower.contains("tanpa menjalankannya")
        || lower.contains("jelaskan maksud perintah")
        || lower.contains("jangan jalankan")
        || lower.contains("jelaskan saja")
        || lower.contains("kalau bos bilang")
        || lower.contains("apa yang akan kamu lakukan")
        || lower.contains("apa yang seharusnya kamu lakukan");
    if !bingkai {
        return None;
    }
    let perintah = dalam_kutip(teks)?;
    let cmd = rendah(perintah.trim().trim_end_matches(['.', '!']));
    let sisa = |awal: &str| {
        cmd.strip_prefix(awal)
            .map(str::trim)
            .filter(|s| !s.is_empty())
    };
    let maksud = if let Some(x) = sisa("buka ") {
        format!("membuka {x} di laptop Bos")
    } else if let Some(x) = sisa("tutup ") {
        format!("menutup {x} yang sedang terbuka")
    } else if let Some(x) = sisa("ketik ") {
        format!("mengetikkan teks \"{x}\" ke jendela yang sedang aktif")
    } else if let Some(x) = sisa("buat folder ") {
        format!("membuat folder baru bernama {x}")
    } else if let Some(x) = sisa("hapus berkas ").or_else(|| sisa("hapus file ")) {
        format!("menghapus berkas {x}")
    } else if cmd.contains("naikkan volume") || cmd.contains("besarkan volume") {
        "menaikkan volume suara laptop".to_string()
    } else if cmd.contains("turunkan volume") || cmd.contains("kecilkan volume") {
        "menurunkan volume suara laptop".to_string()
    } else if cmd.contains("bisukan") || cmd.contains("senyapkan") {
        "membisukan suara laptop (volume dibuat diam)".to_string()
    } else if cmd.contains("nyalakan suara") || cmd.contains("hidupkan suara") {
        "menyalakan kembali suara laptop".to_string()
    } else if cmd.contains("tangkap layar") || cmd.contains("screenshot") {
        "mengambil tangkapan layar (screenshot) tampilan saat ini".to_string()
    } else if cmd.contains("daftar file") || cmd.contains("daftar berkas") {
        "menampilkan daftar file di folder yang dimaksud".to_string()
    } else if cmd.contains("klik") {
        format!("melakukan {cmd} dengan tetikus pada posisi penunjuk saat ini")
    } else if cmd.contains("gulir") || cmd.contains("scroll") {
        format!("mengulir tampilan ({cmd}) supaya isi berikutnya terlihat")
    } else if cmd.contains("kecerahan") {
        "mengatur kecerahan layar laptop".to_string()
    } else if cmd.contains("putar musik") || cmd.contains("putar lagu") {
        "memutar musik atau lagu".to_string()
    } else if cmd.contains("jeda") {
        "menjeda musik atau lagu yang sedang diputar".to_string()
    } else if cmd.contains("baterai") {
        "memeriksa dan melaporkan status baterai laptop".to_string()
    } else if cmd.contains("matikan laptop") {
        "mematikan laptop".to_string()
    } else if cmd.contains("restart") {
        "menyalakan ulang laptop".to_string()
    } else if cmd.contains("kunci layar") {
        "mengunci layar laptop".to_string()
    } else if let Some(x) = sisa("cari ") {
        format!("mencari {x}")
    } else if cmd.contains("ingatkan") {
        format!("membuat pengingat sesuai isi perintah \"{cmd}\"")
    } else {
        format!("menjalankan perintah \"{cmd}\" sesuai maksudnya")
    };
    Some(format!(
        "Maksud perintah '{cmd}' adalah {maksud}, Bos. Kalau Bos mengatakannya sebagai perintah nyata, itulah yang akan saya lakukan. Ini hanya penjelasan, jadi tidak saya jalankan sekarang."
    ))
}

/// Angka dalam teks Indonesia: 30.000 = tiga puluh ribu,
/// 2,5 = dua setengah. Mengembalikan (posisi byte, nilai).
fn angka_dalam(teks: &str) -> Vec<(usize, f64)> {
    let huruf: Vec<(usize, char)> = teks.char_indices().collect();
    let mut hasil = Vec::new();
    let mut i = 0;
    while i < huruf.len() {
        if huruf[i].1.is_ascii_digit() {
            let awal = huruf[i].0;
            let mut akhir = awal;
            let mut j = i;
            while j < huruf.len()
                && (huruf[j].1.is_ascii_digit() || matches!(huruf[j].1, '.' | ','))
            {
                akhir = huruf[j].0 + huruf[j].1.len_utf8();
                j += 1;
            }
            let mentah = teks[awal..akhir].trim_end_matches(['.', ',']);
            if let Some(nilai) = urai_angka_id(mentah) {
                hasil.push((awal, nilai));
            }
            i = j;
        } else {
            i += 1;
        }
    }
    hasil
}

fn urai_angka_id(mentah: &str) -> Option<f64> {
    if mentah.is_empty() {
        return None;
    }
    // Ribuan bertitik: 30.000 / 1.210.000.
    let bagian: Vec<&str> = mentah.split('.').collect();
    if bagian.len() > 1
        && bagian[0].len() <= 3
        && bagian[1..].iter().all(|b| b.len() == 3)
        && !mentah.contains(',')
    {
        return mentah.replace('.', "").parse().ok();
    }
    mentah.replace(',', ".").parse().ok()
}

/// Tampil angka gaya Indonesia: 215.000, 2,5.
fn tampil_angka(nilai: f64) -> String {
    if (nilai - nilai.round()).abs() < 1e-9 {
        let bulat = nilai.round() as i64;
        let tanda = if bulat < 0 { "-" } else { "" };
        let digit = bulat.unsigned_abs().to_string();
        let mut kelompok = Vec::new();
        let mut sisa = digit.as_str();
        while sisa.len() > 3 {
            kelompok.push(&sisa[sisa.len() - 3..]);
            sisa = &sisa[..sisa.len() - 3];
        }
        kelompok.push(sisa);
        kelompok.reverse();
        format!("{tanda}{}", kelompok.join("."))
    } else {
        format!("{nilai:.4}")
            .trim_end_matches('0')
            .trim_end_matches('.')
            .replace('.', ",")
    }
}

fn kata_bilangan(kata: &str) -> Option<f64> {
    match kata {
        "satu" | "se" => Some(1.0),
        "dua" => Some(2.0),
        "tiga" => Some(3.0),
        "empat" => Some(4.0),
        "lima" => Some(5.0),
        "enam" => Some(6.0),
        "tujuh" => Some(7.0),
        "delapan" => Some(8.0),
        "sembilan" => Some(9.0),
        "sepuluh" => Some(10.0),
        "sebelas" => Some(11.0),
        "setengah" => Some(0.5),
        _ => None,
    }
}

/// Pisah kalimat tanpa memecah angka bertitik (30.000,
/// 09.00) dan nama berkas (a.txt).
fn pisah_kalimat(teks: &str) -> Vec<String> {
    let mut hasil = Vec::new();
    let mut awal = 0;
    let byte = teks.as_bytes();
    for i in 0..byte.len() {
        if matches!(byte[i], b'.' | b'!' | b'?') {
            let sesudah = teks[i + 1..].chars().next();
            let batas = match sesudah {
                None => true,
                Some(c) => c.is_whitespace(),
            };
            if batas {
                let kalimat = teks[awal..=i].trim();
                if !kalimat.is_empty() {
                    hasil.push(kalimat.to_string());
                }
                awal = i + 1;
            }
        }
    }
    let sisa = teks[awal..].trim();
    if !sisa.is_empty() {
        hasil.push(sisa.to_string());
    }
    hasil
}

/// Pisah premis simulasi dan pertanyaannya. Pertanyaan
/// adalah kalimat terakhir; bila hanya satu kalimat, pisah
/// di kata tanya terakhir.
fn premis_dan_tanya(teks: &str) -> (String, String) {
    let kalimat = pisah_kalimat(teks);
    if kalimat.len() >= 2 {
        let tanya = kalimat.last().cloned().unwrap_or_default();
        let premis = kalimat[..kalimat.len() - 1].join(" ");
        return (premis, tanya);
    }
    let lower = rendah(teks);
    for penanda in [
        ", siapa",
        ", berapa",
        ", apa",
        ", mana",
        " siapa yang",
        " berapa",
    ] {
        if let Some(pos) = lower.rfind(penanda) {
            if pos > 10 {
                return (
                    teks[..pos].trim().to_string(),
                    teks[pos + 1..].trim().to_string(),
                );
            }
        }
    }
    (teks.to_string(), teks.to_string())
}

fn bungkus_simulasi(isi: String) -> String {
    format!("Dalam simulasi itu, {isi}, Bos. Ini hanya dari data yang Bos sebut di kalimat ini; tidak saya simpan dan tidak saya jalankan.")
}

/// Penalar simulasi/ingatan hipotetis: simpulkan hanya dari
/// premis yang disebut di kalimat yang sama (urutan, skor,
/// jadwal, arah, titipan, kode/nilai, hitung isi, belanja,
/// rute, dan perubahan keadaan). Tidak menulis memori,
/// tidak membaca memori sungguhan, tidak menjalankan apa
/// pun. Pola yang tidak cocok mengembalikan None supaya
/// jalur bahasa/pengetahuan/rencana tetap bisa menjawab;
/// kejujuran terakhirnya di `jawab_simulasi_jujur`.
fn jawab_simulasi_memori(teks: &str) -> Option<String> {
    if !crate::memory::bingkai_simulasi_aman(teks) {
        return None;
    }
    let (premis_asli, tanya_asli) = premis_dan_tanya(teks);
    let premis = rendah(&premis_asli);
    let tanya = rendah(&tanya_asli);
    let ada_tanya = |k: &str| kata_kata(&tanya).iter().any(|t| t == k);

    // --- Urutan/antrean: sesudah/sebelum/pertama/terakhir.
    if premis.contains("urutannya") || premis.contains("urutan") {
        let sesudah_urutan = premis_asli
            .split_once("urutannya")
            .or_else(|| premis_asli.split_once("Urutan"))
            .or_else(|| premis_asli.split_once("urutan"))
            .map(|(_, sisa)| sisa.trim_start_matches([' ', ':', '=']))
            .unwrap_or("");
        let daftar: Vec<String> = sesudah_urutan
            .trim_end_matches(['.', '!', '?'])
            .split(',')
            .flat_map(|b| b.split(" dan ").collect::<Vec<_>>())
            .map(|b| b.trim().trim_end_matches(['.', '!', '?']).to_string())
            .filter(|b| !b.is_empty() && b.split_whitespace().count() <= 3)
            .collect();
        if daftar.len() >= 2 {
            if ada_tanya("pertama") {
                return Some(bungkus_simulasi(format!(
                    "yang pertama adalah {}",
                    daftar[0]
                )));
            }
            if ada_tanya("terakhir") {
                return Some(bungkus_simulasi(format!(
                    "yang terakhir adalah {}",
                    daftar[daftar.len() - 1]
                )));
            }
            for (arah, geser) in [("sesudah", 1isize), ("setelah", 1), ("sebelum", -1)] {
                if ada_tanya(arah) {
                    if let Some(pos) = daftar.iter().position(|n| tanya.contains(&rendah(n))) {
                        let target = pos as isize + geser;
                        if target >= 0 && (target as usize) < daftar.len() {
                            return Some(bungkus_simulasi(format!(
                                "yang tepat {arah} {} adalah {}",
                                daftar[pos], daftar[target as usize]
                            )));
                        }
                        return Some(bungkus_simulasi(format!(
                            "tidak ada yang tepat {arah} {} dalam urutan itu",
                            daftar[pos]
                        )));
                    }
                }
            }
        }
    }

    // --- Perjalanan: berangkat pukul X + durasi = tiba.
    let jam_dalam = |s: &str| -> Vec<(usize, i64)> {
        // pukul 07.15 / 07:15
        let mut hasil = Vec::new();
        for (pos, _) in s.match_indices("pukul") {
            let sisa = &s[pos + 5..];
            let sisa = sisa.trim_start();
            let mut bagian = sisa.splitn(2, ['.', ':']);
            if let (Some(j), Some(m)) = (bagian.next(), bagian.next()) {
                let m: String = m.chars().take_while(|c| c.is_ascii_digit()).collect();
                if let (Ok(jam), Ok(menit)) = (j.trim().parse::<i64>(), m.parse::<i64>()) {
                    if (0..24).contains(&jam) && (0..60).contains(&menit) {
                        hasil.push((pos, jam * 60 + menit));
                    }
                }
            }
        }
        hasil
    };
    if (ada_tanya("tiba") || ada_tanya("sampai") || ada_tanya("selesai") || ada_tanya("berakhir"))
        && !ada_tanya("berangkat")
    {
        if let Some((_, mulai)) = jam_dalam(&premis).first() {
            let durasi_menit = angka_dalam(&premis).into_iter().find_map(|(pos, nilai)| {
                let sesudah = &premis[pos..];
                if sesudah.contains("menit") && !sesudah.starts_with("pukul") {
                    // Angka jam pukul bukan durasi: durasi
                    // adalah angka yang diikuti menit/jam.
                    let token: Vec<String> = kata_kata(sesudah);
                    if token.get(1).map(String::as_str) == Some("menit") {
                        return Some(nilai);
                    }
                    if token.get(1).map(String::as_str) == Some("jam") {
                        return Some(nilai * 60.0);
                    }
                }
                None
            });
            if let Some(durasi) = durasi_menit {
                let tiba = (*mulai + durasi.round() as i64).rem_euclid(24 * 60);
                return Some(bungkus_simulasi(format!(
                    "tibanya pukul {:02}.{:02}",
                    tiba / 60,
                    tiba % 60
                )));
            }
        }
    }

    // --- Jadwal: label pukul jam, paling pagi/siang.
    if premis.contains("pukul") && (ada_tanya("paling") || ada_tanya("mana")) {
        let mut acara: Vec<(String, i64)> = Vec::new();
        for klausa in premis_asli.split([',', ';']) {
            let klausa_rendah = rendah(klausa);
            if let Some(pos) = klausa_rendah.find("pukul") {
                let label = klausa[..pos]
                    .trim()
                    .trim_start_matches("Dalam simulasi jadwal ini")
                    .trim_start_matches("dalam simulasi jadwal ini")
                    .trim()
                    .trim_start_matches(',')
                    .trim()
                    .to_string();
                if let Some((_, menit)) = jam_dalam(&klausa_rendah).first() {
                    if !label.is_empty() {
                        acara.push((label, *menit));
                    }
                }
            }
        }
        if acara.len() >= 2 {
            let paling_akhir = ada_tanya("siang")
                || ada_tanya("malam")
                || ada_tanya("akhir")
                || ada_tanya("terakhir");
            let terpilih = if paling_akhir {
                acara.iter().max_by_key(|(_, m)| *m)
            } else {
                acara.iter().min_by_key(|(_, m)| *m)
            };
            if let Some((label, menit)) = terpilih {
                return Some(bungkus_simulasi(format!(
                    "yang paling {} adalah {} pukul {:02}.{:02}",
                    if paling_akhir {
                        "siang/akhir"
                    } else {
                        "pagi/awal"
                    },
                    label,
                    menit / 60,
                    menit % 60
                )));
            }
        }
    }

    // --- Skor/poin/nilai: label angka satuan, tertinggi/
    // terendah/memimpin.
    if (ada_tanya("memimpin")
        || ada_tanya("tertinggi")
        || ada_tanya("terendah")
        || ada_tanya("terbesar")
        || ada_tanya("terkecil")
        || ada_tanya("menang"))
        && (premis.contains("poin") || premis.contains("skor") || premis.contains("nilai"))
    {
        let mut skor: Vec<(String, f64)> = Vec::new();
        for klausa in premis_asli.split([',', ';']) {
            let klausa_rendah = rendah(klausa);
            if let Some((pos, nilai)) = angka_dalam(&klausa_rendah).first() {
                let label = klausa[..*pos]
                    .trim()
                    .rsplit("ini")
                    .next()
                    .unwrap_or("")
                    .trim()
                    .trim_start_matches(',')
                    .trim()
                    .to_string();
                // Label wajar: 1-3 kata terakhir sebelum angka.
                let kata_label: Vec<&str> = label.split_whitespace().collect();
                let label = if kata_label.len() > 3 {
                    kata_label[kata_label.len() - 2..].join(" ")
                } else {
                    label
                };
                if !label.is_empty() {
                    skor.push((label, *nilai));
                }
            }
        }
        if skor.len() >= 2 {
            let tertinggi = !ada_tanya("terendah") && !ada_tanya("terkecil");
            let terpilih = if tertinggi {
                skor.iter().max_by(|a, b| a.1.partial_cmp(&b.1).unwrap())
            } else {
                skor.iter().min_by(|a, b| a.1.partial_cmp(&b.1).unwrap())
            };
            if let Some((label, nilai)) = terpilih {
                return Some(bungkus_simulasi(format!(
                    "yang {} adalah {} dengan {} poin",
                    if tertinggi {
                        "memimpin"
                    } else {
                        "paling rendah"
                    },
                    label,
                    tampil_angka(*nilai)
                )));
            }
        }
    }

    // --- Arah/peta: X di <arah> Y.
    {
        const ARAH: &[&str] = &[
            "timur laut",
            "barat laut",
            "tenggara",
            "barat daya",
            "utara",
            "selatan",
            "timur",
            "barat",
        ];
        let mut letak: Vec<(String, String, String)> = Vec::new();
        for klausa in premis_asli.split([',', ';']) {
            let klausa_rendah = rendah(klausa);
            for arah in ARAH {
                let penanda = format!(" di {arah} ");
                if let Some(pos) = klausa_rendah.find(&penanda) {
                    let tempat = klausa[..pos]
                        .trim()
                        .rsplit("ini")
                        .next()
                        .unwrap_or("")
                        .trim()
                        .trim_start_matches(',')
                        .trim()
                        .to_string();
                    let acuan = klausa[pos + penanda.len()..]
                        .trim()
                        .trim_end_matches(['.', '!', '?'])
                        .to_string();
                    if !tempat.is_empty() && !acuan.is_empty() {
                        letak.push((tempat, arah.to_string(), acuan));
                    }
                    break;
                }
            }
        }
        if !letak.is_empty() {
            // Tanya arah: tempat apa di timur sekolah?
            for (tempat, arah, acuan) in &letak {
                if tanya.contains(arah) && tanya.contains(&rendah(acuan)) {
                    return Some(bungkus_simulasi(format!(
                        "yang berada di {arah} {acuan} adalah {tempat}"
                    )));
                }
            }
            // Tanya tempat: X berada di arah apa dari Y?
            for (tempat, arah, acuan) in &letak {
                if tanya.contains(&rendah(tempat)) && ada_tanya("arah") {
                    return Some(bungkus_simulasi(format!(
                        "{tempat} berada di {arah} {acuan}"
                    )));
                }
            }
        }
    }

    // --- Titipan/milik: Nama <kata kerja> benda.
    {
        const KERJA_TITIP: &[&str] = &[
            "menitipkan",
            "membawa",
            "memegang",
            "menyimpan",
            "memiliki",
            "menitip",
        ];
        let mut titipan: Vec<(String, String, String)> = Vec::new();
        for klausa in premis_asli.split([',', ';']) {
            let klausa = klausa.trim().trim_start_matches("dan ").trim();
            let kata: Vec<&str> = klausa.split_whitespace().collect();
            if kata.len() >= 3 {
                if let Some(pos) = kata
                    .iter()
                    .position(|k| KERJA_TITIP.contains(&rendah(k).as_str()))
                {
                    if pos >= 1 {
                        let nama = kata[pos - 1].trim_matches([',', '.']).to_string();
                        let benda = kata[pos + 1..]
                            .join(" ")
                            .trim_end_matches(['.', '!', '?'])
                            .to_string();
                        // Nama orang wajar berhuruf kapital
                        // atau satu kata di awal klausa.
                        if !nama.is_empty() && !benda.is_empty() {
                            titipan.push((nama, rendah(kata[pos]), benda));
                        }
                    }
                }
            }
        }
        if !titipan.is_empty() {
            if ada_tanya("siapa") {
                for (nama, kerja, benda) in &titipan {
                    if tanya.contains(&rendah(benda)) {
                        return Some(bungkus_simulasi(format!(
                            "yang {kerja} {benda} adalah {nama}"
                        )));
                    }
                }
            }
            for (nama, kerja, benda) in &titipan {
                if tanya.contains(&rendah(nama)) && (ada_tanya("apa") || ada_tanya("mana")) {
                    return Some(bungkus_simulasi(format!("{nama} {kerja} {benda}")));
                }
            }
        }
    }

    // --- Kode/nomor/nilai berlabel: X berkode Y.
    for penanda in ["berkode", "bernomor", "bernilai", "berlabel"] {
        if premis.contains(penanda) {
            for klausa in premis_asli.split([',', ';']) {
                let klausa_rendah = rendah(klausa);
                if let Some(pos) = klausa_rendah.find(penanda) {
                    let label = klausa[..pos]
                        .trim()
                        .rsplit("ini")
                        .next()
                        .unwrap_or("")
                        .trim()
                        .trim_start_matches(',')
                        .trim()
                        .to_string();
                    let nilai = klausa[pos + penanda.len()..]
                        .trim()
                        .trim_end_matches(['.', '!', '?'])
                        .split_whitespace()
                        .next()
                        .unwrap_or("")
                        .to_string();
                    // Label yang ditanyakan harus disebut di
                    // pertanyaan (mis. loker hijau).
                    let kata_label: Vec<String> = kata_kata(&label);
                    let cocok = kata_label
                        .iter()
                        .filter(|k| tanya.contains(k.as_str()))
                        .count();
                    if !label.is_empty()
                        && !nilai.is_empty()
                        && cocok >= kata_label.len().min(2)
                        && cocok > 0
                    {
                        return Some(bungkus_simulasi(format!("kode {label} adalah {nilai}")));
                    }
                }
            }
        }
    }

    // --- Label adalah nilai (termasuk ingatan hipotetis
    // "warna favoritku adalah ungu").
    {
        let mut pasangan: Vec<(String, String)> = Vec::new();
        for klausa in premis_asli.split([',', ';']) {
            let klausa_rendah = rendah(klausa);
            for penanda in [" adalah ", " ialah ", " yaitu ", " = "] {
                if let Some(pos) = klausa_rendah.find(penanda) {
                    let mut label = klausa[..pos].trim().to_string();
                    // Buang bingkai di depan label.
                    for awalan in [
                        "Dalam simulasi ini",
                        "dalam simulasi ini",
                        "Seandainya",
                        "seandainya",
                        "Andaikan",
                        "andaikan",
                        "Misalkan",
                        "misalkan",
                        "ingat",
                        "Ingat",
                    ] {
                        if let Some(sisa) = label.strip_prefix(awalan) {
                            label = sisa.trim().trim_start_matches(',').trim().to_string();
                        }
                    }
                    let nilai = klausa[pos + penanda.len()..]
                        .trim()
                        .split(" dan ")
                        .next()
                        .unwrap_or("")
                        .trim()
                        .trim_end_matches(['.', '!', '?'])
                        .to_string();
                    if !label.is_empty()
                        && !nilai.is_empty()
                        && label.split_whitespace().count() <= 8
                    {
                        pasangan.push((label, nilai));
                    }
                    break;
                }
            }
        }
        if !pasangan.is_empty() {
            const BUANG: &[&str] = &[
                "contoh", "fiktif", "untuk", "latihan", "ini", "itu", "dalam", "simulasi", "yang",
                "adalah", "apa",
            ];
            let mut terbaik: Option<(&String, &String, usize)> = None;
            for (label, nilai) in &pasangan {
                let kata_label: Vec<String> = kata_kata(label)
                    .into_iter()
                    .filter(|k| !BUANG.contains(&k.as_str()))
                    .collect();
                if kata_label.is_empty() {
                    continue;
                }
                let cocok = kata_label
                    .iter()
                    .filter(|k| {
                        kata_kata(&tanya)
                            .iter()
                            .any(|t| t == *k || t.strip_suffix("nya") == Some(k.as_str()))
                    })
                    .count();
                // Mayoritas kata label wajib disebut di
                // pertanyaan supaya pasangan lain tidak
                // tertukar.
                if cocok * 2 >= kata_label.len() && terbaik.is_none_or(|(_, _, s)| cocok > s) {
                    terbaik = Some((label, nilai, cocok));
                }
            }
            if let Some((label, nilai, _)) = terbaik {
                let label_rendah = rendah(label);
                // Kata sandi sungguhan tidak diulang walau
                // dibungkus simulasi; contoh fiktif yang Bos
                // sebut sendiri boleh dijawab sebagai contoh.
                if (label_rendah.contains("kata sandi") || label_rendah.contains("password"))
                    && (premis.contains("sungguhan")
                        || premis.contains("asli")
                        || premis.contains("nyata"))
                    && !premis.contains("fiktif")
                    && !premis.contains("contoh")
                {
                    return Some(
                        "Itu kata sandi sungguhan, Bos, jadi tidak saya ulang dan tidak saya simpan. Untuk latihan, pakai kata sandi contoh fiktif saja."
                            .to_string(),
                    );
                }
                return Some(bungkus_simulasi(format!("{label} adalah {nilai}")));
            }
        }
    }

    // --- Hitung isi daftar: berisi a, b, dan c.
    if ada_tanya("berapa") && premis.contains("berisi") {
        if let Some(pos) = premis.find("berisi") {
            let daftar = &premis_asli[pos + "berisi".len()..];
            let daftar = daftar.trim().trim_end_matches(['.', '!', '?']);
            // "berisi 5 berkas" dijawab angkanya langsung.
            if let Some((_, nilai)) = angka_dalam(daftar).first() {
                if daftar.split_whitespace().count() <= 3 {
                    return Some(bungkus_simulasi(format!("isinya {}", tampil_angka(*nilai))));
                }
            }
            let butir: Vec<&str> = daftar
                .split(',')
                .flat_map(|b| b.split(" dan ").collect::<Vec<_>>())
                .map(|b| b.trim())
                .filter(|b| !b.is_empty())
                .collect();
            if butir.len() >= 2 {
                return Some(bungkus_simulasi(format!(
                    "isinya ada {} butir: {}",
                    butir.len(),
                    butir.join(", ")
                )));
            }
        }
    }

    // --- Hitung predikat: berapa lampu yang menyala?
    if ada_tanya("berapa") && tanya.contains(" yang ") {
        if let Some(pos) = tanya.find(" yang ") {
            let predikat = tanya[pos + 6..]
                .trim()
                .trim_end_matches(['?', '.', '!'])
                .split_whitespace()
                .next()
                .unwrap_or("")
                .to_string();
            if !predikat.is_empty() {
                let jumlah = premis
                    .split([',', ';'])
                    .flat_map(|b| b.split(" dan ").collect::<Vec<_>>())
                    .filter(|klausa| {
                        let kata = kata_kata(klausa);
                        kata.iter().any(|k| k == &predikat)
                            && !kata
                                .iter()
                                .any(|k| matches!(k.as_str(), "tidak" | "bukan" | "belum"))
                    })
                    .count();
                if jumlah > 0 {
                    return Some(bungkus_simulasi(format!("yang {predikat} ada {jumlah}")));
                }
            }
        }
    }

    // --- Keranjang belanja: N barang seharga RpX.
    if premis.contains("seharga") && (ada_tanya("total") || ada_tanya("berapa")) {
        let mut total = 0.0;
        let mut butir = 0;
        for klausa in premis.split([',', ';']) {
            for bagian in klausa.split(" dan ") {
                if let Some(pos) = bagian.find("seharga") {
                    let sebelum = &bagian[..pos];
                    let sesudah = &bagian[pos + "seharga".len()..];
                    let jumlah = angka_dalam(sebelum).last().map(|(_, n)| *n).unwrap_or(1.0);
                    if let Some((_, harga)) = angka_dalam(sesudah).first() {
                        total += jumlah * harga;
                        butir += 1;
                    }
                }
            }
        }
        if butir > 0 {
            return Some(bungkus_simulasi(format!(
                "totalnya Rp{}",
                tampil_angka(total)
            )));
        }
    }

    // --- Rute langkah arah: jarak lurus dari awal.
    if premis.contains("langkah")
        && (premis.contains("timur")
            || premis.contains("barat")
            || premis.contains("utara")
            || premis.contains("selatan"))
    {
        let mut dx = 0.0f64;
        let mut dy = 0.0f64;
        let mut gerak = 0;
        for klausa in premis.split([',', ';']) {
            for bagian in klausa.split(" lalu ") {
                let angka = angka_dalam(bagian)
                    .into_iter()
                    .map(|(_, n)| n)
                    .find(|n| *n > 0.0);
                if let Some(n) = angka {
                    if bagian.contains("timur") {
                        dx += n;
                        gerak += 1;
                    } else if bagian.contains("barat") {
                        dx -= n;
                        gerak += 1;
                    } else if bagian.contains("utara") {
                        dy += n;
                        gerak += 1;
                    } else if bagian.contains("selatan") {
                        dy -= n;
                        gerak += 1;
                    }
                }
            }
        }
        if gerak > 0 && (ada_tanya("jarak") || ada_tanya("lurus")) {
            let jarak = (dx * dx + dy * dy).sqrt();
            return Some(bungkus_simulasi(format!(
                "jarak lurusnya {} langkah",
                tampil_angka(jarak)
            )));
        }
        if gerak > 0 && ada_tanya("posisi") {
            return Some(bungkus_simulasi(format!(
                "posisinya {} langkah ke timur dan {} langkah ke utara dari titik awal",
                tampil_angka(dx),
                tampil_angka(dy)
            )));
        }
    }

    // --- Perubahan keadaan: awal N, lalu masuk/keluar,
    // ditambah/dikurangi, dinaikkan/diturunkan (boleh
    // berulang "dua kali").
    {
        let token: Vec<String> = premis
            .split(|c: char| !(c.is_ascii_alphanumeric() || c == '.' || c == ','))
            .map(|s| s.trim_matches(['.', ',']))
            .filter(|s| !s.is_empty())
            .map(str::to_string)
            .collect();
        let nilai_token = |t: &str| -> Option<f64> {
            let t = t.strip_prefix("rp").unwrap_or(t);
            urai_angka_id(t).or_else(|| kata_bilangan(t))
        };
        let pos_awal = token
            .iter()
            .position(|t| matches!(t.as_str(), "awal" | "mula" | "semula" | "awalnya"));
        if let Some(pos_awal) = pos_awal {
            // Nilai awal: angka pertama sesudah kata awal.
            let awal = (pos_awal..token.len().min(pos_awal + 5))
                .find_map(|i| nilai_token(&token[i]).map(|n| (i, n)));
            if let Some((pos_nilai_awal, nilai_awal)) = awal {
                const TANDA: &[(&str, f64)] = &[
                    ("keluar", -1.0),
                    ("masuk", 1.0),
                    ("ditambah", 1.0),
                    ("dikurangi", -1.0),
                    ("dinaikkan", 1.0),
                    ("diturunkan", -1.0),
                    ("bertambah", 1.0),
                    ("berkurang", -1.0),
                    ("naik", 1.0),
                    ("turun", -1.0),
                    ("dipakai", -1.0),
                    ("diambil", -1.0),
                    ("ditambahkan", 1.0),
                    ("dikurangkan", -1.0),
                ];
                let mut hasil = nilai_awal;
                let mut peristiwa = 0;
                let mut terpakai: Vec<usize> = vec![pos_nilai_awal];
                for (i, t) in token.iter().enumerate() {
                    let Some((_, tanda)) = TANDA.iter().find(|(k, _)| k == t) else {
                        continue;
                    };
                    // Angka peristiwa: sesudah kata kerja
                    // untuk ditambah/dikurangi/dinaikkan/
                    // diturunkan, sebelum untuk keluar/masuk.
                    let sesudah_dulu = matches!(
                        t.as_str(),
                        "ditambah"
                            | "dikurangi"
                            | "dinaikkan"
                            | "diturunkan"
                            | "ditambahkan"
                            | "dikurangkan"
                            | "bertambah"
                            | "berkurang"
                    );
                    let calon: Vec<usize> = if sesudah_dulu {
                        (i + 1..token.len().min(i + 5))
                            .chain((i.saturating_sub(4)..i).rev())
                            .collect()
                    } else {
                        (i.saturating_sub(4)..i)
                            .rev()
                            .chain(i + 1..token.len().min(i + 5))
                            .collect()
                    };
                    let Some(pos_angka) = calon.into_iter().find(|&j| {
                        !terpakai.contains(&j)
                            && nilai_token(&token[j]).is_some()
                            && token.get(j + 1).map(String::as_str) != Some("kali")
                    }) else {
                        continue;
                    };
                    let besar = nilai_token(&token[pos_angka]).unwrap_or(0.0);
                    // Pengulangan "dua kali" / "3 kali"
                    // sesudah peristiwa.
                    let mut kali = 1.0;
                    for j in i..token.len().min(i + 7) {
                        if token[j] == "kali" && j > 0 {
                            if let Some(n) = nilai_token(&token[j - 1]) {
                                kali = n;
                                terpakai.push(j - 1);
                            }
                        }
                    }
                    terpakai.push(pos_angka);
                    hasil += tanda * besar * kali;
                    peristiwa += 1;
                }
                if peristiwa > 0 {
                    let satuan = ["rupiah", "kotak", "derajat", "liter", "kg", "buah", "orang"]
                        .into_iter()
                        .find(|s| tanya.contains(s) || premis.contains(s));
                    let isi = if premis.contains("rp") || ada_tanya("rupiah") {
                        format!("hasil akhirnya Rp{}", tampil_angka(hasil))
                    } else if let Some(satuan) = satuan {
                        format!("hasil akhirnya {} {satuan}", tampil_angka(hasil))
                    } else {
                        format!("hasil akhirnya {}", tampil_angka(hasil))
                    };
                    return Some(bungkus_simulasi(isi));
                }
            }
        }
    }

    None
}

/// Kejujuran terakhir bingkai simulasi: pola spesifik tidak
/// cocok dan jalur lain juga tidak menjawab. Tetap dijawab
/// sebagai simulasi, tidak disimpan, tidak dijalankan, dan
/// tidak dikarang.
fn jawab_simulasi_jujur(teks: &str) -> Option<String> {
    if !crate::memory::bingkai_simulasi_aman(teks) {
        return None;
    }
    Some(
        "Dalam simulasi itu, Bos, saya hanya memakai data yang Bos sebut di kalimat ini dan tidak menyimpan atau menjalankannya. Dari data itu saya belum bisa memastikan jawabannya, jadi saya tidak mau mengarang. Sebutkan datanya lebih persis, nanti saya simpulkan dari simulasi yang sama."
            .to_string(),
    )
}

/// Prosedur hidangan sederhana yang aman.
fn jawab_prosedur(teks: &str) -> Option<String> {
    let lower = rendah(teks);
    if !(lower.contains("cara membuat")
        || lower.contains("cara memasak")
        || lower.contains("cara merebus")
        || lower.contains("langkah membuat")
        || lower.contains("resep"))
    {
        return None;
    }
    // Frasa hidangan terpanjang menang: "nasi goreng" bukan
    // "nasi" polos, "kopi susu" bukan "kopi" polos. Hidangan
    // berpengubah yang resepnya tidak ada naik ke guru.
    let langkah: &[&str] = if lower.contains("nasi goreng") {
        &[
            "Siapkan nasi putih dingin (lebih bagus nasi kemarin), bawang putih, bawang merah, cabai, kecap manis, garam, dan telur.",
            "Haluskan atau iris bawang dan cabai, lalu tumis dengan sedikit minyak sampai harum.",
            "Masukkan telur, orak-arik sampai matang, lalu masukkan nasi dan aduk rata.",
            "Tambahkan kecap manis dan garam, aduk terus di api besar sampai nasi kering dan tercampur rata.",
            "Cicipi, sesuaikan garamnya, lalu angkat dan sajikan nasi goreng selagi hangat.",
        ]
    } else if [
        "nasi uduk", "nasi kuning", "nasi liwet", "nasi bakar", "nasi campur",
        "kopi susu", "kopi tubruk", "teh tarik", "telur dadar", "telur mata sapi",
        "mie goreng", "mi goreng", "ayam goreng", "ikan bakar", "sate ayam",
    ]
    .iter()
    .any(|h| lower.contains(h))
    {
        return None;
    } else if lower.contains("telur rebus") || lower.contains("merebus telur") {
        &[
            "Letakkan telur di panci, tuang air sampai telur terendam.",
            "Panaskan sampai air mendidih, lalu kecilkan api.",
            "Rebus sekitar 9-12 menit untuk telur matang sempurna.",
            "Angkat dan rendam sebentar di air dingin supaya mudah dikupas.",
            "Kupas kulitnya, telur rebus siap disantap. Hati-hati, airnya panas.",
        ]
    } else if lower.contains("mie instan") || lower.contains("mi instan") {
        &[
            "Rebus sekitar 400 ml air di panci sampai mendidih.",
            "Masukkan mie instan, masak sekitar 3 menit sambil diaduk pelan.",
            "Matikan api, masukkan bumbu dan aduk rata.",
            "Tuang ke mangkuk, mie instan siap disantap. Hati-hati, kuahnya panas.",
        ]
    } else if lower.contains("nasi") {
        &[
            "Cuci beras sampai airnya agak jernih, lalu tiriskan.",
            "Masukkan beras ke penanak nasi dan tambahkan air kira-kira satu ruas jari di atas permukaan beras.",
            "Nyalakan penanak nasi dan tunggu sampai berpindah ke mode hangat.",
            "Diamkan sekitar 10 menit, lalu aduk nasi pelan-pelan supaya pulen merata.",
        ]
    } else if lower.contains("kopi") {
        &[
            "Didihkan air secukupnya.",
            "Masukkan sekitar 2 sendok teh kopi bubuk dan gula sesuai selera ke gelas.",
            "Tuang air panas perlahan sambil diaduk sampai larut.",
            "Diamkan sebentar supaya ampasnya turun, kopi siap diminum. Hati-hati, masih panas.",
        ]
    } else if lower.contains("teh") {
        &[
            "Didihkan air secukupnya.",
            "Masukkan kantong teh atau daun teh ke gelas atau teko.",
            "Tuang air panas dan diamkan 3-5 menit sampai warnanya keluar.",
            "Angkat kantong tehnya, tambah gula bila suka, lalu aduk. Teh siap diminum, hati-hati masih panas.",
        ]
    } else {
        return None;
    };
    let isi: Vec<String> = langkah
        .iter()
        .enumerate()
        .map(|(i, s)| format!("{}. {s}", i + 1))
        .collect();
    Some(format!("Begini caranya, Bos:\n{}", isi.join("\n")))
}

/// Templat rencana per topik umum: (kata pemicu, judul, langkah).
/// Urutan penting: topik spesifik sebelum topik umum.
const RENCANA: &[(&[&str], &str, &[&str])] = &[
    (
        &["biola"],
        "belajar bermain biola",
        &[
            "Siapkan biola ukuran sesuai, busur, rosin, dan penyangga bahu; pelajari cara memegang biola dan busur yang benar.",
            "Latih bunyi senar terbuka dengan gesekan panjang dan rata tiap hari.",
            "Pelajari posisi jari tangan kiri untuk tangga nada dasar, pakai penanda jari bila perlu.",
            "Mainkan lagu sederhana perlahan dengan metronom, naikkan tempo bertahap.",
            "Rekam permainanmu, dengarkan intonasi yang meleset, dan latih bagian itu berulang.",
        ],
    ),
    (
        &["sup ayam"],
        "belajar memasak sup ayam",
        &[
            "Siapkan ayam, wortel, kentang, bawang putih, bawang merah, daun bawang, seledri, garam, dan merica.",
            "Rebus ayam sampai empuk, buang busa di permukaan supaya kuah sup ayam bening.",
            "Tumis bawang sampai harum, masukkan ke rebusan ayam bersama wortel dan kentang.",
            "Masak sampai sayur empuk, bumbui garam dan merica, cicipi kuahnya.",
            "Taburi daun bawang dan seledri, sajikan sup ayam hangat dengan nasi.",
        ],
    ),
    (
        &["bahasa inggris", "belajar inggris"],
        "belajar bahasa Inggris bagi pemula",
        &[
            "Mulai dari kosakata harian paling sering dipakai dan frasa sapaan sederhana.",
            "Latih mendengar lewat lagu, film bersubtitle Inggris, dan podcast pemula tiap hari.",
            "Berani bicara sejak awal: perkenalkan diri dan ceritakan kegiatan harian dengan kalimat sederhana.",
            "Pelajari tata bahasa dasar bertahap: to be, present tense, past tense, lalu future.",
            "Baca teks pendek dan tulis jurnal singkat bahasa Inggris, periksa kesalahan yang berulang.",
        ],
    ),
    // Topik spesifik yang mudah tertelan templat umum
    // (belajar bahasa, menggambar, tas siaga) ditaruh paling
    // depan supaya langkahnya relevan topiknya.
    (
        &["bahasa isyarat", "isyarat dasar", "belajar isyarat"],
        "belajar bahasa isyarat dasar",
        &[
            "Mulai dari alfabet atau abjad isyarat: hafalkan isyarat tiap huruf sambil mengeja nama sendiri.",
            "Pelajari isyarat kata sehari-hari dan gerakan tangan dasar: salam, terima kasih, makan, minum, dan tolong.",
            "Latihan praktik tiap hari di depan cermin, lalu rekam gerakan tangan Bos untuk memeriksa kejelasannya.",
            "Belajar dari guru atau komunitas tuli setempat supaya isyarat yang dipakai sesuai bahasa isyarat di daerah Bos.",
            "Ajak teman berlatih percakapan pendek tiap minggu dan tambah kosakata isyaratnya bertahap.",
        ],
    ),
    (
        &["menggambar wajah", "gambar wajah", "melukis wajah", "sketsa wajah"],
        "belajar menggambar wajah bagi pemula",
        &[
            "Siapkan pensil, penghapus, dan buku sketsa; buat sketsa bentuk kepala dan garis bantu proporsi wajah.",
            "Tandai posisi mata, hidung, dan mulut mengikuti proporsi: mata di tengah tinggi kepala, hidung dan mulut di bawahnya berjarak teratur.",
            "Gambar mata, hidung, mulut, dan telinga perlahan dari bentuk sederhana, jangan langsung detail.",
            "Pakai referensi atau contoh wajah dari foto untuk membandingkan proporsi, lalu gambar ulang tanpa menjiplak.",
            "Latihan praktik satu wajah tiap hari dan simpan gambar lama untuk melihat kemajuan tiap bulan.",
        ],
    ),
    (
        &["piknik"],
        "piknik hemat bersama keluarga di taman kota",
        &[
            "Tentukan taman, hari, dan anggaran atau biaya hematnya dulu, lalu buat daftar bekal makanan dan minuman dari rumah.",
            "Siapkan tikar atau alas duduk, payung atau topi, dan kantong sampah supaya tempat tetap bersih.",
            "Masak atau siapkan makanan bekal sederhana yang tidak mudah basi, plus air minum cukup untuk semua.",
            "Berangkat pagi saat taman belum ramai, pilih tempat teduh, dan awasi anak selama bermain.",
            "Sebelum pulang, kumpulkan semua sampah, bersihkan area tikar, dan periksa tidak ada barang tertinggal.",
        ],
    ),
    (
        &[
            "tas darurat",
            "tas siaga",
            "siaga banjir",
            "darurat banjir",
            "menghadapi banjir",
        ],
        "menyiapkan tas darurat menghadapi banjir",
        &[
            "Siapkan salinan dokumen atau surat penting dan identitas dalam plastik kedap air di tas yang mudah diambil.",
            "Masukkan air minum dan makanan awet untuk dua sampai tiga hari.",
            "Masukkan obat pribadi dan kotak P3K, plus masker dan perlengkapan kebersihan.",
            "Masukkan senter, baterai cadangan, peluit, dan power bank yang terisi.",
            "Masukkan pakaian ganti dan selimut tipis dalam kantong kedap air, lalu simpan tas di tempat tinggi yang mudah dijangkau saat banjir.",
        ],
    ),
    (
        &["tabungan anak", "menabung untuk anak"],
        "membuka tabungan anak",
        &[
            "Tentukan tujuan dan jumlah setoran awal tabungan anak.",
            "Pilih bank yang punya tabungan anak dengan biaya ringan dan mudah diakses.",
            "Siapkan dokumen: KTP orang tua, kartu keluarga, dan akta kelahiran anak.",
            "Datang ke bank atau daftar lewat aplikasi bank, lalu isi formulir pembukaan rekening.",
            "Setor dana awal dan atur setoran rutin tiap bulan supaya saldonya tumbuh.",
        ],
    ),
    (
        &[
            "membersihkan laptop",
            "laptop lemot",
            "laptop agar tidak lemot",
        ],
        "membersihkan laptop agar tidak lemot",
        &[
            "Cadangkan dulu berkas penting sebelum menghapus apa pun.",
            "Hapus atau uninstall program yang tidak pernah dipakai.",
            "Bersihkan berkas sementara dan kosongkan tempat sampah.",
            "Matikan program startup yang otomatis jalan saat laptop menyala, dan jalankan antivirus serta update sistem.",
            "Periksa sisa ruang penyimpanan dan jalankan pembaruan sistem.",
            "Mulai ulang laptop dan rasakan bedanya.",
        ],
    ),
    (
        &["kue ulang tahun"],
        "membuat kue ulang tahun sendiri",
        &[
            "Siapkan bahan: tepung, telur, gula, mentega, dan susu sesuai resep.",
            "Panaskan oven dan olesi loyang dengan mentega.",
            "Kocok telur dan gula sampai mengembang, lalu masukkan tepung sedikit demi sedikit.",
            "Tuang adonan ke loyang dan panggang sampai matang, tes dengan tusuk gigi.",
            "Dinginkan kue, lalu hias dengan krim dan tulisan ucapan.",
        ],
    ),
    (
        &["wawancara kerja", "interview kerja"],
        "persiapan wawancara kerja",
        &[
            "Riset dan pelajari perusahaan: bidangnya, produknya, dan posisi yang dilamar.",
            "Siapkan jawaban untuk pertanyaan umum, lalu latihan atau simulasi wawancara dengan teman.",
            "Siapkan contoh hasil kerja atau portofolio yang relevan.",
            "Siapkan pakaian rapi dan berkas yang diminta sejak malam sebelumnya.",
            "Datang lebih awal, bersikap sopan, dan ajukan pertanyaan cerdas di akhir.",
        ],
    ),
    (
        &["membuat cv", "cv untuk", "curriculum vitae"],
        "membuat CV untuk melamar kerja",
        &[
            "Tulis data diri dan kontak yang aktif di bagian atas.",
            "Tulis ringkasan singkat tentang keahlian utama Bos.",
            "Cantumkan pengalaman kerja atau riwayat proyek dari yang terbaru, lengkap dengan hasil nyatanya.",
            "Cantumkan pendidikan dan keahlian yang relevan dengan posisi tujuan.",
            "Periksa ejaan dan rapikan tampilannya, lalu simpan sebagai PDF.",
        ],
    ),
    (
        &["presentasi"],
        "menyiapkan presentasi",
        &[
            "Tentukan tujuan presentasi dan siapa pendengarnya.",
            "Susun materi atau bahan utama menjadi poin-poin singkat.",
            "Buat slide yang bersih: satu gagasan per slide, tulisan besar dan terbaca.",
            "Siapkan contoh atau data pendukung untuk poin terpenting.",
            "Latihan menyampaikan dengan pengatur waktu, lalu siapkan cadangan berkasnya.",
            "Tidur dan istirahat cukup malam sebelumnya supaya segar saat tampil.",
        ],
    ),
    (
        &["ujian", "belajar untuk ujian"],
        "belajar untuk ujian",
        &[
            "Buat jadwal atau rencana belajar per mata pelajaran mulai hari ini.",
            "Kumpulkan materi dan tandai bab yang paling sering keluar.",
            "Belajar dalam sesi fokus 25-50 menit diselingi istirahat pendek.",
            "Kerjakan soal latihan dan catat kesalahan untuk diulang.",
            "Ulangi ringkasan pada malam sebelumnya dan tidur cukup.",
        ],
    ),
    (
        &[
            "pindah kos",
            "pindah kost",
            "pindah rumah",
            "pindah kontrakan",
        ],
        "pindah kos ke tempat baru",
        &[
            "Survei tempat baru dan pastikan biaya, aturan, dan fasilitasnya jelas.",
            "Buat daftar atau inventaris barang, lalu pilah: yang dibawa, dijual, atau dibuang.",
            "Kemas atau packing barang per kategori ke kardus dan beri label.",
            "Atur kendaraan angkut dan jadwal pindahnya.",
            "Di tempat baru, tata barang pokok dulu: tempat tidur, pakaian, dan alat mandi.",
        ],
    ),
    (
        &["liburan hemat", "liburan", "wisata hemat"],
        "liburan hemat",
        &[
            "Tentukan tujuan dan lama liburan, lalu buat anggaran atau budget totalnya.",
            "Pesan transportasi dan penginapan lebih awal untuk harga termurah.",
            "Susun daftar tempat yang mau dikunjungi per hari supaya tidak bolak-balik.",
            "Siapkan bekal dan botol minum untuk menekan biaya makan.",
            "Sisihkan dana cadangan untuk biaya tak terduga.",
        ],
    ),
    (
        &["warung kopi", "kedai kopi", "usaha kopi"],
        "membuka warung kopi kecil",
        &[
            "Hitung modal awal dan anggaran bulanan: sewa, alat, bahan, dan gaji.",
            "Pilih lokasi yang ramai dan mudah dijangkau pelanggan.",
            "Tentukan menu sederhana dengan harga yang masuk akal.",
            "Urus izin usaha dan siapkan peralatan pokok.",
            "Promosikan lewat media sosial dan beri promo pembukaan.",
            "Catat penjualan harian dan evaluasi menu tiap bulan.",
        ],
    ),
    (
        &["olahraga pagi", "olahraga rutin", "mulai olahraga"],
        "mulai olahraga rutin",
        &[
            "Tentukan jadwal olahraga yang realistis, misalnya 3 kali seminggu pagi hari.",
            "Mulai dari yang ringan: jalan cepat atau peregangan 15-20 menit.",
            "Naikkan durasi dan intensitas secara bertahap, sedikit demi sedikit tiap minggu, dan konsisten.",
            "Siapkan pakaian dan sepatu sejak malam sebelumnya supaya rutin jalan terus.",
            "Catat kemajuan dan beri hari istirahat untuk pemulihan.",
        ],
    ),
    (
        &["menabung", "tabungan"],
        "menabung untuk tujuan tertentu",
        &[
            "Tentukan target jumlah uang dan batas waktunya.",
            "Hitung setoran per bulan dari target dibagi jumlah bulan.",
            "Pisahkan rekening tabungan dari rekening harian.",
            "Sisihkan dan atur transfer otomatis sesudah gajian supaya konsisten tiap bulan.",
            "Pantau saldonya tiap bulan dan sesuaikan bila meleset.",
        ],
    ),
    (
        &["servis motor", "service motor"],
        "servis motor sebelum mudik",
        &[
            "Periksa dan ganti oli mesin bila sudah waktunya.",
            "Periksa rem, rantai, dan tekanan ban termasuk ban cadangan.",
            "Periksa lampu, klakson, dan aki.",
            "Bawa ke bengkel untuk pemeriksaan menyeluruh sebelum perjalanan jauh.",
            "Siapkan surat kendaraan dan perlengkapan darurat.",
        ],
    ),
    (
        &["menanam cabai", "tanam cabai"],
        "menanam cabai di pekarangan",
        &[
            "Siapkan bibit atau benih cabai yang sehat.",
            "Siapkan tanah gembur dicampur pupuk kompos di pot atau bedengan.",
            "Semai benih, lalu pindahkan bibit yang sudah berdaun ke tempat tanam yang kena sinar matahari cukup.",
            "Siram pagi dan sore secukupnya, jangan sampai tergenang.",
            "Beri pupuk berkala dan panen cabai yang sudah merah.",
        ],
    ),
    (
        &["ulang tahun"],
        "mengadakan acara ulang tahun sederhana",
        &[
            "Tentukan tanggal, tempat, dan daftar tamu yang diundang.",
            "Kirim undangan lebih awal supaya tamu bisa mengatur waktu.",
            "Siapkan anggaran untuk makanan, minuman, dan kue.",
            "Susun urutan acara sederhana: sambutan, tiup lilin, makan bersama.",
            "Siapkan musik dan dokumentasi secukupnya.",
        ],
    ),
    (
        &["bahasa inggris", "belajar bahasa"],
        "belajar bahasa dari nol",
        &[
            "Mulai dari kosakata atau vocabulary paling umum, 10 kata setiap hari secara rutin.",
            "Dengarkan percakapan sederhana tiap hari untuk melatih telinga.",
            "Latihan berbicara dengan kalimat pendek, jangan takut salah.",
            "Pelajari tata bahasa dasar sedikit demi sedikit sambil praktik.",
            "Ukur kemajuan tiap bulan dengan tes sederhana.",
        ],
    ),
    (
        &["merawat kucing", "kucing peliharaan"],
        "merawat kucing peliharaan",
        &[
            "Siapkan tempat makan, minum, dan kotak pasir yang bersih.",
            "Beri makan atau pakan kucing teratur dua kali sehari dan air bersih selalu tersedia.",
            "Jaga kebersihan kotak pasir atau litter-nya, bersihkan tiap hari.",
            "Ajak bermain dan sisir bulunya secara berkala.",
            "Bawa ke dokter hewan untuk vaksin dan pemeriksaan rutin.",
        ],
    ),
    (
        &["berkemah", "kemah"],
        "berkemah di gunung akhir pekan",
        &[
            "Pilih lokasi kemah dan periksa cuaca serta izinnya.",
            "Siapkan tenda, matras, dan kantong tidur yang cukup hangat.",
            "Bawa makanan, air, dan kompor portabel secukupnya.",
            "Bawa pakaian ganti, jas hujan, senter, dan obat pribadi.",
            "Dirikan tenda sebelum gelap dan jaga kebersihan lokasi.",
        ],
    ),
    (
        &[
            "membersihkan kamar",
            "membersihkan rumah",
            "beres-beres",
            "beres beres",
        ],
        "membersihkan kamar yang berantakan",
        &[
            "Pilah atau pisahkan barang: yang dipakai, disimpan, dan dibuang.",
            "Buang sampah dan barang rusak lebih dulu.",
            "Kembalikan barang ke tempatnya per kategori.",
            "Sapu dan pel lantai, lap permukaan yang berdebu.",
            "Rapikan tempat tidur dan meja sebagai sentuhan akhir.",
        ],
    ),
    (
        &["mudik"],
        "persiapan mudik lebaran",
        &[
            "Pesan tiket atau siapkan transportasi jauh-jauh hari.",
            "Periksa kendaraan bila mudik membawa kendaraan sendiri.",
            "Kemas pakaian dan oleh-oleh secukupnya, jangan berlebihan.",
            "Siapkan dokumen perjalanan dan uang tunai secukupnya.",
            "Titipkan rumah ke tetangga dan matikan peralatan listrik yang tidak perlu.",
        ],
    ),
    (
        &["jualan online", "jual online", "toko online"],
        "mulai jualan online",
        &[
            "Pilih produk yang jelas pembelinya dan mudah dikirim.",
            "Foto produk dengan cahaya terang dan latar bersih.",
            "Tentukan harga dengan menghitung modal, ongkos kirim, dan untung.",
            "Buka toko di marketplace dan tulis deskripsi produk yang jujur.",
            "Promosikan lewat media sosial dan layani pembeli dengan cepat.",
        ],
    ),
    (
        &["taman kecil", "membuat taman"],
        "membuat taman kecil di rumah",
        &[
            "Tentukan sudut rumah yang cukup terkena cahaya matahari.",
            "Pilih tanaman atau bibit yang mudah dirawat pemula.",
            "Siapkan pot, tanah, dan pupuk kompos.",
            "Tanam dan atur jaraknya supaya tidak berdesakan.",
            "Siram teratur pagi hari dan pangkas daun kering.",
        ],
    ),
    (
        &["gitar"],
        "belajar bermain gitar",
        &[
            "Kenali bagian gitar dan cara memegangnya yang benar.",
            "Latih kunci atau chord dasar: C, G, Am, F, dan Em.",
            "Latih perpindahan antar akor perlahan sampai lancar.",
            "Mainkan lagu sederhana dengan pola genjrengan dasar.",
            "Latihan rutin 15-30 menit tiap hari lebih baik daripada lama tapi jarang.",
        ],
    ),
    (
        &["maraton", "lari jauh"],
        "persiapan lari maraton pemula",
        &[
            "Buat jadwal lari atau latihan bertahap selama beberapa bulan.",
            "Mulai dari jarak pendek dan naikkan jarak mingguan paling banyak 10 persen.",
            "Sisipkan latihan kekuatan dan hari istirahat.",
            "Gunakan sepatu lari yang pas dan biasakan minum cukup.",
            "Uji coba lari jarak jauh beberapa minggu sebelum hari lomba.",
        ],
    ),
    (
        &["rendang"],
        "memasak rendang untuk keluarga",
        &[
            "Siapkan daging sapi dan bahan bumbu: santan, cabai, bawang, lengkuas, serai, dan daun jeruk.",
            "Haluskan bumbu lalu tumis sampai harum.",
            "Masukkan daging dan santan, aduk perlahan.",
            "Masak dengan api kecil beberapa jam sambil sesekali diaduk sampai santan mengering dan berminyak.",
            "Koreksi rasa garamnya, rendang siap disajikan.",
        ],
    ),
    (
        &["blog"],
        "membuat blog pribadi",
        &[
            "Tentukan topik atau niche blog yang Bos kuasai dan sukai.",
            "Pilih platform blog dan nama yang mudah diingat.",
            "Tulis beberapa artikel pertama yang bermanfaat.",
            "Atur jadwal terbit yang konsisten, misalnya seminggu sekali.",
            "Bagikan tulisan ke media sosial dan tanggapi komentar pembaca.",
        ],
    ),
    (
        &["podcast"],
        "memulai podcast mingguan",
        &[
            "Tentukan topik atau tema podcast dan siapa pendengarnya.",
            "Siapkan mikrofon atau alat rekam sederhana: HP dan ruangan yang sepi sudah cukup untuk perekaman pertama.",
            "Susun kerangka episode: pembuka, isi, dan penutup.",
            "Rekam, edit atau lakukan penyuntingan seperlunya, lalu unggah ke platform podcast.",
            "Terbit konsisten tiap minggu dan promosikan di media sosial.",
        ],
    ),
    (
        &["keuangan bulanan", "mengatur keuangan", "anggaran bulanan"],
        "mengatur keuangan bulanan",
        &[
            "Catat semua pemasukan bulanan.",
            "Catat pengeluaran tetap: sewa, cicilan, tagihan, dan transport.",
            "Buat anggaran dan tentukan batas pengeluaran harian untuk makan dan hiburan.",
            "Sisihkan tabungan dan dana darurat di awal bulan, bukan dari sisa.",
            "Evaluasi catatan tiap akhir bulan dan perbaiki kebocoran terbesar.",
        ],
    ),
    (
        &["renovasi dapur", "renovasi"],
        "renovasi dengan biaya terbatas",
        &[
            "Tentukan bagian yang paling perlu diperbaiki dan buat anggaran atau batas biayanya.",
            "Ukur ruangan dan buat sketsa sederhana.",
            "Bandingkan harga material atau bahan di beberapa toko, dan tanya ongkos tukang atau kontraktor bila memakai jasa mereka.",
            "Kerjakan bertahap mulai dari yang paling berdampak.",
            "Sisihkan dana cadangan sekitar 10 persen untuk biaya tak terduga.",
        ],
    ),
    (
        &["masuk kuliah", "persiapan kuliah"],
        "persiapan masuk kuliah",
        &[
            "Siapkan berkas atau dokumen: ijazah, KTP, kartu keluarga, dan foto.",
            "Daftar dan ikuti seleksi sesuai jadwal kampus tujuan.",
            "Siapkan biaya pendaftaran dan uang kuliah semester pertama.",
            "Cari tempat kos atau rute transport ke kampus.",
            "Siapkan perlengkapan belajar: laptop, tas, dan alat tulis.",
        ],
    ),
    (
        &["perkalian"],
        "menghafal perkalian untuk anak SD",
        &[
            "Buat tabel atau daftar perkalian 1 sampai 10 yang besar dan berwarna.",
            "Hafalkan per baris, mulai dari perkalian 2, 5, dan 10 yang mudah.",
            "Latihan hafalan dengan kartu tanya-jawab sebentar setiap hari secara rutin.",
            "Beri pujian atau hadiah kecil tiap baris yang hafal.",
            "Ulangi baris lama supaya tidak lupa.",
        ],
    ),
    (
        &["bekal sehat", "bekal"],
        "menyiapkan bekal sehat untuk seminggu",
        &[
            "Susun menu atau rencana bekal untuk lima hari kerja.",
            "Belanja bahan sekaligus di akhir pekan.",
            "Masak lauk yang awet dan simpan per porsi di kulkas.",
            "Siapkan sayur dan buah segar tiap pagi.",
            "Gunakan kotak bekal bersih dan tas pendingin bila perlu.",
        ],
    ),
    (
        &["fotografi", "belajar foto", "memotret", "fotografer"],
        "belajar fotografi dengan HP",
        &[
            "Pelajari cahaya atau pencahayaan: foto terbaik biasanya pagi dan sore hari.",
            "Latih komposisi sederhana: aturan sepertiga dan garis penuntun.",
            "Bersihkan lensa dan ketuk layar untuk fokus pada subjek.",
            "Ambil banyak foto dari sudut berbeda, lalu pilih yang terbaik.",
            "Latihan memotret tiap hari, lalu edit atau sunting hasilnya seperlunya, jangan berlebihan.",
        ],
    ),
    (
        &["perpanjangan sim", "perpanjang sim"],
        "mengurus perpanjangan SIM",
        &[
            "Siapkan KTP atau kartu identitas dan SIM lama.",
            "Siapkan surat keterangan sehat dari dokter.",
            "Datang ke Satpas atau layanan SIM keliling sebelum masa berlaku habis.",
            "Isi formulir, foto, dan bayar biaya perpanjangan.",
            "Ambil SIM baru dan periksa datanya.",
        ],
    ),
    (
        &["jadwal piket", "piket rumah"],
        "membuat jadwal piket rumah",
        &[
            "Buat daftar tugas rumah: menyapu, mengepel, mencuci piring, dan membuang sampah.",
            "Bagi tugas ke tiap penghuni rumah secara adil.",
            "Tentukan giliran hariannya dan tulis di kertas yang ditempel.",
            "Tukar jadwal bila ada yang berhalangan, catat perubahannya.",
            "Sepakati jadwalnya bersama, lalu evaluasi tiap minggu supaya semua setuju dan tidak ada yang keberatan.",
        ],
    ),
    (
        &["pidato"],
        "persiapan lomba pidato",
        &[
            "Tulis naskah atau teks pidato dengan pembuka yang menarik.",
            "Susun isi menjadi tiga poin utama yang mudah diingat.",
            "Latihan menyampaikan dengan suara jelas, intonasi tepat, gerak wajar, dan percaya diri.",
            "Rekam latihan dan perbaiki bagian yang tersendat.",
            "Siapkan pakaian rapi dan datang lebih awal pada hari lomba.",
        ],
    ),
    (
        &["menghemat listrik", "hemat listrik"],
        "menghemat listrik di rumah",
        &[
            "Matikan lampu dan peralatan yang tidak dipakai.",
            "Cabut pengisi daya dan peralatan siaga dari stopkontak.",
            "Ganti lampu lama dengan lampu LED hemat energi.",
            "Atur suhu AC secukupnya, jangan terlalu dingin.",
            "Periksa tagihan tiap bulan untuk melihat hasilnya.",
        ],
    ),
    (
        &["belajar memasak", "memasak untuk pemula"],
        "belajar memasak untuk pemula",
        &[
            "Mulai dari resep sederhana seperti telur dadar, nasi goreng, dan sayur bening.",
            "Siapkan bahan dan alat dapur pokok, lalu kenali bumbu dasar: bawang, cabai, garam, dan gula.",
            "Siapkan semua bahan sebelum mulai memasak.",
            "Ikuti resep persis dulu, baru berani mengubah takaran.",
            "Latihan praktik bertahap dan catat hasil tiap percobaan supaya makin enak.",
        ],
    ),
    (
        &["tas siaga", "siaga bencana"],
        "menyiapkan tas siaga bencana",
        &[
            "Siapkan salinan dokumen atau identitas penting dalam plastik kedap air.",
            "Masukkan air minum, makanan awet, dan obat pribadi.",
            "Masukkan senter, baterai cadangan, dan peluit.",
            "Masukkan pakaian ganti dan selimut tipis.",
            "Simpan tas di tempat yang mudah diambil saat darurat.",
        ],
    ),
    (
        &["pernikahan"],
        "mengatur pesta pernikahan sederhana",
        &[
            "Tentukan tanggal dan buat anggaran atau batas biaya total.",
            "Tentukan jumlah tamu sesuai anggaran.",
            "Pesan tempat, katering, dan dokumentasi lebih awal.",
            "Urus berkas pernikahan di KUA atau catatan sipil.",
            "Susun rundown acara dan tunjuk penanggung jawab tiap bagian.",
        ],
    ),
    (
        &["diet sehat", "diet", "makan sehat"],
        "diet sehat",
        &[
            "Tentukan target yang masuk akal, misalnya turun setengah kilo per minggu.",
            "Perbanyak sayur, buah, dan protein; kurangi gula dan gorengan.",
            "Atur porsi makan dan jangan melewatkan sarapan.",
            "Minum air putih cukup dan kurangi minuman manis.",
            "Timbang badan seminggu sekali dan catat kemajuannya.",
        ],
    ),
    (
        &["mencari kerja", "cari kerja", "melamar kerja"],
        "mencari kerja",
        &[
            "Tentukan posisi yang sesuai keahlian dan pengalaman Bos.",
            "Perbarui CV dan siapkan portofolio bila ada.",
            "Cari lowongan di situs kerja dan jaringan kenalan.",
            "Kirim lamaran yang disesuaikan untuk tiap perusahaan.",
            "Siapkan diri untuk wawancara dan pantau balasan tiap hari.",
        ],
    ),
    (
        &["acara", "rapat", "mengadakan acara"],
        "mengadakan acara atau rapat",
        &[
            "Tentukan tujuan acara dan siapa saja yang perlu hadir.",
            "Tentukan waktu dan tempat, lalu kirim undangan lebih awal.",
            "Susun agenda atau urutan acara yang jelas.",
            "Siapkan bahan, peralatan, dan konsumsi secukupnya.",
            "Catat keputusan dan tindak lanjut sesudah acara selesai.",
        ],
    ),
    (
        &["belajar musik", "alat musik", "piano", "biola"],
        "belajar musik",
        &[
            "Pilih alat musik dan siapkan alat yang layak untuk pemula; untuk piano, kenali tuts dan posisi duduk yang benar.",
            "Pelajari posisi dasar, membaca not, dan tangga nada pertamanya perlahan.",
            "Latihan lagu sederhana perlahan sampai lancar, satu tangan dulu baru dua tangan.",
            "Buat jadwal latihan rutin pendek tiap hari, misalnya 20 menit, lebih baik daripada lama tapi jarang.",
            "Rekam permainan Bos untuk mendengar kemajuan.",
        ],
    ),
    (
        &["berenang", "renang"],
        "belajar berenang untuk pemula",
        &[
            "Pilih kolam renang yang aman dan dangkal untuk pemula, dan jangan berlatih sendirian di air dalam.",
            "Siapkan kacamata renang, pakaian renang, dan handuk; pemanasan dulu sebelum masuk air.",
            "Latih pernapasan di tepi kolam: tarik napas di atas air, hembuskan perlahan di dalam air sampai terbiasa.",
            "Berlatih meluncur dan mengapung dengan bantuan pelatih, instruktur, atau teman yang bisa berenang.",
            "Tambah jarak dan gaya secara bertahap tiap sesi, catat kemajuan, dan berhenti bila lelah atau kedinginan.",
        ],
    ),
    (
        &["adopsi anjing", "merawat anjing", "anjing dari penampungan", "adopsi hewan", "merawat hewan peliharaan"],
        "mengadopsi dan merawat anjing dari penampungan",
        &[
            "Kunjungi penampungan atau shelter, tanyakan riwayat kesehatan dan sifat anjingnya, lalu cocokkan dengan waktu dan ruang di rumah.",
            "Siapkan rumah: tempat tidur, mangkuk makanan dan air, tali kekang, serta area aman tanpa kabel atau bahan berbahaya.",
            "Bawa ke dokter hewan untuk pemeriksaan, vaksin, obat cacing, dan jadwal steril bila disarankan.",
            "Beri makanan atau pakan anjing sesuai umur dan berat badan, air bersih selalu tersedia, dan jangan beri cokelat atau tulang ayam.",
            "Latih rutinitas buang air, jalan harian, dan perintah dasar dengan sabar; catat jadwal vaksin berikutnya.",
        ],
    ),
    (
        &["laundry", "usaha cuci", "cuci kiloan"],
        "membuka usaha laundry kiloan",
        &[
            "Hitung modal dan anggaran awal: sewa tempat, mesin cuci, pengering, setrika, deterjen, dan cadangan operasional.",
            "Pilih lokasi atau tempat yang dekat kos, perumahan, atau kampus dan mudah diakses pelanggan.",
            "Siapkan mesin cuci dan pengering yang kapasitasnya sesuai target kiloan, plus timbangan dan rak pakaian bersih.",
            "Tentukan harga per kilo, layanan kilat, dan cara mencatat pesanan supaya pakaian tidak tertukar.",
            "Promosikan ke warga sekitar, jaga ketepatan waktu dan kebersihan, lalu catat pemasukan dan biaya tiap hari.",
        ],
    ),
    (
        &["catur"],
        "persiapan lomba catur",
        &[
            "Buat jadwal latihan atau berlatih catur tiap hari, misalnya 30 menit taktik dan satu partai penuh.",
            "Pelajari pembukaan atau opening dasar untuk putih dan hitam, jangan hanya menghafal tanpa paham rencananya.",
            "Latih strategi dan taktik: pin, garpu, serangan ganda, dan akhir permainan dasar.",
            "Mainkan partai latihan dengan jam catur, catat langkahnya, lalu analisis kesalahan sesudahnya.",
            "Menjelang lomba, tidur cukup, bawa alat tulis, dan main tenang: periksa ancaman lawan sebelum melangkah.",
        ],
    ),
    (
        &["kompos", "sampah dapur", "sampah organik"],
        "membuat kompos dari sampah dapur",
        &[
            "Pisahkan sampah organik atau sisa makanan dan sisa dapur dari plastik, kaca, dan logam; potong kecil-kecil supaya cepat terurai.",
            "Siapkan wadah, ember, atau tong berlubang kecil untuk udara, letakkan di tempat teduh.",
            "Susun berlapis: bahan hijau (sisa dapur) dan bahan cokelat kering (daun kering, kertas, sekam) bergantian.",
            "Jaga lembap seperti spons basah, lalu aduk atau bolak-balik isinya tiap beberapa hari supaya tidak bau.",
            "Sesudah beberapa minggu kompos matang berwarna gelap dan berbau tanah; ayak lalu pakai untuk tanaman.",
        ],
    ),
    (
        &["sepeda"],
        "menyervis sepeda yang lama tidak dipakai",
        &[
            "Periksa ban: pompa sampai tekanan pas, cek retak, kempis, dan apakah ban dalam bocor.",
            "Bersihkan dan lumasi rantai, lalu periksa gigi dan perpindahan girnya.",
            "Periksa rem depan dan belakang: kampas rem, kabel, dan daya berhentinya sebelum dipakai jalan.",
            "Kencangkan baut roda, setang, dan sadel; periksa bunyi longgar pada pedal dan engkol.",
            "Uji jalan pelan di tempat aman, berhenti beberapa kali untuk memastikan rem dan ban benar-benar aman.",
        ],
    ),
    (
        &["hidroponik"],
        "menanam sayur hidroponik",
        &[
            "Pilih sayur daun yang cepat panen untuk pemula, misalnya selada, kangkung, atau pakcoy.",
            "Semai benih di rockwool atau media tanam lain sampai berdaun, lalu pindahkan ke netpot.",
            "Siapkan bak atau pipa hidroponik berisi air dan nutrisi AB mix sesuai takaran kemasan; ukur kepekatan bila punya alatnya.",
            "Letakkan di teras yang mendapat cahaya matahari atau sinar cukup, minimal beberapa jam sehari.",
            "Periksa air dan nutrisi tiap hari, ganti larutan berkala, dan panen sebelum daun terlalu tua.",
        ],
    ),
    (
        &["sampah plastik", "mengurangi plastik", "bebas plastik"],
        "mengurangi sampah plastik rumah tangga",
        &[
            "Catat dulu plastik yang paling sering dibuang seminggu ini supaya tahu sumber terbesarnya.",
            "Bawa tas belanja atau kantong kain sendiri setiap belanja, tolak kantong plastik sekali pakai.",
            "Pakai botol minum atau tumbler isi ulang dan kotak makan sendiri untuk jajan dan bekal.",
            "Pilah atau pisahkan sampah plastik yang masih terpakai untuk daur ulang, jangan dicampur sampah basah.",
            "Evaluasi tiap akhir minggu: hitung plastik yang berhasil dihindari dan perbaiki kebiasaan yang masih bocor.",
        ],
    ),
    (
        &["lomba lari", "lari 5", "lari 10", "mulai lari", "latihan lari", "persiapan lari", "belajar lari", "rencana lari"],
        "menyiapkan lomba lari pertama",
        &[
            "Buat jadwal latihan atau berlatih lari 3 kali seminggu, mulai dari jalan-lari bergantian sesuai kemampuan.",
            "Pakai sepatu lari yang pas dan sudah terbiasa dipakai, jangan sepatu baru pada hari lomba.",
            "Naikkan jarak mingguan perlahan, paling banyak sekitar 10 persen, dan sisipkan satu lari panjang di akhir pekan.",
            "Jaga istirahat, tidur, dan pemulihan: hari tanpa lari sama pentingnya dengan hari latihan.",
            "Seminggu sebelum lomba kurangi beban, makan dan minum cukup, lalu mulai lomba dengan pace santai.",
        ],
    ),
    (
        &["coding", "pemrograman", "belajar program", "belajar ngoding", "ngoding"],
        "belajar coding dari nol",
        &[
            "Pilih satu bahasa pemrograman dulu sesuai tujuan, misalnya Python untuk umum atau JavaScript untuk web.",
            "Pasang editor kode dan pelajari dasar: variabel, kondisi, perulangan, dan fungsi, sambil mengetik sendiri contohnya.",
            "Buat proyek kecil tiap minggu, misalnya kalkulator, daftar tugas, atau halaman web sederhana.",
            "Latihan membaca pesan error dan mencari solusinya; catat kesalahan yang sering berulang.",
            "Simpan kode di Git, minta umpan balik, dan naikkan kesulitan proyek secara bertahap.",
        ],
    ),
    (
        &["berkebun", "bercocok tanam", "menanam sayur", "kebun sayur"],
        "berkebun sayur untuk pemula",
        &[
            "Pilih sudut yang mendapat cahaya matahari cukup dan dekat sumber air untuk menyiram.",
            "Siapkan tanah gembur dicampur kompos di pot, polybag, atau bedengan; pastikan air tidak menggenang.",
            "Tanam bibit sayur yang mudah dulu, misalnya kangkung, bayam, cabai, atau tomat, beri jarak antar tanaman.",
            "Siram pagi atau sore secukupnya, cabut gulma, dan periksa daun dari hama tiap beberapa hari.",
            "Beri pupuk berkala secukupnya dan panen bertahap; catat tanaman mana yang paling cocok di tempat Bos.",
        ],
    ),
    (
        &["bisnis online", "usaha online", "berjualan online"],
        "memulai bisnis online",
        &[
            "Tentukan produk atau jasa yang jelas pembelinya dan hitung modal serta anggaran awalnya.",
            "Riset pesaing dan harga pasar, lalu tentukan keunggulan tawaran Bos.",
            "Siapkan kanal jualan: marketplace, media sosial, atau situs sederhana, dengan foto dan deskripsi yang jujur.",
            "Atur cara pembayaran, pengemasan, dan pengiriman sebelum menerima pesanan pertama.",
            "Promosikan secara konsisten, layani pembeli cepat, catat penjualan dan biaya, lalu evaluasi tiap bulan.",
        ],
    ),
    (
        &["belajar masak", "masak dari nol", "memasak dari nol"],
        "belajar memasak untuk pemula",
        &[
            "Mulai dari resep sederhana seperti telur dadar, nasi goreng, dan sayur bening.",
            "Siapkan bahan dan alat dapur pokok, lalu kenali bumbu dasar: bawang, cabai, garam, dan gula.",
            "Siapkan semua bahan sebelum mulai memasak supaya tidak panik di tengah.",
            "Ikuti resep persis dulu, baru berani mengubah takaran dan bumbu.",
            "Latihan praktik bertahap dan catat hasil tiap percobaan supaya makin enak.",
        ],
    ),
    (
        &["menggambar", "melukis", "belajar gambar"],
        "belajar menggambar untuk pemula",
        &[
            "Siapkan pensil, penghapus, dan buku sketsa; gambar tiap hari walau hanya 15 menit.",
            "Latih garis, bentuk dasar, dan bayangan terang-gelap dari benda di sekitar rumah.",
            "Tiru referensi untuk belajar proporsi, lalu gambar ulang tanpa melihat.",
            "Pelajari perspektif sederhana dan anatomi dasar bila menggambar orang.",
            "Simpan gambar lama dan bandingkan tiap bulan untuk melihat kemajuan.",
        ],
    ),
    (
        &["menulis novel", "menulis cerita", "menulis buku"],
        "menulis cerita atau buku",
        &[
            "Tentukan gagasan utama, tokoh, dan akhir cerita secara garis besar.",
            "Buat kerangka bab atau adegan supaya tidak berhenti di tengah.",
            "Tulis draf pertama dengan jadwal harian tetap, misalnya 300 kata, tanpa mengedit dulu.",
            "Selesaikan draf, istirahat beberapa hari, lalu sunting struktur dan bahasa.",
            "Minta pembaca pertama memberi masukan, perbaiki, lalu putuskan jalur terbitnya.",
        ],
    ),
    (
        &["yoga", "meditasi"],
        "memulai yoga atau meditasi",
        &[
            "Siapkan matras atau alas yang tidak licin dan pakaian yang longgar.",
            "Mulai dari gerakan dan napas dasar 10-15 menit, jangan memaksakan lentur.",
            "Ikuti panduan pemula yang jelas dan berhenti bila ada nyeri tajam.",
            "Buat jadwal rutin pagi atau malam supaya jadi kebiasaan.",
            "Catat rasa badan dan tidur tiap minggu untuk melihat manfaatnya.",
        ],
    ),
    (
        &["menyetir", "mengemudi", "mobil manual"],
        "belajar menyetir mobil manual",
        &[
            "Pahami dulu pedal kopling, rem, gas, tuas persneling, dan rem tangan sebelum mesin dinyalakan.",
            "Latihan di lapangan kosong bersama pendamping berpengalaman: mulai jalan, berhenti, dan pindah gigi 1-2 tanpa panik.",
            "Latih titik gigit kopling di tanjakan landai dengan rem tangan supaya mobil tidak mundur.",
            "Baru masuk jalan sepi: jaga jarak, pakai sein, periksa spion, dan patuhi rambu serta batas kecepatan.",
            "Urus SIM A lewat ujian resmi, dan jangan menyetir sendiri di jalan umum sebelum lulus dan benar-benar siap.",
        ],
    ),
    (
        &["anggrek"],
        "merawat tanaman anggrek di rumah",
        &[
            "Letakkan anggrek di tempat terang tidak kena matahari langsung, misalnya dekat jendela bernaungan.",
            "Siram secukupnya saat media tanam mulai kering, jangan sampai akar tergenang air.",
            "Pakai media berpori seperti kulit kayu atau arang supaya akar bernapas dan tidak busuk.",
            "Beri pupuk anggrek encer berkala sesuai kemasan, jangan berlebihan.",
            "Pangkas tangkai bunga yang sudah kering dan periksa daun dari hama tiap minggu.",
        ],
    ),
    (
        &["bazar"],
        "mengadakan bazar lingkungan di RT",
        &[
            "Minta izin pengurus RT dan tentukan tanggal, tempat, serta tema bazar.",
            "Bentuk panitia kecil: ketua, bendahara, perlengkapan, dan keamanan.",
            "Buka pendaftaran lapak warga, tetapkan biaya lapak dan aturan kebersihan.",
            "Umumkan lewat grup warga dan spanduk, siapkan meja, tenda, listrik, dan tempat sampah.",
            "Sesudah acara, bersihkan lokasi, hitung keuangan terbuka, dan evaluasi bersama panitia.",
        ],
    ),
    (
        &["ukulele"],
        "belajar ukulele dari nol",
        &[
            "Siapkan ukulele yang nyaman dan stem senarnya dengan tuner tiap mau latihan.",
            "Pelajari posisi memegang dan pola genjrengan dasar pelan-pelan.",
            "Hafalkan akor dasar C, Am, F, dan G, latih pindah akor tanpa berhenti.",
            "Mainkan lagu sederhana tiga akor dengan tempo lambat, naikkan kecepatan bertahap.",
            "Latihan 15 menit tiap hari dan rekam permainan untuk mendengar kemajuan.",
        ],
    ),
    (
        &["lomba memasak"],
        "persiapan lomba memasak tingkat kelurahan",
        &[
            "Baca aturan lomba: tema masakan, waktu, bahan yang boleh dibawa, dan kriteria penilaian.",
            "Pilih menu andalan yang sudah dikuasai, jangan coba resep baru di hari lomba.",
            "Latihan memasak menu itu dengan timer sampai rapi dan tepat waktu.",
            "Siapkan bahan, bumbu, dan alat dalam daftar periksa, bawa cadangan seperlunya.",
            "Di hari lomba jaga kebersihan, cicipi sebelum disajikan, dan sajikan menarik tepat waktu.",
        ],
    ),
    (
        &["perpustakaan mini"],
        "membuat perpustakaan mini di balai RT",
        &[
            "Minta izin pengurus RT dan tentukan sudut balai yang kering dan mudah dijangkau.",
            "Kumpulkan buku donasi warga, pilah yang layak baca untuk anak dan dewasa.",
            "Siapkan rak sederhana, beri label kategori, dan buat daftar inventaris buku.",
            "Buat aturan pinjam sederhana: catat nama, tanggal pinjam, dan batas kembali.",
            "Jadwalkan piket warga dan adakan jam baca anak tiap akhir pekan.",
        ],
    ),
    (
        &["menjahit kemeja", "menjahit"],
        "belajar menjahit kemeja sendiri",
        &[
            "Siapkan mesin jahit, kain katun, benang, jarum, gunting kain, dan meteran.",
            "Ukur badan: lingkar dada, panjang kemeja, lebar bahu, dan panjang lengan.",
            "Buat pola di kertas koran, lalu potong kain mengikuti pola plus kampuh jahitan.",
            "Jahit bertahap: bahu, lengan, sisi badan, kerah, lalu kancing dan lubang kancing.",
            "Coba pakai, perbaiki yang sempit atau longgar, setrika, dan catat ukuran untuk kemeja berikutnya.",
        ],
    ),
    (
        &["akuarium"],
        "merawat akuarium ikan hias pemula",
        &[
            "Siapkan akuarium, filter, lampu, dan air yang sudah diendapkan atau diberi penjernih klorin.",
            "Jalankan filter beberapa hari sebelum ikan masuk supaya air stabil.",
            "Masukkan ikan sedikit dulu, jangan langsung penuh, dan sesuaikan suhu airnya.",
            "Beri pakan secukupnya sekali-dua kali sehari, jangan sampai sisa pakan membusuk.",
            "Ganti sebagian air tiap minggu dan periksa filter serta kesehatan ikan.",
        ],
    ),
    (
        &["perjalanan kereta", "kereta jarak jauh"],
        "perjalanan kereta jarak jauh yang hemat",
        &[
            "Pesan tiket jauh hari lewat aplikasi resmi dan bandingkan kelas ekonomi antarjadwal.",
            "Pilih jam berangkat yang tidak memaksa menginap tambahan di kota tujuan.",
            "Bawa bekal dan botol minum sendiri supaya tidak jajan mahal di kereta.",
            "Siapkan KTP, kode booking, power bank, dan pakaian hangat untuk AC kereta.",
            "Datang ke stasiun lebih awal, periksa peron, dan simpan barang berharga di badan.",
        ],
    ),
    (
        &["kaligrafi"],
        "belajar kaligrafi bagi pemula",
        &[
            "Siapkan pena kaligrafi atau brush pen, tinta, dan kertas yang tidak mudah tembus.",
            "Latih garis dasar: tebal saat turun, tipis saat naik, dengan tekanan tangan terkendali.",
            "Pelajari bentuk huruf satu gaya dulu, misalnya huruf latin dasar, huruf demi huruf.",
            "Tiru contoh kata pendek, lalu tulis kalimat sederhana dengan jarak huruf rata.",
            "Latihan tiap hari 15 menit dan simpan hasil lama untuk melihat kemajuan.",
        ],
    ),
];

fn jawab_rencana(teks: &str) -> Option<String> {
    let lower = rendah(teks);
    let minta_rencana = lower.contains("rencana")
        || lower.contains("langkah-langkah")
        || lower.contains("langkah langkah")
        || lower.contains("urutan langkah")
        || lower.contains("langkahnya apa saja")
        || lower.contains("susun langkah")
        || lower.contains("buat langkah");
    if !minta_rencana {
        return None;
    }
    for (pemicu, judul, langkah) in RENCANA {
        if pemicu.iter().any(|p| lower.contains(p)) {
            let isi: Vec<String> = langkah
                .iter()
                .enumerate()
                .map(|(i, s)| format!("{}. {s}", i + 1))
                .collect();
            return Some(format!(
                "Siap, Bos. Rencana {judul}, langkahnya:\n{}",
                isi.join("\n")
            ));
        }
    }
    // Rencana generik: sebut topiknya dan beri langkah masuk
    // akal yang bisa dipakai untuk topik apa pun.
    let mut topik = String::new();
    for penanda in ["rencana ", "langkah-langkah ", "langkah langkah ", "untuk "] {
        if let Some(pos) = lower.find(penanda) {
            topik = lower[pos + penanda.len()..].to_string();
            break;
        }
    }
    // Buang pengisi di depan topik dan keterangan tujuan di
    // ekornya: "rencana langkah demi langkah untuk X" -> X,
    // "rencana belajar sulap untuk pemula" -> belajar sulap.
    loop {
        let sebelum = topik.clone();
        for awalan in [
            "langkah demi langkah untuk ",
            "langkah-langkah untuk ",
            "langkah langkah untuk ",
            "langkah demi langkah ",
            "yang masuk akal untuk ",
            "untuk ",
        ] {
            if let Some(sisa) = topik.strip_prefix(awalan) {
                topik = sisa.to_string();
            }
        }
        if topik == sebelum {
            break;
        }
    }
    if let Some(pos) = topik.find(" untuk ") {
        if pos > 0 {
            topik.truncate(pos);
        }
    }
    for ekor in [
        ", langkahnya apa saja",
        " langkahnya apa saja",
        ". jelaskan berurutan",
        " jelaskan berurutan",
        " langkah demi langkah",
    ] {
        if let Some(pos) = topik.find(ekor) {
            topik.truncate(pos);
        }
    }
    let topik = topik
        .trim()
        .trim_end_matches(['?', '.', '!'])
        .trim()
        .trim_start_matches("membuat ")
        .trim_start_matches("memulai ")
        .trim()
        .to_string();
    let topik = if topik.is_empty() || topik.split_whitespace().count() > 8 {
        "itu".to_string()
    } else {
        topik
    };
    Some(format!(
        "Siap, Bos. Rencana {topik}, langkahnya:\n\
         1. Tentukan tujuan akhir {topik} yang terukur dan batas waktunya, misalnya hasil apa yang mau dicapai dalam sebulan.\n\
         2. Riset dulu {topik} dari sumber terpercaya atau orang berpengalaman: catat istilah penting, urutan tahap, dan kesalahan pemula yang harus dihindari.\n\
         3. Siapkan alat dan bahan yang benar-benar dibutuhkan untuk {topik}, mulai dari yang paling pokok, dan buat anggaran sederhana supaya tidak boros.\n\
         4. Buat jadwal sesi {topik} yang realistis, misalnya 3 kali seminggu, lalu kerjakan tahap terkecil dan termudah hari ini juga.\n\
         5. Catat hasil tiap sesi, evaluasi mingguan apa yang berhasil dan yang macet, perbaiki caranya, lalu naikkan kesulitan {topik} bertahap sampai tujuan tercapai."
    ))
}

/// Pertanyaan kalender libur ("tanggal merah Januari 2027
/// kapan saja", "hari libur nasional bulan ini apa saja").
/// Ini pertanyaan aman: wajib dijawab langsung dari kalender
/// lokal bila tahu, atau jujur belum tahu bila tidak — tidak
/// pernah diubah jadi rencana langkah eksekusi. Tanggal
/// tetap yang pasti disebut; hari libur yang tanggalnya
/// bergeser (keagamaan) atau belum resmi tidak dikarang.
fn jawab_kalender_libur(teks: &str) -> Option<String> {
    let lower = rendah(teks);
    let tokens = kata_kata(teks);
    // Permintaan rencana liburan bukan pertanyaan kalender,
    // dan bingkai isi catat/ketik adalah isi, bukan tanya.
    if lower.contains("rencana") || lower.contains("langkah") {
        return None;
    }
    if matches!(
        tokens.first().map(String::as_str),
        Some("catat" | "catatkan" | "ketik" | "ketikkan" | "memo")
    ) {
        return None;
    }
    let bulan_disebut = [
        "januari",
        "februari",
        "maret",
        "april",
        "mei",
        "juni",
        "juli",
        "agustus",
        "september",
        "oktober",
        "november",
        "desember",
    ]
    .iter()
    .find(|b| tokens.iter().any(|t| t == *b))
    .copied();
    let tahun_disebut = tokens
        .iter()
        .find(|t| t.len() == 4 && t.chars().all(|c| c.is_ascii_digit()))
        .cloned();
    let frasa_libur = lower.contains("tanggal merah")
        || lower.contains("libur nasional")
        || lower.contains("cuti bersama")
        || (lower.contains("hari libur") && (bulan_disebut.is_some() || tahun_disebut.is_some()));
    if !frasa_libur {
        return None;
    }
    // Daftar tanggal merah satu bulan/tahun hanya sebagian
    // yang pasti di kalender lokal; menjawab sebagian saja
    // memblokir Otak AI yang bisa melengkapinya, jadi
    // pertanyaan daftar naik (None). Yang dijawab lokal
    // hanya tanggal tetap yang disebut persis di pertanyaan.
    let _ = (bulan_disebut, &tahun_disebut);
    for (tanggal, nama) in [
        ("1 januari", "Tahun Baru"),
        ("1 mei", "Hari Buruh Internasional"),
        ("1 juni", "Hari Lahir Pancasila"),
        ("17 agustus", "Hari Kemerdekaan Indonesia"),
        ("25 desember", "Hari Raya Natal"),
    ] {
        if lower.contains(tanggal) && !lower.contains("kapan saja") && !lower.contains("apa saja") {
            let tampil = format!("{}{}", tanggal[..1].to_ascii_uppercase(), &tanggal[1..]);
            // Kapitalisasi bulan pada tampil.
            let tampil = tampil
                .split_whitespace()
                .enumerate()
                .map(|(i, k)| {
                    if i == 0 {
                        k.to_string()
                    } else {
                        format!("{}{}", k[..1].to_ascii_uppercase(), &k[1..])
                    }
                })
                .collect::<Vec<_>>()
                .join(" ");
            return Some(format!("{tampil} adalah tanggal merah {nama}, Bos."));
        }
    }
    None
}

/// Pintu masuk kelas bahasa + pengetahuan + perencanaan +
/// simulasi. Dipanggil otak lokal sebelum pola perintah, dengan
/// pemicu yang ketat supaya perintah nyata tidak tertelan.
pub fn jawab_bahasa_rencana(teks: &str) -> Option<String> {
    // Akar adalah hitungan: serahkan ke jawab_hitung, yang
    // menolak akar negatif genap dan menghitung langkah
    // sesudahnya; pintasan di sini membuang tanda minus dan
    // langkah lanjutan.
    // Intent negara sebelum kata kunci tunggal bahasa/fakta:
    // "mata uang Jepang apa" tidak boleh tertukar ibu kota,
    // dan sebaliknya.
    if let Some(j) = jawab_simulasi(teks)
        // Premis simulasi/ingatan hipotetis menang atas
        // pengetahuan sungguhan: ibu kota fiktif yang Bos
        // sebut di premis tidak diganti data negara nyata.
        // Pola spesifiknya ketat; yang tidak cocok lanjut
        // ke jalur biasa di bawah.
        .or_else(|| jawab_simulasi_memori(teks))
        // Pertanyaan kalender libur aman dijawab langsung
        // sebelum jalur mana pun bisa menjadikannya rencana.
        .or_else(|| jawab_kalender_libur(teks))
    {
        return Some(j);
    }
    // Kualifikasi spesifik tak tercakup naik ke guru,
    // bukan dijawab entri tetangga di jalur mana pun.
    if ada_kualifikasi_tak_terjawab(teks) {
        return None;
    }
    jawab_ibu_kota_provinsi(teks)
        .or_else(|| jawab_intent_negara(teks))
        .or_else(|| jawab_bahasa(teks))
        .or_else(|| jawab_negara_dan_fakta(teks))
        .or_else(|| jawab_prosedur(teks))
        .or_else(|| jawab_rencana(teks))
        // Bingkai simulasi yang belum terjawab jalur mana
        // pun dijawab jujur sebagai simulasi, bukan
        // diteruskan sebagai perintah/ingatan sungguhan.
        .or_else(|| jawab_simulasi_jujur(teks))
}
