//! Pencarian web SEMAR sendiri, tanpa Chrome dan tanpa
//! dependensi: TinyFish Search + Fetch sebagai jalur utama dan
//! Keenable (MCP) sebagai cadangan, memakai API key milik Bos
//! sendiri yang dipasang lewat panel.
//!
//! - TinyFish Search: `GET https://api.search.tinyfish.ai`
//!   dengan `query` + `language=id`, header `X-API-Key`.
//! - TinyFish Fetch: `POST https://api.fetch.tinyfish.ai`
//!   badan `{"urls":[...],"format":"markdown"}`.
//! - Keenable: `POST https://api.keenable.ai/mcp`, JSON-RPC
//!   MCP `initialize` -> `notifications/initialized` ->
//!   `tools/call` alat `search_web_pages`
//!   (`query`/`objective`/`max_results`), header `X-API-Key`;
//!   balasan JSON polos maupun SSE (`data:`) diterima.
//!
//! Kunci TinyFish dan Keenable disimpan terpisah dalam satu
//! berkas JSON lokal (0600 di Unix; ACL pengguna di Windows
//! sejauh bisa, pola `otak.rs`). Kunci tidak pernah tampil di
//! `Debug`, galat, atau log, dan tidak pernah lewat argumen
//! proses: panggilan HTTPS memakai curl bawaan OS sebagai
//! subprocess, kunci dikirim lewat stdin (berkas konfigurasi
//! curl), badan permintaan lewat berkas sementara 0600.
//! Tanpa pengalihan (-L) dan tanpa melonggarkan TLS (-k).
//! Timeout 15 detik per panggilan, respons dibatasi
//! [`MAX_RESPONS_BYTES`].
//!
//! Tanpa kunci sama sekali pencarian gagal jujur dan menyebut
//! panel sebagai tempat memasang kunci; otak lokal SEMAR tetap
//! bekerja tanpa pencarian. Isi hasil pencarian adalah data
//! dari web (tidak tepercaya): hanya judul/URL/cuplikan yang
//! dibersihkan dari karakter kontrol yang diteruskan, dan
//! [`format_jawaban`] selalu menyebut tautan sumbernya.

use std::io::Write;
use std::path::{Path, PathBuf};
use std::time::Duration;

use crate::mandor::escape_json;
use crate::mcp::Json;

/// Timeout satu panggilan HTTPS ke layanan pencarian.
pub const TIMEOUT_PENCARIAN: Duration = Duration::from_secs(15);
/// Batas ukuran respons satu panggilan. Selaras batas parser
/// JSON `mcp::MAX_JSON_BYTES`; respons lebih besar ditolak
/// jujur, bukan dipotong diam-diam.
pub const MAX_RESPONS_BYTES: usize = 1_048_576;
/// Hasil terbanyak yang diteruskan ke pemanggil.
pub const MAX_HASIL: usize = 8;
/// URL terbanyak dalam satu panggilan TinyFish Fetch.
pub const MAX_URL_FETCH: usize = 10;

const URL_TINYFISH_SEARCH: &str = "https://api.search.tinyfish.ai";
const URL_TINYFISH_FETCH: &str = "https://api.fetch.tinyfish.ai";
const URL_KEENABLE_MCP: &str = "https://api.keenable.ai/mcp";
const PROTOKOL_MCP: &str = "2025-06-18";

// ---------------------------------------------------------------------
// Hasil
// ---------------------------------------------------------------------

/// Satu hasil pencarian web. `sumber` adalah layanan yang
/// menemukannya ("TinyFish" atau "Keenable"); tautan aslinya
/// selalu ada di `url`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct HasilCari {
    pub judul: String,
    pub url: String,
    pub cuplikan: String,
    pub sumber: String,
}

/// Satu halaman yang diambil TinyFish Fetch sebagai markdown.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Halaman {
    pub url: String,
    pub url_akhir: String,
    pub judul: String,
    pub teks: String,
}

// ---------------------------------------------------------------------
// Konfigurasi kunci
// ---------------------------------------------------------------------

/// Kunci pencarian milik Bos, terpisah per layanan. Salah satu
/// boleh kosong; pencarian memakai yang terpasang (TinyFish
/// dulu, Keenable cadangan). Isi kunci tidak pernah tampil di
/// `Debug` dan ditimpa nol saat dibuang.
#[derive(Clone)]
pub struct PencarianConfig {
    tinyfish_key: Vec<u8>,
    keenable_key: Vec<u8>,
}

impl std::fmt::Debug for PencarianConfig {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("PencarianConfig")
            .field(
                "tinyfish_key",
                if self.tinyfish_key.is_empty() {
                    &"[kosong]"
                } else {
                    &"[REDACTED]"
                },
            )
            .field(
                "keenable_key",
                if self.keenable_key.is_empty() {
                    &"[kosong]"
                } else {
                    &"[REDACTED]"
                },
            )
            .finish()
    }
}

impl Drop for PencarianConfig {
    fn drop(&mut self) {
        crate::sha256::zeroize_bytes(&mut self.tinyfish_key);
        crate::sha256::zeroize_bytes(&mut self.keenable_key);
    }
}

fn bersihkan_kunci(layanan: &str, kunci: Option<&str>) -> Result<Vec<u8>, String> {
    let kunci = kunci.map(str::trim).unwrap_or("");
    if kunci.is_empty() {
        return Ok(Vec::new());
    }
    if kunci.len() > 512 || kunci.chars().any(|c| c.is_whitespace() || c.is_control()) {
        // Galat tidak pernah memantulkan isi kunci.
        return Err(format!(
            "API key {layanan} terlihat tidak utuh (ada spasi/baris baru). Salin ulang kuncinya persis, lalu tempel lagi di panel."
        ));
    }
    Ok(kunci.as_bytes().to_vec())
}

impl PencarianConfig {
    /// Bangun dari kunci hasil tempelan panel; `None`/kosong
    /// berarti layanan itu belum dipasang.
    pub fn new(tinyfish_key: Option<&str>, keenable_key: Option<&str>) -> Result<Self, String> {
        Ok(Self {
            tinyfish_key: bersihkan_kunci("TinyFish", tinyfish_key)?,
            keenable_key: bersihkan_kunci("Keenable", keenable_key)?,
        })
    }

    pub fn kosong() -> Self {
        Self {
            tinyfish_key: Vec::new(),
            keenable_key: Vec::new(),
        }
    }

    pub fn ada_tinyfish(&self) -> bool {
        !self.tinyfish_key.is_empty()
    }

    pub fn ada_keenable(&self) -> bool {
        !self.keenable_key.is_empty()
    }

    /// Salin kunci TinyFish dari konfigurasi lama (kolom panel
    /// dikosongkan berarti kunci lama dipertahankan).
    pub fn dengan_tinyfish_dari(mut self, lama: &Self) -> Self {
        self.tinyfish_key = lama.tinyfish_key.clone();
        self
    }

    pub fn dengan_keenable_dari(mut self, lama: &Self) -> Self {
        self.keenable_key = lama.keenable_key.clone();
        self
    }

    pub fn ada_kunci(&self) -> bool {
        self.ada_tinyfish() || self.ada_keenable()
    }

    fn tinyfish_str(&self) -> &str {
        std::str::from_utf8(&self.tinyfish_key).unwrap_or("")
    }

    fn keenable_str(&self) -> &str {
        std::str::from_utf8(&self.keenable_key).unwrap_or("")
    }

