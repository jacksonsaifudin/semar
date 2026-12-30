//! Kalkulator lokal SEMAR: aritmetika, persen, dan konversi
//! satuan umum, seluruhnya offline dan deterministik.
//!
//! Menerima bentuk digit ("15% dari 2.000.000", "(3+4)*5")
//! maupun kata Indonesia ("lima belas persen dari dua juta",
//! "tiga tambah empat kali dua", "akar 144", "2 jam berapa
//! menit"). Ekspresi diurai recursive-descent dengan batas
//! panjang/kedalaman; tidak ada eval, tidak ada kode yang jalan.

use crate::bahasa::{format_angka, token, urai_angka_kata};

/// Hasil hitung: nilai + kalimat jawaban siap ucap.
#[derive(Debug, Clone, PartialEq)]
pub struct HasilHitung {
    pub nilai: f64,
    pub jawaban: String,
}

#[derive(Debug, Clone, PartialEq)]
enum Tok {
    Angka(f64),
    Op(char),
    Persen,
    /// Awalan akar dengan derajatnya: 2 = kuadrat, 3 = pangkat
    /// tiga, dst. Mengikat paling rapat pada faktor berikutnya.
    Akar(f64),
    /// Postfiks "kuadrat": "lima kuadrat" = 25.
    Kuadrat,
    /// Postfiks "kubik": "lima kubik" = 125. Hanya sesudah
    /// bilangan/pecahan langsung; "meter kubik" adalah
    /// satuan volume dan ditangani konversi, bukan pangkat.
    Kubik,
}

fn tokenisasi_expr(teks: &str) -> Option<Vec<Tok>> {
    let tokens = token(teks);
    let mut out: Vec<Tok> = Vec::new();
    let mut i = 0usize;
    while i < tokens.len() {
        let t = tokens[i].as_str();
        match t {
            "+" | "-" | "*" | "/" | "^" | "(" | ")" => {
                out.push(Tok::Op(t.chars().next().unwrap()));
                i += 1;
            }
            "%" | "persen" | "percent" => {
                out.push(Tok::Persen);
                i += 1;
            }
            "tambah" | "ditambah" | "plus" => {
                out.push(Tok::Op('+'));
                i += 1;
            }
            "kurang" | "dikurang" | "minus" => {
                out.push(Tok::Op('-'));
                i += 1;
            }
            "kali" | "dikali" | "x" => {
                out.push(Tok::Op('*'));
                i += 1;
            }
            "bagi" | "dibagi" => {
                out.push(Tok::Op('/'));
                i += 1;
            }
            "pangkat" => {
                out.push(Tok::Op('^'));
                i += 1;
            }
            "akar" => {
                // "akar [kuadrat] [dari] X", "akar pangkat tiga
                // dari X", "akar pangkat 4 dari X". Kata
                // pengantarnya ditelan di sini supaya "dari"
                // tidak jadi perkalian dan sisa ekspresi sesudah
                // X tetap dihitung parser.
                let mut j = i + 1;
                let mut derajat = 2.0f64;
                match tokens.get(j).map(String::as_str) {
                    Some("kuadrat") | Some("kuadratnya") => {
                        j += 1;
                    }
                    Some("kubik") | Some("kubiknya") => {
                        // "akar kubik dari 27" = 3.
                        derajat = 3.0;
                        j += 1;
                    }
                    Some("pangkat") => {
                        let (d, used) = urai_angka_kata(&tokens[j + 1..])?;
                        if d < 2.0 || d > 64.0 || d != d.trunc() {
                            return None;
                        }
                        derajat = d;
                        j += 1 + used;
                    }
                    _ => {}
                }
                if tokens.get(j).is_some_and(|t| t == "dari") {
                    j += 1;
                }
                out.push(Tok::Akar(derajat));
                i = j;
            }
            "kuadrat" | "kuadratnya" => {
                out.push(Tok::Kuadrat);
                i += 1;
            }
            "kubik" | "kubiknya" => {
                // Postfiks hanya sah langsung sesudah bilangan,
                // pecahan, kurung tutup, atau postfiks lain.
                // Sesudah kata satuan ("meter kubik") ini satuan
                // volume, bukan pangkat tiga, jadi ekspresi
                // murni menolaknya dan konversi yang menjawab.
                match out.last() {
                    Some(Tok::Angka(_)) | Some(Tok::Kuadrat) | Some(Tok::Kubik)
                    | Some(Tok::Persen) | Some(Tok::Op(')')) => {
                        out.push(Tok::Kubik);
                        i += 1;
                    }
                    _ => return None,
                }
            }
            "dari" => {
                // "15 persen dari 2 juta": persen-dari = kali/100,
                // ditangani parser sebagai perkalian sesudah Persen.
                out.push(Tok::Op('*'));
                i += 1;
            }
            _ => {
                if let Some((v, used)) = urai_angka_kata(&tokens[i..]) {
                    out.push(Tok::Angka(v));
                    i += used;
                } else {
                    return None;
                }
            }
        }
        if out.len() > 128 {
            return None;
        }
    }
    Some(out)
}

struct Parser {
    toks: Vec<Tok>,
    pos: usize,
    depth: usize,
}

impl Parser {
    fn peek(&self) -> Option<&Tok> {
        self.toks.get(self.pos)
    }
    fn next(&mut self) -> Option<Tok> {
        let t = self.toks.get(self.pos).cloned();
        if t.is_some() {
            self.pos += 1;
        }
        t
    }
    fn expr(&mut self) -> Option<f64> {
        let mut v = self.term()?;
        loop {
            match self.peek() {
                Some(Tok::Op('+')) => {
                    self.next();
                    v += self.term()?;
                }
                Some(Tok::Op('-')) => {
                    self.next();
                    v -= self.term()?;
                }
                _ => break,
            }
        }
        Some(v)
    }
    fn term(&mut self) -> Option<f64> {
        let mut v = self.factor()?;
        loop {
            match self.peek() {
                Some(Tok::Op('*')) => {
                    self.next();
                    v *= self.factor()?;
                }
                Some(Tok::Op('/')) => {
                    self.next();
                    let d = self.factor()?;
                    if d == 0.0 {
                        return None;
                    }
                    v /= d;
                }
                _ => break,
            }
        }
        Some(v)
    }
    fn factor(&mut self) -> Option<f64> {
        // Tanda di depan mengikat lebih longgar dari pangkat:
        // "minus dua pangkat dua" = -(2^2) = -4 (konvensi baku),
        // sedangkan "(minus dua) pangkat dua" = 4 lewat kurung.
        if matches!(self.peek(), Some(Tok::Op('-'))) {
            self.next();
            return Some(-self.factor()?);
        }
        if matches!(self.peek(), Some(Tok::Op('+'))) {
            self.next();
            return self.factor();
        }
        let base = self.unary()?;
        if matches!(self.peek(), Some(Tok::Op('^'))) {
            self.next();
            let exp = self.factor()?;
            if exp.abs() > 64.0 {
                return None;
            }
            return Some(base.powf(exp));
        }
        Some(base)
    }
    fn unary(&mut self) -> Option<f64> {
        self.depth += 1;
        if self.depth > 32 {
            return None;
        }
        let v = match self.next()? {
            Tok::Op('-') => -self.unary()?,
            Tok::Op('+') => self.unary()?,
            Tok::Op('(') => {
                let inner = self.expr()?;
                if self.next() != Some(Tok::Op(')')) {
                    return None;
                }
                inner
            }
            Tok::Angka(n) => n,
            Tok::Akar(derajat) => {
                // Akar mengikat faktor berikutnya saja:
                // "akar 144 ditambah 7 kali 3" = 12 + 21.
                let dalam = self.unary()?;
                if dalam < 0.0 {
                    // Akar derajat ganjil dari negatif sah
                    // (akar pangkat tiga -27 = -3); derajat
                    // genap tidak ada di bilangan nyata.
                    if derajat % 2.0 == 0.0 {
                        return None;
                    }
                    -(-dalam).powf(1.0 / derajat)
                } else if derajat == 2.0 {
                    dalam.sqrt()
                } else if derajat == 3.0 {
                    dalam.cbrt()
                } else {
                    dalam.powf(1.0 / derajat)
                }
            }
            _ => return None,
        };
        self.depth -= 1;
        // Postfiks mengikat rapat: "lima kuadrat ditambah
        // satu" = 25 + 1. Persen sesudah angka: 15% = 0.15
        // (lalu "dari X" = *X), hanya sekali.
        let mut v = v;
        let mut persen_sudah = false;
        loop {
            match self.peek() {
                Some(Tok::Kuadrat) => {
                    self.next();
                    v *= v;
                }
                Some(Tok::Kubik) => {
                    self.next();
                    v = v * v * v;
                }
                Some(Tok::Persen) if !persen_sudah => {
                    self.next();
                    v /= 100.0;
                    persen_sudah = true;
                }
                _ => break,
            }
        }
        Some(v)
    }
}

/// Evaluasi ekspresi aritmetika murni. None bila bukan ekspresi
/// yang sah/utuh.
pub fn evaluasi(teks: &str) -> Option<f64> {
    let toks = tokenisasi_expr(teks)?;
    if toks.is_empty() {
        return None;
    }
    let mut parser = Parser {
        toks,
        pos: 0,
        depth: 0,
    };
    let v = parser.expr()?;
    if parser.pos != parser.toks.len() || !v.is_finite() {
        return None;
    }
    Some(v)
}

/// Satuan yang dikenal untuk konversi: (nama, faktor ke basis,
/// kelompok). Basis per kelompok: meter, gram, liter, detik,
/// byte, meter persegi.
const SATUAN: &[(&str, f64, &str)] = &[
    ("mm", 0.001, "panjang"),
    ("milimeter", 0.001, "panjang"),
    ("cm", 0.01, "panjang"),
    ("sentimeter", 0.01, "panjang"),
    ("m", 1.0, "panjang"),
    ("meter", 1.0, "panjang"),
    ("km", 1000.0, "panjang"),
    ("kilometer", 1000.0, "panjang"),
    ("inci", 0.0254, "panjang"),
    ("inch", 0.0254, "panjang"),
    ("kaki", 0.3048, "panjang"),
    ("feet", 0.3048, "panjang"),
    ("yard", 0.9144, "panjang"),
    ("mil", 1609.344, "panjang"),
    ("mg", 0.001, "berat"),
    ("g", 1.0, "berat"),
    ("gram", 1.0, "berat"),
    ("ons", 100.0, "berat"),
    ("kg", 1000.0, "berat"),
    ("kilogram", 1000.0, "berat"),
    ("kilo", 1000.0, "berat"),
    ("kuintal", 100_000.0, "berat"),
    ("ton", 1_000_000.0, "berat"),
    ("pon", 453.592, "berat"),
    ("ml", 0.001, "volume"),
    ("mililiter", 0.001, "volume"),
    ("l", 1.0, "volume"),
    ("liter", 1.0, "volume"),
    ("galon", 3.78541, "volume"),
    ("detik", 1.0, "waktu"),
    // Sinonim baku detik; bentuk yang ditanyakan digemakan
    // apa adanya pada jawaban.
    ("sekon", 1.0, "waktu"),
    ("menit", 60.0, "waktu"),
    ("jam", 3600.0, "waktu"),
    ("hari", 86_400.0, "waktu"),
    ("minggu", 604_800.0, "waktu"),
    ("bulan", 2_592_000.0, "waktu"),
    ("tahun", 31_536_000.0, "waktu"),
    ("byte", 1.0, "data"),
    ("kb", 1024.0, "data"),
    ("mb", 1024.0 * 1024.0, "data"),
    ("gb", 1024.0 * 1024.0 * 1024.0, "data"),
    ("tb", 1024.0 * 1024.0 * 1024.0 * 1024.0, "data"),
    ("hektar", 10_000.0, "luas"),
    // Ejaan baku KBBI; "hektar" di atas tetap diterima.
    ("hektare", 10_000.0, "luas"),
    ("are", 100.0, "luas"),
];

fn cari_satuan(kata: &str) -> Option<(&'static str, f64, &'static str)> {
    SATUAN
        .iter()
        .find(|(nama, _, _)| *nama == kata)
        .map(|(n, f, g)| (*n, *f, *g))
}

/// Satuan volume dua kata ("meter kubik", "sentimeter
/// kubik") adalah satuan, bukan pangkat tiga dari
/// panjangnya: faktornya ke liter, dan kata "kubik"
/// sesudahnya ditelan sebagai bagian satuan supaya tidak
/// dibaca postfiks pangkat.
const SATUAN_KUBIK: &[(&str, &str, f64)] = &[
    ("milimeter", "milimeter kubik", 0.000_001),
    ("sentimeter", "sentimeter kubik", 0.001),
    ("desimeter", "desimeter kubik", 1.0),
    ("meter", "meter kubik", 1_000.0),
    ("kilometer", "kilometer kubik", 1_000_000_000_000.0),
];

/// Satuan luas dua kata ("meter persegi", "sentimeter
/// persegi") sama polanya: faktornya ke meter persegi
/// (basis kelompok "luas", sejajar hektar/are), dan kata
/// "persegi" ditelan supaya satuan panjang satu katanya
/// tidak menang. "persegi" tanpa dasar panjang di depannya
/// ("bentuk persegi", "lima persegi") bukan satuan dan
/// tidak menghasilkan jawaban apa pun.
const SATUAN_PERSEGI: &[(&str, &str, f64)] = &[
    ("milimeter", "milimeter persegi", 0.000_001),
    ("sentimeter", "sentimeter persegi", 0.000_1),
    ("desimeter", "desimeter persegi", 0.01),
    ("meter", "meter persegi", 1.0),
    ("kilometer", "kilometer persegi", 1_000_000.0),
];

/// Satuan kecepatan: (pola token, nama, faktor ke meter per
/// detik sebagai basis kelompok "kecepatan"). Faktornya
/// eksak, bukan pembulatan: kilometer per jam = 1000/3600 =
/// 5/18, mil per jam = 1609,344/3600 = 0,44704, knot =
/// 1852/3600 = 463/900. Pola tiga kata ("kilometer per
/// jam", "mil per jam") wajib menang atas satuan satu kata
/// di dalamnya ("jam" waktu, "mil" panjang), jadi tabel ini
/// diperiksa paling dulu di `urai_satuan_di`. Bentuk garis
/// miring terurai rapi oleh tokenisasi ("km/jam" menjadi
/// token "km", "/", "jam"), jadi ikut dikenali. Nama tiap
/// bentuk dipertahankan apa adanya, sejajar alias lama
/// ("km" berbanding "kilometer"), supaya jawaban menggemakan
/// bentuk yang ditanyakan.
const SATUAN_KECEPATAN: &[(&[&str], &str, f64)] = &[
    (&["meter", "per", "detik"], "meter per detik", 1.0),
    (&["m", "per", "detik"], "m per detik", 1.0),
    (&["meter", "per", "sekon"], "meter per sekon", 1.0),
    (&["m", "per", "sekon"], "m per sekon", 1.0),
    (&["meter", "/", "detik"], "meter/detik", 1.0),
    (&["m", "/", "detik"], "m/detik", 1.0),
    (&["m", "/", "s"], "m/s", 1.0),
    (
        &["kilometer", "per", "jam"],
        "kilometer per jam",
        5.0 / 18.0,
    ),
    (&["km", "per", "jam"], "km per jam", 5.0 / 18.0),
    (&["kilometer", "/", "jam"], "kilometer/jam", 5.0 / 18.0),
    (&["km", "/", "jam"], "km/jam", 5.0 / 18.0),
    (&["km", "/", "h"], "km/h", 5.0 / 18.0),
    (&["mil", "per", "jam"], "mil per jam", 0.44704),
    (&["mil", "/", "jam"], "mil/jam", 0.44704),
    (&["mph"], "mph", 0.44704),
    (&["knot"], "knot", 463.0 / 900.0),
    (&["knots"], "knots", 463.0 / 900.0),
];

/// Urai satuan yang mulai di token `i` (satu sampai tiga
/// kata): (nama, faktor ke basis, kelompok, token terpakai).
/// Kecepatan multi-kata didahulukan, lalu satuan dua kata,
/// supaya "kilometer per jam" tidak terbaca "jam" waktu,
/// "meter persegi" tidak terbaca panjang "meter", dan
/// "meter kubik" tidak terbaca pangkat tiga.
fn urai_satuan_di(tokens: &[String], i: usize) -> Option<(&'static str, f64, &'static str, usize)> {
    if i >= tokens.len() {
        return None;
    }
    for (pola, nama, faktor) in SATUAN_KECEPATAN {
        if tokens.len() - i >= pola.len()
            && pola
                .iter()
                .enumerate()
                .all(|(j, kata_pola)| tokens[i + j].as_str() == *kata_pola)
        {
            return Some((nama, *faktor, "kecepatan", pola.len()));
        }
    }
    let kata = tokens.get(i)?.as_str();
    let berikut = tokens.get(i + 1).map(String::as_str);
    if berikut == Some("kubik") {
        if let Some((_, nama, faktor)) = SATUAN_KUBIK.iter().find(|(dasar, _, _)| *dasar == kata) {
            return Some((nama, *faktor, "volume", 2));
        }
    }
    if berikut == Some("persegi") {
        if let Some((_, nama, faktor)) = SATUAN_PERSEGI.iter().find(|(dasar, _, _)| *dasar == kata)
        {
            return Some((nama, *faktor, "luas", 2));
        }
    }
    cari_satuan(kata).map(|(nama, faktor, kelompok)| (nama, faktor, kelompok, 1))
}

/// Nama tampil satuan suhu. Kelvin ditulis tanpa "derajat"
/// di depannya, sesuai ejaan baku; Celsius dan Fahrenheit
/// memakai "derajat" seperti sebelumnya.
fn label_suhu(satuan: &str) -> &'static str {
    match satuan {
        "fahrenheit" => "derajat Fahrenheit",
        "kelvin" => "kelvin",
        _ => "derajat Celsius",
    }
}

/// Suhu apa pun ke Celsius sebagai poros: K = C + 273,15
/// dan F = C * 9/5 + 32, jadi Fahrenheit ke Kelvin (dan
/// sebaliknya) lewat Celsius.
fn suhu_ke_celsius(nilai: f64, satuan: &str) -> f64 {
    match satuan {
        "fahrenheit" => (nilai - 32.0) * 5.0 / 9.0,
        "kelvin" => nilai - 273.15,
        _ => nilai,
    }
}

fn celsius_ke_suhu(celsius: f64, satuan: &str) -> f64 {
    match satuan {
        "fahrenheit" => celsius * 9.0 / 5.0 + 32.0,
        "kelvin" => celsius + 273.15,
        _ => celsius,
    }
}

/// Angka pertama untuk pertanyaan suhu, termasuk tanda
/// negatifnya: "minus sepuluh derajat celsius", "-40
/// celsius". Pencari angka umum tidak membawa tanda, jadi
/// kata/token tepat sebelum frasa angka diperiksa di sini.
/// Mengembalikan nilai beserta rentang token angkanya.
/// Kata "nol"/"0" di dalam frasa "di bawah nol" bukan angka
/// suhu, jadi dilewati: "suhu di bawah nol berapa fahrenheit"
/// tidak boleh terbaca 0 derajat.
fn cari_angka_suhu(tokens: &[String]) -> Option<(f64, usize, usize)> {
    for i in 0..tokens.len() {
        let nol_frasa = matches!(tokens[i].as_str(), "nol" | "0")
            && ((i >= 2 && tokens[i - 2] == "di" && tokens[i - 1] == "bawah")
                || (i >= 3
                    && tokens[i - 3] == "di"
                    && tokens[i - 2] == "bawah"
                    && tokens[i - 1] == "titik")
                || (i >= 1 && tokens[i - 1] == "dibawah"));
        if nol_frasa {
            continue;
        }
        if let Some((nilai, terpakai)) = urai_angka_kata(&tokens[i..]) {
            let negatif = i > 0 && matches!(tokens[i - 1].as_str(), "minus" | "negatif" | "-");
            let nilai = if negatif { -nilai } else { nilai };
            return Some((nilai, i, i + terpakai.max(1)));
        }
    }
    None
}

/// Posisi awal frasa "di bawah nol" (termasuk varian "di
/// bawah titik nol", "di bawah 0", "dibawah nol"), bila ada.
fn posisi_di_bawah_nol(tokens: &[String]) -> Option<usize> {
    let nol = |t: Option<&String>| matches!(t.map(String::as_str), Some("nol") | Some("0"));
    (0..tokens.len()).find(|&i| {
        let di_bawah = (tokens[i] == "di"
            && tokens.get(i + 1).map(String::as_str) == Some("bawah"))
            || tokens[i] == "dibawah";
        if !di_bawah {
            return false;
        }
        let sesudah = if tokens[i] == "di" { i + 2 } else { i + 1 };
        nol(tokens.get(sesudah))
            || (tokens.get(sesudah).map(String::as_str) == Some("titik")
                && nol(tokens.get(sesudah + 1)))
    })
}

/// Frasa "di bawah nol" mengikat angka suhu bila frasa itu
/// tepat sesudah angka, hanya diselingi kata derajat/skala:
/// "5 derajat di bawah nol", "10 derajat celsius di bawah
/// nol". Frasa yang jauh dari angka tidak mengubah tandanya.
fn di_bawah_nol_mengikat(tokens: &[String], angka_akhir: usize) -> bool {
    let Some(posisi) = posisi_di_bawah_nol(tokens) else {
        return false;
    };
    posisi >= angka_akhir
        && posisi - angka_akhir <= 3
        && tokens[angka_akhir..posisi].iter().all(|t| {
            matches!(
                t.as_str(),
                "derajat"
                    | "derajatnya"
                    | "celsius"
                    | "celcius"
                    | "celsiusnya"
                    | "fahrenheit"
                    | "fahrenheitnya"
                    | "kelvin"
                    | "kelvinnya"
                    | "suhu"
                    | "suhunya"
            )
        })
}

/// Arah selisih suhu dari kata perubahan yang mengikat angka.
#[derive(Clone, Copy, PartialEq)]
enum ArahSelisih {
    Naik,
    Turun,
    Netral,
}

/// Penanda selisih/interval yang mengikat angka suhu: kata
/// perubahan (naik/turun/bertambah/berkurang/meningkat/
/// menurun/kenaikan/penurunan/perubahan/selisih/perbedaan/
/// beda) tepat sebelum angka, hanya boleh diselingi kata
/// suhu/sebesar/tanda. "Sebesar" sendiri bukan penanda:
/// "suhu sebesar 10 derajat celsius" adalah titik, sedangkan
/// "naik sebesar 10 derajat celsius" adalah selisih. Kata
/// titik akhir seperti "sampai" di antara penanda dan angka
/// memutus ikatan, jadi "turun sampai 5 derajat ..." terbaca
/// titik akhir, bukan besar penurunan.
fn penanda_selisih(tokens: &[String], angka_mulai: usize) -> Option<ArahSelisih> {
    for posisi in (0..angka_mulai).rev() {
        let arah = match tokens[posisi].as_str() {
            "naik" | "bertambah" | "meningkat" | "kenaikan" => ArahSelisih::Naik,
            "turun" | "berkurang" | "menurun" | "penurunan" => ArahSelisih::Turun,
            "perubahan" | "selisih" | "selisihnya" | "perbedaan" | "beda" => ArahSelisih::Netral,
            _ => continue,
        };
        let selingan = &tokens[posisi + 1..angka_mulai];
        if selingan.len() <= 3
            && selingan.iter().all(|t| {
                matches!(
                    t.as_str(),
                    "suhu"
                        | "suhunya"
                        | "temperatur"
                        | "termometer"
                        | "sebesar"
                        | "sebanyak"
                        | "dengan"
                        | "minus"
                        | "negatif"
                        | "-"
                )
            })
        {
            return Some(arah);
        }
    }
    None
}

/// Faktor selisih suhu: hanya skala, tanpa geseran titik
/// nol. Selisih 1 derajat Celsius sama dengan selisih
/// 1 kelvin dan 9/5 derajat Fahrenheit; selisih Fahrenheit
/// ke Celsius/Kelvin dikali 5/9. Menambah 32 atau 273,15
/// pada selisih adalah kesalahan klasik yang dihindari di
/// sini.
fn faktor_selisih(dari: &str, ke: &str) -> f64 {
    match (dari, ke) {
        ("fahrenheit", "celsius" | "kelvin") => 5.0 / 9.0,
        ("celsius" | "kelvin", "fahrenheit") => 9.0 / 5.0,
        _ => 1.0,
    }
}

