//! Pilar fokus-bebas + penyembuhan diri (v0.9.4).
//!
//! Tiga janji yang ditegakkan modul ini, semuanya terukur:
//!
//! 1. **Pattern dulu, SendInput terakhir.** Aktivasi elemen
//!    dicoba lewat pola aksesibilitas semantik (Invoke, lalu
//!    SelectionItem, lalu Toggle) dan ketik lewat Value,
//!    sebelum input sintetis apa pun dipertimbangkan.
//!    SendInput mencuri fokus/kursor dan mendarat di jendela
//!    aktif, jadi ia hanya cadangan terakhir — dan hanya
//!    bila pola *tidak ada*. Pola yang sudah dipanggil lalu
//!    gagal tidak pernah dilanjutkan SendInput: aksi mungkin
//!    sudah terjadi, dan mengulang lewat jalur lain berarti
//!    aksi ganda (tombol tertekan dua kali, teks terketik
//!    dua kali). Kegagalan ambigu berhenti jujur.
//! 2. **Selector yang gagal diperbaiki dari bukti, bukan
//!    ditebak.** Putaran perbaikan (`repair_pass`) menilai
//!    kandidat dari snapshot aksesibilitas segar (UIA/AT-SPI)
//!    digabung tanda Set-of-Marks (SoM) visual: id elemen
//!    persis, kemiripan nama (termasuk penolakan negasi dari
//!    `label_match_milli`), peran, kedekatan batas lama, dan
//!    kesepakatan tanda SoM. Patch hanya lahir bila kandidat
//!    terbaik melewati ambang *dan* unggul cukup jauh dari
//!    peringkat kedua; ambigu berarti tidak ada patch.
//! 3. **Kepercayaan meluruh dan status mengikuti bukti.**
//!    Skill hasil patch mulai lagi sebagai belum terpromosi
//!    dengan keyakinan terbatas; promosi butuh keberhasilan
//!    terverifikasi berulang, kegagalan beruntun atau
//!    peluruhan waktu (paruh-waktu) mendemosi otomatis.
//!    Versi skill naik tiap patch dan patch basi (versi
//!    tidak cocok) ditolak, jadi dua perbaikan bersamaan
//!    tidak saling menimpa diam-diam.
//!
//! Desktop virtual Windows diperiksa apa adanya lewat
//! `IVirtualDesktopManager` publik: modul ini hanya
//! *membaca* apakah jendela ada di desktop aktif dan id
//! desktopnya. Ia tidak pernah memindahkan jendela dan
//! tidak pernah berpindah desktop — berpindah desktop
//! mencuri tampilan pemilik, kebalikan tujuan pilar ini.
//! Jendela di desktop lain tetap dilayani pola aksesibilitas
//! di tempat; SendInput ke sana dilarang oleh rencana
//! karena input sintetis mendarat di desktop aktif.
//!
//! Residu jujur: enumerasi UIA yang ada hanya membaca
//! jendela foreground (lihat `uia.rs`), jadi elemen jendela
//! latar/desktop lain belum bisa diaksi sampai enumerasi
//! per-jendela tersedia; modul ini menyediakan rencana,
//! putusan, dan probe-nya, bukan mengarang kemampuan itu.
//! Di luar Windows probe desktop virtual gagal jujur.

use crate::desktop_state::{normalize_element_name, Bounds, ElementRole, ElementSnapshot};
use crate::visual2::{label_match_milli, Mark, Rect2};

/// Ambang skor kandidat perbaikan (permille). Sejalan
/// ambang grounding visual yang sudah teruji di rumah ini.
pub const AMBANG_SEMBUH_MILLI: u16 = 600;
/// Margin minimum keunggulan kandidat terbaik atas
/// peringkat kedua; di bawah ini perbaikan dianggap ambigu.
pub const MARGIN_SEMBUH_MILLI: u16 = 120;
/// Paruh-waktu peluruhan keyakinan skill: 14 hari.
pub const PARUH_WAKTU_KEYAKINAN_DETIK: i64 = 14 * 24 * 3600;
/// Keberhasilan terverifikasi untuk promosi otomatis.
pub const SUKSES_UNTUK_PROMOSI: u32 = 3;
/// Kegagalan beruntun yang mendemosi seketika.
pub const GAGAL_BERUNTUN_DEMOSI: u32 = 2;
/// Keyakinan efektif minimum skill terpromosi.
pub const KEYAKINAN_PROMOSI_MILLI: u16 = 750;
/// Keyakinan efektif di bawah ini mendemosi skill.
pub const KEYAKINAN_DEMOSI_MILLI: u16 = 450;
/// Plafon keyakinan sesudah patch: selector baru belum
/// terbukti, seberapa pun meyakinkan skor perbaikannya.
pub const PLAFON_KEYAKINAN_PATCH_MILLI: u16 = 600;
/// Batas langkah selector satu skill.
pub const MAKS_LANGKAH_SKILL: usize = 32;
/// Batas riwayat patch yang disimpan di skill.
pub const MAKS_RIWAYAT_PATCH: usize = 16;
/// Batas byte bentuk teks skill tersimpan.
pub const MAKS_TEKS_SKILL_BYTES: usize = 64 * 1024;

// ----------------------------------------------------------------
// Jalur aksi tanpa fokus
// ----------------------------------------------------------------

/// Jalur eksekusi satu aksi elemen, urutan dari yang paling
/// tidak mengganggu fokus pemilik sampai paling mengganggu.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum JalurAksi {
    /// UIA InvokePattern: aktivasi semantik tombol/tautan.
    Invoke,
    /// UIA SelectionItemPattern: pilih item/tab/radio.
    SelectionItem,
    /// UIA TogglePattern: balik kotak centang/sakelar.
    Toggle,
    /// UIA ValuePattern SetValue: isi kolom atomik.
    Value,
    /// Input sintetis SendInput/xdotool: mencuri fokus dan
    /// kursor, hanya cadangan terakhir.
    SendInput,
}

impl JalurAksi {
    pub fn label(&self) -> &'static str {
        match self {
            JalurAksi::Invoke => "invoke",
            JalurAksi::SelectionItem => "selection_item",
            JalurAksi::Toggle => "toggle",
            JalurAksi::Value => "value",
            JalurAksi::SendInput => "send_input",
        }
    }

    /// Apakah jalur ini berjalan tanpa memindah fokus/kursor
    /// pemilik. Value di backend UIA saat ini masih meminta
    /// SetFocus di dalam jendela yang sama sebelum SetValue
    /// (residu `uia.rs`); jalurnya sendiri semantik dan tidak
    /// memakai input sintetis.
    pub fn tanpa_input_sintetis(&self) -> bool {
        !matches!(self, JalurAksi::SendInput)
    }
}

/// Maksud aksi pada elemen.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MaksudAksi {
    Aktivasi,
    Ketik,
}

/// Pola aksesibilitas yang tersedia pada satu elemen,
/// diturunkan dari kosakata aksi snapshot (`invoke`,
/// `activate`=SelectionItem, `toggle`, `set_text`=Value
/// bisa-tulis, `type`=hanya bisa difokus lalu diketik).
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct PolaTersedia {
    pub invoke: bool,
    pub selection_item: bool,
    pub toggle: bool,
    pub value: bool,
}