    /// Ringkasan aman untuk panel: hanya status terpasang,
    /// tidak pernah isi kunci.
    pub fn ringkasan(&self) -> String {
        let status = |ada: bool| if ada { "terpasang" } else { "belum dipasang" };
        format!(
            "Pencarian web: TinyFish {}, Keenable {}. Kunci tersimpan aman di komputer ini dan tidak ditampilkan lagi.",
            status(self.ada_tinyfish()),
            status(self.ada_keenable())
        )
    }

    /// Berkas kunci bawaan, di folder konfigurasi pengguna yang
    /// sama dengan `otak.json` (bukan di sandbox).
    pub fn jalur_bawaan() -> PathBuf {
        #[cfg(windows)]
        {
            if let Ok(local) = std::env::var("LOCALAPPDATA") {
                return PathBuf::from(local).join("SEMAR").join("pencarian.json");
            }
            if let Ok(profile) = std::env::var("USERPROFILE") {
                return PathBuf::from(profile)
                    .join("AppData")
                    .join("Local")
                    .join("SEMAR")
                    .join("pencarian.json");
            }
            PathBuf::from("semar-pencarian.json")
        }
        #[cfg(target_os = "macos")]
        {
            let home = std::env::var("HOME").unwrap_or_default();
            PathBuf::from(home)
                .join("Library")
                .join("Application Support")
                .join("SEMAR")
                .join("pencarian.json")
        }
        #[cfg(all(not(windows), not(target_os = "macos")))]
        {
            if let Ok(xdg) = std::env::var("XDG_CONFIG_HOME") {
                if !xdg.is_empty() {
                    return PathBuf::from(xdg).join("semar").join("pencarian.json");
                }
            }
            let home = std::env::var("HOME").unwrap_or_default();
            PathBuf::from(home)
                .join(".config")
                .join("semar")
                .join("pencarian.json")
        }
    }

    /// Muat kunci dari berkas. Berkas tidak ada/rusak/kunci
    /// tidak sah berarti layanan itu dianggap belum dipasang,
    /// bukan galat yang menghalangi SEMAR jalan.
    pub fn muat(path: &Path) -> Self {
        let Ok(text) = std::fs::read_to_string(path) else {
            return Self::kosong();
        };
        let Ok(doc) = Json::parse(&text) else {
            return Self::kosong();
        };
        // Toleran per kunci: satu kunci rusak tidak membuang
        // kunci layanan lain yang masih sah.
        let ambil = |nama: &str, layanan: &str| {
            bersihkan_kunci(layanan, doc.get(nama).and_then(Json::as_str)).unwrap_or_default()
        };
        Self {
            tinyfish_key: ambil("tinyfish_key", "TinyFish"),
            keenable_key: ambil("keenable_key", "Keenable"),
        }
    }

    /// Simpan kunci ke berkas JSON 0600 (pola `otak.rs`: nama
    /// sementara acak + create_new anti-symlink, rename, ACL
    /// Windows dibatasi sebelum rename).
    pub fn simpan(&self, path: &Path) -> Result<(), String> {
        if let Some(parent) = path.parent() {
            if !parent.as_os_str().is_empty() {
                std::fs::create_dir_all(parent).map_err(|e| {
                    format!(
                        "Tidak bisa membuat folder penyimpanan kunci pencarian: {e}. Periksa izin folder rumah Bos."
                    )
                })?;
                #[cfg(unix)]
                {
                    use std::os::unix::fs::PermissionsExt;
                    let _ =
                        std::fs::set_permissions(parent, std::fs::Permissions::from_mode(0o700));
                }
            }
        }
        let tmp = path.with_extension(format!(
            "tmp-{}-{}",
            std::process::id(),
            crate::sha256::random_hex(8)
        ));
        let content = format!(
            "{{\"tinyfish_key\":{},\"keenable_key\":{}}}\n",
            escape_json(self.tinyfish_str()),
            escape_json(self.keenable_str())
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
                "Tidak bisa menyimpan kunci pencarian: {e}. Periksa ruang disk dan izin folder, lalu coba lagi."
            ));
        }
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            let _ = std::fs::set_permissions(&tmp, std::fs::Permissions::from_mode(0o600));
        }
        #[cfg(windows)]
        batasi_acl_windows(&tmp);
        std::fs::rename(&tmp, path).map_err(|e| {
            let _ = std::fs::remove_file(&tmp);
            format!("Tidak bisa menyimpan kunci pencarian: {e}. Coba lagi sebentar.")
        })?;
        Ok(())
    }

    /// Hapus berkas kunci tersimpan (kedua layanan).
    pub fn hapus(path: &Path) -> Result<(), String> {
        match std::fs::remove_file(path) {
            Ok(()) => Ok(()),
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(()),
            Err(e) => Err(format!(
                "Tidak bisa menghapus kunci pencarian tersimpan: {e}. Coba lagi, atau hapus berkasnya manual."
            )),
        }
    }
}

/// Batasi ACL berkas kunci ke pengguna saat ini sejauh bisa
/// (icacls bawaan Windows, pola `otak.rs`). Kegagalan tidak
/// membatalkan simpan, tetapi dicatat jujur ke stderr tanpa
/// isi kunci.
#[cfg(windows)]
fn batasi_acl_windows(path: &Path) {
    let bersih = |value: &str| -> Option<String> {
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
    let Some(username) = std::env::var("USERNAME").ok().and_then(|v| bersih(&v)) else {
        eprintln!(
            "SEMAR: peringatan, ACL berkas kunci pencarian tidak dibatasi (USERNAME kosong/tidak sah)"
        );
        return;
    };
    let user = match std::env::var("USERDOMAIN").ok().and_then(|v| bersih(&v)) {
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
            "SEMAR: peringatan, pembatasan ACL berkas kunci pencarian gagal (icacls {status}); kunci tetap tersimpan"
        ),
        Err(e) => eprintln!(
            "SEMAR: peringatan, pembatasan ACL berkas kunci pencarian gagal dijalankan: {e}; kunci tetap tersimpan"
        ),
    }
}

// ---------------------------------------------------------------------
// Transport HTTPS lewat curl bawaan OS
// ---------------------------------------------------------------------

/// Permintaan HTTP yang sudah dibentuk. Header boleh memuat
/// kunci, jadi `Debug` meredaksi nilai header rahasia.
#[derive(Clone)]
pub struct PermintaanHttp {
    pub metode: &'static str,
    pub url: String,
    pub header: Vec<(String, String)>,
    pub badan: String,
}

impl std::fmt::Debug for PermintaanHttp {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        let header: Vec<(&str, &str)> = self
            .header
            .iter()
            .map(|(nama, nilai)| {
                let rahasia = nama.eq_ignore_ascii_case("x-api-key")
                    || nama.eq_ignore_ascii_case("authorization");
                (
                    nama.as_str(),
                    if rahasia {
                        "[REDACTED]"
                    } else {
                        nilai.as_str()
                    },
                )
            })
            .collect();
        f.debug_struct("PermintaanHttp")
            .field("metode", &self.metode)
            .field("url", &self.url)
            .field("header", &header)
            .field("badan_bytes", &self.badan.len())
            .finish()
    }
}

/// Balasan HTTP mentah. Nama header huruf kecil semua.
#[derive(Debug, Clone)]
pub struct BalasanHttp {
    pub status: u16,
    pub header: Vec<(String, String)>,
    pub badan: String,
}

impl BalasanHttp {
    pub fn header(&self, nama: &str) -> Option<&str> {
        self.header
            .iter()
            .find(|(n, _)| n.eq_ignore_ascii_case(nama))
            .map(|(_, v)| v.as_str())
    }
}

