//! Parser perintah teks deterministik (Bahasa Indonesia / Inggris)
//! dan klasifikasi risiko. Tidak ada shell di mana pun: perintah yang
//! tidak dikenal persis bentuknya selalu ditolak.

use std::collections::BTreeSet;
use std::path::PathBuf;

use crate::desktop::{MouseButton, SettingsPage, VolumeAction};
use crate::sandbox::{validate_relative_path, MAX_WRITE_BYTES};

pub const MAX_COMMAND_BYTES: usize = 4096;
pub const MAX_NOTIFY_BYTES: usize = 512;
pub const MAX_URL_BYTES: usize = 2048;

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Action {
    Status,
    Stop,
    Reset,
    Notify {
        text: String,
    },
    List,
    Read {
        path: PathBuf,
    },
    CreateFile {
        path: PathBuf,
        content: String,
    },
    OpenApp {
        name: String,
    },
    OpenUrl {
        url: String,
    },
    TypeText {
        text: String,
    },
    PressKey {
        combo: String,
    },
    MoveMouse {
        x: u32,
        y: u32,
    },
    ClickMouse {
        button: MouseButton,
        count: u32,
        at: Option<(u32, u32)>,
    },
    ScrollMouse {
        clicks: i32,
    },
    FocusApp {
        name: String,
    },
    CloseApp {
        name: String,
    },
    Volume {
        action: VolumeAction,
    },
    OpenSettings {
        page: SettingsPage,
    },
}

