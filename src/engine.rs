//! Mesin SEMAR: menjalankan aksi sepele langsung, menahan aksi berisiko
//! sampai ada persetujuan eksplisit, dan menolak sisanya.

use std::collections::{BTreeMap, BTreeSet};
use std::fs::OpenOptions;
use std::io::Write;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::Mutex;
use std::time::{SystemTime, UNIX_EPOCH};

use crate::approval::{ApprovalStore, DEFAULT_TTL_SECS};
use crate::command::{
    classify_action, parse_command, url_host, url_resolves_locally, Action, Classification,
};
use crate::desktop::{Desktop, SystemDesktop};
use crate::desktop_state::{
    re_resolve_element, resolve_element, validate_png, ElementIntent, ElementRole,
    MAX_SCREENSHOT_BYTES,
};
use crate::sandbox::Sandbox;
use crate::tray::{tray_summary, TrayState};
use crate::verify::{
    check_freshness, verify_activate, verify_close, verify_focus, verify_screenshot, verify_typed,
    verify_volume, with_freshness, Verification,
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
];

/// Ekstensi skrip: berkas seperti ini tidak pernah aplikasi izin,
/// apa pun nama depannya.
const SCRIPT_EXTENSIONS: &[&str] = &[
    "bat", "cmd", "ps1", "vbs", "vbe", "js", "jse", "wsf", "wsh", "sh", "bash", "zsh", "fish",
    "py", "pl", "rb", "php", "lua", "jar", "msi", "scr", "com", "hta",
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
    let mut stem = lower.as_str();
    for suffix in [".exe", ".app", ".bin"] {
        if let Some(stripped) = stem.strip_suffix(suffix) {
            stem = stripped;
        }
    }
    // Emulator terminal yang belum terdaftar: "deepin-terminal", "mlterm".
    if stem.contains("terminal") || stem.ends_with("term") {
        return true;
    }
    INTERPRETERS.iter().any(|interp| {
        stem == *interp
            || stem
                .strip_prefix(interp)
                .map(|rest| {
                    !rest.is_empty() && rest.chars().all(|c| c.is_ascii_digit() || c == '.')
                })
                .unwrap_or(false)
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
    /// Ringkasan aman untuk dibacakan keras-keras oleh HUD/TTS.
    pub speak: String,
    pub pending: Option<PendingInfo>,
}

impl Outcome {
    fn new(
        transcript: String,
        classification: String,
        message: String,
        pending: Option<PendingInfo>,
    ) -> Self {
        let speak = spoken_summary(&classification, &message, pending.is_some());
        Self {
            transcript,
            classification,
            message,
            speak,
            pending,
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
fn sanitize_line(text: &str) -> String {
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

pub struct Engine {
    sandbox: Sandbox,
    apps: BTreeMap<String, AllowApp>,
    /// Target asli tiap aplikasi saat start; symlink yang ditukar ditolak.
    pinned: BTreeMap<String, PathBuf>,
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
}

/// Berkas profil sidik suara di sandbox (privat, bukan perintah).
pub const VOICEPRINT_FILE: &str = ".semar-voiceprint";

fn load_voice_guard(sandbox: &Sandbox) -> VoiceGuard {
    let path = sandbox.root().join(VOICEPRINT_FILE);
    let meta = match std::fs::symlink_metadata(&path) {
        Ok(meta) => meta,
        // Hanya "tidak ada" yang berarti belum pernah mendaftar.
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return VoiceGuard::new(None),
        Err(_) => return VoiceGuard::broken(),
    };
    if !meta.is_file() || meta.len() > 4096 {
        return VoiceGuard::broken();
    }
    std::fs::read_to_string(&path)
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
            .filter_map(|(n, a)| Some((n.clone(), std::fs::canonicalize(&a.path).ok()?)))
            .collect();
        let voice_guard = load_voice_guard(&sandbox);
        Ok(Self {
            voice_guard: Mutex::new(voice_guard),
            sandbox,
            apps,
            pinned,
            approvals: ApprovalStore::new(approval_ttl_secs),
            stopped: Mutex::new(false),
            preempted: std::sync::atomic::AtomicUsize::new(0),
            gate: Mutex::new(()),
            notifications: Mutex::new(Vec::new()),
            launcher,
            desktop,
            url_resolves_locally,
        })
    }

    /// Periksa ulang tepat sebelum meluncurkan.
    fn check_pinned(&self, name: &str, app: &AllowApp) -> Result<(), String> {
        validate_allow_app(name, app)?;
        match self.pinned.get(name) {
            Some(pinned) if std::fs::canonicalize(&app.path).ok().as_ref() != Some(pinned) => Err(
                format!("target aplikasi '{name}' berubah sejak SEMAR dijalankan; ditolak"),
            ),
            _ => Ok(()),
        }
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
        let profile = VoiceProfile::enroll(samples)?;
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
        self.audit_best_effort("voiceprint_enroll", &format!("samples={count}"));
        Ok(count)
    }

    pub fn clear_voice_profile(&self) -> Result<(), String> {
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
        self.audit_best_effort("voiceprint_clear", "");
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
        // Detail dikutip dan di-escape supaya satu kejadian selalu satu
        // baris yang tidak bisa disamarkan nama berkas.
        let safe: String = detail
            .chars()
            .map(|c| match c {
                '"' => "'".to_string(),
                '\\' => "/".to_string(),
                c if c.is_control() => " ".to_string(),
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
        if source == CommandSource::Voice && !is_stop {
            let (decision, _score) = self
                .voice_guard
                .lock()
                .unwrap_or_else(|e| e.into_inner())
                .check(features, now_ms());
            if matches!(decision, VoiceDecision::Rejected | VoiceDecision::LockedOut) {
                self.approvals.disarm_voice();
                self.audit_best_effort(
                    "voiceprint_rejected",
                    if decision == VoiceDecision::LockedOut {
                        "locked=1"
                    } else {
                        "locked=0"
                    },
                );
                return Outcome::new(
                    input.to_string(),
                    "BLOCK".to_string(),
                    "Ditolak: suara tidak cocok dengan sidik suara Bos. Perintah teks tetap bisa."
                        .to_string(),
                    None,
                );
            }
        }
        let _gate = self.gate.lock().unwrap_or_else(|e| e.into_inner());
        let transcript = input.to_string();
        let effective: String = match source {
            CommandSource::Text | CommandSource::AiPlan => input.to_string(),
            CommandSource::Voice => match prepare_voice_command(input) {
                Ok(command) => command,
                Err(reason) => {
                    // Ucapan yang ditolak pun menggantikan layar:
                    // "ya" berikutnya tidak boleh menyetujui aksi lama.
                    self.approvals.disarm_voice();
                    self.audit_best_effort("voice_blocked", &format!("reason={reason}"));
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
            if self.approvals.latest_is_reset(now_unix()) {
                self.audit_best_effort("voice_reset_blocked", "");
                return Outcome::new(
                    transcript,
                    "BLOCK".to_string(),
                    "Ditolak: reset tidak bisa lewat suara. Klik Reset di HUD.".to_string(),
                    None,
                );
            }
            return match self.approvals.latest_hash(now_unix()) {
                Some(hash) => {
                    self.audit_best_effort("voice_approval", "");
                    match self.approve_locked(&hash) {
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
                None => Outcome::new(
                    transcript,
                    "SEPELE".to_string(),
                    "Tidak ada aksi berisiko yang menunggu persetujuan, Bos.".to_string(),
                    None,
                ),
            };
        }

        self.approvals.disarm_voice();

        let mut action = match parse_command(&effective, &self.app_names()) {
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
                } => Some(
                    self.desktop
                        .elements()
                        .and_then(|elements| {
                            resolve_element(&elements, *role, name, ElementIntent::Activate)
                                .map_err(|e| e.to_string())
                        })
                        .map(|found| *identity = Some(found.identity())),
                ),
                Action::TypeInElement { name, identity, .. } => Some(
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
                    if source == CommandSource::Voice {
                        // Suara Bos mutlak: perintah berisiko yang
                        // diucapkan adalah persetujuannya sendiri.
                        // Tetap lewat persetujuan sekali pakai yang
                        // sama supaya audit dan aksi persis tercatat.
                        self.audit_best_effort("voice_approval", &detail);
                        return match self.approve_locked(&hash) {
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
                    .and_then(|()| self.launcher.launch_app(&app.path, &app.args))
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
        self.approve_locked(hash)
    }

    /// Sama seperti `approve`, untuk pemanggil yang sudah memegang
    /// gerbang serial (jalur perintah suara).
    fn approve_locked(&self, hash: &str) -> Result<String, String> {
        let action = self.approvals.approve(hash, now_unix())?;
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
        if matches!(
            action,
            Action::TypeText { .. }
                | Action::PressKey { .. }
                | Action::TypeInElement { .. }
                | Action::ClickMouse { .. }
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
                *self.stopped.lock().unwrap_or_else(|e| e.into_inner()) = false;
                self.desktop.resume();
                self.audit_best_effort("reset", "");
                Ok("SEMAR aktif lagi. Aksi berisiko tetap butuh persetujuan.".to_string())
            }
            Action::TypeText { text } => {
                self.audit("approved", &format!("kind=type_text bytes={}", text.len()))?;
                self.desktop.type_text(text)?;
                self.audit_best_effort("executed", &format!("kind=type_text bytes={}", text.len()));
                Ok("Selesai: teks diketik di aplikasi fokus.".to_string())
            }
            Action::PressKey { combo } => {
                self.audit(
                    "approved",
                    &format!("kind=press_key combo={}", audit_combo_label(combo)),
                )?;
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
                self.desktop.click_mouse(*button, *count, *at)?;
                self.audit_best_effort("executed", "kind=click_mouse");
                Ok("Selesai: klik dijalankan.".to_string())
            }
            Action::CloseApp { name } => {
                self.audit(
                    "approved",
                    &format!("kind=close_app app={}", audit_app_label(name)),
                )?;
                self.desktop.close_app(name)?;
                let started = std::time::Instant::now();
                let windows = self.desktop.windows().ok();
                let verdict = with_freshness(
                    check_freshness(0, started.elapsed().as_millis() as u64, 5_000),
                    verify_close(windows.as_deref(), name),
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
                self.desktop.type_in_element(identity, text)?;
                let started = std::time::Instant::now();
                let after = self.desktop.elements().ok();
                let verdict = with_freshness(
                    check_freshness(0, started.elapsed().as_millis() as u64, 5_000),
                    verify_typed(identity, text, after.as_deref()),
                );
                let unchanged = after
                    .as_deref()
                    .and_then(|all| all.iter().find(|e| identity.matches(e)))
                    .is_some_and(|now| now.value == before.value);
                let verdict = if unchanged && verdict.is_verified() {
                    Verification::Unverified("isi kolom sama dengan sebelum mengetik".to_string())
                } else {
                    verdict
                };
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
                Ok(self.execute_trivial(&action))
            }
            other => Err(format!(
                "aksi {} bukan aksi berisiko yang bisa disetujui",
                other.kind()
            )),
        }
    }

    pub fn reject(&self, hash: &str) -> bool {
        let _gate = self.gate.lock().unwrap_or_else(|e| e.into_inner());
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
