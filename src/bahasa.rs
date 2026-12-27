//! Bahasa Indonesia bebas untuk otak lokal SEMAR.
//!
//! Lapisan ini mengubah kalimat santai Bos ("tolong bukain
//! chrome-nya dong", "kecilin suaranya dikit", "cariin berkas
//! laporan") menjadi token kanonik yang bisa dicocokkan pola
//! niat: normalisasi, stemming ringan imbuhan Indonesia,
//! sinonim kata kerja, kata henti, angka kata, dan ekstraksi
//! slot (aplikasi, persen, durasi, teks kutip, URL).
//!
//! Seluruhnya deterministik dan lokal. Stemming sengaja ringan:
//! tujuannya menyamakan varian kata perintah, bukan analisis
//! morfologi lengkap; kata yang tidak dikenal dibiarkan utuh
//! supaya slot (nama berkas/aplikasi) tidak rusak.

use std::collections::BTreeSet;

/// Kata sopan/partikel yang tidak mengubah maksud perintah.
pub const KATA_SOPAN: &[&str] = &[
    "tolong", "dong", "ya", "yah", "deh", "nih", "sih", "plis", "please", "mohon", "coba", "bos",
    "kak", "bang", "gan", "woi", "hei", "halo", "hai", "oke", "ok", "siap", "nah", "tuh", "kan",
    "kok", "lah", "pun", "juga", "aja", "saja", "dulu", "sekarang", "nanti", "entar", "bentar",
    "sebentar",
];

/// Kata henti umum yang tidak membedakan niat.
pub const KATA_HENTI: &[&str] = &[
    "yang", "di", "ke", "dari", "untuk", "buat", "pada", "dengan", "dan", "atau", "ini", "itu",
    "ada", "adalah", "akan", "sudah", "belum", "aku", "saya", "kamu", "dia", "kita", "kami", "nya",
    "the", "a", "an", "to", "of", "in", "on", "for", "me", "my", "please",
];