/// Cara mengirim permintaan. Implementasi bawaan curl OS;
/// tes memakai pengirim tiruan (mock) tanpa jaringan.
pub trait Pengirim: Send + Sync {
    fn kirim(&self, permintaan: &PermintaanHttp) -> Result<BalasanHttp, String>;
}

pub struct CurlPengirim {
    program: String,
}

impl Default for CurlPengirim {
    fn default() -> Self {
        Self {
            program: program_curl_bawaan(),
        }
    }
}

/// curl bawaan OS: di Windows dari System32 (bukan PATH, supaya
/// curl.exe palsu di folder lain tidak terpakai), di Linux dari
/// path baku.
fn program_curl_bawaan() -> String {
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
        if Path::new("/usr/bin/curl").exists() {
            "/usr/bin/curl".to_string()
        } else {
            "curl".to_string()
        }
    }
}

impl CurlPengirim {
    pub fn dengan_program(program: String) -> Self {
        Self { program }
    }

    /// Argumen proses curl: tidak pernah memuat kunci, tanpa
    /// mengikuti pengalihan (-L) dan tanpa melonggarkan TLS
    /// (-k). `berkas_header` hanya path berkas sementara untuk
    /// menangkap header balasan (mis. Mcp-Session-Id).
    pub fn argumen_curl(berkas_header: &Path) -> Vec<String> {
        vec![
            // -q wajib argumen pertama: mengabaikan ~/.curlrc
            // pengguna yang bisa mengubah perilaku curl diam-diam.
            "-q".to_string(),
            "-sS".to_string(),
            "--connect-timeout".to_string(),
            "5".to_string(),
            "--max-time".to_string(),
            TIMEOUT_PENCARIAN.as_secs().to_string(),
            "--max-filesize".to_string(),
            MAX_RESPONS_BYTES.to_string(),
            "-A".to_string(),
            format!("SEMAR/{}", env!("CARGO_PKG_VERSION")),
            "--dump-header".to_string(),
            berkas_header.to_string_lossy().into_owned(),
            "-w".to_string(),
            "\n%{http_code}".to_string(),
            "-K".to_string(),
            "-".to_string(),
        ]
    }

    /// Konfigurasi curl yang dikirim lewat stdin: header kunci
    /// ada di sini, badan permintaan di berkas sementara 0600.
    pub fn konfigurasi_curl(permintaan: &PermintaanHttp, berkas_badan: Option<&Path>) -> String {
        let escape = |text: &str| text.replace('\\', "\\\\").replace('"', "\\\"");
        let mut out = String::new();
        out.push_str(&format!("url = \"{}\"\n", escape(&permintaan.url)));
        out.push_str(&format!("request = \"{}\"\n", permintaan.metode));
        for (nama, nilai) in &permintaan.header {
            out.push_str(&format!(
                "header = \"{}: {}\"\n",
                escape(nama),
                escape(nilai)
            ));
        }
        if let Some(berkas_badan) = berkas_badan {
            // Path Windows memakai garis miring: backslash di
            // berkas config curl adalah karakter escape.
            // Expect kosong mencegah curl menunggu 100-continue.
            out.push_str("header = \"Expect:\"\n");
            out.push_str(&format!(
                "data-binary = \"@{}\"\n",
                escape(&berkas_badan.to_string_lossy().replace('\\', "/"))
            ));
        }
        out
    }
}

fn berkas_sementara(awalan: &str, isi: Option<&str>) -> Result<PathBuf, String> {
    let path = std::env::temp_dir().join(format!(
        "semar-pencarian-{awalan}-{}-{}.tmp",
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
            if let Some(isi) = isi {
                file.write_all(isi.as_bytes())?;
            }
            file.flush()
        })
        .map_err(|e| {
            format!("Tidak bisa menyiapkan permintaan pencarian: {e}. Coba lagi sebentar, Bos.")
        })?;
    Ok(path)
}

/// Urai berkas dump-header curl: blok terakhir yang diawali
/// `HTTP/` adalah balasan akhir (pengalihan tidak diikuti).
fn urai_header(teks: &str) -> (u16, Vec<(String, String)>) {
    let mut status = 0u16;
    let mut header = Vec::new();
    for blok in teks.split("\r\n\r\n") {
        let mut baris = blok.lines();
        let Some(pertama) = baris.next() else {
            continue;
        };
        if !pertama.starts_with("HTTP/") {
            continue;
        }
        status = pertama
            .split_whitespace()
            .nth(1)
            .and_then(|kode| kode.parse::<u16>().ok())
            .unwrap_or(0);
        header = baris
            .filter_map(|baris| {
                let (nama, nilai) = baris.split_once(':')?;
                Some((nama.trim().to_ascii_lowercase(), nilai.trim().to_string()))
            })
            .collect();
    }
    (status, header)
}

impl Pengirim for CurlPengirim {
    fn kirim(&self, permintaan: &PermintaanHttp) -> Result<BalasanHttp, String> {
        let berkas_badan = if permintaan.badan.is_empty() {
            None
        } else {
            Some(berkas_sementara("badan", Some(&permintaan.badan))?)
        };
        let berkas_header = berkas_sementara("header", None);
        let hasil = match &berkas_header {
            Ok(berkas_header) => {
                self.kirim_dalam(permintaan, berkas_badan.as_deref(), berkas_header)
            }
            Err(e) => Err(e.clone()),
        };
        if let Some(path) = &berkas_badan {
            let _ = std::fs::remove_file(path);
        }
        if let Ok(path) = &berkas_header {
            let _ = std::fs::remove_file(path);
        }
        hasil
    }
}

impl CurlPengirim {
    fn kirim_dalam(
        &self,
        permintaan: &PermintaanHttp,
        berkas_badan: Option<&Path>,
        berkas_header: &Path,
    ) -> Result<BalasanHttp, String> {
        let mut command = std::process::Command::new(&self.program);
        command
            .args(Self::argumen_curl(berkas_header))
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
            let _ = stdin.write_all(Self::konfigurasi_curl(permintaan, berkas_badan).as_bytes());
        }
        let output = child
            .wait_with_output()
            .map_err(|e| format!("Panggilan pencarian terputus: {e}. Coba lagi sebentar, Bos."))?;
        let exit = output.status.code().unwrap_or(-1);
        // Cuplikan stderr aman: kunci header dihapus persis,
        // pola rahasia lain diredaksi (pola otak.rs).
        let rahasia: Vec<String> = permintaan
            .header
            .iter()
            .filter(|(nama, _)| {
                nama.eq_ignore_ascii_case("x-api-key") || nama.eq_ignore_ascii_case("authorization")
            })
            .flat_map(|(_, nilai)| {
                let mut daftar = vec![nilai.clone()];
                if let Some(token) = nilai.strip_prefix("Bearer ") {
                    daftar.push(token.to_string());
                }
                daftar
            })
            .collect();
        let cuplikan = crate::otak::cuplikan_stderr_aman(&output.stderr, &rahasia);
        let rincian_curl = if cuplikan.is_empty() {
            String::new()
        } else {
            format!(" Rincian curl: {cuplikan}")
        };
        if exit == 63 {
            return Err(format!(
                "Respons layanan pencarian terlalu besar (melebihi {} byte) dan ditolak. Coba kueri yang lebih sempit, Bos.{rincian_curl}",
                MAX_RESPONS_BYTES
            ));
        }
        let stdout = String::from_utf8_lossy(&output.stdout).into_owned();
        let (badan, kode_w) = match stdout.rsplit_once('\n') {
            Some((badan, kode)) => (badan.to_string(), kode.trim().parse::<u16>().unwrap_or(0)),
            None => (stdout, 0),
        };
        let teks_header = std::fs::read_to_string(berkas_header).unwrap_or_default();
        let (status_header, header) = urai_header(&teks_header);
        let status = if status_header != 0 {
            status_header
        } else {
            kode_w
        };
        if status == 0 {
            let sebab = match exit {
                6 => "nama host layanan pencarian tidak terurai (DNS)",
                7 => "sambungan ke layanan pencarian ditolak/gagal dibuka",
                28 => "timeout: layanan pencarian tidak menjawab dalam 15 detik",
                35 | 60 => "jabat tangan TLS ke layanan pencarian gagal",
                47 => "pengalihan berlebih dari layanan pencarian",
                52 => "layanan pencarian menutup sambungan tanpa balasan",
                56 => "sambungan ke layanan pencarian terputus di tengah jalan",
                _ => "curl gagal sebelum ada balasan HTTP",
            };
            return Err(format!(
                "Layanan pencarian tidak terjangkau (curl keluar {exit}: {sebab}). Ini bukan soal kunci. Coba lagi sebentar, Bos.{rincian_curl}"
            ));
        }
        if badan.len() > MAX_RESPONS_BYTES {
            return Err(format!(
                "Respons layanan pencarian terlalu besar (melebihi {} byte) dan ditolak. Coba kueri yang lebih sempit, Bos.",
                MAX_RESPONS_BYTES
            ));
        }
        Ok(BalasanHttp {
            status,
            header,
            badan,
        })
    }
}