/// Konversi satuan: "2 jam berapa menit", "5 km ke meter",
/// "100 celsius ke fahrenheit", "36 kilometer per jam
/// berapa meter per detik".
pub fn konversi(teks: &str) -> Option<HasilHitung> {
    let lower = teks.to_ascii_lowercase();
    // Suhu khusus (bukan faktor linear murni): Celsius,
    // Fahrenheit, dan Kelvin. Arah ditentukan urutan
    // penyebutan dua satuan suhu pertama yang berbeda.
    // Hanya satu satuan suhu yang disebut berarti tujuannya
    // bukan suhu ("300 kelvin berapa meter"), jadi tidak
    // dijawab sama sekali.
    let mut suhu_disebut: Vec<(usize, &'static str)> = Vec::new();
    for (satuan, ejaan) in [
        ("celsius", &["celsius", "celcius"][..]),
        ("fahrenheit", &["fahrenheit"][..]),
        ("kelvin", &["kelvin"][..]),
    ] {
        if let Some(pos) = ejaan.iter().filter_map(|kata| lower.find(kata)).min() {
            suhu_disebut.push((pos, satuan));
        }
    }
    if !suhu_disebut.is_empty() {
        let tokens = token(teks);
        let (nilai_awal, angka_mulai, angka_akhir) = cari_angka_suhu(&tokens)?;
        // "selisih suhu dari 10 derajat celsius ke 20 derajat
        // celsius berapa fahrenheit" menyebut dua titik;
        // pola itu belum ditangani, jadi jangan dijawab
        // sebagai konversi titik pertama yang mengabaikan
        // titik kedua.
        let dua_titik = tokens[..angka_mulai].iter().any(|t| t == "dari")
            && (angka_akhir..tokens.len()).any(|i| urai_angka_kata(&tokens[i..]).is_some())
            && (tokens
                .iter()
                .any(|t| matches!(t.as_str(), "selisih" | "selisihnya" | "perbedaan" | "beda"))
                || tokens[angka_akhir..]
                    .iter()
                    .any(|t| matches!(t.as_str(), "ke" | "menjadi" | "sampai" | "hingga")));
        if dua_titik {
            return None;
        }
        // "X derajat [skala] di bawah nol" adalah titik -X.
        // Penanda ganda ("minus 5 derajat di bawah nol")
        // runtuh jadi satu minus, bukan dobel negatif.
        let di_bawah_nol = di_bawah_nol_mengikat(&tokens, angka_akhir);
        let nilai = if di_bawah_nol {
            -nilai_awal.abs()
        } else {
            nilai_awal
        };
        let (dari, ke, dianggap_celsius) = if suhu_disebut.len() >= 2 {
            suhu_disebut.sort_by_key(|(pos, _)| *pos);
            // Skala yang mengikat angka (tepat sesudahnya)
            // adalah sumber, walau tujuan disebut di depan:
            // "berapa fahrenheit 10 derajat celsius" adalah
            // 10 Celsius ke Fahrenheit, bukan sebaliknya.
            // Pola eksplisit "ke <tujuan> dari <sumber>"
            // sesudah angka ("ubah 10 ke fahrenheit dari
            // celsius" = 10 Celsius ke Fahrenheit): skala
            // sesudah "ke" adalah tujuan, bukan sumber.
            let skala_dari_token = |t: &str| match t {
                "celsius" | "celcius" | "celsiusnya" => Some("celsius"),
                "fahrenheit" | "fahrenheitnya" => Some("fahrenheit"),
                "kelvin" | "kelvinnya" => Some("kelvin"),
                _ => None,
            };
            let pola_ke_dari = (angka_akhir..tokens.len()).find_map(|i| {
                if !matches!(tokens[i].as_str(), "ke" | "menjadi" | "dalam") {
                    return None;
                }
                // Sisipan "derajat" opsional sebelum skala:
                // "ke derajat fahrenheit dari derajat celsius".
                let mut t = i + 1;
                if tokens.get(t).is_some_and(|x| x == "derajat") {
                    t += 1;
                }
                let tujuan = tokens.get(t).and_then(|x| skala_dari_token(x))?;
                // "dari <sumber>" boleh berjarak kata pengisi
                // pendek sesudah tujuan.
                let sumber = (t + 1..(t + 4).min(tokens.len())).find_map(|j| {
                    if tokens[j] == "dari" {
                        let mut s = j + 1;
                        if tokens.get(s).is_some_and(|x| x == "derajat") {
                            s += 1;
                        }
                        tokens.get(s).and_then(|x| skala_dari_token(x))
                    } else {
                        None
                    }
                })?;
                (sumber != tujuan).then_some((sumber, tujuan))
            });
            if let Some((sumber, tujuan)) = pola_ke_dari {
                (sumber, tujuan, false)
            } else {
                // Skala pengikat angka hanya dipindai sampai kata
                // penanda tujuan: "10 derajat ke fahrenheit ..."
                // skala sesudah "ke" bukan sumber.
                let skala_sesudah_angka = tokens[angka_akhir..(angka_akhir + 3).min(tokens.len())]
                    .iter()
                    .take_while(|t| !matches!(t.as_str(), "ke" | "menjadi" | "dalam" | "berapa"))
                    .find_map(|t| match t.as_str() {
                        "celsius" | "celcius" | "celsiusnya" => Some("celsius"),
                        "fahrenheit" | "fahrenheitnya" => Some("fahrenheit"),
                        "kelvin" | "kelvinnya" => Some("kelvin"),
                        _ => None,
                    });
                match skala_sesudah_angka {
                    Some(sumber) => {
                        let tujuan = suhu_disebut
                            .iter()
                            .map(|(_, satuan)| *satuan)
                            .find(|satuan| *satuan != sumber)
                            .unwrap_or(suhu_disebut[1].1);
                        (sumber, tujuan, false)
                    }
                    None => (suhu_disebut[0].1, suhu_disebut[1].1, false),
                }
            }
        } else {
            // Satu skala disebut: biasanya tujuannya bukan
            // suhu ("300 kelvin berapa meter"), jadi tidak
            // dijawab. Pengecualian: "5 derajat di bawah nol
            // berapa fahrenheit" — skala sumber tak disebut
            // dianggap Celsius dan anggapannya disebutkan di
            // jawaban. Gerbang konteksnya ketat: frasa "di
            // bawah nol" harus mengikat angka, ada kata
            // derajat/suhu, skala yang disebut adalah tujuan
            // sesudah frasa itu, dan subjeknya bukan benda
            // bukan-suhu ("saldo 5 di bawah nol berapa
            // fahrenheit" tetap tidak dijawab).
            let skala = suhu_disebut[0].1;
            let posisi_frasa = posisi_di_bawah_nol(&tokens);
            let skala_tujuan = posisi_frasa.is_some_and(|posisi| {
                tokens[posisi..]
                    .iter()
                    .any(|t| t == skala || (skala == "celsius" && t == "celcius"))
            });
            let konteks_suhu = tokens.iter().any(|t| {
                matches!(
                    t.as_str(),
                    "derajat" | "derajatnya" | "suhu" | "suhunya" | "temperatur" | "termometer"
                )
            });
            let bukan_suhu = tokens.iter().any(|t| {
                matches!(
                    t.as_str(),
                    "saldo"
                        | "tabungan"
                        | "rekening"
                        | "utang"
                        | "hutang"
                        | "skor"
                        | "poin"
                        | "lantai"
                        | "sudut"
                        | "kemiringan"
                        | "lintang"
                        | "pertumbuhan"
                        | "persen"
                        | "%"
                )
            });
            if !(di_bawah_nol && skala_tujuan && konteks_suhu && !bukan_suhu) {
                return None;
            }
            ("celsius", skala, true)
        };
        // Kata titik akhir + "di bawah nol" adalah titik,
        // mengalahkan penanda perubahan di depannya: "turun
        // sampai 5 derajat di bawah nol" = -5 derajat
        // Celsius, bukan penurunan sebesar 5.
        let titik_akhir = di_bawah_nol
            && tokens[angka_mulai.saturating_sub(6)..angka_mulai]
                .iter()
                .any(|t| matches!(t.as_str(), "sampai" | "menjadi" | "mencapai" | "hingga"));
        let arah = if titik_akhir {
            None
        } else {
            penanda_selisih(&tokens, angka_mulai)
        };
        if let Some(arah) = arah {
            // Selisih: hanya faktor skala, tanpa +32/273,15.
            // Arah turun/berkurang dinyatakan kata "turun"
            // dengan besar positif; nilai hasil adalah besar
            // selisihnya, arahnya terbaca di jawaban.
            // Tanda konsisten: naik minus = turun, turun
            // minus = naik. "Di bawah nol" sudah mengikat
            // besarnya, jadi arah kata yang menentukan.
            let delta = match arah {
                ArahSelisih::Naik if di_bawah_nol => nilai.abs(),
                ArahSelisih::Naik => nilai,
                ArahSelisih::Turun if di_bawah_nol => -nilai.abs(),
                ArahSelisih::Turun => -nilai,
                ArahSelisih::Netral if di_bawah_nol => nilai.abs(),
                ArahSelisih::Netral => nilai,
            };
            let hasil = delta * faktor_selisih(dari, ke);
            if !hasil.is_finite() {
                return None;
            }
            let kata_sumber = match arah {
                ArahSelisih::Naik => "naik",
                ArahSelisih::Turun => "turun",
                ArahSelisih::Netral => "selisih",
            };
            let kata_hasil = if hasil < 0.0 {
                "turun"
            } else if hasil > 0.0 && arah == ArahSelisih::Netral {
                "selisih"
            } else if hasil > 0.0 {
                "naik"
            } else {
                kata_sumber
            };
            let nilai_tampil = if di_bawah_nol { nilai.abs() } else { nilai };
            let awalan = if dianggap_celsius { "Dianggap " } else { "" };
            return Some(HasilHitung {
                nilai: hasil.abs(),
                jawaban: format!(
                    "{awalan}{kata_sumber} {} {} = {kata_hasil} {} {}, Bos.",
                    format_angka(nilai_tampil),
                    label_suhu(dari),
                    format_angka(hasil.abs()),
                    label_suhu(ke)
                ),
            });
        }
        // Titik di bawah nol mutlak tidak fisik untuk bacaan
        // suhu biasa (kelvin negatif, Celsius di bawah
        // -273,15, Fahrenheit di bawah -459,67): tidak
        // dikonversi seolah bacaan wajar. Selisih negatif
        // di atas tetap sah, termasuk selisih kelvin.
        if suhu_ke_celsius(nilai, dari) + 273.15 < -1e-9 {
            return None;
        }
        let hasil = celsius_ke_suhu(suhu_ke_celsius(nilai, dari), ke);
        if !hasil.is_finite() {
            return None;
        }
        let awalan = if dianggap_celsius { "Dianggap " } else { "" };
        return Some(HasilHitung {
            nilai: hasil,
            jawaban: format!(
                "{awalan}{} {} = {} {}, Bos.",
                format_angka(nilai),
                label_suhu(dari),
                format_angka(hasil),
                label_suhu(ke)
            ),
        });
    }
    let tokens = token(teks);
    // Pola: <angka> <satuan1> ... <satuan2>.
    let mut found: Vec<(usize, &'static str, f64, &'static str)> = Vec::new();
    let mut i = 0usize;
    while i < tokens.len() {
        if let Some((nama, faktor, kelompok, terpakai)) = urai_satuan_di(&tokens, i) {
            found.push((i, nama, faktor, kelompok));
            i += terpakai;
        } else {
            i += 1;
        }
    }
    if found.len() < 2 {
        return None;
    }
    let (pos1, nama1, faktor1, kelompok1) = found[0];
    let (_, nama2, faktor2, kelompok2) = *found.last().unwrap();
    if kelompok1 != kelompok2 || nama1 == nama2 {
        return None;
    }
    // Kuantitas sebelum satuan pertama bisa ekspresi majemuk:
    // "tiga perempat jam", "setengah dari tiga perempat jam",
    // "dua tambah dua jam". Ambil frasa terpanjang yang
    // berakhir tepat di satuan dan terurai utuh; kata pengisi
    // di depannya dilewati satu per satu.
    let mut nilai = None;
    for mulai in pos1.saturating_sub(16)..pos1 {
        if let Some(v) = evaluasi(&tokens[mulai..pos1].join(" ")) {
            nilai = Some(v);
            break;
        }
    }
    let nilai = nilai?;
    let hasil = nilai * faktor1 / faktor2;
    Some(HasilHitung {
        nilai: hasil,
        jawaban: format!(
            "{} {} = {} {}, Bos.",
            format_angka(nilai),
            nama1,
            format_angka(hasil),
            nama2
        ),
    })
}

/// Hasil penafsiran pola kuantitas bersatuan. `Tolak`
/// berarti polanya cocok tetapi kelompok satuannya beda:
/// pertanyaan itu tidak boleh dijawab sama sekali, jadi
/// penafsir berikutnya (konversi) tidak boleh menafsirnya
/// ulang jadi jawaban yang salah.
enum Kuantitas {
    Jawab(HasilHitung),
    Tolak,
    BukanPola,
}

/// Kata pengisi yang boleh mendahului pola kuantitas
/// bersatuan ("tolong dua jam ditambah ...").
const PENGISI_AWAL: &[&str] = &[
    "tolong",
    "hitung",
    "hitunglah",
    "hitungkan",
    "coba",
    "semar",
    "bos",
    "kak",
    "bang",
    "please",
    "plis",
    "kalau",
];

/// Kata pengisi yang boleh mengakhiri pola kuantitas
/// bersatuan, termasuk terselip di sisa sesudah suku
/// terakhir ("... berapa menit dong").
const PENGISI_AKHIR: &[&str] = &[
    "bos",
    "dong",
    "ya",
    "sih",
    "nih",
    "deh",
    "semar",
    "tolong",
    "please",
    "plis",
    "hasilnya",
    "hasil",
    "jawabannya",
    "jawaban",
    "jadi",
];

/// Satu suku rantai kuantitas: nilai, nama satuan seperti
/// ditanyakan, faktor ke basis kelompoknya, dan kelompoknya.
struct SukuKuantitas {
    nilai: f64,
    nama: &'static str,
    faktor: f64,
    kelompok: &'static str,
}

/// Batas suku rantai tambah/kurang; rantai lebih panjang dari
/// ini ditolak, bukan dijawab sebagian.
const MAKS_SUKU_RANTAI: usize = 8;

/// Operator tambah/kurang antar suku: Some(true) untuk
/// tambah, Some(false) untuk kurang, None untuk kata lain.
fn operator_tambah_kurang(kata: &str) -> Option<bool> {
    match kata {
        "ditambah" | "tambah" | "tambahkan" | "ditambahkan" | "plus" | "+" => Some(true),
        "dikurangi" | "dikurang" | "kurang" | "kurangkan" | "dikurangkan" | "minus" | "-" => {
            Some(false)
        }
        _ => None,
    }
}

/// Operator kali/bagi antar suku bersatuan tidak didukung;
/// bentuk itu harus ditolak supaya tidak bocor ke konversi
/// yang hanya membaca satuan pertama dan terakhir.
fn operator_kali_bagi(kata: &str) -> bool {
    matches!(
        kata,
        "kali" | "dikali" | "x" | "*" | "bagi" | "dibagi" | "/"
    )
}

/// Apakah sesudah operator kali/bagi benar-benar ada operand:
/// kuantitas bersatuan ("kali tiga puluh menit") atau
/// kuantitas polos sampai akhir/"berapa" ("kali tiga berapa
/// menit"). Kata lain sesudahnya ("kali ini") bukan operand,
/// jadi bukan jebakan kali/bagi.
fn operand_kali_bagi_sah(tokens: &[String], awal: usize) -> bool {
    for pos in awal + 1..tokens.len() {
        if urai_satuan_di(tokens, pos).is_some() && evaluasi(&tokens[awal..pos].join(" ")).is_some()
        {
            return true;
        }
    }
    let akhir = tokens[awal..]
        .iter()
        .position(|t| t == "berapa")
        .map_or(tokens.len(), |p| awal + p);
    akhir > awal && evaluasi(&tokens[awal..akhir].join(" ")).is_some()
}

/// Satuan hasil dari sisa sesudah suku terakhir: kosong atau
/// "berapa" saja berarti satuan suku pertama, "berapa
/// <satuan>" berarti satuan itu. Sisa lain bukan pola.
fn satuan_hasil_dari_sisa(
    tokens: &[String],
    sesudah: usize,
    pertama: &SukuKuantitas,
) -> Option<(&'static str, f64, &'static str)> {
    let sisa: Vec<&str> = tokens[sesudah..]
        .iter()
        .map(String::as_str)
        .filter(|t| !PENGISI_AKHIR.contains(t))
        .collect();
    match sisa.as_slice() {
        [] | ["berapa"] => Some((pertama.nama, pertama.faktor, pertama.kelompok)),
        ["berapa", ..] => {
            let sisa_tokens: Vec<String> = sisa[1..].iter().map(|t| t.to_string()).collect();
            match urai_satuan_di(&sisa_tokens, 0) {
                Some((nama, faktor, kelompok, terpakai)) if terpakai == sisa_tokens.len() => {
                    Some((nama, faktor, kelompok))
                }
                _ => None,
            }
        }
        _ => None,
    }
}

/// Urai suku berikutnya rantai mulai dari token `awal`
/// (awal kuantitasnya). `suku` dan `operator` memuat suku
/// yang sudah terurai beserta operator sesudah tiap suku
/// itu, jadi keduanya sama panjang saat fungsi ini masuk;
/// suku pertama dikenali dari `suku` yang masih kosong.
///
/// Satuan dicari dengan memindai posisi token dari kiri dan
/// kuantitas di depannya harus terurai utuh sebagai
/// ekspresi. Cara ini yang membuat kuantitas yang mengandung
/// kata tambah/kurang sendiri ("dua tambah dua jam") dan
/// satuan multi-kata di tengah rantai ("kilometer per jam",
/// "meter persegi", "meter kubik") tidak terpotong: satuan
/// multi-kata ditelan utuh oleh `urai_satuan_di`, dan kata
/// satuan di dalam kuantitas membuat ekspresinya gagal,
/// sehingga kandidat satuan yang benar adalah satu-satunya
/// yang lolos. Kandidat yang sisa sesudahnya tidak cocok
/// dilewati dan pemindaian lanjut, sama seperti perilaku
/// dua suku sebelumnya.
fn urai_suku_rantai(
    tokens: &[String],
    awal: usize,
    suku: &mut Vec<SukuKuantitas>,
    operator: &mut Vec<bool>,
) -> Kuantitas {
    for pos in awal + 1..tokens.len() {
        let Some((nama, faktor, kelompok, terpakai)) = urai_satuan_di(tokens, pos) else {
            continue;
        };
        let Some(nilai) = evaluasi(&tokens[awal..pos].join(" ")) else {
            continue;
        };
        let sesudah = pos + terpakai;
        let berikutnya = tokens.get(sesudah).map(String::as_str);
        if let Some(tambah) = berikutnya.and_then(operator_tambah_kurang) {
            // Rantai lanjut ke suku berikutnya; melewati batas
            // suku berarti pola rantai yang kepanjangan, jadi
            // ditolak, bukan diserahkan ke konversi.
            if suku.len() + 1 >= MAKS_SUKU_RANTAI {
                return Kuantitas::Tolak;
            }
            suku.push(SukuKuantitas {
                nilai,
                nama,
                faktor,
                kelompok,
            });
            operator.push(tambah);
            let hasil = urai_suku_rantai(tokens, sesudah + 1, suku, operator);
            suku.pop();
            operator.pop();
            if !matches!(hasil, Kuantitas::BukanPola) {
                return hasil;
            }
            continue;
        }
        if berikutnya.is_some_and(operator_kali_bagi) {
            // Kali/bagi sesudah suku bersatuan hanya sah
            // sebagai jebakan bila operandnya nyata; selain
            // itu kandidat ini dilewati seperti sisa tak
            // dikenal lainnya.
            if operand_kali_bagi_sah(tokens, sesudah + 1) {
                return Kuantitas::Tolak;
            }
            continue;
        }
        if suku.is_empty() {
            // Suku pertama tanpa operator sesudahnya bukan
            // rantai; itu wilayah konversi biasa.
            continue;
        }
        // Suku terakhir: sisa sesudahnya menentukan satuan
        // hasil, atau menggagalkan kandidat ini.
        let Some(satuan_hasil) = satuan_hasil_dari_sisa(tokens, sesudah, &suku[0]) else {
            continue;
        };
        // Pola utuh cocok; kelompok beda di suku mana pun
        // atau pada satuan hasil berarti tolak total, bukan
        // serahkan ke konversi.
        if kelompok != suku[0].kelompok
            || suku.iter().any(|s| s.kelompok != suku[0].kelompok)
            || satuan_hasil.2 != suku[0].kelompok
        {
            return Kuantitas::Tolak;
        }
        // Hitung kiri ke kanan dalam basis kelompoknya.
        let mut basis = suku[0].nilai * suku[0].faktor;
        for (i, s) in suku.iter().enumerate().skip(1) {
            if operator[i - 1] {
                basis += s.nilai * s.faktor;
            } else {
                basis -= s.nilai * s.faktor;
            }
        }
        if *operator.last().unwrap() {
            basis += nilai * faktor;
        } else {
            basis -= nilai * faktor;
        }
        let hasil = basis / satuan_hasil.1;
        if !hasil.is_finite() {
            return Kuantitas::Tolak;
        }
        let mut jawaban = format!("{} {}", format_angka(suku[0].nilai), suku[0].nama);
        for (i, s) in suku.iter().enumerate().skip(1) {
            jawaban.push_str(if operator[i - 1] {
                " ditambah "
            } else {
                " dikurangi "
            });
            jawaban.push_str(&format!("{} {}", format_angka(s.nilai), s.nama));
        }
        jawaban.push_str(if *operator.last().unwrap() {
            " ditambah "
        } else {
            " dikurangi "
        });
        jawaban.push_str(&format!(
            "{} {} = {} {}, Bos.",
            format_angka(nilai),
            nama,
            format_angka(hasil),
            satuan_hasil.0
        ));
        return Kuantitas::Jawab(HasilHitung {
            nilai: hasil,
            jawaban,
        });
    }
    Kuantitas::BukanPola
}

/// Penjumlahan/pengurangan rantai kuantitas bersatuan
/// sekelompok: "<kuantitas> <satuan> ditambah/dikurangi
/// <kuantitas> <satuan> [ditambah/dikurangi ...] [berapa
/// <satuan hasil>]", dihitung kiri ke kanan. Kuantitas bisa
/// kata, digit, pecahan, atau bilangan campuran ("setengah
/// jam", "satu tiga perempat hektar", "dua ribu lima ratus
/// meter persegi") karena diurai parser ekspresi yang sama.
/// Hasil dalam satuan sesudah "berapa" bila disebut, selain
/// itu satuan suku pertama. Kelompok beda di suku mana pun
/// ("dua meter ditambah tiga kilogram ditambah empat
/// meter") ditolak, bukan dijawab, begitu pula kali/bagi
/// antar suku bersatuan. Wajib dicoba sebelum konversi:
/// konversi membaca satuan pertama dan terakhir saja, jadi
/// bentuk ini akan salah tafsir sebagai konversi biasa.
fn jawab_kuantitas(teks: &str) -> Kuantitas {
    let mut tokens = token(teks);
    while tokens
        .first()
        .is_some_and(|t| PENGISI_AWAL.contains(&t.as_str()))
    {
        tokens.remove(0);
    }
    while tokens
        .last()
        .is_some_and(|t| PENGISI_AKHIR.contains(&t.as_str()))
    {
        tokens.pop();
    }
    match urai_suku_rantai(&tokens, 0, &mut Vec::new(), &mut Vec::new()) {
        Kuantitas::BukanPola if tampak_rantai_gagal(&tokens) => Kuantitas::Tolak,
        hasil => hasil,
    }
}

/// Bentuk yang tampak rantai kuantitas tetapi gagal terurai
/// utuh: ada satuan sebelum operator tambah/kurang/kali/bagi
/// dan satuan lain sesudahnya ("dua jam ditambah kurang
/// lebih tiga puluh menit berapa menit", "2 jam kali ini
/// ditambah 30 menit berapa menit", "2 jam ditambah 30
/// berapa menit"). Bentuk itu ditolak total; menyerahkannya
/// ke konversi akan menjawab satuan pertama ke satuan
/// terakhir sambil mengabaikan suku di tengahnya. Operator
/// sebelum satuan pertama ("tambah dua jam berapa menit",
/// "dua tambah dua jam berapa menit") bukan rantai, jadi
/// tidak ikut ditolak.
fn tampak_rantai_gagal(tokens: &[String]) -> bool {
    let posisi_satuan: Vec<usize> = (0..tokens.len())
        .filter(|&i| urai_satuan_di(tokens, i).is_some())
        .collect();
    tokens.iter().enumerate().any(|(i, t)| {
        // Simbol garis miring dan bintang tidak ikut: garis
        // miring adalah bagian satuan kecepatan ("km/jam
        // berapa m/detik" konversi sah, bukan rantai gagal).
        let operator = operator_tambah_kurang(t).is_some()
            || matches!(t.as_str(), "kali" | "dikali" | "bagi" | "dibagi");
        operator && posisi_satuan.iter().any(|&s| s < i) && posisi_satuan.iter().any(|&s| s > i)
    })
}

/// Apakah teks tampak pertanyaan hitung.
pub fn tampak_hitung(teks: &str) -> bool {
    // Pertanyaan tanggal eksplisit ("17 Agustus 2027 hari
    // apa") tidak selalu memuat kata "berapa"; tanpa ini ia
    // tidak pernah sampai ke penafsir tanggal.
    if jawab_tanggal_jam(teks).is_some() {
        return true;
    }
    // Pertanyaan hari kerja ("hari kerja pertama bulan
    // Februari 2026 tanggal berapa", "5 hari kerja setelah
    // 30 Desember 2026") juga tidak selalu memuat kata
    // penanda hitung biasa.
    if jawab_hari_kerja(teks).is_some() {
        return true;
    }
    if jawab_tanggal(teks).is_some() {
        return true;
    }
    // Begitu pula pertanyaan waktu jam ("45 menit setelah
    // pukul 23.40", "jam 19.00 WIB sama dengan jam berapa
    // WIT") yang tidak selalu memuat kata "berapa".
    if jawab_waktu(teks).is_some() {
        return true;
    }
    // Ringkasan daftar angka ("median dari 9, 3, 7, 1, 5")
    // juga tidak selalu memuat kata penanda hitung biasa.
    if jawab_statistik(teks).is_some() {
        return true;
    }
    let lower = teks.to_ascii_lowercase();
    let tokens = token(teks);
    let ada_angka = tokens.iter().any(|t| {
        t.chars().next().is_some_and(|c| c.is_ascii_digit())
            || crate::bahasa::urai_angka_kata(std::slice::from_ref(t)).is_some()
    });
    if !ada_angka {
        return false;
    }
    // Pecahan kata: "tiga perempat", "tiga per empat" (bukan
    // "per hari": sesudah "per" wajib bilangan).
    let ada_pecahan = tokens.iter().enumerate().any(|(i, t)| {
        (t == "per"
            && tokens
                .get(i + 1)
                .is_some_and(|n| urai_angka_kata(std::slice::from_ref(n)).is_some()))
            || t.strip_prefix("per").is_some_and(|sisa| {
                !sisa.is_empty() && urai_angka_kata(&[sisa.to_string()]).is_some()
            })
    });
    lower.contains("berapa")
        || lower.contains("hitung")
        || lower.contains("persen")
        || lower.contains('%')
        || lower.contains("akar")
        || lower.contains("kuadrat")
        || lower.contains("kubik")
        || ada_pecahan
        || lower.contains("tambah")
        || lower.contains("kurang")
        || lower.contains("plus")
        || lower.contains("minus")
        || lower.contains("kali")
        || lower.contains("bagi")
        || lower.contains("pangkat")
        || tokens
            .iter()
            .any(|t| matches!(t.as_str(), "+" | "-" | "*" | "/" | "^" | "="))
        || konversi(teks).is_some()
}

/// Pemilik satu sebutan persen dalam kalimat diskon. Persen
/// cashback dan pajak disebut dalam kalimat yang sama cukup
/// sering, tetapi keduanya bukan potongan harga di kasir.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum JenisPersen {
    Diskon,
    Cashback,
    Pajak,
    // Kenaikan harga/persen lain: bukan potongan, dan harga
    // dasarnya ikut berubah sehingga tidak aman dihitung
    // sebagai diskon dari harga yang disebut.
    Lain,
}

#[derive(Debug, Clone, Copy)]
struct SebutanPersen {
    nilai: f64,
    awal: usize,
    akhir: usize,
    jenis: JenisPersen,
}

fn kata_diskon(kata: &str) -> bool {
    matches!(
        kata,
        "diskon" | "diskonnya" | "didiskon" | "potongan" | "potongannya"
    )
}

fn jenis_label(kata: &str) -> Option<JenisPersen> {
    match kata {
        "cashback" => Some(JenisPersen::Cashback),
        "pajak" | "pajaknya" | "ppn" => Some(JenisPersen::Pajak),
        "naik" | "kenaikan" | "meningkat" | "dinaikkan" | "bunga" => Some(JenisPersen::Lain),
        kata if kata_diskon(kata)
            || matches!(
                kata,
                "tambahan" | "ekstra" | "extra" | "voucher" | "kupon" | "rabat" | "promo"
            ) =>
        {
            Some(JenisPersen::Diskon)
        }
        _ => None,
    }
}

/// Tentukan pemilik sebutan persen dari label terdekatnya:
/// "cashback 20 persen", "20 persen pajak", "tambahan
/// 10 persen di kasir". Label yang menempel tepat sebelum
/// angka menang atas label sesudah kata persen, karena label
/// sesudahnya bisa membuka sebutan berikutnya ("cashback
/// 20 persen diskon 50 persen"). Pencarian ke belakang tidak
/// melewati sebutan persen sebelumnya.
fn jenis_sebutan(tokens: &[String], awal: usize, akhir: usize, batas: usize) -> JenisPersen {
    let mut sesudah = None;
    if let Some(kata) = tokens.get(akhir + 1) {
        if kata == "cash" && tokens.get(akhir + 2).is_some_and(|t| t == "back") {
            sesudah = Some(JenisPersen::Cashback);
        } else if matches!(kata.as_str(), "berupa" | "sebagai" | "untuk") {
            if let Some(berikut) = tokens.get(akhir + 2) {
                if berikut == "cash" && tokens.get(akhir + 3).is_some_and(|t| t == "back") {
                    sesudah = Some(JenisPersen::Cashback);
                } else {
                    sesudah = jenis_label(berikut);
                }
            }
        } else {
            sesudah = jenis_label(kata);
        }
    }
    let mulai = awal.saturating_sub(8).max(batas);
    let mut sebelum = None;
    let mut jarak_sebelum = usize::MAX;
    for pos in (mulai..awal).rev() {
        let jenis = if tokens[pos] == "back" && pos > 0 && tokens[pos - 1] == "cash" {
            Some(JenisPersen::Cashback)
        } else {
            jenis_label(&tokens[pos])
        };
        if let Some(jenis) = jenis {
            sebelum = Some(jenis);
            jarak_sebelum = awal - pos;
            break;
        }
    }
    if jarak_sebelum == 1 {
        if let Some(jenis) = sebelum {
            return jenis;
        }
    }
    if let Some(jenis) = sesudah {
        return jenis;
    }
    sebelum.unwrap_or(JenisPersen::Diskon)
}

