//! Kontrol desktop: keyboard, mouse, aplikasi, dan pengaturan.
//!
//! Semua aksi desktop melewati klasifikasi risiko yang sama dengan
//! aksi lain: yang mengubah keadaan (mengetik, menekan tombol, klik,
//! menutup aplikasi) langsung jalan tanpa izin; yang sepele (menggerakkan
//! kursor, fokus aplikasi, gulir, volume, membuka pengaturan)
//! langsung jalan. Backend sistem tidak pernah memakai shell:
//! Windows memakai SendInput sesudah pengenal jendela foreground
//! (proses, kelas, anak berfokus, integritas) meloloskan penerima,
//! Linux memakai xdotool/pactl sebagai
//! proses langsung dengan argumen tetap, macOS memakai osascript
//! dengan skrip tetap (teks pengguna tidak pernah masuk skrip).
//!
//! Keadaan desktop juga bisa dibaca: daftar jendela, jendela aktif,
//! elemen aksesibilitas, keadaan volume, dan tangkapan layar. Semua
//! pembacaan bawaan bersifat menolak (fail-closed): backend yang
//! tidak bisa membaca keadaan mengembalikan galat jelas, tidak pernah
//! mengarang snapshot. Di Linux/X11 jendela dibaca lewat xdotool +
//! xprop, volume lewat pactl, tangkapan layar lewat `import`
//! (ImageMagick) — semuanya program absolut tanpa shell. Elemen
//! aksesibilitas dibaca backend nyata: UI Automation (COM FFI)
//! di Windows atas jendela foreground, AT-SPI lewat soket D-Bus
//! manual nol dependensi di Linux. Bus/provider yang tidak ada
//! gagal jujur terstruktur, tidak pernah daftar karangan.
//!
//! Pilar fokus-bebas (v0.9.4, logika di `sembuh`): aktivasi
//! dan ketik elemen dicoba lewat pola aksesibilitas semantik
//! (Invoke/SelectionItem/Toggle/Value) sebelum input sintetis
//! apa pun; varian `*_tanpa_fokus` tidak pernah jatuh ke
//! SendInput dan melaporkan jalur yang benar-benar dipakai.
//! Selector yang gagal diperbaiki dari snapshot segar + tanda
//! Set-of-Marks lewat `sembuhkan_selector`, dan keadaan
//! desktop virtual jendela dibaca apa adanya tanpa pernah
//! berpindah desktop atau memindahkan jendela.

use crate::catalog::RadioTarget;

/// Penanda `dwExtraInfo` input sintetis SEMAR (SendInput):
/// pengawas kill-switch pilot mengenali input milik sendiri
/// persis dari penanda ini, bukan hanya flag injected OS.
pub const PENANDA_INPUT_SEMAR: usize = 0x5345_4D41; // "SEMA"

/// Posisi kursor yang sedang dituju gerakan sintetis SEMAR
/// (SetCursorPos bertahap belum tentu terflag injected di
/// hook mouse): pengawas kill-switch mengabaikan gerak yang
/// berada dalam toleransi posisi ini selama jendelanya hidup.
/// (x, y) dikemas satu AtomicU64 supaya hook mouse tidak
/// pernah membaca pasangan torn (X baru, Y lama).
static KURSOR_DIHARAPKAN_XY: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);
static KURSOR_DIHARAPKAN_SAMPAI_MS: std::sync::atomic::AtomicU64 =
    std::sync::atomic::AtomicU64::new(0);

fn sekarang_ms() -> u64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_millis() as u64)
        .unwrap_or(0)
}

/// Catat tujuan gerakan kursor sintetis SEMAR (jendela 750 ms,
/// diperbarui tiap langkah gerakan halus).
pub fn catat_posisi_kursor_diharapkan(x: i32, y: i32) {
    use std::sync::atomic::Ordering::SeqCst;
    let kemas = (u64::from(x as u32) << 32) | u64::from(y as u32);
    KURSOR_DIHARAPKAN_XY.store(kemas, SeqCst);
    KURSOR_DIHARAPKAN_SAMPAI_MS.store(sekarang_ms().saturating_add(750), SeqCst);
}

/// Tujuan gerakan sintetis yang jendelanya masih hidup.
pub fn posisi_kursor_diharapkan() -> Option<(i32, i32)> {
    use std::sync::atomic::Ordering::SeqCst;
    if sekarang_ms() > KURSOR_DIHARAPKAN_SAMPAI_MS.load(SeqCst) {
        return None;
    }
    let kemas = KURSOR_DIHARAPKAN_XY.load(SeqCst);
    Some(((kemas >> 32) as u32 as i32, kemas as u32 as i32))
}
use crate::desktop_state::{ElementIdentity, ElementSnapshot, VolumeStatus, WindowSnapshot};
use crate::grounding::GroundingElement;

/// Generasi berhenti darurat: naik setiap `abort()`. Pekerja
/// latar (UIA) menangkap token generasi saat pekerjaan
/// dimulai dan mengeceknya tepat sebelum aksi yang tidak
/// bisa ditarik (Invoke/Select/Toggle/SetValue/SendInput):
/// boolean abort saja tidak cukup karena `resume()` sesudah
/// abort akan menghidupkan lagi pekerjaan lama yang belum
/// sempat jalan. Token lama tidak pernah sah lagi.
static GENERASI_DARURAT: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);

/// Token generasi darurat sekarang, ditangkap sebelum
/// pekerjaan yang aksinya wajib gugur bila berhenti darurat
/// ditekan di tengah jalan.
pub fn token_berhenti_darurat() -> u64 {
    GENERASI_DARURAT.load(std::sync::atomic::Ordering::SeqCst)
}

/// Gagal bila berhenti darurat pernah ditekan sesudah token
/// ditangkap, atau keadaan darurat masih aktif sekarang.
pub fn cek_token_berhenti_darurat(token: u64) -> Result<(), String> {
    if token != token_berhenti_darurat() || ABORT.load(std::sync::atomic::Ordering::SeqCst) {
        return Err(
            "dihentikan darurat sebelum aksi dijalankan; aksi dibatalkan".to_string(),
        );
    }
    Ok(())
}

/// Catat berhenti darurat: generasi naik (token pekerjaan
/// lama gugur permanen) dan flag abort menyala.
fn catat_berhenti_darurat() {
    GENERASI_DARURAT.fetch_add(1, std::sync::atomic::Ordering::SeqCst);
    ABORT.store(true, std::sync::atomic::Ordering::SeqCst);
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MouseButton {
    Left,
    Right,
    Middle,
}

impl MouseButton {
    /// Kode tombol xdotool/X11: kiri 1, tengah 2, kanan 3.
    /// Klik tengah didukung backend, bukan ditolak.
    pub fn kode_x11(&self) -> &'static str {
        match self {
            MouseButton::Left => "1",
            MouseButton::Middle => "2",
            MouseButton::Right => "3",
        }
    }

    pub fn label(&self) -> &'static str {
        match self {
            MouseButton::Left => "kiri",
            MouseButton::Right => "kanan",
            MouseButton::Middle => "tengah",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum VolumeAction {
    Up,
    Down,
    Mute,
    Unmute,
    MuteToggle,
}

impl VolumeAction {
    pub fn label(&self) -> &'static str {
        match self {
            VolumeAction::Up => "naik",
            VolumeAction::Down => "turun",
            VolumeAction::Mute => "bisu",
            VolumeAction::Unmute => "nyala",
            VolumeAction::MuteToggle => "bisu/nyala",
        }
    }
}

/// Keadaan volume dua kanal (0..=65535 per kanal) + bisu
/// terpisah bila backend bisa membacanya (`None` = backend
/// tidak punya bisu terpisah yang terbaca, mis. WinMM).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct KeadaanVolume {
    pub kiri: u16,
    pub kanan: u16,
    pub bisu_terpisah: Option<bool>,
}

impl KeadaanVolume {
    /// Persen yang dilaporkan: kanal terkeras, bukan
    /// rata-rata (rata-rata menyembunyikan kanal yang masih
    /// keras saat keseimbangan miring).
    pub fn persen(&self) -> u16 {
        let maks = u32::from(self.kiri.max(self.kanan));
        ((maks * 100 + 32767) / 65535) as u16
    }
    pub fn bisu(&self) -> bool {
        self.bisu_terpisah
            .unwrap_or(self.kiri == 0 && self.kanan == 0)
    }
}

/// Skala dua kanal ke persen sasaran sambil mempertahankan
/// rasio keseimbangan: kanal terkeras mendarat di sasaran,
/// kanal lain ikut sebanding. Dua kanal nol -> sama rata.
pub fn skala_kanal_volume(kiri: u16, kanan: u16, persen: u8) -> (u16, u16) {
    let target = (u32::from(persen.min(100)) * 65535 + 50) / 100;
    let maks = u32::from(kiri.max(kanan));
    if maks == 0 {
        return (target as u16, target as u16);
    }
    let skala = |v: u16| ((u32::from(v) * target + maks / 2) / maks).min(65535) as u16;
    (skala(kiri), skala(kanan))
}

/// Backend volume yang bisa diuji dengan backend palsu:
/// baca keadaan, tulis level dua kanal, atur bisu terpisah
/// (`Ok(false)` = tidak tersedia di backend ini).
pub trait BackendVolume {
    fn baca_volume(&mut self) -> Result<KeadaanVolume, String>;
    fn tulis_volume(&mut self, kiri: u16, kanan: u16) -> Result<(), String>;
    fn atur_bisu_terpisah(&mut self, _bisu: bool) -> Result<bool, String> {
        Ok(false)
    }
}

/// Toleransi verifikasi volume (persen): pembulatan kanal
/// dan langkah perangkat keras kecil ditoleransi, selisih
/// lebih dari ini berarti sasaran tidak tercapai.
pub const TOLERANSI_VOLUME_PERSEN: u16 = 2;

/// Persen volume sasaran wajib 0..=100. Di atas 100 ditolak
/// jujur, tidak dijepit diam-diam ke 100 (pactl bisa 150%
/// dan mengklaim 100% sesudahnya akan bohong).
pub fn validasi_persen_volume(percent: u8) -> Result<u8, String> {
    if percent > 100 {
        return Err(format!(
            "persen volume {percent} di atas 100; ditolak, tidak dijepit diam-diam"
        ));
    }
    Ok(percent)
}

/// Sasaran persen naik/turun dari persen terbaca sekarang.
pub fn sasaran_volume_persen(sekarang: u16, action: VolumeAction) -> u16 {
    match action {
        VolumeAction::Up => sekarang.saturating_add(5).min(100),
        VolumeAction::Down => sekarang.saturating_sub(5),
        _ => sekarang.min(100),
    }
}

/// Apakah persen terbaca sesudah aksi berada di sasaran
/// ±toleransi. Dipakai semua backend (palsu/WinMM/pactl/
/// macOS) supaya verifikasinya satu aturan.
pub fn volume_tercapai(terbaca: u16, sasaran: u16) -> bool {
    terbaca.abs_diff(sasaran) <= TOLERANSI_VOLUME_PERSEN
}

/// Jalankan satu aksi volume dengan verifikasi baca-balik
/// terhadap sasaran persis ±toleransi, bukan sekadar arah
/// berubah. `simpan` memegang level+keseimbangan sebelum
/// bisu: bisu menyimpan level lalu menolkan (atau memakai
/// bisu terpisah tanpa menyentuh level), nyala memulihkan
/// level tersimpan itu persis (bukan 30% tetap; 30% hanya
/// jalan terakhir bila dibisukan di luar SEMAR tanpa
/// simpanan). Turun TIDAK melepas bisu: menurunkan volume
/// saat bisu tetap bisu. Naik ke level terdengar melepas
/// bisu terpisah. Keadaan awal yang tidak terbaca adalah
/// galat sebelum aksi apa pun (tidak terverifikasi), dan
/// keadaan akhir di luar sasaran adalah galat jujur.
pub fn jalankan_volume<B: BackendVolume>(
    backend: &mut B,
    action: VolumeAction,
    simpan: &mut Option<(u16, u16)>,
) -> Result<KeadaanVolume, String> {
    let awal = backend.baca_volume().map_err(|e| {
        format!("volume sebelum aksi tidak terbaca, aksi tidak dijalankan agar tidak diklaim terverifikasi: {e}")
    })?;
    // Sasaran persen untuk verifikasi akhir; None = sasaran
    // dinilai dari keadaan bisu/level persis di bawah.
    let mut sasaran: Option<u16> = None;
    let mut level_pulih: Option<(u16, u16)> = None;
    match action {
        VolumeAction::Up | VolumeAction::Down => {
            let persen = sasaran_volume_persen(awal.persen(), action);
            sasaran = Some(persen);
            // Level nol karena bisu SEMAR: rasio keseimbangan
            // dari simpanan sebelum bisu, bukan diratakan.
            let (basis_kiri, basis_kanan) = if awal.kiri == 0 && awal.kanan == 0 {
                simpan.unwrap_or((0, 0))
            } else {
                (awal.kiri, awal.kanan)
            };
            let (kiri, kanan) = skala_kanal_volume(basis_kiri, basis_kanan, persen as u8);
            backend.tulis_volume(kiri, kanan)?;
            if action == VolumeAction::Up && persen > 0 {
                // Naik ke level terdengar melepas bisu
                // terpisah. Turun tidak pernah melepas bisu.
                let _ = backend.atur_bisu_terpisah(false)?;
            }
        }
        VolumeAction::Mute => {
            // Simpan level+keseimbangan sebelum apa pun
            // dinolkan/dibisukan, selama levelnya memang
            // terdengar; simpanan lama tidak ditimpa nol.
            if awal.kiri > 0 || awal.kanan > 0 {
                *simpan = Some((awal.kiri, awal.kanan));
            }
            if !backend.atur_bisu_terpisah(true)? {
                backend.tulis_volume(0, 0)?;
            }
        }
        VolumeAction::Unmute => {
            let _terpisah = backend.atur_bisu_terpisah(false)?;
            if awal.kiri == 0 && awal.kanan == 0 {
                let (kiri, kanan) = simpan
                    .take()
                    .unwrap_or_else(|| skala_kanal_volume(0, 0, 30));
                level_pulih = Some((kiri, kanan));
                backend.tulis_volume(kiri, kanan)?;
            }
        }
        VolumeAction::MuteToggle => {
            let kini_bisu = awal.bisu();
            return jalankan_volume(
                backend,
                if kini_bisu {
                    VolumeAction::Unmute
                } else {
                    VolumeAction::Mute
                },
                simpan,
            );
        }
    }
    let akhir = backend.baca_volume()?;
    let toleransi_kanal = 65535u32 / 50; // ±2 persen per kanal
    let cocok = match action {
        VolumeAction::Mute => akhir.bisu(),
        VolumeAction::Unmute => {
            !akhir.bisu()
                && akhir.persen() > 0
                && level_pulih.is_none_or(|(kiri, kanan)| {
                    u32::from(akhir.kiri).abs_diff(u32::from(kiri)) <= toleransi_kanal
                        && u32::from(akhir.kanan).abs_diff(u32::from(kanan)) <= toleransi_kanal
                })
        }
        VolumeAction::Up => {
            sasaran.is_some_and(|s| volume_tercapai(akhir.persen(), s))
                && (akhir.persen() == 0 || !akhir.bisu())
        }
        VolumeAction::Down => {
            sasaran.is_some_and(|s| volume_tercapai(akhir.persen(), s))
                // Bisu terpisah yang tadinya menyala wajib
                // tetap menyala sesudah turun.
                && (awal.bisu_terpisah != Some(true) || akhir.bisu_terpisah == Some(true))
        }
        VolumeAction::MuteToggle => unreachable!(),
    };
    if !cocok {
        return Err(format!(
            "volume {} tidak terverifikasi: terbaca {}%{} sesudah aksi{}",
            action.label(),
            akhir.persen(),
            if akhir.bisu() { " (bisu)" } else { "" },
            sasaran.map_or_else(String::new, |s| format!(" (sasaran {s}%)"))
        ));
    }
    Ok(akhir)
}

/// Persen tiap kanal dari keluaran `pactl get-sink-volume`
/// ("front-left: 32768 / 50% / ..., front-right: ... / 25%").
/// Hanya baris Volume pertama; baris balance tidak ikut.
pub fn persen_kanal_pactl(raw: &str) -> Vec<u16> {
    let baris = raw.lines().next().unwrap_or("");
    let mut out = Vec::new();
    let mut sisa = baris;
    while let Some(pos) = sisa.find('%') {
        let sebelum = &sisa[..pos];
        let angka: String = sebelum
            .chars()
            .rev()
            .take_while(|c| c.is_ascii_digit())
            .collect::<String>()
            .chars()
            .rev()
            .collect();
        if let Ok(n) = angka.parse::<u16>() {
            out.push(n.min(150));
        }
        sisa = &sisa[pos + 1..];
    }
    out
}

/// Aksi media pemutar aktif. Daftar tetap, bukan teks bebas.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MediaAction {
    Play,
    Pause,
    PlayPause,
    Next,
    Previous,
}

impl MediaAction {
    pub fn label(&self) -> &'static str {
        match self {
            MediaAction::Play => "putar",
            MediaAction::Pause => "jeda",
            MediaAction::PlayPause => "putar/jeda",
            MediaAction::Next => "lagu berikutnya",
            MediaAction::Previous => "lagu sebelumnya",
        }
    }
}

/// Keadaan baterai terbaca dari sistem.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct BatteryInfo {
    pub percent: u8,
    pub status: String,
}

/// Keadaan wifi terbaca dari sistem: SSID terhubung bila ada.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct WifiInfo {
    pub ssid: Option<String>,
}

/// Urai keluaran `netsh wlan show interfaces`: baris SSID
/// (bukan BSSID) adalah jaringan terhubung; tanpa baris SSID
/// berarti tidak terhubung.
pub fn parse_netsh_wifi_ssid(raw: &str) -> Option<Option<String>> {
    let mut ada_antarmuka = false;
    for line in raw.lines() {
        let Some((kunci, nilai)) = line.split_once(':') else {
            continue;
        };
        let kunci = kunci.trim().to_ascii_lowercase();
        if kunci == "name" || kunci == "state" || kunci == "ssid" {
            ada_antarmuka = true;
        }
        if kunci == "ssid" {
            let ssid = nilai.trim();
            if !ssid.is_empty() {
                return Some(Some(ssid.to_string()));
            }
        }
    }
    ada_antarmuka.then_some(None)
}

/// Urai keluaran `nmcli -t -f active,ssid dev wifi`: baris
/// `yes:<ssid>` adalah jaringan terhubung.
pub fn parse_nmcli_wifi_ssid(raw: &str) -> Option<String> {
    raw.lines().find_map(|line| {
        let ssid = line.strip_prefix("yes:")?.trim();
        (!ssid.is_empty()).then(|| ssid.to_string())
    })
}

/// Halaman pengaturan yang boleh dibuka. Daftar tetap, bukan teks bebas.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SettingsPage {
    General,
    Wifi,
    Bluetooth,
    Sound,
    Display,
    Battery,
    Privacy,
}

impl SettingsPage {
    pub fn label(&self) -> &'static str {
        match self {
            SettingsPage::General => "umum",
            SettingsPage::Wifi => "wifi",
            SettingsPage::Bluetooth => "bluetooth",
            SettingsPage::Sound => "suara",
            SettingsPage::Display => "tampilan",
            SettingsPage::Battery => "baterai",
            SettingsPage::Privacy => "privasi",
        }
    }

    pub fn parse(name: &str) -> Option<Self> {
        match name {
            "umum" | "general" | "" => Some(SettingsPage::General),
            "wifi" | "wi-fi" | "jaringan" | "network" => Some(SettingsPage::Wifi),
            "bluetooth" => Some(SettingsPage::Bluetooth),
            "suara" | "sound" | "audio" => Some(SettingsPage::Sound),
            "tampilan" | "display" | "layar" => Some(SettingsPage::Display),
            "baterai" | "battery" | "daya" => Some(SettingsPage::Battery),
            "privasi" | "privacy" => Some(SettingsPage::Privacy),
            _ => None,
        }
    }
}

/// Ikatan target klik berkoordinat dari resolusi: jendela
/// yang dimaksud pemanggil, bukan sekadar titik layar.
/// Semua field opsional; field yang terisi wajib cocok
/// persis dengan jendela di bawah penunjuk tepat sebelum
/// klik, field kosong tidak dinilai. Ikatan kosong sama
/// sekali berarti tanpa ikatan (klik koordinat biasa yang
/// tetap dijaga identitas jendela bawah penunjuknya stabil
/// antar-klik oleh backend).
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct IkatanTargetKlik {
    /// Id jendela backend: `hwnd:<angka>` Windows, id X11
    /// desimal/heksa Linux.
    pub window_id: Option<String>,
    pub process_id: Option<u32>,
    /// Citra proses penuh (path), dibandingkan tidak peka
    /// huruf besar/kecil dan pemisah path.
    pub process_image: Option<String>,
    /// Kelas/aplikasi jendela (WM_CLASS / kelas Windows).
    pub app: Option<String>,
}

impl IkatanTargetKlik {
    pub fn kosong(&self) -> bool {
        self.window_id.is_none()
            && self.process_id.is_none()
            && self.process_image.is_none()
            && self.app.is_none()
    }

    /// Apakah jendela teramati di bawah penunjuk adalah
    /// target terikat ini. Field terikat yang tidak terbaca
    /// di pengamatan berarti tidak cocok (fail-closed),
    /// bukan dianggap cocok.
    pub fn cocok(&self, teramati: &IkatanTargetKlik) -> bool {
        fn normal_id(raw: &str) -> String {
            let raw = raw.trim().to_ascii_lowercase();
            let angka = raw
                .strip_prefix("hwnd:")
                .or_else(|| raw.strip_prefix("0x"))
                .unwrap_or(&raw);
            u64::from_str_radix(angka, if raw.starts_with("0x") { 16 } else { 10 })
                .map(|n| n.to_string())
                .unwrap_or(raw)
        }
        fn normal_path(raw: &str) -> String {
            raw.trim().replace('/', "\\").to_ascii_lowercase()
        }
        if let Some(id) = &self.window_id {
            match &teramati.window_id {
                Some(teramati_id) if normal_id(id) == normal_id(teramati_id) => {}
                _ => return false,
            }
        }
        if let Some(pid) = self.process_id {
            if pid == 0 || teramati.process_id != Some(pid) {
                return false;
            }
        }
        if let Some(image) = &self.process_image {
            match &teramati.process_image {
                Some(teramati_image)
                    if !image.trim().is_empty()
                        && normal_path(image) == normal_path(teramati_image) => {}
                _ => return false,
            }
        }
        if let Some(app) = &self.app {
            match &teramati.app {
                Some(teramati_app)
                    if !app.trim().is_empty()
                        && app.trim().eq_ignore_ascii_case(teramati_app.trim()) => {}
                _ => return false,
            }
        }
        true
    }
}

/// Batas klik beruntun satu perintah. Nol bukan klik
/// (ditolak, tidak dibulatkan jadi satu) dan jumlah raksasa
/// ditolak sebelum kursor bergerak.
pub const MAKS_KLIK_BERUNTUN: u32 = 20;
/// Batas gulir satu perintah (klik roda).
pub const MAKS_GULIR_KLIK: i32 = 100;

pub fn validasi_jumlah_klik(count: u32) -> Result<u32, String> {
    if count == 0 {
        return Err("jumlah klik nol; tidak ada klik yang dijalankan".to_string());
    }
    if count > MAKS_KLIK_BERUNTUN {
        return Err(format!(
            "jumlah klik {count} melewati batas {MAKS_KLIK_BERUNTUN}; ditolak sebelum kursor bergerak"
        ));
    }
    Ok(count)
}

pub fn validasi_gulir(clicks: i32) -> Result<i32, String> {
    if clicks == 0 {
        return Err("gulir nol klik; tidak ada gulir yang dijalankan".to_string());
    }
    if clicks.unsigned_abs() > MAKS_GULIR_KLIK as u32 {
        return Err(format!(
            "gulir {clicks} klik melewati batas {MAKS_GULIR_KLIK}; ditolak"
        ));
    }
    Ok(clicks)
}

/// Urai keluaran AppleScript `get volume settings` macOS:
/// "output volume:50, input volume:75, alert volume:100,
/// output muted:false". `None` = tidak terbaca.
pub fn parse_volume_macos(raw: &str) -> Option<(u16, bool)> {
    let mut persen = None;
    let mut bisu = None;
    for bagian in raw.split(',') {
        let (kunci, nilai) = bagian.split_once(':')?;
        match kunci.trim() {
            "output volume" => {
                let n: u16 = nilai.trim().parse().ok()?;
                if n > 100 {
                    return None;
                }
                persen = Some(n);
            }
            "output muted" => {
                bisu = Some(match nilai.trim() {
                    "true" => true,
                    "false" => false,
                    _ => return None,
                });
            }
            _ => {}
        }
    }
    Some((persen?, bisu?))
}

/// Geometri monitor primer dari keluaran `xrandr --query`:
/// baris "HDMI-1 connected primary 1920x1080+0+0 ...".
/// Mengembalikan (x, y, lebar, tinggi). Tanpa baris primer
/// yang terbaca: `None`, pemanggil gagal jujur daripada
/// melabeli tangkapan semua monitor sebagai primer.
pub fn parse_xrandr_primer(raw: &str) -> Option<(i32, i32, u32, u32)> {
    for baris in raw.lines() {
        if !baris.contains(" connected primary ") {
            continue;
        }
        for token in baris.split_whitespace() {
            // Bentuk: LEBARxTINGGI+X+Y (offset bisa negatif).
            let Some((ukuran, sisa)) = token.split_once('x') else {
                continue;
            };
            let Ok(lebar) = ukuran.parse::<u32>() else {
                continue;
            };
            // Tinggi diikuti +X+Y; pisahkan di '+'/'-' pertama
            // sesudah angka tinggi.
            let mut potong = sisa.splitn(2, ['+', '-']);
            let Some(tinggi_raw) = potong.next() else {
                continue;
            };
            let Ok(tinggi) = tinggi_raw.parse::<u32>() else {
                continue;
            };
            let Some(offset) = potong.next() else {
                continue;
            };
            let tanda_x = if sisa[tinggi_raw.len()..].starts_with('-') {
                -1
            } else {
                1
            };
            let mut offset_bagian = offset.splitn(2, ['+', '-']);
            let (Some(x_raw), Some(y_raw)) = (offset_bagian.next(), offset_bagian.next())
            else {
                continue;
            };
            let tanda_y = if offset[x_raw.len()..].starts_with('-') {
                -1
            } else {
                1
            };
            let x = tanda_x * x_raw.parse::<i32>().ok()?;
            let y = tanda_y * y_raw.parse::<i32>().ok()?;
            if lebar == 0 || tinggi == 0 {
                return None;
            }
            return Some((x, y, lebar, tinggi));
        }
        return None;
    }
    None
}

/// Backend kontrol desktop. Pengujian memakai pencatat; produksi
/// memakai `SystemDesktop`.
pub trait Desktop: Send + Sync {
    /// Berhenti darurat: putus aksi yang sedang berjalan.
    fn abort(&self) {}
    /// Sesudah reset: izinkan aksi lagi.
    fn resume(&self) {}
    /// Dipanggil sebelum ketik/tekan/klik: pastikan identitas
    /// penerima terbaca dan bukan HUD sendiri. Bawaan gagal
    /// teknis; backend yang bisa memeriksa menyatakan guard-nya.
    fn keyboard_guard(&self) -> Result<(), String> {
        Err("backend desktop ini belum punya pengenal fokus; keyboard gagal teknis".to_string())
    }
    /// Dipanggil sebelum klik TANPA koordinat: pastikan identitas
    /// jendela di bawah penunjuk terbaca. Klik berkoordinat tidak
    /// memakai pra-cek ini (kursor belum di tujuan); backend-nya
    /// sendiri yang memeriksa sesudah memindah kursor.
    fn pointer_guard(&self) -> Result<(), String> {
        Err(
            "backend desktop ini belum punya pengenal jendela di bawah kursor; klik gagal teknis"
                .to_string(),
        )
    }
    fn type_text(&self, text: &str) -> Result<(), String>;
    /// Combo kanonik seperti `enter`, `ctrl+c`, `alt+tab`, `f5`.
    fn press_key(&self, combo: &str) -> Result<(), String>;
    fn move_mouse(&self, x: i32, y: i32) -> Result<(), String>;
    fn click_mouse(
        &self,
        button: MouseButton,
        count: u32,
        at: Option<(i32, i32)>,
    ) -> Result<(), String>;
    /// Klik berkoordinat terikat target hasil resolusi:
    /// backend wajib membandingkan jendela di bawah penunjuk
    /// dengan ikatan ini tepat sebelum tiap klik dan
    /// membatalkan bila bukan target itu. Ikatan kosong =
    /// klik biasa. Backend yang belum bisa membandingkan
    /// ikatan gagal jujur, tidak mengabaikannya diam-diam.
    fn click_mouse_terikat(
        &self,
        button: MouseButton,
        count: u32,
        at: Option<(i32, i32)>,
        ikatan: &IkatanTargetKlik,
    ) -> Result<(), String> {
        validasi_jumlah_klik(count)?;
        if ikatan.kosong() {
            return self.click_mouse(button, count, at);
        }
        Err(
            "backend desktop ini belum bisa membandingkan ikatan target klik; klik terikat dibatalkan"
                .to_string(),
        )
    }
    /// Positif = gulir ke bawah, negatif = ke atas (satuan klik roda).
    fn scroll(&self, clicks: i32) -> Result<(), String>;
    fn focus_app(&self, name: &str) -> Result<(), String>;
    fn close_app(&self, name: &str) -> Result<(), String>;
    fn volume(&self, action: VolumeAction) -> Result<(), String>;
    fn open_settings(&self, page: SettingsPage) -> Result<(), String>;

