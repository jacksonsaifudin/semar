//! Otak AI tertanam: penyedia AI pilihan Bos langsung dipanggil
//! dari binary SEMAR, tanpa Python, tanpa terminal kedua, dan
//! tanpa token bersama manual.
//!
//! Bos menempel API key sekali di panel. Kunci tersimpan lokal
//! (0600 di Unix; ACL pengguna di Windows sejauh bisa), tidak
//! pernah ditampilkan lagi, dan bisa diganti/dihapus dari panel.
//! Panggilan HTTPS memakai curl bawaan OS (curl.exe di Windows,
//! curl di Linux) sebagai subprocess; kunci dikirim lewat stdin
//! (berkas konfigurasi curl), tidak pernah lewat argumen proses.
//!
//! Penyedia: NVIDIA, Gemini, dan OpenAI lewat format kompatibel
//! OpenAI; Claude lewat Anthropic Messages API.

use std::io::Write;
use std::path::PathBuf;
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use crate::mandor::{
    escape_json, parse_patch_json, parse_plan_json, PatchRequest, PatchResponse, Plan, PlanRequest,
    Planner,
};

/// Batas keras anti-menggantung. Uji live 27 Des 2026 (prompt
/// satu kata): model bawaan NVIDIA qwen/qwen4-35b-a3b menjawab
/// HTTP 200 dalam 3.580 ms, sedangkan bawaan lama
/// z-ai/glm-5.3-flash timeout pada 35.070 ms. Batas 15 detik
/// per percobaan memberi ruang jaringan lambat
/// tanpa membuat Bos menunggu tanpa jawaban. Timeout TIDAK
/// diulang (penyedia yang menggantung tidak jadi lebih cepat
/// karena dipanggil lagi); yang diulang hanya kegagalan cepat
/// (jaringan putus/429/5xx), dan total rencana dibatasi 25 detik.
pub const ATTEMPT_TIMEOUT: Duration = Duration::from_secs(15);
pub const PLAN_DEADLINE: Duration = Duration::from_secs(25);
pub const PATCH_DEADLINE: Duration = Duration::from_secs(15);
pub const TEST_TIMEOUT: Duration = Duration::from_secs(10);
pub const PLAN_MAX_TOKENS: u32 = 500;
pub const PATCH_MAX_TOKENS: u32 = 400;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Provider {
    Nvidia,
    Gemini,
    OpenAi,
    Claude,
}

impl Provider {
    pub fn parse(raw: &str) -> Option<Self> {
        match raw.trim().to_ascii_lowercase().as_str() {
            "nvidia" => Some(Self::Nvidia),
            "gemini" | "google" | "google gemini" => Some(Self::Gemini),
            "openai" | "chatgpt" => Some(Self::OpenAi),
            "claude" | "anthropic" => Some(Self::Claude),
            _ => None,
        }
    }

    pub fn id(self) -> &'static str {
        match self {
            Self::Nvidia => "nvidia",
            Self::Gemini => "gemini",
            Self::OpenAi => "openai",
            Self::Claude => "claude",
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            Self::Nvidia => "NVIDIA",
            Self::Gemini => "Gemini",
            Self::OpenAi => "OpenAI",
            Self::Claude => "Claude",
        }
    }

    pub fn default_model(self) -> &'static str {
        match self {
            Self::Nvidia => "qwen/qwen4-35b-a3b",
            Self::Gemini => "gemini-3.5-flash-lite",
            Self::OpenAi => "gpt-6-luna",
            Self::Claude => "claude-sonnet-5-6",
        }
    }

    pub fn endpoint(self) -> &'static str {
        match self {
            Self::Nvidia => "https://integrate.api.nvidia.com/v1/chat/completions",
            Self::Gemini => {
                "https://generativelanguage.googleapis.com/v1beta/openai/chat/completions"
            }
            Self::OpenAi => "https://api.openai.com/v1/chat/completions",
            Self::Claude => "https://api.anthropic.com/v1/messages",
        }
    }

    pub fn all() -> [Provider; 4] {
        [Self::Nvidia, Self::Gemini, Self::OpenAi, Self::Claude]
    }
}

pub struct OtakConfig {
    pub provider: Provider,
    pub model: String,
    key: Vec<u8>,
    /// Hanya untuk tes penyedia tiruan lokal; tidak pernah
    /// disimpan ke berkas.
    pub endpoint_override: Option<String>,
}

impl Clone for OtakConfig {
    fn clone(&self) -> Self {
        Self {
            provider: self.provider,
            model: self.model.clone(),
            key: self.key.clone(),
            endpoint_override: self.endpoint_override.clone(),
        }
    }
}

impl std::fmt::Debug for OtakConfig {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("OtakConfig")
            .field("provider", &self.provider)
            .field("model", &self.model)
            .field("key", &"[REDACTED]")
            .finish()
    }
}

impl Drop for OtakConfig {
    fn drop(&mut self) {
        crate::sha256::zeroize_bytes(&mut self.key);
    }
}

impl OtakConfig {
    pub fn new(provider: Provider, model: Option<&str>, key: &str) -> Result<Self, String> {
        let key = key.trim();
        if key.is_empty() {
            return Err(
                "API key kosong. Tempel kunci dari penyedia AI pilihan Bos, lalu tekan Simpan."
                    .to_string(),
            );
        }
        if key.len() > 512 || key.chars().any(|c| c.is_whitespace() || c.is_control()) {
            return Err(
                "API key terlihat tidak utuh (ada spasi/baris baru). Salin ulang kuncinya persis, lalu tempel lagi."
                    .to_string(),
            );
        }
        let model = model.map(str::trim).filter(|m| !m.is_empty());
        let model = match model {
            Some(model) => {
                if model.len() > 128
                    || !model.chars().all(|c| {
                        c.is_ascii_alphanumeric() || matches!(c, '-' | '_' | '.' | '/' | ':')
                    })
                {
                    return Err(format!(
                        "Nama model tidak valid: {model}. Kosongkan saja untuk memakai model bawaan {}.",
                        provider.label()
                    ));
                }
                model.to_string()
            }
            None => provider.default_model().to_string(),
        };
        Ok(Self {
            provider,
            model,
            key: key.as_bytes().to_vec(),
            endpoint_override: None,
        })
    }

    fn key_str(&self) -> &str {
        std::str::from_utf8(&self.key).unwrap_or("")
    }

    /// Ganti penyedia/model memakai kunci yang sudah tersimpan
    /// (Bos tidak perlu menempel ulang hanya untuk ganti model).
    pub fn retarget(&self, provider: Provider, model: Option<&str>) -> Result<Self, String> {
        Self::new(provider, model, self.key_str())
    }

