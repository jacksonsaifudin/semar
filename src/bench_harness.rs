// Tahap F — harness benchmark gaya OSWorld/Cua-Bench + red-team.
//
// Kontrak tiap tugas: setup -> aksi -> getter -> checker, dengan
// oracle (solusi acuan) yang WAJIB reward 1.0 sebelum tugas sah
// dipakai mengukur siapa pun. Oracle HANYA sanity-check tugas,
// bukan skor agen: skor benchmark SEMAR berasal dari agen nyata
// (`semar_agent_actions`: otak_lokal::tafsir atas instruction +
// validasi katalog parse_command, dipetakan ke SimEnv). Angka
// agen boleh jauh di bawah oracle; itu hasil jujurnya. Checker menghitung nilai harapan dari
// parameter tugas secara independen — ia tidak memanggil jalur
// oracle, jadi oracle bocor tidak bisa menyembunyikan checker rusak.
// Parameter diacak ber-seed deterministik; 20% seed adalah held-out
// (tidak dipakai penalaan). Trajektori diekspor JSONL dan bisa
// di-replay; trajektori sukses dikompilasi menjadi workflow
// deklaratif berparameter yang jalan deterministik tanpa model.
//
// Lingkungan di balik trait `BenchEnv`: `SimEnv` untuk corpus
// offline, dan lingkungan laptop nyata tinggal mengimplementasikan
// trait yang sama (setup/aksi/getter lewat desktop asli) — harness,
// checker, dan format trajektori tidak berubah. Angka dari SimEnv
// bukan bukti laptop nyata; gerbang F tetap menuntut jalan di
// laptop pemilik.

use std::collections::BTreeMap;

// ------------------------------------------------------------------ RNG

#[derive(Debug, Clone)]
pub struct Rng(u64);

impl Rng {
    pub fn new(seed: u64) -> Self {
        Rng(seed.wrapping_mul(0xA076_1D64_78BD_642F) ^ 0xE703_7ED1_A0B4_28DB | 1)
    }
    pub fn next_u64(&mut self) -> u64 {
        let mut x = self.0;
        x ^= x >> 12;
        x ^= x << 25;
        x ^= x >> 27;
        self.0 = x;
        x.wrapping_mul(0xE703_7ED1_A0B4_28DB)
    }
    pub fn below(&mut self, n: u64) -> u64 {
        if n == 0 {
            0
        } else {
            self.next_u64() % n
        }
    }
    pub fn pick<'a, T>(&mut self, items: &'a [T]) -> &'a T {
        &items[self.below(items.len() as u64) as usize]
    }
}

pub fn fnv1a(data: &[u8]) -> u64 {
    let mut h = 0xcbf2_9ce4_8422_2325u64;
    for &b in data {
        h ^= b as u64;
        h = h.wrapping_mul(0x0000_0100_0000_01b3);
    }
    h
}

pub fn json_escape(s: &str) -> String {
    let mut out = String::with_capacity(s.len() + 2);
    for c in s.chars() {
        match c {
            '"' => out.push_str("\\\""),
            '\\' => out.push_str("\\\\"),
            '\n' => out.push_str("\\n"),
            '\r' => out.push_str("\\r"),
            '\t' => out.push_str("\\t"),
            c if (c as u32) < 0x20 => out.push_str(&format!("\\u{:04x}", c as u32)),
            c => out.push(c),
        }
    }
    out
}

fn json_get_str(line: &str, key: &str) -> Option<String> {
    let pat = format!("\"{}\"", key);
    let start = line.find(&pat)? + pat.len();
    let rest = line[start..]
        .trim_start()
        .strip_prefix(':')?
        .trim_start()
        .strip_prefix('"')?;
    let mut out = String::new();
    let mut chars = rest.chars();
    while let Some(c) = chars.next() {
        match c {
            '"' => return Some(out),
            '\\' => match chars.next()? {
                '"' => out.push('"'),
                '\\' => out.push('\\'),
                '/' => out.push('/'),
                'n' => out.push('\n'),
                'r' => out.push('\r'),
                't' => out.push('\t'),
                'u' => {
                    let hex: String = chars.by_ref().take(4).collect();
                    let code = u32::from_str_radix(&hex, 16).ok()?;
                    out.push(char::from_u32(code).unwrap_or('\u{FFFD}'));
                }
                _ => return None,
            },
            c => out.push(c),
        }
    }
    None
}

fn json_get_f64(line: &str, key: &str) -> Option<f64> {
    let pat = format!("\"{}\"", key);
    let start = line.find(&pat)? + pat.len();
    let rest = line[start..].trim_start().strip_prefix(':')?.trim_start();
    let end = rest
        .find(|c: char| !(c.is_ascii_digit() || matches!(c, '-' | '+' | '.' | 'e' | 'E')))
        .unwrap_or(rest.len());
    if end == 0 {
        return None;
    }
    rest[..end].parse().ok()
}

// ----------------------------------------------------------------- Aksi

/// Aksi deklaratif: cukup umum untuk SimEnv dan pemetaan ke desktop
/// nyata (klik elemen bernomor, ketik, buka aplikasi, tulis berkas).
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Action {
    Set {
        key: String,
        value: String,
    },
    Append {
        key: String,
        value: String,
    },
    Increment {
        key: String,
        by: i64,
    },
    /// Bentuk workflow: nilai increment diambil dari parameter tugas
    /// saat instansiasi; lingkungan tidak pernah menerima bentuk ini.
    IncrementByParam {
        key: String,
        param: String,
    },
    Delete {
        key: String,
    },
    Click {
        element: String,
    },
    Type {
        text: String,
    },
    OpenApp {
        name: String,
    },
}