    // ---- Pembacaan keadaan (bawaan menolak, fail-closed) ----

    /// Snapshot semua jendela yang terlihat.
    fn windows(&self) -> Result<Vec<WindowSnapshot>, String> {
        Err("daftar jendela belum tersedia di backend desktop ini".to_string())
    }
    /// Daftar jendela beserta status terpotong enumerasi:
    /// daftar parsial tidak boleh mengaku lengkap. Bawaan:
    /// tidak terpotong yang diketahui backend ini.
    fn windows_with_truncation(&self) -> Result<(Vec<WindowSnapshot>, bool), String> {
        Ok((self.windows()?, false))
    }
    /// Jendela yang sedang berfokus, bila ada.
    fn active_window(&self) -> Result<Option<WindowSnapshot>, String> {
        Ok(self.windows()?.into_iter().find(|w| w.focused))
    }
    /// Snapshot elemen aksesibilitas.
    fn elements(&self) -> Result<Vec<ElementSnapshot>, String> {
        Err(crate::elements::ElementBackendError::unavailable(
            "backend desktop ini",
            "daftar elemen aksesibilitas belum tersedia",
        )
        .to_string())
    }
    /// Pohon elemen untuk grounding deskriptif: elemen beserta
    /// jendela pemiliknya. Warna/panel hanya bila backend memang
    /// menyediakannya (bawaan: tidak ada, tidak dikarang). Backend
    /// tanpa jembatan aksesibilitas gagal jujur dari `elements()`;
    /// tidak ada jalan pintas screenshot otomatis dari sini.
    fn grounding_elements(&self) -> Result<Vec<GroundingElement>, String> {
        let elements = self.elements()?;
        let windows = self.windows().unwrap_or_default();
        Ok(elements
            .into_iter()
            .map(|element| {
                let window = windows
                    .iter()
                    .find(|window| window.id == element.window_id)
                    .cloned();
                let mut grounding = GroundingElement::new(element);
                grounding.window = window;
                grounding
            })
            .collect())
    }
    /// Pohon grounding beserta status terpotong enumerasi
    /// backend: daftar parsial tidak boleh mengaku lengkap
    /// ke kontrak bernomor/bridge. Bawaan: tidak terpotong
    /// yang diketahui backend ini.
    fn grounding_elements_with_truncation(&self) -> Result<(Vec<GroundingElement>, bool), String> {
        Ok((self.grounding_elements()?, false))
    }
    /// Aktifkan elemen persis beridentitas ini (sudah dicari ulang
    /// mesin tepat sebelum eksekusi).
    fn activate_element(&self, _identity: &ElementIdentity) -> Result<(), String> {
        Err(crate::elements::ElementBackendError::unavailable(
            "backend desktop ini",
            "mengaktifkan elemen belum tersedia",
        )
        .to_string())
    }
    /// Ketik teks persis di kolom beridentitas ini.
    fn type_in_element(&self, _identity: &ElementIdentity, _text: &str) -> Result<(), String> {
        Err(crate::elements::ElementBackendError::unavailable(
            "backend desktop ini",
            "mengetik di kolom belum tersedia",
        )
        .to_string())
    }
    /// Aktifkan elemen tanpa mencuri fokus/kursor: hanya pola
    /// aksesibilitas semantik (Invoke, lalu SelectionItem,
    /// lalu Toggle), tanpa cadangan SendInput/klik koordinat.
    /// Mengembalikan jalur yang dipakai untuk audit. Bawaan
    /// gagal jujur; backend yang bisa menyatakan sendiri.
    fn activate_element_tanpa_fokus(
        &self,
        _identity: &ElementIdentity,
    ) -> Result<crate::sembuh::JalurAksi, String> {
        Err(crate::elements::ElementBackendError::unavailable(
            "backend desktop ini",
            "aktivasi elemen tanpa fokus belum tersedia",
        )
        .to_string())
    }
    /// Ketik di kolom tanpa input sintetis: hanya ValuePattern
    /// SetValue. Kolom tanpa pola Value gagal jujur di jalur
    /// ini; pemanggil yang mengizinkan pencurian fokus memakai
    /// `type_in_element` biasa secara eksplisit.
    fn type_in_element_tanpa_fokus(
        &self,
        _identity: &ElementIdentity,
        _text: &str,
    ) -> Result<crate::sembuh::JalurAksi, String> {
        Err(crate::elements::ElementBackendError::unavailable(
            "backend desktop ini",
            "ketik di kolom tanpa fokus belum tersedia",
        )
        .to_string())
    }
    /// Putaran perbaikan selector yang gagal dari snapshot
    /// elemen segar backend ini digabung tanda Set-of-Marks
    /// visual pemanggil. Patch hanya lahir melewati ambang +
    /// margin `sembuh::repair_pass`; ambigu/di bawah ambang
    /// adalah galat jujur, bukan tebakan.
    fn sembuhkan_selector(
        &self,
        indeks_langkah: usize,
        gagal: &crate::sembuh::Selector,
        tanda: &[crate::visual2::Mark],
    ) -> Result<crate::sembuh::PatchSelector, String> {
        let elements = self.elements()?;
        crate::sembuh::repair_pass(indeks_langkah, gagal, &elements, tanda)
            .map_err(|alasan| alasan.to_string())
    }
    /// Baca keadaan desktop virtual jendela ber-id ini
    /// (Windows: `hwnd:<angka>`). Hanya membaca; tidak pernah
    /// berpindah desktop atau memindahkan jendela. Bawaan
    /// gagal jujur di platform tanpa desktop virtual Windows.
    fn periksa_desktop_virtual(
        &self,
        _window_id: &str,
    ) -> Result<crate::sembuh::KemampuanDesktopVirtual, String> {
        Err(
            "desktop virtual Windows tidak tersedia di backend desktop ini; worker pola-saja yang berlaku"
                .to_string(),
        )
    }
    /// Byte PNG tangkapan layar penuh. Pemanggil wajib memvalidasi
    /// PNG dan menyimpannya hanya di sandbox.
    fn screenshot_png(&self) -> Result<Vec<u8>, String> {
        Err("tangkap layar belum tersedia di backend desktop ini".to_string())
    }
    /// Screenshot grayscale untuk grounding visual/OCR, hanya
    /// dipanggil sesudah perintah tangkap layar eksplisit
    /// pemilik (hasilnya diproses di RAM, tidak disimpan).
    /// `Ok(None)` = backend ini tidak menyediakannya; bukan
    /// galat dan tidak pernah memicu tangkapan otomatis.
    fn screenshot_gray(&self) -> Result<Option<crate::visual::GrayImage>, String> {
        Ok(None)
    }
    /// Keadaan volume keluaran saat ini.
    fn volume_status(&self) -> Result<VolumeStatus, String> {
        Err("keadaan volume belum tersedia di backend desktop ini".to_string())
    }

    // ---- Katalog harian (bawaan gagal tertutup jujur) ----

    /// Pindah tab di jendela aktif (berikutnya/sebelumnya/ke-N).
    fn switch_tab(&self, _next: bool, _index: Option<u8>) -> Result<(), String> {
        Err("pindah tab belum tersedia di backend desktop ini".to_string())
    }
    /// Tutup tab aktif. Backend wajib penjaga fokus yang sama
    /// dengan keyboard: tab terminal tidak boleh tertutup/terhapus.
    fn close_tab(&self) -> Result<(), String> {
        Err("tutup tab belum tersedia di backend desktop ini".to_string())
    }
    /// Salin teks persis ke clipboard atas permintaan eksplisit.
    /// Isi tidak pernah masuk audit/receipt/log pemanggil.
    fn copy_to_clipboard(&self, _text: &str) -> Result<(), String> {
        Err("salin ke clipboard belum tersedia di backend desktop ini".to_string())
    }
    /// Baca teks clipboard saat ini atas permintaan eksplisit.
    /// Isi tidak pernah masuk audit/receipt/log pemanggil; backend
    /// tanpa jalur baca gagal jujur, tidak pernah mengarang isi.
    fn read_clipboard(&self) -> Result<String, String> {
        Err("baca clipboard belum tersedia di backend desktop ini".to_string())
    }
    /// Aktifkan jendela ber-id persis ini.
    fn activate_window(&self, _id: &str) -> Result<(), String> {
        Err("aktifkan jendela belum tersedia di backend desktop ini".to_string())
    }
    /// Minta tutup jendela ber-id persis ini (bukan membunuh proses).
    fn close_window(&self, _id: &str) -> Result<(), String> {
        Err("tutup jendela belum tersedia di backend desktop ini".to_string())
    }
    fn set_volume_percent(&self, _percent: u8) -> Result<(), String> {
        Err("atur volume persen belum tersedia di backend desktop ini".to_string())
    }
    fn brightness_percent(&self) -> Result<u8, String> {
        Err("kecerahan belum bisa dibaca di backend desktop ini".to_string())
    }
    fn set_brightness_percent(&self, _percent: u8) -> Result<(), String> {
        Err("atur kecerahan belum tersedia di backend desktop ini".to_string())
    }
    fn set_do_not_disturb(&self, _on: bool) -> Result<(), String> {
        Err("jangan ganggu belum tersedia di backend desktop ini".to_string())
    }
    fn do_not_disturb_status(&self) -> Result<bool, String> {
        Err("status jangan ganggu belum bisa dibaca di backend desktop ini".to_string())
    }
    fn media_control(&self, _action: MediaAction) -> Result<(), String> {
        Err("kontrol media belum tersedia di backend desktop ini".to_string())
    }
    fn media_status(&self) -> Result<String, String> {
        Err("status media belum bisa dibaca di backend desktop ini".to_string())
    }
    fn lock_screen(&self) -> Result<(), String> {
        Err("kunci layar belum tersedia di backend desktop ini".to_string())
    }
    fn shutdown(&self) -> Result<(), String> {
        Err("matikan laptop belum tersedia di backend desktop ini".to_string())
    }
    fn restart(&self) -> Result<(), String> {
        Err("nyalakan ulang laptop belum tersedia di backend desktop ini".to_string())
    }
    fn set_dark_mode(&self, _on: bool) -> Result<(), String> {
        Err("mode gelap belum tersedia di backend desktop ini".to_string())
    }
    fn dark_mode_status(&self) -> Result<bool, String> {
        Err("status mode gelap belum bisa dibaca di backend desktop ini".to_string())
    }
    /// Sakelar radio ke arah pasti. Kegagalan hak akses/admin
    /// dilaporkan apa adanya sebagai kegagalan teknis; perintah
    /// pemilik tidak pernah ditolak di sini.
    fn set_radio(&self, target: RadioTarget, _on: bool) -> Result<(), String> {
        Err(format!(
            "sakelar {} belum tersedia di backend desktop ini",
            target.label()
        ))
    }
    fn radio_status(&self, target: RadioTarget) -> Result<bool, String> {
        Err(format!(
            "status {} belum bisa dibaca di backend desktop ini",
            target.label()
        ))
    }
    fn battery_status(&self) -> Result<BatteryInfo, String> {
        Err("baterai belum bisa dibaca di platform ini".to_string())
    }
    fn wifi_status(&self) -> Result<WifiInfo, String> {
        Err("keadaan wifi belum bisa dibaca di backend desktop ini".to_string())
    }
    /// Byte PNG jendela `window_id` persis yang terikat
    /// target persis. Backend tidak boleh mengambil ulang jendela
    /// fokus sendiri: fokus bisa pindah sesudah pemeriksaan
    /// ikatan, dan yang difoto wajib jendela yang persis.
    fn screenshot_window_png(&self, _window_id: &str) -> Result<Vec<u8>, String> {
        Err("tangkap layar jendela belum tersedia di backend desktop ini".to_string())
    }
    /// Byte PNG area persegi layar.
    fn screenshot_area_png(&self, _x: u32, _y: u32, _w: u32, _h: u32) -> Result<Vec<u8>, String> {
        Err("tangkap layar area belum tersedia di backend desktop ini".to_string())
    }
    /// Notifikasi sistem generik untuk timer/pengingat jatuh
    /// tempo. Isi label pemilik tidak diteruskan ke argv proses.
    fn notify_local(&self, _title: &str) -> Result<(), String> {
        Err("notifikasi sistem belum tersedia di backend desktop ini".to_string())
    }
}

/// Elemen snapshot segar boleh diaksi pola tanpa fokus hanya
/// bila aktif DAN terlihat. Elemen nonaktif/tersembunyi tidak
/// pernah di-Invoke/SetValue diam-diam: keadaan yang tidak
/// bisa dilihat/dipakai pemilik di layar tidak diubah dari
/// belakang. Dipakai aktivasi dan ketik tanpa fokus.
pub fn elemen_siap_tanpa_fokus(element: &ElementSnapshot) -> bool {
    element.enabled && element.visible
}

pub struct SystemDesktop;

/// Urutan klik berkoordinat yang sama untuk semua backend: simpan
/// posisi kursor, pindah ke tujuan, periksa jendela di bawah
/// penunjuk sebelum tiap klik, dan pulihkan posisi lama bila
/// pemeriksaan menolak, pemindahan gagal, atau kliknya sendiri
/// gagal di tengah urutan (berhenti darurat, alat bantu, SendInput)
/// — klik yang gagal tidak boleh meninggalkan kursor di tujuan,
/// termasuk bila alat bantu gagal sesudah kursor sebagian
/// berpindah. Pemulihan yang ikut gagal disebut di galatnya, tidak
/// ditelan. Tanpa koordinat tidak ada yang
/// disimpan/dipindah/dipulihkan; pemeriksaan tetap jalan sebelum
/// tiap klik. Posisi yang tidak terbaca menolak sebelum kursor
/// bergerak sama sekali.
pub fn click_with_cursor_restore<Save, Move, Restore, Guard, Click>(
    at: Option<(i32, i32)>,
    count: u32,
    save: Save,
    mut move_to: Move,
    mut restore: Restore,
    mut guard: Guard,
    mut click: Click,
) -> Result<(), String>
where
    Save: FnOnce() -> Result<(i32, i32), String>,
    Move: FnMut(i32, i32) -> Result<(), String>,
    Restore: FnMut(i32, i32) -> Result<(), String>,
    Guard: FnMut() -> Result<(), String>,
    Click: FnMut() -> Result<(), String>,
{
    // Jumlah klik divalidasi sebelum kursor bergerak:
    // nol tidak dibulatkan jadi satu klik, jumlah raksasa
    // tidak dijalankan sebagian.
    validasi_jumlah_klik(count)?;
    let saved = match at {
        Some((x, y)) => {
            let saved = save()?;
            if let Err(reason) = move_to(x, y) {
                return Err(match restore(saved.0, saved.1) {
                    Ok(()) => reason,
                    Err(restore_reason) => {
                        format!("{reason}; posisi kursor lama gagal dipulihkan: {restore_reason}")
                    }
                });
            }
            Some(saved)
        }
        None => None,
    };
    for _ in 0..count {
        // Penolakan pemeriksa dan kegagalan klik sama-sama keluar
        // lewat pemulihan posisi lama; `click()?` langsung akan
        // meninggalkan kursor di tujuan saat klik gagal di tengah.
        if let Err(reason) = guard().and_then(|()| click()) {
            if let Some((x, y)) = saved {
                if let Err(restore_reason) = restore(x, y) {
                    return Err(format!(
                        "{reason}; posisi kursor lama gagal dipulihkan: {restore_reason}"
                    ));
                }
            }
            return Err(reason);
        }
    }
    Ok(())
}

// ---- Logika murni tangan Windows (teruji di semua platform) ----
//
// Pencocokan jendela, interpolasi gerakan kursor, pengkodean
// clipboard, penafsiran baterai, dan kode tombol media dipisah
// dari FFI Windows agar bisa diuji regresi di Linux. Backend
// Windows hanya mengumpulkan data mentah lalu memakai putusan
// fungsi-fungsi ini; tidak ada aturan tersembunyi di jalur FFI.

/// Satu jendela kandidat hasil enumerasi: judul terbaca dan citra
/// proses pemiliknya (boleh kosong bila proses tidak terbaca).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct WindowCandidate {
    pub title: String,
    pub process_image: String,
}

/// Normalisasi nama untuk pencocokan: huruf kecil, spasi tepi
/// dibuang, akhiran `.exe` dibuang. Nama proses diambil dari
/// komponen terakhir path citra proses (pemisah `\` atau `/`).
fn normalize_window_name(raw: &str) -> String {
    let base = raw.rsplit(['\\', '/']).next().unwrap_or(raw);
    let lower = base.trim().to_lowercase();
    lower
        .strip_suffix(".exe")
        .map(str::to_string)
        .unwrap_or(lower)
}

/// Skor cocok query ke satu jendela; `None` = tidak cocok.
/// Tier PROSES selalu di atas tier JUDUL: judul bisa
/// dipalsukan aplikasi lain (jendela berjudul persis
/// "chrome" dari proses apa pun), citra proses tidak.
/// Urutan: proses persis (90) > proses diawali (85) >
/// proses mengandung (80) > judul persis (70) > judul
/// diawali (60) > judul mengandung (50). Substring proses
/// tidak pernah berskor persis. Query kosong tidak pernah
/// cocok (tidak boleh menangkap jendela pertama acak).
pub fn window_match_score(query: &str, candidate: &WindowCandidate) -> Option<u8> {
    let query = normalize_window_name(query);
    if query.is_empty() {
        return None;
    }
    let title = candidate.title.trim().to_lowercase();
    let process = normalize_window_name(&candidate.process_image);
    if !process.is_empty() && process == query {
        Some(90)
    } else if !process.is_empty() && process.starts_with(&query) {
        Some(85)
    } else if !process.is_empty() && process.contains(&query) {
        Some(80)
    } else if title == query {
        Some(70)
    } else if title.starts_with(&query) {
        Some(60)
    } else if title.contains(&query) {
        Some(50)
    } else {
        None
    }
}

/// Apakah query cocok PERSIS ke nama proses kandidat
/// (bukan judul, bukan substring proses).
pub fn proses_cocok_persis(query: &str, candidate: &WindowCandidate) -> bool {
    let query = normalize_window_name(query);
    !query.is_empty()
        && !candidate.process_image.trim().is_empty()
        && normalize_window_name(&candidate.process_image) == query
}

fn normal_citra_proses(raw: &str) -> String {
    raw.trim().replace('/', "\\").to_lowercase()
}

/// Indeks kandidat terbaik untuk difokuskan: skor tertinggi,
/// seri dimenangkan urutan enumerasi pertama (EnumWindows
/// mengembalikan urutan z dari yang teratas).
pub fn pick_window_match(query: &str, candidates: &[WindowCandidate]) -> Option<usize> {
    let mut best: Option<(usize, u8)> = None;
    for (index, candidate) in candidates.iter().enumerate() {
        if let Some(score) = window_match_score(query, candidate) {
            if best.is_none_or(|(_, best_score)| score > best_score) {
                best = Some((index, score));
            }
        }
    }
    best.map(|(index, _)| index)
}

/// Indeks jendela yang diminta tutup untuk query ini.
/// Tutup-SEMUA hanya untuk kecocokan proses persis dengan
/// citra proses penuh yang sama persis: "tutup chrome"
/// menutup semua jendela dari citra chrome.exe yang sama,
/// tetapi jendela aplikasi lain yang berjudul "chrome"
/// (spoof judul) dan proses bernama mirip (substring,
/// mis. chrome-helper) tidak ikut tertutup. Bila ada
/// beberapa citra berbeda yang nama prosesnya sama persis
/// (chrome.exe dari dua folder), hanya kelompok citra
/// jendela teratas yang ditutup. Tanpa kecocokan proses
/// persis, hanya satu jendela terbaik yang ditutup agar
/// substring umum tidak menyapu banyak jendela.
pub fn close_window_matches(query: &str, candidates: &[WindowCandidate]) -> Vec<usize> {
    let persis: Vec<usize> = candidates
        .iter()
        .enumerate()
        .filter(|(_, candidate)| proses_cocok_persis(query, candidate))
        .map(|(index, _)| index)
        .collect();
    if let Some(&pertama) = persis.first() {
        let citra = normal_citra_proses(&candidates[pertama].process_image);
        return persis
            .into_iter()
            .filter(|&index| normal_citra_proses(&candidates[index].process_image) == citra)
            .collect();
    }
    pick_window_match(query, candidates)
        .map(|index| vec![index])
        .unwrap_or_default()
}

/// Unit UTF-16 maksimum per batch SendInput saat mengetik di
/// Windows sebelum identitas jendela fokus diperiksa ulang.
/// Batch kecil membatasi teks yang bisa terbelah ke jendela lain
/// bila fokus berpindah di tengah ketikan; pemeriksaan guard
/// antar-batch tetap wajib. Batas dicek sesudah satu karakter
/// utuh, jadi pasangan surrogate tidak pernah terbelah dan satu
/// batch bisa berisi satu unit di atas batas ini.
pub const WINDOWS_TYPE_BATCH_UNITS: usize = 6;

/// Apakah jendela hasil enumerasi masih milik proses yang sama
/// saat diperiksa ulang sesaat sebelum difokuskan/ditutup.
/// Pid wajib sama persis dan bukan nol; citra proses segar wajib
/// sama dengan citra snapshot (path penuh, tidak peka huruf
/// besar/kecil dan pemisah `/`/`\` — nama berkas sama dari
/// folder lain bukan proses yang sama). Citra yang dulu tidak
/// terbaca hanya cocok bila sekarang juga tidak terbaca: citra
/// yang baru terbaca tidak bisa dibuktikan sama dengan snapshot
/// kosong, dan citra snapshot yang sekarang tidak terbaca tidak
/// bisa diverifikasi; keduanya menolak (fail-closed), pemanggil
/// mengulang enumerasi untuk snapshot segar. Judul tetap dicek
/// terpisah oleh pemanggil dengan citra segar, bukan snapshot.
pub fn window_snapshot_still_matches(
    snapshot_process_id: u32,
    snapshot_image: &str,
    current_process_id: u32,
    current_image: Option<&str>,
) -> bool {
    if snapshot_process_id == 0
        || current_process_id == 0
        || snapshot_process_id != current_process_id
    {
        return false;
    }
    fn normalize_image(raw: &str) -> String {
        raw.trim().replace('/', "\\").to_lowercase()
    }
    let snapshot = normalize_image(snapshot_image);
    let current = current_image.map(normalize_image).unwrap_or_default();
    snapshot == current
}

/// Langkah-langkah gerakan kursor halus dari `from` ke `to`
/// (tidak termasuk `from`, selalu berakhir persis di `to`).
/// Jumlah langkah sebanding jarak dan dibatasi, dengan kurva
/// smoothstep agar berangkat dan tiba perlahan. Jarak nol atau
/// sangat dekat cukup satu langkah langsung ke tujuan.
pub fn mouse_path(from: (i32, i32), to: (i32, i32)) -> Vec<(i32, i32)> {
    let dx = i64::from(to.0) - i64::from(from.0);
    let dy = i64::from(to.1) - i64::from(from.1);
    // hypot f64: dx*dx i64 overflow (panic debug / wrap
    // release) untuk selisih koordinat ekstrem i32.
    let distance = (dx as f64).hypot(dy as f64);
    if distance < 24.0 {
        return vec![to];
    }
    let steps = ((distance / 24.0).ceil() as usize).clamp(2, 40);
    let mut path = Vec::with_capacity(steps);
    for step in 1..=steps {
        let t = step as f64 / steps as f64;
        let eased = t * t * (3.0 - 2.0 * t);
        let x = f64::from(from.0) + dx as f64 * eased;
        let y = f64::from(from.1) + dy as f64 * eased;
        let point = (
            x.round().clamp(i32::MIN as f64, i32::MAX as f64) as i32,
            y.round().clamp(i32::MIN as f64, i32::MAX as f64) as i32,
        );
        if path.last() != Some(&point) {
            path.push(point);
        }
    }
    if path.last() != Some(&to) {
        path.push(to);
    }
    path
}

/// Apakah kursor benar-benar tiba di koordinat klik (toleransi
/// kecil untuk pembulatan penskalaan layar). Klik berkoordinat
/// wajib memeriksa ini sebelum menekan: kursor yang terjepit
/// tepi layar atau digeser pengguna tidak boleh mengklik tempat
/// lain diam-diam.
pub fn cursor_arrived(actual: (i32, i32), target: (i32, i32)) -> bool {
    (i64::from(actual.0) - i64::from(target.0)).abs() <= 2
        && (i64::from(actual.1) - i64::from(target.1)).abs() <= 2
}

/// Indeks kejadian "down" yang benar-benar terkirim pada
/// SendInput parsial dan belum punya pasangan "up" yang
/// ikut terkirim, urutan terbalik (lepas yang terakhir
/// ditekan lebih dulu). `down[i]` = kejadian ke-i adalah
/// penekanan (tombol mouse/keyboard tanpa flag up);
/// kejadian up yang terkirim memasangkan down terakhir
/// yang belum berpasangan. Hasilnya daftar down yang
/// wajib dikompensasi up supaya tombol tidak tertinggal
/// tertekan. Nilai kejadian: 1 = down, -1 = up, 0 = lain
/// (roda/gerak, tidak memasangkan apa pun).
pub fn down_terkirim_tanpa_up(kejadian: &[i8], terkirim: usize) -> Vec<usize> {
    let terkirim = terkirim.min(kejadian.len());
    let mut belum: Vec<usize> = Vec::new();
    for (index, &jenis) in kejadian.iter().enumerate().take(terkirim) {
        match jenis {
            1 => belum.push(index),
            -1 => {
                belum.pop();
            }
            _ => {}
        }
    }
    belum.reverse();
    belum
}

/// Batas unit UTF-16 clipboard (2 MiB teks): cukup untuk teks
/// harian, menolak alokasi raksasa dari clipboard pihak lain.
pub const MAX_CLIPBOARD_UNITS: usize = 1_048_576;

/// Enkode teks ke unit UTF-16 berterminator NUL untuk
/// CF_UNICODETEXT. Teks ber-NUL di tengah ditolak jujur karena
/// akan terpotong diam-diam saat dibaca kembali; teks melewati
/// batas juga ditolak, tidak dipotong.
pub fn clipboard_utf16_units(text: &str) -> Result<Vec<u16>, String> {
    if text.contains('\0') {
        return Err("teks clipboard mengandung karakter NUL; ditolak agar tidak terpotong".into());
    }
    let mut units: Vec<u16> = text.encode_utf16().collect();
    if units.len() > MAX_CLIPBOARD_UNITS {
        return Err("teks clipboard melewati batas ukuran; ditolak".into());
    }
    units.push(0);
    Ok(units)
}

/// Dekode unit UTF-16 clipboard: berhenti di NUL pertama,
/// menolak surrogate tak berpasangan dan isi melewati batas
/// (gagal jujur, tidak mengganti karakter diam-diam).
pub fn clipboard_text_from_utf16(units: &[u16]) -> Result<String, String> {
    let end = units
        .iter()
        .position(|unit| *unit == 0)
        .unwrap_or(units.len());
    if end > MAX_CLIPBOARD_UNITS {
        return Err("isi clipboard melewati batas ukuran; ditolak".into());
    }
    String::from_utf16(&units[..end])
        .map_err(|_| "isi clipboard bukan teks UTF-16 yang sah".to_string())
}