impl PolaTersedia {
    pub fn dari_aksi(actions: &[String]) -> Self {
        let ada = |nama: &str| actions.iter().any(|a| a.trim().eq_ignore_ascii_case(nama));
        Self {
            invoke: ada("invoke"),
            selection_item: ada("activate") || ada("selection_item") || ada("select"),
            toggle: ada("toggle"),
            value: ada("set_text") || ada("value"),
        }
    }

    pub fn dari_elemen(element: &ElementSnapshot) -> Self {
        Self::dari_aksi(&element.actions)
    }

    fn jalur(&self, jalur: JalurAksi) -> bool {
        match jalur {
            JalurAksi::Invoke => self.invoke,
            JalurAksi::SelectionItem => self.selection_item,
            JalurAksi::Toggle => self.toggle,
            JalurAksi::Value => self.value,
            JalurAksi::SendInput => false,
        }
    }
}

/// Rencana jalur berurutan untuk satu maksud. Pola semantik
/// selalu di depan; SendInput hanya masuk rencana bila
/// pemanggil mengizinkan cadangan yang mencuri fokus
/// (`izinkan_send_input`), dan selalu paling belakang.
/// Rencana kosong berarti tidak ada jalur yang jujur.
pub fn rencana_jalur(
    pola: PolaTersedia,
    maksud: MaksudAksi,
    izinkan_send_input: bool,
) -> Vec<JalurAksi> {
    let urutan: &[JalurAksi] = match maksud {
        MaksudAksi::Aktivasi => &[
            JalurAksi::Invoke,
            JalurAksi::SelectionItem,
            JalurAksi::Toggle,
        ],
        MaksudAksi::Ketik => &[JalurAksi::Value],
    };
    let mut rencana: Vec<JalurAksi> = urutan
        .iter()
        .copied()
        .filter(|jalur| pola.jalur(*jalur))
        .collect();
    if izinkan_send_input {
        rencana.push(JalurAksi::SendInput);
    }
    rencana
}

/// Hasil mencoba satu pola semantik.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum HasilPola {
    /// Pola terpanggil dan berhasil.
    Selesai,
    /// Pola ternyata tidak ada pada elemen segar; aman
    /// lanjut ke jalur berikutnya karena belum ada aksi.
    TidakAda,
    /// Pola terpanggil lalu gagal. Aksi mungkin sudah
    /// terjadi sebagian; cadangan apa pun dilarang.
    Gagal(String),
}

/// Jalankan rencana pattern-first dengan aturan anti-aksi-
/// ganda: hanya `TidakAda` yang boleh jatuh ke jalur
/// berikutnya (termasuk SendInput); `Gagal` berhenti.
/// Mengembalikan jalur yang benar-benar menyelesaikan aksi
/// supaya audit/receipt menyebut jalurnya apa adanya.
pub fn jalankan_pattern_dulu<P, S>(
    rencana: &[JalurAksi],
    mut coba_pola: P,
    kirim_send_input: S,
) -> Result<JalurAksi, String>
where
    P: FnMut(JalurAksi) -> HasilPola,
    S: FnOnce() -> Result<(), String>,
{
    let mut send_input = Some(kirim_send_input);
    for jalur in rencana {
        if *jalur == JalurAksi::SendInput {
            let kirim = send_input
                .take()
                .ok_or_else(|| "SendInput direncanakan dua kali; batal".to_string())?;
            kirim()?;
            return Ok(JalurAksi::SendInput);
        }
        match coba_pola(*jalur) {
            HasilPola::Selesai => return Ok(*jalur),
            HasilPola::TidakAda => continue,
            HasilPola::Gagal(alasan) => {
                return Err(format!(
                    "pola {} gagal sesudah terpanggil ({alasan}); cadangan input sintetis dilarang supaya aksi tidak ganda",
                    jalur.label()
                ));
            }
        }
    }
    Err(
        "tidak ada pola aksesibilitas yang tersedia dan cadangan input sintetis tidak diizinkan; aksi gagal jujur tanpa mencuri fokus"
            .to_string(),
    )
}

// ----------------------------------------------------------------
// Selector + putaran perbaikan SoM/UIA
// ----------------------------------------------------------------

/// Selector satu langkah skill: identitas elemen yang
/// diharapkan, cukup untuk dicocokkan ulang pada snapshot
/// segar dan untuk dinilai kemiripannya saat gagal.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Selector {
    pub app: String,
    pub element_id: String,
    pub role: ElementRole,
    pub name: String,
    pub bounds: Option<Bounds>,
}

impl Selector {
    pub fn dari_elemen(element: &ElementSnapshot) -> Self {
        Self {
            app: element.app.clone(),
            element_id: element.element_id.clone(),
            role: element.role,
            name: element.name.clone(),
            bounds: element.bounds,
        }
    }

    /// Kecocokan persis: aplikasi, peran, nama ternormalisasi,
    /// dan id elemen (bila selector punya id) wajib sama.
    /// Batas tidak ikut: elemen yang bergeser sedikit tetap
    /// elemen yang sama, dan justru pergeseran itulah yang
    /// sering membuat selector lama "gagal" di pemanggil
    /// yang membandingkan batas persis.
    pub fn cocok_persis(&self, element: &ElementSnapshot) -> bool {
        self.app == element.app
            && self.role == element.role
            && normalize_element_name(&self.name) == normalize_element_name(&element.name)
            && (self.element_id.is_empty() || self.element_id == element.element_id)
    }
}

/// Patch selector hasil putaran perbaikan yang lolos
/// ambang + margin, siap diterapkan ke skill berversi.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PatchSelector {
    pub indeks_langkah: usize,
    pub lama: Selector,
    pub baru: Selector,
    /// Skor kandidat pemenang (permille).
    pub skor_milli: u16,
    /// Keunggulan atas peringkat kedua (permille); 1000
    /// bila tidak ada pesaing sama sekali.
    pub margin_milli: u16,
    /// Nomor tanda SoM yang sepakat dengan kandidat, bila ada.
    pub tanda_som: Option<u32>,
}

/// Alasan putaran perbaikan tidak menghasilkan patch.
/// Semuanya kegagalan jujur, bukan tebakan pengganti.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum AlasanTidakSembuh {
    /// Selector lama masih cocok tepat satu elemen aktif:
    /// kegagalannya bukan di selector, jangan di-patch.
    MasihCocok,
    /// Tidak ada kandidat yang melewati ambang.
    DiBawahAmbang { skor_terbaik_milli: u16 },
    /// Dua kandidat terlalu berdekatan untuk dibedakan.
    Ambigu {
        skor_terbaik_milli: u16,
        skor_kedua_milli: u16,
    },
    /// Snapshot kosong/tidak ada elemen aktif seaplikasi.
    TanpaKandidat,
}