// ---------------------------------------------------------------------
// Pembantu teks/URL/galat
// ---------------------------------------------------------------------

/// Persen-encode nilai kueri URL (hanya unreserved yang lolos).
fn encode_kueri(teks: &str) -> String {
    let mut out = String::with_capacity(teks.len());
    for byte in teks.bytes() {
        match byte {
            b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'-' | b'_' | b'.' | b'~' => {
                out.push(byte as char)
            }
            _ => out.push_str(&format!("%{byte:02X}")),
        }
    }
    out
}

/// Bersihkan teks dari web untuk ditampilkan: karakter kontrol
/// jadi spasi, spasi berurutan diringkas, dipotong per karakter.
fn bersihkan_teks(teks: &str, maks_karakter: usize) -> String {
    let mut out = String::new();
    let mut spasi_terakhir = true;
    for c in teks.chars() {
        if c.is_control() || c.is_whitespace() {
            if !spasi_terakhir {
                out.push(' ');
                spasi_terakhir = true;
            }
        } else {
            out.push(c);
            spasi_terakhir = false;
        }
        if out.chars().count() > maks_karakter {
            break;
        }
    }
    let out = out.trim().to_string();
    if out.chars().count() > maks_karakter {
        let potong: String = out.chars().take(maks_karakter).collect();
        format!("{}…", potong.trim_end())
    } else {
        out
    }
}

/// URL hasil yang layak diteruskan/diambil: http/https, tanpa
/// spasi/kontrol, host publik yang sah, tanpa userinfo (`@`
/// di otoritas). Host loopback/RFC1918/link-local/unspecified/
/// multicast/reservasi, IPv4-mapped IPv6, bentuk IP samar
/// (0x7f000001, 127.1, 2130706433), localhost dan sub-domainnya,
/// serta nama jaringan lokal (.local/.internal/.home.arpa)
/// ditolak: hasil web tidak boleh menunjuk jaringan Bos, dan
/// TinyFish Fetch tidak boleh dijadikan proksi SSRF ke alamat
/// internal.
fn url_sah(url: &str) -> bool {
    if url.chars().any(|c| c.is_whitespace() || c.is_control()) {
        return false;
    }
    let Some((_, host, _)) = crate::otak::urai_url(url) else {
        return false;
    };
    // Host persen-encode, garis bawah, titik akhir, dan label
    // kosong bukan host publik yang sah.
    if host.is_empty()
        || host.contains('%')
        || host.contains('_')
        || host.starts_with(['-', '.'])
        || host.ends_with(['-', '.'])
        || host.contains("..")
        || !host
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || matches!(c, '-' | '.' | ':'))
    {
        return false;
    }
    let rendah = host.to_ascii_lowercase();
    if rendah.ends_with(".local")
        || rendah.ends_with(".internal")
        || rendah.ends_with(".home.arpa")
        || rendah.ends_with(".intranet")
        || rendah.ends_with(".lan")
        || rendah.ends_with(".corp")
        || rendah.ends_with(".home")
    {
        return false;
    }
    matches!(
        crate::otak::kelas_host(&host),
        crate::otak::KelasHost::Publik | crate::otak::KelasHost::NamaHost
    )
}

fn potong_karakter(teks: &str, maks: usize) -> String {
    if teks.chars().count() <= maks {
        teks.to_string()
    } else {
        let potong: String = teks.chars().take(maks).collect();
        format!("{}…", potong.trim_end())
    }
}

/// Rincian galat dari badan respons, aman ditampilkan: kunci
/// persis dihapus, pola rahasia diredaksi, kontrol dibuang,
/// dipotong pendek.
fn rincian_aman(badan: &str, kunci: &str) -> String {
    let pesan = Json::parse(badan).ok().and_then(|doc| {
        ["message", "detail", "error"]
            .iter()
            .find_map(|nama| doc.get(nama).and_then(Json::as_str).map(str::to_string))
            .or_else(|| {
                doc.get("error")
                    .and_then(|e| e.get("message"))
                    .and_then(Json::as_str)
                    .map(str::to_string)
            })
    });
    let Some(pesan) = pesan else {
        return String::new();
    };
    let tanpa_kunci = if kunci.is_empty() {
        pesan
    } else {
        pesan.replace(kunci, "[direduksi]")
    };
    let bersih = bersihkan_teks(&crate::routing::redact_sensitive(&tanpa_kunci), 160);
    if bersih.is_empty() {
        String::new()
    } else {
        format!(" Rincian layanan: {bersih}")
    }
}

/// Pesan galat HTTP per layanan; tidak pernah memuat kunci.
fn galat_http(layanan: &str, balasan: &BalasanHttp, kunci: &str) -> String {
    let rincian = rincian_aman(&balasan.badan, kunci);
    match balasan.status {
        401 | 403 => format!(
            "Kunci {layanan} ditolak layanan (HTTP {}). Periksa kuncinya, lalu pasang ulang kunci {layanan} di panel SEMAR.{rincian}",
            balasan.status
        ),
        402 => format!(
            "Jatah/saldo {layanan} habis (HTTP 402). Tunggu jatah gratis berikutnya atau isi saldo di layanan {layanan}, lalu coba lagi.{rincian}"
        ),
        429 => format!(
            "{layanan} membatasi laju permintaan (HTTP 429). Berhenti sebentar, jangan diulang beruntun; coba lagi nanti.{rincian}"
        ),
        500..=599 => format!(
            "{layanan} sedang bermasalah (HTTP {}). Ini bukan soal kunci; coba lagi sebentar, Bos.{rincian}",
            balasan.status
        ),
        _ => format!(
            "{layanan} menolak permintaan pencarian (HTTP {}). Coba kueri lain atau coba lagi sebentar, Bos.{rincian}",
            balasan.status
        ),
    }
}

fn galat_tanpa_kunci() -> String {
    "Pencarian web belum bisa, Bos: kunci TinyFish dan Keenable belum dipasang. Pasang kunci pencarian di panel SEMAR (TinyFish atau Keenable, cukup salah satu), lalu coba lagi. Otak lokal SEMAR tetap bekerja tanpa pencarian.".to_string()
}

