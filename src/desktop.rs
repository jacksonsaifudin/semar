//! Kontrol desktop: keyboard, mouse, aplikasi, dan pengaturan.
//!
//! Semua aksi desktop melewati klasifikasi risiko yang sama dengan
//! aksi lain: yang mengubah keadaan (mengetik, menekan tombol, klik,
//! menutup aplikasi) wajib persetujuan; yang sepele (menggerakkan
//! kursor, fokus aplikasi, gulir, volume, membuka pengaturan)
//! langsung jalan. Backend sistem tidak pernah memakai shell:
//! Windows memakai SendInput, Linux memakai xdotool/pactl sebagai
//! proses langsung dengan argumen tetap, macOS memakai osascript
//! dengan skrip tetap (teks pengguna tidak pernah masuk skrip).

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MouseButton {
    Left,
    Right,
    Middle,
}

impl MouseButton {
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
    MuteToggle,
}

impl VolumeAction {
    pub fn label(&self) -> &'static str {
        match self {
            VolumeAction::Up => "naik",
            VolumeAction::Down => "turun",
            VolumeAction::MuteToggle => "bisu/nyala",
        }
    }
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

/// Backend kontrol desktop. Pengujian memakai pencatat; produksi
/// memakai `SystemDesktop`.
pub trait Desktop: Send + Sync {
    /// Berhenti darurat: putus aksi yang sedang berjalan.
    fn abort(&self) {}
    /// Sesudah reset: izinkan aksi lagi.
    fn resume(&self) {}
    /// Dipanggil sebelum ketik/tekan: tolak bila fokus tidak aman.
    /// Bawaan meloloskan; hanya backend Linux yang memeriksa.
    fn keyboard_guard(&self) -> Result<(), String> {
        Ok(())
    }
    fn type_text(&self, text: &str) -> Result<(), String>;
    /// Combo kanonik seperti `enter`, `ctrl+c`, `alt+tab`, `f5`.
    fn press_key(&self, combo: &str) -> Result<(), String>;
    fn move_mouse(&self, x: u32, y: u32) -> Result<(), String>;
    fn click_mouse(
        &self,
        button: MouseButton,
        count: u32,
        at: Option<(u32, u32)>,
    ) -> Result<(), String>;
    /// Positif = gulir ke bawah, negatif = ke atas (satuan klik roda).
    fn scroll(&self, clicks: i32) -> Result<(), String>;
    fn focus_app(&self, name: &str) -> Result<(), String>;
    fn close_app(&self, name: &str) -> Result<(), String>;
    fn volume(&self, action: VolumeAction) -> Result<(), String>;
    fn open_settings(&self, page: SettingsPage) -> Result<(), String>;
}

pub struct SystemDesktop;

/// Batas tunggu program bantu: proses macet tidak boleh menahan gerbang
/// serial (dan dengan itu berhenti darurat).
const HELPER_TIMEOUT: std::time::Duration = std::time::Duration::from_secs(15);

