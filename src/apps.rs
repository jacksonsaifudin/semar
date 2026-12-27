//! Aplikasi umum yang dikenali SEMAR tanpa daftar manual.
//!
//! Bos cukup bilang "buka chrome", "buka kalkulator", atau
//! "buka file explorer": nama umum dipetakan ke nama kanonis di
//! sini, lalu berkas programnya dicari di lokasi baku Windows
//! atau Linux (dan PATH). Aplikasi yang benar-benar terpasang
//! didaftarkan otomatis ke mesin saat SEMAR mulai, jadi tidak
//! ada `--allow-app` yang perlu diketik Bos. Daftar manual
//! operator tetap menang bila nama yang sama diberikan.

use std::collections::BTreeMap;
use std::path::PathBuf;

/// Satu aplikasi umum: nama kanonis, alias ucapan/ketikan, dan
/// cara menemukannya per sistem operasi.
pub struct CommonApp {
    pub canonical: &'static str,
    pub aliases: &'static [&'static str],
    /// Kandidat path Windows; `{PF}` = Program Files,
    /// `{PF86}` = Program Files (x86), `{LOCAL}` = LocalAppData,
    /// `{WIN}` = folder Windows, `{SYS}` = System32.
    pub windows_paths: &'static [&'static str],
    pub windows_args: &'static [&'static str],
    /// Nama biner Linux, dicari di folder baku lalu PATH.
    /// Entri boleh memuat argumen tetap sesudah spasi pertama
    /// (mis. "libreoffice --writer").
    pub linux_bins: &'static [&'static str],
}

const fn app(
    canonical: &'static str,
    aliases: &'static [&'static str],
    windows_paths: &'static [&'static str],
    windows_args: &'static [&'static str],
    linux_bins: &'static [&'static str],
) -> CommonApp {
    CommonApp {
        canonical,
        aliases,
        windows_paths,
        windows_args,
        linux_bins,
    }
}

pub const COMMON_APPS: &[CommonApp] = &[
    app(
        "chrome",
        &["chrome", "google chrome", "google-chrome", "chromium"],
        &[
            "{PF}\\Google\\Chrome\\Application\\chrome.exe",
            "{PF86}\\Google\\Chrome\\Application\\chrome.exe",
            "{LOCAL}\\Google\\Chrome\\Application\\chrome.exe",
        ],
        &[],
        &[
            "google-chrome",
            "google-chrome-stable",
            "chromium",
            "chromium-browser",
        ],
    ),
    app(
        "edge",
        &["edge", "microsoft edge", "msedge", "microsoft"],
        &[
            "{PF86}\\Microsoft\\Edge\\Application\\msedge.exe",
            "{PF}\\Microsoft\\Edge\\Application\\msedge.exe",
        ],
        &[],
        &["microsoft-edge", "microsoft-edge-stable"],
    ),
    app(
        "notepad",
        &["notepad", "catatan", "teks editor", "text editor"],
        &["{SYS}\\notepad.exe", "{WIN}\\notepad.exe"],
        &[],
        &["gnome-text-editor", "gedit", "kate", "mousepad", "xed"],
    ),
    app(
        "calculator",
        &["calculator", "kalkulator", "calc"],
        &["{SYS}\\calc.exe"],
        &[],
        &["gnome-calculator", "kcalc", "qalculate-gtk", "galculator"],
    ),
    app(
        "explorer",
        &[
            "explorer",
            "file explorer",
            "berkas",
            "file manager",
            "pengelola berkas",
            "folder",
        ],
        &["{WIN}\\explorer.exe"],
        &[],
        &["nautilus", "dolphin", "thunar", "nemo", "pcmanfm"],
    ),
    app(
        "word",
        &["word", "microsoft word", "ms word"],
        &[
            "{PF}\\Microsoft Office\\root\\Office16\\WINWORD.EXE",
            "{PF86}\\Microsoft Office\\root\\Office16\\WINWORD.EXE",
            "{PF}\\Microsoft Office\\Office16\\WINWORD.EXE",
            "{PF86}\\Microsoft Office\\Office16\\WINWORD.EXE",
            "{PF}\\Microsoft Office\\Office15\\WINWORD.EXE",
            "{PF86}\\Microsoft Office\\Office15\\WINWORD.EXE",
        ],
        &[],
        &["libreoffice --writer", "soffice --writer", "abiword"],
    ),
    app(
        "excel",
        &["excel", "microsoft excel", "ms excel"],
        &[
            "{PF}\\Microsoft Office\\root\\Office16\\EXCEL.EXE",
            "{PF86}\\Microsoft Office\\root\\Office16\\EXCEL.EXE",
            "{PF}\\Microsoft Office\\Office16\\EXCEL.EXE",
            "{PF86}\\Microsoft Office\\Office16\\EXCEL.EXE",
            "{PF}\\Microsoft Office\\Office15\\EXCEL.EXE",
            "{PF86}\\Microsoft Office\\Office15\\EXCEL.EXE",
        ],
        &[],
        &["libreoffice --calc", "soffice --calc", "gnumeric"],
    ),
    app(
        "powerpoint",
        &["powerpoint", "microsoft powerpoint", "power point", "ppt"],
        &[
            "{PF}\\Microsoft Office\\root\\Office16\\POWERPNT.EXE",
            "{PF86}\\Microsoft Office\\root\\Office16\\POWERPNT.EXE",
            "{PF}\\Microsoft Office\\Office16\\POWERPNT.EXE",
            "{PF86}\\Microsoft Office\\Office16\\POWERPNT.EXE",
            "{PF}\\Microsoft Office\\Office15\\POWERPNT.EXE",
            "{PF86}\\Microsoft Office\\Office15\\POWERPNT.EXE",
        ],
        &[],
        &["libreoffice --impress", "soffice --impress"],
    ),
    app(
        "settings",
        &["settings", "pengaturan", "setting"],
        &["{WIN}\\explorer.exe"],
        &["ms-settings:"],
        &[
            "gnome-control-center",
            "systemsettings",
            "xfce4-settings-manager",
        ],
    ),
    app(
        "paint",
        &["paint", "ms paint", "mspaint", "gambar"],
        &["{SYS}\\mspaint.exe"],
        &[],
        &["kolourpaint", "pinta", "gimp"],
    ),
    app(
        "cmd",
        &["cmd", "command prompt"],
        &["{SYS}\\cmd.exe"],
        &[],
        &["gnome-terminal", "konsole", "xfce4-terminal", "xterm"],
    ),
    app(
        "powershell",
        &["powershell", "power shell", "pwsh"],
        &[
            "{SYS}\\WindowsPowerShell\\v1.0\\powershell.exe",
            "{PF}\\PowerShell\\7\\pwsh.exe",
        ],
        &[],
        &["pwsh", "powershell", "gnome-terminal", "konsole", "xterm"],
    ),
    app(
        "firefox",
        &["firefox", "mozilla firefox"],
        &[
            "{PF}\\Mozilla Firefox\\firefox.exe",
            "{PF86}\\Mozilla Firefox\\firefox.exe",
        ],
        &[],
        &["firefox"],
    ),
];