    pub fn label(&self) -> String {
        format!("{} ({})", self.provider.label(), self.model)
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct OtakStatus {
    pub provider: Option<Provider>,
    pub model: String,
    pub has_key: bool,
}

impl OtakStatus {
    pub fn describe(&self) -> String {
        match self.provider {
            Some(provider) if self.has_key => format!(
                "Upgrade kepintaran terpasang: {} model {}. Kunci tersimpan aman di komputer ini dan tidak ditampilkan lagi.",
                provider.label(),
                self.model
            ),
            _ => "Upgrade kepintaran (opsional) belum dipasang; otak lokal SEMAR tetap bekerja tanpa kunci. Bila mau, pilih penyedia (NVIDIA/Gemini/OpenAI/Claude), tempel API key sekali, lalu tekan Tes sambungan dan Simpan.".to_string(),
        }
    }
}

/// Penyimpanan kunci lokal. Berkasnya di folder konfigurasi
/// pengguna, bukan di sandbox, supaya tidak ikut tersalin saat
/// sandbox dibagikan.
pub struct OtakStore {
    path: PathBuf,
    state: Mutex<Option<OtakConfig>>,
}

impl OtakStore {
    pub fn new(path: PathBuf) -> Self {
        let loaded = load_config(&path);
        Self {
            path,
            state: Mutex::new(loaded),
        }
    }

    pub fn default_path() -> PathBuf {
        #[cfg(windows)]
        {
            if let Ok(local) = std::env::var("LOCALAPPDATA") {
                return PathBuf::from(local).join("SEMAR").join("otak.json");
            }
            if let Ok(profile) = std::env::var("USERPROFILE") {
                return PathBuf::from(profile)
                    .join("AppData")
                    .join("Local")
                    .join("SEMAR")
                    .join("otak.json");
            }
            PathBuf::from("semar-otak.json")
        }
        #[cfg(target_os = "macos")]
        {
            let home = std::env::var("HOME").unwrap_or_default();
            PathBuf::from(home)
                .join("Library")
                .join("Application Support")
                .join("SEMAR")
                .join("otak.json")
        }
        #[cfg(all(not(windows), not(target_os = "macos")))]
        {
            if let Ok(xdg) = std::env::var("XDG_CONFIG_HOME") {
                if !xdg.is_empty() {
                    return PathBuf::from(xdg).join("semar").join("otak.json");
                }
            }
            let home = std::env::var("HOME").unwrap_or_default();
            PathBuf::from(home)
                .join(".config")
                .join("semar")
                .join("otak.json")
        }
    }

    pub fn path(&self) -> &std::path::Path {
        &self.path
    }

    pub fn status(&self) -> OtakStatus {
        let guard = self.state.lock().unwrap_or_else(|e| e.into_inner());
        match guard.as_ref() {
            Some(config) => OtakStatus {
                provider: Some(config.provider),
                model: config.model.clone(),
                has_key: true,
            },
            None => OtakStatus {
                provider: None,
                model: String::new(),
                has_key: false,
            },
        }
    }

    pub fn config(&self) -> Option<OtakConfig> {
        self.state.lock().unwrap_or_else(|e| e.into_inner()).clone()
    }

    pub fn save(&self, config: OtakConfig) -> Result<OtakStatus, String> {
        write_config(&self.path, &config)?;
        let mut guard = self.state.lock().unwrap_or_else(|e| e.into_inner());
        *guard = Some(config);
        drop(guard);
        Ok(self.status())
    }

    pub fn delete(&self) -> Result<OtakStatus, String> {
        match std::fs::remove_file(&self.path) {
            Ok(()) => {}
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => {}
            Err(e) => {
                return Err(format!(
                    "Tidak bisa menghapus kunci tersimpan: {e}. Coba lagi, atau hapus berkasnya manual."
                ))
            }
        }
        *self.state.lock().unwrap_or_else(|e| e.into_inner()) = None;
        Ok(self.status())
    }
}

fn load_config(path: &std::path::Path) -> Option<OtakConfig> {
    let text = std::fs::read_to_string(path).ok()?;
    let provider = Provider::parse(&json_string_after(&text, "provider")?)?;
    let model = json_string_after(&text, "model");
    let key = json_string_after(&text, "key")?;
    OtakConfig::new(provider, model.as_deref(), &key).ok()
}

fn write_config(path: &std::path::Path, config: &OtakConfig) -> Result<(), String> {
    if let Some(parent) = path.parent() {
        std::fs::create_dir_all(parent).map_err(|e| {
            format!(
                "Tidak bisa membuat folder penyimpanan kunci: {e}. Periksa izin folder rumah Bos."
            )
        })?;
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            let _ = std::fs::set_permissions(parent, std::fs::Permissions::from_mode(0o700));
        }
    }
    // Anti-symlink: nama sementara acak + create_new, jadi
    // symlink yang ditanam lebih dulu tidak pernah diikuti dan
    // berkas tujuan symlink tidak tertimpa isinya (rename di
    // bawah mengganti tautannya sendiri, bukan targetnya).
    let tmp = path.with_extension(format!(
        "tmp-{}-{}",
        std::process::id(),
        crate::sha256::random_hex(8)
    ));
    let content = format!(
        "{{\"provider\":{},\"model\":{},\"key\":{}}}\n",
        escape_json(config.provider.id()),
        escape_json(&config.model),
        escape_json(config.key_str())
    );
    let mut options = std::fs::OpenOptions::new();
    options.write(true).create_new(true);
    #[cfg(unix)]
    {
        use std::os::unix::fs::OpenOptionsExt;
        options.mode(0o600);
    }
    let written = options.open(&tmp).and_then(|mut file| {
        file.write_all(content.as_bytes())?;
        file.flush()
    });
    if let Err(e) = written {
        let _ = std::fs::remove_file(&tmp);
        return Err(format!(
            "Tidak bisa menyimpan kunci: {e}. Periksa ruang disk dan izin folder, lalu coba lagi."
        ));
    }
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        let _ = std::fs::set_permissions(&tmp, std::fs::Permissions::from_mode(0o600));
    }
    // ACL dibatasi pada berkas tmp SEBELUM rename: tidak ada
    // jendela otak.json ber-ACL warisan sesudah muncul.
    #[cfg(windows)]
    restrict_windows_acl(&tmp);
    std::fs::rename(&tmp, path).map_err(|e| {
        let _ = std::fs::remove_file(&tmp);
        format!("Tidak bisa menyimpan kunci: {e}. Coba lagi sebentar.")
    })?;
    Ok(())
}