/// Apakah celah antar dua sebutan persen menandakan tingkat
/// potongan berikutnya: "50 persen ditambah 20 persen",
/// "30 persen lalu 10 persen lagi", "dan tambahan 10 persen
/// di kasir", atau gaya promo rapat "50% 20%". Persen lain
/// yang berdiri sendiri ("diskon 20 persen, baterai tinggal
/// 80 persen") tidak ikut tertelan.
fn celah_bertingkat(celah: &[String]) -> bool {
    celah.is_empty()
        || celah.iter().any(|t| {
            kata_diskon(t)
                || matches!(
                    t.as_str(),
                    "+" | "plus"
                        | "ditambah"
                        | "tambah"
                        | "lalu"
                        | "kemudian"
                        | "disusul"
                        | "tambahan"
                        | "ekstra"
                        | "extra"
                        | "lagi"
                        | "bertingkat"
                        | "ganda"
                        | "voucher"
                        | "kupon"
                        | "rabat"
                        | "promo"
                        | "kasir"
                )
        })
        || celah
            .iter()
            .all(|t| matches!(t.as_str(), "dan" | "sama" | "juga" | "ada" | "serta"))
}

fn daftar_persen(nilai: &[f64], penghubung: &str) -> String {
    nilai
        .iter()
        .map(|v| format!("{} persen", format_angka(*v)))
        .collect::<Vec<_>>()
        .join(penghubung)
}

/// Kata penanda harga sebelum potongan: "harga awalnya",
/// "harga coret", "harga semula", dan kawan-kawannya.
fn kata_harga_awal(kata: &str) -> bool {
    matches!(
        kata,
        "awal"
            | "awalnya"
            | "asli"
            | "aslinya"
            | "normal"
            | "normalnya"
            | "coret"
            | "coretnya"
            | "semula"
            | "semulanya"
            | "asal"
            | "asalnya"
    )
}

/// Apakah kalimat menanyakan harga sebelum potongan, bukan
/// menyebutkannya sebagai data. "Harga awalnya berapa" dan
/// "berapa harga coretnya kalau bayar ..." adalah pertanyaan;
/// "harga awal 200 ribu diskon 20 persen bayar berapa" data,
/// karena angkanya langsung mengikuti frasa itu. Frasa
/// "sebelum diskon/potongan" diperlakukan sama.
fn minta_harga_awal(tokens: &[String]) -> bool {
    let ada_berapa = tokens.iter().any(|t| t == "berapa");
    for (i, t) in tokens.iter().enumerate() {
        if t == "sebelum"
            && tokens
                .get(i + 1)
                .is_some_and(|n| kata_diskon(n) || n == "dipotong")
        {
            let sesudah = i + 2;
            if tokens.get(sesudah).is_some_and(|n| n == "berapa") {
                return true;
            }
            let angka_menyusul = tokens
                .get(sesudah)
                .is_some_and(|_| urai_angka_kata(&tokens[sesudah..]).is_some());
            if ada_berapa
                && !angka_menyusul
                && (sesudah >= tokens.len() || (i > 0 && tokens[i - 1] == "harga"))
            {
                return true;
            }
            continue;
        }
        let penanda =
            kata_harga_awal(t) || (t == "sebelumnya" && i > 0 && tokens[i - 1] == "harga");
        if !penanda {
            continue;
        }
        // Angka tepat sesudah frasa berarti harga awalnya
        // disebut sebagai data, bukan ditanyakan.
        if tokens
            .get(i + 1)
            .is_some_and(|_| urai_angka_kata(&tokens[i + 1..]).is_some())
        {
            continue;
        }
        if tokens[i + 1..].iter().take(3).any(|n| n == "berapa") {
            return true;
        }
        let berikut = tokens.get(i + 1).map(String::as_str);
        if berikut.is_none() {
            return true;
        }
        if ada_berapa
            && matches!(
                berikut,
                Some("kalau" | "jika" | "bila" | "ya" | "dong" | "sih" | "nih")
            )
        {
            return true;
        }
    }
    false
}

/// Apakah harga awal disebut sebagai data (angka mengikuti
/// frasa harga awal atau frasa sebelum diskon). Bila begitu,
/// kalimatnya bentuk maju walaupun ada jumlah bayar sesudah
/// diskon, jadi jangan dibaca mundur.
fn harga_awal_disebut(tokens: &[String]) -> bool {
    tokens.iter().enumerate().any(|(i, t)| {
        let awal_frasa = if kata_harga_awal(t) {
            Some(i + 1)
        } else if t == "sebelum"
            && tokens
                .get(i + 1)
                .is_some_and(|n| kata_diskon(n) || n == "dipotong")
        {
            Some(i + 2)
        } else {
            None
        };
        awal_frasa.is_some_and(|pos| {
            tokens
                .get(pos)
                .is_some_and(|_| urai_angka_kata(&tokens[pos..]).is_some())
        })
    })
}

/// Apakah ada frasa sesudah/setelah diskon atau potongan:
/// "bayar 80 ribu setelah diskon 20 persen".
fn ada_sesudah_diskon(tokens: &[String]) -> bool {
    tokens.iter().enumerate().any(|(i, t)| {
        matches!(t.as_str(), "setelah" | "sesudah" | "usai")
            && tokens[i + 1..]
                .iter()
                .take(3)
                .any(|n| kata_diskon(n) || n == "dipotong")
    })
}

/// Cari angka kandidat yang terikat kata penanda di depannya,
/// misalnya jumlah bayar sesudah kata "bayar" atau potongan
/// nominal sesudah kata "potongan". Kata "berapa" di antara
/// penanda dan angka membatalkan ikatan ("bayar berapa dari
/// harga 200 ribu" menanyakan bayar, bukan menyebutkannya),
/// begitu pula angka kandidat lain di antaranya.
fn kandidat_terikat(
    tokens: &[String],
    kandidat: &[(usize, f64, usize)],
    penanda: &[&str],
    jarak_maks: usize,
) -> Option<(usize, f64)> {
    let mut terbaik: Option<(usize, usize, f64)> = None;
    for &(pos, nilai, _) in kandidat {
        let mulai = pos.saturating_sub(jarak_maks);
        for p in (mulai..pos).rev() {
            if tokens[p] == "berapa" {
                break;
            }
            if kandidat.iter().any(|&(kp, _, _)| kp > p && kp < pos) {
                break;
            }
            if penanda.contains(&tokens[p].as_str()) {
                let jarak = pos - p;
                if terbaik.is_none_or(|(j, _, _)| jarak < j) {
                    terbaik = Some((jarak, pos, nilai));
                }
                break;
            }
        }
    }
    terbaik.map(|(_, pos, nilai)| (pos, nilai))
}

/// Bulatkan hasil bagi yang nyaris bulat supaya tampil sebagai
/// rupiah utuh, bukan desimal panjang sisa galat biner.
fn rapikan(nilai: f64) -> f64 {
    let bulat = nilai.round();
    if (nilai - bulat).abs() <= (nilai.abs() * 1e-12).max(1e-9) {
        bulat
    } else {
        nilai
    }
}

/// Catatan cashback dan pajak untuk jawaban mundur. Cashback
/// dihitung dari jumlah bayar dan kembali sesudah pembayaran;
/// pajak/PPN bukan tingkat potongan.
fn catatan_cashback_pajak(bayar: f64, cashback: &[f64], pajak: &[f64], catatan: &mut Vec<String>) {
    if !cashback.is_empty() {
        let kembali: f64 = cashback.iter().map(|c| bayar * c / 100.0).sum();
        catatan.push(format!(
            "Cashback {} terpisah dan tidak ikut mengurangi harga bayar di kasir, kembali {} sesudah pembayaran",
            daftar_persen(cashback, " dan "),
            format_angka(rapikan(kembali))
        ));
    }
    if !pajak.is_empty() {
        catatan.push(format!(
            "Persen pajak/PPN {} tidak dihitung sebagai diskon",
            daftar_persen(pajak, " dan ")
        ));
    }
}

/// Gabung kalimat utama dan catatan, selalu ditutup gaya
/// jawaban yang ada.
fn tutup_jawaban(utama: String, catatan: &[String]) -> String {
    if catatan.is_empty() {
        format!("{utama}, Bos.")
    } else {
        format!("{utama}. {}, Bos.", catatan.join(". "))
    }
}

/// Pola harga diskon: "harga sejuta diskon dua puluh persen
/// bayar berapa", "potongan 15 persen dari harga 200 ribu",
/// dan bentuk bertingkat "harga 200 ribu diskon 50 persen
/// ditambah 20 persen". Tingkat berikutnya dihitung dari
/// harga yang sudah turun, jadi 50% + 20% efektifnya 60%,
/// bukan 70%. Cashback dan pajak yang ikut disebut tidak
/// mengurangi harga bayar di kasir. Bentuk mundurnya juga
/// dijawab: jumlah bayar sesudah diskon diketahui dan harga
/// awalnya ditanyakan, termasuk potongan nominal tanpa
/// persen.
fn jawab_diskon(teks: &str) -> Option<HasilHitung> {
    let tokens = token(teks);
    if !tokens.iter().any(|t| kata_diskon(t)) {
        return None;
    }
    // Semua sebutan persen berangka, termasuk persen dieja
    // kata dan koma desimal ("dua belas koma lima persen",
    // "12,5%"). Frasa angka terpanjang yang berakhir tepat
    // sebelum kata persen yang dipakai, dan nilainya tidak
    // dipotong di 100 supaya kelebihan diskon bisa
    // dijelaskan, bukan disembunyikan.
    let mut sebutan: Vec<SebutanPersen> = Vec::new();
    for (i, t) in tokens.iter().enumerate() {
        if !matches!(t.as_str(), "%" | "persen" | "percent") {
            continue;
        }
        for mundur in (1..=8usize).rev() {
            if i < mundur {
                continue;
            }
            if let Some((nilai, terpakai)) = urai_angka_kata(&tokens[i - mundur..i]) {
                if terpakai == mundur {
                    sebutan.push(SebutanPersen {
                        nilai,
                        awal: i - mundur,
                        akhir: i,
                        jenis: JenisPersen::Diskon,
                    });
                    break;
                }
            }
        }
    }
    // Bentuk lisan tanpa kata persen: "diskon setengah",
    // "potongan seperempat", "diskon penuh". "Setengah juta"
    // adalah harga dan "setengah persen" adalah 0,5 persen,
    // keduanya bukan bentuk ini. Bentuk ini juga gugur bila
    // angka persennya disebut sesudahnya ("diskon maksimal
    // 50 persen" tingkatnya 50, bukan 100 ditambah 50).
    for (i, t) in tokens.iter().enumerate() {
        let berikut = tokens.get(i + 1).map(String::as_str);
        let nilai = match t.as_str() {
            "setengah" | "seperempat"
                if !matches!(
                    berikut,
                    Some(
                        "%" | "persen"
                            | "percent"
                            | "ribu"
                            | "juta"
                            | "miliar"
                            | "milyar"
                            | "triliun"
                    )
                ) =>
            {
                let sebelum_angka = i > 0
                    && (urai_angka_kata(&tokens[i - 1..i]).is_some()
                        || matches!(tokens[i - 1].as_str(), "puluh" | "belas" | "ratus"));
                let ada_konteks = tokens[i.saturating_sub(3)..i].iter().any(|k| {
                    kata_diskon(k)
                        || matches!(
                            k.as_str(),
                            "tambahan"
                                | "ekstra"
                                | "extra"
                                | "lalu"
                                | "plus"
                                | "ditambah"
                                | "kemudian"
                                | "disusul"
                                | "+"
                        )
                }) || matches!(berikut, Some("lagi"))
                    || berikut.is_some_and(kata_diskon);
                if sebelum_angka || !ada_konteks {
                    continue;
                }
                if t == "setengah" {
                    50.0
                } else {
                    25.0
                }
            }
            "penuh" | "full" | "maksimal"
                if tokens[i.saturating_sub(2)..i]
                    .iter()
                    .any(|k| kata_diskon(k)) =>
            {
                100.0
            }
            _ => continue,
        };
        if sebutan
            .iter()
            .any(|s| (s.awal <= i && i <= s.akhir) || (s.awal > i && s.awal <= i + 3))
        {
            continue;
        }
        sebutan.push(SebutanPersen {
            nilai,
            awal: i,
            akhir: i,
            jenis: JenisPersen::Diskon,
        });
    }
    sebutan.sort_by_key(|s| s.awal);
    let mut batas = 0usize;
    for s in &mut sebutan {
        s.jenis = jenis_sebutan(&tokens, s.awal, s.akhir, batas);
        batas = s.akhir + 1;
    }
    // Pisahkan tingkat diskon dari cashback dan pajak.
    // Tingkat pertama wajib berkonteks diskon (atau satu-
    // satunya persen, seperti perilaku lama); tingkat
    // berikutnya wajib terhubung sebagai potongan lanjutan.
    let mut tingkat: Vec<f64> = Vec::new();
    let mut cashback: Vec<f64> = Vec::new();
    let mut pajak: Vec<f64> = Vec::new();
    for (idx, s) in sebutan.iter().enumerate() {
        match s.jenis {
            JenisPersen::Cashback => cashback.push(s.nilai),
            JenisPersen::Pajak => pajak.push(s.nilai),
            JenisPersen::Lain => return None,
            JenisPersen::Diskon => {
                let celah_awal = if idx == 0 {
                    0
                } else {
                    sebutan[idx - 1].akhir + 1
                };
                let celah = &tokens[celah_awal..s.awal];
                let diterima = if tingkat.is_empty() {
                    celah.iter().any(|t| {
                        kata_diskon(t)
                            || matches!(
                                t.as_str(),
                                "tambahan"
                                    | "ekstra"
                                    | "extra"
                                    | "voucher"
                                    | "kupon"
                                    | "rabat"
                                    | "promo"
                            )
                    }) || tokens[(s.akhir + 1).min(tokens.len())..]
                        .iter()
                        .take(3)
                        .any(|t| kata_diskon(t))
                        || sebutan.len() == 1
                        || ((!cashback.is_empty() || !pajak.is_empty()) && celah_bertingkat(celah))
                } else {
                    celah_bertingkat(celah)
                };
                if diterima {
                    tingkat.push(s.nilai);
                }
            }
        }
    }
    // Angka yang bukan nilai persen. Angka milik sebutan
    // persen mana pun (termasuk cashback dan pajak) tidak
    // pernah jadi harga maupun jumlah bayar.
    let mut kandidat: Vec<(usize, f64, usize)> = Vec::new();
    let mut i = 0usize;
    while i < tokens.len() {
        if sebutan.iter().any(|s| s.awal <= i && i <= s.akhir) {
            i += 1;
            continue;
        }
        if let Some((v, used)) = urai_angka_kata(&tokens[i..]) {
            let sesudah = tokens.get(i + used).map(String::as_str);
            if !matches!(sesudah, Some("persen") | Some("%") | Some("percent")) {
                kandidat.push((i, v, used));
            }
            i += used.max(1);
        } else {
            i += 1;
        }
    }
    let minta_awal = minta_harga_awal(&tokens);
    let bayar_jelas = kandidat_terikat(
        &tokens,
        &kandidat,
        &[
            "bayar",
            "bayarnya",
            "dibayar",
            "membayar",
            "pembayaran",
            "kasir",
        ],
        6,
    );
    if tingkat.is_empty() {
        // Potongan nominal tanpa persen: "dapat potongan
        // 20 ribu bayar 80 ribu harga awalnya berapa" berarti
        // harga awalnya jumlah bayar ditambah potongannya.
        let nominal = kandidat_terikat(
            &tokens,
            &kandidat,
            &[
                "potongan",
                "potongannya",
                "diskon",
                "diskonnya",
                "didiskon",
                "dikurangi",
                "pengurangan",
            ],
            4,
        )
        .or_else(|| {
            kandidat
                .iter()
                .find(|&&(pos, _, used)| {
                    tokens[pos + used..]
                        .iter()
                        .take(2)
                        .any(|t| matches!(t.as_str(), "potongannya" | "diskonnya"))
                })
                .map(|&(pos, nilai, _)| (pos, nilai))
        });
        if let (Some((pos_bayar, bayar)), Some((pos_nominal, potongan))) = (bayar_jelas, nominal) {
            let ada_berapa = tokens.iter().any(|t| t == "berapa");
            if pos_bayar != pos_nominal && (minta_awal || ada_berapa) {
                let awal = rapikan(bayar + potongan);
                let mut catatan = Vec::new();
                catatan_cashback_pajak(bayar, &cashback, &pajak, &mut catatan);
                let utama = format!(
                    "Bayar {} sesudah potongan {}, jadi harga awalnya {}",
                    format_angka(bayar),
                    format_angka(potongan),
                    format_angka(awal)
                );
                return Some(HasilHitung {
                    nilai: awal,
                    jawaban: tutup_jawaban(utama, &catatan),
                });
            }
        }
        return None;
    }
    // Bentuk mundur: jumlah bayar sesudah diskon diketahui dan
    // harga awalnya yang ditanyakan, jadi harga awal adalah
    // jumlah bayar dibagi faktor sisa tiap tingkat. Penanda
    // mundurnya pertanyaan harga awal/asli/normal/coret/
    // sebelum diskon, atau jumlah bayar yang disebut sesudah
    // frasa setelah/sesudah diskon tanpa harga awal sebagai
    // data. Bentuk maju lama tidak berubah: "harga 200 ribu
    // diskon 20 persen bayar berapa" tidak punya jumlah bayar
    // yang disebut, jadi tetap dihitung maju di bawah.
    let bayar_terikat = bayar_jelas
        .or_else(|| kandidat_terikat(&tokens, &kandidat, &["jadi", "jadinya", "menjadi"], 4));
    let bayar_mundur: Option<(Option<usize>, f64)> = if minta_awal {
        match bayar_terikat {
            Some((pos, nilai)) => Some((Some(pos), nilai)),
            None if kandidat.len() == 1 => Some((Some(kandidat[0].0), kandidat[0].1)),
            None if kandidat.is_empty() && tokens.iter().any(|t| t == "gratis") => {
                Some((None, 0.0))
            }
            None => {
                // Sisa kandidat sesudah membuang angka yang
                // terikat potongan nominal atau cashback;
                // bila tinggal satu, itulah jumlah bayarnya.
                let terikat_lain: Vec<usize> = [
                    kandidat_terikat(
                        &tokens,
                        &kandidat,
                        &["potongan", "potongannya", "diskon", "diskonnya"],
                        4,
                    ),
                    kandidat_terikat(&tokens, &kandidat, &["cashback"], 4),
                ]
                .into_iter()
                .flatten()
                .map(|(pos, _)| pos)
                .collect();
                let sisa: Vec<&(usize, f64, usize)> = kandidat
                    .iter()
                    .filter(|&&(pos, _, _)| !terikat_lain.contains(&pos))
                    .collect();
                if sisa.len() == 1 {
                    Some((Some(sisa[0].0), sisa[0].1))
                } else {
                    None
                }
            }
        }
    } else if ada_sesudah_diskon(&tokens) && !harga_awal_disebut(&tokens) {
        bayar_jelas.map(|(pos, nilai)| (Some(pos), nilai))
    } else {
        None
    };
    // "diskon hingga 50 persen" adalah batas atas promo,
    // bukan potongan pasti.
    let ada_hingga = sebutan
        .iter()
        .filter(|s| s.jenis == JenisPersen::Diskon)
        .any(|s| {
            tokens[s.awal.saturating_sub(4)..s.awal]
                .iter()
                .any(|t| t == "hingga" || t == "sampai")
        });
    if let Some((pos_bayar, bayar)) = bayar_mundur {
        // Potongan nominal yang ikut disebut di samping
        // tingkat persen dihitung sesudah diskon persennya,
        // dan urutan itu dinyatakan di jawaban.
        let nominal = kandidat_terikat(
            &tokens,
            &kandidat,
            &[
                "potongan",
                "potongannya",
                "diskon",
                "diskonnya",
                "didiskon",
                "dikurangi",
                "pengurangan",
            ],
            4,
        )
        .filter(|&(pos, _)| Some(pos) != pos_bayar)
        .map(|(_, nilai)| nilai);
        let faktor_mundur: f64 = tingkat.iter().map(|d| (1.0 - d / 100.0).max(0.0)).product();
        let efektif_mundur = (1.0 - faktor_mundur) * 100.0;
        let frasa_diskon = if tingkat.len() == 1 {
            if ada_hingga {
                format!("diskon hingga {} persen", format_angka(tingkat[0]))
            } else {
                format!("diskon {} persen", format_angka(tingkat[0]))
            }
        } else if ada_hingga {
            format!(
                "diskon bertingkat hingga {} (total efektifnya {} persen)",
                daftar_persen(&tingkat, " lalu "),
                format_angka(rapikan(efektif_mundur))
            )
        } else {
            format!(
                "diskon bertingkat {} (total efektifnya {} persen)",
                daftar_persen(&tingkat, " lalu "),
                format_angka(rapikan(efektif_mundur))
            )
        };
        let mut catatan: Vec<String> = Vec::new();
        let lebih: Vec<f64> = tingkat.iter().copied().filter(|d| *d > 100.0).collect();
        if tingkat.iter().any(|d| *d >= 100.0) {
            // Potongan penuh membuat bayar nol berapa pun
            // harga awalnya, jadi bayar nol tidak menentukan
            // satu harga awal dan bayar di atas nol tidak
            // cocok dengan potongan penuh itu.
            if !lebih.is_empty() {
                let kelebihan: Vec<f64> = lebih.iter().map(|d| d - 100.0).collect();
                catatan.push(format!(
                    "Tingkat {} melebihi harga penuh dengan kelebihan {}, dan kelebihan itu tidak membuat harga awalnya negatif",
                    daftar_persen(&lebih, " dan "),
                    daftar_persen(&kelebihan, " dan ")
                ));
            }
            catatan_cashback_pajak(bayar, &cashback, &pajak, &mut catatan);
            let utama = if bayar == 0.0 && nominal.is_none_or(|n| n == 0.0) {
                format!(
                    "Bayar {} setelah {}, harga awal tidak bisa ditentukan dari bayar nol karena harga awal berapa pun jadi gratis",
                    format_angka(bayar),
                    frasa_diskon
                )
            } else {
                format!(
                    "Bayar {} setelah {} tidak cocok dengan potongan penuh karena bayarnya seharusnya 0, jadi harga awal tidak bisa ditentukan dari angka bayar itu",
                    format_angka(bayar),
                    frasa_diskon
                )
            };
            return Some(HasilHitung {
                nilai: 0.0,
                jawaban: tutup_jawaban(utama, &catatan),
            });
        }
        let awal = rapikan((bayar + nominal.unwrap_or(0.0)) / faktor_mundur);
        if ada_hingga {
            catatan.push(
                "Itu skenario potongan maksimum, karena kata hingga berarti potongan sebenarnya belum pasti dan harga awal sebenarnya bisa lebih rendah"
                    .to_string(),
            );
        }
        catatan_cashback_pajak(bayar, &cashback, &pajak, &mut catatan);
        let utama = match nominal {
            Some(potongan) => format!(
                "Bayar {} setelah {} dan potongan nominal {} yang dihitung sesudah diskon persennya, jadi harga awalnya {}",
                format_angka(bayar),
                frasa_diskon,
                format_angka(potongan),
                format_angka(awal)
            ),
            None => format!(
                "Bayar {} setelah {}, jadi harga awalnya {}",
                format_angka(bayar),
                frasa_diskon,
                format_angka(awal)
            ),
        };
        return Some(HasilHitung {
            nilai: awal,
            jawaban: tutup_jawaban(utama, &catatan),
        });
    }
    // Harga bentuk maju = angka terdekat kata "harga" bila
    // disebut, selain itu angka non-persen terbesar, seperti
    // sebelumnya.
    let posisi_harga = tokens.iter().position(|t| t == "harga");
    let harga = match posisi_harga {
        Some(ph) => kandidat
            .iter()
            .min_by_key(|(pos, _, _)| pos.abs_diff(ph))
            .map(|(_, v, _)| *v),
        None => kandidat
            .iter()
            .map(|(_, v, _)| *v)
            .fold(None::<f64>, |h, v| Some(h.map_or(v, |h| h.max(v)))),
    };
    // Faktor bayar per tingkat; tingkat 100 persen ke atas
    // membuat harga gratis, tidak pernah negatif.
    let faktor: f64 = tingkat.iter().map(|d| (1.0 - d / 100.0).max(0.0)).product();
    let efektif = (1.0 - faktor) * 100.0;
    let jumlah_naif: f64 = tingkat.iter().sum();
    let mut catatan: Vec<String> = Vec::new();
    let lebih: Vec<f64> = tingkat.iter().copied().filter(|d| *d > 100.0).collect();
    if !lebih.is_empty() {
        let kelebihan: Vec<f64> = lebih.iter().map(|d| d - 100.0).collect();
        catatan.push(format!(
            "Tingkat {} melebihi harga penuh, jadi potongannya dibatasi sampai gratis dan kelebihan {} tidak menjadi uang kembali kecuali syarat promo menyebut cashback terpisah.",
            daftar_persen(&lebih, " dan "),
            daftar_persen(&kelebihan, " dan ")
        ));
    } else if tingkat.len() > 1 && tingkat.contains(&100.0) {
        catatan.push(
            "Harga sudah gratis pada tingkat 100 persen, tingkat berikutnya tidak mengurangi lagi."
                .to_string(),
        );
    }
    // Diskon hingga adalah batas atas promo, bukan potongan
    // pasti; hitungan maju di atas skenario maksimumnya.
    if ada_hingga {
        catatan.push(
            "Kata hingga berarti itu potongan maksimumnya, jadi angka di atas skenario paling murah, bukan yang pasti didapat."
                .to_string(),
        );
    }
    if !pajak.is_empty() {
        catatan.push(format!(
            "Persen pajak/PPN {} tidak dihitung sebagai diskon.",
            daftar_persen(&pajak, " dan ")
        ));
    }
    let gabung = |utama: String, catatan: &[String]| {
        if catatan.is_empty() {
            utama
        } else {
            format!("{} {}", utama, catatan.join(" "))
        }
    };
    let Some(harga) = harga else {
        // Tanpa harga, pertanyaan total persen bertingkat
        // dijawab persen efektifnya. Diskon tunggal tanpa
        // harga tetap tidak dijawab, seperti sebelumnya.
        if tingkat.len() < 2 {
            return None;
        }
        if !cashback.is_empty() {
            catatan.push(format!(
                "Cashback {} terpisah dan tidak ikut total diskon.",
                daftar_persen(&cashback, " dan ")
            ));
        }
        let utama = if (jumlah_naif - efektif).abs() > 1e-9 {
            format!(
                "Diskon bertingkat {} total efektifnya {} persen, bukan {} persen, Bos. Tingkat berikutnya dihitung dari harga yang sudah turun.",
                daftar_persen(&tingkat, " lalu "),
                format_angka(efektif),
                format_angka(jumlah_naif)
            )
        } else {
            format!(
                "Diskon bertingkat {} total efektifnya {} persen, Bos. Tingkat berikutnya dihitung dari harga yang sudah turun.",
                daftar_persen(&tingkat, " lalu "),
                format_angka(efektif)
            )
        };
        return Some(HasilHitung {
            nilai: efektif,
            jawaban: gabung(utama, &catatan),
        });
    };
    let bayar = harga * faktor;
    if !cashback.is_empty() {
        let kembali: f64 = cashback.iter().map(|c| bayar * c / 100.0).sum();
        catatan.push(format!(
            "Cashback {} dihitung terpisah dari harga bayar, kembali {} sesudah pembayaran, bukan potongan di kasir.",
            daftar_persen(&cashback, " dan "),
            format_angka(kembali)
        ));
    }
    let utama = if tingkat.len() == 1 {
        format!(
            "Harga {} diskon {} persen, bayarnya {}, Bos.",
            format_angka(harga),
            format_angka(tingkat[0]),
            format_angka(bayar)
        )
    } else if (jumlah_naif - efektif).abs() > 1e-9 {
        format!(
            "Harga {} diskon bertingkat {}, total efektifnya {} persen, bukan {} persen, bayarnya {}, Bos.",
            format_angka(harga),
            daftar_persen(&tingkat, " lalu "),
            format_angka(efektif),
            format_angka(jumlah_naif),
            format_angka(bayar)
        )
    } else {
        format!(
            "Harga {} diskon bertingkat {}, total efektifnya {} persen, bayarnya {}, Bos.",
            format_angka(harga),
            daftar_persen(&tingkat, " lalu "),
            format_angka(efektif),
            format_angka(bayar)
        )
    };
    Some(HasilHitung {
        nilai: bayar,
        jawaban: gabung(utama, &catatan),
    })
}