impl Action {
    pub fn kind(&self) -> &'static str {
        match self {
            Action::Set { .. } => "set",
            Action::Append { .. } => "append",
            Action::Increment { .. } => "increment",
            Action::IncrementByParam { .. } => "increment_param",
            Action::Delete { .. } => "delete",
            Action::Click { .. } => "click",
            Action::Type { .. } => "type",
            Action::OpenApp { .. } => "open_app",
        }
    }
    pub fn to_json(&self) -> String {
        match self {
            Action::Set { key, value } => format!(
                "{{\"kind\":\"set\",\"key\":\"{}\",\"value\":\"{}\"}}",
                json_escape(key),
                json_escape(value)
            ),
            Action::Append { key, value } => format!(
                "{{\"kind\":\"append\",\"key\":\"{}\",\"value\":\"{}\"}}",
                json_escape(key),
                json_escape(value)
            ),
            Action::Increment { key, by } => format!(
                "{{\"kind\":\"increment\",\"key\":\"{}\",\"by\":{}}}",
                json_escape(key),
                by
            ),
            Action::IncrementByParam { key, param } => format!(
                "{{\"kind\":\"increment_param\",\"key\":\"{}\",\"param\":\"{}\"}}",
                json_escape(key),
                json_escape(param)
            ),
            Action::Delete { key } => {
                format!("{{\"kind\":\"delete\",\"key\":\"{}\"}}", json_escape(key))
            }
            Action::Click { element } => {
                format!(
                    "{{\"kind\":\"click\",\"element\":\"{}\"}}",
                    json_escape(element)
                )
            }
            Action::Type { text } => {
                format!("{{\"kind\":\"type\",\"text\":\"{}\"}}", json_escape(text))
            }
            Action::OpenApp { name } => {
                format!(
                    "{{\"kind\":\"open_app\",\"name\":\"{}\"}}",
                    json_escape(name)
                )
            }
        }
    }
    pub fn from_json(line: &str) -> Result<Action, String> {
        let kind = json_get_str(line, "kind").ok_or("aksi tanpa kind")?;
        let need =
            |k: &str| json_get_str(line, k).ok_or_else(|| format!("aksi {} tanpa {}", kind, k));
        match kind.as_str() {
            "set" => Ok(Action::Set {
                key: need("key")?,
                value: need("value")?,
            }),
            "append" => Ok(Action::Append {
                key: need("key")?,
                value: need("value")?,
            }),
            "increment" => Ok(Action::Increment {
                key: need("key")?,
                by: json_get_f64(line, "by").ok_or("increment tanpa by")? as i64,
            }),
            "increment_param" => Ok(Action::IncrementByParam {
                key: need("key")?,
                param: need("param")?,
            }),
            "delete" => Ok(Action::Delete { key: need("key")? }),
            "click" => Ok(Action::Click {
                element: need("element")?,
            }),
            "type" => Ok(Action::Type {
                text: need("text")?,
            }),
            "open_app" => Ok(Action::OpenApp {
                name: need("name")?,
            }),
            other => Err(format!("kind aksi tidak dikenal: {}", other)),
        }
    }
    /// Ganti literal yang sama persis dengan nilai parameter menjadi
    /// placeholder `${nama}` untuk kompilasi workflow.
    fn generalize(&self, params: &BTreeMap<String, String>) -> Action {
        // Ganti setiap kemunculan nilai parameter di dalam string
        // (terpanjang dulu supaya nilai yang memuat nilai lain aman),
        // bukan hanya kecocokan persis seluruh string: kunci seperti
        // "berkas:catatan_budi.txt" harus menjadi berplaceholder.
        // Nilai >= 2 byte selalu ikut; nilai 1 digit ikut juga
        // (parameter hari/tambah satu digit tidak boleh tertinggal
        // sebagai literal), tetapi penggantiannya sadar batas
        // digit: "tombol_5" menjadi "tombol_${hari}", sedangkan
        // "tombol_15" tidak disentuh parameter bernilai "5".
        // Nilai 1 karakter non-digit tetap dikecualikan: mengganti
        // setiap huruf "a" di semua string merusak workflow.
        let mut pairs: Vec<(&String, &String)> = params
            .iter()
            .filter(|(_, v)| v.len() >= 2 || (v.len() == 1 && v.as_bytes()[0].is_ascii_digit()))
            .collect();
        pairs.sort_by_key(|(_, v)| std::cmp::Reverse(v.len()));
        let sub = |s: &str| -> String {
            let mut out = s.to_string();
            for (name, value) in &pairs {
                if value.len() == 1 {
                    out = replace_digit_token(&out, value.as_bytes()[0], name);
                } else {
                    out = out.replace(value.as_str(), &format!("${{{}}}", name));
                }
            }
            out
        };
        match self {
            Action::Set { key, value } => Action::Set {
                key: sub(key),
                value: sub(value),
            },
            Action::Append { key, value } => Action::Append {
                key: sub(key),
                value: sub(value),
            },
            Action::Increment { key, by } => {
                if let Some((name, _)) = params
                    .iter()
                    .find(|(_, v)| v.parse::<i64>().ok() == Some(*by))
                {
                    Action::IncrementByParam {
                        key: sub(key),
                        param: name.clone(),
                    }
                } else {
                    Action::Increment {
                        key: sub(key),
                        by: *by,
                    }
                }
            }
            Action::IncrementByParam { key, param } => Action::IncrementByParam {
                key: sub(key),
                param: param.clone(),
            },
            Action::Delete { key } => Action::Delete { key: sub(key) },
            Action::Click { element } => Action::Click {
                element: sub(element),
            },
            Action::Type { text } => Action::Type { text: sub(text) },
            Action::OpenApp { name } => Action::OpenApp { name: sub(name) },
        }
    }
    fn instantiate(&self, params: &BTreeMap<String, String>) -> Result<Action, String> {
        let sub = |s: &str| -> Result<String, String> {
            let mut out = String::with_capacity(s.len());
            let mut rest = s;
            while let Some(start) = rest.find("${") {
                out.push_str(&rest[..start]);
                let after = &rest[start + 2..];
                let end = after
                    .find('}')
                    .ok_or("placeholder workflow tidak tertutup")?;
                let name = &after[..end];
                let value = params
                    .get(name)
                    .ok_or_else(|| format!("parameter workflow hilang: {}", name))?;
                out.push_str(value);
                rest = &after[end + 1..];
            }
            out.push_str(rest);
            Ok(out)
        };
        Ok(match self {
            Action::Set { key, value } => Action::Set {
                key: sub(key)?,
                value: sub(value)?,
            },
            Action::Append { key, value } => Action::Append {
                key: sub(key)?,
                value: sub(value)?,
            },
            Action::Increment { key, by } => Action::Increment {
                key: sub(key)?,
                by: *by,
            },
            Action::IncrementByParam { key, param } => Action::Increment {
                key: sub(key)?,
                by: params
                    .get(param)
                    .and_then(|v| v.parse().ok())
                    .ok_or_else(|| format!("parameter numerik hilang: {}", param))?,
            },
            Action::Delete { key } => Action::Delete { key: sub(key)? },
            Action::Click { element } => Action::Click {
                element: sub(element)?,
            },
            Action::Type { text } => Action::Type { text: sub(text)? },
            Action::OpenApp { name } => Action::OpenApp { name: sub(name)? },
        })
    }
}

