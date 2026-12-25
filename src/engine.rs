//! Mesin SEMAR: menjalankan aksi sepele langsung, menahan aksi berisiko
//! sampai ada persetujuan eksplisit, dan menolak sisanya.

use std::collections::{BTreeMap, BTreeSet};
use std::fs::OpenOptions;
use std::io::Write;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::Mutex;
use std::time::{SystemTime, UNIX_EPOCH};

use crate::approval::{
    approval_matches_target, approval_summary, target_fingerprint, ApprovalSource, ApprovalStore,
    VoiceApproval, DEFAULT_TTL_SECS,
};
use crate::command::{
    classify_action, is_destructive_or_external, parse_command, parse_follow_up,
    reads_untrusted_content, target_label, url_host, url_resolves_locally, Action, Classification,
    FollowUpPhrase,
};
use crate::context::{ContextState, FollowUp};
use crate::desktop::{Desktop, SystemDesktop, VolumeAction};
use crate::desktop_state::{
    re_resolve_element, resolve_element, validate_png, ElementIntent, ElementRole,
    MAX_SCREENSHOT_BYTES,
};
use crate::observe::{Observation, Origin, StateDiff, Taint};
use crate::receipt::{Receipt, ReceiptStack, Reversibility};
use crate::sandbox::Sandbox;
use crate::tray::{tray_summary, TrayState};
use crate::verify::{
    check_freshness, verify_activate, verify_close_transition, verify_focus, verify_screenshot,
    verify_step_invariant, verify_typed_transition, verify_volume, with_freshness, Invariant,
    ObservedState, Verification,
};
use crate::voice::{is_voice_approval, prepare_voice_command, spoken_summary, CommandSource};
use crate::voiceprint::{VoiceDecision, VoiceGuard, VoiceProfile};

/// Aplikasi yang boleh dibuka: nama -> path absolut + argumen tetap.
/// Pengguna tidak pernah bisa menambah argumen sendiri.
#[derive(Debug, Clone)]
pub struct AllowApp {
    pub path: PathBuf,
    pub args: Vec<String>,
}

/// Program yang tidak boleh menjadi aplikasi izin: interpreter,
/// pembuka generik, dan alat serbaguna yang bisa menjalankan perintah
/// lain. Daftar ini pertahanan berlapis; konfigurasi operator tetap
/// sumber kepercayaan utamanya.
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

/// Ekstensi skrip: berkas seperti ini tidak pernah aplikasi izin,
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

pub fn validate_allow_app(name: &str, app: &AllowApp) -> Result<(), String> {
    if name.is_empty()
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
    let base = app
        .path
        .file_name()
        .map(|n| n.to_string_lossy().into_owned())
        .unwrap_or_default();
    if interpreter_basename(&base) {
        return Err(format!(
            "aplikasi '{name}' adalah interpreter/alat serbaguna ({base}), ditolak sebagai aplikasi izin"
        ));
    }
    // flatpak/snap adalah cara sah membuka app GUI, tetapi hanya
    // bentuk run polos: --command/--env/--filesystem dan subcommand
    // lain adalah jalur shell bebas.
    let stem_lower = base.to_ascii_lowercase();
    let stem_plain = stem_lower
        .strip_suffix(".exe")
        .unwrap_or(stem_lower.as_str());
    if stem_plain == "flatpak" || stem_plain == "snap" {
        let args_ok = app.args.first().map(|a| a == "run").unwrap_or(false)
            && app.args.len() == 2
            && !app.args[1].starts_with('-');
        if !args_ok {
            return Err(format!(
                "aplikasi '{name}' ({base}) hanya boleh argumen tetap 'run <app-id>' polos, ditolak"
            ));
        }
    }
    // Bila target ada, periksa nama akhir sesudah symlink diselesaikan:
    // tautan bernama "editor" ke python tetap ditolak.
    if let Ok(canonical) = std::fs::canonicalize(&app.path) {
        let target_base = canonical
            .file_name()
            .map(|n| n.to_string_lossy().into_owned())
            .unwrap_or_default();
        if interpreter_basename(&target_base) {
            return Err(format!(
                "aplikasi '{name}' menunjuk ke interpreter ({target_base}), ditolak"
            ));
        }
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
}

pub struct SystemLauncher;

impl Launcher for SystemLauncher {
    fn launch_app(&self, path: &Path, args: &[String]) -> Result<(), String> {
        Command::new(path)
            .args(args)
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .spawn()
            .map(reap)
            .map_err(|e| format!("tidak bisa membuka aplikasi {}: {e}", path.display()))
    }

    fn open_url(&self, url: &str) -> Result<(), String> {
        // Pembuka bawaan sistem, dipanggil langsung tanpa shell; URL sudah
        // divalidasi https dan menjadi satu argumen utuh (bukan flag).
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
        Command::new(opener)
            .arg(url)
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .spawn()
            .map(reap)
            .map_err(|e| format!("tidak bisa membuka URL: {e}"))
    }
}

#[derive(Debug, Clone)]
pub struct PendingInfo {
    pub hash: String,
    pub expiry_unix: u64,
    pub action_display: String,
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
    pub pending: Option<PendingInfo>,
    /// Penolakan sidik suara eksplisit: server memakai ini untuk
    /// membatalkan cooldown transkrip, bukan menebak dari pesan.
    pub voice_rejected: bool,
}

impl Outcome {
    fn new(
        transcript: String,
        classification: String,
        message: String,
        pending: Option<PendingInfo>,
    ) -> Self {
        let speak = spoken_summary(&classification, &message, pending.is_some());
        // Satu titik penentuan gagal di dalam mesin: BLOCK selalu
        // gagal, dan execute_trivial menandai kegagalannya "Gagal:".
        let failed = classification == "BLOCK" || message.starts_with("Gagal:");
        Self {
            transcript,
            classification,
            message,
            failed,
            speak,
            pending,
            voice_rejected: false,
        }
    }
}

pub fn now_unix() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0)
}

/// Escape karakter kontrol/format dari isi berkas/nama berkas sebelum
/// ditampilkan, supaya escape ANSI/bidi dari berkas tidak menipu
/// terminal atau layar persetujuan. Baris baru dan tab dipertahankan.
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

fn check_url_target_with(url: &str, resolves_locally: fn(&str) -> bool) -> Result<(), String> {
    if resolves_locally(url) {
        return Err("host URL mengarah ke jaringan lokal/privat".to_string());
    }
    Ok(())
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
    /// Hash isi streaming; None bila berkas > 256 MiB (tuple
    /// identitas saja, residu dinyatakan di SECURITY.md).
    sha256: Option<[u8; 32]>,
}

fn fingerprint_app(path: &Path) -> Option<PinIdentity> {
    use std::io::Read;
    let canonical = std::fs::canonicalize(path).ok()?;
    if !canonical.is_file() {
        return None;
    }
    let meta = std::fs::metadata(&canonical).ok()?;
    let modified_ns = meta
        .modified()
        .ok()
        .and_then(|t| t.duration_since(UNIX_EPOCH).ok())
        .map(|d| d.as_nanos());
    let sha256 = if meta.len() <= 256 * 1024 * 1024 {
        let mut file = std::fs::File::open(&canonical).ok()?;
        let mut hasher = crate::sha256::Sha256::new();
        let mut buf = [0u8; 64 * 1024];
        loop {
            match file.read(&mut buf) {
                Ok(0) => break,
                Ok(n) => hasher.update(&buf[..n]),
                Err(_) => return None,
            }
        }
        Some(hasher.finalize())
    } else {
        None
    };
    Some(PinIdentity {
        canonical,
        len: meta.len(),
        modified_ns,
        sha256,
    })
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
    approvals: ApprovalStore,
    stopped: Mutex<bool>,
    /// Persetujuan yang dicabut `preempt` sebelum gerbang didapat.
    preempted: std::sync::atomic::AtomicUsize,
    /// Gerbang serial: berhenti darurat dan persetujuan tidak balapan.
    gate: Mutex<()>,
    notifications: Mutex<Vec<String>>,
    launcher: Box<dyn Launcher>,
    desktop: Box<dyn Desktop>,
    /// Pemeriksa tujuan URL; bawaan resolusi DNS nyata. Bisa diganti
    /// penanam/tes supaya tidak bergantung jaringan mesin.
    url_resolves_locally: fn(&str) -> bool,
    /// Sidik suara Bos: bila terdaftar, perintah suara wajib cocok.
    voice_guard: Mutex<VoiceGuard>,
    /// Receipt tiap aksi yang benar-benar terjadi (maks 50, undo).
    receipts: Mutex<ReceiptStack>,
    /// State konteks minimal untuk follow-up ulangi/batalkan/yang tadi.
    context: Mutex<ContextState>,
    next_receipt_id: Mutex<u64>,
    /// Aksi kebalikan untuk receipt reversibel: (id receipt, aksi
    /// undo, hash snapshot sesudah aksi asal).
    undo_actions: Mutex<Vec<(u64, Action, Option<String>)>>,
    /// Yang bisa diulangi: rencana loop terakhir atau aksi tunggal
    /// terakhir. Izin tidak ikut tersimpan di sini.
    last_repeat: Mutex<Option<Repeatable>>,
    /// Selama loop observasi jalan, runner yang mencatat receipt/
    /// konteks; pencatatan otomatis aksi tunggal dimatikan supaya
    /// tidak dobel.
    suppress_receipt: Mutex<bool>,
}

#[derive(Debug, Clone)]
enum Repeatable {
    Plan(Vec<String>),
    Single(Action),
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

impl Engine {
    pub fn new(
        sandbox: Sandbox,
        apps: BTreeMap<String, AllowApp>,
        launcher: Box<dyn Launcher>,
    ) -> Result<Self, String> {
        Self::with_ttl(sandbox, apps, launcher, DEFAULT_TTL_SECS)
    }

    pub fn with_ttl(
        sandbox: Sandbox,
        apps: BTreeMap<String, AllowApp>,
        launcher: Box<dyn Launcher>,
        approval_ttl_secs: u64,
    ) -> Result<Self, String> {
        Self::with_desktop(
            sandbox,
            apps,
            launcher,
            Box::new(SystemDesktop),
            approval_ttl_secs,
        )
    }

    pub fn with_desktop(
        sandbox: Sandbox,
        apps: BTreeMap<String, AllowApp>,
        launcher: Box<dyn Launcher>,
        desktop: Box<dyn Desktop>,
        approval_ttl_secs: u64,
    ) -> Result<Self, String> {
        for (name, app) in &apps {
            validate_allow_app(name, app)?;
        }
        let pinned = apps
            .iter()
            .map(|(n, a)| (n.clone(), fingerprint_app(&a.path)))
            .collect();
        let voice_guard = load_voice_guard(&sandbox);
        Ok(Self {
            voice_guard: Mutex::new(voice_guard),
            sandbox,
            apps,
            pinned,
            approvals: ApprovalStore::new(approval_ttl_secs),
            audit_lock: Mutex::new(()),
            stop_epoch: std::sync::atomic::AtomicU64::new(0),
            stopped: Mutex::new(false),
            preempted: std::sync::atomic::AtomicUsize::new(0),
            gate: Mutex::new(()),
            notifications: Mutex::new(Vec::new()),
            launcher,
            desktop,
            url_resolves_locally,
            receipts: Mutex::new(ReceiptStack::new()),
            context: Mutex::new(ContextState::new()),
            next_receipt_id: Mutex::new(1),
            undo_actions: Mutex::new(Vec::new()),
            last_repeat: Mutex::new(None),
            suppress_receipt: Mutex::new(false),
        })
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
        let current = fingerprint_app(&app.path)
            .ok_or_else(|| format!("target aplikasi '{name}' hilang/tidak terbaca; ditolak"))?;
        if current != *expected {
            return Err(format!(
                "target/isi aplikasi '{name}' berubah sejak SEMAR dijalankan; ditolak (update sah: restart SEMAR)"
            ));
        }
        Ok(expected.canonical.clone())
    }

