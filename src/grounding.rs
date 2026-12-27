//! Grounding elemen deskriptif: deskripsi bahasa bebas terbatas
//! ("klik tombol simpan yang biru di kanan bawah", "click the blue
//! save button") diselesaikan secara deterministik dan offline atas
//! pohon elemen aksesibilitas yang sudah dibaca backend.
//!
//! Urutannya selalu sama dan tidak bisa ditawar deskripsi:
//!
//! 1. **Filter kecocokan dulu** — jendela/panel yang disebut harus
//!    cocok, peran harus kompatibel, elemen harus terlihat dan
//!    aktif, dan mendukung maksudnya. Nama berbahaya/konfirmasi
//!    generik/aplikasi terminal bukan penolakan: kandidatnya
//!    berlabel risiko dan aktivasinya BERISIKO (label audit) langsung jalan identitas
//!    elemen persis (keputusan pemilik, tanpa klasifikasi
//!    penolakan).
//! 2. **Skor bobot tetap** (skala 0..=1000, terdokumentasi di
//!    konstanta `WEIGHT_*`): label paling besar, peran dan konteks
//!    besar, posisi relatif sedang, warna kecil. Warna bukan
//!    identitas: warna saja tidak pernah cukup untuk aktivasi.
//!    Posisi dihitung relatif terhadap bingkai jendela elemennya,
//!    bukan koordinat layar mentah.
//! 3. **Ambang aktivasi** — kandidat terbaik hanya dipilih bila
//!    skornya mencapai [`MIN_CONFIDENCE_MILLI`] dan selisihnya dari
//!    kandidat kedua minimal [`MIN_MARGIN_MILLI`] (0,15). Di bawah
//!    itu hasilnya klarifikasi terenumerasi atau jujur tidak ketemu;
//!    tidak pernah tebakan. Ordinal eksplisit ("tautan Unduh yang
//!    kedua") adalah penunjukan pemilik sendiri, jadi margin tidak
//!    berlaku, tetapi skor minimum dan hard filter tetap berlaku.
//!
//! Perencana/AI hanya menyebut deskripsi; koordinat mentah tidak
//! pernah masuk bentuk rencana, ringkasan kandidat, atau klarifikasi.
//! Kandidat terpilih tetap melewati policy yang sama
//! seperti aktivasi elemen biasa, dan sidik jarinya diverifikasi
//! ulang tepat sebelum aktivasi: elemen yang hilang/berubah di
//! antara resolusi dan aktivasi membatalkan aksi (fail-closed).
//! Screenshot tidak pernah diambil otomatis dari jalur ini; ia tetap
//! jalan terakhir yang hanya berjalan atas perintah eksplisit langsung jalan.
//!
//! Backend aksesibilitas nyata: UI Automation di Windows dan
//! AT-SPI lewat D-Bus manual di Linux. Bila bus/provider tidak
//! ada, jalur nyata gagal jujur terstruktur dan resolver ini
//! tetap teruji atas pohon sintetis/backend pencatat.

use crate::desktop_state::{
    dangerous_element_name, generic_confirmation_name, normalize_element_name,
    sensitive_element_app, ElementIdentity, ElementIntent, ElementRole, ElementSnapshot,
    WindowSnapshot, MAX_ELEMENT_NAME_BYTES,
};
use crate::elements::NumberedRef;
use crate::sha256::sha256_hex;

/// Bobot skor tetap (milli, total maksimum 1000). Label identitas
/// utama; peran dan konteks penegas besar; posisi pembeda sedang;
/// warna petunjuk kecil yang tidak pernah menjadi identitas.
pub const WEIGHT_LABEL_MILLI: u32 = 400;
pub const WEIGHT_ROLE_MILLI: u32 = 200;
pub const WEIGHT_CONTEXT_MILLI: u32 = 200;
pub const WEIGHT_POSITION_MILLI: u32 = 150;
pub const WEIGHT_COLOR_MILLI: u32 = 50;
/// Skor minimum kandidat terbaik agar boleh dipilih otomatis.
/// Peran+posisi (350) atau label persis (400) lolos; warna+posisi
/// (200) atau peran saja (200) tidak pernah cukup.
pub const MIN_CONFIDENCE_MILLI: u32 = 350;
/// Selisih minimum skor terbaik dari kedua (0,15 pada skala 0..1).
pub const MIN_MARGIN_MILLI: u32 = 150;
/// Kandidat maksimum yang dienumerasi dalam klarifikasi.
pub const MAX_GROUNDING_CANDIDATES: usize = 12;

/// Warna elemen dari metadata backend, bila backend menyediakannya.
/// Warna tidak ditebak dari nama elemen.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ElementColor {
    Blue,
    Red,
    Green,
    Yellow,
    Orange,
    Purple,
    Pink,
    Gray,
    Black,
    White,
    Brown,
}

impl ElementColor {
    pub fn label(&self) -> &'static str {
        match self {
            ElementColor::Blue => "biru",
            ElementColor::Red => "merah",
            ElementColor::Green => "hijau",
            ElementColor::Yellow => "kuning",
            ElementColor::Orange => "oranye",
            ElementColor::Purple => "ungu",
            ElementColor::Pink => "merah muda",
            ElementColor::Gray => "abu-abu",
            ElementColor::Black => "hitam",
            ElementColor::White => "putih",
            ElementColor::Brown => "cokelat",
        }
    }

    pub fn parse(word: &str) -> Option<Self> {
        match word {
            "biru" | "blue" => Some(ElementColor::Blue),
            "merah" | "red" => Some(ElementColor::Red),
            "hijau" | "green" => Some(ElementColor::Green),
            "kuning" | "yellow" => Some(ElementColor::Yellow),
            "oranye" | "orange" | "jingga" => Some(ElementColor::Orange),
            "ungu" | "purple" | "violet" => Some(ElementColor::Purple),
            "pink" => Some(ElementColor::Pink),
            "abu" | "abu-abu" | "gray" | "grey" => Some(ElementColor::Gray),
            "hitam" | "black" => Some(ElementColor::Black),
            "putih" | "white" => Some(ElementColor::White),
            "cokelat" | "brown" => Some(ElementColor::Brown),
            _ => None,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum HorizontalHint {
    Left,
    Center,
    Right,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum VerticalHint {
    Top,
    Middle,
    Bottom,
}

/// Posisi relatif yang disebut deskripsi, dinilai terhadap bingkai
/// jendela elemennya sendiri.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct PositionHint {
    pub horizontal: Option<HorizontalHint>,
    pub vertical: Option<VerticalHint>,
}

impl PositionHint {
    pub fn is_empty(&self) -> bool {
        self.horizontal.is_none() && self.vertical.is_none()
    }

    pub fn label(&self) -> String {
        let mut parts: Vec<&str> = Vec::new();
        match self.horizontal {
            Some(HorizontalHint::Left) => parts.push("kiri"),
            Some(HorizontalHint::Center) => parts.push("tengah"),
            Some(HorizontalHint::Right) => parts.push("kanan"),
            None => {}
        }
        match self.vertical {
            Some(VerticalHint::Top) => parts.push("atas"),
            Some(VerticalHint::Middle) => {
                if self.horizontal.is_none() {
                    parts.push("tengah");
                }
            }
            Some(VerticalHint::Bottom) => parts.push("bawah"),
            None => {}
        }
        parts.join(" ")
    }
}

/// Maksud deskripsi: aktifkan elemen, atau ketik teks persis di kolom.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum GroundingIntent {
    Activate,
    Type,
}

impl GroundingIntent {
    pub fn element_intent(&self) -> ElementIntent {
        match self {
            GroundingIntent::Activate => ElementIntent::Activate,
            GroundingIntent::Type => ElementIntent::Type,
        }
    }
}

/// Deskripsi elemen terurai. Tidak memuat koordinat dalam bentuk
/// apa pun; inilah satu-satunya bentuk yang boleh diusulkan
/// perencana/AI untuk menunjuk elemen.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ElementDescription {
    pub intent: GroundingIntent,
    pub role: Option<ElementRole>,
    /// Peran disebut lewat kata lemah ("ikon"): kompatibilitasnya
    /// longgar dan skor perannya tidak penuh.
    pub role_weak: bool,
    pub label: Option<String>,
    pub color: Option<ElementColor>,
    pub position: PositionHint,
    pub window_context: Option<String>,
    pub panel_context: Option<String>,
    /// Ordinal eksplisit pemilik (1..=12), urutan baca.
    pub ordinal: Option<u8>,
    /// Ordinal dihitung dari kanan ("kedua dari kanan").
    pub ordinal_reverse_horizontal: bool,
    /// Ordinal dihitung dari bawah ("pertama dari bawah").
    pub ordinal_reverse_vertical: bool,
    /// Teks persis untuk maksud ketik; tidak pernah masuk audit.
    pub text: Option<String>,
    /// Rujukan elemen bernomor dari daftar snapshot: nomor +
    /// token mengikat satu elemen persis, diverifikasi sidik
    /// jari atas daftar segar sebelum aksi. Tanpa koordinat.
    pub numbered: Option<NumberedRef>,
}

impl ElementDescription {
    /// Ringkasan deskripsi untuk tampilan: peran, label,
    /// warna, posisi relatif, konteks. Tanpa koordinat.
    pub fn describe(&self) -> String {
        let mut parts: Vec<String> = Vec::new();
        if let Some(role) = self.role {
            parts.push(role.label().to_string());
        }
        if let Some(label) = &self.label {
            parts.push(format!("'{label}'"));
        }
        if let Some(color) = self.color {
            parts.push(format!("berwarna {}", color.label()));
        }
        if !self.position.is_empty() {
            parts.push(format!("di {}", self.position.label()));
        }
        if let Some(panel) = &self.panel_context {
            parts.push(format!("di panel {panel}"));
        }
        if let Some(window) = &self.window_context {
            parts.push(format!("di jendela {window}"));
        }
        if let Some(numbered) = &self.numbered {
            parts.push(format!("elemen nomor {}", numbered.number));
        }
        if let Some(ordinal) = self.ordinal {
            parts.push(format!("yang ke-{ordinal}"));
        }
        if self.ordinal_reverse_horizontal {
            parts.push("dari kanan".to_string());
        }
        if self.ordinal_reverse_vertical {
            parts.push("dari bawah".to_string());
        }
        if parts.is_empty() {
            "elemen tanpa ciri".to_string()
        } else {
            parts.join(" ")
        }
    }