/// Penalaran tanggal Bahasa Indonesia: selisih hari dua
/// tanggal, tanggal digeser sekian hari, hari apa suatu
/// tanggal, dan umur dari tanggal lahir ke tanggal acuan.
/// Seluruhnya aritmetika sipil murni (algoritme hari-sipil
/// Howard Hinnant), tanpa jam sistem: tanggal yang tidak
/// disebut eksplisit tidak ditebak, jadi "hari ini tanggal
/// berapa" dan "hari apa ini" tetap milik rute lama.
///
/// Polanya sengaja ketat. Tanggal wajib berbentuk hari
/// (digit atau dieja) + nama bulan lengkap + tahun empat
/// digit, dan sisa kalimat di luar pola hanya boleh kata
/// tanya/pengisi yang dikenal. Kalimat lain yang kebetulan
/// memuat tanggal ("jadwalkan rapat 17 Agustus 2027",
/// "ingatkan saya 7 hari setelah 1 Januari 2027") tidak
/// ditelan di sini. Tanggal mustahil (29 Februari tahun
/// bukan kabisat, 31 April, 32 Januari) dinyatakan tidak
/// ada beserta alasannya, bukan dijawab seolah sah.
const NAMA_BULAN: [&str; 12] = [
    "Januari",
    "Februari",
    "Maret",
    "April",
    "Mei",
    "Juni",
    "Juli",
    "Agustus",
    "September",
    "Oktober",
    "November",
    "Desember",
];

const BULAN_KATA: [&str; 12] = [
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
];

/// Nama hari mulai Minggu; indeks dari nomor hari di bawah.
const NAMA_HARI: [&str; 7] = [
    "Minggu", "Senin", "Selasa", "Rabu", "Kamis", "Jumat", "Sabtu",
];

/// Satu sebutan tanggal dalam kalimat, termasuk yang mustahil
/// (hari 32, 29 Februari bukan kabisat): kesahihannya dinilai
/// terpisah supaya bisa dijelaskan, bukan dibuang diam-diam.
/// `awal`/`akhir` adalah rentang tokennya (akhir eksklusif).
#[derive(Debug, Clone, Copy)]
struct Tanggal {
    hari: i64,
    bulan: u32,
    tahun: i64,
    awal: usize,
    akhir: usize,
}

fn tahun_kabisat(tahun: i64) -> bool {
    tahun % 4 == 0 && (tahun % 100 != 0 || tahun % 400 == 0)
}

fn panjang_bulan(bulan: u32, tahun: i64) -> i64 {
    match bulan {
        1 | 3 | 5 | 7 | 8 | 10 | 12 => 31,
        4 | 6 | 9 | 11 => 30,
        2 => {
            if tahun_kabisat(tahun) {
                29
            } else {
                28
            }
        }
        _ => 0,
    }
}

/// Nomor hari sejak 1 Januari 1970 untuk tanggal sipil
/// (days_from_civil gaya Hinnant). Hanya dipanggil untuk
/// tanggal sah.
fn nomor_hari_sipil(tahun: i64, bulan: u32, hari: i64) -> i64 {
    let y = if bulan <= 2 { tahun - 1 } else { tahun };
    let era = if y >= 0 { y } else { y - 399 } / 400;
    let yoe = y - era * 400;
    let mp = if bulan > 2 {
        i64::from(bulan) - 3
    } else {
        i64::from(bulan) + 9
    };
    let doy = (153 * mp + 2) / 5 + hari - 1;
    let doe = yoe * 365 + yoe / 4 - yoe / 100 + doy;
    era * 146_097 + doe - 719_468
}

/// Kebalikan `nomor_hari_sipil`: (tahun, bulan, hari).
fn sipil_dari_nomor_hari(nomor: i64) -> (i64, u32, i64) {
    let z = nomor + 719_468;
    let era = if z >= 0 { z } else { z - 146_096 } / 146_097;
    let doe = (z - era * 146_097) as u64;
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let y = yoe as i64 + era * 400;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let hari = (doy - (153 * mp + 2) / 5 + 1) as i64;
    let bulan = if mp < 10 { mp + 3 } else { mp - 9 } as u32;
    (if bulan <= 2 { y + 1 } else { y }, bulan, hari)
}

/// Nama hari dari nomor hari: 1 Januari 1970 (nomor 0) Kamis.
fn nama_hari(nomor: i64) -> &'static str {
    NAMA_HARI[(nomor + 4).rem_euclid(7) as usize]
}

impl Tanggal {
    fn sebutan(&self) -> String {
        format!(
            "{} {} {}",
            self.hari,
            NAMA_BULAN[(self.bulan - 1) as usize],
            self.tahun
        )
    }

    /// Alasan tanggal ini tidak ada, atau None bila sah.
    fn alasan_tidak_sah(&self) -> Option<String> {
        if self.hari < 1 {
            return Some("penanggalan mulai dari tanggal 1".to_string());
        }
        let maks = panjang_bulan(self.bulan, self.tahun);
        if self.hari <= maks {
            return None;
        }
        if self.bulan == 2 && self.hari == 29 {
            Some(format!(
                "{} bukan tahun kabisat, jadi Februari {} hanya 28 hari",
                self.tahun, self.tahun
            ))
        } else {
            Some(format!(
                "{} {} hanya {} hari",
                NAMA_BULAN[(self.bulan - 1) as usize],
                self.tahun,
                maks
            ))
        }
    }

    fn nomor_hari(&self) -> i64 {
        nomor_hari_sipil(self.tahun, self.bulan, self.hari)
    }
}

fn hasil_tanggal_tidak_sah(tanggal: &Tanggal) -> HasilHitung {
    let alasan = tanggal
        .alasan_tidak_sah()
        .unwrap_or_else(|| "tanggalnya tidak sah".to_string());
    HasilHitung {
        nilai: 0.0,
        jawaban: format!("{} tidak ada, Bos: {}.", tanggal.sebutan(), alasan),
    }
}

/// Semua sebutan tanggal dalam token, berurutan dan tidak
/// tumpang tindih. Hari boleh digit ("17") atau dieja
/// ("tujuh belas"); tahun wajib empat digit.
fn cari_tanggal(tokens: &[String]) -> Vec<Tanggal> {
    let mut hasil = Vec::new();
    let mut i = 0usize;
    while i < tokens.len() {
        let t = tokens[i].as_str();
        let hari_dan_pakai =
            if !t.is_empty() && t.len() <= 3 && t.chars().all(|c| c.is_ascii_digit()) {
                t.parse::<i64>().ok().map(|v| (v, 1usize))
            } else if t.chars().next().is_some_and(|c| c.is_ascii_alphabetic()) {
                urai_angka_kata(&tokens[i..]).and_then(|(v, pakai)| {
                    if v == v.trunc() && (0.0..=999.0).contains(&v) {
                        Some((v as i64, pakai))
                    } else {
                        None
                    }
                })
            } else {
                None
            };
        let tanggal = hari_dan_pakai.and_then(|(hari, pakai)| {
            let bulan = tokens
                .get(i + pakai)
                .and_then(|kata| BULAN_KATA.iter().position(|b| b == kata))
                .map(|posisi| posisi as u32 + 1)?;
            let tahun_token = tokens.get(i + pakai + 1)?;
            if tahun_token.len() != 4 || !tahun_token.chars().all(|c| c.is_ascii_digit()) {
                return None;
            }
            let tahun = tahun_token.parse::<i64>().ok()?;
            if tahun < 1000 {
                return None;
            }
            Some(Tanggal {
                hari,
                bulan,
                tahun,
                awal: i,
                akhir: i + pakai + 2,
            })
        });
        match tanggal {
            Some(tanggal) => {
                i = tanggal.akhir;
                hasil.push(tanggal);
            }
            None => i += 1,
        }
    }
    hasil
}

/// Kata yang boleh tersisa di luar pola tanggal: kata tanya,
/// kata pola itu sendiri, dan pengisi sopan. Kata lain apa
/// pun berarti kalimatnya bukan pertanyaan tanggal murni.
const SISA_IZIN: &[&str] = &[
    "berapa",
    "apa",
    "apakah",
    "kapan",
    "hari",
    "tanggal",
    "selisih",
    "jarak",
    "antara",
    "dari",
    "sampai",
    "hingga",
    "ke",
    "dan",
    "lahir",
    "umur",
    "usia",
    "pada",
    "setelah",
    "sesudah",
    "sebelum",
    "ditambah",
    "ditambahkan",
    "dikurang",
    "dikurangi",
    "dikurangkan",
    "tambah",
    "kurang",
    "plus",
    "minus",
    "kalau",
    "jika",
    "bila",
    "itu",
    "ini",
    "tolong",
    "semar",
    "bos",
    "dong",
    "ya",
    "sih",
    "nih",
    "deh",
    "coba",
    "hitung",
    "hitungkan",
    "hitunglah",
    "jadi",
    "adalah",
    "hasilnya",
    "hasil",
    "jawabannya",
    "jawaban",
    "lagi",
    "saya",
    "aku",
    "sekarang",
    "kini",
    "tahun",
    "ada",
    "sah",
    "valid",
    "benar",
    "betul",
    "jatuh",
    "tepatnya",
    "kira",
    "tepat",
    "ulang",
    "lama",
];

/// Apakah semua token di luar rentang `terpakai` termasuk
/// kata sisa yang diizinkan.
fn sisa_bersih(tokens: &[String], terpakai: &[(usize, usize)]) -> bool {
    tokens.iter().enumerate().all(|(i, t)| {
        terpakai.iter().any(|&(awal, akhir)| i >= awal && i < akhir)
            || SISA_IZIN.contains(&t.as_str())
    })
}

/// Bilangan bulat tak negatif yang berakhir tepat di token
/// `akhir` (eksklusif), digit atau dieja: "45 hari",
/// "tujuh belas hari". Mengembalikan (nilai, token awal).
/// Bentuk terpanjang yang cocok menang.
fn bilangan_berakhir_di(tokens: &[String], akhir: usize) -> Option<(i64, usize)> {
    let mulai_paling_awal = akhir.saturating_sub(8);
    for awal in mulai_paling_awal..akhir {
        if let Some((v, pakai)) = urai_angka_kata(&tokens[awal..akhir]) {
            if awal + pakai == akhir && v == v.trunc() && (0.0..=3_650_000.0).contains(&v) {
                return Some((v as i64, awal));
            }
        }
    }
    None
}

/// Bilangan bulat tak negatif mulai di token `awal`.
fn bilangan_mulai_di(tokens: &[String], awal: usize) -> Option<(i64, usize)> {
    let (v, pakai) = urai_angka_kata(tokens.get(awal..)?)?;
    if v == v.trunc() && (0.0..=3_650_000.0).contains(&v) {
        Some((v as i64, pakai))
    } else {
        None
    }
}

/// Nomor hari ulang tahun ke-`tahun - lahir.tahun` dari
/// tanggal lahir. Lahir 29 Februari: pada tahun bukan
/// kabisat ulang tahunnya dihitung 1 Maret.
fn nomor_ulang_tahun(lahir: &Tanggal, tahun: i64) -> i64 {
    if lahir.bulan == 2 && lahir.hari == 29 && !tahun_kabisat(tahun) {
        nomor_hari_sipil(tahun, 3, 1)
    } else {
        nomor_hari_sipil(tahun, lahir.bulan, lahir.hari)
    }
}

/// Nomor hari sesudah `jangkar` digeser `bulan` bulan;
/// hari di-clamp ke panjang bulan tujuan (31 Januari
/// + 1 bulan = 28/29 Februari).
fn nomor_tambah_bulan(jangkar: (i64, u32, i64), bulan: i64) -> i64 {
    let total = jangkar.0 * 12 + i64::from(jangkar.1 - 1) + bulan;
    let tahun = total.div_euclid(12);
    let bulan_tujuan = (total.rem_euclid(12) + 1) as u32;
    let hari = jangkar.2.min(panjang_bulan(bulan_tujuan, tahun));
    nomor_hari_sipil(tahun, bulan_tujuan, hari)
}

fn jawab_umur(tokens: &[String], tanggal: &[Tanggal]) -> Option<HasilHitung> {
    let posisi_lahir = tokens.iter().position(|t| t == "lahir")?;
    if !tokens.iter().any(|t| t == "umur" || t == "usia") {
        return None;
    }
    // Tanggal lahir adalah tanggal pertama sesudah kata
    // "lahir"; tanggal satunya adalah acuan, di mana pun
    // letaknya ("umur pada X bila lahir Y" ikut terbaca).
    let lahir = *tanggal.iter().find(|t| t.awal > posisi_lahir)?;
    let acuan = *tanggal.iter().find(|t| t.awal != lahir.awal)?;
    let terpakai = [(lahir.awal, lahir.akhir), (acuan.awal, acuan.akhir)];
    if !sisa_bersih(tokens, &terpakai) {
        return None;
    }
    if lahir.alasan_tidak_sah().is_some() {
        return Some(hasil_tanggal_tidak_sah(&lahir));
    }
    if acuan.alasan_tidak_sah().is_some() {
        return Some(hasil_tanggal_tidak_sah(&acuan));
    }
    let total_hari = acuan.nomor_hari() - lahir.nomor_hari();
    if total_hari < 0 {
        return Some(HasilHitung {
            nilai: 0.0,
            jawaban: format!(
                "Tanggal acuan {} masih sebelum tanggal lahir {}, Bos: selisihnya {} hari sebelum lahir, jadi umurnya belum mulai.",
                acuan.sebutan(),
                lahir.sebutan(),
                format_angka((-total_hari) as f64)
            ),
        });
    }
    let mut tahun_penuh = acuan.tahun - lahir.tahun;
    if nomor_ulang_tahun(&lahir, acuan.tahun) > acuan.nomor_hari() {
        tahun_penuh -= 1;
    }
    let tahun_jangkar = lahir.tahun + tahun_penuh;
    let jangkar = if lahir.bulan == 2 && lahir.hari == 29 && !tahun_kabisat(tahun_jangkar) {
        (tahun_jangkar, 3, 1)
    } else {
        (tahun_jangkar, lahir.bulan, lahir.hari)
    };
    let mut bulan_penuh = 0i64;
    while bulan_penuh < 11 && nomor_tambah_bulan(jangkar, bulan_penuh + 1) <= acuan.nomor_hari() {
        bulan_penuh += 1;
    }
    let hari_sisa = acuan.nomor_hari() - nomor_tambah_bulan(jangkar, bulan_penuh);
    let mut bagian = vec![format!("{} tahun", format_angka(tahun_penuh as f64))];
    if bulan_penuh > 0 {
        bagian.push(format!("{bulan_penuh} bulan"));
    }
    if hari_sisa > 0 {
        bagian.push(format!("{hari_sisa} hari"));
    }
    Some(HasilHitung {
        nilai: tahun_penuh as f64,
        jawaban: format!(
            "Lahir {}, pada {} umurnya {} (total {} hari), Bos.",
            lahir.sebutan(),
            acuan.sebutan(),
            bagian.join(" "),
            format_angka(total_hari as f64)
        ),
    })
}

fn jawab_selisih_hari(tokens: &[String], tanggal: &[Tanggal]) -> Option<HasilHitung> {
    let ada = |kata: &str| tokens.iter().any(|t| t == kata);
    if !(ada("selisih") || ada("jarak") || (ada("berapa") && (ada("hari") || ada("lama")))) {
        return None;
    }
    let (a, b) = (tanggal[0], tanggal[1]);
    if !sisa_bersih(tokens, &[(a.awal, a.akhir), (b.awal, b.akhir)]) {
        return None;
    }
    if a.alasan_tidak_sah().is_some() {
        return Some(hasil_tanggal_tidak_sah(&a));
    }
    if b.alasan_tidak_sah().is_some() {
        return Some(hasil_tanggal_tidak_sah(&b));
    }
    let selisih = b.nomor_hari() - a.nomor_hari();
    let jawaban = if selisih > 0 {
        format!(
            "Dari {} sampai {} selisihnya {} hari, Bos.",
            a.sebutan(),
            b.sebutan(),
            format_angka(selisih as f64)
        )
    } else if selisih == 0 {
        format!(
            "{} dan {} tanggal yang sama, selisihnya 0 hari, Bos.",
            a.sebutan(),
            b.sebutan()
        )
    } else {
        // Arah mundur dinyatakan terang-terangan, bukan
        // dibalik diam-diam jadi positif.
        format!(
            "Dari {} ke {} arahnya mundur, Bos: {} lebih awal {} hari, jadi selisihnya {} hari.",
            a.sebutan(),
            b.sebutan(),
            b.sebutan(),
            format_angka((-selisih) as f64),
            format_angka(selisih as f64)
        )
    };
    Some(HasilHitung {
        nilai: selisih as f64,
        jawaban,
    })
}

fn jawab_geser_hari(tokens: &[String], tanggal: &Tanggal) -> Option<HasilHitung> {
    // Bentuk A: "45 hari setelah 30 Desember 2026",
    // "tujuh hari sebelum 1 Januari 2027", juga
    // "sehari setelah ..." dan "seminggu sebelum ...".
    // Bentuk B: "30 Desember 2026 ditambah 45 hari".
    let mut pola: Option<(i64, String, (usize, usize))> = None;
    for h in 0..tokens.len() {
        let (jumlah, awal_jumlah, arah_kata) = if tokens[h] == "hari"
            && tokens
                .get(h + 1)
                .is_some_and(|t| matches!(t.as_str(), "setelah" | "sesudah" | "sebelum"))
        {
            match bilangan_berakhir_di(tokens, h) {
                Some((jumlah, awal)) => (jumlah, awal, h + 1),
                None => continue,
            }
        } else if matches!(tokens[h].as_str(), "sehari" | "seminggu")
            && tokens
                .get(h + 1)
                .is_some_and(|t| matches!(t.as_str(), "setelah" | "sesudah" | "sebelum"))
        {
            (if tokens[h] == "sehari" { 1 } else { 7 }, h, h + 1)
        } else {
            continue;
        };
        let sesudah_arah = arah_kata + 1;
        let tanggal_menempel = tanggal.awal == sesudah_arah
            || (tokens.get(sesudah_arah).is_some_and(|t| t == "tanggal")
                && tanggal.awal == sesudah_arah + 1);
        if !tanggal_menempel {
            continue;
        }
        let mundur = tokens[arah_kata] == "sebelum";
        let geser = if mundur { -jumlah } else { jumlah };
        let frasa = if tokens[awal_jumlah] == "sehari" {
            "Sehari".to_string()
        } else if tokens[awal_jumlah] == "seminggu" {
            "Seminggu".to_string()
        } else {
            format!(
                "{} hari {}",
                format_angka(jumlah as f64),
                if mundur { "sebelum" } else { "setelah" }
            )
        };
        let frasa = if frasa == "Sehari" || frasa == "Seminggu" {
            format!("{} {}", frasa, if mundur { "sebelum" } else { "setelah" })
        } else {
            frasa
        };
        pola = Some((geser, frasa, (awal_jumlah, arah_kata + 1)));
        break;
    }
    if pola.is_none() {
        // Bentuk B.
        let op = tanggal.akhir;
        if tokens.get(op).is_some_and(|t| {
            matches!(
                t.as_str(),
                "ditambah" | "tambah" | "plus" | "dikurang" | "kurang" | "minus"
            )
        }) {
            if let Some((jumlah, pakai)) = bilangan_mulai_di(tokens, op + 1) {
                let akhir_jumlah = op + 1 + pakai;
                if tokens.get(akhir_jumlah).is_some_and(|t| t == "hari") {
                    let mundur = matches!(tokens[op].as_str(), "dikurang" | "kurang" | "minus");
                    pola = Some((
                        if mundur { -jumlah } else { jumlah },
                        format!(
                            "{} {} {} hari",
                            tanggal.sebutan(),
                            if mundur { "dikurang" } else { "ditambah" },
                            format_angka(jumlah as f64)
                        ),
                        (op, akhir_jumlah + 1),
                    ));
                }
            }
        }
    }
    let (geser, frasa, rentang_pola) = pola?;
    if !sisa_bersih(tokens, &[(tanggal.awal, tanggal.akhir), rentang_pola]) {
        return None;
    }
    if tanggal.alasan_tidak_sah().is_some() {
        return Some(hasil_tanggal_tidak_sah(tanggal));
    }
    let nomor_hasil = tanggal.nomor_hari() + geser;
    let (tahun, bulan, hari) = sipil_dari_nomor_hari(nomor_hasil);
    let hasil = format!(
        "{}, {} {} {}",
        nama_hari(nomor_hasil),
        hari,
        NAMA_BULAN[(bulan - 1) as usize],
        tahun
    );
    let jawaban = if frasa.starts_with(&tanggal.sebutan()) {
        // Bentuk B sudah memuat tanggal acuannya.
        format!("{frasa} adalah {hasil}, Bos.")
    } else {
        format!("{frasa} {} adalah {hasil}, Bos.", tanggal.sebutan())
    };
    Some(HasilHitung {
        nilai: geser as f64,
        jawaban,
    })
}

fn jawab_hari_apa(tokens: &[String], tanggal: &Tanggal) -> Option<HasilHitung> {
    let ada_frasa = tokens
        .windows(2)
        .any(|pasangan| pasangan[0] == "hari" && matches!(pasangan[1].as_str(), "apa" | "apakah"));
    if !ada_frasa {
        return None;
    }
    if !sisa_bersih(tokens, &[(tanggal.awal, tanggal.akhir)]) {
        return None;
    }
    if tanggal.alasan_tidak_sah().is_some() {
        return Some(hasil_tanggal_tidak_sah(tanggal));
    }
    Some(HasilHitung {
        nilai: 0.0,
        jawaban: format!(
            "{} hari {}, Bos.",
            tanggal.sebutan(),
            nama_hari(tanggal.nomor_hari())
        ),
    })
}

fn jawab_keberadaan_tanggal(tokens: &[String], tanggal: &Tanggal) -> Option<HasilHitung> {
    let ada = |kata: &str| tokens.iter().any(|t| t == kata);
    if !(ada("apakah") && (ada("ada") || ada("sah") || ada("valid"))) {
        return None;
    }
    if !sisa_bersih(tokens, &[(tanggal.awal, tanggal.akhir)]) {
        return None;
    }
    if tanggal.alasan_tidak_sah().is_some() {
        return Some(hasil_tanggal_tidak_sah(tanggal));
    }
    Some(HasilHitung {
        nilai: 1.0,
        jawaban: format!(
            "Ada, Bos: {} hari {}.",
            tanggal.sebutan(),
            nama_hari(tanggal.nomor_hari())
        ),
    })
}

/// Jawab pertanyaan tanggal eksplisit. None bila kalimatnya
/// bukan pola tanggal di atas, supaya rute lain tetap jalan.
fn jawab_tanggal(teks: &str) -> Option<HasilHitung> {
    let tokens = token(teks);
    if tokens.len() > 40 {
        return None;
    }
    let tanggal = cari_tanggal(&tokens);
    match tanggal.len() {
        2 => jawab_umur(&tokens, &tanggal).or_else(|| jawab_selisih_hari(&tokens, &tanggal)),
        1 => jawab_geser_hari(&tokens, &tanggal[0])
            .or_else(|| jawab_hari_apa(&tokens, &tanggal[0]))
            .or_else(|| jawab_keberadaan_tanggal(&tokens, &tanggal[0])),
        _ => None,
    }
}

// Penalaran hari kerja Bahasa Indonesia: jumlah hari kerja
// (Senin sampai Jumat) antara dua tanggal, tanggal digeser
// sekian hari kerja, hari kerja berikutnya/sebelumnya, dan
// jumlah serta hari kerja pertama/terakhir suatu bulan.
// Hari libur nasional tidak dihitung di sini, dan itu
// dinyatakan dalam jawaban hitungan rentang dan sebulan.
//
// Konvensinya disebut terang dalam jawaban supaya tidak ada
// selisih satu hari yang membingungkan: jumlah rentang
// dihitung termasuk kedua tanggal ujungnya, sedangkan
// geseran tidak menghitung tanggal awalnya ("Jumat ditambah
// 1 hari kerja" adalah Senin berikutnya). Geser 0 hari kerja
// mengembalikan tanggal itu sendiri apa adanya, termasuk
// bila jatuh di akhir pekan. Rentang yang ujungnya lebih
// awal dinyatakan arahnya mundur dengan nilai negatif,
// bukan ditukar diam-diam.
//
// Polanya sengaja ketat seperti penalaran tanggal: frasa
// "hari kerja" wajib ada, tanggal wajib eksplisit, dan sisa
// kalimat di luar pola hanya boleh kata tanya/pengisi yang
// dikenal. Perintah ("buka chrome"), pernyataan jadwal
// ("jadwal kerja saya besok apa"), dan selisih hari biasa
// tanpa kata "kerja" tidak ditelan di sini. Tanggal
// mustahil (31 April, 29 Februari tahun bukan kabisat)
// dinyatakan tidak ada beserta alasannya.
//
// Hitungannya aritmetika bilangan bulat murni di atas nomor
// hari sipil yang sama dengan penalaran tanggal: jumlah
// rentang memakai pekan penuh kali lima ditambah sisa
// paling banyak enam hari, jadi rentang ribuan tahun pun
// tetap sekejap dan tidak diiterasi per hari.

/// Apakah nomor hari ini hari kerja (Senin sampai Jumat).
/// Nomor ISO harinya 1 = Senin sampai 7 = Minggu; nomor 0
/// (1 Januari 1970) Kamis, jadi ISO-nya 4. `rem_euclid`
/// menjaga tanggal sebelum 1970 tetap benar.
fn hari_kerja(nomor: i64) -> bool {
    (nomor + 3).rem_euclid(7) < 5
}

/// Banyak hari kerja pada rentang setengah terbuka
/// [awal, akhir): tanggal akhir tidak ikut. Bila akhir
/// lebih awal dari awal hasilnya negatif sebesar hitungan
/// arah sebaliknya, supaya arah mundur tidak hilang.
/// Primitif ini aditif, dan jumlah inklusif dua ujung
/// maupun jumlah sebulan diturunkan darinya.
fn hitung_hari_kerja_setengah_terbuka(awal: i64, akhir: i64) -> i64 {
    if akhir < awal {
        return -hitung_hari_kerja_setengah_terbuka(akhir, awal);
    }
    let banyak_hari = akhir - awal;
    // Setiap tujuh hari berurutan memuat tepat lima hari
    // kerja di mana pun mulainya; sisanya 0 sampai 6 hari
    // diperiksa satu-satu dari ujung rentang.
    let mut hasil = (banyak_hari / 7) * 5;
    let sisa = banyak_hari % 7;
    let mut nomor = akhir - sisa;
    while nomor < akhir {
        if hari_kerja(nomor) {
            hasil += 1;
        }
        nomor += 1;
    }
    hasil
}