/// Sinonim kata kerja/frasa perintah -> bentuk kanonik katalog.
/// Kunci sudah dalam bentuk dasar sesudah stemming ringan.
pub const SINONIM: &[(&str, &str)] = &[
    ("bukain", "buka"),
    ("bukakan", "buka"),
    ("bukaan", "buka"),
    ("nyalakan", "buka"),
    ("nyalain", "buka"),
    ("hidupkan", "buka"),
    ("hidupin", "buka"),
    ("jalankan", "buka"),
    ("jalanin", "buka"),
    ("mulai", "buka"),
    ("start", "buka"),
    ("open", "buka"),
    ("launch", "buka"),
    ("tutupin", "tutup"),
    ("matikan", "tutup"),
    ("matiin", "tutup"),
    ("close", "tutup"),
    ("keluar", "tutup"),
    ("kecilin", "kecilkan"),
    ("kecilkan", "kecilkan"),
    ("turunin", "turunkan"),
    ("kurangin", "turunkan"),
    ("kurangi", "turunkan"),
    ("rendahkan", "turunkan"),
    ("pelankan", "turunkan"),
    ("gedein", "besarkan"),
    ("besarin", "besarkan"),
    ("naikin", "naikkan"),
    ("tambahin", "naikkan"),
    ("keraskan", "naikkan"),
    ("cariin", "cari"),
    ("carikan", "cari"),
    ("temukan", "cari"),
    ("search", "cari"),
    ("lihat", "lihat"),
    ("liatin", "lihat"),
    ("tampilkan", "tampilkan"),
    ("tampilin", "tampilkan"),
    ("show", "tampilkan"),
    ("ketikin", "ketik"),
    ("tulisin", "tulis"),
    ("tuliskan", "tulis"),
    ("type", "ketik"),
    ("write", "tulis"),
    ("catetin", "catat"),
    ("catatkan", "catat"),
    ("simpanin", "simpan"),
    ("simpankan", "simpan"),
    ("save", "simpan"),
    ("hapusin", "hapus"),
    ("buang", "hapus"),
    ("delete", "hapus"),
    ("remove", "hapus"),
    ("gantiin", "ganti"),
    ("ubahin", "ubah"),
    ("pindahin", "pindah"),
    ("geser", "pindah"),
    ("klik", "klik"),
    ("tekanin", "tekan"),
    ("pencet", "tekan"),
    ("press", "tekan"),
    ("click", "klik"),
    ("gulirin", "gulir"),
    ("scroll", "gulir"),
    ("putarin", "putar"),
    ("mainkan", "putar"),
    ("play", "putar"),
    ("jeda", "jeda"),
    ("pause", "jeda"),
    ("berhentiin", "berhenti"),
    ("stop", "berhenti"),
    ("ingetin", "ingatkan"),
    ("ingatkanku", "ingatkan"),
    ("remind", "ingatkan"),
    ("bikin", "buat"),
    ("buatin", "buat"),
    ("buatkan", "buat"),
    ("create", "buat"),
    ("make", "buat"),
    ("aturin", "atur"),
    ("setel", "atur"),
    ("set", "atur"),
    ("cek", "cek"),
    ("periksa", "cek"),
    ("check", "cek"),
    ("salinin", "salin"),
    ("copy", "salin"),
    ("tempel", "tempel"),
    ("paste", "tempel"),
    ("unduhin", "unduh"),
    ("download", "unduh"),
    ("kirimin", "kirim"),
    ("send", "kirim"),
    ("bacain", "baca"),
    ("read", "baca"),
    ("dengerin", "dengar"),
    ("tangkapin", "tangkap"),
    ("fotoin", "tangkap"),
    ("bisukan", "bisu"),
    ("mute", "bisu"),
    ("suaranya", "suara"),
    ("volumenya", "volume"),
    ("layarnya", "layar"),
    ("batre", "baterai"),
    ("batrai", "baterai"),
    ("brightness", "kecerahan"),
    ("cahaya", "kecerahan"),
    ("monitor", "layar"),
    ("kurangin", "turunkan"),
    ("kurangi", "turunkan"),
    ("tambahin", "naikkan"),
    ("kesilauan", "terlalusilau"),
    ("kegelapan", "terlalugelap"),
    ("keterlaluan", "terlalu"),
    ("membantu", "bantu"),
    ("menolong", "tolong"),
    ("pengen", "ingin"),
    ("pengin", "ingin"),
    ("ngantuk", "tidur"),
    ("membuka", "buka"),
    ("menutup", "tutup"),
    ("mematikan", "tutup"),
    ("menyalakan", "buka"),
    ("menghidupkan", "buka"),
    ("mengecilkan", "kecilkan"),
    ("membesarkan", "besarkan"),
    ("menaikkan", "naikkan"),
    ("menurunkan", "turunkan"),
    ("memutar", "putar"),
    ("mencari", "cari"),
    ("menulis", "tulis"),
    ("membaca", "baca"),
    ("mengirim", "kirim"),
    ("menghapus", "hapus"),
    ("membuat", "buat"),
    ("mengatur", "atur"),
    ("menyalin", "salin"),
    ("mengunduh", "unduh"),
    ("menekan", "tekan"),
    ("mengklik", "klik"),
    ("memakai", "pakai"),
    ("menggunakan", "gunakan"),
    ("terangin", "terang"),
    ("cerahin", "cerah"),
    ("gelapin", "gelap"),
    ("redupin", "redup"),
    ("kuncikan", "kunci"),
    ("lock", "kunci"),
];

/// Normalisasi dasar: huruf kecil, tanda baca pemisah menjadi
/// spasi, spasi diringkas. Angka dan titik desimal di tengah
/// angka dipertahankan ("1.5" tetap satu token).
pub fn normalisasi(teks: &str) -> String {
    let mut out = String::with_capacity(teks.len());
    let chars: Vec<char> = teks.chars().collect();
    for (i, c) in chars.iter().enumerate() {
        if c.is_alphanumeric() {
            out.extend(c.to_lowercase());
        } else if (*c == '.' || *c == ',')
            && i > 0
            && chars[i - 1].is_ascii_digit()
            && chars.get(i + 1).is_some_and(|n| n.is_ascii_digit())
        {
            out.push('.');
        } else if *c == '%'
            || *c == '+'
            || *c == '-'
            || *c == '*'
            || *c == '/'
            || *c == '='
            || *c == '('
            || *c == ')'
            || *c == '^'
        {
            out.push(' ');
            out.push(*c);
            out.push(' ');
        } else {
            out.push(' ');
        }
    }
    out.split_whitespace().collect::<Vec<_>>().join(" ")
}