impl Action {
    pub fn kind(&self) -> &'static str {
        match self {
            Action::Status => "status",
            Action::Stop => "stop",
            Action::Reset => "reset",
            Action::Notify { .. } => "notify",
            Action::List => "list",
            Action::Read { .. } => "read",
            Action::CreateFile { .. } => "create_file",
            Action::OpenApp { .. } => "open_app",
            Action::OpenUrl { .. } => "open_url",
            Action::TypeText { .. } => "type_text",
            Action::PressKey { .. } => "press_key",
            Action::MoveMouse { .. } => "move_mouse",
            Action::ClickMouse { .. } => "click_mouse",
            Action::ScrollMouse { .. } => "scroll_mouse",
            Action::FocusApp { .. } => "focus_app",
            Action::CloseApp { .. } => "close_app",
            Action::Volume { .. } => "volume",
            Action::OpenSettings { .. } => "open_settings",
        }
    }

    /// Tampilan persis aksi untuk ditunjukkan sebelum aksi berisiko jalan.
    pub fn display_exact(&self) -> String {
        match self {
            Action::Status => "status".to_string(),
            Action::Stop => "berhenti (stop darurat)".to_string(),
            Action::Reset => "reset (aktifkan lagi sesudah berhenti)".to_string(),
            Action::Notify { text } => format!("notifikasi: {text}"),
            Action::List => "daftar file di sandbox".to_string(),
            Action::Read { path } => format!("baca file {}", path.display()),
            Action::CreateFile { path, content } => {
                format!("buat file {} dengan isi persis:\n{content}", path.display())
            }
            Action::OpenApp { name } => format!("buka aplikasi {name}"),
            Action::OpenUrl { url } => format!("buka URL {url}"),
            Action::TypeText { text } => {
                format!("ketik teks persis di aplikasi fokus:\n{text}")
            }
            Action::PressKey { combo } => format!("tekan tombol {combo}"),
            Action::MoveMouse { x, y } => format!("gerakkan kursor ke ({x}, {y})"),
            Action::ClickMouse { button, count, at } => {
                let where_text = match at {
                    Some((x, y)) => format!(" di ({x}, {y})"),
                    None => " di posisi kursor".to_string(),
                };
                format!("klik {} {} kali{}", button.label(), count, where_text)
            }
            Action::ScrollMouse { clicks } => {
                let arah = if *clicks >= 0 { "bawah" } else { "atas" };
                format!("gulir ke {arah} {} klik", clicks.unsigned_abs())
            }
            Action::FocusApp { name } => format!("fokus aplikasi {name}"),
            Action::CloseApp { name } => format!("tutup aplikasi {name}"),
            Action::Volume { action } => format!("volume {}", action.label()),
            Action::OpenSettings { page } => {
                format!("buka pengaturan {}", page.label())
            }
        }
    }

    /// Encoding kanonik untuk hash persetujuan: setiap field diberi
    /// awalan panjang 8 byte big-endian supaya tidak ada ambiguitas batas.
    pub fn canonical_bytes(&self, nonce: &[u8], expiry_unix: u64) -> Vec<u8> {
        fn push_field(out: &mut Vec<u8>, field: &[u8]) {
            out.extend_from_slice(&(field.len() as u64).to_be_bytes());
            out.extend_from_slice(field);
        }
        let mut out = Vec::new();
        push_field(&mut out, b"semar-approval-v1");
        push_field(&mut out, self.kind().as_bytes());
        match self {
            Action::Notify { text } => push_field(&mut out, text.as_bytes()),
            Action::Read { path } => push_field(&mut out, path.to_string_lossy().as_bytes()),
            Action::CreateFile { path, content } => {
                push_field(&mut out, path.to_string_lossy().as_bytes());
                push_field(&mut out, content.as_bytes());
            }
            Action::OpenApp { name } => push_field(&mut out, name.as_bytes()),
            Action::OpenUrl { url } => push_field(&mut out, url.as_bytes()),
            Action::TypeText { text } => push_field(&mut out, text.as_bytes()),
            Action::PressKey { combo } => push_field(&mut out, combo.as_bytes()),
            Action::MoveMouse { x, y } => {
                push_field(&mut out, &x.to_be_bytes());
                push_field(&mut out, &y.to_be_bytes());
            }
            Action::ClickMouse { button, count, at } => {
                push_field(&mut out, button.label().as_bytes());
                push_field(&mut out, &count.to_be_bytes());
                match at {
                    Some((x, y)) => {
                        push_field(&mut out, &x.to_be_bytes());
                        push_field(&mut out, &y.to_be_bytes());
                    }
                    None => push_field(&mut out, b"cursor"),
                }
            }
            Action::ScrollMouse { clicks } => push_field(&mut out, &clicks.to_be_bytes()),
            Action::FocusApp { name } => push_field(&mut out, name.as_bytes()),
            Action::CloseApp { name } => push_field(&mut out, name.as_bytes()),
            Action::Volume { action } => push_field(&mut out, action.label().as_bytes()),
            Action::OpenSettings { page } => push_field(&mut out, page.label().as_bytes()),
            Action::Status | Action::Stop | Action::Reset | Action::List => {}
        }
        push_field(&mut out, &expiry_unix.to_be_bytes());
        push_field(&mut out, nonce);
        out
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Classification {
    /// Sepele: langsung jalan tanpa izin.
    Trivial,
    /// Berisiko: wajib persetujuan eksplisit sekali pakai.
    Risky,
    /// Selalu ditolak.
    Blocked(String),
}

impl Classification {
    pub fn label(&self) -> &'static str {
        match self {
            Classification::Trivial => "SEPELE",
            Classification::Risky => "BERISIKO",
            Classification::Blocked(_) => "BLOCK",
        }
    }
}

pub fn classify_action(action: &Action) -> Classification {
    match action {
        // Aksi yang mengubah keadaan, berdampak keluar, atau membatalkan
        // berhenti darurat wajib izin. Sisanya sepele langsung jalan.
        // Membuka URL termasuk berisiko: GET bisa memicu aksi di situs
        // yang sudah login dan bisa menjadi jalur keluar data sandbox.
        Action::CreateFile { .. }
        | Action::OpenUrl { .. }
        | Action::Reset
        | Action::TypeText { .. }
        | Action::PressKey { .. }
        | Action::ClickMouse { .. }
        | Action::CloseApp { .. } => Classification::Risky,
        _ => Classification::Trivial,
    }
}