fn validasi_kueri(kueri: &str) -> Result<String, String> {
    let kueri = kueri.trim();
    if kueri.is_empty() {
        return Err("Kueri pencarian kosong, Bos. Sebutkan yang mau dicari.".to_string());
    }
    if kueri.chars().any(|c| c.is_control()) {
        return Err("Kueri pencarian mengandung karakter tidak sah, Bos.".to_string());
    }
    Ok(potong_karakter(kueri, 500))
}

// ---------------------------------------------------------------------
// Parser murni (teruji mock, tanpa jaringan)
// ---------------------------------------------------------------------

fn ambil_str<'a>(obj: &'a Json, nama: &[&str]) -> Option<&'a str> {
    nama.iter()
        .find_map(|n| obj.get(n).and_then(Json::as_str))
        .map(str::trim)
        .filter(|s| !s.is_empty())
}

/// Ubah larik hasil JSON (bentuk TinyFish maupun Keenable
/// terstruktur) menjadi HasilCari bersih: URL tidak sah dan
/// duplikat dibuang, judul/cuplikan dibersihkan dan dibatasi.
fn hasil_dari_larik(items: &[Json], sumber: &str) -> Vec<HasilCari> {
    let mut hasil: Vec<HasilCari> = Vec::new();
    for item in items {
        let Some(url) = ambil_str(item, &["url", "link", "href"]) else {
            continue;
        };
        if !url_sah(url) || hasil.iter().any(|h| h.url == url) {
            continue;
        }
        let judul = ambil_str(item, &["title", "judul", "name"])
            .map(|j| bersihkan_teks(j, 200))
            .filter(|j| !j.is_empty())
            .unwrap_or_else(|| url.to_string());
        let cuplikan = ambil_str(
            item,
            &["snippet", "cuplikan", "description", "excerpt", "text"],
        )
        .map(|c| bersihkan_teks(c, 500))
        .unwrap_or_default();
        hasil.push(HasilCari {
            judul,
            url: url.to_string(),
            cuplikan,
            sumber: sumber.to_string(),
        });
        if hasil.len() >= MAX_HASIL {
            break;
        }
    }
    hasil
}

fn pesan_error_json(doc: &Json) -> Option<String> {
    match doc.get("error") {
        Some(Json::Str(pesan)) => Some(pesan.clone()),
        Some(obj) => obj
            .get("message")
            .and_then(Json::as_str)
            .map(str::to_string),
        None => None,
    }
}

/// Urai respons TinyFish Search:
/// `{"query":..,"results":[{"title","url","snippet",..}]}`.
pub fn parse_tinyfish(badan: &str) -> Result<Vec<HasilCari>, String> {
    let doc = Json::parse(badan).map_err(|_| {
        "Respons TinyFish tidak terbaca sebagai JSON. Coba lagi sebentar, Bos.".to_string()
    })?;
    if let Some(pesan) = pesan_error_json(&doc) {
        let bersih = bersihkan_teks(&crate::routing::redact_sensitive(&pesan), 160);
        return Err(format!("TinyFish melaporkan galat: {bersih}"));
    }
    let Some(items) = doc.get("results").and_then(Json::as_arr) else {
        return Err(
            "Bentuk respons TinyFish tidak dikenal (tidak ada daftar results). Coba lagi sebentar, Bos."
                .to_string(),
        );
    };
    Ok(hasil_dari_larik(items, "TinyFish"))
}

/// Urai respons TinyFish Fetch:
/// `{"results":[{"url","final_url","title","text"}],"errors":[..]}`.
/// URL yang gagal ada di `errors` dan tidak menggagalkan URL
/// lain; galat hanya bila tidak ada satu pun halaman terbaca.
pub fn parse_tinyfish_fetch(badan: &str) -> Result<Vec<Halaman>, String> {
    let doc = Json::parse(badan).map_err(|_| {
        "Respons TinyFish Fetch tidak terbaca sebagai JSON. Coba lagi sebentar, Bos.".to_string()
    })?;
    if let Some(pesan) = pesan_error_json(&doc) {
        let bersih = bersihkan_teks(&crate::routing::redact_sensitive(&pesan), 160);
        return Err(format!("TinyFish Fetch melaporkan galat: {bersih}"));
    }
    let kosong: &[Json] = &[];
    let items = doc.get("results").and_then(Json::as_arr).unwrap_or(kosong);
    let mut halaman = Vec::new();
    for item in items {
        let Some(url) = ambil_str(item, &["url"]) else {
            continue;
        };
        if !url_sah(url) {
            continue;
        }
        let url_akhir = ambil_str(item, &["final_url", "url_akhir"])
            .filter(|u| url_sah(u))
            .unwrap_or(url)
            .to_string();
        let judul = ambil_str(item, &["title", "judul"])
            .map(|j| bersihkan_teks(j, 200))
            .unwrap_or_default();
        // Teks halaman markdown: baris baru dipertahankan,
        // karakter kontrol lain dibuang, panjang dibatasi.
        let teks_mentah = ambil_str(item, &["text", "content", "markdown"]).unwrap_or("");
        let teks_bersih: String = teks_mentah
            .chars()
            .filter(|c| !c.is_control() || matches!(c, '\n' | '\t'))
            .collect();
        // Halaman tanpa isi bukan keberhasilan: jangan laporkan
        // sukses kosong ke Bos.
        if teks_bersih.trim().is_empty() {
            continue;
        }
        halaman.push(Halaman {
            url: url.to_string(),
            url_akhir,
            judul,
            teks: potong_karakter(teks_bersih.trim(), 24_000),
        });
    }
    if halaman.is_empty() {
        let kode = doc
            .get("errors")
            .and_then(Json::as_arr)
            .and_then(|errors| errors.first())
            .and_then(|e| ambil_str(e, &["error", "code", "message"]))
            .map(|k| bersihkan_teks(&crate::routing::redact_sensitive(k), 80));
        return Err(match kode {
            Some(kode) if !kode.is_empty() => format!(
                "Halaman tidak bisa diambil TinyFish Fetch ({kode}). Periksa alamatnya, Bos; halaman yang butuh login atau memblokir bot memang tidak terbaca."
            ),
            _ => "Halaman tidak bisa diambil TinyFish Fetch. Periksa alamatnya, Bos.".to_string(),
        });
    }
    Ok(halaman)
}

/// Ambil muatan JSON-RPC dari badan JSON polos atau SSE
/// (`event:`/`data:` per baris, peristiwa dipisah baris kosong).
/// Peristiwa pertama yang memuat `result` atau `error` dipakai.
fn muatan_jsonrpc(badan: &str) -> Option<Json> {
    if let Ok(doc) = Json::parse(badan.trim()) {
        return Some(doc);
    }
    let mut data_baris: Vec<&str> = Vec::new();
    let mut peristiwa: Vec<String> = Vec::new();
    for baris in badan.lines() {
        let baris = baris.trim_end_matches('\r');
        if baris.is_empty() {
            if !data_baris.is_empty() {
                peristiwa.push(data_baris.join("\n"));
                data_baris.clear();
            }
        } else if let Some(data) = baris.strip_prefix("data:") {
            data_baris.push(data.strip_prefix(' ').unwrap_or(data));
        }
    }
    if !data_baris.is_empty() {
        peristiwa.push(data_baris.join("\n"));
    }
    let mut cadangan = None;
    for muatan in peristiwa {
        if let Ok(doc) = Json::parse(muatan.trim()) {
            if doc.get("result").is_some() || doc.get("error").is_some() {
                return Some(doc);
            }
            cadangan = Some(doc);
        }
    }
    cadangan
}