/// Tafsirkan SYSTEM_POWER_STATUS mentah. Persen 255 atau flag
/// "tidak ada baterai" (128) adalah galat jujur, bukan angka
/// karangan. Flag: 1 tinggi, 2 rendah, 4 kritis, 8 mengisi.
pub fn battery_info_from_power_status(
    ac_line_status: u8,
    battery_flag: u8,
    battery_life_percent: u8,
) -> Result<BatteryInfo, String> {
    if battery_flag == 128 {
        return Err("tidak ada baterai di mesin ini".to_string());
    }
    if battery_life_percent > 100 {
        return Err("persen baterai tidak diketahui dari sistem".to_string());
    }
    let mut parts: Vec<&str> = Vec::new();
    if battery_flag & 8 != 0 {
        parts.push("mengisi daya");
    } else if ac_line_status == 1 {
        parts.push(if battery_life_percent == 100 {
            "penuh, tercolok listrik"
        } else {
            "tercolok listrik"
        });
    } else if ac_line_status == 0 {
        parts.push("memakai baterai");
    } else {
        parts.push("status daya tidak diketahui");
    }
    if battery_flag & 4 != 0 {
        parts.push("baterai kritis");
    } else if battery_flag & 2 != 0 {
        parts.push("baterai lemah");
    }
    Ok(BatteryInfo {
        percent: battery_life_percent,
        status: parts.join(", "),
    })
}

/// Kode tombol virtual media Windows (VK_MEDIA_*). Windows tidak
/// punya tombol putar dan jeda terpisah, jadi Play/Pause/
/// PlayPause sama-sama VK_MEDIA_PLAY_PAUSE — batas sistem,
/// dinyatakan apa adanya, bukan ditebak arahnya.
pub fn media_vk(action: MediaAction) -> u16 {
    match action {
        MediaAction::Play | MediaAction::Pause | MediaAction::PlayPause => 0xB3,
        MediaAction::Next => 0xB0,
        MediaAction::Previous => 0xB1,
    }
}

/// Kode tombol virtual volume Windows; `None` untuk bisu/nyala
/// pasti karena tombolnya hanya membalik keadaan dan keadaan
/// sekarang tidak terbaca dari jalur ini.
pub fn volume_vk(action: VolumeAction) -> Option<u16> {
    match action {
        VolumeAction::Up => Some(0xAF),
        VolumeAction::Down => Some(0xAE),
        VolumeAction::MuteToggle => Some(0xAD),
        VolumeAction::Mute | VolumeAction::Unmute => None,
    }
}

/// Urai keluaran `nmcli radio wifi`: "enabled"/"disabled".
pub fn parse_nmcli_radio(text: &str) -> Option<bool> {
    match text.trim().to_ascii_lowercase().as_str() {
        "enabled" => Some(true),
        "disabled" => Some(false),
        _ => None,
    }
}

/// Urai `bluetoothctl show`: baris "Powered: yes/no".
pub fn parse_bluetoothctl_powered(text: &str) -> Option<bool> {
    for line in text.lines() {
        let line = line.trim();
        if let Some(rest) = line.strip_prefix("Powered:") {
            return match rest.trim() {
                "yes" => Some(true),
                "no" => Some(false),
                _ => None,
            };
        }
    }
    None
}

/// Urai `rfkill list`: mode pesawat nyala bila semua radio yang
/// terdaftar soft-blocked; satu saja terbuka berarti mati. Tanpa
/// baris "Soft blocked" sama sekali: tidak diketahui.
pub fn parse_rfkill_airplane(text: &str) -> Option<bool> {
    let mut seen = false;
    for line in text.lines() {
        let line = line.trim();
        if let Some(rest) = line.strip_prefix("Soft blocked:") {
            seen = true;
            if rest.trim() == "no" {
                return Some(false);
            }
        }
    }
    seen.then_some(true)
}

/// Urai `nmcli -t -f NAME connection show --active`: hotspot
/// nyala bila koneksi aktif bernama persis "Hotspot" ada.
pub fn parse_nmcli_hotspot_active(text: &str) -> bool {
    text.lines().any(|line| line.trim() == "Hotspot")
}

/// Urai `netsh interface show interface` (Windows, locale
/// Inggris): baris antarmuka wifi memuat kolom Admin State
/// Enabled/Disabled di awal baris. Nama antarmuka wifi umum:
/// "Wi-Fi"/"WiFi". Locale lain tidak terurai: `None` jujur.
pub fn parse_netsh_wifi_admin(text: &str) -> Option<bool> {
    for line in text.lines() {
        let lower = line.to_ascii_lowercase();
        if lower.contains("wi-fi") || lower.contains("wifi") {
            if lower.contains("enabled") {
                return Some(true);
            }
            if lower.contains("disabled") {
                return Some(false);
            }
        }
    }
    None
}

/// Urai `reg query ... SystemRadioState`: nilai DWORD 0x1 berarti
/// mode pesawat nyala, 0x0 berarti radio hidup normal.
pub fn parse_reg_airplane(text: &str) -> Option<bool> {
    for line in text.lines() {
        if line.contains("SystemRadioState") {
            if line.contains("0x1") {
                return Some(true);
            }
            if line.contains("0x0") {
                return Some(false);
            }
        }
    }
    None
}

/// Urai `sc.exe query bthserv` (Windows): STATE RUNNING berarti
/// layanan bluetooth jalan, STOPPED berarti mati.
pub fn parse_sc_service_running(text: &str) -> Option<bool> {
    for line in text.lines() {
        let upper = line.to_ascii_uppercase();
        if upper.contains("STATE") {
            if upper.contains("RUNNING") {
                return Some(true);
            }
            if upper.contains("STOPPED") {
                return Some(false);
            }
        }
    }
    None
}

/// Batas tunggu program bantu: proses macet tidak boleh menahan gerbang
/// serial (dan dengan itu berhenti darurat).
const HELPER_TIMEOUT: std::time::Duration = std::time::Duration::from_secs(15);

// Program sistem hanya dari path absolut yang dikenal, tidak pernah
// dicari lewat PATH yang bisa dibajak proses lain.
fn resolve_program(program: &str) -> Result<std::path::PathBuf, String> {
    // Wajib berkas biasa yang bisa dieksekusi: direktori bernama
    // "xdotool" atau berkas non-executable bukan program bantu.
    fn usable(candidate: &std::path::Path) -> bool {
        let Ok(metadata) = std::fs::metadata(candidate) else {
            return false;
        };
        #[cfg(unix)]
        let executable = {
            use std::os::unix::fs::PermissionsExt;
            metadata.permissions().mode() & 0o111 != 0
        };
        #[cfg(not(unix))]
        let executable = true;
        metadata.is_file() && executable
    }
    if program.contains('/') || program.contains('\\') {
        // Path berpisah wajib absolut; path relatif bergantung cwd
        // yang bisa diarahkan proses lain.
        let bytes = program.as_bytes();
        let absolute = program.starts_with('/')
            || (bytes.len() >= 3
                && bytes[0].is_ascii_alphabetic()
                && bytes[1] == b':'
                && (bytes[2] == b'\\' || bytes[2] == b'/'));
        if !absolute {
            return Err(format!("{program} tidak tersedia di mesin ini"));
        }
        let candidate = std::path::PathBuf::from(program);
        if usable(&candidate) {
            return Ok(candidate);
        }
        return Err(format!("{program} tidak tersedia di mesin ini"));
    }
    ["/usr/bin", "/bin", "/usr/local/bin"]
        .iter()
        .map(|dir| std::path::Path::new(dir).join(program))
        .find(|candidate| usable(candidate))
        .ok_or_else(|| format!("{program} tidak tersedia di mesin ini"))
}

static ABORT: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);

fn run_fixed(program: &str, args: &[&str]) -> Result<(), String> {
    use std::sync::atomic::Ordering;
    if ABORT.load(Ordering::SeqCst) {
        return Err("dihentikan darurat".to_string());
    }
    use std::process::{Command, Stdio};
    let mut child = Command::new(resolve_program(program)?)
        .args(args)
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn()
        .map_err(|e| format!("{program} tidak tersedia di mesin ini: {e}"))?;
    let started = std::time::Instant::now();
    loop {
        match child.try_wait() {
            Ok(Some(status)) if status.success() => return Ok(()),
            Ok(Some(status)) => return Err(format!("{program} gagal ({status})")),
            Ok(None) if started.elapsed() < HELPER_TIMEOUT && !ABORT.load(Ordering::SeqCst) => {
                std::thread::sleep(std::time::Duration::from_millis(10));
            }
            Ok(None) => {
                let _ = child.kill();
                let _ = child.wait();
                return Err(format!(
                    "{program} dihentikan (darurat atau kehabisan waktu)"
                ));
            }
            Err(e) => return Err(format!("{program} gagal: {e}")),
        }
    }
}

/// Jalankan program tetap dengan teks lewat stdin (clipboard):
/// teks tidak masuk argv sehingga tidak terlihat di daftar proses,
/// dan tidak pernah masuk skrip/shell.
#[cfg(unix)]
fn run_with_stdin(program: &str, args: &[&str], input: &str) -> Result<(), String> {
    use std::io::Write;
    use std::process::{Command, Stdio};
    use std::sync::atomic::Ordering;
    if ABORT.load(Ordering::SeqCst) {
        return Err("dihentikan darurat".to_string());
    }
    let mut child = Command::new(resolve_program(program)?)
        .args(args)
        .stdin(Stdio::piped())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn()
        .map_err(|e| format!("{program} tidak tersedia di mesin ini: {e}"))?;
    let mut stdin = child
        .stdin
        .take()
        .ok_or_else(|| format!("{program} tidak menerima masukan"))?;
    let bytes = input.as_bytes().to_vec();
    let writer = std::thread::spawn(move || {
        let _ = stdin.write_all(&bytes);
        let _ = stdin.flush();
    });
    let started = std::time::Instant::now();
    let result = loop {
        match child.try_wait() {
            Ok(Some(status)) if status.success() => break Ok(()),
            Ok(Some(status)) => break Err(format!("{program} gagal ({status})")),
            Ok(None) if started.elapsed() < HELPER_TIMEOUT && !ABORT.load(Ordering::SeqCst) => {
                std::thread::sleep(std::time::Duration::from_millis(10));
            }
            Ok(None) => {
                let _ = child.kill();
                let _ = child.wait();
                break Err(format!(
                    "{program} dihentikan (darurat atau kehabisan waktu)"
                ));
            }
            Err(e) => break Err(format!("{program} gagal: {e}")),
        }
    };
    let _ = writer.join();
    result
}

/// Aplikasi GUI berumur panjang: jalankan tanpa menunggu ditutup.
#[cfg(target_os = "linux")]
fn spawn_detached(program: &str, args: &[&str]) -> Result<(), String> {
    use std::process::{Command, Stdio};
    if ABORT.load(std::sync::atomic::Ordering::SeqCst) {
        return Err("dihentikan darurat".to_string());
    }
    let mut child = Command::new(resolve_program(program)?)
        .args(args)
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn()
        .map_err(|e| format!("{program} tidak tersedia di mesin ini: {e}"))?;
    std::thread::spawn(move || {
        let _ = child.wait();
    });
    Ok(())
}

#[cfg(unix)]
fn capture(program: &str, args: &[&str]) -> Option<String> {
    capture_result(program, args).ok()
}

/// Seperti `capture`, tetapi kegagalan alat (kode keluar bukan nol,
/// kehabisan waktu, berhenti darurat) adalah `Err`, bukan diam-diam
/// kosong: pemanggil fail-closed wajib membedakan "alat gagal"
/// dari "properti memang absen" (xprop mencetak `not found.` dengan
/// kode keluar 0 untuk yang kedua). Dipakai juga di Windows
/// (netsh/reg/sc dari SystemRoot tervalidasi) untuk membaca
/// status radio; programnya tetap path absolut terverifikasi.
fn capture_result(program: &str, args: &[&str]) -> Result<String, String> {
    // Lewat capture_bytes: batas waktu, berhenti darurat, dan batas
    // ukuran selalu berlaku, tanpa bergantung /usr/bin/timeout.
    let bytes = capture_bytes(program, args, 256 * 1024)?;
    Ok(String::from_utf8_lossy(&bytes).trim().to_string())
}

/// Jalankan program bantu dan tangkap stdout sebagai byte, dengan
/// batas ukuran dan batas waktu. Dipakai tangkapan layar: keluaran
/// yang melewati batas dibuang dan prosesnya dimatikan.
fn capture_bytes(program: &str, args: &[&str], max_bytes: usize) -> Result<Vec<u8>, String> {
    use std::io::Read;
    use std::process::{Command, Stdio};
    use std::sync::atomic::Ordering;
    if ABORT.load(Ordering::SeqCst) {
        return Err("dihentikan darurat".to_string());
    }
    let mut child = Command::new(resolve_program(program)?)
        .args(args)
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .spawn()
        .map_err(|e| format!("{program} tidak tersedia di mesin ini: {e}"))?;
    let mut stdout = child
        .stdout
        .take()
        .ok_or_else(|| format!("{program} tidak memberi keluaran"))?;
    let reader = std::thread::spawn(move || {
        let mut buf = Vec::new();
        let mut limited = Read::by_ref(&mut stdout).take(max_bytes.saturating_add(1) as u64);
        let _ = limited.read_to_end(&mut buf);
        buf
    });
    let started = std::time::Instant::now();
    let status = loop {
        match child.try_wait() {
            Ok(Some(status)) => break status,
            Ok(None) if started.elapsed() < HELPER_TIMEOUT && !ABORT.load(Ordering::SeqCst) => {
                std::thread::sleep(std::time::Duration::from_millis(10));
            }
            Ok(None) => {
                let _ = child.kill();
                let _ = child.wait();
                return Err(format!(
                    "{program} dihentikan (darurat atau kehabisan waktu)"
                ));
            }
            Err(e) => return Err(format!("{program} gagal: {e}")),
        }
    };
    let buf = reader.join().unwrap_or_default();
    if !status.success() {
        return Err(format!("{program} gagal ({status})"));
    }
    if buf.len() > max_bytes {
        return Err(format!(
            "keluaran {program} melewati batas {max_bytes} byte"
        ));
    }
    Ok(buf)
}

/// Sesi Wayland gagal teknis untuk jalur X11: xdotool/xprop/import
/// hanya melihat jendela XWayland, jadi keyboard/pointer/screenshot/
/// fokus/tutup tidak boleh diklaim mengenai jendela yang sebenarnya.
#[cfg(target_os = "linux")]
fn reject_wayland(action: &str) -> Result<(), String> {
    let display = std::env::var("WAYLAND_DISPLAY").ok();
    let session = std::env::var("XDG_SESSION_TYPE").ok();
    if crate::desktop_state::wayland_session(display.as_deref(), session.as_deref()) {
        return Err(format!(
            "sesi Wayland: {action} lewat X11 gagal teknis (hanya jendela XWayland yang terlihat; pakai sesi X11 atau terminal langsung jalan)"
        ));
    }
    Ok(())
}

/// Jendela berfokus sesudah lolos pemeriksaan; isinya id jendela X11.
#[cfg(target_os = "linux")]
fn focused_target() -> Result<String, String> {
    Ok(focused_identity()?.0)
}

/// Identitas fokus yang diikat selama ketikan: id + judul persis.
/// Pindah tab di jendela yang sama mengubah judul dan terdeteksi.
#[cfg(target_os = "linux")]
fn focused_identity() -> Result<(String, String), String> {
    reject_wayland("keyboard")?;
    let unknown = "jendela fokus tidak bisa dikenali (butuh xdotool+xprop); keyboard ditolak";
    let id = capture("xdotool", &["getwindowfocus"]).ok_or(unknown)?;
    if !crate::desktop_state::is_valid_x11_window_id(&id) {
        return Err(unknown.to_string());
    }
    let class = capture("xprop", &["-id", &id, "WM_CLASS"])
        .filter(|c| crate::desktop_state::parse_wm_class_parts(c).is_some())
        .ok_or(unknown)?;
    let title = window_allowed(&id, &class)?;
    Ok((id, title))
}

/// Jendela di bawah penunjuk. Window manager yang membingkai mengembalikan
/// bingkainya, jadi keturunan ber-WM_CLASS ikut diperiksa; tanpa hasil,
/// naik ke induk. Anak yang identitasnya tidak terbaca membuat klik
/// gagal teknis. Desktop kosong (root) tidak punya penerima.
#[cfg(target_os = "linux")]
fn pointer_target_allowed() -> Result<(), String> {
    reject_wayland("klik")?;
    let unknown = || "jendela di bawah kursor tidak bisa dikenali; klik gagal teknis".to_string();
    let location = capture("xdotool", &["getmouselocation", "--shell"]).ok_or_else(unknown)?;
    let mut id = location
        .lines()
        .find_map(|l| l.strip_prefix("WINDOW="))
        .ok_or_else(unknown)?
        .trim()
        .to_string();
    if !crate::desktop_state::is_valid_x11_window_id(&id) {
        return Err(unknown());
    }
    for _ in 0..8 {
        let tree = capture("xwininfo", &["-tree", "-id", &id]).ok_or_else(unknown)?;
        let parent = tree
            .lines()
            .find_map(|l| l.trim().strip_prefix("Parent window id: "))
            .and_then(|l| l.split_whitespace().next())
            .ok_or_else(unknown)?
            .to_string();
        if parent != "0x0" && !crate::desktop_state::is_valid_x11_window_id(&parent) {
            return Err(unknown());
        }
        // Semua anak/keturunan yang terdaftar di pohon diperiksa,
        // juga bila jendela ini sendiri sudah ber-WM_CLASS.
        let children: Vec<String> = tree
            .lines()
            .map(str::trim)
            .filter(|line| line.starts_with("0x") && line.contains(": (\""))
            .filter_map(|line| line.split_whitespace().next().map(str::to_string))
            .collect();
        if children.len() > 256 {
            return Err(unknown());
        }
        for child in &children {
            if !crate::desktop_state::is_valid_x11_window_id(child) {
                return Err(unknown());
            }
            child_window_allowed(child)?;
        }
        if parent == "0x0" {
            break;
        }
        // Kegagalan alat membaca kelas menolak; hanya properti yang
        // memang absen (`not found.`, kode keluar 0) yang berarti
        // bingkai tanpa kelas. Kelas yang ada tetapi tidak bisa
        // diurai juga menolak, bukan dianggap tanpa kelas.
        let class_raw =
            capture_result("xprop", &["-id", &id, "WM_CLASS"]).map_err(|_| unknown())?;
        match crate::desktop_state::parse_xprop_property(&class_raw, "WM_CLASS") {
            Some(crate::desktop_state::XpropProperty::Present(class)) => {
                window_allowed(&id, &class)?;
                return Ok(());
            }
            Some(crate::desktop_state::XpropProperty::Absent) => {}
            None => return Err(unknown()),
        }
        // Bingkai tanpa kelas: wajib ada anak ber-kelas yang lolos
        // pemeriksaan penuh, kalau tidak naik ke induk. Anak toolkit
        // tanpa kelas sudah diperiksa `child_window_allowed` di atas
        // dan dilewati di sini; kegagalan alat tetap menolak.
        // WM_CLASS anak sengaja dibaca ulang di sini, bukan di-cache
        // dari loop pertama: putusan yang meloloskan klik wajib
        // segar sesudah kelas bingkai dibaca, jadi anak yang berganti
        // kelas/pid/judul di antara kedua loop tetap tertangkap dan
        // kegagalan alat sesaat tetap menolak (fail-closed), bukan
        // meloloskan putusan basi. Biayanya satu xprop per anak hanya
        // pada jalur bingkai tanpa kelas.
        let mut found = false;
        for child in &children {
            let class_raw =
                capture_result("xprop", &["-id", child, "WM_CLASS"]).map_err(|_| unknown())?;
            match crate::desktop_state::parse_xprop_property(&class_raw, "WM_CLASS") {
                Some(crate::desktop_state::XpropProperty::Present(class)) => {
                    window_allowed(child, &class)?;
                    found = true;
                }
                Some(crate::desktop_state::XpropProperty::Absent) => {}
                None => return Err(unknown()),
            }
        }
        if found {
            return Ok(());
        }
        id = parent;
    }
    Err(unknown())
}

/// Identitas jendela di bawah penunjuk Linux (id + pid +
/// kelas) untuk dibandingkan dengan ikatan target klik dan
/// kestabilan antar-klik. Field yang tidak terbaca kosong;
/// perbandingan ikatan memperlakukannya tidak cocok.
#[cfg(target_os = "linux")]
fn pointer_identity() -> Result<IkatanTargetKlik, String> {
    reject_wayland("klik")?;
    let unknown = || "jendela di bawah kursor tidak bisa dikenali; klik gagal teknis".to_string();
    let location = capture("xdotool", &["getmouselocation", "--shell"]).ok_or_else(unknown)?;
    let id = location
        .lines()
        .find_map(|l| l.strip_prefix("WINDOW="))
        .ok_or_else(unknown)?
        .trim()
        .to_string();
    if !crate::desktop_state::is_valid_x11_window_id(&id) {
        return Err(unknown());
    }
    let app = capture("xprop", &["-id", &id, "WM_CLASS"])
        .and_then(|raw| crate::desktop_state::parse_wm_class(&raw));
    let process_id = capture("xprop", &["-id", &id, "_NET_WM_PID"])
        .and_then(|raw| crate::desktop_state::parse_xprop_pid(&raw))
        .flatten()
        .filter(|pid| *pid != 0);
    Ok(IkatanTargetKlik {
        window_id: Some(id),
        process_id,
        process_image: None,
        app,
    })
}

/// Posisi kursor Linux terbaca sekarang.
#[cfg(target_os = "linux")]
fn cursor_pos_linux() -> Result<(i32, i32), String> {
    let location = capture_result("xdotool", &["getmouselocation", "--shell"])
        .map_err(|_| "posisi kursor tidak terbaca".to_string())?;
    crate::desktop_state::parse_mouse_location_shell(&location)
        .ok_or_else(|| "posisi kursor tidak terbaca".to_string())
}

/// Pemeriksaan anak jendela di bawah penunjuk: kegagalan alat
/// membaca properti apa pun membuat klik gagal teknis (hanya
/// properti WM_CLASS yang memang absen — `not found.` dengan kode
/// keluar 0 — yang bukan kegagalan). Anak ber-WM_CLASS wajib lolos
/// pemeriksaan penuh yang sama dengan jendela penerima injeksi
/// (`window_allowed`: judul terbaca bukan HUD, pid terbaca);
/// terminal/IDE/peluncur sah langsung jalan. Anak toolkit tanpa kelas
/// adalah bagian aplikasi induk, tetapi judulnya wajib terbaca
/// bukan HUD dan pid-nya wajib terbaca.
#[cfg(target_os = "linux")]
fn child_window_allowed(id: &str) -> Result<(), String> {
    let unknown =
        || "jendela anak di bawah kursor tidak bisa dikenali; klik gagal teknis".to_string();
    let class_raw = capture_result("xprop", &["-id", id, "WM_CLASS"]).map_err(|_| unknown())?;
    match crate::desktop_state::parse_xprop_property(&class_raw, "WM_CLASS") {
        Some(crate::desktop_state::XpropProperty::Present(class)) => {
            window_allowed(id, &class).map(|_| ())
        }
        Some(crate::desktop_state::XpropProperty::Absent) => {
            let title = capture_result("xdotool", &["getwindowname", id]);
            let pid = capture_result("xprop", &["-id", id, "_NET_WM_PID"]).and_then(|raw| {
                crate::desktop_state::parse_xprop_pid(&raw)
                    .ok_or_else(|| "keluaran _NET_WM_PID tidak bisa diurai".to_string())
            });
            let pty = match &pid {
                Ok(Some(pid)) if *pid != 0 => holds_pty(*pid),
                _ => false,
            };
            crate::desktop_state::toolkit_child_verdict(
                title.as_deref().map_err(String::as_str),
                pid.as_ref().map(|pid| *pid).map_err(String::as_str),
                pty,
            )
        }
        None => Err(unknown()),
    }
}

/// Pemeriksaan penuh satu jendela penerima injeksi. Gagal tertutup:
/// judul yang gagal dibaca ditolak (judul kosong yang terbaca sah),
/// dan `_NET_WM_PID` yang tidak terbaca ditolak untuk keyboard/
/// pointer karena kepemilikan pty tidak bisa dibuktikan aman.
/// Mengembalikan judul yang terbaca untuk diikat pemanggil.
#[cfg(target_os = "linux")]
fn window_allowed(id: &str, class: &str) -> Result<String, String> {
    if !crate::desktop_state::is_valid_x11_window_id(id) {
        return Err("id jendela tidak sah; injeksi ditolak".to_string());
    }
    let title = capture_result("xdotool", &["getwindowname", id])
        .map_err(|_| "judul jendela fokus tidak bisa dibaca; injeksi ditolak".to_string())?;
    // Terminal yang diganti nama/kelas tetap memegang pty master.
    // Kegagalan alat, properti absen, dan keluaran tak terurai
    // sama-sama berarti pid tidak terbaca: ditolak.
    let pid = capture_result("xprop", &["-id", id, "_NET_WM_PID"])
        .ok()
        .and_then(|raw| crate::desktop_state::parse_xprop_pid(&raw))
        .flatten()
        .filter(|pid| *pid != 0)
        .ok_or_else(|| {
            "pemilik jendela fokus tidak bisa dikenali (_NET_WM_PID); injeksi ditolak".to_string()
        })?;
    crate::desktop_state::window_verdict(class, &title, pid, holds_pty(pid))?;
    Ok(title)
}

/// Putusan murni fd yang tidak terbaca: curiga memegang pty hanya
/// bila `/proc/{pid}/fd` ditolak (PermissionDenied) padahal uid
/// nyatanya terbukti sama dengan uid SEMAR. Proses se-uid yang fd-nya
/// disembunyikan berarti dumpable-nya mati — exec setuid/setgid
/// (xterm setgid: uid nyata tetap pengguna, yang berubah gid
/// efektif) atau `prctl(PR_SET_DUMPABLE, 0)` — jadi isi fd-nya tidak
/// bisa dibuktikan bebas ptmx dan wajib gagal tertutup, untuk
/// pemilik jendela maupun keturunan mana pun. Sebaliknya proses
/// pengguna lain/root fd-nya memang ditolak karena beda uid, bukan
/// disembunyikan: mencurigainya akan memblokir klik sah ke jendela
/// milik root/pengguna lain dan ke aplikasi yang menelurkan pembantu
/// sistem ber-uid lain, tanpa menangkap terminal samaran se-uid yang
/// jadi ancaman di sini. Uid yang tidak terbaca (proses keburu
/// keluar di tengah pemeriksaan) dan galat selain PermissionDenied
/// (mis. NotFound, proses sudah mati) bukan kecurigaan.
pub fn hidden_pty_fd_suspect(
    error: std::io::ErrorKind,
    real_uid: Option<u32>,
    my_uid: Option<u32>,
) -> bool {
    error == std::io::ErrorKind::PermissionDenied && real_uid.is_some() && real_uid == my_uid
}

/// Apakah proses pemilik jendela atau keturunannya memegang /dev/ptmx.
/// Proses se-uid yang fd-nya disembunyikan (xterm setgid, termasuk
/// sebagai anak/keturunan pemilik) dihitung ya; lihat
/// `hidden_pty_fd_suspect`. `_NET_WM_PID` diisi aplikasi sendiri.
#[cfg(target_os = "linux")]
fn holds_pty(owner: u32) -> bool {
    use std::os::unix::fs::MetadataExt;
    // Dulu daftar (pid, ppid) SELURUH /proc dibangun di muka pada
    // setiap panggilan — dan penjaga klik memanggil ini per anak
    // jendela, jadi satu klik di mesin ramai memindai /proc
    // berkali-kali (durasi membengkak di loop terbebani).
    // Sekarang: periksa pemilik dulu, keturunan ditelusuri lewat
    // /proc/<pid>/task/*/children; pindai penuh hanya cadangan
    // bila berkas children tidak terbaca (konfigurasi kernel /
    // izin), dibangun malas sekali dan dipakai ulang.
    let my_uid = std::fs::metadata("/proc/self").map(|m| m.uid()).ok();
    let mut parents: Option<Vec<(u32, u32)>> = None;
    let mut queue = vec![owner];
    let mut index = 0;
    while index < queue.len() && queue.len() <= 4096 {
        let pid = queue[index];
        index += 1;
        match std::fs::read_dir(format!("/proc/{pid}/fd")) {
            Ok(fds) => {
                let pty = fds.flatten().any(|fd| {
                    std::fs::read_link(fd.path())
                        .is_ok_and(|t| t.ends_with("ptmx") && t.starts_with("/dev"))
                });
                if pty {
                    return true;
                }
            }
            Err(e) => {
                // Pemilik dan keturunan diperlakukan sama: anak
                // setgid pemegang pty tidak boleh lolos hanya karena
                // ia bukan pemilik jendela. Uid nyata hanya dibaca
                // pada PermissionDenied; galat lain bukan kecurigaan.
                let real_uid = if e.kind() == std::io::ErrorKind::PermissionDenied {
                    std::fs::read_to_string(format!("/proc/{pid}/status"))
                        .ok()
                        .and_then(|s| {
                            let line = s.lines().find_map(|l| l.strip_prefix("Uid:"))?;
                            line.split_whitespace().next()?.parse::<u32>().ok()
                        })
                } else {
                    None
                };
                if hidden_pty_fd_suspect(e.kind(), real_uid, my_uid) {
                    return true;
                }
            }
        }
        // Anak langsung dari berkas children tiap thread pemilik.
        let mut anak: Vec<u32> = Vec::new();
        let mut children_terbaca = false;
        if let Ok(tasks) = std::fs::read_dir(format!("/proc/{pid}/task")) {
            for task in tasks.flatten() {
                if let Ok(isi) = std::fs::read_to_string(task.path().join("children")) {
                    children_terbaca = true;
                    anak.extend(isi.split_whitespace().filter_map(|t| t.parse::<u32>().ok()));
                }
            }
        }
        if !children_terbaca {
            // Cadangan: pindai ppid seluruh /proc sekali saja.
            let parents = parents.get_or_insert_with(|| {
                std::fs::read_dir("/proc")
                    .into_iter()
                    .flatten()
                    .flatten()
                    .filter_map(|e| {
                        let pid: u32 = e.file_name().to_str()?.parse().ok()?;
                        let stat = std::fs::read_to_string(e.path().join("stat")).ok()?;
                        let ppid = stat.rsplit_once(')')?.1.split_whitespace().nth(1)?;
                        Some((pid, ppid.parse().ok()?))
                    })
                    .collect()
            });
            anak.extend(
                parents
                    .iter()
                    .filter(|(_, parent)| *parent == pid)
                    .map(|(child, _)| *child),
            );
        }
        for child in anak {
            if !queue.contains(&child) {
                queue.push(child);
            }
        }
    }
    false
}