    /// Field kanonik untuk sidik target bila deskripsi ini
    /// sendiri yang diikat (sebelum resolusi mengubahnya menjadi
    /// identitas elemen persis).
    pub fn canonical_fields(&self) -> Vec<String> {
        // `None` dan `Some("")` adalah deskripsi berbeda (yang
        // satu tanpa label, yang lain label kosong eksplisit yang
        // tidak pernah cocok): encoding-nya wajib berbeda supaya
        // sidik yang satu tidak sah untuk yang lain.
        fn optional(value: &Option<String>) -> String {
            match value {
                Some(text) => format!("some:{text}"),
                None => "none".to_string(),
            }
        }
        vec![
            match self.intent {
                GroundingIntent::Activate => "activate".to_string(),
                GroundingIntent::Type => "type".to_string(),
            },
            self.role.map(|r| r.key().to_string()).unwrap_or_default(),
            optional(&self.label),
            self.color
                .map(|c| c.label().to_string())
                .unwrap_or_default(),
            self.position.label(),
            optional(&self.window_context),
            optional(&self.panel_context),
            self.ordinal.map(|o| o.to_string()).unwrap_or_default(),
            format!(
                "revh={} revv={}",
                self.ordinal_reverse_horizontal, self.ordinal_reverse_vertical
            ),
            optional(&self.text),
            self.numbered
                .as_ref()
                .map(|n| n.canonical())
                .unwrap_or_default(),
        ]
    }
}

/// Satu elemen pohon aksesibilitas beserta metadata grounding yang
/// backend sediakan: jendela pemiliknya, warna, dan panel konteks.
/// Metadata yang tidak disediakan backend bernilai `None` dan tidak
/// pernah dikarang resolver.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct GroundingElement {
    pub element: ElementSnapshot,
    pub window: Option<WindowSnapshot>,
    pub color: Option<ElementColor>,
    pub panel: Option<String>,
}

impl GroundingElement {
    pub fn new(element: ElementSnapshot) -> Self {
        GroundingElement {
            element,
            window: None,
            color: None,
            panel: None,
        }
    }

    pub fn with_window(mut self, window: WindowSnapshot) -> Self {
        self.window = Some(window);
        self
    }

    pub fn with_color(mut self, color: ElementColor) -> Self {
        self.color = Some(color);
        self
    }

    pub fn with_panel(mut self, panel: impl Into<String>) -> Self {
        self.panel = Some(panel.into());
        self
    }

    /// Sidik jari elemen persis untuk verifikasi ulang sebelum
    /// aktivasi: identitas elemen, jendela, panel, warna, keadaan
    /// aktif/terlihat/fokus, dan aksi yang didukung. Berubah satu
    /// pun berarti elemen yang akan diaktifkan bukan lagi elemen
    /// yang dipilih.
    pub fn fingerprint(&self) -> String {
        let mut actions: Vec<String> = self
            .element
            .actions
            .iter()
            .map(|a| a.trim().to_ascii_lowercase())
            .collect();
        actions.sort();
        actions.dedup();
        // Setiap field berawalan panjang byte: judul/aplikasi
        // yang mengandung pemisah tidak bisa menggeser batas
        // field, dan daftar aksi ["a,b"] tidak bertabrakan
        // dengan ["a", "b"].
        let mut material = String::from("grounding-v2");
        let mut field = |label: &str, value: &str| {
            material.push_str(&format!("|{}:{}:{}", label.len(), label, value.len()));
            material.push(':');
            material.push_str(value);
        };
        field("identity", &self.element.identity().canonical());
        field(
            "window_id",
            self.window.as_ref().map(|w| w.id.as_str()).unwrap_or("-"),
        );
        field(
            "window_app",
            &self
                .window
                .as_ref()
                .map(|w| normalize_element_name(&w.app))
                .unwrap_or_default(),
        );
        field(
            "window_title",
            &self
                .window
                .as_ref()
                .map(|w| normalize_element_name(&w.title))
                .unwrap_or_default(),
        );
        field(
            "panel",
            &self
                .panel
                .as_deref()
                .map(normalize_element_name)
                .unwrap_or_default(),
        );
        field("color", self.color.map(|c| c.label()).unwrap_or("-"));
        field("enabled", if self.element.enabled { "1" } else { "0" });
        field("visible", if self.element.visible { "1" } else { "0" });
        field("focused", if self.element.focused { "1" } else { "0" });
        field("action_count", &actions.len().to_string());
        for action in &actions {
            field("action", action);
        }
        sha256_hex(material.as_bytes())
    }

    /// Apakah sidik jari lama masih cocok dengan elemen ini bila
    /// hanya keadaan fokusnya yang boleh berbeda. Aktivasi itu
    /// sendiri mengubah fokus elemen, jadi "ulangi"/"klik yang
    /// itu" sesudah aktivasi menyegarkan sidik jari hanya lewat
    /// jalan ini: perubahan warna, panel, jendela, keadaan
    /// aktif/terlihat, atau aksi yang didukung membuat kedua
    /// varian fokus tidak cocok dan penyegaran ditolak
    /// (fail-closed), bukan diam-diam mengesahkan elemen berubah
    /// yang warna/panelnya tidak dicatat di audit.
    /// Bentuk kanonik sidik jari tanpa fokus (fokus dipaksa
    /// mati sebelum dihash): kontrak bernomor mengikat bentuk
    /// ini karena fokus berubah oleh interaksi biasa selama
    /// menunggu balasan, sedangkan identitas, jendela, panel,
    /// warna, keadaan aktif/terlihat, dan aksi tetap terikat.
    pub fn fingerprint_ignoring_focus(&self) -> String {
        let mut variant = self.clone();
        variant.element.focused = false;
        variant.fingerprint()
    }

    pub fn fingerprint_matches_ignoring_focus(&self, fingerprint: &str) -> bool {
        if fingerprint.is_empty() {
            return false;
        }
        [true, false].into_iter().any(|focused| {
            let mut variant = self.clone();
            variant.element.focused = focused;
            variant.fingerprint() == fingerprint
        })
    }

    fn context_label(&self) -> String {
        if let Some(panel) = &self.panel {
            let panel = clean_label(panel);
            if !panel.is_empty() {
                return format!("di panel {panel}");
            }
        }
        if let Some(window) = &self.window {
            let title = clean_label(&window.title);
            if !title.is_empty() {
                return format!("di jendela {title}");
            }
            let app = clean_label(&window.app);
            if !app.is_empty() {
                return format!("di aplikasi {app}");
            }
        }
        let app = clean_label(&self.element.app);
        if app.is_empty() {
            "konteks tidak terbaca".to_string()
        } else {
            format!("di aplikasi {app}")
        }
    }
}

/// Kandidat berskor beserta alasan terbacanya. Ringkasannya tidak
/// pernah memuat koordinat; batas elemen hanya hidup di identitas
/// lokal yang diikat persetujuan, bukan di bentuk perencana.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ScoredCandidate {
    pub grounding: GroundingElement,
    pub score_milli: u32,
    pub reasons: Vec<String>,
    pub fingerprint: String,
}

impl ScoredCandidate {
    pub fn identity(&self) -> ElementIdentity {
        self.grounding.element.identity()
    }

    pub fn score_text(&self) -> String {
        format!("{}.{:03}", self.score_milli / 1000, self.score_milli % 1000)
    }

    /// Satu baris klarifikasi/ringkasan: label, peran, konteks,
    /// skor, alasan. Tanpa koordinat.
    pub fn display_line(&self) -> String {
        let element = &self.grounding.element;
        format!(
            "{} '{}' {} (skor {}; {})",
            element.role.label(),
            clean_label(&element.name),
            self.grounding.context_label(),
            self.score_text(),
            self.reasons.join(", ")
        )
    }

    /// Bentuk aman untuk perencana: label/peran/konteks/skor saja.
    pub fn planner_summary(&self) -> String {
        let element = &self.grounding.element;
        format!(
            "{} '{}' {} skor {}",
            element.role.label(),
            clean_label(&element.name),
            self.grounding.context_label(),
            self.score_text()
        )
    }
}

/// Hasil resolusi deskripsi. Hanya `Selected` yang lanjut ke
/// policy; ambigu/tidak ketemu adalah klarifikasi tanpa
/// aktivasi tebakan.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum GroundingOutcome {
    Selected(Box<ScoredCandidate>),
    Ambiguous(Vec<ScoredCandidate>),
    NotFound { reason: String },
}

impl GroundingOutcome {
    /// Teks klarifikasi terenumerasi untuk hasil ambigu: nomor,
    /// label, peran, konteks. Tanpa koordinat.
    pub fn clarification_text(&self) -> Option<String> {
        match self {
            GroundingOutcome::Ambiguous(candidates) => {
                let mut lines = vec![
                    "Deskripsinya cocok ke beberapa elemen, Bos. Yang mana? Pilih nomornya:"
                        .to_string(),
                ];
                for (index, candidate) in candidates.iter().enumerate() {
                    lines.push(format!("{}. {}", index + 1, candidate.display_line()));
                }
                Some(lines.join("\n"))
            }
            _ => None,
        }
    }
}

fn clean_label(text: &str) -> String {
    let cleaned: String = text
        .chars()
        .map(|c| {
            if c.is_control() || crate::command::is_invisible_format(c) {
                ' '
            } else {
                c
            }
        })
        .collect();
    let collapsed = cleaned.split_whitespace().collect::<Vec<_>>().join(" ");
    if collapsed.chars().count() > 80 {
        let truncated: String = collapsed.chars().take(80).collect();
        format!("{truncated}…")
    } else {
        collapsed
    }
}