/// Karakter format tak terlihat (bidi, zero-width, soft hyphen) yang
/// bisa membuat tampilan aksi persis berbeda dari aksi sebenarnya.
pub fn is_invisible_format(c: char) -> bool {
    matches!(c,
        '\u{00ad}' | '\u{180e}' | '\u{200b}'..='\u{200f}' | '\u{202a}'..='\u{202e}'
        | '\u{2060}'..='\u{2064}' | '\u{2066}'..='\u{206f}' | '\u{feff}'
        | '\u{034f}' | '\u{061c}' | '\u{115f}' | '\u{1160}' | '\u{2028}' | '\u{2029}'
        | '\u{3164}' | '\u{ffa0}' | '\u{e0000}'..='\u{e007f}')
}

/// Kata kerja yang selalu ditolak: shell bebas, hapus, kata sandi, uang.
const BLOCKED_VERBS: &[&str] = &[
    "hapus",
    "delete",
    "rm",
    "del",
    "unlink",
    "format",
    "shell",
    "terminal",
    "powershell",
    "cmd",
    "bash",
    "sh",
    "zsh",
    "exec",
    "run",
    "jalankan",
    "password",
    "sandi",
    "kata-sandi",
    "login",
    "uang",
    "transfer",
    "bayar",
    "payment",
    "pay",
    "kirim-uang",
    "beli",
    "buy",
    "jual",
    "sell",
    "sudo",
    "chmod",
    "chown",
    "kill",
    "matikan-proses",
];

/// Validasi URL: hanya https, tanpa kredensial, tanpa spasi/kontrol/backslash.
pub fn validate_https_url(url: &str) -> Result<(), String> {
    if url.len() > MAX_URL_BYTES {
        return Err("URL terlalu panjang".to_string());
    }
    if url
        .chars()
        .any(|c| c.is_control() || c == ' ' || c == '\\' || c == '"' || c == '\'' || c == '`')
    {
        return Err("URL mengandung karakter terlarang".to_string());
    }
    if url.contains([';', '$', '(', ')', '|', '<', '>', '^', '{', '}', '\u{7f}'])
        || url.chars().any(is_invisible_format)
    {
        return Err("URL mengandung karakter terlarang".to_string());
    }
    let rest = url
        .strip_prefix("https://")
        .ok_or_else(|| "hanya URL https:// yang boleh dibuka".to_string())?;
    if rest.is_empty() {
        return Err("URL tidak punya host".to_string());
    }
    let authority_end = rest.find(['/', '?', '#']).unwrap_or(rest.len());
    let authority = &rest[..authority_end];
    if authority.is_empty() {
        return Err("URL tidak punya host".to_string());
    }
    if authority.contains('@') {
        return Err("URL dengan kredensial ditolak".to_string());
    }
    if authority.contains('%') {
        return Err("host URL tidak valid".to_string());
    }
    let (host, port) = match authority.rsplit_once(':') {
        Some((h, p)) if !p.is_empty() && p.chars().all(|c| c.is_ascii_digit()) => (h, Some(p)),
        Some(_) => return Err("port URL tidak valid".to_string()),
        None => (authority, None),
    };
    if let Some(p) = port {
        let value: u32 = p.parse().map_err(|_| "port URL tidak valid".to_string())?;
        if value == 0 || value > 65535 {
            return Err("port URL tidak valid".to_string());
        }
    }
    let host_valid = !host.is_empty()
        && host.len() <= 253
        && host
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || c == '.' || c == '-')
        && host.split('.').all(|label| {
            !label.is_empty()
                && label.len() <= 63
                && !label.starts_with('-')
                && !label.ends_with('-')
        });
    if !host_valid {
        return Err("host URL tidak valid".to_string());
    }
    validate_public_host(host)?;
    Ok(())
}