/// Token ternormalisasi.
pub fn token(teks: &str) -> Vec<String> {
    normalisasi(teks)
        .split_whitespace()
        .map(str::to_string)
        .collect()
}

/// Stemming ringan satu kata Indonesia. Hanya imbuhan yang aman
/// untuk kata perintah; kata pendek (<5 huruf) tidak disentuh.
pub fn stem(kata: &str) -> String {
    let mut w = kata.to_ascii_lowercase();
    if w.len() < 5 || !w.chars().all(|c| c.is_ascii_alphabetic()) {
        return w;
    }
    // Kata dasar yang kebetulan berakhiran -in/-kan: jangan potong.
    if matches!(
        w.as_str(),
        "salin"
            | "ingin"
            | "mungkin"
            | "yakin"
            | "main"
            | "lain"
            | "kirim"
            | "terima"
            | "terlalu"
            | "berikutnya"
            | "selanjutnya"
            | "sebelumnya"
            | "dikit"
            | "sedikit"
    ) {
        return w;
    }
    // Akhiran kepunyaan/partikel.
    for suf in ["nya", "lah", "kah", "pun", "ku", "mu"] {
        if let Some(rest) = w.strip_suffix(suf) {
            if rest.len() >= 3 {
                w = rest.to_string();
                break;
            }
        }
    }
    // Akhiran kerja -kan/-in/-i (bukain->buka, kecilin->kecil,
    // naikin->naik). -i hanya bila sisa cukup panjang.
    if let Some(rest) = w.strip_suffix("kan") {
        if rest.len() >= 3 {
            w = rest.to_string();
        }
    } else if let Some(rest) = w.strip_suffix("in") {
        if rest.len() >= 3 {
            w = rest.to_string();
        }
    }
    // Awalan me-/meng-/meny-/men-/mem-/di-/ber-/ter-/pe-/peng-.
    // Sesudah awalan dibuang, huruf awal yang luluh dipulihkan
    // untuk pola umum (menyapu->sapu tidak relevan di perintah;
    // membuka->buka, menutup->tutup, mengecilkan->kecil).
    let awalan: &[(&str, &str)] = &[
        ("meng", ""),
        ("meny", "s"),
        ("men", "t"),
        ("mem", "p"),
        ("me", ""),
        ("di", ""),
        ("ber", ""),
        ("ter", ""),
        ("peng", ""),
        ("pen", "t"),
        ("pem", "p"),
    ];
    for (pre, pulih) in awalan {
        if let Some(rest) = w.strip_prefix(pre) {
            // Awalan terpanjang yang cocok adalah satu-satunya
            // kandidat: "pengen" bukan pe-+ngen dan bukan
            // pen-+gen; sisa terlalu pendek berarti kata itu
            // memang kata dasar, jangan coba awalan lebih pendek.
            if rest.len() < 3 {
                break;
            }
            if rest.len() >= 3 {
                // Jangan rusak kata yang memang berawal begitu:
                // "media", "menu", "kecil", "kerja", "sekarang".
                if matches!(
                    w.as_str(),
                    "media"
                        | "menu"
                        | "kecil"
                        | "kerja"
                        | "sekarang"
                        | "semua"
                        | "sendiri"
                        | "ketik"
                        | "kembali"
                        | "kemarin"
                        | "berapa"
                        | "berkas"
                        | "terang"
                        | "terbaru"
                        | "penuh"
                        | "penting"
                        | "perintah"
                        | "pesan"
                        | "periksa"
                ) {
                    break;
                }
                w = format!("{pulih}{rest}");
                break;
            }
        }
    }
    w
}