impl std::fmt::Display for AlasanTidakSembuh {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            AlasanTidakSembuh::MasihCocok => {
                write!(f, "selector lama masih cocok persis; bukan kegagalan selector")
            }
            AlasanTidakSembuh::DiBawahAmbang { skor_terbaik_milli } => write!(
                f,
                "kandidat perbaikan terbaik {skor_terbaik_milli}/1000 di bawah ambang {AMBANG_SEMBUH_MILLI}; tidak ada patch tebakan"
            ),
            AlasanTidakSembuh::Ambigu {
                skor_terbaik_milli,
                skor_kedua_milli,
            } => write!(
                f,
                "kandidat perbaikan ambigu ({skor_terbaik_milli} vs {skor_kedua_milli}, margin wajib {MARGIN_SEMBUH_MILLI}); tidak ada patch"
            ),
            AlasanTidakSembuh::TanpaKandidat => {
                write!(f, "tidak ada kandidat elemen aktif untuk perbaikan selector")
            }
        }
    }
}

fn rect_dari_bounds(bounds: Bounds) -> Option<Rect2> {
    Rect2::new(bounds.x, bounds.y, bounds.width, bounds.height)
}

/// Skor satu kandidat terhadap selector yang gagal,
/// permille 0..=1000, atau `None` untuk penolakan keras
/// (aplikasi/peran beda, elemen nonaktif/tersembunyi, nama
/// bernegasi berlawanan). Bobot bukti: id persis 400, nama
/// 350, peran 80, batas lama 90, kesepakatan SoM 80.
/// Tanpa id persis, nama wajib nyaris sama untuk lolos
/// ambang — itu disengaja: patch tanpa bukti kuat lebih
/// berbahaya daripada kegagalan jujur.
pub fn skor_kandidat(
    gagal: &Selector,
    element: &ElementSnapshot,
    tanda: &[Mark],
) -> Option<(u16, Option<u32>)> {
    if element.app != gagal.app || element.role != gagal.role {
        return None;
    }
    if !element.enabled || !element.visible {
        return None;
    }
    let nama_milli = label_match_milli(&gagal.name, &element.name);
    if nama_milli == 0
        && normalize_element_name(&gagal.name) != normalize_element_name(&element.name)
    {
        // Termasuk negasi berlawanan ("Simpan" vs "Jangan
        // simpan"): label_match_milli mengembalikan 0 dan
        // kandidat ditolak keras, bukan sekadar skor rendah.
        return None;
    }
    let mut skor: u32 = 40; // peran sama (sudah penolakan keras di atas)
    if !gagal.element_id.is_empty() && gagal.element_id == element.element_id {
        skor += 320;
    }
    skor += u32::from(nama_milli) * 410 / 1000;
    if let (Some(lama), Some(baru)) = (gagal.bounds, element.bounds) {
        if let (Some(a), Some(b)) = (rect_dari_bounds(lama), rect_dari_bounds(baru)) {
            let iou = a.iou_permille(b);
            let (ax, ay) = a.center();
            let (bx, by) = b.center();
            let jarak =
                (i64::from(ax) - i64::from(bx)).abs() + (i64::from(ay) - i64::from(by)).abs();
            // IoU penuh = 100; tanpa irisan pun kedekatan
            // pusat memberi sebagian kecil (elemen bergeser).
            let dekat = if jarak <= 64 {
                50
            } else if jarak <= 256 {
                20
            } else {
                0
            };
            skor += (iou * 100 / 1000).max(dekat);
        }
    }
    // Kesepakatan SoM: tanda visual yang pusatnya di dalam
    // batas kandidat dan labelnya sepakat dengan nama
    // selector adalah bukti independen kedua (mata), di
    // samping pohon aksesibilitas (struktur).
    let mut tanda_sepakat = None;
    if let Some(bounds) = element.bounds {
        for mark in tanda {
            let (cx, cy) = mark.rect.center();
            if bounds.contains(cx, cy) && label_match_milli(&gagal.name, &mark.label) >= 620 {
                tanda_sepakat = Some(mark.id);
                skor += 130;
                break;
            }
        }
    }
    Some((skor.min(1000) as u16, tanda_sepakat))
}

/// Putaran perbaikan satu selector yang gagal: nilai semua
/// elemen snapshot segar + tanda SoM, terapkan ambang dan
/// margin. Selector yang masih cocok tepat satu elemen
/// aktif tidak di-patch (`MasihCocok`) — kegagalan ada di
/// tempat lain dan patch hanya akan merusak yang benar.
pub fn repair_pass(
    indeks_langkah: usize,
    gagal: &Selector,
    elements: &[ElementSnapshot],
    tanda: &[Mark],
) -> Result<PatchSelector, AlasanTidakSembuh> {
    let cocok: Vec<&ElementSnapshot> = elements
        .iter()
        .filter(|e| e.enabled && e.visible && gagal.cocok_persis(e))
        .collect();
    if cocok.len() == 1 {
        // Masih cocok dan batasnya pun sama: bukan selector.
        // Bila batas bergeser, patch batas saja tetap berguna
        // dan diteruskan ke penilaian di bawah.
        if cocok[0].bounds == gagal.bounds {
            return Err(AlasanTidakSembuh::MasihCocok);
        }
    }
    let mut dinilai: Vec<(u16, Option<u32>, &ElementSnapshot)> = elements
        .iter()
        .filter_map(|e| skor_kandidat(gagal, e, tanda).map(|(s, t)| (s, t, e)))
        .collect();
    if dinilai.is_empty() {
        return Err(AlasanTidakSembuh::TanpaKandidat);
    }
    // Urut skor turun; seri dipecah deterministik oleh id
    // elemen supaya hasil tidak bergantung urutan snapshot.
    dinilai.sort_by(|a, b| {
        b.0.cmp(&a.0)
            .then_with(|| a.2.element_id.cmp(&b.2.element_id))
            .then_with(|| a.2.name.cmp(&b.2.name))
    });
    let (terbaik, tanda_som, pemenang) = dinilai[0];
    let kedua = dinilai.get(1).map_or(0, |(s, _, _)| *s);
    let margin = terbaik.saturating_sub(kedua);
    // Ambigu dilaporkan lebih dulu bila kandidat teratas
    // masuk akal: dua elemen sama kuat adalah alasan
    // penolakan yang lebih berguna daripada sekadar skor,
    // dan tetap tidak ada patch.
    if dinilai.len() > 1 && margin < MARGIN_SEMBUH_MILLI && terbaik >= 500 {
        return Err(AlasanTidakSembuh::Ambigu {
            skor_terbaik_milli: terbaik,
            skor_kedua_milli: kedua,
        });
    }
    if terbaik < AMBANG_SEMBUH_MILLI {
        return Err(AlasanTidakSembuh::DiBawahAmbang {
            skor_terbaik_milli: terbaik,
        });
    }
    Ok(PatchSelector {
        indeks_langkah,
        lama: gagal.clone(),
        baru: Selector::dari_elemen(pemenang),
        skor_milli: terbaik,
        margin_milli: if dinilai.len() > 1 { margin } else { 1000 },
        tanda_som,
    })
}

// ----------------------------------------------------------------
// Skill yang menyembuhkan diri: versi, keyakinan, promosi
// ----------------------------------------------------------------

/// Satu catatan riwayat patch di dalam skill (audit lokal).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CatatanPatch {
    pub versi_baru: u32,
    pub indeks_langkah: usize,
    pub skor_milli: u16,
    pub margin_milli: u16,
    pub pada: i64,
}

/// Perubahan status hasil evaluasi promosi/demosi.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PerubahanStatus {
    Tetap,
    Terpromosi,
    Terdemosi,
}