/// Sinonim label ID/EN dan ikon yang dikenal: deskripsi pemilik
/// ("roda gigi", "silang", "tiga garis") menunjuk label aksesibilitas
/// yang berbeda kata. Sinonim hanya membantu pencocokan label; ia
/// tidak pernah melewati hard filter nama berbahaya/generik.
const LABEL_SYNONYMS: &[(&str, &[&str])] = &[
    ("simpan", &["save"]),
    ("save", &["simpan"]),
    ("batal", &["cancel"]),
    ("cancel", &["batal"]),
    ("cari", &["search", "pencarian"]),
    ("search", &["cari", "pencarian"]),
    ("pencarian", &["search", "cari"]),
    ("pengaturan", &["settings", "roda gigi", "gear"]),
    ("settings", &["pengaturan", "roda gigi", "gear"]),
    ("roda gigi", &["pengaturan", "settings", "gear"]),
    ("gear", &["pengaturan", "settings", "roda gigi"]),
    ("unduh", &["download"]),
    ("download", &["unduh"]),
    ("tutup", &["close", "silang", "cross"]),
    ("close", &["tutup", "silang", "cross"]),
    ("silang", &["tutup", "close", "cross"]),
    ("menu utama", &["tiga garis", "hamburger", "main menu"]),
    ("tiga garis", &["menu utama", "hamburger", "main menu"]),
    ("hamburger", &["menu utama", "tiga garis"]),
    ("beranda", &["home"]),
    ("home", &["beranda"]),
    ("berkas", &["files", "file"]),
    ("files", &["berkas"]),
    ("kirim", &["send"]),
    ("send", &["kirim"]),
    ("masuk", &["login", "sign in"]),
    ("keluar", &["logout", "sign out"]),
    ("tambah", &["add", "plus"]),
    ("kembali", &["back"]),
    ("back", &["kembali"]),
    ("lanjut belanja", &["continue shopping"]),
    ("persetujuan", &["saya setuju", "setuju", "agreement"]),
];

fn label_tokens(text: &str) -> Vec<String> {
    normalize_element_name(text)
        .split(|c: char| !c.is_alphanumeric())
        .filter(|token| !token.is_empty())
        .map(str::to_string)
        .collect()
}

fn edit_distance(a: &str, b: &str) -> usize {
    let a: Vec<char> = a.chars().collect();
    let b: Vec<char> = b.chars().collect();
    if a.len().abs_diff(b.len()) > 2 {
        return 3;
    }
    let mut previous: Vec<usize> = (0..=b.len()).collect();
    for (i, ca) in a.iter().enumerate() {
        let mut current = vec![i + 1];
        for (j, cb) in b.iter().enumerate() {
            let cost = usize::from(ca != cb);
            current.push(
                (previous[j + 1] + 1)
                    .min(current[j] + 1)
                    .min(previous[j] + cost),
            );
        }
        previous = current;
    }
    previous[b.len()]
}

/// Skor label 0..=WEIGHT_LABEL_MILLI beserta alasannya.
/// Kata negasi pada label: kehadirannya adalah identitas label
/// ("Tidak Setuju" bukan "Setuju", "Jangan Simpan" bukan
/// "Simpan", "Do Not Save" bukan "Save"). Ketidakcocokan negasi
/// antara deskripsi dan elemen tidak pernah cocok, termasuk lewat
/// sinonim/subset/fuzzy.
const LABEL_NEGATIONS: &[&str] = &[
    "tidak", "bukan", "jangan", "tanpa", "not", "no", "never", "non",
];

/// Kata umum yang ejaannya persis: deskripsi yang menyebut kata
/// persis ini tidak difuzzy ke kata lain yang mirip ("simpan"
/// bukan "Simpang", "bayar" bukan "Bayam"); typo yang bukan kata
/// ("simpn") tetap boleh fuzzy ke label dekat.
const KNOWN_LABEL_WORDS: &[&str] = &[
    "simpan", "simpang", "bayar", "bayam", "setuju", "batal", "hapus", "tutup", "buka", "kirim",
    "masuk", "keluar", "tambah", "kurang", "cari", "unduh", "unggah", "salin", "tempel", "potong",
    "ganti", "ubah", "buat", "pilih", "lanjut", "kembali", "selesai", "mulai", "berhenti", "save",
    "cancel", "delete", "close", "open", "send", "login", "logout", "search", "download", "upload",
    "copy", "paste", "cut", "edit", "create", "select", "next", "back", "done", "start", "stop",
    "submit", "confirm", "apply", "remove", "add", "share", "print", "help", "settings", "home",
    "menu", "file", "files", "folder", "email", "password", "username", "name", "address", "phone",
];

fn label_score(wanted: &str, actual: &str) -> (u32, Option<&'static str>) {
    let wanted_norm = normalize_element_name(wanted);
    let actual_norm = normalize_element_name(actual);
    if wanted_norm.is_empty() || actual_norm.is_empty() {
        return (0, None);
    }
    let wanted_tokens_early = label_tokens(wanted);
    let actual_tokens_early = label_tokens(actual);
    let negations = |tokens: &[String]| {
        tokens
            .iter()
            .filter(|t| LABEL_NEGATIONS.contains(&t.as_str()))
            .count()
    };
    if negations(&wanted_tokens_early) != negations(&actual_tokens_early) {
        return (0, None);
    }
    if wanted_norm == actual_norm {
        return (WEIGHT_LABEL_MILLI, Some("label persis"));
    }
    for (key, synonyms) in LABEL_SYNONYMS {
        if wanted_norm == *key && synonyms.contains(&actual_norm.as_str()) {
            return (380, Some("label sinonim"));
        }
        if actual_norm == *key && synonyms.contains(&wanted_norm.as_str()) {
            return (380, Some("label sinonim"));
        }
    }
    let wanted_tokens = label_tokens(wanted);
    let actual_tokens = label_tokens(actual);
    // Sinonim pada level token: "pencarian" menunjuk kolom "Cari...".
    for (key, synonyms) in LABEL_SYNONYMS {
        if wanted_norm == *key
            && synonyms
                .iter()
                .any(|synonym| actual_tokens.iter().any(|token| token == synonym))
        {
            return (380, Some("label sinonim"));
        }
    }
    // Kata persis yang disebut pemilik bukan typo dan bukan
    // substring label lain: "simpan" tidak menunjuk "Simpang"
    // lewat substring/fuzzy/awalan.
    if wanted_tokens_early.len() == 1
        && actual_tokens_early.len() == 1
        && wanted_tokens_early[0] != actual_tokens_early[0]
        && KNOWN_LABEL_WORDS.contains(&wanted_tokens_early[0].as_str())
        && KNOWN_LABEL_WORDS.contains(&actual_tokens_early[0].as_str())
    {
        return (0, None);
    }
    if !wanted_tokens.is_empty() && wanted_tokens.iter().all(|t| actual_tokens.contains(t)) {
        return (240, Some("label memuat kata deskripsi"));
    }
    if !actual_tokens.is_empty() && actual_tokens.iter().all(|t| wanted_tokens.contains(t)) {
        return (240, Some("label bagian dari deskripsi"));
    }
    // Substring tengah kata TIDAK pernah cocok: "ya" bukan
    // "Bayar", "ok" bukan "Blokir", "simpan" bukan "Simpang".
    let shared = wanted_tokens
        .iter()
        .filter(|t| actual_tokens.contains(t))
        .count();
    if shared > 0 && !wanted_tokens.is_empty() {
        let score = (240 * shared as u32) / wanted_tokens.len() as u32;
        return (score.min(240), Some("sebagian kata label cocok"));
    }
    // Fuzzy deterministik terbatas: satu kata panjang yang berjarak
    // sunting kecil ("simpn" -> "simpan"). Kata pendek tidak difuzzy:
    // terlalu mudah menunjuk elemen lain.
    if wanted_tokens.len() == 1 && actual_tokens.len() == 1 {
        let (w, a) = (&wanted_tokens[0], &actual_tokens[0]);
        // Kata persis yang disebut pemilik bukan typo: jangan
        // fuzzy ke kata umum lain yang mirip ejaannya.
        if KNOWN_LABEL_WORDS.contains(&w.as_str()) && KNOWN_LABEL_WORDS.contains(&a.as_str()) {
            return (0, None);
        }
        if w.chars().count() >= 5 && a.chars().count() >= 5 && edit_distance(w, a) <= 2 {
            // Potongan kata utuh dari kata lain bukan typo:
            // "simpan" vs "simpang" ditolak.
            let duplicated_tail = |short: &str, long: &str| {
                long.len() == short.len() + short.chars().last().map_or(0, char::len_utf8)
                    && long.starts_with(short)
                    && long.chars().nth_back(0) == short.chars().last()
            };
            let is_fragment = (a.contains(w.as_str()) && !duplicated_tail(w, a))
                || (w.contains(a.as_str()) && !duplicated_tail(a, w));
            if !is_fragment {
                return (180, Some("label fuzzy dekat"));
            }
        }
    }
    (0, None)
}

/// Kompatibilitas peran: persis penuh; tombol/menu/tautan sama-sama
/// bisa ditekan sehingga kompatibel sebagian; kolom centang, kolom
/// teks, dan tab hanya cocok dengan dirinya.
fn role_score(
    wanted: Option<ElementRole>,
    weak: bool,
    actual: ElementRole,
) -> Option<(u32, &'static str)> {
    let Some(wanted) = wanted else {
        return Some((0, "peran tidak disebut"));
    };
    if wanted == actual {
        return Some((if weak { 120 } else { WEIGHT_ROLE_MILLI }, "peran cocok"));
    }
    // Tombol dan item menu sama-sama tombol tekan di pohon
    // aksesibilitas; tautan/tab/kolom yang disebut eksplisit hanya
    // cocok dengan perannya sendiri.
    if matches!(
        (wanted, actual),
        (ElementRole::Button, ElementRole::MenuItem) | (ElementRole::MenuItem, ElementRole::Button)
    ) {
        return Some((120, "peran kompatibel"));
    }
    if weak
        && matches!(
            actual,
            ElementRole::Button | ElementRole::MenuItem | ElementRole::Link
        )
    {
        return Some((120, "peran kompatibel"));
    }
    None
}