/// Bentuk kanonik satu kata: stem lalu sinonim.
pub fn kanonik(kata: &str) -> String {
    let lower = kata.to_ascii_lowercase();
    if let Some((_, canon)) = SINONIM.iter().find(|(k, _)| *k == lower) {
        return canon.to_string();
    }
    let stemmed = stem(&lower);
    if let Some((_, canon)) = SINONIM.iter().find(|(k, _)| *k == stemmed) {
        return canon.to_string();
    }
    // Varian -kan/-in dari sinonim dasar: kecilkan->kecil.
    stemmed
}

/// Token kanonik bermakna: normalisasi, buang kata sopan/henti,
/// stem+sinonim. Inilah yang dicocokkan ke pola dan bank contoh.
pub fn token_kanonik(teks: &str) -> Vec<String> {
    token(teks)
        .into_iter()
        .filter(|t| !KATA_SOPAN.contains(&t.as_str()) && !KATA_HENTI.contains(&t.as_str()))
        .map(|t| kanonik(&t))
        .filter(|t| !t.is_empty())
        .collect()
}

/// Apakah token mengandung kata (kanonik) tertentu.
pub fn mengandung(tokens: &[String], kata: &str) -> bool {
    tokens.iter().any(|t| t == kata)
}

/// Posisi frasa penolakan sehari-hari pada token mentah:
/// "tidak/nggak/ga/gak/tak + usah/perlu" dan "jangan dulu".
/// Ini perintah Bos untuk TIDAK menjalankan sesuatu, bukan
/// kata henti. Pengecualian: "jangan ganggu" adalah nama mode
/// (tidak pernah cocok di sini karena pasangannya bukan
/// "dulu"), dan penenang sesudah frasa ("tidak usah khawatir")
/// bukan penolakan perintah — pemanggil yang menilai konteks
/// sesudah posisi ini.
pub fn posisi_penolakan(tokens: &[String]) -> Option<usize> {
    const PENEGASI: &[&str] = &[
        "tidak", "nggak", "enggak", "ga", "gak", "tak", "ndak", "kagak",
    ];
    tokens.windows(2).position(|pasangan| {
        (PENEGASI.contains(&pasangan[0].as_str())
            && matches!(pasangan[1].as_str(), "usah" | "perlu" | "jadi"))
            || (pasangan[0] == "jangan" && pasangan[1] == "dulu")
    })
}

/// Apakah token mentah memuat frasa penolakan di atas.
pub fn ada_penolakan(tokens: &[String]) -> bool {
    posisi_penolakan(tokens).is_some()
}

/// Angka kata Indonesia dasar.
fn angka_dasar(kata: &str) -> Option<f64> {
    Some(match kata {
        "nol" | "kosong" => 0.0,
        "satu" | "se" => 1.0,
        "dua" => 2.0,
        "tiga" => 3.0,
        "empat" => 4.0,
        "lima" => 5.0,
        "enam" => 6.0,
        "tujuh" => 7.0,
        "delapan" => 8.0,
        "sembilan" => 9.0,
        "sepuluh" => 10.0,
        "sebelas" => 11.0,
        "setengah" => 0.5,
        "seperempat" => 0.25,
        "sepertiga" => 1.0 / 3.0,
        _ => return None,
    })
}

/// Satuan 1-9 untuk grammar angka (tanpa sepuluh/sebelas yang
/// bentuknya khusus).
fn satuan_kecil(kata: &str) -> Option<f64> {
    Some(match kata {
        "satu" => 1.0,
        "dua" => 2.0,
        "tiga" => 3.0,
        "empat" => 4.0,
        "lima" => 5.0,
        "enam" => 6.0,
        "tujuh" => 7.0,
        "delapan" => 8.0,
        "sembilan" => 9.0,
        _ => return None,
    })
}