#[cfg(target_os = "linux")]
impl Desktop for SystemDesktop {
    fn abort(&self) {
        catat_berhenti_darurat();
    }
    fn resume(&self) {
        ABORT.store(false, std::sync::atomic::Ordering::SeqCst);
    }
    fn keyboard_guard(&self) -> Result<(), String> {
        focused_target().map(|_| ())
    }
    fn pointer_guard(&self) -> Result<(), String> {
        pointer_target_allowed()
    }
    fn type_text(&self, text: &str) -> Result<(), String> {
        // Satu karakter per panggilan: id DAN judul fokus dicek tiap
        // karakter (pindah tab HUD di jendela yang sama terdeteksi),
        // pemeriksaan penuh (kelas/pid/pty) tiap 16 karakter. Fokus
        // yang pindah paling banyak meloloskan satu karakter.
        let expected = focused_identity()?;
        let moved = || "fokus berpindah saat mengetik; sisa teks dibatalkan".to_string();
        let mut buf = [0u8; 4];
        for (index, ch) in text.chars().enumerate() {
            if index % 16 == 15 && focused_identity().as_ref() != Ok(&expected) {
                return Err(moved());
            }
            if capture("xdotool", &["getwindowfocus"]).as_ref() != Some(&expected.0)
                || capture("xdotool", &["getwindowname", &expected.0]).as_ref() != Some(&expected.1)
            {
                return Err(moved());
            }
            let part: &str = ch.encode_utf8(&mut buf);
            run_fixed("xdotool", &["type", "--clearmodifiers", "--", part])?;
        }
        if focused_identity().as_ref() != Ok(&expected) {
            return Err(moved());
        }
        Ok(())
    }
    fn press_key(&self, combo: &str) -> Result<(), String> {
        // Guard di dalam, tepat sebelum kirim: fokus yang pindah
        // sebelum eksekusi/audit tidak boleh menerima tombol.
        let expected = focused_identity()?;
        if capture("xdotool", &["getwindowfocus"]).as_ref() != Some(&expected.0)
            || capture("xdotool", &["getwindowname", &expected.0]).as_ref() != Some(&expected.1)
        {
            return Err("fokus berpindah sebelum tombol ditekan; dibatalkan".to_string());
        }
        run_fixed("xdotool", &["key", "--clearmodifiers", &xdotool_key(combo)])
    }
    fn move_mouse(&self, x: i32, y: i32) -> Result<(), String> {
        reject_wayland("gerak kursor")?;
        catat_posisi_kursor_diharapkan(x, y);
        run_fixed(
            "xdotool",
            // Tanpa --sync: xdotool menunggu selamanya bila posisi tak berubah.
            // `--`: koordinat negatif bukan flag xdotool.
            &["mousemove", "--", &x.to_string(), &y.to_string()],
        )?;
        // Verifikasi posisi akhir terbaca: kursor yang
        // terjepit tepi layar/digeser pengguna tidak boleh
        // dilaporkan tiba di tujuan.
        let actual = cursor_pos_linux()?;
        if !cursor_arrived(actual, (x, y)) {
            return Err(format!(
                "kursor tidak tiba di ({x}, {y}); terbaca di ({}, {}), gerakan dibatalkan",
                actual.0, actual.1
            ));
        }
        Ok(())
    }
    fn click_mouse(
        &self,
        button: MouseButton,
        count: u32,
        at: Option<(i32, i32)>,
    ) -> Result<(), String> {
        self.click_mouse_terikat(button, count, at, &IkatanTargetKlik::default())
    }
    fn click_mouse_terikat(
        &self,
        button: MouseButton,
        count: u32,
        at: Option<(i32, i32)>,
        ikatan: &IkatanTargetKlik,
    ) -> Result<(), String> {
        validasi_jumlah_klik(count)?;
        // Klik tengah (tempel clipboard) BERISIKO (label audit) langsung jalan aksi
        // persis; backend menjalankannya langsung.
        let code = button.kode_x11();
        // Klik mendarat di bawah penunjuk, bukan di jendela berfokus.
        // Berkoordinat: posisi lama disimpan sebelum pindah dan
        // dipulihkan bila pemeriksaan di tujuan menolak.
        // Guard sebelum tiap klik: posisi akhir wajib target,
        // jendela bawah penunjuk wajib lolos pemeriksaan,
        // wajib cocok ikatan resolusi bila ada, dan wajib
        // jendela yang sama dengan klik pertama urutan ini.
        let teramati_pertama = std::cell::RefCell::new(None::<IkatanTargetKlik>);
        click_with_cursor_restore(
            at,
            count,
            || {
                reject_wayland("klik")?;
                cursor_pos_linux()
                    .map_err(|_| "posisi kursor tidak terbaca; klik berkoordinat ditolak".to_string())
            },
            |x, y| self.move_mouse(x, y),
            |x, y| {
                // Posisi lama bisa negatif (monitor lain): `--`
                // menghentikan penguraian flag xdotool.
                run_fixed(
                    "xdotool",
                    &["mousemove", "--", &x.to_string(), &y.to_string()],
                )
            },
            || {
                if let Some(target) = at {
                    let actual = cursor_pos_linux()?;
                    if !cursor_arrived(actual, target) {
                        return Err(format!(
                            "kursor tidak tiba di koordinat klik ({}, {}); terbaca di ({}, {}), klik dibatalkan",
                            target.0, target.1, actual.0, actual.1
                        ));
                    }
                }
                pointer_target_allowed()?;
                let teramati = pointer_identity()?;
                if !ikatan.kosong() && !ikatan.cocok(&teramati) {
                    return Err(
                        "jendela di bawah kursor bukan target terikat hasil resolusi; klik dibatalkan"
                            .to_string(),
                    );
                }
                let mut pertama = teramati_pertama.borrow_mut();
                match &*pertama {
                    None => *pertama = Some(teramati),
                    Some(sebelumnya) if sebelumnya.window_id != teramati.window_id => {
                        return Err(
                            "jendela di bawah kursor berganti di tengah urutan klik; sisa klik dibatalkan"
                                .to_string(),
                        );
                    }
                    _ => {}
                }
                Ok(())
            },
            || run_fixed("xdotool", &["click", code]),
        )
    }
    fn scroll(&self, clicks: i32) -> Result<(), String> {
        validasi_gulir(clicks)?;
        // Roda mendarat di jendela bawah kursor: terminal/HUD ditolak.
        pointer_target_allowed()?;
        let code = if clicks >= 0 { "5" } else { "4" };
        run_fixed(
            "xdotool",
            &[
                "click",
                "--repeat",
                &clicks.unsigned_abs().to_string(),
                code,
            ],
        )
    }
    fn focus_app(&self, name: &str) -> Result<(), String> {
        reject_wayland("fokus aplikasi")?;
        // Nama dicocokkan harfiah: metakarakter regex di-escape agar
        // tidak menangkap jendela lain (defense-in-depth).
        let pattern = format!("^{}$", crate::desktop_state::escape_regex_literal(name));
        let ids = capture(
            "xdotool",
            &["search", "--onlyvisible", "--class", "--classname", &pattern],
        )
        .ok_or_else(|| format!("jendela {name} tidak ditemukan"))?;
        let ids: Vec<&str> = ids
            .split_whitespace()
            .filter(|id| crate::desktop_state::is_valid_x11_window_id(id))
            .collect();
        let Some(&target) = ids.first() else {
            return Err(format!("jendela {name} tidak ditemukan"));
        };
        run_fixed("xdotool", &["windowactivate", "--sync", target])?;
        // Baca balik: fokus terbaca wajib jendela target itu,
        // bukan sekadar perintah terkirim.
        for _ in 0..10 {
            if capture("xdotool", &["getwindowfocus"]).as_deref() == Some(target) {
                return Ok(());
            }
            std::thread::sleep(std::time::Duration::from_millis(20));
        }
        Err(format!(
            "permintaan fokus {name} terkirim tetapi jendela berfokus terbaca bukan targetnya; tidak terverifikasi"
        ))
    }
    fn close_app(&self, name: &str) -> Result<(), String> {
        reject_wayland("tutup aplikasi")?;
        // `xdotool windowclose` menghancurkan jendela (data belum
        // tersimpan hilang). `wmctrl -c` hanya MEMINTA tutup, sehingga
        // aplikasi masih bisa menampilkan dialog simpan.
        resolve_program("wmctrl").map_err(|_| {
            "tutup aplikasi butuh wmctrl; ditolak agar data tidak hilang".to_string()
        })?;
        let pattern = format!("^{}$", crate::desktop_state::escape_regex_literal(name));
        let ids = capture(
            "xdotool",
            &[
                "search",
                "--onlyvisible",
                "--class",
                "--classname",
                &pattern,
            ],
        )
        .ok_or_else(|| format!("jendela {name} tidak ditemukan"))?;
        let semua: Vec<&str> = ids
            .split_whitespace()
            .filter(|id| crate::desktop_state::is_valid_x11_window_id(id))
            .collect();
        let terpotong = semua.len() > 100;
        let mut closed = 0usize;
        let mut last_err = None;
        for raw in semua.iter().take(100) {
            if let Some(id) = crate::desktop_state::parse_x11_window_id(raw) {
                match run_fixed("wmctrl", &["-i", "-c", &format!("0x{id:08x}")]) {
                    Ok(()) => closed += 1,
                    Err(e) => last_err = Some(e),
                }
            }
        }
        if closed == 0 {
            return Err(last_err.unwrap_or_else(|| format!("jendela {name} tidak ditemukan")));
        }
        if terpotong {
            return Err(format!(
                "permintaan tutup terkirim ke {closed} jendela {name}, tetapi enumerasi terpotong di 100 dari {} jendela; sisanya belum diminta tutup",
                semua.len()
            ));
        }
        // Ok di sini berarti permintaan tutup terkirim;
        // jendela bisa masih ada (dialog simpan) dan
        // pemanggil memverifikasi hilangnya dari snapshot.
        Ok(())
    }
    fn volume(&self, action: VolumeAction) -> Result<(), String> {
        // Bisu terpisah pactl (level tidak disentuh), lalu
        // verifikasi baca-balik terhadap sasaran persis
        // ±toleransi. Keadaan sebelum yang tidak terbaca
        // membatalkan sebelum aksi: hasilnya tidak akan
        // pernah diklaim terverifikasi.
        let sebelum = self.volume_status().map_err(|e| {
            format!("volume sebelum aksi tidak terbaca, aksi tidak dijalankan agar tidak diklaim terverifikasi: {e}")
        })?;
        let sasaran = sasaran_volume_persen(sebelum.percent, action);
        match action {
            VolumeAction::Up | VolumeAction::Down => {
                // Per kanal sebanding dari persen kanal
                // terbaca, supaya keseimbangan tidak diratakan.
                let raw = capture("pactl", &["get-sink-volume", "@DEFAULT_SINK@"])
                    .ok_or("pactl tidak bisa membaca volume per kanal")?;
                let kanal = persen_kanal_pactl(&raw);
                let maks = kanal.iter().copied().max().unwrap_or(0);
                let tujuan: Vec<String> = if kanal.is_empty() || maks == 0 {
                    vec![format!("{sasaran}%")]
                } else {
                    kanal
                        .iter()
                        .map(|c| {
                            let v = (u32::from(*c) * u32::from(sasaran)
                                + u32::from(maks) / 2)
                                / u32::from(maks);
                            format!("{v}%")
                        })
                        .collect()
                };
                let mut args: Vec<&str> = vec!["set-sink-volume", "@DEFAULT_SINK@"];
                args.extend(tujuan.iter().map(String::as_str));
                run_fixed("pactl", &args)?;
                if action == VolumeAction::Up && sasaran > 0 {
                    // Naik melepas bisu; turun tidak pernah.
                    run_fixed("pactl", &["set-sink-mute", "@DEFAULT_SINK@", "0"])?;
                }
            }
            VolumeAction::Mute => run_fixed("pactl", &["set-sink-mute", "@DEFAULT_SINK@", "1"])?,
            VolumeAction::Unmute => {
                run_fixed("pactl", &["set-sink-mute", "@DEFAULT_SINK@", "0"])?;
                if sebelum.percent == 0 {
                    // Bisu dilepas tetapi level nol tetap
                    // senyap: naikkan ke 30% supaya ada suara.
                    run_fixed("pactl", &["set-sink-volume", "@DEFAULT_SINK@", "30%"])?;
                }
            }
            VolumeAction::MuteToggle => {
                run_fixed("pactl", &["set-sink-mute", "@DEFAULT_SINK@", "toggle"])?
            }
        }
        let sesudah = self.volume_status()?;
        let cocok = match action {
            VolumeAction::Mute => sesudah.muted,
            VolumeAction::Unmute => !sesudah.muted && sesudah.percent > 0,
            VolumeAction::MuteToggle => sesudah.muted != sebelum.muted,
            VolumeAction::Up => {
                volume_tercapai(sesudah.percent, sasaran) && !sesudah.muted
            }
            VolumeAction::Down => {
                volume_tercapai(sesudah.percent, sasaran)
                    && (!sebelum.muted || sesudah.muted)
            }
        };
        if !cocok {
            return Err(format!(
                "volume {} tidak terverifikasi: terbaca {}%{} sesudah aksi (sasaran {}%)",
                action.label(),
                sesudah.percent,
                if sesudah.muted { " (bisu)" } else { "" },
                sasaran
            ));
        }
        Ok(())
    }
    fn windows(&self) -> Result<Vec<WindowSnapshot>, String> {
        Ok(self.windows_with_truncation()?.0)
    }
    fn windows_with_truncation(&self) -> Result<(Vec<WindowSnapshot>, bool), String> {
        reject_wayland("daftar jendela")?;
        use crate::desktop_state::{parse_geometry_shell, parse_wm_class, MAX_WINDOW_TITLE_BYTES};
        // xdotool wajib ada; tanpa itu gagal jelas, bukan daftar kosong.
        resolve_program("xdotool")?;
        let ids = capture("xdotool", &["search", "--onlyvisible", "--name", ".*"])
            .ok_or("xdotool tidak bisa membaca jendela (layar X11 mungkin tidak tersedia)")?;
        let focused_id = capture("xdotool", &["getwindowfocus"]).unwrap_or_default();
        let semua_id: Vec<&str> = ids.split_whitespace().collect();
        let terpotong = semua_id.len() > 200;
        let mut windows = Vec::new();
        for id in semua_id.into_iter().take(200) {
            // Id bukan numerik tidak pernah diteruskan sebagai argumen.
            if !crate::desktop_state::is_valid_x11_window_id(id) {
                continue;
            }
            let title = capture("xdotool", &["getwindowname", id]).unwrap_or_default();
            let title: String = title.chars().take(MAX_WINDOW_TITLE_BYTES).collect();
            let app = capture("xprop", &["-id", id, "WM_CLASS"])
                .and_then(|raw| parse_wm_class(&raw))
                .unwrap_or_else(|| "tidak-dikenal".to_string());
            let bounds = capture("xdotool", &["getwindowgeometry", "--shell", id])
                .and_then(|raw| parse_geometry_shell(&raw));
            windows.push(WindowSnapshot {
                id: id.to_string(),
                app,
                title,
                focused: id == focused_id,
                bounds,
            });
        }
        Ok((windows, terpotong))
    }
    fn elements(&self) -> Result<Vec<ElementSnapshot>, String> {
        crate::atspi::elements().map_err(|e| e.to_string())
    }
    fn grounding_elements_with_truncation(&self) -> Result<(Vec<GroundingElement>, bool), String> {
        let (elements, truncated) =
            crate::atspi::elements_with_truncation().map_err(|e| e.to_string())?;
        let windows = self.windows().unwrap_or_default();
        let grounding = elements
            .into_iter()
            .map(|element| {
                let window = windows
                    .iter()
                    .find(|window| window.id == element.window_id)
                    .cloned();
                let mut item = GroundingElement::new(element);
                item.window = window;
                item
            })
            .collect();
        Ok((grounding, truncated))
    }
    fn activate_element(&self, identity: &ElementIdentity) -> Result<(), String> {
        if !identity.siap_untuk_aksi() {
            return Err(
                "identitas elemen tidak stabil (tanpa id elemen dan tanpa bounds); aktivasi batal agar tidak mengenai elemen pengganti"
                    .to_string(),
            );
        }
        crate::atspi::activate(identity).map_err(|e| e.to_string())
    }
    fn type_in_element(&self, identity: &ElementIdentity, text: &str) -> Result<(), String> {
        if !identity.siap_untuk_aksi() {
            return Err(
                "identitas elemen tidak stabil (tanpa id elemen dan tanpa bounds); ketik batal agar tidak mengenai kolom pengganti"
                    .to_string(),
            );
        }
        crate::atspi::type_in(identity, text).map_err(|e| e.to_string())
    }
    fn screenshot_png(&self) -> Result<Vec<u8>, String> {
        reject_wayland("tangkap layar")?;
        // Monitor primer saja: geometri primer dari xrandr,
        // lalu crop persis area itu. Tanpa geometri primer
        // terbaca, tangkapan semua monitor tidak dilabeli
        // primer — gagal jujur.
        let raw = capture_result("xrandr", &["--query"]).map_err(|e| {
            format!("geometri monitor primer tidak terbaca (butuh xrandr): {e}")
        })?;
        let (x, y, w, h) = parse_xrandr_primer(&raw).ok_or(
            "monitor primer tidak terbaca dari xrandr; tangkapan tidak dilabeli primer",
        )?;
        let crop = format!("{w}x{h}{x:+}{y:+}");
        capture_bytes(
            "import",
            &["-window", "root", "-crop", &crop, "+repage", "png:-"],
            crate::desktop_state::MAX_SCREENSHOT_BYTES,
        )
    }
    fn screenshot_gray(&self) -> Result<Option<crate::visual::GrayImage>, String> {
        reject_wayland("tangkap layar")?;
        // Area monitor primer saja (sama seperti screenshot_png)
        // supaya koordinat grounding tidak bergeser monitor lain.
        let raw = capture_result("xrandr", &["--query"]).map_err(|e| {
            format!("geometri monitor primer tidak terbaca (butuh xrandr): {e}")
        })?;
        let (x, y, w, h) = parse_xrandr_primer(&raw).ok_or(
            "monitor primer tidak terbaca dari xrandr; tangkapan grayscale dibatalkan",
        )?;
        let crop = format!("{w}x{h}{x:+}{y:+}");
        // ImageMagick `import` menulis PGM ke stdout: format yang
        // dibaca decoder visual murni Rust tanpa dependensi PNG.
        let bytes = capture_bytes(
            "import",
            &["-window", "root", "-crop", &crop, "+repage", "pgm:-"],
            crate::desktop_state::MAX_SCREENSHOT_BYTES,
        )?;
        crate::visual::decode_pgm(&bytes)
            .map(Some)
            .map_err(|e| format!("screenshot grayscale tidak terbaca: {e}"))
    }
    fn volume_status(&self) -> Result<VolumeStatus, String> {
        use crate::desktop_state::{parse_pactl_mute, parse_pactl_volume};
        resolve_program("pactl")?;
        let volume = capture("pactl", &["get-sink-volume", "@DEFAULT_SINK@"])
            .and_then(|raw| parse_pactl_volume(&raw))
            .ok_or("pactl tidak bisa membaca volume (PulseAudio/PipeWire mungkin tidak jalan)")?;
        let muted = capture("pactl", &["get-sink-mute", "@DEFAULT_SINK@"])
            .and_then(|raw| parse_pactl_mute(&raw))
            .ok_or("pactl tidak bisa membaca keadaan bisu")?;
        Ok(VolumeStatus {
            percent: volume,
            muted,
        })
    }
    fn switch_tab(&self, next: bool, index: Option<u8>) -> Result<(), String> {
        // Penjaga fokus yang sama dengan keyboard: pindah tab di
        // terminal/HUD ditolak, bukan ditebak.
        let expected = focused_identity()?;
        if capture("xdotool", &["getwindowfocus"]).as_ref() != Some(&expected.0) {
            return Err("fokus berpindah sebelum tab dipindah; dibatalkan".to_string());
        }
        let combo = match index {
            Some(n) if (1..=9).contains(&n) => format!("ctrl+{n}"),
            Some(_) => return Err("nomor tab wajib 1-9".to_string()),
            None if next => "ctrl+Tab".to_string(),
            None => "ctrl+shift+Tab".to_string(),
        };
        run_fixed("xdotool", &["key", "--clearmodifiers", &combo])
    }
    fn close_tab(&self) -> Result<(), String> {
        let expected = focused_identity()?;
        if capture("xdotool", &["getwindowfocus"]).as_ref() != Some(&expected.0)
            || capture("xdotool", &["getwindowname", &expected.0]).as_ref() != Some(&expected.1)
        {
            return Err("fokus/judul berpindah sebelum tab ditutup; dibatalkan".to_string());
        }
        run_fixed("xdotool", &["key", "--clearmodifiers", "ctrl+w"])
    }
    fn copy_to_clipboard(&self, text: &str) -> Result<(), String> {
        // Wayland: wl-copy. X11: xclip lalu xsel. Teks lewat stdin,
        // tidak pernah argv/skrip. Tanpa alat: gagal jujur.
        if std::env::var_os("WAYLAND_DISPLAY").is_some() {
            return run_with_stdin("wl-copy", &[], text)
                .map_err(|e| format!("salin ke clipboard gagal: {e}"));
        }
        run_with_stdin("xclip", &["-selection", "clipboard", "-i"], text)
            .or_else(|_| run_with_stdin("xsel", &["--clipboard", "--input"], text))
            .map_err(|e| {
                format!("salin ke clipboard gagal (butuh xclip/xsel di X11 atau wl-copy di Wayland): {e}")
            })
    }
    fn activate_window(&self, id: &str) -> Result<(), String> {
        reject_wayland("aktifkan jendela")?;
        if !crate::desktop_state::is_valid_x11_window_id(id) {
            return Err("id jendela tidak sah; aktivasi ditolak".to_string());
        }
        run_fixed("xdotool", &["windowactivate", "--sync", id])?;
        for _ in 0..10 {
            if capture("xdotool", &["getwindowfocus"]).as_deref() == Some(id) {
                return Ok(());
            }
            std::thread::sleep(std::time::Duration::from_millis(20));
        }
        Err(
            "permintaan aktivasi jendela terkirim tetapi fokus terbaca bukan jendela itu; tidak terverifikasi"
                .to_string(),
        )
    }
    fn close_window(&self, id: &str) -> Result<(), String> {
        reject_wayland("tutup jendela")?;
        if !crate::desktop_state::is_valid_x11_window_id(id) {
            return Err("id jendela tidak sah; tutup ditolak".to_string());
        }
        resolve_program("wmctrl").map_err(|_| {
            "tutup jendela butuh wmctrl; ditolak agar data tidak hilang".to_string()
        })?;
        let numeric: u64 = crate::desktop_state::parse_x11_window_id(id)
            .ok_or_else(|| "id jendela tidak sah; tutup ditolak".to_string())?;
        // Jendela wajib masih ada sebelum diminta tutup.
        if capture_result("xdotool", &["getwindowname", id]).is_err() {
            return Err("jendela yang diminta tutup sudah tidak ada".to_string());
        }
        // wmctrl -c hanya MEMINTA tutup: aplikasi bisa menampilkan
        // dialog simpan, data tidak dihancurkan diam-diam. Ok =
        // permintaan terkirim; pemanggil memverifikasi hilangnya.
        run_fixed("wmctrl", &["-i", "-c", &format!("0x{numeric:08x}")])
    }
    fn set_volume_percent(&self, percent: u8) -> Result<(), String> {
        let percent = validasi_persen_volume(percent)?;
        // Per kanal sebanding supaya keseimbangan tidak
        // diratakan: kanal terkeras ke sasaran, lain ikut.
        let raw = capture("pactl", &["get-sink-volume", "@DEFAULT_SINK@"])
            .ok_or("pactl tidak bisa membaca volume untuk atur persen")?;
        let kanal = persen_kanal_pactl(&raw);
        let maks = kanal.iter().copied().max().unwrap_or(0);
        let sasaran: Vec<String> = if kanal.is_empty() || maks == 0 {
            vec![format!("{percent}%")]
        } else {
            kanal
                .iter()
                .map(|c| {
                    let v = (u32::from(*c) * u32::from(percent) + u32::from(maks) / 2)
                        / u32::from(maks);
                    format!("{v}%")
                })
                .collect()
        };
        let mut args: Vec<&str> = vec!["set-sink-volume", "@DEFAULT_SINK@"];
        args.extend(sasaran.iter().map(String::as_str));
        run_fixed("pactl", &args)
            .map_err(|e| format!("volume {percent} persen tidak tercapai: {e}"))?;
        if percent > 0 {
            run_fixed("pactl", &["set-sink-mute", "@DEFAULT_SINK@", "0"])
                .map_err(|e| format!("volume {percent} persen tidak tercapai: {e}"))?;
        }
        let terbaca = self.volume_status()?;
        if !volume_tercapai(terbaca.percent, u16::from(percent))
            || (percent > 0 && terbaca.muted)
        {
            return Err(format!(
                "volume diatur ke {percent}% tetapi terbaca {}%",
                terbaca.percent
            ));
        }
        Ok(())
    }
    fn brightness_percent(&self) -> Result<u8, String> {
        let raw = capture_result("brightnessctl", &["-m"])
            .map_err(|e| format!("kecerahan tidak bisa dibaca (butuh brightnessctl): {e}"))?;
        // Format mesin: perangkat,kelas,saat_ini,persen,maksimum
        let percent_field = raw
            .split(',')
            .nth(3)
            .ok_or("keluaran brightnessctl tidak bisa diurai")?;
        percent_field
            .trim()
            .strip_suffix('%')
            .and_then(|n| n.parse::<u32>().ok())
            .filter(|n| *n <= 100)
            .map(|n| n as u8)
            .ok_or_else(|| "keluaran brightnessctl tidak bisa diurai".to_string())
    }
    fn set_brightness_percent(&self, percent: u8) -> Result<(), String> {
        run_fixed("brightnessctl", &["set", &format!("{percent}%")]).map_err(|e| {
            format!("kecerahan {percent} persen tidak tercapai (butuh brightnessctl): {e}")
        })
    }
    fn set_do_not_disturb(&self, on: bool) -> Result<(), String> {
        // GNOME: show-banners false = jangan ganggu menyala.
        run_fixed(
            "gsettings",
            &[
                "set",
                "org.gnome.desktop.notifications",
                "show-banners",
                if on { "false" } else { "true" },
            ],
        )
        .map_err(|e| format!("jangan ganggu tidak tercapai (butuh gsettings GNOME): {e}"))
    }
    fn do_not_disturb_status(&self) -> Result<bool, String> {
        let raw = capture_result(
            "gsettings",
            &["get", "org.gnome.desktop.notifications", "show-banners"],
        )
        .map_err(|e| {
            format!("status jangan ganggu tidak bisa dibaca (butuh gsettings GNOME): {e}")
        })?;
        match raw.trim() {
            "false" => Ok(true),
            "true" => Ok(false),
            _ => Err("keluaran gsettings jangan ganggu tidak bisa diurai".to_string()),
        }
    }
    fn media_control(&self, action: MediaAction) -> Result<(), String> {
        let verb = match action {
            MediaAction::Play => "play",
            MediaAction::Pause => "pause",
            MediaAction::PlayPause => "play-pause",
            MediaAction::Next => "next",
            MediaAction::Previous => "previous",
        };
        run_fixed("playerctl", &[verb]).map_err(|e| {
            format!(
                "media {} tidak tercapai (butuh playerctl dan pemutar aktif): {e}",
                action.label()
            )
        })
    }
    fn media_status(&self) -> Result<String, String> {
        capture_result("playerctl", &["status"])
            .map_err(|e| format!("status media tidak bisa dibaca (butuh playerctl): {e}"))
    }
    fn lock_screen(&self) -> Result<(), String> {
        run_fixed("loginctl", &["lock-session"])
            .or_else(|_| run_fixed("xdg-screensaver", &["lock"]))
            .map_err(|e| {
                format!("kunci layar tidak tercapai (butuh loginctl atau xdg-screensaver): {e}")
            })
    }
    fn shutdown(&self) -> Result<(), String> {
        run_fixed("loginctl", &["poweroff"])
            .or_else(|_| run_fixed("systemctl", &["poweroff"]))
            .map_err(|e| format!("matikan laptop tidak tercapai (butuh loginctl/systemctl): {e}"))
    }
    fn restart(&self) -> Result<(), String> {
        run_fixed("loginctl", &["reboot"])
            .or_else(|_| run_fixed("systemctl", &["reboot"]))
            .map_err(|e| {
                format!("nyalakan ulang laptop tidak tercapai (butuh loginctl/systemctl): {e}")
            })
    }
    fn set_dark_mode(&self, on: bool) -> Result<(), String> {
        run_fixed(
            "gsettings",
            &[
                "set",
                "org.gnome.desktop.interface",
                "color-scheme",
                if on { "prefer-dark" } else { "default" },
            ],
        )
        .map_err(|e| format!("mode gelap tidak tercapai (butuh gsettings GNOME): {e}"))
    }
    fn dark_mode_status(&self) -> Result<bool, String> {
        let raw = capture_result(
            "gsettings",
            &["get", "org.gnome.desktop.interface", "color-scheme"],
        )
        .map_err(|e| format!("status mode gelap tidak bisa dibaca (butuh gsettings GNOME): {e}"))?;
        Ok(raw.contains("prefer-dark"))
    }
    fn set_radio(&self, target: RadioTarget, on: bool) -> Result<(), String> {
        // Jalur utama alat pengelola radio distro; rfkill jadi
        // cadangan bila alat utama tidak ada/gagal. Kegagalan
        // hak akses dilaporkan apa adanya, bukan ditolak.
        let nyala = if on { "on" } else { "off" };
        let hasil = match target {
            RadioTarget::Wifi => run_fixed("nmcli", &["radio", "wifi", nyala])
                .or_else(|_| run_fixed("rfkill", &[if on { "unblock" } else { "block" }, "wifi"])),
            RadioTarget::Bluetooth => run_fixed("bluetoothctl", &["power", nyala]).or_else(|_| {
                run_fixed(
                    "rfkill",
                    &[if on { "unblock" } else { "block" }, "bluetooth"],
                )
            }),
            RadioTarget::Airplane => {
                // Mode pesawat nyala = semua radio diblokir.
                run_fixed("rfkill", &[if on { "block" } else { "unblock" }, "all"]).or_else(|_| {
                    run_fixed("nmcli", &["radio", "all", if on { "off" } else { "on" }])
                })
            }
            RadioTarget::Hotspot => {
                // Profil hotspot tersimpan bernama "Hotspot"
                // (bawaan NetworkManager). Tanpa profil itu SEMAR
                // tidak mengarang SSID/sandi hotspot terbuka;
                // kegagalannya dilaporkan jujur.
                run_fixed(
                    "nmcli",
                    &["connection", if on { "up" } else { "down" }, "Hotspot"],
                )
            }
        };
        hasil.map_err(|e| {
            format!(
                "{} {} tidak tercapai (butuh nmcli/bluetoothctl/rfkill; profil hotspot tersimpan untuk hotspot): {e}",
                target.label(),
                if on { "nyala" } else { "mati" }
            )
        })
    }
    fn radio_status(&self, target: RadioTarget) -> Result<bool, String> {
        let tidak_terbaca = |e: String| {
            format!(
                "status {} tidak bisa dibaca (butuh nmcli/bluetoothctl/rfkill): {e}",
                target.label()
            )
        };
        match target {
            RadioTarget::Wifi => {
                let raw = capture_result("nmcli", &["radio", "wifi"]).map_err(tidak_terbaca)?;
                parse_nmcli_radio(&raw)
                    .ok_or_else(|| "keluaran nmcli radio wifi tidak bisa diurai".to_string())
            }
            RadioTarget::Bluetooth => {
                let raw = capture_result("bluetoothctl", &["show"]).map_err(tidak_terbaca)?;
                parse_bluetoothctl_powered(&raw)
                    .ok_or_else(|| "keluaran bluetoothctl show tidak bisa diurai".to_string())
            }
            RadioTarget::Airplane => {
                let raw = capture_result("rfkill", &["list"]).map_err(tidak_terbaca)?;
                parse_rfkill_airplane(&raw)
                    .ok_or_else(|| "keluaran rfkill list tidak bisa diurai".to_string())
            }
            RadioTarget::Hotspot => {
                let raw = capture_result(
                    "nmcli",
                    &["-t", "-f", "NAME", "connection", "show", "--active"],
                )
                .map_err(tidak_terbaca)?;
                Ok(parse_nmcli_hotspot_active(&raw))
            }
        }
    }
    fn battery_status(&self) -> Result<BatteryInfo, String> {
        // /sys/class/power_supply/BAT*/capacity + status. Tanpa
        // baterai terbaca: jujur tidak tersedia, tidak mengarang.
        let root = std::path::Path::new("/sys/class/power_supply");
        let entries = std::fs::read_dir(root)
            .map_err(|_| "baterai tidak bisa dibaca di mesin ini".to_string())?;
        let mut names: Vec<String> = entries
            .flatten()
            .map(|e| e.file_name().to_string_lossy().into_owned())
            .filter(|n| n.starts_with("BAT"))
            .collect();
        names.sort();
        for name in names {
            let dir = root.join(&name);
            let capacity = std::fs::read_to_string(dir.join("capacity"))
                .ok()
                .and_then(|raw| raw.trim().parse::<u32>().ok())
                .filter(|n| *n <= 100);
            if let Some(percent) = capacity {
                let status = std::fs::read_to_string(dir.join("status"))
                    .map(|raw| raw.trim().to_string())
                    .unwrap_or_else(|_| "tidak diketahui".to_string());
                return Ok(BatteryInfo {
                    percent: percent as u8,
                    status,
                });
            }
        }
        Err(
            "baterai tidak ditemukan di mesin ini (tidak ada BAT* di /sys/class/power_supply)"
                .to_string(),
        )
    }
    fn wifi_status(&self) -> Result<WifiInfo, String> {
        let raw = capture_result("nmcli", &["-t", "-f", "active,ssid", "dev", "wifi"])
            .map_err(|e| format!("keadaan wifi tidak bisa dibaca: {e}"))?;
        Ok(WifiInfo {
            ssid: parse_nmcli_wifi_ssid(&raw),
        })
    }
    fn screenshot_window_png(&self, window_id: &str) -> Result<Vec<u8>, String> {
        // Id terikat target divalidasi sebelum proses apa pun
        // dijalankan, lalu dipakai apa adanya sebagai argumen
        // `import -window`. Tanpa getwindowfocus ulang: fokus yang
        // pindah sesudah check_bound_window tidak mengalihkan
        // tangkapan ke jendela lain.
        if !crate::desktop_state::is_valid_x11_window_id(window_id) {
            return Err(
                "id jendela terikat tidak valid; tangkap layar jendela ditolak".to_string(),
            );
        }
        reject_wayland("tangkap layar jendela")?;
        capture_bytes(
            "import",
            &["-window", window_id, "png:-"],
            crate::desktop_state::MAX_SCREENSHOT_BYTES,
        )
    }
    fn screenshot_area_png(&self, x: u32, y: u32, w: u32, h: u32) -> Result<Vec<u8>, String> {
        reject_wayland("tangkap layar area")?;
        if w == 0 || h == 0 || w > 8192 || h > 8192 || x > 16384 || y > 16384 {
            return Err("area tangkapan layar di luar batas".to_string());
        }
        let crop = format!("{w}x{h}+{x}+{y}");
        capture_bytes(
            "import",
            &["-window", "root", "-crop", &crop, "+repage", "png:-"],
            crate::desktop_state::MAX_SCREENSHOT_BYTES,
        )
    }
    fn notify_local(&self, title: &str) -> Result<(), String> {
        // Judul generik saja; label pemilik tinggal di HUD.
        run_fixed(
            "notify-send",
            &["--", title, "Lihat HUD SEMAR untuk rinciannya."],
        )
    }
    fn open_settings(&self, page: SettingsPage) -> Result<(), String> {
        let gnome = match page {
            SettingsPage::General => "info-overview",
            SettingsPage::Wifi => "wifi",
            SettingsPage::Bluetooth => "bluetooth",
            SettingsPage::Sound => "sound",
            SettingsPage::Display => "display",
            SettingsPage::Battery => "power",
            SettingsPage::Privacy => "privacy",
        };
        spawn_detached("gnome-control-center", &[gnome])
            .or_else(|_| spawn_detached("kcmshell6", &[]))
            .or_else(|_| spawn_detached("kcmshell5", &[]))
    }
}