/// Normalisasi nama aplikasi dari ucapan/ketikan: huruf kecil,
/// spasi beruntun jadi satu, tanda baca akhir dibuang.
pub fn normalize_app_name(raw: &str) -> String {
    raw.trim()
        .trim_end_matches(['.', '!', '?'])
        .to_ascii_lowercase()
        .split_whitespace()
        .collect::<Vec<_>>()
        .join(" ")
}

/// Nama kanonis aplikasi umum untuk alias apa pun, bila dikenal.
/// Salah ketik ringan ("chrom", "kalkulatr", "notpad") tetap
/// dikenali bila hanya satu aplikasi yang dekat.
pub fn canonical_common_app(raw: &str) -> Option<&'static str> {
    let name = normalize_app_name(raw);
    if let Some(found) = COMMON_APPS
        .iter()
        .find(|candidate| candidate.aliases.contains(&name.as_str()))
    {
        return Some(found.canonical);
    }
    if name.len() < 3 {
        return None;
    }
    let max_distance = if name.len() <= 5 { 1 } else { 2 };
    let mut best: Option<(&'static str, usize)> = None;
    let mut ambiguous = false;
    for candidate in COMMON_APPS {
        for alias in candidate.aliases {
            if alias.contains(' ') {
                continue;
            }
            let distance = edit_distance(&name, alias);
            if distance == 0 || distance > max_distance {
                continue;
            }
            match best {
                Some((canonical, best_distance)) if canonical != candidate.canonical => {
                    if distance < best_distance {
                        best = Some((candidate.canonical, distance));
                        ambiguous = false;
                    } else if distance == best_distance {
                        ambiguous = true;
                    }
                }
                Some(_) => {}
                None => best = Some((candidate.canonical, distance)),
            }
        }
    }
    if ambiguous {
        None
    } else {
        best.map(|(canonical, _)| canonical)
    }
}