/// Skill deklaratif berselector dengan versi dan keyakinan
/// yang meluruh. Waktu selalu disuntik pemanggil (detik
/// Unix) supaya peluruhan teruji deterministik.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SkillSembuh {
    pub name: String,
    pub version: u32,
    pub langkah: Vec<Selector>,
    pub keyakinan_milli: u16,
    pub sukses_terverifikasi: u32,
    pub gagal_terverifikasi: u32,
    pub gagal_beruntun: u32,
    pub promoted: bool,
    pub diperbarui_pada: i64,
    pub riwayat_patch: Vec<CatatanPatch>,
}

impl SkillSembuh {
    pub fn baru(name: &str, langkah: Vec<Selector>, sekarang: i64) -> Result<Self, String> {
        let name = name.trim().to_string();
        if name.is_empty() || name.len() > 128 {
            return Err("nama skill kosong/terlalu panjang".to_string());
        }
        if langkah.is_empty() || langkah.len() > MAKS_LANGKAH_SKILL {
            return Err(format!(
                "langkah skill wajib 1..={MAKS_LANGKAH_SKILL}, bukan {}",
                langkah.len()
            ));
        }
        if crate::learn::contains_secret(&name)
            || langkah
                .iter()
                .any(|s| crate::learn::contains_secret(&s.name))
        {
            return Err("skill/selector memuat pola rahasia; tidak disimpan".to_string());
        }
        Ok(Self {
            name,
            version: 1,
            langkah,
            // Skill baru belum terbukti: mulai di tengah,
            // promosi harus diperoleh dari bukti.
            keyakinan_milli: 500,
            sukses_terverifikasi: 0,
            gagal_terverifikasi: 0,
            gagal_beruntun: 0,
            promoted: false,
            diperbarui_pada: sekarang,
            riwayat_patch: Vec::new(),
        })
    }

    /// Keyakinan sesudah peluruhan paruh-waktu sejak
    /// pembaruan terakhir. Jam mundur tidak menaikkan
    /// keyakinan; umur negatif diperlakukan nol.
    pub fn keyakinan_efektif(&self, sekarang: i64) -> u16 {
        keyakinan_menurun(
            self.keyakinan_milli,
            sekarang.saturating_sub(self.diperbarui_pada),
        )
    }

    /// Skill hanya boleh jalan sendiri bila terpromosi dan
    /// keyakinan efektifnya belum meluruh di bawah ambang
    /// demosi. Pemeriksaan ini murni; `segarkan` yang
    /// menuliskan demosi ke keadaan.
    pub fn boleh_dipakai(&self, sekarang: i64) -> bool {
        self.promoted && self.keyakinan_efektif(sekarang) >= KEYAKINAN_DEMOSI_MILLI
    }

    /// Terapkan peluruhan ke keadaan dan evaluasi
    /// promosi/demosi otomatis pada waktu `sekarang`.
    pub fn segarkan(&mut self, sekarang: i64) -> PerubahanStatus {
        self.keyakinan_milli = self.keyakinan_efektif(sekarang);
        if sekarang > self.diperbarui_pada {
            self.diperbarui_pada = sekarang;
        }
        self.evaluasi_status()
    }

    fn evaluasi_status(&mut self) -> PerubahanStatus {
        if self.promoted
            && (self.keyakinan_milli < KEYAKINAN_DEMOSI_MILLI
                || self.gagal_beruntun >= GAGAL_BERUNTUN_DEMOSI
                || (self.gagal_terverifikasi > self.sukses_terverifikasi
                    && self.gagal_terverifikasi >= SUKSES_UNTUK_PROMOSI))
        {
            self.promoted = false;
            return PerubahanStatus::Terdemosi;
        }
        if !self.promoted
            && self.sukses_terverifikasi >= SUKSES_UNTUK_PROMOSI
            && self.keyakinan_milli >= KEYAKINAN_PROMOSI_MILLI
            && self.gagal_beruntun == 0
            && self.sukses_terverifikasi > self.gagal_terverifikasi
        {
            self.promoted = true;
            return PerubahanStatus::Terpromosi;
        }
        PerubahanStatus::Tetap
    }

    /// Catat hasil terverifikasi satu pemakaian skill.
    /// Sukses menaikkan keyakinan mendekati 1000 secara
    /// asimtotik; gagal memotongnya sepertiga — kepercayaan
    /// dibangun pelan dan runtuh lebih cepat, tetapi satu
    /// kegagalan sesudah promosi tidak langsung mendemosi
    /// (histeresis); dua beruntun mendemosi.
    pub fn catat_hasil(&mut self, berhasil: bool, sekarang: i64) -> PerubahanStatus {
        self.keyakinan_milli = self.keyakinan_efektif(sekarang);
        if sekarang > self.diperbarui_pada {
            self.diperbarui_pada = sekarang;
        }
        if berhasil {
            self.sukses_terverifikasi = self.sukses_terverifikasi.saturating_add(1);
            self.gagal_beruntun = 0;
            let sisa = 1000u32.saturating_sub(u32::from(self.keyakinan_milli));
            self.keyakinan_milli = (u32::from(self.keyakinan_milli) + sisa / 4).min(1000) as u16;
        } else {
            self.gagal_terverifikasi = self.gagal_terverifikasi.saturating_add(1);
            self.gagal_beruntun = self.gagal_beruntun.saturating_add(1);
            self.keyakinan_milli = (u32::from(self.keyakinan_milli) * 2 / 3) as u16;
        }
        self.evaluasi_status()
    }

    /// Terapkan patch selector: versi yang diharapkan wajib
    /// sama dengan versi kini (patch basi ditolak), versi
    /// naik satu, keyakinan dibatasi plafon patch, dan
    /// promosi dicabut sampai selector baru terbukti lagi.
    /// Hitungan sukses/gagal lama dipertahankan sebagai
    /// riwayat, tetapi promosi ulang tetap butuh keyakinan
    /// yang naik lagi lewat `catat_hasil`.
    pub fn terapkan_patch(
        &mut self,
        patch: &PatchSelector,
        versi_diharapkan: u32,
        sekarang: i64,
    ) -> Result<u32, String> {
        if versi_diharapkan != self.version {
            return Err(format!(
                "patch basi: dibuat untuk versi {versi_diharapkan}, skill kini versi {}; batal",
                self.version
            ));
        }
        let Some(langkah) = self.langkah.get(patch.indeks_langkah) else {
            return Err(format!(
                "indeks langkah {} di luar skill {} langkah",
                patch.indeks_langkah,
                self.langkah.len()
            ));
        };
        if *langkah != patch.lama {
            return Err(
                "selector lama patch tidak sama dengan selector skill kini; batal".to_string(),
            );
        }
        if patch.skor_milli < AMBANG_SEMBUH_MILLI || patch.margin_milli < MARGIN_SEMBUH_MILLI {
            return Err(format!(
                "patch di bawah ambang/margin ({}/{}); ditolak",
                patch.skor_milli, patch.margin_milli
            ));
        }
        self.langkah[patch.indeks_langkah] = patch.baru.clone();
        self.version = self.version.saturating_add(1);
        self.keyakinan_milli = self
            .keyakinan_efektif(sekarang)
            .min(PLAFON_KEYAKINAN_PATCH_MILLI);
        self.promoted = false;
        self.gagal_beruntun = 0;
        if sekarang > self.diperbarui_pada {
            self.diperbarui_pada = sekarang;
        }
        self.riwayat_patch.push(CatatanPatch {
            versi_baru: self.version,
            indeks_langkah: patch.indeks_langkah,
            skor_milli: patch.skor_milli,
            margin_milli: patch.margin_milli,
            pada: sekarang,
        });
        if self.riwayat_patch.len() > MAKS_RIWAYAT_PATCH {
            let kelebihan = self.riwayat_patch.len() - MAKS_RIWAYAT_PATCH;
            self.riwayat_patch.drain(..kelebihan);
        }
        Ok(self.version)
    }