/// Kelompok di bawah seribu: [satuan ratus|seratus] [satuan
/// puluh [satuan] | satuan belas | sepuluh | sebelas | satuan].
/// Mengembalikan (nilai, token terpakai); None bila token pertama
/// bukan awal kelompok yang sah.
fn kelompok_ratusan(tokens: &[String]) -> Option<(f64, usize)> {
    let t0 = tokens.first()?.as_str();
    let (mut nilai, mut used) = if t0 == "seratus" {
        (100.0, 1usize)
    } else if let Some(s) = satuan_kecil(t0) {
        if tokens.get(1).is_some_and(|t| t == "ratus") {
            (s * 100.0, 2usize)
        } else {
            (0.0, 0usize)
        }
    } else {
        (0.0, 0usize)
    };
    let sisa = &tokens[used..];
    let Some(t) = sisa.first().map(String::as_str) else {
        return if used > 0 { Some((nilai, used)) } else { None };
    };
    match t {
        "sepuluh" => {
            nilai += 10.0;
            used += 1;
        }
        "sebelas" => {
            nilai += 11.0;
            used += 1;
        }
        _ => {
            if let Some(s) = satuan_kecil(t) {
                match sisa.get(1).map(String::as_str) {
                    Some("puluh") => {
                        nilai += s * 10.0;
                        used += 2;
                        if let Some(e) = tokens.get(used).and_then(|x| satuan_kecil(x)) {
                            nilai += e;
                            used += 1;
                        }
                    }
                    Some("belas") => {
                        nilai += 10.0 + s;
                        used += 2;
                    }
                    _ => {
                        nilai += s;
                        used += 1;
                    }
                }
            } else if used == 0 {
                return None;
            }
        }
    }
    if used == 0 {
        None
    } else {
        Some((nilai, used))
    }
}

/// Urai frasa angka Indonesia di awal token: "dua puluh lima",
/// "seratus empat puluh empat", "dua ratus lima puluh ribu",
/// "dua juta lima ratus ribu", "sejuta", "tiga koma lima".
/// Grammar kelompok (ratusan x skala besar menurun) supaya
/// "seratus empat puluh empat" = 144, bukan akumulator yang
/// mengalikan seluruh jumlah berjalan. Mengembalikan (nilai,
/// jumlah token terpakai).
pub fn urai_angka_kata(tokens: &[String]) -> Option<(f64, usize)> {
    if tokens.is_empty() {
        return None;
    }
    // Angka digit langsung (termasuk ribuan bertitik Indonesia
    // yang tokennya utuh, mis. "2.000.000" terbaca 2.0 oleh
    // parse f64 biasa; bentuk itu ditangani pemanggil digit).
    if tokens[0].chars().next().is_some_and(|c| c.is_ascii_digit()) {
        // Ribuan bertitik gaya Indonesia: "2.000.000", "150.000".
        let t = &tokens[0];
        let bagian: Vec<&str> = t.split('.').collect();
        if bagian.len() > 1
            && bagian[0].len() <= 3
            && bagian[1..]
                .iter()
                .all(|b| b.len() == 3 && b.chars().all(|c| c.is_ascii_digit()))
        {
            if let Ok(v) = bagian.concat().parse::<f64>() {
                return Some((v, 1));
            }
        }
        if let Ok(v) = t.replace(',', ".").parse::<f64>() {
            return Some((v, 1));
        }
        return None;
    }
    // Bentuk khusus satu token.
    match tokens[0].as_str() {
        "nol" | "kosong" => return Some((0.0, 1)),
        "setengah" => return Some((0.5, 1)),
        "seperempat" => return Some((0.25, 1)),
        "sepertiga" => return Some((1.0 / 3.0, 1)),
        _ => {}
    }
    const SKALA: &[(&str, f64)] = &[
        ("triliun", 1_000_000_000_000.0),
        ("miliar", 1_000_000_000.0),
        ("milyar", 1_000_000_000.0),
        ("juta", 1_000_000.0),
        ("ribu", 1_000.0),
    ];
    let mut total = 0.0f64;
    let mut used = 0usize;
    let mut skala_terakhir = f64::INFINITY;
    loop {
        let sisa = &tokens[used..];
        if sisa.is_empty() {
            break;
        }
        // "seribu"/"sejuta"/"semiliar": kelompok 1 x skala.
        let se_skala = match sisa[0].as_str() {
            "seribu" => Some(1_000.0),
            "sejuta" => Some(1_000_000.0),
            "semiliar" | "semilyar" => Some(1_000_000_000.0),
            "setriliun" => Some(1_000_000_000_000.0),
            _ => None,
        };
        if let Some(skala) = se_skala {
            if skala >= skala_terakhir {
                break;
            }
            total += skala;
            skala_terakhir = skala;
            used += 1;
            continue;
        }
        let Some((kelompok, kused)) = kelompok_ratusan(sisa) else {
            break;
        };
        // Skala besar sesudah kelompok: wajib menurun.
        let skala = sisa
            .get(kused)
            .and_then(|t| SKALA.iter().find(|(nama, _)| nama == t).map(|(_, v)| *v));
        match skala {
            Some(skala) if skala < skala_terakhir => {
                total += kelompok * skala;
                skala_terakhir = skala;
                used += kused + 1;
            }
            Some(_) => break,
            None => {
                total += kelompok;
                used += kused;
                break;
            }
        }
    }
    if used == 0 {
        return None;
    }
    // Desimal kata: "tiga koma lima" / "tiga koma dua lima".
    if tokens.get(used).is_some_and(|t| t == "koma") {
        let mut pecahan = 0.0f64;
        let mut tempat = 0.1f64;
        let mut digit_used = 0usize;
        while let Some(d) = tokens
            .get(used + 1 + digit_used)
            .and_then(|t| angka_dasar(t))
        {
            if d > 9.0 {
                break;
            }
            pecahan += d * tempat;
            tempat /= 10.0;
            digit_used += 1;
        }
        if digit_used > 0 {
            total += pecahan;
            used += 1 + digit_used;
        }
    }
    Some((total, used))
}