/// Nomor hari sesudah digeser `jumlah` hari kerja. Tanggal
/// awal tidak dihitung sebagai langkah, jadi hasil untuk
/// jumlah bukan nol selalu Senin sampai Jumat: Jumat
/// ditambah 1 adalah Senin, Sabtu ditambah 1 juga Senin,
/// Senin dikurang 1 adalah Jumat. Jumlah nol mengembalikan
/// tanggal awal apa adanya. None hanya bila geserannya
/// meluap keluar jangkauan bilangan.
fn geser_hari_kerja(nomor: i64, jumlah: i64) -> Option<i64> {
    if jumlah == 0 {
        return Some(nomor);
    }
    let arah: i64 = if jumlah > 0 { 1 } else { -1 };
    // Langkah pertama dinormalkan dulu ke hari kerja
    // pertama sesudah/sebelum tanggal awal (paling jauh
    // tiga hari kalender). Sesudah itu tanggalnya pasti
    // hari kerja, sehingga pekan penuh dan sisa langkah
    // bisa dihitung langsung tanpa kasus tepi akhir pekan.
    let mut hasil = nomor.checked_add(arah)?;
    while !hari_kerja(hasil) {
        hasil = hasil.checked_add(arah)?;
    }
    let sisa_langkah = jumlah.checked_abs()? - 1;
    hasil = hasil.checked_add(arah.checked_mul((sisa_langkah / 5).checked_mul(7)?)?)?;
    let sisa = sisa_langkah % 5;
    // Sisa 0 sampai 4 langkah dari hari kerja: lewati satu
    // akhir pekan (dua hari) hanya bila langkahnya
    // menyeberangi Sabtu-Minggu.
    let iso = (hasil + 3).rem_euclid(7) + 1;
    let menyeberang = if arah > 0 {
        iso + sisa > 5
    } else {
        iso - sisa < 1
    };
    hasil.checked_add(arah * (sisa + if menyeberang { 2 } else { 0 }))
}

/// Sebutan lengkap suatu nomor hari: "Rabu, 30 Desember
/// 2026".
fn sebutan_lengkap(nomor: i64) -> String {
    let (tahun, bulan, hari) = sipil_dari_nomor_hari(nomor);
    format!(
        "{}, {} {} {}",
        nama_hari(nomor),
        hari,
        NAMA_BULAN[(bulan - 1) as usize],
        tahun
    )
}

/// Kata yang boleh tersisa di luar pola hari kerja: kata
/// tanya, kata polanya sendiri, dan pengisi sopan. Kata
/// lain apa pun berarti kalimatnya bukan pertanyaan hari
/// kerja murni.
const SISA_IZIN_HARI_KERJA: &[&str] = &[
    "berapa",
    "apa",
    "apakah",
    "kapan",
    "hari",
    "kerja",
    "tanggal",
    "bulan",
    "tahun",
    "antara",
    "dari",
    "sampai",
    "dengan",
    "hingga",
    "ke",
    "dan",
    "pada",
    "dalam",
    "setelah",
    "sesudah",
    "sebelum",
    "berikutnya",
    "selanjutnya",
    "sebelumnya",
    "pertama",
    "terakhir",
    "tambah",
    "ditambah",
    "ditambahkan",
    "kurangi",
    "dikurangi",
    "dikurang",
    "kurang",
    "plus",
    "minus",
    "jumlah",
    "total",
    "selisih",
    "jarak",
    "ada",
    "lagi",
    "kalau",
    "jika",
    "bila",
    "itu",
    "ini",
    "tolong",
    "semar",
    "bos",
    "dong",
    "ya",
    "sih",
    "nih",
    "deh",
    "coba",
    "hitung",
    "hitungkan",
    "hitunglah",
    "jadi",
    "adalah",
    "hasilnya",
    "hasil",
    "jawabannya",
    "jawaban",
    "tepatnya",
    "kira",
    "tepat",
];

fn sisa_bersih_hari_kerja(tokens: &[String], terpakai: &[(usize, usize)]) -> bool {
    tokens.iter().enumerate().all(|(i, t)| {
        terpakai.iter().any(|&(awal, akhir)| i >= awal && i < akhir)
            || SISA_IZIN_HARI_KERJA.contains(&t.as_str())
    })
}

/// Jumlah hari kerja dua tanggal, termasuk kedua ujungnya:
/// "berapa hari kerja dari 30 Desember 2026 sampai 15
/// Januari 2027", "berapa hari kerja antara 1 Oktober 2012
/// dan 1 Maret 2013".
fn jawab_jumlah_hari_kerja_rentang(tokens: &[String], tanggal: &[Tanggal]) -> Option<HasilHitung> {
    let ada = |kata: &str| tokens.iter().any(|t| t == kata);
    if !(ada("berapa") || ada("jumlah") || ada("total") || ada("selisih") || ada("jarak")) {
        return None;
    }
    // Kata geser/berikutnya di kalimat dua tanggal bukan
    // pola jumlah ini.
    if ada("berikutnya") || ada("selanjutnya") || ada("sebelumnya") {
        return None;
    }
    let (a, b) = (tanggal[0], tanggal[1]);
    // Wajib ada penghubung rentang di antara kedua tanggal:
    // "sampai/hingga/ke" untuk bentuk dari-sampai, "dan"
    // untuk bentuk antara-dan.
    let penghubung = tokens[a.akhir..b.awal]
        .iter()
        .any(|t| matches!(t.as_str(), "sampai" | "hingga" | "ke" | "dan"));
    if !penghubung {
        return None;
    }
    if !sisa_bersih_hari_kerja(tokens, &[(a.awal, a.akhir), (b.awal, b.akhir)]) {
        return None;
    }
    if a.alasan_tidak_sah().is_some() {
        return Some(hasil_tanggal_tidak_sah(&a));
    }
    if b.alasan_tidak_sah().is_some() {
        return Some(hasil_tanggal_tidak_sah(&b));
    }
    let (awal, akhir) = (a.nomor_hari(), b.nomor_hari());
    if akhir >= awal {
        let jumlah = hitung_hari_kerja_setengah_terbuka(awal, akhir + 1);
        Some(HasilHitung {
            nilai: jumlah as f64,
            jawaban: format!(
                "Dari {} sampai {} ada {} hari kerja, Bos, dihitung termasuk kedua tanggal ujungnya, Senin sampai Jumat saja tanpa hari libur nasional.",
                a.sebutan(),
                b.sebutan(),
                format_angka(jumlah as f64)
            ),
        })
    } else {
        // Arah mundur dinyatakan terang-terangan dengan
        // nilai negatif, bukan ditukar diam-diam.
        let besar = hitung_hari_kerja_setengah_terbuka(akhir, awal + 1);
        let nilai_teks = if besar == 0 {
            "0".to_string()
        } else {
            format!("-{}", format_angka(besar as f64))
        };
        Some(HasilHitung {
            nilai: -(besar as f64),
            jawaban: format!(
                "Dari {} ke {} arahnya mundur, Bos: {} lebih awal dari {}, jadi jumlahnya {} hari kerja bila dihitung termasuk kedua tanggal ujungnya, Senin sampai Jumat saja tanpa hari libur nasional.",
                a.sebutan(),
                b.sebutan(),
                b.sebutan(),
                a.sebutan(),
                nilai_teks
            ),
        })
    }
}

/// Bentuk kalimat geser hari kerja yang terbaca; menentukan
/// bunyi jawabannya.
#[derive(Debug, Clone, Copy, PartialEq)]
enum BentukGeserKerja {
    Setelah,
    Sebelum,
    Tambah,
    Kurangi,
    Berikutnya,
    Sebelumnya,
}

/// Tanggal digeser sekian hari kerja: "10 hari kerja
/// setelah 30 Desember 2026", "tambah lima hari kerja dari
/// 30 Desember 2026", "kurangi 3 hari kerja dari 15 Januari
/// 2027", "hari kerja berikutnya setelah 1 Januari 2027".
fn jawab_geser_hari_kerja(tokens: &[String], tanggal: &Tanggal) -> Option<HasilHitung> {
    // (geseran bertanda, bentuk, rentang token polanya)
    let mut pola: Option<(i64, BentukGeserKerja, (usize, usize))> = None;
    for h in 0..tokens.len().saturating_sub(1) {
        if tokens[h] != "hari" || tokens[h + 1] != "kerja" {
            continue;
        }
        let sesudah_kerja = h + 2;
        // "hari kerja berikutnya setelah <tanggal>" dan
        // cerminnya "hari kerja sebelumnya sebelum ...".
        if let Some(penanda) = tokens.get(sesudah_kerja).map(String::as_str) {
            let bentuk = match penanda {
                "berikutnya" | "selanjutnya" => Some(BentukGeserKerja::Berikutnya),
                "sebelumnya" => Some(BentukGeserKerja::Sebelumnya),
                _ => None,
            };
            if let Some(bentuk) = bentuk {
                let arah = sesudah_kerja + 1;
                let arah_cocok = match bentuk {
                    BentukGeserKerja::Berikutnya => tokens
                        .get(arah)
                        .is_some_and(|t| matches!(t.as_str(), "setelah" | "sesudah")),
                    _ => tokens.get(arah).is_some_and(|t| t == "sebelum"),
                };
                let mulai_tanggal = arah + 1;
                let menempel = tanggal.awal == mulai_tanggal
                    || (tokens.get(mulai_tanggal).is_some_and(|t| t == "tanggal")
                        && tanggal.awal == mulai_tanggal + 1);
                if arah_cocok && menempel {
                    let geser = if bentuk == BentukGeserKerja::Berikutnya {
                        1
                    } else {
                        -1
                    };
                    pola = Some((geser, bentuk, (h, arah + 1)));
                    break;
                }
                continue;
            }
        }
        // "<N> hari kerja setelah/sebelum <tanggal>", boleh
        // dengan "lagi" di antaranya ("5 hari kerja lagi
        // setelah ...").
        let mut arah = sesudah_kerja;
        if tokens.get(arah).is_some_and(|t| t == "lagi") {
            arah += 1;
        }
        if tokens
            .get(arah)
            .is_some_and(|t| matches!(t.as_str(), "setelah" | "sesudah" | "sebelum"))
        {
            let mulai_tanggal = arah + 1;
            let menempel = tanggal.awal == mulai_tanggal
                || (tokens.get(mulai_tanggal).is_some_and(|t| t == "tanggal")
                    && tanggal.awal == mulai_tanggal + 1);
            if menempel {
                if let Some((jumlah, awal_jumlah)) = bilangan_berakhir_di(tokens, h) {
                    let mundur = tokens[arah] == "sebelum";
                    pola = Some((
                        if mundur { -jumlah } else { jumlah },
                        if mundur {
                            BentukGeserKerja::Sebelum
                        } else {
                            BentukGeserKerja::Setelah
                        },
                        (awal_jumlah, arah + 1),
                    ));
                    break;
                }
            }
            continue;
        }
        // "tambah/kurangi <N> hari kerja dari <tanggal>":
        // bilangan tepat sebelum "hari kerja", kata kerjanya
        // tepat sebelum bilangan, tanggal menempel sesudah
        // "hari kerja" (boleh dipisah dari/pada/ke).
        if let Some((jumlah, awal_jumlah)) = bilangan_berakhir_di(tokens, h) {
            if awal_jumlah > 0 {
                let bentuk = match tokens[awal_jumlah - 1].as_str() {
                    "tambah" | "ditambah" | "ditambahkan" | "plus" => {
                        Some(BentukGeserKerja::Tambah)
                    }
                    "kurangi" | "dikurangi" | "dikurang" | "kurang" | "minus" => {
                        Some(BentukGeserKerja::Kurangi)
                    }
                    _ => None,
                };
                if let Some(bentuk) = bentuk {
                    let mut mulai_tanggal = sesudah_kerja;
                    if tokens
                        .get(mulai_tanggal)
                        .is_some_and(|t| matches!(t.as_str(), "dari" | "pada" | "ke"))
                    {
                        mulai_tanggal += 1;
                    }
                    let menempel = tanggal.awal == mulai_tanggal
                        || (tokens.get(mulai_tanggal).is_some_and(|t| t == "tanggal")
                            && tanggal.awal == mulai_tanggal + 1);
                    if menempel {
                        pola = Some((
                            if bentuk == BentukGeserKerja::Kurangi {
                                -jumlah
                            } else {
                                jumlah
                            },
                            bentuk,
                            (awal_jumlah - 1, sesudah_kerja),
                        ));
                        break;
                    }
                }
            }
        }
        // "<tanggal> ditambah/dikurang <N> hari kerja".
        if h >= 2 && tanggal.akhir <= h {
            if let Some((jumlah, awal_jumlah)) = bilangan_berakhir_di(tokens, h) {
                if awal_jumlah == tanggal.akhir + 1 {
                    let bentuk = match tokens[tanggal.akhir].as_str() {
                        "ditambah" | "tambah" | "plus" => Some(BentukGeserKerja::Tambah),
                        "dikurang" | "dikurangi" | "kurang" | "minus" => {
                            Some(BentukGeserKerja::Kurangi)
                        }
                        _ => None,
                    };
                    if let Some(bentuk) = bentuk {
                        pola = Some((
                            if bentuk == BentukGeserKerja::Kurangi {
                                -jumlah
                            } else {
                                jumlah
                            },
                            bentuk,
                            (tanggal.akhir, sesudah_kerja),
                        ));
                        break;
                    }
                }
            }
        }
    }
    let (geser, bentuk, rentang_pola) = pola?;
    if !sisa_bersih_hari_kerja(tokens, &[(tanggal.awal, tanggal.akhir), rentang_pola]) {
        return None;
    }
    if tanggal.alasan_tidak_sah().is_some() {
        return Some(hasil_tanggal_tidak_sah(tanggal));
    }
    let nomor_awal = tanggal.nomor_hari();
    let nomor_hasil = geser_hari_kerja(nomor_awal, geser)?;
    let hasil = sebutan_lengkap(nomor_hasil);
    let jumlah = format_angka(geser.unsigned_abs() as f64);
    let jawaban = if geser == 0 {
        // Nol hari kerja: tanggal itu sendiri apa adanya,
        // tidak digeser ke hari kerja terdekat, dan itu
        // dinyatakan termasuk bila jatuh di akhir pekan.
        let catatan = if hari_kerja(nomor_awal) {
            ", tidak digeser".to_string()
        } else {
            ", walaupun hari itu akhir pekan; tetap tidak digeser ke hari kerja".to_string()
        };
        match bentuk {
            BentukGeserKerja::Tambah => format!(
                "{} ditambah 0 hari kerja tetap {} itu sendiri, Bos{}.",
                tanggal.sebutan(),
                hasil,
                catatan
            ),
            BentukGeserKerja::Kurangi => format!(
                "{} dikurang 0 hari kerja tetap {} itu sendiri, Bos{}.",
                tanggal.sebutan(),
                hasil,
                catatan
            ),
            BentukGeserKerja::Sebelum => format!(
                "0 hari kerja sebelum {} adalah {} itu sendiri, Bos{}.",
                tanggal.sebutan(),
                hasil,
                catatan
            ),
            _ => format!(
                "0 hari kerja setelah {} adalah {} itu sendiri, Bos{}.",
                tanggal.sebutan(),
                hasil,
                catatan
            ),
        }
    } else {
        match bentuk {
            BentukGeserKerja::Setelah => format!(
                "{} hari kerja setelah {} adalah {}, Bos. Tanggal awal tidak ikut dihitung.",
                jumlah,
                tanggal.sebutan(),
                hasil
            ),
            BentukGeserKerja::Sebelum => format!(
                "{} hari kerja sebelum {} adalah {}, Bos. Tanggal awal tidak ikut dihitung.",
                jumlah,
                tanggal.sebutan(),
                hasil
            ),
            BentukGeserKerja::Tambah => format!(
                "{} ditambah {} hari kerja adalah {}, Bos. Tanggal awal tidak ikut dihitung.",
                tanggal.sebutan(),
                jumlah,
                hasil
            ),
            BentukGeserKerja::Kurangi => format!(
                "{} dikurang {} hari kerja adalah {}, Bos. Tanggal awal tidak ikut dihitung.",
                tanggal.sebutan(),
                jumlah,
                hasil
            ),
            BentukGeserKerja::Berikutnya => format!(
                "Hari kerja berikutnya setelah {} adalah {}, Bos.",
                tanggal.sebutan(),
                hasil
            ),
            BentukGeserKerja::Sebelumnya => format!(
                "Hari kerja sebelumnya sebelum {} adalah {}, Bos.",
                tanggal.sebutan(),
                hasil
            ),
        }
    };
    Some(HasilHitung {
        nilai: geser as f64,
        jawaban,
    })
}

/// Pertanyaan sebulan tanpa tanggal eksplisit: "berapa hari
/// kerja dalam bulan Desember 2026", "hari kerja bulan
/// Februari 2026 ada berapa", "hari kerja pertama bulan
/// Februari 2026 tanggal berapa", "hari kerja terakhir
/// bulan Februari 2024 tanggal berapa".
fn jawab_hari_kerja_bulan(tokens: &[String]) -> Option<HasilHitung> {
    let ada = |kata: &str| tokens.iter().any(|t| t == kata);
    // Kata arah/geser berarti kalimatnya bukan pertanyaan
    // sebulan murni.
    if ada("setelah")
        || ada("sesudah")
        || ada("sebelum")
        || ada("berikutnya")
        || ada("selanjutnya")
        || ada("sebelumnya")
        || ada("tambah")
        || ada("kurangi")
    {
        return None;
    }
    // Sebutan bulan+tahun yang menempel, boleh dengan kata
    // "tahun" di antaranya ("bulan Februari tahun 2026").
    // Tepat satu sebutan; bulan atau tahun lepas lain akan
    // tertolak sisa bersih di bawah.
    let mut sebutan: Option<(u32, i64, usize, usize)> = None;
    for i in 0..tokens.len() {
        let Some(posisi) = BULAN_KATA.iter().position(|b| b == &tokens[i]) else {
            continue;
        };
        let mut j = i + 1;
        if tokens.get(j).is_some_and(|t| t == "tahun") {
            j += 1;
        }
        let Some(token_tahun) = tokens.get(j) else {
            continue;
        };
        if token_tahun.len() != 4 || !token_tahun.chars().all(|c| c.is_ascii_digit()) {
            continue;
        }
        let Ok(tahun) = token_tahun.parse::<i64>() else {
            continue;
        };
        if tahun < 1000 {
            continue;
        }
        if sebutan.is_some() {
            return None;
        }
        sebutan = Some((posisi as u32 + 1, tahun, i, j + 1));
    }
    let (bulan, tahun, awal, akhir) = sebutan?;
    if !sisa_bersih_hari_kerja(tokens, &[(awal, akhir)]) {
        return None;
    }
    let nama_bulan = NAMA_BULAN[(bulan - 1) as usize];
    let pertama = ada("pertama");
    let terakhir = ada("terakhir");
    if pertama && terakhir {
        return None;
    }
    if pertama {
        let mut nomor = nomor_hari_sipil(tahun, bulan, 1);
        while !hari_kerja(nomor) {
            nomor += 1;
        }
        let (_, _, hari) = sipil_dari_nomor_hari(nomor);
        return Some(HasilHitung {
            nilai: hari as f64,
            jawaban: format!(
                "Hari kerja pertama bulan {} {} adalah {}, Bos.",
                nama_bulan,
                tahun,
                sebutan_lengkap(nomor)
            ),
        });
    }
    if terakhir {
        let mut nomor = nomor_hari_sipil(tahun, bulan, panjang_bulan(bulan, tahun));
        while !hari_kerja(nomor) {
            nomor -= 1;
        }
        let (_, _, hari) = sipil_dari_nomor_hari(nomor);
        return Some(HasilHitung {
            nilai: hari as f64,
            jawaban: format!(
                "Hari kerja terakhir bulan {} {} adalah {}, Bos.",
                nama_bulan,
                tahun,
                sebutan_lengkap(nomor)
            ),
        });
    }
    if !(ada("berapa") || ada("jumlah") || ada("total")) {
        return None;
    }
    let awal_bulan = nomor_hari_sipil(tahun, bulan, 1);
    let awal_bulan_berikut = nomor_tambah_bulan((tahun, bulan, 1), 1);
    let jumlah = hitung_hari_kerja_setengah_terbuka(awal_bulan, awal_bulan_berikut);
    Some(HasilHitung {
        nilai: jumlah as f64,
        jawaban: format!(
            "Bulan {} {} ada {} hari kerja, Bos, dihitung Senin sampai Jumat saja tanpa hari libur nasional.",
            nama_bulan,
            tahun,
            format_angka(jumlah as f64)
        ),
    })
}

/// Jawab pertanyaan hari kerja eksplisit. None bila
/// kalimatnya bukan pola hari kerja di atas, supaya rute
/// lain tetap jalan.
fn jawab_hari_kerja(teks: &str) -> Option<HasilHitung> {
    let tokens = token(teks);
    if tokens.len() > 40 {
        return None;
    }
    // Frasa "hari kerja" wajib ada; tanpa itu kalimatnya
    // wilayah penalaran tanggal biasa atau rute lain.
    if !tokens
        .windows(2)
        .any(|pasangan| pasangan[0] == "hari" && pasangan[1] == "kerja")
    {
        return None;
    }
    if tokens.iter().any(|t| KATA_PERINTAH.contains(&t.as_str())) {
        return None;
    }
    // Tanggal nama bulan maupun bentuk angka ("30/12/2026",
    // "30.12.2026") sama-sama dibaca, berurutan dan tidak
    // tumpang tindih.
    let mut tanggal = cari_tanggal(&tokens);
    tanggal.extend(cari_tanggal_angka(&tokens));
    tanggal.sort_by_key(|t| t.awal);
    let mut bersih: Vec<Tanggal> = Vec::new();
    for t in tanggal {
        if bersih
            .last()
            .is_none_or(|sebelum: &Tanggal| t.awal >= sebelum.akhir)
        {
            bersih.push(t);
        }
    }
    match bersih.len() {
        2 => jawab_jumlah_hari_kerja_rentang(&tokens, &bersih),
        1 => jawab_geser_hari_kerja(&tokens, &bersih[0]),
        0 => jawab_hari_kerja_bulan(&tokens),
        _ => None,
    }
}

/// Penalaran waktu jam Bahasa Indonesia: selisih dua jam
/// dinding (termasuk lewat tengah malam dan lintas zona
/// WIB/WITA/WIT/UTC), jam digeser sekian durasi, perjalanan
/// berangkat--tiba, konversi durasi majemuk ("dua jam empat
/// puluh lima menit"), dan penolakan jujur atas jam mustahil
/// (25.70, 24.30, menit 60 ke atas). Pukul 24.00 dibaca
/// sebagai 00.00 hari berikutnya.
///
/// Polanya sengaja ketat seperti penalaran tanggal: jam
/// wajib eksplisit (07.30, 07:30, 7.30, "pukul 7 lewat 30",
/// "pukul tujuh tiga puluh", "pukul setengah delapan"), dan
/// sisa kalimat di luar pola hanya boleh kata tanya/pengisi
/// yang dikenal. "jam berapa sekarang" tidak memuat jam
/// eksplisit jadi tetap milik rute jam sistem, dan perintah
/// yang kebetulan memuat jam ("jadwalkan rapat pukul 09.00")
/// tidak ditelan di sini.
#[derive(Debug, Clone, Copy, PartialEq)]
struct ZonaWaktu {
    nama: &'static str,
    /// Geseran dari UTC dalam menit: WIB +420, WITA +480,
    /// WIT +540, UTC 0.
    geser_menit: i64,
}

const ZONA_WIB: ZonaWaktu = ZonaWaktu {
    nama: "WIB",
    geser_menit: 7 * 60,
};
const ZONA_WITA: ZonaWaktu = ZonaWaktu {
    nama: "WITA",
    geser_menit: 8 * 60,
};
const ZONA_WIT: ZonaWaktu = ZonaWaktu {
    nama: "WIT",
    geser_menit: 9 * 60,
};
const ZONA_UTC: ZonaWaktu = ZonaWaktu {
    nama: "UTC",
    geser_menit: 0,
};

/// Zona waktu yang mulai di token `i`: "wib", "wita", "wit",
/// "utc", "gmt", "utc+7" (tertokenisasi "utc + 7"), atau
/// frasa "waktu indonesia barat/tengah/timur". Mengembalikan
/// zona dan banyak token yang dipakai.
fn zona_di(tokens: &[String], i: usize) -> Option<(ZonaWaktu, usize)> {
    let t = tokens.get(i)?.as_str();
    let zona = match t {
        "wib" => Some(ZONA_WIB),
        "wita" => Some(ZONA_WITA),
        "wit" => Some(ZONA_WIT),
        "utc" | "gmt" => Some(ZONA_UTC),
        _ => None,
    };
    if let Some(zona) = zona {
        // "utc + 7" / "gmt + 8": geseran eksplisit menang atas
        // nama dasarnya, dan namanya ditulis apa adanya.
        if matches!(t, "utc" | "gmt") && tokens.get(i + 1).is_some_and(|t| t == "+" || t == "-") {
            if let Some((jam, pakai)) = bilangan_mulai_di(tokens, i + 2) {
                if jam <= 14 {
                    let tanda = if tokens[i + 1] == "-" { -1 } else { 1 };
                    let geser = tanda * jam * 60;
                    let nama = match geser {
                        420 => "WIB",
                        480 => "WITA",
                        540 => "WIT",
                        0 => "UTC",
                        _ => return None,
                    };
                    return Some((
                        ZonaWaktu {
                            nama,
                            geser_menit: geser,
                        },
                        2 + pakai,
                    ));
                }
            }
            return None;
        }
        return Some((zona, 1));
    }
    if t == "waktu" && tokens.get(i + 1).is_some_and(|t| t == "indonesia") {
        return match tokens.get(i + 2).map(String::as_str) {
            Some("barat") => Some((ZONA_WIB, 3)),
            Some("tengah") => Some((ZONA_WITA, 3)),
            Some("timur") => Some((ZONA_WIT, 3)),
            _ => None,
        };
    }
    None
}

/// Satu sebutan jam dinding dalam kalimat, termasuk yang
/// mustahil (25.70): kesahihannya dinilai terpisah supaya
/// bisa dijelaskan, bukan dibuang diam-diam. `menit` adalah
/// menit sejak tengah malam (1440 untuk 24.00); `tulisan`
/// sebutan ternormalisasinya tanpa zona, mis. "pukul 07.30".
/// `awal`/`akhir` rentang tokennya (akhir eksklusif).
#[derive(Debug, Clone)]
struct JamDinding {
    menit: i64,
    jam_mentah: i64,
    menit_mentah: i64,
    tulisan: String,
    zona: Option<ZonaWaktu>,
    awal: usize,
    akhir: usize,
}

impl JamDinding {
    fn sebutan(&self) -> String {
        match self.zona {
            Some(zona) => format!("{} {}", self.tulisan, zona.nama),
            None => self.tulisan.clone(),
        }
    }

    /// Alasan jam ini tidak ada, atau None bila sah. 24.00
    /// sah sebagai 00.00 hari berikutnya; 24.30 tidak,
    /// karena sesudah 24.00 sudah masuk hari berikutnya.
    fn alasan_tidak_sah(&self) -> Option<String> {
        let mut alasan = Vec::new();
        if self.jam_mentah > 24 {
            alasan.push(format!(
                "jamnya {}, padahal satu hari hanya 24 jam, jadi jam dinding hanya 0 sampai 23 (atau 24.00 untuk tengah malam akhir hari)",
                self.jam_mentah
            ));
        }
        if self.menit_mentah >= 60 {
            alasan.push(format!(
                "menitnya {}, padahal menit dalam satu jam hanya 0 sampai 59",
                self.menit_mentah
            ));
        }
        if self.jam_mentah == 24 && self.menit_mentah > 0 && self.menit_mentah < 60 {
            alasan.push(format!(
                "24.00 sudah berarti 00.00 hari berikutnya, jadi {} menit sesudahnya ditulis pukul 00.{:02}, bukan 24.{:02}",
                self.menit_mentah, self.menit_mentah, self.menit_mentah
            ));
        }
        if alasan.is_empty() {
            None
        } else {
            Some(alasan.join("; "))
        }
    }
}

fn hasil_jam_tidak_sah(jam: &JamDinding) -> HasilHitung {
    let alasan = jam
        .alasan_tidak_sah()
        .unwrap_or_else(|| "jamnya tidak sah".to_string());
    HasilHitung {
        nilai: 0.0,
        jawaban: kapital_awal(&format!("{} tidak ada, Bos: {}.", jam.sebutan(), alasan)),
    }
}