    /// Bentuk teks tersimpan: field berawalan panjang byte
    /// (`<panjang>:<isi>`) supaya nama berisi pemisah/baris
    /// baru tidak bisa menggeser field lain. Satu baris.
    pub fn ke_teks(&self) -> String {
        fn field(out: &mut String, nilai: &str) {
            out.push_str(&format!("{}:{}", nilai.len(), nilai));
        }
        let mut out = String::from("semar-skill-sembuh-v1");
        field(&mut out, &self.name);
        field(&mut out, &self.version.to_string());
        field(&mut out, &self.keyakinan_milli.to_string());
        field(&mut out, &self.sukses_terverifikasi.to_string());
        field(&mut out, &self.gagal_terverifikasi.to_string());
        field(&mut out, &self.gagal_beruntun.to_string());
        field(&mut out, if self.promoted { "1" } else { "0" });
        field(&mut out, &self.diperbarui_pada.to_string());
        field(&mut out, &self.langkah.len().to_string());
        for s in &self.langkah {
            field(&mut out, &s.app);
            field(&mut out, &s.element_id);
            field(&mut out, s.role.key());
            field(&mut out, &s.name);
            field(
                &mut out,
                &s.bounds
                    .map(|b| format!("{},{},{}x{}", b.x, b.y, b.width, b.height))
                    .unwrap_or_else(|| "-".to_string()),
            );
        }
        field(&mut out, &self.riwayat_patch.len().to_string());
        for c in &self.riwayat_patch {
            field(&mut out, &c.versi_baru.to_string());
            field(&mut out, &c.indeks_langkah.to_string());
            field(&mut out, &c.skor_milli.to_string());
            field(&mut out, &c.margin_milli.to_string());
            field(&mut out, &c.pada.to_string());
        }
        out
    }

    /// Urai bentuk teks `ke_teks` dengan batas keras di
    /// setiap field; sisa byte sesudah field terakhir
    /// ditolak, angka di luar jangkauan ditolak.
    pub fn dari_teks(teks: &str) -> Result<Self, String> {
        if teks.len() > MAKS_TEKS_SKILL_BYTES {
            return Err("teks skill melebihi batas ukuran".to_string());
        }
        let sisa = teks
            .strip_prefix("semar-skill-sembuh-v1")
            .ok_or_else(|| "kepala teks skill tidak dikenal".to_string())?;
        let mut pembaca = PembacaField { sisa };
        let name = pembaca.field()?.to_string();
        let version: u32 = pembaca.angka()?;
        let keyakinan_milli: u16 = pembaca.angka()?;
        if version == 0 || keyakinan_milli > 1000 {
            return Err("versi/keyakinan skill di luar jangkauan".to_string());
        }
        let sukses_terverifikasi: u32 = pembaca.angka()?;
        let gagal_terverifikasi: u32 = pembaca.angka()?;
        let gagal_beruntun: u32 = pembaca.angka()?;
        let promoted = match pembaca.field()? {
            "0" => false,
            "1" => true,
            _ => return Err("penanda promosi skill tidak sah".to_string()),
        };
        let diperbarui_pada: i64 = pembaca.angka()?;
        let jumlah_langkah: usize = pembaca.angka()?;
        if jumlah_langkah == 0 || jumlah_langkah > MAKS_LANGKAH_SKILL {
            return Err("jumlah langkah skill di luar jangkauan".to_string());
        }
        let mut langkah = Vec::with_capacity(jumlah_langkah);
        for _ in 0..jumlah_langkah {
            let app = pembaca.field()?.to_string();
            let element_id = pembaca.field()?.to_string();
            let role = ElementRole::parse(pembaca.field()?)
                .ok_or_else(|| "peran selector skill tidak dikenal".to_string())?;
            let nama = pembaca.field()?.to_string();
            let batas_teks = pembaca.field()?;
            let bounds = if batas_teks == "-" {
                None
            } else {
                let (xy, wh) = batas_teks
                    .split_once(',')
                    .and_then(|(x, sisa)| sisa.split_once(',').map(|(y, wh)| ((x, y), wh)))
                    .ok_or_else(|| "batas selector skill rusak".to_string())?;
                let (w, h) = wh
                    .split_once('x')
                    .ok_or_else(|| "batas selector skill rusak".to_string())?;
                let parse = |t: &str| {
                    t.parse::<i64>()
                        .map_err(|_| "batas selector skill rusak".to_string())
                };
                let (x, y, w, h) = (parse(xy.0)?, parse(xy.1)?, parse(w)?, parse(h)?);
                Some(
                    Bounds::new(
                        i32::try_from(x).map_err(|_| "batas selector di luar jangkauan")?,
                        i32::try_from(y).map_err(|_| "batas selector di luar jangkauan")?,
                        u32::try_from(w).map_err(|_| "batas selector di luar jangkauan")?,
                        u32::try_from(h).map_err(|_| "batas selector di luar jangkauan")?,
                    )
                    .ok_or_else(|| "batas selector skill tidak sah".to_string())?,
                )
            };
            langkah.push(Selector {
                app,
                element_id,
                role,
                name: nama,
                bounds,
            });
        }
        let jumlah_riwayat: usize = pembaca.angka()?;
        if jumlah_riwayat > MAKS_RIWAYAT_PATCH {
            return Err("riwayat patch skill melebihi batas".to_string());
        }
        let mut riwayat_patch = Vec::with_capacity(jumlah_riwayat);
        for _ in 0..jumlah_riwayat {
            riwayat_patch.push(CatatanPatch {
                versi_baru: pembaca.angka()?,
                indeks_langkah: pembaca.angka()?,
                skor_milli: pembaca.angka()?,
                margin_milli: pembaca.angka()?,
                pada: pembaca.angka()?,
            });
        }
        if !pembaca.sisa.is_empty() {
            return Err("sisa byte sesudah teks skill; ditolak".to_string());
        }
        let mut skill = Self::baru(&name, langkah, diperbarui_pada)?;
        skill.version = version;
        skill.keyakinan_milli = keyakinan_milli;
        skill.sukses_terverifikasi = sukses_terverifikasi;
        skill.gagal_terverifikasi = gagal_terverifikasi;
        skill.gagal_beruntun = gagal_beruntun;
        skill.promoted = promoted;
        skill.riwayat_patch = riwayat_patch;
        Ok(skill)
    }
}

struct PembacaField<'a> {
    sisa: &'a str,
}

