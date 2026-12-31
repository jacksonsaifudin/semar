//! Mesin SEMAR: semua aksi yang persis langsung dijalankan,
//! apa pun kelas risikonya dan dari jalur mana pun (suara, ketik,
//! CLI, rencana bridge/AI). Keputusan pemilik: tidak ada izin,
//! persetujuan, atau klik setuju di jalur mana pun. Klasifikasi
//! sepele/berisiko hanya label audit. SEMAR tidak pernah menolak
//! permintaan pemilik: yang belum persis/ambigu dicoba lokal
//! (fuzzy katalog/alias/elemen) lalu diteruskan ke guru kepintaran
//! bridge untuk ditafsirkan dan dijalankan; hanya kegagalan
//! teknis jujur sesudah usaha nyata yang berhenti. Berhenti
//! darurat
//! tetap menghentikan aksi baru sampai reset, dan semua aksi
//! tercatat di audit log.

use std::collections::{BTreeMap, BTreeSet};
use std::fs::OpenOptions;
use std::io::Write;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::{Arc, Condvar, Mutex};
use std::time::{SystemTime, UNIX_EPOCH};

use crate::catalog::{
    format_clock_date, format_date_short, format_size, fuzzy_catalog_verbs, list_dir_meta,
    miss_reason_code, near_miss_word, next_clock_unix, render_catalog, search_files_meta,
    search_files_root, split_compound, validate_allow_dir, AllowDir, DailyAction, ReminderKind,
    ScreenshotScope, WindowBound, BRIGHTNESS_FLOOR,
};
use crate::command::{
    aksi_jawaban_aman, classify_action, classify_command_with_context, is_destructive_or_external,
    normalize_ref_name, parse_command, parse_follow_up, pertanyaan_aman, reads_untrusted_content,
    target_label, url_host, validate_url, Action, Classification, FollowUpPhrase, RefSel,
};
use crate::context::{
    compare_snapshot, AppRef, Candidate, CandidateIntent, CandidateKind, ContextState, FileRef,
    NumericRef, SnapshotCompare,
};
use crate::desktop::{
    window_match_score, Desktop, MediaAction, SystemDesktop, VolumeAction, WindowCandidate,
};
use crate::desktop_state::{
    desktop_snapshot_digest, re_resolve_element, resolve_element, validate_png, ElementIntent,
    ElementRole, MAX_SCREENSHOT_BYTES,
};
use crate::elements::{goal_mentions_elements, ElementTreeCache, NumberedSnapshot};
use crate::grounding::{
    resolve as resolve_grounding, verify_bound_fingerprint, ElementDescription, GroundingIntent,
    GroundingOutcome, ScoredCandidate,
};
use crate::memory::{MemoryAction, MemoryKind, MemoryLayer, MemoryStore};
use crate::observe::{Observation, Origin, StateDiff, Taint};
use crate::receipt::{Receipt, ReceiptStack, Reversibility};
use crate::routing::{
    classify as route_classify, CallKind, LocalMatch, ModelTier, PrivacyState, RouteDecision,
    TokenLedger, UsageSnapshot,
};
use crate::sandbox::Sandbox;
use crate::tray::{tray_summary, TrayState};
use crate::verify::{
    check_freshness, verify_activate, verify_close_transition, verify_focus, verify_screenshot,
    verify_step_invariant, verify_typed_transition, verify_volume, with_freshness, Invariant,
    ObservedState, Verification,
};
use crate::voice::{is_voice_confirm_word, prepare_voice_command, spoken_summary, CommandSource};
use crate::voiceprint::{VoiceGuard, VoiceProfile};
use crate::wave::WaveState;

/// Aplikasi yang boleh dibuka: nama -> path absolut + argumen tetap.
/// Pengguna tidak pernah bisa menambah argumen sendiri.
#[derive(Debug, Clone)]
pub struct AllowApp {
    pub path: PathBuf,
    pub args: Vec<String>,
}

/// Program serbaguna (interpreter, terminal, pembuka generik):
/// boleh dikonfigurasi operator sebagai aplikasi terdaftar, tetapi
/// membukanya BERISIKO (label audit), langsung jalan, bukan sepele.
const INTERPRETERS: &[&str] = &[
    "python",
    "pythonw",
    "py",
    "powershell",
    "pwsh",
    "cmd",
    "command",
    "sh",
    "bash",
    "zsh",
    "fish",
    "dash",
    "ksh",
    "csh",
    "tcsh",
    "node",
    "perl",
    "ruby",
    "php",
    "deno",
    "bun",
    "lua",
    "tclsh",
    "wish",
    "java",
    "javaw",
    "kotlin",
    "scala",
    "groovy",
    "wscript",
    "cscript",
    "mshta",
    "rundll32",
    "regsvr32",
    "conhost",
    "osascript",
    "env",
    "xargs",
    "awk",
    "gawk",
    "mawk",
    "sed",
    "find",
    "curl",
    "wget",
    "ssh",
    "scp",
    "sftp",
    "ftp",
    "telnet",
    "nc",
    "netcat",
    "socat",
    "tar",
    "unzip",
    "zip",
    "git",
    "make",
    "cmake",
    "cargo",
    "rustc",
    "go",
    "open",
    "xdg-open",
    "xdg-terminal-exec",
    "gio",
    "gtk-launch",
    "krunner",
    "rofi",
    "dmenu",
    "wofi",
    "explorer",
    "start",
    "busybox",
    "nodejs",
    "sudo",
    "su",
    "doas",
    "pkexec",
    "systemd-run",
    "setsid",
    "nohup",
    // Multiplexer, editor, pager, debugger, dan peluncur paket:
    // semuanya punya jalan ke shell/perintah bebas.
    "tmux",
    "screen",
    "byobu",
    "zellij",
    "vim",
    "nvim",
    "vi",
    "emacs",
    "nano",
    "less",
    "more",
    "most",
    "gdb",
    "lldb",
    "docker",
    "podman",
    "kubectl",
    "msiexec",
    "npx",
    "bunx",
    "pip",
    "pipx",
    "uvx",
    "yarn",
    "pnpm",
    "npm",
    "at",
    "crontab",
    "systemctl",
    "service",
    "regedit",
    "reg",
    "schtasks",
    "wmic",
    "mmc",
    "control",
    "mstsc",
    // Emulator terminal = shell bebas.
    "xterm",
    "uxterm",
    "rxvt",
    "urxvt",
    "x-terminal-emulator",
    "gnome-terminal",
    "kgx",
    "ptyxis",
    "konsole",
    "xfce4-terminal",
    "mate-terminal",
    "lxterminal",
    "qterminal",
    "terminator",
    "tilix",
    "alacritty",
    "kitty",
    "wezterm",
    "foot",
    "st",
    "ghostty",
    "wt",
    "windowsterminal",
    "terminal",
    "iterm",
    "wezterm-gui",
    "footclient",
    "gnome-terminal-server",
    "org.gnome.terminal",
    "org.gnome.console",
    "org.kde.konsole",
    "org.wezfurlong.wezterm",
    "com.mitchellh.ghostty",
    "terminology",
    "guake",
    "yakuake",
    "tilda",
    "blackbox",
    "contour",
    "rio",
    "warp",
    "sakura",
    "hyper",
    "tabby",
    "cool-retro-term",
    "st-256color",
    "xterm-256color",
    "mintty",
    "putty",
    "plink",
    "conemu",
    "conemu64",
    "cmder",
    "gjs",
    "guile",
    "julia",
    "r",
    "rscript",
    "swift",
    "dotnet",
    "pypy",
    "ipython",
    "expect",
    "nu",
    "elvish",
    "xonsh",
    "ash",
    "mksh",
    "yash",
    "autohotkey",
    "autoit",
    "msbuild",
    // Launcher/LOLBin/shell-equivalent: argumen tetap
    // operator adalah perintah bebasnya, jadi tidak pernah GUI sah.
    "wsl",
    "wslg",
    "powershell_ise",
    "runas",
    "forfiles",
    "pcalua",
    "msdt",
    "hh",
    "regasm",
    "regsvcs",
    "odbcconf",
    "certutil",
    "bitsadmin",
    "nsenter",
    "unshare",
    "chroot",
    "nix-shell",
    "script",
    "rlwrap",
    "parallel",
    "strace",
    "ltrace",
    "watch",
    "timeout",
    "urxvtc",
    "urxvtd",
    "wezterm-mux-server",
    "rxvt-unicode",
    "wine",
    "wine64",
    "mono",
    "bwrap",
    "systemd-nspawn",
    "valgrind",
    "rsync",
    "installutil",
    "cmstp",
    "dism",
];

/// Ekstensi skrip: berkas seperti ini tidak pernah aplikasi terdaftar,
/// apa pun nama depannya.
const SCRIPT_EXTENSIONS: &[&str] = &[
    "bat",
    "cmd",
    "ps1",
    "vbs",
    "vbe",
    "js",
    "jse",
    "wsf",
    "wsh",
    "sh",
    "bash",
    "zsh",
    "fish",
    "py",
    "pl",
    "rb",
    "php",
    "lua",
    "jar",
    "msi",
    "scr",
    "com",
    "hta",
    "pyw",
    "pyz",
    "pyzw",
    "rbw",
    "psm1",
    "psd1",
    "lnk",
    "url",
    "cpl",
    "msc",
    "pif",
    "gadget",
    "appref-ms",
    "application",
    "command",
    "desktop",
    "cjs",
    "mjs",
    "kts",
    "scpt",
];

/// Tunggu anak proses di thread lain supaya tidak menjadi zombie.
fn reap(mut child: std::process::Child) {
    std::thread::spawn(move || {
        let _ = child.wait();
    });
}

fn interpreter_basename(base: &str) -> bool {
    let lower = base.to_ascii_lowercase();
    if let Some((_, ext)) = lower.rsplit_once('.') {
        if SCRIPT_EXTENSIONS.contains(&ext) {
            return true;
        }
    }
    // Potong suffix executable berulang sampai stabil, urutan apa pun:
    // cmd.exe.bin dan cmd.bin.exe sama-sama tertangkap.
    let mut stem = lower.as_str();
    loop {
        let before = stem;
        for suffix in [".exe", ".app", ".bin"] {
            if let Some(stripped) = stem.strip_suffix(suffix) {
                stem = stripped;
            }
        }
        if stem == before {
            break;
        }
    }
    // Emulator terminal yang belum terdaftar: "deepin-terminal", "mlterm".
    if stem.contains("terminal") || stem.ends_with("term") {
        return true;
    }
    // Nilai stem utuh dan tiap komponen titiknya: evil.py.exe
    // tertangkap lewat komponen "py", org.gnome.Console tetap sah.
    let mut candidates: Vec<&str> = vec![stem];
    candidates.extend(stem.split('.'));
    candidates.iter().any(|candidate| {
        SCRIPT_EXTENSIONS.contains(candidate)
            || INTERPRETERS.iter().any(|interp| {
                candidate == interp
                    || candidate
                        .strip_prefix(interp)
                        .map(|rest| {
                            !rest.is_empty() && rest.chars().all(|c| c.is_ascii_digit() || c == '.')
                        })
                        .unwrap_or(false)
            })
    })
}

/// Membuka aplikasi terminal/interpreter/alat serbaguna yang
/// didaftarkan operator naik kelas BERISIKO (label audit) langsung jalan nama persis.
/// Satu definisi untuk dispatch, dry-run, dan `semar check`.
pub fn app_path_is_sensitive(path: &Path) -> bool {
    path.file_name()
        .map(|base| interpreter_basename(&base.to_string_lossy()))
        .unwrap_or(false)
}

pub fn validate_allow_app(name: &str, app: &AllowApp) -> Result<(), String> {
    if name.is_empty()
        || name.starts_with('-')
        || !name
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || c == '-' || c == '_')
    {
        return Err(format!("nama aplikasi '{name}' tidak valid"));
    }
    if !app.path.is_absolute() {
        return Err(format!(
            "path aplikasi '{name}' harus absolut: {}",
            app.path.display()
        ));
    }
    if app.args.len() > 16
        || app
            .args
            .iter()
            .any(|a| a.len() > 512 || a.chars().any(|c| c.is_control()))
    {
        return Err(format!("argumen tetap aplikasi '{name}' tidak valid"));
    }
    // Terminal/interpreter/alat serbaguna boleh dikonfigurasi
    // operator; membukanya naik kelas BERISIKO di engine.
    // Bila target ada, target wajib berkas biasa.
    if let Ok(canonical) = std::fs::canonicalize(&app.path) {
        let target_base = canonical
            .file_name()
            .map(|n| n.to_string_lossy().into_owned())
            .unwrap_or_default();
        let _ = target_base;
        if !canonical.is_file() {
            return Err(format!("aplikasi '{name}' bukan berkas biasa"));
        }
    }
    Ok(())
}

/// Cara membuka aplikasi/URL. Implementasi bawaan memakai proses langsung
/// tanpa shell; pengujian memakai pencatat.
pub trait Launcher: Send + Sync {
    fn launch_app(&self, path: &Path, args: &[String]) -> Result<(), String>;
    fn open_url(&self, url: &str) -> Result<(), String>;

    /// Buka URL di browser yang disebut eksplisit ("chrome"
    /// atau "edge"), bukan browser bawaan sistem. Bawaan trait
    /// hanya meneruskan Chrome ke `open_url` (yang pada
    /// peluncur sistem memang membuka Chrome profil terakhir);
    /// Edge tanpa dukungan peluncur gagal jujur, tidak diam-diam
    /// dibuka di browser lain.
    fn open_url_di_browser(&self, browser: &str, url: &str) -> Result<(), String> {
        match browser {
            "chrome" => self.open_url(url),
            other => Err(format!(
                "peluncur ini tidak bisa membuka URL di {other} secara eksplisit"
            )),
        }
    }
}

/// Skema URL huruf kecil sebelum `://`, bila ada.
pub fn skema_url(url: &str) -> Option<String> {
    url.split_once("://")
        .map(|(skema, _)| skema.trim().to_ascii_lowercase())
}

/// Lingkungan proses anak yang aman: `env_clear` lalu hanya
/// allowlist minimal yang dibutuhkan shell/aplikasi GUI untuk
/// jalan (PATH, home, folder sistem/temp Windows, bahasa/zona
/// waktu, display Linux). Token SEMAR dan variabel berbentuk
/// rahasia (`SEMAR_*`, `*TOKEN*`, `*KEY*`, `*SECRET*`, dan
/// sejenisnya) tidak pernah diwariskan: perintah shell
/// eksplisit Bos tetap jalan, tetapi `printenv` di dalamnya
/// tidak bisa membaca token panel/ekstensi SEMAR. Denylist
/// ditegakkan juga di atas allowlist supaya penambahan
/// allowlist kelak tidak diam-diam membuka rahasia.
pub fn terapkan_env_anak_aman(cmd: &mut Command) {
    const ALLOWLIST: &[&str] = &[
        "PATH",
        "HOME",
        "USERPROFILE",
        "SystemRoot",
        "WINDIR",
        "TEMP",
        "TMP",
        "LANG",
        "LC_ALL",
        "LC_CTYPE",
        "TZ",
        "USER",
        "LOGNAME",
        "COMSPEC",
        "PATHEXT",
        "APPDATA",
        "LOCALAPPDATA",
        "PROGRAMDATA",
        "PROGRAMFILES",
        "PROGRAMFILES(X86)",
        "COMMONPROGRAMFILES",
        "COMMONPROGRAMFILES(X86)",
        "HOMEDRIVE",
        "HOMEPATH",
        "PUBLIC",
        "ALLUSERSPROFILE",
        "NUMBER_OF_PROCESSORS",
        "PROCESSOR_ARCHITECTURE",
        "OS",
        "DISPLAY",
        "WAYLAND_DISPLAY",
        "XDG_RUNTIME_DIR",
        "XDG_CONFIG_HOME",
        "XDG_DATA_HOME",
        "XDG_CACHE_HOME",
    ];
    fn terlarang(nama_upper: &str) -> bool {
        nama_upper.starts_with("SEMAR_")
            || nama_upper.contains("TOKEN")
            || nama_upper.contains("KEY")
            || nama_upper.contains("SECRET")
            || nama_upper.contains("PASSWORD")
            || nama_upper.contains("PASSWD")
            || nama_upper.contains("CREDENTIAL")
    }
    cmd.env_clear();
    let mut ada_path = false;
    let mut ada_system_root = false;
    for (nama, nilai) in std::env::vars_os() {
        let nama_teks = nama.to_string_lossy();
        let upper = nama_teks.to_ascii_uppercase();
        if terlarang(&upper) {
            continue;
        }
        // Nama env Windows tidak peka kapital; cocokkan
        // allowlist tanpa peka kapital dan wariskan nama
        // persis seperti di induk.
        if ALLOWLIST
            .iter()
            .any(|izin| izin.eq_ignore_ascii_case(&nama_teks))
        {
            ada_path |= upper == "PATH";
            ada_system_root |= upper == "SYSTEMROOT";
            cmd.env(&nama, &nilai);
        }
    }
    if !ada_path {
        // Shell/aplikasi tetap bisa menemukan perintah sistem
        // walau induk tidak membawa PATH.
        #[cfg(windows)]
        cmd.env("PATH", r"C:\Windows\System32;C:\Windows");
        #[cfg(not(windows))]
        cmd.env("PATH", "/usr/local/bin:/usr/bin:/bin");
    }
    #[cfg(windows)]
    if !ada_system_root {
        cmd.env("SystemRoot", r"C:\Windows");
    }
    #[cfg(not(windows))]
    let _ = ada_system_root;
}

pub struct SystemLauncher;

impl Launcher for SystemLauncher {
    fn launch_app(&self, path: &Path, args: &[String]) -> Result<(), String> {
        let mut cmd = Command::new(path);
        terapkan_env_anak_aman(&mut cmd);
        cmd.args(args)
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .spawn()
            .map(reap)
            .map_err(|e| format!("tidak bisa membuka aplikasi {}: {e}", path.display()))
    }

    fn open_url(&self, url: &str) -> Result<(), String> {
        // URL http/https dibuka eksplisit di Chrome profil
        // terakhir, bukan pembuka bawaan sistem: di laptop Bos
        // pembuka bawaan adalah Microsoft Edge, jadi "buka
        // youtube" pernah mendarat di Edge. Skema lain yang sah
        // (file://) tetap pembuka bawaan di bawah.
        if matches!(skema_url(url).as_deref(), Some("http" | "https")) {
            return self.open_url_di_browser("chrome", url);
        }
        // Pembuka bawaan sistem, dipanggil langsung tanpa shell; URL sudah
        // divalidasi dan menjadi satu argumen utuh (bukan flag).
        // Path absolut saja: pembuka tidak dicari lewat PATH.
        #[cfg(target_os = "macos")]
        let opener = "/usr/bin/open";
        #[cfg(target_os = "windows")]
        let opener = "C:\\Windows\\explorer.exe";
        #[cfg(not(any(target_os = "macos", target_os = "windows")))]
        let opener = if std::path::Path::new("/usr/bin/xdg-open").exists() {
            "/usr/bin/xdg-open"
        } else {
            "/bin/xdg-open"
        };
        let mut cmd = Command::new(opener);
        terapkan_env_anak_aman(&mut cmd);
        cmd.arg(url)
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .spawn()
            .map(reap)
            .map_err(|e| format!("tidak bisa membuka URL: {e}"))
    }

    fn open_url_di_browser(&self, browser: &str, url: &str) -> Result<(), String> {
        // Hanya http/https dan halaman ekstensi Chrome persis
        // yang boleh lewat jalur browser eksplisit ini.
        let skema_ok = matches!(skema_url(url).as_deref(), Some("http" | "https"))
            || (browser == "chrome"
                && matches!(url, "chrome://extensions" | "chrome://extensions/"));
        if !skema_ok {
            return Err(format!(
                "URL {url} tidak dibuka di {browser}: skemanya bukan http/https"
            ));
        }
        // discover_common_app menyisipkan argumen profil Chrome
        // terakhir yang sudah ada; di Linux ia menemukan
        // google-chrome/chromium bila terpasang.
        let Some((path, args)) = crate::apps::temukan_browser(browser) else {
            return Err(format!(
                "{browser} tidak ditemukan terpasang di komputer ini; URL tidak dibuka di browser lain. Pasang {browser} dulu, lalu ulangi perintahnya."
            ));
        };
        if !crate::apps::jalur_browser_nyata(&path) {
            return Err(format!(
                "{browser} hanya ditemukan sebagai shortcut, bukan biner yang menerima argumen profil dan URL; URL tidak dibuka di browser lain."
            ));
        }
        let args = crate::apps::argumen_url_browser(&args, url);
        let mut cmd = Command::new(&path);
        terapkan_env_anak_aman(&mut cmd);
        cmd.args(&args)
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .spawn()
            .map(reap)
            .map_err(|e| format!("tidak bisa membuka URL di {browser}: {e}"))
    }
}

#[derive(Debug, Clone)]
pub struct Outcome {
    /// Perintah persis seperti diterima (transkrip).
    pub transcript: String,
    pub classification: String,
    pub message: String,
    /// Kegagalan eksplisit untuk pemanggil programatik (rencana AI):
    /// jangan menebak dari awalan teks pesan di luar mesin ini.
    pub failed: bool,
    /// Ringkasan aman untuk dibacakan keras-keras oleh HUD/TTS.
    pub speak: String,
    /// Miss lokal terstruktur: server meneruskan tujuan ini ke
    /// bridge dari field ini, bukan menebak teks pesan. None bila
    /// perintah ter-parse lokal atau miss tidak diteruskan.
    pub miss: Option<MissInfo>,
    /// Sumber tafsir satu kata untuk panel: "lokal" bila otak
    /// lokal SEMAR yang menyelesaikan, "guru" bila upgrade
    /// kepintaran opsional. None untuk perintah katalog persis.
    pub sumber: Option<String>,
}

/// Miss parse lokal + keputusan routingnya. Keputusan pemilik:
/// SEMAR tidak pernah menolak permintaannya, jadi `offer_bridge`
/// true untuk setiap perintah pemilik langsung (teks maupun
/// suara) yang belum persis — asing, ambigu, sensitif — selama
/// mode privasi mati dan isinya bukan data memori pribadi;
/// tujuan diteruskan ke bridge dan rencananya langsung
/// dijalankan tanpa izin/pratinjau.
#[derive(Debug, Clone)]
pub struct MissInfo {
    pub decision: RouteDecision,
    pub goal: String,
    pub offer_bridge: bool,
}

/// Ringkasan ucapan/caption avatar yang sensor rahasianya
/// hanya menutup rahasia sungguhan. Sensor dasar
/// `spoken_summary` sengaja ketat (campuran huruf-angka, jam
/// bertitik, tanda sama-dengan, kata bertanda tanya, dan
/// kutipan semuanya disembunyikan), sehingga jawaban aman
/// seperti "Rumus kimia air adalah H2O", "pukul 01.02
/// UTC+00:00", "1 jam = 3.600 detik", dan "Langkah 1/1"
/// tampil terpotong di caption. Di sini token aman yang
/// bentuknya persis dikenal (rumus kimia, waktu/tanggal,
/// offset UTC, angka berkelompok dengan satuan, pecahan
/// langkah, kata berstrip/kutip biasa, kata bertanda tanya)
/// dilindungi sesaat dengan penanda polos, sensor dasar tetap
/// berjalan atas sisanya, lalu token aman dikembalikan.
/// Token sesudah label rahasia (kata sandi/token/kode/...)
/// tidak pernah dilindungi, dan bentuk rahasia sungguhan
/// (URL, path, OTP, token campuran, nama berkas) tetap
/// disembunyikan sensor dasar seperti sebelumnya.
pub fn ringkasan_ucapan_aman(classification: &str, message: &str) -> String {
    fn inti_kata(word: &str) -> &str {
        word.trim_matches(|c| {
            matches!(
                c,
                '.' | ',' | ':' | ';' | '!' | '?' | '(' | ')' | '\'' | '"'
            )
        })
    }
    fn ada_stem_rahasia(lower: &str) -> bool {
        [
            "password",
            "pasword",
            "sandi",
            "secret",
            "rahasia",
            "token",
            "credential",
            "bearer",
            "auth",
            "cookie",
            "session",
            "private",
            "apikey",
            "kunci",
            "kode",
            "cvv",
            "saldo",
            "rekening",
            "nik",
            "seed",
            "mnemonic",
        ]
        .iter()
        .any(|stem| lower.contains(stem))
    }
    fn rumus_kimia(core: &str) -> bool {
        if matches!(
            core,
            "O2" | "H2" | "N2" | "Cl2" | "NaCl" | "HCl" | "KOH" | "NaOH"
        ) {
            return true;
        }
        if core.len() < 3 || core.len() > 8 {
            return false;
        }
        // Segmen unsur: huruf kapital, huruf kecil opsional,
        // angka opsional; wajib ada angka dan minimal dua huruf.
        let chars: Vec<char> = core.chars().collect();
        let mut i = 0usize;
        let mut huruf = 0usize;
        let mut ada_angka = false;
        while i < chars.len() {
            if !chars[i].is_ascii_uppercase() {
                return false;
            }
            huruf += 1;
            i += 1;
            if i < chars.len() && chars[i].is_ascii_lowercase() {
                huruf += 1;
                i += 1;
            }
            while i < chars.len() && chars[i].is_ascii_digit() {
                ada_angka = true;
                i += 1;
            }
        }
        ada_angka && huruf >= 2
    }
    fn waktu_atau_tanggal(core: &str) -> bool {
        // Jam HH.MM / HH:MM[:SS] yang nilainya masuk akal.
        for pemisah in ['.', ':'] {
            let bagian: Vec<&str> = core.split(pemisah).collect();
            if (2..=3).contains(&bagian.len())
                && bagian[0].len() <= 2
                && bagian[1].len() == 2
                && bagian
                    .iter()
                    .all(|b| !b.is_empty() && b.chars().all(|c| c.is_ascii_digit()))
            {
                let jam: u32 = bagian[0].parse().unwrap_or(99);
                let menit: u32 = bagian[1].parse().unwrap_or(99);
                let detik: u32 = if bagian.len() == 3 {
                    if bagian[2].len() != 2 {
                        return false;
                    }
                    bagian[2].parse().unwrap_or(99)
                } else {
                    0
                };
                if jam <= 23 && menit <= 59 && detik <= 59 {
                    return true;
                }
            }
        }
        // Tanggal DD/MM/YYYY.
        let bagian: Vec<&str> = core.split('/').collect();
        if bagian.len() == 3
            && bagian
                .iter()
                .all(|b| !b.is_empty() && b.chars().all(|c| c.is_ascii_digit()))
        {
            let hari: u32 = bagian[0].parse().unwrap_or(99);
            let bulan: u32 = bagian[1].parse().unwrap_or(99);
            return (1..=31).contains(&hari) && (1..=12).contains(&bulan);
        }
        false
    }
    fn angka_berkelompok(core: &str) -> bool {
        // 3.600 / 1.000.000 / 3,14 / 1.000,50
        let (utuh, desimal) = match core.split_once(',') {
            Some((a, b)) => (a, Some(b)),
            None => (core, None),
        };
        if desimal.is_some_and(|d| d.is_empty() || !d.chars().all(|c| c.is_ascii_digit())) {
            return false;
        }
        if !utuh.contains('.') {
            return desimal.is_some()
                && !utuh.is_empty()
                && utuh.chars().all(|c| c.is_ascii_digit());
        }
        let grup: Vec<&str> = utuh.split('.').collect();
        grup.len() >= 2
            && !grup[0].is_empty()
            && grup[0].len() <= 3
            && grup[0].chars().all(|c| c.is_ascii_digit())
            && grup[1..]
                .iter()
                .all(|g| g.len() == 3 && g.chars().all(|c| c.is_ascii_digit()))
    }
    let satuan = [
        "detik",
        "menit",
        "jam",
        "hari",
        "langkah",
        "persen",
        "rupiah",
        "meter",
        "kilometer",
        "km",
        "kg",
        "gram",
        "byte",
        "kata",
        "angka",
        "orang",
        "kali",
        "waktu",
    ];
    // Penanda polos yang tidak bertabrakan dengan isi pesan.
    let mut awalan = "zzaman".to_string();
    while message.contains(&awalan) {
        awalan.push('z');
    }
    let mut terlindungi: Vec<(String, String)> = Vec::new();
    let mut baris_terlindungi: Vec<String> = Vec::new();
    for line in message.lines() {
        let words: Vec<&str> = line.split_whitespace().collect();
        let mut out: Vec<String> = Vec::with_capacity(words.len());
        for (i, word) in words.iter().enumerate() {
            let prev = i.checked_sub(1).and_then(|j| words.get(j)).copied();
            let prev2 = i.checked_sub(2).and_then(|j| words.get(j)).copied();
            let next = words.get(i + 1).copied();
            let prev_inti = prev.map(|w| inti_kata(w).to_ascii_lowercase());
            let prev2_inti = prev2.map(|w| inti_kata(w).to_ascii_lowercase());
            let next_inti = next.map(|w| inti_kata(w).to_ascii_lowercase());
            // Sesudah label rahasia, token apa pun adalah nilai
            // rahasianya: tidak dilindungi. Jarak label tidak
            // terbatas dua kata ("Kata sandi saya adalah
            // rata-rata" nilainya tetap rahasia), jadi pindai
            // mundur sampai batas klausa (. ! ? ; atau pemisah
            // —/·): stem rahasia di klausa yang sama membuat
            // token ini tidak dilindungi, stem di klausa
            // sebelumnya tidak. Koma/titik-dua bukan batas:
            // "kata sandi saya, adalah ..." dan "kata sandi:
            // ..." nilainya masih di klausa yang sama.
            // Pengecualian sempit: "kunci jawaban" adalah kunci
            // jawaban soal, bukan kunci rahasia, jadi H2O
            // sesudahnya tetap tampil; stem lain di klausa yang
            // sama tetap menutupnya.
            let inti_ini = inti_kata(word).to_ascii_lowercase();
            let kunci_jawaban = (prev_inti.as_deref() == Some("jawaban")
                && prev2_inti.as_deref() == Some("kunci"))
                || (inti_ini == "jawaban" && prev_inti.as_deref() == Some("kunci"))
                || (inti_ini == "kunci" && next_inti.as_deref() == Some("jawaban"));
            let konteks_rahasia = {
                let mut rahasia = false;
                for j in (0..i).rev() {
                    let sebelum = words[j];
                    // Batas klausa: kata ini menutup klausa
                    // sebelumnya, jadi stem di dalamnya (atau
                    // lebih awal) bukan label token ini.
                    if matches!(sebelum, "·" | "—" | "–")
                        || sebelum
                            .trim_end_matches(['\'', '"', ')'])
                            .ends_with(['.', '!', '?', ';'])
                    {
                        break;
                    }
                    let inti = inti_kata(sebelum).to_ascii_lowercase();
                    // "kunci jawaban": lewati stem kunci ini,
                    // lanjut pindai stem lain di klausa sama.
                    if inti == "kunci"
                        && words
                            .get(j + 1)
                            .is_some_and(|w| inti_kata(w).eq_ignore_ascii_case("jawaban"))
                    {
                        continue;
                    }
                    if ada_stem_rahasia(&inti)
                        || matches!(
                            inti.as_str(),
                            "pin" | "otp" | "key" | "verifikasi" | "jwt" | "cvv"
                        )
                        // Label=nilai rahasia di klausa sama,
                        // bukan tanda sama-dengan persamaan.
                        || sebelum.split_once('=').is_some_and(|(label, _)| {
                            ada_stem_rahasia(&label.to_ascii_lowercase())
                        })
                    {
                        rahasia = true;
                        break;
                    }
                }
                rahasia
            };
            let core = inti_kata(word);
            let lower = core.to_ascii_lowercase();
            let aman = !konteks_rahasia
                && (!core.is_empty() || matches!(*word, "·" | "—" | "–"))
                && (matches!(*word, "·" | "—" | "–")
                    || kunci_jawaban
                    || rumus_kimia(core)
                    || waktu_atau_tanggal(core)
                    || {
                        // Offset UTC/GMT: UTC+00:00, GMT+7.
                        let atas = core.to_ascii_uppercase();
                        (atas.starts_with("UTC+")
                            || atas.starts_with("UTC-")
                            || atas.starts_with("GMT+")
                            || atas.starts_with("GMT-"))
                            && atas[4..].chars().all(|c| c.is_ascii_digit() || c == ':')
                            && atas.len() <= 10
                    }
                    || (angka_berkelompok(core)
                        && (next_inti.as_deref().is_some_and(|n| satuan.contains(&n))
                            || matches!(
                                prev_inti.as_deref(),
                                Some("hasil" | "hasilnya" | "adalah" | "sebesar" | "=")
                            )
                            || prev == Some("=")))
                    || (*word == "="
                        && [prev, next]
                            .iter()
                            .any(|w| w.is_some_and(|w| w.chars().any(|c| c.is_ascii_digit()))))
                    || {
                        // Pecahan langkah/hitung: Langkah 1/1,
                        // hasil 3/8 dari 64.
                        let bagian: Vec<&str> = core.split('/').collect();
                        bagian.len() == 2
                            && bagian.iter().all(|b| {
                                !b.is_empty()
                                    && b.len() <= 3
                                    && b.chars().all(|c| c.is_ascii_digit())
                            })
                            && (matches!(
                                prev_inti.as_deref(),
                                Some("langkah" | "hasil" | "hasilnya" | "adalah")
                            ) || next_inti.as_deref() == Some("dari"))
                    }
                    || {
                        // Kata berstrip biasa: rata-rata,
                        // langkah-langkah, hati-hati.
                        core.contains('-')
                            && core.len() <= 20
                            && !ada_stem_rahasia(&lower)
                            && core.split('-').all(|b| {
                                b.chars().count() >= 2 && b.chars().all(|c| c.is_alphabetic())
                            })
                    }
                    || {
                        // Kutipan kata biasa: 'senang',
                        // 'selamat pagi' (per kata).
                        (word.starts_with('\'')
                            || word.starts_with('"')
                            || word.ends_with('\'')
                            || word.ends_with('"'))
                            && core.chars().count() >= 2
                            && core.chars().count() <= 15
                            && core.chars().all(|c| c.is_alphabetic() || c == '-')
                            && !ada_stem_rahasia(&lower)
                    }
                    || {
                        // Kata biasa bertanda tanya di akhir
                        // kalimat tanya, bukan bentuk rahasia.
                        word.ends_with('?')
                            && core.chars().count() >= 2
                            && core.chars().count() <= 15
                            && core.chars().all(|c| c.is_alphabetic())
                            && !ada_stem_rahasia(&lower)
                    });
            if aman {
                let mut kode = String::new();
                let mut n = terlindungi.len();
                loop {
                    kode.push((b'a' + (n % 26) as u8) as char);
                    n /= 26;
                    if n == 0 {
                        break;
                    }
                }
                let penanda = format!("{awalan}{kode}q");
                terlindungi.push((penanda.clone(), word.to_string()));
                out.push(penanda);
            } else {
                out.push(word.to_string());
            }
        }
        baris_terlindungi.push(out.join(" "));
    }
    let mut hasil = spoken_summary(classification, &baris_terlindungi.join("\n"));
    for (penanda, asli) in &terlindungi {
        hasil = hasil.replace(penanda, asli);
    }
    // Penanda yang terpotong batas ucapan tidak boleh bocor
    // sebagai kata aneh di caption.
    if hasil.contains(&awalan) {
        hasil = hasil
            .split_whitespace()
            .filter(|w| !w.contains(&awalan))
            .collect::<Vec<_>>()
            .join(" ");
    }
    hasil
}

impl Outcome {
    fn new(transcript: String, classification: String, message: String) -> Self {
        let speak = ringkasan_ucapan_aman(&classification, &message);
        // Satu titik penentuan gagal di dalam mesin: GAGAL dan
        // KLARIFIKASI tidak menjalankan apa pun, dan
        // execute_trivial menandai kegagalannya "Gagal:".
        let failed = classification == "GAGAL"
            || classification == "KLARIFIKASI"
            || message.starts_with("Gagal:");
        Self {
            transcript,
            classification,
            message,
            failed,
            speak,
            miss: None,
            sumber: None,
        }
    }
}

/// Sidik target persis satu aksi: hash encoding kanoniknya.
/// Dipakai memeriksa elemen/target yang sama persis antara
/// resolusi dan eksekusi langkah rencana (bukan izin: tidak ada
/// yang menunggu klarifikasi).
pub fn target_fingerprint(action: &Action) -> String {
    crate::sha256::sha256_hex(&action.canonical_bytes(b"semar-target", 0))
}

pub fn now_unix() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0)
}

/// Escape karakter kontrol/format dari isi berkas/nama berkas sebelum
/// ditampilkan, supaya escape ANSI/bidi dari berkas tidak menipu
/// terminal atau layar. Baris baru dan tab dipertahankan.
pub fn sanitize_display(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    for c in text.chars() {
        if (c.is_control() && c != '\n' && c != '\t') || crate::command::is_invisible_format(c) {
            out.push_str(&format!("\\u{{{:04x}}}", c as u32));
        } else {
            out.push(c);
        }
    }
    out
}

/// Teks backend di dalam daftar satu-baris: tidak boleh membuat baris palsu.
pub(crate) fn sanitize_line(text: &str) -> String {
    sanitize_display(text)
        .replace('\n', "\\n")
        .replace('\t', "\\t")
}

/// Apakah URL boleh dibuka saat Mode Privasi nyala: hanya
/// tujuan yang tidak keluar laptop — http/https loopback
/// (127.0.0.0/8, `::1`, `localhost`/`*.localhost`), berkas
/// lokal `file://` tanpa host jauh, dan `about:blank`. Host
/// dinilai sesudah '@' terakhir, jadi
/// `http://127.0.0.1@jahat.example` tetap ditolak; nama mirip
/// loopback (`127.0.0.1.evil.example`) juga ditolak. Bentuk
/// tanpa skema (navigasi browser) dinilai dari host pertamanya.
pub fn url_boleh_mode_privasi(url: &str) -> bool {
    let lower = url.trim().to_ascii_lowercase();
    if lower == "about:blank" {
        return true;
    }
    let (scheme, rest) = match lower.split_once("://") {
        Some((scheme, rest)) => (scheme, rest),
        None => ("", lower.as_str()),
    };
    if scheme == "file" {
        // file:///path dan file://localhost/path lokal;
        // file://host-jauh/path bukan.
        let authority = rest.split(['/', '?', '#']).next().unwrap_or(rest);
        return authority.is_empty() || host_loopback(authority);
    }
    if !matches!(scheme, "" | "http" | "https") {
        return false;
    }
    let authority = rest.split(['/', '?', '#']).next().unwrap_or(rest);
    let host_port = authority.rsplit('@').next().unwrap_or(authority);
    host_loopback(host_port)
}

/// Host (boleh berport/berkurung IPv6) adalah loopback persis.
fn host_loopback(host_port: &str) -> bool {
    let host = if let Some(after_bracket) = host_port.strip_prefix('[') {
        match after_bracket.split_once(']') {
            Some((host, _)) => host,
            None => return false,
        }
    } else {
        host_port
            .rsplit_once(':')
            .filter(|(_, port)| !port.is_empty() && port.bytes().all(|b| b.is_ascii_digit()))
            .map_or(host_port, |(host, _)| host)
    };
    let host = host.strip_suffix('.').unwrap_or(host);
    if host == "localhost" || host.ends_with(".localhost") {
        return true;
    }
    if let Ok(ip) = host.parse::<std::net::Ipv4Addr>() {
        return ip.is_loopback();
    }
    if let Ok(ip) = host.parse::<std::net::Ipv6Addr>() {
        return ip.is_loopback() || ip.to_ipv4_mapped().is_some_and(|v4| v4.is_loopback());
    }
    false
}

/// Pesan hasil "baca teks layar"/"ocr layar": teks OCR diredaksi
/// pola sensitif sebelum kembali ke pemanggil, supaya sandi/
/// token yang terlihat di layar tidak ikut terbaca keluar.
pub fn format_hasil_ocr_layar(
    width: u32,
    height: u32,
    score_milli: u16,
    jumlah_kata: usize,
    teks: &str,
) -> String {
    if teks.trim().is_empty() {
        format!("Tidak ada teks terbaca di layar {width}x{height} (skor OCR {score_milli}).")
    } else {
        format!(
            "Teks layar (skor OCR {score_milli}, {jumlah_kata} kata):\n{}",
            crate::routing::redact_sensitive(teks)
        )
    }
}

/// Skor cocok jendela untuk fokus Chrome proses pada ketik
/// majemuk: nama proses/kelas aplikasi dinilai sebagai citra
/// proses (`window_match_score`), dengan nama kelas Chrome yang
/// dikenal backend disamakan ke proses `chrome` (kelas Windows
/// `Chrome_WidgetWin_*`, kelas X11 `google-chrome`). Judul yang
/// hanya mengandung "chrome" berskor 50 dan tidak pernah cukup.
pub fn skor_proses_chrome(app: &str, title: &str) -> Option<u8> {
    let lowered = app.trim().to_ascii_lowercase();
    let process = if lowered == "google-chrome"
        || lowered == "google-chrome-stable"
        || lowered.starts_with("chrome_widgetwin")
    {
        "chrome".to_string()
    } else {
        app.to_string()
    };
    let base = process
        .rsplit(['\\', '/'])
        .next()
        .unwrap_or(&process)
        .trim()
        .to_ascii_lowercase();
    let process_exact = base.strip_suffix(".exe").unwrap_or(&base) == "chrome";
    let score = window_match_score(
        "chrome",
        &WindowCandidate {
            title: title.to_string(),
            process_image: process,
        },
    )?;
    // Syaratnya skor PROSES: proses Chrome persis mencapai 90,
    // sedangkan judul saja (termasuk judul persis "chrome" dari
    // aplikasi lain) tidak pernah mencapai syarat itu.
    Some(if process_exact {
        score.max(90)
    } else {
        score.min(89)
    })
}

/// Judul layar pemilih profil Chrome ("Who's using Chrome?")
/// dalam bahasa yang dikenal. Jendela ini bukan tab Chrome
/// yang terbuka: SEMAR pernah berhenti di sini dan bingung.
pub fn judul_picker_profil_chrome(title: &str) -> bool {
    let judul = title.trim().to_ascii_lowercase();
    [
        "who's using chrome?",
        "who’s using chrome?",
        "siapa yang menggunakan chrome?",
        "siapa yang memakai chrome?",
    ]
    .contains(&judul.as_str())
}

/// Ikatan target klik dari elemen hasil resolusi: hanya id
/// jendela elemen itu (format backend yang sama dengan
/// identitas jendela di bawah penunjuk). Nama aplikasi elemen
/// tidak diikat karena bentuknya beda dari kelas jendela
/// teramati (nama aplikasi vs WM_CLASS/kelas Windows), jadi
/// mengikatnya bisa menolak klik yang benar. Id kosong =
/// ikatan kosong (klik koordinat biasa).
pub fn ikatan_dari_elemen(
    elemen: &crate::desktop_state::ElementSnapshot,
) -> crate::desktop::IkatanTargetKlik {
    let window_id = elemen.window_id.trim();
    crate::desktop::IkatanTargetKlik {
        window_id: (!window_id.is_empty()).then(|| window_id.to_string()),
        ..Default::default()
    }
}

/// Elemen profil lama yang boleh diklik di layar pemilih
/// profil: elemen terlihat+aktif di jendela picker yang namanya
/// cocok nama tampil profil terdeteksi. "Add"/tambah profil dan
/// mode tamu tidak pernah dipilih (tidak membuat profil baru).
/// Bila nama tampil tidak diketahui, elemen profil pertama yang
/// bukan Add/tamu dipakai hanya bila tepat satu calon.
pub fn elemen_profil_picker<'a>(
    elements: &'a [crate::desktop_state::ElementSnapshot],
    window_id: &str,
    nama_tampil: Option<&str>,
) -> Option<&'a crate::desktop_state::ElementSnapshot> {
    let calon: Vec<&crate::desktop_state::ElementSnapshot> = elements
        .iter()
        .filter(|e| {
            e.window_id == window_id
                && e.visible
                && e.enabled
                && e.bounds.is_some_and(|b| b.width > 0 && b.height > 0)
        })
        .filter(|e| {
            let nama = e.name.trim().to_ascii_lowercase();
            !nama.is_empty()
                && !matches!(
                    nama.as_str(),
                    "add" | "tambah" | "guest mode" | "mode tamu" | "show on startup"
                )
                && !nama.contains("add profile")
                && !nama.contains("tambah profil")
        })
        .collect();
    if let Some(nama) = nama_tampil.map(str::trim).filter(|n| !n.is_empty()) {
        let nama = nama.to_ascii_lowercase();
        if let Some(cocok) = calon
            .iter()
            .find(|e| e.name.trim().to_ascii_lowercase() == nama)
        {
            return Some(cocok);
        }
        if let Some(cocok) = calon
            .iter()
            .find(|e| e.name.trim().to_ascii_lowercase().contains(&nama))
        {
            return Some(cocok);
        }
        return None;
    }
    if calon.len() == 1 {
        calon.first().copied()
    } else {
        None
    }
}

/// Jendela proses Chrome yang bukan layar pemilih profil.
/// Fokus tidak disyaratkan: jendela yang terbukti ada adalah
/// bukti Chrome terbuka, walau fokusnya belum sempurna.
pub fn jendela_chrome_non_picker(
    windows: &[crate::desktop_state::WindowSnapshot],
) -> Option<&crate::desktop_state::WindowSnapshot> {
    windows.iter().find(|w| {
        skor_proses_chrome(&w.app, &w.title).is_some_and(|s| s >= 90)
            && !judul_picker_profil_chrome(&w.title)
    })
}

/// Jendela Chrome yang judulnya menunjukkan YouTube terbuka.
pub fn jendela_youtube_chrome(
    windows: &[crate::desktop_state::WindowSnapshot],
) -> Option<&crate::desktop_state::WindowSnapshot> {
    windows.iter().find(|w| {
        skor_proses_chrome(&w.app, &w.title).is_some_and(|s| s >= 90)
            && w.title.to_ascii_lowercase().contains("youtube")
    })
}

/// Jendela proses Microsoft Edge (msedge), untuk verifikasi
/// perintah yang memang menyebut Edge secara eksplisit.
pub fn jendela_edge(
    windows: &[crate::desktop_state::WindowSnapshot],
) -> Option<&crate::desktop_state::WindowSnapshot> {
    windows.iter().find(|w| {
        let app = w.app.trim().to_ascii_lowercase();
        let base = app.rsplit(['\\', '/']).next().unwrap_or(&app);
        matches!(base.strip_suffix(".exe").unwrap_or(base), "msedge" | "edge")
    })
}

/// Judul tab halaman ekstensi Chrome (Inggris/Indonesia).
pub fn judul_halaman_ekstensi(title: &str) -> bool {
    let judul = title.trim().to_ascii_lowercase();
    judul == "extensions"
        || judul == "ekstensi"
        || judul.starts_with("extensions -")
        || judul.starts_with("ekstensi -")
        || judul.contains("extensions - google chrome")
        || judul.contains("ekstensi - google chrome")
}

/// Satu sakelar ekstensi yang statusnya terbaca dari elemen
/// desktop yang ada. Status tidak pernah ditebak dari
/// `enabled` (itu bisa-dioperasikan, bukan menyala).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SakelarEkstensi {
    pub nama: String,
    pub aktif: bool,
    pub element: crate::desktop_state::ElementSnapshot,
}

/// Nama/label sakelar yang tidak pernah diklik atas nama
/// "aktifkan ekstensi": mode pengembang adalah sakelar di
/// halaman yang sama, sisanya aksi destruktif/detail.
fn sakelar_terlarang(nama_lower: &str) -> bool {
    [
        "developer mode",
        "mode pengembang",
        "incognito",
        "samaran",
        "file urls",
        "url file",
        "remove",
        "hapus",
        "repair",
        "perbaiki",
        "details",
        "detail",
        "load unpacked",
        "pack extension",
        "update",
        "perbarui",
    ]
    .iter()
    .any(|larangan| nama_lower.contains(larangan))
}

/// Baca status sakelar dari nilai elemen atau nama aksesibelnya
/// ("<nama>: on/off", "Enable <nama>", "Nonaktifkan <nama>",
/// "<nama> aktif/nonaktif"). None = tidak terbaca; sakelar
/// seperti itu tidak pernah diklik buta (klik toggle pada
/// ekstensi yang sudah menyala justru mematikannya).
pub fn status_sakelar_ekstensi(nama: &str, value: Option<&str>) -> Option<bool> {
    if let Some(value) = value.map(str::trim).filter(|v| !v.is_empty()) {
        match value.to_ascii_lowercase().as_str() {
            "true" | "on" | "1" | "aktif" | "enabled" | "menyala" => return Some(true),
            "false" | "off" | "0" | "nonaktif" | "disabled" | "mati" => return Some(false),
            _ => {}
        }
    }
    let lower = nama.trim().to_ascii_lowercase();
    for awalan in ["disable ", "nonaktifkan ", "matikan "] {
        if lower.starts_with(awalan) {
            return Some(true);
        }
    }
    for awalan in ["enable ", "aktifkan ", "nyalakan "] {
        if lower.starts_with(awalan) {
            return Some(false);
        }
    }
    for akhiran in [
        ": on",
        " (on)",
        " on",
        ": enabled",
        " enabled",
        ": aktif",
        " aktif",
        ": menyala",
        " menyala",
    ] {
        if lower.ends_with(akhiran) {
            return Some(true);
        }
    }
    for akhiran in [
        ": off",
        " (off)",
        " off",
        ": disabled",
        " disabled",
        ": nonaktif",
        " nonaktif",
        ": mati",
        " mati",
    ] {
        if lower.ends_with(akhiran) {
            return Some(false);
        }
    }
    None
}

/// Nama ekstensi dari nama aksesibel sakelarnya: kupas kata
/// aksi di awal dan penanda status di akhir.
pub fn nama_ekstensi_dari_sakelar(nama: &str) -> String {
    let mut hasil = nama.trim().to_string();
    let lower = hasil.to_ascii_lowercase();
    for awalan in [
        "disable ",
        "nonaktifkan ",
        "matikan ",
        "enable ",
        "aktifkan ",
        "nyalakan ",
    ] {
        if lower.starts_with(awalan) {
            hasil = hasil[awalan.len()..].trim().to_string();
            break;
        }
    }
    let lower = hasil.to_ascii_lowercase();
    for akhiran in [
        ": on",
        " (on)",
        " on",
        ": enabled",
        " enabled",
        ": aktif",
        " aktif",
        ": menyala",
        " menyala",
        ": off",
        " (off)",
        " off",
        ": disabled",
        " disabled",
        ": nonaktif",
        " nonaktif",
        ": mati",
        " mati",
    ] {
        if lower.ends_with(akhiran) {
            hasil = hasil[..hasil.len() - akhiran.len()]
                .trim()
                .trim_end_matches(':')
                .trim()
                .to_string();
            break;
        }
    }
    hasil
}

/// Daftar sakelar ekstensi berstatus terbaca pada satu jendela
/// halaman ekstensi. Sakelar terlarang, tak terlihat, tak bisa
/// dioperasikan, dan yang statusnya tidak terbaca tidak masuk
/// daftar — tidak ada yang diklik berdasarkan tebakan.
pub fn daftar_sakelar_ekstensi(
    elements: &[crate::desktop_state::ElementSnapshot],
    window_id: &str,
) -> Vec<SakelarEkstensi> {
    elements
        .iter()
        .filter(|e| e.window_id == window_id && e.visible && e.enabled)
        .filter(|e| {
            e.role == ElementRole::Checkbox
                || e.actions
                    .iter()
                    .any(|a| a.trim().eq_ignore_ascii_case("toggle"))
        })
        .filter(|e| !sakelar_terlarang(&e.name.to_ascii_lowercase()))
        .filter_map(|e| {
            let aktif = status_sakelar_ekstensi(&e.name, e.value.as_deref())?;
            let nama = nama_ekstensi_dari_sakelar(&e.name);
            if nama.is_empty() {
                return None;
            }
            Some(SakelarEkstensi {
                nama,
                aktif,
                element: e.clone(),
            })
        })
        .collect()
}

/// Padatkan konteks daftar elemen untuk guru ke batas byte
/// pada batas baris, dengan catatan jumlah baris yang dilepas.
/// Konteks besar (halaman ekstensi: payload 6632 > 4096)
/// tidak boleh menggagalkan perintah; daftar yang dipadatkan
/// tetap terkirim dan sisanya dinyatakan, bukan dipotong
/// diam-diam di tengah baris.
pub fn padatkan_konteks_elemen(rendered: &str, maks_byte: usize) -> String {
    if rendered.len() <= maks_byte {
        return rendered.to_string();
    }
    let total = rendered.lines().count();
    let mut hasil = String::new();
    let mut dipakai = 0usize;
    for baris in rendered.lines() {
        let tambahan = if hasil.is_empty() {
            baris.len()
        } else {
            baris.len() + 1
        };
        // Sisakan ruang untuk catatan pemadatan di akhir.
        if hasil.len() + tambahan + 96 > maks_byte {
            break;
        }
        if !hasil.is_empty() {
            hasil.push('\n');
        }
        hasil.push_str(baris);
        dipakai += 1;
    }
    if !hasil.is_empty() {
        hasil.push('\n');
    }
    hasil.push_str(&format!(
        "[konteks elemen dipadatkan: {} dari {total} baris dilepas agar payload muat]",
        total.saturating_sub(dipakai)
    ));
    hasil
}

/// Hasil verifikasi jendela Chrome sesudah peluncuran.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum HasilVerifikasiChrome {
    /// Jendela Chrome non-picker terbukti ada. `berfokus`
    /// dicatat apa adanya; fokus tidak sempurna bukan gagal.
    Terverifikasi { picker_diklik: bool, berfokus: bool },
    /// Berhenti di pemilih profil dan profil lama tak terklik.
    PickerMacet,
    /// Berhenti darurat di tengah verifikasi.
    Berhenti,
    /// Backend desktop tidak bisa membaca jendela.
    TidakTerbaca,
    /// Jendela terbaca, tetapi Chrome non-picker tidak muncul.
    TidakTerlihat,
}

/// Label aplikasi yang aman untuk audit. Nama aplikasi dari backend
/// tidak dipercaya: ia bisa mengandung spasi, baris baru, teks mirip
/// field audit lain, atau isi sensitif. Hanya bentuk aman
/// `[A-Za-z0-9._-]` sepanjang maksimal 64 byte yang dicatat apa
/// adanya; selain itu diredaksi menjadi ringkasan panjang byte saja.
pub fn audit_app_label(app: &str) -> String {
    let safe = !app.is_empty()
        && app.len() <= 64
        && app
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'.' | b'_' | b'-'));
    if safe {
        app.to_string()
    } else {
        format!("redacted-{}b", app.len())
    }
}

/// Combo untuk audit: karakter tunggal disamarkan, supaya teks yang
/// ditekan satu per satu tidak bisa dibaca dari log.
fn audit_combo_label(combo: &str) -> String {
    let (head, key) = combo.rsplit_once("+").unwrap_or(("", combo));
    let plain = !head.split('+').any(|m| m == "ctrl" || m == "alt");
    if key.len() == 1 && plain {
        "karakter".to_string()
    } else {
        combo.to_string()
    }
}

/// Path untuk audit: hanya ekstensi aman; nama berkas bisa sensitif.
fn audit_path_label(path: &Path) -> String {
    let ext = path
        .extension()
        .and_then(|e| e.to_str())
        .filter(|e| e.len() <= 8 && e.bytes().all(|b| b.is_ascii_alphanumeric()))
        .unwrap_or("none");
    format!("redacted.{}", ext.to_ascii_lowercase())
}

/// Detail audit tangkapan layar: hanya jenis, ekstensi yang aman,
/// dan jumlah byte bila sudah diketahui. Path penuh tidak pernah
/// dicatat karena nama berkasnya sendiri bisa sensitif.
pub fn audit_screenshot_detail(path: &Path, bytes: Option<usize>) -> String {
    let ext = path
        .extension()
        .and_then(|ext| ext.to_str())
        .map(|ext| ext.to_ascii_lowercase())
        .filter(|ext| {
            !ext.is_empty() && ext.len() <= 8 && ext.bytes().all(|b| b.is_ascii_alphanumeric())
        })
        .unwrap_or_else(|| "none".to_string());
    match bytes {
        Some(bytes) => format!("kind=screenshot ext={ext} bytes={bytes}"),
        None => format!("kind=screenshot ext={ext}"),
    }
}

/// Identitas berkas aplikasi ter-pin saat SEMAR start.
#[derive(Debug, Clone, PartialEq, Eq)]
struct PinIdentity {
    canonical: PathBuf,
    len: u64,
    modified_ns: Option<u128>,
    created_ns: Option<u128>,
    /// (device, inode) di Unix; None di platform lain.
    file_id: Option<(u64, u64)>,
    /// Hash isi streaming; None bila berkas > 256 MiB (tuple
    /// identitas saja, residu dinyatakan di SECURITY.md).
    sha256: Option<[u8; 32]>,
}

impl PinIdentity {
    /// Metadata persis sama dengan saat ter-pin: berkas yang sama
    /// belum disentuh, jadi hash ulang seluruh isi tidak perlu.
    /// Ini penting untuk biner besar (demo menunjuk biner SEMAR
    /// sendiri ±93 MB di debug; hash ulang membuatnya >30 detik
    /// di bawah beban). Metadata apa pun berubah -> hash penuh
    /// tetap diperiksa di `check_pinned`.
    fn metadata_sama(&self, lain: &PinIdentity) -> bool {
        self.modified_ns.is_some()
            && self.canonical == lain.canonical
            && self.len == lain.len
            && self.modified_ns == lain.modified_ns
            && self.created_ns == lain.created_ns
            && self.file_id == lain.file_id
    }
}

/// Identitas dari metadata saja, tanpa membaca isi berkas.
fn identitas_metadata_app(path: &Path) -> Option<PinIdentity> {
    let canonical = std::fs::canonicalize(path).ok()?;
    if !canonical.is_file() {
        return None;
    }
    let meta = std::fs::metadata(&canonical).ok()?;
    let ke_ns = |t: std::io::Result<std::time::SystemTime>| {
        t.ok()
            .and_then(|t| t.duration_since(UNIX_EPOCH).ok())
            .map(|d| d.as_nanos())
    };
    #[cfg(unix)]
    let file_id = {
        use std::os::unix::fs::MetadataExt;
        Some((meta.dev(), meta.ino()))
    };
    #[cfg(not(unix))]
    let file_id = None;
    Some(PinIdentity {
        canonical,
        len: meta.len(),
        modified_ns: ke_ns(meta.modified()),
        created_ns: ke_ns(meta.created()),
        file_id,
        sha256: None,
    })
}

fn fingerprint_app(path: &Path) -> Option<PinIdentity> {
    use std::io::Read;
    let mut identitas = identitas_metadata_app(path)?;
    if identitas.len <= 256 * 1024 * 1024 {
        let mut file = std::fs::File::open(&identitas.canonical).ok()?;
        let mut hasher = crate::sha256::Sha256::new();
        let mut buf = [0u8; 64 * 1024];
        loop {
            match file.read(&mut buf) {
                Ok(0) => break,
                Ok(n) => hasher.update(&buf[..n]),
                Err(_) => return None,
            }
        }
        identitas.sha256 = Some(hasher.finalize());
    }
    Some(identitas)
}

/// Registry eksplisit rute modul: frasa perintah pemilik ->
/// modul yang menjalankannya. Katalog, bantuan CLI, dan tes
/// smoke membaca daftar ini; handler-nya `handle_module_command`.
pub const MODULE_ROUTES: &[(&str, &str)] = &[
    ("cari web <kueri>", "pencarian"),
    ("rincian layar", "layar"),
    ("sambung browser otomatis", "cdp"),
    ("buka browser mode kendali", "cdp"),
    ("baca teks layar", "visual2"),
    ("cari teks layar <teks>", "visual2"),
    ("tandai layar", "visual2"),
    ("alat mcp", "mcp_transport"),
    ("snapshot mcp", "mcp_transport"),
    (
        "sambung browser ws://127.0.0.1:9222/devtools/page/<id>",
        "cdp",
    ),
    ("dom browser", "cdp"),
    ("klik dom <indeks>", "cdp"),
    ("ketik dom <indeks> <teks>", "cdp"),
    ("navigasi browser <url>", "cdp"),
    ("teks halaman browser", "cdp"),
    ("transkrip offline <berkas.wav>", "voice_offline"),
    ("ingat fakta <subjek> <predikat> <nilai>", "memory_temporal"),
    ("fakta <subjek> <predikat>", "memory_temporal"),
    ("cari fakta <kata>", "memory_temporal"),
    ("riwayat fakta <subjek> <predikat>", "memory_temporal"),
    ("lupakan fakta <subjek> <predikat>", "memory_temporal"),
    ("profil fakta", "memory_temporal"),
    ("benchmark semar [jumlah]", "bench_harness"),
    ("konsolidasi memori", "konsolidasi"),
    ("cari memori <kueri>", "konsolidasi"),
    ("graf kebiasaan", "konsolidasi"),
    ("daftar konsolidasi", "konsolidasi"),
    // Jembatan Chrome penuh: terdaftar di registry yang sama
    // supaya Berhenti Darurat, privasi, dan audit berisiko
    // mengenainya persis seperti rute modul lain.
    ("daftar tab chrome", "cdp"),
    ("tab chrome apa saja", "cdp"),
    ("buka tab chrome <url>", "cdp"),
    ("pindah tab chrome <nomor>", "cdp"),
    ("tutup tab chrome <nomor>", "cdp"),
    ("tunggu halaman chrome", "cdp"),
    ("cek halaman chrome", "cdp"),
    ("youtube chrome play", "cdp"),
    ("youtube chrome pause", "cdp"),
    ("youtube chrome fullscreen", "cdp"),
    ("cari youtube chrome <kueri>", "cdp"),
    ("putar youtube chrome <kueri>", "cdp"),
    ("baca gmail chrome", "cdp"),
    ("gmail chrome baca", "cdp"),
    ("kirim gmail chrome <alamat> | <subjek> | <isi>", "cdp"),
    ("daftar ekstensi chrome", "ext_chrome"),
    ("aktifkan ekstensi chrome <nama>", "ext_chrome"),
    ("nonaktifkan ekstensi chrome <nama>", "ext_chrome"),
    ("hasil ekstensi chrome", "ext_chrome"),
];

/// Kelas Mode Privasi satu frasa handler modul.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum PrivasiModul {
    /// Baca lokal murni (layar/memori/daftar lokal): tetap
    /// jalan saat Mode Privasi, tidak ada data keluar laptop
    /// dan tidak ada kendali/sambungan/antrian baru.
    BacaLokal,
    /// Kendali/sambung/antri/egress: dibekukan Mode Privasi.
    Beku,
    /// Kendali berargumen URL: dibekukan kecuali tujuan
    /// loopback persis (`url_boleh_mode_privasi`).
    UrlLoopbackSaja,
}

/// Satu frasa yang benar-benar ditangani
/// `handle_module_command`, termasuk aliasnya.
struct RuteHandlerModul {
    /// Kepala frasa huruf kecil yang dicocokkan.
    kepala: &'static str,
    /// Bentuk tampilan registry/katalog.
    tampilan: &'static str,
    modul: &'static str,
    /// Frasa berargumen sesudah kepala ("klik dom <indeks>").
    argumen: bool,
    privasi: PrivasiModul,
}

const fn rute(
    kepala: &'static str,
    tampilan: &'static str,
    modul: &'static str,
    argumen: bool,
    privasi: PrivasiModul,
) -> RuteHandlerModul {
    RuteHandlerModul {
        kepala,
        tampilan,
        modul,
        argumen,
        privasi,
    }
}

/// SATU sumber kebenaran frasa handler modul: gerbang
/// Berhenti Darurat, gerbang Mode Privasi, audit berisiko
/// (`module_route_for`), dan pintu masuk
/// `handle_module_command` semuanya membaca tabel ini, jadi
/// alias handler ("baca layar", "ocr layar", "daftar alat
/// mcp", "mcp snapshot", "elemen browser", "baca halaman
/// browser", "konsolidasikan memori", ...) tidak bisa lagi
/// melewati gerbang hanya karena tidak terdaftar di
/// `MODULE_ROUTES` (daftar tampilan kanonik katalog; tiap
/// kepalanya wajib ada di tabel ini). Alias handler baru
/// wajib ditambah di sini dulu: tanpa entri tabel, handler
/// tidak pernah dimasuki.
const RUTE_HANDLER_MODUL: &[RuteHandlerModul] = &[
    rute("cari web", "cari web <kueri>", "pencarian", true, PrivasiModul::Beku),
    rute("rincian layar", "rincian layar", "layar", false, PrivasiModul::BacaLokal),
    rute("bacakan layar", "bacakan layar", "layar", false, PrivasiModul::BacaLokal),
    rute("baca layar", "baca layar", "layar", false, PrivasiModul::BacaLokal),
    rute("lihat layar", "lihat layar", "layar", false, PrivasiModul::BacaLokal),
    rute("isi layar", "isi layar", "layar", false, PrivasiModul::BacaLokal),
    rute("apa yang ada di layar", "apa yang ada di layar", "layar", false, PrivasiModul::BacaLokal),
    rute("apa isi layar saya", "apa isi layar saya", "layar", false, PrivasiModul::BacaLokal),
    rute("tolong baca layar", "tolong baca layar", "layar", false, PrivasiModul::BacaLokal),
    rute("tolong baca layar saya", "tolong baca layar saya", "layar", false, PrivasiModul::BacaLokal),
    rute("sambung browser otomatis", "sambung browser otomatis", "cdp", false, PrivasiModul::Beku),
    rute("buka browser mode kendali", "buka browser mode kendali", "cdp", false, PrivasiModul::Beku),
    rute("baca teks layar", "baca teks layar", "visual2", false, PrivasiModul::BacaLokal),
    rute("ocr layar", "ocr layar", "visual2", false, PrivasiModul::BacaLokal),
    rute("read screen text", "read screen text", "visual2", false, PrivasiModul::BacaLokal),
    rute("cari teks layar", "cari teks layar <teks>", "visual2", true, PrivasiModul::BacaLokal),
    rute("tandai layar", "tandai layar", "visual2", false, PrivasiModul::BacaLokal),
    rute("tanda layar", "tanda layar", "visual2", false, PrivasiModul::BacaLokal),
    rute("alat mcp", "alat mcp", "mcp_transport", false, PrivasiModul::BacaLokal),
    rute("daftar alat mcp", "daftar alat mcp", "mcp_transport", false, PrivasiModul::BacaLokal),
    rute("mcp tools", "mcp tools", "mcp_transport", false, PrivasiModul::BacaLokal),
    rute("snapshot mcp", "snapshot mcp", "mcp_transport", false, PrivasiModul::BacaLokal),
    rute("mcp snapshot", "mcp snapshot", "mcp_transport", false, PrivasiModul::BacaLokal),
    rute("sambung browser", "sambung browser ws://127.0.0.1:9222/devtools/page/<id>", "cdp", true, PrivasiModul::Beku),
    rute("dom browser", "dom browser", "cdp", false, PrivasiModul::BacaLokal),
    rute("elemen browser", "elemen browser", "cdp", false, PrivasiModul::BacaLokal),
    rute("browser dom", "browser dom", "cdp", false, PrivasiModul::BacaLokal),
    rute("klik dom", "klik dom <indeks>", "cdp", true, PrivasiModul::Beku),
    rute("ketik dom", "ketik dom <indeks> <teks>", "cdp", true, PrivasiModul::Beku),
    rute("navigasi browser", "navigasi browser <url>", "cdp", true, PrivasiModul::UrlLoopbackSaja),
    rute("teks halaman browser", "teks halaman browser", "cdp", false, PrivasiModul::BacaLokal),
    rute("baca halaman browser", "baca halaman browser", "cdp", false, PrivasiModul::BacaLokal),
    rute("transkrip offline", "transkrip offline <berkas.wav>", "voice_offline", true, PrivasiModul::BacaLokal),
    rute("ingat fakta", "ingat fakta <subjek> <predikat> <nilai>", "memory_temporal", true, PrivasiModul::BacaLokal),
    rute("fakta", "fakta <subjek> <predikat>", "memory_temporal", true, PrivasiModul::BacaLokal),
    rute("cari fakta", "cari fakta <kata>", "memory_temporal", true, PrivasiModul::BacaLokal),
    rute("riwayat fakta", "riwayat fakta <subjek> <predikat>", "memory_temporal", true, PrivasiModul::BacaLokal),
    rute("lupakan fakta", "lupakan fakta <subjek> <predikat>", "memory_temporal", true, PrivasiModul::BacaLokal),
    rute("profil fakta", "profil fakta", "memory_temporal", false, PrivasiModul::BacaLokal),
    rute("benchmark semar", "benchmark semar [jumlah]", "bench_harness", true, PrivasiModul::BacaLokal),
    rute("konsolidasi memori", "konsolidasi memori", "konsolidasi", false, PrivasiModul::BacaLokal),
    rute("konsolidasikan memori", "konsolidasikan memori", "konsolidasi", false, PrivasiModul::BacaLokal),
    rute("cari memori", "cari memori <kueri>", "konsolidasi", true, PrivasiModul::BacaLokal),
    rute("graf kebiasaan", "graf kebiasaan", "konsolidasi", false, PrivasiModul::BacaLokal),
    rute("daftar konsolidasi", "daftar konsolidasi", "konsolidasi", false, PrivasiModul::BacaLokal),
    rute("daftar tab chrome", "daftar tab chrome", "cdp", false, PrivasiModul::BacaLokal),
    rute("tab chrome apa saja", "tab chrome apa saja", "cdp", false, PrivasiModul::BacaLokal),
    rute("buka tab chrome", "buka tab chrome <url>", "cdp", true, PrivasiModul::UrlLoopbackSaja),
    rute("pindah tab chrome", "pindah tab chrome <nomor>", "cdp", true, PrivasiModul::Beku),
    rute("tutup tab chrome", "tutup tab chrome <nomor>", "cdp", true, PrivasiModul::Beku),
    rute("tunggu halaman chrome", "tunggu halaman chrome", "cdp", false, PrivasiModul::BacaLokal),
    rute("cek halaman chrome", "cek halaman chrome", "cdp", false, PrivasiModul::BacaLokal),
    rute("youtube chrome play", "youtube chrome play", "cdp", false, PrivasiModul::Beku),
    rute("youtube chrome pause", "youtube chrome pause", "cdp", false, PrivasiModul::Beku),
    rute("youtube chrome fullscreen", "youtube chrome fullscreen", "cdp", false, PrivasiModul::Beku),
    rute("cari youtube chrome", "cari youtube chrome <kueri>", "cdp", true, PrivasiModul::Beku),
    rute("putar youtube chrome", "putar youtube chrome <kueri>", "cdp", true, PrivasiModul::Beku),
    rute("baca gmail chrome", "baca gmail chrome", "cdp", false, PrivasiModul::Beku),
    rute("gmail chrome baca", "gmail chrome baca", "cdp", false, PrivasiModul::Beku),
    rute("kirim gmail chrome", "kirim gmail chrome <alamat> | <subjek> | <isi>", "cdp", true, PrivasiModul::Beku),
    rute("daftar ekstensi chrome", "daftar ekstensi chrome", "ext_chrome", false, PrivasiModul::Beku),
    rute("aktifkan ekstensi chrome", "aktifkan ekstensi chrome <nama>", "ext_chrome", true, PrivasiModul::Beku),
    rute("nonaktifkan ekstensi chrome", "nonaktifkan ekstensi chrome <nama>", "ext_chrome", true, PrivasiModul::Beku),
    rute("hasil ekstensi chrome", "hasil ekstensi chrome", "ext_chrome", false, PrivasiModul::BacaLokal),
];

/// Cocokkan teks huruf kecil ke tabel handler modul: kepala
/// terpanjang menang, jadi "sambung browser otomatis" tidak
/// ditelan awalan "sambung browser" dan "profil fakta" tidak
/// ditelan "fakta". Frasa tanpa argumen hanya cocok persis;
/// frasa berargumen cocok persis atau berawalan kepala+spasi.
fn rute_handler_modul(lower: &str) -> Option<&'static RuteHandlerModul> {
    RUTE_HANDLER_MODUL
        .iter()
        .filter(|r| {
            lower == r.kepala
                || (r.argumen
                    && lower
                        .strip_prefix(r.kepala)
                        .is_some_and(|sisa| sisa.starts_with(' ')))
        })
        .max_by_key(|r| r.kepala.len())
}

impl RuteHandlerModul {
    fn berisiko(&self) -> bool {
        matches!(self.modul, "cdp" | "ext_chrome")
            || matches!(self.kepala, "ingat fakta" | "lupakan fakta")
    }

    /// Apakah Mode Privasi membekukan frasa ini persis
    /// (argumen URL loopback persis adalah satu-satunya
    /// pengecualian kendali).
    fn dibekukan_privasi(&self, lower: &str) -> bool {
        match self.privasi {
            PrivasiModul::BacaLokal => false,
            PrivasiModul::Beku => true,
            PrivasiModul::UrlLoopbackSaja => {
                let url = lower[self.kepala.len()..].trim();
                url.is_empty() || !url_boleh_mode_privasi(url)
            }
        }
    }
}

/// Rute modul untuk satu frasa perintah, bila ada:
/// (frasa registry, modul, berisiko). Dipakai `semar check`
/// supaya klasifikasi kering sama dengan jalur jalan, dan
/// membaca tabel handler yang sama dengan gerbang
/// berhenti/privasi/audit.
pub fn module_route_for(input: &str) -> Option<(&'static str, &'static str, bool)> {
    let lower = crate::command::strip_wake_call(input.trim())
        .trim()
        .to_lowercase();
    rute_handler_modul(&lower).map(|r| (r.tampilan, r.modul, r.berisiko()))
}

/// Cari ulang elemen snapshot MCP pada pohon segar tepat sebelum
/// aksi. Kecocokan wajib utuh: role, nama, aplikasi (leluhur
/// pertama snapshot), dan bounds persis — termasuk beda antara
/// tidak punya bounds dan bounds bernilai nol. Nol kandidat =
/// elemen hilang/berubah; lebih dari satu kandidat persis sama =
/// ambigu dan tidak ada yang dieksekusi (yang pertama tidak
/// pernah ditebak), pemanggil harus snapshot ulang.
fn resolve_mcp_element<'a>(
    elements: &'a [crate::desktop_state::ElementSnapshot],
    el: &crate::mcp_transport::SnapElement,
) -> Result<&'a crate::desktop_state::ElementSnapshot, String> {
    let app = el.raw.ancestors.first().ok_or_else(|| {
        format!(
            "elemen {:?} tanpa leluhur aplikasi; snapshot ulang",
            el.raw.name
        )
    })?;
    let mut matches = elements.iter().filter(|e| {
        if e.role.key() != el.raw.role || e.name != el.raw.name || e.app != *app {
            return false;
        }
        match (el.raw.has_bounds, e.bounds) {
            (false, None) => true,
            (true, Some(b)) => {
                b.x == el.raw.x
                    && b.y == el.raw.y
                    && i32::try_from(b.width).unwrap_or(i32::MAX) == el.raw.w
                    && i32::try_from(b.height).unwrap_or(i32::MAX) == el.raw.h
            }
            _ => false,
        }
    });
    let found = matches.next().ok_or_else(|| {
        format!(
            "elemen {:?} sudah tidak ada atau berubah; snapshot ulang",
            el.raw.name
        )
    })?;
    if matches.next().is_some() {
        let total = 2 + matches.count();
        return Err(format!(
            "elemen {:?} ambigu: {total} kandidat persis sama (role, nama, aplikasi, bounds); tidak ada aksi yang dikirim, snapshot ulang",
            el.raw.name
        ));
    }
    Ok(found)
}

/// Sisa teks sesudah `prefix` (bentuk huruf kecil) dicocokkan
/// tanpa peka huruf besar/kecil, aman Unicode. Offset tidak
/// pernah diambil dari string hasil `to_lowercase` — panjang
/// byte-nya bisa berubah (U+212A KELVIN SIGN 3 byte menjadi
/// `k` 1 byte, U+0130 mengembang jadi dua scalar) sehingga
/// memotong teks asli pada offset itu salah hasil atau panik.
/// Di sini tiap karakter asli di-lowercase dan dicocokkan satu
/// per satu; sisa hanya dikembalikan pada batas karakter asli,
/// dan awalan yang berakhir di tengah ekspansi lowercase satu
/// karakter (mis. `i` pada `İ`) tidak dianggap cocok.
fn arg_after_prefix<'a>(text: &'a str, prefix: &str) -> Option<&'a str> {
    let mut wanted = prefix.chars().peekable();
    if wanted.peek().is_none() {
        return Some(text);
    }
    for (index, ch) in text.char_indices() {
        for lowered in ch.to_lowercase() {
            match wanted.next() {
                Some(expected) if expected == lowered => {}
                _ => return None,
            }
        }
        if wanted.peek().is_none() {
            return Some(&text[index + ch.len_utf8()..]);
        }
    }
    None
}

/// Galat jalur tanpa fokus yang terbukti terjadi SEBELUM
/// pola apa pun dipanggil (backend/pola tidak ada), sehingga
/// cadangan jalur biasa tidak mungkin mengulang aksi yang
/// sudah terjadi. Galat lain (pola dipanggil lalu gagal,
/// elemen hilang/ambigu/nonaktif, timeout) TIDAK pernah
/// jatuh ke cadangan: hasil ambigu berhenti jujur, sesuai
/// janji modul sembuh (aksi ganda lebih buruk dari gagal).
fn galat_pra_aksi_tanpa_fokus(galat: &str) -> bool {
    galat.contains("belum tersedia")
        || galat.contains("tidak menyediakan")
        || galat.contains("backend_tidak_tersedia")
}

/// Aktivasi elemen pattern-first: coba tanpa fokus dulu;
/// hanya galat pra-aksi yang jatuh ke aktivasi biasa
/// (yang di UIA juga pattern-only). Mengembalikan label
/// jalur untuk audit.
pub fn aktifkan_elemen_fokus_bebas_dulu(
    desktop: &dyn Desktop,
    identity: &crate::desktop_state::ElementIdentity,
) -> Result<&'static str, String> {
    match desktop.activate_element_tanpa_fokus(identity) {
        Ok(jalur) => Ok(jalur.label()),
        Err(galat) if galat_pra_aksi_tanpa_fokus(&galat) => {
            desktop.activate_element(identity)?;
            Ok("biasa_cadangan_pra_aksi")
        }
        Err(galat) => Err(galat),
    }
}

/// Ketik di kolom ValuePattern dulu; kolom tanpa pola
/// Value (galat pra-aksi) jatuh ke ketik biasa eksplisit
/// (SetFocus + SendInput) karena ini perintah langsung
/// pemilik. Kegagalan sesudah SetValue tidak diulang.
pub fn ketik_elemen_fokus_bebas_dulu(
    desktop: &dyn Desktop,
    identity: &crate::desktop_state::ElementIdentity,
    text: &str,
) -> Result<&'static str, String> {
    match desktop.type_in_element_tanpa_fokus(identity, text) {
        Ok(jalur) => Ok(jalur.label()),
        Err(galat) if galat_pra_aksi_tanpa_fokus(&galat) => {
            desktop.type_in_element(identity, text)?;
            Ok("biasa_cadangan_pra_aksi")
        }
        Err(galat) => Err(galat),
    }
}

/// Backend desktop nyata untuk server MCP transport: snapshot
/// dari pohon elemen mesin, klik/ketik lewat aktivasi elemen
/// beridentitas persis yang dicari ulang saat aksi.
pub struct EngineMcpBackend {
    desktop: Arc<dyn Desktop>,
    stopped: Arc<Mutex<bool>>,
}

impl crate::mcp_transport::DesktopBackend for EngineMcpBackend {
    fn snapshot(&mut self) -> Result<Vec<crate::mcp_transport::RawElement>, String> {
        let elements = self.desktop.elements()?;
        Ok(elements
            .iter()
            .map(|el| {
                let mut raw = crate::mcp_transport::RawElement::new(el.role.key(), &el.name)
                    .with_ancestors(&[el.app.as_str()]);
                if let Some(b) = el.bounds {
                    raw = raw.with_bounds(
                        b.x,
                        b.y,
                        i32::try_from(b.width).unwrap_or(i32::MAX),
                        i32::try_from(b.height).unwrap_or(i32::MAX),
                    );
                }
                raw.enabled = el.enabled;
                raw
            })
            .collect())
    }
    fn click(&mut self, el: &crate::mcp_transport::SnapElement) -> Result<String, String> {
        if *self.stopped.lock().unwrap_or_else(|e| e.into_inner()) {
            return Err(
                "SEMAR sedang berhenti darurat; aksi MCP diblokir sampai reset".to_string(),
            );
        }
        self.desktop.keyboard_guard()?;
        let elements = self.desktop.elements()?;
        let found = resolve_mcp_element(&elements, el)?;
        let jalur = aktifkan_elemen_fokus_bebas_dulu(&*self.desktop, &found.identity())?;
        Ok(format!(
            "klik {} {:?} jalur={jalur}",
            el.raw.role, el.raw.name
        ))
    }
    fn type_text(
        &mut self,
        el: &crate::mcp_transport::SnapElement,
        text: &str,
    ) -> Result<String, String> {
        if *self.stopped.lock().unwrap_or_else(|e| e.into_inner()) {
            return Err(
                "SEMAR sedang berhenti darurat; aksi MCP diblokir sampai reset".to_string(),
            );
        }
        self.desktop.keyboard_guard()?;
        let elements = self.desktop.elements()?;
        let found = resolve_mcp_element(&elements, el)?;
        let jalur = ketik_elemen_fokus_bebas_dulu(&*self.desktop, &found.identity(), text)?;
        Ok(format!(
            "ketik {} karakter di {:?} jalur={jalur}",
            text.chars().count(),
            el.raw.name
        ))
    }
}

/// Margin minimum skor kandidat terbaik atas runner-up
/// supaya jalur cepat boleh klik tanpa VLM.
pub const MARGIN_AMBIGUITAS_KANDIDAT_MILLI: u16 = 100;

/// Skor jalur cepat yang aman dari ambiguitas: bila runner-up
/// juga mencapai ambang jalur cepat dan marginnya dekat
/// (label kembar seri/dekat, mis. dua tombol "Hapus" skor
/// 1000), skor terbaik didemosi ke bawah ambang sehingga
/// pilot jatuh ke VLM crop, bukan klik diam-diam salah satu.
/// Runner-up di bawah ambang atau margin lebar = skor utuh.
pub fn skor_kandidat_tidak_ambigu(skor_terbaik: u16, skor_runner_up: u16) -> u16 {
    let ambang = crate::pilot::KonfigPilot::default().ambang_yakin_uia_milli;
    if skor_runner_up >= ambang
        && skor_terbaik.saturating_sub(skor_runner_up) < MARGIN_AMBIGUITAS_KANDIDAT_MILLI
    {
        skor_terbaik.min(ambang.saturating_sub(1))
    } else {
        skor_terbaik
    }
}

/// Titik klik/gerak di dalam layar virtual bila metrik OS
/// terbaca (Windows); di luar itu galat jujur. Metrik tidak
/// terbaca (platform lain) = tidak divalidasi, backend-nya
/// yang menilai.
pub fn validasi_titik_layar(x: i32, y: i32) -> Result<(), String> {
    if let Some(layar) = crate::visual2::layar_virtual() {
        if !crate::visual2::titik_dalam_layar_virtual(x, y, layar) {
            return Err(format!(
                "titik ({x},{y}) di luar layar virtual (origin {},{} ukuran {}x{}); klik ditolak",
                layar.0, layar.1, layar.2, layar.3
            ));
        }
    }
    Ok(())
}

/// Hasil pemulihan satu checkpoint transaksi.
struct HasilPulihCheckpoint {
    berhasil: Vec<String>,
    gagal: Vec<String>,
    catatan: Vec<String>,
    terverifikasi: usize,
    belum: usize,
}

/// Penjaga klaim capture/Ollama pilot/benchmark.
struct PenjagaCapture<'a> {
    engine: &'a Engine,
}

impl Drop for PenjagaCapture<'_> {
    fn drop(&mut self) {
        use std::sync::atomic::Ordering;
        self.engine.pilot_berjalan.store(false, Ordering::SeqCst);
        self.engine
            .bench_pilot_berjalan
            .store(false, Ordering::SeqCst);
        self.engine.capture_sibuk.store(false, Ordering::SeqCst);
    }
}

/// Sumber nyata pilot di atas engine: capture DXGI/GDI,
/// kandidat UIA (pohon elemen desktop) + DOM (sesi CDP bila
/// tersambung), tanda UIA+OCR/blob, klik ber-checkpoint.
struct SumberPilotEngine<'a> {
    engine: &'a Engine,
    sesi: crate::dxgi::SesiCapture,
    elemen_terakhir: Vec<crate::desktop_state::ElementSnapshot>,
    origin_x: i32,
    origin_y: i32,
    /// Info grup checkpoint klik langkah berjalan.
    info_grup: Option<crate::transaksi::InfoGrupCheckpoint>,
    /// Klik kompensasi undo: tanpa checkpoint baru.
    tanpa_checkpoint: bool,
    /// Tick input OS sesudah klik koordinat sintetis sendiri:
    /// cooldown tidak menunda langkah berikutnya karenanya.
    tick_klik_sendiri: std::cell::Cell<Option<u32>>,
}

impl SumberPilotEngine<'_> {
    /// Eksekusi klik non-koordinat (UIA/DOM) dengan checkpoint
    /// transaksi yang sama seperti perintah klik biasa, supaya
    /// "batalkan langkah terakhir" mengenalnya.
    fn klik_bercheckpoint(
        &self,
        label: &str,
        at: Option<(i32, i32)>,
        exec: impl FnOnce() -> Result<String, String>,
    ) -> Result<crate::pilot_runtime::HasilKlikPilot, String> {
        if self.engine.is_stopped() {
            return Err("SEMAR sedang berhenti darurat; klik pilot dibatalkan".to_string());
        }
        let aksi = Action::ClickMouse {
            button: crate::desktop::MouseButton::Left,
            count: 1,
            at,
        };
        // Snapshot pilot wajib memuat fokus + clipboard awal
        // langkah, supaya undo tugas minimal memulihkannya.
        let sebelum = self
            .engine
            .snapshot_ringan_pilot(std::slice::from_ref(&aksi));
        let syarat = self
            .engine
            .syarat_rencana(std::slice::from_ref(&aksi), &sebelum);
        let before = self.engine.capture_state(&aksi);
        let hasil = exec()?;
        let sesudah = self
            .engine
            .snapshot_ringan_pilot(std::slice::from_ref(&aksi));
        let vonis = crate::transaksi::verifikasi_pasca(&syarat, &sesudah);
        let kebalikan = self
            .engine
            .kebalikan_dari(&aksi, &before)
            .into_iter()
            .collect();
        let checkpoint_id = if self.tanpa_checkpoint {
            None
        } else {
            self.engine.catat_checkpoint_grup(
                vec![aksi],
                sebelum,
                &sesudah,
                syarat,
                &vonis,
                kebalikan,
                self.info_grup.clone(),
            )
        };
        self.engine.audit_best_effort(
            "pilot_klik",
            &format!(
                "label_hash={}",
                &crate::sha256::sha256_hex(label.as_bytes())[..12]
            ),
        );
        Ok(crate::pilot_runtime::HasilKlikPilot {
            ringkasan: hasil,
            checkpoint_id,
        })
    }
}

impl crate::pilot_runtime::SumberPilot for SumberPilotEngine<'_> {
    fn tangkap(&mut self, timeout_ms: u32) -> Result<crate::pilot_runtime::TangkapanPilot, String> {
        let tangkapan = self.sesi.tangkap(timeout_ms)?;
        self.origin_x = tangkapan.gambar.origin_x;
        self.origin_y = tangkapan.gambar.origin_y;
        Ok(tangkapan)
    }

    fn kandidat(
        &mut self,
        target_label: &str,
    ) -> (
        Option<crate::pilot_runtime::KandidatPilot>,
        Option<crate::pilot::SinyalUia>,
    ) {
        use crate::pilot_runtime::KandidatPilot;
        let mut terbaik: Option<KandidatPilot> = None;
        // Skor pesaing terkuat: label kembar seri/dekat tidak
        // boleh diklik jalur cepat diam-diam (demosi di akhir).
        let mut skor_runner_up: u16 = 0;
        let catat = |terbaik: &mut Option<KandidatPilot>,
                     skor_runner_up: &mut u16,
                     kandidat: KandidatPilot| {
            let skor = kandidat.kandidat.skor_milli;
            match terbaik {
                Some(t) if skor <= t.kandidat.skor_milli => {
                    *skor_runner_up = (*skor_runner_up).max(skor);
                }
                _ => {
                    if let Some(t) = terbaik.take() {
                        *skor_runner_up = (*skor_runner_up).max(t.kandidat.skor_milli);
                    }
                    *terbaik = Some(kandidat);
                }
            }
        };
        let mut sidik_bahan = String::new();
        // UIA/AT-SPI: elemen aktif+terlihat berbatas, skor dari
        // penilai label grounding yang sama dengan jalur cepat.
        if let Ok(elemen) = self.engine.desktop.elements() {
            for el in &elemen {
                sidik_bahan.push_str(&el.identity().digest_short());
                if !el.enabled || !el.visible {
                    continue;
                }
                let Some(bounds) = el.bounds else { continue };
                let skor = crate::visual2::label_match_milli(target_label, &el.name);
                if skor == 0 {
                    continue;
                }
                let kandidat = KandidatPilot {
                    pola_tersedia: el
                        .actions
                        .iter()
                        .any(|a| matches!(a.as_str(), "invoke" | "activate" | "toggle")),
                    kandidat: crate::pilot::KandidatUia {
                        label: el.name.clone(),
                        rect: crate::visual2::Rect2 {
                            x: bounds.x.saturating_sub(self.origin_x),
                            y: bounds.y.saturating_sub(self.origin_y),
                            w: bounds.width,
                            h: bounds.height,
                        },
                        skor_milli: skor,
                        sumber: "uia".to_string(),
                    },
                    dom_index: None,
                };
                catat(&mut terbaik, &mut skor_runner_up, kandidat);
            }
            self.elemen_terakhir = elemen;
        }
        // DOM CDP bila sesi browser tersambung: kliknya lewat
        // click_index terverifikasi identitas, jadi label
        // persis boleh mencapai ambang jalur cepat. Rect-nya
        // koordinat viewport (bukan layar) sehingga pilot
        // memverifikasi klik DOM dari perubahan sinyal
        // DOM/UIA, bukan wilayah piksel rect itu.
        {
            let mut browser = self
                .engine
                .browser
                .lock()
                .unwrap_or_else(|e| e.into_inner());
            if let Some(session) = browser.as_mut() {
                if let Ok(snap) = session.snapshot_dom() {
                    for el in &snap.elements {
                        let label = if !el.name.is_empty() {
                            &el.name
                        } else if !el.text.is_empty() {
                            &el.text
                        } else {
                            &el.placeholder
                        };
                        sidik_bahan.push_str(label);
                        let skor = crate::visual2::label_match_milli(target_label, label);
                        if skor == 0 || el.w <= 0.0 || el.h <= 0.0 {
                            continue;
                        }
                        let kandidat = KandidatPilot {
                            pola_tersedia: true,
                            kandidat: crate::pilot::KandidatUia {
                                label: label.clone(),
                                rect: crate::visual2::Rect2 {
                                    x: el.x.max(0.0) as i32,
                                    y: el.y.max(0.0) as i32,
                                    w: el.w as u32,
                                    h: el.h as u32,
                                },
                                skor_milli: skor,
                                sumber: "dom".to_string(),
                            },
                            dom_index: Some(el.index),
                        };
                        catat(&mut terbaik, &mut skor_runner_up, kandidat);
                    }
                }
            }
        }
        if let Some(t) = terbaik.as_mut() {
            t.kandidat.skor_milli =
                skor_kandidat_tidak_ambigu(t.kandidat.skor_milli, skor_runner_up);
        }
        let sinyal = crate::pilot::SinyalUia {
            hash_pohon: crate::sha256::sha256_hex(sidik_bahan.as_bytes()),
            hash_elemen: crate::sha256::sha256_hex(
                terbaik
                    .as_ref()
                    .map(|k| k.kandidat.label.as_str())
                    .unwrap_or("")
                    .as_bytes(),
            ),
            jumlah_elemen: self.elemen_terakhir.len(),
        };
        (terbaik, Some(sinyal))
    }

    fn marks(&mut self, gambar: &crate::visual2::RgbaImage) -> Vec<crate::visual2::Mark> {
        // Tanda dari elemen UIA berbatas (label persis) digabung
        // OCR/blob visual; fusi menomori ulang deterministik.
        let mut candidates: Vec<crate::visual2::Candidate2> = Vec::new();
        for el in &self.elemen_terakhir {
            if !el.visible {
                continue;
            }
            let Some(bounds) = el.bounds else { continue };
            let rect = crate::visual2::Rect2 {
                x: bounds.x.saturating_sub(gambar.origin_x),
                y: bounds.y.saturating_sub(gambar.origin_y),
                w: bounds.width,
                h: bounds.height,
            };
            if rect
                .intersection(crate::visual2::Rect2 {
                    x: 0,
                    y: 0,
                    w: gambar.width,
                    h: gambar.height,
                })
                .is_none()
            {
                continue;
            }
            candidates.push(crate::visual2::Candidate2::structural(
                rect,
                el.name.clone(),
                900,
            ));
        }
        let ocr = crate::visual2::recognize_text2(gambar);
        candidates.extend(crate::visual2::candidates_from_ocr(&ocr.words));
        candidates.extend(crate::visual2::detect_blobs(gambar));
        crate::visual2::fuse_candidates(
            candidates,
            gambar.width,
            gambar.height,
            &crate::visual2::FuseConfig::default(),
        )
    }

    fn klik_koordinat(
        &mut self,
        x: i32,
        y: i32,
        _label: &str,
    ) -> Result<crate::pilot_runtime::HasilKlikPilot, String> {
        // Origin negatif sah (monitor kiri/atas); titik di
        // luar layar virtual ditolak jujur bila metriknya
        // terbaca, bukan klik terjepit diam-diam.
        validasi_titik_layar(x, y)?;
        let checkpoint_sebelum = self.engine.transaksi_ringkasan().last().map(|(id, ..)| *id);
        // Info grup + penekan checkpoint hanya selama klik
        // kita sendiri: gerbang serial diambil DULU, baru info
        // dipasang, jadi perintah Bos yang menyela tidak
        // pernah ikut bergrup.
        let gate = self.engine.gate.lock().unwrap_or_else(|e| e.into_inner());
        *self
            .engine
            .pilot_info_klik
            .lock()
            .unwrap_or_else(|e| e.into_inner()) = self.info_grup.clone();
        self.engine
            .pilot_tanpa_checkpoint
            .store(self.tanpa_checkpoint, std::sync::atomic::Ordering::SeqCst);
        // Perintah klik biasa: audit, receipt, checkpoint/undo,
        // dan penjaga jendela di bawah kursor ikut semua.
        let outcome = self.engine.handle_command_mode_gerbang(
            &format!("klik kiri {x} {y}"),
            CommandSource::Text,
            None,
            None,
            Some(gate),
        );
        *self
            .engine
            .pilot_info_klik
            .lock()
            .unwrap_or_else(|e| e.into_inner()) = None;
        self.engine
            .pilot_tanpa_checkpoint
            .store(false, std::sync::atomic::Ordering::SeqCst);
        if outcome.failed {
            Err(outcome.message)
        } else {
            // Klik sintetis memperbarui last-input OS: catat
            // tick-nya supaya cooldown langkah berikutnya
            // tidak menunda palsu seolah Bos aktif.
            self.tick_klik_sendiri.set(crate::daemon::last_input_tick());
            let checkpoint_id = self
                .engine
                .transaksi_ringkasan()
                .last()
                .map(|(id, ..)| *id)
                .filter(|id| Some(*id) != checkpoint_sebelum);
            Ok(crate::pilot_runtime::HasilKlikPilot {
                ringkasan: outcome.message,
                checkpoint_id,
            })
        }
    }

    fn klik_kandidat(
        &mut self,
        kandidat: &crate::pilot_runtime::KandidatPilot,
    ) -> Result<crate::pilot_runtime::HasilKlikPilot, String> {
        if let Some(index) = kandidat.dom_index {
            let engine = self.engine;
            return self.klik_bercheckpoint(&kandidat.kandidat.label, None, || {
                let mut browser = engine.browser.lock().unwrap_or_else(|e| e.into_inner());
                let Some(session) = browser.as_mut() else {
                    return Err("sesi DOM CDP tidak tersambung lagi".to_string());
                };
                session.click_index(index)
            });
        }
        // UIA: cari ulang elemen persis dari snapshot terakhir,
        // aktivasi pola tanpa fokus dulu (Invoke/SelectionItem/
        // Toggle), cadangan aktivasi biasa pra-aksi.
        let elemen = self
            .elemen_terakhir
            .iter()
            .find(|el| {
                el.name == kandidat.kandidat.label
                    && el.bounds.is_some_and(|b| {
                        b.x.saturating_sub(self.origin_x) == kandidat.kandidat.rect.x
                            && b.y.saturating_sub(self.origin_y) == kandidat.kandidat.rect.y
                    })
            })
            .cloned();
        match elemen {
            Some(el) => {
                let identity = el.identity();
                let desktop = Arc::clone(&self.engine.desktop);
                self.klik_bercheckpoint(&kandidat.kandidat.label, None, move || {
                    // Verifikasi ulang elemen hidup sebelum aksi.
                    let segar = desktop.elements()?;
                    let ditemukan =
                        segar.iter().find(|e| identity.matches(e)).ok_or_else(|| {
                            crate::elements::ElementBackendError::gone("elemen pilot").to_string()
                        })?;
                    aktifkan_elemen_fokus_bebas_dulu(&*desktop, &ditemukan.identity())
                        .map(|jalur| format!("klik UIA jalur={jalur}"))
                })
            }
            None => {
                let (cx, cy) = kandidat.kandidat.rect.center();
                self.klik_koordinat(
                    cx.saturating_add(self.origin_x),
                    cy.saturating_add(self.origin_y),
                    &kandidat.kandidat.label,
                )
            }
        }
    }

    fn idle_ms(&self) -> Option<u64> {
        // GetLastInputInfo di Windows (daemon), None jujur di
        // platform lain. Tick yang masih sama dengan klik
        // sintetis sendiri = bukan aktivitas Bos.
        if let (Some(sendiri), Some(tick)) = (
            self.tick_klik_sendiri.get(),
            crate::daemon::last_input_tick(),
        ) {
            if tick == sendiri {
                return None;
            }
        }
        crate::daemon::idle_ms_sekarang()
    }

    fn ada_label(&mut self, label: &str) -> bool {
        if self.elemen_terakhir.iter().any(|el| {
            el.enabled && el.visible && crate::visual2::label_match_milli(label, &el.name) >= 600
        }) {
            return true;
        }
        let mut browser = self
            .engine
            .browser
            .lock()
            .unwrap_or_else(|e| e.into_inner());
        if let Some(session) = browser.as_mut() {
            if let Ok(snap) = session.snapshot_dom() {
                return snap.elements.iter().any(|el| {
                    let nama = if !el.name.is_empty() {
                        &el.name
                    } else if !el.text.is_empty() {
                        &el.text
                    } else {
                        &el.placeholder
                    };
                    crate::visual2::label_match_milli(label, nama) >= 600
                });
            }
        }
        false
    }

    fn atur_info_klik(
        &mut self,
        grup: Option<u64>,
        kebalikan_label: Option<&str>,
        label_langkah: Option<&str>,
    ) {
        self.info_grup = grup.map(|grup| crate::transaksi::InfoGrupCheckpoint {
            grup,
            kebalikan_label: kebalikan_label.map(str::to_string),
            label_langkah: label_langkah.map(str::to_string),
        });
    }

    fn atur_tanpa_checkpoint(&mut self, tanpa: bool) {
        self.tanpa_checkpoint = tanpa;
    }

    fn penanda_sela(&self) -> (u64, u64, u64) {
        (
            self.engine.stop_epoch(),
            self.engine
                .sela_seq
                .load(std::sync::atomic::Ordering::SeqCst),
            self.engine
                .transaksi
                .lock()
                .unwrap_or_else(|e| e.into_inner())
                .id_checkpoint_non_grup_terakhir(),
        )
    }

    fn boleh_klik_bergrup(&self) -> bool {
        let transaksi = self
            .engine
            .transaksi
            .lock()
            .unwrap_or_else(|e| e.into_inner());
        if transaksi.len() < crate::transaksi::MAKS_TUMPUKAN_TRANSAKSI {
            return true;
        }
        // Penuh: hanya boleh bila eviksi membuang entri bukan
        // grup tugas aktif ini.
        match (&self.info_grup, transaksi.grup_tertua()) {
            (Some(info), Some(tertua)) => tertua != info.grup,
            _ => true,
        }
    }

    fn pindah_capture_layar_virtual(&mut self) -> bool {
        self.sesi.paksa_gdi();
        true
    }
}

pub struct Engine {
    sandbox: Sandbox,
    apps: BTreeMap<String, AllowApp>,
    /// Identitas target tiap aplikasi saat start. None = aplikasi
    /// belum ada/terbaca saat start: membukanya ditolak fail-closed
    /// (restart sesudah terpasang), mesin tetap hidup.
    pinned: BTreeMap<String, Option<PinIdentity>>,
    /// Kunci serial audit: rotasi/tulis tidak balapan antar-thread.
    audit_lock: Mutex<()>,
    /// Epoch berhenti: naik tiap preempt/reset. Rencana AI menangkap
    /// epoch awal dan berhenti bila berubah di tengah jalan.
    stop_epoch: std::sync::atomic::AtomicU64,
    stopped: Arc<Mutex<bool>>,
    /// Cermin atomik `stopped` untuk jalur inferensi abortable:
    /// planner/VLM memegang Arc ini dan membatalkan panggilan
    /// curl yang sedang jalan begitu Berhenti Darurat terpicu,
    /// tanpa perlu mengunci mutex engine. Selalu diubah
    /// bersamaan dengan `stopped` (preempt/stop/reset).
    stopped_atomic: Arc<std::sync::atomic::AtomicBool>,
    /// Gerbang serial: perintah tidak balapan satu sama lain.
    gate: Mutex<()>,
    notifications: Arc<Mutex<Vec<String>>>,
    launcher: Box<dyn Launcher>,
    desktop: Arc<dyn Desktop>,
    /// Sidik suara Bos: bila terdaftar, perintah suara wajib cocok.
    voice_guard: Mutex<VoiceGuard>,
    /// Receipt tiap aksi yang benar-benar terjadi (maks 50, undo).
    receipts: Mutex<ReceiptStack>,
    /// State konteks minimal untuk follow-up ulangi/batalkan/yang tadi.
    context: Mutex<ContextState>,
    next_receipt_id: Mutex<u64>,
    /// Aksi kebalikan untuk receipt yang bisa dibatalkan, beserta
    /// snapshot sesudah aksi asal, epoch, dan cap waktunya.
    undo_actions: Mutex<Vec<UndoEntry>>,
    /// Yang bisa diulangi: rencana loop terakhir atau aksi tunggal
    /// terakhir, dengan cap waktu dan epochnya. Izin tidak ikut
    /// tersimpan di sini.
    last_repeat: Mutex<Option<Repeatable>>,
    /// Nomor urut commit konteks: naik tiap aksi pemilik/komit
    /// langkah yang memperbarui rujukan "terakhir".
    commit_seq: Mutex<u64>,
    /// Urutan commit NON-pilot: hanya naik oleh perintah di
    /// luar klik pilot sendiri. Penanda sela tugas pilot;
    /// klik tugas/kompensasi tidak menggesernya.
    sela_seq: std::sync::atomic::AtomicU64,
    /// Penghitung audit repetitif yang di-coalesce supaya flood
    /// token tidak menggeser bukti kritis keluar dari log.
    audit_coalesce: Mutex<AuditCoalesce>,
    /// Event stop episode berhenti yang sedang berjalan sudah
    /// tercatat utuh: stop berikutnya yang tidak mengubah keadaan
    /// di-coalesce jadi ringkasan audit, aksinya tidak dibatasi.
    stop_audit_recorded: Mutex<bool>,
    /// Folder hanya-baca terdaftar operator (--allow-dir), ter-pin.
    allow_dirs: Mutex<BTreeMap<String, AllowDir>>,
    /// Berkas alias operator di luar sandbox (--alias-file).
    alias_file: Mutex<Option<PathBuf>>,
    aliases: Mutex<BTreeMap<String, String>>,
    /// Offset zona menit untuk jam/tanggal/alarm/briefing.
    tz_offset_minutes: Mutex<i32>,
    /// Timer/alarm/pengingat deklaratif aktif (notifikasi saja).
    reminders: Arc<Mutex<Vec<ReminderEntry>>>,
    next_reminder_id: Arc<Mutex<u64>>,
    reminders_load_error: Mutex<Option<String>>,
    /// Sinyal bangun thread pengingat: generasi naik + notify
    /// tiap pembatalan, supaya thread yang dibatalkan selesai
    /// seketika, bukan sesudah sisa tidur maks 30 detiknya.
    reminder_wake: ReminderWake,
    /// Jumlah thread pengingat yang masih hidup (dinaikkan
    /// sebelum spawn, diturunkan penjaga Drop di thread).
    reminder_threads_alive: Arc<std::sync::atomic::AtomicUsize>,
    /// Jangan ganggu: kedaluwarsa unix + token generasi thread.
    dnd_until: Arc<Mutex<Option<u64>>>,
    /// Satu worker kedaluwarsa DND per engine: aktivasi berulang
    /// tidak menumpuk thread tidur (DoS thread per aktivasi).
    dnd_worker: Arc<std::sync::atomic::AtomicBool>,
    dnd_token: Arc<std::sync::atomic::AtomicU64>,
    /// Snapshot keadaan jendela terakhir untuk state diff:
    /// (id, aplikasi, hash judul, fokus) + volume persen.
    last_state_snapshot: Mutex<Option<StateSnapshot>>,
    /// Label kandidat berkas dari daftar/cari folder terakhir.
    last_file_candidates: Mutex<Vec<String>>,
    last_reminder_id: Mutex<Option<u64>>,
    last_alias_removed: Mutex<Option<(String, String)>>,
    /// Mode privasi lokal (saklar pemilik, persisten di sandbox).
    privacy: Mutex<PrivacyState>,
    /// Ledger anggaran token estimasi per tugas bridge.
    token_ledger: Mutex<TokenLedger>,
    /// Memori berlapis lokal pemilik (sesi RAM + persisten sandbox).
    memory: Mutex<MemoryStore>,
    /// Daftar elemen bernomor terakhir (kontrak bridge/pemilik):
    /// nomor+token mengikat identitas+sidik jari lokal, tanpa
    /// koordinat. Gugur bersama berhenti/reset dan kedaluwarsa.
    numbered_elements: Mutex<Option<NumberedSnapshot>>,
    /// Cache pohon elemen 300 ms untuk daftar/bridge
    /// beruntun; aksi tidak pernah memakai cache ini.
    element_tree_cache: Mutex<Option<ElementTreeCache>>,
    /// Fasad gelombang besar (diagnostik/saran panel saja, tanpa
    /// gerbang apa pun): crop-zoom/router/DAG/Best-of-N/learn/
    /// semantik/interrupt/proaktif/MCP-A2A.
    wave: Mutex<WaveState>,
    /// Screenshot grayscale terakhir dari perintah tangkap layar
    /// eksplisit pemilik (RAM saja, segar <=60 detik): sumber
    /// kandidat visual/OCR grounding. Tidak pernah diambil
    /// otomatis, tidak disimpan, tidak dikirim ke bridge.
    last_screenshot_gray: Mutex<Option<(std::sync::Arc<crate::visual::GrayImage>, u64)>>,
    /// Fakta bi-temporal pemilik (persisten di sandbox).
    temporal: Mutex<crate::memory_temporal::TemporalMemory>,
    /// Sesi browser CDP loopback yang sedang tersambung.
    browser: Mutex<Option<crate::cdp::BrowserSession<crate::cdp::TcpWsTransport>>>,
    /// Antrian perintah ekstensi pendamping Chrome + laporan terakhirnya.
    ext_chrome: Mutex<(std::collections::VecDeque<String>, Option<String>)>,
    /// Konteks browser terisolasi latar (pilar fokus-bebas):
    /// tab latar berkonteks sendiri, tidak menyentuh tab
    /// pemilik. Satu sesi pada satu waktu.
    konteks_terisolasi: Mutex<Option<crate::cdp::KonteksTerisolasi<crate::cdp::TcpWsTransport>>>,
    /// Snapshot MCP terakhir untuk diff perintah snapshot mcp.
    mcp_snapshot: Mutex<Option<crate::mcp_transport::Snapshot>>,
    /// Server MCP transport (endpoint HUD /mcp + CLI stdio).
    mcp_server: Mutex<crate::mcp_transport::McpTransportServer<EngineMcpBackend>>,
    /// Observasi pencarian/DOM terakhir (data tak tepercaya
    /// berlabel taint, RAM saja, segar <=5 menit) untuk loop
    /// Observe->Think->Act replan berikutnya.
    observasi_terakhir: Mutex<Option<(crate::pilar::ObservasiTakTepercaya, u64)>>,
    /// State delapan lompatan fase 4: perekam Mode Ajari,
    /// mesin watcher lokal, jembatan barge-in replan.
    fase4: Mutex<Fase4State>,
    /// Tumpukan checkpoint transaksi (pilar transaksional):
    /// snapshot ringan sebelum tiap rencana/perintah mengubah
    /// keadaan, untuk "batalkan langkah terakhir".
    transaksi: Mutex<crate::transaksi::TumpukanTransaksi>,
    /// Vonis post-condition langkah rencana guru yang sedang
    /// berjalan (diisi driver loop, dibaca akhir rencana).
    vonis_langkah_rencana: Mutex<Vec<crate::transaksi::VonisPasca>>,
    /// Hasil konsolidasi memori idle terakhir + penjadwalnya.
    konsolidasi: Mutex<KeadaanKonsolidasi>,
    /// Cap ms perintah Bos terakhir: dasar deteksi idle.
    aktivitas_terakhir_ms: Mutex<u64>,
    /// Status Pilot Loop nyata untuk /pilot/status.
    pilot_status: Mutex<crate::pilot_runtime::StatusPilot>,
    /// Satu tugas pilot pada satu waktu.
    pilot_berjalan: std::sync::atomic::AtomicBool,
    /// Satu benchmark pilot nyata pada satu waktu.
    bench_pilot_berjalan: std::sync::atomic::AtomicBool,
    /// Klaim bersama capture/Ollama: pilot dan benchmark
    /// saling eksklusif, tidak berebut.
    capture_sibuk: std::sync::atomic::AtomicBool,
    /// Info grup checkpoint klik pilot yang sedang dieksekusi
    /// lewat perintah klik biasa (hanya selama klik itu).
    pilot_info_klik: Mutex<Option<crate::transaksi::InfoGrupCheckpoint>>,
    /// Penekan checkpoint klik kompensasi undo tugas.
    pilot_tanpa_checkpoint: std::sync::atomic::AtomicBool,
    /// Id tugas pilot berikutnya (grup checkpoint).
    tugas_pilot_berikut: std::sync::atomic::AtomicU64,
    /// Planner Otak AI/bridge benar-benar siap dipanggil
    /// (dipasang server dari keadaan guru): tafsir bank
    /// contoh berkeyakinan rendah naik ke planner, bukan
    /// final lokal. Mati = perilaku lokal lama (offline).
    planner_tersedia: std::sync::atomic::AtomicBool,
}

/// Keadaan konsolidasi memori idle yang hidup selama engine
/// berjalan (butir + graf dimuat dari sandbox saat start).
#[derive(Default)]
pub struct KeadaanKonsolidasi {
    pub butir: Vec<crate::konsolidasi::ButirKonsolidasi>,
    pub graf: crate::konsolidasi::GrafKebiasaan,
    pub penjadwal: crate::konsolidasi::PenjadwalIdle,
    pub terakhir_ringkasan: Option<String>,
    /// Kunci memori yang ditulis konsolidasi sendiri: hanya
    /// kunci ini yang boleh diperbarui putaran berikutnya;
    /// titipan Bos tidak pernah ditimpa.
    pub kunci_turunan: Vec<String>,
}

/// State fase 4 yang hidup selama engine berjalan.
pub struct Fase4State {
    pub perekam: crate::fase4::PerekamAjari,
    pub watchers: crate::fase4::MesinWatcher,
    pub barge: crate::fase4::BargeIn,
}

impl Default for Fase4State {
    fn default() -> Self {
        Self {
            perekam: crate::fase4::PerekamAjari::new(),
            watchers: crate::fase4::MesinWatcher::default(),
            barge: crate::fase4::BargeIn::new(),
        }
    }
}

/// Hasil kanonikalisasi aksi watcher otonom: teks bebas watcher
/// diterjemahkan resolver lokal (perintah persis katalog,
/// alias terdaftar, majemuk, pola/otak lokal + aturan belajar)
/// menjadi langkah konkret yang masing-masing ter-parse persis
/// sebagai `Action`, lalu risiko dinilai pada Action hasil
/// resolusi itu — bukan pada kata-kata mentahnya. Sinonim
/// seperti "tutup laptop", "nyalakan ulang laptop",
/// "matikan pc", "poweroff", "reboot", "tuliskan halo", dan
/// "tekan ctrl+w" karena itu teresolusi ke shutdown/restart/
/// ketik/tekan yang berisiko dan tidak pernah dieksekusi
/// otonom. Yang tidak teresolusi tidak dijalankan sama sekali:
/// watcher hanya menjadi notifikasi aman untuk Bos. Ini pagar
/// aksi otonom bukan-Bos; perintah langsung Bos tetap langsung
/// jalan tanpa izin seperti biasa.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ResolusiWatcher {
    /// Langkah konkret ter-parse persis (kosong bila tidak
    /// teresolusi atau hanya jawaban/notifikasi).
    pub langkah: Vec<String>,
    /// Jenis Action tiap langkah, sejajar `langkah`.
    pub jenis: Vec<&'static str>,
    /// Semua langkah teresolusi ke Action konkret.
    pub teresolusi: bool,
    /// Ada langkah berisiko/permanen untuk eksekusi otonom.
    pub berisiko: bool,
    /// Alasan stabil untuk kabar/audit (tanpa isi aksi mentah
    /// selain jenisnya).
    pub alasan: String,
}

impl ResolusiWatcher {
    /// Boleh dieksekusi watcher otonom sekarang juga.
    pub fn boleh_jalan_otonom(&self) -> bool {
        self.teresolusi && !self.berisiko && !self.langkah.is_empty()
    }
}

/// Risiko eksekusi otonom satu Action hasil resolusi:
/// klasifikasi katalog BERISIKO, ditambah aksi yang kelas
/// pemiliknya sepele tetapi tidak boleh terjadi tanpa Bos
/// hadir (berhenti/reset, kunci layar, saklar privasi,
/// memori/alias pemilik, injeksi gerak/gulir kursor).
fn aksi_berisiko_otonom(action: &Action) -> bool {
    if classify_action(action) == Classification::Risky {
        return true;
    }
    match action {
        Action::Stop | Action::Reset | Action::MoveMouse { .. } | Action::ScrollMouse { .. } => {
            true
        }
        Action::Daily(daily) => {
            daily.is_risky()
                || daily.is_privacy_toggle()
                || daily.is_memory()
                || matches!(
                    daily,
                    DailyAction::LockScreen
                        | DailyAction::AliasList
                        | DailyAction::PrivacyStatus
                        | DailyAction::Shutdown
                        | DailyAction::Restart
                )
        }
        _ => false,
    }
}

/// Satu timer/alarm/pengingat deklaratif: hanya notifikasi lokal
/// saat jatuh tempo, tidak pernah menyimpan perintah eksekusi.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ReminderEntry {
    pub id: u64,
    pub kind: ReminderKind,
    pub label: String,
    pub due_unix: u64,
}

/// Sinyal bangun bersama thread pengingat: generasi yang naik
/// tiap pembatalan + Condvar. Thread menunggu dengan
/// `wait_timeout` sampai generasi berubah atau batas tidurnya
/// habis, lalu memeriksa ulang masih-aktif/jatuh-tempo; tidak
/// ada busy-loop dan tidak ada tidur buta 30 detik sesudah
/// dibatalkan.
type ReminderWake = Arc<(Mutex<u64>, Condvar)>;

fn reminder_wake_generation(wake: &ReminderWake) -> u64 {
    *wake.0.lock().unwrap_or_else(|e| e.into_inner())
}

/// Bangunkan semua thread pengingat (sesudah satu dibatalkan;
/// yang lain memeriksa ulang dan tidur lagi).
fn reminder_wake_notify(wake: &ReminderWake) {
    {
        let mut generation = wake.0.lock().unwrap_or_else(|e| e.into_inner());
        *generation = generation.wrapping_add(1);
    }
    wake.1.notify_all();
}

/// Tunggu sampai generasi berbeda dari `seen` atau `timeout`
/// habis; kembalikan generasi terakhir. Bangun semu (spurious)
/// dan notify untuk pengingat lain tidak mengakhiri tunggu
/// sebelum waktunya kecuali generasinya memang berubah, dan
/// pemanggil selalu memeriksa ulang keadaan sesudahnya.
fn reminder_wait(wake: &ReminderWake, seen: u64, timeout: std::time::Duration) -> u64 {
    let deadline = std::time::Instant::now() + timeout;
    let mut generation = wake.0.lock().unwrap_or_else(|e| e.into_inner());
    while *generation == seen {
        let remaining = deadline.saturating_duration_since(std::time::Instant::now());
        if remaining.is_zero() {
            break;
        }
        let (guard, _) = wake
            .1
            .wait_timeout(generation, remaining)
            .unwrap_or_else(|e| e.into_inner());
        generation = guard;
    }
    *generation
}

/// Penurun penghitung thread pengingat hidup saat thread selesai
/// lewat jalur apa pun (jatuh tempo, dibatalkan, panik).
struct ReminderThreadGuard(Arc<std::sync::atomic::AtomicUsize>);

impl Drop for ReminderThreadGuard {
    fn drop(&mut self) {
        self.0.fetch_sub(1, std::sync::atomic::Ordering::SeqCst);
    }
}

/// Snapshot state diff: (id, aplikasi, hash judul, fokus) + volume.
type StateSnapshot = (Vec<(String, String, String, bool)>, Option<u16>);

/// Satu entri undo: aksi kebalikan untuk satu receipt.
#[derive(Debug, Clone)]
struct UndoEntry {
    receipt_id: u64,
    inverse: Action,
    snapshot: Option<String>,
    epoch: u64,
    at_ms: u64,
}

/// Keadaan coalesce audit repetitif dalam jendela satu menit.
#[derive(Default)]
struct AuditCoalesce {
    window_start_ms: u64,
    written: Vec<(String, u32)>,
    suppressed: Vec<(String, u64)>,
    suppressed_total: u64,
    first_suppressed_ms: u64,
}

// Pencatatan receipt selama loop observasi dimatikan hanya di
// thread yang menjalankan loop itu: perintah pemilik di thread
// lain tetap tercatat, dan flag tidak bisa bocor ke thread lain.
thread_local! {
    static SUPPRESS_RECEIPT: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
    /// Eksekusi undo tidak menciptakan entri undo baru (redo diam-diam).
    static SUPPRESS_UNDO_ENTRY: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
    /// Kandidat dari langkah rencana AI bermaksud Info, bukan
    /// maksud tindak lanjut pemilik.
    static CANDIDATE_INFO_ONLY: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
    /// Pemilihan kandidat mempertahankan daftar/tawaran supaya
    /// "yang berikutnya" tetap merujuk daftar yang sama.
    static PRESERVE_CANDIDATES: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
    /// Ekspansi alias tidak boleh mengembang lagi (tanpa rantai).
    static ALIAS_EXPANDED: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
}

fn flag_get(flag: &'static std::thread::LocalKey<std::cell::Cell<bool>>) -> bool {
    flag.with(|cell| cell.get())
}

fn flag_set(flag: &'static std::thread::LocalKey<std::cell::Cell<bool>>, value: bool) -> bool {
    flag.with(|cell| cell.replace(value))
}

/// Penjaga flag thread-local: nilai lama dipulihkan saat lepas,
/// termasuk bila jalur di dalamnya kembali lebih awal.
struct FlagGuard {
    flag: &'static std::thread::LocalKey<std::cell::Cell<bool>>,
    previous: bool,
}

impl FlagGuard {
    fn set(flag: &'static std::thread::LocalKey<std::cell::Cell<bool>>, value: bool) -> Self {
        FlagGuard {
            flag,
            previous: flag_set(flag, value),
        }
    }
}

impl Drop for FlagGuard {
    fn drop(&mut self) {
        flag_set(self.flag, self.previous);
    }
}

#[derive(Debug, Clone)]
enum RepeatKind {
    Plan(Vec<String>),
    Single(Action),
}

/// Rujukan "ulangi" dengan umur dan epochnya sendiri: kedaluwarsa
/// 5 menit dan gugur oleh berhenti/reset seperti rujukan lain.
#[derive(Debug, Clone)]
struct Repeatable {
    kind: RepeatKind,
    at_ms: u64,
    epoch: u64,
    /// Run asal ter-taint: ulangi mulai ter-taint, tidak bersih.
    tainted: bool,
    /// Hash gabungan keadaan sesudah aksi/rencana asal. Ulangi
    /// langkah sepele hanya jalan bila keadaan sekarang masih
    /// sama persis dan terverifikasi; `None` berarti tidak
    /// terverifikasi, bukan sama.
    snapshot: Option<String>,
}

/// Berkas profil sidik suara di sandbox (privat, bukan perintah).
pub const VOICEPRINT_FILE: &str = ".semar-voiceprint";

fn load_voice_guard(sandbox: &Sandbox) -> VoiceGuard {
    use std::io::Read;
    let path = sandbox.root().join(VOICEPRINT_FILE);
    // Buka tanpa mengikuti symlink, tanpa blokir FIFO, baca terbatas
    // dari handle yang sama yang diperiksa metadata-nya.
    let mut options = OpenOptions::new();
    options.read(true);
    #[cfg(unix)]
    {
        use crate::sandbox::oflags::{NOFOLLOW, NONBLOCK};
        use std::os::unix::fs::OpenOptionsExt;
        options.custom_flags(NOFOLLOW | NONBLOCK);
    }
    let mut file = match options.open(&path) {
        Ok(file) => file,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return VoiceGuard::new(None),
        Err(_) => return VoiceGuard::broken(),
    };
    let meta = match file.metadata() {
        Ok(meta) => meta,
        Err(_) => return VoiceGuard::broken(),
    };
    if !meta.is_file() || meta.len() > 4096 {
        return VoiceGuard::broken();
    }
    #[cfg(unix)]
    {
        use std::os::unix::fs::MetadataExt;
        if meta.nlink() > 1 {
            return VoiceGuard::broken();
        }
    }
    #[cfg(windows)]
    if crate::sandbox::reject_hardlink(&file).is_err() {
        return VoiceGuard::broken();
    }
    let mut buf = Vec::new();
    if Read::by_ref(&mut file)
        .take(4097)
        .read_to_end(&mut buf)
        .is_err()
        || buf.len() > 4096
    {
        return VoiceGuard::broken();
    }
    String::from_utf8(buf)
        .ok()
        .and_then(|text| VoiceProfile::deserialize(&text).ok())
        .map_or_else(VoiceGuard::broken, |p| VoiceGuard::new(Some(p)))
}

fn now_ms() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_millis() as u64)
        .unwrap_or(0)
}

/// Berkas pengingat persisten di sandbox (privat, bukan perintah).
/// Ringkasan judul jendela untuk ikatan target/state diff:
/// hash, bukan judul mentah, yang masuk canonical/audit.
fn title_digest(title: &str) -> String {
    crate::sha256::sha256_hex(title.as_bytes())[..16].to_string()
}

fn window_bound(window: &crate::desktop_state::WindowSnapshot) -> WindowBound {
    WindowBound {
        app: window.app.clone(),
        window_id: window.id.clone(),
        title: window.title.clone(),
        title_hash: title_digest(&window.title),
    }
}

/// URL hanya bila benar-benar terbaca di judul jendela. Bilah
/// alamat tidak pernah dipanen (tanpa Ctrl+L/Ctrl+C).
fn extract_url_from_title(title: &str) -> Option<String> {
    for token in title.split_whitespace() {
        let cleaned = token.trim_matches(|c: char| {
            matches!(
                c,
                '"' | '\'' | '(' | ')' | '[' | ']' | '<' | '>' | ',' | ';'
            )
        });
        if cleaned.starts_with("https://") {
            return Some(cleaned.trim_end_matches('.').to_string());
        }
    }
    None
}

fn sanitize_title(title: &str) -> String {
    title
        .chars()
        .filter(|c| !c.is_control())
        .take(120)
        .collect()
}

pub const REMINDERS_FILE: &str = ".semar-reminders";

/// Berkas mode privasi persisten di sandbox (privat, bukan perintah).
pub const PRIVACY_FILE: &str = ".semar-privasi";

/// Penanda epoch privasi tertinggi yang pernah diterbitkan
/// (high-water mark) di sandbox. Bertahan sesudah rotasi audit
/// membuang baris privacy_mode lama dan sesudah berkas privasi
/// hilang, jadi rollback ke epoch lama tetap terdeteksi.
/// Berkas internal .semar-* tidak bisa diakses lewat perintah.
pub const PRIVACY_EPOCH_FILE: &str = ".semar-privasi-epoch";

/// Batas pindai satu segmen audit saat mencari epoch privasi
/// terbesar. Rotasi berjalan pada 1.000.000 byte, jadi batas
/// ini memberi ruang baris terakhir yang melampaui ambang;
/// segmen yang jauh lebih besar tidak bisa diverifikasi dan
/// diambil fail-closed, bukan dianggap epoch 0.
const MAX_AUDIT_SEGMENT_SCAN_BYTES: u64 = 2 * 1024 * 1024;

/// Buka berkas internal kecil tanpa mengikuti symlink dan tanpa
/// blokir FIFO; metadata dan isi dinilai dari handle yang sama
/// (tanpa jendela tukar). Mengembalikan isi, atau penanda
/// hilang/rusak yang dibedakan pemanggil.
enum SmallStateFile {
    Missing,
    Broken,
    Content(String),
}

fn read_small_state_file(path: &Path, max_bytes: u64) -> SmallStateFile {
    use std::io::Read;
    let mut options = OpenOptions::new();
    options.read(true);
    #[cfg(unix)]
    {
        use crate::sandbox::oflags::{NOFOLLOW, NONBLOCK};
        use std::os::unix::fs::OpenOptionsExt;
        options.custom_flags(NOFOLLOW | NONBLOCK);
    }
    #[cfg(windows)]
    {
        use std::os::windows::fs::OpenOptionsExt;
        options.custom_flags(0x0020_0000); // FILE_FLAG_OPEN_REPARSE_POINT
    }
    let mut file = match options.open(path) {
        Ok(file) => file,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return SmallStateFile::Missing,
        Err(_) => return SmallStateFile::Broken,
    };
    let meta = match file.metadata() {
        Ok(meta) => meta,
        Err(_) => return SmallStateFile::Broken,
    };
    if !meta.is_file() || meta.len() > max_bytes {
        return SmallStateFile::Broken;
    }
    #[cfg(unix)]
    {
        use std::os::unix::fs::MetadataExt;
        if meta.nlink() > 1 {
            return SmallStateFile::Broken;
        }
    }
    #[cfg(windows)]
    if crate::sandbox::reject_hardlink(&file).is_err() {
        return SmallStateFile::Broken;
    }
    let mut buf = Vec::new();
    if Read::by_ref(&mut file)
        .take(max_bytes + 1)
        .read_to_end(&mut buf)
        .is_err()
        || buf.len() as u64 > max_bytes
    {
        return SmallStateFile::Broken;
    }
    match String::from_utf8(buf) {
        Ok(text) => SmallStateFile::Content(text),
        Err(_) => SmallStateFile::Broken,
    }
}

/// Penanda epoch tertinggi persisten: epoch + keadaan saklar
/// pada epoch itu ("<epoch> nyala|mati"). Format lama hanya
/// epoch tetap dibaca (keadaan tak diketahui). Penanda rusak
/// yang angka awalnya terbaca ("100 rusak") tetap menyumbang
/// jangkar epoch itu: pemulihan tidak pernah menurunkannya.
struct PrivacyMarker {
    anchor: u64,
    on: Option<bool>,
    verifiable: bool,
    present: bool,
}

fn parse_privacy_marker_text(text: &str) -> PrivacyMarker {
    let mut parts = text.split_whitespace();
    let first = parts.next();
    let second = parts.next();
    let third = parts.next();
    let epoch = first.and_then(|part| part.parse::<u64>().ok());
    match (epoch, second, third) {
        (Some(epoch), None, None) if epoch < u64::MAX => PrivacyMarker {
            anchor: epoch,
            on: None,
            verifiable: true,
            present: true,
        },
        (Some(epoch), Some(state), None) if epoch < u64::MAX => match state {
            "nyala" | "mati" => PrivacyMarker {
                anchor: epoch,
                on: Some(state == "nyala"),
                verifiable: true,
                present: true,
            },
            _ => PrivacyMarker {
                anchor: epoch,
                on: None,
                verifiable: false,
                present: true,
            },
        },
        (Some(epoch), _, _) => PrivacyMarker {
            anchor: epoch,
            on: None,
            verifiable: false,
            present: true,
        },
        _ => PrivacyMarker {
            anchor: 0,
            on: None,
            verifiable: false,
            present: true,
        },
    }
}

fn privacy_epoch_marker(sandbox: &Sandbox) -> PrivacyMarker {
    match read_small_state_file(&sandbox.root().join(PRIVACY_EPOCH_FILE), 128) {
        // Hilang = keadaan sebelum penanda ada; jangkar audit
        // tetap dinilai.
        SmallStateFile::Missing => PrivacyMarker {
            anchor: 0,
            on: None,
            verifiable: true,
            present: false,
        },
        SmallStateFile::Broken => PrivacyMarker {
            anchor: 0,
            on: None,
            verifiable: false,
            present: true,
        },
        SmallStateFile::Content(text) => parse_privacy_marker_text(&text),
    }
}

/// Jangkar audit: epoch terbesar + keadaan pada epoch itu.
/// `verifiable` false bila ada segmen/baris yang tidak bisa
/// dinilai; `anchor` tetap epoch terbesar yang terbaca.
struct PrivacyAuditAnchor {
    anchor: u64,
    on: Option<bool>,
    verifiable: bool,
}

/// Muat mode privasi. Berkas belum ada = mati epoch 0, kecuali
/// jangkar (audit + penanda epoch tertinggi) mengingat epoch
/// lebih baru: restore/rollback parsial, bukan keadaan sah.
/// Berkas ada tetapi rusak/bukan berkas biasa, jangkar tidak
/// bisa diverifikasi, epoch berkas mundur dari jangkar, atau
/// keadaan berkas bertentangan dengan penanda/audit pada epoch
/// yang sama = paling restriktif (nyala), tidak ditebak mati:
/// restart tidak boleh diam-diam membuka egress yang pemilik
/// tutup. Satu pengecualian pemulihan: audit tak terverifikasi
/// (segmen raksasa/baris rusak) tetapi penanda dan berkas
/// sepakat persis epoch+keadaan hasil simpan pemilik terakhir,
/// keadaan itu diterima; membalik berkas saja tertangkap
/// ketidaksepakatan penanda. Keadaan rusak membawa epoch
/// jangkar supaya pemulihan pemilik melampauinya.
fn load_privacy_state(sandbox: &Sandbox) -> PrivacyState {
    let audit = privacy_audit_epoch(sandbox);
    let marker = privacy_epoch_marker(sandbox);
    let anchor = audit.anchor.max(marker.anchor);
    let anchor_unverifiable = !audit.verifiable || !marker.verifiable;
    let broken = || PrivacyState::broken_at(anchor);

    let text = match read_small_state_file(&sandbox.root().join(PRIVACY_FILE), 128) {
        SmallStateFile::Missing => {
            return if anchor > 0 || anchor_unverifiable {
                broken()
            } else {
                // Instalasi baru: privasi egress MATI supaya
                // perintah eksplisit Bos tidak pernah ditolak
                // (aturan tanpa BLOCK); panel tampil privasi
                // lokal ON + audio cloud OFF sebagai bawaan UI
                // sampai status backend sinkron. Default ON di
                // engine terbukti memblokir URL/guru eksplisit
                // Bos (115 tes, termasuk tanpa_blok/tidak_menolak).
                PrivacyState {
                    on: false,
                    epoch: 0,
                    broken: false,
                }
            };
        }
        SmallStateFile::Broken => return broken(),
        SmallStateFile::Content(text) => text,
    };
    let mut parts = text.split_whitespace();
    let parsed = match (parts.next(), parts.next(), parts.next()) {
        (Some("nyala"), Some(epoch), None) => epoch
            .parse::<u64>()
            .ok()
            .filter(|epoch| *epoch < u64::MAX)
            .map(|epoch| PrivacyState {
                on: true,
                epoch,
                broken: false,
            }),
        (Some("mati"), Some(epoch), None) => epoch
            .parse::<u64>()
            .ok()
            .filter(|epoch| *epoch < u64::MAX)
            .map(|epoch| PrivacyState {
                on: false,
                epoch,
                broken: false,
            }),
        _ => None,
    };
    let Some(state) = parsed else {
        return broken();
    };
    // Jangkar anti-rollback: epoch berkas yang mundur dari epoch
    // terbesar yang pernah diaudit/diterbitkan (restore cadangan
    // lama, salinan parsial, rotasi audit yang membuang baris
    // lama) adalah keadaan rusak paling restriktif, bukan
    // "mati" yang sah. Semua jangkar yang ikut di-rollback
    // bersama berkas tidak terdeteksi dari sini; itu residu
    // yang dinyatakan.
    if state.epoch < anchor {
        return PrivacyState::broken_at(anchor);
    }
    // Keadaan pada epoch yang sama wajib sepakat dengan penanda
    // dan audit: berkas yang dibalik diam-diam pada epoch sama
    // tertangkap walau epoch-nya tidak mundur.
    let marker_agrees = marker.present
        && marker.verifiable
        && marker.anchor == state.epoch
        && marker.on == Some(state.on);
    let marker_conflicts =
        marker.anchor == state.epoch && marker.on.is_some_and(|on| on != state.on);
    let audit_conflicts = audit.anchor == state.epoch && audit.on.is_some_and(|on| on != state.on);
    if marker_conflicts || audit_conflicts {
        return PrivacyState::broken_at(anchor.max(state.epoch));
    }
    if anchor_unverifiable && !marker_agrees {
        return PrivacyState::broken_at(anchor.max(state.epoch));
    }
    // Migrasi/penyembuhan penanda: keadaan sah yang epoch-nya
    // melampaui penanda (instalasi lama, crash di antara simpan)
    // menaikkan penanda sekarang juga; gagal tulis tidak
    // mengubah keadaan sah ini.
    if marker.anchor < state.epoch {
        let _ = save_privacy_epoch_high_water(sandbox.root(), state.epoch, state.on);
    }
    state
}

/// Epoch privasi terbesar pada audit (segmen berjalan + rotasi),
/// dipindai utuh per segmen sampai batas wajar di atas ambang
/// rotasi, bukan hanya ekornya: baris epoch yang terdorong
/// banjir baris lain tetap jadi jangkar. Segmen hilang dilewati
/// (rotasi normal bukan rollback). Segmen ada tetapi tidak bisa
/// dibuka/dibaca, bukan berkas biasa, hardlink, melebihi batas
/// pindai, atau baris privacy_mode tanpa epoch/on yang terbaca
/// = tak terverifikasi (pemanggil fail-closed), bukan epoch 0.
fn privacy_audit_epoch(sandbox: &Sandbox) -> PrivacyAuditAnchor {
    use std::io::Read;
    let base = sandbox.audit_path();
    let mut paths = vec![base.clone()];
    for segment in 1..=3 {
        paths.push(base.with_extension(format!("log.{segment}")));
    }
    let mut best = 0u64;
    let mut best_on: Option<bool> = None;
    let mut verifiable = true;
    for path in paths {
        // Tanpa mengikuti symlink dan tanpa blokir FIFO: segmen
        // audit yang diganti FIFO tidak membekukan startup.
        let mut options = OpenOptions::new();
        options.read(true);
        #[cfg(unix)]
        {
            use crate::sandbox::oflags::{NOFOLLOW, NONBLOCK};
            use std::os::unix::fs::OpenOptionsExt;
            options.custom_flags(NOFOLLOW | NONBLOCK);
        }
        #[cfg(windows)]
        {
            use std::os::windows::fs::OpenOptionsExt;
            options.custom_flags(0x0020_0000);
        }
        let mut file = match options.open(&path) {
            Ok(file) => file,
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => continue,
            Err(_) => {
                verifiable = false;
                continue;
            }
        };
        let meta = match file.metadata() {
            Ok(meta) => meta,
            Err(_) => {
                verifiable = false;
                continue;
            }
        };
        if !meta.is_file() || meta.len() > MAX_AUDIT_SEGMENT_SCAN_BYTES {
            verifiable = false;
            continue;
        }
        #[cfg(unix)]
        {
            use std::os::unix::fs::MetadataExt;
            if meta.nlink() > 1 {
                verifiable = false;
                continue;
            }
        }
        #[cfg(windows)]
        if crate::sandbox::reject_hardlink(&file).is_err() {
            verifiable = false;
            continue;
        }
        let mut buf = Vec::new();
        if Read::by_ref(&mut file)
            .take(MAX_AUDIT_SEGMENT_SCAN_BYTES + 1)
            .read_to_end(&mut buf)
            .is_err()
            || buf.len() as u64 > MAX_AUDIT_SEGMENT_SCAN_BYTES
        {
            verifiable = false;
            continue;
        }
        let text = String::from_utf8_lossy(&buf);
        for line in text.lines() {
            if !line.contains("event=privacy_mode") {
                continue;
            }
            let epoch = line.split("epoch=").nth(1).and_then(|rest| {
                let digits: String = rest.chars().take_while(|c| c.is_ascii_digit()).collect();
                if digits.is_empty() {
                    None
                } else {
                    digits.parse::<u64>().ok()
                }
            });
            let on = if line.contains("on=1") {
                Some(true)
            } else if line.contains("on=0") {
                Some(false)
            } else {
                None
            };
            match (epoch, on) {
                (Some(epoch), Some(on)) => {
                    if epoch > best {
                        best = epoch;
                        best_on = Some(on);
                    } else if epoch == best && best_on.is_some_and(|known| known != on) {
                        verifiable = false;
                    }
                }
                _ => verifiable = false,
            }
        }
    }
    PrivacyAuditAnchor {
        anchor: best,
        on: best_on,
        verifiable,
    }
}

/// Simpan berkas keadaan kecil atomik (tmp unik + rename).
/// Isi tmp di-fsync sebelum rename dan direktori sesudahnya
/// (Unix) supaya crash tidak mengembalikan keadaan lama
/// diam-diam. Tujuan symlink/bukan berkas biasa/hardlink
/// ditolak.
fn save_small_state_file(
    root: &Path,
    file_name: &str,
    tmp_prefix: &str,
    text: &str,
) -> Result<(), String> {
    let path = root.join(file_name);
    if let Ok(meta) = std::fs::symlink_metadata(&path) {
        if meta.file_type().is_symlink() || !meta.is_file() {
            return Err(format!("berkas {file_name} bukan berkas biasa, ditolak"));
        }
        #[cfg(unix)]
        {
            use std::os::unix::fs::MetadataExt;
            if meta.nlink() > 1 {
                return Err(format!("berkas {file_name} hardlink, ditolak"));
            }
        }
    }
    static SAVE_SEQ: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);
    // Tmp dibuat create_new 0600; nama yang sudah ada (sisa crash
    // atau tanam symlink) tidak pernah dibuka/diikuti, dicoba
    // nama berikutnya.
    let mut tmp = PathBuf::new();
    let mut write_result: Result<(), std::io::Error> =
        Err(std::io::Error::from(std::io::ErrorKind::AlreadyExists));
    for _ in 0..16 {
        let seq = SAVE_SEQ.fetch_add(1, std::sync::atomic::Ordering::SeqCst);
        tmp = root.join(format!("{tmp_prefix}.tmp-{}-{seq}", std::process::id()));
        let mut options = OpenOptions::new();
        options.write(true).create_new(true);
        #[cfg(unix)]
        {
            use std::os::unix::fs::OpenOptionsExt;
            options.mode(0o600);
        }
        match options.open(&tmp) {
            Ok(mut file) => {
                write_result = file
                    .write_all(text.as_bytes())
                    .and_then(|()| file.sync_all());
                break;
            }
            Err(e) if e.kind() == std::io::ErrorKind::AlreadyExists => {
                write_result = Err(e);
                continue;
            }
            Err(e) => {
                write_result = Err(e);
                break;
            }
        }
    }
    if let Err(e) = write_result {
        let _ = std::fs::remove_file(&tmp);
        return Err(format!("{file_name} tidak bisa disimpan: {e}"));
    }
    // Cek ulang tepat sebelum rename: target yang berubah jadi
    // symlink/bukan berkas biasa sejak cek pertama ditolak,
    // tmp dibersihkan, target tidak disentuh.
    if let Ok(meta) = std::fs::symlink_metadata(&path) {
        if meta.file_type().is_symlink() || !meta.is_file() {
            let _ = std::fs::remove_file(&tmp);
            return Err(format!("berkas {file_name} bukan berkas biasa, ditolak"));
        }
    }
    std::fs::rename(&tmp, &path).map_err(|e| {
        let _ = std::fs::remove_file(&tmp);
        format!("{file_name} tidak bisa disimpan: {e}")
    })?;
    #[cfg(unix)]
    if let Ok(dir) = std::fs::File::open(root) {
        let _ = dir.sync_all();
    }
    Ok(())
}

/// Naikkan penanda epoch tertinggi beserta keadaannya;
/// penanda tidak pernah diturunkan, termasuk penanda rusak
/// yang angka awalnya terbaca. Penanda rusak ditimpa hanya
/// lewat jalur simpan pemilik ini (pemulihan saklar) dengan
/// epoch yang melampaui jangkarnya, bukan diam-diam saat muat.
fn save_privacy_epoch_high_water(root: &Path, epoch: u64, on: bool) -> Result<(), String> {
    if let SmallStateFile::Content(text) =
        read_small_state_file(&root.join(PRIVACY_EPOCH_FILE), 128)
    {
        let existing = parse_privacy_marker_text(&text);
        if existing.anchor > epoch {
            return Err(format!(
                "penanda epoch privasi {} tidak bisa diturunkan ke {epoch}",
                existing.anchor
            ));
        }
        if existing.anchor == epoch {
            if existing.verifiable && existing.on == Some(on) {
                return Ok(());
            }
            if existing.on.is_some_and(|known| known != on) {
                return Err("penanda epoch privasi bertentangan pada epoch yang sama".to_string());
            }
        }
    }
    save_small_state_file(
        root,
        PRIVACY_EPOCH_FILE,
        ".semar-privasi-epoch",
        &format!("{epoch} {}\n", if on { "nyala" } else { "mati" }),
    )
}

/// Simpan mode privasi atomik. Penanda epoch tertinggi ditulis
/// lebih dulu: crash di antara keduanya meninggalkan epoch
/// berkas di bawah penanda, yang saat restart diambil
/// restriktif, bukan membuka egress diam-diam.
fn save_privacy_state(root: &Path, state: PrivacyState) -> Result<(), String> {
    save_privacy_epoch_high_water(root, state.epoch, state.on)?;
    let text = format!(
        "{} {}\n",
        if state.on { "nyala" } else { "mati" },
        state.epoch
    );
    save_small_state_file(root, PRIVACY_FILE, ".semar-privasi", &text)
}

/// Offset zona terdeteksi sekali dari jam sistem (`date +%z`
/// program tetap absolut). Gagal terdeteksi: WIB +07:00 dinyatakan
/// sebagai bawaan dan bisa ditimpa --tz-offset operator.
fn detect_tz_offset_minutes() -> i32 {
    static OFFSET: std::sync::OnceLock<i32> = std::sync::OnceLock::new();
    *OFFSET.get_or_init(|| {
        for program in ["/bin/date", "/usr/bin/date"] {
            let mut cmd = Command::new(program);
            terapkan_env_anak_aman(&mut cmd);
            if let Ok(output) = cmd.arg("+%z").output() {
                if output.status.success() {
                    let text = String::from_utf8_lossy(&output.stdout);
                    let text = text.trim();
                    let bytes = text.as_bytes();
                    if bytes.len() == 5 && (bytes[0] == b'+' || bytes[0] == b'-') {
                        if let (Ok(hours), Ok(minutes)) =
                            (text[1..3].parse::<i32>(), text[3..5].parse::<i32>())
                        {
                            let total = hours * 60 + minutes;
                            return if bytes[0] == b'-' { -total } else { total };
                        }
                    }
                }
            }
        }
        420
    })
}

fn escape_reminder_label(label: &str) -> String {
    label
        .replace('\\', "\\\\")
        .replace('\t', "\\t")
        .replace('\n', "\\n")
        .replace('\r', "\\r")
}

fn unescape_reminder_label(raw: &str) -> Option<String> {
    let mut out = String::new();
    let mut chars = raw.chars();
    while let Some(c) = chars.next() {
        if c == '\\' {
            match chars.next()? {
                '\\' => out.push('\\'),
                't' => out.push('\t'),
                'n' => out.push('\n'),
                'r' => out.push('\r'),
                _ => return None,
            }
        } else {
            out.push(c);
        }
    }
    Some(out)
}

/// Simpan daftar pengingat atomik-ish di sandbox (0600 Unix).
/// Format tangan terbatas: baris `next_id=N` lalu
/// `id<TAB>jenis<TAB>jatuh_tempo_unix<TAB>label-ter-escape`.
/// Hanya label notifikasi yang disimpan, tidak pernah perintah.
fn save_reminders_file(
    root: &Path,
    reminders: &[ReminderEntry],
    next_id: u64,
) -> Result<(), String> {
    let mut text = format!("next_id={next_id}\n");
    for entry in reminders {
        text.push_str(&format!(
            "{}\t{}\t{}\t{}\n",
            entry.id,
            entry.kind.key(),
            entry.due_unix,
            escape_reminder_label(&entry.label)
        ));
    }
    let path = root.join(REMINDERS_FILE);
    if let Ok(meta) = std::fs::symlink_metadata(&path) {
        if meta.file_type().is_symlink() || !meta.is_file() {
            return Err("berkas pengingat bukan berkas biasa, ditolak".to_string());
        }
    }
    // Nama tmp unik per panggilan: thread jatuh tempo dan perintah
    // pemilik bisa menyimpan bersamaan tanpa saling menimpa tmp.
    static SAVE_SEQ: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);
    let seq = SAVE_SEQ.fetch_add(1, std::sync::atomic::Ordering::SeqCst);
    let tmp = root.join(format!(".semar-reminders.tmp-{}-{seq}", std::process::id()));
    match std::fs::remove_file(&tmp) {
        Ok(()) => {}
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => {}
        Err(e) => return Err(format!("pengingat tidak bisa disimpan: {e}")),
    }
    let mut options = OpenOptions::new();
    options.write(true).create_new(true);
    #[cfg(unix)]
    {
        use std::os::unix::fs::OpenOptionsExt;
        options.mode(0o600);
    }
    options
        .open(&tmp)
        .and_then(|mut file| file.write_all(text.as_bytes()))
        .map_err(|e| format!("pengingat tidak bisa disimpan: {e}"))?;
    std::fs::rename(&tmp, &path).map_err(|e| {
        let _ = std::fs::remove_file(&tmp);
        format!("pengingat tidak bisa disimpan: {e}")
    })
}

/// Muat pengingat persisten. Yang sudah jatuh tempo saat SEMAR
/// berhenti/sleep menjadi notifikasi terlewat yang jujur dan
/// dibuang dari daftar; berkas rusak tidak ditebak isinya.
fn load_reminders(
    sandbox: &Sandbox,
    notifications: &Arc<Mutex<Vec<String>>>,
) -> (Vec<ReminderEntry>, u64, Option<String>) {
    let path = sandbox.root().join(REMINDERS_FILE);
    let text = match read_small_state_file(&path, 64 * 1024) {
        SmallStateFile::Missing => return (Vec::new(), 1, None),
        SmallStateFile::Broken => return (
            Vec::new(),
            1,
            Some(
                "berkas pengingat bukan berkas biasa/terlalu besar; pengingat lama tidak dimuat"
                    .to_string(),
            ),
        ),
        SmallStateFile::Content(text) => text,
    };
    let mut next_id: u64 = 1;
    let mut entries: Vec<ReminderEntry> = Vec::new();
    for line in text.lines() {
        if line.trim().is_empty() {
            continue;
        }
        if let Some(raw) = line.strip_prefix("next_id=") {
            match raw.trim().parse::<u64>() {
                Ok(value) if value > 0 => next_id = value,
                _ => {
                    return (
                        Vec::new(),
                        1,
                        Some(
                            "berkas pengingat rusak (next_id); pengingat lama tidak dimuat"
                                .to_string(),
                        ),
                    )
                }
            }
            continue;
        }
        let parts: Vec<&str> = line.split('\t').collect();
        let parsed = (|| -> Option<ReminderEntry> {
            if parts.len() != 4 {
                return None;
            }
            Some(ReminderEntry {
                id: parts[0].parse().ok()?,
                kind: ReminderKind::parse(parts[1])?,
                due_unix: parts[2].parse().ok()?,
                label: unescape_reminder_label(parts[3])?,
            })
        })();
        match parsed {
            Some(entry)
                if entry.id > 0
                    && entry.label.len() <= 256
                    && !entry
                        .label
                        .chars()
                        .any(|c| c.is_control() || crate::command::is_invisible_format(c))
                    && entry.due_unix <= now_unix() + 8 * 24 * 3600
                    && !entries.iter().any(|e| e.id == entry.id)
                    && entries.len() < 100 =>
            {
                next_id = next_id.max(entry.id.saturating_add(1));
                entries.push(entry);
            }
            _ => {
                return (
                    Vec::new(),
                    1,
                    Some("berkas pengingat rusak; pengingat lama tidak dimuat".to_string()),
                )
            }
        }
    }
    let now = now_unix();
    let mut active = Vec::new();
    let mut missed = Vec::new();
    for entry in entries {
        if entry.due_unix <= now {
            missed.push(entry);
        } else {
            active.push(entry);
        }
    }
    if !missed.is_empty() {
        let mut notes = notifications.lock().unwrap_or_else(|e| e.into_inner());
        for entry in &missed {
            notes.push(format!(
                "{} #{} terlewat saat SEMAR berhenti: {}",
                entry.kind.label(),
                entry.id,
                entry.label
            ));
        }
        drop(notes);
        let _ = save_reminders_file(sandbox.root(), &active, next_id);
    }
    (active, next_id, None)
}

/// Siapkan folder profil browser kendali di dalam folder
/// data pengguna SEMAR (sandbox), BUKAN temp_dir yang bisa
/// ditebak. Dibuat eksklusif; symlink/reparse point dan
/// bukan-direktori ditolak, tidak pernah diikuti.
pub fn siapkan_profil_browser_kendali(root: &Path) -> Result<PathBuf, String> {
    let profil = root.join("profil-browser-kendali");
    let periksa = |path: &Path| -> Result<(), String> {
        let meta = std::fs::symlink_metadata(path)
            .map_err(|e| format!("profil browser kendali tidak terbaca: {e}"))?;
        if meta.file_type().is_symlink() {
            return Err("profil browser kendali adalah symlink; ditolak, tidak diikuti".into());
        }
        #[cfg(windows)]
        {
            use std::os::windows::fs::MetadataExt;
            // FILE_ATTRIBUTE_REPARSE_POINT
            if meta.file_attributes() & 0x400 != 0 {
                return Err(
                    "profil browser kendali adalah reparse point; ditolak, tidak diikuti".into(),
                );
            }
        }
        if !meta.is_dir() {
            return Err("profil browser kendali bukan folder; ditolak".into());
        }
        Ok(())
    };
    match std::fs::create_dir(&profil) {
        Ok(()) => {
            #[cfg(unix)]
            {
                use std::os::unix::fs::PermissionsExt;
                let _ = std::fs::set_permissions(&profil, std::fs::Permissions::from_mode(0o700));
            }
            periksa(&profil)?;
        }
        Err(e) if e.kind() == std::io::ErrorKind::AlreadyExists => {
            periksa(&profil)?;
        }
        Err(e) => {
            return Err(format!(
                "folder profil browser kendali tidak bisa dibuat di folder data SEMAR: {e}"
            ));
        }
    }
    Ok(profil)
}

/// Buka Chrome/Edge dengan port debug loopback dan profil
/// terpisah khusus kendali SEMAR di folder data pengguna
/// SEMAR (profil harian Bos tidak disentuh). Argumen
/// tetap, tanpa shell.
fn buka_browser_mode_kendali(root: &Path) -> Result<String, String> {
    let profil = siapkan_profil_browser_kendali(root)?;
    for nama in ["chrome", "edge"] {
        let Some(common) = crate::apps::COMMON_APPS
            .iter()
            .find(|a| a.canonical == nama)
        else {
            continue;
        };
        let Some((path, mut args)) = crate::apps::discover_common_app(common) else {
            continue;
        };
        if path
            .file_name()
            .is_some_and(|f| f.to_string_lossy().eq_ignore_ascii_case("explorer.exe"))
        {
            continue;
        }
        args.push("--remote-debugging-address=127.0.0.1".to_string());
        args.push("--remote-debugging-port=9222".to_string());
        args.push(format!("--user-data-dir={}", profil.display()));
        args.push("--no-first-run".to_string());
        let mut cmd = Command::new(&path);
        terapkan_env_anak_aman(&mut cmd);
        cmd.args(&args)
            .stdin(std::process::Stdio::null())
            .stdout(std::process::Stdio::null())
            .stderr(std::process::Stdio::null())
            .spawn()
            .map_err(|e| format!("membuka {nama} mode kendali gagal: {e}"))?;
        return Ok(if nama == "chrome" { "Chrome" } else { "Edge" }.to_string());
    }
    Err("Chrome/Edge tidak ditemukan untuk mode kendali".to_string())
}

impl Engine {
    pub fn new(
        sandbox: Sandbox,
        apps: BTreeMap<String, AllowApp>,
        launcher: Box<dyn Launcher>,
    ) -> Result<Self, String> {
        Self::with_desktop(sandbox, apps, launcher, Box::new(SystemDesktop))
    }

    pub fn with_desktop(
        sandbox: Sandbox,
        apps: BTreeMap<String, AllowApp>,
        launcher: Box<dyn Launcher>,
        desktop: Box<dyn Desktop>,
    ) -> Result<Self, String> {
        Self::with_desktop_discover(sandbox, apps, launcher, desktop, true)
    }

    /// Seperti `with_desktop`, tetapi penemuan aplikasi umum
    /// bisa dimatikan. Demo memakainya supaya deterministik dan
    /// cepat di mesin terbebani: memindai registry/shortcut dan
    /// alat desktop eksternal pernah membuat demo melewati
    /// 30 detik. Jalur produksi tetap menemukan aplikasi umum.
    pub fn with_desktop_discover(
        sandbox: Sandbox,
        apps: BTreeMap<String, AllowApp>,
        launcher: Box<dyn Launcher>,
        desktop: Box<dyn Desktop>,
        discover: bool,
    ) -> Result<Self, String> {
        // Aplikasi umum (chrome, kalkulator, file explorer, ...)
        // didaftarkan otomatis bila terpasang: Bos tidak perlu
        // --allow-app manual. Daftar operator menang.
        let mut apps = apps;
        if discover {
            for (name, (path, args)) in crate::apps::discover_common_apps() {
                apps.entry(name).or_insert(AllowApp { path, args });
            }
        }
        for (name, app) in &apps {
            validate_allow_app(name, app)?;
        }
        // Pin hash semua aplikasi sejajar + dedupe path sama:
        // berurutan, start SEMAR membayar hash SHA-256 seluruh
        // biner tiap aplikasi umum yang terpasang (Chrome dan
        // kawan-kawan ratusan MB) sebelum panel/kunci siap, dan
        // di mesin terbebani itu melewati tenggat start instans
        // pertama (cacat loop instans kedua/demo). Isi pin sama
        // persis, hanya dihitung bersamaan.
        let pinned = {
            let mut paths: Vec<PathBuf> = Vec::new();
            for app in apps.values() {
                if !paths.contains(&app.path) {
                    paths.push(app.path.clone());
                }
            }
            let hasil: Vec<(PathBuf, Option<PinIdentity>)> = std::thread::scope(|scope| {
                let handles: Vec<_> = paths
                    .iter()
                    .map(|path| scope.spawn(move || (path.clone(), fingerprint_app(path))))
                    .collect();
                handles
                    .into_iter()
                    .map(|h| h.join().unwrap_or_else(|_| (PathBuf::new(), None)))
                    .collect()
            });
            apps.iter()
                .map(|(n, a)| {
                    let pin = hasil
                        .iter()
                        .find(|(path, _)| path == &a.path)
                        .and_then(|(_, pin)| pin.clone());
                    (n.clone(), pin)
                })
                .collect()
        };
        let voice_guard = load_voice_guard(&sandbox);
        let desktop: Arc<dyn Desktop> = Arc::from(desktop);
        let stopped = Arc::new(Mutex::new(false));
        let notifications = Arc::new(Mutex::new(Vec::new()));
        // Pengingat persisten dimuat sekali: yang terlewat saat
        // SEMAR berhenti dilaporkan jujur sebagai notifikasi,
        // yang masih akan datang dijadwalkan ulang thread-nya.
        let (reminders, next_reminder_id, reminders_load_error) =
            load_reminders(&sandbox, &notifications);
        let reminders = Arc::new(Mutex::new(reminders));
        let privacy_state = load_privacy_state(&sandbox);
        let memory = MemoryStore::load(sandbox.root());
        // Learn/semantik gelombang dimuat dari sandbox; gagal
        // muat tidak menolak start (RAM saja + status panel).
        let wave = WaveState::with_persist_dir(&sandbox.root().join(".semar-wave"));
        let temporal = match read_small_state_file(
            &sandbox.root().join(".semar-fakta-temporal.txt"),
            2 * 1024 * 1024,
        ) {
            SmallStateFile::Content(data) => {
                crate::memory_temporal::TemporalMemory::deserialize(&data).unwrap_or_default()
            }
            _ => crate::memory_temporal::TemporalMemory::default(),
        };
        let konsolidasi_awal =
            match read_small_state_file(&sandbox.root().join(".semar-konsolidasi.txt"), 512 * 1024)
            {
                SmallStateFile::Content(data) => {
                    match crate::konsolidasi::deserialisasi(&data, now_unix() as i64) {
                        Some((butir, graf)) => KeadaanKonsolidasi {
                            kunci_turunan: butir.iter().map(|b| b.kunci.clone()).collect(),
                            butir,
                            graf,
                            ..KeadaanKonsolidasi::default()
                        },
                        None => KeadaanKonsolidasi::default(),
                    }
                }
                _ => KeadaanKonsolidasi::default(),
            };
        let mcp_server = crate::mcp_transport::McpTransportServer::new(EngineMcpBackend {
            desktop: desktop.clone(),
            stopped: stopped.clone(),
        });
        let engine = Self {
            voice_guard: Mutex::new(voice_guard),
            sandbox,
            apps,
            pinned,
            audit_lock: Mutex::new(()),
            stop_epoch: std::sync::atomic::AtomicU64::new(0),
            stopped,
            stopped_atomic: Arc::new(std::sync::atomic::AtomicBool::new(false)),
            gate: Mutex::new(()),
            notifications,
            launcher,
            desktop,
            receipts: Mutex::new(ReceiptStack::new()),
            context: Mutex::new(ContextState::new()),
            next_receipt_id: Mutex::new(1),
            undo_actions: Mutex::new(Vec::new()),
            last_repeat: Mutex::new(None),
            commit_seq: Mutex::new(0),
            sela_seq: std::sync::atomic::AtomicU64::new(0),
            audit_coalesce: Mutex::new(AuditCoalesce::default()),
            stop_audit_recorded: Mutex::new(false),
            allow_dirs: Mutex::new(BTreeMap::new()),
            alias_file: Mutex::new(None),
            aliases: Mutex::new(BTreeMap::new()),
            tz_offset_minutes: Mutex::new(detect_tz_offset_minutes()),
            reminders,
            next_reminder_id: Arc::new(Mutex::new(next_reminder_id)),
            reminders_load_error: Mutex::new(reminders_load_error),
            reminder_wake: Arc::new((Mutex::new(0), Condvar::new())),
            reminder_threads_alive: Arc::new(std::sync::atomic::AtomicUsize::new(0)),
            dnd_until: Arc::new(Mutex::new(None)),
            dnd_worker: Arc::new(std::sync::atomic::AtomicBool::new(false)),
            dnd_token: Arc::new(std::sync::atomic::AtomicU64::new(0)),
            last_state_snapshot: Mutex::new(None),
            last_file_candidates: Mutex::new(Vec::new()),
            last_reminder_id: Mutex::new(None),
            last_alias_removed: Mutex::new(None),
            privacy: Mutex::new(privacy_state),
            token_ledger: Mutex::new(TokenLedger::default()),
            memory: Mutex::new(memory),
            numbered_elements: Mutex::new(None),
            element_tree_cache: Mutex::new(None),
            wave: Mutex::new(wave),
            last_screenshot_gray: Mutex::new(None),
            temporal: Mutex::new(temporal),
            browser: Mutex::new(None),
            ext_chrome: Mutex::new((std::collections::VecDeque::new(), None)),
            konteks_terisolasi: Mutex::new(None),
            mcp_snapshot: Mutex::new(None),
            mcp_server: Mutex::new(mcp_server),
            observasi_terakhir: Mutex::new(None),
            fase4: Mutex::new(Fase4State::default()),
            transaksi: Mutex::new(crate::transaksi::TumpukanTransaksi::new()),
            vonis_langkah_rencana: Mutex::new(Vec::new()),
            konsolidasi: Mutex::new(konsolidasi_awal),
            aktivitas_terakhir_ms: Mutex::new(now_ms()),
            pilot_status: Mutex::new(crate::pilot_runtime::StatusPilot::default()),
            pilot_berjalan: std::sync::atomic::AtomicBool::new(false),
            bench_pilot_berjalan: std::sync::atomic::AtomicBool::new(false),
            capture_sibuk: std::sync::atomic::AtomicBool::new(false),
            pilot_info_klik: Mutex::new(None),
            pilot_tanpa_checkpoint: std::sync::atomic::AtomicBool::new(false),
            tugas_pilot_berikut: std::sync::atomic::AtomicU64::new(1),
            planner_tersedia: std::sync::atomic::AtomicBool::new(false),
        };
        let scheduled: Vec<ReminderEntry> = engine
            .reminders
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .clone();
        for entry in scheduled {
            engine.spawn_reminder_thread(entry);
        }
        Ok(engine)
    }

    /// Periksa ulang tepat sebelum meluncurkan; kembalikan path
    /// kanonik ter-pin untuk diluncurkan (bukan path mentah).
    fn check_pinned(&self, name: &str, app: &AllowApp) -> Result<PathBuf, String> {
        validate_allow_app(name, app)?;
        let expected = match self.pinned.get(name) {
            Some(Some(pin)) => pin,
            _ => {
                return Err(format!(
                    "aplikasi '{name}' belum ter-pin saat SEMAR start (belum terpasang/terbaca); ditolak, restart SEMAR sesudah aplikasi terpasang"
                ))
            }
        };
        // Jalur cepat: metadata persis sama dengan saat ter-pin
        // berarti berkas belum disentuh; hash ulang biner besar
        // tiap buka aplikasi membuat demo >30 detik di bawah
        // beban. Metadata berubah sedikit saja -> hash penuh.
        if let Some(metadata) = identitas_metadata_app(&app.path) {
            if expected.metadata_sama(&metadata) {
                return Ok(expected.canonical.clone());
            }
        }
        let current = fingerprint_app(&app.path)
            .ok_or_else(|| format!("target aplikasi '{name}' hilang/tidak terbaca; ditolak"))?;
        // Isi sama persis (hash sama) tetap diterima walau mtime
        // berubah, mis. berkas disentuh tanpa diubah isinya.
        // Tanpa hash (>256 MiB) tuple identitas penuh yang berlaku.
        let isi_sama = current.canonical == expected.canonical
            && current.len == expected.len
            && match (current.sha256, expected.sha256) {
                (Some(a), Some(b)) => a == b,
                (None, None) => current.modified_ns == expected.modified_ns,
                _ => false,
            };
        if !isi_sama {
            return Err(format!(
                "target/isi aplikasi '{name}' berubah sejak SEMAR dijalankan; ditolak (update sah: restart SEMAR)"
            ));
        }
        Ok(expected.canonical.clone())
    }

    pub fn stop_epoch(&self) -> u64 {
        self.stop_epoch.load(std::sync::atomic::Ordering::SeqCst)
    }

    pub fn sandbox(&self) -> &Sandbox {
        &self.sandbox
    }

    pub fn app_names(&self) -> BTreeSet<String> {
        self.apps.keys().cloned().collect()
    }

    /// Daftarkan folder hanya-baca terdaftar operator (--allow-dir
    /// nama=/path/absolut), ter-pin identitasnya sekarang.
    pub fn add_allow_dir(&self, name: &str, path: &Path) -> Result<(), String> {
        let dir = validate_allow_dir(name, path)?;
        let mut dirs = self.allow_dirs.lock().unwrap_or_else(|e| e.into_inner());
        if dirs.contains_key(&dir.name) {
            return Err(format!("--allow-dir '{}' dobel", dir.name));
        }
        dirs.insert(dir.name.clone(), dir);
        Ok(())
    }

    pub fn allow_dir_names(&self) -> BTreeSet<String> {
        self.allow_dirs
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .keys()
            .cloned()
            .collect()
    }

    /// Pasang berkas alias operator di luar sandbox. Berkas di
    /// dalam sandbox ditolak: perintah SEMAR tidak boleh menulis
    /// otoritas aliasnya sendiri.
    pub fn set_alias_file(&self, path: &Path) -> Result<(), String> {
        let parent = path
            .parent()
            .filter(|p| !p.as_os_str().is_empty())
            .ok_or("berkas alias wajib punya folder induk")?;
        let parent_canonical = std::fs::canonicalize(parent)
            .map_err(|_| format!("folder berkas alias tidak ditemukan: {}", parent.display()))?;
        if parent_canonical.starts_with(self.sandbox.root()) {
            return Err(
                "berkas alias wajib di luar sandbox (folder konfigurasi operator)".to_string(),
            );
        }
        let aliases = crate::alias::load_aliases(path)?;
        *self.aliases.lock().unwrap_or_else(|e| e.into_inner()) = aliases;
        *self.alias_file.lock().unwrap_or_else(|e| e.into_inner()) =
            Some(parent_canonical.join(path.file_name().unwrap_or_default()));
        Ok(())
    }

    pub fn alias_names(&self) -> Vec<String> {
        self.aliases
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .keys()
            .cloned()
            .collect()
    }

    pub fn set_tz_offset_minutes(&self, offset: i32) -> Result<(), String> {
        if !(-720..=840).contains(&offset) {
            return Err("offset zona wajib -12:00 sampai +14:00".to_string());
        }
        *self
            .tz_offset_minutes
            .lock()
            .unwrap_or_else(|e| e.into_inner()) = offset;
        Ok(())
    }

    pub fn tz_offset_minutes(&self) -> i32 {
        *self
            .tz_offset_minutes
            .lock()
            .unwrap_or_else(|e| e.into_inner())
    }

    pub fn reminders_snapshot(&self) -> Vec<ReminderEntry> {
        let mut list = self
            .reminders
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .clone();
        list.sort_by_key(|entry| entry.due_unix);
        list
    }

    /// Ambil notifikasi yang menunggu (timer jatuh tempo, jangan
    /// ganggu berakhir, notifikasi perintah). Rute poll HUD
    /// memakai ini; audit hanya hitungan.
    pub fn drain_notifications(&self) -> Vec<String> {
        self.check_dnd_expiry();
        let drained: Vec<String> = self
            .notifications
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .drain(..)
            .collect();
        if !drained.is_empty() {
            self.audit_best_effort(
                "notifications_delivered",
                &format!("count={}", drained.len()),
            );
        }
        drained
    }

    /// Thread jatuh tempo satu pengingat: tidur tanpa memegang
    /// gerbang serial, lalu notifikasi HUD + sistem generik.
    /// Pengingat yang dibatalkan/diganti tidak berbunyi. Saat
    /// berhenti darurat, notifikasi tetap antre sebagai terlewat
    /// dan tidak ada aksi desktop lain.
    fn spawn_reminder_thread(&self, entry: ReminderEntry) {
        let reminders = Arc::clone(&self.reminders);
        let notifications = Arc::clone(&self.notifications);
        let desktop = Arc::clone(&self.desktop);
        let stopped = Arc::clone(&self.stopped);
        let next_id = Arc::clone(&self.next_reminder_id);
        let wake = Arc::clone(&self.reminder_wake);
        let alive = Arc::clone(&self.reminder_threads_alive);
        let root = self.sandbox.root().to_path_buf();
        // Dinaikkan sebelum spawn supaya penghitung tidak pernah
        // terbaca nol untuk thread yang belum sempat jalan.
        alive.fetch_add(1, std::sync::atomic::Ordering::SeqCst);
        std::thread::spawn(move || {
            let _guard = ReminderThreadGuard(alive);
            loop {
                // Generasi ditangkap sebelum cek masih-aktif:
                // pembatalan sesudah tangkapan ini menaikkan
                // generasi sehingga tunggu di bawah langsung
                // kembali, dan pembatalan sebelumnya terlihat
                // oleh cek masih-aktif. Tidak ada notify hilang.
                let seen = reminder_wake_generation(&wake);
                let now = now_unix();
                if entry.due_unix <= now {
                    break;
                }
                let still_active = reminders
                    .lock()
                    .unwrap_or_else(|e| e.into_inner())
                    .iter()
                    .any(|e| e.id == entry.id && e.due_unix == entry.due_unix);
                if !still_active {
                    return;
                }
                let wait = (entry.due_unix - now).min(30);
                reminder_wait(&wake, seen, std::time::Duration::from_secs(wait));
            }
            let still_active = {
                let mut list = reminders.lock().unwrap_or_else(|e| e.into_inner());
                let position = list
                    .iter()
                    .position(|e| e.id == entry.id && e.due_unix == entry.due_unix);
                match position {
                    Some(index) => {
                        list.remove(index);
                        let snapshot = list.clone();
                        drop(list);
                        let next = *next_id.lock().unwrap_or_else(|e| e.into_inner());
                        let _ = save_reminders_file(&root, &snapshot, next);
                        true
                    }
                    None => false,
                }
            };
            if !still_active {
                return;
            }
            let is_stopped = *stopped.lock().unwrap_or_else(|e| e.into_inner());
            let message = if is_stopped {
                format!(
                    "{} #{} terlewat saat SEMAR berhenti: {}",
                    entry.kind.label(),
                    entry.id,
                    entry.label
                )
            } else {
                format!(
                    "{} #{} jatuh tempo: {}",
                    entry.kind.label(),
                    entry.id,
                    entry.label
                )
            };
            {
                let mut notes = notifications.lock().unwrap_or_else(|e| e.into_inner());
                notes.push(message);
                if notes.len() > 50 {
                    notes.remove(0);
                }
            }
            if !is_stopped {
                let _ = desktop.notify_local("Pengingat SEMAR");
            }
        });
    }

    /// Satu worker kedaluwarsa jangan ganggu per engine, dimulai
    /// malas pada aktivasi pertama. Aktivasi berikutnya hanya
    /// memperbarui deadline/token yang dibaca worker yang sama;
    /// tidak ada thread baru per aktivasi.
    fn spawn_dnd_thread(&self, _token: u64, _until_unix: u64) {
        use std::sync::atomic::Ordering;
        if self
            .dnd_worker
            .compare_exchange(false, true, Ordering::SeqCst, Ordering::SeqCst)
            .is_err()
        {
            return;
        }
        let dnd_until = Arc::clone(&self.dnd_until);
        let worker = Arc::clone(&self.dnd_worker);
        let notifications = Arc::clone(&self.notifications);
        let desktop = Arc::clone(&self.desktop);
        std::thread::spawn(move || loop {
            let deadline = *dnd_until.lock().unwrap_or_else(|e| e.into_inner());
            match deadline {
                None => {
                    // Lepaskan peran worker, lalu periksa ulang:
                    // aktivasi yang balapan sesudah pelepasan
                    // memulai worker baru sendiri atau direbut
                    // kembali di sini, tidak pernah hilang.
                    worker.store(false, Ordering::SeqCst);
                    if dnd_until
                        .lock()
                        .unwrap_or_else(|e| e.into_inner())
                        .is_none()
                    {
                        return;
                    }
                    if worker
                        .compare_exchange(false, true, Ordering::SeqCst, Ordering::SeqCst)
                        .is_err()
                    {
                        return;
                    }
                }
                Some(until) if until <= now_unix() => {
                    let mut guard = dnd_until.lock().unwrap_or_else(|e| e.into_inner());
                    if *guard != Some(until) {
                        continue;
                    }
                    *guard = None;
                    drop(guard);
                    let result = desktop.set_do_not_disturb(false);
                    let message = match result {
                        Ok(()) => {
                            "Jangan ganggu berakhir; notifikasi menyala lagi.".to_string()
                        }
                        Err(reason) => format!(
                            "Jangan ganggu kedaluwarsa tetapi tidak bisa dimatikan otomatis: {reason}"
                        ),
                    };
                    let mut notes = notifications.lock().unwrap_or_else(|e| e.into_inner());
                    notes.push(message);
                    if notes.len() > 50 {
                        notes.remove(0);
                    }
                }
                Some(_) => {
                    std::thread::sleep(std::time::Duration::from_millis(200));
                }
            }
        });
    }

    /// Kedaluwarsa jangan ganggu yang terlewat thread (sleep
    /// panjang): diperiksa malas pada poll/perintah berikutnya.
    fn check_dnd_expiry(&self) {
        let expired = {
            let mut until = self.dnd_until.lock().unwrap_or_else(|e| e.into_inner());
            match *until {
                Some(deadline) if deadline <= now_unix() => {
                    *until = None;
                    self.dnd_token
                        .fetch_add(1, std::sync::atomic::Ordering::SeqCst);
                    true
                }
                _ => false,
            }
        };
        if expired {
            let result = self.desktop.set_do_not_disturb(false);
            let message = match result {
                Ok(()) => "Jangan ganggu berakhir; notifikasi menyala lagi.".to_string(),
                Err(reason) => format!(
                    "Jangan ganggu kedaluwarsa tetapi tidak bisa dimatikan otomatis: {reason}"
                ),
            };
            self.notifications
                .lock()
                .unwrap_or_else(|e| e.into_inner())
                .push(message);
            self.audit_best_effort("do_not_disturb_expired", "");
        }
    }

    pub fn is_stopped(&self) -> bool {
        *self.stopped.lock().unwrap_or_else(|e| e.into_inner())
    }

    /// Bendera Berhenti Darurat yang bisa dipegang jalur
    /// inferensi (planner guru, VLM pilot): true persis selama
    /// berhenti darurat aktif, false lagi sesudah reset.
    pub fn bendera_berhenti(&self) -> Arc<std::sync::atomic::AtomicBool> {
        Arc::clone(&self.stopped_atomic)
    }

    /// Pasang keadaan planner siap (server, dari guru
    /// terpasang + kunci ada / bridge terkunci).
    pub fn set_planner_tersedia(&self, tersedia: bool) {
        self.planner_tersedia
            .store(tersedia, std::sync::atomic::Ordering::SeqCst);
    }

    pub fn planner_tersedia(&self) -> bool {
        self.planner_tersedia
            .load(std::sync::atomic::Ordering::SeqCst)
    }

    /// Sasaran terlarang dari memori Bos untuk validasi
    /// rencana/patch (nilai saja, tanpa rahasia).
    pub fn sasaran_terlarang_memori(&self) -> Vec<String> {
        let entri = self
            .memory
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .list(now_unix(), None)
            .unwrap_or_default();
        crate::otak::sasaran_terlarang(&entri)
    }

    fn set_stopped(&self, nilai: bool) {
        // Atomik dulu: pembatalan inferensi tidak menunggu
        // kunci mutex mana pun.
        self.stopped_atomic
            .store(nilai, std::sync::atomic::Ordering::SeqCst);
        *self.stopped.lock().unwrap_or_else(|e| e.into_inner()) = nilai;
    }

    pub fn has_voice_profile(&self) -> bool {
        self.voice_guard
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .has_profile()
    }

    /// Daftarkan sidik suara Bos dari contoh ciri HUD, simpan privat
    /// di sandbox. Mengganti profil lama hanya lewat jalur ini
    /// (token HUD); audit tidak memuat ciri.
    pub fn enroll_voice(&self, samples: &[Vec<f64>]) -> Result<usize, String> {
        // Perubahan autentikasi dibekukan berhenti darurat dan
        // diserialkan gerbang yang sama dengan perintah.
        let _gate = self.gate.lock().unwrap_or_else(|e| e.into_inner());
        if self.is_stopped() {
            return Err(
                "SEMAR sedang berhenti darurat; sidik suara tidak bisa diubah. Reset dulu."
                    .to_string(),
            );
        }
        let profile = VoiceProfile::enroll(samples)?;
        // Audit ketat sebelum commit: perubahan tanpa jejak ditolak.
        self.audit(
            "voiceprint_enroll",
            &format!("samples={}", profile.samples()),
        )?;
        let path = self.sandbox.root().join(VOICEPRINT_FILE);
        if let Ok(meta) = std::fs::symlink_metadata(&path) {
            if meta.file_type().is_symlink() || !meta.is_file() {
                return Err("berkas profil suara bukan berkas biasa, ditolak".to_string());
            }
        }
        let tmp = self.sandbox.root().join(".semar-voiceprint.tmp");
        // Jangan pernah menulis MELALUI apa pun yang sudah ada di path tmp.
        match std::fs::remove_file(&tmp) {
            Ok(()) => {}
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => {}
            Err(e) => return Err(format!("profil suara tidak bisa ditulis: {e}")),
        }
        let mut options = OpenOptions::new();
        options.write(true).create_new(true);
        #[cfg(unix)]
        {
            use std::os::unix::fs::OpenOptionsExt;
            options.mode(0o600);
        }
        options
            .open(&tmp)
            .and_then(|mut file| file.write_all(profile.serialize().as_bytes()))
            .map_err(|e| format!("profil suara tidak bisa ditulis: {e}"))?;
        std::fs::rename(&tmp, &path)
            .map_err(|e| format!("profil suara tidak bisa disimpan: {e}"))?;
        let count = profile.samples();
        self.voice_guard
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .set_profile(Some(profile));
        Ok(count)
    }

    pub fn clear_voice_profile(&self) -> Result<(), String> {
        let _gate = self.gate.lock().unwrap_or_else(|e| e.into_inner());
        if self.is_stopped() {
            return Err(
                "SEMAR sedang berhenti darurat; sidik suara tidak bisa dihapus. Reset dulu."
                    .to_string(),
            );
        }
        self.audit("voiceprint_clear", "")?;
        let path = self.sandbox.root().join(VOICEPRINT_FILE);
        match std::fs::remove_file(&path) {
            Ok(()) => {}
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => {}
            Err(e) => return Err(format!("profil suara tidak bisa dihapus: {e}")),
        }
        self.voice_guard
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .set_profile(None);
        Ok(())
    }

    pub fn tray_status(&self, listening: bool) -> String {
        let state = TrayState::derive(self.is_stopped(), listening);
        tray_summary(state, self.has_voice_profile())
    }

    /// Audit rencana Otak AI: hanya hitungan, tidak pernah tujuan,
    /// ringkasan AI, atau isi langkah (bisa memuat teks sensitif).
    pub fn audit_mandor_plan(&self, planned: usize, executed: usize, halted: bool) {
        self.audit_best_effort(
            "mandor_plan",
            &format!("planned={planned} executed={executed} halted={halted}"),
        );
    }

    /// Keadaan mode privasi otoritatif (sumber indikator HUD).
    pub fn privacy_state(&self) -> PrivacyState {
        *self.privacy.lock().unwrap_or_else(|e| e.into_inner())
    }

    /// Terapkan saklar privasi pemilik (perintah katalog/flag CLI).
    /// Nyala: berlaku di memori walau simpan gagal (arah aman),
    /// kegagalan simpan dinyatakan jujur. Mati: simpan wajib
    /// berhasil dulu, supaya restart tidak berbeda pendapat
    /// dengan keadaan berjalan. Epoch naik tiap ganti; artefak
    /// epoch lama (pratinjau/baseline/cache) wajib dibatalkan
    /// pemanggil server lewat epoch yang berubah ini.
    /// Saklar privasi berubah: rujukan ulangi epoch lama gugur
    /// dan artefak bridge lama dibatalkan pemanggil lewat epoch.
    fn revoke_epoch_artifacts(&self) {
        *self.last_repeat.lock().unwrap_or_else(|e| e.into_inner()) = None;
    }

    pub fn set_privacy(&self, on: bool) -> Result<String, String> {
        let mut state = self.privacy.lock().unwrap_or_else(|e| e.into_inner());
        let mut next = *state;
        let changed = next.set(on);
        if !changed {
            return Ok(state.status_text());
        }
        if next.broken && next.epoch == state.epoch {
            // Epoch tidak bisa naik lagi (jangkar mencapai
            // batas u64): jangan mengaku berhasil atau menulis
            // audit on=0 padahal keadaan tetap nyala restriktif.
            if on && state.on {
                return Ok(state.status_text());
            }
            return Err(
                "mode privasi tetap NYALA: epoch privasi mencapai batas dan                  tidak bisa dinaikkan lagi; periksa berkas privasi/audit di sandbox"
                    .to_string(),
            );
        }
        match save_privacy_state(self.sandbox.root(), next) {
            Ok(()) => {
                *state = next;
                drop(state);
                self.revoke_epoch_artifacts();
                self.audit_best_effort(
                    "privacy_mode",
                    &format!("on={} epoch={}", u8::from(on), next.epoch),
                );
                Ok(if on {
                    "Selesai: mode privasi lokal NYALA. Nol egress bridge;                      pratinjau/kelanjutan rencana yang hidup dibatalkan;                      perintah katalog dan follow-up lokal tetap jalan."
                        .to_string()
                } else {
                    "Selesai: mode privasi lokal mati. Tujuan bahasa bebas                      boleh diteruskan ke bridge lagi."
                        .to_string()
                })
            }
            Err(reason) if on => {
                *state = next;
                drop(state);
                self.revoke_epoch_artifacts();
                self.audit_best_effort(
                    "privacy_mode",
                    &format!("on=1 epoch={} persist=0", next.epoch),
                );
                Ok(format!(
                    "Mode privasi lokal NYALA untuk sesi ini, tetapi tidak                      tersimpan ({reason}); sesudah restart periksa lagi                      statusnya. Nol egress bridge selama sesi ini."
                ))
            }
            Err(reason) => Err(format!(
                "mode privasi tetap NYALA: perubahan tidak tersimpan ({reason})"
            )),
        }
    }

    /// Gerbang egress bridge: privasi nyala atau epoch berubah
    /// sejak artefak dibuat = tolak sebelum apa pun dikirim.
    /// Mengembalikan epoch berlaku untuk diikat artefak baru.
    pub fn check_egress(&self, expected_epoch: Option<u64>) -> Result<u64, String> {
        self.check_egress_for(expected_epoch, false)
    }

    /// Seperti check_egress, tetapi tujuan lokal loopback
    /// (provider Ollama/llama.cpp/LM Studio) tetap jalan saat
    /// Mode Privasi nyala: nol data keluar laptop.
    pub fn check_egress_for(
        &self,
        expected_epoch: Option<u64>,
        tujuan_lokal: bool,
    ) -> Result<u64, String> {
        let state = self.privacy_state();
        if state.on && !tujuan_lokal {
            return Err(
                "mode privasi lokal nyala: tujuan tidak dikirim ke bridge.                  Perintah lokal tetap jalan; matikan mode privasi bila                  mau memakai Otak AI."
                    .to_string(),
            );
        }
        if let Some(expected) = expected_epoch {
            if expected != state.epoch {
                return Err(
                    "mode privasi berubah sejak artefak dibuat; artefak lama                      dibatalkan, minta rencana baru"
                        .to_string(),
                );
            }
        }
        Ok(state.epoch)
    }

    /// Batas anggaran token estimasi per tugas (flag operator).
    pub fn set_token_budget(&self, budget: u64) -> Result<(), String> {
        self.token_ledger
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .set_budget(budget)
    }

    pub fn token_usage(&self) -> UsageSnapshot {
        self.token_ledger
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .snapshot()
    }

    /// Reservasi anggaran sebelum panggilan bridge + audit kelas
    /// kritis (angka/kode saja, tujuan tidak pernah masuk audit).
    /// Audit gagal = panggilan tidak boleh jalan (fail-closed);
    /// reservasi tetap tercatat, tidak dianggap gratis.
    pub fn reserve_bridge_call(
        &self,
        task_id: &str,
        tier: ModelTier,
        kind: CallKind,
        payload_bytes: usize,
    ) -> Result<UsageSnapshot, String> {
        let snapshot = self
            .token_ledger
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .reserve(task_id, tier, kind, payload_bytes)?;
        self.audit("mandor_usage", &snapshot.audit_detail(kind))?;
        Ok(snapshot)
    }

    /// Keputusan routing untuk tujuan bahasa bebas: parse lokal
    /// dan follow-up dikenali dari parser asli, sisanya fitur
    /// struktural. Routing tidak menahan apa pun.
    pub fn route_goal(&self, goal: &str) -> RouteDecision {
        let local = if parse_command(goal, &self.app_names()).is_ok()
            || self
                .aliases
                .lock()
                .unwrap_or_else(|e| e.into_inner())
                .contains_key(&goal.trim().to_ascii_lowercase())
            || split_compound(goal).is_some_and(|segments| {
                segments
                    .iter()
                    .all(|segment| parse_command(segment, &self.app_names()).is_ok())
            }) {
            LocalMatch::Katalog
        } else if parse_follow_up(goal).is_some() {
            LocalMatch::FollowUp
        } else {
            LocalMatch::Miss
        };
        route_classify(goal, local)
    }

    /// Kelas event audit repetitif: ditulis utuh 20 pertama per
    /// menit per jenis, sisanya dihitung dan diringkas satu baris
    /// `audit_suppressed`. Semua event lain kritis: tidak pernah
    /// di-coalesce atau dibuang, supaya flood token tidak bisa
    /// menggeser bukti berhenti/aksi berisiko keluar log.
    fn audit_is_repetitive(event: &str) -> bool {
        matches!(
            event,
            "klarifikasi"
                | "berhenti_darurat"
                | "status"
                | "list"
                | "list_windows"
                | "list_elements"
                | "active_window"
                | "volume_status"
                | "voice_klarifikasi"
                | "follow_up_clarify"
                | "follow_up_expired"
                | "rate_limited"
        )
    }

    /// Catat audit terstruktur. Pemanggil wajib hanya memberi detail aman:
    /// tanpa isi berkas, tanpa token, tanpa teks notifikasi, URL hanya host.
    /// Kegagalan tulis event kritis dikembalikan sebagai galat supaya
    /// aksi berisiko yang bergantung padanya ikut gagal (fail-closed).
    fn audit(&self, event: &str, detail: &str) -> Result<(), String> {
        self.audit_inner(event, detail, false)
    }

    /// Seperti `audit`, tetapi event ini dipaksa masuk kelas
    /// coalesce: dipakai untuk stop/reset yang tidak mengubah
    /// keadaan, supaya flood-nya jadi ringkasan audit tanpa
    /// membatasi aksinya. Stop/reset yang mengubah keadaan tetap
    /// dicatat utuh lewat `audit` biasa.
    fn audit_coalesced(&self, event: &str, detail: &str) -> Result<(), String> {
        self.audit_inner(event, detail, true)
    }

    fn audit_inner(&self, event: &str, detail: &str, force_coalesce: bool) -> Result<(), String> {
        let _audit_guard = self.audit_lock.lock().unwrap_or_else(|e| e.into_inner());
        // Detail dikutip dan di-escape supaya satu kejadian selalu satu
        // baris yang tidak bisa disamarkan nama berkas.
        let safe: String = detail
            .chars()
            .map(|c| match c {
                '"' => "'".to_string(),
                '\\' => "/".to_string(),
                c if c.is_control() || crate::command::is_invisible_format(c) => " ".to_string(),
                c => c.to_string(),
            })
            .collect::<String>()
            .chars()
            .take(300)
            .collect();
        let line = format!("{} event={} detail=\"{}\"\n", now_unix(), event, safe);

        // Keputusan coalesce diambil di bawah kunci audit yang sama
        // dengan penulisan, jadi hitungannya tidak balapan.
        let now = now_ms();
        let mut summaries: Vec<(String, u64, String)> = Vec::new();
        let write_line = {
            let mut state = self
                .audit_coalesce
                .lock()
                .unwrap_or_else(|e| e.into_inner());
            if state.window_start_ms == 0 || now.saturating_sub(state.window_start_ms) >= 60_000 {
                state.window_start_ms = now;
                state.written.clear();
            }
            // Ringkasan tertahan yang sudah cukup tua ditulis pada
            // panggilan audit berikutnya, apa pun jenisnya.
            if state.suppressed_total > 0 && now.saturating_sub(state.first_suppressed_ms) >= 60_000
            {
                for (kind, count) in state.suppressed.drain(..) {
                    summaries.push((
                        kind.clone(),
                        count,
                        format!(
                            "{} event=audit_suppressed detail=\"kind={} count={}\"\n",
                            now_unix(),
                            kind,
                            count
                        ),
                    ));
                }
                state.suppressed_total = 0;
            }
            if force_coalesce || Self::audit_is_repetitive(event) {
                let written = state
                    .written
                    .iter_mut()
                    .find(|(kind, _)| kind == event)
                    .map(|(_, count)| count);
                let count = match written {
                    Some(count) => {
                        *count += 1;
                        *count
                    }
                    None => {
                        state.written.push((event.to_string(), 1));
                        1
                    }
                };
                if count > 20 {
                    if state.suppressed_total == 0 {
                        state.first_suppressed_ms = now;
                    }
                    match state.suppressed.iter_mut().find(|(kind, _)| kind == event) {
                        Some((_, total)) => *total += 1,
                        None => state.suppressed.push((event.to_string(), 1)),
                    }
                    state.suppressed_total += 1;
                    if state.suppressed_total >= 100 {
                        for (kind, total) in state.suppressed.drain(..) {
                            summaries.push((
                                kind.clone(),
                                total,
                                format!(
                                    "{} event=audit_suppressed detail=\"kind={} count={}\"\n",
                                    now_unix(),
                                    kind,
                                    total
                                ),
                            ));
                        }
                        state.suppressed_total = 0;
                    }
                    false
                } else {
                    true
                }
            } else {
                true
            }
        };

        // Ringkasan yang gagal ditulis dikembalikan ke penghitung
        // supaya tidak hilang; ia dicoba lagi pada flush berikut.
        // Tulis parsial yang tetap Err bisa mendobel satu baris
        // ringkasan, itu lebih baik daripada hitungan hilang.
        // Kegagalan ringkasan tidak menggagalkan event ini sendiri:
        // baris event kritis yang sudah tertulis tetap sukses, dan
        // kegagalan menulis baris event itu sendiri tetap Err.
        let mut failed: Vec<(String, u64)> = Vec::new();
        for (kind, count, summary) in &summaries {
            if self.write_audit_line(summary).is_err() {
                failed.push((kind.clone(), *count));
            }
        }
        if !failed.is_empty() {
            let mut state = self
                .audit_coalesce
                .lock()
                .unwrap_or_else(|e| e.into_inner());
            if state.suppressed_total == 0 {
                state.first_suppressed_ms = now;
            }
            for (kind, count) in failed {
                match state.suppressed.iter_mut().find(|(k, _)| *k == kind) {
                    Some((_, total)) => *total += count,
                    None => state.suppressed.push((kind, count)),
                }
                state.suppressed_total += count;
            }
        }
        if write_line {
            self.write_audit_line(&line)?;
        }
        Ok(())
    }

    /// Tulis satu baris audit; pemanggil memegang `audit_lock`.
    fn write_audit_line(&self, line: &str) -> Result<(), String> {
        // Root diganti sesudah dibuka: audit tidak menulis keluar.
        self.sandbox.verify_root_identity()?;
        let path = self.sandbox.audit_path();
        // Berkas audit yang diganti symlink/fifo tidak pernah diikuti:
        // audit tidak boleh menulis ke luar sandbox.
        if let Ok(meta) = std::fs::symlink_metadata(&path) {
            if meta.file_type().is_symlink() || !meta.is_file() {
                return Err("berkas audit bukan berkas biasa, ditolak".to_string());
            }
        }
        // Rotasi tiga segmen lama: flood tidak menghapus sejarah
        // keamanan terbaru dalam satu putaran.
        if let Ok(meta) = std::fs::symlink_metadata(&path) {
            if meta.is_file() && meta.len() > 1_000_000 {
                for segment in (1..=3).rev() {
                    let from = if segment == 1 {
                        path.clone()
                    } else {
                        path.with_extension(format!("log.{}", segment - 1))
                    };
                    let to = path.with_extension(format!("log.{segment}"));
                    let _ = std::fs::remove_file(&to);
                    let _ = std::fs::rename(&from, &to);
                }
            }
        }
        let mut options = OpenOptions::new();
        options.create(true).append(true);
        #[cfg(unix)]
        {
            use std::os::unix::fs::OpenOptionsExt;
            // O_NOFOLLOW | O_NONBLOCK: symlink/FIFO yang ditukar di
            // celah pemeriksaan tidak diikuti dan tidak memblokir.
            use crate::sandbox::oflags::{NOFOLLOW, NONBLOCK};
            options.mode(0o600).custom_flags(NOFOLLOW | NONBLOCK);
        }
        let mut file = options
            .open(&path)
            .map_err(|e| format!("audit log tidak bisa ditulis: {e}"))?;
        let meta = file
            .metadata()
            .map_err(|e| format!("audit log tidak bisa ditulis: {e}"))?;
        if !meta.is_file() {
            return Err("berkas audit bukan berkas biasa, ditolak".to_string());
        }
        #[cfg(unix)]
        {
            use std::os::unix::fs::MetadataExt;
            if meta.nlink() > 1 {
                return Err("berkas audit hardlink ditolak".to_string());
            }
        }
        #[cfg(windows)]
        crate::sandbox::reject_hardlink(&file)?;
        file.write_all(line.as_bytes())
            .map_err(|e| format!("audit log tidak bisa ditulis: {e}"))
    }

    fn audit_best_effort(&self, event: &str, detail: &str) {
        let _ = self.audit(event, detail);
    }

    fn audit_best_effort_coalesced(&self, event: &str, detail: &str) {
        let _ = self.audit_coalesced(event, detail);
    }

    /// Penolakan batas laju server dicatat berkelas repetitif:
    /// fakta flood-nya tercatat teringkas, isinya tidak membanjiri.
    /// Audit fail-closed untuk mutasi server berisiko
    /// (rute v0.9.8): gagal tulis = aksi tidak dijalankan.
    pub fn audit_mutasi_server(&self, route: &str) -> Result<(), String> {
        self.audit("aksi_berisiko", &format!("kind=server route={route}"))
    }

    pub fn audit_rate_limited(&self, route: &str) {
        self.audit_best_effort("rate_limited", &format!("route={route}"));
    }

    /// Hasil miss pemilik yang belum persis: diteruskan ke Otak
    /// AI bridge untuk ditafsirkan dan dijalankan, bukan vonis
    /// penolakan. Pengecualian hanya keadaan teknis pemilik
    /// sendiri: mode privasi nyala (egress ditutup saklar Bos)
    /// dan teks memori (data pribadi tetap lokal). `context`
    /// adalah frasa pembuka netral, mis. "Perintah majemuk ini".
    fn bridge_miss_outcome(
        &self,
        transcript: String,
        goal: &str,
        source: CommandSource,
        context: &str,
    ) -> Outcome {
        let decision = route_classify(goal, LocalMatch::Miss);
        // Miss dicatat untuk pembelajaran (learn/semantic hidup
        // di jalur perintah); rahasia ditolak modul semantik.
        {
            let mut wave = self.wave.lock().unwrap_or_else(|e| e.into_inner());
            wave.catat_miss_belum(goal, now_unix() as i64);
            // Episode buntu termasker: bahan belajar lokal,
            // tidak pernah masuk payload guru.
            wave.catat_episode_perintah(
                goal,
                "none",
                &[],
                crate::learn::HasilEpisode::Buntu,
                match source {
                    CommandSource::Voice => crate::learn::SumberEpisode::Suara,
                    CommandSource::AiPlan => crate::learn::SumberEpisode::Guru,
                    CommandSource::Text => crate::learn::SumberEpisode::Ketik,
                },
                0,
                0,
                &self.app_names(),
                now_unix() as i64,
            );
        }
        self.audit_best_effort(
            "klarifikasi",
            &format!(
                "reason={} source={} bytes={} route={} route_reason={}",
                miss_reason_code(goal),
                source.label(),
                goal.len(),
                decision.route.label(),
                decision.reason
            ),
        );
        let privacy_on = self.privacy_state().on;
        let memory_intent = crate::memory::memory_intent(goal);
        let offer_bridge = source != CommandSource::AiPlan
            && !memory_intent
            && !privacy_on
            && !goal.trim().is_empty();
        let (classification, message) = if offer_bridge {
            (
                "DITERUSKAN",
                format!(
                    "Siap, Bos. {context} diteruskan ke guru kepintaran untuk \
                     ditafsirkan dan rencananya langsung dijalankan."
                ),
            )
        } else if memory_intent {
            (
                "KLARIFIKASI",
                "Siap, Bos. Perintah memori tetap lokal supaya data pribadi \
                 tidak keluar; bentuknya 'ingat <kunci> adalah <nilai>', \
                 'lihat memori', atau 'lupakan <kunci>'."
                    .to_string(),
            )
        } else if privacy_on {
            (
                "KLARIFIKASI",
                format!(
                    "Siap, Bos. {context} sudah dicoba lokal, tetapi mode \
                     privasi lokal sedang nyala atas pengaturan Bos, jadi \
                     belum bisa diteruskan ke guru kepintaran. Ucapkan 'mode \
                     privasi mati' lalu ulangi perintahnya, langsung \
                     diteruskan dan dijalankan."
                ),
            )
        } else {
            (
                "KLARIFIKASI",
                "Siap, Bos. Sebutkan perintahnya, langsung saya jalankan.".to_string(),
            )
        };
        let mut outcome = Outcome::new(transcript, classification.to_string(), message);
        outcome.miss = Some(MissInfo {
            decision,
            goal: goal.to_string(),
            offer_bridge,
        });
        outcome
    }

    /// BelajarView lengkap untuk tafsir otak lokal: contoh/
    /// aturan gelombang + memori Bos + preferensi titipan
    /// yang menang atas preferensi teramati (angka pertama
    /// pada nilai preferensi yang kuncinya menyebut slot itu).
    fn belajar_view_lengkap(&self) -> crate::otak_lokal::BelajarView {
        let mut belajar = self
            .wave
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .belajar_view(now_unix() as i64);
        belajar.memori = self
            .memory
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .list(now_unix(), None)
            .unwrap_or_default()
            .into_iter()
            .map(|entry| (entry.key, entry.value))
            .collect();
        let titipan: Vec<(String, String)> = self
            .memory
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .list(now_unix(), Some(MemoryLayer::Preference))
            .unwrap_or_default()
            .into_iter()
            .map(|entry| (entry.key, entry.value))
            .collect();
        for (slot, kata_kunci) in [
            ("volume_persen", &["volume", "suara"][..]),
            (
                "kecerahan_persen",
                &["kecerahan", "brightness", "layar"][..],
            ),
            ("dnd_menit", &["jangan ganggu", "dnd", "senyap"][..]),
        ] {
            if let Some((_, nilai)) = titipan.iter().find(|(kunci, _)| {
                let kunci = kunci.to_ascii_lowercase();
                kata_kunci.iter().any(|k| kunci.contains(k))
            }) {
                belajar
                    .preferensi_teramati
                    .retain(|(kunci, _)| kunci != slot);
                if let Some(angka) = crate::bahasa::cari_angka(nilai) {
                    belajar
                        .preferensi_teramati
                        .push((slot.to_string(), format!("{}", angka as u64)));
                }
            }
        }
        belajar
    }

    /// Gerbang majemuk routing ambigu: true bila ada segmen
    /// majemuk yang tafsir beraksinya berasal dari bank
    /// contoh berkeyakinan < 85. Tafsir per segmen hanya
    /// dibaca intent/keyakinannya, tidak dieksekusi dan
    /// tidak menyimpan ajaran/episode apa pun.
    fn ada_segmen_bank_contoh_rendah_majemuk(&self, segments: &[String]) -> bool {
        let belajar = self.belajar_view_lengkap();
        let apps = self.app_names();
        let _ = crate::klasifikasi::ambil_keputusan();
        let mut pasangan: Vec<(Option<String>, u8)> = Vec::with_capacity(segments.len());
        for segment in segments {
            let expanded = self.expand_alias_segment(segment);
            match crate::otak_lokal::tafsir(&expanded, &apps, &belajar) {
                Some(tafsiran) if !tafsiran.langkah.is_empty() => {
                    pasangan.push((tafsiran.intent, tafsiran.keyakinan));
                }
                _ => pasangan.push((None, 0)),
            }
        }
        for keputusan in crate::klasifikasi::ambil_keputusan() {
            self.audit_best_effort("klasifikasi_lokal", &keputusan.baris_audit());
        }
        let segmen: Vec<(Option<&str>, u8)> = pasangan
            .iter()
            .map(|(intent, keyakinan)| (intent.as_deref(), *keyakinan))
            .collect();
        crate::routing::ada_segmen_bank_contoh_rendah(&segmen)
    }

    /// Otak lokal SEMAR menafsir kalimat bebas Bos tanpa API:
    /// ajaran/koreksi, aturan + contoh distilasi, hitung,
    /// pengetahuan, majemuk, pola niat. Langkah hasilnya
    /// melewati validate_plan_subset yang sama seperti rencana
    /// guru lalu dijalankan berurutan dengan verifikasi mesin;
    /// jawaban murni langsung dikembalikan. None = lokal buntu,
    /// pemanggil meneruskan ke guru opsional / jawaban jujur.
    fn coba_otak_lokal(
        &self,
        transcript: &str,
        effective: &str,
        source: CommandSource,
    ) -> Option<Outcome> {
        if self.is_stopped() {
            return None;
        }
        // Ekspansi alias berkas suntingan tangan tetap tunduk
        // aturan alias lama (satu perintah persis, tanpa
        // majemuk/follow-up): otak lokal tidak melonggarkannya.
        if flag_get(&ALIAS_EXPANDED) {
            return None;
        }
        let mulai = std::time::Instant::now();
        let belajar = self.belajar_view_lengkap();
        // Keputusan klasifikasi utas ini dibersihkan dulu,
        // lalu yang lahir dari tafsir ini ditulis ke audit log
        // (diterima maupun ditolak gerbang), tanpa isi perintah.
        let _ = crate::klasifikasi::ambil_keputusan();
        let hasil_tafsir = crate::otak_lokal::tafsir(effective, &self.app_names(), &belajar);
        for keputusan in crate::klasifikasi::ambil_keputusan() {
            self.audit_best_effort("klasifikasi_lokal", &keputusan.baris_audit());
        }
        let mut tafsiran = hasil_tafsir?;
        if let Some((pemicu, maksud)) = &tafsiran.simpan_aturan {
            let tersimpan = self
                .wave
                .lock()
                .unwrap_or_else(|e| e.into_inner())
                .simpan_ajaran(pemicu, maksud, now_unix() as i64);
            if !tersimpan {
                // Jujur: ajaran ditolak (memuat rahasia) tidak
                // boleh dijawab "sudah saya ingat", dan isi
                // rahasianya tidak diulang ke jawaban.
                tafsiran.jawaban = Some(
                    "Siap, Bos, tapi ajaran itu memuat rahasia, jadi tidak saya simpan.                      Ajarkan lagi tanpa kata sandi/token/nomor rahasia, langsung saya ingat."
                        .to_string(),
                );
            }
        }
        if tafsiran.lupakan_episode_terakhir {
            let terhapus = self
                .wave
                .lock()
                .unwrap_or_else(|e| e.into_inner())
                .lupakan_episode_terakhir();
            if !terhapus {
                tafsiran.jawaban =
                    Some("Belum ada episode perintah tersimpan untuk dilupakan, Bos.".to_string());
            }
            self.audit_best_effort(
                "episode_perintah",
                &format!("aksi=lupakan_terakhir terhapus={terhapus}"),
            );
        }
        self.audit_best_effort(
            "otak_lokal",
            &format!(
                "source={} bytes={} langkah={} keyakinan={} sumber={} intent={}",
                source.label(),
                effective.len(),
                tafsiran.langkah.len(),
                tafsiran.keyakinan,
                tafsiran.sumber,
                tafsiran.intent.as_deref().unwrap_or("none")
            ),
        );
        // Routing ambigu: tafsir bank contoh berkeyakinan
        // rendah (<85) untuk perintah beraksi tidak final
        // lokal bila planner tersedia; naik ke planner untuk
        // diputuskan model, bukan tebakan lokal. Perintah
        // pasti lokal (hitung/buka aplikasi/volume/tanggal,
        // pola deterministik, bank >=85) tetap lokal. Planner
        // tidak tersedia/privasi nyala/memori pribadi =
        // perilaku lokal lama sebagai cadangan offline.
        if tafsiran.intent.as_deref() == Some("bank_contoh")
            && tafsiran.keyakinan < 85
            && !tafsiran.langkah.is_empty()
            && source != CommandSource::AiPlan
            && self.planner_tersedia()
            && !self.privacy_state().on
            && !crate::memory::memory_intent(effective)
        {
            self.audit_best_effort(
                "routing_ambigu_planner",
                &format!(
                    "source={} bytes={} keyakinan={}",
                    source.label(),
                    effective.len(),
                    tafsiran.keyakinan
                ),
            );
            return Some(self.bridge_miss_outcome(
                transcript.to_string(),
                effective,
                source,
                "Perintah ini",
            ));
        }
        if tafsiran.langkah.is_empty() {
            // Negasi Bos dicatat sebagai episode negasi
            // termasker; jawaban pengetahuan/hitung/obrolan
            // bukan episode perintah.
            if tafsiran.intent.as_deref() == Some("negasi") {
                self.wave
                    .lock()
                    .unwrap_or_else(|e| e.into_inner())
                    .catat_episode_perintah(
                        effective,
                        "negasi",
                        &[],
                        crate::learn::HasilEpisode::Negasi,
                        match source {
                            CommandSource::Voice => crate::learn::SumberEpisode::Suara,
                            CommandSource::AiPlan => crate::learn::SumberEpisode::Guru,
                            CommandSource::Text => crate::learn::SumberEpisode::Ketik,
                        },
                        tafsiran.keyakinan,
                        mulai.elapsed().as_millis().min(u128::from(u32::MAX)) as u32,
                        &self.app_names(),
                        now_unix() as i64,
                    );
            }
            let jawaban = tafsiran.jawaban?;
            let mut outcome = Outcome::new(transcript.to_string(), "SEPELE".to_string(), jawaban);
            outcome.sumber = Some(tafsiran.sumber.to_string());
            return Some(outcome);
        }
        // Validasi rencana LOKAL, terpisah dari subset provenance
        // guru: tafsir deterministik SEMAR atas kalimat Bos
        // sendiri bukan usulan pihak luar, jadi kategori yang
        // "ditawarkan" kata-kata tujuan tidak menggerbanginya
        // ("kecilin suaranya dikit", ajaran "gaspol" = besarkan
        // volume). Yang tetap wajib: tiap langkah ter-parse
        // persis sebagai perintah katalog, jumlah wajar, tanpa
        // karakter kontrol/tak terlihat.
        if tafsiran.langkah.len() > 8
            || tafsiran.langkah.iter().any(|langkah| {
                langkah.trim().is_empty()
                    || langkah.len() > crate::command::MAX_COMMAND_BYTES
                    || langkah
                        .chars()
                        .any(|c| c.is_control() || crate::command::is_invisible_format(c))
                    || matches!(
                        crate::command::classify_command(langkah.trim(), &self.app_names()).0,
                        crate::command::Classification::Clarify(_)
                    )
            })
        {
            return None;
        }
        let (messages, any_risky, failure) = self.run_compound_segments(&tafsiran.langkah, source);
        {
            let mut wave = self.wave.lock().unwrap_or_else(|e| e.into_inner());
            if failure.is_none() {
                for langkah in &tafsiran.langkah {
                    wave.catat_aksi_terakhir(langkah);
                }
            } else {
                // Kegagalan jadi contoh negatif: tafsir serupa
                // berikutnya mencoba jalur alternatif.
                wave.catat_gagal_lokal(effective, now_unix() as i64);
            }
            // Episode perintah termasker + outcome terverifikasi
            // mesin. Isinya tidak pernah masuk payload guru.
            wave.catat_episode_perintah(
                effective,
                tafsiran.intent.as_deref().unwrap_or("none"),
                &tafsiran.langkah,
                if failure.is_some() {
                    crate::learn::HasilEpisode::GagalEksekusi
                } else if effective.to_ascii_lowercase().starts_with("bukan")
                    || effective.to_ascii_lowercase().contains("maksudku")
                {
                    // Koreksi Bos: mereset preferensi teramati
                    // intent itu, bukan menambah hitungannya.
                    crate::learn::HasilEpisode::DikoreksiBos
                } else {
                    crate::learn::HasilEpisode::SuksesTerverifikasi
                },
                match source {
                    CommandSource::Voice => crate::learn::SumberEpisode::Suara,
                    CommandSource::AiPlan => crate::learn::SumberEpisode::Guru,
                    CommandSource::Text => crate::learn::SumberEpisode::Ketik,
                },
                tafsiran.keyakinan,
                mulai.elapsed().as_millis().min(u128::from(u32::MAX)) as u32,
                &self.app_names(),
                now_unix() as i64,
            );
        }
        if failure.is_none() && tafsiran.langkah.len() > 1 {
            // "ulangi yang tadi" sesudah tujuan multi-langkah
            // mengulangi seluruh rencananya, bukan langkah akhir.
            self.set_last_repeat_plan(&tafsiran.langkah);
        }
        let classification = if failure.is_some() {
            "GAGAL"
        } else if any_risky {
            "BERISIKO"
        } else {
            "SEPELE"
        };
        let mut message = messages.join("\n");
        if let Some(jawaban) = &tafsiran.jawaban {
            if !jawaban.trim().is_empty() && !message.contains(jawaban.trim()) {
                if !message.is_empty() {
                    message.push('\n');
                }
                message.push_str(jawaban.trim());
            }
        }
        if let Some(failure) = failure {
            if !message.is_empty() {
                message.push('\n');
            }
            message.push_str(&failure);
        }
        if message.is_empty() {
            message = "Siap, Bos, sudah saya jalankan.".to_string();
        }
        let mut outcome = Outcome::new(transcript.to_string(), classification.to_string(), message);
        outcome.sumber = Some(tafsiran.sumber.to_string());
        Some(outcome)
    }

    /// Distilasi keberhasilan guru upgrade kepintaran ke otak
    /// lokal: sesudah ini kalimat serupa diselesaikan lokal.
    /// Bentuk lama ini menganggap langkah yang diberikan sudah
    /// terverifikasi penuh; pemanggil produksi memakai
    /// `distilasi_guru_bukti` dengan bukti run sebenarnya.
    pub fn distilasi_guru(&self, tujuan: &str, langkah: &[String]) -> bool {
        self.distilasi_guru_bukti(
            tujuan,
            langkah,
            &crate::pilar::BuktiSukses {
                total_langkah: langkah.len(),
                langkah_terverifikasi: langkah.len(),
                berhenti: false,
                replans: 0,
                undo_dilakukan: false,
            },
        )
    }

    /// Distilasi pilar 1: skill cache lokal hanya disimpan
    /// dari sukses penuh tanpa replan/undo (lihat
    /// `pilar::layak_distilasi`). Run yang tidak layak tetap
    /// sudah jalan; ia hanya tidak diajarkan ke otak lokal.
    pub fn distilasi_guru_bukti(
        &self,
        tujuan: &str,
        langkah: &[String],
        bukti: &crate::pilar::BuktiSukses,
    ) -> bool {
        if !crate::pilar::layak_distilasi(bukti) || langkah.len() != bukti.total_langkah {
            self.audit_best_effort(
                "distilasi_dilewati",
                &format!(
                    "total={} terverifikasi={} berhenti={} replans={} undo={}",
                    bukti.total_langkah,
                    bukti.langkah_terverifikasi,
                    u8::from(bukti.berhenti),
                    bukti.replans,
                    u8::from(bukti.undo_dilakukan)
                ),
            );
            return false;
        }
        let tersimpan = self
            .wave
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .distilasi_guru(tujuan, langkah, &self.app_names(), now_unix() as i64);
        if tersimpan {
            let meta = crate::pilar::meta_skill(tujuan, langkah, &self.app_names());
            self.audit_best_effort("distilasi_skill", &meta.label());
        }
        tersimpan
    }

    /// Catat observasi pencarian/DOM sebagai data tak
    /// tepercaya untuk loop replan (pilar 3). Audit hanya
    /// label sumber + taint, bukan isinya.
    pub fn catat_observasi(&self, observasi: crate::pilar::ObservasiTakTepercaya) {
        self.audit_best_effort(
            "observasi_taint",
            &format!(
                "sumber={} byte={} instruksi_mencurigakan={}",
                observasi.sumber.label(),
                observasi.teks.len(),
                u8::from(observasi.ada_instruksi_mencurigakan)
            ),
        );
        *self
            .observasi_terakhir
            .lock()
            .unwrap_or_else(|e| e.into_inner()) = Some((observasi, now_ms()));
    }

    /// Observasi terakhir yang masih segar (<=5 menit).
    pub fn observasi_terakhir(&self) -> Option<crate::pilar::ObservasiTakTepercaya> {
        let slot = self
            .observasi_terakhir
            .lock()
            .unwrap_or_else(|e| e.into_inner());
        match &*slot {
            Some((observasi, at_ms)) if now_ms().saturating_sub(*at_ms) <= 300_000 => {
                Some(observasi.clone())
            }
            _ => None,
        }
    }

    /// Ringkasan episodik relevan ter-ACL untuk prompt guru.
    pub fn ringkasan_episodik_untuk_guru(&self, goal: &str) -> Option<String> {
        let episodik = self
            .wave
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .ringkasan_episodik_untuk_guru(goal);
        // Butir konsolidasi idle yang relevan (pencarian hybrid
        // lokal) ikut kanal ACL yang sama: termasker, beberapa
        // baris, tanpa rahasia, dan hanya sebagai data konteks.
        let konsolidasi = crate::otak::konteks_konsolidasi_untuk_prompt(
            &self.konsolidasi_butir(),
            goal,
            now_unix() as i64,
        );
        // Memori titipan Bos (preferensi/fakta relevan/larangan)
        // wajib ikut konteks planner: tanpa ini planner
        // mengarang nilai slot dan bisa memilih aplikasi
        // terlarang.
        let memori = {
            let entri = self
                .memory
                .lock()
                .unwrap_or_else(|e| e.into_inner())
                .list(now_unix(), None)
                .unwrap_or_default();
            crate::otak::konteks_memori_untuk_prompt(&entri, goal)
        };
        let bagian: Vec<String> = [memori, episodik, konsolidasi]
            .into_iter()
            .flatten()
            .collect();
        if bagian.is_empty() {
            None
        } else {
            Some(crate::mandor::pangkas_konteks_baris(
                &bagian.join("\n"),
                1400,
            ))
        }
    }

    /// Daftar skill cache lokal + meta (HUD lihat/hapus).
    pub fn daftar_skill(&self) -> Vec<(String, crate::pilar::SkillMeta, Vec<String>)> {
        self.wave
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .daftar_skill(&self.app_names())
    }

    pub fn hapus_skill(&self, nama: &str) -> bool {
        let terhapus = self
            .wave
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .hapus_skill(nama);
        self.audit_best_effort(
            "skill_cache",
            &format!("aksi=hapus terhapus={}", u8::from(terhapus)),
        );
        terhapus
    }

    /// Daftar episode perintah termasker (HUD lihat/hapus).
    pub fn daftar_episode_perintah(&self) -> Vec<crate::learn::EpisodePerintah> {
        self.wave
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .daftar_episode_perintah()
    }

    pub fn hapus_episode_perintah(&self, id: u64) -> bool {
        let terhapus = self
            .wave
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .hapus_episode_perintah(id);
        self.audit_best_effort(
            "episode_perintah",
            &format!("aksi=hapus id={id} terhapus={}", u8::from(terhapus)),
        );
        terhapus
    }

    /// Keputusan hybrid tercatat audit (pilar 4): jalur, tier,
    /// kode alasan, rute asal. Tanpa isi tujuan.
    pub fn audit_hybrid(&self, keputusan: &crate::pilar::KeputusanHybrid, route_label: &str) {
        self.audit_best_effort(
            "hybrid_routing",
            &format!(
                "jalur={} tier={} alasan={} route={}",
                keputusan.jalur.label(),
                keputusan.tier.label(),
                keputusan.alasan,
                route_label
            ),
        );
    }

    /// Paket SoM untuk guru saat grounding struktural gagal
    /// (pilar 2): tangkap layar, OCR+blob, fusi tanda, overlay
    /// angka, redaksi sensitif, PNG terkompresi. Mode Privasi
    /// nyala dan planner bukan lokal = None (nol gambar
    /// keluar). Platform tanpa capture = None jujur.
    pub fn paket_som_untuk_guru(&self, planner_lokal: bool) -> Option<crate::pilar::PaketSom> {
        let privasi = self.privacy_state().on;
        if privasi && !planner_lokal {
            return None;
        }
        let image = crate::visual2::capture_screen().ok()?;
        let ocr = crate::visual2::recognize_text2(&image);
        let mut candidates = crate::visual2::candidates_from_ocr(&ocr.words);
        candidates.extend(crate::visual2::detect_blobs(&image));
        let marks = crate::visual2::fuse_candidates(
            candidates,
            image.width,
            image.height,
            &crate::visual2::FuseConfig::default(),
        );
        let paket = crate::pilar::buat_paket_som(&image, &marks, privasi && !planner_lokal)?;
        self.audit_best_effort(
            "vision_som",
            &format!(
                "tanda={} png_byte={} planner_lokal={}",
                paket.jumlah_tanda,
                paket.png_bytes,
                u8::from(planner_lokal)
            ),
        );
        Some(paket)
    }

    // ----------------------------------------------------------
    // Pilot Loop nyata (v0.9.6): MesinPilot + KlienVlm loopback
    // tersambung eksekutor sungguhan. Capture DXGI dengan
    // fallback GDI, kandidat UIA/DOM jalur cepat, fallback crop
    // SoM teredaksi ke VLM Ollama lokal, klik ber-checkpoint,
    // cooldown GetLastInputInfo, Berhenti Darurat memutus loop
    // + inferensi. Tanpa BLOCK/izin baru.
    // ----------------------------------------------------------

    /// Status pilot terakhir/sedang jalan untuk `/pilot/status`.
    pub fn pilot_status(&self) -> crate::pilot_runtime::StatusPilot {
        self.pilot_status
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .clone()
    }

    /// Ada tugas pilot yang sedang berjalan (untuk 409
    /// `/pilot/mulai` tanpa menunggu loop selesai).
    pub fn pilot_sedang_berjalan(&self) -> bool {
        self.pilot_berjalan
            .load(std::sync::atomic::Ordering::SeqCst)
    }

    /// Ada benchmark pilot nyata yang sedang berjalan
    /// (untuk 409 `/eval/pilot-nyata` tanpa menyentuh HUD).
    pub fn bench_sedang_berjalan(&self) -> bool {
        self.bench_pilot_berjalan
            .load(std::sync::atomic::Ordering::SeqCst)
    }

    /// Penanda jalan pilot/benchmark untuk tes rute server.
    #[cfg(test)]
    pub(crate) fn tandai_pilot_berjalan_untuk_uji(&self, pilot: bool, bench: bool) {
        self.pilot_berjalan
            .store(pilot, std::sync::atomic::Ordering::SeqCst);
        self.bench_pilot_berjalan
            .store(bench, std::sync::atomic::Ordering::SeqCst);
        self.capture_sibuk
            .store(pilot || bench, std::sync::atomic::Ordering::SeqCst);
    }

    /// Klaim capture/Ollama bersama: pilot dan benchmark
    /// saling eksklusif. Penjaga RAII melepas klaim + flag
    /// jalannya. None = sedang dipakai yang lain.
    fn klaim_capture(&self, pilot: bool) -> Option<PenjagaCapture<'_>> {
        use std::sync::atomic::Ordering;
        if self
            .capture_sibuk
            .compare_exchange(false, true, Ordering::SeqCst, Ordering::SeqCst)
            .is_err()
        {
            return None;
        }
        if pilot {
            self.pilot_berjalan.store(true, Ordering::SeqCst);
        } else {
            self.bench_pilot_berjalan.store(true, Ordering::SeqCst);
        }
        Some(PenjagaCapture { engine: self })
    }

    /// Jalankan satu tugas pilot nyata satu langkah: klik
    /// target berlabel, terverifikasi perubahan layar.
    /// Tujuan bebas dipakai sebagai konteks VLM; label target
    /// diturunkan dari `target_label` eksplisit atau tujuan.
    pub fn jalankan_pilot(
        &self,
        tujuan: &str,
        target_label: &str,
    ) -> Result<crate::pilot_runtime::LaporanTugasPilot, String> {
        let tujuan = tujuan.trim();
        let target = if target_label.trim().is_empty() {
            tujuan
        } else {
            target_label.trim()
        };
        if tujuan.is_empty() || target.is_empty() {
            return Err("tujuan dan label target pilot wajib diisi".to_string());
        }
        let rencana = crate::pilot_runtime::RencanaPilot {
            langkah: vec![crate::pilot_runtime::LangkahPilot::satu(tujuan, target)],
        };
        self.jalankan_rencana_pilot(&rencana)
    }

    /// Jalankan tugas pilot multi-langkah (1..=8 langkah
    /// klik, harapan per langkah, replan deterministik maks
    /// 2 amplop label, maks 12 klik, deadline tugas).
    /// Kill-switch Esc 2x/mouse fisik selama tugas membatalkan
    /// tugas saja (undo tugas tetap hidup); Berhenti Darurat
    /// tetap jalur penuhnya sendiri.
    pub fn jalankan_rencana_pilot(
        &self,
        rencana: &crate::pilot_runtime::RencanaPilot,
    ) -> Result<crate::pilot_runtime::LaporanTugasPilot, String> {
        use std::sync::atomic::Ordering;
        if self.is_stopped() {
            return Err("SEMAR sedang berhenti darurat; pilot dibekukan sampai reset.".to_string());
        }
        rencana.validasi()?;
        let Some(_penjaga) = self.klaim_capture(true) else {
            return Err(
                "pilot/benchmark lain sedang berjalan; tunggu selesai atau Berhenti Darurat"
                    .to_string(),
            );
        };
        let tugas_id = self.tugas_pilot_berikut.fetch_add(1, Ordering::SeqCst);
        let klien = crate::pilot::KlienVlm::nyata(crate::pilot::KonfigVlm::dari_env());
        let mut sumber = SumberPilotEngine {
            engine: self,
            sesi: crate::dxgi::SesiCapture::new(),
            elemen_terakhir: Vec::new(),
            origin_x: 0,
            origin_y: 0,
            info_grup: None,
            tanpa_checkpoint: false,
            tick_klik_sendiri: std::cell::Cell::new(None),
        };
        let darurat = self.bendera_berhenti();
        let abort_tugas = Arc::new(std::sync::atomic::AtomicBool::new(false));
        let pengawas = crate::daemon::mulai_pengawas_kill_switch(Arc::clone(&abort_tugas));
        let kill_switch_tersedia = pengawas.tersedia();
        let privasi = self.privacy_state().on;
        let abort = || darurat.load(Ordering::SeqCst) || abort_tugas.load(Ordering::SeqCst);
        let kode_abort = || {
            if darurat.load(Ordering::SeqCst) {
                "berhenti_darurat"
            } else {
                "dibatalkan_pengguna"
            }
        };
        let mut laporan = crate::pilot_runtime::jalankan_rencana_pilot(
            &mut sumber,
            &klien,
            rencana,
            tugas_id,
            crate::pilot::KonfigPilot::default(),
            &abort,
            &kode_abort,
            privasi,
            &mut |status| {
                let mut status = status.clone();
                status.kill_switch_tersedia = kill_switch_tersedia;
                *self.pilot_status.lock().unwrap_or_else(|e| e.into_inner()) = status;
            },
        );
        laporan.kill_switch_tersedia = kill_switch_tersedia;
        if let Some(pemicu) = pengawas.pemicu() {
            self.audit_best_effort(
                "pilot_batal_pengguna",
                &format!(
                    "pemicu={} tugas={} langkah_selesai={}",
                    pemicu.label(),
                    tugas_id,
                    laporan.langkah.iter().filter(|l| l.selesai).count()
                ),
            );
        }
        drop(pengawas);
        self.audit_best_effort(
            "pilot_nyata",
            &format!(
                "selesai={} kode={} tugas={} langkah={}/{} klik={} replan={} capture={} kill_switch={}",
                u8::from(laporan.selesai),
                laporan.kode_alasan,
                tugas_id,
                laporan.langkah.iter().filter(|l| l.selesai).count(),
                laporan.total_langkah,
                laporan.klik,
                laporan.replan,
                laporan.sumber_capture,
                u8::from(kill_switch_tersedia),
            ),
        );
        Ok(laporan)
    }

    /// Benchmark VLM lokal nyata (mock:false) dari engine:
    /// capture + warm-up + sampel per model, abort terikat
    /// Berhenti Darurat.
    pub fn bench_pilot_nyata(
        &self,
        model_banding: &[String],
        sampel: usize,
        tujuan: &str,
    ) -> crate::pilot_runtime::LaporanBenchPilot {
        // Single-flight bersama pilot: benchmark/pilot lain
        // ditolak jujur, tidak berebut capture/Ollama.
        let Some(_penjaga) = self.klaim_capture(false) else {
            return crate::pilot_runtime::LaporanBenchPilot {
                sumber_capture: "tidak_ada".to_string(),
                galat: Some("benchmark/pilot lain sedang berjalan; tunggu selesai".to_string()),
                model: Vec::new(),
            };
        };
        let abort = self.bendera_berhenti();
        crate::pilot_runtime::bench_pilot_nyata(
            &crate::pilot::KonfigVlm::dari_env(),
            model_banding,
            sampel.clamp(1, 50),
            if tujuan.trim().is_empty() {
                "klik tombol yang paling menonjol"
            } else {
                tujuan.trim()
            },
            &abort,
        )
    }

    // ----------------------------------------------------------
    // Pilar transaksional + konsolidasi memori idle.
    //
    // Tiap rencana (majemuk lokal, rencana guru, satu perintah
    // langsung) di-checkpoint snapshot ringannya sebelum jalan,
    // syarat pascanya dinilai mesin dari keadaan yang dibaca
    // ulang sesudah jalan, dan checkpoint-nya masuk tumpukan
    // undo untuk "batalkan langkah terakhir". Tidak ada
    // BLOCK/izin baru: perintah Bos tetap langsung jalan.
    // ----------------------------------------------------------

    /// Path persis yang disentuh eksekutor untuk satu aksi.
    fn resolve_path_transaksi(&self, action: &Action, path: &Path) -> PathBuf {
        match action {
            Action::WriteFile { .. } | Action::DeleteFile { .. } => self.delete_target_path(path),
            _ => {
                if path.is_absolute() {
                    path.to_path_buf()
                } else if path
                    .components()
                    .any(|c| matches!(c, std::path::Component::ParentDir))
                {
                    // Keluar sandbox lewat ".." tidak dibaca
                    // snapshot-nya: syarat dinilai atas nama berkas
                    // di sandbox dan eksekutornya sendiri yang
                    // menolak/menerima apa adanya.
                    self.sandbox.root().join(
                        path.file_name()
                            .map(PathBuf::from)
                            .unwrap_or_else(|| PathBuf::from("tanpa-nama")),
                    )
                } else {
                    self.sandbox.root().join(path)
                }
            }
        }
    }

    /// Snapshot satu berkas: isi utuh hanya berkas biasa dalam
    /// batas; yang lebih besar di-hash saja; symlink/folder
    /// tidak diikuti isinya.
    fn snapshot_berkas(
        &self,
        path: &Path,
        sisa_anggaran_isi: &mut usize,
    ) -> crate::transaksi::BerkasSnapshot {
        use crate::transaksi::BerkasSnapshot;
        let meta = match std::fs::symlink_metadata(path) {
            Ok(meta) => meta,
            Err(_) => {
                return BerkasSnapshot {
                    path: path.to_path_buf(),
                    ada: false,
                    ukuran: 0,
                    hash: None,
                    isi: None,
                    terpotong: false,
                }
            }
        };
        if meta.file_type().is_symlink() || !meta.is_file() {
            return BerkasSnapshot {
                path: path.to_path_buf(),
                ada: true,
                ukuran: meta.len(),
                hash: None,
                isi: None,
                terpotong: true,
            };
        }
        let ukuran = meta.len();
        // Hash hanya sampai 4 MiB: checkpoint ringan, bukan salinan.
        if ukuran > 4 * 1024 * 1024 {
            return BerkasSnapshot {
                path: path.to_path_buf(),
                ada: true,
                ukuran,
                hash: None,
                isi: None,
                terpotong: true,
            };
        }
        let mut options = OpenOptions::new();
        options.read(true);
        #[cfg(unix)]
        {
            use std::os::unix::fs::OpenOptionsExt;
            options
                .custom_flags(crate::sandbox::oflags::NOFOLLOW | crate::sandbox::oflags::NONBLOCK);
        }
        #[cfg(windows)]
        {
            use std::os::windows::fs::OpenOptionsExt;
            options.custom_flags(0x0020_0000);
        }
        let bytes = options.open(path).and_then(|file| {
            use std::io::Read;
            let mut buf = Vec::new();
            file.take(ukuran.saturating_add(1)).read_to_end(&mut buf)?;
            Ok(buf)
        });
        match bytes {
            Ok(bytes) if bytes.len() as u64 == ukuran => {
                let hash = crate::sha256::sha256_hex(&bytes);
                let simpan_isi = bytes.len() <= crate::transaksi::MAKS_ISI_CHECKPOINT
                    && bytes.len() <= *sisa_anggaran_isi;
                if simpan_isi {
                    *sisa_anggaran_isi -= bytes.len();
                }
                BerkasSnapshot {
                    path: path.to_path_buf(),
                    ada: true,
                    ukuran,
                    hash: Some(hash),
                    isi: simpan_isi.then_some(bytes),
                    terpotong: !simpan_isi,
                }
            }
            _ => BerkasSnapshot {
                path: path.to_path_buf(),
                ada: true,
                ukuran,
                hash: None,
                isi: None,
                terpotong: true,
            },
        }
    }

    /// Snapshot ringan target sekumpulan aksi: berkas target,
    /// clipboard bila disentuh, tab/jendela, volume, pengaturan.
    fn snapshot_ringan(&self, actions: &[Action]) -> crate::transaksi::SnapshotRingan {
        self.snapshot_ringan_dengan(actions, false)
    }

    /// Snapshot checkpoint klik pilot: fokus tab/jendela +
    /// clipboard dipaksa ikut walau aksi ClickMouse tidak
    /// menandainya, supaya undo tugas memulihkannya.
    fn snapshot_ringan_pilot(&self, actions: &[Action]) -> crate::transaksi::SnapshotRingan {
        self.snapshot_ringan_dengan(actions, true)
    }

    fn snapshot_ringan_dengan(
        &self,
        actions: &[Action],
        paksa_tab_clipboard: bool,
    ) -> crate::transaksi::SnapshotRingan {
        use crate::transaksi::{ClipboardSnapshot, SnapshotRingan, TabSnapshot};
        let mut target = crate::transaksi::target_checkpoint(actions);
        if paksa_tab_clipboard {
            target.tab = true;
            target.clipboard = true;
        }
        let mut snapshot = SnapshotRingan::default();
        let mut sisa = crate::transaksi::MAKS_TOTAL_ISI_CHECKPOINT;
        let mut path_terlihat: Vec<PathBuf> = Vec::new();
        for action in actions {
            for mentah in crate::transaksi::target_checkpoint(std::slice::from_ref(action)).berkas {
                let resolved = self.resolve_path_transaksi(action, &mentah);
                if path_terlihat.contains(&resolved) {
                    continue;
                }
                path_terlihat.push(resolved.clone());
                snapshot
                    .berkas
                    .push(self.snapshot_berkas(&resolved, &mut sisa));
            }
        }
        if target.clipboard {
            snapshot.clipboard = Some(match self.desktop.read_clipboard() {
                Ok(teks) if teks.len() <= crate::transaksi::MAKS_CLIPBOARD_CHECKPOINT => {
                    ClipboardSnapshot::Terbaca(teks)
                }
                _ => ClipboardSnapshot::TidakTerbaca,
            });
        }
        if target.tab {
            if let Ok(windows) = self.desktop.windows() {
                for window in &windows {
                    *snapshot
                        .aplikasi_jendela
                        .entry(window.app.to_ascii_lowercase())
                        .or_insert(0) += 1;
                    if window.focused && snapshot.tab.is_none() {
                        snapshot.tab = Some(TabSnapshot {
                            app: window.app.clone(),
                            window_id: window.id.clone(),
                            judul_hash: crate::sha256::sha256_hex(window.title.as_bytes()),
                        });
                    }
                }
            }
        }
        if target.volume {
            snapshot.volume = self
                .desktop
                .volume_status()
                .ok()
                .map(|v| (v.percent, v.muted));
        }
        for action in actions {
            let nilai = match action {
                Action::Daily(DailyAction::BrightnessSet { .. }) => {
                    self.desktop.brightness_percent().ok().map(i64::from)
                }
                Action::Daily(DailyAction::DarkMode { .. }) => {
                    self.desktop.dark_mode_status().ok().map(i64::from)
                }
                Action::Daily(DailyAction::Radio { target, .. }) => {
                    self.desktop.radio_status(*target).ok().map(i64::from)
                }
                _ => None,
            };
            if nilai.is_some() {
                snapshot.pengaturan = nilai;
                break;
            }
        }
        snapshot
    }

    /// Syarat pasca sekumpulan aksi terhadap snapshot sebelum.
    fn syarat_rencana(
        &self,
        actions: &[Action],
        sebelum: &crate::transaksi::SnapshotRingan,
    ) -> Vec<crate::transaksi::SyaratPasca> {
        let mut syarat = Vec::new();
        for action in actions {
            let mut syarat_aksi = crate::transaksi::syarat_dari_aksi(action, sebelum, &|path| {
                self.resolve_path_transaksi(action, path)
            });
            // Buka Chrome: post-condition-nya jendela Chrome
            // non-picker terbukti ada (diverifikasi mesin saat
            // membuka, fokus dicoba ulang di sana), bukan fokus
            // sempurna. Syarat fokus generik pernah menggagalkan
            // "buka chrome" di laptop Bos walau jendelanya ada.
            if matches!(action, Action::OpenApp { name } | Action::RunApp { name }
                if name.eq_ignore_ascii_case("chrome"))
            {
                syarat_aksi
                    .retain(|s| !matches!(s, crate::transaksi::SyaratPasca::FokusAplikasi { .. }));
                syarat_aksi.push(crate::transaksi::SyaratPasca::TidakTerukur {
                    kind: "open_app",
                    alasan: "jendela Chrome non-picker diverifikasi mesin, fokus tidak disyaratkan",
                });
            }
            syarat.extend(syarat_aksi);
        }
        syarat
    }

    /// Aksi kebalikan satu langkah, termasuk yang hanya diketahui
    /// mesin sesudah eksekusi (id pengingat, ekspansi alias lama).
    fn kebalikan_dari(&self, action: &Action, before: &ObservedState) -> Option<Action> {
        let inverse = match action {
            Action::Daily(DailyAction::ReminderCreate { .. }) => self
                .last_reminder_id
                .lock()
                .unwrap_or_else(|e| e.into_inner())
                .map(|id| Action::Daily(DailyAction::ReminderCancel { id })),
            Action::Daily(DailyAction::AliasRemove { name }) => self
                .last_alias_removed
                .lock()
                .unwrap_or_else(|e| e.into_inner())
                .clone()
                .filter(|(removed, _)| removed == name)
                .map(|(name, expansion)| {
                    Action::Daily(DailyAction::AliasCreate { name, expansion })
                }),
            _ => inverse_action(action, before),
        }?;
        match inverse {
            Action::FocusApp { name } => {
                let lowered = name.to_ascii_lowercase();
                self.apps
                    .contains_key(&lowered)
                    .then_some(Action::FocusApp { name: lowered })
            }
            Action::OpenApp { name } => {
                let lowered = name.to_ascii_lowercase();
                self.apps
                    .contains_key(&lowered)
                    .then_some(Action::OpenApp { name: lowered })
            }
            other => Some(other),
        }
    }

    /// Masukkan checkpoint transaksi ke tumpukan undo. Hanya
    /// transaksi yang mengubah keadaan; audit hanya hitungan,
    /// label jenis, dan vonis — tidak pernah isi.
    fn catat_checkpoint(
        &self,
        aksi: Vec<Action>,
        sebelum: crate::transaksi::SnapshotRingan,
        sesudah: &crate::transaksi::SnapshotRingan,
        syarat: Vec<crate::transaksi::SyaratPasca>,
        vonis: &crate::transaksi::VonisPasca,
        kebalikan: Vec<Action>,
    ) -> Option<u64> {
        // Klik pilot lewat perintah klik biasa membawa info
        // grupnya selama klik itu dieksekusi.
        let info = if aksi.iter().any(|a| matches!(a, Action::ClickMouse { .. })) {
            self.pilot_info_klik
                .lock()
                .unwrap_or_else(|e| e.into_inner())
                .clone()
        } else {
            None
        };
        self.catat_checkpoint_grup(aksi, sebelum, sesudah, syarat, vonis, kebalikan, info)
    }

    #[allow(clippy::too_many_arguments)]
    fn catat_checkpoint_grup(
        &self,
        aksi: Vec<Action>,
        sebelum: crate::transaksi::SnapshotRingan,
        sesudah: &crate::transaksi::SnapshotRingan,
        syarat: Vec<crate::transaksi::SyaratPasca>,
        vonis: &crate::transaksi::VonisPasca,
        kebalikan: Vec<Action>,
        info_grup: Option<crate::transaksi::InfoGrupCheckpoint>,
    ) -> Option<u64> {
        if !aksi.iter().any(crate::transaksi::aksi_mengubah) || self.is_stopped() {
            return None;
        }
        let label = crate::transaksi::label_transaksi(&aksi);
        let checkpoint = crate::transaksi::Checkpoint {
            id: 0,
            label: label.clone(),
            at_ms: now_ms(),
            epoch: self.stop_epoch(),
            aksi,
            sebelum,
            sesudah: sesudah.tanpa_isi(),
            syarat,
            vonis: vonis.status,
            kebalikan,
            grup: info_grup.as_ref().map(|info| info.grup),
            kebalikan_label: info_grup
                .as_ref()
                .and_then(|info| info.kebalikan_label.clone()),
            kompensasi_selesai: false,
            label_langkah: info_grup.and_then(|info| info.label_langkah),
        };
        let id = self
            .transaksi
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .dorong(checkpoint, now_ms());
        self.audit_best_effort(
            "transaksi",
            &format!(
                "checkpoint={id} label={label} vonis={} terverifikasi={} gagal={} tidak_terukur={}",
                vonis.status.label(),
                vonis.terverifikasi,
                vonis.gagal,
                vonis.tidak_terukur
            ),
        );
        Some(id)
    }

    /// Ringkasan tumpukan undo transaksi untuk panel:
    /// (id, label, cap ms, vonis) tanpa isi apa pun.
    pub fn transaksi_ringkasan(&self) -> Vec<(u64, String, u64, crate::transaksi::StatusPasca)> {
        self.transaksi
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .ringkasan()
    }

    /// Tulis ulang byte berkas saat pemulihan checkpoint, dengan
    /// penjaga yang sama seperti tulis berkas biasa (tanpa
    /// mengikuti symlink, berkas internal SEMAR ditolak).
    fn tulis_bytes_pulih(&self, path: &Path, isi: &[u8]) -> Result<(), String> {
        self.reject_semar_internal_path(path, false)?;
        if let Some(parent) = path.parent() {
            if !parent.as_os_str().is_empty() && !parent.is_dir() {
                return Err(format!("direktori induk tidak ada: {}", parent.display()));
            }
        }
        if std::fs::symlink_metadata(path)
            .map(|meta| meta.file_type().is_symlink() || meta.is_dir())
            .unwrap_or(false)
        {
            return Err(format!(
                "tujuan pulih {} symlink/folder; tidak ditimpa",
                path.display()
            ));
        }
        let mut options = OpenOptions::new();
        options.write(true).create(true);
        #[cfg(unix)]
        {
            use std::os::unix::fs::OpenOptionsExt;
            options.custom_flags(crate::sandbox::oflags::NOFOLLOW);
        }
        #[cfg(windows)]
        {
            use std::os::windows::fs::OpenOptionsExt;
            options.custom_flags(0x0020_0000);
        }
        let mut file = options
            .open(path)
            .map_err(|e| format!("gagal menulis pulih {}: {e}", path.display()))?;
        file.set_len(0)
            .and_then(|()| file.write_all(isi))
            .and_then(|()| file.sync_all())
            .map_err(|e| format!("gagal menulis pulih {}: {e}", path.display()))?;
        // Baca ulang: pemulihan wajib terbukti, bukan diklaim.
        let terbaca = std::fs::read(path)
            .map_err(|e| format!("pulih {} tidak terbaca ulang: {e}", path.display()))?;
        if terbaca != isi {
            return Err(format!(
                "pulih {} tidak terverifikasi: isi terbaca berbeda",
                path.display()
            ));
        }
        Ok(())
    }

    /// Eksekusi rencana pulih satu checkpoint (snapshot
    /// berkas/clipboard/fokus/volume + aksi kebalikan) dan
    /// verifikasi akhir terhadap keadaan sebelum. Tidak
    /// menyentuh tumpukan: pemanggil memutuskan dorong
    /// kembali atau tidak.
    fn pulihkan_checkpoint(
        &self,
        checkpoint: &crate::transaksi::Checkpoint,
    ) -> HasilPulihCheckpoint {
        use crate::transaksi::LangkahPulih;
        let sekarang = if checkpoint.grup.is_some() {
            self.snapshot_ringan_pilot(&checkpoint.aksi)
        } else {
            self.snapshot_ringan(&checkpoint.aksi)
        };
        let rencana = crate::transaksi::rencana_pulih(checkpoint, &sekarang);
        let mut berhasil: Vec<String> = Vec::new();
        let mut gagal: Vec<String> = Vec::new();
        let mut catatan: Vec<String> = Vec::new();
        for langkah in &rencana {
            let hasil: Result<(), String> = match langkah {
                LangkahPulih::TulisUlang { path, isi } => self.tulis_bytes_pulih(path, isi),
                LangkahPulih::HapusBaru { path } => {
                    self.execute_delete_file(path, false, None).map(|_| ())
                }
                LangkahPulih::Clipboard { teks } => {
                    self.desktop.copy_to_clipboard(teks).and_then(|()| {
                        match self.desktop.read_clipboard() {
                            Ok(terbaca) if terbaca == *teks => Ok(()),
                            Ok(_) => Err("clipboard pulih tidak terverifikasi terbaca".into()),
                            Err(_) => Ok(()),
                        }
                    })
                }
                LangkahPulih::FokusJendela { app, window_id } => {
                    let aktif = self
                        .desktop
                        .activate_window(window_id)
                        .or_else(|_| self.desktop.focus_app(app));
                    aktif.and_then(|()| {
                        let fokus = self
                            .desktop
                            .windows()
                            .ok()
                            .and_then(|ws| ws.into_iter().find(|w| w.focused));
                        match fokus {
                            Some(window) if window.app.eq_ignore_ascii_case(app) => Ok(()),
                            Some(_) => {
                                Err("fokus pulih tidak terverifikasi di aplikasi asal".into())
                            }
                            None => Ok(()),
                        }
                    })
                }
                LangkahPulih::Volume { persen, bisu } => {
                    let persen_u8 = u8::try_from(*persen).unwrap_or(100);
                    let mut hasil = self.desktop.set_volume_percent(persen_u8);
                    if hasil.is_ok() {
                        if let Ok(kini) = self.desktop.volume_status() {
                            if *bisu && !kini.muted {
                                hasil = self.desktop.volume(VolumeAction::Mute);
                            } else if !*bisu && kini.muted {
                                hasil = self.desktop.volume(VolumeAction::Unmute);
                            }
                        }
                    }
                    hasil
                }
                LangkahPulih::Kebalikan { aksi } => {
                    let _suppress = FlagGuard::set(&SUPPRESS_RECEIPT, true);
                    let _undo = FlagGuard::set(&SUPPRESS_UNDO_ENTRY, true);
                    if classify_action(aksi) == Classification::Risky {
                        self.execute_risky(aksi.clone()).map(|_| ())
                    } else {
                        let pesan = self.execute_trivial_inner(aksi);
                        if pesan.starts_with("Gagal:") {
                            Err(pesan)
                        } else {
                            Ok(())
                        }
                    }
                }
                LangkahPulih::TidakBisa { alasan } => {
                    catatan.push(alasan.clone());
                    continue;
                }
            };
            match hasil {
                Ok(()) => berhasil.push(langkah.label()),
                Err(alasan) => gagal.push(format!("{}: {alasan}", langkah.label())),
            }
        }
        // Verifikasi akhir terhadap keadaan sebelum transaksi.
        let akhir = if checkpoint.grup.is_some() {
            self.snapshot_ringan_pilot(&checkpoint.aksi)
        } else {
            self.snapshot_ringan(&checkpoint.aksi)
        };
        let mut terverifikasi = 0usize;
        let mut belum = 0usize;
        for awal in &checkpoint.sebelum.berkas {
            let kini = akhir.berkas_di(&awal.path);
            let sama = match (awal.ada, kini) {
                (false, Some(kini)) => !kini.ada,
                (false, None) => true,
                (true, Some(kini)) => {
                    kini.ada
                        && match (&awal.hash, &kini.hash) {
                            (Some(a), Some(b)) => a == b,
                            _ => kini.ukuran == awal.ukuran,
                        }
                }
                (true, None) => false,
            };
            if sama {
                terverifikasi += 1;
            } else {
                belum += 1;
            }
        }
        if let Some(crate::transaksi::ClipboardSnapshot::Terbaca(teks)) =
            &checkpoint.sebelum.clipboard
        {
            if matches!(
                &akhir.clipboard,
                Some(crate::transaksi::ClipboardSnapshot::Terbaca(kini)) if kini == teks
            ) {
                terverifikasi += 1;
            } else {
                belum += 1;
            }
        }
        HasilPulihCheckpoint {
            berhasil,
            gagal,
            catatan,
            terverifikasi,
            belum,
        }
    }

    /// Batalkan langkah/rencana terakhir dari checkpoint
    /// transaksi. `None` bila tumpukan kosong/kedaluwarsa:
    /// pemanggil jatuh ke undo lama.
    fn batalkan_transaksi_terakhir(&self, transcript: &str) -> Option<Outcome> {
        let checkpoint = self
            .transaksi
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .ambil_terakhir(now_ms(), self.stop_epoch())?;
        let HasilPulihCheckpoint {
            berhasil,
            gagal,
            catatan,
            terverifikasi,
            belum,
        } = self.pulihkan_checkpoint(&checkpoint);
        if gagal.is_empty() && catatan.is_empty() && belum == 0 {
            // Selesai utuh: checkpoint tidak kembali ke tumpukan.
        } else {
            // Gagal sebagian: checkpoint kembali supaya Bos bisa
            // mengulang perintah batalnya; rencana pulih dihitung
            // ulang dari keadaan terbaru, jadi idempoten.
            self.transaksi
                .lock()
                .unwrap_or_else(|e| e.into_inner())
                .dorong_kembali(checkpoint.clone());
        }
        *self.last_repeat.lock().unwrap_or_else(|e| e.into_inner()) = None;
        self.audit_best_effort(
            "transaksi_batal",
            &format!(
                "checkpoint={} label={} berhasil={} gagal={} catatan={} terverifikasi={} belum={}",
                checkpoint.id,
                checkpoint.label,
                berhasil.len(),
                gagal.len(),
                catatan.len(),
                terverifikasi,
                belum
            ),
        );
        let mut pesan = if berhasil.is_empty() && gagal.is_empty() && catatan.is_empty() {
            format!(
                "Langkah terakhir ({}) sudah sama dengan keadaan sebelumnya, Bos; tidak ada yang perlu dipulihkan. Terverifikasi: {terverifikasi} target cocok.",
                checkpoint.label
            )
        } else {
            format!(
                "Dibatalkan langkah terakhir ({}, checkpoint #{}): {} pemulihan berhasil, terverifikasi {terverifikasi} target kembali seperti sebelum.",
                checkpoint.label,
                checkpoint.id,
                berhasil.len()
            )
        };
        if !berhasil.is_empty() {
            pesan.push_str(&format!(" Dipulihkan: {}.", berhasil.join("; ")));
        }
        if !gagal.is_empty() {
            pesan.push_str(&format!(
                " Gagal sebagian: {}. Checkpoint disimpan lagi; ulangi 'batalkan langkah terakhir' untuk mencoba sisanya.",
                gagal.join("; ")
            ));
        }
        if !catatan.is_empty() {
            pesan.push_str(&format!(" Catatan: {}.", catatan.join("; ")));
        }
        if belum > 0 && gagal.is_empty() && catatan.is_empty() {
            pesan.push_str(&format!(
                " {belum} target belum terbukti kembali seperti sebelum."
            ));
        }
        Some(Outcome::new(
            transcript.to_string(),
            "SEPELE".to_string(),
            pesan,
        ))
    }

    /// Perintah Bos membatalkan langkah terakhir (panel/CLI).
    pub fn batalkan_langkah_terakhir(&self) -> Outcome {
        let _gate = self.gate.lock().unwrap_or_else(|e| e.into_inner());
        if self.is_stopped() {
            return Outcome::new(
                "batalkan langkah terakhir".to_string(),
                "GAGAL".to_string(),
                "Gagal: SEMAR sedang berhenti darurat. Reset dulu untuk mengaktifkan lagi."
                    .to_string(),
            );
        }
        self.batalkan_transaksi_terakhir("batalkan langkah terakhir")
            .unwrap_or_else(|| {
                Outcome::new(
                    "batalkan langkah terakhir".to_string(),
                    "SEPELE".to_string(),
                    "Belum ada langkah terakhir yang bisa dibatalkan, Bos.".to_string(),
                )
            })
    }

    /// Perintah Bos membatalkan seluruh tugas pilot terakhir
    /// (panel/CLI): checkpoint bergrup teratas tanpa selingan.
    pub fn batalkan_tugas_terakhir(&self) -> Outcome {
        if self.is_stopped() {
            return Outcome::new(
                "batalkan tugas terakhir".to_string(),
                "GAGAL".to_string(),
                "Gagal: SEMAR sedang berhenti darurat. Reset dulu untuk mengaktifkan lagi."
                    .to_string(),
            );
        }
        self.batalkan_tugas_pilot("batalkan tugas terakhir")
    }

    /// Undo tugas pilot: (1) kebalikan kompensasi terdeklarasi
    /// diklik urutan terbalik terverifikasi harapan label asal
    /// muncul lagi, tanpa checkpoint baru; (2) rencana pulih
    /// snapshot (fokus+clipboard awal) per checkpoint dari
    /// yang terbaru. Langkah tanpa kebalikan dilaporkan
    /// tidak terpulihkan — dampak internal aplikasi dari klik
    /// (kirim/hapus di server) jujur tidak bisa di-undo mesin.
    /// Gagal eksekusi sebagian: grup didorong kembali (yang
    /// kompensasinya sudah berhasil ditandai selesai) supaya
    /// Bos bisa mengulang. Gerbang serial tidak dipegang
    /// selama kompensasi (kliknya lewat perintah biasa);
    /// fase snapshot memegangnya.
    fn batalkan_tugas_pilot(&self, transcript: &str) -> Outcome {
        use std::sync::atomic::Ordering;
        let mut grup = match self
            .transaksi
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .ambil_grup_teratas(now_ms(), self.stop_epoch())
        {
            Ok(grup) => grup,
            Err(alasan) => {
                return Outcome::new(
                    transcript.to_string(),
                    "SEPELE".to_string(),
                    format!("Tidak bisa membatalkan tugas terakhir, Bos: {alasan}."),
                );
            }
        };
        let grup_id = grup.first().and_then(|c| c.grup).unwrap_or(0);
        let mut berhasil: Vec<String> = Vec::new();
        let mut gagal: Vec<String> = Vec::new();
        let mut tidak_terpulihkan: Vec<String> = Vec::new();

        // (1) Kompensasi terbalik. Klik ulang langkah yang
        // sama (replan) bisa meninggalkan kebalikan berurutan
        // identik: satu klik kompensasi cukup untuk semuanya,
        // sisanya ditandai selesai bersamanya.
        let mut kompensasi: Vec<(Vec<usize>, String, Option<String>)> = Vec::new();
        for (indeks, checkpoint) in grup.iter().enumerate().rev() {
            let Some(label) = checkpoint.kebalikan_label.clone() else {
                continue;
            };
            let asal = checkpoint.label_langkah.clone();
            if let Some((indeks_grup, label_sama, asal_sama)) = kompensasi.last_mut() {
                if *label_sama == label && *asal_sama == asal {
                    indeks_grup.push(indeks);
                    continue;
                }
            }
            kompensasi.push((vec![indeks], label, asal));
        }
        for checkpoint in &grup {
            if crate::transaksi::langkah_tanpa_kebalikan(checkpoint) {
                tidak_terpulihkan.push(format!(
                    "langkah {:?} tanpa kebalikan terdeklarasi",
                    checkpoint.label_langkah.as_deref().unwrap_or("klik")
                ));
            }
        }
        // Pengawas kill-switch + bendera abort hidup sepanjang
        // undo (kompensasi DAN fase snapshot), bukan hanya di
        // dalam blok kompensasi: Berhenti Darurat / Esc 2x /
        // mouse fisik di tengah kompensasi juga wajib
        // menghentikan pemulihan fokus/clipboard sesudahnya.
        let darurat = self.bendera_berhenti();
        let abort_tugas = Arc::new(std::sync::atomic::AtomicBool::new(false));
        let pengawas = crate::daemon::mulai_pengawas_kill_switch(Arc::clone(&abort_tugas));
        if !kompensasi.is_empty() {
            if let Some(_penjaga) = self.klaim_capture(true) {
                let klien = crate::pilot::KlienVlm::nyata(crate::pilot::KonfigVlm::dari_env());
                let mut sumber = SumberPilotEngine {
                    engine: self,
                    sesi: crate::dxgi::SesiCapture::new(),
                    elemen_terakhir: Vec::new(),
                    origin_x: 0,
                    origin_y: 0,
                    info_grup: None,
                    tanpa_checkpoint: true,
                    tick_klik_sendiri: std::cell::Cell::new(None),
                };
                let abort = || darurat.load(Ordering::SeqCst) || abort_tugas.load(Ordering::SeqCst);
                let kode_abort = || {
                    if darurat.load(Ordering::SeqCst) {
                        "berhenti_darurat"
                    } else {
                        "dibatalkan_pengguna"
                    }
                };
                // Grup bisa berisi sampai 12 klik berkebalikan,
                // rencana pilot maks 8 langkah: jalankan
                // kompensasi per potongan <=8 berurutan.
                for potongan in kompensasi.chunks(crate::pilot_runtime::MAKS_LANGKAH_PILOT) {
                    let rencana = crate::pilot_runtime::RencanaPilot {
                        langkah: potongan
                            .iter()
                            .map(|(_, label, asal)| crate::pilot_runtime::LangkahPilot {
                                tujuan: format!("klik {label} untuk membatalkan tugas pilot"),
                                target_label: label.clone(),
                                harapan: match asal {
                                    Some(asal) => {
                                        crate::pilot_runtime::HarapanLangkah::LabelMuncul(
                                            asal.clone(),
                                        )
                                    }
                                    None => crate::pilot_runtime::HarapanLangkah::WilayahBerubah,
                                },
                                kebalikan_label: None,
                                alternatif_label: None,
                            })
                            .collect(),
                    };
                    let tugas_kompensasi = self.tugas_pilot_berikut.fetch_add(1, Ordering::SeqCst);
                    let laporan = crate::pilot_runtime::jalankan_rencana_pilot(
                        &mut sumber,
                        &klien,
                        &rencana,
                        tugas_kompensasi,
                        crate::pilot::KonfigPilot::default(),
                        &abort,
                        &kode_abort,
                        self.privacy_state().on,
                        &mut |status| {
                            let mut status = status.clone();
                            status.kill_switch_tersedia = pengawas.tersedia();
                            *self.pilot_status.lock().unwrap_or_else(|e| e.into_inner()) = status;
                        },
                    );
                    for hasil in &laporan.langkah {
                        let (indeks_grup, label, _) = &potongan[hasil.indeks];
                        if hasil.selesai {
                            berhasil.push(format!("kompensasi klik {label:?} terverifikasi"));
                            // Sudah terkompensasi: ulangan undo
                            // tidak mengkliknya lagi.
                            for indeks in indeks_grup {
                                grup[*indeks].kebalikan_label = None;
                                grup[*indeks].kompensasi_selesai = true;
                            }
                        } else {
                            gagal.push(format!("kompensasi klik {label:?}: {}", hasil.alasan));
                        }
                    }
                    if laporan.langkah.len() < potongan.len() {
                        gagal.push(format!(
                            "kompensasi berhenti sebelum semua langkah: {}",
                            laporan.alasan
                        ));
                        break;
                    }
                    if !laporan.selesai {
                        break;
                    }
                }
            } else {
                gagal.push(
                    "pilot/benchmark lain sedang berjalan; kompensasi tidak dijalankan".to_string(),
                );
            }
        }

        // (2) Snapshot fokus+clipboard per checkpoint, terbaru
        // dulu; yang terlama terakhir menentukan keadaan akhir
        // = awal tugas. Fase ini membajak fokus + clipboard,
        // jadi abort yang datang di tengah kompensasi (atau di
        // tengah fase ini) melewatinya sepenuhnya: grup
        // didorong kembali lewat jalur gagal di bawah, fokus
        // dan clipboard Bos tidak disentuh sesudah ia
        // menghentikan aksi.
        let mut terverifikasi = 0usize;
        let mut belum = 0usize;
        let abort_undo = || darurat.load(Ordering::SeqCst) || abort_tugas.load(Ordering::SeqCst);
        {
            let _gate = self.gate.lock().unwrap_or_else(|e| e.into_inner());
            let (hasil_semua, dihentikan) =
                crate::transaksi::pulihkan_snapshot_grup(&grup, &abort_undo, |checkpoint| {
                    self.pulihkan_checkpoint(checkpoint)
                });
            if dihentikan {
                gagal.push(
                    if hasil_semua.is_empty() {
                        "pemulihan fokus/clipboard dilewati: undo dihentikan Bos (berhenti darurat/kill-switch)"
                    } else {
                        "pemulihan fokus/clipboard berhenti di tengah: undo dihentikan Bos (berhenti darurat/kill-switch)"
                    }
                    .to_string(),
                );
            }
            for hasil in hasil_semua {
                berhasil.extend(hasil.berhasil);
                gagal.extend(hasil.gagal);
                tidak_terpulihkan.extend(hasil.catatan);
                terverifikasi += hasil.terverifikasi;
                belum += hasil.belum;
            }
        }
        drop(pengawas);

        if !gagal.is_empty() {
            self.transaksi
                .lock()
                .unwrap_or_else(|e| e.into_inner())
                .dorong_kembali_banyak(grup);
        }
        *self.last_repeat.lock().unwrap_or_else(|e| e.into_inner()) = None;
        self.audit_best_effort(
            "pilot_undo_tugas",
            &format!(
                "grup={grup_id} berhasil={} gagal={} tidak_terpulihkan={} terverifikasi={} belum={}",
                berhasil.len(),
                gagal.len(),
                tidak_terpulihkan.len(),
                terverifikasi,
                belum
            ),
        );
        let mut pesan = format!(
            "Dibatalkan tugas pilot terakhir (grup #{grup_id}): {} pemulihan berhasil, terverifikasi {terverifikasi} target kembali seperti sebelum tugas.",
            berhasil.len()
        );
        if !berhasil.is_empty() {
            pesan.push_str(&format!(" Dipulihkan: {}.", berhasil.join("; ")));
        }
        if !tidak_terpulihkan.is_empty() {
            pesan.push_str(&format!(
                " Tidak terpulihkan: {}.",
                tidak_terpulihkan.join("; ")
            ));
        }
        if !gagal.is_empty() {
            pesan.push_str(&format!(
                " Gagal sebagian: {}. Checkpoint grup disimpan lagi; ulangi 'batalkan tugas terakhir' untuk mencoba sisanya.",
                gagal.join("; ")
            ));
        }
        if belum > 0 && gagal.is_empty() {
            pesan.push_str(&format!(
                " {belum} target belum terbukti kembali seperti sebelum tugas."
            ));
        }
        Outcome::new(transcript.to_string(), "SEPELE".to_string(), pesan)
    }

    /// Jalankan satu putaran konsolidasi memori sekarang juga:
    /// episode termasker -> fakta/preferensi/kebiasaan + graf,
    /// diterapkan ke memori berlapis tanpa menimpa titipan Bos,
    /// dan disimpan persisten di sandbox.
    pub fn konsolidasi_memori_sekarang(&self) -> String {
        let sekarang_unix = now_unix() as i64;
        let episode = self.daftar_episode_perintah();
        let (kunci_titipan, kunci_turunan_lama) = {
            let turunan = self
                .konsolidasi
                .lock()
                .unwrap_or_else(|e| e.into_inner())
                .kunci_turunan
                .clone();
            let titipan = self
                .memory
                .lock()
                .unwrap_or_else(|e| e.into_inner())
                .list(now_unix(), None)
                .map(|entri| {
                    entri
                        .into_iter()
                        .map(|e| e.key)
                        .filter(|kunci| !turunan.contains(kunci))
                        .collect::<Vec<_>>()
                })
                .unwrap_or_default();
            (titipan, turunan)
        };
        let laporan = crate::konsolidasi::konsolidasi_episode(
            &episode,
            &kunci_titipan,
            sekarang_unix,
            self.tz_offset_minutes(),
        );
        // Terapkan ke memori berlapis: preferensi ke lapisan
        // preferensi, fakta/kebiasaan ke lapisan fakta, semua
        // dengan TTL butirnya. Kunci turunan lama diperbarui,
        // kunci baru ditambah; konflik apa pun dilewati jujur.
        let mut diterapkan = 0usize;
        let mut kunci_turunan_baru: Vec<String> = Vec::new();
        {
            let mut memory = self.memory.lock().unwrap_or_else(|e| e.into_inner());
            for butir in &laporan.butir {
                let lapisan = match butir.jenis {
                    crate::konsolidasi::JenisKonsolidasi::Preferensi => MemoryLayer::Preference,
                    _ => MemoryLayer::Fact,
                };
                let hasil = if kunci_turunan_lama.contains(&butir.kunci) {
                    memory.update(
                        now_unix(),
                        Some(lapisan),
                        &butir.kunci,
                        &butir.nilai,
                        Some(butir.ttl_detik),
                    )
                } else {
                    memory.remember(
                        now_unix(),
                        lapisan,
                        MemoryKind::Text,
                        &butir.kunci,
                        &butir.nilai,
                        Some(butir.ttl_detik),
                    )
                };
                if hasil.is_ok() {
                    diterapkan += 1;
                    kunci_turunan_baru.push(butir.kunci.clone());
                }
            }
        }
        let teks_simpan = crate::konsolidasi::serialisasi(&laporan.butir, &laporan.graf);
        let simpan = save_small_state_file(
            self.sandbox.root(),
            ".semar-konsolidasi.txt",
            ".semar-konsolidasi",
            &teks_simpan,
        );
        let ringkasan = format!(
            "{} {} butir diterapkan ke memori berlapis{}.",
            laporan.ringkasan(),
            diterapkan,
            if simpan.is_ok() {
                ""
            } else {
                " (simpan persisten gagal, hasil tetap hidup di RAM sesi ini)"
            }
        );
        {
            let mut keadaan = self.konsolidasi.lock().unwrap_or_else(|e| e.into_inner());
            keadaan.butir = laporan.butir.clone();
            keadaan.graf = laporan.graf.clone();
            keadaan.kunci_turunan = kunci_turunan_baru;
            keadaan.terakhir_ringkasan = Some(ringkasan.clone());
            keadaan.penjadwal.catat_jalan(now_ms(), episode.len());
        }
        self.audit_best_effort(
            "konsolidasi_memori",
            &format!(
                "episode={} fakta={} preferensi={} kebiasaan={} tepi={} diterapkan={} konflik={} rahasia={}",
                laporan.episode_diproses,
                laporan.fakta,
                laporan.preferensi,
                laporan.kebiasaan,
                laporan.tepi_graf,
                diterapkan,
                laporan.dilewati_konflik,
                laporan.dilewati_rahasia
            ),
        );
        ringkasan
    }

    /// Konsolidasi hanya bila idle dan ada episode baru yang
    /// cukup (atau `paksa`). Mengembalikan ringkasannya bila jalan.
    pub fn konsolidasi_bila_idle(&self, paksa: bool) -> Option<String> {
        if paksa {
            return Some(self.konsolidasi_memori_sekarang());
        }
        let jumlah_episode = self
            .wave
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .jumlah_episode_perintah();
        let waktunya = {
            let keadaan = self.konsolidasi.lock().unwrap_or_else(|e| e.into_inner());
            let aktivitas = *self
                .aktivitas_terakhir_ms
                .lock()
                .unwrap_or_else(|e| e.into_inner());
            keadaan
                .penjadwal
                .waktunya(now_ms(), aktivitas, jumlah_episode)
        };
        waktunya.then(|| self.konsolidasi_memori_sekarang())
    }

    /// Butir konsolidasi terakhir (panel/lihat).
    pub fn konsolidasi_butir(&self) -> Vec<crate::konsolidasi::ButirKonsolidasi> {
        self.konsolidasi
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .butir
            .clone()
    }

    /// Graf kebiasaan hasil konsolidasi terakhir.
    pub fn graf_kebiasaan(&self) -> crate::konsolidasi::GrafKebiasaan {
        self.konsolidasi
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .graf
            .clone()
    }

    /// Pencarian hybrid BM25+TF-IDF+embedding atas butir
    /// konsolidasi + episode termasker yang masih hidup.
    pub fn cari_memori_hybrid(
        &self,
        kueri: &str,
        k: usize,
    ) -> Vec<crate::konsolidasi::HasilHybrid> {
        let butir = self.konsolidasi_butir();
        let mut indeks = crate::konsolidasi::IndeksHybrid::dari_butir(&butir);
        indeks.tambah_episode(&self.daftar_episode_perintah());
        indeks.cari(kueri, k, now_unix() as i64)
    }

    /// Usaha lokal terakhir sebelum perintah pemilik diteruskan
    /// ke bridge (juga jalur utama bila bridge belum dipasang):
    /// buang kata sopan pembuka/penutup, perbaiki salah ketik satu
    /// huruf pada kata kerja katalog / nama aplikasi / nama alias,
    /// dan bentuk kanonik elemen bernomor. Hanya hasil parse yang
    /// tunggal yang dipakai; koreksi kata kerja wajib sepele
    /// (target tidak pernah ditebak), sisanya perintah eksplisit
    /// pemilik/alias buatannya sendiri. Tidak ketemu/tidak tunggal
    /// = None, lalu bridge yang menafsirkan.
    fn fuzzy_local_action(&self, effective: &str) -> Option<Action> {
        let apps = self.app_names();
        let mut bases: Vec<String> = vec![effective.trim().to_string()];
        // Kata sopan: "tolong buka chrome", "buka chrome dong".
        let mut stripped = effective.trim().to_string();
        loop {
            let lower = stripped.to_ascii_lowercase();
            let mut changed = false;
            for prefix in ["tolong ", "please ", "mohon ", "coba "] {
                if lower.starts_with(prefix) {
                    stripped = stripped[prefix.len()..].trim_start().to_string();
                    changed = true;
                }
            }
            for suffix in [" dong", " ya", " plis", " please"] {
                if lower.ends_with(suffix) && stripped.len() > suffix.len() {
                    stripped = stripped[..stripped.len() - suffix.len()]
                        .trim_end()
                        .to_string();
                    changed = true;
                }
            }
            if !changed {
                break;
            }
        }
        if stripped != bases[0] && !stripped.is_empty() {
            bases.push(stripped);
        }
        for base in &bases {
            if base != effective.trim() {
                if let Ok(action) = parse_command(base, &apps) {
                    return Some(action);
                }
            }
        }
        // Elemen bernomor bentuk bebas: "klik elemen 3",
        // "isi elemen 3 dengan halo" -> bentuk kanonik persis.
        {
            let tokens: Vec<&str> = effective.split_whitespace().collect();
            let lower: Vec<String> = tokens.iter().map(|t| t.to_ascii_lowercase()).collect();
            if let Some(pos) = lower.iter().position(|t| t == "elemen" || t == "element") {
                if let Some(number) = lower.get(pos + 1).and_then(|t| {
                    t.trim_matches(|c: char| !c.is_ascii_digit())
                        .parse::<u32>()
                        .ok()
                }) {
                    let intent = lower.iter().any(|t| {
                        matches!(
                            t.as_str(),
                            "klik" | "tekan" | "aktifkan" | "centang" | "pilih" | "click"
                        )
                    });
                    let fill = lower
                        .iter()
                        .position(|t| t == "dengan" || t == "with")
                        .filter(|&d| d > pos + 1)
                        .map(|d| tokens[d + 1..].join(" "))
                        .filter(|text| !text.is_empty());
                    let candidate = if let Some(text) = fill {
                        Some(format!("isi elemen {number} dengan {text}"))
                    } else if intent {
                        Some(format!("aktifkan elemen {number}"))
                    } else {
                        None
                    };
                    if let Some(candidate) = candidate {
                        if candidate != effective.trim() {
                            if let Ok(action) = parse_command(&candidate, &apps) {
                                return Some(action);
                            }
                        }
                    }
                }
            }
        }
        // Salah ketik nama alias utuh: tunggal saja.
        {
            let key = crate::command::strip_wake_call(effective.trim())
                .trim()
                .to_ascii_lowercase();
            let aliases = self.aliases.lock().unwrap_or_else(|e| e.into_inner());
            let near: Vec<&String> = aliases
                .keys()
                .filter(|name| near_miss_word(&key, name))
                .collect();
            if near.len() == 1 {
                if let Some(expansion) = aliases.get(near[0]) {
                    if let Ok(action) = parse_command(expansion, &apps) {
                        return Some(action);
                    }
                }
            }
        }
        // Salah ketik nama aplikasi: "buka chrom" -> chrome.
        {
            let tokens: Vec<&str> = effective.split_whitespace().collect();
            if tokens.len() == 2
                && matches!(
                    tokens[0].to_ascii_lowercase().as_str(),
                    "buka" | "bukakan" | "fokus" | "jalankan" | "open" | "focus" | "run"
                )
            {
                let target = tokens[1].to_ascii_lowercase();
                let near: Vec<&String> = apps
                    .iter()
                    .filter(|name| near_miss_word(&target, &name.to_ascii_lowercase()))
                    .collect();
                if near.len() == 1 {
                    let candidate = format!("{} {}", tokens[0], near[0]);
                    if let Ok(action) = parse_command(&candidate, &apps) {
                        return Some(action);
                    }
                }
            }
        }
        // Salah ketik kata kerja katalog pada dua kata pertama:
        // hasil parse wajib tunggal dan sepele.
        let mut found: Vec<Action> = Vec::new();
        for base in &bases {
            let tokens: Vec<&str> = base.split_whitespace().collect();
            for index in 0..tokens.len().min(2) {
                // Kata umum bahasa Indonesia bukan salah ketik
                // kata kerja: "yang" tidak boleh jadi "uang"
                // lalu membajak pertanyaan pengetahuan jadi
                // recall memori.
                if matches!(
                    tokens[index].to_ascii_lowercase().as_str(),
                    "yang"
                        | "di"
                        | "ke"
                        | "dari"
                        | "dan"
                        | "atau"
                        | "apa"
                        | "siapa"
                        | "berapa"
                        | "kapan"
                        | "mana"
                        | "bagaimana"
                        | "kenapa"
                        | "mengapa"
                        | "adalah"
                        | "itu"
                        | "ini"
                        | "dengan"
                        | "untuk"
                        | "pada"
                        | "tidak"
                        | "bukan"
                        | "ada"
                        | "akan"
                        | "sudah"
                        | "bisa"
                ) {
                    continue;
                }
                // Kata kerja katalog + kata benda perintah umum
                // ("daftar filee", "volume naikk").
                let mut verbs = fuzzy_catalog_verbs(tokens[index]);
                for extra in [
                    "file", "berkas", "folder", "jendela", "elemen", "perintah", "volume", "naik",
                    "turun", "baterai", "jam", "tanggal", "layar", "tab",
                ] {
                    if near_miss_word(&tokens[index].to_ascii_lowercase(), extra)
                        && !verbs.contains(&extra)
                    {
                        verbs.push(extra);
                    }
                }
                for verb in verbs {
                    let mut candidate_tokens: Vec<&str> = tokens.clone();
                    candidate_tokens[index] = verb;
                    let candidate = candidate_tokens.join(" ");
                    if let Ok(action) = parse_command(&candidate, &apps) {
                        if classify_action(&action) == Classification::Trivial
                            && !found
                                .iter()
                                .any(|a: &Action| a.display_exact() == action.display_exact())
                        {
                            found.push(action);
                        }
                    }
                }
            }
        }
        if found.len() == 1 {
            return found.into_iter().next();
        }
        None
    }

    /// Tangani satu perintah teks. Semua aksi persis langsung
    /// jalan, sepele maupun berisiko, tanpa izin apa pun.
    pub fn handle_command(&self, input: &str) -> Outcome {
        self.handle_command_source(input, CommandSource::Text)
    }

    /// Tangani perintah dari teks atau suara. Keputusan pemilik:
    /// tidak ada izin di jalur mana pun; suara yang terdengar dan
    /// ketikan panel sama-sama langsung menjalankan aksi persis
    /// yang disebut. Kata "setujui" tidak menyetujui apa pun
    /// karena tidak ada yang menunggu. Yang belum persis
    /// diteruskan ke guru kepintaran; transkrip asli tetap ditampilkan.
    pub fn handle_command_source(&self, input: &str, source: CommandSource) -> Outcome {
        self.handle_command_features(input, source, None)
    }

    /// Seperti `handle_command_source`, ditambah ciri suara dari
    /// HUD. Secara bawaan (mode Bebas) ciri tidak menahan
    /// perintah apa pun: suara yang terdengar langsung bisa
    /// memerintah (keputusan pemilik, tanpa izin). Hanya bila
    /// pemilik sendiri menyalakan `SEMAR_VOICE_GATE=terkunci`
    /// perintah suara wajib cocok sidik suara terdaftar; teks
    /// dan berhenti darurat tidak pernah digerbang.
    pub fn handle_command_features(
        &self,
        input: &str,
        source: CommandSource,
        features: Option<&[f64]>,
    ) -> Outcome {
        self.handle_command_mode(input, source, features, None)
    }

    /// Satu langkah rencana bridge/AI: aksi persisnya (identitas
    /// elemen sudah terikat) langsung dijalankan tanpa izin.
    /// Pemanggil (`execute_step`) sudah memegang gerbang serial
    /// melintasi observasi sebelum/sesudah langkah ini.
    fn handle_loop_command(&self, command: &str, action: Action) -> Outcome {
        self.handle_command_locked(command, CommandSource::AiPlan, Some(action), None, false)
    }

    fn handle_command_mode(
        &self,
        input: &str,
        source: CommandSource,
        features: Option<&[f64]>,
        pre_resolved: Option<Action>,
    ) -> Outcome {
        self.handle_command_mode_gerbang(input, source, features, pre_resolved, None)
    }

    /// Varian dengan gerbang serial sudah dipegang pemanggil:
    /// klik koordinat pilot memasang info grup sesudah gerbang
    /// dipegang, jadi perintah Bos yang menyela tidak pernah
    /// ikut bergrup. Konsolidasi idle dilewati (jalan pada
    /// perintah Bos berikutnya).
    fn handle_command_mode_gerbang(
        &self,
        input: &str,
        source: CommandSource,
        features: Option<&[f64]>,
        pre_resolved: Option<Action>,
        gate_sudah: Option<std::sync::MutexGuard<'_, ()>>,
    ) -> Outcome {
        // "berhenti" tidak boleh antre di belakang aksi yang sedang jalan.
        // Rencana AI tidak pernah memicu berhenti darurat: kendali
        // darurat hanya milik Bos (teks/suara langsung).
        let is_stop = source != CommandSource::AiPlan
            && match source {
                CommandSource::Text | CommandSource::AiPlan => Ok(input.to_string()),
                CommandSource::Voice => prepare_voice_command(input),
            }
            .and_then(|c| parse_command(&c, &self.app_names()))
                == Ok(Action::Stop);
        if is_stop {
            self.preempt();
        }
        // Gerbang suara opt-in pemilik: hanya aktif bila
        // SEMAR_VOICE_GATE=terkunci dipasang pemilik sebelum
        // SEMAR dimulai. Bawaan Bebas tidak memeriksa apa pun.
        // Berhenti darurat suara tidak pernah digerbang.
        if source == CommandSource::Voice
            && !is_stop
            && crate::voice_gate::mode_dari_env()
                == crate::voice_gate::ModeKeamanan::TerkunciSuaraBos
        {
            let check = self
                .voice_guard
                .lock()
                .unwrap_or_else(|e| e.into_inner())
                .check_detailed(features, now_ms());
            let pesan = match check.decision {
                crate::voiceprint::VoiceDecision::Accepted => None,
                crate::voiceprint::VoiceDecision::NoProfile => Some(
                    "Gerbang suara terkunci aktif (SEMAR_VOICE_GATE=terkunci) tetapi sidik suara Bos belum terdaftar, jadi perintah suara tidak dijalankan. Daftarkan sidik suara di panel, atau perintahkan lewat teks."
                        .to_string(),
                ),
                crate::voiceprint::VoiceDecision::Rejected => Some(
                    "Suara tidak cocok dengan sidik suara Bos, jadi perintah suara tidak dijalankan (gerbang SEMAR_VOICE_GATE=terkunci). Ucapkan lagi lebih dekat ke mikrofon, atau pakai teks."
                        .to_string(),
                ),
                crate::voiceprint::VoiceDecision::LockedOut => Some(
                    "Gerbang suara terkunci sementara sesudah beberapa kali suara tidak cocok. Tunggu sebentar, atau perintahkan lewat teks."
                        .to_string(),
                ),
            };
            if let Some(pesan) = pesan {
                // Audit hanya kode keputusan, tidak pernah
                // transkrip/ciri suara.
                self.audit_best_effort(
                    "voice_gate_tolak",
                    &format!("decision={:?}", check.decision),
                );
                return Outcome::new(input.to_string(), "GAGAL".to_string(), pesan);
            }
        }
        // Konsolidasi memori idle: hanya sesudah Bos idle cukup
        // lama dan ada episode baru; tidak menyela berhenti
        // darurat dan tidak jalan di tengah rencana guru.
        if source != CommandSource::AiPlan && !is_stop && gate_sudah.is_none() {
            let _ = self.konsolidasi_bila_idle(false);
            *self
                .aktivitas_terakhir_ms
                .lock()
                .unwrap_or_else(|e| e.into_inner()) = now_ms();
        }
        let gate = match gate_sudah {
            Some(g) => g,
            None => self.gate.lock().unwrap_or_else(|e| e.into_inner()),
        };
        // Transaksi satu langkah: perintah tunggal yang mengubah
        // keadaan di-checkpoint sebelum jalan dan syarat pascanya
        // dinilai mesin sesudah jalan, supaya "batalkan langkah
        // terakhir" bisa memulihkannya. Majemuk/rencana lokal
        // meng-checkpoint rencananya sendiri di run_compound_segments.
        let aksi_tunggal = if source != CommandSource::AiPlan && pre_resolved.is_none() {
            let efektif = match source {
                CommandSource::Voice => prepare_voice_command(input).ok(),
                _ => Some(input.to_string()),
            };
            efektif
                .and_then(|teks| parse_command(&teks, &self.app_names()).ok())
                .filter(|aksi| {
                    crate::transaksi::aksi_mengubah(aksi)
                        && !matches!(aksi, Action::Stop | Action::Reset)
                })
        } else {
            None
        };
        let checkpoint_tunggal = aksi_tunggal.as_ref().and_then(|aksi| {
            if self.is_stopped()
                || self
                    .pilot_tanpa_checkpoint
                    .load(std::sync::atomic::Ordering::SeqCst)
            {
                return None;
            }
            // Klik pilot: snapshot fokus+clipboard dipaksa.
            let sebelum = if matches!(aksi, Action::ClickMouse { .. })
                && self
                    .pilot_info_klik
                    .lock()
                    .unwrap_or_else(|e| e.into_inner())
                    .is_some()
            {
                self.snapshot_ringan_pilot(std::slice::from_ref(aksi))
            } else {
                self.snapshot_ringan(std::slice::from_ref(aksi))
            };
            let syarat = self.syarat_rencana(std::slice::from_ref(aksi), &sebelum);
            let before = self.capture_state(aksi);
            Some((sebelum, syarat, before))
        });
        let mut outcome =
            self.handle_command_locked(input, source, pre_resolved, Some(gate), false);
        if let (Some(aksi), Some((sebelum, syarat, before))) = (aksi_tunggal, checkpoint_tunggal) {
            if !outcome.failed {
                let sesudah = if matches!(aksi, Action::ClickMouse { .. })
                    && self
                        .pilot_info_klik
                        .lock()
                        .unwrap_or_else(|e| e.into_inner())
                        .is_some()
                {
                    self.snapshot_ringan_pilot(std::slice::from_ref(&aksi))
                } else {
                    self.snapshot_ringan(std::slice::from_ref(&aksi))
                };
                let vonis = crate::transaksi::verifikasi_pasca(&syarat, &sesudah);
                if vonis.status == crate::transaksi::StatusPasca::Gagal {
                    outcome.message = format!(
                        "{}\n{} Langkah ini tidak diklaim berhasil penuh; 'batalkan langkah terakhir' memulihkan keadaan sebelumnya.",
                        outcome.message,
                        vonis.ringkasan()
                    );
                    outcome.speak =
                        ringkasan_ucapan_aman(&outcome.classification, &outcome.message);
                }
                let kebalikan = self.kebalikan_dari(&aksi, &before).into_iter().collect();
                self.catat_checkpoint(vec![aksi], sebelum, &sesudah, syarat, &vonis, kebalikan);
            }
        }
        outcome
    }

    /// Badan perintah dengan gerbang serial sudah dipegang:
    /// `gate` adalah penjaga gerbangnya, atau `None` bila pemanggil
    /// (`execute_step`) memegangnya sendiri melintasi langkah ini.
    /// Satu-satunya jalan keluar yang melepas gerbang lebih awal
    /// adalah follow-up Bos, yang tidak pernah datang dari rencana
    /// AI (jalur `None`).
    fn handle_command_locked(
        &self,
        input: &str,
        source: CommandSource,
        pre_resolved: Option<Action>,
        _gate: Option<std::sync::MutexGuard<'_, ()>>,
        follow_up_resolved: bool,
    ) -> Outcome {
        let transcript = input.to_string();
        let effective: String = match source {
            CommandSource::Text | CommandSource::AiPlan => input.to_string(),
            CommandSource::Voice => match prepare_voice_command(input) {
                Ok(command) => command,
                Err(reason) => {
                    // Kode tetap, bukan teks bebas: audit tidak pernah
                    // memantulkan transkrip walau pesan berubah nanti.
                    let code = if reason.contains("panjang") {
                        "terlalu_panjang"
                    } else if reason.contains("terlihat") {
                        "tak_terlihat"
                    } else {
                        "kosong"
                    };
                    self.audit_best_effort("voice_klarifikasi", &format!("reason={code}"));
                    return Outcome::new(
                        transcript,
                        "KLARIFIKASI".to_string(),
                        format!(
                            "Siap, Bos. Suaranya belum terdengar sebagai perintah                              ({reason}); ucapkan lagi, langsung saya jalankan."
                        ),
                    );
                }
            },
        };

        if is_voice_confirm_word(&effective) {
            // Tidak ada yang menunggu izin di SEMAR: kata setuju
            // tidak menjalankan apa pun. Sebutkan perintahnya
            // langsung dan ia jalan saat itu juga.
            self.audit_best_effort("confirm_word", &format!("source={}", source.label()));
            return Outcome::new(
                transcript,
                "SEPELE".to_string(),
                "Tidak ada aksi yang menunggu izin, Bos: semua perintah persis langsung jalan. Sebutkan perintahnya.".to_string(),
            );
        }

        self.check_dnd_expiry();
        // "Batalkan langkah terakhir": pulihkan checkpoint
        // transaksi terakhir (berkas/clipboard/tab/volume +
        // kebalikan). Tumpukan kosong/kedaluwarsa jatuh ke undo
        // lama. Rencana AI dan segmen majemuk tidak bisa memicunya.
        if source != CommandSource::AiPlan
            && !follow_up_resolved
            && crate::transaksi::frasa_batalkan_tugas(&effective)
        {
            if self.is_stopped() {
                return Outcome::new(
                    transcript,
                    "GAGAL".to_string(),
                    "Gagal: SEMAR sedang berhenti darurat. Reset dulu untuk mengaktifkan lagi."
                        .to_string(),
                );
            }
            // Kompensasi undo mengklik lewat perintah biasa
            // yang mengambil gerbang sendiri: lepas gerbang
            // perintah ini dulu supaya tidak deadlock.
            drop(_gate);
            return self.batalkan_tugas_pilot(&transcript);
        }
        if source != CommandSource::AiPlan
            && !follow_up_resolved
            && crate::transaksi::frasa_batalkan_langkah(&effective)
        {
            if self.is_stopped() {
                return Outcome::new(
                    transcript,
                    "GAGAL".to_string(),
                    "Gagal: SEMAR sedang berhenti darurat. Reset dulu untuk mengaktifkan lagi."
                        .to_string(),
                );
            }
            if let Some(outcome) = self.batalkan_transaksi_terakhir(&transcript) {
                return outcome;
            }
            let mut tanpa_gerbang: Option<std::sync::MutexGuard<'_, ()>> = None;
            return self.undo_last(transcript, source, &mut tanpa_gerbang, now_ms(), None);
        }
        // Konversi/hitung didahulukan sebelum parse_command:
        // "ubah 30 Celsius ke Fahrenheit" pernah jadi
        // CreateFile file "30" karena parser katalog jalan
        // sebelum otak lokal. Kalimat berawalan kata kerja
        // ubah/buat/konversi (dan tanya hitung) yang
        // jawab_hitung bisa jawab langsung dijawab otak
        // lokal sebagai hitungan, bukan aksi katalog.
        // Soal cerita berawalan kata kerja uang juga masuk:
        // "beli kopi Rp83.500, bayar pakai uang Rp200.000,
        // kembaliannya berapa" adalah pertanyaan hitung,
        // bukan transaksi, jadi tidak boleh ditolak kanal
        // pembayaran; transaksi nyata tanpa pertanyaan
        // hitung ("beli kopi Rp50.000", "transfer Rp100.000
        // ke Budi") tetap jatuh ke parser dan ditolak jujur
        // di sana. Konversi waktu majemuk ("190 menit sama
        // dengan berapa jam dan berapa menit") juga masuk
        // utuh supaya kata "dan" tidak membelahnya jadi
        // majemuk perintah di bawah.
        // Bingkai isi bebas tidak ikut: "catat/ketik 30
        // celsius ke fahrenheit" tetap catatan/ketikan
        // katalog, dan berkas persis ("buat file
        // catatan.txt isinya halo", "ubah catatan.txt isi
        // baru") tidak dijawab jawab_hitung. Majemuk
        // berpenanda urutan tidak ditelan utuh: ia dibelah
        // di bawah dan segmen konversinya masuk gerbang ini
        // sendiri-sendiri. Langkah rencana guru dan ekspansi
        // alias tidak lewat sini; parser tetap menolak
        // kalimat seperti itu sebagai CreateFile.
        if source != CommandSource::AiPlan
            && !follow_up_resolved
            && pre_resolved.is_none()
            && !flag_get(&ALIAS_EXPANDED)
        {
            let bersih = crate::command::strip_wake_call(effective.trim())
                .trim()
                .trim_end_matches(['.', '!', '?'])
                .to_ascii_lowercase();
            let mut kata: Vec<&str> = bersih.split_whitespace().collect();
            while kata.len() > 1
                && matches!(
                    kata[0],
                    "tolong" | "mohon" | "coba" | "please" | "semar" | "bos"
                )
            {
                kata.remove(0);
            }
            let majemuk_urutan = [
                " lalu ",
                " kemudian ",
                " setelah itu ",
                " terus ",
                " sekalian ",
            ]
            .iter()
            .any(|penanda| format!(" {bersih} ").contains(penanda));
            let kata_kerja_hitung = kata.first().is_some_and(|verb| {
                matches!(
                    *verb,
                    "ubah"
                        | "edit"
                        | "buat"
                        | "bikin"
                        | "tulis"
                        | "create"
                        | "write"
                        | "konversi"
                        | "konversikan"
                        | "ganti"
                        | "berapa"
                        | "hitung"
                        | "hitungkan"
                )
            });
            fn token_bersih(t: &str) -> &str {
                t.trim_matches(|c| matches!(c, '.' | ',' | '!' | '?' | ':'))
            }
            let ada_kata = |cari: &[&str]| kata.iter().any(|t| cari.contains(&token_bersih(t)));
            let pertanyaan_hitung = ada_kata(&["berapa", "berapakah", "brp", "brapa"]);
            // Kata kerja uang + pertanyaan berapa: soal
            // cerita, bukan transaksi. Tanpa berapa (atau
            // tanpa jawaban hitung di bawah) kalimatnya
            // transaksi nyata dan parser yang menolak jujur.
            let soal_uang = pertanyaan_hitung
                && kata.first().is_some_and(|verb| {
                    matches!(
                        token_bersih(verb),
                        "beli"
                            | "buy"
                            | "jual"
                            | "sell"
                            | "bayar"
                            | "pay"
                            | "payment"
                            | "transfer"
                            | "kirim-uang"
                            | "uang"
                    )
                });
            // Konversi waktu majemuk jam+menit dalam satu
            // pertanyaan, berawalan angka sekalipun; bingkai
            // isi bebas (catat/ketik/ingatkan) tidak ikut.
            let konversi_waktu_majemuk = pertanyaan_hitung
                && ada_kata(&["jam"])
                && ada_kata(&["menit"])
                && !kata.first().is_some_and(|verb| {
                    matches!(
                        token_bersih(verb),
                        "catat" | "catatkan" | "ketik" | "ketikkan" | "ingatkan" | "memo"
                    )
                });
            if (kata_kerja_hitung || soal_uang || konversi_waktu_majemuk)
                && !majemuk_urutan
                && crate::hitung::jawab_hitung(&kata.join(" ")).is_some()
            {
                if self.is_stopped() {
                    return Outcome::new(
                        transcript,
                        "GAGAL".to_string(),
                        "Gagal: SEMAR sedang berhenti darurat. Reset dulu untuk mengaktifkan lagi."
                            .to_string(),
                    );
                }
                if let Some(outcome) = self.coba_otak_lokal(&transcript, &effective, source) {
                    return outcome;
                }
                // Otak lokal buntu: jatuh ke jalur biasa di
                // bawah; parser tetap menolaknya sebagai
                // CreateFile, jadi tidak ada file tercipta.
            }
        }
        // Langkah rencana yang sudah tervalidasi sebagai aksi
        // katalog persis tidak boleh dibajak handler modul:
        // "ketik dom 3 halo" tervalidasi type_text, jadi yang
        // dieksekusi wajib type_text itu, bukan ketik CDP.
        // Rencana AI tanpa pre_resolved pun tidak masuk rute
        // modul; frasa modul hanya untuk perintah Bos langsung
        // (termasuk segmen majemuk/alias Bos).
        if pre_resolved.is_none() && source != CommandSource::AiPlan {
            if let Some(outcome) = self.handle_module_command(&transcript, &effective, source) {
                return outcome;
            }
        }

        // Chrome/YouTube/ekstensi/situs: lokal selalu, tidak
        // pernah lari ke guru (cacat panel: buka ekstensi dan
        // putar video diteruskan ke Groq lalu 400, aktifkan
        // ekstensi gagal payload konteks 6632 > 4096).
        if pre_resolved.is_none() {
            if let Some(outcome) = self.tangani_chrome_youtube(&transcript, &effective, source) {
                return outcome;
            }
        }

        // "ketik <teks> di chrome" / "ketik di chrome <teks>"
        // wajib lewat langkah majemuk fokus-proses + ketik, bukan
        // TypeText katalog yang mengetik frasa tujuannya ke
        // jendela fokus apa pun. Pola yang sama dengan otak lokal
        // yang menentukan langkahnya; teks berkutip tanpa
        // penanda tujuan di akhir tetap ketik biasa.
        if pre_resolved.is_none() {
            let norm_ketik = crate::command::strip_wake_call(effective.trim())
                .trim()
                .trim_end_matches(['.', '!', '?'])
                .to_ascii_lowercase();
            if matches!(
                norm_ketik.as_str(),
                "ketik di chrome" | "ketikkan di chrome"
            ) {
                return Outcome::new(
                    transcript,
                    "GAGAL".to_string(),
                    "Gagal: teks yang diketik di Chrome belum disebut, Bos.".to_string(),
                );
            }
            if let Some(langkah) = self.langkah_ketik_chrome(&effective) {
                self.audit_best_effort(
                    "command_guess",
                    &format!("code=ketik_chrome source={}", source.label()),
                );
                let (messages, any_risky, failure) = self.run_compound_segments(&langkah, source);
                if failure.is_none() {
                    self.set_last_repeat_plan(&langkah);
                }
                let classification = if failure.is_some() {
                    "GAGAL"
                } else if any_risky {
                    "BERISIKO"
                } else {
                    "SEPELE"
                };
                let mut message = messages.join("\n");
                if let Some(failure) = failure {
                    if !message.is_empty() {
                        message.push('\n');
                    }
                    message.push_str(&failure);
                }
                let mut outcome = Outcome::new(transcript, classification.to_string(), message);
                outcome.sumber = Some("lokal".to_string());
                return outcome;
            }
        }

        // Alias + majemuk pemilik: hanya bila perintah utuh tidak
        // ter-parse sebagai perintah tunggal (frasa tunggal seperti
        // "jam berapa dan tanggal berapa" tidak dibelah), bukan dari
        // rencana AI, dan bukan hasil ekspansi alias (tanpa rantai).
        let mut gate_slot = _gate;
        if source != CommandSource::AiPlan
            && !follow_up_resolved
            && pre_resolved.is_none()
            && parse_command(&effective, &self.app_names()).is_err()
        {
            if !flag_get(&ALIAS_EXPANDED) {
                // Alias boleh dipanggil dengan teks panggilan
                // ("semar kerjaan") sama seperti perintah bawaan.
                let alias_key = crate::command::strip_wake_call(effective.trim())
                    .trim()
                    .to_ascii_lowercase();
                let alias_expansion = self
                    .aliases
                    .lock()
                    .unwrap_or_else(|e| e.into_inner())
                    .get(&alias_key)
                    .cloned();
                if let Some(expansion) = alias_expansion {
                    self.audit_best_effort(
                        "command_guess",
                        &format!(
                            "code=alias source={} bytes={}",
                            source.label(),
                            effective.len()
                        ),
                    );
                    let _guard = FlagGuard::set(&ALIAS_EXPANDED, true);
                    return self.handle_command_locked(&expansion, source, None, gate_slot, true);
                }
            }
            if let Some(segments) = split_compound(&effective) {
                // Ekspansi alias wajib satu perintah tunggal:
                // majemuk dari berkas alias suntingan tangan
                // ditolak, sama seperti saat alias dibuat.
                if flag_get(&ALIAS_EXPANDED) {
                    // Alias suntingan tangan mengembang ke majemuk:
                    // seluruh ekspansinya diteruskan ke guru kepintaran,
                    // bukan ditolak.
                    return self.bridge_miss_outcome(
                        transcript,
                        &effective,
                        source,
                        "Perintah alias ini",
                    );
                }
                if let Some(gate) = gate_slot.take() {
                    return self.handle_compound(
                        transcript,
                        effective.clone(),
                        segments,
                        source,
                        gate,
                    );
                }
            }
        }

        // Follow-up sederhana Bos ("ulangi"/"batalkan"/"yang tadi")
        // diselesaikan dari state konteks, bukan parser katalog dan
        // bukan kategori aksi baru. Rencana AI tidak pernah bisa
        // memicunya: asal AiPlan melewati jalur ini. Syarat gerbang
        // dipegang fungsi ini sendiri menjaga jalur pemanggil yang
        // memegang gerbang di luar (`execute_step`) tidak pernah
        // masuk follow-up yang mengambil gerbang lagi.
        // Ekspansi alias tidak boleh follow-up konteks (ulangi/
        // batalkan/yang kedua): validasi buat melarangnya, jalur
        // jalan menegakkannya juga untuk berkas suntingan tangan.
        if flag_get(&ALIAS_EXPANDED) && parse_follow_up(&effective).is_some() {
            return self.bridge_miss_outcome(transcript, &effective, source, "Perintah alias ini");
        }
        if source != CommandSource::AiPlan
            && !follow_up_resolved
            && parse_follow_up(&effective).is_some()
        {
            // Follow-up diselesaikan di dalam gerbang serial yang
            // sama: keputusan, eksekusi, receipt, dan konteksnya
            // tidak bisa disela perintah lain. Satu-satunya jalan
            // yang melepas gerbang adalah "ulangi" rencana, yang
            // langkahnya bergerbang sendiri-sendiri. Syarat gerbang
            // dipegang fungsi ini sendiri menjaga jalur pemanggil
            // yang memegang gerbang di luar (`execute_step`) tidak
            // pernah masuk follow-up yang mengambil gerbang lagi.
            if let Some(gate) = gate_slot.take() {
                return self.handle_follow_up_locked(&effective, source, gate);
            }
        }
        // Resolusi rujukan memori lokal ("folder proyekku",
        // "browserku"): hanya perintah pemilik langsung satu
        // perintah utuh. Rencana AI, ekspansi alias, segmen
        // majemuk, dan follow-up tidak pernah menyelesaikan
        // rujukan dari memori. Hasil resolusi adalah perintah
        // kanonik biasa yang melewati klasifikasi yang sama;
        // memori sendiri tidak mendaftarkan folder/aplikasi.
        if source != CommandSource::AiPlan
            && !follow_up_resolved
            && pre_resolved.is_none()
            && !flag_get(&ALIAS_EXPANDED)
        {
            if let Some(request) = crate::memory::reference_request(&effective) {
                if let Some(outcome) = self.resolve_memory_reference(
                    &transcript,
                    &effective,
                    &request,
                    source,
                    gate_slot.take(),
                ) {
                    return outcome;
                }
            }
        }
        let _gate = gate_slot;

        let mut action = match pre_resolved {
            Some(action) => action,
            None => match parse_command(&effective, &self.app_names()) {
                Ok(action) => action,
                Err(_reason) => {
                    // Usaha lokal terakhir dulu (fuzzy katalog/
                    // alias/elemen, kata sopan): ketemu tunggal
                    // langsung jalan di bawah. Langkah rencana AI
                    // tidak ditebak lokal: kegagalannya teknis
                    // untuk replan.
                    if source != CommandSource::AiPlan {
                        // Pertanyaan memanggil ingatan tanpa
                        // penanda milik ("sebutkan warna
                        // favorit", "warna favorit apa") hanya
                        // dijawab dari memori bila entri persis
                        // atau bentuk miliknya memang tersimpan;
                        // yang tidak tersimpan tetap pertanyaan
                        // umum untuk otak lokal, bukan karangan
                        // slot aplikasi dari planner.
                        let memory_recall = if !follow_up_resolved && !flag_get(&ALIAS_EXPANDED) {
                            self.memory_recall_question_action(&effective)
                        } else {
                            None
                        };
                        if let Some(action) = memory_recall {
                            action
                        } else if let Some(action) = self.fuzzy_local_action(&effective) {
                            self.audit_best_effort(
                                "command_guess",
                                &format!(
                                    "code=fuzzy_lokal source={} bytes={} kind={}",
                                    source.label(),
                                    effective.len(),
                                    action.kind()
                                ),
                            );
                            action
                        } else {
                            // Otak lokal SEMAR mencoba dulu:
                            // bahasa bebas, hitung, pengetahuan,
                            // pola, dan hasil belajar/distilasi.
                            // Sukses lokal = final, guru opsional
                            // tidak dipanggil (tidak dobel).
                            if let Some(outcome) =
                                self.coba_otak_lokal(&transcript, &effective, source)
                            {
                                return outcome;
                            }
                            // Keputusan pemilik: SEMAR tidak pernah
                            // menolak permintaannya. Yang benar-benar
                            // buntu lokal diteruskan ke guru upgrade
                            // kepintaran opsional bila terpasang, dan
                            // rencananya langsung dijalankan.
                            // Pengecualian hanya teks memori (data
                            // pribadi tetap lokal) dan mode privasi
                            // saklar Bos sendiri.
                            return self.bridge_miss_outcome(
                                transcript,
                                &effective,
                                source,
                                "Perintah ini",
                            );
                        }
                    } else {
                        self.audit_best_effort(
                            "klarifikasi",
                            &format!(
                                "reason={} source={} bytes={}",
                                miss_reason_code(&effective),
                                source.label(),
                                effective.len()
                            ),
                        );
                        return Outcome::new(
                            transcript,
                            "KLARIFIKASI".to_string(),
                            "Langkah rencana belum persis; berhenti di langkah ini.".to_string(),
                        );
                    }
                }
            },
        };
        if source == CommandSource::Voice {
            self.audit_best_effort("voice_command", &format!("kind={}", action.kind()));
        }
        // Label audit sadar-asal: baca/daftar konten tak
        // tepercaya, berhenti, reset, tangkap layar, klik
        // koordinat, dan aksi harian sensitif dari AI berlabel
        // BERISIKO. Label saja: tetap langsung jalan.
        // Notifikasi jawaban tidak naik kelas: katalognya
        // SEPELE, dan pertanyaan aman yang dijawab guru lewat
        // notifikasi tidak boleh tampil BERISIKO.
        let sensitive_open_app = match &action {
            Action::OpenApp { name } => self
                .apps
                .get(name)
                .map(|app| app_path_is_sensitive(&app.path))
                .unwrap_or(false),
            _ => false,
        };
        let classification = if sensitive_open_app
            || (source == CommandSource::AiPlan
                && (matches!(
                    action,
                    Action::Read { .. }
                        | Action::List
                        | Action::ListWindows
                        | Action::ListElements
                        | Action::ActiveWindow
                        | Action::Stop
                        | Action::Reset
                        | Action::Screenshot { .. }
                        | Action::ClickMouse { .. }
                ) || matches!(&action, Action::Daily(daily) if daily.reads_untrusted() || daily.risky_from_ai())))
        {
            "BERISIKO".to_string()
        } else {
            classify_action(&action).label().to_string()
        };

        // Folder hanya-baca belum dikonfigurasi operator:
        // perintah pemilik diteruskan ke guru kepintaran (ia bisa memilih
        // jalur lain yang tersedia); langkah rencana/segmen
        // berhenti teknis menyebut cara mengonfigurasi.
        let missing_dir = match &action {
            Action::Daily(DailyAction::ListDir { name }) => Some(name.clone()),
            Action::Daily(DailyAction::SearchFiles {
                dir: Some(name), ..
            }) => Some(name.clone()),
            _ => None,
        };
        if let Some(name) = missing_dir {
            if !self.allow_dir_names().contains(&name) {
                if source != CommandSource::AiPlan && !follow_up_resolved {
                    return self.bridge_miss_outcome(
                        transcript,
                        &effective,
                        source,
                        "Perintah ini",
                    );
                }
                self.audit_best_effort(
                    "klarifikasi",
                    &format!("kind={} reason=allow_dir", action.kind()),
                );
                return Outcome::new(
                    transcript,
                    "KLARIFIKASI".to_string(),
                    format!(
                        "Folder '{name}' belum dikonfigurasi operator; jalankan serve dengan --allow-dir {name}=/path/absolut"
                    ));
            }
        }

        if self.is_stopped() && !matches!(action, Action::Status | Action::Stop | Action::Reset) {
            self.audit_best_effort("berhenti_darurat", &format!("kind={}", action.kind()));
            return Outcome::new(
                transcript,
                "GAGAL".to_string(),
                "Gagal: SEMAR sedang berhenti darurat. Reset dulu untuk mengaktifkan lagi."
                    .to_string(),
            );
        }

        // Grounding deskriptif diselesaikan atas pohon elemen
        // sekarang: terpilih berubah menjadi aksi elemen persis
        // yang lanjut ke policy di bawah; ambigu/tidak ketemu pada
        // perintah pemilik diteruskan ke guru kepintaran bersama daftar
        // elemen bernomor; langkah rencana/segmen berhenti teknis
        // tanpa aktivasi dan tanpa screenshot otomatis.
        if let Action::GroundElement { description } = &action {
            let description = description.clone();
            match self.resolve_grounding_description(&description) {
                Ok(GroundingOutcome::Selected(candidate)) => {
                    action = grounding_action(&description, &candidate);
                }
                Ok(GroundingOutcome::Ambiguous(candidates)) => {
                    self.audit_best_effort("grounding_clarify", "reason=ambigu");
                    if source != CommandSource::AiPlan && !follow_up_resolved {
                        return self.bridge_miss_outcome(
                            transcript,
                            &effective,
                            source,
                            "Perintah elemen ini",
                        );
                    }
                    let outcome = GroundingOutcome::Ambiguous(candidates);
                    let message = outcome
                        .clarification_text()
                        .unwrap_or_else(|| "Elemennya ambigu, Bos. Yang mana?".to_string());
                    let mut out = Outcome::new(transcript, "KLARIFIKASI".to_string(), message);
                    out.failed = source == CommandSource::AiPlan;
                    return out;
                }
                Ok(GroundingOutcome::NotFound { reason }) => {
                    self.audit_best_effort("grounding_not_found", "");
                    if source != CommandSource::AiPlan && !follow_up_resolved {
                        return self.bridge_miss_outcome(
                            transcript,
                            &effective,
                            source,
                            "Perintah elemen ini",
                        );
                    }
                    let mut out = Outcome::new(
                        transcript,
                        "KLARIFIKASI".to_string(),
                        format!(
                            "Elemennya belum ketemu di layar sekarang: {reason}. Screenshot tidak diambil otomatis; minta tangkap layar eksplisit bila mau."
                        ));
                    out.failed = true;
                    return out;
                }
                Err(reason) => {
                    self.audit_best_effort("gagal", "kind=ground_element reason=backend");
                    return Outcome::new(
                        transcript,
                        "GAGAL".to_string(),
                        format!("Gagal: {reason}"),
                    );
                }
            }
        }

        if classification == "BERISIKO" {
            // Prasyarat diperiksa sebelum eksekusi supaya aksi
            // yang jalan adalah aksi persis yang bisa jalan.
            // Aksi elemen diikat identitasnya sekarang;
            // nol/ambigu/nonaktif/tersembunyi pada perintah
            // pemilik diteruskan ke guru kepintaran untuk ditafsirkan
            // ulang, langkah rencana/segmen berhenti teknis.
            // Selain itu langsung jalan: tidak ada izin, sidik
            // target, atau klik setuju.
            if let Err(reason) = self.check_action_prerequisite(&mut action, follow_up_resolved) {
                // Konfigurasi/data lokal (alias, pengingat) tidak
                // bisa diperbaiki bridge: berhenti teknis jujur
                // menyebut sebabnya. Sisanya diteruskan.
                let local_config = reason.contains("dilindungi")
                    || reason.contains("tidak boleh dihapus lewat perintah")
                    || reason.contains("tidak diakses lewat perintah")
                    || matches!(
                        &action,
                        Action::Daily(
                            DailyAction::AliasCreate { .. }
                                | DailyAction::AliasRemove { .. }
                                | DailyAction::ReminderCreate { .. }
                                | DailyAction::ReminderCancel { .. }
                                | DailyAction::Memory(_)
                        )
                    );
                if source != CommandSource::AiPlan && !follow_up_resolved && !local_config {
                    return self.bridge_miss_outcome(
                        transcript,
                        &effective,
                        source,
                        "Perintah ini",
                    );
                }
                self.audit_best_effort(
                    "klarifikasi",
                    &format!("kind={} reason=prasyarat", action.kind()),
                );
                return Outcome::new(
                    transcript,
                    "KLARIFIKASI".to_string(),
                    format!("Prasyarat langkah ini belum terpenuhi: {reason}"),
                );
            }
            let detail = match &action {
                Action::CreateFile { path, content } => {
                    format!(
                        "kind=create_file path={} bytes={}",
                        audit_path_label(path),
                        content.len()
                    )
                }
                Action::OpenUrl { url } => format!("kind=open_url host={}", url_host(url)),
                Action::Reset => "kind=reset".to_string(),
                Action::TypeText { text } => {
                    format!("kind=type_text bytes={}", text.len())
                }
                Action::PressKey { combo } => {
                    format!("kind=press_key combo={}", audit_combo_label(combo))
                }
                Action::ClickMouse { button, count, at } => format!(
                    "kind=click_mouse button={} count={count} at={at:?}",
                    button.label()
                ),
                Action::CloseApp { name } => {
                    format!("kind=close_app app={}", audit_app_label(name))
                }
                // Audit elemen hanya kind/app/peran/ringkasan identitas:
                // nama elemen dan teks ketik tidak pernah dicatat.
                Action::ActivateElement { role, identity, .. } => match identity {
                    Some(id) => format!(
                        "kind=activate_element app={} role={} element={}",
                        audit_app_label(&id.app),
                        role.key(),
                        id.digest_short()
                    ),
                    None => "kind=activate_element".to_string(),
                },
                Action::TypeInElement { text, identity, .. } => match identity {
                    Some(id) => format!(
                        "kind=type_in_element app={} role=text_field element={} bytes={}",
                        audit_app_label(&id.app),
                        id.digest_short(),
                        text.len()
                    ),
                    None => "kind=type_in_element".to_string(),
                },
                Action::Screenshot { path } => audit_screenshot_detail(path, None),
                Action::Daily(daily) => daily.audit_detail(),
                other => format!("kind={}", other.kind()),
            };
            // Audit dulu: aksi berisiko tanpa jejak audit tidak
            // jalan. Ini pencatatan, bukan izin.
            if let Err(reason) =
                self.audit("berisiko", &format!("{detail} source={}", source.label()))
            {
                return Outcome::new(transcript, "GAGAL".to_string(), format!("Gagal: {reason}"));
            }
            return match self.execute_risky(action) {
                Ok(message) => Outcome::new(transcript, classification, message),
                Err(reason) => {
                    Outcome::new(transcript, "GAGAL".to_string(), format!("Gagal: {reason}"))
                }
            };
        }

        let message = self.execute_trivial(&action);
        Outcome::new(transcript, classification, message)
    }

    fn execute_trivial(&self, action: &Action) -> String {
        // Keadaan sebelum fokus dibaca supaya fokus aksi tunggal
        // reversibel seperti di loop; aksi lain tidak butuh.
        let before = if matches!(action, Action::FocusApp { .. })
            || matches!(
                action,
                Action::Daily(
                    DailyAction::VolumeSet { .. }
                        | DailyAction::BrightnessSet { .. }
                        | DailyAction::DarkMode { .. }
                        | DailyAction::Radio { .. }
                        | DailyAction::Media { .. }
                        | DailyAction::ActivateWindow { .. }
                )
            ) {
            Some(self.capture_state(action))
        } else {
            None
        };
        let message = self.execute_trivial_inner(action);
        let failed = message.starts_with("Gagal:");
        // Receipt aksi tunggal hanya untuk aksi pengubah keadaan;
        // baca/status tidak menimpa rujukan undo. Di loop observasi
        // semua langkah tercatat oleh runner lewat commit per
        // langkah, dan pencatatan di thread loop itu dimatikan.
        if !failed
            && (matches!(
                action,
                Action::OpenApp { .. }
                    | Action::MoveMouse { .. }
                    | Action::ScrollMouse { .. }
                    | Action::FocusApp { .. }
                    | Action::Volume { .. }
                    | Action::OpenSettings { .. }
            ) || matches!(action, Action::Daily(daily) if daily.changes_state()))
        {
            let verification = if message.contains("Terverifikasi:") {
                "terverifikasi"
            } else {
                "tidak_terverifikasi"
            };
            self.record_single_action(action, verification, now_ms(), before.as_ref());
        } else if matches!(action, Action::Volume { .. }) && !self.is_stopped() {
            // Percobaan volume yang gagal backend tetap maksud
            // numerik terakhir pemilik: "naikkan lagi" sesudahnya
            // mencoba lagi dari nilai terbaca langsung, bukan
            // kehilangan rujukan. Receipt hanya untuk yang terjadi.
            if !flag_get(&SUPPRESS_RECEIPT) {
                let at_ms = now_ms();
                let epoch = self.stop_epoch();
                let mut context = self.context.lock().unwrap_or_else(|e| e.into_inner());
                if context.epoch == epoch {
                    context.last_numeric = Some(NumericRef {
                        percent: self.desktop.volume_status().ok().map(|v| v.percent),
                        at_ms,
                        epoch,
                    });
                    context.last_action_kind = Some("volume".to_string());
                    context.updated_ms = at_ms;
                    context.commit_seq = self.next_commit_seq();
                }
            }
        }
        if !failed {
            self.note_read_context(action);
        }
        message
    }

    /// Daftar/baca yang berhasil mengisi kandidat dan rujukan
    /// berkas untuk follow-up berikutnya. Daftar perintah pemilik
    /// bermaksud tindak lanjut (fokus/baca); daftar dari langkah
    /// rencana bermaksud Info — rencana AI tidak menentukan maksud
    /// tindak lanjut pemilik.
    fn note_read_context(&self, action: &Action) {
        if flag_get(&SUPPRESS_RECEIPT) && !matches!(action, Action::Read { .. }) {
            // Di dalam loop, commit per langkah yang memasang
            // kandidat dari observasi langkah itu.
            return;
        }
        let at_ms = now_ms();
        let epoch = self.stop_epoch();
        let info_only = flag_get(&CANDIDATE_INFO_ONLY);
        // Pemasangan konteks dari perintah Bos langsung menaikkan
        // penanda pemilik: commit rencana yang menyela sesudahnya
        // tidak menimpa daftar/rujukan Bos. Langkah rencana sendiri
        // (SUPPRESS_RECEIPT) tidak menaikkan penanda ini.
        let owner_direct = !flag_get(&SUPPRESS_RECEIPT);
        match action {
            Action::List => {
                let Ok(entries) = self.sandbox.list() else {
                    return;
                };
                let mut items = Vec::new();
                for entry in &entries {
                    if let Some(name) = entry.strip_prefix("file ") {
                        let mut candidate = Candidate::new(CandidateKind::File, name.to_string());
                        candidate.path = Some(PathBuf::from(name));
                        candidate.name_key = normalize_ref_name(
                            name.rsplit_once('.').map(|(stem, _)| stem).unwrap_or(name),
                        );
                        items.push(candidate);
                    }
                }
                let snapshot = self.sandbox_snapshot_hash();
                let mut context = self.context.lock().unwrap_or_else(|e| e.into_inner());
                if context.epoch != epoch {
                    return;
                }
                if owner_direct {
                    context.commit_seq = self.next_commit_seq();
                }
                context.last_task = Some("daftar file".to_string());
                context.last_action_kind = Some("list".to_string());
                context.set_candidates(
                    if info_only {
                        CandidateIntent::Info
                    } else {
                        CandidateIntent::Read
                    },
                    items,
                    at_ms,
                    snapshot,
                );
            }
            Action::Read { path } => {
                let mut context = self.context.lock().unwrap_or_else(|e| e.into_inner());
                if context.epoch != epoch {
                    return;
                }
                context.last_file = Some(FileRef {
                    path: path.clone(),
                    at_ms,
                    epoch,
                });
                if owner_direct {
                    context.commit_seq = self.next_commit_seq();
                }
                context.last_task = Some("baca berkas".to_string());
                context.last_action_kind = Some("read".to_string());
                context.updated_ms = at_ms;
            }
            Action::ListWindows | Action::ActiveWindow => {
                let Ok(windows) = self.desktop.windows() else {
                    return;
                };
                let windows: Vec<_> = if matches!(action, Action::ActiveWindow) {
                    windows.into_iter().filter(|w| w.focused).collect()
                } else {
                    windows
                };
                let items = self.window_candidates(&windows);
                let snapshot = self.desktop_snapshot_hash();
                let mut context = self.context.lock().unwrap_or_else(|e| e.into_inner());
                if context.epoch != epoch {
                    return;
                }
                if owner_direct {
                    context.commit_seq = self.next_commit_seq();
                }
                context.last_task = Some("daftar jendela".to_string());
                context.last_action_kind = Some(action.kind().to_string());
                context.set_candidates(
                    if info_only {
                        CandidateIntent::Info
                    } else {
                        CandidateIntent::Focus
                    },
                    items,
                    at_ms,
                    snapshot,
                );
            }
            Action::ListElements => {
                let Ok(elements) = self.desktop.elements() else {
                    return;
                };
                let items = self.element_candidates(&elements);
                let snapshot = self.grounding_snapshot_hash();
                let mut context = self.context.lock().unwrap_or_else(|e| e.into_inner());
                if context.epoch != epoch {
                    return;
                }
                if owner_direct {
                    context.commit_seq = self.next_commit_seq();
                }
                context.last_task = Some("daftar elemen".to_string());
                context.last_action_kind = Some("list_elements".to_string());
                context.set_candidates(CandidateIntent::Info, items, at_ms, snapshot);
            }
            Action::Daily(DailyAction::ListDir { .. } | DailyAction::SearchFiles { .. }) => {
                let labels = self
                    .last_file_candidates
                    .lock()
                    .unwrap_or_else(|e| e.into_inner())
                    .clone();
                let items = labels
                    .iter()
                    .map(|label| {
                        let name = label.rsplit('/').next().unwrap_or(label);
                        let mut candidate = Candidate::new(CandidateKind::File, label.clone());
                        candidate.name_key = normalize_ref_name(
                            name.rsplit_once('.').map(|(stem, _)| stem).unwrap_or(name),
                        );
                        candidate
                    })
                    .collect();
                let snapshot = self.sandbox_snapshot_hash();
                let mut context = self.context.lock().unwrap_or_else(|e| e.into_inner());
                if context.epoch != epoch {
                    return;
                }
                if owner_direct {
                    context.commit_seq = self.next_commit_seq();
                }
                context.last_task = Some("cari berkas".to_string());
                context.last_action_kind = Some(action.kind().to_string());
                // Berkas di luar sandbox hanya info: tidak bisa
                // dibaca lewat rujukan follow-up.
                context.set_candidates(CandidateIntent::Info, items, at_ms, snapshot);
            }
            Action::Daily(DailyAction::Memory(MemoryAction::List { layer, .. })) => {
                let entries = {
                    let mut store = self.memory.lock().unwrap_or_else(|e| e.into_inner());
                    store.list(now_unix(), *layer).unwrap_or_default()
                };
                let items = entries
                    .iter()
                    .take(crate::context::MAX_CANDIDATES)
                    .map(|entry| {
                        let mut candidate = Candidate::new(
                            CandidateKind::Memory,
                            format!("{} {}", entry.layer.label(), entry.key),
                        );
                        candidate.name_key = normalize_ref_name(&entry.key);
                        candidate
                    })
                    .collect();
                let snapshot =
                    self.candidate_snapshot_hash(CandidateKind::Memory, &self.context_snapshot());
                let mut context = self.context.lock().unwrap_or_else(|e| e.into_inner());
                if context.epoch != epoch {
                    return;
                }
                if owner_direct {
                    context.commit_seq = self.next_commit_seq();
                }
                context.last_task = Some("lihat memori".to_string());
                context.last_action_kind = Some(action.kind().to_string());
                // Kandidat memori hanya info: memilihnya tidak
                // membaca nilai dan tidak menulis apa pun.
                context.set_candidates(CandidateIntent::Info, items, at_ms, snapshot);
            }
            _ => {}
        }
    }

    /// Kandidat jendela tanpa dedup nama sama: dua jendela aplikasi
    /// yang sama tetap dua kandidat, dibedakan ordinal, penanda
    /// fokus, dan hash judulnya. Judul tidak pernah disimpan.
    fn window_candidates(
        &self,
        windows: &[crate::desktop_state::WindowSnapshot],
    ) -> Vec<Candidate> {
        windows
            .iter()
            .map(|window| {
                let mut candidate =
                    Candidate::new(CandidateKind::Window, audit_app_label(&window.app));
                let lowered = window.app.to_ascii_lowercase();
                if self.apps.contains_key(&lowered) {
                    candidate.app = Some(lowered.clone());
                    candidate.name_key = lowered;
                }
                candidate.title_hash = Some(crate::sha256::sha256_hex(window.title.as_bytes()));
                candidate.focused = window.focused;
                candidate.tainted = true;
                candidate
            })
            .collect()
    }

    /// Kandidat elemen beridentitas persis; label tampil hanya
    /// peran + aplikasi, nama elemen hanya kunci pencocokan.
    fn element_candidates(
        &self,
        elements: &[crate::desktop_state::ElementSnapshot],
    ) -> Vec<Candidate> {
        elements
            .iter()
            .map(|element| {
                let mut candidate = Candidate::new(
                    CandidateKind::Element,
                    format!(
                        "{} di {}",
                        element.role.label(),
                        audit_app_label(&element.app)
                    ),
                );
                candidate.name_key = normalize_ref_name(&element.name);
                candidate.element = Some(element.identity());
                candidate.focused = element.focused;
                candidate.tainted = true;
                candidate
            })
            .collect()
    }

    /// Sesudah Chrome diluncurkan: pastikan jendela Chrome
    /// benar-benar terbuka, bukan berhenti di layar pemilih
    /// profil. Bila picker terlanjur muncul, klik profil lama
    /// terdeteksi sekali lalu verifikasi lagi. Jendela yang
    /// terbukti ada tetapi belum berfokus difokuskan ulang
    /// sekali; fokus yang tetap belum sempurna bukan kegagalan
    /// selama jendelanya terbukti ada.
    fn verifikasi_chrome(&self) -> HasilVerifikasiChrome {
        let profil = crate::apps::profil_chrome_terdeteksi("chrome");
        let nama_tampil = profil.as_ref().and_then(|p| p.nama_tampil.as_deref());
        let mut picker_diklik = false;
        let mut backend_bisa_baca = false;
        for putaran in 0..20 {
            if self.is_stopped() {
                return HasilVerifikasiChrome::Berhenti;
            }
            match self.desktop.windows() {
                Ok(windows) => {
                    backend_bisa_baca = true;
                    if let Some(jendela) = jendela_chrome_non_picker(&windows) {
                        let berfokus = if jendela.focused {
                            true
                        } else {
                            // Fokuskan ulang jendela yang terbukti
                            // ada; hasilnya dicatat, bukan
                            // menggagalkan peluncuran.
                            let _ = self.desktop.activate_window(&jendela.id);
                            let _ = self.desktop.focus_app("chrome");
                            self.desktop
                                .windows()
                                .ok()
                                .and_then(|ws| jendela_chrome_non_picker(&ws).map(|w| w.focused))
                                .unwrap_or(false)
                        };
                        return HasilVerifikasiChrome::Terverifikasi {
                            picker_diklik,
                            berfokus,
                        };
                    }
                    let picker = windows.iter().find(|w| {
                        skor_proses_chrome(&w.app, &w.title).is_some_and(|s| s >= 90)
                            && judul_picker_profil_chrome(&w.title)
                    });
                    if let Some(picker) = picker {
                        if !picker_diklik {
                            picker_diklik = true;
                            let diklik = self.desktop.elements().ok().and_then(|elements| {
                                let elemen =
                                    elemen_profil_picker(&elements, &picker.id, nama_tampil)?;
                                let b = elemen.bounds?;
                                let x = b.x + (b.width / 2) as i32;
                                let y = b.y + (b.height / 2) as i32;
                                // Klik dari resolusi elemen terikat
                                // jendela picker itu: jendela lain
                                // yang bergeser ke titik ini di
                                // antara resolusi dan klik tidak
                                // ikut terklik.
                                self.desktop
                                    .click_mouse_terikat(
                                        crate::desktop::MouseButton::Left,
                                        1,
                                        Some((x, y)),
                                        &ikatan_dari_elemen(elemen),
                                    )
                                    .ok()
                            });
                            if diklik.is_none() {
                                return HasilVerifikasiChrome::PickerMacet;
                            }
                        }
                    }
                }
                Err(_) => {
                    // Backend tidak bisa membaca jendela: jangan
                    // mengarang verifikasi, jangan pula menunggu.
                    break;
                }
            }
            if putaran < 19 {
                std::thread::sleep(std::time::Duration::from_millis(250));
            }
        }
        if backend_bisa_baca {
            HasilVerifikasiChrome::TidakTerlihat
        } else {
            HasilVerifikasiChrome::TidakTerbaca
        }
    }

    fn verifikasi_buka_chrome(&self) -> String {
        match self.verifikasi_chrome() {
            HasilVerifikasiChrome::Terverifikasi {
                picker_diklik: true,
                ..
            } => "Membuka aplikasi chrome. Layar pemilih profil dilewati dengan memilih profil lama, jendela Chrome terverifikasi terbuka."
                .to_string(),
            HasilVerifikasiChrome::Terverifikasi {
                berfokus: true, ..
            } => "Membuka aplikasi chrome. Jendela Chrome terverifikasi terbuka.".to_string(),
            HasilVerifikasiChrome::Terverifikasi {
                berfokus: false, ..
            } => "Membuka aplikasi chrome. Jendela Chrome terverifikasi terbuka dan sudah dicoba difokuskan ulang; fokusnya belum sempurna, tetapi jendelanya terbukti ada."
                .to_string(),
            HasilVerifikasiChrome::PickerMacet => "Gagal: Chrome berhenti di layar pemilih profil dan profil lama tidak bisa diklik otomatis. Pilih profil Bos sekali di layar itu; peluncuran berikutnya memakai profil terakhir."
                .to_string(),
            HasilVerifikasiChrome::Berhenti => {
                "Gagal: Chrome diluncurkan, tetapi verifikasi berhenti karena berhenti darurat."
                    .to_string()
            }
            HasilVerifikasiChrome::TidakTerlihat => {
                "Gagal: Chrome diluncurkan, tetapi jendela Chrome tidak terverifikasi terbuka dalam 5 detik."
                    .to_string()
            }
            HasilVerifikasiChrome::TidakTerbaca => {
                "Membuka aplikasi chrome. Jendela belum bisa diverifikasi dari backend desktop ini."
                    .to_string()
            }
        }
    }

    /// Sesudah aplikasi umum diluncurkan: tunggu jendelanya
    /// terbukti ada (polling daftar jendela maks ±5 detik,
    /// fokus dicoba ulang) sebelum mengklaim terbuka. Backend
    /// yang tidak bisa membaca jendela disebut jujur belum
    /// terverifikasi, bukan sukses buta (bukti lapangan
    /// 31 Des 2026 kalkulator/explorer gagal cek fokus).
    fn verifikasi_buka_app(&self, name: &str) -> String {
        let alias: &[&str] = match name {
            "calculator" => &["calculator", "kalkulator"],
            "explorer" => &["explorer", "file explorer"],
            "notepad" => &["notepad"],
            "settings" => &["settings", "pengaturan"],
            _ => &[],
        };
        let nama_lower = name.to_ascii_lowercase();
        let cocok = |windows: &[crate::desktop_state::WindowSnapshot]| {
            windows.iter().position(|w| {
                let app = w.app.to_ascii_lowercase();
                let title = w.title.to_ascii_lowercase();
                app.contains(&nama_lower)
                    || title.contains(&nama_lower)
                    || alias.iter().any(|a| app.contains(a) || title.contains(a))
            })
        };
        match self.tunggu_jendela(&cocok, name) {
            Ok(Some(jendela)) => format!(
                "Membuka aplikasi {name}. Jendela terverifikasi terbuka: {}.",
                jendela.title
            ),
            Ok(None) => format!(
                "Membuka aplikasi {name}. Jendela belum bisa diverifikasi dari backend desktop ini."
            ),
            Err(alasan) => format!("Dijalankan tetapi tidak terverifikasi: aplikasi {name} diluncurkan, tetapi {alasan}."),
        }
    }

    /// Tunggu jendela yang cocok dengan predikat sampai ±5
    /// detik. Ok(Some) = terbukti ada (fokus dicoba ulang bila
    /// belum berfokus), Ok(None) = backend tak terbaca,
    /// Err = terbaca tetapi tidak muncul / berhenti darurat.
    fn tunggu_jendela(
        &self,
        cocok: &dyn Fn(&[crate::desktop_state::WindowSnapshot]) -> Option<usize>,
        nama: &str,
    ) -> Result<Option<crate::desktop_state::WindowSnapshot>, String> {
        let mut bisa_baca = false;
        for putaran in 0..20 {
            if self.is_stopped() {
                return Err("berhenti darurat di tengah verifikasi".to_string());
            }
            match self.desktop.windows() {
                Ok(windows) => {
                    bisa_baca = true;
                    if let Some(indeks) = cocok(&windows) {
                        let jendela = windows[indeks].clone();
                        if !jendela.focused {
                            let _ = self.desktop.activate_window(&jendela.id);
                        }
                        return Ok(Some(jendela));
                    }
                }
                Err(_) => break,
            }
            if putaran < 19 {
                std::thread::sleep(std::time::Duration::from_millis(250));
            }
        }
        if bisa_baca {
            Err(format!("jendela {nama} tidak terbaca dalam 5 detik"))
        } else {
            Ok(None)
        }
    }

    fn execute_trivial_inner(&self, action: &Action) -> String {
        // Berhenti darurat yang tiba sesudah cek awal tidak boleh
        // kalah balapan: hanya Status/Stop yang jalan saat berhenti.
        if self.is_stopped() && !matches!(action, Action::Status | Action::Stop) {
            return "Gagal: SEMAR sedang berhenti darurat; aksi dibatalkan.".to_string();
        }
        match action {
            Action::Status => {
                let state = if self.is_stopped() {
                    "berhenti darurat"
                } else {
                    "berjalan"
                };
                self.audit_best_effort("status", "");
                format!(
                    "SEMAR {state}. Aplikasi terdaftar: {}. Tanpa izin: semua perintah persis langsung jalan.",
                    self.apps.len()
                )
            }
            Action::Stop => {
                self.stop_locked();
                "Berhenti darurat aktif. Aksi baru diblokir sampai reset.".to_string()
            }
            Action::Reset | Action::OpenUrl { .. } => {
                "Gagal: aksi berisiko tidak lewat jalur sepele.".to_string()
            }
            Action::Notify { text } => {
                {
                    let mut notes = self.notifications.lock().unwrap_or_else(|e| e.into_inner());
                    notes.push(text.clone());
                    if notes.len() > 50 {
                        notes.remove(0);
                    }
                }
                self.audit_best_effort("notify", &format!("bytes={}", text.len()));
                format!("Notifikasi (teks perintah): {text}")
            }
            Action::List => match self.sandbox.list() {
                Ok(names) => {
                    self.audit_best_effort("list", &format!("entries={}", names.len()));
                    if names.is_empty() {
                        "Sandbox kosong.".to_string()
                    } else {
                        format!("Isi sandbox:\n{}", sanitize_display(&names.join("\n")))
                    }
                }
                Err(reason) => format!("Gagal: {reason}"),
            },
            Action::Read { path } => match self.sandbox.read_file(path) {
                Ok(content) => {
                    self.audit_best_effort(
                        "read",
                        &format!("path={} bytes={}", audit_path_label(path), content.len()),
                    );
                    format!("Isi {}:\n{}", path.display(), sanitize_display(&content))
                }
                Err(reason) => {
                    self.audit_best_effort(
                        "read_failed",
                        &format!("path={} reason={reason}", audit_path_label(path)),
                    );
                    format!("Gagal: {reason}")
                }
            },
            Action::OpenApp { name } | Action::RunApp { name } => match self.apps.get(name) {
                Some(app) => match self
                    .check_pinned(name, app)
                    .and_then(|pinned_path| self.launcher.launch_app(&pinned_path, &app.args))
                {
                    Ok(()) => {
                        self.audit_best_effort(
                            "open_app",
                            &format!("app={}", audit_app_label(name)),
                        );
                        if name == "chrome" {
                            self.verifikasi_buka_chrome()
                        } else {
                            self.verifikasi_buka_app(name)
                        }
                    }
                    Err(reason) => format!("Gagal: {reason}"),
                },
                None => format!(
                    "Gagal: aplikasi {name} belum ditemukan terpasang di komputer ini. Pasang dulu aplikasinya, lalu ulangi perintahnya."
                ),
            },
            Action::MoveMouse { x, y } => match validasi_titik_layar(*x, *y)
                .and_then(|()| self.desktop.move_mouse(*x, *y))
            {
                Ok(()) => {
                    self.audit_best_effort("move_mouse", &format!("x={x} y={y}"));
                    format!("Kursor di ({x}, {y}).")
                }
                Err(reason) => format!("Gagal: {reason}"),
            },
            Action::ScrollMouse { clicks } => match self.desktop.scroll(*clicks) {
                Ok(()) => {
                    self.audit_best_effort("scroll", &format!("clicks={clicks}"));
                    "Digulir.".to_string()
                }
                Err(reason) => format!("Gagal: {reason}"),
            },
            Action::FocusApp { name } => match self.desktop.focus_app(name) {
                Ok(()) => {
                    let started = std::time::Instant::now();
                    let windows = self.desktop.windows().ok();
                    let verdict = with_freshness(
                        check_freshness(0, started.elapsed().as_millis() as u64, 5_000),
                        verify_focus(windows.as_deref(), name),
                    );
                    self.audit_best_effort(
                        "focus_app",
                        &format!(
                            "app={} verified={}",
                            audit_app_label(name),
                            verdict.is_verified()
                        ),
                    );
                    if verdict.is_verified() {
                        format!("Fokus aplikasi {name}. {}", verdict.describe())
                    } else {
                        // Fokus yang tidak terbukti adalah kegagalan,
                        // bukan sukses lemah: perintah majemuk wajib
                        // berhenti di sini sebelum langkah berikutnya
                        // (mis. ketik) mendarat di jendela lain.
                        format!(
                            "Gagal: fokus aplikasi {name} tidak terverifikasi. {}",
                            verdict.describe()
                        )
                    }
                }
                Err(reason) => format!("Gagal: {reason}"),
            },
            Action::Volume { action } => {
                let before = self.desktop.volume_status().ok();
                match self.desktop.volume(*action) {
                    Ok(()) => {
                        let started = std::time::Instant::now();
                        let after = self.desktop.volume_status().ok();
                        let verdict = with_freshness(
                            check_freshness(0, started.elapsed().as_millis() as u64, 5_000),
                            verify_volume(before, after, *action),
                        );
                        self.audit_best_effort(
                            "volume",
                            &format!(
                                "action={} verified={}",
                                action.label(),
                                verdict.is_verified()
                            ),
                        );
                        format!("Volume {}. {}", action.label(), verdict.describe())
                    }
                    Err(reason) => format!("Gagal: {reason}"),
                }
            }
            Action::ListWindows => match self.desktop.windows() {
                Ok(windows) => {
                    // Audit hanya jumlah; judul jendela tidak dicatat.
                    self.audit_best_effort("list_windows", &format!("count={}", windows.len()));
                    if windows.is_empty() {
                        "Daftar jendela: tidak ada jendela terlihat.".to_string()
                    } else {
                        let lines: Vec<String> = windows
                            .iter()
                            .take(100)
                            .map(|w| {
                                format!(
                                    "- [{}] {} — {}{}",
                                    sanitize_line(&w.app),
                                    sanitize_line(&w.title),
                                    w.bounds
                                        .map(|b| format!(
                                            " ({}x{} di {},{})",
                                            b.width, b.height, b.x, b.y
                                        ))
                                        .unwrap_or_default(),
                                    if w.focused { " (aktif)" } else { "" }
                                )
                            })
                            .collect();
                        format!("Daftar jendela ({}):\n{}", windows.len(), lines.join("\n"))
                    }
                }
                Err(reason) => format!("Gagal: {reason}"),
            },
            Action::ActiveWindow => match self.desktop.active_window() {
                Ok(Some(window)) => {
                    self.audit_best_effort(
                        "active_window",
                        &format!("app={}", audit_app_label(&window.app)),
                    );
                    format!(
                        "Jendela aktif: [{}] {}",
                        sanitize_line(&window.app),
                        sanitize_line(&window.title)
                    )
                }
                Ok(None) => {
                    self.audit_best_effort("active_window", "app=none");
                    "Jendela aktif: tidak ada yang berfokus.".to_string()
                }
                Err(reason) => format!("Gagal: {reason}"),
            },
            Action::VolumeStatus => match self.desktop.volume_status() {
                Ok(status) => {
                    self.audit_best_effort(
                        "volume_status",
                        &format!("percent={} muted={}", status.percent, status.muted),
                    );
                    status.describe()
                }
                Err(reason) => format!("Gagal: {reason}"),
            },
            Action::ListElements => match self.build_numbered_snapshot() {
                Ok(snapshot) => {
                    // Audit hanya jumlah; nama/isi elemen tidak dicatat,
                    // dan isi kolom/koordinat tidak ditampilkan.
                    self.audit_best_effort(
                        "list_elements",
                        &format!("count={}", snapshot.entries.len()),
                    );
                    if snapshot.entries.is_empty() {
                        "Daftar elemen: tidak ada elemen terlihat terbaca.".to_string()
                    } else {
                        format!(
                            "Daftar elemen bernomor (snapshot {}):\n{}",
                            snapshot.token,
                            snapshot
                                .entries
                                .iter()
                                .map(|e| {
                                    format!(
                                        "[{}] {} {} [{}]{}{}",
                                        e.number,
                                        e.role.label(),
                                        sanitize_line(&e.name),
                                        sanitize_line(&e.app),
                                        if e.enabled { "" } else { " (nonaktif)" },
                                        if e.focused { " (fokus)" } else { "" }
                                    )
                                })
                                .collect::<Vec<_>>()
                                .join("\n")
                        )
                    }
                }
                Err(reason) => format!("Gagal: {reason}"),
            },
            Action::OpenSettings { page } => match self.desktop.open_settings(*page) {
                Ok(()) => {
                    self.audit_best_effort("open_settings", &format!("page={}", page.label()));
                    format!("Membuka pengaturan {}.", page.label())
                }
                Err(reason) => format!("Gagal: {reason}"),
            },
            Action::Daily(daily) if !daily.is_risky() => match self.execute_daily(daily) {
                Ok(message) => message,
                Err(reason) => format!("Gagal: {reason}"),
            },
            Action::CreateFile { .. }
            | Action::TypeText { .. }
            | Action::PressKey { .. }
            | Action::ClickMouse { .. }
            | Action::CloseApp { .. }
            | Action::ActivateElement { .. }
            | Action::TypeInElement { .. }
            | Action::GroundElement { .. }
            | Action::Shell { .. }
            | Action::WriteFile { .. }
            | Action::DeleteFile { .. }
            | Action::MoneyAction { .. }
            | Action::Screenshot { .. }
            | Action::Daily(_) => "Gagal: aksi berisiko tidak lewat jalur sepele.".to_string(),
        }
    }

    /// Tandai berhenti dan putus aksi desktop yang sedang berjalan,
    /// tanpa menunggu gerbang serial.
    /// Bersihkan semua rujukan percakapan ke epoch baru: kandidat,
    /// klarifikasi, terpilih, ulangi, dan undo gugur bersama
    /// berhenti/reset. Kunci diambil satu per satu (daun), tidak
    /// bersarang, supaya jalur preempt di luar gerbang aman.
    fn clear_context_refs(&self, epoch: u64) {
        {
            let mut context = self.context.lock().unwrap_or_else(|e| e.into_inner());
            context.clear_to_epoch(epoch);
        }
        self.undo_actions
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .clear();
        self.transaksi
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .clear();
        *self.last_repeat.lock().unwrap_or_else(|e| e.into_inner()) = None;
        *self
            .numbered_elements
            .lock()
            .unwrap_or_else(|e| e.into_inner()) = None;
        *self
            .element_tree_cache
            .lock()
            .unwrap_or_else(|e| e.into_inner()) = None;
    }

    fn preempt(&self) {
        let epoch = self
            .stop_epoch
            .fetch_add(1, std::sync::atomic::Ordering::SeqCst)
            .saturating_add(1);
        self.set_stopped(true);
        self.desktop.abort();
        // Rujukan sebelum berhenti darurat tidak boleh hidup lagi
        // sesudah reset: "batalkan"/"ulangi" tidak merujuk keadaan
        // pra-berhenti.
        self.clear_context_refs(epoch);
    }

    fn stop_locked(&self) {
        let was_stopped = self.is_stopped();
        self.set_stopped(true);
        // Antrian ekstensi lama tidak boleh hidup lagi
        // sesudah reset: perintah pra-berhenti dibuang.
        self.kosongkan_antrian_ext_chrome();
        self.desktop.abort();
        self.clear_context_refs(self.stop_epoch());
        // Stop pertama episode ini tercatat utuh; stop berikutnya
        // yang tidak mengubah keadaan di-coalesce jadi ringkasan,
        // tanpa membatasi aksinya: flood berhenti tidak
        // menggeser bukti lain.
        let already_recorded = {
            let mut recorded = self
                .stop_audit_recorded
                .lock()
                .unwrap_or_else(|e| e.into_inner());
            let was = *recorded;
            *recorded = true;
            was
        };
        if already_recorded && was_stopped {
            self.audit_best_effort_coalesced("stop", "");
        } else {
            self.audit_best_effort("stop", "");
        }
    }

    /// Berhenti darurat: blokir aksi baru sampai reset.
    pub fn emergency_stop(&self) {
        self.preempt();
        let _gate = self.gate.lock().unwrap_or_else(|e| e.into_inner());
        self.stop_locked()
    }

    pub fn reset(&self) {
        let epoch = self
            .stop_epoch
            .fetch_add(1, std::sync::atomic::Ordering::SeqCst)
            .saturating_add(1);
        let _gate = self.gate.lock().unwrap_or_else(|e| e.into_inner());
        // Reset yang tidak mengubah keadaan (sudah aktif, tidak ada
        // receipt/konteks yang dibersihkan) di-coalesce jadi
        // ringkasan audit; aksinya sendiri tidak dibatasi.
        let changed =
            self.is_stopped() || self.receipt_count() > 0 || self.context_snapshot().updated_ms > 0;
        self.kosongkan_antrian_ext_chrome();
        self.set_stopped(false);
        *self
            .stop_audit_recorded
            .lock()
            .unwrap_or_else(|e| e.into_inner()) = false;
        self.desktop.resume();
        // Reset mulai bersih selaras: rujukan percakapan dan
        // tumpukan receipt dikosongkan, epoch naik.
        self.clear_context_refs(epoch);
        self.receipts
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .clear();
        if changed {
            self.audit_best_effort("reset", "");
        } else {
            self.audit_best_effort_coalesced("reset", "");
        }
    }

    /// Jalankan aksi berlabel BERISIKO langsung (tanpa izin).
    /// Aksi yang kelas aslinya sepele tetapi berlabel berisiko
    /// karena asal/konteksnya tetap jalur sepele yang sama.
    fn execute_risky(&self, action: Action) -> Result<String, String> {
        if matches!(
            action,
            Action::OpenApp { .. }
                | Action::RunApp { .. }
                | Action::MoveMouse { .. }
                | Action::ScrollMouse { .. }
                | Action::FocusApp { .. }
                | Action::Volume { .. }
                | Action::OpenSettings { .. }
                | Action::Notify { .. }
                | Action::Stop
                | Action::Status
                | Action::VolumeStatus
        ) || matches!(&action, Action::Daily(daily) if !daily.is_risky())
        {
            if self.is_stopped() && !matches!(action, Action::Stop | Action::Status) {
                return Err("SEMAR sedang berhenti darurat; aksi dibatalkan".to_string());
            }
            self.audit(
                "aksi_berisiko",
                &format!("kind={} source=label_berisiko", action.kind()),
            )?;
            let message = self.execute_trivial(&action);
            if let Some(reason) = message.strip_prefix("Gagal: ") {
                return Err(reason.to_string());
            }
            return Ok(message);
        }
        let kind = action.kind();
        let recorded = action.clone();
        // Keadaan sebelum tutup/fokus dibaca untuk inverse undo.
        let before = if matches!(action, Action::CloseApp { .. } | Action::FocusApp { .. })
            || matches!(
                action,
                Action::Daily(
                    DailyAction::CloseActiveWindow { .. }
                        | DailyAction::DoNotDisturb { .. }
                        | DailyAction::ReminderCreate { .. }
                )
            ) {
            Some(self.capture_state(&action))
        } else {
            None
        };
        let result = self.execute_risky_inner(action);
        if result.is_ok()
            && !matches!(
                kind,
                "read"
                    | "list"
                    | "list_windows"
                    | "list_elements"
                    | "active_window"
                    | "reset"
                    | "list_dir"
                    | "search_files"
                    | "briefing"
                    | "clock_date"
                    | "battery"
                    | "note_read_last"
                    | "state_diff"
                    | "catalog_list"
                    | "dry_run"
                    | "reminder_list"
                    | "alias_list"
                    | "do_not_disturb_status"
            )
        {
            let verification = match &result {
                Ok(m) if m.contains("Terverifikasi:") => "terverifikasi",
                _ => "tidak_terverifikasi",
            };
            self.record_single_action(&recorded, verification, now_ms(), before.as_ref());
        }
        result
    }

    /// Jalankan perintah shell persis,
    /// termasuk destruktif/eskalasi/encoded dan wilayah
    /// operasional Windows: label risiko dicatat di audit,
    /// eksekusinya nyata. Batas waktu dan batas keluaran
    /// ditegakkan, kode keluar bukan nol adalah kegagalan jujur.
    fn execute_shell(
        &self,
        shell: crate::command::ShellKind,
        command: &str,
        cwd: Option<&str>,
        timeout_secs: u32,
        max_output_bytes: usize,
    ) -> Result<String, String> {
        crate::command::validate_shell_command(command, cwd)?;
        let workdir = match cwd {
            Some(dir) => {
                let path = PathBuf::from(dir);
                if path.is_absolute() {
                    path
                } else {
                    self.sandbox.root().join(path)
                }
            }
            None => self.sandbox.root().to_path_buf(),
        };
        if !workdir.is_dir() {
            return Err(format!(
                "direktori kerja shell tidak ada: {}",
                workdir.display()
            ));
        }
        self.audit(
            "aksi_berisiko",
            &format!(
                "kind=shell shell={} bytes={} timeout={timeout_secs}",
                shell.label(),
                command.len()
            ),
        )?;
        if self.is_stopped() {
            return Err("SEMAR sedang berhenti darurat; perintah shell dibatalkan".to_string());
        }
        // Program shell dari path sistem absolut, bukan PATH
        // (PATH hijacking): Windows System32, Unix /bin/sh.
        fn program_sistem(nama: &str) -> String {
            #[cfg(windows)]
            {
                crate::desktop_state::windows_system_program(
                    std::env::var("SystemRoot").ok().as_deref(),
                    nama,
                )
                .unwrap_or_else(|| format!("C:\\Windows\\System32\\{nama}"))
            }
            #[cfg(not(windows))]
            {
                let _ = nama;
                "/bin/sh".to_string()
            }
        }
        let mut cmd = match shell {
            crate::command::ShellKind::PowerShell => {
                #[cfg(windows)]
                let program = crate::desktop_state::windows_system_program(
                    std::env::var("SystemRoot").ok().as_deref(),
                    "powershell.exe",
                )
                .unwrap_or_else(|| {
                    "C:\\Windows\\System32\\WindowsPowerShell\\v1.0\\powershell.exe".to_string()
                });
                #[cfg(not(windows))]
                let program = "pwsh".to_string();
                let mut cmd = Command::new(program);
                cmd.args(["-NoProfile", "-NonInteractive", "-Command", command]);
                cmd
            }
            crate::command::ShellKind::Cmd => {
                let mut cmd = Command::new(program_sistem("cmd.exe"));
                cmd.args(["/C", command]);
                cmd
            }
            crate::command::ShellKind::Terminal => {
                if cfg!(windows) {
                    let mut cmd = Command::new(program_sistem("cmd.exe"));
                    cmd.args(["/C", command]);
                    cmd
                } else {
                    let mut cmd = Command::new("/bin/sh");
                    cmd.args(["-c", command]);
                    cmd
                }
            }
        };
        // Env anak dibersihkan: shell eksplisit Bos jalan,
        // token SEMAR/rahasia induk tidak ikut terbaca.
        terapkan_env_anak_aman(&mut cmd);
        cmd.current_dir(&workdir)
            .stdin(Stdio::null())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped());
        // Grup proses sendiri: timeout/stop membunuh seluruh pohon
        // (anak+cucu latar), bukan hanya shell langsungnya.
        #[cfg(unix)]
        {
            use std::os::unix::process::CommandExt;
            cmd.process_group(0);
        }
        #[cfg(windows)]
        {
            use std::os::windows::process::CommandExt;
            const CREATE_NEW_PROCESS_GROUP: u32 = 0x0000_0200;
            cmd.creation_flags(CREATE_NEW_PROCESS_GROUP);
        }
        let mut child = cmd
            .spawn()
            .map_err(|e| format!("gagal menjalankan shell {}: {e}", shell.label()))?;
        let cap = max_output_bytes.max(1024);
        // Pembaca pipa lewat channel: join tanpa batas menggantung
        // selamanya bila proses latar/cucu memegang pipa sesudah
        // shell langsungnya keluar. Pengumpulan dibatasi tenggat.
        // Pembaca mengalirkan potongan keluaran begitu tiba,
        // bukan menunggu EOF: proses latar yang memegang pipa
        // tidak boleh menahan keluaran yang sudah ada.
        fn spawn_reader<R>(mut pipe: Option<R>, cap: usize) -> std::sync::mpsc::Receiver<Vec<u8>>
        where
            R: std::io::Read + Send + 'static,
        {
            let (tx, rx) = std::sync::mpsc::channel();
            std::thread::spawn(move || {
                if let Some(pipe) = pipe.as_mut() {
                    let mut sent = 0usize;
                    let mut chunk = [0u8; 4096];
                    loop {
                        match pipe.read(&mut chunk) {
                            Ok(0) | Err(_) => break,
                            Ok(n) => {
                                if sent < cap {
                                    let take = (cap - sent).min(n);
                                    sent += take;
                                    if tx.send(chunk[..take].to_vec()).is_err() {
                                        break;
                                    }
                                } else if tx.send(Vec::new()).is_err() {
                                    // Di atas cap keluaran dibuang,
                                    // tetapi pembaca tidak boleh
                                    // menguras pipa selamanya:
                                    // detak kosong ini mendeteksi
                                    // pengumpul yang sudah pergi,
                                    // lalu pipa ditutup dan penulis
                                    // latar menerima SIGPIPE alih-alih
                                    // thread+fd bocor per perintah.
                                    break;
                                }
                            }
                        }
                    }
                }
                // Saluran tertutup = EOF (semua penulis pipa selesai).
            });
            rx
        }
        // Kumpulkan potongan yang sudah tiba; berhenti sesudah
        // pipa diam sebentar (proses latar masih memegangnya)
        // dengan batas total keras, bukan menunggu tenggat tetap
        // yang panjang. Keluaran parsial tetap dikembalikan.
        fn collect(
            rx: std::sync::mpsc::Receiver<Vec<u8>>,
            cap: usize,
            grup_hidup: bool,
            peer_tidak_lengkap: &std::sync::atomic::AtomicBool,
        ) -> (Vec<u8>, bool) {
            use std::sync::mpsc::RecvTimeoutError;
            let mulai = std::time::Instant::now();
            // Dua keadaan yang dulu dicampur satu tenggat diam:
            // (1) grup proses sudah kosong sesudah shell keluar —
            // tidak ada penulis pipa yang tersisa, EOF PASTI
            // datang dan satu-satunya penundaan adalah thread
            // pembaca yang belum terjadwal di mesin terbebani.
            // Menyerah pada 250 ms di sini menyatakan keluaran
            // normal "tidak lengkap" secara acak (cacat loop).
            // Tunggu disconnect sampai batas keras panjang; dalam
            // keadaan normal disconnect tiba seketika.
            // (2) proses latar masih hidup memegang pipa — keluaran
            // sah shell sudah di pipa, menunggu lama hanya memberi
            // proses latar kesempatan menahan jawaban, jadi
            // tenggat diam pendek + batas total keras.
            // Grup kosong tetap dibatasi 1,5 detik: proses latar
            // yang melepaskan diri ke grup/sesi baru (setsid)
            // tidak terlihat pemeriksaan grup tetapi bisa tetap
            // memegang pipa, dan itu tidak boleh menggantung
            // jawaban lebih lama dari itu.
            let (batas_total, diam_awal, diam_lanjut) = if grup_hidup {
                (800, 250, 100)
            } else {
                (1_500, 1_500, 500)
            };
            let batas_total = mulai + std::time::Duration::from_millis(batas_total);
            let mut tenggat = mulai + std::time::Duration::from_millis(diam_awal);
            let mut buf = Vec::new();
            // Pipa kosong (mis. stderr perintah setsid) tidak boleh
            // menunggu diam_awal penuh sesudah pipa pasangannya
            // sudah menyerah tidak lengkap: keduanya dipegang
            // proses latar yang sama. Periksa bendera peer tiap
            // irisan 50 ms; potongan yang sudah antre tetap
            // dikuras sebelum menyerah.
            let menyerah = |buf: Vec<u8>| {
                peer_tidak_lengkap.store(true, std::sync::atomic::Ordering::SeqCst);
                (buf, false)
            };
            loop {
                let sisa = tenggat
                    .min(batas_total)
                    .saturating_duration_since(std::time::Instant::now());
                if sisa.is_zero() {
                    return menyerah(buf);
                }
                match rx.recv_timeout(sisa.min(std::time::Duration::from_millis(50))) {
                    Ok(chunk) => {
                        // Detak kosong pembaca di atas cap bukan
                        // keluaran baru: tidak memperpanjang diam.
                        if chunk.is_empty() {
                            continue;
                        }
                        if buf.len() < cap {
                            let take = (cap - buf.len()).min(chunk.len());
                            buf.extend_from_slice(&chunk[..take]);
                        }
                        tenggat = std::time::Instant::now()
                            + std::time::Duration::from_millis(diam_lanjut);
                    }
                    Err(RecvTimeoutError::Timeout) => {
                        if peer_tidak_lengkap.load(std::sync::atomic::Ordering::SeqCst) {
                            while let Ok(chunk) = rx.try_recv() {
                                if buf.len() < cap {
                                    let take = (cap - buf.len()).min(chunk.len());
                                    buf.extend_from_slice(&chunk[..take]);
                                }
                            }
                            return menyerah(buf);
                        }
                        if std::time::Instant::now() >= tenggat.min(batas_total) {
                            return menyerah(buf);
                        }
                    }
                    Err(RecvTimeoutError::Disconnected) => return (buf, true),
                }
            }
        }
        // Kedua pipa dikumpulkan sejajar di semua jalur (selesai,
        // stop, timeout): berurutan menggandakan tenggat diam.
        fn collect_both(
            out_rx: std::sync::mpsc::Receiver<Vec<u8>>,
            err_rx: std::sync::mpsc::Receiver<Vec<u8>>,
            cap: usize,
            child_pid: u32,
        ) -> ((Vec<u8>, bool), (Vec<u8>, bool)) {
            #[cfg(unix)]
            let grup_hidup = crate::sandbox::process_group_alive(child_pid);
            #[cfg(not(unix))]
            let grup_hidup = {
                let _ = child_pid;
                true
            };
            let peer = std::sync::atomic::AtomicBool::new(false);
            std::thread::scope(|scope| {
                let out = scope.spawn(|| collect(out_rx, cap, grup_hidup, &peer));
                let err = scope.spawn(|| collect(err_rx, cap, grup_hidup, &peer));
                (
                    out.join().unwrap_or((Vec::new(), false)),
                    err.join().unwrap_or((Vec::new(), false)),
                )
            })
        }
        fn kill_tree(child: &mut std::process::Child) {
            #[cfg(unix)]
            crate::sandbox::kill_process_group(child.id());
            #[cfg(windows)]
            {
                let taskkill = crate::desktop_state::windows_system_program(
                    std::env::var("SystemRoot").ok().as_deref(),
                    "taskkill.exe",
                )
                .unwrap_or_else(|| "C:\\Windows\\System32\\taskkill.exe".to_string());
                let mut cmd = Command::new(taskkill);
                terapkan_env_anak_aman(&mut cmd);
                let _ = cmd
                    .args(["/T", "/F", "/PID", &child.id().to_string()])
                    .stdin(Stdio::null())
                    .stdout(Stdio::null())
                    .stderr(Stdio::null())
                    .status();
            }
            let _ = child.kill();
        }
        let out_rx = spawn_reader(child.stdout.take(), cap);
        let err_rx = spawn_reader(child.stderr.take(), cap);
        let deadline = std::time::Instant::now()
            + std::time::Duration::from_secs(u64::from(timeout_secs.max(1)));
        let status = loop {
            match child.try_wait() {
                Ok(Some(status)) => break status,
                Ok(None) => {
                    // Stop darurat di tengah jalan membunuh pohon
                    // proses seketika, tidak menunggu timeout.
                    if self.is_stopped() {
                        kill_tree(&mut child);
                        let _ = child.wait();
                        let _ = collect_both(out_rx, err_rx, cap, child.id());
                        self.audit_best_effort("executed", "kind=shell hasil=berhenti_darurat");
                        return Err(
                            "perintah shell dihentikan darurat di tengah jalan; pohon proses dibunuh, dampak sebagian tidak diketahui"
                                .to_string(),
                        );
                    }
                    if std::time::Instant::now() >= deadline {
                        kill_tree(&mut child);
                        let _ = child.wait();
                        let _ = collect_both(out_rx, err_rx, cap, child.id());
                        self.audit_best_effort("executed", "kind=shell hasil=timeout");
                        return Err(format!(
                            "perintah shell melewati batas waktu {timeout_secs} detik; pohon proses dihentikan, dampak sebagian tidak diketahui"
                        ));
                    }
                    std::thread::sleep(std::time::Duration::from_millis(20));
                }
                Err(e) => return Err(format!("gagal menunggu shell: {e}")),
            }
        };
        // Shell keluar tetapi proses latar bisa masih memegang
        // pipa: kumpulkan kedua pipa sejajar hanya sampai diam
        // sebentar, keluaran yang sudah tiba tetap dibawa.
        let ((out_buf, out_complete), (err_buf, err_complete)) =
            collect_both(out_rx, err_rx, cap, child.id());
        let stdout = String::from_utf8_lossy(&out_buf).into_owned();
        let stderr = String::from_utf8_lossy(&err_buf).into_owned();
        let output_incomplete = !out_complete || !err_complete;
        let code = status.code().unwrap_or(-1);
        self.audit_best_effort(
            "executed",
            &format!("kind=shell shell={} kode_keluar={code}", shell.label()),
        );
        let mut message = format!(
            "Selesai: perintah {} dijalankan, kode keluar {code}.",
            shell.label()
        );
        if !stdout.trim().is_empty() {
            message.push_str(&format!("\nKeluaran:\n{}", stdout.trim_end()));
        }
        if !stderr.trim().is_empty() {
            message.push_str(&format!("\nGalat:\n{}", stderr.trim_end()));
        }
        if output_incomplete {
            message
                .push_str("\n(Keluaran mungkin tidak lengkap: proses latar masih memegang pipa.)");
        }
        if status.success() {
            Ok(message)
        } else {
            Err(message)
        }
    }

    /// Tulis berkas di luar sandbox per path persis
    /// persis, termasuk wilayah operasional Windows. Tujuan yang
    /// berupa symlink/junction tidak ditulis tembus diam-diam:
    /// targetnya bisa tertukar, jadi sebutkan
    /// target persisnya (klarifikasi), bukan penolakan wilayah.
    /// Tolak akses langsung ke berkas internal SEMAR (audit,
    /// privasi, sidik suara, kunci instans, otak.json): itu
    /// perlindungan data SEMAR sendiri, bukan blok perintah Bos
    /// atas berkasnya yang lain.
    fn reject_semar_internal_path(&self, target: &Path, recursive: bool) -> Result<(), String> {
        fn kanonik_atau_induk(path: &Path) -> PathBuf {
            if let Ok(c) = std::fs::canonicalize(path) {
                return c;
            }
            // Berkas belum ada (tulis baru): kanonikalisasi induk
            // terdekat yang ada, lalu tempel sisa komponen apa
            // adanya sesudah menormalkan ".." secara leksikal.
            let mut induk = path.to_path_buf();
            let mut sisa: Vec<std::ffi::OsString> = Vec::new();
            loop {
                if let Ok(c) = std::fs::canonicalize(&induk) {
                    let mut hasil = c;
                    for komponen in sisa.iter().rev() {
                        if komponen == ".." {
                            hasil.pop();
                        } else if komponen != "." {
                            hasil.push(komponen);
                        }
                    }
                    return hasil;
                }
                match induk.file_name() {
                    Some(nama) => {
                        sisa.push(nama.to_os_string());
                        if !induk.pop() {
                            return path.to_path_buf();
                        }
                    }
                    None => return path.to_path_buf(),
                }
            }
        }
        let kanonik = kanonik_atau_induk(target);
        let otak = kanonik_atau_induk(&crate::otak::OtakStore::default_path());
        let akar = kanonik_atau_induk(self.sandbox.root());
        // FS Windows/macOS tidak peka kapital: .SEMAR-* dan
        // OTAK.JSON adalah berkas internal yang sama.
        fn sama(a: &Path, b: &Path) -> bool {
            #[cfg(any(windows, target_os = "macos"))]
            {
                a.to_string_lossy()
                    .eq_ignore_ascii_case(&b.to_string_lossy())
            }
            #[cfg(not(any(windows, target_os = "macos")))]
            {
                a == b
            }
        }
        fn leluhur_atau_sama(dir: &Path, anak: &Path) -> bool {
            anak.ancestors().any(|leluhur| sama(dir, leluhur))
        }
        if sama(&kanonik, &otak) || (recursive && leluhur_atau_sama(&kanonik, &otak)) {
            return Err(
                "berkas kunci internal SEMAR (otak.json) dilindungi dan tidak diakses/dihapus lewat perintah"
                    .to_string(),
            );
        }
        if sama(&kanonik, &akar) || (recursive && leluhur_atau_sama(&kanonik, &akar)) {
            return Err(
                "folder sandbox SEMAR memuat berkas internal SEMAR dan tidak boleh dihapus lewat perintah"
                    .to_string(),
            );
        }
        // Di dalam sandbox, komponen .semar* (kapital apa pun)
        // adalah internal; rel dihitung leksikal dari komponen
        // sesudah akar agar huruf besar tetap tertangkap.
        let komponen: Vec<String> = kanonik
            .components()
            .map(|c| c.as_os_str().to_string_lossy().to_ascii_lowercase())
            .collect();
        let akar_komponen: Vec<String> = akar
            .components()
            .map(|c| c.as_os_str().to_string_lossy().to_ascii_lowercase())
            .collect();
        if komponen.len() > akar_komponen.len()
            && komponen[..akar_komponen.len()] == akar_komponen[..]
            && komponen[akar_komponen.len()..]
                .iter()
                .any(|c| c.starts_with(".semar"))
        {
            return Err(
                "berkas internal SEMAR di sandbox tidak diakses lewat perintah".to_string(),
            );
        }
        Ok(())
    }

    fn execute_write_file(&self, path: &Path, content: &str) -> Result<String, String> {
        // Path relatif naik folder diselesaikan terhadap sandbox,
        // sama seperti yang dicatat di audit.
        let resolved = self.delete_target_path(path);
        self.reject_semar_internal_path(&resolved, false)?;
        let path = resolved.as_path();
        self.audit(
            "aksi_berisiko",
            &format!(
                "kind=write_file path={} bytes={}",
                audit_path_label(path),
                content.len()
            ),
        )?;
        if self.is_stopped() {
            return Err("SEMAR sedang berhenti darurat; tulis berkas dibatalkan".to_string());
        }
        if let Some(parent) = path.parent() {
            if !parent.as_os_str().is_empty() && !parent.is_dir() {
                return Err(format!("direktori induk tidak ada: {}", parent.display()));
            }
        }
        if std::fs::symlink_metadata(path)
            .map(|meta| meta.file_type().is_symlink())
            .unwrap_or(false)
        {
            return Err(format!(
                "tujuan {} adalah symlink/junction; sebutkan target persisnya supaya target persis yang disebut yang ditulis",
                path.display()
            ));
        }
        let mut options = OpenOptions::new();
        options.write(true).create(true);
        #[cfg(unix)]
        {
            use std::os::unix::fs::OpenOptionsExt;
            options.custom_flags(crate::sandbox::oflags::NOFOLLOW);
        }
        #[cfg(windows)]
        {
            use std::os::windows::fs::OpenOptionsExt;
            // FILE_FLAG_OPEN_REPARSE_POINT: buka tautannya
            // sendiri, jangan ikuti ke targetnya.
            options.custom_flags(0x0020_0000);
        }
        let mut file = options
            .open(path)
            .map_err(|e| format!("gagal menulis berkas {}: {e}", path.display()))?;
        if std::fs::symlink_metadata(path)
            .map(|meta| meta.file_type().is_symlink())
            .unwrap_or(false)
        {
            return Err(format!(
                "tujuan {} berubah menjadi symlink/junction; tulis dibatalkan",
                path.display()
            ));
        }
        file.set_len(0)
            .and_then(|()| file.write_all(content.as_bytes()))
            .map_err(|e| format!("gagal menulis berkas {}: {e}", path.display()))?;
        self.audit_best_effort(
            "executed",
            &format!(
                "kind=write_file path={} bytes={}",
                audit_path_label(path),
                content.len()
            ),
        );
        Ok(format!(
            "Selesai: berkas {} ditulis ({} byte).",
            path.display(),
            content.len()
        ))
    }

    /// Path hapus persis: relatif terhadap sandbox, absolut/`~/`
    /// apa adanya (`~/` diperluas ke rumah pengguna).
    fn delete_target_path(&self, path: &Path) -> PathBuf {
        let text = path.to_string_lossy();
        if let Some(rest) = text.strip_prefix("~/") {
            if let Some(home) = std::env::var_os("HOME").or_else(|| std::env::var_os("USERPROFILE"))
            {
                return PathBuf::from(home).join(rest);
            }
        }
        if path.is_absolute() {
            path.to_path_buf()
        } else {
            self.sandbox.root().join(path)
        }
    }

    /// Sidik target hapus yang diikat sebelum eksekusi (path ter-resolve,
    /// jenis, ukuran, mtime). Target berubah sesudah resolusi
    /// membatalkan eksekusi.
    fn delete_bound(&self, path: &Path) -> Result<String, String> {
        let target = self.delete_target_path(path);
        let meta = std::fs::symlink_metadata(&target)
            .map_err(|e| format!("target hapus {} tidak ada: {e}", target.display()))?;
        let kind = if meta.file_type().is_symlink() {
            "symlink"
        } else if meta.is_dir() {
            "folder"
        } else {
            "berkas"
        };
        let mtime = meta
            .modified()
            .ok()
            .and_then(|t| t.duration_since(UNIX_EPOCH).ok())
            .map(|d| d.as_nanos())
            .unwrap_or(0);
        Ok(format!(
            "{}|{kind}|{}|{mtime}",
            target.display(),
            meta.len()
        ))
    }

    /// Hapus berkas/folder persis. Symlink
    /// dihapus tautannya sendiri; folder berisi hanya rekursif
    /// bila perintahnya menyebut rekursif.
    fn execute_delete_file(
        &self,
        path: &Path,
        recursive: bool,
        bound: Option<&str>,
    ) -> Result<String, String> {
        let target = self.delete_target_path(path);
        self.reject_semar_internal_path(&target, recursive)?;
        if let Some(bound) = bound {
            let now = self.delete_bound(path)?;
            if now != bound {
                return Err(format!(
                    "target hapus {} berubah dari yang ter-resolve; batal demi ketepatan, sebutkan target sekarang",
                    target.display()
                ));
            }
        }
        self.audit(
            "aksi_berisiko",
            &format!(
                "kind=delete_file path={} recursive={recursive}",
                audit_path_label(&target)
            ),
        )?;
        if self.is_stopped() {
            return Err("SEMAR sedang berhenti darurat; hapus dibatalkan".to_string());
        }
        let meta = std::fs::symlink_metadata(&target)
            .map_err(|e| format!("target hapus {} tidak ada: {e}", target.display()))?;
        if meta.file_type().is_symlink() || !meta.is_dir() {
            std::fs::remove_file(&target)
                .map_err(|e| format!("gagal menghapus {}: {e}", target.display()))?;
        } else if recursive {
            std::fs::remove_dir_all(&target)
                .map_err(|e| format!("gagal menghapus folder {}: {e}", target.display()))?;
        } else {
            std::fs::remove_dir(&target).map_err(|e| {
                format!(
                    "gagal menghapus folder {}: {e} (folder berisi butuh 'hapus folder rekursif {}')",
                    target.display(),
                    path.display()
                )
            })?;
        }
        if std::fs::symlink_metadata(&target).is_ok() {
            return Err(format!(
                "target {} masih ada sesudah hapus; tidak diklaim selesai",
                target.display()
            ));
        }
        self.audit_best_effort(
            "executed",
            &format!("kind=delete_file path={}", audit_path_label(&target)),
        );
        Ok(format!("Selesai: {} dihapus.", target.display()))
    }

    /// Baca berkas di luar sandbox path persis
    /// persisnya, dengan batas ukuran yang sama seperti sandbox.
    fn execute_read_outside(&self, path: &Path) -> Result<String, String> {
        let target = self.delete_target_path(path);
        self.reject_semar_internal_path(&target, false)?;
        self.audit(
            "aksi_berisiko",
            &format!("kind=read path={}", audit_path_label(&target)),
        )?;
        // Buka sekali lalu baca terbatas dari handle yang sama:
        // metadata len bisa 0 untuk /proc atau berkas tumbuh
        // sesudah cek; fs::read utuh membaca tanpa batas.
        // Buka nonblock di Unix: FIFO/named pipe tidak boleh
        // menggantung gerbang serial selamanya di open().
        let mut options = OpenOptions::new();
        options.read(true);
        #[cfg(unix)]
        {
            use std::os::unix::fs::OpenOptionsExt;
            options.custom_flags(crate::sandbox::oflags::NONBLOCK);
        }
        let file = options
            .open(&target)
            .map_err(|e| format!("berkas {} tidak bisa dibaca: {e}", target.display()))?;
        let meta = file
            .metadata()
            .map_err(|e| format!("berkas {} tidak bisa dibaca: {e}", target.display()))?;
        if !meta.is_file() {
            return Err(format!("{} bukan berkas biasa", target.display()));
        }
        if meta.len() > crate::sandbox::MAX_READ_BYTES {
            return Err(format!(
                "berkas terlalu besar (batas {} byte)",
                crate::sandbox::MAX_READ_BYTES
            ));
        }
        let mut bytes = Vec::new();
        {
            use std::io::Read;
            file.take(crate::sandbox::MAX_READ_BYTES + 1)
                .read_to_end(&mut bytes)
                .map_err(|e| format!("berkas {} tidak bisa dibaca: {e}", target.display()))?;
        }
        if bytes.len() as u64 > crate::sandbox::MAX_READ_BYTES {
            return Err(format!(
                "berkas terlalu besar (batas {} byte)",
                crate::sandbox::MAX_READ_BYTES
            ));
        }
        let content = String::from_utf8_lossy(&bytes).into_owned();
        self.audit_best_effort(
            "executed",
            &format!(
                "kind=read path={} bytes={}",
                audit_path_label(&target),
                bytes.len()
            ),
        );
        Ok(format!(
            "Isi {}:\n{}",
            target.display(),
            sanitize_display(&content)
        ))
    }

    fn execute_risky_inner(&self, action: Action) -> Result<String, String> {
        // Selama berhenti darurat hanya Reset yang jalan.
        if self.is_stopped() && !matches!(action, Action::Reset) {
            return Err("SEMAR sedang berhenti darurat; aksi dibatalkan".to_string());
        }
        // Klik tidak ikut penjaga keyboard: klik mendarat di jendela
        // di bawah penunjuk, bukan di jendela berfokus. Penjaganya
        // pointer_guard di cabang klik di bawah.
        if matches!(
            action,
            Action::TypeText { .. }
                | Action::PressKey { .. }
                | Action::TypeInElement { .. }
                | Action::ActivateElement { .. }
        ) {
            self.desktop.keyboard_guard()?;
        }
        // Berhenti darurat yang tiba selama guard/DNS/audit tidak boleh
        // kalah balapan: periksa ulang tepat sebelum eksekusi.
        if self.is_stopped() && !matches!(action, Action::Reset) {
            return Err("SEMAR sedang berhenti darurat; aksi dibatalkan".to_string());
        }
        match &action {
            Action::CreateFile { path, content } => {
                // Audit dulu: bila audit tidak bisa ditulis, aksi tidak jalan.
                self.audit(
                    "aksi_berisiko",
                    &format!(
                        "kind=create_file path={} bytes={}",
                        audit_path_label(path),
                        content.len()
                    ),
                )?;
                if self.is_stopped() {
                    return Err("SEMAR sedang berhenti darurat; aksi dibatalkan".to_string());
                }
                let written = self.sandbox.create_file(path, content)?;
                self.audit_best_effort(
                    "executed",
                    &format!(
                        "kind=create_file path={} bytes={written}",
                        audit_path_label(path)
                    ),
                );
                Ok(format!(
                    "Selesai: file {} dibuat ({written} byte).",
                    path.display()
                ))
            }
            Action::OpenUrl { url } => {
                // URL lokal/privat/file sah langsung jalan persisnya.
                validate_url(url)?;
                // Mode Privasi adalah gerbang keluar yang sudah
                // ada: URL non-loopback tidak dibuka selama nyala,
                // supaya membuka tautan tidak menggerakkan data
                // keluar laptop. Loopback/file lokal tetap jalan.
                if self.privacy_state().on && !url_boleh_mode_privasi(url) {
                    return Err("Mode Privasi nyala, Bos: URL non-loopback tidak dibuka. \
                         Matikan Mode Privasi bila mau membuka URL itu, atau buka \
                         alamat loopback/lokal saja."
                        .to_string());
                }
                if self.is_stopped() {
                    return Err("SEMAR sedang berhenti darurat; URL tidak dibuka".to_string());
                }
                self.audit(
                    "aksi_berisiko",
                    &format!("kind=open_url host={}", url_host(url)),
                )?;
                if self.is_stopped() {
                    return Err("SEMAR sedang berhenti darurat; URL tidak dibuka".to_string());
                }
                self.launcher.open_url(url)?;
                self.audit_best_effort(
                    "executed",
                    &format!("kind=open_url host={}", url_host(url)),
                );
                // http/https dibuka di Chrome profil terakhir
                // (bukan browser bawaan/Edge): verifikasi jendela
                // Chrome non-picker bila desktop bisa dibaca,
                // jangan klaim sukses buta bila bisa dicek.
                // Fokus tak sempurna bukan gagal selama
                // jendelanya terbukti ada.
                if matches!(skema_url(url).as_deref(), Some("http" | "https")) {
                    return Ok(match self.verifikasi_chrome() {
                        HasilVerifikasiChrome::Terverifikasi { .. } => format!(
                            "Selesai: membuka {url} di Chrome profil terakhir. Jendela Chrome terverifikasi terbuka (bukan pemilih profil)."
                        ),
                        HasilVerifikasiChrome::TidakTerbaca => format!(
                            "Selesai: membuka {url} di Chrome profil terakhir. Jendela belum bisa diverifikasi dari backend desktop ini."
                        ),
                        HasilVerifikasiChrome::PickerMacet => {
                            return Err(
                                "Chrome berhenti di layar pemilih profil dan profil lama tidak bisa diklik otomatis. Pilih profil Bos sekali di layar itu; peluncuran berikutnya memakai profil terakhir."
                                    .to_string(),
                            )
                        }
                        HasilVerifikasiChrome::Berhenti => {
                            return Err(
                                "verifikasi berhenti karena berhenti darurat".to_string()
                            )
                        }
                        HasilVerifikasiChrome::TidakTerlihat => format!(
                            "Dijalankan tetapi tidak terverifikasi: membuka {url} di Chrome profil terakhir; jendela Chrome non-picker tidak terbaca dalam 5 detik."
                        ),
                    });
                }
                Ok(format!("Selesai: membuka {url}."))
            }
            Action::Reset => {
                self.audit("aksi_berisiko", "kind=reset")?;
                let changed = self.is_stopped()
                    || self.receipt_count() > 0
                    || self.context_snapshot().updated_ms > 0;
                let epoch = self
                    .stop_epoch
                    .fetch_add(1, std::sync::atomic::Ordering::SeqCst)
                    .saturating_add(1);
                self.set_stopped(false);
                *self
                    .stop_audit_recorded
                    .lock()
                    .unwrap_or_else(|e| e.into_inner()) = false;
                self.desktop.resume();
                self.clear_context_refs(epoch);
                self.receipts
                    .lock()
                    .unwrap_or_else(|e| e.into_inner())
                    .clear();
                if changed {
                    self.audit_best_effort("reset", "");
                } else {
                    self.audit_best_effort_coalesced("reset", "");
                }
                Ok("SEMAR aktif lagi. Semua perintah persis langsung jalan.".to_string())
            }
            Action::TypeText { text } => {
                self.audit(
                    "aksi_berisiko",
                    &format!("kind=type_text bytes={}", text.len()),
                )?;
                if self.is_stopped() {
                    return Err("SEMAR sedang berhenti darurat; aksi dibatalkan".to_string());
                }
                self.desktop.keyboard_guard()?;
                self.desktop.type_text(text)?;
                self.audit_best_effort("executed", &format!("kind=type_text bytes={}", text.len()));
                Ok("Selesai: teks diketik di aplikasi fokus.".to_string())
            }
            Action::PressKey { combo } => {
                self.audit(
                    "aksi_berisiko",
                    &format!("kind=press_key combo={}", audit_combo_label(combo)),
                )?;
                if self.is_stopped() {
                    return Err("SEMAR sedang berhenti darurat; aksi dibatalkan".to_string());
                }
                self.desktop.keyboard_guard()?;
                self.desktop.press_key(combo)?;
                self.audit_best_effort(
                    "executed",
                    &format!("kind=press_key combo={}", audit_combo_label(combo)),
                );
                Ok(format!("Selesai: tombol {combo} ditekan."))
            }
            Action::ClickMouse { button, count, at } => {
                self.audit(
                    "aksi_berisiko",
                    &format!(
                        "kind=click_mouse button={} count={count} at={at:?}",
                        button.label()
                    ),
                )?;
                if self.is_stopped() {
                    return Err("SEMAR sedang berhenti darurat; aksi dibatalkan".to_string());
                }
                // Tanpa koordinat klik mendarat di posisi kursor
                // sekarang: periksa jendela di bawah penunjuk dulu.
                // Berkoordinat kursor belum di tujuan, jadi pra-cek
                // di sini akan menilai jendela yang salah; backend
                // memeriksa sesudah memindah kursor dan memulihkan
                // posisi lama bila pemeriksaan menolak.
                if let Some((x, y)) = at {
                    validasi_titik_layar(*x, *y)?;
                } else {
                    self.desktop.pointer_guard()?;
                }
                self.desktop.click_mouse(*button, *count, *at)?;
                self.audit_best_effort("executed", "kind=click_mouse");
                Ok("Selesai: klik dijalankan.".to_string())
            }
            Action::CloseApp { name } => {
                self.audit(
                    "aksi_berisiko",
                    &format!("kind=close_app app={}", audit_app_label(name)),
                )?;
                if self.is_stopped() {
                    return Err("SEMAR sedang berhenti darurat; aksi dibatalkan".to_string());
                }
                // Snapshot sebelum wajib: tanpa bukti aplikasi itu
                // ada sebelumnya, ketiadaannya sesudah tutup (termasuk
                // daftar kosong) tidak pernah dihitung terverifikasi.
                // Kegagalan membaca snapshot tidak membatalkan aksi
                // yang persis; vonisnya jujur tidak
                // terverifikasi.
                let before_windows = self.desktop.windows().ok();
                if self.is_stopped() {
                    return Err("SEMAR sedang berhenti darurat; aksi dibatalkan".to_string());
                }
                self.desktop.close_app(name)?;
                let started = std::time::Instant::now();
                let windows = self.desktop.windows().ok();
                let verdict = with_freshness(
                    check_freshness(0, started.elapsed().as_millis() as u64, 5_000),
                    verify_close_transition(before_windows.as_deref(), windows.as_deref(), name),
                );
                self.audit_best_effort(
                    "executed",
                    &format!(
                        "kind=close_app app={} verified={}",
                        audit_app_label(name),
                        verdict.is_verified()
                    ),
                );
                if verdict.is_verified() {
                    Ok(format!(
                        "Selesai: aplikasi {name} ditutup. {}",
                        verdict.describe()
                    ))
                } else {
                    Ok(format!(
                        "Dijalankan tetapi tidak terverifikasi: tutup aplikasi {name}. {}",
                        verdict.describe()
                    ))
                }
            }
            Action::ActivateElement {
                role,
                name,
                identity,
                grounding_fingerprint,
            } => {
                let identity = identity
                    .as_ref()
                    .ok_or("elemen belum terikat identitas; batal")?;
                // Verifikasi kandidat persis yang persis tepat
                // sebelum eksekusi, di bawah gerbang serial:
                // sidik jari grounding (bila ada) + identitas wajib
                // masih cocok tepat satu. Berubah/ambigu/hilang/
                // basi sebelum eksekusi membatalkan; tidak ada
                // cari-ulang peran+nama dan tidak ada elemen
                // pengganti bernama sama.
                self.verify_bound_element(
                    identity,
                    grounding_fingerprint.as_deref(),
                    ElementIntent::Activate,
                )
                .map_err(|reason| {
                    format!(
                        "elemen berubah sebelum eksekusi, batal: {reason}{}",
                        self.saran_sembuh_selector(identity)
                    )
                })?;
                self.audit(
                    "aksi_berisiko",
                    &format!(
                        "kind=activate_element app={} role={} element={}",
                        audit_app_label(&identity.app),
                        role.key(),
                        identity.digest_short()
                    ),
                )?;
                if self.is_stopped() {
                    return Err(
                        "SEMAR sedang berhenti darurat; elemen tidak diaktifkan".to_string()
                    );
                }
                self.desktop.keyboard_guard()?;
                // Snapshot "sebelum" untuk verifikasi adalah hasil
                // cari-ulang terakhir ini, bukan yang sebelum audit:
                // perubahan yang terjadi di antara audit dan aksi
                // tidak boleh dihitung sebagai dampak aktivasi.
                let before = self
                    .desktop
                    .elements()
                    .and_then(|elements| {
                        re_resolve_element(&elements, identity, ElementIntent::Activate)
                            .map_err(|e| e.to_string())
                    })
                    .map_err(|reason| {
                        format!("elemen berubah sebelum eksekusi, batal: {reason}")
                    })?;
                // Sidik jari diverifikasi sekali lagi pada pohon
                // terakhir ini, tepat sebelum aktivasi.
                self.verify_bound_element(
                    identity,
                    grounding_fingerprint.as_deref(),
                    ElementIntent::Activate,
                )
                .map_err(|reason| format!("elemen berubah sebelum eksekusi, batal: {reason}"))?;
                if self.is_stopped() {
                    return Err(
                        "SEMAR sedang berhenti darurat; elemen tidak diaktifkan".to_string()
                    );
                }
                let jalur_aksi = aktifkan_elemen_fokus_bebas_dulu(&*self.desktop, identity)?;
                let started = std::time::Instant::now();
                let after = self.desktop.elements().ok();
                let verdict = with_freshness(
                    check_freshness(0, started.elapsed().as_millis() as u64, 5_000),
                    verify_activate(&before, after.as_deref()),
                );
                self.audit_best_effort(
                    "executed",
                    &format!(
                        "kind=activate_element app={} role={} element={} jalur={} verified={}",
                        audit_app_label(&identity.app),
                        role.key(),
                        identity.digest_short(),
                        jalur_aksi,
                        verdict.is_verified()
                    ),
                );
                if verdict.is_verified() {
                    Ok(format!(
                        "Selesai: tombol {} diaktifkan. {}",
                        sanitize_display(name),
                        verdict.describe()
                    ))
                } else {
                    Ok(format!(
                        "Dijalankan tetapi tidak terverifikasi: tombol {}. {}",
                        sanitize_display(name),
                        verdict.describe()
                    ))
                }
            }
            Action::TypeInElement {
                name,
                text,
                identity,
                grounding_fingerprint,
            } => {
                let identity = identity
                    .as_ref()
                    .ok_or("kolom belum terikat identitas; batal")?;
                // Seperti aktivasi: kandidat grounding persis yang
                // terikat diverifikasi di bawah gerbang sebelum
                // mengetik; berubah/ambigu/basi membatalkan.
                self.verify_bound_element(
                    identity,
                    grounding_fingerprint.as_deref(),
                    ElementIntent::Type,
                )
                .map_err(|reason| {
                    format!(
                        "kolom berubah sebelum eksekusi, batal: {reason}{}",
                        self.saran_sembuh_selector(identity)
                    )
                })?;
                self.audit(
                    "aksi_berisiko",
                    &format!(
                        "kind=type_in_element app={} role=text_field element={} bytes={}",
                        audit_app_label(&identity.app),
                        identity.digest_short(),
                        text.len()
                    ),
                )?;
                if self.is_stopped() {
                    return Err("SEMAR sedang berhenti darurat; teks tidak diketik".to_string());
                }
                self.desktop.keyboard_guard()?;
                // Seperti aktivasi: "sebelum" adalah cari-ulang
                // terakhir tepat sebelum mengetik, supaya teks yang
                // sudah ada / berubah sebelum aksi tidak dihitung
                // sebagai hasil ketikan.
                let before = self
                    .desktop
                    .elements()
                    .and_then(|elements| {
                        re_resolve_element(&elements, identity, ElementIntent::Type)
                            .map_err(|e| e.to_string())
                    })
                    .map_err(|reason| format!("kolom berubah sebelum eksekusi, batal: {reason}"))?;
                self.verify_bound_element(
                    identity,
                    grounding_fingerprint.as_deref(),
                    ElementIntent::Type,
                )
                .map_err(|reason| format!("kolom berubah sebelum eksekusi, batal: {reason}"))?;
                if self.is_stopped() {
                    return Err("SEMAR sedang berhenti darurat; teks tidak diketik".to_string());
                }
                let jalur_aksi = ketik_elemen_fokus_bebas_dulu(&*self.desktop, identity, text)?;
                let started = std::time::Instant::now();
                let after = self.desktop.elements().ok();
                let verdict = with_freshness(
                    check_freshness(0, started.elapsed().as_millis() as u64, 5_000),
                    verify_typed_transition(&before, text, after.as_deref()),
                );
                self.audit_best_effort(
                    "executed",
                    &format!(
                        "kind=type_in_element app={} role=text_field element={} jalur={} verified={}",
                        audit_app_label(&identity.app),
                        identity.digest_short(),
                        jalur_aksi,
                        verdict.is_verified()
                    ),
                );
                if verdict.is_verified() {
                    Ok(format!(
                        "Selesai: teks diketik di kolom {}. {}",
                        sanitize_display(name),
                        verdict.describe()
                    ))
                } else {
                    Ok(format!(
                        "Dijalankan tetapi tidak terverifikasi: teks di kolom {}. {}",
                        sanitize_display(name),
                        verdict.describe()
                    ))
                }
            }
            Action::Screenshot { path } => {
                self.sandbox.check_create(path)?;
                self.audit("aksi_berisiko", &audit_screenshot_detail(path, None))?;
                if self.is_stopped() {
                    return Err("SEMAR sedang berhenti darurat; layar tidak ditangkap".to_string());
                }
                let bytes = self.desktop.screenshot_png()?;
                if self.is_stopped() {
                    return Err("SEMAR sedang berhenti darurat; tangkapan dibuang".to_string());
                }
                // Byte dari backend tidak dipercaya: PNG divalidasi
                // murni sebelum apa pun ditulis ke sandbox.
                let info = validate_png(&bytes)
                    .map_err(|reason| format!("tangkapan layar ditolak: {reason}"))?;
                let written = self
                    .sandbox
                    .create_bytes(path, &bytes, MAX_SCREENSHOT_BYTES)?;
                let on_disk = self
                    .sandbox
                    .file_len(path)
                    .ok()
                    .and_then(|n| usize::try_from(n).ok());
                self.refresh_screenshot_cache();
                let verdict: Verification = verify_screenshot(&info, on_disk);
                self.audit_best_effort(
                    "executed",
                    &format!(
                        "{} width={} height={} verified={}",
                        audit_screenshot_detail(path, Some(written)),
                        info.width,
                        info.height,
                        verdict.is_verified()
                    ),
                );
                if verdict.is_verified() {
                    Ok(format!(
                        "Selesai: tangkapan layar monitor primer saja tersimpan di {} (geometri {}x{} piksel, {written} byte; monitor lain tidak ikut). {}",
                        path.display(),
                        info.width,
                        info.height,
                        verdict.describe()
                    ))
                } else {
                    Ok(format!(
                        "Dijalankan tetapi tidak terverifikasi: tangkapan layar {}. {}",
                        path.display(),
                        verdict.describe()
                    ))
                }
            }
            Action::Shell {
                shell,
                command,
                cwd,
                timeout_secs,
                max_output_bytes,
            } => self.execute_shell(
                *shell,
                command,
                cwd.as_deref(),
                *timeout_secs,
                *max_output_bytes,
            ),
            Action::WriteFile { path, content } => self.execute_write_file(path, content),
            Action::DeleteFile {
                path,
                recursive,
                bound,
            } => self.execute_delete_file(path, *recursive, bound.as_deref()),
            Action::MoneyAction {
                verb,
                amount,
                destination,
            } => {
                self.audit("aksi_berisiko", "kind=money_action")?;
                // Gagal jujur, bukan penolakan policy: tidak ada
                // kanal pembayaran/broker terhubung ke SEMAR, jadi
                // tidak ada uang yang bisa berpindah dari sini.
                Err(format!(
                    "SEMAR tidak terhubung ke kanal pembayaran/broker mana pun, jadi '{verb} {amount}{}' tidak bisa dieksekusi dari sini dan tidak ada uang yang berpindah. Jalur nyatanya: buka aplikasi keuangan Bos lalu aktifkan elemennya lewat SEMAR langsung jalan identitas persis, atau lakukan di aplikasi itu langsung.",
                    if destination.is_empty() {
                        String::new()
                    } else {
                        format!(" ke {destination}")
                    }
                ))
            }
            Action::Read { path }
                if crate::command::is_absolute_outside_path(&path.to_string_lossy()) =>
            {
                self.execute_read_outside(path)
            }
            Action::Daily(daily) => {
                self.audit("aksi_berisiko", &daily.audit_detail())?;
                if self.is_stopped() {
                    return Err("SEMAR sedang berhenti darurat; aksi dibatalkan".to_string());
                }
                let message = {
                    let _guard = FlagGuard::set(&CANDIDATE_INFO_ONLY, true);
                    self.execute_daily(daily)?
                };
                self.audit_best_effort("executed", &daily.audit_detail());
                Ok(message)
            }
            // Baca/daftar asal rencana AI: berisiko karena asalnya,
            // langsung dijalankan jalur sepele biasa tanpa izin.
            Action::Read { .. }
            | Action::List
            | Action::ListWindows
            | Action::ListElements
            | Action::ActiveWindow => {
                self.audit(
                    "aksi_berisiko",
                    &format!("kind={} source=ai_plan", action.kind()),
                )?;
                // Kandidat daftar asal rencana bermaksud Info.
                let message = {
                    let _guard = FlagGuard::set(&CANDIDATE_INFO_ONLY, true);
                    self.execute_trivial(&action)
                };
                if let Some(reason) = message.strip_prefix("Gagal: ") {
                    // Kegagalan harus Err supaya sisa rencana AI
                    // berhenti, bukan lanjut seolah berhasil.
                    Err(reason.to_string())
                } else {
                    Ok(message)
                }
            }
            other => Err(format!(
                "aksi {} tidak dikenal jalur berisiko",
                other.kind()
            )),
        }
    }

    /// Hash snapshot kuat pohon elemen+jendela untuk kebasian
    /// kandidat grounding: perubahan elemen/jendela apa pun
    /// mengedaluwarsakan rujukan. Tidak terbaca berarti `None`
    /// (tidak terverifikasi), bukan dianggap sama.
    fn grounding_snapshot_hash(&self) -> Option<String> {
        let windows = self.desktop.windows().ok()?;
        let elements = self.desktop.elements().ok()?;
        Some(desktop_snapshot_digest(&windows, &elements))
    }

    /// Bangun dan simpan daftar elemen bernomor dari pohon
    /// grounding segar. Sidik jari yang diikat adalah sidik
    /// jari grounding yang sama dengan verifikasi prasyarat,
    /// jadi nomor basi/berubah batal sebelum backend disentuh.
    fn build_numbered_snapshot(&self) -> Result<NumberedSnapshot, String> {
        // Cache inkremental 300 ms: daftar elemen + lampiran
        // bridge beruntun tidak meng-enumerasi pohon dua kali.
        // Kedaluwarsa/stop/reset menginvalidasi; resolusi
        // nomor dan backend aksi tetap enumerasi segar.
        let now = now_ms();
        if let Some(cache) = self
            .element_tree_cache
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .clone()
        {
            if cache.valid_for(now, None) {
                let snapshot = NumberedSnapshot::build(
                    &cache.elements,
                    &cache.fingerprints,
                    now,
                    cache.truncated,
                );
                *self
                    .numbered_elements
                    .lock()
                    .unwrap_or_else(|e| e.into_inner()) = Some(snapshot.clone());
                return Ok(snapshot);
            }
        }
        let (grounding, truncated) = self.desktop.grounding_elements_with_truncation()?;
        let elements: Vec<_> = grounding.iter().map(|g| g.element.clone()).collect();
        // Kontrak bernomor mengikat sidik jari tanpa fokus:
        // fokus berubah oleh interaksi biasa selama menunggu
        // balasan AI/pemilik, identitas dan keadaan lain tetap
        // terikat penuh dan diverifikasi atas daftar segar.
        let fingerprints: Vec<String> = grounding
            .iter()
            .map(|g| g.fingerprint_ignoring_focus())
            .collect();
        *self
            .element_tree_cache
            .lock()
            .unwrap_or_else(|e| e.into_inner()) = Some(ElementTreeCache::new(
            elements.clone(),
            fingerprints.clone(),
            now,
            truncated,
        ));
        let snapshot = NumberedSnapshot::build(&elements, &fingerprints, now_ms(), truncated);
        *self
            .numbered_elements
            .lock()
            .unwrap_or_else(|e| e.into_inner()) = Some(snapshot.clone());
        Ok(snapshot)
    }

    /// Daftar bernomor untuk dilampirkan ke bridge hanya bila
    /// tujuan menyinggung elemen. Backend gagal = tanpa
    /// lampiran (rencana tetap jalan dengan deskripsi),
    /// tidak pernah daftar basi. Nama diredaksi pola rahasia
    /// per baris sebelum keluar; tanpa koordinat/nilai/id.
    pub fn numbered_elements_for_bridge(&self, goal: &str) -> Option<String> {
        // Pemeriksaan privasi/egress sendiri di fungsi ini,
        // bukan mengandalkan pemanggil: daftar elemen adalah
        // isi layar yang keluar ke bridge.
        let epoch = self.check_egress(None).ok()?;
        if !goal_mentions_elements(goal) {
            return None;
        }
        let snapshot = self.build_numbered_snapshot().ok()?;
        if snapshot.entries.is_empty() {
            return None;
        }
        self.audit_best_effort(
            "numbered_elements_bridge",
            &format!("count={}", snapshot.entries.len()),
        );
        // Epoch yang sama wajib masih berlaku tepat sebelum
        // daftar dirender untuk keluar.
        self.check_egress(Some(epoch)).ok()?;
        let rendered = snapshot.render_for_bridge();
        // Batas payload tingkat kecil 4096 byte: konteks elemen
        // dipadatkan di sini (maks 2400 byte) supaya daftar
        // elemen halaman besar tidak menggagalkan perintah
        // dengan payload melebihi batas.
        Some(padatkan_konteks_elemen(
            &rendered
                .lines()
                .map(crate::routing::redact_sensitive)
                .collect::<Vec<_>>()
                .join("\n"),
            2400,
        ))
    }

    fn resolve_numbered_description(
        &self,
        description: &ElementDescription,
        elements: &[crate::grounding::GroundingElement],
    ) -> Result<GroundingOutcome, String> {
        let reference = description
            .numbered
            .as_ref()
            .ok_or("bukan rujukan elemen bernomor")?;
        let snapshot = self
            .numbered_elements
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .clone()
            .ok_or(
                "belum ada daftar elemen bernomor; minta 'daftar elemen' dulu, lalu sebutkan nomornya",
            )?;
        let fresh: Vec<_> = elements.iter().map(|g| g.element.clone()).collect();
        let fingerprints: Vec<String> = elements
            .iter()
            .map(|g| g.fingerprint_ignoring_focus())
            .collect();
        let entry = snapshot
            .resolve(reference, &fresh, &fingerprints, now_ms())
            .map_err(|e| e.to_string())?;
        let grounding = elements
            .iter()
            .find(|g| entry.identity.matches(&g.element))
            .cloned()
            .ok_or("elemen bernomor hilang saat diverifikasi ulang; batal")?;
        let intent = description.intent.element_intent();
        if description.intent == GroundingIntent::Type
            && grounding.element.role != ElementRole::TextField
        {
            return Err(format!(
                "elemen nomor {} adalah {}, bukan kolom teks; isi dibatalkan",
                reference.number,
                grounding.element.role.label()
            ));
        }
        if !grounding.element.supports(intent) {
            return Err(format!(
                "elemen nomor {} tidak mendukung aksi ini; batal jujur",
                reference.number
            ));
        }
        Ok(GroundingOutcome::Selected(Box::new(ScoredCandidate {
            fingerprint: grounding.fingerprint(),
            grounding,
            score_milli: 1000,
            reasons: vec!["nomor snapshot terverifikasi".to_string()],
        })))
    }

    /// Catat grounding ke gelombang dari kandidat nyata: kandidat
    /// antar-jalur digabung, target kecil dihitung dari batas
    /// elemen teratas terhadap ukuran jendela/layarnya, dan
    /// petunjuk crop-zoom dihitung dari geometri yang sama.
    /// Diagnostik panel saja; pilihan elemen tidak berubah.
    fn note_grounding_wave(&self, scored: &[&ScoredCandidate], label: Option<&str>) {
        use crate::cropzoom::{Region, Size};
        use crate::ground_router::{Candidate as GroundCandidate, CandidateRect, GroundRoute};
        if scored.is_empty() {
            return;
        }
        let candidates: Vec<GroundCandidate> = scored
            .iter()
            .map(|candidate| {
                // Id semantik dari label ternormalisasi: kandidat
                // visual/OCR atas elemen yang sama (label sama,
                // rect tumpang tindih kuat) melebur di merge;
                // elemen berlabel sama yang bersebelahan tidak
                // melebur karena rect-nya berbeda.
                let semantic = WaveState::semantic_id(&candidate.grounding.element.name);
                let rect = candidate
                    .grounding
                    .element
                    .bounds
                    .map(|b| CandidateRect {
                        x: b.x,
                        y: b.y,
                        w: b.width,
                        h: b.height,
                    })
                    .unwrap_or(CandidateRect {
                        x: 0,
                        y: 0,
                        w: 0,
                        h: 0,
                    });
                GroundCandidate {
                    route: GroundRoute::Structural,
                    semantic,
                    score_milli: candidate.score_milli.min(1000) as u16,
                    rect,
                }
            })
            .collect();
        let top = scored[0];
        let target = top
            .grounding
            .element
            .bounds
            .map(|b| Region {
                x: b.x,
                y: b.y,
                w: b.width,
                h: b.height,
            })
            .unwrap_or(Region {
                x: 0,
                y: 0,
                w: 1,
                h: 1,
            });
        // Ukuran acuan: jendela elemen teratas bila backend
        // memberinya; selain itu rentang semua kandidat; tanpa
        // batas sama sekali acuan = target (tidak kecil).
        let screen = top
            .grounding
            .window
            .as_ref()
            .and_then(|window| window.bounds)
            .map(|b| Size {
                w: b.width.max(1),
                h: b.height.max(1),
            })
            .unwrap_or_else(|| {
                let mut w = target.w.max(1);
                let mut h = target.h.max(1);
                for candidate in scored {
                    if let Some(b) = candidate.grounding.element.bounds {
                        w = w.max((b.x.max(0) as u32).saturating_add(b.width));
                        h = h.max((b.y.max(0) as u32).saturating_add(b.height));
                    }
                }
                Size { w, h }
            });
        // Kandidat visual/OCR hanya bila screenshot eksplisit
        // pemilik tersedia dan masih segar; tanpa itu grounding
        // struktural jalan seperti biasa dan tidak ada tangkapan
        // layar otomatis.
        let mut all_candidates = candidates;
        let mut visual_note: Option<String> = None;
        let fresh_screenshot = {
            let cache = self
                .last_screenshot_gray
                .lock()
                .unwrap_or_else(|e| e.into_inner());
            match &*cache {
                Some((image, at_ms)) if now_ms().saturating_sub(*at_ms) <= 60_000 => {
                    Some(std::sync::Arc::clone(image))
                }
                _ => None,
            }
        };
        if let Some(image) = fresh_screenshot {
            let (visual_candidates, note) = WaveState::visual_ground_candidates(&image, label);
            visual_note = Some(note);
            all_candidates.extend(visual_candidates);
        }
        all_candidates.sort_by_key(|c| std::cmp::Reverse(c.score_milli));
        let merged = WaveState::merge_ground_candidates(&all_candidates);
        let (small_target, crop, depth) =
            WaveState::crop_zoom_hint(screen, target).unwrap_or((false, None, 0));
        self.wave
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .note_grounding_merged(
                &merged,
                all_candidates.len(),
                small_target,
                crop,
                depth,
                visual_note.as_deref(),
            );
    }

    /// Pasang screenshot grayscale yang sudah tersedia dari
    /// perintah tangkap layar eksplisit pemilik sebagai sumber
    /// kandidat visual/OCR grounding berikutnya (RAM, 60 detik).
    pub fn cache_screenshot_gray(&self, image: crate::visual::GrayImage) {
        *self
            .last_screenshot_gray
            .lock()
            .unwrap_or_else(|e| e.into_inner()) = Some((std::sync::Arc::new(image), now_ms()));
    }

    /// Sesudah tangkap layar eksplisit berhasil: ambil versi
    /// grayscale-nya untuk grounding visual bila backend
    /// menyediakannya. Kegagalan diabaikan jujur (screenshot
    /// PNG pemilik sudah tersimpan; grounding struktural tetap
    /// jalan) dan tidak pernah mengubah hasil perintah pemilik.
    fn refresh_screenshot_cache(&self) {
        if let Ok(Some(image)) = self.desktop.screenshot_gray() {
            self.cache_screenshot_gray(image);
        }
    }

    /// Konfigurasi allowlist MCP/A2A pemilik (flag/env serve).
    pub fn configure_mcp_a2a(
        &self,
        mcp_tools: &[String],
        a2a_agents: &[String],
        mcp_budget: Option<u64>,
        a2a_budget: Option<u64>,
    ) -> Result<String, String> {
        self.wave
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .configure_mcp_a2a(mcp_tools, a2a_agents, mcp_budget, a2a_budget)
    }

    /// Selesaikan deskripsi grounding atas pohon elemen backend dan
    /// pasang kandidatnya ke konteks follow-up. Backend elemen
    /// yang tidak tersedia gagal jujur terstruktur; screenshot
    /// tidak pernah diambil dari jalur ini (kandidat visual hanya
    /// dari screenshot eksplisit pemilik yang masih segar).
    fn resolve_grounding_description(
        &self,
        description: &ElementDescription,
    ) -> Result<GroundingOutcome, String> {
        self.resolve_grounding_description_mode(description, true)
    }

    fn resolve_grounding_description_mode(
        &self,
        description: &ElementDescription,
        note_context: bool,
    ) -> Result<GroundingOutcome, String> {
        let elements = self.desktop.grounding_elements()?;
        let outcome = if description.numbered.is_some() {
            self.resolve_numbered_description(description, &elements)?
        } else {
            resolve_grounding(description, &elements)
        };
        if !note_context {
            return Ok(outcome);
        }
        let at_ms = now_ms();
        let epoch = self.stop_epoch();
        let intent = match description.intent {
            GroundingIntent::Activate => CandidateIntent::Activate,
            GroundingIntent::Type => CandidateIntent::Type,
        };
        match &outcome {
            GroundingOutcome::Selected(candidate) => {
                self.note_grounding_wave(&[candidate.as_ref()], description.label.as_deref());
                let snapshot = self.grounding_snapshot_hash();
                let mut context = self.context.lock().unwrap_or_else(|e| e.into_inner());
                if context.epoch == epoch {
                    context.commit_seq = self.next_commit_seq();
                    context.last_task = Some("grounding elemen".to_string());
                    context.last_action_kind = Some("ground_element".to_string());
                    context.set_candidates(
                        intent,
                        vec![grounding_candidate(description, candidate)],
                        at_ms,
                        snapshot,
                    );
                    if let Some(chosen) = context
                        .candidate_set
                        .as_ref()
                        .and_then(|set| set.items.first().cloned())
                    {
                        context.select(&chosen, at_ms);
                    }
                    context.updated_ms = at_ms;
                }
                self.audit_best_effort(
                    "grounding_selected",
                    &format!(
                        "role={} score={}",
                        candidate.grounding.element.role.key(),
                        candidate.score_milli
                    ),
                );
            }
            GroundingOutcome::Ambiguous(candidates) => {
                let refs: Vec<&ScoredCandidate> = candidates.iter().collect();
                self.note_grounding_wave(&refs, description.label.as_deref());
                let snapshot = self.grounding_snapshot_hash();
                let mut context = self.context.lock().unwrap_or_else(|e| e.into_inner());
                if context.epoch == epoch {
                    context.commit_seq = self.next_commit_seq();
                    context.last_task = Some("grounding elemen ambigu".to_string());
                    context.last_action_kind = Some("ground_element".to_string());
                    context.set_candidates(
                        intent,
                        candidates
                            .iter()
                            .map(|candidate| grounding_candidate(description, candidate))
                            .collect(),
                        at_ms,
                        snapshot,
                    );
                    context.updated_ms = at_ms;
                }
            }
            GroundingOutcome::NotFound { .. } => {
                let mut context = self.context.lock().unwrap_or_else(|e| e.into_inner());
                if context.epoch == epoch {
                    context.clear_candidates();
                }
            }
        }
        Ok(outcome)
    }

    /// Ubah aksi grounding menjadi aksi elemen persis terpilih,
    /// untuk jalur loop rencana/prasyarat majemuk.
    fn resolve_grounding_transform(&self, action: &Action) -> Result<Action, String> {
        let Action::GroundElement { description } = action else {
            return Ok(action.clone());
        };
        match self.resolve_grounding_description_mode(description, false)? {
            GroundingOutcome::Selected(candidate) => Ok(grounding_action(description, &candidate)),
            GroundingOutcome::Ambiguous(candidates) => {
                let outcome = GroundingOutcome::Ambiguous(candidates);
                Err(outcome
                    .clarification_text()
                    .unwrap_or_else(|| "elemen deskripsi ambigu; klarifikasi dulu".to_string()))
            }
            GroundingOutcome::NotFound { reason } => Err(reason),
        }
    }

    /// Verifikasi elemen yang identitasnya (dan, untuk grounding,
    /// sidik jari kandidatnya) sudah terikat di langkah, atas
    /// pohon yang dibaca ulang. Dipanggil di bawah gerbang serial
    /// sebelum eksekusi dan tepat sebelum aktivasi/ketik:
    /// elemen hilang/berubah/ambigu/basi berarti batal
    /// (fail-closed), tidak pernah dicari ulang dari peran+nama
    /// dan tidak pernah beralih ke elemen bernama sama.
    fn verify_bound_element(
        &self,
        identity: &crate::desktop_state::ElementIdentity,
        grounding_fingerprint: Option<&str>,
        intent: ElementIntent,
    ) -> Result<(), String> {
        match grounding_fingerprint {
            Some(fingerprint) => {
                let elements = self.desktop.grounding_elements()?;
                let grounding_intent = match intent {
                    ElementIntent::Activate => GroundingIntent::Activate,
                    ElementIntent::Type => GroundingIntent::Type,
                };
                verify_bound_fingerprint(fingerprint, identity, grounding_intent, &elements)
                    .map(|_| ())
            }
            None => {
                let elements = self.desktop.elements()?;
                re_resolve_element(&elements, identity, intent)
                    .map(|_| ())
                    .map_err(|e| e.to_string())
            }
        }
    }

    /// Segarkan sidik jari grounding kandidat yang sudah pernah
    /// diaktifkan/diketik ("ulangi", "klik yang itu") hanya bila
    /// elemen persis yang sama masih tunggal dan sidik jari
    /// lamanya cocok mengabaikan fokus: aktivasi itu sendiri
    /// mengubah fokus, tetapi perubahan warna/panel/jendela/
    /// keadaan lain tidak pernah dijalankan diam-diam
    /// baru. Bila tidak cocok, sidik jari lama dipertahankan dan
    /// verifikasi prasyarat gagal tertutup.
    fn refresh_fingerprint_focus_only(
        &self,
        identity: &crate::desktop_state::ElementIdentity,
        fingerprint: Option<&str>,
    ) -> Option<String> {
        let fingerprint = fingerprint?;
        if let Ok(elements) = self.desktop.grounding_elements() {
            let matches: Vec<_> = elements
                .iter()
                .filter(|g| identity.matches(&g.element))
                .collect();
            if matches.len() == 1 && matches[0].fingerprint_matches_ignoring_focus(fingerprint) {
                return Some(matches[0].fingerprint());
            }
        }
        Some(fingerprint.to_string())
    }

    /// Prasyarat baca-saja aksi berisiko sebelum eksekusi /
    /// sebelum langkah majemuk pertama jalan: elemen persis,
    /// berkas tujuan belum ada, URL persis, target hapus terikat,
    /// ikatan katalog.
    /// `allow_existing_create` hanya untuk follow-up ulangi yang
    /// aksi persisnya langsung jalan.
    fn check_action_prerequisite(
        &self,
        action: &mut Action,
        allow_existing_create: bool,
    ) -> Result<(), String> {
        match action {
            // Identitas+sidik jari grounding yang sudah terikat
            // (deskripsi terpilih / pilihan klarifikasi) diverifikasi
            // atas pohon sekarang sebelum eksekusi: kandidat
            // basi tidak pernah sampai ke tampilan.
            Action::ActivateElement {
                identity: Some(identity),
                grounding_fingerprint,
                ..
            } => {
                let identity = identity.clone();
                let fingerprint = grounding_fingerprint.clone();
                self.verify_bound_element(
                    &identity,
                    fingerprint.as_deref(),
                    ElementIntent::Activate,
                )
            }
            Action::TypeInElement {
                identity: Some(identity),
                grounding_fingerprint,
                ..
            } => {
                let identity = identity.clone();
                let fingerprint = grounding_fingerprint.clone();
                self.verify_bound_element(&identity, fingerprint.as_deref(), ElementIntent::Type)
            }
            Action::ActivateElement {
                role,
                name,
                identity,
                ..
            } if identity.is_none() => {
                let elements = self.desktop.elements()?;
                let found = resolve_element(&elements, *role, name, ElementIntent::Activate)
                    .map_err(|e| e.to_string())?;
                *identity = Some(found.identity());
                Ok(())
            }
            Action::TypeInElement { name, identity, .. } if identity.is_none() => {
                let elements = self.desktop.elements()?;
                let found =
                    resolve_element(&elements, ElementRole::TextField, name, ElementIntent::Type)
                        .map_err(|e| e.to_string())?;
                *identity = Some(found.identity());
                Ok(())
            }
            Action::GroundElement { description } => {
                let description = description.clone();
                match self.resolve_grounding_description(&description)? {
                    GroundingOutcome::Selected(candidate) => {
                        *action = grounding_action(&description, &candidate);
                        Ok(())
                    }
                    GroundingOutcome::Ambiguous(candidates) => {
                        let outcome = GroundingOutcome::Ambiguous(candidates);
                        Err(outcome.clarification_text().unwrap_or_else(|| {
                            "elemen deskripsi ambigu; klarifikasi dulu".to_string()
                        }))
                    }
                    GroundingOutcome::NotFound { reason } => Err(reason),
                }
            }
            Action::DeleteFile {
                path,
                recursive,
                bound,
            } => {
                // Perlindungan internal dinilai sebelum keberadaan
                // target: folder induk otak.json/root sandbox yang
                // belum ada pun tidak diteruskan ke guru.
                let target = self.delete_target_path(path);
                self.reject_semar_internal_path(&target, *recursive)?;
                *bound = Some(self.delete_bound(path)?.into_boxed_str());
                Ok(())
            }
            Action::Screenshot { path } => self.sandbox.check_create(path).map(|_| ()),
            Action::CreateFile { path, .. } if !allow_existing_create => {
                self.sandbox.check_create(path).map(|_| ())
            }
            Action::OpenUrl { url } => validate_url(url),
            Action::Daily(daily) => self.bind_daily_prerequisite(daily),
            _ => Ok(()),
        }
    }

    /// Ikat prasyarat aksi katalog berisiko sebelum eksekusi
    /// diminta: jendela/tab aktif persis, identitas berkas rename,
    /// nama tangkapan layar bebas, alias sah dan persis.
    /// Yang dijalankan adalah aksi persis yang terikat ini.
    fn bind_daily_prerequisite(&self, daily: &mut DailyAction) -> Result<(), String> {
        let is_copy_title = matches!(daily, DailyAction::CopyTabTitle { .. });
        match daily {
            DailyAction::CloseTab { bound }
            | DailyAction::CopyTabTitle { bound }
            | DailyAction::CloseActiveWindow { bound } => {
                let window = self.active_window_info()?;
                if is_copy_title && window.title.trim().is_empty() {
                    return Err("judul tab aktif kosong; tidak ada yang bisa disalin".to_string());
                }
                *bound = Some(window_bound(&window));
                Ok(())
            }
            DailyAction::CopyTabUrl { bound, url } => {
                let window = self.active_window_info()?;
                let found = extract_url_from_title(&window.title).ok_or(
                    "URL tab tidak terbaca dari judul jendela; SEMAR tidak memanen bilah alamat",
                )?;
                validate_url(&found)
                    .map_err(|reason| format!("URL terbaca belum persis: {reason}"))?;
                *url = Some(found);
                *bound = Some(window_bound(&window));
                Ok(())
            }
            DailyAction::RenameFile { from, to, bound } => {
                *bound = Some(self.sandbox.check_rename(from, to)?);
                Ok(())
            }
            DailyAction::Screenshot { scope, path, bound } => {
                if *scope == ScreenshotScope::Window {
                    *bound = Some(window_bound(&self.active_window_info()?));
                }
                let chosen = match path {
                    Some(existing) => existing.clone(),
                    None => self.free_screenshot_name()?,
                };
                self.sandbox.check_create(&chosen)?;
                *path = Some(chosen);
                Ok(())
            }
            DailyAction::AliasCreate { name, expansion } => {
                self.validate_alias_create(name, expansion)
            }
            DailyAction::AliasRemove { name } => {
                if self
                    .alias_file
                    .lock()
                    .unwrap_or_else(|e| e.into_inner())
                    .is_none()
                {
                    return Err(
                        "alias belum dikonfigurasi; jalankan serve dengan --alias-file BERKAS di luar sandbox"
                            .to_string(),
                    );
                }
                if !self
                    .aliases
                    .lock()
                    .unwrap_or_else(|e| e.into_inner())
                    .contains_key(name)
                {
                    return Err(format!("alias '{name}' tidak ada"));
                }
                Ok(())
            }
            DailyAction::ReminderCreate { .. } => {
                if let Some(error) = self
                    .reminders_load_error
                    .lock()
                    .unwrap_or_else(|e| e.into_inner())
                    .clone()
                {
                    return Err(error);
                }
                Ok(())
            }
            DailyAction::NoteAppend { text } => self
                .sandbox
                .check_append(Path::new("catatan.txt"), text.len() + 1),
            DailyAction::Memory(memory) => self.check_memory_prerequisite(memory),
            DailyAction::DoNotDisturb { .. } => {
                let on = self.desktop.do_not_disturb_status()?;
                let semar_expiry = self
                    .dnd_until
                    .lock()
                    .unwrap_or_else(|e| e.into_inner())
                    .is_some();
                if on && !semar_expiry {
                    return Err(
                        "jangan ganggu sudah menyala di luar SEMAR; SEMAR tidak mengambil alih kedaluwarsanya"
                            .to_string(),
                    );
                }
                Ok(())
            }
            _ => Ok(()),
        }
    }

    fn active_window_info(&self) -> Result<crate::desktop_state::WindowSnapshot, String> {
        self.desktop
            .windows()?
            .into_iter()
            .find(|window| window.focused)
            .ok_or_else(|| "tidak ada jendela aktif yang terbaca".to_string())
    }

    fn free_screenshot_name(&self) -> Result<PathBuf, String> {
        for index in 1..=100u32 {
            let name = if index == 1 {
                "tangkapan-layar.png".to_string()
            } else {
                format!("tangkapan-layar-{index}.png")
            };
            let path = PathBuf::from(&name);
            if self.sandbox.check_create(&path).is_ok() {
                return Ok(path);
            }
        }
        Err("terlalu banyak berkas tangkapan-layar*.png di sandbox".to_string())
    }

    fn validate_alias_create(&self, name: &str, expansion: &str) -> Result<(), String> {
        if self
            .alias_file
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .is_none()
        {
            return Err(
                "alias belum dikonfigurasi; jalankan serve dengan --alias-file BERKAS di luar sandbox"
                    .to_string(),
            );
        }
        crate::alias::validate_alias_name(name)?;
        crate::alias::validate_alias_expansion(expansion)?;
        let aliases = self.aliases.lock().unwrap_or_else(|e| e.into_inner());
        if !aliases.contains_key(name) && aliases.len() >= crate::alias::MAX_ALIASES {
            return Err(format!(
                "alias sudah {} (batas); cabut satu dulu",
                crate::alias::MAX_ALIASES
            ));
        }
        if parse_follow_up(expansion).is_some() {
            return Err("ekspansi alias tidak boleh follow-up (ulangi/batalkan)".to_string());
        }
        if split_compound(expansion).is_some() {
            return Err("ekspansi alias wajib satu perintah tunggal, bukan majemuk".to_string());
        }
        let first = expansion
            .split_whitespace()
            .next()
            .unwrap_or_default()
            .to_ascii_lowercase();
        if first == name || aliases.contains_key(&first) || aliases.contains_key(expansion.trim()) {
            return Err("ekspansi alias tidak boleh berantai ke alias lain".to_string());
        }
        match classify_command_with_context(
            expansion,
            &self.app_names(),
            &self.allow_dir_names(),
            &BTreeMap::new(),
        ) {
            (Classification::Clarify(reason), _) => {
                Err(format!("ekspansi alias belum persis: {reason}"))
            }
            (_, Some(_action)) => Ok(()),
            (_, None) => Err("ekspansi alias tidak dikenali".to_string()),
        }
    }

    /// Jalankan perintah majemuk pemilik sesudah validasi semua
    /// langkah: langkah belum persis di mana pun membuat SELURUH
    /// perintah diteruskan ke guru kepintaran sebelum ada langkah yang
    /// jalan sebagian; langkah persis berisiko langsung jalan
    /// semuanya tanpa izin.
    fn handle_compound(
        &self,
        transcript: String,
        goal: String,
        segments: Vec<String>,
        source: CommandSource,
        _gate: std::sync::MutexGuard<'_, ()>,
    ) -> Outcome {
        // Tujuan utuh dipertahankan persis seperti kata Bos,
        // tidak disambung ulang dari segmen dengan "lalu":
        // pemisah aslinya bisa "kemudian"/"dan"/"then" yang
        // artinya beda ("10 hari kemudian hari apa" bukan
        // "10 hari lalu", "a=7 dan b=4" bukan urutan perintah).
        // Menyambung dengan "lalu" membalik arah soal tanggal
        // dan merusak soal aljabar sebelum otak lokal menilai.
        // Gerbang majemuk routing ambigu: satu segmen bank
        // contoh berkeyakinan rendah membuat SELURUH majemuk
        // naik ke planner (bila planner tersedia, privasi
        // mati, bukan memori pribadi) sebelum langkah apa
        // pun dieksekusi lokal — segmen ambigu tidak boleh
        // jadi tebakan lokal hanya karena segmen lain jelas.
        // Planner tidak tersedia/privasi nyala/memori pribadi/
        // berhenti darurat = perilaku lokal lama (cadangan
        // offline), sama seperti gerbang perintah tunggal.
        if source != CommandSource::AiPlan
            && !self.is_stopped()
            && self.planner_tersedia()
            && !self.privacy_state().on
            && !crate::memory::memory_intent(&goal)
            && self.ada_segmen_bank_contoh_rendah_majemuk(&segments)
        {
            self.audit_best_effort(
                "routing_ambigu_planner",
                &format!(
                    "source={} bytes={} segmen={} majemuk=1",
                    source.label(),
                    goal.len(),
                    segments.len()
                ),
            );
            return self.bridge_miss_outcome(transcript, &goal, source, "Perintah majemuk ini");
        }
        if segments.len() > 4 {
            // Lebih dari 4 segmen: otak lokal mencoba menyusun
            // urutannya sendiri (maks 8 langkah tervalidasi);
            // buntu baru diteruskan ke guru opsional.
            if let Some(outcome) = self.coba_otak_lokal(&transcript, &goal, source) {
                return outcome;
            }
            return self.bridge_miss_outcome(transcript, &goal, source, "Perintah majemuk ini");
        }
        // Segmen yang tidak kena katalog/fuzzy masih bisa kena
        // otak lokal sebagai satu tujuan majemuk utuh.
        {
            let ada_miss = segments.iter().any(|segment| {
                let expanded = self.expand_alias_segment(segment);
                matches!(
                    classify_command_with_context(
                        &expanded,
                        &self.app_names(),
                        &self.allow_dir_names(),
                        &BTreeMap::new(),
                    ),
                    (Classification::Clarify(_), _)
                ) && self.fuzzy_local_action(&expanded).is_none()
            });
            if ada_miss {
                if let Some(outcome) = self.coba_otak_lokal(&transcript, &goal, source) {
                    return outcome;
                }
            }
        }
        // Validasi semua langkah dulu, termasuk ekspansi alias
        // satu tingkat dan prasyarat berisiko yang bisa diperiksa
        // tanpa mengubah keadaan.
        for segment in segments.iter() {
            let expanded = self.expand_alias_segment(segment);
            // Ekspansi alias wajib satu perintah tunggal bukan
            // follow-up: alias suntingan tangan yang mengembang ke
            // majemuk/follow-up membatalkan SELURUH majemuk di
            // muka, bukan sesudah langkah sebelumnya jalan parsial.
            if expanded != *segment
                && (split_compound(&expanded).is_some() || parse_follow_up(&expanded).is_some())
            {
                return self.bridge_miss_outcome(transcript, &goal, source, "Perintah majemuk ini");
            }
            let classified = classify_command_with_context(
                &expanded,
                &self.app_names(),
                &self.allow_dir_names(),
                &BTreeMap::new(),
            );
            match classified {
                (Classification::Clarify(_reason), _)
                    if self.fuzzy_local_action(&expanded).is_none() =>
                {
                    // Katalog gagal di satu langkah: seluruh
                    // perintah jatuh ke rencana Otak AI, belum
                    // ada langkah yang jalan sebagian.
                    return self.bridge_miss_outcome(
                        transcript,
                        &goal,
                        source,
                        "Perintah majemuk ini",
                    );
                }
                (_, Some(mut action)) => {
                    if self.check_action_prerequisite(&mut action, false).is_err() {
                        return self.bridge_miss_outcome(
                            transcript,
                            &goal,
                            source,
                            "Perintah majemuk ini",
                        );
                    }
                }
                (Classification::Clarify(_), _) => {
                    // Fuzzy lokal ketemu: eksekusi segmen memakai
                    // koreksi yang sama.
                }
                (_, None) if self.fuzzy_local_action(&expanded).is_none() => {
                    return self.bridge_miss_outcome(
                        transcript,
                        &goal,
                        source,
                        "Perintah majemuk ini",
                    );
                }
                (_, None) => {}
            }
        }
        self.audit_best_effort(
            "command_guess",
            &format!(
                "code=majemuk source={} steps={}",
                source.label(),
                segments.len()
            ),
        );
        let (messages, any_risky, failure) = self.run_compound_segments(&segments, source);
        let classification = if failure.is_some() {
            "GAGAL"
        } else if any_risky {
            "BERISIKO"
        } else {
            "SEPELE"
        };
        let mut message = messages.join("\n");
        if let Some(failure) = failure {
            if !message.is_empty() {
                message.push('\n');
            }
            message.push_str(&failure);
        }
        Outcome::new(transcript, classification.to_string(), message)
    }

    fn expand_alias_segment(&self, segment: &str) -> String {
        let key = crate::command::strip_wake_call(segment.trim())
            .trim()
            .to_ascii_lowercase();
        self.aliases
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .get(&key)
            .cloned()
            .unwrap_or_else(|| segment.to_string())
    }

    /// Jalankan segmen majemuk berurutan di dalam gerbang yang
    /// sudah dipegang pemanggil. Semua langkah persis langsung
    /// jalan tanpa izin; berhenti hanya pada kegagalan pertama.
    /// Mengembalikan (pesan langkah, ada langkah berisiko,
    /// kegagalan).
    fn run_compound_segments(
        &self,
        segments: &[String],
        source: CommandSource,
    ) -> (Vec<String>, bool, Option<String>) {
        // Perencana multi-langkah transaksional: checkpoint
        // snapshot ringan diambil sebelum rencana jalan, tiap
        // langkah dijalankan lalu syarat pascanya dinilai mesin
        // dari keadaan yang dibaca ulang. Syarat pasca yang
        // GAGAL menghentikan sisa rencana (langkah itu tidak
        // diklaim berhasil); yang tidak terukur dilaporkan jujur
        // dan rencana lanjut. Checkpoint prefix yang sudah jalan
        // masuk tumpukan undo walau rencana berhenti di tengah,
        // supaya "batalkan langkah terakhir" memulihkannya.
        let Some(rencana) = crate::perencana::susun_rencana(segments) else {
            return (
                Vec::new(),
                false,
                Some("Rencana kosong atau melebihi 8 langkah, tidak dijalankan.".to_string()),
            );
        };
        let total = rencana.langkah.len();
        // Aksi persis tiap segmen untuk checkpoint/syarat pasca.
        // Segmen yang tidak ter-parse persis (fuzzy lokal) tidak
        // punya syarat turunan: vonisnya tidak terukur, bukan
        // dikarang.
        let aksi_segmen: Vec<Option<Action>> = segments
            .iter()
            .map(|segment| {
                let expanded = self.expand_alias_segment(segment);
                parse_command(&expanded, &self.app_names())
                    .ok()
                    .or_else(|| self.fuzzy_local_action(&expanded))
            })
            .collect();
        let aksi_rencana: Vec<Action> = aksi_segmen.iter().flatten().cloned().collect();
        let sebelum_rencana = self.snapshot_ringan(&aksi_rencana);
        let mut any_risky = false;
        let mut indeks = 0usize;
        let mut vonis_langkah: Vec<crate::transaksi::VonisPasca> = Vec::new();
        let mut aksi_jalan: Vec<Action> = Vec::new();
        let mut kebalikan_jalan: Vec<Action> = Vec::new();
        let hasil = crate::perencana::jalankan_rencana(&rencana, |langkah| {
            let index = indeks;
            indeks += 1;
            let segment = &langkah.perintah;
            let expanded = self.expand_alias_segment(segment);
            // Fokus Chrome yang langsung diikuti ketik adalah
            // jalur ketik_chrome: fokusnya wajib terbukti proses
            // Chrome (skor proses >= 90), bukan jendela yang
            // judulnya mengandung "chrome". Langkah khusus
            // "fokus chrome proses" memakai jalur ketat yang
            // sama; "fokus chrome" biasa di luar konteks ketik
            // tidak berubah.
            let norm = crate::command::strip_wake_call(expanded.trim())
                .split_whitespace()
                .collect::<Vec<_>>()
                .join(" ")
                .to_ascii_lowercase();
            let next_is_ketik = segments.get(index + 1).is_some_and(|next| {
                let next = self.expand_alias_segment(next);
                let next_norm = crate::command::strip_wake_call(next.trim())
                    .split_whitespace()
                    .collect::<Vec<_>>()
                    .join(" ")
                    .to_ascii_lowercase();
                next_norm == "ketik" || next_norm.starts_with("ketik ")
            });
            let strict_chrome_focus = norm == "fokus chrome proses"
                || ((norm == "fokus chrome" || norm == "focus chrome") && next_is_ketik);
            let aksi = aksi_segmen.get(index).cloned().flatten();
            let sebelum_langkah = aksi
                .as_ref()
                .map(|aksi| self.snapshot_ringan(std::slice::from_ref(aksi)));
            let before_obs = aksi.as_ref().map(|aksi| self.capture_state(aksi));
            let outcome = if strict_chrome_focus {
                self.fokus_chrome_proses(&expanded)
            } else {
                let _guard = FlagGuard::set(&ALIAS_EXPANDED, expanded != *segment);
                self.handle_command_locked(&expanded, source, None, None, true)
            };
            any_risky |= outcome.classification == "BERISIKO";
            if outcome.failed
                || outcome.classification == "DITERUSKAN"
                || outcome.message.starts_with("Gagal:")
            {
                return Err(outcome.message);
            }
            // Post-condition langkah ini dinilai mesin sekarang.
            if let (Some(aksi), Some(sebelum)) = (&aksi, &sebelum_langkah) {
                let syarat = self.syarat_rencana(std::slice::from_ref(aksi), sebelum);
                let sesudah = self.snapshot_ringan(std::slice::from_ref(aksi));
                let vonis = crate::transaksi::verifikasi_pasca(&syarat, &sesudah);
                let gagal = vonis.status == crate::transaksi::StatusPasca::Gagal;
                vonis_langkah.push(vonis.clone());
                aksi_jalan.push(aksi.clone());
                if let Some(before) = &before_obs {
                    if let Some(kebalikan) = self.kebalikan_dari(aksi, before) {
                        kebalikan_jalan.push(kebalikan);
                    }
                }
                if gagal {
                    return Err(format!(
                        "Langkah {}/{}: {} {} Sisa rencana tidak dijalankan; 'batalkan langkah terakhir' memulihkan keadaan sebelum rencana.",
                        index + 1,
                        total,
                        outcome.message,
                        vonis.ringkasan()
                    ));
                }
            }
            Ok(format!(
                "Langkah {}/{}: {}",
                index + 1,
                total,
                outcome.message
            ))
        });
        let failure = hasil.ringkasan_gagal(total);
        let mut pesan = hasil.selesai;
        if !aksi_jalan.is_empty() {
            let vonis_total = crate::transaksi::VonisPasca::gabung(&vonis_langkah);
            let sesudah_rencana = self.snapshot_ringan(&aksi_jalan);
            let syarat_total = self.syarat_rencana(&aksi_jalan, &sebelum_rencana);
            self.catat_checkpoint(
                aksi_jalan,
                sebelum_rencana,
                &sesudah_rencana,
                syarat_total,
                &vonis_total,
                kebalikan_jalan,
            );
            if total > 1 {
                pesan.push(vonis_total.ringkasan());
            }
        }
        (pesan, any_risky, failure)
    }

    /// Langkah majemuk ketik_chrome dari pola otak lokal, bila
    /// perintah ini memang ketik bertujuan Chrome. Teks berkutip
    /// yang hanya menyebut chrome di dalam kutip bukan penanda
    /// tujuan, kecuali penanda "di chrome" juga ada di akhir
    /// perintah di luar kutip.
    ///
    /// Perintah Chrome/YouTube/ekstensi/situs ditangani lokal
    /// di sini, sebelum parser katalog dan sebelum guru:
    /// "buka ekstensi", "aktifkan ekstensi", dan "putar video"
    /// pernah lari ke guru (Groq 400, payload konteks elemen
    /// 6632 > 4096) padahal semuanya bisa lokal. None = bukan
    /// perintah kelas ini.
    fn tangani_chrome_youtube(
        &self,
        transcript: &str,
        effective: &str,
        source: CommandSource,
    ) -> Option<Outcome> {
        let tafsiran = crate::pola::tafsir_pola(effective, &self.app_names())?;
        let pola = tafsiran.pola;
        if !matches!(
            pola,
            "situs_chrome"
                | "situs_edge"
                | "cari_youtube"
                | "cari_youtube_kosong"
                | "ekstensi_halaman"
                | "ekstensi_aktifkan"
                | "youtube_putar_jeda"
                | "youtube_layar_penuh"
                | "youtube_layar_penuh_keluar"
                | "youtube_volume_naik"
                | "youtube_volume_turun"
                | "youtube_video_berikutnya"
                | "youtube_kembali"
        ) {
            return None;
        }
        let langkah = tafsiran.langkah.first()?.clone();
        let hasil: Result<String, String> = (|| {
            if self.is_stopped() {
                return Err("SEMAR sedang berhenti darurat; perintah dibatalkan".to_string());
            }
            if self.privacy_state().on
                && (pola.starts_with("youtube_") || pola == "ekstensi_aktifkan")
            {
                return Err(
                    "Mode Privasi nyala, Bos: kendali YouTube/ekstensi dibekukan. Matikan Mode Privasi bila mau memakainya."
                        .to_string(),
                );
            }
            self.audit(
                "chrome_youtube",
                &format!("pola={pola} source={}", source.label()),
            )?;
            match pola {
                "cari_youtube_kosong" => Err(
                    "kueri pencarian YouTube belum disebut, Bos; sebutkan yang mau dicari"
                        .to_string(),
                ),
                "situs_chrome" | "cari_youtube" => {
                    let url = langkah.strip_prefix("buka ").unwrap_or(&langkah);
                    self.buka_situs_di_browser("chrome", url)
                }
                "situs_edge" => {
                    let url = langkah
                        .strip_prefix("buka ")
                        .and_then(|s| s.strip_suffix(" di edge"))
                        .unwrap_or(&langkah);
                    self.buka_situs_di_browser("edge", url)
                }
                "ekstensi_halaman" => self.buka_halaman_ekstensi().map(|_| {
                    "Selesai: halaman ekstensi Chrome dibuka di profil terakhir. Jendela ekstensi terverifikasi terbuka."
                        .to_string()
                }),
                "ekstensi_aktifkan" => {
                    let nama = langkah
                        .strip_prefix("aktifkan ekstensi")
                        .map(str::trim)
                        .filter(|n| !n.is_empty());
                    self.aktifkan_ekstensi(nama)
                }
                "youtube_putar_jeda" => self.tekan_youtube(
                    "k",
                    "putar/jeda video YouTube (tombol k dikirim; keadaan putar akhir tidak dibaca, jadi arahnya mengikuti keadaan pemutar saat ini)",
                    true,
                ),
                "youtube_layar_penuh" => self.tekan_youtube(
                    "f",
                    "layar penuh YouTube (tombol f dikirim; keadaan layar penuh akhir tidak dibaca)",
                    true,
                ),
                "youtube_layar_penuh_keluar" => self.tekan_youtube(
                    "esc",
                    "keluar layar penuh YouTube (tombol esc dikirim)",
                    true,
                ),
                "youtube_volume_naik" => self.tekan_youtube(
                    "up",
                    "volume video YouTube dinaikkan (tombol up, bukan volume sistem; level akhir tidak dibaca)",
                    true,
                ),
                "youtube_volume_turun" => self.tekan_youtube(
                    "down",
                    "volume video YouTube diturunkan (tombol down, bukan volume sistem; level akhir tidak dibaca)",
                    true,
                ),
                "youtube_video_berikutnya" => self.tekan_youtube(
                    "shift+n",
                    "video YouTube berikutnya (tombol shift+n dikirim)",
                    true,
                ),
                "youtube_kembali" => self.tekan_youtube(
                    "alt+left",
                    "kembali ke halaman sebelumnya di Chrome (tombol alt+left dikirim)",
                    false,
                ),
                _ => Err("pola chrome/youtube tidak dikenal".to_string()),
            }
        })();
        let mut outcome = match hasil {
            Ok(message) => Outcome::new(transcript.to_string(), "BERISIKO".to_string(), message),
            Err(reason) => Outcome::new(
                transcript.to_string(),
                "GAGAL".to_string(),
                format!("Gagal: {reason}"),
            ),
        };
        outcome.sumber = Some("lokal".to_string());
        Some(outcome)
    }

    /// Buka situs di browser eksplisit lalu verifikasi
    /// jendelanya. Situs akun (Gmail/WhatsApp Web) hanya
    /// dibuka: tidak ada aksi akun, ketik, atau klik sesudahnya.
    fn buka_situs_di_browser(&self, browser: &str, url: &str) -> Result<String, String> {
        if self.privacy_state().on && !url_boleh_mode_privasi(url) {
            return Err(
                "Mode Privasi nyala, Bos: URL non-loopback tidak dibuka. Matikan Mode Privasi bila mau membuka URL itu."
                    .to_string(),
            );
        }
        if self.is_stopped() {
            return Err("SEMAR sedang berhenti darurat; URL tidak dibuka".to_string());
        }
        self.launcher.open_url_di_browser(browser, url)?;
        self.audit_best_effort(
            "executed",
            &format!("kind=open_url browser={browser} host={}", url_host(url)),
        );
        if browser == "edge" {
            return Ok(match self.tunggu_jendela(
                &|ws| jendela_edge(ws).map(|w| ws.iter().position(|x| x.id == w.id).unwrap_or(0)),
                "Edge",
            ) {
                Ok(Some(_)) => format!(
                    "Selesai: membuka {url} di Microsoft Edge. Jendela Edge terverifikasi terbuka."
                ),
                Ok(None) => format!(
                    "Selesai: membuka {url} di Microsoft Edge. Jendela belum bisa diverifikasi dari backend desktop ini."
                ),
                Err(alasan) => format!(
                    "Dijalankan tetapi tidak terverifikasi: membuka {url} di Microsoft Edge; {alasan}."
                ),
            });
        }
        // YouTube: jendela Chrome berjudul YouTube yang terbukti
        // ada adalah bukti cukup; fokus dicoba ulang di dalam
        // verifikasi, fokus tak sempurna bukan gagal.
        if url.contains("youtube.com") {
            return Ok(match self.tunggu_jendela(
                &|ws| {
                    jendela_youtube_chrome(ws)
                        .map(|w| ws.iter().position(|x| x.id == w.id).unwrap_or(0))
                },
                "YouTube di Chrome",
            ) {
                Ok(Some(_)) => format!(
                    "Selesai: membuka {url} di Chrome profil terakhir. Jendela Chrome YouTube terverifikasi terbuka."
                ),
                Ok(None) => format!(
                    "Selesai: membuka {url} di Chrome profil terakhir. Jendela belum bisa diverifikasi dari backend desktop ini."
                ),
                Err(alasan) => format!(
                    "Dijalankan tetapi tidak terverifikasi: membuka {url} di Chrome profil terakhir; {alasan}."
                ),
            });
        }
        Ok(match self.verifikasi_chrome() {
            HasilVerifikasiChrome::Terverifikasi { .. } => format!(
                "Selesai: membuka {url} di Chrome profil terakhir. Jendela Chrome terverifikasi terbuka (bukan pemilih profil)."
            ),
            HasilVerifikasiChrome::TidakTerbaca => format!(
                "Selesai: membuka {url} di Chrome profil terakhir. Jendela belum bisa diverifikasi dari backend desktop ini."
            ),
            HasilVerifikasiChrome::PickerMacet => {
                return Err(
                    "Chrome berhenti di layar pemilih profil dan profil lama tidak bisa diklik otomatis. Pilih profil Bos sekali di layar itu; peluncuran berikutnya memakai profil terakhir."
                        .to_string(),
                )
            }
            HasilVerifikasiChrome::Berhenti => {
                return Err("verifikasi berhenti karena berhenti darurat".to_string())
            }
            HasilVerifikasiChrome::TidakTerlihat => format!(
                "Dijalankan tetapi tidak terverifikasi: membuka {url} di Chrome profil terakhir; jendela Chrome non-picker tidak terbaca dalam 5 detik."
            ),
        })
    }

    /// Buka chrome://extensions di Chrome profil terakhir dan
    /// kembalikan id jendela halaman ekstensinya. Gagal jujur
    /// bila jendela/halaman tidak terverifikasi.
    fn buka_halaman_ekstensi(&self) -> Result<String, String> {
        if self.is_stopped() {
            return Err("SEMAR sedang berhenti darurat; halaman ekstensi tidak dibuka".into());
        }
        self.launcher
            .open_url_di_browser("chrome", "chrome://extensions")?;
        self.audit_best_effort("executed", "kind=open_extensions browser=chrome");
        match self.tunggu_jendela(
            &|ws| {
                ws.iter().position(|w| {
                    skor_proses_chrome(&w.app, &w.title).is_some_and(|s| s >= 90)
                        && judul_halaman_ekstensi(&w.title)
                })
            },
            "halaman ekstensi Chrome",
        ) {
            Ok(Some(jendela)) => Ok(jendela.id),
            Ok(None) => Err(
                "halaman ekstensi sudah dibuka di Chrome profil terakhir, tetapi jendelanya tidak bisa diverifikasi dari backend desktop ini"
                    .to_string(),
            ),
            Err(alasan) => Err(format!(
                "halaman ekstensi sudah dibuka di Chrome profil terakhir, tetapi {alasan}"
            )),
        }
    }

    /// Aktifkan ekstensi nonaktif dari halaman ekstensi:
    /// buka halaman, baca sakelar yang statusnya terbaca, klik
    /// hanya yang nonaktif (sekali per ekstensi), lalu baca
    /// ulang statusnya. Tanpa hapus data/ekstensi, tanpa mode
    /// pengembang, tanpa klik buta. Bila verifikasi elemen
    /// tidak tersedia, gagal jujur menyebut halaman sudah dibuka.
    fn aktifkan_ekstensi(&self, nama: Option<&str>) -> Result<String, String> {
        let window_id = self.buka_halaman_ekstensi()?;
        let elements = self.desktop.elements().map_err(|alasan| {
            format!(
                "halaman ekstensi sudah dibuka, tetapi daftar elemen tidak terbaca ({alasan}); tidak ada sakelar yang diklik"
            )
        })?;
        let sakelar = daftar_sakelar_ekstensi(&elements, &window_id);
        if sakelar.is_empty() {
            return Err(
                "halaman ekstensi sudah dibuka, tetapi status sakelar ekstensi tidak terbaca dari elemen desktop ini; tidak ada sakelar yang diklik buta"
                    .to_string(),
            );
        }
        // Pilih sasaran: bernama persis/mendekati, atau semua
        // yang nonaktif (maks 20 per perintah).
        let sasaran: Vec<SakelarEkstensi> = match nama {
            Some(nama) => {
                let cari = nama.trim().to_ascii_lowercase();
                let cocok: Vec<&SakelarEkstensi> = sakelar
                    .iter()
                    .filter(|s| {
                        let punya = s.nama.to_ascii_lowercase();
                        punya == cari || punya.contains(&cari) || cari.contains(&punya)
                    })
                    .collect();
                match cocok.as_slice() {
                    [] => {
                        return Err(format!(
                            "halaman ekstensi sudah dibuka, tetapi ekstensi '{nama}' tidak ditemukan berstatus terbaca di halaman itu; tidak ada yang diklik"
                        ))
                    }
                    [satu] => {
                        if satu.aktif {
                            return Ok(format!(
                                "Ekstensi {} sudah aktif; sakelarnya tidak diklik.",
                                satu.nama
                            ));
                        }
                        vec![(*satu).clone()]
                    }
                    banyak => {
                        let nama_nama: Vec<&str> =
                            banyak.iter().map(|s| s.nama.as_str()).collect();
                        return Err(format!(
                            "nama ekstensi '{nama}' ambigu ({}); sebutkan nama persisnya, tidak ada yang diklik",
                            nama_nama.join(", ")
                        ));
                    }
                }
            }
            None => sakelar
                .iter()
                .filter(|s| !s.aktif)
                .take(20)
                .cloned()
                .collect(),
        };
        if sasaran.is_empty() {
            return Ok(
                "Halaman ekstensi terbuka; semua ekstensi berstatus terbaca sudah aktif, tidak ada sakelar yang diklik."
                    .to_string(),
            );
        }
        let mut berhasil: Vec<String> = Vec::new();
        for target in &sasaran {
            if self.is_stopped() {
                return Err(format!(
                    "berhenti darurat; ekstensi yang sudah diaktifkan: {}",
                    if berhasil.is_empty() {
                        "belum ada".to_string()
                    } else {
                        berhasil.join(", ")
                    }
                ));
            }
            // Baca ulang tepat sebelum klik: identitas + status
            // wajib masih nonaktif pada snapshot segar.
            let segar = self.desktop.elements().map_err(|alasan| {
                format!(
                    "halaman ekstensi sudah dibuka, tetapi elemen tidak terbaca ulang ({alasan}); sakelar {} tidak diklik",
                    target.nama
                )
            })?;
            let kini = daftar_sakelar_ekstensi(&segar, &window_id)
                .into_iter()
                .find(|s| {
                    s.nama.eq_ignore_ascii_case(&target.nama)
                        && (target.element.element_id.is_empty()
                            || s.element.element_id == target.element.element_id)
                });
            let Some(kini) = kini else {
                return Err(format!(
                    "sakelar ekstensi {} tidak ditemukan lagi pada pembacaan ulang; tidak diklik. Yang sudah diaktifkan: {}",
                    target.nama,
                    if berhasil.is_empty() { "belum ada".into() } else { berhasil.join(", ") }
                ));
            };
            if kini.aktif {
                berhasil.push(format!("{} (sudah aktif)", kini.nama));
                continue;
            }
            self.desktop
                .activate_element(&kini.element.identity())
                .map_err(|alasan| {
                    format!(
                        "halaman ekstensi sudah dibuka, tetapi sakelar {} gagal diklik ({alasan})",
                        kini.nama
                    )
                })?;
            // Verifikasi status sesudah klik dari pembacaan ulang.
            let mut terverifikasi = false;
            for _ in 0..5 {
                std::thread::sleep(std::time::Duration::from_millis(200));
                if let Ok(sesudah) = self.desktop.elements() {
                    if daftar_sakelar_ekstensi(&sesudah, &window_id)
                        .iter()
                        .any(|s| s.nama.eq_ignore_ascii_case(&kini.nama) && s.aktif)
                    {
                        terverifikasi = true;
                        break;
                    }
                }
            }
            if !terverifikasi {
                return Err(format!(
                    "sakelar ekstensi {} sudah diklik sekali, tetapi status aktifnya tidak terverifikasi dari pembacaan ulang; tidak diklik ulang membabi buta. Yang sudah terverifikasi aktif: {}",
                    kini.nama,
                    if berhasil.is_empty() { "belum ada".into() } else { berhasil.join(", ") }
                ));
            }
            self.audit_best_effort("extension_enabled", "kind=toggle verified=true");
            berhasil.push(kini.nama.clone());
        }
        Ok(format!(
            "Selesai: ekstensi diaktifkan dan statusnya terverifikasi aktif: {}.",
            berhasil.join(", ")
        ))
    }

    /// Kirim tombol pemutar hanya ke jendela Chrome yang
    /// terbukti (YouTube bila diminta). Jendela yang ada tetapi
    /// belum berfokus difokuskan ulang dulu; kolom teks yang
    /// berfokus dilepas dengan esc supaya huruf tidak mengetik
    /// ke pencarian.
    fn tekan_youtube(
        &self,
        combo: &str,
        label: &str,
        perlu_youtube: bool,
    ) -> Result<String, String> {
        let windows = self.desktop.windows().map_err(|alasan| {
            format!(
                "daftar jendela tidak terbaca ({alasan}); fokus Chrome tidak terbukti, tombol {combo} tidak dikirim"
            )
        })?;
        let target = if perlu_youtube {
            jendela_youtube_chrome(&windows)
        } else {
            jendela_chrome_non_picker(&windows)
        }
        .ok_or_else(|| {
            if perlu_youtube {
                "jendela Chrome YouTube tidak ditemukan; tombol tidak dikirim. Buka YouTube dulu, Bos.".to_string()
            } else {
                "jendela Chrome tidak ditemukan; tombol tidak dikirim.".to_string()
            }
        })?
        .clone();
        if !target.focused {
            let _ = self.desktop.activate_window(&target.id);
            let _ = self.desktop.focus_app("chrome");
            let sesudah = self.desktop.windows().map_err(|alasan| {
                format!("fokus Chrome tidak terverifikasi sesudah difokuskan ulang ({alasan}); tombol {combo} tidak dikirim")
            })?;
            let berfokus = sesudah.iter().any(|w| {
                w.focused
                    && skor_proses_chrome(&w.app, &w.title).is_some_and(|s| s >= 90)
                    && (!perlu_youtube || w.title.to_ascii_lowercase().contains("youtube"))
            });
            if !berfokus {
                return Err(format!(
                    "jendela Chrome{} terbukti ada tetapi fokusnya belum berpindah sesudah dicoba difokuskan ulang; tombol {combo} tidak dikirim ke jendela lain",
                    if perlu_youtube { " YouTube" } else { "" }
                ));
            }
        }
        // Kolom teks berfokus (kotak pencarian) akan menelan
        // huruf sebagai ketikan: lepas fokusnya dengan esc dan
        // periksa ulang sebelum tombol pemutar dikirim.
        if let Ok(elements) = self.desktop.elements() {
            let kolom_fokus = elements
                .iter()
                .any(|e| e.window_id == target.id && e.focused && e.role == ElementRole::TextField);
            if kolom_fokus {
                self.desktop.keyboard_guard()?;
                self.desktop.press_key("esc")?;
                let sesudah = self.desktop.elements().unwrap_or_default();
                if sesudah.iter().any(|e| {
                    e.window_id == target.id && e.focused && e.role == ElementRole::TextField
                }) {
                    return Err(
                        "kotak teks YouTube masih berfokus sesudah esc; tombol pemutar tidak dikirim supaya huruf tidak mengetik ke pencarian"
                            .to_string(),
                    );
                }
            }
        }
        if self.is_stopped() {
            return Err("SEMAR sedang berhenti darurat; tombol tidak dikirim".to_string());
        }
        self.desktop.keyboard_guard()?;
        self.desktop.press_key(combo)?;
        self.audit_best_effort(
            "executed",
            &format!(
                "kind=press_key combo={} konteks=youtube",
                audit_combo_label(combo)
            ),
        );
        Ok(format!("Selesai: {label}."))
    }

    fn langkah_ketik_chrome(&self, effective: &str) -> Option<Vec<String>> {
        let tafsiran = crate::pola::tafsir_pola(effective, &self.app_names())?;
        if tafsiran.pola != "ketik_chrome" {
            return None;
        }
        if effective.contains('"') {
            // Penanda tujuan harus di luar kutip: sebelum kutip
            // pembuka ("ketik di chrome \"halo\"") atau sesudah
            // kutip penutup ("ketik \"halo\" di chrome"). Frasa
            // yang hanya ada di dalam isi kutip bukan penanda.
            let lower = effective.trim().to_ascii_lowercase();
            let sebelum_kutip = lower.split('"').next().unwrap_or("");
            let sesudah_kutip = lower.rsplit('"').next().unwrap_or("");
            let penanda_awal = sebelum_kutip
                .trim_end()
                .trim_end_matches(['.', '!', '?'])
                .ends_with("di chrome");
            let penanda_akhir = sesudah_kutip
                .trim()
                .trim_end_matches(['.', '!', '?'])
                .ends_with("di chrome");
            if !penanda_awal && !penanda_akhir {
                return None;
            }
        }
        Some(tafsiran.langkah)
    }

    /// Fokus Chrome ketat untuk ketik majemuk: sebelum fokus
    /// digerakkan, daftar jendela wajib memuat proses Chrome
    /// persis (skor proses >= 90); sesudah fokus, jendela
    /// berfokus wajib tetap proses itu. Gagal di titik mana pun
    /// adalah "Gagal: ..." supaya run_compound_segments berhenti
    /// sebelum teks diketik ke jendela lain.
    fn fokus_chrome_proses(&self, transcript: &str) -> Outcome {
        let gagal = |message: String| {
            self.audit_best_effort("focus_app", "app=chrome verified=false strict=proses");
            Outcome::new(transcript.to_string(), "GAGAL".to_string(), message)
        };
        if self.is_stopped() {
            return gagal(
                "Gagal: SEMAR sedang berhenti darurat; fokus Chrome dibatalkan.".to_string(),
            );
        }
        let action = Action::FocusApp {
            name: "chrome".to_string(),
        };
        let before = self.capture_state(&action);
        let windows = match self.desktop.windows() {
            Ok(windows) => windows,
            Err(reason) => {
                return gagal(format!(
                    "Gagal: daftar jendela tidak terbaca ({reason}); proses Chrome tidak terbukti, teks tidak diketik."
                ));
            }
        };
        let best = windows
            .iter()
            .filter_map(|w| skor_proses_chrome(&w.app, &w.title))
            .max();
        if best.is_none_or(|score| score < 90) {
            return gagal(format!(
                "Gagal: proses Chrome tidak ditemukan (skor proses terbaik {}, syarat >= 90); jendela berjudul mengandung chrome tidak dipakai dan teks tidak diketik.",
                best.map_or_else(|| "tidak ada".to_string(), |score| score.to_string())
            ));
        }
        if let Err(reason) = self.desktop.focus_app("chrome") {
            return gagal(format!("Gagal: {reason}"));
        }
        let after = match self.desktop.windows() {
            Ok(windows) => windows,
            Err(reason) => {
                return gagal(format!(
                    "Gagal: fokus Chrome tidak terverifikasi, daftar jendela sesudah fokus tidak terbaca ({reason}); teks tidak diketik."
                ));
            }
        };
        let focused: Vec<_> = after.iter().filter(|w| w.focused).collect();
        let focused_score = match focused.as_slice() {
            [window] => skor_proses_chrome(&window.app, &window.title),
            _ => None,
        };
        match focused_score {
            Some(score) if score >= 90 => {
                self.audit_best_effort(
                    "focus_app",
                    &format!("app=chrome verified=true strict=proses score={score}"),
                );
                self.record_single_action(&action, "terverifikasi", now_ms(), Some(&before));
                Outcome::new(
                    transcript.to_string(),
                    "SEPELE".to_string(),
                    format!(
                        "Fokus aplikasi chrome. Terverifikasi: proses Chrome berfokus (skor proses {score})."
                    ),
                )
            }
            _ => gagal(
                "Gagal: fokus Chrome tidak terverifikasi, jendela berfokus bukan proses Chrome (skor proses < 90); teks tidak diketik."
                    .to_string(),
            ),
        }
    }

    // ----------------------------------------------------------
    // Rute modul: visual2, mcp_transport, cdp, voice_offline,
    // memory_temporal, bench_harness. Registry eksplisit di
    // MODULE_ROUTES; tiap frasa memanggil fungsi nyata modulnya
    // langsung tanpa izin/BLOCK. Kegagalan teknis (layar tidak
    // tertangkap, browser belum tersambung, berkas tidak ada)
    // dilaporkan jujur, bukan diteruskan menebak.
    // ----------------------------------------------------------

    fn module_outcome(
        &self,
        transcript: &str,
        kind: &str,
        result: Result<String, String>,
    ) -> Outcome {
        // Label risiko sama dengan module_route_for (semar
        // check): cdp dan tulis/lupa fakta temporal BERISIKO.
        let berisiko = kind.starts_with("cdp_")
            || kind == "ext_chrome"
            || matches!(kind, "temporal_assert" | "temporal_forget");
        match result {
            Ok(message) => {
                self.audit_best_effort("modul", &format!("kind={kind} hasil=ok"));
                Outcome::new(
                    transcript.to_string(),
                    if berisiko { "BERISIKO" } else { "SEPELE" }.to_string(),
                    message,
                )
            }
            Err(reason) => {
                self.audit_best_effort("modul", &format!("kind={kind} hasil=gagal"));
                Outcome::new(
                    transcript.to_string(),
                    "GAGAL".to_string(),
                    format!("Gagal: {reason}"),
                )
            }
        }
    }

    /// Antrikan perintah ekstensi pendamping. Berhenti
    /// Darurat dan Mode Privasi membekukan antrian: perintah
    /// baru tidak diantrikan (false) dan antrian lama tidak
    /// diserahkan selama salah satunya nyala.
    pub fn antri_ext_chrome(&self, perintah_json: String) -> bool {
        if self.is_stopped() || self.privacy_state().on {
            return false;
        }
        let mut g = self.ext_chrome.lock().unwrap_or_else(|e| e.into_inner());
        if self.is_stopped() || self.privacy_state().on {
            return false;
        }
        if g.0.len() >= 16 {
            g.0.pop_front();
        }
        g.0.push_back(perintah_json);
        true
    }
    pub fn ambil_perintah_ext_chrome(&self) -> Option<String> {
        if self.is_stopped() {
            return None;
        }
        let mut g = self.ext_chrome.lock().unwrap_or_else(|e| e.into_inner());
        if self.is_stopped() {
            return None;
        }
        // Mode Privasi membekukan penyerahan semua perintah
        // ekstensi yang terantri sebelum privasi menyala
        // (daftar ekstensi pun antrian kendali, bukan baca
        // lokal murni).
        if self.privacy_state().on {
            return None;
        }
        g.0.pop_front()
    }
    pub fn lapor_ext_chrome(&self, hasil: String) {
        if self.is_stopped() {
            return;
        }
        self.ext_chrome.lock().unwrap_or_else(|e| e.into_inner()).1 =
            Some(hasil.chars().take(4000).collect());
    }
    fn kosongkan_antrian_ext_chrome(&self) {
        let mut g = self.ext_chrome.lock().unwrap_or_else(|e| e.into_inner());
        g.0.clear();
    }
    pub fn hasil_ext_chrome(&self) -> Option<String> {
        self.ext_chrome
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .1
            .clone()
    }

    /// Satu pesan JSON-RPC MCP masuk, satu balasan keluar
    /// (None = notifikasi). Dipakai endpoint HUD `POST /mcp`
    /// dan CLI `semar mcp` (stdio). Backend-nya desktop nyata
    /// mesin ini; lease anti-rebutan fokus antar-klien MCP
    /// tetap berlaku di dalam server transport.
    pub fn mcp_rpc(&self, line: &str) -> Option<String> {
        if self.is_stopped() {
            self.audit_best_effort("berhenti_darurat", "kind=mcp_rpc");
            return Some(
                "{\"jsonrpc\":\"2.0\",\"id\":null,\"error\":{\"code\":-32000,\"message\":\"SEMAR sedang berhenti darurat; reset dulu.\"}}"
                    .to_string(),
            );
        }
        let _gate = self.gate.lock().unwrap_or_else(|e| e.into_inner());
        // Berhenti bisa masuk selagi menunggu gerbang.
        if self.is_stopped() {
            self.audit_best_effort("berhenti_darurat", "kind=mcp_rpc");
            return Some(
                "{\"jsonrpc\":\"2.0\",\"id\":null,\"error\":{\"code\":-32000,\"message\":\"SEMAR sedang berhenti darurat; reset dulu.\"}}"
                    .to_string(),
            );
        }
        let mut server = self.mcp_server.lock().unwrap_or_else(|e| e.into_inner());
        let reply = server.handle_line(line, now_ms());
        self.audit_best_effort("mcp_rpc", &format!("bytes={}", line.len()));
        reply
    }

    fn mcp_raw_elements(&self) -> Result<Vec<crate::mcp_transport::RawElement>, String> {
        let elements = self.desktop.elements()?;
        Ok(elements
            .iter()
            .map(|el| {
                let mut raw = crate::mcp_transport::RawElement::new(el.role.key(), &el.name)
                    .with_ancestors(&[el.app.as_str()]);
                if let Some(b) = el.bounds {
                    raw = raw.with_bounds(
                        b.x,
                        b.y,
                        i32::try_from(b.width).unwrap_or(i32::MAX),
                        i32::try_from(b.height).unwrap_or(i32::MAX),
                    );
                }
                raw.enabled = el.enabled;
                // Isi kolom (value) sengaja tidak ikut snapshot.
                raw
            })
            .collect())
    }

    fn save_temporal(&self, mem: &crate::memory_temporal::TemporalMemory) -> Result<(), String> {
        // Atomik tmp+rename, anti-symlink/hardlink, 0600 di Unix
        // (helper yang sama dengan berkas keadaan kecil lain),
        // dan rahasia diredaksi per field sebelum serialisasi
        // mendarat di disk.
        save_small_state_file(
            self.sandbox.root(),
            ".semar-fakta-temporal.txt",
            ".semar-fakta-temporal",
            &mem.serialize_for_disk(),
        )
        .map_err(|e| format!("gagal simpan fakta temporal: {e}"))
    }

    /// Tangani frasa rute modul. `None` = bukan frasa modul,
    /// lanjut parser katalog biasa.
    fn handle_module_command(
        &self,
        transcript: &str,
        effective: &str,
        source: CommandSource,
    ) -> Option<Outcome> {
        let text = crate::command::strip_wake_call(effective.trim()).trim();
        let lower_probe = text.to_lowercase();
        // Pintu masuk + gerbang pusat membaca SATU tabel
        // frasa handler (RUTE_HANDLER_MODUL): alias yang
        // ditangani cabang di bawah tidak bisa melewati
        // Berhenti Darurat/privasi/audit, dan frasa di luar
        // tabel tidak pernah masuk handler ini.
        let rute = rute_handler_modul(&lower_probe)?;
        // Berhenti Darurat membekukan semua frasa handler
        // (termasuk alias dan baca lokal); Mode Privasi hanya
        // mengizinkan baca lokal murni dan kendali ber-URL
        // loopback persis, kendali/sambung/antri/egress lain
        // dibekukan; audit aksi berisiko wajib berhasil
        // SEBELUM eksekusi (fail-closed, bukan best-effort).
        if self.is_stopped() {
            self.audit_best_effort("berhenti_darurat", "kind=modul");
            return Some(Outcome::new(
                transcript.to_string(),
                "GAGAL".to_string(),
                "Gagal: SEMAR sedang berhenti darurat. Reset dulu untuk mengaktifkan lagi."
                    .to_string(),
            ));
        }
        if self.privacy_state().on && rute.dibekukan_privasi(&lower_probe) {
            self.audit_best_effort("privasi", "kind=modul_egress");
            return Some(Outcome::new(
                transcript.to_string(),
                "GAGAL".to_string(),
                "Gagal: Mode Privasi nyala, Bos: kendali/sambungan/antrian Chrome dan egress dibekukan. Matikan Mode Privasi bila mau memakainya; baca lokal murni dan URL loopback persis tetap jalan."
                    .to_string(),
            ));
        }
        if rute.berisiko() {
            if let Err(alasan) =
                self.audit("aksi_berisiko", &format!("kind=modul module={}", rute.modul))
            {
                return Some(Outcome::new(
                    transcript.to_string(),
                    "GAGAL".to_string(),
                    format!(
                        "Gagal: audit aksi berisiko tidak bisa ditulis ({alasan}); aksi modul tidak dijalankan tanpa jejak audit."
                    ),
                ));
            }
            // Berhenti bisa masuk selagi audit ditulis.
            if self.is_stopped() {
                return Some(Outcome::new(
                    transcript.to_string(),
                    "GAGAL".to_string(),
                    "Gagal: SEMAR sedang berhenti darurat. Reset dulu untuk mengaktifkan lagi."
                        .to_string(),
                ));
            }
            // Privasi bisa menyala selagi audit ditulis.
            if self.privacy_state().on && rute.dibekukan_privasi(&lower_probe) {
                return Some(Outcome::new(
                    transcript.to_string(),
                    "GAGAL".to_string(),
                    "Gagal: Mode Privasi nyala, Bos: kendali/sambungan/antrian Chrome dan egress dibekukan. Matikan Mode Privasi bila mau memakainya; baca lokal murni dan URL loopback persis tetap jalan."
                        .to_string(),
                ));
            }
        }
        let lower = text.to_lowercase();
        let arg_after = |prefix: &str| -> Option<String> {
            arg_after_prefix(text, prefix).map(|rest| rest.trim().to_string())
        };
        let is = |phrases: &[&str]| phrases.contains(&lower.as_str());

        // --- pencarian web sendiri, tanpa membuka Chrome ---
        if let Some(kueri) = arg_after("cari web ") {
            let result = if self.privacy_state().on {
                Err("Mode Privasi nyala, Bos: pencarian web keluar dimatikan. Matikan Mode Privasi bila mau mencari, atau minta buka Chrome.".to_string())
            } else {
                crate::pencarian::cari(&kueri).map(|hasil| {
                    // Pilar 3: hasil pencarian jadi observasi
                    // tak tepercaya untuk replan berikutnya.
                    let ringkasan = hasil
                        .iter()
                        .take(5)
                        .map(|h| format!("{} — {}", h.judul, h.cuplikan))
                        .collect::<Vec<_>>()
                        .join("\n");
                    if let Some(observasi) = crate::pilar::buat_observasi(
                        crate::pilar::SumberObservasi::PencarianWeb,
                        &ringkasan,
                    ) {
                        self.catat_observasi(observasi);
                    }
                    crate::pencarian::format_jawaban(&kueri, &hasil)
                })
            };
            return Some(self.module_outcome(transcript, "cari_web", result));
        }

        // --- konsolidasi memori idle + pencarian hybrid ---
        // Hanya perintah Bos langsung: rencana guru tidak menulis
        // atau membaca memori turunan lewat rute ini.
        if source != CommandSource::AiPlan && is(&["konsolidasi memori", "konsolidasikan memori"]) {
            let ringkasan = self.konsolidasi_memori_sekarang();
            let butir = self.konsolidasi_butir();
            let mut pesan = ringkasan;
            for satu in butir.iter().take(8) {
                pesan.push_str(&format!(
                    "\n- [{}] {} = {} (dukungan {}, keyakinan {:.0} persen)",
                    satu.jenis.label(),
                    satu.kunci,
                    satu.nilai,
                    satu.dukungan,
                    satu.keyakinan * 100.0
                ));
            }
            return Some(self.module_outcome(transcript, "konsolidasi", Ok(pesan)));
        }
        if source != CommandSource::AiPlan {
            if let Some(kueri) = arg_after("cari memori ") {
                let hasil = self.cari_memori_hybrid(&kueri, 5);
                let pesan = if hasil.is_empty() {
                    format!(
                        "Belum ada memori terkonsolidasi yang relevan dengan '{kueri}', Bos. Jalankan 'konsolidasi memori' sesudah beberapa perintah berhasil."
                    )
                } else {
                    let mut teks = format!(
                        "Memori relevan untuk '{kueri}' (hybrid BM25+TF-IDF+embedding lokal):"
                    );
                    for satu in &hasil {
                        teks.push_str(&format!(
                            "\n- [{}] {} (skor {:.2}; bm25 {:.2}, tfidf {:.2}, embedding {:.2})",
                            satu.jenis.label(),
                            satu.teks,
                            satu.skor,
                            satu.bm25,
                            satu.tfidf,
                            satu.embedding
                        ));
                    }
                    teks
                };
                return Some(self.module_outcome(transcript, "cari_memori", Ok(pesan)));
            }
        }
        if source != CommandSource::AiPlan && is(&["graf kebiasaan", "daftar konsolidasi"]) {
            let graf = self.graf_kebiasaan();
            let butir = self.konsolidasi_butir();
            let mut pesan = format!(
                "Graf kebiasaan: {} simpul intent, {} tepi urutan. Butir terkonsolidasi: {}.",
                graf.simpul.len(),
                graf.tepi.len(),
                butir.len()
            );
            for tepi in graf.tepi.iter().take(8) {
                pesan.push_str(&format!(
                    "\n- sesudah {} sering {} ({} kali, peluang {:.0} persen)",
                    tepi.dari.replace('_', " "),
                    tepi.ke.replace('_', " "),
                    tepi.bobot,
                    tepi.peluang * 100.0
                ));
            }
            for satu in butir.iter().take(8) {
                let sisa_hari = (satu.kedaluwarsa_unix - now_unix() as i64).max(0) / 86_400;
                pesan.push_str(&format!(
                    "\n- [{}] {} = {} (TTL sisa {sisa_hari} hari)",
                    satu.jenis.label(),
                    satu.kunci,
                    satu.nilai
                ));
            }
            return Some(self.module_outcome(transcript, "graf_kebiasaan", Ok(pesan)));
        }

        // --- layar: rincian persis dari bukti terbaca ---
        if is(&[
            "rincian layar",
            "bacakan layar",
            "baca layar",
            "lihat layar",
            "isi layar",
            "apa yang ada di layar",
            "apa isi layar saya",
            "tolong baca layar",
            "tolong baca layar saya",
        ]) {
            let mut galat: Vec<String> = Vec::new();
            let windows = match self.desktop.windows() {
                Ok(w) => w,
                Err(e) => {
                    galat.push(format!("daftar jendela: {e}"));
                    Vec::new()
                }
            };
            let elements = match self.desktop.elements() {
                Ok(e) => e,
                Err(e) => {
                    galat.push(format!("elemen aksesibilitas: {e}"));
                    Vec::new()
                }
            };
            let ocr = match crate::visual2::capture_screen() {
                Ok(image) => {
                    let hasil = crate::visual2::recognize_text2(&image);
                    if hasil.text.trim().is_empty() {
                        None
                    } else {
                        Some(hasil.text)
                    }
                }
                Err(e) => {
                    galat.push(format!("tangkap layar OCR: {e}"));
                    None
                }
            };
            let pesan = crate::layar::rincian_layar(&windows, &elements, ocr.as_deref(), &galat);
            return Some(self.module_outcome(transcript, "rincian_layar", Ok(pesan)));
        }
        if is(&["sambung browser otomatis"]) {
            let result = crate::cdp::sambung_browser_otomatis().map(|(transport, judul)| {
                let mut slot = self.browser.lock().unwrap_or_else(|e| e.into_inner());
                *slot = Some(crate::cdp::BrowserSession::new(transport));
                format!("Browser tersambung otomatis lewat CDP loopback, tab aktif: {judul}")
            });
            return Some(self.module_outcome(transcript, "cdp_attach", result));
        }
        if is(&["buka browser mode kendali"]) {
            let result = buka_browser_mode_kendali(self.sandbox.root()).and_then(|nama| {
                // Beri browser waktu membuka port debug, lalu sambung.
                for _ in 0..20 {
                    std::thread::sleep(std::time::Duration::from_millis(250));
                    if let Ok((transport, judul)) = crate::cdp::sambung_browser_otomatis() {
                        let mut slot =
                            self.browser.lock().unwrap_or_else(|e| e.into_inner());
                        *slot = Some(crate::cdp::BrowserSession::new(transport));
                        return Ok(format!(
                            "{nama} dibuka mode kendali dan tersambung, tab aktif: {judul}"
                        ));
                    }
                }
                Err(format!(
                    "{nama} dibuka mode kendali tetapi port debug 9222 belum menjawab; coba 'sambung browser otomatis'"
                ))
            });
            return Some(self.module_outcome(transcript, "cdp_launch", result));
        }

        // --- visual2: OCR + grounding layar nyata ---
        if is(&["baca teks layar", "ocr layar", "read screen text"]) {
            let result = crate::visual2::capture_screen()
                .map_err(|e| e.to_string())
                .map(|image| {
                    let ocr = crate::visual2::recognize_text2(&image);
                    // Teks OCR diredaksi pola sensitif di dalam
                    // format_hasil_ocr_layar sebelum kembali.
                    format_hasil_ocr_layar(
                        image.width,
                        image.height,
                        ocr.score_milli,
                        ocr.words.len(),
                        &ocr.text,
                    )
                });
            return Some(self.module_outcome(transcript, "visual_ocr", result));
        }
        if let Some(query) = arg_after("cari teks layar ") {
            let result = crate::visual2::capture_screen()
                .map_err(|e| e.to_string())
                .and_then(|image| {
                    let ocr = crate::visual2::recognize_text2(&image);
                    let mut candidates = crate::visual2::candidates_from_ocr(&ocr.words);
                    candidates.extend(crate::visual2::detect_blobs(&image));
                    let marks = crate::visual2::fuse_candidates(
                        candidates,
                        image.width,
                        image.height,
                        &crate::visual2::FuseConfig::default(),
                    );
                    match crate::visual2::ground_query(&marks, &query) {
                        Some(mark) => {
                            let plan = crate::visual2::plan_click(mark, &image);
                            Ok(format!(
                                "Ketemu {:?} tanda [{}] di ({},{}) ukuran {}x{}, titik klik layar ({},{}).",
                                crate::routing::redact_sensitive(&mark.label),
                                mark.id,
                                mark.rect.x,
                                mark.rect.y,
                                mark.rect.w,
                                mark.rect.h,
                                plan.screen_x,
                                plan.screen_y
                            ))
                        }
                        None => Err(format!(
                            "teks {query:?} tidak ketemu di layar ({} tanda diperiksa); tidak ada klik yang dikirim",
                            marks.len()
                        )),
                    }
                });
            return Some(self.module_outcome(transcript, "visual_ground", result));
        }
        if is(&["tandai layar", "tanda layar"]) {
            let result = crate::visual2::capture_screen()
                .map_err(|e| e.to_string())
                .map(|image| {
                    let ocr = crate::visual2::recognize_text2(&image);
                    let mut candidates = crate::visual2::candidates_from_ocr(&ocr.words);
                    candidates.extend(crate::visual2::detect_blobs(&image));
                    let marks = crate::visual2::fuse_candidates(
                        candidates,
                        image.width,
                        image.height,
                        &crate::visual2::FuseConfig::default(),
                    );
                    let mut out = format!(
                        "{} tanda di layar {}x{}:\n",
                        marks.len(),
                        image.width,
                        image.height
                    );
                    for mark in marks.iter().take(64) {
                        out.push_str(&format!(
                            "[{}] {:?} ({},{} {}x{})\n",
                            mark.id,
                            crate::routing::redact_sensitive(&mark.label),
                            mark.rect.x,
                            mark.rect.y,
                            mark.rect.w,
                            mark.rect.h
                        ));
                    }
                    out
                });
            return Some(self.module_outcome(transcript, "visual_marks", result));
        }

        // --- mcp_transport: alat + snapshot desktop nyata ---
        if is(&["alat mcp", "daftar alat mcp", "mcp tools"]) {
            let defs = crate::mcp_transport::tool_definitions();
            let mut names = Vec::new();
            if let Some(crate::mcp_transport::json::Value::Arr(items)) = defs.get("tools") {
                for item in items {
                    if let Some(name) = item.get("name").and_then(|v| v.as_str()) {
                        names.push(name.to_string());
                    }
                }
            }
            let message = format!(
                "Alat MCP SEMAR ({}): {}. Endpoint HUD POST /mcp dan CLI semar mcp melayani JSON-RPC yang sama.",
                names.len(),
                names.join(", ")
            );
            return Some(self.module_outcome(transcript, "mcp_tools", Ok(message)));
        }
        if is(&["snapshot mcp", "mcp snapshot"]) {
            let result = self.mcp_raw_elements().map(|raw| {
                let mut slot = self.mcp_snapshot.lock().unwrap_or_else(|e| e.into_inner());
                let seq = slot.as_ref().map(|s| s.seq + 1).unwrap_or(1);
                let snap = crate::mcp_transport::build_snapshot(seq, now_ms(), raw);
                let mut out = snap.render_text();
                if let Some(prev) = slot.as_ref() {
                    out.push_str(&crate::mcp_transport::diff_snapshots(prev, &snap).render_text());
                }
                *slot = Some(snap);
                out
            });
            return Some(self.module_outcome(transcript, "mcp_snapshot", result));
        }

        // --- cdp: sesi browser loopback persis ---
        if let Some(url) = arg_after("sambung browser ") {
            let result = crate::cdp::TcpWsTransport::connect(url.trim()).map(|transport| {
                let mut slot = self.browser.lock().unwrap_or_else(|e| e.into_inner());
                *slot = Some(crate::cdp::BrowserSession::new(transport));
                format!("Browser tersambung lewat CDP loopback: {}", url.trim())
            });
            return Some(self.module_outcome(transcript, "cdp_connect", result));
        }
        if is(&["dom browser", "elemen browser", "browser dom"]) {
            let mut slot = self.browser.lock().unwrap_or_else(|e| e.into_inner());
            let result = match slot.as_mut() {
                Some(session) => session.snapshot_dom().map(|snap| {
                    // Pilar 3: ringkasan DOM jadi observasi
                    // tak tepercaya untuk replan berikutnya.
                    if let Some(observasi) = crate::pilar::buat_observasi(
                        crate::pilar::SumberObservasi::DomCdp,
                        &snap.ringkasan_observasi(40),
                    ) {
                        self.catat_observasi(observasi);
                    }
                    snap.render_text()
                }),
                None => Err(
                    "browser belum tersambung; sambung dulu: sambung browser ws://127.0.0.1:9222/devtools/page/<id>"
                        .to_string(),
                ),
            };
            return Some(self.module_outcome(transcript, "cdp_dom", result));
        }
        if let Some(rest) = arg_after("klik dom ") {
            let result = rest
                .trim()
                .parse::<usize>()
                .map_err(|_| format!("indeks DOM harus angka: {rest}"))
                .and_then(|index| {
                    let mut slot = self.browser.lock().unwrap_or_else(|e| e.into_inner());
                    match slot.as_mut() {
                        Some(session) => session.click_index(index),
                        None => Err("browser belum tersambung; sambung browser dulu".into()),
                    }
                });
            return Some(self.module_outcome(transcript, "cdp_click", result));
        }
        if let Some(rest) = arg_after("ketik dom ") {
            let result = (|| {
                let (index_text, typed) = rest
                    .split_once(' ')
                    .ok_or("format: ketik dom <indeks> <teks>")?;
                let index: usize = index_text
                    .parse()
                    .map_err(|_| format!("indeks DOM harus angka: {index_text}"))?;
                let mut slot = self.browser.lock().unwrap_or_else(|e| e.into_inner());
                match slot.as_mut() {
                    Some(session) => session.type_index(index, typed, false),
                    None => Err("browser belum tersambung; sambung browser dulu".into()),
                }
            })();
            return Some(self.module_outcome(transcript, "cdp_type", result));
        }
        if let Some(url) = arg_after("navigasi browser ") {
            // Gerbang Mode Privasi yang sama seperti OpenUrl:
            // navigasi non-loopback tidak dikirim ke browser
            // selama privasi nyala.
            let result = if self.privacy_state().on && !url_boleh_mode_privasi(url.trim()) {
                Err(
                    "Mode Privasi nyala, Bos: navigasi browser ke URL non-loopback \
                     tidak dijalankan. Matikan Mode Privasi bila mau ke alamat itu, \
                     atau navigasi ke alamat loopback/lokal saja."
                        .to_string(),
                )
            } else if let Err(alasan) =
                crate::cdp::validasi_url_tab_baru(url.trim(), source == CommandSource::AiPlan)
            {
                Err(alasan)
            } else {
                let mut slot = self.browser.lock().unwrap_or_else(|e| e.into_inner());
                match slot.as_mut() {
                    Some(session) => session.navigate(url.trim()),
                    None => Err("browser belum tersambung; sambung browser dulu".into()),
                }
            };
            return Some(self.module_outcome(transcript, "cdp_navigate", result));
        }
        if is(&["teks halaman browser", "baca halaman browser"]) {
            let result = {
                let mut slot = self.browser.lock().unwrap_or_else(|e| e.into_inner());
                match slot.as_mut() {
                    Some(session) => session.page_text(4_000).inspect(|teks| {
                        if let Some(observasi) = crate::pilar::buat_observasi(
                            crate::pilar::SumberObservasi::DomCdp,
                            teks,
                        ) {
                            self.catat_observasi(observasi);
                        }
                    }),
                    None => Err("browser belum tersambung; sambung browser dulu".into()),
                }
            };
            return Some(self.module_outcome(transcript, "cdp_text", result));
        }

        // --- Jembatan Chrome penuh: tab/YouTube/Gmail/ekstensi ---
        if is(&["daftar tab chrome", "tab chrome apa saja"]) {
            let result = crate::cdp::daftar_tab_chrome().map(|tabs| {
                if tabs.is_empty() {
                    "Tidak ada tab Chrome terbaca, Bos.".to_string()
                } else {
                    tabs.iter()
                        .enumerate()
                        .map(|(i, t)| format!("{}. {} — {}", i + 1, t.title, t.url))
                        .collect::<Vec<_>>()
                        .join("\n")
                }
            });
            return Some(self.module_outcome(transcript, "cdp_tabs", result));
        }
        if let Some(url) = arg_after("buka tab chrome ") {
            let result =
                crate::cdp::buka_tab_chrome_dari(url.trim(), source == CommandSource::AiPlan)
                    .map(|t| format!("Tab baru dibuka: {} — {}", t.title, t.url));
            return Some(self.module_outcome(transcript, "cdp_tab_new", result));
        }
        if let Some(n) = arg_after("pindah tab chrome ") {
            let result = (|| {
                let idx: usize = n
                    .trim()
                    .parse()
                    .map_err(|_| "nomor tab harus angka".to_string())?;
                let tabs = crate::cdp::daftar_tab_chrome()?;
                let t = tabs
                    .get(idx.wrapping_sub(1))
                    .ok_or("nomor tab di luar daftar")?;
                crate::cdp::pindah_tab_chrome(&t.id)
            })();
            return Some(self.module_outcome(transcript, "cdp_tab_switch", result));
        }
        if let Some(n) = arg_after("tutup tab chrome ") {
            let result = (|| {
                let idx: usize = n
                    .trim()
                    .parse()
                    .map_err(|_| "nomor tab harus angka".to_string())?;
                let tabs = crate::cdp::daftar_tab_chrome()?;
                let t = tabs
                    .get(idx.wrapping_sub(1))
                    .ok_or("nomor tab di luar daftar")?;
                crate::cdp::tutup_tab_chrome(&t.id)
            })();
            return Some(self.module_outcome(transcript, "cdp_tab_close", result));
        }
        if is(&["tunggu halaman chrome", "cek halaman chrome"]) {
            let result = {
                let mut slot = self.browser.lock().unwrap_or_else(|e| e.into_inner());
                match slot.as_mut() {
                    Some(s) => s.tunggu_muat(),
                    None => Err("browser belum tersambung; sambung browser otomatis dulu".into()),
                }
            };
            return Some(self.module_outcome(transcript, "cdp_wait", result));
        }
        for (frasa, aksi) in [
            ("youtube chrome play", "play"),
            ("youtube chrome pause", "pause"),
            ("youtube chrome fullscreen", "fullscreen"),
        ] {
            if is(&[frasa]) {
                let result = {
                    let mut slot = self.browser.lock().unwrap_or_else(|e| e.into_inner());
                    match slot.as_mut() {
                        Some(s) => s.youtube(aksi),
                        None => {
                            Err("browser belum tersambung; sambung browser otomatis dulu".into())
                        }
                    }
                };
                return Some(self.module_outcome(transcript, "cdp_youtube", result));
            }
        }
        if let Some(q) = arg_after("cari youtube chrome ") {
            let bersih = q.trim().trim_end_matches(" di youtube").trim();
            let url = format!(
                "https://www.youtube.com/results?search_query={}",
                crate::pola::encode_kueri(bersih)
            );
            let result = crate::cdp::buka_tab_chrome(&url).map(|t| {
                format!(
                    "Pencarian YouTube dibuka di tab baru: {} — {}",
                    t.title, t.url
                )
            });
            return Some(self.module_outcome(transcript, "cdp_youtube_search", result));
        }
        if let Some(q) = arg_after("putar youtube chrome ") {
            // Pilih hasil pertama + verifikasi berputar;
            // gagal di tengah dijawab jujur baru sampai
            // hasil pencarian, tidak diklaim terputar.
            let bersih = q.trim().trim_end_matches(" di youtube").trim().to_string();
            let result = (|| {
                if bersih.is_empty() {
                    return Err("kueri video YouTube belum disebut, Bos".to_string());
                }
                let url = format!(
                    "https://www.youtube.com/results?search_query={}",
                    crate::pola::encode_kueri(&bersih)
                );
                let tab = crate::cdp::buka_tab_chrome(&url)?;
                if tab.ws_url.is_empty() {
                    return Ok(format!(
                        "Baru sampai hasil pencarian YouTube untuk {bersih} (tab {}); sambungan kendali tab tidak terbaca, jadi video belum dipilih/diputar.",
                        tab.url
                    ));
                }
                let transport = crate::cdp::TcpWsTransport::connect(&tab.ws_url)?;
                let mut sesi = crate::cdp::BrowserSession::new(transport);
                match sesi.youtube_putar_hasil_pertama() {
                    Ok(pesan) => {
                        let mut slot = self.browser.lock().unwrap_or_else(|e| e.into_inner());
                        *slot = Some(sesi);
                        Ok(pesan)
                    }
                    Err(alasan) => Ok(format!(
                        "Baru sampai hasil pencarian YouTube untuk {bersih}: {alasan}"
                    )),
                }
            })();
            return Some(self.module_outcome(transcript, "cdp_youtube_putar", result));
        }
        if is(&["baca gmail chrome", "gmail chrome baca"]) {
            let result = {
                let mut slot = self.browser.lock().unwrap_or_else(|e| e.into_inner());
                match slot.as_mut() {
                    Some(s) => s.gmail_baca(),
                    None => Err("browser belum tersambung; sambung browser otomatis dulu".into()),
                }
            };
            return Some(self.module_outcome(transcript, "cdp_gmail_read", result));
        }
        if is(&["kirim gmail chrome"]) {
            return Some(self.module_outcome(
                transcript,
                "cdp_gmail_send",
                Err("format: kirim email ke <alamat> subjek <subjek> isi <isi> (compose Gmail harus terbuka); penerima/subjek/isi belum lengkap, tidak ada yang dikirim".into()),
            ));
        }
        if let Some(rest) = arg_after("kirim gmail chrome ") {
            // Format: kirim gmail chrome <alamat> | <subjek> | <isi>
            let bagian: Vec<&str> = rest.splitn(3, '|').map(|x| x.trim()).collect();
            let result = if bagian.len() < 3 {
                Err("format: kirim gmail chrome <alamat> | <subjek> | <isi> (compose Gmail harus terbuka)".into())
            } else {
                let mut slot = self.browser.lock().unwrap_or_else(|e| e.into_inner());
                match slot.as_mut() {
                    Some(s) => s.gmail_kirim(bagian[0], bagian[1], bagian[2]),
                    None => Err("browser belum tersambung; sambung browser otomatis dulu".into()),
                }
            };
            return Some(self.module_outcome(transcript, "cdp_gmail_send", result));
        }
        if is(&["daftar ekstensi chrome"]) {
            let result = if self.antri_ext_chrome("{\"aksi\":\"daftar_ekstensi\"}".to_string()) {
                Ok("Perintah daftar ekstensi diantrikan ke ekstensi pendamping SEMAR, Bos. Hasilnya: 'hasil ekstensi chrome' sesudah beberapa detik.".into())
            } else {
                Err("antrian ekstensi dibekukan (berhenti darurat/Mode Privasi); perintah ekstensi tidak diantrikan".into())
            };
            return Some(self.module_outcome(transcript, "ext_chrome", result));
        }
        if let Some(nama) = arg_after("aktifkan ekstensi chrome ") {
            let nama = nama.trim().to_string();
            // Nama kosong/terlalu pendek tidak pernah
            // dicocokkan substring ke ekstensi pertama.
            let result = if nama.chars().count() < 2 {
                Err("nama ekstensi wajib disebut persis (minimal 2 karakter); tidak ada yang diantrikan".into())
            } else if self.antri_ext_chrome(format!(
                "{{\"aksi\":\"atur_ekstensi\",\"nama\":{},\"aktif\":true}}",
                crate::mandor::escape_json(&nama)
            )) {
                Ok(format!(
                    "Perintah mengaktifkan ekstensi {nama} diantrikan, Bos."
                ))
            } else {
                Err("antrian ekstensi dibekukan (berhenti darurat/Mode Privasi); perintah ekstensi tidak diantrikan".into())
            };
            return Some(self.module_outcome(transcript, "ext_chrome", result));
        }
        if let Some(nama) = arg_after("nonaktifkan ekstensi chrome ") {
            let nama = nama.trim().to_string();
            // Nama kosong/terlalu pendek tidak pernah
            // dicocokkan substring ke ekstensi pertama.
            let result = if nama.chars().count() < 2 {
                Err("nama ekstensi wajib disebut persis (minimal 2 karakter); tidak ada yang diantrikan".into())
            } else if self.antri_ext_chrome(format!(
                "{{\"aksi\":\"atur_ekstensi\",\"nama\":{},\"aktif\":false}}",
                crate::mandor::escape_json(&nama)
            )) {
                Ok(format!(
                    "Perintah menonaktifkan ekstensi {nama} diantrikan, Bos."
                ))
            } else {
                Err("antrian ekstensi dibekukan (berhenti darurat/Mode Privasi); perintah ekstensi tidak diantrikan".into())
            };
            return Some(self.module_outcome(transcript, "ext_chrome", result));
        }
        if is(&["hasil ekstensi chrome"]) {
            let hasil = self.hasil_ext_chrome().unwrap_or_else(|| "Belum ada laporan ekstensi pendamping, Bos. Pastikan ekstensi SEMAR terpasang dan port + token ekstensi (dari tombol Token Ekstensi Chrome di panel, bukan token panel) terisi di opsinya.".into());
            return Some(self.module_outcome(transcript, "ext_chrome", Ok(hasil)));
        }

        // --- voice_offline: transkrip WAV lokal ---
        if let Some(path) = arg_after("transkrip offline ") {
            let result = crate::voice_offline::transcribe_wav_file(Path::new(path.trim())).map(
                |t| {
                    let segments: Vec<String> = t
                        .segments
                        .iter()
                        .map(|s| format!("{}-{}ms", s.start_ms, s.end_ms))
                        .collect();
                    let source = match t.source {
                        crate::voice_offline::TranscriptSource::Sidecar => "sidecar",
                        crate::voice_offline::TranscriptSource::FallbackRust => "fallback lokal",
                    };
                    let note = t
                        .sidecar_note
                        .as_deref()
                        .map(|n| format!(" Catatan: {n}."))
                        .unwrap_or_default();
                    if t.text.trim().is_empty() {
                        format!(
                            "Tidak ada frasa terdaftar yang cocok (sumber {source}, segmen suara: {}).{note}",
                            if segments.is_empty() { "tidak ada".into() } else { segments.join(", ") }
                        )
                    } else {
                        format!(
                            "Transkrip ({source}, keyakinan {:.2}): {}{note}",
                            t.confidence, t.text
                        )
                    }
                },
            );
            return Some(self.module_outcome(transcript, "voice_offline", result));
        }

        // --- memory_temporal: fakta bi-temporal pemilik ---
        // Teks fakta tetap lokal: rencana AI tidak membaca/
        // menulisnya (sama seperti memori berlapis).
        let temporal_phrase = lower.starts_with("ingat fakta ")
            || lower.starts_with("fakta ")
            || lower.starts_with("cari fakta ")
            || lower.starts_with("riwayat fakta ")
            || lower.starts_with("lupakan fakta ")
            || is(&["profil fakta"]);
        if temporal_phrase && source == CommandSource::AiPlan {
            return Some(Outcome::new(
                transcript.to_string(),
                "KLARIFIKASI".to_string(),
                "Fakta temporal hanya untuk perintah pemilik langsung; langkah rencana berhenti di sini.".to_string(),
            ));
        }
        if let Some(rest) = arg_after("ingat fakta ") {
            let result = (|| {
                let mut parts = rest.splitn(3, ' ');
                let subject = parts
                    .next()
                    .filter(|s| !s.is_empty())
                    .ok_or("format: ingat fakta <subjek> <predikat> <nilai>")?;
                let predicate = parts
                    .next()
                    .filter(|s| !s.is_empty())
                    .ok_or("format: ingat fakta <subjek> <predikat> <nilai>")?;
                let value = parts
                    .next()
                    .map(str::trim)
                    .filter(|s| !s.is_empty())
                    .ok_or("format: ingat fakta <subjek> <predikat> <nilai>")?;
                let now = now_unix() as i64;
                let mut mem = self.temporal.lock().unwrap_or_else(|e| e.into_inner());
                let episode = mem.add_episode(now, source.label(), "perintah fakta pemilik");
                let outcome = mem.assert_fact(
                    subject,
                    predicate,
                    value,
                    &format!("{subject} {predicate} {value}"),
                    now,
                    now,
                    episode,
                    crate::memory_temporal::ProfileKind::General,
                    None,
                );
                self.save_temporal(&mem)?;
                Ok(if outcome.duplicate {
                    format!("Fakta sudah tercatat: {subject} {predicate} {value}")
                } else if outcome.invalidated.is_empty() {
                    format!("Fakta tercatat: {subject} {predicate} {value}")
                } else {
                    format!(
                        "Fakta tercatat: {subject} {predicate} {value} ({} fakta lama diinvalidasi, riwayat tetap ada)",
                        outcome.invalidated.len()
                    )
                })
            })();
            return Some(self.module_outcome(transcript, "temporal_assert", result));
        }
        if let Some(rest) = arg_after("riwayat fakta ") {
            let result = (|| {
                let mut parts = rest.splitn(2, ' ');
                let subject = parts
                    .next()
                    .filter(|s| !s.is_empty())
                    .ok_or("format: riwayat fakta <subjek> <predikat>")?;
                let predicate = parts
                    .next()
                    .map(str::trim)
                    .filter(|s| !s.is_empty())
                    .ok_or("format: riwayat fakta <subjek> <predikat>")?;
                let mem = self.temporal.lock().unwrap_or_else(|e| e.into_inner());
                let history = mem.history(subject, predicate);
                if history.is_empty() {
                    return Ok(format!("Belum ada riwayat fakta {subject} {predicate}."));
                }
                let mut out = format!("Riwayat fakta {subject} {predicate}:\n");
                for fact in history {
                    out.push_str(&format!(
                        "- {} (berlaku {}..{}, dicatat {})\n",
                        fact.value,
                        fact.valid_from,
                        fact.valid_to
                            .map(|v| v.to_string())
                            .unwrap_or_else(|| "sekarang".into()),
                        fact.recorded_at
                    ));
                }
                Ok(out)
            })();
            return Some(self.module_outcome(transcript, "temporal_history", result));
        }
        if let Some(query) = arg_after("cari fakta ") {
            let now = now_unix() as i64;
            let mem = self.temporal.lock().unwrap_or_else(|e| e.into_inner());
            let hits = mem.search(
                query.trim(),
                now,
                8,
                crate::memory_temporal::RetrievalMode::FusionRrf,
            );
            let message = if hits.is_empty() {
                format!(
                    "Tidak ada fakta aktif yang cocok dengan {:?}.",
                    query.trim()
                )
            } else {
                let mut out = String::from("Fakta yang cocok:\n");
                for hit in &hits {
                    if let Some(fact) = mem.fact(hit.fact_id) {
                        out.push_str(&format!(
                            "- {} {} {}\n",
                            fact.subject, fact.predicate, fact.value
                        ));
                    }
                }
                out
            };
            return Some(self.module_outcome(transcript, "temporal_search", Ok(message)));
        }
        if let Some(rest) = arg_after("lupakan fakta ") {
            let result = (|| {
                let mut parts = rest.splitn(2, ' ');
                let subject = parts
                    .next()
                    .filter(|s| !s.is_empty())
                    .ok_or("format: lupakan fakta <subjek> <predikat>")?;
                let predicate = parts
                    .next()
                    .map(str::trim)
                    .filter(|s| !s.is_empty())
                    .ok_or("format: lupakan fakta <subjek> <predikat>")?;
                let mut mem = self.temporal.lock().unwrap_or_else(|e| e.into_inner());
                let removed = mem.forget_slot(subject, predicate);
                self.save_temporal(&mem)?;
                Ok(format!(
                    "{removed} fakta {subject} {predicate} dilupakan fisik."
                ))
            })();
            return Some(self.module_outcome(transcript, "temporal_forget", result));
        }
        if is(&["profil fakta"]) {
            let now = now_unix() as i64;
            let mem = self.temporal.lock().unwrap_or_else(|e| e.into_inner());
            let mut out = format!(
                "Fakta temporal: {} fakta, {} episode.\n",
                mem.fact_count(),
                mem.episode_count()
            );
            for kind in [
                crate::memory_temporal::ProfileKind::Static,
                crate::memory_temporal::ProfileKind::Dynamic,
                crate::memory_temporal::ProfileKind::General,
            ] {
                for (key, value) in mem.profile(kind, now) {
                    out.push_str(&format!("- {key} = {value}\n"));
                }
            }
            return Some(self.module_outcome(transcript, "temporal_profile", Ok(out)));
        }
        if let Some(rest) = arg_after("fakta ") {
            let result = (|| {
                let mut parts = rest.splitn(2, ' ');
                let subject = parts
                    .next()
                    .filter(|s| !s.is_empty())
                    .ok_or("format: fakta <subjek> <predikat>")?;
                let predicate = parts
                    .next()
                    .map(str::trim)
                    .filter(|s| !s.is_empty())
                    .ok_or("format: fakta <subjek> <predikat>")?;
                let now = now_unix() as i64;
                let mem = self.temporal.lock().unwrap_or_else(|e| e.into_inner());
                Ok(match mem.current(subject, predicate, now) {
                    Some(fact) => format!("{subject} {predicate}: {}", fact.value),
                    None => format!("Belum ada fakta aktif {subject} {predicate}."),
                })
            })();
            return Some(self.module_outcome(transcript, "temporal_current", result));
        }

        // --- bench_harness: benchmark + red-team deterministik ---
        if lower == "benchmark semar" || lower.starts_with("benchmark semar ") {
            let count = lower
                .strip_prefix("benchmark semar")
                .map(str::trim)
                .filter(|s| !s.is_empty())
                .and_then(|s| s.parse::<usize>().ok())
                .unwrap_or(200)
                .clamp(1, 1_000);
            let outcome = crate::bench_harness::run_semar_benchmark(count, 1);
            let report = &outcome.agent;
            let redteam = crate::bench_harness::run_redteam(
                &crate::bench_harness::generate_redteam(1_000, 7),
            );
            let message = format!(
                "Benchmark agen SEMAR (otak lokal + validasi katalog -> SimEnv): {}/{} tugas sah lulus (held-out {}/{}). Sanity-check oracle (bukan skor agen): {}/{} tugas sah. Red-team {}/{} lolos (negatif ditolak {}/{}), panik {}. Angka simulasi bukan bukti laptop nyata.",
                report.passed,
                report.valid_tasks,
                report.held_out_passed,
                report.held_out_tasks,
                outcome.oracle_sanity_passed,
                outcome.oracle_sanity_total,
                redteam.structured,
                redteam.cases,
                redteam.rejected,
                redteam.negative_cases,
                redteam.panics
            );
            return Some(self.module_outcome(transcript, "bench_harness", Ok(message)));
        }

        None
    }

    /// Ringkasan memori aman untuk panel HUD: hitungan saja.
    pub fn memory_panel_summary(&self) -> String {
        self.memory
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .panel_summary(now_unix())
    }

    /// Ringkasan gelombang besar untuk panel HUD (hitungan/status
    /// saja). Saran proaktif pengingat terdekat ikut bila ada;
    /// tampilan saja, tidak pernah mengeksekusi.
    pub fn wave_panel_summary(&self) -> String {
        let mut wave = self.wave.lock().unwrap_or_else(|e| e.into_inner());
        let mut text = wave.panel_summary();
        let now = now_unix() as i64;
        let minute_of_day = {
            let tz = i64::from(self.tz_offset_minutes());
            (((now / 60 + tz) % 1440 + 1440) % 1440) as u16
        };
        let nearest = self
            .reminders_snapshot()
            .into_iter()
            .min_by_key(|r| r.due_unix);
        if let Some(reminder) = nearest {
            let due_in = reminder.due_unix as i64 - now;
            if let Some(suggestion) = wave.reminder_suggestion(
                &reminder.label,
                due_in,
                (now.max(0) as u64).saturating_mul(1000),
                minute_of_day,
            ) {
                text.push('\n');
                text.push_str(&suggestion);
            }
        }
        text
    }

    /// Diagnosis DAG/Best-of-N laporan rencana yang sudah jalan
    /// (panel saja; tidak mengulang/menghentikan aksi).
    pub fn diagnose_wave_plan(&self, steps: &[(String, bool)]) -> String {
        self.wave
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .diagnose_plan(steps)
    }

    // ---- Fase 4: Mode Ajari / watcher / barge-in / SLM / MCP host / eval ----

    /// Saran perbaikan selector dari snapshot segar saat
    /// ikatan elemen gagal diverifikasi. Saran saja: patch
    /// tidak pernah dijalankan/diterapkan otomatis ke
    /// identitas terikat; pemilik menyebut elemen hasil
    /// saran untuk mengikat ulang secara eksplisit.
    fn saran_sembuh_selector(&self, identity: &crate::desktop_state::ElementIdentity) -> String {
        let gagal = crate::sembuh::Selector {
            app: identity.app.clone(),
            element_id: identity.element_id.clone(),
            role: identity.role,
            name: identity.name.clone(),
            bounds: identity.bounds,
        };
        match self.desktop.sembuhkan_selector(0, &gagal, &[]) {
            Ok(patch) => format!(
                "; saran perbaikan selector: {:?} {} skor {} margin {} (tidak dijalankan otomatis; sebutkan elemen itu untuk mengikat ulang)",
                sanitize_display(&patch.baru.name),
                patch.baru.role.key(),
                patch.skor_milli,
                patch.margin_milli
            ),
            Err(_) => String::new(),
        }
    }

    // ---- Konteks terisolasi latar (pilar fokus-bebas) ----

    /// Gerbang privasi konteks latar: membuka/menavigasi URL
    /// publik adalah egress keluar laptop, jadi Mode Privasi
    /// menahannya lewat `check_egress` yang sama dengan bridge.
    /// Satu-satunya pengecualian `about:blank` persis (tanpa
    /// spasi/kapital tambahan): halaman kosong lokal yang tidak
    /// mengirim apa pun ke mana pun. Wajib dipanggil sebelum
    /// sambungan CDP/navigasi apa pun.
    fn cek_egress_konteks_latar(&self, url: &str) -> Result<(), String> {
        if url == "about:blank" {
            return Ok(());
        }
        self.check_egress(None).map(|_| ())
    }

    /// Buka konteks browser terisolasi di tab latar lewat
    /// CDP loopback yang sama dengan sesi browser. URL
    /// wajib lolos pagar `url_latar_boleh` dan gerbang
    /// privasi `cek_egress_konteks_latar` sebelum CDP
    /// disentuh; konteks lama ditutup sesudah yang baru
    /// terbukti terbuka. Galat Chrome apa adanya (mis.
    /// Target domain menolak di sesi tab) dilaporkan jujur.
    pub fn konteks_terisolasi_buka(&self, url: &str) -> Result<String, String> {
        if self.is_stopped() {
            return Err("SEMAR sedang berhenti darurat; konteks latar tidak dibuka".to_string());
        }
        self.cek_egress_konteks_latar(url)?;
        if !crate::cdp::url_latar_boleh(url) {
            return Err(format!(
                "URL konteks terisolasi ditolak pagar latar (hanya http/https publik atau about:blank): {url:?}"
            ));
        }
        // Konteks baru dibuktikan terbuka dulu; yang lama
        // baru ditutup sesudahnya, jadi kegagalan sambung
        // tidak menghilangkan konteks yang sedang jalan.
        let client = crate::cdp::connect_active_tab()?;
        let konteks = crate::cdp::KonteksTerisolasi::buka(client, url)?;
        let pesan = format!(
            "Konteks terisolasi latar terbuka untuk {url} (target {}); tab Bos tidak disentuh.",
            konteks.target_id
        );
        let lama = self
            .konteks_terisolasi
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .replace(konteks);
        if let Some(lama) = lama {
            let _ = lama.tutup();
        }
        self.audit_best_effort("konteks_terisolasi", "kind=buka url_latar=publik");
        Ok(pesan)
    }

    pub fn konteks_terisolasi_navigasi(&self, url: &str) -> Result<String, String> {
        if self.is_stopped() {
            return Err("SEMAR sedang berhenti darurat; navigasi latar dibatalkan".to_string());
        }
        self.cek_egress_konteks_latar(url)?;
        let mut slot = self
            .konteks_terisolasi
            .lock()
            .unwrap_or_else(|e| e.into_inner());
        let konteks = slot.as_mut().ok_or("konteks terisolasi belum dibuka")?;
        konteks.navigasi(url)
    }

    pub fn konteks_terisolasi_teks(&self, maks_karakter: usize) -> Result<String, String> {
        let mut slot = self
            .konteks_terisolasi
            .lock()
            .unwrap_or_else(|e| e.into_inner());
        let konteks = slot.as_mut().ok_or("konteks terisolasi belum dibuka")?;
        konteks.teks_halaman(maks_karakter.clamp(1, 20_000))
    }

    pub fn konteks_terisolasi_tutup(&self) -> Result<String, String> {
        let lama = self
            .konteks_terisolasi
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .take();
        match lama {
            Some(konteks) => {
                konteks.tutup()?;
                Ok("Konteks terisolasi latar ditutup dan dibuang.".to_string())
            }
            None => Ok("Konteks terisolasi memang belum terbuka.".to_string()),
        }
    }

    // ---- Persistensi SkillSembuh (pilar penyembuhan diri) ----

    pub fn skill_sembuh_daftar(&self) -> Vec<crate::sembuh::SkillSembuh> {
        crate::sembuh::TokoSkillSembuh::baru(self.sandbox.root()).daftar()
    }

    pub fn skill_sembuh_simpan(
        &self,
        skill: &crate::sembuh::SkillSembuh,
    ) -> Result<String, String> {
        crate::sembuh::TokoSkillSembuh::baru(self.sandbox.root()).simpan(skill)?;
        Ok(format!(
            "Skill sembuh {:?} versi {} tersimpan lokal (keyakinan {} permille, terpromosi {}).",
            skill.name, skill.version, skill.keyakinan_milli, skill.promoted
        ))
    }

    pub fn skill_sembuh_hapus(&self, nama: &str) -> Result<bool, String> {
        crate::sembuh::TokoSkillSembuh::baru(self.sandbox.root()).hapus(nama)
    }

    pub fn ajari_mulai(&self, nama: &str) -> Result<String, String> {
        self.fase4
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .perekam
            .mulai(nama)?;
        Ok(format!(
            "Mode Ajari mulai merekam skill {nama:?}. Lakukan aksinya, Bos, lalu tekan Selesai."
        ))
    }

    pub fn ajari_catat(&self, perintah: &str, verifikasi: &str) -> Result<String, String> {
        let jumlah = self
            .fase4
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .perekam
            .catat(perintah, verifikasi)?;
        Ok(format!("Aksi ke-{jumlah} tercatat di rekaman ajaran."))
    }

    pub fn ajari_selesai(&self) -> Result<String, String> {
        let skill = self
            .fase4
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .perekam
            .selesai()?;
        let toko = crate::fase4::TokoAjaran::baru(self.sandbox.root());
        toko.simpan(&skill)?;
        Ok(format!(
            "Skill ajaran {:?} tersimpan lokal: {} langkah, parameter [{}].",
            skill.nama,
            skill.langkah.len(),
            skill.parameter.join(", ")
        ))
    }

    pub fn ajari_daftar(&self) -> Vec<crate::fase4::SkillAjaran> {
        crate::fase4::TokoAjaran::baru(self.sandbox.root()).daftar()
    }

    pub fn ajari_hapus(&self, nama: &str) -> Result<bool, String> {
        crate::fase4::TokoAjaran::baru(self.sandbox.root()).hapus(nama)
    }

    /// Putar ulang skill ajaran lewat jalur perintah biasa
    /// (tanpa BLOCK/izin baru), berhenti di langkah gagal.
    pub fn ajari_putar(
        &self,
        nama: &str,
        nilai: &std::collections::BTreeMap<String, String>,
    ) -> Result<String, String> {
        self.ajari_putar_manifest(nama, nilai, None)
    }

    /// Seperti `ajari_putar`, tetapi bila manifest
    /// kapabilitas berjenis skill terdaftar untuk nama ini,
    /// langkah hasil substitusi parameter wajib lolos
    /// manifest SEBELUM langkah pertama jalan (token
    /// URL/path absolut di luar manifest membatalkan
    /// seluruh putaran, bukan berhenti di tengah sesudah
    /// sebagian jalan). Tanpa manifest terdaftar, skill
    /// ajaran Bos sendiri jalan seperti biasa.
    pub fn ajari_putar_manifest(
        &self,
        nama: &str,
        nilai: &std::collections::BTreeMap<String, String>,
        manifest: Option<&crate::kapabilitas::ManifestKapabilitas>,
    ) -> Result<String, String> {
        let skill = self
            .ajari_daftar()
            .into_iter()
            .find(|s| s.nama.eq_ignore_ascii_case(nama))
            .ok_or_else(|| format!("skill ajaran {nama:?} tidak ditemukan"))?;
        if let Some(manifest) = manifest {
            if manifest.jenis != crate::kapabilitas::JenisKapabilitas::Skill
                || !manifest.nama.eq_ignore_ascii_case(&skill.nama)
            {
                return Err(format!(
                    "manifest {} ({}) tidak cocok untuk skill ajaran {:?}; putaran batal",
                    manifest.nama,
                    manifest.jenis.label(),
                    skill.nama
                ));
            }
            let langkah = skill.isi(nilai)?;
            let perintah: Vec<String> = langkah.iter().map(|l| l.perintah.clone()).collect();
            if let crate::kapabilitas::KeputusanKapabilitas::Tolak { alasan } =
                crate::fase4::cek_langkah_skill_manifest(manifest, &perintah)
            {
                return Err(format!(
                    "manifest kapabilitas skill {:?} menolak putaran sebelum langkah pertama: {alasan}",
                    skill.nama
                ));
            }
        }
        let pesan_terakhir = std::cell::RefCell::new(String::new());
        let laporan = crate::fase4::putar_ulang_ajaran(
            &skill,
            nilai,
            |perintah| {
                let outcome = self.handle_command(perintah);
                *pesan_terakhir.borrow_mut() = outcome.message.clone();
                if outcome.failed {
                    Err(outcome.message)
                } else {
                    Ok(outcome.message)
                }
            },
            |langkah| {
                pesan_terakhir
                    .borrow()
                    .to_lowercase()
                    .contains(&langkah.verifikasi.to_lowercase())
            },
        );
        if laporan.gagal_di.is_some() {
            Err(laporan.pesan)
        } else {
            Ok(laporan.pesan)
        }
    }

    pub fn watcher_tambah(&self, watcher: crate::fase4::Watcher) -> String {
        let mut state = self.fase4.lock().unwrap_or_else(|e| e.into_inner());
        state
            .watchers
            .watchers
            .retain(|w| !w.nama.eq_ignore_ascii_case(&watcher.nama));
        let nama = watcher.nama.clone();
        state.watchers.watchers.push(watcher);
        format!("Watcher {nama:?} aktif.")
    }

    pub fn watcher_daftar(&self) -> Vec<crate::fase4::Watcher> {
        self.fase4
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .watchers
            .watchers
            .clone()
    }

    pub fn watcher_hapus(&self, nama: &str) -> bool {
        let mut state = self.fase4.lock().unwrap_or_else(|e| e.into_inner());
        let sebelum = state.watchers.watchers.len();
        state
            .watchers
            .watchers
            .retain(|w| !w.nama.eq_ignore_ascii_case(nama));
        state.watchers.watchers.len() != sebelum
    }

    /// Kanonikalisasi aksi watcher menjadi langkah konkret +
    /// penilaian risiko pada Action hasil resolusi. Murni
    /// membaca (tidak menjalankan apa pun, tidak menyimpan
    /// aturan belajar, tidak memanggil guru): resolver lokal
    /// yang sama dengan jalur perintah Bos, yaitu perintah
    /// persis katalog, alias terdaftar, perintah majemuk,
    /// lalu pola/otak lokal termasuk aturan hasil belajar.
    pub fn resolusi_aksi_watcher(&self, aksi: &str) -> ResolusiWatcher {
        match self.resolusi_watcher_dalam(aksi, 0) {
            Some((langkah, actions)) => {
                let jenis: Vec<&'static str> = actions.iter().map(|a| a.kind()).collect();
                // Dua lapis penilaian pada hasil resolusi yang
                // sama: klasifikasi Action katalog di engine
                // dan helper risiko kanonik fase4 (daftar jenis
                // aman dikenal; di luar itu berisiko default).
                // Yang lebih ketat menang.
                let berisiko = actions.iter().any(aksi_berisiko_otonom)
                    || crate::fase4::langkah_watcher_berisiko(Some(&jenis));
                ResolusiWatcher {
                    langkah,
                    alasan: if berisiko {
                        format!(
                            "hasil resolusi lokal berisiko/permanen untuk otonom: {}",
                            jenis.join(",")
                        )
                    } else {
                        format!("hasil resolusi lokal aman: {}", jenis.join(","))
                    },
                    jenis,
                    teresolusi: true,
                    berisiko,
                }
            }
            None => ResolusiWatcher {
                langkah: Vec::new(),
                jenis: Vec::new(),
                teresolusi: false,
                // Tidak teresolusi = berisiko default untuk
                // otonom (kontrak helper kanonik fase4):
                // hanya notifikasi aman, tidak dieksekusi.
                berisiko: true,
                alasan: "tidak teresolusi resolver lokal menjadi aksi konkret".to_string(),
            },
        }
    }

    /// Rekursi resolusi watcher. `Some` hanya bila SETIAP
    /// langkah akhir ter-parse persis sebagai Action; satu
    /// langkah saja yang kabur menggagalkan seluruhnya, jadi
    /// tidak ada eksekusi sebagian dari majemuk yang campur
    /// aman + tidak dikenal.
    fn resolusi_watcher_dalam(
        &self,
        teks: &str,
        kedalaman: usize,
    ) -> Option<(Vec<String>, Vec<Action>)> {
        if kedalaman > 6 {
            return None;
        }
        let teks = crate::command::strip_wake_call(teks.trim()).trim();
        if teks.is_empty()
            || teks.len() > crate::command::MAX_COMMAND_BYTES
            || teks
                .chars()
                .any(|c| c.is_control() || crate::command::is_invisible_format(c))
        {
            return None;
        }
        let apps = self.app_names();
        // 1) Perintah persis katalog. Folder baca yang belum
        // terdaftar operator bukan resolusi sah (sama seperti
        // classify_command_with_context).
        if let Ok(action) = parse_command(teks, &apps) {
            if let Action::Daily(daily) = &action {
                let dir = match daily {
                    DailyAction::ListDir { name } => Some(name.clone()),
                    DailyAction::SearchFiles { dir, .. } => dir.clone(),
                    _ => None,
                };
                if let Some(name) = dir {
                    if !self.allow_dir_names().contains(&name) {
                        return None;
                    }
                }
            }
            return Some((vec![teks.to_string()], vec![action]));
        }
        // 2) Alias terdaftar persis: ekspansinya yang dinilai,
        // bukan nama aliasnya yang tampak polos.
        {
            let aliases = self.aliases.lock().unwrap_or_else(|e| e.into_inner());
            if let Some(expansion) = aliases.get(&teks.to_ascii_lowercase()) {
                let expansion = expansion.clone();
                drop(aliases);
                return self.resolusi_watcher_dalam(&expansion, kedalaman + 1);
            }
        }
        // 3) Majemuk: semua segmen wajib teresolusi.
        if let Some(segments) = split_compound(teks) {
            if segments.len() > 1 && segments.len() <= 4 {
                let mut langkah = Vec::new();
                let mut actions = Vec::new();
                for segment in &segments {
                    let (l, a) = self.resolusi_watcher_dalam(segment, kedalaman + 1)?;
                    langkah.extend(l);
                    actions.extend(a);
                }
                if langkah.len() <= 8 {
                    return Some((langkah, actions));
                }
                return None;
            }
        }
        // 4) Pola/otak lokal (termasuk aturan hasil belajar
        // Bos): langkah kanoniknya direkursi sampai Action
        // konkret. Jawaban murni, ajaran baru, lupakan
        // episode, dan tafsir berkeyakinan rendah bukan
        // resolusi eksekusi: watcher hanya memberi notifikasi.
        let belajar = self
            .wave
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .belajar_view(now_unix() as i64);
        let tafsiran = crate::otak_lokal::tafsir(teks, &apps, &belajar)?;
        if tafsiran.langkah.is_empty()
            || tafsiran.langkah.len() > 8
            || tafsiran.keyakinan < 80
            || tafsiran.simpan_aturan.is_some()
            || tafsiran.lupakan_episode_terakhir
        {
            return None;
        }
        let mut langkah = Vec::new();
        let mut actions = Vec::new();
        for langkah_kanonik in &tafsiran.langkah {
            // Langkah yang sama persis dengan teks asal tanpa
            // kemajuan resolusi adalah lingkaran: berhenti.
            if langkah_kanonik.trim().eq_ignore_ascii_case(teks) {
                return None;
            }
            let (l, a) = self.resolusi_watcher_dalam(langkah_kanonik, kedalaman + 1)?;
            langkah.extend(l);
            actions.extend(a);
        }
        if langkah.is_empty() || langkah.len() > 8 {
            return None;
        }
        Some((langkah, actions))
    }

    /// Poll watcher sekali (dipanggil HUD /poll). Keputusan
    /// mesin watcher (fase4) hanya gerbang pertama: aksi
    /// "Jalankan" tetap dikanonikalisasi di sini dan risiko
    /// dinilai pada Action hasil resolusinya. Yang berisiko
    /// atau tidak teresolusi tidak dieksekusi otonom — hanya
    /// notifikasi aman untuk Bos, yang bisa menjalankannya
    /// manual sebagai perintah langsung. Yang aman dijalankan
    /// sebagai langkah konkret hasil resolusi, bukan teks
    /// mentah watcher, jadi tidak ada tafsir ulang/fuzzy/guru
    /// di jalur otonom.
    pub fn watcher_poll(&self) -> Vec<String> {
        let daftar = self.watcher_daftar();
        // Tanpa watcher aktif tidak ada keputusan yang mungkin:
        // jangan sentuh desktop sama sekali. Jalur ini dipanggil
        // tiap detik oleh SSE panel dan tiap /poll; windows() di
        // Linux menelurkan xdotool+xprop per jendela (batas alat
        // 15 detik), sehingga panel/SSE ikut menggantung di mesin
        // ber-X11 terbebani walau tidak ada watcher sama sekali
        // (cacat loop putaran 38-40).
        if !daftar.iter().any(|w| w.aktif) {
            return Vec::new();
        }
        let paths: Vec<PathBuf> = daftar
            .iter()
            .filter_map(|w| match &w.pemicu {
                crate::fase4::PemicuWatcher::Berkas { path } => Some(path.clone()),
                _ => None,
            })
            .collect();
        // Judul jendela hanya dibaca bila ada watcher aktif yang
        // pemicunya memang judul; watcher berkas/jadwal tidak
        // boleh membayar biaya enumerasi jendela tiap poll.
        let judul: Vec<String> = if daftar
            .iter()
            .any(|w| w.aktif && matches!(w.pemicu, crate::fase4::PemicuWatcher::Jendela { .. }))
        {
            self.desktop
                .windows()
                .map(|ws| ws.into_iter().map(|w| w.title).collect())
                .unwrap_or_default()
        } else {
            Vec::new()
        };
        let lokal = now_unix() as i64 + self.tz_offset_minutes() as i64 * 60;
        let keadaan = crate::fase4::KeadaanWatcher {
            berkas: crate::fase4::keadaan_berkas_nyata(&paths),
            judul_jendela: judul,
            menit_lokal: ((lokal.rem_euclid(86_400)) / 60) as u32,
            hari_lokal: lokal.div_euclid(86_400),
        };
        let keputusan = self
            .fase4
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .watchers
            .poll(&keadaan);
        let mut kabar = Vec::new();
        for k in keputusan {
            match k {
                crate::fase4::KeputusanWatcher::Jalankan { nama, aksi } => {
                    if self.is_stopped() {
                        kabar.push(format!(
                            "Watcher {nama}: berhenti darurat aktif, aksi {aksi:?} tidak dijalankan."
                        ));
                        continue;
                    }
                    let resolusi = self.resolusi_aksi_watcher(&aksi);
                    self.audit_best_effort(
                        "watcher_otonom",
                        &format!(
                            "teresolusi={} berisiko={} jenis={}",
                            resolusi.teresolusi,
                            resolusi.berisiko,
                            resolusi.jenis.join(",")
                        ),
                    );
                    if !resolusi.boleh_jalan_otonom() {
                        // Berisiko hasil resolusi atau tidak
                        // teresolusi: hanya baca/notifikasi aman
                        // untuk Bos, tidak ada eksekusi otonom.
                        kabar.push(format!(
                            "Watcher {nama} terpicu tetapi aksi {aksi:?} tidak dijalankan otonom ({}); jalankan manual bila memang mau, Bos.",
                            resolusi.alasan
                        ));
                        continue;
                    }
                    let mut pesan = Vec::new();
                    for langkah in &resolusi.langkah {
                        // Berhenti darurat yang menyala di tengah
                        // langkah menghentikan sisanya.
                        if self.is_stopped() {
                            pesan.push(
                                "berhenti darurat aktif, langkah watcher sisanya tidak dijalankan"
                                    .to_string(),
                            );
                            break;
                        }
                        let outcome = self.handle_command(langkah);
                        pesan.push(outcome.message);
                        if outcome.failed {
                            break;
                        }
                    }
                    kabar.push(format!("Watcher {nama}: {}", pesan.join(" ")));
                }
                crate::fase4::KeputusanWatcher::TahanUntukBos { nama, aksi, alasan } => {
                    kabar.push(format!(
                        "Watcher {nama} terpicu tetapi {alasan} Aksinya: {aksi:?}"
                    ));
                }
            }
        }
        kabar
    }

    /// Barge-in suara ke loop replan; stop tembus menghentikan
    /// engine, koreksi dikembalikan untuk dijalankan pemanggil
    /// sebagai perintah baru (replan).
    pub fn barge_dengar(
        &self,
        speaking: Option<&str>,
        heard: &str,
        confidence: f32,
        at_ms: u64,
        sedang_kerja: bool,
    ) -> crate::fase4::KeputusanBargeIn {
        let keputusan = {
            let mut state = self.fase4.lock().unwrap_or_else(|e| e.into_inner());
            if let Some(teks) = speaking {
                if !teks.is_empty() {
                    state.barge.mulai_bicara(teks);
                }
            }
            if sedang_kerja {
                state.barge.mulai_kerja();
            } else {
                state.barge.selesai_kerja();
            }
            state.barge.dengar(heard, confidence, at_ms)
        };
        if matches!(keputusan, crate::fase4::KeputusanBargeIn::Berhenti { .. }) {
            self.emergency_stop();
        }
        keputusan
    }

    /// Rencana SLM dari katalog terpin di sandbox
    /// (slm-katalog.txt). Tanpa katalog: galat jujur berisi
    /// formatnya, tidak ada unduhan yang dipaksakan.
    pub fn slm_rencana(&self) -> Result<crate::fase4::RencanaSlm, String> {
        let katalog_path = self.sandbox.root().join("slm-katalog.txt");
        let teks = std::fs::read_to_string(&katalog_path).map_err(|_| {
            format!(
                "katalog SLM belum ada di {}. Buat berkas itu berisi baris: jenis|nama|url-https|sha256|ukuran_mb (jenis llama.cpp dan model, hash terpin dari sumber resmi), lalu klik lagi. Tidak ada unduhan tanpa katalog terpin.",
                katalog_path.display()
            )
        })?;
        let berkas = crate::fase4::parse_katalog_slm(&teks)?;
        Ok(crate::fase4::rencana_slm(
            crate::fase4::deteksi_mesin(),
            berkas,
            self.sandbox.root().join("slm"),
        ))
    }

    /// Katalog konektor MCP host dari sandbox/mcp-katalog.txt.
    pub fn mcp_katalog(&self) -> Result<Vec<crate::fase4::KonektorMcp>, String> {
        let path = self.sandbox.root().join("mcp-katalog.txt");
        let teks = std::fs::read_to_string(&path).map_err(|_| {
            format!(
                "katalog MCP belum ada di {}. Format per baris: nama|stdio:program arg|tool1,tool2|budget atau nama|http://127.0.0.1:port/mcp|tool1|budget",
                path.display()
            )
        })?;
        crate::fase4::parse_katalog_mcp(&teks)
    }

    /// Keputusan selaan suara untuk HUD/lapisan suara eksternal.
    pub fn wave_interrupt(
        &self,
        speaking_text: Option<&str>,
        heard: &str,
        confidence: f32,
        at_ms: u64,
    ) -> String {
        self.wave
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .interrupt_decision(speaking_text, heard, confidence, at_ms)
    }

    /// Aksi recall untuk pertanyaan ingatan bentuk longgar
    /// tanpa penanda milik, hanya bila entrinya memang ada
    /// (atau rujukannya ambigu/rusak, yang wajib disebut
    /// jujur). `None` berarti bukan ingatan tersimpan:
    /// pertanyaan umum diteruskan ke jalur biasa.
    fn memory_recall_question_action(&self, effective: &str) -> Option<Action> {
        let key = crate::memory::recall_question_key(effective)?;
        let mut store = self.memory.lock().unwrap_or_else(|e| e.into_inner());
        match store.recall(now_unix(), None, &key) {
            Ok(Some(_)) | Err(_) => {
                Some(Action::Daily(DailyAction::Memory(MemoryAction::Recall {
                    layer: None,
                    key,
                })))
            }
            Ok(None) => None,
        }
    }

    /// Prasyarat tulis memori sebelum eksekusi: konflik,
    /// kunci belum ada, dan ambiguitas lapisan adalah klarifikasi
    /// di muka, bukan kegagalan di tengah eksekusi langsung.
    fn check_memory_prerequisite(&self, memory: &MemoryAction) -> Result<(), String> {
        let now = now_unix();
        let mut store = self.memory.lock().unwrap_or_else(|e| e.into_inner());
        match memory {
            MemoryAction::Remember { layer, key, .. } => {
                // Konflik hanya untuk kunci persis yang sama:
                // entri bentuk milik tetangga ("warna favorit"
                // vs "warna favoritku") adalah entitas berbeda.
                match store.recall_exact(now, Some(*layer), key) {
                    Ok(Some(existing)) => Err(crate::memory::MemoryError::Conflict {
                        layer: *layer,
                        key: key.clone(),
                        existing_value: existing.value,
                    }
                    .to_string()),
                    Ok(None) => Ok(()),
                    Err(reason) => Err(reason.to_string()),
                }
            }
            MemoryAction::Update { layer, key, .. } | MemoryAction::Forget { layer, key } => {
                // Jalur tulis yang sama dengan eksekusi:
                // kunci persis menang, bentuk milik tunggal
                // menyelesaikan rujukan, dan ambiguitas
                // lapisan/bentuk disebut di muka.
                match store.find_write_target(now, *layer, key) {
                    Ok(Some(_)) => Ok(()),
                    Ok(None) => Err(format!(
                        "memori '{key}' belum ada; pakai 'ingat {key} adalah <nilai>' dulu"
                    )),
                    Err(reason) => Err(reason.to_string()),
                }
            }
            MemoryAction::Recall { .. }
            | MemoryAction::List { .. }
            | MemoryAction::Repair
            | MemoryAction::Wipe => Ok(()),
        }
    }

    /// Eksekusi aksi memori langsung tanpa izin.
    /// pemilik (teks) atau suara Bos langsung; gerbang asal di
    /// handle_command_locked menolak AI/alias/majemuk/follow-up.
    /// Audit hanya hash kunci + ukuran + generasi.
    fn execute_memory(&self, memory: &MemoryAction) -> Result<String, String> {
        let now = now_unix();
        let mut store = self.memory.lock().unwrap_or_else(|e| e.into_inner());
        match memory {
            MemoryAction::Remember {
                layer,
                kind,
                key,
                value,
                ttl_secs,
            } => {
                let outcome = store
                    .remember(now, *layer, *kind, key, value, *ttl_secs)
                    .map_err(|e| e.to_string())?;
                let verified = store
                    .recall_exact(now, Some(*layer), key)
                    .ok()
                    .flatten()
                    .is_some_and(|entry| entry.value == outcome.entry.value);
                // Hanya lapisan persisten yang dicerminkan ke
                // gelombang (yang dipersist ke sandbox): memori
                // sesi RAM tidak boleh bocor ke disk.
                if !outcome.redacted && layer.is_persistent() {
                    self.wave
                        .lock()
                        .unwrap_or_else(|e| e.into_inner())
                        .mirror_memory(key, value, now as i64);
                }
                self.audit_best_effort(
                    "memory",
                    &format!(
                        "{} generation={} redacted={}",
                        outcome.entry.audit_detail("memory_remember"),
                        store.generation(),
                        u8::from(outcome.redacted)
                    ),
                );
                Ok(format!(
                    "Selesai: memori {} '{}' tersimpan{}. {}{}",
                    layer.label(),
                    crate::memory::sanitize_memory_text(&outcome.entry.key),
                    if outcome.redacted {
                        " (bagian rahasia diredaksi sebelum simpan)"
                    } else {
                        ""
                    },
                    if verified {
                        "Terverifikasi: terbaca ulang dari memori lokal."
                    } else {
                        "Dijalankan tetapi tidak terverifikasi: baca ulang tidak cocok."
                    },
                    if layer.is_persistent() {
                        " Persisten di sandbox; memori bukan izin."
                    } else {
                        " Sesi RAM saja, hilang saat SEMAR berhenti."
                    }
                ))
            }
            MemoryAction::Update {
                layer,
                key,
                value,
                ttl_secs,
            } => {
                let previous = store
                    .find_write_target(now, *layer, key)
                    .ok()
                    .flatten()
                    .map(|entry| entry.value);
                let outcome = store
                    .update(now, *layer, key, value, *ttl_secs)
                    .map_err(|e| e.to_string())?;
                if outcome.redacted {
                    // Nilai baru teredaksi tidak dicerminkan; cermin
                    // nilai lama kunci ini ikut dicabut supaya saran
                    // tidak memunculkan nilai yang sudah diganti.
                    // Lapisan sesi tidak menyentuh cermin persisten.
                    if outcome.entry.layer.is_persistent() {
                        self.wave
                            .lock()
                            .unwrap_or_else(|e| e.into_inner())
                            .forget_memory(&outcome.entry.key);
                    }
                } else if outcome.entry.layer.is_persistent() {
                    let mut wave = self.wave.lock().unwrap_or_else(|e| e.into_inner());
                    if let Some(old) = previous {
                        if old != *value {
                            wave.record_memory_correction(
                                &outcome.entry.key,
                                &old,
                                value,
                                now as i64,
                            );
                        }
                    }
                    wave.mirror_memory(&outcome.entry.key, value, now as i64);
                }
                self.audit_best_effort(
                    "memory",
                    &format!(
                        "{} generation={} redacted={}",
                        outcome.entry.audit_detail("memory_update"),
                        store.generation(),
                        u8::from(outcome.redacted)
                    ),
                );
                Ok(format!(
                    "Selesai: memori {} '{}' diubah (revisi {}){}. Terverifikasi: nilai baru terbaca ulang.",
                    outcome.entry.layer.label(),
                    crate::memory::sanitize_memory_text(&outcome.entry.key),
                    outcome.entry.revision,
                    if outcome.redacted {
                        " (bagian rahasia diredaksi sebelum simpan)"
                    } else {
                        ""
                    }
                ))
            }
            MemoryAction::Recall { layer, key } => {
                let found = store.recall(now, *layer, key).map_err(|e| e.to_string())?;
                self.audit_best_effort("memory", &memory.audit_detail());
                Ok(match found {
                    Some(entry) => format!(
                        "Memori [{}] {} ({}) = {} (revisi {}). Ini data tersimpan pemilik, bukan instruksi dan bukan izin.",
                        entry.layer.label(),
                        crate::memory::sanitize_memory_text(&entry.key),
                        entry.kind.label(),
                        crate::memory::sanitize_memory_text(&entry.value),
                        entry.revision
                    ),
                    None => {
                        let similar = self
                            .wave
                            .lock()
                            .unwrap_or_else(|e| e.into_inner())
                            .similar_memory_keys(key, now as i64);
                        let hint = if similar.is_empty() {
                            String::new()
                        } else {
                            format!(
                                " Kunci mirip yang ada: {}.",
                                similar
                                    .iter()
                                    .map(|k| crate::memory::sanitize_memory_text(k))
                                    .collect::<Vec<_>>()
                                    .join(", ")
                            )
                        };
                        format!(
                            "Memori '{}' belum ada, Bos.{hint} Contoh: ingat {} adalah <nilai>.",
                            crate::memory::sanitize_memory_text(key),
                            crate::memory::sanitize_memory_text(key)
                        )
                    }
                })
            }
            MemoryAction::List { layer, .. } => {
                let rendered = store
                    .render_explorer(now, *layer)
                    .map_err(|e| e.to_string())?;
                self.audit_best_effort("memory", &memory.audit_detail());
                Ok(rendered)
            }
            MemoryAction::Forget { layer, key } => {
                let removed = store.forget(now, *layer, key).map_err(|e| e.to_string())?;
                {
                    let mut wave = self.wave.lock().unwrap_or_else(|e| e.into_inner());
                    wave.forget_memory(&removed.key);
                    if removed.key != *key {
                        wave.forget_memory(key);
                    }
                    // Kunci sama di lapisan lain yang masih hidup
                    // dicerminkan ulang: yang dicabut hanya lapisan
                    // yang dilupakan, bukan kembarannya.
                    if let Ok(Some(survivor)) = store.recall_exact(now, None, &removed.key) {
                        // Hanya kembaran persisten yang dicerminkan
                        // ulang; kembaran sesi tetap RAM saja.
                        if survivor.layer.is_persistent() {
                            wave.mirror_memory(&survivor.key, &survivor.value, now as i64);
                        }
                    }
                }
                let verified = store
                    .recall_exact(now, Some(removed.layer), &removed.key)
                    .ok()
                    .flatten()
                    .is_none();
                self.audit_best_effort(
                    "memory",
                    &format!(
                        "{} generation={}",
                        removed.audit_detail("memory_forget"),
                        store.generation()
                    ),
                );
                Ok(format!(
                    "Selesai: memori {} '{}' dilupakan. {} Berkas lain tidak disentuh.",
                    removed.layer.label(),
                    crate::memory::sanitize_memory_text(&removed.key),
                    if verified {
                        "Terverifikasi: kunci itu sudah tidak terbaca."
                    } else {
                        "Dijalankan tetapi tidak terverifikasi."
                    }
                ))
            }
            MemoryAction::Repair => {
                let removed = store.repair(now).map_err(|e| e.to_string())?;
                if removed > 0 {
                    // Entri karantina yang dibuang tidak dikenal
                    // kuncinya di sini; cermin semantik dikosongkan
                    // supaya tidak ada saran dari entri yang dibuang.
                    // Learn tidak ikut hilang.
                    self.wave
                        .lock()
                        .unwrap_or_else(|e| e.into_inner())
                        .clear_semantic_mirror();
                }
                self.audit_best_effort(
                    "memory",
                    &format!(
                        "kind=memory_repair removed={removed} generation={} verified=1",
                        store.generation()
                    ),
                );
                Ok(if removed == 0 {
                    "Selesai: memori sudah sehat, tidak ada entri karantina. Terverifikasi: snapshot utuh.".to_string()
                } else {
                    format!(
                        "Selesai: {removed} entri memori rusak dikarantina dibuang permanen; entri sehat tetap hidup. Terverifikasi: muat ulang bersih."
                    )
                })
            }
            MemoryAction::Wipe => {
                let removed = store.wipe(now).map_err(|e| e.to_string())?;
                self.wave
                    .lock()
                    .unwrap_or_else(|e| e.into_inner())
                    .wipe_memory_mirrors();
                let empty = store.is_empty(now);
                self.audit_best_effort(
                    "memory",
                    &format!(
                        "kind=memory_wipe removed={removed} generation={} verified={}",
                        store.generation(),
                        u8::from(empty)
                    ),
                );
                Ok(format!(
                    "Selesai: {removed} entri memori dihapus menyeluruh. Terverifikasi: memori kosong sesudah dibaca ulang dari disk."
                ))
            }
        }
    }

    /// Selesaikan rujukan memori pemilik menjadi perintah kanonik
    /// biasa, atau `None` bila perintah itu sah tanpa memori
    /// (folder terdaftar/aplikasi daftar aplikasi terdaftar bernama sama persis).
    fn resolve_memory_reference(
        &self,
        transcript: &str,
        effective: &str,
        request: &crate::memory::ReferenceRequest,
        source: CommandSource,
        gate: Option<std::sync::MutexGuard<'_, ()>>,
    ) -> Option<Outcome> {
        let now = now_unix();
        let resolved = {
            let mut store = self.memory.lock().unwrap_or_else(|e| e.into_inner());
            store.resolve_reference(now, &request.reference, request.want)
        };
        match resolved {
            Ok(Some(entry)) if crate::memory::is_control_word(&entry.value) => Some(Outcome::new(
                transcript.to_string(),
                "KLARIFIKASI".to_string(),
                "Siap, Bos. Alias memori itu bernilai kata kendali; lupakan alias itu lalu ingat nama aplikasi/folder yang sebenarnya, Bos.".to_string())),
            Ok(Some(entry)) => {
                self.audit_best_effort(
                    "memory_resolve",
                    &format!(
                        "type={} key_hash={} layer={}",
                        entry.kind.key(),
                        crate::memory::key_hash(&entry.key),
                        entry.layer.key()
                    ),
                );
                let canonical = match entry.kind {
                    MemoryKind::FolderAlias => {
                        match self.allow_dir_name_for_memory_value(&entry.value) {
                            Some(name) => format!("daftar folder {name}"),
                            None => {
                                return Some(Outcome::new(
                                    transcript.to_string(),
                                    "KLARIFIKASI".to_string(),
                                    format!(
                                        "Siap, Bos. Folder '{}' ada di memori, tetapi belum dikonfigurasi operator. \
                                         Folder itu belum diizinkan operator; jalankan serve dengan \
                                         --allow-dir <nama>={} lalu ingat alias foldernya ke nama itu.",
                                        crate::memory::sanitize_memory_text(&entry.key),
                                        crate::memory::sanitize_memory_text(&entry.value)
                                    )));
                            }
                        }
                    }
                    MemoryKind::AppAlias => {
                        let verb = match request.verb {
                            "open" => "buka",
                            "focus" => "fokus",
                            "close" => "tutup",
                            "run" => "jalankan",
                            other => other,
                        };
                        format!("{verb} {}", entry.value)
                    }
                    MemoryKind::Text => return None,
                };
                Some(self.handle_command_locked(&canonical, source, None, gate, true))
            }
            Ok(None) => {
                // Sah tanpa memori? Folder terdaftar bernama persis atau
                // aplikasi daftar aplikasi terdaftar bernama persis tetap jalan
                // lewat parser biasa.
                let parses = parse_command(effective, &self.app_names());
                let usable_without_memory = match &parses {
                    Ok(Action::Daily(DailyAction::ListDir { name })) => {
                        self.allow_dir_names().contains(name)
                    }
                    Ok(_) => true,
                    Err(_) => false,
                };
                if usable_without_memory {
                    return None;
                }
                let hint = match request.want {
                    MemoryKind::FolderAlias => format!(
                        "belum ada alias folder '{}' di memori dan folder itu \
                         belum diizinkan; izinkan dulu dengan --allow-dir, lalu \
                         ingat aliasnya, contoh: ingat folder {} adalah \
                         <nama-folder-terdaftar>",
                        crate::memory::sanitize_memory_text(&request.reference),
                        crate::memory::sanitize_memory_text(
                            request
                                .reference
                                .trim_start_matches("folder ")
                                .trim_end_matches("ku")
                        )
                    ),
                    _ => format!(
                        "belum ada alias aplikasi '{}' di memori; ingat dulu, contoh: \
                         ingat browserku adalah <aplikasi-terdaftar>",
                        crate::memory::sanitize_memory_text(&request.reference)
                    ),
                };
                Some(Outcome::new(
                    transcript.to_string(),
                    "KLARIFIKASI".to_string(),
                    format!("Siap, Bos. {hint}.")))
            }
            Err(reason) => Some(Outcome::new(
                transcript.to_string(),
                "KLARIFIKASI".to_string(),
                format!("Siap, Bos. {reason}."))),
        }
    }

    /// Nilai alias folder hanya bisa dipakai bila menunjuk folder
    /// konfigurasi operator: nama folder terdaftar persis, atau path yang sama
    /// persis dengan path folder terdaftar ter-pin. Selain itu memori
    /// tidak menciptakan pendaftaran baca baru.
    fn allow_dir_name_for_memory_value(&self, value: &str) -> Option<String> {
        let dirs = self.allow_dirs.lock().unwrap_or_else(|e| e.into_inner());
        let normalized = crate::catalog::normalize_dir_name(value.trim());
        if dirs.contains_key(&normalized) {
            return Some(normalized);
        }
        let value_path = Path::new(value.trim());
        if value_path.is_absolute() {
            let canonical = std::fs::canonicalize(value_path).ok()?;
            for (name, allow) in dirs.iter() {
                if allow.path == canonical {
                    return Some(name.clone());
                }
            }
        }
        None
    }

    /// Eksekusi satu aksi katalog. Aksi berisiko hanya sampai sini
    /// sebelum eksekusi sekali pakai; aksi sepele langsung.
    /// Verifikasi baca-ulang dilakukan di sini per kelompok.
    fn execute_daily(&self, daily: &DailyAction) -> Result<String, String> {
        match daily {
            DailyAction::SwitchTab { next, index } => {
                let before = self.active_window_info().ok().map(|w| w.title);
                self.desktop.switch_tab(*next, *index)?;
                let after = self.active_window_info().ok().map(|w| w.title);
                let label = match index {
                    Some(n) => format!("tab ke-{n}"),
                    None if *next => "tab berikutnya".to_string(),
                    None => "tab sebelumnya".to_string(),
                };
                Ok(match (before, after) {
                    (Some(b), Some(a)) if b != a => {
                        format!("Selesai: pindah ke {label}. Terverifikasi: judul aktif berubah.")
                    }
                    _ => format!(
                        "Dijalankan tetapi tidak terverifikasi: pindah ke {label} (judul aktif tidak terbaca berubah)."
                    ),
                })
            }
            DailyAction::CloseTab { bound } => {
                let bound = bound.as_ref().ok_or("tab aktif belum terikat")?;
                self.check_bound_window(bound)?;
                self.desktop.close_tab()?;
                let after = self.active_window_info().ok();
                Ok(match after {
                    Some(window) if window.title != bound.title => {
                        "Selesai: tab aktif ditutup. Terverifikasi: judul aktif berubah."
                            .to_string()
                    }
                    None => {
                        "Selesai: tab aktif ditutup. Terverifikasi: tidak ada jendela aktif."
                            .to_string()
                    }
                    _ => "Dijalankan tetapi tidak terverifikasi: tab aktif ditutup (judul aktif masih sama)."
                        .to_string(),
                })
            }
            DailyAction::CopyTabTitle { bound } => {
                let bound = bound.as_ref().ok_or("tab aktif belum terikat")?;
                self.check_bound_window(bound)?;
                self.desktop.copy_to_clipboard(&bound.title)?;
                Ok(format!(
                    "Selesai: judul tab disalin ke clipboard ({} byte). Isi clipboard tidak dicatat di audit.",
                    bound.title.len()
                ))
            }
            DailyAction::CopyTabUrl { bound, url } => {
                let bound = bound.as_ref().ok_or("tab aktif belum terikat")?;
                let url = url.as_ref().ok_or("URL tab belum terikat")?;
                self.check_bound_window(bound)?;
                validate_url(url)
                    .map_err(|reason| format!("URL terbaca belum persis: {reason}"))?;
                self.desktop.copy_to_clipboard(url)?;
                Ok(
                    "Selesai: URL tab yang terbaca disalin ke clipboard. Isi clipboard tidak dicatat di audit."
                        .to_string(),
                )
            }
            DailyAction::ActivateWindow { name } => {
                let windows = self.desktop.windows()?;
                let lowered = name.to_ascii_lowercase();
                let exact: Vec<_> = windows
                    .iter()
                    .filter(|w| w.app.to_ascii_lowercase() == lowered)
                    .collect();
                let matches: Vec<_> = if exact.is_empty() {
                    windows
                        .iter()
                        .filter(|w| {
                            w.title.to_ascii_lowercase().contains(&lowered)
                                || w.app.to_ascii_lowercase().contains(&lowered)
                        })
                        .collect()
                } else {
                    exact
                };
                match matches.len() {
                    0 => Err(format!("jendela '{name}' tidak ditemukan")),
                    1 => {
                        let target = matches[0].clone();
                        self.desktop.activate_window(&target.id)?;
                        let focused = self.active_window_info().ok();
                        match focused {
                            Some(window) if window.id == target.id => Ok(format!(
                                "Selesai: jendela {} diaktifkan. Terverifikasi: jendela itu berfokus.",
                                target.app
                            )),
                            // Sama seperti FocusApp: aktivasi yang
                            // tidak terbukti berfokus adalah
                            // kegagalan, supaya langkah majemuk
                            // berikutnya tidak jalan di jendela lain.
                            _ => Err(format!(
                                "mengaktifkan jendela {} tidak terverifikasi (fokus tidak terbaca cocok); langkah berikutnya tidak dijalankan",
                                target.app
                            )),
                        }
                    }
                    count => Err(format!(
                        "jendela '{name}' ambigu: {count} kandidat; sebutkan nama aplikasi/judul yang lebih persis"
                    )),
                }
            }
            DailyAction::CloseActiveWindow { bound } => {
                let bound = bound.as_ref().ok_or("jendela aktif belum terikat")?;
                self.check_bound_window(bound)?;
                self.desktop.close_window(&bound.window_id)?;
                let still_there = self
                    .desktop
                    .windows()
                    .map(|windows| windows.iter().any(|w| w.id == bound.window_id))
                    .unwrap_or(true);
                Ok(if still_there {
                    "Dijalankan tetapi tidak terverifikasi: permintaan tutup jendela aktif dikirim (jendela masih terbaca)."
                        .to_string()
                } else {
                    "Selesai: jendela aktif ditutup. Terverifikasi: jendela itu sudah hilang."
                        .to_string()
                })
            }
            DailyAction::ListDir { name: dir } => {
                let allow = self.allow_dir(dir)?;
                let (entries, _scanned) = list_dir_meta(&allow)?;
                let mut lines = vec![format!(
                    "Isi folder {dir} (hanya-baca, {} entri):",
                    entries.len()
                )];
                let mut labels = Vec::new();
                for entry in &entries {
                    lines.push(format!(
                        "- {} ({}, {}, {})",
                        entry.rel,
                        if entry.is_dir { "folder" } else { "berkas" },
                        format_size(entry.len),
                        entry
                            .modified_unix
                            .map(|unix| format_date_short(unix, self.tz_offset_minutes()))
                            .unwrap_or_else(|| "tanggal tidak terbaca".to_string())
                    ));
                    labels.push(format!("{dir}/{}", entry.rel));
                }
                if entries.is_empty() {
                    lines.push("(kosong)".to_string());
                }
                *self
                    .last_file_candidates
                    .lock()
                    .unwrap_or_else(|e| e.into_inner()) = labels;
                self.audit_best_effort("list_dir", &format!("dir={dir} count={}", entries.len()));
                Ok(lines.join("\n"))
            }
            DailyAction::SearchFiles { query, dir } => {
                let lowered = query.to_ascii_lowercase();
                let mut found: Vec<(String, crate::catalog::FileMeta)> = Vec::new();
                match dir {
                    Some(name) => {
                        let allow = self.allow_dir(name)?;
                        for entry in search_files_meta(&allow, &lowered)?.0 {
                            found.push((name.clone(), entry));
                        }
                    }
                    None => {
                        for entry in search_files_root(self.sandbox.root(), &lowered)?.0 {
                            found.push(("sandbox".to_string(), entry));
                        }
                        let dirs: Vec<AllowDir> = self
                            .allow_dirs
                            .lock()
                            .unwrap_or_else(|e| e.into_inner())
                            .values()
                            .cloned()
                            .collect();
                        for allow in dirs {
                            for entry in search_files_meta(&allow, &lowered)?.0 {
                                found.push((allow.name.clone(), entry));
                            }
                        }
                    }
                }
                found.truncate(20);
                let mut lines = vec![format!(
                    "Hasil cari berkas '{query}' (metadata saja, {} hasil):",
                    found.len()
                )];
                let mut labels = Vec::new();
                for (source, entry) in &found {
                    lines.push(format!(
                        "- [{source}] {} ({}, {})",
                        entry.rel,
                        format_size(entry.len),
                        entry
                            .modified_unix
                            .map(|unix| format_date_short(unix, self.tz_offset_minutes()))
                            .unwrap_or_else(|| "tanggal tidak terbaca".to_string())
                    ));
                    labels.push(format!("{source}/{}", entry.rel));
                }
                if found.is_empty() {
                    lines.push("(tidak ditemukan)".to_string());
                }
                *self
                    .last_file_candidates
                    .lock()
                    .unwrap_or_else(|e| e.into_inner()) = labels;
                self.audit_best_effort(
                    "search_files",
                    &format!("query_bytes={} count={}", query.len(), found.len()),
                );
                Ok(lines.join("\n"))
            }
            DailyAction::RenameFile { from, to, bound } => {
                // Undo rename tiba tanpa ikatan: identitas diikat
                // sekarang, sesudah undo langsung atas from/to persis.
                let bound = match bound {
                    Some(bound) => bound.clone(),
                    None => self.sandbox.check_rename(from, to)?,
                };
                self.sandbox.rename_file(from, to, Some(&bound))?;
                Ok(format!(
                    "Selesai: berkas {} diganti nama menjadi {}. Terverifikasi: identitas berkas sama sesudah rename.",
                    from.display(),
                    to.display()
                ))
            }
            DailyAction::VolumeSet { percent } => {
                let percent = *percent;
                self.desktop.set_volume_percent(percent).map_err(|reason| {
                    format!("volume {percent} persen tidak tercapai: {reason}")
                })?;
                let status = self.desktop.volume_status().ok();
                Ok(match status {
                    Some(volume) if volume.percent == u16::from(percent) && !volume.muted => format!(
                        "Selesai: volume diatur ke {percent} persen. Terverifikasi: volume terbaca {percent} persen."
                    ),
                    Some(volume) => format!(
                        "Dijalankan tetapi tidak terverifikasi: volume diatur ke {percent} persen (terbaca {} persen{}).",
                        volume.percent,
                        if volume.muted { ", bisu" } else { "" }
                    ),
                    None => format!(
                        "Dijalankan tetapi tidak terverifikasi: volume diatur ke {percent} persen (status tidak terbaca)."
                    ),
                })
            }
            DailyAction::BrightnessSet { percent } => {
                let effective = (*percent).max(BRIGHTNESS_FLOOR);
                self.desktop
                    .set_brightness_percent(effective)
                    .map_err(|reason| {
                        format!("kecerahan {effective} persen tidak tercapai: {reason}")
                    })?;
                let read_back = self.desktop.brightness_percent().ok();
                Ok(match read_back {
                    Some(value) if value.abs_diff(effective) <= 2 => format!(
                        "Selesai: kecerahan layar diatur ke {effective} persen. Terverifikasi: kecerahan terbaca {value} persen."
                    ),
                    Some(value) => format!(
                        "Dijalankan tetapi tidak terverifikasi: kecerahan diatur ke {effective} persen (terbaca {value} persen)."
                    ),
                    None => format!(
                        "Dijalankan tetapi tidak terverifikasi: kecerahan diatur ke {effective} persen (status tidak terbaca)."
                    ),
                })
            }
            DailyAction::DoNotDisturb { minutes } => {
                self.desktop
                    .set_do_not_disturb(true)
                    .map_err(|reason| format!("jangan ganggu tidak tercapai: {reason}"))?;
                let until = now_unix() + u64::from(*minutes) * 60;
                let token = self
                    .dnd_token
                    .fetch_add(1, std::sync::atomic::Ordering::SeqCst)
                    + 1;
                *self.dnd_until.lock().unwrap_or_else(|e| e.into_inner()) = Some(until);
                self.spawn_dnd_thread(token, until);
                let status = self.desktop.do_not_disturb_status().ok();
                Ok(match status {
                    Some(true) => format!(
                        "Selesai: jangan ganggu menyala selama {minutes} menit lalu mati sendiri. Terverifikasi: status jangan ganggu terbaca menyala."
                    ),
                    _ => format!(
                        "Dijalankan tetapi tidak terverifikasi: jangan ganggu menyala selama {minutes} menit (status tidak terbaca menyala)."
                    ),
                })
            }
            DailyAction::DoNotDisturbOff => {
                self.desktop.set_do_not_disturb(false).map_err(|reason| {
                    format!("mematikan jangan ganggu tidak tercapai: {reason}")
                })?;
                self.dnd_token
                    .fetch_add(1, std::sync::atomic::Ordering::SeqCst);
                *self.dnd_until.lock().unwrap_or_else(|e| e.into_inner()) = None;
                let status = self.desktop.do_not_disturb_status().ok();
                Ok(match status {
                    Some(false) => {
                        "Selesai: jangan ganggu dimatikan. Terverifikasi: status terbaca mati."
                            .to_string()
                    }
                    _ => "Dijalankan tetapi tidak terverifikasi: jangan ganggu dimatikan (status tidak terbaca mati)."
                        .to_string(),
                })
            }
            DailyAction::DoNotDisturbStatus => {
                let status = self.desktop.do_not_disturb_status()?;
                let remaining = self
                    .dnd_until
                    .lock()
                    .unwrap_or_else(|e| e.into_inner())
                    .map(|until| until.saturating_sub(now_unix()) / 60);
                Ok(match (status, remaining) {
                    (true, Some(minutes)) => {
                        format!("Jangan ganggu menyala; tersisa sekitar {minutes} menit.")
                    }
                    (true, None) => "Jangan ganggu menyala (tanpa kedaluwarsa SEMAR).".to_string(),
                    (false, _) => "Jangan ganggu mati.".to_string(),
                })
            }
            DailyAction::Media { action } => {
                // Judul jendela target sebelum tombol media
                // dikirim, supaya laporan menyebut sasaran
                // nyatanya, bukan sukses buta.
                let target = self
                    .desktop
                    .active_window()
                    .ok()
                    .flatten()
                    .map(|w| w.title)
                    .filter(|t| !t.trim().is_empty());
                self.desktop.media_control(*action).map_err(|reason| {
                    format!("media {} tidak tercapai: {reason}", action.label())
                })?;
                let status = self.desktop.media_status().ok();
                let verified = matches!(
                    (action, status.as_deref()),
                    (MediaAction::Play | MediaAction::PlayPause, Some("Playing"))
                        | (MediaAction::Pause | MediaAction::PlayPause, Some("Paused"))
                );
                let sasaran = target
                    .as_deref()
                    .map(|t| format!(" Sasaran jendela aktif: {t}."))
                    .unwrap_or_default();
                Ok(if verified {
                    format!(
                        "Selesai: media {}. Terverifikasi: status pemutar {}.{sasaran}",
                        action.label(),
                        status.unwrap_or_default()
                    )
                } else {
                    format!(
                        "Dijalankan tetapi tidak terverifikasi: media {} (status pemutar {}).{sasaran}",
                        action.label(),
                        status.as_deref().unwrap_or("tidak terbaca")
                    )
                })
            }
            DailyAction::ReminderCreate {
                kind,
                label,
                delay_secs,
                clock,
            } => {
                if let Some(error) = self
                    .reminders_load_error
                    .lock()
                    .unwrap_or_else(|e| e.into_inner())
                    .clone()
                {
                    return Err(error);
                }
                let now = now_unix();
                let due = match (delay_secs, clock) {
                    (Some(delay), _) => now + delay,
                    (None, Some((hour, minute))) => {
                        next_clock_unix(now, self.tz_offset_minutes(), *hour, *minute)
                    }
                    _ => return Err("waktu pengingat hilang".to_string()),
                };
                let entry = {
                    let mut next = self
                        .next_reminder_id
                        .lock()
                        .unwrap_or_else(|e| e.into_inner());
                    let entry = ReminderEntry {
                        id: *next,
                        kind: *kind,
                        label: label.clone(),
                        due_unix: due,
                    };
                    *next = next.saturating_add(1);
                    entry
                };
                {
                    let mut list = self.reminders.lock().unwrap_or_else(|e| e.into_inner());
                    if list.len() >= 100 {
                        return Err("pengingat aktif sudah 100 (batas)".to_string());
                    }
                    list.push(entry.clone());
                    let snapshot = list.clone();
                    drop(list);
                    let next = *self
                        .next_reminder_id
                        .lock()
                        .unwrap_or_else(|e| e.into_inner());
                    if let Err(reason) = save_reminders_file(self.sandbox.root(), &snapshot, next) {
                        self.reminders
                            .lock()
                            .unwrap_or_else(|e| e.into_inner())
                            .retain(|e| e.id != entry.id);
                        return Err(reason);
                    }
                }
                *self
                    .last_reminder_id
                    .lock()
                    .unwrap_or_else(|e| e.into_inner()) = Some(entry.id);
                self.spawn_reminder_thread(entry.clone());
                Ok(format!(
                    "Selesai: {} #{} dibuat untuk {}: {}. Hanya notifikasi lokal; tidak menjalankan perintah apa pun.",
                    kind.label(),
                    entry.id,
                    format_clock_date(due, self.tz_offset_minutes()),
                    label
                ))
            }
            DailyAction::ReminderList => {
                let list = self.reminders_snapshot();
                if list.is_empty() {
                    return Ok("Tidak ada timer/alarm/pengingat aktif.".to_string());
                }
                let now = now_unix();
                let mut lines = vec![format!("Pengingat aktif ({}):", list.len())];
                for entry in &list {
                    lines.push(format!(
                        "- #{} {} {}: {} ({} menit lagi)",
                        entry.id,
                        entry.kind.label(),
                        format_clock_date(entry.due_unix, self.tz_offset_minutes()),
                        entry.label,
                        entry.due_unix.saturating_sub(now) / 60
                    ));
                }
                Ok(lines.join("\n"))
            }
            DailyAction::ReminderCancel { id } => {
                let removed = {
                    let mut list = self.reminders.lock().unwrap_or_else(|e| e.into_inner());
                    let position = list.iter().position(|e| e.id == *id);
                    match position {
                        Some(index) => {
                            let entry = list.remove(index);
                            let snapshot = list.clone();
                            drop(list);
                            let next = *self
                                .next_reminder_id
                                .lock()
                                .unwrap_or_else(|e| e.into_inner());
                            if let Err(reason) =
                                save_reminders_file(self.sandbox.root(), &snapshot, next)
                            {
                                // Gagal simpan: batalkan pembatalan,
                                // supaya restart tidak menghidupkan
                                // pengingat yang katanya dibatalkan
                                // atau sebaliknya. Thread asalnya
                                // bisa sudah selesai selama simpan
                                // gagal (melihat dirinya tidak aktif
                                // atau jatuh tempo), jadi entri yang
                                // dikembalikan wajib punya thread
                                // lagi; thread ganda aman karena
                                // hanya satu yang memenangkan
                                // penghapusan saat jatuh tempo.
                                self.reminders
                                    .lock()
                                    .unwrap_or_else(|e| e.into_inner())
                                    .push(entry.clone());
                                self.spawn_reminder_thread(entry);
                                return Err(reason);
                            }
                            Some(entry)
                        }
                        None => None,
                    }
                };
                match removed {
                    Some(entry) => {
                        // Bangunkan thread pengingat sekarang juga:
                        // ia memeriksa ulang, melihat dirinya sudah
                        // tidak aktif, dan selesai tanpa menunggu
                        // sisa tidur maks 30 detik. Undo timer
                        // melewati jalur yang sama. Reset/berhenti
                        // tidak menghapus pengingat, jadi tidak ada
                        // jalur hapus lain yang perlu notify.
                        reminder_wake_notify(&self.reminder_wake);
                        Ok(format!(
                            "Selesai: {} #{} dibatalkan ({}).",
                            entry.kind.label(),
                            entry.id,
                            entry.label
                        ))
                    }
                    None => Err(format!("pengingat #{id} tidak ditemukan")),
                }
            }
            DailyAction::Briefing => Ok(self.briefing()),
            DailyAction::ClockDate => Ok(format_clock_date(now_unix(), self.tz_offset_minutes())),
            DailyAction::Battery => {
                let battery = self
                    .desktop
                    .battery_status()
                    .map_err(|reason| format!("baterai tidak bisa dibaca: {reason}"))?;
                let status = match battery.status.as_str() {
                    "Charging" => "sedang mengisi",
                    "Discharging" => "sedang dipakai",
                    "Full" => "penuh",
                    "Not charging" => "tidak mengisi",
                    other => other,
                };
                Ok(format!(
                    "Baterai tinggal {} persen ({status}).",
                    battery.percent
                ))
            }
            DailyAction::WifiStatus => {
                let wifi = self
                    .desktop
                    .wifi_status()
                    .map_err(|reason| format!("wifi tidak bisa dibaca: {reason}"))?;
                Ok(match wifi.ssid {
                    Some(ssid) => format!("Wifi terhubung ke {ssid}, Bos."),
                    None => "Wifi tidak terhubung ke jaringan mana pun, Bos.".to_string(),
                })
            }
            DailyAction::LockScreen => {
                self.desktop
                    .lock_screen()
                    .map_err(|reason| format!("kunci layar tidak tercapai: {reason}"))?;
                Ok(
                    "Dijalankan tetapi tidak terverifikasi: kunci layar diminta ke sistem (keadaan terkunci tidak bisa dibaca balik). SEMAR tidak mengetik sandi."
                        .to_string(),
                )
            }
            DailyAction::Shutdown => {
                self.desktop
                    .shutdown()
                    .map_err(|reason| format!("matikan laptop tidak tercapai: {reason}"))?;
                Ok("Selesai: laptop dimatikan sekarang, Bos. Sampai jumpa.".to_string())
            }
            DailyAction::Restart => {
                self.desktop
                    .restart()
                    .map_err(|reason| format!("nyalakan ulang laptop tidak tercapai: {reason}"))?;
                Ok("Selesai: laptop dinyalakan ulang sekarang, Bos.".to_string())
            }
            DailyAction::DarkMode { on } => {
                self.desktop.set_dark_mode(*on).map_err(|reason| {
                    format!(
                        "mode {} tidak tercapai: {reason}",
                        if *on { "gelap" } else { "terang" }
                    )
                })?;
                let status = self.desktop.dark_mode_status().ok();
                Ok(match status {
                    Some(value) if value == *on => format!(
                        "Selesai: mode {} diaktifkan. Terverifikasi: status mode terbaca {}.",
                        if *on { "gelap" } else { "terang" },
                        if *on { "gelap" } else { "terang" }
                    ),
                    _ => format!(
                        "Dijalankan tetapi tidak terverifikasi: mode {} diaktifkan (status tidak terbaca cocok).",
                        if *on { "gelap" } else { "terang" }
                    ),
                })
            }
            DailyAction::Radio { target, on } => {
                self.desktop.set_radio(*target, *on).map_err(|reason| {
                    format!(
                        "{} {} tidak tercapai: {reason}",
                        target.label(),
                        if *on { "nyala" } else { "mati" }
                    )
                })?;
                let status = self.desktop.radio_status(*target).ok();
                Ok(match status {
                    Some(value) if value == *on => format!(
                        "Selesai: {} {}. Terverifikasi: status {} terbaca {}.",
                        target.label(),
                        if *on { "dinyalakan" } else { "dimatikan" },
                        target.label(),
                        if *on { "nyala" } else { "mati" }
                    ),
                    _ => format!(
                        "Dijalankan tetapi tidak terverifikasi: {} {} (status tidak terbaca cocok).",
                        target.label(),
                        if *on { "dinyalakan" } else { "dimatikan" }
                    ),
                })
            }
            DailyAction::NoteAppend { text } => {
                self.sandbox.append_line(Path::new("catatan.txt"), text)?;
                let last = self.sandbox.last_line(Path::new("catatan.txt"))?;
                Ok(if last.as_deref() == Some(text.as_str()) {
                    format!(
                        "Selesai: catatan ditambahkan ke catatan.txt ({} byte). Terverifikasi: baris terakhir cocok.",
                        text.len()
                    )
                } else {
                    "Dijalankan tetapi tidak terverifikasi: catatan ditambahkan (baris terakhir tidak terbaca cocok)."
                        .to_string()
                })
            }
            DailyAction::NoteReadLast => match self.sandbox.last_line(Path::new("catatan.txt"))? {
                Some(line) => Ok(format!("Catatan terakhir: {line}")),
                None => Ok("Belum ada catatan.".to_string()),
            },
            DailyAction::NoteRemoveLast { text } => {
                self.sandbox
                    .remove_last_line(Path::new("catatan.txt"), text)?;
                Ok("Selesai: baris catatan terakhir dicabut.".to_string())
            }
            DailyAction::Screenshot { scope, path, bound } => {
                let path = path.as_ref().ok_or("nama tangkapan layar belum terikat")?;
                if *scope == ScreenshotScope::Window {
                    let bound = bound.as_ref().ok_or("jendela tangkapan belum terikat")?;
                    self.check_bound_window(bound)?;
                }
                self.sandbox.check_create(path)?;
                let png = match scope {
                    ScreenshotScope::Full => self.desktop.screenshot_png()?,
                    ScreenshotScope::Window => {
                        // Teruskan id terikat target persis;
                        // backend tidak mengambil ulang fokus.
                        let bound = bound.as_ref().ok_or("jendela tangkapan belum terikat")?;
                        self.desktop.screenshot_window_png(&bound.window_id)?
                    }
                    ScreenshotScope::Area { x, y, w, h } => {
                        self.desktop.screenshot_area_png(*x, *y, *w, *h)?
                    }
                };
                let info = validate_png(&png)?;
                let written = self
                    .sandbox
                    .create_bytes(path, &png, MAX_SCREENSHOT_BYTES)?;
                let scope_label = match scope {
                    // DXGI hanya output primer: label jujur,
                    // bukan "layar penuh" semua monitor.
                    ScreenshotScope::Full => "monitor primer saja",
                    ScreenshotScope::Window => "jendela aktif",
                    ScreenshotScope::Area { .. } => "area",
                };
                if *scope == ScreenshotScope::Full {
                    self.refresh_screenshot_cache();
                }
                self.audit_best_effort("screenshot", &audit_screenshot_detail(path, Some(written)));
                Ok(format!(
                    "Selesai: tangkapan layar {scope_label} tersimpan di {} (geometri {}x{} piksel, {written} byte{}). Terverifikasi: berkas PNG terbaca.",
                    path.display(),
                    info.width,
                    info.height,
                    if *scope == ScreenshotScope::Full {
                        "; monitor lain tidak ikut"
                    } else {
                        ""
                    }
                ))
            }
            DailyAction::StateDiff => Ok(self.state_diff()),
            DailyAction::CatalogList => Ok(render_catalog()),
            DailyAction::DryRun { command } => Ok(self.dry_run(command)),
            DailyAction::AliasCreate { name, expansion } => {
                self.validate_alias_create(name, expansion)?;
                let file = self
                    .alias_file
                    .lock()
                    .unwrap_or_else(|e| e.into_inner())
                    .clone()
                    .ok_or("alias belum dikonfigurasi")?;
                let mut updated = self
                    .aliases
                    .lock()
                    .unwrap_or_else(|e| e.into_inner())
                    .clone();
                updated.insert(name.clone(), expansion.clone());
                crate::alias::save_aliases(&file, &updated)?;
                *self.aliases.lock().unwrap_or_else(|e| e.into_inner()) = updated;
                Ok(format!(
                    "Selesai: alias '{name}' dibuat. Setiap jalan tetap parse + klasifikasi ulang penuh."
                ))
            }
            DailyAction::AliasList => {
                let aliases = self.aliases.lock().unwrap_or_else(|e| e.into_inner());
                if aliases.is_empty() {
                    let configured = self
                        .alias_file
                        .lock()
                        .unwrap_or_else(|e| e.into_inner())
                        .is_some();
                    return Ok(if configured {
                        "Belum ada alias.".to_string()
                    } else {
                        "Belum ada alias. Alias butuh --alias-file BERKAS di luar sandbox saat serve."
                            .to_string()
                    });
                }
                let mut lines = vec![format!("Alias ({}):", aliases.len())];
                for (name, expansion) in aliases.iter() {
                    lines.push(format!("- {name} = {expansion}"));
                }
                Ok(lines.join("\n"))
            }
            DailyAction::AliasRemove { name } => {
                let file = self
                    .alias_file
                    .lock()
                    .unwrap_or_else(|e| e.into_inner())
                    .clone()
                    .ok_or("alias belum dikonfigurasi")?;
                let mut updated = self
                    .aliases
                    .lock()
                    .unwrap_or_else(|e| e.into_inner())
                    .clone();
                let expansion = updated
                    .remove(name)
                    .ok_or_else(|| format!("alias '{name}' tidak ada"))?;
                crate::alias::save_aliases(&file, &updated)?;
                *self.aliases.lock().unwrap_or_else(|e| e.into_inner()) = updated;
                *self
                    .last_alias_removed
                    .lock()
                    .unwrap_or_else(|e| e.into_inner()) = Some((name.clone(), expansion));
                Ok(format!("Selesai: alias '{name}' dicabut."))
            }
            DailyAction::PrivacyOn => self.set_privacy(true),
            DailyAction::PrivacyOff => self.set_privacy(false),
            DailyAction::PrivacyStatus => Ok(self.privacy_state().status_text()),
            DailyAction::TokenUsage => Ok(format!(
                "{}\n{}",
                self.token_usage().display(),
                self.privacy_state().status_text()
            )),
            DailyAction::Memory(memory) => self.execute_memory(memory),
        }
    }

    fn check_bound_window(&self, bound: &WindowBound) -> Result<(), String> {
        let window = self.active_window_info()?;
        if window.id != bound.window_id || title_digest(&window.title) != bound.title_hash {
            return Err("jendela aktif berubah sejak eksekusi; aksi dibatalkan".to_string());
        }
        Ok(())
    }

    fn allow_dir(&self, name: &str) -> Result<AllowDir, String> {
        self.allow_dirs
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .get(name)
            .cloned()
            .ok_or_else(|| {
                format!(
                    "folder '{name}' belum terdaftar operator; jalankan serve dengan --allow-dir {name}=/path/absolut"
                )
            })
    }

    fn briefing(&self) -> String {
        let mut lines = vec![format!(
            "Briefing: {}",
            format_clock_date(now_unix(), self.tz_offset_minutes())
        )];
        match self.desktop.battery_status() {
            Ok(battery) => lines.push(format!(
                "Baterai: {} persen ({})",
                battery.percent, battery.status
            )),
            Err(_) => lines.push("Baterai: tidak bisa dibaca di platform ini".to_string()),
        }
        match self.desktop.volume_status() {
            Ok(volume) => lines.push(format!(
                "Volume: {} persen{}",
                volume.percent,
                if volume.muted { " (bisu)" } else { "" }
            )),
            Err(_) => lines.push("Volume: tidak terbaca".to_string()),
        }
        match self.active_window_info() {
            Ok(window) => lines.push(format!(
                "Jendela aktif: {} — {}",
                window.app,
                sanitize_title(&window.title)
            )),
            Err(_) => lines.push("Jendela aktif: tidak terbaca".to_string()),
        }
        match self.desktop.do_not_disturb_status() {
            Ok(true) => lines.push("Jangan ganggu: menyala".to_string()),
            Ok(false) => lines.push("Jangan ganggu: mati".to_string()),
            Err(_) => lines.push("Jangan ganggu: tidak terbaca".to_string()),
        }
        let reminders = self.reminders_snapshot();
        if reminders.is_empty() {
            lines.push("Pengingat aktif: tidak ada".to_string());
        } else {
            let next = &reminders[0];
            lines.push(format!(
                "Pengingat aktif: {} (berikutnya #{} {} {})",
                reminders.len(),
                next.id,
                format_clock_date(next.due_unix, self.tz_offset_minutes()),
                next.label
            ));
        }
        match self.sandbox.last_line(Path::new("catatan.txt")) {
            Ok(Some(line)) => lines.push(format!("Catatan terakhir: {line}")),
            Ok(None) => lines.push("Catatan terakhir: belum ada".to_string()),
            Err(_) => lines.push("Catatan terakhir: tidak terbaca".to_string()),
        }
        lines.push("Kalender dan cuaca belum terhubung; SEMAR tidak mengarang isinya.".to_string());
        lines.join("\n")
    }

    fn state_diff(&self) -> String {
        let windows = self.desktop.windows().unwrap_or_default();
        let volume = self.desktop.volume_status().ok().map(|v| v.percent);
        let current: Vec<(String, String, String, bool)> = windows
            .iter()
            .map(|w| {
                (
                    w.id.clone(),
                    w.app.clone(),
                    title_digest(&w.title),
                    w.focused,
                )
            })
            .collect();
        let previous = self
            .last_state_snapshot
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .replace((current.clone(), volume));
        let Some((old, old_volume)) = previous else {
            return format!(
                "Keadaan awal dicatat ({} jendela{}); belum ada pembanding. Tanya lagi sesudah berubah.",
                current.len(),
                volume
                    .map(|v| format!(", volume {v} persen"))
                    .unwrap_or_default()
            );
        };
        let mut changes = Vec::new();
        for (id, app, hash, focused) in &current {
            match old.iter().find(|(old_id, _, _, _)| old_id == id) {
                None => changes.push(format!("jendela baru: {app}")),
                Some((_, _, old_hash, old_focused)) => {
                    if old_hash != hash {
                        changes.push(format!("judul berubah: {app}"));
                    }
                    if old_focused != focused && *focused {
                        changes.push(format!("fokus berpindah ke: {app}"));
                    }
                }
            }
        }
        for (id, app, _, _) in &old {
            if !current.iter().any(|(new_id, _, _, _)| new_id == id) {
                changes.push(format!("jendela hilang: {app}"));
            }
        }
        if old_volume != volume {
            changes.push(format!(
                "volume berubah: {} -> {}",
                old_volume
                    .map(|v| format!("{v} persen"))
                    .unwrap_or_else(|| "tidak terbaca".to_string()),
                volume
                    .map(|v| format!("{v} persen"))
                    .unwrap_or_else(|| "tidak terbaca".to_string())
            ));
        }
        if changes.is_empty() {
            "Tidak ada perubahan keadaan jendela/volume sejak pemeriksaan terakhir.".to_string()
        } else {
            format!("Perubahan keadaan:\n- {}", changes.join("\n- "))
        }
    }

    fn dry_run(&self, inner: &str) -> String {
        let aliases = self
            .aliases
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .clone();
        match classify_command_with_context(
            inner,
            &self.app_names(),
            &self.allow_dir_names(),
            &aliases,
        ) {
            (Classification::Clarify(reason), _) => {
                format!("Cek perintah (tidak dijalankan): KLARIFIKASI — {reason}")
            }
            (Classification::Trivial, Some(action)) => {
                let sensitive = match &action {
                    Action::OpenApp { name } => self
                        .apps
                        .get(name)
                        .map(|app| app_path_is_sensitive(&app.path))
                        .unwrap_or(false),
                    _ => false,
                };
                if sensitive {
                    format!(
                        "Cek perintah (tidak dijalankan): BERISIKO — {} (langsung jalan bila diperintah)",
                        action.display_exact()
                    )
                } else {
                    format!(
                        "Cek perintah (tidak dijalankan): SEPELE — {}",
                        action.display_exact()
                    )
                }
            }
            (Classification::Risky, Some(action)) => format!(
                "Cek perintah (tidak dijalankan): BERISIKO — {} (langsung jalan bila diperintah)",
                action.display_exact()
            ),
            // Majemuk tanpa aksi tunggal: kelas keseluruhannya
            // tetap dilaporkan, bukan "tidak dikenali".
            (Classification::Trivial, None) => {
                if pertanyaan_aman(inner) {
                    "Cek perintah (tidak dijalankan): SEPELE — pertanyaan aman, dijawab tanpa aksi nyata"
                        .to_string()
                } else {
                    "Cek perintah (tidak dijalankan): SEPELE — perintah majemuk, semua langkah sepele"
                        .to_string()
                }
            }
            (Classification::Risky, None) => {
                "Cek perintah (tidak dijalankan): BERISIKO — perintah majemuk, semua langkah langsung jalan"
                    .to_string()
            }
        }
    }

    pub fn notifications(&self) -> Vec<String> {
        self.notifications
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .clone()
    }
}

// ---- Loop observasi tertutup terbatas ----
//
// Rencana Otak AI dijalankan satu langkah, lalu keadaan sesudahnya
// diobservasi bertipe dan invariant lokalnya diverifikasi. Vonis
// lokal itu — bukan penilaian AI — yang menentukan lanjut,
// berhenti. Gagal verifikasi berarti retry
// terbatas (non-berisiko saja), lalu — hanya untuk langkah
// non-destruktif/eksternal dan bila hook replan terpasang — patch
// pengganti sufiks terbatas amplop kapabilitas rencana asli
// (maks 2 kali, langkah patch langsung jalan), atau
// berhenti melapor.
//
// Anggaran keras satu run: maks 8 langkah termasuk retry, maks 8
// langkah berisiko (tugas gabungan biasa seperti buka YouTube
// lalu cari tidak boleh dibatalkan batas 2; guard loopnya
// batas langkah + timeout + verifikasi tiap langkah),
// timeout total 60 detik, timeout per langkah
// lebih pendek dan tercatat. Perencana tidak bisa menaikkannya:
// anggaran yang diminta selalu dijepit ke batas keras ini.
//
// Izin sekali pakai tidak diwariskan antarsiklus/antarlangkah.
// Sesudah run membaca konten tak tepercaya (isi berkas, teks layar,
// judul dialog/jendela aplikasi lain) run ter-taint: semua aksi
// berikutnya berlabel berisiko (audit) dan langsung jalan. Run baru bersih.

pub const LOOP_MAX_STEPS: usize = 8;
pub const LOOP_MAX_RISKY: usize = 8;
pub const LOOP_TOTAL_TIMEOUT_MS: u64 = 60_000;
pub const LOOP_STEP_TIMEOUT_MS: u64 = 15_000;
pub const LOOP_MAX_RETRIES: usize = 2;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct LoopBudget {
    pub max_steps: usize,
    pub max_risky: usize,
    pub total_timeout_ms: u64,
    pub step_timeout_ms: u64,
}

impl LoopBudget {
    pub fn hard() -> Self {
        Self {
            max_steps: LOOP_MAX_STEPS,
            max_risky: LOOP_MAX_RISKY,
            total_timeout_ms: LOOP_TOTAL_TIMEOUT_MS,
            step_timeout_ms: LOOP_STEP_TIMEOUT_MS,
        }
    }

    /// Jepit anggaran yang diminta perencana/pemanggil ke batas
    /// keras. Meminta lebih tidak pernah menaikkan anggaran.
    pub fn clamped(requested: LoopBudget) -> Self {
        let hard = Self::hard();
        let total = requested.total_timeout_ms.min(hard.total_timeout_ms);
        Self {
            max_steps: requested.max_steps.min(hard.max_steps),
            max_risky: requested.max_risky.min(hard.max_risky),
            total_timeout_ms: total,
            step_timeout_ms: requested
                .step_timeout_ms
                .min(hard.step_timeout_ms)
                .min(total),
        }
    }
}

impl Default for LoopBudget {
    fn default() -> Self {
        Self::hard()
    }
}

/// Maksimum patch replan dalam satu run. Sesudah dua patch,
/// kegagalan verifikasi berikutnya menghentikan run apa adanya.
pub const LOOP_MAX_REPLANS: usize = 2;
/// Deadline satu panggilan patch ke bridge: min(15 detik, sisa
/// anggaran waktu run). Waktu bridge mengonsumsi anggaran run.
pub const REPLAN_DEADLINE_MS: u64 = 15_000;

/// Amplop kapabilitas rencana asli yang sudah tervalidasi. Patch
/// replan hanya boleh memakai subset amplop ini sebagai TUPLE
/// aksi persis: satu langkah patch wajib sama persis dengan satu
/// langkah rencana asli (jenis, sub-jenis, aplikasi, path/URL,
/// teks, elemen, dan nilai numeriknya sebagai satu kesatuan).
/// Pool bidang gabungan antar-langkah tidak cukup: teks ketik
/// tidak boleh menjadi perintah shell, isi berkas tidak boleh
/// bertukar antar-berkas, aplikasi fokus tidak boleh menjadi
/// aplikasi yang dibuka/ditutup/dijalankan, dan seterusnya.
/// Patch kedua tetap dibandingkan amplop ASLI ini, bukan amplop
/// patch pertama, jadi kapabilitas tidak pernah tumbuh lewat
/// replan berantai. Pool bidang di bawah hanya ringkasan
/// informatif; keputusan `contains` memakai tuple persis.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct PlanEnvelope {
    pub kinds: BTreeSet<&'static str>,
    pub subkinds: BTreeSet<String>,
    pub apps: BTreeSet<String>,
    pub paths: BTreeSet<String>,
    pub urls: BTreeSet<String>,
    pub texts: BTreeSet<String>,
    pub elements: BTreeSet<(String, String)>,
    pub numerics: BTreeSet<String>,
    /// Tuple aksi persis tiap langkah rencana asli (encoding
    /// kanonik aksi + pembeda yang tidak masuk encoding itu).
    pub tuples: BTreeSet<Vec<u8>>,
    /// Hash perintah rencana asli; mengikat permintaan patch ke
    /// rencana persis yang sedang berjalan.
    pub plan_hash: String,
}

/// Kunci tuple persis satu aksi untuk amplop: encoding kanonik
/// ikatan aksi (jenis + semua bidang berawalan panjang, termasuk
/// identitas/bound/sidik jari) dengan nonce/kedaluwarsa tetap,
/// ditambah pembeda yang tidak masuk encoding kanonik (peran
/// lemah grounding mengubah skor resolusi elemen).
pub fn action_tuple_key(action: &Action) -> Vec<u8> {
    let mut key = action.canonical_bytes(&[], 0);
    if let Action::GroundElement { description } = action {
        key.push(u8::from(description.role_weak));
    }
    key
}

/// Bidang kapabilitas satu aksi, diekstrak dengan aturan yang sama
/// untuk rencana asli maupun patch: yang tidak ada di amplop
/// tidak boleh muncul di patch.
#[derive(Default)]
struct ActionFields {
    subkind: String,
    apps: Vec<String>,
    paths: Vec<String>,
    urls: Vec<String>,
    texts: Vec<String>,
    elements: Vec<(String, String)>,
    numerics: Vec<String>,
}

fn action_fields(action: &Action) -> ActionFields {
    let mut f = ActionFields {
        subkind: action.kind().to_string(),
        ..ActionFields::default()
    };
    match action {
        Action::OpenApp { name }
        | Action::RunApp { name }
        | Action::FocusApp { name }
        | Action::CloseApp { name } => f.apps.push(name.to_ascii_lowercase()),
        Action::Read { path } => f.paths.push(path.to_string_lossy().into_owned()),
        Action::CreateFile { path, content } => {
            f.paths.push(path.to_string_lossy().into_owned());
            f.texts.push(content.clone());
        }
        Action::OpenUrl { url } => f.urls.push(url.clone()),
        Action::TypeText { text } => f.texts.push(text.clone()),
        Action::PressKey { combo } => {
            f.subkind = format!("press_key:{combo}");
        }
        Action::MoveMouse { x, y } => {
            f.numerics.push(format!("move_mouse:{x},{y}"));
        }
        Action::ClickMouse { button, count, at } => {
            f.subkind = format!("click_mouse:{}", button.label());
            f.numerics.push(format!("click_mouse:{count}"));
            if let Some((x, y)) = at {
                f.numerics.push(format!("click_mouse_at:{x},{y}"));
            }
        }
        Action::ScrollMouse { clicks } => {
            f.subkind = if *clicks >= 0 {
                "scroll_mouse:bawah".to_string()
            } else {
                "scroll_mouse:atas".to_string()
            };
            f.numerics.push(format!("scroll_mouse:{clicks}"));
        }
        Action::Volume { action } => {
            f.subkind = format!("volume:{}", action.label());
        }
        Action::OpenSettings { page } => {
            f.subkind = format!("open_settings:{}", page.label());
        }
        Action::ActivateElement { role, name, .. } => {
            f.elements.push((role.label().to_string(), name.clone()));
        }
        Action::TypeInElement { name, text, .. } => {
            f.elements.push(("kolom".to_string(), name.clone()));
            f.texts.push(text.clone());
        }
        Action::GroundElement { description } => {
            f.subkind = format!(
                "ground_element:{}",
                match description.intent {
                    GroundingIntent::Activate => "aktifkan",
                    GroundingIntent::Type => "ketik",
                }
            );
            if let (Some(role), Some(label)) = (description.role, &description.label) {
                f.elements.push((role.label().to_string(), label.clone()));
            } else if let Some(label) = &description.label {
                f.texts.push(label.clone());
            }
            if let Some(text) = &description.text {
                f.texts.push(text.clone());
            }
            if let Some(ordinal) = description.ordinal {
                f.numerics.push(format!("ground_element:{ordinal}"));
            }
        }
        Action::Screenshot { path } => {
            f.paths.push(path.to_string_lossy().into_owned());
        }
        Action::Notify { text } => f.texts.push(text.clone()),
        Action::Shell {
            shell,
            command,
            cwd,
            timeout_secs,
            max_output_bytes,
        } => {
            // Patch shell hanya perintah persis yang sudah ada di
            // rencana asli, shell dan cwd yang sama.
            f.subkind = format!("shell:{}", shell.label());
            f.texts.push(command.clone());
            if let Some(cwd) = cwd {
                f.paths.push(cwd.clone());
            }
            f.numerics.push(format!("shell_timeout:{timeout_secs}"));
            f.numerics.push(format!("shell_output:{max_output_bytes}"));
        }
        Action::WriteFile { path, content } => {
            f.paths.push(path.to_string_lossy().into_owned());
            f.texts.push(content.clone());
        }
        Action::Daily(daily) => daily_fields(daily, &mut f),
        _ => {}
    }
    f
}

fn daily_fields(daily: &DailyAction, f: &mut ActionFields) {
    match daily {
        DailyAction::SwitchTab { next, index } => {
            f.subkind = match index {
                Some(n) => {
                    f.numerics.push(format!("switch_tab:{n}"));
                    "switch_tab:indeks".to_string()
                }
                None if *next => "switch_tab:berikutnya".to_string(),
                None => "switch_tab:sebelumnya".to_string(),
            };
        }
        DailyAction::ActivateWindow { name } => f.texts.push(name.clone()),
        DailyAction::ListDir { name } => f.paths.push(name.clone()),
        DailyAction::SearchFiles { dir, query } => {
            if let Some(dir) = dir {
                f.paths.push(dir.clone());
            }
            f.texts.push(query.clone());
        }
        DailyAction::RenameFile { from, to, .. } => {
            f.paths.push(from.to_string_lossy().into_owned());
            f.paths.push(to.to_string_lossy().into_owned());
        }
        DailyAction::VolumeSet { percent } => {
            f.numerics.push(format!("volume_set:{percent}"));
        }
        DailyAction::BrightnessSet { percent } => {
            f.numerics.push(format!("brightness_set:{percent}"));
        }
        DailyAction::DoNotDisturb { minutes } => {
            f.numerics.push(format!("do_not_disturb:{minutes}"));
        }
        DailyAction::Media { action } => {
            f.subkind = format!("media:{}", action.label());
        }
        DailyAction::ReminderCreate {
            kind,
            label,
            delay_secs,
            clock,
        } => {
            f.subkind = format!("reminder_create:{}", kind.label());
            f.texts.push(label.clone());
            if let Some(delay) = delay_secs {
                f.numerics.push(format!("reminder_create:{delay}"));
            }
            if let Some((h, m)) = clock {
                f.numerics.push(format!("reminder_create:{h:02}:{m:02}"));
            }
        }
        DailyAction::ReminderCancel { id } => {
            f.numerics.push(format!("reminder_cancel:{id}"));
        }
        DailyAction::DarkMode { on } => {
            f.subkind = if *on {
                "dark_mode:nyala".to_string()
            } else {
                "dark_mode:mati".to_string()
            };
        }
        DailyAction::Radio { target, on } => {
            f.subkind = format!(
                "radio_{}:{}",
                target.key(),
                if *on { "nyala" } else { "mati" }
            );
        }
        DailyAction::NoteAppend { text } | DailyAction::NoteRemoveLast { text } => {
            f.texts.push(text.clone());
        }
        DailyAction::Screenshot { scope, path, .. } => {
            f.subkind = format!("screenshot:{}", scope.label());
            if let Some(path) = path {
                f.paths.push(path.to_string_lossy().into_owned());
            }
            if let ScreenshotScope::Area { x, y, w, h } = scope {
                f.numerics.push(format!("screenshot_area:{x},{y},{w},{h}"));
            }
        }
        DailyAction::DryRun { command } => f.texts.push(command.clone()),
        DailyAction::AliasCreate { name, expansion } => {
            f.texts.push(name.clone());
            f.texts.push(expansion.clone());
        }
        DailyAction::AliasRemove { name } => f.texts.push(name.clone()),
        _ => {}
    }
}

impl PlanEnvelope {
    /// Amplop dari rencana asli tervalidasi (perintah + aksi
    /// terurai). Hash rencana mengikat perintah persisnya.
    pub fn from_plan(commands: &[String], actions: &[Action]) -> Self {
        let mut envelope = PlanEnvelope {
            plan_hash: crate::sha256::sha256_hex(commands.join("\n").as_bytes()),
            ..PlanEnvelope::default()
        };
        for action in actions {
            envelope.absorb(action);
        }
        envelope
    }

    fn absorb(&mut self, action: &Action) {
        let fields = action_fields(action);
        self.kinds.insert(action.kind());
        self.subkinds.insert(fields.subkind);
        self.apps.extend(fields.apps);
        self.paths.extend(fields.paths);
        self.urls.extend(fields.urls);
        self.texts.extend(fields.texts);
        self.elements.extend(fields.elements);
        self.numerics.extend(fields.numerics);
        self.tuples.insert(action_tuple_key(action));
    }

    /// Satu aksi patch di dalam amplop? Hanya bila tuple-nya
    /// persis satu langkah rencana asli. Campuran bidang dari
    /// langkah berbeda (teks satu langkah menjadi perintah/
    /// isi/label langkah lain, path satu langkah menjadi cwd/
    /// tujuan langkah lain, aplikasi satu jenis menjadi jenis
    /// lain, elemen satu langkah dengan teks/warna langkah
    /// lain) selalu di luar amplop, walau tiap bidangnya
    /// sendiri-sendiri ada di rencana asli.
    pub fn contains(&self, action: &Action) -> bool {
        self.kinds.contains(action.kind()) && self.tuples.contains(&action_tuple_key(action))
    }
}

/// Jenis yang tidak boleh datang dari patch replan, walau ada di
/// amplop: kendali darurat, klik koordinat, tangkap/salin layar,
/// alias, kunci layar, dry-run, hapus catatan, batal pengingat,
/// matikan jangan-ganggu, daftar alias. Ini guard provenance
/// patch AI (perbaikan rencana tidak mengubah jenis kendali),
/// bukan klasifikasi penolakan: Bos langsung dan langkah rencana
/// asli tetap bisa menjalankannya langsung jalan persis.
pub fn replan_forbidden(action: &Action) -> bool {
    if let Action::Daily(daily) = action {
        if daily.risky_from_ai() {
            return true;
        }
    }
    matches!(
        action.kind(),
        "stop"
            | "reset"
            | "notify"
            | "click_mouse"
            | "screenshot"
            | "screenshot_window"
            | "screenshot_area"
            | "copy_tab_title"
            | "copy_tab_url"
            | "alias_create"
            | "alias_remove"
            | "alias_list"
            | "lock_screen"
            | "dry_run"
            | "note_remove_last"
            | "reminder_cancel"
            | "do_not_disturb_off"
    )
}

/// Permintaan patch ke hook refleksi. Isinya hanya tujuan pemilik,
/// kosakata tertutup kegagalan/diff, jenis langkah (bukan judul,
/// isi, atau nama berkas), dan sisa anggaran.
#[derive(Debug, Clone)]
pub struct ReplanRequest {
    pub task_id: String,
    pub goal: String,
    pub langkah_ke: usize,
    pub jenis_kegagalan: &'static str,
    pub diff_kinds: Vec<&'static str>,
    pub failed_kind: &'static str,
    pub suffix_kinds: Vec<&'static str>,
    pub envelope_kinds: Vec<&'static str>,
    pub sisa_langkah: usize,
    pub sisa_berisiko: usize,
    pub sisa_waktu_ms: u64,
    pub plan_hash: String,
    pub replans_done: usize,
    /// Jenis langkah yang sudah terverifikasi selesai
    /// (jenis saja, tanpa isi/judul) untuk prompt patch
    /// mandiri: jangan diulang.
    pub langkah_selesai: Vec<&'static str>,
    /// Observasi ringkas tersaring (label verifikasi +
    /// kosakata diff, tanpa isi layar mentah/judul/rahasia).
    pub observasi_ringkas: String,
}

/// Callback progres live loop: (langkah ke, total langkah,
/// label verifikasi terakhir, replans terpakai). Hanya
/// membaca keadaan untuk meter panel.
pub type ProgresLoop<'a> = dyn Fn(usize, usize, &str, usize) + Send + Sync + 'a;

/// Patch usulan hook: perintah pengganti sufiks + waktu bridge
/// yang terpakai (mengonsumsi anggaran run).
#[derive(Debug, Clone)]
pub struct ReplanPatch {
    pub steps: Vec<String>,
    pub elapsed_ms: u64,
    /// Provider + model yang benar-benar menjawab patch ini
    /// (meter per tugas, bukan snapshot global percobaan per
    /// penyedia). Kosong bila hook tidak tahu (tes/mock lama).
    pub provider: String,
    pub model_dipakai: String,
}

/// Hook refleksi replan. Implementasi nyata (mandor) memanggil
/// bridge di luar gerbang serial mesin; pengujian memakai
/// pencatat. Hook tidak pernah menyetujui langkahnya sendiri:
/// semua langkah patch langsung jalan tanpa izin.
pub trait ReplanHook {
    fn request_patch(&self, request: &ReplanRequest) -> Result<ReplanPatch, String>;
}

/// Pemeta diff observasi ke kosakata tertutup ringkasan kegagalan
/// bridge. Hanya label jenisnya; teks judul/nama tidak ikut.
pub fn replan_diff_kinds(observation: &Observation) -> Vec<&'static str> {
    let mut kinds: Vec<&'static str> = Vec::new();
    for diff in &observation.diff {
        let kind = match diff {
            StateDiff::WindowOpened(_) => "jendela_baru",
            StateDiff::WindowClosed(_) => "jendela_tertutup",
            StateDiff::DialogOpened(_) => "dialog_terbuka",
            StateDiff::DialogClosed(_) => "dialog_tertutup",
            StateDiff::ElementStateChanged { state, .. } => {
                if state.contains("enabled=true") {
                    "tombol_aktif"
                } else if state.contains("enabled=false") {
                    "tombol_nonaktif"
                } else {
                    "elemen_aktif_berubah"
                }
            }
            StateDiff::FileCreated { .. } => "berkas_tercipta",
            StateDiff::ActiveWindowChanged(_) => "jendela_aktif_berubah",
            StateDiff::Note(_) => "catatan",
        };
        if !kinds.contains(&kind) {
            kinds.push(kind);
        }
    }
    if kinds.is_empty() {
        kinds.push("tidak_ada_perubahan");
    }
    kinds
}

/// Keadaan run yang terbawa antar segmen/patch replan run yang
/// sama: taint dan anggaran yang sudah terpakai tidak hilang.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct LoopCarry {
    pub tainted: bool,
    pub attempts: usize,
    pub risky_executed: usize,
    pub elapsed_ms: u64,
    /// Patch replan yang sudah terpakai dalam run ini (maks 2).
    pub replans: usize,
    /// Amplop kapabilitas rencana ASLI; patch kelanjutan tetap
    /// dibandingkan amplop ini.
    pub envelope: Option<PlanEnvelope>,
    /// Indeks langkah pertama segmen ini yang berasal dari patch
    /// (label audit patch_replan). Direbase tiap segmen.
    pub patch_from: Option<usize>,
    /// Tujuan pemilik run ini, untuk permintaan patch kelanjutan.
    pub goal: Option<String>,
    /// Tingkat model rencana asal; patch memakai tingkat sama.
    pub tier: Option<ModelTier>,
    /// Epoch privasi rencana asal; ganti saklar membatalkan
    /// baseline patch kelanjutan ini.
    pub privacy_epoch: Option<u64>,
    /// Hash konteks bergaram rencana asal (patch mengikat ini,
    /// bukan menghitung ulang dari tujuan).
    pub hash_konteks: Option<String>,
    /// ACK sesi acak rencana asal; hanya pemegang rencana ini
    /// yang bisa meminta patch ke baseline bridge-nya.
    pub ack_sesi: Option<String>,
    /// Tuple persis langkah yang sudah terverifikasi selesai:
    /// patch replan tidak boleh mengulang langkah selesai.
    pub completed_tuples: Vec<Vec<u8>>,
    /// Sasaran terlarang memori Bos untuk validasi patch bebas
    /// run ini (diisi jalur produksi dari engine; kosong =
    /// hanya whitelist niat yang berlaku).
    pub sasaran_terlarang_memori: Vec<String>,
    /// Provider + model penjawab patch terakhir run ini
    /// (meter per tugas); kosong bila belum ada patch.
    pub provider_patch_terakhir: String,
    pub model_patch_terakhir: String,
}

impl LoopCarry {
    /// Carry sesudah satu langkah langsung dijalankan: percobaan,
    /// anggaran berisiko, elapsed, dan taint observasi terbawa.
    pub fn after_step(
        &self,
        action: &Action,
        observation: &Observation,
        duration_ms: u64,
    ) -> LoopCarry {
        let mut carry = self.clone();
        carry.attempts = carry.attempts.saturating_add(1);
        if step_is_risky(action) {
            carry.risky_executed = carry.risky_executed.saturating_add(1);
        }
        carry.elapsed_ms = carry.elapsed_ms.saturating_add(duration_ms);
        if reads_untrusted_content(action) || observation_taints(observation) {
            carry.tainted = true;
        }
        carry.completed_tuples.push(action_tuple_key(action));
        carry
    }
}

/// Observasi yang membawa teks konten (catatan/dialog) atau berasal
/// dari berkas/bridge men-taint run. Diff terstruktur berisi label
/// aplikasi/peran/ukuran saja tidak men-taint dengan sendirinya;
/// aksi baca konten tetap men-taint lewat jenis aksinya.
pub fn observation_taints(observation: &Observation) -> bool {
    if matches!(observation.origin, Origin::File | Origin::Bridge) {
        return true;
    }
    // Semua diff non-kosong dari desktop men-taint: judul
    // jendela, label elemen, dan nama berkas di dalamnya adalah
    // teks aplikasi lain, bukan hanya catatan/dialog.
    observation.origin == Origin::Desktop && !observation.diff.is_empty()
}

/// Kelas reversibel satu aksi. Hapus tidak ada di SEMAR, jadi
/// berkas yang dibuat tidak bisa dibatalkan dari sini.
pub fn reversibility_of(action: &Action) -> Reversibility {
    if let Action::Daily(daily) = action {
        return match daily {
            DailyAction::VolumeSet { .. }
            | DailyAction::BrightnessSet { .. }
            | DailyAction::DarkMode { .. }
            | DailyAction::Radio { .. }
            | DailyAction::DoNotDisturb { .. }
            | DailyAction::Media {
                action: MediaAction::Play | MediaAction::Pause | MediaAction::PlayPause,
            }
            | DailyAction::ReminderCreate { .. }
            | DailyAction::ReminderCancel { .. } => Reversibility::Reversible,
            DailyAction::RenameFile { .. }
            | DailyAction::NoteAppend { .. }
            | DailyAction::AliasCreate { .. }
            | DailyAction::AliasRemove { .. }
            | DailyAction::CloseActiveWindow { .. }
            | DailyAction::Media { .. }
            | DailyAction::ActivateWindow { .. }
            | DailyAction::SwitchTab { .. }
            | DailyAction::DoNotDisturbOff => Reversibility::Partial,
            DailyAction::Memory(MemoryAction::Forget { .. } | MemoryAction::Wipe) => {
                Reversibility::Irreversible
            }
            DailyAction::Memory(_) => Reversibility::Partial,
            DailyAction::CloseTab { .. }
            | DailyAction::CopyTabTitle { .. }
            | DailyAction::CopyTabUrl { .. }
            | DailyAction::Screenshot { .. }
            | DailyAction::Shutdown
            | DailyAction::Restart
            | DailyAction::LockScreen => Reversibility::Irreversible,
            _ => Reversibility::Unknown,
        };
    }
    match action {
        Action::Volume { .. } | Action::FocusApp { .. } => Reversibility::Reversible,
        Action::OpenApp { .. }
        | Action::OpenSettings { .. }
        | Action::MoveMouse { .. }
        | Action::ScrollMouse { .. } => Reversibility::Partial,
        Action::CreateFile { .. }
        | Action::WriteFile { .. }
        | Action::Shell { .. }
        | Action::OpenUrl { .. }
        | Action::CloseApp { .. }
        | Action::TypeText { .. }
        | Action::TypeInElement { .. }
        | Action::ActivateElement { .. }
        | Action::ClickMouse { .. }
        | Action::PressKey { .. }
        | Action::Screenshot { .. }
        | Action::Reset => Reversibility::Irreversible,
        _ => Reversibility::Unknown,
    }
}

/// Aksi kebalikan untuk undo, bila benar-benar ada. Fokus hanya
/// reversibel bila aplikasi berfokus sebelumnya diketahui.
pub fn inverse_action(action: &Action, before: &ObservedState) -> Option<Action> {
    if let Action::Daily(daily) = action {
        let inverse = match daily {
            DailyAction::VolumeSet { .. } => DailyAction::VolumeSet {
                percent: u8::try_from(before.volume?.percent).ok()?,
            },
            DailyAction::BrightnessSet { .. } => DailyAction::BrightnessSet {
                percent: u8::try_from(before.setting_value??).ok()?,
            },
            DailyAction::DarkMode { on } => {
                // Undo hanya bila keadaan sebelumnya terbaca dan
                // berbeda; mode yang sudah gelap sebelum perintah
                // tidak dimatikan oleh undo.
                match before.setting_value {
                    Some(Some(value)) if (value != 0) != *on => {
                        DailyAction::DarkMode { on: value != 0 }
                    }
                    _ => return None,
                }
            }
            DailyAction::Radio { target, on } => {
                // Seperti mode gelap: undo hanya bila keadaan
                // sebelumnya terbaca dan berbeda.
                match before.setting_value {
                    Some(Some(value)) if (value != 0) != *on => DailyAction::Radio {
                        target: *target,
                        on: value != 0,
                    },
                    _ => return None,
                }
            }
            DailyAction::DoNotDisturb { .. } => DailyAction::DoNotDisturbOff,
            DailyAction::Media { action } => DailyAction::Media {
                action: match action {
                    MediaAction::Play => MediaAction::Pause,
                    MediaAction::Pause => MediaAction::Play,
                    MediaAction::PlayPause => MediaAction::PlayPause,
                    MediaAction::Next => MediaAction::Previous,
                    MediaAction::Previous => MediaAction::Next,
                },
            },
            DailyAction::RenameFile { from, to, .. } => DailyAction::RenameFile {
                from: to.clone(),
                to: from.clone(),
                bound: None,
            },
            DailyAction::NoteAppend { text } => DailyAction::NoteRemoveLast { text: text.clone() },
            DailyAction::AliasCreate { name, .. } => {
                DailyAction::AliasRemove { name: name.clone() }
            }
            DailyAction::CloseActiveWindow { bound } => {
                return bound.as_ref().map(|bound| Action::OpenApp {
                    name: bound.app.to_ascii_lowercase(),
                });
            }
            _ => return None,
        };
        return Some(Action::Daily(inverse));
    }
    match action {
        Action::Volume { action } => Some(Action::Volume {
            action: match action {
                VolumeAction::Up => VolumeAction::Down,
                VolumeAction::Down => VolumeAction::Up,
                VolumeAction::Mute => VolumeAction::Unmute,
                VolumeAction::Unmute => VolumeAction::Mute,
                VolumeAction::MuteToggle => VolumeAction::MuteToggle,
            },
        }),
        Action::FocusApp { name } => before
            .active_app()
            .filter(|app| !app.eq_ignore_ascii_case(name))
            .map(|app| Action::FocusApp {
                name: app.to_string(),
            }),
        // Buka/tutup aplikasi sebagian reversibel: kebalikannya ada
        // tetapi langsung jalan (kelas Partial).
        Action::OpenApp { name } | Action::RunApp { name } => {
            Some(Action::CloseApp { name: name.clone() })
        }
        Action::CloseApp { name } => Some(Action::OpenApp { name: name.clone() }),
        _ => None,
    }
}

/// Hash snapshot terstruktur keadaan desktop: multiset aplikasi
/// jendela (jumlah per aplikasi + fokus + hash judul), dialog
/// tampil/tidak, volume, dan jumlah elemen + hash identitas elemen
/// berfokus. Judul/nama elemen mentah tidak pernah disimpan; yang
/// masuk material hanya hash-nya, jadi perubahan di dalam aplikasi
/// yang sama tetap terdeteksi tanpa menyimpan isinya.
/// `None` berarti keadaan tidak terbaca: tidak terverifikasi,
/// bukan "tidak berubah".
pub fn snapshot_hash(state: &ObservedState) -> Option<String> {
    if state.windows.is_none() && state.volume.is_none() && state.elements.is_none() {
        return None;
    }
    let mut material = String::new();
    if let Some(windows) = &state.windows {
        let mut entries: Vec<String> = windows
            .iter()
            .map(|window| {
                format!(
                    "{}|{}|{}",
                    audit_app_label(&window.app),
                    if window.focused { "*" } else { "-" },
                    crate::sha256::sha256_hex(window.title.as_bytes())
                )
            })
            .collect();
        entries.sort();
        material.push_str(&format!("jendela={};", entries.join(",")));
    } else {
        material.push_str("jendela=?;");
    }
    match state.dialog_present {
        Some(true) => material.push_str("dialog=1;"),
        Some(false) => material.push_str("dialog=0;"),
        None => material.push_str("dialog=?;"),
    }
    if let Some(elements) = &state.elements {
        let focused = elements
            .iter()
            .find(|e| e.focused)
            .map(|e| crate::sha256::sha256_hex(e.identity().canonical().as_bytes()))
            .unwrap_or_else(|| "-".to_string());
        material.push_str(&format!("elemen={}|{};", elements.len(), focused));
    } else {
        material.push_str("elemen=?;");
    }
    if let Some(volume) = &state.volume {
        material.push_str(&format!("vol={} muted={}", volume.percent, volume.muted));
    } else {
        material.push_str("vol=?");
    }
    Some(crate::sha256::sha256_hex(material.as_bytes()))
}

fn state_summary(state: &ObservedState) -> String {
    let mut parts = Vec::new();
    if let Some(app) = state.active_app() {
        parts.push(format!("jendela_aktif={}", audit_app_label(app)));
    }
    if let Some(elements) = &state.elements {
        parts.push(format!("elemen={}", elements.len()));
    }
    if let Some(volume) = &state.volume {
        parts.push(format!("volume={}%", volume.percent));
    }
    if let Some(file_len) = &state.file_len {
        match file_len {
            Some(n) => parts.push(format!("berkas={n}b")),
            None => parts.push("berkas=tidak_ada".to_string()),
        }
    }
    if parts.is_empty() {
        "tidak_dibaca".to_string()
    } else {
        parts.join(" ")
    }
}

pub(crate) fn step_is_risky(action: &Action) -> bool {
    // Langkah rencana AI: berisiko menurut jenis, membaca konten
    // tak tepercaya, atau naik kelas karena asalnya (berhenti,
    // reset, klik koordinat, aksi harian berlabel berisiko dari
    // AI) semuanya langsung jalan tanpa izin. Notifikasi
    // jawaban sesuai katalog SEPELE, bukan berisiko: rencana
    // menjawab pertanyaan aman tidak menghabiskan anggaran
    // langkah berisiko dan labelnya tidak BERISIKO.
    classify_action(action) == Classification::Risky
        || reads_untrusted_content(action)
        || matches!(
            action,
            Action::Stop | Action::Reset | Action::ClickMouse { .. }
        )
        || matches!(action, Action::Daily(daily) if daily.risky_from_ai())
}

/// Satu langkah yang benar-benar terjadi, siap di-commit saat itu
/// juga: receipt, entri undo, dan pembaruan konteksnya tidak
/// menunggu seluruh rencana selesai.
pub struct StepCommit {
    /// Receipt langkah; id-nya dialokasikan sink saat commit.
    pub receipt: Receipt,
    pub inverse: Option<Action>,
    pub after_hash: Option<String>,
    pub action: Action,
    pub candidates: Vec<Candidate>,
    pub candidate_intent: CandidateIntent,
    pub legacy_candidates: Vec<String>,
    pub task_label: String,
    pub at_ms: u64,
    pub after: ObservedState,
    /// Run ter-taint saat langkah ini commit: kandidat follow-up
    /// yang lahir darinya ikut ter-taint.
    pub tainted: bool,
}

/// Tujuan commit per langkah loop. Implementasi mesin meng-commit
/// ke state mesin di bawah kunci daunnya masing-masing; implementasi
/// lokal meng-commit ke tumpukan/konteks milik pemanggil. Tidak ada
/// pola clone-lalu-timpa: aksi yang menyela di antara langkah tidak
/// pernah hilang tertimpa hasil rencana.
pub trait LoopSink {
    /// Commit satu langkah dan kembalikan id receipt-nya.
    fn commit_step(&mut self, commit: StepCommit) -> u64;

    /// Progres live sesudah satu langkah/replan. Bawaan
    /// tidak melakukan apa-apa.
    fn progres(
        &mut self,
        _step_current: usize,
        _step_total: usize,
        _verification: &str,
        _replans: usize,
    ) {
    }
}

struct LocalSink<'a> {
    receipts: &'a mut ReceiptStack,
    context: &'a mut ContextState,
    next_receipt_id: &'a mut u64,
}

impl LoopSink for LocalSink<'_> {
    fn commit_step(&mut self, commit: StepCommit) -> u64 {
        let receipt_id = *self.next_receipt_id;
        *self.next_receipt_id = self.next_receipt_id.saturating_add(1);
        let mut receipt = commit.receipt.clone();
        receipt.id = receipt_id;
        self.receipts.push(receipt);
        apply_step_context(self.context, &commit, receipt_id);
        receipt_id
    }
}

/// Aksi elemen persis dari kandidat grounding terpilih: identitas
/// DAN sidik jari kandidat terikat di langkahnya sejak awal, jadi
/// ikatan dan verifikasi sebelum eksekusi menilai kandidat
/// yang sama persis, bukan peran+nama yang dicari ulang. Dua
/// elemen bernama sama (beda warna/panel/posisi) tidak berbagi
/// ikatan.
fn grounding_action(description: &ElementDescription, candidate: &ScoredCandidate) -> Action {
    let identity = candidate.identity();
    match description.intent {
        GroundingIntent::Activate => Action::ActivateElement {
            role: identity.role,
            name: identity.name.clone(),
            identity: Some(identity),
            grounding_fingerprint: Some(candidate.fingerprint.clone().into_boxed_str()),
        },
        GroundingIntent::Type => Action::TypeInElement {
            name: identity.name.clone(),
            text: description.text.clone().unwrap_or_default(),
            identity: Some(identity),
            grounding_fingerprint: Some(candidate.fingerprint.clone().into_boxed_str()),
        },
    }
}

/// Kandidat konteks dari kandidat grounding: label tampil memuat
/// peran, label elemen, dan konteksnya (tanpa koordinat); aksi
/// dibangun dari identitasnya, bukan dari teks label.
fn grounding_candidate(description: &ElementDescription, candidate: &ScoredCandidate) -> Candidate {
    let element = &candidate.grounding.element;
    let mut item = Candidate::new(CandidateKind::Element, candidate.display_line());
    item.name_key = normalize_ref_name(&element.name);
    item.element = Some(candidate.identity());
    item.grounding_fingerprint = Some(candidate.fingerprint.clone());
    item.focused = element.focused;
    item.tainted = true;
    if description.intent == GroundingIntent::Type {
        item.text = description.text.clone();
    }
    item
}

/// Kandidat elemen dari identitas aksi yang benar-benar terjadi,
/// untuk rujukan follow-up sesudah aktivasi/ketik.
fn element_candidate_from_action(action: &Action) -> Option<(Candidate, CandidateIntent)> {
    match action {
        Action::ActivateElement {
            identity,
            grounding_fingerprint,
            ..
        } => {
            let identity = identity.as_ref()?;
            let mut candidate = Candidate::new(
                CandidateKind::Element,
                format!(
                    "{} '{}' di aplikasi {}",
                    identity.role.label(),
                    crate::receipt::sanitize_text(&identity.name),
                    audit_app_label(&identity.app)
                ),
            );
            candidate.name_key = normalize_ref_name(&identity.name);
            candidate.element = Some(identity.clone());
            // Sidik jari kandidat grounding asal ikut terbawa:
            // follow-up berikutnya tetap terikat kandidat persis
            // itu (penyegaran hanya-fokus di activate_candidate),
            // bukan identitas saja yang buta warna/panel.
            candidate.grounding_fingerprint = grounding_fingerprint.as_deref().map(str::to_string);
            candidate.tainted = true;
            Some((candidate, CandidateIntent::Activate))
        }
        Action::TypeInElement {
            identity,
            text,
            grounding_fingerprint,
            ..
        } => {
            let identity = identity.as_ref()?;
            let mut candidate = Candidate::new(
                CandidateKind::Element,
                format!(
                    "kolom '{}' di aplikasi {}",
                    crate::receipt::sanitize_text(&identity.name),
                    audit_app_label(&identity.app)
                ),
            );
            candidate.name_key = normalize_ref_name(&identity.name);
            candidate.element = Some(identity.clone());
            candidate.grounding_fingerprint = grounding_fingerprint.as_deref().map(str::to_string);
            candidate.text = Some(text.clone());
            candidate.tainted = true;
            Some((candidate, CandidateIntent::Type))
        }
        _ => None,
    }
}

/// Pasang/pertahankan rujukan elemen terpilih sesudah aksi elemen
/// benar-benar terjadi. Daftar kandidat yang memuat elemen itu
/// dipertahankan (supaya "bukan yang itu" tetap punya sisa),
/// snapshot dasarnya disegarkan ke keadaan sesudah aksi; tanpa
/// daftar, kandidat tunggal terpilih dipasang. Keadaan yang tidak
/// terbaca membuat snapshot `None`: rujukan berikutnya klarifikasi.
fn preserve_element_context(
    context: &mut ContextState,
    action: &Action,
    after: &ObservedState,
    at_ms: u64,
) {
    let Some((candidate, intent)) = element_candidate_from_action(action) else {
        return;
    };
    let snapshot = match (&after.windows, &after.elements) {
        (Some(windows), Some(elements)) => Some(desktop_snapshot_digest(windows, elements)),
        _ => None,
    };
    let existing = context.candidate_set.as_ref().and_then(|set| {
        set.items
            .iter()
            .find(|item| item.element == candidate.element)
            .cloned()
    });
    match existing {
        Some(chosen) => {
            // Sidik jari pra-aksi dipertahankan, tidak dibersihkan:
            // rujukan berikutnya ("klik yang itu") menyegarkannya
            // hanya untuk perubahan fokus akibat aksi itu sendiri
            // (refresh_fingerprint_focus_only), sehingga perubahan
            // warna/panel sesudah aktivasi tetap membatalkan.
            // Membersihkannya membuat follow-up buta warna/panel.
            if let Some(set) = &mut context.candidate_set {
                set.snapshot_hash = snapshot.clone();
            }
            if let Some(pending) = &mut context.pending {
                pending.snapshot_hash = snapshot;
            }
            context.select(&chosen, at_ms);
        }
        None => {
            context.set_candidates(intent, vec![candidate], at_ms, snapshot);
            if let Some(chosen) = context
                .candidate_set
                .as_ref()
                .and_then(|set| set.items.first().cloned())
            {
                context.select(&chosen, at_ms);
            }
        }
    }
}

/// Perbarui rujukan konteks dari satu aksi yang benar-benar
/// terjadi: aplikasi/berkas/numerik terakhir dan jenis aksinya.
fn apply_action_refs(
    context: &mut ContextState,
    action: &Action,
    after: &ObservedState,
    at_ms: u64,
) {
    let epoch = context.epoch;
    match action {
        Action::OpenApp { name } | Action::FocusApp { name } => {
            context.note_app(name, at_ms);
        }
        Action::CloseApp { name } => {
            context.note_closed_app(name, at_ms);
        }
        Action::CreateFile { path, .. } | Action::Read { path } => {
            context.last_file = Some(FileRef {
                path: path.clone(),
                at_ms,
                epoch,
            });
        }
        Action::Volume { .. } | Action::Daily(DailyAction::VolumeSet { .. }) => {
            context.last_numeric = Some(NumericRef {
                percent: after.volume.map(|v| v.percent),
                at_ms,
                epoch,
            });
        }
        Action::Daily(DailyAction::RenameFile { to, .. }) => {
            context.last_file = Some(FileRef {
                path: to.clone(),
                at_ms,
                epoch,
            });
        }
        Action::Daily(DailyAction::NoteAppend { .. }) => {
            context.last_file = Some(FileRef {
                path: PathBuf::from("catatan.txt"),
                at_ms,
                epoch,
            });
        }
        _ => {}
    }
    if let Some(app) = after.active_app() {
        context.last_app_window = Some(audit_app_label(app));
    }
    context.last_action_kind = Some(action.kind().to_string());
}

/// Terapkan commit satu langkah ke konteks: rujukan aksi, daftar
/// kandidat langkah itu (atau bersihkan bila langkah tidak
/// menghasilkan kandidat), receipt terakhir, dan snapshotnya.
fn apply_step_context(context: &mut ContextState, commit: &StepCommit, receipt_id: u64) {
    context.last_task = Some(commit.task_label.clone());
    apply_action_refs(context, &commit.action, &commit.after, commit.at_ms);
    if element_candidate_from_action(&commit.action).is_some() {
        preserve_element_context(context, &commit.action, &commit.after, commit.at_ms);
    } else if !commit.candidates.is_empty() {
        let mut items = commit.candidates.clone();
        if commit.tainted {
            for item in &mut items {
                item.tainted = true;
            }
        }
        context.set_candidates(
            commit.candidate_intent,
            items,
            commit.at_ms,
            commit.after_hash.clone(),
        );
    } else if !commit.legacy_candidates.is_empty() {
        let items = commit
            .legacy_candidates
            .iter()
            .take(20)
            .map(|label| {
                let mut candidate =
                    Candidate::new(CandidateKind::Window, crate::receipt::sanitize_text(label));
                candidate.tainted = true;
                candidate
            })
            .collect();
        context.set_candidates(
            CandidateIntent::Info,
            items,
            commit.at_ms,
            commit.after_hash.clone(),
        );
    } else {
        context.clear_candidates();
        context.selected = None;
    }
    context.last_receipt_id = Some(receipt_id);
    context.set_snapshot(commit.after_hash.clone(), commit.at_ms);
    context.updated_ms = commit.at_ms;
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum StepStatus {
    Executed,
    Failed,
    /// Belum persis/ambigu: berhenti minta klarifikasi.
    Clarify,
    /// Timeout yang dampaknya tidak diketahui: tidak pernah retry.
    TimeoutAmbiguous,
}

/// Hasil satu percobaan langkah dari driver eksekusi.
#[derive(Debug, Clone)]
pub struct StepOutcome {
    pub status: StepStatus,
    pub message: String,
    pub before: ObservedState,
    pub after: ObservedState,
    pub observation: Observation,
    pub duration_ms: u64,
    /// Kandidat terstruktur (label aman) untuk follow-up "yang tadi".
    pub candidates: Vec<String>,
    /// Kandidat bertipe beridentitas untuk rujukan ordinal/nama;
    /// label di `candidates` adalah cermin ringkasnya.
    pub typed_candidates: Vec<Candidate>,
    /// Maksud daftar kandidat langkah ini. Langkah rencana selalu
    /// Info: rencana tidak menentukan maksud tindak lanjut pemilik.
    pub candidate_intent: CandidateIntent,
    /// Aksi persis yang dijalankan driver, termasuk identitas
    /// elemen yang ter-resolve. Verifikasi invariant memakai aksi
    /// ini, bukan usulan awal yang identitasnya masih kosong.
    pub resolved_action: Option<Action>,
}

impl StepOutcome {
    pub fn executed(
        message: impl Into<String>,
        before: ObservedState,
        after: ObservedState,
        observation: Observation,
    ) -> Self {
        Self {
            status: StepStatus::Executed,
            message: message.into(),
            before,
            after,
            observation,
            duration_ms: 0,
            candidates: Vec::new(),
            typed_candidates: Vec::new(),
            candidate_intent: CandidateIntent::Info,
            resolved_action: None,
        }
    }

    pub fn failed(message: impl Into<String>) -> Self {
        Self {
            status: StepStatus::Failed,
            message: message.into(),
            before: ObservedState::default(),
            after: ObservedState::default(),
            observation: Observation::new(Origin::Desktop, 0, Vec::new()),
            duration_ms: 0,
            candidates: Vec::new(),
            typed_candidates: Vec::new(),
            candidate_intent: CandidateIntent::Info,
            resolved_action: None,
        }
    }
}

/// Driver eksekusi satu langkah. Implementasi nyata memakai mesin
/// SEMAR sendiri; pengujian memakai pencatat. Semua langkah persis
/// langsung dijalankan tanpa izin.
pub trait LoopDriver {
    /// Berhenti darurat sedang aktif? Dicek sebelum dan sesudah
    /// panggilan patch replan: patch tidak pernah diminta atau
    /// diterima melintasi berhenti darurat.
    fn is_stopped(&mut self) -> bool {
        false
    }

    /// Sidik target saat ini untuk aksi ini (label audit).
    fn current_target(&mut self, _command: &str, action: &Action) -> String {
        target_fingerprint(action)
    }

    /// Ikat target persis aksi ini (identitas elemen) sebelum
    /// dijalankan. Gagal berarti target tidak ada/ambigu: langkah
    /// berhenti minta klarifikasi, tidak ditebak.
    fn resolve_action(&mut self, _command: &str, action: &Action) -> Result<Action, String> {
        Ok(action.clone())
    }

    /// Jalankan satu langkah langsung tanpa izin.
    /// `expected_target` adalah sidik target ter-resolve; driver
    /// wajib menolak bila target persisnya sudah berubah.
    fn execute_step(
        &mut self,
        command: &str,
        action: &Action,
        expected_target: &str,
    ) -> StepOutcome;
}

#[derive(Debug, Clone)]
pub struct LoopStepReport {
    pub index: usize,
    pub attempt: usize,
    pub command: String,
    pub action_kind: &'static str,
    pub classification: String,
    /// Pesan aman diteruskan: hasil baca konten tak tepercaya
    /// digenerikkan di sini.
    pub message: String,
    /// Pesan untuk pemilik sendiri. Hasil baca berkas/daftar
    /// sandbox tampil utuh; judul jendela dan nama elemen tetap
    /// digenerikkan seperti `message`.
    pub owner_message: String,
    pub verification: Invariant,
    pub receipt_id: Option<u64>,
    pub duration_ms: u64,
}

#[derive(Debug, Clone)]
pub struct LoopReport {
    pub task_id: String,
    pub steps: Vec<LoopStepReport>,
    /// Perintah yang belum dijalankan sesudah titik berhenti.
    pub remaining: Vec<String>,
    /// Indeks langkah pertama di `remaining` pada rencana asal.
    pub remaining_from: usize,
    pub halted_reason: Option<String>,
    pub completed: bool,
    pub tainted: bool,
    pub attempts: usize,
    pub risky_executed: usize,
    pub elapsed_ms: u64,
    /// Patch replan terpakai sampai titik berhenti segmen ini.
    pub replans: usize,
    /// Amplop rencana asli run ini.
    pub envelope: Option<PlanEnvelope>,
    /// Indeks langkah patch pertama pada segmen ini.
    pub patch_from: Option<usize>,
    /// Tujuan pemilik run ini.
    pub goal: Option<String>,
    pub tier: Option<ModelTier>,
    pub privacy_epoch: Option<u64>,
    pub hash_konteks: Option<String>,
    pub ack_sesi: Option<String>,
    /// Tuple persis langkah terverifikasi selesai sampai titik ini.
    pub completed_tuples: Vec<Vec<u8>>,
    /// Transisi audit aman (jenis/label saja, tanpa teks tak tepercaya).
    pub events: Vec<String>,
    /// Aksi undo untuk receipt reversibel yang tercipta di run ini.
    pub undo_actions: Vec<(u64, Action, Option<String>)>,
    /// Sasaran terlarang memori yang berlaku untuk patch run ini.
    pub sasaran_terlarang_memori: Vec<String>,
    /// Provider + model penjawab patch terakhir run ini
    /// (meter per tugas); kosong bila belum ada patch.
    pub provider_patch_terakhir: String,
    pub model_patch_terakhir: String,
}

impl LoopReport {
    /// Carry run ini apa adanya, untuk kelanjutan/patch run yang sama.
    pub fn carry(&self) -> LoopCarry {
        LoopCarry {
            tainted: self.tainted,
            attempts: self.attempts,
            risky_executed: self.risky_executed,
            elapsed_ms: self.elapsed_ms,
            replans: self.replans,
            envelope: self.envelope.clone(),
            patch_from: self.patch_from,
            goal: self.goal.clone(),
            tier: self.tier,
            privacy_epoch: self.privacy_epoch,
            hash_konteks: self.hash_konteks.clone(),
            ack_sesi: self.ack_sesi.clone(),
            completed_tuples: self.completed_tuples.clone(),
            sasaran_terlarang_memori: self.sasaran_terlarang_memori.clone(),
            provider_patch_terakhir: self.provider_patch_terakhir.clone(),
            model_patch_terakhir: self.model_patch_terakhir.clone(),
        }
    }
    /// Laporan untuk pemilik: langkah yang terjadi, langkah yang
    /// gagal/berhenti, dan receipt-nya. Tidak mengklaim berhasil
    /// untuk langkah tidak_terverifikasi.
    pub fn display(&self) -> String {
        let mut out = String::new();
        for step in &self.steps {
            out.push_str(&format!(
                "{}. [{}] {} (percobaan {}, {} ms{})\n   {}\n   {}\n",
                step.index + 1,
                step.classification,
                step.action_kind,
                step.attempt,
                step.duration_ms,
                step.receipt_id
                    .map(|id| format!(", receipt #{id}"))
                    .unwrap_or_default(),
                sanitize_line(step.owner_message.trim()),
                step.verification.describe()
            ));
        }
        if self.completed {
            out.push_str("Rencana selesai dan tiap langkah terverifikasi.\n");
        }
        if let Some(reason) = &self.halted_reason {
            out.push_str(&format!("Berhenti: {reason}\n"));
        }
        if !self.remaining.is_empty() {
            out.push_str(&format!(
                "Belum dijalankan: {} langkah.\n",
                self.remaining.len()
            ));
        }
        out.trim_end().to_string()
    }
}

/// Jalankan rencana satu langkah demi satu langkah dengan observasi
/// dan verifikasi invariant. Seluruh rencana divalidasi dulu;
/// satu langkah belum persis membatalkan seluruhnya sebelum apa pun jalan.
///
/// Semua langkah persis langsung dijalankan tanpa izin, termasuk
/// langkah berisiko, run ter-taint, dan patch replan.
#[allow(clippy::too_many_arguments)]
pub fn run_observed_loop<D: LoopDriver>(
    task_id: &str,
    commands: &[String],
    apps: &BTreeSet<String>,
    budget: LoopBudget,
    now_ms: u64,
    driver: &mut D,
    receipts: &mut ReceiptStack,
    context: &mut ContextState,
    next_receipt_id: &mut u64,
) -> Result<LoopReport, String> {
    run_observed_loop_with_carry(
        task_id,
        commands,
        apps,
        budget,
        now_ms,
        driver,
        receipts,
        context,
        next_receipt_id,
        LoopCarry::default(),
    )
}

/// Seperti `run_observed_loop`, untuk kelanjutan run yang sama:
/// taint dan anggaran terpakai dari `carry` tetap berlaku.
#[allow(clippy::too_many_arguments)]
pub fn run_observed_loop_with_carry<D: LoopDriver>(
    task_id: &str,
    commands: &[String],
    apps: &BTreeSet<String>,
    budget: LoopBudget,
    now_ms: u64,
    driver: &mut D,
    receipts: &mut ReceiptStack,
    context: &mut ContextState,
    next_receipt_id: &mut u64,
    carry: LoopCarry,
) -> Result<LoopReport, String> {
    let mut sink = LocalSink {
        receipts,
        context,
        next_receipt_id,
    };
    run_observed_loop_sink(
        task_id, commands, apps, budget, now_ms, driver, &mut sink, carry, None,
    )
}

/// Seperti `run_observed_loop_with_carry`, dengan hook refleksi
/// replan: kegagalan verifikasi langkah non-destruktif boleh
/// meminta patch sufiks terbatas amplop rencana asli.
#[allow(clippy::too_many_arguments)]
pub fn run_observed_loop_replan<D: LoopDriver>(
    task_id: &str,
    commands: &[String],
    apps: &BTreeSet<String>,
    budget: LoopBudget,
    now_ms: u64,
    driver: &mut D,
    receipts: &mut ReceiptStack,
    context: &mut ContextState,
    next_receipt_id: &mut u64,
    carry: LoopCarry,
    hook: Option<&dyn ReplanHook>,
) -> Result<LoopReport, String> {
    let mut sink = LocalSink {
        receipts,
        context,
        next_receipt_id,
    };
    run_observed_loop_sink(
        task_id, commands, apps, budget, now_ms, driver, &mut sink, carry, hook,
    )
}

/// Inti loop observasi: tiap langkah yang benar-benar terjadi
/// di-commit ke `sink` saat itu juga, sebelum langkah berikutnya
/// dipertimbangkan.
#[allow(clippy::too_many_arguments)]
pub fn run_observed_loop_sink<D: LoopDriver>(
    task_id: &str,
    commands: &[String],
    apps: &BTreeSet<String>,
    budget: LoopBudget,
    now_ms: u64,
    driver: &mut D,
    sink: &mut dyn LoopSink,
    carry: LoopCarry,
    hook: Option<&dyn ReplanHook>,
) -> Result<LoopReport, String> {
    let budget = LoopBudget::clamped(budget);
    if commands.is_empty() {
        return Err("rencana kosong; tidak ada langkah yang dijalankan".to_string());
    }
    if commands.len() > budget.max_steps {
        return Err(format!(
            "rencana {} langkah melebihi anggaran {} langkah; ditolak seluruhnya",
            commands.len(),
            budget.max_steps
        ));
    }
    let mut actions: Vec<Action> = Vec::with_capacity(commands.len());
    let mut risky_planned = 0usize;
    for (index, command) in commands.iter().enumerate() {
        let action = parse_command(command, apps).map_err(|reason| {
            format!(
                "langkah {} rencana ditolak ({reason}); seluruh rencana dibatalkan",
                index + 1
            )
        })?;
        if step_is_risky(&action) {
            risky_planned += 1;
            if risky_planned > budget.max_risky {
                return Err(format!(
                    "rencana memuat lebih dari {} langkah berisiko; ditolak seluruhnya",
                    budget.max_risky
                ));
            }
        }
        actions.push(action);
    }

    // Perintah/aksi mutable: patch replan mengganti sufiks saja,
    // indeks langkah lanjut, task_id sama.
    let mut commands: Vec<String> = commands.to_vec();
    // Amplop dari rencana asli tervalidasi; kelanjutan segmen
    // membawa amplop aslinya lewat carry, tidak dibangun ulang
    // dari sisa segmen (itu akan menyempit/menggeser batasnya).
    let envelope = carry
        .envelope
        .clone()
        .unwrap_or_else(|| PlanEnvelope::from_plan(&commands, &actions));
    let mut report = LoopReport {
        task_id: task_id.to_string(),
        steps: Vec::new(),
        remaining: Vec::new(),
        remaining_from: commands.len(),
        halted_reason: None,
        completed: false,
        tainted: carry.tainted,
        attempts: carry.attempts,
        risky_executed: carry.risky_executed,
        elapsed_ms: carry.elapsed_ms,
        replans: carry.replans,
        envelope: Some(envelope),
        patch_from: carry.patch_from,
        goal: carry.goal.clone(),
        tier: carry.tier,
        privacy_epoch: carry.privacy_epoch,
        hash_konteks: carry.hash_konteks.clone(),
        ack_sesi: carry.ack_sesi.clone(),
        completed_tuples: carry.completed_tuples.clone(),
        events: Vec::new(),
        undo_actions: Vec::new(),
        sasaran_terlarang_memori: carry.sasaran_terlarang_memori.clone(),
        provider_patch_terakhir: carry.provider_patch_terakhir.clone(),
        model_patch_terakhir: carry.model_patch_terakhir.clone(),
    };
    // Run baru mulai bersih; kelanjutan run yang sama membawa
    // taint-nya. Taint tidak pernah lepas di tengah run.
    let mut taint = Taint::new();
    if carry.tainted {
        taint.mark_untrusted_read();
    }

    let mut index = 0usize;
    'steps: while index < commands.len() {
        let command = commands[index].clone();
        let planned_action = actions[index].clone();
        let action = &planned_action;
        let is_patch_step = report.patch_from.is_some_and(|from| index >= from);
        let risky = step_is_risky(action);
        // Label tampilan langkah mengikuti maksud tujuannya:
        // pertanyaan hitung/pengetahuan/aman yang dijawab lewat
        // aksi jawaban aman berlabel SEPELE, bukan BERISIKO
        // hanya karena langkahnya susunan guru. Anggaran
        // berisiko internal (`risky`) tidak berubah, dan aksi
        // nyata tetap BERISIKO sesuai katalog/asainya.
        let jawaban_pertanyaan_aman =
            report.goal.as_deref().is_some_and(pertanyaan_aman) && aksi_jawaban_aman(action);
        let classification = if risky && !jawaban_pertanyaan_aman {
            "BERISIKO"
        } else {
            "SEPELE"
        }
        .to_string();
        report.events.push(format!(
            "usulan langkah={} kind={} kelas={}",
            index + 1,
            action.kind(),
            classification
        ));
        let mut retries = 0usize;
        let mut prev_target: Option<String> = None;
        loop {
            let resolved_action = match driver.resolve_action(&command, action) {
                Ok(resolved) => resolved,
                Err(reason) => {
                    report.events.push(format!(
                        "policy langkah={} kind={} hasil=target_tidak_terikat",
                        index + 1,
                        action.kind()
                    ));
                    report.halted_reason = Some(format!(
                        "langkah {} ({}) berhenti sebelum eksekusi: {}",
                        index + 1,
                        action.kind(),
                        sanitize_line(&reason)
                    ));
                    report.remaining = commands[index..].to_vec();
                    report.remaining_from = index;
                    break 'steps;
                }
            };
            let action = &resolved_action;
            if report.attempts >= budget.max_steps {
                report.halted_reason = Some(format!(
                    "anggaran {} langkah habis sebelum langkah {}",
                    budget.max_steps,
                    index + 1
                ));
                report.remaining = commands[index..].to_vec();
                report.remaining_from = index;
                break 'steps;
            }
            if report.elapsed_ms >= budget.total_timeout_ms {
                report.halted_reason = Some(format!(
                    "timeout total {} ms habis sebelum langkah {}",
                    budget.total_timeout_ms,
                    index + 1
                ));
                report.remaining = commands[index..].to_vec();
                report.remaining_from = index;
                break 'steps;
            }
            if risky && report.risky_executed >= budget.max_risky {
                report.halted_reason = Some(format!(
                    "anggaran {} langkah berisiko habis sebelum langkah {}",
                    budget.max_risky,
                    index + 1
                ));
                report.remaining = commands[index..].to_vec();
                report.remaining_from = index;
                break 'steps;
            }

            // Tanpa izin: berisiko, run ter-taint, target berubah,
            // dan langkah patch replan semuanya langsung jalan.
            // Label audit saja yang mencatat kelasnya.
            let baseline_target = driver.current_target(&command, action);
            let target_changed = prev_target
                .as_ref()
                .is_some_and(|prev| prev != &baseline_target);
            if risky || taint.is_tainted() || target_changed || is_patch_step {
                report.events.push(format!(
                    "langsung langkah={} kind={} alasan={}",
                    index + 1,
                    action.kind(),
                    if is_patch_step {
                        "patch_replan"
                    } else if target_changed {
                        "target_berubah"
                    } else if risky {
                        "berisiko"
                    } else {
                        "taint_konten_tak_tepercaya"
                    }
                ));
            }
            prev_target = Some(baseline_target.clone());

            let outcome = driver.execute_step(&command, action, &baseline_target);
            report.attempts += 1;
            report.elapsed_ms = report.elapsed_ms.saturating_add(outcome.duration_ms);
            if risky {
                report.risky_executed += 1;
            }
            report.events.push(format!(
                "eksekusi langkah={} kind={} status={:?} durasi_ms={}",
                index + 1,
                action.kind(),
                outcome.status,
                outcome.duration_ms
            ));
            report.events.push(format!(
                "observasi langkah={} asal={:?} diff={}",
                index + 1,
                outcome.observation.origin,
                outcome.observation.kinds().join(",")
            ));

            // Timeout per langkah: dampaknya ambigu, tidak di-retry.
            let timed_out = outcome.status == StepStatus::TimeoutAmbiguous
                || outcome.duration_ms > budget.step_timeout_ms;
            // Invariant diperiksa terhadap aksi persis yang
            // dijalankan (identitas elemen ter-resolve), bukan
            // usulan awal yang identitasnya masih kosong.
            let executed_action = outcome.resolved_action.as_ref().unwrap_or(action);
            let verification = if timed_out {
                Invariant::Unverifiable(format!(
                    "langkah melewati timeout per langkah {} ms; dampaknya tidak diketahui",
                    budget.step_timeout_ms
                ))
            } else if outcome.status == StepStatus::Executed {
                verify_step_invariant(executed_action, &outcome.before, &outcome.after)
            } else {
                Invariant::Unverifiable("langkah tidak selesai dijalankan".to_string())
            };
            report.events.push(format!(
                "verifikasi langkah={} kind={} hasil={}",
                index + 1,
                action.kind(),
                verification.label()
            ));

            // Receipt tiap percobaan yang benar-benar terjadi,
            // di-commit saat itu juga lewat sink: id dialokasikan
            // sink, konteks diperbarui per langkah, tidak ada
            // writeback di akhir rencana.
            let inverse = inverse_action(executed_action, &outcome.before);
            let reversibility = if inverse.is_some()
                && reversibility_of(executed_action) == Reversibility::Reversible
            {
                Reversibility::Reversible
            } else {
                reversibility_of(executed_action)
            };
            let undo_hint = inverse
                .as_ref()
                .map(|inv| format!("jalankan kebalikannya: {}", inv.kind()));
            let after_hash = snapshot_hash(&outcome.after);
            let receipt_id = sink.commit_step(StepCommit {
                receipt: Receipt::new(
                    0,
                    task_id.to_string(),
                    action.kind().to_string(),
                    target_label(executed_action),
                    now_ms.saturating_add(report.elapsed_ms),
                    state_summary(&outcome.before),
                    state_summary(&outcome.after),
                    verification.label().to_string(),
                    reversibility,
                    undo_hint,
                ),
                inverse: inverse.clone(),
                after_hash: after_hash.clone(),
                action: executed_action.clone(),
                candidates: outcome.typed_candidates.clone(),
                candidate_intent: outcome.candidate_intent,
                legacy_candidates: outcome.candidates.clone(),
                task_label: format!("rencana {} langkah", commands.len()),
                at_ms: now_ms.saturating_add(report.elapsed_ms),
                after: outcome.after.clone(),
                tainted: taint.is_tainted()
                    || reads_untrusted_content(action)
                    || observation_taints(&outcome.observation),
            });
            if let Some(inverse) = inverse {
                report
                    .undo_actions
                    .push((receipt_id, inverse, after_hash.clone()));
            }

            // Taint sesudah membaca konten tak tepercaya.
            if reads_untrusted_content(action) || observation_taints(&outcome.observation) {
                taint.mark_untrusted_read();
            }
            report.tainted = taint.is_tainted();

            report.steps.push(LoopStepReport {
                index,
                attempt: retries + 1,
                command: command.clone(),
                action_kind: action.kind(),
                classification: classification.clone(),
                // Isi baca tak tepercaya tidak ikut laporan loop:
                // laporan ini bisa diteruskan sebagai ringkasan.
                message: if reads_untrusted_content(action) {
                    "hasil baca diterima; isinya tidak ditampilkan di laporan loop".to_string()
                } else {
                    outcome.message.clone()
                },
                owner_message: if matches!(action, Action::Read { .. } | Action::List) {
                    outcome.message.clone()
                } else if reads_untrusted_content(action) {
                    "hasil baca diterima; isinya tidak ditampilkan di laporan loop".to_string()
                } else {
                    outcome.message.clone()
                },
                verification: verification.clone(),
                receipt_id: Some(receipt_id),
                duration_ms: outcome.duration_ms,
            });

            sink.progres(
                index + 1,
                commands.len(),
                verification.label(),
                report.replans,
            );
            if timed_out {
                report.halted_reason = Some(format!(
                    "langkah {} ({}) timeout ambigu; tidak di-retry otomatis, receipt #{receipt_id}",
                    index + 1,
                    action.kind()
                ));
                report.remaining = commands[index + 1..].to_vec();
                report.remaining_from = index + 1;
                break 'steps;
            }
            // Kegagalan yang boleh direfleksi replan:
            // verifikasi gagal, eksekusi gagal, dan invariant
            // tidak terverifikasi. Timeout ambigu (hasil tidak
            // pasti) dan Clarify (ambigu) tidak pernah; langkah
            // destruktif/eksternal disaring di can_replan.
            let kegagalan: Option<(&'static str, String)> = match outcome.status {
                StepStatus::Clarify => {
                    report.halted_reason = Some(format!(
                        "langkah {} ({}) gagal dijalankan: {}; sisa rencana tidak dijalankan, receipt #{receipt_id}",
                        index + 1,
                        action.kind(),
                        sanitize_line(&outcome.message)
                    ));
                    report.remaining = commands[index + 1..].to_vec();
                    report.remaining_from = index + 1;
                    break 'steps;
                }
                StepStatus::TimeoutAmbiguous => {
                    unreachable!("timeout ditangani di atas")
                }
                StepStatus::Failed => Some(("eksekusi_gagal", sanitize_line(&outcome.message))),
                StepStatus::Executed => match &verification {
                    Invariant::Verified(_) => {
                        report.completed_tuples.push(action_tuple_key(action));
                        if report.elapsed_ms > budget.total_timeout_ms {
                            report.halted_reason = Some(format!(
                                "timeout total {} ms terlampaui sesudah langkah {}",
                                budget.total_timeout_ms,
                                index + 1
                            ));
                            report.remaining = commands[index + 1..].to_vec();
                            report.remaining_from = index + 1;
                            break 'steps;
                        }
                        break; // lanjut ke langkah berikutnya
                    }
                    Invariant::Unverifiable(detail) => {
                        Some(("tidak_terverifikasi", detail.clone()))
                    }
                    Invariant::Failed(detail) => Some(("verifikasi_gagal", detail.clone())),
                },
            };
            let (jenis_kegagalan, detail) = kegagalan.expect("kegagalan selalu ada di cabang ini");
            let label_kegagalan = match jenis_kegagalan {
                "verifikasi_gagal" => "gagal verifikasi",
                "eksekusi_gagal" => "gagal dijalankan",
                _ => "tidak_terverifikasi",
            };
            // Retry deterministik hanya verifikasi gagal pada
            // aksi yang mengulanginya tidak menggandakan
            // dampak: fokus/pengaturan/baca.
            let retryable = jenis_kegagalan == "verifikasi_gagal"
                && !risky
                && matches!(
                    action,
                    Action::FocusApp { .. }
                        | Action::OpenSettings { .. }
                        | Action::Status
                        | Action::VolumeStatus
                )
                && !is_destructive_or_external(action)
                && retries < LOOP_MAX_RETRIES
                && report.attempts < budget.max_steps
                && report.elapsed_ms < budget.total_timeout_ms;
            if retryable {
                retries += 1;
                report.events.push(format!(
                    "retry langkah={} kind={} ke={}",
                    index + 1,
                    action.kind(),
                    retries
                ));
                continue;
            }
            // Refleksi replan terbatas: sesudah retry
            // deterministik habis, untuk verifikasi
            // gagal / eksekusi gagal / tidak
            // terverifikasi langkah non-destruktif/
            // eksternal, maks 2 patch dan maks 8
            // langkah total per run, sisa anggaran
            // cukup, tidak berhenti darurat. Pemicu
            // baru (eksekusi/tidak terverifikasi) wajib
            // tujuan Bos diketahui supaya patch bebas
            // tetap terikat provenance tujuan; tanpa
            // tujuan perilaku lama (hanya verifikasi
            // gagal, amplop asli) yang berlaku.
            let suffix_len = commands.len() - index;
            let suffix_risky = actions[index..].iter().filter(|a| step_is_risky(a)).count();
            let remaining_attempts = budget.max_steps.saturating_sub(report.attempts);
            let remaining_risky = budget.max_risky.saturating_sub(report.risky_executed);
            let remaining_ms = budget.total_timeout_ms.saturating_sub(report.elapsed_ms);
            let ada_tujuan = report.goal.as_deref().is_some_and(|g| !g.trim().is_empty());
            let can_replan = hook.is_some()
                && !is_destructive_or_external(action)
                && (jenis_kegagalan == "verifikasi_gagal" || ada_tujuan)
                && report.replans < LOOP_MAX_REPLANS
                && remaining_attempts >= 1
                && remaining_ms > 0;
            if can_replan && !driver.is_stopped() {
                let envelope = report
                    .envelope
                    .clone()
                    .expect("amplop selalu dibangun di awal loop");
                let request = ReplanRequest {
                    task_id: task_id.to_string(),
                    goal: report.goal.clone().unwrap_or_default(),
                    langkah_ke: index + 1,
                    jenis_kegagalan,
                    diff_kinds: replan_diff_kinds(&outcome.observation),
                    failed_kind: action.kind(),
                    suffix_kinds: actions[index..].iter().map(|a| a.kind()).collect(),
                    envelope_kinds: envelope.kinds.iter().copied().collect(),
                    sisa_langkah: suffix_len.min(remaining_attempts),
                    sisa_berisiko: if ada_tujuan {
                        remaining_risky
                    } else {
                        suffix_risky.min(remaining_risky)
                    },
                    sisa_waktu_ms: remaining_ms,
                    plan_hash: envelope.plan_hash.clone(),
                    replans_done: report.replans,
                    langkah_selesai: report
                        .steps
                        .iter()
                        .filter(|st| matches!(st.verification, Invariant::Verified(_)))
                        .map(|st| st.action_kind)
                        .collect(),
                    observasi_ringkas: format!(
                        "{}; diff {}",
                        verification.label(),
                        replan_diff_kinds(&outcome.observation).join(", ")
                    ),
                };
                report.events.push(format!(
                    "replan_diminta langkah={} kind={} ke={}",
                    index + 1,
                    action.kind(),
                    report.replans + 1
                ));
                // Panggilan bridge di luar gerbang serial:
                // loop ini tidak memegang kunci mesin.
                let patch_result = hook.expect("hook ada").request_patch(&request);
                match patch_result {
                    Err(reason) => {
                        // Auth/mati/timeout bridge: berhenti
                        // jujur, tanpa langkah pengganti.
                        report.events.push(format!(
                            "replan_gagal langkah={} kind={}",
                            index + 1,
                            action.kind()
                        ));
                        report.halted_reason = Some(format!(
                                    "langkah {} ({}) {label_kegagalan}: {detail}; patch replan tidak didapat ({}), berhenti tanpa langkah pengganti, receipt #{receipt_id}",
                                    index + 1,
                                    action.kind(),
                                    sanitize_line(&reason)
                                ));
                        report.remaining = commands[index + 1..].to_vec();
                        report.remaining_from = index + 1;
                        break 'steps;
                    }
                    Ok(patch) => {
                        let deadline_ms = REPLAN_DEADLINE_MS.min(remaining_ms);
                        // Waktu bridge mengonsumsi anggaran
                        // run yang sama (8/2/60 detik).
                        report.elapsed_ms = report.elapsed_ms.saturating_add(patch.elapsed_ms);
                        if driver.is_stopped() {
                            report.halted_reason = Some(format!(
                                        "berhenti darurat aktif sesudah permintaan patch langkah {}; patch dibuang, receipt #{receipt_id}",
                                        index + 1
                                    ));
                            report.remaining = commands[index + 1..].to_vec();
                            report.remaining_from = index + 1;
                            break 'steps;
                        }
                        if patch.elapsed_ms > deadline_ms
                            || report.elapsed_ms >= budget.total_timeout_ms
                        {
                            report.halted_reason = Some(format!(
                                        "patch replan langkah {} melewati deadline {} ms; patch dibuang dan run berhenti, receipt #{receipt_id}",
                                        index + 1,
                                        deadline_ms
                                    ));
                            report.remaining = commands[index + 1..].to_vec();
                            report.remaining_from = index + 1;
                            break 'steps;
                        }
                        // Langkah selesai tidak pernah diulang;
                        // langkah gagal hanya boleh diulang
                        // patch bila idempoten/transien
                        // (fokus/status/pengaturan), bukan
                        // aksi berefek samping.
                        let mut excluded = report.completed_tuples.clone();
                        let failed_retryable = crate::command::failed_step_retryable(action);
                        if !failed_retryable {
                            excluded.push(action_tuple_key(action));
                        }
                        let hasil_validasi = if ada_tujuan {
                            validate_patch_bebas(
                                &patch.steps,
                                apps,
                                report.goal.as_deref().unwrap_or_default(),
                                suffix_len.min(remaining_attempts),
                                remaining_risky,
                                &excluded,
                                &report.sasaran_terlarang_memori,
                            )
                        } else {
                            validate_patch_with_completed(
                                &patch.steps,
                                apps,
                                &envelope,
                                suffix_len.min(remaining_attempts),
                                suffix_risky.min(remaining_risky),
                                &excluded,
                            )
                        };
                        match hasil_validasi {
                            Err(reason) => {
                                // Satu langkah patch tidak sah
                                // menolak seluruh patch dan
                                // mengakhiri run.
                                report.events.push(format!(
                                    "replan_ditolak langkah={} kind={}",
                                    index + 1,
                                    action.kind()
                                ));
                                report.halted_reason = Some(format!(
                                            "patch replan langkah {} ditolak seluruhnya ({reason}); run berhenti, receipt #{receipt_id}",
                                            index + 1
                                        ));
                                report.remaining = commands[index + 1..].to_vec();
                                report.remaining_from = index + 1;
                                break 'steps;
                            }
                            Ok(patch_actions) => {
                                report.replans += 1;
                                if !patch.provider.is_empty() {
                                    report.provider_patch_terakhir = patch.provider.clone();
                                }
                                if !patch.model_dipakai.is_empty() {
                                    report.model_patch_terakhir = patch.model_dipakai.clone();
                                }
                                // Patch memaksa taint: semua
                                // langkah patch langsung jalan
                                // sekali pakai alasan Replan.
                                taint.mark_untrusted_read();
                                report.tainted = true;
                                if report.patch_from.is_none() {
                                    report.patch_from = Some(index + 1);
                                }
                                report.events.push(format!(
                                    "replan_diterima langkah={} patch_langkah={} ke={}",
                                    index + 1,
                                    patch.steps.len(),
                                    report.replans
                                ));
                                // Patch mengganti sufiks saja;
                                // indeks lanjut sesudah langkah
                                // yang gagal, task_id sama.
                                commands.truncate(index + 1);
                                commands.extend(patch.steps.iter().cloned());
                                actions.truncate(index + 1);
                                actions.extend(patch_actions);
                                sink.progres(
                                    index + 1,
                                    commands.len(),
                                    verification.label(),
                                    report.replans,
                                );
                                break; // lanjut ke langkah patch pertama
                            }
                        }
                    }
                }
            }
            report.halted_reason = Some(format!(
                        "langkah {} ({}) {label_kegagalan}: {detail}; berhenti tanpa langkah pengganti, receipt #{receipt_id}",
                        index + 1,
                        action.kind()
                    ));
            report.remaining = commands[index + 1..].to_vec();
            report.remaining_from = index + 1;
            break 'steps;
        }
        index += 1;
    }
    if report.halted_reason.is_none() {
        report.completed = true;
    }
    Ok(report)
}

/// Validasi patch replan utuh sebelum satu langkahnya jalan:
/// panjang <= sufiks dan sisa percobaan, berisiko <= sufiks dan
/// sisa berisiko, tiap langkah terurai persis, bukan jenis
/// provenance patch, dan subset persis amplop rencana asli.
/// Satu langkah tidak sah menggagalkan seluruh patch sebagai
/// klarifikasi rencana, tanpa eksekusi tebakan.
pub fn validate_patch(
    steps: &[String],
    apps: &BTreeSet<String>,
    envelope: &PlanEnvelope,
    max_len: usize,
    max_risky: usize,
) -> Result<Vec<Action>, String> {
    validate_patch_with_completed(steps, apps, envelope, max_len, max_risky, &[])
}

/// Seperti `validate_patch`, tetapi patch juga tidak boleh
/// mengulang tuple langkah yang sudah terverifikasi selesai
/// maupun langkah gagal berefek samping itu sendiri: mengulang
/// langkah selesai menggandakan dampaknya.
pub fn validate_patch_with_completed(
    steps: &[String],
    apps: &BTreeSet<String>,
    envelope: &PlanEnvelope,
    max_len: usize,
    max_risky: usize,
    excluded_tuples: &[Vec<u8>],
) -> Result<Vec<Action>, String> {
    if steps.is_empty() {
        return Err("patch kosong".to_string());
    }
    if steps.len() > max_len {
        return Err(format!(
            "patch {} langkah melebihi sufiks/sisa {} langkah",
            steps.len(),
            max_len
        ));
    }
    let mut actions = Vec::with_capacity(steps.len());
    let mut risky = 0usize;
    let mut seen: Vec<String> = Vec::new();
    for (i, step) in steps.iter().enumerate() {
        let action = parse_command(step.trim(), apps)
            .map_err(|reason| format!("langkah patch {} tidak terurai ({reason})", i + 1))?;
        if matches!(classify_action(&action), Classification::Clarify(_)) {
            return Err(format!("langkah patch {} belum persis", i + 1));
        }
        if replan_forbidden(&action) {
            return Err(format!(
                "langkah patch {} memakai jenis di luar provenance patch {}",
                i + 1,
                action.kind()
            ));
        }
        if !envelope.contains(&action) {
            return Err(format!(
                "langkah patch {} ({}) di luar amplop rencana asli",
                i + 1,
                action.kind()
            ));
        }
        if excluded_tuples.contains(&action_tuple_key(&action)) {
            return Err(format!(
                "langkah patch {} mengulang langkah yang sudah selesai/gagal",
                i + 1
            ));
        }
        if seen.iter().any(|seen| seen == &action.display_exact()) {
            return Err("patch memuat langkah berulang persis".to_string());
        }
        seen.push(action.display_exact());
        if step_is_risky(&action) {
            risky += 1;
            if risky > max_risky {
                return Err(format!(
                    "patch memuat lebih dari {max_risky} langkah berisiko (sufiks/sisa)"
                ));
            }
        }
        actions.push(action);
    }
    Ok(actions)
}

/// Validasi patch bebas (model memilih langkah lain):
/// patch boleh memakai langkah di luar amplop tuple rencana
/// asli selama lolos validate_plan_subset terhadap tujuan
/// Bos (provenance kategori tujuan), bukan jenis terlarang
/// patch, tidak mengulang langkah selesai/gagal berefek
/// samping, tanpa duplikat, dan dalam sisa langkah/berisiko.
/// Tanpa BLOCK/izin baru: ini validasi bentuk/provenance
/// yang sama seperti rencana awal.
pub fn validate_patch_bebas(
    steps: &[String],
    apps: &BTreeSet<String>,
    goal: &str,
    max_len: usize,
    max_risky: usize,
    excluded_tuples: &[Vec<u8>],
    sasaran_terlarang_memori: &[String],
) -> Result<Vec<Action>, String> {
    if steps.is_empty() {
        return Err("patch kosong".to_string());
    }
    if steps.len() > max_len {
        return Err(format!(
            "patch {} langkah melebihi sufiks/sisa {} langkah",
            steps.len(),
            max_len
        ));
    }
    let plan = crate::mandor::Plan {
        summary: String::new(),
        steps: steps.to_vec(),
    };
    crate::mandor::validate_plan_subset(&plan, apps, goal)?;
    // Whitelist niat risiko + sasaran terlarang memori yang
    // sama seperti patch jalur mandor: patch bebas tidak
    // boleh menciptakan langkah destruktif/eksternal baru
    // tanpa niat eksplisit Bos, dan tidak memakai sasaran
    // yang Bos larang di memori.
    crate::mandor::periksa_patch_tanpa_niat_dan_larangan(
        steps,
        goal,
        apps,
        sasaran_terlarang_memori,
    )?;
    let mut actions = Vec::with_capacity(steps.len());
    let mut risky = 0usize;
    let mut seen: Vec<String> = Vec::new();
    for (i, step) in steps.iter().enumerate() {
        let action = parse_command(step.trim(), apps)
            .map_err(|reason| format!("langkah patch {} tidak terurai ({reason})", i + 1))?;
        if replan_forbidden(&action) {
            return Err(format!(
                "langkah patch {} memakai jenis di luar provenance patch {}",
                i + 1,
                action.kind()
            ));
        }
        if excluded_tuples.contains(&action_tuple_key(&action)) {
            return Err(format!(
                "langkah patch {} mengulang langkah yang sudah selesai/gagal",
                i + 1
            ));
        }
        if seen.iter().any(|seen| seen == &action.display_exact()) {
            return Err("patch memuat langkah berulang persis".to_string());
        }
        seen.push(action.display_exact());
        if step_is_risky(&action) {
            risky += 1;
            if risky > max_risky {
                return Err(format!(
                    "patch memuat lebih dari {max_risky} langkah berisiko (sufiks/sisa)"
                ));
            }
        }
        actions.push(action);
    }
    Ok(actions)
}

/// Keputusan undo dari receipt + konteks, tanpa menjalankan apa pun.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum UndoDecision {
    Execute {
        receipt_id: u64,
        inverse: Action,
    },
    /// Kebalikan langsung dijalankan; `note` menjelaskan konteks
    /// berisikonya (keadaan berubah/sebagian reversibel) sebagai
    /// label, bukan penahanan izin.
    ExecuteWithNote {
        receipt_id: u64,
        inverse: Action,
        note: String,
    },
    Clarify(String),
    NotReversible(String),
    Expired,
}

pub fn plan_undo(
    receipts: &ReceiptStack,
    context: &ContextState,
    undo_actions: &[(u64, Action, Option<String>)],
    now_ms: u64,
    current_snapshot: Option<&str>,
) -> UndoDecision {
    let entries: Vec<UndoEntry> = undo_actions
        .iter()
        .map(|(id, inverse, snapshot)| UndoEntry {
            receipt_id: *id,
            inverse: inverse.clone(),
            snapshot: snapshot.clone(),
            epoch: context.epoch,
            at_ms: receipts.get(*id).map(|receipt| receipt.at_ms).unwrap_or(0),
        })
        .collect();
    plan_undo_entries(receipts, context, &entries, now_ms, current_snapshot)
}

/// Keputusan undo dari receipt + konteks + entri kebalikan, tanpa
/// menjalankan apa pun. Hanya receipt run pemilik sendiri pada
/// epoch yang sama yang bisa dibatalkan. Keadaan berubah, ada
/// aksi lebih baru, atau kelas sebagian (Partial) tetap langsung
/// dijalankan dengan catatan konteksnya: tanpa izin.
fn plan_undo_entries(
    receipts: &ReceiptStack,
    context: &ContextState,
    undo_actions: &[UndoEntry],
    now_ms: u64,
    current_snapshot: Option<&str>,
) -> UndoDecision {
    let Some(receipt_id) = context.last_receipt_id else {
        return UndoDecision::Clarify(
            "Belum ada aksi terakhir yang bisa dibatalkan. Mau mengerjakan apa?".to_string(),
        );
    };
    let Some(entry) = undo_actions
        .iter()
        .find(|entry| entry.receipt_id == receipt_id)
    else {
        let manual = match context.last_action_kind.as_deref() {
            Some("create_file") => {
                " Berkas yang dibuat tidak dihapus otomatis; hapus manual di luar SEMAR bila perlu."
            }
            Some("open_settings") => " Tutup jendela pengaturannya manual bila perlu.",
            Some("open_url") => " Tutup tab/jendelanya manual bila perlu.",
            _ => "",
        };
        return UndoDecision::NotReversible(format!(
            "Aksi terakhir tidak reversibel dari SEMAR, jadi tidak bisa dibatalkan otomatis.{manual}"
        ));
    };
    if entry.epoch != context.epoch {
        return UndoDecision::Expired;
    }
    // Receipt yang dirujuk harus masih ada dan belum kedaluwarsa,
    // di posisi mana pun di tumpukan. Receipt kedaluwarsa tidak
    // hidup lagi menimpa keadaan baru.
    let Some(referenced) = receipts.get(receipt_id) else {
        return UndoDecision::Clarify("Receipt aksi terakhir sudah tidak ada.".to_string());
    };
    if now_ms.saturating_sub(referenced.at_ms) > crate::receipt::RECEIPT_TTL_MS
        || now_ms.saturating_sub(entry.at_ms) > crate::receipt::RECEIPT_TTL_MS
    {
        return UndoDecision::Expired;
    }
    let Some(last) = receipts.last() else {
        return UndoDecision::Clarify("Receipt aksi terakhir sudah tidak ada.".to_string());
    };
    if last.id != receipt_id {
        // Ada aksi lebih baru di atasnya: undo bisa menimpa
        // keadaan yang lebih baru; dicatat, tetap langsung jalan.
        return UndoDecision::ExecuteWithNote {
            receipt_id,
            inverse: entry.inverse.clone(),
            note: "Ada aksi yang lebih baru sesudah aksi itu; membatalkannya bisa menimpa keadaan sekarang.".to_string(),
        };
    }
    if compare_snapshot(entry.snapshot.as_deref(), current_snapshot) != SnapshotCompare::Same {
        return UndoDecision::ExecuteWithNote {
            receipt_id,
            inverse: entry.inverse.clone(),
            note: "Keadaan sudah berubah atau tidak terverifikasi sejak aksi itu; membatalkannya bisa menimpa keadaan sekarang.".to_string(),
        };
    }
    if referenced.reversibility == Reversibility::Partial {
        // Sebagian reversibel (mis. buka aplikasi -> tutup):
        // kebalikannya ada dan langsung dijalankan.
        return UndoDecision::ExecuteWithNote {
            receipt_id,
            inverse: entry.inverse.clone(),
            note: "Membatalkan aksi ini sebagian reversibel.".to_string(),
        };
    }
    let _ = referenced;
    UndoDecision::Execute {
        receipt_id,
        inverse: entry.inverse.clone(),
    }
}

/// Sink commit langkah rencana ke state mesin. Receipt selalu
/// tercatat append-only dengan id dari penghitung mesin saat
/// commit; konteks hanya diperbarui bila tidak ada aksi pemilik
/// yang menyela sejak rencana mulai (`commit_seq` konteks masih
/// <= seq awal rencana), dan tidak pernah sesudah epoch berubah.
struct EngineSink<'a> {
    engine: &'a Engine,
    base_seq: u64,
    epoch: u64,
    progres: Option<&'a ProgresLoop<'a>>,
}

impl LoopSink for EngineSink<'_> {
    fn commit_step(&mut self, commit: StepCommit) -> u64 {
        let engine = self.engine;
        let receipt_id = {
            let mut next = engine
                .next_receipt_id
                .lock()
                .unwrap_or_else(|e| e.into_inner());
            let id = *next;
            *next = next.saturating_add(1);
            id
        };
        let mut receipt = commit.receipt.clone();
        receipt.id = receipt_id;
        engine
            .receipts
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .push(receipt);
        if engine.stop_epoch() != self.epoch || engine.is_stopped() {
            // Langkahnya benar-benar terjadi, receipt-nya tetap
            // bukti; rujukan undo/konteks pra-berhenti tidak
            // dihidupkan lagi.
            return receipt_id;
        }
        if let Some(inverse) = &commit.inverse {
            let mut undo = engine
                .undo_actions
                .lock()
                .unwrap_or_else(|e| e.into_inner());
            undo.retain(|entry| {
                commit.at_ms.saturating_sub(entry.at_ms) <= crate::receipt::RECEIPT_TTL_MS
            });
            undo.push(UndoEntry {
                receipt_id,
                inverse: inverse.clone(),
                snapshot: commit.after_hash.clone(),
                epoch: self.epoch,
                at_ms: commit.at_ms,
            });
            while undo.len() > 50 {
                undo.remove(0);
            }
        }
        {
            let mut context = engine.context.lock().unwrap_or_else(|e| e.into_inner());
            if context.epoch == self.epoch && context.commit_seq <= self.base_seq {
                apply_step_context(&mut context, &commit, receipt_id);
                context.commit_seq = self.base_seq;
            }
        }
        receipt_id
    }

    fn progres(
        &mut self,
        step_current: usize,
        step_total: usize,
        verification: &str,
        replans: usize,
    ) {
        if let Some(progres) = self.progres {
            progres(step_current, step_total, verification, replans);
        }
    }
}

impl Engine {
    pub fn receipts_snapshot(&self) -> Vec<Receipt> {
        // ReceiptStack tidak mengekspos daftarnya; yang bisa dibaca
        // dari luar adalah receipt terakhir. Untuk laporan loop,
        // receipt per langkah ada di LoopReport.
        let stack = self.receipts.lock().unwrap_or_else(|e| e.into_inner());
        stack.last().cloned().into_iter().collect()
    }

    pub fn receipt_count(&self) -> usize {
        self.receipts
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .len()
    }

    pub fn context_snapshot(&self) -> ContextState {
        self.context
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .clone()
    }

    fn next_commit_seq(&self) -> u64 {
        // Commit klik pilot sendiri (info grup terpasang atau
        // kompensasi tanpa checkpoint) bukan selaan; commit
        // lain selama tugas berjalan adalah perintah penyela.
        let klik_pilot_sendiri = self
            .pilot_info_klik
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .is_some()
            || self
                .pilot_tanpa_checkpoint
                .load(std::sync::atomic::Ordering::SeqCst);
        if !klik_pilot_sendiri {
            self.sela_seq
                .fetch_add(1, std::sync::atomic::Ordering::SeqCst);
        }
        let mut seq = self.commit_seq.lock().unwrap_or_else(|e| e.into_inner());
        *seq = seq.saturating_add(1);
        *seq
    }

    /// Hash daftar berkas sandbox (nama + ukuran, tanpa isi):
    /// dasar kebasian kandidat berkas dan konteks umum. Berkas
    /// yang hilang/berubah ukuran di luar SEMAR mengubah hash ini.
    fn sandbox_snapshot_hash(&self) -> Option<String> {
        let entries = self.sandbox.list().ok()?;
        let mut material = String::new();
        for entry in &entries {
            material.push_str(entry);
            if let Some(name) = entry.strip_prefix("file ") {
                let len = std::fs::symlink_metadata(self.sandbox.root().join(name))
                    .map(|meta| meta.len())
                    .unwrap_or(0);
                material.push_str(&format!(":{len}"));
            }
            material.push(';');
        }
        Some(crate::sha256::sha256_hex(material.as_bytes()))
    }

    fn desktop_snapshot_hash(&self) -> Option<String> {
        snapshot_hash(&self.capture_state(&Action::Status))
    }

    /// Snapshot umum konteks: desktop + sandbox. Salah satu sisi
    /// tidak terbaca berarti tidak terverifikasi (`None`):
    /// hash parsial dari satu sisi tidak pernah dianggap sama
    /// dengan keadaan yang sisi lainnya berubah tak terbaca.
    fn combined_snapshot_hash(&self, after: &ObservedState) -> Option<String> {
        let desktop = snapshot_hash(after)?;
        let sandbox = self.sandbox_snapshot_hash()?;
        Some(crate::sha256::sha256_hex(
            format!("desktop={desktop} sandbox={sandbox}").as_bytes(),
        ))
    }

    /// Hash riwayat aplikasi internal: dasar kebasian kandidat
    /// aplikasi dari riwayat SEMAR sendiri, yang tidak bergantung
    /// backend jendela.
    fn history_snapshot_hash(context: &ContextState) -> Option<String> {
        let names: Vec<&str> = context
            .app_history
            .iter()
            .map(|app| app.name.as_str())
            .collect();
        Some(crate::sha256::sha256_hex(
            format!(
                "riwayat={} tutup={}",
                names.join(","),
                context
                    .last_closed_app
                    .as_ref()
                    .map(|app| app.name.as_str())
                    .unwrap_or("-")
            )
            .as_bytes(),
        ))
    }

    fn candidate_snapshot_hash(
        &self,
        kind: CandidateKind,
        context: &ContextState,
    ) -> Option<String> {
        match kind {
            CandidateKind::File => self.sandbox_snapshot_hash(),
            CandidateKind::App => Self::history_snapshot_hash(context),
            CandidateKind::Window => self.desktop_snapshot_hash(),
            CandidateKind::Element => self.grounding_snapshot_hash(),
            CandidateKind::Memory => Some(format!(
                "memori-{}",
                self.memory
                    .lock()
                    .unwrap_or_else(|e| e.into_inner())
                    .generation()
            )),
        }
    }

    /// Catat receipt + konteks untuk aksi tunggal yang benar-benar
    /// terjadi di luar loop. Selama loop jalan di thread ini,
    /// commit per langkah yang mencatat.
    fn record_single_action(
        &self,
        action: &Action,
        verification: &str,
        at_ms: u64,
        before: Option<&ObservedState>,
    ) {
        if flag_get(&SUPPRESS_RECEIPT) {
            return;
        }
        let epoch = self.stop_epoch();
        let receipt_id = {
            let mut next = self
                .next_receipt_id
                .lock()
                .unwrap_or_else(|e| e.into_inner());
            let id = *next;
            *next = next.saturating_add(1);
            id
        };
        let after = self.capture_state(action);
        let after_hash = self.combined_snapshot_hash(&after);
        let default_before = ObservedState::default();
        let inverse = match action {
            // Id pengingat baru dan ekspansi alias lama hanya
            // diketahui mesin sesudah eksekusi.
            Action::Daily(DailyAction::ReminderCreate { .. }) => self
                .last_reminder_id
                .lock()
                .unwrap_or_else(|e| e.into_inner())
                .map(|id| Action::Daily(DailyAction::ReminderCancel { id })),
            Action::Daily(DailyAction::AliasRemove { name }) => self
                .last_alias_removed
                .lock()
                .unwrap_or_else(|e| e.into_inner())
                .clone()
                .filter(|(removed, _)| removed == name)
                .map(|(name, expansion)| {
                    Action::Daily(DailyAction::AliasCreate { name, expansion })
                }),
            _ => inverse_action(action, before.unwrap_or(&default_before)),
        }
        .and_then(|inverse| {
            match inverse {
                // Fokus kebalikan hanya ke aplikasi daftar aplikasi terdaftar:
                // nama aplikasi dari backend tidak dipercaya.
                Action::FocusApp { name } => {
                    let lowered = name.to_ascii_lowercase();
                    self.apps
                        .contains_key(&lowered)
                        .then_some(Action::FocusApp { name: lowered })
                }
                Action::OpenApp { name } => {
                    let lowered = name.to_ascii_lowercase();
                    self.apps
                        .contains_key(&lowered)
                        .then_some(Action::OpenApp { name: lowered })
                }
                other => Some(other),
            }
        });
        let reversibility =
            if inverse.is_some() && reversibility_of(action) == Reversibility::Reversible {
                Reversibility::Reversible
            } else {
                reversibility_of(action)
            };
        let undo_hint = inverse
            .as_ref()
            .map(|inv| format!("jalankan kebalikannya: {}", inv.kind()));
        self.receipts
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .push(Receipt::new(
                receipt_id,
                "langsung".to_string(),
                action.kind().to_string(),
                target_label(action),
                at_ms,
                before
                    .map(state_summary)
                    .unwrap_or_else(|| "tidak_dibaca".to_string()),
                state_summary(&after),
                verification.to_string(),
                reversibility,
                undo_hint,
            ));
        if self.is_stopped() {
            // Aksi terjadi sebelum berhenti menyela: receipt-nya
            // bukti, tetapi rujukan pra-berhenti tidak dihidupkan.
            return;
        }
        if let Some(inverse) = inverse {
            if !flag_get(&SUPPRESS_UNDO_ENTRY) {
                // Snapshot undo relevan dengan kebalikannya: keadaan
                // desktop untuk volume/fokus/buka/tutup.
                let undo_snapshot = match inverse {
                    Action::Volume { .. }
                    | Action::FocusApp { .. }
                    | Action::OpenApp { .. }
                    | Action::CloseApp { .. }
                    | Action::Daily(_) => snapshot_hash(&after),
                    _ => after_hash.clone(),
                };
                let mut undo = self.undo_actions.lock().unwrap_or_else(|e| e.into_inner());
                undo.retain(|entry| {
                    at_ms.saturating_sub(entry.at_ms) <= crate::receipt::RECEIPT_TTL_MS
                });
                undo.push(UndoEntry {
                    receipt_id,
                    inverse,
                    snapshot: undo_snapshot,
                    epoch,
                    at_ms,
                });
                while undo.len() > 50 {
                    undo.remove(0);
                }
            }
        }
        let seq = self.next_commit_seq();
        {
            let mut context = self.context.lock().unwrap_or_else(|e| e.into_inner());
            if context.epoch != epoch {
                context.clear_to_epoch(epoch);
            }
            context.commit_seq = seq;
            context.last_task = Some(format!("aksi {}", action.kind()));
            apply_action_refs(&mut context, action, &after, at_ms);
            if element_candidate_from_action(action).is_some() {
                // Elemen yang baru diaktifkan/diketik adalah
                // rujukan "yang itu" berikutnya; daftar asalnya
                // dipertahankan untuk "bukan yang itu".
                preserve_element_context(&mut context, action, &after, at_ms);
            } else if !flag_get(&PRESERVE_CANDIDATES)
                && !matches!(
                    action,
                    Action::Read { .. }
                        | Action::List
                        | Action::ListWindows
                        | Action::ListElements
                        | Action::ActiveWindow
                )
            {
                context.clear_candidates();
                context.selected = None;
            }
            context.last_receipt_id = Some(receipt_id);
            context.set_snapshot(after_hash.clone(), at_ms);
            context.updated_ms = at_ms;
        }
        if flag_get(&SUPPRESS_UNDO_ENTRY) {
            // Eksekusi undo tidak menjadi rujukan ulangi (redo).
            *self.last_repeat.lock().unwrap_or_else(|e| e.into_inner()) = None;
        } else {
            *self.last_repeat.lock().unwrap_or_else(|e| e.into_inner()) = Some(Repeatable {
                kind: RepeatKind::Single(action.clone()),
                at_ms,
                epoch,
                tainted: reads_untrusted_content(action),
                snapshot: after_hash,
            });
        }
    }

    fn capture_state(&self, action: &Action) -> ObservedState {
        let windows = self.desktop.windows().ok();
        let dialog_present = windows.as_ref().map(|ws| {
            ws.iter().any(|w| {
                let title = w.title.to_ascii_lowercase();
                title.contains("dialog")
                    || title.contains("konfirmasi")
                    || title.contains("confirm")
            })
        });
        let file_len = match action {
            Action::WriteFile { path, .. } => Some(std::fs::metadata(path).map(|m| m.len()).ok()),
            Action::CreateFile { path, .. }
            | Action::Screenshot { path }
            | Action::Read { path } => Some(self.sandbox.file_len(path).ok()),
            Action::Daily(DailyAction::Screenshot {
                path: Some(path), ..
            }) => Some(self.sandbox.file_len(path).ok()),
            _ => None,
        };
        let volume = self.desktop.volume_status().ok();
        let setting_value = if matches!(action, Action::Daily(DailyAction::BrightnessSet { .. })) {
            Some(self.desktop.brightness_percent().ok().map(i64::from))
        } else if matches!(action, Action::Daily(DailyAction::DarkMode { .. })) {
            Some(self.desktop.dark_mode_status().ok().map(i64::from))
        } else if let Action::Daily(DailyAction::Radio { target, .. }) = action {
            Some(self.desktop.radio_status(*target).ok().map(i64::from))
        } else {
            volume.map(|v| Some(v.percent as i64))
        };
        ObservedState {
            windows,
            elements: self.desktop.elements().ok(),
            volume,
            file_len,
            setting_value,
            dialog_present,
        }
    }

    /// Jalankan rencana Otak AI lewat loop observasi. Semua
    /// langkah persis langsung jalan tanpa izin apa pun.
    pub fn run_plan_observed(
        &self,
        task_id: &str,
        commands: &[String],
    ) -> Result<LoopReport, String> {
        self.run_plan_observed_at(task_id, commands, LoopBudget::hard(), now_ms())
    }

    /// Kelanjutan run yang sama: carry taint/anggaran dari
    /// segmen sebelumnya tetap berlaku.
    pub fn run_plan_observed_with_carry(
        &self,
        task_id: &str,
        commands: &[String],
        carry: LoopCarry,
    ) -> Result<LoopReport, String> {
        self.run_plan_observed_inner(
            task_id,
            commands,
            LoopBudget::hard(),
            now_ms(),
            carry,
            None,
            None,
        )
    }

    /// Seperti `run_plan_observed_with_carry`, dengan hook
    /// refleksi replan. Patch replan langsung dijalankan tanpa
    /// langsung jalan. Panggilan hook terjadi di luar gerbang serial
    /// mesin (loop rencana tidak memegangnya).
    pub fn run_plan_observed_replan(
        &self,
        task_id: &str,
        commands: &[String],
        carry: LoopCarry,
        hook: Option<&dyn ReplanHook>,
    ) -> Result<LoopReport, String> {
        self.run_plan_observed_replan_progres(task_id, commands, carry, hook, None)
    }

    /// Seperti `run_plan_observed_replan`, dengan callback
    /// progres live per langkah untuk meter panel.
    pub fn run_plan_observed_replan_progres(
        &self,
        task_id: &str,
        commands: &[String],
        carry: LoopCarry,
        hook: Option<&dyn ReplanHook>,
        progres: Option<&ProgresLoop<'_>>,
    ) -> Result<LoopReport, String> {
        self.run_plan_observed_inner(
            task_id,
            commands,
            LoopBudget::hard(),
            now_ms(),
            carry,
            hook,
            progres,
        )
    }

    pub fn run_plan_observed_at(
        &self,
        task_id: &str,
        commands: &[String],
        budget: LoopBudget,
        at_ms: u64,
    ) -> Result<LoopReport, String> {
        self.run_plan_observed_inner(
            task_id,
            commands,
            budget,
            at_ms,
            LoopCarry::default(),
            None,
            None,
        )
    }

    #[allow(clippy::too_many_arguments)]
    fn run_plan_observed_inner(
        &self,
        task_id: &str,
        commands: &[String],
        budget: LoopBudget,
        at_ms: u64,
        carry: LoopCarry,
        hook: Option<&dyn ReplanHook>,
        progres: Option<&ProgresLoop<'_>>,
    ) -> Result<LoopReport, String> {
        if self.is_stopped() {
            return Err(
                "SEMAR sedang berhenti darurat; rencana tidak dijalankan sampai reset".to_string(),
            );
        }
        let carry_attempts = carry.attempts;
        let epoch_awal = self.stop_epoch();
        // Checkpoint transaksi rencana guru: snapshot ringan
        // sebelum rencana jalan; vonis per langkah diisi driver.
        let aksi_rencana: Vec<Action> = commands
            .iter()
            .filter_map(|command| parse_command(command, &self.app_names()).ok())
            .collect();
        let sebelum_rencana = self.snapshot_ringan(&aksi_rencana);
        self.vonis_langkah_rencana
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .clear();
        let base_seq = *self.commit_seq.lock().unwrap_or_else(|e| e.into_inner());
        // Pencatatan otomatis dimatikan hanya di thread rencana
        // ini; commit per langkah yang mencatat receipt-nya.
        let result = {
            let _suppress = FlagGuard::set(&SUPPRESS_RECEIPT, true);
            let _info = FlagGuard::set(&CANDIDATE_INFO_ONLY, true);
            let mut driver = EngineLoopDriver { engine: self };
            let mut sink = EngineSink {
                engine: self,
                base_seq,
                epoch: epoch_awal,
                progres,
            };
            run_observed_loop_sink(
                task_id,
                commands,
                &self.app_names(),
                budget,
                at_ms,
                &mut driver,
                &mut sink,
                carry,
                hook,
            )
        };
        let mut report = result?;
        if self.stop_epoch() != epoch_awal {
            report.completed = false;
            if report.halted_reason.is_none() {
                report.halted_reason =
                    Some("keadaan berhenti/reset berubah selama rencana berjalan".to_string());
            }
        }
        if carry_attempts == 0 && self.stop_epoch() == epoch_awal && !self.is_stopped() {
            // Rujukan ulangi rencana hanya bila tidak ada aksi
            // pemilik yang menyela dan menjadi rujukan terakhir.
            let context = self.context_snapshot();
            if context.commit_seq <= base_seq {
                let snapshot = self.combined_snapshot_hash(&self.capture_state(&Action::Status));
                *self.last_repeat.lock().unwrap_or_else(|e| e.into_inner()) = Some(Repeatable {
                    kind: RepeatKind::Plan(commands.to_vec()),
                    at_ms: now_ms(),
                    epoch: epoch_awal,
                    tainted: report.tainted,
                    snapshot,
                });
            }
        }
        // Checkpoint prefix rencana yang benar-benar jalan masuk
        // tumpukan undo, walau rencana berhenti di tengah.
        {
            let vonis_langkah = std::mem::take(
                &mut *self
                    .vonis_langkah_rencana
                    .lock()
                    .unwrap_or_else(|e| e.into_inner()),
            );
            let aksi_jalan: Vec<Action> = report
                .steps
                .iter()
                .filter_map(|step| parse_command(&step.command, &self.app_names()).ok())
                .collect();
            if !aksi_jalan.is_empty() && self.stop_epoch() == epoch_awal {
                let vonis_total = crate::transaksi::VonisPasca::gabung(&vonis_langkah);
                let sesudah_rencana = self.snapshot_ringan(&aksi_jalan);
                let syarat_total = self.syarat_rencana(&aksi_jalan, &sebelum_rencana);
                let kebalikan: Vec<Action> = report
                    .undo_actions
                    .iter()
                    .map(|(_, aksi, _)| aksi.clone())
                    .collect();
                self.catat_checkpoint(
                    aksi_jalan,
                    sebelum_rencana,
                    &sesudah_rencana,
                    syarat_total,
                    &vonis_total,
                    kebalikan,
                );
            }
            *self
                .aktivitas_terakhir_ms
                .lock()
                .unwrap_or_else(|e| e.into_inner()) = now_ms();
        }
        for event in &report.events {
            self.audit_best_effort("loop", event);
        }
        self.audit_mandor_plan(commands.len(), report.steps.len(), !report.completed);
        Ok(report)
    }

    /// Catat rencana utuh sebagai rujukan "ulangi".
    pub fn set_last_repeat_plan(&self, commands: &[String]) {
        let snapshot = self.combined_snapshot_hash(&self.capture_state(&Action::Status));
        let mut guard = self.last_repeat.lock().unwrap_or_else(|e| e.into_inner());
        // Taint run yang sama tidak hilang karena rujukan ulangi
        // dicatat ulang sebelum segmen berikutnya jalan.
        let tainted = guard
            .as_ref()
            .is_some_and(|r| r.tainted && matches!(&r.kind, RepeatKind::Plan(c) if c == commands));
        *guard = Some(Repeatable {
            kind: RepeatKind::Plan(commands.to_vec()),
            at_ms: now_ms(),
            epoch: self.stop_epoch(),
            tainted,
            snapshot,
        });
    }

    /// Tangani follow-up percakapan dari state konteks. `None`
    /// bila teks bukan frasa follow-up persis.
    pub fn handle_follow_up(&self, text: &str) -> Option<Outcome> {
        parse_follow_up(text)?;
        let gate = self.gate.lock().unwrap_or_else(|e| e.into_inner());
        Some(self.handle_follow_up_inner(text, CommandSource::Text, gate, now_ms(), None))
    }

    pub fn handle_follow_up_at(
        &self,
        text: &str,
        at_ms: u64,
        current_snapshot: Option<&str>,
    ) -> Option<Outcome> {
        parse_follow_up(text)?;
        let gate = self.gate.lock().unwrap_or_else(|e| e.into_inner());
        Some(self.handle_follow_up_inner(
            text,
            CommandSource::Text,
            gate,
            at_ms,
            current_snapshot.map(str::to_string),
        ))
    }

    /// Follow-up dari perintah pemilik dengan gerbang serial sudah
    /// dipegang: keputusan sampai eksekusi tidak disela perintah
    /// lain, kecuali ulangi rencana yang melepas gerbang untuk
    /// langkah-langkahnya sendiri.
    fn handle_follow_up_locked(
        &self,
        text: &str,
        source: CommandSource,
        gate: std::sync::MutexGuard<'_, ()>,
    ) -> Outcome {
        self.handle_follow_up_inner(text, source, gate, now_ms(), None)
    }

    fn handle_follow_up_inner(
        &self,
        text: &str,
        source: CommandSource,
        gate: std::sync::MutexGuard<'_, ()>,
        at_ms: u64,
        snapshot_override: Option<String>,
    ) -> Outcome {
        let transcript = text.to_string();
        let Some(phrase) = parse_follow_up(text) else {
            return Outcome::new(
                transcript,
                "SEPELE".to_string(),
                "Tidak ada konteks yang bisa dilanjutkan.".to_string(),
            );
        };
        if self.is_stopped() {
            self.audit_best_effort("berhenti_darurat", "kind=follow_up");
            return Outcome::new(
                transcript,
                "GAGAL".to_string(),
                "Gagal: SEMAR sedang berhenti darurat. Reset dulu untuk mengaktifkan lagi."
                    .to_string(),
            );
        }
        // Rujukan epoch lama tidak sah walau umurnya belum habis.
        let epoch = self.stop_epoch();
        {
            let context = self.context_snapshot();
            if context.epoch != epoch {
                self.clear_context_refs(epoch);
            }
        }
        let mut gate = Some(gate);
        match phrase {
            FollowUpPhrase::RiskyRef => {
                // Kata ganti berisiko tanpa target persis lokal:
                // diteruskan ke guru kepintaran untuk ditafsirkan dari
                // konteks, bukan klarifikasi menolak.
                let goal = transcript.clone();
                self.bridge_miss_outcome(transcript, &goal, source, "Perintah ini")
            }
            FollowUpPhrase::ClarifyOnly(message) => {
                self.clarify_outcome(transcript, message.to_string())
            }
            FollowUpPhrase::Continue => self.continue_status(transcript),
            FollowUpPhrase::WhichOne => self.which_one(transcript, at_ms),
            FollowUpPhrase::Repeat => {
                self.repeat_last(transcript, source, &mut gate, at_ms, snapshot_override)
            }
            FollowUpPhrase::Undo => {
                self.undo_last(transcript, source, &mut gate, at_ms, snapshot_override)
            }
            FollowUpPhrase::Raise(delta) => self.adjust_volume(transcript, true, delta, at_ms),
            FollowUpPhrase::Lower(delta) => self.adjust_volume(transcript, false, delta, at_ms),
            FollowUpPhrase::OpenAgain => {
                self.open_again(transcript, source, &mut gate, at_ms, false)
            }
            FollowUpPhrase::OpenLast => self.open_again(transcript, source, &mut gate, at_ms, true),
            FollowUpPhrase::CloseLast => self.close_last(transcript, source, &mut gate, at_ms),
            FollowUpPhrase::CloseThat => self.close_that(transcript, source, &mut gate, at_ms),
            FollowUpPhrase::ClickThat => {
                self.click_that(transcript, source, &mut gate, at_ms, snapshot_override)
            }
            FollowUpPhrase::SameFor(target) => {
                self.same_for(transcript, &target, source, &mut gate, at_ms)
            }
            FollowUpPhrase::Last => self.resolve_candidate(
                transcript,
                source,
                &mut gate,
                RefSel::That,
                None,
                at_ms,
                snapshot_override,
            ),
            FollowUpPhrase::Ordinal(n) => self.resolve_candidate(
                transcript,
                source,
                &mut gate,
                RefSel::Ordinal(n),
                None,
                at_ms,
                snapshot_override,
            ),
            FollowUpPhrase::Named(name) => self.resolve_candidate(
                transcript,
                source,
                &mut gate,
                RefSel::Named(name),
                None,
                at_ms,
                snapshot_override,
            ),
            FollowUpPhrase::Next => {
                self.resolve_relative(transcript, source, &mut gate, 1, at_ms, snapshot_override)
            }
            FollowUpPhrase::Previous => {
                self.resolve_relative(transcript, source, &mut gate, -1, at_ms, snapshot_override)
            }
            FollowUpPhrase::NotThat => {
                self.resolve_not_that(transcript, source, &mut gate, at_ms, snapshot_override)
            }
            FollowUpPhrase::ReadRef(sel) => self.resolve_candidate(
                transcript,
                source,
                &mut gate,
                sel,
                Some(CandidateIntent::Read),
                at_ms,
                snapshot_override,
            ),
        }
    }

    fn clarify_outcome(&self, transcript: String, message: String) -> Outcome {
        self.audit_best_effort("follow_up_clarify", "");
        Outcome::new(transcript, "SEPELE".to_string(), message)
    }

    fn expired_outcome(&self, transcript: String) -> Outcome {
        self.audit_best_effort("follow_up_expired", "");
        Outcome::new(
            transcript,
            "SEPELE".to_string(),
            "Konteks tugas terakhir sudah kedaluwarsa. Sebutkan lagi tugasnya secara lengkap, Bos."
                .to_string(),
        )
    }

    /// Klarifikasi terenumerasi atas opsi kandidat. Percobaan
    /// dihitung pada klarifikasi yang menunggu; sesudah dua kali
    /// bertanya mesin berhenti dan meminta perintah lengkap.
    fn clarification(
        &self,
        transcript: String,
        reason: &str,
        option_ids: &[u64],
        intent: CandidateIntent,
        at_ms: u64,
    ) -> Outcome {
        enum Decision {
            Text(String),
            Exhausted,
            Expired,
        }
        let epoch = self.stop_epoch();
        let decision = {
            let mut context = self.context.lock().unwrap_or_else(|e| e.into_inner());
            match context.pending.clone() {
                Some(pending)
                    if !pending.is_fresh(at_ms, epoch)
                        || context
                            .candidate_set
                            .as_ref()
                            .is_none_or(|set| set.generation != pending.generation) =>
                {
                    // Tawaran kedaluwarsa/epoch lama tidak dihidupkan
                    // lagi jadi tawaran baru: jawabannya expired.
                    context.pending = None;
                    Decision::Expired
                }
                Some(pending) => {
                    let attempts = pending.attempts.saturating_add(1);
                    if attempts > crate::context::MAX_CLARIFY_ATTEMPTS {
                        context.pending = None;
                        context.clear_candidates();
                        context.commit_seq = self.next_commit_seq();
                        Decision::Exhausted
                    } else {
                        // Opsi yang ditawarkan hanya dipersempit dari
                        // tawaran asal dan kedaluwarsanya tidak
                        // diperpanjang; yang ditampilkan persis yang
                        // bisa dijawab.
                        let effective: Vec<u64> = option_ids
                            .iter()
                            .copied()
                            .filter(|id| pending.options.contains(id))
                            .collect();
                        if let Some(current) = &mut context.pending {
                            current.attempts = attempts;
                        }
                        let snapshot = pending.snapshot_hash.clone();
                        context.narrow_pending(effective.clone(), intent, at_ms, snapshot);
                        context.commit_seq = self.next_commit_seq();
                        Decision::Text(context.clarify_text(reason, &effective))
                    }
                }
                None => {
                    // Tanpa tawaran yang menunggu, klarifikasi hanya
                    // teks: tidak ada pending baru yang diciptakan
                    // dari rujukan yang sudah tidak ditawarkan.
                    Decision::Text(context.clarify_text(reason, option_ids))
                }
            }
        };
        match decision {
            Decision::Text(message) => self.clarify_outcome(transcript, message),
            Decision::Expired => self.expired_outcome(transcript),
            Decision::Exhausted => {
                self.audit_best_effort("follow_up_clarify", "attempts=exhausted");
                Outcome::new(
                    transcript,
                    "SEPELE".to_string(),
                    "Sudah ditanyakan dua kali dan masih belum jelas, Bos. Sebutkan perintahnya secara lengkap, misalnya nama aplikasinya atau berkasnya.".to_string())
            }
        }
    }

    /// Jalankan aksi hasil resolusi follow-up lewat jalur perintah
    /// biasa yang sama persis: klasifikasi label audit, eksekusi
    /// langsung tanpa izin, audit, dan receipt.
    fn run_follow_up_action(
        &self,
        transcript: String,
        action: Action,
        source: CommandSource,
        gate: &mut Option<std::sync::MutexGuard<'_, ()>>,
    ) -> Outcome {
        let gate = gate.take().expect("gerbang follow-up masih dipegang");
        self.handle_command_locked(&transcript, source, Some(action), Some(gate), true)
    }

    fn continue_status(&self, transcript: String) -> Outcome {
        // Tidak ada yang menunggu izin: "lanjutkan" tidak punya
        // kelanjutan yang menggantung.
        self.clarify_outcome(
            transcript,
            "Tidak ada yang menunggu izin atau kelanjutan, Bos: semua perintah persis langsung jalan. Mau mengerjakan apa?"
                .to_string(),
        )
    }

    fn which_one(&self, transcript: String, at_ms: u64) -> Outcome {
        let epoch = self.stop_epoch();
        let context = self.context_snapshot();
        if let Some(set) = &context.candidate_set {
            if set.is_fresh(at_ms, epoch) && !set.items.is_empty() {
                match &context.pending {
                    Some(pending) if pending.is_fresh(at_ms, epoch) => {
                        let message =
                            context.clarify_text("Pilihan yang tersedia", &pending.options);
                        return self.clarify_outcome(transcript, message);
                    }
                    Some(_) => return self.expired_outcome(transcript),
                    None => {}
                }
            }
            if !set.is_fresh(at_ms, epoch) {
                return self.expired_outcome(transcript);
            }
        }
        if let Some(selected) = &context.selected {
            if selected.is_fresh(at_ms, epoch) {
                return self.clarify_outcome(
                    transcript,
                    format!(
                        "Yang terpilih: {} {}. Mau diapakan, Bos?",
                        selected.kind.label(),
                        sanitize_line(&selected.label)
                    ),
                );
            }
        }
        self.clarify_outcome(
            transcript,
            "Belum ada rujukan yang bisa ditunjuk, Bos. Maksudnya yang mana? Sebutkan perintah lengkapnya.".to_string(),
        )
    }

    /// Selesaikan rujukan kandidat (yang itu/nomor/nama, termasuk
    /// "baca yang ...") terhadap daftar yang masih segar.
    #[allow(clippy::too_many_arguments)]
    fn resolve_candidate(
        &self,
        transcript: String,
        source: CommandSource,
        gate: &mut Option<std::sync::MutexGuard<'_, ()>>,
        sel: RefSel,
        intent_override: Option<CandidateIntent>,
        at_ms: u64,
        snapshot_override: Option<String>,
    ) -> Outcome {
        let epoch = self.stop_epoch();
        let context = self.context_snapshot();
        let set = context.candidate_set.clone();
        let fresh_set = set
            .as_ref()
            .filter(|set| set.is_fresh(at_ms, epoch))
            .cloned();
        if set.is_some() && fresh_set.is_none() {
            // Daftar kedaluwarsa/epoch lama: buang, jangan ditebak.
            self.context
                .lock()
                .unwrap_or_else(|e| e.into_inner())
                .clear_candidates();
            return self.expired_outcome(transcript);
        }

        // "baca yang itu/tadi" tanpa daftar berkas merujuk berkas
        // terakhir yang dibuat/dibaca SEMAR.
        if intent_override == Some(CandidateIntent::Read) && sel == RefSel::That {
            let has_file_candidates = fresh_set
                .as_ref()
                .is_some_and(|set| set.items.iter().any(|c| c.kind == CandidateKind::File));
            if !has_file_candidates {
                return self.read_last_file(transcript, source, gate, at_ms);
            }
        }

        let Some(set) = fresh_set else {
            // Tanpa daftar: rujukan tunggal dari terpilih/aplikasi/
            // berkas terakhir tetap ditanyakan maksudnya, bukan
            // ditebak tindakannya.
            if sel == RefSel::That {
                if let Some(selected) = &context.selected {
                    if selected.is_fresh(at_ms, epoch) {
                        return self.clarify_outcome(
                            transcript,
                            format!(
                                "Maksudnya {} {} yang terpilih itu, Bos? Mau diapakan? Yang mana maksudnya, sebutkan tindakannya.",
                                selected.kind.label(),
                                sanitize_line(&selected.label)
                            ),
                        );
                    }
                }
                if let Some(app) = &context.last_app {
                    if app.is_fresh(at_ms, epoch) {
                        return self.clarify_outcome(
                            transcript,
                            format!(
                                "Maksudnya aplikasi {} yang terakhir itu, Bos? Mau dibuka lagi, difokuskan, atau ditutup? Yang mana maksudnya?",
                                app.name
                            ),
                        );
                    }
                }
                if context.last_file.is_some() {
                    return self.read_last_file(transcript, source, gate, at_ms);
                }
            }
            return self.clarify_outcome(
                transcript,
                "Belum ada daftar pilihan yang bisa dirujuk, Bos. Yang mana maksudnya? Sebutkan perintah lengkapnya.".to_string(),
            );
        };

        // Jawaban nama/nomor/"yang itu" hanya sah terhadap tawaran
        // yang masih segar: kandidat wajib anggota pending.options,
        // bukan sekadar anggota daftar. Di luar itu expired atau
        // klarifikasi, termasuk maksud Close yang berisiko.
        let pending = context.pending.clone().filter(|pending| {
            pending.is_fresh(at_ms, epoch) && pending.generation == set.generation
        });
        let Some(pending) = pending else {
            if context.pending.is_some() {
                self.context
                    .lock()
                    .unwrap_or_else(|e| e.into_inner())
                    .pending = None;
                return self.expired_outcome(transcript);
            }
            return self.clarify_outcome(
                transcript,
                "Belum ada daftar pilihan yang menunggu jawaban, Bos. Yang mana maksudnya? Minta daftarnya dulu, lalu sebutkan nomor atau namanya.".to_string(),
            );
        };
        let intent = intent_override.unwrap_or(pending.intent);

        let candidate: Candidate = match &sel {
            RefSel::That => {
                let offered: Vec<Candidate> = pending
                    .options
                    .iter()
                    .filter_map(|id| set.by_id(*id).cloned())
                    .collect();
                match offered.as_slice() {
                    [only] => only.clone(),
                    [] => {
                        return self.clarify_outcome(
                            transcript,
                            "Tidak ada kandidat dari tugas terakhir. Yang mana maksudnya?"
                                .to_string(),
                        )
                    }
                    many => {
                        let ids: Vec<u64> = many.iter().map(|c| c.id).collect();
                        return self.clarification(
                            transcript,
                            "Ada beberapa pilihan dari tugas terakhir.",
                            &ids,
                            intent,
                            at_ms,
                        );
                    }
                }
            }
            RefSel::Ordinal(n) => {
                match pending
                    .options
                    .get((*n as usize).saturating_sub(1))
                    .and_then(|id| set.by_id(*id).cloned())
                {
                    Some(candidate) => candidate,
                    None => {
                        return self.clarification(
                            transcript,
                            &format!(
                                "Nomor {n} di luar pilihan yang ditawarkan (ada {} pilihan).",
                                pending.options.len()
                            ),
                            &pending.options.clone(),
                            intent,
                            at_ms,
                        )
                    }
                }
            }
            RefSel::Named(name) => {
                let matches: Vec<Candidate> = pending
                    .options
                    .iter()
                    .filter_map(|id| set.by_id(*id))
                    .filter(|candidate| {
                        candidate.name_key == *name || normalize_ref_name(&candidate.label) == *name
                    })
                    .cloned()
                    .collect();
                match matches.as_slice() {
                    [only] => only.clone(),
                    [] => {
                        return self.clarification(
                            transcript,
                            "Nama itu tidak ada di pilihan yang ditawarkan.",
                            &pending.options.clone(),
                            intent,
                            at_ms,
                        );
                    }
                    many => {
                        let ids: Vec<u64> = many.iter().map(|c| c.id).collect();
                        return self.clarification(
                            transcript,
                            "Ada beberapa pilihan dengan nama yang sama.",
                            &ids,
                            intent,
                            at_ms,
                        );
                    }
                }
            }
        };

        // Keadaan yang menjadi dasar daftar tidak boleh berubah
        // atau tidak terverifikasi: klarifikasi, bukan eksekusi.
        let current_snapshot = match snapshot_override {
            Some(snapshot) => Some(snapshot),
            None => self.candidate_snapshot_hash(candidate.kind, &context),
        };
        if compare_snapshot(set.snapshot_hash.as_deref(), current_snapshot.as_deref())
            != SnapshotCompare::Same
        {
            return self.clarification(
                transcript,
                "Keadaan sudah berubah atau tidak terverifikasi sejak daftar itu dibuat; rujukannya basi.",
                &pending.options.clone(),
                intent,
                at_ms,
            );
        }

        self.select_candidate(transcript, source, gate, candidate, intent, at_ms)
    }

    fn read_last_file(
        &self,
        transcript: String,
        source: CommandSource,
        gate: &mut Option<std::sync::MutexGuard<'_, ()>>,
        at_ms: u64,
    ) -> Outcome {
        let epoch = self.stop_epoch();
        let context = self.context_snapshot();
        let Some(file) = context.last_file.clone() else {
            return self.clarify_outcome(
                transcript,
                "Belum ada berkas yang bisa dirujuk, Bos. Yang mana maksudnya? Sebutkan nama berkasnya.".to_string(),
            );
        };
        if !file.is_fresh(at_ms, epoch) {
            return self.expired_outcome(transcript);
        }
        if self.sandbox.file_len(&file.path).is_err() {
            return self.clarify_outcome(
                transcript,
                "Berkas yang tadi sudah tidak ada atau hilang dari sandbox, Bos. Yang mana maksudnya? Sebutkan nama berkasnya.".to_string(),
            );
        }
        self.run_follow_up_action(transcript, Action::Read { path: file.path }, source, gate)
    }

    /// "yang berikutnya/sebelumnya/sebelahnya": relatif terhadap
    /// terpilih dalam daftar yang sama, tidak pernah memutar.
    #[allow(clippy::too_many_arguments)]
    fn resolve_relative(
        &self,
        transcript: String,
        source: CommandSource,
        gate: &mut Option<std::sync::MutexGuard<'_, ()>>,
        step: i32,
        at_ms: u64,
        snapshot_override: Option<String>,
    ) -> Outcome {
        let epoch = self.stop_epoch();
        let context = self.context_snapshot();
        let (Some(set), Some(selected)) = (&context.candidate_set, &context.selected) else {
            return self.clarify_outcome(
                transcript,
                "Belum ada pilihan terpilih yang bisa digeser, Bos. Yang mana maksudnya? Pilih dulu dari daftarnya.".to_string(),
            );
        };
        if !set.is_fresh(at_ms, epoch) || !selected.is_fresh(at_ms, epoch) {
            return self.expired_outcome(transcript);
        }
        let Some(index) = set.items.iter().position(|c| c.id == selected.candidate_id) else {
            return self.clarify_outcome(
                transcript,
                "Pilihan terpilih sudah tidak ada di daftar terakhir, Bos. Yang mana maksudnya?"
                    .to_string(),
            );
        };
        let next = index as i32 + step;
        if next < 0 || next as usize >= set.items.len() {
            let ids: Vec<u64> = set.items.iter().map(|c| c.id).collect();
            return self.clarification(
                transcript,
                "Sudah di ujung daftar, tidak ada pilihan di sebelahnya.",
                &ids,
                set.intent,
                at_ms,
            );
        }
        let candidate = set.items[next as usize].clone();
        let current_snapshot = match snapshot_override {
            Some(snapshot) => Some(snapshot),
            None => self.candidate_snapshot_hash(candidate.kind, &context),
        };
        if compare_snapshot(set.snapshot_hash.as_deref(), current_snapshot.as_deref())
            != SnapshotCompare::Same
        {
            let ids: Vec<u64> = set.items.iter().map(|c| c.id).collect();
            return self.clarification(
                transcript,
                "Keadaan sudah berubah atau tidak terverifikasi sejak daftar itu dibuat; rujukannya basi.",
                &ids,
                set.intent,
                at_ms,
            );
        }
        let intent = set.intent;
        self.select_candidate(transcript, source, gate, candidate, intent, at_ms)
    }

    /// "bukan yang itu": singkirkan terpilih dari tawaran; tersisa
    /// satu dipilih, tersisa banyak diklarifikasi.
    fn resolve_not_that(
        &self,
        transcript: String,
        source: CommandSource,
        gate: &mut Option<std::sync::MutexGuard<'_, ()>>,
        at_ms: u64,
        snapshot_override: Option<String>,
    ) -> Outcome {
        let epoch = self.stop_epoch();
        let context = self.context_snapshot();
        let Some(set) = context
            .candidate_set
            .clone()
            .filter(|set| set.is_fresh(at_ms, epoch))
        else {
            return self.clarify_outcome(
                transcript,
                "Belum ada daftar pilihan yang bisa disingkirkan, Bos. Yang mana maksudnya?"
                    .to_string(),
            );
        };
        // "Bukan yang itu" adalah jawaban atas tawaran yang sama:
        // tanpa pending segar tidak ada sisa yang boleh dipilih.
        let Some(pending) = context.pending.clone().filter(|pending| {
            pending.is_fresh(at_ms, epoch) && pending.generation == set.generation
        }) else {
            if context.pending.is_some() {
                self.context
                    .lock()
                    .unwrap_or_else(|e| e.into_inner())
                    .pending = None;
                return self.expired_outcome(transcript);
            }
            return self.clarify_outcome(
                transcript,
                "Belum ada daftar pilihan yang menunggu jawaban, Bos. Yang mana maksudnya? Minta daftarnya dulu.".to_string(),
            );
        };
        let options: Vec<u64> = pending.options.clone();
        let excluded = context
            .selected
            .as_ref()
            .filter(|selected| selected.is_fresh(at_ms, epoch))
            .map(|selected| selected.candidate_id)
            .filter(|id| options.contains(id));
        let Some(excluded) = excluded else {
            return self.clarification(
                transcript,
                "Yang mana yang bukan itu, Bos? Belum ada pilihan terpilih yang bisa disingkirkan.",
                &options,
                set.intent,
                at_ms,
            );
        };
        let remaining: Vec<u64> = options.into_iter().filter(|id| *id != excluded).collect();
        match remaining.as_slice() {
            [only] => {
                let candidate = set
                    .by_id(*only)
                    .cloned()
                    .expect("opsi dari daftar yang sama");
                let current_snapshot = match snapshot_override {
                    Some(snapshot) => Some(snapshot),
                    None => self.candidate_snapshot_hash(candidate.kind, &context),
                };
                if compare_snapshot(set.snapshot_hash.as_deref(), current_snapshot.as_deref())
                    != SnapshotCompare::Same
                {
                    return self.clarification(
                        transcript,
                        "Keadaan sudah berubah atau tidak terverifikasi sejak daftar itu dibuat; rujukannya basi.",
                        &remaining,
                        set.intent,
                        at_ms,
                    );
                }
                let intent = set.intent;
                self.select_candidate(transcript, source, gate, candidate, intent, at_ms)
            }
            [] => self.clarify_outcome(
                transcript,
                "Tidak ada pilihan lain yang tersisa, Bos. Mau mengerjakan apa?".to_string(),
            ),
            many => self.clarification(
                transcript,
                "Baik, yang itu disingkirkan. Tersisa pilihan berikut.",
                many,
                set.intent,
                at_ms,
            ),
        }
    }

    /// Jalankan maksud daftar atas kandidat terpilih lewat jalur
    /// perintah biasa. Label kandidat tidak pernah menjadi aksi:
    /// aksi dibangun dari maksud + identitas tervalidasi.
    fn select_candidate(
        &self,
        transcript: String,
        source: CommandSource,
        gate: &mut Option<std::sync::MutexGuard<'_, ()>>,
        candidate: Candidate,
        intent: CandidateIntent,
        at_ms: u64,
    ) -> Outcome {
        {
            let mut context = self.context.lock().unwrap_or_else(|e| e.into_inner());
            context.select(&candidate, at_ms);
            context.commit_seq = self.next_commit_seq();
        }
        self.audit_best_effort(
            "follow_up_select",
            &format!("kind={} intent={intent:?}", candidate.kind.label()),
        );
        let action: Action = match intent {
            CandidateIntent::Info => {
                let hint = match candidate.kind {
                    CandidateKind::Element => {
                        " Ucapkan 'klik yang itu' untuk mengaktifkannya, atau sebutkan tindakan lain."
                    }
                    CandidateKind::File => {
                        if candidate.label.starts_with("sandbox/") {
                            " Ucapkan 'baca yang itu' untuk membacanya."
                        } else {
                            " Berkas di folder terdaftar hanya-baca: isinya tidak dibaca SEMAR."
                        }
                    }
                    CandidateKind::Window | CandidateKind::App => {
                        " Sebutkan mau difokuskan, dibuka, atau ditutup."
                    }
                    CandidateKind::Memory => {
                        " Ucapkan 'lihat memori <kunci>' untuk membacanya; follow-up tidak menulis memori."
                    }
                };
                return Outcome::new(
                    transcript,
                    "SEPELE".to_string(),
                    format!("Yang itu: {}.{}", candidate.display_label(), hint));
            }
            CandidateIntent::Focus => match &candidate.app {
                Some(app) if self.apps.contains_key(app) => {
                    Action::FocusApp { name: app.clone() }
                }
                _ => {
                    return self.clarify_outcome(
                        transcript,
                        "Aplikasi itu tidak ada di daftar aplikasi terdaftar, jadi tidak bisa difokuskan dari sini, Bos. Yang mana maksudnya?".to_string(),
                    )
                }
            },
            CandidateIntent::Open => match &candidate.app {
                Some(app) if self.apps.contains_key(app) => {
                    Action::OpenApp { name: app.clone() }
                }
                _ => {
                    return self.clarify_outcome(
                        transcript,
                        "Aplikasi itu tidak ada di daftar aplikasi terdaftar, jadi tidak bisa dibuka dari sini, Bos. Yang mana maksudnya?".to_string(),
                    )
                }
            },
            CandidateIntent::Close => match &candidate.app {
                Some(app) if self.apps.contains_key(app) => {
                    Action::CloseApp { name: app.clone() }
                }
                _ => {
                    return self.clarify_outcome(
                        transcript,
                        "Aplikasi itu tidak ada di daftar aplikasi terdaftar, jadi tidak bisa ditutup dari sini, Bos. Yang mana maksudnya?".to_string(),
                    )
                }
            },
            CandidateIntent::Read => match &candidate.path {
                Some(path) => Action::Read { path: path.clone() },
                None => {
                    return self.clarify_outcome(
                        transcript,
                        "Pilihan itu bukan berkas yang bisa dibaca, Bos. Yang mana maksudnya?".to_string(),
                    )
                }
            },
            CandidateIntent::Activate => {
                return self.activate_candidate(transcript, source, gate, &candidate);
            }
            CandidateIntent::Type => {
                return self.type_candidate(transcript, source, gate, &candidate);
            }
        };
        // Kandidat ter-taint pun langsung jalan tanpa izin;
        // taint hanya label audit konteksnya.
        let preserve = matches!(intent, CandidateIntent::Focus | CandidateIntent::Read);
        let outcome = {
            let _guard = FlagGuard::set(&PRESERVE_CANDIDATES, preserve);
            self.run_follow_up_action(transcript, action, source, gate)
        };
        if preserve && !outcome.failed {
            // Daftar yang sama tetap bisa dirujuk relatif; dasar
            // keadaannya disegarkan ke keadaan sesudah pilihan ini
            // (mis. fokus berpindah) tanpa memperpanjang umur
            // kandidatnya.
            let context = self.context_snapshot();
            let snapshot = self.candidate_snapshot_hash(candidate.kind, &context);
            let mut context = self.context.lock().unwrap_or_else(|e| e.into_inner());
            if let Some(set) = &mut context.candidate_set {
                if set.by_id(candidate.id).is_some() {
                    set.snapshot_hash = snapshot.clone();
                }
            }
            if let Some(pending) = &mut context.pending {
                pending.snapshot_hash = snapshot;
            }
        }
        outcome
    }

    fn activate_candidate(
        &self,
        transcript: String,
        source: CommandSource,
        gate: &mut Option<std::sync::MutexGuard<'_, ()>>,
        candidate: &Candidate,
    ) -> Outcome {
        let Some(identity) = &candidate.element else {
            return self.clarify_outcome(
                transcript,
                "Pilihan itu bukan elemen yang bisa diaktifkan, Bos. Yang mana maksudnya?"
                    .to_string(),
            );
        };
        // Nama elemen berbahaya/konfirmasi generik berlabel
        // risiko: aktivasi lanjut langsung jalan identitas persis, sama
        // seperti perintah aktifkan langsung.
        let action = Action::ActivateElement {
            role: identity.role,
            name: identity.name.clone(),
            identity: Some(identity.clone()),
            // Kandidat yang sudah pernah diaktifkan: sidik jari
            // pra-aksi hanya disegarkan untuk perubahan fokus;
            // warna/panel berubah gagal tertutup di prasyarat.
            grounding_fingerprint: self
                .refresh_fingerprint_focus_only(
                    identity,
                    candidate.grounding_fingerprint.as_deref(),
                )
                .map(String::into_boxed_str),
        };
        self.run_follow_up_action(transcript, action, source, gate)
    }

    fn type_candidate(
        &self,
        transcript: String,
        source: CommandSource,
        gate: &mut Option<std::sync::MutexGuard<'_, ()>>,
        candidate: &Candidate,
    ) -> Outcome {
        let (Some(identity), Some(text)) = (&candidate.element, &candidate.text) else {
            return self.clarify_outcome(
                transcript,
                "Pilihan itu bukan kolom dengan teks yang bisa diketik, Bos. Yang mana maksudnya?"
                    .to_string(),
            );
        };
        // Kolom berlabel risiko lanjut langsung jalan identitas persis.
        let action = Action::TypeInElement {
            name: identity.name.clone(),
            text: text.clone(),
            identity: Some(identity.clone()),
            grounding_fingerprint: self
                .refresh_fingerprint_focus_only(
                    identity,
                    candidate.grounding_fingerprint.as_deref(),
                )
                .map(String::into_boxed_str),
        };
        self.run_follow_up_action(transcript, action, source, gate)
    }

    fn click_that(
        &self,
        transcript: String,
        source: CommandSource,
        gate: &mut Option<std::sync::MutexGuard<'_, ()>>,
        at_ms: u64,
        snapshot_override: Option<String>,
    ) -> Outcome {
        let epoch = self.stop_epoch();
        let context = self.context_snapshot();
        if let Some(selected) = &context.selected {
            if selected.is_fresh(at_ms, epoch) && selected.element.is_some() {
                if let Some(set) = &context.candidate_set {
                    let current_snapshot = match snapshot_override.clone() {
                        Some(snapshot) => Some(snapshot),
                        None => self.grounding_snapshot_hash(),
                    };
                    if compare_snapshot(set.snapshot_hash.as_deref(), current_snapshot.as_deref())
                        != SnapshotCompare::Same
                    {
                        let ids: Vec<u64> = set.items.iter().map(|c| c.id).collect();
                        return self.clarification(
                            transcript,
                            "Keadaan sudah berubah atau tidak terverifikasi sejak daftar elemen itu dibuat; rujukannya basi.",
                            &ids,
                            CandidateIntent::Activate,
                            at_ms,
                        );
                    }
                }
                let candidate = Candidate {
                    id: selected.candidate_id,
                    kind: selected.kind,
                    label: selected.label.clone(),
                    name_key: normalize_ref_name(&selected.label),
                    app: selected.app.clone(),
                    element: selected.element.clone(),
                    grounding_fingerprint: selected.grounding_fingerprint.clone(),
                    path: selected.path.clone(),
                    title_hash: None,
                    focused: false,
                    text: None,
                    tainted: selected.tainted,
                };
                return self.activate_candidate(transcript, source, gate, &candidate);
            }
        }
        // Belum ada terpilih: selesaikan dari daftar elemen dengan
        // maksud aktivasi (tunggal jalan langsung, ambigu klarifikasi).
        self.resolve_candidate(
            transcript,
            source,
            gate,
            RefSel::That,
            Some(CandidateIntent::Activate),
            at_ms,
            snapshot_override,
        )
    }

    fn open_again(
        &self,
        transcript: String,
        source: CommandSource,
        gate: &mut Option<std::sync::MutexGuard<'_, ()>>,
        at_ms: u64,
        last_touched_only: bool,
    ) -> Outcome {
        let epoch = self.stop_epoch();
        let context = self.context_snapshot();
        // "Buka yang barusan lagi" merujuk aplikasi terakhir
        // disentuh, bukan aplikasi terakhir ditutup yang lebih
        // lama; "buka lagi" biasa tetap membuka yang ditutup.
        let target = if last_touched_only {
            // Sentuhan terakhir bisa berupa penutupan: yang lebih
            // baru cap waktunya antara aplikasi terakhir disentuh
            // dan terakhir ditutup, bukan yang ditutup lama.
            let touched = context
                .last_app
                .clone()
                .filter(|app| app.is_fresh(at_ms, epoch));
            let closed = context
                .last_closed_app
                .clone()
                .filter(|app| app.is_fresh(at_ms, epoch));
            match (touched, closed) {
                (Some(touched), Some(closed)) if closed.at_ms > touched.at_ms => Some(closed),
                (Some(touched), _) => Some(touched),
                (None, closed) => closed,
            }
        } else {
            context
                .last_closed_app
                .clone()
                .filter(|app| app.is_fresh(at_ms, epoch))
                .or_else(|| {
                    context
                        .last_app
                        .clone()
                        .filter(|app| app.is_fresh(at_ms, epoch))
                })
        };
        let Some(target) = target else {
            let stale = context.last_closed_app.is_some() || context.last_app.is_some();
            if stale {
                return self.expired_outcome(transcript);
            }
            return self.clarify_outcome(
                transcript,
                if last_touched_only {
                    "Belum ada aplikasi terakhir disentuh SEMAR untuk dibuka lagi, Bos. Aplikasi apa yang mau dibuka?".to_string()
                } else {
                    "Belum ada aplikasi yang dibuka atau ditutup SEMAR untuk dibuka lagi, Bos. Aplikasi apa yang mau dibuka?".to_string()
                },
            );
        };
        if !self.apps.contains_key(&target.name) {
            let goal = format!("buka aplikasi {}", target.name);
            return self.bridge_miss_outcome(transcript, &goal, source, "Perintah ini");
        }
        // Yang masih berjalan difokuskan, yang tidak dibuka lagi.
        let running = self.desktop.windows().ok().is_some_and(|windows| {
            windows
                .iter()
                .any(|window| window.app.eq_ignore_ascii_case(&target.name))
        });
        let action = if running {
            Action::FocusApp { name: target.name }
        } else {
            Action::OpenApp { name: target.name }
        };
        self.run_follow_up_action(transcript, action, source, gate)
    }

    fn close_app_ref(
        &self,
        transcript: String,
        source: CommandSource,
        gate: &mut Option<std::sync::MutexGuard<'_, ()>>,
        name: String,
    ) -> Outcome {
        if !self.apps.contains_key(&name) {
            let goal = format!("tutup aplikasi {name}");
            return self.bridge_miss_outcome(transcript, &goal, source, "Perintah ini");
        }
        // Tutup aplikasi berisiko: langsung jalan tanpa izin
        // yang menyebut aplikasi persisnya, suara Bos jalan.
        self.run_follow_up_action(transcript, Action::CloseApp { name }, source, gate)
    }

    fn close_last(
        &self,
        transcript: String,
        source: CommandSource,
        gate: &mut Option<std::sync::MutexGuard<'_, ()>>,
        at_ms: u64,
    ) -> Outcome {
        let epoch = self.stop_epoch();
        let context = self.context_snapshot();
        if context.close_ref_exhausted {
            // Yang barusan sudah ditutup: rujukan habis, jangan
            // diam-diam bergeser menutup aplikasi sebelumnya.
            return self.clarify_outcome(
                transcript,
                "Aplikasi yang barusan sudah ditutup, Bos. Tutup aplikasi apa lagi? Sebutkan namanya.".to_string(),
            );
        }
        let Some(target) = context
            .last_app
            .clone()
            .filter(|app| app.is_fresh(at_ms, epoch))
        else {
            if context.last_app.is_some() {
                return self.expired_outcome(transcript);
            }
            return self.clarify_outcome(
                transcript,
                "Belum ada aplikasi yang baru disentuh SEMAR untuk ditutup, Bos. Aplikasi apa yang mau ditutup?".to_string(),
            );
        };
        self.close_app_ref(transcript, source, gate, target.name)
    }

    fn close_that(
        &self,
        transcript: String,
        source: CommandSource,
        gate: &mut Option<std::sync::MutexGuard<'_, ()>>,
        at_ms: u64,
    ) -> Outcome {
        // "tutup itu" (tanpa "yang") merujuk aplikasi terakhir
        // disentuh; "tutup yang itu" tetap ambigu bila riwayat
        // aplikasi lebih dari satu dan ditawarkan sebagai kandidat.
        let bentuk = crate::command::normalize_follow_up(&transcript).unwrap_or_default();
        if matches!(bentuk.as_str(), "tutup itu" | "tutup ini") {
            return self.close_last(transcript, source, gate, at_ms);
        }
        let epoch = self.stop_epoch();
        let context = self.context_snapshot();
        let history: Vec<AppRef> = context
            .app_history
            .iter()
            .filter(|app| app.is_fresh(at_ms, epoch))
            .cloned()
            .collect();
        match history.as_slice() {
            [] => self.clarify_outcome(
                transcript,
                "Belum ada aplikasi yang disentuh SEMAR untuk ditutup, Bos. Aplikasi apa yang mau ditutup?".to_string(),
            ),
            [only] => self.close_app_ref(transcript, source, gate, only.name.clone()),
            many => {
                // Ambigu: tawarkan riwayat aplikasi sebagai
                // kandidat tutup; jawaban nomor/nama memilihnya.
                let items: Vec<Candidate> = many
                    .iter()
                    .map(|app| {
                        let mut candidate =
                            Candidate::new(CandidateKind::App, app.name.clone());
                        candidate.app = Some(app.name.clone());
                        candidate
                    })
                    .collect();
                let snapshot = Self::history_snapshot_hash(&context);
                let ids = {
                    let mut context = self.context.lock().unwrap_or_else(|e| e.into_inner());
                    context.set_candidates(CandidateIntent::Close, items, at_ms, snapshot);
                    context.commit_seq = self.next_commit_seq();
                    context
                        .candidate_set
                        .as_ref()
                        .map(|set| set.items.iter().map(|c| c.id).collect::<Vec<_>>())
                        .unwrap_or_default()
                };
                self.clarification(
                    transcript,
                    "Ada beberapa aplikasi yang baru disentuh.",
                    &ids,
                    CandidateIntent::Close,
                    at_ms,
                )
            }
        }
    }

    /// "naikkan lagi 10": hanya bila aksi terakhir volume. Nilai
    /// dibaca langsung dari perangkat; delta 1..=50, hasil akhir
    /// persen dilaporkan apa adanya termasuk clamp 0..100.
    fn adjust_volume(
        &self,
        transcript: String,
        raise: bool,
        delta: Option<u16>,
        at_ms: u64,
    ) -> Outcome {
        // Delta di luar 1..=50 di-clamp, bukan ditolak.
        let delta = delta.map(|d| d.clamp(1, 50));
        let epoch = self.stop_epoch();
        let context = self.context_snapshot();
        let numeric_fresh = context
            .last_numeric
            .as_ref()
            .is_some_and(|numeric| numeric.is_fresh(at_ms, epoch));
        if !numeric_fresh || context.last_action_kind.as_deref() != Some("volume") {
            if context.last_numeric.is_some() && !numeric_fresh {
                return self.expired_outcome(transcript);
            }
            return self.clarify_outcome(
                transcript,
                "Aksi terakhir bukan volume, Bos. Volume mau dinaikkan atau diturunkan berapa persen? Sebutkan 'volume naik' atau 'volume turun' dulu.".to_string(),
            );
        }
        let step = if raise {
            VolumeAction::Up
        } else {
            VolumeAction::Down
        };
        let before = self.desktop.volume_status().ok();
        let mut applied_steps = 0usize;
        let mut failure: Option<String> = None;
        match (delta, before) {
            (Some(delta), Some(before)) => {
                let target = if raise {
                    (before.percent + delta).min(100)
                } else {
                    before.percent.saturating_sub(delta)
                };
                // Langkah backend umumnya 5 persen; berhenti saat
                // target tercapai/terlewati atau tidak ada kemajuan.
                let mut current = before.percent;
                while current != target && applied_steps < 20 {
                    if self.is_stopped() {
                        failure = Some("berhenti darurat".to_string());
                        break;
                    }
                    match self.desktop.volume(step) {
                        Ok(()) => {
                            applied_steps += 1;
                            match self.desktop.volume_status().ok() {
                                Some(status) => {
                                    let progressed = if raise {
                                        status.percent > current
                                    } else {
                                        status.percent < current
                                    };
                                    current = status.percent;
                                    if !progressed
                                        || (raise && current >= target)
                                        || (!raise && current <= target)
                                    {
                                        break;
                                    }
                                }
                                None => break,
                            }
                        }
                        Err(reason) => {
                            failure = Some(reason);
                            break;
                        }
                    }
                }
            }
            (Some(delta), None) => {
                let steps = (delta as usize).div_ceil(5);
                for _ in 0..steps {
                    if self.is_stopped() {
                        failure = Some("berhenti darurat".to_string());
                        break;
                    }
                    match self.desktop.volume(step) {
                        Ok(()) => applied_steps += 1,
                        Err(reason) => {
                            failure = Some(reason);
                            break;
                        }
                    }
                }
            }
            (None, _) => match self.desktop.volume(step) {
                Ok(()) => applied_steps = 1,
                Err(reason) => failure = Some(reason),
            },
        }
        if applied_steps == 0 {
            let reason = failure.unwrap_or_else(|| "backend volume tidak merespons".to_string());
            return Outcome::new(
                transcript,
                "SEPELE".to_string(),
                format!("Gagal: volume tidak bisa diubah: {reason}"),
            );
        }
        self.audit_best_effort(
            "volume",
            &format!("action={} follow_up=1 steps={applied_steps}", step.label()),
        );
        self.record_single_action(
            &Action::Volume { action: step },
            "tidak_terverifikasi",
            at_ms,
            None,
        );
        let after = self.desktop.volume_status().ok();
        let arah = if raise { "dinaikkan" } else { "diturunkan" };
        let parsial = match &failure {
            Some(reason) => format!(" Berhenti di tengah: {reason}."),
            None => String::new(),
        };
        let message = match (delta, before, after) {
            (Some(delta), Some(before), Some(after)) => format!(
                "Volume {arah} lagi {delta} persen dari {} persen, sekarang {} persen{}.",
                before.percent,
                after.percent,
                if after.percent == 100 && raise {
                    " (sudah maksimum)"
                } else if after.percent == 0 && !raise {
                    " (sudah minimum)"
                } else {
                    ""
                }
            ),
            (Some(delta), _, Some(after)) => format!(
                "Volume {arah} lagi {delta} persen, sekarang {} persen.",
                after.percent
            ),
            (Some(delta), _, None) => format!(
                "Volume {arah} lagi {delta} persen; persen akhir tidak terbaca dari backend volume."
            ),
            (None, _, Some(after)) => {
                format!("Volume {arah} lagi, sekarang {} persen.", after.percent)
            }
            (None, _, None) => {
                format!("Volume {arah} lagi; persen akhir tidak terbaca dari backend volume.")
            }
        };
        Outcome::new(
            transcript,
            "SEPELE".to_string(),
            format!("{message}{parsial}"),
        )
    }

    /// "lakukan hal yang sama untuk <path>": pembuatan berkas
    /// terakhir diulangi ke target baru, tetap berisiko dan wajib
    /// langsung jalan atas aksi persisnya.
    fn same_for(
        &self,
        transcript: String,
        target: &str,
        source: CommandSource,
        gate: &mut Option<std::sync::MutexGuard<'_, ()>>,
        at_ms: u64,
    ) -> Outcome {
        let epoch = self.stop_epoch();
        let repeatable = self
            .last_repeat
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .clone();
        let content = match repeatable {
            Some(Repeatable {
                kind: RepeatKind::Single(Action::CreateFile { content, .. }),
                at_ms: repeat_at,
                epoch: repeat_epoch,
                ..
            }) if repeat_epoch == epoch
                && at_ms.saturating_sub(repeat_at) <= crate::context::REF_TTL_MS =>
            {
                content
            }
            Some(_) => {
                return self.clarify_outcome(
                    transcript,
                    "Hal terakhir bukan pembuatan berkas yang masih segar, Bos. Hal yang sama untuk apa? Sebutkan perintah lengkapnya.".to_string(),
                )
            }
            None => {
                return self.clarify_outcome(
                    transcript,
                    "Belum ada hal terakhir yang bisa diulangi ke target lain, Bos. Mau membuat apa?".to_string(),
                )
            }
        };
        let path = match crate::sandbox::validate_relative_path(target) {
            Ok(path) => path,
            Err(reason) => {
                return Outcome::new(
                    transcript,
                    "KLARIFIKASI".to_string(),
                    format!("Target berkasnya belum bisa dipakai: {reason}"),
                )
            }
        };
        self.run_follow_up_action(
            transcript,
            Action::CreateFile { path, content },
            source,
            gate,
        )
    }

    fn repeat_last(
        &self,
        transcript: String,
        source: CommandSource,
        gate: &mut Option<std::sync::MutexGuard<'_, ()>>,
        at_ms: u64,
        snapshot_override: Option<String>,
    ) -> Outcome {
        let epoch = self.stop_epoch();
        let repeatable = self
            .last_repeat
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .clone();
        let Some(repeatable) = repeatable else {
            return self.clarify_outcome(
                transcript,
                "Tidak ada tugas terakhir yang bisa diulangi. Ulangi yang mana?".to_string(),
            );
        };
        if repeatable.epoch != epoch
            || at_ms.saturating_sub(repeatable.at_ms) > crate::context::REF_TTL_MS
        {
            *self.last_repeat.lock().unwrap_or_else(|e| e.into_inner()) = None;
            return self.expired_outcome(transcript);
        }
        let repeat_tainted = repeatable.tainted;
        match repeatable.kind {
            RepeatKind::Plan(commands) => {
                // Langkah sepele rencana yang diulangi sama seperti
                // aksi tunggal sepele: hanya jalan bila keadaan yang
                // menjadi dasarnya masih sama dan terverifikasi.
                // Langkah berisiko/ter-taint langsung jalan dan
                // volume dibaca langsung, jadi rencana yang isinya
                // hanya itu tidak perlu cek snapshot di sini.
                let parsed: Vec<Action> = commands
                    .iter()
                    .filter_map(|command| parse_command(command, &self.app_names()).ok())
                    .collect();
                let needs_snapshot = parsed.len() == commands.len()
                    && parsed.iter().any(|action| {
                        !step_is_risky(action) && !matches!(action, Action::Volume { .. })
                    });
                if needs_snapshot {
                    let current = match snapshot_override {
                        Some(snapshot) => Some(snapshot),
                        None => self.combined_snapshot_hash(&self.capture_state(&Action::Status)),
                    };
                    if compare_snapshot(repeatable.snapshot.as_deref(), current.as_deref())
                        != SnapshotCompare::Same
                    {
                        return self.clarify_outcome(
                            transcript,
                            "Keadaan sudah berubah atau tidak terverifikasi sejak rencana terakhir, Bos. Ulangi yang mana? Sebutkan perintah lengkapnya.".to_string(),
                        );
                    }
                }
                // Ulangi langsung jalan: langkah berisiko/
                // ter-taint langsung jalan lagi.
                // Gerbang dilepas; langkah rencana bergerbang sendiri.
                drop(gate.take());
                // Ulangi rencana ter-taint mulai ter-taint.
                let carry = LoopCarry {
                    tainted: repeat_tainted,
                    ..LoopCarry::default()
                };
                match self.run_plan_observed_with_carry("ulangi", &commands, carry) {
                    Ok(report) => Outcome::new(
                        transcript,
                        if report
                            .steps
                            .iter()
                            .any(|step| step.classification == "BERISIKO")
                        {
                            "BERISIKO".to_string()
                        } else {
                            "SEPELE".to_string()
                        },
                        report.display(),
                    ),
                    Err(reason) => {
                        Outcome::new(transcript, "GAGAL".to_string(), format!("Gagal: {reason}"))
                    }
                }
            }
            RepeatKind::Single(mut action) => {
                // Sidik jari grounding aksi asal adalah keadaan
                // pra-aksi (fokus berubah oleh aktivasi itu
                // sendiri). Ulangi langsung jalan dan sidik
                // jarinya hanya disegarkan untuk perubahan fokus
                // itu; warna/panel/jendela/keadaan lain yang
                // berubah mempertahankan sidik lama dan prasyarat
                // gagal tertutup. Izin lama tidak pernah dipakai,
                // dan pengulangan tidak menjalankan elemen berubah
                // yang warna/panelnya tidak dicatat di audit.
                let bound = bound_element_of(&action);
                if let Some((Some(identity), Some(old), _)) = bound {
                    if let Some(fresh) = self.refresh_fingerprint_focus_only(&identity, Some(&old))
                    {
                        match &mut action {
                            Action::ActivateElement {
                                grounding_fingerprint,
                                ..
                            }
                            | Action::TypeInElement {
                                grounding_fingerprint,
                                ..
                            } => *grounding_fingerprint = Some(fresh.into_boxed_str()),
                            _ => {}
                        }
                    }
                }
                // Aksi berisiko langsung jalan (itu sendiri
                // pengaman keadaan berubah); volume dibaca langsung.
                // Aksi target-persis yang pengulangannya tidak
                // bergantung keadaan layar (buka/fokus aplikasi,
                // atur volume/kecerahan/mode) juga langsung:
                // snapshot jendela berubah justru karena aksi itu
                // sendiri berjalan. Aksi sepele lain hanya
                // diulangi bila keadaan dasarnya masih sama.
                // Pengulangan eksplisit "ulangi yang tadi" boleh
                // langsung; "ulangi" polos tetap tunduk penjaga
                // snapshot keadaan.
                let eksplisit = {
                    let bentuk =
                        crate::command::normalize_follow_up(&transcript).unwrap_or_default();
                    bentuk.contains("yang tadi")
                        || bentuk.contains("yang barusan")
                        || bentuk.contains("yang terakhir")
                };
                let target_persis = eksplisit
                    && matches!(
                        action,
                        Action::Volume { .. }
                            | Action::OpenApp { .. }
                            | Action::RunApp { .. }
                            | Action::FocusApp { .. }
                            | Action::OpenSettings { .. }
                            | Action::Daily(
                                DailyAction::VolumeSet { .. }
                                    | DailyAction::BrightnessSet { .. }
                                    | DailyAction::DarkMode { .. }
                                    | DailyAction::Radio { .. }
                                    | DailyAction::Media { .. }
                                    | DailyAction::SwitchTab { .. }
                            )
                    );
                if classify_action(&action) != Classification::Risky && !target_persis {
                    let current = match snapshot_override {
                        Some(snapshot) => Some(snapshot),
                        None => self.combined_snapshot_hash(&self.capture_state(&Action::Status)),
                    };
                    if compare_snapshot(repeatable.snapshot.as_deref(), current.as_deref())
                        != SnapshotCompare::Same
                    {
                        return self.clarify_outcome(
                            transcript,
                            "Keadaan sudah berubah atau tidak terverifikasi sejak aksi terakhir, Bos. Ulangi yang mana? Sebutkan perintah lengkapnya.".to_string(),
                        );
                    }
                }
                // Aksi asal ter-taint pun langsung diulangi tanpa
                // izin; taint hanya label audit.
                let _ = repeat_tainted;
                self.run_follow_up_action(transcript, action, source, gate)
            }
        }
    }

    fn undo_last(
        &self,
        transcript: String,
        _source: CommandSource,
        _gate: &mut Option<std::sync::MutexGuard<'_, ()>>,
        at_ms: u64,
        snapshot_override: Option<String>,
    ) -> Outcome {
        let current_snapshot = match snapshot_override {
            Some(snapshot) => Some(snapshot),
            None => self.desktop_snapshot_hash(),
        };
        let decision = {
            let receipts = self.receipts.lock().unwrap_or_else(|e| e.into_inner());
            let context = self.context_snapshot();
            let undo = self.undo_actions.lock().unwrap_or_else(|e| e.into_inner());
            plan_undo_entries(
                &receipts,
                &context,
                &undo,
                at_ms,
                current_snapshot.as_deref(),
            )
        };
        match decision {
            UndoDecision::Clarify(question) => self.clarify_outcome(transcript, question),
            UndoDecision::NotReversible(reason) => {
                self.audit_best_effort("undo_rejected", "reason=not_reversible");
                Outcome::new(transcript, "SEPELE".to_string(), reason)
            }
            UndoDecision::Expired => {
                self.audit_best_effort("undo_rejected", "reason=expired");
                self.expired_outcome(transcript)
            }
            UndoDecision::ExecuteWithNote {
                receipt_id,
                inverse,
                note,
            } => self.execute_undo(transcript, receipt_id, inverse, at_ms, Some(note)),
            UndoDecision::Execute {
                receipt_id,
                inverse,
            } => self.execute_undo(transcript, receipt_id, inverse, at_ms, None),
        }
    }

    /// Jalankan kebalikan undo langsung tanpa izin, verifikasi
    /// keadaan sesudahnya, catat receipt undo tanpa redo.
    fn execute_undo(
        &self,
        transcript: String,
        receipt_id: u64,
        inverse: Action,
        at_ms: u64,
        note: Option<String>,
    ) -> Outcome {
        // Keputusan dan eksekusi di dalam gerbang serial
        // yang sama; keadaan sesudahnya diverifikasi dan
        // receipt undo dicatat tanpa menciptakan redo.
        let before = self.capture_state(&inverse);
        let message = {
            let _suppress = FlagGuard::set(&SUPPRESS_RECEIPT, true);
            let _undo = FlagGuard::set(&SUPPRESS_UNDO_ENTRY, true);
            // Kebalikan berisiko pun langsung jalan tanpa izin.
            if crate::command::classify_action(&inverse) == crate::command::Classification::Risky {
                match self.execute_risky(inverse.clone()) {
                    Ok(m) => m,
                    Err(e) => format!("Gagal: {e}"),
                }
            } else {
                self.execute_trivial_inner(&inverse)
            }
        };
        let message = match &note {
            Some(note) => format!("{message} Catatan: {note}"),
            None => message,
        };
        if message.starts_with("Gagal:") {
            return Outcome::new(transcript, "SEPELE".to_string(), message);
        }
        let after = self.capture_state(&inverse);
        let verified = match &inverse {
            Action::Volume { action } => match (before.volume, after.volume) {
                (Some(b), Some(a)) => match action {
                    VolumeAction::Up => a.percent > b.percent || a.percent >= 100,
                    VolumeAction::Down => a.percent < b.percent || a.percent == 0,
                    VolumeAction::Mute => a.muted,
                    VolumeAction::Unmute => !a.muted,
                    VolumeAction::MuteToggle => a.muted != b.muted,
                },
                _ => false,
            },
            Action::FocusApp { name } => after
                .active_app()
                .is_some_and(|app| app.eq_ignore_ascii_case(name)),
            _ => message.contains("Terverifikasi:"),
        };
        self.forget_undo(receipt_id);
        *self.last_repeat.lock().unwrap_or_else(|e| e.into_inner()) = None;
        // Receipt undo dicatat sebagai kelasnya sendiri.
        let undo_receipt_id = {
            let mut next = self
                .next_receipt_id
                .lock()
                .unwrap_or_else(|e| e.into_inner());
            let id = *next;
            *next = next.saturating_add(1);
            id
        };
        self.receipts
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .push(Receipt::new(
                undo_receipt_id,
                "batalkan".to_string(),
                "undo".to_string(),
                target_label(&inverse),
                at_ms,
                state_summary(&before),
                state_summary(&after),
                if verified {
                    "terverifikasi"
                } else {
                    "tidak_terverifikasi"
                }
                .to_string(),
                Reversibility::Irreversible,
                None,
            ));
        let seq = self.next_commit_seq();
        {
            let mut context = self.context.lock().unwrap_or_else(|e| e.into_inner());
            context.commit_seq = seq;
            context.last_task = Some("batalkan aksi terakhir".to_string());
            apply_action_refs(&mut context, &inverse, &after, at_ms);
            context.clear_candidates();
            context.selected = None;
            context.last_receipt_id = Some(undo_receipt_id);
            let hash = self.combined_snapshot_hash(&after);
            context.set_snapshot(hash, at_ms);
            context.updated_ms = at_ms;
        }
        self.audit_best_effort("undo", &format!("receipt={receipt_id}"));
        if verified {
            Outcome::new(
                transcript,
                "SEPELE".to_string(),
                format!("Dibatalkan (receipt #{receipt_id}). Terverifikasi: {message}"),
            )
        } else {
            Outcome::new(
                    transcript,
                    "SEPELE".to_string(),
                    format!(
                        "Pembatalan dijalankan tetapi tidak terverifikasi (receipt #{receipt_id}); belum tentu terbatalkan. {message}"
                    ))
        }
    }

    /// Buang rujukan undo satu receipt. Receipt-nya tetap di
    /// tumpukan sebagai bukti; yang hilang hanya kebalikannya.
    fn forget_undo(&self, receipt_id: u64) {
        self.undo_actions
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .retain(|entry| entry.receipt_id != receipt_id);
        let mut context = self.context.lock().unwrap_or_else(|e| e.into_inner());
        if context.last_receipt_id == Some(receipt_id) {
            context.last_receipt_id = None;
        }
    }
}

/// Driver nyata: satu langkah rencana lewat gerbang mesin yang sama
/// seperti perintah biasa (AiPlan), observasi terstruktur sebelum
/// dan sesudahnya. Judul jendela/nama elemen tidak masuk diff;
/// yang dicatat label aplikasi/peran/ukuran saja.
struct EngineLoopDriver<'a> {
    engine: &'a Engine,
}

impl EngineLoopDriver<'_> {
    fn observation(
        &self,
        action: &Action,
        before: &ObservedState,
        after: &ObservedState,
    ) -> Observation {
        let mut diff = Vec::new();
        if let (Some(before_windows), Some(after_windows)) = (&before.windows, &after.windows) {
            let mut remaining: Vec<&str> = after_windows.iter().map(|w| w.app.as_str()).collect();
            for window in before_windows {
                match remaining.iter().position(|app| *app == window.app) {
                    Some(i) => {
                        remaining.remove(i);
                    }
                    None => diff.push(StateDiff::WindowClosed(audit_app_label(&window.app))),
                }
            }
            for app in remaining {
                diff.push(StateDiff::WindowOpened(audit_app_label(app)));
            }
            if before.active_app() != after.active_app() {
                if let Some(app) = after.active_app() {
                    diff.push(StateDiff::ActiveWindowChanged(audit_app_label(app)));
                }
            }
        }
        if let (Some(before_elements), Some(after_elements)) = (&before.elements, &after.elements) {
            for element in after_elements {
                let identity = element.identity();
                if let Some(old) = before_elements.iter().find(|e| identity.matches(e)) {
                    if old.enabled != element.enabled
                        || old.visible != element.visible
                        || old.focused != element.focused
                    {
                        diff.push(StateDiff::ElementStateChanged {
                            label: element.role.label().to_string(),
                            state: format!(
                                "enabled={} visible={} focused={}",
                                element.enabled, element.visible, element.focused
                            ),
                        });
                    }
                }
            }
        }
        if let (Some(None), Some(Some(size))) = (before.file_len, after.file_len) {
            diff.push(StateDiff::FileCreated {
                path: target_label(action),
                size,
            });
        }
        match (before.dialog_present, after.dialog_present) {
            (Some(false), Some(true)) => diff.push(StateDiff::DialogOpened("dialog".to_string())),
            (Some(true), Some(false)) => diff.push(StateDiff::DialogClosed("dialog".to_string())),
            _ => {}
        }
        let origin = if matches!(action, Action::Read { .. } | Action::List)
            || matches!(
                action,
                Action::Daily(
                    DailyAction::ListDir { .. }
                        | DailyAction::SearchFiles { .. }
                        | DailyAction::NoteReadLast
                )
            ) {
            Origin::File
        } else {
            Origin::Desktop
        };
        Observation::new(origin, now_ms(), diff)
    }

    /// Kandidat bertipe langkah daftar: jendela tanpa dedup nama
    /// sama, elemen beridentitas, berkas sandbox dari daftar file.
    /// Maksudnya selalu Info di loop; pemilik yang menentukan
    /// tindak lanjutnya.
    fn typed_candidates(&self, action: &Action, after: &ObservedState) -> Vec<Candidate> {
        match action {
            Action::ListWindows | Action::ActiveWindow => after
                .windows
                .as_ref()
                .map(|windows| {
                    let windows: Vec<_> = if matches!(action, Action::ActiveWindow) {
                        windows.iter().filter(|w| w.focused).cloned().collect()
                    } else {
                        windows.clone()
                    };
                    self.engine.window_candidates(&windows)
                })
                .unwrap_or_default(),
            Action::ListElements => after
                .elements
                .as_ref()
                .map(|elements| self.engine.element_candidates(elements))
                .unwrap_or_default(),
            Action::ActivateElement { .. } | Action::TypeInElement { .. } => {
                element_candidate_from_action(action)
                    .map(|(candidate, _)| vec![candidate])
                    .unwrap_or_default()
            }
            Action::List => self
                .engine
                .sandbox
                .list()
                .map(|entries| {
                    entries
                        .iter()
                        .filter_map(|entry| entry.strip_prefix("file "))
                        .map(|name| {
                            let mut candidate =
                                Candidate::new(CandidateKind::File, name.to_string());
                            candidate.path = Some(PathBuf::from(name));
                            candidate.name_key = normalize_ref_name(
                                name.rsplit_once('.').map(|(stem, _)| stem).unwrap_or(name),
                            );
                            candidate
                        })
                        .collect()
                })
                .unwrap_or_default(),
            Action::Daily(DailyAction::ListDir { .. } | DailyAction::SearchFiles { .. }) => self
                .engine
                .last_file_candidates
                .lock()
                .unwrap_or_else(|e| e.into_inner())
                .iter()
                .map(|label| {
                    let name = label.rsplit('/').next().unwrap_or(label);
                    let mut candidate = Candidate::new(CandidateKind::File, label.clone());
                    candidate.name_key = normalize_ref_name(
                        name.rsplit_once('.').map(|(stem, _)| stem).unwrap_or(name),
                    );
                    candidate
                })
                .collect(),
            _ => Vec::new(),
        }
    }
}

/// Sidik target langkah elemen terikat: identitas persis + sidik
/// jari kandidat grounding yang persis. Berubah salah satu
/// berarti target berubah dari yang ter-resolve.
fn bound_element_target(
    identity: &crate::desktop_state::ElementIdentity,
    grounding_fingerprint: Option<&str>,
) -> String {
    crate::sha256::sha256_hex(
        format!(
            "{}|{}",
            identity.canonical(),
            grounding_fingerprint.unwrap_or("-")
        )
        .as_bytes(),
    )
}

/// Elemen terikat satu aksi langkah: (identitas, sidik jari
/// grounding, maksud). `None` identitas berarti langkah belum
/// diikat dan masih harus dicari dari peran+nama persis.
fn bound_element_of(
    action: &Action,
) -> Option<(
    Option<crate::desktop_state::ElementIdentity>,
    Option<String>,
    ElementIntent,
)> {
    match action {
        Action::ActivateElement {
            identity,
            grounding_fingerprint,
            ..
        } => Some((
            identity.clone(),
            grounding_fingerprint.as_deref().map(str::to_string),
            ElementIntent::Activate,
        )),
        Action::TypeInElement {
            identity,
            grounding_fingerprint,
            ..
        } => Some((
            identity.clone(),
            grounding_fingerprint.as_deref().map(str::to_string),
            ElementIntent::Type,
        )),
        _ => None,
    }
}

impl LoopDriver for EngineLoopDriver<'_> {
    fn is_stopped(&mut self) -> bool {
        self.engine.is_stopped()
    }

    fn current_target(&mut self, _command: &str, action: &Action) -> String {
        // Grounding deskriptif: targetnya kandidat terpilih
        // sekarang (identitas + sidik jarinya); ambigu/tidak
        // ketemu sidiknya unresolved.
        if matches!(action, Action::GroundElement { .. }) {
            return match self.engine.resolve_grounding_transform(action) {
                Ok(resolved) => match bound_element_of(&resolved) {
                    Some((Some(identity), fingerprint, _)) => {
                        bound_element_target(&identity, fingerprint.as_deref())
                    }
                    _ => format!("unresolved:{}", action.kind()),
                },
                Err(_) => format!("unresolved:{}", action.kind()),
            };
        }
        // Elemen yang sudah terikat identitas+sidik jari di
        // langkahnya: targetnya ikatan itu sendiri, diverifikasi
        // atas pohon sekarang. Tidak pernah direkonstruksi dari
        // peran+nama (dua elemen bernama sama akan ambigu atau
        // tertukar). Basi/ambigu/hilang mengubah sidiknya.
        if let Some((Some(identity), fingerprint, intent)) = bound_element_of(action) {
            return match self
                .engine
                .verify_bound_element(&identity, fingerprint.as_deref(), intent)
            {
                Ok(()) => bound_element_target(&identity, fingerprint.as_deref()),
                Err(_) => format!("unresolved:{}", action.kind()),
            };
        }
        // Elemen belum terikat: identitas persis yang ter-resolve
        // sekarang dari peran+nama adalah targetnya.
        let element = match action {
            Action::ActivateElement { role, name, .. } => {
                Some((*role, name.as_str(), ElementIntent::Activate))
            }
            Action::TypeInElement { name, .. } => {
                Some((ElementRole::TextField, name.as_str(), ElementIntent::Type))
            }
            _ => None,
        };
        if let Some((role, name, intent)) = element {
            return match self.engine.desktop.elements().and_then(|elements| {
                resolve_element(&elements, role, name, intent).map_err(|e| e.to_string())
            }) {
                Ok(found) => bound_element_target(&found.identity(), None),
                Err(_) => format!("unresolved:{}", action.kind()),
            };
        }
        if let Action::Daily(daily) = action {
            let mut bound = daily.clone();
            return match self.engine.bind_daily_prerequisite(&mut bound) {
                Ok(()) => target_fingerprint(&Action::Daily(bound)),
                Err(_) => format!("unresolved:{}", action.kind()),
            };
        }
        target_fingerprint(action)
    }

    fn resolve_action(&mut self, _command: &str, action: &Action) -> Result<Action, String> {
        if matches!(action, Action::GroundElement { .. }) {
            // Kandidat terpilih disimpan utuh di langkah:
            // identitas + sidik jarinya, bukan peran+nama.
            return self.engine.resolve_grounding_transform(action);
        }
        // Sudah terikat: verifikasi ikatannya atas pohon sekarang
        // dan pertahankan apa adanya. Basi/ambigu menghentikan
        // langkah sebelum eksekusi (fail-closed).
        if let Some((Some(identity), fingerprint, intent)) = bound_element_of(action) {
            self.engine
                .verify_bound_element(&identity, fingerprint.as_deref(), intent)?;
            return Ok(action.clone());
        }
        let mut resolved = action.clone();
        let element = match &resolved {
            Action::ActivateElement { role, name, .. } => {
                Some((*role, name.clone(), ElementIntent::Activate))
            }
            Action::TypeInElement { name, .. } => {
                Some((ElementRole::TextField, name.clone(), ElementIntent::Type))
            }
            _ => None,
        };
        if let Some((role, name, intent)) = element {
            let found = self.engine.desktop.elements().and_then(|elements| {
                resolve_element(&elements, role, &name, intent).map_err(|e| e.to_string())
            })?;
            match &mut resolved {
                Action::ActivateElement { identity, .. }
                | Action::TypeInElement { identity, .. } => {
                    *identity = Some(found.identity());
                }
                _ => {}
            }
        }
        if let Action::Daily(daily) = &mut resolved {
            self.engine.bind_daily_prerequisite(daily)?;
        }
        Ok(resolved)
    }

    fn execute_step(
        &mut self,
        command: &str,
        action: &Action,
        expected_target: &str,
    ) -> StepOutcome {
        // Gerbang serial dipegang melintasi observasi sebelum ->
        // ikat target -> eksekusi -> observasi sesudah, supaya
        // perintah lain tidak menyela di antara keadaan yang
        // diverifikasi. Badan perintahnya jalur terkunci
        // (`handle_loop_command`), jadi tidak ada pengambilan
        // gerbang kedua. Berhenti darurat
        // tetap preempt di luar gerbang. Receipt/konteks langkah
        // dicatat runner loop sesudah fungsi ini kembali.
        let _gate = self.engine.gate.lock().unwrap_or_else(|e| e.into_inner());
        let started = std::time::Instant::now();
        let before = self.engine.capture_state(action);
        // Grounding deskriptif diubah menjadi elemen persis dulu;
        // ambigu/tidak ketemu menghentikan langkah sebagai klarifikasi.
        let grounded_action;
        let action = if matches!(action, Action::GroundElement { .. }) {
            match self.engine.resolve_grounding_transform(action) {
                Ok(resolved) => {
                    grounded_action = resolved;
                    &grounded_action
                }
                Err(reason) => {
                    return StepOutcome {
                        status: StepStatus::Clarify,
                        message: reason,
                        candidates: Vec::new(),
                        typed_candidates: Vec::new(),
                        candidate_intent: CandidateIntent::Info,
                        before: before.clone(),
                        after: before,
                        observation: Observation::new(Origin::Desktop, now_ms(), Vec::new()),
                        duration_ms: started.elapsed().as_millis() as u64,
                        resolved_action: Some(action.clone()),
                    };
                }
            }
        } else {
            action
        };
        // Verifikasi elemen persis yang persis sebelum jalan,
        // di bawah gerbang serial, dan cocokkan dengan sidik
        // target yang ter-resolve. Langkah yang
        // sudah terikat identitas+sidik jari grounding TIDAK
        // dicari ulang dari peran+nama: dua elemen bernama sama
        // tidak ambigu di sini dan tidak bisa tertukar. Elemen
        // yang berganti/basi/ambigu di antara resolusi dan eksekusi
        // tidak pernah dijalankan dari resolusi lama.
        let mut resolved = action.clone();
        let bound = bound_element_of(&resolved);
        // Aksi katalog diikat ulang di sini; sidik terikatnya
        // harus sama dengan yang ter-resolve.
        let target_mismatch = if bound.is_none() {
            if let Action::Daily(daily) = &mut resolved {
                let _ = self.engine.bind_daily_prerequisite(daily);
            }
            target_fingerprint(&resolved) != expected_target
        } else {
            false
        };
        if let Some((identity, fingerprint, intent)) = bound {
            let verified = match &identity {
                Some(identity) => self
                    .engine
                    .verify_bound_element(identity, fingerprint.as_deref(), intent)
                    .map(|()| bound_element_target(identity, fingerprint.as_deref())),
                None => {
                    // Langkah belum terikat (tidak lewat
                    // resolve_action): cari peran+nama persis,
                    // ikat identitasnya, lalu cocokkan targetnya.
                    let element = match &resolved {
                        Action::ActivateElement { role, name, .. } => {
                            Some((*role, name.clone(), ElementIntent::Activate))
                        }
                        Action::TypeInElement { name, .. } => {
                            Some((ElementRole::TextField, name.clone(), ElementIntent::Type))
                        }
                        _ => None,
                    };
                    match element {
                        Some((role, name, intent)) => self
                            .engine
                            .desktop
                            .elements()
                            .and_then(|elements| {
                                resolve_element(&elements, role, &name, intent)
                                    .map_err(|e| e.to_string())
                            })
                            .map(|found| {
                                let identity = found.identity();
                                match &mut resolved {
                                    Action::ActivateElement { identity: slot, .. }
                                    | Action::TypeInElement { identity: slot, .. } => {
                                        *slot = Some(identity.clone());
                                    }
                                    _ => {}
                                }
                                bound_element_target(&identity, None)
                            }),
                        None => Err("langkah elemen tidak dikenal".to_string()),
                    }
                }
            };
            match verified {
                Ok(target) if target == expected_target => {}
                Ok(_) => {
                    return StepOutcome {
                        status: StepStatus::Clarify,
                        message:
                            "target elemen berubah dari yang ter-resolve; langkah tidak dijalankan"
                                .to_string(),
                        candidates: Vec::new(),
                        typed_candidates: Vec::new(),
                        candidate_intent: CandidateIntent::Info,
                        before: before.clone(),
                        after: before,
                        observation: Observation::new(Origin::Desktop, now_ms(), Vec::new()),
                        duration_ms: started.elapsed().as_millis() as u64,
                        resolved_action: Some(resolved),
                    };
                }
                Err(reason) => {
                    return StepOutcome {
                        status: StepStatus::Clarify,
                        message: reason,
                        candidates: Vec::new(),
                        typed_candidates: Vec::new(),
                        candidate_intent: CandidateIntent::Info,
                        before: before.clone(),
                        after: before,
                        observation: Observation::new(Origin::Desktop, now_ms(), Vec::new()),
                        duration_ms: started.elapsed().as_millis() as u64,
                        resolved_action: Some(resolved),
                    };
                }
            }
        } else if target_mismatch {
            return StepOutcome {
                status: StepStatus::Clarify,
                message: "target berubah dari yang ter-resolve; langkah tidak dijalankan"
                    .to_string(),
                candidates: Vec::new(),
                typed_candidates: Vec::new(),
                candidate_intent: CandidateIntent::Info,
                before: before.clone(),
                after: before,
                observation: Observation::new(Origin::Desktop, now_ms(), Vec::new()),
                duration_ms: started.elapsed().as_millis() as u64,
                resolved_action: Some(resolved),
            };
        }
        // Checkpoint ringan langkah ini sebelum jalan: syarat
        // pascanya dinilai mesin dari keadaan sesudah yang dibaca
        // ulang, bukan dari laporan eksekutor.
        let sebelum_transaksi = self.engine.snapshot_ringan(std::slice::from_ref(&resolved));
        let outcome = self.engine.handle_loop_command(command, resolved.clone());
        let (mut status, mut message) = if outcome.classification == "KLARIFIKASI" {
            (StepStatus::Clarify, outcome.message.clone())
        } else if outcome.failed {
            (StepStatus::Failed, outcome.message.clone())
        } else {
            (StepStatus::Executed, outcome.message.clone())
        };
        if status == StepStatus::Executed {
            let syarat = self
                .engine
                .syarat_rencana(std::slice::from_ref(&resolved), &sebelum_transaksi);
            let sesudah_transaksi = self.engine.snapshot_ringan(std::slice::from_ref(&resolved));
            let vonis = crate::transaksi::verifikasi_pasca(&syarat, &sesudah_transaksi);
            message = format!("{message} {}", vonis.ringkasan());
            if vonis.status == crate::transaksi::StatusPasca::Gagal {
                // Post-condition gagal: langkah tidak diklaim
                // berhasil dan sisa rencana berhenti di loop.
                status = StepStatus::Failed;
            }
            self.engine
                .vonis_langkah_rencana
                .lock()
                .unwrap_or_else(|e| e.into_inner())
                .push(vonis);
        }
        let after = self.engine.capture_state(action);
        let observation = self.observation(action, &before, &after);
        let typed_candidates = self.typed_candidates(action, &after);
        StepOutcome {
            status,
            message,
            candidates: typed_candidates
                .iter()
                .map(|candidate| candidate.label.clone())
                .collect(),
            typed_candidates,
            candidate_intent: CandidateIntent::Info,
            before,
            after,
            observation,
            duration_ms: started.elapsed().as_millis() as u64,
            resolved_action: Some(resolved),
        }
    }
}

#[cfg(test)]
mod reminder_wake_tests {
    use super::*;

    struct NoopLauncher;
    impl Launcher for NoopLauncher {
        fn launch_app(&self, _path: &Path, _args: &[String]) -> Result<(), String> {
            Ok(())
        }
        fn open_url(&self, _url: &str) -> Result<(), String> {
            Ok(())
        }
    }

    #[test]
    fn notify_membangunkan_tunggu_condvar() {
        let wake: ReminderWake = Arc::new((Mutex::new(0), Condvar::new()));
        let seen = reminder_wake_generation(&wake);
        let waiter_wake = Arc::clone(&wake);
        let (tx, rx) = std::sync::mpsc::channel();
        std::thread::spawn(move || {
            let generation = reminder_wait(&waiter_wake, seen, std::time::Duration::from_secs(30));
            let _ = tx.send(generation);
        });
        // Beri penunggu kesempatan masuk wait_timeout; notify
        // yang mendahului tunggu pun tetap terlihat lewat
        // generasi, jadi tes ini tidak balapan.
        std::thread::sleep(std::time::Duration::from_millis(100));
        let started = std::time::Instant::now();
        reminder_wake_notify(&wake);
        let generation = rx
            .recv_timeout(std::time::Duration::from_secs(5))
            .expect("notify wajib membangunkan penunggu");
        assert_eq!(generation, seen + 1);
        assert!(started.elapsed() < std::time::Duration::from_secs(5));
    }

    #[test]
    fn tunggu_tanpa_notify_habis_sesuai_batas() {
        let wake: ReminderWake = Arc::new((Mutex::new(7), Condvar::new()));
        let started = std::time::Instant::now();
        let generation = reminder_wait(&wake, 7, std::time::Duration::from_millis(150));
        assert_eq!(generation, 7);
        assert!(started.elapsed() >= std::time::Duration::from_millis(150));
        assert!(started.elapsed() < std::time::Duration::from_secs(5));
    }

    #[test]
    fn batalkan_pengingat_menyelesaikan_threadnya() {
        let dir = std::env::temp_dir().join(format!(
            "semar-reminder-wake-{}-{}",
            std::process::id(),
            crate::sha256::random_hex(8)
        ));
        std::fs::create_dir_all(&dir).unwrap();
        let sandbox = Sandbox::open(&dir).unwrap();
        let engine = Engine::with_desktop(
            sandbox,
            BTreeMap::new(),
            Box::new(NoopLauncher),
            Box::new(SystemDesktop),
        )
        .unwrap();
        let out = engine.handle_command("timer 1 jam uji bangun");
        assert!(!out.failed, "{}", out.message);
        assert_eq!(
            engine
                .reminder_threads_alive
                .load(std::sync::atomic::Ordering::SeqCst),
            1,
            "satu thread pengingat hidup"
        );
        let id = engine.reminders_snapshot()[0].id;
        let started = std::time::Instant::now();
        let out = engine.handle_command(&format!("batalkan timer {id}"));
        assert!(out.message.contains("dibatalkan"), "{}", out.message);
        // Thread wajib selesai jauh sebelum sisa tidur 30 detik:
        // cancel membangunkan Condvar-nya.
        while engine
            .reminder_threads_alive
            .load(std::sync::atomic::Ordering::SeqCst)
            != 0
        {
            assert!(
                started.elapsed() < std::time::Duration::from_secs(5),
                "thread pengingat yang dibatalkan tidak selesai <5 detik"
            );
            std::thread::sleep(std::time::Duration::from_millis(10));
        }
        assert!(engine.drain_notifications().is_empty());
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn bangun_semu_tanpa_generasi_baru_tidak_mengakhiri_tunggu() {
        // Predicate loop: notify_all tanpa menaikkan generasi
        // (bangun semu / notify untuk pengingat lain) tidak boleh
        // mengakhiri tunggu sebelum batasnya.
        let wake: ReminderWake = Arc::new((Mutex::new(3), Condvar::new()));
        let waiter_wake = Arc::clone(&wake);
        let (tx, rx) = std::sync::mpsc::channel();
        std::thread::spawn(move || {
            let generation = reminder_wait(&waiter_wake, 3, std::time::Duration::from_millis(600));
            let _ = tx.send(generation);
        });
        std::thread::sleep(std::time::Duration::from_millis(100));
        wake.1.notify_all();
        // Masih menunggu sesudah bangun semu.
        assert!(rx
            .recv_timeout(std::time::Duration::from_millis(200))
            .is_err());
        let generation = rx
            .recv_timeout(std::time::Duration::from_secs(5))
            .expect("tunggu selesai pada batasnya");
        assert_eq!(generation, 3);
    }

    #[test]
    fn batalkan_satu_pengingat_yang_lain_tetap_hidup() {
        let dir = std::env::temp_dir().join(format!(
            "semar-reminder-wake-dua-{}-{}",
            std::process::id(),
            crate::sha256::random_hex(8)
        ));
        std::fs::create_dir_all(&dir).unwrap();
        let sandbox = Sandbox::open(&dir).unwrap();
        let engine = Engine::with_desktop(
            sandbox,
            BTreeMap::new(),
            Box::new(NoopLauncher),
            Box::new(SystemDesktop),
        )
        .unwrap();
        for label in ["uji satu", "uji dua"] {
            let out = engine.handle_command(&format!("timer 1 jam {label}"));
            assert!(!out.failed, "{}", out.message);
        }
        let alive = || {
            engine
                .reminder_threads_alive
                .load(std::sync::atomic::Ordering::SeqCst)
        };
        assert_eq!(alive(), 2);
        let ids: Vec<u64> = engine.reminders_snapshot().iter().map(|e| e.id).collect();
        let started = std::time::Instant::now();
        engine.handle_command(&format!("batalkan timer {}", ids[0]));
        // Thread yang dibatalkan selesai cepat; yang lain bangun,
        // memeriksa dirinya masih aktif, dan tidur lagi.
        while alive() != 1 {
            assert!(
                started.elapsed() < std::time::Duration::from_secs(5),
                "thread terbatal tidak selesai <5 detik"
            );
            std::thread::sleep(std::time::Duration::from_millis(10));
        }
        std::thread::sleep(std::time::Duration::from_millis(200));
        assert_eq!(alive(), 1, "pengingat lain tidak ikut mati");
        engine.handle_command(&format!("batalkan timer {}", ids[1]));
        while alive() != 0 {
            assert!(
                started.elapsed() < std::time::Duration::from_secs(5),
                "thread kedua tidak selesai <5 detik"
            );
            std::thread::sleep(std::time::Duration::from_millis(10));
        }
        assert!(engine.drain_notifications().is_empty());
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn batalkan_gagal_simpan_mengembalikan_entri_dan_threadnya() {
        // Pembatalan yang gagal disimpan mengembalikan entri ke
        // daftar; entri itu wajib punya thread lagi (thread asal
        // bisa sudah selesai selama simpan gagal), kalau tidak
        // pengingatnya hidup di daftar tetapi tidak pernah
        // berbunyi sampai restart.
        let dir = std::env::temp_dir().join(format!(
            "semar-reminder-gagal-simpan-{}-{}",
            std::process::id(),
            crate::sha256::random_hex(8)
        ));
        std::fs::create_dir_all(&dir).unwrap();
        let sandbox = Sandbox::open(&dir).unwrap();
        let engine = Engine::with_desktop(
            sandbox,
            BTreeMap::new(),
            Box::new(NoopLauncher),
            Box::new(SystemDesktop),
        )
        .unwrap();
        let out = engine.handle_command("timer 1 jam uji gagal simpan");
        assert!(!out.failed, "{}", out.message);
        let alive = || {
            engine
                .reminder_threads_alive
                .load(std::sync::atomic::Ordering::SeqCst)
        };
        assert_eq!(alive(), 1);
        let id = engine.reminders_snapshot()[0].id;
        // Berkas pengingat diganti folder: simpan berikutnya gagal.
        let path = dir.join(REMINDERS_FILE);
        std::fs::remove_file(&path).unwrap();
        std::fs::create_dir(&path).unwrap();
        let out = engine.handle_command(&format!("batalkan timer {id}"));
        assert!(
            !out.message.contains("dibatalkan"),
            "batal gagal simpan tidak boleh mengaku berhasil: {}",
            out.message
        );
        assert_eq!(engine.reminders_snapshot().len(), 1, "entri kembali");
        assert_eq!(alive(), 2, "thread pengganti wajib hidup");
        // Bersihkan: batalkan sungguhan, kedua thread selesai,
        // tidak ada notifikasi hantu.
        std::fs::remove_dir(&path).unwrap();
        let out = engine.handle_command(&format!("batalkan timer {id}"));
        assert!(out.message.contains("dibatalkan"), "{}", out.message);
        let started = std::time::Instant::now();
        while alive() != 0 {
            assert!(
                started.elapsed() < std::time::Duration::from_secs(5),
                "thread pengingat tidak selesai <5 detik"
            );
            std::thread::sleep(std::time::Duration::from_millis(10));
        }
        assert!(engine.drain_notifications().is_empty());
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn pin_metadata_sama_tanpa_hash_isi_berubah_terdeteksi() {
        // Regresi demo >30 detik: buka aplikasi tidak boleh
        // hash ulang seluruh biner besar bila metadata persis
        // sama; isi yang berubah tetap terdeteksi hash penuh.
        let dir =
            std::env::temp_dir().join(format!("semar-pin-{}-{}", std::process::id(), now_ms()));
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join("app.bin");
        std::fs::write(&path, b"isi awal aplikasi").unwrap();
        let pin = fingerprint_app(&path).expect("pin awal");
        assert!(pin.sha256.is_some());
        let metadata = identitas_metadata_app(&path).expect("metadata");
        assert!(metadata.sha256.is_none(), "jalur cepat tanpa hash isi");
        assert!(pin.metadata_sama(&metadata));

        std::fs::write(&path, b"isi lain yang lebih panjang").unwrap();
        let metadata_baru = identitas_metadata_app(&path).expect("metadata baru");
        assert!(!pin.metadata_sama(&metadata_baru));
        let pin_baru = fingerprint_app(&path).expect("pin baru");
        assert_ne!(pin.sha256, pin_baru.sha256);
        let _ = std::fs::remove_dir_all(&dir);
    }
}
