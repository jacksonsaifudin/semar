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
    e(&["kabar", "semar"], "Kabar saya baik, Bos, otak lokal siap bekerja. Bos bagaimana?"),
    e(&["semar", "apa"], "Saya SEMAR, asisten kontrol laptop Bos. Otak saya lokal di laptop ini; perintah Bos saya pahami dan jalankan sendiri, tanpa perlu internet."),
    e(&["siapa", "semar"], "Saya SEMAR, asisten kontrol laptop Bos. Otak saya lokal di laptop ini; perintah Bos saya pahami dan jalankan sendiri, tanpa perlu internet."),
    e(&["semar", "bisa", "apa"], "Saya bisa membuka dan menutup aplikasi, mengatur volume dan kecerahan, mencari berkas, mencatat, mengingatkan, menghitung, menjawab pertanyaan, dan menjalankan perintah berurutan, Bos. Sebutkan saja maunya."),
    e(&["cara", "pakai", "semar"], "Sebutkan perintah dengan bahasa biasa, Bos, misalnya 'buka chrome', 'kecilkan suara', atau 'ingatkan saya 10 menit lagi'. Bisa diketik di panel atau diucapkan."),
    e(&["semar", "internet"], "Tidak perlu, Bos. Otak saya lokal; internet hanya untuk upgrade kepintaran opsional bila Bos memasangnya."),
    e(&["upgrade", "kepintaran"], "Upgrade kepintaran itu opsional, Bos: kunci penyedia AI yang Bos tempel sekali di panel. Tanpa itu pun saya tetap bekerja dengan otak lokal; dengan itu, hal yang belum saya bisa akan diajarkan ke saya."),
    e(&["berhenti", "darurat"], "Tombol Berhenti Darurat menghentikan aksi baru sampai Bos menekan reset, Bos. Ucapkan 'berhenti' untuk berhenti seketika."),
    e(&["mode", "privasi"], "Mode privasi menutup pengiriman apa pun keluar laptop, Bos. Perintah lokal tetap jalan. Ucapkan 'mode privasi nyala' atau 'mode privasi mati'."),
    e(&["alias", "semar"], "Alias adalah nama panggilan perintah buatan Bos, misalnya 'kerjaan' untuk membuka aplikasi kerja. Buat dengan 'buat alias kerjaan adalah buka chrome', Bos."),
    e(&["ingat", "semar", "memori"], "Saya mengingat fakta yang Bos titipkan, misalnya 'ingat folder proyek adalah dokumen'. Tanya lagi dengan 'folder proyekku', Bos."),
    // Laptop / Windows umum
    e(&["screenshot", "cara"], "Ucapkan 'tangkap layar' atau 'screenshot', Bos, nanti saya ambilkan gambar layarnya."),
    e(&["apa", "screenshot"], "Screenshot adalah gambar tangkapan layar, Bos. Ucapkan 'tangkap layar' untuk mengambilnya."),
    e(&["kunci", "layar", "cara"], "Ucapkan 'kunci layar', Bos, atau tekan Windows+L di keyboard."),
    e(&["volume", "tidak", "bunyi"], "Coba ucapkan 'nyalakan suara' lalu 'naikkan volume', Bos. Bila masih diam, periksa perangkat keluaran suara di pengaturan."),
    e(&["wifi", "putus"], "Coba matikan lalu nyalakan Wi-Fi di pengaturan, Bos, atau dekatkan laptop ke router. Saya bisa bukakan pengaturannya: ucapkan 'buka pengaturan'."),
    e(&["laptop", "lambat"], "Penyebab umum laptop lambat: aplikasi latar terlalu banyak, penyimpanan penuh, atau pembaruan berjalan, Bos. Ucapkan 'daftar jendela' untuk melihat yang terbuka."),
    e(&["baterai", "awet"], "Supaya baterai awet: turunkan kecerahan, tutup aplikasi berat yang tidak dipakai, dan aktifkan mode hemat baterai, Bos."),
    e(&["folder", "unduhan"], "Folder unduhan adalah tempat berkas hasil unduhan browser tersimpan, Bos. Ucapkan 'buka folder unduhan' untuk melihatnya."),
    e(&["tab", "browser"], "Tab adalah halaman-halaman terbuka di dalam satu jendela browser, Bos. Ucapkan 'pindah tab berikutnya' atau 'tutup tab'."),
    e(&["salin", "tempel"], "Salin itu Ctrl+C dan tempel itu Ctrl+V, Bos. Saya juga bisa menyalin judul atau alamat tab yang sedang terbuka."),
    e(&["kata", "sandi", "kuat"], "Kata sandi kuat itu panjang, campuran huruf angka simbol, dan berbeda tiap akun, Bos. Jangan pakai tanggal lahir."),
    e(&["virus", "komputer"], "Tanda komputer kena virus: tiba-tiba lambat, muncul iklan aneh, atau program tak dikenal jalan sendiri, Bos. Jalankan pemindaian antivirus bawaan Windows."),
    e(&["backup", "cadangan"], "Cadangan adalah salinan berkas penting di tempat lain, Bos, supaya tidak hilang bila laptop rusak. Simpan di drive eksternal atau penyimpanan awan."),
    // Indonesia / umum stabil
    e(&["ibukota", "indonesia"], "Ibukota Indonesia adalah Jakarta, Bos."),
    e(&["presiden", "pertama", "indonesia"], "Presiden pertama Indonesia adalah Ir. Soekarno, Bos."),
    e(&["proklamasi", "kemerdekaan"], "Proklamasi kemerdekaan Indonesia dibacakan 17 Agustus 1945, Bos."),
    e(&["pulau", "terbesar", "indonesia"], "Pulau terbesar di Indonesia adalah Kalimantan, Bos."),
    e(&["gunung", "tertinggi", "indonesia"], "Gunung tertinggi di Indonesia adalah Puncak Jaya di Papua, Bos."),
    e(&["mata", "uang", "indonesia"], "Mata uang Indonesia adalah rupiah, Bos."),
    e(&["bahasa", "resmi", "indonesia"], "Bahasa resmi Indonesia adalah bahasa Indonesia, Bos."),
    e(&["hari", "kemerdekaan"], "Hari kemerdekaan Indonesia diperingati tiap 17 Agustus, Bos."),
    e(&["planet", "terdekat", "matahari"], "Planet terdekat dari Matahari adalah Merkurius, Bos."),
    e(&["planet", "terbesar"], "Planet terbesar di tata surya adalah Jupiter, Bos."),
    e(&["air", "mendidih", "suhu"], "Air mendidih pada 100 derajat Celsius di permukaan laut, Bos."),
    e(&["kecepatan", "cahaya"], "Kecepatan cahaya sekitar 300.000 kilometer per detik, Bos."),
    e(&["pi", "lingkaran"], "Nilai pi sekitar 3,14159, Bos."),
    e(&["satu", "tahun", "hari"], "Satu tahun ada 365 hari, dan 366 hari pada tahun kabisat, Bos."),
    e(&["satu", "jam", "menit"], "Satu jam ada 60 menit, Bos."),
    e(&["satu", "menit", "detik"], "Satu menit ada 60 detik, Bos."),
    e(&["warna", "primer"], "Warna primer cahaya adalah merah, hijau, dan biru, Bos."),
    e(&["hewan", "terbesar", "dunia"], "Hewan terbesar di dunia adalah paus biru, Bos."),
    e(&["benua", "terbesar"], "Benua terbesar di dunia adalah Asia, Bos."),
    e(&["samudra", "terluas"], "Samudra terluas adalah Samudra Pasifik, Bos."),
    e(&["sungai", "terpanjang", "dunia"], "Sungai terpanjang di dunia umumnya disebut Nil, Bos."),
    // Indonesia dasar + sains + sejarah stabil
    e(&["jumlah", "provinsi", "indonesia"], "Indonesia punya 38 provinsi, Bos."),
    e(&["provinsi", "indonesia", "berapa"], "Indonesia punya 38 provinsi, Bos."),
    e(&["presiden", "indonesia", "sekarang"], "Presiden Indonesia saat ini Prabowo Subianto, Bos, sejak 20 Oktober 2024."),
    e(&["wakil", "presiden", "indonesia"], "Wakil Presiden Indonesia saat ini Gibran Rakabuming Raka, Bos."),
    e(&["ibukota", "jawa", "tengah"], "Ibukota Jawa Tengah adalah Semarang, Bos."),
    e(&["ibukota", "jawa", "barat"], "Ibukota Jawa Barat adalah Bandung, Bos."),
    e(&["ibukota", "jawa", "timur"], "Ibukota Jawa Timur adalah Surabaya, Bos."),
    e(&["ibukota", "bali"], "Ibukota Bali adalah Denpasar, Bos."),
    e(&["suku", "terbesar", "indonesia"], "Suku terbesar di Indonesia adalah suku Jawa, Bos."),
    e(&["agama", "terbesar", "indonesia"], "Agama dengan pemeluk terbanyak di Indonesia adalah Islam, Bos."),
    e(&["penemu", "relativitas"], "Teori relativitas umum dikemukakan Albert Einstein, Bos, pada 1915."),
    e(&["penemu", "lampu", "pijar"], "Lampu pijar praktis dikembangkan Thomas Alva Edison, Bos."),
    e(&["penemu", "telepon"], "Telepon dipatenkan Alexander Graham Bell, Bos."),
    e(&["penemu", "gravitasi"], "Hukum gravitasi dirumuskan Isaac Newton, Bos."),
    e(&["planet", "merah"], "Planet merah adalah Mars, Bos."),
    e(&["planet", "cincin"], "Planet bercincin paling terkenal adalah Saturnus, Bos."),
    e(&["bintang", "terdekat", "bumi"], "Bintang terdekat dari Bumi adalah Matahari, Bos."),
    e(&["bulan", "mengelilingi", "bumi"], "Bulan mengelilingi Bumi sekitar 27,3 hari sekali, Bos."),
    e(&["bumi", "mengelilingi", "matahari"], "Bumi mengelilingi Matahari sekitar 365,25 hari sekali, Bos."),
    e(&["rumus", "air", "kimia"], "Rumus kimia air adalah H2O, Bos."),
    e(&["gas", "pernapasan"], "Gas yang kita hirup untuk bernapas adalah oksigen, Bos."),
    e(&["tumbuhan", "fotosintesis"], "Fotosintesis adalah cara tumbuhan membuat makanan dari cahaya matahari, air, dan karbon dioksida, Bos."),
    e(&["perang", "dunia", "kedua", "berakhir"], "Perang Dunia II berakhir pada 1945, Bos."),
    e(&["manusia", "pertama", "bulan"], "Manusia pertama yang menginjak Bulan adalah Neil Armstrong, Bos, pada 1969."),
    e(&["benua", "terkecil"], "Benua terkecil adalah Australia, Bos."),
    e(&["negara", "terbesar", "dunia"], "Negara terbesar di dunia adalah Rusia, Bos."),
    e(&["negara", "terpadat", "penduduk"], "Negara berpenduduk terbanyak saat ini India, Bos."),
    e(&["bahasa", "terbanyak", "penutur"], "Bahasa dengan penutur asli terbanyak adalah Mandarin, Bos."),
    // Panduan laptop umum
    e(&["cara", "matikan", "laptop"], "Cara mematikan laptop yang benar: simpan dulu pekerjaan Bos, tutup aplikasi, lalu ucapkan 'matikan laptop' ke saya atau pakai menu Start lalu Shut down. Jangan cabut baterai/adaptor saat laptop menyala, Bos."),
    e(&["matikan", "laptop", "benar"], "Cara mematikan laptop yang benar: simpan dulu pekerjaan Bos, tutup aplikasi, lalu ucapkan 'matikan laptop' ke saya atau pakai menu Start lalu Shut down, Bos."),
    e(&["wifi", "nyambung"], "Kalau Wi-Fi tidak nyambung: matikan lalu nyalakan Wi-Fi di pengaturan, lupakan jaringan lalu sambungkan ulang, dekatkan laptop ke router, dan restart router bila perlu, Bos. Ucapkan 'buka pengaturan' nanti saya bukakan."),
    e(&["wifi", "tidak", "terhubung"], "Kalau Wi-Fi tidak terhubung: matikan lalu nyalakan Wi-Fi di pengaturan, lupakan jaringan lalu sambungkan ulang, dan dekatkan laptop ke router, Bos."),
    e(&["internet", "tidak", "nyambung"], "Kalau internet tidak nyambung: periksa Wi-Fi tersambung ke jaringan yang benar, restart router, lalu coba lagi, Bos."),
    e(&["laptop", "panas"], "Laptop panas biasanya karena ventilasi tertutup debu atau aplikasi berat berjalan, Bos. Pakai di permukaan keras yang rata, tutup aplikasi berat, dan bersihkan kipas bila perlu."),
    e(&["layar", "hitam", "laptop"], "Layar hitam tapi laptop menyala: coba naikkan kecerahan, tekan tombol daya sekali sebentar, atau sambungkan ke monitor lain untuk memastikan, Bos."),
    e(&["baterai", "cepat", "habis"], "Baterai cepat habis biasanya karena kecerahan tinggi dan aplikasi latar banyak, Bos. Turunkan kecerahan dan tutup aplikasi yang tidak dipakai."),
    e(&["penyimpanan", "penuh"], "Penyimpanan penuh: hapus berkas unduhan lama, kosongkan tempat sampah, dan pindahkan berkas besar ke drive eksternal, Bos. Ucapkan 'buka folder unduhan' untuk mulai."),
    e(&["aplikasi", "macet", "hang"], "Aplikasi macet: tunggu sebentar, lalu tutup paksa lewat Pengelola Tugas (Ctrl+Shift+Esc), Bos. Saya juga bisa menutup aplikasinya bila Bos sebutkan namanya."),
    // Kesehatan & keseharian (umum, bukan nasihat medis pribadi)
    e(&["minum", "air", "sehari"], "Umumnya orang dewasa dianjurkan minum sekitar 2 liter air sehari, Bos, menyesuaikan aktivitas dan cuaca."),
    e(&["tidur", "cukup", "jam"], "Orang dewasa umumnya butuh tidur 7 sampai 9 jam semalam, Bos."),
    e(&["mata", "lelah", "layar"], "Istirahatkan mata tiap 20 menit dengan melihat jauh sekitar 20 detik, Bos, dan atur kecerahan layar senyaman mungkin."),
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

/// Jawab pertanyaan dari basis pengetahuan lokal. Hanya bila
/// entri terbaik kuat (semua kata kunci hadir atau hampir) dan
/// unggul jelas dari peringkat kedua.
pub fn jawab(pertanyaan: &str) -> Option<String> {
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
    let mut peringkat: Vec<(f64, &Entri)> = PENGETAHUAN
        .iter()
        .map(|entri| (skor(&tokens, entri), entri))
        .filter(|(s, _)| *s > 0.0)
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
            )
        })
}
