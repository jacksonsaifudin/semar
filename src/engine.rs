//! Mesin SEMAR: menjalankan aksi sepele langsung, menahan aksi berisiko
//! sampai ada persetujuan eksplisit, dan menolak sisanya.

use std::collections::{BTreeMap, BTreeSet};
use std::fs::OpenOptions;
use std::io::Write;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::{Arc, Condvar, Mutex};
use std::time::{SystemTime, UNIX_EPOCH};

use crate::approval::{
    approval_matches_target, approval_summary, target_fingerprint, ApprovalSource, ApprovalStore,
    VoiceApproval, DEFAULT_TTL_SECS,
};
use crate::catalog::{
    format_clock_date, format_date_short, format_size, list_dir_meta, miss_reason_code,
    next_clock_unix, render_catalog, search_files_meta, search_files_root, split_compound,
    validate_allow_dir, AllowDir, DailyAction, ReminderKind, ScreenshotScope, WindowBound,
    BRIGHTNESS_FLOOR,
};
use crate::command::{
    classify_action, classify_command_with_context, is_destructive_or_external, normalize_ref_name,
    parse_command, parse_follow_up, reads_untrusted_content, target_label, url_host,
    url_resolves_locally, validate_https_url, Action, Classification, FollowUpPhrase, RefSel,
};
use crate::context::{
    compare_snapshot, AppRef, Candidate, CandidateIntent, CandidateKind, ContextState, FileRef,
    NumericRef, SnapshotCompare,
};
use crate::desktop::{Desktop, MediaAction, SystemDesktop, VolumeAction};
use crate::desktop_state::{
    desktop_snapshot_digest, re_resolve_element, resolve_element, validate_png, ElementIntent,
    ElementRole, MAX_SCREENSHOT_BYTES,
};
use crate::grounding::{
    resolve as resolve_grounding, verify_approved_fingerprint, ElementDescription, GroundingIntent,
    GroundingOutcome, ScoredCandidate,
};
use crate::memory::{MemoryAction, MemoryKind, MemoryLayer, MemoryStore};
use crate::observe::{Observation, Origin, StateDiff, Taint};
use crate::receipt::{Receipt, ReceiptStack, Reversibility};
use crate::routing::{
    classify as route_classify, CallKind, LocalMatch, ModelTier, PrivacyState, Route,
    RouteDecision, TokenLedger, UsageSnapshot,
};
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
    /// Miss lokal terstruktur: server menawarkan pratinjau bridge
    /// dari field ini, bukan menebak teks pesan. None bila perintah
    /// ter-parse lokal atau miss tidak boleh ditawarkan.
    pub miss: Option<MissInfo>,
}