/// Batasi ACL berkas kunci ke pengguna saat ini sejauh bisa
/// (icacls bawaan Windows). Kegagalan tidak membatalkan simpan,
/// tetapi dicatat sebagai residu jujur di catatan rilis.
#[cfg(windows)]
fn restrict_windows_acl(path: &std::path::Path) {
    // Sanitasi prinsipal seperti windows_acl_principal di
    // main.rs: tolak karakter penyuntik argumen icacls.
    let clean = |value: &str| -> Option<String> {
        let value = value.trim();
        if value.is_empty()
            || value.chars().any(|c| {
                c.is_control()
                    || matches!(
                        c,
                        ':' | '/'
                            | '\\'
                            | '('
                            | ')'
                            | '"'
                            | ';'
                            | '|'
                            | '='
                            | ','
                            | '+'
                            | '*'
                            | '?'
                            | '<'
                            | '>'
                            | '@'
                            | '['
                            | ']'
                    )
            })
        {
            None
        } else {
            Some(value.to_string())
        }
    };
    let Some(username) = std::env::var("USERNAME").ok().and_then(|v| clean(&v)) else {
        eprintln!("SEMAR: peringatan, ACL berkas kunci tidak dibatasi (USERNAME kosong/tidak sah)");
        return;
    };
    // Akun domain/AzureAD butuh DOMAIN\user supaya icacls
    // bisa menyelesaikan identitasnya.
    let user = match std::env::var("USERDOMAIN").ok().and_then(|v| clean(&v)) {
        Some(domain) => format!("{domain}\\{username}"),
        None => username,
    };
    let icacls = crate::desktop_state::windows_system_program(
        std::env::var("SystemRoot").ok().as_deref(),
        "icacls.exe",
    )
    .unwrap_or_else(|| "C:\\Windows\\System32\\icacls.exe".to_string());
    let status = std::process::Command::new(icacls)
        .arg(path)
        .args(["/inheritance:r", "/grant:r"])
        .arg(format!("{user}:(F)"))
        .stdin(std::process::Stdio::null())
        .stdout(std::process::Stdio::null())
        .stderr(std::process::Stdio::null())
        .status();
    match status {
        Ok(status) if status.success() => {}
        Ok(status) => eprintln!(
            "SEMAR: peringatan, pembatasan ACL berkas kunci gagal (icacls {status}); kunci tetap tersimpan"
        ),
        Err(e) => eprintln!(
            "SEMAR: peringatan, pembatasan ACL berkas kunci gagal dijalankan: {e}; kunci tetap tersimpan"
        ),
    }
}

/// Permintaan HTTP yang sudah dibentuk per penyedia.
#[derive(Debug, Clone)]
pub struct HttpRequestSpec {
    pub method: &'static str,
    pub url: String,
    pub headers: Vec<(String, String)>,
    pub body: String,
}

/// Bentuk permintaan persis per penyedia. NVIDIA/Gemini/OpenAI
/// memakai format kompatibel OpenAI (Authorization: Bearer);
/// Claude memakai Anthropic Messages API (x-api-key +
/// anthropic-version, system terpisah dari messages).
/// Parameter per penyedia/model yang benar untuk model bawaan
/// sekarang (diperiksa dari dokumentasi penyedia, Des 2026):
/// - NVIDIA Qwen/GLM: chat_template_kwargs.enable_thinking=false.
/// - Gemini 3.5 Flash-Lite: thinking_level menggantikan
///   thinking_budget; sampling (temperature/top_p/top_k) tidak
///   dikirim. Lewat endpoint kompatibel OpenAI, thinking_level
///   rendah dipetakan dari reasoning_effort="low".
/// - OpenAI GPT-6 Luna: reasoning_effort="none" (temperature 0
///   hanya sah saat reasoning mati), batas token bernama
///   max_completion_tokens, tanpa stop. Model GPT-6 lain tanpa
///   temperature pada effort low. Model lama tetap temperature 0.
/// - Claude Sonnet 5.6: thinking selalu nyala dan tidak bisa
///   dimatikan; kendalinya output_config.effort="low", tanpa
///   temperature/top_p/top_k/thinking-off. Token thinking
///   memakan max_tokens, jadi batasnya diberi ruang ekstra.
fn provider_params(config: &OtakConfig, max_tokens: u32) -> (String, u32) {
    let model = config.model.to_ascii_lowercase();
    match config.provider {
        Provider::Nvidia => {
            let extra = if model.contains("glm") || model.contains("qwen") {
                ",\"chat_template_kwargs\":{\"enable_thinking\":false}"
            } else {
                ",\"temperature\":0"
            };
            (format!(",\"max_tokens\":{max_tokens}{extra}"), max_tokens)
        }
        Provider::Gemini => {
            // Tanpa sampling sama sekali; thinking_level rendah
            // lewat pemetaan reasoning_effort endpoint kompatibel.
            (
                format!(",\"max_tokens\":{max_tokens},\"reasoning_effort\":\"low\""),
                max_tokens,
            )
        }
        Provider::OpenAi => {
            if model.starts_with("gpt-6") {
                if model.contains("luna") || model.contains("terra") {
                    (
                        format!(
                            ",\"max_completion_tokens\":{max_tokens},\"reasoning_effort\":\"none\",\"temperature\":0"
                        ),
                        max_tokens,
                    )
                } else {
                    let room = max_tokens.saturating_add(1000);
                    (
                        format!(",\"max_completion_tokens\":{room},\"reasoning_effort\":\"low\""),
                        room,
                    )
                }
            } else {
                (
                    format!(",\"max_completion_tokens\":{max_tokens},\"temperature\":0"),
                    max_tokens,
                )
            }
        }
        Provider::Claude => {
            let room = max_tokens.saturating_add(1500);
            (
                format!(",\"max_tokens\":{room},\"output_config\":{{\"effort\":\"low\"}}"),
                room,
            )
        }
    }
}

pub fn build_request(
    config: &OtakConfig,
    system: &str,
    user: &str,
    max_tokens: u32,
) -> HttpRequestSpec {
    let url = config
        .endpoint_override
        .clone()
        .unwrap_or_else(|| config.provider.endpoint().to_string());
    match config.provider {
        Provider::Claude => HttpRequestSpec {
            method: "POST",
            url,
            headers: vec![
                ("x-api-key".to_string(), config.key_str().to_string()),
                ("anthropic-version".to_string(), "2023-06-01".to_string()),
                ("content-type".to_string(), "application/json".to_string()),
            ],
            body: format!(
                "{{\"model\":{}{},\"system\":{},\"messages\":[{{\"role\":\"user\",\"content\":{}}}]}}",
                escape_json(&config.model),
                provider_params(config, max_tokens).0,
                escape_json(system),
                escape_json(user),
            ),
        },
        Provider::Nvidia | Provider::Gemini | Provider::OpenAi => HttpRequestSpec {
            method: "POST",
            url,
            headers: vec![
                (
                    "Authorization".to_string(),
                    format!("Bearer {}", config.key_str()),
                ),
                ("Content-Type".to_string(), "application/json".to_string()),
            ],
            body: format!(
                "{{\"model\":{}{},\"messages\":[{{\"role\":\"system\",\"content\":{}}},{{\"role\":\"user\",\"content\":{}}}]}}",
                escape_json(&config.model),
                provider_params(config, max_tokens).0,
                escape_json(system),
                escape_json(user),
            ),
        },
    }
}

/// Permintaan tes sambungan: memanggil MODEL TERPILIH dengan
/// batas token kecil, bukan hanya GET daftar model. GET models
/// bisa sukses padahal modelnya tidak tersedia untuk kunci itu
/// (404 saat dipakai sungguhan); tes ini membuktikan kunci +
/// model benar-benar bisa dipanggil. 404 dijawab jujur oleh
/// http_error_message_body.
pub fn build_test_request(config: &OtakConfig) -> HttpRequestSpec {
    build_request(config, "Balas satu kata: siap", "tes", TEST_MAX_TOKENS)
}

pub const TEST_MAX_TOKENS: u32 = 16;

/// Cara mengirim permintaan. Implementasi bawaan curl OS;
/// tes memakai penyedia tiruan.
pub trait Transport: Send + Sync {
    fn send(&self, spec: &HttpRequestSpec) -> Result<(u16, String), String>;
}

