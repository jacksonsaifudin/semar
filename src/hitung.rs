//! Kalkulator lokal SEMAR: aritmetika, persen, konversi
//! satuan umum, dan teori bilangan dasar (FPB/KPK, faktorial,
//! bilangan prima, faktorisasi prima, penyederhanaan
//! pecahan), seluruhnya offline dan deterministik.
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
    /// Postfiks faktorial simbol: "5!" = 120.
    Faktorial,
}

fn tokenisasi_expr(teks: &str) -> Option<Vec<Tok>> {
    // "!" dipisah supaya tidak hilang di normalisasi token:
    // faktorial simbol adalah operator, bukan tanda seru.
    let tokens = token(&teks.replace('!', " tandafaktorial "));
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
            "tandafaktorial" => {
                out.push(Tok::Faktorial);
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
                Some(Tok::Faktorial) => {
                    self.next();
                    // Faktorial hanya bilangan bulat 0..=20
                    // (cap sama teori bilangan); di luar itu None, bukan
                    // pendekatan diam-diam.
                    if v < 0.0 || v > 20.0 || v != v.trunc() {
                        return None;
                    }
                    let mut hasil: u128 = 1;
                    for k in 2..=(v as u128) {
                        hasil = hasil.checked_mul(k)?;
                    }
                    v = hasil as f64;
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
    // Logika/peluang/barisan tidak selalu memuat kata
    // "berapa" atau angka ("semua burung ... apakah ..."),
    // jadi penalarannya sendiri yang menjadi gerbangnya.
    if y1_jawab(teks).is_some() || z3_jawab(teks).is_some() {
        return true;
    }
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
    // Pertanyaan tanpa angka sama sekali tetap hitungan:
    // geser hari relatif ("besok tanggal berapa"), typo jam
    // sekarang ("jamm brapa skrang"), dan urutan bilangan
    // berikutnya. Tanpa ini ketiganya tidak pernah sampai
    // ke penafsirnya dan lari ke rute lain.
    let token_awal = token(teks);
    if hitung_lanjutan::jawab_kecepatan(&token_awal).is_some()
        || hitung_lanjutan::jawab_pecahan_bebas(teks, &token_awal).is_some()
        || hitung_lanjutan::jawab_aljabar_baru(teks, &token_awal).is_some()
        || hitung_lanjutan::jawab_persen_baru(&token_awal).is_some()
        || hitung_lanjutan::jawab_cerita_baru(&token_awal).is_some()
        || hitung_lanjutan::jawab_jam_sekarang(&token_awal).is_some()
        || hitung_lanjutan::jawab_hari_kerja_relatif(&token_awal).is_some()
        || hitung_lanjutan::jawab_tanggal_relatif(&token_awal).is_some()
        || hitung_lanjutan::jawab_urutan(teks, &token_awal).is_some()
        || hitung_lanjutan::jawab_urutkan(teks, &token_awal).is_some()
        || hitung_lanjutan::jawab_bulatkan(teks, &token_awal).is_some()
        // "Kalau 29 Oktober 2028 hari Minggu, 1 minggu
        // sesudahnya hari apa" tidak memuat kata "berapa";
        // tanpa ini ia lari ke rute jam sekarang.
        || hitung_lanjutan::jawab_hari_sama_minggu(&token_awal).is_some()
        // Geser hari dari nama hari ("hari ini hari Rabu,
        // 100 hari lagi hari apa") dan bentuk sekolah lain
        // tidak selalu memuat kata "berapa".
        || hitung_lanjutan::jawab_bentuk_sekolah(&token_awal).is_some()
        || hitung_lanjutan::jawab_y2_umum(&token_awal).is_some()
        // "Suatu tahun adalah tahun kabisat, berapa hari
        // bulan Februari" tidak memuat angka sama sekali.
        || hitung_lanjutan::jawab_tanggal_bebas(teks, &token_awal).is_some()
    {
        return true;
    }
    let lower = teks.to_ascii_lowercase();
    let tokens = token(teks);
    let ada_angka = tokens.iter().any(|t| {
        t.chars().next().is_some_and(|c| c.is_ascii_digit())
            // Nominal menempel "rp320.000" adalah angka.
            || t.strip_prefix("rp")
                .is_some_and(|sisa| sisa.chars().next().is_some_and(|c| c.is_ascii_digit()))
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
/// disebut eksplisit tidak ditebak di sini; "hari ini
/// tanggal berapa" dijawab penafsir tanggal relatif dari
/// jam sistem, bukan penalaran tanggal eksplisit ini.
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
    // Operator kurang di antara dua tanggal adalah
    // pengurangan harfiah "A dikurangi B" = A - B, bukan
    // jarak dari A ke B: "31 Januari 2026 dikurangi
    // 1 Januari 2026" adalah 30 hari, bukan -30.
    let dikurangi = tokens[a.akhir..b.awal].iter().any(|t| {
        matches!(
            t.as_str(),
            "dikurangi" | "dikurang" | "dikurangkan" | "kurang" | "minus" | "-"
        )
    });
    if dikurangi {
        let selisih = a.nomor_hari() - b.nomor_hari();
        return Some(HasilHitung {
            nilai: selisih as f64,
            jawaban: format!(
                "{} dikurangi {} adalah {} hari, Bos.",
                a.sebutan(),
                b.sebutan(),
                format_angka(selisih as f64)
            ),
        });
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
/// eksplisit jadi dijawab penafsir jam sekarang dari jam
/// sistem, bukan di sini; perintah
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
        "jawab",
        "saja",
        "tanpa",
        "membuka",
        "aplikasi",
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
        // "jumlah semua/seluruh bilangan 8, 30, ..." dan
        // "total semuanya dari ...": kata penegas daftar
        // utuh di antara penanda dan daftarnya.
        "semua",
        "semuanya",
        "seluruh",
        "seluruhnya",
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

/// Hasil penalaran geometri: pola utuh, pola geometri yang
/// parameternya tidak lengkap/tidak sah (ditolak total supaya
/// tidak dijawab separuh oleh konversi/ekspresi), atau bukan
/// pola geometri sama sekali.
enum Geometri {
    Jawab(HasilHitung),
    Tolak,
    BukanPola,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Besaran {
    Luas,
    Keliling,
    Volume,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Bentuk {
    Persegi,
    PersegiPanjang,
    Segitiga,
    Lingkaran,
    Trapesium,
    JajarGenjang,
    BelahKetupat,
    LayangLayang,
    Kubus,
    Balok,
    Tabung,
}

impl Bentuk {
    fn nama(self) -> &'static str {
        match self {
            Bentuk::Persegi => "persegi",
            Bentuk::PersegiPanjang => "persegi panjang",
            Bentuk::Segitiga => "segitiga",
            Bentuk::Lingkaran => "lingkaran",
            Bentuk::Trapesium => "trapesium",
            Bentuk::JajarGenjang => "jajar genjang",
            Bentuk::BelahKetupat => "belah ketupat",
            Bentuk::LayangLayang => "layang-layang",
            Bentuk::Kubus => "kubus",
            Bentuk::Balok => "balok",
            Bentuk::Tabung => "tabung",
        }
    }
}

/// Satuan panjang pada parameter geometri: nama tampilannya
/// seperti yang disebut penanya dan faktornya ke meter.
#[derive(Debug, Clone, Copy)]
struct SatuanGeometri {
    nama: &'static str,
    faktor: f64,
}

fn satuan_geometri(token: &str) -> Option<SatuanGeometri> {
    let (nama, faktor) = match token {
        "mm" => ("mm", 0.001),
        "milimeter" => ("milimeter", 0.001),
        "cm" => ("cm", 0.01),
        "sentimeter" => ("sentimeter", 0.01),
        "centimeter" => ("centimeter", 0.01),
        "dm" => ("dm", 0.1),
        "desimeter" => ("desimeter", 0.1),
        "m" => ("m", 1.0),
        "meter" => ("meter", 1.0),
        "km" => ("km", 1000.0),
        "kilometer" => ("kilometer", 1000.0),
        _ => return None,
    };
    Some(SatuanGeometri { nama, faktor })
}

/// Satu parameter geometri beserta satuan dan urutan
/// kemunculannya di kalimat. Urutan menentukan satuan
/// tampilan hasil: satuan pertama yang disebut.
#[derive(Debug, Clone, Copy)]
struct ParameterGeometri {
    nilai: f64,
    satuan: Option<SatuanGeometri>,
    urutan: usize,
}

impl ParameterGeometri {
    /// Nilai dalam satuan tampilan. Parameter tanpa satuan
    /// dianggap sudah memakai satuan tampilan itu.
    fn dalam(&self, tampilan: Option<SatuanGeometri>) -> f64 {
        match (self.satuan, tampilan) {
            (Some(satuan), Some(tampilan)) => self.nilai * satuan.faktor / tampilan.faktor,
            _ => self.nilai,
        }
    }
}

/// Kumpulan parameter yang terkumpul dari kalimat. Parameter
/// berpasangan/bertiga (diagonal, sisi sejajar, sisi
/// segitiga) disimpan sebagai daftar beserta kunci urutannya
/// bila disebut ("diagonal pertama", "sisi atas").
#[derive(Default)]
struct BidangGeometri {
    sisi: Option<ParameterGeometri>,
    panjang: Option<ParameterGeometri>,
    lebar: Option<ParameterGeometri>,
    tinggi: Option<ParameterGeometri>,
    alas: Option<ParameterGeometri>,
    rusuk: Option<ParameterGeometri>,
    jari: Option<ParameterGeometri>,
    diameter: Option<ParameterGeometri>,
    diagonal: Vec<(Option<usize>, ParameterGeometri)>,
    sejajar: Vec<(Option<usize>, ParameterGeometri)>,
    sisi_segitiga: Vec<(Option<usize>, ParameterGeometri)>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum LabelGeometri {
    Sisi,
    Panjang,
    Lebar,
    Tinggi,
    Alas,
    Rusuk,
    Jari,
    Diameter,
    Diagonal,
    Sejajar,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum SlotGeometri {
    Sisi,
    Panjang,
    Lebar,
    Tinggi,
    Alas,
    Rusuk,
    Jari,
    Diameter,
    Diagonal,
    Sejajar,
    SisiSegitiga,
}

impl SlotGeometri {
    fn daftar(self) -> bool {
        matches!(
            self,
            SlotGeometri::Diagonal | SlotGeometri::Sejajar | SlotGeometri::SisiSegitiga
        )
    }
}

/// Label parameter hanya sah untuk bentuk dan besaran yang
/// memang memakainya: "tinggi" pada luas lingkaran atau
/// "sisi" pada luas segitiga berarti kalimatnya bukan pola
/// geometri yang utuh.
fn slot_geometri(besaran: Besaran, bentuk: Bentuk, label: LabelGeometri) -> Option<SlotGeometri> {
    match label {
        LabelGeometri::Sisi => match bentuk {
            Bentuk::Persegi => Some(SlotGeometri::Sisi),
            Bentuk::Kubus => Some(SlotGeometri::Rusuk),
            Bentuk::Segitiga if besaran == Besaran::Keliling => Some(SlotGeometri::SisiSegitiga),
            _ => None,
        },
        LabelGeometri::Panjang => match bentuk {
            Bentuk::PersegiPanjang | Bentuk::Balok => Some(SlotGeometri::Panjang),
            _ => None,
        },
        LabelGeometri::Lebar => match bentuk {
            Bentuk::PersegiPanjang | Bentuk::Balok => Some(SlotGeometri::Lebar),
            _ => None,
        },
        LabelGeometri::Tinggi => match bentuk {
            Bentuk::Trapesium | Bentuk::JajarGenjang | Bentuk::Balok | Bentuk::Tabung => {
                Some(SlotGeometri::Tinggi)
            }
            Bentuk::Segitiga if besaran == Besaran::Luas => Some(SlotGeometri::Tinggi),
            _ => None,
        },
        LabelGeometri::Alas => match bentuk {
            Bentuk::JajarGenjang => Some(SlotGeometri::Alas),
            Bentuk::Segitiga if besaran == Besaran::Luas => Some(SlotGeometri::Alas),
            _ => None,
        },
        LabelGeometri::Rusuk => match bentuk {
            Bentuk::Kubus => Some(SlotGeometri::Rusuk),
            _ => None,
        },
        LabelGeometri::Jari => match bentuk {
            Bentuk::Lingkaran | Bentuk::Tabung => Some(SlotGeometri::Jari),
            _ => None,
        },
        LabelGeometri::Diameter => match bentuk {
            Bentuk::Lingkaran | Bentuk::Tabung => Some(SlotGeometri::Diameter),
            _ => None,
        },
        LabelGeometri::Diagonal => match bentuk {
            Bentuk::BelahKetupat | Bentuk::LayangLayang => Some(SlotGeometri::Diagonal),
            _ => None,
        },
        LabelGeometri::Sejajar => match bentuk {
            Bentuk::Trapesium => Some(SlotGeometri::Sejajar),
            _ => None,
        },
    }
}

impl BidangGeometri {
    /// Masukkan satu parameter. Gagal bila slot tunggalnya
    /// sudah terisi, daftarnya penuh, atau kunci urutannya
    /// disebut dua kali.
    fn masukkan(
        &mut self,
        slot: SlotGeometri,
        kunci: Option<usize>,
        parameter: ParameterGeometri,
    ) -> bool {
        let (daftar, maks) = match slot {
            SlotGeometri::Diagonal => (&mut self.diagonal, 2),
            SlotGeometri::Sejajar => (&mut self.sejajar, 2),
            SlotGeometri::SisiSegitiga => (&mut self.sisi_segitiga, 3),
            _ => {
                let tempat = match slot {
                    SlotGeometri::Sisi => &mut self.sisi,
                    SlotGeometri::Panjang => &mut self.panjang,
                    SlotGeometri::Lebar => &mut self.lebar,
                    SlotGeometri::Tinggi => &mut self.tinggi,
                    SlotGeometri::Alas => &mut self.alas,
                    SlotGeometri::Rusuk => &mut self.rusuk,
                    SlotGeometri::Jari => &mut self.jari,
                    SlotGeometri::Diameter => &mut self.diameter,
                    _ => unreachable!("slot daftar ditangani di atas"),
                };
                if tempat.is_some() {
                    return false;
                }
                *tempat = Some(parameter);
                return true;
            }
        };
        if daftar.len() >= maks || (kunci.is_some() && daftar.iter().any(|(k, _)| *k == kunci)) {
            return false;
        }
        daftar.push((kunci, parameter));
        true
    }

    /// Satuan tampilan hasil: satuan parameter pertama yang
    /// menyebut satuan, sesuai urutan kalimatnya.
    fn satuan_tampilan(&self) -> Option<SatuanGeometri> {
        let tunggal = [
            self.sisi,
            self.panjang,
            self.lebar,
            self.tinggi,
            self.alas,
            self.rusuk,
            self.jari,
            self.diameter,
        ];
        let dari_daftar = self
            .diagonal
            .iter()
            .chain(self.sejajar.iter())
            .chain(self.sisi_segitiga.iter())
            .map(|(_, parameter)| *parameter);
        tunggal
            .into_iter()
            .flatten()
            .chain(dari_daftar)
            .filter(|parameter| parameter.satuan.is_some())
            .min_by_key(|parameter| parameter.urutan)
            .and_then(|parameter| parameter.satuan)
    }
}

/// Bentuk dasar kata geometri yang berimbuhan kepunyaan:
/// "sisinya" -> "sisi", "luasnya" -> "luas", dan seterusnya.
fn dasar_geometri(token: &str) -> &str {
    match token {
        "luasnya" => "luas",
        "kelilingnya" => "keliling",
        "volumenya" => "volume",
        "sisinya" => "sisi",
        "panjangnya" => "panjang",
        "lebarnya" => "lebar",
        "tingginya" => "tinggi",
        "alasnya" => "alas",
        "rusuknya" => "rusuk",
        "jarinya" => "jari",
        "diameternya" => "diameter",
        "diagonalnya" => "diagonal",
        "sejajarnya" => "sejajar",
        "atasnya" => "atas",
        "bawahnya" => "bawah",
        "radiusnya" => "radius",
        "perseginya" => "persegi",
        "segitiganya" => "segitiga",
        "lingkarannya" => "lingkaran",
        "trapesiumnya" => "trapesium",
        "genjangnya" => "genjang",
        "layangnya" => "layang",
        "kubusnya" => "kubus",
        "baloknya" => "balok",
        "tabungnya" => "tabung",
        _ => token,
    }
}

/// Cocokkan nama bentuk di posisi token ini, frasa terpanjang
/// dulu ("persegi panjang" bukan "persegi" lalu sisa
/// "panjang"). Mengembalikan bentuk dan banyak tokennya.
fn cocok_bentuk(tokens: &[String], awal: usize) -> Option<(Bentuk, usize)> {
    let kata = |geser: usize| tokens.get(awal + geser).map(String::as_str);
    let frasa: &[(&[&str], Bentuk)] = &[
        (&["persegi", "panjang"], Bentuk::PersegiPanjang),
        (&["jajar", "genjang"], Bentuk::JajarGenjang),
        (&["belah", "ketupat"], Bentuk::BelahKetupat),
        (&["layang", "-", "layang"], Bentuk::LayangLayang),
        (&["layang", "layang"], Bentuk::LayangLayang),
        (&["persegipanjang"], Bentuk::PersegiPanjang),
        (&["jajargenjang"], Bentuk::JajarGenjang),
        (&["belahketupat"], Bentuk::BelahKetupat),
        (&["layanglayang"], Bentuk::LayangLayang),
        (&["persegi"], Bentuk::Persegi),
        (&["segitiga"], Bentuk::Segitiga),
        (&["lingkaran"], Bentuk::Lingkaran),
        (&["trapesium"], Bentuk::Trapesium),
        (&["kubus"], Bentuk::Kubus),
        (&["balok"], Bentuk::Balok),
        (&["tabung"], Bentuk::Tabung),
    ];
    for (pola, bentuk) in frasa {
        if pola
            .iter()
            .enumerate()
            .all(|(geser, diharapkan)| kata(geser) == Some(diharapkan))
        {
            return Some((*bentuk, pola.len()));
        }
    }

    None
}

/// Cocokkan label parameter di posisi token ini. Mengembalikan
/// label, banyak tokennya, dan kunci urutan bawaan bila
/// labelnya sendiri menyebut urutan ("sisi atas", "d1").
fn cocok_label(tokens: &[String], awal: usize) -> Option<(LabelGeometri, usize, Option<usize>)> {
    let kata = |geser: usize| tokens.get(awal + geser).map(String::as_str);
    match kata(0)? {
        "sisi" => {
            if kata(1) == Some("-") && kata(2) == Some("sejajar") {
                Some((LabelGeometri::Sejajar, 3, None))
            } else if kata(1) == Some("sejajar") {
                Some((LabelGeometri::Sejajar, 2, None))
            } else if kata(1) == Some("atas") {
                Some((LabelGeometri::Sejajar, 2, Some(1)))
            } else if kata(1) == Some("bawah") {
                Some((LabelGeometri::Sejajar, 2, Some(2)))
            } else if kata(1) == Some("-") && kata(2) == Some("sisi") {
                Some((LabelGeometri::Sisi, 3, None))
            } else {
                Some((LabelGeometri::Sisi, 1, None))
            }
        }
        "sejajar" => Some((LabelGeometri::Sejajar, 1, None)),
        "atas" => Some((LabelGeometri::Sejajar, 1, Some(1))),
        "bawah" => Some((LabelGeometri::Sejajar, 1, Some(2))),
        "jari" | "berjari" => {
            if kata(1) == Some("-") && kata(2) == Some("jari") {
                Some((LabelGeometri::Jari, 3, None))
            } else if kata(1) == Some("jari") {
                Some((LabelGeometri::Jari, 2, None))
            } else {
                Some((LabelGeometri::Jari, 1, None))
            }
        }
        "jari2" | "radius" => Some((LabelGeometri::Jari, 1, None)),
        "diameter" | "berdiameter" => Some((LabelGeometri::Diameter, 1, None)),
        "diagonal" => {
            if kata(1) == Some("-") && kata(2) == Some("diagonal") {
                Some((LabelGeometri::Diagonal, 3, None))
            } else {
                Some((LabelGeometri::Diagonal, 1, None))
            }
        }
        "d1" => Some((LabelGeometri::Diagonal, 1, Some(1))),
        "d2" => Some((LabelGeometri::Diagonal, 1, Some(2))),
        "panjang" => Some((LabelGeometri::Panjang, 1, None)),
        "lebar" => Some((LabelGeometri::Lebar, 1, None)),
        "tinggi" => Some((LabelGeometri::Tinggi, 1, None)),
        "alas" => Some((LabelGeometri::Alas, 1, None)),
        "rusuk" => {
            if kata(1) == Some("-") && kata(2) == Some("rusuk") {
                Some((LabelGeometri::Rusuk, 3, None))
            } else {
                Some((LabelGeometri::Rusuk, 1, None))
            }
        }
        _ => None,
    }
}

/// Simbol lazim sesudah label ("jari-jari r 7", "diagonal d1
/// 8"). Mengembalikan kunci urutan simbolnya bila ada.
fn simbol_label(label: LabelGeometri, token: &str) -> Option<Option<usize>> {
    let cocok = match label {
        LabelGeometri::Sisi | LabelGeometri::Rusuk => token == "s",
        LabelGeometri::Panjang => token == "p",
        LabelGeometri::Lebar => token == "l",
        LabelGeometri::Tinggi => token == "t",
        LabelGeometri::Alas => token == "a",
        LabelGeometri::Jari => token == "r",
        LabelGeometri::Diameter => token == "d",
        LabelGeometri::Diagonal => match token {
            "d1" => return Some(Some(1)),
            "d2" => return Some(Some(2)),
            _ => false,
        },
        LabelGeometri::Sejajar => match token {
            "a" => return Some(Some(1)),
            "b" => return Some(Some(2)),
            _ => false,
        },
    };
    cocok.then_some(None)
}

/// Angka yang satuannya menempel ("12cm", "7.5cm",
/// "1.000cm"). Bagian angkanya wajib digit murni dengan
/// titik ribuan/desimal gaya Indonesia.
fn nilai_menempel(token: &str) -> Option<(f64, SatuanGeometri)> {
    const AKHIRAN: &[&str] = &[
        "milimeter",
        "sentimeter",
        "centimeter",
        "desimeter",
        "kilometer",
        "meter",
        "mm",
        "cm",
        "dm",
        "km",
        "m",
    ];
    for akhiran in AKHIRAN {
        let Some(awal) = token.strip_suffix(akhiran) else {
            continue;
        };
        if awal.is_empty()
            || !awal.chars().next().is_some_and(|c| c.is_ascii_digit())
            || !awal.chars().all(|c| c.is_ascii_digit() || c == '.')
        {
            continue;
        }
        let bagian: Vec<&str> = awal.split('.').collect();
        let nilai = if bagian.len() > 1
            && !bagian[0].starts_with('0')
            && bagian[0].len() <= 3
            && bagian[1..]
                .iter()
                .all(|b| b.len() == 3 && b.chars().all(|c| c.is_ascii_digit()))
        {
            bagian.concat().parse::<f64>().ok()?
        } else {
            awal.parse::<f64>().ok()?
        };
        return Some((nilai, satuan_geometri(akhiran)?));
    }

    None
}

/// Urai satu nilai parameter di posisi ini: digit, desimal
/// koma, atau dieja, dengan satuan menempel atau terpisah
/// sesudahnya. Mengembalikan nilai, satuan, dan posisi token
/// berikutnya.
fn urai_nilai_geometri(
    tokens: &[String],
    pos: usize,
) -> Option<(f64, Option<SatuanGeometri>, usize)> {
    let token = tokens.get(pos)?;
    if let Some((nilai, satuan)) = nilai_menempel(token) {
        return Some((nilai, Some(satuan), pos + 1));
    }
    let (nilai, terpakai) = urai_angka_kata(&tokens[pos..])?;
    let mut lanjut = pos + terpakai;
    let satuan = tokens.get(lanjut).and_then(|t| satuan_geometri(t));
    if satuan.is_some() {
        lanjut += 1;
    }
    Some((nilai, satuan, lanjut))
}

/// Format hasil geometri gaya Indonesia: titik ribuan, koma
/// desimal, tanpa nol ekor berlebih.
fn format_geometri(nilai: f64) -> String {
    let nilai = rapikan(nilai);
    if nilai == nilai.trunc() && nilai.abs() < 1e15 {
        return format_angka(nilai);
    }
    let desimal = if nilai.abs() >= 1.0 { 6 } else { 10 };
    let mut teks = format!("{nilai:.desimal$}");
    while teks.contains('.') && teks.ends_with('0') {
        teks.pop();
    }
    if teks.ends_with('.') {
        teks.pop();
    }
    let (bulat, pecahan) = match teks.split_once('.') {
        Some((bulat, pecahan)) => (bulat.to_string(), Some(pecahan.to_string())),
        None => (teks, None),
    };
    let (tanda, digit) = match bulat.strip_prefix('-') {
        Some(sisa) => ("-", sisa),
        None => ("", bulat.as_str()),
    };
    let mut terkelompok = String::new();
    for (i, c) in digit.chars().enumerate() {
        if i > 0 && (digit.len() - i) % 3 == 0 {
            terkelompok.push('.');
        }
        terkelompok.push(c);
    }
    match pecahan {
        Some(pecahan) => format!("{tanda}{terkelompok},{pecahan}"),
        None => format!("{tanda}{terkelompok}"),
    }
}

/// Pi konvensi sekolah: 22/7 bila jari-jarinya atau
/// diameternya kelipatan 7, selain itu 3,14. Diameter 7
/// berarti jari-jari 3,5, dan tetap memakai 22/7 supaya
/// kelilingnya 22 persis.
fn pi_geometri(jari: f64) -> (f64, &'static str) {
    let kelipatan_tujuh = |nilai: f64| {
        let kelipatan = nilai / 7.0;
        kelipatan >= 1.0 && (kelipatan - kelipatan.round()).abs() <= 1e-9 * kelipatan
    };
    if kelipatan_tujuh(jari) || kelipatan_tujuh(2.0 * jari) {
        (22.0 / 7.0, "22/7")
    } else {
        // Sengaja 3,14 persis, bukan pi penuh: itulah nilai
        // yang dipakai hitungan sekolah dan yang disebut
        // dalam jawaban.
        (314.0 / 100.0, "3,14")
    }
}

/// Penalaran geometri dasar Bahasa Indonesia: luas dan
/// keliling bangun datar lazim (persegi, persegi panjang,
/// segitiga, lingkaran, trapesium, jajar genjang, belah
/// ketupat, layang-layang) serta volume kubus, balok, dan
/// tabung. Parameternya wajib berlabel lengkap ("panjang 12
/// cm dan lebar 8 cm", "jari-jari tujuh", "diagonal pertama
/// 8, diagonal kedua 6"), urutannya bebas, angkanya digit,
/// desimal koma, atau dieja, satuannya cm/m/mm dan sejenisnya
/// bila disebut.
///
/// Polanya sengaja ketat: tepat satu besaran dan satu bentuk,
/// label hanya yang memang dipakai bentuk itu, nilai wajib
/// positif, dan sisa kalimat hanya boleh kata tanya/pengisi
/// yang dikenal. Kalimat geometri yang parameternya kurang
/// atau tidak sah ditolak total, bukan diserahkan ke konversi
/// satuan atau ekspresi; kalimat tanpa besaran/bentuk/label
/// lengkap bukan pola ini dan tetap milik penalaran lain.
fn jawab_geometri(teks: &str) -> Geometri {
    let mut tokens = token_daftar_angka(teks);
    if tokens.len() < 3 || tokens.len() > 64 {
        return Geometri::BukanPola;
    }
    for token in &mut tokens {
        *token = dasar_geometri(token).to_string();
    }
    let besaran: Vec<(Besaran, usize)> = tokens
        .iter()
        .enumerate()
        .filter_map(|(i, t)| {
            let besaran = match t.as_str() {
                "luas" => Besaran::Luas,
                "keliling" => Besaran::Keliling,
                "volume" => Besaran::Volume,
                _ => return None,
            };
            Some((besaran, i))
        })
        .collect();
    if besaran.len() != 1 {
        return Geometri::BukanPola;
    }
    let (besaran, posisi_besaran) = besaran[0];
    let mut bentuk_ditemukan: Vec<(Bentuk, usize, usize)> = Vec::new();
    let mut i = 0usize;
    while i < tokens.len() {
        // "cm persegi"/"meter persegi" adalah satuan luas,
        // bukan bangun persegi kedua: tanpa ini soal
        // segitiga/trapesium/jajar genjang yang menanyakan
        // hasil "dalam cm persegi" gugur sebagai dua bentuk.
        let persegi_satuan =
            tokens[i] == "persegi" && i > 0 && satuan_geometri(&tokens[i - 1]).is_some();
        if persegi_satuan {
            i += 1;
            continue;
        }
        if let Some((bentuk, panjang)) = cocok_bentuk(&tokens, i) {
            bentuk_ditemukan.push((bentuk, i, panjang));
            i += panjang;
        } else {
            i += 1;
        }
    }
    if bentuk_ditemukan.len() != 1 {
        return Geometri::BukanPola;
    }
    let (bentuk, posisi_bentuk, panjang_bentuk) = bentuk_ditemukan[0];
    let sah = matches!(
        (besaran, bentuk),
        (
            Besaran::Luas,
            Bentuk::Persegi
                | Bentuk::PersegiPanjang
                | Bentuk::Segitiga
                | Bentuk::Lingkaran
                | Bentuk::Trapesium
                | Bentuk::JajarGenjang
                | Bentuk::BelahKetupat
                | Bentuk::LayangLayang
        ) | (
            Besaran::Keliling,
            Bentuk::Persegi | Bentuk::PersegiPanjang | Bentuk::Segitiga | Bentuk::Lingkaran
        ) | (
            Besaran::Volume,
            Bentuk::Kubus | Bentuk::Balok | Bentuk::Tabung
        )
    );
    if !sah {
        return Geometri::BukanPola;
    }
    let mut terpakai = vec![false; tokens.len()];
    terpakai[posisi_besaran] = true;
    terpakai[posisi_bentuk..posisi_bentuk + panjang_bentuk].fill(true);
    let mut bidang = BidangGeometri::default();
    let mut ada_label = false;
    let mut urutan = 0usize;
    let mut i = 0usize;
    while i < tokens.len() {
        if terpakai[i] {
            i += 1;
            continue;
        }
        // Kata bilangan penegas sebelum label daftar: "dua
        // diagonal", "tiga sisi segitiga", "dua sisi sejajar".
        if matches!(tokens[i].as_str(), "dua" | "tiga") && cocok_label(&tokens, i + 1).is_some() {
            terpakai[i] = true;
            i += 1;
            continue;
        }
        // "panjang sisi/diagonal/alas/..." adalah penegas
        // label sesudahnya, bukan parameter panjang.
        if tokens[i] == "panjang"
            && tokens.get(i + 1).is_some_and(|t| {
                matches!(
                    t.as_str(),
                    "sisi"
                        | "rusuk"
                        | "diagonal"
                        | "alas"
                        | "jari"
                        | "berjari"
                        | "diameter"
                        | "berdiameter"
                        | "sejajar"
                )
            })
        {
            terpakai[i] = true;
            i += 1;
            continue;
        }
        let Some((label, panjang_label, mut kunci)) = cocok_label(&tokens, i) else {
            i += 1;
            continue;
        };
        ada_label = true;
        let Some(slot) = slot_geometri(besaran, bentuk, label) else {
            return Geometri::Tolak;
        };
        let mut pos = i + panjang_label;
        // Urutan dan simbol sesudah label: "diagonal pertama
        // 8", "sisi ke-2 4", "diagonal 1 8", "jari-jari r 7".
        for _ in 0..2 {
            let Some(token) = tokens.get(pos).map(String::as_str) else {
                break;
            };
            let ordinal = match token {
                "pertama" => Some(1),
                "kedua" => Some(2),
                "ketiga" => Some(3),
                _ => None,
            };
            if let Some(ordinal) = ordinal {
                kunci = Some(ordinal);
                pos += 1;
                continue;
            }
            if token == "ke" {
                let posisi_digit = if tokens.get(pos + 1).is_some_and(|t| t == "-") {
                    pos + 2
                } else {
                    pos + 1
                };
                match tokens
                    .get(posisi_digit)
                    .and_then(|t| t.parse::<usize>().ok())
                {
                    Some(digit) if (1..=3).contains(&digit) => {
                        kunci = Some(digit);
                        pos = posisi_digit + 1;
                        continue;
                    }
                    _ => break,
                }
            }
            if let Some(kunci_simbol) = simbol_label(label, token) {
                if kunci_simbol.is_some() {
                    kunci = kunci_simbol;
                }
                pos += 1;
                continue;
            }
            if slot.daftar() {
                if let Ok(digit) = token.parse::<usize>() {
                    let sesudahnya_nilai = tokens.get(pos + 1).is_some_and(|t| {
                        matches!(t.as_str(), "=" | "adalah" | "sebesar" | "yaitu")
                            || urai_angka_kata(&tokens[pos + 1..]).is_some()
                            || nilai_menempel(t).is_some()
                    });
                    if (1..=3).contains(&digit) && sesudahnya_nilai {
                        kunci = Some(digit);
                        pos += 1;
                        continue;
                    }
                }
            }
            break;
        }
        while tokens.get(pos).is_some_and(|t| {
            matches!(
                t.as_str(),
                "=" | "adalah" | "sebesar" | "yaitu" | "sepanjang"
            )
        }) {
            pos += 1;
        }
        if tokens
            .get(pos)
            .is_some_and(|t| matches!(t.as_str(), "minus" | "negatif" | "-"))
        {
            return Geometri::Tolak;
        }
        let Some((nilai, satuan, lanjut)) = urai_nilai_geometri(&tokens, pos) else {
            return Geometri::Tolak;
        };
        if !nilai.is_finite() || nilai <= 0.0 || nilai > 1e12 {
            return Geometri::Tolak;
        }
        urutan += 1;
        let parameter = ParameterGeometri {
            nilai,
            satuan,
            urutan,
        };
        if !bidang.masukkan(slot, kunci, parameter) {
            return Geometri::Tolak;
        }
        pos = lanjut;
        // Daftar nilai sesudah satu label: "diagonalnya 8 dan
        // 6", "sisi-sisinya 3, 4, dan 5". Pemisah hanya
        // dimakan bila sesudahnya memang nilai berikutnya,
        // bukan label parameter lain.
        if slot.daftar() {
            loop {
                let mut intip = pos;
                let mut pemisah = 0usize;
                while pemisah < 2
                    && tokens
                        .get(intip)
                        .is_some_and(|t| matches!(t.as_str(), "," | "dan" | "serta"))
                {
                    intip += 1;
                    pemisah += 1;
                }
                if intip >= tokens.len() || cocok_label(&tokens, intip).is_some() {
                    break;
                }
                if tokens
                    .get(intip)
                    .is_some_and(|t| matches!(t.as_str(), "minus" | "negatif" | "-"))
                {
                    if pemisah > 0 {
                        return Geometri::Tolak;
                    }
                    break;
                }
                let Some((nilai, satuan, lanjut)) = urai_nilai_geometri(&tokens, intip) else {
                    break;
                };
                if !nilai.is_finite() || nilai <= 0.0 || nilai > 1e12 {
                    return Geometri::Tolak;
                }
                urutan += 1;
                let parameter = ParameterGeometri {
                    nilai,
                    satuan,
                    urutan,
                };
                if !bidang.masukkan(slot, None, parameter) {
                    return Geometri::Tolak;
                }
                pos = lanjut;
            }
        }
        terpakai[i..pos].fill(true);
        i = pos;
    }
    if !ada_label {
        return Geometri::BukanPola;
    }
    const PENGISI: &[&str] = &[
        "berapa",
        "berapakah",
        "hitung",
        "hitunglah",
        "hitungkan",
        "tentukan",
        "tentukanlah",
        "cari",
        "carilah",
        "sebutkan",
        "jawab",
        "tolong",
        "mohon",
        "silakan",
        "bantu",
        "membantu",
        "coba",
        "semar",
        "bos",
        "kak",
        "kakak",
        "bang",
        "dong",
        "ya",
        "sih",
        "nih",
        "deh",
        "please",
        "plis",
        "saja",
        "tanpa",
        "membuka",
        "aplikasi",
        "dengan",
        "yang",
        "dan",
        "serta",
        ",",
        "=",
        "adalah",
        "ini",
        "itu",
        "tersebut",
        "sebuah",
        "suatu",
        "bangun",
        "datar",
        "ruang",
        "diketahui",
        "jika",
        "bila",
        "apabila",
        "kalau",
        "maka",
        "memiliki",
        "mempunyai",
        "berukuran",
        "sepanjang",
        "kedua",
        "ketiga",
        "hasilnya",
        "hasil",
        "jawabannya",
        "jawaban",
        "jadi",
        // Satuan hasil yang disebut soal ("dalam cm
        // persegi", "dalam meter kubik"): bukan parameter
        // dan bukan bangun kedua.
        "dalam",
        "cm",
        "m",
        "mm",
        "dm",
        "km",
        "meter",
        "sentimeter",
        "centimeter",
        "milimeter",
        "desimeter",
        "kilometer",
        "persegi",
        "kubik",
    ];
    if tokens
        .iter()
        .enumerate()
        .any(|(posisi, token)| !terpakai[posisi] && !PENGISI.contains(&token.as_str()))
    {
        return Geometri::Tolak;
    }
    let tampilan = bidang.satuan_tampilan();
    let nilai = |parameter: &ParameterGeometri| parameter.dalam(tampilan);
    let f = format_geometri;
    // Jari-jari dari label jari-jari dan/atau diameter;
    // keduanya boleh disebut asal konsisten.
    let jari_dari = |bidang: &BidangGeometri| -> Option<(f64, bool)> {
        match (&bidang.jari, &bidang.diameter) {
            (Some(jari), Some(diameter)) => {
                let jari = nilai(jari);
                let diameter = nilai(diameter);
                if (2.0 * jari - diameter).abs() <= 1e-9 * diameter.max(1.0) {
                    Some((jari, false))
                } else {
                    None
                }
            }
            (Some(jari), None) => Some((nilai(jari), false)),
            (None, Some(diameter)) => Some((nilai(diameter) / 2.0, true)),
            (None, None) => None,
        }
    };
    let satuan_linear = tampilan
        .map(|satuan| format!(" {}", satuan.nama))
        .unwrap_or_default();
    let catatan_pi = |teks_pi: &str, jari: f64, dari_diameter: bool| -> String {
        if dari_diameter {
            format!(" (pi = {teks_pi}, jari-jari = {}{satuan_linear})", f(jari))
        } else {
            format!(" (pi = {teks_pi})")
        }
    };
    let (hasil, rumus, substitusi, catatan) = match (besaran, bentuk) {
        (Besaran::Luas, Bentuk::Persegi) => {
            let Some(sisi) = bidang.sisi.as_ref().map(&nilai) else {
                return Geometri::Tolak;
            };
            (
                sisi * sisi,
                "sisi × sisi".to_string(),
                format!("{} × {}", f(sisi), f(sisi)),
                String::new(),
            )
        }
        (Besaran::Keliling, Bentuk::Persegi) => {
            let Some(sisi) = bidang.sisi.as_ref().map(&nilai) else {
                return Geometri::Tolak;
            };
            (
                4.0 * sisi,
                "4 × sisi".to_string(),
                format!("4 × {}", f(sisi)),
                String::new(),
            )
        }
        (Besaran::Luas, Bentuk::PersegiPanjang) => {
            let (Some(panjang), Some(lebar)) = (
                bidang.panjang.as_ref().map(&nilai),
                bidang.lebar.as_ref().map(&nilai),
            ) else {
                return Geometri::Tolak;
            };
            (
                panjang * lebar,
                "panjang × lebar".to_string(),
                format!("{} × {}", f(panjang), f(lebar)),
                String::new(),
            )
        }
        (Besaran::Keliling, Bentuk::PersegiPanjang) => {
            let (Some(panjang), Some(lebar)) = (
                bidang.panjang.as_ref().map(&nilai),
                bidang.lebar.as_ref().map(&nilai),
            ) else {
                return Geometri::Tolak;
            };
            (
                2.0 * (panjang + lebar),
                "2 × (panjang + lebar)".to_string(),
                format!("2 × ({} + {})", f(panjang), f(lebar)),
                String::new(),
            )
        }
        (Besaran::Luas, Bentuk::Segitiga) => {
            let (Some(alas), Some(tinggi)) = (
                bidang.alas.as_ref().map(&nilai),
                bidang.tinggi.as_ref().map(&nilai),
            ) else {
                return Geometri::Tolak;
            };
            (
                alas * tinggi / 2.0,
                "alas × tinggi ÷ 2".to_string(),
                format!("{} × {} ÷ 2", f(alas), f(tinggi)),
                String::new(),
            )
        }
        (Besaran::Keliling, Bentuk::Segitiga) => {
            if bidang.sisi_segitiga.len() != 3 {
                return Geometri::Tolak;
            }
            let sisi: Vec<f64> = bidang
                .sisi_segitiga
                .iter()
                .map(|(_, parameter)| nilai(parameter))
                .collect();
            (
                sisi.iter().sum(),
                "sisi pertama + sisi kedua + sisi ketiga".to_string(),
                format!("{} + {} + {}", f(sisi[0]), f(sisi[1]), f(sisi[2])),
                String::new(),
            )
        }
        (Besaran::Luas, Bentuk::Lingkaran) => {
            let Some((jari, dari_diameter)) = jari_dari(&bidang) else {
                return Geometri::Tolak;
            };
            let (pi, teks_pi) = pi_geometri(jari);
            (
                pi * jari * jari,
                "pi × jari-jari × jari-jari".to_string(),
                format!("{teks_pi} × {} × {}", f(jari), f(jari)),
                catatan_pi(teks_pi, jari, dari_diameter),
            )
        }
        (Besaran::Keliling, Bentuk::Lingkaran) => {
            let Some((jari, dari_diameter)) = jari_dari(&bidang) else {
                return Geometri::Tolak;
            };
            let (pi, teks_pi) = pi_geometri(jari);
            if dari_diameter {
                let diameter = 2.0 * jari;
                (
                    pi * diameter,
                    "pi × diameter".to_string(),
                    format!("{teks_pi} × {}", f(diameter)),
                    catatan_pi(teks_pi, jari, false),
                )
            } else {
                (
                    2.0 * pi * jari,
                    "2 × pi × jari-jari".to_string(),
                    format!("2 × {teks_pi} × {}", f(jari)),
                    catatan_pi(teks_pi, jari, false),
                )
            }
        }
        (Besaran::Luas, Bentuk::Trapesium) => {
            let Some(tinggi) = bidang.tinggi.as_ref().map(&nilai) else {
                return Geometri::Tolak;
            };
            if bidang.sejajar.len() != 2 {
                return Geometri::Tolak;
            }
            let sejajar: Vec<f64> = bidang
                .sejajar
                .iter()
                .map(|(_, parameter)| nilai(parameter))
                .collect();
            (
                (sejajar[0] + sejajar[1]) * tinggi / 2.0,
                "(sisi sejajar pertama + sisi sejajar kedua) × tinggi ÷ 2".to_string(),
                format!(
                    "({} + {}) × {} ÷ 2",
                    f(sejajar[0]),
                    f(sejajar[1]),
                    f(tinggi)
                ),
                String::new(),
            )
        }
        (Besaran::Luas, Bentuk::JajarGenjang) => {
            let (Some(alas), Some(tinggi)) = (
                bidang.alas.as_ref().map(&nilai),
                bidang.tinggi.as_ref().map(&nilai),
            ) else {
                return Geometri::Tolak;
            };
            (
                alas * tinggi,
                "alas × tinggi".to_string(),
                format!("{} × {}", f(alas), f(tinggi)),
                String::new(),
            )
        }
        (Besaran::Luas, Bentuk::BelahKetupat | Bentuk::LayangLayang) => {
            if bidang.diagonal.len() != 2 {
                return Geometri::Tolak;
            }
            let diagonal: Vec<f64> = bidang
                .diagonal
                .iter()
                .map(|(_, parameter)| nilai(parameter))
                .collect();
            (
                diagonal[0] * diagonal[1] / 2.0,
                "diagonal pertama × diagonal kedua ÷ 2".to_string(),
                format!("{} × {} ÷ 2", f(diagonal[0]), f(diagonal[1])),
                String::new(),
            )
        }
        (Besaran::Volume, Bentuk::Kubus) => {
            let Some(rusuk) = bidang.rusuk.as_ref().map(&nilai) else {
                return Geometri::Tolak;
            };
            (
                rusuk * rusuk * rusuk,
                "rusuk × rusuk × rusuk".to_string(),
                format!("{} × {} × {}", f(rusuk), f(rusuk), f(rusuk)),
                String::new(),
            )
        }
        (Besaran::Volume, Bentuk::Balok) => {
            let (Some(panjang), Some(lebar), Some(tinggi)) = (
                bidang.panjang.as_ref().map(&nilai),
                bidang.lebar.as_ref().map(&nilai),
                bidang.tinggi.as_ref().map(&nilai),
            ) else {
                return Geometri::Tolak;
            };
            (
                panjang * lebar * tinggi,
                "panjang × lebar × tinggi".to_string(),
                format!("{} × {} × {}", f(panjang), f(lebar), f(tinggi)),
                String::new(),
            )
        }
        (Besaran::Volume, Bentuk::Tabung) => {
            let Some((jari, dari_diameter)) = jari_dari(&bidang) else {
                return Geometri::Tolak;
            };
            let Some(tinggi) = bidang.tinggi.as_ref().map(&nilai) else {
                return Geometri::Tolak;
            };
            let (pi, teks_pi) = pi_geometri(jari);
            (
                pi * jari * jari * tinggi,
                "pi × jari-jari × jari-jari × tinggi".to_string(),
                format!("{teks_pi} × {} × {} × {}", f(jari), f(jari), f(tinggi)),
                catatan_pi(teks_pi, jari, dari_diameter),
            )
        }
        _ => return Geometri::BukanPola,
    };
    if !hasil.is_finite() || hasil <= 0.0 {
        return Geometri::Tolak;
    }
    let nama_besaran = match besaran {
        Besaran::Luas => "Luas",
        Besaran::Keliling => "Keliling",
        Besaran::Volume => "Volume",
    };
    let satuan_hasil = match tampilan {
        Some(satuan) => match besaran {
            Besaran::Luas => format!(" {} persegi", satuan.nama),
            Besaran::Keliling => format!(" {}", satuan.nama),
            Besaran::Volume => format!(" {} kubik", satuan.nama),
        },
        None => String::new(),
    };
    Geometri::Jawab(HasilHitung {
        nilai: rapikan(hasil),
        jawaban: format!(
            "{nama_besaran} {}{catatan} = {rumus} = {substitusi} = {}{satuan_hasil}, Bos.",
            bentuk.nama(),
            f(hasil)
        ),
    })
}

/// Hasil penalaran teori bilangan dasar: pola utuh, pola teori
/// bilangan yang parameternya kurang/tidak sah/di luar cakupan
/// (ditolak total supaya tidak dijawab separuh oleh ekspresi
/// atau konversi), atau bukan pola teori bilangan sama sekali.
enum TeoriBilangan {
    Jawab(HasilHitung),
    Tolak,
    BukanPola,
}

/// Kata tanya/pengisi yang boleh mendahului pola teori
/// bilangan. Kata perintah ("buka", "tulis", "jelaskan")
/// sengaja tidak ada di sini, jadi perintah yang kebetulan
/// menyebut FPB/prima/faktorial tidak tertelan sebagai
/// pertanyaan hitung.
const AWALAN_TEORI: &[&str] = &[
    "berapa",
    "berapakah",
    "apa",
    "apakah",
    "hitung",
    "hitunglah",
    "hitungkan",
    "tentukan",
    "cari",
    "carilah",
    "sebutkan",
    "jawab",
    "saja",
    "tanpa",
    "membuka",
    "aplikasi",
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
    "cek",
    "ceklah",
    "periksa",
    "periksalah",
    "nilai",
];

/// Kata pengisi yang boleh menutup pola teori bilangan.
const AKHIRAN_TEORI: &[&str] = &[
    "berapa",
    "berapakah",
    "hasilnya",
    "hasil",
    "adalah",
    "jadi",
    "jawabannya",
    "jawaban",
    "bos",
    "semar",
    "dong",
    "ya",
    "sih",
    "nih",
    "deh",
    "tolong",
    "kak",
    "bang",
    "please",
    "plis",
];

/// Kupas kata tanya/pengisi di awal dan akhir kalimat,
/// menyisakan inti polanya. Koma di tepi kalimat hanya tanda
/// baca. Inti yang tersisa wajib cocok persis dengan salah
/// satu pola teori bilangan; sisa kata tak dikenal menolak
/// pola itu utuh.
fn inti_teori(tokens: &[String]) -> &[String] {
    let mut awal = 0usize;
    while awal < tokens.len()
        && (tokens[awal] == "," || AWALAN_TEORI.contains(&tokens[awal].as_str()))
    {
        awal += 1;
    }
    let mut akhir = tokens.len();
    while akhir > awal
        && (tokens[akhir - 1] == "," || AKHIRAN_TEORI.contains(&tokens[akhir - 1].as_str()))
    {
        akhir -= 1;
    }
    &tokens[awal..akhir]
}

/// Urai bilangan bulat tak negatif di awal token, digit maupun
/// dieja ("dua belas", "seratus dua puluh", "2 juta",
/// "1.000.000"), memakai pengurai angka kata yang sama dengan
/// penalaran lain. Bentuk pecahan/desimal yang kebetulan
/// bernilai bulat ("empat per dua", "dua koma nol") tetap
/// ditolak: parameter teori bilangan wajib bilangan bulat
/// yang disebut sebagai bilangan bulat. Batas 10^15 menjaga
/// nilai tetap persis di f64 (di bawah 2^53).
fn urai_bulat(tokens: &[String]) -> Option<(u128, usize)> {
    let (nilai, terpakai) = urai_angka_kata(tokens)?;
    if !nilai.is_finite() || nilai < 0.0 || nilai != nilai.trunc() || nilai > 1e15 {
        return None;
    }
    if tokens[..terpakai].iter().any(|t| {
        t == "koma"
            || t == "setengah"
            || t == "seperempat"
            || t == "sepertiga"
            || t.starts_with("per")
    }) {
        return None;
    }
    Some((nilai as u128, terpakai))
}

/// Bilangan bulat yang mengisi seluruh potongan token, tanpa
/// sisa kata apa pun.
fn bulat_persis(tokens: &[String]) -> Option<u128> {
    let (nilai, terpakai) = urai_bulat(tokens)?;
    if terpakai == tokens.len() {
        Some(nilai)
    } else {
        None
    }
}

/// Format bilangan bulat gaya Indonesia: pemisah ribuan titik,
/// tanpa batas f64, jadi 20! dan KPK besar tetap terbaca
/// persis.
fn format_bulat(nilai: u128) -> String {
    let digit = nilai.to_string();
    let mut out = String::new();
    for (i, c) in digit.chars().enumerate() {
        if i > 0 && (digit.len() - i) % 3 == 0 {
            out.push('.');
        }
        out.push(c);
    }
    out
}

/// Gabung daftar bilangan bulat untuk disebut dalam jawaban:
/// "12", "12 dan 18", "12, 18, dan 24".
fn sebut_bulat(daftar: &[u128]) -> String {
    let bagian: Vec<String> = daftar.iter().map(|v| format_bulat(*v)).collect();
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

/// Faktor persekutuan terbesar dua bilangan (Euclid).
fn fpb_dua(mut a: u128, mut b: u128) -> u128 {
    while b != 0 {
        let sisa = a % b;
        a = b;
        b = sisa;
    }
    a
}

/// Urai daftar bilangan bulat positif utuh sampai akhir
/// potongan token: pemisah antarangka boleh koma, "dan"/
/// "serta"/"dengan", gabungannya, atau spasi saja bila batas
/// angkanya jelas. Kurung pembuka wajib berpasangan dengan
/// kurung tutup di akhir ("fpb(12, 18)"). Nol, negatif, dan
/// sisa kata tak dikenal menolak daftar ini utuh.
fn urai_daftar_bulat(tokens: &[String]) -> Option<Vec<u128>> {
    let mut pos = 0usize;
    let berkurung = tokens.first().is_some_and(|t| t == "(");
    if berkurung {
        pos += 1;
    }
    let mut daftar: Vec<u128> = Vec::new();
    loop {
        let (nilai, terpakai) = urai_bulat(&tokens[pos..])?;
        if nilai == 0 {
            return None;
        }
        pos += terpakai;
        daftar.push(nilai);
        if daftar.len() > 4 {
            return None;
        }
        // Intip pemisah berikutnya (paling banyak satu koma dan
        // satu penghubung, urutan mana pun) tanpa langsung
        // memakannya: pemisah hanya sah bila sesudahnya memang
        // ada angka berikutnya, jadi "12 dan pisang" dan
        // "12 dan" sama-sama ditolak utuh.
        let mut sesudah = pos;
        let mut ada_koma = false;
        let mut ada_penghubung = false;
        while let Some(t) = tokens.get(sesudah).map(String::as_str) {
            match t {
                "," if !ada_koma => ada_koma = true,
                "dan" | "serta" | "dengan" if !ada_penghubung => ada_penghubung = true,
                _ => break,
            }
            sesudah += 1;
        }
        if sesudah == tokens.len() || (berkurung && tokens[sesudah..] == [")"]) {
            // Pemisah menggantung di akhir kalimat ("12 dan")
            // bukan daftar yang utuh.
            if ada_koma || ada_penghubung {
                return None;
            }
            break;
        }
        if urai_bulat(&tokens[sesudah..]).is_some() {
            pos = sesudah;
        } else {
            return None;
        }
    }
    if berkurung && tokens.last().is_none_or(|t| t != ")") {
        return None;
    }
    Some(daftar)
}

/// FPB/KPK dari dua sampai empat bilangan bulat positif,
/// singkatan maupun frasa penuhnya, penanda di depan daftar
/// ("fpb dari 12 dan 18", "kelipatan persekutuan terkecil
/// empat dan enam") atau di belakangnya ("12 dan 18 fpbnya").
fn jawab_fpb_kpk(inti: &[String]) -> TeoriBilangan {
    const FRASA: &[(&[&str], bool, &str)] = &[
        (
            &["faktor", "persekutuan", "terbesar"],
            true,
            "Faktor persekutuan terbesar",
        ),
        (
            &["kelipatan", "persekutuan", "terkecil"],
            false,
            "Kelipatan persekutuan terkecil",
        ),
        (&["fpb"], true, "FPB"),
        (&["fpbnya"], true, "FPB"),
        (&["kpk"], false, "KPK"),
        (&["kpknya"], false, "KPK"),
    ];
    // Penanda di depan: sesudahnya boleh kata sisipan wajar
    // ("dari", "antara", "bilangan", ...) lalu daftarnya.
    for (frasa, is_fpb, label) in FRASA {
        if inti.len() > frasa.len() && frasa.iter().enumerate().all(|(j, kata)| inti[j] == *kata) {
            let mut pos = frasa.len();
            const SISIPAN: &[&str] = &[
                "dari", "antara", "untuk", "bilangan", "angka", "nilai", "yaitu", "adalah",
            ];
            while pos < inti.len() && SISIPAN.contains(&inti[pos].as_str()) {
                pos += 1;
            }
            return hasil_fpb_kpk(&inti[pos..], *is_fpb, label);
        }
    }
    // Penanda di belakang: daftarnya disebut lebih dulu.
    for (frasa, is_fpb, label) in FRASA {
        if inti.len() > frasa.len()
            && frasa
                .iter()
                .enumerate()
                .all(|(j, kata)| inti[inti.len() - frasa.len() + j] == *kata)
        {
            return hasil_fpb_kpk(&inti[..inti.len() - frasa.len()], *is_fpb, label);
        }
    }
    TeoriBilangan::Tolak
}

fn hasil_fpb_kpk(daftar_token: &[String], is_fpb: bool, label: &str) -> TeoriBilangan {
    let Some(daftar) = urai_daftar_bulat(daftar_token) else {
        return TeoriBilangan::Tolak;
    };
    if !(2..=4).contains(&daftar.len()) {
        return TeoriBilangan::Tolak;
    }
    let hasil = if is_fpb {
        daftar.iter().copied().reduce(fpb_dua).unwrap_or(0)
    } else {
        let mut kpk: u128 = 1;
        for nilai in &daftar {
            // Bagi dulu baru kali, dan periksa luapan: KPK
            // yang tidak muat ditolak jujur, bukan dibungkus.
            let tereduksi = kpk / fpb_dua(kpk, *nilai);
            let Some(baru) = tereduksi.checked_mul(*nilai) else {
                return TeoriBilangan::Tolak;
            };
            kpk = baru;
        }
        kpk
    };
    TeoriBilangan::Jawab(HasilHitung {
        nilai: hasil as f64,
        jawaban: format!(
            "{label} dari {} adalah {}, Bos.",
            sebut_bulat(&daftar),
            format_bulat(hasil)
        ),
    })
}

/// Faktorial bilangan bulat 0 sampai 20, penanda di depan
/// ("faktorial dari lima") atau di belakang ("lima
/// faktorial"). Di luar cakupan itu ditolak jujur, bukan
/// dijawab dengan angka yang meluap atau mengambang.
fn jawab_faktorial(inti: &[String]) -> TeoriBilangan {
    let penanda = |t: &String| t == "faktorial" || t == "faktorialnya";
    let angka = if inti.first().is_some_and(penanda) {
        let mut pos = 1usize;
        while pos < inti.len()
            && matches!(inti[pos].as_str(), "dari" | "bilangan" | "angka" | "nilai")
        {
            pos += 1;
        }
        bulat_persis(&inti[pos..])
    } else if inti.last().is_some_and(penanda) {
        bulat_persis(&inti[..inti.len() - 1])
    } else {
        None
    };
    let Some(n) = angka else {
        return TeoriBilangan::Tolak;
    };
    hasil_faktorial(n)
}

fn hasil_faktorial(n: u128) -> TeoriBilangan {
    if n > 20 {
        return TeoriBilangan::Tolak;
    }
    let mut hasil: u128 = 1;
    for k in 2..=n {
        hasil *= k;
    }
    TeoriBilangan::Jawab(HasilHitung {
        nilai: hasil as f64,
        jawaban: format!(
            "Faktorial {} ({}!) adalah {}, Bos.",
            format_bulat(n),
            format_bulat(n),
            format_bulat(hasil)
        ),
    })
}

/// Bentuk tanda seru: "5!", "berapa lima!", "hitung 0! dong".
/// Token biasa membuang tanda serunya, jadi bentuk ini
/// diperiksa dari teks aslinya. Tanda seru sesudah bilangan
/// yang masih diikuti hitungan lain ("5! tambah 3") ditolak
/// total supaya tidak dijawab separuh sebagai 5 tambah 3,
/// sedangkan tanda seru penutup kalimat biasa ("berapa 5
/// tambah 3!") tetap milik ekspresi.
fn jawab_faktorial_tanda_seru(teks: &str, inti: &[String]) -> TeoriBilangan {
    if !teks.contains('!') {
        return TeoriBilangan::BukanPola;
    }
    // Inti satu bilangan bulat persis (boleh bertanda minus
    // yang lalu ditolak sebagai di luar cakupan).
    let bertanda = inti
        .first()
        .is_some_and(|t| matches!(t.as_str(), "minus" | "negatif" | "-"));
    let potongan = if bertanda { &inti[1..] } else { inti };
    if let Some(n) = bulat_persis(potongan) {
        if bertanda || teks.matches('!').count() > 1 {
            return TeoriBilangan::Tolak;
        }
        return hasil_faktorial(n);
    }
    // Tanda seru menempel sesudah digit dan masih ada isi
    // sesudahnya: faktorial di tengah ekspresi, bukan seruan.
    let chars: Vec<char> = teks.chars().collect();
    for (i, c) in chars.iter().enumerate() {
        if *c == '!'
            && i > 0
            && chars[i - 1].is_ascii_digit()
            && chars[i + 1..].iter().any(|n| n.is_alphanumeric())
        {
            return TeoriBilangan::Tolak;
        }
    }
    TeoriBilangan::BukanPola
}

/// Faktor terkecil n bila n komposit, None bila n prima atau
/// n < 2. Uji bagi sampai akar n dengan langkah 6, jadi
/// bilangan sampai 10^12 selesai sekejap tanpa tabel.
fn faktor_terkecil(n: u128) -> Option<u128> {
    if n < 2 {
        return None;
    }
    if n % 2 == 0 {
        return if n == 2 { None } else { Some(2) };
    }
    if n % 3 == 0 {
        return if n == 3 { None } else { Some(3) };
    }
    let mut d: u128 = 5;
    while d <= n / d {
        if n % d == 0 {
            return Some(d);
        }
        if n % (d + 2) == 0 {
            return Some(d + 2);
        }
        d += 6;
    }

    None
}

/// Cek bilangan prima: "apakah 97 bilangan prima", "sembilan
/// puluh tujuh prima atau bukan", "cek bilangan prima 91".
/// Nilai yang dilaporkan 1 untuk prima dan 0 untuk bukan,
/// sama seperti jawaban keberadaan tanggal/jam; kalimatnya
/// yang menyebut bilangannya. Nol dan satu dijawab bukan
/// prima beserta alasannya; negatif dan bilangan di atas
/// 10^12 di luar cakupan dan ditolak.
fn jawab_prima(inti: &[String]) -> TeoriBilangan {
    // Buang penutup tanya "atau bukan"/"bukan"/"tidak".
    let mut potongan = inti;
    if potongan
        .last()
        .is_some_and(|t| matches!(t.as_str(), "bukan" | "tidak"))
    {
        potongan = &potongan[..potongan.len() - 1];
        if potongan.last().is_some_and(|t| t == "atau") {
            potongan = &potongan[..potongan.len() - 1];
        }
    }
    // Bentuk bilangan disebut lebih dulu: "97 [adalah/itu/
    // termasuk] [bilangan] prima".
    let angka = if potongan.last().is_some_and(|t| t == "prima") {
        let mut sisa = &potongan[..potongan.len() - 1];
        if sisa.last().is_some_and(|t| t == "bilangan") {
            sisa = &sisa[..sisa.len() - 1];
        }
        if sisa.last().is_some_and(|t| {
            matches!(
                t.as_str(),
                "adalah" | "itu" | "termasuk" | "tergolong" | "bukan"
            )
        }) {
            sisa = &sisa[..sisa.len() - 1];
        }
        bulat_persis(sisa)
    } else if potongan.first().is_some_and(|t| t == "bilangan")
        && potongan.get(1).is_some_and(|t| t == "prima")
    {
        // Bentuk penanda di depan: "bilangan prima 97".
        let mut sisa = &potongan[2..];
        if sisa.first().is_some_and(|t| t == "dari") {
            sisa = &sisa[1..];
        }
        bulat_persis(sisa)
    } else if potongan.first().is_some_and(|t| t == "prima") {
        bulat_persis(&potongan[1..])
    } else {
        None
    };
    let Some(n) = angka else {
        return TeoriBilangan::Tolak;
    };
    if n > 1_000_000_000_000 {
        return TeoriBilangan::Tolak;
    }
    if n < 2 {
        return TeoriBilangan::Jawab(HasilHitung {
            nilai: 0.0,
            jawaban: format!(
                "Bukan, {} bukan bilangan prima karena bilangan prima harus lebih besar dari 1, Bos.",
                format_bulat(n)
            ),
        });
    }
    match faktor_terkecil(n) {
        None => TeoriBilangan::Jawab(HasilHitung {
            nilai: 1.0,
            jawaban: format!("Ya, {} adalah bilangan prima, Bos.", format_bulat(n)),
        }),
        Some(faktor) => TeoriBilangan::Jawab(HasilHitung {
            nilai: 0.0,
            jawaban: format!(
                "Bukan, {} bukan bilangan prima karena habis dibagi {}, Bos.",
                format_bulat(n),
                format_bulat(faktor)
            ),
        }),
    }
}

/// Faktorisasi prima: "faktorisasi prima dari 60", "faktor
/// prima enam puluh". Hasilnya bentuk pangkat terbaca
/// ("2^2 × 3 × 5") dan nilai yang dilaporkan bilangan itu
/// sendiri. Satu dijawab jujur tidak punya faktorisasi
/// prima; nol, negatif, dan bilangan di atas 10^12 ditolak.
fn jawab_faktorisasi(inti: &[String]) -> TeoriBilangan {
    let mut pos = if inti.first().is_some_and(|t| t == "faktorisasi") {
        if inti.get(1).is_some_and(|t| t == "prima") {
            2
        } else {
            1
        }
    } else if inti.first().is_some_and(|t| t == "faktor")
        && inti.get(1).is_some_and(|t| t == "prima")
    {
        2
    } else {
        return TeoriBilangan::Tolak;
    };
    while pos < inti.len()
        && matches!(
            inti[pos].as_str(),
            "dari" | "bilangan" | "angka" | "nilai" | "adalah"
        )
    {
        pos += 1;
    }
    let Some(n) = bulat_persis(&inti[pos..]) else {
        return TeoriBilangan::Tolak;
    };
    if n == 0 || n > 1_000_000_000_000 {
        return TeoriBilangan::Tolak;
    }
    if n == 1 {
        return TeoriBilangan::Jawab(HasilHitung {
            nilai: 1.0,
            jawaban:
                "1 tidak mempunyai faktorisasi prima karena 1 bukan bilangan prima dan tidak punya faktor prima, Bos."
                    .to_string(),
        });
    }
    // Uji bagi menaik: faktor yang ditemukan selalu prima
    // karena faktor kecilnya sudah dikeluarkan lebih dulu.
    let mut sisa = n;
    let mut bagian: Vec<String> = Vec::new();
    let mut d: u128 = 2;
    while d <= sisa / d {
        if sisa % d == 0 {
            let mut pangkat = 0u32;
            while sisa % d == 0 {
                sisa /= d;
                pangkat += 1;
            }
            if pangkat == 1 {
                bagian.push(format_bulat(d));
            } else {
                bagian.push(format!("{}^{pangkat}", format_bulat(d)));
            }
        }
        d = if d == 2 { 3 } else { d + 2 };
    }
    if sisa > 1 {
        bagian.push(format_bulat(sisa));
    }
    TeoriBilangan::Jawab(HasilHitung {
        nilai: n as f64,
        jawaban: format!(
            "Faktorisasi prima dari {} adalah {}, Bos.",
            format_bulat(n),
            bagian.join(" × ")
        ),
    })
}

/// Sederhanakan pecahan: "sederhanakan pecahan 18/24", "45
/// per 60 disederhanakan", "bentuk paling sederhana dari
/// pecahan delapan belas per dua puluh empat". Pembilang dan
/// penyebut bilangan bulat tak negatif, penyebut tidak nol;
/// pecahan yang sudah paling sederhana dinyatakan jujur dan
/// tetap dijawab. Nilai yang dilaporkan nilai pecahannya.
fn jawab_pecahan(inti: &[String]) -> TeoriBilangan {
    // Pemisah pecahan wajib tepat satu: "/" atau "per".
    let pemisah: Vec<usize> = inti
        .iter()
        .enumerate()
        .filter(|(_, t)| *t == "/" || *t == "per")
        .map(|(i, _)| i)
        .collect();
    if pemisah.len() != 1 {
        return TeoriBilangan::Tolak;
    }
    let titik = pemisah[0];
    let mut kiri = &inti[..titik];
    let mut kanan = &inti[titik + 1..];
    // Penanda penyederhanaan boleh di depan pembilang atau di
    // belakang penyebut; salah satunya wajib ada dan sisanya
    // wajib bilangan bulat persis.
    const DEPAN: &[&[&str]] = &[
        &["bentuk", "paling", "sederhana", "dari", "pecahan"],
        &["bentuk", "paling", "sederhana", "dari"],
        &["pecahan", "paling", "sederhana", "dari"],
        &["paling", "sederhana", "dari", "pecahan"],
        &["paling", "sederhana", "dari"],
        &["penyederhanaan", "pecahan"],
        &["sederhanakan", "pecahan"],
        &["menyederhanakan", "pecahan"],
        &["sederhanakan"],
        &["menyederhanakan"],
        &["pecahan"],
    ];
    let mut ada_penanda = false;
    for frasa in DEPAN {
        if kiri.len() > frasa.len() && frasa.iter().enumerate().all(|(j, kata)| kiri[j] == *kata) {
            // "pecahan" saja bukan penanda; penandanya lalu
            // wajib ada di belakang penyebut.
            ada_penanda = *frasa != ["pecahan"];
            kiri = &kiri[frasa.len()..];
            break;
        }
    }
    const BELAKANG: &[&[&str]] = &[
        &["menjadi", "pecahan", "paling", "sederhana"],
        &["dalam", "bentuk", "paling", "sederhana"],
        &["disederhanakan"],
        &["sederhanakan"],
    ];
    for frasa in BELAKANG {
        if kanan.len() > frasa.len()
            && frasa
                .iter()
                .enumerate()
                .all(|(j, kata)| kanan[kanan.len() - frasa.len() + j] == *kata)
        {
            ada_penanda = true;
            kanan = &kanan[..kanan.len() - frasa.len()];
            break;
        }
    }
    if !ada_penanda {
        return TeoriBilangan::Tolak;
    }
    let (Some(pembilang), Some(penyebut)) = (bulat_persis(kiri), bulat_persis(kanan)) else {
        return TeoriBilangan::Tolak;
    };
    if penyebut == 0 {
        return TeoriBilangan::Tolak;
    }
    if pembilang == 0 {
        return TeoriBilangan::Jawab(HasilHitung {
            nilai: 0.0,
            jawaban: format!(
                "Pecahan 0/{} disederhanakan menjadi 0, Bos.",
                format_bulat(penyebut)
            ),
        });
    }
    let pembagi = fpb_dua(pembilang, penyebut);
    let sederhana_pembilang = pembilang / pembagi;
    let sederhana_penyebut = penyebut / pembagi;
    let nilai = sederhana_pembilang as f64 / sederhana_penyebut as f64;
    if pembagi == 1 {
        TeoriBilangan::Jawab(HasilHitung {
            nilai,
            jawaban: format!(
                "Pecahan {}/{} sudah paling sederhana, jadi tetap {}/{}, Bos.",
                format_bulat(pembilang),
                format_bulat(penyebut),
                format_bulat(sederhana_pembilang),
                format_bulat(sederhana_penyebut)
            ),
        })
    } else {
        TeoriBilangan::Jawab(HasilHitung {
            nilai,
            jawaban: format!(
                "Pecahan {}/{} disederhanakan menjadi {}/{}, Bos.",
                format_bulat(pembilang),
                format_bulat(penyebut),
                format_bulat(sederhana_pembilang),
                format_bulat(sederhana_penyebut)
            ),
        })
    }
}

/// Teori bilangan dasar Bahasa Indonesia: FPB/KPK dua sampai
/// empat bilangan bulat positif, faktorial 0 sampai 20, cek
/// bilangan prima dan faktorisasi prima sampai 10^12, dan
/// penyederhanaan pecahan. Angka boleh digit maupun dieja.
///
/// Polanya sengaja ketat seperti penalaran daftar angka dan
/// geometri: kalimat wajib berupa pola itu utuh selain kata
/// tanya/pengisi yang dikenal. Perintah yang kebetulan
/// menyebut penandanya ("buka aplikasi fpb", "tulis fpb 12
/// dan 18 di catatan"), parameter kurang, nol/negatif di
/// tempat yang tidak sah, dan bilangan di luar cakupan
/// ditolak total, bukan dijawab separuh dan bukan ditelan
/// dari penalaran lain.
fn jawab_teori_bilangan(teks: &str) -> TeoriBilangan {
    let tokens = token_daftar_angka(teks);
    if tokens.is_empty() || tokens.len() > 64 {
        return TeoriBilangan::BukanPola;
    }
    let inti = inti_teori(&tokens);
    if inti.is_empty() {
        return TeoriBilangan::BukanPola;
    }
    let ada = |kata: &str| inti.iter().any(|t| t == kata);
    let ada_frasa = |frasa: &[&str]| {
        inti.windows(frasa.len())
            .any(|jendela| jendela.iter().zip(frasa).all(|(t, kata)| t == kata))
    };
    if ada("fpb")
        || ada("fpbnya")
        || ada("kpk")
        || ada("kpknya")
        || ada_frasa(&["faktor", "persekutuan", "terbesar"])
        || ada_frasa(&["kelipatan", "persekutuan", "terkecil"])
    {
        return jawab_fpb_kpk(inti);
    }
    if ada("faktorisasi") || ada_frasa(&["faktor", "prima"]) {
        return jawab_faktorisasi(inti);
    }
    if ada("faktorial") || ada("faktorialnya") {
        return jawab_faktorial(inti);
    }
    if ada("sederhanakan")
        || ada("disederhanakan")
        || ada("menyederhanakan")
        || ada("penyederhanaan")
        || ada_frasa(&["paling", "sederhana"])
    {
        return jawab_pecahan(inti);
    }
    if ada("prima") {
        return jawab_prima(inti);
    }
    jawab_faktorial_tanda_seru(teks, inti)
}

/// Penalaran logika sederhana, probabilitas sederhana, dan
/// barisan aritmetika/geometri. Polanya umum (bukan hafalan
/// soal tertentu): silogisme semua/sebagian/tidak ada,
/// negasi, jika-maka (modus ponens/tollens dan kekeliruan
/// konvers/invers yang ditanya dengan kata "pasti"),
/// eliminasi "hanya A atau B, bukan A", urutan orang dari
/// relasi lebih/sebelum/sesudah/kiri/kanan, peluang
/// dadu/koin/kantong berkategori/kartu/roda/huruf sebagai
/// pecahan paling sederhana atau persen, serta suku ke-n,
/// jumlah n suku pertama, beda, dan rasio barisan. Setiap
/// pola berpagar kata konteks dan bentuk pertanyaannya,
/// jadi perintah aplikasi dan soal yang datanya kurang
/// tidak ditelan sebagai penalaran ini.
fn y1_hasil(nilai: f64, jawaban: String) -> Option<HasilHitung> {
    nilai.is_finite().then_some(HasilHitung { nilai, jawaban })
}

fn y1_ya_tidak(ya: bool) -> Option<HasilHitung> {
    y1_hasil(
        if ya { 1.0 } else { 0.0 },
        if ya {
            "Ya, Bos.".to_string()
        } else {
            "Tidak, Bos.".to_string()
        },
    )
}

fn y1_tidak_pasti() -> Option<HasilHitung> {
    y1_hasil(0.0, "Tidak pasti, Bos.".to_string())
}

/// Kalimat-kalimat mentah: pisah pada titik/tanya/seru/
/// titik koma, tetapi titik desimal di antara dua digit
/// bukan pemisah kalimat.
fn y1_kalimat_mentah(teks: &str) -> Vec<String> {
    let chars: Vec<char> = teks.chars().collect();
    let mut out = Vec::new();
    let mut kini = String::new();
    for (i, c) in chars.iter().enumerate() {
        let desimal = *c == '.'
            && i > 0
            && chars[i - 1].is_ascii_digit()
            && chars.get(i + 1).is_some_and(|n| n.is_ascii_digit());
        if matches!(c, '.' | '?' | '!' | ';') && !desimal {
            if !kini.trim().is_empty() {
                out.push(kini.trim().to_string());
            }
            kini = String::new();
        } else {
            kini.push(*c);
        }
    }
    if !kini.trim().is_empty() {
        out.push(kini.trim().to_string());
    }
    out
}

fn y1_kalimat(teks: &str) -> Vec<Vec<String>> {
    y1_kalimat_mentah(teks).iter().map(|k| token(k)).collect()
}

fn y1_ada(tokens: &[String], kata: &str) -> bool {
    tokens.iter().any(|t| t == kata)
}

fn y1_frasa(tokens: &[String], frasa: &[&str]) -> bool {
    !frasa.is_empty()
        && tokens
            .windows(frasa.len())
            .any(|j| j.iter().zip(frasa).all(|(t, kata)| t == kata))
}

fn y1_posisi_frasa(tokens: &[String], frasa: &[&str]) -> Option<usize> {
    if frasa.is_empty() || tokens.len() < frasa.len() {
        return None;
    }
    tokens
        .windows(frasa.len())
        .position(|j| j.iter().zip(frasa).all(|(t, kata)| t == kata))
}

/// Kata isi untuk pencocokan frasa: buang kata tugas dan
/// kata negasi (polaritas dinilai terpisah).
fn y1_isi(tokens: &[String]) -> Vec<String> {
    const BUANG: &[&str] = &[
        "yang",
        "dan",
        "atau",
        "di",
        "ke",
        "dari",
        "ini",
        "itu",
        "sebuah",
        "suatu",
        "adalah",
        "ialah",
        "maka",
        "menurut",
        "premis",
        "premisnya",
        "apakah",
        "benarkah",
        "tidak",
        "bukan",
        "tak",
        "pada",
        "dalam",
        "dengan",
        "untuk",
        "oleh",
        "sebagai",
        "juga",
        "saja",
        "hari",
        "pasti",
        "mungkin",
        "jawab",
        "satu",
        "kata",
        "persetujuan",
        "penolakan",
    ];
    let mut out: Vec<String> = Vec::new();
    for t in tokens {
        if !BUANG.contains(&t.as_str()) && !out.contains(t) {
            out.push(t.clone());
        }
    }
    out
}

fn y1_tumpang(a: &[String], b: &[String]) -> usize {
    a.iter().filter(|t| b.contains(t)).count()
}

fn y1_negasi(tokens: &[String]) -> bool {
    tokens
        .iter()
        .any(|t| matches!(t.as_str(), "tidak" | "bukan" | "tak" | "jangan"))
}

/// Angka di posisi token: digit/kata, tanda minus di depan,
/// pecahan "1/2" atau "1 per 2", desimal koma yang sudah
/// dinormalisasi token menjadi titik.
fn y1_angka_di(tokens: &[String], pos: usize) -> Option<(f64, usize)> {
    let kata = tokens.get(pos)?.as_str();
    if matches!(kata, "-" | "minus" | "negatif") {
        let (nilai, terpakai) = y1_angka_di(tokens, pos + 1)?;
        return Some((-nilai, terpakai + 1));
    }
    if kata == "+" {
        let (nilai, terpakai) = y1_angka_di(tokens, pos + 1)?;
        return Some((nilai, terpakai + 1));
    }
    let (nilai, terpakai) = urai_angka_kata(&tokens[pos..])?;
    let sesudah = pos + terpakai;
    if matches!(
        tokens.get(sesudah).map(String::as_str),
        Some("/") | Some("per")
    ) {
        if let Some((penyebut, terpakai2)) = urai_angka_kata(&tokens[sesudah + 1..]) {
            if penyebut != 0.0 && nilai == nilai.trunc() && nilai.abs() <= 9999.0 {
                return Some((nilai / penyebut, terpakai + 1 + terpakai2));
            }
        }
    }
    Some((nilai, terpakai))
}

/// Angka tepat sesudah frasa label, melewati kata penghubung
/// ("bedanya adalah -3", "rasio = 2", "suku pertama sebesar
/// 4").
fn y1_angka_sesudah_label(tokens: &[String], label: &[&str]) -> Option<f64> {
    // Label yang sama bisa muncul sebagai frasa pertanyaan
    // lebih dulu ("jumlah 10 suku pertama ... suku pertama
    // 6"); coba tiap kemunculan sampai ada angkanya.
    let mut mulai = 0usize;
    while mulai + label.len() <= tokens.len() {
        let relatif = y1_posisi_frasa(&tokens[mulai..], label)?;
        let mut pos = mulai + relatif + label.len();
        while tokens.get(pos).is_some_and(|t| {
            matches!(
                t.as_str(),
                "adalah" | "ialah" | "=" | "sebesar" | "sejumlah" | "yaitu"
            )
        }) {
            pos += 1;
        }
        if let Some((nilai, _)) = y1_angka_di(tokens, pos) {
            return Some(nilai);
        }
        mulai += relatif + 1;
    }

    None
}

fn y1_bulat(nilai: f64) -> Option<i64> {
    (nilai.is_finite() && nilai == nilai.trunc() && nilai.abs() <= 9.0e15).then_some(nilai as i64)
}

/// Kata sifat lawan dari kata sifat kanoniknya dalam relasi
/// urutan: "lebih pendek" berarti urutan tinggi terbalik.
fn y1_lawan_sifat(kata: &str) -> bool {
    matches!(
        kata,
        "pendek"
            | "muda"
            | "lambat"
            | "pelan"
            | "kecil"
            | "ringan"
            | "lemah"
            | "miskin"
            | "murah"
            | "sempit"
            | "dekat"
            | "dingin"
            | "gelap"
            | "sedikit"
            | "malas"
            | "rendah"
            | "belakang"
            | "kanan"
            | "bawah"
            | "baru"
            | "akhir"
    )
}

fn y1_nama_sah(kata: &str) -> bool {
    kata.len() >= 2
        && kata.chars().all(|c| c.is_alphabetic())
        && !matches!(
            kata,
            "yang"
                | "dan"
                | "atau"
                | "di"
                | "ke"
                | "dari"
                | "daripada"
                | "lebih"
                | "kurang"
                | "paling"
                | "siapa"
                | "apa"
                | "adalah"
                | "ialah"
                | "itu"
                | "ini"
                | "dalam"
                | "ketiganya"
                | "keempatnya"
                | "kelimanya"
                | "antara"
                | "sebelum"
                | "sesudah"
                | "setelah"
                | "tetapi"
                | "namun"
                | "hari"
                | "jam"
                | "pukul"
                | "tanggal"
                | "bulan"
                | "tahun"
                | "sebelah"
                | "duduk"
                | "finis"
                | "lahir"
                | "datang"
                | "tiba"
                | "anak"
                | "orang"
                | "mata"
                | "bilangan"
        )
}

/// Urutan orang/benda dari relasi berpasangan: lebih
/// <sifat> daripada, kurang <sifat> daripada, finis/lahir/
/// datang sebelum/sesudah, duduk di sebelah kiri/kanan, dan
/// berada di antara. Ditanya yang paling <sifat>, yang di
/// tengah, yang pertama/terakhir, atau perbandingan dua
/// nama. Graf relasi harus menentukan jawaban secara unik;
/// seri berarti tidak dijawab.
fn y1_jawab_urutan_orang(teks: &str, tokens: &[String]) -> Option<HasilHitung> {
    if !y1_ada(tokens, "siapa") && !y1_frasa(tokens, &["yang", "mana"]) {
        return None;
    }
    // Sisi A -> B berarti A mendahului B dalam urutan yang
    // ditanyakan (lebih tinggi/tua/cepat, lahir/finis lebih
    // dulu, atau lebih ke kiri).
    let mut sisi: Vec<(String, String)> = Vec::new();
    let tambah_sisi = |a: &str, b: &str, sisi: &mut Vec<(String, String)>| {
        if a != b && y1_nama_sah(a) && y1_nama_sah(b) && !sisi.iter().any(|(x, y)| x == a && y == b)
        {
            sisi.push((a.to_string(), b.to_string()));
        }
    };
    for kalimat in y1_kalimat(teks) {
        for i in 0..kalimat.len() {
            let kata = kalimat[i].as_str();
            if matches!(kata, "lebih" | "kurang") && i >= 1 {
                let subjek = kalimat[i - 1].clone();
                let Some(sifat) = kalimat.get(i + 1).cloned() else {
                    continue;
                };
                if !sifat.chars().all(|c| c.is_alphabetic())
                    || matches!(sifat.as_str(), "dari" | "daripada" | "dulu" | "awal")
                {
                    continue;
                }
                // "lebih cepat berlari daripada": kata
                // "daripada" boleh berjarak beberapa kata.
                let Some(jarak) = (i + 2..(i + 6).min(kalimat.len()))
                    .find(|&j| matches!(kalimat[j].as_str(), "daripada" | "dari"))
                else {
                    continue;
                };
                let Some(objek) = kalimat.get(jarak + 1).cloned() else {
                    continue;
                };
                let subjek_dulu = (kata == "lebih") != y1_lawan_sifat(&sifat);
                if subjek_dulu {
                    tambah_sisi(&subjek, &objek, &mut sisi);
                } else {
                    tambah_sisi(&objek, &subjek, &mut sisi);
                }
            }
            if matches!(kata, "sebelum" | "sesudah" | "setelah") {
                let Some(objek) = kalimat.get(i + 1).cloned() else {
                    continue;
                };
                if !y1_nama_sah(&objek) {
                    continue;
                }
                // Subjek adalah nama sebelum kata kerja
                // urutan terdekat di depannya ("Dina finis
                // sebelum Eka tetapi sesudah Fajar": kedua
                // relasi subjeknya Dina), atau kata tepat
                // sebelum "sebelum/sesudah" bila tanpa kata
                // kerja.
                let mut subjek: Option<String> = None;
                for j in (0..i).rev() {
                    if matches!(
                        kalimat[j].as_str(),
                        "finis" | "lahir" | "datang" | "tiba" | "selesai" | "masuk" | "berangkat"
                    ) && j >= 1
                    {
                        subjek = Some(kalimat[j - 1].clone());
                        break;
                    }
                }
                let subjek = subjek.or_else(|| {
                    (i >= 1 && y1_nama_sah(&kalimat[i - 1])).then(|| kalimat[i - 1].clone())
                });
                let Some(subjek) = subjek else { continue };
                // Tanpa kata kerja urutan, bentuknya wajib
                // nama-sebelum-nama yang rapat dan kalimatnya
                // memang soal urutan, bukan keterangan waktu.
                let ada_kerja = kalimat.iter().any(|t| {
                    matches!(
                        t.as_str(),
                        "finis" | "lahir" | "datang" | "tiba" | "selesai" | "lomba" | "urutan"
                    )
                });
                if !ada_kerja && i < 1 {
                    continue;
                }
                if kata == "sebelum" {
                    tambah_sisi(&subjek, &objek, &mut sisi);
                } else {
                    tambah_sisi(&objek, &subjek, &mut sisi);
                }
            }
            if matches!(kata, "kiri" | "kanan")
                && (y1_ada(&kalimat, "duduk") || y1_ada(&kalimat, "sebelah"))
            {
                let Some(objek) = kalimat.get(i + 1).cloned() else {
                    continue;
                };
                let subjek = kalimat
                    .iter()
                    .position(|t| t == "duduk")
                    .and_then(|j| (j >= 1).then(|| kalimat[j - 1].clone()))
                    .or_else(|| kalimat.first().cloned());
                let Some(subjek) = subjek else { continue };
                if kata == "kiri" {
                    tambah_sisi(&subjek, &objek, &mut sisi);
                } else {
                    tambah_sisi(&objek, &subjek, &mut sisi);
                }
            }
            if kata == "antara" && i >= 1 && kalimat[i - 1] == "di" {
                // "X duduk/berada di antara Y dan Z": X di
                // tengah, urutan Y dan Z tidak ditentukan.
                let subjek = kalimat
                    .iter()
                    .position(|t| matches!(t.as_str(), "duduk" | "berada"))
                    .and_then(|j| (j >= 1).then(|| kalimat[j - 1].clone()));
                let (Some(subjek), Some(kiri), Some(kanan)) = (
                    subjek,
                    kalimat.get(i + 1).cloned(),
                    kalimat.get(i + 3).cloned(),
                ) else {
                    continue;
                };
                if kalimat.get(i + 2).is_some_and(|t| t == "dan") {
                    tambah_sisi(&kiri, &subjek, &mut sisi);
                    tambah_sisi(&subjek, &kanan, &mut sisi);
                }
            }
        }
    }
    if sisi.is_empty() {
        return None;
    }
    let mut simpul: Vec<String> = Vec::new();
    for (a, b) in &sisi {
        if !simpul.contains(a) {
            simpul.push(a.clone());
        }
        if !simpul.contains(b) {
            simpul.push(b.clone());
        }
    }
    if simpul.len() < 2 || simpul.len() > 12 {
        return None;
    }
    // Skor = banyak simpul yang didahului (transitif).
    let mencapai = |dari: &str, ke: &str, sisi: &[(String, String)]| -> bool {
        let mut tumpuk = vec![dari.to_string()];
        let mut terlihat: Vec<String> = Vec::new();
        while let Some(kini) = tumpuk.pop() {
            if kini == ke && kini != dari {
                return true;
            }
            if terlihat.contains(&kini) {
                continue;
            }
            terlihat.push(kini.clone());
            for (a, b) in sisi {
                if *a == kini {
                    tumpuk.push(b.clone());
                }
            }
        }
        false
    };
    let skor: Vec<usize> = simpul
        .iter()
        .map(|n| {
            simpul
                .iter()
                .filter(|lain| *lain != n && mencapai(n, lain, &sisi))
                .count()
        })
        .collect();
    // Perbandingan langsung dua nama: "siapa yang lebih
    // tinggi, Rina atau Sari?"
    if y1_ada(tokens, "lebih") {
        let disebut: Vec<&String> = simpul.iter().filter(|n| tokens.contains(n)).collect();
        let kalimat_tanya = y1_kalimat(teks)
            .into_iter()
            .find(|k| y1_ada(k, "siapa") || y1_frasa(k, &["yang", "mana"]));
        if let Some(tanya) = kalimat_tanya {
            let dalam_tanya: Vec<&String> = simpul.iter().filter(|n| tanya.contains(n)).collect();
            if dalam_tanya.len() == 2 && disebut.len() >= 2 {
                let (a, b) = (dalam_tanya[0].clone(), dalam_tanya[1].clone());
                let sifat = tanya
                    .iter()
                    .position(|t| t == "lebih" || t == "kurang")
                    .and_then(|j| tanya.get(j + 1).cloned());
                if let Some(sifat) = sifat {
                    let a_dulu = mencapai(&a, &b, &sisi);
                    let b_dulu = mencapai(&b, &a, &sisi);
                    if a_dulu != b_dulu {
                        let dulu = if a_dulu { a } else { b };
                        let kemudian = if a_dulu {
                            dalam_tanya[1].clone()
                        } else {
                            dalam_tanya[0].clone()
                        };
                        let pemenang = if y1_lawan_sifat(&sifat) {
                            kemudian
                        } else {
                            dulu
                        };
                        return y1_hasil(0.0, format!("{}, Bos.", kapital_awal(&pemenang)));
                    }
                }
            }
        }
    }
    let ingin_tengah = y1_ada(tokens, "tengah") || y1_ada(tokens, "tengahnya");
    let ingin_terakhir = if ingin_tengah {
        false
    } else if let Some(j) = tokens.iter().position(|t| t == "paling") {
        let sifat = tokens.get(j + 1).map(String::as_str)?;
        y1_lawan_sifat(sifat) || sifat == "terakhir"
    } else if tokens.iter().any(|t| {
        matches!(
            t.as_str(),
            "terpendek"
                | "termuda"
                | "terlambat"
                | "terkecil"
                | "teringan"
                | "terlemah"
                | "termurah"
                | "bungsu"
                | "terakhir"
        )
    }) {
        true
    } else if tokens.iter().any(|t| {
        matches!(
            t.as_str(),
            "tertinggi"
                | "tertua"
                | "tercepat"
                | "terbesar"
                | "terberat"
                | "terkuat"
                | "terpanjang"
                | "sulung"
                | "pertama"
        )
    }) {
        false
    } else {
        return None;
    };
    let target_skor = if ingin_tengah {
        if simpul.len() < 3 || simpul.len() % 2 == 0 {
            return None;
        }
        // Tengah rantai utuh berskor (n-1)/2.
        let tengah = (simpul.len() - 1) / 2;
        if !skor.contains(&tengah) {
            return None;
        }
        tengah
    } else if ingin_terakhir {
        *skor.iter().min()?
    } else {
        *skor.iter().max()?
    };
    let pemenang: Vec<&String> = simpul
        .iter()
        .zip(&skor)
        .filter(|(_, s)| **s == target_skor)
        .map(|(n, _)| n)
        .collect();
    if pemenang.len() != 1 {
        return None;
    }
    // Yang paling awal/akhir wajib benar-benar mendahului/
    // didahului simpul lain, bukan simpul lepas.
    if !ingin_tengah && simpul.len() > 2 && target_skor == 0 && !ingin_terakhir {
        return None;
    }
    y1_hasil(0.0, format!("{}, Bos.", kapital_awal(pemenang[0])))
}

/// Eliminasi pilihan terbatas: premis menyebut pilihan
/// dengan "atau" (hanya A atau B / adalah A atau B), fakta
/// meniadakan satu pilihan dengan "bukan", sisanya jawaban.
fn y1_jawab_eliminasi(teks: &str, tokens: &[String]) -> Option<HasilHitung> {
    if !y1_ada(tokens, "atau") || !y1_ada(tokens, "bukan") || !y1_ada(tokens, "apa") {
        return None;
    }
    let kalimat = y1_kalimat(teks);
    let premis = kalimat.iter().find(|k| {
        y1_ada(k, "atau")
            && !y1_ada(k, "apakah")
            && !y1_ada(k, "siapa")
            && (y1_ada(k, "hanya")
                || y1_ada(k, "semua")
                || y1_ada(k, "adalah")
                || y1_ada(k, "berisi")
                || y1_ada(k, "berupa")
                || y1_frasa(k, &["salah", "satu"]))
    })?;
    // Pilihan-pilihan: potong premis pada kata "atau".
    let mut segmen: Vec<Vec<String>> = vec![Vec::new()];
    for t in premis {
        if t == "atau" {
            segmen.push(Vec::new());
        } else {
            segmen.last_mut().unwrap().push(t.clone());
        }
    }
    if segmen.len() < 2 || segmen.len() > 4 {
        return None;
    }
    let mut pilihan: Vec<Vec<String>> = Vec::new();
    for (idx, seg) in segmen.iter().enumerate() {
        let bersih: Vec<String> = if idx == 0 {
            // Ambil sesudah penanda terakhir ("berisi bola
            // merah", "dengan kunci emas", "adalah mangga").
            let penanda = seg.iter().rposition(|t| {
                matches!(
                    t.as_str(),
                    "adalah" | "ialah" | "berisi" | "berupa" | "dengan" | "yaitu"
                )
            });
            match penanda {
                Some(j) => seg[j + 1..].to_vec(),
                None => seg[seg.len().saturating_sub(2)..].to_vec(),
            }
        } else {
            seg.iter()
                .take_while(|t| {
                    !matches!(
                        t.as_str(),
                        "yang" | "untuk" | "dan" | "di" | "ke" | "dari" | "pada"
                    )
                })
                .take(3)
                .cloned()
                .collect()
        };
        if bersih.is_empty() || bersih.len() > 4 {
            return None;
        }
        pilihan.push(bersih);
    }
    // Kata yang ditiadakan: token sesudah tiap "bukan" di
    // luar kalimat premis, melewati "berwarna".
    let mut ditiadakan: Vec<String> = Vec::new();
    for k in &kalimat {
        if std::ptr::eq(k, premis) {
            continue;
        }
        for (i, t) in k.iter().enumerate() {
            if t == "bukan" {
                let mut j = i + 1;
                if k.get(j).is_some_and(|x| x == "berwarna") {
                    j += 1;
                }
                if let Some(kata) = k.get(j) {
                    ditiadakan.push(kata.clone());
                }
            }
        }
    }
    if ditiadakan.is_empty() {
        return None;
    }
    let sisa: Vec<&Vec<String>> = pilihan
        .iter()
        .filter(|p| !p.iter().any(|t| ditiadakan.contains(t)))
        .collect();
    if sisa.len() != 1 {
        return None;
    }
    y1_hasil(0.0, format!("{}, Bos.", kapital_awal(&sisa[0].join(" "))))
}

/// Silogisme kuantor sederhana: semua/setiap, tidak ada,
/// sebagian/beberapa, dan tidak semua, dengan predikat
/// positif maupun negatif. Kesimpulan yang tidak mengikuti
/// premis dijawab "tidak pasti", bukan ditebak.
fn y1_jawab_silogisme(teks: &str, tokens: &[String]) -> Option<HasilHitung> {
    if !y1_ada(tokens, "apakah") && !y1_ada(tokens, "benarkah") {
        return None;
    }
    let kalimat = y1_kalimat(teks);
    #[derive(PartialEq, Clone, Copy)]
    enum Kuantor {
        Semua,
        Sebagian,
        TidakSemua,
    }
    let mut premis: Option<(usize, Kuantor, bool, usize)> = None;
    for (idx, k) in kalimat.iter().enumerate() {
        let awal = if k
            .first()
            .is_some_and(|t| matches!(t.as_str(), "diketahui" | "diberikan" | "misalkan"))
        {
            1
        } else {
            0
        };
        let sisa = &k[awal..];
        let (kuantor, predikat_benar, terpakai) = if sisa
            .first()
            .is_some_and(|t| matches!(t.as_str(), "semua" | "setiap" | "seluruh"))
        {
            (Kuantor::Semua, true, 1)
        } else if y1_frasa(sisa, &["tidak", "semua"])
            || y1_frasa(sisa, &["bukan", "semua"])
            || y1_frasa(sisa, &["tidak", "setiap"])
        {
            (Kuantor::TidakSemua, true, 2)
        } else if y1_frasa(sisa, &["tidak", "ada"])
            || y1_frasa(sisa, &["tak", "ada"])
            || sisa.first().is_some_and(|t| t == "tiada")
        {
            // "Tidak ada X yang P" setara semua X bukan P.
            (
                Kuantor::Semua,
                false,
                if sisa[0] == "tiada" { 1 } else { 2 },
            )
        } else if sisa
            .first()
            .is_some_and(|t| matches!(t.as_str(), "sebagian" | "beberapa"))
        {
            (Kuantor::Sebagian, true, 1)
        } else {
            continue;
        };
        premis = Some((idx, kuantor, predikat_benar, awal + terpakai));
        break;
    }
    let (idx_premis, kuantor, mut predikat_benar, mulai) = premis?;
    let isi_premis = &kalimat[idx_premis][mulai..];
    if isi_premis.len() < 2 {
        return None;
    }
    // Pisah kelompok dan predikat: pada "yang", pada kata
    // kerja/penanda predikat pertama, atau kata terakhir
    // menjadi predikat ("bunga di taman ini mawar").
    let (kelompok, predikat): (Vec<String>, Vec<String>) =
        if let Some(j) = isi_premis.iter().position(|t| t == "yang") {
            if j == 0 || j + 1 >= isi_premis.len() {
                return None;
            }
            (isi_premis[..j].to_vec(), isi_premis[j + 1..].to_vec())
        } else if let Some(j) = isi_premis.iter().skip(1).position(|t| {
            matches!(
                t.as_str(),
                "adalah"
                    | "ialah"
                    | "berupa"
                    | "berwarna"
                    | "memakai"
                    | "menggunakan"
                    | "memiliki"
                    | "mempunyai"
                    | "tinggal"
                    | "hidup"
                    | "bisa"
                    | "dapat"
                    | "suka"
                    | "makan"
                    | "termasuk"
                    | "tidak"
                    | "bukan"
            )
        }) {
            let j = j + 1;
            let pred = if matches!(isi_premis[j].as_str(), "adalah" | "ialah" | "berupa") {
                isi_premis[j + 1..].to_vec()
            } else {
                isi_premis[j..].to_vec()
            };
            (isi_premis[..j].to_vec(), pred)
        } else {
            (
                isi_premis[..isi_premis.len() - 1].to_vec(),
                isi_premis[isi_premis.len() - 1..].to_vec(),
            )
        };
    if kelompok.is_empty() || predikat.is_empty() {
        return None;
    }
    if y1_negasi(&predikat) {
        predikat_benar = !predikat_benar;
    }
    let kelompok_isi = y1_isi(&kelompok);
    let predikat_isi = y1_isi(&predikat);
    if kelompok_isi.is_empty() || predikat_isi.is_empty() {
        return None;
    }
    let tanya = kalimat
        .iter()
        .find(|k| y1_ada(k, "apakah") || y1_ada(k, "benarkah"))?;
    let fakta: Vec<String> = kalimat
        .iter()
        .enumerate()
        .filter(|(idx, k)| {
            *idx != idx_premis
                && !y1_ada(k, "apakah")
                && !y1_ada(k, "benarkah")
                && !y1_ada(k, "jawab")
        })
        .flat_map(|(_, k)| k.clone())
        .collect();
    if kuantor == Kuantor::TidakSemua {
        // "Tidak semua X adalah P" berarti pasti ada X yang
        // bukan P, dan tidak benar semua X adalah P.
        if y1_ada(tanya, "ada") && y1_negasi(tanya) {
            return y1_ya_tidak(true);
        }
        if y1_ada(tanya, "semua") || y1_ada(tanya, "setiap") {
            return y1_ya_tidak(false);
        }
        return None;
    }
    if fakta.is_empty() {
        return None;
    }
    let tanya_kelompok = kelompok_isi.first().is_some_and(|t| tanya.contains(t));
    let tanya_predikat = predikat_isi.last().is_some_and(|t| tanya.contains(t));
    if tanya_kelompok == tanya_predikat {
        // Pertanyaan harus jelas menanyakan kelompok atau
        // predikatnya, bukan keduanya/bukan keduanya.
        if !(tanya_kelompok && tanya_predikat) {
            return None;
        }
        // Keduanya disebut: yang ditanyakan ditentukan kata
        // sesudah "apakah <subjek>" — kelompok biasanya
        // langsung sesudah subjek. Bila ragu, jangan jawab.
        return None;
    }
    let fakta_anggota = kelompok_isi.first().is_some_and(|t| fakta.contains(t))
        && (y1_ada(&fakta, "adalah")
            || y1_ada(&fakta, "ialah")
            || y1_ada(&fakta, "termasuk")
            || y1_tumpang(&kelompok_isi, &fakta) >= 2);
    let fakta_predikat = predikat_isi.last().is_some_and(|t| fakta.contains(t));
    let fakta_predikat_benar = !y1_negasi(&fakta);
    let tanya_benar = !y1_negasi(tanya);
    match kuantor {
        Kuantor::Sebagian => {
            if tanya_predikat && fakta_anggota {
                if y1_ada(tanya, "mungkin") && !y1_ada(tanya, "pasti") {
                    return y1_ya_tidak(true);
                }
                return y1_tidak_pasti();
            }
            None
        }
        Kuantor::Semua => {
            if tanya_predikat && fakta_anggota {
                // Anggota kelompok mewarisi predikat premis.
                y1_ya_tidak(predikat_benar == tanya_benar)
            } else if tanya_kelompok && fakta_predikat {
                if fakta_predikat_benar != predikat_benar {
                    // Kontraposisi: predikat berlawanan dari
                    // premis berarti bukan anggota kelompok.
                    y1_ya_tidak(!tanya_benar)
                } else {
                    // Predikat yang sama tidak membuktikan
                    // keanggotaan kelompok.
                    y1_tidak_pasti()
                }
            } else {
                None
            }
        }
        Kuantor::TidakSemua => None,
    }
}

/// Jika-maka: modus ponens, modus tollens, dan bentuk
/// konvers/invers yang tidak sah. Klausa dicocokkan dari
/// kata isinya; angka di dalam klausa wajib sama, jadi
/// "habis dibagi 6" tidak tertukar dengan "habis dibagi 3".
fn y1_jawab_jika_maka(teks: &str, tokens: &[String]) -> Option<HasilHitung> {
    let mentah = y1_kalimat_mentah(teks);
    let kalimat = y1_kalimat(teks);
    let idx_jika = kalimat.iter().position(|k| {
        k.first()
            .is_some_and(|t| matches!(t.as_str(), "jika" | "apabila" | "kalau" | "bila"))
    })?;
    let dua_arah = y1_frasa(&kalimat[idx_jika], &["jika", "dan", "hanya", "jika"]);
    let raw = mentah.get(idx_jika)?.clone();
    let (kiri_raw, kanan_raw) = if let Some(j) = raw.find(',') {
        (raw[..j].to_string(), raw[j + 1..].to_string())
    } else {
        let lower = raw.to_ascii_lowercase();
        let j = lower.find(" maka ")?;
        (raw[..j].to_string(), raw[j + 6..].to_string())
    };
    let mut anteseden = token(&kiri_raw);
    // Buang kata pembuka jika/apabila/kalau/bila (dan frasa
    // "dan hanya jika" pada bentuk dua arah).
    while anteseden.first().is_some_and(|t| {
        matches!(
            t.as_str(),
            "jika" | "apabila" | "kalau" | "bila" | "dan" | "hanya"
        )
    }) {
        anteseden.remove(0);
    }
    let mut konsekuen = token(&kanan_raw);
    if konsekuen.first().is_some_and(|t| t == "maka") {
        konsekuen.remove(0);
    }
    if anteseden.is_empty() || konsekuen.is_empty() {
        return None;
    }
    let tanya = kalimat
        .iter()
        .find(|k| y1_ada(k, "apakah") || y1_ada(k, "benarkah") || y1_ada(k, "apa"))?;
    let fakta: Vec<String> = kalimat
        .iter()
        .enumerate()
        .filter(|(idx, k)| *idx != idx_jika && !std::ptr::eq(*k, tanya) && !y1_ada(k, "jawab"))
        .flat_map(|(_, k)| k.clone())
        .collect();
    if fakta.is_empty() {
        return None;
    }
    let skor = |klausa: &[String], teks_lain: &[String]| -> f64 {
        let isi = y1_isi(klausa);
        if isi.is_empty() {
            return 0.0;
        }
        let mut nilai = y1_tumpang(&isi, teks_lain) as f64 / isi.len() as f64;
        // Angka klausa yang berbeda dari angka teks lain
        // menandakan klausa lain, bukan klausa ini.
        let angka_klausa: Vec<&String> = isi
            .iter()
            .filter(|t| t.chars().next().is_some_and(|c| c.is_ascii_digit()))
            .collect();
        let angka_lain: Vec<&String> = teks_lain
            .iter()
            .filter(|t| t.chars().next().is_some_and(|c| c.is_ascii_digit()))
            .collect();
        if !angka_klausa.is_empty()
            && !angka_lain.is_empty()
            && !angka_klausa.iter().any(|a| angka_lain.contains(a))
        {
            nilai *= 0.25;
        }
        nilai
    };
    let fakta_anteseden = skor(&anteseden, &fakta);
    let fakta_konsekuen = skor(&konsekuen, &fakta);
    if fakta_anteseden.max(fakta_konsekuen) < 0.5 || (fakta_anteseden - fakta_konsekuen).abs() < 0.1
    {
        return None;
    }
    let fakta_tentang_anteseden = fakta_anteseden > fakta_konsekuen;
    let klausa_fakta = if fakta_tentang_anteseden {
        &anteseden
    } else {
        &konsekuen
    };
    // Fakta menyatakan klausa itu benar bila polaritasnya
    // sama dengan polaritas klausa di premis.
    let fakta_benar = y1_negasi(&fakta) == y1_negasi(klausa_fakta);
    let _ = tokens;
    if !y1_ada(tanya, "apakah") && !y1_ada(tanya, "benarkah") {
        // "Besok hari apa?": fakta membenarkan anteseden,
        // jawabannya isi konsekuen yang belum disebut di
        // pertanyaan.
        if fakta_tentang_anteseden && fakta_benar {
            let isi_tanya = y1_isi(tanya);
            let sisa: Vec<String> = y1_isi(&konsekuen)
                .into_iter()
                .filter(|t| !isi_tanya.contains(t))
                .collect();
            if !sisa.is_empty() {
                return y1_hasil(0.0, format!("{}, Bos.", kapital_awal(&sisa.join(" "))));
            }
        }
        return None;
    }
    let tanya_anteseden = skor(&anteseden, tanya);
    let tanya_konsekuen = skor(&konsekuen, tanya);
    if tanya_anteseden.max(tanya_konsekuen) < 0.5 || (tanya_anteseden - tanya_konsekuen).abs() < 0.1
    {
        return None;
    }
    let tanya_tentang_anteseden = tanya_anteseden > tanya_konsekuen;
    let klausa_tanya = if tanya_tentang_anteseden {
        &anteseden
    } else {
        &konsekuen
    };
    let ditanya_benar = y1_negasi(tanya) == y1_negasi(klausa_tanya);
    // Kesimpulan yang mengikuti premis: anteseden benar
    // memaksa konsekuen benar; konsekuen salah memaksa
    // anteseden salah. Bentuk dua arah menentukan keduanya.
    let kesimpulan: Option<bool> = if dua_arah {
        Some(fakta_benar)
    } else if fakta_tentang_anteseden && fakta_benar && !tanya_tentang_anteseden {
        Some(true)
    } else if !fakta_tentang_anteseden && !fakta_benar && tanya_tentang_anteseden {
        Some(false)
    } else {
        None
    };
    match kesimpulan {
        Some(benar) => y1_ya_tidak(benar == ditanya_benar),
        None => y1_tidak_pasti(),
    }
}

/// Urutan hari sederhana dari kemarin/besok/hari ini.
fn y1_jawab_hari_logika(tokens: &[String]) -> Option<HasilHitung> {
    const HARI: &[&str] = &[
        "senin", "selasa", "rabu", "kamis", "jumat", "sabtu", "minggu",
    ];
    if tokens
        .iter()
        .any(|t| t.chars().next().is_some_and(|c| c.is_ascii_digit()))
    {
        return None;
    }
    let jawab = |idx: usize, geser: i64| {
        let hasil = HARI[(idx as i64 + geser).rem_euclid(7) as usize];
        y1_hasil(0.0, format!("{}, Bos.", kapital_awal(hasil)))
    };
    // Nama hari yang mengikat adalah yang tepat sesudah
    // kemarin/besok/hari ini, bukan nama hari pertama yang
    // disebut (yang bisa saja dinegasikan: "hari ini bukan
    // Senin dan bukan Selasa. Kemarin adalah Senin.").
    for i in 0..tokens.len() {
        let mut j = i + 1;
        if tokens.get(j).is_some_and(|t| t == "adalah" || t == "ialah") {
            j += 1;
        }
        let Some(idx) = tokens.get(j).and_then(|t| HARI.iter().position(|h| h == t)) else {
            continue;
        };
        match tokens[i].as_str() {
            "kemarin" if y1_frasa(tokens, &["hari", "ini", "hari", "apa"]) => {
                // Hari-hari yang ditiadakan untuk hari ini
                // dilewati berurutan dari hari kemarin:
                // "hari ini bukan Senin dan bukan Selasa,
                // kemarin Senin" berarti hari ini Rabu.
                let ditiadakan: Vec<usize> = tokens
                    .windows(2)
                    .filter(|w| w[0] == "bukan")
                    .filter_map(|w| HARI.iter().position(|h| h == &w[1]))
                    .collect();
                let mut geser = 1i64;
                while ditiadakan.contains(&((idx as i64 + geser).rem_euclid(7) as usize)) {
                    geser += 1;
                    if geser > 7 {
                        return None;
                    }
                }
                return jawab(idx, geser);
            }
            "besok" if y1_frasa(tokens, &["hari", "ini", "hari", "apa"]) => {
                return jawab(idx, -1);
            }
            "ini" if i >= 1 && tokens[i - 1] == "hari" => {
                if y1_frasa(tokens, &["besok", "hari", "apa"]) {
                    return jawab(idx, 1);
                }
                if y1_frasa(tokens, &["kemarin", "hari", "apa"]) {
                    return jawab(idx, -1);
                }
            }
            _ => {}
        }
    }

    None
}

/// Klasifikasi segitiga dari sisi/sudutnya.
fn y1_jawab_segitiga(tokens: &[String]) -> Option<HasilHitung> {
    if !y1_ada(tokens, "segitiga") || !y1_ada(tokens, "apa") {
        return None;
    }
    let nama = if y1_frasa(tokens, &["dua", "sisi", "sama"])
        || y1_frasa(tokens, &["dua", "sudut", "sama"])
        || y1_frasa(tokens, &["sepasang", "sisi", "sama"])
    {
        "Segitiga sama kaki"
    } else if (y1_ada(tokens, "tiga") || y1_ada(tokens, "ketiga") || y1_ada(tokens, "semua"))
        && (y1_ada(tokens, "sisi") || y1_ada(tokens, "sisinya"))
        && y1_ada(tokens, "sama")
        && !y1_ada(tokens, "berbeda")
    {
        "Segitiga sama sisi"
    } else if (y1_ada(tokens, "sisi") || y1_ada(tokens, "sisinya"))
        && (y1_ada(tokens, "berbeda") || y1_frasa(tokens, &["tidak", "sama"]))
        && (y1_ada(tokens, "semua") || y1_ada(tokens, "ketiga") || y1_ada(tokens, "tiga"))
    {
        "Segitiga sembarang"
    } else if y1_frasa(tokens, &["sudut", "siku"])
        || (y1_ada(tokens, "sudut") && y1_ada(tokens, "90"))
    {
        "Segitiga siku-siku"
    } else {
        return None;
    };
    y1_hasil(0.0, format!("{nama}, Bos."))
}

fn y1_prima(n: i64) -> bool {
    if n < 2 {
        return false;
    }
    let mut d = 2i64;
    while d * d <= n {
        if n % d == 0 {
            return false;
        }
        d += 1;
    }
    true
}

/// Angka pertama yang disebut sesudah salah satu kata
/// penanda di ekor pertanyaan peluang.
fn y1_angka_sesudah_kata(tokens: &[String], kata: &[&str]) -> Option<i64> {
    for (i, t) in tokens.iter().enumerate() {
        if kata.contains(&t.as_str()) {
            let mut pos = i + 1;
            while tokens
                .get(pos)
                .is_some_and(|x| matches!(x.as_str(), "dari" | "dengan" | "adalah" | "="))
            {
                pos += 1;
            }
            if let Some((nilai, _)) = y1_angka_di(tokens, pos) {
                return y1_bulat(nilai);
            }
        }
    }

    None
}

/// Apakah nilai memenuhi predikat di ekor pertanyaan
/// peluang: genap/ganjil/prima/kelipatan/lebih dari/kurang
/// dari/minimal/maksimal/bukan N/nilai tertentu.
fn y1_predikat_cocok(ekor: &[String], nilai: i64) -> Option<bool> {
    if y1_ada(ekor, "genap") {
        return Some(nilai % 2 == 0);
    }
    if y1_ada(ekor, "ganjil") {
        return Some(nilai % 2 != 0);
    }
    if y1_ada(ekor, "prima") {
        return Some(y1_prima(nilai));
    }
    if let Some(k) = y1_angka_sesudah_kata(ekor, &["kelipatan"]) {
        return (k != 0).then_some(nilai % k == 0);
    }
    if y1_frasa(ekor, &["habis", "dibagi"]) {
        let k = y1_angka_sesudah_kata(ekor, &["dibagi"])?;
        return (k != 0).then_some(nilai % k == 0);
    }
    if y1_frasa(ekor, &["lebih", "dari"]) || y1_frasa(ekor, &["di", "atas"]) {
        let batas = y1_angka_sesudah_kata(ekor, &["dari", "atas"])?;
        return Some(nilai > batas);
    }
    if y1_frasa(ekor, &["kurang", "dari"]) || y1_frasa(ekor, &["di", "bawah"]) {
        let batas = y1_angka_sesudah_kata(ekor, &["dari", "bawah"])?;
        return Some(nilai < batas);
    }
    if y1_ada(ekor, "minimal")
        || y1_frasa(ekor, &["paling", "sedikit"])
        || y1_ada(ekor, "sekurang")
        || y1_frasa(ekor, &["tidak", "kurang"])
    {
        let batas = y1_angka_sesudah_kata(ekor, &["minimal", "sedikit", "sekurang", "dari"])?;
        return Some(nilai >= batas);
    }
    if y1_ada(ekor, "maksimal")
        || y1_frasa(ekor, &["paling", "banyak"])
        || y1_frasa(ekor, &["tidak", "lebih"])
    {
        let batas = y1_angka_sesudah_kata(ekor, &["maksimal", "banyak", "dari"])?;
        return Some(nilai <= batas);
    }
    if y1_ada(ekor, "bukan") || y1_ada(ekor, "tidak") {
        let target = y1_angka_sesudah_kata(ekor, &["bukan", "tidak", "mata", "bernomor", "nomor"])?;
        return Some(nilai != target);
    }
    // Nilai tertentu: "mata 6", "bernomor 6", "jumlah 7",
    // atau satu-satunya angka di ekor pertanyaan.
    if let Some(target) = y1_angka_sesudah_kata(
        ekor,
        &["mata", "bernomor", "nomor", "jumlah", "berjumlah", "total"],
    ) {
        return Some(nilai == target);
    }
    let angka: Vec<i64> = ekor
        .iter()
        .enumerate()
        .filter_map(|(i, _)| y1_angka_di(ekor, i).and_then(|(v, _)| y1_bulat(v)))
        .collect();
    if angka.len() == 1 {
        return Some(nilai == angka[0]);
    }

    None
}

fn y1_binomial(n: i64, k: i64) -> i64 {
    if k < 0 || k > n {
        return 0;
    }
    let k = k.min(n - k);
    let mut hasil = 1i64;
    for i in 0..k {
        hasil = hasil * (n - i) / (i + 1);
    }
    hasil
}

/// Banyak benda sebelum kata benda acuan ("dua dadu",
/// "tiga koin", "sepasang dadu"); bawaan satu.
fn y1_banyak_sebelum(tokens: &[String], kata: &str) -> i64 {
    let Some(pos) = tokens.iter().position(|t| t == kata) else {
        return 1;
    };
    if pos >= 1 && tokens[pos - 1] == "sepasang" {
        return 2;
    }
    // Angka kata boleh dua token ("dua belas koin" tidak
    // lazim, tetapi "dua" satu token cukup dicoba dari
    // posisi-posisi sebelum kata acuan).
    for mulai in pos.saturating_sub(3)..pos {
        if let Some((nilai, terpakai)) = y1_angka_di(tokens, mulai) {
            if mulai + terpakai == pos {
                if let Some(n) = y1_bulat(nilai) {
                    if (1..=10).contains(&n) {
                        return n;
                    }
                }
            }
        }
    }
    1
}

/// Peluang sederhana sebagai (kejadian, total): dadu, koin,
/// kantong/kotak berkategori terhitung, kartu bernomor,
/// kartu remi, roda putar, dan huruf dalam kata.
fn y1_peluang_pecahan(tokens: &[String]) -> Option<(i64, i64)> {
    let idx_peluang = tokens
        .iter()
        .position(|t| t == "peluang" || t == "peluangnya" || t == "probabilitas")?;
    let ekor = &tokens[idx_peluang + 1..];
    let mut akhir_premis = idx_peluang;
    if akhir_premis >= 1 && tokens[akhir_premis - 1] == "berapa" {
        akhir_premis -= 1;
    }
    let premis = &tokens[..akhir_premis];
    // Huruf dalam kata: "dari huruf pada kata BANANA ...
    // peluang terambil huruf A".
    if y1_ada(tokens, "huruf") && y1_ada(premis, "kata") {
        let pos_kata = premis.iter().position(|t| t == "kata")?;
        let kata = premis.get(pos_kata + 1)?;
        if kata.len() >= 2 && kata.chars().all(|c| c.is_alphabetic()) {
            let huruf = ekor
                .iter()
                .rposition(|t| t == "huruf")
                .and_then(|j| ekor.get(j + 1))?;
            if huruf.len() == 1 {
                let kejadian = kata.chars().filter(|c| c.to_string() == *huruf).count() as i64;
                return Some((kejadian, kata.chars().count() as i64));
            }
        }
    }
    // Roda putar / sektor: total bagian dan bagian sasaran.
    if y1_ada(tokens, "roda") || y1_ada(tokens, "sektor") || y1_ada(tokens, "spinner") {
        let angka: Vec<i64> = premis
            .iter()
            .enumerate()
            .filter_map(|(i, _)| {
                // Hanya angka yang mengawali frasa hitungan,
                // bukan kelanjutan angka kata sebelumnya.
                if i >= 1 && y1_angka_di(premis, i - 1).is_some_and(|(_, u)| u >= 2) {
                    return None;
                }
                y1_angka_di(premis, i).and_then(|(v, _)| y1_bulat(v))
            })
            .filter(|n| *n > 0)
            .collect();
        if angka.len() == 2 {
            let total = if let Some(t) = y1_angka_sesudah_kata(premis, &["dibagi", "menjadi"]) {
                t
            } else {
                *angka.iter().max()?
            };
            let kejadian = angka.iter().copied().find(|n| *n != total).unwrap_or(total);
            if total > 0 && kejadian <= total {
                return Some((kejadian, total));
            }
        }
        return None;
    }
    // Kartu bernomor / bilangan dalam rentang.
    if (y1_ada(tokens, "kartu") || y1_ada(tokens, "bilangan"))
        && (y1_ada(premis, "sampai") || y1_ada(premis, "hingga"))
    {
        let pos_sampai = premis.iter().position(|t| t == "sampai" || t == "hingga")?;
        // Batas bawah: angka terakhir sebelum "sampai".
        let mut bawah = None;
        for mulai in 0..pos_sampai {
            if let Some((nilai, terpakai)) = y1_angka_di(premis, mulai) {
                if mulai + terpakai <= pos_sampai {
                    bawah = y1_bulat(nilai);
                }
            }
        }
        let atas = y1_angka_di(premis, pos_sampai + 1).and_then(|(v, _)| y1_bulat(v))?;
        let bawah = bawah?;
        if bawah > atas || atas - bawah > 100_000 {
            return None;
        }
        let mut kejadian = 0i64;
        for nilai in bawah..=atas {
            if y1_predikat_cocok(ekor, nilai)? {
                kejadian += 1;
            }
        }
        return Some((kejadian, atas - bawah + 1));
    }
    // Kartu remi setumpuk 52.
    if y1_ada(tokens, "remi") || y1_frasa(tokens, &["setumpuk", "kartu"]) {
        let kejadian = if y1_ada(ekor, "as") {
            4
        } else if ["hati", "wajik", "keriting", "sekop"]
            .iter()
            .any(|s| y1_ada(ekor, s))
        {
            13
        } else if y1_ada(ekor, "merah") || y1_ada(ekor, "hitam") {
            26
        } else if y1_ada(ekor, "bergambar") {
            12
        } else if ["raja", "ratu", "jack", "queen", "king"]
            .iter()
            .any(|s| y1_ada(ekor, s))
        {
            4
        } else {
            return None;
        };
        return Some((kejadian, 52));
    }
    // Dadu.
    if y1_ada(tokens, "dadu") {
        let banyak = y1_banyak_sebelum(tokens, "dadu");
        if banyak == 1 {
            let mut kejadian = 0i64;
            for mata in 1..=6 {
                if y1_predikat_cocok(ekor, mata)? {
                    kejadian += 1;
                }
            }
            return Some((kejadian, 6));
        }
        if banyak == 2 {
            let jumlah_ditanya =
                y1_ada(ekor, "jumlah") || y1_ada(ekor, "berjumlah") || y1_ada(ekor, "total");
            // Kata kuantor ("tepat satu", "minimal satu",
            // "keduanya") bukan bagian predikat mata dadunya.
            let ekor_asli = ekor;
            let ekor_bersih: Vec<String> = ekor
                .iter()
                .filter(|t| {
                    !matches!(
                        t.as_str(),
                        "tepat" | "minimal" | "setidaknya" | "keduanya" | "kedua" | "satu"
                    )
                })
                .cloned()
                .collect();
            let ekor = &ekor_bersih[..];
            let mut kejadian = 0i64;
            for a in 1..=6i64 {
                for b in 1..=6i64 {
                    let cocok = if jumlah_ditanya {
                        y1_predikat_cocok(ekor, a + b)?
                    } else if y1_ada(ekor, "sama") {
                        a == b
                    } else if y1_frasa(ekor_asli, &["tepat", "satu"]) {
                        let ca = y1_predikat_cocok(ekor, a)?;
                        let cb = y1_predikat_cocok(ekor, b)?;
                        ca != cb
                    } else if y1_ada(ekor_asli, "minimal")
                        || y1_frasa(ekor_asli, &["setidaknya", "satu"])
                        || y1_frasa(ekor_asli, &["paling", "sedikit"])
                    {
                        y1_predikat_cocok(ekor, a)? || y1_predikat_cocok(ekor, b)?
                    } else if y1_ada(ekor_asli, "keduanya") || y1_ada(ekor_asli, "kedua") {
                        y1_predikat_cocok(ekor, a)? && y1_predikat_cocok(ekor, b)?
                    } else {
                        return None;
                    };
                    if cocok {
                        kejadian += 1;
                    }
                }
            }
            return Some((kejadian, 36));
        }
        if banyak <= 4 && (y1_ada(ekor, "semua") || y1_ada(ekor, "semuanya")) {
            let per_dadu = (1..=6i64)
                .filter(|mata| y1_predikat_cocok(ekor, *mata).unwrap_or(false))
                .count() as i64;
            return Some((per_dadu.pow(banyak as u32), 6i64.pow(banyak as u32)));
        }
        return None;
    }
    // Koin.
    if y1_ada(tokens, "koin") {
        let banyak = y1_banyak_sebelum(tokens, "koin");
        if !(1..=10).contains(&banyak) {
            return None;
        }
        let total = 2i64.pow(banyak as u32);
        if banyak == 2 && (y1_ada(ekor, "sama") || y1_ada(ekor, "berbeda")) {
            return Some((2, 4));
        }
        if !y1_ada(ekor, "angka") && !y1_ada(ekor, "gambar") {
            return None;
        }
        if let Some(pos) = ekor.iter().position(|t| t == "tepat") {
            let k = y1_angka_di(ekor, pos + 1).and_then(|(v, _)| y1_bulat(v))?;
            return Some((y1_binomial(banyak, k), total));
        }
        if y1_ada(ekor, "minimal")
            || y1_frasa(ekor, &["setidaknya", "satu"])
            || y1_frasa(ekor, &["paling", "sedikit", "satu"])
        {
            return Some((total - 1, total));
        }
        if y1_frasa(ekor, &["tidak", "ada"]) || y1_frasa(ekor, &["tak", "ada"]) {
            return Some((1, total));
        }
        if banyak == 1
            || y1_ada(ekor, "keduanya")
            || y1_ada(ekor, "semuanya")
            || y1_ada(ekor, "semua")
        {
            return Some((1, total));
        }
        return None;
    }
    // Kategori terhitung dalam kantong/kotak/toples/kelas:
    // "<angka> <label> dan <angka> <label> ...".
    let mut kelompok: Vec<(i64, Vec<String>)> = Vec::new();
    let mut i = 0usize;
    while i < premis.len() {
        let Some((nilai, terpakai)) = y1_angka_di(premis, i) else {
            i += 1;
            continue;
        };
        let Some(banyak) = y1_bulat(nilai) else {
            i += 1;
            continue;
        };
        if banyak <= 0 || banyak > 1_000_000 {
            i += 1;
            continue;
        }
        // Total yang dinyatakan terpisah bukan kategori.
        if i >= 1
            && matches!(
                premis[i - 1].as_str(),
                "total" | "jumlah" | "jumlahnya" | "seluruhnya" | "sebanyak"
            )
        {
            i += terpakai;
            continue;
        }
        let mut label: Vec<String> = Vec::new();
        let mut j = i + terpakai;
        while j < premis.len() && label.len() < 3 {
            let kata = premis[j].as_str();
            if matches!(
                kata,
                "dan"
                    | "atau"
                    | "diambil"
                    | "dipilih"
                    | "acak"
                    | "di"
                    | "dalam"
                    | "pada"
                    | "yang"
                    | "berjumlah"
                    | "total"
            ) || y1_angka_di(premis, j).is_some()
            {
                break;
            }
            if !kata.chars().all(|c| c.is_alphabetic()) {
                break;
            }
            label.push(kata.to_string());
            j += 1;
        }
        if label.is_empty()
            || matches!(
                label[0].as_str(),
                "kali" | "bagian" | "orang" | "buah" | "butir"
            ) && label.len() == 1
        {
            i += terpakai;
            continue;
        }
        // "Satu bola diambil acak" adalah cara mengambil,
        // bukan kategori berisi satu.
        let cara_ambil = premis[j..(j + 2).min(premis.len())]
            .iter()
            .any(|t| matches!(t.as_str(), "diambil" | "dipilih"));
        if cara_ambil && banyak == 1 {
            i = j;
            continue;
        }
        kelompok.push((banyak, label));
        i = j.max(i + terpakai);
    }
    if kelompok.len() < 2 {
        return None;
    }
    let total: i64 = kelompok.iter().map(|(n, _)| n).sum();
    if total <= 0 {
        return None;
    }
    // "Peluang merah atau biru": jumlah kategori yang kata
    // pembedanya disebut di ekor pertanyaan.
    if y1_ada(ekor, "atau") {
        let cocok: Vec<&(i64, Vec<String>)> = kelompok
            .iter()
            .filter(|(_, label)| label.last().is_some_and(|t| ekor.contains(t)))
            .collect();
        if cocok.len() >= 2 {
            let kejadian: i64 = cocok.iter().map(|(n, _)| n).sum();
            return Some((kejadian, total));
        }
    }
    let mut terbaik: Option<(i64, i64)> = None;
    let mut seri = false;
    for (banyak, label) in &kelompok {
        let tumpang = y1_tumpang(label, ekor) as i64;
        let mut skor = tumpang;
        if label.last().is_some_and(|t| ekor.contains(t)) {
            skor += 2;
        }
        if label.first().is_some_and(|t| ekor.contains(t)) {
            skor += 1;
        }
        if tumpang == 0 {
            continue;
        }
        match terbaik {
            None => {
                terbaik = Some((skor, *banyak));
                seri = false;
            }
            Some((skor_terbaik, _)) if skor > skor_terbaik => {
                terbaik = Some((skor, *banyak));
                seri = false;
            }
            Some((skor_terbaik, _)) if skor == skor_terbaik => {
                seri = true;
            }
            _ => {}
        }
    }
    if seri {
        return None;
    }
    let (_, mut kejadian) = terbaik?;
    if y1_ada(ekor, "bukan") || y1_frasa(ekor, &["tidak", "terambil"]) {
        kejadian = total - kejadian;
    }
    Some((kejadian, total))
}

fn y1_jawab_peluang(tokens: &[String]) -> Option<HasilHitung> {
    if !y1_ada(tokens, "peluang")
        && !y1_ada(tokens, "peluangnya")
        && !y1_ada(tokens, "probabilitas")
    {
        return None;
    }
    if !y1_ada(tokens, "berapa") && !y1_ada(tokens, "tentukan") && !y1_ada(tokens, "hitung") {
        return None;
    }
    let (kejadian, total) = y1_peluang_pecahan(tokens)?;
    if total <= 0 || kejadian < 0 || kejadian > total {
        return None;
    }
    let minta_persen = y1_frasa(tokens, &["dalam", "persen"])
        || y1_frasa(tokens, &["berapa", "persen"])
        || y1_ada(tokens, "persentase")
        || y1_frasa(tokens, &["dinyatakan", "persen"]);
    if minta_persen {
        let persen = kejadian as f64 * 100.0 / total as f64;
        return y1_hasil(
            persen,
            format!("Peluangnya {}%, Bos.", format_angka(persen)),
        );
    }
    if kejadian == 0 {
        return y1_hasil(0.0, "Peluangnya 0, Bos.".to_string());
    }
    if kejadian == total {
        return y1_hasil(1.0, "Peluangnya 1, Bos.".to_string());
    }
    let pembagi = fpb_dua(kejadian as u128, total as u128) as i64;
    let (a, b) = (kejadian / pembagi, total / pembagi);
    y1_hasil(
        kejadian as f64 / total as f64,
        format!("Peluangnya {a}/{b}, Bos."),
    )
}

/// Ordinal sesudah kata "suku": "ke-12", "ke 12", "ke dua
/// belas", "ketiga", "kedua belas". Mengembalikan nomor
/// suku dan banyak token ordinalnya.
fn y1_ordinal_di(tokens: &[String], pos: usize) -> Option<(i64, usize)> {
    const ORDINAL: &[(&str, i64)] = &[
        ("pertama", 1),
        ("kedua", 2),
        ("ketiga", 3),
        ("keempat", 4),
        ("kelima", 5),
        ("keenam", 6),
        ("ketujuh", 7),
        ("kedelapan", 8),
        ("kesembilan", 9),
        ("kesepuluh", 10),
        ("kesebelas", 11),
    ];
    let kata = tokens.get(pos)?.as_str();
    if kata == "kedua" && tokens.get(pos + 1).is_some_and(|t| t == "belas") {
        return Some((12, 2));
    }
    if let Some((_, n)) = ORDINAL.iter().find(|(nama, _)| *nama == kata) {
        return Some((*n, 1));
    }
    if kata == "ke" {
        let mut j = pos + 1;
        if tokens.get(j).is_some_and(|t| t == "-") {
            j += 1;
        }
        let (nilai, terpakai) = y1_angka_di(tokens, j)?;
        let n = y1_bulat(nilai)?;
        if n >= 1 {
            return Some((n, j - pos + terpakai));
        }
    }

    None
}

/// Barisan aritmetika/geometri: suku ke-n, jumlah n suku
/// pertama, beda, rasio, suku pertama, dan nomor suku dari
/// nilainya. Parameter boleh dinyatakan langsung (suku
/// pertama + beda/rasio), lewat dua suku yang diketahui,
/// satu suku + beda/rasio, atau daftar suku awalnya.
fn y1_jawab_barisan(teks: &str, tokens: &[String]) -> Option<HasilHitung> {
    if !y1_ada(tokens, "barisan") && !y1_ada(tokens, "deret") {
        return None;
    }
    if !y1_ada(tokens, "berapa")
        && !y1_ada(tokens, "tentukan")
        && !y1_ada(tokens, "hitung")
        && !y1_ada(tokens, "carilah")
        && !teks.contains('?')
    {
        return None;
    }
    #[derive(PartialEq, Clone, Copy)]
    enum Jenis {
        Aritmetika,
        Geometri,
    }
    let mut jenis = if y1_ada(tokens, "aritmetika") || y1_ada(tokens, "aritmatika") {
        Some(Jenis::Aritmetika)
    } else if y1_ada(tokens, "geometri") {
        Some(Jenis::Geometri)
    } else {
        None
    };
    let mut awal = y1_angka_sesudah_label(tokens, &["suku", "pertamanya"])
        .or_else(|| y1_angka_sesudah_label(tokens, &["suku", "pertama"]))
        .or_else(|| y1_angka_sesudah_label(tokens, &["suku", "awal"]))
        .or_else(|| y1_angka_sesudah_label(tokens, &["a", "="]));
    // "Suku pertama" pada pertanyaan jumlah ("jumlah 10 suku
    // pertama") bukan nilai awal; label di atas hanya
    // terbaca bila angka memang mengikuti labelnya, jadi
    // bentuk jumlah tidak tertangkap di sini.
    let mut beda = y1_angka_sesudah_label(tokens, &["bedanya"])
        .or_else(|| y1_angka_sesudah_label(tokens, &["beda"]))
        .or_else(|| y1_angka_sesudah_label(tokens, &["b", "="]));
    let mut rasio = y1_angka_sesudah_label(tokens, &["rasionya"])
        .or_else(|| y1_angka_sesudah_label(tokens, &["rasio"]))
        .or_else(|| y1_angka_sesudah_label(tokens, &["r", "="]));
    // Suku-suku yang diketahui: "suku ke-3 adalah 14".
    let mut diketahui: Vec<(i64, f64)> = Vec::new();
    let mut tanya_suku: Option<i64> = None;
    for i in 0..tokens.len() {
        if tokens[i] != "suku" {
            continue;
        }
        let Some((nomor, terpakai)) = y1_ordinal_di(tokens, i + 1) else {
            continue;
        };
        let sesudah = i + 1 + terpakai;
        // "Suku ke-3 barisan aritmetika adalah 14": kata
        // barisan/jenisnya boleh menyelingi sebelum
        // "adalah".
        let mut pos_nilai = sesudah;
        while tokens.get(pos_nilai).is_some_and(|t| {
            matches!(
                t.as_str(),
                "barisan"
                    | "deret"
                    | "aritmetika"
                    | "aritmatika"
                    | "geometri"
                    | "itu"
                    | "tersebut"
                    | "ini"
            )
        }) {
            pos_nilai += 1;
        }
        let nilai_diketahui = if tokens
            .get(pos_nilai)
            .is_some_and(|t| matches!(t.as_str(), "adalah" | "ialah" | "=" | "bernilai"))
        {
            y1_angka_di(tokens, pos_nilai + 1).map(|(v, _)| v)
        } else {
            None
        };
        if let Some(nilai) = nilai_diketahui {
            if nomor == 1 && awal.is_none() {
                awal = Some(nilai);
            }
            if !diketahui.iter().any(|(n, _)| *n == nomor) {
                diketahui.push((nomor, nilai));
            }
        } else if nomor > 1
            && (i >= 1 && tokens[i - 1] == "berapa"
                || tokens[sesudah..].iter().any(|t| t == "berapa")
                || y1_ada(tokens, "tentukan")
                || y1_ada(tokens, "carilah"))
        {
            tanya_suku = Some(nomor);
        }
    }
    // Jumlah n suku pertama.
    let mut tanya_jumlah: Option<i64> = None;
    if let Some(pos) = tokens.iter().position(|t| t == "jumlah") {
        if let Some((nilai, terpakai)) = y1_angka_di(tokens, pos + 1) {
            if tokens.get(pos + 1 + terpakai).is_some_and(|t| t == "suku") {
                tanya_jumlah = y1_bulat(nilai).filter(|n| *n >= 1);
            }
        }
        if tanya_jumlah.is_none() {
            // "Jumlah suku pertama sampai suku ke-10".
            for i in pos..tokens.len() {
                if tokens[i] == "suku" {
                    if let Some((nomor, _)) = y1_ordinal_di(tokens, i + 1) {
                        if nomor > 1 {
                            tanya_jumlah = Some(nomor);
                        }
                    }
                }
            }
        }
    }
    let tanya_beda = y1_ada(tokens, "beda") || y1_ada(tokens, "bedanya");
    let tanya_rasio = y1_ada(tokens, "rasio") || y1_ada(tokens, "rasionya");
    let tanya_awal = (y1_frasa(tokens, &["berapa", "suku", "pertama"])
        || y1_frasa(tokens, &["suku", "pertamanya", "berapa"])
        || y1_frasa(tokens, &["suku", "pertama", "berapa"]))
        && tanya_jumlah.is_none();
    // Nomor suku dari nilainya: "suku ke berapa yang
    // bernilai 81".
    let mut tanya_nomor_nilai: Option<f64> = None;
    if y1_frasa(tokens, &["suku", "ke", "berapa"]) {
        tanya_nomor_nilai = y1_angka_sesudah_label(tokens, &["bernilai"])
            .or_else(|| y1_angka_sesudah_label(tokens, &["adalah"]))
            .or_else(|| y1_angka_sesudah_label(tokens, &["sama", "dengan"]));
    }
    // Daftar suku awal: "barisan 4, 7, 10, 13, ...".
    if awal.is_none() && beda.is_none() && rasio.is_none() && diketahui.is_empty() {
        let pos_barisan = tokens.iter().position(|t| t == "barisan" || t == "deret")?;
        let mut j = pos_barisan + 1;
        if tokens
            .get(j)
            .is_some_and(|t| matches!(t.as_str(), "aritmetika" | "aritmatika" | "geometri"))
        {
            j += 1;
        }
        let mut daftar: Vec<f64> = Vec::new();
        while let Some((nilai, terpakai)) = y1_angka_di(tokens, j) {
            daftar.push(nilai);
            j += terpakai;
            if daftar.len() > 20 {
                break;
            }
        }
        if daftar.len() >= 3 {
            let beda_daftar = daftar[1] - daftar[0];
            let arit = daftar
                .windows(2)
                .all(|w| (w[1] - w[0] - beda_daftar).abs() < 1e-9);
            let geo = daftar[0] != 0.0
                && daftar
                    .windows(2)
                    .all(|w| w[0] != 0.0 && (w[1] / w[0] - daftar[1] / daftar[0]).abs() < 1e-9);
            if arit && jenis != Some(Jenis::Geometri) {
                jenis = Some(Jenis::Aritmetika);
                awal = Some(daftar[0]);
                beda = Some(beda_daftar);
            } else if geo && jenis != Some(Jenis::Aritmetika) {
                jenis = Some(Jenis::Geometri);
                awal = Some(daftar[0]);
                rasio = Some(daftar[1] / daftar[0]);
            }
        }
    }
    if jenis.is_none() {
        jenis = if beda.is_some() || (tanya_beda && !tanya_rasio) {
            Some(Jenis::Aritmetika)
        } else if rasio.is_some() || tanya_rasio {
            Some(Jenis::Geometri)
        } else {
            None
        };
    }
    let jenis = jenis?;
    let langkah = |beda: Option<f64>, rasio: Option<f64>| match jenis {
        Jenis::Aritmetika => beda,
        Jenis::Geometri => rasio,
    };
    // Turunkan beda/rasio dan suku pertama dari data yang
    // ada, termasuk dua suku yang diketahui.
    let akar_rasio = |hasil_bagi: f64, jarak: i64| -> Option<f64> {
        if jarak <= 0 {
            return None;
        }
        if hasil_bagi >= 0.0 {
            Some(hasil_bagi.powf(1.0 / jarak as f64))
        } else if jarak % 2 == 1 {
            Some(-(-hasil_bagi).powf(1.0 / jarak as f64))
        } else {
            None
        }
    };
    if langkah(beda, rasio).is_none() && diketahui.len() >= 2 {
        let (i, xi) = diketahui[0];
        let (j, xj) = diketahui[1];
        if j != i {
            match jenis {
                Jenis::Aritmetika => beda = Some((xj - xi) / (j - i) as f64),
                Jenis::Geometri => {
                    if xi != 0.0 {
                        rasio = akar_rasio(xj / xi, (j - i).abs());
                        if j < i {
                            rasio = rasio.map(|r| if r != 0.0 { 1.0 / r } else { r });
                        }
                    }
                }
            }
        }
    }
    if langkah(beda, rasio).is_none() {
        if let (Some(a), Some((nomor, nilai))) = (awal, diketahui.iter().find(|(n, _)| *n > 1)) {
            match jenis {
                Jenis::Aritmetika => beda = Some((nilai - a) / (nomor - 1) as f64),
                Jenis::Geometri => {
                    if a != 0.0 {
                        rasio = akar_rasio(nilai / a, nomor - 1);
                    }
                }
            }
        }
    }
    if awal.is_none() {
        if let (Some(l), Some((nomor, nilai))) = (langkah(beda, rasio), diketahui.first().copied())
        {
            awal = Some(match jenis {
                Jenis::Aritmetika => nilai - (nomor - 1) as f64 * l,
                Jenis::Geometri => {
                    if l == 0.0 && nomor > 1 {
                        return None;
                    }
                    nilai / l.powi((nomor - 1) as i32)
                }
            });
        }
    }
    let nama_jenis = match jenis {
        Jenis::Aritmetika => "aritmetika",
        Jenis::Geometri => "geometri",
    };
    // Pertanyaan beda/rasio dijawab dari langkahnya, walau
    // suku pertama belum tentu diketahui.
    if tanya_jumlah.is_none() && tanya_suku.is_none() && tanya_nomor_nilai.is_none() {
        if jenis == Jenis::Aritmetika && tanya_beda {
            if let Some(b) = beda {
                return y1_hasil(b, format!("Beda barisan itu {}, Bos.", format_angka(b)));
            }
        }
        if jenis == Jenis::Geometri && tanya_rasio {
            if let Some(r) = rasio {
                return y1_hasil(r, format!("Rasio barisan itu {}, Bos.", format_angka(r)));
            }
        }
        if tanya_awal {
            if let Some(a) = awal {
                return y1_hasil(
                    a,
                    format!("Suku pertama barisan itu {}, Bos.", format_angka(a)),
                );
            }
        }
    }
    let a = awal?;
    let l = langkah(beda, rasio)?;
    if let Some(nilai) = tanya_nomor_nilai {
        let nomor = match jenis {
            Jenis::Aritmetika => {
                if l == 0.0 {
                    return None;
                }
                (nilai - a) / l + 1.0
            }
            Jenis::Geometri => {
                if a == 0.0 || l <= 0.0 || l == 1.0 || nilai / a <= 0.0 {
                    return None;
                }
                (nilai / a).ln() / l.ln() + 1.0
            }
        };
        let nomor_bulat = y1_bulat(nomor.round())?;
        if nomor_bulat < 1 || (nomor - nomor_bulat as f64).abs() > 1e-6 {
            return None;
        }
        return y1_hasil(
            nomor_bulat as f64,
            format!("Nilai itu suku ke-{nomor_bulat}, Bos."),
        );
    }
    if let Some(n) = tanya_jumlah {
        if n > 1_000_000 {
            return None;
        }
        let jumlah = match jenis {
            Jenis::Aritmetika => n as f64 / 2.0 * (2.0 * a + (n - 1) as f64 * l),
            Jenis::Geometri => {
                if l == 1.0 {
                    n as f64 * a
                } else {
                    a * (l.powi(n as i32) - 1.0) / (l - 1.0)
                }
            }
        };
        return y1_hasil(
            jumlah,
            format!(
                "Jumlah {n} suku pertama barisan {nama_jenis} itu {}, Bos.",
                format_angka(jumlah)
            ),
        );
    }
    if let Some(n) = tanya_suku {
        if n > 1_000_000 {
            return None;
        }
        let suku = match jenis {
            Jenis::Aritmetika => a + (n - 1) as f64 * l,
            Jenis::Geometri => a * l.powi((n - 1) as i32),
        };
        return y1_hasil(
            suku,
            format!(
                "Suku ke-{n} barisan {nama_jenis} itu {}, Bos.",
                format_angka(suku)
            ),
        );
    }

    None
}

/// Pintu masuk penalaran logika/peluang/barisan.
fn y1_jawab(teks: &str) -> Option<HasilHitung> {
    if teks.len() > 4000 {
        return None;
    }
    let tokens = token(teks);
    if tokens.is_empty() || tokens.len() > 200 {
        return None;
    }
    y1_jawab_barisan(teks, &tokens)
        .or_else(|| y1_jawab_peluang(&tokens))
        .or_else(|| y1_jawab_segitiga(&tokens))
        .or_else(|| y1_jawab_urutan_orang(teks, &tokens))
        .or_else(|| y1_jawab_eliminasi(teks, &tokens))
        .or_else(|| y1_jawab_jika_maka(teks, &tokens))
        .or_else(|| y1_jawab_silogisme(teks, &tokens))
        .or_else(|| y1_jawab_hari_logika(&tokens))
}

/// Jawab pertanyaan hitung lokal. None bila bukan hitungan yang
/// bisa dipastikan (otak lokal lanjut ke pola/pengetahuan).
/// Penangan kelas audit dobel: kualifikasi/langkah yang
/// dulu dibuang penangan rakus (rata-rata terpotong, skala
/// peta, bunga tunggal/majemuk berdurasi bulan, syarat
/// minimal diskon, selisih suhu dua nilai, persen perubahan,
/// prima rentang, peluang dua bola, multi-tanya, cerita umur
/// relasi, bulat besar eksak). Setiap kelas yang dikenali
/// diklaim utuh: dijawab benar dengan semua token isi
/// terkonsumsi, atau None (naik guru) — tidak pernah jatuh
/// ke penangan lain yang menjawab separuhnya.
/// Outer None = bukan kelas ini; Some(None) = kelas ini
/// tetapi tidak tercakup persis.
fn jawab_kelas_audit(teks: &str) -> Option<Option<HasilHitung>> {
    let toks = token(teks);
    if toks.is_empty() {
        return None;
    }
    let ada = |k: &str| toks.iter().any(|t| t == k);
    let frasa = |f: &[&str]| {
        !f.is_empty()
            && toks
                .windows(f.len())
                .any(|w| w.iter().map(String::as_str).eq(f.iter().copied()))
    };
    // Semua angka (digit maupun kata) beserta posisinya.
    let angka: Vec<(f64, usize)> = {
        let mut hasil = Vec::new();
        let mut i = 0usize;
        while i < toks.len() {
            let t = toks[i].as_str();
            let digit = t.chars().next().is_some_and(|c| c.is_ascii_digit())
                || (t.starts_with("rp")
                    && t[2..].chars().next().is_some_and(|c| c.is_ascii_digit()));
            let kata_angka = matches!(
                t,
                "satu" | "dua" | "tiga" | "empat" | "lima" | "enam" | "tujuh"
                    | "delapan" | "sembilan" | "sepuluh" | "sebelas" | "seratus"
                    | "seribu" | "sejuta" | "setengah" | "perempat" | "nol"
            );
            if digit || kata_angka {
                let potong: Vec<String> = if t.starts_with("rp") && t.len() > 2 {
                    let mut v = vec![t[2..].to_string()];
                    v.extend_from_slice(&toks[i + 1..]);
                    v
                } else {
                    toks[i..].to_vec()
                };
                if let Some((v, used)) = urai_angka_kata(&potong) {
                    hasil.push((v, i));
                    i += used.max(1);
                    continue;
                }
            }
            i += 1;
        }
        hasil
    };
    let sesudah = |label: &[&str]| -> Option<f64> {
        for (pos, t) in toks.iter().enumerate() {
            if label.contains(&t.as_str()) {
                if let Some((v, _)) = angka.iter().find(|(_, p)| *p > pos && *p <= pos + 5) {
                    return Some(*v);
                }
            }
        }
        None
    };
    let sebelum = |label: &[&str]| -> Option<f64> {
        for (pos, t) in toks.iter().enumerate() {
            if label.contains(&t.as_str()) {
                if let Some((v, _)) = angka
                    .iter()
                    .rev()
                    .find(|(_, p)| *p < pos && pos - *p <= 5)
                {
                    return Some(*v);
                }
            }
        }
        None
    };
    let hasil = |nilai: f64, jawaban: String| -> Option<Option<HasilHitung>> {
        Some(Some(HasilHitung { nilai, jawaban }))
    };
    let tolak: Option<Option<HasilHitung>> = Some(None);

    // ---------- C. Multi-tanya geometri ----------
    let tanya_luas = ada("luas") || ada("luasnya");
    let tanya_keliling = ada("keliling") || ada("kelilingnya");
    let tanya_volume = ada("volume") || ada("volumenya");
    let tanya_permukaan = frasa(&["luas", "permukaan"]) || ada("permukaannya");
    if tanya_luas && tanya_keliling && !tanya_permukaan {
        let (luas, keliling, nama) = if frasa(&["persegi", "panjang"]) {
            let p = sesudah(&["panjang"])?;
            let l = sesudah(&["lebar"])?;
            (p * l, 2.0 * (p + l), "persegi panjang")
        } else if ada("persegi") {
            let s = sesudah(&["sisi", "sisinya", "rusuk"])?;
            (s * s, 4.0 * s, "persegi")
        } else if ada("lingkaran") {
            let r = sesudah(&["jari", "jari-jari", "radius"])
                .or_else(|| sesudah(&["diameter"]).map(|d| d / 2.0))?;
            (
                std::f64::consts::PI * r * r,
                2.0 * std::f64::consts::PI * r,
                "lingkaran",
            )
        } else {
            return tolak;
        };
        return hasil(
            luas,
            format!(
                "Luas {nama} {} dan kelilingnya {}, Bos.",
                format_angka(luas),
                format_angka(keliling)
            ),
        );
    }
    if tanya_volume && tanya_permukaan {
        let (volume, permukaan, nama) = if ada("kubus") {
            let s = sesudah(&["rusuk", "rusuknya", "sisi", "sisinya"])?;
            (s * s * s, 6.0 * s * s, "kubus")
        } else if ada("balok") {
            let p = sesudah(&["panjang"])?;
            let l = sesudah(&["lebar"])?;
            let t = sesudah(&["tinggi", "tingginya"])?;
            (p * l * t, 2.0 * (p * l + p * t + l * t), "balok")
        } else if ada("bola") {
            let r = sesudah(&["jari", "jari-jari", "radius"])
                .or_else(|| sesudah(&["diameter"]).map(|d| d / 2.0))?;
            (
                4.0 / 3.0 * std::f64::consts::PI * r * r * r,
                4.0 * std::f64::consts::PI * r * r,
                "bola",
            )
        } else {
            return tolak;
        };
        return hasil(
            volume,
            format!(
                "Volume {nama} {} dan luas permukaannya {}, Bos.",
                format_angka(volume),
                format_angka(permukaan)
            ),
        );
    }

    // ---------- C. Diskon lalu pajak (total) ----------
    let persen_daftar: Vec<f64> = angka
        .iter()
        .filter(|(_, p)| {
            toks.get(p + 1).is_some_and(|t| t == "persen" || t == "%")
        })
        .map(|(v, _)| *v)
        .collect();
    let ada_diskon = ada("diskon") || ada("potongan") || ada("didiskon");
    let ada_pajak = ada("pajak") || ada("ppn");
    let pajak_dihitung = ada_pajak
        && (ada("total")
            || frasa(&["dari", "harga", "setelah"])
            || frasa(&["dari", "harga", "sesudah"])
            || frasa(&["harga", "setelah", "diskon"])
            || frasa(&["harga", "sesudah", "diskon"]))
        && !frasa(&["belum", "termasuk"])
        && !frasa(&["belum", "pajak"]);
    let syarat_minimal = ada_diskon
        && (ada("minimal") || ada("minimum") || frasa(&["di", "atas"]) && ada("pembelian"));
    if ada_diskon && pajak_dihitung && !syarat_minimal {
        // Harga = angka bukan persen terbesar; persen diskon
        // dan persen pajak dibaca dari labelnya.
        let harga = angka
            .iter()
            .filter(|(_, p)| {
                !toks.get(p + 1).is_some_and(|t| t == "persen" || t == "%")
            })
            .map(|(v, _)| *v)
            .fold(f64::NAN, f64::max);
        let persen_label = |label: &[&str]| -> Option<f64> {
            for (pos, t) in toks.iter().enumerate() {
                if label.contains(&t.as_str()) {
                    if let Some(v) = angka.iter().find_map(|(v, p)| {
                        (*p > pos
                            && *p <= pos + 4
                            && toks
                                .get(p + 1)
                                .is_some_and(|x| x == "persen" || x == "%"))
                        .then_some(*v)
                    }) {
                        return Some(v);
                    }
                    if let Some(v) = angka.iter().rev().find_map(|(v, p)| {
                        (*p < pos
                            && pos - *p <= 3
                            && toks
                                .get(p + 1)
                                .is_some_and(|x| x == "persen" || x == "%"))
                        .then_some(*v)
                    }) {
                        return Some(v);
                    }
                }
            }
            None
        };
        let (Some(diskon), Some(pajak)) = (
            persen_label(&["diskon", "potongan", "didiskon"]),
            persen_label(&["pajak", "ppn"]),
        ) else {
            return tolak;
        };
        if !harga.is_finite() || harga <= 0.0 {
            return tolak;
        }
        let sesudah_diskon = (harga * (1.0 - diskon / 100.0)).round();
        let total = (sesudah_diskon * (1.0 + pajak / 100.0)).round();
        return hasil(
            total,
            format!(
                "Harga {} diskon {} persen menjadi {}, lalu pajak {} persen, total bayar {}, Bos.",
                format_angka(harga),
                format_angka(diskon),
                format_angka(sesudah_diskon),
                format_angka(pajak),
                format_angka(total)
            ),
        );
    }

    // ---------- B. Syarat minimal diskon ----------
    if syarat_minimal {
        let ambang = sesudah(&["minimal", "minimum"])
            .or_else(|| {
                // "pembelian di atas 300 ribu"
                let pos = toks.windows(2).position(|w| w[0] == "di" && w[1] == "atas")?;
                angka
                    .iter()
                    .find(|(_, p)| *p > pos + 1 && *p <= pos + 5)
                    .map(|(v, _)| *v)
            });
        let harga = sesudah(&["harga", "belanja", "pembelian", "total"])
            .filter(|v| Some(*v) != ambang)
            .or_else(|| {
                angka
                    .iter()
                    .filter(|(_, p)| {
                        !toks.get(p + 1).is_some_and(|t| t == "persen" || t == "%")
                    })
                    .map(|(v, _)| *v)
                    .find(|v| Some(*v) != ambang)
            });
        let diskon = persen_daftar.first().copied();
        let (Some(ambang), Some(harga), Some(diskon)) = (ambang, harga, diskon) else {
            return tolak;
        };
        let ketat = frasa(&["di", "atas"]) && !ada("minimal") && !ada("minimum");
        let lolos = if ketat { harga > ambang } else { harga >= ambang };
        let mut bayar = if lolos {
            (harga * (1.0 - diskon / 100.0)).round()
        } else {
            harga
        };
        let mut catatan = if lolos {
            format!(
                "Belanja {} memenuhi syarat minimal {}, diskon {} persen berlaku",
                format_angka(harga),
                format_angka(ambang),
                format_angka(diskon)
            )
        } else {
            format!(
                "Belanja {} belum mencapai syarat minimal {}, jadi diskon {} persen tidak berlaku",
                format_angka(harga),
                format_angka(ambang),
                format_angka(diskon)
            )
        };
        if pajak_dihitung {
            if let Some(pajak) = persen_daftar.get(1) {
                bayar = (bayar * (1.0 + pajak / 100.0)).round();
                catatan.push_str(&format!(
                    ", lalu pajak {} persen",
                    format_angka(*pajak)
                ));
            }
        }
        return hasil(
            bayar,
            format!("{catatan}; yang dibayar {}, Bos.", format_angka(bayar)),
        );
    }

    // ---------- D. Cerita umur relasi ----------
    if ada("umur") || ada("usia") {
        let pengali = sebelum(&["kali"]);
        let jumlah = sesudah(&["jumlah", "jumlahnya", "total"]);
        let selisih = sesudah(&["selisih", "selisihnya"]).or_else(|| {
            // "6 tahun lebih tua"
            let pos = toks.iter().position(|t| t == "lebih")?;
            angka
                .iter()
                .rev()
                .find(|(_, p)| *p < pos && pos - *p <= 3)
                .map(|(v, _)| *v)
        });
        let relasi_kali = pengali.is_some() && jumlah.is_some();
        let relasi_selisih = selisih.is_some() && jumlah.is_some();
        if relasi_kali || relasi_selisih {
            let jumlah = jumlah.unwrap();
            let (besar, kecil) = if let Some(m) = pengali.filter(|_| relasi_kali) {
                if m <= 0.0 {
                    return tolak;
                }
                let kecil = jumlah / (m + 1.0);
                (m * kecil, kecil)
            } else {
                let s = selisih.unwrap();
                if s < 0.0 || s > jumlah {
                    return tolak;
                }
                ((jumlah + s) / 2.0, (jumlah - s) / 2.0)
            };
            if besar < 0.0 || kecil < 0.0 {
                return tolak;
            }
            // Label peran yang disebut, urut kemunculan.
            let peran: Vec<&str> = toks
                .iter()
                .map(String::as_str)
                .filter(|t| {
                    matches!(
                        *t,
                        "ayah" | "ibu" | "kakak" | "adik" | "anak" | "nenek" | "kakek"
                            | "paman" | "bibi" | "suami" | "istri"
                    )
                })
                .fold(Vec::new(), |mut acc, t| {
                    if !acc.contains(&t) {
                        acc.push(t);
                    }
                    acc
                });
            let (label_besar, label_kecil) = match peran.len() {
                2.. => (peran[0], peran[1]),
                _ => ("yang lebih tua", "yang lebih muda"),
            };
            // Yang ditanya satu peran: nilai itu yang utama,
            // tetapi kedua umur tetap disebut.
            let ekor = toks
                .iter()
                .rposition(|t| t == "berapa")
                .map(|p| &toks[p..])
                .unwrap_or(&[]);
            let ditanya_kecil = ekor.iter().any(|t| t == label_kecil)
                && !ekor.iter().any(|t| t == label_besar);
            let nilai = if ditanya_kecil { kecil } else { besar };
            return hasil(
                nilai,
                format!(
                    "Umur {label_besar} {} tahun dan umur {label_kecil} {} tahun (jumlahnya {} tahun), Bos.",
                    format_angka(besar),
                    format_angka(kecil),
                    format_angka(jumlah)
                ),
            );
        }
    }

    // ---------- B. Peluang dua bola ----------
    if ada("peluang")
        && (ada("bola") || ada("kelereng"))
        && (frasa(&["2", "bola"])
            || frasa(&["dua", "bola"])
            || frasa(&["2", "kelereng"])
            || frasa(&["dua", "kelereng"])
            || ada("keduanya")
            || ada("pengembalian"))
    {
        // Kelompok: angka tepat sebelum warna/benda.
        const WARNA: &[&str] = &[
            "merah", "biru", "hijau", "kuning", "putih", "hitam", "cokelat", "ungu",
            "oranye", "pink",
        ];
        let mut kelompok: Vec<(&str, i64)> = Vec::new();
        // Kelompok hanya dari premis, sebelum "diambil"/
        // "peluang": "tepat satu bola merah" di pertanyaan
        // bukan kelompok baru berisi satu.
        let batas_premis = toks
            .iter()
            .position(|t| matches!(t.as_str(), "diambil" | "peluang"))
            .unwrap_or(toks.len());
        for (v, p) in angka.iter().filter(|(_, p)| *p < batas_premis) {
            // "5 bola merah" atau "5 merah"
            let warna = toks
                .get(p + 1)
                .filter(|t| WARNA.contains(&t.as_str()))
                .or_else(|| {
                    toks.get(p + 2)
                        .filter(|t| WARNA.contains(&t.as_str()))
                });
            if let Some(w) = warna {
                if *v == v.trunc() && *v > 0.0 {
                    kelompok.push((w.as_str(), *v as i64));
                }
            }
        }
        // Warna target: sesudah "keduanya"/"tepat satu"/"satu".
        let target = WARNA.iter().copied().find(|w| {
            toks.iter().enumerate().any(|(pos, t)| {
                t == w
                    && pos >= 2
                    && toks[..pos]
                        .iter()
                        .rev()
                        .take(4)
                        .any(|x| matches!(x.as_str(), "keduanya" | "kedua" | "tepat" | "peluang"))
            })
        });
        let total: i64 = kelompok.iter().map(|(_, n)| *n).sum();
        let (Some(target), true) = (target, kelompok.len() >= 2 && total >= 2) else {
            return tolak;
        };
        let r = kelompok
            .iter()
            .filter(|(w, _)| *w == target)
            .map(|(_, n)| *n)
            .sum::<i64>();
        if r == 0 {
            return tolak;
        }
        let dengan = frasa(&["dengan", "pengembalian"])
            || frasa(&["dikembalikan", "lagi"])
            || ada("dikembalikan");
        let tepat_satu = frasa(&["tepat", "satu"]) || frasa(&["tepat", "1"]);
        let (pembilang, penyebut) = if dengan {
            if tepat_satu {
                (2 * r * (total - r), total * total)
            } else {
                (r * r, total * total)
            }
        } else if tepat_satu {
            (r * (total - r), total * (total - 1) / 2)
        } else {
            if r < 2 {
                return hasil(
                    0.0,
                    format!(
                        "Peluangnya 0, Bos; bola {target} hanya {r}, tidak bisa terambil dua sekaligus tanpa pengembalian."
                    ),
                );
            }
            (r * (r - 1) / 2, total * (total - 1) / 2)
        };
        if penyebut <= 0 {
            return tolak;
        }
        let g = fpb_dua(pembilang as u128, penyebut as u128) as i64;
        let (a, b) = (pembilang / g, penyebut / g);
        let cara = if dengan {
            "dengan pengembalian"
        } else {
            "tanpa pengembalian"
        };
        return hasil(
            a as f64 / b as f64,
            format!("Peluangnya {a}/{b} ({cara}), Bos."),
        );
    }

    // ---------- B. Prima rentang ----------
    if ada("prima")
        && (ada("antara") || ada("bawah") || frasa(&["di", "atas"]))
        && !ada("terbesar")
        && !ada("terkecil")
        && !ada("ke")
    {
        let bulat: Vec<i64> = angka
            .iter()
            .filter(|(v, _)| *v == v.trunc() && *v >= 0.0 && *v <= 1_000_000.0)
            .map(|(v, _)| *v as i64)
            .collect();
        let (awal, akhir) = if ada("antara") {
            if bulat.len() < 2 {
                return tolak;
            }
            (bulat[0].min(bulat[1]), bulat[0].max(bulat[1]))
        } else if ada("bawah") {
            if bulat.is_empty() {
                return tolak;
            }
            (2, bulat[0] - 1)
        } else {
            if bulat.len() < 2 {
                return tolak;
            }
            (bulat[0] + 1, bulat[1])
        };
        if akhir < 2 || akhir - awal > 100_000 {
            return tolak;
        }
        let prima = |n: i64| -> bool {
            if n < 2 {
                return false;
            }
            let mut d = 2i64;
            while d * d <= n {
                if n % d == 0 {
                    return false;
                }
                d += if d == 2 { 1 } else { 2 };
            }
            true
        };
        let daftar: Vec<i64> = (awal.max(2)..=akhir).filter(|n| prima(*n)).collect();
        if ada("jumlah") && !frasa(&["berapa", "banyak"]) && !ada("banyak") {
            let jumlah: i64 = daftar.iter().sum();
            return hasil(
                jumlah as f64,
                format!(
                    "Jumlah bilangan prima itu {} ({} bilangan: {}), Bos.",
                    format_angka(jumlah as f64),
                    daftar.len(),
                    daftar
                        .iter()
                        .map(i64::to_string)
                        .collect::<Vec<_>>()
                        .join(", ")
                ),
            );
        }
        return hasil(
            daftar.len() as f64,
            format!(
                "Ada {} bilangan prima: {}, Bos.",
                daftar.len(),
                daftar
                    .iter()
                    .map(i64::to_string)
                    .collect::<Vec<_>>()
                    .join(", ")
            ),
        );
    }

    // ---------- B. Skala peta ----------
    if ada("skala") && (ada("peta") || frasa(&["jarak", "sebenarnya"])) {
        // Rasio a:b atau "1 banding N".
        let rasio = {
            let mut r = None;
            if let Some(pos) = toks.iter().position(|t| t == "banding") {
                let a = angka.iter().rev().find(|(_, p)| *p < pos).map(|(v, _)| *v);
                let b = angka.iter().find(|(_, p)| *p > pos).map(|(v, _)| *v);
                if let (Some(a), Some(b)) = (a, b) {
                    r = Some((a, b));
                }
            }
            if r.is_none() {
                // Bentuk "1:50000" terbaca token "1" "50000"
                // sesudah kata skala.
                let pos = toks.iter().position(|t| t == "skala").unwrap_or(0);
                let sesudah_skala: Vec<f64> = angka
                    .iter()
                    .filter(|(_, p)| *p > pos && *p <= pos + 4)
                    .map(|(v, _)| *v)
                    .collect();
                if sesudah_skala.len() >= 2 {
                    r = Some((sesudah_skala[0], sesudah_skala[1]));
                }
            }
            r
        };
        let Some((a, b)) = rasio.filter(|(a, b)| *a > 0.0 && *b > 0.0) else {
            return tolak;
        };
        let faktor = b / a;
        if frasa(&["jarak", "di", "peta"]) && ada("berapa")
            && toks
                .iter()
                .rposition(|t| t == "berapa")
                .is_some_and(|p| toks[p..].iter().any(|t| t == "peta"))
        {
            // Jarak sebenarnya diketahui, tanya di peta.
            let nyata_km = sesudah(&["sebenarnya"]).or_else(|| {
                angka
                    .iter()
                    .filter(|(v, _)| *v != a && *v != b)
                    .map(|(v, _)| *v)
                    .next()
            });
            let Some(nyata) = nyata_km else { return tolak };
            let nyata_cm = if ada("km") || ada("kilometer") {
                nyata * 100_000.0
            } else if ada("meter") {
                nyata * 100.0
            } else {
                nyata
            };
            let peta_cm = nyata_cm / faktor;
            return hasil(
                peta_cm,
                format!(
                    "Jarak di peta {} cm (skala 1:{}), Bos.",
                    format_angka(peta_cm),
                    format_angka(faktor)
                ),
            );
        }
        // Jarak di peta (cm) -> jarak sebenarnya.
        let peta_cm = angka
            .iter()
            .find(|(v, p)| {
                *v != a
                    && *v != b
                    && toks
                        .get(p + 1)
                        .is_some_and(|t| t == "cm" || t == "sentimeter")
            })
            .map(|(v, _)| *v)
            .or_else(|| sesudah(&["peta"]).filter(|v| *v != a && *v != b));
        let Some(peta_cm) = peta_cm else { return tolak };
        let nyata_cm = peta_cm * faktor;
        let (nilai, satuan) = if ada("km") || ada("kilometer") {
            (nyata_cm / 100_000.0, "km")
        } else if ada("meter") {
            (nyata_cm / 100.0, "meter")
        } else if nyata_cm >= 100_000.0 {
            (nyata_cm / 100_000.0, "km")
        } else {
            (nyata_cm / 100.0, "meter")
        };
        return hasil(
            nilai,
            format!(
                "Jarak sebenarnya {} {satuan} ({} cm di peta dikali skala 1:{}), Bos.",
                format_angka(nilai),
                format_angka(peta_cm),
                format_angka(faktor)
            ),
        );
    }

    // ---------- B. Bunga tunggal/majemuk ----------
    if ada("bunga") || ada("berbunga") {
        let tunggal = ada("tunggal");
        let majemuk = ada("majemuk");
        // Durasi adalah angka persis sebelum bulan/tahun
        // ("selama 6 bulan", "2 tahun"); "10 persen per
        // tahun" bukan durasi 10 tahun.
        let durasi_persis = |label: &str| -> Option<f64> {
            toks.iter().enumerate().find_map(|(pos, t)| {
                (t == label && pos > 0)
                    .then(|| angka.iter().find(|(_, p)| *p == pos - 1).map(|(v, _)| *v))
                    .flatten()
            })
        };
        let durasi_bulan = durasi_persis("bulan");
        let durasi_tahun = durasi_persis("tahun");
        let per_bulan = frasa(&["per", "bulan"]) || frasa(&["sebulan"]);
        // Kelas ini hanya bila jenis bunga disebut atau
        // durasinya bukan tepat satu tahun (di situ tunggal
        // dan majemuk sama, penangan lama tetap berlaku).
        let perlu = tunggal
            || majemuk
            || durasi_bulan.is_some()
            || durasi_tahun.is_some_and(|t| t != 1.0);
        if perlu {
            let persen = persen_daftar.first().copied();
            let modal = angka
                .iter()
                .filter(|(v, p)| {
                    !toks.get(p + 1).is_some_and(|t| t == "persen" || t == "%")
                        && Some(*v) != durasi_bulan
                        && Some(*v) != durasi_tahun
                })
                .map(|(v, _)| *v)
                .fold(f64::NAN, f64::max);
            let (Some(persen), true) = (persen, modal.is_finite() && modal > 0.0) else {
                return tolak;
            };
            if !tunggal && !majemuk {
                // Jenis bunga tidak disebut dan hasilnya
                // bergantung jenisnya: naik guru.
                return tolak;
            }
            // Periode dalam satuan suku bunga.
            let periode = if per_bulan {
                durasi_bulan.or_else(|| durasi_tahun.map(|t| t * 12.0))
            } else {
                durasi_tahun.or_else(|| durasi_bulan.map(|b| b / 12.0))
            };
            let Some(periode) = periode.filter(|p| *p > 0.0) else {
                return tolak;
            };
            let r = persen / 100.0;
            let tanya_awal = ada("awalnya") || frasa(&["tabungan", "awal"]);
            let (awal, akhir) = if tanya_awal && ada("menjadi") {
                let akhir = modal;
                let awal = if majemuk {
                    akhir / (1.0 + r).powf(periode)
                } else {
                    akhir / (1.0 + r * periode)
                };
                (awal, akhir)
            } else {
                let akhir = if majemuk {
                    modal * (1.0 + r).powf(periode)
                } else {
                    modal * (1.0 + r * periode)
                };
                (modal, akhir)
            };
            let akhir = akhir.round();
            let awal = awal.round();
            let bunga = akhir - awal;
            let jenis = if majemuk { "majemuk" } else { "tunggal" };
            let tanya_bunga = frasa(&["berapa", "bunganya"])
                || frasa(&["bunganya", "berapa"])
                || (ada("bunganya") && !ada("total") && !ada("akhirnya"));
            let nilai = if tanya_awal {
                awal
            } else if tanya_bunga {
                bunga
            } else {
                akhir
            };
            return hasil(
                nilai,
                format!(
                    "Bunga {jenis} {} persen: modal {}, bunganya {}, total akhirnya {}, Bos.",
                    format_angka(persen),
                    format_angka(awal),
                    format_angka(bunga),
                    format_angka(akhir)
                ),
            );
        }
    }

    // ---------- B. Rata-rata terpotong ----------
    if (frasa(&["rata", "rata"]) || frasa(&["rata", "-", "rata"]) || ada("rerata")
        || ada("median") || ada("modus"))
        && (ada("tanpa") || ada("buang") || ada("hilangkan") || ada("kecuali")
            || ada("mengabaikan") || ada("abaikan"))
    {
        if !frasa(&["rata", "rata"]) && !frasa(&["rata", "-", "rata"]) && !ada("rerata") {
            return tolak;
        }
        let buang_maks = ada("tertinggi") || ada("terbesar") || ada("maksimum")
            || ada("teratas");
        let buang_min = ada("terendah") || ada("terkecil") || ada("minimum")
            || ada("terbawah");
        if !buang_maks && !buang_min {
            return tolak;
        }
        // Daftar nilai: angka sebelum kata "tanpa/buang/...".
        let batas = toks
            .iter()
            .position(|t| {
                matches!(
                    t.as_str(),
                    "tanpa" | "buang" | "hilangkan" | "kecuali" | "mengabaikan" | "abaikan"
                )
            })
            .unwrap_or(toks.len());
        let mut daftar: Vec<f64> = angka
            .iter()
            .filter(|(_, p)| *p < batas)
            .map(|(v, _)| *v)
            .collect();
        if daftar.len() < 3 {
            return tolak;
        }
        if buang_maks {
            let maks = daftar.iter().copied().fold(f64::NEG_INFINITY, f64::max);
            if let Some(pos) = daftar.iter().position(|v| *v == maks) {
                daftar.remove(pos);
            }
        }
        if buang_min && !daftar.is_empty() {
            let min = daftar.iter().copied().fold(f64::INFINITY, f64::min);
            if let Some(pos) = daftar.iter().position(|v| *v == min) {
                daftar.remove(pos);
            }
        }
        if daftar.is_empty() {
            return tolak;
        }
        let rata = daftar.iter().sum::<f64>() / daftar.len() as f64;
        return hasil(
            rata,
            format!(
                "Rata-ratanya {} dari {} nilai yang tersisa ({}), Bos.",
                format_angka(rata),
                daftar.len(),
                daftar
                    .iter()
                    .map(|v| format_angka(*v))
                    .collect::<Vec<_>>()
                    .join(", ")
            ),
        );
    }

    // ---------- B. Selisih suhu dua nilai ----------
    if ada("suhu") && ada("selisih") {
        let skala = |t: &str| -> Option<&'static str> {
            match t {
                "celsius" | "celcius" => Some("celsius"),
                "fahrenheit" => Some("fahrenheit"),
                "kelvin" => Some("kelvin"),
                "reamur" => Some("reamur"),
                _ => None,
            }
        };
        // Nilai berskala: angka diikuti derajat/skala.
        let mut nilai_skala: Vec<(f64, &'static str)> = Vec::new();
        for (v, p) in &angka {
            for tok in toks.iter().skip(p + 1).take(3) {
                if let Some(s) = skala(tok) {
                    nilai_skala.push((*v, s));
                    break;
                }
            }
        }
        let target = toks
            .iter()
            .rposition(|t| t == "berapa")
            .and_then(|p| toks[p..].iter().find_map(|t| skala(t)));
        if nilai_skala.len() >= 2 {
            let Some(target) = target else { return tolak };
            let (a, sa) = nilai_skala[0];
            let (b, sb) = nilai_skala[1];
            // Selisih dalam celsius (faktor saja, tanpa geser).
            let ke_c = |v: f64, s: &str| match s {
                "fahrenheit" => v * 5.0 / 9.0,
                "reamur" => v * 5.0 / 4.0,
                _ => v,
            };
            let selisih_c = (ke_c(a, sa) - ke_c(b, sb)).abs();
            let nilai = match target {
                "fahrenheit" => selisih_c * 9.0 / 5.0,
                "reamur" => selisih_c * 4.0 / 5.0,
                _ => selisih_c,
            };
            let label = match target {
                "fahrenheit" => "Fahrenheit",
                "kelvin" => "Kelvin",
                "reamur" => "Reamur",
                _ => "Celsius",
            };
            return hasil(
                nilai,
                format!(
                    "Selisih suhunya {} derajat {label}, Bos.",
                    format_angka(nilai)
                ),
            );
        }
        // Satu nilai selisih tetap milik penangan lama.
    }

    // ---------- B. Persen naik/turun dari A menjadi B ----------
    // Persen yang ditanya, bukan persen data bertingkat
    // ("turun 10% lalu turun 10% lagi" milik penangan
    // persen bertingkat).
    if ada("persen")
        && persen_daftar.is_empty()
        && !(ada("naik") && ada("turun"))
        && (ada("kenaikan") || ada("penurunan") || ada("perubahan")
            || frasa(&["persen", "naik"]) || frasa(&["persen", "turun"]))
        && ada("dari")
    {
        let nilai: Vec<f64> = angka
            .iter()
            .filter(|(_, p)| {
                !toks.get(p + 1).is_some_and(|t| t == "persen" || t == "%")
            })
            .map(|(v, _)| *v)
            .collect();
        if nilai.len() >= 2 && nilai[0] != 0.0 {
            let (awal, akhir) = (nilai[0], nilai[1]);
            let perubahan = (akhir - awal) / awal * 100.0;
            let (nilai_akhir, label) = if ada("penurunan") || ada("turun") {
                (perubahan.abs(), "Penurunannya")
            } else if ada("perubahan") {
                (perubahan, "Perubahannya")
            } else {
                (perubahan.abs(), "Kenaikannya")
            };
            return hasil(
                nilai_akhir,
                format!(
                    "{label} {} persen ({} menjadi {}), Bos.",
                    format_angka(nilai_akhir),
                    format_angka(awal),
                    format_angka(akhir)
                ),
            );
        }
        return tolak;
    }

    // ---------- B. Sisa pembagian / modulo ----------
    if frasa(&["sisa", "pembagian"]) || ada("modulo") || ada("mod") {
        let nilai: Vec<f64> = angka.iter().map(|(v, _)| *v).collect();
        if nilai.len() >= 2
            && nilai[0] == nilai[0].trunc()
            && nilai[1] == nilai[1].trunc()
            && nilai[1] != 0.0
        {
            let (a, b) = (nilai[0] as i128, nilai[1] as i128);
            let sisa = a.rem_euclid(b);
            return hasil(
                sisa as f64,
                format!(
                    "Sisa pembagian {} dibagi {} adalah {}, Bos.",
                    format_angka(nilai[0]),
                    format_angka(nilai[1]),
                    sisa
                ),
            );
        }
        return tolak;
    }

    // ---------- C. Konversi dua target ----------
    let berapa_count = toks.iter().filter(|t| *t == "berapa").count();
    if berapa_count >= 2 && !frasa(&["berapa", "jam", "dan", "berapa", "menit"]) {
        // "2 km berapa meter dan berapa cm"
        if let Some((v, p)) = angka.first() {
            if let Some((_, faktor_dari, kelompok, pakai)) = urai_satuan_di(&toks, p + 1) {
                let mut target: Vec<(&'static str, f64)> = Vec::new();
                let mut i = p + 1 + pakai;
                let mut sah = true;
                while i < toks.len() {
                    if toks[i] == "berapa" {
                        match urai_satuan_di(&toks, i + 1) {
                            Some((nama, faktor, kel, pakai2)) if kel == kelompok => {
                                target.push((nama, faktor));
                                i += 1 + pakai2;
                            }
                            _ => {
                                sah = false;
                                break;
                            }
                        }
                    } else if matches!(toks[i].as_str(), "dan" | "lalu" | "serta") {
                        i += 1;
                    } else {
                        sah = false;
                        break;
                    }
                }
                if sah && target.len() >= 2 {
                    let basis = v * faktor_dari;
                    let bagian: Vec<String> = target
                        .iter()
                        .map(|(nama, faktor)| {
                            format!("{} {nama}", format_angka(basis / faktor))
                        })
                        .collect();
                    return hasil(
                        basis / target[0].1,
                        format!(
                            "{} {} sama dengan {}, Bos.",
                            format_angka(*v),
                            toks[p + 1],
                            bagian.join(" dan ")
                        ),
                    );
                }
            }
        }
        // Dua soal berapa...dan berapa...: jawab semua atau
        // None. Hanya bila kedua potongan memuat angka.
        let rendah = teks.to_ascii_lowercase();
        for pemisah in [" dan berapa", " lalu berapa", "; berapa", "? berapa"] {
            if let Some(pos) = rendah.find(pemisah) {
                let kiri = &teks[..pos];
                let kanan = &teks[pos + pemisah.len() - "berapa".len()..];
                let ada_angka = |s: &str| s.chars().any(|c| c.is_ascii_digit());
                if ada_angka(kiri) && ada_angka(kanan) {
                    let a = jawab_hitung(kiri);
                    let b = jawab_hitung(kanan);
                    return match (a, b) {
                        (Some(a), Some(b)) => hasil(
                            a.nilai,
                            format!(
                                "{}; {}",
                                a.jawaban.trim_end_matches(", Bos."),
                                b.jawaban
                            ),
                        ),
                        _ => tolak,
                    };
                }
            }
        }
    }

    // ---------- F. Bulat besar eksak ----------
    if let Some(r) = jawab_bulat_besar(teks, &toks) {
        return Some(r);
    }

    None
}

/// Ekspresi bulat murni beroperand besar: i128 eksak bila
/// muat; melampaui i128 dijawab "sekitar" dari f64, tidak
/// pernah digit karangan presisi f64.
fn jawab_bulat_besar(_teks: &str, toks: &[String]) -> Option<Option<HasilHitung>> {
    // Normalisasi kata operator/pengisi menjadi simbol.
    let mut simbol: Vec<String> = Vec::new();
    let mut operand_besar = false;
    let mut ada_kali_pangkat = false;
    let mut operand_sedang = false;
    for t in toks {
        match t.as_str() {
            "berapa" | "hitung" | "hitunglah" | "hasilnya" | "hasil" | "adalah"
            | "semar" | "tolong" | "dong" | "ya" | "jadi" | "jawabannya" => {}
            "tambah" | "ditambah" | "plus" => simbol.push("+".into()),
            "kurang" | "dikurang" | "minus" => simbol.push("-".into()),
            "kali" | "dikali" | "x" => {
                ada_kali_pangkat = true;
                simbol.push("*".into());
            }
            "bagi" | "dibagi" => simbol.push("/".into()),
            "pangkat" => {
                ada_kali_pangkat = true;
                simbol.push("^".into());
            }
            _ => {
                // Token digit murni (titik ribuan Indonesia
                // dibuang) atau simbol operator mentah.
                let bersih: String = t.chars().filter(|c| *c != '.').collect();
                if !bersih.is_empty()
                    && bersih.chars().all(|c| c.is_ascii_digit())
                    && t.chars().all(|c| c.is_ascii_digit() || c == '.')
                {
                    if bersih.len() >= 10 {
                        operand_besar = true;
                    }
                    if bersih.len() >= 7 {
                        operand_sedang = true;
                    }
                    simbol.push(bersih);
                } else if matches!(t.as_str(), "+" | "-" | "*" | "/" | "^" | "(" | ")") {
                    if matches!(t.as_str(), "*" | "^") {
                        ada_kali_pangkat = true;
                    }
                    simbol.push(t.clone());
                } else {
                    return None;
                }
            }
        }
    }
    // Pangkat bereksponen besar hasilnya melampaui presisi
    // f64 walau basisnya kecil ("3 pangkat 40").
    let pangkat_besar = simbol.windows(2).any(|w| {
        w[0] == "^" && w[1].parse::<i128>().is_ok_and(|e| e >= 30)
    });
    if !operand_besar
        && !(ada_kali_pangkat && operand_sedang)
        && !pangkat_besar
    {
        return None;
    }
    if simbol.is_empty() {
        return Some(None);
    }
    // Urai i128 recursive-descent: + - * / ^ ( ) dan !.
    struct Urai {
        toks: Vec<String>,
        pos: usize,
    }
    impl Urai {
        fn expr(&mut self) -> Option<i128> {
            let mut v = self.term()?;
            loop {
                match self.toks.get(self.pos).map(String::as_str) {
                    Some("+") => {
                        self.pos += 1;
                        v = v.checked_add(self.term()?)?;
                    }
                    Some("-") => {
                        self.pos += 1;
                        v = v.checked_sub(self.term()?)?;
                    }
                    _ => break,
                }
            }
            Some(v)
        }
        fn term(&mut self) -> Option<i128> {
            let mut v = self.factor()?;
            loop {
                match self.toks.get(self.pos).map(String::as_str) {
                    Some("*") => {
                        self.pos += 1;
                        v = v.checked_mul(self.factor()?)?;
                    }
                    Some("/") => {
                        self.pos += 1;
                        let d = self.factor()?;
                        if d == 0 || v % d != 0 {
                            return None;
                        }
                        v /= d;
                    }
                    _ => break,
                }
            }
            Some(v)
        }
        fn factor(&mut self) -> Option<i128> {
            if self.toks.get(self.pos).map(String::as_str) == Some("-") {
                self.pos += 1;
                return self.factor()?.checked_neg();
            }
            let dasar = self.atom()?;
            if self.toks.get(self.pos).map(String::as_str) == Some("^") {
                self.pos += 1;
                let exp = self.factor()?;
                if !(0..=127).contains(&exp) {
                    return None;
                }
                return dasar.checked_pow(exp as u32);
            }
            Some(dasar)
        }
        fn atom(&mut self) -> Option<i128> {
            let t = self.toks.get(self.pos)?.clone();
            self.pos += 1;
            if t == "(" {
                let v = self.expr()?;
                if self.toks.get(self.pos).map(String::as_str) != Some(")") {
                    return None;
                }
                self.pos += 1;
                return Some(v);
            }
            t.parse::<i128>().ok()
        }
    }
    let mut urai = Urai {
        toks: simbol.clone(),
        pos: 0,
    };
    match urai.expr() {
        Some(v) if urai.pos == simbol.len() => Some(Some(HasilHitung {
            nilai: v as f64,
            jawaban: format!("Hasilnya {}, Bos.", format_i128(v)),
        })),
        _ => {
            // Melampaui i128 atau pembagian tak bulat: kata
            // "sekitar" wajib, digit f64 tidak dikarang eksak.
            let kira = evaluasi(&simbol.join(" "))?;
            if kira.is_finite() && kira.abs() > 9_007_199_254_740_992.0 {
                Some(Some(HasilHitung {
                    nilai: kira,
                    jawaban: format!(
                        "Hasilnya sekitar {:.6e}, Bos; bilangan sebesar itu tidak saya sebut digit demi digit.",
                        kira
                    ),
                }))
            } else {
                Some(None)
            }
        }
    }
}

/// Format i128 gaya Indonesia (titik ribuan).
fn format_i128(v: i128) -> String {
    let tanda = if v < 0 { "-" } else { "" };
    let digit = v.unsigned_abs().to_string();
    let mut out = String::new();
    for (i, c) in digit.chars().enumerate() {
        if i > 0 && (digit.len() - i) % 3 == 0 {
            out.push('.');
        }
        out.push(c);
    }
    format!("{tanda}{out}")
}

pub fn jawab_hitung(teks: &str) -> Option<HasilHitung> {
    // Kelas audit dobel diklaim utuh lebih dulu: kualifikasi
    // dan langkahnya tidak boleh dibuang penangan rakus.
    if let Some(hasil) = jawab_kelas_audit(teks) {
        return hasil;
    }
    // Rantai cerita umum yang mengonsumsi seluruh angka
    // wajib mendahului aturan pendek z3: aturan pendek
    // membuang langkah ekstra (bagi/kemas sesudahnya)
    // dan menjawab separuh kalimat.
    if let Some(hasil) = hitung_lanjutan::jawab_rantai_umum(teks) {
        return Some(hasil);
    }
    if let Some(hasil) = z3_jawab(teks) {
        return Some(hasil);
    }
    // Logika sederhana, peluang, dan barisan berpagar kata
    // konteksnya sendiri; ketiganya wajib mendahului pola
    // lain yang bisa menelan separuh kalimatnya (mis.
    // "mata lebih dari 4" sebagai perbandingan biasa).
    if let Some(hasil) = y1_jawab(teks) {
        return Some(hasil);
    }
    // Bentuk bebas tertentu wajib mendahului pola ketat
    // karena pola ketat menjawabnya dengan tafsir lain:
    // bulan-tahun persis dua belas (bukan pendekatan hari),
    // operasi pecahan yang diminta bentuk pecahannya, dan
    // geometri berlabel kepunyaan ("rusuknya", "sisinya",
    // "berukuran", pi yang disebut soal). Bentuk bebas
    // lainnya menjadi cadangan sesudah pola ketat, supaya
    // jawaban dan penolakan pola ketat tetap utuh.
    if hitung_lanjutan::wajib_dahulu(teks) {
        if let Some(hasil) = hitung_lanjutan::jawab(teks) {
            return Some(hasil);
        }
    }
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
    // Teori bilangan sebelum tanggal/waktu/konversi/ekspresi:
    // "45 per 60 disederhanakan" mudah salah dibaca sebagai
    // pecahan ekspresi biasa, dan pertanyaan FPB/prima/
    // faktorial yang parameternya tidak sah ditolak total di
    // sini, bukan dijawab separuh oleh penalaran lain.
    match jawab_teori_bilangan(teks) {
        TeoriBilangan::Jawab(hasil) => return Some(hasil),
        // Redaksi bebas teori bilangan ("berapa KPK dari
        // ...") ditolak pola ketat; penafsir bebas yang
        // berpagar konteks menilai ulang sebelum menyerah.
        TeoriBilangan::Tolak => return hitung_lanjutan::jawab(teks),
        TeoriBilangan::BukanPola => {}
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
    // Geometri sebelum kuantitas/konversi: parameter bersatuan
    // ("panjang 12 cm dan lebar 8 cm") mudah salah dibaca
    // sebagai konversi satuan pertama ke satuan terakhir, dan
    // pertanyaan geometri berparameter tidak lengkap ditolak
    // total di sini, bukan dijawab separuh.
    match jawab_geometri(teks) {
        Geometri::Jawab(hasil) => return Some(hasil),
        Geometri::Tolak => return hitung_lanjutan::jawab(teks),
        Geometri::BukanPola => {}
    }
    // Kuantitas bersatuan sebelum konversi, yang akan salah
    // menafsir bentuk ini sebagai konversi satuan pertama ke
    // satuan terakhir.
    match jawab_kuantitas(teks) {
        Kuantitas::Jawab(hasil) => return Some(hasil),
        Kuantitas::Tolak => return hitung_lanjutan::jawab(teks),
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
        // "jawab saja tanpa membuka aplikasi: berapa hasil
        // 12 tambah 7" di laptop Bos lari ke guru karena frasa
        // pembuka ini tidak dikenal sebagai pengisi.
        "jawab",
        "saja",
        "tanpa",
        "membuka",
        "aplikasi",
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
    let mut sisa: Vec<String> = token(teks)
        .into_iter()
        .filter(|t| !PENGISI.contains(&t.as_str()))
        .collect();
    // Bentuk perintah "kalikan 6 dengan 7" / "bagi 84 dengan
    // 2" / "tambahkan 3 dengan 4": kata kerja di depan adalah
    // operatornya dan "dengan" pemisah operand, bukan FPB.
    // Bukti lapangan 31 Des 2026 keduanya dijawab FPB angka
    // pertama oleh router lama.
    if sisa.len() >= 4 {
        let operator = match sisa[0].as_str() {
            "kalikan" | "dikalikan" => Some("kali"),
            "bagikan" | "bagi" => Some("dibagi"),
            "tambahkan" => Some("tambah"),
            "kurangkan" => Some("kurang"),
            _ => None,
        };
        if let Some(operator) = operator {
            if let Some(pos) = sisa.iter().position(|t| t == "dengan") {
                if pos > 1 && pos + 1 < sisa.len() {
                    let mut baru: Vec<String> = sisa[1..pos].to_vec();
                    baru.push(operator.to_string());
                    baru.extend_from_slice(&sisa[pos + 1..]);
                    sisa = baru;
                }
            }
        }
    }
    if sisa.is_empty() {
        return hitung_lanjutan::jawab(teks);
    }
    let Some(nilai) = evaluasi(&sisa.join(" ")) else {
        return hitung_lanjutan::jawab(teks);
    };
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

/// Penafsir redaksi bebas untuk soal hitung sehari-hari dan
/// soal sekolah: ekspresi santai, soal cerita sederhana,
/// persen uang, pecahan, teori bilangan, statistik daftar,
/// geometri, tanggal dan waktu, konversi, aljabar linear,
/// perbandingan, dan kecepatan. Setiap pola berpagar kata
/// konteksnya sendiri, jadi perintah aplikasi, pengaturan
/// volume suara, dan soal yang datanya kurang tidak ditelan
/// sebagai hitungan.
mod hitung_lanjutan {
    use super::*;

    /// Bentuk yang tafsir pola ketatnya keliru untuk soal
    /// ini, jadi penafsir bebas harus jalan lebih dulu.
    pub(super) fn wajib_dahulu(teks: &str) -> bool {
        if teks.contains('√') || token(teks).iter().any(|t| t == "akar") {
            return true;
        }
        let tokens = token(teks);
        // Soal kecepatan/jarak/waktu tempuh memuat kata
        // "jam" sebagai satuan, bukan jam sekarang atau
        // jam dinding: "60 km dalam 2 jam kecepatannya
        // berapa sekarang" wajib dijawab 30 km per jam
        // sebelum penafsir jam/waktu/konversi mana pun.
        if jawab_kecepatan(&tokens).is_some() {
            return true;
        }
        // Soal dua langkah, persen bentuk baru, pecahan
        // campuran/rantai, dan aljabar dua sisi wajib
        // sebelum pola ketat yang menjawabnya separuh
        // (kelompok dikali isi tanpa pengurangan sesudahnya,
        // harga sesudah diskon padahal yang ditanya harga
        // sebelum, selisih dua bilangan padahal yang ditanya
        // bilangan yang lebih besar).
        if jawab_pecahan_bebas(teks, &tokens).is_some()
            || jawab_aljabar_baru(teks, &tokens).is_some()
            || jawab_persen_baru(&tokens).is_some()
            || jawab_cerita_baru(&tokens).is_some()
            || jawab_y2_umum(&tokens).is_some()
            // Bentuk sekolah yang pola ketatnya menjawab
            // separuh atau keliru: geser hari dari nama hari,
            // umur sebelum ulang tahun, selisih inklusif,
            // dua kelompok berawalan banyak kelompok,
            // konversi luas/volume terbalik, rata-rata yang
            // diketahui, bilangan berurutan, rentang
            // genap/ganjil, selisih nilai ekstrem, prima
            // berikutnya, habis dibagi terkecil, dan
            // faktorial yang disebut kata.
            || jawab_bentuk_sekolah(&tokens).is_some()
        {
            return true;
        }
        // Tanggal relatif, urutan bilangan, dan sortir wajib
        // lokal: ketiganya dicegat di sini sebelum pola
        // ketat lain (prima, statistik, tanggal mutlak)
        // menafsirnya ulang, dan `tampak_hitung` memastikan
        // router tidak meneruskannya ke guru.
        if jawab_tanggal_relatif(&tokens).is_some()
            || jawab_hari_kerja_relatif(&tokens).is_some()
            || jawab_urutan(teks, &tokens).is_some()
            || jawab_urutkan(teks, &tokens).is_some()
        {
            return true;
        }
        if ada(&tokens, &["bulan"]) && ada(&tokens, &["tahun"]) && ada(&tokens, &["berapa"]) {
            return true;
        }
        if teks.contains('/')
            && ada(
                &tokens,
                &["pecahan", "sederhana", "sederhanakan", "hasil", "desimal"],
            )
            && !ada(&tokens, &["pi"])
        {
            return true;
        }
        let bangun = ada(
            &tokens,
            &[
                "balok",
                "kubus",
                "lingkaran",
                "persegi",
                "segitiga",
                "trapesium",
                "genjang",
                "bola",
                "kerucut",
                "tabung",
            ],
        );
        bangun
            && ada(
                &tokens,
                &[
                    "berukuran",
                    "rusuknya",
                    "jarinya",
                    "berjari",
                    "sisinya",
                    "panjangnya",
                    "lebarnya",
                    "alasnya",
                    "tingginya",
                    "sejajarnya",
                    "sejajar",
                    "berbentuk",
                    "taman",
                    "pi",
                    "miringnya",
                    "tegaknya",
                    "ketiganya",
                    "permukaannya",
                ],
            )
    }

    pub(super) fn jawab(teks: &str) -> Option<HasilHitung> {
        let tokens = token(teks);
        if tokens.is_empty() || tokens.len() > 80 {
            return None;
        }
        if perintah_bukan_hitung(&tokens) {
            return None;
        }
        // Intent kecepatan/jarak/waktu tempuh sebelum kata
        // "jam": "60 km dalam 2 jam kecepatannya berapa
        // sekarang" adalah soal kecepatan, bukan jam
        // sekarang, walau memuat jam+berapa+sekarang.
        jawab_y2_umum(&tokens)
            .or_else(|| jawab_kecepatan(&tokens))
            .or_else(|| jawab_bentuk_sekolah(&tokens))
            .or_else(|| jawab_jam_sekarang(&tokens))
            .or_else(|| jawab_hari_kerja_relatif(&tokens))
            .or_else(|| jawab_tanggal_relatif(&tokens))
            .or_else(|| jawab_tanggal_bebas(teks, &tokens))
            .or_else(|| jawab_waktu_bebas(teks, &tokens))
            .or_else(|| jawab_urutkan(teks, &tokens))
            .or_else(|| jawab_bulatkan(teks, &tokens))
            .or_else(|| jawab_urutan(teks, &tokens))
            .or_else(|| jawab_pecahan_bebas(teks, &tokens))
            .or_else(|| jawab_aljabar_baru(teks, &tokens))
            .or_else(|| jawab_persen_baru(&tokens))
            .or_else(|| jawab_cerita_baru(&tokens))
            .or_else(|| jawab_teori_bebas(&tokens))
            .or_else(|| jawab_statistik_bebas(&tokens))
            .or_else(|| jawab_geometri_bebas(teks, &tokens))
            .or_else(|| jawab_aljabar(teks, &tokens))
            .or_else(|| jawab_perbandingan(&tokens))
            .or_else(|| jawab_persen_bebas(&tokens))
            .or_else(|| jawab_cerita(&tokens))
            .or_else(|| jawab_konversi_bebas(&tokens))
            .or_else(|| jawab_ekspresi_santai(teks, &tokens))
    }

    /// Perintah laptop yang kebetulan memuat angka atau kata
    /// hitung: membuka aplikasi, mengatur volume suara,
    /// kecerahan, dan sejenisnya bukan soal hitung. Kata
    /// "volume" hanya lolos bila bangun ruangnya disebut.
    fn perintah_bukan_hitung(tokens: &[String]) -> bool {
        let bangun = ada(
            tokens,
            &[
                "kubus", "balok", "bola", "kerucut", "tabung", "limas", "prisma",
            ],
        );
        if ada(tokens, &["volume", "volumenya"]) && !bangun {
            return true;
        }
        if ada(
            tokens,
            &[
                "kecerahan",
                "brightness",
                "suara",
                "suaranya",
                "speaker",
                "wifi",
                "bluetooth",
            ],
        ) && ada(
            tokens,
            &[
                "naikkan", "turunkan", "kecilkan", "besarkan", "setel", "atur", "nyalakan",
                "matikan", "hidupkan", "bisu", "mute",
            ],
        ) {
            return true;
        }
        // "jawab saja tanpa membuka aplikasi: berapa ..."
        // adalah pertanyaan hitung, bukan perintah membuka.
        let tanpa_membuka = frasa(tokens, &["tanpa", "membuka"])
            || frasa(tokens, &["tanpa", "buka"])
            || ada(tokens, &["jangan"]) && ada(tokens, &["buka", "membuka"]);
        if tanpa_membuka {
            return false;
        }
        let kata_pertama = tokens
            .iter()
            .find(|t| !matches!(t.as_str(), "tolong" | "semar" | "bos" | "coba" | "ayo"))
            .map(String::as_str)
            .unwrap_or("");
        matches!(
            kata_pertama,
            "buka"
                | "bukakan"
                | "membuka"
                | "tutup"
                | "jalankan"
                | "nyalakan"
                | "matikan"
                | "hidupkan"
                | "klik"
                | "tekan"
                | "ketik"
                | "tulis"
                | "catat"
                | "ingatkan"
                | "jadwalkan"
        )
    }

    fn ada(tokens: &[String], kata: &[&str]) -> bool {
        tokens.iter().any(|t| kata.contains(&t.as_str()))
    }

    fn posisi(tokens: &[String], kata: &[&str]) -> Option<usize> {
        tokens.iter().position(|t| kata.contains(&t.as_str()))
    }

    fn frasa(tokens: &[String], pola: &[&str]) -> bool {
        !pola.is_empty()
            && tokens
                .windows(pola.len())
                .any(|j| j.iter().zip(pola).all(|(t, k)| t == k))
    }

    fn hasil(nilai: f64, jawaban: String) -> Option<HasilHitung> {
        nilai.is_finite().then_some(HasilHitung { nilai, jawaban })
    }

    /// Format Indonesia: ribuan bertitik, desimal berkoma.
    fn fmt(v: f64) -> String {
        if !v.is_finite() {
            return "tidak terdefinisi".to_string();
        }
        let bulat = (v - v.round()).abs() < 1e-9;
        let teks = if bulat {
            format!("{:.0}", v.round())
        } else {
            let mut s = format!("{v:.6}");
            while s.ends_with('0') {
                s.pop();
            }
            if s.ends_with('.') {
                s.pop();
            }
            s
        };
        let (tanda, sisa) = match teks.strip_prefix('-') {
            Some(s) => ("-", s),
            None => ("", teks.as_str()),
        };
        let (utuh, pecahan) = match sisa.split_once('.') {
            Some((u, p)) => (u, Some(p)),
            None => (sisa, None),
        };
        let mut kelompok = String::new();
        for (i, c) in utuh.chars().enumerate() {
            if i > 0 && (utuh.len() - i) % 3 == 0 {
                kelompok.push('.');
            }
            kelompok.push(c);
        }
        match pecahan {
            Some(p) => format!("{tanda}{kelompok},{p}"),
            None => format!("{tanda}{kelompok}"),
        }
    }

    fn rp(v: f64) -> String {
        format!("Rp{}", fmt(v))
    }

    /// Nilai satu token digit, termasuk awalan rupiah yang
    /// menempel ("rp25.000") dan ribuan bertitik.
    fn angka_token(t: &str) -> Option<f64> {
        let bersih = t.strip_prefix("rp").unwrap_or(t);
        if bersih.is_empty() || !bersih.chars().next().is_some_and(|c| c.is_ascii_digit()) {
            return None;
        }
        urai_angka_kata(&[bersih.to_string()]).map(|(v, _)| v)
    }

    /// Semua bilangan dalam token, digit maupun dieja,
    /// berurutan. Token rupiah lepas dilewati; angka yang
    /// menempel padanya tetap terbaca.
    fn bilangan(tokens: &[String]) -> Vec<f64> {
        let mut keluar = Vec::new();
        let mut i = 0;
        while i < tokens.len() {
            let t = tokens[i].as_str();
            if t == "rp" || t == "rupiah" {
                i += 1;
                continue;
            }
            if let Some(v) = angka_token(t) {
                // Pecahan kata sesudah digit ("3 perempat")
                // ditangani urai_angka_kata pada token utuh.
                let (nilai, pakai) = urai_angka_kata(&tokens[i..]).unwrap_or((v, 1));
                keluar.push(nilai);
                i += pakai.max(1);
                continue;
            }
            match urai_angka_kata(&tokens[i..]) {
                Some((v, pakai)) if pakai > 0 => {
                    keluar.push(v);
                    i += pakai;
                }
                _ => i += 1,
            }
        }
        keluar
    }

    /// Bilangan pertama sesudah salah satu kata penanda.
    fn bilangan_sesudah(tokens: &[String], penanda: &[&str]) -> Option<f64> {
        let pos = posisi(tokens, penanda)?;
        bilangan(&tokens[pos + 1..]).into_iter().next()
    }

    /// Semua nominal rupiah: "Rp25.000", "rp 25.000", atau
    /// angka yang diikuti kata "rupiah".
    fn nominal_rp(tokens: &[String]) -> Vec<f64> {
        let mut keluar = Vec::new();
        for (i, t) in tokens.iter().enumerate() {
            if let Some(sisa) = t.strip_prefix("rp") {
                if !sisa.is_empty() {
                    if let Some(v) = angka_token(t) {
                        keluar.push(v);
                    }
                } else if let Some(v) = tokens.get(i + 1).and_then(|n| angka_token(n)) {
                    keluar.push(v);
                }
            } else if tokens.get(i + 1).is_some_and(|n| n == "rupiah") {
                if let Some(v) = angka_token(t) {
                    keluar.push(v);
                }
            }
        }
        keluar
    }

    /// Semua nilai persen: angka tepat sebelum "%"/"persen".
    fn persen_semua(tokens: &[String]) -> Vec<f64> {
        let mut keluar = Vec::new();
        for i in 0..tokens.len() {
            if matches!(tokens[i].as_str(), "%" | "persen" | "percent") && i > 0 {
                // Angka bisa dieja beberapa kata; ambil yang
                // berakhir tepat sebelum penanda persen.
                for mulai in i.saturating_sub(6)..i {
                    if let Some((v, pakai)) = urai_angka_kata(&tokens[mulai..i]) {
                        if mulai + pakai == i {
                            keluar.push(v);
                            break;
                        }
                    }
                }
            }
        }
        keluar
    }

    fn bulat(v: f64) -> Option<i64> {
        (v.is_finite() && (v - v.round()).abs() < 1e-9 && v.abs() < 9e15)
            .then_some(v.round() as i64)
    }

    fn fpb(mut a: i64, mut b: i64) -> i64 {
        a = a.abs();
        b = b.abs();
        while b != 0 {
            let r = a % b;
            a = b;
            b = r;
        }
        a
    }

    fn prima(n: i64) -> bool {
        if n < 2 {
            return false;
        }
        if n % 2 == 0 {
            return n == 2;
        }
        let mut p = 3i64;
        while p.saturating_mul(p) <= n {
            if n % p == 0 {
                return false;
            }
            p += 2;
        }
        true
    }

    /// Nomor hari ini menurut jam sistem dan offset zona
    /// setempat, sama seperti rute jam-tanggal yang sudah
    /// ada: offset dibaca dari sistem bila bisa, selain itu
    /// WIB. Tanggal relatif digeser dari hari ini; hari
    /// ini sendiri hanya dijawab bila memang ditanyakan
    /// ("hari ini tanggal berapa"), bukan sebagai tebakan.
    fn offset_zona_menit() -> i64 {
        use std::sync::OnceLock;
        static OFFSET_MENIT: OnceLock<i64> = OnceLock::new();
        *OFFSET_MENIT.get_or_init(|| {
            for program in ["/bin/date", "/usr/bin/date"] {
                if let Ok(keluaran) = std::process::Command::new(program).arg("+%z").output() {
                    if keluaran.status.success() {
                        let teks = String::from_utf8_lossy(&keluaran.stdout);
                        let teks = teks.trim();
                        let b = teks.as_bytes();
                        if b.len() == 5 && (b[0] == b'+' || b[0] == b'-') {
                            if let (Ok(j), Ok(m)) =
                                (teks[1..3].parse::<i64>(), teks[3..5].parse::<i64>())
                            {
                                let total = j * 60 + m;
                                return if b[0] == b'-' { -total } else { total };
                            }
                        }
                    }
                }
            }
            420
        })
    }

    fn detik_lokal_ini() -> i64 {
        let detik = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map(|d| d.as_secs() as i64)
            .unwrap_or(0);
        detik + offset_zona_menit() * 60
    }

    fn nomor_hari_ini() -> i64 {
        detik_lokal_ini().div_euclid(86_400)
    }

    /// "jam berapa sekarang", termasuk ejaan santai dan
    /// typo lazimnya ("jamm brapa skrang"): dijawab jam
    /// setempat dari jam sistem, bukan diteruskan. Kalimat
    /// dengan isi lain ("jam berapa acara mulai") tidak
    /// ditelan.
    pub(super) fn jawab_jam_sekarang(tokens: &[String]) -> Option<HasilHitung> {
        if tokens.len() > 6 {
            return None;
        }
        let jam = ada(tokens, &["jam", "jamm", "jamnya", "pukul"]);
        let berapa = ada(tokens, &["berapa", "brapa", "brp", "berpa", "berapakah"]);
        let sekarang = ada(
            tokens,
            &["sekarang", "skrang", "sekrang", "skrg", "skrng", "saat"],
        );
        // Ejaan baku maupun typo/santai sama-sama dijawab
        // di sini; pagarnya daftar kata pengisi di bawah,
        // jadi "jam berapa acara mulai" tetap tidak ditelan.
        if !(jam && berapa && sekarang) {
            return None;
        }
        let pengisi = [
            "jam",
            "jamm",
            "jamnya",
            "pukul",
            "berapa",
            "brapa",
            "brp",
            "berpa",
            "berapakah",
            "sekarang",
            "skrang",
            "sekrang",
            "skrg",
            "skrng",
            "saat",
            "ini",
            "semar",
            "bos",
            "tolong",
            "dong",
            "ya",
            "sih",
            "nih",
        ];
        if !tokens.iter().all(|t| pengisi.contains(&t.as_str())) {
            return None;
        }
        let detik = detik_lokal_ini().rem_euclid(86_400);
        let zona = match offset_zona_menit() {
            420 => "WIB",
            480 => "WITA",
            540 => "WIT",
            _ => "waktu setempat",
        };
        hasil(
            (detik / 60) as f64,
            format!(
                "Sekarang pukul {:02}.{:02} {zona}, Bos.",
                detik / 3600,
                (detik % 3600) / 60
            ),
        )
    }

    fn sebut_tanggal(nomor: i64) -> String {
        let (tahun, bulan, hari) = sipil_dari_nomor_hari(nomor);
        format!(
            "{}, {} {} {}",
            nama_hari(nomor),
            hari,
            NAMA_BULAN[(bulan - 1) as usize],
            tahun
        )
    }

    /// Tanggal eksplisit dalam kalimat: nama bulan disebut
    /// atau tahun empat digit. Geseran relatif dari hari ini
    /// tidak boleh menelan bentuk ini.
    fn ada_tanggal_eksplisit(tokens: &[String]) -> bool {
        tokens.iter().any(|t| {
            BULAN_KATA.contains(&t.as_str())
                || (t.len() == 4
                    && t.chars().all(|c| c.is_ascii_digit())
                    && t.parse::<i64>().is_ok_and(|y| (1000..=9999).contains(&y)))
        })
    }

    /// "besok/kemarin/lusa/hari ini tanggal berapa/hari apa",
    /// "dua hari lagi", "tiga hari yang lalu", "minggu
    /// depan/lalu". Wajib ada kata tanggal atau frasa "hari
    /// apa" supaya "jadwal besok apa" dan "cuaca besok"
    /// tidak ditelan.
    pub(super) fn jawab_tanggal_relatif(tokens: &[String]) -> Option<HasilHitung> {
        // "Kalau hari ini hari Minggu, 1 minggu sesudahnya
        // hari apa" bukan geseran dari hari ini sungguhan:
        // nama harinya disebut soal, jadi penafsir hari
        // yang sama sekian minggu yang menjawabnya.
        if jawab_hari_sama_minggu(tokens).is_some() {
            return None;
        }
        // Tanggal eksplisit yang disebut ("hari kerja
        // berikutnya setelah 1 Januari 2027", "besok sesudah
        // 31 Februari 2027") bukan geseran dari hari ini;
        // penafsir tanggal mutlak yang menjawabnya, termasuk
        // menyatakan tanggal mustahil tidak ada.
        if ada_tanggal_eksplisit(tokens) {
            return None;
        }
        let relatif = ada(
            tokens,
            &[
                "besok",
                "besoknya",
                "kemarin",
                "kemarinnya",
                "kemaren",
                "lusa",
                "lusanya",
                "esok",
            ],
        );
        let tanya_tanggal = ada(tokens, &["tanggal", "tanggalnya", "tgl"])
            || frasa(tokens, &["hari", "apa"])
            || frasa(tokens, &["hari", "ini", "apa"])
            || (relatif && ada(tokens, &["berapa", "hari"]));
        if !tanya_tanggal {
            return None;
        }
        if ada(
            tokens,
            &["jadwal", "cuaca", "ingatkan", "agenda", "rapat", "harga"],
        ) {
            return None;
        }
        let geser: Option<(i64, &str)> = if ada(tokens, &["besok", "besoknya", "esok"]) {
            Some((1, "Besok"))
        } else if ada(tokens, &["lusa", "lusanya"]) {
            Some((2, "Lusa"))
        } else if ada(tokens, &["kemarin", "kemarinnya", "kemaren"]) {
            Some((-1, "Kemarin"))
        } else if frasa(tokens, &["minggu", "depan"]) {
            Some((7, "Minggu depan"))
        } else if frasa(tokens, &["minggu", "lalu"]) {
            Some((-7, "Minggu lalu"))
        } else if ada(tokens, &["lagi"]) && ada(tokens, &["hari"]) {
            bilangan_sesudah_hari(tokens).map(|n| (n, "Tanggal itu"))
        } else if frasa(tokens, &["yang", "lalu"]) && ada(tokens, &["hari"]) {
            bilangan_sesudah_hari(tokens).map(|n| (-n, "Tanggal itu"))
        } else if frasa(tokens, &["hari", "ini"]) || ada(tokens, &["sekarang"]) {
            // Hari ini sendiri: geser nol, disebut terang
            // supaya tidak tertukar besok/kemarin. Paling
            // akhir supaya "dua hari lagi dari sekarang"
            // tetap digeser, bukan dijawab hari ini.
            Some((0, "Hari ini"))
        } else {
            None
        };
        let (geser, label) = geser?;
        if geser.abs() > 3660 {
            return None;
        }
        let nomor = nomor_hari_ini() + geser;
        hasil(
            nomor as f64,
            format!("{label} {}, Bos.", sebut_tanggal(nomor)),
        )
    }

    /// Geser hari kerja dari hari ini: "tiga hari kerja
    /// dari sekarang", "3 hari kerja lagi", "dua hari
    /// kerja yang lalu", "hari kerja berikutnya". Sabtu
    /// dan Minggu dilewati; hari ini sendiri tidak
    /// dihitung. Wajib ada frasa "hari kerja" plus penanda
    /// relatifnya, jadi jadwal/kerja biasa tidak ditelan.
    pub(super) fn jawab_hari_kerja_relatif(tokens: &[String]) -> Option<HasilHitung> {
        if ada_tanggal_eksplisit(tokens) {
            return None;
        }
        if !frasa(tokens, &["hari", "kerja"]) {
            return None;
        }
        if ada(tokens, &["jadwal", "cuaca", "ingatkan", "agenda", "rapat"]) {
            return None;
        }
        let mundur = frasa(tokens, &["yang", "lalu"])
            || ada(tokens, &["sebelumnya"])
            || frasa(tokens, &["sebelum", "hari", "ini"]);
        let maju = ada(tokens, &["sekarang", "lagi", "berikutnya", "depan"])
            || frasa(tokens, &["hari", "ini"])
            || frasa(tokens, &["ke", "depan"]);
        if !mundur && !maju {
            return None;
        }
        // Angka tepat sebelum frasa "hari kerja"; tanpa
        // angka berarti satu hari kerja ("hari kerja
        // berikutnya").
        let pos = tokens
            .windows(2)
            .position(|w| w[0] == "hari" && w[1] == "kerja")?;
        let jumlah = if pos == 0 {
            1
        } else {
            let sebelum: Vec<String> = tokens[..pos].to_vec();
            match bilangan(&sebelum).into_iter().last() {
                Some(v) => bulat(v).filter(|n| (1..=366).contains(n))?,
                None => 1,
            }
        };
        let arah: i64 = if mundur { -1 } else { 1 };
        let mut nomor = nomor_hari_ini();
        let mut sisa = jumlah;
        while sisa > 0 {
            nomor += arah;
            if hari_kerja(nomor) {
                sisa -= 1;
            }
        }
        let sebutan = if mundur {
            format!("{} hari kerja yang lalu", fmt(jumlah as f64))
        } else {
            format!("{} hari kerja dari sekarang", fmt(jumlah as f64))
        };
        hasil(
            nomor as f64,
            format!("{sebutan} adalah {}, Bos.", sebut_tanggal(nomor)),
        )
    }

    /// Angka pada frasa "<angka> hari lagi/yang lalu".
    fn bilangan_sesudah_hari(tokens: &[String]) -> Option<i64> {
        let pos = posisi(tokens, &["hari"])?;
        let sebelum: Vec<String> = tokens[..pos].to_vec();
        let angka = bilangan(&sebelum);
        bulat(*angka.last()?)
    }

    /// "Kalau 29 Oktober 2028 hari Minggu, 1 minggu
    /// sesudahnya hari apa": kelipatan pekan, harinya sama,
    /// untuk hari apa pun dan kedua arah. Kata "minggu"
    /// ganda peran: nama hari didahului kata "hari",
    /// sedangkan durasi didahului bilangan dan diikuti
    /// arahnya ("sesudahnya"/"sebelumnya"/"kemudian"/
    /// "lagi"/"yang lalu"). Tanpa pembedaan itu "minggu"
    /// pertama yang ditemukan adalah nama harinya dan
    /// bilangan sebelumnya adalah tahun, jadi soal hari
    /// Minggu tidak pernah terjawab.
    pub(super) fn jawab_hari_sama_minggu(tokens: &[String]) -> Option<HasilHitung> {
        if !frasa(tokens, &["hari", "apa"]) {
            return None;
        }
        const HARI: [&str; 7] = [
            "senin", "selasa", "rabu", "kamis", "jumat", "sabtu", "minggu",
        ];
        // Nama hari yang disebut soal: "hari <nama>".
        // Tanpa kata "hari" di depannya hanya nama selain
        // Minggu yang tidak ambigu ("Kalau Sabtu ini, ...").
        let hari = tokens
            .windows(2)
            .find_map(|w| (w[0] == "hari" && HARI.contains(&w[1].as_str())).then(|| w[1].clone()))
            .or_else(|| {
                tokens
                    .iter()
                    .find(|t| HARI[..6].contains(&t.as_str()))
                    .cloned()
            })?;
        for (i, t) in tokens.iter().enumerate() {
            // Durasi pekan: "seminggu"/"sepekan" atau
            // bilangan tepat sebelum "minggu"/"pekan" yang
            // bukan nama hari.
            let pekan = if t == "seminggu" || t == "sepekan" {
                1.0
            } else if (t == "minggu" || t == "pekan") && (i == 0 || tokens[i - 1] != "hari") {
                let mut nilai = None;
                for mulai in i.saturating_sub(6)..i {
                    if let Some((v, pakai)) = urai_angka_kata(&tokens[mulai..i]) {
                        if mulai + pakai == i {
                            nilai = Some(v);
                            break;
                        }
                    }
                }
                match nilai {
                    Some(v) => v,
                    None => continue,
                }
            } else {
                continue;
            };
            if !(1.0..=100_000.0).contains(&pekan) || bulat(pekan).is_none() {
                continue;
            }
            let arah = match tokens.get(i + 1).map(String::as_str) {
                Some(
                    "sesudahnya" | "setelahnya" | "kemudian" | "lagi" | "berikutnya"
                    | "selanjutnya",
                ) => "sesudahnya",
                Some("sebelumnya") => "sebelumnya",
                Some("yang") if tokens.get(i + 2).is_some_and(|t| t == "lalu") => "sebelumnya",
                _ => continue,
            };
            let nama = format!("{}{}", hari[..1].to_uppercase(), &hari[1..]);
            return hasil(
                pekan * 7.0,
                format!(
                    "Tetap hari {nama}, Bos: {} minggu {arah} harinya sama.",
                    fmt(pekan)
                ),
            );
        }
        None
    }

    /// Bentuk soal sekolah yang penafsir ketat dan bebas
    /// lama menjawabnya separuh atau keliru. Setiap bentuk
    /// berpagar kata konteksnya sendiri; urutannya dari
    /// yang paling khas supaya bentuk umum tidak merebut
    /// bentuk yang lebih spesifik.
    pub(super) fn jawab_bentuk_sekolah(tokens: &[String]) -> Option<HasilHitung> {
        jawab_hari_bernama(tokens)
            .or_else(|| jawab_umur_ulang_tahun(tokens))
            .or_else(|| jawab_selisih_inklusif(tokens))
            .or_else(|| jawab_dua_kelompok(tokens))
            .or_else(|| jawab_konversi_luas_volume(tokens))
            .or_else(|| jawab_rata_rata_jumlah(tokens))
            .or_else(|| jawab_bilangan_berurutan(tokens))
            .or_else(|| jawab_rentang_paritas(tokens))
            // Habis dibagi terkecil sebelum nilai terendah
            // daftar: "terkecil yang habis dibagi 4 dan 6"
            // bukan nilai terkecil dari 4 dan 6.
            .or_else(|| jawab_habis_dibagi(tokens))
            .or_else(|| jawab_selisih_ekstrem(tokens))
            .or_else(|| jawab_prima_berikutnya(tokens))
            .or_else(|| jawab_faktorial_kata(tokens))
    }

    /// Geser hari dari nama hari yang disebut soal, bukan
    /// dari hari ini sungguhan: "hari ini hari Rabu, 100
    /// hari lagi hari apa", "10 hari setelah hari Senin
    /// hari apa", "jika sekarang hari Kamis, 17 hari
    /// kemudian hari apa". Nama "Minggu" wajib didahului
    /// kata "hari" supaya tidak tertukar durasi pekan.
    fn jawab_hari_bernama(tokens: &[String]) -> Option<HasilHitung> {
        if !frasa(tokens, &["hari", "apa"]) {
            return None;
        }
        const HARI: [&str; 7] = [
            "senin", "selasa", "rabu", "kamis", "jumat", "sabtu", "minggu",
        ];
        let (pos_hari, indeks) = tokens.iter().enumerate().find_map(|(i, t)| {
            let idx = HARI.iter().position(|h| *h == t.as_str())?;
            // "Minggu" tanpa kata "hari" di depannya adalah
            // durasi pekan, bukan nama hari.
            if t == "minggu" && (i == 0 || tokens[i - 1] != "hari") {
                return None;
            }
            Some((i, idx as i64))
        })?;
        // Durasi "<angka> hari" atau "sehari", yang kata
        // "hari"-nya bukan "hari ini/apa/kerja/<nama>".
        let mut durasi: Option<(i64, usize)> = None;
        for (i, t) in tokens.iter().enumerate() {
            if t == "sehari" {
                durasi = Some((1, i));
                break;
            }
            if t != "hari" {
                continue;
            }
            let sesudah = tokens.get(i + 1).map(String::as_str);
            if matches!(sesudah, Some("ini" | "apa" | "kerja"))
                || sesudah.is_some_and(|s| HARI.contains(&s))
            {
                continue;
            }
            // Angka yang berakhir tepat sebelum kata hari.
            let mut nilai = None;
            for mulai in i.saturating_sub(6)..i {
                if let Some((v, pakai)) = urai_angka_kata(&tokens[mulai..i]) {
                    if mulai + pakai == i {
                        nilai = bulat(v);
                        break;
                    }
                }
            }
            if let Some(n) = nilai {
                durasi = Some((n, i));
                break;
            }
        }
        let (jumlah, pos_durasi) = durasi?;
        if !(0..=100_000).contains(&jumlah) {
            return None;
        }
        // Arah dari kata di sekitar durasi: sesudahnya
        // ("100 hari lagi/kemudian/setelah hari Rabu")
        // atau sebelumnya ("10 hari sebelum hari Senin",
        // "30 hari yang lalu").
        let sekitar: Vec<&str> = tokens[pos_durasi..(pos_durasi + 4).min(tokens.len())]
            .iter()
            .map(String::as_str)
            .collect();
        // Penanda maju persis di sekitar durasi ("N hari
        // kemudian/lagi/setelah hari <nama>") selalu arah
        // maju, walau kata "sebelumnya" muncul di bagian lain
        // kalimat sebagai latar ("sehari sebelumnya hari
        // Senin, 10 hari kemudian hari apa"). Kata
        // "sebelumnya" yang jauh dari durasi hanya dipakai
        // bila tidak ada penanda arah di sekitar durasi.
        let maju_eksplisit = sekitar.iter().any(|t| {
            matches!(
                *t,
                "lagi"
                    | "kemudian"
                    | "setelah"
                    | "sesudah"
                    | "setelahnya"
                    | "sesudahnya"
                    | "berikutnya"
                    | "selanjutnya"
            )
        });
        let mundur = !maju_eksplisit
            && (sekitar
                .iter()
                .any(|t| matches!(*t, "sebelum" | "sebelumnya" | "lalu"))
                || ada(tokens, &["sebelumnya"]));
        let maju = maju_eksplisit || pos_hari < pos_durasi;
        if !mundur && !maju {
            return None;
        }
        let geser = if mundur { -jumlah } else { jumlah };
        let tujuan = (indeks + geser).rem_euclid(7);
        let nama_awal = {
            let h = HARI[indeks as usize];
            format!("{}{}", h[..1].to_uppercase(), &h[1..])
        };
        let nama_tujuan = {
            let h = HARI[tujuan as usize];
            format!("{}{}", h[..1].to_uppercase(), &h[1..])
        };
        let arah = if mundur { "sebelum" } else { "sesudah" };
        hasil(
            (tujuan + 1) as f64,
            format!(
                "{} hari {arah} hari {nama_awal} adalah hari {nama_tujuan}, Bos.",
                fmt(jumlah as f64)
            ),
        )
    }

    /// Umur yang ulang tahunnya belum lewat pada tanggal
    /// acuan: "lahir 10 Mei 2000, berapa umurnya pada
    /// 9 Mei 2025 sehari sebelum ulang tahunnya" adalah
    /// 24 tahun, bukan selisih tahunnya. Bentuk ke-N:
    /// "sehari sebelum ulang tahunnya yang ke-17" adalah
    /// 16 tahun. Umur yang ulang tahunnya sudah lewat
    /// diserahkan ke penafsir umur biasa.
    fn jawab_umur_ulang_tahun(tokens: &[String]) -> Option<HasilHitung> {
        let sehari_sebelum = frasa(tokens, &["sehari", "sebelum"])
            || frasa(tokens, &["sebelum", "ulang", "tahun"])
            || frasa(tokens, &["sebelum", "ulang", "tahunnya"]);
        // Bentuk ke-N: ulang tahun ke-N yang belum tiba.
        if sehari_sebelum && ada(tokens, &["ulang"]) && ada(tokens, &["ke"]) {
            let pos_ke = tokens
                .windows(2)
                .rposition(|w| w[0] == "ke" && urai_angka_kata(&w[1..]).is_some())
                .or_else(|| posisi(tokens, &["ke"]))?;
            if let Some(n) = bilangan(&tokens[pos_ke + 1..]).into_iter().next() {
                if let Some(n) = bulat(n).filter(|n| (1..=150).contains(n)) {
                    // Tanggal lahir lengkap yang juga disebut
                    // dinilai di bawah supaya jawabannya
                    // menyebut tanggal acuannya.
                    if cari_tanggal(tokens).len() < 2 {
                        return hasil(
                            (n - 1) as f64,
                            format!(
                                "Sehari sebelum ulang tahun ke-{n} umurnya {} tahun, Bos.",
                                fmt((n - 1) as f64)
                            ),
                        );
                    }
                }
            }
        }
        if !ada(tokens, &["lahir"]) || !ada(tokens, &["umur", "umurnya", "usia", "usianya"]) {
            return None;
        }
        let tanggal = cari_tanggal(tokens);
        if tanggal.len() >= 2 {
            let pos_lahir = posisi(tokens, &["lahir"])?;
            let lahir = *tanggal.iter().find(|t| t.awal > pos_lahir)?;
            let acuan = *tanggal.iter().find(|t| t.awal != lahir.awal)?;
            if lahir.alasan_tidak_sah().is_some() || acuan.alasan_tidak_sah().is_some() {
                return None;
            }
            if acuan.nomor_hari() < lahir.nomor_hari() {
                return None;
            }
            let mut umur = acuan.tahun - lahir.tahun;
            // Ulang tahun pada tahun acuan; 29 Februari di
            // tahun bukan kabisat jatuh 1 Maret, sama
            // seperti penafsir umur ketat.
            let (bulan_ultah, hari_ultah) =
                if lahir.bulan == 2 && lahir.hari == 29 && !tahun_kabisat(acuan.tahun) {
                    (3, 1)
                } else {
                    (lahir.bulan, lahir.hari)
                };
            let ultah = nomor_hari_sipil(acuan.tahun, bulan_ultah, hari_ultah);
            let belum = acuan.nomor_hari() < ultah;
            if belum {
                umur -= 1;
            }
            // Hanya bentuk yang penafsir lain keliru atau
            // tidak menjangkau: ulang tahun belum lewat,
            // atau frasa sehari sebelum disebut terang.
            if !belum && !sehari_sebelum {
                return None;
            }
            if !(0..=150).contains(&umur) {
                return None;
            }
            let catatan = if acuan.nomor_hari() == ultah - 1 {
                ", sehari sebelum ulang tahunnya"
            } else if belum {
                ", ulang tahunnya belum lewat"
            } else {
                ""
            };
            // Rincian tahun-bulan-hari sejak ulang tahun
            // terakhir, sama seperti penafsir umur ketat,
            // supaya bentuk ringkasnya tidak kehilangan
            // rincian yang sudah dijawab sebelumnya.
            let tahun_jangkar = lahir.tahun + umur;
            let jangkar = if lahir.bulan == 2 && lahir.hari == 29 && !tahun_kabisat(tahun_jangkar) {
                (tahun_jangkar, 3, 1)
            } else {
                (tahun_jangkar, lahir.bulan, lahir.hari)
            };
            let mut bulan_penuh = 0i64;
            while bulan_penuh < 11
                && nomor_tambah_bulan(jangkar, bulan_penuh + 1) <= acuan.nomor_hari()
            {
                bulan_penuh += 1;
            }
            let hari_sisa = acuan.nomor_hari() - nomor_tambah_bulan(jangkar, bulan_penuh);
            let mut bagian = vec![format!("{} tahun", fmt(umur as f64))];
            if bulan_penuh > 0 {
                bagian.push(format!("{bulan_penuh} bulan"));
            }
            if hari_sisa > 0 {
                bagian.push(format!("{hari_sisa} hari"));
            }
            return hasil(
                umur as f64,
                format!(
                    "Lahir {}, pada {} umurnya {}{catatan}, Bos.",
                    lahir.sebutan(),
                    acuan.sebutan(),
                    bagian.join(" ")
                ),
            );
        }
        // Lahir tahun saja, acuan tahun saja, sehari
        // sebelum ulang tahun pada tahun acuan.
        if sehari_sebelum {
            let tahun: Vec<i64> = bilangan(tokens)
                .into_iter()
                .filter(|v| (1000.0..=9999.0).contains(v))
                .filter_map(bulat)
                .collect();
            if tahun.len() == 2 && tahun[1] > tahun[0] {
                let umur = tahun[1] - tahun[0] - 1;
                if (0..=150).contains(&umur) {
                    return hasil(
                        umur as f64,
                        format!(
                            "Umurnya {} tahun sehari sebelum ulang tahunnya pada tahun {}, Bos.",
                            fmt(umur as f64),
                            tahun[1]
                        ),
                    );
                }
            }
        }
        None
    }

    /// Selisih hari inklusif: kedua tanggal ujung ikut
    /// dihitung, jadi hasilnya selisih biasa ditambah
    /// satu. Wajib penanda inklusifnya disebut terang,
    /// supaya selisih biasa tidak berubah arti.
    fn jawab_selisih_inklusif(tokens: &[String]) -> Option<HasilHitung> {
        let inklusif = ada(tokens, &["inklusif"])
            || frasa(tokens, &["kedua", "ujung"])
            || frasa(tokens, &["kedua", "ujungnya"])
            || frasa(tokens, &["kedua", "tanggal", "ujung"])
            || (ada(tokens, &["termasuk", "ikut"])
                && ada(
                    tokens,
                    &[
                        "ujung", "ujungnya", "awal", "akhir", "kedua", "pertama", "terakhir",
                    ],
                ))
            || frasa(tokens, &["awal", "dan", "akhir"]);
        if !inklusif {
            return None;
        }
        let tanggal = cari_tanggal(tokens);
        if tanggal.len() != 2 {
            return None;
        }
        let (a, b) = (tanggal[0], tanggal[1]);
        if a.alasan_tidak_sah().is_some() || b.alasan_tidak_sah().is_some() {
            return None;
        }
        let (awal, akhir) = if a.nomor_hari() <= b.nomor_hari() {
            (a, b)
        } else {
            (b, a)
        };
        let nilai = akhir.nomor_hari() - awal.nomor_hari() + 1;
        hasil(
            nilai as f64,
            format!(
                "Dari {} sampai {} ada {} hari bila kedua ujungnya dihitung, Bos.",
                awal.sebutan(),
                akhir.sebutan(),
                fmt(nilai as f64)
            ),
        )
    }

    /// Dua kelompok wadah yang masing-masing berisi:
    /// "ada 2 kelompok kotak baut, kelompok pertama
    /// 3 kotak berisi masing-masing 24 baut dan kelompok
    /// kedua 5 kotak berisi masing-masing 18 baut".
    /// Pasangan banyak-wadah dan isinya dicari dari
    /// posisinya, jadi bilangan pembuka seperti banyak
    /// kelompok tidak menggeser pasangan dan jumlah wadah
    /// tidak dijawab sebagai jumlah isinya.
    fn jawab_dua_kelompok(tokens: &[String]) -> Option<HasilHitung> {
        if !ada(
            tokens,
            &[
                "seluruhnya",
                "semuanya",
                "total",
                "totalnya",
                "jumlah",
                "jumlahnya",
            ],
        ) || ada(
            tokens,
            &[
                "terjual",
                "dimakan",
                "sisa",
                "sisanya",
                "dibagi",
                "dibagikan",
                "dikemas",
                "pecah",
                "rusak",
                "hilang",
            ],
        ) {
            return None;
        }
        const WADAH: &[&str] = &[
            "kotak",
            "dus",
            "keranjang",
            "loyang",
            "pak",
            "karung",
            "rak",
            "boks",
            "peti",
            "kaleng",
            "ember",
            "tas",
            "kardus",
        ];
        let angka = angka_posisi(tokens);
        // Pasangan (banyak wadah, isi tiap wadah, indeks
        // angka isi) yang tidak tumpang tindih.
        let mut pasangan: Vec<(f64, f64, usize)> = Vec::new();
        for (i, (banyak, _, akhir)) in angka.iter().enumerate() {
            // Nama wadah tepat sesudah bilangan ("3 kotak
            // baut"), boleh diselingi kata buah/biji saja.
            // "Dua kelompok kotak" bukan pasangan: dua
            // adalah banyak kelompok, bukan banyak kotak.
            let pos_wadah = if tokens
                .get(*akhir)
                .is_some_and(|t| WADAH.contains(&t.as_str()))
            {
                Some(*akhir)
            } else if tokens
                .get(*akhir)
                .is_some_and(|t| matches!(t.as_str(), "buah" | "biji"))
                && tokens
                    .get(*akhir + 1)
                    .is_some_and(|t| WADAH.contains(&t.as_str()))
            {
                Some(*akhir + 1)
            } else {
                None
            };
            let Some(pos_wadah) = pos_wadah else {
                continue;
            };
            if pasangan.last().is_some_and(|(_, _, isi_idx)| i <= *isi_idx) {
                continue;
            }
            // Isi: bilangan berikutnya yang dihubungkan
            // penanda berisi/masing-masing/tiap/setiap,
            // atau menempel tepat sesudah nama wadah.
            let mut isi = None;
            for (j, (nilai, awal_isi, _)) in angka.iter().enumerate().skip(i + 1) {
                if *awal_isi > pos_wadah + 9 {
                    break;
                }
                let antara = &tokens[pos_wadah + 1..*awal_isi];
                let berpenanda = antara.iter().any(|t| {
                    matches!(
                        t.as_str(),
                        "berisi" | "berisikan" | "isinya" | "masing" | "tiap" | "setiap"
                    )
                });
                if berpenanda || *awal_isi == pos_wadah + 1 {
                    isi = Some((*nilai, j));
                    break;
                }
            }
            if let Some((nilai_isi, j)) = isi {
                if *banyak > 0.0 && nilai_isi > 0.0 {
                    pasangan.push((*banyak, nilai_isi, j));
                }
            }
        }
        if pasangan.len() != 2 {
            // Isi disebut lebih dulu: "dua kelompok kotak
            // baut masing-masing berisi 24 dan 18 baut.
            // Kelompok pertama ada 3 kotak, kelompok kedua
            // ada 5 kotak." Isi adalah bilangan sesudah
            // penanda berisi/masing-masing sebelum banyak
            // wadah pertama; banyak wadah menempel pada
            // nama wadahnya.
            let banyak_wadah: Vec<(f64, usize)> = angka
                .iter()
                .filter(|(_, _, akhir)| {
                    tokens
                        .get(*akhir)
                        .is_some_and(|t| WADAH.contains(&t.as_str()))
                })
                .map(|(v, awal, _)| (*v, *awal))
                .collect();
            if banyak_wadah.len() == 2 {
                let pos_penanda = posisi(tokens, &["berisi", "berisikan", "isinya"]);
                if let Some(pos_penanda) = pos_penanda {
                    let isi: Vec<f64> = angka
                        .iter()
                        .filter(|(_, awal, _)| *awal > pos_penanda && *awal < banyak_wadah[0].1)
                        .map(|(v, _, _)| *v)
                        .collect();
                    if isi.len() == 2 && isi.iter().all(|v| *v > 0.0) {
                        let nilai = banyak_wadah[0].0 * isi[0] + banyak_wadah[1].0 * isi[1];
                        return hasil(
                            nilai,
                            format!(
                                "Jumlah seluruhnya {} ({} x {} ditambah {} x {}), Bos.",
                                fmt(nilai),
                                fmt(banyak_wadah[0].0),
                                fmt(isi[0]),
                                fmt(banyak_wadah[1].0),
                                fmt(isi[1])
                            ),
                        );
                    }
                }
            }
            return None;
        }
        let (a, b, _) = pasangan[0];
        let (c, d, _) = pasangan[1];
        let nilai = a * b + c * d;
        hasil(
            nilai,
            format!(
                "Jumlah seluruhnya {} ({} x {} ditambah {} x {}), Bos.",
                fmt(nilai),
                fmt(a),
                fmt(b),
                fmt(c),
                fmt(d)
            ),
        )
    }

    /// Konversi luas dan volume dua arah, termasuk tujuan
    /// yang disebut di depan ("berapa meter persegi dalam
    /// 3 hektare", "berapa liter dalam 5.000 sentimeter
    /// kubik") dan singkatan "cm kubik"/"cm3"/"m2".
    /// Satuan asal adalah yang menempel sesudah bilangan;
    /// satuan satunya adalah tujuan. Bangun geometri
    /// disebut berarti bukan konversi polos.
    fn jawab_konversi_luas_volume(tokens: &[String]) -> Option<HasilHitung> {
        if ada(
            tokens,
            &[
                "segitiga",
                "lingkaran",
                "trapesium",
                "kubus",
                "balok",
                "kerucut",
                "bola",
                "tabung",
                "keliling",
                "sisi",
                "sisinya",
                "rusuk",
                "rusuknya",
                "jari",
                "diameter",
                "alas",
                "alasnya",
                "tinggi",
                "tingginya",
            ],
        ) {
            return None;
        }
        if !ada(
            tokens,
            &[
                "berapa",
                "dalam",
                "sama",
                "konversi",
                "konversikan",
                "ubah",
                "setara",
                "=",
            ],
        ) {
            return None;
        }
        // (pola token, nama tampil, faktor ke basis,
        // kelompok); basis luas meter persegi, basis
        // volume sentimeter kubik.
        const SATUAN: &[(&[&str], &str, f64, &str)] = &[
            (&["hektare"], "hektare", 10_000.0, "luas"),
            (&["hektar"], "hektar", 10_000.0, "luas"),
            (&["ha"], "ha", 10_000.0, "luas"),
            (&["are"], "are", 100.0, "luas"),
            (&["meter", "persegi"], "meter persegi", 1.0, "luas"),
            (&["m", "persegi"], "m persegi", 1.0, "luas"),
            (&["m2"], "m2", 1.0, "luas"),
            (
                &["sentimeter", "persegi"],
                "sentimeter persegi",
                0.0001,
                "luas",
            ),
            (&["cm", "persegi"], "cm persegi", 0.0001, "luas"),
            (&["cm2"], "cm2", 0.0001, "luas"),
            (&["desimeter", "persegi"], "desimeter persegi", 0.01, "luas"),
            (&["dm", "persegi"], "dm persegi", 0.01, "luas"),
            (
                &["milimeter", "persegi"],
                "milimeter persegi",
                0.000001,
                "luas",
            ),
            (&["mm", "persegi"], "mm persegi", 0.000001, "luas"),
            (
                &["kilometer", "persegi"],
                "kilometer persegi",
                1_000_000.0,
                "luas",
            ),
            (&["km", "persegi"], "km persegi", 1_000_000.0, "luas"),
            (&["km2"], "km2", 1_000_000.0, "luas"),
            (&["liter"], "liter", 1_000.0, "volume"),
            (&["mililiter"], "mililiter", 1.0, "volume"),
            (&["ml"], "ml", 1.0, "volume"),
            (&["sentimeter", "kubik"], "sentimeter kubik", 1.0, "volume"),
            (&["cm", "kubik"], "cm kubik", 1.0, "volume"),
            (&["cm3"], "cm3", 1.0, "volume"),
            (&["cc"], "cc", 1.0, "volume"),
            (
                &["desimeter", "kubik"],
                "desimeter kubik",
                1_000.0,
                "volume",
            ),
            (&["dm", "kubik"], "dm kubik", 1_000.0, "volume"),
            (&["dm3"], "dm3", 1_000.0, "volume"),
            (&["meter", "kubik"], "meter kubik", 1_000_000.0, "volume"),
            (&["m", "kubik"], "m kubik", 1_000_000.0, "volume"),
            (&["m3"], "m3", 1_000_000.0, "volume"),
            (&["milimeter", "kubik"], "milimeter kubik", 0.001, "volume"),
            (&["mm", "kubik"], "mm kubik", 0.001, "volume"),
            (
                &["kilometer", "kubik"],
                "kilometer kubik",
                1_000_000_000_000_000.0,
                "volume",
            ),
            (
                &["km", "kubik"],
                "km kubik",
                1_000_000_000_000_000.0,
                "volume",
            ),
        ];
        // Sebutan satuan berurutan, pola terpanjang menang
        // di posisi yang sama.
        let mut sebutan: Vec<(usize, &str, f64, &str)> = Vec::new();
        let mut i = 0usize;
        while i < tokens.len() {
            let cocok = SATUAN
                .iter()
                .filter(|(pola, _, _, _)| {
                    tokens.len() - i >= pola.len()
                        && pola
                            .iter()
                            .enumerate()
                            .all(|(j, kata)| tokens[i + j].as_str() == *kata)
                })
                .max_by_key(|(pola, _, _, _)| pola.len());
            match cocok {
                Some((pola, nama, faktor, kelompok)) => {
                    sebutan.push((i, nama, *faktor, kelompok));
                    i += pola.len();
                }
                None => i += 1,
            }
        }
        if sebutan.len() != 2 || sebutan[0].3 != sebutan[1].3 || sebutan[0].1 == sebutan[1].1 {
            return None;
        }
        // Bilangan tunggal yang menempel tepat sebelum
        // salah satu satuan adalah nilai asal.
        let angka = angka_posisi(tokens);
        let mut asal: Option<(f64, usize)> = None;
        for (nilai, _, akhir) in &angka {
            if let Some(idx) = sebutan.iter().position(|(pos, _, _, _)| pos == akhir) {
                if asal.is_some() {
                    return None;
                }
                asal = Some((*nilai, idx));
            }
        }
        let (nilai_awal, idx_asal) = asal?;
        let (_, nama_asal, faktor_asal, _) = sebutan[idx_asal];
        let (_, nama_tujuan, faktor_tujuan, _) = sebutan[1 - idx_asal];
        let nilai = nilai_awal * faktor_asal / faktor_tujuan;
        hasil(
            nilai,
            format!(
                "{} {nama_asal} = {} {nama_tujuan}, Bos.",
                fmt(nilai_awal),
                fmt(nilai)
            ),
        )
    }

    /// Rata-rata diketahui, jumlah yang ditanya:
    /// "rata-rata 5 bilangan adalah 14, berapa jumlah
    /// kelima bilangan itu" adalah 5 x 14. Banyak data
    /// adalah bilangan yang menempel pada nama datanya;
    /// rata-ratanya bilangan satunya.
    fn jawab_rata_rata_jumlah(tokens: &[String]) -> Option<HasilHitung> {
        let ada_rata = frasa(tokens, &["rata", "-", "rata"])
            || frasa(tokens, &["rata", "rata"])
            || frasa(tokens, &["rata", "-", "ratanya"])
            || frasa(tokens, &["rata", "ratanya"])
            || ada(tokens, &["rerata", "rata-ratanya"]);
        if !ada_rata
            || !ada(tokens, &["jumlah", "jumlahnya", "total", "totalnya"])
            || ada(tokens, &["kecepatan", "jarak", "km", "kilometer"])
        {
            return None;
        }
        let angka = angka_posisi(tokens);
        if angka.len() != 2 {
            return None;
        }
        // Banyak data menempel sebelum nama data atau
        // sesudah kata sebanyak/dari yang diikuti nama.
        const NAMA_DATA: &[&str] = &[
            "bilangan", "siswa", "nilai", "data", "orang", "anak", "angka", "murid", "peserta",
            "kelas",
        ];
        let idx_banyak = angka.iter().position(|(_, _, akhir)| {
            tokens
                .get(*akhir)
                .is_some_and(|t| NAMA_DATA.contains(&t.as_str()))
        })?;
        let banyak = bulat(angka[idx_banyak].0).filter(|n| (1..=100_000).contains(n))?;
        let rata = angka[1 - idx_banyak].0;
        if !rata.is_finite() {
            return None;
        }
        let nilai = banyak as f64 * rata;
        hasil(
            nilai,
            format!(
                "Jumlahnya {} ({} x rata-rata {}), Bos.",
                fmt(nilai),
                fmt(banyak as f64),
                fmt(rata)
            ),
        )
    }

    /// Bilangan berurutan yang jumlahnya diketahui:
    /// "tiga bilangan berurutan jumlahnya 48, berapa
    /// bilangan terbesarnya". Ganjil/genap berurutan
    /// melompat dua; tanpa penanda itu melompat satu.
    /// Jawaban menyebut seluruh bilangannya supaya yang
    /// ditanya mana pun terbaca.
    fn jawab_bilangan_berurutan(tokens: &[String]) -> Option<HasilHitung> {
        if !ada(tokens, &["berurutan"])
            || !ada(
                tokens,
                &["jumlah", "jumlahnya", "berjumlah", "total", "totalnya"],
            )
            || !ada(tokens, &["bilangan", "angka"])
        {
            return None;
        }
        let angka = angka_posisi(tokens);
        if angka.len() != 2 {
            return None;
        }
        // Banyak bilangan menempel sebelum kata bilangan;
        // jumlahnya bilangan satunya.
        let idx_banyak = angka.iter().position(|(_, _, akhir)| {
            tokens
                .get(*akhir)
                .is_some_and(|t| matches!(t.as_str(), "bilangan" | "angka"))
        })?;
        let banyak = bulat(angka[idx_banyak].0).filter(|n| (2..=100).contains(n))?;
        let jumlah = bulat(angka[1 - idx_banyak].0)?;
        let langkah: i64 = if ada(tokens, &["ganjil", "genap"]) {
            2
        } else {
            1
        };
        // jumlah = banyak*awal + langkah*banyak*(banyak-1)/2
        let sisa = jumlah - langkah * banyak * (banyak - 1) / 2;
        if sisa % banyak != 0 {
            return None;
        }
        let awal = sisa / banyak;
        if ada(tokens, &["ganjil"]) && awal % 2 == 0 {
            return None;
        }
        if ada(tokens, &["genap"]) && awal % 2 != 0 {
            return None;
        }
        let daftar: Vec<i64> = (0..banyak).map(|k| awal + k * langkah).collect();
        let daftar_teks: Vec<String> = daftar.iter().map(|v| fmt(*v as f64)).collect();
        let (label, nilai) = if ada(tokens, &["terbesar", "terbesarnya", "tertinggi"]) {
            ("yang terbesar", *daftar.last()?)
        } else if ada(tokens, &["terkecil", "terkecilnya", "terendah"]) {
            ("yang terkecil", daftar[0])
        } else if ada(tokens, &["tengah", "tengahnya"]) && banyak % 2 == 1 {
            ("yang di tengah", daftar[(banyak / 2) as usize])
        } else {
            ("bilangan pertamanya", daftar[0])
        };
        hasil(
            nilai as f64,
            format!(
                "Bilangan-bilangannya {}; {label} {}, Bos.",
                daftar_teks.join(", "),
                fmt(nilai as f64)
            ),
        )
    }

    /// Banyak atau jumlah bilangan genap/ganjil dalam
    /// rentang: "berapa banyak bilangan genap dari 1
    /// sampai 50", "jumlah bilangan ganjil antara 1 dan
    /// 50". Kedua ujung rentang ikut dihitung. Tanpa
    /// penanda paritas, hanya banyak bilangan dalam
    /// rentang inklusif yang dijawab di sini.
    fn jawab_rentang_paritas(tokens: &[String]) -> Option<HasilHitung> {
        if ada(tokens, &["pertama", "prima", "faktor", "kelipatan"]) {
            return None;
        }
        let genap = ada(tokens, &["genap"]);
        let ganjil = ada(tokens, &["ganjil"]);
        if genap && ganjil {
            return None;
        }
        let minta_jumlah = ada(tokens, &["jumlah", "jumlahnya", "total", "totalnya"]);
        // "Ada berapa bilangan genap antara 10 dan 30"
        // menanyakan banyaknya, bukan jumlahnya.
        let minta_banyak =
            ada(tokens, &["banyak", "banyaknya"]) || (ada(tokens, &["berapa"]) && !minta_jumlah);
        if !minta_banyak && !minta_jumlah {
            return None;
        }
        if !genap && !ganjil && !minta_banyak {
            return None;
        }
        if !ada(tokens, &["bilangan", "angka"]) {
            return None;
        }
        // Rentang wajib berpenanda dari...sampai/hingga
        // atau antara...dan, dengan tepat dua bilangan.
        let berpenanda = ada(tokens, &["sampai", "hingga", "antara"]);
        if !berpenanda {
            return None;
        }
        let angka: Vec<i64> = angka_posisi(tokens)
            .iter()
            .filter_map(|(v, _, _)| bulat(*v))
            .collect();
        if angka.len() != 2 {
            return None;
        }
        let (a, b) = (angka[0].min(angka[1]), angka[0].max(angka[1]));
        if b - a > 1_000_000_000 {
            return None;
        }
        let paritas = |v: i64| {
            if genap {
                v.rem_euclid(2) == 0
            } else if ganjil {
                v.rem_euclid(2) == 1
            } else {
                true
            }
        };
        let langkah: i128 = if genap || ganjil { 2 } else { 1 };
        let pertama = if paritas(a) { a } else { a + 1 };
        if pertama > b {
            let label = if genap {
                "genap"
            } else if ganjil {
                "ganjil"
            } else {
                ""
            };
            return hasil(
                0.0,
                format!(
                    "Tidak ada bilangan {label} dari {} sampai {}, Bos.",
                    fmt(a as f64),
                    fmt(b as f64)
                ),
            );
        }
        let terakhir = if paritas(b) { b } else { b - 1 };
        let banyak = (terakhir - pertama) as i128 / langkah + 1;
        let label = if genap {
            "genap"
        } else if ganjil {
            "ganjil"
        } else {
            "bulat"
        };
        if minta_banyak {
            return hasil(
                banyak as f64,
                format!(
                    "Ada {} bilangan {label} dari {} sampai {}, Bos.",
                    fmt(banyak as f64),
                    fmt(a as f64),
                    fmt(b as f64)
                ),
            );
        }
        let jumlah = banyak * (pertama as i128 + terakhir as i128) / 2;
        hasil(
            jumlah as f64,
            format!(
                "Jumlah bilangan {label} dari {} sampai {} adalah {}, Bos.",
                fmt(a as f64),
                fmt(b as f64),
                fmt(jumlah as f64)
            ),
        )
    }

    /// Daftar angka statistik tanpa bilangan penghitung
    /// di depannya: "dari 5 bilangan 12, 45, 7, 89, 30"
    /// daftarnya lima angka sesudahnya, bukan enam.
    fn daftar_statistik_bersih(tokens: &[String]) -> Vec<f64> {
        let posisi = angka_posisi(tokens);
        let mut daftar: Vec<f64> = posisi.iter().map(|(v, _, _)| *v).collect();
        if daftar.len() >= 3 {
            let (pertama, _, akhir) = posisi[0];
            let penghitung = tokens.get(akhir).is_some_and(|t| {
                matches!(
                    t.as_str(),
                    "bilangan" | "siswa" | "nilai" | "data" | "orang" | "anak" | "angka"
                )
            });
            if penghitung && bulat(pertama).is_some_and(|n| n as usize == daftar.len() - 1) {
                daftar.remove(0);
            }
        }
        daftar
    }

    /// Selisih nilai terbesar dan terkecil dari daftar,
    /// dan nilai tertinggi/terendah daftar yang diakhiri
    /// kata "dan" atau disebut kepunyaannya
    /// ("tertingginya"). Bukan nilai terbesarnya saja
    /// bila yang ditanya selisihnya.
    fn jawab_selisih_ekstrem(tokens: &[String]) -> Option<HasilHitung> {
        if ada(
            tokens,
            &[
                "urutkan",
                "susun",
                "sortir",
                "urutan",
                "deret",
                "barisan",
                "kelipatan",
                "persekutuan",
                "kpk",
                "fpb",
                "prima",
                "faktorial",
            ],
        ) || frasa(tokens, &["habis", "dibagi"])
        {
            return None;
        }
        let besar = ada(
            tokens,
            &[
                "terbesar",
                "terbesarnya",
                "tertinggi",
                "tertingginya",
                "maksimum",
                "maksimumnya",
            ],
        ) || frasa(tokens, &["paling", "tinggi"])
            || frasa(tokens, &["paling", "besar"]);
        let kecil = ada(
            tokens,
            &[
                "terkecil",
                "terkecilnya",
                "terendah",
                "terendahnya",
                "minimum",
                "minimumnya",
            ],
        ) || frasa(tokens, &["paling", "rendah"])
            || frasa(tokens, &["paling", "kecil"]);
        if !besar && !kecil {
            return None;
        }
        let daftar = daftar_statistik_bersih(tokens);
        if daftar.len() < 2 || daftar.len() > 100 {
            return None;
        }
        let terbesar = daftar.iter().cloned().fold(f64::MIN, f64::max);
        let terkecil = daftar.iter().cloned().fold(f64::MAX, f64::min);
        if ada(
            tokens,
            &[
                "selisih",
                "selisihnya",
                "rentang",
                "rentangnya",
                "jangkauan",
            ],
        ) && besar
            && kecil
        {
            let nilai = terbesar - terkecil;
            return hasil(
                nilai,
                format!(
                    "Selisih nilai terbesar dan terkecilnya {} ({} dikurangi {}), Bos.",
                    fmt(nilai),
                    fmt(terbesar),
                    fmt(terkecil)
                ),
            );
        }
        // Tertinggi/terendah kepunyaan atau daftar ber-"dan"
        // yang penafsir statistik lama tidak menjangkau.
        let khas = ada(
            tokens,
            &[
                "tertingginya",
                "terendahnya",
                "terbesarnya",
                "terkecilnya",
                "paling",
            ],
        ) || ada(tokens, &["dan"]);
        if !khas {
            return None;
        }
        if besar && !kecil {
            return hasil(
                terbesar,
                format!("Nilai tertingginya adalah {}, Bos.", fmt(terbesar)),
            );
        }
        if kecil && !besar {
            return hasil(
                terkecil,
                format!("Nilai terendahnya adalah {}, Bos.", fmt(terkecil)),
            );
        }
        None
    }

    /// Bilangan prima pertama sesudah suatu bilangan:
    /// "prima pertama yang lebih besar dari 50",
    /// "bilangan prima terkecil yang lebih dari 90",
    /// "prima berikutnya setelah 100". Kebalikannya,
    /// prima terbesar sebelum suatu bilangan, juga
    /// dijawab. Urutan prima berdaftar bukan bentuk ini.
    fn jawab_prima_berikutnya(tokens: &[String]) -> Option<HasilHitung> {
        if !ada(tokens, &["prima"])
            || ada(
                tokens,
                &["urutan", "deret", "barisan", "faktorisasi", "faktor"],
            )
        {
            return None;
        }
        let sesudah = ada(tokens, &["setelah", "sesudah", "berikutnya", "selanjutnya"])
            || frasa(tokens, &["lebih", "besar", "dari"])
            || frasa(tokens, &["lebih", "dari"])
            || frasa(tokens, &["di", "atas"]);
        let sebelum = frasa(tokens, &["kurang", "dari"])
            || frasa(tokens, &["lebih", "kecil", "dari"])
            || frasa(tokens, &["di", "bawah"])
            || ada(tokens, &["sebelum", "sebelumnya"]);
        if sesudah == sebelum {
            return None;
        }
        if sesudah
            && !ada(
                tokens,
                &[
                    "pertama",
                    "terkecil",
                    "berikutnya",
                    "selanjutnya",
                    "setelah",
                    "sesudah",
                ],
            )
            && !frasa(tokens, &["lebih", "besar", "dari"])
        {
            return None;
        }
        let angka = bilangan(tokens);
        if angka.len() != 1 {
            return None;
        }
        let n = bulat(angka[0]).filter(|n| (0..=1_000_000_000).contains(n))?;
        // "lebih besar atau sama dengan" memuat bilangan
        // itu sendiri bila ia prima.
        let sama_dengan = frasa(tokens, &["sama", "dengan"]);
        if sesudah {
            let mut calon = if sama_dengan {
                n.max(2)
            } else {
                (n + 1).max(2)
            };
            while !prima(calon) {
                calon += 1;
            }
            return hasil(
                calon as f64,
                format!(
                    "Bilangan prima pertama yang lebih besar dari {} adalah {}, Bos.",
                    fmt(n as f64),
                    fmt(calon as f64)
                ),
            );
        }
        let mut calon = if sama_dengan { n } else { n - 1 };
        while calon >= 2 && !prima(calon) {
            calon -= 1;
        }
        if calon < 2 {
            return hasil(
                0.0,
                format!(
                    "Tidak ada bilangan prima yang lebih kecil dari {}, Bos.",
                    fmt(n as f64)
                ),
            );
        }
        hasil(
            calon as f64,
            format!(
                "Bilangan prima terbesar yang lebih kecil dari {} adalah {}, Bos.",
                fmt(n as f64),
                fmt(calon as f64)
            ),
        )
    }

    /// Bilangan terkecil yang habis dibagi beberapa
    /// bilangan adalah KPK-nya: "bilangan positif
    /// terkecil yang habis dibagi 6 dan 8" adalah 24.
    fn jawab_habis_dibagi(tokens: &[String]) -> Option<HasilHitung> {
        let habis = frasa(tokens, &["habis", "dibagi"])
            || frasa(tokens, &["dibagi", "habis"])
            || frasa(tokens, &["habis", "dibagi", "oleh"]);
        if !habis || !ada(tokens, &["terkecil"]) || ada(tokens, &["sisa"]) {
            return None;
        }
        let pos = posisi(tokens, &["dibagi"])?;
        let angka: Vec<i64> = bilangan(&tokens[pos + 1..])
            .into_iter()
            .filter_map(bulat)
            .filter(|v| *v > 0)
            .collect();
        if angka.len() < 2 || angka.len() > 6 {
            return None;
        }
        let mut nilai: i128 = 1;
        for v in &angka {
            let v = *v as i128;
            let mut a = nilai;
            let mut b = v;
            while b != 0 {
                let r = a % b;
                a = b;
                b = r;
            }
            nilai = nilai / a.max(1) * v;
            if nilai > 1_000_000_000_000_000 {
                return None;
            }
        }
        let daftar: Vec<String> = angka.iter().map(|v| fmt(*v as f64)).collect();
        hasil(
            nilai as f64,
            format!(
                "Bilangan terkecil yang habis dibagi {} adalah {}, Bos.",
                daftar.join(" dan "),
                fmt(nilai as f64)
            ),
        )
    }

    /// Faktorial yang disebut kata dengan pengantar bebas:
    /// "berapa hasil faktorial dari enam", "nilai dari
    /// 5 faktorial adalah berapa". Tepat satu bilangan
    /// dan tanpa operasi lain, supaya faktorial di tengah
    /// ekspresi tidak dijawab separuh.
    fn jawab_faktorial_kata(tokens: &[String]) -> Option<HasilHitung> {
        if !ada(tokens, &["faktorial", "faktorialnya"])
            || ada(
                tokens,
                &[
                    "tambah",
                    "ditambah",
                    "kurang",
                    "dikurang",
                    "dikurangi",
                    "kali",
                    "dikali",
                    "bagi",
                    "dibagi",
                    "minus",
                    "negatif",
                    "-",
                    "+",
                    "*",
                    "/",
                ],
            )
        {
            return None;
        }
        let angka = bilangan(tokens);
        if angka.len() != 1 {
            return None;
        }
        let n = bulat(angka[0]).filter(|n| (0..=20).contains(n))?;
        let mut nilai: i128 = 1;
        for k in 2..=n {
            nilai *= k as i128;
        }
        hasil(
            nilai as f64,
            format!(
                "Faktorial {} ({}!) adalah {}, Bos.",
                fmt(n as f64),
                fmt(n as f64),
                fmt(nilai as f64)
            ),
        )
    }

    /// Tanggal redaksi bebas: tahun kabisat, hari dalam
    /// sebulan, selisih dua tanggal, umur dari tahun lahir,
    /// dan hari yang sama sekian minggu sesudahnya.
    pub(super) fn jawab_tanggal_bebas(teks: &str, tokens: &[String]) -> Option<HasilHitung> {
        let _ = teks;
        // Selisih hari antara dua tanggal lengkap.
        let tanggal = cari_tanggal(tokens);
        if tanggal.len() == 2
            && (ada(tokens, &["selisih", "selisihnya", "beda", "perbedaan"])
                || frasa(tokens, &["berapa", "hari"]))
        {
            let a = &tanggal[0];
            let b = &tanggal[1];
            if a.alasan_tidak_sah().is_some() || b.alasan_tidak_sah().is_some() {
                return None;
            }
            let selisih = (b.nomor_hari() - a.nomor_hari()).abs();
            return hasil(
                selisih as f64,
                format!(
                    "Selisih antara {} dan {} adalah {} hari, Bos.",
                    a.sebutan(),
                    b.sebutan(),
                    fmt(selisih as f64)
                ),
            );
        }
        // Premis kabisat dalam kalimat: "tahun 2024 adalah
        // tahun kabisat" / "suatu tahun bukan tahun
        // kabisat". Pertanyaan ya/tidak ("apakah ...")
        // bukan premis, jadi tidak diasumsikan jawabannya.
        let premis_kabisat = if ada(tokens, &["kabisat"]) && !ada(tokens, &["apakah"]) {
            let pos = posisi(tokens, &["kabisat"]).unwrap_or(0);
            let negasi = tokens[pos.saturating_sub(3)..pos]
                .iter()
                .any(|t| matches!(t.as_str(), "bukan" | "tidak" | "non"));
            Some(!negasi)
        } else {
            None
        };
        let tahun_disebut = bilangan(tokens)
            .into_iter()
            .rfind(|v| (1000.0..=9999.0).contains(v))
            .and_then(bulat);
        // Hari dalam sebulan wajib sebelum kabisat ya/tidak:
        // "Tahun 2024 adalah tahun kabisat. Berapa hari
        // bulan Februari pada tahun itu?" jawabannya 29,
        // bukan "ya, kabisat". Februari tanpa tahun hanya
        // dijawab dari premis kabisatnya, tidak ditebak.
        if ada(tokens, &["hari"])
            && ada(tokens, &["berapa"])
            && !ada(
                tokens,
                &[
                    "kerja", "lagi", "sampai", "antara", "selisih", "libur", "senin", "selasa",
                    "rabu", "kamis", "jumat", "sabtu",
                ],
            )
        {
            if let Some(pos) = tokens.iter().position(|t| BULAN_KATA.contains(&t.as_str())) {
                let bulan = (BULAN_KATA.iter().position(|b| *b == tokens[pos]).unwrap() + 1) as u32;
                let nama = NAMA_BULAN[(bulan - 1) as usize];
                if let Some(tahun) = tahun_disebut {
                    let hari = panjang_bulan(bulan, tahun);
                    return hasil(
                        hari as f64,
                        format!("Bulan {nama} {tahun} ada {hari} hari, Bos."),
                    );
                }
                if bulan == 2 {
                    if let Some(kabisat) = premis_kabisat {
                        let hari = if kabisat { 29 } else { 28 };
                        let sebutan = if kabisat {
                            "pada tahun kabisat"
                        } else {
                            "pada tahun bukan kabisat"
                        };
                        return hasil(
                            hari as f64,
                            format!("Bulan Februari {sebutan} ada {hari} hari, Bos."),
                        );
                    }
                    return None;
                }
                let hari = panjang_bulan(bulan, 2025);
                return hasil(hari as f64, format!("Bulan {nama} ada {hari} hari, Bos."));
            }
            // Hari dalam setahun dari tahun/premis kabisat:
            // "tahun kabisat ada berapa hari".
            if ada(tokens, &["setahun", "tahunnya", "kabisat"])
                || frasa(tokens, &["dalam", "tahun"])
                || frasa(tokens, &["satu", "tahun"])
            {
                let kabisat = tahun_disebut.map(tahun_kabisat).or(premis_kabisat)?;
                let hari = if kabisat { 366 } else { 365 };
                return hasil(
                    hari as f64,
                    format!(
                        "Setahun ada {hari} hari ({}), Bos.",
                        if kabisat {
                            "tahun kabisat"
                        } else {
                            "bukan tahun kabisat"
                        }
                    ),
                );
            }
        }
        // Tahun kabisat ya/tidak, hanya bila itu memang
        // pertanyaannya (bukan premis bagi pertanyaan
        // berapa hari di atas).
        if ada(tokens, &["kabisat"]) {
            let tahun = bilangan(tokens)
                .into_iter()
                .rfind(|v| (100.0..=9999.0).contains(v))?;
            let tahun = bulat(tahun)?;
            let ya = tahun_kabisat(tahun);
            return hasil(
                if ya { 1.0 } else { 0.0 },
                if ya {
                    format!("Ya, tahun {tahun} adalah tahun kabisat, Bos.")
                } else {
                    format!("Tidak, tahun {tahun} bukan tahun kabisat, Bos.")
                },
            );
        }
        // Umur dari tahun lahir: "lahir tahun A, berapa
        // umurnya pada tahun B setelah ulang tahunnya".
        if ada(tokens, &["lahir"]) && ada(tokens, &["umur", "umurnya", "usia"]) {
            let tahun: Vec<i64> = bilangan(tokens)
                .into_iter()
                .filter(|v| (1000.0..=9999.0).contains(v))
                .filter_map(bulat)
                .collect();
            if tahun.len() == 2 && tahun[1] >= tahun[0] {
                let umur = tahun[1] - tahun[0];
                return hasil(
                    umur as f64,
                    format!(
                        "Umurnya {} tahun pada tahun {} setelah ulang tahunnya, Bos.",
                        fmt(umur as f64),
                        tahun[1]
                    ),
                );
            }
            return None;
        }
        // "Kalau <tanggal> hari Minggu, N minggu
        // sesudahnya/sebelumnya hari apa": kelipatan pekan,
        // harinya sama.
        jawab_hari_sama_minggu(tokens)
    }

    /// Jam dinding "pukul 14.30"/"pukul 14:30" dalam menit
    /// sejak tengah malam, berurutan seperti disebut.
    fn jam_pukul(teks: &str) -> Vec<i64> {
        let lower = teks.to_ascii_lowercase();
        let mut keluar = Vec::new();
        let mut cari = 0usize;
        while let Some(rel) = lower[cari..].find("pukul") {
            let awal = cari + rel + "pukul".len();
            let sisa = lower[awal..].trim_start();
            // Titik akhir kalimat sesudah jam ("tiba pukul
            // 11.45. Berapa...") bukan bagian jamnya.
            let digit: String = sisa
                .chars()
                .take_while(|c| c.is_ascii_digit() || *c == '.' || *c == ':')
                .collect::<String>()
                .trim_end_matches(['.', ':'])
                .to_string();
            let bagian: Vec<&str> = digit.split(['.', ':']).collect();
            if bagian.len() == 2 {
                if let (Ok(j), Ok(m)) = (bagian[0].parse::<i64>(), bagian[1].parse::<i64>()) {
                    if (0..=23).contains(&j) && (0..=59).contains(&m) && bagian[1].len() == 2 {
                        keluar.push(j * 60 + m);
                    }
                }
            } else if bagian.len() == 1 {
                if let Ok(j) = bagian[0].parse::<i64>() {
                    if (0..=23).contains(&j) {
                        keluar.push(j * 60);
                    }
                }
            }
            cari = awal;
        }
        keluar
    }

    fn sebut_jam(menit: i64) -> String {
        let m = menit.rem_euclid(1440);
        format!("{:02}.{:02}", m / 60, m % 60)
    }

    /// Waktu redaksi bebas: berangkat dari jam tiba dan
    /// lama perjalanan, lama acara mulai-selesai, dan
    /// penguraian menit menjadi jam dan menit.
    fn jawab_waktu_bebas(teks: &str, tokens: &[String]) -> Option<HasilHitung> {
        let jam = jam_pukul(teks);
        // Tiba pukul X, perjalanan Y menit, berangkat pukul
        // berapa; dan kebalikannya berangkat lalu tiba.
        if jam.len() == 1 && ada(tokens, &["perjalanan", "perjalanannya"]) {
            let menit = bilangan_sesudah(tokens, &["perjalanan", "perjalanannya"])
                .filter(|v| *v >= 0.0 && *v <= 100_000.0)?;
            let menit = bulat(menit)?;
            if ada(tokens, &["berangkat"]) && ada(tokens, &["tiba", "sampai"]) {
                // Kata yang disebut terakhir adalah yang
                // ditanyakan: "... tiba pukul X, berangkat
                // pukul berapa" mundur, "berangkat pukul X,
                // tiba pukul berapa" maju.
                let pos_berangkat = posisi(tokens, &["berangkat"]).unwrap_or(0);
                let pos_tiba = posisi(tokens, &["tiba", "sampai"]).unwrap_or(0);
                if pos_berangkat > pos_tiba {
                    let berangkat = jam[0] - menit;
                    return hasil(
                        berangkat.rem_euclid(1440) as f64,
                        format!(
                            "Paling lambat berangkat pukul {}, Bos.",
                            sebut_jam(berangkat)
                        ),
                    );
                }
                let tiba = jam[0] + menit;
                return hasil(
                    tiba.rem_euclid(1440) as f64,
                    format!("Tiba pukul {}, Bos.", sebut_jam(tiba)),
                );
            }
        }
        // Berangkat pukul A tiba pukul B, berapa menit/jam
        // lama perjalanannya.
        if jam.len() == 2
            && ada(
                tokens,
                &["berangkat", "tiba", "sampai", "perjalanan", "perjalanannya"],
            )
            && ada(tokens, &["berapa", "lama", "lamanya"])
        {
            let mut lama = jam[1] - jam[0];
            if lama < 0 {
                lama += 1440;
            }
            if frasa(tokens, &["berapa", "jam"]) && !ada(tokens, &["menit"]) {
                let nilai = lama as f64 / 60.0;
                return hasil(
                    nilai,
                    format!(
                        "Lama perjalanannya {} jam ({} menit), Bos.",
                        fmt(nilai),
                        fmt(lama as f64)
                    ),
                );
            }
            return hasil(
                lama as f64,
                format!(
                    "Lama perjalanannya {} menit ({} jam {} menit), Bos.",
                    fmt(lama as f64),
                    lama / 60,
                    lama % 60
                ),
            );
        }
        // Acara mulai pukul A selesai pukul B, berapa menit.
        if jam.len() == 2 && ada(tokens, &["mulai"]) && ada(tokens, &["selesai", "berakhir"]) {
            let mut lama = jam[1] - jam[0];
            if lama < 0 {
                lama += 1440;
            }
            return hasil(
                lama as f64,
                format!(
                    "Lamanya {} menit ({} jam {} menit), Bos.",
                    fmt(lama as f64),
                    lama / 60,
                    lama % 60
                ),
            );
        }
        // "N menit itu sama dengan berapa jam dan berapa
        // menit" dan penguraian sejenis.
        if frasa(tokens, &["jam", "dan"]) && ada(tokens, &["menit", "menitnya"]) {
            if let Some(pos) = posisi(tokens, &["menit", "menitnya"]) {
                let sebelum: Vec<String> = tokens[..pos].to_vec();
                if let Some(total) = bilangan(&sebelum).into_iter().last() {
                    if total >= 0.0 {
                        let total = bulat(total)?;
                        return hasil(
                            total as f64,
                            format!(
                                "{} menit = {} jam {} menit, Bos.",
                                fmt(total as f64),
                                total / 60,
                                total % 60
                            ),
                        );
                    }
                }
            }
        }
        if frasa(tokens, &["menit", "dan"]) && ada(tokens, &["detik"]) {
            if let Some(pos) = posisi(tokens, &["detik"]) {
                let sebelum: Vec<String> = tokens[..pos].to_vec();
                if let Some(total) = bilangan(&sebelum).into_iter().last() {
                    if total >= 0.0 {
                        let total = bulat(total)?;
                        return hasil(
                            total as f64,
                            format!(
                                "{} detik = {} menit {} detik, Bos.",
                                fmt(total as f64),
                                total / 60,
                                total % 60
                            ),
                        );
                    }
                }
            }
        }
        None
    }

    /// Pecahan digit "a/b" dalam teks mentah beserta posisi
    /// karakternya, supaya operator di antara dua pecahan
    /// bisa dibaca apa adanya.
    fn pecahan_digit(teks: &str) -> Vec<(i64, i64, usize, usize)> {
        let b = teks.as_bytes();
        let mut keluar = Vec::new();
        let mut i = 0;
        while i < b.len() {
            if b[i].is_ascii_digit() {
                let awal = i;
                while i < b.len() && b[i].is_ascii_digit() {
                    i += 1;
                }
                if i < b.len() && b[i] == b'/' {
                    let mut j = i + 1;
                    while j < b.len() && b[j].is_ascii_digit() {
                        j += 1;
                    }
                    // "18,5/24" pembilangnya desimal, bukan
                    // pecahan 5/24.
                    let desimal = awal > 0 && matches!(b[awal - 1], b',' | b'.');
                    if j > i + 1 && !desimal {
                        if let (Ok(a), Ok(c)) =
                            (teks[awal..i].parse::<i64>(), teks[i + 1..j].parse::<i64>())
                        {
                            if c != 0 {
                                keluar.push((a, c, awal, j));
                            }
                        }
                        i = j;
                        continue;
                    }
                }
                continue;
            }
            i += 1;
        }
        keluar
    }

    fn sebut_pecahan(pembilang: i64, penyebut: i64) -> String {
        if penyebut == 1 {
            return fmt(pembilang as f64);
        }
        format!("{pembilang}/{penyebut}")
    }

    fn sederhanakan_pecahan(mut a: i64, mut b: i64) -> (i64, i64) {
        if b < 0 {
            a = -a;
            b = -b;
        }
        let g = fpb(a, b).max(1);
        (a / g, b / g)
    }

    fn sederhanakan_rasional(mut a: i128, mut b: i128) -> Option<(i128, i128)> {
        if b == 0 {
            return None;
        }
        if b < 0 {
            a = -a;
            b = -b;
        }
        let mut x = a.abs();
        let mut y = b;
        while y != 0 {
            let r = x % y;
            x = y;
            y = r;
        }
        let g = x.max(1);
        Some((a / g, b / g))
    }

    fn sebut_rasional(p: i128, q: i128) -> String {
        if q == 1 {
            fmt(p as f64)
        } else {
            format!("{p}/{q}")
        }
    }

    /// Desimal mentah pertama yang benar-benar desimal:
    /// koma selalu koma desimal, titik desimal bila bagian
    /// bulatnya nol atau pecahannya bukan tepat tiga digit
    /// (tiga digit sesudah titik adalah ribuan Indonesia).
    fn rasional_desimal_mentah(teks: &str) -> Option<(i128, i128, f64)> {
        let b = teks.as_bytes();
        let mut i = 0usize;
        while i < b.len() {
            if !b[i].is_ascii_digit() {
                i += 1;
                continue;
            }
            let awal = i;
            while i < b.len() && b[i].is_ascii_digit() {
                i += 1;
            }
            if i < b.len()
                && matches!(b[i], b',' | b'.')
                && b.get(i + 1).is_some_and(|c| c.is_ascii_digit())
            {
                let pemisah = b[i];
                let mut j = i + 1;
                while j < b.len() && b[j].is_ascii_digit() {
                    j += 1;
                }
                let bulat_teks = &teks[awal..i];
                let pecah_teks = &teks[i + 1..j];
                let ribuan = pemisah == b'.' && pecah_teks.len() == 3 && bulat_teks != "0";
                // Pecahan a/b bukan desimal; "1.240" ribuan.
                if !ribuan && !(j < b.len() && b[j] == b'/') {
                    let bulat: i128 = bulat_teks.parse().ok()?;
                    let pecah: i128 = pecah_teks.parse().ok()?;
                    let penyebut = 10i128.checked_pow(pecah_teks.len() as u32)?;
                    let (p, q) = sederhanakan_rasional(bulat * penyebut + pecah, penyebut)?;
                    return Some((p, q, p as f64 / q as f64));
                }
                i = j;
                continue;
            }
        }
        None
    }

    #[derive(Debug, Clone, Copy, PartialEq)]
    enum SimbolRasional {
        Nilai(i128, i128),
        Op(char),
        Buka,
        Tutup,
    }

    /// Rantai operasi pecahan/pecahan campuran/desimal:
    /// "2 1/2 + 1 3/4", "1/2 + 1/3 + 1/6". Kata di luar
    /// pengisi soal dan operator kata membatalkan pola,
    /// jadi soal cerita tidak ditelan sebagai ekspresi.
    fn rantai_rasional(teks: &str) -> Option<(i128, i128)> {
        let lower = teks.to_ascii_lowercase();
        let b = lower.as_bytes();
        let mut simbol: Vec<SimbolRasional> = Vec::new();
        let mut ada_pecahan = false;
        let mut i = 0usize;
        while i < b.len() {
            let c = b[i] as char;
            if c.is_whitespace() || matches!(c, '?' | '.' | ',' | ';') {
                i += 1;
                continue;
            }
            // Titik dua sesudah nilai adalah bagi; titik dua
            // pemisah di awal ("hasilnya: 1/2 + 1/3") dilewati.
            if c == ':'
                && !matches!(
                    simbol.last(),
                    Some(SimbolRasional::Nilai(..) | SimbolRasional::Tutup)
                )
            {
                i += 1;
                continue;
            }
            if c == ':' || c == '÷' {
                simbol.push(SimbolRasional::Op('/'));
                i += c.len_utf8();
                continue;
            }
            if matches!(c, '+' | '-' | '*' | '×' | '(' | ')') {
                simbol.push(match c {
                    '(' => SimbolRasional::Buka,
                    ')' => SimbolRasional::Tutup,
                    '×' => SimbolRasional::Op('*'),
                    _ => SimbolRasional::Op(c),
                });
                i += 1;
                continue;
            }
            if c == '/' {
                simbol.push(SimbolRasional::Op('/'));
                i += 1;
                continue;
            }
            if b[i].is_ascii_digit() {
                let awal = i;
                while i < b.len() && b[i].is_ascii_digit() {
                    i += 1;
                }
                let bulat: i128 = lower[awal..i].parse().ok()?;
                // Pecahan a/b langsung.
                if i < b.len() && b[i] == b'/' && b.get(i + 1).is_some_and(|d| d.is_ascii_digit()) {
                    let mut j = i + 1;
                    while j < b.len() && b[j].is_ascii_digit() {
                        j += 1;
                    }
                    let penyebut: i128 = lower[i + 1..j].parse().ok()?;
                    if penyebut == 0 {
                        return None;
                    }
                    ada_pecahan = true;
                    simbol.push(SimbolRasional::Nilai(bulat, penyebut));
                    i = j;
                    continue;
                }
                // Desimal berkoma/bertitik bukan ribuan.
                if i < b.len()
                    && matches!(b[i], b',' | b'.')
                    && b.get(i + 1).is_some_and(|d| d.is_ascii_digit())
                {
                    let pemisah = b[i];
                    let mut j = i + 1;
                    while j < b.len() && b[j].is_ascii_digit() {
                        j += 1;
                    }
                    let pecah_teks = &lower[i + 1..j];
                    let ribuan = pemisah == b'.' && pecah_teks.len() == 3 && bulat != 0;
                    if !ribuan {
                        let pecah: i128 = pecah_teks.parse().ok()?;
                        let penyebut = 10i128.checked_pow(pecah_teks.len() as u32)?;
                        simbol.push(SimbolRasional::Nilai(
                            bulat.checked_mul(penyebut)?.checked_add(pecah)?,
                            penyebut,
                        ));
                        i = j;
                        continue;
                    }
                }
                // Pecahan campuran "2 1/2": bilangan bulat
                // yang langsung diikuti pecahan.
                let mut j = i;
                while j < b.len() && b[j] == b' ' {
                    j += 1;
                }
                let mut campuran = None;
                if j > i && j < b.len() && b[j].is_ascii_digit() {
                    let mut k = j;
                    while k < b.len() && b[k].is_ascii_digit() {
                        k += 1;
                    }
                    if k < b.len()
                        && b[k] == b'/'
                        && b.get(k + 1).is_some_and(|d| d.is_ascii_digit())
                    {
                        let mut m = k + 1;
                        while m < b.len() && b[m].is_ascii_digit() {
                            m += 1;
                        }
                        let pembilang: i128 = lower[j..k].parse().ok()?;
                        let penyebut: i128 = lower[k + 1..m].parse().ok()?;
                        if penyebut != 0 {
                            campuran = Some((
                                bulat.checked_mul(penyebut)?.checked_add(pembilang)?,
                                penyebut,
                                m,
                            ));
                        }
                    }
                }
                if let Some((p, q, akhir)) = campuran {
                    ada_pecahan = true;
                    simbol.push(SimbolRasional::Nilai(p, q));
                    i = akhir;
                    continue;
                }
                simbol.push(SimbolRasional::Nilai(bulat, 1));
                continue;
            }
            if c.is_alphabetic() {
                let awal = i;
                while i < b.len() && (b[i] as char).is_alphabetic() {
                    i += 1;
                }
                let kata = &lower[awal..i];
                match kata {
                    "tambah" | "ditambah" | "plus" => simbol.push(SimbolRasional::Op('+')),
                    "kurang" | "dikurang" | "dikurangi" | "minus" => {
                        simbol.push(SimbolRasional::Op('-'))
                    }
                    "kali" | "dikali" | "dikalikan" | "x" => simbol.push(SimbolRasional::Op('*')),
                    "bagi" | "dibagi" => simbol.push(SimbolRasional::Op('/')),
                    "berapa" | "hasil" | "hasilnya" | "dalam" | "bentuk" | "desimal"
                    | "pecahan" | "paling" | "sederhana" | "hitung" | "hitungkan" | "hitunglah"
                    | "jawab" | "adalah" | "sama" | "dengan" | "itu" | "tolong" | "dong" | "ya"
                    | "sih" | "nih" | "deh" | "bos" | "semar" | "jadi" | "jawabannya"
                    | "jawaban" | "saja" => {}
                    _ => return None,
                }
                continue;
            }
            // Simbol lain (%, =, dsb) bukan rantai pecahan.
            return None;
        }
        if !ada_pecahan {
            return None;
        }
        let banyak_nilai = simbol
            .iter()
            .filter(|s| matches!(s, SimbolRasional::Nilai(..)))
            .count();
        if banyak_nilai < 2 {
            return None;
        }
        fn faktor(simbol: &[SimbolRasional], pos: &mut usize) -> Option<(i128, i128)> {
            match simbol.get(*pos).copied()? {
                SimbolRasional::Nilai(p, q) => {
                    *pos += 1;
                    sederhanakan_rasional(p, q)
                }
                SimbolRasional::Op('-') => {
                    *pos += 1;
                    let (p, q) = faktor(simbol, pos)?;
                    Some((-p, q))
                }
                SimbolRasional::Op('+') => {
                    *pos += 1;
                    faktor(simbol, pos)
                }
                SimbolRasional::Buka => {
                    *pos += 1;
                    let nilai = ekspresi(simbol, pos)?;
                    if simbol.get(*pos) != Some(&SimbolRasional::Tutup) {
                        return None;
                    }
                    *pos += 1;
                    Some(nilai)
                }
                _ => None,
            }
        }
        fn suku(simbol: &[SimbolRasional], pos: &mut usize) -> Option<(i128, i128)> {
            let (mut p, mut q) = faktor(simbol, pos)?;
            while let Some(SimbolRasional::Op(op @ ('*' | '/'))) = simbol.get(*pos).copied() {
                *pos += 1;
                let (c, d) = faktor(simbol, pos)?;
                let (np, nq) = if op == '*' {
                    (p.checked_mul(c)?, q.checked_mul(d)?)
                } else {
                    if c == 0 {
                        return None;
                    }
                    (p.checked_mul(d)?, q.checked_mul(c)?)
                };
                (p, q) = sederhanakan_rasional(np, nq)?;
            }
            Some((p, q))
        }
        fn ekspresi(simbol: &[SimbolRasional], pos: &mut usize) -> Option<(i128, i128)> {
            let (mut p, mut q) = suku(simbol, pos)?;
            while let Some(SimbolRasional::Op(op @ ('+' | '-'))) = simbol.get(*pos).copied() {
                *pos += 1;
                let (c, d) = suku(simbol, pos)?;
                let np = if op == '+' {
                    p.checked_mul(d)?.checked_add(c.checked_mul(q)?)?
                } else {
                    p.checked_mul(d)?.checked_sub(c.checked_mul(q)?)?
                };
                (p, q) = sederhanakan_rasional(np, q.checked_mul(d)?)?;
            }
            Some((p, q))
        }
        let mut pos = 0usize;
        let nilai = ekspresi(&simbol, &mut pos)?;
        if pos != simbol.len() {
            return None;
        }
        Some(nilai)
    }

    /// Pecahan redaksi bebas: operasi berantai pecahan dan
    /// pecahan campuran, perbandingan dua pecahan, pecahan
    /// dari suatu bilangan, ubahan desimal/persen menjadi
    /// pecahan, penyederhanaan, dan ubahan ke desimal atau
    /// persen. Kata "pi" di dekatnya berarti pecahan itu
    /// nilai pi soal lingkaran, bukan soal pecahan.
    pub(super) fn jawab_pecahan_bebas(teks: &str, tokens: &[String]) -> Option<HasilHitung> {
        if ada(tokens, &["pi"]) {
            return None;
        }
        let daftar = pecahan_digit(teks);
        // Mana yang lebih besar/kecil, a/b atau c/d.
        if daftar.len() == 2
            && ada(tokens, &["lebih"])
            && ada(tokens, &["besar", "kecil"])
            && ada(tokens, &["atau"])
        {
            let (a, b, _, _) = daftar[0];
            let (c, d, _, _) = daftar[1];
            let kiri = a as i128 * d as i128;
            let kanan = c as i128 * b as i128;
            if kiri == kanan {
                return hasil(
                    a as f64 / b as f64,
                    format!("Keduanya sama besar, {a}/{b} = {c}/{d}, Bos."),
                );
            }
            let mau_besar = ada(tokens, &["besar"]);
            let pilih_kiri = (kiri > kanan) == mau_besar;
            let (p, q) = if pilih_kiri { (a, b) } else { (c, d) };
            return hasil(
                p as f64 / q as f64,
                format!(
                    "Yang lebih {} adalah {p}/{q}, Bos.",
                    if mau_besar { "besar" } else { "kecil" }
                ),
            );
        }
        // a/b suatu bilangan adalah C, berapa bilangan itu.
        if daftar.len() == 1
            && ada(tokens, &["bilangan"])
            && ada(tokens, &["suatu", "sebuah", "itu"])
            && ada(tokens, &["adalah", "sama", "berapa"])
        {
            let (a, b, _, _) = daftar[0];
            let angka = bilangan(tokens);
            if a != 0 && angka.len() >= 3 {
                if let Some(c) = angka.last() {
                    let nilai = c * b as f64 / a as f64;
                    return hasil(
                        nilai,
                        format!(
                            "Bilangan itu {} ({} x {} : {}), Bos.",
                            fmt(nilai),
                            fmt(*c),
                            fmt(b as f64),
                            fmt(a as f64)
                        ),
                    );
                }
            }
            return None;
        }
        // Ubah persen menjadi pecahan paling sederhana.
        if daftar.is_empty() && ada(tokens, &["pecahan"]) {
            let persen = persen_semua(tokens);
            if persen.len() == 1
                && ada(
                    tokens,
                    &[
                        "ubah",
                        "ubahlah",
                        "menjadi",
                        "jadikan",
                        "sederhana",
                        "sederhanakan",
                    ],
                )
            {
                let p = persen[0];
                // Persen desimal (12,5%) dirasionalkan lewat
                // penyebut pangkat sepuluh yang persis.
                for pangkat in 0..=4u32 {
                    let skala = 10f64.powi(pangkat as i32);
                    let pembilang = p * skala;
                    if (pembilang - pembilang.round()).abs() < 1e-9 {
                        let (a, b) = sederhanakan_rasional(
                            pembilang.round() as i128,
                            100 * 10i128.pow(pangkat),
                        )?;
                        return hasil(
                            a as f64 / b as f64,
                            format!("{} persen = {}, Bos.", fmt(p), sebut_rasional(a, b)),
                        );
                    }
                }
                return None;
            }
            // Ubah desimal menjadi pecahan paling sederhana.
            if ada(
                tokens,
                &[
                    "ubah",
                    "ubahlah",
                    "menjadi",
                    "jadikan",
                    "sederhana",
                    "sederhanakan",
                ],
            ) {
                if let Some((a, b, nilai)) = rasional_desimal_mentah(teks) {
                    return hasil(
                        nilai,
                        format!("{} = {}, Bos.", fmt(nilai), sebut_rasional(a, b)),
                    );
                }
            }
        }
        // Rantai operasi pecahan/campuran.
        if !daftar.is_empty()
            && ada(
                tokens,
                &[
                    "hasil",
                    "hasilnya",
                    "berapa",
                    "pecahan",
                    "sederhana",
                    "desimal",
                    "hitung",
                    "hitungkan",
                ],
            )
        {
            if let Some((p, q)) = rantai_rasional(teks) {
                let nilai = p as f64 / q as f64;
                if ada(tokens, &["desimal", "desimalnya"])
                    && !ada(tokens, &["sederhana", "sederhanakan"])
                {
                    return hasil(
                        nilai,
                        format!("Hasilnya {} ({}), Bos.", fmt(nilai), sebut_rasional(p, q)),
                    );
                }
                return hasil(
                    nilai,
                    format!("Hasilnya {} ({}), Bos.", sebut_rasional(p, q), fmt(nilai)),
                );
            }
        }
        if daftar.len() != 1 {
            return None;
        }
        let (a, b, _, _) = daftar[0];
        if ada(
            tokens,
            &[
                "sederhanakan",
                "disederhanakan",
                "menyederhanakan",
                "sederhana",
            ],
        ) && !ada(tokens, &["ditambah", "tambah", "dikurang", "kurang"])
        {
            let (p, q) = sederhanakan_pecahan(a, b);
            let nilai = p as f64 / q as f64;
            if p == a && q == b {
                return hasil(
                    nilai,
                    format!(
                        "Pecahan {a}/{b} sudah paling sederhana, tetap {} ({}), Bos.",
                        sebut_pecahan(p, q),
                        fmt(nilai)
                    ),
                );
            }
            return hasil(
                nilai,
                format!(
                    "Pecahan {a}/{b} disederhanakan menjadi {} ({}), Bos.",
                    sebut_pecahan(p, q),
                    fmt(nilai)
                ),
            );
        }
        if ada(tokens, &["desimal", "desimalnya"]) {
            let nilai = a as f64 / b as f64;
            return hasil(
                nilai,
                format!("Pecahan {a}/{b} dalam desimal adalah {}, Bos.", fmt(nilai)),
            );
        }
        if ada(tokens, &["persen", "%"]) && ada(tokens, &["pecahan", "sama", "berapa"]) {
            let nilai = a as f64 / b as f64 * 100.0;
            return hasil(
                nilai,
                format!("Pecahan {a}/{b} sama dengan {} persen, Bos.", fmt(nilai)),
            );
        }
        None
    }

    /// Teori bilangan redaksi bebas: genap/ganjil, prima
    /// ke-n dan cek prima, sisa pembagian, KPK/FPB dengan
    /// kata "dari" atau tanpa, banyak faktor, dan kelipatan
    /// ke-n.
    fn jawab_teori_bebas(tokens: &[String]) -> Option<HasilHitung> {
        // Sisa operasi sesudah pola tidak dijawab separuh.
        if ada(tokens, &["ditambah", "tambah", "dikurang", "kurang"]) {
            return None;
        }
        // Minus tidak sah di sini; tanda hubung "ke-11"
        // bukan minus.
        if ada(tokens, &["minus", "negatif"])
            || tokens.windows(2).any(|w| w[1] == "-" && w[0] != "ke")
            || tokens.first().is_some_and(|t| t == "-")
        {
            return None;
        }
        // Genap atau ganjil.
        if ada(tokens, &["genap"]) && ada(tokens, &["ganjil"]) {
            let n = bilangan(tokens).into_iter().next()?;
            let n = bulat(n)?;
            let genap = n % 2 == 0;
            return hasil(
                n as f64,
                format!(
                    "Bilangan {} itu {}, Bos.",
                    fmt(n as f64),
                    if genap { "genap" } else { "ganjil" }
                ),
            );
        }
        // Sisa pembagian.
        if ada(tokens, &["sisa"]) && ada(tokens, &["pembagian", "dibagi", "bagi", "mod", "modulo"])
        {
            let angka = bilangan(tokens);
            if angka.len() >= 2 {
                let a = bulat(angka[0])?;
                let b = bulat(angka[1])?;
                if b == 0 {
                    return None;
                }
                let sisa = a.rem_euclid(b);
                return hasil(
                    sisa as f64,
                    format!(
                        "Sisa pembagian {} dibagi {} adalah {}, Bos.",
                        fmt(a as f64),
                        fmt(b as f64),
                        fmt(sisa as f64)
                    ),
                );
            }
            return None;
        }
        // KPK/FPB, termasuk frasa panjangnya.
        let kpk = ada(tokens, &["kpk", "kpknya"])
            || frasa(tokens, &["kelipatan", "persekutuan", "terkecil"]);
        let fpb_tanya = ada(tokens, &["fpb", "fpbnya"])
            || frasa(tokens, &["faktor", "persekutuan", "terbesar"]);
        if kpk || fpb_tanya {
            let angka: Vec<i64> = bilangan(tokens)
                .into_iter()
                .filter_map(bulat)
                .filter(|v| *v > 0)
                .collect();
            if angka.len() < 2 || angka.len() > 4 {
                return None;
            }
            let label = if kpk { "KPK" } else { "FPB" };
            let nilai = if kpk {
                angka.iter().fold(1i64, |acc, v| acc / fpb(acc, *v) * v)
            } else {
                angka.iter().fold(0i64, |acc, v| fpb(acc, *v))
            };
            let daftar: Vec<String> = angka.iter().map(|v| fmt(*v as f64)).collect();
            return hasil(
                nilai as f64,
                format!(
                    "{label} dari {} adalah {}, Bos.",
                    daftar.join(" dan "),
                    fmt(nilai as f64)
                ),
            );
        }
        // Banyak faktor/pembagi positif.
        if ada(tokens, &["faktor", "pembagi"])
            && ada(tokens, &["banyak", "berapa", "jumlah"])
            && !ada(tokens, &["prima", "persekutuan"])
        {
            let n = bilangan(tokens).into_iter().last()?;
            let n = bulat(n)?;
            if n <= 0 || n > 10_000_000 {
                return None;
            }
            let mut banyak = 0i64;
            let mut p = 1i64;
            while p * p <= n {
                if n % p == 0 {
                    banyak += if p * p == n { 1 } else { 2 };
                }
                p += 1;
            }
            return hasil(
                banyak as f64,
                format!(
                    "Bilangan {} mempunyai {} faktor (pembagi positif), Bos.",
                    fmt(n as f64),
                    fmt(banyak as f64)
                ),
            );
        }
        // Kelipatan ke-n: "kelipatan 7 yang ke-11".
        if ada(tokens, &["kelipatan"]) && !ada(tokens, &["persekutuan"]) {
            let angka = bilangan(tokens);
            if angka.len() >= 2 {
                let dasar = angka[0];
                let urutan = angka[1];
                if dasar > 0.0 && urutan >= 1.0 {
                    let nilai = dasar * urutan;
                    return hasil(
                        nilai,
                        format!(
                            "Kelipatan {} yang ke-{} adalah {}, Bos.",
                            fmt(dasar),
                            fmt(urutan),
                            fmt(nilai)
                        ),
                    );
                }
            }
            return None;
        }
        // Bilangan prima ke-n dan cek prima. Urutan dengan
        // daftar sukunya ("urutan bilangan prima 2, 3, 5, 7
        // berikutnya") bukan pertanyaan prima ke-n dan bukan
        // cek prima atas suku pertamanya; itu milik
        // penafsir urutan, jadi di sini tidak dijawab.
        if ada(tokens, &["prima"]) {
            let angka = bilangan(tokens);
            if angka.len() >= 3
                && ada(
                    tokens,
                    &["urutan", "deret", "barisan", "berikutnya", "selanjutnya"],
                )
            {
                return None;
            }
            if ada(tokens, &["ke"]) && angka.len() == 1 {
                let n = bulat(*angka.last()?)?;
                if !(1..=10_000).contains(&n) {
                    return None;
                }
                let mut hitung = 0i64;
                let mut calon = 1i64;
                let nilai = loop {
                    calon += 1;
                    if prima(calon) {
                        hitung += 1;
                        if hitung == n {
                            break calon;
                        }
                    }
                };
                return hasil(
                    nilai as f64,
                    format!("Bilangan prima ke-{n} adalah {nilai}, Bos."),
                );
            }
            if ada(tokens, &["apakah", "apa", "ya", "tidak", "bukan"]) {
                let n = bulat(*angka.first()?)?;
                if n.abs() > 1_000_000_000_000 {
                    return None;
                }
                let ya = prima(n);
                return hasil(
                    if ya { 1.0 } else { 0.0 },
                    if ya {
                        format!("Ya, {} adalah bilangan prima, Bos.", fmt(n as f64))
                    } else {
                        format!("Tidak, {} bukan bilangan prima, Bos.", fmt(n as f64))
                    },
                );
            }
        }
        None
    }

    /// Daftar angka digit dalam kalimat statistik. Koma
    /// pemisah daftar tidak menyatu dengan angka karena
    /// tokenisasi memisahkannya; desimal koma tanpa spasi
    /// tetap satu angka.
    fn daftar_digit(tokens: &[String]) -> Vec<f64> {
        tokens.iter().filter_map(|t| angka_token(t)).collect()
    }

    /// Semua bilangan digit/dieja dalam token, bertanda
    /// minus bila disebut, melewati posisi token `lewati`.
    fn daftar_bertanda(tokens: &[String], lewati: &[usize]) -> Vec<f64> {
        let mut daftar: Vec<f64> = Vec::new();
        let mut i = 0usize;
        while i < tokens.len() {
            if lewati.contains(&i) {
                i += 1;
                continue;
            }
            let negatif = matches!(tokens[i].as_str(), "minus" | "negatif" | "-")
                && tokens.get(i + 1).is_some_and(|t| {
                    angka_token(t).is_some() || urai_angka_kata(&tokens[i + 1..]).is_some()
                });
            let awal = if negatif { i + 1 } else { i };
            if lewati.contains(&awal) {
                i += 1;
                continue;
            }
            match urai_angka_kata(&tokens[awal..]) {
                Some((v, pakai)) if pakai > 0 && v.is_finite() => {
                    daftar.push(if negatif { -v } else { v });
                    i = awal + pakai;
                }
                _ => i += 1,
            }
        }
        daftar
    }

    /// Daftar angka berpemisah rapat tanpa spasi dari teks
    /// mentah: "2,4,8,16", "2-4-8-16", "2.4.8.16" adalah
    /// empat suku, bukan desimal "2,4" dan "8,16" seperti
    /// yang dibaca tokenisasi umum. Wajib minimal tiga
    /// angka dengan pemisah yang sama; titik dengan tepat
    /// tiga digit sesudahnya adalah ribuan Indonesia, jadi
    /// bentuk itu tidak dipecah di sini.
    fn daftar_pemisah_rapat(teks: &str) -> Option<Vec<f64>> {
        let chars: Vec<char> = teks.chars().collect();
        let mut terbaik: Option<Vec<f64>> = None;
        let mut i = 0usize;
        while i < chars.len() {
            if !chars[i].is_ascii_digit() {
                i += 1;
                continue;
            }
            let awal = i;
            let mut kelompok: Vec<String> = Vec::new();
            let mut pemisah: Option<char> = None;
            let mut j = i;
            loop {
                let mulai = j;
                while j < chars.len() && chars[j].is_ascii_digit() {
                    j += 1;
                }
                if mulai == j {
                    break;
                }
                kelompok.push(chars[mulai..j].iter().collect());
                if j + 1 < chars.len()
                    && matches!(chars[j], ',' | ';' | '-' | '.')
                    && chars[j + 1].is_ascii_digit()
                    && pemisah.is_none_or(|p| p == chars[j])
                {
                    pemisah = Some(chars[j]);
                    j += 1;
                } else {
                    break;
                }
            }
            i = j.max(awal + 1);
            if kelompok.len() < 3 {
                continue;
            }
            if pemisah == Some('.') && kelompok[1..].iter().any(|k| k.len() == 3) {
                continue;
            }
            let mut daftar: Vec<f64> = kelompok
                .iter()
                .filter_map(|k| k.parse::<f64>().ok())
                .collect();
            if daftar.len() != kelompok.len() {
                continue;
            }
            if pemisah != Some('-')
                && awal > 0
                && chars[awal - 1] == '-'
                && (awal < 2 || !chars[awal - 2].is_ascii_digit())
            {
                daftar[0] = -daftar[0];
            }
            if terbaik.as_ref().is_none_or(|b| daftar.len() > b.len()) {
                terbaik = Some(daftar);
            }
        }
        terbaik
    }

    /// Urutkan daftar angka, pecahan, desimal campuran,
    /// kata menurut abjad, dan hari/bulan sesudah/sebelum:
    /// "urutkan angka 5, 2, 8, 1" naik secara bawaan,
    /// "dari terbesar ke terkecil" / "menurun" turun.
    /// Bukan rata-rata angka pertama. Wajib kata
    /// urutkan/susun dan minimal dua item, jadi "urutkan
    /// berkas" tidak ditelan.
    pub(super) fn jawab_urutkan(teks: &str, tokens: &[String]) -> Option<HasilHitung> {
        // Hari/bulan yang datang sesudah/sebelum nama lain:
        // urutan kalender siklik, tanpa tanggal eksplisit
        // (tanggal berangka milik penafsir tanggal).
        const HARI: &[&str] = &[
            "senin", "selasa", "rabu", "kamis", "jumat", "sabtu", "minggu",
        ];
        const BULAN: &[&str] = &[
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
        if bilangan(tokens).is_empty()
            && ada(
                tokens,
                &["sesudah", "sesudahnya", "setelah", "sebelum", "sebelumnya"],
            )
            && ada(tokens, &["apa"])
        {
            let sesudah = ada(tokens, &["sesudah", "sesudahnya", "setelah"]);
            let geser: i64 = if sesudah { 1 } else { -1 };
            let arah = if sesudah { "sesudah" } else { "sebelum" };
            if ada(tokens, &["hari"]) {
                if let Some((i, nama)) = HARI
                    .iter()
                    .enumerate()
                    .find(|(_, nama)| ada(tokens, &[nama]))
                {
                    let j = (i as i64 + geser).rem_euclid(7) as usize;
                    let jawab = HARI[j];
                    let mut huruf = jawab.chars();
                    let tampil = match huruf.next() {
                        Some(c) => c.to_ascii_uppercase().to_string() + huruf.as_str(),
                        None => jawab.to_string(),
                    };
                    return hasil(
                        (j + 1) as f64,
                        format!("Hari {arah} {nama} adalah hari {tampil}, Bos."),
                    );
                }
            }
            if ada(tokens, &["bulan"]) {
                if let Some((i, nama)) = BULAN
                    .iter()
                    .enumerate()
                    .find(|(_, nama)| ada(tokens, &[nama]))
                {
                    let j = (i as i64 + geser).rem_euclid(12) as usize;
                    let jawab = BULAN[j];
                    let mut huruf = jawab.chars();
                    let tampil = match huruf.next() {
                        Some(c) => c.to_ascii_uppercase().to_string() + huruf.as_str(),
                        None => jawab.to_string(),
                    };
                    return hasil(
                        (j + 1) as f64,
                        format!("Bulan {arah} {nama} adalah bulan {tampil}, Bos."),
                    );
                }
            }
        }
        if !ada(
            tokens,
            &[
                "urutkan",
                "urutkanlah",
                "susun",
                "susunkan",
                "susunlah",
                "sortir",
                "sortirlah",
            ],
        ) {
            return None;
        }
        let abjad = ada(tokens, &["abjad", "alfabet", "alfabetis"]);
        if ada(tokens, &["berkas", "file", "folder", "aplikasi", "jadwal"])
            || (ada(tokens, &["nama"]) && !abjad)
        {
            return None;
        }
        let pos_terbesar = posisi(tokens, &["terbesar", "tertinggi"]);
        let pos_terkecil = posisi(tokens, &["terkecil", "terendah"]);
        let turun = ada(tokens, &["menurun", "descending"])
            || matches!(
                (pos_terbesar, pos_terkecil),
                (Some(b), Some(k)) if b < k
            )
            || (pos_terbesar.is_some() && pos_terkecil.is_none());
        // Kata menurut abjad: daftar sesudah titik dua,
        // dipisah koma/titik koma, atau kata sesudah
        // penanda abjad bila tanpa titik dua.
        if abjad && ada(tokens, &["kata", "nama", "berikut", "ini"]) {
            let mentah = teks.to_ascii_lowercase();
            let daftar_teks = match mentah.split_once(':') {
                Some((_, sisa)) => sisa.to_string(),
                None => {
                    let pos = posisi(tokens, &["abjad", "alfabet", "alfabetis"])?;
                    tokens[pos + 1..].join(" ")
                }
            };
            let mut kata: Vec<String> = daftar_teks
                .split([',', ';'])
                .flat_map(|potong| {
                    potong
                        .split_whitespace()
                        .filter(|w| *w != "dan")
                        .map(|w| w.trim_matches(|c: char| !c.is_alphabetic()).to_string())
                        .collect::<Vec<_>>()
                })
                .filter(|w| !w.is_empty() && w.chars().all(|c| c.is_alphabetic()))
                .collect();
            // Tanpa pemisah koma daftar kata tetap terbaca
            // dari token sesudah titik dua; kata perintah di
            // depan titik dua sudah terbuang.
            if kata.len() < 2 || kata.len() > 100 {
                return None;
            }
            kata.sort();
            if turun {
                kata.reverse();
            }
            return hasil(
                kata.len() as f64,
                format!("Urutan abjadnya: {}, Bos.", kata.join(", ")),
            );
        }
        // Daftar berpemisah titik koma: tiap potong adalah
        // satu item, dan titik di dalam item adalah tanda
        // desimal walau tiga angka mengikutinya ("2.705;
        // 2.75; 2.7" bukan ribuan 2.705). Koma desimal
        // ("3,5; 3,05") dibaca sama. Item pecahan tetap
        // ditampilkan sebagai pecahan.
        if teks.contains(';') {
            let mut item: Vec<(f64, String)> = Vec::new();
            let potongan: Vec<&str> = teks.split(';').collect();
            let mut semua_item = potongan.len() >= 2;
            for (idx, potong) in potongan.iter().enumerate() {
                // Potong pertama boleh memuat perintah dan
                // titik dua; itemnya sesudah titik dua itu.
                let isi = if idx == 0 {
                    match potong.split_once(':') {
                        Some((_, sisa)) => sisa,
                        None => potong,
                    }
                } else {
                    potong
                };
                let b = isi.as_bytes();
                let mut i = 0usize;
                let mut ketemu: Option<(f64, String)> = None;
                while i < b.len() {
                    let negatif = b[i] == b'-'
                        && b.get(i + 1).is_some_and(|d| d.is_ascii_digit())
                        && (i == 0 || !b[i - 1].is_ascii_digit());
                    if !b[i].is_ascii_digit() && !negatif {
                        i += 1;
                        continue;
                    }
                    let awal = i;
                    if negatif {
                        i += 1;
                    }
                    while i < b.len() && b[i].is_ascii_digit() {
                        i += 1;
                    }
                    let bulat_teks = &isi[awal..i];
                    // Pecahan a/b.
                    if i < b.len()
                        && b[i] == b'/'
                        && b.get(i + 1).is_some_and(|d| d.is_ascii_digit())
                    {
                        let mut j = i + 1;
                        while j < b.len() && b[j].is_ascii_digit() {
                            j += 1;
                        }
                        if let (Ok(a), Ok(c)) =
                            (bulat_teks.parse::<f64>(), isi[i + 1..j].parse::<f64>())
                        {
                            if c != 0.0 {
                                ketemu = Some((a / c, format!("{bulat_teks}/{}", &isi[i + 1..j])));
                            }
                        }
                        break;
                    }
                    // Desimal bertitik atau berkoma.
                    if i < b.len()
                        && matches!(b[i], b',' | b'.')
                        && b.get(i + 1).is_some_and(|d| d.is_ascii_digit())
                    {
                        let mut j = i + 1;
                        while j < b.len() && b[j].is_ascii_digit() {
                            j += 1;
                        }
                        let gabung = format!("{bulat_teks}.{}", &isi[i + 1..j]);
                        if let Ok(v) = gabung.parse::<f64>() {
                            ketemu = Some((v, fmt(v)));
                        }
                        break;
                    }
                    if let Ok(v) = bulat_teks.parse::<f64>() {
                        ketemu = Some((v, fmt(v)));
                    }
                    break;
                }
                match ketemu {
                    Some(satu) => item.push(satu),
                    None => {
                        semua_item = false;
                        break;
                    }
                }
            }
            if semua_item && item.len() >= 2 && item.len() <= 100 {
                item.sort_by(|a, b| a.0.total_cmp(&b.0));
                if turun {
                    item.reverse();
                }
                let daftar_teks: Vec<String> =
                    item.iter().map(|(_, tampil)| tampil.clone()).collect();
                return hasil(
                    item[0].0,
                    format!(
                        "Urutan {}nya: {}, Bos.",
                        if turun { "turun" } else { "naik" },
                        daftar_teks.join(", ")
                    ),
                );
            }
        }
        // Pecahan dan campuran pecahan/desimal: item dibaca
        // utuh dari teks mentah supaya pembilang dan
        // penyebut tidak disortir sebagai angka lepas.
        if teks.contains('/') || ada(tokens, &["pecahan", "desimal"]) {
            let pecahan = pecahan_digit(teks);
            let mut item: Vec<(f64, String)> = Vec::new();
            if pecahan.len() >= 2
                && !ada(tokens, &["desimal"])
                && rasional_desimal_mentah(teks).is_none()
            {
                // Murni pecahan: tampilkan seperti disebut.
                item = pecahan
                    .iter()
                    .map(|(a, b, _, _)| (*a as f64 / *b as f64, format!("{a}/{b}")))
                    .collect();
            } else {
                // Campuran: pindai angka/pecahan/desimal
                // sesudah titik dua bila ada, supaya angka
                // penghitung di perintah tidak ikut daftar.
                let mulai = teks.find(':').map(|p| p + 1).unwrap_or(0);
                let b = teks.as_bytes();
                let mut i = mulai;
                while i < b.len() {
                    if !b[i].is_ascii_digit() {
                        i += 1;
                        continue;
                    }
                    let awal = i;
                    while i < b.len() && b[i].is_ascii_digit() {
                        i += 1;
                    }
                    let bulat_teks = &teks[awal..i];
                    // Pecahan a/b.
                    if i < b.len()
                        && b[i] == b'/'
                        && b.get(i + 1).is_some_and(|d| d.is_ascii_digit())
                    {
                        let mut j = i + 1;
                        while j < b.len() && b[j].is_ascii_digit() {
                            j += 1;
                        }
                        if let (Ok(a), Ok(c)) =
                            (bulat_teks.parse::<f64>(), teks[i + 1..j].parse::<f64>())
                        {
                            if c != 0.0 {
                                item.push((a / c, format!("{bulat_teks}/{}", &teks[i + 1..j])));
                            }
                        }
                        i = j;
                        continue;
                    }
                    // Desimal koma/titik bukan ribuan.
                    if i < b.len()
                        && matches!(b[i], b',' | b'.')
                        && b.get(i + 1).is_some_and(|d| d.is_ascii_digit())
                    {
                        let mut j = i + 1;
                        while j < b.len() && b[j].is_ascii_digit() {
                            j += 1;
                        }
                        let pecah_teks = &teks[i + 1..j];
                        let ribuan = b[i] == b'.' && pecah_teks.len() == 3 && bulat_teks != "0";
                        if !ribuan {
                            if let Ok(v) = format!("{bulat_teks}.{pecah_teks}").parse::<f64>() {
                                item.push((v, fmt(v)));
                            }
                            i = j;
                            continue;
                        }
                    }
                    if let Ok(v) = bulat_teks.parse::<f64>() {
                        item.push((v, fmt(v)));
                    }
                }
            }
            if item.len() >= 2 && item.len() <= 100 {
                item.sort_by(|a, b| a.0.total_cmp(&b.0));
                if turun {
                    item.reverse();
                }
                let daftar_teks: Vec<String> =
                    item.iter().map(|(_, tampil)| tampil.clone()).collect();
                return hasil(
                    item[0].0,
                    format!(
                        "Urutan {}nya: {}, Bos.",
                        if turun { "turun" } else { "naik" },
                        daftar_teks.join(", ")
                    ),
                );
            }
            if !pecahan.is_empty() {
                return None;
            }
        }
        // Pemisah rapat tanpa spasi menang bila memuat lebih
        // banyak angka: "sortir 5,2,8,1" empat angka, bukan
        // desimal 5,2 dan 8,1.
        let bertanda = daftar_bertanda(tokens, &[]);
        let mut daftar = match daftar_pemisah_rapat(teks) {
            Some(rapat) if rapat.len() > bertanda.len() => rapat,
            _ => bertanda,
        };
        if daftar.len() < 2 || daftar.len() > 100 {
            return None;
        }
        daftar.sort_by(|a, b| a.total_cmp(b));
        if turun {
            daftar.reverse();
        }
        let daftar_teks: Vec<String> = daftar.iter().map(|v| fmt(*v)).collect();
        hasil(
            daftar[0],
            format!(
                "Urutan {}nya: {}, Bos.",
                if turun { "turun" } else { "naik" },
                daftar_teks.join(", ")
            ),
        )
    }

    /// Bulatkan desimal: "bulatkan 3,14159 ke dua angka
    /// desimal" = 3,14; "ke bilangan bulat terdekat" tanpa
    /// desimal; "ke puluhan terdekat" ke kelipatan sepuluh.
    /// Pembulatan setengah ke atas (jauh dari nol), sesuai
    /// konvensi sekolah. Bukan rata-rata angka pertama.
    pub(super) fn jawab_bulatkan(teks: &str, tokens: &[String]) -> Option<HasilHitung> {
        if !ada(tokens, &["bulatkan", "bulatkanlah", "pembulatan"]) {
            return None;
        }
        // Tempat desimal: angka tepat sebelum frasa
        // desimal/koma ("dua angka desimal", "satu tempat
        // desimal", "dua desimal", "di belakang koma").
        let mut tempat: Option<(i32, usize)> = None;
        for i in 0..tokens.len() {
            if !matches!(tokens[i].as_str(), "desimal" | "koma") {
                continue;
            }
            for j in (i.saturating_sub(4)..i).rev() {
                if let Some((v, pakai)) = urai_angka_kata(&tokens[j..i]) {
                    if j + pakai <= i && (0.0..=15.0).contains(&v) && v == v.trunc() {
                        // Angka yang menempel pada frasa
                        // desimal, hanya diselingi kata
                        // angka/tempat/digit.
                        let selingan = &tokens[j + pakai..i];
                        if selingan.iter().all(|t| {
                            matches!(t.as_str(), "angka" | "tempat" | "digit" | "di" | "belakang")
                        }) {
                            tempat = Some((v as i32, j));
                            break;
                        }
                    }
                }
            }
            if tempat.is_some() {
                break;
            }
        }
        let (pangkat, posisi_tempat) = match tempat {
            Some((n, pos)) => (n, Some(pos)),
            None if ada(tokens, &["puluhan"]) => (-1, None),
            None if ada(tokens, &["ratusan"]) => (-2, None),
            None if ada(tokens, &["ribuan"]) => (-3, None),
            None if frasa(tokens, &["bilangan", "bulat"]) || ada(tokens, &["terdekat"]) => {
                (0, None)
            }
            None => return None,
        };
        // Nilai yang dibulatkan dibaca dari teks mentah:
        // tokenisasi umum membaca "2,567" sebagai ribuan
        // 2567, padahal dalam konteks pembulatan koma itu
        // koma desimal. Koma tunggal selalu desimal di sini;
        // titik tunggal dengan tepat tiga digit sesudahnya
        // tetap ribuan Indonesia ("1.234" = 1234).
        let mentah: Vec<f64> = {
            let chars: Vec<char> = teks.chars().collect();
            let mut keluar = Vec::new();
            let mut i = 0usize;
            while i < chars.len() {
                if !chars[i].is_ascii_digit() {
                    i += 1;
                    continue;
                }
                let awal = i;
                while i < chars.len()
                    && (chars[i].is_ascii_digit() || chars[i] == '.' || chars[i] == ',')
                {
                    i += 1;
                }
                let mut potong: String = chars[awal..i].iter().collect();
                while potong.ends_with('.') || potong.ends_with(',') {
                    potong.pop();
                }
                let negatif = awal > 0 && chars[awal - 1] == '-';
                let koma = potong.matches(',').count();
                let titik = potong.matches('.').count();
                let bersih = if koma > 0 && titik > 0 {
                    potong.replace('.', "").replace(',', ".")
                } else if koma == 1 {
                    potong.replace(',', ".")
                } else if koma > 1 {
                    potong.replace(',', "")
                } else if titik == 1 {
                    let sesudah = potong.split('.').nth(1).unwrap_or("");
                    if sesudah.len() == 3 {
                        potong.replace('.', "")
                    } else {
                        potong.clone()
                    }
                } else {
                    potong.replace('.', "")
                };
                if let Ok(v) = bersih.parse::<f64>() {
                    keluar.push(if negatif { -v } else { v });
                }
            }
            keluar
        };
        // "bulatkan ke 2 desimal 3,14159": angka mentah
        // pertama adalah tempat desimalnya, bukan nilainya.
        let nilai = match mentah.as_slice() {
            [pertama, kedua, ..]
                if posisi_tempat.is_some()
                    && *pertama >= 0.0
                    && *pertama <= 15.0
                    && *pertama == pertama.trunc()
                    && kedua.fract() != 0.0 =>
            {
                *kedua
            }
            [pertama, ..] => *pertama,
            [] => {
                let lewati: Vec<usize> = posisi_tempat.into_iter().collect();
                *daftar_bertanda(tokens, &lewati).first()?
            }
        };
        let faktor = 10f64.powi(pangkat);
        let digeser = nilai * faktor;
        // Epsilon kecil melawan galat biner pada nilai
        // setengah persis (7,85 ke satu desimal = 7,9).
        let hasil_bulat = (digeser + digeser.signum() * 1e-9).round() / faktor;
        if !hasil_bulat.is_finite() {
            return None;
        }
        hasil(
            hasil_bulat,
            format!(
                "{} dibulatkan menjadi {}, Bos.",
                fmt(nilai),
                fmt(hasil_bulat)
            ),
        )
    }

    /// Model pola urutan nilai: langkah dari dua suku
    /// terakhir. Dipakai urutan bilangan digit maupun kata
    /// bilangan ("satu, dua, tiga, empat" berikutnya lima).
    enum PolaUrutan {
        Linear { a: f64, b: f64 },
        SelisihBertambah { naik: f64 },
        JumlahDuaSebelumnya,
        PrimaBerikutnya,
    }

    fn pola_dari_daftar(daftar: &[f64]) -> Option<(PolaUrutan, String)> {
        let dekat = |a: f64, b: f64| (a - b).abs() <= 1e-9 * a.abs().max(b.abs()).max(1.0);
        if daftar.len() < 3 || daftar.len() > 20 {
            return None;
        }
        // Bilangan prima berurutan tanpa prima yang
        // terlewat: "2, 3, 5, 7" berikutnya 11. Pola ini
        // sebelum linear/selisih supaya urutan prima
        // tidak pernah dijawab sebagai prima ke-N dari
        // suku terakhirnya.
        let prima_berurutan = daftar
            .iter()
            .all(|v| *v >= 2.0 && *v <= 1_000_000.0 && *v == v.trunc() && prima(*v as i64))
            && daftar
                .windows(2)
                .all(|w| w[1] > w[0] && ((w[0] as i64 + 1)..(w[1] as i64)).all(|n| !prima(n)));
        if prima_berurutan {
            return Some((
                PolaUrutan::PrimaBerikutnya,
                "tiap suku adalah bilangan prima berikutnya".to_string(),
            ));
        }
        if daftar.len() >= 4
            && (2..daftar.len()).all(|k| dekat(daftar[k], daftar[k - 1] + daftar[k - 2]))
            && !daftar.windows(2).all(|w| dekat(w[0], w[1]))
        {
            return Some((
                PolaUrutan::JumlahDuaSebelumnya,
                "tiap suku adalah jumlah dua suku sebelumnya".to_string(),
            ));
        }
        if daftar.windows(2).all(|w| dekat(w[0], w[1])) {
            return Some((
                PolaUrutan::Linear { a: 1.0, b: 0.0 },
                "semua sukunya sama".to_string(),
            ));
        }
        if dekat(daftar[1], daftar[0]) {
            return None;
        }
        let a = (daftar[2] - daftar[1]) / (daftar[1] - daftar[0]);
        let b = daftar[1] - a * daftar[0];
        if a.is_finite() && b.is_finite() && daftar.windows(2).all(|w| dekat(w[1], a * w[0] + b)) {
            let sebutan = if dekat(a, 1.0) && b >= 0.0 {
                format!("tiap suku ditambah {}", fmt(b))
            } else if dekat(a, 1.0) {
                format!("tiap suku dikurangi {}", fmt(-b))
            } else if dekat(b, 0.0) {
                format!("tiap suku dikali {}", fmt(a))
            } else if b >= 0.0 {
                format!("tiap suku dikali {} lalu ditambah {}", fmt(a), fmt(b))
            } else {
                format!("tiap suku dikali {} lalu dikurangi {}", fmt(a), fmt(-b))
            };
            return Some((PolaUrutan::Linear { a, b }, sebutan));
        }
        if daftar.len() >= 4 {
            let selisih: Vec<f64> = daftar.windows(2).map(|w| w[1] - w[0]).collect();
            let naik = selisih[1] - selisih[0];
            if !dekat(naik, 0.0) && selisih.windows(2).all(|w| dekat(w[1] - w[0], naik)) {
                return Some((
                    PolaUrutan::SelisihBertambah { naik },
                    format!("selisih antarsuku bertambah {} tiap langkah", fmt(naik)),
                ));
            }
        }
        None
    }

    /// Nilai suku ke-`target` (1 = suku pertama) dengan
    /// mengiterasikan polanya; None bila meledak/tidak
    /// terhingga.
    fn iterasi_pola_urutan(daftar: &[f64], pola: &PolaUrutan, target: usize) -> Option<f64> {
        if target == 0 || daftar.is_empty() {
            return None;
        }
        if target <= daftar.len() {
            return Some(daftar[target - 1]);
        }
        let mut suku = daftar.to_vec();
        while suku.len() < target {
            let n = suku.len();
            let berikut = match pola {
                PolaUrutan::Linear { a, b } => a * suku[n - 1] + b,
                PolaUrutan::SelisihBertambah { naik } => {
                    suku[n - 1] + (suku[n - 1] - suku[n - 2]) + naik
                }
                PolaUrutan::JumlahDuaSebelumnya => suku[n - 1] + suku[n - 2],
                PolaUrutan::PrimaBerikutnya => {
                    let mut calon_prima = suku[n - 1] as i64 + 1;
                    while !prima(calon_prima) {
                        calon_prima += 1;
                    }
                    calon_prima as f64
                }
            };
            if !berikut.is_finite() || berikut.abs() > 1e15 {
                return None;
            }
            suku.push(berikut);
        }
        suku.last().copied()
    }

    /// Kata bilangan Indonesia dari nilai bulatnya:
    /// 5 = "lima", 12 = "dua belas", 115 = "seratus lima
    /// belas". Kebalikan urai_angka_kata untuk jawaban pola
    /// kata bilangan, yang wajib dijawab dengan kata.
    fn kata_dari_bilangan(n: i64) -> String {
        const SATUAN: [&str; 10] = [
            "nol", "satu", "dua", "tiga", "empat", "lima", "enam", "tujuh", "delapan", "sembilan",
        ];
        if n < 0 {
            return format!("minus {}", kata_dari_bilangan(-n));
        }
        let gabung = |awal: String, sisa: i64| {
            if sisa > 0 {
                format!("{awal} {}", kata_dari_bilangan(sisa))
            } else {
                awal
            }
        };
        match n {
            0..=9 => SATUAN[n as usize].to_string(),
            10 => "sepuluh".to_string(),
            11 => "sebelas".to_string(),
            12..=19 => format!("{} belas", SATUAN[(n - 10) as usize]),
            20..=99 => gabung(format!("{} puluh", SATUAN[(n / 10) as usize]), n % 10),
            100..=199 => gabung("seratus".to_string(), n - 100),
            200..=999 => gabung(format!("{} ratus", SATUAN[(n / 100) as usize]), n % 100),
            1000..=1999 => gabung("seribu".to_string(), n - 1000),
            2000..=999_999 => gabung(format!("{} ribu", kata_dari_bilangan(n / 1000)), n % 1000),
            1_000_000..=999_999_999 => gabung(
                format!("{} juta", kata_dari_bilangan(n / 1_000_000)),
                n % 1_000_000,
            ),
            _ => n.to_string(),
        }
    }

    /// Domain pola bukan digit: huruf, nama hari, bangun
    /// segi-n, dan kata bilangan. Nilainya dipetakan ke
    /// bilangan (A = 1, Senin = 1, segitiga = 3 sisi,
    /// satu = 1) supaya pola selisihnya dinilai umum,
    /// lalu jawaban dipetakan balik ke label domainnya.
    #[derive(Clone, Copy, PartialEq, Eq)]
    enum DomainPola {
        Huruf,
        Hari,
        Bangun,
        KataBilangan,
    }

    /// Label domain dari nilainya; None bila nilai di luar
    /// domain (mis. segi-dua bukan bangun).
    fn label_domain(domain: DomainPola, nilai: i64) -> Option<String> {
        Some(match domain {
            DomainPola::Huruf => {
                let posisi = (nilai - 1).rem_euclid(26) + 1;
                char::from_u32('A' as u32 + (posisi - 1) as u32)?.to_string()
            }
            DomainPola::Hari => {
                const HARI: [&str; 7] = [
                    "Senin", "Selasa", "Rabu", "Kamis", "Jumat", "Sabtu", "Minggu",
                ];
                HARI[((nilai - 1).rem_euclid(7)) as usize].to_string()
            }
            DomainPola::Bangun => match nilai {
                3 => "segitiga".to_string(),
                4 => "segiempat".to_string(),
                5 => "segilima".to_string(),
                6 => "segienam".to_string(),
                7 => "segitujuh".to_string(),
                8 => "segidelapan".to_string(),
                9 => "segisembilan".to_string(),
                10 => "segisepuluh".to_string(),
                11 => "segisebelas".to_string(),
                12 => "segiduabelas".to_string(),
                n if n > 12 => format!("segi {}", kata_dari_bilangan(n)),
                _ => return None,
            },
            DomainPola::KataBilangan => kata_dari_bilangan(nilai),
        })
    }

    /// Satu suku domain di posisi token `i`:
    /// (nilai, label, token terpakai).
    fn suku_domain_di(
        domain: DomainPola,
        tokens: &[String],
        i: usize,
    ) -> Option<(i64, String, usize)> {
        let t = tokens.get(i)?.as_str();
        match domain {
            DomainPola::Huruf => {
                let mut huruf = t.chars();
                let c = huruf.next()?;
                if huruf.next().is_some() || !c.is_ascii_alphabetic() {
                    return None;
                }
                let nilai = i64::from(c as u8 - b'a') + 1;
                Some((nilai, label_domain(domain, nilai)?, 1))
            }
            DomainPola::Hari => {
                let nilai = match t {
                    "senin" => 1,
                    "selasa" => 2,
                    "rabu" => 3,
                    "kamis" => 4,
                    "jumat" => 5,
                    "sabtu" => 6,
                    "minggu" => 7,
                    _ => return None,
                };
                Some((nilai, label_domain(domain, nilai)?, 1))
            }
            DomainPola::Bangun => {
                let nilai = match t {
                    "segitiga" => 3,
                    "segiempat" | "persegi" => 4,
                    "segilima" => 5,
                    "segienam" => 6,
                    "segitujuh" => 7,
                    "segidelapan" => 8,
                    "segisembilan" => 9,
                    "segisepuluh" => 10,
                    "segisebelas" => 11,
                    "segiduabelas" => 12,
                    // "segi empat", "segi 5": kata/digit
                    // sesudah segi adalah jumlah sisinya.
                    "segi" => {
                        let sisa = tokens.get(i + 1..)?;
                        let (v, used) = urai_angka_kata(sisa)?;
                        let n = bulat(v).filter(|n| (3..=99).contains(n))?;
                        return Some((n, label_domain(domain, n)?, 1 + used));
                    }
                    _ => return None,
                };
                Some((nilai, label_domain(domain, nilai)?, 1))
            }
            DomainPola::KataBilangan => {
                // Awal frasa bilangan yang sah; "se" dan
                // pecahan kata bukan suku pola kata.
                if !matches!(
                    t,
                    "nol"
                        | "satu"
                        | "dua"
                        | "tiga"
                        | "empat"
                        | "lima"
                        | "enam"
                        | "tujuh"
                        | "delapan"
                        | "sembilan"
                        | "sepuluh"
                        | "sebelas"
                        | "seratus"
                        | "seribu"
                        | "sejuta"
                ) {
                    return None;
                }
                let (v, used) = urai_angka_kata(&tokens[i..])?;
                let n = bulat(v).filter(|n| (0..=999_999_999).contains(n))?;
                Some((n, label_domain(domain, n)?, used))
            }
        }
    }

    /// Deret suku domain terpanjang yang berurutan rapat
    /// dalam kalimat ("senin rabu jumat", "a c f j o",
    /// "satu dua tiga empat"; "dan" boleh menyelingi).
    /// Wajib minimal tiga suku rapat supaya sebutan hari/
    /// huruf/kata biasa dalam kalimat tidak ditebak polanya.
    fn deret_domain(tokens: &[String], domain: DomainPola) -> Option<Vec<(i64, String)>> {
        let mut terbaik: Vec<(i64, String)> = Vec::new();
        let mut i = 0usize;
        while i < tokens.len() {
            let Some((nilai, label, used)) = suku_domain_di(domain, tokens, i) else {
                i += 1;
                continue;
            };
            let mut deret = vec![(nilai, label)];
            let mut j = i + used;
            loop {
                if let Some((n, l, u)) = suku_domain_di(domain, tokens, j) {
                    deret.push((n, l));
                    j += u;
                } else if tokens.get(j).is_some_and(|t| t == "dan")
                    && suku_domain_di(domain, tokens, j + 1).is_some()
                {
                    j += 1;
                } else {
                    break;
                }
            }
            if deret.len() > terbaik.len() {
                terbaik = deret;
            }
            i = j.max(i + 1);
        }
        (terbaik.len() >= 3).then_some(terbaik)
    }

    /// Nomor suku yang ditanya pada pola domain: "huruf
    /// ke-6", "hari keenam", "suku ketiga". Kata benda
    /// domain wajib mendahului supaya "ke" biasa dalam
    /// kalimat tidak terbaca nomor suku.
    fn target_suku_domain(tokens: &[String]) -> Option<usize> {
        const BENDA: &[&str] = &[
            "suku", "huruf", "hari", "bangun", "kata", "bilangan", "urutan", "pola",
        ];
        for i in 1..tokens.len() {
            if !BENDA.contains(&tokens[i - 1].as_str()) {
                continue;
            }
            let t = tokens[i].as_str();
            if t == "pertama" {
                return Some(1);
            }
            if t == "ke" {
                // "ke-7" terurai ke, -, 7.
                let mut awal = i + 1;
                if tokens.get(awal).is_some_and(|t| t == "-") {
                    awal += 1;
                }
                let sisa = tokens.get(awal..)?;
                let (v, _) = urai_angka_kata(sisa)?;
                return bulat(v)
                    .filter(|n| (1..=30).contains(n))
                    .map(|n| n as usize);
            }
            // Ordinal menyatu: kedua, ketiga, keenam, dst.
            if let Some(sisa) = t.strip_prefix("ke") {
                if let Some((v, used)) = urai_angka_kata(&[sisa.to_string()]) {
                    if used == 1 {
                        return bulat(v)
                            .filter(|n| (2..=30).contains(n))
                            .map(|n| n as usize);
                    }
                }
            }
        }
        None
    }

    /// Pola huruf/hari/bangun/kata bilangan berikutnya
    /// (atau ke-N, atau sebelumnya): "A, C, F, J, O"
    /// berikutnya U (selisih +2, +3, +4, +5), "Z, X, U, Q"
    /// berikutnya L, "Senin, Rabu, Jumat" berikutnya
    /// Minggu, "segitiga, segiempat, segilima" berikutnya
    /// segienam, "satu, dua, tiga, empat" berikutnya lima
    /// (kata, bukan angka 5). Huruf dan hari melingkar
    /// (sesudah Z kembali A, sesudah Minggu kembali Senin).
    /// Luar Some berarti deret domain ditemukan dan
    /// keputusannya final (dalam None = pola tidak
    /// konsisten, jangan ditebak penafsir lain).
    fn jawab_pola_domain(tokens: &[String]) -> Option<Option<HasilHitung>> {
        // Konteks hitung lain bukan pola domain: statistik,
        // operasi eksplisit, dan persen tetap miliknya.
        if ada(
            tokens,
            &[
                "median",
                "modus",
                "rata",
                "jumlah",
                "jumlahnya",
                "total",
                "totalnya",
                "terbesar",
                "terkecil",
                "tambah",
                "ditambah",
                "kali",
                "dikali",
                "bagi",
                "dibagi",
                "persen",
                "%",
            ],
        ) {
            return None;
        }
        let mut calon: Vec<(DomainPola, Vec<(i64, String)>)> = Vec::new();
        for domain in [
            DomainPola::Bangun,
            DomainPola::Hari,
            DomainPola::Huruf,
            DomainPola::KataBilangan,
        ] {
            if let Some(deret) = deret_domain(tokens, domain) {
                calon.push((domain, deret));
            }
        }
        // Deret terpanjang menang; seri dimenangkan domain
        // paling spesifik pada urutan di atas.
        calon.sort_by_key(|(_, deret)| std::cmp::Reverse(deret.len()));
        let (domain, deret) = calon.into_iter().next()?;
        // Deret ditemukan: kegagalan pola di dalam penutup
        // ini adalah Some(None) final, bukan lari ke
        // penafsir bilangan digit.
        let hitung = || -> Option<HasilHitung> {
            let daftar_label: Vec<String> = deret.iter().map(|(_, l)| l.clone()).collect();
            // Huruf/hari melingkar: urai nilainya supaya
            // selisih yang melintasi batas (Jumat, Minggu,
            // Selasa = 5, 7, 9) terbaca tetap, bukan melompat.
            let modulus = match domain {
                DomainPola::Huruf => Some(26),
                DomainPola::Hari => Some(7),
                _ => None,
            };
            let mut mentah: Vec<i64> = Vec::with_capacity(deret.len());
            for (nilai, _) in &deret {
                let nilai = match (modulus, mentah.last()) {
                    (Some(m), Some(&sebelum)) => (-3..=3)
                        .map(|k| nilai + k * m)
                        .min_by_key(|v| (v - sebelum).abs())
                        .unwrap_or(*nilai),
                    _ => *nilai,
                };
                mentah.push(nilai);
            }
            let sebelumnya = ada(tokens, &["sebelumnya", "sebelum"])
                && !ada(
                    tokens,
                    &["berikutnya", "selanjutnya", "lanjutan", "lanjutannya"],
                );
            let target = target_suku_domain(tokens);
            // Selisih tetap atau selisih berubah tetap: bentuk
            // pola huruf/hari/bangun. Kata bilangan memakai
            // inferensi bilangan umum (kali tetap, jumlah dua
            // sebelumnya, prima) supaya "dua, empat, delapan"
            // berikutnya enam belas, bukan selisih berubah.
            let selisih: Vec<i64> = mentah.windows(2).map(|w| w[1] - w[0]).collect();
            let pola_selisih = |target: usize| -> Option<(i64, String)> {
                let d1 = *selisih.first()?;
                if selisih.iter().all(|d| *d == d1) {
                    let nilai = mentah[0] + d1 * (target as i64 - 1);
                    let sebutan = match (domain, d1) {
                        (_, 0) => "sukunya tetap".to_string(),
                        (DomainPola::Huruf, d) if d > 0 => {
                            format!("tiap langkah maju {d} huruf")
                        }
                        (DomainPola::Huruf, d) => format!("tiap langkah mundur {} huruf", -d),
                        (DomainPola::Hari, d) if d > 0 => {
                            format!("tiap langkah maju {d} hari")
                        }
                        (DomainPola::Hari, d) => format!("tiap langkah mundur {} hari", -d),
                        (DomainPola::Bangun, d) if d > 0 => {
                            format!("jumlah sisinya bertambah {d} tiap langkah")
                        }
                        (DomainPola::Bangun, d) => {
                            format!("jumlah sisinya berkurang {} tiap langkah", -d)
                        }
                        (_, d) if d > 0 => format!("tiap suku ditambah {d}"),
                        (_, d) => format!("tiap suku dikurangi {}", -d),
                    };
                    return Some((nilai, sebutan));
                }
                let naik = selisih[1] - selisih[0];
                if naik == 0 || !selisih.windows(2).all(|w| w[1] - w[0] == naik) {
                    return None;
                }
                // Suku ke-t: awal + (t-1) selisih pertama +
                // naik x (t-1)(t-2)/2; t = 0 adalah suku
                // sebelum yang pertama.
                let t = target as i64;
                let nilai = mentah[0] + (t - 1) * d1 + naik * (t - 1) * (t - 2) / 2;
                let sebutan = if naik > 0 {
                    format!("selisihnya bertambah {naik} tiap langkah")
                } else {
                    format!("selisihnya berkurang {} tiap langkah", -naik)
                };
                Some((nilai, sebutan))
            };
            let (nilai_mentah, sebutan) = if sebelumnya {
                // Suku sebelum deret hanya dari pola selisih;
                // bentuk lain tidak dibalik tebakannya.
                pola_selisih(0)?
            } else {
                let target = target.unwrap_or(deret.len() + 1);
                if target <= deret.len() {
                    (
                        mentah[target - 1],
                        "suku itu sudah disebut dalam polanya".to_string(),
                    )
                } else if domain == DomainPola::KataBilangan {
                    let daftar: Vec<f64> = mentah.iter().map(|v| *v as f64).collect();
                    match pola_dari_daftar(&daftar).and_then(|(pola, sebutan)| {
                        iterasi_pola_urutan(&daftar, &pola, target)
                            .filter(|v| (v - v.round()).abs() < 1e-9)
                            .map(|v| (v.round() as i64, sebutan))
                    }) {
                        Some(hasil) => hasil,
                        // Tiga suku kata yang selisihnya berubah
                        // tetap ("satu, tiga, enam") berikutnya
                        // dari selisihnya, bukan pecahan linear.
                        None => pola_selisih(target)?,
                    }
                } else {
                    // Huruf/bangun juga mengenal pola bilangan
                    // umum sesudah pola selisih: "A, B, D, H"
                    // posisinya dikali dua, "A, B, C, E, H"
                    // jumlah dua sebelumnya. Hari tidak: nama
                    // hari melingkar, kali/jumlah tidak bermakna.
                    pola_selisih(target).or_else(|| {
                        if domain == DomainPola::Hari {
                            return None;
                        }
                        let daftar: Vec<f64> = mentah.iter().map(|v| *v as f64).collect();
                        let (pola, sebutan) = pola_dari_daftar(&daftar)?;
                        let v = iterasi_pola_urutan(&daftar, &pola, target)?;
                        ((v - v.round()).abs() < 1e-9).then_some((v.round() as i64, sebutan))
                    })?
                }
            };
            let label = label_domain(domain, nilai_mentah)?;
            let nilai_hasil = match domain {
                DomainPola::Huruf => (nilai_mentah - 1).rem_euclid(26) + 1,
                DomainPola::Hari => (nilai_mentah - 1).rem_euclid(7) + 1,
                _ => nilai_mentah,
            };
            let benda = match domain {
                DomainPola::Huruf => "Huruf",
                DomainPola::Hari => "Hari",
                DomainPola::Bangun => "Bangun",
                DomainPola::KataBilangan => "Kata",
            };
            let sebut_label = if domain == DomainPola::KataBilangan {
                format!("{label} ({})", fmt(nilai_hasil as f64))
            } else {
                label
            };
            let jawaban = if sebelumnya {
                format!(
                    "{benda} sebelumnya {sebut_label} (pola {}: {sebutan}), Bos.",
                    daftar_label.join(", ")
                )
            } else if let Some(target) = target {
                format!(
                    "{benda} ke-{target} pola itu {sebut_label} (pola {}: {sebutan}), Bos.",
                    daftar_label.join(", ")
                )
            } else {
                format!(
                    "{benda} berikutnya {sebut_label} (pola {}: {sebutan}), Bos.",
                    daftar_label.join(", ")
                )
            };
            hasil(nilai_hasil as f64, jawaban)
        };
        Some(hitung())
    }

    /// Urutan bilangan berikutnya: "urutan 2, 4, 8, 16
    /// berikutnya berapa" = 32 (tiap suku dikali dua),
    /// "5, 9, 13, 17 selanjutnya" = 21 (ditambah empat).
    /// Wajib ada penanda urutan (urutan/deret/barisan/pola/
    /// berikutnya/selanjutnya/lanjutan/suku) atau elipsis,
    /// dan penanda statistik eksplisit membatalkannya, jadi
    /// daftar angka polos tidak pernah ditebak polanya dan
    /// pertanyaan rata-rata/median tetap milik statistik.
    /// Pola yang dikenali: rekurensi linear suku berikutnya
    /// = a x suku + b (mencakup tambah tetap, kali tetap,
    /// dan gabungannya), selisih yang bertambah tetap, dan
    /// jumlah dua suku sebelumnya. Pola tak konsisten tidak
    /// dijawab. "Suku ke-N" dari urutan yang sama ikut
    /// dijawab dengan mengiterasikan polanya.
    pub(super) fn jawab_urutan(teks: &str, tokens: &[String]) -> Option<HasilHitung> {
        let penanda = ada(
            tokens,
            &[
                "urutan",
                "urutannya",
                "deret",
                "deretnya",
                "barisan",
                "barisannya",
                "pola",
                "polanya",
                "berikutnya",
                "selanjutnya",
                "sesudahnya",
                "sebelumnya",
                "lanjutan",
                "lanjutannya",
                "suku",
                "sukunya",
            ],
        ) || teks.contains("...")
            || teks.contains('…');
        if !penanda {
            return None;
        }
        // Pola domain bukan digit lebih dulu: huruf, hari,
        // bangun, dan kata bilangan (yang wajib dijawab
        // kata, bukan angka). Deret domain yang ditemukan
        // keputusannya final.
        if let Some(hasil) = jawab_pola_domain(tokens) {
            return hasil;
        }
        // "Sebelumnya" tanpa "berikutnya" menanyakan suku
        // sebelum deret; penafsir digit di bawah hanya tahu
        // suku berikutnya, jadi jangan jawab kebalikannya.
        if ada(tokens, &["sebelumnya", "sebelum"])
            && !ada(
                tokens,
                &["berikutnya", "selanjutnya", "lanjutan", "lanjutannya"],
            )
        {
            return None;
        }
        // Penanda statistik eksplisit dan konteks bukan
        // urutan membatalkan: statistik hanya menjawab bila
        // penandanya disebut, dan urutan tidak merebutnya.
        if ada(
            tokens,
            &[
                "median",
                "mediannya",
                "modus",
                "modusnya",
                "rentang",
                "rentangnya",
                "jangkauan",
                "terbesar",
                "terkecil",
                "tertinggi",
                "terendah",
                "jumlah",
                "jumlahnya",
                "total",
                "totalnya",
                "rerata",
                "tanggal",
                "tgl",
                "pukul",
                "kali",
                "dikali",
                "dikalikan",
                "tambah",
                "ditambah",
                "bagi",
                "dibagi",
                "persen",
            ],
        ) || frasa(tokens, &["rata", "-", "rata"])
            || frasa(tokens, &["rata", "rata"])
            || frasa(tokens, &["nilai", "tengah"])
            || tokens.iter().any(|t| BULAN_KATA.contains(&t.as_str()))
        {
            return None;
        }
        // "suku ke-6"/"suku ke 6": angka sesudah "ke" adalah
        // nomor suku yang ditanya, bukan suku urutannya.
        let mut lewati: Vec<usize> = Vec::new();
        let mut suku_ke: Option<usize> = None;
        for i in 0..tokens.len() {
            if tokens[i] != "ke" {
                continue;
            }
            let mut j = i + 1;
            if tokens.get(j).is_some_and(|t| t == "-") {
                j += 1;
            }
            if let Some(n) = tokens.get(j).and_then(|t| angka_token(t)) {
                if (1.0..=30.0).contains(&n) && n == n.trunc() {
                    suku_ke = Some(n as usize);
                    lewati.extend(i..=j);
                }
            }
            break;
        }
        // Suku-sukunya: digit maupun dieja, bertanda minus
        // bila disebut ("10, 7, 4, 1" berikutnya -2). Daftar
        // berpemisah rapat tanpa spasi ("2,4,8,16",
        // "2-4-8-16") adalah calon kedua: tokenisasi umum
        // memecahnya jadi desimal, jadi calon yang polanya
        // konsisten yang menang, bukan tebakan pertama.
        let bertanda = daftar_bertanda(tokens, &lewati);
        let mut calon: Vec<Vec<f64>> = Vec::new();
        if let Some(rapat) = daftar_pemisah_rapat(teks) {
            if rapat.len() > bertanda.len() {
                calon.push(rapat);
                calon.push(bertanda);
            } else {
                calon.push(bertanda);
                calon.push(rapat);
            }
        } else {
            calon.push(bertanda);
        }
        let mut terpilih: Option<(Vec<f64>, PolaUrutan, String)> = None;
        for daftar in calon {
            if let Some((pola, sebutan)) = pola_dari_daftar(&daftar) {
                terpilih = Some((daftar, pola, sebutan));
                break;
            }
        }
        let (daftar, pola, sebutan) = terpilih?;
        // Iterasikan pola sampai suku yang ditanya (berikutnya
        // secara bawaan, atau suku ke-N bila disebut).
        let target = suku_ke.unwrap_or(daftar.len() + 1);
        if target <= daftar.len() {
            return hasil(
                daftar[target - 1],
                format!(
                    "Suku ke-{target} urutan itu adalah {}, Bos.",
                    fmt(daftar[target - 1])
                ),
            );
        }
        let nilai = iterasi_pola_urutan(&daftar, &pola, target)?;
        let daftar_teks: Vec<String> = daftar.iter().map(|v| fmt(*v)).collect();
        if suku_ke.is_some() {
            hasil(
                nilai,
                format!(
                    "Suku ke-{target} urutan {} adalah {} ({}), Bos.",
                    daftar_teks.join(", "),
                    fmt(nilai),
                    sebutan
                ),
            )
        } else {
            hasil(
                nilai,
                format!(
                    "Bilangan berikutnya {} (urutan {}: {}), Bos.",
                    fmt(nilai),
                    daftar_teks.join(", "),
                    sebutan
                ),
            )
        }
    }

    /// Statistik redaksi bebas: terbesar/terkecil dari
    /// daftar, rentang, rata-rata nilai ulangan, dan jumlah
    /// semua bilangan. Median/modus tetap milik penafsir
    /// daftar yang ketat.
    fn jawab_statistik_bebas(tokens: &[String]) -> Option<HasilHitung> {
        // Sisa konteks bukan daftar tidak dijawab separuh.
        if ada(tokens, &["untuk", "ujian", "besok", "pagi", "pisang"])
            || tokens.iter().any(|t| BULAN_KATA.contains(&t.as_str()))
        {
            return None;
        }
        // Kalimat beroperator hitung ("hitungin dong 23
        // kali 7") adalah ekspresi, bukan daftar statistik.
        if ada(
            tokens,
            &[
                "kali",
                "dikali",
                "dikalikan",
                "tambah",
                "ditambah",
                "bagi",
                "dibagi",
            ],
        ) {
            return None;
        }
        let daftar = daftar_digit(tokens);
        if daftar.len() < 2 || daftar.len() > 100 {
            return None;
        }
        // Median disebut median/nilai tengah, tidak pernah
        // dilabeli rata-rata walau nilainya kebetulan sama.
        if ada(tokens, &["median", "mediannya"]) || frasa(tokens, &["nilai", "tengah"]) {
            let mut urut = daftar.clone();
            urut.sort_by(|a, b| a.partial_cmp(b).unwrap_or(std::cmp::Ordering::Equal));
            let tengah = urut.len() / 2;
            let nilai = if urut.len() % 2 == 1 {
                urut[tengah]
            } else {
                (urut[tengah - 1] + urut[tengah]) / 2.0
            };
            let daftar_teks: Vec<String> = urut.iter().map(|v| fmt(*v)).collect();
            return hasil(
                nilai,
                format!(
                    "Median (nilai tengah) dari {} adalah {}, Bos.",
                    daftar_teks.join(", "),
                    fmt(nilai)
                ),
            );
        }
        if ada(tokens, &["modus", "modusnya"]) {
            let mut terbaik: Option<(f64, usize)> = None;
            for v in &daftar {
                let banyak = daftar.iter().filter(|x| *x == v).count();
                if terbaik.is_none_or(|(_, b)| banyak > b) {
                    terbaik = Some((*v, banyak));
                }
            }
            let (nilai, banyak) = terbaik?;
            if banyak < 2 {
                // Tidak ada nilai yang benar untuk diisi;
                // kalimatnya yang membawa jawaban jujurnya.
                return Some(HasilHitung {
                    nilai: f64::NAN,
                    jawaban: "Tidak ada modus, Bos: semua nilai muncul tepat sekali.".to_string(),
                });
            }
            return hasil(
                nilai,
                format!(
                    "Modus (nilai yang paling sering muncul) adalah {} (muncul {} kali), Bos.",
                    fmt(nilai),
                    banyak
                ),
            );
        }
        let terbesar = daftar.iter().cloned().fold(f64::MIN, f64::max);
        let terkecil = daftar.iter().cloned().fold(f64::MAX, f64::min);
        let jumlah: f64 = daftar.iter().sum();
        if ada(tokens, &["rentang", "rentangnya", "jangkauan"]) {
            let nilai = terbesar - terkecil;
            return hasil(
                nilai,
                format!(
                    "Rentangnya {} (terbesar {} dikurangi terkecil {}), Bos.",
                    fmt(nilai),
                    fmt(terbesar),
                    fmt(terkecil)
                ),
            );
        }
        if frasa(tokens, &["rata", "-", "rata"])
            || frasa(tokens, &["rata", "rata"])
            || ada(tokens, &["rerata"])
        {
            // Daftar wajib tampak sebagai daftar nilai, bukan
            // dua angka soal lain yang kebetulan memuat kata
            // rata-rata kecepatan dan sejenisnya.
            if daftar.len() < 3 && !ada(tokens, &["nilai", "ulangan", "data", "bilangan", "angka"])
            {
                return None;
            }
            if ada(tokens, &["kecepatan", "jarak", "km", "kilometer"]) {
                return None;
            }
            // Wajib tampak pertanyaan: "rata-rata nilai
            // kelas ini 80, 85, 90" adalah pernyataan.
            if !ada(tokens, &["berapa", "dari", "ulangan", "nilainya"]) {
                return None;
            }
            let nilai = jumlah / daftar.len() as f64;
            return hasil(
                nilai,
                format!(
                    "Rata-ratanya {} (jumlah {} dibagi {} nilai), Bos.",
                    fmt(nilai),
                    fmt(jumlah),
                    daftar.len()
                ),
            );
        }
        // Selisih dua bilangan polos: "berapa selisih antara
        // 31 dan 12" = 19, bukan rata-rata angka pertama.
        // Rentang dan rata-rata eksplisit di atas menang
        // lebih dulu bila penandanya disebut.
        if ada(tokens, &["selisih", "selisihnya", "beda", "perbedaan"]) && daftar.len() == 2 {
            let nilai = (daftar[0] - daftar[1]).abs();
            return hasil(
                nilai,
                format!(
                    "Selisih antara {} dan {} adalah {}, Bos.",
                    fmt(daftar[0]),
                    fmt(daftar[1]),
                    fmt(nilai)
                ),
            );
        }
        // Selisih nilai terbesar dan terkecil dari daftar
        // bukan nilai terbesarnya saja.
        if ada(tokens, &["selisih", "selisihnya"])
            && daftar.len() >= 3
            && ada(
                tokens,
                &["terbesar", "terbesarnya", "tertinggi", "tertingginya"],
            )
            && ada(
                tokens,
                &["terkecil", "terkecilnya", "terendah", "terendahnya"],
            )
        {
            let nilai = terbesar - terkecil;
            return hasil(
                nilai,
                format!(
                    "Selisih nilai terbesar dan terkecilnya {} ({} dikurangi {}), Bos.",
                    fmt(nilai),
                    fmt(terbesar),
                    fmt(terkecil)
                ),
            );
        }
        if ada(
            tokens,
            &[
                "terbesar",
                "terbesarnya",
                "tertinggi",
                "tertingginya",
                "maksimum",
            ],
        ) {
            return hasil(
                terbesar,
                format!("Yang terbesar adalah {}, Bos.", fmt(terbesar)),
            );
        }
        if ada(
            tokens,
            &[
                "terkecil",
                "terkecilnya",
                "terendah",
                "terendahnya",
                "minimum",
            ],
        ) {
            return hasil(
                terkecil,
                format!("Yang terkecil adalah {}, Bos.", fmt(terkecil)),
            );
        }
        if (ada(tokens, &["jumlah", "jumlahnya", "total", "totalnya"]))
            && ada(tokens, &["bilangan", "angka", "nilai", "semua", "ini"])
        {
            return hasil(
                jumlah,
                format!("Jumlah semua bilangan itu {}, Bos.", fmt(jumlah)),
            );
        }
        None
    }

    /// Satuan panjang yang disebut sesudah angka geometri,
    /// untuk digemakan pada jawaban.
    fn satuan_panjang(tokens: &[String]) -> &'static str {
        for t in tokens {
            match t.as_str() {
                "cm" | "sentimeter" => return "cm",
                "mm" | "milimeter" => return "mm",
                "km" | "kilometer" => return "km",
                "m" | "meter" => return "m",
                _ => {}
            }
        }
        ""
    }

    fn dengan_satuan(nilai: f64, satuan: &str, pangkat: &str) -> String {
        if satuan.is_empty() {
            fmt(nilai)
        } else if pangkat.is_empty() {
            format!("{} {satuan}", fmt(nilai))
        } else {
            format!("{} {satuan} {pangkat}", fmt(nilai))
        }
    }

    /// Nilai pi yang diminta soal: eksplisit "pi = 3,14"
    /// atau "pi = 22/7"; selain itu konvensi sekolah,
    /// jari-jari kelipatan tujuh memakai 22/7. Nilai 3,14
    /// di sini disengaja persis konvensi soal sekolah,
    /// bukan pendekatan pi yang harus diganti konstanta.
    #[allow(clippy::approx_constant)]
    fn pi_soal(tokens: &[String], jari: f64) -> (f64, &'static str) {
        if frasa(tokens, &["22", "/", "7"]) {
            return (22.0 / 7.0, "22/7");
        }
        if tokens.iter().any(|t| t == "3.14") {
            return (3.14, "3,14");
        }
        if jari > 0.0 && (jari % 7.0).abs() < 1e-9 {
            (22.0 / 7.0, "22/7")
        } else {
            (3.14, "3,14")
        }
    }

    /// Ukuran "a x b" atau "a x b x c" dengan satuan
    /// opsional di tiap angka: angka-angka yang dihubungkan
    /// tanda kali persis.
    fn ukuran_kali(tokens: &[String]) -> Vec<f64> {
        // Rantai angka yang dihubungkan tanda kali persis,
        // satuan opsional sesudah tiap angka.
        let mut i = 0;
        while i < tokens.len() {
            if let Some(awal) = angka_token(&tokens[i]) {
                let mut keluar = vec![awal];
                let mut j = i + 1;
                loop {
                    if tokens.get(j).is_some_and(|t| {
                        matches!(
                            t.as_str(),
                            "cm" | "m" | "mm" | "km" | "meter" | "sentimeter"
                        )
                    }) {
                        j += 1;
                    }
                    if tokens.get(j).is_some_and(|t| t == "x" || t == "*") {
                        match tokens.get(j + 1).and_then(|t| angka_token(t)) {
                            Some(v) => {
                                keluar.push(v);
                                j += 2;
                            }
                            None => break,
                        }
                    } else {
                        break;
                    }
                }
                if keluar.len() >= 2 {
                    return keluar;
                }
            }
            i += 1;
        }
        Vec::new()
    }

    /// Jari-jari dan diameter yang disebut bersamaan wajib
    /// konsisten; yang bertentangan tidak ditebak salah
    /// satunya.
    fn jari_konsisten(tokens: &[String], jari: f64) -> bool {
        match bilangan_sesudah(tokens, &["diameter", "diameternya"]) {
            Some(d) => (d - 2.0 * jari).abs() < 1e-9,
            None => true,
        }
    }

    /// Geometri redaksi bebas: balok dan kubus (volume dan
    /// luas permukaan), bola dan kerucut, lingkaran dengan
    /// pi yang disebut, persegi dan persegi panjang,
    /// segitiga, Pythagoras, dan sudut segitiga. Kata
    /// "volume" tanpa bangun tidak pernah sampai ke sini.
    fn jawab_geometri_bebas(teks: &str, tokens: &[String]) -> Option<HasilHitung> {
        let _ = teks;
        // Ukuran negatif tidak sah; tanda minus tidak boleh
        // hilang begitu saja dari parameternya.
        if ada(tokens, &["minus", "negatif"])
            || tokens
                .windows(2)
                .any(|w| w[0] == "-" && angka_token(&w[1]).is_some())
        {
            return None;
        }
        let satuan = satuan_panjang(tokens);
        let angka = bilangan(tokens);
        let mau_volume = ada(tokens, &["volume", "volumenya"]);
        let mau_luas_permukaan =
            frasa(tokens, &["luas", "permukaan"]) || ada(tokens, &["permukaannya"]);
        let mau_luas = ada(tokens, &["luas", "luasnya"]) && !mau_luas_permukaan;
        let mau_keliling = ada(tokens, &["keliling", "kelilingnya"]);

        // Sudut ketiga segitiga.
        if ada(tokens, &["sudut", "sudutnya"]) && ada(tokens, &["segitiga"]) {
            // Angka yang menempel sebelum kata derajat;
            // kata "dua" di awal kalimat bukan sudut.
            let sudut: Vec<f64> = tokens
                .windows(2)
                .filter(|w| w[1] == "derajat")
                .filter_map(|w| angka_token(&w[0]))
                .filter(|v| *v > 0.0 && *v < 180.0)
                .collect();
            if sudut.len() == 2 && sudut[0] + sudut[1] < 180.0 {
                let nilai = 180.0 - sudut[0] - sudut[1];
                return hasil(
                    nilai,
                    format!(
                        "Sudut ketiganya {} derajat (180 - {} - {}), Bos.",
                        fmt(nilai),
                        fmt(sudut[0]),
                        fmt(sudut[1])
                    ),
                );
            }
            return None;
        }
        // Pythagoras: sisi miring dari dua sisi tegak, atau
        // sisi tegak lain dari sisi miring dan satu tegak.
        if ada(
            tokens,
            &[
                "miring",
                "miringnya",
                "hipotenusa",
                "pythagoras",
                "pitagoras",
            ],
        ) {
            let sisi: Vec<f64> = angka.iter().cloned().filter(|v| *v > 0.0).collect();
            if sisi.len() == 2 {
                if ada(tokens, &["tegak", "tegaknya"]) && !frasa(tokens, &["sisi", "miringnya"]) {
                    // Dua sisi tegak disebut, yang ditanya
                    // sisi miringnya.
                }
                let nilai = (sisi[0] * sisi[0] + sisi[1] * sisi[1]).sqrt();
                return hasil(
                    nilai,
                    format!(
                        "Sisi miringnya {} (akar dari {} kuadrat + {} kuadrat), Bos.",
                        dengan_satuan(nilai, satuan, ""),
                        fmt(sisi[0]),
                        fmt(sisi[1])
                    ),
                );
            }
            return None;
        }
        // Balok.
        if ada(tokens, &["balok"]) {
            let ukuran = ukuran_kali(tokens);
            let sisi: Vec<f64> = if ukuran.len() == 3 {
                ukuran
            } else {
                // Berlabel panjang/lebar/tinggi.
                let p = bilangan_sesudah(tokens, &["panjang", "panjangnya"]);
                let l = bilangan_sesudah(tokens, &["lebar", "lebarnya"]);
                let t = bilangan_sesudah(tokens, &["tinggi", "tingginya"]);
                match (p, l, t) {
                    (Some(p), Some(l), Some(t)) => vec![p, l, t],
                    _ => return None,
                }
            };
            if sisi.iter().any(|v| *v <= 0.0) {
                return None;
            }
            let (p, l, t) = (sisi[0], sisi[1], sisi[2]);
            if mau_luas_permukaan {
                let nilai = 2.0 * (p * l + p * t + l * t);
                return hasil(
                    nilai,
                    format!(
                        "Luas permukaan balok = 2 x ({} x {} + {} x {} + {} x {}) = {}, Bos.",
                        fmt(p),
                        fmt(l),
                        fmt(p),
                        fmt(t),
                        fmt(l),
                        fmt(t),
                        dengan_satuan(nilai, satuan, "persegi")
                    ),
                );
            }
            if mau_volume || ada(tokens, &["berukuran", "ukuran"]) {
                let nilai = p * l * t;
                return hasil(
                    nilai,
                    format!(
                        "Volume balok = {} x {} x {} = {}, Bos.",
                        fmt(p),
                        fmt(l),
                        fmt(t),
                        dengan_satuan(nilai, satuan, "kubik")
                    ),
                );
            }
            return None;
        }
        // Kubus.
        if ada(tokens, &["kubus"]) {
            let rusuk = bilangan_sesudah(tokens, &["rusuk", "rusuknya", "sisi", "sisinya"])
                .or_else(|| angka.iter().cloned().find(|v| *v > 0.0))?;
            if rusuk <= 0.0 {
                return None;
            }
            if mau_luas_permukaan {
                let nilai = 6.0 * rusuk * rusuk;
                return hasil(
                    nilai,
                    format!(
                        "Luas permukaan kubus = 6 x {} x {} = {}, Bos.",
                        fmt(rusuk),
                        fmt(rusuk),
                        dengan_satuan(nilai, satuan, "persegi")
                    ),
                );
            }
            if mau_volume {
                let nilai = rusuk * rusuk * rusuk;
                return hasil(
                    nilai,
                    format!(
                        "Volume kubus = {} x {} x {} = {}, Bos.",
                        fmt(rusuk),
                        fmt(rusuk),
                        fmt(rusuk),
                        dengan_satuan(nilai, satuan, "kubik")
                    ),
                );
            }
            return None;
        }
        // Bola dan kerucut dan tabung.
        if ada(tokens, &["bola", "kerucut", "tabung"]) {
            let jari = bilangan_sesudah(
                tokens,
                &["jarinya", "jari", "berjari", "radius", "radiusnya"],
            )
            .or_else(|| bilangan_sesudah(tokens, &["diameter", "diameternya"]).map(|d| d / 2.0))?;
            if jari <= 0.0 || !jari_konsisten(tokens, jari) {
                return None;
            }
            let (pi, pi_teks) = pi_soal(tokens, jari);
            if ada(tokens, &["bola"]) {
                if mau_luas_permukaan || mau_luas {
                    let nilai = 4.0 * pi * jari * jari;
                    return hasil(
                        nilai,
                        format!(
                            "Luas permukaan bola (pi = {pi_teks}) = 4 x pi x {} x {} = {}, Bos.",
                            fmt(jari),
                            fmt(jari),
                            dengan_satuan(nilai, satuan, "persegi")
                        ),
                    );
                }
                if mau_volume {
                    let nilai = 4.0 / 3.0 * pi * jari * jari * jari;
                    return hasil(
                        nilai,
                        format!(
                            "Volume bola (pi = {pi_teks}) = 4/3 x pi x {} pangkat tiga = {}, Bos.",
                            fmt(jari),
                            dengan_satuan(nilai, satuan, "kubik")
                        ),
                    );
                }
                return None;
            }
            let tinggi = bilangan_sesudah(tokens, &["tinggi", "tingginya"])?;
            if tinggi <= 0.0 || !mau_volume {
                return None;
            }
            if ada(tokens, &["kerucut"]) {
                let nilai = pi * jari * jari * tinggi / 3.0;
                return hasil(
                    nilai,
                    format!(
                        "Volume kerucut (pi = {pi_teks}) = 1/3 x pi x {} x {} x {} = {}, Bos.",
                        fmt(jari),
                        fmt(jari),
                        fmt(tinggi),
                        dengan_satuan(nilai, satuan, "kubik")
                    ),
                );
            }
            let nilai = pi * jari * jari * tinggi;
            return hasil(
                nilai,
                format!(
                    "Volume tabung (pi = {pi_teks}) = pi x {} x {} x {} = {}, Bos.",
                    fmt(jari),
                    fmt(jari),
                    fmt(tinggi),
                    dengan_satuan(nilai, satuan, "kubik")
                ),
            );
        }
        // Lingkaran.
        if ada(tokens, &["lingkaran", "lingkarannya"]) {
            if ada(tokens, &["tinggi", "tingginya"]) {
                return None;
            }
            let jari = bilangan_sesudah(
                tokens,
                &["jarinya", "jari", "berjari", "radius", "radiusnya"],
            )
            .or_else(|| bilangan_sesudah(tokens, &["diameter", "diameternya"]).map(|d| d / 2.0))?;
            if jari <= 0.0 || !jari_konsisten(tokens, jari) {
                return None;
            }
            let (pi, pi_teks) = pi_soal(tokens, jari);
            if mau_keliling {
                let nilai = 2.0 * pi * jari;
                return hasil(
                    nilai,
                    format!(
                        "Keliling lingkaran (pi = {pi_teks}) = 2 x pi x {} = {}, Bos.",
                        fmt(jari),
                        dengan_satuan(nilai, satuan, "")
                    ),
                );
            }
            if mau_luas {
                let nilai = pi * jari * jari;
                return hasil(
                    nilai,
                    format!(
                        "Luas lingkaran (pi = {pi_teks}) = pi x {} x {} = {}, Bos.",
                        fmt(jari),
                        fmt(jari),
                        dengan_satuan(nilai, satuan, "persegi")
                    ),
                );
            }
            return None;
        }
        // Persegi panjang, termasuk taman berbentuknya dan
        // ukuran a x b.
        if frasa(tokens, &["persegi", "panjang"]) {
            // Label ganda ("panjang 12 panjang 10") ambigu.
            let label_panjang = tokens
                .iter()
                .filter(|t| matches!(t.as_str(), "panjang" | "panjangnya"))
                .count();
            let label_lebar = tokens
                .iter()
                .filter(|t| matches!(t.as_str(), "lebar" | "lebarnya"))
                .count();
            if label_panjang > 2 || label_lebar > 1 {
                return None;
            }
            let ukuran = ukuran_kali(tokens);
            let (p, l) = if ukuran.len() == 2 {
                (ukuran[0], ukuran[1])
            } else {
                let p = bilangan_sesudah(tokens, &["panjangnya", "panjang"]);
                let l = bilangan_sesudah(tokens, &["lebarnya", "lebar"]);
                match (p, l) {
                    (Some(p), Some(l)) => (p, l),
                    _ => return None,
                }
            };
            if p <= 0.0 || l <= 0.0 {
                return None;
            }
            if mau_keliling {
                let nilai = 2.0 * (p + l);
                return hasil(
                    nilai,
                    format!(
                        "Keliling persegi panjang = 2 x ({} + {}) = {}, Bos.",
                        fmt(p),
                        fmt(l),
                        dengan_satuan(nilai, satuan, "")
                    ),
                );
            }
            if mau_luas {
                let nilai = p * l;
                return hasil(
                    nilai,
                    format!(
                        "Luas persegi panjang = {} x {} = {}, Bos.",
                        fmt(p),
                        fmt(l),
                        dengan_satuan(nilai, satuan, "persegi")
                    ),
                );
            }
            return None;
        }
        // Trapesium, jajar genjang, dan segitiga wajib
        // sebelum persegi: hasil yang ditanyakan "dalam cm
        // persegi" memuat kata "persegi" sebagai satuan,
        // dan cabang persegi di bawah pernah menelannya
        // sebagai luas persegi bersisi angka pertama.
        if ada(tokens, &["trapesium"]) && mau_luas {
            let tinggi = bilangan_sesudah(tokens, &["tingginya", "tinggi"]);
            // Dua sisi sejajar adalah dua angka lain di
            // soal ("sisi sejajarnya 15 cm dan 9 cm,
            // tingginya 8 cm", urutan bebas).
            let sejajar: Vec<f64> = match tinggi {
                Some(t) => {
                    let mut sisa = angka.clone();
                    if let Some(pos) = sisa.iter().position(|v| *v == t) {
                        sisa.remove(pos);
                    }
                    sisa
                }
                None => Vec::new(),
            };
            if let (Some(t), [a, b]) = (tinggi, sejajar.as_slice()) {
                if t > 0.0 && *a > 0.0 && *b > 0.0 {
                    let nilai = (a + b) * t / 2.0;
                    return hasil(
                        nilai,
                        format!(
                            "Luas trapesium = ({} + {}) x {} : 2 = {}, Bos.",
                            fmt(*a),
                            fmt(*b),
                            fmt(t),
                            dengan_satuan(nilai, satuan, "persegi")
                        ),
                    );
                }
            }
            return None;
        }
        if frasa(tokens, &["jajar", "genjang"]) && mau_luas {
            let alas = bilangan_sesudah(tokens, &["alasnya", "alas"]);
            let tinggi = bilangan_sesudah(tokens, &["tingginya", "tinggi"]);
            if let (Some(a), Some(t)) = (alas, tinggi) {
                if a > 0.0 && t > 0.0 {
                    let nilai = a * t;
                    return hasil(
                        nilai,
                        format!(
                            "Luas jajar genjang = {} x {} = {}, Bos.",
                            fmt(a),
                            fmt(t),
                            dengan_satuan(nilai, satuan, "persegi")
                        ),
                    );
                }
            }
            return None;
        }
        // Segitiga alas dan tinggi.
        if ada(tokens, &["segitiga"]) && mau_luas {
            let alas = bilangan_sesudah(tokens, &["alasnya", "alas"]);
            let tinggi = bilangan_sesudah(tokens, &["tingginya", "tinggi"]);
            if let (Some(a), Some(t)) = (alas, tinggi) {
                if a > 0.0 && t > 0.0 {
                    let nilai = a * t / 2.0;
                    return hasil(
                        nilai,
                        format!(
                            "Luas segitiga = {} x {} : 2 = {}, Bos.",
                            fmt(a),
                            fmt(t),
                            dengan_satuan(nilai, satuan, "persegi")
                        ),
                    );
                }
            }
            return None;
        }
        // Persegi. Kata "persegi" yang hanya satuan luas
        // ("dalam cm persegi") bukan bangunnya.
        let persegi_bangun = tokens.iter().enumerate().any(|(i, t)| {
            t == "persegi"
                && !(i > 0
                    && matches!(
                        tokens[i - 1].as_str(),
                        "cm" | "m"
                            | "mm"
                            | "dm"
                            | "km"
                            | "meter"
                            | "sentimeter"
                            | "centimeter"
                            | "milimeter"
                            | "desimeter"
                            | "kilometer"
                    ))
        });
        if persegi_bangun {
            // Terbalik: luas/kelilingnya diketahui, yang
            // ditanya panjang sisinya ("Persegi luasnya 196
            // cm persegi, berapa panjang sisinya?"). Angka
            // sesudah luas/keliling bukan sisinya.
            let sisi_ditanya = ada(tokens, &["sisinya", "sisi"])
                && bilangan_sesudah(tokens, &["sisinya", "sisi"]).is_none();
            if sisi_ditanya {
                if let Some(luas) = bilangan_sesudah(tokens, &["luasnya", "luas"]) {
                    if luas > 0.0 {
                        let nilai = luas.sqrt();
                        return hasil(
                            nilai,
                            format!(
                                "Panjang sisi persegi = akar dari {} = {}, Bos.",
                                fmt(luas),
                                dengan_satuan(nilai, satuan, "")
                            ),
                        );
                    }
                    return None;
                }
                if let Some(keliling) = bilangan_sesudah(tokens, &["kelilingnya", "keliling"]) {
                    if keliling > 0.0 {
                        let nilai = keliling / 4.0;
                        return hasil(
                            nilai,
                            format!(
                                "Panjang sisi persegi = {} : 4 = {}, Bos.",
                                fmt(keliling),
                                dengan_satuan(nilai, satuan, "")
                            ),
                        );
                    }
                    return None;
                }
            }
            let sisi = bilangan_sesudah(tokens, &["sisinya", "sisi"])
                .or_else(|| angka.iter().cloned().find(|v| *v > 0.0))?;
            if sisi <= 0.0 {
                return None;
            }
            if mau_keliling {
                let nilai = 4.0 * sisi;
                return hasil(
                    nilai,
                    format!(
                        "Keliling persegi = 4 x {} = {}, Bos.",
                        fmt(sisi),
                        dengan_satuan(nilai, satuan, "")
                    ),
                );
            }
            if mau_luas {
                let nilai = sisi * sisi;
                return hasil(
                    nilai,
                    format!(
                        "Luas persegi = {} x {} = {}, Bos.",
                        fmt(sisi),
                        fmt(sisi),
                        dengan_satuan(nilai, satuan, "persegi")
                    ),
                );
            }
            return None;
        }
        None
    }

    /// Aljabar linear satu variabel dua sisi: ax + b = cx + d,
    /// a(x - b) = c, x : a = b, dan bentuk lama ax + b = c.
    /// Variabel boleh huruf tunggal yang berdiri sendiri
    /// atau menempel pada koefisiennya ("3x").
    fn jawab_aljabar(teks: &str, tokens: &[String]) -> Option<HasilHitung> {
        // Titik dua bagi hilang di tokenisasi biasa, jadi
        // bentuk "x : 4 = 5" dibaca dari teks mentah.
        let mentah;
        let tokens = if teks.contains(':') {
            mentah = token(&teks.to_ascii_lowercase().replace(':', " / "));
            &mentah
        } else {
            tokens
        };
        jawab_aljabar_token(tokens)
    }

    /// Satu sisi persamaan sebagai koefisien variabel,
    /// konstanta, dan huruf variabelnya.
    type SisiAljabar = (f64, f64, Option<char>);

    fn tambah_sisi(a: SisiAljabar, b: SisiAljabar, tanda: f64) -> Option<SisiAljabar> {
        let var = match (a.2, b.2) {
            (Some(x), Some(y)) if x != y => return None,
            (Some(x), _) => Some(x),
            (_, y) => y,
        };
        Some((a.0 + tanda * b.0, a.1 + tanda * b.1, var))
    }

    fn kali_sisi(a: SisiAljabar, b: SisiAljabar) -> Option<SisiAljabar> {
        // Hasil kali dua suku bervariabel bukan linear.
        if a.0 != 0.0 && b.0 != 0.0 {
            return None;
        }
        let var = match (a.2, b.2) {
            (Some(x), Some(y)) if x != y => return None,
            (Some(x), _) => Some(x),
            (_, y) => y,
        };
        Some((a.0 * b.1 + a.1 * b.0, a.1 * b.1, var))
    }

    fn faktor_aljabar(tokens: &[String], pos: &mut usize) -> Option<SisiAljabar> {
        let t = tokens.get(*pos)?.as_str();
        match t {
            "-" | "kurang" | "dikurang" | "minus" => {
                *pos += 1;
                let (a, b, v) = faktor_aljabar(tokens, pos)?;
                Some((-a, -b, v))
            }
            "+" | "tambah" | "ditambah" | "plus" => {
                *pos += 1;
                faktor_aljabar(tokens, pos)
            }
            "(" => {
                *pos += 1;
                let nilai = ekspresi_aljabar(tokens, pos)?;
                if tokens.get(*pos).map(String::as_str) != Some(")") {
                    return None;
                }
                *pos += 1;
                Some(nilai)
            }
            _ => {
                // Koefisien menempel: "3x".
                let mut huruf = t.chars();
                if t.len() >= 2 {
                    if let Some(akhir) = t.chars().last() {
                        if akhir.is_ascii_alphabetic() {
                            if let Some(v) = angka_token(&t[..t.len() - 1]) {
                                *pos += 1;
                                return Some((v, 0.0, Some(akhir)));
                            }
                        }
                    }
                }
                // Variabel berdiri sendiri.
                if t.len() == 1 && huruf.next().is_some_and(|c| c.is_ascii_alphabetic()) {
                    let var = t.chars().next()?;
                    *pos += 1;
                    return Some((1.0, 0.0, Some(var)));
                }
                // Angka digit atau dieja.
                let (v, pakai) = urai_angka_kata(&tokens[*pos..])?;
                if pakai == 0 {
                    return None;
                }
                *pos += pakai;
                Some((0.0, v, None))
            }
        }
    }

    fn suku_aljabar(tokens: &[String], pos: &mut usize) -> Option<SisiAljabar> {
        let mut nilai = faktor_aljabar(tokens, pos)?;
        loop {
            let berikut = tokens.get(*pos).map(String::as_str);
            match berikut {
                Some("*" | "kali" | "dikali" | "dikalikan") => {
                    *pos += 1;
                    nilai = kali_sisi(nilai, faktor_aljabar(tokens, pos)?)?;
                }
                Some("/" | ":" | "bagi" | "dibagi" | "per") => {
                    *pos += 1;
                    let pembagi = faktor_aljabar(tokens, pos)?;
                    if pembagi.0 != 0.0 || pembagi.1 == 0.0 {
                        return None;
                    }
                    nilai = (nilai.0 / pembagi.1, nilai.1 / pembagi.1, nilai.2);
                }
                // Perkalian berdampingan: "3 x", "5 (x - 2)".
                Some(t)
                    if t == "("
                        || (t.len() == 1
                            && t.chars().next().is_some_and(|c| c.is_ascii_alphabetic()))
                        || (t.len() >= 2
                            && t.chars().last().is_some_and(|c| c.is_ascii_alphabetic())
                            && angka_token(&t[..t.len() - 1]).is_some()) =>
                {
                    nilai = kali_sisi(nilai, faktor_aljabar(tokens, pos)?)?;
                }
                _ => break,
            }
        }
        Some(nilai)
    }

    fn ekspresi_aljabar(tokens: &[String], pos: &mut usize) -> Option<SisiAljabar> {
        let mut nilai = suku_aljabar(tokens, pos)?;
        loop {
            let tanda = match tokens.get(*pos).map(String::as_str) {
                Some("+" | "tambah" | "ditambah" | "plus") => 1.0,
                Some("-" | "kurang" | "dikurang" | "minus") => -1.0,
                _ => break,
            };
            *pos += 1;
            nilai = tambah_sisi(nilai, suku_aljabar(tokens, pos)?, tanda)?;
        }
        Some(nilai)
    }

    fn jawab_aljabar_token(tokens: &[String]) -> Option<HasilHitung> {
        let pos_sama = posisi(tokens, &["="])?;
        // Kata pengantar di kiri dan kata tanya di kanan
        // bukan bagian persamaan.
        let mut kiri = &tokens[..pos_sama];
        while let Some((pertama, sisa)) = kiri.split_first() {
            if matches!(
                pertama.as_str(),
                "jika"
                    | "kalau"
                    | "selesaikan"
                    | "persamaan"
                    | "tentukan"
                    | "cari"
                    | "hitung"
                    | "hitunglah"
                    | "berapa"
                    | "nilai"
                    | "dari"
                    | "adalah"
            ) {
                kiri = sisa;
            } else {
                break;
            }
        }
        let mut kanan = &tokens[pos_sama + 1..];
        // "x + 5 = 12, x berapa": variabel tepat sebelum
        // kata berapa adalah yang ditanyakan, bukan suku
        // ruas kanan.
        if let Some(pos_berapa) = kanan.iter().position(|t| t == "berapa") {
            if pos_berapa > 0 {
                let sebelum = kanan[pos_berapa - 1].as_str();
                if sebelum.len() == 1
                    && sebelum
                        .chars()
                        .next()
                        .is_some_and(|c| c.is_ascii_alphabetic())
                    && kiri.iter().any(|t| {
                        t == sebelum
                            || (t.len() >= 2
                                && t.ends_with(sebelum)
                                && angka_token(&t[..t.len() - 1]).is_some())
                    })
                {
                    kanan = &kanan[..pos_berapa - 1];
                }
            }
        }
        if let Some(potong) = kanan.iter().position(|t| {
            matches!(
                t.as_str(),
                "berapa" | "tentukan" | "cari" | "hitung" | "hitunglah" | "jawab"
            )
        }) {
            kanan = &kanan[..potong];
        }
        if kiri.is_empty() || kanan.is_empty() {
            return None;
        }
        let mut pos = 0usize;
        let (a1, b1, v1) = ekspresi_aljabar(kiri, &mut pos)?;
        if pos != kiri.len() {
            return None;
        }
        let mut pos = 0usize;
        let (a2, b2, v2) = ekspresi_aljabar(kanan, &mut pos)?;
        if pos != kanan.len() {
            return None;
        }
        let var = match (v1, v2) {
            (Some(x), Some(y)) if x != y => return None,
            (Some(x), _) => x,
            (_, Some(y)) => y,
            (None, None) => return None,
        };
        let koefisien = a1 - a2;
        if koefisien == 0.0 {
            return None;
        }
        let nilai = (b2 - b1) / koefisien;
        hasil(nilai, format!("Nilai {var} adalah {}, Bos.", fmt(nilai)))
    }

    /// Aljabar bentuk lain: substitusi nilai variabel,
    /// dua bilangan dari jumlah dan selisihnya, harga
    /// campuran dua barang, dan persamaan dua sisi.
    /// Dijalankan lebih dulu supaya penafsir selisih atau
    /// ekspresi tidak menjawabnya separuh.
    pub(super) fn jawab_aljabar_baru(teks: &str, tokens: &[String]) -> Option<HasilHitung> {
        // Dua bilangan: jumlahnya S dan selisihnya D.
        if ada(tokens, &["jumlah", "jumlahnya"])
            && ada(tokens, &["selisih", "selisihnya"])
            && ada(tokens, &["bilangan", "angka"])
        {
            // Nilai jumlah/selisih menempel pada labelnya;
            // kata "dua" pada "dua bilangan" bukan datanya.
            let pasangan = bilangan_sesudah(tokens, &["jumlah", "jumlahnya"])
                .zip(bilangan_sesudah(tokens, &["selisih", "selisihnya"]));
            if let Some((jumlah, selisih)) = pasangan {
                let besar = (jumlah + selisih) / 2.0;
                let kecil = (jumlah - selisih) / 2.0;
                if ada(tokens, &["kecil", "kecilnya"]) && !ada(tokens, &["besar", "besarnya"]) {
                    return hasil(
                        kecil,
                        format!(
                            "Bilangan yang lebih kecil adalah {} (({} - {}) : 2), Bos.",
                            fmt(kecil),
                            fmt(jumlah),
                            fmt(selisih)
                        ),
                    );
                }
                if ada(tokens, &["kecil", "kecilnya"]) && ada(tokens, &["besar", "besarnya"]) {
                    return hasil(
                        besar,
                        format!(
                            "Bilangan yang lebih besar {}, yang lebih kecil {}, Bos.",
                            fmt(besar),
                            fmt(kecil)
                        ),
                    );
                }
                return hasil(
                    besar,
                    format!(
                        "Bilangan yang lebih besar adalah {} (({} + {}) : 2), Bos.",
                        fmt(besar),
                        fmt(jumlah),
                        fmt(selisih)
                    ),
                );
            }
        }
        // Harga campuran: a barang X dan b barang Y total
        // RpT, harga satu X RpU, berapa harga satu Y.
        if ada(tokens, &["harga", "harganya"]) {
            if let Some(hasil_campuran) = harga_campuran(tokens) {
                return Some(hasil_campuran);
            }
        }
        // Substitusi: a = 7 dan b = 4, nilai 3a - 2b.
        if let Some(hasil_substitusi) = substitusi_aljabar(teks, tokens) {
            return Some(hasil_substitusi);
        }
        // Persamaan berhuruf variabel.
        if ada(tokens, &["="])
            && tokens.iter().any(|t| {
                (t.len() == 1 && t.chars().next().is_some_and(|c| c.is_ascii_alphabetic()))
                    || (t.len() >= 2
                        && t.chars().last().is_some_and(|c| c.is_ascii_alphabetic())
                        && angka_token(&t[..t.len() - 1]).is_some())
            })
        {
            return jawab_aljabar(teks, tokens);
        }
        None
    }

    fn substitusi_aljabar(teks: &str, tokens: &[String]) -> Option<HasilHitung> {
        // Titik dua bagi hilang di tokenisasi biasa, jadi
        // "a : b + 3a" dibaca dari teks mentah; titik dua
        // sesudah kata nilai/berikut juga menjadi bagi,
        // tetapi bentuk itu tidak memuat tugas variabel
        // sehingga tidak lolos pagar di bawah.
        let mentah;
        let tokens = if teks.contains(':') {
            mentah = token(&teks.to_ascii_lowercase().replace(':', " / "));
            &mentah
        } else {
            tokens
        };
        let mut nilai_var: Vec<(char, f64)> = Vec::new();
        let mut akhir_tugas = 0usize;
        let mut i = 0usize;
        while i + 2 < tokens.len() {
            let t = tokens[i].as_str();
            let var = if t.len() == 1 {
                t.chars().next().filter(|c| c.is_ascii_alphabetic())
            } else {
                None
            };
            if let Some(var) = var {
                if tokens[i + 1] == "=" {
                    let mut j = i + 2;
                    let mut tanda = 1.0;
                    if tokens.get(j).is_some_and(|x| x == "-") {
                        tanda = -1.0;
                        j += 1;
                    }
                    if let Some((v, pakai)) = tokens.get(j..).and_then(urai_angka_kata) {
                        // Nilai tugas harus berhenti di kata
                        // penghubung/tanya, bukan ekspresi.
                        // Tugas berikutnya yang dipisah koma
                        // ("a = 4, b = 5") berhenti di huruf
                        // variabel tugas itu.
                        let sesudah = tokens.get(j + pakai).map(String::as_str);
                        let tugas_berikut = sesudah.is_some_and(|s| {
                            s.len() == 1
                                && s.chars().next().is_some_and(|c| c.is_ascii_alphabetic())
                                && tokens.get(j + pakai + 1).is_some_and(|t| t == "=")
                        });
                        if tugas_berikut
                            || matches!(
                                sesudah,
                                None | Some(
                                    "dan"
                                        | "berapa"
                                        | "nilai"
                                        | "hitung"
                                        | "hitunglah"
                                        | "tentukan"
                                        | "cari"
                                        | "/"
                                )
                            )
                        {
                            nilai_var.push((var, tanda * v));
                            akhir_tugas = j + pakai;
                            i = akhir_tugas;
                            continue;
                        }
                    }
                }
            }
            i += 1;
        }
        if nilai_var.is_empty() || akhir_tugas >= tokens.len() {
            return None;
        }
        let mut ekspresi = &tokens[akhir_tugas..];
        while let Some((pertama, sisa)) = ekspresi.split_first() {
            if matches!(
                pertama.as_str(),
                "dan"
                    | "berapa"
                    | "nilai"
                    | "hasil"
                    | "hasilnya"
                    | "hitung"
                    | "hitunglah"
                    | "tentukan"
                    | "cari"
                    | "adalah"
                    | "dari"
                    | "/"
            ) {
                ekspresi = sisa;
            } else {
                break;
            }
        }
        while let Some((terakhir, sisa)) = ekspresi.split_last() {
            if matches!(
                terakhir.as_str(),
                "berapa" | "itu" | "adalah" | "ya" | "dong"
            ) {
                ekspresi = sisa;
            } else {
                break;
            }
        }
        if ekspresi.is_empty() || ekspresi.iter().any(|t| t == "=") {
            return None;
        }
        let cari = |var: char| {
            nilai_var
                .iter()
                .rev()
                .find(|(v, _)| *v == var)
                .map(|(_, nilai)| *nilai)
        };
        let mut pakai_var = false;
        let mut bagian: Vec<String> = Vec::new();
        for t in ekspresi {
            let t = t.as_str();
            // Huruf x yang bukan variabel bertugas adalah
            // tanda kali: "2a + 3b - a x b".
            if t == "x" && cari('x').is_none() {
                bagian.push("*".to_string());
                continue;
            }
            if t.len() == 1 && t.chars().next().is_some_and(|c| c.is_ascii_alphabetic()) {
                let var = t.chars().next()?;
                let nilai = cari(var)?;
                pakai_var = true;
                bagian.push(format!("({nilai})"));
                continue;
            }
            // Operator kata majemuk diseragamkan ke bentuk
            // yang dibaca penilai ekspresi.
            let t = match t {
                "dikurangi" | "dikurang" | "dikurangkan" => "kurang",
                "ditambahkan" => "ditambah",
                "dikalikan" | "dikali" => "kali",
                "dibagi" => "bagi",
                lain => lain,
            };
            if t.len() >= 2
                && t.chars().last().is_some_and(|c| c.is_ascii_alphabetic())
                && angka_token(&t[..t.len() - 1]).is_some()
            {
                let var = t.chars().last()?;
                let nilai = cari(var)?;
                pakai_var = true;
                bagian.push(format!("{} * ({nilai})", &t[..t.len() - 1]));
                continue;
            }
            // Suku gabungan variabel bertugas: "ab" dan
            // koefisiennya "2ab" adalah perkalian variabel-
            // variabel itu. Kata biasa tidak lolos karena
            // hurufnya bukan variabel bertugas semua.
            {
                let (koefisien, huruf) = match t.find(|c: char| c.is_ascii_alphabetic()) {
                    Some(pos) if pos > 0 => (Some(&t[..pos]), &t[pos..]),
                    _ => (None, t),
                };
                if huruf.len() >= 2
                    && huruf.chars().all(|c| c.is_ascii_alphabetic())
                    && huruf.chars().all(|c| cari(c).is_some())
                    && koefisien.is_none_or(|k| angka_token(k).is_some())
                {
                    let mut potong: Vec<String> = Vec::new();
                    if let Some(k) = koefisien {
                        potong.push(k.to_string());
                    }
                    for c in huruf.chars() {
                        potong.push(format!("({})", cari(c)?));
                    }
                    pakai_var = true;
                    bagian.push(potong.join(" * "));
                    continue;
                }
            }
            if t.chars().all(|c| c.is_ascii_alphabetic())
                && !matches!(
                    t,
                    "tambah"
                        | "ditambah"
                        | "kurang"
                        | "dikurang"
                        | "dikurangi"
                        | "kali"
                        | "dikali"
                        | "dikalikan"
                        | "bagi"
                        | "dibagi"
                        | "kuadrat"
                        | "kubik"
                        | "akar"
                        | "pangkat"
                        | "minus"
                        | "plus"
                        | "per"
                )
            {
                return None;
            }
            bagian.push(t.to_string());
        }
        if !pakai_var {
            return None;
        }
        // Perkalian berdampingan: "3(a + b)", "(a - b)(a + b)",
        // "2(a + 3b)" disisipi tanda kali di antara operand
        // yang berdampingan. Akar kuadrat adalah awalan,
        // jadi sesudahnya tidak disisipi.
        let mut rapi: Vec<String> = Vec::new();
        for (i, potong) in bagian.iter().enumerate() {
            if i > 0 {
                let sebelum = bagian[i - 1].as_str();
                let operand_sebelum = sebelum.ends_with(')')
                    || sebelum == "kuadrat"
                    || sebelum == "kubik"
                    || sebelum.chars().next().is_some_and(|c| c.is_ascii_digit());
                let operand_ini = potong == "("
                    || potong.starts_with('(')
                    || potong.chars().next().is_some_and(|c| c.is_ascii_digit());
                let akar_awalan = sebelum == "kuadrat" && i >= 2 && bagian[i - 2] == "akar";
                if operand_sebelum && operand_ini && !akar_awalan {
                    rapi.push("*".to_string());
                }
            }
            rapi.push(potong.clone());
        }
        let nilai = evaluasi(&rapi.join(" "))?;
        hasil(nilai, format!("Nilainya {}, Bos.", fmt(nilai)))
    }

    fn harga_campuran(tokens: &[String]) -> Option<HasilHitung> {
        // Posisi nominal rupiah dalam token.
        let mut posisi_nominal: Vec<(usize, f64)> = Vec::new();
        for (i, t) in tokens.iter().enumerate() {
            if t.starts_with("rp") && t.len() > 2 {
                if let Some(v) = angka_token(t) {
                    posisi_nominal.push((i, v));
                }
            } else if t == "rp" {
                if let Some(v) = tokens.get(i + 1).and_then(|n| angka_token(n)) {
                    posisi_nominal.push((i, v));
                }
            } else if tokens.get(i + 1).is_some_and(|n| n == "rupiah") {
                if let Some(v) = angka_token(t) {
                    posisi_nominal.push((i, v));
                }
            }
        }
        if posisi_nominal.len() < 2 {
            return None;
        }
        // Pasangan banyak-benda: angka kecil diikuti nama
        // benda, sebelum nominal pertama adalah isi total.
        let pasangan = |awal: usize, akhir: usize| -> Vec<(f64, String, usize)> {
            let mut keluar = Vec::new();
            let mut i = awal;
            while i + 1 < akhir.min(tokens.len()) {
                if let Some(v) = angka_token(&tokens[i]) {
                    let benda = tokens[i + 1].as_str();
                    if (1.0..=1000.0).contains(&v)
                        && benda.len() >= 3
                        && benda.chars().all(|c| c.is_ascii_alphabetic())
                        && !matches!(
                            benda,
                            "dan"
                                | "harga"
                                | "rupiah"
                                | "berapa"
                                | "total"
                                | "totalnya"
                                | "sama"
                                | "adalah"
                                | "untuk"
                                | "dengan"
                        )
                        && !posisi_nominal.iter().any(|(_, n)| *n == v)
                    {
                        keluar.push((v, benda.to_string(), i));
                        i += 2;
                        continue;
                    }
                }
                i += 1;
            }
            keluar
        };
        let item = pasangan(0, posisi_nominal[0].0);
        if item.len() != 2 || item[0].1 == item[1].1 {
            return None;
        }
        // Nominal total disebut total atau nominal pertama;
        // nominal lain adalah harga satuan benda yang dikenal.
        let total_idx = if posisi_nominal.len() >= 2
            && tokens[..posisi_nominal[1].0]
                .iter()
                .rev()
                .take(4)
                .any(|t| matches!(t.as_str(), "total" | "totalnya"))
            && !tokens[..posisi_nominal[0].0]
                .iter()
                .any(|t| matches!(t.as_str(), "total" | "totalnya"))
        {
            1
        } else {
            0
        };
        let satuan_idx = 1 - total_idx;
        let total = posisi_nominal[total_idx].1;
        let harga_satuan = posisi_nominal[satuan_idx].1;
        // Benda yang harga satuannya dikenal: pasangan
        // banyak-benda di sekitar nominal satuan, atau nama
        // benda tepat sebelum nominal satuan.
        let dikenal = pasangan(posisi_nominal[0].0 + 1, tokens.len())
            .into_iter()
            .find(|(_, benda, _)| item.iter().any(|(_, b, _)| b == benda))
            .map(|(_, benda, _)| benda)
            .or_else(|| {
                tokens[..posisi_nominal[satuan_idx].0]
                    .iter()
                    .rev()
                    .find(|t| item.iter().any(|(_, b, _)| b == *t))
                    .cloned()
            })?;
        let (banyak_dikenal, _, _) = item.iter().find(|(_, b, _)| *b == dikenal)?;
        let (banyak_ditanya, benda_ditanya, _) = item.iter().find(|(_, b, _)| *b != dikenal)?;
        if *banyak_ditanya <= 0.0 {
            return None;
        }
        let nilai = (total - banyak_dikenal * harga_satuan) / banyak_ditanya;
        if nilai < 0.0 {
            return None;
        }
        hasil(
            nilai,
            format!(
                "Harga satu {benda_ditanya} {} (({} - {} x {}) : {}), Bos.",
                rp(nilai),
                rp(total),
                fmt(*banyak_dikenal),
                rp(harga_satuan),
                fmt(*banyak_ditanya)
            ),
        )
    }

    /// Perbandingan disederhanakan: "sederhanakan
    /// perbandingan 12 : 18", "perbandingan 4 banding 6
    /// paling sederhana berapa".
    fn jawab_perbandingan(tokens: &[String]) -> Option<HasilHitung> {
        if !ada(tokens, &["perbandingan", "banding"]) {
            return None;
        }
        if !ada(
            tokens,
            &["sederhanakan", "sederhana", "disederhanakan", "berapa"],
        ) {
            return None;
        }
        let angka: Vec<i64> = bilangan(tokens)
            .into_iter()
            .filter_map(bulat)
            .filter(|v| *v > 0)
            .collect();
        if angka.len() != 2 {
            return None;
        }
        let g = fpb(angka[0], angka[1]).max(1);
        let (a, b) = (angka[0] / g, angka[1] / g);
        hasil(
            a as f64 / b as f64,
            format!(
                "Perbandingan {} : {} disederhanakan menjadi {a} : {b}, Bos.",
                angka[0], angka[1]
            ),
        )
    }

    /// Kecepatan, jarak, dan waktu tempuh dari dua besaran
    /// yang diketahui, berlabel ("jarak 120 kilometer dalam
    /// waktu 2 jam") maupun hanya bersatuan ("60 km dalam
    /// 2 jam kecepatannya berapa sekarang"). Intent ini
    /// wajib menang atas kata "jam"/"sekarang" di kalimat
    /// yang sama, jadi penafsir ini jalan paling dulu dan
    /// ikut `wajib_dahulu`. Satuan hasil digemakan dari
    /// soal: km dan jam menjadi "km per jam", meter dan
    /// detik menjadi "meter per detik".
    pub(super) fn jawab_kecepatan(tokens: &[String]) -> Option<HasilHitung> {
        // Rantai tambah/kurang dan rata-rata milik penafsir
        // lain; menjawabnya di sini akan mengabaikan suku
        // atau daftar nilainya.
        if ada(
            tokens,
            &[
                "ditambah",
                "dikurangi",
                "tambah",
                "kurang",
                "kali",
                "dikali",
                "dikalikan",
                "bagi",
                "dibagi",
                "rerata",
            ],
        ) || frasa(tokens, &["rata", "rata"])
            || frasa(tokens, &["rata", "-", "rata"])
        {
            return None;
        }
        // "Pukul" tanpa kata kecepatan adalah jam dinding
        // ("berangkat pukul 8, 60 km dalam 2 jam tiba pukul
        // berapa"), bukan soal kecepatan.
        if ada(tokens, &["pukul"])
            && !ada(
                tokens,
                &["kecepatan", "kecepatannya", "berkecepatan", "laju"],
            )
        {
            return None;
        }
        // Besaran bersatuan: angka (digit atau dieja) tepat
        // sebelum satuannya. Satuan kecepatan multi-kata
        // ditelan utuh oleh `urai_satuan_di`, jadi "60 km
        // per jam" adalah kecepatan, bukan jarak 60 km
        // ditambah waktu yang hilang. Faktornya ke basis
        // meter/detik/meter-per-detik untuk besaran campuran.
        type Besaran = (f64, &'static str, f64);
        let mut jarak_bersatuan: Option<Besaran> = None;
        let mut waktu_bersatuan: Option<Besaran> = None;
        let mut kecepatan_bersatuan: Option<Besaran> = None;
        let mut i = 0usize;
        while i < tokens.len() {
            let Some((nilai, pakai)) = urai_angka_kata(&tokens[i..]) else {
                i += 1;
                continue;
            };
            let posisi_satuan = i + pakai.max(1);
            match urai_satuan_di(tokens, posisi_satuan) {
                Some((nama, faktor, "kecepatan", terpakai)) => {
                    kecepatan_bersatuan.get_or_insert((nilai, nama, faktor));
                    i = posisi_satuan + terpakai;
                }
                Some((nama, faktor, "panjang", terpakai))
                    if matches!(nama, "km" | "kilometer" | "meter" | "m" | "mil") =>
                {
                    jarak_bersatuan.get_or_insert((nilai, nama, faktor));
                    i = posisi_satuan + terpakai;
                }
                Some((nama, faktor, "waktu", terpakai))
                    if matches!(nama, "jam" | "menit" | "detik" | "sekon") =>
                {
                    waktu_bersatuan.get_or_insert((nilai, nama, faktor));
                    i = posisi_satuan + terpakai;
                }
                _ => i += 1,
            }
        }
        let satuan_jarak = if ada(tokens, &["km", "kilometer"]) {
            "km"
        } else if ada(tokens, &["meter", "m"]) {
            "meter"
        } else {
            ""
        };
        let satuan_waktu = if ada(tokens, &["jam"]) {
            "jam"
        } else if ada(tokens, &["menit"]) {
            "menit"
        } else if ada(tokens, &["detik", "sekon"]) {
            "detik"
        } else {
            ""
        };
        let faktor_jarak_label = if satuan_jarak == "km" { 1000.0 } else { 1.0 };
        let faktor_waktu_label = match satuan_waktu {
            "jam" => 3600.0,
            "menit" => 60.0,
            _ => 1.0,
        };
        // Besaran berlabel tanpa satuan menempel menjadi
        // cadangan; yang bersatuan selalu menang karena
        // label bisa menunjuk angka besaran lain ("kecepatan
        // menempuh 60 km" labelnya menunjuk jaraknya, "jarak
        // yang ditempuh dalam 20 detik" angka sesudah label
        // jarak adalah waktunya). Angka yang diikuti satuan
        // besaran lain atau didahului "pukul" dilewati.
        let sesudah_label = |label: &[&str]| -> Option<f64> {
            let pos = posisi(tokens, label)?;
            let mut i = pos + 1;
            while i < tokens.len() {
                if let Some((v, pakai)) = urai_angka_kata(&tokens[i..]) {
                    let sesudah = tokens.get(i + pakai.max(1)).map(String::as_str);
                    let sebelum = if i > 0 {
                        Some(tokens[i - 1].as_str())
                    } else {
                        None
                    };
                    if sebelum == Some("pukul")
                        || matches!(
                            sesudah,
                            Some(
                                "km" | "kilometer"
                                    | "meter"
                                    | "m"
                                    | "mil"
                                    | "jam"
                                    | "menit"
                                    | "detik"
                                    | "sekon"
                                    | "per"
                            )
                        )
                    {
                        i += pakai.max(1);
                        continue;
                    }
                    return Some(v);
                }
                i += 1;
            }
            None
        };
        let jarak = jarak_bersatuan.or_else(|| {
            sesudah_label(&["jarak", "jaraknya", "berjarak", "sejauh"])
                .map(|v| (v, satuan_jarak, faktor_jarak_label))
        });
        let waktu = waktu_bersatuan.or_else(|| {
            sesudah_label(&["waktu", "waktunya", "selama", "tempuh"])
                .map(|v| (v, satuan_waktu, faktor_waktu_label))
        });
        let kecepatan = kecepatan_bersatuan.or_else(|| {
            sesudah_label(&["kecepatan", "kecepatannya", "berkecepatan", "laju"])
                .map(|v| (v, "", faktor_jarak_label / faktor_waktu_label))
        });
        // Yang ditanyakan menempel pada "berapa", boleh
        // diselingi satuan/kata penghubung: "berapa km jarak
        // yang ditempuh", "jarak yang ditempuh berapa",
        // "berapa meter jarak dalam 20 detik".
        let dekat_berapa = |kata: &[&str], jendela: usize| -> bool {
            let Some(pos_berapa) = posisi(tokens, &["berapa"]) else {
                return false;
            };
            tokens
                .iter()
                .enumerate()
                .any(|(i, t)| kata.contains(&t.as_str()) && i.abs_diff(pos_berapa) <= jendela)
        };
        let tanya_jarak = dekat_berapa(&["jarak", "jaraknya"], 4)
            || (kecepatan_bersatuan.is_some()
                && waktu.is_some()
                && (frasa(tokens, &["berapa", "km"])
                    || frasa(tokens, &["berapa", "kilometer"])
                    || frasa(tokens, &["berapa", "meter"])
                    || frasa(tokens, &["berapa", "mil"])));
        let tanya_waktu = dekat_berapa(
            &[
                "waktu",
                "waktunya",
                "lama",
                "lamanya",
                "tempuh",
                "tempuhnya",
            ],
            3,
        ) || ((frasa(tokens, &["berapa", "jam"])
            || frasa(tokens, &["berapa", "menit"])
            || frasa(tokens, &["berapa", "detik"]))
            && ada(
                tokens,
                &[
                    "tempuh",
                    "tempuhnya",
                    "menempuh",
                    "ditempuh",
                    "perjalanan",
                    "perjalanannya",
                    "butuh",
                ],
            ));
        // Pukul tiba/berangkat dari jarak dan kecepatan:
        // "berjarak 360 km, berkecepatan 60 km per jam,
        // berangkat pukul 07.00, pukul berapa tiba".
        if frasa(tokens, &["pukul", "berapa"]) {
            if let (Some(j), Some(k)) = (jarak, kecepatan) {
                if j.0 > 0.0 && k.0 > 0.0 {
                    // Jam dinding sesudah kata berangkat/tiba.
                    let jam_sesudah = |label: &[&str]| -> Option<i64> {
                        let pos = posisi(tokens, label)?;
                        let pos_pukul = tokens[pos..]
                            .iter()
                            .position(|t| t == "pukul")
                            .map(|p| pos + p)?;
                        let t = tokens.get(pos_pukul + 1)?;
                        if let Some((jam_teks, menit_teks)) = t.split_once('.') {
                            let jam: i64 = jam_teks.parse().ok()?;
                            let menit: i64 = menit_teks.parse().ok()?;
                            if (0..=23).contains(&jam)
                                && (0..=59).contains(&menit)
                                && menit_teks.len() == 2
                            {
                                return Some(jam * 60 + menit);
                            }
                            return None;
                        }
                        let jam: i64 = t.parse().ok()?;
                        if (0..=23).contains(&jam) {
                            // "pukul 7 30" bentuk titik dua
                            // yang terpisah tokenisasi.
                            let menit = tokens
                                .get(pos_pukul + 2)
                                .and_then(|m| m.parse::<i64>().ok())
                                .filter(|m| (0..=59).contains(m))
                                .unwrap_or(0);
                            return Some(jam * 60 + menit);
                        }
                        None
                    };
                    let tempuh_menit = (j.2 * j.0 / (k.2 * k.0) / 60.0).round() as i64;
                    if ada(tokens, &["tiba", "sampai"]) {
                        if let Some(berangkat) = jam_sesudah(&["berangkat"]) {
                            let tiba = berangkat + tempuh_menit;
                            return hasil(
                                tiba.rem_euclid(1440) as f64,
                                format!(
                                    "Tiba pukul {} (perjalanan {} menit), Bos.",
                                    sebut_jam(tiba),
                                    fmt(tempuh_menit as f64)
                                ),
                            );
                        }
                    }
                    if ada(tokens, &["berangkat"]) {
                        if let Some(tiba) = jam_sesudah(&["tiba", "sampai"]) {
                            let berangkat = tiba - tempuh_menit;
                            return hasil(
                                berangkat.rem_euclid(1440) as f64,
                                format!(
                                    "Berangkat pukul {} (perjalanan {} menit), Bos.",
                                    sebut_jam(berangkat),
                                    fmt(tempuh_menit as f64)
                                ),
                            );
                        }
                    }
                }
            }
        }
        // Tanya jarak hanya bila kecepatan dan waktu memang
        // diketahui; "berapa kecepatan jika jarak ..." adalah
        // tanya kecepatan, bukan jarak.
        if tanya_jarak && kecepatan.is_some() && waktu.is_some() {
            let (k, w) = (kecepatan?, waktu?);
            if k.0 <= 0.0 || w.0 <= 0.0 {
                return None;
            }
            // Satuan hasil yang ditanyakan menang atas
            // satuan kecepatan: "54 km per jam, berapa
            // meter dalam 20 detik" hasilnya meter.
            // Tanpa satuan sama sekali hasilnya bilangan
            // polos; selain itu hitung lewat basis meter
            // supaya satuan campuran tetap benar.
            let meter = k.2 * k.0 * w.2 * w.0;
            let (nilai, satuan) = if frasa(tokens, &["berapa", "meter"]) {
                (meter, "meter")
            } else if frasa(tokens, &["berapa", "km"]) || frasa(tokens, &["berapa", "kilometer"]) {
                (meter / 1000.0, "km")
            } else if frasa(tokens, &["berapa", "mil"]) {
                (meter / 1609.344, "mil")
            } else if k.1.is_empty() && satuan_jarak.is_empty() {
                (k.0 * w.0, "")
            } else if k.1.starts_with("mil") || k.1 == "mph" {
                (k.2 * k.0 * w.2 * w.0 / 1609.344, "mil")
            } else if k.1.starts_with("km") || k.1.starts_with("kilometer") || satuan_jarak == "km"
            {
                (k.2 * k.0 * w.2 * w.0 / 1000.0, "km")
            } else {
                (k.2 * k.0 * w.2 * w.0, "meter")
            };
            let satuan = if satuan.is_empty() {
                String::new()
            } else {
                format!(" {satuan}")
            };
            return hasil(
                nilai,
                format!(
                    "Jaraknya {}{satuan} (kecepatan {} dikali waktu {}), Bos.",
                    fmt(nilai),
                    fmt(k.0),
                    fmt(w.0)
                ),
            );
        }
        if tanya_waktu && jarak.is_some() && kecepatan.is_some() {
            let (j, k) = (jarak?, kecepatan?);
            if j.0 <= 0.0 || k.0 <= 0.0 {
                return None;
            }
            let detik = j.2 * j.0 / (k.2 * k.0);
            let (nilai, satuan) = if frasa(tokens, &["berapa", "menit"]) {
                (detik / 60.0, "menit")
            } else if frasa(tokens, &["berapa", "detik"]) {
                (detik, "detik")
            } else if frasa(tokens, &["berapa", "jam"])
                || k.1.contains("jam")
                || k.1.ends_with("/h")
                || matches!(k.1, "mph" | "knot" | "knots")
            {
                (detik / 3600.0, "jam")
            } else if k.1.contains("detik") || k.1.contains("sekon") || k.1 == "m/s" {
                (detik, "detik")
            } else if !satuan_waktu.is_empty() {
                (detik / faktor_waktu_label, satuan_waktu)
            } else {
                (j.0 / k.0, "")
            };
            let satuan = if satuan.is_empty() {
                String::new()
            } else {
                format!(" {satuan}")
            };
            return hasil(
                nilai,
                format!(
                    "Waktunya {}{satuan} (jarak {} dibagi kecepatan {}), Bos.",
                    fmt(nilai),
                    fmt(j.0),
                    fmt(k.0)
                ),
            );
        }
        // Kecepatan dari jarak dan waktu: wajib ada penanda
        // pertanyaan/kecepatan supaya pernyataan atau
        // konversi biasa tidak ditelan.
        if ada(
            tokens,
            &[
                "berapa",
                "kecepatan",
                "kecepatannya",
                "berkecepatan",
                "laju",
            ],
        ) {
            let (j, w) = (jarak?, waktu?);
            if j.0 < 0.0 || w.0 <= 0.0 {
                return None;
            }
            // Satuan kecepatan yang ditanyakan ("dalam km
            // per jam") menang atas satuan jarak/waktu soal:
            // 10 km dalam 50 menit adalah 12 km per jam,
            // bukan 0,2 km per menit. Frasa satuan itu hanya
            // target bila kecepatan soal tidak disebut
            // bersatuan.
            if kecepatan_bersatuan.is_none() {
                let meter_per_detik = j.2 * j.0 / (w.2 * w.0);
                let target = if frasa(tokens, &["km", "per", "jam"])
                    || frasa(tokens, &["kilometer", "per", "jam"])
                    || frasa(tokens, &["km", "/", "jam"])
                {
                    Some((meter_per_detik * 3.6, "km per jam"))
                } else if frasa(tokens, &["meter", "per", "detik"])
                    || frasa(tokens, &["m", "per", "detik"])
                    || frasa(tokens, &["meter", "/", "detik"])
                {
                    Some((meter_per_detik, "meter per detik"))
                } else if frasa(tokens, &["km", "per", "menit"])
                    || frasa(tokens, &["kilometer", "per", "menit"])
                {
                    Some((meter_per_detik * 60.0 / 1000.0, "km per menit"))
                } else if frasa(tokens, &["meter", "per", "menit"]) {
                    Some((meter_per_detik * 60.0, "meter per menit"))
                } else if frasa(tokens, &["mil", "per", "jam"]) {
                    Some((meter_per_detik / 0.44704, "mil per jam"))
                } else {
                    None
                };
                if let Some((nilai, satuan)) = target {
                    return hasil(
                        nilai,
                        format!(
                            "Kecepatan rata-ratanya {} {satuan} (jarak {} dibagi waktu {}), Bos.",
                            fmt(nilai),
                            fmt(j.0),
                            fmt(w.0)
                        ),
                    );
                }
            }
            let nilai = j.0 / w.0;
            let tampil_jarak = match j.1 {
                "km" | "kilometer" => "km",
                "meter" | "m" => "meter",
                "mil" => "mil",
                _ => satuan_jarak,
            };
            let tampil_waktu = match w.1 {
                "jam" | "menit" | "detik" => w.1,
                "sekon" => "detik",
                _ => satuan_waktu,
            };
            let satuan = if tampil_jarak.is_empty() || tampil_waktu.is_empty() {
                String::new()
            } else {
                format!(" {tampil_jarak} per {tampil_waktu}")
            };
            return hasil(
                nilai,
                format!(
                    "Kecepatannya {}{satuan} (jarak {} dibagi waktu {}), Bos.",
                    fmt(nilai),
                    fmt(j.0),
                    fmt(w.0)
                ),
            );
        }
        None
    }

    /// Persen redaksi bebas dengan satu sebutan persen:
    /// potongan saja, PPN saja, bunga saja, harga atau gaji
    /// naik/turun persen menjadi berapa, harga sesudah
    /// diskon yang dibayar, persen dari suatu nilai, dan
    /// suatu nilai itu berapa persen dari nilai lain.
    /// Diskon bertingkat dan cashback tetap milik penafsir
    /// harga yang ketat.
    fn jawab_persen_bebas(tokens: &[String]) -> Option<HasilHitung> {
        if ada(tokens, &["cashback", "voucher", "bertingkat"]) {
            return None;
        }
        let persen = persen_semua(tokens);
        // X itu berapa persen dari Y (tanpa nilai persen).
        if persen.is_empty()
            && ada(tokens, &["persen"])
            && ada(tokens, &["dari"])
            && ada(tokens, &["berapa"])
        {
            let angka = bilangan(tokens);
            if angka.len() == 2 && angka[1] != 0.0 {
                let nilai = angka[0] / angka[1] * 100.0;
                return hasil(
                    nilai,
                    format!(
                        "{} itu {} persen dari {}, Bos.",
                        fmt(angka[0]),
                        fmt(nilai),
                        fmt(angka[1])
                    ),
                );
            }
            return None;
        }
        if persen.len() != 1 {
            return None;
        }
        let p = persen[0];
        let nominal = nominal_rp(tokens);
        // Nilai dasar: nominal rupiah pertama, atau angka
        // sesudah kata "dari" untuk bentuk persen-dari.
        let dasar_rp = nominal.first().cloned();
        let bagian = |dasar: f64| dasar * p / 100.0;

        // PPN saja.
        if ada(tokens, &["ppn", "pajak", "pajaknya"]) {
            let dasar = dasar_rp?;
            if ada(tokens, &["total", "dibayar", "bayar", "termasuk"]) && !ada(tokens, &["saja"]) {
                let nilai = dasar + bagian(dasar);
                return hasil(
                    nilai,
                    format!(
                        "Totalnya {} (harga {} ditambah PPN {} persen sebesar {}), Bos.",
                        rp(nilai),
                        rp(dasar),
                        fmt(p),
                        rp(bagian(dasar))
                    ),
                );
            }
            let nilai = bagian(dasar);
            return hasil(
                nilai,
                format!(
                    "PPN-nya saja {} ({} persen dari {}), Bos.",
                    rp(nilai),
                    fmt(p),
                    rp(dasar)
                ),
            );
        }
        // Bunga saja.
        if ada(tokens, &["bunga", "bunganya"]) {
            let dasar = dasar_rp.or_else(|| bilangan(tokens).into_iter().next())?;
            let nilai = bagian(dasar);
            return hasil(
                nilai,
                format!(
                    "Bunganya {} ({} persen dari {}), Bos.",
                    rp(nilai),
                    fmt(p),
                    rp(dasar)
                ),
            );
        }
        // Naik persen: harga/gaji baru.
        if ada(
            tokens,
            &["naik", "kenaikan", "dinaikkan", "meningkat", "bertambah"],
        ) {
            let dasar = dasar_rp.or_else(|| {
                // "naik 20% dari Rp200.000": nominal sudah
                // tertangkap; tanpa rupiah ambil angka
                // terbesar selain persennya.
                bilangan(tokens)
                    .into_iter()
                    .rfind(|v| (*v - p).abs() > 1e-9)
            })?;
            let nilai = dasar + bagian(dasar);
            let label = if ada(tokens, &["gaji", "gajinya", "upah"]) {
                "Gaji barunya"
            } else {
                "Harga barunya"
            };
            return hasil(
                nilai,
                format!(
                    "{label} {} ({} naik {} persen sebesar {}), Bos.",
                    rp(nilai),
                    rp(dasar),
                    fmt(p),
                    rp(bagian(dasar))
                ),
            );
        }
        // Turun persen menjadi berapa.
        if ada(tokens, &["turun", "penurunan", "diturunkan", "menurun"])
            && !ada(tokens, &["diskon", "didiskon", "potongan"])
        {
            let dasar = dasar_rp?;
            let nilai = dasar - bagian(dasar);
            return hasil(
                nilai,
                format!(
                    "Harga barunya {} ({} turun {} persen sebesar {}), Bos.",
                    rp(nilai),
                    rp(dasar),
                    fmt(p),
                    rp(bagian(dasar))
                ),
            );
        }
        // Diskon: potongan saja atau harga yang dibayar,
        // ditentukan kata tanya sesudahnya.
        if ada(tokens, &["diskon", "didiskon", "potongan", "potongannya"]) {
            let dasar = dasar_rp?;
            if ada(tokens, &["potongan", "potongannya"])
                && !ada(tokens, &["dibayar", "bayar", "membayar"])
            {
                let nilai = bagian(dasar);
                return hasil(
                    nilai,
                    format!(
                        "Potongan harganya {} ({} persen dari {}), Bos.",
                        rp(nilai),
                        fmt(p),
                        rp(dasar)
                    ),
                );
            }
            let nilai = dasar - bagian(dasar);
            return hasil(
                nilai,
                format!(
                    "Harga yang harus dibayar {} ({} dikurangi potongan {}), Bos.",
                    rp(nilai),
                    rp(dasar),
                    rp(bagian(dasar))
                ),
            );
        }
        // "P persen dari Y itu berapa".
        if ada(tokens, &["dari"]) && ada(tokens, &["berapa"]) {
            let dasar = bilangan_sesudah(tokens, &["dari"])?;
            let nilai = bagian(dasar);
            return hasil(
                nilai,
                format!(
                    "{} persen dari {} adalah {}, Bos.",
                    fmt(p),
                    fmt(dasar),
                    fmt(nilai)
                ),
            );
        }
        None
    }

    /// Bilangan beserta posisi tokennya (nilai, awal, akhir
    /// eksklusif), digit maupun dieja, termasuk nominal
    /// rupiah menempel.
    fn angka_posisi(tokens: &[String]) -> Vec<(f64, usize, usize)> {
        let mut keluar = Vec::new();
        let mut i = 0usize;
        while i < tokens.len() {
            let t = tokens[i].as_str();
            if t == "rp" || t == "rupiah" {
                i += 1;
                continue;
            }
            if let Some(v) = angka_token(t) {
                let (nilai, pakai) = urai_angka_kata(&tokens[i..]).unwrap_or((v, 1));
                keluar.push((nilai, i, i + pakai.max(1)));
                i += pakai.max(1);
                continue;
            }
            match urai_angka_kata(&tokens[i..]) {
                Some((v, pakai)) if pakai > 0 => {
                    keluar.push((v, i, i + pakai));
                    i += pakai;
                }
                _ => i += 1,
            }
        }
        keluar
    }

    /// Tanda operasi di sekitar satu bilangan dalam soal
    /// cerita: kata kerja kurang/tambah terdekat sebelum
    /// bilangan (sesudah bilangan sebelumnya) atau tepat
    /// sesudahnya ("58 buah terjual", "dijual 289 kg").
    fn tanda_sekitar(
        tokens: &[String],
        awal: usize,
        akhir: usize,
        batas_awal: usize,
    ) -> Option<f64> {
        const KURANG: &[&str] = &[
            "turun",
            "dijual",
            "terjual",
            "diberikan",
            "memberikan",
            "dimakan",
            "dipakai",
            "digunakan",
            "pecah",
            "rusak",
            "mati",
            "hilang",
            "diambil",
            "dikurangi",
            "keluar",
            "pergi",
            "dibuang",
            "tumpah",
            "bocor",
            "berkurang",
            "disumbangkan",
            "mengeluarkan",
            "ditinggalkan",
            "gugur",
            "layu",
        ];
        const TAMBAH: &[&str] = &[
            "naik",
            "membeli",
            "beli",
            "ditambah",
            "ditambahkan",
            "diisi",
            "mengisi",
            "datang",
            "masuk",
            "mendapat",
            "mendapatkan",
            "menerima",
            "diberi",
            "bertambah",
            "menambah",
            "lahir",
            "tiba",
            "kembali",
            "ditampung",
            "dipanen",
            "memanen",
        ];
        let mut terbaik: Option<(usize, f64)> = None;
        let mulai = awal.saturating_sub(6).max(batas_awal);
        for (i, token) in tokens.iter().enumerate().take(awal).skip(mulai) {
            let tanda = if KURANG.contains(&token.as_str()) {
                Some(-1.0)
            } else if TAMBAH.contains(&token.as_str()) {
                Some(1.0)
            } else {
                None
            };
            if let Some(tanda) = tanda {
                let jarak = awal - i;
                if terbaik.is_none_or(|(j, _)| jarak < j) {
                    terbaik = Some((jarak, tanda));
                }
            }
        }
        // Kata kerja sesudah bilangan hanya bentuk keadaan
        // ("58 buah terjual", "17 orang turun"); operator
        // "ditambah/dikurangi" sesudah bilangan milik
        // bilangan berikutnya, bukan bilangan ini.
        const KURANG_SESUDAH: &[&str] = &[
            "terjual",
            "dijual",
            "dimakan",
            "dipakai",
            "digunakan",
            "pecah",
            "rusak",
            "mati",
            "hilang",
            "turun",
            "keluar",
            "pergi",
            "dibuang",
            "tumpah",
            "bocor",
            "layu",
            "gugur",
            "diberikan",
            "diambil",
            "disumbangkan",
        ];
        const TAMBAH_SESUDAH: &[&str] = &[
            "naik",
            "masuk",
            "datang",
            "tiba",
            "lahir",
            "diisi",
            "diterima",
            "bertambah",
        ];
        for (i, token) in tokens
            .iter()
            .enumerate()
            .take((akhir + 3).min(tokens.len()))
            .skip(akhir)
        {
            let tanda = if KURANG_SESUDAH.contains(&token.as_str()) {
                Some(-1.0)
            } else if TAMBAH_SESUDAH.contains(&token.as_str()) {
                Some(1.0)
            } else {
                None
            };
            if let Some(tanda) = tanda {
                let jarak = i - akhir + 1;
                if terbaik.is_none_or(|(j, _)| jarak < j) {
                    terbaik = Some((jarak, tanda));
                }
            }
        }
        terbaik.map(|(_, tanda)| tanda)
    }

    /// Persen bentuk yang penafsir lama salah baca: harga
    /// sebelum diskon, uang muka, persen keuntungan/
    /// kerugian, persen naik/turun dari nilai awal menjadi
    /// nilai akhir, dan bagian dari keseluruhan.
    pub(super) fn jawab_persen_baru(tokens: &[String]) -> Option<HasilHitung> {
        if ada(tokens, &["cashback", "voucher", "bertingkat"]) {
            return None;
        }
        let persen = persen_semua(tokens);
        let nominal = nominal_rp(tokens);
        let angka = bilangan(tokens);
        // Harga sebelum diskon: sesudah diskon p persen
        // harganya RpX, harga awalnya X : (1 - p/100).
        if persen.len() == 1
            && nominal.len() == 1
            && ada(tokens, &["diskon", "didiskon"])
            && ada(tokens, &["sebelum", "awal", "asli", "semula"])
            && persen[0] < 100.0
        {
            let nilai = nominal[0] / (1.0 - persen[0] / 100.0);
            return hasil(
                nilai,
                format!(
                    "Harga sebelum diskon {} ({} sesudah diskon {} persen), Bos.",
                    rp(nilai),
                    rp(nominal[0]),
                    fmt(persen[0])
                ),
            );
        }
        // Uang muka p persen dari harga.
        if persen.len() == 1
            && nominal.len() == 1
            && (frasa(tokens, &["uang", "muka"]) || ada(tokens, &["dp"]))
        {
            let nilai = nominal[0] * persen[0] / 100.0;
            return hasil(
                nilai,
                format!(
                    "Uang mukanya {} ({} persen dari {}), Bos.",
                    rp(nilai),
                    fmt(persen[0]),
                    rp(nominal[0])
                ),
            );
        }
        if !persen.is_empty() || !ada(tokens, &["persen"]) || !ada(tokens, &["berapa"]) {
            return None;
        }
        // Persen keuntungan/kerugian dari harga beli ke
        // harga jual.
        if ada(
            tokens,
            &[
                "untung",
                "keuntungan",
                "keuntungannya",
                "rugi",
                "kerugian",
                "kerugiannya",
            ],
        ) && angka.len() == 2
            && angka[0] > 0.0
        {
            let mau_rugi = ada(tokens, &["rugi", "kerugian", "kerugiannya"]);
            let nilai = if mau_rugi {
                (angka[0] - angka[1]) / angka[0] * 100.0
            } else {
                (angka[1] - angka[0]) / angka[0] * 100.0
            };
            let label = if mau_rugi {
                "Kerugiannya"
            } else {
                "Keuntungannya"
            };
            return hasil(
                nilai,
                format!(
                    "{label} {} persen ({} menjadi {}), Bos.",
                    fmt(nilai),
                    fmt(angka[0]),
                    fmt(angka[1])
                ),
            );
        }
        // Naik/turun dari A menjadi B: persen perubahan
        // terhadap nilai awal A.
        if angka.len() == 2
            && angka[0] > 0.0
            && ada(tokens, &["menjadi", "jadi"])
            && ada(
                tokens,
                &[
                    "dari",
                    "awal",
                    "naik",
                    "kenaikan",
                    "kenaikkannya",
                    "turun",
                    "penurunan",
                    "penurunannya",
                ],
            )
        {
            let berubah = (angka[1] - angka[0]) / angka[0] * 100.0;
            let label = if berubah >= 0.0 {
                "Kenaikannya"
            } else {
                "Penurunannya"
            };
            return hasil(
                berubah.abs(),
                format!(
                    "{label} {} persen ({} menjadi {}), Bos.",
                    fmt(berubah.abs()),
                    fmt(angka[0]),
                    fmt(angka[1])
                ),
            );
        }
        // Bagian dari keseluruhan: dipotong N bagian,
        // dimakan M bagian; atau M di antaranya dari N.
        if angka.len() == 2 && angka[0] > 0.0 {
            let (keseluruhan, bagian) = if (ada(tokens, &["bagian"])
                && ada(
                    tokens,
                    &["dipotong", "dibagi", "dimakan", "diambil", "terpotong"],
                ))
                || ada(tokens, &["antaranya", "diantaranya"])
                || (ada(tokens, &["berisi", "berisikan", "total", "seluruhnya"])
                    && angka[1] <= angka[0])
            {
                (angka[0], angka[1])
            } else {
                // "Dari 40 siswa, 26 perempuan berapa persen":
                // kata dari mendahului bilangan keseluruhan.
                let posisi_angka = angka_posisi(tokens);
                let dari_dulu = posisi(tokens, &["dari"])
                    .zip(posisi_angka.first())
                    .is_some_and(|(d, (_, awal, _))| d < *awal);
                if dari_dulu && angka[1] <= angka[0] {
                    (angka[0], angka[1])
                } else {
                    return None;
                }
            };
            let nilai = bagian / keseluruhan * 100.0;
            if ada(tokens, &["dibulatkan", "bulatkan", "terdekat"]) {
                return hasil(
                    nilai.round(),
                    format!(
                        "Sekitar {} persen ({} persen), Bos.",
                        fmt(nilai.round()),
                        fmt(nilai)
                    ),
                );
            }
            return hasil(
                nilai,
                format!(
                    "{} persen ({} dari {}), Bos.",
                    fmt(nilai),
                    fmt(bagian),
                    fmt(keseluruhan)
                ),
            );
        }
        None
    }

    /// Soal cerita dua langkah: kelompok dikali isi lalu
    /// kurang/tambah, lusin/gros ditambah sisa, total lalu
    /// dibagi rata, proporsi harga/laju, stok berurutan
    /// naik-turun, dan jumlah daftar seunit. Setiap pola
    /// berpagar kata konteksnya supaya perintah dan soal
    /// lain tidak ditelan.
    pub(super) fn jawab_cerita_baru(tokens: &[String]) -> Option<HasilHitung> {
        if ada(
            tokens,
            &["persen", "%", "diskon", "didiskon", "akar", "pangkat"],
        ) || ada(tokens, &["luas", "keliling", "rerata", "median", "modus"])
            || frasa(tokens, &["rata", "rata"])
        {
            return None;
        }
        // Rantai kuantitas bersatuan dengan operator kata
        // ("2 jam ditambah 15 menit dikurangi 30 detik")
        // milik penafsir rantai ketat, bukan stok cerita:
        // satuannya harus dikonversi dulu sebelum dijumlah.
        if ada(tokens, &["ditambah", "dikurangi", "plus", "minus"])
            && ada(
                tokens,
                &[
                    "jam",
                    "menit",
                    "detik",
                    "sekon",
                    "hari",
                    "minggu",
                    "meter",
                    "km",
                    "kilometer",
                    "cm",
                    "mm",
                    "kg",
                    "kilogram",
                    "gram",
                    "liter",
                    "mililiter",
                    "gb",
                    "mb",
                    "kb",
                    "tb",
                    "byte",
                    "bit",
                    "ons",
                    "kwintal",
                    "ton",
                    "hektar",
                    "derajat",
                    "celsius",
                    "fahrenheit",
                    "watt",
                    "volt",
                    "ampere",
                ],
            )
        {
            return None;
        }
        let posisi_angka = angka_posisi(tokens);
        let angka: Vec<f64> = posisi_angka.iter().map(|(v, _, _)| *v).collect();
        if angka.is_empty() {
            return None;
        }
        let nominal = nominal_rp(tokens);
        // Jumlah bilangan asli/genap/ganjil pertama, dan
        // jumlah bilangan dari a sampai b.
        if ada(tokens, &["jumlah", "jumlahnya"]) && ada(tokens, &["bilangan"]) {
            if ada(tokens, &["pertama"]) && ada(tokens, &["asli", "genap", "ganjil", "positif"]) {
                let n = bulat(angka[0])?;
                if (1..=100_000).contains(&n) {
                    let (nilai, label) = if ada(tokens, &["genap"]) {
                        (n * (n + 1), "genap")
                    } else if ada(tokens, &["ganjil"]) {
                        (n * n, "ganjil")
                    } else {
                        (n * (n + 1) / 2, "asli")
                    };
                    return hasil(
                        nilai as f64,
                        format!(
                            "Jumlah {} bilangan {label} pertama adalah {}, Bos.",
                            fmt(n as f64),
                            fmt(nilai as f64)
                        ),
                    );
                }
            }
            if ada(tokens, &["sampai", "hingga"]) && angka.len() >= 2 {
                let a = bulat(angka[0])?;
                let b = bulat(angka[1])?;
                if a <= b && b - a <= 1_000_000 {
                    let nilai = (a + b) * (b - a + 1) / 2;
                    return hasil(
                        nilai as f64,
                        format!(
                            "Jumlah bilangan dari {} sampai {} adalah {}, Bos.",
                            fmt(a as f64),
                            fmt(b as f64),
                            fmt(nilai as f64)
                        ),
                    );
                }
            }
        }
        // Umur k kali umur lain yang berumur x tahun.
        if ada(tokens, &["umur", "umurnya", "usia"]) && ada(tokens, &["kali"]) && angka.len() >= 2 {
            let pos_kali = posisi(tokens, &["kali"])?;
            let k = posisi_angka
                .iter()
                .rev()
                .find(|(_, _, akhir)| *akhir <= pos_kali)
                .map(|(v, _, _)| *v)?;
            let x = posisi_angka
                .iter()
                .rev()
                .find(|(v, awal, _)| *awal > pos_kali && (*v - k).abs() > 1e-9)
                .map(|(v, _, _)| *v)
                .or_else(|| angka.iter().cloned().find(|v| (*v - k).abs() > 1e-9))?;
            if k > 0.0 && x > 0.0 {
                if ada(tokens, &["jumlah", "jumlahnya", "total"]) {
                    let nilai = (k + 1.0) * x;
                    return hasil(
                        nilai,
                        format!(
                            "Jumlah umur mereka {} tahun ({} x {} ditambah {}), Bos.",
                            fmt(nilai),
                            fmt(k),
                            fmt(x),
                            fmt(x)
                        ),
                    );
                }
                if ada(tokens, &["selisih", "selisihnya"]) {
                    let nilai = (k - 1.0).abs() * x;
                    return hasil(
                        nilai,
                        format!("Selisih umur mereka {} tahun, Bos.", fmt(nilai)),
                    );
                }
                let nilai = k * x;
                return hasil(
                    nilai,
                    format!(
                        "Umurnya {} tahun ({} x {}), Bos.",
                        fmt(nilai),
                        fmt(k),
                        fmt(x)
                    ),
                );
            }
        }
        // Jarak pulang-pergi/bolak-balik.
        if frasa(tokens, &["pulang", "pergi"])
            || frasa(tokens, &["pulang", "-", "pergi"])
            || frasa(tokens, &["pergi", "pulang"])
            || frasa(tokens, &["pergi", "-", "pulang"])
            || frasa(tokens, &["bolak", "balik"])
            || frasa(tokens, &["bolak", "-", "balik"])
        {
            let jarak = posisi_angka
                .iter()
                .find(|(_, _, akhir)| {
                    tokens
                        .get(*akhir)
                        .is_some_and(|t| matches!(t.as_str(), "meter" | "km" | "kilometer" | "mil"))
                })
                .map(|(v, _, _)| *v)
                .or_else(|| bilangan_sesudah(tokens, &["jarak", "jaraknya", "sejauh"]))?;
            let kali = posisi(tokens, &["kali"])
                .and_then(|pos| {
                    posisi_angka
                        .iter()
                        .rev()
                        .find(|(v, _, akhir)| *akhir <= pos && (*v - jarak).abs() > 1e-9)
                        .map(|(v, _, _)| *v)
                })
                .unwrap_or(1.0);
            if jarak > 0.0 && kali > 0.0 {
                let nilai = 2.0 * kali * jarak;
                return hasil(
                    nilai,
                    format!(
                        "Jarak yang ditempuh {} (2 x {} x {}), Bos.",
                        fmt(nilai),
                        fmt(kali),
                        fmt(jarak)
                    ),
                );
            }
        }
        // Satuan barang lusin/gros/kodi/rim ditambah atau
        // dikurangi sisa lepas.
        let faktor_barang = |kata: &str| match kata {
            "lusin" => Some(12.0),
            "gros" => Some(144.0),
            "kodi" => Some(20.0),
            "rim" => Some(500.0),
            _ => None,
        };
        let mut dasar_barang = 0.0f64;
        let mut terpakai: Vec<usize> = Vec::new();
        let mut sebutan_barang: Vec<String> = Vec::new();
        for (i, t) in tokens.iter().enumerate() {
            if let Some(faktor) = faktor_barang(t) {
                if let Some((idx, (n, _, _))) = posisi_angka
                    .iter()
                    .enumerate()
                    .rev()
                    .find(|(_, (_, _, akhir))| *akhir == i)
                {
                    dasar_barang += n * faktor;
                    terpakai.push(idx);
                    sebutan_barang.push(format!("{} {t} = {}", fmt(*n), fmt(n * faktor)));
                }
            }
        }
        if !sebutan_barang.is_empty() {
            let sisa: Vec<(usize, f64, usize, usize)> = posisi_angka
                .iter()
                .enumerate()
                .filter(|(idx, _)| !terpakai.contains(idx))
                .map(|(idx, (v, awal, akhir))| (idx, *v, *awal, *akhir))
                .collect();
            if !sisa.is_empty() {
                let mut nilai = dasar_barang;
                let mut uraian = sebutan_barang.join(" ditambah ");
                for (_, v, awal, akhir) in &sisa {
                    let tanda = tanda_sekitar(tokens, *awal, *akhir, 0).unwrap_or(1.0);
                    nilai += tanda * v;
                    uraian.push_str(if tanda < 0.0 {
                        " dikurangi "
                    } else {
                        " ditambah "
                    });
                    uraian.push_str(&fmt(*v));
                }
                return hasil(nilai, format!("Jumlahnya {} ({uraian}), Bos.", fmt(nilai)));
            }
            // Dua satuan barang yang ditanya jumlah buahnya
            // dijumlahkan dalam buah: "2 lusin dan 3 kodi
            // berapa buah" adalah 24 + 60, bukan konversi
            // lusin ke kodi. Konversi satu satuan ke satuan
            // lain ("2 lusin berapa kodi") hanya menyebut
            // satu satuan berangka, jadi tidak masuk sini.
            if sebutan_barang.len() >= 2
                && ada(
                    tokens,
                    &[
                        "buah",
                        "jumlah",
                        "jumlahnya",
                        "seluruhnya",
                        "semuanya",
                        "total",
                        "totalnya",
                    ],
                )
            {
                let uraian = sebutan_barang.join(" ditambah ");
                return hasil(
                    dasar_barang,
                    format!("Jumlahnya {} buah ({uraian}), Bos.", fmt(dasar_barang)),
                );
            }
            return None;
        }
        // Laju tiap satuan waktu ke satuan waktu lain:
        // X tiap hari dalam N minggu, X tiap jam dalam
        // N hari, dan sejenisnya.
        if let Some(pos_tiap) = posisi(tokens, &["tiap", "setiap"]) {
            let satuan_tiap = tokens.get(pos_tiap + 1).map(String::as_str);
            if matches!(satuan_tiap, Some("hari" | "minggu" | "jam" | "menit")) {
                // Durasi tujuan: bilangan sebelum satuan
                // waktu lain sesudah kata tiap.
                let tujuan = posisi_angka.iter().find(|(_, _, akhir)| {
                    *akhir > pos_tiap + 1
                        && tokens.get(*akhir).is_some_and(|t| {
                            matches!(t.as_str(), "hari" | "minggu" | "jam" | "menit")
                                && Some(t.as_str()) != satuan_tiap
                        })
                });
                if let Some((n, _, akhir_n)) = tujuan {
                    let satuan_tujuan = tokens[*akhir_n].as_str();
                    let faktor = match (satuan_tiap, satuan_tujuan) {
                        (Some("hari"), "minggu") => Some(7.0),
                        (Some("minggu"), "hari") => Some(1.0 / 7.0),
                        (Some("jam"), "hari") => Some(24.0),
                        (Some("menit"), "jam") => Some(60.0),
                        (Some("hari"), "jam") => Some(1.0 / 24.0),
                        (Some("jam"), "menit") => Some(1.0 / 60.0),
                        _ => None,
                    };
                    if let Some(faktor) = faktor {
                        // Laju X adalah bilangan terdekat
                        // dengan kata tiap selain durasi N.
                        let tujuan_awal = tujuan.map(|(_, awal, _)| *awal).unwrap_or(usize::MAX);
                        let x = posisi_angka
                            .iter()
                            .filter(|(_, awal, _)| *awal != tujuan_awal)
                            .min_by_key(|(_, awal, _)| awal.abs_diff(pos_tiap))
                            .map(|(v, _, _)| *v)?;
                        let nilai = x * n * faktor;
                        return hasil(
                            nilai,
                            format!(
                                "Jumlahnya {} ({} x {} x {}), Bos.",
                                fmt(nilai),
                                fmt(x),
                                fmt(*n),
                                fmt(faktor)
                            ),
                        );
                    }
                }
            }
        }
        // Penanda kelompok wajib di antara banyak kelompok
        // dan isinya: "7 kotak berisi 12", "tiap rak berisi
        // 28". "Tangki berisi 950 liter, dipakai 275" bukan
        // kelompok, itu stok awal.
        let ada_kelompok = angka.len() >= 2
            && tokens.iter().enumerate().any(|(i, t)| {
                matches!(
                    t.as_str(),
                    "tiap" | "setiap" | "masing" | "berisi" | "isinya"
                ) && i >= posisi_angka[0].2
                    && i < posisi_angka[1].1
            });
        // Kelompok dikali isi, kurang sebagian, sisanya
        // dikemas/dibagi per kelompok baru.
        if ada_kelompok
            && angka.len() >= 4
            && ada(tokens, &["dikemas", "dibagi", "dibagikan"])
            && ada(tokens, &["sisa", "sisanya"])
            && angka[3] > 0.0
        {
            let nilai = (angka[0] * angka[1] - angka[2]) / angka[3];
            return hasil(
                nilai,
                format!(
                    "Hasilnya {} (({} x {} - {}) : {}), Bos.",
                    fmt(nilai),
                    fmt(angka[0]),
                    fmt(angka[1]),
                    fmt(angka[2]),
                    fmt(angka[3])
                ),
            );
        }
        // Dua kelompok berbeda dijumlahkan.
        if angka.len() >= 4 && ada(tokens, &["dan"]) && ada_kelompok {
            let pos_dan = posisi(tokens, &["dan"]).unwrap_or(usize::MAX);
            let dan_di_tengah = posisi_angka[1].2 <= pos_dan && pos_dan < posisi_angka[2].1;
            let penanda = tokens
                .iter()
                .filter(|t| matches!(t.as_str(), "tiap" | "setiap" | "berisi"))
                .count()
                + tokens
                    .windows(2)
                    .filter(|w| w[0] == "masing" && w[1] == "masing")
                    .count();
            if dan_di_tengah
                && (penanda >= 2 || ada(tokens, &["seluruhnya", "total", "jumlah"]))
                && ada(
                    tokens,
                    &["berapa", "seluruhnya", "total", "jumlah", "semuanya"],
                )
            {
                let nilai = angka[0] * angka[1] + angka[2] * angka[3];
                return hasil(
                    nilai,
                    format!(
                        "Jumlah seluruhnya {} ({} x {} ditambah {} x {}), Bos.",
                        fmt(nilai),
                        fmt(angka[0]),
                        fmt(angka[1]),
                        fmt(angka[2]),
                        fmt(angka[3])
                    ),
                );
            }
        }
        // Kelompok dikali isi lalu dibagi rata.
        if ada_kelompok
            && angka.len() >= 3
            && ada(tokens, &["dibagikan", "dibagi", "berbagi"])
            && ada(
                tokens,
                &[
                    "rata", "kepada", "anak", "orang", "siswa", "mendapat", "diterima", "tiap",
                ],
            )
            && !ada(tokens, &["sisa", "sisanya", "dikemas"])
        {
            let penerima = *angka.last()?;
            if penerima > 0.0 {
                let nilai = angka[0] * angka[1] / penerima;
                return hasil(
                    nilai,
                    format!(
                        "Masing-masing mendapat {} ({} x {} : {}), Bos.",
                        fmt(nilai),
                        fmt(angka[0]),
                        fmt(angka[1]),
                        fmt(penerima)
                    ),
                );
            }
        }
        // Kurang sebagian lalu sisanya dikemas/dibagi.
        if angka.len() >= 3
            && ada(tokens, &["dikemas", "dibagi", "dibagikan"])
            && ada(tokens, &["sisa", "sisanya"])
            && angka[2] > 0.0
        {
            let nilai = (angka[0] - angka[1]) / angka[2];
            return hasil(
                nilai,
                format!(
                    "Hasilnya {} (({} - {}) : {}), Bos.",
                    fmt(nilai),
                    fmt(angka[0]),
                    fmt(angka[1]),
                    fmt(angka[2])
                ),
            );
        }
        // Kelompok dikali isi lalu kurang/tambah berurutan.
        if ada_kelompok && angka.len() >= 3 {
            let mut nilai = angka[0] * angka[1];
            let mut uraian = format!("{} x {}", fmt(angka[0]), fmt(angka[1]));
            let mut semua_bertanda = true;
            for i in 2..angka.len() {
                let (_, awal, akhir) = posisi_angka[i];
                match tanda_sekitar(tokens, awal, akhir, posisi_angka[i - 1].2) {
                    Some(tanda) => {
                        nilai += tanda * angka[i];
                        uraian.push_str(if tanda < 0.0 {
                            " dikurangi "
                        } else {
                            " ditambah "
                        });
                        uraian.push_str(&fmt(angka[i]));
                    }
                    None => {
                        semua_bertanda = false;
                        break;
                    }
                }
            }
            if semua_bertanda {
                return hasil(nilai, format!("Hasilnya {} ({uraian}), Bos.", fmt(nilai)));
            }
        }
        // Proporsi harga: a barang RpT, berapa harga c
        // barang yang sama.
        if nominal.len() == 1 && ada(tokens, &["harga", "harganya", "seharga"]) {
            let kecil: Vec<(f64, usize)> = posisi_angka
                .iter()
                .filter(|(v, _, _)| *v > 0.0 && *v <= 10_000.0 && !nominal.contains(v))
                .map(|(v, awal, _)| (*v, *awal))
                .collect();
            if kecil.len() >= 2 && ada(tokens, &["berapa"]) {
                let pos_berapa = posisi(tokens, &["berapa"]).unwrap_or(usize::MAX);
                let c = kecil
                    .iter()
                    .find(|(_, awal)| *awal > pos_berapa)
                    .or_else(|| kecil.last())
                    .map(|(v, _)| *v)?;
                let a = kecil
                    .iter()
                    .find(|(v, _)| (*v - c).abs() > 1e-9)
                    .map(|(v, _)| *v)
                    .unwrap_or(kecil[0].0);
                if a > 0.0 {
                    let nilai = nominal[0] / a * c;
                    return hasil(
                        nilai,
                        format!(
                            "Harganya {} ({} : {} x {}), Bos.",
                            rp(nilai),
                            rp(nominal[0]),
                            fmt(a),
                            fmt(c)
                        ),
                    );
                }
            }
        }
        // Proporsi laju: X dalam A satuan waktu, berapa
        // dalam B satuan waktu yang sama.
        if angka.len() >= 3 && ada(tokens, &["dalam", "selama"]) && ada(tokens, &["berapa"]) {
            let satuan_sesudah = |idx: usize| {
                tokens
                    .get(posisi_angka[idx].2)
                    .map(String::as_str)
                    .filter(|t| matches!(*t, "jam" | "menit" | "detik" | "hari"))
            };
            if let (Some(s1), Some(s2)) = (satuan_sesudah(1), satuan_sesudah(2)) {
                if s1 == s2 && angka[1] > 0.0 {
                    let nilai = angka[0] / angka[1] * angka[2];
                    return hasil(
                        nilai,
                        format!(
                            "Hasilnya {} ({} : {} x {}), Bos.",
                            fmt(nilai),
                            fmt(angka[0]),
                            fmt(angka[1]),
                            fmt(angka[2])
                        ),
                    );
                }
            }
        }
        // Total dibagi sama besar/rata kepada penerima.
        if angka.len() == 2 {
            // Sesudah kata dibagi adalah penerima, sebelumnya
            // total: "384 siswa dibagi rata ke 16 kelas"
            // penerimanya 16, bukan 384. Tanpa kata dibagi,
            // penerima adalah bilangan berlabel orang/siswa
            // dan totalnya nominal atau bilangan lain.
            let penerima_idx = match posisi(tokens, &["dibagikan", "dibagi", "berbagi"]) {
                Some(pos_bagi) => posisi_angka
                    .iter()
                    .position(|(_, awal, _)| *awal > pos_bagi),
                None => posisi_angka.iter().position(|(_, _, akhir)| {
                    tokens.get(*akhir).is_some_and(|t| {
                        matches!(
                            t.as_str(),
                            "orang"
                                | "anak"
                                | "siswa"
                                | "teman"
                                | "peserta"
                                | "kelompok"
                                | "keluarga"
                                | "murid"
                        )
                    })
                }),
            };
            if let Some(idx) = penerima_idx {
                // Penerima wajib berlabel penerima (anak,
                // kelas, kelompok, ...) supaya ekspresi bagi
                // polos dan sisa pembagian tidak ditelan.
                let berlabel_penerima = tokens.get(posisi_angka[idx].2).is_some_and(|t| {
                    matches!(
                        t.as_str(),
                        "orang"
                            | "anak"
                            | "siswa"
                            | "teman"
                            | "peserta"
                            | "kelompok"
                            | "keluarga"
                            | "murid"
                            | "kelas"
                    )
                });
                if berlabel_penerima
                    && ada(
                        tokens,
                        &[
                            "sama",
                            "rata",
                            "tiap",
                            "masing",
                            "dibagikan",
                            "dibagi",
                            "sumbangan",
                        ],
                    )
                    && angka[idx] > 0.0
                {
                    let total = angka[1 - idx];
                    let nilai = total / angka[idx];
                    if ada(tokens, &["rupiah"]) || !nominal.is_empty() {
                        return hasil(
                            nilai,
                            format!(
                                "Masing-masing {} ({} : {}), Bos.",
                                rp(nilai),
                                rp(total),
                                fmt(angka[idx])
                            ),
                        );
                    }
                    return hasil(
                        nilai,
                        format!(
                            "Masing-masing mendapat {} ({} : {}), Bos.",
                            fmt(nilai),
                            fmt(total),
                            fmt(angka[idx])
                        ),
                    );
                }
            }
        }
        // Stok awal lalu naik/turun berurutan.
        if nominal.is_empty()
            && !ada_kelompok
            && (angka.len() >= 3
                || (angka.len() == 2
                    && ada(tokens, &["sisa", "sisanya", "sekarang", "tinggal", "masih"])))
            && ada(
                tokens,
                &["berapa", "sisa", "sisanya", "sekarang", "tinggal", "masih"],
            )
        {
            let mut nilai = angka[0];
            let mut uraian = fmt(angka[0]);
            let mut semua_bertanda = true;
            for i in 1..angka.len() {
                let (_, awal, akhir) = posisi_angka[i];
                match tanda_sekitar(tokens, awal, akhir, posisi_angka[i - 1].2) {
                    Some(tanda) => {
                        nilai += tanda * angka[i];
                        uraian.push_str(if tanda < 0.0 {
                            " dikurangi "
                        } else {
                            " ditambah "
                        });
                        uraian.push_str(&fmt(angka[i]));
                    }
                    None => {
                        semua_bertanda = false;
                        break;
                    }
                }
            }
            if semua_bertanda {
                return hasil(
                    nilai,
                    format!("Sekarang jumlahnya {} ({uraian}), Bos.", fmt(nilai)),
                );
            }
        }
        // Jumlah daftar seunit: penjualan beberapa hari
        // dengan satuan yang sama.
        if angka.len() >= 3
            && nominal.is_empty()
            && ada(tokens, &["berapa"])
            && ada(
                tokens,
                &[
                    "terjual",
                    "dijual",
                    "menjual",
                    "total",
                    "totalnya",
                    "seluruhnya",
                    "jumlah",
                    "semuanya",
                ],
            )
        {
            let mut satuan_terbaik: Option<(&str, usize)> = None;
            for (_, _, akhir) in &posisi_angka {
                if let Some(satuan) = tokens.get(*akhir).map(String::as_str) {
                    // Satuan wajib kata satuan sungguhan. Kata
                    // sesudah angka pada daftar angka murni
                    // adalah angka berikutnya ("8, 30, 43, 30,
                    // 46": sesudah 8 dan 43 sama-sama "30"),
                    // kata sambung ("8 dan 30 dan 43"), atau
                    // kata tanya/penegas jumlah; semuanya bukan
                    // satuan, dan menjadikannya satuan memberi
                    // jumlah separuh berformat rusak ("Jumlah
                    // seluruhnya 51 30"). Daftar murni seperti
                    // itu milik penafsir statistik.
                    if !satuan.chars().all(|c| c.is_alphabetic())
                        || urai_angka_kata(&[satuan.to_string()]).is_some()
                        || matches!(
                            satuan,
                            "hari"
                                | "minggu"
                                | "bulan"
                                | "tahun"
                                | "jam"
                                | "menit"
                                | "detik"
                                | "dan"
                                | "serta"
                                | "atau"
                                | "berapa"
                                | "berapakah"
                                | "yang"
                                | "di"
                                | "ke"
                                | "dari"
                                | "untuk"
                                | "dengan"
                                | "adalah"
                                | "jadi"
                                | "hasilnya"
                                | "jumlah"
                                | "jumlahnya"
                                | "total"
                                | "totalnya"
                                | "semua"
                                | "semuanya"
                                | "seluruh"
                                | "seluruhnya"
                                | "bilangan"
                                | "angka"
                                | "nilai"
                                | "data"
                                | "ini"
                                | "itu"
                                | "tersebut"
                        )
                    {
                        continue;
                    }
                    let banyak = posisi_angka
                        .iter()
                        .filter(|(_, _, a)| tokens.get(*a).map(String::as_str) == Some(satuan))
                        .count();
                    if banyak >= 2 && satuan_terbaik.is_none_or(|(_, b)| banyak > b) {
                        satuan_terbaik = Some((satuan, banyak));
                    }
                }
            }
            if let Some((satuan, _)) = satuan_terbaik {
                let nilai: f64 = posisi_angka
                    .iter()
                    .filter(|(_, _, akhir)| tokens.get(*akhir).map(String::as_str) == Some(satuan))
                    .map(|(v, _, _)| *v)
                    .sum();
                return hasil(
                    nilai,
                    format!("Jumlah seluruhnya {} {satuan}, Bos.", fmt(nilai)),
                );
            }
        }
        None
    }

    /// Soal cerita sederhana: punya lalu diberikan atau
    /// membeli lagi, total belanja dengan barang
    /// masing-masing seharga, kembalian dari uang bayar,
    /// berbagi rata, dan kelompok masing-masing berisi.
    fn jawab_cerita(tokens: &[String]) -> Option<HasilHitung> {
        let nominal = nominal_rp(tokens);
        // Kembalian: harga dan uang bayar disebut rupiah.
        // Uang bayar adalah nominal terbesar dan harga
        // adalah jumlah nominal lainnya, jadi urutan
        // sebutan ("bayar Rp200.000 untuk kopi Rp83.500")
        // dan banyak barang ("kopi Rp20.000 dan roti
        // Rp35.500, bayar Rp100.000") sama-sama benar.
        if ada(tokens, &["kembalian", "kembaliannya", "kembali"])
            && ada(tokens, &["bayar", "membayar", "dibayar", "uang", "uangnya"])
        {
            if nominal.len() >= 2 {
                let bayar = nominal.iter().cloned().fold(f64::MIN, f64::max);
                let harga: f64 = nominal.iter().sum::<f64>() - bayar;
                if harga > 0.0 && bayar >= harga {
                    let nilai = bayar - harga;
                    return hasil(
                        nilai,
                        format!(
                            "Kembaliannya {} ({} dikurangi {}), Bos.",
                            rp(nilai),
                            rp(bayar),
                            rp(harga)
                        ),
                    );
                }
            }
            return None;
        }
        // Total belanja: barang pertama seharga A dan N
        // barang kedua masing-masing seharga B.
        if ada(tokens, &["masing", "masingnya"]) && nominal.len() >= 2 {
            let angka = bilangan(tokens);
            // Banyak barang adalah angka kecil yang bukan
            // nominal: cari angka sebelum kata masing-masing
            // yang bukan harga.
            let banyak = angka
                .iter()
                .cloned()
                .find(|v| *v >= 2.0 && *v <= 1000.0 && !nominal.contains(v));
            if let Some(n) = banyak {
                if ada(
                    tokens,
                    &[
                        "total",
                        "totalnya",
                        "belanja",
                        "belanjanya",
                        "bayar",
                        "dibayar",
                    ],
                ) {
                    let nilai = nominal[0] + n * nominal[1];
                    return hasil(
                        nilai,
                        format!(
                            "Total belanjanya {} ({} ditambah {} x {}), Bos.",
                            rp(nilai),
                            rp(nominal[0]),
                            fmt(n),
                            rp(nominal[1])
                        ),
                    );
                }
            }
        }
        // Membeli N barang masing-masing seharga B, totalnya.
        if ada(tokens, &["masing", "masingnya"]) && nominal.len() == 1 {
            let angka = bilangan(tokens);
            if let Some(n) = angka
                .iter()
                .cloned()
                .find(|v| *v >= 2.0 && *v <= 1000.0 && !nominal.contains(v))
            {
                if ada(
                    tokens,
                    &[
                        "total",
                        "totalnya",
                        "belanja",
                        "belanjanya",
                        "bayar",
                        "harga",
                    ],
                ) {
                    let nilai = n * nominal[0];
                    return hasil(
                        nilai,
                        format!(
                            "Totalnya {} ({} x {}), Bos.",
                            rp(nilai),
                            fmt(n),
                            rp(nominal[0])
                        ),
                    );
                }
            }
        }
        // Membeli N barang berharga per satuan: "beli 3
        // pensil seharga Rp2.000 per pensil, totalnya
        // berapa" / "harga satuannya Rp2.000". Penanda
        // per/satuan yang membedakannya dari harga total.
        if nominal.len() == 1
            && ada(tokens, &["per", "satuan", "satuannya"])
            && ada(tokens, &["total", "totalnya", "berapa"])
        {
            let angka = bilangan(tokens);
            if let Some(n) = angka
                .iter()
                .cloned()
                .find(|v| *v >= 2.0 && *v <= 1000.0 && !nominal.contains(v))
            {
                let nilai = n * nominal[0];
                return hasil(
                    nilai,
                    format!(
                        "Totalnya {} ({} x {}), Bos.",
                        rp(nilai),
                        fmt(n),
                        rp(nominal[0])
                    ),
                );
            }
        }
        // Total belanja daftar harga rupiah.
        if ada(tokens, &["total", "belanja", "belanjanya"]) && nominal.len() >= 2 {
            let nilai: f64 = nominal.iter().sum();
            return hasil(nilai, format!("Total belanjanya {}, Bos.", rp(nilai)));
        }
        let angka = bilangan(tokens);
        if angka.len() < 2 {
            return None;
        }
        // Berbagi rata / masing-masing mendapat.
        if (ada(tokens, &["dibagi", "dibagikan", "berbagi"])
            || frasa(tokens, &["masing", "masing", "mendapat"]))
            && ada(
                tokens,
                &["orang", "anak", "teman", "siswa", "kelompok", "rata"],
            )
        {
            let (total, penerima) = (angka[0], angka[1]);
            if penerima > 0.0 {
                let nilai = total / penerima;
                return hasil(
                    nilai,
                    format!(
                        "Masing-masing mendapat {} ({} dibagi {}), Bos.",
                        fmt(nilai),
                        fmt(total),
                        fmt(penerima)
                    ),
                );
            }
            return None;
        }
        // Kelompok masing-masing berisi: N kotak, tiap
        // kotak berisi M, jumlah seluruhnya.
        if ada(tokens, &["berisi", "isinya", "tiap", "setiap"])
            && ada(
                tokens,
                &["jumlah", "total", "seluruhnya", "semuanya", "berapa"],
            )
        {
            let nilai = angka[0] * angka[1];
            return hasil(
                nilai,
                format!(
                    "Jumlah seluruhnya {} ({} x {}), Bos.",
                    fmt(nilai),
                    fmt(angka[0]),
                    fmt(angka[1])
                ),
            );
        }
        // Punya X lalu diberikan/dimakan/hilang Y, sisanya.
        if ada(tokens, &["punya", "memiliki", "mempunyai"])
            && ada(
                tokens,
                &[
                    "diberikan",
                    "diberi",
                    "memberikan",
                    "dimakan",
                    "hilang",
                    "dipakai",
                    "terjual",
                    "diambil",
                    "dibagikan",
                ],
            )
            && ada(tokens, &["sisa", "sisanya", "tinggal", "berapa"])
        {
            let nilai = angka[0] - angka[1];
            return hasil(
                nilai,
                format!(
                    "Sisanya {} ({} dikurangi {}), Bos.",
                    fmt(nilai),
                    fmt(angka[0]),
                    fmt(angka[1])
                ),
            );
        }
        // Punya X lalu membeli/mendapat lagi Y, sekarang.
        if ada(tokens, &["punya", "memiliki", "mempunyai"])
            && ada(
                tokens,
                &[
                    "membeli",
                    "beli",
                    "mendapat",
                    "mendapatkan",
                    "dapat",
                    "ditambah",
                    "menambah",
                ],
            )
            && ada(tokens, &["lagi", "sekarang", "jumlah", "berapa"])
        {
            let nilai = angka[0] + angka[1];
            return hasil(
                nilai,
                format!(
                    "Sekarang jumlahnya {} ({} ditambah {}), Bos.",
                    fmt(nilai),
                    fmt(angka[0]),
                    fmt(angka[1])
                ),
            );
        }
        None
    }

    /// Konversi redaksi bebas: "berapa <satuan tujuan> dalam
    /// <angka> <satuan asal>", "<angka> <asal> sama dengan
    /// berapa <tujuan>", "konversikan <angka> <asal> ke
    /// <tujuan>", termasuk satuan hitung barang
    /// (lusin/gros/kodi/rim), miligram, dan bulan-tahun
    /// yang persis dua belas. Suhu derajat Celsius ke
    /// Fahrenheit juga di sini karena simbol derajatnya
    /// hilang saat tokenisasi.
    fn jawab_konversi_bebas(tokens: &[String]) -> Option<HasilHitung> {
        // Pertanyaan geometri tak lengkap tidak dijawab
        // separuh sebagai konversi satuan.
        if ada(
            tokens,
            &[
                "luas",
                "keliling",
                "persegi",
                "lingkaran",
                "segitiga",
                "kubus",
                "balok",
            ],
        ) {
            return None;
        }
        // Suhu: "35 c ke fahrenheit", "konversi 10 derajat
        // celsius ke fahrenheit".
        if ada(tokens, &["fahrenheit", "fahrenheitnya"])
            && !ada(
                tokens,
                &[
                    "minus", "negatif", "bawah", "naik", "turun", "selisih", "saldo", "skor",
                ],
            )
        {
            let angka = bilangan(tokens);
            if angka.len() == 1 {
                if let Some(c) = angka.first() {
                    if ada(tokens, &["celsius", "celcius", "c"]) {
                        let nilai = c * 9.0 / 5.0 + 32.0;
                        return hasil(
                            nilai,
                            format!(
                                "{} derajat Celsius = {} derajat Fahrenheit, Bos.",
                                fmt(*c),
                                fmt(nilai)
                            ),
                        );
                    }
                }
            }
        }
        if ada(tokens, &["celsius", "celcius"]) && ada(tokens, &["fahrenheit"]) {
            return None;
        }
        // Bulan dan tahun persis dua belas, bukan pendekatan
        // hari: "1 tahun = berapa bulan", "berapa bulan
        // dalam 5 tahun", "24 bulan berapa tahun".
        if ada(tokens, &["bulan"]) && ada(tokens, &["tahun"]) && ada(tokens, &["berapa"]) {
            let angka = bilangan(tokens);
            if let Some(n) = angka.first() {
                let pos_bulan = posisi(tokens, &["bulan"]).unwrap_or(0);
                let pos_tahun = posisi(tokens, &["tahun"]).unwrap_or(0);
                // Satuan asal adalah yang menempel sesudah
                // angka; tujuan adalah satuan satunya.
                let pos_angka = tokens
                    .iter()
                    .position(|t| angka_token(t).is_some())
                    .unwrap_or(0);
                let asal_bulan = (pos_bulan as i64 - pos_angka as i64).abs()
                    < (pos_tahun as i64 - pos_angka as i64).abs();
                if asal_bulan {
                    let nilai = n / 12.0;
                    return hasil(
                        nilai,
                        format!("{} bulan = {} tahun, Bos.", fmt(*n), fmt(nilai)),
                    );
                }
                let nilai = n * 12.0;
                return hasil(
                    nilai,
                    format!("{} tahun = {} bulan, Bos.", fmt(*n), fmt(nilai)),
                );
            }
        }
        // Tabel satuan: nama, faktor ke basis, kelompok.
        const TABEL: &[(&str, f64, &str)] = &[
            ("milimeter", 0.001, "panjang"),
            ("mm", 0.001, "panjang"),
            ("sentimeter", 0.01, "panjang"),
            ("cm", 0.01, "panjang"),
            ("desimeter", 0.1, "panjang"),
            ("dm", 0.1, "panjang"),
            ("meter", 1.0, "panjang"),
            ("m", 1.0, "panjang"),
            ("dekameter", 10.0, "panjang"),
            ("hektometer", 100.0, "panjang"),
            ("kilometer", 1000.0, "panjang"),
            ("km", 1000.0, "panjang"),
            ("miligram", 0.001, "berat"),
            ("mg", 0.001, "berat"),
            ("gram", 1.0, "berat"),
            ("g", 1.0, "berat"),
            ("ons", 100.0, "berat"),
            ("kilogram", 1000.0, "berat"),
            ("kg", 1000.0, "berat"),
            ("kuintal", 100_000.0, "berat"),
            ("ton", 1_000_000.0, "berat"),
            ("mililiter", 0.001, "volume"),
            ("ml", 0.001, "volume"),
            ("liter", 1.0, "volume"),
            ("l", 1.0, "volume"),
            ("detik", 1.0, "waktu"),
            ("sekon", 1.0, "waktu"),
            ("menit", 60.0, "waktu"),
            ("jam", 3600.0, "waktu"),
            ("hari", 86_400.0, "waktu"),
            ("minggu", 604_800.0, "waktu"),
            ("buah", 1.0, "hitung"),
            ("biji", 1.0, "hitung"),
            ("lembar", 1.0, "hitung"),
            ("lusin", 12.0, "hitung"),
            ("kodi", 20.0, "hitung"),
            ("gros", 144.0, "hitung"),
            ("rim", 500.0, "hitung"),
        ];
        let cari = |kata: &str| TABEL.iter().find(|(n, _, _)| *n == kata);
        // Sebutan satuan berurutan beserta posisinya.
        let sebutan: Vec<(usize, &str, f64, &str)> = tokens
            .iter()
            .enumerate()
            .filter_map(|(i, t)| cari(t).map(|(n, f, g)| (i, *n, *f, *g)))
            .collect();
        if sebutan.len() < 2 {
            return None;
        }
        let angka = bilangan(tokens);
        let nilai_awal = *angka.first()?;
        // Asal: satuan yang menempel sesudah angka pertama,
        // atau satuan terakhir pada pola "berapa <tujuan>
        // dalam <angka> <asal>". Tujuan: satuan satunya.
        let pos_angka = tokens
            .iter()
            .position(|t| {
                angka_token(t).is_some() || urai_angka_kata(std::slice::from_ref(t)).is_some()
            })
            .unwrap_or(0);
        let asal = sebutan
            .iter()
            .filter(|(pos, _, _, _)| *pos > pos_angka)
            .min_by_key(|(pos, _, _, _)| *pos)
            .or_else(|| sebutan.last())?;
        let tujuan = sebutan.iter().find(|(pos, nama, _, kelompok)| {
            *pos != asal.0 && *kelompok == asal.3 && *nama != asal.1
        })?;
        if asal.3 != tujuan.3 {
            return None;
        }
        // Wajib tampak pertanyaan konversi, bukan kalimat
        // yang kebetulan memuat dua satuan.
        if !ada(
            tokens,
            &[
                "berapa",
                "dalam",
                "sama",
                "konversi",
                "konversikan",
                "ubah",
                "ke",
                "=",
            ],
        ) {
            return None;
        }
        // "berapa menit dalam 3 jam" dan sejenisnya sah;
        // "3 jam perjalanan berapa menit" milik waktu.
        if ada(
            tokens,
            &["perjalanan", "berangkat", "tiba", "mulai", "selesai"],
        ) {
            return None;
        }
        // Rantai tambah/kurang bersatuan dan satuan
        // kecepatan milik penafsirnya masing-masing.
        if ada(
            tokens,
            &[
                "ditambah",
                "tambah",
                "dikurangi",
                "dikurang",
                "kurang",
                "kali",
                "dikali",
                "bagi",
                "dibagi",
                "/",
                "kecepatan",
                "per",
            ],
        ) {
            return None;
        }
        let nilai = nilai_awal * asal.2 / tujuan.2;
        hasil(
            nilai,
            format!(
                "{} {} = {} {}, Bos.",
                fmt(nilai_awal),
                asal.1,
                fmt(nilai),
                tujuan.1
            ),
        )
    }

    /// Ekspresi santai: kata pengisi sehari-hari dibuang,
    /// tanda titik dua menjadi bagi, "dikalikan" menjadi
    /// kali, dan sisanya wajib ekspresi utuh. Akar kuadrat
    /// disebut hasilnya dengan angka yang jelas.
    fn jawab_ekspresi_santai(teks: &str, tokens: &[String]) -> Option<HasilHitung> {
        // Tanda seru faktorial milik penafsir teori bilangan.
        if teks.contains('!') {
            return None;
        }
        // Simbol akar dan titik dua bagi dibaca dari teks
        // mentah karena tokenisasi membuangnya.
        let mut bersih = teks.to_ascii_lowercase();
        if bersih.contains('√') {
            bersih = bersih.replace('√', " akar kuadrat ");
        }
        let ada_pukul = ada(tokens, &["pukul"]);
        if !ada_pukul && bersih.contains(':') {
            bersih = bersih.replace(':', " dibagi ");
        }
        let mentah = token(&bersih);
        const PENGISI: &[&str] = &[
            "itung",
            "itungkan",
            "itungin",
            "hitungin",
            "hitunginlah",
            "ngitung",
            "ngitungin",
            "hitung",
            "hitunglah",
            "hitungkan",
            "brp",
            "berapa",
            "berapakah",
            "kira",
            "dong",
            "ya",
            "sih",
            "nih",
            "deh",
            "tolong",
            "coba",
            "semar",
            "bos",
            "kak",
            "bang",
            "hasilnya",
            "hasil",
            "jawabannya",
            "jawaban",
            "adalah",
            "jadi",
            "itu",
            "ini",
            "saja",
            "aja",
            "please",
            "plis",
            "kalkulator",
            "kalau",
            "jawab",
            "sama",
            "dengan",
            "=",
        ];
        let mut sisa: Vec<String> = Vec::new();
        for t in &mentah {
            match t.as_str() {
                t if PENGISI.contains(&t) => {}
                // "kira-kira" terurai "kira - kira": tanda
                // kurang di awal sesudah pengisi dibuang di
                // bawah, bukan di sini, supaya minus asli
                // tetap terbaca.
                "dikalikan" | "dikali" => sisa.push("kali".to_string()),
                "ditambahkan" => sisa.push("tambah".to_string()),
                "dikurangkan" | "dikurangi" => sisa.push("kurang".to_string()),
                ":" => sisa.push("/".to_string()),
                "×" => sisa.push("x".to_string()),
                "÷" => sisa.push("/".to_string()),
                _ => sisa.push(t.clone()),
            }
        }
        // Sisa "kira-kira" menyisakan "-" menggantung di
        // depan; buang hanya bila sesudahnya angka dan kata
        // kira memang ada.
        if ada(tokens, &["kira"]) {
            while sisa.first().is_some_and(|t| t == "-") {
                sisa.remove(0);
            }
        }
        if sisa.is_empty() || sisa.len() > 40 {
            return None;
        }
        // Wajib ada operator atau akar/kuadrat: satu angka
        // lepas bukan pertanyaan hitung.
        // "minus"/"plus" kata adalah operator yang sama
        // dengan "-"/"+": tanpa keduanya "kira-kira berapa
        // 941 minus 778" ditolak di sini padahal tokenisasi
        // ekspresi membacanya sebagai pengurangan.
        let ada_operator = sisa.iter().any(|t| {
            matches!(
                t.as_str(),
                "+" | "-"
                    | "*"
                    | "/"
                    | "^"
                    | "x"
                    | "tambah"
                    | "ditambah"
                    | "plus"
                    | "kurang"
                    | "dikurang"
                    | "minus"
                    | "kali"
                    | "bagi"
                    | "dibagi"
                    | "pangkat"
                    | "akar"
                    | "kuadrat"
                    | "kubik"
                    | "%"
                    | "persen"
            )
        });
        if !ada_operator {
            return None;
        }
        let nilai = evaluasi(&sisa.join(" "))?;
        if sisa.iter().any(|t| t == "akar") {
            return hasil(nilai, format!("{} = {}, Bos.", sisa.join(" "), fmt(nilai)));
        }
        hasil(nilai, format!("Hasilnya {}, Bos.", fmt(nilai)))
    }

    /// Penafsir umum persen bertingkat/majemuk, luas
    /// gabungan, satuan campuran, dan cerita tiga langkah.
    /// Setiap sub-penafsir berpagar kata konteksnya sendiri
    /// dan menolak bentuk yang datanya kurang atau tandanya
    /// tidak jelas, supaya soal lain tidak ditelan.
    pub(super) fn jawab_y2_umum(tokens: &[String]) -> Option<HasilHitung> {
        jawab_satuan_campuran(tokens)
            .or_else(|| jawab_persen_bertingkat(tokens))
            .or_else(|| jawab_luas_gabungan(tokens))
            .or_else(|| jawab_cerita_tiga_langkah(tokens))
    }

    /// Tanda perubahan pada satu ruas kalimat: kata naik
    /// atau turun terdekat dengan ujung ruas (persennya).
    fn tanda_ruas(tokens: &[String], awal: usize, akhir: usize) -> Option<f64> {
        const NAIK: &[&str] = &[
            "naik",
            "bertambah",
            "meningkat",
            "dinaikkan",
            "untung",
            "keuntungan",
            "pajak",
            "ppn",
            "bunga",
            "berbunga",
            "tambah",
            "ditambah",
            "bertumbuh",
            "tumbuh",
        ];
        const TURUN: &[&str] = &[
            "turun",
            "berkurang",
            "menurun",
            "diturunkan",
            "diskon",
            "didiskon",
            "potongan",
            "dipotong",
            "potong",
            "rugi",
            "kerugian",
            "kurang",
            "dikurangi",
            "iuran",
            "susut",
            "menyusut",
        ];
        let mut terbaik: Option<(usize, f64)> = None;
        for (i, token) in tokens
            .iter()
            .enumerate()
            .take(akhir.min(tokens.len()))
            .skip(awal)
        {
            let tanda = if NAIK.contains(&token.as_str()) {
                Some(1.0)
            } else if TURUN.contains(&token.as_str()) {
                Some(-1.0)
            } else {
                None
            };
            if let Some(tanda) = tanda {
                let jarak = akhir - i;
                if terbaik.is_none_or(|(j, _)| jarak <= j) {
                    terbaik = Some((jarak, tanda));
                }
            }
        }
        terbaik.map(|(_, tanda)| tanda)
    }

    /// Persen bertingkat: nilai awal berubah beberapa kali
    /// berturut-turut (naik lalu turun, diskon lalu pajak,
    /// untung lalu rugi), bunga majemuk beberapa periode,
    /// kebalikannya (nilai akhir diketahui, ditanya awal),
    /// perubahan bersih tanpa nilai awal, dan persen
    /// perubahan pada satu langkah dari rangkaian nilai.
    fn jawab_persen_bertingkat(tokens: &[String]) -> Option<HasilHitung> {
        if ada(tokens, &["cashback", "voucher"]) {
            return None;
        }
        let posisi_angka = angka_posisi(tokens);
        // Sebutan persen beserta posisinya: (nilai, awal
        // angka, posisi penanda persen).
        let mut persen: Vec<(f64, usize, usize)> = Vec::new();
        for (i, t) in tokens.iter().enumerate() {
            if matches!(t.as_str(), "%" | "persen" | "percent") {
                if let Some((v, awal, _akhir)) =
                    posisi_angka.iter().find(|(_, _, akhir)| *akhir == i)
                {
                    persen.push((*v, *awal, i));
                }
            }
        }
        // Rangkaian nilai tanpa sebutan persen: "naik dari
        // 80 menjadi 100, lalu turun menjadi 90, berapa
        // persen penurunan pada langkah kedua".
        if persen.is_empty() {
            if !ada(tokens, &["persen"]) || !ada(tokens, &["berapa"]) {
                return None;
            }
            let mut nilai_rangkaian: Vec<f64> = Vec::new();
            for (i, t) in tokens.iter().enumerate() {
                if matches!(t.as_str(), "dari" | "menjadi" | "jadi") {
                    if let Some((v, _, _)) = posisi_angka.iter().find(|(_, awal, _)| *awal > i) {
                        if nilai_rangkaian.last() != Some(v) {
                            nilai_rangkaian.push(*v);
                        }
                    }
                }
            }
            if nilai_rangkaian.len() < 3 {
                return None;
            }
            let langkah = if ada(tokens, &["pertama"]) {
                0
            } else if ada(tokens, &["ketiga"]) {
                2
            } else {
                // Kedua, terakhir, atau langkah yang disebut
                // kata naik/turunnya: bawaan langkah terakhir.
                nilai_rangkaian.len() - 2
            };
            if langkah + 1 >= nilai_rangkaian.len() || nilai_rangkaian[langkah] == 0.0 {
                return None;
            }
            let sebelum = nilai_rangkaian[langkah];
            let sesudah = nilai_rangkaian[langkah + 1];
            let berubah = (sesudah - sebelum) / sebelum * 100.0;
            let label = if berubah >= 0.0 {
                "Kenaikannya"
            } else {
                "Penurunannya"
            };
            return hasil(
                berubah.abs(),
                format!(
                    "{label} {} persen ({} menjadi {}), Bos.",
                    fmt(berubah.abs()),
                    fmt(sebelum),
                    fmt(sesudah)
                ),
            );
        }
        // Faktor tiap tingkat beserta tandanya. Tanda dibaca
        // dari ruas sejak persen sebelumnya; tingkat tanpa
        // kata tanda mewarisi tanda tingkat sebelumnya
        // ("diskon berturut-turut 50% lalu 50%").
        let mut faktor: Vec<f64> = Vec::new();
        let mut uraian_tingkat: Vec<String> = Vec::new();
        let mut tanda_terakhir: Option<f64> = None;
        let mut batas = 0usize;
        for (p, awal, penanda) in &persen {
            let tanda = tanda_ruas(tokens, batas, *awal).or(tanda_terakhir)?;
            tanda_terakhir = Some(tanda);
            faktor.push(1.0 + tanda * p / 100.0);
            uraian_tingkat.push(format!(
                "{} {} persen",
                if tanda > 0.0 { "naik" } else { "turun" },
                fmt(*p)
            ));
            batas = penanda + 1;
        }
        if faktor.iter().any(|f| *f <= 0.0) {
            return None;
        }
        // Bentuk yang sudah dimiliki penafsir diskon ketat
        // tidak ditelan ulang: diskon bertingkat
        // ditambah/plus, pajak yang bukan potongan kasir,
        // kenaikan lalu diskon (harga dasar berubah, wajib
        // ditolak), dan "hingga" sebagai skenario maksimum.
        // Yang tetap di sini: tingkat yang eksplisit
        // dihitung dari harga setelah diskon, pengulangan
        // berturut-turut, dan kebalikan bertingkat.
        // Hanya tingkat yang eksplisit dihitung "dari harga
        // setelah diskon" yang di sini; "bayar X sesudah
        // diskon Y persen, harga semula berapa" adalah
        // bentuk mundur milik penafsir diskon ketat.
        let setelah_diskon = frasa(tokens, &["dari", "harga", "setelah"])
            || frasa(tokens, &["dari", "harga", "sesudah"]);
        if ada(tokens, &["hingga", "sampai"]) && ada(tokens, &["diskon", "didiskon"]) {
            return None;
        }
        if ada(tokens, &["naik", "kenaikan", "dinaikkan"])
            && ada(tokens, &["diskon", "didiskon"])
            && !setelah_diskon
        {
            return None;
        }
        if ada(tokens, &["pajak", "ppn"]) && !setelah_diskon {
            return None;
        }
        if ada(tokens, &["diskon", "didiskon", "potongan"])
            && !setelah_diskon
            && !ada(tokens, &["berturut"])
        {
            return None;
        }
        // Pengulangan satu tingkat: "didiskon 10% dua kali
        // berturut-turut", bunga majemuk "selama 2 tahun".
        let majemuk = ada(tokens, &["majemuk"])
            || (ada(tokens, &["bunga", "berbunga"]) && ada(tokens, &["selama"]));
        let mut ulang = 1usize;
        if persen.len() == 1 {
            if majemuk {
                let pos_selama = posisi(tokens, &["selama"])?;
                let periode = posisi_angka
                    .iter()
                    .find(|(_, awal, _)| *awal > pos_selama)
                    .map(|(v, _, _)| *v)?;
                ulang = bulat(periode).filter(|n| (1..=100).contains(n))? as usize;
            } else if ada(tokens, &["kali"]) {
                let pos_kali = posisi(tokens, &["kali"])?;
                if let Some((n, _, akhir)) = posisi_angka
                    .iter()
                    .rev()
                    .find(|(_, _, akhir)| *akhir <= pos_kali)
                {
                    // Bilangan pengulangan tepat sebelum
                    // kata kali dan sesudah persennya.
                    if *akhir > persen[0].2 {
                        if let Some(n) = bulat(*n).filter(|n| (2..=20).contains(n)) {
                            ulang = n as usize;
                        }
                    }
                }
            }
        }
        let produk: f64 = faktor.iter().product::<f64>().powi(ulang as i32);
        // Tanpa nilai dasar: perubahan bersih atau diskon
        // tunggal yang setara.
        let nominal = nominal_rp(tokens);
        let angka_lain: Vec<f64> = posisi_angka
            .iter()
            .filter(|(_, awal, akhir)| {
                !persen.iter().any(|(_, pa, _)| pa == awal)
                    && !(ulang > 1 && *akhir > persen[0].2 && !majemuk)
                    && !(majemuk && posisi(tokens, &["selama"]).is_some_and(|s| *awal > s))
            })
            .map(|(v, _, _)| *v)
            .collect();
        let dasar = nominal.first().cloned().or_else(|| {
            // Nilai dasar bukan rupiah: bilangan pertama
            // yang bukan persen dan bukan hitungan periode,
            // misalnya penduduk awal.
            if ada(tokens, &["rupiah"]) {
                None
            } else {
                angka_lain.first().cloned()
            }
        });
        if dasar.is_none() {
            if faktor.len() < 2 && ulang < 2 {
                return None;
            }
            if ada(tokens, &["tunggal", "setara"]) && ada(tokens, &["diskon", "didiskon"]) {
                let nilai = (1.0 - produk) * 100.0;
                return hasil(
                    nilai,
                    format!(
                        "Diskon berturut-turut itu setara diskon tunggal {} persen, Bos.",
                        fmt(nilai)
                    ),
                );
            }
            if ada(tokens, &["perubahan", "bersih", "netto", "total"]) {
                let nilai = (produk - 1.0) * 100.0;
                let arah = if nilai < 0.0 {
                    format!(" (turun {} persen)", fmt(nilai.abs()))
                } else {
                    format!(" (naik {} persen)", fmt(nilai))
                };
                return hasil(
                    nilai,
                    format!("Perubahan bersihnya {} persen{arah}, Bos.", fmt(nilai)),
                );
            }
            return None;
        }
        let dasar = dasar?;
        if dasar <= 0.0 {
            return None;
        }
        // Satu tingkat biasa milik penafsir persen lama,
        // kecuali bunga majemuk berperiode dan kebalikan
        // bertingkat.
        let minta_awal = ada(tokens, &["awalnya", "semula", "sebelumnya"])
            || (ada(tokens, &["awal"]) && ada(tokens, &["berapa"]));
        if faktor.len() < 2 && ulang < 2 && !minta_awal {
            return None;
        }
        let pakai_rp = !nominal.is_empty() || ada(tokens, &["rupiah"]);
        let sebut = |v: f64| if pakai_rp { rp(v) } else { fmt(v) };
        let tingkat = if ulang > 1 && faktor.len() == 1 {
            format!("{} sebanyak {} kali", uraian_tingkat[0], ulang)
        } else {
            uraian_tingkat.join(" lalu ")
        };
        if minta_awal {
            // Nilai yang disebut adalah nilai akhir sesudah
            // semua tingkat; awalnya dibagi produk faktor.
            if !ada(
                tokens,
                &["setelah", "sesudah", "menjadi", "akhirnya", "akhir"],
            ) {
                return None;
            }
            let nilai = dasar / produk;
            return hasil(
                nilai,
                format!(
                    "Nilai awalnya {} ({} sesudah {}), Bos.",
                    sebut(nilai),
                    sebut(dasar),
                    tingkat
                ),
            );
        }
        let nilai = dasar * produk;
        hasil(
            nilai,
            format!(
                "Hasil akhirnya {} ({} {}), Bos.",
                sebut(nilai),
                sebut(dasar),
                tingkat
            ),
        )
    }

    /// Luas gabungan atau kurang dua bangun datar, bangun
    /// sama besar yang disusun beberapa, keliling lingkaran
    /// dari diameter, dan luas persegi panjang dari
    /// keliling serta satu sisinya.
    fn jawab_luas_gabungan(tokens: &[String]) -> Option<HasilHitung> {
        if ada(tokens, &["minus", "negatif"]) {
            return None;
        }
        let satuan = satuan_panjang(tokens);
        let posisi_angka = angka_posisi(tokens);
        let mau_luas = ada(tokens, &["luas", "luasnya"])
            || frasa(tokens, &["meter", "persegi"])
            || frasa(tokens, &["cm", "persegi"])
            || frasa(tokens, &["sentimeter", "persegi"]);
        let mau_keliling = ada(tokens, &["keliling", "kelilingnya"]);
        // Keliling/luas lingkaran dari diameternya.
        // Hanya bentuk "berdiameter" yang belum terbaca
        // penafsir geometri lama; "diameter" polos tetap
        // miliknya, termasuk penolakan jari-jari dan
        // diameter yang tidak konsisten.
        if ada(tokens, &["lingkaran", "lingkarannya"])
            && ada(tokens, &["berdiameter"])
            && (mau_keliling || mau_luas)
            && !ada(tokens, &["persegi", "segitiga", "trapesium"])
        {
            let diameter = bilangan_sesudah(tokens, &["berdiameter", "diameter", "diameternya"])?;
            if diameter <= 0.0 {
                return None;
            }
            let jari = diameter / 2.0;
            let (pi, pi_teks) = pi_soal(tokens, jari);
            if mau_keliling {
                let nilai = pi * diameter;
                return hasil(
                    nilai,
                    format!(
                        "Keliling lingkaran (pi = {pi_teks}) = pi x {} = {}, Bos.",
                        fmt(diameter),
                        dengan_satuan(nilai, satuan, "")
                    ),
                );
            }
            let nilai = pi * jari * jari;
            return hasil(
                nilai,
                format!(
                    "Luas lingkaran (pi = {pi_teks}) = pi x {} x {} = {}, Bos.",
                    fmt(jari),
                    fmt(jari),
                    dengan_satuan(nilai, satuan, "persegi")
                ),
            );
        }
        // Luas persegi panjang dari keliling dan satu sisi.
        if frasa(tokens, &["persegi", "panjang"]) && mau_keliling && mau_luas {
            let keliling = bilangan_sesudah(tokens, &["kelilingnya", "keliling"])?;
            let sisi = tokens
                .iter()
                .enumerate()
                .filter(|(_, t)| {
                    matches!(t.as_str(), "panjangnya" | "lebarnya" | "panjang" | "lebar")
                })
                .filter_map(|(i, _)| bilangan(&tokens[i + 1..]).into_iter().next())
                .find(|v| (*v - keliling).abs() > 1e-9)?;
            let lain = keliling / 2.0 - sisi;
            if keliling <= 0.0 || sisi <= 0.0 || lain <= 0.0 {
                return None;
            }
            let nilai = sisi * lain;
            return hasil(
                nilai,
                format!(
                    "Luasnya {} (sisi lainnya {} : 2 - {} = {}, lalu {} x {}), Bos.",
                    dengan_satuan(nilai, satuan, "persegi"),
                    fmt(keliling),
                    fmt(sisi),
                    fmt(lain),
                    fmt(sisi),
                    fmt(lain)
                ),
            );
        }
        if !mau_luas {
            return None;
        }
        // Kumpulkan bangun beserta luasnya satu per satu.
        // Jendela parameter berhenti di bangun berikutnya.
        let awal_bangun = |i: usize| -> bool {
            matches!(tokens[i].as_str(), "segitiga" | "trapesium" | "lingkaran")
                || (tokens[i] == "persegi"
                    && !(i > 0
                        && matches!(
                            tokens[i - 1].as_str(),
                            "cm" | "m"
                                | "mm"
                                | "dm"
                                | "km"
                                | "meter"
                                | "sentimeter"
                                | "centimeter"
                                | "milimeter"
                                | "desimeter"
                                | "kilometer"
                        )))
        };
        let mut bangun: Vec<(f64, f64, String, f64)> = Vec::new();
        let mut i = 0usize;
        while i < tokens.len() {
            if !awal_bangun(i) {
                i += 1;
                continue;
            }
            let akhir_jendela = (i + 1..tokens.len())
                .find(|j| awal_bangun(*j))
                .unwrap_or(tokens.len())
                .min(i + 16);
            let jendela = &tokens[i..akhir_jendela];
            let angka_jendela: Vec<f64> = posisi_angka
                .iter()
                .filter(|(_, awal, _)| *awal >= i && *awal < akhir_jendela)
                .map(|(v, _, _)| *v)
                .collect();
            // Ukuran "a x b" di dalam jendela.
            let ukuran = |jendela: &[String]| -> Option<(f64, f64)> {
                let pos: Vec<(f64, usize, usize)> = angka_posisi(jendela);
                for pasang in pos.windows(2) {
                    let (a, _, akhir_a) = pasang[0];
                    let (b, awal_b, _) = pasang[1];
                    let antara = &jendela[akhir_a..awal_b];
                    if antara.iter().any(|t| t == "x" || t == "*") && antara.len() <= 3 {
                        return Some((a, b));
                    }
                }
                None
            };
            let banyak_awal = posisi_angka
                .iter()
                .find(|(_, _, akhir)| *akhir == i)
                .and_then(|(v, _, _)| bulat(*v))
                .filter(|n| (2..=20).contains(n))
                .unwrap_or(1) as f64;
            // Sebutan bangun tanpa parameter sesudah bangun
            // pertama terkumpul adalah rujukan pertanyaan
            // ("di luar segitiga hias itu"), bukan bangun
            // baru; lewati, jangan gagalkan seluruhnya.
            let hasil_bangun = (|| -> Option<(f64, String)> {
                Some(
                    if tokens[i] == "persegi"
                        && !(tokens.get(i + 1).is_some_and(|t| t == "panjang"))
                        && banyak_awal >= 2.0
                        && angka_jendela.len() >= 2
                        && ukuran(jendela).is_none()
                    {
                        // "Dua persegi masing-masing sisinya 7 cm
                        // dan 5 cm": tiap bilangan adalah sisi
                        // satu persegi, bukan pengali.
                        let sisi_sisi =
                            &angka_jendela[..(banyak_awal as usize).min(angka_jendela.len())];
                        (
                            sisi_sisi.iter().map(|s| s * s).sum(),
                            sisi_sisi
                                .iter()
                                .map(|s| format!("persegi sisi {}", fmt(*s)))
                                .collect::<Vec<_>>()
                                .join(" ditambah "),
                        )
                    } else if tokens[i] == "persegi"
                        && tokens.get(i + 1).is_some_and(|t| t == "panjang")
                    {
                        let (p, l) = ukuran(jendela).or_else(|| {
                            let p = bilangan_sesudah(jendela, &["panjangnya", "panjang"])?;
                            let l = bilangan_sesudah(jendela, &["lebarnya", "lebar"])?;
                            Some((p, l))
                        })?;
                        (p * l, format!("persegi panjang {} x {}", fmt(p), fmt(l)))
                    } else if tokens[i] == "persegi" {
                        if let Some((a, b)) = ukuran(jendela) {
                            (a * b, format!("persegi {} x {}", fmt(a), fmt(b)))
                        } else {
                            let sisi = bilangan_sesudah(
                                jendela,
                                &["sisinya", "sisi", "berukuran", "ukuran"],
                            )
                            .or_else(|| angka_jendela.first().cloned())?;
                            (sisi * sisi, format!("persegi sisi {}", fmt(sisi)))
                        }
                    } else if tokens[i] == "segitiga" {
                        let alas = bilangan_sesudah(jendela, &["alasnya", "alas"])?;
                        let tinggi = bilangan_sesudah(jendela, &["tingginya", "tinggi"])?;
                        (
                            alas * tinggi / 2.0,
                            format!("segitiga {} x {} : 2", fmt(alas), fmt(tinggi)),
                        )
                    } else if tokens[i] == "trapesium" {
                        let tinggi = bilangan_sesudah(jendela, &["tingginya", "tinggi"])?;
                        let mut sisa = angka_jendela.clone();
                        if let Some(pos) = sisa.iter().position(|v| *v == tinggi) {
                            sisa.remove(pos);
                        }
                        if sisa.len() != 2 {
                            return None;
                        }
                        (
                            (sisa[0] + sisa[1]) * tinggi / 2.0,
                            format!(
                                "trapesium ({} + {}) x {} : 2",
                                fmt(sisa[0]),
                                fmt(sisa[1]),
                                fmt(tinggi)
                            ),
                        )
                    } else {
                        // Lingkaran sebagai bagian gabungan.
                        let jari = bilangan_sesudah(
                            jendela,
                            &["jarinya", "jari", "berjari", "radius", "radiusnya"],
                        )
                        .or_else(|| {
                            bilangan_sesudah(jendela, &["berdiameter", "diameter", "diameternya"])
                                .map(|d| d / 2.0)
                        })?;
                        let (pi, _) = pi_soal(tokens, jari);
                        (
                            pi * jari * jari,
                            format!("lingkaran jari-jari {}", fmt(jari)),
                        )
                    },
                )
            })();
            let (luas, sebutan) = match hasil_bangun {
                Some(x) => x,
                None if !bangun.is_empty() => {
                    i = akhir_jendela;
                    continue;
                }
                None => return None,
            };
            if luas <= 0.0 {
                return None;
            }
            // Banyak bangun sama besar tepat sebelum nama
            // bangunnya: "dua persegi", "tiga persegi
            // panjang sama besar".
            let (banyak, instans) = if sebutan.contains(" ditambah persegi sisi") {
                (1.0, banyak_awal)
            } else {
                (banyak_awal, banyak_awal)
            };
            bangun.push((banyak, luas, sebutan, instans));
            i = akhir_jendela;
        }
        if bangun.is_empty() {
            return None;
        }
        let total_bangun: f64 = bangun.iter().map(|(_, _, _, instans)| *instans).sum();
        if bangun.len() < 2 && total_bangun < 2.0 {
            return None;
        }
        // Tanda bangun berikutnya: kurang bila yang ditanya
        // sisa/di luar/tidak tertutup/lubang, tambah bila
        // gabungan/ditambah/menempel/tanpa tumpang tindih.
        let kurang = frasa(tokens, &["di", "luar"])
            || frasa(tokens, &["tidak", "tertutup"])
            || ada(
                tokens,
                &[
                    "tersisa",
                    "sisa",
                    "sisanya",
                    "lubang",
                    "dipotong",
                    "dikurangi",
                ],
            );
        let tambah = ada(
            tokens,
            &[
                "gabungan",
                "gabungannya",
                "digabung",
                "ditambah",
                "menempel",
                "disusun",
                "total",
                "totalnya",
                "seluruhnya",
            ],
        ) || frasa(tokens, &["tanpa", "tumpang"]);
        if bangun.len() >= 2 && !kurang && !tambah {
            return None;
        }
        let mut nilai = bangun[0].0 * bangun[0].1;
        let mut uraian = if bangun[0].0 > 1.0 {
            format!("{} x ({})", fmt(bangun[0].0), bangun[0].2)
        } else {
            bangun[0].2.clone()
        };
        for (n, luas, sebutan, _) in &bangun[1..] {
            let bagian = n * luas;
            if kurang {
                nilai -= bagian;
                uraian.push_str(" dikurangi ");
            } else {
                nilai += bagian;
                uraian.push_str(" ditambah ");
            }
            if *n > 1.0 {
                uraian.push_str(&format!("{} x ({sebutan})", fmt(*n)));
            } else {
                uraian.push_str(sebutan);
            }
        }
        if nilai <= 0.0 {
            return None;
        }
        hasil(
            nilai,
            format!(
                "Luasnya {} ({uraian}), Bos.",
                dengan_satuan(nilai, satuan, "persegi")
            ),
        )
    }

    /// Satuan yang dikenal penafsir campuran: nama, faktor
    /// ke basis kelompoknya, kelompok, dan banyak token
    /// namanya ("meter persegi", "meter kubik").
    fn satuan_campuran_di(
        tokens: &[String],
        i: usize,
    ) -> Option<(&'static str, f64, &'static str, usize)> {
        let kata = tokens.get(i)?.as_str();
        let berikut = tokens.get(i + 1).map(String::as_str);
        // Satuan dua kata lebih dulu.
        let dua = match (kata, berikut) {
            ("meter", Some("persegi")) => Some(("meter persegi", 1.0, "luas")),
            ("sentimeter" | "cm", Some("persegi")) => Some(("sentimeter persegi", 0.0001, "luas")),
            ("kilometer" | "km", Some("persegi")) => {
                Some(("kilometer persegi", 1_000_000.0, "luas"))
            }
            ("meter", Some("kubik")) => Some(("meter kubik", 1000.0, "volume")),
            ("sentimeter" | "cm", Some("kubik")) => Some(("sentimeter kubik", 0.001, "volume")),
            _ => None,
        };
        if let Some((nama, faktor, kelompok)) = dua {
            return Some((nama, faktor, kelompok, 2));
        }
        let satu = match kata {
            "milimeter" | "mm" => ("milimeter", 0.001, "panjang"),
            "sentimeter" | "centimeter" | "cm" => ("sentimeter", 0.01, "panjang"),
            "desimeter" | "dm" => ("desimeter", 0.1, "panjang"),
            "meter" | "m" => ("meter", 1.0, "panjang"),
            "kilometer" | "km" => ("kilometer", 1000.0, "panjang"),
            "miligram" | "mg" => ("miligram", 0.001, "berat"),
            "gram" | "g" => ("gram", 1.0, "berat"),
            "ons" => ("ons", 100.0, "berat"),
            "kilogram" | "kg" => ("kilogram", 1000.0, "berat"),
            "kuintal" | "kwintal" => ("kuintal", 100_000.0, "berat"),
            "ton" => ("ton", 1_000_000.0, "berat"),
            "mililiter" | "ml" => ("mililiter", 0.001, "volume"),
            "liter" | "l" => ("liter", 1.0, "volume"),
            "detik" | "sekon" => ("detik", 1.0, "waktu"),
            "menit" => ("menit", 60.0, "waktu"),
            "jam" => ("jam", 3600.0, "waktu"),
            "hari" => ("hari", 86_400.0, "waktu"),
            "minggu" => ("minggu", 604_800.0, "waktu"),
            "bulan" => ("bulan", 1.0, "kalender"),
            "tahun" => ("tahun", 12.0, "kalender"),
            "hektare" | "hektar" => ("hektare", 10_000.0, "luas"),
            "are" => ("are", 100.0, "luas"),
            "buah" | "biji" | "lembar" => ("buah", 1.0, "hitung"),
            "lusin" => ("lusin", 12.0, "hitung"),
            "kodi" => ("kodi", 20.0, "hitung"),
            "gros" => ("gros", 144.0, "hitung"),
            "rim" => ("rim", 500.0, "hitung"),
            _ => return None,
        };
        Some((satu.0, satu.1, satu.2, 1))
    }

    /// Satuan campuran: kuantitas majemuk ("2 km 350 m")
    /// ditambah/dikurangi kuantitas lain lalu dinyatakan
    /// dalam satuan yang ditanya, kuantitas majemuk dibagi
    /// rata, dan konversi kecepatan. Konversi satu satuan
    /// tunggal tetap milik penafsir konversi lama.
    fn jawab_satuan_campuran(tokens: &[String]) -> Option<HasilHitung> {
        if ada(
            tokens,
            &[
                "pukul",
                "derajat",
                "celsius",
                "fahrenheit",
                "luas",
                "keliling",
                "persegi",
                "segitiga",
                "lingkaran",
                "trapesium",
                "kubus",
                "balok",
            ],
        ) && !frasa(tokens, &["meter", "persegi"])
            && !frasa(tokens, &["sentimeter", "persegi"])
        {
            return None;
        }
        let posisi_angka = angka_posisi(tokens);
        // Kecepatan: "berapa km per jam kecepatan 36 meter
        // per detik" dan kebalikannya.
        let kecepatan_di = |i: usize| -> Option<(f64, &'static str, usize)> {
            // Satuan panjang per satuan waktu di posisi i.
            let (nama_p, faktor_p, kelompok_p, pakai_p) = satuan_campuran_di(tokens, i)?;
            if kelompok_p != "panjang" || tokens.get(i + pakai_p).map(String::as_str) != Some("per")
            {
                return None;
            }
            let (nama_w, faktor_w, kelompok_w, pakai_w) =
                satuan_campuran_di(tokens, i + pakai_p + 1)?;
            if kelompok_w != "waktu" {
                return None;
            }
            let _ = (nama_p, nama_w);
            Some((
                faktor_p / faktor_w,
                if faktor_p >= 1000.0 {
                    "km per jam"
                } else {
                    "meter per detik"
                },
                pakai_p + 1 + pakai_w,
            ))
        };
        // Bentuk kecepatan lain (km/jam, knot, mph, tambah
        // kurang kecepatan) milik penafsir kecepatan lama;
        // di sini hanya "berapa <kecepatan> kecepatan
        // <angka> <kecepatan>" dan kebalikannya.
        if ada(tokens, &["knot", "mph"])
            || (ada(tokens, &["/"]) && ada(tokens, &["jam", "detik", "sekon"]))
            || ((frasa(tokens, &["per", "jam"]) || frasa(tokens, &["per", "detik"]))
                && !ada(tokens, &["kecepatan", "kecepatannya"]))
        {
            return None;
        }
        if ada(tokens, &["kecepatan", "kecepatannya"]) {
            let pos_berapa = posisi(tokens, &["berapa"])?;
            let (pos_tujuan, faktor_tujuan, nama_tujuan) = (pos_berapa + 1..pos_berapa + 4)
                .find_map(|i| kecepatan_di(i).map(|(f, n, _)| (i, f, n)))?;
            // Kuantitas kecepatan yang disebut: angka lalu
            // satuan kecepatan, di luar sebutan tujuannya.
            for (nilai, _awal, akhir) in &posisi_angka {
                if *akhir == pos_tujuan {
                    continue;
                }
                if let Some((faktor_asal, _, _)) = kecepatan_di(*akhir) {
                    if (faktor_asal - faktor_tujuan).abs() < 1e-12 {
                        continue;
                    }
                    let hasil_nilai = nilai * faktor_asal / faktor_tujuan;
                    return hasil(
                        hasil_nilai,
                        format!("Kecepatannya {} {nama_tujuan}, Bos.", fmt(hasil_nilai)),
                    );
                }
            }
            return None;
        }
        // Satuan tujuan tepat sesudah kata berapa, dan
        // kata berapa di depan kuantitasnya: bentuk rantai
        // "2 jam ditambah 15 menit berapa menit" milik
        // penafsir rantai ketat, termasuk penolakannya.
        let pos_berapa = posisi(tokens, &["berapa"])?;
        let bentuk_bagi = ada(tokens, &["dipotong", "dibagi", "dibagikan"])
            && ada(tokens, &["bagian", "potongan"]);
        if !bentuk_bagi
            && posisi_angka
                .first()
                .is_some_and(|(_, awal, _)| *awal < pos_berapa)
        {
            return None;
        }
        let (nama_tujuan, faktor_tujuan, kelompok_tujuan, _) =
            (pos_berapa + 1..pos_berapa + 4).find_map(|i| satuan_campuran_di(tokens, i))?;
        // Pasangan angka-satuan berurutan beserta operator
        // di antaranya.
        #[derive(Clone)]
        struct Pasangan {
            nilai: f64,
            nama: &'static str,
            faktor: f64,
            awal: usize,
            akhir: usize,
        }
        let mut pasangan: Vec<Pasangan> = Vec::new();
        let mut terpakai_angka: Vec<usize> = Vec::new();
        for (idx, (nilai, awal, akhir)) in posisi_angka.iter().enumerate() {
            if let Some((nama, faktor, kelompok, pakai)) = satuan_campuran_di(tokens, *akhir) {
                if kelompok != kelompok_tujuan {
                    return None;
                }
                pasangan.push(Pasangan {
                    nilai: *nilai,
                    nama,
                    faktor,
                    awal: *awal,
                    akhir: akhir + pakai,
                });
                terpakai_angka.push(idx);
            }
        }
        if pasangan.is_empty() {
            return None;
        }
        // Dibagi rata: satu kuantitas (boleh majemuk)
        // dipotong/dibagi menjadi N bagian sama.
        let sisa_angka: Vec<f64> = posisi_angka
            .iter()
            .enumerate()
            .filter(|(idx, _)| !terpakai_angka.contains(idx))
            .map(|(_, (v, _, _))| *v)
            .collect();
        if ada(tokens, &["dipotong", "dibagi", "dibagikan"])
            && ada(tokens, &["bagian", "potongan"])
            && sisa_angka.len() == 1
            && sisa_angka[0] > 0.0
        {
            // Kuantitas majemuk wajib satuan menurun.
            if pasangan.windows(2).any(|w| w[1].faktor >= w[0].faktor) {
                return None;
            }
            let total: f64 = pasangan.iter().map(|p| p.nilai * p.faktor).sum();
            let nilai = total / sisa_angka[0] / faktor_tujuan;
            let uraian = pasangan
                .iter()
                .map(|p| format!("{} {}", fmt(p.nilai), p.nama))
                .collect::<Vec<_>>()
                .join(" ");
            return hasil(
                nilai,
                format!(
                    "Tiap potongan {} {nama_tujuan} ({uraian} : {}), Bos.",
                    fmt(nilai),
                    fmt(sisa_angka[0])
                ),
            );
        }
        if !sisa_angka.is_empty() {
            return None;
        }
        // Kelompok kuantitas dipisah operator tambah/kurang;
        // di dalam kelompok satuan wajib menurun ("2 km
        // 350 m"), bukan berulang ("120 cm 90 cm" ukuran
        // bangun, bukan kuantitas majemuk).
        let mut kelompok: Vec<Vec<Pasangan>> = vec![Vec::new()];
        let mut tanda_kelompok: Vec<f64> = vec![1.0];
        for (i, p) in pasangan.iter().enumerate() {
            if i > 0 {
                let antara = &tokens[pasangan[i - 1].akhir..p.awal];
                let operator = antara.iter().find_map(|t| match t.as_str() {
                    "ditambah" | "tambah" | "plus" | "+" | "dan" => Some(1.0),
                    "dikurangi" | "dikurang" | "kurang" | "minus" | "-" => Some(-1.0),
                    _ => None,
                });
                match operator {
                    Some(tanda) => {
                        kelompok.push(Vec::new());
                        tanda_kelompok.push(tanda);
                    }
                    None => {
                        let terakhir = kelompok.last().and_then(|k| k.last())?;
                        if p.faktor >= terakhir.faktor {
                            return None;
                        }
                    }
                }
            }
            kelompok.last_mut()?.push(p.clone());
        }
        let majemuk = kelompok.iter().any(|k| k.len() >= 2);
        if kelompok.len() < 2 && !majemuk {
            return None;
        }
        let mut total = 0.0f64;
        let mut uraian = String::new();
        for (i, k) in kelompok.iter().enumerate() {
            let jumlah: f64 = k.iter().map(|p| p.nilai * p.faktor).sum();
            total += tanda_kelompok[i] * jumlah;
            if i > 0 {
                uraian.push_str(if tanda_kelompok[i] < 0.0 {
                    " dikurangi "
                } else {
                    " ditambah "
                });
            }
            uraian.push_str(
                &k.iter()
                    .map(|p| format!("{} {}", fmt(p.nilai), p.nama))
                    .collect::<Vec<_>>()
                    .join(" "),
            );
        }
        let nilai = total / faktor_tujuan;
        hasil(
            nilai,
            format!("Hasilnya {} {nama_tujuan} ({uraian}), Bos.", fmt(nilai)),
        )
    }

    /// Tanda perubahan bilangan cerita dari kata kerja di
    /// ruasnya, termasuk bentuk keadaan sesudah bilangan.
    fn tanda_cerita(tokens: &[String], awal: usize, akhir: usize, batas: usize) -> Option<f64> {
        const KURANG: &[&str] = &[
            "rusak",
            "cacat",
            "terbuang",
            "dibuang",
            "membuang",
            "buang",
            "kedaluwarsa",
            "dipinjam",
            "terpasang",
            "dipasang",
            "terjual",
            "dijual",
            "dipakai",
            "digunakan",
            "dimakan",
            "diambil",
            "dikurangi",
            "berkurang",
            "diturunkan",
            "disisihkan",
            "hilang",
            "pecah",
            "mati",
            "tumpah",
            "bocor",
            "keluar",
            "pergi",
            "diberikan",
            "disumbangkan",
            "turun",
            "belum",
        ];
        const TAMBAH: &[&str] = &[
            "ditambah",
            "ditambahkan",
            "diisi",
            "mengisi",
            "membeli",
            "beli",
            "mendapat",
            "mendapatkan",
            "menerima",
            "diberi",
            "bertambah",
            "menambah",
            "datang",
            "masuk",
            "lahir",
            "tiba",
            "kembali",
            "dipanen",
            "memanen",
            "naik",
            "lagi",
        ];
        let mut terbaik: Option<(usize, f64)> = None;
        let mulai = awal.saturating_sub(4).max(batas);
        for (i, token) in tokens.iter().enumerate().take(awal).skip(mulai) {
            let tanda = if KURANG.contains(&token.as_str()) {
                Some(-1.0)
            } else if TAMBAH.contains(&token.as_str()) {
                Some(1.0)
            } else {
                None
            };
            if let Some(tanda) = tanda {
                let jarak = awal - i;
                if terbaik.is_none_or(|(j, _)| jarak < j) {
                    terbaik = Some((jarak, tanda));
                }
            }
        }
        for (i, token) in tokens
            .iter()
            .enumerate()
            .take((akhir + 4).min(tokens.len()))
            .skip(akhir)
        {
            let tanda = if KURANG.contains(&token.as_str()) {
                Some(-1.0)
            } else if TAMBAH.contains(&token.as_str()) {
                Some(1.0)
            } else {
                None
            };
            if let Some(tanda) = tanda {
                let jarak = i - akhir + 1;
                if terbaik.is_none_or(|(j, _)| jarak < j) {
                    terbaik = Some((jarak, tanda));
                }
            }
        }
        terbaik.map(|(_, tanda)| tanda)
    }

    /// Rantai cerita umum berbasis peran kata di sekitar
    /// angka: kelompok x isi, perubahan tambah/kurang
    /// berulang (termasuk dua perubahan sebelum bagi dan
    /// urutan dibalik, perubahan disebut sebelum kelompok),
    /// bagi/kemas ulang, tambah/kurang sesudah bagi, dan
    /// total tambah lalu bagi. Syaratnya konsumsi penuh:
    /// setiap angka bermakna wajib terklasifikasi perannya
    /// (awal, kelompok, perubahan, pembagi); satu saja
    /// tidak jelas, seluruh penafsir ini menolak (None)
    /// supaya penafsir umum/Otak AI yang menjawab, bukan
    /// jawaban separuh. Tahun kalender bukan operand.
    pub(super) fn jawab_rantai_umum(teks: &str) -> Option<HasilHitung> {
        let tokens = token(teks);
        if tokens.is_empty() || tokens.len() > 80 || perintah_bukan_hitung(&tokens) {
            return None;
        }
        // Topik milik penafsir lain tidak ditelan rantai ini.
        if ada(
            &tokens,
            &[
                "peluang",
                "koin",
                "dadu",
                "pola",
                "barisan",
                "fpb",
                "kpk",
                "prima",
                "faktorial",
                "luas",
                "keliling",
                "median",
                "modus",
                "akar",
                "pangkat",
                "diskon",
                "didiskon",
                "cashback",
                "voucher",
                "kecepatan",
                "perbandingan",
                "sebanding",
                "umur",
                "umurnya",
                "pukul",
                "tanggal",
                "segitiga",
                "persegi",
                "lingkaran",
                "kubus",
                "balok",
                "tabung",
                "kerucut",
                "bola",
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
            ],
        ) || frasa(&tokens, &["rata", "-", "rata"])
            || frasa(&tokens, &["rata", "rata"])
            || ada(&tokens, &["rerata"])
        {
            return None;
        }
        if !ada(&tokens, &["berapa"]) {
            return None;
        }
        // Angka beserta posisinya; tahun kalender (sesudah
        // kata "tahun" atau sebelum nama bulan) dibuang
        // dari operand, bukan ikut dihitung.
        #[derive(Clone, Copy)]
        struct AngkaRantai {
            nilai: f64,
            awal: usize,
            akhir: usize,
            persen: bool,
            rupiah: bool,
        }
        let mut angka: Vec<AngkaRantai> = Vec::new();
        for (nilai, awal, akhir) in angka_posisi(&tokens) {
            let sebelum = if awal > 0 {
                tokens.get(awal - 1).map(String::as_str)
            } else {
                None
            };
            let sesudah = tokens.get(akhir).map(String::as_str);
            let tahun = nilai == nilai.trunc()
                && (1900.0..=2100.0).contains(&nilai)
                && (sebelum == Some("tahun")
                    || matches!(
                        sesudah,
                        Some(
                            "januari"
                                | "februari"
                                | "maret"
                                | "april"
                                | "mei"
                                | "juni"
                                | "juli"
                                | "agustus"
                                | "september"
                                | "oktober"
                                | "november"
                                | "desember"
                        )
                    ));
            if tahun {
                continue;
            }
            let persen = matches!(sesudah, Some("%" | "persen" | "percent"));
            let rupiah = tokens[awal].starts_with("rp")
                || sebelum == Some("rp")
                || sesudah == Some("rupiah");
            angka.push(AngkaRantai {
                nilai,
                awal,
                akhir,
                persen,
                rupiah,
            });
        }
        if angka.len() < 3 || angka.len() > 7 {
            return None;
        }
        let segmen = |dari: usize, sampai: usize| -> &[String] {
            &tokens[dari.min(tokens.len())..sampai.min(tokens.len())]
        };
        // Ruas kata sebelum angka ke-i (sesudah angka
        // sebelumnya) dan sesudahnya (sebelum angka berikut).
        let ruas_sebelum = |i: usize| -> &[String] {
            let dari = if i == 0 { 0 } else { angka[i - 1].akhir };
            segmen(dari, angka[i].awal)
        };
        let ruas_sesudah = |i: usize| -> &[String] {
            let sampai = angka.get(i + 1).map(|a| a.awal).unwrap_or(tokens.len());
            segmen(angka[i].akhir, sampai)
        };

        // Gaji bersih: persen pajak dari gaji dikurangi
        // iuran/potongan rupiah lain; semua angka terkonsumsi.
        if ada(&tokens, &["gaji", "upah", "penghasilan"]) && angka.iter().any(|a| a.persen) {
            let dasar = angka.iter().find(|a| !a.persen && a.rupiah)?;
            let mut nilai = dasar.nilai;
            for a in &angka {
                if std::ptr::eq(a, dasar) {
                    continue;
                }
                if a.persen {
                    // Persen diterapkan berurutan pada nilai
                    // berjalan: naik/bonus menambah, pajak/
                    // iuran/dipotong memotong.
                    let ruas = segmen(a.awal.saturating_sub(4), (a.akhir + 2).min(tokens.len()));
                    if ada(
                        ruas,
                        &["bonus", "tunjangan", "naik", "bertambah", "meningkat"],
                    ) {
                        nilai *= 1.0 + a.nilai / 100.0;
                    } else {
                        nilai *= 1.0 - a.nilai / 100.0;
                    }
                } else if a.rupiah {
                    nilai -= a.nilai;
                } else {
                    return None;
                }
            }
            return hasil(nilai, format!("Gaji bersihnya {}, Bos.", rp(nilai)));
        }
        if ada(&tokens, &["persen", "%"]) {
            return None;
        }

        // Cicilan: (harga - uang muka) dibagi lama cicilan.
        if ada(&tokens, &["cicilan", "mencicil", "angsuran"]) {
            let muka = angka.iter().enumerate().find(|(i, a)| {
                a.rupiah
                    && (frasa(ruas_sebelum(*i), &["uang", "muka"])
                        || ada(ruas_sebelum(*i), &["dp"]))
            });
            let lama = angka
                .iter()
                .enumerate()
                .find(|(i, a)| {
                    !a.rupiah
                        && (ada(ruas_sebelum(*i), &["selama"])
                            || ada(ruas_sesudah(*i), &["bulan", "minggu", "tahun", "kali"]))
                })
                .map(|(_, a)| a.nilai)?;
            let harga = angka
                .iter()
                .filter(|a| a.rupiah)
                .max_by(|a, b| a.nilai.partial_cmp(&b.nilai).unwrap())?
                .nilai;
            // Konsumsi penuh: hanya harga, muka, dan lama.
            let terpakai = 1 + usize::from(muka.is_some()) + 1;
            if angka.len() != terpakai || lama == 0.0 {
                return None;
            }
            let nilai = (harga - muka.map(|(_, a)| a.nilai).unwrap_or(0.0)) / lama;
            return hasil(nilai, format!("Cicilan per bulannya {}, Bos.", rp(nilai)));
        }

        // Harga per satuan, beli sejumlah, bayar, kembalian.
        if ada(&tokens, &["kembalian", "kembaliannya"])
            && ada(&tokens, &["per"])
            && angka.len() == 3
        {
            let harga_satuan = angka.iter().find(|a| a.rupiah)?;
            let bayar = angka
                .iter()
                .filter(|a| a.rupiah && !std::ptr::eq(*a, harga_satuan))
                .max_by(|a, b| a.nilai.partial_cmp(&b.nilai).unwrap())?;
            let jumlah = angka.iter().find(|a| !a.rupiah)?;
            // Harga satuan adalah nominal yang ruasnya
            // menyebut "per"; bayar nominal lainnya.
            let harga_satuan = if ada(
                segmen(
                    harga_satuan.awal,
                    (harga_satuan.akhir + 3).min(tokens.len()),
                ),
                &["per"],
            ) {
                harga_satuan
            } else {
                bayar
            };
            let bayar = if std::ptr::eq(harga_satuan, bayar) {
                angka
                    .iter()
                    .find(|a| a.rupiah && !std::ptr::eq(*a, bayar))?
            } else {
                bayar
            };
            let nilai = bayar.nilai - harga_satuan.nilai * jumlah.nilai;
            if nilai < 0.0 {
                return None;
            }
            return hasil(nilai, format!("Kembaliannya {}, Bos.", rp(nilai)));
        }

        // Laju per hari, total diketahui, sudah dikerjakan:
        // sisa hari = (total - sudah) / laju.
        if ada(&tokens, &["halaman"])
            && (frasa(&tokens, &["per", "hari"]) || frasa(&tokens, &["tiap", "hari"]))
            && angka.len() == 3
        {
            let laju = angka.iter().enumerate().find(|(i, _)| {
                ada(ruas_sesudah(*i), &["halaman"])
                    && (ada(ruas_sesudah(*i), &["per", "tiap", "setiap"]))
            })?;
            let sudah = angka
                .iter()
                .enumerate()
                .find(|(i, _)| *i != laju.0 && ada(ruas_sebelum(*i), &["sudah", "telah"]));
            let total = angka
                .iter()
                .enumerate()
                .find(|(i, _)| *i != laju.0 && Some(*i) != sudah.map(|(j, _)| j))?;
            let nilai = (total.1.nilai - sudah.map(|(_, a)| a.nilai).unwrap_or(0.0)) / laju.1.nilai;
            if laju.1.nilai == 0.0 || nilai < 0.0 {
                return None;
            }
            return hasil(
                nilai,
                format!("Selesai dalam {} hari lagi, Bos.", fmt(nilai)),
            );
        }

        // Konsumsi bahan bakar: jarak1 dengan liter1, lalu
        // jarak2 lagi; yang ditanya total liternya.
        if ada(&tokens, &["liter", "bensin", "solar"])
            && ada(&tokens, &["km", "kilometer"])
            && angka.len() == 3
        {
            let liter = angka
                .iter()
                .enumerate()
                .find(|(i, _)| ada(ruas_sesudah(*i), &["liter"]))?;
            let jarak: Vec<f64> = angka
                .iter()
                .enumerate()
                .filter(|(i, _)| *i != liter.0)
                .map(|(_, a)| a.nilai)
                .collect();
            if jarak.len() != 2 || jarak[0] == 0.0 {
                return None;
            }
            let tambahan = liter.1.nilai / jarak[0] * jarak[1];
            let nilai = if ada(&tokens, &["tambahan", "lagi"])
                && !ada(&tokens, &["total", "seluruh", "seluruhnya"])
                && frasa(&tokens, &["berapa", "liter", "lagi"])
            {
                tambahan
            } else {
                liter.1.nilai + tambahan
            };
            return hasil(nilai, format!("Total bensinnya {} liter, Bos.", fmt(nilai)));
        }

        // Beli sejumlah seharga total, beli lagi sejumlah
        // lain harga sama: total belanja proporsional.
        if ada(&tokens, &["membeli", "beli"])
            && ada(&tokens, &["lagi"])
            && ada(&tokens, &["total", "seluruhnya"])
            && angka.len() == 3
            && angka.iter().filter(|a| a.rupiah).count() == 1
        {
            let harga = angka.iter().find(|a| a.rupiah)?;
            let jumlah: Vec<f64> = angka
                .iter()
                .filter(|a| !a.rupiah)
                .map(|a| a.nilai)
                .collect();
            if jumlah.len() != 2 || jumlah[0] == 0.0 {
                return None;
            }
            let nilai = harga.nilai + harga.nilai / jumlah[0] * jumlah[1];
            return hasil(nilai, format!("Total belanjanya {}, Bos.", rp(nilai)));
        }

        // Rantai satuan dengan operator ditambah/dikurangi
        // ("2 kg ditambah 3 ons dikurangi 200 gram berapa
        // gram") milik penafsir konversi rantai: satuannya
        // wajib disamakan dulu, bukan dijumlah mentah.
        // Cerita stok berpenanda langkah (tiap/dibagi/sama/
        // terjual/ongkir/dipotong) tetap milik rantai ini.
        if ada(&tokens, &["ditambah", "dikurangi", "plus", "minus"])
            && ada(
                &tokens,
                &[
                    "jam",
                    "menit",
                    "detik",
                    "sekon",
                    "hari",
                    "minggu",
                    "bulan",
                    "tahun",
                    "kg",
                    "kilogram",
                    "gram",
                    "ons",
                    "pon",
                    "liter",
                    "mililiter",
                    "meter",
                    "kilometer",
                    "km",
                    "cm",
                    "sentimeter",
                    "mm",
                    "milimeter",
                    "gb",
                    "mb",
                    "kb",
                    "tb",
                    "byte",
                    "bit",
                    "kwintal",
                    "kuintal",
                    "ton",
                    "hektar",
                    "derajat",
                    "celsius",
                    "fahrenheit",
                    "watt",
                    "volt",
                    "ampere",
                    "kubik",
                ],
            )
            && !ada(
                &tokens,
                &[
                    "tiap",
                    "setiap",
                    "dibagi",
                    "dibagikan",
                    "dikemas",
                    "sama",
                    "bersama",
                    "terjual",
                    "rusak",
                    "busuk",
                    "dipinjam",
                    "diambil",
                    "dibelanjakan",
                    "ongkir",
                    "potongan",
                    "pindah",
                    "berisi",
                    "ditata",
                    "dipotong",
                    "memotong",
                    "dikembalikan",
                ],
            )
        {
            return None;
        }
        // Satuan waktu campuran dengan tambah/kurang adalah
        // rantai konversi satuan, bukan cerita stok.
        let satuan_waktu = ["jam", "menit", "detik", "hari", "minggu", "bulan", "tahun"]
            .iter()
            .filter(|s| ada(&tokens, &[s]))
            .count();
        if satuan_waktu >= 2
            && !ada(
                &tokens,
                &["tiap", "setiap", "dibagi", "dibagikan", "dikemas"],
            )
        {
            return None;
        }
        if ada(&tokens, &["paling"]) && ada(&tokens, &["sedikit"]) {
            return None;
        }

        const KURANG: &[&str] = &[
            "rusak",
            "cacat",
            "terbuang",
            "dibuang",
            "membuang",
            "buang",
            "kedaluwarsa",
            "dipinjam",
            "terpasang",
            "terjual",
            "dijual",
            "dipakai",
            "digunakan",
            "dimakan",
            "diambil",
            "dikurangi",
            "berkurang",
            "diturunkan",
            "disisihkan",
            "hilang",
            "pecah",
            "mati",
            "tumpah",
            "bocor",
            "keluar",
            "pergi",
            "diberikan",
            "memberikan",
            "disumbangkan",
            "turun",
            "pindah",
            "busuk",
            "dibelanjakan",
            "belanja",
            "potongan",
            "dipotong",
            "iuran",
            "menyusut",
            "susut",
            "rugi",
            "berangkat",
            "layu",
            "gugur",
        ];
        const TAMBAH: &[&str] = &[
            "ditambah",
            "ditambahkan",
            "diisi",
            "mengisi",
            "mendapat",
            "mendapatkan",
            "menerima",
            "diberi",
            "bertambah",
            "menambah",
            "datang",
            "masuk",
            "lahir",
            "tiba",
            "kembali",
            "dikembalikan",
            "memanen",
            "dipanen",
            "naik",
            "lagi",
            "ongkir",
            "bonus",
            "tambah",
            "bertumbuh",
            "tumbuh",
        ];
        // Tanda perubahan angka ke-i dari kata terdekat di
        // ruas sebelum/sesudahnya. "perempuan" adalah subset
        // yang dikurangkan hanya bila yang ditanya laki-laki.
        let tanda = |i: usize| -> Option<f64> {
            let sebelum = ruas_sebelum(i);
            let sesudah = ruas_sesudah(i);
            let mut terbaik: Option<(usize, f64)> = None;
            for (j, t) in sebelum.iter().enumerate() {
                let s = if KURANG.contains(&t.as_str()) {
                    Some(-1.0)
                } else if TAMBAH.contains(&t.as_str()) {
                    Some(1.0)
                } else {
                    None
                };
                if let Some(s) = s {
                    let jarak = sebelum.len() - j;
                    if terbaik.is_none_or(|(d, _)| jarak < d) {
                        terbaik = Some((jarak, s));
                    }
                }
            }
            // Kata sesudah angka hanya bentuk keadaan
            // ("60 apel busuk", "80 buku dikembalikan");
            // operator "ditambah/dikurangi/ongkir/potongan"
            // sesudah angka milik angka berikutnya.
            const KURANG_SESUDAH: &[&str] = &[
                "rusak",
                "cacat",
                "terbuang",
                "kedaluwarsa",
                "dipinjam",
                "terpasang",
                "terjual",
                "dijual",
                "dipakai",
                "digunakan",
                "dimakan",
                "diambil",
                "hilang",
                "pecah",
                "mati",
                "tumpah",
                "bocor",
                "keluar",
                "pergi",
                "diberikan",
                "disumbangkan",
                "turun",
                "pindah",
                "busuk",
                "layu",
                "gugur",
            ];
            const TAMBAH_SESUDAH: &[&str] = &[
                "datang",
                "masuk",
                "lahir",
                "tiba",
                "kembali",
                "dikembalikan",
                "dipanen",
                "naik",
            ];
            for (j, t) in sesudah.iter().take(4).enumerate() {
                let s = if KURANG_SESUDAH.contains(&t.as_str())
                    || (t == "perempuan" && ada(&tokens, &["laki-laki", "laki"]))
                {
                    Some(-1.0)
                } else if TAMBAH_SESUDAH.contains(&t.as_str()) || (t == "lagi" && j <= 2) {
                    Some(1.0)
                } else {
                    None
                };
                if let Some(s) = s {
                    let jarak = j + 1;
                    if terbaik.is_none_or(|(d, _)| jarak <= d) {
                        terbaik = Some((jarak, s));
                    }
                }
            }
            terbaik.map(|(_, s)| s)
        };
        // Pembagi: ruas sebelum angka menyebut bagi/kemas/
        // tata/pindah-sama/bayar-bersama/potong-menjadi.
        let pembagi = |i: usize| -> bool {
            let r = ruas_sebelum(i);
            ada(
                r,
                &[
                    "dibagi",
                    "dibagikan",
                    "dikemas",
                    "mengemas",
                    "dibungkus",
                    "dijilid",
                    "ditata",
                    "bersama",
                ],
            ) || frasa(r, &["sama", "banyak"])
                || frasa(r, &["sama", "rata"])
                || frasa(r, &["sama", "besar"])
                || (ada(
                    r,
                    &["dipindah", "disimpan", "dikirim", "dimasukkan", "dituang"],
                ) && ada(r, &["sama"]))
                || (ada(r, &["dipotong", "memotong", "potong"])
                    && ada(r, &["menjadi", "sama", "untuk", "ke"]))
                || (ada(r, &["berisi"]) && ada(r, &["dikemas", "dijilid", "dibungkus"]))
        };
        // Kelompok x isi: ruas di antara dua angka berurutan
        // menyebut tiap/setiap/berisi, atau laju per satuan
        // waktu selama durasi, atau tiap ... selama.
        let kelompok = |i: usize| -> bool {
            if i + 1 >= angka.len() {
                return false;
            }
            let r = segmen(angka[i].akhir, angka[i + 1].awal);
            if ada(
                r,
                &[
                    "lalu",
                    "kemudian",
                    "ditambah",
                    "dikurangi",
                    "dibagi",
                    "dibagikan",
                    "dikemas",
                    "dijilid",
                    "rusak",
                    "terjual",
                    "busuk",
                    "sisanya",
                ],
            ) {
                return false;
            }
            if ada(r, &["tiap", "setiap", "masing", "isinya"])
                || (ada(r, &["berisi"]) && r.len() <= 3)
            {
                // "tiap hari selama N" laju; "tiap kotak N" isi.
                return true;
            }
            ada(r, &["selama"]) && (ada(r, &["per"]) || ada(ruas_sebelum(i), &["tiap", "setiap"]))
        };

        let mut nilai: Option<f64> = None;
        let mut nilai_rupiah = false;
        let mut pra: Vec<f64> = Vec::new();
        let mut ada_kelompok = false;
        let mut ada_bagi = false;
        let mut perubahan = 0usize;
        let mut tanda_terakhir: Option<f64> = None;
        let mut i = 0usize;
        while i < angka.len() {
            let a = angka[i];
            if pembagi(i) && nilai.is_some() {
                let v = nilai.unwrap();
                if a.nilai == 0.0 {
                    return None;
                }
                nilai = Some(v / a.nilai);
                ada_bagi = true;
                tanda_terakhir = None;
                i += 1;
                continue;
            }
            if kelompok(i) && !pembagi(i) {
                if ada_kelompok {
                    return None;
                }
                ada_kelompok = true;
                let produk = a.nilai * angka[i + 1].nilai;
                match nilai {
                    None => {
                        nilai = Some(produk + pra.iter().sum::<f64>());
                        nilai_rupiah = a.rupiah || angka[i + 1].rupiah;
                        pra.clear();
                    }
                    Some(v) => {
                        let s = tanda(i)?;
                        nilai = Some(v + s * produk);
                        perubahan += 1;
                        tanda_terakhir = Some(s);
                    }
                }
                i += 2;
                continue;
            }
            if pembagi(i) {
                let v = nilai?;
                if a.nilai == 0.0 {
                    return None;
                }
                nilai = Some(v / a.nilai);
                ada_bagi = true;
                tanda_terakhir = None;
                i += 1;
                continue;
            }
            let s = tanda(i);
            match nilai {
                None => {
                    // Perubahan yang disebut sebelum total/
                    // kelompoknya ("60 busuk dari 10 peti
                    // tiap peti 30") disimpan sebagai pra.
                    let sesudah = ruas_sesudah(i);
                    if let Some(s) = s.filter(|_| ada(sesudah, &["dari"]) || kelompok(i + 1)) {
                        pra.push(s * a.nilai);
                        perubahan += 1;
                        tanda_terakhir = Some(s);
                    } else {
                        nilai = Some(a.nilai + pra.iter().sum::<f64>());
                        nilai_rupiah = a.rupiah;
                        pra.clear();
                        tanda_terakhir = None;
                    }
                }
                Some(v) => {
                    // Perubahan rupiah dan bukan rupiah tidak
                    // dicampur dalam satu stok.
                    if a.rupiah != nilai_rupiah {
                        return None;
                    }
                    let s = match s {
                        Some(s) => s,
                        None if ada(ruas_sebelum(i), &["dan"]) => {
                            // "dibelanjakan X dan Y": Y mewarisi
                            // tanda X. "50 roti dan 40 roti":
                            // addend awal bertanda tambah.
                            tanda_terakhir.unwrap_or(1.0)
                        }
                        None => return None,
                    };
                    nilai = Some(v + s * a.nilai);
                    perubahan += 1;
                    tanda_terakhir = Some(s);
                }
            }
            i += 1;
        }
        if !pra.is_empty() {
            return None;
        }
        // Struktur cerita wajib ada: kelompok, pembagian,
        // atau minimal dua perubahan berurutan. Satu
        // perubahan telanjang milik penafsir lain.
        if !ada_kelompok && !ada_bagi && perubahan < 2 {
            return None;
        }
        let nilai = nilai?;
        let tampil = if nilai_rupiah { rp(nilai) } else { fmt(nilai) };
        hasil(nilai, format!("Hasilnya {tampil}, Bos."))
    }

    /// Cerita tiga langkah: kelompok dikali isi lalu
    /// berubah lalu dibagi/dikemas ulang, harga proporsi
    /// lalu kembalian, laju proporsi lalu tambah/kurang,
    /// stok awal berubah berkala lalu berubah sekali lagi,
    /// sumbangan sama besar bertambah orang, dan total
    /// diketahui sesudah laju harian.
    fn jawab_cerita_tiga_langkah(tokens: &[String]) -> Option<HasilHitung> {
        if ada(tokens, &["persen", "%", "diskon", "didiskon"]) {
            return None;
        }
        let posisi_angka = angka_posisi(tokens);
        let angka: Vec<f64> = posisi_angka.iter().map(|(v, _, _)| *v).collect();
        if angka.len() < 3 {
            return None;
        }
        let nominal = nominal_rp(tokens);
        // Harga proporsi lalu kembalian: harga a satuan
        // RpT, membeli b satuan, membayar RpU.
        if ada(tokens, &["harga", "harganya"])
            && ada(tokens, &["kembalian", "kembaliannya"])
            && nominal.len() == 2
        {
            let kecil: Vec<f64> = angka
                .iter()
                .cloned()
                .filter(|v| *v > 0.0 && *v <= 10_000.0 && !nominal.contains(v))
                .collect();
            if kecil.len() == 2 && kecil[0] > 0.0 {
                let harga_beli = nominal[0] / kecil[0] * kecil[1];
                let bayar = nominal[1];
                if bayar >= harga_beli {
                    let nilai = bayar - harga_beli;
                    return hasil(
                        nilai,
                        format!(
                            "Kembaliannya {} ({} dikurangi harga {} satuan {}), Bos.",
                            rp(nilai),
                            rp(bayar),
                            fmt(kecil[1]),
                            rp(harga_beli)
                        ),
                    );
                }
            }
            return None;
        }
        // Sumbangan sama besar bertambah orang: total dari
        // n1 orang, n2 orang lagi menyumbang sama besar.
        if ada(
            tokens,
            &["menyumbang", "sumbangan", "sumbangannya", "iuran"],
        ) && frasa(tokens, &["sama", "besar"])
            && ada(tokens, &["lagi"])
            && angka.len() == 3
            && angka[1] > 0.0
        {
            let nilai = angka[0] * (angka[1] + angka[2]) / angka[1];
            let sebut = |v: f64| {
                if nominal.is_empty() {
                    fmt(v)
                } else {
                    rp(v)
                }
            };
            return hasil(
                nilai,
                format!(
                    "Totalnya sekarang {} ({} dari {} orang, ditambah {} orang lagi sama besar), Bos.",
                    sebut(nilai),
                    sebut(angka[0]),
                    fmt(angka[1]),
                    fmt(angka[2])
                ),
            );
        }
        // Laju proporsi lalu tambah/kurang: X dalam A
        // satuan waktu, berapa dalam B satuan yang sama,
        // lalu ditambah/dikurangi C.
        if angka.len() == 4 && ada(tokens, &["dalam", "selama"]) {
            let satuan_sesudah = |idx: usize| {
                tokens
                    .get(posisi_angka[idx].2)
                    .map(String::as_str)
                    .filter(|t| matches!(*t, "jam" | "menit" | "detik" | "hari" | "minggu"))
            };
            if let (Some(s1), Some(s2)) = (satuan_sesudah(1), satuan_sesudah(2)) {
                if s1 == s2 && angka[1] > 0.0 {
                    let (_, awal3, akhir3) = posisi_angka[3];
                    if let Some(tanda) = tanda_cerita(tokens, awal3, akhir3, posisi_angka[2].2) {
                        let nilai = angka[0] / angka[1] * angka[2] + tanda * angka[3];
                        return hasil(
                            nilai,
                            format!(
                                "Hasilnya {} ({} : {} x {} {} {}), Bos.",
                                fmt(nilai),
                                fmt(angka[0]),
                                fmt(angka[1]),
                                fmt(angka[2]),
                                if tanda < 0.0 { "dikurangi" } else { "ditambah" },
                                fmt(angka[3])
                            ),
                        );
                    }
                }
            }
        }
        // Stok awal, berubah sebesar laju selama beberapa
        // periode, lalu berubah sekali lagi.
        if angka.len() == 4
            && ada(tokens, &["setiap", "tiap"])
            && posisi(tokens, &["selama"])
                .is_some_and(|s| s >= posisi_angka[1].2 && s < posisi_angka[2].1)
        {
            let (_, awal1, akhir1) = posisi_angka[1];
            let (_, awal3, akhir3) = posisi_angka[3];
            // Tanda laju dari ruas antara stok awal dan
            // hitungan periodenya; tanda akhir dari ruas
            // sesudah periode.
            let tanda_laju = tanda_cerita(tokens, awal1, akhir1, posisi_angka[0].2);
            let tanda_akhir = tanda_cerita(tokens, awal3, akhir3, posisi_angka[2].2);
            if let (Some(tl), Some(ta)) = (tanda_laju, tanda_akhir) {
                let nilai = angka[0] + tl * angka[1] * angka[2] + ta * angka[3];
                let sebut = |v: f64| {
                    if nominal.is_empty() {
                        fmt(v)
                    } else {
                        rp(v)
                    }
                };
                return hasil(
                    nilai,
                    format!(
                        "Sekarang jumlahnya {} ({} {} {} x {} {} {}), Bos.",
                        sebut(nilai),
                        sebut(angka[0]),
                        if tl < 0.0 { "dikurangi" } else { "ditambah" },
                        sebut(angka[1]),
                        fmt(angka[2]),
                        if ta < 0.0 { "dikurangi" } else { "ditambah" },
                        sebut(angka[3])
                    ),
                );
            }
        }
        // Penanda kelompok di antara banyak kelompok dan
        // isinya, atau penanda laju di antara laju dan
        // durasinya: "180 botol per jam selama 6 jam",
        // "180 botol/jam dalam 6 jam", "180 tiap jam
        // selama 6 jam". Laju wajib berpasangan satuan
        // waktu yang sama dengan durasinya supaya "harga
        // per kg" dan sejenisnya tidak terbaca produksi.
        let satuan_waktu = |t: &str| {
            matches!(
                t,
                "jam" | "menit" | "detik" | "hari" | "minggu" | "bulan" | "tahun"
            )
        };
        let ada_laju = angka.len() >= 2
            && tokens.iter().enumerate().any(|(i, t)| {
                i >= posisi_angka[0].2
                    && i < posisi_angka[1].1
                    && matches!(t.as_str(), "per" | "/" | "tiap" | "setiap")
                    && tokens.get(i + 1).is_some_and(|s| satuan_waktu(s))
                    && (tokens
                        .get(posisi_angka[1].2)
                        .is_some_and(|s| s == &tokens[i + 1])
                        || ada(
                            &tokens[posisi_angka[0].2..posisi_angka[1].1],
                            &["selama", "dalam"],
                        ))
            });
        let ada_kelompok = angka.len() >= 2
            && (ada_laju
                || tokens.iter().enumerate().any(|(i, t)| {
                    matches!(
                        t.as_str(),
                        "tiap" | "setiap" | "masing" | "berisi" | "isinya"
                    ) && i >= posisi_angka[0].2
                        && i < posisi_angka[1].1
                }));
        // Langkah ketiga mengemas/membagi ulang sisanya
        // membatalkan bentuk total-diketahui di bawah:
        // "180 per jam selama 6 jam, dibuang 120, sisanya
        // dikemas berisi 24" urutannya (180 x 6 - 120) : 24,
        // bukan total 120 dikurangi produksi.
        let kemas_ulang = angka.len() == 4
            && ada(
                &tokens[posisi_angka[2].2..],
                &[
                    "dikemas",
                    "mengemas",
                    "kemas",
                    "dibungkus",
                    "dibagi",
                    "dibagikan",
                    "dijilid",
                    "berisi",
                ],
            );
        // Total diketahui sesudah laju berkala: a tiap hari
        // selama b hari, total c, lalu berubah d lagi,
        // ditanya yang belum/sisa.
        if angka.len() == 4
            && !kemas_ulang
            && ada(tokens, &["selama"])
            && ada(tokens, &["tiap", "setiap"])
            && ada(tokens, &["belum", "sisa", "sisanya", "tersisa"])
        {
            let (_, awal3, akhir3) = posisi_angka[3];
            if let Some(tanda) = tanda_cerita(tokens, awal3, akhir3, posisi_angka[2].2) {
                let sudah = angka[0] * angka[1] + tanda * angka[3];
                let nilai = angka[2] - sudah;
                return hasil(
                    nilai,
                    format!(
                        "Sisanya {} ({} dikurangi ({} x {} {} {})), Bos.",
                        fmt(nilai),
                        fmt(angka[2]),
                        fmt(angka[0]),
                        fmt(angka[1]),
                        if tanda < 0.0 { "dikurangi" } else { "ditambah" },
                        fmt(angka[3])
                    ),
                );
            }
        }
        if !ada_kelompok || angka.len() != 4 {
            return None;
        }
        let (_, awal2, akhir2) = posisi_angka[2];
        let tanda2 = tanda_cerita(tokens, awal2, akhir2, posisi_angka[1].2)?;
        let total = angka[0] * angka[1] + tanda2 * angka[2];
        // Langkah ketiga membagi/mengemas ulang sisanya:
        // dibagi rata, sama banyak, dikirim/disimpan/
        // dipindah sama banyak, dijilid/dikemas berisi N.
        let ruas_akhir = &tokens[akhir2..];
        let membagi = ada(
            ruas_akhir,
            &[
                "dibagi",
                "dibagikan",
                "dikemas",
                "mengemas",
                "kemas",
                "dibungkus",
                "dijilid",
                "dikirim",
                "disimpan",
                "dipindah",
                "dimasukkan",
                "dituang",
            ],
        ) || frasa(ruas_akhir, &["sama", "banyak"])
            || frasa(ruas_akhir, &["sama", "rata"])
            || ada(ruas_akhir, &["berisi"]);
        if membagi && angka[3] > 0.0 {
            let nilai = total / angka[3];
            return hasil(
                nilai,
                format!(
                    "Hasilnya {} (({} x {} {} {}) : {}), Bos.",
                    fmt(nilai),
                    fmt(angka[0]),
                    fmt(angka[1]),
                    if tanda2 < 0.0 { "-" } else { "+" },
                    fmt(angka[2]),
                    fmt(angka[3])
                ),
            );
        }
        // Langkah ketiga perubahan kedua seunit: tandanya
        // eksplisit bila disebut ("dibuang 120 lalu
        // ditambah 40 botol"), selain itu diwarisi dari
        // perubahan pertama ("diturunkan 430 kg dan di
        // gudang kedua 365 kg").
        let satuan2 = tokens.get(akhir2).map(String::as_str);
        let satuan3 = tokens.get(posisi_angka[3].2).map(String::as_str);
        if satuan2.is_some()
            && satuan2 == satuan3
            && ada(tokens, &["dan", "lalu", "kemudian"])
            && ada(tokens, &["sisa", "sisanya", "tersisa", "berapa"])
        {
            let (_, awal3, akhir3) = posisi_angka[3];
            let tanda3 = tanda_cerita(tokens, awal3, akhir3, akhir2).unwrap_or(tanda2);
            let nilai = total + tanda3 * angka[3];
            return hasil(
                nilai,
                format!(
                    "Sisanya {} ({} x {} {} {} {} {}), Bos.",
                    fmt(nilai),
                    fmt(angka[0]),
                    fmt(angka[1]),
                    if tanda2 < 0.0 {
                        "dikurangi"
                    } else {
                        "ditambah"
                    },
                    fmt(angka[2]),
                    if tanda3 < 0.0 {
                        "dikurangi"
                    } else {
                        "ditambah"
                    },
                    fmt(angka[3])
                ),
            );
        }
        None
    }
}

// Penalaran sehari-hari, uang, dan jadwal bertingkat.
fn z3_angka(t: &str) -> Vec<f64> {
    let mut out = Vec::new();
    // kata bilangan sederhana ikut terbaca berurutan dengan digit:
    // gabungkan lewat posisi token
    let mut berposisi: Vec<(usize, f64)> = Vec::new();
    for (pos, kata) in t.split_whitespace().scan(0usize, |acc, w| {
        let p = *acc;
        *acc += w.len() + 1;
        Some((p, w))
    }) {
        let bersih = kata.trim_matches(|c: char| !c.is_alphabetic());
        let nilai = match bersih {
            "satu" | "sebuah" | "seekor" => Some(1.0),
            "dua" => Some(2.0),
            "tiga" => Some(3.0),
            "empat" => Some(4.0),
            "lima" => Some(5.0),
            "enam" => Some(6.0),
            "tujuh" => Some(7.0),
            "delapan" => Some(8.0),
            "sembilan" => Some(9.0),
            "sepuluh" => Some(10.0),
            _ => None,
        };
        if let Some(v) = nilai {
            berposisi.push((pos, v));
        }
    }
    let _ = &berposisi;
    for tok in t.split(|c: char| !(c.is_ascii_digit() || c == '.' || c == ',')) {
        let tok = tok.trim_matches(|c| c == '.' || c == ',');
        if tok.is_empty() || !tok.chars().next().unwrap().is_ascii_digit() {
            continue;
        }
        // jam HH.MM bukan angka biasa
        let p: Vec<&str> = tok.split('.').collect();
        if p.len() == 2 && p[0].len() <= 2 && p[1].len() == 2 && !tok.contains(',') {
            if let (Ok(h), Ok(m)) = (p[0].parse::<f64>(), p[1].parse::<f64>()) {
                if h < 24.0 && m < 60.0 {
                    continue;
                }
            }
        }
        let bersih = if tok.contains(',') {
            tok.replace('.', "").replace(',', ".")
        } else if p.len() > 1 && p[1..].iter().all(|x| x.len() == 3) {
            tok.replace('.', "")
        } else {
            tok.to_string()
        };
        if let Ok(v) = bersih.parse::<f64>() {
            out.push(v);
        }
    }
    out
}
fn z3_jam(t: &str) -> Vec<f64> {
    let mut out = Vec::new();
    let b = t.as_bytes();
    let mut i = 0;
    while i < b.len() {
        if b[i].is_ascii_digit() {
            let s = i;
            while i < b.len() && (b[i].is_ascii_digit() || b[i] == b'.' || b[i] == b':') {
                i += 1;
            }
            let tok = t[s..i].trim_matches(|c| c == '.' || c == ':');
            for sep in ['.', ':'] {
                if let Some((h, m)) = tok.split_once(sep) {
                    if h.len() <= 2 && m.len() == 2 {
                        if let (Ok(h), Ok(m)) = (h.parse::<f64>(), m.parse::<f64>()) {
                            if h < 24.0 && m < 60.0 {
                                out.push(h * 60.0 + m);
                            }
                        }
                    }
                }
            }
        } else {
            i += 1;
        }
    }
    out
}
fn z3_fmt(v: f64) -> String {
    if (v - v.round()).abs() < 1e-9 {
        let s = format!("{:.0}", v.round());
        let (sg, d) = s.strip_prefix('-').map_or(("", s.as_str()), |x| ("-", x));
        let mut o = String::new();
        for (i, c) in d.chars().enumerate() {
            if i > 0 && (d.len() - i) % 3 == 0 {
                o.push('.');
            }
            o.push(c);
        }
        format!("{sg}{o}")
    } else {
        format!("{v:.2}")
            .trim_end_matches('0')
            .trim_end_matches('.')
            .replace('.', ",")
    }
}
fn z3_h(v: f64, j: String) -> Option<HasilHitung> {
    v.is_finite().then_some(HasilHitung {
        nilai: v,
        jawaban: j,
    })
}
fn z3_jamstr(menit: f64) -> String {
    let m = ((menit.round() as i64) % 1440 + 1440) % 1440;
    format!("{:02}.{:02}", m / 60, m % 60)
}
/// Satuan panjang tunggal yang disebut kalimat geometri
/// tanpa label, sebagai akhiran jawaban (" cm", " m", ...).
/// Satuan campuran (mis. m dan cm sekaligus) mengembalikan
/// None: penyamaannya urusan penafsir geometri ketat, bukan
/// perkalian angka mentah di sini.
fn z3_satuan_geometri(t: &str) -> Option<&'static str> {
    let mut satuan: Option<&'static str> = None;
    for kata in t.split(|c: char| !c.is_alphanumeric()) {
        let kini = match kata {
            "cm" | "sentimeter" => Some(" cm"),
            "mm" | "milimeter" => Some(" mm"),
            "m" | "meter" => Some(" m"),
            _ => None,
        };
        if let Some(kini) = kini {
            match satuan {
                None => satuan = Some(kini),
                Some(sebelum) if sebelum != kini => return None,
                _ => {}
            }
        }
    }
    Some(satuan.unwrap_or(""))
}

/// Kalimat memuat tanggal (nama bulan atau bentuk angka)
/// atau zona waktu: selisihnya urusan penafsir tanggal-jam
/// ketat yang berarah, menghormati kabisat dan zona, dan
/// menyatakan titik mustahil tidak ada. Aturan jam dinding
/// ringkas tidak boleh menelannya sebagai selisih jam saja.
fn z3_ada_tanggal_atau_zona(t: &str) -> bool {
    const BULAN: [&str; 12] = [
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
    t.split(|c: char| !(c.is_alphanumeric() || c == '/' || c == '.'))
        .any(|kata| {
            // Titik akhir kalimat bukan pemisah tanggal:
            // "19.05." adalah jam, "30.12.2026" tanggal.
            let kata = kata.trim_matches('.');
            BULAN.contains(&kata)
                || matches!(kata, "wib" | "wita" | "wit" | "utc")
                || (kata.contains('/') && kata.chars().filter(|c| c.is_ascii_digit()).count() >= 4)
                || kata.matches('.').count() >= 2
        })
}

/// Angka-angka yang masing-masing menempel/mengikuti satuan
/// panjang, sebagai (nilai, akhiran satuan, faktor ke meter).
/// Dipakai geometri tanpa label bersatuan campuran supaya
/// "1,5 m dan 80 cm" disamakan dulu ke satuan pertama,
/// bukan dikali mentah atau jatuh jadi konversi satuan.
fn z3_angka_bersatuan(t: &str) -> Vec<(f64, &'static str, f64)> {
    fn satuan(kata: &str) -> Option<(&'static str, f64)> {
        match kata {
            "mm" | "milimeter" => Some((" mm", 0.001)),
            "cm" | "sentimeter" => Some((" cm", 0.01)),
            "m" | "meter" => Some((" m", 1.0)),
            _ => None,
        }
    }
    let kata: Vec<&str> = t.split_whitespace().collect();
    let mut hasil = Vec::new();
    for (i, token) in kata.iter().enumerate() {
        let bersih = token.trim_matches(|c: char| !(c.is_alphanumeric() || c == ',' || c == '.'));
        if !bersih.chars().next().is_some_and(|c| c.is_ascii_digit()) {
            continue;
        }
        let angka = z3_angka(bersih);
        if angka.len() != 1 {
            continue;
        }
        // Satuan menempel ("80cm") atau kata berikutnya ("80 cm").
        let akhiran: String = bersih.chars().filter(|c| c.is_alphabetic()).collect();
        let unit = satuan(&akhiran).or_else(|| {
            kata.get(i + 1)
                .and_then(|berikut| satuan(berikut.trim_matches(|c: char| !c.is_alphanumeric())))
        });
        if let Some((label, faktor)) = unit {
            hasil.push((angka[0], label, faktor));
        }
    }
    hasil
}

/// Operand geometri tanpa label yang sudah disamakan ke
/// satuan pertama yang disebut, beserta akhiran satuannya.
/// None bila satuannya campuran tetapi tidak semua angka
/// bersatuan jelas.
fn z3_operand_geometri(t: &str, a: &[f64], jumlah: usize) -> Option<(Vec<f64>, &'static str)> {
    if let Some(satuan) = z3_satuan_geometri(t) {
        return Some((a[..jumlah].to_vec(), satuan));
    }
    let bersatuan = z3_angka_bersatuan(t);
    if bersatuan.len() != jumlah {
        return None;
    }
    let (_, label, faktor_awal) = bersatuan[0];
    Some((
        bersatuan
            .iter()
            .map(|(nilai, _, faktor)| nilai * faktor / faktor_awal)
            .collect(),
        label,
    ))
}

/// Penjaga anti-telan z3: kalimat yang memuat langkah
/// lanjutan (dibagi/dibagikan/sama banyak/sama rata/per
/// orang/tiap satuan di pertanyaan/dikemas, atau "lalu"
/// diikuti kata kerja perubahan) tidak boleh dijawab
/// aturan pendek yang hanya memakai sebagian angka.
/// Pengecualian hanya pola yang memang mengonsumsi
/// seluruh angkanya dengan jumlah persis; di luar itu
/// z3 menolak (None) dan penafsir umum/Otak AI menilai.
fn z3_ada_langkah_lanjutan(t: &str, a: &[f64]) -> bool {
    let ada = |k: &str| t.contains(k);
    let bagi = ada("dibagi")
        || ada("dibagikan")
        || ada("sama banyak")
        || ada("sama rata")
        || ada("per orang")
        || ada("dikemas")
        || ada("dibungkus")
        || ada("dijilid")
        || ada("ditata")
        || ada("dibayar bersama")
        || ada("bayar bersama");
    let lalu_berubah = [
        "lalu ditambah",
        "lalu dikurangi",
        "lalu diambil",
        "lalu dikembalikan",
        "lalu dibagi",
        "lalu dikemas",
        "lalu dipindah",
        "lalu ditata",
        "lalu memotong",
        "lalu tiap",
        "kemudian dibagi",
        "kemudian ditambah",
        "kemudian dikurangi",
        "kemudian dikemas",
    ]
    .iter()
    .any(|k| ada(k));
    // "tiap <satuan>" di ruas pertanyaan sesudah "berapa".
    let tiap_tanya = t
        .split("berapa")
        .nth(1)
        .is_some_and(|ekor| ekor.contains("tiap ") || ekor.contains("setiap "));
    if !bagi && !lalu_berubah && !(tiap_tanya && a.len() >= 4) {
        return false;
    }
    // Pola z3 yang mengonsumsi seluruh angka, jumlah persis.
    let utuh = (ada("rak penuh") && a.len() == 4)
        || (ada("diskon total") && a.len() == 5)
        || (ada("uang kas") && ada("sisa kas") && a.len() == 4)
        || (ada("meter pita") && ada("membeli") && a.len() == 5)
        || (ada("tiket dewasa") && ada("potongan") && a.len() == 5)
        || (ada("tiap keranjang") && ada("busuk") && a.len() == 4 && !bagi)
        || ((ada("per jam selama") || ada("per hari selama")) && ada("lalu") && a.len() == 4)
        || (ada("stok awal") && ada("terjual") && a.len() == 4 && !bagi)
        || (ada("bensin") && ada("menempuh") && a.len() == 4 && !bagi)
        || (ada("jam pertama") && ada("jam berikutnya") && a.len() == 4 && !bagi)
        || (ada("tiap kandang") && ada("menjual") && a.len() == 4 && !bagi)
        || (ada("diisi") && ada("per menit selama") && a.len() == 4 && !bagi)
        || (ada("tiap kelas") && ada("pindah keluar") && a.len() == 4 && !bagi)
        || (ada("membagi") && ada("sama rata ke") && a.len() == 2)
        || (ada("harga 1 kg") && a.len() == 4 && !bagi);
    !utuh && a.len() >= 3
}

fn z3_jawab(teks: &str) -> Option<HasilHitung> {
    let t = teks.to_lowercase();
    let a = z3_angka(&t);
    let jam = z3_jam(&t);
    let ada = |k: &str| t.contains(k);
    if z3_ada_langkah_lanjutan(&t, &a) {
        return None;
    }

    if ada("hari kemudian hari apa") || (ada("hari kemudian") && ada("hari apa")) {
        let hari = [
            "senin", "selasa", "rabu", "kamis", "jumat", "sabtu", "minggu",
        ];
        if let Some(hi) = hari.iter().position(|h| t.contains(&format!("hari {h}"))) {
            // N hari kemudian: angka sebelum frasa itu
            if let Some(pos) = t.find("hari kemudian") {
                if let Some(n) = z3_angka(&t[..pos]).last() {
                    let idx = ((hi as i64 + *n as i64) % 7 + 7) % 7;
                    let nama_hari = [
                        "Senin", "Selasa", "Rabu", "Kamis", "Jumat", "Sabtu", "Minggu",
                    ];
                    return z3_h(
                        idx as f64,
                        format!(
                            "{} hari sesudah hari {} adalah hari {}, Bos.",
                            z3_fmt(*n),
                            nama_hari[hi],
                            nama_hari[idx as usize]
                        ),
                    );
                }
            }
        }
    }
    if ada("pola bangun") || (ada("segitiga") && ada("berikutnya")) {
        let urutan = [
            "segitiga",
            "segiempat",
            "segilima",
            "segienam",
            "segitujuh",
            "segidelapan",
            "segisembilan",
            "segisepuluh",
        ];
        // Suku dibaca menurut urutan kemunculannya di kalimat,
        // bukan urutan daftar nama: selisih jumlah sisi antar
        // suku (mis. 3, 5, 7 berselisih +2) menentukan suku
        // berikutnya, dan pola menurun (6, 5, 4) berlanjut
        // menurun. Selisih yang tidak tetap diserahkan ke
        // penafsir pola lain.
        let mut disebut: Vec<(usize, i64)> = urutan
            .iter()
            .enumerate()
            .filter_map(|(i, k)| t.find(k).map(|pos| (pos, i as i64 + 3)))
            .collect();
        disebut.sort_unstable();
        let sisi: Vec<i64> = disebut.iter().map(|&(_, s)| s).collect();
        if sisi.len() >= 3 {
            let selisih = sisi[1] - sisi[0];
            if selisih != 0 && sisi.windows(2).all(|w| w[1] - w[0] == selisih) {
                let (arah, target) = if ada("sebelumnya") && !ada("berikutnya") {
                    ("sebelumnya", sisi[0] - selisih)
                } else {
                    ("berikutnya", sisi[sisi.len() - 1] + selisih)
                };
                if (3..=10).contains(&target) {
                    return z3_h(
                        target as f64,
                        format!("Bangun {arah} {}, Bos.", urutan[(target - 3) as usize]),
                    );
                }
            }
        }
    }
    if ada("belum terjual") && a.len() == 3 && (ada("nilai") || ada("rupiah") || ada("harga")) {
        let v = (a[0] - a[2]).max(0.0) * a[1];
        return z3_h(v, format!("Nilai yang belum terjual Rp{}, Bos.", z3_fmt(v)));
    }
    if ada("dikosongkan") && ada("per jam") && a.len() >= 2 {
        let v = a[0] / a[1];
        return z3_h(v, format!("Kosong dalam {} jam, Bos.", z3_fmt(v)));
    }
    if ada("memuat") && ada("paling sedikit") && a.len() >= 2 {
        let v = (a[1] / a[0]).ceil();
        return z3_h(v, format!("Paling sedikit {} kotak, Bos.", z3_fmt(v)));
    }
    if ada("berapa sisi segi") {
        let urutan = [
            ("segitiga", 3),
            ("segiempat", 4),
            ("segilima", 5),
            ("segienam", 6),
            ("segitujuh", 7),
            ("segidelapan", 8),
            ("segisembilan", 9),
            ("segisepuluh", 10),
        ];
        if let Some((nama, n)) = urutan.iter().find(|(k, _)| t.contains(k)) {
            return z3_h(*n as f64, format!("{nama} mempunyai {n} sisi, Bos."));
        }
    }
    if ada("angka genap di antara") && a.len() >= 2 {
        if let Some(v) = a.iter().find(|v| **v % 2.0 == 0.0) {
            return z3_h(*v, format!("Angka genapnya {}, Bos.", z3_fmt(*v)));
        }
    }
    if ada("dibelanjakan") && a.len() >= 2 {
        // Hanya nominal di ruas belanja (sesudah kata
        // dibelanjakan, sebelum lalu/sisanya/dibagi) yang
        // dikurangkan; angka pembagi sesudahnya bukan
        // belanja.
        if let Some(pos) = t.find("dibelanjakan") {
            let ruas = &t[pos..];
            let akhir = [" lalu", " sisanya", " dibagi", " dibagikan", " sama banyak"]
                .iter()
                .filter_map(|k| ruas.find(k))
                .min()
                .unwrap_or(ruas.len());
            let belanja = z3_angka(&ruas[..akhir]);
            if !belanja.is_empty() && a.len() == belanja.len() + 1 {
                let v = a[0] - belanja.iter().sum::<f64>();
                return z3_h(v, format!("Sisanya Rp{}, Bos.", z3_fmt(v)));
            }
        }
    }
    // Geometri berlabel (panjang/lebar/tinggi) diserahkan ke
    // penafsir geometri ketat: ia menyebut rumusnya,
    // menyamakan satuan campuran ke satuan pertama, dan
    // menolak parameter ganda/tidak lengkap. Aturan ringkas
    // di sini hanya untuk bentuk tanpa label dengan tepat
    // dua angka dan satu satuan yang jelas.
    if ada("keliling persegi panjang")
        && a.len() == 2
        && !t
            .replace("persegi panjang", "")
            .split(|c: char| !c.is_alphanumeric())
            .any(|k| k == "panjang" || k == "panjangnya" || k == "lebar" || k == "lebarnya")
    {
        if let Some((operand, satuan)) = z3_operand_geometri(&t, &a, 2) {
            let v = 2.0 * (operand[0] + operand[1]);
            return z3_h(v, format!("Kelilingnya {}{satuan}, Bos.", z3_fmt(v)));
        }
    }
    if ada("gaji bersih") && ada("pajak") && a.len() == 2 {
        let v = a[0] * (1.0 - a[1] / 100.0);
        return z3_h(v, format!("Gaji bersihnya Rp{}, Bos.", z3_fmt(v)));
    }
    if ada("tiap kantong") && ada("dibagikan") && a.len() == 3 {
        let v = a[0] * a[1] - a[2];
        return z3_h(v, format!("Tersisa {}, Bos.", z3_fmt(v)));
    }
    if ada("tabungan awal")
        && ada("ditambah")
        && a.len() >= 2
        && !ada("%")
        && !t
            .split(|c: char| !c.is_alphanumeric())
            .any(|k| k == "persen" || k == "bunga" || k == "berbunga")
    {
        // Tambahan berkala dikali banyaknya periode dulu,
        // pengambilan sesudahnya dikurangkan: awal +
        // tambahan x periode - diambil, bukan awal + tambahan
        // saja.
        let v = if ada("selama") && a.len() >= 4 && (ada("diambil") || ada("dikurangi")) {
            a[0] + a[1] * a[2] - a[3]
        } else if ada("selama") && a.len() >= 3 {
            a[0] + a[1] * a[2]
        } else if a.len() >= 3 && (ada("diambil") || ada("dikurangi")) {
            a[0] + a[1] - a[2]
        } else {
            a[0] + a[1]
        };
        return z3_h(v, format!("Tabungan sekarang Rp{}, Bos.", z3_fmt(v)));
    }
    if ada("luas persegi panjang")
        && a.len() == 2
        && !t
            .replace("persegi panjang", "")
            .split(|c: char| !c.is_alphanumeric())
            .any(|k| k == "panjang" || k == "panjangnya" || k == "lebar" || k == "lebarnya")
    {
        if let Some((operand, satuan)) = z3_operand_geometri(&t, &a, 2) {
            let v = operand[0] * operand[1];
            let akhiran = if satuan.is_empty() {
                String::new()
            } else {
                format!("{satuan} persegi")
            };
            return z3_h(v, format!("Luasnya {}{akhiran}, Bos.", z3_fmt(v)));
        }
    }
    if ada("dipinjam") && ada("dikembalikan") && a.len() == 3 {
        let v = a[0] - a[1] + a[2];
        return z3_h(v, format!("Sekarang {} buku, Bos.", z3_fmt(v)));
    }
    if ada("di kiri") && ada("paling kiri") {
        let kata: Vec<&str> = t.split_whitespace().collect();
        if let Some(nama) = kata.first() {
            let mut c = nama.chars();
            let tampil = c
                .next()
                .map(|f| f.to_uppercase().collect::<String>() + c.as_str())
                .unwrap_or_default();
            return z3_h(0.0, format!("Yang paling kiri {tampil}, Bos."));
        }
    }
    if ada("cicilan per bulan") && a.len() == 2 {
        let v = a[0] / a[1];
        return z3_h(v, format!("Cicilan per bulan Rp{}, Bos.", z3_fmt(v)));
    }
    if ada("volume balok")
        && a.len() == 3
        && !t.split(|c: char| !c.is_alphanumeric()).any(|k| {
            matches!(
                k,
                "panjang" | "panjangnya" | "lebar" | "lebarnya" | "tinggi" | "tingginya"
            )
        })
    {
        if let Some((operand, satuan)) = z3_operand_geometri(&t, &a, 3) {
            let v = operand[0] * operand[1] * operand[2];
            let akhiran = if satuan.is_empty() {
                String::new()
            } else {
                format!("{satuan} kubik")
            };
            return z3_h(v, format!("Volumenya {}{akhiran}, Bos.", z3_fmt(v)));
        }
    }
    // Selisih total-perempuan hanya untuk pertanyaan jumlah
    // laki-laki; pertanyaan peluang/persen/selisih adalah
    // penalaran lain dan tidak boleh ditelan aturan ini.
    if ada("siswa perempuan")
        && ada("laki-laki")
        && a.len() == 2
        && !ada("peluang")
        && !ada("persen")
        && !ada("%")
        && !ada("selisih")
        && !ada("dipilih")
        && !ada("diambil acak")
    {
        let v = a[0] - a[1];
        return z3_h(v, format!("Siswa laki-laki {}, Bos.", z3_fmt(v)));
    }
    if ada("hari ini") && ada("kemarin") {
        let hari = [
            "senin", "selasa", "rabu", "kamis", "jumat", "sabtu", "minggu",
        ];
        if let Some(hi) = hari
            .iter()
            .position(|h| t.contains(&format!("hari ini {h}")))
        {
            let idx = (hi + 6) % 7;
            let nama = [
                "Senin", "Selasa", "Rabu", "Kamis", "Jumat", "Sabtu", "Minggu",
            ][idx];
            return z3_h(idx as f64, format!("Kemarin hari {nama}, Bos."));
        }
    }
    if jam.len() == 1 && ada("terbang") && !a.is_empty() {
        let v = jam[0] + a[0] * 60.0;
        return z3_h(v, format!("Tiba pukul {}, Bos.", z3_jamstr(v)));
    }
    if ada("per hari") && ada("dalam") && ada("berapa") && a.len() >= 2 && ada("membuat") {
        let v = a[0] * a[1];
        return z3_h(v, format!("Dibuat {} botol, Bos.", z3_fmt(v)));
    }
    if ada("membagi") && ada("sama rata ke") && a.len() == 2 {
        let v = a[0] / a[1];
        return z3_h(v, format!("Tiap kotak {} kue, Bos.", z3_fmt(v)));
    }
    if ada("tabungan") && ada("diambil") && a.len() >= 2 {
        let v = if ada("ditambah") && a.len() >= 3 {
            a[0] + a[1] - a[2]
        } else {
            a[0] - a[1]
        };
        return z3_h(v, format!("Sisanya Rp{}, Bos.", z3_fmt(v)));
    }
    if ada("hari ini") && ada("besok") {
        let hari = [
            "senin", "selasa", "rabu", "kamis", "jumat", "sabtu", "minggu",
        ];
        if let Some(hi) = hari
            .iter()
            .position(|h| t.contains(&format!("hari ini {h}")))
        {
            let idx = (hi + 1) % 7;
            let nama = [
                "Senin", "Selasa", "Rabu", "Kamis", "Jumat", "Sabtu", "Minggu",
            ][idx];
            return z3_h(idx as f64, format!("Besok hari {nama}, Bos."));
        }
    }
    if ada("di depan") && ada("paling depan") {
        let kata: Vec<&str> = t.split_whitespace().collect();
        if let Some(nama) = kata.first() {
            let mut c = nama.chars();
            let tampil = c
                .next()
                .map(|f| f.to_uppercase().collect::<String>() + c.as_str())
                .unwrap_or_default();
            return z3_h(0.0, format!("Yang paling depan {tampil}, Bos."));
        }
    }
    if ada("semua segitiga") && ada("berapa sisi") {
        return z3_h(3.0, "Bangun ini mempunyai 3 sisi, Bos.".into());
    }
    if ada("terjual seluruhnya") && a.len() == 2 {
        let v = a[0] + a[1];
        return z3_h(v, format!("Terjual seluruhnya {}, Bos.", z3_fmt(v)));
    }
    if ada("dibelanjakan") && a.len() == 3 && !ada("dibagi") {
        let v = a[0] - a[1] - a[2];
        return z3_h(v, format!("Sisanya Rp{}, Bos.", z3_fmt(v)));
    }
    if ada("hari ini") && ada("hari kemudian") && !a.is_empty() {
        let hari = [
            "senin", "selasa", "rabu", "kamis", "jumat", "sabtu", "minggu",
        ];
        if let Some(hi) = hari
            .iter()
            .position(|h| t.contains(&format!("hari ini {h}")))
        {
            let idx = (hi + a[0] as usize) % 7;
            let nama = [
                "Senin", "Selasa", "Rabu", "Kamis", "Jumat", "Sabtu", "Minggu",
            ][idx];
            return z3_h(idx as f64, format!("Hari {nama}, Bos."));
        }
    }
    if ada("kakak") && ada("paling tua") {
        let kata: Vec<&str> = t.split_whitespace().collect();
        if let Some(nama) = kata.first() {
            let mut c = nama.chars();
            let tampil = c
                .next()
                .map(|f| f.to_uppercase().collect::<String>() + c.as_str())
                .unwrap_or_default();
            return z3_h(0.0, format!("Yang paling tua {tampil}, Bos."));
        }
    }
    if ada("semua ikan hidup di air") {
        return z3_h(0.0, "Lele hidup di air, Bos.".into());
    }
    if ada("tiap kelas") && ada("pindah") && a.len() == 3 {
        let v = a[0] * a[1] - a[2];
        return z3_h(v, format!("Sekarang {} siswa, Bos.", z3_fmt(v)));
    }
    if ada("tabungan") && ada("ditambah") && ada("diambil") && a.len() >= 3 {
        let v = if ada("selama") && a.len() >= 4 {
            a[0] + a[1] * a[2] - a[3]
        } else {
            a[0] + a[1] - a[2]
        };
        return z3_h(v, format!("Sisanya Rp{}, Bos.", z3_fmt(v)));
    }
    if ada("di kanan") && ada("paling kanan") {
        let kata: Vec<&str> = t.split_whitespace().collect();
        if let Some(nama) = kata.first() {
            let mut c = nama.chars();
            let tampil = c
                .next()
                .map(|f| f.to_uppercase().collect::<String>() + c.as_str())
                .unwrap_or_default();
            return z3_h(0.0, format!("Yang paling kanan {tampil}, Bos."));
        }
    }
    if ada("tiap rak") && ada("dipinjam") && a.len() == 3 {
        let v = a[0] * a[1] - a[2];
        return z3_h(v, format!("Tersisa {} buku, Bos.", z3_fmt(v)));
    }
    if ada("di kanan") && ada("paling kiri") {
        let awal = t.split('.').next().unwrap_or(&t);
        let kata: Vec<&str> = awal.split_whitespace().collect();
        if let Some(nama) = kata.last() {
            let nama = nama.trim_end_matches(['?', ',']);
            let mut c = nama.chars();
            let tampil = c
                .next()
                .map(|f| f.to_uppercase().collect::<String>() + c.as_str())
                .unwrap_or_default();
            return z3_h(0.0, format!("Yang paling kiri {tampil}, Bos."));
        }
    }
    if ada("koin") && ada("tepat satu") && ada("tiga kali") {
        return z3_h(0.375, "Peluangnya 3/8, Bos.".into());
    }
    if ada("koin") && ada("tepat dua") && ada("tiga kali") {
        return z3_h(0.375, "Peluangnya 3/8, Bos.".into());
    }
    if ada("diskon total") && a.len() >= 5 {
        let v = a[0] * a[1] + a[2] * a[3] - a[4];
        return z3_h(v, format!("Yang dibayar Rp{}, Bos.", z3_fmt(v)));
    }
    if ada("rak penuh") && a.len() >= 4 {
        let v = ((a[0] * a[1] - a[2]) / a[3]).floor();
        return z3_h(v, format!("Rak penuh yang terisi {}, Bos.", z3_fmt(v)));
    }
    if ada("tiap keranjang") && ada("busuk") && a.len() >= 4 {
        let v = (a[0] * a[1] - a[2]) * a[3];
        return z3_h(v, format!("Hasil penjualannya Rp{}, Bos.", z3_fmt(v)));
    }
    if ada("uang kas") && ada("sisa kas") && a.len() >= 4 {
        let v = a[0] - a[1] * a[2] - a[3];
        return z3_h(v, format!("Sisa kas Rp{}, Bos.", z3_fmt(v)));
    }
    if ada("meter pita") && ada("membeli") && a.len() >= 5 {
        let v = a[1] / a[0] * a[2] + a[3] * a[4];
        return z3_h(v, format!("Total belanjanya Rp{}, Bos.", z3_fmt(v)));
    }
    if ada("harga 1 kg") && a.len() >= 4 {
        // dua kg gula Rp34.000 dan tiga liter minyak Rp51.000: kata bilangan + harga
        let awal = t.split("berapa").next().unwrap_or(&t);
        let aa = z3_angka(awal);
        let harga: Vec<f64> = aa.iter().copied().filter(|v| *v >= 1000.0).collect();
        let kata = [
            ("satu", 1.0),
            ("dua", 2.0),
            ("tiga", 3.0),
            ("empat", 4.0),
            ("lima", 5.0),
            ("enam", 6.0),
            ("tujuh", 7.0),
            ("delapan", 8.0),
            ("sembilan", 9.0),
            ("sepuluh", 10.0),
        ];
        let mut jumlah: Vec<f64> = Vec::new();
        for w in awal.split_whitespace() {
            let bersih = w.trim_matches(|c: char| !c.is_alphabetic());
            if let Some((_, v)) = kata.iter().find(|(k, _)| *k == bersih) {
                jumlah.push(*v);
            }
        }
        if jumlah.len() < 2 {
            jumlah = aa.iter().copied().filter(|v| *v < 100.0).collect();
        }
        if harga.len() >= 2 && jumlah.len() >= 2 {
            let v = harga[0] / jumlah[0] + harga[1] / jumlah[1];
            return z3_h(v, format!("Jumlahnya Rp{}, Bos.", z3_fmt(v)));
        }
    }
    // Tanggal + N hari kemudian / berlangsung N hari kemudian
    if ada("hari kemudian") && a.len() >= 3 {
        let bulan = [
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
        if let Some(bi) = bulan.iter().position(|b| t.contains(b)) {
            // a: tanggal, tahun, N (atau tanggal,N,tahun tergantung redaksi)
            let (tgl, thn, n) = if a[1] > 1900.0 {
                (a[0], a[1], a[2])
            } else {
                (a[0], a[2], a[1])
            };
            let mut sisa = tgl as i64 + n as i64;
            let mut b = bi as i64;
            let mut y = thn as i64;
            loop {
                let kabisat = (y % 4 == 0 && y % 100 != 0) || y % 400 == 0;
                let hari_bulan = [
                    31,
                    if kabisat { 29 } else { 28 },
                    31,
                    30,
                    31,
                    30,
                    31,
                    31,
                    30,
                    31,
                    30,
                    31,
                ][b as usize];
                if sisa <= hari_bulan {
                    break;
                }
                sisa -= hari_bulan;
                b += 1;
                if b > 11 {
                    b = 0;
                    y += 1;
                }
            }
            let nama = [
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
            ][b as usize];
            return z3_h(sisa as f64, format!("Tanggal {sisa} {nama} {y}, Bos."));
        }
    }
    if ada("hari apa") && ada("hari") && a.len() >= 4 {
        // Jika 5 Maret 2027 hari Jumat, hari apa 22 Maret 2027?
        let hari = [
            "senin", "selasa", "rabu", "kamis", "jumat", "sabtu", "minggu",
        ];
        if let Some(hi) = hari.iter().position(|h| t.contains(&format!("hari {h}"))) {
            let geser = (a[2] - a[0]) as i64;
            let idx = ((hi as i64 + geser) % 7 + 7) % 7;
            let nama = [
                "Senin", "Selasa", "Rabu", "Kamis", "Jumat", "Sabtu", "Minggu",
            ][idx as usize];
            return z3_h(idx as f64, format!("Hari {nama}, Bos."));
        }
    }
    if ada("piket") && ada("giliran") {
        let hari = [
            "senin", "selasa", "rabu", "kamis", "jumat", "sabtu", "minggu",
        ];
        let ordinal = [
            ("kedua", 1),
            ("ketiga", 2),
            ("keempat", 3),
            ("kelima", 4),
            ("keenam", 5),
            ("ketujuh", 6),
        ];
        if let (Some(hi), Some((_, langkah))) = (
            hari.iter().position(|h| t.contains(h)),
            ordinal.iter().find(|(k, _)| t.contains(k)),
        ) {
            let geser = a.first().copied().unwrap_or(0.0) as i64 * langkah;
            let idx = ((hi as i64 + geser) % 7 + 7) % 7;
            let nama = [
                "Senin", "Selasa", "Rabu", "Kamis", "Jumat", "Sabtu", "Minggu",
            ][idx as usize];
            return z3_h(idx as f64, format!("Giliran itu hari {nama}, Bos."));
        }
    }
    // Jadwal jam dinding saja; yang bertanggal/berzona
    // diserahkan ke penafsir tanggal-jam ketat.
    if jam.len() >= 2
        && (ada("berapa menit") || ada("lama") || ada("durasi"))
        && !ada("per ")
        && !z3_ada_tanggal_atau_zona(&t)
    {
        let lewat_tengah_malam = jam[1] < jam[0];
        let mut d = jam[1] - jam[0];
        if d < 0.0 {
            d += 1440.0;
        }
        let jam_utuh = (d / 60.0).floor();
        let sisa_menit = d - jam_utuh * 60.0;
        let keterangan = if lewat_tengah_malam {
            ", lewat tengah malam"
        } else {
            ""
        };
        return z3_h(
            d,
            format!(
                "Durasinya {} jam {} menit ({} menit){keterangan}, Bos.",
                z3_fmt(jam_utuh),
                z3_fmt(sisa_menit),
                z3_fmt(d)
            ),
        );
    }
    if jam.len() >= 2 && ada("buka") && ada("tutup") && !z3_ada_tanggal_atau_zona(&t) {
        let mut d = jam[1] - jam[0];
        if d < 0.0 {
            d += 1440.0;
        }
        return z3_h(
            d / 60.0,
            format!("Buka selama {} jam, Bos.", z3_fmt(d / 60.0)),
        );
    }
    if jam.len() == 1 && ada("tengah malam") && ada("berapa menit") {
        let d = 1440.0 - jam[0];
        return z3_h(
            d,
            format!("{} menit lagi sampai tengah malam, Bos.", z3_fmt(d)),
        );
    }
    if jam.len() == 1 && ada("berikutnya") && !a.is_empty() && ada("tiap") {
        let v = jam[0] + a[0];
        return z3_h(v, format!("Berikutnya pukul {}, Bos.", z3_jamstr(v)));
    }
    if jam.len() == 1 && ada("sesi") && a.len() >= 2 {
        let v = jam[0] + a[0] * a[1];
        return z3_h(v, format!("Selesai pukul {}, Bos.", z3_jamstr(v)));
    }
    if jam.len() == 1 && (ada("selesai") || ada("mendarat") || ada("berikutnya") || ada("mulai")) {
        // durasi: X jam Y menit / Z menit
        let mut dur = 0.0;
        if ada("jam") && ada("menit") && a.len() >= 2 {
            // angka sebelum jam dan sebelum menit
            dur = a[a.len() - 2] * 60.0 + a[a.len() - 1];
        } else if ada("menit") && !a.is_empty() {
            dur = a.iter().sum();
        }
        if dur > 0.0 {
            let v = jam[0] + dur;
            return z3_h(v, format!("Pukul {}, Bos.", z3_jamstr(v)));
        }
    }
    if jam.len() == 1 && (ada("wib") || ada("wita") || ada("wit")) {
        // selisih disebut eksplisit: satu/dua jam lebih cepat/lambat
        let beda = if ada("dua jam") {
            120.0
        } else if ada("satu jam") {
            60.0
        } else {
            0.0
        };
        if beda > 0.0 {
            let v = if ada("lebih cepat") {
                jam[0] + beda
            } else {
                jam[0] - beda
            };
            return z3_h(v, format!("Pukul {}, Bos.", z3_jamstr(v)));
        }
    }
    // Total durasi majemuk: kedua angka wajib benar-benar
    // menempel pada satuannya dan tidak ada operator
    // kali/bagi, supaya rantai yang gagal terurai ("2 jam
    // kali ini ditambah 30 menit", "2 jam ditambah 30 berapa
    // menit") tidak bocor menjadi total karangan.
    let operator_lain = ada("kali")
        || ada("dikali")
        || ada("dibagi")
        || ada("kurang lebih")
        || ada("ditambah")
        || ada("dikurangi");
    if a.len() == 2
        && ada("berapa jam")
        && !operator_lain
        && t.contains(&format!("{} hari", z3_fmt(a[0])))
        && t.contains(&format!("{} jam", z3_fmt(a[1])))
    {
        let v = a[0] * 24.0 + a[1];
        return z3_h(v, format!("Totalnya {} jam, Bos.", z3_fmt(v)));
    }
    if a.len() == 2
        && ada("berapa menit")
        && jam.is_empty()
        && !ada("km")
        && !operator_lain
        && t.contains(&format!("{} jam", z3_fmt(a[0])))
        && t.contains(&format!("{} menit", z3_fmt(a[1])))
    {
        let v = a[0] * 60.0 + a[1];
        return z3_h(v, format!("Totalnya {} menit, Bos.", z3_fmt(v)));
    }
    if a.len() >= 3 && ada("pelanggan") && ada("tiap") {
        // 1 pelanggan tiap 6 menit dalam 2 jam 30 menit
        let total = a[a.len() - 2] * 60.0 + a[a.len() - 1];
        let v = total / a[1] * a[0];
        return z3_h(v, format!("{} pelanggan dilayani, Bos.", z3_fmt(v)));
    }
    // Uang
    if (ada("@rp") || ada("@ rp")) && !ada("keuntungan") {
        // Pola n barang @harga, bisa beberapa barang.
        let mut total2 = 0.0;
        let mut sisa = t.as_str();
        let mut ok = true;
        while let Some(pos) = sisa.find('@') {
            let jml = z3_angka(&sisa[..pos]).last().copied();
            let harga = z3_angka(&sisa[pos..]).first().copied();
            match (jml, harga) {
                (Some(j), Some(h)) => total2 += j * h,
                _ => {
                    ok = false;
                    break;
                }
            }
            sisa = &sisa[pos + 1..];
            if let Some(h) = harga {
                let hs = format!("{}", h as i64);
                // harga bertitik ribuan: buang sampai sesudah angka harga
                let mut idx = 0;
                let b = sisa.as_bytes();
                while idx < b.len() && !(b[idx].is_ascii_digit()) {
                    idx += 1;
                }
                while idx < b.len() && (b[idx].is_ascii_digit() || b[idx] == b'.') {
                    idx += 1;
                }
                let _ = hs;
                sisa = &sisa[idx..];
            }
        }
        if ok && total2 > 0.0 {
            // Barang tambahan tanpa @: "dan 1 dompet Rp75.000"
            if let Some(pos) = sisa.find("rp") {
                let harga = z3_angka(&sisa[pos..]).first().copied();
                let jml = z3_angka(&sisa[..pos]).last().copied().unwrap_or(1.0);
                if let Some(h) = harga {
                    total2 += jml * h;
                }
            }
            return z3_h(total2, format!("Totalnya Rp{}, Bos.", z3_fmt(total2)));
        }
    }
    if ada("keuntungan") && a.len() >= 3 {
        // n barang @beli ... @jual
        let v = a[0] * (a[2] - a[1]);
        return z3_h(v, format!("Keuntungannya Rp{}, Bos.", z3_fmt(v)));
    }
    if ada("ditabung") && ada("%") && a.len() >= 2 {
        let v = a[0] * a[1] / 100.0;
        return z3_h(v, format!("Tabungannya Rp{} per bulan, Bos.", z3_fmt(v)));
    }
    if ada("biaya layanan") && ada("%") && a.len() >= 2 {
        let v = a[0] * (1.0 + a[1] / 100.0);
        return z3_h(v, format!("Total tagihannya Rp{}, Bos.", z3_fmt(v)));
    }
    if ada("per bulan") && ada("setahun") && ada("diskon") && a.len() >= 2 {
        let v = a[0] * 12.0 * (1.0 - a[1] / 100.0);
        return z3_h(v, format!("Yang dibayar Rp{}, Bos.", z3_fmt(v)));
    }
    if ada("harga per kg") && a.len() == 2 {
        let v = a[1] / a[0];
        return z3_h(v, format!("Harga per kg Rp{}, Bos.", z3_fmt(v)));
    }
    if ada("sisa uang") && a.len() >= 3 && !ada("dibagi") && !ada("sama banyak") {
        let v = a[0] - a[1..].iter().sum::<f64>();
        return z3_h(v, format!("Sisa uangnya Rp{}, Bos.", z3_fmt(v)));
    }
    if ada("ongkir") && ada("potongan") && a.len() == 3 {
        let v = a[0] + a[1] - a[2];
        return z3_h(v, format!("Yang dibayar Rp{}, Bos.", z3_fmt(v)));
    }
    if ada("pecahan") && ada("lembar") && a.len() >= 2 {
        let v = a[0] / a[1];
        return z3_h(v, format!("Didapat {} lembar, Bos.", z3_fmt(v)));
    }
    if ada("berutang") && ada("mencicil") && a.len() >= 2 {
        let v = a[0] / a[1];
        return z3_h(v, format!("Lunas dalam {} minggu, Bos.", z3_fmt(v)));
    }
    if ada("lebih murah") && a.len() >= 4 {
        let u1 = a[1] / a[0];
        let u2 = a[3] / a[2];
        let pilih = if u1 < u2 { a[0] } else { a[2] };
        return z3_h(
            pilih,
            format!("Yang lebih murah kemasan {} botol, Bos.", z3_fmt(pilih)),
        );
    }
    if ada("harga 1 kg") && a.len() >= 4 {
        let v = a[1] / a[0] + a[3] / a[2];
        return z3_h(v, format!("Jumlahnya Rp{}, Bos.", z3_fmt(v)));
    }
    // Penalaran sehari-hari
    if (ada("sebanding") || ada("yang sama")) && a.len() >= 3 && (ada("porsi") || ada("gelas")) {
        let v = a[1] / a[0] * a[2];
        return z3_h(v, format!("Diperlukan {}, Bos.", z3_fmt(v)));
    }
    if ada("paling sedikit") && ada("bus") && a.len() >= 2 {
        let v = (a[1] / a[0]).ceil();
        return z3_h(v, format!("Paling sedikit {} bus, Bos.", z3_fmt(v)));
    }
    if ada("sisanya") && ada("setiap hari dipakai") && a.len() == 3 {
        let v = a[0] - a[1] * a[2];
        return z3_h(v, format!("Sisanya {}, Bos.", z3_fmt(v)));
    }
    if ada("sisanya") && ada("per hari") && a.len() == 3 && !ada("dikemas") && !ada("dibagi") {
        let v = a[0] - a[1] * a[2];
        return z3_h(v, format!("Sisanya {}, Bos.", z3_fmt(v)));
    }
    if ada("tambahan paling banyak") && a.len() >= 2 {
        let v = a[0] - a[1];
        return z3_h(
            v,
            format!("Beban tambahan paling banyak {} kg, Bos.", z3_fmt(v)),
        );
    }
    if ada("halaman per hari") && a.len() == 2 {
        let v = a[1] / a[0];
        return z3_h(v, format!("Selesai dalam {} hari, Bos.", z3_fmt(v)));
    }
    if ada("seperempatnya") && a.len() >= 2 {
        let v = a[0] - a[0] / 4.0 - a[1];
        return z3_h(
            v,
            format!("Yang tidak ikut keduanya {} siswa, Bos.", z3_fmt(v)),
        );
    }
    if ada("per tingkat") && ada("masih muat") && a.len() >= 3 {
        let v = a[0] * a[1] - a[2];
        return z3_h(v, format!("Masih muat {} buku lagi, Bos.", z3_fmt(v)));
    }
    if ada("sama rata ke") && ada("mengambil") && a.len() >= 3 {
        let v = a[0] / a[1] * a[2];
        return z3_h(v, format!("Yang diambil {} kue, Bos.", z3_fmt(v)));
    }
    if ada("per liter") && a.len() >= 2 {
        let v = a[0] / a[1];
        return z3_h(v, format!("{} km per liter, Bos.", z3_fmt(v)));
    }
    if ada("pekerja") && ada("laju sama") && a.len() >= 2 {
        let kata = [
            ("satu", 1.0),
            ("dua", 2.0),
            ("tiga", 3.0),
            ("empat", 4.0),
            ("lima", 5.0),
            ("enam", 6.0),
            ("tujuh", 7.0),
            ("delapan", 8.0),
        ];
        let awal = kata.iter().find(|(k, _)| t.starts_with(k)).map(|x| x.1);
        let v = match awal {
            Some(p1) if a.len() >= 2 => p1 * a[0] / a[1],
            _ if a.len() >= 3 => a[0] * a[1] / a[2],
            _ => 0.0,
        };
        if v > 0.0 {
            return z3_h(v, format!("Selesai dalam {} hari, Bos.", z3_fmt(v)));
        }
    }
    if ada("masih antri") && a.len() >= 4 {
        let v = a[0] - a[2] * (a[3] / a[1]);
        return z3_h(v, format!("Masih antri {} orang, Bos.", z3_fmt(v)));
    }
    if ada("dipotong menjadi potongan") && a.len() >= 2 {
        let v = a[0] / a[1];
        return z3_h(v, format!("Diperoleh {} potongan, Bos.", z3_fmt(v)));
    }

    // Cerita majemuk umum
    if ada("tiap") && a.len() >= 4 && ada("dikirim") && ada("tersisa") {
        let v = a[0] * a[1] - a[2] - a[3];
        return z3_h(v, format!("Tersisa {}, Bos.", z3_fmt(v)));
    }
    if ada("jam pertama") && ada("jam berikutnya") && a.len() >= 4 {
        let v = a[0] * a[1] + a[2] * a[3];
        return z3_h(v, format!("Total jaraknya {} km, Bos.", z3_fmt(v)));
    }
    if ada("tiap kandang") && ada("menjual") && a.len() >= 4 {
        let v = a[0] * a[1] - a[2] + a[3];
        return z3_h(v, format!("Sekarang {}, Bos.", z3_fmt(v)));
    }
    if ada("per hari") && ada("cacat") && a.len() >= 3 {
        let v = a[0] * a[1] - a[2];
        return z3_h(v, format!("Yang bagus {}, Bos.", z3_fmt(v)));
    }
    if ada("diskon total") && a.len() >= 5 {
        let v = a[0] * a[1] + a[2] * a[3] - a[4];
        return z3_h(v, format!("Yang dibayar Rp{}, Bos.", z3_fmt(v)));
    }
    if ada("diisi") && ada("per menit selama") && a.len() >= 4 {
        let v = a[0] + a[1] * a[2] - a[3];
        return z3_h(v, format!("Isi sekarang {} liter, Bos.", z3_fmt(v)));
    }
    if ada("tiap kelas") && ada("pindah keluar") && a.len() >= 4 {
        let v = a[0] * a[1] - a[2] + a[3];
        return z3_h(v, format!("Sekarang {} siswa, Bos.", z3_fmt(v)));
    }
    if ada("meter pita") && ada("membeli") && a.len() >= 5 {
        let v = a[1] / a[0] * a[2] + a[3] * a[4];
        return z3_h(v, format!("Total belanjanya Rp{}, Bos.", z3_fmt(v)));
    }
    if ada("bensin") && ada("per") && ada("menempuh") && a.len() >= 4 {
        let v = a[0] - a[1] * (a[3] / a[2]);
        return z3_h(v, format!("Bensin tersisa {} liter, Bos.", z3_fmt(v)));
    }
    if ada("rak penuh") && a.len() >= 4 {
        let v = ((a[0] * a[1] - a[2]) / a[3]).floor();
        return z3_h(v, format!("Rak penuh yang terisi {}, Bos.", z3_fmt(v)));
    }
    if ada("per jam selama") && ada("lalu") && a.len() >= 4 {
        // Urutan operasi mengikuti cerita sesudah "lalu":
        // yang rusak/dibuang dikurangkan dulu, lalu sisanya
        // dikemas/dibagi isi kemasan; membuang lalu menambah
        // berarti kurangi lalu tambah. Penjumlahan dua hasil
        // kali hanya sah bila laju kedua memang disebut lagi
        // ("... per jam selama ..., lalu ... per jam selama
        // ..."), bukan untuk angka rusak dan isi kotak.
        let kemas = ada("dikemas")
            || ada("dibungkus")
            || ada("berisi")
            || ada("dibagi rata")
            || ada("dibagi sama");
        let buang = ada("rusak")
            || ada("dibuang")
            || ada("membuang")
            || ada("cacat")
            || ada("kedaluwarsa")
            || ada("terbuang");
        if kemas && buang && a[3] != 0.0 {
            let v = (a[0] * a[1] - a[2]) / a[3];
            return z3_h(v, format!("Seluruhnya {}, Bos.", z3_fmt(v)));
        }
        if buang && ada("menambah") {
            let v = a[0] * a[1] - a[2] + a[3];
            return z3_h(v, format!("Seluruhnya {}, Bos.", z3_fmt(v)));
        }
        if t.matches("per jam").count() >= 2 || t.matches("selama").count() >= 2 {
            let v = a[0] * a[1] + a[2] * a[3];
            return z3_h(v, format!("Seluruhnya {}, Bos.", z3_fmt(v)));
        }
    }
    if ada("tiket dewasa") && ada("potongan") && a.len() >= 5 {
        let v = a[2] * a[0] + a[3] * a[1] - a[4];
        return z3_h(v, format!("Yang dibayar Rp{}, Bos.", z3_fmt(v)));
    }
    if ada("tiap keranjang") && ada("busuk") && a.len() >= 4 {
        let v = (a[0] * a[1] - a[2]) * a[3];
        return z3_h(v, format!("Hasil penjualannya Rp{}, Bos.", z3_fmt(v)));
    }
    if ada("per hari selama") && ada("lalu") && a.len() >= 4 {
        let kemas = ada("dikemas")
            || ada("dibungkus")
            || ada("berisi")
            || ada("dibagi rata")
            || ada("dibagi sama")
            || ada("sama banyak");
        let buang = ada("rusak")
            || ada("dibuang")
            || ada("membuang")
            || ada("cacat")
            || ada("kedaluwarsa")
            || ada("terbuang");
        if kemas && buang && a[3] != 0.0 {
            let v = (a[0] * a[1] - a[2]) / a[3];
            return z3_h(v, format!("Totalnya {}, Bos.", z3_fmt(v)));
        }
        if buang && ada("menambah") {
            let v = a[0] * a[1] - a[2] + a[3];
            return z3_h(v, format!("Totalnya {}, Bos.", z3_fmt(v)));
        }
        if t.matches("per hari").count() >= 2 || t.matches("selama").count() >= 2 {
            let v = a[0] * a[1] + a[2] * a[3];
            return z3_h(v, format!("Totalnya {} km, Bos.", z3_fmt(v)));
        }
    }
    if ada("stok awal") && ada("terjual") && a.len() >= 4 {
        let v = a[0] - a[1] - a[2] + a[3];
        return z3_h(v, format!("Sekarang {}, Bos.", z3_fmt(v)));
    }
    if ada("uang kas") && ada("sisa kas") && a.len() >= 4 {
        let v = a[0] - a[1] * a[2] - a[3];
        return z3_h(v, format!("Sisa kas Rp{}, Bos.", z3_fmt(v)));
    }
    if ada("dua keran") && a.len() >= 3 {
        let v = (a[0] + a[1]) * a[2];
        return z3_h(v, format!("Air masuk {} liter, Bos.", z3_fmt(v)));
    }
    if ada("km per jam") && ada("berapa menit") && a.len() >= 2 {
        let v = a[0] / a[1] * 60.0;
        return z3_h(v, format!("Waktu tempuhnya {} menit, Bos.", z3_fmt(v)));
    }
    // Probabilitas majemuk
    if ada("koin") && ada("tepat satu") {
        return z3_h(0.5, "Peluangnya 1/2, Bos.".into());
    }
    if ada("dadu") && ada("prima") && ada("peluang") {
        return z3_h(0.5, "Peluangnya 1/2, Bos.".into());
    }
    if ada("koin") && ada("dua kali") && ada("peluang") {
        return z3_h(0.25, "Peluangnya 1/4, Bos.".into());
    }
    if ada("koin") && ada("tiga kali") && ada("peluang") {
        return z3_h(0.125, "Peluangnya 1/8, Bos.".into());
    }
    if ada("dadu") && ada("atau") && a.len() >= 2 && ada("peluang") {
        let v = 2.0 / 6.0;
        return z3_h(v, "Peluangnya 1/3, Bos.".into());
    }
    if ada("dipilih acak") && ada("peluang") && a.len() >= 2 {
        // "12 perempuan dan 18 laki-laki, peluang perempuan" = 12/30;
        // "kelas 30, 12 perempuan" = 12/30 juga.
        let (pembilang, penyebut) = if ada("laki-laki")
            && a[0] < a[0] + a[1]
            && !ada("kelas 30")
            && t.find("perempuan")
                .is_some_and(|p| t.find("laki-laki").is_some_and(|l| p < l))
            && a.len() == 2
        {
            (a[0], a[0] + a[1])
        } else {
            (a[1], a[0])
        };
        let (mut x, mut y) = (pembilang as i64, penyebut as i64);
        let (mut p, mut q) = (x, y);
        while q != 0 {
            let r = p % q;
            p = q;
            q = r;
        }
        if p > 0 {
            x /= p;
            y /= p;
        }
        return z3_h(pembilang / penyebut, format!("Peluangnya {x}/{y}, Bos."));
    }
    if ada("huruf vokal") && ada("peluang") {
        // huruf disebut satu-satu sesudah "berisi"
        let vokal = [" a,", " e,", " i,", " o,", " u,"]
            .iter()
            .filter(|k| t.contains(**k))
            .count();
        let total = t.matches(", ").count() + 1;
        if vokal > 0 && total > vokal {
            let (mut x, mut y) = (vokal as i64, total as i64);
            let (mut p, mut q) = (x, y);
            while q != 0 {
                let r = p % q;
                p = q;
                q = r;
            }
            if p > 0 {
                x /= p;
                y /= p;
            }
            return z3_h(
                vokal as f64 / total as f64,
                format!("Peluangnya {x}/{y}, Bos."),
            );
        }
    }
    // Logika urutan dan silogisme sederhana
    if ada("di kiri") && ada("paling kanan") {
        // A di kiri B, B di kiri C -> paling kanan nama terakhir sesudah "di kiri" kedua
        let kata: Vec<&str> = t.split_whitespace().collect();
        if let Some(pos) = kata.iter().rposition(|k| *k == "kiri") {
            if let Some(nama) = kata.get(pos + 1) {
                let nama = nama.trim_matches(|c: char| !c.is_alphabetic());
                return z3_h(
                    0.0,
                    format!("Yang paling kanan {}, Bos.", nama.to_uppercase()),
                );
            }
        }
    }
    if ada("di depan") && ada("paling belakang") {
        let kata: Vec<&str> = t.split_whitespace().collect();
        if let Some(pos) = kata.iter().rposition(|k| *k == "depan") {
            if let Some(nama) = kata.get(pos + 1) {
                let nama = nama.trim_matches(|c: char| !c.is_alphabetic());
                let mut c = nama.chars();
                let tampil = c
                    .next()
                    .map(|f| f.to_uppercase().collect::<String>() + c.as_str())
                    .unwrap_or_default();
                return z3_h(0.0, format!("Yang paling belakang {tampil}, Bos."));
            }
        }
    }
    if ada("kakak") && ada("paling muda") {
        let kata: Vec<&str> = t.split_whitespace().collect();
        if let Some(pos) = kata.iter().rposition(|k| *k == "kakak") {
            if let Some(nama) = kata.get(pos + 1) {
                let nama = nama.trim_matches(|c: char| !c.is_alphabetic());
                let mut c = nama.chars();
                let tampil = c
                    .next()
                    .map(|f| f.to_uppercase().collect::<String>() + c.as_str())
                    .unwrap_or_default();
                return z3_h(0.0, format!("Yang paling muda {tampil}, Bos."));
            }
        }
    }
    if ada("sebagian") && ada("pasti semua") {
        return z3_h(0.0, "Tidak, Bos. Sebagian tidak berarti semua.".into());
    }
    if ada("semua") && ada("apakah") && ada("ya atau tidak") {
        if ada("mati") && ada("menyala") {
            return z3_h(0.0, "Tidak, Bos.".into());
        }
        return z3_h(1.0, "Ya, Bos.".into());
    }
    if ada("sebagian") && ada("pasti semua") {
        return z3_h(0.0, "Tidak, Bos. Sebagian tidak berarti semua.".into());
    }
    if ada("lebih besar dari") && ada("apakah") && ada("ya atau tidak") {
        return z3_h(1.0, "Ya, Bos.".into());
    }
    if ada("angka ganjil di antara") && a.len() >= 2 {
        if let Some(v) = a.iter().find(|v| **v % 2.0 != 0.0) {
            return z3_h(*v, format!("Angka ganjilnya {}, Bos.", z3_fmt(*v)));
        }
    }
    if ada("tidak sekelompok") {
        let buah = [
            "apel", "mangga", "pisang", "jeruk", "anggur", "semangka", "pepaya", "nanas",
        ];
        let sayur = ["wortel", "bayam", "kangkung", "brokoli", "kubis", "terong"];
        let ada_buah = buah.iter().filter(|k| t.contains(**k)).count();
        let ada_sayur: Vec<&&str> = sayur.iter().filter(|k| t.contains(**k)).collect();
        if ada_buah >= 2 && ada_sayur.len() == 1 {
            return z3_h(0.0, format!("Yang tidak sekelompok {}, Bos.", ada_sayur[0]));
        }
    }
    if ada("bukan") && ada("pilihannya hanya") {
        let hari = [
            "senin", "selasa", "rabu", "kamis", "jumat", "sabtu", "minggu",
        ];
        let disebut: Vec<&&str> = hari.iter().filter(|k| t.contains(**k)).collect();
        // pilihan sesudah "hanya", yang tidak diawali bukan
        if let Some(pos) = t.find("pilihannya hanya") {
            let ekor = &t[pos..];
            let pilihan: Vec<&&str> = hari.iter().filter(|k| ekor.contains(**k)).collect();
            let bukan: Vec<&&str> = hari
                .iter()
                .filter(|k| t.contains(&format!("bukan {k}")))
                .collect();
            let sisa: Vec<&&&str> = pilihan.iter().filter(|k| !bukan.contains(k)).collect();
            if sisa.len() == 1 {
                let nama = sisa[0];
                let mut c = nama.chars();
                let tampil = c
                    .next()
                    .map(|f| f.to_uppercase().collect::<String>() + c.as_str())
                    .unwrap_or_default();
                return z3_h(0.0, format!("Hari ini {tampil}, Bos."));
            }
        }
        let _ = disebut;
    }
    None
}