/// Host URL harus publik: loopback, privat, link-local, metadata,
/// nama lokal, dan pengkodean IP non-kanonik (desimal/heksa/oktal
/// tunggal) selalu ditolak, walau membuka URL kini wajib izin.
fn validate_public_host(host: &str) -> Result<(), String> {
    let lower = host.to_ascii_lowercase();
    if lower == "localhost"
        || lower.ends_with(".localhost")
        || lower.ends_with(".local")
        || lower.ends_with(".internal")
        || lower.ends_with(".home.arpa")
        || !lower.contains('.')
    {
        return Err("host URL lokal/internal ditolak".to_string());
    }
    let labels: Vec<&str> = lower.split('.').collect();
    let numeric_label = |label: &str| {
        !label.is_empty()
            && (label.chars().all(|c| c.is_ascii_digit())
                || label
                    .strip_prefix("0x")
                    .map(|rest| !rest.is_empty() && rest.chars().all(|c| c.is_ascii_hexdigit()))
                    .unwrap_or(false))
    };
    if labels.iter().all(|label| numeric_label(label)) {
        // Bentuk IP: hanya dotted-quad kanonik publik yang boleh.
        if labels.len() != 4 {
            return Err("host IP non-kanonik ditolak".to_string());
        }
        let mut octets = [0u32; 4];
        for (i, label) in labels.iter().enumerate() {
            if label.len() > 1 && label.starts_with('0') {
                return Err("host IP non-kanonik ditolak".to_string());
            }
            octets[i] = label
                .parse()
                .map_err(|_| "host IP tidak valid".to_string())?;
            if octets[i] > 255 {
                return Err("host IP tidak valid".to_string());
            }
        }
        let [a, b, _, _] = octets;
        let non_public = a == 0
            || a == 10
            || a == 127
            || (a == 100 && (64..=127).contains(&b))
            || (a == 169 && b == 254)
            || (a == 172 && (16..=31).contains(&b))
            || (a == 192 && b == 0)
            || (a == 192 && b == 88)
            || (a == 192 && b == 168)
            || (a == 198 && (b == 18 || b == 19 || b == 51))
            || (a == 203 && b == 0)
            || a >= 224;
        if non_public {
            return Err("host IP lokal/privat ditolak".to_string());
        }
    } else if labels.last().map(|tld| numeric_label(tld)).unwrap_or(false) {
        return Err("host URL tidak valid".to_string());
    }
    Ok(())
}

/// Host saja dari URL yang sudah valid (untuk audit log, tanpa query/token).
pub fn url_host(url: &str) -> String {
    let rest = url.strip_prefix("https://").unwrap_or(url);
    let end = rest.find(['/', '?', '#']).unwrap_or(rest.len());
    rest[..end].to_string()
}

fn split_first_word(input: &str) -> (&str, &str) {
    let trimmed = input.trim();
    match trimmed.find(char::is_whitespace) {
        Some(idx) => (&trimmed[..idx], trimmed[idx..].trim_start()),
        None => (trimmed, ""),
    }
}