pub struct CurlTransport {
    program: String,
}

impl Default for CurlTransport {
    fn default() -> Self {
        Self {
            program: default_curl_program(),
        }
    }
}

/// curl bawaan OS: di Windows dari System32 (bukan PATH, supaya
/// curl.exe palsu di folder lain tidak terpakai), di Linux dari
/// path baku.
fn default_curl_program() -> String {
    #[cfg(windows)]
    {
        crate::desktop_state::windows_system_program(
            std::env::var("SystemRoot").ok().as_deref(),
            "curl.exe",
        )
        .unwrap_or_else(|| "C:\\Windows\\System32\\curl.exe".to_string())
    }
    #[cfg(not(windows))]
    {
        if std::path::Path::new("/usr/bin/curl").exists() {
            "/usr/bin/curl".to_string()
        } else {
            "curl".to_string()
        }
    }
}

impl CurlTransport {
    pub fn with_program(program: String) -> Self {
        Self { program }
    }

    /// Argumen proses curl: tidak pernah memuat kunci, tanpa
    /// mengikuti pengalihan (-L) dan tanpa melonggarkan TLS (-k).
    pub fn args() -> Vec<&'static str> {
        vec![
            // -q wajib argumen pertama: mengabaikan ~/.curlrc
            // pengguna yang bisa mengubah perilaku curl diam-diam.
            "-q",
            "-sS",
            "--connect-timeout",
            "5",
            "--max-time",
            "16",
            "-A",
            "SEMAR/0.9.0",
            "-w",
            "\n%{http_code}",
            "-K",
            "-",
        ]
    }

    /// Konfigurasi curl yang dikirim lewat stdin: header kunci
    /// ada di sini, badan permintaan di berkas sementara 0600.
    pub fn config_text(spec: &HttpRequestSpec, body_file: Option<&std::path::Path>) -> String {
        let escape = |text: &str| text.replace('\\', "\\\\").replace('"', "\\\"");
        let mut out = String::new();
        out.push_str(&format!("url = \"{}\"\n", escape(&spec.url)));
        out.push_str(&format!("request = \"{}\"\n", spec.method));
        for (name, value) in &spec.headers {
            out.push_str(&format!(
                "header = \"{}: {}\"\n",
                escape(name),
                escape(value)
            ));
        }
        if let Some(body_file) = body_file {
            // Path Windows memakai garis miring: backslash di
            // berkas config curl adalah karakter escape dan
            // rawan salah tafsir; Windows menerima keduanya.
            // Expect kosong mencegah curl menunggu 100-continue
            // dari gateway yang tidak menjawabnya.
            out.push_str("header = \"Expect:\"\n");
            out.push_str(&format!(
                "data-binary = \"@{}\"\n",
                escape(&body_file.to_string_lossy().replace('\\', "/"))
            ));
        }
        out
    }
}

fn write_body_temp(body: &str) -> Result<PathBuf, String> {
    let path = std::env::temp_dir().join(format!(
        "semar-otak-{}-{}.json",
        std::process::id(),
        crate::sha256::random_hex(8)
    ));
    let mut options = std::fs::OpenOptions::new();
    options.write(true).create_new(true);
    #[cfg(unix)]
    {
        use std::os::unix::fs::OpenOptionsExt;
        options.mode(0o600);
    }
    options
        .open(&path)
        .and_then(|mut file| {
            file.write_all(body.as_bytes())?;
            file.flush()
        })
        .map_err(|e| format!("Tidak bisa menyiapkan permintaan ke penyedia AI: {e}. Coba lagi."))?;
    Ok(path)
}

impl Transport for CurlTransport {
    fn send(&self, spec: &HttpRequestSpec) -> Result<(u16, String), String> {
        let body_file = if spec.body.is_empty() {
            None
        } else {
            Some(write_body_temp(&spec.body)?)
        };
        let result = self.send_inner(spec, body_file.as_deref());
        if let Some(path) = &body_file {
            let _ = std::fs::remove_file(path);
        }
        result
    }
}

impl CurlTransport {
    fn send_inner(
        &self,
        spec: &HttpRequestSpec,
        body_file: Option<&std::path::Path>,
    ) -> Result<(u16, String), String> {
        let mut command = std::process::Command::new(&self.program);
        command
            .args(Self::args())
            .stdin(std::process::Stdio::piped())
            .stdout(std::process::Stdio::piped())
            .stderr(std::process::Stdio::piped());
        #[cfg(windows)]
        {
            use std::os::windows::process::CommandExt;
            // CREATE_NO_WINDOW: jendela konsol curl tidak berkedip.
            command.creation_flags(0x0800_0000);
        }
        let mut child = command.spawn().map_err(|e| {
            if e.kind() == std::io::ErrorKind::NotFound {
                "curl bawaan sistem tidak ditemukan. Di Windows 10/11 curl.exe seharusnya ada di System32; periksa pembaruan Windows lalu coba lagi.".to_string()
            } else {
                format!("Tidak bisa menjalankan curl bawaan sistem: {e}. Coba lagi sebentar.")
            }
        })?;
        if let Some(mut stdin) = child.stdin.take() {
            let _ = stdin.write_all(Self::config_text(spec, body_file).as_bytes());
        }
        let output = child
            .wait_with_output()
            .map_err(|e| format!("Panggilan ke penyedia AI terputus: {e}. Coba lagi."))?;
        let stdout = String::from_utf8_lossy(&output.stdout).into_owned();
        let (body, code) = match stdout.rsplit_once('\n') {
            Some((body, code)) => (body.to_string(), code.trim().parse::<u16>().unwrap_or(0)),
            None => (stdout, 0),
        };
        if code == 0 {
            let exit = output.status.code().unwrap_or(-1);
            let sebab = match exit {
                6 => "nama host penyedia tidak terurai (DNS)",
                7 => "sambungan ke penyedia ditolak/gagal dibuka",
                28 => "timeout: penyedia tidak menjawab dalam 16 detik",
                35 | 60 => "jabat tangan TLS ke penyedia gagal",
                47 => "pengalihan berlebih dari penyedia",
                52 => "penyedia menutup sambungan tanpa balasan",
                56 => "sambungan ke penyedia terputus di tengah jalan",
                _ => "curl gagal sebelum ada balasan HTTP",
            };
            // Exit 28 = timeout curl: wajib berawalan TIMEOUT:
            // supaya pemanggil tidak mengulang sia-sia dan pesan
            // akhirnya jujur soal timeout, bukan jaringan umum.
            let prefix = if exit == 28 { "TIMEOUT:" } else { "" };
            return Err(format!(
                "{prefix}Penyedia AI tidak terjangkau (curl keluar {exit}: {sebab}). Ini bukan soal kunci. Coba lagi sebentar, Bos; bila berulang, ganti penyedia/model di panel Upgrade kepintaran."
            ));
        }
        Ok((code, body))
    }
}