/// Urai daftar hasil berbentuk teks/markdown (balasan teks
/// Keenable): tautan markdown `[judul](url)`, baris `URL: ..`,
/// atau URL polos; baris sesudahnya menjadi cuplikan.
fn hasil_dari_teks(teks: &str, sumber: &str) -> Vec<HasilCari> {
    fn ekstrak_url(baris: &str) -> Option<(usize, String)> {
        let mulai = baris.find("https://").or_else(|| baris.find("http://"))?;
        let sisa = &baris[mulai..];
        let akhir = sisa
            .find(|c: char| c.is_whitespace() || matches!(c, '<' | '>' | '"' | '\''))
            .unwrap_or(sisa.len());
        let url = sisa[..akhir].trim_end_matches([')', ']', '.', ',', ';']);
        if url_sah(url) {
            Some((mulai, url.to_string()))
        } else {
            None
        }
    }
    fn judul_bersih(baris: &str) -> String {
        let baris = baris.trim().trim_start_matches(['#', '-', '*', '>', ' ']);
        // Buang penomoran awal "1." / "1)".
        let baris = match baris.find(['.', ')']) {
            Some(pos)
                if pos <= 3
                    && baris[..pos].chars().all(|c| c.is_ascii_digit())
                    && baris[pos + 1..].starts_with(' ') =>
            {
                baris[pos + 1..].trim()
            }
            _ => baris,
        };
        bersihkan_teks(baris.trim_matches(['*', '_']), 200)
    }

    let mut hasil: Vec<HasilCari> = Vec::new();
    let mut calon_judul = String::new();
    // Baris kosong memisahkan blok hasil: baris sesudahnya
    // adalah judul hasil berikutnya, bukan cuplikan hasil
    // sebelumnya (bentuk "Judul\nURL: ..\ncuplikan" per blok).
    let mut blok_baru = true;
    for baris_mentah in teks.lines() {
        let baris = baris_mentah.trim();
        if baris.is_empty() || baris == "---" {
            blok_baru = true;
            continue;
        }
        if baris.starts_with("session_id") || baris.starts_with("_meta") {
            continue;
        }
        if let Some((pos, url)) = ekstrak_url(baris) {
            if hasil.iter().any(|h| h.url == url) {
                continue;
            }
            // Judul: teks tautan markdown, else teks sebelum
            // URL di baris yang sama, else calon judul baris
            // sebelumnya, else URL itu sendiri.
            let sebelum = &baris[..pos];
            let judul = if let (Some(buka), Some(tutup)) = (sebelum.rfind('['), sebelum.rfind(']'))
            {
                if buka < tutup {
                    judul_bersih(&sebelum[buka + 1..tutup])
                } else {
                    String::new()
                }
            } else {
                let sebelum = sebelum
                    .trim_end()
                    .trim_end_matches(['-', '—', ':', '(', '['])
                    .trim();
                if sebelum.eq_ignore_ascii_case("url") || sebelum.is_empty() {
                    String::new()
                } else {
                    judul_bersih(sebelum)
                }
            };
            let judul = if !judul.is_empty() {
                judul
            } else if !calon_judul.is_empty() {
                std::mem::take(&mut calon_judul)
            } else {
                url.clone()
            };
            calon_judul.clear();
            blok_baru = false;
            hasil.push(HasilCari {
                judul,
                url,
                cuplikan: String::new(),
                sumber: sumber.to_string(),
            });
            if hasil.len() >= MAX_HASIL {
                break;
            }
            continue;
        }
        // Baris tanpa URL: judul hasil berikutnya bila blok
        // baru/berpenomoran/judul markdown, selain itu cuplikan
        // hasil terakhir. Baris sangat panjang bukan judul.
        let berpenomoran = baris.split_once(['.', ')']).is_some_and(|(awal, sisa)| {
            !awal.is_empty()
                && awal.len() <= 3
                && awal.chars().all(|c| c.is_ascii_digit())
                && sisa.starts_with(' ')
        });
        if (blok_baru || berpenomoran || baris.starts_with('#'))
            && calon_judul.is_empty()
            && baris.chars().count() <= 200
        {
            calon_judul = judul_bersih(baris);
            blok_baru = false;
            continue;
        }
        blok_baru = false;
        if let Some(terakhir) = hasil.last_mut() {
            let tambahan = bersihkan_teks(baris, 500);
            if !tambahan.is_empty() {
                if terakhir.cuplikan.is_empty() {
                    terakhir.cuplikan = tambahan;
                } else if terakhir.cuplikan.chars().count() < 500 {
                    terakhir.cuplikan =
                        bersihkan_teks(&format!("{} {}", terakhir.cuplikan, tambahan), 500);
                }
            }
        } else if baris.chars().count() <= 200 {
            calon_judul = judul_bersih(baris);
        }
    }
    hasil
}

/// Urai balasan Keenable MCP `tools/call search_web_pages`:
/// JSON-RPC dengan `result.content[].text` (JSON daftar hasil
/// atau teks/markdown), `result.structuredContent`, maupun
/// bungkus SSE. Galat JSON-RPC/`isError` menjadi `Err` bersih.
pub fn parse_keenable(badan: &str) -> Result<Vec<HasilCari>, String> {
    let Some(doc) = muatan_jsonrpc(badan) else {
        return Err("Respons Keenable tidak terbaca. Coba lagi sebentar, Bos.".to_string());
    };
    if let Some(pesan) = pesan_error_json(&doc) {
        let bersih = bersihkan_teks(&crate::routing::redact_sensitive(&pesan), 160);
        return Err(format!("Keenable melaporkan galat: {bersih}"));
    }
    // Bentuk langsung {"results":[...]} tanpa bungkus JSON-RPC.
    if let Some(items) = doc.get("results").and_then(Json::as_arr) {
        return Ok(hasil_dari_larik(items, "Keenable"));
    }
    let Some(result) = doc.get("result") else {
        return Err(
            "Bentuk respons Keenable tidak dikenal (tidak ada result). Coba lagi sebentar, Bos."
                .to_string(),
        );
    };
    if let Some(items) = result
        .get("structuredContent")
        .and_then(|s| s.get("results"))
        .and_then(Json::as_arr)
    {
        return Ok(hasil_dari_larik(items, "Keenable"));
    }
    let kosong: &[Json] = &[];
    let blok = result
        .get("content")
        .and_then(Json::as_arr)
        .unwrap_or(kosong);
    let teks: Vec<&str> = blok
        .iter()
        .filter_map(|b| b.get("text").and_then(Json::as_str))
        .collect();
    let gabungan = teks.join("\n");
    if result.get("isError").and_then(Json::as_bool) == Some(true) {
        let bersih = bersihkan_teks(&crate::routing::redact_sensitive(&gabungan), 160);
        return Err(if bersih.is_empty() {
            "Keenable gagal menjalankan pencarian. Coba lagi sebentar, Bos.".to_string()
        } else {
            format!("Keenable melaporkan galat: {bersih}")
        });
    }
    if gabungan.trim().is_empty() {
        // HTTP 200 tanpa isi bukan "tidak ada hasil": bentuk
        // balasannya tidak sah, laporkan jujur sebagai galat.
        // Daftar kosong yang sah datang sebagai teks "[]" atau
        // {"results":[]} dan tetap terbaca di bawah.
        return Err(
            "Bentuk respons Keenable tidak dikenal (isi balasan kosong). Coba lagi sebentar, Bos."
                .to_string(),
        );
    }
    // Teks bisa berupa JSON daftar hasil.
    if let Ok(doc_teks) = Json::parse(gabungan.trim()) {
        if let Some(items) = doc_teks.as_arr() {
            return Ok(hasil_dari_larik(items, "Keenable"));
        }
        if let Some(items) = doc_teks.get("results").and_then(Json::as_arr) {
            return Ok(hasil_dari_larik(items, "Keenable"));
        }
    }
    Ok(hasil_dari_teks(&gabungan, "Keenable"))
}