/// Cari angka pertama (digit atau kata) di teks.
pub fn cari_angka(teks: &str) -> Option<f64> {
    let tokens = token(teks);
    for i in 0..tokens.len() {
        if let Some((v, _)) = urai_angka_kata(&tokens[i..]) {
            // Hindari "se" tunggal yang bukan angka ("sekarang"
            // sudah bukan token "se"; "se" sendiri jarang).
            return Some(v);
        }
    }
    None
}

/// Persen yang disebut: "50 persen", "50%", "delapan puluh
/// persen", "setengah". Frasa angka terpanjang yang sah menang:
/// "delapan puluh persen" = 80, bukan "puluh" = 10.
pub fn cari_persen(teks: &str) -> Option<u8> {
    let lower = teks.to_ascii_lowercase();
    if lower.contains("setengah") {
        return Some(50);
    }
    if lower.contains("seperempat") {
        return Some(25);
    }
    if lower.contains("penuh") || lower.contains("maksimal") || lower.contains("full") {
        return Some(100);
    }
    let tokens = token(teks);
    for (i, t) in tokens.iter().enumerate() {
        if t == "%" || t == "persen" || t == "percent" {
            // Coba mulai paling jauh dulu (frasa terpanjang).
            for back in (1..=6usize).rev() {
                if i >= back {
                    if let Some((v, used)) = urai_angka_kata(&tokens[i - back..i]) {
                        if used == back {
                            return Some(v.clamp(0.0, 100.0).round() as u8);
                        }
                    }
                }
            }
        }
    }
    None
}

/// Durasi detik yang disebut: "5 menit", "setengah jam",
/// "30 detik", "2 jam".
pub fn cari_durasi_detik(teks: &str) -> Option<u64> {
    let tokens = token(teks);
    for (i, t) in tokens.iter().enumerate() {
        let mult = match t.as_str() {
            "detik" | "second" | "seconds" => 1.0,
            "menit" | "minute" | "minutes" => 60.0,
            "jam" | "hour" | "hours" => 3600.0,
            _ => continue,
        };
        // Angka tepat sebelumnya: frasa terpanjang menang
        // ("dua puluh lima menit" = 25 menit, bukan 5).
        for back in (1..=6usize).rev() {
            if i >= back {
                if let Some((v, used)) = urai_angka_kata(&tokens[i - back..i]) {
                    if used == back {
                        return Some((v * mult).round() as u64);
                    }
                }
            }
        }
        if i > 0 && tokens[i - 1] == "setengah" {
            return Some((0.5 * mult) as u64);
        }
    }
    None
}