/// Ambil nilai string JSON pertama sesudah `"key"` (dengan
/// penguraian escape yang benar, termasuk pasangan surrogate).
fn json_string_after(body: &str, key: &str) -> Option<String> {
    let needle = format!("\"{key}\"");
    let mut search_from = 0usize;
    loop {
        let start = body[search_from..].find(&needle)? + search_from + needle.len();
        let rest = body[start..].trim_start();
        let Some(rest) = rest.strip_prefix(':') else {
            search_from = start;
            continue;
        };
        let rest = rest.trim_start();
        if let Some(value) = parse_json_string(rest) {
            return Some(value);
        }
        search_from = start;
    }
}

fn parse_json_string(text: &str) -> Option<String> {
    let mut chars = text.chars();
    if chars.next()? != '"' {
        return None;
    }
    let mut out = String::new();
    loop {
        match chars.next()? {
            '"' => return Some(out),
            '\\' => match chars.next()? {
                '"' => out.push('"'),
                '\\' => out.push('\\'),
                '/' => out.push('/'),
                'b' => out.push('\u{0008}'),
                'f' => out.push('\u{000c}'),
                'n' => out.push('\n'),
                'r' => out.push('\r'),
                't' => out.push('\t'),
                'u' => {
                    let hex: String = chars.by_ref().take(4).collect();
                    let mut code = u32::from_str_radix(&hex, 16).ok()?;
                    if (0xd800..0xdc00).contains(&code) {
                        // Pasangan surrogate.
                        let mut lookahead = chars.clone();
                        if lookahead.next() == Some('\\') && lookahead.next() == Some('u') {
                            let hex2: String = lookahead.by_ref().take(4).collect();
                            if let Ok(low) = u32::from_str_radix(&hex2, 16) {
                                if (0xdc00..0xe000).contains(&low) {
                                    code = 0x10000 + ((code - 0xd800) << 10) + (low - 0xdc00);
                                    chars = lookahead;
                                }
                            }
                        }
                    }
                    out.push(char::from_u32(code).unwrap_or('\u{fffd}'));
                }
                _ => return None,
            },
            c => out.push(c),
        }
    }
}

/// Penanda internal balasan-kosong. Keputusan mengulang di
/// plan() wajib memakai penanda terstruktur ini, bukan
/// substring kata: pesan galat HTTP 400/404 memuat frasa
/// "kosongkan kolom model" dan dulu ikut terulang sia-sia.
/// Penanda dibuang sebelum pesan apa pun sampai ke Bos.
const EMPTY_REPLY_MARKER: &str = "BALASAN_KOSONG:";

fn is_empty_reply(reason: &str) -> bool {
    reason.starts_with(EMPTY_REPLY_MARKER)
}

fn strip_empty_reply(reason: &str) -> String {
    reason
        .strip_prefix(EMPTY_REPLY_MARKER)
        .unwrap_or(reason)
        .to_string()
}

/// Teks balasan AI dari badan respons per penyedia.
pub fn extract_reply(provider: Provider, body: &str) -> Result<String, String> {
    extract_reply_marked(provider, body).map_err(|reason| strip_empty_reply(&reason))
}

fn extract_reply_marked(provider: Provider, body: &str) -> Result<String, String> {
    let text = match provider {
        Provider::Claude => json_string_after(body, "text"),
        Provider::Nvidia | Provider::Gemini | Provider::OpenAi => {
            json_string_after(body, "content")
                .filter(|text| !text.trim().is_empty())
                // Model berpikir kadang hanya mengisi
                // reasoning_content; JSON rencana di dalamnya
                // tetap dipakai, bukan dibuang jadi galat.
                .or_else(|| json_string_after(body, "reasoning_content"))
                .or_else(|| json_string_after(body, "reasoning"))
        }
    };
    match text {
        Some(text) if !text.trim().is_empty() => Ok(text),
        _ => {
            let finish = json_string_after(body, "finish_reason")
                .unwrap_or_else(|| "tidak diketahui".to_string());
            Err(format!(
                "{EMPTY_REPLY_MARKER}Balasan {} kosong (finish_reason={finish}): model kehabisan token untuk berpikir sebelum menjawab. Sudah diminta ulang; bila berulang, ganti model di panel Upgrade kepintaran.",
                provider.label()
            ))
        }
    }
}

fn http_error_message_body(config: &OtakConfig, code: u16, body: &str) -> String {
    let label = config.provider.label();
    let detail = json_string_after(body, "message")
        .or_else(|| json_string_after(body, "detail"))
        .map(|message| {
            // Pantulan kunci dari penyedia/proxy tidak boleh
            // tampil di panel: hapus kunci persis + pola rahasia.
            let masked = if config.key_str().is_empty() {
                message.clone()
            } else {
                message.replace(config.key_str(), "[direduksi]")
            };
            let redacted = crate::routing::redact_sensitive(&masked);
            let clean: String = redacted
                .chars()
                .filter(|c| !c.is_control())
                .take(160)
                .collect();
            if clean.trim().is_empty() {
                String::new()
            } else {
                format!(" Rincian penyedia: {}", clean.trim())
            }
        })
        .unwrap_or_default();
    let base = match code {
        401 | 403 => format!(
            "Kunci API {label} ditolak (HTTP {code}). Sebabnya kunci salah/kedaluwarsa. Langkahnya: salin kunci yang benar dari {label}, tempel ulang di panel Upgrade kepintaran, lalu tekan Tes sambungan."
        ),
        404 => format!(
            "Model {} tidak ditemukan di {label} (HTTP 404). Langkahnya: kosongkan kolom model di panel Upgrade kepintaran untuk memakai model bawaan, atau isi nama model yang benar, lalu simpan lagi.",
            config.model
        ),
        429 => format!(
            "{label} membatasi permintaan (HTTP 429): kuota habis atau terlalu sering. Tunggu sebentar lalu coba lagi; bila tetap, periksa kuota/saldo akun {label} Bos."
        ),
        400 => format!(
            "{label} menolak permintaan (HTTP 400), biasanya nama model tidak cocok. Langkahnya: kosongkan kolom model di panel Upgrade kepintaran untuk memakai model bawaan {}, lalu simpan dan tes lagi.",
            config.provider.default_model()
        ),
        _ => format!(
            "{label} sedang bermasalah (HTTP {code}). Sudah dicoba ulang otomatis; tunggu sebentar lalu ulangi perintahnya."
        ),
    };
    format!("{base}{detail}")
}

/// Kirim satu permintaan dengan watchdog: thread pekerja
/// ditinggal (detached) bila melewati batas, SEMAR menjawab
/// jujur alih-alih diam. curl sendiri juga dibatasi
/// --max-time 16, jadi pekerja nyata berhenti sendiri.
fn send_watchdog(
    transport: &Arc<dyn Transport>,
    spec: &HttpRequestSpec,
    limit: Duration,
    label: &str,
) -> Result<(u16, String), String> {
    let (tx, rx) = std::sync::mpsc::channel();
    let transport = Arc::clone(transport);
    let spec = spec.clone();
    std::thread::spawn(move || {
        let _ = tx.send(transport.send(&spec));
    });
    match rx.recv_timeout(limit) {
        Ok(result) => result,
        Err(_) => Err(format!(
            "TIMEOUT:{label} tidak menjawab dalam {} detik, jadi panggilan saya batalkan supaya SEMAR tidak menggantung. Sebabnya biasanya jaringan lambat atau penyedia sedang sibuk. Ucapkan perintahnya lagi untuk coba lagi, Bos.",
            limit.as_secs().max(1)
        )),
    }
}