impl<'a> PembacaField<'a> {
    fn field(&mut self) -> Result<&'a str, String> {
        let (panjang, rest) = self
            .sisa
            .split_once(':')
            .ok_or_else(|| "field teks skill tanpa panjang".to_string())?;
        if panjang.is_empty() || panjang.len() > 6 || !panjang.bytes().all(|b| b.is_ascii_digit()) {
            return Err("panjang field teks skill tidak sah".to_string());
        }
        let panjang: usize = panjang
            .parse()
            .map_err(|_| "panjang field teks skill tidak sah".to_string())?;
        if rest.len() < panjang {
            return Err("field teks skill terpotong".to_string());
        }
        // Batas byte wajib batas karakter: teks rusak yang
        // membelah UTF-8 ditolak, bukan dipotong paksa.
        if !rest.is_char_boundary(panjang) {
            return Err("field teks skill membelah karakter".to_string());
        }
        let (isi, sisa) = rest.split_at(panjang);
        self.sisa = sisa;
        Ok(isi)
    }

    fn angka<T: std::str::FromStr>(&mut self) -> Result<T, String> {
        self.field()?
            .parse::<T>()
            .map_err(|_| "angka teks skill tidak sah".to_string())
    }
}

/// Peluruhan paruh-waktu murni: tiap paruh-waktu penuh
/// membagi dua, sisa umur menginterpolasi linear menuju
/// paruh berikutnya. Deterministik, tanpa float.
pub fn keyakinan_menurun(keyakinan_milli: u16, umur_detik: i64) -> u16 {
    if umur_detik <= 0 || keyakinan_milli == 0 {
        return keyakinan_milli.min(1000);
    }
    let paruh_penuh = umur_detik / PARUH_WAKTU_KEYAKINAN_DETIK;
    if paruh_penuh >= 16 {
        return 0;
    }
    let mut nilai = u32::from(keyakinan_milli.min(1000));
    for _ in 0..paruh_penuh {
        nilai /= 2;
    }
    let sisa = umur_detik % PARUH_WAKTU_KEYAKINAN_DETIK;
    // Interpolasi menuju nilai/2 sepanjang paruh berjalan.
    let turun = (u64::from(nilai / 2) * sisa as u64 / PARUH_WAKTU_KEYAKINAN_DETIK as u64) as u32;
    nilai.saturating_sub(turun).min(1000) as u16
}

// ----------------------------------------------------------------
// Desktop virtual: probe jujur, tanpa berpindah desktop
// ----------------------------------------------------------------

/// Hasil probe desktop virtual satu jendela.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct KemampuanDesktopVirtual {
    /// Antarmuka desktop virtual tersedia di sistem ini.
    pub tersedia: bool,
    /// `Some(true)` jendela di desktop aktif, `Some(false)`
    /// di desktop lain, `None` tidak terbaca.
    pub di_desktop_aktif: Option<bool>,
    /// Id desktop jendela (GUID teks), bila terbaca.
    pub id_desktop: Option<String>,
    pub catatan: String,
}

/// Putusan worker untuk satu jendela berdasarkan probe.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum KeputusanWorker {
    /// Jendela di desktop aktif: pola dulu, SendInput
    /// cadangan terakhir tetap boleh direncanakan.
    DesktopAktif,
    /// Jendela di desktop lain: hanya pola semantik di
    /// tempat; SendInput dilarang (mendarat di desktop
    /// aktif, jendela yang salah) dan berpindah desktop
    /// tidak dilakukan.
    DesktopLainPolaSaja,
    /// Probe tidak tersedia/tidak terbaca: perlakukan
    /// seperti desktop lain (pola saja) sampai terbukti
    /// sebaliknya.
    TidakDiketahuiPolaSaja,
}

pub fn keputusan_worker(kemampuan: &KemampuanDesktopVirtual) -> KeputusanWorker {
    match (kemampuan.tersedia, kemampuan.di_desktop_aktif) {
        (true, Some(true)) => KeputusanWorker::DesktopAktif,
        (true, Some(false)) => KeputusanWorker::DesktopLainPolaSaja,
        _ => KeputusanWorker::TidakDiketahuiPolaSaja,
    }
}

impl KeputusanWorker {
    /// Apakah SendInput boleh masuk rencana untuk jendela ini.
    pub fn send_input_boleh(&self) -> bool {
        matches!(self, KeputusanWorker::DesktopAktif)
    }
}

/// Urai id jendela bentuk `hwnd:<desimal>` dari snapshot
/// UIA menjadi handle mentah. Bentuk lain ditolak.
pub fn hwnd_dari_id_jendela(id: &str) -> Result<usize, String> {
    let angka = id
        .strip_prefix("hwnd:")
        .ok_or_else(|| format!("id jendela {id:?} bukan bentuk hwnd:<angka>"))?;
    if angka.is_empty() || !angka.bytes().all(|b| b.is_ascii_digit()) {
        return Err(format!("id jendela {id:?} bukan bentuk hwnd:<angka>"));
    }
    let hwnd: usize = angka
        .parse()
        .map_err(|_| format!("id jendela {id:?} di luar jangkauan"))?;
    if hwnd == 0 {
        return Err("hwnd nol bukan jendela".to_string());
    }
    Ok(hwnd)
}

/// Probe desktop virtual jendela `hwnd`. Di luar Windows
/// gagal jujur; di Windows membaca lewat
/// IVirtualDesktopManager di thread pekerja berbatas waktu.
#[cfg(not(windows))]
pub fn periksa_desktop_virtual(_hwnd: usize) -> Result<KemampuanDesktopVirtual, String> {
    Err(
        "desktop virtual Windows tidak tersedia di platform ini; worker pola-saja yang berlaku"
            .to_string(),
    )
}

#[cfg(windows)]
pub fn periksa_desktop_virtual(hwnd: usize) -> Result<KemampuanDesktopVirtual, String> {
    windows_impl::periksa(hwnd)
}

#[cfg(windows)]
mod windows_impl {
    use super::KemampuanDesktopVirtual;
    use std::ffi::c_void;
    use std::sync::atomic::{AtomicUsize, Ordering};
    use std::sync::mpsc;
    use std::time::Duration;

    type HResult = i32;
    const S_OK: HResult = 0;
    const S_FALSE: HResult = 1;
    const RPC_E_CHANGED_MODE: HResult = 0x8001_0106u32 as i32;
    const COINIT_MULTITHREADED: u32 = 0x0;
    const CLSCTX_INPROC_SERVER: u32 = 0x1;

    #[repr(C)]
    #[derive(Clone, Copy, PartialEq, Eq)]
    struct Guid {
        data1: u32,
        data2: u16,
        data3: u16,
        data4: [u8; 8],
    }

    // CLSID_VirtualDesktopManager
    // {AA509086-5CA9-4C25-8F95-589D3C07B48A}
    const CLSID_VIRTUAL_DESKTOP_MANAGER: Guid = Guid {
        data1: 0xAA50_9086,
        data2: 0x5CA9,
        data3: 0x4C25,
        data4: [0x8F, 0x95, 0x58, 0x9D, 0x3C, 0x07, 0xB4, 0x8A],
    };
    // IID_IVirtualDesktopManager
    // {A5CD92FF-29BE-454C-8D04-D82879FB3F1B}
    const IID_VIRTUAL_DESKTOP_MANAGER: Guid = Guid {
        data1: 0xA5CD_92FF,
        data2: 0x29BE,
        data3: 0x454C,
        data4: [0x8D, 0x04, 0xD8, 0x28, 0x79, 0xFB, 0x3F, 0x1B],
    };