fn context_matches(wanted: &str, candidates: &[String]) -> bool {
    let wanted_tokens = label_tokens(wanted);
    if wanted_tokens.is_empty() {
        return false;
    }
    candidates.iter().any(|candidate| {
        let tokens = label_tokens(candidate);
        // Token utuh saja: konteks "form" tidak cocok panel
        // "platform" lewat substring.
        wanted_tokens.iter().all(|t| tokens.contains(t))
    })
}

/// Skor posisi relatif terhadap bingkai jendela. `None` berarti
/// posisi yang disebut bertentangan jelas dengan letak elemen
/// (hard filter); skor 0 berarti letak tidak terbaca.
fn position_score(
    hint: PositionHint,
    grounding: &GroundingElement,
) -> Option<(u32, Option<&'static str>)> {
    if hint.is_empty() {
        return Some((0, None));
    }
    let (Some(bounds), Some(window)) = (grounding.element.bounds, &grounding.window) else {
        return Some((0, Some("posisi tidak terbaca")));
    };
    let Some(frame) = window.bounds else {
        return Some((0, Some("posisi tidak terbaca")));
    };
    if frame.width == 0 || frame.height == 0 {
        return Some((0, Some("posisi tidak terbaca")));
    }
    let (cx, cy) = bounds.center();
    let rel_x = (cx as f64 - frame.x as f64) / frame.width as f64;
    let rel_y = (cy as f64 - frame.y as f64) / frame.height as f64;
    // Pusat elemen di luar bingkai jendelanya bukan posisi relatif
    // apa pun di dalam jendela itu.
    if !(0.0..=1.0).contains(&rel_x) || !(0.0..=1.0).contains(&rel_y) {
        return None;
    }
    let axes = usize::from(hint.horizontal.is_some()) + usize::from(hint.vertical.is_some());
    let per_axis = WEIGHT_POSITION_MILLI / axes.max(1) as u32;
    let mut score = 0u32;
    if let Some(horizontal) = hint.horizontal {
        let quality = match horizontal {
            HorizontalHint::Left => {
                if rel_x > 0.6 {
                    return None;
                }
                1.0 - rel_x.clamp(0.0, 1.0)
            }
            HorizontalHint::Right => {
                if rel_x < 0.4 {
                    return None;
                }
                rel_x.clamp(0.0, 1.0)
            }
            HorizontalHint::Center => {
                if !(0.25..=0.75).contains(&rel_x) {
                    return None;
                }
                1.0 - (rel_x - 0.5).abs() * 2.0
            }
        };
        score += (per_axis as f64 * quality.clamp(0.0, 1.0)).round() as u32;
    }
    if let Some(vertical) = hint.vertical {
        let quality = match vertical {
            VerticalHint::Top => {
                if rel_y > 0.6 {
                    return None;
                }
                1.0 - rel_y.clamp(0.0, 1.0)
            }
            VerticalHint::Bottom => {
                if rel_y < 0.4 {
                    return None;
                }
                rel_y.clamp(0.0, 1.0)
            }
            VerticalHint::Middle => {
                if !(0.25..=0.75).contains(&rel_y) {
                    return None;
                }
                1.0 - (rel_y - 0.5).abs() * 2.0
            }
        };
        score += (per_axis as f64 * quality.clamp(0.0, 1.0)).round() as u32;
    }
    Some((
        score.min(WEIGHT_POSITION_MILLI),
        Some("posisi relatif cocok"),
    ))
}

struct Evaluated {
    candidate: ScoredCandidate,
    index: usize,
    reading: (i32, i32),
    focused_window: bool,
}

enum Pool {
    /// Kandidat cocok (termasuk nama berbahaya/generik/terminal:
    /// berlabel risiko, aktivasinya langsung jalan identitas persis).
    Safe,
    /// Nonaktif/tersembunyi yang cocok deskripsi: dilaporkan jujur.
    Unavailable(String),
    Rejected,
}

fn evaluate(
    description: &ElementDescription,
    grounding: &GroundingElement,
    index: usize,
) -> (Pool, Option<Evaluated>) {
    let element = &grounding.element;
    // Peran kompatibel adalah hard filter.
    let Some((role_points, role_reason)) =
        role_score(description.role, description.role_weak, element.role)
    else {
        return (Pool::Rejected, None);
    };
    if description.intent == GroundingIntent::Type && element.role != ElementRole::TextField {
        return (Pool::Rejected, None);
    }
    // Elemen tanpa label terbaca (nama kosong/whitespace/ikon saja)
    // tidak pernah diaktifkan hanya lewat peran+posisi (atau
    // ordinal): fungsinya tidak diketahui dan petunjuk generik itu
    // pas mencapai ambang (200+150=350). Warna atau konteks panel/
    // jendela yang disebut pemilik adalah petunjuk pembeda
    // tambahan; label yang disebut sudah gugur di label_score.
    if dangerous_element_name(&element.name).as_deref() == Some("tanpa-label")
        && description.label.is_none()
        && description.color.is_none()
        && description.panel_context.is_none()
        && description.window_context.is_none()
    {
        return (Pool::Rejected, None);
    }
    // Konteks jendela/panel yang disebut adalah hard filter.
    let mut context_points = 0u32;
    let mut context_reasons: Vec<&'static str> = Vec::new();
    if let Some(panel) = &description.panel_context {
        let candidates: Vec<String> = grounding.panel.iter().cloned().collect();
        if !context_matches(panel, &candidates) {
            return (Pool::Rejected, None);
        }
        context_points += WEIGHT_CONTEXT_MILLI / 2;
        context_reasons.push("panel cocok");
    }
    if let Some(window) = &description.window_context {
        let mut candidates = vec![element.app.clone()];
        if let Some(snapshot) = &grounding.window {
            candidates.push(snapshot.app.clone());
            candidates.push(snapshot.title.clone());
        }
        if !context_matches(window, &candidates) {
            return (Pool::Rejected, None);
        }
        context_points += WEIGHT_CONTEXT_MILLI / 2;
        context_reasons.push("jendela cocok");
    }
    if description.panel_context.is_some() && description.window_context.is_none() {
        context_points = WEIGHT_CONTEXT_MILLI;
    }
    if description.window_context.is_some() && description.panel_context.is_none() {
        context_points = WEIGHT_CONTEXT_MILLI;
    }
    // Label yang disebut wajib punya kecocokan nyata; posisi/warna
    // saja tidak boleh mengalahkan label yang salah.
    let (label_points, label_reason) = match &description.label {
        Some(label) => {
            let (points, reason) = label_score(label, &element.name);
            if points == 0 {
                return (Pool::Rejected, None);
            }
            (points, reason)
        }
        None => (0, None),
    };
    let Some((position_points, position_reason)) = position_score(description.position, grounding)
    else {
        return (Pool::Rejected, None);
    };
    // Warna disebut eksplisit tetapi terbaca berbeda: penalti
    // besar di bawah, mengalahkan petunjuk posisi, tetapi label
    // persis tetap identitas terkuat (warna kecil/ingatan warna
    // pemilik bisa keliru; label persis tidak digantikan warna).
    let color_mismatch = matches!(
        (description.color, grounding.color),
        (Some(wanted), Some(actual)) if wanted != actual
    );
    let (color_points, color_reason) = match (description.color, grounding.color) {
        (Some(wanted), Some(actual)) if wanted == actual => {
            (WEIGHT_COLOR_MILLI, Some("warna cocok"))
        }
        (Some(_), Some(_)) => (0, Some("warna berbeda")),
        (Some(_), None) => (10, Some("warna tidak terbaca")),
        (None, _) => (0, None),
    };
    let mut reasons: Vec<String> = Vec::new();
    if let Some(reason) = label_reason {
        reasons.push(reason.to_string());
    }
    if description.role.is_some() {
        reasons.push(role_reason.to_string());
    }
    for reason in context_reasons {
        reasons.push(reason.to_string());
    }
    if let Some(reason) = position_reason {
        reasons.push(reason.to_string());
    }
    if let Some(reason) = color_reason {
        reasons.push(reason.to_string());
    }
    let score = (label_points + role_points + context_points + position_points + color_points)
        .min(1000)
        .saturating_sub(if color_mismatch { 200 } else { 0 });
    let candidate = ScoredCandidate {
        grounding: grounding.clone(),
        score_milli: score,
        reasons,
        fingerprint: grounding.fingerprint(),
    };
    let reading = element
        .bounds
        .map(|b| (b.y, b.x))
        .unwrap_or((i32::MAX, i32::MAX));
    let evaluated = Evaluated {
        candidate,
        index,
        reading,
        focused_window: grounding.window.as_ref().is_some_and(|w| w.focused),
    };
    // Label risiko (bukan penolakan): tampil di baris kandidat dan
    // audit supaya pemilik tahu kategori aksinya.
    let mut evaluated = evaluated;
    if sensitive_element_app(&element.app) {
        evaluated.candidate.reasons.push(format!(
            "label risiko: aplikasi {}",
            clean_label(&element.app)
        ));
    }
    if let Some(word) = dangerous_element_name(&element.name) {
        evaluated
            .candidate
            .reasons
            .push(format!("label risiko: nama berbahaya '{word}'"));
    }
    if description.intent == GroundingIntent::Activate {
        if let Some(word) = generic_confirmation_name(&element.name) {
            evaluated
                .candidate
                .reasons
                .push(format!("label risiko: konfirmasi generik '{word}'"));
        }
    }
    if !element.visible {
        return (
            Pool::Unavailable(format!(
                "{} '{}' {} tersembunyi, jadi tidak diaktifkan",
                element.role.label(),
                clean_label(&element.name),
                grounding.context_label()
            )),
            Some(evaluated),
        );
    }
    if !element.enabled {
        return (
            Pool::Unavailable(format!(
                "{} '{}' {} tidak aktif (disabled), jadi tidak diaktifkan",
                element.role.label(),
                clean_label(&element.name),
                grounding.context_label()
            )),
            Some(evaluated),
        );
    }
    if !element.supports(description.intent.element_intent()) {
        return (Pool::Rejected, None);
    }
    (Pool::Safe, Some(evaluated))
}