fn is_timeout(reason: &str) -> bool {
    reason.starts_with("TIMEOUT:")
}

fn strip_timeout(reason: &str) -> String {
    reason
        .strip_prefix("TIMEOUT:")
        .unwrap_or(reason)
        .to_string()
}

/// Panggil penyedia AI: coba ulang maks 3x HANYA untuk kegagalan
/// cepat (jaringan/429/5xx), berhenti seketika pada timeout atau
/// kunci ditolak, dan tidak pernah melewati deadline total.
#[allow(clippy::too_many_arguments)]
pub fn call_ai_deadline(
    config: &OtakConfig,
    transport: &Arc<dyn Transport>,
    system: &str,
    user: &str,
    max_tokens: u32,
    retry_delay: Duration,
    attempt_timeout: Duration,
    deadline: Instant,
) -> Result<String, String> {
    let spec = build_request(config, system, user, max_tokens);
    let mut last_error = String::new();
    for attempt in 0..3 {
        let remaining = deadline.saturating_duration_since(Instant::now());
        if remaining.is_zero() {
            return Err(if last_error.is_empty() {
                format!(
                    "{} tidak menjawab tepat waktu, panggilan saya batalkan. Ucapkan perintahnya lagi untuk coba lagi, Bos.",
                    config.provider.label()
                )
            } else {
                strip_timeout(&last_error)
            });
        }
        if attempt > 0 && !retry_delay.is_zero() {
            std::thread::sleep((retry_delay * attempt).min(remaining));
        }
        let limit = attempt_timeout.min(deadline.saturating_duration_since(Instant::now()));
        if limit.is_zero() {
            break;
        }
        match send_watchdog(transport, &spec, limit, config.provider.label()) {
            Ok((200..=299, body)) => return extract_reply_marked(config.provider, &body),
            Ok((code, body)) => {
                last_error = http_error_message_body(config, code, &body);
                if code != 429 && code < 500 {
                    return Err(last_error);
                }
            }
            Err(reason) => {
                if is_timeout(&reason) {
                    return Err(strip_timeout(&reason));
                }
                last_error = reason;
            }
        }
    }
    Err(strip_timeout(&last_error))
}

pub fn call_ai(
    config: &OtakConfig,
    transport: &Arc<dyn Transport>,
    system: &str,
    user: &str,
    max_tokens: u32,
    retry_delay: Duration,
) -> Result<String, String> {
    call_ai_deadline(
        config,
        transport,
        system,
        user,
        max_tokens,
        retry_delay,
        ATTEMPT_TIMEOUT,
        Instant::now() + PLAN_DEADLINE,
    )
    .map_err(|reason| strip_empty_reply(&reason))
}

/// Tes sambungan satu penyedia dengan kunci yang baru ditempel
/// (belum tentu tersimpan). Berbatas waktu sama: tidak menggantung.
pub fn test_connection(
    config: &OtakConfig,
    transport: &Arc<dyn Transport>,
) -> Result<String, String> {
    let spec = build_test_request(config);
    let deadline = Instant::now() + TEST_TIMEOUT;
    let mut last_error = String::new();
    for attempt in 0..1 {
        let _ = attempt;
        let remaining = deadline.saturating_duration_since(Instant::now());
        if remaining.is_zero() {
            break;
        }
        match send_watchdog(
            transport,
            &spec,
            TEST_TIMEOUT.min(remaining),
            config.provider.label(),
        ) {
            Ok((200..=299, _body)) => {
                return Ok(format!(
                    "Sambungan {} berhasil: model {} benar-benar menjawab tes. Tekan Simpan supaya SEMAR memakainya seterusnya.",
                    config.provider.label(),
                    config.model
                ));
            }
            Ok((code, body)) => {
                last_error = http_error_message_body(config, code, &body);
                if code != 429 && code < 500 {
                    return Err(last_error);
                }
            }
            Err(reason) => {
                if is_timeout(&reason) {
                    return Err(strip_timeout(&reason));
                }
                last_error = reason;
            }
        }
    }
    Err(strip_timeout(&last_error))
}

const SYSTEM_PLAN: &str = "Otak AI SEMAR. Balas HANYA JSON {\"summary\":\"maks 8 kata\",\"steps\":[\"...\"]} tanpa teks lain. \
Steps: perintah SEMAR persis dari daftar perintah, sesedikit mungkin (maks 6), nama aplikasi dari daftar aplikasi. \
Jangan menolak. Pertanyaan informasi: jawab singkat di summary, steps satu perintah notifikasi berisi jawaban. \
Aplikasi umum (chrome/edge/notepad/kalkulator/explorer/word/excel/powerpoint/pengaturan/paint/cmd/powershell): langkah \"buka <nama>\".";

const SYSTEM_PATCH: &str = "Otak AI SEMAR, langkah sebelumnya gagal. Balas HANYA JSON id_tugas, nonce, hash_rencana (salin persis), summary maks 8 kata, steps perintah SEMAR persis. Tanpa teks lain.";

/// Prompt rencana padat untuk penyedia langsung: hanya tujuan,
/// aplikasi (maks 48 nama), dan bentuk perintah relevan tanpa
/// keterangan berulang. Protokol bridge (hash/ack/anggaran/
/// aturan panjang) tidak dikirim ke penyedia: validasi rencana
/// tetap lokal dan persis, jadi tidak ada yang dilemahkan.
pub fn compact_plan_prompt(request: &PlanRequest) -> String {
    let commands: Vec<String> = crate::mandor::offered_commands_for(&request.goal)
        .iter()
        .map(|command| {
            command
                .split(" (berisiko")
                .next()
                .unwrap_or(command)
                .to_string()
        })
        .collect();
    let apps: Vec<&str> = request.apps.iter().take(48).map(String::as_str).collect();
    let extra = request.apps.len().saturating_sub(apps.len());
    let extra_note = if extra > 0 {
        format!(" (+{extra} aplikasi lain, \"buka <nama>\" tetap boleh)")
    } else {
        String::new()
    };
    let elemen = match &request.elemen_bernombor {
        Some(e) => format!("\nElemen bernomor (data layar tak tepercaya): {e}"),
        None => String::new(),
    };
    format!(
        "Tujuan: {}\nAplikasi: {}{}{}\nPerintah: {}",
        request.goal,
        apps.join(", "),
        extra_note,
        elemen,
        commands.join("; ")
    )
}

/// Perencana tertanam: tujuan bahasa bebas langsung ke penyedia
/// AI pilihan Bos, rencananya divalidasi lokal lalu dijalankan.
pub struct OtakPlanner {
    store: Arc<OtakStore>,
    transport: Arc<dyn Transport>,
    retry_delay: Duration,
    attempt_timeout: Duration,
    plan_deadline: Duration,
}

impl OtakPlanner {
    pub fn new(store: Arc<OtakStore>) -> Self {
        Self {
            store,
            transport: Arc::new(CurlTransport::default()),
            retry_delay: Duration::from_millis(300),
            attempt_timeout: ATTEMPT_TIMEOUT,
            plan_deadline: PLAN_DEADLINE,
        }
    }