    const _: () = assert!(std::mem::size_of::<Guid>() == 16);
    const _: () = assert!(std::mem::align_of::<Guid>() == 4);

    #[repr(C)]
    struct ComObject {
        vtable: *const *const c_void,
    }

    struct ComPtr(*mut ComObject);

    impl Drop for ComPtr {
        fn drop(&mut self) {
            if self.0.is_null() {
                return;
            }
            // SAFETY: penunjuk ini referensi COM milik kita
            // yang belum di-Release; slot 2 adalah
            // IUnknown::Release. Dijalankan di thread pekerja
            // apartment yang sama dengan perolehannya.
            #[allow(unsafe_code)]
            unsafe {
                let release: extern "system" fn(*mut ComObject) -> u32 =
                    std::mem::transmute(slot(self.0, 2));
                release(self.0);
            }
        }
    }

    /// Baca slot vtable ke-`index`.
    ///
    /// # Safety (internal)
    /// `object` wajib antarmuka COM hidup milik pemanggil
    /// dan `index` di dalam vtable antarmuka itu.
    fn slot(object: *mut ComObject, index: usize) -> *const c_void {
        // SAFETY: pemanggil menjamin object antarmuka COM
        // hidup dan index slot sah; aritmetika penunjuk
        // membaca tepat slot itu.
        #[allow(unsafe_code)]
        unsafe {
            (*object).vtable.add(index).read()
        }
    }

    #[link(name = "ole32")]
    extern "system" {
        fn CoInitializeEx(reserved: *mut c_void, coinit: u32) -> HResult;
        fn CoUninitialize();
        fn CoCreateInstance(
            clsid: *const Guid,
            outer: *mut c_void,
            clsctx: u32,
            iid: *const Guid,
            object: *mut *mut c_void,
        ) -> HResult;
    }

    #[link(name = "user32")]
    extern "system" {
        fn IsWindow(window: *mut c_void) -> i32;
    }

    // Pekerja macet di provider shell tidak boleh menumpuk:
    // slot diklaim atomik dan dilepas Drop penjaga tepat
    // sekali, pola yang sama dengan pekerja UIA.
    static WORKER_SLOTS: AtomicUsize = AtomicUsize::new(0);
    const MAX_WORKER_SLOTS: usize = 2;

    struct SlotGuard;

    impl Drop for SlotGuard {
        fn drop(&mut self) {
            WORKER_SLOTS.fetch_sub(1, Ordering::SeqCst);
        }
    }

    pub fn periksa(hwnd: usize) -> Result<KemampuanDesktopVirtual, String> {
        if hwnd == 0 {
            return Err("hwnd nol bukan jendela".to_string());
        }
        let mut slots = WORKER_SLOTS.load(Ordering::SeqCst);
        let claimed = loop {
            if slots >= MAX_WORKER_SLOTS {
                break false;
            }
            match WORKER_SLOTS.compare_exchange_weak(
                slots,
                slots + 1,
                Ordering::SeqCst,
                Ordering::SeqCst,
            ) {
                Ok(_) => break true,
                Err(actual) => slots = actual,
            }
        };
        if !claimed {
            return Err(
                "terlalu banyak probe desktop virtual berjalan/macet; menolak jujur".to_string(),
            );
        }
        let guard = SlotGuard;
        let (sender, receiver) = mpsc::channel();
        std::thread::spawn(move || {
            let _guard = guard;
            let _ = sender.send(periksa_di_apartment(hwnd));
        });
        match receiver.recv_timeout(Duration::from_millis(5_000)) {
            Ok(result) => result,
            Err(mpsc::RecvTimeoutError::Timeout) => Err(
                "probe desktop virtual melewati batas tunggu 5 detik; keadaan tidak diketahui"
                    .to_string(),
            ),
            Err(mpsc::RecvTimeoutError::Disconnected) => {
                Err("pekerja probe desktop virtual berhenti tanpa hasil".to_string())
            }
        }
    }

    fn periksa_di_apartment(hwnd: usize) -> Result<KemampuanDesktopVirtual, String> {
        // SAFETY: thread pekerja baru belum menginisialisasi
        // COM; reserved null + model multithreaded sah.
        // CoUninitialize berpasangan di bawah hanya bila
        // inisialisasi milik kita.
        #[allow(unsafe_code)]
        let hr = unsafe { CoInitializeEx(std::ptr::null_mut(), COINIT_MULTITHREADED) };
        if hr == RPC_E_CHANGED_MODE {
            return periksa_terhubung(hwnd);
        }
        if hr != S_OK && hr != S_FALSE {
            return Err(format!(
                "CoInitializeEx probe desktop virtual gagal (HRESULT 0x{:08X})",
                hr as u32
            ));
        }
        let result = periksa_terhubung(hwnd);
        // SAFETY: berpasangan dengan CoInitializeEx sukses di
        // thread ini; semua ComPtr sudah jatuh di dalam
        // periksa_terhubung.
        #[allow(unsafe_code)]
        unsafe {
            CoUninitialize();
        }
        result
    }

    fn periksa_terhubung(hwnd: usize) -> Result<KemampuanDesktopVirtual, String> {
        let window = hwnd as *mut c_void;
        // SAFETY: hwnd dari id snapshot; IsWindow hanya
        // menilai handle itu, aman untuk handle basi.
        #[allow(unsafe_code)]
        let is_window = unsafe { IsWindow(window) };
        if is_window == 0 {
            return Err("jendela probe desktop virtual bukan jendela sah".to_string());
        }
        let mut raw: *mut c_void = std::ptr::null_mut();
        // SAFETY: CLSID/IID konstanta GUID 16 byte berumur
        // statis, outer null tanpa agregasi, raw tempat
        // tulis penunjuk antarmuka.
        #[allow(unsafe_code)]
        let hr = unsafe {
            CoCreateInstance(
                &CLSID_VIRTUAL_DESKTOP_MANAGER,
                std::ptr::null_mut(),
                CLSCTX_INPROC_SERVER,
                &IID_VIRTUAL_DESKTOP_MANAGER,
                &mut raw,
            )
        };
        if hr < 0 || raw.is_null() {
            if !raw.is_null() {
                let _ = ComPtr(raw as *mut ComObject);
            }
            // Windows lama/tanpa desktop virtual: tersedia
            // = false adalah jawaban jujur, bukan galat keras.
            return Ok(KemampuanDesktopVirtual {
                tersedia: false,
                di_desktop_aktif: None,
                id_desktop: None,
                catatan: format!(
                    "IVirtualDesktopManager tidak tersedia (HRESULT 0x{:08X}); worker pola-saja",
                    hr as u32
                ),
            });
        }
        let manager = ComPtr(raw as *mut ComObject);
        // Slot 3 IsWindowOnCurrentVirtualDesktop(HWND, BOOL*),
        // slot 4 GetWindowDesktopId(HWND, GUID*) per header
        // publik IVirtualDesktopManager. Slot 5
        // MoveWindowToDesktop sengaja tidak pernah dipanggil.
        let mut di_aktif: i32 = 0;
        // SAFETY: manager antarmuka hidup milik kita, window
        // jendela sah, di_aktif tempat tulis BOOL.
        #[allow(unsafe_code)]
        let hr_aktif = unsafe {
            let function: extern "system" fn(*mut ComObject, *mut c_void, *mut i32) -> HResult =
                std::mem::transmute(slot(manager.0, 3));
            function(manager.0, window, &mut di_aktif)
        };
        let mut guid = Guid {
            data1: 0,
            data2: 0,
            data3: 0,
            data4: [0; 8],
        };
        // SAFETY: manager hidup, window sah, guid tempat
        // tulis GUID 16 byte yang hidup selama panggilan.
        #[allow(unsafe_code)]
        let hr_id = unsafe {
            let function: extern "system" fn(*mut ComObject, *mut c_void, *mut Guid) -> HResult =
                std::mem::transmute(slot(manager.0, 4));
            function(manager.0, window, &mut guid)
        };
        let di_desktop_aktif = (hr_aktif >= 0).then_some(di_aktif != 0);
        let id_desktop = (hr_id >= 0 && guid.data1 != 0).then(|| {
            format!(
                "{{{:08X}-{:04X}-{:04X}-{:02X}{:02X}-{:02X}{:02X}{:02X}{:02X}{:02X}{:02X}}}",
                guid.data1,
                guid.data2,
                guid.data3,
                guid.data4[0],
                guid.data4[1],
                guid.data4[2],
                guid.data4[3],
                guid.data4[4],
                guid.data4[5],
                guid.data4[6],
                guid.data4[7]
            )
        });
        Ok(KemampuanDesktopVirtual {
            tersedia: true,
            di_desktop_aktif,
            id_desktop,
            catatan: match di_desktop_aktif {
                Some(true) => "jendela di desktop aktif".to_string(),
                Some(false) => {
                    "jendela di desktop virtual lain; pola semantik di tempat, tanpa berpindah desktop"
                        .to_string()
                }
                None => "keadaan desktop jendela tidak terbaca; pola-saja".to_string(),
            },
        })
    }
}