/// Parse satu perintah teks. `allow_apps` adalah nama aplikasi yang
/// diizinkan konfigurasi; membuka nama di luar daftar itu ditolak.
pub fn parse_command(input: &str, allow_apps: &BTreeSet<String>) -> Result<Action, String> {
    if input.len() > MAX_COMMAND_BYTES {
        return Err(format!(
            "perintah terlalu panjang (batas {MAX_COMMAND_BYTES} byte)"
        ));
    }
    if input.chars().any(|c| c.is_control() && c != '\t') {
        return Err("perintah mengandung karakter kontrol".to_string());
    }
    if input.chars().any(is_invisible_format) {
        return Err(
            "perintah mengandung karakter tak terlihat (bidi/zero-width) yang ditolak".to_string(),
        );
    }
    let trimmed = input.trim();
    if trimmed.is_empty() {
        return Err("perintah kosong".to_string());
    }
    let (verb_raw, rest) = split_first_word(trimmed);
    let verb = verb_raw.to_ascii_lowercase();

    if BLOCKED_VERBS.contains(&verb.as_str()) {
        return Err(format!(
            "perintah '{verb}' selalu ditolak (shell/hapus/kata sandi/uang tidak ada di SEMAR)"
        ));
    }

    match verb.as_str() {
        "status" => {
            if !rest.is_empty() {
                return Err("status tidak memakai argumen".to_string());
            }
            Ok(Action::Status)
        }
        "berhenti" | "stop" => {
            if !rest.is_empty() {
                return Err("berhenti tidak memakai argumen".to_string());
            }
            Ok(Action::Stop)
        }
        "reset" | "pulihkan" => {
            if !rest.is_empty() {
                return Err("reset tidak memakai argumen".to_string());
            }
            Ok(Action::Reset)
        }
        "notifikasi" | "notify" => {
            if rest.is_empty() {
                return Err("notifikasi butuh teks".to_string());
            }
            if rest.len() > MAX_NOTIFY_BYTES {
                return Err(format!(
                    "teks notifikasi terlalu panjang (batas {MAX_NOTIFY_BYTES} byte)"
                ));
            }
            Ok(Action::Notify {
                text: rest.to_string(),
            })
        }
        "daftar" | "list" => {
            let arg = rest.to_ascii_lowercase();
            if arg.is_empty() || arg == "file" || arg == "berkas" || arg == "files" {
                Ok(Action::List)
            } else {
                Err("daftar hanya untuk file di sandbox: 'daftar file'".to_string())
            }
        }
        "baca" | "read" => {
            if rest.is_empty() || rest.split_whitespace().count() != 1 {
                return Err("baca butuh tepat satu path tanpa spasi".to_string());
            }
            let path = validate_relative_path(rest)?;
            Ok(Action::Read { path })
        }
        "buat" | "create" | "tulis" | "write" => {
            // Bentuk: buat file <path> <isi...>  (kata "file" boleh ada)
            let (maybe_file, after) = split_first_word(rest);
            let body = if matches!(maybe_file.to_ascii_lowercase().as_str(), "file" | "berkas") {
                after
            } else {
                rest
            };
            let (path_raw, content) = split_first_word(body);
            if path_raw.is_empty() {
                return Err("buat file butuh path dan isi".to_string());
            }
            if content.is_empty() {
                return Err("buat file butuh isi sesudah path".to_string());
            }
            if content.len() > MAX_WRITE_BYTES {
                return Err(format!("isi terlalu besar (batas {MAX_WRITE_BYTES} byte)"));
            }
            let path = validate_relative_path(path_raw)?;
            Ok(Action::CreateFile {
                path,
                content: content.to_string(),
            })
        }
        "buka" | "open" => {
            if rest.is_empty() || rest.split_whitespace().count() != 1 {
                return Err("buka butuh tepat satu nama aplikasi atau URL https".to_string());
            }
            if rest.contains("://") || rest.starts_with("https:") {
                validate_https_url(rest)?;
                return Ok(Action::OpenUrl {
                    url: rest.to_string(),
                });
            }
            let name = rest.to_ascii_lowercase();
            if !name
                .chars()
                .all(|c| c.is_ascii_alphanumeric() || c == '-' || c == '_')
            {
                return Err("nama aplikasi tidak valid".to_string());
            }
            if allow_apps.contains(&name) {
                Ok(Action::OpenApp { name })
            } else {
                Err(format!(
                    "aplikasi '{name}' tidak ada di daftar izin (allowlist)"
                ))
            }
        }
        "ketik" | "type" => {
            if rest.is_empty() {
                return Err("ketik butuh teks".to_string());
            }
            if rest.len() > MAX_NOTIFY_BYTES {
                return Err(format!(
                    "teks ketik terlalu panjang (batas {MAX_NOTIFY_BYTES} byte)"
                ));
            }
            Ok(Action::TypeText {
                text: rest.to_string(),
            })
        }
        "tekan" | "press" => {
            let combo = parse_key_combo(rest)?;
            Ok(Action::PressKey { combo })
        }
        "kursor" | "mouse" | "gerak" => {
            let (x, y) = parse_coords(rest)?;
            Ok(Action::MoveMouse { x, y })
        }
        "klik" | "click" => parse_click(rest),
        "gulir" | "scroll" => {
            let mut parts = rest.split_whitespace();
            let direction = parts.next().unwrap_or("").to_ascii_lowercase();
            let amount: i32 = match parts.next() {
                Some(raw) => raw
                    .parse()
                    .map_err(|_| "jumlah gulir harus angka 1-20".to_string())?,
                None => 3,
            };
            if parts.next().is_some() || !(1..=20).contains(&amount) {
                return Err("gulir butuh arah atas/bawah dan jumlah 1-20".to_string());
            }
            let clicks = match direction.as_str() {
                "bawah" | "down" => amount,
                "atas" | "up" => -amount,
                _ => return Err("gulir butuh arah atas/bawah".to_string()),
            };
            Ok(Action::ScrollMouse { clicks })
        }
        "fokus" | "focus" => {
            let name = parse_allow_app_name(rest, allow_apps)?;
            Ok(Action::FocusApp { name })
        }
        "tutup" | "close" => {
            let name = parse_allow_app_name(rest, allow_apps)?;
            Ok(Action::CloseApp { name })
        }
        "volume" => {
            let action = match rest.to_ascii_lowercase().as_str() {
                "naik" | "up" => VolumeAction::Up,
                "turun" | "down" => VolumeAction::Down,
                "bisu" | "mute" | "nyala" => VolumeAction::MuteToggle,
                _ => return Err("volume butuh naik/turun/bisu".to_string()),
            };
            Ok(Action::Volume { action })
        }
        "pengaturan" | "settings" => {
            let page_name = rest.to_ascii_lowercase();
            if page_name.split_whitespace().count() > 1 {
                return Err("pengaturan butuh satu nama halaman".to_string());
            }
            let page = SettingsPage::parse(&page_name)
                .ok_or("halaman pengaturan tidak dikenal (umum/wifi/bluetooth/suara/tampilan/baterai/privasi)")?;
            Ok(Action::OpenSettings { page })
        }
        _ => Err(format!("perintah '{verb}' tidak dikenal")),
    }
}