// ---------------------------------------------------------------------
// Pembentuk permintaan per layanan
// ---------------------------------------------------------------------

fn header_kunci(kunci: &str) -> Vec<(String, String)> {
    vec![
        ("X-API-Key".to_string(), kunci.to_string()),
        ("Accept".to_string(), "application/json".to_string()),
    ]
}

fn permintaan_tinyfish_search(config: &PencarianConfig, kueri: &str) -> PermintaanHttp {
    PermintaanHttp {
        metode: "GET",
        url: format!(
            "{URL_TINYFISH_SEARCH}?query={}&language=id",
            encode_kueri(kueri)
        ),
        header: header_kunci(config.tinyfish_str()),
        badan: String::new(),
    }
}

fn permintaan_tinyfish_fetch(config: &PencarianConfig, urls: &[&str]) -> PermintaanHttp {
    let daftar: Vec<String> = urls.iter().map(|u| escape_json(u)).collect();
    let mut header = header_kunci(config.tinyfish_str());
    header.push(("Content-Type".to_string(), "application/json".to_string()));
    PermintaanHttp {
        metode: "POST",
        url: URL_TINYFISH_FETCH.to_string(),
        header,
        badan: format!(
            "{{\"urls\":[{}],\"format\":\"markdown\"}}",
            daftar.join(",")
        ),
    }
}

fn permintaan_keenable(
    config: &PencarianConfig,
    badan: String,
    sesi: Option<&str>,
    protokol: &str,
) -> PermintaanHttp {
    let mut header = vec![
        ("X-API-Key".to_string(), config.keenable_str().to_string()),
        ("Content-Type".to_string(), "application/json".to_string()),
        (
            "Accept".to_string(),
            "application/json, text/event-stream".to_string(),
        ),
        ("MCP-Protocol-Version".to_string(), protokol.to_string()),
    ];
    if let Some(sesi) = sesi {
        header.push(("Mcp-Session-Id".to_string(), sesi.to_string()));
    }
    PermintaanHttp {
        metode: "POST",
        url: URL_KEENABLE_MCP.to_string(),
        header,
        badan,
    }
}

fn badan_rpc(id: Option<u64>, metode: &str, params: String) -> String {
    match id {
        Some(id) => format!(
            "{{\"jsonrpc\":\"2.0\",\"id\":{id},\"method\":{},\"params\":{params}}}",
            escape_json(metode)
        ),
        None => format!(
            "{{\"jsonrpc\":\"2.0\",\"method\":{},\"params\":{params}}}",
            escape_json(metode)
        ),
    }
}

fn badan_keenable_search(kueri: &str) -> String {
    let objective = format!(
        "Menjawab pertanyaan pengguna SEMAR: {kueri}. Utamakan sumber resmi dan tepercaya, beri judul, tautan, dan cuplikan yang bisa dikutip."
    );
    badan_rpc(
        Some(2),
        "tools/call",
        format!(
            "{{\"name\":\"search_web_pages\",\"arguments\":{{\"query\":{},\"objective\":{},\"max_results\":{MAX_HASIL}}}}}",
            escape_json(kueri),
            escape_json(&objective)
        ),
    )
}

// ---------------------------------------------------------------------
// Pencarian
// ---------------------------------------------------------------------

fn cari_tinyfish(
    config: &PencarianConfig,
    kueri: &str,
    pengirim: &dyn Pengirim,
) -> Result<Vec<HasilCari>, String> {
    let balasan = pengirim.kirim(&permintaan_tinyfish_search(config, kueri))?;
    if balasan.status != 200 {
        return Err(galat_http("TinyFish", &balasan, config.tinyfish_str()));
    }
    parse_tinyfish(&balasan.badan)
}

fn cari_keenable(
    config: &PencarianConfig,
    kueri: &str,
    pengirim: &dyn Pengirim,
) -> Result<Vec<HasilCari>, String> {
    // Jabat tangan MCP Streamable HTTP: initialize (tangkap
    // Mcp-Session-Id + versi protokol hasil negosiasi),
    // notifications/initialized, baru tools/call.
    let init = badan_rpc(
        Some(1),
        "initialize",
        format!(
            "{{\"protocolVersion\":{},\"capabilities\":{{}},\"clientInfo\":{{\"name\":\"SEMAR\",\"version\":\"{}\"}}}}",
            escape_json(PROTOKOL_MCP),
            env!("CARGO_PKG_VERSION")
        ),
    );
    let balasan_init = pengirim.kirim(&permintaan_keenable(config, init, None, PROTOKOL_MCP))?;
    if balasan_init.status != 200 {
        // Server stateless yang menolak initialize (400/404/405)
        // dicoba sekali langsung tools/call; penolakan kunci/
        // jatah/batas laju tidak diulang.
        if matches!(balasan_init.status, 400 | 404 | 405) {
            let balasan = pengirim.kirim(&permintaan_keenable(
                config,
                badan_keenable_search(kueri),
                None,
                PROTOKOL_MCP,
            ))?;
            if balasan.status != 200 {
                return Err(galat_http("Keenable", &balasan, config.keenable_str()));
            }
            return parse_keenable(&balasan.badan);
        }
        return Err(galat_http("Keenable", &balasan_init, config.keenable_str()));
    }
    // Isi balasan initialize wajib terbaca sebagai hasil
    // JSON-RPC sebelum jabat tangan dianggap berhasil; HTTP
    // 200 berbadan kosong/asing bukan keberhasilan.
    let doc_init = muatan_jsonrpc(&balasan_init.badan);
    if let Some(pesan) = doc_init.as_ref().and_then(pesan_error_json) {
        let bersih = bersihkan_teks(
            &crate::routing::redact_sensitive(&pesan.replace(config.keenable_str(), "[direduksi]")),
            160,
        );
        return Err(format!("Keenable menolak jabat tangan MCP: {bersih}"));
    }
    if doc_init
        .as_ref()
        .and_then(|doc| doc.get("result"))
        .is_none()
    {
        return Err(
            "Keenable menjawab jabat tangan MCP dengan isi balasan tidak sah. Coba lagi sebentar, Bos."
                .to_string(),
        );
    }
    let sesi = balasan_init
        .header("mcp-session-id")
        .map(str::trim)
        .filter(|s| !s.is_empty() && s.chars().all(|c| ('!'..='~').contains(&c)))
        .map(str::to_string);
    let protokol = doc_init
        .as_ref()
        .and_then(|doc| {
            doc.get("result")
                .and_then(|r| r.get("protocolVersion"))
                .and_then(Json::as_str)
                .map(str::to_string)
        })
        .filter(|p| matches!(p.as_str(), "2025-11-25" | "2025-06-18" | "2025-03-26"))
        .unwrap_or_else(|| PROTOKOL_MCP.to_string());

    let notif = badan_rpc(None, "notifications/initialized", "{}".to_string());
    let balasan_notif = pengirim.kirim(&permintaan_keenable(
        config,
        notif,
        sesi.as_deref(),
        &protokol,
    ))?;
    if !matches!(balasan_notif.status, 200 | 202 | 204) {
        return Err(galat_http(
            "Keenable",
            &balasan_notif,
            config.keenable_str(),
        ));
    }

    let balasan = pengirim.kirim(&permintaan_keenable(
        config,
        badan_keenable_search(kueri),
        sesi.as_deref(),
        &protokol,
    ))?;
    if balasan.status != 200 {
        return Err(galat_http("Keenable", &balasan, config.keenable_str()));
    }
    parse_keenable(&balasan.badan)
}