fn edit_distance(a: &str, b: &str) -> usize {
    let a: Vec<char> = a.chars().collect();
    let b: Vec<char> = b.chars().collect();
    let mut previous: Vec<usize> = (0..=b.len()).collect();
    let mut current = vec![0usize; b.len() + 1];
    for i in 1..=a.len() {
        current[0] = i;
        for j in 1..=b.len() {
            let cost = usize::from(a[i - 1] != b[j - 1]);
            current[j] = (previous[j] + 1)
                .min(current[j - 1] + 1)
                .min(previous[j - 1] + cost);
        }
        std::mem::swap(&mut previous, &mut current);
    }
    previous[b.len()]
}

pub fn is_common_app(canonical: &str) -> bool {
    COMMON_APPS
        .iter()
        .any(|candidate| candidate.canonical == canonical)
}

/// Kandidat path Windows satu aplikasi dari variabel lingkungan
/// yang diberikan (murni, bisa diuji tanpa Windows).
pub fn windows_candidates(
    common: &CommonApp,
    env: &dyn Fn(&str) -> Option<String>,
) -> Vec<PathBuf> {
    let program_files = env("ProgramFiles").unwrap_or_else(|| "C:\\Program Files".to_string());
    let program_files_x86 =
        env("ProgramFiles(x86)").unwrap_or_else(|| "C:\\Program Files (x86)".to_string());
    let local = env("LOCALAPPDATA").unwrap_or_default();
    let windows = env("SystemRoot")
        .or_else(|| env("WINDIR"))
        .unwrap_or_else(|| "C:\\Windows".to_string());
    let system32 = format!("{windows}\\System32");
    common
        .windows_paths
        .iter()
        .filter_map(|template| {
            if template.contains("{LOCAL}") && local.is_empty() {
                return None;
            }
            Some(PathBuf::from(
                template
                    .replace("{PF86}", &program_files_x86)
                    .replace("{PF}", &program_files)
                    .replace("{LOCAL}", &local)
                    .replace("{SYS}", &system32)
                    .replace("{WIN}", &windows),
            ))
        })
        .collect()
}

/// Temukan berkas program aplikasi umum di mesin ini, bila
/// terpasang. Mengembalikan (path, argumen tetap).
pub fn discover_common_app(common: &CommonApp) -> Option<(PathBuf, Vec<String>)> {
    #[cfg(windows)]
    {
        let args: Vec<String> = common.windows_args.iter().map(|a| a.to_string()).collect();
        for candidate in windows_candidates(common, &|name| std::env::var(name).ok()) {
            if candidate.is_file() && is_launchable(&candidate) {
                return Some((candidate, args));
            }
        }
        // App Paths registry: tempat Windows sendiri mencatat
        // lokasi aplikasi (chrome.exe, WINWORD.EXE, ...).
        for template in common.windows_paths {
            if let Some(file_name) = template.rsplit('\\').next() {
                if let Some(found) = app_paths_registry(file_name) {
                    if found.is_file() && is_launchable(&found) {
                        return Some((found, args));
                    }
                }
            }
        }
        // Shortcut Start Menu (.lnk) dibuka lewat explorer.
        if let Some(lnk) = start_menu_shortcut(common) {
            let explorer = windows_candidates(
                &CommonApp {
                    canonical: "explorer",
                    aliases: &[],
                    windows_paths: &["{WIN}\\explorer.exe"],
                    windows_args: &[],
                    linux_bins: &[],
                },
                &|name| std::env::var(name).ok(),
            )
            .into_iter()
            .next()
            .unwrap_or_else(|| PathBuf::from("C:\\Windows\\explorer.exe"));
            let mut lnk_args = vec![lnk.to_string_lossy().into_owned()];
            lnk_args.extend(args);
            return Some((explorer, lnk_args));
        }
        // Cadangan terakhir: nama .exe-nya di PATH.
        for template in common.windows_paths {
            if let Some(file_name) = template.rsplit('\\').next() {
                if let Some(found) = search_path(file_name) {
                    if is_launchable(&found) {
                        return Some((found, args));
                    }
                }
            }
        }
        None
    }
    #[cfg(not(windows))]
    {
        for entry in common.linux_bins {
            let mut parts = entry.split_whitespace();
            let Some(bin) = parts.next() else { continue };
            let args: Vec<String> = parts.map(|a| a.to_string()).collect();
            for dir in ["/usr/bin", "/usr/local/bin", "/bin", "/snap/bin"] {
                let candidate = PathBuf::from(dir).join(bin);
                if is_executable_file(&candidate) {
                    return Some((candidate, args));
                }
            }
            if let Some(found) = search_path(bin) {
                return Some((found, args));
            }
        }
        None
    }
}