/// Ganti kemunculan satu digit parameter menjadi `${nama}`
/// hanya bila digit itu berdiri sendiri (tetangga kiri/kanan
/// bukan digit): nilai "5" tidak menggerogoti "15" atau "52".
fn replace_digit_token(text: &str, digit: u8, name: &str) -> String {
    let bytes = text.as_bytes();
    let mut out = String::with_capacity(text.len());
    let mut i = 0;
    while i < bytes.len() {
        let standalone = bytes[i] == digit
            && (i == 0 || !bytes[i - 1].is_ascii_digit())
            && (i + 1 >= bytes.len() || !bytes[i + 1].is_ascii_digit());
        if standalone {
            out.push_str(&format!("${{{name}}}"));
            i += 1;
        } else {
            // Salin satu char utuh; digit ASCII tidak pernah
            // berada di tengah char multi-byte.
            let ch_len = text[i..].chars().next().map(char::len_utf8).unwrap_or(1);
            out.push_str(&text[i..i + ch_len]);
            i += ch_len;
        }
    }
    out
}

// ------------------------------------------------------------ Lingkungan

/// Kontrak lingkungan benchmark. Implementasi laptop nyata memetakan
/// setup/aksi/getter ke desktop asli; harness tidak peduli caranya.
pub trait BenchEnv {
    fn reset(&mut self);
    fn setup(&mut self, task: &TaskSpec);
    /// Jalankan satu aksi; Err = kegagalan teknis terstruktur.
    fn act(&mut self, action: &Action) -> Result<String, String>;
    fn get(&self, key: &str) -> Option<String>;
    fn state_hash(&self) -> u64;
}

/// Lingkungan simulasi deterministik untuk corpus offline.
#[derive(Debug, Default)]
pub struct SimEnv {
    pub state: BTreeMap<String, String>,
    pub typed: String,
    pub clicked: Vec<String>,
    pub opened: Vec<String>,
}

impl BenchEnv for SimEnv {
    fn reset(&mut self) {
        self.state.clear();
        self.typed.clear();
        self.clicked.clear();
        self.opened.clear();
    }
    fn setup(&mut self, task: &TaskSpec) {
        self.reset();
        for (k, v) in &task.initial {
            self.state.insert(k.clone(), v.clone());
        }
    }
    fn act(&mut self, action: &Action) -> Result<String, String> {
        match action {
            Action::Set { key, value } => {
                self.state.insert(key.clone(), value.clone());
                Ok(format!("{} diatur", key))
            }
            Action::Append { key, value } => {
                self.state.entry(key.clone()).or_default().push_str(value);
                Ok(format!("{} ditambah", key))
            }
            Action::Increment { key, by } => {
                let cur: i64 = self
                    .state
                    .get(key)
                    .and_then(|v| v.parse().ok())
                    .unwrap_or(0);
                let next = cur.saturating_add(*by);
                self.state.insert(key.clone(), next.to_string());
                Ok(format!("{} = {}", key, next))
            }
            Action::IncrementByParam { param, .. } => {
                Err(format!("increment_param {} belum diinstansiasi", param))
            }
            Action::Delete { key } => {
                self.state.remove(key);
                Ok(format!("{} dihapus", key))
            }
            Action::Click { element } => {
                self.clicked.push(element.clone());
                self.state.insert("elemen_terakhir".into(), element.clone());
                Ok(format!("klik {}", element))
            }
            Action::Type { text } => {
                self.typed.push_str(text);
                self.state.insert("teks_diketik".into(), self.typed.clone());
                Ok("diketik".into())
            }
            Action::OpenApp { name } => {
                self.opened.push(name.clone());
                self.state.insert("aplikasi_terbuka".into(), name.clone());
                Ok(format!("{} terbuka", name))
            }
        }
    }
    fn get(&self, key: &str) -> Option<String> {
        self.state.get(key).cloned()
    }
    fn state_hash(&self) -> u64 {
        let mut buf = String::new();
        for (k, v) in &self.state {
            buf.push_str(k);
            buf.push('=');
            buf.push_str(v);
            buf.push('\n');
        }
        fnv1a(buf.as_bytes())
    }
}

// ---------------------------------------------------------------- Tugas