#[cfg(target_os = "linux")]
fn xdotool_key(combo: &str) -> String {
    combo
        .split('+')
        .map(|part| match part {
            "ctrl" => "ctrl",
            "alt" => "alt",
            "shift" => "shift",
            "win" | "super" | "cmd" => "super",
            "enter" => "Return",
            "esc" => "Escape",
            "tab" => "Tab",
            "space" => "space",
            "backspace" => "BackSpace",
            "delete" => "Delete",
            "home" => "Home",
            "end" => "End",
            "pageup" => "Prior",
            "pagedown" => "Next",
            "up" => "Up",
            "down" => "Down",
            "left" => "Left",
            "right" => "Right",
            // Keysym F1..F12 peka kapital; "f5" diabaikan diam-diam.
            "f1" => "F1",
            "f2" => "F2",
            "f3" => "F3",
            "f4" => "F4",
            "f5" => "F5",
            "f6" => "F6",
            "f7" => "F7",
            "f8" => "F8",
            "f9" => "F9",
            "f10" => "F10",
            "f11" => "F11",
            "f12" => "F12",
            other => other,
        })
        .collect::<Vec<_>>()
        .join("+")
}

#[cfg(target_os = "macos")]
/// Identitas aplikasi aktif macOS (nama + unix id proses)
/// dari System Events. `None` field = tidak terbaca.
fn identitas_aplikasi_aktif_macos() -> Result<(String, String), String> {
    let raw = capture_result(
        "osascript",
        &[
            "-e",
            "tell application \"System Events\" to set p to first application process whose frontmost is true",
            "-e",
            "return (name of p) & \"|\" & (unix id of p)",
        ],
    )
    .map_err(|e| format!("identitas aplikasi aktif macOS tidak terbaca: {e}"))?;
    let (nama, pid) = raw
        .rsplit_once('|')
        .ok_or_else(|| "identitas aplikasi aktif macOS tidak bisa diurai".to_string())?;
    if nama.trim().is_empty() || pid.trim().parse::<u32>().is_err() {
        return Err("identitas aplikasi aktif macOS tidak bisa diurai".to_string());
    }
    Ok((nama.trim().to_string(), pid.trim().to_string()))
}

#[cfg(target_os = "macos")]
fn volume_macos() -> Result<(u16, bool), String> {
    let raw = capture_result("osascript", &["-e", "get volume settings"])
        .map_err(|e| format!("volume macOS tidak terbaca: {e}"))?;
    parse_volume_macos(&raw)
        .ok_or_else(|| "keluaran volume macOS tidak bisa diurai".to_string())
}

#[cfg(target_os = "macos")]
impl Desktop for SystemDesktop {
    fn abort(&self) {
        catat_berhenti_darurat();
    }
    fn resume(&self) {
        ABORT.store(false, std::sync::atomic::Ordering::SeqCst);
    }
    fn keyboard_guard(&self) -> Result<(), String> {
        // Identitas aplikasi aktif wajib terbaca; tanpa itu
        // penerima ketikan tidak dikenal.
        identitas_aplikasi_aktif_macos().map(|_| ())
    }
    fn type_text(&self, text: &str) -> Result<(), String> {
        // Identitas aplikasi aktif diikat sebelum ketik dan
        // dicek ulang antar-potongan kecil: aplikasi yang
        // berganti di tengah ketikan membatalkan sisanya.
        // Residu jujur: potongan teks masih lewat argv
        // osascript (terlihat daftar proses pengguna yang
        // sama). Jalur tanpa argv yang setara tidak ada di
        // AppleScript keystroke: stdin osascript adalah
        // skripnya, clipboard mengubah clipboard pemilik,
        // berkas sementara menulis teks ke disk. Teks tidak
        // pernah disisipkan ke skrip.
        let diharapkan = identitas_aplikasi_aktif_macos()?;
        let mut potongan = String::new();
        let mut jumlah = 0usize;
        let mut kirim = |potongan: &str| -> Result<(), String> {
            if identitas_aplikasi_aktif_macos()? != diharapkan {
                return Err(
                    "aplikasi aktif berganti saat mengetik; sisa teks dibatalkan".to_string(),
                );
            }
            run_fixed(
                "osascript",
                &[
                    "-e",
                    "on run argv",
                    "-e",
                    "tell application \"System Events\" to keystroke (item 1 of argv)",
                    "-e",
                    "end run",
                    "--",
                    potongan,
                ],
            )
        };
        for ch in text.chars() {
            potongan.push(ch);
            jumlah += 1;
            if jumlah >= 16 {
                kirim(&potongan)?;
                potongan.clear();
                jumlah = 0;
            }
        }
        if !potongan.is_empty() {
            kirim(&potongan)?;
        }
        if identitas_aplikasi_aktif_macos()? != diharapkan {
            return Err(
                "aplikasi aktif berganti saat mengetik; hasil ketikan tidak pasti".to_string(),
            );
        }
        Ok(())
    }
    fn press_key(&self, combo: &str) -> Result<(), String> {
        let code = mac_key_code(combo)
            .ok_or_else(|| format!("tombol '{combo}' belum didukung di macOS"))?;
        let diharapkan = identitas_aplikasi_aktif_macos()?;
        if identitas_aplikasi_aktif_macos()? != diharapkan {
            return Err("aplikasi aktif berganti sebelum tombol ditekan; dibatalkan".to_string());
        }
        run_fixed(
            "osascript",
            &[
                "-e",
                &format!("tell application \"System Events\" to key code {code}"),
            ],
        )
    }
    fn move_mouse(&self, _x: i32, _y: i32) -> Result<(), String> {
        Err("kontrol mouse macOS belum tersedia di SEMAR".to_string())
    }
    fn click_mouse(
        &self,
        _button: MouseButton,
        count: u32,
        _at: Option<(i32, i32)>,
    ) -> Result<(), String> {
        validasi_jumlah_klik(count)?;
        Err("kontrol mouse macOS belum tersedia di SEMAR".to_string())
    }
    fn scroll(&self, clicks: i32) -> Result<(), String> {
        validasi_gulir(clicks)?;
        Err("gulir macOS belum tersedia di SEMAR".to_string())
    }
    fn focus_app(&self, name: &str) -> Result<(), String> {
        // Hanya aplikasi yang sudah berjalan: `activate` pada aplikasi
        // tertutup meluncurkannya, dan fokus tidak boleh menjadi
        // peluncur. Nama tetap lewat argv, bukan masuk skrip.
        run_fixed(
            "osascript",
            &[
                "-e",
                "on run argv",
                "-e",
                "set appName to item 1 of argv",
                "-e",
                "if application appName is running then",
                "-e",
                "tell application appName to activate",
                "-e",
                "else",
                "-e",
                "error \"aplikasi tidak berjalan\"",
                "-e",
                "end if",
                "-e",
                "end run",
                "--",
                name,
            ],
        )?;
        // Baca balik aplikasi aktif wajib bernama target.
        for _ in 0..10 {
            if let Ok((aktif, _)) = identitas_aplikasi_aktif_macos() {
                if aktif.eq_ignore_ascii_case(name.trim()) {
                    return Ok(());
                }
            }
            std::thread::sleep(std::time::Duration::from_millis(50));
        }
        Err(format!(
            "permintaan fokus {name} terkirim tetapi aplikasi aktif terbaca bukan itu; tidak terverifikasi"
        ))
    }
    fn close_app(&self, name: &str) -> Result<(), String> {
        // Sama: `quit` hanya untuk aplikasi yang sudah berjalan,
        // jangan sampai menutup justru meluncurkan aplikasi tertutup.
        run_fixed(
            "osascript",
            &[
                "-e",
                "on run argv",
                "-e",
                "set appName to item 1 of argv",
                "-e",
                "if application appName is running then",
                "-e",
                "tell application appName to quit",
                "-e",
                "else",
                "-e",
                "error \"aplikasi tidak berjalan\"",
                "-e",
                "end if",
                "-e",
                "end run",
                "--",
                name,
            ],
        )?;
        // Baca balik: aplikasi wajib tidak berjalan lagi.
        // Masih berjalan (dialog simpan) = permintaan
        // terkirim belum terverifikasi, dinyatakan jujur.
        for _ in 0..10 {
            let berjalan = capture_result(
                "osascript",
                &[
                    "-e",
                    "on run argv",
                    "-e",
                    "return application (item 1 of argv) is running",
                    "-e",
                    "end run",
                    "--",
                    name,
                ],
            );
            if berjalan.as_deref() == Ok("false") {
                return Ok(());
            }
            std::thread::sleep(std::time::Duration::from_millis(50));
        }
        Err(format!(
            "permintaan tutup {name} terkirim tetapi aplikasi masih berjalan terbaca; belum terverifikasi tertutup"
        ))
    }
    fn volume(&self, action: VolumeAction) -> Result<(), String> {
        // Baca sebelum wajib: tanpa itu hasil tidak diklaim
        // terverifikasi dan aksi tidak dijalankan.
        let (sebelum, bisu_sebelum) = volume_macos().map_err(|e| {
            format!("volume sebelum aksi tidak terbaca, aksi tidak dijalankan agar tidak diklaim terverifikasi: {e}")
        })?;
        let sasaran = sasaran_volume_persen(sebelum, action);
        let script = match action {
            VolumeAction::Up => format!("set volume output volume {sasaran}"),
            VolumeAction::Down => format!("set volume output volume {sasaran}"),
            VolumeAction::Mute => "set volume output muted true".to_string(),
            VolumeAction::Unmute => "set volume output muted false".to_string(),
            VolumeAction::MuteToggle => {
                "set volume output muted (not (output muted of (get volume settings)))"
                    .to_string()
            }
        };
        run_fixed("osascript", &["-e", &script])?;
        if action == VolumeAction::Up && sasaran > 0 {
            // Naik melepas bisu; turun tidak pernah.
            run_fixed("osascript", &["-e", "set volume output muted false"])?;
        }
        if action == VolumeAction::Unmute && sebelum == 0 {
            run_fixed("osascript", &["-e", "set volume output volume 30"])?;
        }
        let (sesudah, bisu_sesudah) = volume_macos()?;
        let cocok = match action {
            VolumeAction::Mute => bisu_sesudah,
            VolumeAction::Unmute => !bisu_sesudah && sesudah > 0,
            VolumeAction::MuteToggle => bisu_sesudah != bisu_sebelum,
            VolumeAction::Up => volume_tercapai(sesudah, sasaran) && !bisu_sesudah,
            VolumeAction::Down => {
                volume_tercapai(sesudah, sasaran) && (!bisu_sebelum || bisu_sesudah)
            }
        };
        if !cocok {
            return Err(format!(
                "volume {} tidak terverifikasi: terbaca {}%{} sesudah aksi (sasaran {}%)",
                action.label(),
                sesudah,
                if bisu_sesudah { " (bisu)" } else { "" },
                sasaran
            ));
        }
        Ok(())
    }
    fn volume_status(&self) -> Result<VolumeStatus, String> {
        let (percent, muted) = volume_macos()?;
        Ok(VolumeStatus { percent, muted })
    }
    fn copy_to_clipboard(&self, text: &str) -> Result<(), String> {
        run_with_stdin("pbcopy", &[], text).map_err(|e| format!("salin ke clipboard gagal: {e}"))
    }
    fn set_volume_percent(&self, percent: u8) -> Result<(), String> {
        let percent = validasi_persen_volume(percent)?;
        run_fixed(
            "osascript",
            &["-e", &format!("set volume output volume {percent}")],
        )
        .map_err(|e| format!("volume {percent} persen tidak tercapai: {e}"))?;
        if percent > 0 {
            run_fixed("osascript", &["-e", "set volume output muted false"])
                .map_err(|e| format!("volume {percent} persen tidak tercapai: {e}"))?;
        }
        let (terbaca, bisu) = volume_macos()?;
        if !volume_tercapai(terbaca, u16::from(percent)) || (percent > 0 && bisu) {
            return Err(format!(
                "volume diatur ke {percent}% tetapi terbaca {terbaca}%{}",
                if bisu { " (bisu)" } else { "" }
            ));
        }
        Ok(())
    }
    fn set_dark_mode(&self, on: bool) -> Result<(), String> {
        run_fixed(
            "osascript",
            &[
                "-e",
                if on {
                    "tell application \"System Events\" to tell appearance preferences to set dark mode to true"
                } else {
                    "tell application \"System Events\" to tell appearance preferences to set dark mode to false"
                },
            ],
        )
        .map_err(|e| format!("mode gelap tidak tercapai: {e}"))
    }
    fn dark_mode_status(&self) -> Result<bool, String> {
        let raw = capture_result(
            "osascript",
            &[
                "-e",
                "tell application \"System Events\" to tell appearance preferences to get dark mode",
            ],
        )
        .map_err(|e| format!("status mode gelap tidak bisa dibaca: {e}"))?;
        match raw.trim() {
            "true" => Ok(true),
            "false" => Ok(false),
            _ => Err("keluaran status mode gelap tidak bisa diurai".to_string()),
        }
    }
    fn notify_local(&self, title: &str) -> Result<(), String> {
        // Judul generik lewat argv, bukan masuk skrip.
        run_fixed(
            "osascript",
            &[
                "-e",
                "on run argv",
                "-e",
                "display notification \"Lihat HUD SEMAR untuk rinciannya.\" with title (item 1 of argv)",
                "-e",
                "end run",
                "--",
                title,
            ],
        )
    }
    fn open_settings(&self, _page: SettingsPage) -> Result<(), String> {
        run_fixed("open", &["x-apple.systempreferences:"])
    }
}

#[cfg(target_os = "macos")]
fn mac_key_code(combo: &str) -> Option<u32> {
    // Hanya tombol tunggal tanpa modifier di jalur macOS awal.
    Some(match combo {
        "enter" => 36,
        "tab" => 48,
        "space" => 49,
        "backspace" => 51,
        "esc" => 53,
        "delete" => 117,
        "home" => 115,
        "end" => 119,
        "pageup" => 116,
        "pagedown" => 121,
        "left" => 123,
        "right" => 124,
        "down" => 125,
        "up" => 126,
        "f1" => 122,
        "f2" => 120,
        "f3" => 99,
        "f4" => 118,
        "f5" => 96,
        "f6" => 97,
        "f7" => 98,
        "f8" => 100,
        "f9" => 101,
        "f10" => 109,
        "f11" => 103,
        "f12" => 111,
        _ => return None,
    })
}

#[cfg(not(any(target_os = "linux", target_os = "macos", windows)))]
impl Desktop for SystemDesktop {
    fn type_text(&self, _text: &str) -> Result<(), String> {
        Err("kontrol desktop belum tersedia di platform ini".to_string())
    }
    fn press_key(&self, _combo: &str) -> Result<(), String> {
        Err("kontrol desktop belum tersedia di platform ini".to_string())
    }
    fn move_mouse(&self, _x: i32, _y: i32) -> Result<(), String> {
        Err("kontrol desktop belum tersedia di platform ini".to_string())
    }
    fn click_mouse(
        &self,
        _button: MouseButton,
        count: u32,
        _at: Option<(i32, i32)>,
    ) -> Result<(), String> {
        validasi_jumlah_klik(count)?;
        Err("kontrol desktop belum tersedia di platform ini".to_string())
    }
    fn scroll(&self, clicks: i32) -> Result<(), String> {
        validasi_gulir(clicks)?;
        Err("kontrol desktop belum tersedia di platform ini".to_string())
    }
    fn focus_app(&self, _name: &str) -> Result<(), String> {
        Err("kontrol desktop belum tersedia di platform ini".to_string())
    }
    fn close_app(&self, _name: &str) -> Result<(), String> {
        Err("kontrol desktop belum tersedia di platform ini".to_string())
    }
    fn volume(&self, _action: VolumeAction) -> Result<(), String> {
        Err("kontrol desktop belum tersedia di platform ini".to_string())
    }
    fn open_settings(&self, _page: SettingsPage) -> Result<(), String> {
        Err("kontrol desktop belum tersedia di platform ini".to_string())
    }
}

/// Ketik SendInput Windows untuk fallback kolom tanpa
/// ValuePattern (dipakai backend UIA sesudah SetFocus).
/// Ketik fallback UIA terikat token darurat + pemeriksa
/// fokus elemen persis yang dipanggil antar-batch: berhenti
/// darurat atau fokus elemen yang berganti membatalkan
/// sisa teks sebelum batch berikutnya terkirim.
#[cfg(windows)]
pub(crate) fn windows_type_text_terikat(
    text: &str,
    token: u64,
    pemeriksa_fokus: &dyn Fn() -> Result<(), String>,
) -> Result<(), crate::elements::ElementBackendError> {
    windows_impl::type_text_terikat(text, token, pemeriksa_fokus)
        .map_err(|reason| crate::elements::ElementBackendError::new("ketik_gagal", reason))
}

#[cfg(windows)]
mod windows_impl {
    use super::{
        jalankan_volume, skala_kanal_volume, BackendVolume, BatteryInfo, KeadaanVolume,
        MediaAction, MouseButton, RadioTarget, SettingsPage, VolumeAction, WifiInfo,
        WindowCandidate,
    };
    use crate::desktop_state::VolumeStatus;
    use std::ffi::c_void;

    const INPUT_MOUSE: u32 = 0;
    const INPUT_KEYBOARD: u32 = 1;
    const KEYEVENTF_KEYUP: u32 = 0x0002;
    const KEYEVENTF_UNICODE: u32 = 0x0004;
    const MOUSEEVENTF_LEFTDOWN: u32 = 0x0002;
    const MOUSEEVENTF_LEFTUP: u32 = 0x0004;
    const MOUSEEVENTF_RIGHTDOWN: u32 = 0x0008;
    const MOUSEEVENTF_RIGHTUP: u32 = 0x0010;
    const MOUSEEVENTF_MIDDLEDOWN: u32 = 0x0020;
    const MOUSEEVENTF_MIDDLEUP: u32 = 0x0040;
    const MOUSEEVENTF_WHEEL: u32 = 0x0800;
    const WM_CLOSE: u32 = 0x0010;
    const PROCESS_QUERY_INFORMATION: u32 = 0x0400;
    const PROCESS_QUERY_LIMITED_INFORMATION: u32 = 0x1000;
    const TOKEN_QUERY: u32 = 0x0008;
    const TOKEN_INTEGRITY_LEVEL: u32 = 25;
    const CF_UNICODETEXT: u32 = 13;
    const GMEM_MOVEABLE: u32 = 0x0002;
    const SW_RESTORE: i32 = 9;
    /// Jeda antar-langkah gerakan kursor halus.
    const MOUSE_STEP_DELAY: std::time::Duration = std::time::Duration::from_millis(8);

    #[repr(C)]
    #[derive(Default)]
    struct Rect {
        left: i32,
        top: i32,
        right: i32,
        bottom: i32,
    }

    #[repr(C)]
    #[derive(Clone, Copy)]
    struct Point {
        x: i32,
        y: i32,
    }

    #[repr(C)]
    struct GuiThreadInfo {
        size: u32,
        flags: u32,
        active: *mut c_void,
        focus: *mut c_void,
        capture: *mut c_void,
        menu_owner: *mut c_void,
        move_size: *mut c_void,
        caret: *mut c_void,
        caret_rect: Rect,
    }