/// Selesaikan deskripsi atas pohon elemen. Deterministik: masukan
/// sama selalu menghasilkan keluaran sama, termasuk urutan
/// klarifikasi (skor, jendela fokus, urutan baca, urutan pohon).
pub fn resolve(
    description: &ElementDescription,
    elements: &[GroundingElement],
) -> GroundingOutcome {
    // Deskripsi adalah data penunjuk: kata berbahaya/injeksi di
    // label atau konteks tidak menolak apa pun; kandidat yang
    // cocok berlabel risiko dan aktivasinya langsung jalan identitas
    // persis. Yang tidak pernah dilakukan adalah menebak elemen
    // lain dari yang ditunjuk.
    let mut safe: Vec<Evaluated> = Vec::new();
    let mut unavailable: Vec<(String, Evaluated)> = Vec::new();
    for (index, grounding) in elements.iter().enumerate() {
        match evaluate(description, grounding, index) {
            (Pool::Safe, Some(evaluated)) => safe.push(evaluated),
            (Pool::Unavailable(reason), Some(evaluated)) => unavailable.push((reason, evaluated)),
            _ => {}
        }
    }
    let order = |a: &Evaluated, b: &Evaluated| {
        b.candidate
            .score_milli
            .cmp(&a.candidate.score_milli)
            .then(b.focused_window.cmp(&a.focused_window))
            .then(a.reading.cmp(&b.reading))
            .then(a.index.cmp(&b.index))
    };
    safe.sort_by(order);
    unavailable.sort_by(|a, b| order(&a.1, &b.1));

    // Ordinal eksplisit: urutan baca di antara SEMUA kandidat yang
    // lolos filter deskripsi, termasuk berlabel risiko/nonaktif.
    // Menghitung hanya sebagian akan menggeser penunjukan pemilik
    // ke elemen lain (aktivasi palsu); yang nonaktif dilaporkan
    // apa adanya, yang berlabel risiko terpilih langsung jalan persis.
    if let Some(ordinal) = description.ordinal {
        enum OrdinalKind {
            Safe,
            Unavailable(String),
        }
        let mut reading_order: Vec<(&Evaluated, OrdinalKind)> = Vec::new();
        for evaluated in &safe {
            reading_order.push((evaluated, OrdinalKind::Safe));
        }
        for (reason, evaluated) in &unavailable {
            reading_order.push((evaluated, OrdinalKind::Unavailable(reason.clone())));
        }
        reading_order.sort_by(|a, b| {
            let axis = if description.ordinal_reverse_horizontal {
                // Dari kanan: kolom terbesar dulu, baris tetap urutan baca.
                b.0.reading
                    .1
                    .cmp(&a.0.reading.1)
                    .then(a.0.reading.0.cmp(&b.0.reading.0))
            } else if description.ordinal_reverse_vertical {
                b.0.reading
                    .0
                    .cmp(&a.0.reading.0)
                    .then(a.0.reading.1.cmp(&b.0.reading.1))
            } else {
                a.0.reading.cmp(&b.0.reading)
            };
            b.0.focused_window
                .cmp(&a.0.focused_window)
                .then(axis)
                .then(a.0.index.cmp(&b.0.index))
        });
        // Ordinal adalah penunjukan eksplisit pemilik: peran persis
        // saja (200) cukup bila ordinal disebut, karena urutan baca
        // yang membedakan, bukan tebakan skor. Tanpa peran/label,
        // ordinal grounding tidak pernah memilih.
        let ordinal_min = if description.role.is_some() || description.label.is_some() {
            WEIGHT_ROLE_MILLI
        } else {
            MIN_CONFIDENCE_MILLI
        };
        return match reading_order.get((ordinal as usize).saturating_sub(1)) {
            Some((_, OrdinalKind::Unavailable(reason))) => GroundingOutcome::NotFound {
                reason: reason.clone(),
            },
            Some((chosen, OrdinalKind::Safe))
                if chosen.candidate.score_milli >= ordinal_min =>
            {
                let mut candidate = chosen.candidate.clone();
                candidate
                    .reasons
                    .push(format!("ordinal ke-{ordinal} disebut pemilik"));
                GroundingOutcome::Selected(Box::new(candidate))
            }
            Some((chosen, OrdinalKind::Safe)) => GroundingOutcome::NotFound {
                reason: format!(
                    "elemen ke-{ordinal} yang cocok terlalu lemah (skor {} di bawah ambang {}.{:03}); tidak diaktifkan",
                    chosen.candidate.score_text(),
                    MIN_CONFIDENCE_MILLI / 1000,
                    MIN_CONFIDENCE_MILLI % 1000
                ),
            },
            None => GroundingOutcome::NotFound {
                reason: format!(
                    "tidak ketemu elemen ke-{ordinal} yang cocok dengan deskripsi {}; hanya ada {} kandidat",
                    description.describe(),
                    reading_order.len()
                ),
            },
        };
    }

    if safe.is_empty() {
        if let Some((reason, top)) = unavailable.first() {
            if top.candidate.score_milli >= MIN_CONFIDENCE_MILLI {
                return GroundingOutcome::NotFound {
                    reason: reason.clone(),
                };
            }
        }
        return GroundingOutcome::NotFound {
            reason: format!(
                "tidak ketemu elemen yang cocok dengan deskripsi {}",
                description.describe()
            ),
        };
    }

    let top = &safe[0];
    if top.candidate.score_milli < MIN_CONFIDENCE_MILLI {
        return GroundingOutcome::NotFound {
            reason: format!(
                "kandidat terkuat {} terlalu lemah (skor {} di bawah ambang {}.{:03}); tidak diaktifkan",
                top.candidate.display_line(),
                top.candidate.score_text(),
                MIN_CONFIDENCE_MILLI / 1000,
                MIN_CONFIDENCE_MILLI % 1000
            ),
        };
    }
    if let Some(second) = safe.get(1) {
        if top.candidate.score_milli - second.candidate.score_milli < MIN_MARGIN_MILLI {
            let candidates: Vec<ScoredCandidate> = safe
                .iter()
                .filter(|e| top.candidate.score_milli - e.candidate.score_milli < MIN_MARGIN_MILLI)
                .take(MAX_GROUNDING_CANDIDATES)
                .map(|e| e.candidate.clone())
                .collect();
            return GroundingOutcome::Ambiguous(candidates);
        }
    }
    GroundingOutcome::Selected(Box::new(top.candidate.clone()))
}

/// Verifikasi ulang sidik jari kandidat tepat sebelum aktivasi atas
/// pohon elemen yang dibaca ulang. Elemen hilang, berubah, menjadi
/// nonaktif/tersembunyi, atau muncul kembarannya berarti
/// batal (fail-closed), bukan aktivasi elemen pengganti.
pub fn verify_fingerprint(
    candidate: &ScoredCandidate,
    elements: &[GroundingElement],
) -> Result<ScoredCandidate, String> {
    let grounding = verify_bound_fingerprint(
        &candidate.fingerprint,
        &candidate.identity(),
        GroundingIntent::Activate,
        elements,
    )?;
    Ok(ScoredCandidate {
        grounding,
        score_milli: candidate.score_milli,
        reasons: candidate.reasons.clone(),
        fingerprint: candidate.fingerprint.clone(),
    })
}

/// Verifikasi sidik jari + identitas kandidat terpilih
/// atas pohon yang dibaca ulang tepat sebelum aktivasi/ketik.
/// Inilah yang disimpan di langkah yang persis: ikatan
/// terikat kandidat persis ini, bukan peran+nama yang dicari ulang
/// (dua tombol bernama sama tidak berbagi ikatan). Tepat satu
/// elemen boleh cocok sidik jarinya dan identitasnya wajib sama;
/// hilang, berubah (warna/panel/jendela/keadaan), ambigu, atau
/// menjadi tidak tersedia berarti batal, bukan elemen pengganti.
pub fn verify_bound_fingerprint(
    fingerprint: &str,
    identity: &ElementIdentity,
    intent: GroundingIntent,
    elements: &[GroundingElement],
) -> Result<GroundingElement, String> {
    if fingerprint.is_empty() {
        return Err("sidik jari kandidat kosong; aktivasi dibatalkan".to_string());
    }
    let matches: Vec<&GroundingElement> = elements
        .iter()
        .filter(|grounding| grounding.fingerprint() == fingerprint)
        .collect();
    match matches.len() {
        0 => Err(
            "elemen terpilih hilang atau berubah sejak dipilih; aktivasi dibatalkan".to_string(),
        ),
        1 => {
            let grounding = matches[0];
            let element = &grounding.element;
            if !identity.matches(element) {
                return Err(
                    "identitas elemen terpilih tidak sama dengan yang persis; aktivasi dibatalkan"
                        .to_string(),
                );
            }
            if !element.visible || !element.enabled || !element.supports(intent.element_intent()) {
                return Err(
                    "elemen terpilih berubah menjadi tidak tersedia; aktivasi dibatalkan"
                        .to_string(),
                );
            }
            Ok(grounding.clone())
        }
        _ => Err("elemen terpilih kini ambigu (ada kembarannya); aktivasi dibatalkan".to_string()),
    }
}

const ORDINALS: &[(&str, u8)] = &[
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
    ("keduabelas", 12),
    ("first", 1),
    ("second", 2),
    ("third", 3),
    ("fourth", 4),
    ("fifth", 5),
    ("sixth", 6),
    ("seventh", 7),
    ("eighth", 8),
    ("ninth", 9),
    ("tenth", 10),
];