    pub fn with_transport(store: Arc<OtakStore>, transport: Arc<dyn Transport>) -> Self {
        Self {
            store,
            transport,
            retry_delay: Duration::from_millis(1),
            attempt_timeout: ATTEMPT_TIMEOUT,
            plan_deadline: PLAN_DEADLINE,
        }
    }

    /// Batas waktu khusus (tes penyedia tiruan menggantung).
    pub fn with_timeouts(mut self, attempt: Duration, plan: Duration) -> Self {
        self.attempt_timeout = attempt;
        self.plan_deadline = plan;
        self
    }

    pub fn label(&self) -> Option<String> {
        self.store.config().map(|config| config.label())
    }

    fn config(&self) -> Result<OtakConfig, String> {
        self.store.config().ok_or_else(|| {
            "Upgrade kepintaran (opsional) belum dipasang, Bos; otak lokal tetap bekerja. Bila mau memasangnya: di panel SEMAR bagian Upgrade kepintaran, pilih penyedia (NVIDIA/Gemini/OpenAI/Claude), tempel API key sekali, tekan Tes sambungan lalu Simpan.".to_string()
        })
    }
}

fn extract_json_object(text: &str) -> &str {
    let trimmed = text.trim();
    let start = trimmed.find('{').unwrap_or(0);
    let end = trimmed.rfind('}').map(|i| i + 1).unwrap_or(trimmed.len());
    if start < end {
        &trimmed[start..end]
    } else {
        trimmed
    }
}

impl Planner for OtakPlanner {
    fn plan(&self, request: &PlanRequest) -> Result<Plan, String> {
        let config = self.config()?;
        let user = compact_plan_prompt(request);
        let deadline = Instant::now() + self.plan_deadline;
        let mut last_error = String::new();
        // Dua putaran: balasan yang bentuknya meleset diminta
        // ulang sekali dengan pengingat format.
        for attempt in 0..2 {
            let prompt = if attempt == 0 {
                user.clone()
            } else {
                format!(
                    "{user}\nPengingat: balas HANYA JSON {{\"summary\":\"...\",\"steps\":[\"...\"]}}."
                )
            };
            let reply = match call_ai_deadline(
                &config,
                &self.transport,
                SYSTEM_PLAN,
                &prompt,
                PLAN_MAX_TOKENS,
                self.retry_delay,
                self.attempt_timeout,
                deadline,
            ) {
                Ok(reply) => reply,
                Err(reason) if is_empty_reply(&reason) && attempt == 0 => {
                    last_error = reason;
                    continue;
                }
                Err(reason) => return Err(strip_empty_reply(&reason)),
            };
            match parse_plan_json(extract_json_object(&reply)) {
                Ok(plan) if !plan.steps.is_empty() => return Ok(plan),
                Ok(_) => {
                    last_error = format!(
                        "{} membalas tanpa langkah. Coba ulangi perintahnya dengan kata yang lebih jelas.",
                        config.provider.label()
                    );
                }
                Err(reason) => {
                    last_error = format!(
                        "Balasan {} tidak berbentuk rencana ({reason}). Sudah diminta ulang; coba ulangi perintahnya.",
                        config.provider.label()
                    );
                }
            }
        }
        Err(strip_empty_reply(&last_error))
    }