/// Teks di dalam tanda kutip pertama, bila ada.
pub fn teks_kutip(teks: &str) -> Option<String> {
    for quote in ['"', '\'', '“'] {
        if let Some(start) = teks.find(quote) {
            let rest = &teks[start + quote.len_utf8()..];
            let close = if quote == '“' { '”' } else { quote };
            if let Some(end) = rest.find(close) {
                let inner = rest[..end].trim();
                if !inner.is_empty() {
                    return Some(inner.to_string());
                }
            }
        }
    }
    None
}

/// URL pertama di teks.
pub fn cari_url(teks: &str) -> Option<String> {
    for word in teks.split_whitespace() {
        let clean = word.trim_matches(|c: char| matches!(c, '"' | '\'' | '(' | ')' | ',' | '.'));
        if clean.starts_with("http://") || clean.starts_with("https://") {
            return Some(clean.to_string());
        }
        if clean.starts_with("www.") && clean.contains('.') {
            return Some(format!("https://{clean}"));
        }
    }
    None
}

/// Aplikasi yang disebut di teks: cocokkan token/frasa dengan
/// daftar aplikasi terdaftar + nama umum. Akhiran kepunyaan
/// dilepas ("wordnya", "cromenya") dan salah ketik ringan yang
/// tunggal dikenali ("crome" -> chrome); target ambigu tidak
/// pernah ditebak. Mengembalikan nama kanonik terdaftar (yang
/// bisa dipakai perintah "buka <app>").
pub fn cari_aplikasi(teks: &str, apps: &BTreeSet<String>) -> Option<String> {
    fn lepas_akhiran(t: &str) -> &str {
        for suf in ["nya", "ku", "mu", "lah"] {
            if let Some(rest) = t.strip_suffix(suf) {
                if rest.len() >= 3 {
                    return rest;
                }
            }
        }
        t
    }
    let tokens = token(teks);
    // Frasa dua kata dulu ("file explorer", "microsoft word"),
    // termasuk kata kedua ber-akhiran kepunyaan.
    for pair in tokens.windows(2) {
        for phrase in [
            format!("{} {}", pair[0], pair[1]),
            format!("{} {}", pair[0], lepas_akhiran(&pair[1])),
        ] {
            if let Some(canon) = crate::apps::canonical_common_app(&phrase) {
                if apps.contains(canon) {
                    return Some(canon.to_string());
                }
            }
            if apps.contains(&phrase) {
                return Some(phrase);
            }
        }
    }
    for t in &tokens {
        for kandidat in [t.as_str(), lepas_akhiran(t)] {
            if apps.contains(kandidat) {
                return Some(kandidat.to_string());
            }
            if let Some(canon) = crate::apps::canonical_common_app(kandidat) {
                if apps.contains(canon) {
                    return Some(canon.to_string());
                }
            }
        }
    }
    // Salah ketik nama aplikasi terdaftar non-umum: hanya bila
    // tepat satu yang dekat (jarak edit 1, atau 2 untuk nama
    // panjang), supaya target tidak ditebak saat ambigu.
    let mut dekat: Vec<String> = Vec::new();
    for t in &tokens {
        let kandidat = lepas_akhiran(t);
        if kandidat.len() < 4 || !kandidat.chars().all(|c| c.is_ascii_alphabetic()) {
            continue;
        }
        for app in apps {
            if app.contains(' ') || app.len() < 4 {
                continue;
            }
            let batas = if app.len() >= 7 { 2 } else { 1 };
            if jarak_edit(kandidat, app) <= batas && !dekat.contains(app) {
                dekat.push(app.clone());
            }
        }
    }
    if dekat.len() == 1 {
        return dekat.into_iter().next();
    }
    None
}

/// Jarak edit sederhana untuk typo ringan.
pub fn jarak_edit(a: &str, b: &str) -> usize {
    let a: Vec<char> = a.chars().collect();
    let b: Vec<char> = b.chars().collect();
    let mut prev: Vec<usize> = (0..=b.len()).collect();
    let mut cur = vec![0usize; b.len() + 1];
    for i in 1..=a.len() {
        cur[0] = i;
        for j in 1..=b.len() {
            let cost = usize::from(a[i - 1] != b[j - 1]);
            cur[j] = (prev[j] + 1).min(cur[j - 1] + 1).min(prev[j - 1] + cost);
        }
        std::mem::swap(&mut prev, &mut cur);
    }
    prev[b.len()]
}