/// Miss parse lokal + keputusan routingnya. `offer_bridge` hanya
/// true untuk teks pemilik langsung, rute model, privasi mati;
/// Bos tetap harus memeriksa pratinjau dan klik Jalankan sendiri,
/// tidak ada pengiriman diam-diam. Suara tidak pernah ditawarkan.
#[derive(Debug, Clone)]
pub struct MissInfo {
    pub decision: RouteDecision,
    pub goal: String,
    pub offer_bridge: bool,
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
            miss: None,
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
    stopped: Arc<Mutex<bool>>,
    /// Persetujuan yang dicabut `preempt` sebelum gerbang didapat.
    preempted: std::sync::atomic::AtomicUsize,
    /// Gerbang serial: berhenti darurat dan persetujuan tidak balapan.
    gate: Mutex<()>,
    notifications: Arc<Mutex<Vec<String>>>,
    launcher: Box<dyn Launcher>,
    desktop: Arc<dyn Desktop>,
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
    /// Penghitung audit repetitif yang di-coalesce supaya flood
    /// token tidak menggeser bukti kritis keluar dari log.
    audit_coalesce: Mutex<AuditCoalesce>,
    /// Persetujuan menunggu yang berasal dari permintaan undo.
    /// Satu receipt hanya punya satu izin undo yang hidup:
    /// permintaan ulang mengembalikan izin yang sama, dan memakai
    /// satu izin mencabut hash lain untuk receipt itu. Rujukan
    /// undo hanya dibuang sesudah izin diberikan dan eksekusi
    /// dicoba; penolakan izin mempertahankannya selama umur
    /// receipt.
    pending_undo_approvals: Mutex<Vec<PendingUndoApproval>>,
    /// Event stop episode berhenti yang sedang berjalan sudah
    /// tercatat utuh: stop berikutnya yang tidak mengubah keadaan
    /// di-coalesce jadi ringkasan audit, aksinya tidak dibatasi.
    stop_audit_recorded: Mutex<bool>,
    /// Ringkasan aman aksi terakhir yang menunggu izin, untuk
    /// menjawab "lanjutkan" tanpa menyetujui apa pun.
    last_pending_summary: Mutex<Option<String>>,
    /// Folder hanya-baca izin operator (--allow-dir), ter-pin.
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
    dnd_token: Arc<std::sync::atomic::AtomicU64>,
    /// Sisa langkah majemuk yang menunggu izin langkah berisiko,
    /// terikat hash persetujuan langkah itu persis.
    compound_pending: Mutex<BTreeMap<String, Vec<String>>>,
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

/// Izin undo yang sedang menggantung untuk satu receipt, beserta
/// tampilan persisnya supaya permintaan ulang bisa mengembalikan
/// izin yang sama persis.
#[derive(Debug, Clone)]
struct PendingUndoApproval {
    hash: String,
    receipt_id: u64,
    expiry_unix: u64,
    action_display: String,
}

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
/// Ringkasan judul jendela untuk ikatan persetujuan/state diff:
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
                PrivacyState::default()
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
    let seq = SAVE_SEQ.fetch_add(1, std::sync::atomic::Ordering::SeqCst);
    let tmp = root.join(format!("{tmp_prefix}.tmp-{}-{seq}", std::process::id()));
    let _ = std::fs::remove_file(&tmp);
    let mut options = OpenOptions::new();
    options.write(true).create_new(true);
    #[cfg(unix)]
    {
        use std::os::unix::fs::OpenOptionsExt;
        options.mode(0o600);
    }
    let write_result = options.open(&tmp).and_then(|mut file| {
        file.write_all(text.as_bytes())?;
        file.sync_all()
    });
    if let Err(e) = write_result {
        let _ = std::fs::remove_file(&tmp);
        return Err(format!("{file_name} tidak bisa disimpan: {e}"));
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
            if let Ok(output) = Command::new(program).arg("+%z").output() {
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
    let meta = match std::fs::symlink_metadata(&path) {
        Ok(meta) => meta,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return (Vec::new(), 1, None),
        Err(e) => {
            return (
                Vec::new(),
                1,
                Some(format!("berkas pengingat tidak bisa diperiksa: {e}")),
            )
        }
    };
    if meta.file_type().is_symlink() || !meta.is_file() || meta.len() > 64 * 1024 {
        return (
            Vec::new(),
            1,
            Some(
                "berkas pengingat bukan berkas biasa/terlalu besar; pengingat lama tidak dimuat"
                    .to_string(),
            ),
        );
    }
    let text = match std::fs::read_to_string(&path) {
        Ok(text) => text,
        Err(e) => {
            return (
                Vec::new(),
                1,
                Some(format!("berkas pengingat tidak bisa dibaca: {e}")),
            )
        }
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
        let engine = Self {
            voice_guard: Mutex::new(voice_guard),
            sandbox,
            apps,
            pinned,
            approvals: ApprovalStore::new(approval_ttl_secs),
            audit_lock: Mutex::new(()),
            stop_epoch: std::sync::atomic::AtomicU64::new(0),
            stopped,
            preempted: std::sync::atomic::AtomicUsize::new(0),
            gate: Mutex::new(()),
            notifications,
            launcher,
            desktop,
            url_resolves_locally,
            receipts: Mutex::new(ReceiptStack::new()),
            context: Mutex::new(ContextState::new()),
            next_receipt_id: Mutex::new(1),
            undo_actions: Mutex::new(Vec::new()),
            last_repeat: Mutex::new(None),
            commit_seq: Mutex::new(0),
            audit_coalesce: Mutex::new(AuditCoalesce::default()),
            pending_undo_approvals: Mutex::new(Vec::new()),
            stop_audit_recorded: Mutex::new(false),
            last_pending_summary: Mutex::new(None),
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
            dnd_token: Arc::new(std::sync::atomic::AtomicU64::new(0)),
            compound_pending: Mutex::new(BTreeMap::new()),
            last_state_snapshot: Mutex::new(None),
            last_file_candidates: Mutex::new(Vec::new()),
            last_reminder_id: Mutex::new(None),
            last_alias_removed: Mutex::new(None),
            privacy: Mutex::new(privacy_state),
            token_ledger: Mutex::new(TokenLedger::default()),
            memory: Mutex::new(memory),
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

    /// Daftarkan folder hanya-baca izin operator (--allow-dir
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

    /// Thread kedaluwarsa jangan ganggu: mematikan kembali sesudah
    /// durasi, kecuali generasi yang lebih baru mengambil alih.
    fn spawn_dnd_thread(&self, token: u64, until_unix: u64) {
        let dnd_until = Arc::clone(&self.dnd_until);
        let dnd_token = Arc::clone(&self.dnd_token);
        let notifications = Arc::clone(&self.notifications);
        let desktop = Arc::clone(&self.desktop);
        std::thread::spawn(move || {
            loop {
                let now = now_unix();
                if until_unix <= now {
                    break;
                }
                std::thread::sleep(std::time::Duration::from_secs((until_unix - now).min(30)));
            }
            if dnd_token.load(std::sync::atomic::Ordering::SeqCst) != token {
                return;
            }
            {
                let mut until = dnd_until.lock().unwrap_or_else(|e| e.into_inner());
                if *until != Some(until_unix) {
                    return;
                }
                *until = None;
            }
            let result = desktop.set_do_not_disturb(false);
            let message = match result {
                Ok(()) => "Jangan ganggu berakhir; notifikasi menyala lagi.".to_string(),
                Err(reason) => format!(
                    "Jangan ganggu kedaluwarsa tetapi tidak bisa dimatikan otomatis: {reason}"
                ),
            };
            let mut notes = notifications.lock().unwrap_or_else(|e| e.into_inner());
            notes.push(message);
            if notes.len() > 50 {
                notes.remove(0);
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
    /// Saklar privasi berubah: persetujuan menunggu, sisa majemuk,
    /// izin undo, dan rujukan ulangi dari epoch lama gugur. Izin
    /// yang diminta sebelum saklar berubah tidak dieksekusi
    /// sesudahnya (TOCTOU izin vs mode privasi); pemilik meminta
    /// ulang atas keadaan baru bila masih mau.
    fn revoke_epoch_artifacts(&self) {
        self.approvals.clear();
        self.compound_pending
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .clear();
        self.pending_undo_approvals
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .clear();
        *self.last_repeat.lock().unwrap_or_else(|e| e.into_inner()) = None;
        *self
            .last_pending_summary
            .lock()
            .unwrap_or_else(|e| e.into_inner()) = None;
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
                    "Selesai: mode privasi lokal mati. Tujuan bahasa bebas                      boleh diteruskan ke bridge lagi sesudah pratinjau dan                      klik pemilik."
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
        let state = self.privacy_state();
        if state.on {
            return Err(
                "mode privasi lokal nyala: tujuan tidak dikirim ke bridge.                  Perintah lokal tetap jalan; matikan mode privasi lewat                  perintah pemilik berizin bila mau memakai Mandor."
                    .to_string(),
            );
        }
        if let Some(expected) = expected_epoch {
            if expected != state.epoch {
                return Err(
                    "mode privasi berubah sejak pratinjau/baseline dibuat;                      artefak lama dibatalkan, minta rencana baru"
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
    /// struktural. Routing tidak memberi izin apa pun.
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

    pub fn pending_count(&self) -> usize {
        self.approvals.pending_count(now_unix())
    }

    /// Kelas event audit repetitif: ditulis utuh 20 pertama per
    /// menit per jenis, sisanya dihitung dan diringkas satu baris
    /// `audit_suppressed`. Semua event lain kritis: tidak pernah
    /// di-coalesce atau dibuang, supaya flood token tidak bisa
    /// menggeser bukti izin/berhenti/aksi berisiko keluar log.
    fn audit_is_repetitive(event: &str) -> bool {
        matches!(
            event,
            "blocked"
                | "blocked_stopped"
                | "status"
                | "list"
                | "list_windows"
                | "list_elements"
                | "active_window"
                | "volume_status"
                | "voice_blocked"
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
    pub fn audit_rate_limited(&self, route: &str) {
        self.audit_best_effort("rate_limited", &format!("route={route}"));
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
            false,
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
        self.handle_command_locked(
            input,
            source,
            loop_approved,
            pre_resolved,
            Some(gate),
            false,
        )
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
        follow_up_resolved: bool,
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
            // Izin terbaru bisa jadi izin undo: catat receipt-nya
            // sebelum dipakai supaya pemakaiannya ikut membuang
            // rujukan undo dan mencabut hash lain receipt itu.
            let voice_hash = self.approvals.latest_hash(now_unix());
            let voice_undo_receipt = voice_hash.clone().and_then(|hash| {
                self.pending_undo_approvals
                    .lock()
                    .unwrap_or_else(|e| e.into_inner())
                    .iter()
                    .find(|entry| entry.hash == hash)
                    .map(|entry| entry.receipt_id)
            });
            // Atomik di store: tidak ada jendela cek-reset lalu
            // ambil-hash tempat pendaftaran lain bisa menyela.
            return match self.approvals.approve_latest_voice(now_unix()) {
                Ok(VoiceApproval::Approved(action)) => {
                    let action = *action;
                    self.audit_best_effort("voice_approval", "");
                    let result = if voice_undo_receipt.is_some() {
                        // Eksekusi undo tidak menciptakan redo.
                        let _guard = FlagGuard::set(&SUPPRESS_UNDO_ENTRY, true);
                        self.execute_approved(action)
                    } else {
                        self.execute_approved(action)
                    };
                    if let Some(receipt_id) = voice_undo_receipt {
                        self.forget_undo(receipt_id);
                        *self.last_repeat.lock().unwrap_or_else(|e| e.into_inner()) = None;
                        self.audit_best_effort(
                            "undo",
                            &format!("receipt={receipt_id} approved=voice ok={}", result.is_ok()),
                        );
                    }
                    match result {
                        Ok(mut message) => {
                            // Kelanjutan majemuk langkah yang baru
                            // disetujui suara Bos.
                            let remaining = voice_hash.and_then(|hash| {
                                self.compound_pending
                                    .lock()
                                    .unwrap_or_else(|e| e.into_inner())
                                    .remove(&hash)
                            });
                            let mut pending = None;
                            if let Some(remaining) = remaining {
                                if !remaining.is_empty() {
                                    let (messages, next_pending, failure) =
                                        self.run_compound_segments(&remaining, CommandSource::Text);
                                    for line in messages {
                                        message.push('\n');
                                        message.push_str(&line);
                                    }
                                    if let Some(failure) = failure {
                                        message.push('\n');
                                        message.push_str(&failure);
                                    }
                                    pending = next_pending;
                                }
                            }
                            Outcome::new(transcript, "BERISIKO".to_string(), message, pending)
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
        self.check_dnd_expiry();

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
                let alias_expansion = self
                    .aliases
                    .lock()
                    .unwrap_or_else(|e| e.into_inner())
                    .get(&effective.trim().to_ascii_lowercase())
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
                    return self.handle_command_locked(
                        &expansion,
                        source,
                        loop_approved,
                        None,
                        gate_slot,
                        true,
                    );
                }
            }
            if let Some(segments) = split_compound(&effective) {
                // Ekspansi alias wajib satu perintah tunggal:
                // majemuk dari berkas alias suntingan tangan
                // ditolak, sama seperti saat alias dibuat.
                if flag_get(&ALIAS_EXPANDED) {
                    self.audit_best_effort(
                        "blocked",
                        &format!("reason=alias_majemuk source={}", source.label()),
                    );
                    return Outcome::new(
                        transcript,
                        "BLOCK".to_string(),
                        "Ditolak: ekspansi alias tidak boleh perintah majemuk.".to_string(),
                        None,
                    );
                }
                if let Some(gate) = gate_slot.take() {
                    return self.handle_compound(transcript, segments, source, gate);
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
            self.audit_best_effort(
                "blocked",
                &format!("reason=alias_follow_up source={}", source.label()),
            );
            return Outcome::new(
                transcript,
                "BLOCK".to_string(),
                "Ditolak: ekspansi alias tidak boleh follow-up (ulangi/batalkan).".to_string(),
                None,
            );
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
        // kanonik biasa yang melewati klasifikasi+izin yang sama;
        // memori sendiri tidak memberi izin folder/aplikasi.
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
                    loop_approved,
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
                Err(reason) => {
                    // Log misses berkode: alasan + bytes + source,
                    // tanpa teks mentah/hash frasa pendek. Kata tak
                    // dikenal bisa saja kata sandi.
                    // Miss terstruktur + routing: server menawarkan
                    // pratinjau bridge dari field ini. Tawaran hanya
                    // teks pemilik langsung, rute model, privasi
                    // mati; suara tetap lokal, alias/majemuk/AI tidak
                    // pernah ditawarkan, dan tidak ada kirim diam-diam.
                    // Keputusan rute ikut detail blocked yang sama
                    // (kode saja) supaya flood miss tidak menggandakan
                    // hitungan audit repetitif.
                    let decision = route_classify(&effective, LocalMatch::Miss);
                    self.audit_best_effort(
                        "blocked",
                        &format!(
                            "reason={} source={} bytes={} route={} route_reason={}",
                            miss_reason_code(&effective),
                            source.label(),
                            effective.len(),
                            decision.route.label(),
                            decision.reason
                        ),
                    );
                    let privacy_on = self.privacy_state().on;
                    // Teks berniat memori yang salah bentuk tidak
                    // pernah ditawarkan ke bridge: isinya data
                    // pribadi pemilik, bukan tujuan bahasa bebas.
                    let memory_intent = crate::memory::memory_intent(&effective);
                    let offer_bridge = source == CommandSource::Text
                        && !follow_up_resolved
                        && !flag_get(&ALIAS_EXPANDED)
                        && !memory_intent
                        && decision.route.tier().is_some()
                        && !privacy_on;
                    let mut message = format!("Ditolak: {reason}");
                    if memory_intent {
                        message.push_str(
                            " Perintah memori tetap lokal dan tidak diteruskan ke Mandor; \
                             bentuknya 'ingat <kunci> adalah <nilai>', 'lihat memori', \
                             atau 'lupakan <kunci>'.",
                        );
                    }
                    match decision.route {
                        Route::Klarifikasi => message.push_str(
                            " Kurang jelas untuk diteruskan ke Mandor, Bos: \
                             sebutkan tujuan persisnya (apa yang mau dicapai, \
                             di aplikasi atau berkas mana).",
                        ),
                        Route::Tolak => message.push_str(" Tidak diteruskan ke Mandor."),
                        Route::ModelKecil | Route::ModelKuat => {
                            if memory_intent {
                                // Sudah dijelaskan di atas: tetap lokal.
                            } else if privacy_on {
                                message.push_str(
                                    " Mode privasi lokal nyala, jadi tujuan ini \
                                     tidak diteruskan ke bridge; perintah lokal \
                                     tetap jalan.",
                                );
                            } else if source == CommandSource::Voice {
                                message.push_str(
                                    " Suara tetap lokal; ketik tujuan ini di \
                                     kotak Tujuan Mandor bila mau diteruskan.",
                                );
                            } else if offer_bridge {
                                message.push_str(
                                    " Tujuan ini bisa diteruskan ke Mandor: \
                                     periksa pratinjaunya di kotak Tujuan, lalu \
                                     klik Jalankan sendiri.",
                                );
                            }
                        }
                        Route::LokalKatalog | Route::LokalFollowUp => {}
                    }
                    let mut outcome = Outcome::new(
                        transcript,
                        Classification::Blocked(reason.clone()).label().to_string(),
                        message,
                        None,
                    );
                    outcome.miss = Some(MissInfo {
                        decision,
                        goal: effective.clone(),
                        offer_bridge,
                    });
                    return outcome;
                }
            },
        };
        if flag_get(&ALIAS_EXPANDED)
            && matches!(
                &action,
                Action::Daily(
                    DailyAction::AliasCreate { .. }
                        | DailyAction::AliasRemove { .. }
                        | DailyAction::DryRun { .. }
                        | DailyAction::PrivacyOn
                        | DailyAction::PrivacyOff
                        | DailyAction::Memory(_)
                )
            )
        {
            self.audit_best_effort(
                "blocked",
                &format!("reason=alias_kelola source={}", source.label()),
            );
            return Outcome::new(
                transcript,
                "BLOCK".to_string(),
                "Ditolak: ekspansi alias tidak boleh mengelola alias/dry-run/mode privasi/memori; memori hanya perintah pemilik langsung."
                    .to_string(),
                None,
            );
        }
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
            && (matches!(
                action,
                Action::Notify { .. }
                    | Action::Stop
                    | Action::Reset
                    | Action::Screenshot { .. }
                    | Action::ClickMouse { .. }
            ) || matches!(&action, Action::Daily(daily) if daily.blocked_from_ai()))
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
            && (matches!(
                action,
                Action::Read { .. }
                    | Action::List
                    | Action::ListWindows
                    | Action::ListElements
                    | Action::ActiveWindow
            ) || matches!(&action, Action::Daily(daily) if daily.reads_untrusted()))
        {
            "BERISIKO".to_string()
        } else {
            classify_action(&action).label().to_string()
        };

        // Folder hanya-baca tanpa izin operator: BLOCK jujur
        // menyebut cara mengizinkan, bukan gagal backend samar.
        let missing_dir = match &action {
            Action::Daily(DailyAction::ListDir { name }) => Some(name.clone()),
            Action::Daily(DailyAction::SearchFiles {
                dir: Some(name), ..
            }) => Some(name.clone()),
            _ => None,
        };
        if let Some(name) = missing_dir {
            if !self.allow_dir_names().contains(&name) {
                self.audit_best_effort(
                    "blocked",
                    &format!("kind={} reason=allow_dir", action.kind()),
                );
                return Outcome::new(
                    transcript,
                    "BLOCK".to_string(),
                    format!(
                        "Ditolak: folder '{name}' belum diizinkan operator; jalankan serve dengan --allow-dir {name}=/path/absolut"
                    ),
                    None,
                );
            }
        }

        if self.is_stopped() && !matches!(action, Action::Status | Action::Stop | Action::Reset) {
            self.audit_best_effort("blocked_stopped", &format!("kind={}", action.kind()));
            return Outcome::new(
                transcript,
                "BLOCK".to_string(),
                "SEMAR sedang berhenti darurat. Reset dulu untuk mengaktifkan lagi.".to_string(),
                None,
            );
        }

        // Grounding deskriptif diselesaikan atas pohon elemen
        // sekarang: terpilih berubah menjadi aksi elemen persis
        // yang lanjut ke policy+izin di bawah; ambigu menjadi
        // klarifikasi terenumerasi; tidak ketemu/terlarang/backend
        // belum tersambung berhenti jujur tanpa aktivasi dan tanpa
        // screenshot otomatis.
        if let Action::GroundElement { description } = &action {
            let description = description.clone();
            match self.resolve_grounding_description(&description) {
                Ok(GroundingOutcome::Selected(candidate)) => {
                    action = grounding_action(&description, &candidate);
                }
                Ok(GroundingOutcome::Ambiguous(candidates)) => {
                    let outcome = GroundingOutcome::Ambiguous(candidates);
                    let message = outcome
                        .clarification_text()
                        .unwrap_or_else(|| "Elemennya ambigu, Bos. Yang mana?".to_string());
                    self.audit_best_effort("grounding_clarify", "reason=ambigu");
                    let mut out = Outcome::new(transcript, "SEPELE".to_string(), message, None);
                    out.failed = source == CommandSource::AiPlan;
                    return out;
                }
                Ok(GroundingOutcome::NotFound { reason }) => {
                    self.audit_best_effort("grounding_not_found", "");
                    let mut out = Outcome::new(
                        transcript,
                        "SEPELE".to_string(),
                        format!(
                            "Tidak ketemu, Bos: {reason}. Screenshot tidak diambil otomatis; ia hanya jalan terakhir bila Bos memintanya eksplisit dengan izin."
                        ),
                        None,
                    );
                    out.failed = true;
                    return out;
                }
                Ok(GroundingOutcome::Blocked { reason }) => {
                    self.audit_best_effort("blocked", "kind=ground_element reason=terlarang");
                    return Outcome::new(
                        transcript,
                        "BLOCK".to_string(),
                        format!("Ditolak: {reason}"),
                        None,
                    );
                }
                Err(reason) => {
                    self.audit_best_effort("blocked", "kind=ground_element reason=backend");
                    return Outcome::new(
                        transcript,
                        "BLOCK".to_string(),
                        format!("Ditolak: {reason}"),
                        None,
                    );
                }
            }
        }

        if classification == "BERISIKO" {
            // Periksa prasyarat sebelum meminta izin, supaya yang
            // disetujui adalah aksi yang benar-benar bisa jalan.
            // Aksi elemen: cari elemen persisnya sekarang dan ikat
            // identitasnya ke hash persetujuan. Nol/ambigu/nonaktif/
            // tersembunyi/berbahaya ditolak sebelum ada persetujuan.
            if let Err(reason) = self.check_action_prerequisite(&mut action, follow_up_resolved) {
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
                            Ok((message, pending)) => {
                                Outcome::new(transcript, classification, message, pending)
                            }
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
                            Ok((message, pending)) => {
                                Outcome::new(transcript, classification, message, pending)
                            }
                            Err(reason) => Outcome::new(
                                transcript,
                                "BLOCK".to_string(),
                                format!("Ditolak: {reason}"),
                                None,
                            ),
                        };
                    }
                    *self
                        .last_pending_summary
                        .lock()
                        .unwrap_or_else(|e| e.into_inner()) = Some(format!(
                        "aksi {} pada {}",
                        action.kind(),
                        target_label(&action)
                    ));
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
        ) || matches!(&action, Action::Daily(daily) if daily.changes_state())
        {
            self.approvals.revoke_input();
        }
        let message = self.execute_trivial(&action);
        Outcome::new(transcript, classification, message, None)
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
            | Action::Screenshot { .. }
            | Action::Daily(_) => "Aksi berisiko tidak pernah jalan tanpa persetujuan.".to_string(),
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
        *self.last_repeat.lock().unwrap_or_else(|e| e.into_inner()) = None;
        self.compound_pending
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .clear();
        // Izin undo epoch lama ikut dicabut, bukan hanya catatannya
        // dibuang: hash-nya tidak boleh hidup lagi sesudah reset.
        let stale_undo: Vec<PendingUndoApproval> = self
            .pending_undo_approvals
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .drain(..)
            .collect();
        for entry in stale_undo {
            self.approvals.reject(&entry.hash);
        }
        *self
            .last_pending_summary
            .lock()
            .unwrap_or_else(|e| e.into_inner()) = None;
    }

    fn preempt(&self) {
        let epoch = self
            .stop_epoch
            .fetch_add(1, std::sync::atomic::Ordering::SeqCst)
            .saturating_add(1);
        *self.stopped.lock().unwrap_or_else(|e| e.into_inner()) = true;
        self.desktop.abort();
        // Cabut sekarang juga: persetujuan yang antre di gerbang tidak
        // boleh lolos di antara Reset yang mendahului dan stop_locked.
        let n = self.approvals.clear();
        self.preempted
            .fetch_add(n, std::sync::atomic::Ordering::SeqCst);
        // Rujukan sebelum berhenti darurat tidak boleh hidup lagi
        // sesudah reset: "batalkan"/"ulangi" tidak merujuk keadaan
        // pra-berhenti.
        self.clear_context_refs(epoch);
    }

    fn stop_locked(&self) -> usize {
        *self.stopped.lock().unwrap_or_else(|e| e.into_inner()) = true;
        self.desktop.abort();
        let revoked =
            self.approvals.clear() + self.preempted.swap(0, std::sync::atomic::Ordering::SeqCst);
        self.clear_context_refs(self.stop_epoch());
        // Stop pertama episode ini (atau yang mencabut izin)
        // tercatat utuh; stop berikutnya yang tidak mengubah
        // keadaan di-coalesce jadi ringkasan, tanpa membatasi
        // aksinya: flood berhenti tidak menggeser bukti lain.
        let already_recorded = {
            let mut recorded = self
                .stop_audit_recorded
                .lock()
                .unwrap_or_else(|e| e.into_inner());
            let was = *recorded;
            *recorded = true;
            was
        };
        if already_recorded && revoked == 0 {
            self.audit_best_effort_coalesced("stop", &format!("revoked={revoked}"));
        } else {
            self.audit_best_effort("stop", &format!("revoked={revoked}"));
        }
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
        let epoch = self
            .stop_epoch
            .fetch_add(1, std::sync::atomic::Ordering::SeqCst)
            .saturating_add(1);
        let _gate = self.gate.lock().unwrap_or_else(|e| e.into_inner());
        // Reset yang tidak mengubah keadaan (sudah aktif, tidak ada
        // receipt/konteks/izin yang dibersihkan) di-coalesce jadi
        // ringkasan audit; aksinya sendiri tidak dibatasi.
        let changed = self.is_stopped()
            || self.receipt_count() > 0
            || self.context_snapshot().updated_ms > 0
            || self.pending_count() > 0;
        self.approvals.disarm_voice();
        *self.stopped.lock().unwrap_or_else(|e| e.into_inner()) = false;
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

    /// Setujui dan jalankan satu aksi berisiko yang menunggu.
    /// Hash salah/kedaluwarsa/sudah dipakai selalu ditolak.
    pub fn approve(&self, hash: &str) -> Result<String, String> {
        let _gate = self.gate.lock().unwrap_or_else(|e| e.into_inner());
        self.approve_locked_source(hash, ApprovalSource::HumanText)
            .map(|(message, _pending)| message)
    }

    /// Seperti `approve`, tetapi persetujuan langkah majemuk
    /// berikutnya ikut dikembalikan supaya HUD bisa menampilkan
    /// kotak izinnya. Izin tetap per langkah, tidak borongan.
    pub fn approve_outcome(&self, hash: &str) -> Result<Outcome, String> {
        let _gate = self.gate.lock().unwrap_or_else(|e| e.into_inner());
        let (message, pending) = self.approve_locked_source(hash, ApprovalSource::HumanText)?;
        Ok(Outcome::new(
            String::new(),
            "BERISIKO".to_string(),
            message,
            pending,
        ))
    }

    /// Sama seperti `approve`, untuk pemanggil yang sudah memegang
    /// gerbang serial (jalur perintah suara).
    fn approve_locked_source(
        &self,
        hash: &str,
        source: ApprovalSource,
    ) -> Result<(String, Option<PendingInfo>), String> {
        let action = self
            .approvals
            .approve_with_source(hash, now_unix(), source)?;
        // Persetujuan undo: eksekusinya tidak menciptakan redo, dan
        // rujukan undo asal hanya dibuang sesudah izin ini benar-
        // benar dipakai.
        let undo_receipt = {
            let mut pending = self
                .pending_undo_approvals
                .lock()
                .unwrap_or_else(|e| e.into_inner());
            pending
                .iter()
                .position(|entry| entry.hash == hash)
                .map(|index| pending.remove(index).receipt_id)
        };
        let result = if undo_receipt.is_some() {
            let _guard = FlagGuard::set(&SUPPRESS_UNDO_ENTRY, true);
            self.execute_approved(action)
        } else {
            self.execute_approved(action)
        };
        if let Some(receipt_id) = undo_receipt {
            self.forget_undo(receipt_id);
            self.audit_best_effort(
                "undo",
                &format!("receipt={receipt_id} approved=1 ok={}", result.is_ok()),
            );
        }
        let mut message = result?;
        // Kelanjutan majemuk terikat hash langkah yang baru
        // disetujui ini: langkah sepele berikutnya jalan, langkah
        // berisiko berikutnya berhenti minta izinnya sendiri.
        let remaining = self
            .compound_pending
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .remove(hash);
        if let Some(remaining) = remaining {
            if !remaining.is_empty() {
                let (messages, pending, failure) =
                    self.run_compound_segments(&remaining, CommandSource::Text);
                for line in messages {
                    message.push('\n');
                    message.push_str(&line);
                }
                if let Some(failure) = failure {
                    message.push('\n');
                    message.push_str(&failure);
                }
                return Ok((message, pending));
            }
        }
        Ok((message, None))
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
        ) || matches!(&action, Action::Daily(daily) if !daily.is_risky())
        {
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
        let result = self.execute_approved_inner(action);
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

    /// Jalur kanonik (symlink/junction ter-resolve) menyentuh
    /// wilayah operasional Windows? Dicek tepat sebelum eksekusi
    /// shell/tulis, sesudah izin: izin tidak pernah mengesahkan
    /// wilayah itu.
    fn canonical_windows_blocked(path: &Path) -> bool {
        // Symlink/junction menggantung (target belum ada) tidak
        // bisa dikanonikkan; teks targetnya sendiri tetap
        // dinilai, supaya tautan ke C:\Windows tidak lolos
        // hanya karena targetnya tidak ter-resolve di sini.
        if std::fs::symlink_metadata(path)
            .map(|meta| meta.file_type().is_symlink())
            .unwrap_or(false)
        {
            if let Ok(target) = std::fs::read_link(path) {
                if crate::command::windows_operational_reason(&target.to_string_lossy()).is_some() {
                    return true;
                }
            }
        }
        let mut probe = path.to_path_buf();
        loop {
            if let Ok(canonical) = std::fs::canonicalize(&probe) {
                let text = canonical.to_string_lossy().into_owned();
                // canonicalize Windows memberi awalan jalur
                // panjang: \\?\UNC\host\share adalah
                // \\host\share, \\?\C:\... adalah C:\....
                let text = if let Some(rest) = text.strip_prefix("\\\\?\\UNC\\") {
                    format!("\\\\{rest}")
                } else {
                    text.strip_prefix("\\\\?\\").unwrap_or(&text).to_string()
                };
                return crate::command::windows_operational_reason(&text).is_some();
            }
            if !probe.pop() {
                return crate::command::windows_operational_reason(&path.to_string_lossy())
                    .is_some();
            }
        }
    }

    /// Jalankan perintah shell yang sudah disetujui persis:
    /// corpus berbahaya + wilayah operasional Windows diperiksa
    /// ulang (termasuk cwd kanonik symlink/junction), batas waktu
    /// dan batas keluaran ditegakkan, kode keluar bukan nol
    /// adalah kegagalan jujur.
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
        if Self::canonical_windows_blocked(&workdir) {
            return Err(
                "direktori kerja shell menyentuh berkas operasional Windows; tetap BLOCK"
                    .to_string(),
            );
        }
        // Token perintah yang menunjuk entri yang ada: symlink/
        // junction menuju wilayah sistem ditolak walau teksnya
        // tampak jalur pengguna. Token dipisah juga pada
        // operator shell yang menempel (; | & > < = ( ) ,),
        // dan nama polos tanpa slash di direktori kerja ikut
        // diperiksa (type winlink, >winlink, -Path=<tautan>),
        // bukan hanya token yang memuat slash.
        for token in command.split(|c: char| {
            c.is_whitespace() || matches!(c, ';' | '|' | '&' | '>' | '<' | '=' | '(' | ')' | ',')
        }) {
            let clean: String = token
                .trim_matches(['"', '\'', ';', ',', '(', ')', '[', ']', '{', '}'])
                .chars()
                .filter(|c| !matches!(c, '`' | '^' | '"' | '\''))
                .collect();
            if clean.is_empty() {
                continue;
            }
            // Bentuk -Path:<tautan> menempelkan nilai sesudah
            // titik dua; nilai itu kandidatnya juga.
            let mut candidates = vec![clean.as_str()];
            if clean.starts_with('-') {
                if let Some((_, value)) = clean.split_once(':') {
                    if !value.is_empty() {
                        candidates.push(value);
                    }
                }
            }
            for candidate_text in candidates {
                let candidate = if Path::new(candidate_text).is_absolute() {
                    PathBuf::from(candidate_text)
                } else {
                    workdir.join(candidate_text)
                };
                if std::fs::symlink_metadata(&candidate).is_ok()
                    && Self::canonical_windows_blocked(&candidate)
                {
                    return Err(
                        "perintah shell menyentuh berkas operasional Windows lewat symlink/junction; tetap BLOCK"
                            .to_string(),
                    );
                }
            }
        }
        if !workdir.is_dir() {
            return Err(format!(
                "direktori kerja shell tidak ada: {}",
                workdir.display()
            ));
        }
        self.audit(
            "approved",
            &format!(
                "kind=shell shell={} bytes={} timeout={timeout_secs}",
                shell.label(),
                command.len()
            ),
        )?;
        if self.is_stopped() {
            return Err("SEMAR sedang berhenti darurat; perintah shell dibatalkan".to_string());
        }
        let mut cmd = match shell {
            crate::command::ShellKind::PowerShell => {
                let mut cmd = Command::new(if cfg!(windows) { "powershell" } else { "pwsh" });
                cmd.args(["-NoProfile", "-NonInteractive", "-Command", command]);
                cmd
            }
            crate::command::ShellKind::Cmd => {
                let mut cmd = Command::new("cmd");
                cmd.args(["/C", command]);
                cmd
            }
            crate::command::ShellKind::Terminal => {
                if cfg!(windows) {
                    let mut cmd = Command::new("cmd");
                    cmd.args(["/C", command]);
                    cmd
                } else {
                    let mut cmd = Command::new("sh");
                    cmd.args(["-c", command]);
                    cmd
                }
            }
        };
        cmd.current_dir(&workdir)
            .stdin(Stdio::null())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped());
        let mut child = cmd
            .spawn()
            .map_err(|e| format!("gagal menjalankan shell {}: {e}", shell.label()))?;
        let cap = max_output_bytes.max(1024);
        let mut out_pipe = child.stdout.take();
        let mut err_pipe = child.stderr.take();
        let out_thread = std::thread::spawn(move || {
            let mut buf = Vec::new();
            if let Some(pipe) = out_pipe.as_mut() {
                use std::io::Read;
                let mut chunk = [0u8; 4096];
                loop {
                    match pipe.read(&mut chunk) {
                        Ok(0) | Err(_) => break,
                        Ok(n) => {
                            if buf.len() < cap {
                                let take = (cap - buf.len()).min(n);
                                buf.extend_from_slice(&chunk[..take]);
                            }
                        }
                    }
                }
            }
            buf
        });
        let err_thread = std::thread::spawn(move || {
            let mut buf = Vec::new();
            if let Some(pipe) = err_pipe.as_mut() {
                use std::io::Read;
                let mut chunk = [0u8; 4096];
                loop {
                    match pipe.read(&mut chunk) {
                        Ok(0) | Err(_) => break,
                        Ok(n) => {
                            if buf.len() < cap {
                                let take = (cap - buf.len()).min(n);
                                buf.extend_from_slice(&chunk[..take]);
                            }
                        }
                    }
                }
            }
            buf
        });
        let deadline = std::time::Instant::now()
            + std::time::Duration::from_secs(u64::from(timeout_secs.max(1)));
        let status = loop {
            match child.try_wait() {
                Ok(Some(status)) => break status,
                Ok(None) => {
                    if std::time::Instant::now() >= deadline {
                        let _ = child.kill();
                        let _ = child.wait();
                        let _ = out_thread.join();
                        let _ = err_thread.join();
                        self.audit_best_effort("executed", "kind=shell hasil=timeout");
                        return Err(format!(
                            "perintah shell melewati batas waktu {timeout_secs} detik; proses dihentikan, dampak sebagian tidak diketahui"
                        ));
                    }
                    std::thread::sleep(std::time::Duration::from_millis(20));
                }
                Err(e) => return Err(format!("gagal menunggu shell: {e}")),
            }
        };
        let stdout = String::from_utf8_lossy(&out_thread.join().unwrap_or_default()).into_owned();
        let stderr = String::from_utf8_lossy(&err_thread.join().unwrap_or_default()).into_owned();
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
        if status.success() {
            Ok(message)
        } else {
            Err(message)
        }
    }

    /// Tulis berkas di luar sandbox yang sudah disetujui per path
    /// persis. Wilayah operasional Windows (termasuk lewat
    /// symlink/junction induknya) tetap BLOCK walau disetujui.
    fn execute_write_file(&self, path: &Path, content: &str) -> Result<String, String> {
        if crate::command::windows_operational_reason(&path.to_string_lossy()).is_some()
            || Self::canonical_windows_blocked(path)
        {
            return Err(
                "tulis berkas menyentuh berkas operasional Windows; tetap BLOCK".to_string(),
            );
        }
        self.audit(
            "approved",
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
        // TOCTOU symlink/junction: berkas tujuan yang berupa
        // tautan tidak pernah ditulis tembus, induk kanonik
        // diperiksa ulang tepat sebelum buka, berkas dibuka
        // tanpa mengikuti tautan akhir dan tanpa truncate,
        // lalu jalur kanonik diverifikasi sekali lagi sebelum
        // isi lama dipotong/ditulis. Balapan yang menukar induk
        // di antara buka dan verifikasi tidak sempat mengubah
        // isi berkas operasional (paling jauh berkas kosong
        // baru tercipta; residu dinyatakan di SECURITY.md).
        if std::fs::symlink_metadata(path)
            .map(|meta| meta.file_type().is_symlink())
            .unwrap_or(false)
        {
            return Err("tulis berkas ditolak: berkas tujuan adalah symlink/junction".to_string());
        }
        if Self::canonical_windows_blocked(path) {
            return Err(
                "tulis berkas menyentuh berkas operasional Windows; tetap BLOCK".to_string(),
            );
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
        if Self::canonical_windows_blocked(path)
            || std::fs::symlink_metadata(path)
                .map(|meta| meta.file_type().is_symlink())
                .unwrap_or(false)
        {
            return Err(
                "tulis berkas menyentuh berkas operasional Windows; tetap BLOCK".to_string(),
            );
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
                let changed = self.is_stopped()
                    || self.receipt_count() > 0
                    || self.context_snapshot().updated_ms > 0;
                let epoch = self
                    .stop_epoch
                    .fetch_add(1, std::sync::atomic::Ordering::SeqCst)
                    .saturating_add(1);
                self.approvals.disarm_voice();
                *self.stopped.lock().unwrap_or_else(|e| e.into_inner()) = false;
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
                grounding_fingerprint,
            } => {
                let identity = identity
                    .as_ref()
                    .ok_or("elemen belum terikat identitas; batal")?;
                // Verifikasi kandidat persis yang disetujui tepat
                // sebelum eksekusi, di bawah gerbang serial:
                // sidik jari grounding (bila ada) + identitas wajib
                // masih cocok tepat satu. Berubah/ambigu/hilang/
                // basi sesudah persetujuan membatalkan; tidak ada
                // cari-ulang peran+nama dan tidak ada elemen
                // pengganti bernama sama.
                self.verify_bound_element(
                    identity,
                    grounding_fingerprint.as_deref(),
                    ElementIntent::Activate,
                )
                .map_err(|reason| format!("elemen berubah sesudah persetujuan, batal: {reason}"))?;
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
                // Sidik jari diverifikasi sekali lagi pada pohon
                // terakhir ini, tepat sebelum aktivasi.
                self.verify_bound_element(
                    identity,
                    grounding_fingerprint.as_deref(),
                    ElementIntent::Activate,
                )
                .map_err(|reason| format!("elemen berubah sesudah persetujuan, batal: {reason}"))?;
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
                grounding_fingerprint,
            } => {
                let identity = identity
                    .as_ref()
                    .ok_or("kolom belum terikat identitas; batal")?;
                // Seperti aktivasi: kandidat grounding persis yang
                // disetujui diverifikasi di bawah gerbang sebelum
                // mengetik; berubah/ambigu/basi membatalkan.
                self.verify_bound_element(
                    identity,
                    grounding_fingerprint.as_deref(),
                    ElementIntent::Type,
                )
                .map_err(|reason| format!("kolom berubah sesudah persetujuan, batal: {reason}"))?;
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
                self.verify_bound_element(
                    identity,
                    grounding_fingerprint.as_deref(),
                    ElementIntent::Type,
                )
                .map_err(|reason| format!("kolom berubah sesudah persetujuan, batal: {reason}"))?;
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
            Action::Daily(daily) => {
                self.audit("approved", &daily.audit_detail())?;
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
                "aksi {} bukan aksi berisiko yang bisa disetujui",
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

    /// Selesaikan deskripsi grounding atas pohon elemen backend dan
    /// pasang kandidatnya ke konteks follow-up: terpilih menjadi
    /// rujukan "yang itu", ambigu menjadi tawaran klarifikasi yang
    /// bisa dijawab nomor/nama/"bukan yang itu". Backend elemen
    /// yang belum tersambung gagal jujur; screenshot tidak pernah
    /// diambil dari jalur ini.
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
        let elements = self.desktop.grounding_elements().map_err(|reason| {
            if reason.contains("belum tersedia") || reason.contains("belum terpasang") {
                format!("backend elemen belum tersambung: {reason}")
            } else {
                reason
            }
        })?;
        let outcome = resolve_grounding(description, &elements);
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
            GroundingOutcome::NotFound { .. } | GroundingOutcome::Blocked { .. } => {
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
            GroundingOutcome::NotFound { reason } | GroundingOutcome::Blocked { reason } => {
                Err(reason)
            }
        }
    }

    /// Verifikasi elemen yang identitasnya (dan, untuk grounding,
    /// sidik jari kandidatnya) sudah terikat di langkah, atas
    /// pohon yang dibaca ulang. Dipanggil di bawah gerbang serial
    /// sebelum izin diminta dan tepat sebelum aktivasi/ketik:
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
                verify_approved_fingerprint(fingerprint, identity, grounding_intent, &elements)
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
    /// keadaan lain tidak pernah disahkan diam-diam oleh izin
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

    /// Prasyarat baca-saja aksi berisiko sebelum izin diminta /
    /// sebelum langkah majemuk pertama jalan: elemen persis,
    /// berkas tujuan belum ada, URL publik, ikatan katalog.
    /// `allow_existing_create` hanya untuk follow-up ulangi yang
    /// izinnya tetap diminta atas aksi persisnya.
    fn check_action_prerequisite(
        &self,
        action: &mut Action,
        allow_existing_create: bool,
    ) -> Result<(), String> {
        match action {
            // Identitas+sidik jari grounding yang sudah terikat
            // (deskripsi terpilih / pilihan klarifikasi) diverifikasi
            // atas pohon sekarang sebelum izin diminta: kandidat
            // basi tidak pernah sampai ke layar persetujuan.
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
                    GroundingOutcome::NotFound { reason }
                    | GroundingOutcome::Blocked { reason } => Err(reason),
                }
            }
            Action::Screenshot { path } => self.sandbox.check_create(path).map(|_| ()),
            Action::CreateFile { path, .. } if !allow_existing_create => {
                self.sandbox.check_create(path).map(|_| ())
            }
            Action::OpenUrl { url } => check_url_target_with(url, self.url_resolves_locally),
            Action::Daily(daily) => self.bind_daily_prerequisite(daily),
            _ => Ok(()),
        }
    }

    /// Ikat prasyarat aksi katalog berisiko sebelum persetujuan
    /// diminta: jendela/tab aktif persis, identitas berkas rename,
    /// nama tangkapan layar bebas, alias sah dan bukan BLOCK.
    /// Yang disetujui adalah aksi persis yang terikat ini.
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
                validate_https_url(&found)
                    .map_err(|reason| format!("URL terbaca ditolak: {reason}"))?;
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
            (Classification::Blocked(reason), _) => Err(format!(
                "ekspansi alias ditolak karena mengembang ke BLOCK: {reason}"
            )),
            (_, Some(action)) => {
                if matches!(
                    action,
                    Action::Daily(
                        DailyAction::AliasCreate { .. }
                            | DailyAction::AliasRemove { .. }
                            | DailyAction::DryRun { .. }
                            | DailyAction::PrivacyOn
                            | DailyAction::PrivacyOff
                            | DailyAction::Memory(_)
                    )
                ) {
                    Err(
                        "ekspansi alias tidak boleh mengelola alias/dry-run/mode privasi/memori"
                            .to_string(),
                    )
                } else {
                    Ok(())
                }
            }
            (_, None) => Err("ekspansi alias tidak dikenali".to_string()),
        }
    }

    /// Jalankan perintah majemuk pemilik sesudah validasi semua
    /// langkah: BLOCK di mana pun membatalkan semuanya sebelum
    /// eksekusi apa pun; langkah berisiko berhenti minta izinnya
    /// sendiri dan sisanya terikat hash izin itu.
    fn handle_compound(
        &self,
        transcript: String,
        segments: Vec<String>,
        source: CommandSource,
        _gate: std::sync::MutexGuard<'_, ()>,
    ) -> Outcome {
        if segments.len() > 4 {
            self.audit_best_effort(
                "blocked",
                &format!("reason=majemuk_terlalu_banyak source={}", source.label()),
            );
            return Outcome::new(
                transcript,
                "BLOCK".to_string(),
                format!(
                    "Ditolak: perintah majemuk maks 4 langkah (ini {}); tidak ada yang dijalankan.",
                    segments.len()
                ),
                None,
            );
        }
        // Validasi semua langkah dulu, termasuk ekspansi alias
        // satu tingkat dan prasyarat berisiko yang bisa diperiksa
        // tanpa mengubah keadaan.
        for (index, segment) in segments.iter().enumerate() {
            let expanded = self.expand_alias_segment(segment);
            let classified = classify_command_with_context(
                &expanded,
                &self.app_names(),
                &self.allow_dir_names(),
                &BTreeMap::new(),
            );
            // Saklar privasi tidak bisa diubah lewat majemuk/alias:
            // hanya perintah pemilik langsung satu perintah utuh.
            if matches!(
                &classified.1,
                Some(Action::Daily(daily)) if daily.is_memory()
            ) {
                self.audit_best_effort(
                    "blocked",
                    &format!(
                        "reason=majemuk_memori source={} step={}",
                        source.label(),
                        index + 1
                    ),
                );
                return Outcome::new(
                    transcript,
                    "BLOCK".to_string(),
                    "Ditolak: memori hanya perintah pemilik langsung satu perintah utuh, \
                     bukan majemuk/alias; tidak ada langkah yang dijalankan."
                        .to_string(),
                    None,
                );
            }
            if matches!(
                &classified.1,
                Some(Action::Daily(daily)) if daily.is_privacy_toggle()
            ) {
                self.audit_best_effort(
                    "blocked",
                    &format!(
                        "reason=majemuk_privasi source={} step={}",
                        source.label(),
                        index + 1
                    ),
                );
                return Outcome::new(
                    transcript,
                    "BLOCK".to_string(),
                    "Ditolak: mode privasi hanya diubah perintah pemilik langsung, \
                     bukan majemuk/alias; tidak ada langkah yang dijalankan."
                        .to_string(),
                    None,
                );
            }
            match classified {
                (Classification::Blocked(reason), _) => {
                    self.audit_best_effort(
                        "blocked",
                        &format!(
                            "reason=majemuk_block source={} step={}",
                            source.label(),
                            index + 1
                        ),
                    );
                    return Outcome::new(
                        transcript,
                        "BLOCK".to_string(),
                        format!(
                            "Ditolak: langkah {} BLOCK ({reason}); tidak ada langkah yang dijalankan.",
                            index + 1
                        ),
                        None,
                    );
                }
                (Classification::Risky, Some(mut action)) => {
                    if let Err(reason) = self.check_action_prerequisite(&mut action, false) {
                        return Outcome::new(
                                transcript,
                                "BLOCK".to_string(),
                                format!(
                                    "Ditolak: langkah {} prasyarat gagal ({reason}); tidak ada langkah yang dijalankan.",
                                    index + 1
                                ),
                                None,
                            );
                    }
                }
                _ => {}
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
        let (messages, pending, failure) = self.run_compound_segments(&segments, source);
        let classification = if pending.is_some() {
            "BERISIKO"
        } else if failure.is_some() {
            "BLOCK"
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
        Outcome::new(transcript, classification.to_string(), message, pending)
    }

    fn expand_alias_segment(&self, segment: &str) -> String {
        self.aliases
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .get(&segment.trim().to_ascii_lowercase())
            .cloned()
            .unwrap_or_else(|| segment.to_string())
    }

    /// Jalankan segmen majemuk berurutan di dalam gerbang yang
    /// sudah dipegang pemanggil. Berhenti pada langkah berisiko
    /// pertama (sisanya disimpan terikat hash izinnya) atau pada
    /// kegagalan pertama. Mengembalikan (pesan langkah, izin
    /// menunggu, kegagalan).
    fn run_compound_segments(
        &self,
        segments: &[String],
        source: CommandSource,
    ) -> (Vec<String>, Option<PendingInfo>, Option<String>) {
        let mut messages = Vec::new();
        for (index, segment) in segments.iter().enumerate() {
            let expanded = self.expand_alias_segment(segment);
            let outcome = {
                let _guard = FlagGuard::set(&ALIAS_EXPANDED, expanded != *segment);
                self.handle_command_locked(&expanded, source, None, None, None, true)
            };
            if let Some(pending) = outcome.pending {
                let remaining: Vec<String> = segments[index + 1..].to_vec();
                if !remaining.is_empty() {
                    self.compound_pending
                        .lock()
                        .unwrap_or_else(|e| e.into_inner())
                        .insert(pending.hash.clone(), remaining);
                }
                messages.push(format!(
                    "Langkah {}/{} menunggu persetujuan: {}",
                    index + 1,
                    segments.len(),
                    pending.action_display
                ));
                return (messages, Some(pending), None);
            }
            if outcome.classification == "BLOCK" || outcome.message.starts_with("Gagal:") {
                return (
                    messages,
                    None,
                    Some(format!(
                        "Berhenti di langkah {}/{}: {} Langkah sebelumnya yang sudah jalan tidak digulung otomatis.",
                        index + 1,
                        segments.len(),
                        outcome.message
                    )),
                );
            }
            messages.push(format!(
                "Langkah {}/{}: {}",
                index + 1,
                segments.len(),
                outcome.message
            ));
        }
        (messages, None, None)
    }

    /// Ringkasan memori aman untuk panel HUD: hitungan saja.
    pub fn memory_panel_summary(&self) -> String {
        self.memory
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .panel_summary(now_unix())
    }

    /// Prasyarat tulis memori sebelum izin diminta: konflik,
    /// kunci belum ada, dan ambiguitas lapisan adalah klarifikasi
    /// di muka, bukan kegagalan sesudah Bos menyetujui.
    fn check_memory_prerequisite(&self, memory: &MemoryAction) -> Result<(), String> {
        let now = now_unix();
        let mut store = self.memory.lock().unwrap_or_else(|e| e.into_inner());
        match memory {
            MemoryAction::Remember { layer, key, .. } => {
                match store.recall(now, Some(*layer), key) {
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
                // Pakai jalur tulis yang sama untuk ambiguitas:
                // recall berlapisan tidak cukup, jadi periksa
                // keberadaan per lapisan di sini.
                let found: Vec<MemoryLayer> = match layer {
                    Some(layer) => {
                        if store
                            .recall(now, Some(*layer), key)
                            .map_err(|e| e.to_string())?
                            .is_some()
                        {
                            vec![*layer]
                        } else {
                            Vec::new()
                        }
                    }
                    None => MemoryLayer::ALL
                        .iter()
                        .copied()
                        .filter(|layer| matches!(store.recall(now, Some(*layer), key), Ok(Some(_))))
                        .collect(),
                };
                match found.len() {
                    1 => Ok(()),
                    0 => Err(format!(
                        "memori '{key}' belum ada; pakai 'ingat {key} adalah <nilai>' dulu"
                    )),
                    _ => Err(format!(
                        "memori '{key}' ada di beberapa lapisan ({}); sebutkan lapisannya",
                        found
                            .iter()
                            .map(|layer| layer.label())
                            .collect::<Vec<_>>()
                            .join(", ")
                    )),
                }
            }
            MemoryAction::Recall { .. }
            | MemoryAction::List { .. }
            | MemoryAction::Repair
            | MemoryAction::Wipe => Ok(()),
        }
    }

    /// Eksekusi aksi memori. Tulis hanya sampai sini sesudah izin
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
                    .recall(now, Some(*layer), key)
                    .ok()
                    .flatten()
                    .is_some_and(|entry| entry.value == outcome.entry.value);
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
                let outcome = store
                    .update(now, *layer, key, value, *ttl_secs)
                    .map_err(|e| e.to_string())?;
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
                    None => format!(
                        "Memori '{}' belum ada, Bos. Contoh: ingat {} adalah <nilai>.",
                        crate::memory::sanitize_memory_text(key),
                        crate::memory::sanitize_memory_text(key)
                    ),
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
                let verified = store
                    .recall(now, Some(removed.layer), key)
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
    /// (folder izin/aplikasi daftar izin bernama sama persis).
    fn resolve_memory_reference(
        &self,
        transcript: &str,
        effective: &str,
        request: &crate::memory::ReferenceRequest,
        source: CommandSource,
        loop_approved: Option<bool>,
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
                "BLOCK".to_string(),
                "Ditolak: alias memori bernilai kata kendali tidak dipakai; lupakan alias itu lalu ingat nama aplikasi/folder yang sebenarnya.".to_string(),
                None,
            )),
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
                                    "BLOCK".to_string(),
                                    format!(
                                        "Ditolak: folder '{}' ada di memori, tetapi memori bukan izin folder. \
                                         Folder itu belum diizinkan operator; jalankan serve dengan \
                                         --allow-dir <nama>={} lalu ingat alias foldernya ke nama itu.",
                                        crate::memory::sanitize_memory_text(&entry.key),
                                        crate::memory::sanitize_memory_text(&entry.value)
                                    ),
                                    None,
                                ));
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
                Some(self.handle_command_locked(
                    &canonical,
                    source,
                    loop_approved,
                    None,
                    gate,
                    true,
                ))
            }
            Ok(None) => {
                // Sah tanpa memori? Folder izin bernama persis atau
                // aplikasi daftar izin bernama persis tetap jalan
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
                         <nama-folder-izin>",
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
                         ingat browserku adalah <aplikasi-daftar-izin>",
                        crate::memory::sanitize_memory_text(&request.reference)
                    ),
                };
                Some(Outcome::new(
                    transcript.to_string(),
                    "BLOCK".to_string(),
                    format!("Ditolak: {hint}."),
                    None,
                ))
            }
            Err(reason) => Some(Outcome::new(
                transcript.to_string(),
                "BLOCK".to_string(),
                format!("Ditolak: {reason}."),
                None,
            )),
        }
    }

    /// Nilai alias folder hanya bisa dipakai bila menunjuk folder
    /// izin operator: nama folder izin persis, atau path yang sama
    /// persis dengan path folder izin ter-pin. Selain itu memori
    /// tidak menciptakan izin baca baru.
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
    /// sesudah persetujuan sekali pakai; aksi sepele langsung.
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
                validate_https_url(url)
                    .map_err(|reason| format!("URL terbaca ditolak: {reason}"))?;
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
                        Ok(match focused {
                            Some(window) if window.id == target.id => format!(
                                "Selesai: jendela {} diaktifkan. Terverifikasi: jendela itu berfokus.",
                                target.app
                            ),
                            _ => format!(
                                "Dijalankan tetapi tidak terverifikasi: mengaktifkan jendela {} (fokus tidak terbaca cocok).",
                                target.app
                            ),
                        })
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
                // sekarang, sesudah izin undo atas from/to persis.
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
                self.desktop.media_control(*action).map_err(|reason| {
                    format!("media {} tidak tercapai: {reason}", action.label())
                })?;
                let status = self.desktop.media_status().ok();
                let verified = matches!(
                    (action, status.as_deref()),
                    (MediaAction::Play | MediaAction::PlayPause, Some("Playing"))
                        | (MediaAction::Pause | MediaAction::PlayPause, Some("Paused"))
                );
                Ok(if verified {
                    format!(
                        "Selesai: media {}. Terverifikasi: status pemutar {}.",
                        action.label(),
                        status.unwrap_or_default()
                    )
                } else {
                    format!(
                        "Dijalankan tetapi tidak terverifikasi: media {} (status pemutar {}).",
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
            DailyAction::LockScreen => {
                self.desktop
                    .lock_screen()
                    .map_err(|reason| format!("kunci layar tidak tercapai: {reason}"))?;
                Ok(
                    "Dijalankan tetapi tidak terverifikasi: kunci layar diminta ke sistem (keadaan terkunci tidak bisa dibaca balik). SEMAR tidak mengetik sandi."
                        .to_string(),
                )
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
                        // Teruskan id terikat persetujuan persis;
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
                    ScreenshotScope::Full => "layar penuh",
                    ScreenshotScope::Window => "jendela aktif",
                    ScreenshotScope::Area { .. } => "area",
                };
                self.audit_best_effort("screenshot", &audit_screenshot_detail(path, Some(written)));
                Ok(format!(
                    "Selesai: tangkapan layar {scope_label} tersimpan di {} ({}x{}, {written} byte). Terverifikasi: berkas PNG terbaca.",
                    path.display(),
                    info.width,
                    info.height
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
            return Err(
                "jendela aktif berubah sejak persetujuan diminta; aksi dibatalkan".to_string(),
            );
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
                    "folder '{name}' belum diizinkan operator; jalankan serve dengan --allow-dir {name}=/path/absolut"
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
            (Classification::Blocked(reason), _) => {
                format!("Cek perintah (tidak dijalankan): BLOCK — {reason}")
            }
            (Classification::Trivial, Some(action)) => format!(
                "Cek perintah (tidak dijalankan): SEPELE — {}",
                action.display_exact()
            ),
            (Classification::Risky, Some(action)) => format!(
                "Cek perintah (tidak dijalankan): BERISIKO — {} (butuh persetujuan persis)",
                action.display_exact()
            ),
            // Majemuk tanpa aksi tunggal: kelas keseluruhannya
            // tetap dilaporkan, bukan "tidak dikenali".
            (Classification::Trivial, None) => {
                "Cek perintah (tidak dijalankan): SEPELE — perintah majemuk, semua langkah sepele"
                    .to_string()
            }
            (Classification::Risky, None) => {
                "Cek perintah (tidak dijalankan): BERISIKO — perintah majemuk, izin per langkah berisiko"
                    .to_string()
            }
        }
    }

    pub fn reject(&self, hash: &str) -> bool {
        let _gate = self.gate.lock().unwrap_or_else(|e| e.into_inner());
        self.reject_locked(hash)
    }

    /// Seperti `reject`, untuk pemanggil yang sudah memegang
    /// gerbang serial (`execute_step`).
    fn reject_locked(&self, hash: &str) -> bool {
        self.compound_pending
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .remove(hash);
        let removed = self.approvals.reject(hash);
        if removed {
            // Penolakan izin undo tidak menghilangkan kesempatan
            // undo selama receipt-nya masih segar; yang dibuang
            // hanya catatan persetujuan yang ditolak ini.
            self.pending_undo_approvals
                .lock()
                .unwrap_or_else(|e| e.into_inner())
                .retain(|entry| entry.hash != hash);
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
// berhenti, atau minta izin. Gagal verifikasi berarti retry
// terbatas (non-berisiko saja), lalu — hanya untuk langkah
// non-destruktif/eksternal dan bila hook replan terpasang — patch
// pengganti sufiks terbatas amplop kapabilitas rencana asli
// (maks 2 kali, semua langkah patch wajib izin baru), atau
// berhenti melapor.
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
/// persetujuan (jenis + semua bidang berawalan panjang, termasuk
/// identitas/bound/sidik jari) dengan nonce/kedaluwarsa tetap,
/// ditambah pembeda yang tidak masuk encoding kanonik (peran
/// lemah grounding mengubah skor resolusi elemen).
fn action_tuple_key(action: &Action) -> Vec<u8> {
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

/// Jenis yang mutlak tidak boleh datang dari patch, walau ada di
/// amplop: kendali darurat, klik koordinat, tangkap/salin layar,
/// alias, kunci layar, dry-run, hapus catatan, batal pengingat,
/// matikan jangan-ganggu, daftar alias. Unduh/jalankan bukan di
/// sini: keduanya berisiko berizin persis (keputusan pemilik).
pub fn replan_forbidden(action: &Action) -> bool {
    if let Action::Daily(daily) = action {
        if daily.blocked_from_ai() {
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
}

/// Patch usulan hook: perintah pengganti sufiks + waktu bridge
/// yang terpakai (mengonsumsi anggaran run).
#[derive(Debug, Clone)]
pub struct ReplanPatch {
    pub steps: Vec<String>,
    pub elapsed_ms: u64,
}

/// Hook refleksi replan. Implementasi nyata (mandor) memanggil
/// bridge di luar gerbang serial mesin; pengujian memakai
/// pencatat. Hook tidak pernah menyetujui langkahnya sendiri:
/// semua langkah patch tetap wajib izin pemilik sekali pakai.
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

/// Keadaan run yang terbawa saat rencana berhenti menunggu izin
/// pemilik lalu dilanjutkan sesudah izin itu diberikan. Berhenti
/// menunggu bukan run baru: taint dan anggaran yang sudah terpakai
/// tidak boleh hilang hanya karena persetujuan lewat kotak HUD.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct LoopCarry {
    pub tainted: bool,
    pub attempts: usize,
    pub risky_executed: usize,
    pub elapsed_ms: u64,
    /// Patch replan yang sudah terpakai dalam run ini (maks 2).
    pub replans: usize,
    /// Amplop kapabilitas rencana ASLI; patch kelanjutan sesudah
    /// persetujuan HUD tetap dibandingkan amplop ini.
    pub envelope: Option<PlanEnvelope>,
    /// Indeks langkah pertama segmen ini yang berasal dari patch
    /// (wajib izin baru alasan Replan). Direbase tiap segmen.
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
}

impl LoopCarry {
    /// Carry sesudah langkah yang menunggu izin benar-benar
    /// disetujui dan dijalankan: percobaan + berisiko terpakai,
    /// waktu eksekusi mengonsumsi anggaran, dan taint menempel
    /// bila langkahnya membaca konten tak tepercaya ATAU
    /// observasi sesudahnya membawa diff tak tepercaya.
    pub fn after_approved_step(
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
        carry
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ApprovalReason {
    Risky,
    Tainted,
    TargetChanged,
    /// Langkah patch replan: selalu izin baru sekali pakai,
    /// walau langkahnya sendiri sepele.
    Replan,
}

impl ApprovalReason {
    pub fn label(&self) -> &'static str {
        match self {
            ApprovalReason::Risky => "berisiko",
            ApprovalReason::Tainted => "taint_konten_tak_tepercaya",
            ApprovalReason::TargetChanged => "target_berubah",
            ApprovalReason::Replan => "patch_replan",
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
/// SEMAR sendiri; pengujian memakai pencatat. Driver tidak pernah
/// menerima observasi sebagai instruksi — hanya aksi yang sudah
/// divalidasi dan, bila wajib izin, sudah disetujui pemilik.
pub trait LoopDriver {
    /// Berhenti darurat sedang aktif? Dicek sebelum dan sesudah
    /// panggilan patch replan: patch tidak pernah diminta atau
    /// diterima melintasi berhenti darurat.
    fn is_stopped(&mut self) -> bool {
        false
    }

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
    /// Aksi persis yang disetujui dan dijalankan.
    pub action: Action,
    /// Observasi sesudah langkah itu (diff terstruktur).
    pub observation: Observation,
    /// Waktu eksekusi langkah itu; mengonsumsi anggaran run.
    pub duration_ms: u64,
}

impl LoopReport {
    /// Carry run ini apa adanya, untuk dilanjutkan sesudah berhenti.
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
        // Segmen kelanjutan mulai dari remaining_from: indeks
        // patch direbase ke segmen itu (langkah sisa yang berasal
        // dari patch tetap wajib izin Replan).
        carry.patch_from = carry
            .patch_from
            .map(|from| from.saturating_sub(self.remaining_from));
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
        // tetapi selalu lewat izin pemilik (kelas Partial).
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
    classify_action(action) == Classification::Risky || reads_untrusted_content(action)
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
/// persetujuan dan verifikasi sebelum eksekusi menilai kandidat
/// yang sama persis, bukan peran+nama yang dicari ulang. Dua
/// elemen bernama sama (beda warna/panel/posisi) tidak berbagi
/// persetujuan.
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
    let mut sink = LocalSink {
        receipts,
        context,
        next_receipt_id,
    };
    run_observed_loop_sink(
        task_id, commands, apps, budget, now_ms, driver, approver, &mut sink, carry, None,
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
    approver: &mut dyn FnMut(&ApprovalAsk) -> bool,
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
        task_id, commands, apps, budget, now_ms, driver, approver, &mut sink, carry, hook,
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
    approver: &mut dyn FnMut(&ApprovalAsk) -> bool,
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
        pending_ask: None,
        pending: None,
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
        events: Vec::new(),
        undo_actions: Vec::new(),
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
            let resolved_action = match driver.resolve_action(&command, action) {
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
            let mut baseline_target = driver.current_target(&command, action);
            let mut target_changed = prev_target
                .as_ref()
                .is_some_and(|prev| prev != &baseline_target);
            let mut approved = false;
            let mut changes = 0usize;
            loop {
                // Langkah patch selalu izin baru sekali pakai,
                // walau sepele dan run belum ter-taint sebelumnya.
                let needs_approval = risky || taint.is_tainted() || target_changed || is_patch_step;
                if !needs_approval {
                    break;
                }
                let reason = if is_patch_step {
                    ApprovalReason::Replan
                } else if target_changed {
                    ApprovalReason::TargetChanged
                } else if risky {
                    ApprovalReason::Risky
                } else {
                    ApprovalReason::Tainted
                };
                let summary = if is_patch_step {
                    format!(
                        "Langkah patch replan: usulan pengganti sesudah verifikasi gagal, \
                         di dalam amplop rencana asli dan sisa anggaran yang sama.\n{}",
                        approval_summary(action, target_changed)
                    )
                } else {
                    approval_summary(action, target_changed)
                };
                let ask = ApprovalAsk {
                    command: command.clone(),
                    action: action.clone(),
                    reason,
                    summary,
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
                let current_target = driver.current_target(&command, action);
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

            let outcome = driver.execute_step(&command, action, approved, &baseline_target);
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
                    // Refleksi replan terbatas: hanya sesudah retry
                    // deterministik habis, hanya langkah yang
                    // benar-benar jalan (Executed) tetapi gagal
                    // verifikasi, bukan destruktif/eksternal, maks
                    // 2 patch per run, sisa anggaran cukup, dan
                    // tidak berhenti darurat. Unverifiable, timeout,
                    // Blocked, gagal eksekusi, dan resolve gagal
                    // tidak pernah sampai cabang ini.
                    let suffix_len = commands.len() - index;
                    let suffix_risky = actions[index..].iter().filter(|a| step_is_risky(a)).count();
                    let remaining_attempts = budget.max_steps.saturating_sub(report.attempts);
                    let remaining_risky = budget.max_risky.saturating_sub(report.risky_executed);
                    let remaining_ms = budget.total_timeout_ms.saturating_sub(report.elapsed_ms);
                    let can_replan = hook.is_some()
                        && !is_destructive_or_external(action)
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
                            jenis_kegagalan: "verifikasi_gagal",
                            diff_kinds: replan_diff_kinds(&outcome.observation),
                            failed_kind: action.kind(),
                            suffix_kinds: actions[index..].iter().map(|a| a.kind()).collect(),
                            envelope_kinds: envelope.kinds.iter().copied().collect(),
                            sisa_langkah: suffix_len.min(remaining_attempts),
                            sisa_berisiko: suffix_risky.min(remaining_risky),
                            sisa_waktu_ms: remaining_ms,
                            plan_hash: envelope.plan_hash.clone(),
                            replans_done: report.replans,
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
                                    "langkah {} ({}) gagal verifikasi: {detail}; patch replan tidak didapat ({}), berhenti tanpa langkah pengganti, receipt #{receipt_id}",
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
                                report.elapsed_ms =
                                    report.elapsed_ms.saturating_add(patch.elapsed_ms);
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
                                match validate_patch(
                                    &patch.steps,
                                    apps,
                                    &envelope,
                                    suffix_len.min(remaining_attempts),
                                    suffix_risky.min(remaining_risky),
                                ) {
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
                                        // Patch memaksa taint: semua
                                        // langkah patch wajib izin baru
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
                                        break; // lanjut ke langkah patch pertama
                                    }
                                }
                            }
                        }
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
        index += 1;
    }
    if report.halted_reason.is_none() && report.pending_ask.is_none() {
        report.completed = true;
    }
    Ok(report)
}

/// Validasi patch replan utuh sebelum satu langkahnya jalan:
/// panjang <= sufiks dan sisa percobaan, berisiko <= sufiks dan
/// sisa berisiko, tiap langkah terurai, bukan BLOCK, bukan jenis
/// terlarang mutlak, dan subset persis amplop rencana asli.
/// Satu langkah tidak sah menolak seluruh patch.
pub fn validate_patch(
    steps: &[String],
    apps: &BTreeSet<String>,
    envelope: &PlanEnvelope,
    max_len: usize,
    max_risky: usize,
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
        if matches!(classify_action(&action), Classification::Blocked(_)) {
            return Err(format!("langkah patch {} adalah BLOCK", i + 1));
        }
        if replan_forbidden(&action) {
            return Err(format!(
                "langkah patch {} memakai jenis terlarang {}",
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
/// epoch yang sama yang bisa dibatalkan; keadaan berubah atau
/// tidak terverifikasi, ada aksi lebih baru, atau kelas sebagian
/// (Partial) selalu lewat izin pemilik, bukan eksekusi langsung.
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
    // hidup lagi lewat jalur izin menimpa keadaan baru.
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
        // Ada aksi lebih baru di atasnya: undo akan menimpa keadaan
        // yang lebih baru, wajib izin pemilik.
        return UndoDecision::NeedsApproval {
            receipt_id,
            inverse: entry.inverse.clone(),
            reason: "Ada aksi yang lebih baru sesudah aksi itu; membatalkannya bisa menimpa keadaan sekarang.".to_string(),
        };
    }
    if compare_snapshot(entry.snapshot.as_deref(), current_snapshot) != SnapshotCompare::Same {
        return UndoDecision::NeedsApproval {
            receipt_id,
            inverse: entry.inverse.clone(),
            reason: "Keadaan sudah berubah atau tidak terverifikasi sejak aksi itu; membatalkannya bisa menimpa keadaan sekarang.".to_string(),
        };
    }
    if referenced.reversibility == Reversibility::Partial {
        // Sebagian reversibel (mis. buka aplikasi -> tutup):
        // kebalikannya ada, tetapi selalu lewat izin pemilik.
        return UndoDecision::NeedsApproval {
            receipt_id,
            inverse: entry.inverse.clone(),
            reason:
                "Membatalkan aksi ini sebagian reversibel dan butuh izin Bos atas aksi persisnya."
                    .to_string(),
        };
    }
    if !referenced.is_undoable() {
        return UndoDecision::NotReversible(
            "Aksi terakhir tidak terdaftar reversibel, jadi tidak bisa dibatalkan otomatis."
                .to_string(),
        );
    }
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
                // Fokus kebalikan hanya ke aplikasi daftar izin:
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
        if flag_get(&SUPPRESS_UNDO_ENTRY)
            || matches!(&action, Action::Daily(daily) if daily.is_privacy_toggle() || daily.is_memory_write())
        {
            // Eksekusi undo, saklar privasi, dan tulis memori tidak
            // menjadi rujukan ulangi: follow-up tidak mengubah
            // saklar dan tidak menulis memori tetap.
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
            None,
        )
    }

    /// Seperti `run_plan_observed_with_carry`, dengan hook
    /// refleksi replan. Panggilan hook terjadi di luar gerbang
    /// serial mesin (loop rencana tidak memegangnya).
    pub fn run_plan_observed_replan(
        &self,
        task_id: &str,
        commands: &[String],
        carry: LoopCarry,
        approver: &mut dyn FnMut(&ApprovalAsk) -> bool,
        hook: Option<&dyn ReplanHook>,
    ) -> Result<LoopReport, String> {
        self.run_plan_observed_inner(
            task_id,
            commands,
            LoopBudget::hard(),
            now_ms(),
            approver,
            carry,
            hook,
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
        approver: &mut dyn FnMut(&ApprovalAsk) -> bool,
        carry: LoopCarry,
        hook: Option<&dyn ReplanHook>,
    ) -> Result<LoopReport, String> {
        if self.is_stopped() {
            return Err(
                "SEMAR sedang berhenti darurat; rencana tidak dijalankan sampai reset".to_string(),
            );
        }
        let carry_attempts = carry.attempts;
        let epoch_awal = self.stop_epoch();
        let base_seq = *self.commit_seq.lock().unwrap_or_else(|e| e.into_inner());
        // Pencatatan otomatis dimatikan hanya di thread rencana ini;
        // callback persetujuan pemilik berjalan dengan flag bersih
        // supaya perintah pemilik yang menyela tetap tercatat.
        let result = {
            let _suppress = FlagGuard::set(&SUPPRESS_RECEIPT, true);
            let _info = FlagGuard::set(&CANDIDATE_INFO_ONLY, true);
            let mut driver = EngineLoopDriver { engine: self };
            let mut sink = EngineSink {
                engine: self,
                base_seq,
                epoch: epoch_awal,
            };
            let mut approver_bersih = |ask: &ApprovalAsk| {
                let _s = FlagGuard::set(&SUPPRESS_RECEIPT, false);
                let _i = FlagGuard::set(&CANDIDATE_INFO_ONLY, false);
                approver(ask)
            };
            run_observed_loop_sink(
                task_id,
                commands,
                &self.app_names(),
                budget,
                at_ms,
                &mut driver,
                &mut approver_bersih,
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
        for event in &report.events {
            self.audit_best_effort("loop", event);
        }
        self.audit_mandor_plan(commands.len(), report.steps.len(), !report.completed);
        // Izin yang belum diberikan didaftarkan supaya Bos bisa
        // menyetujui aksi persis itu dari kotak persetujuan biasa.
        // Sisa rencana tidak ikut jalan sesudahnya.
        if let Some(ask) = &report.pending_ask {
            // Berhenti/reset selama rencana membatalkan izin yang
            // belum diberikan; jangan daftarkan lagi sesudahnya.
            if self.stop_epoch() == epoch_awal && !self.is_stopped() {
                if let Ok((hash, expiry)) = self
                    .approvals
                    .request_loop_approval(ask.action.clone(), now_unix())
                {
                    *self
                        .last_pending_summary
                        .lock()
                        .unwrap_or_else(|e| e.into_inner()) = Some(format!(
                        "langkah rencana {} pada {}",
                        ask.action.kind(),
                        target_label(&ask.action)
                    ));
                    report.pending = Some(PendingInfo {
                        hash,
                        expiry_unix: expiry,
                        action_display: ask.summary.clone(),
                    });
                }
            }
        }
        Ok(report)
    }

    /// Catat rencana utuh sebagai rujukan "ulangi" (kelanjutan
    /// segmen sesudah persetujuan tidak menimpanya dengan sisa saja).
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

    /// Setujui langkah rencana yang menunggu izin, lalu verifikasi
    /// invariantnya dan catat receipt-nya seperti langkah loop
    /// lain. Sisa rencana hanya boleh lanjut bila vonisnya
    /// terverifikasi; pemanggil yang memutuskan itu dari hasil ini.
    pub fn approve_for_plan(&self, hash: &str, task_id: &str) -> Result<ApprovedPlanStep, String> {
        // Gerbang serial dipegang melintasi seluruh urutan
        // peek -> observasi sebelum -> persetujuan -> eksekusi ->
        // observasi sesudah -> receipt/undo/konteks.
        let _gate = self.gate.lock().unwrap_or_else(|e| e.into_inner());
        let action = self
            .approvals
            .peek_action(hash)
            .ok_or("persetujuan tidak ditemukan (sudah dipakai, dicabut, atau tidak pernah ada)")?;
        let before = self.capture_state(&action);
        let started = std::time::Instant::now();
        let result = {
            let _suppress = FlagGuard::set(&SUPPRESS_RECEIPT, true);
            let _info = FlagGuard::set(&CANDIDATE_INFO_ONLY, true);
            self.approve_locked_source(hash, ApprovalSource::HumanText)
        };
        let (message, _pending) = result?;
        let duration_ms = started.elapsed().as_millis() as u64;
        let after = self.capture_state(&action);
        let observation = EngineLoopDriver { engine: self }.observation(&action, &before, &after);
        let verification = verify_step_invariant(&action, &before, &after);
        let at_ms = now_ms();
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
        let inverse = inverse_action(&action, &before).and_then(|inverse| match inverse {
            Action::FocusApp { name } => {
                let lowered = name.to_ascii_lowercase();
                self.apps
                    .contains_key(&lowered)
                    .then_some(Action::FocusApp { name: lowered })
            }
            other => Some(other),
        });
        let reversibility =
            if inverse.is_some() && reversibility_of(&action) == Reversibility::Reversible {
                Reversibility::Reversible
            } else {
                reversibility_of(&action)
            };
        let undo_hint = inverse
            .as_ref()
            .map(|inv| format!("jalankan kebalikannya: {}", inv.kind()));
        let after_hash = self.combined_snapshot_hash(&after);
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
            let undo_snapshot = match inverse {
                Action::Volume { .. }
                | Action::FocusApp { .. }
                | Action::OpenApp { .. }
                | Action::CloseApp { .. } => snapshot_hash(&after),
                _ => after_hash.clone(),
            };
            let mut undo = self.undo_actions.lock().unwrap_or_else(|e| e.into_inner());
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
        // Konteks sesudah langkah yang disetujui pemilik utuh:
        // tugas, rujukan aksi, kandidat daftar (bila langkahnya
        // daftar/baca), receipt, dan snapshot.
        let seq = self.next_commit_seq();
        {
            let mut context = self.context.lock().unwrap_or_else(|e| e.into_inner());
            if context.epoch != epoch {
                context.clear_to_epoch(epoch);
            }
            context.commit_seq = seq;
            context.last_task = Some(format!("rencana langkah {}", action.kind()));
            apply_action_refs(&mut context, &action, &after, at_ms);
            if element_candidate_from_action(&action).is_some() {
                preserve_element_context(&mut context, &action, &after, at_ms);
            } else if !matches!(
                action,
                Action::Read { .. }
                    | Action::List
                    | Action::ListWindows
                    | Action::ListElements
                    | Action::ActiveWindow
            ) {
                context.clear_candidates();
                context.selected = None;
            }
            context.last_receipt_id = Some(receipt_id);
            context.set_snapshot(after_hash, at_ms);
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
            action,
            observation,
            duration_ms,
        })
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
                None,
            );
        };
        if self.is_stopped() {
            self.audit_best_effort("blocked_stopped", "kind=follow_up");
            return Outcome::new(
                transcript,
                "BLOCK".to_string(),
                "SEMAR sedang berhenti darurat. Reset dulu untuk mengaktifkan lagi.".to_string(),
                None,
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
            FollowUpPhrase::BlockedRef => {
                self.audit_best_effort(
                    "blocked",
                    &format!("source={} kind=follow_up_blocked_ref", source.label()),
                );
                Outcome::new(
                    transcript,
                    "BLOCK".to_string(),
                    "Ditolak: hapus, terminal, kata sandi, uang, dan URL lokal selalu ditolak, termasuk lewat kata ganti.".to_string(),
                    None,
                )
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
        Outcome::new(transcript, "SEPELE".to_string(), message, None)
    }

    fn expired_outcome(&self, transcript: String) -> Outcome {
        self.audit_best_effort("follow_up_expired", "");
        Outcome::new(
            transcript,
            "SEPELE".to_string(),
            "Konteks tugas terakhir sudah kedaluwarsa. Sebutkan lagi tugasnya secara lengkap, Bos."
                .to_string(),
            None,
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
                    "Sudah ditanyakan dua kali dan masih belum jelas, Bos. Sebutkan perintahnya secara lengkap, misalnya nama aplikasinya atau berkasnya.".to_string(),
                    None,
                )
            }
        }
    }

    /// Jalankan aksi hasil resolusi follow-up lewat jalur perintah
    /// biasa yang sama persis: klasifikasi, policy, izin sekali
    /// pakai terikat aksi persis, audit, dan receipt. Follow-up
    /// tidak pernah memperluas izin.
    fn run_follow_up_action(
        &self,
        transcript: String,
        action: Action,
        source: CommandSource,
        gate: &mut Option<std::sync::MutexGuard<'_, ()>>,
    ) -> Outcome {
        let gate = gate.take().expect("gerbang follow-up masih dipegang");
        self.handle_command_locked(&transcript, source, None, Some(action), Some(gate), true)
    }

    fn continue_status(&self, transcript: String) -> Outcome {
        let pending = self.pending_count();
        if pending > 0 {
            let summary = self
                .last_pending_summary
                .lock()
                .unwrap_or_else(|e| e.into_inner())
                .clone()
                .unwrap_or_else(|| "aksi berisiko".to_string());
            self.clarify_outcome(
                transcript,
                format!(
                    "Masih menunggu izin Bos untuk {summary} di kotak persetujuan. 'Lanjutkan' tidak menyetujui apa pun; periksa aksi persisnya di kotak izin, lalu setujui atau batalkan di sana."
                ),
            )
        } else {
            self.clarify_outcome(
                transcript,
                "Tidak ada rencana yang menunggu izin atau kelanjutan, Bos. Mau mengerjakan apa?"
                    .to_string(),
            )
        }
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
                            " Berkas di folder izin hanya-baca: isinya tidak dibaca SEMAR."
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
                    format!("Yang itu: {}.{}", candidate.display_label(), hint),
                    None,
                );
            }
            CandidateIntent::Focus => match &candidate.app {
                Some(app) if self.apps.contains_key(app) => {
                    Action::FocusApp { name: app.clone() }
                }
                _ => {
                    return self.clarify_outcome(
                        transcript,
                        "Aplikasi itu tidak ada di daftar izin, jadi tidak bisa difokuskan dari sini, Bos. Yang mana maksudnya?".to_string(),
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
                        "Aplikasi itu tidak ada di daftar izin, jadi tidak bisa dibuka dari sini, Bos. Yang mana maksudnya?".to_string(),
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
                        "Aplikasi itu tidak ada di daftar izin, jadi tidak bisa ditutup dari sini, Bos. Yang mana maksudnya?".to_string(),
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
        // Kandidat ter-taint: aksi sepele hasil pilihan pun wajib
        // izin sekali pakai (suara Bos tetap mutlak; yang berisiko
        // sudah lewat izin jalurnya sendiri).
        if candidate.tainted
            && classify_action(&action) != Classification::Risky
            && source != CommandSource::Voice
        {
            return self.request_approval_outcome(
                transcript,
                &action,
                "Pilihan itu berasal dari konten tak tepercaya; menjalankannya butuh izin atas aksi persisnya.",
            );
        }
        let preserve = matches!(intent, CandidateIntent::Focus | CandidateIntent::Read);
        let outcome = {
            let _guard = FlagGuard::set(&PRESERVE_CANDIDATES, preserve);
            self.run_follow_up_action(transcript, action, source, gate)
        };
        if preserve && !outcome.failed && outcome.pending.is_none() {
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
        // Nama elemen berbahaya/konfirmasi generik tetap BLOCK,
        // sama seperti perintah aktifkan langsung.
        if crate::desktop_state::dangerous_element_name(&identity.name).is_some()
            || crate::desktop_state::generic_confirmation_name(&identity.name).is_some()
        {
            self.audit_best_effort("blocked", "kind=follow_up_activate_dangerous");
            return Outcome::new(
                transcript,
                "BLOCK".to_string(),
                "Ditolak: elemen itu berbahaya atau konfirmasi generik; selalu ditolak."
                    .to_string(),
                None,
            );
        }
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
        if crate::desktop_state::dangerous_element_name(&identity.name).is_some() {
            self.audit_best_effort("blocked", "kind=follow_up_type_dangerous");
            return Outcome::new(
                transcript,
                "BLOCK".to_string(),
                "Ditolak: kolom itu berbahaya; selalu ditolak.".to_string(),
                None,
            );
        }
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
        // maksud aktivasi (tunggal jalan berizin, ambigu klarifikasi).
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
            return Outcome::new(
                transcript,
                "BLOCK".to_string(),
                "Ditolak: aplikasi itu tidak ada di daftar izin.".to_string(),
                None,
            );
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
            return Outcome::new(
                transcript,
                "BLOCK".to_string(),
                "Ditolak: aplikasi itu tidak ada di daftar izin.".to_string(),
                None,
            );
        }
        // Tutup aplikasi berisiko: teks meminta izin sekali pakai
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
        if let Some(delta) = delta {
            if !(1..=50).contains(&delta) {
                return Outcome::new(
                    transcript,
                    "BLOCK".to_string(),
                    "Ditolak: penyesuaian volume harus 1 sampai 50 persen.".to_string(),
                    None,
                );
            }
        }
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
                None,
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
            None,
        )
    }

    /// "lakukan hal yang sama untuk <path>": pembuatan berkas
    /// terakhir diulangi ke target baru, tetap berisiko dan wajib
    /// izin baru atas aksi persisnya (suara Bos jalan).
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
                    "BLOCK".to_string(),
                    format!("Ditolak: {reason}"),
                    None,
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
                // Langkah berisiko/ter-taint meminta izin baru dan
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
                // Ulangi tidak mewariskan izin: langkah berisiko/
                // ter-taint berhenti lagi menunggu izin baru.
                // Gerbang dilepas; langkah rencana bergerbang sendiri.
                drop(gate.take());
                // Ulangi rencana ter-taint mulai ter-taint.
                let carry = LoopCarry {
                    tainted: repeat_tainted,
                    ..LoopCarry::default()
                };
                match self.run_plan_observed_with_carry("ulangi", &commands, carry, &mut |_| false)
                {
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
            RepeatKind::Single(mut action) => {
                if matches!(&action, Action::Daily(daily) if daily.is_privacy_toggle() || daily.is_memory_write())
                {
                    return Outcome::new(
                        transcript,
                        "BLOCK".to_string(),
                        "Ditolak: mode privasi dan tulis memori hanya perintah pemilik \
                         langsung, bukan ulangi/follow-up."
                            .to_string(),
                        None,
                    );
                }
                // Sidik jari grounding aksi asal adalah keadaan
                // pra-aksi (fokus berubah oleh aktivasi itu
                // sendiri). Ulangi meminta izin BARU dan sidik
                // jarinya hanya disegarkan untuk perubahan fokus
                // itu; warna/panel/jendela/keadaan lain yang
                // berubah mempertahankan sidik lama dan prasyarat
                // gagal tertutup. Izin lama tidak pernah dipakai,
                // dan izin baru tidak mengesahkan elemen berubah
                // yang warna/panelnya tidak tampil di layar izin.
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
                // Aksi berisiko meminta izin baru (itu sendiri
                // pengaman keadaan berubah); volume dibaca langsung.
                // Aksi sepele lain hanya diulangi bila keadaan yang
                // menjadi dasarnya masih sama dan terverifikasi.
                if classify_action(&action) != Classification::Risky
                    && !matches!(action, Action::Volume { .. })
                {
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
                // Aksi asal ter-taint: ulangi sepele pun izin baru
                // (suara Bos tetap mutlak).
                if repeat_tainted
                    && classify_action(&action) != Classification::Risky
                    && source != CommandSource::Voice
                {
                    return self.request_approval_outcome(
                        transcript,
                        &action,
                        "Aksi terakhir membaca konten tak tepercaya; mengulanginya butuh izin baru atas aksi persisnya.",
                    );
                }
                self.run_follow_up_action(transcript, action, source, gate)
            }
        }
    }

    /// Minta izin sekali pakai atas aksi persis hasil follow-up
    /// yang kelasnya sendiri sepele tetapi konteksnya berisiko
    /// (undo menimpa keadaan baru). Audit gagal membatalkan izin.
    fn request_approval_outcome(&self, transcript: String, action: &Action, note: &str) -> Outcome {
        match self
            .approvals
            .request_loop_approval(action.clone(), now_unix())
        {
            Ok((hash, expiry)) => {
                if let Err(reason) = self.audit(
                    "approval_requested",
                    &format!("kind={} source=follow_up", action.kind()),
                ) {
                    self.approvals.reject(&hash);
                    return Outcome::new(
                        transcript,
                        "BLOCK".to_string(),
                        format!("Ditolak: {reason}"),
                        None,
                    );
                }
                *self
                    .last_pending_summary
                    .lock()
                    .unwrap_or_else(|e| e.into_inner()) = Some(format!(
                    "aksi {} pada {}",
                    action.kind(),
                    target_label(action)
                ));
                Outcome::new(
                    transcript,
                    "BERISIKO".to_string(),
                    format!("{note}\n{}", approval_summary(action, false)),
                    Some(PendingInfo {
                        hash,
                        expiry_unix: expiry,
                        action_display: approval_summary(action, false),
                    }),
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

    fn undo_last(
        &self,
        transcript: String,
        source: CommandSource,
        gate: &mut Option<std::sync::MutexGuard<'_, ()>>,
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
                Outcome::new(transcript, "SEPELE".to_string(), reason, None)
            }
            UndoDecision::Expired => {
                self.audit_best_effort("undo_rejected", "reason=expired");
                self.expired_outcome(transcript)
            }
            UndoDecision::NeedsApproval {
                receipt_id,
                inverse,
                reason,
            } => {
                // Permintaan undo yang sama selagi izinnya masih
                // menggantung mengembalikan izin yang sama persis,
                // bukan menerbitkan hash kedua yang juga bisa jalan.
                if source != CommandSource::Voice {
                    if let Some(existing) = self.existing_undo_approval(receipt_id, &inverse) {
                        *self
                            .last_pending_summary
                            .lock()
                            .unwrap_or_else(|e| e.into_inner()) =
                            Some(format!("pembatalan receipt #{receipt_id}: {reason}"));
                        return Outcome::new(
                            transcript,
                            "BERISIKO".to_string(),
                            format!("{reason}\n{}", existing.action_display),
                            Some(PendingInfo {
                                hash: existing.hash,
                                expiry_unix: existing.expiry_unix,
                                action_display: existing.action_display,
                            }),
                        );
                    }
                }
                // Rujukan undo tidak dibuang sebelum izin diputuskan:
                // penolakan mempertahankan kesempatan undo.
                let outcome = {
                    let _guard = FlagGuard::set(&SUPPRESS_UNDO_ENTRY, true);
                    if source == CommandSource::Voice {
                        // Suara Bos mutlak: kebalikannya jalan.
                        self.run_follow_up_action(transcript, inverse, source, gate)
                    } else {
                        // Izin wajib walau kebalikannya sendiri
                        // sepele: yang berisiko adalah menimpa
                        // keadaan yang lebih baru.
                        self.request_approval_outcome(transcript, &inverse, &reason)
                    }
                };
                if let Some(pending) = &outcome.pending {
                    self.pending_undo_approvals
                        .lock()
                        .unwrap_or_else(|e| e.into_inner())
                        .push(PendingUndoApproval {
                            hash: pending.hash.clone(),
                            receipt_id,
                            expiry_unix: pending.expiry_unix,
                            action_display: pending.action_display.clone(),
                        });
                    *self
                        .last_pending_summary
                        .lock()
                        .unwrap_or_else(|e| e.into_inner()) =
                        Some(format!("pembatalan receipt #{receipt_id}: {reason}"));
                    Outcome::new(
                        outcome.transcript,
                        outcome.classification,
                        format!("{reason}\n{}", outcome.message),
                        outcome.pending,
                    )
                } else if outcome.classification == "BLOCK" {
                    outcome
                } else {
                    // Suara Bos: kebalikannya sudah jalan.
                    self.forget_undo(receipt_id);
                    *self.last_repeat.lock().unwrap_or_else(|e| e.into_inner()) = None;
                    self.audit_best_effort("undo", &format!("receipt={receipt_id} approved=voice"));
                    outcome
                }
            }
            UndoDecision::Execute {
                receipt_id,
                inverse,
            } => {
                // Keputusan dan eksekusi di dalam gerbang serial
                // yang sama; keadaan sesudahnya diverifikasi dan
                // receipt undo dicatat tanpa menciptakan redo.
                let before = self.capture_state(&inverse);
                let message = {
                    let _suppress = FlagGuard::set(&SUPPRESS_RECEIPT, true);
                    let _undo = FlagGuard::set(&SUPPRESS_UNDO_ENTRY, true);
                    self.execute_trivial_inner(&inverse)
                };
                if message.starts_with("Gagal:") {
                    return Outcome::new(transcript, "SEPELE".to_string(), message, None);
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
                        None,
                    )
                } else {
                    Outcome::new(
                        transcript,
                        "SEPELE".to_string(),
                        format!(
                            "Pembatalan dijalankan tetapi tidak terverifikasi (receipt #{receipt_id}); belum tentu terbatalkan. {message}"
                        ),
                        None,
                    )
                }
            }
        }
    }

    /// Izin undo yang masih hidup untuk receipt ini, bila ada.
    /// Entri basi (hash sudah dipakai/ditolak/kedaluwarsa atau
    /// aksinya tidak sama) dibuang dan dianggap tidak ada.
    fn existing_undo_approval(
        &self,
        receipt_id: u64,
        inverse: &Action,
    ) -> Option<PendingUndoApproval> {
        let mut pending = self
            .pending_undo_approvals
            .lock()
            .unwrap_or_else(|e| e.into_inner());
        let index = pending
            .iter()
            .position(|entry| entry.receipt_id == receipt_id)?;
        let entry = pending[index].clone();
        let alive = entry.expiry_unix >= now_unix()
            && self.approvals.peek_action(&entry.hash).as_ref() == Some(inverse);
        if alive {
            Some(entry)
        } else {
            pending.remove(index);
            self.approvals.reject(&entry.hash);
            None
        }
    }

    /// Buang rujukan undo satu receipt. Receipt-nya tetap di
    /// tumpukan sebagai bukti; yang hilang hanya kebalikannya.
    fn forget_undo(&self, receipt_id: u64) {
        self.undo_actions
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .retain(|entry| entry.receipt_id != receipt_id);
        // Memakai satu izin undo mencabut hash lain untuk receipt
        // yang sama: kebalikannya tidak bisa jalan dua kali.
        let others: Vec<PendingUndoApproval> = {
            let mut pending = self
                .pending_undo_approvals
                .lock()
                .unwrap_or_else(|e| e.into_inner());
            let mut drained = Vec::new();
            pending.retain(|entry| {
                if entry.receipt_id == receipt_id {
                    drained.push(entry.clone());
                    false
                } else {
                    true
                }
            });
            drained
        };
        for entry in others {
            self.approvals.reject(&entry.hash);
        }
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
/// jari kandidat grounding yang disetujui. Berubah salah satu
/// berarti target berubah dan izin lama gugur.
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
        // langkah sebelum izin diminta (fail-closed).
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
        // Grounding deskriptif diubah menjadi elemen persis dulu;
        // ambigu/tidak ketemu/terlarang menghentikan langkah.
        let grounded_action;
        let action = if matches!(action, Action::GroundElement { .. }) {
            match self.engine.resolve_grounding_transform(action) {
                Ok(resolved) => {
                    grounded_action = resolved;
                    &grounded_action
                }
                Err(reason) => {
                    return StepOutcome {
                        status: StepStatus::Blocked,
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
        // Verifikasi elemen persis yang disetujui sebelum jalan,
        // di bawah gerbang serial, dan cocokkan dengan sidik
        // target yang dilihat saat izin diminta. Langkah yang
        // sudah terikat identitas+sidik jari grounding TIDAK
        // dicari ulang dari peran+nama: dua elemen bernama sama
        // tidak ambigu di sini dan tidak bisa tertukar. Elemen
        // yang berganti/basi/ambigu di antara izin dan eksekusi
        // tidak pernah dijalankan dengan izin lama.
        let mut resolved = action.clone();
        let bound = bound_element_of(&resolved);
        // Aksi katalog diikat ulang di sini; sidik terikatnya
        // harus sama dengan yang dilihat saat izin diminta.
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
                        status: StepStatus::Blocked,
                        message:
                            "target elemen berubah dari yang disetujui; langkah tidak dijalankan"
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
                        status: StepStatus::Blocked,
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
                status: StepStatus::Blocked,
                message: "target berubah dari yang disetujui; langkah tidak dijalankan".to_string(),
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
            120,
        )
        .unwrap();
        let out = engine.handle_command("timer 1 jam uji bangun");
        let pending = out.pending.expect("izin timer");
        engine.approve(&pending.hash).unwrap();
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
            120,
        )
        .unwrap();
        for label in ["uji satu", "uji dua"] {
            let out = engine.handle_command(&format!("timer 1 jam {label}"));
            let pending = out.pending.expect("izin timer");
            engine.approve(&pending.hash).unwrap();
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
            120,
        )
        .unwrap();
        let out = engine.handle_command("timer 1 jam uji gagal simpan");
        let pending = out.pending.expect("izin timer");
        engine.approve(&pending.hash).unwrap();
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
}