fn parse_allow_app_name(rest: &str, allow_apps: &BTreeSet<String>) -> Result<String, String> {
    if rest.is_empty() || rest.split_whitespace().count() != 1 {
        return Err("butuh tepat satu nama aplikasi daftar izin".to_string());
    }
    let name = rest.to_ascii_lowercase();
    if allow_apps.contains(&name) {
        Ok(name)
    } else {
        Err(format!(
            "aplikasi '{name}' tidak ada di daftar izin (allowlist)"
        ))
    }
}

fn parse_coords(rest: &str) -> Result<(u32, u32), String> {
    let mut parts = rest.split_whitespace();
    let x_raw = parts.next().ok_or("butuh koordinat x y")?;
    let y_raw = parts.next().ok_or("butuh koordinat x y")?;
    if parts.next().is_some() {
        return Err("koordinat hanya x y".to_string());
    }
    let parse_one = |raw: &str| -> Result<u32, String> {
        let value: u32 = raw
            .parse()
            .map_err(|_| "koordinat harus angka 0-16384".to_string())?;
        if value > 16384 {
            return Err("koordinat harus angka 0-16384".to_string());
        }
        Ok(value)
    };
    Ok((parse_one(x_raw)?, parse_one(y_raw)?))
}

fn parse_click(rest: &str) -> Result<Action, String> {
    // Bentuk: klik [kiri|kanan|tengah] [x y] | klik ganda [x y]
    let mut count = 1u32;
    let mut button = MouseButton::Left;
    let mut coords: Vec<&str> = Vec::new();
    for token in rest.split_whitespace() {
        match token.to_ascii_lowercase().as_str() {
            "kiri" | "left" => button = MouseButton::Left,
            "kanan" | "right" => button = MouseButton::Right,
            "tengah" | "middle" => button = MouseButton::Middle,
            "ganda" | "double" => count = 2,
            _ => coords.push(token),
        }
    }
    // Klik tengah menempel clipboard; di terminal itu menjalankan perintah.
    if button == MouseButton::Middle {
        return Err("klik tengah (tempel) selalu ditolak".to_string());
    }
    let at = if coords.is_empty() {
        None
    } else if coords.len() == 2 {
        Some(parse_coords(&coords.join(" "))?)
    } else {
        return Err("klik butuh [kiri/kanan/tengah] [ganda] [x y]".to_string());
    };
    Ok(Action::ClickMouse { button, count, at })
}

