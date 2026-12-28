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
    ("are", 100.0, "luas"),
];

fn cari_satuan(kata: &str) -> Option<(&'static str, f64, &'static str)> {
    SATUAN
        .iter()
        .find(|(nama, _, _)| *nama == kata)
        .map(|(n, f, g)| (*n, *f, *g))
}

/// Konversi satuan: "2 jam berapa menit", "5 km ke meter",
/// "100 celsius ke fahrenheit".
pub fn konversi(teks: &str) -> Option<HasilHitung> {
    let lower = teks.to_ascii_lowercase();
    // Suhu khusus (bukan faktor linear murni).
    if lower.contains("celsius") || lower.contains("celcius") || lower.contains("fahrenheit") {
        let nilai = crate::bahasa::cari_angka(teks)?;
        if lower.contains("fahrenheit") && (lower.contains("celsius") || lower.contains("celcius"))
        {
            // Arah ditentukan urutan penyebutan.
            let pos_c = lower.find("celsius").or_else(|| lower.find("celcius"))?;
            let pos_f = lower.find("fahrenheit")?;
            if pos_c < pos_f {
                let f = nilai * 9.0 / 5.0 + 32.0;
                return Some(HasilHitung {
                    nilai: f,
                    jawaban: format!(
                        "{} derajat Celsius = {} derajat Fahrenheit, Bos.",
                        format_angka(nilai),
                        format_angka(f)
                    ),
                });
            }
            let c = (nilai - 32.0) * 5.0 / 9.0;
            return Some(HasilHitung {
                nilai: c,
                jawaban: format!(
                    "{} derajat Fahrenheit = {} derajat Celsius, Bos.",
                    format_angka(nilai),
                    format_angka(c)
                ),
            });
        }
        return None;
    }
    let tokens = token(teks);
    // Pola: <angka> <satuan1> ... <satuan2>
    let mut found: Vec<(usize, &'static str, f64, &'static str)> = Vec::new();
    for (i, t) in tokens.iter().enumerate() {
        if let Some((nama, faktor, kelompok)) = cari_satuan(t) {
            found.push((i, nama, faktor, kelompok));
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
        || ada_pecahan
        || lower.contains("tambah")
        || lower.contains("kurang")
        || lower.contains("kali")
        || lower.contains("bagi")
        || lower.contains("pangkat")
        || tokens
            .iter()
            .any(|t| matches!(t.as_str(), "+" | "-" | "*" | "/" | "^" | "="))
        || konversi(teks).is_some()
}

/// Pola harga diskon: "harga sejuta diskon dua puluh persen
/// bayar berapa", "potongan 15 persen dari harga 200 ribu".
fn jawab_diskon(teks: &str) -> Option<HasilHitung> {
    let tokens = token(teks);
    if !tokens.iter().any(|t| t == "diskon" || t == "potongan") {
        return None;
    }
    let persen = crate::bahasa::cari_persen(teks)? as f64;
    // Harga = angka yang bukan nilai persen (angka tepat
    // sebelum kata persen/%/percent adalah persennya, apa pun
    // besarnya: harga 20 diskon 25 persen tetap terjawab).
    // Bila kata "harga" disebut, angka terdekat dengannya yang
    // jadi harga; tanpa itu, angka non-persen terbesar.
    let posisi_harga = tokens.iter().position(|t| t == "harga");
    let mut kandidat: Vec<(usize, f64)> = Vec::new();
    let mut i = 0usize;
    while i < tokens.len() {
        if let Some((v, used)) = urai_angka_kata(&tokens[i..]) {
            let sesudah = tokens.get(i + used).map(String::as_str);
            if !matches!(sesudah, Some("persen") | Some("%") | Some("percent")) {
                kandidat.push((i, v));
            }
            i += used.max(1);
        } else {
            i += 1;
        }
    }
    let harga = match posisi_harga {
        Some(ph) => kandidat
            .iter()
            .min_by_key(|(pos, _)| pos.abs_diff(ph))
            .map(|(_, v)| *v)?,
        None => kandidat
            .iter()
            .map(|(_, v)| *v)
            .fold(None::<f64>, |h, v| Some(h.map_or(v, |h| h.max(v))))?,
    };
    let bayar = harga * (100.0 - persen) / 100.0;
    Some(HasilHitung {
        nilai: bayar,
        jawaban: format!(
            "Harga {} diskon {} persen, bayarnya {} , Bos.",
            format_angka(harga),
            format_angka(persen),
            format_angka(bayar)
        )
        .replace(" ,", ","),
    })
}

/// Jawab pertanyaan hitung lokal. None bila bukan hitungan yang
/// bisa dipastikan (otak lokal lanjut ke pola/pengetahuan).
pub fn jawab_hitung(teks: &str) -> Option<HasilHitung> {
    if let Some(hasil) = jawab_diskon(teks) {
        return Some(hasil);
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
    let jawaban = if sisa.iter().any(|t| t == "akar" || t == "kuadrat") {
        format!("{} = {}, Bos.", sisa.join(" "), format_angka(nilai))
    } else {
        format!("Hasilnya {}, Bos.", format_angka(nilai))
    };
    Some(HasilHitung { nilai, jawaban })
}