/// "07.30" sebagai (jam, menit): bagian jam 1--2 digit,
/// bagian menit tepat 2 digit. Bentuk lain ("2.5", "17.08.2027",
/// "150.000") bukan jam dinding.
fn jam_bertitik(t: &str) -> Option<(i64, i64)> {
    let (jam, menit) = t.split_once('.')?;
    if jam.is_empty()
        || jam.len() > 2
        || menit.len() != 2
        || !jam.chars().all(|c| c.is_ascii_digit())
        || !menit.chars().all(|c| c.is_ascii_digit())
    {
        return None;
    }
    Some((jam.parse().ok()?, menit.parse().ok()?))
}

/// Bilangan bulat 0..=batas mulai di token `i`, digit atau
/// dieja. Token desimal bertitik ("7.30") bukan bilangan
/// bulat di sini; bentuk itu dibaca `jam_bertitik`.
fn bulat_di(tokens: &[String], i: usize, batas: i64) -> Option<(i64, usize)> {
    let t = tokens.get(i)?;
    if t.contains('.') {
        return None;
    }
    let (v, pakai) = urai_angka_kata(&tokens[i..])?;
    if v == v.trunc() && v >= 0.0 && v <= batas as f64 {
        Some((v as i64, pakai))
    } else {
        None
    }
}

fn akhiran_hari(t: &str) -> bool {
    matches!(t, "pagi" | "siang" | "sore" | "malam")
}

/// Jam 12-jam dengan akhiran pagi/siang/sore/malam diubah ke
/// 24-jam: 7 malam = 19, 4 sore = 16, 1 siang = 13, 11 siang
/// tetap 11, 12 malam = 0, 1 malam tetap 1 (dini hari). Jam
/// yang sudah 24-jam (>12) tidak diubah.
fn jam_dengan_akhiran(jam: i64, akhiran: Option<&str>) -> i64 {
    match akhiran {
        Some("malam") if (6..=11).contains(&jam) => jam + 12,
        Some("malam") if jam == 12 => 0,
        Some("sore") if (1..=7).contains(&jam) => jam + 12,
        Some("siang") if (1..=5).contains(&jam) => jam + 12,
        Some("pagi") if jam == 12 => 0,
        _ => jam,
    }
}

fn tulisan_jam(menit_hari: i64) -> String {
    let menit = menit_hari.rem_euclid(1440);
    format!("pukul {:02}.{:02}", menit / 60, menit % 60)
}

/// Baca satu jam dinding mulai di token `awal`. Bila
/// `berawalan`, token `awal` adalah "pukul"/"jam" dan badannya
/// sesudah itu; tanpa awalan hanya bentuk bertitik, pasangan
/// digit "07 30" (dari "07:30"), dan "7 lewat 30" yang
/// diterima, supaya bilangan biasa tidak jadi jam.
fn baca_jam_di(tokens: &[String], awal: usize, berawalan: bool) -> Option<JamDinding> {
    let i = if berawalan { awal + 1 } else { awal };
    let t = tokens.get(i)?.as_str();

    // "pukul setengah delapan" = 07.30, "pukul setengah satu"
    // = 00.30. Hanya berawalan, supaya durasi "setengah jam"
    // tidak tertelan.
    if berawalan && t == "setengah" {
        let (jam, pakai) = bulat_di(tokens, i + 1, 12)?;
        if jam < 1 {
            return None;
        }
        let menit = (jam + 11) % 12 * 60 + 30;
        return Some(tutup_jam(
            tokens,
            JamDinding {
                menit,
                jam_mentah: menit / 60,
                menit_mentah: 30,
                tulisan: tulisan_jam(menit),
                zona: None,
                awal,
                akhir: i + 1 + pakai,
            },
            false,
        ));
    }

    // Bentuk bertitik: 07.30, 7.30, juga yang mustahil 25.70.
    if let Some((jam, menit)) = jam_bertitik(t) {
        return Some(tutup_jam(
            tokens,
            JamDinding {
                menit: jam * 60 + menit,
                jam_mentah: jam,
                menit_mentah: menit,
                tulisan: format!("pukul {jam:02}.{menit:02}"),
                zona: None,
                awal,
                akhir: i + 1,
            },
            true,
        ));
    }

    let (jam, pakai) = bulat_di(tokens, i, 99)?;
    let sesudah_jam = i + pakai;
    let berikut = tokens.get(sesudah_jam).map(String::as_str);

    // "pukul 7 lewat 30 [menit]", "tujuh lewat tiga puluh".
    if berikut == Some("lewat") {
        let (menit, pakai_menit) = bulat_di(tokens, sesudah_jam + 1, 999)?;
        let mut akhir = sesudah_jam + 1 + pakai_menit;
        if tokens.get(akhir).is_some_and(|t| t == "menit") {
            akhir += 1;
        }
        let tulisan = if jam > 24 || menit >= 60 {
            format!("pukul {jam} lewat {menit}")
        } else {
            tulisan_jam(jam * 60 + menit)
        };
        return Some(tutup_jam(
            tokens,
            JamDinding {
                menit: jam * 60 + menit,
                jam_mentah: jam,
                menit_mentah: menit,
                tulisan,
                zona: None,
                awal,
                akhir,
            },
            true,
        ));
    }

    // "pukul 7 kurang 15" = 06.45. Hanya berawalan: "kurang"
    // di tempat lain adalah operator hitung.
    if berawalan && berikut == Some("kurang") {
        let (kurang, pakai_menit) = bulat_di(tokens, sesudah_jam + 1, 999)?;
        let mut akhir = sesudah_jam + 1 + pakai_menit;
        if tokens.get(akhir).is_some_and(|t| t == "menit") {
            akhir += 1;
        }
        // Akhiran sesudahnya ("pukul 7 kurang 15 malam" =
        // 18.45) menggeser jam dasarnya dulu.
        let akhiran = tokens
            .get(akhir)
            .map(String::as_str)
            .filter(|t| akhiran_hari(t));
        let jam_dasar = jam_dengan_akhiran(jam, akhiran);
        if akhiran.is_some() {
            akhir += 1;
        }
        let sah = jam <= 24 && kurang < 60;
        let menit = (jam_dasar * 60 - kurang).rem_euclid(1440);
        return Some(tutup_jam(
            tokens,
            JamDinding {
                menit,
                jam_mentah: jam,
                menit_mentah: kurang,
                tulisan: if sah {
                    tulisan_jam(menit)
                } else {
                    format!("pukul {jam} kurang {kurang}")
                },
                zona: None,
                awal,
                akhir,
            },
            false,
        ));
    }

    // "pukul 7 tepat" = 07.00.
    if berawalan && berikut == Some("tepat") {
        return Some(tutup_jam(
            tokens,
            JamDinding {
                menit: jam * 60,
                jam_mentah: jam,
                menit_mentah: 0,
                tulisan: format!("pukul {jam:02}.00"),
                zona: None,
                awal,
                akhir: sesudah_jam + 1,
            },
            true,
        ));
    }

    // Pasangan jam--menit: "07 30" (dari "07:30"), "pukul
    // tujuh tiga puluh", "pukul 7 30". Menit digit wajib dua
    // digit supaya "7 3" tidak jadi jam; menit dieja hanya
    // berawalan. Satuan durasi sesudah jam ("3 jam 20 menit")
    // bukan pasangan ini karena token berikutnya bukan angka.
    if let Some((menit, pakai_menit)) = bulat_di(tokens, sesudah_jam, 999) {
        let token_menit = &tokens[sesudah_jam];
        let menit_digit = token_menit.chars().all(|c| c.is_ascii_digit());
        let jam_digit = t.chars().all(|c| c.is_ascii_digit());
        let bentuk_digit = jam_digit && t.len() <= 2 && menit_digit && token_menit.len() == 2;
        if bentuk_digit || berawalan {
            let mut akhir = sesudah_jam + pakai_menit;
            if tokens.get(akhir).is_some_and(|t| t == "menit") {
                akhir += 1;
            }
            return Some(tutup_jam(
                tokens,
                JamDinding {
                    menit: jam * 60 + menit,
                    jam_mentah: jam,
                    menit_mentah: menit,
                    tulisan: format!("pukul {jam:02}.{menit:02}"),
                    zona: None,
                    awal,
                    akhir,
                },
                true,
            ));
        }
    }

    // Jam saja: "pukul 7", "jam tujuh malam". Hanya berawalan,
    // dan bukan bila satuan durasi mengikuti ("jam 7 menit"
    // bukan jam dinding).
    if berawalan
        && !matches!(
            berikut,
            Some("jam" | "menit" | "detik" | "hari" | "lewat" | "kurang")
        )
    {
        return Some(tutup_jam(
            tokens,
            JamDinding {
                menit: jam * 60,
                jam_mentah: jam,
                menit_mentah: 0,
                tulisan: format!("pukul {jam:02}.00"),
                zona: None,
                awal,
                akhir: sesudah_jam,
            },
            true,
        ));
    }
    None
}

/// Tutup sebutan jam: telan akhiran pagi/siang/sore/malam
/// (menggeser jam 12-jam bila `geser_akhiran`) lalu zona
/// waktu yang menempel ("19.00 WIB", "7 malam WIT").
fn tutup_jam(tokens: &[String], mut jam: JamDinding, geser_akhiran: bool) -> JamDinding {
    if let Some(akhiran) = tokens
        .get(jam.akhir)
        .map(String::as_str)
        .filter(|t| akhiran_hari(t))
    {
        if geser_akhiran && jam.alasan_tidak_sah().is_none() {
            let jam_baru = jam_dengan_akhiran(jam.menit / 60, Some(akhiran));
            jam.menit = jam_baru * 60 + jam.menit % 60;
            jam.tulisan = tulisan_jam(jam.menit);
        }
        jam.akhir += 1;
    }
    if let Some((zona, pakai)) = zona_di(tokens, jam.akhir) {
        jam.zona = Some(zona);
        jam.akhir += pakai;
    }
    if jam.menit == 1440 && jam.alasan_tidak_sah().is_none() {
        jam.tulisan = "pukul 24.00 (00.00 hari berikutnya)".to_string();
    }
    jam
}

/// Semua sebutan jam dinding dalam token, berurutan dan tidak
/// tumpang tindih.
fn cari_jam(tokens: &[String]) -> Vec<JamDinding> {
    let mut hasil = Vec::new();
    let mut i = 0usize;
    while i < tokens.len() {
        let berawalan = matches!(tokens[i].as_str(), "pukul" | "jam");
        let jam = if berawalan {
            baca_jam_di(tokens, i, true).or_else(|| baca_jam_di(tokens, i, false))
        } else {
            baca_jam_di(tokens, i, false)
        };
        match jam {
            Some(jam) => {
                i = jam.akhir;
                hasil.push(jam);
            }
            None => i += 1,
        }
    }
    hasil
}

/// Satu durasi dalam kalimat: "95 menit", "3 jam 20 menit",
/// "dua jam empat puluh lima menit", "setengah jam",
/// "satu setengah jam", "1 jam setengah", "sejam".
#[derive(Debug, Clone)]
struct Durasi {
    detik: f64,
    /// Banyak kelompok satuan yang disebut; majemuk bila >1.
    kelompok: usize,
    sebutan: String,
    awal: usize,
    akhir: usize,
}

fn faktor_detik(satuan: &str) -> Option<f64> {
    match satuan {
        "hari" => Some(86_400.0),
        "jam" => Some(3_600.0),
        "menit" => Some(60.0),
        "detik" => Some(1.0),
        _ => None,
    }
}

/// Baca durasi mulai di token `i`: satu kelompok angka+satuan
/// atau lebih berurutan, boleh dipisah "dan" ("2 jam dan 30
/// menit"). Angka boleh digit, dieja, atau pecahan kata
/// ("setengah jam", "satu setengah jam", "1,5 jam").
fn baca_durasi_di(tokens: &[String], i: usize) -> Option<Durasi> {
    // Bentuk menyatu satu token.
    let menyatu = match tokens.get(i).map(String::as_str) {
        Some("sejam") => Some((3_600.0, "1 jam")),
        Some("semenit") => Some((60.0, "1 menit")),
        Some("sehari") => Some((86_400.0, "1 hari")),
        _ => None,
    };
    if let Some((detik, sebutan)) = menyatu {
        return Some(Durasi {
            detik,
            kelompok: 1,
            sebutan: sebutan.to_string(),
            awal: i,
            akhir: i + 1,
        });
    }
    let mut detik = 0.0f64;
    let mut kelompok = 0usize;
    let mut bagian: Vec<String> = Vec::new();
    let mut pos = i;
    loop {
        let (nilai, pakai) = urai_angka_kata(tokens.get(pos..)?)?;
        if !(0.0..=1_000_000.0).contains(&nilai) {
            return None;
        }
        let satuan = tokens.get(pos + pakai).map(String::as_str)?;
        let faktor = faktor_detik(satuan)?;
        detik += nilai * faktor;
        kelompok += 1;
        bagian.push(format!("{} {}", format_angka(nilai), satuan));
        pos += pakai + 1;
        // "1 jam setengah" = 1 jam 30 menit: setengah yang
        // menempel sesudah kelompok jam menambah 30 menit,
        // kecuali bila satuan mengikutinya ("setengah jam"
        // adalah kelompoknya sendiri).
        if satuan == "jam"
            && tokens.get(pos).is_some_and(|t| t == "setengah")
            && tokens
                .get(pos + 1)
                .is_none_or(|t| faktor_detik(t).is_none())
        {
            detik += 1_800.0;
            kelompok += 1;
            bagian.push("30 menit".to_string());
            pos += 1;
        }
        // Kelompok berikutnya, boleh diawali "dan".
        let berikut = if tokens.get(pos).is_some_and(|t| t == "dan") {
            pos + 1
        } else {
            pos
        };
        let ada_kelompok =
            urai_angka_kata(tokens.get(berikut..).unwrap_or(&[])).is_some_and(|(_, pakai)| {
                tokens
                    .get(berikut + pakai)
                    .is_some_and(|t| faktor_detik(t).is_some())
            });
        if !ada_kelompok {
            break;
        }
        pos = berikut;
    }
    if kelompok == 0 || detik > 366.0 * 86_400.0 {
        return None;
    }
    Some(Durasi {
        detik,
        kelompok,
        sebutan: bagian.join(" "),
        awal: i,
        akhir: pos,
    })
}

/// Semua durasi di luar rentang jam dinding, berurutan dan
/// tidak tumpang tindih.
fn cari_durasi(tokens: &[String], jam: &[JamDinding]) -> Vec<Durasi> {
    let mut hasil = Vec::new();
    let mut i = 0usize;
    while i < tokens.len() {
        if jam.iter().any(|j| i >= j.awal && i < j.akhir) {
            i += 1;
            continue;
        }
        match baca_durasi_di(tokens, i) {
            Some(durasi) => {
                i = durasi.akhir;
                hasil.push(durasi);
            }
            None => i += 1,
        }
    }
    hasil
}

/// Zona yang disebut berdiri sendiri di luar rentang jam:
/// (zona, awal, akhir) berurutan.
fn cari_zona_lepas(tokens: &[String], jam: &[JamDinding]) -> Vec<(ZonaWaktu, usize, usize)> {
    let mut hasil = Vec::new();
    let mut i = 0usize;
    while i < tokens.len() {
        if jam.iter().any(|j| i >= j.awal && i < j.akhir) {
            i += 1;
            continue;
        }
        match zona_di(tokens, i) {
            Some((zona, pakai)) => {
                hasil.push((zona, i, i + pakai));
                i += pakai;
            }
            None => i += 1,
        }
    }
    hasil
}

/// Kata yang boleh tersisa di luar pola waktu: kata tanya,
/// kata pola itu sendiri, dan pengisi sopan. Kata lain apa
/// pun berarti kalimatnya bukan pertanyaan waktu murni.
const SISA_IZIN_WAKTU: &[&str] = &[
    "berapa",
    "lama",
    "waktu",
    "selisih",
    "selisihnya",
    "jarak",
    "antara",
    "dari",
    "sampai",
    "hingga",
    "ke",
    "dan",
    "pukul",
    "jam",
    "menit",
    "detik",
    "hari",
    "setelah",
    "sesudah",
    "sebelum",
    "ditambah",
    "ditambahkan",
    "dikurang",
    "dikurangi",
    "dikurangkan",
    "tambah",
    "kurang",
    "plus",
    "minus",
    "kemudian",
    "lalu",
    "lagi",
    "perjalanan",
    "berangkat",
    "keberangkatan",
    "tiba",
    "kedatangan",
    "mulai",
    "dimulai",
    "selesai",
    "berakhir",
    "berlangsung",
    "sama",
    "dengan",
    "dalam",
    "jadi",
    "menjadi",
    "konversi",
    "ubah",
    "ubahkan",
    "hitung",
    "hitungkan",
    "hitunglah",
    "tolong",
    "semar",
    "bos",
    "dong",
    "ya",
    "sih",
    "nih",
    "deh",
    "coba",
    "kalau",
    "jika",
    "bila",
    "itu",
    "ini",
    "adalah",
    "hasilnya",
    "hasil",
    "jawabannya",
    "jawaban",
    "sekarang",
    "kini",
    "apakah",
    "apa",
    "ada",
    "sah",
    "valid",
    "benar",
    "betul",
    "tepatnya",
    "kira",
    "sekitar",
    "lebih",
    "total",
    "seluruhnya",
    "kereta",
    "pesawat",
    "bus",
    "kapal",
    "mobil",
    "motor",
    "penerbangan",
    "pelayaran",
    "rapat",
    "acara",
    "kegiatan",
    "pelajaran",
    "kuliah",
    "kerja",
    "film",
    "pertandingan",
    "konser",
    "seminar",
    "kelas",
    "ujian",
    "saya",
    "aku",
    "kami",
    "kita",
    "akan",
    "sudah",
    "besok",
    "kemarin",
    "nanti",
    "tadi",
    "di",
    "zona",
    "beda",
    "perbedaan",
    "indonesia",
    "barat",
    "tengah",
    "timur",
    "pagi",
    "siang",
    "sore",
    "malam",
    "berikutnya",
    "sebelumnya",
    "lewat",
    "tepat",
    "+",
    "-",
];

/// Apakah semua token di luar rentang `terpakai` termasuk
/// kata sisa waktu yang diizinkan.
fn sisa_bersih_waktu(tokens: &[String], terpakai: &[(usize, usize)]) -> bool {
    tokens.iter().enumerate().all(|(i, t)| {
        terpakai.iter().any(|&(awal, akhir)| i >= awal && i < akhir)
            || SISA_IZIN_WAKTU.contains(&t.as_str())
    })
}

/// Durasi dalam detik ditulis majemuk: "2 jam 30 menit",
/// "45 menit", "1 hari 12 jam", "2 menit 30 detik".
fn format_durasi_detik(detik: f64) -> String {
    let total = detik.round() as i64;
    if total == 0 {
        return "0 menit".to_string();
    }
    let hari = total / 86_400;
    let jam = total % 86_400 / 3_600;
    let menit = total % 3_600 / 60;
    let detik_sisa = total % 60;
    let mut bagian = Vec::new();
    if hari > 0 {
        bagian.push(format!("{hari} hari"));
    }
    if jam > 0 {
        bagian.push(format!("{jam} jam"));
    }
    if menit > 0 {
        bagian.push(format!("{menit} menit"));
    }
    if detik_sisa > 0 {
        bagian.push(format!("{detik_sisa} detik"));
    }
    bagian.join(" ")
}

/// Keterangan geseran hari hasil hitung: kosong bila hari
/// yang sama, selain itu " hari berikutnya/sebelumnya" atau
/// " 2 hari berikutnya/sebelumnya".
fn keterangan_hari(geser_hari: i64) -> String {
    match geser_hari {
        0 => String::new(),
        1 => " hari berikutnya".to_string(),
        -1 => " hari sebelumnya".to_string(),
        n if n > 1 => format!(" {n} hari berikutnya"),
        n => format!(" {} hari sebelumnya", -n),
    }
}

/// Huruf pertama kalimat dijadikan kapital; sebutan jam
/// sendiri ditulis kecil ("pukul 07.30") karena sering
/// berada di tengah kalimat.
fn kapital_awal(teks: &str) -> String {
    let mut chars = teks.chars();
    match chars.next() {
        Some(pertama) => pertama.to_uppercase().collect::<String>() + chars.as_str(),
        None => String::new(),
    }
}

/// Jam dinding hasil hitung dari detik sejak tengah malam
/// (boleh di luar 0..86400): (tulisan "HH.MM", geser hari).
/// Detik sisa yang bukan nol ditulis "HH.MM.SS".
fn jam_hasil(detik: f64) -> (String, i64) {
    let geser_hari = (detik / 86_400.0).floor() as i64;
    let dalam_hari = detik - geser_hari as f64 * 86_400.0;
    let total = dalam_hari.round() as i64;
    let jam = total / 3_600 % 24;
    let menit = total % 3_600 / 60;
    let detik_sisa = total % 60;
    let tulisan = if detik_sisa == 0 {
        format!("{jam:02}.{menit:02}")
    } else {
        format!("{jam:02}.{menit:02}.{detik_sisa:02}")
    };
    (tulisan, geser_hari)
}

/// Selisih dua jam dinding. Bentuk "antara A dan B" simetris
/// (nilai mutlak); bentuk arah "dari A sampai B", "berangkat
/// A tiba B", "mulai A selesai B" dihitung maju, jadi B yang
/// lebih kecil berarti lewat tengah malam. Zona yang berbeda
/// dikonversi dulu ke acuan yang sama; jam tanpa zona
/// dianggap se-zona dengan pasangannya.
fn jawab_selisih_jam(
    tokens: &[String],
    jam: &[JamDinding],
    durasi: &[Durasi],
) -> Option<HasilHitung> {
    let ada = |kata: &str| tokens.iter().any(|t| t == kata);
    if !(ada("selisih") || ada("jarak") || ada("berapa") || ada("lama")) {
        return None;
    }
    let (a, b) = (&jam[0], &jam[1]);
    let mut terpakai = vec![(a.awal, a.akhir), (b.awal, b.akhir)];
    // Durasi yang disebut sekali boleh ikut ("berangkat
    // 06.40 tiba 09.15 perjalanan 2 jam 35 menit berapa
    // lama"); yang dijawab tetap selisih kedua jamnya.
    if durasi.len() == 1 {
        terpakai.push((durasi[0].awal, durasi[0].akhir));
    }
    if !sisa_bersih_waktu(tokens, &terpakai) {
        return None;
    }
    if a.alasan_tidak_sah().is_some() {
        return Some(hasil_jam_tidak_sah(a));
    }
    if b.alasan_tidak_sah().is_some() {
        return Some(hasil_jam_tidak_sah(b));
    }
    let geser_a = a
        .zona
        .map(|z| z.geser_menit)
        .unwrap_or_else(|| b.zona.map(|z| z.geser_menit).unwrap_or(0));
    let geser_b = b
        .zona
        .map(|z| z.geser_menit)
        .unwrap_or_else(|| a.zona.map(|z| z.geser_menit).unwrap_or(0));
    let a_utc = a.menit - geser_a;
    let b_utc = b.menit - geser_b;
    let simetris = ada("antara") && !ada("dari") && !ada("berangkat") && !ada("mulai");
    let selisih = if simetris {
        (b_utc - a_utc).abs()
    } else {
        (b_utc - a_utc).rem_euclid(1440)
    };
    // Penjelasan konversi bila kedua zona disebut dan beda:
    // jam pertama ditulis ulang dalam zona jam kedua.
    let penjelasan = match (a.zona, b.zona) {
        (Some(za), Some(zb)) if za.geser_menit != zb.geser_menit => {
            let a_di_b = (a.menit + zb.geser_menit - za.geser_menit).rem_euclid(1440);
            format!(
                "{} sama dengan pukul {:02}.{:02} {}, jadi ",
                a.sebutan(),
                a_di_b / 60,
                a_di_b % 60,
                zb.nama
            )
        }
        _ => String::new(),
    };
    let durasi_teks = format_durasi_detik(selisih as f64 * 60.0);
    let total = if selisih >= 60 {
        format!(" (total {} menit)", format_angka(selisih as f64))
    } else {
        String::new()
    };
    let lewat = if !simetris && b_utc < a_utc && selisih > 0 {
        ", lewat tengah malam"
    } else {
        ""
    };
    let badan = if selisih == 0 {
        format!(
            "{} dan {} adalah saat yang sama, selisihnya 0 menit, Bos.",
            a.sebutan(),
            b.sebutan()
        )
    } else if simetris {
        format!(
            "selisih antara {} dan {} adalah {durasi_teks}{total}, Bos.",
            a.sebutan(),
            b.sebutan()
        )
    } else if ada("berangkat") && ada("tiba") {
        format!(
            "berangkat {} tiba {}, lama perjalanannya {durasi_teks}{total}{lewat}, Bos.",
            a.sebutan(),
            b.sebutan()
        )
    } else {
        format!(
            "dari {} sampai {} selisihnya {durasi_teks}{total}{lewat}, Bos.",
            a.sebutan(),
            b.sebutan()
        )
    };
    let jawaban = if penjelasan.is_empty() {
        kapital_awal(&badan)
    } else {
        format!("{}{badan}", kapital_awal(&penjelasan))
    };
    Some(HasilHitung {
        nilai: selisih as f64,
        jawaban,
    })
}

/// Satu jam digeser sekian durasi: "pukul 14.20 ditambah 95
/// menit", "3 jam 20 menit sebelum pukul 08.10", "45 menit
/// setelah pukul 23.40", dan perjalanan "berangkat pukul
/// 06.40 perjalanan 2 jam 35 menit tiba jam berapa" beserta
/// kebalikannya. Hasil yang melewati tengah malam disebut
/// hari berikutnya/sebelumnya.
fn jawab_geser_jam(tokens: &[String], jam: &JamDinding, durasi: &Durasi) -> Option<HasilHitung> {
    if !sisa_bersih_waktu(
        tokens,
        &[(jam.awal, jam.akhir), (durasi.awal, durasi.akhir)],
    ) {
        return None;
    }
    // Kata pola di luar rentang jam dan durasi.
    let sisa: Vec<&str> = tokens
        .iter()
        .enumerate()
        .filter(|(i, _)| {
            !(*i >= jam.awal && *i < jam.akhir) && !(*i >= durasi.awal && *i < durasi.akhir)
        })
        .map(|(_, t)| t.as_str())
        .collect();
    let ada = |kata: &str| sisa.contains(&kata);
    // "kurang lebih" berarti kira-kira, bukan pengurangan.
    let kurang_operator = sisa
        .iter()
        .enumerate()
        .any(|(i, t)| *t == "kurang" && sisa.get(i + 1).is_none_or(|n| *n != "lebih"));
    let tiba_sebelum_jam = tokens[..jam.awal]
        .iter()
        .any(|t| t == "tiba" || t == "sampai");
    let berangkat_sesudah = tokens[jam.akhir..]
        .iter()
        .any(|t| t == "berangkat" || t == "keberangkatan");
    let berangkat_sebelum_jam = tokens[..jam.awal]
        .iter()
        .any(|t| t == "berangkat" || t == "keberangkatan");

    #[derive(PartialEq)]
    enum Arah {
        Maju,
        Mundur,
    }
    let (arah, bentuk) = if ada("sebelum") {
        (Arah::Mundur, "sebelum")
    } else if ada("dikurang")
        || ada("dikurangi")
        || ada("dikurangkan")
        || kurang_operator
        || ada("minus")
        || ada("-")
    {
        (Arah::Mundur, "dikurang")
    } else if tiba_sebelum_jam && berangkat_sesudah && ada("berapa") {
        // "tiba pukul 09.15 perjalanan 2 jam 35 menit
        // berangkat jam berapa": jam berangkatnya yang dicari.
        (Arah::Mundur, "tiba")
    } else if ada("setelah") || ada("sesudah") {
        (Arah::Maju, "setelah")
    } else if ada("ditambah") || ada("ditambahkan") || ada("tambah") || ada("plus") || ada("+") {
        (Arah::Maju, "ditambah")
    } else if berangkat_sebelum_jam && (ada("perjalanan") || ada("tiba") || ada("sampai")) {
        (Arah::Maju, "berangkat")
    } else if ada("kemudian") || ada("lagi") || ada("perjalanan") {
        (Arah::Maju, "kemudian")
    } else {
        return None;
    };
    if jam.alasan_tidak_sah().is_some() {
        return Some(hasil_jam_tidak_sah(jam));
    }
    let tanda = if arah == Arah::Maju { 1.0 } else { -1.0 };
    let hasil_detik = jam.menit as f64 * 60.0 + tanda * durasi.detik;
    let (tulisan_hasil, geser_hari) = jam_hasil(hasil_detik);
    let zona_hasil = jam.zona.map(|z| format!(" {}", z.nama)).unwrap_or_default();
    let hasil = format!(
        "pukul {tulisan_hasil}{zona_hasil}{}",
        keterangan_hari(geser_hari)
    );
    let jawaban = match bentuk {
        "sebelum" => format!(
            "{} sebelum {} adalah {hasil}, Bos.",
            durasi.sebutan,
            jam.sebutan()
        ),
        "dikurang" => format!(
            "{} dikurang {} adalah {hasil}, Bos.",
            jam.sebutan(),
            durasi.sebutan
        ),
        "ditambah" => format!(
            "{} ditambah {} adalah {hasil}, Bos.",
            jam.sebutan(),
            durasi.sebutan
        ),
        "setelah" => format!(
            "{} setelah {} adalah {hasil}, Bos.",
            durasi.sebutan,
            jam.sebutan()
        ),
        "berangkat" => format!(
            "Berangkat {}, perjalanan {}, tiba {hasil}, Bos.",
            jam.sebutan(),
            durasi.sebutan
        ),
        "tiba" => format!(
            "Tiba {} dengan perjalanan {} berarti berangkat {hasil}, Bos.",
            jam.sebutan(),
            durasi.sebutan
        ),
        _ => format!(
            "{} kemudian dari {} adalah {hasil}, Bos.",
            durasi.sebutan,
            jam.sebutan()
        ),
    };
    Some(HasilHitung {
        nilai: hasil_detik.rem_euclid(86_400.0) / 60.0,
        jawaban: kapital_awal(&jawaban),
    })
}