/// Kemiripan dua himpunan token kanonik (Jaccard terbobot kata
/// langka sederhana): irisan / gabungan.
pub fn kemiripan_token(a: &[String], b: &[String]) -> f64 {
    if a.is_empty() || b.is_empty() {
        return 0.0;
    }
    let set_a: BTreeSet<&str> = a.iter().map(String::as_str).collect();
    let set_b: BTreeSet<&str> = b.iter().map(String::as_str).collect();
    let inter = set_a.intersection(&set_b).count() as f64;
    let union = set_a.union(&set_b).count() as f64;
    if union == 0.0 {
        0.0
    } else {
        inter / union
    }
}

/// Format angka gaya Indonesia: 1.234.567,89 tanpa nol ekor.
pub fn format_angka(v: f64) -> String {
    if !v.is_finite() {
        return "tidak terdefinisi".to_string();
    }
    if v == v.trunc() && v.abs() < 1e15 {
        let n = v as i64;
        let sign = if n < 0 { "-" } else { "" };
        let digits = n.unsigned_abs().to_string();
        let mut out = String::new();
        for (i, c) in digits.chars().enumerate() {
            if i > 0 && (digits.len() - i) % 3 == 0 {
                out.push('.');
            }
            out.push(c);
        }
        return format!("{sign}{out}");
    }
    let mut s = format!("{v:.6}");
    while s.contains('.') && s.ends_with('0') {
        s.pop();
    }
    if s.ends_with('.') {
        s.pop();
    }
    s.replace('.', ",")
}

/// Embedding kata terkompresi khusus kosakata perintah:
/// 32 dimensi int8 dari n-gram karakter kata kanonik. Dibuat
/// deterministik dari kosakata kita sendiri, tanpa data luar
/// dan tanpa berkas model: kata mirip ("bukain"/"buka",
/// "kecilin"/"kecilkan") berdekatan di ruang ini.
pub fn embedding_kata(kata: &str) -> [i8; 32] {
    let w = kanonik(kata);
    let bytes = w.as_bytes();
    let mut v = [0i32; 32];
    let mut tambah = |gram: &[u8], bobot: i32| {
        let mut h: u32 = 2166136261;
        for b in gram {
            h ^= u32::from(*b);
            h = h.wrapping_mul(16777619);
        }
        let idx = (h % 32) as usize;
        let tanda = if h & 0x8000_0000 == 0 { 1 } else { -1 };
        v[idx] += tanda * bobot;
    };
    for n in 2..=4usize {
        if bytes.len() >= n {
            for i in 0..=bytes.len() - n {
                tambah(&bytes[i..i + n], 4 - n as i32 + 1);
            }
        }
    }
    if bytes.len() < 2 {
        tambah(bytes, 3);
    }
    let mut out = [0i8; 32];
    for (i, x) in v.iter().enumerate() {
        out[i] = (*x).clamp(-127, 127) as i8;
    }
    out
}

/// Kemiripan embedding dua kalimat: rata-rata embedding token
/// kanonik lalu cosine. Pelengkap Jaccard untuk parafrase.
pub fn kemiripan_embedding(a: &str, b: &str) -> f64 {
    fn rata(teks: &str) -> [f64; 32] {
        let mut v = [0f64; 32];
        let tokens = token_kanonik(teks);
        for t in &tokens {
            let e = embedding_kata(t);
            for i in 0..32 {
                v[i] += f64::from(e[i]);
            }
        }
        v
    }
    let (va, vb) = (rata(a), rata(b));
    let dot: f64 = va.iter().zip(&vb).map(|(x, y)| x * y).sum();
    let na: f64 = va.iter().map(|x| x * x).sum::<f64>().sqrt();
    let nb: f64 = vb.iter().map(|x| x * x).sum::<f64>().sqrt();
    if na == 0.0 || nb == 0.0 {
        0.0
    } else {
        (dot / (na * nb)).clamp(-1.0, 1.0)
    }
}