/// Berkas yang boleh diluncurkan sebagai aplikasi umum: hanya
/// .exe di Windows; skrip .bat/.cmd/.ps1 tidak pernah.
pub fn is_launchable(path: &std::path::Path) -> bool {
    let name = path
        .file_name()
        .map(|n| n.to_string_lossy().to_ascii_lowercase())
        .unwrap_or_default();
    let script = name.ends_with(".bat") || name.ends_with(".cmd") || name.ends_with(".ps1");
    #[cfg(windows)]
    {
        !script && name.ends_with(".exe")
    }
    #[cfg(not(windows))]
    {
        !script
    }
}

/// Baca App Paths registry lewat reg.exe System32 (bukan PATH).
#[cfg(windows)]
fn app_paths_registry(exe_name: &str) -> Option<PathBuf> {
    let reg = crate::desktop_state::windows_system_program(
        std::env::var("SystemRoot").ok().as_deref(),
        "reg.exe",
    )?;
    for hive in ["HKCU", "HKLM"] {
        let key =
            format!("{hive}\\SOFTWARE\\Microsoft\\Windows\\CurrentVersion\\App Paths\\{exe_name}");
        let mut command = std::process::Command::new(&reg);
        command
            .args(["query", &key, "/ve"])
            .stdin(std::process::Stdio::null())
            .stderr(std::process::Stdio::null());
        {
            use std::os::windows::process::CommandExt;
            command.creation_flags(0x0800_0000);
        }
        let Ok(output) = command.output() else {
            continue;
        };
        if !output.status.success() {
            continue;
        }
        let text = String::from_utf8_lossy(&output.stdout);
        if let Some(path) = parse_reg_default_value(&text) {
            return Some(PathBuf::from(path));
        }
    }
    None
}

/// Urai keluaran `reg query ... /ve`: baris "(Default)    REG_SZ    C:\\...".
pub fn parse_reg_default_value(text: &str) -> Option<String> {
    for line in text.lines() {
        if let Some(pos) = line.find("REG_SZ") {
            let value = line[pos + "REG_SZ".len()..].trim().trim_matches('"');
            if !value.is_empty() {
                return Some(value.to_string());
            }
        }
        if let Some(pos) = line.find("REG_EXPAND_SZ") {
            let value = line[pos + "REG_EXPAND_SZ".len()..].trim().trim_matches('"');
            if !value.is_empty() {
                return Some(expand_env_vars(value));
            }
        }
    }
    None
}

fn expand_env_vars(text: &str) -> String {
    let mut out = String::new();
    let mut rest = text;
    while let Some(start) = rest.find('%') {
        out.push_str(&rest[..start]);
        let after = &rest[start + 1..];
        match after.find('%') {
            Some(end) => {
                let name = &after[..end];
                out.push_str(&std::env::var(name).unwrap_or_default());
                rest = &after[end + 1..];
            }
            None => {
                out.push('%');
                rest = after;
            }
        }
    }
    out.push_str(rest);
    out
}

/// Pindai shortcut Start Menu pengguna + bersama, cocokkan nama
/// berkas .lnk dengan alias aplikasi umum.
#[cfg(windows)]
fn start_menu_shortcut(common: &CommonApp) -> Option<PathBuf> {
    let mut roots = Vec::new();
    if let Ok(appdata) = std::env::var("APPDATA") {
        roots.push(
            PathBuf::from(appdata)
                .join("Microsoft")
                .join("Windows")
                .join("Start Menu")
                .join("Programs"),
        );
    }
    if let Ok(program_data) = std::env::var("ProgramData") {
        roots.push(
            PathBuf::from(program_data)
                .join("Microsoft")
                .join("Windows")
                .join("Start Menu")
                .join("Programs"),
        );
    }
    for root in roots {
        if let Some(found) = scan_shortcuts(&root, common, 0) {
            return Some(found);
        }
    }
    None
}

#[cfg(windows)]
fn scan_shortcuts(dir: &std::path::Path, common: &CommonApp, depth: usize) -> Option<PathBuf> {
    if depth > 3 {
        return None;
    }
    let entries = std::fs::read_dir(dir).ok()?;
    let mut subdirs = Vec::new();
    for entry in entries.flatten() {
        let path = entry.path();
        if path.is_dir() {
            subdirs.push(path);
            continue;
        }
        let Some(stem) = path.file_stem().map(|s| s.to_string_lossy().into_owned()) else {
            continue;
        };
        let is_lnk = path
            .extension()
            .map(|e| e.to_string_lossy().eq_ignore_ascii_case("lnk"))
            .unwrap_or(false);
        if is_lnk && canonical_common_app(&stem) == Some(common.canonical) {
            return Some(path);
        }
    }
    for subdir in subdirs {
        if let Some(found) = scan_shortcuts(&subdir, common, depth + 1) {
            return Some(found);
        }
    }
    None
}