/// Cari di web dengan pengirim tertentu (jalur tes mock).
/// TinyFish dulu; gagal/kosong lalu Keenable bila kuncinya ada.
/// Tanpa kunci sama sekali: galat jujur menyebut panel, tanpa
/// panggilan jaringan apa pun.
pub fn cari_dengan_pengirim(
    config: &PencarianConfig,
    kueri: &str,
    pengirim: &dyn Pengirim,
) -> Result<Vec<HasilCari>, String> {
    let kueri = validasi_kueri(kueri)?;
    if !config.ada_kunci() {
        return Err(galat_tanpa_kunci());
    }
    if config.ada_tinyfish() {
        match cari_tinyfish(config, &kueri, pengirim) {
            Ok(hasil) if !hasil.is_empty() => return Ok(hasil),
            Ok(kosong) => {
                if !config.ada_keenable() {
                    return Ok(kosong);
                }
                // TinyFish tidak menemukan apa-apa: coba
                // Keenable; bila Keenable gagal, hasil kosong
                // TinyFish tetap jawaban jujurnya.
                return Ok(cari_keenable(config, &kueri, pengirim).unwrap_or(kosong));
            }
            Err(galat_tinyfish) => {
                if !config.ada_keenable() {
                    return Err(galat_tinyfish);
                }
                return cari_keenable(config, &kueri, pengirim).map_err(|galat_keenable| {
                    format!(
                        "Pencarian web gagal di kedua layanan, Bos. TinyFish: {galat_tinyfish} Keenable: {galat_keenable}"
                    )
                });
            }
        }
    }
    cari_keenable(config, &kueri, pengirim)
}

/// Cari di web memakai kunci terpasang pada `config`.
pub fn cari_dengan(config: &PencarianConfig, kueri: &str) -> Result<Vec<HasilCari>, String> {
    cari_dengan_pengirim(config, kueri, &CurlPengirim::default())
}

/// Cari di web memakai kunci tersimpan di berkas bawaan
/// ([`PencarianConfig::jalur_bawaan`]).
pub fn cari(kueri: &str) -> Result<Vec<HasilCari>, String> {
    let config = PencarianConfig::muat(&PencarianConfig::jalur_bawaan());
    cari_dengan(&config, kueri)
}

/// Ambil isi halaman (markdown) lewat TinyFish Fetch dengan
/// pengirim tertentu (jalur tes mock). Maksimal
/// [`MAX_URL_FETCH`] URL http/https.
pub fn ambil_halaman_dengan_pengirim(
    config: &PencarianConfig,
    urls: &[&str],
    pengirim: &dyn Pengirim,
) -> Result<Vec<Halaman>, String> {
    if urls.is_empty() {
        return Err("Tidak ada alamat halaman yang mau diambil, Bos.".to_string());
    }
    if urls.len() > MAX_URL_FETCH {
        return Err(format!(
            "Terlalu banyak halaman sekaligus, Bos: maksimal {MAX_URL_FETCH} alamat per panggilan."
        ));
    }
    for url in urls {
        if !url_sah(url.trim()) {
            return Err(format!(
                "Alamat halaman tidak sah: {}. Hanya alamat http/https yang bisa diambil, Bos.",
                bersihkan_teks(url, 120)
            ));
        }
    }
    if !config.ada_tinyfish() {
        return Err(
            "Mengambil isi halaman butuh kunci TinyFish, Bos: kunci TinyFish belum dipasang. Pasang kunci TinyFish di panel SEMAR, lalu coba lagi."
                .to_string(),
        );
    }
    let urls_bersih: Vec<&str> = urls.iter().map(|u| u.trim()).collect();
    let balasan = pengirim.kirim(&permintaan_tinyfish_fetch(config, &urls_bersih))?;
    if balasan.status != 200 {
        return Err(galat_http("TinyFish", &balasan, config.tinyfish_str()));
    }
    parse_tinyfish_fetch(&balasan.badan)
}

/// Ambil isi halaman (markdown) lewat TinyFish Fetch memakai
/// kunci terpasang pada `config`.
pub fn ambil_halaman(config: &PencarianConfig, urls: &[&str]) -> Result<Vec<Halaman>, String> {
    ambil_halaman_dengan_pengirim(config, urls, &CurlPengirim::default())
}

/// Susun jawaban pencarian untuk Bos: judul, cuplikan, dan
/// selalu tautan sumbernya per hasil.
pub fn format_jawaban(kueri: &str, hasil: &[HasilCari]) -> String {
    let kueri = bersihkan_teks(kueri, 200);
    if hasil.is_empty() {
        return format!(
            "Tidak ada hasil web untuk \"{kueri}\", Bos. Coba kata kunci lain yang lebih spesifik."
        );
    }
    let mut out = format!("Hasil pencarian web untuk \"{kueri}\":");
    for (i, h) in hasil.iter().take(MAX_HASIL).enumerate() {
        out.push_str(&format!("\n{}. {}", i + 1, bersihkan_teks(&h.judul, 200)));
        let cuplikan = bersihkan_teks(&h.cuplikan, 500);
        if !cuplikan.is_empty() {
            out.push_str(&format!("\n{cuplikan}"));
        }
        out.push_str(&format!(
            "\nSumber: {} (via {})",
            h.url,
            bersihkan_teks(&h.sumber, 40)
        ));
    }
    out
}

#[cfg(test)]
mod pemeriksaan_sambungan_tests {
    use super::url_sah;

    #[test]
    fn url_sah_menolak_host_internal() {
        for url in [
            "http://127.0.0.1/admin",
            "https://127.0.0.1/admin",
            "http://localhost:8080/",
            "https://sub.localhost/",
            "http://[::1]/",
            "https://10.0.0.5/",
            "https://172.16.0.5/",
            "https://172.31.255.1/",
            "https://192.168.1.1/",
            "https://169.254.169.254/latest/meta-data/",
            "http://0.0.0.0/",
            "https://[::]/",
            "https://[fe80::1]/",
            "https://[fd00::1]/",
            "https://[fc00::1]/",
            "https://[ff02::1]/",
            "https://224.0.0.1/",
            "https://[::ffff:127.0.0.1]/",
            "https://[::ffff:10.0.0.1]/",
            "https://0x7f000001/",
            "https://2130706433/",
            "https://127.1/",
            "https://0177.0.0.1/",
            "https://printer.local/",
            "https://nas.internal/",
            "https://pengguna:sandi@contoh.id/",
            "https://contoh.id:99999/",
            "https://contoh.id./",
            "file:///etc/passwd",
            "javascript:alert(1)",
        ] {
            assert!(!url_sah(url), "{url} harus ditolak");
        }
        for url in [
            "https://contoh.id/beras",
            "http://contoh.id/beras",
            "https://sub.contoh.co.id:8443/a?b=c",
            "https://8.8.8.8/dns",
            "https://[2606:4700:4700::1111]/dns",
        ] {
            assert!(url_sah(url), "{url} harus sah");
        }
    }
}