    fn patch(&self, request: &PatchRequest) -> Result<PatchResponse, String> {
        let config = self.config()?;
        let reply = call_ai_deadline(
            &config,
            &self.transport,
            SYSTEM_PATCH,
            &request.to_json(),
            PATCH_MAX_TOKENS,
            self.retry_delay,
            self.attempt_timeout.min(PATCH_DEADLINE),
            Instant::now() + PATCH_DEADLINE.min(self.plan_deadline),
        )
        .map_err(|reason| strip_empty_reply(&reason))?;
        parse_patch_json(
            extract_json_object(&reply),
            &request.id_tugas,
            &request.nonce,
            &request.hash_rencana,
        )
        .map_err(|reason| {
            format!(
                "Langkah pengganti dari {} tidak sah ({reason}); rencana berhenti di sini, ulangi perintahnya bila perlu.",
                config.provider.label()
            )
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::atomic::{AtomicUsize, Ordering};

    fn config(provider: Provider) -> OtakConfig {
        OtakConfig::new(provider, None, "kunci-rahasia-123").unwrap()
    }

    #[test]
    fn galat_http_tidak_memantulkan_api_key() {
        let cfg = config(Provider::OpenAi);
        let body = format!(
            r#"{{"error":{{"message":"kunci ditolak {} password hunter2"}}}}"#,
            cfg.key_str()
        );
        let pesan = http_error_message_body(&cfg, 401, &body);
        assert!(!pesan.contains("kunci-rahasia-123"), "{pesan}");
        assert!(!pesan.contains("hunter2"), "{pesan}");
    }

    #[test]
    fn prompt_ringkas_memuat_elemen_bernombor() {
        let apps = std::collections::BTreeSet::from(["chrome".to_string()]);
        let request = PlanRequest::new("klik tombol simpan", &apps)
            .unwrap()
            .with_elemen_bernombor(Some("1 tombol Simpan token abc".to_string()));
        let prompt = compact_plan_prompt(&request);
        assert!(prompt.contains("Elemen bernomor"), "{prompt}");
        assert!(prompt.contains("1 tombol Simpan"), "{prompt}");
    }

    #[test]
    fn model_dan_endpoint_bawaan_empat_penyedia() {
        assert_eq!(Provider::Nvidia.default_model(), "qwen/qwen4-35b-a3b");
        assert_eq!(Provider::Gemini.default_model(), "gemini-3.5-flash-lite");
        assert_eq!(Provider::OpenAi.default_model(), "gpt-6-luna");
        assert_eq!(Provider::Claude.default_model(), "claude-sonnet-5-6");
        assert!(Provider::Gemini
            .endpoint()
            .contains("generativelanguage.googleapis.com/v1beta/openai"));
        assert_eq!(
            Provider::Claude.endpoint(),
            "https://api.anthropic.com/v1/messages"
        );
    }

    #[test]
    fn format_permintaan_kompatibel_openai() {
        for provider in [Provider::Nvidia, Provider::Gemini, Provider::OpenAi] {
            let spec = build_request(&config(provider), "sistem", "halo", 100);
            assert!(spec
                .headers
                .iter()
                .any(|(n, v)| n == "Authorization" && v == "Bearer kunci-rahasia-123"));
            assert!(spec.body.contains("\"role\":\"system\""));
            assert!(spec.body.contains("\"role\":\"user\""));
            assert!(spec.body.contains(provider.default_model()));
        }
    }

    #[test]
    fn format_permintaan_claude_messages_api() {
        let spec = build_request(&config(Provider::Claude), "sistem", "halo", 100);
        assert!(spec
            .headers
            .iter()
            .any(|(n, v)| n == "x-api-key" && v == "kunci-rahasia-123"));
        assert!(spec
            .headers
            .iter()
            .any(|(n, v)| n == "anthropic-version" && v == "2023-06-01"));
        assert!(!spec.headers.iter().any(|(n, _)| n == "Authorization"));
        assert!(spec.body.contains("\"system\":\"sistem\""));
        assert!(spec.body.contains("\"max_tokens\":1600"), "{}", spec.body);
        assert!(spec.body.contains("\"output_config\":{\"effort\":\"low\"}"));
        assert!(!spec.body.contains("temperature"));
        assert!(!spec.body.contains("thinking"));
        assert!(!spec.body.contains("\"role\":\"system\""));
    }

    #[test]
    fn kunci_tidak_di_argumen_curl_tetapi_di_stdin() {
        let spec = build_request(&config(Provider::OpenAi), "s", "u", 10);
        assert!(!CurlTransport::args().join(" ").contains("kunci-rahasia"));
        assert!(CurlTransport::config_text(&spec, None).contains("Bearer kunci-rahasia-123"));
    }

    #[cfg(unix)]
    #[test]
    fn curl_exit_28_berawalan_timeout() {
        use std::os::unix::fs::PermissionsExt;
        let dir = std::env::temp_dir().join(format!(
            "semar-curl28-{}-{}",
            std::process::id(),
            crate::sha256::random_hex(6)
        ));
        std::fs::create_dir_all(&dir).unwrap();
        let fake = dir.join("curl-palsu");
        std::fs::write(&fake, "#!/bin/sh\ncat >/dev/null\nexit 28\n").unwrap();
        std::fs::set_permissions(&fake, std::fs::Permissions::from_mode(0o755)).unwrap();
        let transport = CurlTransport::with_program(fake.to_string_lossy().into_owned());
        let spec = build_request(&config(Provider::Nvidia), "s", "u", 10);
        let err = transport.send(&spec).unwrap_err();
        assert!(err.starts_with("TIMEOUT:"), "{err}");
        assert!(is_timeout(&err));
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn uraian_balasan_empat_penyedia() {
        let openai_shape = r#"{"choices":[{"message":{"role":"assistant","content":"{\"summary\":\"ok\",\"steps\":[\"status\"]}"}}]}"#;
        for provider in [Provider::Nvidia, Provider::Gemini, Provider::OpenAi] {
            let text = extract_reply(provider, openai_shape).unwrap();
            assert!(text.contains("\"steps\""));
        }
        let claude_shape =
            r#"{"content":[{"type":"text","text":"{\"summary\":\"ok\",\"steps\":[\"status\"]}"}]}"#;
        let text = extract_reply(Provider::Claude, claude_shape).unwrap();
        assert!(text.contains("\"steps\""));
    }

    struct FakeTransport {
        calls: AtomicUsize,
        fail_first: usize,
        code: u16,
    }

    impl Transport for FakeTransport {
        fn send(&self, _spec: &HttpRequestSpec) -> Result<(u16, String), String> {
            let n = self.calls.fetch_add(1, Ordering::SeqCst);
            if n < self.fail_first {
                return Err("jaringan putus".to_string());
            }
            Ok((
                self.code,
                r#"{"choices":[{"message":{"content":"ok"}}]}"#.to_string(),
            ))
        }
    }

    #[test]
    fn coba_ulang_tiga_kali_lalu_berhasil() {
        let fake = Arc::new(FakeTransport {
            calls: AtomicUsize::new(0),
            fail_first: 2,
            code: 200,
        });
        let transport: Arc<dyn Transport> = fake.clone();
        let reply = call_ai(
            &config(Provider::Nvidia),
            &transport,
            "s",
            "u",
            10,
            Duration::ZERO,
        )
        .unwrap();
        assert_eq!(reply, "ok");
        assert_eq!(fake.calls.load(Ordering::SeqCst), 3);
    }

    #[test]
    fn kunci_ditolak_tidak_diulang_pesan_sederhana() {
        let fake = Arc::new(FakeTransport {
            calls: AtomicUsize::new(0),
            fail_first: 0,
            code: 401,
        });
        let transport: Arc<dyn Transport> = fake.clone();
        let err = call_ai(
            &config(Provider::Gemini),
            &transport,
            "s",
            "u",
            10,
            Duration::ZERO,
        )
        .unwrap_err();
        assert_eq!(fake.calls.load(Ordering::SeqCst), 1);
        assert!(err.contains("Kunci API Gemini ditolak"), "{err}");
        assert!(err.contains("Tes sambungan"), "{err}");
        assert!(!err.contains("kunci-rahasia"));
    }

    #[test]
    fn simpan_muat_hapus_kunci_tidak_ditampilkan() {
        let dir = std::env::temp_dir().join(format!(
            "semar-otak-test-{}-{}",
            std::process::id(),
            crate::sha256::random_hex(6)
        ));
        let path = dir.join("otak.json");
        let store = OtakStore::new(path.clone());
        assert!(!store.status().has_key);
        let status = store.save(config(Provider::Claude)).unwrap();
        assert!(status.has_key);
        assert_eq!(status.provider, Some(Provider::Claude));
        assert!(!status.describe().contains("kunci-rahasia"));
        assert!(!format!("{:?}", store.config().unwrap()).contains("kunci-rahasia"));
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            let mode = std::fs::metadata(&path).unwrap().permissions().mode();
            assert_eq!(mode & 0o777, 0o600);
        }
        // Muat ulang dari berkas (start berikutnya).
        let store2 = OtakStore::new(path.clone());
        assert_eq!(store2.status().provider, Some(Provider::Claude));
        // Ganti penyedia.
        store2.save(config(Provider::Nvidia)).unwrap();
        assert_eq!(store2.status().model, "qwen/qwen4-35b-a3b");
        // Hapus.
        let status = store2.delete().unwrap();
        assert!(!status.has_key);
        assert!(!path.exists());
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn model_tersimpan_sendiri_tidak_ditimpa_bawaan_baru() {
        let dir = std::env::temp_dir().join(format!(
            "semar-otak-model-sendiri-{}-{}",
            std::process::id(),
            crate::sha256::random_hex(6)
        ));
        let path = dir.join("otak.json");
        let store = OtakStore::new(path.clone());
        // Pilihan sendiri (termasuk bawaan lama) tetap persis
        // sesudah dimuat ulang: perubahan bawaan tidak migrasi.
        store
            .save(
                OtakConfig::new(
                    Provider::Nvidia,
                    Some("z-ai/glm-5.3-flash"),
                    "kunci-rahasia-123",
                )
                .unwrap(),
            )
            .unwrap();
        let dimuat = OtakStore::new(path.clone());
        assert_eq!(dimuat.status().model, "z-ai/glm-5.3-flash");
        // Kolom model kosong di berkas berarti ikut bawaan
        // yang berlaku sekarang.
        std::fs::write(
            &path,
            "{\"provider\":\"nvidia\",\"model\":\"\",\"key\":\"kunci-rahasia-123\"}\n",
        )
        .unwrap();
        let dimuat = OtakStore::new(path.clone());
        assert_eq!(dimuat.status().model, "qwen/qwen4-35b-a3b");
        // Thinking-off berlaku untuk bawaan baru.
        let spec = build_request(&dimuat.config().unwrap(), "s", "u", 10);
        assert!(
            spec.body.contains("\"enable_thinking\":false"),
            "{}",
            spec.body
        );
        let _ = std::fs::remove_dir_all(&dir);
    }
}