// Program sistem hanya dari path absolut yang dikenal, tidak pernah
// dicari lewat PATH yang bisa dibajak proses lain.
fn resolve_program(program: &str) -> Result<std::path::PathBuf, String> {
    if program.contains('/') || program.contains('\\') {
        return Ok(std::path::PathBuf::from(program));
    }
    ["/usr/bin", "/bin", "/usr/local/bin"]
        .iter()
        .map(|dir| std::path::Path::new(dir).join(program))
        .find(|candidate| candidate.exists())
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

/// Aplikasi GUI berumur panjang: jalankan tanpa menunggu ditutup.
#[cfg(target_os = "linux")]
fn spawn_detached(program: &str, args: &[&str]) -> Result<(), String> {
    use std::process::{Command, Stdio};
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

#[cfg(target_os = "linux")]
fn capture(program: &str, args: &[&str]) -> Option<String> {
    let out = std::process::Command::new("/usr/bin/timeout")
        .arg("5")
        .arg(resolve_program(program).ok()?)
        .args(args)
        .output()
        .ok()?;
    out.status
        .success()
        .then(|| String::from_utf8_lossy(&out.stdout).trim().to_string())
}

/// WM_CLASS emulator terminal (daftar tolak, bukan jaminan lengkap).
#[cfg(target_os = "linux")]
const TERMINAL_CLASSES: &[&str] = &[
    "xterm",
    "uxterm",
    "rxvt",
    "urxvt",
    "gnome-terminal",
    "gnome-terminal-server",
    "org.gnome.terminal",
    "kgx",
    "org.gnome.console",
    "ptyxis",
    "org.gnome.ptyxis",
    "konsole",
    "org.kde.konsole",
    "xfce4-terminal",
    "mate-terminal",
    "lxterminal",
    "qterminal",
    "terminator",
    "tilix",
    "alacritty",
    "kitty",
    "wezterm",
    "org.wezfurlong.wezterm",
    "foot",
    "st",
    "st-256color",
    "ghostty",
    "com.mitchellh.ghostty",
    "sakura",
    "blackbox",
    "com.raggesilver.blackbox",
    "hyper",
    "tabby",
    "dev.warp.warp",
    "guake",
    "yakuake",
    "tilda",
    "terminology",
    "contour",
    "rio",
    "warp",
    "cool-retro-term",
    "xterm-256color",
    "footclient",
    "wezterm-gui",
];

#[cfg(target_os = "linux")]
impl Desktop for SystemDesktop {
    fn abort(&self) {
        ABORT.store(true, std::sync::atomic::Ordering::SeqCst);
    }
    fn resume(&self) {
        ABORT.store(false, std::sync::atomic::Ordering::SeqCst);
    }
    fn keyboard_guard(&self) -> Result<(), String> {
        let title = capture("xdotool", &["getwindowfocus", "getwindowname"])
            .unwrap_or_default()
            .to_lowercase();
        if title == "semar" || title.starts_with("semar - ") || title.starts_with("semar — ") {
            return Err("fokus masih di HUD SEMAR; pindah dulu ke jendela tujuan".to_string());
        }
        let class = capture("xdotool", &["getwindowfocus"])
            .and_then(|id| capture("xprop", &["-id", &id, "WM_CLASS"]))
            .filter(|c| c.contains('"'))
            .ok_or("jendela fokus tidak bisa dikenali (butuh xdotool+xprop); keyboard ditolak")?;
        let terminal = class
            .to_ascii_lowercase()
            .split('"')
            .any(|part| part.contains("term") || TERMINAL_CLASSES.contains(&part));
        if terminal {
            return Err("fokus ada di terminal; mengetik di shell selalu ditolak".to_string());
        }
        Ok(())
    }
    fn type_text(&self, text: &str) -> Result<(), String> {
        run_fixed("xdotool", &["type", "--clearmodifiers", "--", text])
    }
    fn press_key(&self, combo: &str) -> Result<(), String> {
        run_fixed("xdotool", &["key", "--clearmodifiers", &xdotool_key(combo)])
    }
    fn move_mouse(&self, x: u32, y: u32) -> Result<(), String> {
        run_fixed(
            "xdotool",
            // Tanpa --sync: xdotool menunggu selamanya bila posisi tak berubah.
            &["mousemove", &x.to_string(), &y.to_string()],
        )
    }
    fn click_mouse(
        &self,
        button: MouseButton,
        count: u32,
        at: Option<(u32, u32)>,
    ) -> Result<(), String> {
        if let Some((x, y)) = at {
            self.move_mouse(x, y)?;
        }
        let code = match button {
            MouseButton::Left => "1",
            MouseButton::Middle => "2",
            MouseButton::Right => "3",
        };
        run_fixed("xdotool", &["click", "--repeat", &count.to_string(), code])
    }
    fn scroll(&self, clicks: i32) -> Result<(), String> {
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
        run_fixed(
            "xdotool",
            &[
                "search",
                "--class",
                "--classname",
                &format!("^{name}$"),
                "windowactivate",
                "--sync",
            ],
        )
    }
    fn close_app(&self, name: &str) -> Result<(), String> {
        run_fixed(
            "xdotool",
            &[
                "search",
                "--class",
                "--classname",
                &format!("^{name}$"),
                "windowclose",
            ],
        )
    }
    fn volume(&self, action: VolumeAction) -> Result<(), String> {
        match action {
            VolumeAction::Up => run_fixed("pactl", &["set-sink-volume", "@DEFAULT_SINK@", "+5%"]),
            VolumeAction::Down => run_fixed("pactl", &["set-sink-volume", "@DEFAULT_SINK@", "-5%"]),
            VolumeAction::MuteToggle => {
                run_fixed("pactl", &["set-sink-mute", "@DEFAULT_SINK@", "toggle"])
            }
        }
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
impl Desktop for SystemDesktop {
    fn type_text(&self, text: &str) -> Result<(), String> {
        // Teks lewat argv, bukan disisipkan ke skrip.
        run_fixed(
            "osascript",
            &[
                "-e",
                "on run argv",
                "-e",
                "tell application \"System Events\" to keystroke (item 1 of argv)",
                "-e",
                "end run",
                text,
            ],
        )
    }
    fn press_key(&self, combo: &str) -> Result<(), String> {
        let code = mac_key_code(combo)
            .ok_or_else(|| format!("tombol '{combo}' belum didukung di macOS"))?;
        run_fixed(
            "osascript",
            &[
                "-e",
                &format!("tell application \"System Events\" to key code {code}"),
            ],
        )
    }
    fn move_mouse(&self, _x: u32, _y: u32) -> Result<(), String> {
        Err("kontrol mouse macOS belum tersedia di SEMAR".to_string())
    }
    fn click_mouse(
        &self,
        _button: MouseButton,
        _count: u32,
        _at: Option<(u32, u32)>,
    ) -> Result<(), String> {
        Err("kontrol mouse macOS belum tersedia di SEMAR".to_string())
    }
    fn scroll(&self, _clicks: i32) -> Result<(), String> {
        Err("gulir macOS belum tersedia di SEMAR".to_string())
    }
    fn focus_app(&self, name: &str) -> Result<(), String> {
        run_fixed(
            "osascript",
            &[
                "-e",
                "on run argv",
                "-e",
                "tell application (item 1 of argv) to activate",
                "-e",
                "end run",
                name,
            ],
        )
    }
    fn close_app(&self, name: &str) -> Result<(), String> {
        run_fixed(
            "osascript",
            &[
                "-e",
                "on run argv",
                "-e",
                "tell application (item 1 of argv) to quit",
                "-e",
                "end run",
                name,
            ],
        )
    }
    fn volume(&self, action: VolumeAction) -> Result<(), String> {
        let script = match action {
            VolumeAction::Up => {
                "set volume output volume (output volume of (get volume settings) + 6)"
            }
            VolumeAction::Down => {
                "set volume output volume (output volume of (get volume settings) - 6)"
            }
            VolumeAction::MuteToggle => {
                "set volume output muted (not (output muted of (get volume settings)))"
            }
        };
        run_fixed("osascript", &["-e", script])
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
    fn move_mouse(&self, _x: u32, _y: u32) -> Result<(), String> {
        Err("kontrol desktop belum tersedia di platform ini".to_string())
    }
    fn click_mouse(
        &self,
        _button: MouseButton,
        _count: u32,
        _at: Option<(u32, u32)>,
    ) -> Result<(), String> {
        Err("kontrol desktop belum tersedia di platform ini".to_string())
    }
    fn scroll(&self, _clicks: i32) -> Result<(), String> {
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

#[cfg(windows)]
mod windows_impl {
    use super::{MouseButton, SettingsPage, VolumeAction};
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

    #[link(name = "user32")]
    extern "system" {
        fn SendInput(count: u32, inputs: *const Input, size: i32) -> u32;
        fn SetCursorPos(x: i32, y: i32) -> i32;
        fn FindWindowW(class: *const u16, title: *const u16) -> *mut c_void;
        fn SetForegroundWindow(window: *mut c_void) -> i32;
        fn PostMessageW(window: *mut c_void, msg: u32, w: usize, l: isize) -> i32;
    }

    fn send(inputs: &[Input]) -> Result<(), String> {
        #[allow(unsafe_code)]
        let sent = unsafe {
            SendInput(
                inputs.len() as u32,
                inputs.as_ptr(),
                std::mem::size_of::<Input>() as i32,
            )
        };
        if sent as usize == inputs.len() {
            Ok(())
        } else {
            Err("SendInput gagal mengirim semua kejadian".to_string())
        }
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
                    extra: 0,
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
                    extra: 0,
                }),
            },
        }
    }

    pub fn type_text(text: &str) -> Result<(), String> {
        let mut inputs = Vec::new();
        for unit in text.encode_utf16() {
            inputs.push(key_event(0, unit, KEYEVENTF_UNICODE));
            inputs.push(key_event(0, unit, KEYEVENTF_UNICODE | KEYEVENTF_KEYUP));
        }
        send(&inputs)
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
        send(&inputs)
    }

    pub fn move_mouse(x: u32, y: u32) -> Result<(), String> {
        #[allow(unsafe_code)]
        let ok = unsafe { SetCursorPos(x as i32, y as i32) };
        if ok != 0 {
            Ok(())
        } else {
            Err("SetCursorPos gagal".to_string())
        }
    }

    pub fn click_mouse(
        button: MouseButton,
        count: u32,
        at: Option<(u32, u32)>,
    ) -> Result<(), String> {
        if let Some((x, y)) = at {
            move_mouse(x, y)?;
        }
        let (down, up) = match button {
            MouseButton::Left => (MOUSEEVENTF_LEFTDOWN, MOUSEEVENTF_LEFTUP),
            MouseButton::Right => (MOUSEEVENTF_RIGHTDOWN, MOUSEEVENTF_RIGHTUP),
            MouseButton::Middle => (MOUSEEVENTF_MIDDLEDOWN, MOUSEEVENTF_MIDDLEUP),
        };
        let mut inputs = Vec::new();
        for _ in 0..count {
            inputs.push(mouse_event(down, 0));
            inputs.push(mouse_event(up, 0));
        }
        send(&inputs)
    }

    pub fn scroll(clicks: i32) -> Result<(), String> {
        // Roda Windows: positif ke atas, 120 per klik.
        let data = (-clicks * 120) as u32;
        send(&[mouse_event(MOUSEEVENTF_WHEEL, data)])
    }

    fn find_window(title: &str) -> Result<*mut c_void, String> {
        let wide: Vec<u16> = title.encode_utf16().chain(std::iter::once(0)).collect();
        #[allow(unsafe_code)]
        let window = unsafe { FindWindowW(std::ptr::null(), wide.as_ptr()) };
        if window.is_null() {
            Err(format!("jendela berjudul persis '{title}' tidak ditemukan"))
        } else {
            Ok(window)
        }
    }

    pub fn focus_app(name: &str) -> Result<(), String> {
        let window = find_window(name)?;
        #[allow(unsafe_code)]
        let ok = unsafe { SetForegroundWindow(window) };
        if ok != 0 {
            Ok(())
        } else {
            Err("SetForegroundWindow gagal".to_string())
        }
    }

    pub fn close_app(name: &str) -> Result<(), String> {
        let window = find_window(name)?;
        #[allow(unsafe_code)]
        let ok = unsafe { PostMessageW(window, WM_CLOSE, 0, 0) };
        if ok != 0 {
            Ok(())
        } else {
            Err("PostMessage WM_CLOSE gagal".to_string())
        }
    }

    pub fn volume(action: VolumeAction) -> Result<(), String> {
        let vk = match action {
            VolumeAction::Up => 0xAF,
            VolumeAction::Down => 0xAE,
            VolumeAction::MuteToggle => 0xAD,
        };
        send(&[key_event(vk, 0, 0), key_event(vk, 0, KEYEVENTF_KEYUP)])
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
        super::run_fixed("C:\\Windows\\explorer.exe", &[uri])
    }
}

#[cfg(windows)]
impl Desktop for SystemDesktop {
    fn type_text(&self, text: &str) -> Result<(), String> {
        windows_impl::type_text(text)
    }
    fn press_key(&self, combo: &str) -> Result<(), String> {
        windows_impl::press_key(combo)
    }
    fn move_mouse(&self, x: u32, y: u32) -> Result<(), String> {
        windows_impl::move_mouse(x, y)
    }
    fn click_mouse(
        &self,
        button: MouseButton,
        count: u32,
        at: Option<(u32, u32)>,
    ) -> Result<(), String> {
        windows_impl::click_mouse(button, count, at)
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
}