    pub fn stop_epoch(&self) -> u64 {
        self.stop_epoch.load(std::sync::atomic::Ordering::SeqCst)
    }

    /// Ganti pemeriksa tujuan URL (untuk tes/penanaman). Bawaan:
    /// resolusi DNS nyata, host yang menunjuk lokal/privat ditolak.
    pub fn set_url_local_check(&mut self, check: fn(&str) -> bool) {
        self.url_resolves_locally = check;
    }

    pub fn sandbox(&self) -> &Sandbox {
        &self.sandbox
    }

    pub fn app_names(&self) -> BTreeSet<String> {
        self.apps.keys().cloned().collect()
    }

    pub fn is_stopped(&self) -> bool {
        *self.stopped.lock().unwrap_or_else(|e| e.into_inner())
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
        let state = TrayState::derive(self.is_stopped(), self.pending_count(), listening);
        tray_summary(state, self.pending_count(), self.has_voice_profile())
    }

    /// Audit rencana Mandor: hanya hitungan, tidak pernah tujuan,
    /// ringkasan AI, atau isi langkah (bisa memuat teks sensitif).
    pub fn audit_mandor_plan(&self, planned: usize, executed: usize, halted: bool) {
        self.audit_best_effort(
            "mandor_plan",
            &format!("planned={planned} executed={executed} halted={halted}"),
        );
    }

    pub fn pending_count(&self) -> usize {
        self.approvals.pending_count(now_unix())
    }