/// Satu jam dikonversi antar zona: "jam 19.00 WIB sama dengan
/// jam berapa WIT", "pukul 10.00 WITA dalam WIB jam berapa",
/// "jam 08.15 UTC berapa WIB". Zona sumber boleh menempel di
/// jamnya atau disebut lepas sebelum zona tujuannya.
fn jawab_zona_jam(tokens: &[String], jam: &JamDinding) -> Option<HasilHitung> {
    let lepas = cari_zona_lepas(tokens, std::slice::from_ref(jam));
    let (sumber, tujuan, rentang_zona, anggapan) = match (jam.zona, lepas.len()) {
        (Some(sumber), 1) => (sumber, lepas[0].0, vec![(lepas[0].1, lepas[0].2)], ""),
        (None, 2) => (
            lepas[0].0,
            lepas[1].0,
            vec![(lepas[0].1, lepas[0].2), (lepas[1].1, lepas[1].2)],
            "",
        ),
        // Zona sumber tidak disebut ("pukul 19.00 sama dengan
        // jam berapa WIT"): dianggap WIB dan anggapannya
        // dinyatakan terang di jawaban, bukan diam-diam.
        (None, 1) => (
            ZONA_WIB,
            lepas[0].0,
            vec![(lepas[0].1, lepas[0].2)],
            "dianggap ",
        ),
        _ => return None,
    };
    let ada = |kata: &str| tokens.iter().any(|t| t == kata);
    if !(ada("berapa")
        || ada("sama")
        || ada("dalam")
        || ada("ke")
        || ada("menjadi")
        || ada("jadi")
        || ada("konversi")
        || ada("ubah"))
    {
        return None;
    }
    let mut terpakai = vec![(jam.awal, jam.akhir)];
    terpakai.extend(rentang_zona);
    if !sisa_bersih_waktu(tokens, &terpakai) {
        return None;
    }
    if jam.alasan_tidak_sah().is_some() {
        return Some(hasil_jam_tidak_sah(jam));
    }
    let hasil_menit = jam.menit + tujuan.geser_menit - sumber.geser_menit;
    let geser_hari = hasil_menit.div_euclid(1440);
    let dalam_hari = hasil_menit.rem_euclid(1440);
    let sebutan_sumber = if jam.zona.is_some() {
        jam.sebutan()
    } else {
        format!("{} {}", jam.tulisan, sumber.nama)
    };
    Some(HasilHitung {
        nilai: dalam_hari as f64,
        jawaban: kapital_awal(&format!(
            "{}{} sama dengan pukul {:02}.{:02} {}{}, Bos.",
            anggapan,
            sebutan_sumber,
            dalam_hari / 60,
            dalam_hari % 60,
            tujuan.nama,
            keterangan_hari(geser_hari)
        )),
    })
}

/// Selisih dua zona tanpa jam eksplisit: "selisih WIB dan
/// WIT berapa jam".
fn jawab_selisih_zona(tokens: &[String]) -> Option<HasilHitung> {
    let lepas = cari_zona_lepas(tokens, &[]);
    if lepas.len() != 2 {
        return None;
    }
    let ada = |kata: &str| tokens.iter().any(|t| t == kata);
    if !(ada("selisih") || ada("jarak") || ada("beda") || ada("perbedaan") || ada("berapa")) {
        return None;
    }
    if !sisa_bersih_waktu(
        tokens,
        &[(lepas[0].1, lepas[0].2), (lepas[1].1, lepas[1].2)],
    ) {
        return None;
    }
    let (a, b) = (lepas[0].0, lepas[1].0);
    let selisih = (b.geser_menit - a.geser_menit).abs();
    let (cepat, lambat) = if a.geser_menit >= b.geser_menit {
        (a, b)
    } else {
        (b, a)
    };
    let durasi_teks = format_durasi_detik(selisih as f64 * 60.0);
    let total = if selisih >= 60 {
        format!(" (total {} menit)", format_angka(selisih as f64))
    } else {
        String::new()
    };
    Some(HasilHitung {
        nilai: selisih as f64,
        jawaban: format!(
            "Selisih {} dan {} adalah {durasi_teks}{total}, Bos: jam di {} lebih cepat dari {}.",
            a.nama, b.nama, cepat.nama, lambat.nama
        ),
    })
}

/// Konversi durasi yang belum tertangani konversi satuan
/// biasa: durasi majemuk ("dua jam empat puluh lima menit
/// berapa menit" = 165, bukan 120) dan menit/detik besar ke
/// satuan di atasnya dengan jawaban majemuk ("150 menit
/// berapa jam" = 2 jam 30 menit). Bentuk sederhana yang
/// sudah benar ("2 jam berapa menit", "satu setengah jam
/// berapa menit") dibiarkan ke konversi biasa.
fn jawab_konversi_durasi(tokens: &[String], durasi: &Durasi) -> Option<HasilHitung> {
    // Satuan tujuan di luar rentang durasi, tepat satu.
    let tujuan: Vec<(usize, &str)> = tokens
        .iter()
        .enumerate()
        .filter(|(i, t)| !(*i >= durasi.awal && *i < durasi.akhir) && faktor_detik(t).is_some())
        .map(|(i, t)| (i, t.as_str()))
        .collect();
    if tujuan.len() != 1 {
        return None;
    }
    let (pos_tujuan, nama_tujuan) = tujuan[0];
    let ada = |kata: &str| tokens.iter().any(|t| t == kata);
    if !(ada("berapa")
        || ada("ke")
        || ada("menjadi")
        || ada("konversi")
        || ada("ubah")
        || ada("sama"))
    {
        return None;
    }
    if !sisa_bersih_waktu(
        tokens,
        &[(durasi.awal, durasi.akhir), (pos_tujuan, pos_tujuan + 1)],
    ) {
        return None;
    }
    let faktor = faktor_detik(nama_tujuan)?;
    let nilai = durasi.detik / faktor;
    let majemuk = durasi.kelompok > 1;
    let besar = match nama_tujuan {
        "jam" => durasi.detik >= 3_600.0,
        "menit" => durasi.detik >= 60.0 && durasi.detik % 60.0 != 0.0,
        "hari" => durasi.detik >= 86_400.0,
        _ => false,
    };
    if !majemuk && !besar {
        return None;
    }
    // Jawaban majemuk hanya bila menambah keterangan:
    // "150 menit = 2 jam 30 menit (2,5 jam)", tetapi sumber
    // yang sudah majemuk tidak diulang ("2 jam 30 menit =
    // 2,5 jam").
    let majemuk_teks = format_durasi_detik(durasi.detik);
    let hasil = match nama_tujuan {
        "jam" | "hari" | "menit"
            if durasi.detik % faktor != 0.0 && majemuk_teks != durasi.sebutan =>
        {
            format!("{majemuk_teks} ({} {nama_tujuan})", format_angka(nilai))
        }
        _ => format!("{} {}", format_angka(nilai), nama_tujuan),
    };
    Some(HasilHitung {
        nilai,
        jawaban: format!("{} = {hasil}, Bos.", durasi.sebutan),
    })
}

/// Keberadaan satu jam: "apakah pukul 25.70 sah", dan jam
/// mustahil yang ditanyakan begitu saja ("pukul 25.70 jam
/// berapa") dijelaskan tidak adanya. Jam sah yang hanya
/// disebut tanpa pola tidak dijawab di sini.
fn jawab_keberadaan_jam(tokens: &[String], jam: &JamDinding) -> Option<HasilHitung> {
    let ada = |kata: &str| tokens.iter().any(|t| t == kata);
    let tanya_keberadaan = ada("apakah") || ada("sah") || ada("valid") || ada("ada");
    if !tanya_keberadaan && !(jam.alasan_tidak_sah().is_some() && ada("berapa")) {
        return None;
    }
    if !sisa_bersih_waktu(tokens, &[(jam.awal, jam.akhir)]) {
        return None;
    }
    if jam.alasan_tidak_sah().is_some() {
        return Some(hasil_jam_tidak_sah(jam));
    }
    Some(HasilHitung {
        nilai: 1.0,
        jawaban: format!("Ada, Bos: {} adalah jam yang sah.", jam.sebutan()),
    })
}

/// Jawab pertanyaan waktu jam eksplisit. None bila kalimatnya
/// bukan pola waktu di atas, supaya rute lain tetap jalan.
fn jawab_waktu(teks: &str) -> Option<HasilHitung> {
    let tokens = token(teks);
    if tokens.len() > 40 {
        return None;
    }
    if tokens.iter().any(|t| KATA_PERINTAH.contains(&t.as_str())) {
        return None;
    }
    let jam = cari_jam(&tokens);
    let durasi = cari_durasi(&tokens, &jam);
    match (jam.len(), durasi.len()) {
        (2, 0) | (2, 1) => jawab_selisih_jam(&tokens, &jam, &durasi),
        (1, 1) => jawab_geser_jam(&tokens, &jam[0], &durasi[0]),
        (1, 0) => {
            jawab_zona_jam(&tokens, &jam[0]).or_else(|| jawab_keberadaan_jam(&tokens, &jam[0]))
        }
        (0, 1) => {
            jawab_selisih_zona(&tokens).or_else(|| jawab_konversi_durasi(&tokens, &durasi[0]))
        }
        (0, 0) => jawab_selisih_zona(&tokens),
        _ => None,
    }
}

/// Perintah yang memuat jam atau tanggal-jam tetap
/// perintah, bukan pertanyaan hitung.
const KATA_PERINTAH: &[&str] = &[
    "jadwalkan",
    "menjadwalkan",
    "ingatkan",
    "mengingatkan",
    "catat",
    "mencatat",
    "alarm",
    "bangunkan",
    "pasang",
    "setel",
    "nyalakan",
    "matikan",
];

/// Penalaran gabungan tanggal dan jam Bahasa Indonesia:
/// selisih dua titik tanggal-jam ("berapa lama dari 30
/// Desember 2026 pukul 08.00 sampai 1 Januari 2027 pukul
/// 10.30", "selisih waktu antara ... dan ...") dan satu
/// titik digeser sekian durasi ("30 Desember 2026 pukul
/// 22.00 ditambah lima jam jadi kapan", "2 hari 3 jam
/// sebelum 1 Januari 2027 pukul 10.00"). Durasi boleh
/// menit, jam, hari, minggu, majemuk, digit atau dieja.
/// Hasil geser disebut lengkap dengan nama hari; selisih
/// disebut hari+jam+menit plus total jam dan total menit.
/// Lintas tengah malam, akhir bulan, akhir tahun, dan 29
/// Februari kabisat dihitung dari nomor hari sipil yang
/// sama dengan penalaran tanggal, jadi selalu konsisten.
///
/// Polanya sengaja ketat seperti penalaran tanggal dan
/// waktu: tanggal dan jam wajib menempel sebagai satu
/// titik, sisa kalimat di luar pola hanya boleh kata
/// tanya/pengisi yang dikenal, selisih wajib memuat kata
/// tanya/selisih, dan geser wajib memuat kata arahnya.
/// Perintah yang kebetulan memuat tanggal-jam
/// ("jadwalkan rapat 30 Desember 2026 pukul 08.00",
/// "ingatkan aku ...") dan pernyataan tanpa tanya tidak
/// ditelan di sini. Tanggal bentuk angka "30/12/2026" dan
/// "30.12.2026" ikut dibaca sebagai titik bila jamnya
/// menempel; tanpa jam bentuk itu tetap bukan pola ini.
#[derive(Debug, Clone)]
struct TitikWaktu {
    tanggal: Tanggal,
    jam: JamDinding,
    awal: usize,
    akhir: usize,
}

impl TitikWaktu {
    fn sebutan(&self) -> String {
        format!("{} {}", self.tanggal.sebutan(), self.jam.sebutan())
    }

    /// Menit titik ini sejak 1 Januari 1970 pukul 00.00,
    /// dikurangi geseran zonanya. Pukul 24.00 bergeser
    /// sendiri ke hari berikutnya karena menitnya 1440.
    fn menit_total(&self, geser_zona: i64) -> i64 {
        self.tanggal.nomor_hari() * 1440 + self.jam.menit - geser_zona
    }
}

/// Tanggal bentuk angka: "30/12/2026" (tertokenisasi
/// "30 / 12 / 2026") dan "30.12.2026" (satu token).
/// Bulan di luar 1--12 bukan tanggal di sini; hari yang
/// mustahil (32/01/2027, 29/02/2027) tetap dibaca supaya
/// bisa dijelaskan tidak adanya.
fn cari_tanggal_angka(tokens: &[String]) -> Vec<Tanggal> {
    fn digit(t: &str, maks: usize) -> Option<i64> {
        if t.is_empty() || t.len() > maks || !t.chars().all(|c| c.is_ascii_digit()) {
            return None;
        }
        t.parse().ok()
    }
    let mut hasil = Vec::new();
    let mut i = 0usize;
    while i < tokens.len() {
        let mut tanggal = None;
        // Bentuk garis miring.
        if i + 4 < tokens.len() && tokens[i + 1] == "/" && tokens[i + 3] == "/" {
            if let (Some(hari), Some(bulan), Some(tahun)) = (
                digit(&tokens[i], 2),
                digit(&tokens[i + 2], 2),
                digit(&tokens[i + 4], 4),
            ) {
                if tokens[i + 4].len() == 4 && tahun >= 1000 && (1..=12).contains(&bulan) {
                    tanggal = Some(Tanggal {
                        hari,
                        bulan: bulan as u32,
                        tahun,
                        awal: i,
                        akhir: i + 5,
                    });
                }
            }
        }
        // Bentuk titik satu token.
        if tanggal.is_none() {
            let bagian: Vec<&str> = tokens[i].split('.').collect();
            if bagian.len() == 3 {
                if let (Some(hari), Some(bulan), Some(tahun)) = (
                    digit(bagian[0], 2),
                    digit(bagian[1], 2),
                    digit(bagian[2], 4),
                ) {
                    if bagian[2].len() == 4 && tahun >= 1000 && (1..=12).contains(&bulan) {
                        tanggal = Some(Tanggal {
                            hari,
                            bulan: bulan as u32,
                            tahun,
                            awal: i,
                            akhir: i + 1,
                        });
                    }
                }
            }
        }
        match tanggal {
            Some(tanggal) => {
                i = tanggal.akhir;
                hasil.push(tanggal);
            }
            None => i += 1,
        }
    }
    hasil
}

/// Semua titik tanggal-jam dalam token: satu tanggal dan
/// satu jam yang menempel, urutan mana pun, boleh dipisah
/// satu kata "pada"/"tanggal" ("pukul 08.00 tanggal 30
/// Desember 2026"). Mengembalikan titiknya beserta banyak
/// tanggal dan jam yang terbaca, supaya pemanggil bisa
/// menolak kalimat yang memuat tanggal atau jam lepas di
/// luar titik.
fn cari_titik(tokens: &[String]) -> (Vec<TitikWaktu>, usize, usize) {
    let mut tanggal = cari_tanggal(tokens);
    tanggal.extend(cari_tanggal_angka(tokens));
    tanggal.sort_by_key(|t| t.awal);
    let jam = cari_jam(tokens);
    let banyak_tanggal = tanggal.len();
    let banyak_jam = jam.len();
    let mut titik = Vec::new();
    let mut jam_terpakai = vec![false; jam.len()];
    for t in &tanggal {
        for (j, jam_ini) in jam.iter().enumerate() {
            if jam_terpakai[j] {
                continue;
            }
            let menempel = jam_ini.awal == t.akhir
                || t.awal == jam_ini.akhir
                || (jam_ini.awal == t.akhir + 1
                    && matches!(tokens[t.akhir].as_str(), "pada" | "tanggal"))
                || (t.awal == jam_ini.akhir + 1
                    && matches!(tokens[jam_ini.akhir].as_str(), "pada" | "tanggal"));
            if menempel {
                jam_terpakai[j] = true;
                titik.push(TitikWaktu {
                    tanggal: *t,
                    jam: jam_ini.clone(),
                    awal: t.awal.min(jam_ini.awal),
                    akhir: t.akhir.max(jam_ini.akhir),
                });
                break;
            }
        }
    }
    titik.sort_by_key(|t| t.awal);
    (titik, banyak_tanggal, banyak_jam)
}

/// Faktor detik satuan durasi gabungan: sama dengan
/// durasi waktu, ditambah minggu.
fn faktor_detik_gabungan(satuan: &str) -> Option<f64> {
    if satuan == "minggu" {
        Some(7.0 * 86_400.0)
    } else {
        faktor_detik(satuan)
    }
}

/// Baca durasi gabungan mulai di token `i`: kelompok
/// angka+satuan berurutan, boleh dipisah "dan", satuan
/// detik/menit/jam/hari/minggu, angka digit, dieja, atau
/// pecahan kata ("setengah jam", "satu setengah jam",
/// "1 jam setengah"), plus bentuk menyatu sejam/semenit/
/// sehari/seminggu.
fn baca_durasi_gabungan(tokens: &[String], i: usize) -> Option<Durasi> {
    let menyatu = match tokens.get(i).map(String::as_str) {
        Some("sejam") => Some((3_600.0, "1 jam")),
        Some("semenit") => Some((60.0, "1 menit")),
        Some("sehari") => Some((86_400.0, "1 hari")),
        Some("seminggu") => Some((7.0 * 86_400.0, "1 minggu")),
        _ => None,
    };
    if let Some((detik, sebutan)) = menyatu {
        return Some(Durasi {
            detik,
            kelompok: 1,
            sebutan: sebutan.to_string(),
            awal: i,
            akhir: i + 1,
        });
    }
    let mut detik = 0.0f64;
    let mut kelompok = 0usize;
    let mut bagian: Vec<String> = Vec::new();
    let mut pos = i;
    loop {
        let (nilai, pakai) = urai_angka_kata(tokens.get(pos..)?)?;
        if !(0.0..=1_000_000.0).contains(&nilai) {
            return None;
        }
        let satuan = tokens.get(pos + pakai).map(String::as_str)?;
        let faktor = faktor_detik_gabungan(satuan)?;
        detik += nilai * faktor;
        kelompok += 1;
        bagian.push(format!("{} {}", format_angka(nilai), satuan));
        pos += pakai + 1;
        if satuan == "jam"
            && tokens.get(pos).is_some_and(|t| t == "setengah")
            && tokens
                .get(pos + 1)
                .is_none_or(|t| faktor_detik_gabungan(t).is_none())
        {
            detik += 1_800.0;
            kelompok += 1;
            bagian.push("30 menit".to_string());
            pos += 1;
        }
        let berikut = if tokens.get(pos).is_some_and(|t| t == "dan") {
            pos + 1
        } else {
            pos
        };
        let ada_kelompok =
            urai_angka_kata(tokens.get(berikut..).unwrap_or(&[])).is_some_and(|(_, pakai)| {
                tokens
                    .get(berikut + pakai)
                    .is_some_and(|t| faktor_detik_gabungan(t).is_some())
            });
        if !ada_kelompok {
            break;
        }
        pos = berikut;
    }
    // Seratus tahun lebih bukan durasi yang masuk akal
    // untuk pertanyaan geser tanggal-jam.
    if kelompok == 0 || detik > 36_600.0 * 86_400.0 {
        return None;
    }
    Some(Durasi {
        detik,
        kelompok,
        sebutan: bagian.join(" "),
        awal: i,
        akhir: pos,
    })
}

/// Semua durasi gabungan di luar rentang titik,
/// berurutan dan tidak tumpang tindih.
fn cari_durasi_gabungan(tokens: &[String], titik: &[TitikWaktu]) -> Vec<Durasi> {
    let mut hasil = Vec::new();
    let mut i = 0usize;
    while i < tokens.len() {
        if titik.iter().any(|t| i >= t.awal && i < t.akhir) {
            i += 1;
            continue;
        }
        match baca_durasi_gabungan(tokens, i) {
            Some(durasi) => {
                i = durasi.akhir;
                hasil.push(durasi);
            }
            None => i += 1,
        }
    }
    hasil
}

/// Apakah semua token di luar rentang `terpakai` termasuk
/// kata sisa yang diizinkan penalaran tanggal maupun
/// waktu, ditambah "minggu".
fn sisa_bersih_gabungan(tokens: &[String], terpakai: &[(usize, usize)]) -> bool {
    tokens.iter().enumerate().all(|(i, t)| {
        terpakai.iter().any(|&(awal, akhir)| i >= awal && i < akhir)
            || SISA_IZIN.contains(&t.as_str())
            || SISA_IZIN_WAKTU.contains(&t.as_str())
            || t == "minggu"
    })
}

/// Tanggal-jam yang mustahil dalam titik ini, bila ada:
/// tanggalnya dinilai lebih dulu, lalu jamnya.
fn hasil_titik_tidak_sah(titik: &TitikWaktu) -> Option<HasilHitung> {
    if titik.tanggal.alasan_tidak_sah().is_some() {
        return Some(hasil_tanggal_tidak_sah(&titik.tanggal));
    }
    if titik.jam.alasan_tidak_sah().is_some() {
        return Some(hasil_jam_tidak_sah(&titik.jam));
    }
    None
}

/// Sebutan lengkap satu saat dari total detik sejak 1
/// Januari 1970 pukul 00.00: "Kamis, 31 Desember 2026
/// pukul 03.00". Detik sisa yang bukan nol ditulis
/// "pukul 03.00.30".
fn sebutan_saat(total_detik: i64, zona: Option<ZonaWaktu>) -> String {
    let nomor = total_detik.div_euclid(86_400);
    let dalam_hari = total_detik.rem_euclid(86_400);
    let (tahun, bulan, hari) = sipil_dari_nomor_hari(nomor);
    let jam = dalam_hari / 3_600;
    let menit = dalam_hari % 3_600 / 60;
    let detik = dalam_hari % 60;
    let tulisan_jam = if detik == 0 {
        format!("pukul {jam:02}.{menit:02}")
    } else {
        format!("pukul {jam:02}.{menit:02}.{detik:02}")
    };
    let zona = zona.map(|z| format!(" {}", z.nama)).unwrap_or_default();
    format!(
        "{}, {} {} {} {}{}",
        nama_hari(nomor),
        hari,
        NAMA_BULAN[(bulan - 1) as usize],
        tahun,
        tulisan_jam,
        zona
    )
}

/// Total jam dari total menit: bilangan eksak bila
/// desimalnya berhenti ("50,5"), selain itu dibulatkan
/// dua desimal dan ditandai kira-kira ("±0,33").
fn total_jam_teks(total_menit: i64) -> String {
    if total_menit % 3 == 0 {
        format_angka(total_menit as f64 / 60.0)
    } else {
        let bulat = (total_menit as f64 / 60.0 * 100.0).round() / 100.0;
        format!("±{}", format_angka(bulat))
    }
}

/// Komponen selisih mutlak dalam menit: "2 hari 2 jam 30
/// menit", ketiganya selalu disebut termasuk yang nol.
fn komponen_selisih(total_menit: i64) -> String {
    let mutlak = total_menit.abs();
    format!(
        "{} hari {} jam {} menit",
        mutlak / 1440,
        mutlak % 1440 / 60,
        mutlak % 60
    )
}

/// Selisih dua titik tanggal-jam. Bentuk "antara A dan B"
/// simetris (nilai mutlak); bentuk arah "dari A sampai
/// B" dan "berangkat A tiba B" berarah, dan arah mundur
/// dinyatakan terang-terangan, bukan dibalik diam-diam.
/// Zona yang berbeda dikonversi dulu ke acuan yang sama;
/// titik tanpa zona dianggap se-zona dengan pasangannya.
fn jawab_selisih_titik(
    tokens: &[String],
    titik: &[TitikWaktu],
    durasi: &[Durasi],
) -> Option<HasilHitung> {
    let (a, b) = (&titik[0], &titik[1]);
    let mut terpakai = vec![(a.awal, a.akhir), (b.awal, b.akhir)];
    // Durasi yang disebut sekali boleh ikut ("berangkat
    // ... tiba ... perjalanan 2 hari berapa lama"); yang
    // dijawab tetap selisih kedua titiknya.
    if durasi.len() == 1 {
        terpakai.push((durasi[0].awal, durasi[0].akhir));
    }
    if !sisa_bersih_gabungan(tokens, &terpakai) {
        return None;
    }
    let sisa: Vec<&str> = tokens
        .iter()
        .enumerate()
        .filter(|(i, _)| {
            !terpakai
                .iter()
                .any(|&(awal, akhir)| *i >= awal && *i < akhir)
        })
        .map(|(_, t)| t.as_str())
        .collect();
    let ada = |kata: &str| sisa.contains(&kata);
    // Tanpa kata tanya/selisih kalimatnya pernyataan,
    // bukan pertanyaan: "perjalanan dari A sampai B"
    // tidak dijawab di sini.
    if !(ada("selisih") || ada("selisihnya") || ada("jarak") || ada("berapa") || ada("lama")) {
        return None;
    }
    if let Some(hasil) = hasil_titik_tidak_sah(a) {
        return Some(hasil);
    }
    if let Some(hasil) = hasil_titik_tidak_sah(b) {
        return Some(hasil);
    }
    let geser_a = a
        .jam
        .zona
        .map(|z| z.geser_menit)
        .unwrap_or_else(|| b.jam.zona.map(|z| z.geser_menit).unwrap_or(0));
    let geser_b = b
        .jam
        .zona
        .map(|z| z.geser_menit)
        .unwrap_or_else(|| a.jam.zona.map(|z| z.geser_menit).unwrap_or(0));
    let selisih_mentah = b.menit_total(geser_b) - a.menit_total(geser_a);
    let simetris = ada("antara") && !ada("dari") && !ada("berangkat") && !ada("mulai");
    let selisih = if simetris {
        selisih_mentah.abs()
    } else {
        selisih_mentah
    };
    // Penjelasan konversi bila kedua zona disebut dan
    // beda: titik pertama ditulis ulang dalam zona titik
    // kedua, tanggalnya ikut bergeser bila perlu.
    let penjelasan = match (a.jam.zona, b.jam.zona) {
        (Some(za), Some(zb)) if za.geser_menit != zb.geser_menit => {
            let a_di_b = a.menit_total(za.geser_menit) + zb.geser_menit;
            format!(
                "{} sama dengan {}, jadi ",
                a.sebutan(),
                sebutan_saat(a_di_b * 60, Some(zb))
            )
        }
        _ => String::new(),
    };
    let komponen = komponen_selisih(selisih);
    let total = format!(
        "(total {} jam atau {} menit)",
        total_jam_teks(selisih.abs()),
        format_angka(selisih.abs() as f64)
    );
    let badan = if selisih == 0 {
        format!(
            "{} dan {} adalah saat yang sama, selisihnya {komponen} {total}, Bos.",
            a.sebutan(),
            b.sebutan()
        )
    } else if simetris {
        format!(
            "selisih antara {} dan {} adalah {komponen} {total}, Bos.",
            a.sebutan(),
            b.sebutan()
        )
    } else if selisih < 0 {
        format!(
            "dari {} ke {} arahnya mundur, Bos: {} lebih awal {komponen} {total}, jadi selisihnya {} menit.",
            a.sebutan(),
            b.sebutan(),
            b.sebutan(),
            format_angka(selisih as f64)
        )
    } else if ada("berangkat") && ada("tiba") {
        format!(
            "berangkat {} tiba {}, lama perjalanannya {komponen} {total}, Bos.",
            a.sebutan(),
            b.sebutan()
        )
    } else {
        format!(
            "dari {} sampai {} selisihnya {komponen} {total}, Bos.",
            a.sebutan(),
            b.sebutan()
        )
    };
    let jawaban = if penjelasan.is_empty() {
        kapital_awal(&badan)
    } else {
        format!("{}{badan}", kapital_awal(&penjelasan))
    };
    Some(HasilHitung {
        nilai: selisih as f64,
        jawaban,
    })
}