/// Combo tombol kanonik: modifier opsional + satu tombol dari daftar
/// tetap. Tidak ada tombol bebas di luar daftar ini.
fn parse_key_combo(rest: &str) -> Result<String, String> {
    let raw = rest.trim().to_ascii_lowercase().replace(' ', "");
    if raw.is_empty() || raw.split_whitespace().count() > 1 {
        return Err("tekan butuh satu combo, contoh: tekan ctrl+c".to_string());
    }
    let parts: Vec<&str> = raw.split('+').collect();
    if parts.len() > 4 || parts.iter().any(|part| part.is_empty()) {
        return Err("combo tombol tidak valid".to_string());
    }
    let (modifiers, key) = parts.split_at(parts.len() - 1);
    let key = key[0];
    const MODIFIERS: &[&str] = &["ctrl", "alt", "shift", "win", "super", "cmd"];
    let mut seen: Vec<&str> = Vec::new();
    for modifier in modifiers {
        if !MODIFIERS.contains(modifier) || seen.contains(modifier) {
            return Err(format!("modifier '{modifier}' tidak valid"));
        }
        seen.push(modifier);
    }
    const KEYS: &[&str] = &[
        "enter",
        "tab",
        "esc",
        "space",
        "backspace",
        "delete",
        "home",
        "end",
        "pageup",
        "pagedown",
        "up",
        "down",
        "left",
        "right",
        "f1",
        "f2",
        "f3",
        "f4",
        "f5",
        "f6",
        "f7",
        "f8",
        "f9",
        "f10",
        "f11",
        "f12",
    ];
    let single = key.len() == 1
        && key
            .chars()
            .all(|c| c.is_ascii_lowercase() || c.is_ascii_digit());
    if !KEYS.contains(&key) && !single {
        return Err(format!("tombol '{key}' tidak ada di daftar tombol"));
    }
    // Combo sistem yang selalu ditolak walau ada persetujuan.
    let combo = parts.join("+");
    // Dinilai per himpunan modifier, bukan urutan teks. Semua combo
    // win/super/cmd (run dialog, kunci layar) dan ctrl+alt (terminal,
    // konsol virtual) ditolak.
    let has = |m: &str| seen.contains(&m);
    if has("win")
        || has("super")
        || has("cmd")
        || (has("ctrl") && has("alt"))
        || (has("alt") && matches!(key, "f2" | "f4"))
        || (has("shift") && key == "delete")
    {
        return Err(format!("combo '{combo}' selalu ditolak"));
    }
    Ok(combo)
}

/// Klasifikasi saja (untuk `semar check`): tidak menjalankan apa pun.
pub fn classify_command(
    input: &str,
    allow_apps: &BTreeSet<String>,
) -> (Classification, Option<Action>) {
    match parse_command(input, allow_apps) {
        Ok(action) => {
            let class = classify_action(&action);
            (class, Some(action))
        }
        Err(reason) => (Classification::Blocked(reason), None),
    }
}
