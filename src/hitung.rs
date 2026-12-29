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

/// Jawab pertanyaan hitung lokal. None bila bukan hitungan yang
/// bisa dipastikan (otak lokal lanjut ke pola/pengetahuan).
pub fn jawab_hitung(teks: &str) -> Option<HasilHitung> {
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