/// Satu titik digeser sekian durasi: "<titik> ditambah/
/// dikurangi <durasi>", "<durasi> setelah/sebelum
/// <titik>", "setelah <durasi> dari <titik>", "<titik>,
/// <durasi> kemudian", dan perjalanan "berangkat <titik>
/// perjalanan <durasi> tiba kapan" beserta kebalikannya.
/// Kata arah yang bertentangan membuat kalimatnya bukan
/// pola ini.
fn jawab_geser_titik(
    tokens: &[String],
    titik: &TitikWaktu,
    durasi: &Durasi,
) -> Option<HasilHitung> {
    let terpakai = [(titik.awal, titik.akhir), (durasi.awal, durasi.akhir)];
    if !sisa_bersih_gabungan(tokens, &terpakai) {
        return None;
    }
    let kata_di = |i: usize| -> Option<&str> {
        if terpakai.iter().any(|&(awal, akhir)| i >= awal && i < akhir) {
            None
        } else {
            tokens.get(i).map(String::as_str)
        }
    };
    let sisa_ada = |kata: &str| {
        tokens
            .iter()
            .enumerate()
            .any(|(i, t)| kata_di(i).is_some() && t == kata)
    };
    // Sinyal arah: (maju?, bentuk). Semua sinyal yang
    // terbaca wajib searah.
    let mut sinyal: Vec<(bool, &'static str)> = Vec::new();
    // Operator tepat sebelum durasi: "ditambah 2 jam",
    // "dikurangi lima jam", "+ 2 hari". "kurang lebih"
    // berarti kira-kira, bukan pengurangan.
    if durasi.awal > 0 {
        match kata_di(durasi.awal - 1) {
            Some("ditambah" | "ditambahkan" | "tambah" | "plus" | "+") => {
                sinyal.push((true, "ditambah"));
            }
            Some("dikurang" | "dikurangi" | "dikurangkan" | "minus" | "-") => {
                sinyal.push((false, "dikurang"));
            }
            // Kata sesudah "kurang" adalah awal durasi,
            // jadi bukan "kurang lebih" (kira-kira).
            Some("kurang") => {
                sinyal.push((false, "dikurang"));
            }
            Some("setelah" | "sesudah") => {
                sinyal.push((true, "setelah_durasi"));
            }
            _ => {}
        }
    }
    // Kata arah tepat sesudah durasi menuju titik:
    // "5 jam setelah <titik>", "2 hari sebelum <titik>",
    // "2 jam lagi dari <titik>", "3 jam kemudian <titik>".
    if let Some(kata) = kata_di(durasi.akhir) {
        let arah = match kata {
            "setelah" | "sesudah" => Some((true, "setelah")),
            "sebelum" => Some((false, "sebelum")),
            "kemudian" | "lalu" | "lagi" => Some((true, "kemudian_dari")),
            _ => None,
        };
        if let Some((maju, bentuk)) = arah {
            // Sesudah kata arah boleh ada satu kata pengisi
            // sebelum titiknya menempel.
            let sesudah_arah = durasi.akhir + 1;
            let menempel = titik.awal == sesudah_arah
                || (titik.awal == sesudah_arah + 1
                    && matches!(kata_di(sesudah_arah), Some("dari" | "tanggal" | "pada")));
            if menempel {
                sinyal.push((maju, bentuk));
            }
        }
    }
    // Durasi sesudah titik dengan kata lanjutan:
    // "<titik>, 2 jam kemudian jadi kapan".
    if durasi.awal >= titik.akhir
        && matches!(kata_di(durasi.akhir), Some("kemudian" | "lalu" | "lagi"))
    {
        sinyal.push((true, "kemudian"));
    }
    // Perjalanan: berangkat di titik ini berarti tiba
    // sesudah durasi; tiba di titik ini berarti berangkat
    // sebelum durasi.
    let berangkat_sebelum_titik = tokens[..titik.awal]
        .iter()
        .enumerate()
        .any(|(i, t)| kata_di(i).is_some() && (t == "berangkat" || t == "keberangkatan"));
    let tiba_sebelum_titik = tokens[..titik.awal]
        .iter()
        .enumerate()
        .any(|(i, t)| kata_di(i).is_some() && (t == "tiba" || t == "kedatangan"));
    if berangkat_sebelum_titik && (sisa_ada("perjalanan") || sisa_ada("tiba")) {
        sinyal.push((true, "berangkat"));
    }
    if tiba_sebelum_titik && sisa_ada("berangkat") {
        sinyal.push((false, "tiba"));
    }
    let (maju, bentuk) = sinyal.first().copied()?;
    if sinyal.iter().any(|(arah, _)| *arah != maju) {
        return None;
    }
    if let Some(hasil) = hasil_titik_tidak_sah(titik) {
        return Some(hasil);
    }
    let tanda = if maju { 1.0 } else { -1.0 };
    let geser_zona = titik.jam.zona.map(|z| z.geser_menit).unwrap_or(0);
    let hasil_detik = (titik.menit_total(geser_zona) as f64 * 60.0 + tanda * durasi.detik).round()
        as i64
        + geser_zona * 60;
    let hasil = sebutan_saat(hasil_detik, titik.jam.zona);
    let jawaban = match bentuk {
        "ditambah" => format!(
            "{} ditambah {} adalah {hasil}, Bos.",
            titik.sebutan(),
            durasi.sebutan
        ),
        "dikurang" => format!(
            "{} dikurang {} adalah {hasil}, Bos.",
            titik.sebutan(),
            durasi.sebutan
        ),
        "setelah" => format!(
            "{} setelah {} adalah {hasil}, Bos.",
            durasi.sebutan,
            titik.sebutan()
        ),
        "sebelum" => format!(
            "{} sebelum {} adalah {hasil}, Bos.",
            durasi.sebutan,
            titik.sebutan()
        ),
        "setelah_durasi" => format!(
            "Setelah {} dari {} adalah {hasil}, Bos.",
            durasi.sebutan,
            titik.sebutan()
        ),
        "kemudian" => format!(
            "{}, {} kemudian adalah {hasil}, Bos.",
            titik.sebutan(),
            durasi.sebutan
        ),
        "kemudian_dari" => format!(
            "{} kemudian dari {} adalah {hasil}, Bos.",
            durasi.sebutan,
            titik.sebutan()
        ),
        "berangkat" => format!(
            "Berangkat {}, perjalanan {}, tiba {hasil}, Bos.",
            titik.sebutan(),
            durasi.sebutan
        ),
        _ => format!(
            "Tiba {} dengan perjalanan {} berarti berangkat {hasil}, Bos.",
            titik.sebutan(),
            durasi.sebutan
        ),
    };
    Some(HasilHitung {
        nilai: hasil_detik as f64 / 60.0,
        jawaban: kapital_awal(&jawaban),
    })
}

/// Jawab pertanyaan gabungan tanggal-jam eksplisit. None
/// bila kalimatnya bukan pola gabungan di atas, supaya
/// penalaran tanggal dan waktu terpisah tetap berjalan
/// seperti semula.
fn jawab_tanggal_jam(teks: &str) -> Option<HasilHitung> {
    let tokens = token(teks);
    if tokens.len() > 48 {
        return None;
    }
    if tokens.iter().any(|t| KATA_PERINTAH.contains(&t.as_str())) {
        return None;
    }
    let (titik, banyak_tanggal, banyak_jam) = cari_titik(&tokens);
    // Tanggal atau jam lepas di luar titik berarti
    // kalimatnya bukan pola gabungan murni.
    if titik.is_empty() || banyak_tanggal != titik.len() || banyak_jam != titik.len() {
        return None;
    }
    let durasi = cari_durasi_gabungan(&tokens, &titik);
    match (titik.len(), durasi.len()) {
        (2, 0) | (2, 1) => jawab_selisih_titik(&tokens, &titik, &durasi),
        (1, 1) => jawab_geser_titik(&tokens, &titik[0], &durasi[0]),
        _ => None,
    }
}

/// Jenis ringkasan daftar angka yang ditanyakan.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum JenisStatistik {
    RataRata,
    Median,
    Modus,
    Jangkauan,
    Rentang,
    Terbesar,
    Terkecil,
    Jumlah,
    Total,
}

/// Cari frasa penanda ringkasan daftar angka. Frasa terpanjang
/// di posisi yang sama didahulukan ("jumlah total" bukan
/// "jumlah" saja, "rata - rata" hasil normalisasi tanda hubung
/// bukan dua kata lepas). Mengembalikan jenis dan rentang
/// token frasanya.
fn cari_penanda_statistik(tokens: &[String]) -> Option<(JenisStatistik, usize, usize)> {
    const FRASA: &[(&[&str], JenisStatistik)] = &[
        (&["rata", "-", "rata"], JenisStatistik::RataRata),
        (&["jumlah", "total"], JenisStatistik::Jumlah),
        (&["total", "jumlah"], JenisStatistik::Total),
        (&["paling", "besar"], JenisStatistik::Terbesar),
        (&["paling", "kecil"], JenisStatistik::Terkecil),
        (&["rata", "rata"], JenisStatistik::RataRata),
        (&["rerata"], JenisStatistik::RataRata),
        (&["median"], JenisStatistik::Median),
        (&["modus"], JenisStatistik::Modus),
        (&["jangkauan"], JenisStatistik::Jangkauan),
        (&["rentang"], JenisStatistik::Rentang),
        (&["terbesar"], JenisStatistik::Terbesar),
        (&["terkecil"], JenisStatistik::Terkecil),
        (&["jumlah"], JenisStatistik::Jumlah),
        (&["total"], JenisStatistik::Total),
    ];
    for awal in 0..tokens.len() {
        for (frasa, jenis) in FRASA {
            if awal + frasa.len() <= tokens.len()
                && frasa
                    .iter()
                    .enumerate()
                    .all(|(j, kata)| tokens[awal + j] == *kata)
            {
                return Some((*jenis, awal, awal + frasa.len()));
            }
        }
    }
    None
}

/// Gabung daftar angka untuk disebut dalam jawaban:
/// "1", "1 dan 2", "1, 2, dan 3".
fn sebut_angka(daftar: &[f64]) -> String {
    let bagian: Vec<String> = daftar.iter().map(|v| format_angka(*v)).collect();
    match bagian.len() {
        0 => String::new(),
        1 => bagian[0].clone(),
        2 => format!("{} dan {}", bagian[0], bagian[1]),
        _ => format!(
            "{}, dan {}",
            bagian[..bagian.len() - 1].join(", "),
            bagian[bagian.len() - 1]
        ),
    }
}

/// Token untuk daftar angka, sama seperti token biasa kecuali
/// koma pemisah dipertahankan sebagai token "," tersendiri.
/// Koma itu batas yang menentukan untuk bilangan dieja
/// majemuk: pada "minus dua puluh, tiga puluh" angkanya -20
/// dan 30, sedangkan tanpa koma "dua puluh tiga puluh"
/// menyatu ambigu (dua puluh tiga lalu sisa "puluh") dan
/// memang tidak boleh ditebak. Koma desimal di antara dua
/// digit tanpa spasi ("2,5") bukan pemisah dan tetap menjadi
/// titik desimal di dalam satu token angka, sama seperti
/// normalisasi biasa; begitu pula titik di antara digit.
fn token_daftar_angka(teks: &str) -> Vec<String> {
    let chars: Vec<char> = teks.chars().collect();
    let mut tokens: Vec<String> = Vec::new();
    let mut kini = String::new();
    for (i, c) in chars.iter().enumerate() {
        if c.is_alphanumeric() {
            kini.extend(c.to_lowercase());
        } else if (*c == '.' || *c == ',')
            && i > 0
            && chars[i - 1].is_ascii_digit()
            && chars.get(i + 1).is_some_and(|n| n.is_ascii_digit())
        {
            kini.push('.');
        } else {
            if !kini.is_empty() {
                tokens.push(std::mem::take(&mut kini));
            }
            if *c == ',' {
                tokens.push(",".to_string());
            } else if matches!(c, '%' | '+' | '-' | '*' | '/' | '=' | '(' | ')' | '^') {
                tokens.push(c.to_string());
            }
        }
    }
    if !kini.is_empty() {
        tokens.push(kini);
    }
    tokens
}

/// Ringkasan daftar angka Bahasa Indonesia: rata-rata, median,
/// modus, jangkauan/rentang, nilai terbesar/terkecil, dan
/// jumlah/total daftar. Bentuknya "berapa rata-rata dari 4, 8,
/// 15", "median dari sembilan, tiga, tujuh", "modus dari 2, 3,
/// 3, 5", "nilai terbesar dari 3, 99, 41". Angka boleh digit
/// (desimal koma tanpa spasi "2,5" adalah satu token desimal,
/// sedangkan koma pemisah daftar dipertahankan sebagai token
/// "," supaya bilangan dieja majemuk seperti "seratus dua
/// puluh, delapan puluh" terbaca dua angka, bukan menyatu),
/// dieja kata, dan bertanda "minus"/"negatif"/"-" di depan
/// tiap angka.
///
/// Polanya sengaja ketat supaya kalimat lain tidak tertelan:
/// kata sebelum penanda hanya boleh kata tanya/pengisi yang
/// dikenal, sesudah penanda hanya boleh kata sisipan wajar
/// ("dari", "nilai", "data", ...) lalu daftar angka yang utuh
/// sampai akhir kalimat selain pengisi penutup. Sisa kata tak
/// dikenal di dalam daftar berarti bukan pola ini, bukan
/// dijawab separuh. "jumlah"/"total" wajib diikuti daftar
/// minimal dua angka, supaya "jumlah bayar sesudah diskon"
/// dan sejenisnya tetap milik penalaran lain. Daftar dibatasi
/// 1000 angka.
///
/// Modus yang tidak ada (lebih dari satu angka dan semuanya
/// muncul tepat sekali) dijawab jujur tanpa mengarang angka:
/// nilai diisi NaN karena memang tidak ada nilai yang benar.
/// Pemakai HasilHitung saat ini hanya mengucapkan kalimat
/// jawabannya, jadi NaN tidak pernah tampil sebagai angka.
fn jawab_statistik(teks: &str) -> Option<HasilHitung> {
    let tokens = token_daftar_angka(teks);
    if tokens.is_empty() || tokens.len() > 8192 {
        return None;
    }
    let (jenis, awal, akhir) = cari_penanda_statistik(&tokens)?;
    const AWALAN: &[&str] = &[
        "berapa",
        "berapakah",
        "apa",
        "apakah",
        "mana",
        "manakah",
        "hitung",
        "hitunglah",
        "hitungkan",
        "tentukan",
        "cari",
        "carilah",
        "sebutkan",
        "tolong",
        "coba",
        "semar",
        "bos",
        "kak",
        "bang",
        "dong",
        "ya",
        "sih",
        "nih",
        "deh",
        "please",
        "plis",
        "nilai",
        "data",
        "angka",
        "bilangan",
        "yang",
        "adalah",
        "ini",
        "tersebut",
        "daftar",
        "kumpulan",
    ];
    // Koma di luar daftar (mis. "berapa, median dari ...")
    // hanya tanda baca kalimat, bukan pemisah angka.
    if tokens[..awal]
        .iter()
        .any(|t| t != "," && !AWALAN.contains(&t.as_str()))
    {
        return None;
    }
    const SISIPAN: &[&str] = &[
        "dari",
        "nilai",
        "angka",
        "data",
        "bilangan",
        "yaitu",
        "adalah",
        "berikut",
        "ini",
        "tersebut",
        "keseluruhan",
        "daftar",
        "kumpulan",
        "harga",
        "yang",
        "dalam",
        "untuk",
    ];
    let mut pos = akhir;
    while pos < tokens.len() && (tokens[pos] == "," || SISIPAN.contains(&tokens[pos].as_str())) {
        pos += 1;
    }
    // Daftar angka utuh: tiap angka boleh bertanda. Pemisah
    // antarangka boleh koma, "dan"/"serta", gabungan keduanya
    // ("..., dan ..."), atau tidak ada sama sekali bila batas
    // angkanya memang jelas dari tata bahasanya.
    let mut daftar: Vec<f64> = Vec::new();
    loop {
        let mut tanda = 1.0f64;
        match tokens.get(pos).map(String::as_str) {
            Some("minus") | Some("negatif") | Some("-") => {
                tanda = -1.0;
                pos += 1;
            }
            Some("plus") | Some("+") => {
                pos += 1;
            }
            _ => {}
        }
        let (nilai, terpakai) = urai_angka_kata(&tokens[pos..])?;
        if !nilai.is_finite() {
            return None;
        }
        pos += terpakai;
        let nilai = tanda * nilai;
        // Nol negatif disamakan dengan nol supaya pengelompokan
        // modus dan urutan tidak membedakan keduanya.
        daftar.push(if nilai == 0.0 { 0.0 } else { nilai });
        if daftar.len() > 1000 {
            return None;
        }
        // Intip pemisah berikutnya (paling banyak satu koma
        // dan satu penghubung, urutan mana pun) tanpa langsung
        // memakannya: pemisah hanya sah bila sesudahnya memang
        // ada angka berikutnya. Bila tidak, daftar berhenti di
        // sini dan sisa kalimat dinilai sebagai penutup, jadi
        // "median dari 1, 2, pisang" tetap ditolak utuh.
        let mut sesudah_pemisah = pos;
        let mut ada_koma = false;
        let mut ada_penghubung = false;
        while let Some(t) = tokens.get(sesudah_pemisah).map(String::as_str) {
            match t {
                "," if !ada_koma => ada_koma = true,
                "dan" | "serta" if !ada_penghubung => ada_penghubung = true,
                _ => break,
            }
            sesudah_pemisah += 1;
        }
        match tokens.get(sesudah_pemisah).map(String::as_str) {
            Some("minus") | Some("negatif") | Some("-") | Some("plus") | Some("+") => {
                pos = sesudah_pemisah;
            }
            Some(_) if urai_angka_kata(&tokens[sesudah_pemisah..]).is_some() => {
                pos = sesudah_pemisah;
            }
            _ => break,
        }
    }
    const AKHIRAN: &[&str] = &[
        "berapa",
        "berapakah",
        "bos",
        "semar",
        "dong",
        "ya",
        "sih",
        "nih",
        "deh",
        "hasilnya",
        "hasil",
        "adalah",
        "jadi",
        "jawabannya",
        "jawaban",
        "tolong",
        "kak",
        "bang",
    ];
    // Koma penutup kalimat ("..., berapa, Bos") hanya tanda
    // baca; kata lain di sisa kalimat tetap menolak pola ini.
    if tokens[pos..]
        .iter()
        .any(|t| t != "," && !AKHIRAN.contains(&t.as_str()))
    {
        return None;
    }
    let minimal = match jenis {
        JenisStatistik::Jumlah | JenisStatistik::Total => 2,
        _ => 1,
    };
    if daftar.len() < minimal {
        return None;
    }
    let banyak = daftar.len();
    let mut urut = daftar.clone();
    urut.sort_by(|a, b| a.total_cmp(b));
    let label = match jenis {
        JenisStatistik::RataRata => "Rata-rata",
        JenisStatistik::Median => "Median",
        JenisStatistik::Modus => "Modus",
        JenisStatistik::Jangkauan => "Jangkauan",
        JenisStatistik::Rentang => "Rentang",
        JenisStatistik::Terbesar => "Nilai terbesar",
        JenisStatistik::Terkecil => "Nilai terkecil",
        JenisStatistik::Jumlah => "Jumlah",
        JenisStatistik::Total => "Total",
    };
    if jenis == JenisStatistik::Modus {
        // Kelompokkan dari daftar terurut: O(n log n) untuk
        // pengurutan, lalu satu sapuan run yang sama.
        let mut modus: Vec<f64> = Vec::new();
        let mut frekuensi_terbanyak = 0usize;
        let mut i = 0usize;
        while i < urut.len() {
            let mut j = i + 1;
            while j < urut.len() && urut[j] == urut[i] {
                j += 1;
            }
            let frekuensi = j - i;
            if frekuensi > frekuensi_terbanyak {
                frekuensi_terbanyak = frekuensi;
                modus.clear();
                modus.push(urut[i]);
            } else if frekuensi == frekuensi_terbanyak {
                modus.push(urut[i]);
            }
            i = j;
        }
        if banyak > 1 && frekuensi_terbanyak == 1 {
            return Some(HasilHitung {
                nilai: f64::NAN,
                jawaban: format!(
                    "Tidak ada modus dari {banyak} angka itu karena setiap angka hanya muncul satu kali, Bos."
                ),
            });
        }
        let jawaban = if modus.len() == 1 {
            format!(
                "Modus dari {banyak} angka itu adalah {}, Bos.",
                format_angka(modus[0])
            )
        } else {
            format!(
                "Modus dari {banyak} angka itu ada {}: {}, Bos.",
                modus.len(),
                sebut_angka(&modus)
            )
        };
        // Nilai tunggal yang dilaporkan adalah modus terkecil;
        // kalimat jawabannya menyebut semua modus.
        return Some(HasilHitung {
            nilai: modus[0],
            jawaban,
        });
    }
    let nilai = match jenis {
        JenisStatistik::RataRata => {
            // Rata-rata bertahap supaya jumlah antara tidak
            // meluap pada angka sangat besar.
            let mut rata = 0.0f64;
            for (i, v) in daftar.iter().enumerate() {
                rata += (v - rata) / (i + 1) as f64;
            }
            rata
        }
        JenisStatistik::Median => {
            let tengah = banyak / 2;
            if banyak % 2 == 1 {
                urut[tengah]
            } else {
                urut[tengah - 1] / 2.0 + urut[tengah] / 2.0
            }
        }
        JenisStatistik::Jangkauan | JenisStatistik::Rentang => urut[banyak - 1] - urut[0],
        JenisStatistik::Terbesar => urut[banyak - 1],
        JenisStatistik::Terkecil => urut[0],
        JenisStatistik::Jumlah | JenisStatistik::Total => daftar.iter().sum(),
        JenisStatistik::Modus => unreachable!("modus ditangani di atas"),
    };
    if !nilai.is_finite() {
        return None;
    }
    let nilai = rapikan(nilai);
    Some(HasilHitung {
        nilai,
        jawaban: format!(
            "{label} dari {banyak} angka itu adalah {}, Bos.",
            format_angka(nilai)
        ),
    })
}

/// Jawab pertanyaan hitung lokal. None bila bukan hitungan yang
/// bisa dipastikan (otak lokal lanjut ke pola/pengetahuan).
pub fn jawab_hitung(teks: &str) -> Option<HasilHitung> {
    // Ringkasan daftar angka paling dulu: polanya ketat
    // (daftar angka utuh sampai akhir kalimat), jadi frasa
    // tanggal/waktu tetap lolos ke penalarannya karena daftar
    // pecah oleh nama bulan, "sampai", atau satuan. Sebaliknya
    // penalaran waktu pernah membaca "berapa total dari 10,
    // 20, 30, 40" sebagai jam tidak sah 30.40, dan daftar
    // "4, 8, 15" bukan ekspresi maupun pola harga.
    if let Some(hasil) = jawab_statistik(teks) {
        return Some(hasil);
    }
    // Gabungan tanggal-jam paling dulu: kalimat yang
    // memuat keduanya tidak boleh ditelan separuh oleh
    // penalaran tanggal atau waktu terpisah.
    if let Some(hasil) = jawab_tanggal_jam(teks) {
        return Some(hasil);
    }
    // Hari kerja sebelum tanggal biasa: frasa "hari kerja"
    // tidak boleh ditelan penalaran tanggal sebagai selisih
    // atau geseran hari kalender.
    if let Some(hasil) = jawab_hari_kerja(teks) {
        return Some(hasil);
    }
    // Tanggal lebih dulu: polanya ketat dan bentuknya
    // ("45 hari setelah 30 Desember 2026") mudah salah
    // dibaca konversi/kuantitas sebagai satuan biasa.
    if let Some(hasil) = jawab_tanggal(teks) {
        return Some(hasil);
    }
    // Waktu jam juga sebelum kuantitas/konversi: "pukul 14.20
    // ditambah 95 menit" dan "dua jam empat puluh lima menit
    // berapa menit" mudah salah dibaca sebagai konversi
    // satuan pertama ke satuan terakhir.
    if let Some(hasil) = jawab_waktu(teks) {
        return Some(hasil);
    }
    if let Some(hasil) = jawab_diskon(teks) {
        return Some(hasil);
    }
    // Kuantitas bersatuan sebelum konversi, yang akan salah
    // menafsir bentuk ini sebagai konversi satuan pertama ke
    // satuan terakhir.
    match jawab_kuantitas(teks) {
        Kuantitas::Jawab(hasil) => return Some(hasil),
        Kuantitas::Tolak => return None,
        Kuantitas::BukanPola => {}
    }
    if let Some(hasil) = konversi(teks) {
        return Some(hasil);
    }
    // Akar dan kuadrat kini bagian parser ekspresi (awalan
    // unari / postfiks), jadi sisa ekspresi sesudahnya tetap
    // dihitung: "akar kuadrat 144 ditambah 7 kali 3" = 33.
    // Buang kata tanya/pengisi di mana pun posisinya ("seratus
    // dibagi empat hasilnya", "tujuh kali delapan berapa
    // semar"), sisanya harus ekspresi utuh.
    const PENGISI: &[&str] = &[
        "berapa",
        "semar",
        "tolong",
        "dong",
        "ya",
        "sih",
        "nih",
        "deh",
        "hasilnya",
        "hasil",
        "adalah",
        "jadi",
        "jawabannya",
        "jawaban",
        "hitung",
        "hitunglah",
        "hitungkan",
        "kalkulator",
        "kalau",
        "coba",
        "plis",
        "please",
        "bos",
        "kak",
        "bang",
    ];
    let sisa: Vec<String> = token(teks)
        .into_iter()
        .filter(|t| !PENGISI.contains(&t.as_str()))
        .collect();
    if sisa.is_empty() {
        return None;
    }
    let nilai = evaluasi(&sisa.join(" "))?;
    // Bentuk akar/kuadrat digemakan supaya Bos bisa memeriksa
    // tafsirnya: "akar kuadrat dari 81 = 9, Bos."
    let jawaban = if sisa
        .iter()
        .any(|t| t == "akar" || t == "kuadrat" || t == "kubik")
    {
        format!("{} = {}, Bos.", sisa.join(" "), format_angka(nilai))
    } else {
        format!("Hasilnya {}, Bos.", format_angka(nilai))
    };
    Some(HasilHitung { nilai, jawaban })
}