    /// WNDCLASSEXW persis tata letak Win32 untuk jendela
    /// message-only pemilik clipboard.
    #[repr(C)]
    struct WndClassExW {
        size: u32,
        style: u32,
        wnd_proc: Option<unsafe extern "system" fn(*mut c_void, u32, usize, isize) -> isize>,
        cls_extra: i32,
        wnd_extra: i32,
        instance: *mut c_void,
        icon: *mut c_void,
        cursor: *mut c_void,
        background: *mut c_void,
        menu_name: *const u16,
        class_name: *const u16,
        icon_small: *mut c_void,
    }

    #[cfg(target_pointer_width = "64")]
    const _: () = assert!(std::mem::size_of::<WndClassExW>() == 80);
    #[cfg(target_pointer_width = "32")]
    const _: () = assert!(std::mem::size_of::<WndClassExW>() == 48);

    /// Handle Windows yang ditutup saat jatuh dari cakupan.
    struct OwnedHandle(*mut c_void);

    impl Drop for OwnedHandle {
        fn drop(&mut self) {
            if !self.0.is_null() {
                // SAFETY: handle ini dimiliki OwnedHandle, belum
                // ditutup, dan tidak dipakai lagi sesudah drop.
                #[allow(unsafe_code)]
                unsafe {
                    CloseHandle(self.0);
                }
            }
        }
    }

    #[repr(C)]
    struct MouseInput {
        dx: i32,
        dy: i32,
        mouse_data: u32,
        flags: u32,
        time: u32,
        extra: usize,
    }

    #[repr(C)]
    struct KeyInput {
        vk: u16,
        scan: u16,
        flags: u32,
        time: u32,
        extra: usize,
    }

    #[repr(C)]
    union InputUnion {
        mouse: std::mem::ManuallyDrop<MouseInput>,
        key: std::mem::ManuallyDrop<KeyInput>,
    }

    #[repr(C)]
    struct Input {
        kind: u32,
        union: InputUnion,
    }

    // Ukuran persis struktur Win32 (POINT/RECT/GUITHREADINFO/INPUT
    // beserta isinya) per lebar penunjuk; tata letak yang berubah
    // menggagalkan build Windows di sini, bukan diam-diam salah.
    const _: () = assert!(std::mem::size_of::<Point>() == 8);
    const _: () = assert!(std::mem::size_of::<Rect>() == 16);
    #[cfg(target_pointer_width = "64")]
    const _: () = assert!(std::mem::size_of::<GuiThreadInfo>() == 72);
    #[cfg(target_pointer_width = "32")]
    const _: () = assert!(std::mem::size_of::<GuiThreadInfo>() == 48);
    #[cfg(target_pointer_width = "64")]
    const _: () = assert!(std::mem::size_of::<MouseInput>() == 32);
    #[cfg(target_pointer_width = "32")]
    const _: () = assert!(std::mem::size_of::<MouseInput>() == 24);
    #[cfg(target_pointer_width = "64")]
    const _: () = assert!(std::mem::size_of::<KeyInput>() == 24);
    #[cfg(target_pointer_width = "32")]
    const _: () = assert!(std::mem::size_of::<KeyInput>() == 16);
    #[cfg(target_pointer_width = "64")]
    const _: () = assert!(std::mem::size_of::<Input>() == 40);
    #[cfg(target_pointer_width = "32")]
    const _: () = assert!(std::mem::size_of::<Input>() == 28);

    /// SYSTEM_POWER_STATUS persis tata letak Win32.
    #[repr(C)]
    #[derive(Default)]
    struct SystemPowerStatus {
        ac_line_status: u8,
        battery_flag: u8,
        battery_life_percent: u8,
        system_status_flag: u8,
        battery_life_time: u32,
        battery_full_life_time: u32,
    }

    const _: () = assert!(std::mem::size_of::<SystemPowerStatus>() == 12);

    #[link(name = "user32")]
    extern "system" {
        fn SendInput(count: u32, inputs: *const Input, size: i32) -> u32;
        fn SetCursorPos(x: i32, y: i32) -> i32;
        fn EnumWindows(
            callback: extern "system" fn(*mut c_void, isize) -> i32,
            param: isize,
        ) -> i32;
        fn IsWindowVisible(window: *mut c_void) -> i32;
        fn IsIconic(window: *mut c_void) -> i32;
        fn ShowWindow(window: *mut c_void, command: i32) -> i32;
        fn SetForegroundWindow(window: *mut c_void) -> i32;
        fn LockWorkStation() -> i32;
        fn OpenClipboard(owner: *mut c_void) -> i32;
        fn CloseClipboard() -> i32;
        fn EmptyClipboard() -> i32;
        fn SetClipboardData(format: u32, memory: *mut c_void) -> *mut c_void;
        fn GetClipboardData(format: u32) -> *mut c_void;
        fn PostMessageW(window: *mut c_void, msg: u32, w: usize, l: isize) -> i32;
        fn GetForegroundWindow() -> *mut c_void;
        fn GetCursorPos(point: *mut Point) -> i32;
        fn WindowFromPoint(point: Point) -> *mut c_void;
        fn GetAncestor(window: *mut c_void, flags: u32) -> *mut c_void;
        fn IsWindow(window: *mut c_void) -> i32;
        fn GetWindowThreadProcessId(window: *mut c_void, process_id: *mut u32) -> u32;
        fn GetClassNameW(window: *mut c_void, class_name: *mut u16, max_count: i32) -> i32;
        fn GetWindowTextW(window: *mut c_void, text: *mut u16, max_count: i32) -> i32;
        fn GetGUIThreadInfo(thread_id: u32, info: *mut GuiThreadInfo) -> i32;
        fn GetSystemMetrics(index: i32) -> i32;
        fn RegisterClassExW(class: *const WndClassExW) -> u16;
        fn CreateWindowExW(
            ex_style: u32,
            class_name: *const u16,
            window_name: *const u16,
            style: u32,
            x: i32,
            y: i32,
            width: i32,
            height: i32,
            parent: *mut c_void,
            menu: *mut c_void,
            instance: *mut c_void,
            param: *mut c_void,
        ) -> *mut c_void;
        fn DestroyWindow(window: *mut c_void) -> i32;
        fn DefWindowProcW(
            window: *mut c_void,
            msg: u32,
            w: usize,
            l: isize,
        ) -> isize;
    }

    #[link(name = "winmm")]
    extern "system" {
        fn waveOutGetVolume(device: *mut c_void, volume: *mut u32) -> u32;
        fn waveOutSetVolume(device: *mut c_void, volume: u32) -> u32;
    }

    #[link(name = "kernel32")]
    extern "system" {
        fn OpenProcess(access: u32, inherit: i32, process_id: u32) -> *mut c_void;
        fn QueryFullProcessImageNameW(
            process: *mut c_void,
            flags: u32,
            name: *mut u16,
            size: *mut u32,
        ) -> i32;
        fn CloseHandle(handle: *mut c_void) -> i32;
        fn GetCurrentProcess() -> *mut c_void;
        fn GetCurrentProcessId() -> u32;
        fn GetLastError() -> u32;
        fn SetLastError(code: u32);
        fn GlobalAlloc(flags: u32, bytes: usize) -> *mut c_void;
        fn GlobalLock(memory: *mut c_void) -> *mut c_void;
        fn GlobalUnlock(memory: *mut c_void) -> i32;
        fn GlobalFree(memory: *mut c_void) -> *mut c_void;
        fn GlobalSize(memory: *mut c_void) -> usize;
        fn GetSystemPowerStatus(status: *mut SystemPowerStatus) -> i32;
        fn GetModuleHandleW(name: *const u16) -> *mut c_void;
    }

    #[link(name = "advapi32")]
    extern "system" {
        fn OpenProcessToken(process: *mut c_void, access: u32, token: *mut *mut c_void) -> i32;
        fn GetTokenInformation(
            token: *mut c_void,
            class: u32,
            info: *mut c_void,
            length: u32,
            return_length: *mut u32,
        ) -> i32;
        fn GetSidSubAuthorityCount(sid: *mut c_void) -> *mut u8;
        fn GetSidSubAuthority(sid: *mut c_void, index: u32) -> *mut u32;
    }

    fn window_class(window: *mut c_void) -> Option<String> {
        let mut buffer = vec![0u16; 512];
        // SAFETY: `window` handle jendela dari API Windows (boleh
        // basi; API mengembalikan 0), buffer u16 hidup selama
        // panggilan dan panjangnya dinyatakan apa adanya.
        #[allow(unsafe_code)]
        let len = unsafe { GetClassNameW(window, buffer.as_mut_ptr(), buffer.len() as i32) };
        if len <= 0 || len as usize >= buffer.len() - 1 {
            return None;
        }
        Some(String::from_utf16_lossy(&buffer[..len as usize]))
    }

    /// Judul jendela: `None` = gagal dibaca (ditolak), `Some("")` =
    /// judul kosong yang sah. GetWindowTextW mengembalikan 0 untuk
    /// keduanya, jadi GetLastError membedakannya: galat tercatat
    /// berarti gagal baca. Judul yang memenuhi buffer juga ditolak
    /// karena terpotong dan bisa menyembunyikan akhiran HUD.
    fn window_title(window: *mut c_void) -> Option<String> {
        let mut buffer = vec![0u16; 1024];
        // SAFETY: SetLastError hanya menulis kode galat thread ini.
        #[allow(unsafe_code)]
        unsafe {
            SetLastError(0)
        };
        // SAFETY: `window` handle jendela dari API Windows, buffer
        // u16 hidup selama panggilan, panjang dinyatakan apa adanya.
        #[allow(unsafe_code)]
        let len = unsafe { GetWindowTextW(window, buffer.as_mut_ptr(), buffer.len() as i32) };
        if len < 0 || len as usize >= buffer.len() - 1 {
            return None;
        }
        // SAFETY: GetLastError hanya membaca kode galat thread ini,
        // langsung sesudah GetWindowTextW di atas.
        #[allow(unsafe_code)]
        let last_error = unsafe { GetLastError() };
        if len == 0 && last_error != 0 {
            return None;
        }
        Some(String::from_utf16_lossy(&buffer[..len as usize]))
    }

    fn process_image(process: *mut c_void) -> Option<String> {
        let mut buffer = vec![0u16; 1024];
        let mut size = buffer.len() as u32;
        // SAFETY: `process` handle proses yang masih dimiliki
        // pemanggil selama panggilan, buffer dan `size` hidup dan
        // ukuran awalnya adalah panjang buffer yang sebenarnya.
        #[allow(unsafe_code)]
        let ok = unsafe { QueryFullProcessImageNameW(process, 0, buffer.as_mut_ptr(), &mut size) };
        if ok == 0 || size == 0 || size as usize >= buffer.len() {
            return None;
        }
        Some(String::from_utf16_lossy(&buffer[..size as usize]))
    }

    fn integrity_level(process: *mut c_void) -> Option<u32> {
        let mut raw_token: *mut c_void = std::ptr::null_mut();
        // SAFETY: `process` handle proses milik pemanggil (atau
        // pseudo-handle proses sendiri); `raw_token` tempat tulis
        // handle yang hidup selama panggilan.
        #[allow(unsafe_code)]
        let opened = unsafe { OpenProcessToken(process, TOKEN_QUERY, &mut raw_token) };
        if opened == 0 || raw_token.is_null() {
            return None;
        }
        let token = OwnedHandle(raw_token);
        // TOKEN_MANDATORY_LABEL: penunjuk SID diikuti atribut; SID-nya
        // sendiri tinggal di buffer yang sama sesudah struktur itu.
        // Buffer selaras penunjuk: TOKEN_MANDATORY_LABEL diawali
        // penunjuk SID, jadi Vec<u8> tidak cukup selaras.
        let mut buffer = vec![0usize; 32];
        let buffer_bytes = buffer.len() * std::mem::size_of::<usize>();
        let mut returned = 0u32;
        // SAFETY: token dimiliki OwnedHandle selama panggilan,
        // buffer selaras penunjuk sepanjang yang dinyatakan, dan
        // `returned` tempat tulis panjang yang hidup.
        #[allow(unsafe_code)]
        let ok = unsafe {
            GetTokenInformation(
                token.0,
                TOKEN_INTEGRITY_LEVEL,
                buffer.as_mut_ptr() as *mut c_void,
                buffer_bytes as u32,
                &mut returned,
            )
        };
        // TOKEN_MANDATORY_LABEL (penunjuk + atribut) plus SID minimum
        // (8 byte kepala + satu sub-authority) wajib muat di byte
        // yang benar-benar dikembalikan, bukan hanya di buffer.
        let minimum = std::mem::size_of::<usize>() + 4 + 8 + 4;
        if ok == 0 || (returned as usize) < minimum || returned as usize > buffer_bytes {
            return None;
        }
        // SAFETY: pemeriksaan di atas memastikan byte yang
        // dikembalikan memuat TOKEN_MANDATORY_LABEL utuh, yang
        // diawali penunjuk SID selaras di awal buffer ini.
        #[allow(unsafe_code)]
        let sid = unsafe { *(buffer.as_ptr() as *const *mut c_void) };
        if sid.is_null() {
            return None;
        }
        // Penunjuk SID wajib menunjuk ke dalam daerah yang
        // dikembalikan; di luar itu isinya tidak bisa dipercaya.
        let buffer_start = buffer.as_ptr() as usize;
        let sid_addr = sid as usize;
        if sid_addr < buffer_start || sid_addr + 8 > buffer_start + returned as usize {
            return None;
        }
        // SAFETY: `sid` menunjuk ke dalam daerah buffer yang
        // dikembalikan dan sudah dipastikan memuat kepala SID 8 byte.
        #[allow(unsafe_code)]
        let count_ptr = unsafe { GetSidSubAuthorityCount(sid) };
        if count_ptr.is_null() {
            return None;
        }
        // SAFETY: `count_ptr` bukan null dan menunjuk byte jumlah
        // sub-authority di dalam kepala SID yang terverifikasi.
        #[allow(unsafe_code)]
        let count = unsafe { *count_ptr };
        if count == 0 || sid_addr + 8 + usize::from(count) * 4 > buffer_start + returned as usize {
            return None;
        }
        // SAFETY: `sid` terverifikasi di dalam buffer dan indeks
        // `count - 1` di bawah jumlah sub-authority-nya.
        #[allow(unsafe_code)]
        let rid_ptr = unsafe { GetSidSubAuthority(sid, (count - 1) as u32) };
        if rid_ptr.is_null() {
            return None;
        }
        // SAFETY: `rid_ptr` bukan null dan pemeriksaan panjang di
        // atas memastikan sub-authority terakhir muat di daerah
        // yang dikembalikan.
        #[allow(unsafe_code)]
        let rid = unsafe { *rid_ptr };
        Some(rid)
    }

    struct ProcessIdentity {
        image: String,
        integrity: Option<u32>,
    }