// ----------------------------------------------------------------
// Persistensi SkillSembuh lokal
// ----------------------------------------------------------------

/// Batas jumlah skill sembuh tersimpan.
pub const MAKS_SKILL_SEMBUH: usize = 64;
/// Batas byte berkas toko skill sembuh.
pub const MAKS_BERKAS_SKILL_SEMBUH_BYTES: u64 = 4 * 1024 * 1024;

/// Toko lokal skill sembuh: satu baris `ke_teks` per skill
/// di berkas sandbox pemilik. Tulis atomik (tmp unik +
/// rename + sync), baca berbatas dan baris rusak dilewati
/// (tidak pernah mengarang skill dari baris cacat), nama
/// dobel diganti yang terbaru. Isi skill sendiri sudah
/// menolak pola rahasia di `SkillSembuh::baru`/`dari_teks`.
pub struct TokoSkillSembuh {
    pub path: std::path::PathBuf,
}

impl TokoSkillSembuh {
    pub fn baru(dir: &std::path::Path) -> Self {
        Self {
            path: dir.join("skill-sembuh.txt"),
        }
    }

    pub fn daftar(&self) -> Vec<SkillSembuh> {
        let Ok(meta) = std::fs::metadata(&self.path) else {
            return Vec::new();
        };
        if meta.len() > MAKS_BERKAS_SKILL_SEMBUH_BYTES {
            return Vec::new();
        }
        let Ok(teks) = std::fs::read_to_string(&self.path) else {
            return Vec::new();
        };
        let mut out: Vec<SkillSembuh> = Vec::new();
        for baris in teks.lines() {
            if out.len() >= MAKS_SKILL_SEMBUH {
                break;
            }
            if let Ok(skill) = SkillSembuh::dari_teks(baris.trim()) {
                out.retain(|s| !s.name.eq_ignore_ascii_case(&skill.name));
                out.push(skill);
            }
        }
        out
    }

    pub fn simpan(&self, skill: &SkillSembuh) -> Result<(), String> {
        // Validasi ulang lewat bentuk teks: skill yang tidak
        // lolos dari_teks tidak pernah ditulis.
        SkillSembuh::dari_teks(&skill.ke_teks())?;
        let mut semua = self.daftar();
        semua.retain(|s| !s.name.eq_ignore_ascii_case(&skill.name));
        if semua.len() >= MAKS_SKILL_SEMBUH {
            return Err(format!(
                "toko skill sembuh penuh ({MAKS_SKILL_SEMBUH}); hapus yang lama dulu"
            ));
        }
        semua.push(skill.clone());
        self.tulis_semua(&semua)
    }

    pub fn hapus(&self, nama: &str) -> Result<bool, String> {
        let mut semua = self.daftar();
        let sebelum = semua.len();
        semua.retain(|s| !s.name.eq_ignore_ascii_case(nama));
        if semua.len() == sebelum {
            return Ok(false);
        }
        self.tulis_semua(&semua)?;
        Ok(true)
    }

    fn tulis_semua(&self, semua: &[SkillSembuh]) -> Result<(), String> {
        if let Some(induk) = self.path.parent() {
            std::fs::create_dir_all(induk)
                .map_err(|e| format!("buat folder skill sembuh gagal: {e}"))?;
        }
        let mut teks = String::new();
        for skill in semua {
            teks.push_str(&skill.ke_teks());
            teks.push('\n');
        }
        if teks.len() as u64 > MAKS_BERKAS_SKILL_SEMBUH_BYTES {
            return Err("berkas skill sembuh melewati batas ukuran; batal".to_string());
        }
        // Nama tmp unik dari counter atomik monotonik (bukan
        // jam dinding): dua tulis bersamaan dalam proses yang
        // sama tidak pernah berebut nama yang sama, dan jam
        // yang mundur tidak mengulang nama lama.
        static URUTAN_TMP: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);
        let urutan = URUTAN_TMP.fetch_add(1, std::sync::atomic::Ordering::SeqCst);
        let tmp = self
            .path
            .with_extension(format!("tmp-{}-{urutan}", std::process::id()));
        let hasil = (|| -> Result<(), String> {
            use std::io::Write;
            // create_new: tmp yang sudah ada (termasuk symlink
            // titipan) tidak pernah ditulisi tembus. Di Unix
            // tmp lahir 0600 supaya isi skill tidak terbaca
            // pengguna lain selama jendela tulis+rename, dan
            // berkas hasil rename mewarisi mode itu.
            let mut opsi = std::fs::OpenOptions::new();
            opsi.write(true).create_new(true);
            #[cfg(unix)]
            {
                use std::os::unix::fs::OpenOptionsExt;
                opsi.mode(0o600);
            }
            let mut berkas = opsi
                .open(&tmp)
                .map_err(|e| format!("buat berkas sementara skill sembuh gagal: {e}"))?;
            berkas
                .write_all(teks.as_bytes())
                .and_then(|_| berkas.sync_all())
                .map_err(|e| format!("tulis skill sembuh gagal: {e}"))?;
            drop(berkas);
            std::fs::rename(&tmp, &self.path)
                .map_err(|e| format!("pasang berkas skill sembuh gagal: {e}"))
        })();
        if hasil.is_err() {
            let _ = std::fs::remove_file(&tmp);
        }
        hasil
    }
}