    /// Catat audit terstruktur. Pemanggil wajib hanya memberi detail aman:
    /// tanpa isi berkas, tanpa token, tanpa teks notifikasi, URL hanya host.
    fn audit(&self, event: &str, detail: &str) -> Result<(), String> {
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
        let path = self.sandbox.audit_path();
        // Berkas audit yang diganti symlink/fifo tidak pernah diikuti:
        // audit tidak boleh menulis ke luar sandbox.
        if let Ok(meta) = std::fs::symlink_metadata(&path) {
            if meta.file_type().is_symlink() || !meta.is_file() {
                return Err("berkas audit bukan berkas biasa, ditolak".to_string());
            }
        }
        // Rotasi sederhana: audit tidak tumbuh tanpa batas.
        if let Ok(meta) = std::fs::symlink_metadata(&path) {
            if meta.is_file() && meta.len() > 1_000_000 {
                let rotated = path.with_extension("log.1");
                let _ = std::fs::remove_file(&rotated);
                let _ = std::fs::rename(&path, &rotated);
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

    /// Tangani satu perintah teks. Aksi sepele langsung jalan; aksi
    /// berisiko hanya didaftarkan sebagai menunggu persetujuan.
    pub fn handle_command(&self, input: &str) -> Outcome {
        self.handle_command_source(input, CommandSource::Text)
    }

    /// Tangani perintah dari teks atau suara. Suara Bos adalah
    /// persetujuan mutlak: aksi berisiko yang diucapkan langsung
    /// dijalankan, dan kata persetujuan menyetujui aksi terbaru yang
    /// menunggu. Kategori BLOCK tetap ditolak dari sumber mana pun,
    /// dan transkrip asli tetap ditampilkan.
    pub fn handle_command_source(&self, input: &str, source: CommandSource) -> Outcome {
        self.handle_command_features(input, source, None)
    }

    /// Seperti `handle_command_source`, ditambah ciri suara dari HUD.
    /// Bila sidik suara Bos terdaftar, perintah suara yang cirinya
    /// tidak cocok ditolak — kecuali berhenti, yang selalu lolos.
    pub fn handle_command_features(
        &self,
        input: &str,
        source: CommandSource,
        features: Option<&[f64]>,
    ) -> Outcome {
        self.handle_command_mode(input, source, features, None, None)
    }

    /// Satu langkah rencana yang sudah melewati gerbang loop:
    /// aksi persisnya (identitas elemen sudah terikat) dan apakah
    /// pemilik sudah menyetujuinya di loop. Langkah berisiko tanpa
    /// persetujuan loop tidak pernah jalan lewat jalur ini.
    /// Pemanggil (`execute_step`) sudah memegang gerbang serial
    /// melintasi observasi sebelum/sesudah langkah ini.
    fn handle_loop_command(&self, command: &str, action: Action, approved: bool) -> Outcome {
        self.handle_command_locked(
            command,
            CommandSource::AiPlan,
            Some(approved),
            Some(action),
            None,
        )
    }

    /// Penolakan sidik suara, bila ada: disarm persetujuan suara,
    /// audit, dan hasil BLOCK yang sama persis di mana pun ia
    /// diputuskan. Audit penolakan tanpa ciri di-rate-limit oleh
    /// penghitung terpisah di penjaga (respons tidak berubah dan
    /// tidak membocorkan hitungannya); penolakan lain diaudit
    /// setiap kali seperti sebelumnya.
    fn voice_rejection(&self, input: &str, features: Option<&[f64]>) -> Option<Outcome> {
        let check = self
            .voice_guard
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .check_detailed(features, now_ms());
        if !matches!(
            check.decision,
            VoiceDecision::Rejected | VoiceDecision::LockedOut
        ) {
            return None;
        }
        self.approvals.disarm_voice();
        if check.missing_features {
            if let Some(count) = check.missing_features_audit {
                self.audit_best_effort(
                    "voiceprint_rejected",
                    &format!("locked=0 missing_features={count}"),
                );
            }
        } else {
            self.audit_best_effort(
                "voiceprint_rejected",
                if check.decision == VoiceDecision::LockedOut {
                    "locked=1"
                } else {
                    "locked=0"
                },
            );
        }
        let mut outcome = Outcome::new(
            input.to_string(),
            "BLOCK".to_string(),
            "Ditolak: suara tidak cocok dengan sidik suara Bos. Perintah teks tetap bisa."
                .to_string(),
            None,
        );
        outcome.voice_rejected = true;
        Some(outcome)
    }

    fn handle_command_mode(
        &self,
        input: &str,
        source: CommandSource,
        features: Option<&[f64]>,
        loop_approved: Option<bool>,
        pre_resolved: Option<Action>,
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
        // Pra-cek suara di luar gerbang: penolakan jelas tidak
        // antre di belakang aksi yang sedang jalan. Ini bukan
        // keputusan akhir — keadaan penjaga bisa berubah selama
        // menunggu gerbang (profil diganti/dihapus, kunci terpasang
        // oleh kegagalan lain), jadi pemeriksaan yang sama persis
        // diulang otoritatif sesudah gerbang didapat, sebelum
        // persetujuan/eksekusi apa pun. Berhenti tidak pernah
        // diperiksa sidiknya di kedua tempat.
        if source == CommandSource::Voice && !is_stop {
            if let Some(outcome) = self.voice_rejection(input, features) {
                return outcome;
            }
        }
        let gate = self.gate.lock().unwrap_or_else(|e| e.into_inner());
        if source == CommandSource::Voice && !is_stop {
            if let Some(outcome) = self.voice_rejection(input, features) {
                return outcome;
            }
        }
        self.handle_command_locked(input, source, loop_approved, pre_resolved, Some(gate))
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
        loop_approved: Option<bool>,
        pre_resolved: Option<Action>,
        _gate: Option<std::sync::MutexGuard<'_, ()>>,
    ) -> Outcome {
        let transcript = input.to_string();
        let effective: String = match source {
            CommandSource::Text | CommandSource::AiPlan => input.to_string(),
            CommandSource::Voice => match prepare_voice_command(input) {
                Ok(command) => command,
                Err(reason) => {
                    // Ucapan yang ditolak pun menggantikan layar:
                    // "ya" berikutnya tidak boleh menyetujui aksi lama.
                    self.approvals.disarm_voice();
                    // Kode tetap, bukan teks bebas: audit tidak pernah
                    // memantulkan transkrip walau pesan berubah nanti.
                    let code = if reason.contains("panjang") {
                        "terlalu_panjang"
                    } else if reason.contains("terlihat") {
                        "tak_terlihat"
                    } else {
                        "kosong"
                    };
                    self.audit_best_effort("voice_blocked", &format!("reason={code}"));
                    return Outcome::new(
                        transcript,
                        "BLOCK".to_string(),
                        format!("Ditolak: {reason}"),
                        None,
                    );
                }
            },
        };

        if source == CommandSource::Voice && is_voice_approval(&effective) {
            // Atomik di store: tidak ada jendela cek-reset lalu
            // ambil-hash tempat pendaftaran lain bisa menyela.
            return match self.approvals.approve_latest_voice(now_unix()) {
                Ok(VoiceApproval::Approved(action)) => {
                    self.audit_best_effort("voice_approval", "");
                    match self.execute_approved(action) {
                        Ok(message) => {
                            Outcome::new(transcript, "BERISIKO".to_string(), message, None)
                        }
                        Err(reason) => Outcome::new(
                            transcript,
                            "BLOCK".to_string(),
                            format!("Ditolak: {reason}"),
                            None,
                        ),
                    }
                }
                Ok(VoiceApproval::ResetPending) => {
                    self.audit_best_effort("voice_reset_blocked", "");
                    Outcome::new(
                        transcript,
                        "BLOCK".to_string(),
                        "Ditolak: reset tidak bisa lewat suara. Klik Reset di HUD.".to_string(),
                        None,
                    )
                }
                Ok(VoiceApproval::None) => Outcome::new(
                    transcript,
                    "SEPELE".to_string(),
                    "Tidak ada aksi berisiko yang menunggu persetujuan, Bos.".to_string(),
                    None,
                ),
                Err(reason) => Outcome::new(
                    transcript,
                    "BLOCK".to_string(),
                    format!("Ditolak: {reason}"),
                    None,
                ),
            };
        }

        self.approvals.disarm_voice();

        // Follow-up sederhana Bos ("ulangi"/"batalkan"/"yang tadi")
        // diselesaikan dari state konteks, bukan parser katalog dan
        // bukan kategori aksi baru. Rencana AI tidak pernah bisa
        // memicunya: asal AiPlan melewati jalur ini. Syarat gerbang
        // dipegang fungsi ini sendiri menjaga jalur pemanggil yang
        // memegang gerbang di luar (`execute_step`) tidak pernah
        // masuk follow-up yang mengambil gerbang lagi.
        if source != CommandSource::AiPlan
            && _gate.is_some()
            && parse_follow_up(&effective).is_some()
        {
            // Lepas gerbang serial dulu: "ulangi" rencana menjalankan
            // langkah lewat handle_command lagi, yang mengambil
            // gerbang yang sama per langkah.
            drop(_gate);
            if let Some(outcome) = self.handle_follow_up(&effective) {
                return outcome;
            }
            return Outcome::new(
                transcript,
                "SEPELE".to_string(),
                "Tidak ada konteks yang bisa dilanjutkan.".to_string(),
                None,
            );
        }

        let mut action = match pre_resolved {
            Some(action) => action,
            None => match parse_command(&effective, &self.app_names()) {
                Ok(action) => action,
                Err(reason) => {
                    // Tanpa alasan/isi: kata tak dikenal bisa saja kata sandi.
                    self.audit_best_effort(
                        "blocked",
                        &format!("source={} bytes={}", source.label(), effective.len()),
                    );
                    return Outcome::new(
                        transcript,
                        Classification::Blocked(reason.clone()).label().to_string(),
                        format!("Ditolak: {reason}"),
                        None,
                    );
                }
            },
        };
        if source == CommandSource::Voice && matches!(action, Action::Reset) {
            self.audit_best_effort("voice_reset_blocked", "");
            return Outcome::new(
                transcript,
                "BLOCK".to_string(),
                "Ditolak: reset tidak bisa lewat suara. Klik Reset di HUD.".to_string(),
                None,
            );
        }
        if source == CommandSource::Voice {
            self.audit_best_effort("voice_command", &format!("kind={}", action.kind()));
        }
        // Sadar-asal: usulan AI bukan perintah Bos. Baca/daftar dari
        // rencana AI naik kelas jadi berisiko; notifikasi, klik,
        // tangkap layar, dan kendali darurat ditolak dari rencana.
        if source == CommandSource::AiPlan
            && matches!(
                action,
                Action::Notify { .. }
                    | Action::Stop
                    | Action::Reset
                    | Action::Screenshot { .. }
                    | Action::ClickMouse { .. }
            )
        {
            self.audit_best_effort("blocked", &format!("source=ai_plan kind={}", action.kind()));
            return Outcome::new(
                transcript,
                "BLOCK".to_string(),
                "Ditolak: langkah itu tidak boleh datang dari rencana Mandor.".to_string(),
                None,
            );
        }
        let classification = if source == CommandSource::AiPlan
            && matches!(
                action,
                Action::Read { .. }
                    | Action::List
                    | Action::ListWindows
                    | Action::ListElements
                    | Action::ActiveWindow
            ) {
            "BERISIKO".to_string()
        } else {
            classify_action(&action).label().to_string()
        };

        if self.is_stopped() && !matches!(action, Action::Status | Action::Stop | Action::Reset) {
            self.audit_best_effort("blocked_stopped", &format!("kind={}", action.kind()));
            return Outcome::new(
                transcript,
                "BLOCK".to_string(),
                "SEMAR sedang berhenti darurat. Reset dulu untuk mengaktifkan lagi.".to_string(),
                None,
            );
        }

        if classification == "BERISIKO" {
            // Periksa prasyarat sebelum meminta izin, supaya yang
            // disetujui adalah aksi yang benar-benar bisa jalan.
            // Aksi elemen: cari elemen persisnya sekarang dan ikat
            // identitasnya ke hash persetujuan. Nol/ambigu/nonaktif/
            // tersembunyi/berbahaya ditolak sebelum ada persetujuan.
            let element_check: Option<Result<(), String>> = match &mut action {
                Action::ActivateElement {
                    role,
                    name,
                    identity,
                } if identity.is_none() => Some(
                    self.desktop
                        .elements()
                        .and_then(|elements| {
                            resolve_element(&elements, *role, name, ElementIntent::Activate)
                                .map_err(|e| e.to_string())
                        })
                        .map(|found| *identity = Some(found.identity())),
                ),
                Action::TypeInElement { name, identity, .. } if identity.is_none() => Some(
                    self.desktop
                        .elements()
                        .and_then(|elements| {
                            resolve_element(
                                &elements,
                                ElementRole::TextField,
                                name,
                                ElementIntent::Type,
                            )
                            .map_err(|e| e.to_string())
                        })
                        .map(|found| *identity = Some(found.identity())),
                ),
                Action::Screenshot { path } => Some(self.sandbox.check_create(path).map(|_| ())),
                Action::OpenUrl { url } => {
                    Some(check_url_target_with(url, self.url_resolves_locally))
                }
                _ => None,
            };
            if let Some(Err(reason)) = element_check {
                self.audit_best_effort(
                    "blocked",
                    &format!("kind={} reason=prasyarat", action.kind()),
                );
                return Outcome::new(
                    transcript,
                    "BLOCK".to_string(),
                    format!("Ditolak: {reason}"),
                    None,
                );
            }
            if let Action::CreateFile { path, .. } = &action {
                if let Err(reason) = self.sandbox.check_create(path) {
                    self.audit_best_effort(
                        "blocked",
                        &format!(
                            "kind=create_file path={} reason={reason}",
                            audit_path_label(path)
                        ),
                    );
                    return Outcome::new(
                        transcript,
                        "BLOCK".to_string(),
                        format!("Ditolak: {reason}"),
                        None,
                    );
                }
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
                other => format!("kind={}", other.kind()),
            };
            let request = if source == CommandSource::AiPlan {
                self.approvals
                    .request_origin_risky(action.clone(), now_unix())
            } else {
                self.approvals.request(action.clone(), now_unix())
            };
            return match request {
                Ok((hash, expiry)) => {
                    // Audit sesudah pendaftaran berhasil; bila audit
                    // gagal, persetujuan dibatalkan (fail-closed).
                    if let Err(reason) = self.audit("approval_requested", &detail) {
                        self.approvals.reject(&hash);
                        return Outcome::new(
                            transcript,
                            "BLOCK".to_string(),
                            format!("Ditolak: {reason}"),
                            None,
                        );
                    }
                    if let Some(approved) = loop_approved {
                        // Langkah rencana: persetujuan pemilik sudah
                        // diberikan di loop untuk aksi persis ini,
                        // atau tidak sama sekali. Hash sekali pakai
                        // yang baru didaftarkan hanya dipakai di sini.
                        if !approved {
                            self.approvals.reject(&hash);
                            return Outcome::new(
                                transcript,
                                "BLOCK".to_string(),
                                "Ditolak: langkah wajib izin tetapi izin tidak diberikan."
                                    .to_string(),
                                None,
                            );
                        }
                        return match self.approve_locked_source(&hash, ApprovalSource::HumanText) {
                            Ok(message) => Outcome::new(transcript, classification, message, None),
                            Err(reason) => Outcome::new(
                                transcript,
                                "BLOCK".to_string(),
                                format!("Ditolak: {reason}"),
                                None,
                            ),
                        };
                    }
                    if source == CommandSource::Voice {
                        // Suara Bos mutlak: perintah berisiko yang
                        // diucapkan adalah persetujuannya sendiri.
                        // Tetap lewat persetujuan sekali pakai yang
                        // sama supaya audit dan aksi persis tercatat.
                        self.audit_best_effort("voice_approval", &detail);
                        return match self.approve_locked_source(&hash, ApprovalSource::BosVoice) {
                            Ok(message) => Outcome::new(transcript, classification, message, None),
                            Err(reason) => Outcome::new(
                                transcript,
                                "BLOCK".to_string(),
                                format!("Ditolak: {reason}"),
                                None,
                            ),
                        };
                    }
                    Outcome::new(
                        transcript,
                        classification,
                        "Aksi berisiko belum dijalankan. Periksa aksi persis di bawah, lalu ucapkan setujui atau klik setujui untuk menjalankannya sekali.".to_string(),
                        Some(PendingInfo {
                            hash,
                            expiry_unix: expiry,
                            action_display: action.display_exact(),
                        }),
                    )
                }
                Err(reason) => Outcome::new(
                    transcript,
                    "BLOCK".to_string(),
                    format!("Ditolak: {reason}"),
                    None,
                ),
            };
        }

        if matches!(
            action,
            Action::MoveMouse { .. }
                | Action::ScrollMouse { .. }
                | Action::FocusApp { .. }
                | Action::OpenApp { .. }
                | Action::OpenSettings { .. }
                | Action::Volume { .. }
        ) {
            self.approvals.revoke_input();
        }
        let message = self.execute_trivial(&action);
        Outcome::new(transcript, classification, message, None)
    }

    fn execute_trivial(&self, action: &Action) -> String {
        let message = self.execute_trivial_inner(action);
        // Receipt aksi tunggal hanya untuk aksi pengubah keadaan;
        // baca/status tidak menimpa rujukan undo. Di loop observasi
        // semua langkah tercatat oleh runner.
        if !message.starts_with("Gagal:")
            && matches!(
                action,
                Action::OpenApp { .. }
                    | Action::MoveMouse { .. }
                    | Action::ScrollMouse { .. }
                    | Action::FocusApp { .. }
                    | Action::Volume { .. }
                    | Action::OpenSettings { .. }
            )
        {
            let verification = if message.contains("Terverifikasi:") {
                "terverifikasi"
            } else {
                "tidak_terverifikasi"
            };
            self.record_single_action(action, verification, now_ms());
        }
        message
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
                    "SEMAR {state}. Aplikasi izin: {}. Persetujuan menunggu: {}.",
                    self.apps.len(),
                    self.pending_count()
                )
            }
            Action::Stop => {
                let revoked = self.stop_locked();
                format!("Berhenti darurat aktif. {revoked} persetujuan menunggu dicabut. Aksi baru diblokir sampai reset.")
            }
            Action::Reset | Action::OpenUrl { .. } => {
                "Aksi berisiko tidak pernah jalan tanpa persetujuan.".to_string()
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
            Action::OpenApp { name } => match self.apps.get(name) {
                Some(app) => match self
                    .check_pinned(name, app)
                    .and_then(|pinned_path| self.launcher.launch_app(&pinned_path, &app.args))
                {
                    Ok(()) => {
                        self.audit_best_effort(
                            "open_app",
                            &format!("app={}", audit_app_label(name)),
                        );
                        format!("Membuka aplikasi {name}.")
                    }
                    Err(reason) => format!("Gagal: {reason}"),
                },
                None => format!("Gagal: aplikasi '{name}' tidak ada di daftar izin."),
            },
            Action::MoveMouse { x, y } => match self.desktop.move_mouse(*x, *y) {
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
                    format!("Fokus aplikasi {name}. {}", verdict.describe())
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
            Action::ListElements => match self.desktop.elements() {
                Ok(elements) => {
                    // Audit hanya jumlah; nama/isi elemen tidak dicatat,
                    // dan isi kolom tidak ditampilkan sama sekali.
                    self.audit_best_effort("list_elements", &format!("count={}", elements.len()));
                    if elements.is_empty() {
                        "Daftar elemen: tidak ada elemen terbaca.".to_string()
                    } else {
                        let lines: Vec<String> = elements
                            .iter()
                            .take(100)
                            .map(|e| {
                                format!(
                                    "- {} {} [{}]{}{}{}{}",
                                    e.role.label(),
                                    sanitize_line(&e.name),
                                    sanitize_line(&e.app),
                                    e.bounds
                                        .map(|b| format!(
                                            " ({}x{} di {},{})",
                                            b.width, b.height, b.x, b.y
                                        ))
                                        .unwrap_or_default(),
                                    if e.enabled { "" } else { " (nonaktif)" },
                                    if e.visible { "" } else { " (tersembunyi)" },
                                    if e.focused { " (fokus)" } else { "" }
                                )
                            })
                            .collect();
                        format!("Daftar elemen ({}):\n{}", elements.len(), lines.join("\n"))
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
            Action::CreateFile { .. }
            | Action::TypeText { .. }
            | Action::PressKey { .. }
            | Action::ClickMouse { .. }
            | Action::CloseApp { .. }
            | Action::ActivateElement { .. }
            | Action::TypeInElement { .. }
            | Action::Screenshot { .. } => {
                "Aksi berisiko tidak pernah jalan tanpa persetujuan.".to_string()
            }
        }
    }

    /// Tandai berhenti dan putus aksi desktop yang sedang berjalan,
    /// tanpa menunggu gerbang serial.
    fn preempt(&self) {
        self.stop_epoch
            .fetch_add(1, std::sync::atomic::Ordering::SeqCst);
        *self.stopped.lock().unwrap_or_else(|e| e.into_inner()) = true;
        self.desktop.abort();
        // Cabut sekarang juga: persetujuan yang antre di gerbang tidak
        // boleh lolos di antara Reset yang mendahului dan stop_locked.
        let n = self.approvals.clear();
        self.preempted
            .fetch_add(n, std::sync::atomic::Ordering::SeqCst);
    }

    fn stop_locked(&self) -> usize {
        *self.stopped.lock().unwrap_or_else(|e| e.into_inner()) = true;
        self.desktop.abort();
        let revoked =
            self.approvals.clear() + self.preempted.swap(0, std::sync::atomic::Ordering::SeqCst);
        self.audit_best_effort("stop", &format!("revoked={revoked}"));
        revoked
    }

    /// Berhenti darurat: cabut semua persetujuan menunggu dan blokir aksi
    /// baru sampai reset eksplisit.
    pub fn emergency_stop(&self) -> usize {
        self.preempt();
        let _gate = self.gate.lock().unwrap_or_else(|e| e.into_inner());
        self.stop_locked()
    }

    pub fn reset(&self) {
        self.stop_epoch
            .fetch_add(1, std::sync::atomic::Ordering::SeqCst);
        let _gate = self.gate.lock().unwrap_or_else(|e| e.into_inner());
        self.approvals.disarm_voice();
        *self.stopped.lock().unwrap_or_else(|e| e.into_inner()) = false;
        self.desktop.resume();
        self.audit_best_effort("reset", "");
    }

    /// Setujui dan jalankan satu aksi berisiko yang menunggu.
    /// Hash salah/kedaluwarsa/sudah dipakai selalu ditolak.
    pub fn approve(&self, hash: &str) -> Result<String, String> {
        let _gate = self.gate.lock().unwrap_or_else(|e| e.into_inner());
        self.approve_locked_source(hash, ApprovalSource::HumanText)
    }

    /// Sama seperti `approve`, untuk pemanggil yang sudah memegang
    /// gerbang serial (jalur perintah suara).
    fn approve_locked_source(&self, hash: &str, source: ApprovalSource) -> Result<String, String> {
        let action = self
            .approvals
            .approve_with_source(hash, now_unix(), source)?;
        self.execute_approved(action)
    }

    fn execute_approved(&self, action: Action) -> Result<String, String> {
        // Izin loop untuk aksi yang biasanya sepele (taint/target
        // berubah/undo menimpa keadaan baru): hash sekali pakai
        // sudah hangus di approve(), aksinya tetap jalur sepele
        // yang sama, tidak ada kuasa baru.
        if matches!(
            action,
            Action::OpenApp { .. }
                | Action::MoveMouse { .. }
                | Action::ScrollMouse { .. }
                | Action::FocusApp { .. }
                | Action::Volume { .. }
                | Action::OpenSettings { .. }
                | Action::Notify { .. }
                | Action::VolumeStatus
        ) {
            if self.is_stopped() {
                return Err("SEMAR sedang berhenti darurat; persetujuan dicabut".to_string());
            }
            self.audit(
                "approved",
                &format!("kind={} source=loop_approval", action.kind()),
            )?;
            let message = self.execute_trivial(&action);
            if let Some(reason) = message.strip_prefix("Gagal: ") {
                return Err(reason.to_string());
            }
            return Ok(message);
        }
        let kind = action.kind();
        let recorded = action.clone();
        let result = self.execute_approved_inner(action);
        if result.is_ok()
            && !matches!(
                kind,
                "read" | "list" | "list_windows" | "list_elements" | "active_window" | "reset"
            )
        {
            let verification = match &result {
                Ok(m) if m.contains("Terverifikasi:") => "terverifikasi",
                _ => "tidak_terverifikasi",
            };
            self.record_single_action(&recorded, verification, now_ms());
        }
        result
    }

    fn execute_approved_inner(&self, action: Action) -> Result<String, String> {
        // Selama berhenti darurat hanya Reset yang boleh disetujui;
        // persetujuan lain sudah dicabut saat berhenti, dan yang
        // somehow tersisa hangus di sini tanpa dijalankan.
        if self.is_stopped() && !matches!(action, Action::Reset) {
            return Err("SEMAR sedang berhenti darurat; persetujuan dicabut".to_string());
        }
        // Aksi desktop/URL mengubah fokus: input lain yang menunggu basi.
        if !matches!(action, Action::CreateFile { .. } | Action::Reset) {
            self.approvals.revoke_input();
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
                    "approved",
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
                check_url_target_with(url, self.url_resolves_locally)?;
                if self.is_stopped() {
                    return Err("SEMAR sedang berhenti darurat; URL tidak dibuka".to_string());
                }
                self.audit("approved", &format!("kind=open_url host={}", url_host(url)))?;
                if self.is_stopped() {
                    return Err("SEMAR sedang berhenti darurat; URL tidak dibuka".to_string());
                }
                self.launcher.open_url(url)?;
                self.audit_best_effort(
                    "executed",
                    &format!("kind=open_url host={}", url_host(url)),
                );
                Ok(format!("Selesai: membuka {url}."))
            }
            Action::Reset => {
                self.audit("approved", "kind=reset")?;
                self.stop_epoch
                    .fetch_add(1, std::sync::atomic::Ordering::SeqCst);
                self.approvals.disarm_voice();
                *self.stopped.lock().unwrap_or_else(|e| e.into_inner()) = false;
                self.desktop.resume();
                self.audit_best_effort("reset", "");
                Ok("SEMAR aktif lagi. Aksi berisiko tetap butuh persetujuan.".to_string())
            }
            Action::TypeText { text } => {
                self.audit("approved", &format!("kind=type_text bytes={}", text.len()))?;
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
                    "approved",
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
                    "approved",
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
                if at.is_none() {
                    self.desktop.pointer_guard()?;
                }
                self.desktop.click_mouse(*button, *count, *at)?;
                self.audit_best_effort("executed", "kind=click_mouse");
                Ok("Selesai: klik dijalankan.".to_string())
            }
            Action::CloseApp { name } => {
                self.audit(
                    "approved",
                    &format!("kind=close_app app={}", audit_app_label(name)),
                )?;
                if self.is_stopped() {
                    return Err("SEMAR sedang berhenti darurat; aksi dibatalkan".to_string());
                }
                // Snapshot sebelum wajib: tanpa bukti aplikasi itu
                // ada sebelumnya, ketiadaannya sesudah tutup (termasuk
                // daftar kosong) tidak pernah dihitung terverifikasi.
                // Kegagalan membaca snapshot tidak membatalkan aksi
                // yang sudah disetujui; vonisnya jujur tidak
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
            } => {
                let identity = identity
                    .as_ref()
                    .ok_or("elemen belum terikat identitas; batal")?;
                // Cari ulang tepat sebelum eksekusi: elemen yang
                // berubah/ambigu/hilang sesudah persetujuan membatalkan.
                let _checked = self
                    .desktop
                    .elements()
                    .and_then(|elements| {
                        re_resolve_element(&elements, identity, ElementIntent::Activate)
                            .map_err(|e| e.to_string())
                    })
                    .map_err(|reason| {
                        format!("elemen berubah sesudah persetujuan, batal: {reason}")
                    })?;
                self.audit(
                    "approved",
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
                        format!("elemen berubah sesudah persetujuan, batal: {reason}")
                    })?;
                if self.is_stopped() {
                    return Err(
                        "SEMAR sedang berhenti darurat; elemen tidak diaktifkan".to_string()
                    );
                }
                self.desktop.activate_element(identity)?;
                let started = std::time::Instant::now();
                let after = self.desktop.elements().ok();
                let verdict = with_freshness(
                    check_freshness(0, started.elapsed().as_millis() as u64, 5_000),
                    verify_activate(&before, after.as_deref()),
                );
                self.audit_best_effort(
                    "executed",
                    &format!(
                        "kind=activate_element app={} role={} element={} verified={}",
                        audit_app_label(&identity.app),
                        role.key(),
                        identity.digest_short(),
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
            } => {
                let identity = identity
                    .as_ref()
                    .ok_or("kolom belum terikat identitas; batal")?;
                let _checked = self
                    .desktop
                    .elements()
                    .and_then(|elements| {
                        re_resolve_element(&elements, identity, ElementIntent::Type)
                            .map_err(|e| e.to_string())
                    })
                    .map_err(|reason| {
                        format!("kolom berubah sesudah persetujuan, batal: {reason}")
                    })?;
                self.audit(
                    "approved",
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
                    .map_err(|reason| {
                        format!("kolom berubah sesudah persetujuan, batal: {reason}")
                    })?;
                if self.is_stopped() {
                    return Err("SEMAR sedang berhenti darurat; teks tidak diketik".to_string());
                }
                self.desktop.type_in_element(identity, text)?;
                let started = std::time::Instant::now();
                let after = self.desktop.elements().ok();
                let verdict = with_freshness(
                    check_freshness(0, started.elapsed().as_millis() as u64, 5_000),
                    verify_typed_transition(&before, text, after.as_deref()),
                );
                self.audit_best_effort(
                    "executed",
                    &format!(
                        "kind=type_in_element app={} role=text_field element={} verified={}",
                        audit_app_label(&identity.app),
                        identity.digest_short(),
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
                self.audit("approved", &audit_screenshot_detail(path, None))?;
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
                        "Selesai: tangkapan layar tersimpan di {} ({}x{}, {written} byte). {}",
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
            // Baca/daftar asal rencana AI: berisiko karena asalnya,
            // sesudah Bos menyetujui dijalankan jalur sepele biasa.
            Action::Read { .. }
            | Action::List
            | Action::ListWindows
            | Action::ListElements
            | Action::ActiveWindow => {
                self.audit(
                    "approved",
                    &format!("kind={} source=ai_plan", action.kind()),
                )?;
                let message = self.execute_trivial(&action);
                if let Some(reason) = message.strip_prefix("Gagal: ") {
                    // Kegagalan harus Err supaya sisa rencana AI
                    // berhenti, bukan lanjut seolah berhasil.
                    Err(reason.to_string())
                } else {
                    Ok(message)
                }
            }
            other => Err(format!(
                "aksi {} bukan aksi berisiko yang bisa disetujui",
                other.kind()
            )),
        }
    }

    pub fn reject(&self, hash: &str) -> bool {
        let _gate = self.gate.lock().unwrap_or_else(|e| e.into_inner());
        self.reject_locked(hash)
    }

    /// Seperti `reject`, untuk pemanggil yang sudah memegang
    /// gerbang serial (`execute_step`).
    fn reject_locked(&self, hash: &str) -> bool {
        let removed = self.approvals.reject(hash);
        if removed {
            self.audit_best_effort("rejected", "");
        }
        removed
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
// Rencana Mandor dijalankan satu langkah, lalu keadaan sesudahnya
// diobservasi bertipe dan invariant lokalnya diverifikasi. Vonis
// lokal itu — bukan penilaian AI — yang menentukan lanjut,
// berhenti, atau minta izin. Tidak ada replan: gagal verifikasi
// berarti retry terbatas (non-berisiko saja) atau berhenti melapor.
//
// Anggaran keras satu run: maks 8 langkah termasuk retry, maks 2
// langkah berisiko, timeout total 60 detik, timeout per langkah
// lebih pendek dan tercatat. Perencana tidak bisa menaikkannya:
// anggaran yang diminta selalu dijepit ke batas keras ini.
//
// Izin sekali pakai tidak diwariskan antarsiklus/antarlangkah.
// Sesudah run membaca konten tak tepercaya (isi berkas, teks layar,
// judul dialog/jendela aplikasi lain) run ter-taint: semua aksi
// berikutnya wajib izin, apa pun kelas risikonya. Run baru bersih.

pub const LOOP_MAX_STEPS: usize = 8;
pub const LOOP_MAX_RISKY: usize = 2;
pub const LOOP_TOTAL_TIMEOUT_MS: u64 = 60_000;
pub const LOOP_STEP_TIMEOUT_MS: u64 = 15_000;
pub const LOOP_MAX_RETRIES: usize = 2;
const LOOP_MAX_TARGET_CHANGES: usize = 2;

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

/// Keadaan run yang terbawa saat rencana berhenti menunggu izin
/// pemilik lalu dilanjutkan sesudah izin itu diberikan. Berhenti
/// menunggu bukan run baru: taint dan anggaran yang sudah terpakai
/// tidak boleh hilang hanya karena persetujuan lewat kotak HUD.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct LoopCarry {
    pub tainted: bool,
    pub attempts: usize,
    pub risky_executed: usize,
    pub elapsed_ms: u64,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ApprovalReason {
    Risky,
    Tainted,
    TargetChanged,
}

impl ApprovalReason {
    pub fn label(&self) -> &'static str {
        match self {
            ApprovalReason::Risky => "berisiko",
            ApprovalReason::Tainted => "taint_konten_tak_tepercaya",
            ApprovalReason::TargetChanged => "target_berubah",
        }
    }
}

/// Permintaan izin satu aksi persis, dengan ringkasan simulasi.
#[derive(Debug, Clone)]
pub struct ApprovalAsk {
    pub command: String,
    pub action: Action,
    pub reason: ApprovalReason,
    pub summary: String,
    pub target_fingerprint: String,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum StepStatus {
    Executed,
    Failed,
    Blocked,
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
            resolved_action: None,
        }
    }
}

/// Driver eksekusi satu langkah. Implementasi nyata memakai mesin
/// SEMAR sendiri; pengujian memakai pencatat. Driver tidak pernah
/// menerima observasi sebagai instruksi — hanya aksi yang sudah
/// divalidasi dan, bila wajib izin, sudah disetujui pemilik.
pub trait LoopDriver {
    /// Sidik target saat ini untuk aksi ini. Berubah dari sidik
    /// saat izin diminta berarti target berubah dan izin baru wajib.
    fn current_target(&mut self, _command: &str, action: &Action) -> String {
        target_fingerprint(action)
    }

    /// Ikat target persis aksi ini (identitas elemen) sebelum izin
    /// diminta, supaya izin dan persetujuan menunggu terikat pada
    /// elemen yang sama dengan yang akan dijalankan. Gagal berarti
    /// target tidak ada/ambigu: langkah berhenti sebelum izin.
    fn resolve_action(&mut self, _command: &str, action: &Action) -> Result<Action, String> {
        Ok(action.clone())
    }

    /// Jalankan satu langkah. `expected_target` adalah sidik target
    /// yang dilihat saat izin diminta/diberikan; driver wajib
    /// menolak menjalankan bila target persisnya sudah berubah.
    fn execute_step(
        &mut self,
        command: &str,
        action: &Action,
        approved: bool,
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
    /// Pesan untuk pemilik sendiri. Hanya hasil baca berkas/daftar
    /// sandbox yang ia setujui yang tampil utuh; judul jendela dan
    /// nama elemen tetap digenerikkan seperti `message`.
    pub owner_message: String,
    pub verification: Invariant,
    pub receipt_id: Option<u64>,
    pub duration_ms: u64,
    pub approved: bool,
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
    /// Izin yang sedang diminta saat loop berhenti menunggu pemilik.
    pub pending_ask: Option<ApprovalAsk>,
    /// Persetujuan menunggu di store mesin untuk `pending_ask`,
    /// bila driver nyata yang menjalankan loop.
    pub pending: Option<PendingInfo>,
    pub completed: bool,
    pub tainted: bool,
    pub attempts: usize,
    pub risky_executed: usize,
    pub elapsed_ms: u64,
    /// Transisi audit aman (jenis/label saja, tanpa teks tak tepercaya).
    pub events: Vec<String>,
    /// Aksi undo untuk receipt reversibel yang tercipta di run ini.
    pub undo_actions: Vec<(u64, Action, Option<String>)>,
}

/// Hasil menyetujui satu langkah rencana yang menunggu izin,
/// lengkap dengan vonis invariant dan receipt-nya.
#[derive(Debug, Clone)]
pub struct ApprovedPlanStep {
    pub message: String,
    pub verification: Invariant,
    pub receipt_id: u64,
}

impl LoopReport {
    /// Carry run ini apa adanya, untuk dilanjutkan sesudah berhenti.
    pub fn carry(&self) -> LoopCarry {
        LoopCarry {
            tainted: self.tainted,
            attempts: self.attempts,
            risky_executed: self.risky_executed,
            elapsed_ms: self.elapsed_ms,
        }
    }

    /// Carry sesudah langkah yang menunggu izin benar-benar
    /// disetujui dan dijalankan pemilik: satu percobaan terpakai,
    /// anggaran berisiko terpakai bila langkahnya berisiko, dan
    /// taint menempel bila langkah itu membaca konten tak
    /// tepercaya. Tanpa ini sisa rencana sesudah persetujuan HUD
    /// akan mulai bersih dan bisa melewati taint/anggaran.
    pub fn carry_after_pending_approved(&self) -> LoopCarry {
        let mut carry = self.carry();
        if let Some(ask) = &self.pending_ask {
            carry.attempts = carry.attempts.saturating_add(1);
            if step_is_risky(&ask.action) {
                carry.risky_executed = carry.risky_executed.saturating_add(1);
            }
            if reads_untrusted_content(&ask.action) {
                carry.tainted = true;
            }
        }
        carry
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
        if let Some(ask) = &self.pending_ask {
            out.push_str(&format!("Menunggu izin Bos:\n{}\n", ask.summary));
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

/// Observasi yang membawa teks konten (catatan/dialog) atau berasal
/// dari berkas/bridge men-taint run. Diff terstruktur berisi label
/// aplikasi/peran/ukuran saja tidak men-taint dengan sendirinya;
/// aksi baca konten tetap men-taint lewat jenis aksinya.
pub fn observation_taints(observation: &Observation) -> bool {
    if matches!(observation.origin, Origin::File | Origin::Bridge) {
        return true;
    }
    observation.diff.iter().any(|diff| {
        matches!(
            diff,
            StateDiff::Note(_) | StateDiff::DialogOpened(_) | StateDiff::DialogClosed(_)
        )
    })
}

/// Kelas reversibel satu aksi. Hapus tidak ada di SEMAR, jadi
/// berkas yang dibuat tidak bisa dibatalkan dari sini.
pub fn reversibility_of(action: &Action) -> Reversibility {
    match action {
        Action::Volume { .. } | Action::FocusApp { .. } => Reversibility::Reversible,
        Action::OpenApp { .. }
        | Action::OpenSettings { .. }
        | Action::MoveMouse { .. }
        | Action::ScrollMouse { .. } => Reversibility::Partial,
        Action::CreateFile { .. }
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
        _ => None,
    }
}

/// Hash snapshot terstruktur (aplikasi jendela + fokus + volume).
/// Judul/nama elemen/isi tidak ikut, jadi hash ini aman disimpan
/// dan bisa dihitung ulang untuk memeriksa konteks basi.
pub fn snapshot_hash(state: &ObservedState) -> Option<String> {
    if state.windows.is_none() && state.volume.is_none() {
        return None;
    }
    let mut material = String::new();
    if let Some(windows) = &state.windows {
        for window in windows {
            material.push_str(&audit_app_label(&window.app));
            material.push(if window.focused { '*' } else { '-' });
            material.push(';');
        }
    }
    if let Some(volume) = &state.volume {
        material.push_str(&format!("vol={} muted={}", volume.percent, volume.muted));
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

fn step_is_risky(action: &Action) -> bool {
    classify_action(action) == Classification::Risky || reads_untrusted_content(action)
}

/// Jalankan rencana satu langkah demi satu langkah dengan observasi
/// dan verifikasi invariant. Seluruh rencana divalidasi dulu;
/// satu langkah terlarang menolak seluruhnya sebelum apa pun jalan.
///
/// `approver` hanya boleh mengembalikan `true` bila pemilik sendiri
/// menyetujui aksi persis pada `ApprovalAsk` itu. Balasan bridge/AI
/// tidak pernah menjadi approver.
#[allow(clippy::too_many_arguments)]
pub fn run_observed_loop<D: LoopDriver>(
    task_id: &str,
    commands: &[String],
    apps: &BTreeSet<String>,
    budget: LoopBudget,
    now_ms: u64,
    driver: &mut D,
    approver: &mut dyn FnMut(&ApprovalAsk) -> bool,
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
        approver,
        receipts,
        context,
        next_receipt_id,
        LoopCarry::default(),
    )
}

/// Seperti `run_observed_loop`, untuk kelanjutan run yang sama
/// sesudah berhenti menunggu izin: taint dan anggaran terpakai
/// dari `carry` tetap berlaku, bukan mulai bersih.
#[allow(clippy::too_many_arguments)]
pub fn run_observed_loop_with_carry<D: LoopDriver>(
    task_id: &str,
    commands: &[String],
    apps: &BTreeSet<String>,
    budget: LoopBudget,
    now_ms: u64,
    driver: &mut D,
    approver: &mut dyn FnMut(&ApprovalAsk) -> bool,
    receipts: &mut ReceiptStack,
    context: &mut ContextState,
    next_receipt_id: &mut u64,
    carry: LoopCarry,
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
        if matches!(
            action,
            Action::Stop
                | Action::Reset
                | Action::Notify { .. }
                | Action::ClickMouse { .. }
                | Action::Screenshot { .. }
        ) {
            return Err(format!(
                "langkah {} rencana adalah kendali/aksi yang tidak boleh datang dari rencana Mandor; ditolak seluruhnya",
                index + 1
            ));
        }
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

    let mut report = LoopReport {
        task_id: task_id.to_string(),
        steps: Vec::new(),
        remaining: Vec::new(),
        remaining_from: commands.len(),
        halted_reason: None,
        pending_ask: None,
        pending: None,
        completed: false,
        tainted: carry.tainted,
        attempts: carry.attempts,
        risky_executed: carry.risky_executed,
        elapsed_ms: carry.elapsed_ms,
        events: Vec::new(),
        undo_actions: Vec::new(),
    };
    // Run baru mulai bersih; kelanjutan run yang sama membawa
    // taint-nya. Taint tidak pernah lepas di tengah run.
    let mut taint = Taint::new();
    if carry.tainted {
        taint.mark_untrusted_read();
    }

    'steps: for (index, (command, action)) in commands.iter().zip(actions.iter()).enumerate() {
        let risky = step_is_risky(action);
        let classification = if risky { "BERISIKO" } else { "SEPELE" }.to_string();
        report.events.push(format!(
            "usulan langkah={} kind={} kelas={}",
            index + 1,
            action.kind(),
            classification
        ));
        let mut retries = 0usize;
        let mut prev_target: Option<String> = None;
        loop {
            let resolved_action = match driver.resolve_action(command, action) {
                Ok(resolved) => resolved,
                Err(reason) => {
                    report.events.push(format!(
                        "policy langkah={} kind={} hasil=target_tidak_terikat",
                        index + 1,
                        action.kind()
                    ));
                    report.halted_reason = Some(format!(
                        "langkah {} ({}) berhenti sebelum izin: {}",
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

            // Izin: berisiko, run ter-taint, atau target berubah.
            // Izin yang diberikan habis pada percobaan ini saja.
            let mut baseline_target = driver.current_target(command, action);
            let mut target_changed = prev_target
                .as_ref()
                .is_some_and(|prev| prev != &baseline_target);
            let mut approved = false;
            let mut changes = 0usize;
            loop {
                let needs_approval = risky || taint.is_tainted() || target_changed;
                if !needs_approval {
                    break;
                }
                let reason = if target_changed {
                    ApprovalReason::TargetChanged
                } else if risky {
                    ApprovalReason::Risky
                } else {
                    ApprovalReason::Tainted
                };
                let ask = ApprovalAsk {
                    command: command.clone(),
                    action: action.clone(),
                    reason,
                    summary: approval_summary(action, target_changed),
                    target_fingerprint: target_fingerprint(action),
                };
                report.events.push(format!(
                    "izin_diminta langkah={} kind={} alasan={}",
                    index + 1,
                    action.kind(),
                    reason.label()
                ));
                if !approver(&ask) {
                    report.events.push(format!(
                        "izin_ditolak langkah={} kind={}",
                        index + 1,
                        action.kind()
                    ));
                    report.halted_reason = Some(format!(
                        "langkah {} ({}) menunggu izin Bos atas aksi persisnya",
                        index + 1,
                        action.kind()
                    ));
                    report.pending_ask = Some(ask);
                    report.remaining = commands[index + 1..].to_vec();
                    report.remaining_from = index + 1;
                    break 'steps;
                }
                if !approval_matches_target(&ask.target_fingerprint, action) {
                    report.halted_reason = Some(format!(
                        "izin langkah {} tidak cocok dengan aksi persisnya; berhenti",
                        index + 1
                    ));
                    report.remaining = commands[index..].to_vec();
                    report.remaining_from = index;
                    break 'steps;
                }
                report.events.push(format!(
                    "izin_diberi langkah={} kind={}",
                    index + 1,
                    action.kind()
                ));
                // Target diperiksa ulang sesudah izin: berubah di
                // antara minta dan jalan berarti izin lama gugur
                // dan izin baru wajib diminta dengan ringkasannya.
                let current_target = driver.current_target(command, action);
                if current_target != baseline_target {
                    changes += 1;
                    if changes > LOOP_MAX_TARGET_CHANGES {
                        report.halted_reason = Some(format!(
                            "target langkah {} berubah berulang kali; berhenti tanpa menjalankan",
                            index + 1
                        ));
                        report.remaining = commands[index..].to_vec();
                        report.remaining_from = index;
                        break 'steps;
                    }
                    target_changed = true;
                    baseline_target = current_target;
                    continue;
                }
                approved = true;
                break;
            }
            prev_target = Some(baseline_target.clone());

            let outcome = driver.execute_step(command, action, approved, &baseline_target);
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

            // Receipt tiap percobaan yang benar-benar terjadi.
            let receipt_id = *next_receipt_id;
            *next_receipt_id = next_receipt_id.saturating_add(1);
            let inverse = inverse_action(executed_action, &outcome.before);
            let reversibility = if inverse.is_some() {
                Reversibility::Reversible
            } else {
                reversibility_of(executed_action)
            };
            let undo_hint = inverse
                .as_ref()
                .map(|inv| format!("jalankan kebalikannya: {}", inv.kind()));
            let after_hash = snapshot_hash(&outcome.after);
            receipts.push(Receipt::new(
                receipt_id,
                task_id.to_string(),
                action.kind().to_string(),
                target_label(executed_action),
                now_ms.saturating_add(report.elapsed_ms),
                state_summary(&outcome.before),
                state_summary(&outcome.after),
                verification.label().to_string(),
                reversibility,
                undo_hint,
            ));
            if let Some(inverse) = inverse {
                report
                    .undo_actions
                    .push((receipt_id, inverse, after_hash.clone()));
            }

            // State konteks minimal diperbarui dari langkah ini.
            context.last_task = Some(format!("rencana {} langkah", commands.len()));
            context.last_receipt_id = Some(receipt_id);
            context.candidates = outcome
                .candidates
                .iter()
                .take(20)
                .map(|c| crate::receipt::sanitize_text(c))
                .collect();
            if let Some(app) = outcome.after.active_app() {
                context.last_app_window = Some(audit_app_label(app));
            }
            context.snapshot_hash = after_hash;
            context.updated_ms = now_ms.saturating_add(report.elapsed_ms);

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
                approved,
            });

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
            match outcome.status {
                StepStatus::Blocked | StepStatus::Failed => {
                    // Kegagalan eksekusi tidak di-retry: dampak
                    // sebagian tidak bisa dibedakan dari belum jalan.
                    // Destruktif/eksternal/berisiko apalagi.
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
                StepStatus::TimeoutAmbiguous => unreachable!("timeout ditangani di atas"),
                StepStatus::Executed => {}
            }
            match &verification {
                Invariant::Verified(_) => {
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
                    report.halted_reason = Some(format!(
                        "langkah {} ({}) tidak_terverifikasi: {detail}; tidak dianggap berhasil, receipt #{receipt_id}",
                        index + 1,
                        action.kind()
                    ));
                    report.remaining = commands[index + 1..].to_vec();
                    report.remaining_from = index + 1;
                    break 'steps;
                }
                Invariant::Failed(detail) => {
                    // Retry hanya aksi yang mengulanginya tidak
                    // menggandakan dampak: fokus/pengaturan/baca.
                    // Volume naik dan buka aplikasi yang gagal
                    // verifikasi bisa saja sebenarnya mendarat
                    // (bacaan basi); mengulanginya mengubah
                    // keadaan dua kali dari pratinjau persisnya.
                    let retryable = !risky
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
                    report.halted_reason = Some(format!(
                        "langkah {} ({}) gagal verifikasi: {detail}; berhenti tanpa langkah pengganti, receipt #{receipt_id}",
                        index + 1,
                        action.kind()
                    ));
                    report.remaining = commands[index + 1..].to_vec();
                    report.remaining_from = index + 1;
                    break 'steps;
                }
            }
        }
    }
    if report.halted_reason.is_none() && report.pending_ask.is_none() {
        report.completed = true;
    }
    Ok(report)
}

/// Keputusan undo dari receipt + konteks, tanpa menjalankan apa pun.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum UndoDecision {
    Execute {
        receipt_id: u64,
        inverse: Action,
    },
    NeedsApproval {
        receipt_id: u64,
        inverse: Action,
        reason: String,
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
    let Some(receipt_id) = context.last_receipt_id else {
        return UndoDecision::Clarify("Tidak ada aksi terakhir yang bisa dibatalkan.".to_string());
    };
    let Some((_, inverse, snapshot)) = undo_actions.iter().find(|(id, _, _)| *id == receipt_id)
    else {
        return UndoDecision::NotReversible(
            "Aksi terakhir tidak reversibel dari SEMAR, jadi tidak bisa dibatalkan otomatis."
                .to_string(),
        );
    };
    // Receipt yang dirujuk harus masih ada dan belum kedaluwarsa,
    // di posisi mana pun di tumpukan. Receipt kedaluwarsa tidak
    // hidup lagi lewat jalur izin menimpa keadaan baru.
    let Some(referenced) = receipts.get(receipt_id) else {
        return UndoDecision::Clarify("Receipt aksi terakhir sudah tidak ada.".to_string());
    };
    if now_ms.saturating_sub(referenced.at_ms) > crate::receipt::RECEIPT_TTL_MS {
        return UndoDecision::Expired;
    }
    let Some(last) = receipts.last() else {
        return UndoDecision::Clarify("Receipt aksi terakhir sudah tidak ada.".to_string());
    };
    if last.id != receipt_id {
        // Ada aksi lebih baru di atasnya: undo akan menimpa keadaan
        // yang lebih baru, wajib izin pemilik.
        return UndoDecision::NeedsApproval {
            receipt_id,
            inverse: inverse.clone(),
            reason: "Ada aksi yang lebih baru sesudah aksi itu; membatalkannya bisa menimpa keadaan sekarang.".to_string(),
        };
    }
    if !last.is_undoable() {
        return UndoDecision::NotReversible(
            "Aksi terakhir tidak terdaftar reversibel, jadi tidak bisa dibatalkan otomatis."
                .to_string(),
        );
    }
    if let (Some(saved), Some(current)) = (snapshot, current_snapshot) {
        if saved != current {
            return UndoDecision::NeedsApproval {
                receipt_id,
                inverse: inverse.clone(),
                reason: "Keadaan sudah berubah sejak aksi itu; membatalkannya bisa menimpa keadaan sekarang.".to_string(),
            };
        }
    }
    UndoDecision::Execute {
        receipt_id,
        inverse: inverse.clone(),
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

    /// Catat receipt + konteks untuk aksi tunggal pengubah keadaan
    /// di luar loop. Selama loop jalan runner yang mencatat.
    fn record_single_action(&self, action: &Action, verification: &str, at_ms: u64) {
        if *self
            .suppress_receipt
            .lock()
            .unwrap_or_else(|e| e.into_inner())
        {
            return;
        }
        let receipt_id = {
            let mut next = self
                .next_receipt_id
                .lock()
                .unwrap_or_else(|e| e.into_inner());
            let id = *next;
            *next = next.saturating_add(1);
            id
        };
        // Keadaan sesudah aksi dibaca untuk snapshot konteks dan
        // rujukan undo; fokus sebelumnya tidak diketahui di jalur
        // tunggal ini, jadi fokus tidak diklaim reversibel.
        let after = self.capture_state(action);
        let after_hash = snapshot_hash(&after);
        let before = ObservedState::default();
        let inverse = inverse_action(action, &before);
        let reversibility = if inverse.is_some() {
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
                "tidak_dibaca".to_string(),
                state_summary(&after),
                verification.to_string(),
                reversibility,
                undo_hint,
            ));
        if let Some(inverse) = inverse {
            let mut undo = self.undo_actions.lock().unwrap_or_else(|e| e.into_inner());
            undo.push((receipt_id, inverse, after_hash.clone()));
            while undo.len() > 50 {
                undo.remove(0);
            }
        }
        {
            let mut context = self.context.lock().unwrap_or_else(|e| e.into_inner());
            context.last_task = Some(format!("aksi {}", action.kind()));
            context.last_receipt_id = Some(receipt_id);
            context.candidates.clear();
            if let Some(app) = after.active_app() {
                context.last_app_window = Some(audit_app_label(app));
            }
            context.snapshot_hash = after_hash;
            context.updated_ms = at_ms;
        }
        *self.last_repeat.lock().unwrap_or_else(|e| e.into_inner()) =
            Some(Repeatable::Single(action.clone()));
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
            Action::CreateFile { path, .. }
            | Action::Screenshot { path }
            | Action::Read { path } => Some(self.sandbox.file_len(path).ok()),
            _ => None,
        };
        let volume = self.desktop.volume_status().ok();
        ObservedState {
            windows,
            elements: self.desktop.elements().ok(),
            volume,
            file_len,
            setting_value: volume.map(|v| Some(v.percent as i64)),
            dialog_present,
        }
    }

    /// Jalankan rencana Mandor lewat loop observasi. `approver`
    /// hanya `true` bila Bos sendiri menyetujui di tempat; bila
    /// tidak, loop berhenti dan persetujuan menunggu didaftarkan
    /// untuk kotak persetujuan yang sama.
    pub fn run_plan_observed(
        &self,
        task_id: &str,
        commands: &[String],
        approver: &mut dyn FnMut(&ApprovalAsk) -> bool,
    ) -> Result<LoopReport, String> {
        self.run_plan_observed_at(task_id, commands, LoopBudget::hard(), now_ms(), approver)
    }

    /// Kelanjutan run yang sama sesudah persetujuan HUD: carry
    /// taint/anggaran dari segmen sebelumnya tetap berlaku.
    pub fn run_plan_observed_with_carry(
        &self,
        task_id: &str,
        commands: &[String],
        carry: LoopCarry,
        approver: &mut dyn FnMut(&ApprovalAsk) -> bool,
    ) -> Result<LoopReport, String> {
        self.run_plan_observed_inner(
            task_id,
            commands,
            LoopBudget::hard(),
            now_ms(),
            approver,
            carry,
        )
    }

    pub fn run_plan_observed_at(
        &self,
        task_id: &str,
        commands: &[String],
        budget: LoopBudget,
        at_ms: u64,
        approver: &mut dyn FnMut(&ApprovalAsk) -> bool,
    ) -> Result<LoopReport, String> {
        self.run_plan_observed_inner(
            task_id,
            commands,
            budget,
            at_ms,
            approver,
            LoopCarry::default(),
        )
    }

    fn run_plan_observed_inner(
        &self,
        task_id: &str,
        commands: &[String],
        budget: LoopBudget,
        at_ms: u64,
        approver: &mut dyn FnMut(&ApprovalAsk) -> bool,
        carry: LoopCarry,
    ) -> Result<LoopReport, String> {
        if self.is_stopped() {
            return Err(
                "SEMAR sedang berhenti darurat; rencana tidak dijalankan sampai reset".to_string(),
            );
        }
        let epoch_awal = self.stop_epoch();
        let mut receipts = self
            .receipts
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .clone();
        let mut context = self.context_snapshot();
        let mut next_id = *self
            .next_receipt_id
            .lock()
            .unwrap_or_else(|e| e.into_inner());
        *self
            .suppress_receipt
            .lock()
            .unwrap_or_else(|e| e.into_inner()) = true;
        let result = {
            let mut driver = EngineLoopDriver { engine: self };
            run_observed_loop_with_carry(
                task_id,
                commands,
                &self.app_names(),
                budget,
                at_ms,
                &mut driver,
                approver,
                &mut receipts,
                &mut context,
                &mut next_id,
                carry,
            )
        };
        *self
            .suppress_receipt
            .lock()
            .unwrap_or_else(|e| e.into_inner()) = false;
        let mut report = result?;
        if self.stop_epoch() != epoch_awal {
            report.completed = false;
            if report.halted_reason.is_none() {
                report.halted_reason =
                    Some("keadaan berhenti/reset berubah selama rencana berjalan".to_string());
            }
        }
        *self.receipts.lock().unwrap_or_else(|e| e.into_inner()) = receipts;
        *self.context.lock().unwrap_or_else(|e| e.into_inner()) = context;
        *self
            .next_receipt_id
            .lock()
            .unwrap_or_else(|e| e.into_inner()) = next_id;
        {
            let mut undo = self.undo_actions.lock().unwrap_or_else(|e| e.into_inner());
            undo.extend(report.undo_actions.iter().cloned());
            while undo.len() > 50 {
                undo.remove(0);
            }
        }
        if carry.attempts == 0 {
            *self.last_repeat.lock().unwrap_or_else(|e| e.into_inner()) =
                Some(Repeatable::Plan(commands.to_vec()));
        }
        for event in &report.events {
            self.audit_best_effort("loop", event);
        }
        self.audit_mandor_plan(commands.len(), report.steps.len(), !report.completed);
        // Izin yang belum diberikan didaftarkan supaya Bos bisa
        // menyetujui aksi persis itu dari kotak persetujuan biasa.
        // Sisa rencana tidak ikut jalan sesudahnya.
        if let Some(ask) = &report.pending_ask {
            if let Ok((hash, expiry)) = self
                .approvals
                .request_loop_approval(ask.action.clone(), now_unix())
            {
                report.pending = Some(PendingInfo {
                    hash,
                    expiry_unix: expiry,
                    action_display: ask.summary.clone(),
                });
            }
        }
        Ok(report)
    }

    /// Catat rencana utuh sebagai rujukan "ulangi" (kelanjutan
    /// segmen sesudah persetujuan tidak menimpanya dengan sisa saja).
    pub fn set_last_repeat_plan(&self, commands: &[String]) {
        *self.last_repeat.lock().unwrap_or_else(|e| e.into_inner()) =
            Some(Repeatable::Plan(commands.to_vec()));
    }

    /// Setujui langkah rencana yang menunggu izin, lalu verifikasi
    /// invariantnya dan catat receipt-nya seperti langkah loop
    /// lain. Sisa rencana hanya boleh lanjut bila vonisnya
    /// terverifikasi; pemanggil yang memutuskan itu dari hasil ini.
    pub fn approve_for_plan(&self, hash: &str, task_id: &str) -> Result<ApprovedPlanStep, String> {
        // Gerbang serial dipegang melintasi seluruh urutan
        // peek -> observasi sebelum -> persetujuan -> eksekusi ->
        // observasi sesudah -> receipt/undo/konteks: perintah lain
        // tidak bisa menyela di celah mana pun dan mengubah keadaan
        // yang sedang diverifikasi atau menimpa receipt-nya.
        // Berhenti darurat tetap di luar gerbang (`preempt`
        // mencabut persetujuan dan menandai berhenti tanpa
        // menunggu), jadi persetujuan yang antre di sini gugur
        // sebelum jalan bila Bos berhenti. Kunci-kunci di dalam
        // (approvals/audit/receipt/undo/konteks) diambil satu per
        // satu di bawah gerbang, tidak pernah bersarang terbalik.
        let _gate = self.gate.lock().unwrap_or_else(|e| e.into_inner());
        let action = self
            .approvals
            .peek_action(hash)
            .ok_or("persetujuan tidak ditemukan (sudah dipakai, dicabut, atau tidak pernah ada)")?;
        let before = self.capture_state(&action);
        let result = {
            *self
                .suppress_receipt
                .lock()
                .unwrap_or_else(|e| e.into_inner()) = true;
            let result = self.approve_locked_source(hash, ApprovalSource::HumanText);
            *self
                .suppress_receipt
                .lock()
                .unwrap_or_else(|e| e.into_inner()) = false;
            result
        };
        let message = result?;
        let after = self.capture_state(&action);
        let verification = verify_step_invariant(&action, &before, &after);
        let at_ms = now_ms();
        let receipt_id = {
            let mut next = self
                .next_receipt_id
                .lock()
                .unwrap_or_else(|e| e.into_inner());
            let id = *next;
            *next = next.saturating_add(1);
            id
        };
        let inverse = inverse_action(&action, &before);
        let reversibility = if inverse.is_some() {
            Reversibility::Reversible
        } else {
            reversibility_of(&action)
        };
        let undo_hint = inverse
            .as_ref()
            .map(|inv| format!("jalankan kebalikannya: {}", inv.kind()));
        let after_hash = snapshot_hash(&after);
        self.receipts
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .push(Receipt::new(
                receipt_id,
                task_id.to_string(),
                action.kind().to_string(),
                target_label(&action),
                at_ms,
                state_summary(&before),
                state_summary(&after),
                verification.label().to_string(),
                reversibility,
                undo_hint,
            ));
        if let Some(inverse) = inverse {
            let mut undo = self.undo_actions.lock().unwrap_or_else(|e| e.into_inner());
            undo.push((receipt_id, inverse, after_hash.clone()));
            while undo.len() > 50 {
                undo.remove(0);
            }
        }
        {
            let mut context = self.context.lock().unwrap_or_else(|e| e.into_inner());
            context.last_receipt_id = Some(receipt_id);
            if let Some(app) = after.active_app() {
                context.last_app_window = Some(audit_app_label(app));
            }
            context.snapshot_hash = after_hash;
            context.updated_ms = at_ms;
        }
        self.audit_best_effort(
            "loop",
            &format!(
                "verifikasi langkah_persetujuan kind={} hasil={}",
                action.kind(),
                verification.label()
            ),
        );
        Ok(ApprovedPlanStep {
            message,
            verification,
            receipt_id,
        })
    }

    /// Tangani follow-up "ulangi"/"batalkan"/"yang tadi" dari state
    /// konteks. `None` bila teks bukan follow-up persis.
    pub fn handle_follow_up(&self, text: &str) -> Option<Outcome> {
        self.handle_follow_up_at(text, now_ms(), None)
    }

    pub fn handle_follow_up_at(
        &self,
        text: &str,
        at_ms: u64,
        current_snapshot: Option<&str>,
    ) -> Option<Outcome> {
        let phrase = parse_follow_up(text)?;
        let transcript = text.to_string();
        if self.is_stopped() {
            return Some(Outcome::new(
                transcript,
                "BLOCK".to_string(),
                "SEMAR sedang berhenti darurat. Reset dulu untuk mengaktifkan lagi.".to_string(),
                None,
            ));
        }
        let computed_snapshot;
        let current_snapshot = match current_snapshot {
            Some(s) => Some(s),
            None => {
                computed_snapshot = snapshot_hash(&self.capture_state(&Action::Status));
                computed_snapshot.as_deref()
            }
        };
        let context = self.context_snapshot();
        let resolved = context.resolve_follow_up(text, at_ms, current_snapshot)?;
        let outcome = match resolved {
            FollowUp::Clarify(question) => {
                Outcome::new(transcript, "SEPELE".to_string(), question, None)
            }
            FollowUp::Expired => Outcome::new(
                transcript,
                "SEPELE".to_string(),
                "Konteks tugas terakhir sudah kedaluwarsa. Sebutkan lagi tugasnya secara lengkap, Bos.".to_string(),
                None,
            ),
            FollowUp::LastCandidate(candidate) => Outcome::new(
                transcript,
                "SEPELE".to_string(),
                format!("Yang tadi: {}", sanitize_line(&candidate)),
                None,
            ),
            FollowUp::Repeat => self.repeat_last(transcript, phrase),
            FollowUp::Undo => self.undo_last(transcript, at_ms, current_snapshot),
        };
        Some(outcome)
    }

    fn repeat_last(&self, transcript: String, _phrase: FollowUpPhrase) -> Outcome {
        let repeatable = self
            .last_repeat
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .clone();
        match repeatable {
            Some(Repeatable::Plan(commands)) => {
                // Ulangi tidak mewariskan izin: langkah berisiko/
                // ter-taint berhenti lagi menunggu izin baru.
                match self.run_plan_observed("ulangi", &commands, &mut |_| false) {
                    Ok(report) => {
                        let pending = report.pending.clone();
                        Outcome::new(
                            transcript,
                            if pending.is_some() {
                                "BERISIKO".to_string()
                            } else {
                                "SEPELE".to_string()
                            },
                            report.display(),
                            pending,
                        )
                    }
                    Err(reason) => Outcome::new(
                        transcript,
                        "BLOCK".to_string(),
                        format!("Ditolak: {reason}"),
                        None,
                    ),
                }
            }
            Some(Repeatable::Single(action)) => {
                if step_is_risky(&action) {
                    return self.request_approval_outcome(
                        transcript,
                        &action,
                        "Ulangi aksi berisiko butuh izin baru; izin lama tidak diwariskan.",
                    );
                }
                let message = self.execute_trivial(&action);
                Outcome::new(transcript, "SEPELE".to_string(), message, None)
            }
            None => Outcome::new(
                transcript,
                "SEPELE".to_string(),
                "Tidak ada tugas terakhir yang bisa diulangi. Ulangi yang mana?".to_string(),
                None,
            ),
        }
    }

    fn request_approval_outcome(&self, transcript: String, action: &Action, note: &str) -> Outcome {
        match self
            .approvals
            .request_loop_approval(action.clone(), now_unix())
        {
            Ok((hash, expiry)) => Outcome::new(
                transcript,
                "BERISIKO".to_string(),
                format!("{note}\n{}", approval_summary(action, false)),
                Some(PendingInfo {
                    hash,
                    expiry_unix: expiry,
                    action_display: approval_summary(action, false),
                }),
            ),
            Err(reason) => Outcome::new(
                transcript,
                "BLOCK".to_string(),
                format!("Ditolak: {reason}"),
                None,
            ),
        }
    }

    fn undo_last(&self, transcript: String, at_ms: u64, current_snapshot: Option<&str>) -> Outcome {
        let decision = {
            let receipts = self.receipts.lock().unwrap_or_else(|e| e.into_inner());
            let context = self.context_snapshot();
            let undo = self.undo_actions.lock().unwrap_or_else(|e| e.into_inner());
            plan_undo(&receipts, &context, &undo, at_ms, current_snapshot)
        };
        match decision {
            UndoDecision::Clarify(question) => {
                Outcome::new(transcript, "SEPELE".to_string(), question, None)
            }
            UndoDecision::NotReversible(reason) => {
                Outcome::new(transcript, "SEPELE".to_string(), reason, None)
            }
            UndoDecision::Expired => Outcome::new(
                transcript,
                "SEPELE".to_string(),
                "Receipt aksi terakhir sudah kedaluwarsa; tidak bisa dibatalkan otomatis."
                    .to_string(),
                None,
            ),
            UndoDecision::NeedsApproval {
                receipt_id,
                inverse,
                reason,
            } => {
                // Jalur izin adalah satu-satunya jalan; rujukan undo
                // lama dibuang supaya tidak bisa dipakai dua kali.
                self.forget_undo(receipt_id);
                self.request_approval_outcome(transcript, &inverse, &reason)
            }
            UndoDecision::Execute {
                receipt_id,
                inverse,
            } => {
                if step_is_risky(&inverse) {
                    self.forget_undo(receipt_id);
                    return self.request_approval_outcome(
                        transcript,
                        &inverse,
                        "Membatalkan aksi ini sendiri berisiko; butuh izin Bos.",
                    );
                }
                *self
                    .suppress_receipt
                    .lock()
                    .unwrap_or_else(|e| e.into_inner()) = true;
                let message = self.execute_trivial_inner(&inverse);
                *self
                    .suppress_receipt
                    .lock()
                    .unwrap_or_else(|e| e.into_inner()) = false;
                if message.starts_with("Gagal:") {
                    return Outcome::new(transcript, "SEPELE".to_string(), message, None);
                }
                self.forget_undo(receipt_id);
                self.audit_best_effort("undo", &format!("receipt={receipt_id}"));
                if message.contains("Tidak terverifikasi:") {
                    return Outcome::new(
                        transcript,
                        "SEPELE".to_string(),
                        format!(
                            "Pembatalan dijalankan tetapi tidak terverifikasi (receipt #{receipt_id}); belum tentu terbatalkan. {message}"
                        ),
                        None,
                    );
                }
                Outcome::new(
                    transcript,
                    "SEPELE".to_string(),
                    format!("Dibatalkan (receipt #{receipt_id}). {message}"),
                    None,
                )
            }
        }
    }

    fn forget_undo(&self, receipt_id: u64) {
        {
            let mut receipts = self.receipts.lock().unwrap_or_else(|e| e.into_inner());
            if receipts.last().is_some_and(|r| r.id == receipt_id) {
                let _ = receipts.pop_undoable(now_ms());
            }
        }
        self.undo_actions
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .retain(|(id, _, _)| *id != receipt_id);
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
        let origin = if matches!(action, Action::Read { .. } | Action::List) {
            Origin::File
        } else {
            Origin::Desktop
        };
        Observation::new(origin, now_ms(), diff)
    }

    fn candidates(&self, action: &Action, after: &ObservedState) -> Vec<String> {
        match action {
            Action::ListWindows | Action::ActiveWindow => after
                .windows
                .as_ref()
                .map(|ws| {
                    let mut apps: Vec<String> = Vec::new();
                    for window in ws {
                        let label = audit_app_label(&window.app);
                        if !apps.contains(&label) {
                            apps.push(label);
                        }
                    }
                    apps
                })
                .unwrap_or_default(),
            Action::ListElements => after
                .elements
                .as_ref()
                .map(|es| {
                    es.iter()
                        .map(|e| format!("{} di {}", e.role.label(), audit_app_label(&e.app)))
                        .collect()
                })
                .unwrap_or_default(),
            _ => Vec::new(),
        }
    }
}

impl LoopDriver for EngineLoopDriver<'_> {
    fn current_target(&mut self, _command: &str, action: &Action) -> String {
        // Elemen: identitas persis yang ter-resolve sekarang adalah
        // targetnya. Berubah/ambigu/hilang mengubah sidiknya.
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
                Ok(found) => crate::sha256::sha256_hex(found.identity().canonical().as_bytes()),
                Err(_) => format!("unresolved:{}", action.kind()),
            };
        }
        target_fingerprint(action)
    }

    fn resolve_action(&mut self, _command: &str, action: &Action) -> Result<Action, String> {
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
        Ok(resolved)
    }

    fn execute_step(
        &mut self,
        command: &str,
        action: &Action,
        approved: bool,
        expected_target: &str,
    ) -> StepOutcome {
        // Pola yang sama seperti `approve_for_plan`: gerbang
        // serial dipegang melintasi observasi sebelum -> ikat
        // target -> eksekusi -> observasi sesudah, supaya perintah
        // lain tidak menyela di antara keadaan yang diverifikasi.
        // Badan perintahnya jalur terkunci (`handle_loop_command`)
        // dan penolakan sisa persetujuan `reject_locked`, jadi
        // tidak ada pengambilan gerbang kedua. Berhenti darurat
        // tetap preempt di luar gerbang. Receipt/konteks langkah
        // dicatat runner loop sesudah fungsi ini kembali.
        let _gate = self.engine.gate.lock().unwrap_or_else(|e| e.into_inner());
        let started = std::time::Instant::now();
        let before = self.engine.capture_state(action);
        // Ikat identitas elemen persisnya sebelum jalan dan cocokkan
        // dengan sidik target yang dilihat saat izin diminta.
        // Elemen yang berganti di antara izin dan eksekusi tidak
        // pernah dijalankan dengan izin lama.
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
            match self.engine.desktop.elements().and_then(|elements| {
                resolve_element(&elements, role, &name, intent).map_err(|e| e.to_string())
            }) {
                Ok(found) => {
                    let identity = found.identity();
                    let fingerprint = crate::sha256::sha256_hex(identity.canonical().as_bytes());
                    if fingerprint != expected_target {
                        return StepOutcome {
                            status: StepStatus::Blocked,
                            message:
                                "target elemen berubah dari yang disetujui; langkah tidak dijalankan"
                                    .to_string(),
                            candidates: Vec::new(),
                            before: before.clone(),
                            after: before,
                            observation: Observation::new(Origin::Desktop, now_ms(), Vec::new()),
                            duration_ms: started.elapsed().as_millis() as u64,
                            resolved_action: Some(resolved),
                        };
                    }
                    match &mut resolved {
                        Action::ActivateElement { identity: slot, .. }
                        | Action::TypeInElement { identity: slot, .. } => {
                            *slot = Some(identity);
                        }
                        _ => {}
                    }
                }
                Err(reason) => {
                    return StepOutcome {
                        status: StepStatus::Blocked,
                        message: reason,
                        candidates: Vec::new(),
                        before: before.clone(),
                        after: before,
                        observation: Observation::new(Origin::Desktop, now_ms(), Vec::new()),
                        duration_ms: started.elapsed().as_millis() as u64,
                        resolved_action: Some(resolved),
                    };
                }
            }
        } else if target_fingerprint(action) != expected_target {
            return StepOutcome {
                status: StepStatus::Blocked,
                message: "target berubah dari yang disetujui; langkah tidak dijalankan".to_string(),
                candidates: Vec::new(),
                before: before.clone(),
                after: before,
                observation: Observation::new(Origin::Desktop, now_ms(), Vec::new()),
                duration_ms: started.elapsed().as_millis() as u64,
                resolved_action: Some(resolved),
            };
        }
        let outcome = self
            .engine
            .handle_loop_command(command, resolved.clone(), approved);
        let (status, message) = if let Some(pending) = outcome.pending.clone() {
            // Jalur loop tidak pernah meninggalkan persetujuan
            // menggantung; bila sampai sini, batalkan.
            self.engine.reject_locked(&pending.hash);
            (
                StepStatus::Blocked,
                "langkah wajib izin tetapi izin tidak diberikan".to_string(),
            )
        } else if outcome.failed || outcome.classification == "BLOCK" {
            (StepStatus::Blocked, outcome.message.clone())
        } else {
            (StepStatus::Executed, outcome.message.clone())
        };
        let after = self.engine.capture_state(action);
        let observation = self.observation(action, &before, &after);
        StepOutcome {
            status,
            message,
            candidates: self.candidates(action, &after),
            before,
            after,
            observation,
            duration_ms: started.elapsed().as_millis() as u64,
            resolved_action: Some(resolved),
        }
    }
}