    fn identify_process(process_id: u32) -> Option<ProcessIdentity> {
        if process_id == 0 {
            return None;
        }
        // OpenProcessToken butuh PROCESS_QUERY_INFORMATION; proses
        // elevated bisa menolaknya, lalu citra proses masih terbaca
        // lewat hak terbatas dan integritas kosong menolak keyboard.
        // SAFETY: OpenProcess hanya menerima hak akses dan pid
        // bukan nol yang sudah diperiksa; handle hasil (atau null)
        // langsung dimiliki OwnedHandle di bawah.
        #[allow(unsafe_code)]
        let mut raw = unsafe {
            OpenProcess(
                PROCESS_QUERY_INFORMATION | PROCESS_QUERY_LIMITED_INFORMATION,
                0,
                process_id,
            )
        };
        if raw.is_null() {
            // SAFETY: sama seperti di atas, dengan hak terbatas.
            #[allow(unsafe_code)]
            let limited = unsafe { OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, 0, process_id) };
            raw = limited;
        }
        if raw.is_null() {
            return None;
        }
        let process = OwnedHandle(raw);
        Some(ProcessIdentity {
            image: process_image(process.0)?,
            integrity: integrity_level(process.0),
        })
    }

    /// Pengenal jendela foreground Windows: baca proses, kelas, judul,
    /// kontrol anak berfokus, dan tingkat integritas, lalu putuskan
    /// dengan logika murni yang teruji. Apa pun yang tidak terbaca
    /// menolak keyboard (fail-closed).
    /// Identitas foreground yang sudah lolos putusan; dipakai
    /// memastikan penerima tidak berganti di tengah ketikan panjang.
    #[derive(PartialEq, Eq)]
    struct ForegroundIdentity {
        window: usize,
        process_id: u32,
        image: String,
        class: String,
        title: String,
        focused_child_class: Option<String>,
        /// HWND kontrol anak yang berfokus persis. Pindah
        /// kolom ke kontrol sekelas di jendela yang sama
        /// mengubah HWND ini walau kelas/judul/proses sama,
        /// jadi ketikan antar-batch mendeteksinya.
        focused_child: Option<usize>,
    }

    pub fn keyboard_guard() -> Result<(), String> {
        keyboard_guard_identity().map(|_| ())
    }

    fn keyboard_guard_identity() -> Result<ForegroundIdentity, String> {
        // SAFETY: GetForegroundWindow tanpa argumen; hasilnya
        // handle jendela atau null, keduanya dinilai window_identity.
        #[allow(unsafe_code)]
        let foreground = unsafe { GetForegroundWindow() };
        window_identity(foreground)
    }

    /// Posisi kursor sekarang, untuk disimpan sebelum klik
    /// berkoordinat memindahkannya.
    fn cursor_pos() -> Result<(i32, i32), String> {
        let mut point = Point { x: 0, y: 0 };
        // SAFETY: `point` struktur repr(C) seukuran POINT yang
        // hidup selama panggilan dan hanya ditulis API ini.
        #[allow(unsafe_code)]
        let ok = unsafe { GetCursorPos(&mut point) };
        if ok == 0 {
            return Err("posisi kursor tidak terbaca; klik ditolak".to_string());
        }
        Ok((point.x, point.y))
    }

    /// Klik mendarat di jendela di bawah penunjuk, bukan di foreground.
    pub fn pointer_guard() -> Result<(), String> {
        const GA_ROOT: u32 = 2;
        let (x, y) = cursor_pos()?;
        // SAFETY: WindowFromPoint hanya menerima POINT by-value;
        // hasilnya handle jendela atau null yang diperiksa di bawah.
        #[allow(unsafe_code)]
        let under = unsafe { WindowFromPoint(Point { x, y }) };
        if under.is_null() {
            return Err("jendela di bawah kursor tidak dikenal; klik ditolak".to_string());
        }
        // Nilai jendela di bawah penunjuk itu sendiri (kelas, pid,
        // citra prosesnya) DAN akar/leluhurnya: anak terminal di
        // bawah induk jinak tidak boleh lolos lewat induknya.
        window_identity(under)?;
        // SAFETY: `under` handle jendela bukan null yang baru
        // dinilai; GA_ROOT konstanta leluhur akar yang sah.
        #[allow(unsafe_code)]
        let root = unsafe { GetAncestor(under, GA_ROOT) };
        if root.is_null() {
            return Err("jendela di bawah kursor tidak dikenal; klik ditolak".to_string());
        }
        if root != under {
            window_identity(root)?;
        }
        Ok(())
    }

    /// Identitas jendela akar di bawah penunjuk untuk
    /// dibandingkan dengan ikatan target klik dan
    /// kestabilan antar-klik.
    pub fn pointer_identity() -> Result<super::IkatanTargetKlik, String> {
        const GA_ROOT: u32 = 2;
        let (x, y) = cursor_pos()?;
        // SAFETY: WindowFromPoint hanya menerima POINT
        // by-value; hasilnya handle atau null.
        #[allow(unsafe_code)]
        let under = unsafe { WindowFromPoint(Point { x, y }) };
        if under.is_null() {
            return Err("jendela di bawah kursor tidak dikenal; klik ditolak".to_string());
        }
        // SAFETY: under handle bukan null; GA_ROOT konstanta
        // leluhur akar yang sah.
        #[allow(unsafe_code)]
        let root = unsafe { GetAncestor(under, GA_ROOT) };
        let root = if root.is_null() { under } else { root };
        let mut process_id = 0u32;
        // SAFETY: root handle jendela dan process_id tempat
        // tulis yang hidup selama panggilan.
        #[allow(unsafe_code)]
        let thread_id = unsafe { GetWindowThreadProcessId(root, &mut process_id) };
        if thread_id == 0 || process_id == 0 {
            return Err("jendela di bawah kursor tidak dikenal; klik ditolak".to_string());
        }
        Ok(super::IkatanTargetKlik {
            window_id: Some(format!("hwnd:{}", root as usize)),
            process_id: Some(process_id),
            process_image: identify_process(process_id).map(|identity| identity.image),
            app: window_class(root),
        })
    }

    fn window_identity(foreground: *mut c_void) -> Result<ForegroundIdentity, String> {
        let unknown =
            || "jendela fokus tidak bisa dikenali di Windows; keyboard ditolak".to_string();
        if foreground.is_null() {
            return Err(unknown());
        }
        // SAFETY: `foreground` bukan null; IsWindow hanya menilai
        // handle itu dan mengembalikan 0 bila bukan jendela sah.
        #[allow(unsafe_code)]
        let is_window = unsafe { IsWindow(foreground) };
        if is_window == 0 {
            return Err(unknown());
        }
        let mut process_id = 0u32;
        // SAFETY: `foreground` jendela sah menurut IsWindow dan
        // `process_id` tempat tulis yang hidup selama panggilan.
        #[allow(unsafe_code)]
        let thread_id = unsafe { GetWindowThreadProcessId(foreground, &mut process_id) };
        if thread_id == 0 || process_id == 0 {
            return Err(unknown());
        }
        // SAFETY: GetCurrentProcessId tanpa argumen.
        #[allow(unsafe_code)]
        let own_process_id = unsafe { GetCurrentProcessId() };
        let mut info = GuiThreadInfo {
            size: std::mem::size_of::<GuiThreadInfo>() as u32,
            flags: 0,
            active: std::ptr::null_mut(),
            focus: std::ptr::null_mut(),
            capture: std::ptr::null_mut(),
            menu_owner: std::ptr::null_mut(),
            move_size: std::ptr::null_mut(),
            caret: std::ptr::null_mut(),
            caret_rect: Rect::default(),
        };
        // SAFETY: `thread_id` bukan nol dari jendela sah, `info`
        // repr(C) seukuran GUITHREADINFO dengan field size terisi
        // ukuran itu, hidup selama panggilan.
        #[allow(unsafe_code)]
        let gui_ok = unsafe { GetGUIThreadInfo(thread_id, &mut info) };
        if gui_ok == 0 {
            return Err(unknown());
        }
        let mut focused_child_class = None;
        let mut focused_child = None;
        let mut effective_process_id = process_id;
        let mut effective_class = window_class(foreground).ok_or_else(unknown)?;
        if !info.focus.is_null() && info.focus != foreground {
            let child_class = window_class(info.focus).ok_or_else(unknown)?;
            let mut child_process_id = 0u32;
            // SAFETY: `info.focus` handle anak bukan null dari
            // GetGUIThreadInfo dan `child_process_id` tempat tulis
            // yang hidup selama panggilan.
            #[allow(unsafe_code)]
            let child_thread =
                unsafe { GetWindowThreadProcessId(info.focus, &mut child_process_id) };
            if child_thread == 0 || child_process_id == 0 {
                return Err(unknown());
            }
            focused_child = Some(info.focus as usize);
            if child_process_id != process_id {
                // Jendela anak milik proses lain (mis. aplikasi UWP di
                // dalam ApplicationFrameHost): identitas proses anak
                // itulah yang menerima ketikan, jadi ia yang dinilai.
                effective_process_id = child_process_id;
                effective_class = child_class;
            } else {
                focused_child_class = Some(child_class);
            }
        }
        let identity = identify_process(effective_process_id).ok_or_else(unknown)?;
        // SAFETY: GetCurrentProcess tanpa argumen; pseudo-handle
        // hasilnya hanya dibaca integrity_level, tidak ditutup.
        #[allow(unsafe_code)]
        let own_process = unsafe { GetCurrentProcess() };
        let own_integrity = integrity_level(own_process);
        let title = window_title(foreground);
        let own_profile = std::env::var("USERPROFILE").ok();
        crate::desktop_state::windows_keyboard_verdict_checked(
            &crate::desktop_state::WindowsForeground {
                process_image: identity.image.clone(),
                window_class: effective_class.clone(),
                title: title.clone().unwrap_or_default(),
                focused_child_class: focused_child_class.clone(),
                target_integrity: identity.integrity,
                own_integrity,
                is_own_process: effective_process_id == own_process_id,
            },
            own_profile.as_deref(),
            title.as_deref(),
        )?;
        Ok(ForegroundIdentity {
            window: foreground as usize,
            process_id: effective_process_id,
            image: identity.image,
            class: effective_class,
            title: title.unwrap_or_default(),
            focused_child_class,
            focused_child,
        })
    }

    /// Berhenti darurat memutus jalur SendInput juga.
    fn aborted() -> Result<(), String> {
        if super::ABORT.load(std::sync::atomic::Ordering::SeqCst) {
            return Err("dihentikan darurat".to_string());
        }
        Ok(())
    }

    /// Jenis kejadian untuk kompensasi parsial: 1 down,
    /// -1 up, 0 lain (roda). Dibaca dari varian union yang
    /// aktif menurut field kind.
    fn jenis_kejadian(input: &Input) -> i8 {
        if input.kind == INPUT_KEYBOARD {
            // SAFETY: kind INPUT_KEYBOARD berarti varian key
            // union yang aktif; hanya flags-nya dibaca.
            #[allow(unsafe_code)]
            let flags = unsafe { input.union.key.flags };
            if flags & KEYEVENTF_KEYUP != 0 {
                -1
            } else {
                1
            }
        } else if input.kind == INPUT_MOUSE {
            // SAFETY: kind INPUT_MOUSE berarti varian mouse
            // union yang aktif; hanya flags-nya dibaca.
            #[allow(unsafe_code)]
            let flags = unsafe { input.union.mouse.flags };
            if flags & (MOUSEEVENTF_LEFTDOWN | MOUSEEVENTF_RIGHTDOWN | MOUSEEVENTF_MIDDLEDOWN)
                != 0
            {
                1
            } else if flags
                & (MOUSEEVENTF_LEFTUP | MOUSEEVENTF_RIGHTUP | MOUSEEVENTF_MIDDLEUP)
                != 0
            {
                -1
            } else {
                0
            }
        } else {
            0
        }
    }

    /// Kejadian up pasangan satu kejadian down.
    fn kejadian_up(input: &Input) -> Option<Input> {
        if input.kind == INPUT_KEYBOARD {
            // SAFETY: varian key aktif menurut kind; vk/scan/
            // flags dibaca untuk membuat pasangan up-nya.
            #[allow(unsafe_code)]
            let (vk, scan, flags) = unsafe {
                (
                    input.union.key.vk,
                    input.union.key.scan,
                    input.union.key.flags,
                )
            };
            Some(key_event(vk, scan, flags | KEYEVENTF_KEYUP))
        } else if input.kind == INPUT_MOUSE {
            // SAFETY: varian mouse aktif menurut kind; hanya
            // flags dibaca untuk memetakan down ke up.
            #[allow(unsafe_code)]
            let flags = unsafe { input.union.mouse.flags };
            let up = if flags & MOUSEEVENTF_LEFTDOWN != 0 {
                MOUSEEVENTF_LEFTUP
            } else if flags & MOUSEEVENTF_RIGHTDOWN != 0 {
                MOUSEEVENTF_RIGHTUP
            } else if flags & MOUSEEVENTF_MIDDLEDOWN != 0 {
                MOUSEEVENTF_MIDDLEUP
            } else {
                return None;
            };
            Some(mouse_event(up, 0))
        } else {
            None
        }
    }

    fn send(inputs: &[Input]) -> Result<(), String> {
        // SAFETY: `inputs` irisan Input repr(C) yang hidup selama
        // panggilan; jumlah dan ukuran per elemen dinyatakan apa
        // adanya, dan varian union yang aktif sesuai field kind.
        #[allow(unsafe_code)]
        let sent = unsafe {
            SendInput(
                inputs.len() as u32,
                inputs.as_ptr(),
                std::mem::size_of::<Input>() as i32,
            )
        } as usize;
        if sent == inputs.len() {
            return Ok(());
        }
        // Parsial: down yang sudah terkirim tanpa pasangan
        // up dikompensasi up sekarang juga supaya tombol/
        // modifier tidak tertinggal tertekan, lalu hasilnya
        // dilaporkan tidak pasti dengan angkanya.
        let jenis: Vec<i8> = inputs.iter().map(jenis_kejadian).collect();
        let kompensasi: Vec<Input> = super::down_terkirim_tanpa_up(&jenis, sent)
            .into_iter()
            .filter_map(|index| kejadian_up(&inputs[index]))
            .collect();
        let mut kompensasi_terkirim = 0usize;
        if !kompensasi.is_empty() {
            // SAFETY: sama seperti SendInput di atas untuk
            // irisan kompensasi yang hidup selama panggilan.
            #[allow(unsafe_code)]
            {
                kompensasi_terkirim = unsafe {
                    SendInput(
                        kompensasi.len() as u32,
                        kompensasi.as_ptr(),
                        std::mem::size_of::<Input>() as i32,
                    )
                } as usize;
            }
        }
        Err(format!(
            "SendInput hanya mengirim {sent} dari {} kejadian; kompensasi up terkirim {kompensasi_terkirim} dari {}, hasil aksi tidak pasti",
            inputs.len(),
            kompensasi.len()
        ))
    }

    fn key_event(vk: u16, scan: u16, flags: u32) -> Input {
        Input {
            kind: INPUT_KEYBOARD,
            union: InputUnion {
                key: std::mem::ManuallyDrop::new(KeyInput {
                    vk,
                    scan,
                    flags,
                    time: 0,
                    extra: super::PENANDA_INPUT_SEMAR,
                }),
            },
        }
    }

    fn mouse_event(flags: u32, data: u32) -> Input {
        Input {
            kind: INPUT_MOUSE,
            union: InputUnion {
                mouse: std::mem::ManuallyDrop::new(MouseInput {
                    dx: 0,
                    dy: 0,
                    mouse_data: data,
                    flags,
                    time: 0,
                    extra: super::PENANDA_INPUT_SEMAR,
                }),
            },
        }
    }

    pub fn type_text(text: &str) -> Result<(), String> {
        type_text_terikat(text, super::token_berhenti_darurat(), &|| Ok(()))
    }

    pub fn type_text_terikat(
        text: &str,
        token: u64,
        pemeriksa_fokus: &dyn Fn() -> Result<(), String>,
    ) -> Result<(), String> {
        // Cek ulang tepat sebelum SendInput dan antar-batch kecil:
        // fokus bisa berpindah antara resolusi dan eksekusi, dan
        // satu antrean besar bisa terbelah ke dua jendela. Penerima
        // wajib identitas yang sama persis, bukan sekadar "aman".
        let expected = keyboard_guard_identity()?;
        super::cek_token_berhenti_darurat(token)?;
        let mut batch: Vec<Input> = Vec::new();
        let mut batch_units = 0usize;
        for ch in text.chars() {
            let mut units = [0u16; 2];
            for unit in ch.encode_utf16(&mut units) {
                batch.push(key_event(0, *unit, KEYEVENTF_UNICODE));
                batch.push(key_event(0, *unit, KEYEVENTF_UNICODE | KEYEVENTF_KEYUP));
                batch_units += 1;
            }
            if batch_units >= super::WINDOWS_TYPE_BATCH_UNITS {
                if keyboard_guard_identity()? != expected {
                    return Err("fokus berpindah saat mengetik; sisa teks dibatalkan".to_string());
                }
                pemeriksa_fokus()?;
                super::cek_token_berhenti_darurat(token)?;
                send(&batch)?;
                batch.clear();
                batch_units = 0;
            }
        }
        if !batch.is_empty() {
            if keyboard_guard_identity()? != expected {
                return Err("fokus berpindah saat mengetik; sisa teks dibatalkan".to_string());
            }
            pemeriksa_fokus()?;
            super::cek_token_berhenti_darurat(token)?;
            send(&batch)?;
        }
        if keyboard_guard_identity()? != expected {
            return Err("fokus berpindah saat mengetik; hasil ketikan tidak pasti".to_string());
        }
        Ok(())
    }

    fn vk_for(part: &str) -> Option<u16> {
        Some(match part {
            "ctrl" => 0x11,
            "alt" => 0x12,
            "shift" => 0x10,
            "win" | "super" | "cmd" => 0x5B,
            "enter" => 0x0D,
            "tab" => 0x09,
            "esc" => 0x1B,
            "space" => 0x20,
            "backspace" => 0x08,
            "delete" => 0x2E,
            "home" => 0x24,
            "end" => 0x23,
            "pageup" => 0x21,
            "pagedown" => 0x22,
            "left" => 0x25,
            "up" => 0x26,
            "right" => 0x27,
            "down" => 0x28,
            _ => {
                if let Some(num) = part.strip_prefix('f') {
                    let n: u16 = num.parse().ok()?;
                    if (1..=12).contains(&n) {
                        return Some(0x70 + n - 1);
                    }
                    return None;
                }
                let mut chars = part.chars();
                let c = chars.next()?;
                if chars.next().is_some() {
                    return None;
                }
                match c {
                    'a'..='z' => (c as u16) - ('a' as u16) + 0x41,
                    '0'..='9' => c as u16,
                    _ => return None,
                }
            }
        })
    }

    pub fn press_key(combo: &str) -> Result<(), String> {
        let expected = keyboard_guard_identity()?;
        let parts: Vec<&str> = combo.split('+').collect();
        let mut vks = Vec::new();
        for part in &parts {
            vks.push(
                vk_for(part).ok_or_else(|| format!("tombol '{part}' belum didukung di Windows"))?,
            );
        }
        let mut inputs = Vec::new();
        for vk in &vks {
            inputs.push(key_event(*vk, 0, 0));
        }
        for vk in vks.iter().rev() {
            inputs.push(key_event(*vk, 0, KEYEVENTF_KEYUP));
        }
        // Guard ulang + banding identitas persis tepat sebelum kirim:
        // fokus yang berpindah (termasuk pindah tab/judul) sesudah
        // guard pertama tidak boleh menerima tombol.
        if keyboard_guard_identity()? != expected {
            return Err("fokus berpindah sebelum tombol ditekan; dibatalkan".to_string());
        }
        aborted()?;
        send(&inputs)
    }

    pub fn move_mouse(x: i32, y: i32) -> Result<(), String> {
        aborted()?;
        // Gerakan halus bertahap mengikuti interpolasi murni
        // `mouse_path`; berhenti darurat dicek tiap langkah.
        // Posisi awal tak terbaca: lompat langsung, jangan gagal.
        let Ok(from) = cursor_pos() else {
            set_cursor_pos(x, y)?;
            let actual = cursor_pos()?;
            if !super::cursor_arrived(actual, (x, y)) {
                return Err(format!(
                    "kursor tidak tiba di ({x}, {y}); terbaca di ({}, {}), gerakan dibatalkan",
                    actual.0, actual.1
                ));
            }
            return Ok(());
        };
        let path = super::mouse_path(from, (x, y));
        let last = path.len().saturating_sub(1);
        for (index, (step_x, step_y)) in path.into_iter().enumerate() {
            aborted()?;
            set_cursor_pos(step_x, step_y)?;
            if index < last {
                std::thread::sleep(MOUSE_STEP_DELAY);
            }
        }
        // Verifikasi posisi akhir terbaca, bukan sekadar
        // SetCursorPos mengaku sukses.
        let actual = cursor_pos()?;
        if !super::cursor_arrived(actual, (x, y)) {
            return Err(format!(
                "kursor tidak tiba di ({x}, {y}); terbaca di ({}, {}), gerakan dibatalkan",
                actual.0, actual.1
            ));
        }
        Ok(())
    }

    fn set_cursor_pos(x: i32, y: i32) -> Result<(), String> {
        super::catat_posisi_kursor_diharapkan(x, y);
        // SAFETY: SetCursorPos hanya menerima dua koordinat i32.
        #[allow(unsafe_code)]
        let ok = unsafe { SetCursorPos(x, y) };
        if ok != 0 {
            Ok(())
        } else {
            Err("SetCursorPos gagal".to_string())
        }
    }

    pub fn click_mouse(
        button: MouseButton,
        count: u32,
        at: Option<(i32, i32)>,
    ) -> Result<(), String> {
        click_mouse_terikat(button, count, at, &super::IkatanTargetKlik::default())
    }

    pub fn click_mouse_terikat(
        button: MouseButton,
        count: u32,
        at: Option<(i32, i32)>,
        ikatan: &super::IkatanTargetKlik,
    ) -> Result<(), String> {
        super::validasi_jumlah_klik(count)?;
        // Klik tengah BERISIKO (label audit) langsung jalan aksi persis.
        let (down, up) = match button {
            MouseButton::Left => (MOUSEEVENTF_LEFTDOWN, MOUSEEVENTF_LEFTUP),
            MouseButton::Right => (MOUSEEVENTF_RIGHTDOWN, MOUSEEVENTF_RIGHTUP),
            MouseButton::Middle => (MOUSEEVENTF_MIDDLEDOWN, MOUSEEVENTF_MIDDLEUP),
        };
        // Berkoordinat: posisi lama disimpan sebelum pindah dan
        // dipulihkan bila pemeriksaan di tujuan menolak. Sebelum
        // tiap klik kursor wajib terbukti tiba di koordinat
        // tujuan, jendela bawah penunjuk wajib lolos guard,
        // cocok ikatan resolusi bila ada, dan sama dengan
        // jendela klik pertama urutan ini.
        let teramati_pertama = std::cell::RefCell::new(None::<super::IkatanTargetKlik>);
        super::click_with_cursor_restore(
            at,
            count,
            cursor_pos,
            move_mouse,
            set_cursor_pos,
            || {
                if let Some(target) = at {
                    let actual = cursor_pos()?;
                    if !super::cursor_arrived(actual, target) {
                        return Err(format!(
                            "kursor tidak tiba di koordinat klik ({}, {}); klik dibatalkan",
                            target.0, target.1
                        ));
                    }
                }
                pointer_guard()?;
                let teramati = pointer_identity()?;
                if !ikatan.kosong() && !ikatan.cocok(&teramati) {
                    return Err(
                        "jendela di bawah kursor bukan target terikat hasil resolusi; klik dibatalkan"
                            .to_string(),
                    );
                }
                let mut pertama = teramati_pertama.borrow_mut();
                match &*pertama {
                    None => *pertama = Some(teramati),
                    Some(sebelumnya) if sebelumnya.window_id != teramati.window_id => {
                        return Err(
                            "jendela di bawah kursor berganti di tengah urutan klik; sisa klik dibatalkan"
                                .to_string(),
                        );
                    }
                    _ => {}
                }
                Ok(())
            },
            || {
                aborted()?;
                send(&[mouse_event(down, 0), mouse_event(up, 0)])
            },
        )
    }

    pub fn scroll(clicks: i32) -> Result<(), String> {
        super::validasi_gulir(clicks)?;
        pointer_guard()?;
        aborted()?;
        // Roda Windows: positif ke atas, 120 per klik.
        let data = clicks.saturating_neg().saturating_mul(120) as u32;
        send(&[mouse_event(MOUSEEVENTF_WHEEL, data)])
    }

    /// Jendela terenumerasi beserta kandidat pencocokannya dan
    /// pid pemilik saat enumerasi, untuk dicocokkan ulang dengan
    /// pid + citra proses segar sebelum handle dipakai.
    struct FoundWindow {
        handle: usize,
        process_id: u32,
        candidate: WindowCandidate,
    }

    /// Konteks callback EnumWindows; hidup di stack pemanggil
    /// selama enumerasi dan hanya disentuh callback itu.
    struct EnumContext {
        own_process_id: u32,
        found: Vec<FoundWindow>,
        /// Enumerasi berhenti di batas 512: daftar parsial
        /// tidak boleh mengaku lengkap.
        truncated: bool,
    }

    extern "system" fn enum_windows_callback(window: *mut c_void, param: isize) -> i32 {
        // SAFETY: `param` adalah penunjuk EnumContext yang dibuat
        // enumerate_windows dan hidup selama EnumWindows berjalan;
        // callback hanya berjalan sinkron di thread pemanggil.
        #[allow(unsafe_code)]
        let context = unsafe { &mut *(param as *mut EnumContext) };
        if context.found.len() >= 512 {
            context.truncated = true;
            return 0;
        }
        // SAFETY: `window` handle dari EnumWindows; API penilaian
        // ini aman untuk handle basi (mengembalikan 0).
        #[allow(unsafe_code)]
        let visible = unsafe { IsWindowVisible(window) };
        if visible == 0 {
            return 1;
        }
        let mut process_id = 0u32;
        // SAFETY: `window` dari EnumWindows dan `process_id`
        // tempat tulis yang hidup selama panggilan.
        #[allow(unsafe_code)]
        let thread_id = unsafe { GetWindowThreadProcessId(window, &mut process_id) };
        if thread_id == 0 || process_id == 0 || process_id == context.own_process_id {
            // Jendela sendiri (HUD) tidak pernah jadi target
            // fokus/tutup aplikasi.
            return 1;
        }
        let Some(title) = window_title(window) else {
            return 1;
        };
        if title.trim().is_empty() {
            return 1;
        }
        let process_image = identify_process(process_id)
            .map(|identity| identity.image)
            .unwrap_or_default();
        context.found.push(FoundWindow {
            handle: window as usize,
            process_id,
            candidate: WindowCandidate {
                title,
                process_image,
            },
        });
        1
    }

    /// Semua jendela terlihat milik proses lain, urutan z dari
    /// teratas, dengan judul dan citra proses untuk pencocokan
    /// murni `window_match_score` (nama proses / substring judul,
    /// bukan lagi judul persis FindWindowW).
    fn enumerate_windows() -> Result<(Vec<FoundWindow>, bool), String> {
        aborted()?;
        // SAFETY: GetCurrentProcessId tanpa argumen.
        #[allow(unsafe_code)]
        let own_process_id = unsafe { GetCurrentProcessId() };
        let mut context = EnumContext {
            own_process_id,
            found: Vec::new(),
            truncated: false,
        };
        // SAFETY: callback ber-ABI system yang cocok dan `context`
        // hidup di stack sampai EnumWindows kembali; penunjuknya
        // hanya dipakai callback selama panggilan sinkron ini.
        #[allow(unsafe_code)]
        let ok = unsafe {
            EnumWindows(
                enum_windows_callback,
                &mut context as *mut EnumContext as isize,
            )
        };
        if ok == 0 && context.found.is_empty() && !context.truncated {
            return Err("daftar jendela Windows tidak bisa dibaca".to_string());
        }
        Ok((context.found, context.truncated))
    }

    /// Ukuran monitor primer Windows (SM_CXSCREEN/
    /// SM_CYSCREEN): geometri persis area primer di origin
    /// (0,0) untuk crop fallback GDI.
    pub fn ukuran_monitor_primer() -> Result<(u32, u32), String> {
        // SAFETY: GetSystemMetrics hanya menerima indeks
        // metrik; 0/1 adalah lebar/tinggi layar primer.
        #[allow(unsafe_code)]
        let (lebar, tinggi) = unsafe { (GetSystemMetrics(0), GetSystemMetrics(1)) };
        if lebar <= 0 || tinggi <= 0 {
            return Err("ukuran monitor primer Windows tidak terbaca".to_string());
        }
        Ok((lebar as u32, tinggi as u32))
    }

    /// Aktifkan jendela ber-id `hwnd:<angka>` persis dan
    /// verifikasi foreground terbaca jendela itu.
    pub fn activate_window(id: &str) -> Result<(), String> {
        let window = hwnd_dari_id(id)?;
        aborted()?;
        // SAFETY: window handle dari id terikat; IsWindow
        // menilai handle basi dengan aman.
        #[allow(unsafe_code)]
        let is_window = unsafe { IsWindow(window) };
        if is_window == 0 {
            return Err("jendela yang diminta aktif sudah tidak ada".to_string());
        }
        // SAFETY: window jendela sah menurut IsWindow;
        // IsIconic/ShowWindow/SetForegroundWindow hanya
        // mengatur keadaan jendela itu.
        #[allow(unsafe_code)]
        unsafe {
            if IsIconic(window) != 0 {
                ShowWindow(window, SW_RESTORE);
            }
            SetForegroundWindow(window);
        }
        for _ in 0..10 {
            // SAFETY: GetForegroundWindow tanpa argumen.
            #[allow(unsafe_code)]
            let foreground = unsafe { GetForegroundWindow() };
            if foreground == window {
                return Ok(());
            }
            std::thread::sleep(std::time::Duration::from_millis(20));
        }
        Err(
            "permintaan aktivasi jendela terkirim tetapi foreground terbaca bukan jendela itu; tidak terverifikasi"
                .to_string(),
        )
    }

    /// Minta tutup jendela ber-id `hwnd:<angka>` persis.
    /// Ok = permintaan WM_CLOSE terkirim (jendela bisa
    /// masih ada untuk dialog simpan; pemanggil
    /// memverifikasi hilangnya dari snapshot).
    pub fn close_window(id: &str) -> Result<(), String> {
        let window = hwnd_dari_id(id)?;
        aborted()?;
        // SAFETY: window handle dari id terikat; IsWindow
        // menilai handle basi dengan aman.
        #[allow(unsafe_code)]
        let is_window = unsafe { IsWindow(window) };
        if is_window == 0 {
            return Err("jendela yang diminta tutup sudah tidak ada".to_string());
        }
        // SAFETY: window jendela sah; WM_CLOSE tanpa
        // parameter adalah permintaan tutup biasa.
        #[allow(unsafe_code)]
        let ok = unsafe { PostMessageW(window, WM_CLOSE, 0, 0) };
        if ok == 0 {
            return Err("PostMessage WM_CLOSE gagal; permintaan tutup tidak terkirim".to_string());
        }
        Ok(())
    }

    fn hwnd_dari_id(id: &str) -> Result<*mut c_void, String> {
        let angka = id
            .trim()
            .strip_prefix("hwnd:")
            .ok_or_else(|| "id jendela Windows tidak sah; wajib hwnd:<angka>".to_string())?;
        let nilai: usize = angka
            .parse()
            .map_err(|_| "id jendela Windows tidak sah; wajib hwnd:<angka>".to_string())?;
        if nilai == 0 {
            return Err("id jendela Windows tidak sah; wajib hwnd:<angka>".to_string());
        }
        Ok(nilai as *mut c_void)
    }

    /// Pastikan handle hasil enumerasi masih jendela yang sama:
    /// masih sah, pid + citra proses segarnya sama dengan
    /// snapshot enumerasi, dan judulnya masih cocok dengan query
    /// dinilai dari citra segar itu — bukan citra snapshot yang
    /// bisa basi. Handle yang dipakai ulang jendela/proses lain
    /// (termasuk pid yang dipakai ulang citra lain) tidak boleh
    /// difokuskan/ditutup; ketidakcocokan adalah galat jujur.
    fn revalidate_window(name: &str, found: &FoundWindow) -> Result<*mut c_void, String> {
        let window = found.handle as *mut c_void;
        // SAFETY: `window` handle hasil enumerasi; IsWindow aman
        // menilai handle basi dan mengembalikan 0 untuknya.
        #[allow(unsafe_code)]
        let is_window = unsafe { IsWindow(window) };
        if is_window == 0 {
            return Err(format!("jendela '{name}' sudah tertutup"));
        }
        let mut process_id = 0u32;
        // SAFETY: `window` jendela sah menurut IsWindow dan
        // `process_id` tempat tulis yang hidup selama panggilan.
        #[allow(unsafe_code)]
        let thread_id = unsafe { GetWindowThreadProcessId(window, &mut process_id) };
        if thread_id == 0 || process_id == 0 {
            return Err(format!("jendela '{name}' tidak bisa dikenali lagi"));
        }
        let current_image = identify_process(process_id).map(|identity| identity.image);
        if !super::window_snapshot_still_matches(
            found.process_id,
            &found.candidate.process_image,
            process_id,
            current_image.as_deref(),
        ) {
            return Err(format!(
                "identitas proses jendela '{name}' tidak sama lagi dengan hasil enumerasi; dibatalkan"
            ));
        }
        let title = window_title(window)
            .ok_or_else(|| format!("jendela '{name}' tidak bisa dikenali lagi"))?;
        let current = WindowCandidate {
            title,
            process_image: current_image.unwrap_or_default(),
        };
        if super::window_match_score(name, &current).is_none() {
            return Err(format!("jendela '{name}' sudah berganti; dibatalkan"));
        }
        Ok(window)
    }

    pub fn focus_app(name: &str) -> Result<(), String> {
        let (found, truncated) = enumerate_windows()?;
        let candidates: Vec<WindowCandidate> = found
            .iter()
            .map(|window| window.candidate.clone())
            .collect();
        let index = super::pick_window_match(name, &candidates).ok_or_else(|| {
            if truncated {
                format!(
                    "aplikasi/jendela '{name}' tidak ditemukan di 512 jendela pertama (enumerasi terpotong; mungkin ada di sisanya)"
                )
            } else {
                format!("aplikasi/jendela '{name}' tidak ditemukan (nama proses/judul)")
            }
        })?;
        let window = revalidate_window(name, &found[index])?;
        aborted()?;
        // SAFETY: `window` terverifikasi ulang sebagai jendela
        // sah; IsIconic/ShowWindow/SetForegroundWindow hanya
        // menilai/mengatur keadaan jendela itu.
        #[allow(unsafe_code)]
        unsafe {
            if IsIconic(window) != 0 {
                ShowWindow(window, SW_RESTORE);
            }
            SetForegroundWindow(window);
        }
        // Baca balik foreground: permintaan terkirim saja
        // tidak cukup, fokus terbaca wajib jendela target.
        for _ in 0..10 {
            // SAFETY: GetForegroundWindow tanpa argumen.
            #[allow(unsafe_code)]
            let foreground = unsafe { GetForegroundWindow() };
            if foreground == window {
                return Ok(());
            }
            std::thread::sleep(std::time::Duration::from_millis(20));
        }
        Err(format!(
            "permintaan fokus '{name}' terkirim tetapi foreground terbaca bukan jendela target; tidak terverifikasi"
        ))
    }

    pub fn close_app(name: &str) -> Result<(), String> {
        let (found, truncated) = enumerate_windows()?;
        let candidates: Vec<WindowCandidate> = found
            .iter()
            .map(|window| window.candidate.clone())
            .collect();
        let indexes = super::close_window_matches(name, &candidates);
        if indexes.is_empty() {
            return Err(if truncated {
                format!(
                    "aplikasi/jendela '{name}' tidak ditemukan di 512 jendela pertama (enumerasi terpotong; mungkin ada di sisanya)"
                )
            } else {
                format!("aplikasi/jendela '{name}' tidak ditemukan (nama proses/judul)")
            });
        }
        // WM_CLOSE adalah permintaan tutup biasa: aplikasi masih
        // bisa menampilkan dialog simpan, proses tidak dibunuh.
        // Ok = permintaan terkirim ke semua target terenumerasi;
        // pemanggil memverifikasi hilangnya dari snapshot.
        let mut terkirim = 0usize;
        let mut last_err = None;
        for index in indexes {
            aborted()?;
            match revalidate_window(name, &found[index]) {
                Ok(window) => {
                    // SAFETY: `window` terverifikasi ulang sebagai
                    // jendela sah; WM_CLOSE tanpa parameter adalah
                    // permintaan tutup biasa.
                    #[allow(unsafe_code)]
                    let ok = unsafe { PostMessageW(window, WM_CLOSE, 0, 0) };
                    if ok != 0 {
                        terkirim += 1;
                    } else {
                        last_err = Some("PostMessage WM_CLOSE gagal".to_string());
                    }
                }
                Err(reason) => last_err = Some(reason),
            }
        }
        if terkirim == 0 {
            return Err(last_err.unwrap_or_else(|| format!("jendela '{name}' tidak ditemukan")));
        }
        if truncated {
            return Err(format!(
                "permintaan tutup terkirim ke {terkirim} jendela '{name}', tetapi enumerasi terpotong di 512 jendela; mungkin ada jendela lain yang belum diminta tutup"
            ));
        }
        if let Some(reason) = last_err {
            return Err(format!(
                "permintaan tutup terkirim ke {terkirim} jendela '{name}', tetapi sebagian gagal: {reason}"
            ));
        }
        Ok(())
    }

    /// Level sebelum bisu untuk jalur WinMM (tidak ada bisu
    /// terpisah yang terbaca di FFI ini): bisu menyimpan
    /// level dua kanal, nyala memulihkannya persis.
    static LEVEL_SEBELUM_BISU: std::sync::Mutex<Option<(u16, u16)>> = std::sync::Mutex::new(None);

    struct BackendWinmm;
    impl BackendVolume for BackendWinmm {
        fn baca_volume(&mut self) -> Result<KeadaanVolume, String> {
            baca_volume_mentah()
        }
        fn tulis_volume(&mut self, kiri: u16, kanan: u16) -> Result<(), String> {
            tulis_volume_mentah(kiri, kanan)
        }
        // atur_bisu_terpisah bawaan Ok(false): WinMM tidak
        // mengekspos bisu endpoint terpisah; residu fisik
        // dinyatakan di volume_status.
    }

    pub fn volume(action: VolumeAction) -> Result<(), String> {
        aborted()?;
        let mut simpan = LEVEL_SEBELUM_BISU.lock().unwrap_or_else(|e| e.into_inner());
        jalankan_volume(&mut BackendWinmm, action, &mut simpan).map(|_| ())
    }

    pub fn media_control(action: MediaAction) -> Result<(), String> {
        let vk = super::media_vk(action);
        aborted()?;
        send(&[key_event(vk, 0, 0), key_event(vk, 0, KEYEVENTF_KEYUP)])
    }

    pub fn lock_screen() -> Result<(), String> {
        aborted()?;
        // SAFETY: LockWorkStation tanpa argumen; hasilnya 0 bila
        // gagal, bukan nol bila layar terkunci.
        #[allow(unsafe_code)]
        let ok = unsafe { LockWorkStation() };
        if ok != 0 {
            Ok(())
        } else {
            Err("LockWorkStation gagal mengunci layar".to_string())
        }
    }

    pub fn battery_status() -> Result<BatteryInfo, String> {
        let mut status = SystemPowerStatus::default();
        // SAFETY: `status` struktur repr(C) seukuran
        // SYSTEM_POWER_STATUS yang hidup selama panggilan dan
        // hanya ditulis API ini.
        #[allow(unsafe_code)]
        let ok = unsafe { GetSystemPowerStatus(&mut status) };
        if ok == 0 {
            return Err("keadaan baterai tidak bisa dibaca dari Windows".to_string());
        }
        super::battery_info_from_power_status(
            status.ac_line_status,
            status.battery_flag,
            status.battery_life_percent,
        )
    }

    /// Penjaga clipboard terbuka: CloseClipboard selalu jalan
    /// saat jatuh dari cakupan, termasuk jalur galat.
    struct ClipboardGuard;

    impl Drop for ClipboardGuard {
        fn drop(&mut self) {
            // SAFETY: penjaga ini hanya dibuat sesudah
            // OpenClipboard berhasil di thread ini, dan clipboard
            // belum ditutup sebelum drop ini.
            #[allow(unsafe_code)]
            unsafe {
                CloseClipboard();
            }
        }
    }

    /// Memori global clipboard yang belum diserahkan ke sistem;
    /// dibebaskan saat drop kecuali `disown` dipanggil sesudah
    /// SetClipboardData berhasil (sistem jadi pemiliknya).
    struct GlobalMemory(*mut c_void);

    impl GlobalMemory {
        fn disown(&mut self) {
            self.0 = std::ptr::null_mut();
        }
    }

    impl Drop for GlobalMemory {
        fn drop(&mut self) {
            if !self.0.is_null() {
                // SAFETY: handle GlobalAlloc milik struktur ini dan
                // belum diserahkan ke clipboard (disown mengosongkan
                // penunjuk sesudah penyerahan berhasil).
                #[allow(unsafe_code)]
                unsafe {
                    GlobalFree(self.0);
                }
            }
        }
    }

    fn open_clipboard(owner: *mut c_void) -> Result<ClipboardGuard, String> {
        // Clipboard bisa sedang dipegang aplikasi lain sesaat:
        // coba beberapa kali berjeda kecil, berhenti darurat
        // tetap dihormati.
        for attempt in 0..5 {
            aborted()?;
            // SAFETY: owner jendela message-only milik thread
            // ini (atau null untuk baca); hasilnya dinilai
            // sebelum penjaga dibuat.
            #[allow(unsafe_code)]
            let ok = unsafe { OpenClipboard(owner) };
            if ok != 0 {
                return Ok(ClipboardGuard);
            }
            if attempt < 4 {
                std::thread::sleep(std::time::Duration::from_millis(10));
            }
        }
        Err("clipboard sedang dipakai aplikasi lain; coba lagi".to_string())
    }

    /// Jendela message-only (HWND_MESSAGE) sebagai pemilik
    /// clipboard yang nyata: EmptyClipboard/SetClipboardData
    /// mengaitkan kepemilikan ke jendela ini, bukan tugas
    /// tanpa jendela. Dihancurkan saat jatuh dari cakupan,
    /// sesudah clipboard ditutup penjaganya.
    struct MessageOnlyWindow(*mut c_void);

    impl Drop for MessageOnlyWindow {
        fn drop(&mut self) {
            if !self.0.is_null() {
                // SAFETY: jendela dibuat CreateWindowExW di
                // thread ini dan belum dihancurkan.
                #[allow(unsafe_code)]
                unsafe {
                    DestroyWindow(self.0);
                }
            }
        }
    }

    fn message_only_window() -> Result<MessageOnlyWindow, String> {
        const ERROR_CLASS_ALREADY_EXISTS: u32 = 1410;
        let class_name: Vec<u16> = "SEMARClipboardOwner\0".encode_utf16().collect();
        // SAFETY: GetModuleHandleW dengan nama null
        // mengembalikan modul proses ini.
        #[allow(unsafe_code)]
        let instance = unsafe { GetModuleHandleW(std::ptr::null()) };
        let class = WndClassExW {
            size: std::mem::size_of::<WndClassExW>() as u32,
            style: 0,
            wnd_proc: Some(DefWindowProcW),
            cls_extra: 0,
            wnd_extra: 0,
            instance,
            icon: std::ptr::null_mut(),
            cursor: std::ptr::null_mut(),
            background: std::ptr::null_mut(),
            menu_name: std::ptr::null(),
            class_name: class_name.as_ptr(),
            icon_small: std::ptr::null_mut(),
        };
        // SAFETY: class repr(C) seukuran WNDCLASSEXW dengan
        // size terisi, class_name UTF-16 berterminator NUL
        // yang hidup selama panggilan, wnd_proc
        // DefWindowProcW sistem.
        #[allow(unsafe_code)]
        let atom = unsafe { RegisterClassExW(&class) };
        if atom == 0 {
            // SAFETY: GetLastError membaca kode galat thread
            // ini langsung sesudah RegisterClassExW.
            #[allow(unsafe_code)]
            let last_error = unsafe { GetLastError() };
            if last_error != ERROR_CLASS_ALREADY_EXISTS {
                return Err(format!(
                    "kelas jendela pemilik clipboard gagal didaftarkan (galat {last_error})"
                ));
            }
        }
        // SAFETY: kelas terdaftar di atas, parent
        // HWND_MESSAGE (-3) membuat jendela message-only,
        // nama kelas UTF-16 hidup selama panggilan.
        #[allow(unsafe_code)]
        let window = unsafe {
            CreateWindowExW(
                0,
                class_name.as_ptr(),
                std::ptr::null(),
                0,
                0,
                0,
                0,
                0,
                (-3isize) as *mut c_void,
                std::ptr::null_mut(),
                instance,
                std::ptr::null_mut(),
            )
        };
        if window.is_null() {
            return Err("jendela message-only pemilik clipboard gagal dibuat".to_string());
        }
        Ok(MessageOnlyWindow(window))
    }

    pub fn copy_to_clipboard(text: &str) -> Result<(), String> {
        let units = super::clipboard_utf16_units(text)?;
        let bytes = units.len() * std::mem::size_of::<u16>();
        // Urutan wajib: alokasi + isi memori dulu, buktikan
        // siap diserahkan, baru buka clipboard dan
        // EmptyClipboard TERAKHIR tepat sebelum
        // SetClipboardData. Kegagalan alokasi/kunci/jendela
        // pemilik tidak mengosongkan clipboard lama pemilik.
        // SAFETY: GlobalAlloc hanya menerima flag dan ukuran
        // byte yang sudah dibatasi logika murni.
        #[allow(unsafe_code)]
        let raw = unsafe { GlobalAlloc(GMEM_MOVEABLE, bytes) };
        let mut memory = GlobalMemory(raw);
        if memory.0.is_null() {
            return Err(
                "memori clipboard tidak bisa dialokasikan; clipboard lama tidak disentuh"
                    .to_string(),
            );
        }
        // SAFETY: `memory` handle GlobalAlloc yang masih dimiliki
        // struktur ini; penunjuk hasil kunci dinilai null sebelum
        // dipakai, dan ukurannya persis `bytes` di atas.
        #[allow(unsafe_code)]
        let locked = unsafe { GlobalLock(memory.0) };
        if locked.is_null() {
            return Err(
                "memori clipboard tidak bisa dikunci; clipboard lama tidak disentuh".to_string(),
            );
        }
        // SAFETY: `locked` menunjuk alokasi `bytes` byte yang
        // terkunci; `units` hidup dan panjangnya persis alokasi
        // itu, jadi salinan tidak melewati batas mana pun.
        #[allow(unsafe_code)]
        unsafe {
            std::ptr::copy_nonoverlapping(units.as_ptr(), locked as *mut u16, units.len());
        }
        // SAFETY: alokasi yang sama baru saja dikunci di atas dan
        // belum dibuka; sesudah ini penunjuk kunci tidak dipakai.
        #[allow(unsafe_code)]
        unsafe {
            GlobalUnlock(memory.0);
        }
        // Memori terbukti siap: sekarang pemilik nyata,
        // buka, kosongkan terakhir, serahkan.
        let owner = message_only_window()?;
        let _clipboard = open_clipboard(owner.0)?;
        // SAFETY: clipboard terbuka milik thread ini lewat
        // penjaga di atas dan memori pengganti sudah siap
        // diserahkan; EmptyClipboard tepat sebelum
        // SetClipboardData di bawah.
        #[allow(unsafe_code)]
        let emptied = unsafe { EmptyClipboard() };
        if emptied == 0 {
            return Err(
                "clipboard tidak bisa dikosongkan; clipboard lama tidak disentuh".to_string(),
            );
        }
        // SAFETY: clipboard masih terbuka milik thread ini dan
        // `memory` berisi CF_UNICODETEXT berterminator NUL;
        // keberhasilan menyerahkan kepemilikan ke sistem.
        #[allow(unsafe_code)]
        let handed = unsafe { SetClipboardData(CF_UNICODETEXT, memory.0) };
        if handed.is_null() {
            return Err(
                "teks gagal diserahkan ke clipboard (clipboard lama sudah dikosongkan)".to_string(),
            );
        }
        memory.disown();
        Ok(())
    }

    pub fn read_clipboard() -> Result<String, String> {
        let _clipboard = open_clipboard(std::ptr::null_mut())?;
        // SAFETY: clipboard terbuka milik thread ini lewat
        // penjaga di atas; hasil null berarti tidak ada teks.
        #[allow(unsafe_code)]
        let raw = unsafe { GetClipboardData(CF_UNICODETEXT) };
        if raw.is_null() {
            return Err("clipboard tidak berisi teks".to_string());
        }
        // Handle milik sistem: hanya dikunci untuk dibaca, tidak
        // pernah dibebaskan atau disimpan melewati penjaga.
        // SAFETY: `raw` handle clipboard dari GetClipboardData
        // selagi clipboard terbuka; GlobalSize/GlobalLock hanya
        // menilai/mengunci handle itu.
        #[allow(unsafe_code)]
        let (size, locked) = unsafe { (GlobalSize(raw), GlobalLock(raw)) };
        if locked.is_null() || size < std::mem::size_of::<u16>() {
            if !locked.is_null() {
                // SAFETY: handle yang sama baru saja dikunci di
                // atas dan belum dibuka.
                #[allow(unsafe_code)]
                unsafe {
                    GlobalUnlock(raw);
                }
            }
            return Err("isi clipboard tidak bisa dibaca".to_string());
        }
        let unit_count = (size / std::mem::size_of::<u16>()).min(super::MAX_CLIPBOARD_UNITS + 1);
        // SAFETY: `locked` menunjuk alokasi clipboard terkunci
        // sebesar `size` byte; irisan dibatasi `unit_count` unit
        // yang tidak melewati ukuran itu, dan disalin keluar
        // sebelum kunci dibuka.
        #[allow(unsafe_code)]
        let units: Vec<u16> =
            unsafe { std::slice::from_raw_parts(locked as *const u16, unit_count).to_vec() };
        // SAFETY: handle yang sama dikunci di atas dan belum
        // dibuka; sesudah ini penunjuk kunci tidak dipakai.
        #[allow(unsafe_code)]
        unsafe {
            GlobalUnlock(raw);
        }
        super::clipboard_text_from_utf16(&units)
    }

    pub fn open_settings(page: SettingsPage) -> Result<(), String> {
        let uri = match page {
            SettingsPage::General => "ms-settings:",
            SettingsPage::Wifi => "ms-settings:network-wifi",
            SettingsPage::Bluetooth => "ms-settings:bluetooth",
            SettingsPage::Sound => "ms-settings:sound",
            SettingsPage::Display => "ms-settings:display",
            SettingsPage::Battery => "ms-settings:batterysaver",
            SettingsPage::Privacy => "ms-settings:privacy",
        };
        // Explorer dari SystemRoot tervalidasi, bukan PATH dan bukan
        // path tetap yang bisa salah drive/ditanami.
        let system_root = std::env::var("SystemRoot").ok();
        let explorer =
            crate::desktop_state::windows_system_program(system_root.as_deref(), "explorer.exe")
                .ok_or_else(|| {
                    "SystemRoot tidak bisa divalidasi; pengaturan ditolak".to_string()
                })?;
        super::run_fixed(&explorer, &[uri])
    }

    pub fn shutdown(restart: bool) -> Result<(), String> {
        // shutdown.exe dari SystemRoot tervalidasi, bukan PATH.
        let system_root = std::env::var("SystemRoot").ok();
        let program =
            crate::desktop_state::windows_system_program(system_root.as_deref(), "shutdown.exe")
                .ok_or_else(|| {
                    "SystemRoot tidak bisa divalidasi; matikan laptop ditolak".to_string()
                })?;
        super::run_fixed(&program, &[if restart { "/r" } else { "/s" }, "/t", "0"])
    }

    /// Program sistem tervalidasi untuk sakelar radio; bukan PATH.
    fn system_program(name: &str) -> Result<String, String> {
        let system_root = std::env::var("SystemRoot").ok();
        crate::desktop_state::windows_system_program(system_root.as_deref(), name)
            .ok_or_else(|| "SystemRoot tidak bisa divalidasi; sakelar radio ditolak".to_string())
    }

    pub fn set_radio(target: RadioTarget, on: bool) -> Result<(), String> {
        // Semua jalur ini butuh hak admin di Windows; bila SEMAR
        // tidak berjalan sebagai admin, perintah sistemnya gagal
        // dan kegagalan teknis itu dilaporkan apa adanya.
        let hasil = match target {
            RadioTarget::Wifi => {
                // Nama antarmuka wifi bawaan "Wi-Fi" (kadang
                // "WiFi"); keduanya dicoba berurutan.
                let netsh = system_program("netsh.exe")?;
                let admin = if on {
                    "admin=enabled"
                } else {
                    "admin=disabled"
                };
                super::run_fixed(
                    &netsh,
                    &["interface", "set", "interface", "name=Wi-Fi", admin],
                )
                .or_else(|_| {
                    super::run_fixed(
                        &netsh,
                        &["interface", "set", "interface", "name=WiFi", admin],
                    )
                })
            }
            RadioTarget::Bluetooth => {
                // Layanan bluetooth Windows (bthserv): berhenti =
                // bluetooth mati, jalan = bluetooth hidup lagi.
                let sc = system_program("sc.exe")?;
                super::run_fixed(&sc, &[if on { "start" } else { "stop" }, "bthserv"])
            }
            RadioTarget::Airplane => {
                // Windows tidak menyediakan API publik mode
                // pesawat; menulis SystemRadioState hanya trik
                // pihak ketiga yang tidak terbukti menggerakkan
                // radio, jadi SEMAR gagal jujur di sini alih-alih
                // mengklaim sukses dari nilai registri. Status
                // tetap bisa dibaca (radio_status). Jalan yang
                // benar: sakelar wifi/bluetooth di atas, atau
                // mode pesawat dari Pengaturan Windows.
                let _ = on;
                Err("mode pesawat Windows tidak punya API publik; \
                     pakai sakelar wifi/bluetooth atau Pengaturan Windows"
                    .to_string())
            }
            RadioTarget::Hotspot => {
                // Hosted network netsh: jalur lama yang masih ada
                // di banyak driver wifi; driver tanpa dukungan
                // gagal jujur di sini.
                let netsh = system_program("netsh.exe")?;
                if on {
                    super::run_fixed(&netsh, &["wlan", "set", "hostednetwork", "mode=allow"])
                        .and_then(|()| {
                            super::run_fixed(&netsh, &["wlan", "start", "hostednetwork"])
                        })
                } else {
                    super::run_fixed(&netsh, &["wlan", "stop", "hostednetwork"])
                }
            }
        };
        hasil.map_err(|e| {
            format!(
                "{} {} tidak tercapai (sakelar radio Windows butuh hak admin; jalankan SEMAR sebagai admin bila gagal): {e}",
                target.label(),
                if on { "nyala" } else { "mati" }
            )
        })
    }

    /// Volume keluaran Windows lewat WinMM waveOut
    /// (perangkat bawaan): kata rendah/tinggi = kanal
    /// kiri/kanan 0..=65535. Persen yang dilaporkan kanal
    /// terkeras, bukan rata-rata. Bisu terpisah endpoint
    /// Windows TIDAK terbaca jalur WinMM ini (residu fisik:
    /// bisu dari tombol/sistem bisa tetap menyala walau
    /// level > 0); bisu di sini level nol dengan level
    /// sebelum bisu tersimpan untuk dipulihkan.
    fn baca_volume_mentah() -> Result<KeadaanVolume, String> {
        aborted()?;
        let mut volume: u32 = 0;
        // SAFETY: penunjuk volume sah selama panggilan;
        // device WAVE_MAPPER (-1) perangkat keluaran bawaan.
        #[allow(unsafe_code)]
        let hasil = unsafe { waveOutGetVolume(usize::MAX as *mut c_void, &mut volume) };
        if hasil != 0 {
            return Err(format!(
                "volume Windows tidak bisa dibaca (waveOutGetVolume kode {hasil})"
            ));
        }
        Ok(KeadaanVolume {
            kiri: (volume & 0xffff) as u16,
            kanan: (volume >> 16) as u16,
            bisu_terpisah: None,
        })
    }

    fn tulis_volume_mentah(kiri: u16, kanan: u16) -> Result<(), String> {
        aborted()?;
        let volume = u32::from(kiri) | (u32::from(kanan) << 16);
        // SAFETY: nilai volume terkemas dua kanal; device
        // WAVE_MAPPER.
        #[allow(unsafe_code)]
        let hasil = unsafe { waveOutSetVolume(usize::MAX as *mut c_void, volume) };
        if hasil != 0 {
            return Err(format!(
                "volume Windows tidak bisa diatur (waveOutSetVolume kode {hasil})"
            ));
        }
        Ok(())
    }

    pub fn volume_status() -> Result<VolumeStatus, String> {
        let keadaan = baca_volume_mentah()?;
        Ok(VolumeStatus {
            percent: keadaan.persen(),
            muted: keadaan.bisu(),
        })
    }

    pub fn set_volume_percent(percent: u8) -> Result<(), String> {
        let percent = super::validasi_persen_volume(percent)?;
        // Pertahankan rasio keseimbangan kanal: kanal
        // terkeras ke sasaran, kanal lain sebanding.
        let awal = baca_volume_mentah()?;
        let (kiri, kanan) = skala_kanal_volume(awal.kiri, awal.kanan, percent);
        tulis_volume_mentah(kiri, kanan)?;
        let terbaca = baca_volume_mentah()?;
        let toleransi = 65535u32 / 50; // ±2 persen per kanal
        if u32::from(terbaca.kiri).abs_diff(u32::from(kiri)) > toleransi
            || u32::from(terbaca.kanan).abs_diff(u32::from(kanan)) > toleransi
        {
            return Err(format!(
                "volume diatur ke {percent}% (kiri {kiri}, kanan {kanan}) tetapi terbaca kiri {}, kanan {}",
                terbaca.kiri, terbaca.kanan
            ));
        }
        Ok(())
    }

    pub fn wifi_status() -> Result<WifiInfo, String> {
        let netsh = system_program("netsh.exe")?;
        let raw = super::capture_result(&netsh, &["wlan", "show", "interfaces"])
            .map_err(|e| format!("keadaan wifi tidak bisa dibaca: {e}"))?;
        super::parse_netsh_wifi_ssid(&raw)
            .map(|ssid| WifiInfo { ssid })
            .ok_or_else(|| "keluaran netsh wlan show interfaces tidak bisa diurai".to_string())
    }

    pub fn radio_status(target: RadioTarget) -> Result<bool, String> {
        let tidak_terbaca = |e: String| format!("status {} tidak bisa dibaca: {e}", target.label());
        match target {
            RadioTarget::Wifi => {
                let netsh = system_program("netsh.exe")?;
                let raw = super::capture_result(&netsh, &["interface", "show", "interface"])
                    .map_err(tidak_terbaca)?;
                super::parse_netsh_wifi_admin(&raw)
                    .ok_or_else(|| "keluaran netsh interface tidak bisa diurai".to_string())
            }
            RadioTarget::Bluetooth => {
                let sc = system_program("sc.exe")?;
                let raw =
                    super::capture_result(&sc, &["query", "bthserv"]).map_err(tidak_terbaca)?;
                super::parse_sc_service_running(&raw)
                    .ok_or_else(|| "keluaran sc query bthserv tidak bisa diurai".to_string())
            }
            RadioTarget::Airplane => {
                let reg = system_program("reg.exe")?;
                let raw = super::capture_result(
                    &reg,
                    &[
                        "query",
                        r"HKLM\SYSTEM\CurrentControlSet\Control\RadioManagement",
                        "/v",
                        "SystemRadioState",
                    ],
                )
                .map_err(tidak_terbaca)?;
                super::parse_reg_airplane(&raw).ok_or_else(|| {
                    "keluaran reg query SystemRadioState tidak bisa diurai".to_string()
                })
            }
            RadioTarget::Hotspot => {
                let netsh = system_program("netsh.exe")?;
                let raw = super::capture_result(&netsh, &["wlan", "show", "hostednetwork"])
                    .map_err(tidak_terbaca)?;
                // Locale Inggris: "Status : Started/Not started".
                let lower = raw.to_ascii_lowercase();
                if lower.contains("not started") {
                    Ok(false)
                } else if lower.contains("started") {
                    Ok(true)
                } else {
                    Err("keluaran netsh wlan show hostednetwork tidak bisa diurai".to_string())
                }
            }
        }
    }
}