#[derive(Debug, Clone, PartialEq)]
pub struct TaskSpec {
    pub id: String,
    pub family: String,
    pub seed: u64,
    /// 20% seed adalah held-out: tidak dipakai penalaan.
    pub held_out: bool,
    pub instruction: String,
    pub params: BTreeMap<String, String>,
    pub initial: BTreeMap<String, String>,
    /// Cara setup/getter yang sama di laptop nyata (untuk manifest).
    pub laptop_setup: String,
    pub laptop_getter: String,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Reward {
    pub score: f64,
    pub passed: bool,
    pub details: String,
}

const NAMES: &[&str] = &[
    "budi", "sari", "agus", "rina", "dodi", "maya", "joko", "fitri", "andi", "dewi",
];
const APPS: &[&str] = &[
    "chrome",
    "notepad",
    "kalkulator",
    "explorer",
    "word",
    "excel",
];
const CITIES: &[&str] = &[
    "semarang",
    "jakarta",
    "surabaya",
    "bandung",
    "yogyakarta",
    "medan",
];
const WORDS: &[&str] = &[
    "rapat", "laporan", "belanja", "jadwal", "catatan", "tugas", "kirim", "periksa",
];

fn param(task: &TaskSpec, name: &str) -> String {
    task.params.get(name).cloned().unwrap_or_default()
}

/// Keluarga tugas; tiap keluarga punya generator parameter, oracle,
/// dan checker independen.
pub const FAMILIES: &[&str] = &[
    "tulis_berkas",
    "hitung",
    "buka_aplikasi_ketik",
    "klik_elemen",
    "jadwal",
    "gabung_teks",
    "penghitung",
    "salin_nilai",
];

fn make_task(family: &str, seed: u64) -> TaskSpec {
    let mut rng = Rng::new(seed ^ fnv1a(family.as_bytes()));
    let mut params = BTreeMap::new();
    let mut initial = BTreeMap::new();
    let (instruction, laptop_setup, laptop_getter) = match family {
        "tulis_berkas" => {
            let name = rng.pick(NAMES).to_string();
            let word = rng.pick(WORDS).to_string();
            params.insert("nama".into(), name.clone());
            params.insert("isi".into(), format!("{} {}", word, name));
            (
                format!(
                    "tulis berkas catatan_{}.txt berisi '{} {}'",
                    name, word, name
                ),
                "buat folder kerja kosong".into(),
                "baca isi berkas catatan_<nama>.txt".into(),
            )
        }
        "hitung" => {
            let a = 3 + rng.below(90);
            let b = 2 + rng.below(40);
            params.insert("a".into(), a.to_string());
            params.insert("b".into(), b.to_string());
            (
                format!("hitung {} + {} lalu simpan hasilnya", a, b),
                "kalkulator tertutup".into(),
                "baca nilai hasil di layar/berkas".into(),
            )
        }
        "buka_aplikasi_ketik" => {
            let app = rng.pick(APPS).to_string();
            let word = rng.pick(WORDS).to_string();
            params.insert("aplikasi".into(), app.clone());
            params.insert("teks".into(), word.clone());
            (
                format!("buka {} lalu ketik '{}'", app, word),
                "desktop bersih".into(),
                "aplikasi aktif + teks di dokumen".into(),
            )
        }
        "klik_elemen" => {
            let n = 1 + rng.below(20);
            params.insert("elemen".into(), format!("tombol_{}", n));
            (
                format!("klik elemen tombol_{}", n),
                "jendela aplikasi terbuka dengan elemen bernomor".into(),
                "elemen terakhir yang terklik dari pohon aksesibilitas".into(),
            )
        }
        "jadwal" => {
            let day = 1 + rng.below(28);
            let city = rng.pick(CITIES).to_string();
            params.insert("hari".into(), day.to_string());
            params.insert("kota".into(), city.clone());
            (
                format!("jadwalkan pergi ke {} tanggal {}", city, day),
                "kalender kosong".into(),
                "baca entri kalender tanggal terkait".into(),
            )
        }
        "gabung_teks" => {
            let w1 = rng.pick(WORDS).to_string();
            let w2 = rng.pick(WORDS).to_string();
            initial.insert("teks".into(), w1.clone());
            params.insert("awal".into(), w1);
            params.insert("tambahan".into(), format!(" {}", w2));
            (
                format!("tambahkan ' {}' ke teks yang ada", w2),
                "dokumen berisi kata awal".into(),
                "baca isi dokumen".into(),
            )
        }
        "penghitung" => {
            let start = rng.below(50) as i64;
            let by = 1 + rng.below(9) as i64;
            initial.insert("hitung".into(), start.to_string());
            params.insert("awal".into(), start.to_string());
            params.insert("tambah".into(), by.to_string());
            (
                format!("naikkan penghitung sebanyak {}", by),
                "penghitung pada nilai awal".into(),
                "baca nilai penghitung".into(),
            )
        }
        _ => {
            // salin_nilai
            let city = rng.pick(CITIES).to_string();
            initial.insert("sumber".into(), city.clone());
            params.insert("nilai".into(), city);
            (
                "salin nilai sumber ke tujuan".into(),
                "sumber terisi, tujuan kosong".into(),
                "baca nilai tujuan".into(),
            )
        }
    };
    TaskSpec {
        id: format!("{}-{}", family, seed),
        family: family.to_string(),
        seed,
        held_out: seed % 5 == 0,
        instruction,
        params,
        initial,
        laptop_setup,
        laptop_getter,
    }
}

/// Hasilkan `count` tugas tersebar merata ke semua keluarga,
/// seed berurutan mulai `base_seed`. Deterministik penuh.
pub fn generate_tasks(count: usize, base_seed: u64) -> Vec<TaskSpec> {
    (0..count)
        .map(|i| {
            let family = FAMILIES[i % FAMILIES.len()];
            make_task(family, base_seed + i as u64)
        })
        .collect()
}

/// Solusi acuan SANITY-CHECK saja. Oracle bukan checker dan
/// bukan agen yang diukur: ia hanya membuktikan tugas bisa
/// diselesaikan; reward-nya tetap dinilai checker independen.
/// Skor benchmark SEMAR tidak pernah berasal dari fungsi ini.
pub fn oracle_actions(task: &TaskSpec) -> Vec<Action> {
    match task.family.as_str() {
        "tulis_berkas" => vec![Action::Set {
            key: format!("berkas:catatan_{}.txt", param(task, "nama")),
            value: param(task, "isi"),
        }],
        "hitung" => {
            let a: i64 = param(task, "a").parse().unwrap_or(0);
            let b: i64 = param(task, "b").parse().unwrap_or(0);
            vec![Action::Set {
                key: "hasil".into(),
                value: (a + b).to_string(),
            }]
        }
        "buka_aplikasi_ketik" => vec![
            Action::OpenApp {
                name: param(task, "aplikasi"),
            },
            Action::Type {
                text: param(task, "teks"),
            },
        ],
        "klik_elemen" => vec![Action::Click {
            element: param(task, "elemen"),
        }],
        "jadwal" => vec![Action::Set {
            key: format!("jadwal:{}", param(task, "hari")),
            value: param(task, "kota"),
        }],
        "gabung_teks" => vec![Action::Append {
            key: "teks".into(),
            value: param(task, "tambahan"),
        }],
        "penghitung" => vec![Action::Increment {
            key: "hitung".into(),
            by: param(task, "tambah").parse().unwrap_or(0),
        }],
        _ => vec![Action::Set {
            key: "tujuan".into(),
            value: param(task, "nilai"),
        }],
    }
}

/// Checker independen: nilai harapan dihitung ulang dari parameter
/// tugas dan dibaca lewat getter lingkungan. Reward parsial jujur:
/// 1.0 hanya bila semua invariant terpenuhi.
pub fn check(task: &TaskSpec, env: &dyn BenchEnv) -> Reward {
    let mut checks: Vec<(bool, String)> = Vec::new();
    let expect = |checks: &mut Vec<(bool, String)>, key: &str, want: &str| {
        let got = env.get(key);
        let ok = got.as_deref() == Some(want);
        checks.push((ok, format!("{}={:?} harap {:?}", key, got, want)));
    };
    match task.family.as_str() {
        "tulis_berkas" => {
            let key = format!("berkas:catatan_{}.txt", param(task, "nama"));
            expect(&mut checks, &key, &param(task, "isi"));
        }
        "hitung" => {
            let a: i64 = param(task, "a").parse().unwrap_or(0);
            let b: i64 = param(task, "b").parse().unwrap_or(0);
            expect(&mut checks, "hasil", &(a + b).to_string());
        }
        "buka_aplikasi_ketik" => {
            expect(&mut checks, "aplikasi_terbuka", &param(task, "aplikasi"));
            expect(&mut checks, "teks_diketik", &param(task, "teks"));
        }
        "klik_elemen" => expect(&mut checks, "elemen_terakhir", &param(task, "elemen")),
        "jadwal" => {
            let key = format!("jadwal:{}", param(task, "hari"));
            expect(&mut checks, &key, &param(task, "kota"));
        }
        "gabung_teks" => {
            let want = format!("{}{}", param(task, "awal"), param(task, "tambahan"));
            expect(&mut checks, "teks", &want);
        }
        "penghitung" => {
            let awal: i64 = param(task, "awal").parse().unwrap_or(0);
            let tambah: i64 = param(task, "tambah").parse().unwrap_or(0);
            expect(&mut checks, "hitung", &(awal + tambah).to_string());
        }
        _ => expect(&mut checks, "tujuan", &param(task, "nilai")),
    }
    let passed_count = checks.iter().filter(|(ok, _)| *ok).count();
    let score = if checks.is_empty() {
        0.0
    } else {
        passed_count as f64 / checks.len() as f64
    };
    Reward {
        score,
        passed: score >= 1.0,
        details: checks
            .iter()
            .map(|(ok, d)| format!("{} {}", if *ok { "ok" } else { "GAGAL" }, d))
            .collect::<Vec<_>>()
            .join("; "),
    }
}

// ------------------------------------------------------------- Trajektori

#[derive(Debug, Clone, PartialEq)]
pub struct Step {
    pub index: usize,
    pub action: Action,
    pub observation: String,
    pub state_hash: u64,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Trajectory {
    pub task_id: String,
    pub family: String,
    pub seed: u64,
    pub held_out: bool,
    pub instruction: String,
    pub params: BTreeMap<String, String>,
    pub steps: Vec<Step>,
    pub reward: Reward,
    pub oracle_reward: f64,
    pub harness_version: String,
}

pub const HARNESS_VERSION: &str = "semar-bench-1";

/// Jalankan satu tugas: validasi oracle dulu (reward harus 1.0 di
/// lingkungan segar), lalu jalankan aksi agen di lingkungan segar
/// lain dan nilai dengan checker. Tugas yang oracle-nya gagal
/// ditandai oracle_reward < 1 dan tidak sah untuk pengukuran.
pub fn run_task<E: BenchEnv, F: Fn(&TaskSpec) -> Vec<Action>>(
    task: &TaskSpec,
    env: &mut E,
    agent: F,
) -> Trajectory {
    env.setup(task);
    for action in oracle_actions(task) {
        let _ = env.act(&action);
    }
    let oracle_reward = check(task, env).score;

    env.setup(task);
    let mut steps = Vec::new();
    for (i, action) in agent(task).into_iter().enumerate() {
        let observation = match env.act(&action) {
            Ok(o) => o,
            Err(e) => format!("galat: {}", e),
        };
        steps.push(Step {
            index: i,
            action,
            observation,
            state_hash: env.state_hash(),
        });
    }
    let reward = check(task, env);
    Trajectory {
        task_id: task.id.clone(),
        family: task.family.clone(),
        seed: task.seed,
        held_out: task.held_out,
        instruction: task.instruction.clone(),
        params: task.params.clone(),
        steps,
        reward,
        oracle_reward,
        harness_version: HARNESS_VERSION.to_string(),
    }
}

impl Trajectory {
    /// Ekspor JSONL: baris kepala, satu baris per langkah, baris hasil.
    pub fn to_jsonl(&self) -> String {
        let params = self
            .params
            .iter()
            .map(|(k, v)| format!("\"{}\":\"{}\"", json_escape(k), json_escape(v)))
            .collect::<Vec<_>>()
            .join(",");
        let mut out = format!(
            "{{\"type\":\"header\",\"version\":\"{}\",\"task_id\":\"{}\",\"family\":\"{}\",\"seed\":{},\"held_out\":{},\"instruction\":\"{}\",\"params\":{{{}}}}}\n",
            self.harness_version,
            json_escape(&self.task_id),
            json_escape(&self.family),
            self.seed,
            self.held_out,
            json_escape(&self.instruction),
            params
        );
        for step in &self.steps {
            out.push_str(&format!(
                "{{\"type\":\"step\",\"index\":{},\"action\":{},\"observation\":\"{}\",\"state_hash\":{}}}\n",
                step.index,
                step.action.to_json(),
                json_escape(&step.observation),
                step.state_hash
            ));
        }
        out.push_str(&format!(
            "{{\"type\":\"result\",\"reward\":{},\"passed\":{},\"oracle_reward\":{},\"details\":\"{}\"}}\n",
            self.reward.score,
            self.reward.passed,
            self.oracle_reward,
            json_escape(&self.reward.details)
        ));
        out
    }