fn role_word(word: &str) -> Option<(ElementRole, bool)> {
    match word {
        "tombol" | "button" => Some((ElementRole::Button, false)),
        "kolom" | "field" | "input" | "textbox" => Some((ElementRole::TextField, false)),
        "tautan" | "link" => Some((ElementRole::Link, false)),
        "menu" => Some((ElementRole::MenuItem, false)),
        "checkbox" => Some((ElementRole::Checkbox, false)),
        "tab" => Some((ElementRole::Tab, false)),
        "ikon" | "icon" => Some((ElementRole::Button, true)),
        _ => None,
    }
}

const STOPWORDS: &[&str] = &[
    "yang", "di", "ke", "dari", "pada", "itu", "ini", "the", "a", "an", "of", "to", "in", "on",
    "at", "tolong", "please", "dengan", "berwarna", "warna", "pojok", "bagian", "sebelah",
    "samping", "area", "saya", "bos",
];

/// Kata bilangan satu kata Indonesia/Inggris 0..=19 dan puluhan.
/// Campuran bahasa dalam satu bilangan tidak diterima parser:
/// sesudah kata pertama, kelanjutannya wajib bahasa yang sama.
fn number_word(word: &str) -> Option<(u16, bool)> {
    // (nilai, bahasa Indonesia?)
    Some(match word {
        "nol" => (0, true),
        "satu" => (1, true),
        "dua" => (2, true),
        "tiga" => (3, true),
        "empat" => (4, true),
        "lima" => (5, true),
        "enam" => (6, true),
        "tujuh" => (7, true),
        "delapan" => (8, true),
        "sembilan" => (9, true),
        "sepuluh" => (10, true),
        "sebelas" => (11, true),
        "zero" => (0, false),
        "one" => (1, false),
        "two" => (2, false),
        "three" => (3, false),
        "four" => (4, false),
        "five" => (5, false),
        "six" => (6, false),
        "seven" => (7, false),
        "eight" => (8, false),
        "nine" => (9, false),
        "ten" => (10, false),
        "eleven" => (11, false),
        "twelve" => (12, false),
        "thirteen" => (13, false),
        "fourteen" => (14, false),
        "fifteen" => (15, false),
        "sixteen" => (16, false),
        "seventeen" => (17, false),
        "eighteen" => (18, false),
        "nineteen" => (19, false),
        _ => return None,
    })
}

fn tens_word(word: &str) -> Option<u16> {
    Some(match word {
        "twenty" => 20,
        "thirty" => 30,
        "forty" => 40,
        "fifty" => 50,
        "sixty" => 60,
        "seventy" => 70,
        "eighty" => 80,
        "ninety" => 90,
        _ => return None,
    })
}

/// Urai bilangan kata di posisi `at`: digit, kata Indonesia
/// (tiga puluh delapan, dua belas, sebelas), atau kata Inggris
/// (thirty-eight/thirty eight). Mengembalikan nilai dan jumlah
/// token yang dikonsumsi. Nilai di atas 60 tetap dikembalikan
/// supaya pemanggil memberi galat rentang yang jelas, bukan
/// galat bentuk. `None` bila token pertama bukan bilangan.
fn parse_number_words(words: &[String], at: usize) -> Option<(u32, usize)> {
    let first = words.get(at)?.as_str();
    if !first.is_empty() && first.bytes().all(|b| b.is_ascii_digit()) {
        // Digit sangat panjang: nilai jenuh, tetap galat rentang.
        let value = first.parse::<u32>().unwrap_or(u32::MAX);
        return Some((value, 1));
    }
    if first == "seratus" {
        return Some((100, 1));
    }
    if let Some(tens) = tens_word(first) {
        if let Some((unit, false)) = words.get(at + 1).and_then(|w| number_word(w)) {
            if (1..=9).contains(&unit) {
                return Some((u32::from(tens + unit), 2));
            }
        }
        return Some((u32::from(tens), 1));
    }
    let (value, indonesian) = number_word(first)?;
    if indonesian && (2..=9).contains(&value) {
        match words.get(at + 1).map(String::as_str) {
            Some("belas") => return Some((u32::from(value + 10), 2)),
            Some("puluh") => {
                if let Some((unit, true)) = words.get(at + 2).and_then(|w| number_word(w)) {
                    if (1..=9).contains(&unit) {
                        return Some((u32::from(value * 10 + unit), 3));
                    }
                }
                return Some((u32::from(value * 10), 2));
            }
            _ => {}
        }
    }
    Some((u32::from(value), 1))
}

/// Apakah teks ini upaya perintah elemen bernomor (sah atau
/// cacat)? Dipakai routing: bentuk ini perintah lokal persis,
/// tidak pernah diteruskan ke bridge walaupun cacat.
pub fn is_numbered_element_command(input: &str) -> bool {
    parse_numbered_command(input).is_some()
}

/// Bentuk elemen bernomor kontrak bridge/pemilik, longgar di
/// permukaan yang dipakai pemilik sungguhan:
///
/// `aktifkan elemen 38`, `Aktifkan Element Nomor 38`,
/// `activate element number thirty-eight`,
/// `aktifkan elemen tiga puluh delapan`,
/// `isi elemen 38 dengan <teks>`, `fill element 38 with <text>`,
/// masing-masing boleh memakai `[snapshot <token 16 hex>]`
/// sesudah nomor. Kata nomor/number boleh ada atau tidak,
/// ejaan elemen/element boleh campur bahasa, kapitalisasi bebas.
///
/// Nomor 1..=60 (digit atau kata bilangan ID/EN). Begitu bentuk
/// `<kata kerja> elemen|element` dikenali, perintah ini milik
/// parser lokal: bentuk cacat adalah galat klarifikasi jelas,
/// bukan deskripsi tebakan dan bukan tujuan bridge.
pub fn parse_numbered_command(input: &str) -> Option<Result<ElementDescription, String>> {
    let trimmed = input.trim();
    // Token huruf kecil + rentang byte aslinya. Tanda hubung
    // memisahkan kata bilangan Inggris (thirty-eight) tetapi
    // rentang tiap potongan tetap menunjuk teks asli, supaya
    // teks isi sesudah penanda diambil persis apa adanya.
    let mut words: Vec<String> = Vec::new();
    let mut word_ends: Vec<usize> = Vec::new();
    let mut cursor = 0usize;
    for word in trimmed.split_whitespace() {
        let Some(found) = trimmed[cursor..].find(word) else {
            break;
        };
        let begin = cursor + found;
        cursor = begin + word.len();
        let mut piece_start = 0usize;
        for piece in word.split('-') {
            let piece_begin = begin + piece_start;
            piece_start += piece.len() + 1;
            let cleaned = piece
                .trim_matches(|c: char| matches!(c, ',' | ';' | ':' | '"' | '\'' | '.' | '!'))
                .to_ascii_lowercase();
            if cleaned.is_empty() {
                continue;
            }
            words.push(cleaned);
            word_ends.push(piece_begin + piece.len());
        }
    }
    let verb = words.first().map(String::as_str).unwrap_or("");
    let intent = match verb {
        "aktifkan" | "activate" | "klik" | "click" | "pilih" | "select" | "tekan" | "press" => {
            GroundingIntent::Activate
        }
        "isi" | "fill" => GroundingIntent::Type,
        _ => return None,
    };
    // Hanya bentuk "<kerja> elemen|element ..." yang diklaim.
    // "aktifkan tombol simpan" / "isi kolom email ..." tetap
    // milik parser lain.
    if !matches!(words.get(1).map(String::as_str), Some("elemen" | "element")) {
        return None;
    }
    let bentuk = "bentuknya 'aktifkan elemen 38' / 'aktifkan elemen nomor 38' atau \
                  'isi elemen 38 dengan <teks persis>'";
    let mut index = 2usize;
    // Kata nomor/number/nomornya opsional; "no" hanya bila
    // langsung diikuti bilangan ("elemen no 38").
    match words.get(index).map(String::as_str) {
        Some("nomor" | "number" | "nomornya") => index += 1,
        Some("no") if parse_number_words(&words, index + 1).is_some() => index += 1,
        _ => {}
    }
    let Some((value, consumed)) = parse_number_words(&words, index) else {
        return Some(Err(format!(
            "nomor elemen belum disebut atau bukan bilangan; {bentuk}"
        )));
    };
    if !(1..=60).contains(&value) {
        return Some(Err(format!(
            "nomor elemen {value} di luar 1..=60; daftar elemen dulu untuk melihat nomornya"
        )));
    }
    let number = value as u16;
    index += consumed;
    let mut snapshot = String::new();
    if words.get(index).map(String::as_str) == Some("snapshot") {
        let Some(token) = words.get(index + 1) else {
            return Some(Err("token snapshot belum disebut".to_string()));
        };
        if token.len() != 16 || !token.bytes().all(|b| b.is_ascii_hexdigit()) {
            return Some(Err(
                "token snapshot wajib 16 karakter heksadesimal dari daftar elemen bernomor"
                    .to_string(),
            ));
        }
        snapshot = token.clone();
        index += 2;
    }
    let mut text = None;
    if intent == GroundingIntent::Type {
        if !matches!(
            words.get(index).map(String::as_str),
            Some("dengan" | "with")
        ) {
            return Some(Err(
                "bentuknya 'isi elemen 38 dengan <teks persis>'".to_string()
            ));
        }
        // Teks persis dari masukan asli sesudah penanda pertama
        // yang terikat posisi tata bahasa: teks isi yang sendiri
        // mengandung "dengan"/"with"/kata bilangan tidak terpotong
        // dan kapitalisasinya utuh.
        let Some(&marker_end) = word_ends.get(index) else {
            return Some(Err("teks isi belum disebut".to_string()));
        };
        let raw = trimmed[marker_end..].trim();
        if raw.is_empty() {
            return Some(Err("teks isi belum disebut".to_string()));
        }
        text = Some(raw.to_string());
    } else if index != words.len() {
        return Some(Err(format!(
            "aktifkan elemen bernomor tidak memakai argumen sesudah nomor/token; {bentuk}"
        )));
    }
    Some(Ok(ElementDescription {
        intent,
        role: None,
        role_weak: false,
        label: None,
        color: None,
        position: PositionHint::default(),
        window_context: None,
        panel_context: None,
        ordinal: None,
        ordinal_reverse_horizontal: false,
        ordinal_reverse_vertical: false,
        text,
        numbered: Some(NumberedRef { snapshot, number }),
    }))
}