#[cfg(windows)]
impl Desktop for SystemDesktop {
    fn abort(&self) {
        catat_berhenti_darurat();
    }
    fn resume(&self) {
        ABORT.store(false, std::sync::atomic::Ordering::SeqCst);
    }
    fn keyboard_guard(&self) -> Result<(), String> {
        windows_impl::keyboard_guard()
    }
    fn pointer_guard(&self) -> Result<(), String> {
        windows_impl::pointer_guard()
    }
    fn type_text(&self, text: &str) -> Result<(), String> {
        windows_impl::type_text(text)
    }
    fn press_key(&self, combo: &str) -> Result<(), String> {
        windows_impl::press_key(combo)
    }
    fn move_mouse(&self, x: i32, y: i32) -> Result<(), String> {
        windows_impl::move_mouse(x, y)
    }
    fn click_mouse(
        &self,
        button: MouseButton,
        count: u32,
        at: Option<(i32, i32)>,
    ) -> Result<(), String> {
        windows_impl::click_mouse(button, count, at)
    }
    fn click_mouse_terikat(
        &self,
        button: MouseButton,
        count: u32,
        at: Option<(i32, i32)>,
        ikatan: &IkatanTargetKlik,
    ) -> Result<(), String> {
        windows_impl::click_mouse_terikat(button, count, at, ikatan)
    }
    fn activate_window(&self, id: &str) -> Result<(), String> {
        windows_impl::activate_window(id)
    }
    fn close_window(&self, id: &str) -> Result<(), String> {
        windows_impl::close_window(id)
    }
    fn scroll(&self, clicks: i32) -> Result<(), String> {
        windows_impl::scroll(clicks)
    }
    fn focus_app(&self, name: &str) -> Result<(), String> {
        windows_impl::focus_app(name)
    }
    fn close_app(&self, name: &str) -> Result<(), String> {
        windows_impl::close_app(name)
    }
    fn volume(&self, action: VolumeAction) -> Result<(), String> {
        windows_impl::volume(action)
    }
    fn open_settings(&self, page: SettingsPage) -> Result<(), String> {
        windows_impl::open_settings(page)
    }
    fn windows(&self) -> Result<Vec<WindowSnapshot>, String> {
        crate::uia::windows().map_err(|e| e.to_string())
    }
    fn elements(&self) -> Result<Vec<ElementSnapshot>, String> {
        crate::uia::elements().map_err(|e| e.to_string())
    }
    fn grounding_elements(&self) -> Result<Vec<GroundingElement>, String> {
        crate::uia::grounding().map_err(|e| e.to_string())
    }
    fn grounding_elements_with_truncation(&self) -> Result<(Vec<GroundingElement>, bool), String> {
        crate::uia::grounding_with_truncation().map_err(|e| e.to_string())
    }
    fn activate_element(&self, identity: &ElementIdentity) -> Result<(), String> {
        if !identity.siap_untuk_aksi() {
            return Err(
                "identitas elemen tidak stabil (tanpa id elemen dan tanpa bounds); aktivasi batal agar tidak mengenai elemen pengganti"
                    .to_string(),
            );
        }
        crate::uia::activate(identity).map_err(|e| e.to_string())
    }
    fn type_in_element(&self, identity: &ElementIdentity, text: &str) -> Result<(), String> {
        if !identity.siap_untuk_aksi() {
            return Err(
                "identitas elemen tidak stabil (tanpa id elemen dan tanpa bounds); ketik batal agar tidak mengenai kolom pengganti"
                    .to_string(),
            );
        }
        crate::uia::type_in(identity, text).map_err(|e| e.to_string())
    }
    fn activate_element_tanpa_fokus(
        &self,
        identity: &ElementIdentity,
    ) -> Result<crate::sembuh::JalurAksi, String> {
        if !identity.siap_untuk_aksi() {
            return Err(
                "identitas elemen tidak stabil (tanpa id elemen dan tanpa bounds); aktivasi tanpa fokus batal"
                    .to_string(),
            );
        }
        // Pattern-first tanpa cadangan: pola dibaca dari
        // snapshot segar elemen beridentitas persis ini,
        // rencana tanpa SendInput, lalu aktivasi UIA yang
        // sendiri meng-enumerasi ulang dan hanya memanggil
        // Invoke/SelectionItem/Toggle (tidak pernah klik
        // koordinat). Elemen tanpa pola gagal jujur di sini,
        // bukan jatuh ke input sintetis pencuri fokus.
        let elements = crate::uia::elements().map_err(|e| e.to_string())?;
        let cocok: Vec<&ElementSnapshot> =
            elements.iter().filter(|e| identity.matches(e)).collect();
        let element = match cocok.len() {
            1 => cocok[0],
            0 => {
                return Err(
                    "elemen UIA beridentitas persis tidak ditemukan di snapshot segar; aktivasi tanpa fokus batal"
                        .to_string(),
                )
            }
            n => {
                return Err(format!(
                    "ada {n} elemen UIA beridentitas sama; aktivasi tanpa fokus batal, sebutkan pembedanya"
                ))
            }
        };
        if !elemen_siap_tanpa_fokus(element) {
            return Err(
                "elemen UIA nonaktif/tersembunyi di snapshot segar; aktivasi tanpa fokus batal"
                    .to_string(),
            );
        }
        let rencana = crate::sembuh::rencana_jalur(
            crate::sembuh::PolaTersedia::dari_elemen(element),
            crate::sembuh::MaksudAksi::Aktivasi,
            false,
        );
        let Some(jalur) = rencana.first().copied() else {
            return Err(
                "elemen UIA tidak menyediakan Invoke/SelectionItem/Toggle; aktivasi tanpa fokus gagal jujur tanpa SendInput"
                    .to_string(),
            );
        };
        crate::uia::activate(identity).map_err(|e| e.to_string())?;
        Ok(jalur)
    }
    fn type_in_element_tanpa_fokus(
        &self,
        identity: &ElementIdentity,
        text: &str,
    ) -> Result<crate::sembuh::JalurAksi, String> {
        if !identity.siap_untuk_aksi() {
            return Err(
                "identitas elemen tidak stabil (tanpa id elemen dan tanpa bounds); ketik tanpa fokus batal"
                    .to_string(),
            );
        }
        // Hanya ValuePattern: kolom yang di snapshot segar
        // tidak menawarkan set_text tidak diketik lewat
        // jalur ini, karena cadangan UIA-nya adalah
        // SetFocus + SendInput. Residu jujur: SetValue UIA
        // saat ini masih meminta SetFocus di dalam jendela
        // foreground yang sama sebelum menulis (lihat
        // uia.rs); yang dijamin jalur ini adalah tanpa
        // input sintetis dan tanpa pindah jendela.
        let elements = crate::uia::elements().map_err(|e| e.to_string())?;
        let cocok: Vec<&ElementSnapshot> =
            elements.iter().filter(|e| identity.matches(e)).collect();
        let element = match cocok.len() {
            1 => cocok[0],
            0 => {
                return Err(
                    "kolom UIA beridentitas persis tidak ditemukan di snapshot segar; ketik tanpa fokus batal"
                        .to_string(),
                )
            }
            n => {
                return Err(format!(
                    "ada {n} kolom UIA beridentitas sama; ketik tanpa fokus batal, sebutkan pembedanya"
                ))
            }
        };
        // Sama seperti aktivasi: kolom nonaktif/tersembunyi di
        // snapshot segar tidak di-SetValue dari belakang.
        if !elemen_siap_tanpa_fokus(element) {
            return Err(
                "kolom UIA nonaktif/tersembunyi di snapshot segar; ketik tanpa fokus batal"
                    .to_string(),
            );
        }
        let rencana = crate::sembuh::rencana_jalur(
            crate::sembuh::PolaTersedia::dari_elemen(element),
            crate::sembuh::MaksudAksi::Ketik,
            false,
        );
        if rencana.is_empty() {
            return Err(
                "kolom UIA tidak menyediakan ValuePattern bisa-tulis; ketik tanpa fokus gagal jujur tanpa SendInput"
                    .to_string(),
            );
        }
        crate::uia::type_in(identity, text).map_err(|e| e.to_string())?;
        Ok(crate::sembuh::JalurAksi::Value)
    }
    fn periksa_desktop_virtual(
        &self,
        window_id: &str,
    ) -> Result<crate::sembuh::KemampuanDesktopVirtual, String> {
        let hwnd = crate::sembuh::hwnd_dari_id_jendela(window_id)?;
        crate::sembuh::periksa_desktop_virtual(hwnd)
    }
    fn copy_to_clipboard(&self, text: &str) -> Result<(), String> {
        windows_impl::copy_to_clipboard(text)
    }
    fn read_clipboard(&self) -> Result<String, String> {
        windows_impl::read_clipboard()
    }
    fn media_control(&self, action: MediaAction) -> Result<(), String> {
        windows_impl::media_control(action)
    }
    fn lock_screen(&self) -> Result<(), String> {
        windows_impl::lock_screen()
    }
    fn battery_status(&self) -> Result<BatteryInfo, String> {
        windows_impl::battery_status()
    }
    fn wifi_status(&self) -> Result<WifiInfo, String> {
        windows_impl::wifi_status()
    }
    fn volume_status(&self) -> Result<VolumeStatus, String> {
        windows_impl::volume_status()
    }
    fn set_volume_percent(&self, percent: u8) -> Result<(), String> {
        windows_impl::set_volume_percent(percent)
    }
    fn screenshot_png(&self) -> Result<Vec<u8>, String> {
        // Monitor PRIMER saja persis: DXGI hanya memilih
        // output primer, fallback GDI layar virtual di-crop
        // ke geometri primer terbaca (SM_CXSCREEN/
        // SM_CYSCREEN di origin (0,0)). Gambar yang tidak
        // terbukti persis primer adalah galat, bukan label
        // primer atas monitor lain.
        let (lebar, tinggi) = windows_impl::ukuran_monitor_primer()?;
        let tangkapan = crate::dxgi::tangkap_layar_primer(500, lebar, tinggi)?;
        crate::visual2::encode_png_terkompresi(&tangkapan.gambar)
            .map_err(|e| format!("tangkapan layar tidak bisa dienkode PNG: {e}"))
    }
    fn shutdown(&self) -> Result<(), String> {
        windows_impl::shutdown(false)
    }
    fn restart(&self) -> Result<(), String> {
        windows_impl::shutdown(true)
    }
    fn set_radio(&self, target: RadioTarget, on: bool) -> Result<(), String> {
        windows_impl::set_radio(target, on)
    }
    fn radio_status(&self, target: RadioTarget) -> Result<bool, String> {
        windows_impl::radio_status(target)
    }
}