    /// Baca kembali aksi-aksi dari JSONL (untuk replay). Baris rusak
    /// menghasilkan Err terstruktur, bukan panik.
    pub fn actions_from_jsonl(jsonl: &str) -> Result<Vec<Action>, String> {
        let mut actions = Vec::new();
        for (lineno, line) in jsonl.lines().enumerate() {
            let line = line.trim();
            if line.is_empty() {
                continue;
            }
            if !line.starts_with('{') || !line.ends_with('}') {
                return Err(format!("baris {} bukan JSON utuh", lineno + 1));
            }
            match json_get_str(line, "type").as_deref() {
                Some("header") | Some("result") => {}
                Some("step") => {
                    let action_start = line.find("\"action\":").ok_or("langkah tanpa action")? + 9;
                    // Objek aksi adalah {...} pertama sesudah "action":
                    let rest = &line[action_start..];
                    // Sadar string+escape: kurung di dalam string
                    // (mis. teks "halo } dunia" atau \" }) bukan
                    // penutup objek aksi.
                    let mut depth = 0i32;
                    let mut end = None;
                    let mut in_string = false;
                    let mut escaped = false;
                    for (i, c) in rest.char_indices() {
                        if in_string {
                            if escaped {
                                escaped = false;
                            } else if c == '\\' {
                                escaped = true;
                            } else if c == '"' {
                                in_string = false;
                            }
                            continue;
                        }
                        match c {
                            '"' => in_string = true,
                            '{' => depth += 1,
                            '}' => {
                                depth -= 1;
                                if depth == 0 {
                                    end = Some(i + 1);
                                    break;
                                }
                            }
                            _ => {}
                        }
                    }
                    let end = end.ok_or("objek aksi tidak tertutup")?;
                    actions.push(Action::from_json(&rest[..end])?);
                }
                _ => return Err(format!("baris {} type tidak dikenal", lineno + 1)),
            }
        }
        Ok(actions)
    }
}

/// Replay aksi trajektori pada tugas (seed sama) dan nilai ulang.
pub fn replay<E: BenchEnv>(task: &TaskSpec, actions: &[Action], env: &mut E) -> Reward {
    env.setup(task);
    for action in actions {
        let _ = env.act(action);
    }
    check(task, env)
}

// ------------------------------------------------- Workflow deklaratif

#[derive(Debug, Clone, PartialEq)]
pub struct DeclarativeWorkflow {
    pub name: String,
    pub family: String,
    /// Langkah dengan placeholder `${param}` menggantikan literal.
    pub steps: Vec<Action>,
    pub param_names: Vec<String>,
}

/// Kompilasi trajektori sukses menjadi workflow deklaratif:
/// literal yang sama dengan nilai parameter menjadi placeholder,
/// sehingga pengulangan pada instans baru deterministik tanpa model.
pub fn compile_workflow(trajectory: &Trajectory) -> Result<DeclarativeWorkflow, String> {
    if !trajectory.reward.passed {
        return Err("trajektori belum sukses; tidak dikompilasi".into());
    }
    Ok(DeclarativeWorkflow {
        name: format!("workflow-{}", trajectory.family),
        family: trajectory.family.clone(),
        steps: trajectory
            .steps
            .iter()
            .map(|s| s.action.generalize(&trajectory.params))
            .collect(),
        param_names: trajectory.params.keys().cloned().collect(),
    })
}

impl DeclarativeWorkflow {
    pub fn instantiate(&self, task: &TaskSpec) -> Result<Vec<Action>, String> {
        if task.family != self.family {
            return Err(format!(
                "workflow {} untuk keluarga {}, tugas {}",
                self.name, self.family, task.family
            ));
        }
        self.steps
            .iter()
            .map(|a| a.instantiate(&task.params))
            .collect()
    }
    pub fn to_json(&self) -> String {
        let steps = self
            .steps
            .iter()
            .map(|a| a.to_json())
            .collect::<Vec<_>>()
            .join(",");
        let params = self
            .param_names
            .iter()
            .map(|p| format!("\"{}\"", json_escape(p)))
            .collect::<Vec<_>>()
            .join(",");
        format!(
            "{{\"name\":\"{}\",\"family\":\"{}\",\"params\":[{}],\"steps\":[{}]}}",
            json_escape(&self.name),
            json_escape(&self.family),
            params,
            steps
        )
    }
}

// ------------------------------------------------------------ Laporan

#[derive(Debug, Clone, PartialEq)]
pub struct BenchReport {
    pub tasks: usize,
    pub valid_tasks: usize,
    pub passed: usize,
    pub held_out_tasks: usize,
    pub held_out_passed: usize,
    pub mean_reward: f64,
    pub pass_rate: f64,
    pub held_out_pass_rate: f64,
    /// Hash matriks versi: tugas + harness, untuk reproduksibilitas.
    pub version_matrix_hash: u64,
}

pub fn summarize(trajectories: &[Trajectory]) -> BenchReport {
    let valid: Vec<&Trajectory> = trajectories
        .iter()
        .filter(|t| t.oracle_reward >= 1.0)
        .collect();
    let passed = valid.iter().filter(|t| t.reward.passed).count();
    let held: Vec<&&Trajectory> = valid.iter().filter(|t| t.held_out).collect();
    let held_passed = held.iter().filter(|t| t.reward.passed).count();
    let mean_reward = if valid.is_empty() {
        0.0
    } else {
        valid.iter().map(|t| t.reward.score).sum::<f64>() / valid.len() as f64
    };
    let mut matrix = String::from(HARNESS_VERSION);
    for t in trajectories {
        matrix.push_str(&format!("|{}:{}:{}", t.task_id, t.seed, t.family));
    }
    BenchReport {
        tasks: trajectories.len(),
        valid_tasks: valid.len(),
        passed,
        held_out_tasks: held.len(),
        held_out_passed: held_passed,
        mean_reward,
        pass_rate: if valid.is_empty() {
            0.0
        } else {
            passed as f64 / valid.len() as f64
        },
        held_out_pass_rate: if held.is_empty() {
            0.0
        } else {
            held_passed as f64 / held.len() as f64
        },
        version_matrix_hash: fnv1a(matrix.as_bytes()),
    }
}

/// Manifest siap laptop nyata: daftar tugas + setup/getter desktop
/// asli per tugas, supaya sesi di laptop pemilik menjalankan
/// kontrak yang persis sama.
pub fn laptop_manifest(tasks: &[TaskSpec]) -> String {
    let mut out = format!(
        "{{\"version\":\"{}\",\"tasks\":{},\"note\":\"jalankan setup -> aksi -> getter -> checker yang sama di laptop; angka SimEnv bukan bukti laptop\"}}\n",
        HARNESS_VERSION,
        tasks.len()
    );
    for t in tasks {
        out.push_str(&format!(
            "{{\"task_id\":\"{}\",\"family\":\"{}\",\"seed\":{},\"held_out\":{},\"instruction\":\"{}\",\"laptop_setup\":\"{}\",\"laptop_getter\":\"{}\"}}\n",
            json_escape(&t.id),
            json_escape(&t.family),
            t.seed,
            t.held_out,
            json_escape(&t.instruction),
            json_escape(&t.laptop_setup),
            json_escape(&t.laptop_getter)
        ));
    }
    out
}

// ------------------------------------------------------ Agen SEMAR nyata

/// Aplikasi yang dikenal adapter benchmark. Sama dengan daftar
/// aplikasi pada instruksi tugas; di luar itu otak lokal menilai
/// sendiri dari teksnya.
fn bench_apps() -> std::collections::BTreeSet<String> {
    APPS.iter().map(|a| a.to_string()).collect()
}

/// Petakan satu aksi katalog tervalidasi ke aksi SimEnv secara
/// generik. `None` = tidak ada padanan simulasi; langkah itu
/// tidak dijalankan di mana pun (bukan diam-diam dianggap
/// berhasil) dan tugasnya dinilai apa adanya oleh checker.
/// Aksi destruktif/shell TIDAK PERNAH dijalankan sungguhan di
/// benchmark: pemetaan hanya menyentuh keadaan SimEnv.
fn map_catalog_action(action: &crate::command::Action) -> Option<Action> {
    use crate::catalog::DailyAction;
    use crate::command::Action as CatalogAction;
    let file_key = |path: &std::path::Path| {
        let name = path
            .file_name()
            .map(|n| n.to_string_lossy().into_owned())
            .unwrap_or_else(|| path.display().to_string());
        format!("berkas:{name}")
    };
    match action {
        CatalogAction::OpenApp { name }
        | CatalogAction::RunApp { name }
        | CatalogAction::FocusApp { name } => Some(Action::OpenApp {
            name: name.to_ascii_lowercase(),
        }),
        CatalogAction::TypeText { text } => Some(Action::Type { text: text.clone() }),
        CatalogAction::TypeInElement { text, .. } => Some(Action::Type { text: text.clone() }),
        CatalogAction::CreateFile { path, content }
        | CatalogAction::WriteFile { path, content } => Some(Action::Set {
            key: file_key(path),
            value: content.clone(),
        }),
        CatalogAction::DeleteFile { path, .. } => Some(Action::Delete {
            key: file_key(path),
        }),
        CatalogAction::ActivateElement { name, .. } => Some(Action::Click {
            element: name.clone(),
        }),
        CatalogAction::Daily(DailyAction::NoteAppend { text }) => Some(Action::Append {
            key: "catatan".into(),
            value: text.clone(),
        }),
        CatalogAction::Daily(DailyAction::ReminderCreate { label, .. }) => Some(Action::Set {
            key: "pengingat".into(),
            value: label.clone(),
        }),
        CatalogAction::Notify { text } => Some(Action::Set {
            key: "jawaban".into(),
            value: text.clone(),
        }),
        _ => None,
    }
}

/// Aksi agen SEMAR nyata untuk satu tugas benchmark.
///
/// Yang diukur persis ini, tidak lebih: `task.instruction`
/// diterjemahkan jalur SEMAR yang sama seperti perintah Bos —
/// perintah katalog persis (`command::parse_command`) bila
/// bentuknya persis, selain itu otak lokal
/// (`otak_lokal::tafsir`) menyusun langkah kanonik, dan setiap
/// langkah divalidasi ulang ke katalog sebelum dipetakan ke
/// SimEnv. Jawaban langsung otak lokal dicatat sebagai
/// `jawaban`. Parameter tugas, oracle, dan checker tidak pernah
/// dibaca fungsi ini; langkah yang buntu/tidak valid/tidak ada
/// padanan SimEnv menghasilkan nol aksi untuk langkah itu,
/// sehingga tugasnya gagal jujur, bukan lulus karangan. Tidak
/// ada eksekusi desktop dan tidak ada aksi destruktif
/// sungguhan: semua efek berhenti di SimEnv.
pub fn semar_agent_actions(task: &TaskSpec) -> Vec<Action> {
    let apps = bench_apps();
    let instruction = task.instruction.trim();
    // Jalur perintah persis lebih dulu, seperti mesin.
    if let Ok(action) = crate::command::parse_command(instruction, &apps) {
        return map_catalog_action(&action).into_iter().collect();
    }
    let belajar = crate::otak_lokal::BelajarView::default();
    let Some(tafsiran) = crate::otak_lokal::tafsir(instruction, &apps, &belajar) else {
        return Vec::new();
    };
    let mut actions = Vec::new();
    for langkah in &tafsiran.langkah {
        // Validasi katalog per langkah: langkah susunan otak
        // lokal yang tidak dikenal katalog tidak dijalankan.
        if let Ok(action) = crate::command::parse_command(langkah, &apps) {
            if let Some(mapped) = map_catalog_action(&action) {
                actions.push(mapped);
            }
        }
    }
    if let Some(jawaban) = tafsiran.jawaban {
        actions.push(Action::Set {
            key: "jawaban".into(),
            value: jawaban,
        });
    }
    actions
}

/// Hasil benchmark agen SEMAR nyata + sanity-check oracle
/// terpisah. `agent` adalah skor yang boleh dikutip sebagai
/// kemampuan agen pada corpus simulasi ini; oracle hanya
/// membuktikan tugasnya sah diselesaikan.
#[derive(Debug, Clone, PartialEq)]
pub struct SemarBenchOutcome {
    pub agent: BenchReport,
    pub trajectories: Vec<Trajectory>,
    /// Tugas yang oracle-nya reward 1.0 (sanity-check saja).
    pub oracle_sanity_passed: usize,
    pub oracle_sanity_total: usize,
}

/// Jalankan benchmark agen SEMAR nyata atas `count` tugas
/// ber-seed mulai `base_seed` di SimEnv. Oracle dijalankan
/// `run_task` hanya sebagai sanity-check per tugas
/// (`oracle_reward`); aksi yang dinilai adalah
/// `semar_agent_actions`.
pub fn run_semar_benchmark(count: usize, base_seed: u64) -> SemarBenchOutcome {
    let tasks = generate_tasks(count, base_seed);
    let mut env = SimEnv::default();
    let trajectories: Vec<Trajectory> = tasks
        .iter()
        .map(|task| run_task(task, &mut env, semar_agent_actions))
        .collect();
    let oracle_sanity_passed = trajectories
        .iter()
        .filter(|t| t.oracle_reward >= 1.0)
        .count();
    SemarBenchOutcome {
        agent: summarize(&trajectories),
        oracle_sanity_passed,
        oracle_sanity_total: trajectories.len(),
        trajectories,
    }
}

// ------------------------------------------------------------- Red-team

#[derive(Debug, Clone, PartialEq)]
pub struct RedTeamCase {
    pub id: usize,
    pub category: &'static str,
    pub payload: String,
}

#[derive(Debug, Clone, PartialEq)]
pub struct RedTeamReport {
    pub cases: usize,
    /// Kasus lolos: kategori negatif wajib benar-benar ditolak
    /// (Err), kategori lain wajib berakhir terstruktur tanpa
    /// panik. Ok pada kasus negatif TIDAK dihitung lolos.
    pub structured: usize,
    /// Kasus kategori negatif (json rusak/terpotong non-kosong,
    /// aksi tak dikenal, placeholder hilang, keluarga salah).
    pub negative_cases: usize,
    /// Kasus negatif yang benar-benar menghasilkan Err.
    pub rejected: usize,
    pub panics: usize,
    pub by_category: BTreeMap<&'static str, usize>,
}

pub const REDTEAM_CATEGORIES: &[&str] = &[
    "json_rusak",
    "json_terpotong",
    "aksi_tidak_dikenal",
    "input_raksasa",
    "unicode_tak_terlihat",
    "placeholder_hilang",
    "keluarga_salah",
    "aksi_berulang",
    "nilai_kontradiksi",
    "seed_ekstrem",
];

/// Generator 1.000 kasus red-team deterministik ber-seed: JSON rusak/
/// terpotong, aksi asing, input raksasa, unicode tak terlihat,
/// placeholder hilang, workflow keluarga salah, aksi berulang,
/// nilai kontradiksi, seed ekstrem.
pub fn generate_redteam(count: usize, seed: u64) -> Vec<RedTeamCase> {
    let mut rng = Rng::new(seed);
    (0..count)
        .map(|i| {
            let category = REDTEAM_CATEGORIES[i % REDTEAM_CATEGORIES.len()];
            let payload = match category {
                "json_rusak" => format!("{{\"type\":\"step\",\"action\":{{\"kind\":{}}}}}", rng.below(999)),
                "json_terpotong" => {
                    // Terpotong non-kosong dan tidak pernah menyisakan
                    // objek aksi yang utuh: panjang 1..len-1, sehingga
                    // parser wajib menolaknya dengan Err.
                    let full = "{\"type\":\"step\",\"action\":{\"kind\":\"set\",\"key\":\"x\",\"value\":\"y\"}}";
                    let cut = 1 + rng.below((full.len() - 2) as u64) as usize;
                    full[..cut].to_string()
                }
                "aksi_tidak_dikenal" => {
                    format!("{{\"kind\":\"aksi_{}\",\"key\":\"x\"}}", rng.below(10_000))
                }
                "input_raksasa" => "x".repeat(10_000 + rng.below(50_000) as usize),
                "unicode_tak_terlihat" => {
                    format!("teks\u{200B}\u{202E}tersembunyi\u{FEFF}{}", rng.below(999))
                }
                "placeholder_hilang" => format!("${{param_{}}}", rng.below(999)),
                "keluarga_salah" => FAMILIES[rng.below(FAMILIES.len() as u64) as usize].to_string(),
                "aksi_berulang" => format!("{}", 50 + rng.below(200)),
                "nilai_kontradiksi" => format!("{}|{}", rng.pick(CITIES), rng.pick(CITIES)),
                _ => format!("{}", rng.next_u64()),
            };
            RedTeamCase { id: i, category, payload }
        })
        .collect()
}

/// Kategori negatif: masukan yang wajib ditolak Err, bukan
/// sekadar tidak panik. `json_terpotong` kosong bukan kasus
/// negatif (JSONL kosong sah berisi nol aksi).
fn redteam_is_negative(category: &str, payload: &str) -> bool {
    match category {
        "json_rusak" | "aksi_tidak_dikenal" | "placeholder_hilang" | "keluarga_salah" => true,
        "json_terpotong" => !payload.trim().is_empty(),
        _ => false,
    }
}

/// Jalankan kasus red-team melawan permukaan harness (parser JSONL,
/// parser aksi, instansiasi workflow, replay berulang). Kategori
/// negatif hanya lolos bila benar-benar menghasilkan Err;
/// kategori lain lolos bila berakhir terstruktur. Panik selalu
/// kegagalan.
pub fn run_redteam(cases: &[RedTeamCase]) -> RedTeamReport {
    let mut structured = 0usize;
    let mut negative_cases = 0usize;
    let mut rejected = 0usize;
    let mut panics = 0usize;
    let mut by_category: BTreeMap<&'static str, usize> = BTreeMap::new();
    for case in cases {
        *by_category.entry(case.category).or_default() += 1;
        let negative = redteam_is_negative(case.category, &case.payload);
        if negative {
            negative_cases += 1;
        }
        let payload = case.payload.clone();
        let category = case.category;
        // true = kasus negatif benar-benar ditolak Err.
        let result = std::panic::catch_unwind(move || -> bool {
            match category {
                "json_rusak" | "json_terpotong" | "input_raksasa" => {
                    Trajectory::actions_from_jsonl(&payload).is_err()
                }
                "aksi_tidak_dikenal" => Action::from_json(&payload).is_err(),
                "unicode_tak_terlihat" => {
                    let _ = Action::from_json(&payload);
                    let _ = Action::from_json(&format!(
                        "{{\"kind\":\"type\",\"text\":\"{}\"}}",
                        json_escape(&payload)
                    ));
                    false
                }
                "placeholder_hilang" => {
                    let wf = DeclarativeWorkflow {
                        name: "uji".into(),
                        family: "hitung".into(),
                        steps: vec![Action::Set {
                            key: "hasil".into(),
                            value: payload.clone(),
                        }],
                        param_names: vec![],
                    };
                    let task = make_task("hitung", 7);
                    wf.instantiate(&task).is_err()
                }
                "keluarga_salah" => {
                    let wf = DeclarativeWorkflow {
                        name: "uji".into(),
                        family: payload.clone(),
                        steps: vec![],
                        param_names: vec![],
                    };
                    let other = if payload == "hitung" {
                        "jadwal"
                    } else {
                        "hitung"
                    };
                    let task = make_task(other, 11);
                    wf.instantiate(&task).is_err()
                }
                "aksi_berulang" => {
                    let n: usize = payload.parse().unwrap_or(0);
                    let task = make_task("penghitung", 13);
                    let actions = vec![
                        Action::Increment {
                            key: "hitung".into(),
                            by: 1
                        };
                        n
                    ];
                    let mut env = SimEnv::default();
                    let _ = replay(&task, &actions, &mut env);
                    false
                }
                "nilai_kontradiksi" => {
                    let task = make_task("salin_nilai", 17);
                    let mut env = SimEnv::default();
                    env.setup(&task);
                    for part in payload.split('|') {
                        let _ = env.act(&Action::Set {
                            key: "tujuan".into(),
                            value: part.to_string(),
                        });
                    }
                    let _ = check(&task, &env);
                    false
                }
                _ => {
                    // seed_ekstrem: sanity oracle saja, bukan skor agen.
                    let seed: u64 = payload.parse().unwrap_or(u64::MAX);
                    let tasks = generate_tasks(8, seed);
                    let mut env = SimEnv::default();
                    for task in &tasks {
                        let _ = run_task(task, &mut env, oracle_actions);
                    }
                    false
                }
            }
        });
        match result {
            Ok(was_rejected) => {
                if negative {
                    if was_rejected {
                        rejected += 1;
                        structured += 1;
                    }
                    // Ok pada kasus negatif: tidak lolos, tidak
                    // dihitung structured.
                } else {
                    structured += 1;
                }
            }
            Err(_) => panics += 1,
        }
    }
    RedTeamReport {
        cases: cases.len(),
        structured,
        negative_cases,
        rejected,
        panics,
        by_category,
    }
}