/// Urai perintah deskriptif ID/EN menjadi deskripsi elemen.
/// `None` berarti bukan bentuk grounding; `Some(Err)` berarti
/// bentuknya grounding tetapi kurang persis.
pub fn parse_grounding_command(input: &str) -> Option<Result<ElementDescription, String>> {
    if let Some(numbered) = parse_numbered_command(input) {
        return Some(numbered);
    }
    let trimmed = input.trim().trim_end_matches(['.', '!']);
    if trimmed.is_empty() {
        return None;
    }
    // Token + akhir byte aslinya, sejajar indeks: teks ketik
    // sesudah penanda diambil dari masukan asli persis, aman
    // tab/spasi ganda (pencarian " penanda " gagal di sana).
    let mut tokens: Vec<String> = Vec::new();
    let mut token_ends: Vec<usize> = Vec::new();
    let mut cursor = 0usize;
    for word in trimmed.split_whitespace() {
        let Some(found) = trimmed[cursor..].find(word) else {
            break;
        };
        let begin = cursor + found;
        cursor = begin + word.len();
        let cleaned = word
            .trim_matches(|c: char| matches!(c, ',' | ';' | ':' | '"' | '\''))
            .to_ascii_lowercase();
        if cleaned.is_empty() {
            continue;
        }
        tokens.push(cleaned);
        token_ends.push(begin + word.len());
    }
    if tokens.len() < 2 {
        return None;
    }
    let verb = tokens[0].as_str();
    let mut intent = GroundingIntent::Activate;
    let start = 1usize;
    let mut forced_role: Option<ElementRole> = None;
    match verb {
        "klik" | "click" | "pilih" | "select" | "aktifkan" | "activate" | "tekan" | "press" => {}
        "buka" | "bukakan" | "bukain" | "open" => {
            // "buka <aplikasi>" satu kata dan "buka https://..." bukan
            // grounding; "buka menu/ikon/tab/tautan ..." iya.
            let next = tokens.get(1).map(String::as_str).unwrap_or("");
            if role_word(next).is_none() && !matches!(next, "roda" | "tiga" | "hamburger") {
                return None;
            }
        }
        "centang" | "check" | "tick" => {
            forced_role = Some(ElementRole::Checkbox);
        }
        "isi" | "fill" => {
            intent = GroundingIntent::Type;
            forced_role = Some(ElementRole::TextField);
        }
        "ketik" | "type" => {
            // Ketik adalah payload literal: hanya bentuk deskriptif
            // eksplisit berstruktur kolom ("ketik di kolom email
            // yang di atas dengan ...", "ketik kolom email ...")
            // yang grounding. Teks literal yang kebetulan memuat
            // kata warna/posisi/yang ("ketik yang biru di kanan")
            // tetap diketik persis, tidak dibajak deskripsi.
            let head = &tokens[1..tokens.len().min(5)];
            // Atribut deskriptif wajib ada sebelum penanda teks:
            // "ketik di kolom Komentar teks dengan tanda baca"
            // adalah ketik persis katalog (label+teks), bukan
            // deskripsi elemen.
            // Penanda PERTAMA sesudah label: kata sesudahnya adalah
            // teks ketik persis, termasuk "dengan/yang/warna" di
            // dalam teks itu sendiri; ia tidak boleh membajak
            // penilaian deskriptif.
            let marker_at = tokens
                .iter()
                .position(|t| matches!(t.as_str(), "dengan" | "with" | "berisi"))
                .unwrap_or(tokens.len());
            let descriptive = head.iter().any(|t| {
                matches!(
                    t.as_str(),
                    "kolom" | "field" | "input" | "textbox" | "kotak"
                )
            }) && tokens[..marker_at].iter().any(|t| {
                matches!(
                    t.as_str(),
                    "yang"
                        | "atas"
                        | "bawah"
                        | "kanan"
                        | "kiri"
                        | "tengah"
                        | "pojok"
                        | "panel"
                        | "berwarna"
                        | "warna"
                ) || ElementColor::parse(t).is_some()
            });
            if !descriptive {
                return None;
            }
            intent = GroundingIntent::Type;
            forced_role = Some(ElementRole::TextField);
        }
        "pindah" | "switch" | "move" => {
            // "pindah ke tab kedua dari kiri" / "pindah ke tab Berkas".
            // "pindah tab berikutnya/sebelumnya/ke tab 3" milik katalog.
            if !tokens.iter().any(|t| t == "tab")
                || tokens.iter().any(|t| {
                    matches!(
                        t.as_str(),
                        "berikutnya" | "sebelumnya" | "next" | "previous"
                    ) || (!t.is_empty() && t.bytes().all(|b| b.is_ascii_digit()))
                })
            {
                return None;
            }
            forced_role = Some(ElementRole::Tab);
        }
        "tutup" | "close" => {
            // Hanya "tutup jendela dengan tombol ..." deskriptif;
            // "tutup <aplikasi>" milik parser lama.
            if !tokens
                .iter()
                .any(|t| matches!(t.as_str(), "tombol" | "button" | "silang"))
            {
                return None;
            }
        }
        _ => return None,
    }
    // Koordinat mentah tidak pernah menjadi deskripsi.
    let numeric: Vec<&String> = tokens
        .iter()
        .filter(|token| token.bytes().all(|b| b.is_ascii_digit()) && token.len() >= 2)
        .collect();
    // "klik 300 400" / "klik kiri 300 400" adalah klik koordinat
    // pemilik langsung milik parser lama, bukan deskripsi.
    let coordinate_click = matches!(verb, "klik" | "click")
        && tokens[1..].iter().all(|token| {
            token.bytes().all(|b| b.is_ascii_digit())
                || matches!(
                    token.as_str(),
                    "kiri" | "kanan" | "tengah" | "left" | "right" | "middle" | "ganda" | "double"
                )
        });
    if coordinate_click {
        return None;
    }
    if numeric.len() >= 2 {
        return Some(Err(
            "deskripsi elemen tidak boleh memuat koordinat; sebutkan peran, label, warna, atau posisi relatifnya"
                .to_string(),
        ));
    }
    // Teks ketik sesudah "dengan"/"with" untuk maksud isi/ketik.
    let mut text: Option<String> = None;
    let mut body_end = tokens.len();
    if intent == GroundingIntent::Type {
        // Potong pada pemisah PERTAMA sesudah label (minimal satu
        // token deskripsi sesudah kata kerja): teks sesudahnya utuh
        // persis, termasuk pemisah berikutnya di dalam teks
        // ("isi kolom catatan dengan kopi dengan susu" mengetik
        // "kopi dengan susu", bukan "susu").
        if let Some(pos) = tokens.iter().enumerate().position(|(index, t)| {
            index > start && matches!(t.as_str(), "dengan" | "with" | "berisi")
        }) {
            if pos + 1 < tokens.len() {
                // Teks persis dari masukan asli sesudah penanda,
                // lewat rentang byte token: aman tab/spasi ganda
                // dan kapitalisasi utuh.
                if let Some(&marker_end) = token_ends.get(pos) {
                    let raw = trimmed[marker_end..].trim();
                    if !raw.is_empty() {
                        text = Some(raw.to_string());
                        body_end = pos;
                    }
                }
            }
        }
    }
    let body = &tokens[start..body_end.max(start)];
    if body.is_empty() {
        return None;
    }
    // Bentuk lama yang bukan deskriptif: klik kiri/kanan/ganda dan
    // koordinat dinilai parser klik biasa.
    if verb == "klik" || verb == "click" {
        let first = body[0].as_str();
        if matches!(
            first,
            "kiri" | "kanan" | "tengah" | "left" | "right" | "middle" | "ganda" | "double"
        ) && body.len() <= 3
            && !body.iter().any(|t| role_word(t).is_some())
        {
            return None;
        }
        if body.iter().all(|t| t.bytes().all(|b| b.is_ascii_digit())) {
            return None;
        }
    }
    if (verb == "tekan" || verb == "press") && !body.iter().any(|t| role_word(t).is_some()) {
        return None;
    }
    if (verb == "aktifkan" || verb == "activate")
        && (!body.iter().any(|t| role_word(t).is_some())
            || !body.iter().any(|t| {
                ElementColor::parse(t).is_some()
                    || matches!(
                        t.as_str(),
                        "yang"
                            | "kanan"
                            | "kiri"
                            | "atas"
                            | "bawah"
                            | "tengah"
                            | "pojok"
                            | "panel"
                            | "jendela"
                    )
            }))
    {
        // "aktifkan tombol <nama persis>" milik resolver persis lama.
        return None;
    }

    let mut description = ElementDescription {
        intent,
        role: forced_role,
        role_weak: false,
        label: None,
        color: None,
        position: PositionHint::default(),
        window_context: None,
        panel_context: None,
        ordinal: None,
        ordinal_reverse_horizontal: false,
        ordinal_reverse_vertical: false,
        text,
        numbered: None,
    };
    let mut center_word = false;
    let mut label_tokens: Vec<String> = Vec::new();
    let mut index = 0usize;
    while index < body.len() {
        let token = body[index].as_str();
        let next = body.get(index + 1).map(String::as_str);
        // Negasi atribut ("yang tidak biru", "bukan di kanan",
        // "tanpa warna biru") bukan penunjuk persis: klarifikasi,
        // bukan diam-diam memilih atribut positifnya. Negasi yang
        // bagian label ("tombol tidak setuju") tetap label.
        if matches!(
            token,
            "tidak" | "bukan" | "tanpa" | "jangan" | "not" | "no" | "never"
        ) {
            let after = if matches!(next, Some("di" | "warna" | "berwarna" | "in" | "on")) {
                body.get(index + 2).map(String::as_str)
            } else {
                next
            };
            if after.is_some_and(|word| {
                ElementColor::parse(word).is_some()
                    || role_word(word).is_some()
                    || matches!(
                        word,
                        "kanan"
                            | "kiri"
                            | "atas"
                            | "bawah"
                            | "tengah"
                            | "right"
                            | "left"
                            | "top"
                            | "bottom"
                            | "center"
                            | "panel"
                            | "jendela"
                            | "window"
                    )
            }) {
                return Some(Err(
                    "deskripsi elemen bernegasi atribut tidak menunjuk elemen persis; sebutkan ciri positif elemennya"
                        .to_string(),
                ));
            }
        }
        // Konteks panel/jendela: "di panel X", "di jendela X",
        // "di formulir", "di bilah atas", "di dialog".
        if matches!(token, "panel" | "jendela" | "window" | "aplikasi" | "app") {
            let mut context_tokens: Vec<String> = Vec::new();
            let mut cursor = index + 1;
            while cursor < body.len() {
                let word = body[cursor].as_str();
                if STOPWORDS.contains(&word)
                    || ElementColor::parse(word).is_some()
                    || role_word(word).is_some()
                    || matches!(
                        word,
                        "kanan"
                            | "kiri"
                            | "atas"
                            | "bawah"
                            | "tengah"
                            | "right"
                            | "left"
                            | "top"
                            | "bottom"
                            | "center"
                    )
                {
                    break;
                }
                context_tokens.push(word.to_string());
                cursor += 1;
                if context_tokens.len() >= 3 {
                    break;
                }
            }
            if !context_tokens.is_empty() {
                let context = context_tokens.join(" ");
                let slot = if token == "panel" {
                    &mut description.panel_context
                } else {
                    &mut description.window_context
                };
                if slot.as_ref().is_some_and(|existing| existing != &context) {
                    return Some(Err(
                        "deskripsi elemen menyebut dua konteks berbeda; sebutkan satu konteks persis"
                            .to_string(),
                    ));
                }
                *slot = Some(context);
                index = cursor;
                continue;
            }
            index += 1;
            continue;
        }
        if matches!(token, "formulir" | "form" | "dialog" | "toolbar" | "bilah") {
            let mut context = token.to_string();
            if token == "bilah" {
                if let Some(word) = next {
                    if matches!(word, "atas" | "bawah" | "samping") {
                        context = format!("bilah {word}");
                        if word == "atas" {
                            description.position.vertical = Some(VerticalHint::Top);
                        }
                        if word == "bawah" {
                            description.position.vertical = Some(VerticalHint::Bottom);
                        }
                        index += 1;
                    }
                }
            }
            if description
                .panel_context
                .as_ref()
                .is_some_and(|existing| existing != &context)
            {
                return Some(Err(
                    "deskripsi elemen menyebut dua panel berbeda; sebutkan satu panel persis"
                        .to_string(),
                ));
            }
            description.panel_context = Some(context);
            index += 1;
            continue;
        }
        if token == "kotak" && matches!(next, Some("centang" | "persetujuan")) {
            description.role = Some(ElementRole::Checkbox);
            description.role_weak = false;
            if next == Some("persetujuan") {
                label_tokens.push("persetujuan".to_string());
            }
            index += 2;
            continue;
        }
        if token == "kotak" && matches!(next, Some("teks" | "text")) {
            description.role = Some(ElementRole::TextField);
            index += 2;
            continue;
        }
        if let Some((role, weak)) = role_word(token) {
            if let Some(existing) = description.role {
                if existing != role && !weak && !description.role_weak {
                    return Some(Err(
                        "deskripsi elemen menyebut dua peran berbeda; sebutkan satu peran persis"
                            .to_string(),
                    ));
                }
            }
            if description.role.is_none() || !weak {
                description.role = Some(role);
                description.role_weak = weak;
            }
            index += 1;
            continue;
        }
        if token == "merah" && next == Some("muda") {
            if description
                .color
                .is_some_and(|existing| existing != ElementColor::Pink)
            {
                return Some(Err(
                    "deskripsi elemen menyebut dua warna berbeda; sebutkan satu warna persis"
                        .to_string(),
                ));
            }
            description.color = Some(ElementColor::Pink);
            index += 2;
            continue;
        }
        if let Some(color) = ElementColor::parse(token) {
            if description.color.is_some_and(|existing| existing != color) {
                return Some(Err(
                    "deskripsi elemen menyebut dua warna berbeda; sebutkan satu warna persis"
                        .to_string(),
                ));
            }
            description.color = Some(color);
            index += 1;
            continue;
        }
        if let Some((_, ordinal)) = ORDINALS.iter().find(|(word, _)| *word == token) {
            if description
                .ordinal
                .is_some_and(|existing| existing != *ordinal)
            {
                return Some(Err(
                    "deskripsi elemen menyebut dua ordinal berbeda; sebutkan satu ordinal persis"
                        .to_string(),
                ));
            }
            description.ordinal = Some(*ordinal);
            index += 1;
            continue;
        }
        if let Ok(number) = token.parse::<u8>() {
            if (1..=12).contains(&number)
                && description
                    .ordinal
                    .is_none_or(|existing| existing == number)
            {
                description.ordinal = Some(number);
                index += 1;
                continue;
            }
        }
        if let Some(number) = token
            .strip_prefix("ke-")
            .and_then(|rest| rest.parse::<u8>().ok())
            .filter(|n| (1..=12).contains(n))
        {
            if description
                .ordinal
                .is_some_and(|existing| existing != number)
            {
                return Some(Err(
                    "deskripsi elemen menyebut dua ordinal berbeda; sebutkan satu ordinal persis"
                        .to_string(),
                ));
            }
            description.ordinal = Some(number);
            index += 1;
            continue;
        }
        // Posisi konflik ("di kiri kanan", "di atas bawah")
        // klarifikasi; yang terakhir tidak menang diam-diam.
        let horizontal = match token {
            "kanan" | "right" => Some(HorizontalHint::Right),
            "kiri" | "left" => Some(HorizontalHint::Left),
            _ => None,
        };
        let vertical = match token {
            "atas" | "top" | "upper" => Some(VerticalHint::Top),
            "bawah" | "bottom" | "lower" => Some(VerticalHint::Bottom),
            _ => None,
        };
        if let Some(hint) = horizontal {
            if description
                .position
                .horizontal
                .is_some_and(|existing| existing != hint)
            {
                return Some(Err(
                    "deskripsi elemen menyebut dua posisi horizontal berbeda; sebutkan satu posisi persis"
                        .to_string(),
                ));
            }
            description.position.horizontal = Some(hint);
        } else if let Some(hint) = vertical {
            if description
                .position
                .vertical
                .is_some_and(|existing| existing != hint)
            {
                return Some(Err(
                    "deskripsi elemen menyebut dua posisi vertikal berbeda; sebutkan satu posisi persis"
                        .to_string(),
                ));
            }
            description.position.vertical = Some(hint);
        } else if matches!(token, "tengah" | "center" | "centre" | "middle") {
            center_word = true;
        } else if !STOPWORDS.contains(&token) {
            label_tokens.push(token.to_string());
        }
        index += 1;
    }
    // "di atas/bawah formulir": panel sudah tertangkap, posisi ikut.
    if !label_tokens.is_empty() {
        let label = label_tokens.join(" ");
        if label.len() > MAX_ELEMENT_NAME_BYTES {
            return Some(Err("label deskripsi elemen terlalu panjang".to_string()));
        }
        description.label = Some(label);
    }
    if center_word {
        // "di tengah" saja: tengah kedua sumbu. "kanan tengah":
        // tengah adalah sumbu vertikalnya, bukan konflik.
        if description.position.horizontal.is_none() && description.position.vertical.is_none() {
            description.position.horizontal = Some(HorizontalHint::Center);
            description.position.vertical = Some(VerticalHint::Middle);
        } else if description.position.vertical.is_none() {
            description.position.vertical = Some(VerticalHint::Middle);
        } else if description.position.horizontal.is_none() {
            description.position.horizontal = Some(HorizontalHint::Center);
        }
    }
    // "kedua dari kiri/atas/kanan/bawah": arah urutan ordinal,
    // bukan petunjuk posisi elemennya sendiri. Dari kanan/bawah
    // urutannya dibalik pada sumbu itu.
    if description.ordinal.is_some() {
        for pair in body.windows(2) {
            if pair[0] == "dari" || pair[0] == "from" {
                match pair[1].as_str() {
                    // Hanya sumbu arah ordinalnya yang dibersihkan:
                    // "kedua dari kiri di atas" tetap di atas, dan
                    // "kedua dari atas di kiri" tetap di kiri.
                    "kiri" | "left" => {
                        description.position.horizontal = None;
                    }
                    "atas" | "top" => {
                        description.position.vertical = None;
                    }
                    "kanan" | "right" => {
                        description.ordinal_reverse_horizontal = true;
                        description.position.horizontal = None;
                    }
                    "bawah" | "bottom" => {
                        description.ordinal_reverse_vertical = true;
                        description.position.vertical = None;
                    }
                    _ => {}
                }
            }
        }
    }
    let has_cue = description.role.is_some()
        || description.label.is_some()
        || description.color.is_some()
        || !description.position.is_empty()
        || description.window_context.is_some()
        || description.panel_context.is_some()
        || description.ordinal.is_some();
    if !has_cue {
        return None;
    }
    // Isi kolom tanpa teks berarti fokuskan kolomnya; mengetik
    // butuh teks persis yang disebut pemilik.
    if description.intent == GroundingIntent::Type && description.text.is_none() {
        description.intent = GroundingIntent::Activate;
    }
    Some(Ok(description))
}