fn is_executable_file(path: &std::path::Path) -> bool {
    if !path.is_file() {
        return false;
    }
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        std::fs::metadata(path)
            .map(|meta| meta.permissions().mode() & 0o111 != 0)
            .unwrap_or(false)
    }
    #[cfg(not(unix))]
    {
        true
    }
}

fn search_path(file_name: &str) -> Option<PathBuf> {
    let path_var = std::env::var_os("PATH")?;
    for dir in std::env::split_paths(&path_var) {
        if dir.as_os_str().is_empty() {
            continue;
        }
        let candidate = dir.join(file_name);
        if is_executable_file(&candidate) {
            return Some(candidate);
        }
    }
    None
}

/// Semua aplikasi umum yang terpasang di mesin ini, siap
/// didaftarkan ke mesin tanpa campur tangan Bos.
pub fn discover_common_apps() -> BTreeMap<String, (PathBuf, Vec<String>)> {
    let mut found = BTreeMap::new();
    for common in COMMON_APPS {
        if let Some(resolved) = discover_common_app(common) {
            found.insert(common.canonical.to_string(), resolved);
        }
    }
    found
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn alias_umum_dikenali_termasuk_dua_kata() {
        for (raw, canonical) in [
            ("chrome", "chrome"),
            ("Google Chrome", "chrome"),
            ("edge", "edge"),
            ("Microsoft Edge", "edge"),
            ("notepad", "notepad"),
            ("kalkulator", "calculator"),
            ("Calculator", "calculator"),
            ("file explorer", "explorer"),
            ("Explorer", "explorer"),
            ("word", "word"),
            ("Microsoft Word", "word"),
            ("microsoft", "edge"),
            ("excel", "excel"),
            ("powerpoint", "powerpoint"),
            ("pengaturan", "settings"),
            ("Settings", "settings"),
            ("paint", "paint"),
            ("cmd", "cmd"),
            ("powershell", "powershell"),
            ("firefox", "firefox"),
        ] {
            assert_eq!(canonical_common_app(raw), Some(canonical), "{raw}");
        }
        assert_eq!(canonical_common_app("aplikasi-asing"), None);
    }

    #[test]
    fn urai_reg_app_paths() {
        let text = "HKEY_CURRENT_USER\\SOFTWARE\\Microsoft\\Windows\\CurrentVersion\\App Paths\\chrome.exe\n    (Default)    REG_SZ    C:\\Program Files\\Google\\Chrome\\Application\\chrome.exe\n";
        assert_eq!(
            parse_reg_default_value(text).as_deref(),
            Some("C:\\Program Files\\Google\\Chrome\\Application\\chrome.exe")
        );
        assert_eq!(parse_reg_default_value("tidak ada"), None);
        assert!(!is_launchable(std::path::Path::new("C:\\x\\jahat.bat")));
        assert!(!is_launchable(std::path::Path::new("C:\\x\\jahat.ps1")));
    }

    #[test]
    fn kandidat_windows_dari_env() {
        let env = |name: &str| match name {
            "ProgramFiles" => Some("D:\\Program Files".to_string()),
            "ProgramFiles(x86)" => Some("D:\\Program Files (x86)".to_string()),
            "LOCALAPPDATA" => Some("C:\\Users\\Bos\\AppData\\Local".to_string()),
            "SystemRoot" => Some("C:\\Windows".to_string()),
            _ => None,
        };
        let chrome = COMMON_APPS
            .iter()
            .find(|a| a.canonical == "chrome")
            .unwrap();
        let candidates = windows_candidates(chrome, &env);
        assert_eq!(
            candidates[0],
            PathBuf::from("D:\\Program Files\\Google\\Chrome\\Application\\chrome.exe")
        );
        assert!(candidates.iter().any(|p| p
            .to_string_lossy()
            .contains("AppData\\Local\\Google\\Chrome")));
        let calc = COMMON_APPS
            .iter()
            .find(|a| a.canonical == "calculator")
            .unwrap();
        assert_eq!(
            windows_candidates(calc, &env)[0],
            PathBuf::from("C:\\Windows\\System32\\calc.exe")
        );
        let settings = COMMON_APPS
            .iter()
            .find(|a| a.canonical == "settings")
            .unwrap();
        assert_eq!(settings.windows_args, &["ms-settings:"]);
    }
}
